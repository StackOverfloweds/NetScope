#!/bin/sh
# A system that cannot be set up is no reason to fail the installation.
sh /usr/lib/netscope/setup.sh allow || echo "NetScope: the firewall and port 53 were not set up" >&2
exit 0
