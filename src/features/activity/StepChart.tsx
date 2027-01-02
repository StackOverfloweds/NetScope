import { useState } from "react";
import { Table, Td, Th } from "@/components/ui/table";
import { roundTop } from "@/features/monitoring/TimeChart";
import { formatTime } from "@/utils/format";

interface Steps {
  from: number;
  stepMs: number;
  steps: number[];
}

const clock = new Intl.DateTimeFormat(undefined, { timeStyle: "short" });
const day = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

interface Props extends Steps {
  title: string;
  /** Heading of the values in the table. */
  unit: string;
  format: (value: number) => string;
  /** The smallest scale, so that almost nothing does not look like a lot. */
  smallest?: number;
}

/** Bars of one unit width, with a gap between them. */
function Bars({ steps, top }: { steps: number[]; top: number }) {
  return (
    <svg viewBox={`0 0 ${steps.length} 100`} preserveAspectRatio="none" className="size-full" aria-hidden>
      {steps.map((count, index) => {
        if (count === 0) return null;
        // One request stays visible next to a thousand.
        const height = Math.max((count / top) * 100, 3);
        return <rect key={index} x={index + 0.12} width={0.76} y={100 - height} height={height} className="fill-primary" />;
      })}
    </svg>
  );
}

export function Strip({ steps }: { steps: number[] }) {
  return (
    <div className="border-border h-7 w-full min-w-40 border-b">
      <Bars steps={steps} top={Math.max(...steps, 1)} />
    </div>
  );
}

export function StepChart({ from, stepMs, steps, title, unit, format, smallest = 2 }: Props) {
  const [hovered, setHovered] = useState<number>();
  // Half of it is on the scale too, and there are no half requests.
  const round = roundTop(Math.max(...steps, smallest));
  const top = round % 2 === 0 ? round : round + 1;
  const to = from + steps.length * stepMs;
  const label = (time: number) => (to - from > 2 * 86_400_000 ? day : clock).format(time);
  const current = hovered !== undefined && hovered < steps.length ? hovered : undefined;
  const middle = current === undefined ? 0 : ((current + 0.5) / steps.length) * 100;
  return (
    <figure aria-label={title}>
      <div className="flex gap-2">
        <div className="text-muted-foreground flex h-40 min-w-10 shrink-0 flex-col justify-between text-right text-xs tabular-nums" aria-hidden>
          <span className="-translate-y-1/2">{format(top)}</span>
          <span>{format(top / 2)}</span>
          <span className="translate-y-1/2">0</span>
        </div>
        <div className="min-w-0 flex-1">
          <div
            className="relative h-40"
            onPointerMove={(event) => {
              const box = event.currentTarget.getBoundingClientRect();
              const index = Math.floor(((event.clientX - box.left) / box.width) * steps.length);
              setHovered(Math.min(Math.max(index, 0), steps.length - 1));
            }}
            onPointerLeave={() => setHovered(undefined)}
          >
            {["top-0", "top-1/2", "top-full"].map((place) => (
              <div key={place} className={`border-border absolute inset-x-0 border-t ${place}`} aria-hidden />
            ))}
            {current !== undefined && (
              <div className="bg-accent absolute inset-y-0" style={{ left: `${(current / steps.length) * 100}%`, width: `${100 / steps.length}%` }} aria-hidden />
            )}
            <div className="absolute inset-0">
              <Bars steps={steps} top={top} />
            </div>
            {current !== undefined && (
              <div
                className="bg-card pointer-events-none absolute top-1 z-10 rounded-md border px-2 py-1 whitespace-nowrap shadow-sm"
                style={{ left: `${middle}%`, transform: middle > 50 ? "translateX(calc(-100% - 12px))" : "translateX(12px)" }}
              >
                <p className="text-muted-foreground">{formatTime(from + current * stepMs)}</p>
                <p className="font-semibold tabular-nums">{format(steps[current]!)}</p>
              </div>
            )}
          </div>
          <div className="text-muted-foreground mt-2 flex justify-between text-xs tabular-nums" aria-hidden>
            {[from, (from + to) / 2, to].map((time) => (
              <span key={time}>{label(time)}</span>
            ))}
          </div>
        </div>
      </div>
      <details className="mt-2">
        <summary className="cursor-pointer">Show as a table</summary>
        <div className="mt-2 max-h-60 overflow-y-auto">
          <Table aria-label={`${title}, table`}>
            <thead>
              <tr>
                <Th>Time</Th>
                <Th className="text-right">{unit}</Th>
              </tr>
            </thead>
            <tbody>
              {steps
                .map((count, index) => (
                  <tr key={index}>
                    <Td>{formatTime(from + index * stepMs)}</Td>
                    <Td className="text-right">{format(count)}</Td>
                  </tr>
                ))
                .reverse()}
            </tbody>
          </Table>
        </div>
      </details>
    </figure>
  );
}
