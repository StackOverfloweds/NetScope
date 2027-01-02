# Daftar Pekerjaan NetScope

Sumber utama status pekerjaan. Status: `Belum`, `Dikerjakan`, `Menunggu persetujuan`, `Selesai`.

## Ringkasan phase

| Phase | Status |
|---|---|
| 0 Proposal | Selesai |
| 1 Foundation | Selesai |
| 2 Network Interface Discovery | Selesai |
| 3 Network Device Discovery | Selesai |
| 4 Network Topology Engine | Selesai |
| 5 Network Diagnostics | Selesai |
| 6 Real-time Monitoring | Selesai |
| 6B Aktivitas internet per perangkat | Menunggu persetujuan |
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

Selesai dan digabung ke `on-dev` (PR #2).

| Fitur | Linux | Windows |
|---|---|---|
| Interface, IPv4/IPv6, netmask, CIDR, MAC, MTU, status | Diuji di mesin nyata | Tes otomatis di CI |
| Jenis interface (Ethernet, WiFi, virtual, VPN, loopback) | Diuji | Belum diuji di mesin nyata |
| Gateway dan routing table | Diuji, sama dengan `ip route` | Tes otomatis di CI |
| DNS per interface | Diuji, sama dengan `resolvectl` | Belum diuji di mesin nyata |
| DHCP | Diuji (NetworkManager) | Belum diuji di mesin nyata |
| WiFi SSID, BSSID, sinyal | Diuji (NetworkManager) | Belum diuji di mesin nyata |
| Pemilihan interface dan pembaruan otomatis | Diuji | Logika sama dengan Linux |

## Phase 3 - Network Device Discovery

Selesai dan digabung ke `on-dev` (PR #3).

| Fitur | Linux | Windows |
|---|---|---|
| ARP sweep dan ping | Diuji di jaringan nyata | Kompilasi dan tes dasar; belum diuji di mesin nyata |
| Batas kecepatan, retry, pengecualian, pembatalan | Diuji | Logika sama dengan Linux |
| Nama (DNS, mDNS, NetBIOS) dan layanan (mDNS, SSDP) | DNS dan mDNS diuji; NetBIOS dan SSDP hanya tes otomatis | Belum diuji di mesin nyata |
| Port TCP dan banner | Diuji di jaringan container | Tes otomatis |
| Vendor, jenis perangkat, dan alasannya | Diuji | Sama dengan Linux |
| Penyimpanan, riwayat, dan perbandingan scan | Diuji | Tes otomatis |
| Halaman Devices, Scan History, kartu Dashboard | Diuji | UI sama dengan Linux |
| Scan berkala (scan interval) | `Not Implemented` | sama |
| Discovery IPv6 | `Not Implemented` | sama |

| Acceptance criteria | Hasil |
|---|---|
| Dibandingkan dengan `nmap -sn` | Empat perbandingan berdampingan: semua host temuan `nmap` juga ditemukan. Selisihnya komputer sendiri dan perangkat tidur yang dilewatkan `nmap` |
| Standard di /24 di bawah 60 detik | 13-19 detik |
| Berhenti dalam 2 detik | 0,1 detik, database tetap utuh |
| Target publik ditolak | Ya, sebelum ada paket terkirim |
| Scan ulang tidak menggandakan | 4 scan, tetap 10 perangkat |

## Phase 4 - Network Topology Engine

Selesai dan digabung ke `on-dev` (PR #4 sampai #7).

| Fitur | Linux | Windows |
|---|---|---|
| Aturan edge, bukti, tingkat kepastian, bukti lama dan bertentangan | Diuji | Sama dengan Linux |
| Jalur ke Internet (traceroute) | Diuji di jaringan container; dan di jaringan rumah dengan dua router | Kompilasi dan tes dasar; belum diuji di mesin nyata |
| Perangkat di jaringan router lain | Diuji di jaringan container | Kompilasi dan tes dasar |
| SNMP v1, v2c, v3 (nama, peran, port, LLDP, CDP) | Diuji terhadap `snmpd` dan `lldpd`; CDP belum diuji | Kode sama; belum diuji di mesin nyata |
| LLDP di komputer ini | Lewat NetworkManager, hanya tes otomatis | `Unsupported` |
| Capture LLDP/CDP langsung | `Not Implemented` | `Not Implemented` |
| Credential storage | Diuji dengan gnome-keyring, dan tanpa keyring | Belum diuji di mesin nyata |
| Peta, empat mode, koneksi manual, posisi tersimpan | Diuji | UI sama dengan Linux |
| Ekspor PNG, SVG, JSON ke folder Downloads | Diuji | Belum diuji di mesin nyata |

| Acceptance criteria | Hasil |
|---|---|
| Setiap edge punya bukti dan confidence | Ya, tampil saat garis atau perangkat dipilih |
| Router tunggal, double NAT, switch SNMP, switch unmanaged | Tes otomatis, dan dilihat di aplikasi dengan jaringan container |
| Tanpa SNMP/LLDP tidak ada edge fisik Confirmed | Ya, dijaga oleh tes |
| SNMP terhadap agent sungguhan | v1, v2c, v3 (SHA-1 + AES-128, dan SHA-256) berhasil; password salah ditolak dengan pesan jelas |
| 300 node lancar | 304 node: median 28 ms per frame (sekitar 35 fps) saat digeser, build debug tanpa GPU |
| Ekspor | PNG, SVG, dan JSON tersimpan dan bisa dibuka |

## Phase 5 - Network Diagnostics

Selesai dan digabung ke `on-dev` (PR #8).

| Fitur | Linux | Windows |
|---|---|---|
| Connection check (letak masalah) | Diuji dengan tujuh kerusakan buatan di jaringan container | Kode sama; belum diuji di mesin nyata |
| Ping dengan grafik, min/rata-rata/maks, jitter, loss | Diuji | Kompilasi dan tes dasar |
| Traceroute (UDP, lalu ping) | Diuji | Ping saja, seperti `tracert`; belum diuji di mesin nyata |
| Tes DNS dengan server pembanding | Diuji | Kode sama |
| Speed test internet: server sendiri (ndt7 atau file) | Diuji dengan server ndt7 asli di container | Kode sama |
| Speed test internet: Measurement Lab | **Belum diuji ke server M-Lab**, karena hasilnya menerbitkan IP publik pengguna | Belum diuji |
| Speed test LAN dengan iperf3 | Diuji | Belum diuji |
| Riwayat tes (500 terakhir) | Diuji | Kode sama |

| Acceptance criteria | Hasil |
|---|---|
| Ping sebanding dengan `ping` | Jeda buatan 30±5 ms: aplikasi 30,0 ms, `ping` 30,5 ms |
| Traceroute sebanding dengan `traceroute` | Router dan tujuan yang sama. Hop pertama hanya dijawab ke aplikasi, yang berjalan lebih dulu |
| Packet loss dengan `tc netem` | Loss 20%, 300 ping: aplikasi kehilangan 66, `ping` 67; kernel membuang 136 paket dari keduanya |
| Speed test menampilkan sumber dan bisa dibatalkan | Ya. Batas 50/20 Mbit/s terukur 47,8/19,1 Mbit/s |
| iperf3 | Batas 20 Mbit/s terukur 19,0 Mbit/s. Jika tidak terpasang, tampil `Unsupported` |
| Tabel letak masalah | Tes otomatis, dan tujuh kerusakan buatan disimpulkan benar |

## Phase 6 - Real-time Monitoring

Selesai dan digabung ke `on-dev` (PR #9).

| Fitur | Linux | Windows |
|---|---|---|
| Pemantauan gateway, internet, DNS, interface, dan perangkat pilihan | Diuji di jaringan container | Kode sama; belum diuji di mesin nyata |
| Trafik komputer ini | Tampil di aplikasi; belum dibandingkan dengan alat lain | Kompilasi; belum diuji di mesin nyata |
| Putus, pulih, notifikasi, dan catatan gangguan | Diuji | Kode sama |
| Start, pause, resume, stop, mulai otomatis | Diuji | Kode sama |
| Nilai kesehatan dengan ambang yang bisa diatur | Diuji | Kode sama |
| Grafik 1 jam sampai 1 tahun | 1 jam diuji di aplikasi; rentang lain tes otomatis | Kode sama |
| Angka pemantauan di Dashboard dan detail perangkat | Dashboard diuji; grafik di detail perangkat belum dilihat di aplikasi | UI sama dengan Linux |

| Acceptance criteria | Hasil |
|---|---|
| Putus dan pulih dalam 3 interval | Interval 2 detik: internet, gateway, dan perangkat yang diputus terdeteksi dalam 0,2-1,6 detik, dan pulihnya dalam 0,3-1,0 detik |
| Pause/resume benar | Saat pause dan setelah stop tidak ada data baru; setelah resume data bertambah lagi |
| Memori | Aplikasi dipantau sekitar 41 menit, lalu dihentikan atas permintaan pengguna. Inti aplikasi tidak menunjukkan kenaikan berarti. Tampilan naik dari 182 ke 278 MB dalam 25 menit, lalu 167 MB di akhir |
| Retensi membatasi database | Tes otomatis. Di aplikasi: sekitar 0,7 MB setelah 41 menit dengan interval 2 detik |
| Angka Dashboard berasal dari backend | Ya; tanpa pemantauan tidak ada angka |

Kriteria awal "berjalan 24 jam" diganti pada 2027-01-01 atas keputusan pengguna: aplikasi hanya dipakai memantau beberapa
menit. Pemantauan 24 jam di aplikasi sungguhan **tidak diuji**; yang ada hanya simulasi 24 jam di tes otomatis.

## Phase 6B - Aktivitas internet per perangkat

Versi DNS sudah digabung ke `on-dev` (PR #10). Pembacaan trafik digabung di PR #11. Router gateway sebagai sumber digabung di PR #12. Versi yang menemukan dan mendengarkan semua router otomatis digabung di PR #13. Firewall otomatis dan tampilan saat router tidak mengirim data digabung di PR #14. Izin port 53 hanya untuk NetScope ada di `on-feature/dns-port-permission`.

| Fitur | Linux | Windows |
|---|---|---|
| Membaca kartu jaringan (port mirror) | Diuji di aplikasi dengan switch virtual; belum dengan switch fisik | `Unsupported`, butuh driver Npcap |
| Router gateway: IPFIX dan jawaban DNS | Diuji dengan RouterOS 7.24.8 asli di mesin virtual | Kode sama; belum diuji |
| Router gateway: NetFlow 5 dan 9 | Tes otomatis; belum dengan router asli | Kode sama; belum diuji |
| Router gateway: salinan paket (TZSP) | Diuji dengan RouterOS asli di mesin virtual | Kode sama; belum diuji |
| Aturan firewall otomatis | Diuji: DEB dengan ufw di Ubuntu 24.04, RPM dengan firewalld di Fedora 42 | NSIS dan MSI dipasang dan dicopot di CI |
| Port 53 lewat helper polkit | Diuji dengan polkit asli di container; aturan paket DEB diperiksa di CI | Tidak diperlukan |
| Total komputer sendiri saat router tidak mengirim data | Diuji di jaringan container | Kode sama; belum diuji |
| Router ditemukan otomatis, semua didengarkan | Diuji dengan dua router beruntun di jaringan container | Kode sama; belum diuji |
| Router gateway: total lewat UPnP | Diuji dengan RouterOS asli. Tenda di rumah menjawab, tetapi penghitungnya tidak berfungsi | Kode sama; belum diuji |
| Kecepatan saat ini, besar data, dan porsi per layanan dan perangkat | Diuji di aplikasi | UI sama dengan Linux |
| NetScope sebagai server DNS (UDP dan TCP) | Diuji di aplikasi, jaringan container | Kode sama; belum diuji di mesin nyata |
| AdGuard Home | Pembacaan diuji dengan server asli; belum lewat tampilan aplikasi | Kode sama |
| Pi-hole 6 | Pembacaan diuji dengan server asli; belum lewat tampilan aplikasi | Kode sama |
| Grafik, daftar layanan, dan log per perangkat | Diuji | UI sama dengan Linux |
| Filter perangkat, layanan, dan periode | Perangkat dan layanan diuji; periode tes otomatis | UI sama dengan Linux |
| Hapus otomatis dan hapus semua | Tes otomatis | Tes otomatis |

| Acceptance criteria | Hasil |
|---|---|
| Layanan per perangkat benar | Dua alamat, 67 permintaan: jumlah untuk kesembilan layanan dan situs sama persis dengan yang dikirim |
| Besar data benar | Selisih dengan penghitung kartu jaringan paling besar 0,3% (ARP dan multicast, yang memang tidak dihitung) |
| Layanan asli dikenali dari trafik | 7 dari 7 situs, dua di antaranya lewat HTTP/3 |
| Trafik dari router gateway benar | RouterOS asli, dua PC di balik NAT: 1.025.203 byte tercatat dari 1.024.152 byte isi uji (sisanya paket kontrol). Halaman web: selisih paling besar 3% |
| Total lewat UPnP benar | Sama persis dengan penghitung kartu router: 6.212.559 byte |
| Dua router beruntun dihitung satu kali | Salinan paket yang sama dari dua router tercatat satu kali |
| Tidak ada paket terlewat | 0 pada 3,67 Gbit/s (sekitar 328.000 paket per detik), kurang dari satu inti CPU |
| Tanpa root | Aplikasi tetap berjalan sebagai pengguna biasa; proses root selesai setelah soket dibuka |
| Cocok dengan server asli | Pi-hole 993 dari 993, AdGuard Home 1200 dari 1200 permintaan |
| Nama layanan saja | Nama host uji yang lengkap tidak ditemukan di folder data |
| Mati secara default | Ya, dan backend menolak mulai tanpa persetujuan |
| Terhapus otomatis | Tes otomatis |

## Perubahan arsitektur

- 2027-01-01: proposal awal.
- 2027-01-01 (Phase 2): gateway diambil dari routing table, bukan `netdev`, supaya kedua tampilan selalu sama.
- 2027-01-01 (Phase 2): DNS Linux dibaca dari systemd-resolved karena `netdev` hanya melihat stub `127.0.0.53`.
- 2027-01-01 (Phase 2): perubahan jaringan dideteksi dengan membaca ulang tiap 3 detik, sama di semua OS.
- 2027-01-01 (Phase 3): migration `0002` menambah penanda komputer ini dan tabel layanan perangkat.
- 2027-01-01 (Phase 3): tahap `Confirming` ditambahkan ke scan. Alasannya ada di `docs/NETWORK_DISCOVERY.md` bagian 1.
- 2027-01-01 (Phase 4): bukti disimpan per sumber di `topology_facts` (migration `0003`) dan edge diturunkan ulang darinya.
- 2027-01-01 (Phase 4): `dagre` tidak dipakai; tata letak pohon sendiri menyusun client dalam blok yang ringkas.
- 2027-01-01 (Phase 5): speed test memakai Measurement Lab, bukan Cloudflare. Alasannya ada di `docs/NETWORK_DISCOVERY.md` bagian 5.
- 2027-01-01 (Phase 5): pustaka TLS (AWS-LC) selalu dibangun ke dalam aplikasi (`.cargo/config.toml`), supaya hasil build tidak bergantung pada pustaka di komputer pembuat.
- 2027-01-01 (Phase 5): semua tes memakai satu `DiagnosticService`; satu tes berjalan dalam satu waktu.
- 2027-01-01 (Phase 6): migration `0004` menambah `monitored_devices`. Jaringan yang hanya dipantau juga disimpan, tetapi tidak tampil sebagai jaringan yang sudah di-scan.
- 2027-01-01 (Phase 6B): migration `0005` menambah `service_activity`. Aktivitas dijumlah per menit, bukan disimpan per permintaan.
- 2027-01-02 (Phase 6B): sumber utama menjadi pembacaan trafik pasif, karena menyetel DNS di tiap perangkat tidak praktis untuk jaringan besar. Migration `0006` menambah besar data.
- 2027-01-02 (Phase 6B): sumber utama menjadi router gateway terdekat, bukan kartu jaringan komputer ini. Migration `0007` memindahkan pengaturan lama.
- 2027-01-02 (Phase 6B): kolom alamat router dihapus. Router dicari dengan pelacakan jalur setiap Start, tanpa menyimpan hasilnya, karena jaringan lain bisa memakai alamat yang sama. Migration `0008` menghapus total salah yang sudah tercatat.
- 2027-01-02 (Phase 6B): installer Windows NSIS dipasang untuk semua pengguna, karena aturan firewall butuh hak administrator.
- 2027-01-02 (Phase 6B): port 53 dibuka oleh helper polkit dan hanya untuk NetScope. Mengubah batas port sistem dibatalkan, karena berlaku untuk semua program.

## Pengujian

- 2027-01-01: draf schema dijalankan di SQLite 3.53: schema termuat, cascade delete membersihkan data turunan,
  constraint menolak data tidak valid, query retensi memakai index.
- 2027-01-01 (Phase 1): tema diklik di aplikasi sungguhan (layar virtual) dan bertahan setelah restart. CI lulus di Ubuntu dan Windows.
- 2027-01-01 (Phase 2): hasil di CachyOS sama dengan `ip` untuk semua interface dan 16 dari 16 route. Alamat baru
  terdeteksi dalam 1,4 detik dan interface yang dihapus dalam 3 detik. Tanpa D-Bus, aplikasi tetap berjalan.
- 2027-01-01 (Phase 3): 70 tes Rust dan 22 tes UI. Scan dijalankan dari aplikasi sungguhan (layar virtual) di jaringan
  nyata. Port scan dan perangkat yang dimatikan diuji di jaringan container.
- 2027-01-01 (Phase 4): 104 tes Rust dan 36 tes UI. Dua switch `snmpd`/`lldpd`, dua router bertingkat, dan tiga client
  di jaringan container dipetakan benar oleh aplikasi sungguhan. Tabel port switch di lab berisi data uji. Password
  tidak ditemukan di database maupun berkas lain.
- 2027-01-01 (Phase 5): 129 tes Rust dan 45 tes UI. Semua tes dijalankan dari aplikasi sungguhan (layar virtual) di jaringan container
  dengan dua router. Di jaringan rumah hanya connection check dan ping yang dijalankan.
  Program pembanding: `crates/infrastructure/examples/diagnose.rs`.
- 2027-01-01 (Phase 6): 145 tes Rust dan 51 tes UI. Internet, gateway, dan satu perangkat diputus bergantian di jaringan
  container saat aplikasi sungguhan (layar virtual) memantau. Belum dijalankan di jaringan rumah.
- 2027-01-01 (Phase 6B): 171 tes Rust dan 55 tes UI. Program pembanding: `crates/infrastructure/examples/lookups.rs`.
  Belum dicoba dengan ponsel sungguhan atau di jaringan rumah.
- 2027-01-02 (Phase 6B): 189 tes Rust dan 58 tes UI, termasuk contoh paket resmi RFC 9001. Lab container: dua PC di switch virtual dengan
  port mirror. Belum dijalankan di jaringan rumah atau kantor.
- 2027-01-02 (Phase 6B, router gateway): 203 tes Rust dan 59 tes UI. Aplikasi sungguhan dijalankan di belakang RouterOS asli.
  Belum dijalankan di jaringan rumah atau kantor.
- 2027-01-02 (Phase 6B, semua router): 209 tes Rust dan 59 tes UI. Aplikasi sungguhan dijalankan di belakang dua router tiruan, router
  terdekat dengan penghitung rusak. Pembacaan dari RouterOS asli tidak diulang setelah perubahan ini.
- 2027-01-02 (Phase 6B, firewall): 211 tes Rust dan 61 tes UI. Dengan firewall aktif, data dari alamat privat masuk hanya setelah paket
  dipasang, alamat publik dan port lain tetap diblokir, dan semuanya kembali seperti semula setelah paket dicopot.
- 2027-01-02 (Phase 6B, port 53): 212 tes Rust dan 61 tes UI. Dengan polkit 128: terbuka tanpa kata sandi di sesi aktif, dan ditolak untuk
  program lain, alamat lain, serta sesi yang tidak aktif. Membaca kartu jaringan tetap butuh kata sandi.

## Bug yang sudah diperbaiki

- 2027-01-02 (Phase 6B): kecepatan tampil `0.0 kbit/s` padahal tidak diketahui, karena tidak ada router yang mengirim data.

- 2027-01-02 (Phase 6B): penghitung UPnP yang turun sedikit dianggap berputar, sehingga tercatat 4 GB palsu di jaringan rumah.
- 2027-01-02 (Phase 6B): ringkasan IPFIX yang datang sebelum template-nya hilang, dan catatan yang dikirim dua kali oleh RouterOS terhitung dobel.

- 2027-01-01 (Phase 6B): tes `charts_agree_at_every_resolution` kadang gagal tergantung jam, karena titik tepi grafik tidak penuh. Perhitungannya sendiri benar.

- 2027-01-01 (Phase 3): perangkat yang baru dimatikan tetap tampil Online jika scan diulang dalam 45 detik.

- 2027-01-01 (Phase 4): router utama di atas gateway tidak tampil sampai Update map ditekan. Sekarang otomatis.
- 2027-01-01 (Phase 4): router provider ber-IP privat tampil seperti router sendiri, dan garis melewati kotak perangkat lain. Sekarang jalur berhenti di router utama dan garis berjalan di sela kotak. Terbukti di jaringan rumah dengan dua router; 108 tes Rust dan 38 tes UI.
- 2027-01-01 (Phase 4): kotak "Local network" membuat perangkat terlihat menempel ke tempat berbeda. Sekarang perangkat langsung di bawah routernya, dan router tanpa nama menjadi "Router 2" dan seterusnya. Kotak yang digeser tidak bisa lagi menutupi kotak lain, dan klik biasa tidak lagi tercatat sebagai geseran. 110 tes Rust dan 39 tes UI.
- 2027-01-01 (Phase 4): nama di peta mengikuti jaringan masing-masing (`topology/names.rs`): router menurut tempatnya di jalur, perangkat lain menurut jenisnya. 111 tes Rust dan 39 tes UI.

## Bug terbuka

Belum ada.

## Keterbatasan

- Hub dan switch tanpa alamat IP tidak bisa ditemukan. Keberadaannya hanya bisa diperkirakan lewat SNMP atau ditambahkan manual.
- Router yang tidak menjawab traceroute tidak tampil. Perangkat di belakang router lain tidak punya MAC dan vendor.
- Batas antara router sendiri dan router provider hanya terbukti pada koneksi PPPoE. Pada koneksi lain hanya router pertama setelah gateway yang tampil, dan router lain disebut di catatan.
- Tes diagnostik hanya memakai IPv4. Speed test memakai rute utama sistem, bukan interface yang dipilih.
- Firewall selain ufw, firewalld, dan Windows Firewall (misalnya nftables buatan sendiri) tidak diatur otomatis. AppImage dan PKGBUILD menyusul di Phase 7.
- Hasil `make` meminta kata sandi administrator setiap kali mode DNS dinyalakan. Paket DEB/RPM tidak, di sesi yang aktif.
- Router rumahan hanya bisa memberi total lewat UPnP, dan sebagian penghitungnya tidak berfungsi. Perangkat dan layanannya tidak bisa diketahui dari router seperti itu.
- Dari NetFlow/IPFIX tanpa jawaban DNS, banyak layanan tampil `Unknown`. Perangkat dengan DNS terenkripsi juga begitu.
- Jawaban DNS dari MikroTik yang memakai kartu virtual `virtio` terpotong, jadi sebagian layanan bisa tampil `Unknown`.
- Port mirror hanya melihat yang sampai ke komputer ini. Di WiFi atau switch tanpa port mirror, itu hanya trafik komputer ini sendiri.
- Komputer yang membaca port mirror tetap perlu satu koneksi jaringan biasa, karena aktivitas disimpan per jaringan.
- Jika yang dicermin adalah sisi internet dari router, semua perangkat tampil sebagai satu alamat. Cermin sisi jaringan lokal.
- Layanan di balik VPN atau ECH tampil `Hidden`, dan koneksi yang sudah terbuka sebelum mulai bisa tampil `Unknown`.
- Aktivitas internet dari DNS hanya menghitung permintaan, bukan besar data. Daftar layanan perlu diperbarui jika layanan memakai nama host baru, dan server yang dipakai bersama (misalnya milik Facebook dan Instagram) bisa tercatat di layanan yang salah.
- Perangkat yang memakai NetScope sebagai satu-satunya DNS kehilangan internet saat aplikasi ditutup.
- AdGuard Home atau Pi-hole dengan sertifikat HTTPS buatan sendiri ditolak.
- Pemantauan hanya berjalan selama aplikasi terbuka. Trafik yang tampil hanya milik komputer ini, bukan perangkat lain.
- Nilai kesehatan memakai 60 pemeriksaan terakhir, jadi masih rendah beberapa saat setelah gangguan pulih.
- Ponsel yang tidur tidak menjawab ping dan bisa tercatat putus.
- Uji PPPoE di Windows belum dicoba di mesin nyata.
- Tanpa switch ber-SNMP atau LLDP, peta hanya logis: susunan kabel tidak diketahui.
- SNMP belum diuji dengan switch fisik.
- Switch yang memblokir ping bisa ditolak sementara (sampai sekitar semenit), karena identitasnya belum bisa dipastikan.
- Tabel ARP lewat SNMP dan DHCP server belum dipakai sebagai bukti.

- Perangkat yang tidur bisa terlewat oleh satu scan lalu tampil Offline sampai scan berikutnya.
- Di Windows, `SendARP` mungkin menjawab dari cache sehingga perangkat yang baru pergi masih tampil. Perlu diuji di mesin nyata.
- Ponsel dengan MAC acak tidak punya vendor, dan jenisnya sering `Unknown` karena buktinya kurang.
- SSID dan sinyal WiFi di Linux membutuhkan NetworkManager.
- Di dalam VM Windows, kartu jaringan bisa dianggap virtual sehingga harus dipilih manual.
- Nama versi Windows belum ditampilkan di halaman About.
- Lihat juga `docs/TOPOLOGY_ENGINE.md` bagian 4-5 dan `docs/NETWORK_DISCOVERY.md` bagian 3.

## Dokumen yang menyusul

Manual pengguna dan troubleshooting (Phase 8). `BUILD_LINUX.md` dan `BUILD_WINDOWS.md` dilengkapi di Phase 7.
