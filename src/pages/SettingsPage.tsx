import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { Card, CardTitle } from "@/components/ui/card";
import { themes } from "@/features/settings/themes";
import { useSettings, useUpdateSettings } from "@/features/settings/useSettings";

export function SettingsPage() {
  const { data: settings, error } = useSettings();
  const update = useUpdateSettings();

  if (error) return <ErrorNotice error={error} />;
  if (!settings) return <p className="text-muted-foreground">Loading settings…</p>;

  return (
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
  );
}
