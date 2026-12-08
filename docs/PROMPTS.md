# PROMPTS — untuk Claude Code

**Cara pakai:** taruh `AGENTS.md`, `CLAUDE.md`, dan folder `docs/` di root repo → buka terminal di folder itu → jalankan `claude` → paste prompt sesuai tahap. Jalankan berurutan: prompt 0 sekali di awal, lalu prompt 1, lalu prompt 2 untuk setiap milestone berikutnya.

---

## 0. Kickoff: review dokumen (tanpa nulis kode)

```text
Halo! Ini repo baru DS4Tray. Baca AGENTS.md, docs/PRD.md, docs/PLAN.md, dan docs/RESEARCH.md dulu. Jangan nulis kode atau membuat file apa pun di tahap ini.

Tugasmu:
1. Rangkum pemahamanmu soal proyek ini maksimal 10 poin.
2. Sebutkan bagian dokumen yang menurutmu salah, saling bertentangan, atau berisiko, beserta alasannya. Jangan cuma mengiyakan.
3. Cek versi terbaru crate yang disebut di dokumen (hidapi, vigem-client, tray-icon, winit, crossbeam-channel, crc32fast) dan apakah ada breaking change yang memengaruhi PLAN.
4. Usulkan rencana konkret untuk M0 (file apa saja yang dibuat, isi deny.toml, isi workflow CI).

Jawab pakai Bahasa Indonesia, lalu tunggu OK dariku.
```

## 1. Gas M0 + M1

```text
Oke, rencanamu aku setujui [tulis koreksi kalau ada]. Kerjakan M0 lalu M1 sesuai docs/PLAN.md.

Aturan tambahan:
- M1 belum boleh menyentuh hardware. Bangun report sintetis dari layout di RESEARCH §6, dan setiap offset diberi komentar rujukan.
- Buat test CRC yang membandingkan crc32_with_seed dengan implementasi CRC kedua yang kamu tulis terpisah di test.
- Setelah M0 selesai, berhenti sebentar dan laporkan (format "Laporan ke Afza"), baru lanjut M1.
- Akhiri dengan mencentang checklist di PLAN.md dan menulis laporan.
```

## 2. Template milestone berikutnya

```text
Lanjut M{N} sesuai docs/PLAN.md.
1. Tulis rencana dulu: file yang disentuh, langkah, risiko, dan apa yang perlu aku tes di hardware. Tunggu OK.
2. Setelah aku OK: kerjakan, jalankan fmt + clippy + test.
3. Kasih instruksi tes hardware yang persis (perintah + apa yang harus kulakukan dengan controller).
4. Centang checklist di PLAN.md dan laporkan.
```

## 3. Debug hardware (setelah menjalankan ds4ctl)

```text
Ini hasil `ds4ctl {perintah}` dari DS4-ku.
Kondisi: {USB / Bluetooth / dongle}, controller {original / clone / belum tahu}, yang kulakukan selama perintah jalan: {misal: tekan Cross 3x, putar stick kiri, tahan L2}.

{paste output di sini}

Tolong:
1. Cek apakah hasil parsing cocok dengan yang kulakukan. Kalau ada yang beda, jelaskan penyebab paling mungkin dan buktinya dari data.
2. Simpan data ini sebagai fixture di fixtures/ + test regresi.
3. Perbaiki kodenya kalau perlu, lalu update docs/HARDWARE_TEST.md.
```

## 4. Review kode (tanpa mengubah kode)

```text
Review crate {nama crate}. Fokus: kebenaran offset/CRC terhadap RESEARCH §6, error handling, blok unsafe, performa hot path (alokasi, lock), dan kepatuhan lisensi (ada kode yang mirip sumber GPL?).
Urutkan temuan dari yang paling parah. Untuk tiap temuan: file:baris, masalahnya, skenario gagalnya, usulan perbaikan.
Jangan ubah kode dulu.
```

## 5. Kalau agent mulai melenceng

```text
Stop dulu. Baca ulang bagian "Batasan keras" dan "Cara kerja" di AGENTS.md, plus milestone M{N} di docs/PLAN.md.
Jelaskan bagian mana dari kerjaanmu barusan yang keluar jalur, lalu usulkan cara kembali ke rencana. Tunggu OK sebelum mengubah apa pun.
```

## 6. Riset backend VIIPER (sebelum mulai v0.2)

```text
Sebelum implementasi apa pun, riset backend VIIPER:
- Baca README repo Alia5/VIIPER dan dokumentasi crate viiper-client.
- Cek status terbaru usbip-win2 (signed atau belum, known issues, cara instal).
Tulis docs/adr/000X-viiper-backend.md berisi: cara integrasi lewat TCP tanpa membuat DS4Tray terkena GPL, alur instalasi untuk user, perbandingan latency dan risiko dengan ViGEmBus, dan rekomendasi kapan VIIPER jadi default.
Jangan implementasi dulu, tunggu OK.
```

## 7. Track riset driver sendiri (opsional, setelah v0.1)

```text
Ini track belajar, bukan fitur rilis. Semua eksperimen hanya untuk VM Windows dengan test-signing, bukan PC utamaku.
Buat docs/research/driver-track.md berisi:
1. Langkah menyiapkan VM + WDK + cargo-wdk, dan build satu sample dari microsoft/Windows-rust-driver-samples.
2. Ringkasan cara kerja ViGEmBus (KMDF bus driver) dan DsHidMini (UMDF) dalam bahasa sederhana.
3. Analisis biaya & manfaat bikin driver sendiri (EV certificate, maintenance, risiko BSOD) dibanding tetap pakai backend yang sudah ada.
Jangan jalankan perintah admin apa pun. Tulis langkahnya untuk aku jalankan sendiri.
```
