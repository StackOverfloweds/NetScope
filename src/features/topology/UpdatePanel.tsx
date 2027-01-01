import { useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { Button } from "@/components/ui/button";
import { useSettings, useUpdateSettings } from "@/features/settings/useSettings";
import type { SourceOutcome } from "@/types/models";
import { useUpdateTopology } from "./useTopology";

const outcomes: Record<SourceOutcome, string> = { found: "Found", nothing: "Nothing found", unavailable: "Not Available" };

interface Props {
  networkId: number;
  scannedAt: number;
  isCurrent: boolean;
}

/** Collects more evidence, and says what each source could tell. */
export function UpdatePanel({ networkId, scannedAt, isCurrent }: Props) {
  const { mutate, ...update } = useUpdateTopology();
  const { data: settings } = useSettings();
  const save = useUpdateSettings();
  const trace = settings?.traceToInternet;

  // New devices need new evidence, so the map updates itself once after each scan.
  const client = useQueryClient();
  useEffect(() => {
    const key = ["map-updated", networkId, scannedAt];
    if (!isCurrent || trace === undefined || client.getQueryData(key)) return;
    client.setQueryDefaults(["map-updated"], { gcTime: Infinity });
    client.setQueryData(key, true);
    mutate({ networkId, trace });
  }, [client, isCurrent, mutate, networkId, scannedAt, trace]);
  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <Button disabled={!isCurrent || !settings || update.isPending} onClick={() => mutate({ networkId, trace: trace === true })}>
          {update.isPending ? "Collecting evidence…" : "Update map"}
        </Button>
        <label className="flex items-center gap-2">
          <input type="checkbox" className="accent-primary size-4" checked={trace ?? false} disabled={!settings || save.isPending} onChange={(event) => settings && save.mutate({ ...settings, traceToInternet: event.target.checked })} />
          Find the routers on the way to the Internet
        </label>
        <p className="text-muted-foreground">
          {isCurrent
            ? "Updates by itself after a scan. Sends at most 16 small packets towards 1.1.1.1 and stops at the first router outside your network."
            : "Connect to this network to update its map."}
        </p>
      </div>
      {update.data && (
        <ul aria-label="Sources" className="space-y-1">
          {update.data.map((report) => (
            <li key={report.name}>
              <span className="font-medium">{report.name}:</span> {outcomes[report.outcome]}. {report.message}.
              {report.remediation && <span className="text-muted-foreground"> {report.remediation}</span>}
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
