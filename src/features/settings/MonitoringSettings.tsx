import { useState, type FormEvent } from "react";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { Card, CardTitle } from "@/components/ui/card";
import { InputField, SelectField } from "@/components/ui/field";
import type { AppSettings, Limits } from "@/types/models";
import { formatDuration } from "@/utils/format";
import { useUpdateSettings } from "./useSettings";

const intervals = [2, 5, 10, 30, 60, 300];
const keepChoices = [30, 90, 365, 730];
const steps = ["excellent", "good", "fair", "poor"] as const;
const rows = [
  { key: "latencyMs", label: "Latency", unit: "ms" },
  { key: "jitterMs", label: "Jitter", unit: "ms" },
  { key: "lossPercent", label: "Packet loss", unit: "%" },
] as const;

const withCurrent = (choices: number[], current: number) =>
  choices.includes(current) ? choices : [...choices, current].sort((a, b) => a - b);

export function MonitoringSettings({ settings }: { settings: AppSettings }) {
  const update = useUpdateSettings();
  const { monitoring } = settings;
  const change = (part: Partial<AppSettings["monitoring"]>) => update.mutate({ ...settings, monitoring: { ...monitoring, ...part } });
  return (
    <Card>
      <CardTitle>Monitoring</CardTitle>
      <div className="mt-4 grid max-w-2xl gap-4 sm:grid-cols-2">
        <SelectField
          label="Check every"
          hint="Shorter intervals notice outages sooner and need more storage."
          value={monitoring.intervalSeconds}
          disabled={update.isPending}
          onChange={(event) => change({ intervalSeconds: Number(event.target.value) })}
        >
          {withCurrent(intervals, monitoring.intervalSeconds).map((seconds) => (
            <option key={seconds} value={seconds}>
              {formatDuration(seconds * 1000)}
            </option>
          ))}
        </SelectField>
        <SelectField
          label="Keep the history for"
          hint="Single checks are kept for one day, then averages."
          value={monitoring.keepDays}
          disabled={update.isPending}
          onChange={(event) => change({ keepDays: Number(event.target.value) })}
        >
          {withCurrent(keepChoices, monitoring.keepDays).map((days) => (
            <option key={days} value={days}>
              {days} days
            </option>
          ))}
        </SelectField>
      </div>
      <div className="mt-4 space-y-2">
        <Choice label="Start monitoring when NetScope opens" checked={monitoring.startsAutomatically} onChange={(startsAutomatically) => change({ startsAutomatically })} />
        <Choice
          label="Check the Internet with 1.1.1.1 and 8.8.8.8"
          checked={monitoring.checksInternet}
          onChange={(checksInternet) => change({ checksInternet })}
        />
      </div>
      <LimitsForm key={JSON.stringify(monitoring)} settings={settings} />
    </Card>
  );
}

function Choice({ label, checked, onChange }: { label: string; checked: boolean; onChange: (checked: boolean) => void }) {
  return (
    <label className="flex items-center gap-3">
      <input type="checkbox" className="accent-primary size-4" checked={checked} onChange={(event) => onChange(event.target.checked)} />
      {label}
    </label>
  );
}

const toText = (limits: Limits) => steps.map((step) => `${limits[step]}`);

function LimitsForm({ settings }: { settings: AppSettings }) {
  const update = useUpdateSettings();
  const { monitoring } = settings;
  const [draft, setDraft] = useState(() => ({
    latencyMs: toText(monitoring.latencyMs),
    jitterMs: toText(monitoring.jitterMs),
    lossPercent: toText(monitoring.lossPercent),
  }));
  const [expected, setExpected] = useState(`${monitoring.expectedDownloadMbps ?? ""}`);
  const isNumber = (text: string) => /^\d{1,6}$/.test(text);
  const isValid = Object.values(draft).every((values) => values.every(isNumber)) && (expected === "" || isNumber(expected));
  const read = (values: string[]): Limits => ({
    excellent: Number(values[0]),
    good: Number(values[1]),
    fair: Number(values[2]),
    poor: Number(values[3]),
  });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!isValid) return;
    update.mutate({
      ...settings,
      monitoring: {
        ...monitoring,
        latencyMs: read(draft.latencyMs),
        jitterMs: read(draft.jitterMs),
        lossPercent: read(draft.lossPercent),
        expectedDownloadMbps: expected === "" ? null : Number(expected),
      },
    });
  };
  return (
    <form onSubmit={submit} className="mt-6 max-w-2xl space-y-4" aria-label="Health limits">
      <div>
        <h3 className="font-semibold">Health limits</h3>
        <p className="text-muted-foreground mt-1">The highest value that still counts as each rating. Anything above “Poor” is critical.</p>
      </div>
      <table className="w-full">
        <thead>
          <tr className="text-muted-foreground text-left">
            <th className="pb-2 font-normal" />
            {["Excellent", "Good", "Fair", "Poor"].map((name) => (
              <th key={name} className="pb-2 pl-2 font-normal">
                {name}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {rows.map(({ key, label, unit }) => (
            <tr key={key}>
              <th className="py-1 text-left font-medium whitespace-nowrap">
                {label} ({unit})
              </th>
              {steps.map((step, index) => (
                <td key={step} className="py-1 pl-2">
                  <input
                    inputMode="numeric"
                    aria-label={`${label}, ${step}`}
                    aria-invalid={!isNumber(draft[key][index]!)}
                    className="bg-background aria-invalid:border-destructive h-9 w-full rounded-md border px-3 tabular-nums focus-visible:outline-2"
                    value={draft[key][index]}
                    onChange={(event) => setDraft({ ...draft, [key]: draft[key].map((old, at) => (at === index ? event.target.value : old)) })}
                  />
                </td>
              ))}
            </tr>
          ))}
        </tbody>
      </table>
      <div className="max-w-xs">
        <InputField
          label="Expected download speed (Mbit/s)"
          hint="What your provider promises. Leave empty to ignore speed tests in the score."
          inputMode="numeric"
          value={expected}
          onChange={(event) => setExpected(event.target.value)}
        />
      </div>
      {update.error && <ErrorNotice error={update.error} />}
      <Button type="submit" variant="outline" disabled={!isValid || update.isPending}>
        Save limits
      </Button>
    </form>
  );
}
