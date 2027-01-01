import { Link } from "react-router";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Card } from "@/components/ui/card";
import { findCurrentNetwork, useDevices, useNetworks } from "@/features/devices/useDevices";
import { kinds } from "@/features/network/labels";
import { selectedInterface, useNetwork } from "@/features/network/useNetwork";
import type { Device } from "@/types/models";
import { formatTime } from "@/utils/format";

const pendingMetrics = ["Average latency", "Packet loss", "Download / upload throughput", "Network health score"];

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

function FoundDevices() {
  const { data: snapshot } = useNetwork();
  const { data: networks, error: networksError } = useNetworks();
  const current = snapshot && networks && findCurrentNetwork(networks, selectedInterface(snapshot));
  const { data: devices, error } = useDevices(current?.id);

  if (networksError ?? error) return <ErrorNotice error={networksError ?? error} />;
  if (!snapshot || !networks) return <p className="text-muted-foreground">Loading devices…</p>;
  if (!current) {
    return (
      <p className="text-muted-foreground">
        This network has not been scanned yet.{" "}
        <Link to="/discovery" className="text-primary underline underline-offset-4">
          Scan it in Network Discovery
        </Link>
      </p>
    );
  }
  if (!devices) return <p className="text-muted-foreground">Loading devices…</p>;
  const count = (test: (device: Device) => boolean) => `${devices.filter(test).length}`;
  return (
    <div className={grid}>
      <Metric label="Discovered devices" value={`${devices.length}`} detail={`Last scan ${formatTime(current.lastSeenAt)}`} />
      <Metric label="Online devices" value={count((device) => device.status === "online")} />
      <Metric label="Offline devices" value={count((device) => device.status === "offline")} />
      <Metric
        label="Routers"
        value={count((device) => device.category === "router" || device.category === "gateway")}
        detail="Including the gateway"
      />
      <Metric label="Switches" value={count((device) => device.category === "switch")} detail="Identified with certainty only" />
      <Metric label="Access points" value={count((device) => device.category === "access_point")} detail="Identified with certainty only" />
    </div>
  );
}

const sections = [
  { title: "Network", content: <CurrentNetwork /> },
  { title: "Devices", content: <FoundDevices /> },
];

export function DashboardPage() {
  return (
    <div className="space-y-8">
      {sections.map(({ title, content }) => (
        <section key={title} aria-label={title}>
          <h2 className="mb-3 font-semibold">{title}</h2>
          {content}
        </section>
      ))}
      <section aria-label="Monitoring">
        <h2 className="mb-3 font-semibold">
          Monitoring <span className="text-muted-foreground font-normal">(Phase 6)</span>
        </h2>
        <div className={grid}>
          {pendingMetrics.map((metric) => (
            <Metric key={metric} label={metric} value="Not Implemented" />
          ))}
        </div>
      </section>
    </div>
  );
}
