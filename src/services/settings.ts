import { commands, events } from "@/types/bindings";
import type { AppSettings } from "@/types/models";

export const settingsService = {
  get: () => commands.getSettings(),
  update: (settings: AppSettings) => commands.updateSettings(settings),
  onChanged: (handler: (settings: AppSettings) => void) =>
    events.settingsChanged.listen((event) => handler(event.payload)),
};
