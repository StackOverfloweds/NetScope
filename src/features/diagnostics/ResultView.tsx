import { Table, Td, Th } from "@/components/ui/table";
import type { DiagnosticResult, DnsResult, LanResult, PingResult, SpeedPhase, SpeedResult, TraceResult } from "@/types/models";
import { formatBytes, formatRtt, formatSpeed } from "@/utils/format";
import { CheckView } from "./CheckView";
import { Figures, lossOf } from "./Figures";
import { PingChart } from "./PingChart";

export function ResultView({ result, isRunning }: { result: DiagnosticResult; isRunning: boolean }) {
  switch (result.kind) {
    case "check":
      return <CheckView result={result} />;
    case "ping":
      return <PingView result={result} />;
    case "traceroute":
      return <TraceView result={result} isRunning={isRunning} />;
    case "dns":
      return <DnsView result={result} />;
    case "internet_speed":
      return <SpeedView result={result} isRunning={isRunning} />;
    case "lan_speed":
      return <LanView result={result} isRunning={isRunning} />;
  }
}

function PingView({ result }: { result: PingResult }) {
  const { summary } = result;
  return (
    <div className="space-y-5">
      <Figures
        items={[
          ["Average", formatRtt(summary.avgUs)],
          ["Fastest", formatRtt(summary.minUs)],
          ["Slowest", formatRtt(summary.maxUs)],
          ["Jitter", formatRtt(summary.jitterUs)],
          ["Packet loss", lossOf(summary)],
          ["Answers", `${summary.received} of ${summary.sent}`],
        ]}
      />
      <PingChart result={result} />
      {summary.received === 0 && <p>No answer does not always mean offline: some devices and websites ignore pings.</p>}
    </div>
  );
}

const times = (values: (number | null)[]) => values.map((time) => formatRtt(time) ?? "No answer").join(", ");

function TraceView({ result, isRunning }: { result: TraceResult; isRunning: boolean }) {
  return (
    <div className="space-y-4">
      <Table aria-label="Routers on the way">
        <thead>
          <tr>
            <Th className="text-right">Hop</Th>
            <Th>Address</Th>
            <Th>Name</Th>
            <Th>Response times</Th>
          </tr>
        </thead>
        <tbody>
          {result.hops.map(({ number, routers, timesUs }) => (
            <tr key={number} className={routers.length === 0 ? "text-muted-foreground" : undefined}>
              <Td className="text-right">{number}</Td>
              <Td className="select-text">{routers.length === 0 ? "No answer" : routers.map(({ ip }) => <div key={ip}>{ip}</div>)}</Td>
              <Td className="select-text">{routers.map(({ ip, hostname }) => <div key={ip}>{hostname ?? "–"}</div>)}</Td>
              <Td>{routers.length === 0 ? "–" : times(timesUs)}</Td>
            </tr>
          ))}
        </tbody>
      </Table>
      {!isRunning && (
        <p>
          {result.reached ? `${result.address} was reached.` : `${result.address} was not reached.`}{" "}
          <span className="text-muted-foreground">A router without an answer can still work: many are set up not to answer.</span>
        </p>
      )}
    </div>
  );
}

function DnsView({ result }: { result: DnsResult }) {
  return (
    <Table aria-label="DNS servers">
      <thead>
        <tr>
          <Th>Server</Th>
          <Th>Response times</Th>
          <Th>Answer</Th>
        </tr>
      </thead>
      <tbody>
        {result.servers.map(({ server, isComparison, timesUs, addresses, problem }) => (
          <tr key={`${server}${isComparison}`}>
            <Td className="align-top">
              {server}
              <div className="text-muted-foreground">{isComparison ? "Public, to compare" : "Used by this network"}</div>
            </Td>
            <Td className="align-top">{times(timesUs)}</Td>
            <Td className="align-top whitespace-normal select-text">{problem ?? addresses.join(", ")}</Td>
          </tr>
        ))}
      </tbody>
    </Table>
  );
}

const phases: Record<SpeedPhase, string> = {
  connecting: "Connecting to the server…",
  downloading: "Measuring download…",
  uploading: "Measuring upload…",
  finished: "Saving…",
};

function SpeedView({ result, isRunning }: { result: SpeedResult; isRunning: boolean }) {
  const source = [result.provider, result.server, result.location].filter(Boolean).join(", ");
  return (
    <div className="space-y-4">
      {isRunning && <p>{phases[result.phase]}</p>}
      <Figures
        isRunning={isRunning}
        items={[
          ["Download", result.downloadBps === null ? null : formatSpeed(result.downloadBps)],
          ["Upload", result.uploadBps === null ? null : formatSpeed(result.uploadBps)],
          ["Fastest response", formatRtt(result.minRttUs)],
          ["Data used", formatBytes(result.downloadedBytes + result.uploadedBytes)],
        ]}
      />
      <p className="break-words select-text">Source: {source}</p>
      <p className="text-muted-foreground">
        This is the speed between this computer and that server, at this moment. WiFi, other devices and the server limit it
        too, so it does not prove what your provider delivers.
      </p>
    </div>
  );
}

function LanView({ result, isRunning }: { result: LanResult; isRunning: boolean }) {
  const { upload, download, tool } = result;
  const repeated = [upload, download].map((direction) => direction?.retransmits ?? null);
  return (
    <div className="space-y-4">
      {isRunning && <p>{upload ? "Measuring from the other device…" : "Measuring to the other device…"}</p>}
      <Figures
        isRunning={isRunning}
        items={[
          ["To the other device", upload && formatSpeed(upload.bps)],
          ["From the other device", download && formatSpeed(download.bps)],
          ["Data used", formatBytes((upload?.bytes ?? 0) + (download?.bytes ?? 0))],
          ["Repeated packets", repeated.some((value) => value !== null) ? `${repeated.reduce<number>((sum, value) => sum + (value ?? 0), 0)}` : null],
        ]}
      />
      <p className="text-muted-foreground">Measured with {tool}. This says nothing about the Internet connection.</p>
    </div>
  );
}
