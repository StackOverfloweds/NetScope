# Topology Engine (proposal)

## 1. Cara kerja

    adapter (satu per metode) -> bukti -> gabungkan identitas perangkat -> bangun edge -> tentukan confidence

Adapter hanya melaporkan bukti dan tidak membuat edge. Aturan edge ada di `crates/domain`, sehingga bisa
diuji tanpa jaringan.

| Adapter | Yang dibuktikan | Syarat |
|---|---|---|
| ARP/neighbor | Perangkat berada di segmen L2 yang sama | Subnet lokal |
| Routing table | Gateway komputer ini | - |
| Traceroute | Urutan router (L3) | Hop menjawab |
| LLDP lewat NetworkManager (Linux) | Sama dengan LLDP langsung, tanpa root | NetworkManager dengan LLDP aktif; dievaluasi di Phase 4 |
| LLDP/CDP langsung | Switch dan port tempat komputer ini tercolok | Kabel, privilege, switch mendukung |
| SNMP LLDP-MIB / CDP-MIB | Tetangga setiap switch/router | SNMP aktif dan credential |
| SNMP BRIDGE/Q-BRIDGE-MIB | MAC yang terlihat di tiap port switch | SNMP aktif dan credential |
| SNMP ARP table | Perangkat di subnet lain | SNMP pada router |
| mDNS / SSDP | Identitas dan peran | Perangkat mengiklankan diri |
| WiFi association | BSSID yang dipakai komputer ini | Terhubung WiFi |
| DHCP | DHCP server komputer ini | Lease bisa dibaca |

## 2. Tingkat kepastian

| Level | Aturan |
|---|---|
| Confirmed | Ada pernyataan eksplisit: LLDP, CDP, atau SNMP neighbor. Untuk edge logis: default route ke gateway |
| Strong | Minimal dua bukti independen, atau FDB menunjukkan satu MAC saja di sebuah port tanpa neighbor lain |
| Weak | Satu bukti tidak langsung |
| Unknown | Perangkat ada, tetapi hubungannya tidak diketahui |

- Edge yang tidak terverifikasi ulang turun satu level setelah jangka waktu yang bisa diatur, dan `last_verified` ditampilkan.
- Bukti yang bertentangan menurunkan level dan ditampilkan.
- IP berurutan, vendor sama, atau latency rendah **tidak pernah** menjadi dasar edge.
- Koreksi manual disimpan sebagai bukti `user`, dengan tampilan berbeda.

## 3. Node "LAN segment"

Tanpa SNMP/LLDP, yang diketahui hanya bahwa perangkat berada di satu segmen L2. Menarik garis langsung
dari setiap client ke router berarti mengarang hubungan fisik. Karena itu client dihubungkan ke node
**LAN segment (jalur fisik tidak diketahui)**:

    Internet -- Gateway -- [LAN segment] -- laptop
                                        |-- printer
                                        |-- Unknown Network Device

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

## 6. Mode tampilan

| Mode | Isi |
|---|---|
| Physical/Logical | Edge fisik terbukti bergaris penuh; edge logis dan perkiraan bergaya berbeda |
| Hierarchy | Internet -> router -> switch/AP -> client |
| Device Relationship | Perangkat terpilih dan semua hubungannya |
| IP Network Map | Dikelompokkan per subnet, tanpa klaim hubungan fisik |

Warna menunjukkan jenis koneksi dan gaya garis menunjukkan kepastian, supaya tetap terbaca oleh pengguna buta warna.
