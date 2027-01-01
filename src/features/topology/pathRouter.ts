import type { TopologyNode } from "@/types/models";

/** Found by tracing the path, not by a scan. */
export const isRouterOnPath = (node: TopologyNode) => node.id.startsWith("hop:");

/** The address of a device, or of a router that was only found by tracing. */
export const addressOf = (node: TopologyNode) =>
  isRouterOnPath(node) ? node.id.replace("hop:", "") : node.device?.ips[0];
