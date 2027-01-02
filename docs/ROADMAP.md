# Roadmap dan Acceptance Criteria (proposal)

Setiap phase juga harus memenuhi syarat umum:

- Tes, lint, dan build lulus di Linux dan Windows (CI).
- Tidak ada data dummy; fitur yang belum ada tampil `Not Implemented`.
- `list_pekerjaan.md` dan `CHANGELOG.md` diperbarui.
- Pengguna menyetujui hasilnya sebelum phase berikutnya dimulai.

| Phase | Isi | Acceptance criteria |
|---|---|---|
| 1 Foundation | Workspace, Tauri, React, SQLite, tema, navigasi, CI | Aplikasi terbuka di CachyOS dan build Windows lulus di CI. Migration berjalan pada database kosong dan saat dibuka ulang. Satu command dan satu event bertipe berjalan Rust -> React. Pengaturan tema bertahan setelah restart. 9 menu ada |
| 2 Interface | Modul A | IP, CIDR, MAC, gateway, DNS, dan route cocok dengan `ip`/`resolvectl` (Linux) dan `ipconfig`/`route print` (Windows). Docker dan VPN dikenali dan tidak terpilih otomatis. Perubahan jaringan tampil dalam 5 detik. Semua tanpa root |
| 3 Discovery | Modul B dan F, daftar perangkat | Hasil di /24 dibandingkan dengan `nmap -sn`, dan setiap selisih bisa dijelaskan. Profil Standard di /24 selesai di bawah 60 detik. Pembatalan berhenti dalam 2 detik tanpa merusak data. Target publik ditolak. Scan ulang tidak menggandakan perangkat ber-MAC tetap |
| 4 Topologi | Modul C | Setiap edge punya bukti dan confidence. Tes skenario: router tunggal, double NAT, switch SNMP, switch unmanaged. Tanpa SNMP/LLDP tidak ada edge fisik berlabel Confirmed. SNMP diuji terhadap agent sungguhan (snmpd). 300 node tetap lancar. Ekspor PNG/SVG/JSON berfungsi |
| 5 Diagnostik | Modul D | Ping dan traceroute sebanding dengan alat bawaan OS. Packet loss diuji dengan gangguan buatan (`tc netem`). Speed test menampilkan sumber dan bisa dibatalkan. iperf3 bekerja, dan tampil jelas bila tidak terpasang. Tabel letak masalah teruji |
| 6 Monitoring | Modul E, health score, dashboard lengkap | Memori tidak terus naik selama pemakaian biasa (beberapa menit sampai sekitar setengah jam). Putus dan pulih terdeteksi dalam 3 interval. Pause/resume benar. Retensi membatasi ukuran database. Semua angka dashboard berasal dari backend |
| 6B Aktivitas internet | Layanan yang sedang diakses tiap perangkat | Sumber utama: semua router sendiri, ditemukan otomatis (NetFlow/IPFIX, salinan paket, atau total lewat UPnP) tanpa setelan di tiap perangkat; port mirror sebagai pilihan lain, lengkap dengan besar data. DNS sebagai pilihan lain. Grafik dan log per perangkat memakai nama layanan (YouTube, TikTok, dan lainnya), bukan isi atau halaman yang dibuka. Mati secara default, data lokal dan terhapus otomatis. Yang tidak dikenal tampil `Unknown`. Tanpa ARP spoofing dan tanpa membuka HTTPS |
| 7 Hardening | Paket dan kompatibilitas | AppImage, DEB, RPM, PKGBUILD, MSI, NSIS terpasang dan terhapus bersih. Diuji di 7 distro target serta Windows 10 dan 11. Flatpak dinilai kelayakannya. ARM64 minimal berhasil build |
| 8 Release | Rilis dan dokumentasi | Installer dengan checksum, manual pengguna, troubleshooting, dan catatan rilis. Tidak ada bug kritis terbuka |

Angka di Dashboard yang belum terukur tampil `Not Available`, atau ajakan memulai pemantauan.

## Risiko utama

| Risiko | Penanganan |
|---|---|
| Topologi fisik tidak bisa dibuktikan di jaringan rumahan | Garis "Same local network" dan confidence; dijelaskan di UI |
| Belum ada switch ber-SNMP/LLDP untuk pengujian | snmpd dan lldpd di container; uji perangkat asli bila tersedia |
| Pengembangan di Linux, target juga Windows | CI Windows sejak Phase 1, ditambah uji manual di Windows asli atau VM |
| Installer Windows tanpa tanda tangan memicu SmartScreen | Keputusan sertifikat diambil sebelum Phase 8 |
| `tauri-specta` 2.0.0 masih sangat baru | Versi dikunci, cadangan `ts-rs` |
