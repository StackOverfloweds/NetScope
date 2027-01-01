import type { Health, Rating } from "@/types/models";
import { cn } from "@/utils/cn";
import { factors, ratings } from "./labels";

export function RatingLabel({ rating }: { rating: Rating }) {
  const { label, className } = ratings[rating];
  return (
    <span className="flex items-center gap-2 whitespace-nowrap">
      <span className={cn("size-2 rounded-full", className)} aria-hidden /> {label}
    </span>
  );
}

export function HealthView({ health }: { health: Health }) {
  return (
    <div className="grid gap-x-10 gap-y-4 lg:grid-cols-[auto_1fr]">
      <div>
        <p className="text-4xl font-semibold tabular-nums">{health.score}</p>
        <p className="text-muted-foreground">of 100</p>
        <div className="mt-2 font-medium">
          <RatingLabel rating={health.rating} />
        </div>
      </div>
      <div>
        <ul className="grid gap-x-8 gap-y-2 sm:grid-cols-2">
          {health.factors.map(({ kind, rating, detail }) => (
            <li key={kind}>
              <div className="flex items-baseline justify-between gap-3">
                <span className="font-medium">{factors[kind]}</span>
                <RatingLabel rating={rating} />
              </div>
              <p className="text-muted-foreground">{detail}</p>
            </li>
          ))}
        </ul>
        <p className="text-muted-foreground mt-4">The weakest part decides the score. You can change the limits in Settings.</p>
      </div>
    </div>
  );
}
