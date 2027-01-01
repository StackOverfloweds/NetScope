-- Perangkat yang dipilih pengguna untuk dipantau, berlaku untuk semua sesi.
CREATE TABLE monitored_devices (
  device_id  INTEGER PRIMARY KEY REFERENCES discovered_devices(id) ON DELETE CASCADE,
  added_at   INTEGER NOT NULL
) STRICT;
