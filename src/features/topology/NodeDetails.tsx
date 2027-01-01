import { useState, type FormEvent } from "react";
import { Link } from "react-router";
import { Button } from "@/components/ui/button";
import { SelectField } from "@/components/ui/field";
import type { ConnectionType, TopologyMap, TopologyNode } from "@/types/models";
import { Evidence, labelOf, RemoveLink } from "./LinkDetails";
import { certainty, connections } from "./links";
import { addressOf, isRouterOnPath } from "./pathRouter";
import { useAssignSnmpProfile, useSetLink, useSnmpProfiles } from "./useTopology";

interface Props {
  node: TopologyNode;
  map: TopologyMap;
  networkId: number;
  onOpenDevice: (id: number) => void;
  onFocus: () => void;
}

const explanations: Partial<Record<TopologyNode["kind"], string>> = {
  segment: "These devices share one local network. Which cable or access point connects each of them is not known.",
  unknown_device: "Other devices point to this one, but no scan has found it.",
  internet: "Everything beyond the last router that is known here.",
};

export function NodeDetails({ node, map, networkId, onOpenDevice, onFocus }: Props) {
  const edges = map.edges.filter((edge) => edge.source === node.id || edge.target === node.id);
  return (
    <div className="space-y-5">
      <div>
        <h2 className="text-base font-semibold break-words">{node.label}</h2>
        {addressOf(node) !== node.label && <p>{addressOf(node)}</p>}
        {isRouterOnPath(node) ? (
          <RouterOnPath ip={addressOf(node)!} isMain={node.label === "Main router"} />
        ) : (
          explanations[node.kind] && <p className="text-muted-foreground mt-1">{explanations[node.kind]}</p>
        )}
      </div>
      <div className="flex flex-wrap gap-2">
        {node.device && (
          <Button variant="outline" onClick={() => onOpenDevice(node.device!.id)}>
            Device details
          </Button>
        )}
        <Button variant="outline" onClick={onFocus}>
          Show only its connections
        </Button>
      </div>
      <section aria-label="Connections">
        <h3 className="mb-2 font-semibold">Connections ({edges.length})</h3>
        {edges.length === 0 && (
          <p className="text-muted-foreground">There is no evidence of how this device is connected.</p>
        )}
        <ul className="max-h-96 space-y-4 overflow-y-auto">
          {edges.map((edge) => (
            <li key={edge.id}>
              <p className="font-medium break-words">{labelOf(map, edge.source === node.id ? edge.target : edge.source)}</p>
              <p className="text-muted-foreground mb-1">
                {connections[edge.connection].label}, {certainty(edge).label}
              </p>
              <Evidence edge={edge} />
              <div className="mt-2">
                <RemoveLink edge={edge} map={map} networkId={networkId} />
              </div>
            </li>
          ))}
        </ul>
      </section>
      {node.device && <SnmpChoice deviceId={node.device.id} />}
      {node.device && <AddLink key={node.id} deviceId={node.device.id} map={map} networkId={networkId} />}
    </div>
  );
}

/** Carrier addresses (100.64.0.0/10) are left out: nothing behind them belongs to the user. */
const isPrivate = (ip: string) => /^(10\.|192\.168\.|172\.(1[6-9]|2\d|3[01])\.)/.test(ip);

function RouterOnPath({ ip, isMain }: { ip: string; isMain: boolean }) {
  const range = `${ip.split(".").slice(0, 3).join(".")}.0/24`;
  return (
    <div className="text-muted-foreground mt-1 space-y-2">
      <p>
        {isMain
          ? "This router connects your network to the provider. It was found by tracing the way to the Internet."
          : "This router passed on packets to the Internet. It is normally the main router, but may belong to your provider."}
      </p>
      {isPrivate(ip) && (
        <p>
          Is it yours?{" "}
          <Link to={`/discovery?range=${range}`} className="text-primary underline underline-offset-4">
            Look for devices in {range}
          </Link>
        </p>
      )}
    </div>
  );
}

function SnmpChoice({ deviceId }: { deviceId: number }) {
  const { data: profiles } = useSnmpProfiles();
  const assign = useAssignSnmpProfile();
  if (!profiles || profiles.length === 0) return null;
  return (
    <SelectField
      label="Read with SNMP"
      hint="Used the next time the map is updated."
      value={profiles.find((profile) => profile.deviceIds.includes(deviceId))?.id ?? ""}
      disabled={assign.isPending}
      onChange={(event) => assign.mutate({ deviceId, profileId: Number(event.target.value) || null })}
    >
      <option value="">No</option>
      {profiles.map((profile) => (
        <option key={profile.id} value={profile.id}>
          {profile.name} ({profile.version})
        </option>
      ))}
    </SelectField>
  );
}

function AddLink({ deviceId, map, networkId }: { deviceId: number; map: TopologyMap; networkId: number }) {
  const setLink = useSetLink(networkId);
  const [other, setOther] = useState("");
  const [connection, setConnection] = useState<ConnectionType>("ethernet");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    setLink.mutate({ a: deviceId, b: Number(other), connection }, { onSuccess: () => setOther("") });
  };
  return (
    <form onSubmit={submit} className="space-y-3" aria-label="Add a connection">
      <h3 className="font-semibold">Add a connection you know</h3>
      <SelectField label="To" value={other} onChange={(event) => setOther(event.target.value)}>
        <option value="">Choose a device</option>
        {map.nodes
          .filter((node) => node.device && node.device.id !== deviceId)
          .map((node) => (
            <option key={node.id} value={node.device!.id}>
              {node.label}
              {node.device!.ips[0] !== node.label && ` (${node.device!.ips[0] ?? "no address"})`}
            </option>
          ))}
      </SelectField>
      <SelectField label="By" value={connection} onChange={(event) => setConnection(event.target.value as ConnectionType)}>
        <option value="ethernet">Cable</option>
        <option value="wireless">WiFi</option>
      </SelectField>
      <Button type="submit" variant="outline" disabled={!other || setLink.isPending}>
        Add
      </Button>
    </form>
  );
}
