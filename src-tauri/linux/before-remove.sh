#!/bin/sh
# DEB passes "remove" or "upgrade". RPM passes how many versions stay.
case "${1:-}" in
remove | 0) sh /usr/lib/netscope/firewall.sh remove || true ;;
esac
exit 0
