import { Button } from "@/components/ui/button";
import type { ScanPhase, ScanState } from "@/types/models";
import { useCancelScan } from "./useScan";

const phases: Record<ScanPhase, string> = {
  finding_hosts: "Looking for devices",
  confirming: "Waiting for quiet devices to answer",
  identifying: "Reading names and services",
  scanning_ports: "Checking ports",
  saving: "Saving",
};

export function ScanProgress({ state }: { state: ScanState }) {
  const cancel = useCancelScan();
  const { scan, phase } = state;
  return (
    <div className="space-y-3">
      <div className="flex items-center justify-between gap-4">
        <div>
          <p className="font-medium" role="status">
            {phases[phase]} on {scan.target}
          </p>
          <p className="text-muted-foreground tabular-nums">
            {scan.hostsProbed} of {scan.hostsTotal} addresses checked, {scan.hostsFound} devices found
          </p>
        </div>
        <Button variant="outline" disabled={cancel.isPending} onClick={() => cancel.mutate()}>
          Stop
        </Button>
      </div>
      <div
        role="progressbar"
        aria-label="Addresses checked"
        aria-valuenow={scan.hostsProbed}
        aria-valuemin={0}
        aria-valuemax={scan.hostsTotal}
        className="bg-muted h-2 overflow-hidden rounded-full"
      >
        <div
          className="bg-primary h-full transition-[width]"
          style={{ width: `${(100 * scan.hostsProbed) / Math.max(scan.hostsTotal, 1)}%` }}
        />
      </div>
    </div>
  );
}
