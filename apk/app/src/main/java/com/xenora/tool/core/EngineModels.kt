package com.xenora.tool.core

import org.json.JSONArray
import org.json.JSONObject

data class EngineVersion(
    val engine: String,
    val version: String,
    val lua: String,
)

sealed interface EngineStatus {
    data object Checking : EngineStatus

    data class Ready(val version: EngineVersion) : EngineStatus

    data class Unavailable(val message: String) : EngineStatus
}

data class EngineEvent(
    val type: String,
    val payload: JSONObject,
) {
    val phase: String get() = payload.optString("phase")
    val current: Long get() = payload.optLong("current", 0L)
    val total: Long? get() = if (payload.has("total") && !payload.isNull("total")) payload.optLong("total") else null
    val message: String? get() = payload.stringOrNull("message")
}

data class EngineResult(
    val task: String,
    val ok: Boolean,
    val message: String,
    val data: JSONObject = JSONObject(),
) {
    fun string(key: String): String? = data.stringOrNull(key)
    fun long(key: String, fallback: Long = 0L): Long = data.optLong(key, fallback)
    fun int(key: String, fallback: Int = 0): Int = data.optInt(key, fallback)
    fun bool(key: String, fallback: Boolean = false): Boolean = data.optBoolean(key, fallback)
    fun stringList(key: String): List<String> = data.stringList(key)
    fun objects(key: String): List<JSONObject> = data.objectList(key)
}

fun JSONObject.stringOrNull(key: String): String? {
    if (!has(key) || isNull(key)) return null
    val value = optString(key)
    return value.ifEmpty { null }
}

fun JSONObject.stringList(key: String): List<String> {
    val array = optJSONArray(key) ?: return emptyList()
    return buildList {
        for (index in 0 until array.length()) {
            val value = array.optString(index)
            if (value.isNotEmpty()) add(value)
        }
    }
}

fun JSONObject.objectList(key: String): List<JSONObject> {
    val array: JSONArray = optJSONArray(key) ?: return emptyList()
    return buildList {
        for (index in 0 until array.length()) {
            array.optJSONObject(index)?.let { add(it) }
        }
    }
}

/** A failure row reported by the engine. */
data class FailureRow(val name: String, val reason: String) {
    companion object {
        fun fromObjects(items: List<JSONObject>, nameKeys: List<String> = listOf("path", "file", "input")): List<FailureRow> {
            return items.map { item ->
                val name = nameKeys.firstNotNullOfOrNull { item.stringOrNull(it) } ?: "unknown"
                FailureRow(name, item.optString("reason", "Unknown error"))
            }
        }
    }
}
