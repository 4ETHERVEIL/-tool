package com.xenora.tool.core

import android.content.Context
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

data class ActivityEntry(
    val id: Long = System.currentTimeMillis(),
    val timestamp: Long = System.currentTimeMillis(),
    val task: String,
    val title: String,
    val detail: String,
    val success: Boolean,
    val durationMs: Long = 0L,
    val output: String? = null,
)

/** Stores the real activity record in app-private storage (outside XENORA). */
class ActivityLogStore(context: Context) {
    private val file = File(context.filesDir, "activity_log.json")

    @Synchronized
    fun load(): List<ActivityEntry> {
        if (!file.isFile) return emptyList()
        return runCatching {
            val array = JSONArray(file.readText(Charsets.UTF_8))
            buildList {
                for (index in 0 until array.length()) {
                    val item = array.optJSONObject(index) ?: continue
                    add(
                        ActivityEntry(
                            id = item.optLong("id", item.optLong("timestamp", 0L)),
                            timestamp = item.optLong("timestamp", 0L),
                            task = item.optString("task", "task"),
                            title = item.optString("title", ""),
                            detail = item.optString("detail", ""),
                            success = item.optBoolean("success", false),
                            durationMs = item.optLong("durationMs", 0L),
                            output = item.optString("output", "").ifEmpty { null },
                        )
                    )
                }
            }
        }.getOrDefault(emptyList())
    }

    @Synchronized
    fun add(entry: ActivityEntry): List<ActivityEntry> {
        val updated = (listOf(entry) + load()).take(MAX_ENTRIES)
        write(updated)
        return updated
    }

    @Synchronized
    fun clear(): List<ActivityEntry> {
        runCatching { if (file.exists()) file.delete() }
        return emptyList()
    }

    private fun write(entries: List<ActivityEntry>) {
        val array = JSONArray()
        for (entry in entries) {
            array.put(
                JSONObject()
                    .put("id", entry.id)
                    .put("timestamp", entry.timestamp)
                    .put("task", entry.task)
                    .put("title", entry.title)
                    .put("detail", entry.detail)
                    .put("success", entry.success)
                    .put("durationMs", entry.durationMs)
                    .put("output", entry.output ?: "")
            )
        }
        runCatching {
            file.parentFile?.mkdirs()
            val temp = File(file.parentFile, "activity_log.json.tmp")
            temp.writeText(array.toString(), Charsets.UTF_8)
            if (!temp.renameTo(file)) {
                file.writeText(array.toString(), Charsets.UTF_8)
                temp.delete()
            }
        }
    }

    /** Export as human-readable JSON, including the workspace path as metadata. */
    fun exportJson(entries: List<ActivityEntry>, workspaceRoot: String, appVersion: String): String {
        val root = JSONObject()
            .put("app", "Xenora Tool")
            .put("version", appVersion)
            .put("workspace", workspaceRoot)
            .put("exportedAt", SimpleDateFormat("yyyy-MM-dd'T'HH:mm:ssZ", Locale.US).format(Date()))
        val records = JSONArray()
        for (entry in entries) {
            records.put(
                JSONObject()
                    .put("timestamp", entry.timestamp)
                    .put("time", SimpleDateFormat("yyyy-MM-dd HH:mm:ss", Locale.US).format(Date(entry.timestamp)))
                    .put("task", entry.task)
                    .put("title", entry.title)
                    .put("detail", entry.detail)
                    .put("success", entry.success)
                    .put("durationMs", entry.durationMs)
                    .put("output", entry.output ?: JSONObject.NULL)
            )
        }
        root.put("entries", records)
        return root.toString(2)
    }

    private companion object {
        const val MAX_ENTRIES = 200
    }
}
