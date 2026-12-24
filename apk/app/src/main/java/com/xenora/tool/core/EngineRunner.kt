package com.xenora.tool.core

import android.content.Context
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.withContext
import org.json.JSONObject
import java.io.File
import java.util.concurrent.TimeUnit

/**
 * Runs the bundled native engine (a renamed executable inside
 * `nativeLibraryDir`) and decodes its newline-delimited JSON event stream.
 */
class EngineRunner(private val context: Context) {

    @Volatile
    private var nativeTamperReported = false

    fun engineFile(): File = File(context.applicationInfo.nativeLibraryDir, ENGINE_NAME)

    fun isInstalled(): Boolean = engineFile().isFile

    /**
     * Execute the engine. Cancelling the calling coroutine destroys the child
     * process. [onEvent] is invoked for every progress/log/result/error event
     * on the IO dispatcher; switch dispatchers inside the callback if UI state
     * is mutated from it.
     */
    suspend fun run(
        vararg args: String,
        onEvent: suspend (EngineEvent) -> Unit = {},
    ): EngineResult = withContext(Dispatchers.IO) {
        val task = args.firstOrNull() ?: "engine"
        if (!AppIntegrity.isTrusted(context)) {
            return@withContext EngineResult(
                task = task,
                ok = false,
                message = AppIntegrity.TAMPER_MESSAGE,
            )
        }
        val binary = engineFile()
        if (!binary.isFile) {
            return@withContext EngineResult(
                task = task,
                ok = false,
                message = "Native engine is missing (${binary.absolutePath}). Build it with scripts/build-engine.sh before assembling the app.",
            )
        }
        if (!binary.canExecute()) {
            runCatching { binary.setExecutable(true, false) }
        }
        if (!binary.canExecute()) {
            return@withContext EngineResult(
                task = task,
                ok = false,
                message = "Native engine is not executable: ${binary.absolutePath}",
            )
        }
        if (!verifyNativeApk(binary)) {
            reportNativeTamperOnce()
            return@withContext EngineResult(
                task = task,
                ok = false,
                message = AppIntegrity.TAMPER_MESSAGE,
            )
        }

        val command = buildList {
            add(binary.absolutePath)
            addAll(args)
        }
        val process = try {
            ProcessBuilder(command).start()
        } catch (error: Exception) {
            return@withContext EngineResult(
                task = task,
                ok = false,
                message = "Native engine could not start: ${error.message ?: error.javaClass.simpleName}",
            )
        }
        runCatching { process.outputStream.close() }

        val stderr = StringBuilder()
        val stderrThread = Thread {
            try {
                process.errorStream.bufferedReader(Charsets.UTF_8).useLines { lines ->
                    lines.forEach { line ->
                        synchronized(stderr) {
                            if (stderr.length < MAX_STDERR_CHARS) {
                                stderr.appendLine(line)
                            }
                        }
                    }
                }
            } catch (_: Throwable) {
                // The stream closes when the process exits or is destroyed.
            }
        }.apply {
            name = "xenora-engine-stderr"
            isDaemon = true
            start()
        }

        var finalResult: EngineResult? = null
        try {
            process.inputStream.bufferedReader(Charsets.UTF_8).useLines { lines ->
                for (rawLine in lines) {
                    ensureActive()
                    val line = rawLine.trim()
                    if (line.isEmpty() || !line.startsWith("{")) continue
                    val payload = runCatching { JSONObject(line) }.getOrNull() ?: continue
                    val type = payload.optString("type", "log")
                    val event = EngineEvent(type, payload)
                    when (type) {
                        "progress", "log" -> onEvent(event)
                        "result" -> {
                            finalResult = EngineResult(
                                task = payload.optString("task", task),
                                ok = payload.optBoolean("ok", false),
                                message = payload.optString("message", ""),
                                data = payload.optJSONObject("data") ?: JSONObject(),
                            )
                            onEvent(event)
                        }
                        "error" -> {
                            finalResult = EngineResult(
                                task = payload.optString("task", task),
                                ok = false,
                                message = payload.optString("message", "Engine error"),
                                data = payload.optJSONObject("data") ?: JSONObject(),
                            )
                            onEvent(event)
                        }
                    }
                }
            }
            val exitCode = process.waitFor()
            stderrThread.join(1500)
            val captured = finalResult
            if (captured != null) {
                if (captured.ok || exitCode == 0 || captured.task == "unpack" || captured.task == "repack" || captured.task == "decompile" || captured.task == "compile") {
                    captured
                } else {
                    captured.copy(message = captured.message.ifEmpty { "Engine exited with code $exitCode" })
                }
            } else {
                val errorText = synchronized(stderr) { stderr.toString().trim() }
                EngineResult(
                    task = task,
                    ok = false,
                    message = when {
                        errorText.isNotEmpty() -> "Engine exited with code $exitCode: ${errorText.lineSequence().filter { it.isNotBlank() }.toList().takeLast(4).joinToString(" | ")}"
                        else -> "Engine exited with code $exitCode without returning a result."
                    },
                )
            }
        } catch (cancelled: CancellationException) {
            runCatching { process.destroy() }
            throw cancelled
        } catch (error: Exception) {
            val errorText = synchronized(stderr) { stderr.toString().trim() }
            EngineResult(
                task = task,
                ok = false,
                message = "Engine communication failed: ${error.message ?: error.javaClass.simpleName}" +
                    if (errorText.isNotEmpty()) " (${errorText.lineSequence().last()})" else "",
            )
        } finally {
            if (process.isAlive) {
                runCatching { process.destroy() }
                runCatching { process.waitFor(1200, TimeUnit.MILLISECONDS) }
            }
            if (process.isAlive) {
                runCatching { process.destroyForcibly() }
            }
            runCatching { stderrThread.join(600) }
        }
    }

    suspend fun readVersion(): EngineResult = run("version")

    private fun reportNativeTamperOnce() {
        if (nativeTamperReported) return
        nativeTamperReported = true
        val appContext = context.applicationContext
        Thread {
            runCatching {
                TamperReportQueue.enqueue(
                    appContext,
                    DeviceIdentity.uid(appContext),
                    TamperDiagnosis(
                        reason = "Verifikasi signature APK native gagal",
                        packageName = appContext.packageName,
                        signerSha256 = null,
                    ),
                )
            }
        }.apply {
            name = "xenora-tamper-report"
            isDaemon = true
            start()
        }
    }

    /**
     * Independent native check: the Rust engine reads the APK Signing Block
     * directly and compares the signing certificate against its embedded
     * release certificate hash.
     */
    private fun verifyNativeApk(binary: File): Boolean {
        val apkPath = context.applicationInfo.sourceDir
        if (apkPath.isNullOrBlank() || !File(apkPath).isFile) return false
        val process = try {
            ProcessBuilder(binary.absolutePath, "verify", "--apk", apkPath).start()
        } catch (_: Exception) {
            return false
        }
        return try {
            runCatching { process.outputStream.close() }
            val output = process.inputStream.bufferedReader(Charsets.UTF_8).use { it.readText() }
            val finished = process.waitFor(10, TimeUnit.SECONDS)
            if (!finished) {
                runCatching { process.destroyForcibly() }
                return false
            }
            if (process.exitValue() != 0) return false
            output.lineSequence()
                .map { it.trim() }
                .filter { it.startsWith("{") }
                .mapNotNull { line -> runCatching { JSONObject(line) }.getOrNull() }
                .any { payload ->
                    payload.optString("type") == "result" &&
                        payload.optString("task") == "verify" &&
                        payload.optBoolean("ok", false)
                }
        } catch (_: Exception) {
            false
        } finally {
            if (process.isAlive) {
                runCatching { process.destroy() }
                runCatching { process.waitFor(800, TimeUnit.MILLISECONDS) }
            }
            if (process.isAlive) {
                runCatching { process.destroyForcibly() }
            }
        }
    }

    companion object {
        const val ENGINE_NAME = "libxenora_engine.so"
        private const val MAX_STDERR_CHARS = 12_000
    }
}
