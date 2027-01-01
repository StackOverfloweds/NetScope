import type { HealthFactorKind, HistoryRange, MonitorEvent, MonitorStatus, Rating, TargetKind } from "@/types/models";
import { formatDuration } from "@/utils/format";

export const targetKinds: Record<TargetKind, string> = {
  interface: "This computer",
  gateway: "Gateway",
  internet: "Internet",
  dns: "DNS",
  device: "Device",
};

export const ratings: Record<Rating, { label: string; className: string }> = {
  excellent: { label: "Excellent", className: "bg-success" },
  good: { label: "Good", className: "bg-success" },
  fair: { label: "Fair", className: "bg-warning" },
  poor: { label: "Poor", className: "bg-destructive" },
  critical: { label: "Critical", className: "bg-destructive" },
};

export const factors: Record<HealthFactorKind, string> = {
  availability: "Availability",
  latency: "Latency",
  jitter: "Jitter",
  packet_loss: "Packet loss",
  download: "Download speed",
};

export const statuses: Record<MonitorStatus, string> = { stopped: "Not running", running: "Running", paused: "Paused" };

export const ranges: { value: HistoryRange; label: string }[] = [
  { value: "hour", label: "1 hour" },
  { value: "six_hours", label: "6 hours" },
  { value: "day", label: "24 hours" },
  { value: "week", label: "7 days" },
  { value: "month", label: "30 days" },
  { value: "year", label: "1 year" },
];

export function describeEvent(event: MonitorEvent, name: string | undefined): string {
  const subject = event.target === "device" ? (name ?? event.address) : `${targetKinds[event.target]} (${event.address})`;
  if (!event.isRecovery) return `${subject} stopped answering`;
  return `${subject} is back${event.lastedMs === null ? "" : ` after ${formatDuration(event.lastedMs)}`}`;
}
