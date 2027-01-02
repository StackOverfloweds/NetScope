import { Button } from "@/components/ui/button";
import { Card, CardTitle } from "@/components/ui/card";
import { Table, Td, Th } from "@/components/ui/table";
import type { ActivityReport, Visit } from "@/types/models";
import { cn } from "@/utils/cn";
import { formatBytes, formatTime } from "@/utils/format";
import { bytesOf, categories, requestsText, shareText } from "./labels";
import { Strip } from "./StepChart";

/** Names are looked up again only after a while, so the last request may be a bit older. */
const STILL_ACTIVE_MS = 2 * 60_000;

const clock = new Intl.DateTimeFormat(undefined, { timeStyle: "short" });

function LastSeen({ at, now }: { at: number; now: number }) {
  if (now - at > STILL_ACTIVE_MS) return <>{formatTime(at)}</>;
  return (
    <span className="flex items-center gap-2 whitespace-nowrap">
      <span className="bg-success size-2 rounded-full" aria-hidden /> Now
    </span>
  );
}

interface ServicesProps {
  report: ActivityReport;
  now: number;
  chosen: string | null;
  onChoose: (label: string | null) => void;
}

export function Services({ report, now, chosen, onChoose }: ServicesProps) {
  const { hasTraffic } = report;
  const total = report.services.reduce((sum, service) => sum + bytesOf(service), 0);
  const isHidden = report.services.some((service) => service.category === "hidden");
  return (
    <Card>
      <div className="mb-3 flex min-h-9 flex-wrap items-center justify-between gap-2">
        <CardTitle>Services</CardTitle>
        {chosen !== null && (
          <Button variant="outline" onClick={() => onChoose(null)}>
            Show all services
          </Button>
        )}
      </div>
      <div className="max-h-112 overflow-y-auto">
        <Table aria-label="Services">
          <thead>
            <tr>
              <Th>Service</Th>
              <Th>Kind</Th>
              <Th className="w-1/3">{hasTraffic ? "Traffic over time" : "Requests over time"}</Th>
              {hasTraffic ? (
                <>
                  <Th className="text-right">Data</Th>
                  <Th className="text-right">Share</Th>
                </>
              ) : (
                <Th className="text-right">Requests</Th>
              )}
              <Th>Last used</Th>
            </tr>
          </thead>
          <tbody>
            {report.services.map((service) => {
              const { label, category, requests, lastAt, steps, traffic } = service;
              const isChosen = label === chosen;
              return (
                <tr
                  key={`${category} ${label}`}
                  className={cn("cursor-pointer", isChosen ? "bg-accent text-accent-foreground" : "hover:bg-muted")}
                  onClick={() => onChoose(isChosen ? null : label)}
                >
                  <Td>
                    <button type="button" aria-pressed={isChosen} className="rounded-sm text-left font-medium break-all focus-visible:outline-2">
                      {label}
                    </button>
                  </Td>
                  <Td className="whitespace-nowrap">{categories[category]}</Td>
                  <Td>
                    <Strip steps={hasTraffic ? traffic : steps} />
                  </Td>
                  {hasTraffic ? (
                    <>
                      <Td className="text-right whitespace-nowrap tabular-nums">{formatBytes(bytesOf(service))}</Td>
                      <Td className="text-right tabular-nums">{shareText(bytesOf(service), total)}</Td>
                    </>
                  ) : (
                    <Td className="text-right tabular-nums">{requests}</Td>
                  )}
                  <Td>
                    <LastSeen at={lastAt} now={now} />
                  </Td>
                </tr>
              );
            })}
          </tbody>
        </Table>
      </div>
      {isHidden && (
        <p className="text-muted-foreground mt-3">
          “Hidden” means that a device uses a VPN or encrypted DNS. What it opens through that cannot be seen here.
        </p>
      )}
    </Card>
  );
}

function period({ from, to }: Visit, now: number) {
  const start = formatTime(from);
  if (now - to <= STILL_ACTIVE_MS) return `${start} – now`;
  return clock.format(from) === clock.format(to) ? start : `${start} – ${clock.format(to)}`;
}

export function VisitLog({ visits, now, nameOf }: { visits: Visit[]; now: number; nameOf: (visit: Visit) => string }) {
  return (
    <Card>
      <CardTitle className="mb-3">Log</CardTitle>
      <ul className="max-h-112 space-y-2 overflow-y-auto" aria-label="Log">
        {visits.map((visit) => (
          <li key={`${visit.client} ${visit.label} ${visit.from}`} className="grid gap-x-4 sm:grid-cols-[17rem_1fr_auto]">
            <span className="text-muted-foreground tabular-nums">{period(visit, now)}</span>
            <span className="min-w-0 break-words">
              <span className="font-medium">{nameOf(visit)}</span> used <span className="font-medium">{visit.label}</span>
              {visit.category === "unknown" && <span className="text-muted-foreground"> (Unknown)</span>}
            </span>
            <span className="text-muted-foreground tabular-nums">{bytesOf(visit) > 0 ? formatBytes(bytesOf(visit)) : requestsText(visit.requests)}</span>
          </li>
        ))}
      </ul>
    </Card>
  );
}
