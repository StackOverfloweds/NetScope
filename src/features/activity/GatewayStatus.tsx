import type { GatewayState } from "@/types/models";
import { formatSpeed } from "@/utils/format";

function totalText({ rxBps, txBps, countsWrong }: GatewayState) {
  if (rxBps !== null && txBps !== null) return `Download ${formatSpeed(rxBps)}, upload ${formatSpeed(txBps)}`;
  return countsWrong ? "Not Available. The router answers, but its counter does not work." : "Not Available";
}

function devicesText({ hasCopies, hasFlows }: GatewayState) {
  if (hasCopies) return "Arriving (packet copies)";
  return hasFlows ? "Arriving (NetFlow or IPFIX)" : "Not told";
}

const servicesText = ({ hasCopies, hasFlows, hasNames }: GatewayState) => {
  if (hasCopies || hasNames) return "Arriving";
  return hasFlows ? "Only from server addresses" : "Not told";
};

interface Props {
  gateways: GatewayState[];
  nameOf: (client: string) => string;
}

/** What each router tells at the moment, and so how much can be seen. */
export function GatewayStatus({ gateways, nameOf }: Props) {
  return (
    <div className="mt-4 overflow-x-auto">
      <table className="w-full text-left" aria-label="Your routers">
        <thead className="text-muted-foreground border-b">
          <tr>
            {["Your routers", "Internet connection", "Traffic per device", "Services"].map((name) => (
              <th key={name} scope="col" className="py-2 pr-4 font-normal">
                {name}
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {gateways.map((gateway, index) => (
            <tr key={gateway.address} className="border-b align-top last:border-0">
              <th scope="row" className="py-2 pr-4 font-medium">
                {nameOf(gateway.address)}
                <span className="text-muted-foreground block font-normal">
                  {index === 0 ? "Nearest" : `${index + 1} steps away`}
                  {gateway.isInUse && ", shown below"}
                </span>
              </th>
              <td className="py-2 pr-4">{totalText(gateway)}</td>
              <td className="py-2 pr-4">{devicesText(gateway)}</td>
              <td className="py-2">{servicesText(gateway)}</td>
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}
