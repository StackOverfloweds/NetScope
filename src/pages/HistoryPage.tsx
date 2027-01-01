import { useState } from "react";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Card, CardTitle } from "@/components/ui/card";
import { Table, Td, Th } from "@/components/ui/table";
import { DeviceDrawer } from "@/features/devices/DeviceDrawer";
import { DeviceTable } from "@/features/devices/DeviceTable";
import { useScanDetail, useScanHistory } from "@/features/scan/useScan";
import type { ScanStatus } from "@/types/models";
import { cn } from "@/utils/cn";
import { formatDuration, formatTime } from "@/utils/format";

const statuses: Record<ScanStatus, string> = {
  running: "Running",
  completed: "Completed",
  cancelled: "Stopped",
  failed: "Failed",
  interrupted: "Interrupted (NetScope closed)",
};

export function HistoryPage() {
  const { data: scans, error } = useScanHistory();
  const [chosen, setChosen] = useState<number>();
  if (error) return <ErrorNotice error={error} />;
  if (!scans) return <p className="text-muted-foreground">Loading scans…</p>;
  if (scans.length === 0) return <Card>No scans yet. Start one in Network Discovery.</Card>;

  const openId = chosen ?? scans[0]!.id;
  return (
    <div className="space-y-4">
      <Card>
        <Table aria-label="Scans">
          <thead>
            <tr>
              <Th>Started</Th>
              <Th>Range</Th>
              <Th>Result</Th>
              <Th className="text-right">Devices</Th>
              <Th className="text-right">Checked</Th>
              <Th className="text-right">Duration</Th>
            </tr>
          </thead>
          <tbody>
            {scans.map((scan) => (
              <tr
                key={scan.id}
                className={cn("cursor-pointer", scan.id === openId ? "bg-accent text-accent-foreground" : "hover:bg-muted")}
                onClick={() => setChosen(scan.id)}
              >
                <Td>
                  <button type="button" aria-pressed={scan.id === openId} className="rounded-sm focus-visible:outline-2">
                    {formatTime(scan.startedAt)}
                  </button>
                </Td>
                <Td>{scan.target}</Td>
                <Td>{statuses[scan.status]}</Td>
                <Td className="text-right">{scan.hostsFound}</Td>
                <Td className="text-right">
                  {scan.hostsProbed} of {scan.hostsTotal}
                </Td>
                <Td className="text-right">{scan.finishedAt === null ? "–" : formatDuration(scan.finishedAt - scan.startedAt)}</Td>
              </tr>
            ))}
          </tbody>
        </Table>
      </Card>
      <ScanResult key={openId} scanId={openId} />
    </div>
  );
}

function ScanResult({ scanId }: { scanId: number }) {
  const { data, error } = useScanDetail(scanId);
  const [deviceId, setDeviceId] = useState<number>();
  if (error) return <ErrorNotice error={error} />;
  if (!data) return <p className="text-muted-foreground">Loading result…</p>;

  const appeared = data.devices.filter((device) => data.appeared.includes(device.id));
  const rest = data.devices.filter((device) => !data.appeared.includes(device.id));
  const groups = [
    { title: "New since the previous scan", devices: appeared },
    { title: "Missing since the previous scan", devices: data.disappeared },
    { title: data.comparedWith === null ? "Devices" : "Also seen before", devices: rest },
  ].filter((group) => group.devices.length > 0);
  return (
    <>
      {data.comparedWith === null && data.scan.status === "completed" && (
        <p className="text-muted-foreground">There is no earlier completed scan of this range to compare with.</p>
      )}
      {groups.length === 0 && <Card>This scan recorded no devices.</Card>}
      {groups.map(({ title, devices }) => (
        <Card key={title}>
          <CardTitle className="mb-3">
            {title} ({devices.length})
          </CardTitle>
          <DeviceTable label={title} devices={devices} onOpen={setDeviceId} />
        </Card>
      ))}
      {deviceId !== undefined && <DeviceDrawer deviceId={deviceId} onClose={() => setDeviceId(undefined)} />}
    </>
  );
}
