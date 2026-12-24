package com.xenora.tool.core

import android.content.Context

/** Local cache for the last known device control state. */
class DeviceStateStore(context: Context) {
    private val sp = context.getSharedPreferences("xenora_device_state", Context.MODE_PRIVATE)

    fun isBlocked(): Boolean = sp.getBoolean(KEY_BLOCKED, false)

    fun blockedUntil(): String? =
        sp.getString(KEY_BLOCKED_UNTIL, null)?.takeIf { it.isNotBlank() }

    fun blockedReason(): String =
        sp.getString(KEY_BLOCKED_REASON, null)?.trim().orEmpty()

    fun setBlocked(
        blocked: Boolean,
        blockedUntil: String? = null,
        blockedReason: String? = null,
    ) {
        val editor = sp.edit().putBoolean(KEY_BLOCKED, blocked)
        if (blocked && !blockedUntil.isNullOrBlank()) {
            editor.putString(KEY_BLOCKED_UNTIL, blockedUntil)
        } else {
            editor.remove(KEY_BLOCKED_UNTIL)
        }
        val reason = blockedReason?.trim().orEmpty()
        if (blocked && reason.isNotEmpty()) {
            editor.putString(KEY_BLOCKED_REASON, reason)
        } else {
            editor.remove(KEY_BLOCKED_REASON)
        }
        editor.apply()
    }

    fun isMaintenance(): Boolean = sp.getBoolean(KEY_MAINTENANCE, false)

    fun maintenanceMessage(): String =
        sp.getString(KEY_MAINTENANCE_MESSAGE, null)
            ?.takeIf { it.isNotBlank() }
            ?: DEFAULT_MAINTENANCE_MESSAGE

    fun setMaintenance(active: Boolean, message: String) {
        val resolved = message.trim().ifBlank { DEFAULT_MAINTENANCE_MESSAGE }
        sp.edit()
            .putBoolean(KEY_MAINTENANCE, active)
            .putString(KEY_MAINTENANCE_MESSAGE, resolved)
            .apply()
    }

    fun seenAnnouncementId(): String? = sp.getString(KEY_SEEN_ANNOUNCEMENT, null)

    fun markAnnouncementSeen(id: String) {
        sp.edit().putString(KEY_SEEN_ANNOUNCEMENT, id).apply()
    }

    companion object {
        const val DEFAULT_MAINTENANCE_MESSAGE =
            "Xenora Tool sedang dalam maintenance. Silakan coba lagi beberapa saat lagi."

        private const val KEY_BLOCKED = "blocked"
        private const val KEY_BLOCKED_UNTIL = "blocked_until"
        private const val KEY_BLOCKED_REASON = "blocked_reason"
        private const val KEY_MAINTENANCE = "maintenance"
        private const val KEY_MAINTENANCE_MESSAGE = "maintenance_message"
        private const val KEY_SEEN_ANNOUNCEMENT = "seen_announcement_id"
    }
}
