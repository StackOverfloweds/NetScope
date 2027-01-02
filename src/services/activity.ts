import { commands, events } from "@/types/bindings";
import type { ActivityFilter, ActivityRequest, ActivityState, HistoryRange } from "@/types/models";

export const activityService = {
  state: () => commands.getActivityState(),
  start: (request: ActivityRequest) => commands.startActivity(request),
  stop: () => commands.stopActivity(),
  report: (networkId: number, range: HistoryRange, filter: ActivityFilter) => commands.getActivity(networkId, range, filter),
  deleteAll: () => commands.deleteActivity(),
  onChanged: (handler: (state: ActivityState) => void) => events.activityChanged.listen((event) => handler(event.payload)),
};
