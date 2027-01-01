import { commands, events } from "@/types/bindings";
import type { HistoryRange, MonitorState, TargetKind } from "@/types/models";

export const monitoringService = {
  state: () => commands.getMonitorState(),
  start: () => commands.startMonitoring(),
  pause: () => commands.pauseMonitoring(),
  stop: () => commands.stopMonitoring(),
  history: (networkId: number, kind: TargetKind, deviceId: number | null, range: HistoryRange) =>
    commands.getMonitorHistory(networkId, kind, deviceId, range),
  events: (networkId: number) => commands.getMonitorEvents(networkId),
  monitoredDevices: (networkId: number) => commands.getMonitoredDevices(networkId),
  setMonitored: (deviceId: number, isMonitored: boolean) => commands.setDeviceMonitored(deviceId, isMonitored),
  onChanged: (handler: (state: MonitorState) => void) => events.monitorChanged.listen((event) => handler(event.payload)),
};
