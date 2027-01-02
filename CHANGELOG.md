# Changelog

Format mengikuti [Keep a Changelog](https://keepachangelog.com/).

## [Unreleased]

### Added

- Fondasi aplikasi: workspace Rust berlapis, Tauri 2, React, dan 9 menu.
- SQLite dengan migration awal.
- Pembacaan interface, IP, gateway, DNS, DHCP, WiFi, dan routing table di Linux dan Windows, tanpa root.
- Pemilihan interface otomatis atau manual; VPN dan interface virtual tidak pernah dipilih otomatis.
- Perubahan jaringan tampil otomatis di Dashboard dan Network Discovery.
- Scan perangkat di jaringan lokal dengan ARP dan ping, tanpa root, lengkap dengan progres dan tombol Stop.
- Profil scan Gentle, Standard, Detailed, dan Custom. Hanya Detailed dan Custom yang bisa memeriksa port.
- Nama perangkat (DNS, mDNS, NetBIOS), vendor dari data IEEE bawaan, dan jenis perangkat beserta alasannya.
- Halaman Devices dengan pencarian, filter, detail, serta koreksi nama dan jenis.
- Halaman Scan History yang membandingkan hasil dengan scan sebelumnya.
- Peta topologi: setiap garis punya bukti dan tingkat kepastian, dalam empat mode tampilan.
- Jalur ke Internet lewat traceroute tanpa root, termasuk dugaan double NAT.
- Perangkat digambar langsung di bawah routernya, dan perangkat tanpa nama diberi nama menurut peran dan tempatnya (Main router, Router 2, Switch 1).
- Router provider tidak lagi digambar sebagai router sendiri, dan garis peta tidak lewat di belakang perangkat lain.
- Router utama di atas gateway tampil otomatis setelah scan, dan perangkat di jaringannya bisa dipindai dan dipetakan.
- SNMP v1, v2c, dan v3 untuk switch dan router yang dipilih pengguna; password hanya di credential storage OS.
- Koneksi yang ditambahkan sendiri, posisi kotak yang tersimpan, serta ekspor PNG, SVG, dan JSON.
- Halaman Diagnostics: connection check yang menunjukkan letak masalah, ping dengan grafik, traceroute, dan tes DNS.
- Speed test internet lewat Measurement Lab (dengan persetujuan) atau server sendiri, dan speed test LAN dengan iperf3.
- Riwayat tes, dan tombol Stop untuk semua tes.
- Halaman Internet Activity: layanan yang diakses tiap perangkat (YouTube, TikTok, WhatsApp, dan lainnya) dengan grafik dan log, dari server DNS bawaan, AdGuard Home, atau Pi-hole.
- Internet Activity melihat trafik semua perangkat dari semua router sendiri, yang ditemukan otomatis (NetFlow 5/9, IPFIX, salinan paket MikroTik, atau total lewat UPnP), atau dari port mirror switch: kecepatan saat ini, besar data, dan porsi tiap layanan dan perangkat.
- Izin port 53 untuk server DNS bawaan disiapkan otomatis di Linux oleh `make` dan paket DEB/RPM, dan dicabut saat dicopot.
- Aturan firewall dibuat otomatis oleh `make`, paket DEB/RPM, dan installer Windows, hanya untuk jaringan privat.
- Halaman Performance Monitoring: pemantauan gateway, internet, DNS, dan perangkat pilihan, dengan pause, grafik sampai 1 tahun, dan catatan gangguan.
- Nilai kesehatan jaringan dengan ambang yang bisa diatur, dan notifikasi saat koneksi putus atau pulih.
- Latency, packet loss, trafik komputer ini, dan nilai kesehatan di Dashboard.
- Jumlah perangkat di Dashboard.
- Target publik ditolak, dan rentang di atas /22 membutuhkan konfirmasi.
- Tema system/light/dark yang tersimpan.
- Halaman About, notifikasi, log harian, dan pesan error yang konsisten.
- Makefile: `make` membuild dan membuka aplikasi.
- CI untuk Linux dan Windows.
