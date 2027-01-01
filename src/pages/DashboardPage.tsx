import { Card } from "@/components/ui/card";

/** Cards turn into live values as the phase that produces them lands. */
const pending: { phase: number; source: string; metrics: string[] }[] = [
  { phase: 2, source: "Network interfaces", metrics: ["Current network", "Active interface", "Default gateway"] },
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

export function DashboardPage() {
  return (
    <div className="space-y-8">
      {pending.map(({ phase, source, metrics }) => (
        <section key={source} aria-label={source}>
          <h2 className="mb-3 font-semibold">
            {source} <span className="text-muted-foreground font-normal">(Phase {phase})</span>
          </h2>
          <div className="grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-3">
            {metrics.map((metric) => (
              <Card key={metric} className="p-4">
                <h3 className="text-muted-foreground">{metric}</h3>
                <p className="mt-2 font-medium">Not Implemented</p>
              </Card>
            ))}
          </div>
        </section>
      ))}
    </div>
  );
}
