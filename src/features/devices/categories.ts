import {
  Camera, CircleHelp, Cpu, Laptop, Monitor, Network, Printer, Router, Server, Smartphone, Split, Wifi,
  type LucideIcon,
} from "lucide-react";
import type { DeviceCategory } from "@/types/models";

export const categories: Record<DeviceCategory, { label: string; icon: LucideIcon }> = {
  gateway: { label: "Gateway", icon: Network },
  router: { label: "Router", icon: Router },
  switch: { label: "Switch", icon: Split },
  access_point: { label: "Access point", icon: Wifi },
  server: { label: "Server", icon: Server },
  desktop: { label: "Desktop", icon: Monitor },
  laptop: { label: "Laptop", icon: Laptop },
  smartphone: { label: "Smartphone", icon: Smartphone },
  printer: { label: "Printer", icon: Printer },
  iot: { label: "IoT", icon: Cpu },
  camera: { label: "Camera", icon: Camera },
  unknown: { label: "Unknown", icon: CircleHelp },
};

export const categoryList = Object.keys(categories) as DeviceCategory[];
