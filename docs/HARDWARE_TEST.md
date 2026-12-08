# HARDWARE_TEST — tes di controller asli

Dijalankan oleh Afza. Agent tidak menyentuh controller. Catat hasil di tabel tiap bagian (tanggal, controller, USB/BT, lulus/gagal).

**Jangan** menulis serial number atau path device di dokumen ini atau di fixture: repo ini publik. `ds4ctl list` memang tidak menampilkannya, tapi `list --all` menampilkan nama semua perangkat HID di PC, jadi periksa dulu sebelum menempelkan outputnya.

## Persiapan

- Tutup Steam, DS4Windows, dan app lain yang membaca controller. HidHide belum dipakai di M2.
- Colok DS4 lewat kabel micro-USB **data** (bukan kabel yang cuma bisa charge).
- Dari folder repo: `cargo build -p ds4ctl`. Semua perintah di bawah memakai `cargo run -p ds4ctl --`.
- Tidak ada perintah yang butuh admin. Semuanya hanya membuka controller, membaca, dan menulis output report (lightbar atau rumble).
- Di PowerShell dan bash, `#` memulai komentar. Tulis warna **tanpa** `#` (`FF0000`) atau pakai tanda kutip.
- Simpan capture dengan `--out`, bukan `>`: Windows PowerShell 5.1 mengalihkan output sebagai UTF-16 dan merusak fixture. `--out` menolak menimpa file yang sudah ada; ganti nama atau hapus file lama dulu.

## Tes 1. Enumerasi (M2)

```
cargo run -p ds4ctl -- list
cargo run -p ds4ctl -- list --all
```

Harapan: satu baris `054c:...` dengan `DS4 = yes`. Catat PID, kolom BUS, dan REL. Di PC agent (8 Des 2026) muncul `054c:09cc`, bus `usb`, produk "Wireless Controller", yang berarti DS4 v2.

Kalau kosong: cek kabel dan tutup Steam/DS4Windows. Kalau PID asing, pakai `--allow VID:PID` dan laporkan ke agent.

| Tanggal | Controller (v1/v2, asli/clone) | USB/BT | Hasil | Catatan |
|---|---|---|---|---|
| 8 Des 2026 | DS4 v2 (`054c:09cc`, REL 0100), original/clone belum diketahui | USB | Lulus | Dijalankan agent atas permintaan Afza (Afza tidak di tempat). Bus terdeteksi `usb`, usage `0001/0005`, interface 3. |

## Tes 2. Dump terparse

```
cargo run -p ds4ctl -- dump --count 300
```

Selama jalan: diamkan stick, lalu tekan tombol satu per satu, gerakkan stick, tekan L2/R2, sentuh touchpad. Baris baru muncul langsung saat tombol atau d-pad berubah, selain itu ±10 baris per detik.

Harapan:
- tombol yang kamu tekan muncul di `btn=[...]`, dan arah d-pad cocok;
- stick diam di sekitar 128 (tengah), Y membesar ke bawah;
- `bat=` terisi dan `Charging` atau `Full` saat kabel terpasang;
- baris terakhir (stderr) berbunyi `N reports, 0 rejected by the parser`.

Tulis kalau ada tombol yang salah nama atau tidak muncul, dan berapa `rejected`.

| Tanggal | Controller | USB/BT | Hasil | Catatan |
|---|---|---|---|---|
| 8 Des 2026 | DS4 v2 | USB | Sebagian: controller diam saja | 300 report, 0 ditolak parser. Stick 128/128 di kedua sisi, tanpa tombol, `bat=100% Full` dengan kabel. Tombol, d-pad, stick bergerak, dan touchpad **belum dites** (butuh tangan Afza). |

## Tes 3. Lightbar dan rumble

```
cargo run -p ds4ctl -- led FF0000
cargo run -p ds4ctl -- led 00FF00
cargo run -p ds4ctl -- led 0000FF
cargo run -p ds4ctl -- rumble 255 0 500
cargo run -p ds4ctl -- rumble 0 255 500
```

Harapan: lightbar berubah merah, hijau, biru. `rumble 255 0` menggetarkan motor **kecil** (getaran halus), `rumble 0 255` motor **besar** (getaran berat), masing-masing sekitar setengah detik lalu berhenti. Lightbar tetap menyala di warna terakhir sampai controller dimatikan atau dicabut.

Kalau lightbar tidak berubah atau rumble diam, catat itu. Catatan 8 Des 2026: pada DS4 v2 ini lightbar hanya menyala dengan `valid_flag0 = 0x03` (motor+LED); bit blink `0x04` dengan durasi 0 dan flag `0x02` saja membuatnya tetap mati, jadi `build_output` hanya menyetel bit blink bila waktu blink diisi.

| Tanggal | Controller | USB/BT | Hasil | Catatan |
|---|---|---|---|---|
| 8 Des 2026 | DS4 v2 | USB | Lightbar: gagal lalu diperbaiki; rumble: belum dikonfirmasi | Versi awal (`valid_flag0 = 0x07`) tidak menyalakan lightbar. Probe 6 variasi: hanya `0x03` (motor+LED, tanpa bit blink) menyala (hijau terlihat, Afza); `0x07`, `0xFF`, dan `0x02` saja tidak. `build_output` kini hanya menyetel bit blink bila waktu blink diisi. Konfirmasi warna lain (merah, biru, kuning, putih) dan rumble menunggu Afza. |

## Tes 4. Kalibrasi (opsional, bahan M3)

```
cargo run -p ds4ctl -- calib
```

Harapan: satu baris hex, 74 karakter (37 byte) diawali `02`. Boleh ditempel ke agent.

Hasil 8 Des 2026 (agent, DS4 v2, USB): lulus. 37 byte diawali `02`, disimpan di `fixtures/usb_calibration.hex` dan dicek `parse_calibration`.

## Tes 5. Capture fixture USB

Tujuan: fixture asli untuk test regresi `ds4-proto`. Tiap perintah di bawah berjalan sampai kamu tekan **Ctrl+C** (aman, ds4ctl hanya membaca), kecuali yang memakai `--count`.

```
cargo run -p ds4ctl -- dump --raw --count 200 --out fixtures/usb_idle.hex
```
Taruh controller diam di meja, tangan jangan menyentuh.

```
cargo run -p ds4ctl -- dump --raw --count 0 --out fixtures/usb_buttons.hex
```
Tekan satu per satu, tahan sebentar (sekitar 1 detik) lalu lepas, dalam urutan ini: ✕, ○, □, △, L1, R1, L2, R2 (sampai habis), Share, Options, L3, R3, PS, klik touchpad. Lalu d-pad: atas, kanan-atas, kanan, kanan-bawah, bawah, kiri-bawah, kiri, kiri-atas (8 arah). Setelah selesai, Ctrl+C.

```
cargo run -p ds4ctl -- dump --raw --count 0 --out fixtures/usb_sticks.hex
```
Putar stick kiri penuh satu lingkaran, lalu stick kanan. Setelah itu dorong masing-masing penuh ke atas, bawah, kiri, kanan. Ctrl+C.

```
cargo run -p ds4ctl -- dump --raw --count 0 --out fixtures/usb_triggers.hex
```
Tekan L2 perlahan sampai penuh dan lepas, lalu R2. Ctrl+C.

```
cargo run -p ds4ctl -- dump --raw --count 0 --out fixtures/usb_touch.hex
```
Sentuh touchpad dengan satu jari, geser dari pojok ke pojok, lepas. Lalu dua jari sekaligus. Ctrl+C.

Kirim file-file di `fixtures/` ke agent (atau commit sendiri). Fixture hanya berisi byte report, tanpa serial.

| Tanggal | Controller | USB/BT | Hasil | Catatan |
|---|---|---|---|---|
| 8 Des 2026 | DS4 v2 | USB | Sebagian | `usb_idle.hex` (200 report) sudah ada dan jadi test regresi. **Belum ada:** `usb_buttons`, `usb_sticks`, `usb_triggers`, `usb_touch` (butuh tangan Afza). |

## Model controller

Isi sekali, dari Tes 1 dan stiker di controller (CUH-ZCT1 = v1, CUH-ZCT2 = v2):

| Model | Original/clone | PID | Catatan |
|---|---|---|---|
| DS4 v2 (PID `09cc`, REL `0100`, produk "Wireless Controller") | Belum diketahui, cek stiker CUH-ZCT2 | `09cc` | Nama produk dan release number ada di `list`. |

---

# Bluetooth (M3)

Semua perintah sama dengan bagian USB. Bedanya, di Bluetooth `ds4ctl` lebih dulu **mengaktifkan mode penuh** (baca feature `0x02` dan `0x05`, kirim output `0x11`, tunggu report `0x11`) dan mencetak tiap langkahnya ke stderr, dengan awalan dua spasi. **Tempelkan log itu ke agent**, terutama kalau ada baris `failed` atau mode bukan `full`.

## Persiapan Bluetooth

- Cabut kabel USB dari controller dan matikan (tahan PS sekitar 10 detik). Controller yang tercolok USB memakai USB, bukan Bluetooth.
- Tutup Steam dan DS4Windows seperti biasa.
- Nyalakan dengan sekali tekan PS. Lightbar berkedip, lalu menyala tetap setelah tersambung. Dari data awal, PC ini sudah punya adapter Bluetooth dan "Wireless Controller" sudah tercatat, jadi mungkin sudah terpasang.
- Kalau tidak tersambung: Pengaturan Windows > Bluetooth & perangkat > Tambahkan perangkat > Bluetooth. Tahan **Share + PS** sekitar 3 detik sampai lightbar berkedip cepat (dua kedipan berulang), lalu pilih "Wireless Controller". Tidak perlu admin.
- `cargo run -p ds4ctl -- list` harus menampilkan satu baris `054c:09cc` (atau PID kamu) dengan BUS `bluetooth`. Kalau BUS `unknown`, tidak masalah, tebakan dari report dipakai, tapi catat itu.

## Tes 6. Aktivasi dan dump terparse

```
cargo run -p ds4ctl -- list
cargo run -p ds4ctl -- dump --count 300
```

Harapan, di stderr: empat baris aktivasi (`feature 0x02`, `feature 0x05`, `output 0x11`, `mode`), dengan `mode: full (first report 0x11, 78 bytes)`. Ringkasan akhir: `300 reports: full=300 minimal=0 rejected=0`. Selama jalan, tekan tombol dan gerakkan stick seperti Tes 2.

Yang dicari:
- `rejected` dan terutama `bad_crc`. Ini bukti pertama untuk seed CRC `0xA1` di report asli. Jika hampir semua report `bad_crc`, kabari agent dan **jangan** lanjut tes lain.
- `mode: minimal` berarti controller tidak masuk mode penuh (peringatan "minimal reports only" akan tampil).
- `output 0x11: ok via write` atau `via set_output_report` (metode kirim output yang berhasil).

| Tanggal | Controller | Hasil | Mode | rejected / bad_crc | Metode output | Catatan |
|---|---|---|---|---|---|---|
| | | | | | | |

## Tes 7. Lightbar, rumble dan kalibrasi lewat Bluetooth

```
cargo run -p ds4ctl -- led FF0000
cargo run -p ds4ctl -- led 0000FF
cargo run -p ds4ctl -- rumble 255 0 500
cargo run -p ds4ctl -- rumble 0 255 500
cargo run -p ds4ctl -- calib
```

Harapan: warna berubah, getaran terasa (kecil lalu besar), dan `calib` mencetak satu baris hex 82 karakter (41 byte) diawali `05`. Tiap perintah mencetak langkah aktivasi lagi karena membuka controller dari awal.

| Tanggal | Controller | Lightbar | Rumble | Calib (41 B, `05..`) | Catatan |
|---|---|---|---|---|---|
| | | | | | |

## Tes 8. Capture fixture Bluetooth

Sama seperti Tes 5 tetapi namanya `bt_*`. Tiap perintah berjalan sampai **Ctrl+C**, kecuali `bt_idle`.

```
cargo run -p ds4ctl -- dump --raw --count 200 --out fixtures/bt_idle.hex
cargo run -p ds4ctl -- dump --raw --count 0 --out fixtures/bt_buttons.hex
cargo run -p ds4ctl -- dump --raw --count 0 --out fixtures/bt_sticks.hex
cargo run -p ds4ctl -- dump --raw --count 0 --out fixtures/bt_triggers.hex
cargo run -p ds4ctl -- dump --raw --count 0 --out fixtures/bt_touch.hex
```

Gerakannya persis seperti Tes 5 (urutan tombol, stick, trigger, touchpad). Di mode raw, log aktivasi tetap tampil di stderr dan tidak masuk file. Kirim juga log itu.

| Tanggal | Controller | Hasil | Catatan |
|---|---|---|---|
| | | | |

## Tes 9. Reconnect 20 kali

```
cargo run -p ds4ctl -- watch --cycles 20
```

Perintah ini menunggu controller tersambung, mengaktifkannya, lalu menunggu sampai putus. Setiap kali muncul `connect #N` (mode dan waktu report pertama dalam ms), **matikan controller** (tahan PS sekitar 10 detik sampai lightbar mati), tunggu `lost after ...`, lalu **nyalakan lagi** dengan sekali tekan PS. Ulangi sampai `connect #20`. Berhenti otomatis setelah koneksi ke-20, atau setelah 900 detik (`--timeout-secs`).

Harapan: ringkasan akhir `sessions: 20 (full 20, minimal 0), failed attempts: 0`. Tempel seluruh ringkasan dan kalau ada `attempt failed:`, baris-barisnya.

| Tanggal | Controller | Sesi (full/minimal) | Gagal | Waktu report pertama (rata-rata/terlambat) | Catatan |
|---|---|---|---|---|---|
| | | | | | |

## Hasil run agent, Bluetooth, 8 Des 2026

Controller: DS4 v2 `054c:09cc`, REL `0000` di Bluetooth (REL `0100` di USB), product "Wireless Controller", baterai sekitar 95%. Dijalankan agent atas permintaan Afza, controller sudah terpasang lewat Bluetooth.

| Tes | Hasil | Catatan |
|---|---|---|
| 6. Aktivasi + dump | Lulus | `feature 0x02` ok (37 B), `feature 0x05` ok (41 B), buffer 64 diterima Windows. Report masuk `0x11`, dibaca 128 B karena buffer kita 128 (Windows mem-pad). 4 run x 300 report: 1.198 diterima, 2 `bad_crc`. |
| CRC input seed `0xA1` | Terbukti | 99,8% report asli lolos. Yang gagal ada di awal stream (indeks 1 dan 6), CRC tersimpannya sama dengan CRC report tetangga, jadi seed benar dan itu glitch sesaat setelah aktivasi. Report dibuang, tidak salah parse. |
| CRC feature seed `0xA3` | Terbukti | Report kalibrasi BT (41 B, ID `0x05`) lolos. |
| 7. Output `0x11` | Lulus (kirim) | `write` mengembalikan 547, bukan 78: hidapi mem-pad ke panjang report BT. Cek `ShortWrite` lama salah, sudah diperbaiki. Metode: `write`, fallback tidak terpakai. Lightbar dan rumble **belum dikonfirmasi mata/tangan**. |
| 7. Kalibrasi | Lulus | Satu baris hex 82 karakter diawali `05`. |
| 8. Fixture | Sebagian | `bt_idle.hex` dan `bt_calibration.hex` masuk repo dengan test regresi. `bt_buttons`, `bt_sticks`, `bt_triggers`, `bt_touch` butuh tangan Afza. |
| 9. Reconnect 20x | Belum | Butuh Afza mematikan dan menyalakan controller. |

Catatan: controller yang sudah masuk mode penuh tetap penuh sampai putus, jadi run kedua dan seterusnya langsung menerima `0x11` (run pertama sempat menerima `0x01` dulu).

### Konfirmasi Afza, Bluetooth, 8 Des 2026 (lightbar dan rumble)

| Cek | Hasil | Catatan |
|---|---|---|
| Rumble BT (kecil dan besar) | Lulus | Terasa. Kecil dan besar tidak dibandingkan secara terpisah. |
| Lightbar BT lewat `ds4ctl led` | Lulus | Merah, hijau, magenta (ungu) dan cyan terlihat berubah. Putih tidak dilaporkan. |
| Report `0x11` dengan flag `0x03` | Lulus | Isinya identik antara `ds4ctl` dan probe, warna bertahan setelah proses keluar. |
| `HidD_SetOutputReport` 78 B | Ditolak (error 87) | `write` sudah cukup, fallback tidak berguna untuk report ini. |

Catatan: pada tes pertama (urutan merah, hijau, biru, rumble) lightbar terlihat biru terus. Penyebabnya belum terbukti. Kandidat: controller mendekati auto-off, dan `rumble` mengirim `0,0,64` (biru redup) sebagai warna idle sehingga menimpa warna sebelumnya. Controller juga sempat mati sendiri karena lama tidak dipakai; hasil probe saat itu tidak dipakai. Variasi flag `0xF7` dan `0x07` tidak perlu dipakai, `0x03` cukup.

### Tes 8 (fixture Bluetooth), 8 Des 2026

| Capture | Hasil | Catatan |
|---|---|---|
| `bt_sticks` (1.182) | Lulus | Keempat sumbu menyapu 0..255. |
| `bt_buttons` (3.000) | Lulus | Semua 14 tombol, D-pad empat arah utama dan netral. Diagonal D-pad tidak ditekan. Capture pertama kosong (tidak ada tombol tertekan) dan dibuang. |
| `bt_triggers` (3.000) | Lulus | L2 dan R2 dari 0 ke 255 dengan gradasi (sekitar 116 level). Capture pertama kosong dan dibuang. |
| `bt_touch` (3.000) | Lulus | Satu dan dua jari, koordinat di dalam 1920 x 942, klik touchpad terlihat. Capture pertama hampir kosong dan dibuang. |

Satu report awal per capture kadang gagal CRC (4 dari 6 capture, paling banyak satu). Test mengizinkannya hanya di 20 report pertama.
Reconnect 20x (Tes 9) **belum dijalankan**, jadi M3 belum dicentang.

### Tes 9 (reconnect 20x), 8 Des 2026

DS4 v2 `054c:09cc`, Bluetooth, dijalankan Afza: `ds4ctl watch --cycles 20`.

| Hasil | Nilai |
|---|---|
| Sesi tersambung | 20 dari 20, 0 percobaan gagal |
| Mode | 19 penuh, 1 minimal (#14) |
| Waktu report pertama | rata-rata 301 ms, paling lambat 3.006 ms (#14, minimal) |
| Putus | 11 kali error `1167` (device not connected), 9 kali tidak ada report 5 detik |
| Report ditolak | 0 di semua sesi |

Sesi #14: pembacaan feature `0x02` dan `0x05` gagal dengan `os error 170` (resource in use), sehingga controller tidak masuk mode penuh dan tetap kirim report minimal. Sesi #2 juga kena error yang sama di `0x02`, tapi `0x05` berhasil dan mode tetap penuh. Jadi satu pembacaan feature yang sukses sudah cukup (dua data, belum bukti kuat). Perbaikan: coba ulang saat sibuk, ulangi aktivasi sekali. Belum teruji pada kasus sibuk yang asli.

## Tes 10. Pasang ViGEmBus (M4, butuh admin, dikerjakan Afza)

Agent tidak boleh menjalankan installer ini. Sampai bagian ini selesai, `ds4ctl run` berhenti dengan pesan "ViGEmBus is not installed" (itu perilaku yang benar).

1. Unduh installer **ViGEmBus v1.22.0** dari halaman Releases resmi `nefarius/ViGEmBus` (jangan dari situs lain). Proyeknya sudah pensiun, tapi rilis terakhir itu yang dipakai.
2. Jalankan installer sebagai Administrator. Reboot kalau diminta.
3. Cek di PowerShell biasa (tanpa admin): `Get-Service ViGEmBus`. Harapan: Status `Running`.

| Tanggal | Windows | Hasil | Catatan |
|---|---|---|---|
| 8 Des 2026 | Windows 11 Pro | Lulus | Afza memasang ViGEmBus v1.22.0; agent mengecek `Get-Service ViGEmBus`: `Running`, start type `System`. |

## Tes 11. Controller Xbox virtual di `joy.cpl` (M4)

```
cargo run -p ds4ctl -- run
```

Biarkan jalan. Tekan `Win+R`, ketik `joy.cpl`. Harapan: muncul **"Controller (Xbox 360 for Windows)"** (selain DS4 aslinya, itu normal sampai HidHide di M6). Pilih yang Xbox 360, klik Properties.

Cek satu per satu dan catat yang salah: tombol A/B/X/Y (Cross/Circle/Square/Triangle), LB/RB (L1/R1), Back (Share), Start (Options), klik stick kiri dan kanan, **D-pad empat arah dan diagonal** (diagonal belum pernah direkam di fixture), stick kiri dan kanan (atas di DS4 harus atas di Xbox), LT/RT (analog penuh), tombol PS (Guide, mungkin tidak tampil di `joy.cpl`). Klik touchpad tidak boleh menekan apa pun.

Ctrl+C di jendela terminal: controller Xbox harus hilang dari `joy.cpl`, lightbar DS4 kembali biru redup, getaran berhenti.

Lakukan di USB dan di Bluetooth. Controller yang dipakai Afza belum pernah dites USB untuk tombol (M2), jadi catat bila USB berbeda dari BT.

| Tanggal | USB/BT | Hasil | Catatan |
|---|---|---|---|
| 8 Des 2026 | USB | Lulus (laporan Afza) | Controller "Xbox 360" muncul di `joy.cpl`. Afza melaporkan "semua benar": tombol, D-pad termasuk diagonal, stick (arah Y), trigger, dan Ctrl+C. Baris `stopped: ...` tidak ditempel. **Bluetooth belum dites di Tes 11.** |
| 8 Des 2026 | Bluetooth | `joy.cpl` lulus (laporan Afza) | Controller Xbox virtual terbaca dan bereaksi di `joy.cpl`. Detail per tombol tidak dirinci; Ctrl+C di BT tidak dilaporkan terpisah. |

## Tes 12. Rumble dari game (M4)

Dengan `ds4ctl run` jalan, buka satu game XInput, atau halaman gamepad tester di browser yang punya tombol vibration (cari "gamepad tester vibration"; pilih controller Xbox 360, bukan DS4 aslinya).

Harapan: DS4 bergetar saat game meminta, berhenti saat game berhenti. Motor besar (getaran berat) dan kecil (halus) bisa dibedakan bila game/tester memisahkan keduanya. Catat apakah getaran sempat **nyangkut** (tidak berhenti setelah game berhenti).

| Tanggal | USB/BT | Game / tester | Hasil | Catatan |
|---|---|---|---|---|
| 8 Des 2026 | USB | hardwaretester.com/gamepad (tester browser) | Lulus (laporan Afza) | Rumble jalan dan berhenti normal, tidak nyangkut. Motor besar vs kecil, kekuatan rendah vs penuh, dan Bluetooth **belum dilaporkan**. |
| 8 Des 2026 | Bluetooth | hardwaretester.com/gamepad | Lulus (laporan Afza) | Percobaan pertama: tester tidak mendeteksi controller (pesan error tidak dicatat, kemungkinan halaman belum fokus/belum ada tombol ditekan, belum dipastikan). Percobaan kedua: screenshot menunjukkan `1: Xbox 360 Controller` (XInput STANDARD GAMEPAD, VIBRATION Yes) dan `2: Wireless Controller` (DS4 asli); tombol "Vibration, 1 sec" dan "Vibration, infinite" berhasil (getar, lalu berhenti), jalur game → ViGEm → DS4 lewat Bluetooth. Tester browser, bukan game sungguhan. |

## Tes 13. Baseline latency (M4, bahan M4b)

Tiap skenario jalan 30 detik atau lebih (satu baris statistik muncul tiap 10 detik di stderr). Jalankan di **USB dan BT**:

```
cargo run -p ds4ctl -- run --scenario idle
cargo run -p ds4ctl -- run --scenario rumble     # sambil game/tester merumble terus
cargo run -p ds4ctl -- run --scenario lightbar   # ds4ctl mengganti warna 10x per detik
```

Selama jalan, gerakkan stick dan tekan tombol supaya report mengalir. Tempel baris yang berbunyi `latency (HID read done -> submitted to backend)` ke agent (kolom `scenario`, `transport`, `count`, `min_us`, `p50_us`, `p99_us`, `max_us`). Yang diukur hanya dari selesai membaca HID sampai state dikirim ke ViGEmBus; radio Bluetooth, polling USB, dan ViGEmBus sendiri tidak diukur. Target PRD §7: p50 < 0,5 ms dan p99 < 2 ms. Angka di atas target bukan kegagalan M4, itu bahan M4b.

| Tanggal | Skenario | USB/BT | count | p50 (µs) | p99 (µs) | max (µs) | Catatan |
|---|---|---|---|---|---|---|---|
| 8 Des 2026 | rumble (run 1) | USB | 18.355 report, 15 jendela | 15 sampai 75 | 35 sampai 245 | 488 | 0 ditolak, 0 pad error, 0 output ditolak. Jendela terburuk: p50 75, p99 245, max 417 (07:11:48). Penyebab naik-turunnya belum diketahui (beban PC lain? rumble aktif?), tidak dikaitkan ke apa pun. |
| 8 Des 2026 | idle | USB | 4.806 report, 4 jendela | 15 sampai 20 | 50 sampai 115 | 140 | 0 ditolak. |
| 8 Des 2026 | rumble (run 2) | USB | 4.952 report, 4 jendela | 15 sampai 20 | 55 sampai 130 | 185 | 0 ditolak. |
| 8 Des 2026 | lightbar | USB | 575 report, 1 jendela | 15 | 50 | 74 | Run hanya ±4,6 detik (satu jendela parsial), kurang dari 30 detik yang diminta: bukan baseline yang layak. |
| 8 Des 2026 | idle / rumble / lightbar (run ulang, 07:20 sampai 07:21 UTC) | USB | 2.397 / 1.941 / 1.442 report | idle 20 sampai 40, rumble 20 sampai 50, lightbar 15 | idle 105 sampai 130, rumble 115 sampai 130, lightbar 29 sampai 55 | idle 208, rumble 159, lightbar 85 | Dikirim sebagai "hasil Bluetooth", tapi log menunjukkan `transport="usb"` dan `vigem backend ready (Usb)`: **ini USB, bukan BT**. Tiap run hanya 3 sampai 20 detik (lightbar ±11 detik, baris `stopped` terpotong). Lightbar kini punya satu jendela penuh (10 detik) di USB. |
| 8 Des 2026 | idle | Bluetooth | 2.339 report, 2 jendela (±12,7 s) | 15 sampai 20 | 45 sampai 130 | 370 | Aktivasi penuh (feature `0x02`/`0x05` ok, output `0x11` via `write`). 0 ditolak. Laju ±184 report/s. |
| 8 Des 2026 | rumble | Bluetooth | 2.202 report, 2 jendela (±12 s) | 15 sampai 20 | 40 sampai 100 | 147 | 0 ditolak. Belum dikonfirmasi apakah rumble aktif selama run. |
| 8 Des 2026 | lightbar | Bluetooth | 4.227 report, 3 jendela (±22,5 s) | 15 | 35 sampai 55 | 96 | 1 report ditolak `bad_crc` (glitch awal setelah aktivasi yang sudah dikenal, dibuang). |

Run Bluetooth: 12 sampai 22 detik, di bawah 30 detik yang diminta, tapi tiap skenario punya ≥1 jendela penuh.

Semua baris: build **debug** (`cargo run` tanpa `--release`), laju report USB ±125/s (1.250 per 10 detik). USB dan Bluetooth. Hanya span "HID read selesai → submit ke ViGEmBus" yang diukur. Waktu penulisan output report (rumble/lightbar) **tidak** masuk span itu, jadi angka ini belum menjawab hipotesis M4b (penulisan output menahan pembacaan berikutnya).

## Tes 14. Baseline M4b: durasi tulis output dan jeda antar report

Tujuan: mengukur yang belum terukur di Tes 13. Span M4 berhenti sebelum output ditulis. Sekarang `ds4ctl run` juga mencatat berapa lama `write_output` berjalan dan seberapa rata jeda antar report, dipisah antara jeda biasa dan jeda setelah iterasi yang menulis. Durasi tulis = tambahan delay yang bisa dialami report berikutnya; jeda setelah tulis yang jadi lebih pendek menandakan report menumpuk.

Jalankan di **USB** dan **Bluetooth**, tiap skenario **60 detik** (Ctrl+C setelah ≥5 baris statistik), sambil menggerakkan stick:

```
cargo run -p ds4ctl -- run --scenario idle
cargo run -p ds4ctl -- run --scenario lightbar
cargo run -p ds4ctl -- run --scenario stress
cargo run -p ds4ctl -- run --scenario rumble     # tester: "Vibration, infinite" (konstan, jadi hanya 1 tulisan)
```

`stress` membuat rumble dan lightbar berubah tiap 2 ms, sehingga session menulis sesering batasnya (5 ms, ≤200 per detik). Controller akan bergetar dan berkedip: pegang longgar. Hentikan dengan Ctrl+C.

Tempel semua baris: `latency (HID read done ...)`, `output writes (duration of write_output)`, dan `gaps between input reads` (ada dua jenis: `kind="plain"` dan `kind="after_write"`), plus baris `stopped: ...`.

| Tanggal | Skenario | USB/BT | write p50/p99/max (µs) | gap plain p50/p99/max (µs) | gap after_write p50/p99/max (µs) | Catatan |
|---|---|---|---|---|---|---|
| 8 Des 2026 | idle | BT | 1 tulisan (224) | p50 1.400 sampai 4.000, p99 28.850 sampai 52.550, max 49.042 sampai 63.738 | tidak ada | Run ±32 detik. Latency read→submit p50 25 sampai 35, p99 70 sampai 90, max 196. |
| 8 Des 2026 | lightbar | BT | 68 sampai 101 tulisan per jendela; p50 240 sampai 250, p99 750 sampai 970, max 805 sampai 970 | p50 3.700 sampai 4.750, p99 27.400 sampai 38.750, max 47.827 sampai 61.869 | p50 1.250 sampai 3.800 (1.250 sampai 1.350 di 3 dari 4 jendela), p99 25.034 sampai 29.051, max 25.034 sampai 33.621 | Latency read→submit p50 20, p99 55 sampai 70, max 154. 1 `bad_crc` awal. |
| 8 Des 2026 | stress | BT | 332 sampai 656 tulisan per jendela; p50 205 sampai 220, p99 330 sampai 550, max 669 sampai 818 | p50 3.800 sampai 5.000, p99 26.300 sampai 61.300, max 36.274 sampai 76.351 | p50 3.750 sampai 3.850, p99 30.000 sampai 57.500, max 40.110 sampai 65.044 | Latency read→submit p50 15 sampai 20, p99 45 sampai 60, max 113. 1 `bad_crc` awal. |
| 8 Des 2026 | rumble (konstan) | BT | 1 tulisan (383) | p50 3.900 sampai 4.750, p99 27.750 sampai 31.100, max 47.993 sampai 52.538 | tidak ada | Seperti diduga, rumble konstan hanya 1 tulisan. Latency read→submit p50 20 sampai 25, p99 70 sampai 75, max 106. |
| 8 Des 2026 | lightbar | USB | 42 sampai 101 tulisan per jendela; min 849, p50 1.950 sampai 1.955, p99 2.210 sampai 2.243, max 2.243 sampai 2.284 | p50 8.000 sampai 8.050, p99 8.350 sampai 8.500, max 8.471 sampai 8.659 (min 7.394 sampai 7.617) | p50 8.000 sampai 8.050, p99 8.275 sampai 8.350, max 8.275 sampai 8.417 (min 7.432 sampai 7.719; satu kasus 4.927 di jendela pertama) | Run ±18,5 detik, 3027 report, 0 ditolak. Latency read→submit p50 25 sampai 30, p99 55 sampai 90, max 147. `idle`, `stress` dan `rumble` USB belum dijalankan. |

**Bluetooth: idle, lightbar, stress, rumble. USB: hanya lightbar** (empat skenario BT, satu USB). Build debug, run 25 sampai 35 detik (di bawah 60 detik yang diminta).

Pembacaan awal (bukan keputusan; keputusan ada di ADR-0002). Di BT:
- Satu `write_output` di BT memakan p50 ±0,2 ms, p99 ≤ 1 ms, max 0,97 ms. Itu batas atas tambahan delay yang bisa dialami report yang tiba saat menulis.
- Jeda antar report **tanpa satu pun tulisan** (idle) sudah punya p99 ±28 ms dan max ±50 ms, sama dengan skenario yang menulis. Jadi lonjakan jeda itu berasal dari link BT/stack Windows (report datang bergerombol: min 10 µs, p50 ±4 ms), bukan dari tulisan kita.
- Jeda setelah tulis tidak lebih panjang dari jeda biasa (p99 dan max sebanding), jadi tidak ada tanda tulisan menahan baca. Di `lightbar`, p50 jeda setelah tulis lebih pendek (±1,3 ms): report datang berdekatan setelah tulisan; penyebabnya belum diketahui dan bukan bukti lag.
- Latency read→submit tetap p99 ≤ 90 µs di semua skenario, termasuk `stress`.
- Di **USB** tulisan jauh lebih lama: `write_output` p50 ±1,95 ms, p99 ±2,24 ms, max 2,28 ms. Tapi report USB datang tiap ±8 ms (jeda biasa p50 8,0 ms, min ±7,4 ms) dan tulisan dimulai tepat setelah satu report dibaca, jadi tulisan selesai sebelum report berikutnya. Jeda setelah tulis sama dengan jeda biasa (p50 8,0 ms, max 8,4 ms): tidak ada tambahan delay yang terukur. Latency read→submit p99 ≤ 90 µs.

## Tes 15. Interval report Bluetooth (PRD D7)

Hanya Bluetooth. Tiap nilai dijalankan terpisah, **dengan controller dimatikan dan dinyalakan di antaranya** (tahan PS ±10 detik sampai lightbar mati, lalu tekan PS sekali), supaya satu nilai tidak mewarisi nilai sebelumnya:

```
cargo run -p ds4ctl -- rate --interval 0
cargo run -p ds4ctl -- rate --interval 4
cargo run -p ds4ctl -- rate --interval 2
cargo run -p ds4ctl -- rate --interval 1
cargo run -p ds4ctl -- rate --interval 0
```

Gerakkan stick sedikit selama 10 detik tiap run. Nilai `0` diulang di akhir untuk melihat apakah urutan berpengaruh. Tempel seluruh output tiap run (baris `interval=... rate=...`, `read gap`, `sensor timestamp delta`, `frame counter skips`). Kalau controller putus atau lightbar mati di tengah run, **berhenti**, catat nilai yang dipakai, dan jangan lanjut ke nilai yang lebih kecil.

Yang dicari: apakah `rate` dan `sensor timestamp delta` berubah mengikuti nilai, apakah stabil (`frame counter skips` rendah, 0 ditolak), dan apakah tombol dan stick masih benar. Perubahan laju saja belum cukup untuk memakainya; keputusan ada di ADR-0002.

| Tanggal | Interval | rate (report/s) | gap p50/p99 (µs) | ts delta p50 | skips | ditolak | Catatan |
|---|---|---|---|---|---|---|---|
| 8 Des 2026 | 0 | 191,7 | 4.006 / 27.612 | 709 | 43 | 1 (`bad_crc`) | Baseline. |
| 8 Des 2026 | 4 | 191,0 | 3.766 / 29.037 | 709 | 54 | 1 (`bad_crc`) | Sama dengan 0. |
| 8 Des 2026 | 2 | 192,0 | 3.811 / 27.538 | 709 | 43 | 0 | Sama dengan 0. |
| 8 Des 2026 | 1 | 182,6 | 3.743 / 35.611 | 709 (p99 2.127, max 6.381) | 101 | 0 | **Sedikit lebih buruk**: laju turun, report yang hilang dua kali lipat. |
| 8 Des 2026 | 0 (ulang) | 193,9 | 3.903 / 30.077 | 709 | 27 | 1 (`bad_crc`) | Urutan tidak berpengaruh. |

Hasil: **nilai interval 1, 2, 4 tidak mengubah laju report di DS4 v2 ini lewat BT.** Median delta timestamp sensor controller sama (709) untuk semua nilai, dan laju tetap ±182 sampai 194/s. Interval 1 malah menambah report yang hilang (101 vs 27 sampai 54). Controller tidak putus dan tombol/stick tidak dicek terpisah. Kesimpulan untuk PRD D7: bit interval tidak terbukti berguna, jadi **tidak dipakai**. |

## Tes 16. Tray dan jendela pengaturan (M5)

Prasyarat: ViGEmBus terpasang, tidak ada `ds4tray.exe` lain yang jalan. Build release dulu; `ds4tray-settings.exe` harus ada di folder yang sama dengan `ds4tray.exe`:

```
cargo build --release -p ds4tray -p ds4tray-settings
```

Jalankan (tidak ada jendela konsol; ikon muncul di tray, mungkin di balik panah ^):

```
.	arget
elease\ds4tray.exe
```

Langkah dan yang diperhatikan:

1. **Tanpa controller.** Ikon hanya garis tepi abu, tanpa badge. Tooltip `DS4Tray · No controller`. Klik kanan: label `No controller connected`, `Settings…`, `Open config`, `Reload config`, `Open log folder`, `Exit`.
2. **Colok USB.** Dalam ±2 detik ikon berganti (badge colokan), tooltip `DS4Tray · DS4 v2 · USB · NN%`, dan `joy.cpl` menampilkan satu Xbox 360 Controller yang bergerak benar.
3. **Settings….** Jendela terbuka dengan nama controller, koneksi, dan baterai. Klik `Settings…` lagi: tidak boleh muncul jendela kedua. Catat RAM proses `ds4tray-settings` saat terbuka (Task Manager, tab Details, kolom Memory (private working set)) dan RAM `ds4tray` saat jendela tertutup. Tutup jendela: prosesnya harus hilang.
4. **Bluetooth.** Cabut USB, nyalakan controller lewat BT: ikon berganti (badge lingkaran), tetap satu pad virtual. Baterai di tooltip dan jendela harus masuk akal.
5. **Config.** `Open config` membuka Notepad. Ubah `rumble_strength` menjadi `0.3`, simpan, `Reload config`: rumble di tester browser jadi lebih lemah tanpa restart. Rusak-kan file (hapus tanda `]` di `[general]`), `Reload config`: harus muncul toast `config problem` dan app tetap jalan dengan default.
6. **Exit.** Pilih `Exit`: ikon hilang, pad virtual hilang dari `joy.cpl`, lightbar kembali biru redup, dan `Get-Process ds4tray` tidak menemukan apa pun.
7. **Instance ganda.** Jalankan `ds4tray.exe` dua kali: yang kedua keluar sendiri dan memunculkan toast `already running`.
8. **Startup dan RAM tray.** Catat berapa detik sampai ikon muncul (target < 1 detik) dan RAM `ds4tray` (target < 30 MB, jendela tertutup).

Kalau ada langkah yang gagal, salin juga isi folder log (`Open log folder`, berkas terbaru).

Hasil agent, 8 Des 2026, di PC Afza dengan DS4 v2 di USB (build release; agent mengklik menu tray lewat simulasi mouse, jadi Afza tidak perlu mengetes ulang langkah yang tercatat lulus):

| Langkah | Hasil | Bukti |
|---|---|---|
| 1 Menu dan tooltip | Lulus (keadaan terhubung) | Tooltip `DS4Tray · DS4 v2 · USB · 95% (charging)` terbaca lewat UI Automation. Menu: label, `Settings…`, `Open config`, `Reload config`, `Open log folder`, `Exit` (screenshot). Keadaan "No controller" belum dilihat di tray sungguhan. |
| 2 Colok USB | Sebagian | Pad `Xbox 360 Controller for Windows` muncul; controller terhubung ±0,9 detik setelah start. Tombol dan stick di `joy.cpl` tidak dicek agent (butuh tangan). |
| 3 Settings… | Lulus | Terbuka dari menu tray; menampilkan `DS4 v2 · USB · 95% · charging` (screenshot). Klik kedua tidak membuat jendela kedua. RAM jendela terbuka: working set 86 sampai 88 MB, private ±94 MB (empat peluncuran, stabil). Penutupan lewat tombol X belum dicoba; proses dihentikan lewat `Stop-Process`. |
| 4 Bluetooth | Belum | Butuh tangan Afza. |
| 5 Config | Sebagian | `Reload config` lewat menu jalan (log `config reloaded`). Config rusak: log `config reload: ... not valid`, toast `DS4Tray: config problem` tampil (screenshot), tray tetap jalan. Config asli dipulihkan (dicek identik). Rumble 0,3 di tester browser belum dicoba. |
| 6 Exit | Sebagian | Pad virtual hilang (1 menjadi 0), proses `ds4tray` hilang, `status.toml` terhapus, log `session ended: 24496 reports ... pad errors 0, refused output reports 0` tanpa peringatan. Lightbar kembali biru belum dilihat. Exit memakan ±2,3 detik antara `exiting` dan sesi berakhir (penyebab belum diselidiki; kemungkinan unplug ViGEm). |
| 7 Instance ganda | Lulus | Instance kedua keluar sendiri (kode 0), tetap satu proses. Tampilan toast "already running" belum dilihat. |
| 8 Startup dan RAM | Lulus | `status.toml` muncul 313 ms setelah start. RAM `ds4tray` (jendela tertutup): working set 16,6 MB, private 6,3 MB (target < 30 MB). |

Run ulang agent (8 Des 2026, setelah controller sempat tercabut tidak sengaja), build release yang sama:
- **Cabut dan colok USB saat tray jalan (tidak sengaja, tercatat di log):** sesi berakhir dengan `reading from the controller failed ... os error 1167`, tray tetap hidup, dan ±40 detik kemudian saat dicolok lagi `controller connected: DS4 v2 (Usb)` dan pad virtual terbentuk lagi (1 pad). Sesi butuh ±2,7 detik untuk berakhir setelah cabut.
- Settings… dari tray: dibuka (87,5 MB working set, 96 MB private), klik kedua tidak membuat jendela kedua, ditutup dengan `WM_CLOSE` (sama dengan tombol X): proses hilang.
- Reload config valid dan config rusak (toast tampil, tray hidup, config asli dipulihkan identik), instance kedua ditolak (kode 0).
- Exit: ±1,5 detik termasuk membuka menu; antara `exiting` dan sesi berakhir hanya 13 ms (run pertama 2,3 detik, jadi lambatnya Exit tidak konsisten). Pad 1 menjadi 0, `status.toml` terhapus.
- Start ulang: `status.toml` ada 98 ms setelah start, pad terbentuk lagi, tray 16,5 MB working set (6,3 MB private).
- Catatan: nama aksesibilitas ikon tray di Windows menumpuk teks tooltip lama dan baru (`No controller DS4Tray · DS4 v2 ...`); hanya ada satu ikon dan satu proses. Tooltip yang tampil saat di-hover belum dilihat agent.

Temuan dari pengetesan ini: berkas config yang disimpan editor dengan BOM UTF-8 ditolak parser; diperbaiki (BOM dibuang) dan pesan toast dipendekkan ke baris pertama.

Satu kejadian tak terjelaskan: sekali dari lima peluncuran jendela pengaturan, prosesnya hilang dalam ±2 detik tanpa jejak crash (tidak ada peristiwa Application Error, tidak ada log panic). Peluncuran ulang 4 kali berikutnya stabil. Kemungkinan jendela ditutup manual; belum terbukti.

Sisa untuk Afza (sudah dikerjakan, lihat baris terakhir tabel): langkah 4 (Bluetooth), tombol dan stick di `joy.cpl`, rumble setelah Reload config (`rumble_strength = 0.3`), dan lightbar kembali biru setelah Exit.

| Tanggal | Langkah | Hasil | Catatan |
|---|---|---|---|
| 8 Des 2026 | 1, 3, 7, 8 | lulus (agent) | Lihat tabel di atas. |
| 8 Des 2026 | 2, 5, 6 | sebagian (agent) | Sisa butuh tangan Afza. |
| 8 Des 2026 | 2 (tombol dan stick di `joy.cpl`), 4 (Bluetooth lewat tray), 5 (rumble setelah Reload config), 6 (lightbar kembali biru setelah Exit) | lulus (laporan Afza) | Afza menjawab "semua lulus" tanpa angka tambahan; tidak ada log atau catatan rinci. |

## Tes 17. HidHide (M6)

Prasyarat, dikerjakan Afza karena butuh admin: unduh HidHide **v1.5.230** dari `https://github.com/nefarius/HidHide/releases/tag/v1.5.230.0`, jalankan installer, **restart Windows**. Setelah itu agent bisa menjalankan sebagian besar langkah di bawah sendiri (log, kill proses, cek tester); yang butuh tangan Afza hanya mencolok controller dan melihat tester.

Jalankan `.\target\release\ds4tray.exe` (build terbaru), HidHide Configuration Client **tertutup**, centang "Hide original DS4 (HidHide)" aktif.

1. **Sembunyi.** Colok DS4. Log berisi `controller hidden from other programs`, dan salah satu dari: (a) tanpa baris lain (session blacklist dipakai), atau (b) `HidHide has no session blacklist; using the persistent one` lalu berkas `%LOCALAPPDATA%\DS4Tray\hidden.toml` ada. Di `https://hardwaretester.com/gamepad` dan `joy.cpl` hanya ada **Xbox 360 Controller**, tidak ada "Wireless Controller". Rumble dan input tetap jalan.
2. **Exit.** Pilih Exit: DS4 asli muncul lagi di tester (cabut-colok kalau belum), `hidden.toml` hilang.
3. **Kill paksa.** Jalankan lagi, tunggu sembunyi, lalu `Stop-Process -Name ds4tray -Force`. Mode session: DS4 langsung terlihat lagi. Mode permanen: DS4 tetap tersembunyi; jalankan DS4Tray lagi, log berisi `released 1 device(s) a previous run left hidden`, lalu DS4 disembunyikan lagi oleh run baru. Exit: terlihat.
4. **Restore DS4.** Saat tersembunyi, pilih Restore DS4: centang "Hide original DS4" hilang dan DS4 terlihat lagi. Centang lagi: tersembunyi lagi.
5. **Sibuk.** Buka HidHide Configuration Client, lalu colok DS4: log `cannot hide the controller: HidHide is in use ...`. Tutup client: dalam ±2 detik DS4 tersembunyi.
6. **Saklar global mati.** Di HidHide Configuration Client matikan "Enable device hiding", tutup client, jalankan DS4Tray: toast `HidHide is switched off`, DS4Tray tidak menyalakannya.
7. **Tanpa admin.** Semua langkah di atas berjalan dari PowerShell biasa (bukan "Run as administrator").
8. **Daftar lain utuh.** Kalau ada entri lain di tab Devices/Applications HidHide sebelum tes, entri itu masih ada setelah tes. Kalau DS4 sudah dicentang manual sebelum tes, centangnya harus tetap ada setelah Exit (DS4Tray hanya menghapus entri yang ia tambahkan sendiri).

Kalau log terus mengulang `cannot hide the controller: HidHide request failed ...`, deteksi cadangan (session → permanen) tidak mengenali jawaban driver: kirim baris log itu ke agent.

| Tanggal | Langkah | Hasil | Catatan |
|---|---|---|---|
| 8 Des 2026 | tanpa HidHide | lulus (agent) | HidHide belum terpasang: toast `HidHide is not installed` tampil sekali saat start (screenshot), log tidak berulang, controller BT tetap tersambung dan dipetakan. Menu menampilkan "Hide original DS4 (HidHide)" (tercentang) dan "Restore DS4". |
| 8 Des 2026 | instance ID | lulus (agent) | `cargo test -p app-core --test instance_id -- --ignored` dengan DS4 v2 lewat Bluetooth: ID dari path HID cocok dengan salah satu device HIDClass di `Get-PnpDevice`, diawali `HID\` dan memuat `054C`. ID tidak dicetak. |
| 8 Des 2026 | 1 sampai 7 | lulus (agent, HidHide v1.5.230 dipasang Afza, Windows sudah restart) | Lihat catatan di bawah tabel. |
| 8 Des 2026 | reconnect saat tersembunyi | lulus (Afza mencabut-colok USB tiga kali, agent membaca log) | Tiap kali `controller connected: DS4 v2 (Usb)` dalam ±4 detik walau ID USB ada di blacklist, jadi whitelist exe tray bekerja. Setelahnya `ds4ctl` tetap tidak melihat DS4 dan pad Xbox ada 1. |
| | tester browser | | Belum dilaporkan Afza. |

Catatan run 8 Des 2026 (DS4 v2, Bluetooth lalu USB, tray release dijalankan lewat Explorer sehingga **tidak admin**, dicek lewat token proses; shell agent sendiri ternyata admin, jadi run tray sebelumnya dari shell tidak membuktikan apa-apa soal admin):
- Saklar global HidHide mati setelah instalasi (bawaan): log `hiding: TurnedOff`, tray tidak menyalakannya. Afza menyalakannya di HidHide Configuration Client; tray mendeteksinya tanpa restart (`hiding: Waiting`).
- **Langkah 5 (sibuk):** DS4 tersambung saat client masih terbuka: `HidHide is in use ...`, lalu 8 detik kemudian berhasil.
- **v1.5.230 tidak punya session blacklist:** log `HidHide has no session blacklist; using the persistent one`. Deteksi cadangan bekerja.
- **Langkah 1:** `ds4ctl list` (program lain, bahkan dijalankan admin) tidak lagi melihat DS4, sementara tray tetap membaca report dan pad Xbox virtual ada (1). Saat Afza mencolok USB, sesi pindah ke USB dan instance USB juga tersembunyi (`hidden.toml` berisi 2 ID: BT dan USB).
- **Langkah 4:** Restore DS4 lewat menu: DS4 terlihat lagi, `hidden.toml` hilang, `hide_physical = false` tersimpan. Centang lagi: tersembunyi lagi.
- **Langkah 2:** Exit: DS4 terlihat lagi, `hidden.toml` hilang, pad 0, log sesi tanpa peringatan.
- **Langkah 3:** kill paksa saat tersembunyi: DS4 tetap tersembunyi dan `hidden.toml` tetap ada (diduga, tanpa session blacklist). Start berikutnya: `released 1 device(s) a previous run left hidden`, lalu tersambung dan disembunyikan lagi. Exit: terlihat.
- **Langkah 6:** toast `HidHide is switched off` dipicu saat saklar mati (log `TurnedOff`); tampilan toast tidak di-screenshot.
- **Langkah 7:** semua di atas oleh tray tanpa admin.
- **Langkah 8:** daftar HidHide Afza tidak berisi entri lain, jadi hanya dites dengan HidHide palsu (`an_entry_the_user_made_is_never_removed`).
- **Belum:** lihat di tester browser atau game SDL/Steam bahwa hanya Xbox 360 Controller yang tampil (bukti sejauh ini: `ds4ctl`, yang juga membaca lewat hidapi seperti SDL, tidak melihat DS4).


