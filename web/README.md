# Xenora Admin Panel (Web)

Admin panel web tahap awal untuk mengontrol perangkat Xenora Tool yang terhubung ke Supabase.

Fitur:
- Login admin memakai Supabase Auth (email + password).
- Dashboard statistik: total perangkat, online, diblokir, pengumuman aktif.
- Daftar perangkat: model HP, versi Android, versi app, device key, terakhir aktif.
- Blokir / buka blokir perangkat.
- Catatan admin per perangkat.
- Kirim / nonaktifkan / hapus pengumuman yang akan tampil di aplikasi.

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

Project URL (`https://fiitspyqsmsxdxoexacv.supabase.co`) dan anon public key tersedia di `web/config.js`. Tahap berikutnya: APK akan memanggil RPC `device_heartbeat` setiap aplikasi dibuka dan secara berkala.

```http
POST {SUPABASE_URL}/rest/v1/rpc/device_heartbeat
apikey: {ANON_KEY}
Authorization: Bearer {ANON_KEY}
Content-Type: application/json

{
  "p_device_key": "<install-id-acak>",
  "p_device_model": "Infinix X669C",
  "p_android_version": "12",
  "p_app_version": "1.2.0"
}
```

Response:

```json
{
  "status": "active",
  "blocked_at": null,
  "announcement": {
    "id": "...",
    "title": "...",
    "body": "...",
    "created_at": "..."
  },
  "server_time": "..."
}
```

- `status = "blocked"` → aplikasi menampilkan layar diblokir dan tidak bisa dipakai sampai admin membuka blokir.
- `announcement` tidak null → aplikasi menampilkan pengumuman terbaru.
- `device_key` adalah UUID acak yang dibuat sekali dan disimpan lokal di aplikasi (bukan IMEI/Android ID).

## Keamanan

- RLS aktif: hanya user `authenticated` (admin) yang bisa membaca/mengubah tabel lewat panel.
- Role `anon` tidak punya akses langsung ke tabel; hanya boleh menjalankan RPC `device_heartbeat`.
- Nonaktifkan signup publik supaya hanya akun admin yang dibuat manual yang bisa login.
