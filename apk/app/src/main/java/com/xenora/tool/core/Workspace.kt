package com.xenora.tool.core

import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.os.StatFs
import android.provider.OpenableColumns
import androidx.core.content.ContextCompat
import androidx.core.content.FileProvider
import com.xenora.tool.BuildConfig
import java.io.File
import java.io.FileOutputStream
import java.nio.ByteBuffer
import java.nio.charset.CodingErrorAction
import java.nio.charset.StandardCharsets
import java.util.Locale

class WorkspaceException(message: String) : Exception(message)

data class FileEntry(
    val file: File,
    val relativePath: String,
    val name: String,
    val size: Long,
    val lastModified: Long,
)

data class FileListing(
    val entries: List<FileEntry>,
    val truncated: Boolean,
)

data class DirEntry(
    val file: File,
    val name: String,
    val isDirectory: Boolean,
    val size: Long,
    val lastModified: Long,
    val childCount: Int = 0,
)

data class DirListing(
    val entries: List<DirEntry>,
    val folderCount: Int,
    val fileCount: Int,
)

data class UnpackedPak(
    val name: String,
    val directory: File,
    val manifest: File,
    val lastModified: Long,
)

data class UnpackedInfo(
    val directory: File,
    val manifest: File,
    val fileCount: Int,
    val entries: Set<String>,
)

data class StorageSpace(
    val freeBytes: Long,
    val totalBytes: Long,
)

data class InputCounts(
    val pakOriginals: Int = 0,
    val unpackedPaks: Int = 0,
    val luaOriginal: Int = 0,
    val luaInPakUnpack: Int = 0,
    val luaSources: Int = 0,
    val editedFiles: Int = 0,
    val results: Int = 0,
)

/**
 * All filesystem access for the workspace. Public methods do blocking I/O and
 * must be called from Dispatchers.IO.
 */
class WorkspaceRepository(private val context: Context) {

    val targetRoot: File = File(Environment.getExternalStorageDirectory(), "XENORA")

    val fallbackRoot: File
        get() = File(context.getExternalFilesDir(null) ?: context.filesDir, "XENORA")

    fun hasStorageAccess(): Boolean {
        return if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            Environment.isExternalStorageManager()
        } else {
            ContextCompat.checkSelfPermission(
                context,
                android.Manifest.permission.WRITE_EXTERNAL_STORAGE,
            ) == PackageManager.PERMISSION_GRANTED
        }
    }

    fun usesFallback(root: File): Boolean =
        runCatching { root.canonicalFile != targetRoot.canonicalFile }.getOrDefault(true)

    /**
     * Resolve the active workspace root and create the six XENORA folders.
     * Uses /storage/emulated/0/XENORA when storage access is granted, otherwise
     * the app-specific external directory so the app never writes outside its
     * sandbox without permission.
     */
    fun ensureWorkspace(): File {
        if (hasStorageAccess() && ensureSixFolders(targetRoot)) {
            return targetRoot
        }
        val fallback = fallbackRoot
        if (!ensureSixFolders(fallback)) {
            throw WorkspaceException("Unable to create the workspace at ${fallback.absolutePath}")
        }
        return fallback
    }

    private fun ensureSixFolders(root: File): Boolean {
        return try {
            if (!root.isDirectory && !root.mkdirs()) return false
            for (name in WorkspacePaths.FOLDERS) {
                val folder = File(root, name)
                if (!folder.isDirectory && !folder.mkdirs()) return false
            }
            true
        } catch (_: Throwable) {
            false
        }
    }

    // ---------------------------------------------------------------------
    // Import
    // ---------------------------------------------------------------------

    private fun displayName(uri: Uri): String {
        var queried: String? = null
        runCatching {
            context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use { cursor ->
                if (cursor.moveToFirst()) {
                    val index = cursor.getColumnIndex(OpenableColumns.DISPLAY_NAME)
                    if (index >= 0) queried = cursor.getString(index)
                }
            }
        }
        return queried ?: uri.lastPathSegment?.substringAfterLast('/') ?: "imported_file"
    }

    /**
     * Copy a document-provider URI into one of the workspace folders, with
     * duplicate-safe naming. The file is written to a temporary sibling first,
     * so a cancelled import never leaves a half-written file behind.
     */
    fun importUri(uri: Uri, folderName: String, allowedExtensions: List<String>): File {
        if (folderName !in WorkspacePaths.FOLDERS) {
            throw WorkspaceException("Unknown workspace folder: $folderName")
        }
        val name = WorkspacePaths.sanitizeFileName(displayName(uri))
        if (allowedExtensions.isNotEmpty() && !WorkspacePaths.hasExtension(name, *allowedExtensions.toTypedArray())) {
            val wanted = allowedExtensions.joinToString(", ") { ".$it" }
            throw WorkspaceException("$name cannot be imported into $folderName. Expected: $wanted")
        }
        val root = ensureWorkspace()
        val destDir = File(root, folderName)
        if (!destDir.isDirectory && !destDir.mkdirs()) {
            throw WorkspaceException("Cannot create ${destDir.absolutePath}")
        }
        val existing = (destDir.list() ?: emptyArray()).map { it.lowercase(Locale.US) }.toSet()
        val uniqueName = WorkspacePaths.uniqueFileName(name) { candidate ->
            candidate.lowercase(Locale.US) in existing
        }
        val destination = File(destDir, uniqueName)
        val temp = File.createTempFile(".xenora-import-", ".tmp", destDir)
        try {
            val input = context.contentResolver.openInputStream(uri)
                ?: throw WorkspaceException("The selected provider did not return readable data for $name")
            input.use { source ->
                FileOutputStream(temp).use { sink ->
                    val buffer = ByteArray(256 * 1024)
                    while (true) {
                        val read = source.read(buffer)
                        if (read < 0) break
                        if (read > 0) sink.write(buffer, 0, read)
                    }
                    sink.flush()
                }
            }
            if (temp.length() == 0L) {
                throw WorkspaceException("$name is empty and was not imported.")
            }
            if (destination.exists()) {
                throw WorkspaceException("${destination.name} already exists; refresh and try again.")
            }
            if (!temp.renameTo(destination)) {
                temp.copyTo(destination, overwrite = false)
                temp.delete()
            }
            return destination
        } catch (error: WorkspaceException) {
            temp.delete()
            throw error
        } catch (error: Exception) {
            temp.delete()
            throw WorkspaceException("Import failed for $name: ${error.message ?: error.javaClass.simpleName}")
        }
    }

    // ---------------------------------------------------------------------
    // Listing / counts
    // ---------------------------------------------------------------------

    fun listTopFiles(root: File, folderName: String): List<FileEntry> {
        val dir = File(root, folderName)
        val files = dir.listFiles()?.filter { it.isFile && !it.name.startsWith(".") } ?: return emptyList()
        return files.sortedBy { it.name.lowercase(Locale.US) }.map { file ->
            FileEntry(file, file.name, file.name, file.length(), file.lastModified())
        }
    }

    fun listRecursive(root: File, folderName: String, limit: Int = 3000): FileListing {
        val dir = File(root, folderName)
        if (!dir.isDirectory) return FileListing(emptyList(), false)
        val all = mutableListOf<File>()
        dir.walkTopDown()
            .onEnter { it == dir || !it.name.startsWith(".") }
            .filter { it.isFile && !it.name.startsWith(".") && !it.name.endsWith(".tmp") }
            .forEach { all.add(it) }
        all.sortBy { it.relativeTo(dir).path.replace(File.separatorChar, '/').lowercase(Locale.US) }
        val truncated = all.size > limit
        val entries = all.take(limit).map { file ->
            val relative = file.relativeTo(dir).path.replace(File.separatorChar, '/')
            FileEntry(file, relative, file.name, file.length(), file.lastModified())
        }
        return FileListing(entries, truncated)
    }

    fun listUnpackedPaks(root: File): List<UnpackedPak> {
        val dir = File(root, WorkspacePaths.PAK_UNPACK)
        val children = dir.listFiles() ?: return emptyList()
        return children
            .filter { it.isDirectory }
            .mapNotNull { child ->
                val manifest = File(child, "manifest.json")
                if (manifest.isFile) UnpackedPak(child.name, child, manifest, manifest.lastModified()) else null
            }
            .sortedBy { it.name.lowercase(Locale.US) }
    }

    /** Read manifest.json of an unpacked PAK to expose its indexed entry keys. */
    fun readUnpackedInfo(unpackedDir: File): UnpackedInfo {
        val manifest = File(unpackedDir, "manifest.json")
        if (!manifest.isFile) throw WorkspaceException("manifest.json is missing from ${unpackedDir.absolutePath}")
        val keys = linkedSetOf<String>()
        try {
            val json = org.json.JSONObject(manifest.readText(Charsets.UTF_8))
            val files = json.optJSONObject("files")
            if (files != null) {
                val iterator = files.keys()
                while (iterator.hasNext()) keys.add(iterator.next())
            }
        } catch (error: Exception) {
            throw WorkspaceException("manifest.json cannot be read: ${error.message}")
        }
        if (keys.isEmpty()) throw WorkspaceException("manifest.json has no file entries.")
        return UnpackedInfo(unpackedDir, manifest, keys.size, keys)
    }

    /** How many EDITTED files would match the unpacked PAK using the same rules as the engine. */
    fun countMatchingEdited(root: File, info: UnpackedInfo): Int {
        val dir = File(root, WorkspacePaths.EDITTED)
        if (!dir.isDirectory) return 0
        val keys = info.entries
        val lower = keys.associateBy { it.lowercase(Locale.US) }
        val baseIndex = keys.groupBy { it.substringAfterLast('/').lowercase(Locale.US) }
        var count = 0
        dir.walkTopDown().filter { it.isFile && !it.name.startsWith(".") }.forEach { file ->
            val rel = WorkspacePaths.normalizeRelative(file.relativeTo(dir).path)
            if (matchesKey(rel, keys, lower, baseIndex)) count++
        }
        return count
    }

    private fun matchesKey(
        relative: String,
        keys: Set<String>,
        lowerKeys: Map<String, String>,
        baseIndex: Map<String, List<String>>,
    ): Boolean {
        if (relative in keys) return true
        val suffixOffsets = relative.indices.filter { relative[it] == '/' }.map { it + 1 }
        if (suffixOffsets.any { relative.substring(it) in keys }) return true
        val lowerRel = relative.lowercase(Locale.US)
        if (suffixOffsets.any { lowerRel.substring(it) in lowerKeys }) return true
        val base = lowerRel.substringAfterLast('/')
        return baseIndex[base]?.size == 1
    }

    fun countInputs(root: File): InputCounts {
        val pakOriginals = File(root, WorkspacePaths.PAK_ORIGINAL).listFiles()
            ?.count { it.isFile && WorkspacePaths.hasExtension(it.name, "pak") } ?: 0
        val unpacked = listUnpackedPaks(root).size
        val luaOriginal = countLuaChunks(File(root, WorkspacePaths.LUA_ORIGINAL))
        val luaInPak = countLuaChunks(File(root, WorkspacePaths.PAK_UNPACK))
        val luaSources = countFiles(File(root, WorkspacePaths.LUA_UNPACK)) { WorkspacePaths.isLuaSource(it.name) }
        val edited = countFiles(File(root, WorkspacePaths.EDITTED)) { true }
        val results = File(root, WorkspacePaths.RESULT_PAK).listFiles()?.count { it.isFile && !it.name.startsWith(".") } ?: 0
        return InputCounts(
            pakOriginals = pakOriginals,
            unpackedPaks = unpacked,
            luaOriginal = luaOriginal,
            luaInPakUnpack = luaInPak,
            luaSources = luaSources,
            editedFiles = edited,
            results = results,
        )
    }

    private fun countLuaChunks(dir: File): Int = countFiles(dir) { WorkspacePaths.isLuaChunk(it.name) }

    private fun countFiles(dir: File, predicate: (File) -> Boolean): Int {
        if (!dir.isDirectory) return 0
        var count = 0
        dir.walkTopDown()
            .onEnter { it == dir || !it.name.startsWith(".") }
            .forEach { if (it.isFile && !it.name.startsWith(".") && !it.name.endsWith(".tmp") && predicate(it)) count++ }
        return count
    }

    fun findOriginalPak(root: File, unpackedName: String): File? {
        val dir = File(root, WorkspacePaths.PAK_ORIGINAL)
        val exact = File(dir, "$unpackedName.pak")
        if (exact.isFile) return exact
        return dir.listFiles()
            ?.filter { it.isFile && WorkspacePaths.hasExtension(it.name, "pak") }
            ?.sortedBy { it.name }
            ?.firstOrNull { WorkspacePaths.splitExtension(it.name).first.equals(unpackedName, ignoreCase = true) }
    }

    fun findLuaSourceForPak(root: File, unpackedName: String): File? {
        // Decompile mirrors PAK_UNPACK/<pak>/..., so look for a matching prefix.
        val dir = File(root, WorkspacePaths.LUA_UNPACK)
        val candidates = dir.walkTopDown()
            .onEnter { it == dir || !it.name.startsWith(".") }
            .filter { it.isFile && WorkspacePaths.isLuaSource(it.name) && !it.name.endsWith(".tmp") }
            .filter { file ->
                val rel = WorkspacePaths.normalizeRelative(file.relativeTo(dir).path)
                rel.contains("/$unpackedName/", ignoreCase = true) || rel.startsWith("$unpackedName/", ignoreCase = true) ||
                    rel.contains("/PAK_UNPACK/$unpackedName/", ignoreCase = true)
            }
            .toList()
        return candidates.firstOrNull()
    }

    fun readUnpackedManifestKeysFor(root: File, pakName: String): Set<String> {
        val dir = File(root, "${WorkspacePaths.PAK_UNPACK}/$pakName")
        if (!File(dir, "manifest.json").isFile) return emptySet()
        return readUnpackedInfo(dir).entries
    }

    // ---------------------------------------------------------------------
    // Workspace browser
    // ---------------------------------------------------------------------

    fun listDirectory(dir: File): DirListing {
        val children = dir.listFiles()?.filter { !it.name.startsWith(".") && !it.name.endsWith(".tmp") } ?: emptyList()
        val entries = children.map { child ->
            val isDir = child.isDirectory
            DirEntry(
                file = child,
                name = child.name,
                isDirectory = isDir,
                size = if (isDir) 0L else child.length(),
                lastModified = child.lastModified(),
                childCount = if (isDir) (child.listFiles()?.count { !it.name.startsWith(".") } ?: 0) else 0,
            )
        }.sortedWith(compareBy<DirEntry> { !it.isDirectory }.thenBy { it.name.lowercase(Locale.US) })
        return DirListing(
            entries = entries,
            folderCount = entries.count { it.isDirectory },
            fileCount = entries.count { !it.isDirectory },
        )
    }

    fun storageSpace(root: File): StorageSpace {
        return runCatching {
            val stat = StatFs(root.absolutePath)
            StorageSpace(stat.availableBytes, stat.totalBytes)
        }.getOrDefault(StorageSpace(0L, 0L))
    }

    // ---------------------------------------------------------------------
    // File operations
    // ---------------------------------------------------------------------

    fun readTextFile(file: File, maxBytes: Long = 2_500_000L): String? {
        if (!file.isFile || file.length() > maxBytes) return null
        return runCatching {
            val bytes = file.readBytes()
            if (bytes.any { it == 0.toByte() }) return null
            val decoder = StandardCharsets.UTF_8.newDecoder()
                .onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT)
            decoder.decode(ByteBuffer.wrap(bytes)).toString()
        }.getOrNull()
    }

    fun writeTextFile(root: File, file: File, text: String) {
        assertEditable(root, file)
        val parent = file.parentFile ?: throw WorkspaceException("File has no parent folder.")
        if (!parent.isDirectory && !parent.mkdirs()) throw WorkspaceException("Cannot create ${parent.absolutePath}")
        val temp = File(parent, ".${file.name}.xenora-tmp")
        runCatching {
            temp.writeBytes(text.toByteArray(Charsets.UTF_8))
            if (file.exists() && !file.delete()) throw WorkspaceException("Cannot replace ${file.name}")
            if (!temp.renameTo(file)) throw WorkspaceException("Cannot save ${file.name}")
        }.onFailure { temp.delete() }.getOrThrow()
    }

    fun deleteEntry(root: File, target: File) {
        val rootCanonical = runCatching { root.canonicalFile }.getOrElse { root.absoluteFile }
        val targetCanonical = runCatching { target.canonicalFile }.getOrElse { target.absoluteFile }
        if (targetCanonical == rootCanonical) {
            throw WorkspaceException("The workspace root cannot be deleted.")
        }
        val rootPrefix = rootCanonical.path + File.separator
        if (!targetCanonical.path.startsWith(rootPrefix)) {
            throw WorkspaceException("Refusing to delete a path outside the Xenora workspace.")
        }
        if (targetCanonical.parentFile == rootCanonical) {
            throw WorkspaceException("Built-in workspace folders cannot be deleted.")
        }
        if (!target.exists()) return
        val deleted = if (target.isDirectory) target.deleteRecursively() else target.delete()
        if (!deleted) throw WorkspaceException("Could not delete ${target.name}")
    }

    private fun assertEditable(root: File, file: File) {
        val rootCanonical = runCatching { root.canonicalFile }.getOrElse { root.absoluteFile }
        val canonical = runCatching { file.canonicalFile }.getOrElse { file.absoluteFile }
        if (!canonical.path.startsWith(rootCanonical.path + File.separator)) {
            throw WorkspaceException("Refusing to write outside the Xenora workspace.")
        }
        if (canonical.parentFile == rootCanonical) {
            throw WorkspaceException("Built-in workspace folders cannot be overwritten.")
        }
    }

    // ---------------------------------------------------------------------
    // Sharing / opening
    // ---------------------------------------------------------------------

    fun contentUriFor(file: File): Uri =
        FileProvider.getUriForFile(context, "${BuildConfig.APPLICATION_ID}.fileprovider", file)

    fun shareIntentFor(file: File): Intent {
        val uri = contentUriFor(file)
        val mime = mimeTypeFor(file.name)
        val send = Intent(Intent.ACTION_SEND).apply {
            type = mime
            putExtra(Intent.EXTRA_STREAM, uri)
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        return Intent.createChooser(send, "Share ${file.name}")
    }

    fun viewIntentFor(file: File): Intent {
        val uri = contentUriFor(file)
        return Intent(Intent.ACTION_VIEW).apply {
            setDataAndType(uri, mimeTypeFor(file.name))
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
    }

    private fun mimeTypeFor(name: String): String = when (WorkspacePaths.splitExtension(name).second.lowercase(Locale.US)) {
        ".txt", ".md", ".json", ".ini", ".xml", ".log" -> "text/plain"
        else -> "application/octet-stream"
    }
}
