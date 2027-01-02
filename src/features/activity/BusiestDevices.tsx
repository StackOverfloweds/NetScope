import { Card, CardTitle } from "@/components/ui/card";
import { Table, Td, Th } from "@/components/ui/table";
import type { ActivityReport } from "@/types/models";
import { formatBytes } from "@/utils/format";
import { bytesOf, shareText } from "./labels";

interface Props {
  devices: ActivityReport["devices"];
  nameOf: (device: ActivityReport["devices"][number]) => string;
  onChoose: (client: string) => void;
}

export function BusiestDevices({ devices, nameOf, onChoose }: Props) {
  const total = devices.reduce((sum, device) => sum + bytesOf(device), 0);
  return (
    <Card>
      <CardTitle className="mb-3">Busiest devices</CardTitle>
      <div className="max-h-112 overflow-y-auto">
        <Table aria-label="Busiest devices">
          <thead>
            <tr>
              <Th>Device</Th>
              <Th className="text-right">Download</Th>
              <Th className="text-right">Upload</Th>
              <Th className="text-right">Share</Th>
            </tr>
          </thead>
          <tbody>
            {devices.map((device) => (
              <tr key={device.client} className="hover:bg-muted cursor-pointer" onClick={() => onChoose(device.client)}>
                <Td>
                  <button type="button" className="rounded-sm text-left font-medium focus-visible:outline-2">
                    {nameOf(device)}
                  </button>
                </Td>
                <Td className="text-right whitespace-nowrap tabular-nums">{formatBytes(device.rxBytes)}</Td>
                <Td className="text-right whitespace-nowrap tabular-nums">{formatBytes(device.txBytes)}</Td>
                <Td className="text-right tabular-nums">{shareText(bytesOf(device), total)}</Td>
              </tr>
            ))}
          </tbody>
        </Table>
      </div>
    </Card>
  );
}
