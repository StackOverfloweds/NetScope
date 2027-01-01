import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { useEffect } from "react";
import { settingsService } from "@/services/settings";
import { useNotifications } from "@/stores/notifications";
import type { AppSettings } from "@/types/bindings";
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
  const notify = useNotifications((state) => state.notify);
  useEffect(() => {
    const subscription = settingsService.onChanged((settings) =>
      client.setQueryData<AppSettings>(settingsKey, settings),
    );
    subscription.catch((error) => notify("error", `Live updates are unavailable. ${toAppError(error).message}`));
    return () => {
      subscription.then((unlisten) => unlisten()).catch(() => undefined);
    };
  }, [client, notify]);
}
