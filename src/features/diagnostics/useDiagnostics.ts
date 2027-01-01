import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { useBackendEvent } from "@/hooks/useBackendEvent";
import { diagnosticService } from "@/services/diagnostics";
import { useNotifications } from "@/stores/notifications";
import type { DiagnosticRun } from "@/types/models";
import { toAppError } from "@/utils/errors";

const stateKey = ["diagnostic-state"];
const runsKey = ["diagnostic-runs"];

export const useDiagnosticState = () => useQuery({ queryKey: stateKey, queryFn: diagnosticService.state });
export const useDiagnosticRuns = () => useQuery({ queryKey: runsKey, queryFn: diagnosticService.runs });
export const useLanTool = () => useQuery({ queryKey: ["lan-speed-tool"], queryFn: diagnosticService.lanTool });

export const useStartDiagnostic = () => useMutation({ mutationFn: diagnosticService.start });

export function useCancelDiagnostic() {
  const notify = useNotifications((state) => state.notify);
  return useMutation({
    mutationFn: diagnosticService.cancel,
    onError: (error) => notify("error", `The test could not be stopped. ${toAppError(error).message}`),
  });
}

export function useDiagnosticSync() {
  const client = useQueryClient();
  useBackendEvent(
    useCallback(
      () =>
        diagnosticService.onChanged((run) => {
          client.setQueryData<DiagnosticRun | null>(stateKey, run);
          if (run.status !== "running") void client.invalidateQueries({ queryKey: runsKey });
        }),
      [client],
    ),
  );
}
