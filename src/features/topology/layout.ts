import type { TopologyEdge, TopologyMap, TopologyNode } from "@/types/models";

export type ViewMode = "connections" | "hierarchy" | "relationship" | "subnets";

export const NODE = { width: 184, height: 56 };
const GAP = { x: 28, y: 28 };
const LEVEL = 64;
const WIDEST_ROW = 12;

export interface Point {
  x: number;
  y: number;
}

/**
 * Corners of a line between the centers of two cards. In the tree, lines run between the cards: down
 * to the space below the parent, along it, and down beside the column. Behind a card, a line to the
 * next row would look like a link to that card.
 */
export function linkCorners(a: Point, b: Point, isTree: boolean): Point[] {
  const [upper, lower] = a.y <= b.y ? [a, b] : [b, a];
  const gap = lower.y - upper.y - NODE.height;
  if (!isTree || gap < LEVEL) return [a, b];
  const bus = upper.y + NODE.height / 2 + LEVEL / 2;
  if (gap < LEVEL + NODE.height) return [upper, { x: upper.x, y: bus }, { x: lower.x, y: bus }, lower];
  const rail = lower.x - NODE.width / 2 - GAP.x / 2;
  return [upper, { x: upper.x, y: bus }, { x: rail, y: bus }, { x: rail, y: lower.y }, lower];
}

export interface Group extends Point {
  id: string;
  label: string;
  width: number;
  height: number;
}

export interface Layout {
  nodes: TopologyNode[];
  edges: TopologyEdge[];
  positions: Map<string, Point>;
  groups: Group[];
  /** Lines follow the tree instead of taking the shortest way. */
  isTree: boolean;
}

const columnsFor = (count: number) => Math.min(WIDEST_ROW, Math.max(1, Math.ceil(Math.sqrt(count * 2))));

/** Sorts by address, so that the order does not change between updates. */
function byAddress(a: TopologyNode, b: TopologyNode): number {
  const key = (node: TopologyNode) =>
    (node.device?.ips[0] ?? "").split(".").reduce((sum, part) => sum * 256 + Number(part), 0);
  return key(a) - key(b) || a.id.localeCompare(b.id);
}

const width = (columns: number) => columns * (NODE.width + GAP.x) - GAP.x;

function placeGrid(nodes: TopologyNode[], origin: Point, columns: number, positions: Map<string, Point>): number {
  nodes.forEach((node, index) =>
    positions.set(node.id, {
      x: origin.x + (index % columns) * (NODE.width + GAP.x),
      y: origin.y + Math.floor(index / columns) * (NODE.height + GAP.y),
    }),
  );
  return Math.ceil(nodes.length / columns) * (NODE.height + GAP.y);
}

function neighborsOf(edges: TopologyEdge[]): Map<string, string[]> {
  const neighbors = new Map<string, string[]>();
  for (const { source, target } of edges) {
    neighbors.set(source, [...(neighbors.get(source) ?? []), target]);
    neighbors.set(target, [...(neighbors.get(target) ?? []), source]);
  }
  return neighbors;
}

/** A tree from the Internet downwards. Devices without anything behind them form a compact block. */
function connectionsLayout(map: TopologyMap): Map<string, Point> {
  const positions = new Map<string, Point>();
  const byId = new Map(map.nodes.map((node) => [node.id, node]));
  const neighbors = neighborsOf(map.edges);
  const children = new Map<string, TopologyNode[]>();
  const seen = new Set<string>();

  const grow = (root: string) => {
    seen.add(root);
    const queue = [root];
    for (const id of queue) {
      const found = (neighbors.get(id) ?? []).filter((next) => !seen.has(next));
      found.forEach((next) => seen.add(next));
      children.set(id, [...new Set(found)].map((next) => byId.get(next)!).sort(byAddress));
      queue.push(...found);
    }
  };
  const isLeaf = (node: TopologyNode) => (children.get(node.id) ?? []).length === 0;

  const measure = (id: string): number => {
    const below = children.get(id) ?? [];
    const leaves = below.filter(isLeaf);
    const blocks = below.filter((node) => !isLeaf(node)).map((node) => measure(node.id));
    if (leaves.length > 0) blocks.push(width(columnsFor(leaves.length)));
    const sum = blocks.reduce((total, block) => total + block + GAP.x, -GAP.x);
    return Math.max(NODE.width, sum);
  };
  const place = (id: string, left: number, top: number) => {
    const total = measure(id);
    positions.set(id, { x: left + (total - NODE.width) / 2, y: top });
    const below = children.get(id) ?? [];
    const leaves = below.filter(isLeaf);
    let x = left;
    for (const node of below.filter((item) => !isLeaf(item))) {
      place(node.id, x, top + NODE.height + LEVEL);
      x += measure(node.id) + GAP.x;
    }
    placeGrid(leaves, { x, y: top + NODE.height + LEVEL }, columnsFor(leaves.length), positions);
  };

  const connected = map.nodes.filter((node) => neighbors.has(node.id));
  const roots = [...connected].sort(
    (a, b) =>
      Number(b.kind === "internet") - Number(a.kind === "internet") ||
      Number(b.category === "gateway") - Number(a.category === "gateway"),
  );
  let left = 0;
  for (const root of roots) {
    if (seen.has(root.id)) continue;
    grow(root.id);
    place(root.id, left, 0);
    left += measure(root.id) + GAP.x * 3;
  }
  placeAlone(map, neighbors, positions);
  return positions;
}

/** Devices without any known connection go below the map. */
function placeAlone(map: TopologyMap, neighbors: Map<string, string[]>, positions: Map<string, Point>) {
  const bottom = Math.max(0, ...[...positions.values()].map((position) => position.y + NODE.height));
  const alone = map.nodes.filter((node) => !neighbors.has(node.id)).sort(byAddress);
  placeGrid(alone, { x: 0, y: bottom === 0 ? 0 : bottom + LEVEL }, columnsFor(alone.length), positions);
}

/** Level in the hierarchy: Internet, routers, the network itself, switches and access points, the rest. */
function level(node: TopologyNode): number {
  if (node.kind === "internet") return 0;
  if (node.kind === "segment") return 2;
  if (node.category === "router" || node.category === "gateway") return 1;
  if (node.category === "switch" || node.category === "access_point" || node.id.startsWith("port:")) return 3;
  return 4;
}

function hierarchyLayout(map: TopologyMap): Map<string, Point> {
  const positions = new Map<string, Point>();
  let top = 0;
  for (let wanted = 0; wanted <= 4; wanted++) {
    const row = map.nodes.filter((node) => level(node) === wanted).sort(byAddress);
    if (row.length === 0) continue;
    const columns = Math.min(row.length, WIDEST_ROW);
    top += placeGrid(row, { x: -width(columns) / 2, y: top }, columns, positions) + LEVEL / 2;
  }
  return positions;
}

/** One device in the middle, and everything it is directly connected to around it. */
function relationshipLayout(map: TopologyMap, focus: string): Layout {
  const edges = map.edges.filter((edge) => edge.source === focus || edge.target === focus);
  const shown = new Set([focus, ...edges.flatMap((edge) => [edge.source, edge.target])]);
  const nodes = map.nodes.filter((node) => shown.has(node.id));
  const around = nodes.filter((node) => node.id !== focus).sort(byAddress);
  const positions = new Map<string, Point>([[focus, { x: 0, y: 0 }]]);
  if (around.length > WIDEST_ROW) {
    const columns = columnsFor(around.length);
    placeGrid(around, { x: (NODE.width - width(columns)) / 2, y: NODE.height + LEVEL }, columns, positions);
  } else {
    const radius = Math.max(220, (around.length * (NODE.width + GAP.x)) / (2 * Math.PI));
    around.forEach((node, index) => {
      const angle = (2 * Math.PI * index) / around.length - Math.PI / 2;
      positions.set(node.id, { x: Math.cos(angle) * radius * 1.3, y: Math.sin(angle) * radius * 0.8 });
    });
  }
  return { nodes, edges, positions, groups: [], isTree: false };
}

/** Devices per /24 range. Makes no claim about connections, so it has no lines. */
function subnetLayout(map: TopologyMap): Layout {
  const ranges = new Map<string, TopologyNode[]>();
  const nodes = map.nodes.filter((node) => node.device).sort(byAddress);
  for (const node of nodes) {
    const ip = node.device?.ips[0];
    const range = ip ? `${ip.split(".").slice(0, 3).join(".")}.0/24` : "No address";
    ranges.set(range, [...(ranges.get(range) ?? []), node]);
  }
  const positions = new Map<string, Point>();
  const groups: Group[] = [];
  let y = 0;
  for (const [range, members] of ranges) {
    const columns = Math.min(8, columnsFor(members.length));
    const height = placeGrid(members, { x: GAP.x, y: y + 44 }, columns, positions);
    groups.push({
      id: `range:${range}`,
      label: `${range} (${members.length})`,
      x: 0,
      y,
      width: width(columns) + GAP.x * 2,
      height: height + 44,
    });
    y += height + 44 + GAP.y * 2;
  }
  return { nodes, edges: [], positions, groups, isTree: false };
}

const covers = (a: Point, b: Point) => Math.abs(a.x - b.x) < NODE.width && Math.abs(a.y - b.y) < NODE.height;

/** Moves cards to where the user dragged them, except where they would cover another card. */
function arrangedByHand(map: TopologyMap, automatic: Map<string, Point>): Map<string, Point> {
  const positions = new Map(automatic);
  const moved = new Set<string>();
  for (const { id, position } of map.nodes) {
    if (!position || position.x === null || position.y === null) continue;
    positions.set(id, { x: position.x, y: position.y });
    moved.add(id);
  }
  const isCovering = (id: string) =>
    [...positions].some(([other, point]) => other !== id && covers(point, positions.get(id)!));
  // A card that goes back can meet another moved one, so this repeats until nothing is covered.
  for (let id = [...moved].find(isCovering); id !== undefined; id = [...moved].find(isCovering)) {
    moved.delete(id);
    positions.set(id, automatic.get(id)!);
  }
  return positions;
}

export function layoutMap(map: TopologyMap, mode: ViewMode, focus: string | undefined): Layout {
  if (mode === "relationship" && focus && map.nodes.some((node) => node.id === focus)) {
    return relationshipLayout(map, focus);
  }
  if (mode === "subnets") return subnetLayout(map);
  if (mode === "hierarchy") return { ...map, positions: hierarchyLayout(map), groups: [], isTree: false };
  // Lines share their first part. Drawn last, the plain ones keep that part in one color.
  const isPlain = (edge: TopologyEdge) => Number(edge.connection === "l2_membership");
  const edges = [...map.edges].sort((a, b) => isPlain(a) - isPlain(b));
  return { ...map, edges, positions: arrangedByHand(map, connectionsLayout(map)), groups: [], isTree: true };
}
