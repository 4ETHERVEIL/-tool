package com.xenora.tool.core

import android.content.Context

data class ProcessingPrefs(
    val verifyRepack: Boolean = true,
    val fastRepack: Boolean = false,
    val includePakUnpack: Boolean = true,
    val luaMode: String = "pubg",
    val soundEnabled: Boolean = true,
    val welcomeSeen: Boolean = false,
)

/** Persistent processing preferences backed by SharedPreferences. */
class Prefs(context: Context) {
    private val sp = context.getSharedPreferences("xenora_prefs", Context.MODE_PRIVATE)

    fun load(): ProcessingPrefs = ProcessingPrefs(
        verifyRepack = sp.getBoolean(KEY_VERIFY, true),
        fastRepack = sp.getBoolean(KEY_FAST, false),
        includePakUnpack = sp.getBoolean(KEY_SCAN_PAK, true),
        luaMode = if (sp.getString(KEY_LUA_MODE, "pubg") == "standard") "standard" else "pubg",
        soundEnabled = sp.getBoolean(KEY_SOUND, true),
        welcomeSeen = sp.getBoolean(KEY_WELCOME_SEEN, false),
    )

    fun update(prefs: ProcessingPrefs) {
        sp.edit()
            .putBoolean(KEY_VERIFY, prefs.verifyRepack)
            .putBoolean(KEY_FAST, prefs.fastRepack)
            .putBoolean(KEY_SCAN_PAK, prefs.includePakUnpack)
            .putString(KEY_LUA_MODE, prefs.luaMode)
            .putBoolean(KEY_SOUND, prefs.soundEnabled)
            .putBoolean(KEY_WELCOME_SEEN, prefs.welcomeSeen)
            .apply()
    }

    private companion object {
        const val KEY_VERIFY = "verify_repack"
        const val KEY_FAST = "fast_repack"
        const val KEY_SCAN_PAK = "include_pak_unpack"
        const val KEY_LUA_MODE = "lua_mode"
        const val KEY_SOUND = "sound_enabled"
        const val KEY_WELCOME_SEEN = "welcome_seen"
    }
}
