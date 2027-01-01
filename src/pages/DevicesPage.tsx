import { useState } from "react";
import { Link } from "react-router";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Card } from "@/components/ui/card";
import { InputField, SelectField } from "@/components/ui/field";
import { categories, categoryList } from "@/features/devices/categories";
import { DeviceDrawer } from "@/features/devices/DeviceDrawer";
import { DeviceTable } from "@/features/devices/DeviceTable";
import { findCurrentNetwork, useDevices, useNetworks } from "@/features/devices/useDevices";
import { selectedInterface, useNetwork } from "@/features/network/useNetwork";
import type { Device } from "@/types/models";

const matches = (device: Device, search: string) =>
  [device.customName, device.hostname, device.vendor, device.osName, ...device.ips, ...device.macs].some((value) =>
    value?.toLowerCase().includes(search),
  );

export function DevicesPage() {
  const { data: networks, error: networksError } = useNetworks();
  const { data: snapshot } = useNetwork();
  const [chosenNetwork, setChosenNetwork] = useState<number>();
  const current = networks && findCurrentNetwork(networks, snapshot && selectedInterface(snapshot));
  const networkId = chosenNetwork ?? current?.id ?? networks?.[0]?.id;
  const { data: devices, error } = useDevices(networkId);

  const [search, setSearch] = useState("");
  const [category, setCategory] = useState("");
  const [status, setStatus] = useState("");
  const [openId, setOpenId] = useState<number>();

  if (networksError ?? error) return <ErrorNotice error={networksError ?? error} />;
  if (!networks) return <p className="text-muted-foreground">Loading devices…</p>;
  if (networks.length === 0) {
    return (
      <Card>
        <p>No devices yet. </p>
        <Link to="/discovery" className="text-primary mt-1 inline-block underline underline-offset-4">
          Scan your network in Network Discovery
        </Link>
      </Card>
    );
  }

  const shown = (devices ?? []).filter(
    (device) =>
      (!category || device.category === category) &&
      (!status || device.status === status) &&
      matches(device, search.trim().toLowerCase()),
  );
  return (
    <div className="space-y-4">
      <div className="grid grid-cols-2 gap-4 xl:grid-cols-4">
        <SelectField label="Network" value={networkId} onChange={(event) => setChosenNetwork(Number(event.target.value))}>
          {networks.map((network) => (
            <option key={network.id} value={network.id}>
              {[network.label, network.cidr].filter(Boolean).join(" – ")}
              {network.id === current?.id ? " (current)" : ""}
            </option>
          ))}
        </SelectField>
        <InputField label="Search" type="search" placeholder="Name, address, vendor" value={search} onChange={(event) => setSearch(event.target.value)} />
        <SelectField label="Type" value={category} onChange={(event) => setCategory(event.target.value)}>
          <option value="">All types</option>
          {categoryList.map((value) => (
            <option key={value} value={value}>
              {categories[value].label}
            </option>
          ))}
        </SelectField>
        <SelectField label="Status" value={status} onChange={(event) => setStatus(event.target.value)}>
          <option value="">Any status</option>
          <option value="online">Online</option>
          <option value="offline">Offline</option>
        </SelectField>
      </div>
      <Card>
        <p className="text-muted-foreground mb-3">
          {shown.length} of {devices?.length ?? 0} devices. Status is from the last scan.
        </p>
        {shown.length > 0 ? (
          <DeviceTable label="Devices" devices={shown} onOpen={setOpenId} />
        ) : (
          <p>{devices ? "No device matches." : "Loading devices…"}</p>
        )}
      </Card>
      {openId !== undefined && <DeviceDrawer deviceId={openId} onClose={() => setOpenId(undefined)} />}
    </div>
  );
}
