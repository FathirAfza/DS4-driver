# ADR-0005: Menyembunyikan DS4 lewat session blacklist HidHide, cadangan blacklist permanen + catatan pemulihan

- Status: **diterima** (8 Des 2026, disetujui Afza)
- Mengubah: PLAN §4 (sketsa `hidhide-client`: `cloak` / `uncloak` atas blacklist permanen) dan M6
- Bahan: kode sumber HidHide (MIT), dibaca 8 Des 2026: `Shared/HidHideIoctlContract.h`, `HidHide/src/Logic.c`, `HidHide/src/ControlDevice.c`, `HidHideCLI/src/{FilterDriverProxy,Volume,Utils}.cpp`; dokumentasi `docs.nefarius.at/projects/HidHide/API-Documentation`

## Konteks

PRD US-7: kalau DS4Tray crash atau dimatikan paksa, DS4 tidak boleh "hilang". AGENTS.md melarang mengubah state HidHide tanpa jalur uncloak (exit normal, panic hook, menu pemulihan).

Fakta dari kode HidHide:

- Device kontrol `\\.\HidHide` dibuat dengan SDDL yang memberi akses ke semua pengguna; dokumentasi API: "No elevated privileges are required". Belum terbukti di PC Afza.
- Device kontrol eksklusif (`WdfDeviceInitSetExclusive`): hanya satu proses yang boleh membukanya sekaligus. HidHide Configuration Client yang terbuka membuat kita ditolak.
- Sepuluh IOCTL, `CTL_CODE(32769, 2048..2057, METHOD_BUFFERED, FILE_READ_DATA)`: get/set whitelist, blacklist, active, whitelist-inverse, lalu `ADD_SESSION_BLACKLIST` (2056) dan `CLR_SESSION_BLACKLIST` (2057). Daftar memakai format MULTI_SZ (UTF-16, tiap string diakhiri NUL, daftar diakhiri NUL tambahan).
- **Session blacklist** hanya ada di memori kernel, dimiliki PID pemanggil, dan dihapus driver sendiri saat proses itu berakhir (termasuk crash dan kill paksa). Tidak ditulis ke registry.
- Rilis terakhir HidHide v1.5.230 (Mei 2024). Kode session blacklist ada di branch master dan **kemungkinan besar belum ada di rilis itu**; driver lama menjawab IOCTL yang tidak dikenal dengan `STATUS_INVALID_PARAMETER`.
- Blacklist permanen bisa berisi entri milik pengguna atau app lain; README HidHide meminta client tidak menganggap dirinya pemilik tunggal konfigurasi.

## Keputusan

1. **Coba session blacklist dulu.** Kalau driver menolaknya sebagai parameter tidak valid, pakai blacklist permanen untuk sisa run.
2. **Blacklist permanen dijaga empat lapis:**
   - sebelum menambah entri, ID device dicatat di `%LOCALAPPDATA%\DS4Tray\hidden.toml`;
   - exit normal menghapus entri kita dan catatannya;
   - panic hook mencoba hal yang sama;
   - saat start, entri yang masih tercatat dihapus (pemulihan setelah kill paksa, logoff, atau mati listrik). Ditambah menu "Restore DS4" dan langkah manual di README.
3. **Hanya entri milik kita yang diubah**: baca, tambah atau hapus entri kita, tulis lagi, dalam satu kali buka device kontrol. Entri lain tidak disentuh.
4. **Whitelist exe DS4Tray sebelum menyembunyikan**, dalam format path NT (`\Device\HarddiskVolumeN\...`, dari `GetFinalPathNameByHandleW`). Entri whitelist dibiarkan setelah keluar (tidak berbahaya dan dibutuhkan run berikutnya).
5. **Saklar global HidHide (`active`) tidak diubah.** Kalau mati, DS4Tray memberi peringatan saja (keputusan Afza).
6. Device kontrol dibuka per operasi dan langsung ditutup. Kalau sibuk, coba lagi pada pemindaian berikutnya.
7. Label menu dalam bahasa Inggris (keputusan Afza).

## Konsekuensi

- Dengan driver yang mendukung session blacklist, crash tidak pernah meninggalkan DS4 tersembunyi.
- Dengan v1.5.230 (yang akan dipasang Afza), DS4 bisa tetap tersembunyi kalau Windows dimatikan atau logoff saat tray jalan, sampai DS4Tray dibuka lagi, menu "Restore DS4" dipakai, atau langkah README diikuti.
- Panic hook bisa gagal kalau thread yang panik sedang memegang device kontrol; pemulihan saat start menutup celah itu.
- Nomor IOCTL dan format buffer diambil dari header HidHide (MIT) dan dicatat di `THIRD_PARTY_NOTICES.md`.
- Belum diketahui apakah DS4 yang sudah tercolok langsung tersembunyi, atau perlu dicabut-colok dulu. Diuji di Tes 17.
