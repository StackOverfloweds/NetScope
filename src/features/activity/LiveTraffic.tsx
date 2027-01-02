import { Card, CardTitle } from "@/components/ui/card";
import { Table, Td, Th } from "@/components/ui/table";
import type { LiveUse } from "@/types/models";
import { formatSpeed } from "@/utils/format";
import { categories } from "./labels";

const MOST = 15;
const total = (uses: LiveUse[], direction: "rxBps" | "txBps") => uses.reduce((sum, use) => sum + use[direction], 0);

/** What uses the line at this moment, biggest first. */
export function LiveTraffic({ live, title, nameOf }: { live: LiveUse[]; title: string; nameOf: (client: string) => string }) {
  return (
    <Card>
      <div className="mb-3 flex flex-wrap items-baseline justify-between gap-2">
        <CardTitle>{title}</CardTitle>
        <p className="tabular-nums">
          Download <strong>{formatSpeed(total(live, "rxBps"))}</strong>, upload <strong>{formatSpeed(total(live, "txBps"))}</strong>
        </p>
      </div>
      {live.length === 0 ? (
        <p className="text-muted-foreground">No traffic yet.</p>
      ) : (
        <Table aria-label={title}>
          <thead>
            <tr>
              <Th>Device</Th>
              <Th>Service</Th>
              <Th>Kind</Th>
              <Th className="text-right">Download</Th>
              <Th className="text-right">Upload</Th>
            </tr>
          </thead>
          <tbody>
            {live.slice(0, MOST).map(({ client, label, category, rxBps, txBps }) => (
              <tr key={`${client} ${category} ${label}`}>
                <Td>{nameOf(client)}</Td>
                <Td className="font-medium break-all">{label}</Td>
                <Td className="whitespace-nowrap">{categories[category]}</Td>
                <Td className="text-right whitespace-nowrap tabular-nums">{formatSpeed(rxBps)}</Td>
                <Td className="text-right whitespace-nowrap tabular-nums">{formatSpeed(txBps)}</Td>
              </tr>
            ))}
          </tbody>
        </Table>
      )}
      {live.length > MOST && <p className="text-muted-foreground mt-3">And {live.length - MOST} smaller ones.</p>}
    </Card>
  );
}
