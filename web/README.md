# Xenora Admin Panel (Web)

Admin panel web tahap awal untuk mengontrol perangkat Xenora Tool yang terhubung ke Supabase.

Fitur:
- Login admin memakai Supabase Auth (email + password).
- Dashboard statistik: total perangkat resmi, online, diblokir, pengumuman aktif (UID crack tidak dihitung).
- Daftar perangkat resmi: model HP, versi Android, versi app, UID (`xnr-XXXXX`), terakhir aktif. UID crack dipisahkan ke tab **Tamper**.
- Ban perangkat sementara (dengan masa berlaku) atau permanen, plus buka blokir. Ban sementara otomatis terbuka kembali saat waktunya habis.
- Tiga preset durasi ban sementara yang bisa diatur di tab **Tamper** (default 1 jam, 1 hari, 7 hari).
- Catatan admin per perangkat resmi.
- Kirim / nonaktifkan / hapus pengumuman yang akan tampil di aplikasi.
- Tab **Tamper**: daftar permanen **UID Crack** dari APK yang dimodifikasi/di-resign/di-rename (model, versi, alasan, package, signer, jumlah laporan jika masih ada) beserta **riwayat laporan** per UID yang bisa dibuka, tombol ban cepat sesuai preset atau ban permanen, buka blokir, hapus detail laporan & riwayat (UID crack tetap terdaftar), jadikan resmi, dan hapus UID crack. Tersedia juga form **Tambah UID Crack** manual (model/catatan opsional, bisa sekaligus ban sementara/permanen). Tab menampilkan badge jumlah UID crack, dan tiap UID menampilkan waktu **Telegram terkirim** jika screenshot laporannya sudah dikirim ke bot Telegram.
- Tab **Maintenance**: mode maintenance global dengan toggle aktif/nonaktif + pesan maintenance yang tampil di semua perangkat (perangkat yang diblokir tetap melihat layar blokir). Tab menampilkan badge **Aktif** saat maintenance menyala.
- Tab **Update**: daftar rilis APK (draft & sudah terbit) dari Edge Function, tombol **Rilis Update** untuk mempublikasikan rilis dan mengaktifkan dialog update di APK 1.2.2+, serta tombol **Matikan Update** untuk menonaktifkan target update. Tab menampilkan badge **Aktif** saat target update menyala.
- Tab **Log**: audit log 100 aktivitas admin terbaru (ban/unban, laporan tamper, tambah UID crack, pengumuman, maintenance, update, catatan) beserta waktu, target, detail, dan email admin.

## 1. Siapkan Supabase

1. Buat project baru di [Supabase](https://supabase.com) (disarankan region **Singapore**).
2. Buka **SQL Editor**, tempel isi file [`supabase/schema.sql`](supabase/schema.sql), lalu klik **Run**.
3. Buka **Project Settings → API**, catat:
   - **Project URL** (contoh: `https://xxxx.supabase.co`)
   - **anon public** key
   - **Jangan pernah** memakai `service_role` key di web atau APK.
4. Buka **Authentication → Users → Add user**, buat akun admin (email + password).
5. Buka **Authentication → Providers → Email**, matikan **Allow new users to sign up** agar tidak ada yang bisa mendaftar sendiri.

## 2. Jalankan admin panel

Project URL dan anon public key sudah diisi di `web/config.js` untuk project Supabase Xenora Tool, jadi panel bisa langsung dipakai tanpa mengisi konfigurasi lagi — cukup login dengan akun admin. Jika ingin memakai project Supabase lain, klik **Ubah koneksi Supabase** di halaman login atau ubah `web/config.js`.

Dari root repo:

```bash
python3 -m http.server 8080 --directory web
```

Buka `http://localhost:8080`, lalu login dengan akun admin yang sudah dibuat.

Untuk hosting, folder `web/` bisa langsung di-deploy sebagai situs statis (GitHub Pages, Netlify, Cloudflare Pages, Vercel, atau hosting statis lain). Tidak butuh build step.

### GitHub Pages (otomatis)

Panel ini sudah terpasang untuk deploy otomatis ke GitHub Pages lewat workflow [`.github/workflows/pages.yml`](../.github/workflows/pages.yml):

- URL: `https://4etherveil.github.io/-tool/`
- Setiap push ke `main` yang mengubah `web/**` otomatis men-deploy ulang.
- Bisa juga dijalankan manual dari tab **Actions → Deploy Xenora Admin Panel → Run workflow**.
- Sumber Pages di repo harus diset ke **GitHub Actions** (Settings → Pages → Build and deployment → Source: **GitHub Actions**).

Catatan: jika repo dijadikan **private**, GitHub Pages pada repo private memerlukan paket GitHub yang mendukung Pages untuk repo private (misalnya GitHub Pro/Team).

## 3. Menghubungkan ke APK Xenora Tool

Project URL (`https://fiitspyqsmsxdxoexacv.supabase.co`) dan anon public key tersedia di `web/config.js`. APK versi 1.2.1 ke atas memanggil RPC `device_heartbeat` saat aplikasi dibuka/resume dan setiap 60 detik selama aplikasi di depan. Mulai APK 1.2.2, heartbeat juga membawa target update dari admin panel.

```http
POST {SUPABASE_URL}/rest/v1/rpc/device_heartbeat
apikey: {ANON_KEY}
Authorization: Bearer {ANON_KEY}
Content-Type: application/json

{
  "p_device_key": "xnr-48291",
  "p_device_model": "Infinix X669C",
  "p_android_version": "12",
  "p_app_version": "1.2.2"
}
```

Response:

```json
{
  "status": "active",
  "blocked_at": null,
  "blocked_until": null,
  "blocked_reason": "",
  "announcement": {
    "id": "...",
    "title": "...",
    "body": "...",
    "created_at": "..."
  },
  "maintenance": {
    "active": false,
    "message": "Xenora Tool sedang dalam maintenance. Silakan coba lagi beberapa saat lagi."
  },
  "update": {
    "active": false,
    "version": "",
    "tag": "",
    "notes": "",
    "apk_url": "",
    "size_bytes": 0,
    "sha256": null
  },
  "server_time": "..."
}
```

- `status = "blocked"` → aplikasi menampilkan layar diblokir dan tidak bisa dipakai sampai admin membuka blokir. `blocked_until` berisi waktu berakhir untuk ban sementara, atau `null` untuk ban permanen. Saat `blocked_until <= now()`, `device_heartbeat` otomatis mengubah perangkat kembali `active` sehingga aplikasi bisa dibuka lagi pada pengecekan status berikutnya (APK 1.2.2+ juga membuka layar blokir sementara secara lokal jika waktunya sudah lewat). `blocked_reason` mencatat sumber ban, misalnya `Ban admin` atau `Laporan tamper`.
- `maintenance.active = true` → perangkat yang tidak diblokir menampilkan layar maintenance dan tidak bisa memakai aplikasi sampai admin mematikan mode maintenance. Status maintenance di-cache dan tetap dipakai saat offline.
- `announcement` tidak null → aplikasi menampilkan pengumuman terbaru sekali per pengumuman (tidak tampil saat perangkat diblokir atau maintenance).
- `update.active = true` dan versinya lebih baru dari versi terpasang → aplikasi menampilkan dialog update dari target admin panel; APK diunduh di dalam aplikasi dengan verifikasi ukuran + SHA-256 lalu pemasang Android dibuka. Jika tidak aktif atau versinya tidak lebih baru, dialog update tidak muncul. Detail ada di bagian Edge Function rilis di bawah.
- `device_key` berisi UID perangkat `xnr-XXXXX` (5 digit angka) yang dihitung deterministik dari `ANDROID_ID` (SHA-256 mod 100000). UID tetap sama setelah clear data/uninstall/reinstall selama signing key aplikasi sama dan perangkat tidak di-factory reset; UID ditampilkan di pojok kanan atas header aplikasi.
- Karena 5 digit hanya punya 100.000 kombinasi, dua perangkat secara teori bisa mendapat UID yang sama.

### Laporan tamper (tab Tamper)

APK 1.2.2+ yang gagal verifikasi package/signature (atau gagal verifikasi signature native) mengirim laporan ke RPC `device_tamper_report` sebelum/di samping menampilkan layar tamper:

```http
POST {SUPABASE_URL}/rest/v1/rpc/device_tamper_report
apikey: {ANON_KEY}
Authorization: Bearer {ANON_KEY}
Content-Type: application/json

{
  "p_device_key": "xnr-48291",
  "p_device_model": "Infinix X669C",
  "p_android_version": "12",
  "p_app_version": "1.2.2",
  "p_reason": "Signature APK tidak cocok dengan sertifikat resmi",
  "p_reported_package": "com.xenora.tool",
  "p_reported_signer": "..."
}
```

- Laporan disimpan di tabel `tamper_reports` (ringkasan terbaru, satu baris per UID, `report_count` bertambah untuk laporan yang diterima) dan `tamper_events` (riwayat setiap laporan: waktu, model, versi, alasan, package, signer). RPC juga membuat/memperbarui baris di `devices` dengan `is_tampered = true` dan `tamper_marked_at`, sehingga UID crack langsung terpisah dari perangkat resmi di panel.
- **Validasi & rate limit:** RPC menolak UID yang bukan format `xnr-XXXXX`, alasan kosong/terlalu pendek, package tidak valid, dan signer yang bukan hash SHA-256 64 hex (signer kosong tetap diizinkan). Laporan untuk UID yang sama dibatasi maksimal satu per 30 detik; laporan berlebih mengembalikan `200` dengan `throttled: true` tanpa menambah `report_count` maupun riwayat.
- **Antrean & retry APK 1.2.4:** laporan tamper dari pengecekan Kotlin maupun native engine disimpan dulu di antrean lokal. Jika offline/gagal, laporan dicoba ulang otomatis saat aplikasi dibuka/resume dan setiap heartbeat 60 detik; balasan HTTP 2xx (termasuk `throttled: true`) menandai laporan terkirim. Payload yang ditolak validasi server (HTTP 400/404/422) dibuang agar tidak memblokir antrean.
- **Layar blokir APK 1.2.4:** membaca `blocked_reason` dari heartbeat (disimpan di cache lokal) dan menampilkannya di layar blokir bersama sisa waktu hitung mundur untuk ban sementara. UID di layar blokir dan header dapat disalin cepat.
- **Pemisahan UID resmi dan crack:** tab **Perangkat** serta statistik hanya menampilkan `devices` dengan `is_tampered = false` (heartbeat resmi). Tab **Tamper** menampilkan semua `is_tampered = true`, semua UID di `tamper_reports`, dan semua UID di `tamper_events`; walaupun detail laporan dihapus, UID crack tetap tersimpan. Aksi yang tersedia: ban cepat/permanen, buka blokir, **Hapus laporan** (menghapus `tamper_reports` + `tamper_events`), **Jadikan resmi** (menghapus tanda crack + laporan + riwayat), dan **Hapus UID crack** (menghapus baris crack + laporan + riwayat).
- **Tambah UID Crack manual:** form di tab **Tamper** menerima UID `xnr-XXXXX`, model dan catatan opsional, serta pilihan tindakan awal (tandai saja, ban sementara sesuai preset, atau ban permanen). Jika UID sudah terdaftar sebagai perangkat resmi, panel meminta konfirmasi sebelum memindahkannya ke daftar crack.
- **Audit log:** aksi admin dari panel dicatat ke tabel `admin_audit_log` dan ditampilkan di tab **Log** (100 aktivitas terbaru).
- **Alert screenshot ke Telegram (sekali per UID):** APK 1.2.4 menampilkan UID di layar tamper, mengambil screenshot layar tamper satu kali per UID, lalu mengirimkannya ke Edge Function `xenora-tamper-alert` (lihat bagian 5). Edge Function memvalidasi payload, menandai `devices.telegram_alerted_at` secara atomik, mengirim foto lewat Telegram `sendPhoto`, dan mengembalikan `already_sent: true` untuk permintaan berikutnya agar Telegram tidak menerima laporan dobel. Jika upload gagal/offline, APK menyimpan screenshot yang sama dan mencobanya lagi saat aplikasi dibuka. Penanda `telegram_alerted_at` di-reset saat admin memilih **Jadikan resmi**; **Hapus UID crack** menghapus baris `devices` beserta penandanya.
- Caption Telegram:
  ```text
  Laporan crack
  • Device : (model device)
  • uid : (uid)
  • alasan : (alasan crack)
  • Jam : 24/12/2026 13.06 WIB
  ```
  Waktu memakai zona `Asia/Jakarta` (WIB) dari server.
- Migrasi otomatis di `schema.sql` menandai `devices` lama yang sudah punya laporan tamper sebagai crack dan mengisi `tamper_events` dari ringkasan lama bila belum ada.
- Admin bisa memilih tiga durasi ban sementara yang tersimpan di tabel `ban_settings` (dalam menit), atau **Ban Permanen**. Masa ban sementara disimpan di `devices.blocked_until`; setelah lewat, heartbeat otomatis membuka perangkat.
- Batasan: pelaku crack yang mem-patch total pengecekan tamper bisa memblokir atau memalsukan laporan. Ban bekerja berdasarkan UID yang dikirim; pada Android 8+, APK yang di-resign dengan kunci lain biasanya menghasilkan UID berbeda dari APK resmi sehingga UID crack terpisah dari UID resmi.

## 4. Edge Function rilis (tab Update)

Tab **Update** memakai Edge Function `xenora-release` di [`../supabase/functions/xenora-release/index.ts`](../supabase/functions/xenora-release/index.ts).

- Alur: push `apk/**` → CI build + artifact `xenora-tool-<versi>-release-apk` + **draft** GitHub Release. Draft tidak muncul di `/releases/latest`, jadi pengguna belum menerima dialog update.
- Buka panel → tab **Update** → klik **Rilis Update** pada draft yang sudah dicek. Edge Function mempublikasikan draft di GitHub, mengambil asset APK (URL, ukuran, SHA-256, catatan maks 4 poin), lalu mengaktifkan target di tabel `app_update`.
- Heartbeat `device_heartbeat` mengembalikan `update` dari `app_update`; APK 1.2.2+ menampilkan dialog hanya jika `update.active = true` dan versinya lebih baru. **Matikan Update** menonaktifkan target untuk APK 1.2.2+.
- Secret Edge Function (disimpan di Supabase, **bukan** di repo/APK):
  - `GITHUB_RELEASE_TOKEN` — GitHub fine-grained token untuk repo `4ETHERVEIL/-tool`, permission **Contents: Read and write**.
  - `GITHUB_REPO` — `4ETHERVEIL/-tool` (opsional, default).
- Deploy function membutuhkan Supabase Personal Access Token (cukup saat deploy; boleh di-revoke setelahnya) dan `schema.sql` terbaru sudah dijalankan agar tabel `app_update` + field `update` pada RPC tersedia.
- Catatan kompatibilitas: APK 1.2.1 masih mengecek GitHub Release terbaru yang sudah terbit. Draft aman, tetapi setelah admin menekan **Rilis Update**, pengguna 1.2.1 juga akan melihat dialog update; **Matikan Update** hanya berlaku untuk 1.2.2+.

## 5. Edge Function alert tamper (Telegram)

Edge Function `xenora-tamper-alert` di [`../supabase/functions/xenora-tamper-alert/index.ts`](../supabase/functions/xenora-tamper-alert/index.ts) menerima screenshot JPEG base64 dari APK 1.2.4 dan meneruskannya ke bot Telegram.

- Endpoint: `POST {SUPABASE_URL}/functions/v1/xenora-tamper-alert` dengan header `apikey` + `Authorization: Bearer {ANON_KEY}` (fungsi memakai `verify_jwt = true`).
- Payload: `uid`, `device_model`, `android_version`, `app_version`, `reason`, `reported_package`, `reported_signer`, `captured_at`, dan `image_base64` (JPEG polos atau data URL JPEG, maksimal 1,5 MB).
- Sekali per UID: klaim `telegram_alerted_at` dilakukan dengan `PATCH` bersyarat `telegram_alerted_at=is.null` memakai `service_role` di server. Kalau Telegram gagal, klaim dilepas lagi supaya APK bisa mencoba ulang.
- Secret Edge Function (simpan di Supabase, **jangan** ditulis di repo/APK/panel):
  - `TELEGRAM_BOT_TOKEN` — token bot dari BotFather.
  - `TELEGRAM_CHAT_ID` — ID chat/grup tujuan (bisa juga channel/group ID).
  - `TELEGRAM_MESSAGE_THREAD_ID` — opsional, untuk topik tertentu di grup.
- Set lewat Supabase Dashboard → **Edge Functions → Secrets**, atau Supabase CLI: `supabase secrets set TELEGRAM_BOT_TOKEN=... TELEGRAM_CHAT_ID=...`.
- Deploy ulang setelah mengubah source: `supabase functions deploy xenora-tamper-alert` (atau lewat Supabase Dashboard/Management API). `schema.sql` terbaru sudah menambahkan kolom `devices.telegram_alerted_at` dan grant `service_role` yang dibutuhkan fungsi ini.

## Keamanan

- RLS aktif: hanya user `authenticated` (admin) yang bisa membaca/mengubah tabel lewat panel.
- Role `anon` tidak punya akses langsung ke tabel; hanya boleh menjalankan RPC `device_heartbeat` dan `device_tamper_report`.
- Tabel `app_update` hanya bisa diakses role `authenticated`; target update dikirim ke APK lewat RPC `device_heartbeat`.
- Tabel `tamper_reports`, `tamper_events`, `ban_settings`, dan `admin_audit_log` hanya bisa diakses role `authenticated`; laporan tamper masuk lewat RPC `device_tamper_report` yang memvalidasi format UID/alasan/package/signer dan menerapkan rate limit 30 detik per UID.
- Edge Function `xenora-release` memverifikasi JWT admin dan menyimpan token GitHub hanya di secret Supabase (tidak pernah masuk repo atau APK).
- Edge Function `xenora-tamper-alert` memverifikasi JWT, memvalidasi format UID/alasan/package/signer dan ukuran JPEG, serta menyimpan token bot Telegram dan chat ID hanya di secret Supabase. `service_role` hanya dipakai di dalam Edge Function dan tidak pernah dikirim ke panel/APK.
- Nonaktifkan signup publik supaya hanya akun admin yang dibuat manual yang bisa login.
