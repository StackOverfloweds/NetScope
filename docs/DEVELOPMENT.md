# Panduan Pengembangan

## Git flow

    main  <-  staging  <-  on-dev  <-  on-feature/<nama-fitur>

| Branch | Isi | Dibuat dari | Digabung ke |
|---|---|---|---|
| `main` | Versi rilis yang stabil | - | - |
| `staging` | Uji akhir sebelum rilis | `main` | `main` |
| `on-dev` | Gabungan fitur yang sudah selesai | `staging` | `staging` |
| `on-feature/<nama>` | Satu fitur atau perbaikan | `on-dev` | `on-dev` |

- Tidak ada commit langsung ke `main`, `staging`, atau `on-dev` selain commit awal. Gabung lewat PR.
- Tes dan build harus lulus sebelum digabung ke `on-dev`.
- Gabung ke `staging` dan `main` hanya setelah disetujui pemilik proyek.
- Setiap perubahan memperbarui `list_pekerjaan.md`.

## Kebutuhan

- Rust stable 1.100+ (`rustup`), Node.js 22.22+
- Pustaka sistem: lihat [BUILD_LINUX.md](BUILD_LINUX.md) atau [BUILD_WINDOWS.md](BUILD_WINDOWS.md)

## Perintah

Di Linux, `make` membuild dan membuka aplikasi, `make dev` untuk pengembangan, dan `make check`
menjalankan semua pemeriksaan. Perintah aslinya:

| Tujuan | Perintah |
|---|---|
| Pasang dependency UI | `npm ci` |
| Jalankan aplikasi (mode pengembangan) | `npm run tauri dev` |
| Tes UI, lint, build UI | `npm run test`, `npm run lint`, `npm run build` |
| Tes Rust | `cargo test --workspace` |
| Lint Rust | `cargo clippy --workspace --all-targets -- -D warnings` |
| Format Rust | `cargo fmt --all` |

Jalankan `npm run build` sekali sebelum perintah `cargo` pertama, karena Tauri memerlukan folder `dist/`.

## Menambah command atau event

1. Tulis logika di `crates/application`, dan implementasi I/O di `platform` atau `infrastructure`.
2. Tambahkan command tipis di `src-tauri/src/commands.rs`, lalu daftarkan di `ipc()` pada `src-tauri/src/lib.rs`.
3. Jalankan `cargo test -p netscope` untuk memperbarui `src/types/bindings.ts`, lalu commit hasilnya.
4. Panggil lewat `src/services/`, bukan langsung dari komponen.

## Database

Migration ada di `crates/infrastructure/migrations/` dan berjalan saat aplikasi dibuka.
Migration yang sudah digabung tidak boleh diubah; tambahkan file baru.

Lokasi data: `~/.local/share/io.github.stackoverfloweds.netscope` (Linux),
`%APPDATA%\io.github.stackoverfloweds.netscope` (Windows). Lokasi persisnya tampil di halaman About.

Tingkat log diatur dengan variabel `NETSCOPE_LOG`, misalnya `NETSCOPE_LOG=debug`.
