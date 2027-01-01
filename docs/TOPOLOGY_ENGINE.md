# Topology Engine

## 1. Cara kerja

    adapter (satu per metode) -> bukti -> gabungkan identitas perangkat -> bangun edge -> tentukan confidence

Bukti disimpan di tabel `topology_facts`, dikelompokkan per sumber. Peta selalu dibangun ulang dari bukti itu,
jadi satu sumber yang gagal tidak menghapus temuan sumber lain.

Adapter hanya melaporkan bukti dan tidak membuat edge. Aturan edge ada di `crates/domain`, sehingga bisa
diuji tanpa jaringan.

| Adapter | Yang dibuktikan | Syarat |
|---|---|---|
| ARP/neighbor | Perangkat berada di segmen L2 yang sama | Subnet lokal |
| Routing table | Gateway komputer ini | - |
| Traceroute | Urutan router (L3) | Hop menjawab |
| LLDP lewat NetworkManager (Linux) | Sama dengan LLDP langsung, tanpa root | NetworkManager dengan LLDP aktif |
| LLDP/CDP langsung | Switch dan port tempat komputer ini tercolok | `Not Implemented`: butuh privilege tambahan |
| SNMP LLDP-MIB / CDP-MIB | Tetangga setiap switch/router | SNMP aktif dan credential |
| SNMP BRIDGE/Q-BRIDGE-MIB | MAC yang terlihat di tiap port switch | SNMP aktif dan credential |
| SNMP ARP table | Perangkat di subnet lain | `Not Implemented` |
| mDNS / SSDP | Identitas dan peran | Perangkat mengiklankan diri |
| WiFi association | BSSID yang dipakai komputer ini | Terhubung WiFi |
| DHCP | DHCP server komputer ini | `Not Implemented` |

## 2. Tingkat kepastian

| Level | Aturan |
|---|---|
| Confirmed | Ada pernyataan eksplisit: LLDP, CDP, atau SNMP neighbor |
| Strong | Pengamatan langsung (jawaban ARP di segmen ini, hop traceroute yang berurutan, koneksi WiFi), atau FDB menunjukkan satu MAC saja di sebuah port tanpa neighbor lain |
| Weak | Satu bukti tidak langsung, misalnya hanya default route ke Internet, atau beberapa MAC di satu port |
| Unknown | Bukti terlalu lama atau terlalu bertentangan |

- Edge yang tidak terverifikasi ulang turun satu level setelah jangka waktu yang bisa diatur, dan `last_verified` ditampilkan.
- Bukti yang bertentangan menurunkan level dan ditampilkan.
- IP berurutan, vendor sama, atau latency rendah **tidak pernah** menjadi dasar edge.
- Koreksi manual disimpan sebagai bukti `user`, dengan tampilan berbeda.

## 3. Perangkat tanpa jalur fisik yang diketahui

Tanpa SNMP/LLDP, yang diketahui hanya bahwa perangkat berada di satu jaringan. Perangkat itu digambar di bawah
router jaringannya dengan garis abu-abu "Same local network". Garis ini bukan klaim kabel: `is_physical` bernilai
false, buktinya ARP, dan catatan di atas peta menyebut bahwa switch atau access point di antaranya tidak diketahui:

    Internet -- Main router -- Router 2 -- laptop
                                       |-- printer

Perangkat tanpa nama diberi nama dari peran dan tempatnya, dihitung ulang setiap peta dibuat:

- Nama dari pengguna, hostname, atau SNMP selalu dipakai lebih dulu.
- Router di jalur ke Internet dinomori dari sisi Internet: `Router 1`, `Router 2`. Yang pertama menjadi
  `Main router` bila terbukti terhubung ke provider (PPPoE). Router lain melanjutkan nomornya.
- Jenis lain memakai `Switch 1`, `Printer 1`, dan seterusnya menurut urutan ditemukan. Bila hanya satu, tanpa nomor.
- Perangkat yang jenisnya belum diketahui tetap memakai alamat IP.

Node jaringan
(`segment`) hanya dipakai bila jaringan itu tidak punya router yang diketahui.

Jika FDB menunjukkan banyak MAC di satu port tanpa neighbor LLDP, dibuat satu `Unknown Network Device`
sebagai perkiraan switch/AP di port itu, dengan level Weak.

## 4. Yang akan terlihat pada contoh jaringan rumah

| Bagian | Secondary router mode AP/bridge | Secondary router mode NAT |
|---|---|---|
| Internet, main router | Terlihat | Terlihat |
| ISP modem/ONT | Mode router: terlihat lewat traceroute. Mode bridge: tidak terlihat | sama |
| Secondary router | Terlihat bila punya IP; peran AP perlu bukti tambahan | Terlihat sebagai satu perangkat |
| Client WiFi di belakangnya | Terlihat, tetapi menempel ke AP mana tidak diketahui tanpa SNMP | **Tidak terlihat** dari jaringan utama |

Jika NetScope dijalankan dari belakang secondary router NAT, traceroute bisa memperlihatkan dua router
berurutan, tetapi perangkat di LAN utama tidak bisa ditemukan dengan ARP.

## 5. Batasan umum

- Banyak router rumahan tidak mendukung SNMP maupun LLDP. Di sana peta bersifat **logis**, bukan fisik.
- Komputer yang hanya memakai WiFi umumnya tidak menerima LLDP/CDP dari switch.
- Router dengan isolasi client menyembunyikan perangkat WiFi lain.
- VLAN dan firewall membatasi apa yang terlihat. Hasil selalu dari sudut pandang komputer ini.
- Hop traceroute bisa tersembunyi, dan jalur pergi bisa berbeda dengan jalur pulang.

- LLDP di Linux hanya terbaca jika `connection.lldp` aktif di NetworkManager. Di Windows `Unsupported`; gunakan SNMP.

## 6. Traceroute dan SNMP

- Traceroute mengirim paling banyak 20 paket ke `1.1.1.1`, termasuk uji PPPoE, dan berhenti di router publik pertama. Peta
  memperbarui diri sekali setelah setiap scan. Traceroute bisa dimatikan di halaman peta, dan pilihannya disimpan.
- Router yang terhubung ke provider dikenali dari PPPoE: paket 1500 byte ditolak di router itu, paket 1492 byte
  lolos. Router itu diberi nama "Main router". Router sesudahnya milik provider, jadi tidak digambar sebagai
  kotak, tetapi alamatnya tercatat di bukti garis ke Internet.
- Tanpa PPPoE tidak ada bukti batasnya. Peta hanya menampilkan router pertama setelah gateway, menyebut router
  lain di catatan, dan menampilkannya bila jaringannya pernah dipindai.
- Router pertama setelah gateway biasanya router utama. Jaringannya bisa dipindai lewat tautan di detail router.
  Pemindaian ini tidak otomatis, karena jaringan itu bisa saja milik provider.
- Perangkat di jaringan lain ditempatkan dengan ping ber-TTL: bila menjawab tepat satu langkah setelah sebuah
  router, perangkat itu berada di belakang router tersebut.
- Hub dan switch tanpa alamat IP tidak menjawab apa pun, sehingga hanya bisa diperkirakan dari SNMP atau ditambahkan manual.
- SNMP hanya bertanya ke perangkat yang dipilih pengguna, hanya membaca, dan tidak menebak password.
- Peran Switch dari SNMP butuh layanan layer 2 dan minimal 4 port bridge, supaya server dengan container
  tidak dianggap switch.

## 7. Mode tampilan

| Mode | Isi |
|---|---|
| Connections (fisik dan logis) | Edge fisik terbukti bergaris penuh; edge logis dan perkiraan bergaya berbeda |
| Hierarchy | Internet -> router -> switch/AP -> client |
| One device | Perangkat terpilih dan semua hubungannya |
| IP ranges | Dikelompokkan per subnet, tanpa klaim hubungan fisik |

Warna menunjukkan jenis koneksi dan gaya garis menunjukkan kepastian, supaya tetap terbaca oleh pengguna buta warna.
