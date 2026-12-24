package com.xenora.tool.core

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject

/**
 * Persistent local queue for `device_tamper_report` calls originating from
 * both the Kotlin integrity check and the native engine verification.
 *
 * Reports are retried automatically whenever the app opens/resumes or the
 * periodic device heartbeat runs. A 2xx response (including the server's
 * `throttled: true` reply) marks the report as delivered; failures stay queued
 * so an offline or failed report is never lost.
 */
object TamperReportQueue {
    private const val PREFS_NAME = "xenora_tamper_reports"
    private const val KEY_PENDING = "pending_reports"
    private const val MAX_PENDING = 20
    private val lock = Any()

    fun enqueue(context: Context, uid: String, diagnosis: TamperDiagnosis) {
        val appContext = context.applicationContext
        val payload = runCatching {
            DeviceControl.tamperReportPayload(uid, diagnosis)
        }.getOrNull() ?: return
        synchronized(lock) {
            val pending = loadLocked(appContext)
            val key = reportKey(payload)
            if (pending.none { reportKey(it) == key }) {
                pending.add(payload)
                while (pending.size > MAX_PENDING) {
                    pending.removeAt(0)
                }
                saveLocked(appContext, pending)
            }
        }
        flush(appContext)
    }

    /**
     * Tries to flush pending reports in order. Safe to call from a background
     * thread; returns the number of reports still waiting.
     */
    fun flush(context: Context): Int {
        val appContext = context.applicationContext
        synchronized(lock) {
            val pending = loadLocked(appContext)
            if (pending.isEmpty()) return 0
            val remaining = ArrayList<JSONObject>()
            var stopRetrying = false
            for (payload in pending) {
                if (stopRetrying) {
                    remaining.add(payload)
                    continue
                }
                try {
                    DeviceControl.reportTamper(payload)
                } catch (error: DeviceHttpException) {
                    if (error.statusCode in PERMANENT_REJECTION_CODES) {
                        // Invalid payload: drop it instead of blocking newer reports.
                        continue
                    }
                    remaining.add(payload)
                    stopRetrying = true
                } catch (_: Exception) {
                    remaining.add(payload)
                    stopRetrying = true
                }
            }
            saveLocked(appContext, remaining)
            return remaining.size
        }
    }

    private fun loadLocked(context: Context): MutableList<JSONObject> {
        val raw = prefs(context).getString(KEY_PENDING, null) ?: return ArrayList()
        if (raw.isBlank()) return ArrayList()
        val array = runCatching { JSONArray(raw) }.getOrNull() ?: return ArrayList()
        val result = ArrayList<JSONObject>()
        for (index in 0 until array.length()) {
            array.optJSONObject(index)?.let { result.add(it) }
        }
        return result
    }

    private fun saveLocked(context: Context, pending: List<JSONObject>) {
        if (pending.isEmpty()) {
            prefs(context).edit().remove(KEY_PENDING).apply()
            return
        }
        val array = JSONArray()
        pending.forEach { array.put(it) }
        prefs(context).edit().putString(KEY_PENDING, array.toString()).apply()
    }

    private fun reportKey(payload: JSONObject): String = listOf(
        payload.optString("p_device_key"),
        payload.optString("p_reason"),
        payload.optString("p_reported_package"),
        payload.optString("p_reported_signer"),
    ).joinToString("|")

    private fun prefs(context: Context) =
        context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    private val PERMANENT_REJECTION_CODES = setOf(400, 404, 422)
}
