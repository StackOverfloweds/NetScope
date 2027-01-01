import { RouterProvider, type RouterProviderProps } from "react-router/dom";
import { useDiagnosticSync } from "@/features/diagnostics/useDiagnostics";
import { useMonitorSync } from "@/features/monitoring/useMonitoring";
import { useNetworkSync } from "@/features/network/useNetwork";
import { useScanSync } from "@/features/scan/useScan";
import { useSettings, useSettingsSync } from "@/features/settings/useSettings";
import { useApplyTheme } from "@/hooks/useApplyTheme";

export function App({ router }: Pick<RouterProviderProps, "router">) {
  const { data: settings } = useSettings();
  useSettingsSync();
  useNetworkSync();
  useScanSync();
  useDiagnosticSync();
  useMonitorSync();
  useApplyTheme(settings?.theme ?? "system");
  return <RouterProvider router={router} />;
}
