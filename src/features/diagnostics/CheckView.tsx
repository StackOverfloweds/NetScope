import { CircleCheck, CircleMinus, CircleX, type LucideIcon } from "lucide-react";
import type { CheckResult, CheckStepKind, StepOutcome, Verdict } from "@/types/models";
import { cn } from "@/utils/cn";
import { formatRtt } from "@/utils/format";
import { Figures, lossOf } from "./Figures";

const verdicts: Record<Verdict, { title: string; advice: string }> = {
  healthy: { title: "The connection works", advice: "This computer, the gateway, the Internet and DNS all answer." },
  gateway_ignores_ping: {
    title: "The connection works",
    advice: "The gateway does not answer pings, but it passes on traffic. Many routers are set up like this.",
  },
  this_computer: {
    title: "The problem is on this computer",
    advice: "Check the cable or WiFi. If it is connected, reconnect to get a new address.",
  },
  gateway: {
    title: "The problem is the gateway",
    advice: "Other devices answer, but the router does not. Restart the router, or ask whoever runs it.",
  },
  local_network: {
    title: "The problem is in the local network or the gateway",
    advice: "Nothing in the network answers. Check the cable, WiFi, switch and router, in this order.",
  },
  internet: {
    title: "The problem is the Internet connection",
    advice: "The gateway answers, but nothing behind it. Check the main router or modem, and then ask your provider.",
  },
  dns_server: {
    title: "The problem is the DNS server of this network",
    advice: "Another DNS server works. Restart the router, or set another DNS server on it or on this computer.",
  },
  dns_blocked: {
    title: "The problem is DNS",
    advice: "The Internet is reachable, but no DNS server answers. A firewall or the provider may block DNS.",
  },
};

const steps: Record<CheckStepKind, string> = {
  interface: "This computer",
  gateway: "Gateway",
  local_device: "Other devices",
  internet: "Internet",
  dns: "DNS of this network",
  other_dns: "Another DNS server",
};

const outcomes: Record<StepOutcome, { label: string; icon: LucideIcon; className: string }> = {
  passed: { label: "Works", icon: CircleCheck, className: "text-success" },
  failed: { label: "Does not work", icon: CircleX, className: "text-destructive" },
  skipped: { label: "Not tested", icon: CircleMinus, className: "text-muted-foreground" },
};

export function CheckView({ result }: { result: CheckResult }) {
  const verdict = result.verdict && verdicts[result.verdict];
  const quality = [
    { name: "Gateway", summary: result.gateway },
    { name: "Internet", summary: result.internet },
  ].filter(({ summary }) => summary !== null && summary.received > 0);
  return (
    <div className="space-y-5">
      {verdict && (
        <div role="status">
          <p className="text-lg font-semibold">{verdict.title}</p>
          <p className="text-muted-foreground mt-1">{verdict.advice}</p>
        </div>
      )}
      <ul className="space-y-3">
        {result.steps.map(({ kind, outcome, detail }) => {
          const { label, icon: Icon, className } = outcomes[outcome];
          return (
            <li key={kind} className="flex items-start gap-3">
              <Icon className={cn("mt-0.5 size-4 shrink-0", className)} aria-hidden />
              <div className="min-w-0 break-words">
                <p>
                  <span className="font-medium">{steps[kind]}:</span> {label}
                </p>
                <p className="text-muted-foreground">{detail}</p>
              </div>
            </li>
          );
        })}
      </ul>
      {quality.map(({ name, summary }) => (
        <section key={name} aria-label={`Quality to the ${name}`}>
          <h3 className="mb-2 font-semibold">{name === "Internet" ? "To the Internet" : "To the gateway"}</h3>
          <Figures
            items={[
              ["Average", formatRtt(summary!.avgUs)],
              ["Jitter", formatRtt(summary!.jitterUs)],
              ["Packet loss", lossOf(summary!)],
            ]}
          />
        </section>
      ))}
    </div>
  );
}
