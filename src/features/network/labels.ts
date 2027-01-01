import { Box, Cable, CircleHelp, Repeat, ShieldCheck, Wifi, type LucideIcon } from "lucide-react";
import type { InterfaceKind, LinkStatus } from "@/types/models";

export const kinds: Record<InterfaceKind, { label: string; icon: LucideIcon }> = {
  ethernet: { label: "Ethernet", icon: Cable },
  wifi: { label: "WiFi", icon: Wifi },
  virtual: { label: "Virtual", icon: Box },
  vpn: { label: "VPN", icon: ShieldCheck },
  loopback: { label: "Loopback", icon: Repeat },
  unknown: { label: "Unknown", icon: CircleHelp },
};

export const statuses: Record<LinkStatus, { label: string; dot: string }> = {
  up: { label: "Connected", dot: "bg-success" },
  no_link: { label: "Not connected", dot: "bg-muted-foreground" },
  disabled: { label: "Disabled", dot: "border border-muted-foreground" },
};
