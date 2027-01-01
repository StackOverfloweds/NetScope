# Strategi Discovery

Bagian 1-3 sudah dipakai sejak Phase 3, SNMP dan traceroute sejak Phase 4. IPv6 dan capture LLDP langsung belum ada. Bagian 4-5 masih rencana.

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

| Interface | Gateway | IP internet | DNS | Kesimpulan |
|---|---|---|---|---|
| Mati | - | - | - | Masalah di interface/kabel/WiFi komputer ini |
| Hidup | Gagal | Gagal | - | Masalah LAN atau gateway; dibedakan dengan menguji perangkat lokal lain |
| Hidup | Gagal | OK | OK | Gateway memblokir ping, bukan gangguan |
| Hidup | OK | Gagal | Gagal | Masalah koneksi internet/ISP |
| Hidup | OK | OK | Gagal | Masalah DNS; dibandingkan dengan resolver kedua |
| Hidup | OK | OK | OK | Normal, lalu nilai latency, jitter, dan loss |

## 5. Speed test

- **Internet:** server bisa dipilih: Cloudflare atau URL sendiri. Sumber, durasi, dan jumlah data
  ditampilkan. Hasil diberi keterangan bahwa ini bukan ukuran pasti kecepatan ISP. Tidak pernah berjalan otomatis.
  Syarat pemakaian endpoint Cloudflare harus diperiksa sebelum implementasi.
- **LAN:** `iperf3` bila terpasang, dengan server yang dijalankan pengguna. Jika tidak ada, tampil `Unsupported`.
- **Throughput di monitoring** adalah trafik interface komputer ini, atau port perangkat ber-SNMP.
  Ini bukan total trafik seluruh jaringan.
