import { Pause, Play, Square } from "lucide-react";
import { useState } from "react";
import { Link } from "react-router";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { Card, CardTitle } from "@/components/ui/card";
import { deviceName, findCurrentNetwork, useDevices, useAllNetworks } from "@/features/devices/useDevices";
import { DeviceChoice } from "@/features/monitoring/DeviceChoice";
import { HealthView } from "@/features/monitoring/HealthView";
import { ResponseChart, TrafficChart } from "@/features/monitoring/HistoryCharts";
import { describeEvent, ranges, statuses, targetKinds } from "@/features/monitoring/labels";
import { keyOf, TargetTable } from "@/features/monitoring/TargetTable";
import { useMonitorControl, useMonitorEvents, useMonitorState } from "@/features/monitoring/useMonitoring";
import { selectedInterface, useNetwork } from "@/features/network/useNetwork";
import { useSettings } from "@/features/settings/useSettings";
import type { HistoryRange, MonitorState, TargetKind } from "@/types/models";
import { formatDuration, formatTime } from "@/utils/format";

export function MonitoringPage() {
  const { data: state, error } = useMonitorState();
  const { data: snapshot } = useNetwork();
  const { data: networks } = useAllNetworks();
  const [range, setRange] = useState<HistoryRange>("hour");
  const [open, setOpen] = useState<{ kind: TargetKind; deviceId: number | null }>();
  const known = snapshot && networks && findCurrentNetwork(networks, selectedInterface(snapshot));
  const networkId = state?.networkId ?? known?.id;
  const { data: devices } = useDevices(networkId);
  if (error) return <ErrorNotice error={error} />;
  if (!state) return <p className="text-muted-foreground">Loading monitoring…</p>;

  const names = new Map(devices?.map((device) => [device.id, deviceName(device) ?? device.ips[0] ?? "Unknown device"]));
  const hasInternet = state.targets.length === 0 || state.targets.some((target) => target.kind === "internet");
  const shown = open ?? { kind: hasInternet ? ("internet" as const) : ("gateway" as const), deviceId: null };
  const shownName = (shown.deviceId !== null && names.get(shown.deviceId)) || targetKinds[shown.kind];
  return (
    <div className="space-y-4">
      <Controls state={state} />
      {state.health && (
        <Card aria-label="Network health">
          <CardTitle className="mb-4">Network health</CardTitle>
          <HealthView health={state.health} />
        </Card>
      )}
      {state.targets.length > 0 && (
        <Card>
          <CardTitle className="mb-3">What is checked</CardTitle>
          <TargetTable targets={state.targets} names={names} openKey={keyOf(shown)} onOpen={setOpen} />
          <p className="text-muted-foreground mt-3">The numbers are from the last 60 checks. Choose a row to see its chart.</p>
        </Card>
      )}
      <Card className="space-y-6">
        <div role="group" aria-label="Period" className="flex flex-wrap gap-1">
          {ranges.map(({ value, label }) => (
            <Button key={value} variant={range === value ? "default" : "outline"} aria-pressed={range === value} onClick={() => setRange(value)}>
              {label}
            </Button>
          ))}
        </div>
        <section>
          <h3 className="mb-4 font-semibold">Response time: {shownName}</h3>
          <ResponseChart networkId={networkId} range={range} kind={shown.kind} deviceId={shown.deviceId} title={`Response time: ${shownName}`} />
        </section>
        <section>
          <h3 className="mb-1 font-semibold">Traffic of this computer</h3>
          <p className="text-muted-foreground mb-4">Only what goes through this computer, not the whole network.</p>
          <TrafficChart networkId={networkId} range={range} />
        </section>
      </Card>
      <Card>
        <CardTitle>Devices to watch</CardTitle>
        <p className="text-muted-foreground mt-1 mb-4">The gateway, the Internet and DNS are always checked. Phones often sleep and then look offline.</p>
        <DeviceChoice networkId={networkId} />
      </Card>
      <Events networkId={networkId} names={names} />
    </div>
  );
}

function Controls({ state }: { state: MonitorState }) {
  const control = useMonitorControl();
  const { data: settings } = useSettings();
  const interval = settings && formatDuration(settings.monitoring.intervalSeconds * 1000);
  return (
    <Card>
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <p role="status" className="font-semibold">
            {statuses[state.status]}
          </p>
          <p className="text-muted-foreground mt-0.5">
            {state.status === "stopped"
              ? "Checks the connection again and again while NetScope is open, and keeps a history."
              : `Since ${formatTime(state.startedAt!)}${interval ? `, one check every ${interval}` : ""}.`}{" "}
            <Link to="/settings" className="text-primary underline underline-offset-4">
              Change settings
            </Link>
          </p>
        </div>
        <div className="flex gap-2">
          {state.status !== "running" && (
            <Button disabled={control.isPending} onClick={() => control.mutate("start")}>
              <Play aria-hidden /> {state.status === "paused" ? "Resume" : "Start"}
            </Button>
          )}
          {state.status === "running" && (
            <Button variant="outline" disabled={control.isPending} onClick={() => control.mutate("pause")}>
              <Pause aria-hidden /> Pause
            </Button>
          )}
          {state.status !== "stopped" && (
            <Button variant="outline" disabled={control.isPending} onClick={() => control.mutate("stop")}>
              <Square aria-hidden /> Stop
            </Button>
          )}
        </div>
      </div>
      {state.warning && (
        <p role="alert" className="bg-muted mt-4 rounded-md p-3 break-words">
          {state.warning}
        </p>
      )}
    </Card>
  );
}

function Events({ networkId, names }: { networkId: number | undefined; names: Map<number, string> }) {
  const { data: events, error } = useMonitorEvents(networkId);
  return (
    <Card>
      <CardTitle className="mb-3">Outages and recoveries</CardTitle>
      {error && <ErrorNotice error={error} />}
      {!error && !events?.length && <p className="text-muted-foreground">None so far.</p>}
      <ul className="max-h-72 space-y-2 overflow-y-auto">
        {events?.map((event, index) => (
          <li key={index} className="flex gap-3">
            <span className="text-muted-foreground shrink-0 tabular-nums">{formatTime(event.occurredAt)}</span>
            <span className="flex min-w-0 items-baseline gap-2 break-words">
              <span className={`size-2 shrink-0 rounded-full ${event.isRecovery ? "bg-success" : "bg-destructive"}`} aria-hidden />
              {describeEvent(event, event.deviceId === null ? undefined : names.get(event.deviceId))}
            </span>
          </li>
        ))}
      </ul>
    </Card>
  );
}
