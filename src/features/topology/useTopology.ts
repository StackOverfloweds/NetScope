import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { devicesKey } from "@/features/devices/useDevices";
import { topologyService } from "@/services/topology";
import { useNotifications } from "@/stores/notifications";
import type { ConnectionType, Position, SnmpCredential, TopologyMap } from "@/types/models";
import { toAppError } from "@/utils/errors";

/** Part of the devices, so a finished scan or a renamed device refreshes the map. */
const mapKey = (networkId: number | undefined) => [...devicesKey, "map", networkId];
const profilesKey = ["snmp-profiles"];

export const useTopology = (networkId: number | undefined) =>
  useQuery({
    queryKey: mapKey(networkId),
    queryFn: () => topologyService.map(networkId!),
    enabled: networkId !== undefined,
  });

export const useSnmpProfiles = () => useQuery({ queryKey: profilesKey, queryFn: topologyService.snmpProfiles });

/** Runs a change, refreshes what it affects, and reports a failure. */
function useChange<T, R>(change: (input: T) => Promise<R>, failure: string) {
  const client = useQueryClient();
  const notify = useNotifications((state) => state.notify);
  return useMutation({
    mutationFn: change,
    onSuccess: async () => {
      await Promise.all([
        client.invalidateQueries({ queryKey: devicesKey }),
        client.invalidateQueries({ queryKey: profilesKey }),
      ]);
    },
    onError: (error) => notify("error", `${failure} ${toAppError(error).message}`),
  });
}

export const useUpdateTopology = () =>
  useChange(
    ({ networkId, trace }: { networkId: number; trace: boolean }) => topologyService.update(networkId, trace),
    "The map was not updated.",
  );

export const useSetLink = (networkId: number) =>
  useChange(
    ({ a, b, connection }: { a: number; b: number; connection: ConnectionType | null }) =>
      topologyService.setLink(networkId, a, b, connection),
    "The connection was not changed.",
  );

export const useResetPositions = (networkId: number) =>
  useChange(() => topologyService.place(networkId, null, null), "The layout was not reset.");

export const useAddSnmpProfile = () => {
  const notify = useNotifications((state) => state.notify);
  return useChange(async ({ name, credential }: { name: string; credential: SnmpCredential }) => {
    const isKept = await topologyService.addSnmpProfile(name, credential);
    if (!isKept) {
      notify("info", "This desktop has no password storage, so the password is forgotten when NetScope closes.");
    }
  }, "The profile was not saved.");
};

export const useDeleteSnmpProfile = () =>
  useChange((id: number) => topologyService.deleteSnmpProfile(id), "The profile was not deleted cleanly.");

export const useAssignSnmpProfile = () =>
  useChange(
    ({ deviceId, profileId }: { deviceId: number; profileId: number | null }) =>
      topologyService.assignSnmpProfile(deviceId, profileId),
    "The SNMP profile was not changed.",
  );

/** Saves where a node was dropped, without waiting for the map to load again. */
export function usePlaceNode(networkId: number) {
  const client = useQueryClient();
  const notify = useNotifications((state) => state.notify);
  return useMutation({
    mutationFn: ({ node, position }: { node: string; position: Position }) =>
      topologyService.place(networkId, node, position),
    onMutate: ({ node, position }) => {
      client.setQueryData<TopologyMap>(mapKey(networkId), (map) =>
        map && { ...map, nodes: map.nodes.map((item) => (item.id === node ? { ...item, position } : item)) },
      );
    },
    onError: (error) => notify("error", `The position was not saved. ${toAppError(error).message}`),
  });
}
