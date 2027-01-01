import { useState } from "react";
import { useSearchParams } from "react-router";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { Card, CardTitle } from "@/components/ui/card";
import { Table, Td, Th } from "@/components/ui/table";
import { ResultView } from "@/features/diagnostics/ResultView";
import { TestForm } from "@/features/diagnostics/TestForm";
import { runStatuses, targetOf, testKinds, tests, type TestKind } from "@/features/diagnostics/tests";
import { useCancelDiagnostic, useDiagnosticRuns, useDiagnosticState } from "@/features/diagnostics/useDiagnostics";
import type { DiagnosticRun } from "@/types/models";
import { cn } from "@/utils/cn";
import { formatTime } from "@/utils/format";

export function DiagnosticsPage() {
  const [params] = useSearchParams();
  const { data: state, error: stateError } = useDiagnosticState();
  const { data: runs, error: runsError } = useDiagnosticRuns();
  const [chosenKind, setChosenKind] = useState<TestKind | undefined>(params.has("target") ? "ping" : undefined);
  const [openId, setOpenId] = useState<number>();
  const error = stateError ?? runsError;
  if (error) return <ErrorNotice error={error} />;
  if (state === undefined || !runs) return <p className="text-muted-foreground">Loading tests…</p>;

  const kind = chosenKind ?? state?.request.kind ?? "check";
  const isBusy = state?.status === "running";
  const isRunning = isBusy && state.request.kind === kind;
  const ofKind = runs.filter((run) => run.request.kind === kind);
  const latest = state?.request.kind === kind ? state : ofKind[0];
  const shown = ofKind.find((run) => run.id === openId) ?? latest;
  return (
    <div className="space-y-4">
      <div role="group" aria-label="Test" className="flex flex-wrap gap-1">
        {testKinds.map((value) => {
          const { label, icon: Icon } = tests[value];
          return (
            <Button
              key={value}
              variant={kind === value ? "default" : "outline"}
              aria-pressed={kind === value}
              onClick={() => {
                setChosenKind(value);
                setOpenId(undefined);
              }}
            >
              <Icon aria-hidden /> {label}
            </Button>
          );
        })}
      </div>
      <Card>
        <CardTitle>{tests[kind].label}</CardTitle>
        <p className="text-muted-foreground mt-1 mb-4">{tests[kind].description}</p>
        {isRunning && <Running run={state} />}
        {/* Stays in place during the test, so that the settings are still there for the next one. */}
        <div hidden={isRunning}>
          <TestForm key={kind} kind={kind} isBusy={isBusy} onStart={() => setOpenId(undefined)} />
        </div>
      </Card>
      {shown && (shown.result || shown.error) && (
        <Card aria-label="Result">
          <div className="mb-4 flex flex-wrap items-baseline justify-between gap-x-4">
            <CardTitle className="min-w-0 break-words">{targetOf(shown.request)}</CardTitle>
            <p className="text-muted-foreground">
              {runStatuses[shown.status]}, {formatTime(shown.startedAt)}
            </p>
          </div>
          <div className="space-y-4">
            {shown.error && <ErrorNotice error={shown.error} />}
            {shown.result && hasMeasured(shown) && <ResultView result={shown.result} isRunning={shown.status === "running"} />}
          </div>
        </Card>
      )}
      {ofKind.length > 1 && <Earlier runs={ofKind} openId={shown?.id ?? undefined} onOpen={setOpenId} />}
    </div>
  );
}

/** A failed speed test may have no numbers at all. */
function hasMeasured({ status, result }: DiagnosticRun): boolean {
  if (status !== "failed") return true;
  if (result?.kind === "internet_speed") return result.downloadedBytes > 0;
  return result?.kind !== "lan_speed" || result.upload !== null;
}

function Running({ run }: { run: DiagnosticRun }) {
  const cancel = useCancelDiagnostic();
  const ping = run.result?.kind === "ping" ? run.result : undefined;
  return (
    <div className="flex items-center justify-between gap-4">
      <p role="status" className="min-w-0 font-medium break-words">
        Testing {run.request.kind === "check" ? "this connection" : targetOf(run.request)}
        {ping && `: ${ping.summary.sent} of ${ping.planned} pings`}
      </p>
      <Button variant="outline" disabled={cancel.isPending} onClick={() => cancel.mutate()}>
        Stop
      </Button>
    </div>
  );
}

function Earlier({ runs, openId, onOpen }: { runs: DiagnosticRun[]; openId: number | undefined; onOpen: (id: number) => void }) {
  return (
    <Card>
      <CardTitle className="mb-3">Earlier tests</CardTitle>
      <div className="max-h-80 overflow-y-auto">
        <Table aria-label="Earlier tests">
          <thead>
            <tr>
              <Th>Started</Th>
              <Th>Target</Th>
              <Th>Result</Th>
            </tr>
          </thead>
          <tbody>
            {runs.map((run) => (
              <tr
                key={run.id}
                className={cn("cursor-pointer", run.id === openId ? "bg-accent text-accent-foreground" : "hover:bg-muted")}
                onClick={() => onOpen(run.id!)}
              >
                <Td>
                  <button type="button" aria-pressed={run.id === openId} className="rounded-sm focus-visible:outline-2">
                    {formatTime(run.startedAt)}
                  </button>
                </Td>
                <Td className="max-w-80 truncate">{targetOf(run.request)}</Td>
                <Td>{runStatuses[run.status]}</Td>
              </tr>
            ))}
          </tbody>
        </Table>
      </div>
    </Card>
  );
}
