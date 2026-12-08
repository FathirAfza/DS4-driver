# PLAN — DS4Tray

> Dokumen ini sumber kebenaran progres. Agent mencentang checklist di §7 setiap milestone selesai.
> Dasar keputusan teknis ada di `docs/RESEARCH.md`; kebutuhan produk di `docs/PRD.md`.

## 0. Prinsip

1. **Windows dulu, inti tetap portable.** `ds4-proto` dan `ds4-map` tidak boleh punya I/O atau API OS, supaya bisa dites di Linux/macOS dan siap di-port.
2. **Hot path sederhana.** Thread biasa + channel, tanpa async runtime, tanpa alokasi per report.
3. **Backend bisa diganti.** Semua lewat trait (`Backend` / `VirtualPad`): ViGEm sekarang, VIIPER nanti, `NullBackend` untuk test.
4. **Hardware-in-the-loop.** Agent menulis kode dan test; Afza yang colok controller dan mengirim output `ds4ctl`.
5. **Satu milestone = satu sesi kerja kecil** yang berakhir dengan sesuatu yang bisa dites.
6. **Keputusan besar dicatat** sebagai ADR pendek di `docs/adr/` (konteks → keputusan → konsekuensi).

## 1. Arsitektur

```
DS4 ──HID──▶ ds4-hid ──bytes──▶ ds4-proto ──InputState──▶ ds4-map ──XState──▶ vpad ──▶ ViGEmBus / VIIPER ──▶ game
 ▲                                                                              │
 └──── output report (rumble, lightbar) ◀── ds4-proto ◀── OutputState ◀── Feedback (rumble dari game)

app-core (ControllerManager) ──status──▶ tray UI (tray-icon + winit)
app-core ◀──command (profil, lightbar, mode latensi, keluar)── tray UI / jendela pengaturan
app-core ──cloak / uncloak──▶ hidhide-client
```

## 2. Struktur repo

```
ds4tray/
├─ AGENTS.md                 # aturan untuk AI agent
├─ CLAUDE.md                 # import AGENTS.md untuk Claude Code
├─ Cargo.toml                # workspace
├─ rust-toolchain.toml       # stable
├─ deny.toml                 # cargo-deny: allowlist lisensi
├─ LICENSE-MIT · LICENSE-APACHE · THIRD_PARTY_NOTICES.md · README.md
├─ crates/
│  ├─ ds4-proto/             # parse/build report, CRC, kalibrasi. Murni, tanpa I/O
│  ├─ ds4-map/               # profil → XState (deadzone, remap, rumble scale). Murni
│  ├─ ds4-hid/               # enumerasi, buka device, read/write (hidapi)
│  ├─ vpad/                  # trait Backend/VirtualPad + ViGEm, Null, (VIIPER)
│  ├─ hidhide-client/        # wrapper API HidHide (Windows only)
│  └─ app-core/              # ControllerManager, session thread, config, event
├─ apps/
│  ├─ ds4tray/               # binary tray + jendela pengaturan (teknologi UI menunggu PRD D3; windows_subsystem = "windows")
│  └─ ds4ctl/                # CLI untuk dev & tes hardware
├─ fixtures/                 # capture report asli dari controller Afza (.hex)
├─ assets/                   # ikon tray (PNG 16/20/24/32 per status + .ico) dan ikon exe, diekspor dari desain figcraft
├─ docs/
│  ├─ PRD.md · PLAN.md · RESEARCH.md · PROMPTS.md
│  ├─ HARDWARE_TEST.md       # dibuat di M2
│  └─ adr/                   # catatan keputusan arsitektur
└─ .github/workflows/ci.yml
```

## 3. Threading & alur data

- **Main thread:** event loop `winit` + `tray-icon`. Hanya UI, tidak pernah menunggu I/O.
- **ControllerManager thread:** enumerasi tiap 2 detik (`HidApi::refresh_devices`), membuat/menghentikan session, meneruskan status ke UI lewat `EventLoopProxy`.
- **Session thread (satu per controller):**
  1. `read_timeout(buf, 100 ms)` → `ds4_proto::parse_input`
  2. `ds4_map::map(&input, &profile)` → `pad.update(&xstate)`
  3. Ambil perintah dari channel (rumble dari game, ganti profil, lightbar). Kalau `OutputState` berubah → `build_output` → tulis ke device. Rate-limit maksimal 1 report per 5 ms.
- **Mode latensi rendah: ditunda (ADR-0002, disetujui 8 Des 2026).** Hipotesis "tulis output menahan baca" diukur di M4b dan tidak terbukti: tulisan dimulai tepat setelah satu report dibaca dan selesai (BT ≤ 1 ms, USB ≤ 2,3 ms) sebelum report berikutnya (USB ≥ 7,4 ms, BT rata-rata ±5 ms), jadi desain session thread di atas tetap yang berlaku. Thread penulis terpisah, prioritas thread/timer 1 ms, dan bit interval BT tidak diimplementasi; lightbar yang hanya menulis saat berubah sudah dipenuhi `OutputSync`. Ditinjau ulang bila `write_output` p99 > 4 ms atau jeda setelah tulis memburuk (pagar regresi: `OutputTiming`, `ds4ctl run --scenario stress`, Tes 14).
- **Notifikasi backend:** `vigem-client` menjalankan thread notifikasinya sendiri → kirim `Feedback` ke channel session.
- **Channel:** `crossbeam-channel`. Status ke UI pakai `try_send` (boleh dibuang kalau penuh); perintah ke session pakai channel terpisah yang tidak boleh kehilangan data.
- **Shutdown** (menu Keluar atau sesi berakhir): stop rumble → kembalikan lightbar ke default → cabut controller virtual → uncloak HidHide → join thread → exit. Panic hook memanggil jalur uncloak yang sama.

## 4. Desain modul (sketsa API, boleh disesuaikan agent dengan alasan)

```rust
// ds4-proto: murni, tanpa I/O, tanpa unsafe
pub enum Transport { Usb, Bluetooth }

pub enum Parsed {
    Full(InputState),     // USB 0x01 (64 B) atau BT 0x11 (78 B)
    Minimal(BasicState),  // BT 0x01 pendek: sebelum aktivasi / controller clone
}

pub fn parse_input(report: &[u8], transport: Transport) -> Result<Parsed, ParseError>;
/// Menulis output report ke `buf`, mengembalikan panjang yang dipakai (32 USB / 78 BT).
pub fn build_output(out: &OutputState, transport: Transport, buf: &mut [u8; 78]) -> usize;
pub fn crc32_with_seed(seed: u8, data: &[u8]) -> u32;

pub enum ParseError {
    TooShort(usize),
    UnknownReportId(u8),
    BadCrc { expected: u32, actual: u32 },
}
```

```rust
// ds4-map: murni
/// Rumble yang diminta game. Didefinisikan di ds4-map (bukan vpad) supaya tidak ada siklus crate.
pub struct Feedback { pub large_motor: u8, pub small_motor: u8 }

pub struct XState { pub buttons: XButtons, pub lt: u8, pub rt: u8, pub lx: i16, pub ly: i16, pub rx: i16, pub ry: i16 }
pub fn map(input: &InputState, profile: &Profile) -> XState;
pub fn rumble_to_output(fb: Feedback, profile: &Profile) -> (u8 /*weak*/, u8 /*strong*/);
```

```rust
// vpad (memakai ds4_map::{XState, Feedback})
pub trait VirtualPad: Send {
    fn update(&mut self, state: &XState) -> Result<(), VpadError>;
}

pub trait Backend: Send + Sync {
    fn name(&self) -> &'static str;
    fn connect_pad(&self, feedback: crossbeam_channel::Sender<Feedback>)
        -> Result<Box<dyn VirtualPad>, VpadError>;
}
// Implementasi: ViGEmBackend (v0.1), NullBackend (test), ViiperBackend (v0.2)
```

```rust
// hidhide-client (Windows only)
pub fn is_installed() -> bool;
pub fn whitelist_current_exe() -> Result<(), HidHideError>;
pub fn cloak(device_instance_id: &str) -> Result<(), HidHideError>;
pub fn uncloak(device_instance_id: &str) -> Result<(), HidHideError>;
// Detail IOCTL: DEVELOPER.md di repo HidHide. Fallback: panggil HidHideCLI.
```

## 5. Mapping default DS4 → Xbox 360

| DS4 | Xbox 360 |
|---|---|
| ✕ Cross | A |
| ○ Circle | B |
| □ Square | X |
| △ Triangle | Y |
| L1 / R1 | LB / RB |
| L2 / R2 (analog 0–255) | LT / RT (0–255) |
| Share | Back |
| Options | Start |
| L3 / R3 | LS / RS (klik stick) |
| PS | Guide |
| D-pad (hat) | D-pad |
| Klik touchpad | kosong (bisa diatur di profil) |

**Konversi stick.** DS4 memakai rentang `0..=255` dengan titik tengah sekitar 128, dan sumbu Y-nya makin besar ke arah bawah. Xbox memakai `-32768..=32767` dengan Y positif ke arah atas. Jadi nilai DS4 digeser ke tengah, sumbu Y dibalik, lalu diskalakan:

```rust
fn axis(v: u8, invert: bool) -> i16 {
    let mut d = v as i32 - 128;           // -128..=127
    if invert { d = -d; }                 // dipakai untuk sumbu Y
    (d * 32767 / 127).clamp(-32768, 32767) as i16
}
// Wajib ada test: 0 → -32768, 128 → 0, 255 → 32767; Y dibalik: 0 → 32767, 255 → -32767
```

**Deadzone radial** (default 8%): kalau panjang vektor stick lebih kecil dari deadzone, output 0. Kalau lebih besar, panjangnya diskalakan ulang supaya output tetap mulus dari 0 sampai penuh (tidak "loncat" di tepi deadzone). Trigger memakai deadzone linear terpisah.

## 6. Config

Lokasi: `%APPDATA%\DS4Tray\config.toml` (pakai crate `directories`). Bisa di-reload dari menu tray.

```toml
[general]
backend = "vigem"            # "vigem" | "viiper" (v0.2) | "null" (tes)
hide_physical = true         # pakai HidHide kalau terpasang
start_with_windows = false
active_profile = "default"
low_battery_percent = 20
disconnect_grace_secs = 0

# Controller clone dengan VID/PID lain (cek lewat `ds4ctl list --all`):
# [[devices.allow]]
# vid = 0x1234
# pid = 0x5678

[[profiles]]
name = "default"
left_deadzone = 0.08         # 0.0–1.0, radial
right_deadzone = 0.08
trigger_deadzone = 0.02
rumble_strength = 1.0        # 0.0–1.0
lightbar = "battery"         # "battery" (= Auto) | "#RRGGBB" (kustom) | "off"

[profiles.remap]             # tombol_ds4 = "tombol_xbox"
touchpad_click = "back"
```

## 7. Milestone & checklist

Ukuran: **S** kecil · **M** sedang · **L** besar. Kolom "dites oleh" menunjukkan siapa yang membuktikan milestone selesai.

**Catatan 8 Des 2026 (disetujui Afza):** (1) jendela pengaturan kecil masuk v0.1 (PRD FR-17), bukan v0.2; (2) mode latensi rendah untuk USB dan BT (PRD FR-18) punya milestone sendiri, M4b; (3) siluet ikon tray diterima, desain visual dikerjakan di figcraft (lihat prasyarat desain di M5). Update 8 Des 2026: M4b memutuskan mode latensi rendah ditunda (ADR-0002), jadi kartu dan flag latensi tidak ada di v0.1.

### M0 — Fondasi repo · S · dites oleh: agent
- [x] Workspace Cargo + crate kosong sesuai §2 (edition 2024)
- [x] `rust-toolchain.toml` (stable), `rustfmt.toml`, `[workspace.lints]` (clippy pedantic secukupnya)
- [x] `deny.toml`: izinkan MIT, Apache-2.0, BSD-2/3-Clause, Zlib, ISC, Unicode-3.0; tolak GPL/LGPL/AGPL
- [x] CI GitHub Actions (§9) — hijau di commit `0377dce` (windows, portable-core, licenses)
- [x] `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_NOTICES.md`, README singkat
- [x] `docs/adr/0001-backend-vigem-dulu.md` (ringkas dari RESEARCH §2)
- **Selesai kalau:** CI hijau di commit pertama.

### M1 — `ds4-proto` · M · dites oleh: agent
- [x] Tipe `InputState`, `BasicState`, `OutputState`, `Buttons`, `Dpad`, `Battery`, `TouchPoint`
- [x] `parse_input`: USB `0x01` (64 B), BT `0x11` (78 B + cek CRC), BT minimal `0x01`
- [x] `build_output`: USB `0x05` (32 B) dan BT `0x11` (78 B, `hw_control = 0xC0`, CRC seed `0xA2`)
- [x] `crc32_with_seed` + test yang membandingkan dengan implementasi CRC kedua yang ditulis independen di test
- [x] Parser kalibrasi `0x02` / `0x05` (simpan mentah dulu)
- [x] Unit test pakai report sintetis yang dibangun dari layout RESEARCH §6
- [x] `proptest`: input acak tidak pernah bikin panic
- **Selesai kalau:** test lulus di Linux dan Windows; crate tanpa `unsafe`.
- Catatan 8 Des 2026: lulus di Windows lokal (28 test + `cargo deny`); `forbid(unsafe_code)` aktif. CI hijau di Windows dan Linux (`portable-core`) pada commit `b042fa1`. Parser kalibrasi baru memvalidasi ID/ukuran dan menyimpan byte mentah (CRC feature belum dicek, field IMU belum didekode). Aturan baterai (SDL) dan flag HID BT bit 7 belum terverifikasi di hardware (M2/M3).

### M2 — `ds4-hid` + `ds4ctl` (USB) · M · dites oleh: agent + Afza
- [ ] Enumerasi DS4 (VID/PID FR-01 + allowlist config)
- [ ] Buka device, loop `read_timeout`, deteksi USB vs BT (`bus_type()` kalau tersedia, fallback ID/ukuran report)
- [ ] `ds4ctl list [--all]` · `dump [--raw] [--count N]` · `led <#RRGGBB>` · `rumble <weak> <strong> <ms>`
- [x] `docs/HARDWARE_TEST.md`: langkah tes untuk Afza (+ kolom hasil)
- [ ] Afza merekam `fixtures/usb_*.hex` (diam, semua tombol satu per satu, stick diputar, L2/R2 penuh) → jadi test regresi
- [ ] Catat model controller Afza (v1/v2, original/clone) di HARDWARE_TEST
- **Selesai kalau:** hasil dump USB cocok dengan tombol yang ditekan; lightbar dan rumble jalan.
- Status 8 Des 2026: fase A selesai (kode `ds4-hid` + `ds4ctl list/dump/led/rumble/calib`, test lulus tanpa hardware, `HARDWARE_TEST.md` siap). `ds4ctl list` di PC Afza sudah melihat `054c:09cc` (USB, DS4 v2). Atas permintaan Afza (tidak di tempat), agent menjalankan bagian yang tidak butuh tangan: `list`, `dump` (diam, 300 report, 0 ditolak), `calib`, `led` dan `rumble` (perintah sukses), serta capture `usb_idle` dan `usb_calibration` yang sudah jadi test regresi (`crates/ds4-proto/tests/fixtures.rs`). **Masih menunggu Afza:** capture `usb_buttons`, `usb_sticks`, `usb_triggers`, `usb_touch`, serta konfirmasi lightbar dan rumble secara fisik. Item M2 lain belum dicentang sampai itu selesai. `dump --raw` punya `--out` karena `>` di PowerShell 5.1 menulis UTF-16.

### M3 — Bluetooth · M · dites oleh: agent + Afza
- [x] Aktivasi mode `0x11`: baca feature kalibrasi, lalu kirim output `0x11`; log mode yang didapat
- [x] Validasi CRC input; hitung report rusak
- [x] Mode degradasi (FR-03) untuk report minimal
- [x] Reconnect setelah controller dimatikan/dinyalakan
- [x] Afza merekam `fixtures/bt_*.hex`
- **Selesai kalau:** semua fitur M2 jalan juga lewat BT; 20× reconnect lancar.
- Status 8 Des 2026: **selesai**, semua poin tercentang berdasarkan hasil hardware (DS4 v2 `054c:09cc`, Bluetooth). Aktivasi, CRC input `0xA1` dan feature `0xA3`, output `0x11` via `write`, lightbar, rumble, kalibrasi, dan fixture `bt_*` terbukti dan jadi test regresi. Reconnect 20x: 20 sesi tersambung, 0 gagal, 19 mode penuh. Satu sesi (#14) jatuh ke mode minimal karena pembacaan feature kena `os error 170` (resource in use); mode degradasi terbukti di hardware (2.183 report minimal terparse, 0 ditolak). Perbaikannya: coba ulang pembacaan feature saat sibuk, dan ulangi aktivasi sekali bila belum penuh. **Perbaikan itu belum teruji di kasus sibuk asli** (jarang, 2 dari 20 sesi); sanity BT normal lulus. Catatan: satu report awal kadang gagal CRC (4 dari 6 capture) dan dibuang; `HidD_SetOutputReport` ditolak Windows untuk report 78 B (fallback tidak berguna); `hw_control` tetap `0xC0` sampai M4b.
### M4 — `ds4-map` + `vpad` + pipeline headless · M · dites oleh: agent + Afza
- [x] `ds4-map`: mapping default §5, konversi axis, deadzone radial, remap, rumble scale
- [x] Trait `Backend` / `VirtualPad` + `NullBackend` (merekam state untuk test)
- [x] `ViGEmBackend` pakai `vigem-client` (feature `unstable_xtarget_notification` untuk rumble)
- [x] Session thread: read → parse → map → update; feedback rumble → output report
- [x] Metrik latency: min/p50/p99/max tiap 10 detik ke log debug, dengan label skenario (idle, rumble terus-menerus, lightbar berubah) dan transport (USB/BT). Ini baseline untuk M4b
- [x] `ds4ctl run` (headless, Ctrl+C keluar bersih)
- [x] Afza: tes di `joy.cpl` + 1 game XInput + rumble (USB dan BT; rumble lewat tester browser hardwaretester.com/gamepad, bukan game sungguhan)
- **Selesai kalau:** game mengenali controller Xbox 360; latency sesuai PRD §7.
- Status 8 Des 2026: **selesai.** Fase A: kode + test; `fmt`, `clippy -D warnings`, `test --workspace` dan `cargo deny` lulus. Fase B (ViGEmBus v1.22.0, DS4 v2 `054c:09cc`, USB dan Bluetooth): `joy.cpl` menampilkan Xbox 360 dan tombol/D-pad/stick/trigger benar (laporan Afza), rumble dari tester browser jalan dan berhenti di USB dan BT, Ctrl+C bersih. Latency (build debug, span HID read selesai → submit ke ViGEmBus, `HARDWARE_TEST` Tes 13): USB p50 15 sampai 75 µs, p99 29 sampai 245 µs, max 488 µs; BT p50 15 sampai 20 µs, p99 35 sampai 130 µs, max 370 µs. Target PRD §7 (p50 < 0,5 ms, p99 < 2 ms) terpenuhi untuk span itu. Batasan jujur: run BT 12 sampai 22 detik dan USB 4 sampai 150 detik, bukan 4 jam; rumble hanya dites lewat tester browser; waktu tulis output **tidak** masuk span, jadi hipotesis M4b belum terjawab (baseline M4b harus mengukur durasi tulis dan jeda antar report). Penyimpangan dari sketsa: rumble lewat `FeedbackMailbox` (atomic), bukan channel (`docs/adr/0004-rumble-mailbox.md`); `crossbeam-channel` ditunda ke M5; `map()` menerima `BasicState`.

### M4b — Mode latensi rendah · M · dites oleh: agent + Afza
> Prasyarat: M3 (BT jalan) dan M4 (pipeline + metrik). Satu sesi sendiri, jangan digabung dengan M5.
- [x] Baseline: Afza menjalankan skenario latency M4 (idle, rumble terus-menerus, lightbar berubah) di USB dan BT; hasil dicatat di `docs/HARDWARE_TEST.md` (Tes 13 dan 14; durasi tulis USB baru untuk `lightbar`, `stress` USB belum dijalankan)
- [x] Riset bit poll-rate BT (PRD D7): baca sumber yang boleh dibaca (SDL, dokumentasi hid-playstation; DS4Windows hanya untuk memahami perilaku, jangan disalin). Kalau tidak terkonfirmasi, minta capture dari Afza. Petunjuk dari SDL (zlib, 8 Des 2026): output BT `hw_control = 0xC0 | interval`, jadi 6 bit bawah byte 1 kemungkinan interval report; belum terverifikasi. Tidak dipakai sebelum terverifikasi dan diberi test
- [x] Tulis `docs/adr/0002-mode-latensi-rendah.md` (konteks → keputusan → konsekuensi), minta OK Afza **sebelum** mengubah session thread (disetujui 8 Des 2026)
- [x] (tidak berlaku: ADR-0002 memutuskan tidak mengubah session thread) Implementasi sesuai ADR: penulis output terpisah + mailbox state terbaru, lightbar Auto hanya menulis saat level berubah, prioritas thread + timer 1 ms (`unsafe` Win32 dengan `// SAFETY:`), flag `latency.low_latency_bluetooth` / `low_latency_usb` dibaca dari config (default aktif)
- [x] (tidak berlaku: tidak ada perubahan untuk diukur ulang) Ukur ulang skenario yang sama dan bandingkan dengan baseline
- **Selesai kalau:** p99 < 2 ms (PRD §7) juga saat rumble + lightbar aktif di USB dan BT, dengan bukti di HARDWARE_TEST. Kalau baseline sudah lulus dan mode rendah tidak memperbaiki apa-apa, ADR mencatat itu dan mode ditunda atau dibuat no-op. Jangan klaim perbaikan tanpa angka.
- Status 8 Des 2026: **selesai dengan keputusan "ditunda"** (ADR-0002, disetujui Afza). Bukti (HARDWARE_TEST Tes 14 dan 15): BT `write_output` p50 ±0,2 ms, p99 ≤ 1 ms; USB p50 ±1,95 ms, p99 ±2,24 ms, max 2,28 ms; jeda setelah tulis sama dengan jeda biasa; lonjakan jeda BT ±28 ms juga muncul saat `idle` (link BT, di luar kendali app); latency read→submit p99 ≤ 90 µs di semua skenario; interval BT 1/2/4 tidak mengubah laju (interval 1 sedikit lebih buruk), jadi tidak dipakai. Kode yang tersisa: `OutputState::bt_interval` (default 0, byte-identik), `OutputTiming`, `ds4ctl rate`, `--scenario stress` sebagai alat ukur dan pagar regresi. **Batas bukti:** satu controller, build debug, run 18 sampai 35 detik, dan skenario `stress` USB belum dijalankan (konfirmasi tertunda, jalankan di M8 bersama Tes 14 pada clone). Flag `low_latency_*` dan kartu jendela pengaturan tidak dibuat.

### M5 — Tray app + jendela pengaturan · L · dites oleh: agent + Afza
- [ ] Prasyarat desain: Afza mereview mock menu dan jendela pengaturan di figcraft (siluet ikon sudah diterima 8 Des 2026; file desain disimpan Afza di luar repo)
- [ ] Prasyarat desain: ekspor aset ke `assets/` (PNG 16/20/24/32 per status + `.ico`). Butuh OK Afza dan alat konversi `.ico` yang belum dipilih
- [x] Binary `ds4tray` dengan `#![windows_subsystem = "windows"]`
- [x] Event loop `winit` + `tray-icon`. Ikon tray dibuat **setelah** event loop benar-benar jalan (anjuran dokumentasi tray-icon); event tray/menu diteruskan lewat `EventLoopProxy`
- [ ] Ikon per status + tooltip (PRD §8), memakai aset dari `assets/`
- [x] Menu sesuai PRD §8, termasuk "Pengaturan…" (item yang fiturnya belum ada disembunyikan dulu)
- [x] Config: load, save, reload; pakai default kalau rusak
- [x] Logging `tracing-appender` ke `%LOCALAPPDATA%\DS4Tray\logs`
- [x] Single instance (named mutex)
- [ ] Cek backend saat start → notifikasi kalau ViGEmBus tidak ada
- [x] ADR-0003 teknologi jendela pengaturan (PRD D3): kandidat egui / Slint / lainnya; syarat lisensi `cargo-deny`, ukur RAM dan waktu buka. Minta OK Afza **sebelum** menambah dependency GUI
- [x] Jendela pengaturan (PRD FR-17): kerangka, header info controller, tanpa kartu latensi (ADR-0002). Kartu Lightbar menyusul di M7. Dibuat saat dibuka, dibebaskan saat ditutup, satu instance
- [x] Ukur RAM dan startup dengan jendela tertutup (target PRD §7) dan catat RAM saat jendela terbuka
- **Selesai kalau:** jalan dari tray tanpa jendela konsol; Keluar = controller virtual dicabut dan lightbar kembali default; jendela pengaturan terbuka dari menu dan menampilkan info controller (kartu Lightbar menyusul di M7).
- Status 8 Des 2026 (hampir selesai): ADR-0003 diterima (egui, proses terpisah `ds4tray-settings`, pengecualian BSL-1.0). Kode: config (+ BOM dibuang), `ControllerManager` (tes dengan controller palsu), tray, log, single instance, toast, `status.toml`, jendela pengaturan. `fmt`, `clippy -D warnings`, `test --workspace`, `cargo deny` lulus. Verifikasi di PC Afza oleh agent (DS4 v2 USB, build release, HARDWARE_TEST Tes 16): menu lengkap dan tooltip nyata, pad Xbox 360 muncul, Settings… dari tray (86 sampai 88 MB saat terbuka, `status.toml` menampilkan baterai), Reload config, config rusak memunculkan toast dan tray tetap jalan, Exit mencabut pad dan menghapus `status.toml`, instance ganda ditolak, tray 16,6 MB working set (6,3 MB private) dan status tersedia 313 ms setelah start. **Konfirmasi Afza (8 Des 2026): tombol/stick di `joy.cpl`, Bluetooth lewat tray, rumble setelah Reload config, dan lightbar kembali biru setelah Exit semuanya lulus**, jadi kriteria "Selesai kalau" terpenuhi. **Masih terbuka (tidak memblokir M6):** ikon dari aset figcraft (ikon sekarang sementara, jadi "memakai aset dari `assets/`" dan dua prasyarat desain belum tercentang) dan toast ViGEmBus hilang (logikanya dites dengan backend palsu; tampilannya belum dilihat karena ViGEmBus terpasang). Catatan: Exit kadang memakan ±2,3 detik (run lain 13 ms). Menu belum memuat Profil, Lightbar, HidHide, Start with Windows (M6/M7). `disconnect_grace_secs` belum dipakai (selalu 0).


### M6 — HidHide · M · dites oleh: agent + Afza
- [x] `hidhide-client`: deteksi, whitelist exe sendiri, cloak/uncloak berdasarkan device instance ID
- [x] Ambil instance ID dari path HID (SetupAPI / CfgMgr32)
- [x] Uncloak di exit normal, di panic hook, dan lewat menu "Pulihkan DS4"
- [x] Cek apakah operasi HidHide butuh admin; kalau iya, alur elevasi + penjelasan
- [ ] Afza: game berbasis SDL/Steam hanya melihat 1 controller
- **Selesai kalau:** setelah app di-kill paksa, DS4 bisa dipulihkan sesuai dokumentasi.
- Rencana 8 Des 2026 (disetujui Afza): ADR-0005 (session blacklist dulu, cadangan blacklist permanen + catatan `hidden.toml` + pemulihan saat start). Saklar global HidHide tidak diubah. Sketsa API §4 diganti sesuai ADR-0005.
- Status 8 Des 2026: **kriteria "Selesai kalau" terpenuhi.** HidHide v1.5.230 di PC Afza (Tes 17): tanpa admin; v1.5.230 tidak punya session blacklist, jadi cadangan permanen + `hidden.toml` dipakai; DS4 tersembunyi dari program lain (BT dan USB); Exit, Restore DS4, centang ulang, HidHide sibuk lalu coba lagi, saklar global mati (tidak disentuh), cabut-colok saat tersembunyi (whitelist bekerja), dan kill paksa lalu pemulihan otomatis saat start semuanya lulus. Panic hook hanya dites dengan HidHide palsu (pemulihan saat start menutup celahnya dan terbukti di hardware). **Belum dicentang:** "game berbasis SDL/Steam hanya melihat 1 controller" (tester browser/game belum dilaporkan; bukti tidak langsung: `ds4ctl` lewat hidapi tidak melihat DS4). Terbuka: toast HidHide tidak terpasang muncul tiap start (PRD: sekali saja), menunggu keputusan Afza.

### M7 — Profil & polish · S/M · dites oleh: agent + Afza
- [ ] Banyak profil di TOML, dipilih dari menu tanpa restart
- [ ] Lightbar: Auto (baterai), warna kustom, dan mati. Kontrol di submenu dan di kartu Lightbar jendela pengaturan (picker, hex, pratinjau, preset). Hex tidak valid ditolak dan nilai valid terakhir dipertahankan; disimpan ke profil aktif sebagai `battery` / `#RRGGBB` / `off`
- [ ] Notifikasi baterai ≤ 20% (sekali per sesi)
- [ ] Start with Windows (HKCU Run)
- [ ] Remap tombol dari profil
- **Selesai kalau:** semua FR v0.1 di PRD terpenuhi.

### M8 — Rilis v0.1 · S · dites oleh: agent + Afza
- [ ] README: prasyarat (ViGEmBus, HidHide), instalasi, troubleshooting (Steam Input, input dobel, recovery HidHide)
- [ ] Build release + zip portable (installer MSI/Inno menyusul)
- [ ] `cargo deny` bersih, `THIRD_PARTY_NOTICES.md` lengkap
- [ ] Tes instal di PC atau akun Windows yang bersih
- [ ] Tag `v0.1.0` + GitHub Release
- **Selesai kalau:** metrik sukses PRD §11 terpenuhi.

### Backlog v0.2+ (urut prioritas)
1. Backend VIIPER (tulis ADR dulu: integrasi via TCP, instalasi usbip-win2, risiko)
2. Gyro → mouse/stick (pakai kalibrasi IMU), touchpad → mouse
3. Profil otomatis per aplikasi
4. Putus Bluetooth dari tray
5. Jendela pengaturan lanjutan: editor profil, remap, deadzone (PRD FR-23; kerangka sudah ada dari M5)
6. DualSense, output DS4 virtual, port Linux (evdev/uinput atau VIIPER)

## 8. Strategi testing

| Lapisan | Cara | Jalan di |
|---|---|---|
| `ds4-proto` | Unit test report sintetis + fixture asli, proptest no-panic | CI Linux & Windows |
| `ds4-map` | Unit test konversi axis (0, 128, 255), deadzone, remap, rumble scale | CI Linux & Windows |
| Pipeline | Integrasi pakai `NullBackend` + fixture | CI Windows |
| Hardware | Checklist `docs/HARDWARE_TEST.md`, dijalankan Afza | PC Afza |
| Latency | Statistik di log debug per skenario (idle, rumble terus-menerus, lightbar berubah) dan per transport, dibandingkan target PRD §7. Hanya latency yang diukur app; radio BT, polling USB, dan ViGEmBus tidak diukur | PC Afza |
| Config dan hex lightbar | Unit test parsing `battery` / `#RRGGBB` / `off` (valid, tidak valid, huruf besar/kecil) | CI Linux & Windows |
| Jendela pengaturan | RAM saat tertutup dan terbuka, perubahan tersimpan ke config, hex tidak valid ditolak | PC Afza |

Alat tes manual: `joy.cpl` (Game Controllers bawaan Windows), gamepad tester di browser, 1–3 game XInput.

## 9. CI (GitHub Actions)

- **windows-latest:** `cargo fmt --all -- --check` · `cargo clippy --workspace --all-targets -- -D warnings` · `cargo test --workspace`
- **ubuntu-latest:** `cargo test -p ds4-proto -p ds4-map` (membuktikan inti tetap portable)
- **licenses:** `cargo deny check licenses advisories`

## 10. Risiko & mitigasi

| Risiko | Dampak | Mitigasi |
|---|---|---|
| ViGEmBus rusak karena update Windows (tidak ada perbaikan lagi) | Controller virtual tidak bisa dibuat | Trait backend; VIIPER di v0.2; pesan error yang jelas |
| Input dobel (DS4 asli + Xbox virtual) | Kontrol kacau di game | HidHide (M6); README soal Steam Input |
| DS4 tetap ter-cloak setelah crash | Controller "hilang" dari semua app | Uncloak di exit dan panic hook, menu recovery, langkah manual lewat HidHide Configuration Client di README |
| Controller clone beda perilaku | BT tidak masuk mode penuh, feature report gagal | Mode degradasi, timeout di semua feature report, fixture dari clone |
| Menulis output via BT bermasalah di Windows | Rumble/lightbar BT tidak jalan | Coba `write` hidapi dulu, fallback `HidD_SetOutputReport` (crate `windows`); log error |
| Steam Input ikut membaca DS4 | Dobel / berebut lightbar | Dokumentasi setting Steam; kalau proses Steam terdeteksi, beri tips di tooltip |
| Penulisan output (terutama BT) menahan loop baca input | Lag input bertambah saat rumble atau lightbar aktif (hipotesis, belum diukur) | M4b: ukur baseline per skenario, ADR-0002 (penulis output terpisah, coalescing), ukur ulang |
| Mode latensi rendah tidak memperbaiki apa-apa | Fitur yang menjanjikan lebih dari yang terbukti | Terjadi di M4b: tidak ada perbaikan yang terbukti, mode ditunda dan dicatat di ADR-0002 |
| Bit poll-rate BT tidak terdokumentasi di RESEARCH §6 | Interval laporan BT tidak bisa disetel | Riset dari sumber yang boleh dibaca + capture dari Afza; tidak dipakai sebelum terverifikasi (PRD D7) |
| Jendela pengaturan membengkakkan RAM atau startup | Melanggar target PRD §7 | Dibuat saat dibuka, dibebaskan saat ditutup; ADR-0003 memilih teknologi dengan mengukur RAM |
| Agent menebak layout byte | Bug halus yang susah dilacak | Cheat sheet RESEARCH §6, fixture asli, aturan di AGENTS.md |
| Kode GPL ikut tercopy | Masalah lisensi | Aturan AGENTS.md, review, `cargo deny` untuk dependency |
| Game tertentu menolak controller virtual | Game itu tidak bisa dimainkan lewat DS4Tray | Uji per game, catat di README; bukan blocker v0.1 |

## 11. Track riset: driver sendiri (opsional, setelah v0.1)

- **Hanya di VM** Windows 11 (Hyper-V / VirtualBox) dengan test-signing. Jangan di PC gaming: test-signing butuh Secure Boot mati, dan game seperti Valorant menolak jalan tanpa Secure Boot di Windows 11.
- Langkah: build sample dari `microsoft/Windows-rust-driver-samples` dengan `cargo-wdk` → pelajari ViGEmBus (KMDF bus driver) dan DsHidMini (UMDF) → tulis ADR "apakah driver sendiri layak" (biaya EV cert, beban maintenance, manfaat nyata).
- Targetnya belajar dan dokumentasi, bukan rilis.

## 12. Yang perlu Afza siapkan

- Windows 10/11 x64, Rust stable (toolchain MSVC), Visual Studio Build Tools (workload C++), Git + repo GitHub.
- ViGEmBus v1.22.0 terpasang (sebelum M4), HidHide (sebelum M6).
- DS4 + kabel micro-USB **data** (bukan kabel yang cuma bisa charge) + Bluetooth (bawaan atau dongle).
- Untuk M4b: kondisi uji latency (USB dan BT, game atau tes dengan rumble terus-menerus) ditulis di `docs/HARDWARE_TEST.md`; Afza menjalankan dan mengirim log debug.
- Claude Code dijalankan di folder repo.
