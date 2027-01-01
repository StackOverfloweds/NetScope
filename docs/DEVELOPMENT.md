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
