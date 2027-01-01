import { useState } from "react";
import { Button } from "@/components/ui/button";
import type { SourceOutcome } from "@/types/models";
import { useUpdateTopology } from "./useTopology";

const outcomes: Record<SourceOutcome, string> = { found: "Found", nothing: "Nothing found", unavailable: "Not Available" };

/** Collects more evidence, and says what each source could tell. */
export function UpdatePanel({ networkId, isCurrent }: { networkId: number; isCurrent: boolean }) {
  const update = useUpdateTopology();
  const [trace, setTrace] = useState(true);
  return (
    <div className="space-y-3">
      <div className="flex flex-wrap items-center gap-x-4 gap-y-2">
        <Button disabled={!isCurrent || update.isPending} onClick={() => update.mutate({ networkId, trace })}>
          {update.isPending ? "Collecting evidence…" : "Update map"}
        </Button>
        <label className="flex items-center gap-2">
          <input type="checkbox" className="accent-primary size-4" checked={trace} onChange={(event) => setTrace(event.target.checked)} />
          Find the routers on the way to the Internet
        </label>
        <p className="text-muted-foreground">
          {isCurrent
            ? "Sends at most 16 small packets towards 1.1.1.1 and stops at the first router outside your network."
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
