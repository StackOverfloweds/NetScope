import { Truncated } from "@/components/Truncated";
import { Table, Td, Th } from "@/components/ui/table";
import type { Device } from "@/types/models";
import { formatRtt, formatTime } from "@/utils/format";
import { CategoryLabel } from "./CategoryLabel";
import { StatusLabel } from "./StatusLabel";
import { deviceName } from "./useDevices";

interface Props {
  label: string;
  devices: Device[];
  onOpen: (id: number) => void;
}

export function DeviceTable({ label, devices, onOpen }: Props) {
  return (
    <Table aria-label={label}>
      <thead>
        <tr>
          <Th>Name</Th>
          <Th>IP address</Th>
          <Th>Type</Th>
          <Th>Status</Th>
          <Th>Vendor</Th>
          <Th>MAC address</Th>
          <Th className="text-right">Response</Th>
          <Th>Last seen</Th>
        </tr>
      </thead>
      <tbody>
        {devices.map((device) => (
          <tr key={device.id} className="hover:bg-muted cursor-pointer" onClick={() => onOpen(device.id)}>
            <Td>
              <button type="button" className="rounded-sm font-medium focus-visible:outline-2">
                <Truncated text={deviceName(device) ?? device.ips[0] ?? "Unknown device"} />
              </button>
              {device.isThisComputer && <span className="text-muted-foreground"> (this computer)</span>}
            </Td>
            <Td>{device.ips.join(", ") || "–"}</Td>
            <Td>
              <CategoryLabel category={device.category} />
            </Td>
            <Td>
              <StatusLabel status={device.status} />
            </Td>
            <Td><Truncated text={device.vendor ?? "–"} /></Td>
            <Td>{device.macs.join(", ") || "–"}</Td>
            <Td className="text-right">{formatRtt(device.lastRttUs) ?? "–"}</Td>
            <Td>{formatTime(device.lastSeenAt)}</Td>
          </tr>
        ))}
      </tbody>
    </Table>
  );
}
