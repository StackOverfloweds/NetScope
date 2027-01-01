import type { RouteObject } from "react-router";
import { AppLayout } from "@/components/layout/AppLayout";
import { NotImplemented } from "@/components/NotImplemented";
import { AboutPage } from "@/pages/AboutPage";
import { DashboardPage } from "@/pages/DashboardPage";
import { DevicesPage } from "@/pages/DevicesPage";
import { DiscoveryPage } from "@/pages/DiscoveryPage";
import { HistoryPage } from "@/pages/HistoryPage";
import { SettingsPage } from "@/pages/SettingsPage";

export const routes: RouteObject[] = [
  {
    element: <AppLayout />,
    children: [
      { path: "/", element: <DashboardPage /> },
      { path: "/discovery", element: <DiscoveryPage /> },
      { path: "/topology", element: <NotImplemented phase={4} description="See how devices connect, with the evidence and confidence behind each link." /> },
      { path: "/devices", element: <DevicesPage /> },
      { path: "/diagnostics", element: <NotImplemented phase={5} description="Run ping, traceroute, DNS and throughput tests." /> },
      { path: "/monitoring", element: <NotImplemented phase={6} description="Track latency, packet loss and availability over time." /> },
      { path: "/history", element: <HistoryPage /> },
      { path: "/settings", element: <SettingsPage /> },
      { path: "/about", element: <AboutPage /> },
    ],
  },
];
