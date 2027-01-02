#!/bin/sh
# Lets routers and devices of private networks reach NetScope through the firewall of this computer, and
# lets programs without special rights use port 53, so that NetScope can be a DNS server.
# setup.sh check    exit 0 when nothing has to be done; needs no special rights
# setup.sh allow    sets it up, as root
# setup.sh remove   undoes it, as root
# Never turns a firewall on or off, and never opens anything to public addresses.
set -eu

PATH=/usr/sbin:/usr/bin:/sbin:/bin
VERSION=v1
DONE=/etc/netscope/setup
SYSCTL=/etc/sysctl.d/60-netscope.conf
FIRST_PORT=/proc/sys/net/ipv4/ip_unprivileged_port_start
NETWORKS="10.0.0.0/8 172.16.0.0/12 192.168.0.0/16"
# DNS server, NetFlow or IPFIX, and packet copies.
PORTS="53/udp 53/tcp 2055/udp 37008/udp"

has() { command -v "$1" >/dev/null 2>&1; }
ufw_is_on() { grep -qs '^ENABLED=yes' /etc/ufw/ufw.conf; }
firewalld_is_on() { has firewall-cmd && has systemctl && systemctl is-active --quiet firewalld; }
is_done() { grep -qsx "$VERSION $1" "$DONE"; }

# each <command>: calls it with every network, port and protocol.
each() {
    for network in $NETWORKS; do
        for port in $PORTS; do
            "$1" "$network" "${port%/*}" "${port#*/}"
        done
    done
}

ufw_allow() { ufw allow from "$1" to any port "$2" proto "$3" comment NetScope >/dev/null; }
ufw_remove() { ufw delete allow from "$1" to any port "$2" proto "$3" >/dev/null 2>&1 || true; }

rule() { echo "rule family=\"ipv4\" source address=\"$1\" port port=\"$2\" protocol=\"$3\" accept"; }
# Both now and after a restart. A reload would drop temporary rules of others.
firewalld_allow() {
    firewall-cmd --quiet --add-rich-rule="$(rule "$@")"
    firewall-cmd --quiet --permanent --add-rich-rule="$(rule "$@")"
}
firewalld_remove() {
    firewall-cmd --quiet --remove-rich-rule="$(rule "$@")" 2>/dev/null || true
    firewall-cmd --quiet --permanent --remove-rich-rule="$(rule "$@")" 2>/dev/null || true
}

# Somebody else already decided it for this computer.
is_port_decided() {
    for file in /etc/sysctl.conf /etc/sysctl.d/*.conf /run/sysctl.d/*.conf /usr/lib/sysctl.d/*.conf; do
        if [ "$file" != "$SYSCTL" ] && grep -Eqs '^[[:space:]-]*net[./]ipv4[./]ip_unprivileged_port_start' "$file"; then
            return 0
        fi
    done
    return 1
}
needs_port() { [ -e "$FIRST_PORT" ] && [ ! -e "$SYSCTL" ] && ! is_port_decided; }

port_allow() {
    echo "# Written by NetScope, which can be a DNS server (port 53). It counts for all programs.
net.ipv4.ip_unprivileged_port_start = 53" >"$SYSCTL"
    before=$(cat "$FIRST_PORT")
    if [ "$before" -gt 53 ] && echo 53 2>/dev/null >"$FIRST_PORT"; then
        echo "$VERSION port $before" >>"$DONE"
    fi
}
port_remove() {
    rm -f "$SYSCTL"
    before=$(sed -n "s/^$VERSION port //p" "$DONE" 2>/dev/null)
    # Only what was changed here, and nobody changed since.
    if [ -n "$before" ] && [ "$(cat "$FIRST_PORT")" = 53 ] && ! is_port_decided; then
        echo "$before" 2>/dev/null >"$FIRST_PORT" || true
    fi
}

case "${1:-}" in
check)
    if needs_port; then exit 1; fi
    if ufw_is_on && ! is_done ufw; then exit 1; fi
    if firewalld_is_on && ! is_done firewalld; then exit 1; fi
    ;;
allow)
    umask 022
    mkdir -p "${DONE%/*}"
    touch "$DONE"
    if needs_port; then
        port_allow
        echo "NetScope: programs without special rights may now use port 53 and above"
    fi
    # Rules for ufw can be added while it is off, and work once it is turned on.
    if has ufw; then
        each ufw_allow
        is_done ufw || echo "$VERSION ufw" >>"$DONE"
    fi
    if firewalld_is_on; then
        each firewalld_allow
        is_done firewalld || echo "$VERSION firewalld" >>"$DONE"
    fi
    if is_done ufw || is_done firewalld; then
        echo "NetScope: private networks may now reach the ports $PORTS"
    fi
    ;;
remove)
    if is_done ufw && has ufw; then each ufw_remove; fi
    if is_done firewalld && firewalld_is_on; then each firewalld_remove; fi
    port_remove
    rm -f "$DONE"
    rmdir "${DONE%/*}" 2>/dev/null || true
    ;;
*)
    echo "Usage: $0 check|allow|remove" >&2
    exit 2
    ;;
esac
