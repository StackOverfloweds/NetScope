import type { ReactNode } from "react";

/** Empty values are shown as "Not Available", never left blank or guessed. */
export function DescriptionList({ rows }: { rows: [label: string, value: ReactNode][] }) {
  return (
    <dl className="grid grid-cols-[max-content_1fr] gap-x-6 gap-y-2.5">
      {rows.map(([label, value]) => {
        const missing = value === null || value === undefined || value === "" || (Array.isArray(value) && !value.length);
        return (
          <div key={label} className="contents">
            <dt className="text-muted-foreground">{label}</dt>
            <dd className={missing ? "text-muted-foreground" : "min-w-0 break-words tabular-nums select-text"}>
              {missing ? "Not Available" : Array.isArray(value) ? value.map((item, i) => <div key={i}>{item}</div>) : value}
            </dd>
          </div>
        );
      })}
    </dl>
  );
}
