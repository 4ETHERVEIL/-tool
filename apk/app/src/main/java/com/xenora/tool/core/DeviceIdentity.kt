package com.xenora.tool.core

import android.content.Context
import android.provider.Settings
import java.math.BigInteger
import java.security.MessageDigest
import java.security.SecureRandom

/**
 * Stable per-device UID in the form `xnr-XXXXX` (5 digits).
 *
 * Derived deterministically from [Settings.Secure.ANDROID_ID] so clearing app
 * data, uninstalling, or reinstalling the app yields the same UID as long as
 * the app is signed with the same key and the device/user is unchanged.
 */
object DeviceIdentity {
    private const val PREFS_NAME = "xenora_device_identity"
    private const val KEY_FALLBACK = "fallback_uid"
    private const val UID_SALT = "xenora-uid-v1:"
    private const val UID_MODULUS = 100_000

    fun uid(context: Context): String {
        val androidId = runCatching {
            Settings.Secure.getString(context.contentResolver, Settings.Secure.ANDROID_ID)
        }.getOrNull()?.trim()
        if (!androidId.isNullOrEmpty()) {
            val digest = MessageDigest.getInstance("SHA-256")
                .digest((UID_SALT + androidId).toByteArray(Charsets.UTF_8))
            val number = BigInteger(1, digest)
                .mod(BigInteger.valueOf(UID_MODULUS.toLong()))
                .toInt()
            return format(number)
        }
        // Extremely rare fallback when ANDROID_ID is unavailable.
        val sp = context.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
        val existing = sp.getString(KEY_FALLBACK, null)
        if (!existing.isNullOrBlank()) return existing
        val generated = format(SecureRandom().nextInt(UID_MODULUS))
        sp.edit().putString(KEY_FALLBACK, generated).apply()
        return generated
    }

    private fun format(number: Int): String = "xnr-" + number.toString().padStart(5, '0')
}
