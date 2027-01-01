import type { TopologyNode } from "@/types/models";

/** Found by tracing the path, not by a scan. */
export const isRouterOnPath = (node: TopologyNode) => node.id.startsWith("hop:");
