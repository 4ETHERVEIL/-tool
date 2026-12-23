package com.xenora.tool.core

/**
 * Feature list shown in the in-app About dialog.
 *
 * The app declares no INTERNET permission, so release notes are bundled in the
 * APK instead of fetched. The GitHub Actions publish step reads [FEATURES] to
 * generate the GitHub Release description automatically, so updating this list
 * updates both the in-app About dialog and the release notes.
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
        "Menu Studio dikelompokkan: PAK Tool (Unpack/Repack) dan Lua Tool (Decompile/Compile)",
        "Akses storage wajib diaktifkan saat pertama kali sebelum masuk aplikasi",
        "About & Community: Owner t.me/ZychoRex, Community t.me/xenoradev",
        "Tanpa izin INTERNET — semua proses di perangkat",
    )
}
