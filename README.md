# NetScope

Aplikasi desktop (Windows dan Linux) untuk network discovery, pemetaan topologi,
diagnostik, dan monitoring jaringan. Core memakai Rust + Tauri 2, UI memakai React + TypeScript.

> **Status: Phase 6B.** Aplikasi membaca jaringan yang terhubung, menemukan perangkat, memetakan hubungannya,
> mencari letak gangguan, memantau koneksi, dan menampilkan layanan yang diakses tiap perangkat beserta besar datanya.

## Mencoba aplikasi (Linux)

Pasang [kebutuhan sistem](docs/BUILD_LINUX.md), lalu:

    make

Build pertama butuh beberapa menit; berikutnya jauh lebih cepat. `make help` menampilkan perintah lain.

Di Linux, `make` meminta kata sandi administrator satu kali untuk mengizinkan data dari router dan perangkat jaringan privat lewat firewall
(ufw atau firewalld), dan supaya NetScope boleh menjadi server DNS (port 53). Paket DEB, RPM, dan installer Windows melakukannya saat pemasangan, dan menghapusnya lagi saat dicopot.

Gunakan hanya pada jaringan milik sendiri atau yang Anda punya izin untuk mengujinya.

| Dokumen | Isi |
|---|---|
| [list_pekerjaan.md](list_pekerjaan.md) | Sumber utama status pekerjaan |
| [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) | Kebutuhan, arsitektur, library, struktur direktori, database |
| [docs/NETWORK_DISCOVERY.md](docs/NETWORK_DISCOVERY.md) | Strategi scanning Windows/Linux, identifikasi perangkat, diagnosis |
| [docs/TOPOLOGY_ENGINE.md](docs/TOPOLOGY_ENGINE.md) | Bukti, tingkat kepastian, dan batasan topologi |
| [docs/SECURITY.md](docs/SECURITY.md) | Privilege, batas aman scanning, credential, audit |
| [docs/DEVELOPMENT.md](docs/DEVELOPMENT.md) | Git flow dan panduan pengembangan |
| [docs/ROADMAP.md](docs/ROADMAP.md) | Phase 1-8 dan acceptance criteria |
| [docs/BUILD_LINUX.md](docs/BUILD_LINUX.md), [docs/BUILD_WINDOWS.md](docs/BUILD_WINDOWS.md) | Cara build |
| [docs/TESTING.md](docs/TESTING.md) | Cara pengujian |
| [CHANGELOG.md](CHANGELOG.md) | Riwayat perubahan |
