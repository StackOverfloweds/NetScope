import { certainty, confidences, connections, manualCertainty } from "./links";

const kinds = ["ethernet", "wireless", "l2_membership", "l3_gateway"] as const;
const Line = ({ color, style }: { color: string; style: ReturnType<typeof certainty> }) => (
  <svg width="36" height="8" aria-hidden className="shrink-0">
    <line x1="0" y1="4" x2="36" y2="4" stroke={color} strokeWidth={style.width} strokeDasharray={style.dash} />
  </svg>
);

export function Legend() {
  return (
    <ul aria-label="Legend" className="text-muted-foreground flex flex-wrap gap-x-5 gap-y-1.5">
      {kinds.map((kind) => (
        <li key={kind} className="flex items-center gap-2">
          <Line color={connections[kind].color} style={confidences.strong} /> {connections[kind].label}
        </li>
      ))}
      {[...Object.values(confidences), manualCertainty].map((style) => (
        <li key={style.label} className="flex items-center gap-2" title={style.meaning}>
          <Line color="currentColor" style={style} /> {style.label}
        </li>
      ))}
    </ul>
  );
}
