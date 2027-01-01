# Daftar Pekerjaan NetScope

Sumber utama status pekerjaan. Status: `Belum`, `Dikerjakan`, `Menunggu persetujuan`, `Selesai`.

## Ringkasan phase

| Phase | Status |
|---|---|
| 0 Proposal | Selesai |
| 1 Foundation | Selesai |
| 2 Network Interface Discovery | Menunggu persetujuan |
| 3 Network Device Discovery | Belum |
| 4 Network Topology Engine | Belum |
| 5 Network Diagnostics | Belum |
| 6 Real-time Monitoring | Belum |
| 7 Cross-platform Hardening | Belum |
| 8 Release | Belum |

## Phase 0 - Proposal

| Pekerjaan | Lokasi |
|---|---|
| Analisis, arsitektur, library, struktur direktori | `docs/ARCHITECTURE.md` |
| Strategi scanning dan identifikasi perangkat | `docs/NETWORK_DISCOVERY.md` |
| Batasan topologi | `docs/TOPOLOGY_ENGINE.md` |
| Privilege dan keamanan | `docs/SECURITY.md` |
| Roadmap dan acceptance criteria | `docs/ROADMAP.md` |
| Draf schema database | `crates/infrastructure/migrations/0001_initial.sql` |

## Persiapan Phase 1

- [x] Persetujuan proposal (2027-01-01)
- [x] Commit awal, repo GitHub (publik sejak 2027-01-01), branch `staging` dan `on-dev`
- [x] Pasang `rustup` (stable) dan `webkit2gtk-4.1` di mesin pengembangan
- [x] Branch `on-feature/foundation`

## Phase 1 - Foundation

Selesai dan digabung ke `on-dev` (PR #1): workspace berlapis, Tauri, React, SQLite, tema, 9 menu, CI, Makefile.

## Phase 2 - Network Interface Discovery

| Fitur | Linux | Windows |
|---|---|---|
| Interface, IPv4/IPv6, netmask, CIDR, MAC, MTU, status | Diuji di mesin nyata | Tes otomatis di CI |
| Jenis interface (Ethernet, WiFi, virtual, VPN, loopback) | Diuji | Belum diuji di mesin nyata |
| Gateway dan routing table | Diuji, sama dengan `ip route` | Tes otomatis di CI |
| DNS per interface | Diuji, sama dengan `resolvectl` | Belum diuji di mesin nyata |
| DHCP | Diuji (NetworkManager) | Belum diuji di mesin nyata |
| WiFi SSID, BSSID, sinyal | Diuji (NetworkManager) | Belum diuji di mesin nyata |
| Pemilihan interface dan pembaruan otomatis | Diuji | Logika sama dengan Linux |

## Perubahan arsitektur

- 2027-01-01: proposal awal.
- 2027-01-01 (Phase 2): gateway diambil dari routing table, bukan `netdev`, supaya kedua tampilan selalu sama.
- 2027-01-01 (Phase 2): DNS Linux dibaca dari systemd-resolved karena `netdev` hanya melihat stub `127.0.0.53`.
- 2027-01-01 (Phase 2): perubahan jaringan dideteksi dengan membaca ulang tiap 3 detik, sama di semua OS.

## Pengujian

- 2027-01-01: draf schema dijalankan di SQLite 3.53: schema termuat, cascade delete membersihkan data turunan,
  constraint menolak data tidak valid, query retensi memakai index.
- 2027-01-01 (Phase 1): tema diklik di aplikasi sungguhan (layar virtual) dan bertahan setelah restart. CI lulus di Ubuntu dan Windows.
- 2027-01-01 (Phase 2): hasil di CachyOS sama dengan `ip` untuk semua interface dan 16 dari 16 route. Alamat baru
  terdeteksi dalam 1,4 detik dan interface yang dihapus dalam 3 detik. Tanpa D-Bus, aplikasi tetap berjalan.

## Bug terbuka

Belum ada.

## Keterbatasan

- SSID dan sinyal WiFi di Linux membutuhkan NetworkManager.
- Di dalam VM Windows, kartu jaringan bisa dianggap virtual sehingga harus dipilih manual.
- Nama versi Windows belum ditampilkan di halaman About.
- Lihat juga `docs/TOPOLOGY_ENGINE.md` bagian 4-5 dan `docs/NETWORK_DISCOVERY.md` bagian 3.

## Dokumen yang menyusul

Manual pengguna dan troubleshooting (Phase 8). `BUILD_LINUX.md` dan `BUILD_WINDOWS.md` dilengkapi di Phase 7.
