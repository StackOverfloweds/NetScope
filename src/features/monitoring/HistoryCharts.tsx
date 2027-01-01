import { ErrorNotice } from "@/components/ErrorNotice";
import type { HistoryRange, TargetKind } from "@/types/models";
import { formatRtt, formatSpeed } from "@/utils/format";
import { TimeChart } from "./TimeChart";
import { useHistory } from "./useMonitoring";

const percent = (value: number) => `${value < 10 && !Number.isInteger(value) ? value.toFixed(1) : Math.round(value)}%`;

interface Props {
  networkId: number | undefined;
  range: HistoryRange;
}

export function ResponseChart({ networkId, range, kind, deviceId, title }: Props & { kind: TargetKind; deviceId: number | null; title: string }) {
  const { data, error } = useHistory(networkId, kind, deviceId, range);
  if (error) return <ErrorNotice error={error} />;
  if (!data) return <p className="text-muted-foreground">{networkId === undefined ? "Nothing was measured in this network yet." : "Loading…"}</p>;
  return (
    <TimeChart
      title={title}
      from={data.from}
      to={data.to}
      stepMs={data.stepMs}
      times={data.points.map((point) => point.at)}
      series={[{ label: "Response time", color: "var(--primary)", values: data.points.map((point) => point.latencyUs) }]}
      failures={{ label: "Packet loss", values: data.points.map((point) => point.lossPercent), format: percent }}
      format={(value) => formatRtt(value)!}
      formatScale={(value) => `${value / 1000} ms`}
    />
  );
}

export function TrafficChart({ networkId, range }: Props) {
  const { data, error } = useHistory(networkId, "interface", null, range);
  if (error) return <ErrorNotice error={error} />;
  if (!data) return <p className="text-muted-foreground">{networkId === undefined ? "Nothing was measured in this network yet." : "Loading…"}</p>;
  return (
    <TimeChart
      title="Traffic of this computer"
      from={data.from}
      to={data.to}
      stepMs={data.stepMs}
      times={data.points.map((point) => point.at)}
      series={[
        { label: "Download", color: "var(--chart-download)", values: data.points.map((point) => point.rxBps) },
        { label: "Upload", color: "var(--chart-upload)", values: data.points.map((point) => point.txBps) },
      ]}
      format={formatSpeed}
    />
  );
}
