-- Besar data per menit, untuk sumber yang membaca trafik.
ALTER TABLE service_activity ADD COLUMN rx_bytes INTEGER NOT NULL DEFAULT 0;
ALTER TABLE service_activity ADD COLUMN tx_bytes INTEGER NOT NULL DEFAULT 0;
