import type { GatewayState } from "@/types/models";
import { cn } from "@/utils/cn";
import { formatSpeed } from "@/utils/format";

function Line({ name, isThere, children }: { name: string; isThere: boolean; children: string }) {
  return (
    <div className="grid gap-x-4 sm:grid-cols-[17rem_1fr]">
      <dt className="text-muted-foreground">{name}</dt>
      <dd className="flex items-center gap-2">
        <span className={cn("size-2 shrink-0 rounded-full", isThere ? "bg-success" : "bg-border")} aria-hidden />
        {children}
      </dd>
    </div>
  );
}

/** What the router tells at the moment, and so how much can be seen. */
export function GatewayStatus({ gateway }: { gateway: GatewayState }) {
  const { rxBps, txBps, hasCopies, hasFlows, hasNames } = gateway;
  const hasTotal = rxBps !== null && txBps !== null;
  return (
    <dl className="mt-4 space-y-2" aria-label="What the router tells">
      <Line name="Internet connection" isThere={hasTotal}>
        {hasTotal ? `Download ${formatSpeed(rxBps)}, upload ${formatSpeed(txBps)}` : "Not Available. The router does not tell it through UPnP."}
      </Line>
      <Line name="NetFlow or IPFIX (devices)" isThere={hasFlows}>
        {hasFlows ? "Arriving" : "Nothing has arrived"}
      </Line>
      <Line name="DNS answers (services)" isThere={hasNames}>
        {hasNames ? "Arriving" : "Nothing has arrived"}
      </Line>
      <Line name="Packet copies (devices and services)" isThere={hasCopies}>
        {hasCopies ? "Arriving" : "Nothing has arrived"}
      </Line>
    </dl>
  );
}
