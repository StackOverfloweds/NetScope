import { commands } from "@/types/bindings";
import type { DeviceCategory } from "@/types/models";

export const deviceService = {
  networks: () => commands.getNetworks(),
  list: (networkId: number) => commands.getDevices(networkId),
  detail: (deviceId: number) => commands.getDevice(deviceId),
  correct: (deviceId: number, customName: string | null, category: DeviceCategory | null) =>
    commands.correctDevice(deviceId, customName, category),
};
