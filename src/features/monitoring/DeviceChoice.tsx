import { Link } from "react-router";
import { ErrorNotice } from "@/components/ErrorNotice";
import { StatusLabel } from "@/features/devices/StatusLabel";
import { deviceName, useDevices } from "@/features/devices/useDevices";
import { useMonitoredDevices, useSetMonitored } from "./useMonitoring";

export const MOST_DEVICES = 50;

export function DeviceChoice({ networkId }: { networkId: number | undefined }) {
  const { data: devices, error } = useDevices(networkId);
  const { data: monitored } = useMonitoredDevices(networkId);
  const change = useSetMonitored();
  if (error) return <ErrorNotice error={error} />;
  const others = devices?.filter((device) => !device.isThisComputer && device.category !== "gateway" && device.ips.length > 0) ?? [];
  if (others.length === 0) {
    return (
      <p className="text-muted-foreground">
        No devices are known in this network.{" "}
        <Link to="/discovery" className="text-primary underline underline-offset-4">
          Scan it in Network Discovery
        </Link>
      </p>
    );
  }
  const chosen = new Set(monitored);
  return (
    <ul className="grid max-h-72 grid-cols-[repeat(auto-fill,minmax(16rem,1fr))] gap-x-6 gap-y-2 overflow-y-auto">
      {others.map((device) => (
        <li key={device.id}>
          <label className="flex items-start gap-3">
            <input
              type="checkbox"
              className="accent-primary mt-0.5 size-4 shrink-0"
              checked={chosen.has(device.id)}
              disabled={!monitored || change.isPending || (!chosen.has(device.id) && chosen.size >= MOST_DEVICES)}
              onChange={(event) => change.mutate({ deviceId: device.id, isMonitored: event.target.checked })}
            />
            <span className="min-w-0 break-words">
              {deviceName(device) ?? device.ips[0]}
              <span className="text-muted-foreground flex gap-3">
                {device.ips[0]} <StatusLabel status={device.status} />
              </span>
            </span>
          </label>
        </li>
      ))}
    </ul>
  );
}
