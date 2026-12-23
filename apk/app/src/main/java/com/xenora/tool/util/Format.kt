package com.xenora.tool.util

import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.abs

/** Human readable byte count using binary units. */
fun formatBytes(bytes: Long): String {
    if (bytes < 0) return "0 B"
    if (bytes < 1024) return "$bytes B"
    val units = arrayOf("KB", "MB", "GB", "TB")
    var value = bytes.toDouble()
    var unit = -1
    while (value >= 1024.0 && unit < units.lastIndex) {
        value /= 1024.0
        unit++
    }
    return if (value >= 100.0) {
        String.format(Locale.US, "%.0f %s", value, units[unit])
    } else {
        String.format(Locale.US, "%.1f %s", value, units[unit])
    }
}

fun formatDuration(ms: Long): String {
    if (ms <= 0) return "0 ms"
    if (ms < 1000) return "$ms ms"
    val seconds = ms / 1000.0
    if (seconds < 60.0) return String.format(Locale.US, "%.1f s", seconds)
    val minutes = (ms / 60_000).toInt()
    val rest = ((ms % 60_000) / 1000).toInt()
    return "${minutes}m ${rest}s"
}

fun formatTimestamp(epochMs: Long): String {
    val formatter = SimpleDateFormat("dd MMM yyyy · HH:mm", Locale.getDefault())
    return formatter.format(Date(epochMs))
}

fun formatClock(epochMs: Long): String {
    val formatter = SimpleDateFormat("HH:mm:ss", Locale.getDefault())
    return formatter.format(Date(epochMs))
}

fun extensionOf(name: String): String {
    val index = name.lastIndexOf('.')
    return if (index <= 0 || index == name.length - 1) "" else name.substring(index + 1).lowercase(Locale.US)
}

fun humanCount(value: Long): String = String.format(Locale.US, "%,d", abs(value))

fun shortPath(path: String, maxChars: Int = 44): String {
    if (path.length <= maxChars) return path
    val keep = (maxChars - 1).coerceAtLeast(4)
    return "…" + path.takeLast(keep)
}
