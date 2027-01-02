import { keepPreviousData, useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useRef } from "react";
import { useBackendEvent } from "@/hooks/useBackendEvent";
import { activityService } from "@/services/activity";
import { useNotifications } from "@/stores/notifications";
import type { ActivityFilter, ActivitySettings, ActivityState, HistoryRange } from "@/types/models";
import { toAppError } from "@/utils/errors";

const stateKey = ["activity-state"];
const reportKey = ["activity-report"];

export const useActivityState = () => useQuery({ queryKey: stateKey, queryFn: activityService.state });

export const useActivityReport = (networkId: number | undefined, range: HistoryRange, filter: ActivityFilter) =>
  useQuery({
    queryKey: [...reportKey, networkId, range, filter],
    queryFn: () => activityService.report(networkId!, range, filter),
    enabled: networkId !== undefined,
    // New requests refresh it at once. This only moves the chart on.
    refetchInterval: 30_000,
    placeholderData: keepPreviousData,
  });

export const useStartActivity = () => useMutation({ mutationFn: activityService.start });

/** The user has already confirmed that they may watch this network. */
export const useSwitchToDns = () =>
  useMutation({
    mutationFn: async (settings: ActivitySettings) => {
      await activityService.stop();
      return activityService.start({ settings: { ...settings, source: "own_server", url: "", username: "" }, password: null, isAllowed: true });
    },
  });

function useAction(action: () => Promise<unknown>, failure: string) {
  const client = useQueryClient();
  const notify = useNotifications((state) => state.notify);
  return useMutation({
    mutationFn: action,
    onSuccess: () => client.invalidateQueries({ queryKey: reportKey }),
    onError: (error) => notify("error", `${failure} ${toAppError(error).message}`),
  });
}

export const useStopActivity = () => useAction(activityService.stop, "Collecting did not stop.");
export const useDeleteActivity = () => useAction(activityService.deleteAll, "The activity was not deleted.");

export function useActivitySync() {
  const client = useQueryClient();
  const notify = useNotifications((state) => state.notify);
  const wasRunning = useRef(false);
  useBackendEvent(
    useCallback(
      () =>
        activityService.onChanged((state) => {
          client.setQueryData<ActivityState>(stateKey, state);
          void client.invalidateQueries({ queryKey: reportKey });
          // It ended on its own, and devices may be without DNS now.
          if (wasRunning.current && !state.isRunning && state.warning) notify("error", state.warning);
          wasRunning.current = state.isRunning;
        }),
      [client, notify],
    ),
  );
}
