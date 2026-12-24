package com.xenora.tool.core

/**
 * Feature list shown in the in-app About dialog. [UPDATE_HIGHLIGHTS] is the
 * short summary used for in-app update dialogs and generated release notes,
 * so users only see the essential points when an update is available.
 */
object ReleaseInfo {
    val UPDATE_HIGHLIGHTS: List<String> = listOf(
        "Laporan tamper otomatis dikirim ke panel admin saat APK dimodifikasi",
        "Ban perangkat mendukung durasi sementara dan ban permanen",
        "Perangkat otomatis terbuka kembali setelah waktu ban sementara habis",
        "Update APK dikontrol dari admin panel dengan dialog tanpa tombol Tutup",
    )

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
        "Perbaikan 1.1.4: pesan peringatan pada layar aplikasi tidak resmi diperbarui dan tombol Nanti pada dialog update dihapus",
        "Menu Studio: tampilan awal berisi video banner di atas Choose a tool, PAK Tool, Lua Tool, Workspace snapshot, dan Community; klik tool langsung membuka tampilan Unpack/Repack atau Decompile/Compile dengan Guided flow dan Workspace snapshot",
        "Akses storage wajib diaktifkan saat pertama kali sebelum masuk aplikasi",
        "Update terkontrol: dialog update muncul dari target aktif admin panel, unduh APK di dalam aplikasi dengan progres dan verifikasi checksum, lalu buka pemasang Android",
        "Proteksi anti-tamper: verifikasi tanda tangan APK saat runtime (Kotlin + native Rust) dan obfuscation R8; APK yang diubah, di-resign, atau di-rename tidak bisa dijalankan",
        "About & Community: Owner t.me/ZychoRex, Community t.me/xenoradev",
        "UID perangkat xnr-XXXXX (5 digit, stabil setelah reinstall/clear data) tampil di pojok kanan atas header dan terdaftar di panel admin",
        "Kontrol perangkat lewat server: heartbeat otomatis, ban sementara/permanen, buka blokir, dan dialog pengumuman dari admin",
        "Laporan tamper ke panel admin: APK yang dimodifikasi mengirim UID, alasan, package, dan signature ke tab Tamper",
        "Mode maintenance global dari panel admin: layar maintenance tidak dapat dilewati dan otomatis terbuka kembali setelah admin mematikannya",
        "Pemrosesan file tetap di perangkat; internet hanya dipakai untuk heartbeat kontrol perangkat, laporan tamper, cek target update, dan unduh APK update",
    )
}
