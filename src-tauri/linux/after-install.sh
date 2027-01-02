#!/bin/sh
# A firewall that cannot be changed is no reason to fail the installation.
sh /usr/lib/netscope/firewall.sh allow || echo "NetScope: the firewall was not changed" >&2
exit 0
