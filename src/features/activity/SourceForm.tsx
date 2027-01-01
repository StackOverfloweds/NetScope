import { useState, type FormEvent } from "react";
import { ErrorNotice } from "@/components/ErrorNotice";
import { Button } from "@/components/ui/button";
import { InputField, SelectField } from "@/components/ui/field";
import type { ActivitySettings, ActivitySource } from "@/types/models";
import { sources } from "./labels";
import { useStartActivity } from "./useActivity";

const keepChoices = [1, 7, 30];

export function SourceForm({ settings }: { settings: ActivitySettings }) {
  const start = useStartActivity();
  const [draft, setDraft] = useState(settings);
  const [password, setPassword] = useState("");
  const [isAllowed, setIsAllowed] = useState(false);
  const isOwn = draft.source === "own_server";
  const change = (part: Partial<ActivitySettings>) => setDraft({ ...draft, ...part });
  const wasUsed = !isOwn && settings.source === draft.source && settings.url !== "" && settings.url === draft.url;
  const submit = (event: FormEvent) => {
    event.preventDefault();
    const url = isOwn ? "" : draft.url.trim();
    const username = draft.source === "adguard_home" ? draft.username.trim() : "";
    start.mutate({ settings: { ...draft, url, username }, password: isOwn || password === "" ? null : password, isAllowed });
  };
  return (
    <form onSubmit={submit} className="max-w-2xl space-y-4" aria-label="Source of the activity">
      <div className="grid gap-4 sm:grid-cols-2">
        <SelectField
          label="Source"
          value={draft.source}
          onChange={(event) => change({ source: event.target.value as ActivitySource })}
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
        {!isOwn && (
          <InputField label="Address" placeholder="http://192.0.2.5" required value={draft.url} onChange={(event) => change({ url: event.target.value })} />
        )}
        {draft.source === "adguard_home" && (
          <InputField label="User name" autoComplete="off" value={draft.username} onChange={(event) => change({ username: event.target.value })} />
        )}
        {!isOwn && (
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
      {isOwn && (
        <div className="bg-muted space-y-2 rounded-md p-3">
          <p>Devices that use this computer as their DNS server appear here. After starting, you see the address to enter on them.</p>
          <p>
            It only answers while NetScope is open. So change the DNS server on single devices, and not in your router, unless this computer
            is always on. Otherwise every device in your home loses the Internet when NetScope closes.
          </p>
        </div>
      )}
      <label className="flex items-start gap-3">
        <input type="checkbox" className="accent-primary mt-0.5 size-4 shrink-0" checked={isAllowed} onChange={(event) => setIsAllowed(event.target.checked)} />
        I manage this network, and the people who use it know that I can see which services they use.
      </label>
      {start.error && <ErrorNotice error={start.error} />}
      <Button type="submit" disabled={!isAllowed || start.isPending}>
        {start.isPending ? "Starting…" : "Start"}
      </Button>
    </form>
  );
}
