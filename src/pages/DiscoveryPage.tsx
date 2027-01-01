import { useState } from "react";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Card, CardTitle } from "@/components/ui/card";
import { InterfaceDetails } from "@/features/network/InterfaceDetails";
import { InterfaceTable } from "@/features/network/InterfaceTable";
import { RouteTable } from "@/features/network/RouteTable";
import { FoundHosts } from "@/features/scan/FoundHosts";
import { ScanPanel } from "@/features/scan/ScanPanel";
import { selectedInterface, useNetwork } from "@/features/network/useNetwork";

export function DiscoveryPage() {
  const { data: snapshot, error } = useNetwork();
  const [viewedId, setViewedId] = useState<string>();

  if (error) return <ErrorNotice error={error} />;
  if (!snapshot) return <p className="text-muted-foreground">Reading network interfaces…</p>;

  // Falls back when the viewed interface is unplugged or removed.
  const viewed =
    snapshot.interfaces.find((item) => item.id === viewedId) ?? selectedInterface(snapshot) ?? snapshot.interfaces[0];

  return (
    <div className="space-y-4">
      {snapshot.warnings.map((warning) => (
        <ErrorNotice key={warning.message} error={{ code: "network_probe_failed", ...warning }} />
      ))}
      <div className="grid items-start gap-4 xl:grid-cols-[minmax(0,1fr)_24rem]">
        <div className="space-y-4">
          <ScanPanel active={selectedInterface(snapshot)} />
          <FoundHosts />
          <Card>
            <CardTitle className="mb-3">Interfaces</CardTitle>
            <InterfaceTable snapshot={snapshot} viewedId={viewed?.id} onView={setViewedId} />
          </Card>
          <Card>
            <CardTitle className="mb-3">Routing table</CardTitle>
            <RouteTable routes={snapshot.routes} />
          </Card>
        </div>
        {viewed && <InterfaceDetails item={viewed} selection={snapshot.selection} />}
      </div>
    </div>
  );
}
