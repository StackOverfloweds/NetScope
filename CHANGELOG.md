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
- Jumlah perangkat di Dashboard.
- Target publik ditolak, dan rentang di atas /22 membutuhkan konfirmasi.
- Tema system/light/dark yang tersimpan.
- Halaman About, notifikasi, log harian, dan pesan error yang konsisten.
- Makefile: `make` membuild dan membuka aplikasi.
- CI untuk Linux dan Windows.
