import { Download } from "lucide-react";
import { useMemo, useState } from "react";
import { Link, useSearchParams } from "react-router";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { Card } from "@/components/ui/card";
import { SelectField } from "@/components/ui/field";
import { DeviceDrawer } from "@/features/devices/DeviceDrawer";
import { findCurrentNetwork, useNetworks } from "@/features/devices/useDevices";
import { selectedInterface, useNetwork } from "@/features/network/useNetwork";
import { toPng, toSvg } from "@/features/topology/exportMap";
import { layoutMap, type ViewMode } from "@/features/topology/layout";
import { Legend } from "@/features/topology/Legend";
import { LinkDetails } from "@/features/topology/LinkDetails";
import { NodeDetails } from "@/features/topology/NodeDetails";
import { SnmpProfiles } from "@/features/topology/SnmpProfiles";
import { TopologyCanvas, type Selection } from "@/features/topology/TopologyCanvas";
import { UpdatePanel } from "@/features/topology/UpdatePanel";
import { usePlaceNode, useResetPositions, useTopology } from "@/features/topology/useTopology";
import { topologyService } from "@/services/topology";
import { useNotifications } from "@/stores/notifications";
import type { ExportFormat, TopologyMap } from "@/types/models";
import { toAppError } from "@/utils/errors";

const modes: { value: ViewMode; label: string }[] = [
  { value: "connections", label: "Connections" },
  { value: "hierarchy", label: "Hierarchy" },
  { value: "relationship", label: "One device" },
  { value: "subnets", label: "IP ranges" },
];

export function TopologyPage() {
  const { data: networks, error: networksError } = useNetworks();
  const { data: snapshot } = useNetwork();
  const [chosen, setChosen] = useState<number>();
  const current = networks && findCurrentNetwork(networks, snapshot && selectedInterface(snapshot));
  const networkId = chosen ?? current?.id ?? networks?.[0]?.id;
  // Two networks can look the same from here. The backend compares the gateway itself.
  const isConnected = networks?.some(
    (network) => network.id === networkId && findCurrentNetwork([network], snapshot && selectedInterface(snapshot)),
  );
  const { data: map, error } = useTopology(networkId);

  if (networksError ?? error) return <ErrorNotice error={networksError ?? error} />;
  if (!networks) return <p className="text-muted-foreground">Loading the map…</p>;
  if (networkId === undefined) {
    return (
      <Card>
        <p>The map is made from scanned devices, and there are none yet.</p>
        <Link to="/discovery" className="text-primary mt-1 inline-block underline underline-offset-4">
          Scan your network in Network Discovery
        </Link>
      </Card>
    );
  }
  return (
    <div className="space-y-4">
      <Card className="space-y-4">
        <UpdatePanel key={networkId} networkId={networkId} scannedAt={networks.find((network) => network.id === networkId)?.lastSeenAt ?? 0} isCurrent={isConnected === true} />
        {networks.length > 1 && (
          <div className="max-w-sm">
            <SelectField label="Network" value={networkId} onChange={(event) => setChosen(Number(event.target.value))}>
              {networks.map((network) => (
                <option key={network.id} value={network.id}>
                  {[network.label, network.cidr].filter(Boolean).join(" – ")}
                  {network.id === current?.id ? " (current)" : ""}
                </option>
              ))}
            </SelectField>
          </div>
        )}
      </Card>
      {map ? <MapView key={networkId} map={map} networkId={networkId} /> : <p className="text-muted-foreground">Loading the map…</p>}
    </div>
  );
}

function MapView({ map, networkId }: { map: TopologyMap; networkId: number }) {
  const [params] = useSearchParams();
  const asked = params.get("device");
  const [mode, setMode] = useState<ViewMode>(asked ? "relationship" : "connections");
  const [selection, setSelection] = useState<Selection | undefined>(
    asked ? { type: "node", id: `device:${asked}` } : undefined,
  );
  const ownDevice = map.nodes.find((node) => node.device?.isThisComputer)?.id ?? map.nodes[0]?.id;
  const [focus, setFocus] = useState(asked ? `device:${asked}` : ownDevice);
  const [openDevice, setOpenDevice] = useState<number>();
  const [showsSnmp, setShowsSnmp] = useState(false);
  const place = usePlaceNode(networkId);
  const reset = useResetPositions(networkId);
  const layout = useMemo(() => layoutMap(map, mode, focus), [map, mode, focus]);

  const node = selection?.type === "node" ? map.nodes.find((item) => item.id === selection.id) : undefined;
  const edge = selection?.type === "edge" ? map.edges.find((item) => item.id === selection.id) : undefined;
  return (
    <>
      <div className="flex flex-wrap items-center gap-2">
        <div role="group" aria-label="View" className="flex gap-1">
          {modes.map(({ value, label }) => (
            <Button key={value} variant={mode === value ? "default" : "outline"} aria-pressed={mode === value} onClick={() => setMode(value)}>
              {label}
            </Button>
          ))}
        </div>
        {mode === "relationship" && (
          <select
            aria-label="Device"
            className="bg-background h-9 max-w-56 rounded-md border px-3"
            value={focus}
            onChange={(event) => {
              setFocus(event.target.value);
              setSelection({ type: "node", id: event.target.value });
            }}
          >
            {map.nodes.map((item) => (
              <option key={item.id} value={item.id}>
                {item.label}
              </option>
            ))}
          </select>
        )}
        {mode === "connections" && map.nodes.some((item) => item.position) && (
          <Button variant="outline" disabled={reset.isPending} onClick={() => reset.mutate(undefined)}>
            Reset layout
          </Button>
        )}
        <div className="ml-auto flex gap-1">
          <Button variant="outline" onClick={() => setShowsSnmp(true)}>
            SNMP profiles
          </Button>
          <ExportButtons map={map} layout={layout} />
        </div>
      </div>
      {map.notes.map((note) => (
        <p key={note}>{note}</p>
      ))}
      <div className="flex items-stretch gap-4">
        <div aria-label="Network map" role="region" className="bg-card h-[34rem] min-w-0 flex-1 rounded-lg border">
          {/* A new view, or a map with other devices or connections, starts zoomed to fit. */}
          <TopologyCanvas
            key={[mode, ...[...layout.nodes, ...layout.edges].map((item) => item.id)].join(" ")}
            layout={layout}
            selection={selection}
            isArrangeable={mode === "connections"}
            onSelect={setSelection}
            onPlace={(id, position) => place.mutate({ node: id, position })}
          />
        </div>
        {(node ?? edge) && (
          <Card className="h-[34rem] w-80 shrink-0 overflow-y-auto">
            {node && (
              <NodeDetails
                node={node}
                map={map}
                networkId={networkId}
                onOpenDevice={setOpenDevice}
                onFocus={() => {
                  setFocus(node.id);
                  setMode("relationship");
                }}
              />
            )}
            {edge && <LinkDetails edge={edge} map={map} networkId={networkId} />}
          </Card>
        )}
      </div>
      {mode !== "subnets" && <Legend />}
      {openDevice !== undefined && <DeviceDrawer deviceId={openDevice} onClose={() => setOpenDevice(undefined)} />}
      {showsSnmp && <SnmpProfiles onClose={() => setShowsSnmp(false)} />}
    </>
  );
}

function ExportButtons({ map, layout }: { map: TopologyMap; layout: ReturnType<typeof layoutMap> }) {
  const notify = useNotifications((state) => state.notify);
  const [isBusy, setIsBusy] = useState(false);
  const save = async (format: ExportFormat) => {
    setIsBusy(true);
    try {
      const content =
        format === "png" ? await toPng(layout) : format === "svg" ? toSvg(layout).svg : JSON.stringify(map, null, 2);
      notify("info", `Saved to ${await topologyService.saveExport(format, content)}`);
    } catch (error) {
      notify("error", `The map was not exported. ${toAppError(error).message}`);
    } finally {
      setIsBusy(false);
    }
  };
  return (
    <>
      {(["png", "svg", "json"] as const).map((format) => (
        <Button key={format} variant="outline" disabled={isBusy} aria-label={`Export ${format.toUpperCase()}`} onClick={() => void save(format)}>
          <Download aria-hidden /> {format.toUpperCase()}
        </Button>
      ))}
    </>
  );
}
