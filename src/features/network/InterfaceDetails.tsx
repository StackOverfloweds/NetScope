import { DescriptionList } from "@/components/DescriptionList";
import { Button } from "@/components/ui/button";
import { Card, CardTitle } from "@/components/ui/card";
import type { NetworkInterface, NetworkSnapshot } from "@/types/models";
import { kinds, statuses } from "./labels";
import { useSelectInterface } from "./useNetwork";

const dhcpLabels = { enabled: "Enabled", disabled: "Disabled (static address)", unknown: "Unknown" };

export function InterfaceDetails({ item, selection }: { item: NetworkInterface; selection: NetworkSnapshot["selection"] }) {
  const { select, isReady } = useSelectInterface();
  const inUse = selection?.interfaceId === item.id;
  const chosenByUser = inUse && selection.source === "user";
  const { wifi } = item;

  return (
    <Card aria-label={`Details of ${item.name}`}>
      <CardTitle>{item.name}</CardTitle>
      {item.description && <p className="text-muted-foreground mt-1">{item.description}</p>}
      <div className="my-4">
        {item.kind === "loopback" ? (
          <p className="text-muted-foreground">Loopback only reaches this computer.</p>
        ) : chosenByUser ? (
          <Button variant="outline" disabled={!isReady} onClick={() => select(null)}>
            Choose automatically
          </Button>
        ) : (
          <Button variant={inUse ? "outline" : "default"} disabled={!isReady} onClick={() => select(item.id)}>
            {inUse ? "Always use this interface" : "Use this interface"}
          </Button>
        )}
        {(item.kind === "virtual" || item.kind === "vpn") && (
          <p className="text-muted-foreground mt-2">
            {kinds[item.kind].label} interfaces are never chosen automatically. Use one only if you mean to work on that
            network.
          </p>
        )}
      </div>
      <DescriptionList
        rows={[
          ["Type", kinds[item.kind].label],
          ["Status", statuses[item.status].label],
          ["IPv4 address", item.ipv4.map((ip) => `${ip.address}/${ip.prefixLength}`)],
          ["Subnet mask", item.ipv4.map((ip) => ip.netmask)],
          ["Network", item.ipv4.map((ip) => ip.network)],
          ["IPv6 address", item.ipv6.map((ip) => `${ip.address}/${ip.prefixLength}`)],
          ["Default gateway", item.gateways],
          ["DNS servers", item.dnsServers],
          ["DHCP", dhcpLabels[item.dhcp]],
          ["MAC address", item.mac],
          ["MTU", item.mtu],
          ...(item.kind === "wifi"
            ? ([
                ["WiFi name (SSID)", wifi?.ssid],
                ["Access point (BSSID)", wifi?.bssid],
                ["Signal", wifi?.signalPercent != null ? `${wifi.signalPercent}%` : null],
                ["Frequency", wifi?.frequencyMhz != null ? `${wifi.frequencyMhz} MHz` : null],
              ] as [string, string | null | undefined][])
            : []),
        ]}
      />
    </Card>
  );
}
