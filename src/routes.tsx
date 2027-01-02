import type { RouteObject } from "react-router";
import { AppLayout } from "@/components/layout/AppLayout";
import { AboutPage } from "@/pages/AboutPage";
import { ActivityPage } from "@/pages/ActivityPage";
import { DashboardPage } from "@/pages/DashboardPage";
import { DevicesPage } from "@/pages/DevicesPage";
import { DiagnosticsPage } from "@/pages/DiagnosticsPage";
import { DiscoveryPage } from "@/pages/DiscoveryPage";
import { HistoryPage } from "@/pages/HistoryPage";
import { MonitoringPage } from "@/pages/MonitoringPage";
import { SettingsPage } from "@/pages/SettingsPage";

export const routes: RouteObject[] = [
  {
    element: <AppLayout />,
    children: [
      { path: "/", element: <DashboardPage /> },
      { path: "/discovery", element: <DiscoveryPage /> },
      { path: "/topology", lazy: async () => ({ Component: (await import("@/pages/TopologyPage")).TopologyPage }) },
      { path: "/devices", element: <DevicesPage /> },
      { path: "/diagnostics", element: <DiagnosticsPage /> },
      { path: "/monitoring", element: <MonitoringPage /> },
      { path: "/activity", element: <ActivityPage /> },
      { path: "/history", element: <HistoryPage /> },
      { path: "/settings", element: <SettingsPage /> },
      { path: "/about", element: <AboutPage /> },
    ],
  },
];
