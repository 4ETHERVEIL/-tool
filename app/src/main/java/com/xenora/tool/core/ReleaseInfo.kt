package com.xenora.tool.core

/**
 * Feature list shown in the in-app About dialog. The GitHub Actions publish
 * step reads [FEATURES] to generate the GitHub Release description
 * automatically, so updating this list updates both the in-app About dialog
 * and the release notes. In-app update checks fetch this release metadata
 * from GitHub and download the APK directly inside the app.
 */
object ReleaseInfo {
    val FEATURES: List<String> = listOf(
        "Unpack PAK (PAK Tencent/PUBG-style v5–v14, kompresi zstd/zlib, enkripsi AES/SM4/ZUC)",
        "Repack PAK dengan verifikasi otomatis",
        "Decompile Lua 5.3 (.lua / .luac) ke folder LUA_UNPACK",
        "Compile Lua 5.3 mode PUBG Mobile dan Standard Lua 5.3",
        "Workspace /storage/emulated/0/XENORA/ dengan 6 folder: PAK_ORIGINAL, PAK_UNPACK, LUA_ORIGINAL, LUA_UNPACK, EDITTED, RESULT_PAK",
        "Files: ORIGINAL WORKSPACE + browser dua panel dengan breadcrumb",
        "Editor teks bawaan, import file, activity log, dan manajemen penyimpanan",
        "Splash screen video layar penuh (tidak dapat dilewati) dan ikon aplikasi X tanpa lingkaran",
        "Perbaikan 1.1.3: video splash dan video banner Studio kembali tampil di build release (resource video tidak lagi terhapus saat build)",
        "Menu Studio: tampilan awal berisi video banner di atas Choose a tool, PAK Tool, Lua Tool, Workspace snapshot, dan Community; klik tool langsung membuka tampilan Unpack/Repack atau Decompile/Compile dengan Guided flow dan Workspace snapshot",
        "Akses storage wajib diaktifkan saat pertama kali sebelum masuk aplikasi",
        "Update otomatis: cek versi terbaru saat buka aplikasi, unduh APK di dalam aplikasi dengan progres, lalu buka pemasang Android",
        "Proteksi anti-tamper: verifikasi tanda tangan APK saat runtime (Kotlin + native Rust) dan obfuscation R8; APK yang diubah, di-resign, atau di-rename tidak bisa dijalankan",
        "About & Community: Owner t.me/ZychoRex, Community t.me/xenoradev",
        "Pemrosesan file tetap di perangkat; internet hanya dipakai untuk cek update dan unduh APK",
    )
}
