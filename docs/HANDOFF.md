# HANDOFF — DS4Tray

> Catatan serah-terima antar sesi. Diperbarui 8 Desember 2026 (setelah M4). Bukan sumber kebenaran progres (itu `docs/PLAN.md`); ini konteks supaya sesi berikutnya tidak mulai dari nol. Perbarui atau hapus setiap kali tugasnya berganti.

## 1. Posisi proyek

- Repo `F:\Project\Dualshock 4 Drivers`, branch `main`, remote `https://github.com/FathirAfza/DS4-driver.git`. `gh` tidak terpasang: status CI dicek lewat API publik GitHub dengan `curl` (`/repos/FathirAfza/DS4-driver/actions/runs?head_sha=<sha>`).
- **Commit M4 masih lokal, belum di-push** (`git push` sempat ditolak oleh permission; Afza bisa mengetik `! git push`). CI untuk commit M4 belum dicek: setelah push, cek hasilnya (windows, portable-core Linux `-p ds4-proto -p ds4-map`, licenses).
- **M0, M1, M3, M4 selesai** dan tercentang di PLAN §7 berdasarkan bukti. **M2 belum ditutup:** tinggal capture `usb_buttons`, `usb_sticks`, `usb_triggers`, `usb_touch` (butuh tangan Afza) dan konfirmasi rumble USB lewat `ds4ctl rumble`. **Tidak ada fixture USB yang boleh dikarang.** (Jalur USB sudah terbukti lewat `joy.cpl` dan tester browser di M4.)
- Crate yang berisi kode: `ds4-proto`, `ds4-map` (mapping, deadzone, remap, rumble scale, `FeedbackMailbox`), `ds4-hid`, `vpad` (`NullBackend`, `ViGEmBackend`), `app-core` (session loop, histogram latency; belum ada ControllerManager/config), `apps/ds4ctl` (+ `run`). **Masih stub kosong:** `hidhide-client`, `apps/ds4tray`.
- **ViGEmBus v1.22.0 terpasang** (Afza, 8 Des 2026; service `Running`, start type `System`). File installer yang sempat terekstrak ke root repo sudah dihapus. Jangan menaruh binary driver di repo.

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


**Hasil M4 (USB dan BT, build debug)**
- `ds4ctl run` stabil (hingga 18.355 report, 0 pad error, 0 output ditolak). Latency span "HID read selesai → submit ke ViGEmBus": USB p50 15 sampai 75 µs, p99 29 sampai 245 µs, max 488 µs; BT p50 15 sampai 20 µs, p99 35 sampai 130 µs, max 370 µs. Laju report: USB ±125/s, BT ±184/s. Detail di `HARDWARE_TEST` Tes 13.
- Span itu **tidak** memuat waktu tulis output (dihitung setelah `pad.update`), jadi hipotesis M4b ("tulis output menahan baca berikutnya") belum diuji. Baseline M4b perlu: durasi `write_output` per skenario dan jeda antar report (inter-arrival jitter).
- Run latency yang ada pendek (12 sampai 150 detik). Skenario `rumble` belum tentu aktif selama run; catat kondisi nyata saat M4b.
- Tester browser `hardwaretester.com/gamepad` melihat `Xbox 360 Controller` (VIBRATION Yes) dan DS4 asli; percobaan pertama di BT sempat tidak mendeteksi (penyebab tidak dicatat, kemungkinan fokus halaman). Rumble BT lewat jalur game → ViGEm lulus lewat tester itu. Game XInput sungguhan belum dicoba.
- Diagonal D-pad belum pernah direkam sebagai fixture, tapi lolos di `joy.cpl` (laporan Afza).

## 3. API yang dipakai M4b

- `ds4-proto`: `parse_input`, `Parsed`, `BasicState`, `OutputState {motor_large, motor_small, led: Rgb, blink_on, blink_off}`, `build_output(&OutputState, Transport, &mut [u8;78]) -> usize`.
- `ds4-map`: `map(&BasicState, &Profile) -> XState`, `Profile` (field publik, `remap`), `rumble_to_output(Feedback, &Profile) -> Motors{large, small}`, `FeedbackMailbox` (`post`/`latest`, satu `AtomicU32`).
- `vpad`: `Backend::connect_pad(FeedbackMailbox)`, `VirtualPad::update(&XState)`, `NullBackend::{new, recording}` + `NullLog`, `ViGEmBackend` (`#[cfg(windows)]`). Thread notifikasi rumble milik `vigem-client`; `Drop` melepas pad lalu join thread maksimal 1 detik.
- `app-core`: `session::run(io, transport, pad, feedback, controls, cfg) -> Result<SessionReport, SessionError>`; `ReportIo` (diimplementasi `Ds4Device`, dan fake di `tests/pipeline.rs`); `Controls` (stop + lightbar atomik); `SessionConfig` (read timeout 100 ms, `min_write_interval` 5 ms, silence 5 s, latency 10 s); `LatencyWindow` (histogram 5 µs, 0 sampai 10 ms).
- Tulis output di `session::run` masih **satu thread dengan loop baca** (`OutputSync::sync`, di akhir tiap iterasi). Itulah yang diubah M4b.
- `ds4-hid`: `Ds4Hid`, `Ds4Device::{transport, read_input, send_output, activate_bluetooth, ...}`; pola `open()`/`prepare()`/`idle_output()` di `apps/ds4ctl/src/commands.rs`; `apps/ds4ctl/src/run.rs` memakai semuanya.
- Kalibrasi stick/IMU tidak dipakai.

## 4. Jebakan lingkungan

- Shell Bash di sesi ini tidak punya `cargo` di PATH. Pakai PowerShell dengan `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"` (atau `export PATH` di Bash). Di PowerShell 5.1, `>` menulis UTF-16: pakai `--out`. Jangan campur sintaks Bash ke PowerShell.
- Cargo 1.100.1 punya lint `unused_dependencies` yang gagal dengan `-D warnings`: tambahkan dependency antar-crate hanya saat benar-benar dipakai.
- Clippy pedantic + `unwrap_used`/`expect_used`: helper di integration test tidak dikecualikan (pakai `unwrap_or_else(|e| panic!(..))`); struct ≤ 8 byte (mis. `OutputState`) harus dioper by value; `unnecessary_wraps`, `doc_markdown` (nama baru masuk `doc-valid-idents` di `clippy.toml`).
- `cargo-deny` 0.22.3: allowlist MIT, Apache-2.0, BSD-2/3, Zlib, ISC, Unicode-3.0. MPL-2.0 sengaja tidak masuk: `directories` → `option-ext` (MPL-2.0), jadi hindari `directories`. Pilihan UI yang sudah dicek: `winit` 0.30.13 (stable; 0.31 masih beta) + `tray-icon` 0.28.
- Terpin di M4: `vigem-client` 0.1.4 (+`winapi` 0.3), `tracing` 0.1, `tracing-subscriber` 0.3 (fmt saja), `ctrlc` 3.5; semuanya lolos `cargo deny`. `crossbeam-channel` 0.5.17 belum ditambahkan (belum ada pemakainya; masuk di M5).
- Struct update `..Profile::default()` hanya jalan karena field `targets` dibuat publik. Jangan kembalikan jadi privat tanpa konstruktor.
- Edit dokumen dengan skrip Python: cari anchor di **dalam** bagian yang dituju (jangan `s.index` global), pernah salah sasaran dan menimpa M2 sampai M4.

## 5. Keputusan yang masih terbuka

1. Crate toast notification Windows belum dipilih (FR-07, FR-14, US-5, US-6): putuskan sebelum M5, cek lisensi.
2. ADR belum ditulis: `0002` mode latensi rendah (M4b), `0003` teknologi jendela pengaturan (awal M5). `0004` (mailbox rumble) sudah ada. PRD D7: bit poll-rate BT tidak ada di RESEARCH §6, **jangan ditebak**.
3. `PROMPTS.md` prompt 1 menyuruh M0+M1 sekaligus (salah, sudah lewat) dan belum punya prompt M4b.
4. Desain figcraft (`F:\MCP and Skills\figcraft\workspace\DS4Tray-design.figcraft`): ekspor ke `assets/`, alat `.ico`, mock mode gelap belum dikerjakan. Jangan timpa `AppName-design.figcraft`. figcraft harus dibuka (`figcraft.exe --control 47800`) **sebelum** sesi Claude Code dimulai.
5. M2 menunggu empat capture USB dan konfirmasi rumble USB via `ds4ctl rumble`.
6. Push commit M4 dan cek CI (lihat §1).

## 6. Tugas berikutnya: M4b

Kerjakan **M4b saja** (PLAN §7): (1) baseline per skenario, **termasuk durasi tulis output dan jeda antar report** (tambah pengukuran itu dulu, karena span M4 tidak memuatnya); (2) riset bit poll-rate BT (PRD D7) hanya dari sumber yang boleh dibaca (SDL, dokumentasi hid-playstation); jangan menebak, minta capture Afza kalau tidak terkonfirmasi; (3) tulis `docs/adr/0002-mode-latensi-rendah.md` dan **tunggu OK Afza sebelum mengubah session thread**; (4) implementasi sesuai ADR (penulis output terpisah + mailbox `OutputState` terbaru, lightbar Auto hanya menulis saat level berubah, prioritas thread + timer 1 ms dengan `unsafe` Win32 ber-`// SAFETY:`, flag `latency.low_latency_*`); (5) ukur ulang dan bandingkan. Baseline M4 sudah memenuhi target PRD §7 di USB dan BT, jadi ADR boleh menyimpulkan mode ini tidak perlu atau no-op; jangan klaim perbaikan tanpa angka.

Aturan proses (CLAUDE.md): mulai dengan **rencana singkat dan tunggu OK Afza** sebelum mengubah file; satu milestone per sesi; jalankan `fmt` + `clippy -D warnings` + `test` + `cargo deny` sebelum bilang selesai; jangan centang checklist tanpa bukti hardware bila disyaratkan; laporan akhir ≤ 10 baris format "Laporan ke Afza". Chat Bahasa Indonesia santai; kode, komentar, commit, README dalam English; commit Conventional Commits dengan trailer `Co-Authored-By` dari system reminder.

## 7. Prompt siap tempel untuk sesi M4b

```text
Baca docs/HANDOFF.md, AGENTS.md, docs/PRD.md, docs/PLAN.md (§3, §7 bagian M4 dan M4b), docs/RESEARCH.md §6, lalu F:\Project\Instruction Claude code.txt. Kerjakan M4b saja; jangan lanjut ke M5.

Mulai dengan rencana singkat dan tunggu OK sebelum mengubah file: cara mengukur durasi tulis output dan jeda antar report, sumber riset bit poll-rate BT yang boleh dibaca, isi ADR-0002, dan skenario ukur ulang yang harus Afza jalankan (USB dan BT; idle, rumble terus-menerus, lightbar berubah, masing-masing >= 30 detik). Cek dulu apakah commit M4 sudah di-push dan CI-nya hijau.

Jangan menjalankan perintah yang butuh admin. Jangan mengubah session thread sebelum ADR-0002 disetujui. Jangan klaim perbaikan latency tanpa angka. Setelah OK: kerjakan, jalankan fmt + clippy + test + cargo deny, commit kecil, lalu laporkan dengan format "Laporan ke Afza".
```
