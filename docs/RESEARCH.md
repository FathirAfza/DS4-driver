# RESEARCH — Driver & library open source untuk DS4Tray

> Dicek per 8 Desember 2026. Proyek di area ini sering ganti status (pensiun, di-fork, pindah maintainer), jadi cek ulang link sebelum ambil keputusan besar.

## TL;DR

1. **Belum perlu bikin driver kernel sendiri.** Pola yang terbukti jalan di Windows: app user-mode baca DS4 lewat HID → terjemahkan → kirim ke *virtual bus driver* yang sudah ditandatangani → game melihat controller Xbox 360.
2. **Backend pertama: ViGEmBus + crate `vigem-client`.** Proyeknya sudah pensiun (archived Nov 2023), tapi binary signed-nya masih jalan di Windows 10/11 dan paling banyak terpasang.
3. **Backend kedua (v0.2): VIIPER.** Pendekatan baru berbasis USBIP, aktif, punya crate Rust `viiper-client`, sudah dipakai DS4Windows 5. Masih muda, jadi jangan dijadikan satu-satunya backend dulu.
4. **HidHide** untuk menyembunyikan DS4 asli dari game supaya tidak terbaca dobel.
5. **Protokol DS4 kita tulis sendiri di Rust.** Kode dari SDL (zlib) dan Chromium (BSD-3) boleh di-port. Linux `hid-playstation`, DS4Windows, dan InputPlumber berlisensi GPL: baca untuk paham perilaku, jangan copy kodenya.
6. **Lisensi yang disarankan: `MIT OR Apache-2.0`.**

## 1. Kenapa DS4 butuh "driver" di Windows

Windows sebenarnya sudah mengenali DS4 sebagai HID game controller generik. Masalahnya, mayoritas game PC modern membaca controller lewat XInput, API yang dibuat khusus untuk controller Xbox. Jadi "driver DS4" di Windows sebenarnya mengerjakan dua hal: membaca report mentah DS4 lewat HID (bisa 100% user-mode), lalu memunculkan controller Xbox virtual yang dibaca game. Bagian kedua butuh komponen kernel berupa virtual bus driver, dan di Windows modern driver kernel wajib ditandatangani Microsoft. Karena itu bagian kedua kita "pinjam" dari proyek yang sudah signed, sementara semua logika pintarnya (parsing, mapping, profil, tray) ada di app Rust kita.

```
DS4 (USB/BT) ──HID──▶ DS4Tray (Rust, user-mode) ──IOCTL/TCP──▶ ViGEmBus | VIIPER ──▶ "Xbox 360 Controller" ──XInput──▶ Game
      ▲                          │
      └──── rumble & lightbar ◀──┘   (rumble dari game balik lewat notifikasi backend)

HidHide: DS4 asli disembunyikan dari semua app kecuali DS4Tray
```

## 2. Backend controller virtual

| Opsi | Status | Lisensi | Tanda tangan driver | Client Rust | Keputusan |
|---|---|---|---|---|---|
| **ViGEmBus** | Pensiun, repo archived 2 Nov 2023, rilis terakhir v1.22.0 | BSD-3-Clause | Production-signed untuk Win10/11 | `vigem-client` (MIT) | **Backend v0.1** |
| **VIIPER** + usbip-win2 | Aktif, dipakai DS4Windows 5 | Server GPL-3.0, client MIT | usbip-win2: rilis terbaru attestation-signed / WHLK (x64) | `viiper-client` | **Backend v0.2** |
| Driver sendiri (windows-drivers-rs) | Aktif dikembangkan Microsoft | MIT / Apache-2.0 | Harus disign sendiri (butuh EV cert) | – | **Track riset saja** |

### 2.1 ViGEmBus

- Repo `nefarius/ViGEmBus` di-archive 2 Nov 2023. Menurut pernyataan end-of-life-nya, nama "ViGEm" dipensiunkan karena kesepakatan merek dagang, dan driver beserta client library-nya tidak akan diupdate lagi.
- Rilis terakhir v1.22.0. Binary production-signed tersedia untuk Windows 10/11.
- Plus: paling matang, sudah terpasang di banyak PC (DS4Windows versi lama ikut menginstalnya), integrasinya paling simpel (IOCTL langsung, tanpa proses tambahan).
- Minus: tidak ada perbaikan lagi. Kalau suatu update Windows bikin rusak, tidak ada yang memperbaiki. Karena itu backend wajib bisa diganti (lihat PLAN §4).
- Crate `vigem-client` 0.1.4 (CasualX, MIT): pure Rust, Windows only. Notifikasi rumble dari game ada di balik feature `unstable_xtarget_notification`; target DS4 virtual di balik `unstable_ds4`.
- Alternatif: crate `vigem-rust` 0.1.1 (punya `register_notification()` dan feature `ds4`). Lisensinya belum dicek, jadi bukan pilihan utama.

### 2.2 VIIPER (Virtual Input over IP EmulatoR)

- `Alia5/VIIPER`, buatan Peter Repukat (pembuat GlosSI). Membuat perangkat USB virtual lewat USBIP sehingga emulasi device-nya jalan di userspace. Di Windows butuh driver usbip-win2.
- Device yang bisa diemulasi: Xbox 360, DualShock 4, DualSense (+Edge), keyboard HID, mouse HID, Switch 2 Pro.
- Lisensi: VIIPER sendiri GPL-3.0, client library-nya MIT. FAQ mereka menyebut software yang bicara lewat TCP tidak wajib GPL. Artinya **DS4Tray harus bicara lewat TCP ke server VIIPER terpisah, jangan embed libVIIPER**, kalau mau tetap MIT.
- Client: crate Rust `viiper-client` (ada juga versi npm, NuGet, C++).
- Klaim latency end-to-end di bawah 1 ms di mesin uji mereka; report dikirim tiap milidetik (maks 1000 Hz).
- usbip-win2 (`vadimgrn/usbip-win2`): rilis 0.9.7.x sudah membawa driver attestation-signed / WHLK-certified untuk x64, tapi beberapa rilisnya masih berlabel pre-release, dan rilis terbarunya masih memperbaiki BSOD. Fork DS4Windows bernama Thrum menganggap semua rilis usbip-win2 masih eksperimental.
- Kesimpulan: kandidat penerus ViGEm yang paling masuk akal, sekaligus jalan menuju Linux nanti. Karena masih muda, jadikan backend kedua yang bisa dipilih user, bukan satu-satunya.

### 2.3 Driver sendiri (track riset, bukan v0.1)

- `microsoft/windows-drivers-rs`: kumpulan crate + `cargo-wdk` untuk membuat driver Windows di Rust. Sudah ada driver Surface yang dibangun dengan ini, tapi masih butuh banyak `unsafe`. Contoh kode: `microsoft/Windows-rust-driver-samples` (MIT / Apache-2.0).
- **Realita signing:** supaya driver kernel bisa jalan di PC normal, driver harus disign Microsoft lewat Hardware Dev Center (attestation atau HLK). Pendaftarannya wajib memakai **EV code signing certificate** (di forum Microsoft disebut sekitar US$300/tahun), dan per April 2026 Azure Trusted Signing tidak bisa menggantikannya. Driver attestation-signed juga tidak bisa didistribusikan lewat Windows Update retail.
- Alternatif saat development: test-signing mode. Untuk menyalakannya Secure Boot harus mati, padahal di Windows 11 Valorant (Vanguard) menolak jalan kalau Secure Boot atau TPM 2.0 mati (error VAN9001/VAN9003). Jadi eksperimen driver **wajib di VM**, jangan di PC gaming.
- Jalur yang lebih ringan untuk dipelajari: driver user-mode (UMDF). Dokumentasi Microsoft menyebut driver user-mode tidak wajib disign Microsoft di Windows 10 (detail instalasinya tetap perlu dicek). Contoh terbaik: **DsHidMini** (`nefarius/DsHidMini`, BSD-3-Clause), driver UMDF untuk DualShock 3 yang menampilkan controller sebagai HID standar, dengan mode Xbox One (default) dan mode DualShock 4. Ini referensi paling dekat kalau suatu hari mau bikin "driver DS4 beneran".

## 3. Menyembunyikan DS4 asli: HidHide

- `nefarius/HidHide`, lisensi MIT. Fungsinya seperti firewall untuk device input: device yang di-cloak hanya terlihat oleh app yang ada di whitelist.
- Punya CLI untuk deployment dan IOCTL API untuk feeder app (lihat `DEVELOPER.md` di repo-nya).
- Rilis terakhir yang tercatat v1.5.230. README-nya menyebut sedang tidak ada kapasitas untuk pengembangan besar, jadi anggap mode maintenance.
- Tanpa HidHide, game bisa melihat dua controller sekaligus (DS4 asli + Xbox virtual). Game berbasis SDL bahkan bisa membaca DS4 langsung lewat HID.
- Kewajiban kita: whitelist exe DS4Tray **sebelum** cloak, uncloak saat keluar/crash, dan sediakan menu recovery.

## 4. Library Rust

| Crate | Fungsi | Lisensi | Catatan |
|---|---|---|---|
| `hidapi` 2.6.x | baca/tulis HID, feature report | MIT | Feature `windows-native` bicara langsung ke `hid.dll` tanpa library C |
| `vigem-client` 0.1.4 | backend ViGEm | MIT | Aktifkan `unstable_xtarget_notification` untuk rumble |
| `viiper-client` | backend VIIPER (v0.2) | MIT | Butuh server VIIPER jalan terpisah |
| `tray-icon` (+ `muda` untuk menu) | ikon tray & menu | MIT / Apache-2.0 | Di Windows harus ada win32 event loop di thread yang sama; pakai `winit`/`tao` + `EventLoopProxy` |
| `winit` atau `tao` | event loop | Apache-2.0 (winit), Apache-2.0/MIT (tao) | `tao` = fork winit dari tim Tauri |
| `windows` / `windows-sys` | Win32 API (registry, mutex, IOCTL HidHide) | MIT / Apache-2.0 | |
| `crc32fast` | CRC32 report Bluetooth | MIT / Apache-2.0 | |
| `serde` + `toml` | config | MIT / Apache-2.0 | |
| `directories` | path `%APPDATA%` | MIT / Apache-2.0 | |
| `tracing` (+ `tracing-subscriber`, `tracing-appender`) | logging ke file | MIT | |
| `thiserror` / `anyhow` | error handling | MIT / Apache-2.0 | thiserror di library, anyhow di binary |
| `crossbeam-channel` | channel antar thread | MIT / Apache-2.0 | |
| `proptest` | property test parser | MIT / Apache-2.0 | |
| `cargo-deny` (tool) | cek lisensi & advisory dependency | MIT / Apache-2.0 | Hakim final soal lisensi |

> Lisensi crate umum (baris `winit` ke bawah) ditulis dari pengetahuan umum. Biarkan `cargo deny check licenses` yang memverifikasi.

## 5. Kode & dokumen referensi

| Sumber | Bahasa | Lisensi | Boleh di-port ke DS4Tray (MIT)? | Dipakai untuk |
|---|---|---|---|---|
| SDL `src/joystick/hidapi/SDL_hidapi_ps4.c` | C | zlib | Ya, dengan atribusi | Parsing, CRC BT, kalibrasi IMU, deteksi BT/dongle, quirk controller pihak ketiga |
| Chromium `device/gamepad/dualshock4_controller.cc` | C++ | BSD-3-Clause | Ya, dengan atribusi | Aktivasi report `0x11` di BT, output report |
| Linux `drivers/hid/hid-playstation.c` | C | GPL-2.0 | Jangan copy kode | Layout struct report paling rapi, logika baterai, quirk clone |
| DS4Windows (Jays2Kings → Ryochan7 → schmaldeo → hbashton) | C# | GPL-3.0 | Jangan copy kode | Referensi fitur & UX: profil, gyro, touchpad, alur HidHide |
| InputPlumber (`ShadowBlip/InputPlumber`) | Rust | GPL-3.0 | Jangan copy kode | Arsitektur input router di Rust, bekal port Linux |
| DsHidMini, ViGEmBus | C / C++ | BSD-3-Clause | Ya, dengan atribusi | Track driver sendiri, memahami IOCTL |
| HidHide | C++ | MIT | Ya, dengan atribusi | IOCTL whitelist/cloak |
| psdevwiki `DS4-USB`, `DS4-BT` | wiki | – | Dokumentasi | Detail byte per byte |

Silsilah DS4Windows: versi asli Jays2Kings berhenti 2016, dilanjutkan Ryochan7, lalu fork schmaldeo, yang juga sudah di-archive 5 Maret 2026. Penerus yang aktif sekarang adalah fork hbashton ("DS4Windows 5", backend VIIPER) dan Thrum.

## 6. Cheat sheet protokol DS4

Fakta di bawah dicocokkan dari Linux `hid-playstation.c`, SDL, Chromium, dan Wine. Implementasi tetap harus dibuktikan dengan test + capture dari controller asli.

### Identitas device
- Vendor Sony `0x054C`. Product: `0x05C4` (DS4 v1), `0x09CC` (DS4 v2), `0x0BA0` (Sony Wireless Adapter / dongle).
- Lewat dongle, formatnya report USB walaupun controllernya wireless. Cek dulu apakah controller benar-benar tersambung ke dongle (SDL punya logika `is_dongle`).

### Input report
- USB: ID `0x01`, 64 byte = `[0x01][common 32 B][jumlah touch][3 × touch report 9 B][3 B]`.
- Bluetooth penuh: ID `0x11`, 78 byte = `[0x11][2 B][common 32 B][jumlah touch][4 × touch report 9 B][2 B][CRC32 LE]`.
- Bluetooth minimal: ID `0x01` pendek (±10 byte) sebelum controller "diaktifkan". Beberapa controller pihak ketiga **tidak pernah** pindah ke `0x11` (kernel Linux menambah penanganan khusus untuk ini pada 2024).
- Aktivasi mode penuh di BT: Chromium menyebut controller mulai mengirim `0x11` setelah menerima output report `0x11`; komentar di Wine menyebut pemicunya adalah request feature report `0x02` (kalibrasi). **Implementasi: baca kalibrasi dulu, lalu kirim output `0x11`, dan verifikasi di hardware.**
- Blok `common` 32 byte, urutan field mengikuti struct `dualshock4_input_report_common` (urutan field & bit tombol di bawah wajib dicocokkan ulang dengan definisi `DS_BUTTONS*` / `DS4_STATUS*` di hid-playstation saat M1):
  `lx, ly, rx, ry` (u8, tengah ±128) · `buttons[3]` · `l2, r2` (analog u8) · `sensor_timestamp` (u16 LE) · `temperature` (u8) · `gyro[3]` (i16 LE) · `accel[3]` (i16 LE) · `reserved[5]` · `status[2]` · `reserved`.
- `buttons[0]`: nibble bawah = hat d-pad (0 = atas, searah jarum jam sampai 7; 8 = netral); bit 4–7 = □ ✕ ○ △.
- `buttons[1]`: bit 0–7 = L1, R1, L2, R2, Share, Options, L3, R3.
- `buttons[2]`: bit 0 = PS, bit 1 = klik touchpad, bit 2–7 = counter.
- `status[0]`: nibble bawah = level baterai, bit 4 = kabel tersambung. Konversi ke persen ikuti logika `hid-playstation` dan kunci dengan test.
- Touchpad: resolusi 1920 × 942.

### Output report
- USB: ID `0x05`, 32 byte = `[0x05][common 10 B][21 B]`.
- Bluetooth: ID `0x11`, 78 byte = `[0x11][hw_control][audio_control][common 10 B][61 B][CRC32 LE]`, dengan `hw_control = 0xC0` (flag HID + CRC).
- `common` output: `valid_flag0, valid_flag1, reserved, motor_right, motor_left, led_r, led_g, led_b, blink_on, blink_off`. Bit `valid_flag0`: `0x01` motor, `0x02` LED, `0x04` blink.
- `hw_control` (BT): `0xC0 | interval`. SDL (zlib, `SDL_hidapi_ps4.c`, dibaca 8 Des 2026) mengirim `data[1] = 0xC0 | report_interval` dengan komentar "Magic value HID + CRC, also sets update interval". Nilai yang diterima SDL hanya 1, 2, 4 (default 4); laju sensornya dihitung `1000 / interval`, jadi satuannya terlihat milidetik. **Belum terverifikasi di hardware kita** (PRD D7): kita mengirim `0xC0` (interval 0) dan mengukur ±184 report/s di BT. `ds4ctl rate` mengukur efek tiap nilai (`HARDWARE_TEST` Tes 15); sebelum hasilnya ada, tidak ada kode yang memakainya.
- `motor_right` = motor kecil/lemah (frekuensi tinggi), `motor_left` = motor besar/kuat (frekuensi rendah). Dari notifikasi Xbox 360: `large_motor → motor_left`, `small_motor → motor_right`.

### Feature report
- Kalibrasi IMU: `0x02` (USB, 37 byte) / `0x05` (BT, 41 byte). Info pairing/MAC: `0x12` (USB, 16 byte).

### CRC32 Bluetooth
- CRC-32 standar (IEEE), dihitung atas `[seed] + isi report tanpa 4 byte CRC terakhir`. Seed: input `0xA1`, output `0xA2`, feature `0xA3`.

### Efek samping yang perlu diingat
- SDL versi lama sampai mematikan rumble lewat Bluetooth secara default (diatur lewat hint). Ini tanda bahwa memaksa DS4 masuk mode report penuh di BT bisa berefek ke app lain. Uji perilakunya di hardware dan catat.

## 7. Konflik yang sudah diketahui

- **Steam Input**: Steam juga membaca DS4 dan bisa membuat controller virtualnya sendiri. Panduan DS4Windows menyarankan mematikan *PlayStation Configuration Support* dan *Xbox Configuration Support* di pengaturan controller Steam supaya tidak dobel atau berebut.
- **Dua controller terbaca** kalau tidak pakai HidHide (lihat §3).
- **Controller clone** bisa beda perilaku: tidak pindah ke `0x11`, feature report gagal, data IMU kosong. Wajib ada mode degradasi.
- **Exclusive mode** (membuka HID tanpa sharing) bukan solusi andal. Dokumentasi DS4Windows bahkan memperingatkan Exclusive Mode bisa membuat DS4 ter-disable permanen di Windows.

## 8. Lisensi DS4Tray

- Rekomendasi: `MIT OR Apache-2.0` (standar ekosistem Rust, paling bebas dipakai orang lain).
- Konsekuensinya, kode dari sumber GPL tidak boleh dicopy. Port dari SDL, Chromium, DsHidMini, ViGEm, dan HidHide boleh, dicatat di `THIRD_PARTY_NOTICES.md`.
- Kalau suatu saat mau copy langsung logika DS4Windows, opsinya mengganti lisensi proyek ke GPL-3.0. Putuskan di awal (PRD keputusan D2).
- Ini ringkasan praktis, bukan nasihat hukum.

## Sumber

- ViGEmBus: https://github.com/nefarius/ViGEmBus · End-of-life: https://docs.nefarius.at/projects/ViGEm/End-of-Life/
- vigem-client: https://crates.io/crates/vigem-client · https://github.com/CasualX/vigem-client · vigem-rust: https://crates.io/crates/vigem-rust
- VIIPER: https://github.com/Alia5/VIIPER · usbip-win2: https://github.com/vadimgrn/usbip-win2 · Thrum: https://github.com/potpiemuncher/Thrum
- HidHide: https://github.com/nefarius/HidHide · DsHidMini: https://github.com/nefarius/DsHidMini
- DS4Windows (schmaldeo, archived): https://github.com/schmaldeo/DS4Windows
- windows-drivers-rs: https://github.com/microsoft/windows-drivers-rs · samples: https://github.com/microsoft/Windows-rust-driver-samples
- Driver signing: https://learn.microsoft.com/en-us/windows-hardware/drivers/dashboard/driver-signing-offerings · https://learn.microsoft.com/en-ca/windows-hardware/drivers/dashboard/code-signing-reqs · Trusted Signing vs EV: https://learn.microsoft.com/en-us/answers/questions/5866910/hardware-program-verification-using-azures-trusted
- VAN9001/9003: https://support-valorant.riotgames.com/hc/articles/10088435639571
- hidapi-rs: https://docs.rs/hidapi · tray-icon: https://github.com/tauri-apps/tray-icon
- InputPlumber: https://github.com/ShadowBlip/InputPlumber
- Linux hid-playstation: https://raw.githubusercontent.com/torvalds/linux/master/drivers/hid/hid-playstation.c · patch report BT minimal: https://patchew.org/linux/20240207163647.15792-5-max@enpas.org/mbox
- Chromium DS4: https://chromium.googlesource.com/chromium/src.git/+/main/device/gamepad/dualshock4_controller.cc
- Wine (aktivasi BT): https://gitlab.winehq.org/llde/wine/-/commit/b51c982de16c90cc35b32609a5a778ed8073a3e5
- psdevwiki: https://www.psdevwiki.com/ps4/DS4-USB · https://psdevwiki.com/ps4/DS4-BT
- SDL: repo `libsdl-org/SDL`, file `src/joystick/hidapi/SDL_hidapi_ps4.c`
