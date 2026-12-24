# Xenora Tool 1.2.4

> **Download APK:** build bertanda tangan tersedia sebagai artifact `xenora-tool-1.2.4-release-apk` di tab **Actions** dan sebagai draft release yang bisa dicek dulu. Setelah lolos pengecekan, admin menekan **Rilis Update** di panel web untuk mempublikasikan `xenora-tool-1.2.4-release.apk` di halaman **[Releases](../../releases)**.

Aplikasi Android **Xenora Tool** (`com.xenora.tool`) untuk mengelola PAK Tencent/PUBG-style dan Lua 5.3 sepenuhnya di perangkat:

- **Studio** — tampilan awal menampilkan **video banner** (`res/raw/studio_video.mp4`) di atas **Choose a tool**, lalu **PAK Tool**, **Lua Tool**, **Workspace snapshot**, dan **Community**. Klik salah satu tool langsung membuka tampilan tool tersebut (PAK Tool: Unpack PAK & Repack PAK, Lua Tool: Decompile Lua & Compile Lua) tanpa menu tambahan, dengan **Guided flow** dan **Workspace snapshot** di bagian bawah; bagian Community tidak ditampilkan di dalam tampilan tool. Tombol speaker dan settings di header sudah dihapus; Settings tetap diakses lewat bottom navigation.
- **Files** — workspace `ORIGINAL WORKSPACE` + browser dua panel untuk enam folder `/storage/emulated/0/XENORA/`.
- **Settings** — diagnostik engine, activity record, preferensi pemrosesan, cek update manual, dan info versi.
- **UID & kontrol perangkat** — setiap perangkat punya UID `xnr-XXXXX` (5 digit angka, dihitung dari `ANDROID_ID` sehingga tetap sama setelah clear data/reinstall) yang tampil di pojok kanan atas header, bisa disalin cepat dari header maupun layar blokir, dan terdaftar di admin panel. Aplikasi mengirim heartbeat ke Supabase saat dibuka dan tiap 60 detik; admin bisa mem-ban perangkat sementara (otomatis terbuka kembali saat waktu habis) atau permanen, membuka blokir, menyalakan mode maintenance global (layar maintenance tidak dapat dilewati), dan mengirim pengumuman yang tampil sebagai dialog. Layar blokir menampilkan alasan ban (`blocked_reason`) dan sisa waktu ban sementara. Di panel admin, perangkat resmi (UID heartbeat) ditampilkan terpisah dari UID crack.
- **Proteksi anti-tamper** — APK yang diubah, di-resign dengan kunci lain, atau di-rename (package/applicationId berbeda) akan menolak berjalan dan menampilkan layar “APK ini telah dimodifikasi” beserta UID perangkat. APK yang terdeteksi mengirim laporan tamper ke panel admin berisi UID, model, versi, alasan, package, dan signature (dengan antrean lokal + retry otomatis saat offline, baik dari pengecekan Kotlin maupun native engine); UID tersebut ditandai permanen sebagai **UID crack** di tab **Tamper** dan dipisahkan dari daftar perangkat resmi. Screenshot layar tamper diambil sekali per UID lalu dikirim otomatis ke bot Telegram. Server memvalidasi format laporan, membatasi laporan menjadi satu per UID setiap 30 detik, dan menyimpan riwayat laporan per UID. Kode Kotlin/Java diobfuscate dengan R8 (resource shrinking dimatikan agar video `res/raw` tidak terhapus); verifikasi tanda tangan dilakukan di Kotlin dan di native engine Rust (membaca APK Signing Block v2/v3).

Repo ini berisi **source code saja, bukan file APK**. Seluruh proyek Android Xenora Tool berada di folder **`apk/`**, sedangkan admin panel web (Supabase) berada di folder **`web/`**. APK dibangun otomatis di GitHub Actions (atau secara lokal) sebagai **release APK bertanda tangan keystore Xenora** dengan nama `app-release.apk`, `applicationId com.xenora.tool`, dan `versionName 1.2.4`. Build CI hanya membuat **draft release**; publikasi ke pengguna dilakukan manual dari panel admin.

---

## Fitur

| Tugas | Input | Output | Engine |
| --- | --- | --- | --- |
| **Unpack PAK** | `PAK_ORIGINAL/*.pak` | `PAK_UNPACK/<nama>/…` + `manifest.json` | `yargi-core` (PAK v5–v14, kompresi zstd/zlib, enkripsi AES/SM4/ZUC) |
| **Decompile Lua** | `LUA_ORIGINAL/` dan opsional `PAK_UNPACK/` (`.lua` / `.luac`) | `LUA_UNPACK/<label>/<path>.lua` (mirror, `.luac` → `.lua`) | `yargi-lua` + `unluac` in-process (fallback ketat → ignore-debug → permissive) |
| **Compile Lua** | semua `.lua` di `LUA_UNPACK/` | `EDITTED/<path>.lua` (bytecode) | Lua 5.3.6 asli + transformasi PUBG atau mode standar |
| **Repack PAK** | `PAK_ORIGINAL/<nama>.pak` + `PAK_UNPACK/<nama>/` + `EDITTED/` | `RESULT_PAK/<nama>.pak` | `yargi-core::repack` (patch slot di tempat, verifikasi default aktif) |

Fitur pendukung:

- **Mode maintenance** — admin dapat menyalakan mode maintenance global dari panel web beserta pesan custom. Aplikasi menampilkan layar maintenance yang tidak dapat dilewati dan otomatis kembali normal setelah admin mematikannya; status maintenance di-cache sehingga tetap berlaku saat offline.
- **Splash screen video** (`res/raw/splash_video.mp4`) diputar sekali layar penuh saat cold start dan tidak dapat dilewati (ketuk layar diabaikan, Back ditahan) sampai video selesai, lalu otomatis masuk ke aplikasi. Seluruh ikon (launcher, header, welcome dialog) memakai tanda **X** cyan dari ikon aplikasi di atas latar hitam polos (tanpa lingkaran).
- **Gerbang akses storage** — setelah splash, pengguna wajib mengaktifkan akses storage lewat tombol **Review storage access**; tanpa izin tersebut menu utama tidak bisa dimasuki. Bagian akses storage di Settings sudah dihapus karena izin diaktifkan di awal.
- **About & Community** — tombol Owner membuka `https://t.me/ZychoRex`, Community membuka `https://t.me/xenoradev`, dan About menampilkan ringkasan fitur singkat di dalam aplikasi.
- **Update terkontrol dari admin panel** — build CI membuat draft release beserta artifact APK untuk dicek dulu. APK 1.2.2 ke atas menampilkan dialog update hanya setelah admin menekan **Rilis Update** di tab **Update** panel web; heartbeat mengirim target aktif (versi, URL APK, ukuran, SHA-256, ringkasan maksimal 4 poin). Tombol **Update sekarang** mengunduh APK langsung di dalam aplikasi dengan bilah progres dan verifikasi checksum, lalu membuka pemasang Android setelah selesai. Dialog update tidak dapat ditutup sebelum update dan tidak memiliki tombol Nanti maupun Tutup. Cek manual tersedia di **Settings → Version → Check for update**.
- Import file lewat document picker Android ke `PAK_ORIGINAL`, `LUA_ORIGINAL`, atau `LUA_UNPACK`.
- Browser workspace dua panel: shortcut enam folder di kiri, breadcrumb + `Folder: n  File: n  Penyimpanan: …` di kanan.
- Editor teks bawaan (UTF-8) untuk file `.lua`, `.json`, `.ini`, `.txt`, dll.; file biner/terlalu besar menampilkan info, share, buka dengan aplikasi lain, dan hapus (dengan konfirmasi).
- Activity record lokal (maksimal 200 entri) + ekspor JSON lewat document picker.
- Preferensi: verifikasi repack, fast repack levels, scan `PAK_UNPACK` saat decompile, mode compile (`PUBG Mobile` / `Standard Lua 5.3`), suara selesai.
- **Pemrosesan file tetap di perangkat** — izin `INTERNET` hanya dipakai untuk heartbeat kontrol perangkat (termasuk target update) dan mengunduh APK update dari server rilis; tanpa analytics dan tanpa upload file pengguna.
- **Catatan proteksi** — APK tetap berupa arsip ZIP sehingga isinya (resource, video, native library) secara teknis masih bisa dilihat dengan tool seperti MT Manager; yang dicegah adalah APK hasil modifikasi/rename/resign agar tidak bisa dijalankan, serta kode Kotlin/Java disamarkan dengan R8.

---

## Struktur workspace

Saat pertama kali dijalankan, aplikasi membuat enam folder (case-sensitive, tanpa file/folder tambahan) di:

```
/storage/emulated/0/XENORA/
├── PAK_ORIGINAL/   # .pak asli — tidak pernah ditimpa
├── PAK_UNPACK/     # hasil unpack: <nama>/… + manifest.json
├── LUA_ORIGINAL/   # input .lua / .luac untuk decompile
├── LUA_UNPACK/     # source Lua hasil decompile / siap edit
├── EDITTED/        # hasil compile Lua / file edit untuk repack
└── RESULT_PAK/     # .pak hasil repack
```

- Akses penuh memerlukan izin **All files access** (`MANAGE_EXTERNAL_STORAGE`) di Android 11+ atau izin storage di Android 8–10.
- Setelah splash selesai, aplikasi menampilkan layar wajib **Review storage access**. Selama izin belum diberikan, menu utama tidak dapat dimasuki; setelah izin diberikan dan kembali ke aplikasi, status dicek ulang otomatis dan aplikasi langsung masuk.

---

## Arsitektur

```
apk/app/                  Aplikasi Android (Kotlin + Jetpack Compose Material 3)
  src/main/java/com/xenora/tool/
    MainActivity.kt       Edge-to-edge, picker import/export, izin storage, resume install update
    core/                 Workspace, EngineRunner, Prefs, ActivityLog, AppLinks, dll.
    ui/                   XenoraViewModel, XenoraApp, layar & komponen Compose
apk/engine/               Workspace Rust (native engine)
  crates/xenora-engine/   CLI engine + protokol NDJSON + kompilasi Lua + transformasi PUBG
  crates/yargi-core/      Reader/extractor/repacker PAK Tencent (Apache-2.0)
  crates/yargi-lua/       Parser & decompiler Lua 5.3 (Apache-2.0)
  vendor/unluac/          unluac-rs (MIT, di-patch lokal)
  third_party/lua-5.3.6/  Source Lua 5.3.6 (MIT) + lua_shim.c
apk/scripts/build-engine.sh  Cross-compile engine → jniLibs/<abi>/libxenora_engine.so
.github/workflows/build.yml  CI: test engine → build .so → assembleRelease (signed) → verify → upload APK → draft release
.github/workflows/pages.yml  CI: deploy folder web/ ke GitHub Pages
supabase/functions/xenora-release/index.ts  Edge Function: daftar draft + publikasi rilis + target update
supabase/functions/xenora-tamper-alert/index.ts  Edge Function: screenshot tamper sekali per UID → bot Telegram
web/                      Admin panel web (HTML/CSS/JS + Supabase)
  index.html, styles.css, app.js
  supabase/schema.sql     Tabel, RLS, dan RPC device_heartbeat/device_tamper_report
  README.md               Panduan setup Supabase & menjalankan panel
```

- Engine dibangun sebagai **executable PIE** untuk `arm64-v8a` dan `x86_64`, lalu dikemas sebagai `libxenora_engine.so` (`extractNativeLibs=true`, `useLegacyPackaging=true`). Kotlin menjalankannya lewat `ProcessBuilder` dari `applicationInfo.nativeLibraryDir`.
- Komunikasi memakai **NDJSON** di stdout: `progress`, `log`, `result`, `error`. Stderr ditangkap untuk diagnostik; exit code non-nol saat gagal.
- Perintah engine:
  - `version`
  - `verify --apk <file>` — memverifikasi sertifikat penanda tangan APK (APK Signing Block v2/v3) terhadap sertifikat rilis Xenora; dipakai `EngineRunner` sebelum setiap tugas
  - `unpack --pak <file> --out <dir> [--clean]`
  - `decompile --out <dir> --source <label>=<folder> [--source …]`
  - `compile --input <dir> --out <dir> --mode pubg|standard [--strip]`
  - `repack --pak <file> --unpacked <dir> --edited <dir> --out <file> --work <dir> [--fast] [--no-verify]`

### Admin panel web (tahap awal)

Folder `web/` berisi admin panel statis untuk memantau dan mengontrol perangkat Xenora Tool lewat Supabase: daftar perangkat resmi, status online/offline, ban sementara (dengan 3 preset durasi yang bisa diatur) atau ban permanen, buka blokir, catatan admin, pengumuman, mode maintenance global, tab **Tamper** yang menampilkan daftar UID crack terpisah dari perangkat resmi beserta laporan APK yang dimodifikasi dan riwayat laporannya (tetap tersimpan walau laporan dihapus), form **Tambah UID Crack** manual (bisa langsung di-ban), aksi ban/buka blokir/hapus laporan/hapus UID crack/jadikan resmi, tab **Update** untuk melihat rilis APK lalu menekan **Rilis Update** atau **Matikan Update**, dan tab **Log** untuk melihat audit log aktivitas admin. Skema database ada di `web/supabase/schema.sql`, sedangkan Edge Function rilis ada di `supabase/functions/xenora-release/index.ts`; panduan lengkap ada di [`web/README.md`](web/README.md). Panel sudah terhubung ke project Supabase Xenora Tool (`web/config.js`, hanya berisi URL + anon public key) dan di-deploy otomatis ke GitHub Pages di `https://4etherveil.github.io/-tool/` lewat `.github/workflows/pages.yml`. APK versi 1.2.1 ke atas mengirim heartbeat ke RPC `device_heartbeat` saat dibuka/resume dan setiap 60 detik selama aplikasi di depan, sehingga perangkat muncul di panel dan bisa diban sementara/permanen, diberi pengumuman, dikenai mode maintenance global, atau menerima target update aplikasi. APK yang terdeteksi dimodifikasi mengirim laporan lewat RPC `device_tamper_report` (khusus APK 1.2.2 ke atas). Mulai APK 1.2.4 layar tamper menampilkan UID perangkat, mengambil screenshot layar tamper satu kali per UID crack, lalu mengirimkannya lewat Edge Function `xenora-tamper-alert` ke bot Telegram dengan caption laporan crack (token bot dan chat ID hanya disimpan di Supabase secrets).

### Aturan pencocokan Repack

File di `EDITTED/` dipetakan ke key `manifest.json` dengan urutan:

1. Relative path persis sama.
2. Suffix terpanjang pada batas `/` (contoh `PAK_UNPACK/game/a.lua` → `game/a.lua`).
3. Fallback case-insensitive (suffix lalu basename jika hanya ada satu kandidat).

File yang cocok di-stage ke `<work>/edited/<key>` bersama salinan `manifest.json`, lalu `repack` dijalankan dan folder kerja dibersihkan. Jika tidak ada file yang cocok, tugas gagal dengan pesan yang jelas. `PAK_ORIGINAL` tidak pernah ditulis.

> **Batas ukuran slot:** `repack` mem-patch isi file di dalam slot entri PAK asli (tanpa membangun ulang indeks PAK). Payload hasil kompresi/enkripsi harus muat di slot tersebut. Jika file edit lebih besar dari slot, entri dilaporkan gagal dengan pesan `data does not fit the allocated slot` dan tidak ada file hasil yang ditulis. Untuk Lua, kecilkan perubahan atau kompilasi ulang source yang ukurannya mendekati aslinya.

### Catatan Compile Lua mode PUBG

- Mode **PUBG Mobile** (default) mengompilasi source dengan compiler Lua 5.3.6 stok, lalu menerapkan invers dari transformasi `restore` YARGI: rotasi opcode low-6-bit, XOR string dengan `STRING_KEY`, dan line info delta ala Lua 5.4 + `abslineinfo`. Header dinormalisasi ke layout `size_t` 32-bit yang dipakai chunk PUBG.
- Round-trip `obfuscate → restore → decompile` diuji di unit test engine, tetapi **penerimaan di dalam game tidak dapat dijamin**. Selalu uji PAK hasil repack di perangkat/game target. Gunakan mode **Standard Lua 5.3** jika membutuhkan bytecode Lua standar.

---

## Build lewat GitHub Actions (disarankan)

1. Buat repo baru di GitHub, lalu unggah seluruh isi folder proyek ini ke branch `main` (pastikan folder `.github/` dan seluruh isi folder `apk/` — `gradle/`, `gradlew`, `scripts/`, `engine/`, dan `app/` — ikut terunggah).
2. Tambahkan **Repository secrets** (Settings → Secrets and variables → Actions) untuk signing release:
   - `XENORA_KEYSTORE_BASE64` — isi file keystore `.jks` yang di-encode base64 (`base64 -w0 apk/keystore/xenora-release.jks`);
   - `XENORA_KEYSTORE_PASSWORD` — password store keystore;
   - `XENORA_KEY_ALIAS` — alias key (`xenora`);
   - `XENORA_KEY_PASSWORD` — password key.
3. Buka tab **Actions** → workflow **Build Xenora Tool APK** berjalan otomatis pada push/PR, atau klik **Run workflow** (`workflow_dispatch`).
4. Workflow akan:
   - memasang JDK 17, Android SDK (platform 35, build-tools 35.0.0, NDK 27.2.12479018), dan Rust stable + target `aarch64-linux-android`, `x86_64-linux-android`;
   - menjalankan `cargo test -p xenora-engine`;
   - menjalankan `bash apk/scripts/build-engine.sh` untuk menghasilkan `apk/app/src/main/jniLibs/arm64-v8a/libxenora_engine.so` dan `apk/app/src/main/jniLibs/x86_64/libxenora_engine.so`;
   - mendekode keystore dari secret ke `apk/keystore/xenora-release.jks` (tidak pernah di-commit);
   - menjalankan `cd apk && ./gradlew assembleRelease --no-daemon`;
   - memverifikasi signature APK dengan `apksigner` (DN `CN=XenoraDev` + SHA-256 sertifikat);
   - memverifikasi resource wajib ada di APK (`raw/splash_video`, `raw/studio_video`, `drawable/ic_xenora_x`, dan minimal 2 file `.mp4`);
   - memverifikasi APK yang sama dengan perintah native `verify --apk` (host build);
   - mengunggah artifact **`xenora-tool-1.2.4-release-apk`** yang berisi `app-release.apk`;
   - pada push ke `main`/`master` atau `workflow_dispatch`, membuat atau memperbarui **draft** GitHub Release `v1.2.4` dengan asset `xenora-tool-1.2.4-release.apk` dan keterangan rilis ringkas (maksimal 4 poin dari `UPDATE_HIGHLIGHTS` di `apk/app/src/main/java/com/xenora/tool/core/ReleaseInfo.kt`). Draft tidak muncul di `/releases/latest`, sehingga pengguna belum menerima dialog update. Jika rilis versi tersebut sudah pernah dipublikasikan, workflow tidak mengubahnya — naikkan `versionName` untuk build berikutnya. Publikasi ke pengguna hanya dilakukan lewat tombol **Rilis Update** di tab **Update** panel admin.
5. Unduh artifact atau draft release dari halaman run Actions, ekstrak, lalu install `app-release.apk` di perangkat Android 8.0+ (arm64) atau emulator x86_64 untuk mengecek build. Setelah lolos pengecekan, buka panel admin → tab **Update** → **Rilis Update**. Karena memakai `applicationId` yang sama dengan build debug lama, uninstall dulu aplikasi versi debug jika signature-nya berbeda.

> Binary `libxenora_engine.so` tidak di-commit (lihat `.gitignore`); selalu dihasilkan oleh workflow/`apk/scripts/build-engine.sh`. File keystore, `keystore.properties`, dan secret tidak pernah masuk repo.

### Build lokal

Kebutuhan: JDK 17, Android SDK Platform 35 + Build-Tools 35.0.0, Android NDK r26+ (disarankan 27.2.12479018), Rust stable ≥ 1.94.

```bash
rustup target add aarch64-linux-android x86_64-linux-android

# 1. Uji engine (opsional tapi disarankan)
(cd apk/engine && cargo test -p xenora-engine -- --nocapture)

# 2. Bangun native engine (butuh ANDROID_NDK_HOME / ANDROID_HOME)
export ANDROID_NDK_HOME="$ANDROID_HOME/ndk/27.2.12479018"
bash apk/scripts/build-engine.sh

# 3. Bangun APK release bertanda tangan
chmod +x apk/gradlew
(cd apk && ./gradlew assembleRelease)
# hasil: apk/app/build/outputs/apk/release/app-release.apk
```

Untuk build lokal, buat `keystore.properties` di dalam folder `apk/` (sudah di-ignore git) dengan isi `storeFile`, `storePassword`, `keyAlias`, `keyPassword`; atau set environment variable `XENORA_KEYSTORE_PATH`, `XENORA_KEYSTORE_PASSWORD`, `XENORA_KEY_ALIAS`, `XENORA_KEY_PASSWORD`. Tanpa konfigurasi tersebut, `assembleRelease` tetap jalan tetapi menghasilkan APK tanpa signature. Build debug tetap tersedia lewat `cd apk && ./gradlew assembleDebug`.

Jika izin execute hilang setelah mengunggah lewat web GitHub, gunakan `bash ./gradlew assembleRelease` dari dalam folder `apk/` (workflow Actions sudah mengatur `chmod +x` otomatis).

Unit test JVM: `(cd apk && ./gradlew testDebugUnitTest)`.

---

## Kustomisasi sebelum build

- **Link Owner / Community** — edit `apk/app/src/main/java/com/xenora/tool/core/AppLinks.kt` (`OWNER_URL = https://t.me/ZychoRex`, `COMMUNITY_URL = https://t.me/xenoradev`).
- **Daftar fitur About & ringkasan update** — edit `apk/app/src/main/java/com/xenora/tool/core/ReleaseInfo.kt` (`FEATURES` untuk About, `UPDATE_HIGHLIGHTS` untuk ringkasan dialog update dan keterangan rilis yang singkat, maksimal 4 poin).
- **Nama aplikasi** — `apk/app/src/main/res/values/strings.xml` (`app_name = Xenora Tool`).
- **Versi** — `versionName = "1.2.4"` di `apk/app/build.gradle.kts` (juga badge header dan kartu Settings membaca `BuildConfig.VERSION_NAME`).
- **Package/applicationId** — `com.xenora.tool` di `apk/app/build.gradle.kts` dan `namespace`.

---

## Troubleshooting

- **Settings → Native engine: UNAVAILABLE** — `libxenora_engine.so` tidak ada/terkompilasi untuk ABI perangkat. Jalankan `apk/scripts/build-engine.sh` atau workflow GitHub Actions, lalu install ulang APK.
- **Layar Review storage access muncul terus** — izin storage belum diberikan. Aktifkan **Allow access to manage all files** (Android 11+) atau izin storage (Android 8–10), lalu kembali ke aplikasi; status dicek ulang otomatis saat resume.
- **Update tidak muncul / gagal diunduh** — APK 1.2.2 ke atas hanya menampilkan dialog update jika admin sudah menekan **Rilis Update** di tab **Update** panel web dan target update aktif; heartbeat dicek saat buka/resume dan setiap 60 detik. Pastikan rilis sudah dipublikasikan dan memiliki asset APK, lalu coba **Settings → Version → Check for update** atau tombol **Coba unduh lagi** di dialog. Saat install pertama kali, izinkan pemasangan dari Xenora Tool bila diminta.
- **Import gagal / ekstensi ditolak** — `PAK_ORIGINAL` hanya menerima `.pak`; `LUA_ORIGINAL` menerima `.lua`/`.luac`; `LUA_UNPACK` hanya `.lua`.
- **Repack: “No files in EDITTED match entries…”** — pastikan hasil Compile Lua ada di `EDITTED/` dan strukturnya cocok dengan manifest (`<key>` persis, suffix path, atau basename unik). Cek jumlah **Matching EDITTED files** di panel Repack.
- **Repack: “data does not fit the allocated slot”** — file yang diedit lebih besar dari slot entri aslinya. Repack bersifat patch in-place; kurangi ukuran file edit (mis. source Lua yang lebih ringkas) lalu compile dan repack ulang.
- **Proses terlalu lama** — gunakan tombol **Cancel** di kartu tugas; proses engine dihentikan dan activity record mencatat pembatalan. Aktifkan **Fast repack levels** di Options untuk kompresi lebih cepat.

---

## Lisensi

Kode proyek: Apache-2.0 (lihat `LICENSE`). Komponen pihak ketiga: lihat `THIRD_PARTY_NOTICES.md` dan file lisensi di `apk/engine/`.
