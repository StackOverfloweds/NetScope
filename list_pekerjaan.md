# Daftar Pekerjaan NetScope

Sumber utama status pekerjaan. Status: `Belum`, `Dikerjakan`, `Menunggu persetujuan`, `Selesai`.

## Ringkasan phase

| Phase | Status |
|---|---|
| 0 Proposal | Selesai |
| 1 Foundation | Belum |
| 2 Network Interface Discovery | Belum |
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

## Perubahan arsitektur

- 2027-01-01: proposal awal.

## Pengujian

- 2027-01-01: draf schema dijalankan di SQLite 3.53: schema termuat, cascade delete membersihkan data turunan,
  constraint menolak data tidak valid, query retensi memakai index. Belum ada kode aplikasi untuk diuji.

## Bug terbuka

Belum ada.

## Keterbatasan

Lihat `docs/TOPOLOGY_ENGINE.md` bagian 4-5 dan `docs/NETWORK_DISCOVERY.md` bagian 3.

## Dokumen yang menyusul

`TESTING.md`, `CHANGELOG.md` (Phase 1); `BUILD_LINUX.md`, `BUILD_WINDOWS.md`
(dimulai Phase 1, lengkap di Phase 7).
