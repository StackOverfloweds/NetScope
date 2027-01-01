import type { DiscoveryMethod, ScanConfig } from "@/types/models";
import { formatPorts, parsePorts } from "@/utils/ports";

/** Form text for the custom profile. It may be invalid while the user types. */
export interface CustomDraft {
  timeoutMs: string;
  retryCount: string;
  concurrency: string;
  rateLimitPps: string;
  methods: DiscoveryMethod[];
  ports: string;
  excludes: string;
}

export const toDraft = (config: ScanConfig): CustomDraft => ({
  timeoutMs: `${config.timeoutMs}`,
  retryCount: `${config.retryCount}`,
  concurrency: `${config.concurrency}`,
  rateLimitPps: `${config.rateLimitPps}`,
  methods: config.methods,
  ports: formatPorts(config.ports),
  excludes: config.excludes.join(", "),
});

/** `null` when the ports cannot be read. The backend checks all limits. */
export function toConfig(draft: CustomDraft): ScanConfig | null {
  const ports = parsePorts(draft.ports);
  if (!ports) return null;
  return {
    timeoutMs: Number(draft.timeoutMs),
    retryCount: Number(draft.retryCount),
    concurrency: Number(draft.concurrency),
    rateLimitPps: Number(draft.rateLimitPps),
    methods: draft.methods,
    ports,
    excludes: draft.excludes.split(/[\s,]+/).filter(Boolean),
  };
}
