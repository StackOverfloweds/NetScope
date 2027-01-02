import { useState, type FormEvent, type ReactNode } from "react";
import { Link } from "react-router";
import { DescriptionList } from "@/components/DescriptionList";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { Drawer } from "@/components/ui/drawer";
import { InputField, SelectField } from "@/components/ui/field";
import { Table, Td, Th } from "@/components/ui/table";
import type { Device, DeviceCategory, DeviceEventKind, SeenBy } from "@/types/models";
import { formatRtt, formatTime } from "@/utils/format";
import { categories, categoryList } from "./categories";
import { ResponseChart } from "@/features/monitoring/HistoryCharts";
import { useMonitoredDevices, useSetMonitored } from "@/features/monitoring/useMonitoring";
import { CategoryLabel } from "./CategoryLabel";
import { StatusLabel } from "./StatusLabel";
import { deviceName, useCorrectDevice, useDevice } from "./useDevices";

const nameSources = { this_computer: "this computer", dns: "DNS", mdns: "mDNS", netbios: "NetBIOS" };
const seenBy: Record<SeenBy, string> = {
  this_computer: "This computer", arp: "ARP", icmp: "Ping", mdns: "mDNS", ssdp: "SSDP", tcp: "TCP",
};
const events: Record<DeviceEventKind, string> = {
  discovered: "First seen", online: "Came online", offline: "Went offline", ip_changed: "Address changed",
};

function Section({ title, children }: { title: string; children: ReactNode }) {
  return (
    <section aria-label={title}>
      <h3 className="mb-3 font-semibold">{title}</h3>
      {children}
    </section>
  );
}

function DeviceMonitoring({ device, networkId }: { device: Device; networkId: number }) {
  const { data: monitored } = useMonitoredDevices(networkId);
  const change = useSetMonitored();
  if (device.isThisComputer) return <Missing>This computer is always part of monitoring.</Missing>;
  const isMonitored = monitored?.includes(device.id) ?? false;
  return (
    <div className="space-y-4">
      <label className="flex items-center gap-3">
        <input
          type="checkbox"
          className="accent-primary size-4"
          checked={isMonitored}
          disabled={!monitored || change.isPending}
          onChange={(event) => change.mutate({ deviceId: device.id, isMonitored: event.target.checked })}
        />
        Watch this device while monitoring runs
      </label>
      {device.ips[0] && (
        <Link to={`/activity?device=${device.ips[0]}`} className="text-primary block underline underline-offset-4">
          See which services it uses
        </Link>
      )}
      {isMonitored && <ResponseChart networkId={networkId} range="day" kind="device" deviceId={device.id} title="Response time in the last 24 hours" />}
    </div>
  );
}

const Missing = ({ children }: { children: ReactNode }) => <p className="text-muted-foreground">{children}</p>;

export function DeviceDrawer({ deviceId, onClose }: { deviceId: number; onClose: () => void }) {
  const { data, error } = useDevice(deviceId);
  if (!data) {
    return (
      <Drawer title="Device" onClose={onClose}>
        {error ? <ErrorNotice error={error} /> : <Missing>Loading…</Missing>}
      </Drawer>
    );
  }
  const { device, services, sightings } = data;
  return (
    <Drawer title={deviceName(device) ?? device.ips[0] ?? "Unknown device"} description={deviceName(device) ? device.ips.join(", ") : undefined} onClose={onClose}>
      <Section title="General">
        <DescriptionList
          rows={[
            ["Type", <CategoryLabel key="type" category={device.category} />],
            ["Status", <StatusLabel key="status" status={device.status} />],
            ["Host name", device.hostname && `${device.hostname}${device.hostnameSource ? ` (${nameSources[device.hostnameSource]})` : ""}`],
            ["IP address", device.ips],
            ["MAC address", device.macs.map((mac) => (device.hasRandomizedMac ? `${mac} (randomized)` : mac))],
            ["Vendor", device.vendor],
            ["Operating system", device.osName],
            ["Response time", formatRtt(device.lastRttUs)],
            ["First seen", formatTime(device.firstSeenAt)],
            ["Last seen", formatTime(device.lastSeenAt)],
          ]}
        />
        {device.ips[0] && !device.isThisComputer && (
          <Link to={`/diagnostics?target=${device.ips[0]}`} className="text-primary mt-3 inline-block underline underline-offset-4">
            Ping this device
          </Link>
        )}
      </Section>
      <Section title="Why this type">
        {device.categoryIsManual && <p className="mb-2">You set the type. Detected: {categories[device.detectedCategory].label}.</p>}
        {device.categoryEvidence.length === 0 ? (
          <Missing>No hints about the type were found.</Missing>
        ) : (
          <>
            {device.detectedCategory === "unknown" && <Missing>These hints are not enough to be sure:</Missing>}
            <ul className="mt-1 list-disc space-y-1 pl-5">
              {device.categoryEvidence.map((item) => (
                <li key={item.text} className="break-words">
                  {item.text} <span className="text-muted-foreground">→ {categories[item.category].label}</span>
                </li>
              ))}
            </ul>
          </>
        )}
        {device.osEvidence && <p className="text-muted-foreground mt-2 break-words">Operating system from {device.osEvidence}</p>}
      </Section>
      <Section title="Open ports">
        {device.openPorts.length === 0 ? (
          <Missing>None known. Ports are only checked by the Detailed profile or a custom one.</Missing>
        ) : (
          <ul className="space-y-1">
            {device.openPorts.map((port) => (
              <li key={port.port} className="break-words tabular-nums">
                {port.port}/tcp {port.service}
                {port.serviceSource === "port_number" && <span className="text-muted-foreground"> (usual for this port)</span>}
              </li>
            ))}
          </ul>
        )}
      </Section>
      <Section title="Announced services">
        {services.length === 0 ? (
          <Missing>None</Missing>
        ) : (
          <ul className="space-y-1">
            {services.map((service) => (
              <li key={`${service.kind} ${service.name}`} className="break-words">
                {service.kind} <span className="text-muted-foreground">{service.name}</span>
              </li>
            ))}
          </ul>
        )}
      </Section>
      <CorrectionForm key={`${device.customName} ${device.category}`} device={device} />
      <Section title="Response history">
        {sightings.length === 0 ? (
          <Missing>None</Missing>
        ) : (
          <Table aria-label="Response history">
            <thead>
              <tr>
                <Th>Time</Th>
                <Th>Seen by</Th>
                <Th className="text-right">Response</Th>
              </tr>
            </thead>
            <tbody>
              {sightings.slice(0, 20).map((sighting) => (
                <tr key={`${sighting.scanId} ${sighting.ip}`}>
                  <Td>{formatTime(sighting.observedAt)}</Td>
                  <Td>{sighting.seenBy.map((method) => seenBy[method]).join(", ")}</Td>
                  <Td className="text-right">{formatRtt(sighting.rttUs) ?? "–"}</Td>
                </tr>
              ))}
            </tbody>
          </Table>
        )}
      </Section>
      <Section title="Events">
        <ul className="space-y-1">
          {data.events.map((event, index) => (
            <li key={index}>
              {formatTime(event.occurredAt)}: {events[event.kind]} {event.detail}
            </li>
          ))}
        </ul>
      </Section>
      <Section title="Connections">
        <Link to={`/topology?device=${device.id}`} className="text-primary underline underline-offset-4">
          Show on the map
        </Link>
      </Section>
      <Section title="Monitoring">
        <DeviceMonitoring device={device} networkId={data.networkId} />
      </Section>
    </Drawer>
  );
}

function CorrectionForm({ device }: { device: Device }) {
  const correct = useCorrectDevice();
  const [name, setName] = useState(device.customName ?? "");
  const [category, setCategory] = useState<DeviceCategory | "">(device.categoryIsManual ? device.category : "");
  const submit = (event: FormEvent) => {
    event.preventDefault();
    correct.mutate({ id: device.id, customName: name.trim() || null, category: category || null });
  };
  return (
    <Section title="Your corrections">
      <form onSubmit={submit} className="space-y-3">
        <InputField label="Name" placeholder={device.hostname ?? "For example: front desk printer"} maxLength={100} value={name} onChange={(event) => setName(event.target.value)} />
        <SelectField label="Type" value={category} onChange={(event) => setCategory(event.target.value as DeviceCategory | "")}>
          <option value="">Detected: {categories[device.detectedCategory].label}</option>
          {categoryList.map((value) => (
            <option key={value} value={value}>
              {categories[value].label}
            </option>
          ))}
        </SelectField>
        <Button type="submit" variant="outline" disabled={correct.isPending}>
          Save
        </Button>
      </form>
    </Section>
  );
}
