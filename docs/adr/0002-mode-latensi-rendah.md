# ADR-0002: Mode latensi rendah ditunda (no-op) untuk v0.1

- Status: **diusulkan**, menunggu OK Afza (8 Des 2026)
- Mengubah, kalau disetujui: PRD FR-18 dan D8, PLAN §3 (paragraf mode latensi rendah) dan M5 (kartu jendela pengaturan)
- Bahan: `docs/HARDWARE_TEST.md` Tes 13, 14, 15; `docs/RESEARCH.md` §6 (`hw_control`)

## Konteks

PLAN §3 mengusulkan mode latensi rendah dengan empat bagian: (a) thread penulis output terpisah, (b) lightbar Auto hanya menulis saat berubah, (c) prioritas thread dan timer 1 ms, (d) bit poll-rate BT. Dasarnya hipotesis: karena session menulis output di thread yang sama dengan loop baca, satu tulisan yang lambat bisa menahan input berikutnya. PRD FR-18 dan US-10 menjanjikan p99 < 2 ms saat rumble dan lightbar aktif, di USB dan BT.

M4 mengukur span "HID read selesai → submit ke ViGEmBus", yang berakhir sebelum output ditulis. M4b menambah pengukuran durasi `write_output` dan jeda antar report (dipisah biasa vs setelah iterasi yang menulis), skenario `stress` (tulisan sesering batas 5 ms), dan eksperimen interval BT (`ds4ctl rate`).

## Data (DS4 v2 `054c:09cc`, build debug, 8 Des 2026)

| Ukuran | Bluetooth | USB |
|---|---|---|
| Latency read→submit | p50 15 sampai 35 µs, p99 ≤ 90 µs, max 196 µs (semua skenario, termasuk `stress`) | p50 25 sampai 30 µs, p99 ≤ 90 µs, max 147 µs |
| Durasi `write_output` | p50 ±0,2 ms, p99 ≤ 1,0 ms, max 0,97 ms | p50 ±1,95 ms, p99 ±2,24 ms, max 2,28 ms |
| Jeda antar report, biasa | p50 ±4 ms; p99 ±27 sampai 60 ms (juga saat `idle` tanpa tulisan) | p50 8,0 ms; p99 8,4 ms; min 7,4 ms |
| Jeda antar report, setelah tulis | p99 dan max sebanding dengan jeda biasa | p50 8,0 ms, p99 8,3 ms, max 8,4 ms |
| Interval BT 1 / 2 / 4 | laju ±182 sampai 194/s untuk semua nilai (0 juga); median delta timestamp sensor sama (709); interval 1 menambah report hilang (101 vs 27 sampai 54) | tidak berlaku |

Batas bukti: satu controller (original atau clone belum diketahui), build debug, run 18 sampai 35 detik, USB baru skenario `lightbar` (skenario `stress` USB belum dijalankan).

## Analisis

- Loop menulis output **tepat setelah** membaca satu report. Tulisan USB (≤ 2,3 ms) dan BT (≤ 1 ms) selesai jauh sebelum report berikutnya (USB ≥ 7,4 ms, BT rata-rata ±5 ms). Karena itu jeda setelah tulis tidak lebih panjang dari jeda biasa: tidak ada tanda tulisan menahan baca.
- Kasus terburuk yang masih mungkin: report yang tiba tepat saat menulis menunggu paling lama sepanjang tulisan, yaitu ≤ 1 ms di BT dan ≤ 2,3 ms di USB. Di USB itu bisa menyentuh batas p99 2 ms PRD hanya kalau report tiba di dalam jendela tulisan; ukuran menunjukkan itu tidak terjadi pada laju report 8 ms.
- Lonjakan jeda BT (p99 ±27 ms, report bergerombol) muncul juga tanpa satu tulisan (`idle`). Penyebabnya link BT atau stack Windows, di luar kendali app, dan mode latensi rendah tidak bisa memperbaikinya.
- Interval BT: tidak mengubah apa pun di DS4 ini, dan nilai 1 menambah kehilangan.
- Thread berprioritas tinggi dan timer 1 ms: loop menunggu event HID, bukan `Sleep`, dan latency read→submit sudah p99 ≤ 90 µs. Tidak ada angka yang menunjukkan manfaat, sementara biayanya `unsafe` Win32 dan dependency baru.

## Keputusan (diusulkan)

1. **(a) Penulis output terpisah: tidak diimplementasi.** Ditinjau ulang kalau salah satu terjadi di ukuran Tes 14: p99 `write_output` > 4 ms di transport mana pun, p99 jeda setelah tulis melebihi p99 jeda biasa lebih dari 1 ms, atau clone/controller lain menunjukkan tulisan yang jauh lebih lambat.
2. **(b) Lightbar Auto menulis hanya saat berubah:** sudah dipenuhi `OutputSync` (menulis hanya jika `OutputState` berbeda dan paling cepat tiap 5 ms), dengan test `output_is_rate_limited_and_only_sent_on_change`. Mode Auto (warna dari level baterai) tetap M7.
3. **(c) Prioritas thread dan timer 1 ms: tidak dipasang.** Tidak ada `unsafe` Win32 baru, tidak ada `windows-sys`.
4. **(d) Bit interval BT: tidak dipakai.** `OutputState::bt_interval` dan `ds4ctl rate` tetap sebagai alat eksperimen (default 0, output byte-identik, ada test).
5. **Flag `latency.low_latency_bluetooth` / `low_latency_usb` tidak dibuat.** Flag yang tidak mengubah perilaku akan menyesatkan. Kartu "Mode latensi rendah" tidak masuk jendela pengaturan v0.1.
6. **Pengukuran tetap ada:** `OutputTiming` dan skenario `stress` dipertahankan di session sebagai pagar regresi, dan Tes 14 dijalankan ulang di M8 serta pada clone.

## Konsekuensi

- PRD FR-18 menjadi: "pembaruan output tidak boleh menahan pembacaan input; terpenuhi oleh desain session saat ini dan diukur (Tes 14)". Pilihan per transport dan toggle dicabut; D8 ditutup; US-10 diverifikasi lewat Tes 14.
- PLAN M5 kehilangan satu item (kartu Mode latensi rendah); jendela pengaturan v0.1 hanya berisi info controller dan lightbar (M7).
- PLAN M4b selesai tanpa mengubah session thread. Itu hasil yang sah menurut PLAN ("jangan klaim perbaikan tanpa angka").
- Risiko yang diterima: controller atau PC lain bisa berbeda. Pagar regresi di atas yang mendeteksinya, dan keputusan ini bisa dibuka lagi dengan data baru.
