import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { devicesKey } from "@/features/devices/useDevices";
import { useBackendEvent } from "@/hooks/useBackendEvent";
import { scanService } from "@/services/scans";
import { useNotifications } from "@/stores/notifications";
import type { ScanState } from "@/types/models";
import { toAppError } from "@/utils/errors";

const stateKey = ["scan-state"];
const historyKey = ["scan-history"];
const profilesKey = ["scan-profiles"];

export const useScanState = () => useQuery({ queryKey: stateKey, queryFn: scanService.state });
export const useScanProfiles = () => useQuery({ queryKey: profilesKey, queryFn: scanService.profiles });
export const useScanHistory = () => useQuery({ queryKey: historyKey, queryFn: scanService.history });
export const useScanDetail = (scanId: number) =>
  useQuery({ queryKey: [...historyKey, scanId], queryFn: () => scanService.detail(scanId) });

export function useStartScan() {
  const client = useQueryClient();
  return useMutation({
    mutationFn: scanService.start,
    onSuccess: () => {
      void client.invalidateQueries({ queryKey: profilesKey });
      void client.invalidateQueries({ queryKey: historyKey });
    },
  });
}

export function useCancelScan() {
  const notify = useNotifications((state) => state.notify);
  return useMutation({
    mutationFn: scanService.cancel,
    onError: (error) => notify("error", `The scan could not be stopped. ${toAppError(error).message}`),
  });
}

export function useScanSync() {
  const client = useQueryClient();
  const notify = useNotifications((state) => state.notify);
  useBackendEvent(
    useCallback(
      () =>
        scanService.onChanged((state) => {
          client.setQueryData<ScanState | null>(stateKey, state);
          if (state.scan.status === "running") return;
          void client.invalidateQueries({ queryKey: devicesKey });
          void client.invalidateQueries({ queryKey: historyKey });
          if (state.scan.status === "completed") notify("info", `Scan finished: ${state.scan.hostsFound} devices found.`);
          if (state.scan.status === "failed") notify("error", `The scan failed. ${state.scan.error ?? ""}`);
        }),
      [client, notify],
    ),
  );
}
