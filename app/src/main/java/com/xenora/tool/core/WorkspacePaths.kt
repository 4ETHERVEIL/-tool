package com.xenora.tool.core

import java.util.Locale

/**
 * Pure workspace constants and naming helpers. Kept free of Android imports so
 * they can be covered by plain JVM unit tests.
 */
object WorkspacePaths {
    /** The six folders created directly under /storage/emulated/0/XENORA/. */
    val FOLDERS: List<String> = listOf(
        "PAK_ORIGINAL",
        "PAK_UNPACK",
        "LUA_ORIGINAL",
        "LUA_UNPACK",
        "EDITTED",
        "RESULT_PAK",
    )

    const val PAK_ORIGINAL = "PAK_ORIGINAL"
    const val PAK_UNPACK = "PAK_UNPACK"
    const val LUA_ORIGINAL = "LUA_ORIGINAL"
    const val LUA_UNPACK = "LUA_UNPACK"
    const val EDITTED = "EDITTED"
    const val RESULT_PAK = "RESULT_PAK"

    /** Labels shown in the workspace browser. */
    val FOLDER_NOTES: Map<String, String> = mapOf(
        PAK_ORIGINAL to "Original .pak archives",
        PAK_UNPACK to "Extracted PAK trees + manifest",
        LUA_ORIGINAL to "Compiled .lua / .luac inputs",
        LUA_UNPACK to "Decompiled and editable Lua source",
        EDITTED to "Compiled bytecode + edited game files",
        RESULT_PAK to "Finished repacked PAK files",
    )

    private val reservedWindowsNames = setOf(
        "CON", "PRN", "AUX", "NUL",
        "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    )

    /**
     * Clean a display name supplied by a document provider. Removes path
     * separators, control characters and reserved names, and guarantees a
     * non-empty result.
     */
    fun sanitizeFileName(raw: String?, fallback: String = "imported_file"): String {
        val replaced = (raw ?: "")
            .replace('\\', '_')
            .replace('/', '_')
            .replace(Regex("[\\u0000-\\u001F\\u007F]"), "")
            .trim()
            .trim('.')
        var name = replaced.ifEmpty { fallback }
        val dot = name.lastIndexOf('.')
        val stem = if (dot > 0) name.substring(0, dot) else name
        val ext = if (dot > 0) name.substring(dot) else ""
        if (stem.uppercase(Locale.US) in reservedWindowsNames) {
            name = "_$stem$ext"
        }
        if (name.length > 180) {
            val keepExt = ext.take(24)
            name = name.take(180 - keepExt.length) + keepExt
        }
        return name.ifEmpty { fallback }
    }

    /** Split "name.ext" into ("name", ".ext"); handles dotfiles. */
    fun splitExtension(name: String): Pair<String, String> {
        val dot = name.lastIndexOf('.')
        return if (dot <= 0) name to "" else name.substring(0, dot) to name.substring(dot)
    }

    /**
     * Return a duplicate-safe file name in the style "file (1).pak".
     * [exists] must compare case-insensitively because Android's emulated
     * storage is normally case-insensitive.
     */
    fun uniqueFileName(desired: String, exists: (String) -> Boolean): String {
        val clean = sanitizeFileName(desired)
        if (!exists(clean)) return clean
        val (stem, ext) = splitExtension(clean)
        var index = 1
        while (true) {
            val candidate = "$stem ($index)$ext"
            if (!exists(candidate)) return candidate
            index++
            if (index > 100_000) error("Unable to allocate a unique file name")
        }
    }

    /** Normalise a relative path for display and matching. */
    fun normalizeRelative(path: String): String =
        path.replace('\\', '/').trimStart('/').replace(Regex("/+"), "/")

    /** Case-insensitive extension test. */
    fun hasExtension(name: String, vararg allowed: String): Boolean {
        val ext = splitExtension(name).second.removePrefix(".").lowercase(Locale.US)
        return allowed.any { it.equals(ext, ignoreCase = true) }
    }

    fun isLuaChunk(name: String): Boolean = hasExtension(name, "lua", "luac")

    fun isLuaSource(name: String): Boolean = hasExtension(name, "lua")
}
