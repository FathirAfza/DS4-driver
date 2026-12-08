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
