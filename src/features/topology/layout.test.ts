import { describe, expect, it } from "vitest";
import type { TopologyEdge, TopologyMap, TopologyNode } from "@/types/models";
import { toSvg } from "./exportMap";
import { layoutMap, linkCorners, NODE, type Layout, type ViewMode } from "./layout";

const node = (id: string, overrides: Partial<TopologyNode> = {}): TopologyNode => ({
  id, kind: "device", label: id, device: null, category: "unknown", position: null, ...overrides,
});
const edge = (source: string, target: string): TopologyEdge => ({
  id: `${source}|${target}`, source, target, connection: "l2_membership", isPhysical: false, confidence: "strong",
  isManual: false, isStale: false, hasConflict: false, sourcePort: null, targetPort: null, evidence: [],
  firstSeenAt: 0, lastVerifiedAt: 0,
});

/** Internet, gateway and the given number of clients. */
function network(clients: number): TopologyMap {
  const names = Array.from({ length: clients }, (_, index) => `c${index}`);
  return {
    nodes: [
      node("internet", { kind: "internet" }), node("gateway", { category: "gateway" }),
      ...names.map((name) => node(name)),
    ],
    edges: [edge("internet", "gateway"), ...names.map((name) => edge("gateway", name))],
    notes: [],
  };
}

function overlaps({ nodes, positions }: Layout): string[] {
  const found: string[] = [];
  nodes.forEach((a, index) => {
    for (const b of nodes.slice(index + 1)) {
      const [p, q] = [positions.get(a.id)!, positions.get(b.id)!];
      if (Math.abs(p.x - q.x) < NODE.width && Math.abs(p.y - q.y) < NODE.height) found.push(`${a.id} ${b.id}`);
    }
  });
  return found;
}

describe("layoutMap", () => {
  it.each<[ViewMode, number]>([
    ["connections", 300], ["hierarchy", 300], ["relationship", 300], ["relationship", 7], ["connections", 0],
  ])("places every node of the %s view without overlap (%i clients)", (mode, clients) => {
    const layout = layoutMap(network(clients), mode, "gateway");
    expect(layout.nodes.every((item) => layout.positions.has(item.id))).toBe(true);
    expect(overlaps(layout)).toEqual([]);
  });

  it("keeps devices apart that have no connection or sit in a loop", () => {
    const map = network(3);
    map.nodes.push(node("alone"), node("x"), node("y"), node("z"));
    map.edges.push(edge("x", "y"), edge("y", "z"), edge("z", "x"));
    expect(overlaps(layoutMap(map, "connections", undefined))).toEqual([]);
  });

  it("uses positions chosen by the user only where nodes can be moved", () => {
    const map = network(1);
    map.nodes[2]!.position = { x: 999, y: 999 };
    expect(layoutMap(map, "connections", undefined).positions.get("c0")).toEqual({ x: 999, y: 999 });
    expect(layoutMap(map, "hierarchy", undefined).positions.get("c0")).not.toEqual({ x: 999, y: 999 });
  });
});

it("keeps dragged cards, but never on top of another one", () => {
  const map = network(6);
  const automatic = layoutMap(map, "connections", undefined).positions;
  const free = { x: -900, y: 40 };
  const move = (id: string, position: { x: number; y: number }) => {
    map.nodes.find((item) => item.id === id)!.position = position;
  };
  move("c0", free);
  move("c1", { x: automatic.get("c2")!.x + 10, y: automatic.get("c2")!.y - 20 });
  // Covers the place that c1 goes back to.
  move("c3", { x: automatic.get("c1")!.x, y: automatic.get("c1")!.y + 30 });
  const layout = layoutMap(map, "connections", undefined);
  expect(overlaps(layout)).toEqual([]);
  expect(layout.positions.get("c0")).toEqual(free);
  expect(layout.positions.get("c1")).toEqual(automatic.get("c1"));
});

it("draws no line of the tree behind another card", () => {
  const layout = layoutMap(network(23), "connections", undefined);
  const center = (id: string) => {
    const { x, y } = layout.positions.get(id)!;
    return { x: x + NODE.width / 2, y: y + NODE.height / 2 };
  };
  for (const { source, target } of layout.edges) {
    const corners = linkCorners(center(source), center(target), layout.isTree);
    corners.slice(1).forEach((end, index) => {
      const start = corners[index]!;
      const [left, right] = [Math.min(start.x, end.x), Math.max(start.x, end.x)];
      const [top, bottom] = [Math.min(start.y, end.y), Math.max(start.y, end.y)];
      for (const [id, card] of layout.positions) {
        if (id === source || id === target) continue;
        const isApart = right <= card.x || left >= card.x + NODE.width || bottom <= card.y || top >= card.y + NODE.height;
        expect(isApart, `${source}-${target} behind ${id}`).toBe(true);
      }
    });
  }
});

it("wraps long names in an export", () => {
  const map = network(0);
  map.nodes[1]!.category = "unknown";
  map.nodes[1]!.label = "Local network 192.0.2.0/24";
  const { svg } = toSvg(layoutMap(map, "connections", undefined));
  expect(svg).toContain(">Local network</text>");
  expect(svg).toContain(">192.0.2.0/24</text>");
});

it("exports valid SVG even with hostile names", () => {
  const map = network(1);
  map.nodes[2]!.label = `<script>"&'`;
  const { svg } = toSvg(layoutMap(map, "connections", undefined));
  const parsed = new DOMParser().parseFromString(svg, "image/svg+xml");
  expect(parsed.querySelector("parsererror")).toBeNull();
  expect(parsed.querySelector("script")).toBeNull();
  expect(parsed.querySelectorAll("polyline")).toHaveLength(2);
});
