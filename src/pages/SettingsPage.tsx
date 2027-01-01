import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { Card, CardTitle } from "@/components/ui/card";
import { SelectField } from "@/components/ui/field";
import { MonitoringSettings } from "@/features/settings/MonitoringSettings";
import { themes } from "@/features/settings/themes";
import { useSettings, useUpdateSettings } from "@/features/settings/useSettings";

const staleChoices = [
  { hours: 24, label: "1 day" },
  { hours: 72, label: "3 days" },
  { hours: 168, label: "1 week" },
  { hours: 720, label: "30 days" },
];

export function SettingsPage() {
  const { data: settings, error } = useSettings();
  const update = useUpdateSettings();

  if (error) return <ErrorNotice error={error} />;
  if (!settings) return <p className="text-muted-foreground">Loading settings…</p>;

  return (
    <div className="space-y-4">
    <Card>
      <CardTitle>Appearance</CardTitle>
      <p className="text-muted-foreground mt-1">System follows the theme of your desktop.</p>
      <div role="group" aria-label="Theme" className="mt-4 flex gap-2">
        {themes.map(({ value, label, icon: Icon }) => {
          const selected = settings.theme === value;
          return (
            <Button
              key={value}
              variant={selected ? "default" : "outline"}
              aria-pressed={selected}
              disabled={update.isPending}
              onClick={() => update.mutate({ ...settings, theme: value })}
            >
              <Icon aria-hidden />
              {label}
            </Button>
          );
        })}
      </div>
    </Card>
    <Card>
      <CardTitle className="mb-4">Network map</CardTitle>
      <div className="max-w-sm">
        <SelectField
          label="Trust a connection for"
          hint="After this time without new evidence, a connection is shown as less certain."
          value={settings.topologyStaleHours}
          disabled={update.isPending}
          onChange={(event) => update.mutate({ ...settings, topologyStaleHours: Number(event.target.value) })}
        >
          {staleChoices.map(({ hours, label }) => (
            <option key={hours} value={hours}>
              {label}
            </option>
          ))}
        </SelectField>
      </div>
    </Card>
    <MonitoringSettings settings={settings} />
    </div>
  );
}
