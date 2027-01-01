import { useState, type FormEvent } from "react";
import { Button } from "@/components/ui/button";
import { Drawer } from "@/components/ui/drawer";
import { InputField, SelectField } from "@/components/ui/field";
import type { SnmpAuth, SnmpCipher, SnmpCredential } from "@/types/models";
import { useAddSnmpProfile, useDeleteSnmpProfile, useSnmpProfiles } from "./useTopology";

type Version = SnmpCredential["version"];

const empty = { name: "", community: "", username: "", auth: "sha256", authPassword: "", cipher: "aes128", cipherPassword: "" };

export function SnmpProfiles({ onClose }: { onClose: () => void }) {
  const { data: profiles } = useSnmpProfiles();
  const remove = useDeleteSnmpProfile();
  return (
    <Drawer title="SNMP profiles" description="Managed switches and routers can tell what is connected to each port." onClose={onClose}>
      <section aria-label="Saved profiles" className="space-y-3">
        {profiles?.length === 0 && <p className="text-muted-foreground">No profiles yet.</p>}
        {profiles?.map((profile) => (
          <div key={profile.id} className="flex items-center justify-between gap-4">
            <div className="min-w-0">
              <p className="truncate font-medium">{profile.name}</p>
              <p className="text-muted-foreground">
                {profile.version}, used for {profile.deviceIds.length} {profile.deviceIds.length === 1 ? "device" : "devices"}
              </p>
            </div>
            <Button variant="outline" disabled={remove.isPending} onClick={() => remove.mutate(profile.id)}>
              Delete
            </Button>
          </div>
        ))}
        <p className="text-muted-foreground">
          To use a profile, select a device on the map and choose it there. NetScope only asks devices you chose, only
          reads, and never tries passwords.
        </p>
      </section>
      <AddProfile />
    </Drawer>
  );
}

function AddProfile() {
  const add = useAddSnmpProfile();
  const [version, setVersion] = useState<Version>("v2c");
  const [form, setForm] = useState(empty);
  const field = (key: keyof typeof empty) => ({
    value: form[key],
    onChange: (event: { target: { value: string } }) => setForm({ ...form, [key]: event.target.value }),
  });
  const submit = (event: FormEvent) => {
    event.preventDefault();
    const credential: SnmpCredential =
      version === "v3"
        ? {
            version,
            username: form.username,
            auth: (form.auth || null) as SnmpAuth | null,
            authPassword: form.auth ? form.authPassword : "",
            cipher: (form.auth && form.cipher ? form.cipher : null) as SnmpCipher | null,
            cipherPassword: form.auth && form.cipher ? form.cipherPassword : "",
          }
        : { version, community: form.community };
    add.mutate({ name: form.name, credential }, { onSuccess: () => setForm(empty) });
  };
  const secret = { type: "password", autoComplete: "off", required: true } as const;

  return (
    <form onSubmit={submit} className="space-y-3" aria-label="New profile">
      <h3 className="font-semibold">New profile</h3>
      <InputField label="Name" required maxLength={60} {...field("name")} />
      <SelectField
        label="Version"
        value={version}
        hint={version === "v3" ? undefined : "Versions 1 and 2c send the community unencrypted. Use 3 if the device supports it."}
        onChange={(event) => setVersion(event.target.value as Version)}
      >
        <option value="v2c">2c</option>
        <option value="v3">3</option>
        <option value="v1">1</option>
      </SelectField>
      {version !== "v3" && <InputField label="Community" {...secret} {...field("community")} />}
      {version === "v3" && (
        <>
          <InputField label="User name" required autoComplete="off" {...field("username")} />
          <SelectField label="Authentication" {...field("auth")}>
            <option value="sha256">SHA-256</option>
            <option value="sha512">SHA-512</option>
            <option value="sha1">SHA-1</option>
            <option value="md5">MD5</option>
            <option value="">None</option>
          </SelectField>
          {form.auth && (
            <>
              <InputField label="Authentication password" minLength={8} {...secret} {...field("authPassword")} />
              <SelectField label="Encryption" {...field("cipher")}>
                <option value="aes128">AES-128</option>
                <option value="aes256">AES-256</option>
                <option value="des">DES</option>
                <option value="">None</option>
              </SelectField>
              {form.cipher && (
                <InputField label="Encryption password" minLength={8} {...secret} {...field("cipherPassword")} />
              )}
            </>
          )}
        </>
      )}
      <p className="text-muted-foreground">The password is kept in the password storage of your desktop, not in the database.</p>
      <Button type="submit" disabled={add.isPending}>
        {add.isPending ? "Saving…" : "Save profile"}
      </Button>
    </form>
  );
}
