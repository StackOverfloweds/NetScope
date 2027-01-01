ALTER TABLE discovered_devices ADD COLUMN is_this_computer INTEGER NOT NULL DEFAULT 0
  CHECK (is_this_computer IN (0,1));

-- Layanan yang diumumkan perangkat sendiri (mDNS, SSDP).
CREATE TABLE device_services (
  device_id       INTEGER NOT NULL REFERENCES discovered_devices(id) ON DELETE CASCADE,
  source          TEXT NOT NULL CHECK (source IN ('mdns','ssdp')),
  kind            TEXT NOT NULL,
  name            TEXT NOT NULL DEFAULT '',
  last_seen_at    INTEGER NOT NULL,
  PRIMARY KEY (device_id, source, kind, name)
) STRICT, WITHOUT ROWID;
