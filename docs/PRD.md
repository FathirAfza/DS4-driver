# PRD — DS4Tray (nama sementara)

| | |
|---|---|
| Versi dokumen | 0.2 (draft) · 8 Desember 2026 (jendela pengaturan masuk v0.1; mode latensi rendah) |
| Owner | Afza |
| Dokumen terkait | `docs/PLAN.md` (cara bikin), `docs/RESEARCH.md` (dasar keputusan), `AGENTS.md` (aturan agent) |

## 1. Ringkasan

DS4Tray adalah app open source berbasis Rust yang membuat DualShock 4 terbaca sebagai controller Xbox 360 di Windows, dan jalan diam-diam di system tray. Targetnya ringan, latency rendah, gampang dipasang, dan kodenya rapi untuk dipelajari maupun dikembangkan bareng AI agent.

## 2. Masalah

Kebanyakan game PC membaca controller lewat XInput, sementara Windows hanya mengenali DS4 sebagai HID generik. Akibatnya banyak game tidak merespons DS4, mapping-nya kacau, atau rumble-nya mati.

Solusi yang ada punya kekurangan masing-masing. DS4Windows berbasis C#/.NET dan fork-nya bergantian berhenti (fork schmaldeo di-archive Maret 2026). Steam Input hanya berlaku di ekosistem Steam. Tool lain banyak yang closed source atau berbayar. Di bawah semuanya, backend virtual yang dipakai hampir semua tool, ViGEmBus, sudah pensiun sejak 2023.

DS4Tray menjawab ini dengan app native Rust yang kecil, dengan backend controller virtual yang bisa diganti (ViGEmBus sekarang, VIIPER nanti).

## 3. Pengguna

- **Utama:** Afza. PC/laptop Windows, DS4 (original atau clone) via USB dan Bluetooth.
- **Sekunder:** gamer PC Windows yang mau alternatif DS4Windows yang ringan.
- **Kontributor:** developer Rust yang tertarik dengan HID dan input.

## 4. Tujuan & bukan tujuan

### Tujuan v0.1
- **G1** DS4 via USB dan Bluetooth muncul sebagai controller Xbox 360 di game.
- **G2** Rumble dari game diteruskan ke DS4.
- **G3** Tray menampilkan status koneksi, baterai, profil, dan menu dasar.
- **G4** Tidak ada input dobel (integrasi HidHide, opsional).
- **G5** Profil sederhana di file TOML: deadzone, remap tombol, lightbar, kekuatan rumble.
- **G6** Tambahan latency dari app kecil (target di §7), dengan mode latensi rendah untuk USB dan Bluetooth.
- **G7** Jendela pengaturan kecil: info controller, warna lightbar (Auto atau kustom), dan mode latensi rendah.

### Bukan tujuan v0.1
- Driver kernel buatan sendiri (jadi track riset terpisah, lihat PLAN §11).
- Linux/macOS. DS4 sudah didukung bawaan di sana; port menyusul.
- Jendela pengaturan yang lengkap: editor profil, remap, deadzone, dan sejenisnya (v0.2). Di v0.1 semua itu tetap lewat file TOML; jendela hanya memuat isi FR-17.
- Gyro, touchpad sebagai mouse, macro (v0.2).
- DualSense (v0.3).
- Auto-update.
- Telemetri dalam bentuk apa pun (tidak akan pernah).

## 5. User stories

| ID | Cerita | Kriteria terima |
|---|---|---|
| US-1 | Colok DS4 via USB, game langsung mengenali controller Xbox | ≤ 2 detik setelah dicolok, `joy.cpl` menampilkan controller Xbox 360 dan semua tombol/stick bergerak benar |
| US-2 | Pairing via Bluetooth, hasilnya sama seperti USB | Sama dengan US-1, CRC tervalidasi, reconnect otomatis |
| US-3 | Klik kanan ikon tray untuk lihat baterai, ganti profil, atur start with Windows, keluar | Semua item berfungsi tanpa restart app |
| US-4 | Game bergetar, DS4 ikut bergetar | Kedua motor terasa, berhenti saat game berhenti |
| US-5 | Baterai lemah, aku diberi tahu | Notifikasi Windows sekali per sesi saat ≤ 20% |
| US-6 | ViGEmBus belum terpasang, aku dikasih tahu dengan jelas | Notifikasi + cara instal, app tidak crash |
| US-7 | App crash atau ditutup paksa, DS4 tidak "hilang" | Uncloak HidHide jalan di exit normal dan panic; ada menu/cara recovery yang terdokumentasi |
| US-8 | Sebagai dev, aku bisa lihat isi report mentah | `ds4ctl dump` menampilkan hex + hasil parsing |
| US-9 | Aku ganti warna lightbar sesukaku, atau kembali ke Auto, tanpa edit file | Pilih Warna kustom di jendela pengaturan → lightbar berubah ≤ 1 detik, nilai tersimpan sebagai `#RRGGBB` di profil aktif dan bertahan setelah restart. Pilih Auto → warna kembali mengikuti baterai |
| US-10 | Aku main lewat Bluetooth atau kabel, rumble dan lightbar aktif, input tidak terasa lebih lambat | Dengan mode latensi rendah aktif, p99 latency tambahan (§7) tetap < 2 ms saat rumble terus-menerus dan lightbar berubah, di USB dan BT. Diukur di log debug, dijalankan Afza |

## 6. Kebutuhan fungsional

| ID | Kebutuhan | Rilis |
|---|---|---|
| FR-01 | Deteksi DS4: VID `0x054C`, PID `0x05C4` / `0x09CC` / `0x0BA0`, plus allowlist VID/PID tambahan dari config untuk controller clone | v0.1 |
| FR-02 | Parsing input USB (`0x01`) dan Bluetooth (`0x11`, cek CRC; report rusak dibuang dan dihitung) | v0.1 |
| FR-03 | Mode degradasi untuk report BT minimal: tombol & stick tetap jalan, fitur lain nonaktif, peringatan di log dan tooltip | v0.1 |
| FR-04 | Controller Xbox 360 virtual lewat backend (default ViGEmBus) dengan mapping default (PLAN §5) | v0.1 |
| FR-05 | Rumble passthrough dengan pengali kekuatan per profil (0–100%) | v0.1 |
| FR-06 | Lightbar per profil: **Auto** (warna mengikuti baterai: hijau → kuning → merah), **kustom** (`#RRGGBB`), atau mati. Bisa dipilih dari menu, jendela pengaturan, atau config | v0.1 |
| FR-07 | Baterai dan status pengisian di tooltip dan menu; notifikasi saat ≤ 20% | v0.1 |
| FR-08 | Tray: ikon berubah sesuai status, tooltip, menu (§8) | v0.1 |
| FR-09 | Config TOML di `%APPDATA%`; menu "Reload config"; config rusak → pakai default + notifikasi | v0.1 |
| FR-10 | Integrasi HidHide (opsional): deteksi, whitelist diri sendiri, cloak saat tersambung, uncloak saat keluar/panic, toggle di menu | v0.1 |
| FR-11 | Start with Windows (registry `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`), toggle dari menu | v0.1 |
| FR-12 | Single instance: app kedua tidak jalan dan memberi tahu | v0.1 |
| FR-13 | Log berputar (rolling) di `%LOCALAPPDATA%`; menu "Buka folder log" | v0.1 |
| FR-14 | Cek prasyarat: gagal konek ke backend → pesan jelas + link instalasi | v0.1 |
| FR-15 | Koneksi putus → controller virtual dicabut (grace period bisa diatur, default 0 detik) | v0.1 |
| FR-16 | CLI `ds4ctl`: `list`, `dump`, `led`, `rumble`, `run` (headless) | v0.1 |
| FR-17 | Jendela pengaturan (dari menu "Pengaturan…", satu instance): info controller (nama, koneksi, baterai); Lightbar (Auto atau Warna kustom dengan picker, hex, pratinjau, preset Biru/Merah/Hijau/Mati); Mode latensi rendah. Perubahan berlaku langsung tanpa tombol simpan dan ditulis ke config. Jendela dibuat saat dibuka dan dibebaskan saat ditutup | v0.1 |
| FR-18 | Mode latensi rendah, dipilih terpisah untuk Bluetooth dan USB (default aktif): pembaruan output (rumble, lightbar) tidak boleh menahan pembacaan input. Cara kerjanya diputuskan lewat ADR (PLAN M4b). Mode ini hanya mengurangi lag tambahan dari DS4Tray; interval polling controller, radio Bluetooth, dan ViGEmBus di luar kendali app | v0.1 |
| FR-19 | Backend VIIPER (bisa dipilih di config) | v0.2 |
| FR-20 | Gyro → mouse/stick, touchpad → mouse | v0.2 |
| FR-21 | Profil otomatis per aplikasi (berdasarkan proses di foreground) | v0.2 |
| FR-22 | Putus Bluetooth dari tray (hemat baterai) | v0.2 |
| FR-23 | Jendela pengaturan lanjutan: editor profil, remap, deadzone | v0.2 |
| FR-24 | DualSense, output DS4 virtual, port Linux | v0.3 |

## 7. Kebutuhan non-fungsional

| Aspek | Target |
|---|---|
| Latency tambahan (HID read selesai → submit ke backend) | p50 < 0,5 ms, p99 < 2 ms (diukur di log debug) |
| Latency tambahan saat output aktif | Target sama dengan baris di atas ketika rumble menyala terus dan lightbar berubah, di USB dan BT, dengan mode latensi rendah aktif. Diukur per skenario (idle, rumble, lightbar) di log debug |
| Batas klaim latency | Hanya yang diukur app: dari HID read selesai sampai submit ke backend. Latency radio Bluetooth, interval polling USB controller, dan ViGEmBus tidak diukur dan tidak diklaim |
| RAM dan startup dengan jendela pengaturan | Target RAM dan startup berlaku dengan jendela tertutup. RAM saat jendela terbuka diukur dan dicatat (belum ada batas) |
| CPU | < 1% saat 1 controller aktif |
| RAM | < 30 MB |
| Startup | < 1 detik sampai ikon tray muncul |
| Stabilitas | 4 jam main tanpa crash/leak; 20× cabut-colok/reconnect tanpa restart app |
| Jumlah controller | v0.1 wajib 1; desain siap sampai 4 (batas XInput) |
| Hak akses | Pemakaian harian tanpa admin. Kalau operasi HidHide ternyata butuh admin, minta elevasi sekali dengan penjelasan (diverifikasi di M6) |
| Privasi | Offline penuh, tanpa telemetri, tanpa koneksi jaringan (kecuali localhost ke VIIPER di v0.2) |
| Kualitas kode | Rust stable, `clippy -D warnings` bersih, parser dan mapper punya test |
| Lisensi | `MIT OR Apache-2.0`, dependency dicek `cargo-deny` |

## 8. UX tray

**Status ikon.** Desain visual dikerjakan Afza di figcraft: 5 status × ukuran 16/20/24/32 px (DPI 100–200%), satu ikon yang terbaca di taskbar terang maupun gelap. Aset ekspor masuk `assets/` setelah Afza menyetujui. Status harus terbedakan tanpa warna (aman untuk buta warna), jadi tiap status punya badge dengan bentuk berbeda:

| Status | Arti | Penanda bentuk | Lightbar pada ikon |
|---|---|---|---|
| Idle | Tidak ada controller | badan hanya garis tepi, tanpa badge | abu redup |
| USB | Tersambung via kabel / dongle | badge plug | biru |
| Bluetooth | Tersambung wireless | badge lingkaran dengan rune Bluetooth | biru |
| Baterai lemah | ≤ 20% | badge baterai hampir kosong | kuning |
| Error | Backend tidak ditemukan atau gagal | badge segitiga tanda seru | merah |

**Tooltip:** `DS4Tray · DS4 v2 · Bluetooth · 76%`

**Menu klik kanan:**

```
DS4 #1 · Bluetooth · 76% (mengisi)        ← label, tidak bisa diklik
────────────────────────────
Profil              ▸  ● default  ○ fps  ○ racing
Lightbar            ▸  Auto (mode baterai) ✓ · Warna kustom… · Biru · Merah · Hijau · Mati
Sembunyikan DS4 asli (HidHide)        ✓
Pulihkan DS4 (unhide)
────────────────────────────
Pengaturan…
Start with Windows                    ✓
Buka config · Reload config · Buka folder log
────────────────────────────
Keluar
```

**Catatan menu:** "Warna kustom…" membuka jendela pengaturan di kartu Lightbar. Mode latensi rendah tidak ada di menu, hanya di jendela pengaturan. Item yang fiturnya belum ada disembunyikan (PLAN M5).

**Jendela pengaturan (v0.1, FR-17 dan FR-18).** Satu kolom. Desain figcraft baru tersedia untuk tema terang; tema gelap menyusul. Isi:

- Header: nama controller, koneksi, baterai.
- Kartu Lightbar: pilihan Auto atau Warna kustom. Kustom menampilkan area saturasi/kecerahan, slider hue, kolom hex (`#RRGGBB`; input tidak valid ditolak dan nilai valid terakhir dipertahankan), pratinjau, dan preset Biru, Merah, Hijau, Mati.
- Kartu Mode latensi rendah: dua toggle, Bluetooth dan Kabel (USB), default aktif. Teks penjelasan di toggle masih placeholder sampai ADR mode latensi disetujui (PLAN M4b).

**Notifikasi:** baterai lemah; backend tidak ditemukan; HidHide tidak terpasang (sekali saja, bisa dimatikan); controller tersambung (default mati).

## 9. Dependency eksternal

| Komponen | Wajib? | Rilis |
|---|---|---|
| ViGEmBus v1.22.0 | Ya (backend default) | v0.1 |
| HidHide | Disarankan | v0.1 |
| VIIPER + usbip-win2 | Opsional | v0.2 |

## 10. Rencana rilis

- **v0.1 "Bisa main"**: FR-01 sampai FR-18.
- **v0.2 "Nyaman"**: FR-19 sampai FR-23.
- **v0.3 "Lebih luas"**: FR-24.
- **Track riset** (paralel, tidak memblokir rilis): driver sendiri di VM.

## 11. Metrik sukses v0.1

- Afza main minimal 3 game XInput (misalnya GTA V) selama seminggu tanpa DS4Windows.
- Target latency dan resource di §7 tercapai.
- Instal dari nol di PC lain ≤ 10 menit hanya dengan mengikuti README.
- CI hijau; setiap jenis report punya test dan minimal 1 fixture dari controller asli.

## 12. Risiko utama

ViGEmBus tidak diupdate lagi · input dobel · DS4 tertinggal dalam keadaan ter-cloak setelah crash · controller clone · konflik dengan Steam Input · agent menebak layout byte tanpa hardware · penulisan output (terutama BT) menahan input sehingga lag bertambah, dan mode latensi rendah ternyata tidak memperbaiki apa-apa (keduanya masih hipotesis, perlu diukur) · jendela pengaturan membengkakkan RAM dan startup. Detail dan mitigasi ada di PLAN §10.

## 13. Keputusan terbuka

| ID | Pertanyaan | Default sementara |
|---|---|---|
| D1 | Nama final proyek | DS4Tray |
| D2 | Lisensi | `MIT OR Apache-2.0` |
| D3 | Teknologi jendela pengaturan (egui / Slint / Tauri / lainnya) | **Naik ke v0.1**: diputuskan di awal M5 lewat ADR. Syarat: lisensi lolos `cargo-deny`, punya atau mudah dibuatkan color picker, RAM dan startup diukur (jendela dibuat saat dibuka). Tauri/WebView2 mungkin berat untuk target RAM; itu dugaan, perlu diukur |
| D4 | Kapan VIIPER jadi backend default | Setelah sebulan dipakai stabil |
| D5 | Installer membundel ViGEmBus/HidHide atau cukup link | Link ke rilis resmi (v0.1) |
| D6 | DS4 Afza original atau clone? | Dicek di M2, berpengaruh ke Bluetooth |
| D7 | Apakah report Bluetooth `0x11` punya bit untuk mengatur interval kirim (poll rate)? | Tidak dipakai. RESEARCH §6 belum mencatatnya; baru dipakai kalau terverifikasi dari sumber yang boleh dibaca atau capture Afza, dan punya test |
| D8 | Default mode latensi rendah | Aktif untuk USB dan Bluetooth; ditinjau setelah ada hasil ukur di M4b |
