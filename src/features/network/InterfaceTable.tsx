import { Table, Td, Th } from "@/components/ui/table";
import type { NetworkSnapshot } from "@/types/models";
import { cn } from "@/utils/cn";
import { kinds, statuses } from "./labels";

interface Props {
  snapshot: NetworkSnapshot;
  viewedId: string | undefined;
  onView: (id: string) => void;
}

export function InterfaceTable({ snapshot, viewedId, onView }: Props) {
  return (
    <Table aria-label="Network interfaces">
      <thead>
        <tr>
          <Th>Interface</Th>
          <Th>Type</Th>
          <Th>Status</Th>
          <Th>IPv4</Th>
        </tr>
      </thead>
      <tbody>
        {snapshot.interfaces.map((item) => {
          const { label, icon: Icon } = kinds[item.kind];
          const status = statuses[item.status];
          const viewed = item.id === viewedId;
          return (
            <tr
              key={item.id}
              className={cn("cursor-pointer", viewed ? "bg-accent text-accent-foreground" : "hover:bg-muted")}
              onClick={() => onView(item.id)}
            >
              <Td>
                <button type="button" aria-pressed={viewed} className="rounded-sm font-medium focus-visible:outline-2">
                  {item.name}
                </button>
                {item.id === snapshot.selection?.interfaceId && (
                  <span className="bg-primary text-primary-foreground ml-2 rounded px-1.5 py-0.5 text-xs">In use</span>
                )}
              </Td>
              <Td>
                <span className="flex items-center gap-2 whitespace-nowrap">
                  <Icon className="size-4" aria-hidden /> {label}
                </span>
              </Td>
              <Td>
                <span className="flex items-center gap-2 whitespace-nowrap">
                  <span className={cn("size-2 rounded-full", status.dot)} aria-hidden /> {status.label}
                </span>
              </Td>
              <Td>{item.ipv4.map((ip) => `${ip.address}/${ip.prefixLength}`).join(", ") || "–"}</Td>
            </tr>
          );
        })}
      </tbody>
    </Table>
  );
}
