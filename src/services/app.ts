import { commands } from "@/types/bindings";

export const appService = { info: () => commands.getAppInfo() };
