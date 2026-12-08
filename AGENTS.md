# AGENTS.md — DS4Tray

## Proyek ini apa

DS4Tray: app Rust open source (Windows dulu) yang membaca DualShock 4 lewat HID lalu memunculkannya sebagai controller Xbox 360 virtual (backend ViGEmBus, nanti VIIPER), dan jalan di system tray. **Ini bukan driver kernel.** Semua kode kita berjalan di user-mode.

## Baca dulu sebelum kerja

1. `docs/PRD.md` — apa yang dibangun, scope, kebutuhan (FR/NFR), non-goals
2. `docs/PLAN.md` — arsitektur, struktur crate, milestone + checklist (**sumber kebenaran progres**)
3. `docs/RESEARCH.md` — library, lisensi, dan cheat sheet protokol DS4 (§6)

## Cara kerja

- Kerjakan **satu milestone** per sesi sesuai PLAN §7. Mulai dengan rencana singkat (file yang disentuh, langkah, risiko), lalu **tunggu OK dari Afza** sebelum mengubah file.
- Kalau requirement ambigu, ajukan **satu pertanyaan singkat**. Jangan menebak.
- Setelah selesai: centang checklist di PLAN.md, lalu laporkan dengan format "Laporan ke Afza" di bawah.
- Commit kecil dan deskriptif, format Conventional Commits (`feat:`, `fix:`, `test:`, `docs:`, `refactor:`, `chore:`).
- Keputusan arsitektur yang menyimpang dari PLAN → tulis ADR pendek di `docs/adr/` dulu, minta OK.

## Bahasa

- Ngobrol dan laporan ke Afza: **Bahasa Indonesia** santai, langsung, tanpa basa-basi. Kalau Afza salah, bilang dan jelaskan kenapa.
- Kode, identifier, komentar kode, commit message, dokumentasi publik di README: **English**.

## Perintah

```bash
cargo fmt --all
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo test -p ds4-proto -p ds4-map          # inti portable, harus lulus juga di Linux
cargo deny check licenses advisories
cargo run -p ds4ctl -- list                  # juga: dump, led, rumble, run
cargo run -p ds4tray
```

Jalankan fmt + clippy + test sebelum bilang sebuah tugas selesai.

## Peta crate

| Crate | Isi | Aturan |
|---|---|---|
| `ds4-proto` | parse/build report, CRC, kalibrasi | murni: tanpa I/O, tanpa API OS, tanpa `unsafe` |
| `ds4-map` | profil → `XState`, deadzone, remap, rumble scale | murni |
| `ds4-hid` | enumerasi + read/write device lewat `hidapi` | |
| `vpad` | trait `Backend`/`VirtualPad`, `ViGEmBackend`, `NullBackend` | backend lain lewat trait yang sama |
| `hidhide-client` | whitelist/cloak/uncloak HidHide | Windows only |
| `app-core` | ControllerManager, session thread, config | |
| `apps/ds4tray` | tray app | `windows_subsystem = "windows"` |
| `apps/ds4ctl` | CLI dev & tes hardware | |

## Aturan kode

- Rust stable, edition 2024, target `x86_64-pc-windows-msvc`.
- Tidak ada `unwrap()` / `expect()` di kode non-test, kecuali invariant yang dijelaskan di komentar.
- Error: `thiserror` di crate library, `anyhow` di binary.
- Logging pakai `tracing`. Tidak ada `println!` di app tray.
- `unsafe` hanya di glue Windows (`vpad`, `hidhide-client`, `app-core` bagian Win32). Setiap blok wajib punya komentar `// SAFETY:`.
- Hot path (read → parse → map → update) tanpa alokasi per report, tanpa lock yang diperebutkan, tanpa async runtime.
- Setiap offset byte, report ID, ukuran, dan seed CRC harus: (1) sesuai RESEARCH §6, (2) diberi komentar rujukan, (3) punya test.
- Dependency baru: cek lisensi lolos `deny.toml`, sebut alasannya di commit. Jangan tambah dependency GPL/LGPL/AGPL.
- Fungsi publik diberi doc comment singkat (English).

## Batasan keras (JANGAN)

- **Jangan** membuat, membangun, atau menginstal driver kernel.
- **Jangan** menjalankan perintah yang butuh admin atau mengubah sistem: `bcdedit`, `pnputil`, `devcon`, `sc create`, `reg add HKLM`, installer ViGEmBus / HidHide / usbip-win2. Tulis langkahnya untuk Afza.
- **Jangan** copy kode dari sumber GPL: DS4Windows, InputPlumber, Linux kernel, server VIIPER. Membaca untuk memahami perilaku boleh. Kode dari SDL (zlib), Chromium (BSD-3), ViGEmBus/DsHidMini (BSD-3), HidHide (MIT) boleh di-port **dengan atribusi** di `THIRD_PARTY_NOTICES.md`.
- **Jangan** menebak layout report dari ingatan. Ikuti RESEARCH §6, dan kalau ragu minta Afza capture report asli.
- **Jangan** mengubah state HidHide tanpa jalur uncloak (exit normal, panic hook, menu recovery).
- **Jangan** menambah telemetri atau koneksi jaringan apa pun (kecuali localhost ke VIIPER di v0.2).
- **Jangan** menandai checklist selesai kalau test gagal atau belum dites di hardware padahal milestone mensyaratkannya.

## Hardware-in-the-loop

Agent tidak bisa menyentuh controller. Alurnya:

1. Tulis kode + unit test memakai report sintetis atau fixture di `fixtures/`.
2. Beri Afza perintah yang persis, misalnya `cargo run -p ds4ctl -- dump --raw --count 200 > fixtures/usb_buttons.hex`, plus apa yang harus dilakukan dan diperhatikan selama perintah jalan.
3. Afza mengirim output → jadikan fixture + test regresi.
4. Catat hasilnya di `docs/HARDWARE_TEST.md` (tanggal, controller, USB/BT, lulus/gagal).

## Cheat sheet DS4 (detail di RESEARCH §6)

- VID `0x054C`; PID `0x05C4` (v1), `0x09CC` (v2), `0x0BA0` (Sony wireless adapter).
- Input: USB `0x01` 64 B · BT `0x11` 78 B (CRC32 seed `0xA1`) · BT minimal `0x01` pendek (sebelum aktivasi / clone).
- Output: USB `0x05` 32 B · BT `0x11` 78 B (`hw_control = 0xC0`, CRC32 seed `0xA2`).
- Feature: kalibrasi `0x02` (USB, 37 B) / `0x05` (BT, 41 B) · pairing info `0x12` (USB, 16 B).
- CRC32 BT = CRC-32 IEEE atas `[seed] + report tanpa 4 byte terakhir`, disimpan little-endian.
- Rumble: `motor_right` = motor kecil/lemah, `motor_left` = motor besar/kuat.
- Stick DS4 `0..=255` (tengah ±128, Y ke bawah) → Xbox `-32768..=32767` (Y ke atas): sumbu Y dibalik.

## Definition of Done (per milestone)

- `fmt`, `clippy -D warnings`, dan semua test lulus.
- Checklist milestone di PLAN.md tercentang dengan jujur.
- Instruksi tes hardware untuk Afza tersedia (kalau milestone menyentuh device).
- Tidak ada `TODO` tanpa penjelasan atau issue.
- Lisensi dependency lolos `cargo deny`.

## Laporan ke Afza (setiap tugas selesai)

1. **Yang berubah** — 3–6 bullet.
2. **Cara ngetes** — perintah persis.
3. **Yang perlu Afza cek di controller** — kalau ada.
4. **Risiko / hal yang belum pasti.**
5. **Next step** — satu kalimat.
