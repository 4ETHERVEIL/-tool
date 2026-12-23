package com.xenora.tool.core

import android.content.ClipData
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.core.content.FileProvider
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import java.net.HttpURLConnection
import java.net.URL
import java.security.MessageDigest

/** A newer release published on GitHub whose APK asset can be downloaded in-app. */
data class UpdateInfo(
    val version: String,
    val tagName: String,
    val notes: String,
    val downloadUrl: String,
    val sizeBytes: Long,
    val sha256: String?,
)

enum class UpdatePhase {
    IDLE,
    CHECKING,
    AVAILABLE,
    DOWNLOADING,
    READY,
    FAILED,
}

sealed interface InstallResult {
    data object Started : InstallResult
    data class NeedPermission(val message: String) : InstallResult
    data class Failed(val message: String) : InstallResult
}

/**
 * Checks the latest GitHub release and downloads its signed APK inside the app.
 * Nothing here opens a browser; installation is handed to the Android package
 * installer through the app's FileProvider.
 */
object UpdateManager {
    private const val LATEST_RELEASE_URL =
        "https://api.github.com/repos/4ETHERVEIL/-tool/releases/latest"
    private const val USER_AGENT = "XenoraTool"

    /** True when [remote] (e.g. "v1.2.0") is a newer semantic version than [current]. */
    fun isNewerVersion(remote: String, current: String): Boolean {
        if (remote.none { it.isDigit() } || current.none { it.isDigit() }) return false
        val remoteParts = versionParts(remote)
        val currentParts = versionParts(current)
        val count = maxOf(remoteParts.size, currentParts.size)
        for (index in 0 until count) {
            val remoteValue = remoteParts.getOrElse(index) { 0 }
            val currentValue = currentParts.getOrElse(index) { 0 }
            if (remoteValue != currentValue) return remoteValue > currentValue
        }
        return false
    }

    private fun versionParts(raw: String): List<Int> {
        val cleaned = raw.trim().trimStart('v', 'V').substringBefore('-').substringBefore('+')
        return cleaned.split('.').map { part ->
            part.takeWhile { it.isDigit() }.toIntOrNull() ?: 0
        }
    }

    /**
     * Returns the latest release when it is newer than [currentVersion] and has
     * an APK asset; otherwise null. Throws IOException on network/HTTP errors.
     */
    @Throws(IOException::class)
    fun fetchLatest(currentVersion: String): UpdateInfo? {
        val connection = (URL(LATEST_RELEASE_URL).openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = 15_000
            readTimeout = 30_000
            instanceFollowRedirects = true
            setRequestProperty("Accept", "application/vnd.github+json")
            setRequestProperty("User-Agent", USER_AGENT)
        }
        try {
            val code = connection.responseCode
            if (code == 404) return null
            if (code !in 200..299) throw IOException("Server update HTTP $code")
            val payload = connection.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
            val json = JSONObject(payload)
            val tagName = json.optString("tag_name").trim()
            if (tagName.isEmpty() || !isNewerVersion(tagName, currentVersion)) return null

            val assets = json.optJSONArray("assets") ?: JSONArray()
            var downloadUrl: String? = null
            var sizeBytes = 0L
            var sha256: String? = null
            var preferred = false
            for (index in 0 until assets.length()) {
                val asset = assets.optJSONObject(index) ?: continue
                val name = asset.optString("name")
                if (!name.endsWith(".apk", ignoreCase = true)) continue
                val url = asset.optString("browser_download_url")
                if (url.isBlank()) continue
                val isPreferred = name.startsWith("xenora-tool-", ignoreCase = true)
                if (downloadUrl == null || (isPreferred && !preferred)) {
                    downloadUrl = url
                    sizeBytes = asset.optLong("size")
                    val digest = asset.optString("digest").trim()
                    sha256 = if (digest.startsWith("sha256:", ignoreCase = true)) {
                        digest.substringAfter(':').takeIf { it.length == 64 }
                    } else {
                        null
                    }
                    preferred = isPreferred
                }
            }
            if (downloadUrl == null) return null

            val version = tagName.trimStart('v', 'V').ifEmpty { tagName }
            return UpdateInfo(
                version = version,
                tagName = tagName,
                notes = json.optString("body").trim(),
                downloadUrl = downloadUrl,
                sizeBytes = sizeBytes,
                sha256 = sha256,
            )
        } finally {
            connection.disconnect()
        }
    }

    /**
     * Downloads [update] to [destination], reporting bytes on an IO thread.
     * The file is only moved into place after size and APK header checks pass.
     */
    @Throws(IOException::class)
    fun download(update: UpdateInfo, destination: File, onProgress: (Long, Long) -> Unit): File {
        destination.parentFile?.mkdirs()
        val part = File(destination.parentFile, destination.name + ".part")
        if (part.exists()) part.delete()
        val connection = (URL(update.downloadUrl).openConnection() as HttpURLConnection).apply {
            requestMethod = "GET"
            connectTimeout = 15_000
            readTimeout = 60_000
            instanceFollowRedirects = true
            setRequestProperty("Accept", "application/octet-stream")
            setRequestProperty("User-Agent", USER_AGENT)
        }
        try {
            val code = connection.responseCode
            if (code !in 200..299) throw IOException("Download HTTP $code")
            val expected = connection.contentLengthLong.takeIf { it > 0 } ?: update.sizeBytes
            val digest = MessageDigest.getInstance("SHA-256")
            var downloaded = 0L
            var lastReported = -1L
            connection.inputStream.use { input ->
                FileOutputStream(part).use { output ->
                    val buffer = ByteArray(64 * 1024)
                    while (true) {
                        val read = input.read(buffer)
                        if (read < 0) break
                        output.write(buffer, 0, read)
                        digest.update(buffer, 0, read)
                        downloaded += read
                        if (lastReported < 0 || downloaded - lastReported >= 128 * 1024) {
                            lastReported = downloaded
                            onProgress(downloaded, if (expected > 0) expected else 0L)
                        }
                    }
                    output.flush()
                }
            }
            onProgress(downloaded, if (expected > 0) expected else downloaded)
            if (downloaded <= 0L) throw IOException("File update kosong")
            if (expected > 0 && downloaded != expected) {
                throw IOException("Unduhan tidak lengkap ($downloaded / $expected byte)")
            }
            val header = ByteArray(2)
            part.inputStream().use { it.read(header) }
            if (header[0] != 'P'.code.toByte() || header[1] != 'K'.code.toByte()) {
                throw IOException("File unduhan bukan APK")
            }
            val expectedSha = update.sha256
            if (!expectedSha.isNullOrBlank()) {
                val actualSha = digest.digest().joinToString("") { byte ->
                    (byte.toInt() and 0xFF).toString(16).padStart(2, '0')
                }
                if (!actualSha.equals(expectedSha, ignoreCase = true)) {
                    throw IOException("Checksum APK tidak cocok")
                }
            }
            if (destination.exists()) destination.delete()
            if (!part.renameTo(destination)) {
                part.copyTo(destination, overwrite = true)
                part.delete()
            }
            return destination
        } catch (error: Exception) {
            part.delete()
            if (error is IOException) throw error
            throw IOException(error.message ?: "Download gagal", error)
        } finally {
            connection.disconnect()
        }
    }

    /** Opens the system installer, requesting unknown-sources permission if needed. */
    fun install(context: Context, apk: File): InstallResult {
        if (!apk.isFile || apk.length() <= 0L) {
            return InstallResult.Failed("File update tidak ditemukan. Unduh ulang.")
        }
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.O &&
            !context.packageManager.canRequestPackageInstalls()
        ) {
            val opened = runCatching {
                context.startActivity(
                    Intent(
                        Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES,
                        Uri.parse("package:${context.packageName}"),
                    ).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
                )
            }.isSuccess
            return if (opened) {
                InstallResult.NeedPermission("Izinkan pemasangan dari Xenora Tool, lalu kembali ke aplikasi.")
            } else {
                InstallResult.Failed("Tidak dapat membuka izin pemasangan aplikasi.")
            }
        }
        return runCatching {
            val uri = FileProvider.getUriForFile(
                context,
                "${context.packageName}.fileprovider",
                apk,
            )
            val intent = Intent(Intent.ACTION_VIEW).apply {
                setDataAndType(uri, "application/vnd.android.package-archive")
                addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION or Intent.FLAG_ACTIVITY_NEW_TASK)
                clipData = ClipData.newRawUri("xenora-update", uri)
            }
            context.startActivity(intent)
            InstallResult.Started
        }.getOrElse { error ->
            InstallResult.Failed("Tidak dapat membuka pemasang paket: ${error.message ?: "unknown error"}")
        }
    }
}
