import { useState } from "react";
import { Table, Td, Th } from "@/components/ui/table";
import { cn } from "@/utils/cn";
import { formatTime } from "@/utils/format";

const WIDTH = 1000;
const HEIGHT = 160;

export interface Series {
  label: string;
  /** Stroke and fill color of the line and its key. */
  color: string;
  values: (number | null)[];
}

interface Props {
  title: string;
  from: number;
  to: number;
  stepMs: number;
  times: number[];
  series: Series[];
  /** Points where something failed, drawn at the bottom. */
  failures?: { label: string; values: (number | null)[]; format: (value: number) => string };
  format: (value: number) => string;
  /** For the scale, which always has round numbers. */
  formatScale?: (value: number) => string;
}

/** A round number at or above the highest value. */
export function roundTop(value: number): number {
  const power = 10 ** Math.floor(Math.log10(Math.max(value, 1e-6)));
  return [1, 2, 5, 10].map((step) => step * power).find((top) => top >= value * (1 - 1e-9))!;
}

const clock = new Intl.DateTimeFormat(undefined, { timeStyle: "short" });
const day = new Intl.DateTimeFormat(undefined, { month: "short", day: "numeric" });

/** Lines over time, with a gap wherever nothing was measured. */
export function TimeChart({ title, from, to, stepMs, times, series, failures, format, formatScale = format }: Props) {
  const [hovered, setHovered] = useState<number>();
  const highest = Math.max(0, ...series.flatMap(({ values }) => values.map((value) => value ?? 0)));
  const top = roundTop(highest || 1);
  const x = (time: number) => ((time + stepMs / 2 - from) / (to - from)) * WIDTH;
  const y = (value: number) => HEIGHT - (value / top) * HEIGHT;
  const label = (time: number) => (to - from > 2 * 86_400_000 ? day : clock).format(time);
  const current = hovered !== undefined && hovered < times.length ? hovered : undefined;
  const failed = (index: number) => (failures?.values[index] ?? 0) > 0;

  const segments = (values: (number | null)[]) => {
    const found: number[][] = [];
    values.forEach((value, index) => {
      if (value === null) return;
      const isJoined = index > 0 && values[index - 1] !== null && times[index]! - times[index - 1]! <= stepMs * 2;
      if (isJoined) found.at(-1)!.push(index);
      else found.push([index]);
    });
    return found;
  };
  const findNearest = (time: number) => {
    let nearest: number | undefined;
    times.forEach((candidate, index) => {
      if (nearest === undefined || Math.abs(candidate - time) < Math.abs(times[nearest]! - time)) nearest = index;
    });
    return nearest;
  };

  if (times.length === 0) return <p className="text-muted-foreground">Nothing was measured in this period.</p>;
  return (
    <figure aria-label={title}>
      <div className="flex gap-2">
        <div className="text-muted-foreground flex h-40 w-16 shrink-0 flex-col justify-between text-right text-xs tabular-nums" aria-hidden>
          <span className="-translate-y-1/2">{formatScale(top)}</span>
          <span>{formatScale(top / 2)}</span>
          <span className="translate-y-1/2">0</span>
        </div>
        <div className="min-w-0 flex-1">
          <div
            className="relative h-40"
            onPointerMove={(event) => {
              const box = event.currentTarget.getBoundingClientRect();
              setHovered(findNearest(from + ((event.clientX - box.left) / box.width) * (to - from) - stepMs / 2));
            }}
            onPointerLeave={() => setHovered(undefined)}
          >
            <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" className="size-full overflow-visible" aria-hidden>
              {[0, HEIGHT / 2, HEIGHT].map((line) => (
                <line key={line} x1={0} x2={WIDTH} y1={line} y2={line} className="stroke-border" vectorEffect="non-scaling-stroke" />
              ))}
              {times.map((time, index) =>
                failed(index) ? (
                  <line key={time} x1={x(time)} x2={x(time)} y1={HEIGHT - 14} y2={HEIGHT} className="stroke-destructive" strokeWidth={3} vectorEffect="non-scaling-stroke" />
                ) : null,
              )}
              {series.flatMap(({ label: name, color, values }) =>
                segments(values).map((indexes) => (
                  <polyline
                    key={`${name} ${indexes[0]}`}
                    // A single point is a line without length, which its round ends turn into a dot.
                    points={(indexes.length === 1 ? [indexes[0]!, indexes[0]!] : indexes).map((index) => `${x(times[index]!)},${y(values[index]!)}`).join(" ")}
                    fill="none"
                    stroke={color}
                    strokeWidth={indexes.length === 1 ? 5 : 2}
                    strokeLinecap="round"
                    strokeLinejoin="round"
                    vectorEffect="non-scaling-stroke"
                  />
                )),
              )}
              {current !== undefined && (
                <line x1={x(times[current]!)} x2={x(times[current]!)} y1={0} y2={HEIGHT} className="stroke-muted-foreground" vectorEffect="non-scaling-stroke" />
              )}
            </svg>
            {current !== undefined && (
              <div
                className="bg-card pointer-events-none absolute top-1 z-10 rounded-md border px-2 py-1 whitespace-nowrap shadow-sm"
                style={{
                  left: `${x(times[current]!) / 10}%`,
                  transform: x(times[current]!) > WIDTH / 2 ? "translateX(calc(-100% - 8px))" : "translateX(8px)",
                }}
              >
                <p className="text-muted-foreground">{formatTime(times[current]!)}</p>
                {series.map(({ label: name, color, values }) => (
                  <p key={name} className="flex items-center gap-2">
                    {series.length > 1 && <span className="h-0.5 w-3" style={{ background: color }} aria-hidden />}
                    <span className="font-semibold tabular-nums">{values[current] === null ? "No answer" : format(values[current]!)}</span>
                    <span className="text-muted-foreground">{name}</span>
                  </p>
                ))}
                {failures && failed(current) && (
                  <p>
                    <span className="font-semibold tabular-nums">{failures.format(failures.values[current]!)}</span>{" "}
                    <span className="text-muted-foreground">{failures.label}</span>
                  </p>
                )}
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
      <figcaption className={cn("text-muted-foreground mt-2 flex flex-wrap items-center gap-x-5 gap-y-1", series.length < 2 && !failures && "sr-only")}>
        {series.length > 1 &&
          series.map(({ label: name, color }) => (
            <span key={name} className="flex items-center gap-2">
              <span className="h-0.5 w-4" style={{ background: color }} aria-hidden /> {name}
            </span>
          ))}
        {failures && times.some((_, index) => failed(index)) && (
          <span className="flex items-center gap-2">
            <span className="bg-destructive inline-block h-3 w-1" aria-hidden /> {failures.label}
          </span>
        )}
      </figcaption>
      <details className="mt-2">
        <summary className="cursor-pointer">Show as a table</summary>
        <div className="mt-2 max-h-60 overflow-y-auto">
          <Table aria-label={`${title}, table`}>
            <thead>
              <tr>
                <Th>Time</Th>
                {series.map(({ label: name }) => (
                  <Th key={name}>{name}</Th>
                ))}
                {failures && <Th>{failures.label}</Th>}
              </tr>
            </thead>
            <tbody>
              {times
                .map((time, index) => (
                  <tr key={time}>
                    <Td>{formatTime(time)}</Td>
                    {series.map(({ label: name, values }) => (
                      <Td key={name}>{values[index] === null ? "–" : format(values[index]!)}</Td>
                    ))}
                    {failures && <Td>{failures.values[index] === null ? "–" : failures.format(failures.values[index]!)}</Td>}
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
