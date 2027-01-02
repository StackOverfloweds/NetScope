-- Layanan yang diakses tiap perangkat, dijumlah per menit. Nama host lengkap tidak disimpan.
CREATE TABLE service_activity (
  network_id  INTEGER NOT NULL REFERENCES networks(id) ON DELETE CASCADE,
  minute      INTEGER NOT NULL,
  client      TEXT NOT NULL,
  label       TEXT NOT NULL,
  is_known    INTEGER NOT NULL,
  device_id   INTEGER REFERENCES discovered_devices(id) ON DELETE SET NULL,
  requests    INTEGER NOT NULL,
  last_at     INTEGER NOT NULL,
  PRIMARY KEY (network_id, minute, client, label)
) STRICT, WITHOUT ROWID;

CREATE INDEX idx_service_activity_minute ON service_activity(minute);
CREATE INDEX idx_service_activity_device ON service_activity(device_id);
