package com.xenora.tool.core

import android.content.Context
import android.os.Build
import com.xenora.tool.BuildConfig
import org.json.JSONObject
import java.io.File
import java.time.Instant

data class PendingTamperAlert(
    val uid: String,
    val payload: JSONObject,
    val screenshot: ByteArray,
)

/**
 * Queues the one-time tamper screenshot per UID and sends it to the tamper
 * alert Edge Function. A pending screenshot is reused on retry instead of
 * taking a new screenshot when the app is opened again.
 */
object TamperAlertReporter {
    private const val PREFS_NAME = "xenora_tamper_alert"
    private const val KEY_ALERTED_UID = "alerted_uid"
    private const val KEY_PENDING_PAYLOAD = "pending_payload"
    private const val PENDING_DIR = "tamper-alert"
    private const val PENDING_FILE = "pending.jpg"

    fun hasAlerted(context: Context, uid: String): Boolean =
        prefs(context).getString(KEY_ALERTED_UID, null) == uid

    fun hasPendingFor(context: Context, uid: String): Boolean {
        val raw = prefs(context).getString(KEY_PENDING_PAYLOAD, null) ?: return false
        val payload = runCatching { JSONObject(raw) }.getOrNull() ?: return false
        if (payload.optString("uid") != uid) return false
        val file = pendingFile(context)
        return file.isFile && file.length() > 0L
    }

    /** Retries an unsent screenshot if one is pending. Call from an IO thread. */
    fun retryPending(context: Context) {
        val pending = pendingAlert(context) ?: return
        if (hasAlerted(context, pending.uid)) {
            clearPending(context)
            return
        }
        runCatching {
            val result = DeviceControl.uploadTamperAlert(pending.payload, pending.screenshot)
            if (result.optBoolean("ok", false)) {
                markSent(context, pending.uid)
            }
        }
    }

    /**
     * Saves the screenshot and payload once per UID, then tries to send it.
     * Call from an IO thread.
     */
    fun queue(context: Context, uid: String, diagnosis: TamperDiagnosis, screenshot: ByteArray) {
        if (hasAlerted(context, uid) || hasPendingFor(context, uid)) return
        runCatching {
            val payload = JSONObject().apply {
                put("uid", uid)
                put("device_model", Build.MODEL.trim())
                put("android_version", Build.VERSION.RELEASE.trim())
                put("app_version", BuildConfig.VERSION_NAME)
                put("reason", diagnosis.reason)
                put("reported_package", diagnosis.packageName)
                put("reported_signer", diagnosis.signerSha256.orEmpty())
                put("captured_at", Instant.now().toString())
            }
            val file = pendingFile(context)
            file.parentFile?.mkdirs()
            val temp = File(file.parentFile, "${file.name}.tmp")
            temp.writeBytes(screenshot)
            if (file.exists()) file.delete()
            if (!temp.renameTo(file)) {
                temp.copyTo(file, overwrite = true)
                temp.delete()
            }
            prefs(context).edit()
                .putString(KEY_PENDING_PAYLOAD, payload.toString())
                .apply()
        }
        retryPending(context)
    }

    private fun pendingAlert(context: Context): PendingTamperAlert? {
        val store = prefs(context)
        val raw = store.getString(KEY_PENDING_PAYLOAD, null)
        if (raw.isNullOrBlank()) return null
        val file = pendingFile(context)
        if (!file.isFile || file.length() <= 0L) {
            clearPending(context)
            return null
        }
        val payload = runCatching { JSONObject(raw) }.getOrNull()
        val uid = payload?.optString("uid").orEmpty()
        val bytes = runCatching { file.readBytes() }.getOrNull()
        if (payload == null || uid.isBlank() || bytes == null || bytes.isEmpty()) {
            clearPending(context)
            return null
        }
        return PendingTamperAlert(uid, payload, bytes)
    }

    private fun markSent(context: Context, uid: String) {
        prefs(context).edit()
            .putString(KEY_ALERTED_UID, uid)
            .remove(KEY_PENDING_PAYLOAD)
            .apply()
        pendingFile(context).delete()
    }

    private fun clearPending(context: Context) {
        prefs(context).edit().remove(KEY_PENDING_PAYLOAD).apply()
        pendingFile(context).delete()
    }

    private fun pendingFile(context: Context): File =
        File(File(context.applicationContext.filesDir, PENDING_DIR), PENDING_FILE)

    private fun prefs(context: Context) =
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)
}
