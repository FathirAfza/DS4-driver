# ADR-0003: Teknologi jendela pengaturan

- Status: **diusulkan** (8 Des 2026), menunggu OK Afza. Tidak ada dependency GUI yang ditambah sebelum OK.
- Mengubah: melengkapi PRD D3 dan PLAN M5. Bila opsi B dipilih: PLAN §2 (satu binary baru) dan `deny.toml` (satu pengecualian lisensi).
- Bahan: probe ukur di luar repo (proyek scratch, build release, PC Afza, 8 Des 2026); hasil `cargo deny` di HANDOFF §4.

## Konteks

PRD FR-17 meminta jendela pengaturan kecil di v0.1: header info controller dan (M7) kartu Lightbar dengan area saturasi/kecerahan, slider hue, kolom hex, pratinjau, dan preset. Di v0.2 (FR-23) jendela itu tumbuh menjadi editor profil, remap, dan deadzone. Syaratnya: lisensi lolos `cargo-deny`, RAM tray < 30 MB dengan jendela tertutup, jendela dibuat saat dibuka dan dibebaskan saat ditutup.

Kandidat yang sudah gugur di `cargo deny` (HANDOFF §4): Slint (lisensi `GPL-3.0-only OR ...`) dan native-windows-gui (`stretch` tanpa metadata lisensi). Sisa dua opsi nyata.

## Pengukuran

Jendela 360×420 dengan satu label, satu tombol (Win32) atau satu color picker (egui), dibiarkan 3 detik, tiga kali jalan.

| | A. Win32 murni (`windows-sys`) | B. egui/eframe (backend `glow`) |
|---|---|---|
| RAM (working set) | 12,8 sampai 13,4 MB (private 1,9 MB) | 85,6 sampai 107,6 MB (private 88 sampai 99 MB) |
| Waktu sampai jendela tampil | 28 sampai 40 ms | 158 sampai 345 ms |
| Ukuran exe (release) | 133 KB | 4,4 MB |
| Lisensi dependency baru | tidak ada | BSL-1.0 (`clipboard-win`, `error-code`) ditolak `deny.toml`. Dengan font bawaan egui ditambah OFL-1.1 dan Ubuntu-font-1.0 |
| `unsafe` | banyak (class jendela, message loop, GDI), dan `unsafe` hanya boleh di `vpad`, `hidhide-client`, `app-core` (AGENTS.md) | tidak ada di kode kita |
| Color picker M7 | digambar sendiri lewat GDI (atau dialog `ChooseColor` bawaan Windows tanpa pratinjau/hex sesuai mock) | `color_picker` bawaan egui, hex dan preset mudah |
| Editor v0.2 | komponen native (trackbar, combobox) tapi semua lewat `unsafe` dan pesan Win32 | widget siap pakai |

Batas bukti: probe sengaja minimal (satu widget), build release, satu PC, tanpa mengukur GPU driver lain. Angka egui naik kalau jendelanya lebih besar. Angka tray sendiri: ±19 MB (build debug, tanpa controller).

## Keputusan yang diusulkan: B, sebagai proses terpisah

`ds4tray-settings.exe` (crate baru `apps/ds4tray-settings`) memakai eframe dengan backend `glow`. Tray menjalankannya dari menu "Pengaturan…" dan tidak menahan apa pun darinya.

- **Kenapa proses terpisah, bukan di dalam tray:** eframe menjalankan event loop `winit` sendiri, dan `winit` hanya mengizinkan satu event loop per proses (tray sudah memakainya). Proses terpisah juga satu-satunya cara RAM kembali ke nol saat jendela ditutup, jadi target < 30 MB di tray tidak tersentuh (86 MB hanya selama jendela terbuka).
- **Font:** jangan memakai font bawaan egui (menghindari OFL-1.1 dan Ubuntu-font-1.0). Muat Segoe UI dari `C:\Windows\Fonts` saat jalan (ada di Windows 10/11); kalau file tidak ada, catat error di log dan jangan buka jendela. Pemuatan font ini belum dicoba dan perlu dicek di PC Afza sebelum dianggap beres.
- **Lisensi:** satu pengecualian di `deny.toml` untuk BSL-1.0 hanya pada `clipboard-win` dan `error-code` (`exceptions`), bukan masuk allowlist umum. BSL-1.0 (Boost) permisif, bukan copyleft; tetap butuh OK Afza karena kebijakan proyek hanya menyebut MIT, Apache-2.0, BSD, Zlib, ISC, Unicode-3.0.
- **Sinkron dengan tray tanpa IPC:** jendela menulis perubahan ke `config.toml` (tulis atomik yang sudah ada); tray memeriksa waktu modifikasi file tiap tick (500 ms) dan mengirim `SetConfig` ke manager, jadi perubahan tampil ≤ 1 detik (US-9). Info controller untuk header dibaca dari berkas status kecil yang ditulis tray tiap status berubah (`%LOCALAPPDATA%\DS4Tray\status.toml`), dibaca jendela tiap 500 ms. Tanpa socket, tanpa pipe, tanpa jaringan.
- **Satu instance:** mutex bernama `Local\DS4Tray-settings` (helper `SingleInstance` yang sudah ada). Klik kedua tidak membuat jendela kedua; tidak memfokuskan jendela lama (butuh `unsafe` tambahan), dicatat sebagai keterbatasan.

## Alternatif yang ditolak

- **A, Win32 murni:** menang telak di RAM dan waktu buka, tapi menambah banyak `unsafe` di luar tempat yang diizinkan AGENTS.md, memaksa color picker M7 digambar sendiri, dan membuat editor v0.2 mahal. Pantas dipilih kalau Afza menomorsatukan RAM saat jendela terbuka; konsekuensinya aturan `unsafe` perlu diperluas ke crate UI.
- **egui di dalam proses tray:** gagal karena satu event loop per proses, dan RAM tidak kembali setelah ditutup.
- **Slint, native-windows-gui:** gugur lisensi (lihat Konteks). **Tauri/WebView2:** tidak diukur; bergantung pada runtime WebView2 dan hampir pasti lebih berat dari egui.

## Konsekuensi

- Bila disetujui: M5 menambah crate `ds4tray-settings` (header info controller, tanpa kartu latensi), pengecualian BSL-1.0, polling mtime di tray, dan penulis `status.toml`. Kartu Lightbar tetap M7.
- Ukur RAM jendela terbuka di PC Afza dan catat di `docs/HARDWARE_TEST.md`. Tidak ada batas yang dijanjikan untuk angka itu (PRD §7).
- Bila Afza memilih A: ADR ini direvisi, aturan `unsafe` di AGENTS.md diperluas, dan M5 memakai `windows-sys` dengan fitur `Win32_UI_WindowsAndMessaging` dan `Win32_Graphics_Gdi`.
