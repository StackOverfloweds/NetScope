import { useMutation, useQuery, useQueryClient } from "@tanstack/react-query";
import { deviceService } from "@/services/devices";
import { useNotifications } from "@/stores/notifications";
import type { Device, DeviceCategory, KnownNetwork, NetworkInterface } from "@/types/models";
import { toAppError } from "@/utils/errors";

/** Everything under this key is refreshed when a scan ends. */
export const devicesKey = ["devices"];

const networksQuery = { queryKey: [...devicesKey, "networks"], queryFn: deviceService.networks };
const onlyScanned = (networks: KnownNetwork[]) => networks.filter((network) => network.lastScanAt !== null);

export const useNetworks = () => useQuery({ ...networksQuery, select: onlyScanned });
/** Also those that were monitored but never scanned. */
export const useAllNetworks = () => useQuery(networksQuery);

export const useDevices = (networkId: number | undefined) =>
  useQuery({
    queryKey: [...devicesKey, "list", networkId],
    queryFn: () => deviceService.list(networkId!),
    enabled: networkId !== undefined,
  });

export const useDevice = (deviceId: number) =>
  useQuery({ queryKey: [...devicesKey, "detail", deviceId], queryFn: () => deviceService.detail(deviceId) });

export function useCorrectDevice() {
  const client = useQueryClient();
  const notify = useNotifications((state) => state.notify);
  return useMutation({
    mutationFn: (change: { id: number; customName: string | null; category: DeviceCategory | null }) =>
      deviceService.correct(change.id, change.customName, change.category),
    onSuccess: () => client.invalidateQueries({ queryKey: devicesKey }),
    onError: (error) => notify("error", `The device was not changed. ${toAppError(error).message}`),
  });
}

/** The scanned network this interface is connected to now, if it was ever scanned. */
export const findCurrentNetwork = (networks: KnownNetwork[], active: NetworkInterface | undefined) =>
  networks.find(
    (network) =>
      active?.ipv4.some((ip) => ip.network === network.cidr) &&
      (network.gatewayIp === null || active.gateways.includes(network.gatewayIp)),
  );

export const deviceName = (device: Device) => device.customName ?? device.hostname;
