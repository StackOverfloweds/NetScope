# Strategi Discovery

Bagian 1-3 sudah dipakai sejak Phase 3, SNMP dan traceroute sejak Phase 4. IPv6 dan capture LLDP langsung belum ada. Bagian 4-5 dipakai sejak Phase 5.

## 1. Metode scanning per OS

| Metode | Linux | Windows | Privilege |
|---|---|---|---|
| Neighbor/ARP sweep | Kirim UDP kecil ke tiap IP agar kernel melakukan ARP, lalu baca neighbor table via netlink | `SendARP` | Tidak perlu |
| ICMP echo | Socket ICMP DGRAM | `IcmpSendEcho2Ex` | Tidak perlu* |
| TCP connect | Tokio | Tokio | Tidak perlu |
| UDP discovery | mDNS, SSDP, NetBIOS | sama | Tidak perlu |
| Traceroute | UDP dengan TTL naik dan `IP_RECVERR` | `IcmpSendEcho2` dengan TTL | Tidak perlu |
| LLDP/CDP langsung | `AF_PACKET` lewat helper | Npcap yang dipasang pengguna; `pktmon` dievaluasi | **Perlu** |

\* Bergantung pada `net.ipv4.ping_group_range`. Di mesin pengembangan ini sudah terbuka untuk semua grup.
Distro yang menutupnya mendapat penjelasan di UI, dan scan tetap berjalan dengan ARP dan TCP.

ARP sweep menjadi metode utama di subnet lokal karena perangkat yang memblokir ping umumnya tetap
menjawab ARP. ARP tidak melewati router, jadi subnet lain hanya bisa dipindai dengan ICMP/TCP dan
tidak menghasilkan MAC.

**Status online** membutuhkan jawaban baru pada scan berjalan. Linux masih menyimpan perangkat yang sudah
pergi sebagai `REACHABLE` sampai sekitar 45 detik, jadi status itu saja tidak cukup. Yang dipakai adalah waktu
konfirmasi terakhir. Perangkat yang tidak menjawab ping ditunggu sampai kernel memeriksanya lagi, sehingga
scan yang diulang dalam waktu singkat bisa lebih lama (paling lama sekitar 54 detik sebelum tahap nama).

**IPv6:** subnet /64 tidak mungkin disapu. IPv6 nantinya ditemukan dari neighbor table, mDNS, dan ping multicast `ff02::1`.

## 2. Alur dan profil

Urutan: validasi target -> ARP/ICMP -> hostname (DNS, mDNS, NetBIOS) -> vendor OUI ->
port (jika diaktifkan) -> fingerprint -> simpan.

| Profil | Metode | Paralel | Rate | Port |
|---|---|---|---|---|
| Gentle | ARP, ICMP | 16 | 20/detik | Tidak ada |
| **Standard (default)** | ARP, ICMP, mDNS, SSDP, hostname | 64 | 100/detik | Tidak ada |
| Detailed | Standard + TCP connect | 128 | 300/detik | Sekitar 30 port umum, bisa diubah |

Timeout 1000 ms dan retry 1, semua bisa diubah. Dengan nilai ini, Standard di /24 selesai dalam
13-19 detik pada pengukuran Phase 3.

Interface virtual, VPN, dan Docker ditampilkan tetapi tidak dipilih otomatis.

## 3. Mendeteksi jenis perangkat

Setiap indikator memberi skor. Kategori dipakai jika skor cukup **dan** berasal dari minimal dua jenis
indikator, atau satu sumber eksplisit (SNMP, LLDP). Jika tidak, hasilnya `Unknown`. Bukti ditampilkan
di UI dan pengguna bisa mengoreksi kategori secara manual.

Perangkat dikenali kembali lewat MAC, atau lewat IP bila MAC tidak diketahui. Jaringan dikenali lewat CIDR dan
MAC gateway, jadi dua jaringan dengan rentang IP yang sama tidak tercampur. Scan yang lebih sederhana tidak
menghapus nama, jenis, atau port yang sudah diketahui. Perangkat hanya ditandai Offline oleh scan yang selesai.

Nama dari DNS hanya ditanyakan ke server di jaringan lokal, supaya daftar alamat tidak terkirim ke luar.
Vendor diambil dari `crates/infrastructure/data/oui.tsv`, yang diperbarui dengan `scripts/update-oui.py`.

| Jenis | Bukti eksplisit | Bukti pendukung |
|---|---|---|
| Gateway | Next-hop default route di routing table | - |
| Router | SNMP `ipForwarding=1`, LLDP capability Router, muncul sebagai hop traceroute | UPnP InternetGatewayDevice, port DNS + HTTP, vendor jaringan |
| Switch | SNMP BRIDGE-MIB dengan banyak port, LLDP capability Bridge | sysDescr, vendor, port admin |
| Access point | LLDP capability WLAN AP, SNMP IEEE802dot11-MIB | MAC mirip BSSID yang sedang dipakai, mDNS/SSDP vendor AP, sysDescr |
| Server | - | Gabungan layanan (SSH, HTTP, DB, SMB), hostname |
| Printer | SNMP Printer-MIB, mDNS `_ipp`/`_printer` | Port 9100, 631 |
| Kamera | ONVIF WS-Discovery | RTSP 554, vendor |
| Smartphone/laptop/desktop | - | Layanan mDNS, hostname, MAC acak, vendor |

"Gateway" adalah peran: perangkat gateway biasanya juga router, dan UI menampilkan keduanya.

**Keterbatasan:**

- Switch unmanaged tidak punya IP dan tidak menjawab apa pun, jadi **tidak bisa ditemukan langsung**.
- Access point tanpa SNMP/LLDP sering tampak seperti host biasa.
- Ponsel dengan MAC acak tidak punya vendor dan bisa muncul sebagai perangkat baru.
- Sistem operasi hanya ditampilkan bila ada bukti seperti banner, mDNS, atau SNMP. TTL hanya petunjuk lemah.

## 4. Menentukan letak masalah

Connection check menjalankan langkah berikut dan berhenti menebak bila buktinya tidak ada
(`locate` di `crates/domain/src/diagnostics.rs`). Internet dianggap hidup jika 1.1.1.1 atau 8.8.8.8
menjawab ping, atau menerima koneksi di port 443 bila ping diblokir.

| Interface | Gateway | Internet | DNS | Pembanding | Kesimpulan |
|---|---|---|---|---|---|
| Mati | - | - | - | - | Komputer ini: kabel, WiFi, atau alamat IP |
| Hidup | Gagal | Gagal | - | Perangkat lokal lain menjawab | Gateway |
| Hidup | Gagal | Gagal | - | Tidak ada yang menjawab | Jaringan lokal atau gateway |
| Hidup | Gagal | OK | OK | - | Normal; gateway hanya tidak menjawab ping |
| Hidup | OK | Gagal | - | - | Koneksi internet |
| Hidup | OK | OK | Gagal | DNS publik menjawab | Server DNS jaringan ini |
| Hidup | OK | OK | Gagal | DNS publik juga gagal | DNS diblokir |
| Hidup | OK | OK | OK | - | Normal |

Pemantauan terus-menerus dan nilai kesehatan ada di bagian 6.

**Traceroute** memakai UDP seperti `traceroute` di Linux, lalu ping untuk hop yang diam. Windows memakai
ping seperti `tracert`. Berhenti setelah delapan hop berturut-turut tanpa jawaban.

## 5. Speed test

- **Internet:** tidak pernah berjalan otomatis, selalu menampilkan sumber dan jumlah data, dan diberi
  keterangan bahwa hasilnya bukan ukuran pasti kecepatan ISP.
  - **Measurement Lab** (protokol ndt7, server terdekat). M-Lab menerbitkan hasil beserta IP publik, jadi
    pengguna harus menyetujuinya sebelum setiap tes. Batasnya 40 tes per hari.
  - **Server sendiri:** `wss://` atau `ws://` untuk server ndt7, `https://` atau `http://` untuk file besar (download saja).
  - Cloudflare tidak dipakai: endpoint pengukurannya membutuhkan token pelanggan dari backend sendiri.
- **LAN:** `iperf3` bila terpasang, dengan `iperf3 -s` yang dijalankan pengguna di perangkat lain. Hanya alamat
  privat yang diterima. Jika tidak terpasang, tampil `Unsupported`.
- **Throughput di monitoring** adalah trafik interface komputer ini, atau port perangkat ber-SNMP.
  Ini bukan total trafik seluruh jaringan.

## 6. Pemantauan

Berjalan selama aplikasi terbuka, tiap 2 detik sampai 1 jam (default 5 detik).

- **Yang diperiksa:** interface, gateway, internet (1.1.1.1, lalu 8.8.8.8 atau port 443), server DNS, dan maksimal 50 perangkat
  yang dipilih pengguna.
- **Putus:** dua pemeriksaan berturut-turut gagal. Ping yang hilang diulang dua kali, jadi satu paket hilang hanya dihitung sebagai loss.
- **Gateway yang tidak menjawab ping** tetap dianggap hidup selama internet bisa dicapai.
- **Interface terputus:** keadaan perangkat di belakangnya menjadi `Unknown`, bukan putus.

**Nilai kesehatan** adalah nilai terendah dari ketersediaan, latency, jitter, packet loss, dan (opsional) hasil speed test
24 jam terakhir dibanding kecepatan yang dijanjikan provider. Semua ambang bisa diubah di Settings.
Nilai memakai 60 pemeriksaan terakhir, jadi gangguan masih terlihat beberapa menit setelah pulih.

## 7. Aktivitas internet per perangkat

### Dari router sendiri (utama)

Saat Start, NetScope melacak jalur ke internet seperti di topologi, lalu mendengarkan semua router sendiri di jalur itu. Pengguna tidak perlu
mengisi alamat. Semua cara didengarkan sekaligus. Dua router beruntun melihat trafik yang sama, jadi hanya satu yang dihitung: untuk rincian
router terdekat yang mengirimnya, untuk total router terakhir (router utama). Setelannya satu kali di router, dan perintahnya tampil di aplikasi.

| Yang dikirim router | Yang terlihat | Port |
|---|---|---|
| NetFlow 5/9 atau IPFIX | Besar data per perangkat. Layanan dari alamat server (reverse DNS), jadi banyak yang `Unknown` | UDP 2055 |
| NetFlow/IPFIX ditambah salinan jawaban DNS (MikroTik) | Besar data per perangkat dan per layanan, dengan beban router yang kecil | UDP 2055 dan 37008 |
| Salinan semua paket (MikroTik, TZSP) | Semua, langsung saat itu juga. FastTrack mati selama berjalan, dan salinan yang tidak muat membuat angkanya terlalu kecil | UDP 37008 |
| UPnP (router rumahan) | Hanya total koneksi internet | - |

- Ringkasan tiba sesudah trafiknya, jadi dihitung merata selama lama koneksinya (paling lama 1 menit), dan yang tampil adalah rata-rata 1 menit.
- Di balik NAT, perangkat dikenali dari alamat dalam yang ikut dikirim IPFIX. Ringkasan tanpa alamat dalam tidak dihitung.
- Ringkasan yang datang sebelum template-nya disimpan dulu. Ringkasan yang dikirim dua kali dihitung satu kali.
- Total dari UPnP hanya dicatat selama tidak ada rincian. Di awal, total ditahan 15 detik supaya tidak terhitung dua kali.
- Sebagian router rumahan menjawab UPnP dengan angka yang tidak berhubungan dengan trafik. Total baru dipercaya setelah penghitung upload bergerak.
- Tanpa router yang mengirim rincian, trafik perangkat lain tidak bisa dilihat: datanya langsung ke router dan tidak lewat komputer ini.
- Selama tidak ada router yang mengirim data, kecepatan jaringan tampil `Unknown`, bukan nol. Yang tampil hanya total kartu jaringan komputer
  ini, termasuk trafik lokalnya, dan tidak dicatat sebagai aktivitas. Halaman itu juga menawarkan pindah ke NetScope sebagai server DNS.
- sFlow dan sampling pada NetFlow 9/IPFIX belum didukung.

### Dari port mirror

NetScope membaca salinan trafik di kartu jaringan komputer ini, seperti Wireshark. Port mirror (SPAN) di switch harus menyalin port router.
Kartu itu boleh tanpa alamat IP. Di WiFi atau switch tanpa port mirror, hanya trafik komputer ini yang terlihat.

Dari salinan paket, nama layanan dicari dengan urutan ini (`crates/infrastructure/src/capture/`):

1. Port atau protokol yang sudah pasti (DNS, VPN, remote desktop), atau tujuan di jaringan sendiri (`Local network`).
2. Nama server di awal koneksi: TLS, QUIC (HTTP/3, kuncinya memang publik menurut RFC 9001), atau HTTP biasa.
3. Nama yang baru ditanyakan perangkat itu ke DNS untuk alamat tersebut.
4. Selain itu `Unknown`, misalnya koneksi yang sudah terbuka sebelum NetScope mulai.

Besar data dihitung dari panjang paket IP di kedua arah. Paket yang tersalin dua kali dihitung satu kali. Alamat IPv6 digabung dengan
IPv4 perangkat yang sama lewat MAC. Paket yang datang terlalu cepat untuk dibaca dihitung dan ditampilkan sebagai peringatan.

### Membaca DNS (pilihan lain)

Sebelum membuka layanan, perangkat menanyakan alamatnya ke server DNS. NetScope menghitung permintaan itu.

| Sumber | Cara kerja |
|---|---|
| NetScope sebagai server DNS | Mendengarkan di port 53 pada alamat komputer ini, hanya melayani jaringan sendiri, dan meneruskan permintaan ke DNS yang sudah dipakai jaringan |
| AdGuard Home | Membaca query log lewat API tiap 3 detik |
| Pi-hole 6 | Membaca daftar query lewat API tiap 3 detik |

- **Layanan** dikenali dari akhiran nama host (`crates/domain/src/activity/services.rs`). Yang tidak dikenal tampil `Unknown`
  dengan nama situsnya saja, tanpa subdomain.
- **Satu permintaan** IPv4 dan IPv6 untuk nama yang sama dalam 2 detik dihitung satu kali. Permintaan yang diblokir tidak dihitung.
- **Log:** permintaan ke layanan yang sama dengan jeda sampai 10 menit digabung menjadi satu baris.
- **Yang tidak terlihat:** besar data per layanan (hanya dari DNS), isi yang dibuka, browser yang dipakai, dan apa pun lewat VPN atau DNS terenkripsi.
  Perangkat menyimpan alamat sementara, jadi menonton lama bisa hanya menghasilkan sedikit permintaan.
