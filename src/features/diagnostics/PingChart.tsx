import { useState } from "react";
import type { PingResult } from "@/types/models";
import { formatRtt } from "@/utils/format";

const WIDTH = 1000;
const HEIGHT = 160;

/** A round number at or above the slowest answer. */
export function niceTop(milliseconds: number): number {
  const power = 10 ** Math.floor(Math.log10(Math.max(milliseconds, 0.1)));
  return [1, 2, 5, 10].map((step) => step * power).find((value) => value >= milliseconds - 1e-9)!;
}

/** Answers in a row become one line, so a lost answer leaves a gap. */
function segments(replies: (number | null)[]): number[][] {
  const found: number[][] = [];
  replies.forEach((reply, index) => {
    if (reply === null) return;
    if (index > 0 && replies[index - 1] !== null) found.at(-1)!.push(index);
    else found.push([index]);
  });
  return found;
}

export function PingChart({ result }: { result: PingResult }) {
  const [hovered, setHovered] = useState<number>();
  const replies = result.repliesUs;
  const top = niceTop((result.summary.maxUs ?? 1000) / 1000);
  const slots = Math.max(result.planned, 2);
  const x = (index: number) => ((index + 0.5) / slots) * WIDTH;
  const y = (reply: number) => HEIGHT - (reply / 1000 / top) * HEIGHT;
  const lost = replies.flatMap((reply, index) => (reply === null ? [index] : []));
  const current = hovered !== undefined && hovered < replies.length ? hovered : undefined;
  const describe = (reply: number | null) => formatRtt(reply) ?? "No answer";

  return (
    <figure aria-label="Response time of every ping">
      <div className="flex gap-2">
        <div className="text-muted-foreground flex h-40 w-14 shrink-0 flex-col justify-between text-right text-xs tabular-nums" aria-hidden>
          <span className="-translate-y-1/2">{top} ms</span>
          <span>{top / 2} ms</span>
          <span className="translate-y-1/2">0 ms</span>
        </div>
        <div
          className="relative h-40 min-w-0 flex-1"
          onPointerMove={(event) => {
            const box = event.currentTarget.getBoundingClientRect();
            setHovered(Math.max(0, Math.floor(((event.clientX - box.left) / box.width) * slots)));
          }}
          onPointerLeave={() => setHovered(undefined)}
        >
          <svg viewBox={`0 0 ${WIDTH} ${HEIGHT}`} preserveAspectRatio="none" className="size-full overflow-visible" aria-hidden>
            {[0, HEIGHT / 2, HEIGHT].map((line) => (
              <line key={line} x1={0} x2={WIDTH} y1={line} y2={line} className="stroke-border" vectorEffect="non-scaling-stroke" />
            ))}
            {lost.map((index) => (
              <line key={index} x1={x(index)} x2={x(index)} y1={HEIGHT - 14} y2={HEIGHT} className="stroke-destructive" strokeWidth={3} vectorEffect="non-scaling-stroke" />
            ))}
            {segments(replies).map((indexes) => (
              <polyline
                key={indexes[0]}
                // A single answer is a line without length, which its round ends turn into a dot.
                points={(indexes.length === 1 ? [indexes[0]!, indexes[0]!] : indexes).map((index) => `${x(index)},${y(replies[index]!)}`).join(" ")}
                fill="none"
                className="stroke-primary"
                strokeWidth={indexes.length === 1 ? 6 : 2}
                strokeLinecap="round"
                strokeLinejoin="round"
                vectorEffect="non-scaling-stroke"
              />
            ))}
            {current !== undefined && (
              <line x1={x(current)} x2={x(current)} y1={0} y2={HEIGHT} className="stroke-muted-foreground" vectorEffect="non-scaling-stroke" />
            )}
          </svg>
          {current !== undefined && (
            <div
              className="bg-card pointer-events-none absolute top-1 rounded-md border px-2 py-1 whitespace-nowrap shadow-sm"
              style={{
                left: `${((current + 0.5) / slots) * 100}%`,
                transform: current > slots / 2 ? "translateX(calc(-100% - 8px))" : "translateX(8px)",
              }}
            >
              <span className="font-semibold tabular-nums">{describe(replies[current]!)}</span>{" "}
              <span className="text-muted-foreground">ping {current + 1}</span>
            </div>
          )}
        </div>
      </div>
      <figcaption className="text-muted-foreground mt-3 flex flex-wrap items-center gap-x-5 gap-y-1">
        <span>Response time, oldest on the left</span>
        {lost.length > 0 && (
          <span className="flex items-center gap-2">
            <span className="bg-destructive inline-block h-3 w-1" aria-hidden /> No answer ({lost.length})
          </span>
        )}
      </figcaption>
      <details className="mt-3">
        <summary className="cursor-pointer">All answers</summary>
        <ol className="mt-2 grid max-h-48 grid-cols-[repeat(auto-fill,minmax(8rem,1fr))] gap-x-4 overflow-y-auto tabular-nums">
          {replies.map((reply, index) => (
            <li key={index} className={reply === null ? "text-destructive" : undefined}>
              {index + 1}: {describe(reply)}
            </li>
          ))}
        </ol>
      </details>
    </figure>
  );
}
