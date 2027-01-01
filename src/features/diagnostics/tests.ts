import { Activity, Gauge, Globe, Network, Route, Stethoscope, type LucideIcon } from "lucide-react";
import type { DiagnosticRequest, RunStatus } from "@/types/models";

export type TestKind = DiagnosticRequest["kind"];

export const tests: Record<TestKind, { label: string; icon: LucideIcon; description: string }> = {
  check: {
    label: "Connection check",
    icon: Stethoscope,
    description: "Finds out where a problem is: this computer, the local network, the Internet or DNS. Sends a few pings to 1.1.1.1 or 8.8.8.8.",
  },
  ping: { label: "Ping", icon: Activity, description: "Measures how fast and how reliably a device or website answers." },
  traceroute: { label: "Traceroute", icon: Route, description: "Shows the routers on the way to a device or website." },
  dns: {
    label: "DNS",
    icon: Globe,
    description: "Measures how fast the DNS servers of this network answer, compared with the public server 1.1.1.1.",
  },
  internet_speed: {
    label: "Internet speed",
    icon: Gauge,
    description: "Measures download and upload to a server on the Internet. Uses a lot of data on fast connections.",
  },
  lan_speed: {
    label: "LAN speed",
    icon: Network,
    description: "Measures the speed to another device in your own network, without the Internet.",
  },
};

export const testKinds = Object.keys(tests) as TestKind[];

export const runStatuses: Record<RunStatus, string> = {
  running: "Running",
  completed: "Completed",
  cancelled: "Stopped",
  failed: "Failed",
};

export function targetOf(request: DiagnosticRequest): string {
  switch (request.kind) {
    case "check":
      return "This connection";
    case "dns":
      return request.name;
    case "internet_speed":
      return request.source.type === "m_lab" ? "Measurement Lab" : request.source.url;
    default:
      return request.target;
  }
}
