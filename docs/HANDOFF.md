# HANDOFF — DS4Tray

> Catatan serah-terima antar sesi. Diperbarui 8 Desember 2026 (setelah M3). Bukan sumber kebenaran progres (itu `docs/PLAN.md`); ini konteks supaya sesi berikutnya tidak mulai dari nol. Perbarui atau hapus setiap kali tugasnya berganti.

## 1. Posisi proyek

- Repo `F:\Project\Dualshock 4 Drivers`, branch `main`, remote `https://github.com/FathirAfza/DS4-driver.git`. Commit terakhir `417d4e4`, CI (Windows, portable-core Linux, licenses) hijau. `gh` tidak terpasang: status CI dicek lewat API publik GitHub dengan `curl` (`/repos/FathirAfza/DS4-driver/actions/runs?head_sha=<sha>`).
- **M0, M1, M3 selesai** dan tercentang di PLAN §7 berdasarkan bukti. **M2 belum ditutup:** kode dan sebagian hardware sudah, tinggal capture `usb_buttons`, `usb_sticks`, `usb_triggers`, `usb_touch` (butuh tangan Afza) dan konfirmasi rumble USB. Fixture `usb_idle` dan `usb_calibration` sudah ada. **Tidak ada fixture USB yang boleh dikarang.**
- `ds4tray-docs.zip` masih untracked (salinan lama, isinya lebih tua dari repo). Penghapusan sempat diblokir permission; Afza bisa menghapusnya sendiri: `! rm "F:/Project/Dualshock 4 Drivers/ds4tray-docs.zip"`.
- Crate yang sudah berisi kode: `ds4-proto` (parse/build/CRC/kalibrasi), `ds4-hid` (enumerasi, device, aktivasi BT, counter), `apps/ds4ctl`. **Masih stub kosong:** `ds4-map`, `vpad`, `app-core`, `hidhide-client`, `apps/ds4tray`.
- **ViGEmBus belum terpasang** di PC Afza (tidak ada service `ViGEmBus`). Itu installer admin: agent tidak boleh menjalankannya (AGENTS.md). Tulis langkahnya untuk Afza sebelum bagian hardware M4.

## 2. Fakta hardware yang sudah terbukti (DS4 v2, `054c:09cc`, 8 Des 2026)

Controller Afza: product "Wireless Controller", REL `0100` di USB dan `0000` di Bluetooth. Original atau clone belum diketahui.

**USB**
- Output `0x05` (32 B). `valid_flag0` harus `0x03` (motor + LED) agar lightbar menyala. `0x07` dengan waktu blink 0/0 dan `0xFF` membuat lightbar mati; `0x02` saja tidak menyala. Maka flag blink hanya diset kalau `blink_on`/`blink_off` tidak nol (`build_output`).
- Input `0x01` 64 B. Fixture idle dan kalibrasi (`0x02`, 37 B) lolos test.

**Bluetooth**
- Aktivasi (`Ds4Device::activate_bluetooth`): baca feature `0x02` lalu `0x05` (buffer 64 diterima Windows), kirim output `0x11`, tunggu report `0x11`. Mode penuh bertahan sampai putus. Satu pembacaan feature yang sukses sepertinya cukup (hanya dua data).
- Report masuk `0x11` datang dengan buffer 128 B karena Windows mem-pad ke panjang report (CRC di byte 74..78 tetap di tempatnya). Parser butuh `len >= 78`.
- CRC input seed `0xA1` terbukti (±99,8% lolos, 16.000+ report); CRC feature seed `0xA3` terbukti pada kalibrasi BT 41 B. Satu report awal kadang gagal CRC (4 dari 6 capture, indeks 1 dan 6, CRC tersimpan sama dengan CRC report tetangga): dibuang, bukan salah seed.
- `hidapi::write` untuk output 78 B mengembalikan **547** (padded), bukan 78: cek "short write" hanya untuk `sent < len`. `HidD_SetOutputReport` untuk 78 B ditolak Windows (error 87), jadi fallback itu tidak berguna untuk report ini.
- Pembacaan feature kadang gagal `os error 170` (resource in use) saat reconnect: sudah di-retry (5×100 ms) dan aktivasi diulang satu kali. Perbaikan ini belum teruji pada kasus sibuk yang asli.
- Putus terlihat sebagai `os error 1167` (device not connected) atau 5 detik tanpa report. Controller mati sendiri kalau lama tanpa input (Afza sempat lupa menyalakannya lagi).
- Lightbar dan rumble BT terbukti (flag `0x03`, RGB di `[8..11]`, motor di `[6]` kecil dan `[7]` besar). Warna bertahan setelah handle ditutup. Kecil vs besar belum dibedakan oleh Afza secara terpisah.
- `hw_control` tetap `0xC0`; 6 bit bawah (interval) belum boleh disentuh sampai M4b dan ADR-0002.
- Reconnect 20×: 20 sesi, 0 gagal, 19 mode penuh, 1 minimal. Waktu report pertama rata-rata 301 ms. Mode degradasi (report minimal `0x01`) terbukti di hardware.

## 3. API yang dipakai M4

- `ds4-proto`: `parse_input(report, Transport) -> Result<Parsed, ParseError>`; `Parsed::{Full(InputState), Minimal(BasicState)}`; `BasicState {lx,ly,rx,ry,buttons,dpad,l2,r2,counter}`; `Buttons` (konstanta `SQUARE`..`TOUCHPAD`, `contains`), `Dpad` (9 nilai); `OutputState {motor_large, motor_small, led: Rgb, blink_on, blink_off}`; `build_output(&OutputState, Transport, &mut [u8;78]) -> usize`.
- `ds4-hid`: `Ds4Hid::{new,refresh,list(&DeviceFilter, all),open}`; `Ds4Device::{transport,resolve_transport,read_input,send_output,read_calibration,activate_bluetooth,output_method}`; `ReportCounters`, `LinkMode`, `Activation`.
- Pola di `apps/ds4ctl/src/commands.rs`: `open()`, `prepare()` (resolve transport + aktivasi BT), `idle_output()` (lightbar `0,0,64`). Catatan: `rumble`, `dump`, dan `calib` menimpa lightbar dengan biru redup itu.
- Kalibrasi stick/IMU tidak dipakai (`parse_calibration` hanya menyimpan byte mentah, tanpa cek CRC).
- Keputusan lama: `Feedback` dipindah ke `ds4-map` (PLAN §4), jadi tidak ada siklus `vpad` ↔ `ds4-map`.

## 4. Jebakan lingkungan

- Shell Bash di sesi ini tidak punya `cargo` di PATH. Pakai PowerShell dengan `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"` (atau `export PATH` di Bash). Di PowerShell 5.1, `>` menulis UTF-16: pakai `--out`. Jangan campur sintaks Bash ke PowerShell.
- Cargo 1.100.1 punya lint `unused_dependencies` yang gagal dengan `-D warnings`: tambahkan dependency antar-crate hanya saat benar-benar dipakai.
- Clippy pedantic + `unwrap_used`/`expect_used`: helper di integration test tidak dikecualikan (pakai `unwrap_or_else(|e| panic!(..))`); struct ≤ 8 byte (mis. `OutputState`) harus dioper by value; `unnecessary_wraps`, `doc_markdown` (nama baru masuk `doc-valid-idents` di `clippy.toml`).
- `cargo-deny` 0.22.3: allowlist MIT, Apache-2.0, BSD-2/3, Zlib, ISC, Unicode-3.0. MPL-2.0 sengaja tidak masuk: `directories` → `option-ext` (MPL-2.0), jadi hindari `directories`. Pilihan UI yang sudah dicek: `winit` 0.30.13 (stable; 0.31 masih beta) + `tray-icon` 0.28.
- Cek versi terbaru `vigem-client`, `crossbeam-channel` dan feature `unstable_xtarget_notification` sebelum mem-pin; lisensinya harus lolos `cargo deny`.

## 5. Keputusan yang masih terbuka

1. **ViGEmBus**: Afza yang memasang (admin). Perlu langkah tertulis dan cek bahwa service `ViGEmBus` berjalan sebelum tes `joy.cpl`.
2. Crate toast notification Windows belum dipilih (FR-07, FR-14, US-5, US-6): putuskan sebelum M5, cek lisensi.
3. ADR belum ditulis: `0002` mode latensi rendah (M4b), `0003` teknologi jendela pengaturan (awal M5). PRD D7: bit poll-rate BT tidak ada di RESEARCH §6, **jangan ditebak**.
4. `PROMPTS.md` prompt 1 menyuruh M0+M1 sekaligus (salah, sudah lewat) dan belum punya prompt M4b.
5. Desain figcraft (`F:\MCP and Skills\figcraft\workspace\DS4Tray-design.figcraft`): ekspor ke `assets/`, alat `.ico`, mock mode gelap belum dikerjakan. Jangan timpa `AppName-design.figcraft`. figcraft harus dibuka (`figcraft.exe --control 47800`) **sebelum** sesi Claude Code dimulai.
6. M2 menunggu empat capture USB dan konfirmasi rumble USB dari Afza.

## 6. Tugas berikutnya: M4

Kerjakan **M4 saja** (PLAN §7): `ds4-map` (mapping default §5, axis, deadzone radial, remap, rumble scale), trait `Backend`/`VirtualPad` + `NullBackend`, `ViGEmBackend`, session thread (read → parse → map → update; rumble game → output report), metrik latency (baseline untuk M4b), `ds4ctl run` headless. Hot path tanpa alokasi per report, tanpa lock yang diperebutkan, tanpa async runtime (AGENTS.md).

Aturan proses (CLAUDE.md): mulai dengan **rencana singkat dan tunggu OK Afza** sebelum mengubah file; satu milestone per sesi; jalankan `fmt` + `clippy -D warnings` + `test` + `cargo deny` sebelum bilang selesai; jangan centang checklist tanpa bukti hardware bila disyaratkan; laporan akhir ≤ 10 baris format "Laporan ke Afza". Chat Bahasa Indonesia santai; kode, komentar, commit, README dalam English; commit Conventional Commits.

## 7. Prompt siap tempel untuk sesi M4

```text
Baca docs/HANDOFF.md, AGENTS.md, docs/PRD.md, docs/PLAN.md (§2 sampai §5, §7 bagian M4 dan M4b), docs/RESEARCH.md, lalu F:\Project\Instruction Claude code.txt. Kerjakan M4 saja; jangan lanjut ke M4b atau M5.

Mulai dengan rencana singkat dan tunggu OK sebelum mengubah file apa pun: file yang disentuh, versi crate yang akan dipin (cek vigem-client dan crossbeam-channel terbaru, lisensinya lolos cargo deny), desain session thread tanpa alokasi per report, cara mengukur latency, dan langkah ViGEmBus yang harus Afza kerjakan sendiri (belum terpasang, jangan dijalankan agent). Pisahkan fase A (kode + test dengan NullBackend dan report sintetis atau fixture di fixtures/) dari fase B (tes hardware Afza di joy.cpl dan satu game XInput).

Jangan menjalankan perintah yang butuh admin. Jangan centang M4 sebelum bukti hardware ada. Setelah OK: kerjakan, jalankan fmt + clippy + test + cargo deny, commit kecil, push, cek CI, lalu laporkan dengan format "Laporan ke Afza".
```
