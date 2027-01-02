import { Square, Trash2 } from "lucide-react";
import { useState } from "react";
import { useSearchParams } from "react-router";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { Card, CardTitle } from "@/components/ui/card";
import { SelectField } from "@/components/ui/field";
import { BusiestDevices } from "@/features/activity/BusiestDevices";
import { DnsSteps } from "@/features/activity/DnsSteps";
import { GatewayStatus } from "@/features/activity/GatewayStatus";
import { LiveTraffic } from "@/features/activity/LiveTraffic";
import { NothingTold } from "@/features/activity/NothingTold";
import { Services, VisitLog } from "@/features/activity/ActivityReport";
import { requestsText, sources, speedsOf } from "@/features/activity/labels";
import { StepChart } from "@/features/activity/StepChart";
import { RouterSetup } from "@/features/activity/RouterSetup";
import { SourceForm } from "@/features/activity/SourceForm";
import { useActivityReport, useActivityState, useDeleteActivity, useStopActivity, useSwitchToDns } from "@/features/activity/useActivity";
import { deviceName, findCurrentNetwork, useAllNetworks, useDevices } from "@/features/devices/useDevices";
import { ranges } from "@/features/monitoring/labels";
import { selectedInterface, useNetwork } from "@/features/network/useNetwork";
import { useSettings } from "@/features/settings/useSettings";
import type { ActivityState, HistoryRange } from "@/types/models";
import { formatSpeed, formatTime } from "@/utils/format";

export function ActivityPage() {
  const { data: state, error } = useActivityState();
  const { data: settings, error: settingsError } = useSettings();
  const { data: snapshot } = useNetwork();
  const { data: networks } = useAllNetworks();
  const switchToDns = useSwitchToDns();
  const active = snapshot && selectedInterface(snapshot);
  const networkId = state?.networkId ?? (networks && active && findCurrentNetwork(networks, active)?.id);
  const { data: devices } = useDevices(networkId);
  const nameOf = (client: string) => {
    const device = devices?.find(({ ips }) => ips.includes(client));
    return (device && deviceName(device)) ?? client;
  };
  // Two routers often have no name, so the maker helps to tell them apart.
  const routerName = (address: string) => {
    const name = nameOf(address);
    const vendor = devices?.find(({ ips }) => ips.includes(address))?.vendor;
    return name === address && vendor ? `${address} (${vendor})` : name;
  };
  if (error ?? settingsError) return <ErrorNotice error={(error ?? settingsError)!} />;
  if (!state || !settings) return <p className="text-muted-foreground">Loading activity…</p>;
  return (
    <div className="space-y-4">
      {state.isRunning ? (
        <Running state={state} nameOf={routerName} />
      ) : (
        <Card>
          <CardTitle>See the traffic of your whole network</CardTitle>
          <p className="text-muted-foreground mt-1 mb-4 max-w-2xl">
            Shows what goes through your routers: which devices use the connection, for which services such as YouTube or TikTok, and how
            much. It sees which service, but not which video, page or message.
          </p>
          {state.warning && (
            <p role="alert" className="bg-muted mb-4 max-w-2xl rounded-md p-3 break-words">
              {state.warning}
            </p>
          )}
          {switchToDns.error && (
            // The button was further down, so the message would be out of sight.
            <div ref={scrollTo} className="mb-4 scroll-mt-4">
              <ErrorNotice error={switchToDns.error} />
            </div>
          )}
          <SourceForm settings={settings.activity} />
        </Card>
      )}
      {isBlind(state) && (
        <NothingTold
          own={state.ownTraffic}
          address={state.ownAddress}
          isSwitching={switchToDns.isPending}
          onUseDns={() => switchToDns.mutate(settings.activity)}
        />
      )}
      {state.isRunning && hasAmounts(state) && !isBlind(state) && <LiveTraffic title={isSummary(state) ? "Average of the last minute" : "Right now"} live={state.live} nameOf={nameOf} />}
      <Report networkId={networkId} isRunning={state.isRunning} isBlind={isBlind(state)} gateways={active?.gateways ?? []} keepDays={settings.activity.keepDays} />
    </div>
  );
}

const scrollTo = (element: HTMLElement | null) => element?.scrollIntoView?.({ block: "center" });

/** No router tells anything, so there may be traffic that nobody sees. */
const isBlind = ({ isRunning, source, gateways }: ActivityState) => isRunning && source === "gateway" && !gateways.some(({ isInUse }) => isInUse);

/** The router sends summaries about once a minute, so there is no exact moment. */
const isSummary = ({ gateways }: ActivityState) => gateways.some(({ isInUse, hasFlows, hasCopies }) => isInUse && hasFlows && !hasCopies);

const hasAmounts = ({ source }: ActivityState) => source === "gateway" || source === "capture";

function Running({ state, nameOf }: { state: ActivityState; nameOf: (client: string) => string }) {
  const stop = useStopActivity();
  return (
    <Card>
      <div className="flex flex-wrap items-center justify-between gap-4">
        <div>
          <p role="status" className="font-semibold">
            Running
          </p>
          <p className="text-muted-foreground mt-0.5">
            {sources[state.source!]}, since {formatTime(state.startedAt!)}. {hasAmounts(state) ? `${state.requests} connections` : requestsText(state.requests)} so far.
          </p>
        </div>
        <Button variant="outline" disabled={stop.isPending} onClick={() => stop.mutate()}>
          <Square aria-hidden /> Stop
        </Button>
      </div>
      {state.warning && (
        <p role="alert" className="bg-muted mt-4 rounded-md p-3 break-words">
          {state.warning}
        </p>
      )}
      {state.source === "capture" && !state.seesOthers && (
        <p className="bg-muted mt-4 rounded-md p-3">
          Only the traffic of this computer is visible so far. To see the other devices, connect it to a mirror port of your switch, or use
          your routers as the source.
        </p>
      )}
      {state.gateways.length > 0 && (
        <>
          <GatewayStatus gateways={state.gateways} nameOf={nameOf} />
          {!state.gateways.some(({ hasCopies, hasFlows }) => hasCopies || hasFlows) && (
            <div className="mt-4 space-y-4">
              <p>
                <strong>The other devices are not visible yet.</strong> Their traffic goes straight to the router and does not pass this
                computer, and none of your routers tells about it so far. Anything listed per device below was recorded earlier.
              </p>
              <RouterSetup address={state.ownAddress ?? undefined} />
            </div>
          )}
        </>
      )}
      {state.dnsServer && (
        <div className="bg-muted mt-4 space-y-2 rounded-md p-3">
          <DnsSteps address={state.dnsServer} />
          {state.requests === 0 && (
            <p>Nothing arrives? A firewall on this computer has to allow port 53 (UDP and TCP). NetScope sets that up when it is installed.</p>
          )}
        </div>
      )}
    </Card>
  );
}

interface ReportProps {
  networkId: number | undefined;
  isRunning: boolean;
  isBlind: boolean;
  gateways: string[];
  keepDays: number;
}

function Report({ networkId, isRunning, isBlind, gateways, keepDays }: ReportProps) {
  const [parameters, setParameters] = useSearchParams();
  const client = parameters.get("device");
  const [range, setRange] = useState<HistoryRange>("hour");
  const [label, setLabel] = useState<string | null>(null);
  const [withBackground, setWithBackground] = useState(false);
  const { data: devices } = useDevices(networkId);
  const { data: report, error, dataUpdatedAt } = useActivityReport(networkId, range, { client, label, withBackground });
  const remove = useDeleteActivity();
  if (error) return <ErrorNotice error={error} />;
  if (!report) return null;

  const names = new Map(devices?.map((device) => [device.id, deviceName(device)]));
  const nameOf = (item: { client: string; deviceId: number | null }) => (item.deviceId !== null && names.get(item.deviceId)) || item.client;
  const chosen = report.devices.find((device) => device.client === client);
  const isOnlyRouter = report.devices.length === 1 && gateways.includes(report.devices[0]!.client);
  const title = `${label ?? "All services"}, ${client === null ? "all devices" : chosen ? nameOf(chosen) : client}`;
  const { hasTraffic } = report;
  const chartTitle = `${hasTraffic || isBlind ? "Traffic" : "Requests"}: ${title}`;
  const choose = (device: string) => {
    setLabel(null);
    setParameters(device ? { device } : {}, { replace: true });
  };
  return (
    <>
      <Card className="space-y-5">
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div className="w-72">
            <SelectField
              label="Device"
              value={client ?? ""}
              onChange={(event) => choose(event.target.value)}
            >
              <option value="">All devices</option>
              {client !== null && !chosen && <option value={client}>{client}</option>}
              {report.devices.map((device) => (
                <option key={device.client} value={device.client}>
                  {nameOf(device) === device.client ? device.client : `${nameOf(device)} (${device.client})`}
                </option>
              ))}
            </SelectField>
          </div>
          <div role="group" aria-label="Period" className="flex flex-wrap gap-1">
            {ranges
              .filter(({ value }) => value !== "year" && (value !== "month" || keepDays > 7))
              .map(({ value, label: text }) => (
                <Button key={value} variant={range === value ? "default" : "outline"} aria-pressed={range === value} onClick={() => setRange(value)}>
                  {text}
                </Button>
              ))}
          </div>
        </div>
        {!hasTraffic && !isBlind && (
          <label className="flex items-center gap-3">
            <input type="checkbox" className="accent-primary size-4" checked={withBackground} onChange={(event) => setWithBackground(event.target.checked)} />
            Also show what devices do on their own, such as updates, ads and statistics
          </label>
        )}
        <div>
          <h2 className="mb-4 font-semibold">{chartTitle}</h2>
          {report.visits.length > 0 ? (
            <StepChart
              from={report.from}
              stepMs={report.stepMs}
              title={chartTitle}
              {...(hasTraffic
                ? { steps: speedsOf(report, dataUpdatedAt), unit: "Average speed", format: formatSpeed, smallest: 10_000 }
                : { steps: report.steps, unit: "Requests", format: requestsText })}
            />
          ) : (
            <p className="text-muted-foreground">{isBlind ? "Unknown, because none of your routers tells about the traffic." : isRunning ? "Nothing in this period yet." : "Nothing was collected in this period."}</p>
          )}
        </div>
        {isOnlyRouter && !hasTraffic && (
          <p className="bg-muted rounded-md p-3">
            All requests come from your router, so the devices behind it cannot be told apart. Enter the DNS server on the devices themselves,
            or in the DHCP settings of the router instead of its Internet settings.
          </p>
        )}
      </Card>
      {hasTraffic && client === null && <BusiestDevices devices={report.devices} nameOf={nameOf} onChoose={choose} />}
      {report.services.length > 0 && <Services report={report} now={dataUpdatedAt} chosen={label} onChoose={setLabel} />}
      {report.visits.length > 0 && <VisitLog visits={report.visits} now={dataUpdatedAt} nameOf={nameOf} />}
      <div className="flex flex-wrap items-center justify-between gap-4">
        <p className="text-muted-foreground max-w-2xl">
          {!hasTraffic && !isBlind && "Devices remember addresses for a while, so someone watching a long video may cause only a few requests. "}
          Activity stays on this computer and is deleted after {keepDays === 1 ? "1 day" : `${keepDays} days`}.
        </p>
        <Button variant="outline" disabled={remove.isPending} onClick={() => remove.mutate()}>
          <Trash2 aria-hidden /> Delete all activity
        </Button>
      </div>
    </>
  );
}
