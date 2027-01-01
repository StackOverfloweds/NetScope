import type { PingSummary } from "@/types/models";

/** Key numbers of a result. Missing ones say so. */
export function Figures({ items, isRunning = false }: { items: [label: string, value: string | null][]; isRunning?: boolean }) {
  return (
    <dl className="grid grid-cols-[repeat(auto-fill,minmax(9rem,1fr))] gap-4">
      {items.map(([label, value]) => (
        <div key={label}>
          <dt className="text-muted-foreground">{label}</dt>
          <dd className={value === null ? "text-muted-foreground mt-0.5" : "mt-0.5 text-lg font-semibold"}>{value ?? (isRunning ? "Waiting…" : "Not Available")}</dd>
        </div>
      ))}
    </dl>
  );
}

export function lossOf({ sent, received }: PingSummary): string | null {
  if (sent === 0) return null;
  const percent = (100 * (sent - received)) / sent;
  return `${Number.isInteger(percent) ? percent : percent.toFixed(1)}%`;
}
