package com.xenora.tool.core

import android.os.Build
import android.util.Base64
import com.xenora.tool.BuildConfig
import org.json.JSONObject
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL

data class DeviceAnnouncement(
    val id: String,
    val title: String,
    val body: String,
    val createdAt: String?,
)

data class DeviceMaintenance(
    val active: Boolean,
    val message: String,
)

data class DeviceUpdate(
    val active: Boolean,
    val version: String,
    val tagName: String,
    val notes: String,
    val downloadUrl: String,
    val sizeBytes: Long,
    val sha256: String?,
)

data class DeviceHeartbeat(
    val blocked: Boolean,
    val blockedAt: String?,
    val blockedUntil: String?,
    val blockedReason: String,
    val announcement: DeviceAnnouncement?,
    val maintenance: DeviceMaintenance,
    val update: DeviceUpdate,
)

/** Non-2xx response from Supabase; [statusCode] lets queues drop rejected payloads. */
class DeviceHttpException(
    val statusCode: Int,
    message: String,
) : IOException(message)

/**
 * Talks to the Xenora Supabase backend. Uses the public anon key with the
 * `device_heartbeat` RPC; admin tables stay protected by RLS.
 */
object DeviceControl {
    private const val SUPABASE_URL = "https://fiitspyqsmsxdxoexacv.supabase.co"
    private const val SUPABASE_ANON_KEY =
        "eyJhbGciOiJIUzI1NiIsInR5cCI6IkpXVCJ9." +
            "eyJpc3MiOiJzdXBhYmFzZSIsInJlZiI6ImZpaXRzcHlxc21zeGR4b2V4YWN2Iiwicm9sZSI6ImFub24iLCJpYXQiOjE3OTgwNTE4MjEsImV4cCI6MjExMzYyNzgyMX0." +
            "-8W0RRdeh3--feVMZO6yFXlhnd-jT7K36C3UaM0Hczw"
    private const val HEARTBEAT_RPC = "$SUPABASE_URL/rest/v1/rpc/device_heartbeat"
    private const val TAMPER_REPORT_RPC = "$SUPABASE_URL/rest/v1/rpc/device_tamper_report"
    private const val TAMPER_ALERT_FUNCTION = "$SUPABASE_URL/functions/v1/xenora-tamper-alert"
    private const val CONNECT_TIMEOUT_MS = 8_000
    private const val READ_TIMEOUT_MS = 8_000
    private const val TAMPER_ALERT_READ_TIMEOUT_MS = 25_000
    private const val USER_AGENT = "XenoraTool"

    @Throws(IOException::class)
    fun heartbeat(uid: String): DeviceHeartbeat {
        val payload = JSONObject().apply {
            put("p_device_key", uid)
            put("p_device_model", Build.MODEL.trim())
            put("p_android_version", Build.VERSION.RELEASE.trim())
            put("p_app_version", BuildConfig.VERSION_NAME)
        }
        val json = postJson(HEARTBEAT_RPC, payload)
        val status = json.optString("status", "active")
        val blocked = status.equals("blocked", ignoreCase = true)
        val blockedAt = nullableText(json, "blocked_at")
        val blockedUntil = nullableText(json, "blocked_until")
        val blockedReason = if (json.isNull("blocked_reason")) {
            ""
        } else {
            json.optString("blocked_reason").trim()
        }
        val announcement = json.optJSONObject("announcement")?.let { obj ->
            val id = obj.optString("id").trim()
            val title = obj.optString("title").trim()
            val body = obj.optString("body").trim()
            if (id.isBlank() || (title.isBlank() && body.isBlank())) {
                null
            } else {
                val createdAt = if (obj.isNull("created_at")) {
                    null
                } else {
                    obj.optString("created_at").takeIf { it.isNotBlank() }
                }
                DeviceAnnouncement(
                    id = id,
                    title = title.ifBlank { "Pengumuman" },
                    body = body,
                    createdAt = createdAt,
                )
            }
        }
        val maintenanceObj = json.optJSONObject("maintenance")
        val maintenance = DeviceMaintenance(
            active = maintenanceObj?.optBoolean("active", false) ?: false,
            message = maintenanceObj?.optString("message").orEmpty().trim(),
        )
        val updateObj = json.optJSONObject("update")
        val updateSha = if (updateObj == null || updateObj.isNull("sha256")) {
            null
        } else {
            updateObj.optString("sha256").trim().lowercase().takeIf { value ->
                value.length == 64 && value.all { it in '0'..'9' || it in 'a'..'f' }
            }
        }
        val update = DeviceUpdate(
            active = updateObj?.optBoolean("active", false) ?: false,
            version = updateObj?.optString("version").orEmpty().trim(),
            tagName = updateObj?.optString("tag").orEmpty().trim(),
            notes = updateObj?.optString("notes").orEmpty().trim(),
            downloadUrl = updateObj?.optString("apk_url").orEmpty().trim(),
            sizeBytes = (updateObj?.optLong("size_bytes", 0L) ?: 0L).coerceAtLeast(0L),
            sha256 = updateSha,
        )
        return DeviceHeartbeat(
            blocked = blocked,
            blockedAt = blockedAt,
            blockedUntil = blockedUntil,
            blockedReason = blockedReason,
            announcement = announcement,
            maintenance = maintenance,
            update = update,
        )
    }

    /** Builds the `device_tamper_report` RPC payload captured at report time. */
    fun tamperReportPayload(uid: String, diagnosis: TamperDiagnosis): JSONObject =
        JSONObject().apply {
            put("p_device_key", uid)
            put("p_device_model", Build.MODEL.trim())
            put("p_android_version", Build.VERSION.RELEASE.trim())
            put("p_app_version", BuildConfig.VERSION_NAME)
            put("p_reason", diagnosis.reason)
            put("p_reported_package", diagnosis.packageName)
            put("p_reported_signer", diagnosis.signerSha256.orEmpty())
        }

    /** Sends a queued tampered/unofficial APK report to the admin panel. */
    @Throws(IOException::class)
    fun reportTamper(payload: JSONObject): JSONObject =
        postJson(TAMPER_REPORT_RPC, payload)

    /**
     * Uploads the one-time tamper screen screenshot to the Supabase Edge
     * Function, which forwards it to the Telegram bot.
     */
    @Throws(IOException::class)
    fun uploadTamperAlert(payload: JSONObject, screenshotJpeg: ByteArray): JSONObject {
        val body = JSONObject(payload.toString())
        body.put("image_base64", Base64.encodeToString(screenshotJpeg, Base64.NO_WRAP))
        return postJson(
            TAMPER_ALERT_FUNCTION,
            body,
            readTimeoutMs = TAMPER_ALERT_READ_TIMEOUT_MS,
        )
    }

    @Throws(IOException::class)
    private fun postJson(
        url: String,
        payload: JSONObject,
        readTimeoutMs: Int = READ_TIMEOUT_MS,
    ): JSONObject {
        val connection = (URL(url).openConnection() as HttpURLConnection).apply {
            requestMethod = "POST"
            connectTimeout = CONNECT_TIMEOUT_MS
            readTimeout = readTimeoutMs
            doOutput = true
            useCaches = false
            setRequestProperty("apikey", SUPABASE_ANON_KEY)
            setRequestProperty("Authorization", "Bearer $SUPABASE_ANON_KEY")
            setRequestProperty("Content-Type", "application/json")
            setRequestProperty("Accept", "application/json")
            setRequestProperty("User-Agent", "$USER_AGENT/${BuildConfig.VERSION_NAME}")
        }
        try {
            connection.outputStream.use { output ->
                output.write(payload.toString().toByteArray(Charsets.UTF_8))
            }
            val code = connection.responseCode
            if (code !in 200..299) {
                val errorText = connection.errorStream
                    ?.bufferedReader(Charsets.UTF_8)
                    ?.use { it.readText() }
                    .orEmpty()
                val suffix = if (errorText.isBlank()) "" else ": ${errorText.take(160)}"
                throw DeviceHttpException(code, "Server kontrol HTTP $code$suffix")
            }
            val raw = connection.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
            return JSONObject(raw)
        } finally {
            connection.disconnect()
        }
    }

    private fun nullableText(json: JSONObject, key: String): String? {
        if (json.isNull(key)) return null
        return json.optString(key)
            .takeIf { it.isNotBlank() && !it.equals("null", ignoreCase = true) }
    }
}
