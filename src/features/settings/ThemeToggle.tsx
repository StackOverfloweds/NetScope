import { Button } from "@/components/ui/button";
import { themes } from "./themes";
import { useSettings, useUpdateSettings } from "./useSettings";

/** Cycles system, light, dark. */
export function ThemeToggle() {
  const { data: settings } = useSettings();
  const update = useUpdateSettings();
  const index = themes.findIndex((theme) => theme.value === settings?.theme);
  const current = themes[index] ?? themes[0]!;
  const next = themes[(index + 1) % themes.length]!;
  const label = `Theme: ${current.label}. Switch to ${next.label}`;

  return (
    <Button
      variant="ghost"
      size="icon"
      aria-label={label}
      title={label}
      disabled={!settings || update.isPending}
      onClick={() => settings && update.mutate({ ...settings, theme: next.value })}
    >
      <current.icon />
    </Button>
  );
}
