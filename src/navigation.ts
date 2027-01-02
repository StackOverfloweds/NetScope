import {
  Activity, AppWindow, Gauge, History, Info, LayoutDashboard, MonitorSmartphone, Network, Radar, Settings,
  type LucideIcon,
} from "lucide-react";

export interface NavigationItem {
  path: string;
  title: string;
  icon: LucideIcon;
}

export const navigation: NavigationItem[] = [
  { path: "/", title: "Dashboard", icon: LayoutDashboard },
  { path: "/discovery", title: "Network Discovery", icon: Radar },
  { path: "/topology", title: "Network Topology", icon: Network },
  { path: "/devices", title: "Devices", icon: MonitorSmartphone },
  { path: "/diagnostics", title: "Network Diagnostics", icon: Gauge },
  { path: "/monitoring", title: "Performance Monitoring", icon: Activity },
  { path: "/activity", title: "Internet Activity", icon: AppWindow },
  { path: "/history", title: "Scan History", icon: History },
  { path: "/settings", title: "Settings", icon: Settings },
  { path: "/about", title: "About", icon: Info },
];
