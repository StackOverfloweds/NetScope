import type { OwnTraffic } from "@/types/models";
import { Card, CardTitle } from "@/components/ui/card";
import { Button } from "@/components/ui/button";
import { formatBytes, formatSpeed } from "@/utils/format";
import { DnsSteps } from "./DnsSteps";

interface Props {
  own: OwnTraffic | null;
  address: string | null;
  isSwitching: boolean;
  onUseDns: () => void;
}

/** Takes the place of the speeds while no router tells anything. Unknown is not the same as zero. */
export function NothingTold({ own, address, isSwitching, onUseDns }: Props) {
  return (
    <>
      <Card>
        <CardTitle>Right now</CardTitle>
        <dl className="mt-3 grid gap-x-6 gap-y-2 sm:grid-cols-[max-content_1fr]">
          <dt className="text-muted-foreground">Whole network</dt>
          <dd>Unknown. There may be traffic, but none of your routers tells about it.</dd>
          <dt className="text-muted-foreground">This computer only</dt>
          <dd className="tabular-nums">
            {own ? (
              <>
                Download <strong>{formatSpeed(own.rxBps)}</strong>, upload <strong>{formatSpeed(own.txBps)}</strong>. Since the start:{" "}
                {formatBytes(own.rxBytes)} received, {formatBytes(own.txBytes)} sent.
              </>
            ) : (
              "Not Available"
            )}
          </dd>
        </dl>
      </Card>
      <Card className="space-y-3">
        <CardTitle>See the services of all devices without help from your routers</CardTitle>
        <p className="max-w-3xl">
          NetScope can be the DNS server of your network. Then you see which services each device uses, such as YouTube or TikTok, but{" "}
          <strong>not how much data</strong>. You change one setting in your nearest router, and nothing on the devices.
        </p>
        <DnsSteps address={address} />
        <Button disabled={isSwitching} onClick={onUseDns}>
          {isSwitching ? "Switching…" : "Switch to NetScope as DNS server"}
        </Button>
      </Card>
    </>
  );
}
