# Arsitektur NetScope

Versi library diperiksa di crates.io dan npm pada 2027-01-01.

## 1. Analisis kebutuhan

Aplikasi harus menjawab tiga kelompok pertanyaan:

| Pertanyaan | Modul | Tingkat kesulitan |
|---|---|---|
| Ada perangkat apa saja, mana gateway, mana yang online? | A, B, F | Rendah. Bisa tanpa privilege |
| Apakah koneksi bermasalah, dan di bagian mana? | D, E | Sedang. Bisa tanpa privilege |
| Bagaimana perangkat saling terhubung? | C | Tinggi. Bergantung pada dukungan perangkat (SNMP/LLDP) |

Prinsip yang menentukan desain:

1. **Jujur terhadap ketidakpastian.** Hasil menyimpan sumber bukti, dan gagal ukur tidak sama dengan nol.
2. **Berjalan tanpa root/Administrator.** Fitur ber-privilege bersifat tambahan.
3. **Aman untuk perangkat rapuh.** Target mencakup jaringan rumah sakit, jadi port scan tidak aktif secara default.
4. **Jaringan berpindah-pindah.** Laptop bisa berada di dua lokasi yang sama-sama memakai
   `192.168.0.0/24`, jadi data dipisah per jaringan berdasarkan MAC gateway.

## 2. Lapisan

    React UI  (presentation)
       |  typed IPC: commands + events (binding TypeScript dihasilkan dari Rust)
    src-tauri (command tipis, state, lifecycle)
       |
    crates/application   use case: scan, topologi, diagnostik, monitoring; definisi port (trait)
       |
    crates/domain        entitas, scoring, aturan confidence, health; murni, tanpa I/O
       ^
       |  mengimplementasikan port
    crates/platform      API OS: interface, route, neighbor, ICMP, capture, permission
    crates/infrastructure  SQLite, SNMP, DNS, mDNS, SSDP, speed test, iperf3, keyring, OUI

Setiap lapisan menjadi crate sendiri, sehingga arah dependency dijaga compiler. `domain` tidak bisa
memanggil Tauri, SQLx, atau API OS.

**Alur scan:** UI memanggil `start_scan` -> validasi target -> buat sesi dan `CancellationToken` ->
probe berjalan paralel dengan semaphore dan rate limiter -> hasil digabung per perangkat ->
disimpan per batch -> event progres dikirim ke UI (dibatasi sekitar 10 per detik) ->
fingerprint -> inferensi topologi.

**IPC:** command untuk permintaan, event untuk progres dan metrik live. Semua error memakai satu bentuk:
`{ code, message, remediation?, capability? }`, misalnya `PermissionRequired` beserta cara mengatasinya.

**State UI:** TanStack Query menyimpan data dari backend. Zustand hanya untuk state UI
(interface terpilih, filter, tema).

## 3. Pemetaan modul

| Modul yang diminta | Lokasi |
|---|---|
| network_interface, arp_scanner, icmp_scanner, traceroute, permissions | `platform` |
| lldp_discovery (LLDP dan CDP, capture) | `platform` (capture), `domain` (parser) |
| network_discovery, port_scanner, diagnostics, monitoring | `application` |
| device_fingerprint, topology_engine | `domain` |
| snmp_client, speed_test, database, logging | `infrastructure` |

## 4. Perbandingan library Rust

| Kebutuhan | Pilihan | Alternatif | Alasan |
|---|---|---|---|
| Interface dan alamat | `netdev` 0.48 | `default-net` (digantikan netdev), `if-addrs` (hanya alamat) | Windows + Linux, aktif, termasuk counter RX/TX |
| Route dan neighbor Linux | `rtnetlink` 0.24 | `neli`, membaca `/proc/net/arp` | Async, IPv6, memberi status neighbor |
| API Windows | `windows-sys` 0.101 | `wmi` (lebih lambat), parsing `netsh` (bergantung bahasa OS) | Resmi: IP Helper, ICMP, WLAN |
| ICMP Linux | `surge-ping` 0.9 | `socket2` manual | Socket DGRAM, tanpa root |
| ICMP Windows | `IcmpSendEcho2` / `Icmp6SendEcho2` lewat `windows` | `surge-ping` (raw socket di luar Linux) | Tanpa Administrator |
| Traceroute | Implementasi sendiri di atas API di atas | `trippy-core` 0.13 | Butuh dua jalur tanpa privilege; rilis trippy-core terakhir Mei 2025 |
| Capture LLDP/CDP | `pcap` 2.5, hanya saat diminta | `pnet_datalink` (rilis terakhir Mei 2024) | Filter BPF; belum dipakai: butuh helper terpisah |
| SNMP | `snmp2` 0.6 | `async-snmp` 0.20 (pemakaian kecil), `csnmp` (rilis terakhir Jan 2024, hanya v2c) | v1/v2c/v3, Tokio, kripto Rust murni |
| DNS | `hickory-resolver` 0.26 | resolver OS | Bisa mengukur tiap server DNS |
| mDNS | `mdns-sd` 0.23 | - | Aktif, tanpa daemon |
| Credential | `keyring` 4.2 | - | Windows Credential Manager dan Secret Service |
| HTTP speed test | `reqwest` 0.13 | `hyper` | Streaming dan TLS |
| D-Bus (NetworkManager, networkd) | `zbus` 6.12 | menjalankan `nmcli` | Tidak bergantung format teks |
| Graph | `petgraph` 0.8 | - | Standar |
| Rate limit | `governor` 0.10 | - | Standar |
| CIDR | `ipnet` 2.12 | - | Standar |
| Binding TypeScript | `tauri-specta` 2.0 | `ts-rs` | Mencakup command dan event. **Risiko:** 2.0.0 baru rilis 2026-12-31 dan butuh Rust 1.100; cadangannya `ts-rs` |
| Vendor MAC | Data IEEE (MA-L/M/S) dibundel lewat skrip | `mac_oui` (lisensi non-standar), `oui-data` | Sumber resmi, bisa diperbarui |

Fondasi: `tauri` 2.13, `tokio` 1.55, `serde` 1.0, `sqlx` 0.9 (SQLite), `tracing` 0.1.
Minimum Rust 1.100 (stable saat ini 1.101).

**Frontend:** React 19.3, Vite 8.4, TypeScript 6.0, Tailwind 4.3, shadcn/ui, lucide-react,
`@xyflow/react` 13 (tata letak dihitung sendiri, tanpa `dagre`), Zustand 5, TanStack Query 5,
Recharts 3, React Router 8, Vitest 5. TypeScript 7 menunggu
dukungan `typescript-eslint`.

## 5. Struktur direktori

    NetScan/
      Cargo.toml                 workspace
      package.json
      list_pekerjaan.md
      crates/
        domain/src/              device/ fingerprint/ topology/ diagnostics/ monitoring/ scan/
        application/src/         ports/ discovery/ port_scanner/ topology/ diagnostics/ monitoring/
        platform/src/            linux/ windows/ permissions/  (trait yang sama, dipilih lewat cfg)
        infrastructure/
          migrations/
          src/                   database/ snmp/ dns/ mdns/ ssdp/ speed_test/ credentials/ oui/ logging/
        capture-helper/          biner kecil untuk LLDP/CDP (belum ada)
      src-tauri/src/             commands/ events/ state.rs
      src/                       pages/ components/ features/ hooks/ services/ stores/ types/ utils/
      packaging/                 arch/ flatpak/ windows/
      docs/
      .github/workflows/         build + test Windows dan Linux

## 6. Database

Schema lengkap ada di [crates/infrastructure/migrations/0001_initial.sql](../crates/infrastructure/migrations/0001_initial.sql). Ke-12 tabel minimum ada, ditambah:

| Tabel tambahan | Alasan |
|---|---|
| `networks` | Memisahkan lokasi dengan subnet yang sama |
| `scan_observations` | `discovered_devices` adalah identitas; tabel ini hasil per scan, untuk riwayat |
| `topology_facts` | Bukti per sumber; edge diturunkan darinya. Menggantikan `topology_edge_evidence` di migration `0003` |
| `snmp_targets` | Perangkat yang boleh ditanya lewat SNMP, dipilih pengguna |
| `monitoring_targets` | Yang diperiksa dalam satu sesi |
| `monitored_devices` | Perangkat yang dipilih pengguna, berlaku untuk semua sesi |
| `service_activity` | Jumlah permintaan dan besar data per perangkat, layanan, dan menit. Terhapus setelah 7 hari (bisa diubah, 1 sampai 30) |
| `diagnostic_runs` | Riwayat ping, traceroute, speed test |
| `snmp_profiles` | Referensi ke credential storage, tanpa rahasia |
| `audit_logs`, `application_logs` | Jejak tindakan dan error |

**Retensi pemantauan:** metrik mentah 25 jam, rata-rata 1 menit 8 hari, rata-rata 1 jam dan kejadian 1 tahun (bisa diubah,
7 sampai 730 hari). Peringkasan dan penghapusan berjalan tiap menit selama pemantauan berjalan.

## 7. Batasan per OS

| Hal | Linux | Windows |
|---|---|---|
| WebView | Butuh `webkit2gtk-4.1`, jadi distro lama tidak didukung | WebView2, dipasang installer bila belum ada |
| DHCP status | Lewat NetworkManager atau networkd; selain itu `Unknown` | Lewat IP Helper |
| WiFi SSID/sinyal | NetworkManager; tanpa itu `Not Available` | WLAN API; Windows 11 24H2+ meminta izin lokasi |
| Tabel neighbor | Terbatas oleh `gc_thresh3` kernel, jadi subnet besar dipindai bertahap | Tanpa penyesuaian khusus |
| Secret Service | Bisa tidak ada di desktop minimal; credential lalu hanya disimpan di memori | Selalu ada |
| ARM64 | Target build | Target build, diuji sebatas ketersediaan perangkat |
