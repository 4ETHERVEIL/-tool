package com.xenora.tool.core

import android.content.Context

/** Local cache for the last known device control state. */
class DeviceStateStore(context: Context) {
    private val sp = context.getSharedPreferences("xenora_device_state", Context.MODE_PRIVATE)

    fun isBlocked(): Boolean = sp.getBoolean(KEY_BLOCKED, false)

    fun setBlocked(blocked: Boolean) {
        sp.edit().putBoolean(KEY_BLOCKED, blocked).apply()
    }

    fun seenAnnouncementId(): String? = sp.getString(KEY_SEEN_ANNOUNCEMENT, null)

    fun markAnnouncementSeen(id: String) {
        sp.edit().putString(KEY_SEEN_ANNOUNCEMENT, id).apply()
    }

    private companion object {
        const val KEY_BLOCKED = "blocked"
        const val KEY_SEEN_ANNOUNCEMENT = "seen_announcement_id"
    }
}
