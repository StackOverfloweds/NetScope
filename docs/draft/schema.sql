-- Draf schema NetScope (SQLite). Menjadi migration 0001 pada Phase 1.
-- Waktu: INTEGER unix milidetik UTC. MAC: TEXT huruf kecil dengan pemisah ':'.
-- PRAGMA foreign_keys=ON dan journal_mode=WAL diatur per koneksi oleh aplikasi.

-- Jaringan yang pernah dikunjungi. Membedakan dua jaringan berbeda yang sama-sama
-- memakai 192.168.0.0/24, berdasarkan MAC gateway.
CREATE TABLE networks (
  id              INTEGER PRIMARY KEY,
  fingerprint     TEXT NOT NULL UNIQUE,
  label           TEXT,
  cidr            TEXT NOT NULL,
  gateway_ip      TEXT,
  gateway_mac     TEXT,
  first_seen_at   INTEGER NOT NULL,
  last_seen_at    INTEGER NOT NULL
) STRICT;

CREATE TABLE network_interfaces (
  id              INTEGER PRIMARY KEY,
  os_key          TEXT NOT NULL UNIQUE,            -- nama (Linux) atau GUID (Windows)
  name            TEXT NOT NULL,
  kind            TEXT NOT NULL CHECK (kind IN ('ethernet','wifi','virtual','vpn','loopback','unknown')),
  mac             TEXT,
  is_up           INTEGER NOT NULL CHECK (is_up IN (0,1)),
  addresses_json  TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(addresses_json)),
  gateway_ip      TEXT,
  dns_json        TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(dns_json)),
  dhcp            TEXT NOT NULL DEFAULT 'unknown' CHECK (dhcp IN ('enabled','disabled','unknown')),
  updated_at      INTEGER NOT NULL
) STRICT;

CREATE TABLE scan_configurations (
  id              INTEGER PRIMARY KEY,
  name            TEXT NOT NULL UNIQUE,
  timeout_ms      INTEGER NOT NULL CHECK (timeout_ms BETWEEN 50 AND 30000),
  retry_count     INTEGER NOT NULL CHECK (retry_count BETWEEN 0 AND 10),
  concurrency     INTEGER NOT NULL CHECK (concurrency BETWEEN 1 AND 1024),
  rate_limit_pps  INTEGER NOT NULL CHECK (rate_limit_pps BETWEEN 1 AND 10000),
  interval_sec    INTEGER CHECK (interval_sec IS NULL OR interval_sec >= 60),
  methods_json    TEXT NOT NULL CHECK (json_valid(methods_json)),
  ports_json      TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(ports_json)),
  excludes_json   TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(excludes_json)),
  is_builtin      INTEGER NOT NULL DEFAULT 0 CHECK (is_builtin IN (0,1))
) STRICT;

CREATE TABLE scan_sessions (
  id              INTEGER PRIMARY KEY,
  network_id      INTEGER NOT NULL REFERENCES networks(id) ON DELETE CASCADE,
  interface_id    INTEGER REFERENCES network_interfaces(id) ON DELETE SET NULL,
  target_cidr     TEXT NOT NULL,
  config_json     TEXT NOT NULL CHECK (json_valid(config_json)),  -- salinan config saat scan
  status          TEXT NOT NULL CHECK (status IN ('running','completed','cancelled','failed','interrupted')),
  started_at      INTEGER NOT NULL,
  finished_at     INTEGER,
  hosts_total     INTEGER NOT NULL DEFAULT 0,
  hosts_probed    INTEGER NOT NULL DEFAULT 0,
  hosts_found     INTEGER NOT NULL DEFAULT 0,
  error           TEXT
) STRICT;
CREATE INDEX idx_scan_sessions_network ON scan_sessions(network_id, started_at DESC);

-- Identitas perangkat yang bertahan lintas scan.
CREATE TABLE discovered_devices (
  id                  INTEGER PRIMARY KEY,
  network_id          INTEGER NOT NULL REFERENCES networks(id) ON DELETE CASCADE,
  identity_key        TEXT NOT NULL,               -- 'mac:..', 'snmp:..', atau 'ip:..'
  custom_name         TEXT,
  hostname            TEXT,
  hostname_source     TEXT,
  vendor              TEXT,
  category            TEXT NOT NULL DEFAULT 'unknown' CHECK (category IN
    ('router','gateway','switch','access_point','server','desktop','laptop','smartphone',
     'printer','iot','camera','unknown')),
  category_score      INTEGER NOT NULL DEFAULT 0 CHECK (category_score BETWEEN 0 AND 100),
  category_evidence   TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(category_evidence)),
  category_override   TEXT,                         -- pilihan manual pengguna
  os_name             TEXT,
  os_evidence         TEXT,
  status              TEXT NOT NULL DEFAULT 'unknown' CHECK (status IN ('online','offline','unknown')),
  last_rtt_us         INTEGER,
  first_seen_at       INTEGER NOT NULL,
  last_seen_at        INTEGER NOT NULL,
  UNIQUE (network_id, identity_key)
) STRICT;
CREATE INDEX idx_devices_status ON discovered_devices(network_id, status);

-- Satu perangkat bisa punya beberapa MAC/IP (router, server).
CREATE TABLE device_interfaces (
  id              INTEGER PRIMARY KEY,
  device_id       INTEGER NOT NULL REFERENCES discovered_devices(id) ON DELETE CASCADE,
  mac             TEXT,
  mac_randomized  INTEGER NOT NULL DEFAULT 0 CHECK (mac_randomized IN (0,1)),
  ip              TEXT,
  if_index        INTEGER,                          -- dari SNMP
  if_name         TEXT,
  source          TEXT NOT NULL,
  last_seen_at    INTEGER NOT NULL,
  CHECK (mac IS NOT NULL OR ip IS NOT NULL OR if_index IS NOT NULL)
) STRICT;
CREATE UNIQUE INDEX uq_device_interfaces ON device_interfaces
  (device_id, ifnull(mac,''), ifnull(ip,''), ifnull(if_index,-1));
CREATE INDEX idx_device_interfaces_mac ON device_interfaces(mac);
CREATE INDEX idx_device_interfaces_ip  ON device_interfaces(ip);

CREATE TABLE device_ports (
  id              INTEGER PRIMARY KEY,
  device_id       INTEGER NOT NULL REFERENCES discovered_devices(id) ON DELETE CASCADE,
  protocol        TEXT NOT NULL CHECK (protocol IN ('tcp','udp')),
  port            INTEGER NOT NULL CHECK (port BETWEEN 1 AND 65535),
  state           TEXT NOT NULL CHECK (state IN ('open','closed','filtered','open_filtered')),
  service         TEXT,
  service_source  TEXT CHECK (service_source IN ('banner','protocol','port_number')),
  last_seen_at    INTEGER NOT NULL,
  UNIQUE (device_id, protocol, port)
) STRICT;

-- Pengamatan per scan: dasar Scan History dan perbandingan antar-scan.
CREATE TABLE scan_observations (
  scan_id         INTEGER NOT NULL REFERENCES scan_sessions(id) ON DELETE CASCADE,
  device_id       INTEGER NOT NULL REFERENCES discovered_devices(id) ON DELETE CASCADE,
  ip              TEXT NOT NULL,
  rtt_us          INTEGER,
  methods_json    TEXT NOT NULL CHECK (json_valid(methods_json)),
  observed_at     INTEGER NOT NULL,
  PRIMARY KEY (scan_id, device_id, ip)
) STRICT, WITHOUT ROWID;
CREATE INDEX idx_observations_device ON scan_observations(device_id, observed_at DESC);

CREATE TABLE topology_nodes (
  id              INTEGER PRIMARY KEY,
  network_id      INTEGER NOT NULL REFERENCES networks(id) ON DELETE CASCADE,
  kind            TEXT NOT NULL CHECK (kind IN ('device','unknown_device','segment','internet')),
  device_id       INTEGER REFERENCES discovered_devices(id) ON DELETE CASCADE,
  node_key        TEXT NOT NULL,
  label           TEXT,
  pos_x           REAL,                             -- posisi hasil drag pengguna
  pos_y           REAL,
  CHECK ((kind = 'device') = (device_id IS NOT NULL)),
  UNIQUE (network_id, node_key)
) STRICT;
CREATE INDEX idx_nodes_device ON topology_nodes(device_id);

CREATE TABLE topology_edges (
  id               INTEGER PRIMARY KEY,
  network_id       INTEGER NOT NULL REFERENCES networks(id) ON DELETE CASCADE,
  source_node_id   INTEGER NOT NULL REFERENCES topology_nodes(id) ON DELETE CASCADE,
  target_node_id   INTEGER NOT NULL REFERENCES topology_nodes(id) ON DELETE CASCADE,
  connection_type  TEXT NOT NULL CHECK (connection_type IN
    ('ethernet','wireless','l2_membership','l3_gateway','l3_hop','unknown')),
  confidence       TEXT NOT NULL CHECK (confidence IN ('confirmed','strong','weak','unknown')),
  source_port      TEXT,
  target_port      TEXT,
  first_seen_at    INTEGER NOT NULL,
  last_verified_at INTEGER NOT NULL,
  CHECK (source_node_id <> target_node_id),
  UNIQUE (source_node_id, target_node_id, connection_type)
) STRICT;
CREATE INDEX idx_edges_network ON topology_edges(network_id);
CREATE INDEX idx_edges_target  ON topology_edges(target_node_id);

-- Alasan setiap edge ada. discovery method sebuah edge = kumpulan method di sini.
CREATE TABLE topology_edge_evidence (
  id              INTEGER PRIMARY KEY,
  edge_id         INTEGER NOT NULL REFERENCES topology_edges(id) ON DELETE CASCADE,
  scan_id         INTEGER REFERENCES scan_sessions(id) ON DELETE SET NULL,
  method          TEXT NOT NULL CHECK (method IN
    ('arp','route','traceroute','lldp','cdp','snmp_lldp','snmp_cdp','snmp_fdb','snmp_arp',
     'mdns','ssdp','dhcp','wifi_assoc','user')),
  detail_json     TEXT NOT NULL CHECK (json_valid(detail_json)),
  observed_at     INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_evidence_edge ON topology_edge_evidence(edge_id);

CREATE TABLE monitoring_sessions (
  id              INTEGER PRIMARY KEY,
  network_id      INTEGER NOT NULL REFERENCES networks(id) ON DELETE CASCADE,
  interval_ms     INTEGER NOT NULL CHECK (interval_ms >= 1000),
  status          TEXT NOT NULL CHECK (status IN ('running','paused','stopped','interrupted')),
  started_at      INTEGER NOT NULL,
  ended_at        INTEGER
) STRICT;

CREATE TABLE monitoring_targets (
  id              INTEGER PRIMARY KEY,
  session_id      INTEGER NOT NULL REFERENCES monitoring_sessions(id) ON DELETE CASCADE,
  kind            TEXT NOT NULL CHECK (kind IN ('gateway','device','dns','internet','interface')),
  device_id       INTEGER REFERENCES discovered_devices(id) ON DELETE CASCADE,
  address         TEXT NOT NULL,
  UNIQUE (session_id, kind, address)
) STRICT;

-- resolution_sec: 0 = mentah, 60 / 3600 = hasil agregasi retensi.
-- value NULL = pengukuran gagal (bukan nol).
CREATE TABLE monitoring_metrics (
  target_id       INTEGER NOT NULL REFERENCES monitoring_targets(id) ON DELETE CASCADE,
  metric          TEXT NOT NULL CHECK (metric IN
    ('latency_us','jitter_us','loss_pct','rx_bps','tx_bps','dns_us','up')),
  resolution_sec  INTEGER NOT NULL DEFAULT 0 CHECK (resolution_sec IN (0,60,3600)),
  ts              INTEGER NOT NULL,
  value           REAL,
  min_value       REAL,
  max_value       REAL,
  samples         INTEGER NOT NULL DEFAULT 1,
  PRIMARY KEY (target_id, metric, resolution_sec, ts)
) STRICT, WITHOUT ROWID;
CREATE INDEX idx_metrics_retention ON monitoring_metrics(resolution_sec, ts);

CREATE TABLE diagnostic_runs (
  id              INTEGER PRIMARY KEY,
  network_id      INTEGER REFERENCES networks(id) ON DELETE CASCADE,
  kind            TEXT NOT NULL CHECK (kind IN ('ping','traceroute','dns','internet_speed','lan_iperf3','health')),
  target          TEXT NOT NULL,
  provider        TEXT,
  result_json     TEXT NOT NULL CHECK (json_valid(result_json)),
  started_at      INTEGER NOT NULL,
  finished_at     INTEGER
) STRICT;
CREATE INDEX idx_diagnostics ON diagnostic_runs(kind, started_at DESC);

CREATE TABLE device_events (
  id              INTEGER PRIMARY KEY,
  network_id      INTEGER NOT NULL REFERENCES networks(id) ON DELETE CASCADE,
  device_id       INTEGER REFERENCES discovered_devices(id) ON DELETE CASCADE,
  kind            TEXT NOT NULL CHECK (kind IN
    ('discovered','online','offline','ip_changed','outage_started','outage_recovered','gateway_mac_changed')),
  detail_json     TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(detail_json)),
  occurred_at     INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_events_time   ON device_events(network_id, occurred_at DESC);
CREATE INDEX idx_events_device ON device_events(device_id, occurred_at DESC);

-- Hanya referensi; rahasianya berada di OS credential storage.
CREATE TABLE snmp_profiles (
  id              INTEGER PRIMARY KEY,
  name            TEXT NOT NULL UNIQUE,
  version         TEXT NOT NULL CHECK (version IN ('v1','v2c','v3')),
  credential_ref  TEXT NOT NULL UNIQUE,
  created_at      INTEGER NOT NULL
) STRICT;

CREATE TABLE audit_logs (
  id              INTEGER PRIMARY KEY,
  action          TEXT NOT NULL,
  target          TEXT,
  detail_json     TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(detail_json)),
  occurred_at     INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_audit_time ON audit_logs(occurred_at DESC);

CREATE TABLE application_logs (
  id              INTEGER PRIMARY KEY,
  level           TEXT NOT NULL CHECK (level IN ('warn','error')),
  module          TEXT NOT NULL,
  message         TEXT NOT NULL,
  occurred_at     INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_app_logs_time ON application_logs(occurred_at DESC);

CREATE TABLE application_settings (
  key             TEXT PRIMARY KEY,
  value_json      TEXT NOT NULL CHECK (json_valid(value_json)),
  updated_at      INTEGER NOT NULL
) STRICT, WITHOUT ROWID;
