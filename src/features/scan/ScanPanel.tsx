import { useState, type FormEvent } from "react";
import { useSearchParams } from "react-router";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { Card, CardTitle } from "@/components/ui/card";
import { InputField, SelectField } from "@/components/ui/field";
import type { NetworkInterface, ScanProfile } from "@/types/models";
import { toAppError } from "@/utils/errors";
import { CustomProfileForm } from "./CustomProfileForm";
import { toConfig, toDraft } from "./draft";
import { ScanProgress } from "./ScanProgress";
import { useScanProfiles, useScanState, useStartScan } from "./useScan";

const CUSTOM = "Custom";

const descriptions: Record<string, string> = {
  Gentle: "Slow ARP and ping only. For networks with sensitive equipment.",
  Standard: "Finds devices, names and vendors. No port scan.",
  Detailed: "Also checks about 30 common TCP ports on each device.",
  [CUSTOM]: "Your own settings, remembered for next time.",
};

export function ScanPanel({ active }: { active: NetworkInterface | undefined }) {
  const { data: profiles, error } = useScanProfiles();
  if (error) return <ErrorNotice error={error} />;
  if (!profiles) return null;
  return <ScanForm active={active} profiles={profiles} />;
}

function ScanForm({ active, profiles }: { active: NetworkInterface | undefined; profiles: ScanProfile[] }) {
  const { data: state } = useScanState();
  const start = useStartScan();
  const [profile, setProfile] = useState("Standard");
  const [params] = useSearchParams();
  // The map links here with the network of another router.
  const [target, setTarget] = useState(params.get("range") ?? "");
  const [draft, setDraft] = useState(() =>
    toDraft((profiles.find((item) => item.name === CUSTOM) ?? profiles.find((item) => item.name === "Detailed")!).config),
  );

  const custom = profile === CUSTOM ? toConfig(draft) : null;
  const portsInvalid = profile === CUSTOM && custom === null;
  const scansPorts =
    profile === CUSTOM ? draft.methods.includes("tcp_ports") : profiles.find((p) => p.name === profile)?.config.methods.includes("tcp_ports");
  const needsConfirmation = start.error !== null && toAppError(start.error).code === "scan_needs_confirmation";
  const running = state?.scan.status === "running";

  const submit = (largeRangeConfirmed: boolean) =>
    start.mutate({ target: target.trim() || null, profile, custom, largeRangeConfirmed });
  const onSubmit = (event: FormEvent) => {
    event.preventDefault();
    if (!portsInvalid) submit(false);
  };

  return (
    <Card aria-label="Scan">
      <CardTitle className="mb-4">Scan for devices</CardTitle>
      {running ? (
        <ScanProgress state={state} />
      ) : (
        <form onSubmit={onSubmit} className="space-y-4">
          <div className="grid gap-4 lg:grid-cols-2">
            <InputField
              label="Range"
              placeholder={active?.ipv4[0]?.network ?? "192.168.1.0/24"}
              hint={active ? `Leave empty to scan the network of ${active.name}.` : "Choose an interface below first."}
              value={target}
              onChange={(event) => {
                setTarget(event.target.value);
                start.reset();
              }}
            />
            <SelectField
              label="Profile"
              hint={descriptions[profile]}
              value={profile}
              onChange={(event) => {
                setProfile(event.target.value);
                start.reset();
              }}
            >
              {["Gentle", "Standard", "Detailed", CUSTOM].map((name) => (
                <option key={name}>{name}</option>
              ))}
            </SelectField>
          </div>
          {profile === CUSTOM && <CustomProfileForm draft={draft} portsInvalid={portsInvalid} onChange={setDraft} />}
          {scansPorts && (
            <p className="bg-muted rounded-md p-3">
              Port scans can disturb medical and industrial devices. Get permission from whoever runs the network, or use
              Gentle there.
            </p>
          )}
          {start.error && <ErrorNotice error={start.error} />}
          <div className="flex gap-2">
            <Button type="submit" disabled={!active || start.isPending}>
              {start.isPending ? "Starting…" : "Start scan"}
            </Button>
            {needsConfirmation && (
              <Button variant="outline" disabled={start.isPending} onClick={() => submit(true)}>
                Scan this large range
              </Button>
            )}
          </div>
        </form>
      )}
    </Card>
  );
}
