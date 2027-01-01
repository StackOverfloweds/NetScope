import { X } from "lucide-react";
import { DescriptionList } from "@/components/DescriptionList";
import { Button } from "@/components/ui/button";
import type { TopologyEdge, TopologyMap } from "@/types/models";
import { formatTime } from "@/utils/format";
import { certainty, connections, methods } from "./links";
import { useSetLink } from "./useTopology";

export const labelOf = (map: TopologyMap, id: string) => map.nodes.find((node) => node.id === id)?.label ?? id;

export function Evidence({ edge }: { edge: TopologyEdge }) {
  return (
    <ul className="space-y-2">
      {edge.evidence.map((item, index) => (
        <li key={index} className="break-words">
          <span className="font-medium">{methods[item.method]}:</span> {item.text}
          <span className="text-muted-foreground block text-xs">{formatTime(item.observedAt)}</span>
        </li>
      ))}
    </ul>
  );
}

/** A link drawn by the user can be taken back. */
export function RemoveLink({ edge, map, networkId }: { edge: TopologyEdge; map: TopologyMap; networkId: number }) {
  const setLink = useSetLink(networkId);
  const device = (id: string) => map.nodes.find((node) => node.id === id)?.device?.id;
  const [a, b] = [device(edge.source), device(edge.target)];
  if (!edge.evidence.some((item) => item.method === "user") || a === undefined || b === undefined) return null;
  return (
    <Button variant="outline" disabled={setLink.isPending} onClick={() => setLink.mutate({ a, b, connection: null })}>
      <X aria-hidden /> Remove your connection
    </Button>
  );
}

export function LinkDetails({ edge, map, networkId }: { edge: TopologyEdge; map: TopologyMap; networkId: number }) {
  const style = certainty(edge);
  const end = (id: string, port: string | null) => `${labelOf(map, id)}${port ? `, port ${port}` : ""}`;
  return (
    <div className="space-y-5">
      <h2 className="text-base font-semibold">Connection</h2>
      <DescriptionList
        rows={[
          ["Between", [end(edge.source, edge.sourcePort), end(edge.target, edge.targetPort)]],
          ["Kind", connections[edge.connection].label],
          ["Certainty", `${style.label}: ${style.meaning.toLowerCase()}`],
          ["First seen", formatTime(edge.firstSeenAt)],
          ["Last verified", formatTime(edge.lastVerifiedAt)],
        ]}
      />
      {edge.isStale && <p>This was not verified for a while, so it is shown as less certain.</p>}
      {edge.hasConflict && <p>Other evidence places this device somewhere else, so this is shown as less certain.</p>}
      <section aria-label="Evidence">
        <h3 className="mb-2 font-semibold">Evidence</h3>
        <Evidence edge={edge} />
      </section>
      <RemoveLink edge={edge} map={map} networkId={networkId} />
    </div>
  );
}
