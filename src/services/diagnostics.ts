import { commands, events } from "@/types/bindings";
import type { DiagnosticRequest, DiagnosticRun } from "@/types/models";

export const diagnosticService = {
  state: () => commands.getDiagnosticState(),
  start: (request: DiagnosticRequest) => commands.startDiagnostic(request),
  cancel: () => commands.cancelDiagnostic(),
  runs: () => commands.getDiagnosticRuns(),
  lanTool: () => commands.getLanSpeedTool(),
  onChanged: (handler: (run: DiagnosticRun) => void) => events.diagnosticChanged.listen((event) => handler(event.payload)),
};
