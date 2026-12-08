# HANDOFF — DS4Tray

> Catatan serah-terima antar sesi. Diperbarui 8 Desember 2026 (setelah M4b). Bukan sumber kebenaran progres (itu `docs/PLAN.md`); ini konteks supaya sesi berikutnya tidak mulai dari nol. Perbarui atau hapus setiap kali tugasnya berganti.

## 1. Posisi proyek

- Repo `F:\Project\Dualshock 4 Drivers`, branch `main`, remote `https://github.com/FathirAfza/DS4-driver.git`. `gh` tidak terpasang: status CI dicek lewat API publik GitHub dengan `curl` (`/repos/FathirAfza/DS4-driver/actions/runs?head_sha=<sha>`).
- Semua commit sudah di-push; CI #15 (commit `67179b8`, M4b) hijau (dilihat Afza lewat screenshot; API GitHub tanpa login dibatasi 60 permintaan/jam, jangan polling berulang: cek sekali saja atau minta Afza melihat `https://github.com/FathirAfza/DS4-driver/actions`).
- **M0, M1, M3, M4, M4b selesai** dan tercentang di PLAN §7 berdasarkan bukti. M4b selesai dengan keputusan **"mode latensi rendah ditunda"** (ADR-0002, disetujui Afza). **M2 belum ditutup:** tinggal capture `usb_buttons`, `usb_sticks`, `usb_triggers`, `usb_touch` (butuh tangan Afza) dan konfirmasi rumble USB lewat `ds4ctl rumble`. **Tidak ada fixture USB yang boleh dikarang.** (Jalur USB sudah terbukti lewat `joy.cpl` dan tester browser di M4.)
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

**Hasil M4b (build debug, `HARDWARE_TEST` Tes 14 dan 15)**
- `write_output`: BT p50 ±0,2 ms, p99 ≤ 1 ms, max 0,97 ms; USB p50 ±1,95 ms, p99 ±2,24 ms, max 2,28 ms. Report USB datang tiap ±8 ms (jeda min ±7,4 ms), jadi tulisan (dimulai tepat setelah baca) selesai sebelum report berikutnya. Jeda setelah tulis sama dengan jeda biasa. Lonjakan jeda BT (p99 ±27 ms, report bergerombol) muncul juga saat `idle` tanpa tulisan: itu link BT/stack Windows, bukan app.
- Bit interval BT (`hw_control = 0xC0 | 1/2/4`, dari SDL) **tidak mengubah laju** (±182 sampai 194/s, median delta timestamp sensor 709 untuk semua nilai); interval 1 sedikit lebih buruk. Tidak dipakai.
- `OutputSync` hanya menulis saat `OutputState` berubah. Rumble konstan = 1 tulisan; `--scenario stress` (flip tiap 2 ms) menguji kasus terburuk.
- Belum dijalankan: `stress` dan `idle` USB untuk Tes 14. Konfirmasi tertunda; jalankan di M8 bersama Tes 14 pada clone.

## 3. API yang dipakai M5

- `ds4-proto`: `parse_input`, `Parsed`, `BasicState`, `OutputState {motor_large, motor_small, led: Rgb, blink_on, blink_off}`, `build_output(&OutputState, Transport, &mut [u8;78]) -> usize`.
- `ds4-map`: `map(&BasicState, &Profile) -> XState`, `Profile` (field publik, `remap`), `rumble_to_output(Feedback, &Profile) -> Motors{large, small}`, `FeedbackMailbox` (`post`/`latest`, satu `AtomicU32`).
- `vpad`: `Backend::connect_pad(FeedbackMailbox)`, `VirtualPad::update(&XState)`, `NullBackend::{new, recording}` + `NullLog`, `ViGEmBackend` (`#[cfg(windows)]`). Thread notifikasi rumble milik `vigem-client`; `Drop` melepas pad lalu join thread maksimal 1 detik.
- `app-core`: `session::run(io, transport, pad, feedback, controls, cfg) -> Result<SessionReport, SessionError>`; `ReportIo` (diimplementasi `Ds4Device`, dan fake di `tests/pipeline.rs`); `Controls` (stop + lightbar atomik); `SessionConfig` (read timeout 100 ms, `min_write_interval` 5 ms, silence 5 s, latency 10 s); `LatencyWindow` (histogram 5 µs, 0 sampai 10 ms).
- Tulis output di `session::run` satu thread dengan loop baca (`OutputSync::sync` di akhir iterasi); sudah diukur dan dibiarkan (ADR-0002). `OutputTiming` (durasi tulis + jeda antar report) tetap aktif di log debug. `OutputState::bt_interval` (default 0) hanya dipakai `ds4ctl rate`.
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

- **Temuan riset M5 (8 Des 2026, proyek scratch di luar repo):** `cargo deny` memeriksa dua target (`deny.toml` `[graph] targets`: Windows dan Linux) dan menggabungkan edge dependency per target. Akibatnya `tray-icon` 0.28 menyeret dependency khusus Linux ke graph Linux walau dipasang di bawah `[target.'cfg(windows)'.dependencies]`: `option-ext` (MPL-2.0, via `dirs`) dan `target-lexicon` (`Apache-2.0 WITH LLVM-exception`, via gtk/system-deps) ditolak. Dengan `targets` hanya Windows atau hanya Linux, lisensinya lulus ("licenses ok"). Jalan keluar yang disarankan: `targets` hanya `x86_64-pc-windows-msvc` (app dikirim untuk Windows; crate portable tidak punya dependency khusus Linux). Alternatif: izinkan dua lisensi itu lewat `exceptions` per crate (MPL-2.0 sengaja belum diizinkan).
- Set dependency M5 (winit 0.30, tray-icon 0.28, serde, toml 1, tracing-appender 0.2, tauri-winrt-notification 0.8, windows-sys 0.61, crossbeam-channel 0.5) lolos lisensi dengan target Windows saja. `tray-icon` 0.28 dan `muda` 0.22 butuh Rust 1.92; workspace `rust-version = "1.85"` membuat cargo memilih `tray-icon` 0.24.2. Toolchain terpasang 1.100.1, jadi menaikkan `rust-version` ke 1.92 aman.
- Kandidat GUI jendela pengaturan (hasil `cargo deny`, bukan ukuran RAM): **eframe/egui** gagal tanpa pengecualian: `epaint_default_fonts` (font OFL-1.1 dan Ubuntu Font License), `clipboard-win` dan `error-code` (BSL-1.0); **Slint** berlisensi `GPL-3.0-only OR LicenseRef-Slint-Royalty-free-2.0 OR ...`, tidak lolos kebijakan; **native-windows-gui**: `stretch` 0.3.2 tanpa metadata lisensi. Win32 murni lewat `windows-sys` tidak menambah lisensi baru tapi butuh banyak `unsafe` dan picker warna M7 digambar sendiri. Keputusan di ADR-0003 setelah ukur RAM dan waktu buka.
- eframe menjalankan event loop sendiri. Jendela di dalam proses tray butuh `winit` `with_any_thread(true)` di thread terpisah, atau jendela sebagai proses terpisah (RAM habis total saat ditutup). Ini bagian ADR-0003.

## 5. Keputusan yang masih terbuka

1. Crate toast notification Windows belum dipilih (FR-07, FR-14, US-5, US-6): putuskan di M5, cek lisensi lewat `cargo deny`, minta OK Afza.
2. **ADR-0003** teknologi jendela pengaturan (egui / Slint / lainnya): tulis di awal M5, ukur RAM dan waktu buka, minta OK **sebelum** menambah dependency GUI. Jendela v0.1 tanpa kartu latensi (ADR-0002): hanya header info controller; kartu Lightbar menyusul di M7.
3. ADR sudah ada: `0001` (ViGEm dulu), `0002` (latensi rendah ditunda, diterima), `0004` (mailbox rumble). PRD D7 (bit interval BT) ditutup: tidak berguna di DS4 ini.
4. `PROMPTS.md` prompt 1 menyuruh M0+M1 sekaligus (salah, sudah lewat) dan belum punya prompt M4/M4b/M5.
5. Desain figcraft (`F:\MCP and Skills\figcraft\workspace\DS4Tray-design.figcraft`): ekspor ke `assets/`, alat `.ico`, mock mode gelap belum dikerjakan. Jangan timpa `AppName-design.figcraft`. figcraft harus dibuka (`figcraft.exe --control 47800`) **sebelum** sesi Claude Code dimulai; di sesi terakhir figcraft gagal tersambung, jadi prasyarat desain M5 (review mock, ekspor aset) butuh Afza.
6. M2 menunggu empat capture USB dan konfirmasi rumble USB via `ds4ctl rumble`.
7. **M5 selesai kecuali aset (8 Des 2026):** semua kode dan tes lulus, hardware dikonfirmasi Afza (Tes 16, USB dan BT). Terbuka: ikon figcraft ke `assets/` (ikon sekarang digambar di `apps/ds4tray/src/icons.rs`, sementara), toast ViGEmBus hilang belum pernah tampil, Exit kadang ±2,3 detik. Arsitektur baru: `app-core::{config, manager, statusfile, win32}`, `apps/ds4tray` (tray), `apps/ds4tray-settings` (egui, proses terpisah, ADR-0003 diterima, pengecualian BSL-1.0 di `deny.toml`). Polling mtime `config.toml` oleh tray baru dibuat di M7 (jendela belum mengubah config). Tray debug lama milik Afza sudah diganti build release baru.

## 6. Status M6 (8 Des 2026): selesai di hardware (Tes 17), sisa tester browser dan keputusan toast

Keputusan Afza: ADR-0005 (session blacklist dulu, cadangan blacklist permanen + `hidden.toml` + pemulihan saat start), saklar global HidHide tidak diubah, label menu bahasa Inggris.

Selesai dan dites (fake HidHide): `hidhide-client` (kontrak IOCTL dari header HidHide MIT, atribusi di THIRD_PARTY_NOTICES; Win32 di `win.rs`), `app-core::hide` (whitelist dulu; session dulu, `Unsupported` untuk `ERROR_INVALID_PARAMETER`/`INVALID_FUNCTION`/`NOT_SUPPORTED`; mode permanen hanya menambah dan mencatat ID yang belum ada, jadi entri buatan pengguna tidak pernah dihapus; pemulihan saat start dan di panic hook), manager (sembunyi saat sesi mulai, buka saat Exit atau centang dimatikan, coba ulang tiap 2 detik, toast HidHide tidak terpasang atau mati sekali per run), menu "Hide original DS4 (HidHide)" dan "Restore DS4", README bagian pemulihan. Instance ID dari path HID terbukti di DS4 Afza lewat BT (tes `instance_id`, `--ignored`).

HidHide v1.5.230 terpasang di PC Afza (saklar global sudah dinyalakan Afza). Tes 17 lulus tanpa admin, termasuk kill paksa lalu pemulihan dan cabut-colok saat tersembunyi. Shell agent di PC Afza jalan **sebagai admin**: untuk menguji "tanpa admin", jalankan tray lewat `explorer.exe <path>` lalu cek token proses. Belum: tester browser/game SDL. Terbuka untuk Afza: toast "HidHide is not installed" muncul **setiap start** selama centang aktif (PRD bilang "sekali saja, bisa dimatikan"; sekarang cara mematikannya hanya menghapus centang).

Commit lokal belum di-push sejak `f8516da` (push butuh OK Afza).

## 6. Tugas berikutnya: M5

Kerjakan **M5 saja** (PLAN §7): binary `ds4tray` (`windows_subsystem = "windows"`), event loop `winit` + `tray-icon` (ikon dibuat setelah event loop jalan), ikon per status + tooltip, menu PRD §8 (item yang fiturnya belum ada disembunyikan), config TOML (load/save/reload, default kalau rusak), logging `tracing-appender` ke `%LOCALAPPDATA%\DS4Tray\logs`, single instance (named mutex), cek ViGEmBus saat start dengan notifikasi, ADR-0003 dan jendela pengaturan (header info controller saja). Butuh juga **ControllerManager** di `app-core` (enumerasi tiap 2 detik, membuat/menghentikan session, status ke UI) dan `crossbeam-channel` (status ke UI `try_send`, perintah ke session tanpa kehilangan data; masuk di M5, lihat ADR-0004).

Prasyarat yang butuh Afza: review mock menu/jendela di figcraft dan ekspor aset (PNG 16/20/24/32 per status + `.ico`; alat konversi `.ico` belum dipilih). Tanpa aset, M5 boleh jalan dengan ikon sementara yang jelas ditandai, tapi jangan centang item aset.

Dependency yang sudah dicek (lihat §4, Temuan riset M5): `winit` 0.30.13 + `tray-icon` 0.28 + `muda` 0.22 lolos lisensi **hanya** setelah `deny.toml` `targets` dibatasi ke Windows, dan butuh `rust-version` 1.92. Hindari `directories` (MPL-2.0 lewat `option-ext`): pakai `%APPDATA%`/`%LOCALAPPDATA%` dari environment. Config `serde` + `toml`. Panic hook dan uncloak HidHide masuk M6.

Aturan proses (CLAUDE.md): mulai dengan **rencana singkat dan tunggu OK Afza** sebelum mengubah file; satu milestone per sesi; jalankan `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `cargo test --workspace`, dan `cargo deny check licenses advisories` sebelum bilang selesai; jangan centang checklist tanpa bukti hardware bila disyaratkan; laporan akhir ≤ 10 baris format "Laporan ke Afza". Tulis perintah untuk Afza sebagai blok kode satu baris lengkap (bukan singkatan). Chat Bahasa Indonesia santai; kode, komentar, commit, README dalam English; commit Conventional Commits dengan trailer `Co-Authored-By` dari system reminder.

## 7. Prompt siap tempel untuk sesi M5

```text
Baca docs/HANDOFF.md, AGENTS.md, docs/PRD.md (§6 FR-07 sampai FR-17, §7, §8), docs/PLAN.md (§3, §6, §7 bagian M5), docs/adr/0002 dan 0004, lalu F:\Project\Instruction Claude code.txt. Kerjakan M5 saja; jangan lanjut ke M6 (HidHide).

Mulai dengan rencana singkat dan tunggu OK sebelum mengubah file: file yang disentuh, ControllerManager dan channel (crossbeam-channel), versi crate yang dipin (winit, tray-icon, serde, toml, tracing-appender, crate toast; semuanya lolos cargo deny), usulan ADR-0003 teknologi jendela pengaturan (egui/Slint/lainnya) dengan cara mengukur RAM dan waktu buka, dan apa yang harus Afza siapkan (aset ikon dari figcraft). Cek dulu apakah commit M4b sudah di-push dan CI-nya hijau.

Jangan menjalankan perintah yang butuh admin. Jangan menambah dependency GUI sebelum ADR-0003 disetujui. Setelah OK: kerjakan, jalankan fmt + clippy + test + cargo deny, commit kecil, lalu laporkan dengan format "Laporan ke Afza".
```
