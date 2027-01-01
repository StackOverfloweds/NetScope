import { commands, events } from "@/types/bindings";
import type { ScanRequest, ScanState } from "@/types/models";

export const scanService = {
  state: () => commands.getScanState(),
  start: (request: ScanRequest) => commands.startScan(request),
  cancel: () => commands.cancelScan(),
  profiles: () => commands.getScanProfiles(),
  history: () => commands.getScans(),
  detail: (scanId: number) => commands.getScanDetail(scanId),
  onChanged: (handler: (state: ScanState) => void) => events.scanChanged.listen((event) => handler(event.payload)),
};
