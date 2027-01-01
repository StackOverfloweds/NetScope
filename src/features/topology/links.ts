import type { Confidence, ConnectionType, EvidenceMethod, TopologyEdge } from "@/types/models";

/** Color tells the kind of connection, the line style how certain it is. */
export const connections: Record<ConnectionType, { label: string; color: string; exportColor: string }> = {
  ethernet: { label: "Cable", color: "var(--link-ethernet)", exportColor: "#2a62b8" },
  wireless: { label: "WiFi", color: "var(--link-wireless)", exportColor: "#8a3fb5" },
  unknown: { label: "Physical, type unknown", color: "var(--link-ethernet)", exportColor: "#2a62b8" },
  l2_membership: { label: "Same local network", color: "var(--link-network)", exportColor: "#6b7680" },
  l3_gateway: { label: "Route to the Internet", color: "var(--link-route)", exportColor: "#a8641a" },
  l3_hop: { label: "Router to router", color: "var(--link-route)", exportColor: "#a8641a" },
};

export const confidences: Record<Confidence, { label: string; meaning: string; width: number; dash?: string }> = {
  confirmed: { label: "Confirmed", meaning: "A device reported this link itself", width: 3 },
  strong: { label: "Strong", meaning: "Observed directly, or several hints agree", width: 1.75 },
  weak: { label: "Weak", meaning: "Only one indirect hint", width: 1.75, dash: "7 5" },
  unknown: { label: "Unknown", meaning: "Too old or too contradictory", width: 1.75, dash: "2 5" },
};

const manual = { label: "Added by you", meaning: "Not checked by NetScope", width: 1.75, dash: "14 4 2 4" };

export const certainty = (edge: Pick<TopologyEdge, "confidence" | "isManual">) =>
  edge.isManual ? manual : confidences[edge.confidence];

export const manualCertainty = manual;

export const methods: Record<EvidenceMethod, string> = {
  arp: "ARP",
  route: "Routing table",
  traceroute: "Traceroute",
  lldp: "LLDP",
  snmp_lldp: "SNMP (LLDP)",
  snmp_cdp: "SNMP (CDP)",
  snmp_fdb: "SNMP (switch ports)",
  wifi_assoc: "WiFi connection",
  user: "You",
};
