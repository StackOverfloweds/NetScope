import "@xyflow/react/dist/style.css";
import {
  Background, Controls, MiniMap, ReactFlow, useNodesState, type Edge, type Node, type NodeProps,
} from "@xyflow/react";
import { useEffect, useMemo } from "react";
import type { Position } from "@/types/models";
import type { Layout } from "./layout";
import { certainty, connections } from "./links";
import { MapNode, type MapFlowNode } from "./MapNode";

type GroupNode = Node<{ label: string }, "range">;

const RangeNode = ({ data }: NodeProps<GroupNode>) => (
  <div className="bg-muted/60 size-full rounded-lg border px-4 py-3 font-semibold">{data.label}</div>
);
const nodeTypes = { map: MapNode, range: RangeNode };

export interface Selection {
  type: "node" | "edge";
  id: string;
}

interface Props {
  layout: Layout;
  selection: Selection | undefined;
  isArrangeable: boolean;
  onSelect: (selection: Selection | undefined) => void;
  onPlace: (node: string, position: Position) => void;
}

export function TopologyCanvas({ layout, selection, isArrangeable, onSelect, onPlace }: Props) {
  const initial = useMemo<(MapFlowNode | GroupNode)[]>(
    () => [
      ...layout.groups.map<GroupNode>(({ id, label, x, y, width, height }) => ({
        id, type: "range", position: { x, y }, data: { label }, style: { width, height },
        selectable: false, focusable: false, draggable: false, zIndex: -1,
      })),
      ...layout.nodes.map<MapFlowNode>((node) => ({
        id: node.id, type: "map", position: layout.positions.get(node.id)!, data: { node }, ariaLabel: node.label,
      })),
    ],
    [layout],
  );
  const [nodes, setNodes, onNodesChange] = useNodesState(initial);
  useEffect(() => setNodes(initial), [initial, setNodes]);

  const edges = useMemo<Edge[]>(
    () =>
      layout.edges.map((edge) => {
        const style = certainty(edge);
        const isSelected = selection?.type === "edge" && selection.id === edge.id;
        return {
          id: edge.id,
          source: edge.source,
          target: edge.target,
          type: "straight",
          interactionWidth: 16,
          ariaLabel: `${connections[edge.connection].label}, ${style.label}`,
          style: {
            stroke: connections[edge.connection].color,
            strokeWidth: style.width + (isSelected ? 2 : 0),
            ...(style.dash ? { strokeDasharray: style.dash } : {}),
          },
        };
      }),
    [layout, selection],
  );
  const shown = useMemo(
    () => nodes.map((node) => ({ ...node, selected: selection?.type === "node" && selection.id === node.id })),
    [nodes, selection],
  );

  return (
    <ReactFlow
      nodes={shown}
      edges={edges}
      nodeTypes={nodeTypes}
      onNodesChange={onNodesChange}
      onNodeClick={(_, node) => node.type === "map" && onSelect({ type: "node", id: node.id })}
      onEdgeClick={(_, edge) => onSelect({ type: "edge", id: edge.id })}
      onPaneClick={() => onSelect(undefined)}
      onNodeDragStop={(_, node) => onPlace(node.id, node.position)}
      nodesDraggable={isArrangeable}
      nodesConnectable={false}
      elevateNodesOnSelect={false}
      deleteKeyCode={null}
      minZoom={0.05}
      fitView
      fitViewOptions={{ padding: { x: "56px", y: "24px" }, maxZoom: 1 }}
      onlyRenderVisibleElements
    >
      <Background gap={24} />
      <Controls showInteractive={false} />
      {layout.nodes.length > 40 && <MiniMap pannable zoomable />}
    </ReactFlow>
  );
}
