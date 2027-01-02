import type { ReactNode } from "react";

function Kind({ name, children }: { name: string; children: ReactNode }) {
  return (
    <details>
      <summary className="cursor-pointer font-medium">{name}</summary>
      <div className="mt-2 mb-3 space-y-2 pl-4">{children}</div>
    </details>
  );
}

function Commands({ lines }: { lines: string[] }) {
  return <pre className="bg-background overflow-x-auto rounded-md border p-2 text-xs select-text">{lines.join("\n")}</pre>;
}

/** What to enter once in the router. Nothing is set up on the devices. */
export function RouterSetup({ address }: { address: string | undefined }) {
  const target = address ?? "<address of this computer>";
  return (
    <div className="bg-muted space-y-2 rounded-md p-3">
      <p>
        NetScope finds your routers on its own and listens to all of them. Nothing is set up on the devices. Which device uses what is known
        only to a router, so at least one has to send it here. Set it up once, in the router:
      </p>
      <Kind name="MikroTik (recommended)">
        <Commands
          lines={[
            "/ip traffic-flow set enabled=yes interfaces=all active-flow-timeout=1m",
            `/ip traffic-flow target add dst-address=${target} port=2055 version=ipfix v9-template-refresh=5`,
            `/ip firewall mangle add chain=postrouting protocol=udp src-port=53 action=sniff-tzsp sniff-target=${target} sniff-target-port=37008 comment=NetScope`,
          ]}
        />
        <p>
          The router sends summaries of the connections, and copies of DNS answers for the names of the services. This is little work for it.
          Amounts arrive up to a minute late. Devices that use encrypted DNS show as Unknown more often.
        </p>
      </Kind>
      <Kind name="MikroTik with little traffic: copies of every packet">
        <Commands
          lines={[
            `/tool sniffer set streaming-enabled=yes streaming-server=${target} filter-stream=yes filter-interface=bridge`,
            "/tool sniffer start",
          ]}
        />
        <p>
          Shows everything at once and knows the most names. Replace <code>bridge</code> with the name of your local interface if it is
          different. The router works harder, because this turns off FastTrack, and if the copies do not all fit through the connection to this
          computer, the amounts are too low. End it with <code>/tool sniffer stop</code>.
        </p>
      </Kind>
      <Kind name="Cisco, Ubiquiti, Fortinet, pfSense, OPNsense and others with NetFlow or IPFIX">
        <p>
          Turn on NetFlow (version 5 or 9) or IPFIX for the local interface, and send it to <strong className="select-text">{target}</strong>, UDP
          port 2055. Set the active timeout to 1 minute. Services are recognized only by the address of the server, so many stay Unknown. sFlow is
          not supported.
        </p>
      </Kind>
      <Kind name="Home routers, such as Tenda, TP-Link or the one of your provider">
        <p>
          These can only tell the total of the Internet connection, and only if UPnP is turned on. Which device or service uses it stays
          unknown. For that, use a router from the list above, or a switch with a mirror port.
        </p>
      </Kind>
      <p>Nothing arrives? A firewall on this computer has to allow UDP ports 2055 and 37008. NetScope sets that up when it is installed.</p>
    </div>
  );
}
