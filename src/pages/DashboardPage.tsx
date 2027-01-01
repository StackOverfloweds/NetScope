import { ErrorNotice } from "@/components/ErrorNotice";
import { Card } from "@/components/ui/card";
import { kinds } from "@/features/network/labels";
import { selectedInterface, useNetwork } from "@/features/network/useNetwork";

/** Cards turn into live values as the phase that produces them lands. */
const pending: { phase: number; source: string; metrics: string[] }[] = [
  {
    phase: 3,
    source: "Device discovery",
    metrics: ["Discovered devices", "Online devices", "Offline devices", "Routers", "Switches", "Access points"],
  },
  {
    phase: 6,
    source: "Monitoring",
    metrics: ["Average latency", "Packet loss", "Download / upload throughput", "Network health score"],
  },
];

function Metric({ label, value, detail }: { label: string; value: string; detail?: string | undefined }) {
  return (
    <Card className="p-4">
      <h3 className="text-muted-foreground">{label}</h3>
      <p className="mt-2 font-medium break-words tabular-nums">{value}</p>
      {detail && <p className="text-muted-foreground mt-0.5 break-words tabular-nums">{detail}</p>}
    </Card>
  );
}

const grid = "grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-3";

function CurrentNetwork() {
  const { data: snapshot, error } = useNetwork();
  if (error) return <ErrorNotice error={error} />;
  if (!snapshot) return <p className="text-muted-foreground">Reading network interfaces…</p>;

  const active = selectedInterface(snapshot);
  if (!active) {
    return (
      <p className="text-muted-foreground">
        No connected Ethernet or WiFi interface. Connect to a network, or choose another interface in Network Discovery.
      </p>
    );
  }
  const network = active.ipv4[0]?.network;
  const ssid = active.wifi?.ssid;
  return (
    <div className={grid}>
      <Metric label="Current network" value={ssid ?? network ?? "Not Available"} detail={ssid ? network : undefined} />
      <Metric label="Active interface" value={active.name} detail={kinds[active.kind].label} />
      <Metric label="Default gateway" value={active.gateways[0] ?? "Not Available"} />
    </div>
  );
}

export function DashboardPage() {
  return (
    <div className="space-y-8">
      <section aria-label="Network">
        <h2 className="mb-3 font-semibold">Network</h2>
        <CurrentNetwork />
      </section>
      {pending.map(({ phase, source, metrics }) => (
        <section key={source} aria-label={source}>
          <h2 className="mb-3 font-semibold">
            {source} <span className="text-muted-foreground font-normal">(Phase {phase})</span>
          </h2>
          <div className={grid}>
            {metrics.map((metric) => (
              <Metric key={metric} label={metric} value="Not Implemented" />
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
