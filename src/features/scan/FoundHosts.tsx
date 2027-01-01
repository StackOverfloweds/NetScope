import { Link } from "react-router";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Truncated } from "@/components/Truncated";
import { Card, CardTitle } from "@/components/ui/card";
import { Table, Td, Th } from "@/components/ui/table";
import { CategoryLabel } from "@/features/devices/CategoryLabel";
import type { ScanStatus } from "@/types/models";
import { formatRtt } from "@/utils/format";
import { useScanState } from "./useScan";

const outcome: Partial<Record<ScanStatus, string>> = {
  cancelled: "The scan was stopped. Devices that were not reached yet are missing here.",
  failed: "The scan failed, so these devices were not saved.",
};

/** Live result of the scan that is running, or that ran last since the app started. */
export function FoundHosts() {
  const { data: state } = useScanState();
  if (!state) return null;
  const { scan, hosts, warnings } = state;
  return (
    <>
      {warnings.map((warning) => (
        <ErrorNotice key={warning.message} error={{ code: "network_probe_failed", ...warning }} />
      ))}
      <Card aria-label="Found devices">
        <div className="mb-3 flex items-baseline justify-between gap-4">
          <CardTitle>
            Found on {scan.target} ({hosts.length})
          </CardTitle>
          {scan.status === "completed" && (
            <Link to="/devices" className="text-primary underline underline-offset-4">
              Open Devices
            </Link>
          )}
        </div>
        {outcome[scan.status] && <p className="text-muted-foreground mb-3">{outcome[scan.status]}</p>}
        {hosts.length === 0 ? (
          <p className="text-muted-foreground">No devices found{scan.status === "running" ? " yet" : ""}.</p>
        ) : (
          <Table aria-label="Found devices">
            <thead>
              <tr>
                <Th>IP address</Th>
                <Th>Name</Th>
                <Th>Type</Th>
                <Th>Vendor</Th>
                <Th>MAC address</Th>
                <Th className="text-right">Response</Th>
              </tr>
            </thead>
            <tbody>
              {hosts.map((host) => (
                <tr key={host.ip}>
                  <Td>{host.ip}</Td>
                  <Td>
                    <Truncated text={host.hostname ?? "–"} />
                    {host.seenBy.includes("this_computer") && <span className="text-muted-foreground"> (this computer)</span>}
                  </Td>
                  <Td>
                    <CategoryLabel category={host.category} />
                  </Td>
                  <Td><Truncated text={host.vendor ?? "–"} /></Td>
                  <Td>{host.mac ?? "–"}</Td>
                  <Td className="text-right">{formatRtt(host.rttUs) ?? "–"}</Td>
                </tr>
              ))}
            </tbody>
          </Table>
        )}
      </Card>
    </>
  );
}
