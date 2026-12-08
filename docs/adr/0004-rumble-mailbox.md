# ADR-0004: Rumble dari game lewat mailbox, bukan channel

- Status: diusulkan, disetujui Afza bersama rencana M4 (8 Des 2026)
- Mengubah: PLAN §3 (baris Channel) dan §4 (`Backend::connect_pad`)

## Konteks

PLAN §4 memberi backend sebuah `crossbeam_channel::Sender<Feedback>`. Thread notifikasi `vigem-client`
mengirim `Feedback` (motor besar dan kecil) ke session thread. Rumble itu **state**, bukan event: hanya
nilai terbaru yang penting. Dengan channel yang `bounded` dan `try_send`, pesan "motor mati" bisa
terbuang saat channel penuh, dan controller akan terus bergetar. Channel `unbounded` mengalokasi di
sisi pengirim dan membuat antrean yang harus dikuras.

## Keputusan

`ds4_map::FeedbackMailbox`: satu `AtomicU32` (large | small << 8) di dalam `Arc`. Backend menulis nilai
terbaru (`post`), session membaca (`latest`) tiap putaran loop. `Backend::connect_pad` menerima
`FeedbackMailbox` sebagai ganti `Sender<Feedback>`. Tidak ada lock dan tidak ada alokasi setelah dibuat.

`crossbeam-channel` belum ditambahkan di M4 karena belum ada yang memakainya (lint `unused_dependencies`).
Channel status ke UI dan perintah ke session tetap sesuai PLAN §3 dan masuk di M5.

## Konsekuensi

- Rumble tidak bisa hilang; yang terlambat hanya digantikan nilai yang lebih baru.
- Session membandingkan nilai terbaru dengan `OutputState` terakhir yang terkirim, jadi report output
  hanya ditulis saat ada perubahan (dan maksimal satu per 5 ms).
- Backend lain (VIIPER) memakai mailbox yang sama.
