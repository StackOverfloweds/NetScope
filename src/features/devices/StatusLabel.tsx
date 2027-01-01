import type { DeviceStatus } from "@/types/models";
import { cn } from "@/utils/cn";

const styles: Record<DeviceStatus, { label: string; dot: string }> = {
  online: { label: "Online", dot: "bg-success" },
  offline: { label: "Offline", dot: "bg-destructive" },
  unknown: { label: "Unknown", dot: "border border-muted-foreground" },
};

export function StatusLabel({ status }: { status: DeviceStatus }) {
  const { label, dot } = styles[status];
  return (
    <span className="flex items-center gap-2 whitespace-nowrap">
      <span className={cn("size-2 rounded-full", dot)} aria-hidden /> {label}
    </span>
  );
}
