# HANDOFF — DS4Tray

> Catatan serah-terima antar sesi. Diperbarui 8 Desember 2026. Bukan sumber kebenaran progres (itu `docs/PLAN.md`); ini cuma konteks supaya sesi berikutnya tidak mulai dari nol. Hapus atau perbarui setiap kali tugasnya berganti.

## 1. Posisi proyek sekarang

- Repo: `F:\Project\Dualshock 4 Drivers`, branch `main`, **belum ada commit**. Belum ada `.gitignore`, belum ada remote GitHub, `gh` belum terpasang. File yang belum di-track: `AGENTS.md`, `CLAUDE.md`, `docs/`, `ds4tray-docs.zip`.
- Isi `docs/`: `PRD.md` (v0.2), `PLAN.md`, `RESEARCH.md`, `PROMPTS.md`, `HANDOFF.md`. **Belum ada kode Rust.**
- **Milestone: belum ada yang dikerjakan.** Semua checklist di PLAN §7 masih kosong. Hari ini hanya dokumen dan desain.
- Toolchain (dicek 8 Des 2026): `rustc` dan `cargo` 1.100.1 (`stable-x86_64-pc-windows-msvc`), `cargo-deny` 0.22.3. VS Build Tools 2022 (MSVC 14.44, Windows SDK 10.0.26100) terpasang dan sudah dites lewat hello-world (build, run, fmt, clippy, test).
- `~\.cargo\bin` ada di PATH sesi baru. Kalau sesi dibuka sebelum Rust dipasang, restart sekali atau awali perintah dengan `$env:Path = "$env:USERPROFILE\.cargo\bin;$env:Path"`.
- `ds4tray-docs.zip` (isinya di dalam folder `ds4tray/`) adalah salinan lama. Dicek 8 Des 2026 dengan hash: `AGENTS.md`, `CLAUDE.md`, `RESEARCH.md`, `PROMPTS.md` identik; `PRD.md` dan `PLAN.md` **berbeda** karena sudah diedit hari ini, jadi zip itu sekarang lebih tua dari repo. Belum disetujui untuk dihapus.

## 2. Yang sudah diputuskan Afza (8 Des 2026)

- **Langsung membangun**, mulai dari M0. Tidak lewat prompt 0 (review dokumen).
- Jendela pengaturan kecil **masuk v0.1** (PRD FR-17): info controller, Lightbar (Auto atau Warna kustom), Mode latensi rendah. Editor profil dan sejenisnya tetap v0.2 (FR-23).
- **Mode latensi rendah** untuk USB dan Bluetooth (PRD FR-18) punya milestone sendiri, **M4b**. Statusnya hipotesis: PLAN §3 hanya mencatatnya sebagai USULAN sampai ADR-0002 disetujui dan ada angka ukur. Batas klaim: hanya latency yang diukur app (radio BT, polling USB, dan ViGEmBus di luar kendali).
- Siluet ikon tray diterima. PRD dan PLAN sudah diedit sesuai semua ini.

## 3. Keputusan yang masih terbuka

**Putuskan di rencana M0** (supaya skeleton benar dari awal):

1. `Feedback` didefinisikan di `vpad` (PLAN §4), tapi dipakai `ds4-map::rumble_to_output`, sedangkan `vpad` memakai `XState` dari `ds4-map`. Itu siklus dependensi antar crate, dan kalau `ds4-map` terpaksa bergantung ke `vpad` ia ikut menarik kode Windows sehingga "inti portable lulus di Linux" (AGENTS.md) bisa gagal. Rekomendasi: pindahkan `Feedback` ke `ds4-map`, atau ubah signature jadi `(u8, u8)`.
2. GitHub: belum ada remote. "CI hijau di commit pertama" (PLAN M0) butuh repo GitHub. Afza membuat repo kosong lalu `git remote add origin <url>`. Sampai itu ada, M0 bisa selesai lokal dan CI diverifikasi saat push pertama.
3. Commit pertama: usul dua commit, `docs:` (AGENTS.md, CLAUDE.md, `docs/`) lalu `chore:` untuk scaffolding M0. Perlu `.gitignore` (minimal `target/`). Putuskan juga nasib `ds4tray-docs.zip`: hapus atau masuk `.gitignore`.

**Putuskan nanti:**

4. `deny.toml` mungkin butuh MPL-2.0. Dugaan: `directories` → `dirs-sys` → `option-ext` (MPL-2.0); belum diverifikasi. Di M0 crate masih kosong, jadi baru bisa dibuktikan lewat `cargo deny check licenses` saat dependency itu ditambah. Jangan menambah MPL-2.0 ke allowlist tanpa OK Afza.
5. Belum ada crate toast notification Windows (dibutuhkan FR-07, FR-14, US-5, US-6). Putuskan sebelum M5, cek lisensinya.
6. ADR belum ditulis: `0001` (M0, ringkas dari RESEARCH §2), `0002` mode latensi rendah (M4b), `0003` teknologi jendela pengaturan / PRD D3 (awal M5). PRD D7: bit poll-rate Bluetooth tidak ada di RESEARCH §6, jadi **tidak boleh ditebak**.
7. `PROMPTS.md` prompt 1 menyuruh M0 + M1 sekaligus, padahal AGENTS.md dan PLAN §0 bilang satu milestone per sesi. Pakai prompt di §6. `PROMPTS.md` belum diperbaiki dan belum punya prompt M4b.

## 4. Desain (figcraft)

- File: `F:\MCP and Skills\figcraft\workspace\DS4Tray-design.figcraft` (di luar repo). Jangan timpa `AppName-design.figcraft` di folder yang sama, itu file lain.
- Isi: ikon tray 5 status × 16/20/24/32 px (component set per ukuran), strip taskbar terang dan gelap, tooltip, menu klik kanan + submenu Lightbar, jendela pengaturan (keadaan Auto dan Kustom), ikon exe (256/48 dengan tile, 32/16 tanpa tile). Bukti pengecekan piksel per ukuran: `DS4Tray-*-pixelcheck.png` di folder yang sama.
- Belum: Afza mereview mock menu dan jendela; ekspor ke `assets/` (butuh OK terpisah); alat `.ico` multi-ukuran belum dipilih; menu dan jendela baru versi terang; teks penjelasan toggle latensi masih placeholder; ikon exe 48 px agak lembut (skala non-integer).
- Kalau perlu figcraft lagi: buka dulu `figcraft.exe --control 47800`, **baru** mulai sesi Claude Code. `/mcp` reconnect tidak menambahkan tool ke sesi yang sudah berjalan. Config MCP memakai `figcraft-cli mcp --attach 47800`, yang oleh CLI-nya sudah ditandai deprecated (belum diubah). M0 tidak butuh figcraft.

## 5. Tugas berikutnya: M0

Kerjakan **M0 saja** (PLAN §7). Kerangka: workspace Cargo + crate kosong sesuai PLAN §2 (edition 2024), `rust-toolchain.toml`, `rustfmt.toml`, `[workspace.lints]`, `deny.toml`, CI GitHub Actions (PLAN §9), `LICENSE-MIT`, `LICENSE-APACHE`, `THIRD_PARTY_NOTICES.md`, README singkat, `docs/adr/0001-backend-vigem-dulu.md`.

Hal yang perlu dijaga:
- Mulai dengan rencana singkat dan tunggu OK Afza sebelum mengubah file (CLAUDE.md).
- Rencana M0 sebaiknya memuat usulan untuk keputusan 1 sampai 3 di atas, dan cek versi terbaru crate yang disebut dokumen (`hidapi`, `vigem-client`, `tray-icon`, `winit`, `crossbeam-channel`, `crc32fast`) beserta breaking change yang memengaruhi PLAN. Dependency baru baru ditambah saat dibutuhkan, dengan alasan di commit.
- Jangan menjalankan perintah yang butuh admin (`bcdedit`, `pnputil`, `devcon`, `sc create`, `reg add HKLM`, installer ViGEmBus/HidHide). Tulis langkahnya untuk Afza.
- Instruksi global Afza (skill dan tool yang ingin dipakai tiap tugas) ada di `F:\Project\Instruction Claude code.txt`. Untuk kode Rust relevan: Antislop code. Jujur soal mana yang benar-benar dipakai.
- Definition of Done: `fmt`, `clippy -D warnings`, dan semua test lulus; checklist M0 dicentang dengan jujur (CI hijau hanya kalau benar-benar terbukti di GitHub).

## 6. Prompt siap tempel untuk sesi M0

```text
Baca docs/HANDOFF.md, AGENTS.md, docs/PRD.md, docs/PLAN.md (§0 sampai §3, §7 bagian M0, §9), dan docs/RESEARCH.md. Kerjakan M0 saja; jangan lanjut ke M1.

Mulai dengan rencana singkat dan tunggu OK sebelum mengubah file apa pun: file yang dibuat, isi deny.toml, isi workflow CI, versi crate yang akan dipin (cek versi terbaru hidapi, vigem-client, tray-icon, winit, crossbeam-channel, crc32fast dan breaking change yang memengaruhi PLAN), serta usulanmu untuk keputusan terbuka nomor 1 sampai 3 di HANDOFF §3.

Jangan menjalankan perintah yang butuh admin. Setelah OK: kerjakan, jalankan fmt + clippy + test, centang M0 di PLAN.md dengan jujur, lalu laporkan dengan format "Laporan ke Afza".
```
