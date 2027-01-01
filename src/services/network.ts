import { commands, events } from "@/types/bindings";
import type { NetworkSnapshot } from "@/types/models";

export const networkService = {
  get: () => commands.getNetwork(),
  onChanged: (handler: (snapshot: NetworkSnapshot) => void) =>
    events.networkChanged.listen((event) => handler(event.payload)),
};
