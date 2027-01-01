import { InputField } from "@/components/ui/field";
import type { DiscoveryMethod } from "@/types/models";
import type { CustomDraft } from "./draft";

const methods: { value: DiscoveryMethod; label: string }[] = [
  { value: "arp", label: "ARP" },
  { value: "icmp", label: "Ping" },
  { value: "mdns", label: "mDNS" },
  { value: "ssdp", label: "SSDP / UPnP" },
  { value: "hostname", label: "Host names" },
  { value: "tcp_ports", label: "TCP ports" },
];

interface Props {
  draft: CustomDraft;
  portsInvalid: boolean;
  onChange: (draft: CustomDraft) => void;
}

export function CustomProfileForm({ draft, portsInvalid, onChange }: Props) {
  const number = (key: "timeoutMs" | "retryCount" | "concurrency" | "rateLimitPps", label: string, min: number, max: number) => (
    <InputField
      label={label}
      type="number"
      min={min}
      max={max}
      required
      value={draft[key]}
      onChange={(event) => onChange({ ...draft, [key]: event.target.value })}
    />
  );
  const scansPorts = draft.methods.includes("tcp_ports");

  return (
    <div className="space-y-4 border-t pt-4">
      <fieldset>
        <legend className="mb-1.5 font-medium">Methods</legend>
        <div className="flex flex-wrap gap-x-5 gap-y-2">
          {methods.map(({ value, label }) => (
            <label key={value} className="flex items-center gap-2">
              <input
                type="checkbox"
                className="accent-primary size-4"
                checked={draft.methods.includes(value)}
                onChange={(event) =>
                  onChange({
                    ...draft,
                    methods: event.target.checked
                      ? [...draft.methods, value]
                      : draft.methods.filter((method) => method !== value),
                  })
                }
              />
              {label}
            </label>
          ))}
        </div>
      </fieldset>
      <div className="grid grid-cols-2 gap-4 xl:grid-cols-4">
        {number("timeoutMs", "Timeout (ms)", 50, 30000)}
        {number("retryCount", "Retries", 0, 10)}
        {number("concurrency", "Parallel probes", 1, 1024)}
        {number("rateLimitPps", "Probes per second", 1, 1000)}
      </div>
      {scansPorts && (
        <InputField
          label="Ports"
          value={draft.ports}
          error={portsInvalid ? "Use numbers from 1 to 65535, such as 22, 80, 8000-8010" : undefined}
          onChange={(event) => onChange({ ...draft, ports: event.target.value })}
        />
      )}
      <InputField
        label="Never contact"
        placeholder="192.168.1.50, 192.168.1.64/28"
        hint="Addresses or ranges to leave alone, separated by commas."
        value={draft.excludes}
        onChange={(event) => onChange({ ...draft, excludes: event.target.value })}
      />
    </div>
  );
}
