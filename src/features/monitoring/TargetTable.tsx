import { Table, Td, Th } from "@/components/ui/table";
import { lossOf } from "@/features/diagnostics/Figures";
import type { TargetState } from "@/types/models";
import { cn } from "@/utils/cn";
import { formatRtt, formatTime } from "@/utils/format";
import { targetKinds } from "./labels";

export const keyOf = (target: { kind: string; deviceId: number | null }) => `${target.kind} ${target.deviceId ?? ""}`;

interface Props {
  targets: TargetState[];
  names: Map<number, string>;
  openKey: string;
  onOpen: (target: TargetState) => void;
}

const status = (isUp: boolean | null) => (isUp === null ? "Unknown" : isUp ? "Available" : "Not available");

export function TargetTable({ targets, names, openKey, onOpen }: Props) {
  return (
    <Table aria-label="What is checked">
      <thead>
        <tr>
          <Th>Name</Th>
          <Th>Address</Th>
          <Th>Status</Th>
          <Th>Since</Th>
          <Th className="text-right">Average</Th>
          <Th className="text-right">Jitter</Th>
          <Th className="text-right">Packet loss</Th>
        </tr>
      </thead>
      <tbody>
        {targets.map((target) => {
          const { summary, kind, deviceId, isUp } = target;
          const name = (deviceId !== null && names.get(deviceId)) || targetKinds[kind];
          const isOpen = keyOf(target) === openKey;
          const hasChart = kind !== "interface";
          return (
            <tr
              key={keyOf(target)}
              className={cn(hasChart && "cursor-pointer", isOpen ? "bg-accent text-accent-foreground" : hasChart && "hover:bg-muted")}
              onClick={() => hasChart && onOpen(target)}
            >
              <Td>
                {hasChart ? (
                  <button type="button" aria-pressed={isOpen} className="rounded-sm font-medium focus-visible:outline-2">
                    {name}
                  </button>
                ) : (
                  <span className="font-medium">{name}</span>
                )}
              </Td>
              <Td className="select-text">{target.address}</Td>
              <Td>
                <span className="flex items-center gap-2 whitespace-nowrap">
                  <span
                    className={cn("size-2 rounded-full", isUp === null ? "border-muted-foreground border" : isUp ? "bg-success" : "bg-destructive")}
                    aria-hidden
                  />
                  {status(isUp)}
                </span>
              </Td>
              <Td>{target.since === null ? "–" : formatTime(target.since)}</Td>
              <Td className="text-right">{formatRtt(summary.avgUs) ?? "–"}</Td>
              <Td className="text-right">{formatRtt(summary.jitterUs) ?? "–"}</Td>
              <Td className="text-right">{lossOf(summary) ?? "–"}</Td>
            </tr>
          );
        })}
      </tbody>
    </Table>
  );
}
