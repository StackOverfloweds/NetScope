import type { ActivitySource } from "@/types/models";

/** What has to be set up once outside of NetScope. */
export function SourceHelp({ source, address }: { source: ActivitySource; address: string | undefined }) {
  if (source === "capture") {
    return (
      <div className="bg-muted space-y-2 rounded-md p-3">
        <p>
          NetScope reads what arrives at this computer. Nothing is set up on the devices. A switch normally sends each device only its own
          traffic, so to see everyone, connect this computer to a <strong>mirror port</strong> (also called SPAN) that copies the port of
          your router. You set this up once, in the settings of the switch.
        </p>
        <p>Without a mirror port, and on WiFi, you see only the traffic of this computer.</p>
      </div>
    );
  }
  if (source === "mikrotik") {
    return (
      <div className="bg-muted space-y-2 rounded-md p-3">
        <p>The router sends a copy of its traffic to this computer. Nothing is set up on the devices. Enter this in the terminal of the router:</p>
        <pre className="bg-background overflow-x-auto rounded-md border p-2 text-xs select-text">
          {`/tool sniffer set streaming-enabled=yes streaming-server=${address ?? "<address of this computer>"} filter-stream=yes filter-interface=bridge\n/tool sniffer start`}
        </pre>
        <p>
          Replace <code>bridge</code> with the name of your local interface if it is different. If this computer has a firewall, allow UDP port
          37008 from the router.
        </p>
        <p>
          While this runs, the router works harder, because it turns off FastTrack, and the copies use as much of your local network as the
          traffic itself. Watch the CPU of the router, and end it with <code>/tool sniffer stop</code>.
        </p>
      </div>
    );
  }
  if (source === "own_server") {
    return (
      <div className="bg-muted space-y-2 rounded-md p-3">
        <p>Devices that use this computer as their DNS server appear here. After starting, you see the address to enter on them.</p>
        <p>
          It only answers while NetScope is open. So change the DNS server on single devices, and not in your router, unless this computer is
          always on. Otherwise every device loses the Internet when NetScope closes.
        </p>
      </div>
    );
  }
  return null;
}
