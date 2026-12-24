package com.xenora.tool.core

/**
 * [FEATURES] is the short feature summary shown in the in-app About dialog.
 * [UPDATE_HIGHLIGHTS] is the short summary used for in-app update dialogs and
 * generated release notes, so users only see the essential points when an
 * update is available.
 */
object ReleaseInfo {
    val UPDATE_HIGHLIGHTS: List<String> = listOf(
        "Laporan tamper otomatis dikirim ke panel admin saat APK dimodifikasi",
        "Ban perangkat sementara (otomatis terbuka saat habis) dan permanen",
        "Dialog About kini berisi ringkasan fitur singkat",
        "Update APK dikontrol dari admin panel dengan dialog tanpa tombol Tutup",
    )

    val FEATURES: List<String> = listOf(
        "PAK Tool: unpack & repack PAK dengan verifikasi otomatis",
        "Lua Tool: decompile & compile Lua 5.3 (PUBG Mobile / Standard)",
        "Workspace 6 folder di /storage/emulated/0/XENORA/ + File Manager dua panel",
        "Editor teks, activity log, dan manajemen penyimpanan",
        "Proteksi anti-tamper, obfuscation R8, dan update terkontrol dengan verifikasi checksum",
        "Kontrol perangkat via admin panel: UID, ban sementara/permanen, pengumuman, maintenance",
    )
}
