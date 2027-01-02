# Keamanan dan Privilege (proposal)

## 1. Privilege

Aplikasi utama **tidak pernah** berjalan sebagai root atau Administrator. Modul A, B, D, E, dan SNMP
bekerja dengan hak pengguna biasa. Hanya membaca kartu jaringan yang butuh hak tambahan.

**Membaca trafik (Linux).** NetScope menjalankan dirinya lewat `pkexec` hanya untuk membuka satu soket pada kartu yang dipilih. Soket itu
diserahkan ke aplikasi, lalu proses root langsung selesai. Program yang dijalankan sebagai root adalah berkas NetScope itu sendiri, jadi
pasang di tempat yang hanya bisa diubah root (paket DEB/RPM melakukannya). Di Windows `Unsupported` untuk saat ini. Sumber router gateway
tidak butuh hak tambahan di OS mana pun.

**Capture LLDP/CDP langsung** belum dibuat; rencananya:

| OS | Cara | Catatan |
|---|---|---|
| Linux DEB/RPM/Arch | Helper kecil dengan `cap_net_raw`, hanya untuk grup tertentu | Tanpa root penuh |
| Linux AppImage | `pkexec` saat diminta | AppImage tidak bisa membawa file capability |
| Flatpak | Tidak didukung, tampil `Unsupported` | Dibatasi sandbox |
| Windows | Npcap yang dipasang pengguna sendiri | Lisensi gratis Npcap tidak mengizinkan redistribusi, jadi tidak dibundel |

Helper hanya menerima nama interface dan durasi, memakai filter tetap LLDP/CDP, dan hanya
mengembalikan frame tersebut. Capture langsung bersifat opsional; LLDP lewat SNMP tidak membutuhkannya.

## 2. Batas aman scanning

- Default hanya subnet interface yang dipilih pengguna. Scan pertama selalu dimulai pengguna.
- IP publik ditolak untuk discovery dan port scan. Ping dan traceroute ke satu host publik diizinkan.
- Target lebih besar dari /22 butuh konfirmasi; lebih besar dari /16 ditolak.
- Validasi dilakukan di Rust, bukan hanya di UI.
- Rate limit global, daftar pengecualian, dan pembatalan kapan saja.
- Tidak ada exploit, brute force, tebakan community string, atau SNMP SET.

**Jaringan rumah sakit:** sebagian perangkat medis dan industri bisa terganggu oleh port scan. Gunakan
profil Gentle, isi daftar pengecualian, dan minta persetujuan pengelola jaringan. Aplikasi menampilkan
peringatan ini saat profil Detailed dipilih.

## 3. Data dan credential

- Community string dan credential SNMPv3 hanya di Windows Credential Manager atau Secret Service. SQLite menyimpan referensi.
- Jika credential storage tidak tersedia, rahasia hanya disimpan di memori selama sesi.
- Sebelum password SNMP dikirim, alamat MAC perangkat diperiksa dengan ARP. Jika berbeda atau tidak menjawab, password tidak dikirim.
- SNMP v1/v2c mengirim community tanpa enkripsi. UI menyarankan v3.
- Tipe rahasia tidak bisa tercetak ke log.
- Semua data tersimpan lokal, tanpa telemetry. Lookup vendor memakai database bawaan, jadi MAC tidak dikirim keluar.
- Alamat server speed test disimpan di riwayat tanpa password, token, dan query.
- Data hanya keluar saat pengguna memulai tes: ping dan DNS ke 1.1.1.1 atau 8.8.8.8, dan speed test ke server yang dipilih.
  Pemantauan juga memeriksa 1.1.1.1 atau 8.8.8.8 selama berjalan; ini bisa dimatikan di Settings.
  Measurement Lab menerbitkan IP publik, jadi membutuhkan persetujuan sebelum setiap tes.
- Audit log mencatat scan, target, perubahan pengaturan, dan pemakaian credential (tanpa isinya).

## 4. Aplikasi

- Permission Tauri minimal dan CSP ketat, tanpa konten jarak jauh di WebView.
- Hostname, banner, mDNS, dan SNMP dianggap input tidak tepercaya: panjang dibatasi dan hanya dirender sebagai teks.
- `iperf3` dijalankan dengan argumen terpisah, tanpa shell, dan hanya ke alamat IPv4.
- CI menjalankan audit dependency Rust dan npm.

## Aktivitas internet per perangkat

- Mati secara default, dan tidak pernah mulai sendiri. Backend menolak mulai sebelum pengguna menyatakan bahwa ia mengelola
  jaringan ini dan pemakainya sudah tahu.
- Tanpa ARP spoofing dan tanpa membuka HTTPS. Hanya trafik yang memang dikirim ke komputer ini, atau permintaan DNS, yang dibaca.
- Isi paket hanya lewat di memori dan tidak pernah disimpan. Awal koneksi disimpan di memori paling lama beberapa detik, sampai namanya ketemu.
- UPnP hanya dipakai untuk membaca penghitung di router sendiri, yaitu router di jalur internet sebelum jaringan provider. Alamat lain yang disebut dalam jawabannya ditolak, dan tidak ada yang diubah di router.
- Untuk ringkasan tanpa nama, NetScope menanyakan nama alamat server publik ke DNS jaringan ini.
- Salinan TZSP dan NetFlow/IPFIX tidak terenkripsi dan tidak punya kata sandi. NetScope hanya menerima dari alamat router sendiri, tetapi alamat pengirim UDP
  bisa dipalsukan oleh perangkat di jaringan yang sama. Kirim salinan lewat jaringan pengelola jika ada.
- Nama host lengkap tidak disimpan dan tidak ditulis ke log; hanya nama layanan atau situs, per menit.
- Data hanya di database lokal dan terhapus otomatis, juga saat fitur ini mati.
- Server DNS bawaan hanya menjawab jaringan komputer ini, jadi tidak menjadi resolver terbuka.
  Batas permintaan dan koneksi berlaku per perangkat, dan tabelnya paling banyak 500.000 baris, jadi satu perangkat yang
  membanjiri permintaan tidak menghalangi atau menyembunyikan perangkat lain.
- **Firewall:** pemasangan (atau `make`) mengizinkan UDP 53, 2055, 37008 dan TCP 53, hanya dari `10.0.0.0/8`, `172.16.0.0/12`, dan
  `192.168.0.0/16`. Alamat publik tetap diblokir, dan firewall tidak pernah dinyalakan atau dimatikan. Di Linux aturannya berlaku untuk port,
  jadi program lain di port itu juga terjangkau; di Windows hanya untuk `netscope.exe`. Di jaringan publik dengan alamat privat (misalnya
  WiFi kafe), port ini juga terjangkau, tetapi NetScope hanya mendengarkan setelah Start ditekan. Mencabutnya: copot paketnya, atau
  jalankan `firewall.sh remove` sebagai root.
- **Port 53 di Linux:** program biasa tidak boleh menjadi server DNS. NetScope meminta helper kecil (lewat polkit) membuka port 53 saja, lalu
  menerima socket-nya. NetScope tetap berjalan tanpa hak administrator, dan batas port untuk program lain tidak berubah.
  - Paket DEB/RPM memasang aturan polkit, sehingga pengguna yang sedang duduk di komputer itu tidak ditanya kata sandi. Sesi lain
    (misalnya SSH) tetap butuh administrator. Hasil `make` meminta kata sandi setiap kali mode DNS dinyalakan.
  - Helper menolak jika yang meminta bukan NetScope. Ini bukan perlindungan penuh: program jahat yang sudah berjalan sebagai pengguna yang
    sama bisa menyusup ke proses NetScope, tetapi yang bisa didapat hanya port 53.
- Password AdGuard Home dan Pi-hole ada di OS credential storage, terikat pada alamatnya, dan pengalihan alamat ditolak. Lewat
  `http://`, password terbaca oleh siapa pun yang menyadap jaringan; pakai `https://` jika tersedia.
