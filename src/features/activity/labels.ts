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
  hidden: "Hidden",
  background: "Background",
  unknown: "Unknown",
};

export const sources: Record<ActivitySource, string> = {
  own_server: "NetScope as DNS server",
  adguard_home: "AdGuard Home",
  pi_hole: "Pi-hole",
};

export const requestsText = (count: number) => `${count} ${count === 1 ? "request" : "requests"}`;
