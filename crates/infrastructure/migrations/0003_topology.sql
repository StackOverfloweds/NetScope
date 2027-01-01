-- Bukti disimpan per sumber, dan edge selalu diturunkan ulang darinya.
DROP TABLE topology_edge_evidence;

CREATE TABLE topology_facts (
  id              INTEGER PRIMARY KEY,
  network_id      INTEGER NOT NULL REFERENCES networks(id) ON DELETE CASCADE,
  source          TEXT NOT NULL,                    -- 'trace', 'wifi', 'lldp', 'snmp:<device>', 'user:<a>:<b>'
  fact_json       TEXT NOT NULL CHECK (json_valid(fact_json)),
  observed_at     INTEGER NOT NULL
) STRICT;
CREATE INDEX idx_facts_source ON topology_facts(network_id, source);

-- Hanya perangkat yang dipilih pengguna yang ditanya lewat SNMP.
CREATE TABLE snmp_targets (
  device_id       INTEGER PRIMARY KEY REFERENCES discovered_devices(id) ON DELETE CASCADE,
  profile_id      INTEGER NOT NULL REFERENCES snmp_profiles(id) ON DELETE CASCADE
) STRICT;
CREATE INDEX idx_snmp_targets_profile ON snmp_targets(profile_id);
