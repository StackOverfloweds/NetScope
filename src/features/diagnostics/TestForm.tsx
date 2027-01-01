import { useState, type FormEvent } from "react";
import { useSearchParams } from "react-router";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { InputField, SelectField } from "@/components/ui/field";
import { selectedInterface, useNetwork } from "@/features/network/useNetwork";
import type { DiagnosticRequest } from "@/types/models";
import type { TestKind } from "./tests";
import { useLanTool, useStartDiagnostic } from "./useDiagnostics";

interface Props {
  kind: TestKind;
  isBusy: boolean;
  onStart: () => void;
}

export function TestForm({ kind, isBusy, onStart }: Props) {
  const start = useStartDiagnostic();
  const [params] = useSearchParams();
  const { data: snapshot } = useNetwork();
  const gateway = snapshot && selectedInterface(snapshot)?.gateways[0];
  const { data: lanTool } = useLanTool();
  // Until the user types something, the gateway is the most useful target.
  const [typed, setTyped] = useState(params.get("target"));
  const target = typed ?? (kind === "ping" ? (gateway ?? "") : "");
  const [name, setName] = useState("example.com");
  const [count, setCount] = useState(20);
  const [intervalMs, setIntervalMs] = useState(1000);
  const [usesMLab, setUsesMLab] = useState(true);
  const [acceptsPublication, setAcceptsPublication] = useState(false);
  const [url, setUrl] = useState("");
  const [port, setPort] = useState("5201");
  const [seconds, setSeconds] = useState(10);

  const requests: Record<TestKind, () => DiagnosticRequest> = {
    check: () => ({ kind: "check" }),
    ping: () => ({ kind: "ping", target, count, intervalMs }),
    traceroute: () => ({ kind: "traceroute", target }),
    dns: () => ({ kind: "dns", name }),
    internet_speed: () => ({
      kind: "internet_speed",
      source: usesMLab ? { type: "m_lab", acceptsPublication } : { type: "own", url },
    }),
    lan_speed: () => ({ kind: "lan_speed", target, port: Number(port), seconds }),
  };
  const ready: Record<TestKind, boolean> = {
    check: true,
    ping: target.trim() !== "",
    traceroute: target.trim() !== "",
    dns: name.trim() !== "",
    internet_speed: usesMLab ? acceptsPublication : url.trim() !== "",
    lan_speed: target.trim() !== "" && /^\d{1,5}$/.test(port) && Number(port) <= 65535 && lanTool != null,
  };
  const submit = (event: FormEvent) => {
    event.preventDefault();
    if (!ready[kind]) return;
    start.mutate(requests[kind](), { onSuccess: onStart });
    // Every test is published, so every test needs its own agreement.
    setAcceptsPublication(false);
  };
  const targetField = (label: string, hint: string) => (
    <InputField label={label} hint={hint} value={target} maxLength={253} onChange={(event) => setTyped(event.target.value)} />
  );

  return (
    <form onSubmit={submit} className="space-y-4" aria-label="Test settings">
      {kind === "ping" && (
        <div className="grid gap-4 lg:grid-cols-[2fr_1fr_1fr]">
          {targetField("Target", "An IPv4 address or a name, such as example.com.")}
          <SelectField label="Pings" value={count} onChange={(event) => setCount(Number(event.target.value))}>
            {[5, 20, 100, 500].map((value) => (
              <option key={value}>{value}</option>
            ))}
          </SelectField>
          <SelectField label="One every" value={intervalMs} onChange={(event) => setIntervalMs(Number(event.target.value))}>
            <option value={200}>0.2 seconds</option>
            <option value={1000}>1 second</option>
            <option value={5000}>5 seconds</option>
          </SelectField>
        </div>
      )}
      {kind === "traceroute" && <div className="max-w-md">{targetField("Target", "An IPv4 address or a name, such as example.com.")}</div>}
      {kind === "dns" && (
        <div className="max-w-md">
          <InputField label="Name to look up" value={name} maxLength={253} onChange={(event) => setName(event.target.value)} />
        </div>
      )}
      {kind === "internet_speed" && (
        <>
          <div className="max-w-md">
            <SelectField label="Server" value={usesMLab ? "mlab" : "own"} onChange={(event) => setUsesMLab(event.target.value === "mlab")}>
              <option value="mlab">Measurement Lab, nearest server</option>
              <option value="own">Your own server</option>
            </SelectField>
          </div>
          {usesMLab ? (
            <label className="bg-muted flex items-start gap-3 rounded-md p-3">
              <input
                type="checkbox"
                className="accent-primary mt-0.5 size-4 shrink-0"
                checked={acceptsPublication}
                onChange={(event) => setAcceptsPublication(event.target.checked)}
              />
              <span>
                I agree that Measurement Lab publishes the result together with my public IP address and the time. Privacy
                policy: <span className="select-text">https://www.measurementlab.net/privacy/</span>
              </span>
            </label>
          ) : (
            <InputField
              label="Address"
              placeholder="https://files.example/100MB.bin"
              hint="A large file (https:// or http://) measures download only. An ndt7 server (wss:// or ws://) also measures upload."
              value={url}
              maxLength={2000}
              onChange={(event) => setUrl(event.target.value)}
            />
          )}
        </>
      )}
      {kind === "lan_speed" && (
        <>
          {lanTool === null && (
            <p role="status" className="bg-muted rounded-md p-3">
              <span className="font-medium">Unsupported:</span> iperf3 is not installed on this computer. Install it here and on the
              other device, then open this page again.
            </p>
          )}
          <div className="grid gap-4 lg:grid-cols-[2fr_1fr_1fr]">
            {targetField("Other device", "Run “iperf3 -s” there first.")}
            <InputField label="Port" inputMode="numeric" value={port} onChange={(event) => setPort(event.target.value)} />
            <SelectField label="Duration" value={seconds} onChange={(event) => setSeconds(Number(event.target.value))}>
              {[5, 10, 30].map((value) => (
                <option key={value} value={value}>
                  {value} s each way
                </option>
              ))}
            </SelectField>
          </div>
        </>
      )}
      {start.error && <ErrorNotice error={start.error} />}
      <div className="flex items-center gap-3">
        <Button type="submit" disabled={!ready[kind] || isBusy || start.isPending}>
          Start
        </Button>
        {isBusy && <p className="text-muted-foreground">Another test is running.</p>}
      </div>
    </form>
  );
}
