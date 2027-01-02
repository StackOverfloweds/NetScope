import { useState, type FormEvent } from "react";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { InputField, SelectField } from "@/components/ui/field";
import type { ActivitySettings, ActivitySource } from "@/types/models";
import { selectedInterface, useNetwork } from "@/features/network/useNetwork";
import { sources } from "./labels";
import { SourceHelp } from "./SourceHelp";
import { useStartActivity } from "./useActivity";

const keepChoices = [1, 7, 30];

export function SourceForm({ settings }: { settings: ActivitySettings }) {
  const start = useStartActivity();
  const [draft, setDraft] = useState(settings);
  const [password, setPassword] = useState("");
  const [isAllowed, setIsAllowed] = useState(false);
  const { data: snapshot } = useNetwork();
  const active = snapshot && selectedInterface(snapshot);
  const nearest = active?.gateways.find((gateway) => !gateway.includes(":"));
  const isRouter = draft.source === "gateway";
  const needsPassword = draft.source === "adguard_home" || draft.source === "pi_hole";
  const cards = snapshot?.interfaces.filter(({ kind }) => kind !== "loopback") ?? [];
  const change = (part: Partial<ActivitySettings>) => setDraft({ ...draft, ...part });
  const wasUsed = needsPassword && settings.source === draft.source && settings.url !== "" && settings.url === draft.url;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    const url = needsPassword || isRouter ? draft.url.trim() : "";
    const username = draft.source === "adguard_home" ? draft.username.trim() : "";
    start.mutate({ settings: { ...draft, url, username }, password: !needsPassword || password === "" ? null : password, isAllowed });
  };
  return (
    <form onSubmit={submit} className="max-w-2xl space-y-4" aria-label="Source of the activity">
      <div className="grid gap-4 sm:grid-cols-2">
        <SelectField
          label="Source"
          value={draft.source}
          onChange={(event) => {
            const source = event.target.value as ActivitySource;
            // An address of one source makes no sense for another.
            const url = source === settings.source ? settings.url : "";
            change({ source, url });
          }}
        >
          {Object.entries(sources).map(([value, label]) => (
            <option key={value} value={value}>
              {label}
            </option>
          ))}
        </SelectField>
        <SelectField label="Delete activity after" value={draft.keepDays} onChange={(event) => change({ keepDays: Number(event.target.value) })}>
          {(keepChoices.includes(draft.keepDays) ? keepChoices : [...keepChoices, draft.keepDays]).map((days) => (
            <option key={days} value={days}>
              {days === 1 ? "1 day" : `${days} days`}
            </option>
          ))}
        </SelectField>
        {draft.source === "capture" && (
          <SelectField
            label="Network card"
            hint="Choose the one that is connected to the mirror port."
            value={draft.interface}
            onChange={(event) => change({ interface: event.target.value })}
          >
            <option value="">{active ? `The one in use (${active.name})` : "The one in use"}</option>
            {cards.map(({ id, name }) => (
              <option key={id} value={id}>
                {name}
              </option>
            ))}
          </SelectField>
        )}
        {isRouter && (
          <InputField
            label="Router"
            placeholder={nearest ? `${nearest} (nearest)` : "192.0.2.1"}
            hint="Leave empty for the nearest gateway router."
            value={draft.url}
            onChange={(event) => change({ url: event.target.value })}
          />
        )}
        {needsPassword && (
          <InputField label="Address" placeholder="http://192.0.2.5" required value={draft.url} onChange={(event) => change({ url: event.target.value })} />
        )}
        {draft.source === "adguard_home" && (
          <InputField label="User name" autoComplete="off" value={draft.username} onChange={(event) => change({ username: event.target.value })} />
        )}
        {needsPassword && (
          <InputField
            label="Password"
            type="password"
            autoComplete="off"
            hint={wasUsed ? "Leave empty to use the saved password." : "Kept in the password storage of this computer."}
            value={password}
            onChange={(event) => setPassword(event.target.value)}
          />
        )}
      </div>
      <SourceHelp source={draft.source} address={active?.ipv4[0]?.address} />
      <label className="flex items-start gap-3">
        <input type="checkbox" className="accent-primary mt-0.5 size-4 shrink-0" checked={isAllowed} onChange={(event) => setIsAllowed(event.target.checked)} />
        I manage this network, and the people who use it know that I can see which services they use.
      </label>
      {start.error && <ErrorNotice error={start.error} />}
      {draft.source === "capture" && (
        <p className="text-muted-foreground">
          Your system may ask for the password of an administrator. It is used only to open the network card.
        </p>
      )}
      <Button type="submit" disabled={!isAllowed || start.isPending}>
        {start.isPending ? "Starting…" : "Start"}
      </Button>
    </form>
  );
}
