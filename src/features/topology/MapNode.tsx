import { Handle, Position, type Node, type NodeProps } from "@xyflow/react";
import { CircleHelp, Cloud, Network } from "lucide-react";
import { memo } from "react";
import { categories } from "@/features/devices/categories";
import type { TopologyNode } from "@/types/models";
import { cn } from "@/utils/cn";
import { NODE } from "./layout";
import { addressOf, isRouterOnPath } from "./pathRouter";

export type MapFlowNode = Node<{ node: TopologyNode }, "map">;

function iconOf(node: TopologyNode) {
  if (node.kind === "internet") return Cloud;
  if (node.kind === "segment") return Network;
  return node.category === "unknown" ? CircleHelp : categories[node.category].icon;
}

function detailOf(node: TopologyNode): string {
  if (node.kind === "segment") return "";
  if (isRouterOnPath(node)) return addressOf(node) === node.label ? "Found by tracing" : addressOf(node)!;
  if (node.kind === "unknown_device") return "Not found by a scan";
  const ip = node.device?.ips[0];
  return [ip === node.label ? null : ip, node.device?.isThisComputer && node.label !== "This computer" ? "This computer" : null].filter(Boolean).join(" · ");
}

const hidden = "!pointer-events-none !left-1/2 !top-1/2 !size-px !min-w-0 !border-0 !bg-transparent";

export const MapNode = memo(function MapNode({ data: { node }, selected }: NodeProps<MapFlowNode>) {
  const Icon = iconOf(node);
  const detail = detailOf(node);
  const isOffline = node.device?.status === "offline";
  return (
    <div
      style={NODE}
      className={cn(
        "bg-card flex items-center gap-2.5 rounded-lg border px-3",
        node.kind === "unknown_device" && !isRouterOnPath(node) && "border-muted-foreground border-dashed",
        node.kind === "segment" && "bg-accent text-accent-foreground",
        selected && "outline-primary outline-2",
      )}
    >
      <Icon className={cn("size-5 shrink-0", isOffline && "opacity-50")} aria-hidden />
      <div className="min-w-0 flex-1 text-left">
        <p className={cn("font-medium", detail === "" ? "line-clamp-2 break-words" : "truncate", isOffline && "text-muted-foreground")} title={node.label}>
          {node.label}
        </p>
        {(detail || isOffline) && (
          <p className="text-muted-foreground truncate text-xs">
            {isOffline && <span className="text-destructive">Offline </span>}
            {detail}
          </p>
        )}
      </div>
      <Handle type="target" position={Position.Top} isConnectable={false} className={hidden} />
      <Handle type="source" position={Position.Top} isConnectable={false} className={hidden} />
    </div>
  );
});
