import type { ActivitySource, Category } from "@/types/models";

export const categories: Record<Category, string> = {
  video: "Video",
  social: "Social media",
  messaging: "Messages",
  music: "Music",
  games: "Games",
  shopping: "Shopping and travel",
  web: "Web search",
  work: "Work and tools",
  local: "Local network",
  hidden: "Hidden",
  background: "Background",
  unknown: "Unknown",
};

export const sources: Record<ActivitySource, string> = {
  gateway: "Gateway router (all devices)",
  capture: "Mirror port of a switch",
  own_server: "NetScope as DNS server",
  adguard_home: "AdGuard Home",
  pi_hole: "Pi-hole",
};

interface Amount {
  rxBytes: number;
  txBytes: number;
}

export const bytesOf = ({ rxBytes, txBytes }: Amount) => rxBytes + txBytes;

export function shareText(part: number, whole: number) {
  const percent = whole > 0 ? (part / whole) * 100 : 0;
  return percent > 0 && percent < 1 ? "< 1%" : `${Math.round(percent)}%`;
}

/** Average bits per second in each step. The last step is not over yet. */
export function speedsOf({ from, stepMs, traffic }: { from: number; stepMs: number; traffic: number[] }, now: number) {
  return traffic.map((bytes, index) => {
    const passed = Math.min(Math.max(now - (from + index * stepMs), 1000), stepMs);
    return (bytes * 8000) / passed;
  });
}

export const requestsText = (count: number) => `${count} ${count === 1 ? "request" : "requests"}`;
