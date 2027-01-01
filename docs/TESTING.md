# Pengujian

| Jenis | Lokasi | Cara menjalankan |
|---|---|---|
| Aturan domain dan use case | `crates/domain`, `crates/application` | `cargo test --workspace` |
| Database (SQLite sungguhan di folder sementara) | `crates/infrastructure/tests` | sama |
| Pembacaan OS | `crates/platform` (sebagian membaca OS tempat tes berjalan) | sama |
| UI, state, dan kontrak IPC | `src/**/*.test.ts(x)` | `npm run test` |
| Semua sekaligus | - | `make check` |

CI menjalankan semuanya di Ubuntu 22.04 dan Windows pada setiap PR, kecuali tes crate Tauri yang hanya
berjalan di Linux. Backend tiruan hanya ada di `src/test/` dan tidak ikut ke aplikasi.

## Membandingkan dengan alat OS

    cargo run -p netscope-platform --example network

Bandingkan hasilnya dengan `ip addr`, `ip route show table all`, dan `resolvectl dns` (Linux), atau
`ipconfig /all` dan `route print` (Windows).

Scan perangkat (hasil JSON, database sementara):

    cargo run -p netscope-infrastructure --example scan -- Standard
    nmap -sn -n 192.168.1.0/24

Ponsel yang tidur sering melewatkan satu percobaan, jadi jalankan `nmap` beberapa kali dan gabungkan hasilnya.
`nmap` tanpa root tidak memakai ARP dan menemukan lebih sedikit. Variabel `NETSCOPE_INTERFACE=eth0` memilih
interface, misalnya untuk menguji port scan di jaringan container.

Membaca satu perangkat lewat SNMP, untuk dibandingkan dengan `snmpwalk`:

    NETSCOPE_SNMP='{"version":"v2c","community":"..."}' cargo run -p netscope-infrastructure --example snmp -- 192.168.1.2

Memeriksa kompilasi kode Windows dari Linux:

    rustup target add x86_64-pc-windows-gnu
    cargo check -p netscope-platform --tests --target x86_64-pc-windows-gnu
