# HANDOFF — DS4Tray

> Catatan serah-terima antar sesi. Diperbarui 8 Desember 2026, setelah M6. Bukan sumber kebenaran progres (itu `docs/PLAN.md` §7); ini konteks supaya sesi berikutnya tidak mulai dari nol. Tugas berikutnya: **M7, mulai dari rancangan di §6** (rencana dulu, tunggu OK Afza).

## 1. Posisi proyek

- Repo `F:\Project\Dualshock 4 Drivers`, branch `main`, remote `https://github.com/FathirAfza/DS4-driver.git`, semua commit sudah di-push (terakhir `cf81a42`). CI untuk `f8516da` (M5) hijau; untuk `cf81a42` belum terlihat saat dicek. `gh` tidak terpasang: cek CI **sekali** lewat `curl https://api.github.com/repos/FathirAfza/DS4-driver/actions/runs?head_sha=<sha>` (tanpa login dibatasi 60 permintaan per jam) atau minta Afza membuka halaman Actions.
- Milestone (PLAN §7):
  - **Selesai:** M0, M1, M3, M4, M4b (latensi rendah ditunda, ADR-0002), M5 (tray + jendela pengaturan; Tes 16), M6 (HidHide; Tes 17).
  - **Sisa kecil yang menunggu Afza:** M2 (capture `usb_buttons`, `usb_sticks`, `usb_triggers`, `usb_touch` dan konfirmasi rumble USB; **jangan karang fixture**), M5 (aset ikon figcraft ke `assets/`; toast "ViGEmBus not installed" belum pernah terlihat), M6 (lihat di tester browser atau game SDL/Steam bahwa hanya Xbox 360 Controller yang tampil).
- PC Afza: ViGEmBus v1.22.0 dan **HidHide v1.5.230** terpasang. Saklar global HidHide sudah dinyalakan Afza. Daftar blacklist HidHide hanya berisi entri DS4Tray (dikelola tray). Tray release (`target\release\ds4tray.exe`, tanpa admin) mungkin sedang jalan dengan DS4 tersembunyi.

## 2. Arsitektur saat ini

| Bagian | Isi |
|---|---|
| `ds4-proto`, `ds4-map` | murni (parse/build report, CRC, mapping, deadzone, `Profile::remap`, rumble scale, `FeedbackMailbox`) |
| `ds4-hid` | hidapi; `DeviceEntry::interface_path()` (jangan di-log) |
| `vpad` | `Backend::{probe, connect_pad}`, `ViGEmBackend`, `NullBackend` |
| `hidhide-client` | `contract` (IOCTL dari header HidHide MIT, MULTI_SZ, edit daftar; murni) + `win` (`Control`, `own_image_path`, `instance_id_from_interface`) |
| `app-core::config` | TOML di `%APPDATA%\DS4Tray\config.toml`, simpan atomik, BOM dibuang, `Lightbar::{Battery, Color, Off}` + `color(percent)` |
| `app-core::session` | loop baca → parse → map → submit; `Controls` (stop, LED, profil berversi, baterai/degraded atomik) |
| `app-core::manager` | thread `ds4-manager`: pindai tiap 2 s, satu sesi, `Status`/`Notice` ke UI lewat `try_send` + `Waker`, `Command::{SetConfig, Shutdown}`, tulis `status.toml` (tiap perubahan + 10 s), `Hider` |
| `app-core::hide` | ADR-0005: whitelist exe → session blacklist (tidak ada di v1.5.230) → cadangan blacklist permanen + `%LOCALAPPDATA%\DS4Tray\hidden.toml`; pemulihan saat start dan di panic hook; hanya entri milik DS4Tray yang dihapus |
| `app-core::statusfile`, `win32` | `status.toml` untuk jendela; `SingleInstance` (mutex bernama) |
| `apps/ds4tray` | winit 0.30 + tray-icon 0.28; ikon sementara digambar di `icons.rs`; menu: label, Hide original DS4 (HidHide), Restore DS4, Settings…, Open config, Reload config, Open log folder, Exit; toast `tauri-winrt-notification` (sumber tampil "Windows PowerShell" sampai ada installer) |
| `apps/ds4tray-settings` | eframe 0.33 `glow`, proses terpisah (ADR-0003), font Segoe UI dari sistem, header controller dari `status.toml`; RAM ±86 sampai 103 MB saat terbuka |
| `apps/ds4ctl` | CLI dev dan tes hardware |

ADR: 0001 ViGEm dulu, 0002 latensi rendah ditunda, 0003 jendela egui proses terpisah, 0004 mailbox rumble, 0005 HidHide session dulu.

## 3. Fakta hardware yang terbukti (DS4 v2 `054c:09cc`, 8 Des 2026)

- **USB:** output `0x05` 32 B, `valid_flag0 = 0x03` (motor + LED); flag blink hanya kalau waktu blink tidak nol. Input `0x01` 64 B, report tiap ±8 ms.
- **Bluetooth:** aktivasi baca feature `0x02` lalu `0x05`, kirim output `0x11`, tunggu `0x11`. Report masuk dipad Windows ke 128 B. CRC input seed `0xA1`, feature `0xA3`. `hidapi::write` 78 B mengembalikan 547. Feature read kadang `os error 170` saat reconnect (di-retry). Putus = `os error 1167` atau 5 s tanpa report.
- **Latensi** (read selesai → submit ViGEm) p99 ≤ 245 µs; `write_output` BT p99 ≤ 1 ms, USB p99 ±2,24 ms; bit interval BT tidak berguna (ADR-0002, Tes 13 sampai 15).
- **Baterai:** USB dengan kabel dilaporkan `charging` dan 95 sampai 100%; BT 95%. Aturan persen SDL dipakai.
- **Tray (Tes 16):** startup ±0,1 sampai 0,3 s, RAM tray 16,5 MB working set (6,3 MB private). Exit 13 ms sampai 2,3 s (tidak konsisten). Cabut-colok USB: sesi berakhir ±2,7 s, pad terbentuk lagi.
- **HidHide (Tes 17):** tanpa admin; v1.5.230 **tanpa** session blacklist (jatuh ke permanen); tersembunyi di BT dan USB (ID berbeda, keduanya dicatat); cabut-colok saat tersembunyi tetap tersambung (whitelist bekerja); kill paksa → DS4 tetap tersembunyi → start berikutnya melepas lalu menyembunyikan lagi.

## 4. Jebakan lingkungan

- **Shell agent di PC Afza jalan sebagai admin.** Program yang dijalankan dari shell ikut admin. Untuk menguji "tanpa admin", jalankan lewat `explorer.exe "F:\Project\Dualshock 4 Drivers\target\release\ds4tray.exe"` lalu cek token proses (`OpenProcessToken` + `TokenElevation`, contoh di riwayat Tes 17).
- `cargo` tidak ada di PATH Bash: pakai PowerShell dengan `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`. PowerShell 5.1: `>` menulis UTF-16, `Set-Content -Encoding utf8` menambah BOM (pakai `[IO.File]::WriteAllText` dengan `UTF8Encoding $false`). Commit message multi-baris lewat Bash heredoc, bukan here-string PowerShell.
- `git push` pertama kali bisa tampak menggantung (credential helper): jalankan `GIT_TERMINAL_PROMPT=0 timeout 120 git push origin main` lalu cek `git ls-remote origin main`.
- Lint yang sering kena (clippy pedantic, MSRV 1.92): `manual_is_multiple_of`, `chunks_exact_to_as_chunks` (pakai `as_chunks::<N>()`), `format_push_string`, `doc_markdown` (backtick nama seperti `MULTI_SZ`), `semicolon_if_nothing_returned`, `type_complexity`, `struct_excessive_bools`, `redundant_closure_for_method_calls`, `box_default`, assert kosong pakai `assert_eq!(x, Vec::<T>::new())`. Lint `unused_workspace_dependencies`: tambahkan dependency workspace hanya saat dipakai.
- Python untuk edit dokumen: pakai string raw (`r"""..."""`) kalau ada backslash, dan cari anchor di dalam bagian yang dituju.
- `deny.toml`: target hanya Windows; pengecualian BSL-1.0 hanya `clipboard-win` dan `error-code`. Hindari `directories` (MPL-2.0).
- Klik menu tray untuk tes otomatis: cari ikon lewat UI Automation (nama diawali `DS4Tray`, kelas `SystemTray*`), klik kanan di tengahnya, lalu klik item berdasarkan posisi. Dengan ikon di (2498, 20): Hide y=53, Restore y=79, Settings y=116, Open config y=143, Reload y=168, Open log y=195, Exit y=232, x=2590. Posisi berubah kalau menu bertambah (M7): ambil screenshot menu dulu.
- Screenshot jendela yang tertutup VS Code: jadikan topmost dengan `SetWindowPos(HWND_TOPMOST)` sebelum `CopyFromScreen`; proses PowerShell harus `SetProcessDPIAware`.
- `ds4ctl` tidak di-whitelist HidHide: saat DS4 tersembunyi, `ds4ctl list` tidak melihat DS4. Itu cara cepat membuktikan "tersembunyi". Untuk memakai `ds4ctl` dengan hardware, Restore DS4 dulu atau Exit tray.

## 5. Keputusan yang masih terbuka

1. **Toast "HidHide is not installed"** muncul setiap start selama centang aktif; PRD §8 minta "sekali saja, bisa dimatikan". Usulan: simpan penanda di config setelah tampil sekali (lihat §6, butir 7).
2. Aset ikon figcraft (`F:\MCP and Skills\figcraft\workspace\DS4Tray-design.figcraft`, server figcraft sering gagal tersambung) dan alat konversi `.ico` belum dipilih. Ikon jendela pengaturan masih ikon default eframe.
3. `PROMPTS.md` usang (prompt M0+M1 sekaligus, belum ada prompt M4 sampai M7).
4. Exit kadang ±2,3 s; penyebab belum diselidiki.

## 6. Rancangan M7 (draf, belum disetujui Afza)

Tujuan PLAN M7: profil dari menu, lightbar (submenu + kartu Lightbar di jendela), notifikasi baterai, Start with Windows, remap. **Selesai kalau: semua FR v0.1 terpenuhi**, jadi celah FR v0.1 lain ikut dihitung: FR-15 (grace period putus, `disconnect_grace_secs` belum dipakai) dan notifikasi "controller tersambung" (PRD §8, default mati).

Urutan kerja yang diusulkan (commit kecil per butir):

1. **Remap dari profil** (`app-core::config`, murni + test). `[profiles.remap]` dengan nama DS4 `cross circle square triangle l1 r1 l2 r2 share options l3 r3 ps touchpad_click` → nama Xbox `a b x y lb rb back start ls rs guide dpad_up dpad_down dpad_left dpad_right none` (huruf besar/kecil bebas). `ProfileConfig::to_profile()` memanggil `Profile::remap`. Nama tidak dikenal: diabaikan dan dilaporkan sebagai peringatan config (toast satu kali saat load/reload).
2. **Config berubah dari luar → manager.** Manager memeriksa mtime `config.toml` tiap tick (500 ms; menyimpang sedikit dari ADR-0003 yang menaruh polling di tray: catat di ADR-0003). Kalau berubah: muat, terapkan, kirim `UiEvent::ConfigChanged(Config)` supaya tray memperbarui salinan dan centang menu. Tray dan jendela sama-sama menulis config: selalu baca-ubah-tulis satu field, simpan atomik.
3. **Menu tray:** submenu **Profile ▸** (satu centang per profil, `CheckMenuItem` yang dijaga eksklusif; dibangun ulang saat config berubah) dan **Lightbar ▸** (Auto (battery), Custom color…, Blue, Red, Green, Off). Preset dan Off ditulis ke profil aktif. "Custom color…" menjalankan `ds4tray-settings.exe --lightbar`.
4. **Kartu Lightbar di jendela pengaturan** (FR-17, US-9): pilihan Auto / Custom; Custom menampilkan color picker egui (area saturasi/kecerahan + slider hue, tanpa alpha), kolom hex (`#RRGGBB` atau tanpa `#`; tidak valid ditolak dan ditandai, nilai valid terakhir dipertahankan), pratinjau, preset Blue/Red/Green/Off. Tanpa tombol simpan: tulis ke config maksimal tiap 150 ms saat drag + sekali saat dilepas. Target: lightbar berubah ≤ 1 detik (tulis → polling 500 ms → `Controls::set_led`). Ukur ulang RAM jendela.
5. **Notifikasi baterai** (FR-07, US-5): saat `percent ≤ general.low_battery_percent` dan sedang tidak mengisi, `Notice::LowBattery(p)` sekali per sambungan; diulang hanya setelah dicas atau sambungan baru. Plus `Notice::Connected` kalau `general.notify_connected = true` (field baru, default `false`).
6. **Start with Windows** (FR-11): `app-core::win32` baca/tulis/hapus nilai `DS4Tray` di `HKCU\Software\Microsoft\Windows\CurrentVersion\Run` (tanpa admin; `RegSetKeyValueW`/`RegDeleteKeyValueW`/`RegGetValueW`, `unsafe` + `// SAFETY:`). Nilai = path exe dalam tanda kutip. Menu centang "Start with Windows"; registry adalah sumber kebenaran (dibaca saat start), `general.start_with_windows` disamakan. Kalau aktif dan path exe berpindah (zip portable), perbarui nilai saat start. Tes: tulis, baca, hapus nilai dengan nama khusus tes.
7. **Toast HidHide sekali saja** (kalau Afza setuju §5 butir 1): field `general.hidhide_notice_shown`, di-set `true` setelah toast tampil; dikosongkan lagi kalau Afza mencentang ulang Hide.
8. **FR-15 grace period:** saat sesi berakhir karena putus, pad virtual "diparkir" `disconnect_grace_secs` detik; sambungan baru dalam jendela itu memakai pad yang sama (game tidak melihat controller hilang). Butuh session mengembalikan pad ke manager (sekarang pad di-drop di thread sesi). Default 0 = perilaku sekarang.
9. **Dokumen:** Tes 18 di `HARDWARE_TEST`, PLAN M7, ADR-0003 (catatan polling di manager), README (profil, remap, Start with Windows).

Keputusan yang perlu ditanyakan ke Afza di awal sesi M7:
- Nilai preset: Blue `#0000FF`, Red `#FF0000`, Green `#00FF00` (terang penuh), atau versi redup (mis. `#0000A0`)?
- Toast HidHide sekali saja (butir 7): setuju?
- FR-15 grace period masuk M7 (butir 8, perubahan terbesar), atau ditunda ke M8/v0.2 dengan catatan di PRD?
- Notifikasi "controller tersambung" default mati (PRD): tetap?

Risiko: tray dan jendela menulis config bersamaan (baca-ubah-tulis kecil, atomik); RAM jendela naik dengan color picker; nilai Run registry menunjuk build debug kalau dicentang dari `cargo run`; grace period menyentuh kepemilikan pad dan shutdown (uji kill dan Exit lagi).

## 7. Prompt siap tempel untuk sesi M7

```text
Baca docs/HANDOFF.md (terutama §4 jebakan dan §6 rancangan M7), AGENTS.md, docs/PRD.md (§6 FR-06, FR-07, FR-11, FR-15, FR-17; §8), docs/PLAN.md (§6, §7 bagian M7), docs/adr/0003 dan 0005, lalu F:\Project\Instruction Claude code.txt. Kerjakan M7 saja.

Mulai dengan rencana singkat berdasarkan rancangan HANDOFF §6 (file yang disentuh, urutan, risiko) dan ajukan keputusan yang tercantum di sana; tunggu OK sebelum mengubah file. Cek sekali status CI commit terakhir.

Jangan menjalankan perintah yang butuh admin (ingat: shell agent sudah admin, jadi uji "tanpa admin" lewat explorer.exe). Jangan ubah state HidHide di luar jalur yang ada. Setelah OK: kerjakan, jalankan fmt + clippy + test + cargo deny, commit kecil, uji di PC Afza sejauh bisa tanpa tangan Afza, lalu laporkan dengan format "Laporan ke Afza".
```
