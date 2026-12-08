# ADR-0001: ViGEmBus sebagai backend pertama

- Status: diterima (8 Des 2026)
- Ringkasan dari: `docs/RESEARCH.md` §2

## Konteks

Game PC modern membaca controller lewat XInput, sedangkan DS4 hanya terlihat sebagai HID generik.
Controller Xbox virtual butuh virtual bus driver kernel yang ditandatangani Microsoft. Membuat
driver sendiri butuh sertifikat EV dan berisiko di PC gaming (test-signing mematikan Secure Boot).
Kita tidak membuat driver kernel; semua kode kita berjalan di user-mode.

## Keputusan

1. v0.1 memakai **ViGEmBus** lewat crate `vigem-client` (MIT). Proyeknya pensiun (archived
   2 Nov 2023, rilis terakhir v1.22.0), tapi binary signed-nya jalan di Windows 10/11 dan paling
   banyak terpasang.
2. Semua akses controller virtual lewat trait `Backend` / `VirtualPad` (PLAN §4), dengan
   `NullBackend` untuk test.
3. v0.2 menambah backend **VIIPER** lewat TCP ke server terpisah (server GPL-3.0, jadi tidak
   di-embed). Ini butuh ADR sendiri.
4. Driver sendiri hanya track riset di VM (PLAN §11), bukan bagian rilis.

## Konsekuensi

- Tidak ada perbaikan upstream kalau update Windows merusak ViGEmBus. Mitigasi: trait backend,
  VIIPER di v0.2, dan pesan error yang jelas.
- Pengguna harus memasang ViGEmBus sendiri; app tidak menginstalnya (butuh admin).
- Input dobel (DS4 asli + Xbox virtual) ditangani HidHide di M6.
