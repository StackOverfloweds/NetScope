import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback, useRef } from "react";
import { devicesKey } from "@/features/devices/useDevices";
import { useBackendEvent } from "@/hooks/useBackendEvent";
import { monitoringService } from "@/services/monitoring";
import { useNotifications } from "@/stores/notifications";
import type { HistoryRange, MonitorState, TargetKind } from "@/types/models";
import { toAppError } from "@/utils/errors";
import { describeEvent } from "./labels";

const stateKey = ["monitor-state"];
const historyKey = ["monitor-history"];
const eventsKey = ["monitor-events"];
const monitoredKey = ["monitored-devices"];

export const useMonitorState = () => useQuery({ queryKey: stateKey, queryFn: monitoringService.state });

export function useHistory(networkId: number | undefined, kind: TargetKind, deviceId: number | null, range: HistoryRange) {
  return useQuery({
    queryKey: [...historyKey, networkId, kind, deviceId, range],
    queryFn: () => monitoringService.history(networkId!, kind, deviceId, range),
    enabled: networkId !== undefined,
    // One step of the shortest chart takes 15 seconds.
    refetchInterval: range === "hour" ? 5_000 : 60_000,
    placeholderData: (previous, query) => (query?.queryKey[3] === deviceId && query.queryKey[2] === kind ? previous : undefined),
  });
}

export const useMonitorEvents = (networkId: number | undefined) =>
  useQuery({
    queryKey: [...eventsKey, networkId],
    queryFn: () => monitoringService.events(networkId!),
    enabled: networkId !== undefined,
  });

export const useMonitoredDevices = (networkId: number | undefined) =>
  useQuery({
    queryKey: [...monitoredKey, networkId],
    queryFn: () => monitoringService.monitoredDevices(networkId!),
    enabled: networkId !== undefined,
  });

export function useSetMonitored() {
  const client = useQueryClient();
  const notify = useNotifications((state) => state.notify);
  return useMutation({
    mutationFn: ({ deviceId, isMonitored }: { deviceId: number; isMonitored: boolean }) =>
      monitoringService.setMonitored(deviceId, isMonitored),
    onSuccess: () => client.invalidateQueries({ queryKey: monitoredKey }),
    onError: (error) => notify("error", `The device was not changed. ${toAppError(error).message}`),
  });
}

export function useMonitorControl() {
  const notify = useNotifications((state) => state.notify);
  return useMutation({
    mutationFn: async (action: "start" | "pause" | "stop") => void (await monitoringService[action]()),
    onError: (error) => notify("error", `Monitoring did not change. ${toAppError(error).message}`),
  });
}

/** Keeps the live state current, and tells the user about outages wherever they are in the app. */
export function useMonitorSync() {
  const client = useQueryClient();
  const notify = useNotifications((state) => state.notify);
  const seen = useRef<string>(undefined);
  useBackendEvent(
    useCallback(
      () =>
        monitoringService.onChanged((state) => {
          client.setQueryData<MonitorState>(stateKey, state);
          const event = state.lastEvent;
          const id = event ? `${event.occurredAt} ${event.address} ${event.isRecovery}` : undefined;
          if (!event || id === seen.current) return;
          seen.current = id;
          notify(event.isRecovery ? "info" : "error", `${describeEvent(event, undefined)}.`);
          void client.invalidateQueries({ queryKey: eventsKey });
          void client.invalidateQueries({ queryKey: devicesKey });
        }),
      [client, notify],
    ),
  );
}
