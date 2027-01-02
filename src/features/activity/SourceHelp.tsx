import type { ActivitySource } from "@/types/models";
import { DnsSteps } from "./DnsSteps";
import { RouterSetup } from "./RouterSetup";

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
  if (source === "gateway") return <RouterSetup address={address} />;
  if (source === "own_server") {
    return (
      <div className="bg-muted space-y-2 rounded-md p-3">
        <p>Devices that use this computer as their DNS server appear here, with the services they use, but not how much data.</p>
        <DnsSteps address={address ?? null} />
      </div>
    );
  }
  return null;
}
