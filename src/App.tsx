import { RouterProvider, type RouterProviderProps } from "react-router/dom";
import { useNetworkSync } from "@/features/network/useNetwork";
import { useSettings, useSettingsSync } from "@/features/settings/useSettings";
import { useApplyTheme } from "@/hooks/useApplyTheme";

export function App({ router }: Pick<RouterProviderProps, "router">) {
  const { data: settings } = useSettings();
  useSettingsSync();
  useNetworkSync();
  useApplyTheme(settings?.theme ?? "system");
  return <RouterProvider router={router} />;
}
