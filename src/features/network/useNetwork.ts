import { useQuery, useQueryClient } from "@tanstack/react-query";
import { useCallback } from "react";
import { useSettings, useUpdateSettings } from "@/features/settings/useSettings";
import { useBackendEvent } from "@/hooks/useBackendEvent";
import { networkService } from "@/services/network";
import type { NetworkInterface, NetworkSnapshot } from "@/types/models";

const networkKey = ["network"];

export const useNetwork = () => useQuery({ queryKey: networkKey, queryFn: networkService.get });

export function useNetworkSync() {
  const client = useQueryClient();
  useBackendEvent(
    useCallback(
      () => networkService.onChanged((snapshot) => client.setQueryData<NetworkSnapshot>(networkKey, snapshot)),
      [client],
    ),
  );
}

export const selectedInterface = (snapshot: NetworkSnapshot): NetworkInterface | undefined =>
  snapshot.interfaces.find((item) => item.id === snapshot.selection?.interfaceId);

/** Stores the choice; `null` returns to automatic. */
export function useSelectInterface() {
  const client = useQueryClient();
  const { data: settings } = useSettings();
  const update = useUpdateSettings();
  return {
    isReady: settings !== undefined && !update.isPending,
    select: (id: string | null) => {
      if (!settings) return;
      update.mutate(
        { ...settings, selectedInterface: id },
        { onSuccess: () => client.invalidateQueries({ queryKey: networkKey }) },
      );
    },
  };
}
