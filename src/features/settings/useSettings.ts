import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { useBackendEvent } from "@/hooks/useBackendEvent";
import { settingsService } from "@/services/settings";
import { useNotifications } from "@/stores/notifications";
import type { AppSettings } from "@/types/models";
import { toAppError } from "@/utils/errors";

const settingsKey = ["settings"];

export const useSettings = () => useQuery({ queryKey: settingsKey, queryFn: settingsService.get });

export function useUpdateSettings() {
  const notify = useNotifications((state) => state.notify);
  return useMutation({
    mutationFn: settingsService.update,
    onError: (error) => notify("error", `Settings were not saved. ${toAppError(error).message}`),
  });
}

/** The backend event is the only thing that updates the cached settings after a save. */
export function useSettingsSync() {
  const client = useQueryClient();
  useBackendEvent(
    useCallback(
      () => settingsService.onChanged((settings) => client.setQueryData<AppSettings>(settingsKey, settings)),
      [client],
    ),
  );
}
