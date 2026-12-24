package com.xenora.tool.ui

import android.app.Application
import android.content.Intent
import android.media.AudioManager
import android.media.ToneGenerator
import android.net.Uri
import android.os.Build
import android.os.Handler
import android.os.Looper
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import com.xenora.tool.BuildConfig
import com.xenora.tool.core.ActivityEntry
import com.xenora.tool.core.ActivityLogStore
import com.xenora.tool.core.DeviceAnnouncement
import com.xenora.tool.core.DeviceControl
import com.xenora.tool.core.DeviceHeartbeat
import com.xenora.tool.core.DeviceIdentity
import com.xenora.tool.core.DeviceStateStore
import com.xenora.tool.core.DeviceUpdate
import com.xenora.tool.core.DirEntry
import com.xenora.tool.core.DirListing
import com.xenora.tool.core.EngineEvent
import com.xenora.tool.core.EngineResult
import com.xenora.tool.core.EngineRunner
import com.xenora.tool.core.EngineStatus
import com.xenora.tool.core.EngineVersion
import com.xenora.tool.core.FailureRow
import com.xenora.tool.core.FileEntry
import com.xenora.tool.core.InputCounts
import com.xenora.tool.core.InstallResult
import com.xenora.tool.core.MainTab
import com.xenora.tool.core.Prefs
import com.xenora.tool.core.ProcessingPrefs
import com.xenora.tool.core.StorageSpace
import com.xenora.tool.core.TaskPhase
import com.xenora.tool.core.TaskRunState
import com.xenora.tool.core.TamperReportQueue
import com.xenora.tool.core.TaskType
import com.xenora.tool.core.ToolGroup
import com.xenora.tool.core.UnpackedInfo
import com.xenora.tool.core.UnpackedPak
import com.xenora.tool.core.UpdateInfo
import com.xenora.tool.core.UpdateManager
import com.xenora.tool.core.UpdatePhase
import com.xenora.tool.core.WorkspacePaths
import com.xenora.tool.core.WorkspaceRepository
import com.xenora.tool.util.formatBytes
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.NonCancellable
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.time.Instant
import java.time.OffsetDateTime

class XenoraViewModel(application: Application) : AndroidViewModel(application) {

    private val prefsStore = Prefs(application)
    private val logStore = ActivityLogStore(application)
    private val engine = EngineRunner(application)
    private val repo = WorkspaceRepository(application)
    private val cacheDir: File = application.cacheDir
    private val deviceStateStore = DeviceStateStore(application)

    // Device control / UID
    val deviceUid: String = DeviceIdentity.uid(application)
    private val initialBlockedUntil = deviceStateStore.blockedUntil()
    private val initialBlockedReason = deviceStateStore.blockedReason()
    private val initialBanActive = deviceStateStore.isBlocked() && !isBanExpired(initialBlockedUntil)
    var deviceBlocked by mutableStateOf(initialBanActive)
        private set
    var deviceBlockedUntil by mutableStateOf(initialBlockedUntil.takeIf { initialBanActive })
        private set
    var deviceBlockedReason by mutableStateOf(if (initialBanActive) initialBlockedReason else "")
        private set
    var deviceMaintenance by mutableStateOf(deviceStateStore.isMaintenance())
        private set
    var maintenanceMessage by mutableStateOf(deviceStateStore.maintenanceMessage())
        private set
    var announcement by mutableStateOf<DeviceAnnouncement?>(null)
        private set

    // Navigation
    var activeTab by mutableStateOf(MainTab.STUDIO)
    var activeTask by mutableStateOf(TaskType.UNPACK)
    var studioGroup by mutableStateOf<ToolGroup?>(null)
        private set
    var showWorkspaceBrowser by mutableStateOf(false)
    var browserRelativePath by mutableStateOf("")
    var filesSegment by mutableStateOf(0) // 0 = Inputs, 1 = Results
    var filesCategory by mutableStateOf(WorkspacePaths.PAK_ORIGINAL)
    var showWelcome by mutableStateOf(false)
    var showOptionsSheet by mutableStateOf(false)

    // Environment
    var engineStatus by mutableStateOf<EngineStatus>(EngineStatus.Checking)
    var workspaceRoot by mutableStateOf<File?>(null)
    var storageGranted by mutableStateOf(false)
    var usingFallback by mutableStateOf(false)
    var importInProgress by mutableStateOf(false)
    var importMessage by mutableStateOf<String?>(null)

    // In-app update (admin-activated target delivered by the heartbeat)
    var updateInfo by mutableStateOf<UpdateInfo?>(null)
        private set
    var updatePhase by mutableStateOf(UpdatePhase.IDLE)
        private set
    var updateProgress by mutableStateOf(0f)
        private set
    var updateDownloadedBytes by mutableStateOf(0L)
        private set
    var updateTotalBytes by mutableStateOf(0L)
        private set
    var updateError by mutableStateOf<String?>(null)
        private set

    // Workspace snapshot
    var counts by mutableStateOf(InputCounts())
    var pakOriginals by mutableStateOf<List<FileEntry>>(emptyList())
    var unpackedPaks by mutableStateOf<List<UnpackedPak>>(emptyList())
    var selectedPakName by mutableStateOf<String?>(null)
    var selectedUnpackedName by mutableStateOf<String?>(null)
    var selectedUnpackedInfo by mutableStateOf<UnpackedInfo?>(null)
    var matchedEditedCount by mutableStateOf(0)
    var repackSourceAvailable by mutableStateOf(false)
    var workspaceRevision by mutableStateOf(0)
        private set

    // Files tab category listing
    var categoryEntries by mutableStateOf<List<FileEntry>>(emptyList())
        private set
    var categoryFolders by mutableStateOf<List<DirEntry>>(emptyList())
        private set
    var categoryTruncated by mutableStateOf(false)
        private set
    var categoryLoading by mutableStateOf(false)
        private set

    // Preferences, activity, task state
    var prefs by mutableStateOf(prefsStore.load())
        private set
    var activity by mutableStateOf(logStore.load())
        private set
    var taskState by mutableStateOf(TaskRunState())
        private set
    var toastMessage by mutableStateOf<String?>(null)
        private set

    private val inputCategories = listOf(WorkspacePaths.PAK_ORIGINAL, WorkspacePaths.LUA_ORIGINAL)
    private val resultCategories = listOf(WorkspacePaths.PAK_UNPACK, WorkspacePaths.LUA_UNPACK, WorkspacePaths.EDITTED, WorkspacePaths.RESULT_PAK)

    private var taskJob: Job? = null
    private var importJob: Job? = null
    private var lastPakTask = TaskType.UNPACK
    private var lastLuaTask = TaskType.DECOMPILE
    private var updateJob: Job? = null
    private var updateJobId = 0
    private var heartbeatJob: Job? = null
    private var tamperFlushJob: Job? = null
    private var pendingManualUpdateCheck = false
    private var installResumeArmed = false
    private val mainHandler = Handler(Looper.getMainLooper())
    private val updateApkFile: File
        get() = File(cacheDir, "updates/xenora-update.apk")

    init {
        storageGranted = repo.hasStorageAccess()
        refreshStorageAndWorkspace()
        refreshEngine()
        showWelcome = !prefs.welcomeSeen
        refreshDeviceStatus()
    }

    // ---------------------------------------------------------------------
    // Toasts / prefs
    // ---------------------------------------------------------------------

    fun clearToast() {
        toastMessage = null
    }

    fun notify(message: String) {
        toastMessage = message
    }

    fun updatePrefs(transform: (ProcessingPrefs) -> ProcessingPrefs) {
        val updated = transform(prefs)
        prefs = updated
        prefsStore.update(updated)
    }

    fun toggleSound() {
        updatePrefs { it.copy(soundEnabled = !it.soundEnabled) }
    }

    fun replayWelcome() {
        updatePrefs { it.copy(welcomeSeen = false) }
        showWelcome = true
    }

    fun dismissWelcome() {
        updatePrefs { it.copy(welcomeSeen = true) }
        showWelcome = false
    }

    // ---------------------------------------------------------------------
    // Engine
    // ---------------------------------------------------------------------

    fun refreshEngine() {
        engineStatus = EngineStatus.Checking
        viewModelScope.launch {
            val result = engine.readVersion()
            engineStatus = if (result.ok) {
                EngineStatus.Ready(
                    EngineVersion(
                        engine = result.string("engine") ?: "xenora-engine",
                        version = result.string("version") ?: BuildConfig.VERSION_NAME,
                        lua = result.string("lua") ?: "Lua 5.3",
                    )
                )
            } else {
                EngineStatus.Unavailable(result.message)
            }
        }
    }

    // ---------------------------------------------------------------------
    // Navigation
    // ---------------------------------------------------------------------

    fun selectTab(tab: MainTab) {
        // Re-tapping Studio while already there returns to the tool chooser.
        if (tab == MainTab.STUDIO && activeTab == MainTab.STUDIO) studioGroup = null
        activeTab = tab
        if (tab != MainTab.FILES) showWorkspaceBrowser = false
    }

    /** Opens a tool's dedicated Studio view, restoring its last selected task. */
    fun openToolGroup(group: ToolGroup) {
        studioGroup = group
        activeTask = if (group == ToolGroup.PAK) lastPakTask else lastLuaTask
    }

    fun closeToolGroup() {
        studioGroup = null
    }

    fun selectTask(task: TaskType) {
        activeTask = task
        if (task in ToolGroup.PAK.tasks) lastPakTask = task else lastLuaTask = task
    }

    /** Jumps to a task that is currently running, including its tool view. */
    fun openTask(task: TaskType) {
        selectTask(task)
        studioGroup = ToolGroup.of(task)
    }

    fun openWorkspaceBrowser(relativePath: String = "") {
        browserRelativePath = WorkspacePaths.normalizeRelative(relativePath)
        showWorkspaceBrowser = true
        activeTab = MainTab.FILES
    }

    fun closeWorkspaceBrowser() {
        showWorkspaceBrowser = false
    }

    fun openBrowserDirectory(relativePath: String) {
        browserRelativePath = WorkspacePaths.normalizeRelative(relativePath)
    }

    fun selectFilesSegment(segment: Int) {
        filesSegment = segment
        if (segment == 0 && filesCategory !in inputCategories) {
            filesCategory = WorkspacePaths.PAK_ORIGINAL
        } else if (segment == 1 && filesCategory !in resultCategories) {
            filesCategory = WorkspacePaths.PAK_UNPACK
        }
        refreshCategory()
    }

    fun selectFilesCategory(category: String) {
        filesCategory = category
        filesSegment = if (category in inputCategories) 0 else 1
        refreshCategory()
    }

    private data class CategorySnapshot(
        val entries: List<FileEntry>,
        val folders: List<DirEntry>,
        val truncated: Boolean,
    )

    private fun loadCategory(root: File, category: String): CategorySnapshot {
        return when (category) {
            WorkspacePaths.PAK_UNPACK -> {
                val listing = repo.listDirectory(File(root, WorkspacePaths.PAK_UNPACK))
                CategorySnapshot(emptyList(), listing.entries, false)
            }
            WorkspacePaths.PAK_ORIGINAL, WorkspacePaths.RESULT_PAK -> {
                CategorySnapshot(repo.listTopFiles(root, category), emptyList(), false)
            }
            else -> {
                val listing = repo.listRecursive(root, category, CATEGORY_ENTRY_LIMIT)
                CategorySnapshot(listing.entries, emptyList(), listing.truncated)
            }
        }
    }

    /** Reloads only the visible Files category; safe to call after edits/deletes. */
    fun refreshCategory() {
        val root = workspaceRoot ?: return
        val category = filesCategory
        viewModelScope.launch {
            categoryLoading = true
            val snapshot = withContext(Dispatchers.IO) {
                runCatching { loadCategory(root, category) }.getOrNull()
            }
            if (category == filesCategory) {
                categoryEntries = snapshot?.entries ?: emptyList()
                categoryFolders = snapshot?.folders ?: emptyList()
                categoryTruncated = snapshot?.truncated ?: false
                categoryLoading = false
            }
        }
    }

    // ---------------------------------------------------------------------
    // Workspace loading
    // ---------------------------------------------------------------------

    private data class WorkspaceSnapshot(
        val granted: Boolean,
        val root: File,
        val counts: InputCounts,
        val paks: List<FileEntry>,
        val unpacked: List<UnpackedPak>,
        val selectedPak: String?,
        val selectedUnpacked: String?,
        val unpackedInfo: UnpackedInfo?,
        val matchedEdited: Int,
        val repackSourceAvailable: Boolean,
    )

    private fun loadSnapshot(): WorkspaceSnapshot {
        val granted = repo.hasStorageAccess()
        val root = repo.ensureWorkspace()
        val counts = repo.countInputs(root)
        val paks = repo.listTopFiles(root, WorkspacePaths.PAK_ORIGINAL)
        val unpacked = repo.listUnpackedPaks(root)
        val pakSelection = selectedPakName?.takeIf { name -> paks.any { it.name == name } }
            ?: paks.firstOrNull()?.name
        val unpackedSelection = selectedUnpackedName?.takeIf { name -> unpacked.any { it.name == name } }
            ?: unpacked.firstOrNull()?.name
        val unpackedInfo = unpackedSelection
            ?.let { name -> unpacked.firstOrNull { it.name == name } }
            ?.let { pak -> runCatching { repo.readUnpackedInfo(pak.directory) }.getOrNull() }
        val matched = if (unpackedInfo != null) {
            runCatching { repo.countMatchingEdited(root, unpackedInfo) }.getOrDefault(0)
        } else {
            0
        }
        val hasSource = unpackedSelection != null && repo.findOriginalPak(root, unpackedSelection) != null
        return WorkspaceSnapshot(
            granted = granted,
            root = root,
            counts = counts,
            paks = paks,
            unpacked = unpacked,
            selectedPak = pakSelection,
            selectedUnpacked = unpackedSelection,
            unpackedInfo = unpackedInfo,
            matchedEdited = matched,
            repackSourceAvailable = hasSource,
        )
    }

    private fun applySnapshot(snapshot: WorkspaceSnapshot) {
        val previousRoot = workspaceRoot
        storageGranted = snapshot.granted
        workspaceRoot = snapshot.root
        usingFallback = repo.usesFallback(snapshot.root)
        counts = snapshot.counts
        pakOriginals = snapshot.paks
        unpackedPaks = snapshot.unpacked
        selectedPakName = snapshot.selectedPak
        selectedUnpackedName = snapshot.selectedUnpacked
        selectedUnpackedInfo = snapshot.unpackedInfo
        matchedEditedCount = snapshot.matchedEdited
        repackSourceAvailable = snapshot.repackSourceAvailable
        workspaceRevision += 1
        if (previousRoot != null && previousRoot.absolutePath != snapshot.root.absolutePath) {
            showWorkspaceBrowser = false
            browserRelativePath = ""
        }
    }

    private suspend fun reloadWorkspaceNow(): Boolean {
        return try {
            val snapshot = withContext(Dispatchers.IO) { loadSnapshot() }
            applySnapshot(snapshot)
            refreshCategory()
            true
        } catch (error: Exception) {
            toastMessage = "Workspace error: ${error.message ?: error.javaClass.simpleName}"
            false
        }
    }

    fun refreshWorkspace() {
        viewModelScope.launch { reloadWorkspaceNow() }
    }

    /** Called on startup and whenever the activity resumes (after permissions). */
    fun refreshStorageAndWorkspace() {
        // Update the gate state synchronously so returning from the system
        // All files access page unlocks the app immediately.
        storageGranted = repo.hasStorageAccess()
        if (!storageGranted) return
        val wasFallback = usingFallback
        viewModelScope.launch {
            val ok = reloadWorkspaceNow()
            if (ok && wasFallback && !usingFallback) {
                toastMessage = "Storage access granted. Workspace is now ${workspaceRoot?.absolutePath}"
            }
        }
    }

    fun refreshAll() {
        refreshStorageAndWorkspace()
        refreshEngine()
    }

    // ---------------------------------------------------------------------
    // Device control (Supabase heartbeat)
    // ---------------------------------------------------------------------

    /** Pings the backend; network failures keep the last cached blocked state. */
    fun refreshDeviceStatus(manualCheck: Boolean = false) {
        expireLocalBanIfNeeded()
        retryPendingTamperReports()
        if (manualCheck) {
            if (updatePhase == UpdatePhase.CHECKING || updatePhase == UpdatePhase.DOWNLOADING) return
            if (updateInfo != null &&
                (updatePhase == UpdatePhase.AVAILABLE || updatePhase == UpdatePhase.READY)
            ) {
                return
            }
        }
        if (heartbeatJob?.isActive == true) {
            if (manualCheck) {
                updatePhase = UpdatePhase.CHECKING
                updateError = null
                pendingManualUpdateCheck = true
            }
            return
        }
        if (manualCheck) {
            updatePhase = UpdatePhase.CHECKING
            updateError = null
            pendingManualUpdateCheck = true
        }
        heartbeatJob = viewModelScope.launch {
            val result: Result<DeviceHeartbeat> = withContext(Dispatchers.IO) {
                try {
                    Result.success(DeviceControl.heartbeat(deviceUid))
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (error: Exception) {
                    Result.failure(error)
                }
            }
            val manual = pendingManualUpdateCheck
            result.onSuccess { heartbeat ->
                val hasUpdate = applyHeartbeat(heartbeat)
                if (manual) {
                    pendingManualUpdateCheck = false
                    if (!hasUpdate) {
                        updatePhase = UpdatePhase.IDLE
                        toastMessage =
                            "Xenora Tool sudah versi terbaru (${BuildConfig.VERSION_NAME})."
                    }
                }
            }.onFailure { error ->
                if (manual) {
                    pendingManualUpdateCheck = false
                    updatePhase = if (updateInfo != null) {
                        UpdatePhase.AVAILABLE
                    } else {
                        UpdatePhase.IDLE
                    }
                    toastMessage =
                        "Gagal cek update: ${error.message ?: "jaringan tidak tersedia"}"
                }
            }
        }
    }

    private fun retryPendingTamperReports() {
        if (tamperFlushJob?.isActive == true) return
        val appContext = getApplication<Application>()
        tamperFlushJob = viewModelScope.launch(Dispatchers.IO) {
            TamperReportQueue.flush(appContext)
        }
    }

    private fun applyHeartbeat(heartbeat: DeviceHeartbeat): Boolean {
        val wasBlocked = deviceBlocked
        val wasMaintenance = deviceMaintenance
        deviceBlocked = heartbeat.blocked
        deviceBlockedUntil = if (heartbeat.blocked) heartbeat.blockedUntil else null
        deviceBlockedReason = if (heartbeat.blocked) heartbeat.blockedReason else ""
        deviceStateStore.setBlocked(heartbeat.blocked, deviceBlockedUntil, deviceBlockedReason)
        val maintenance = heartbeat.maintenance
        val resolvedMessage = maintenance.message
            .trim()
            .ifBlank { DeviceStateStore.DEFAULT_MAINTENANCE_MESSAGE }
        deviceMaintenance = maintenance.active
        maintenanceMessage = resolvedMessage
        deviceStateStore.setMaintenance(maintenance.active, resolvedMessage)
        val justEnteredBlocked = !wasBlocked && heartbeat.blocked
        val justEnteredMaintenance = !wasMaintenance && maintenance.active
        if ((justEnteredBlocked || justEnteredMaintenance) &&
            taskState.phase == TaskPhase.RUNNING
        ) {
            cancelTask()
        }
        val hasUpdate = applyUpdateTarget(heartbeat.update)
        if (heartbeat.blocked || maintenance.active) {
            announcement = null
            return hasUpdate
        }
        val latest = heartbeat.announcement
        if (latest == null) {
            announcement = null
        } else if (latest.id != deviceStateStore.seenAnnouncementId()) {
            announcement = latest
        } else if (announcement?.id == latest.id) {
            announcement = null
        }
        return hasUpdate
    }

    /**
     * Applies the admin-activated update target. Only an active, newer version
     * with a download URL can open the update dialog.
     */
    private fun applyUpdateTarget(target: DeviceUpdate): Boolean {
        val hasUpdate = target.active &&
            target.version.isNotBlank() &&
            target.downloadUrl.isNotBlank() &&
            UpdateManager.isNewerVersion(target.version, BuildConfig.VERSION_NAME)
        if (!hasUpdate) {
            if (updatePhase == UpdatePhase.DOWNLOADING) {
                updateJobId += 1
                updateJob?.cancel()
                updateJob = null
            }
            if (updatePhase != UpdatePhase.READY) {
                updateInfo = null
                updatePhase = UpdatePhase.IDLE
                updateProgress = 0f
                updateDownloadedBytes = 0L
                updateTotalBytes = 0L
                updateError = null
            }
            return false
        }
        val tag = target.tagName.ifBlank { "v${target.version}" }
        val current = updateInfo
        val sameTarget = current != null &&
            current.version == target.version &&
            current.tagName == tag &&
            current.downloadUrl == target.downloadUrl
        if (!sameTarget) {
            if (updatePhase == UpdatePhase.DOWNLOADING) {
                updateJobId += 1
                updateJob?.cancel()
                updateJob = null
            }
            updateInfo = UpdateInfo(
                version = target.version,
                tagName = tag,
                notes = target.notes,
                downloadUrl = target.downloadUrl,
                sizeBytes = target.sizeBytes,
                sha256 = target.sha256,
            )
            updateProgress = 0f
            updateDownloadedBytes = 0L
            updateTotalBytes = target.sizeBytes
            updateError = null
            updatePhase = UpdatePhase.AVAILABLE
        } else if (updatePhase == UpdatePhase.IDLE || updatePhase == UpdatePhase.CHECKING) {
            updatePhase = UpdatePhase.AVAILABLE
        }
        return true
    }

    /** Opens the app locally once a cached temporary ban has passed its deadline. */
    private fun expireLocalBanIfNeeded() {
        if (!deviceBlocked) return
        if (!isBanExpired(deviceBlockedUntil)) return
        deviceBlocked = false
        deviceBlockedUntil = null
        deviceBlockedReason = ""
        deviceStateStore.setBlocked(false, null, "")
    }

    private fun isBanExpired(value: String?): Boolean {
        if (value.isNullOrBlank()) return false
        val expiry = runCatching { OffsetDateTime.parse(value).toInstant() }.getOrNull()
            ?: runCatching { Instant.parse(value) }.getOrNull()
            ?: return false
        return !expiry.isAfter(Instant.now())
    }

    fun dismissAnnouncement() {
        announcement?.let { deviceStateStore.markAnnouncementSeen(it.id) }
        announcement = null
    }

    // ---------------------------------------------------------------------
    // In-app update
    // ---------------------------------------------------------------------

    /** Checks the admin-activated update target via heartbeat. */
    fun checkForUpdate(manual: Boolean = false) {
        if (updatePhase == UpdatePhase.CHECKING || updatePhase == UpdatePhase.DOWNLOADING) return
        if (manual && updateInfo != null &&
            (updatePhase == UpdatePhase.AVAILABLE || updatePhase == UpdatePhase.READY)
        ) {
            return
        }
        refreshDeviceStatus(manualCheck = manual)
    }

    fun startUpdateDownload() {
        val info = updateInfo ?: return
        if (updatePhase == UpdatePhase.DOWNLOADING) return
        val jobId = ++updateJobId
        updatePhase = UpdatePhase.DOWNLOADING
        updateError = null
        updateProgress = 0f
        updateDownloadedBytes = 0L
        updateTotalBytes = info.sizeBytes
        val destination = updateApkFile
        updateJob?.cancel()
        updateJob = viewModelScope.launch {
            val result: Result<File> = withContext(Dispatchers.IO) {
                try {
                    Result.success(
                        UpdateManager.download(info, destination) { downloaded, total ->
                            mainHandler.post {
                                if (jobId != updateJobId || updatePhase != UpdatePhase.DOWNLOADING) {
                                    return@post
                                }
                                updateDownloadedBytes = downloaded
                                if (total > 0L) updateTotalBytes = total
                                updateProgress = if (total > 0L) {
                                    (downloaded.toFloat() / total.toFloat()).coerceIn(0f, 1f)
                                } else {
                                    0f
                                }
                            }
                        }
                    )
                } catch (cancelled: CancellationException) {
                    throw cancelled
                } catch (error: Exception) {
                    Result.failure(error)
                }
            }
            if (jobId != updateJobId) return@launch
            result.onSuccess { file ->
                updateDownloadedBytes = file.length()
                updateTotalBytes = if (updateTotalBytes > 0L) updateTotalBytes else file.length()
                updateProgress = 1f
                updatePhase = UpdatePhase.READY
                installDownloadedUpdate()
            }.onFailure { error ->
                if (error is CancellationException) throw error
                updatePhase = UpdatePhase.FAILED
                updateError = error.message ?: "Download update gagal."
            }
        }
    }

    fun cancelUpdateDownload() {
        if (updatePhase != UpdatePhase.DOWNLOADING) return
        updateJobId += 1
        updateJob?.cancel()
        updateJob = null
        updatePhase = UpdatePhase.AVAILABLE
        updateProgress = 0f
        updateDownloadedBytes = 0L
        updateTotalBytes = updateInfo?.sizeBytes ?: 0L
        updateError = null
    }

    /** Starts the package installer, or opens the unknown-sources settings screen. */
    fun installDownloadedUpdate() {
        when (val result = UpdateManager.install(getApplication<Application>(), updateApkFile)) {
            is InstallResult.Started -> {
                installResumeArmed = false
            }
            is InstallResult.NeedPermission -> {
                installResumeArmed = true
                toastMessage = result.message
            }
            is InstallResult.Failed -> {
                installResumeArmed = false
                updatePhase = UpdatePhase.FAILED
                updateError = result.message
            }
        }
    }

    /** Called on activity resume: refreshes storage and continues a pending install. */
    fun onAppResumed() {
        refreshStorageAndWorkspace()
        if (!installResumeArmed || updatePhase != UpdatePhase.READY) return
        val canInstall = Build.VERSION.SDK_INT < Build.VERSION_CODES.O ||
            getApplication<Application>().packageManager.canRequestPackageInstalls()
        if (canInstall && updateApkFile.isFile) {
            installResumeArmed = false
            installDownloadedUpdate()
        }
    }

    fun selectPak(name: String) {
        selectedPakName = name
    }

    fun selectUnpackedPak(name: String) {
        selectedUnpackedName = name
        selectedUnpackedInfo = null
        matchedEditedCount = 0
        repackSourceAvailable = false
        viewModelScope.launch {
            val root = workspaceRoot ?: return@launch
            val data = withContext(Dispatchers.IO) {
                val pak = unpackedPaks.firstOrNull { it.name == name }
                val info = pak?.let { runCatching { repo.readUnpackedInfo(it.directory) }.getOrNull() }
                val matched = if (info != null) runCatching { repo.countMatchingEdited(root, info) }.getOrDefault(0) else 0
                val hasSource = repo.findOriginalPak(root, name) != null
                Triple(info, matched, hasSource)
            }
            if (selectedUnpackedName == name) {
                selectedUnpackedInfo = data.first
                matchedEditedCount = data.second
                repackSourceAvailable = data.third
            }
        }
    }

    // ---------------------------------------------------------------------
    // Import
    // ---------------------------------------------------------------------

    fun importFolderForTask(task: TaskType): String = when (task) {
        TaskType.UNPACK, TaskType.REPACK -> WorkspacePaths.PAK_ORIGINAL
        TaskType.DECOMPILE -> WorkspacePaths.LUA_ORIGINAL
        TaskType.COMPILE -> WorkspacePaths.LUA_UNPACK
    }

    fun importLabelForTask(task: TaskType): String = when (task) {
        TaskType.UNPACK, TaskType.REPACK -> "Import PAK files →"
        TaskType.DECOMPILE -> "Import Lua files →"
        TaskType.COMPILE -> "Import Lua source →"
    }

    fun importLabelForCategory(category: String): String = when (category) {
        WorkspacePaths.PAK_ORIGINAL -> "Import PAK files"
        WorkspacePaths.LUA_ORIGINAL -> "Import Lua files"
        WorkspacePaths.LUA_UNPACK -> "Import Lua source"
        else -> "Workspace files"
    }

    fun allowedExtensionsFor(folderName: String): List<String> = when (folderName) {
        WorkspacePaths.PAK_ORIGINAL -> listOf("pak")
        WorkspacePaths.LUA_ORIGINAL -> listOf("lua", "luac")
        WorkspacePaths.LUA_UNPACK -> listOf("lua")
        else -> emptyList()
    }

    fun canImportInto(folderName: String): Boolean =
        folderName in setOf(WorkspacePaths.PAK_ORIGINAL, WorkspacePaths.LUA_ORIGINAL, WorkspacePaths.LUA_UNPACK)

    fun importUris(uris: List<Uri>, folderName: String) {
        if (uris.isEmpty()) return
        if (importJob?.isActive == true) {
            toastMessage = "An import is already running."
            return
        }
        if (!canImportInto(folderName)) {
            toastMessage = "$folderName is a generated folder. Import into an input folder instead."
            return
        }
        val allowed = allowedExtensionsFor(folderName)
        importInProgress = true
        importMessage = "Importing 0 / ${uris.size}…"
        importJob = viewModelScope.launch {
            val imported = mutableListOf<File>()
            val errors = mutableListOf<String>()
            try {
                for ((index, uri) in uris.withIndex()) {
                    importMessage = "Importing ${index + 1} / ${uris.size}…"
                    val outcome = withContext(Dispatchers.IO) {
                        runCatching { repo.importUri(uri, folderName, allowed) }
                    }
                    outcome.onSuccess { imported.add(it) }
                    outcome.onFailure { errors.add(it.message ?: "Import failed") }
                }
                if (imported.isNotEmpty()) {
                    if (folderName == WorkspacePaths.PAK_ORIGINAL) {
                        selectedPakName = imported.last().name
                    }
                    addActivity(
                        task = "IMPORT",
                        title = "Imported ${imported.size} file(s) into $folderName",
                        detail = imported.joinToString(", ") { it.name }.take(600),
                        success = errors.isEmpty(),
                        durationMs = 0L,
                        output = imported.last().parent,
                    )
                }
                reloadWorkspaceNow()
                when {
                    imported.isNotEmpty() && errors.isEmpty() -> toastMessage =
                        "Imported ${imported.size} file(s) into $folderName."
                    imported.isNotEmpty() -> toastMessage =
                        "Imported ${imported.size} file(s); ${errors.size} failed: ${errors.first()}"
                    errors.isNotEmpty() -> toastMessage = errors.first()
                }
            } finally {
                importInProgress = false
                importMessage = null
            }
        }
    }

    // ---------------------------------------------------------------------
    // Tasks
    // ---------------------------------------------------------------------

    fun decompileInputCount(): Int {
        return counts.luaOriginal + if (prefs.includePakUnpack) counts.luaInPakUnpack else 0
    }

    fun canRunTask(task: TaskType): Boolean {
        if (taskState.phase == TaskPhase.RUNNING) return false
        if (engineStatus !is EngineStatus.Ready) return false
        if (workspaceRoot == null) return false
        return when (task) {
            TaskType.UNPACK -> selectedPakName != null
            TaskType.REPACK -> selectedUnpackedName != null && repackSourceAvailable && matchedEditedCount > 0
            TaskType.DECOMPILE -> decompileInputCount() > 0
            TaskType.COMPILE -> counts.luaSources > 0
        }
    }

    fun readinessHint(task: TaskType): String {
        if (engineStatus is EngineStatus.Checking) return "Checking native engine…"
        if (engineStatus is EngineStatus.Unavailable) return "Native engine unavailable. Open Settings → Diagnostics."
        if (workspaceRoot == null) return "Preparing workspace…"
        return when (task) {
            TaskType.UNPACK -> if (selectedPakName == null) "Import a .pak into PAK_ORIGINAL to begin." else "Ready to unpack $selectedPakName."
            TaskType.REPACK -> when {
                selectedUnpackedName == null -> "Unpack a PAK first, then return here."
                !repackSourceAvailable -> "The original ${selectedUnpackedName}.pak is missing from PAK_ORIGINAL."
                matchedEditedCount == 0 -> "No EDITTED files match this PAK. Compile Lua or add edited files first."
                else -> "$matchedEditedCount EDITTED file(s) match this PAK."
            }
            TaskType.DECOMPILE -> if (decompileInputCount() == 0) {
                if (prefs.includePakUnpack) "No .lua / .luac chunks found in PAK_UNPACK or LUA_ORIGINAL."
                else "No .lua / .luac chunks found in LUA_ORIGINAL (or enable PAK_UNPACK scan in Options)."
            } else "Ready to decompile ${decompileInputCount()} Lua chunk(s)."
            TaskType.COMPILE -> if (counts.luaSources == 0) "No .lua source found in LUA_UNPACK. Decompile Lua or import source first."
            else "Ready to compile ${counts.luaSources} Lua source file(s)."
        }
    }

    fun buildArgsFor(task: TaskType): List<String>? {
        val root = workspaceRoot ?: return null
        return when (task) {
            TaskType.UNPACK -> {
                val name = selectedPakName ?: return null
                val pak = File(File(root, WorkspacePaths.PAK_ORIGINAL), name)
                if (!pak.isFile) return null
                val stem = WorkspacePaths.splitExtension(name).first
                listOf(
                    "unpack", "--pak", pak.absolutePath,
                    "--out", File(File(root, WorkspacePaths.PAK_UNPACK), stem).absolutePath,
                    "--clean",
                )
            }
            TaskType.REPACK -> {
                val name = selectedUnpackedName ?: return null
                val source = repo.findOriginalPak(root, name) ?: return null
                val output = File(File(root, WorkspacePaths.RESULT_PAK), "$name.pak")
                buildList {
                    addAll(
                        listOf(
                            "repack",
                            "--pak", source.absolutePath,
                            "--unpacked", File(File(root, WorkspacePaths.PAK_UNPACK), name).absolutePath,
                            "--edited", File(root, WorkspacePaths.EDITTED).absolutePath,
                            "--out", output.absolutePath,
                            "--work", File(cacheDir, "repack-work").absolutePath,
                        )
                    )
                    if (prefs.fastRepack) add("--fast")
                    if (!prefs.verifyRepack) add("--no-verify")
                }
            }
            TaskType.DECOMPILE -> buildList {
                addAll(listOf("decompile", "--out", File(root, WorkspacePaths.LUA_UNPACK).absolutePath))
                addAll(listOf("--source", "LUA_ORIGINAL=${File(root, WorkspacePaths.LUA_ORIGINAL).absolutePath}"))
                if (prefs.includePakUnpack) {
                    addAll(listOf("--source", "PAK_UNPACK=${File(root, WorkspacePaths.PAK_UNPACK).absolutePath}"))
                }
            }
            TaskType.COMPILE -> listOf(
                "compile",
                "--input", File(root, WorkspacePaths.LUA_UNPACK).absolutePath,
                "--out", File(root, WorkspacePaths.EDITTED).absolutePath,
                "--mode", prefs.luaMode,
            )
        }
    }

    fun startTask(task: TaskType = activeTask) {
        if (taskState.phase == TaskPhase.RUNNING) return
        if (!canRunTask(task)) {
            toastMessage = readinessHint(task)
            return
        }
        val args = buildArgsFor(task)
        if (args == null) {
            toastMessage = readinessHint(task)
            return
        }
        val startedAt = System.currentTimeMillis()
        taskState = TaskRunState(
            task = task,
            phase = TaskPhase.RUNNING,
            progress = null,
            message = initialMessage(task),
            startedAt = startedAt,
        )
        taskJob = viewModelScope.launch {
            try {
                val result = engine.run(*args.toTypedArray()) { event ->
                    withContext(Dispatchers.Main.immediate) { onEngineEvent(task, event) }
                }
                finishTask(task, result, startedAt)
            } catch (cancelled: CancellationException) {
                withContext(NonCancellable) { finishCancelled(task, startedAt) }
                throw cancelled
            }
        }
    }

    fun cancelTask() {
        val job = taskJob
        if (job?.isActive == true) {
            job.cancel()
        }
    }

    private fun initialMessage(task: TaskType): String = when (task) {
        TaskType.UNPACK -> "Opening PAK archive…"
        TaskType.REPACK -> "Reading manifest and staging edits…"
        TaskType.DECOMPILE -> "Scanning Lua input folders…"
        TaskType.COMPILE -> "Scanning Lua source files…"
    }

    private fun phaseLabel(phase: String): String = when (phase) {
        "unpack" -> "Extracting files"
        "repack" -> "Patching PAK slots"
        "decompile" -> "Recovering Lua source"
        "compile" -> "Compiling Lua source"
        else -> "Processing"
    }

    private fun onEngineEvent(task: TaskType, event: EngineEvent) {
        val current = taskState
        if (current.task != task || current.phase != TaskPhase.RUNNING) return
        when (event.type) {
            "progress" -> {
                val phase = event.phase.ifEmpty { if (task == TaskType.UNPACK) "unpack" else if (task == TaskType.REPACK) "repack" else if (task == TaskType.DECOMPILE) "decompile" else "compile" }
                val total = event.total
                val progress = if (total != null && total > 0) (event.current.toFloat() / total.toFloat()).coerceIn(0f, 1f) else null
                val text = if (total != null && total > 0) {
                    "${phaseLabel(phase)} · ${event.current} / $total"
                } else {
                    phaseLabel(phase) + "…"
                }
                taskState = current.copy(
                    progress = progress,
                    progressCurrent = event.current,
                    progressTotal = total,
                    message = text,
                )
            }
            "log" -> {
                val message = event.message ?: return
                val logs = (current.logs + message).takeLast(80)
                taskState = current.copy(logs = logs, message = message)
            }
        }
    }

    private suspend fun finishTask(task: TaskType, result: EngineResult, startedAt: Long) {
        val data = result.data
        val failures = parseFailures(task, data)
        val progressed = when (task) {
            TaskType.UNPACK -> result.long("files_written") > 0
            TaskType.DECOMPILE -> result.long("ok") > 0
            TaskType.COMPILE -> result.long("ok") > 0
            TaskType.REPACK -> result.long("succeeded") > 0
        }
        val phase = when {
            result.ok -> TaskPhase.SUCCESS
            progressed -> TaskPhase.PARTIAL
            else -> TaskPhase.FAILED
        }
        taskState = taskState.copy(
            task = task,
            phase = phase,
            progress = if (phase == TaskPhase.FAILED) null else 1f,
            message = result.message.ifEmpty { if (result.ok) "Task complete." else "Task failed." },
            result = result,
            failures = failures,
        )
        val detail = buildDetail(task, result)
        addActivitySuspend(
            task = task.title,
            title = result.message.ifEmpty { task.title },
            detail = detail,
            success = result.ok,
            durationMs = result.long("elapsed_ms"),
            output = result.string("output"),
        )
        playFeedback(result.ok)
        // Make the freshly created output easy to find before reloading.
        var unpackedStem: String? = null
        if (result.ok) {
            when (task) {
                TaskType.UNPACK -> {
                    unpackedStem = result.string("pak")?.let { WorkspacePaths.splitExtension(it).first }
                    if (!unpackedStem.isNullOrEmpty()) selectedUnpackedName = unpackedStem
                }
                TaskType.REPACK -> {
                    filesSegment = 1
                    filesCategory = WorkspacePaths.RESULT_PAK
                }
                TaskType.DECOMPILE -> {
                    filesSegment = 1
                    filesCategory = WorkspacePaths.LUA_UNPACK
                }
                TaskType.COMPILE -> {
                    filesSegment = 1
                    filesCategory = WorkspacePaths.EDITTED
                }
            }
        }
        reloadWorkspaceNow()
        unpackedStem?.takeIf { it.isNotEmpty() }?.let { stem -> selectUnpackedPak(stem) }
    }

    private suspend fun finishCancelled(task: TaskType, startedAt: Long) {
        if (taskState.task != task) return
        taskState = taskState.copy(
            phase = TaskPhase.CANCELLED,
            progress = null,
            message = "${task.title} was cancelled.",
        )
        addActivitySuspend(
            task = task.title,
            title = "Task cancelled",
            detail = "${task.title} was stopped before completion. Partial files may remain in the workspace.",
            success = false,
            durationMs = System.currentTimeMillis() - startedAt,
            output = null,
        )
        reloadWorkspaceNow()
    }

    private fun parseFailures(task: TaskType, data: JSONObject): List<FailureRow> {
        val rows = when (task) {
            TaskType.UNPACK -> FailureRow.fromObjects(data.optJSONArray("failures").toObjectList(), listOf("path"))
            TaskType.DECOMPILE, TaskType.COMPILE -> FailureRow.fromObjects(data.optJSONArray("failures").toObjectList(), listOf("input"))
            TaskType.REPACK -> {
                val base = FailureRow.fromObjects(data.optJSONArray("failures").toObjectList(), listOf("file"))
                val verification = data.optJSONObject("verification")
                val verifyRows = FailureRow.fromObjects(verification?.optJSONArray("failures").toObjectList(), listOf("path"))
                base + verifyRows
            }
        }
        return rows.take(30)
    }

    private fun JSONArray?.toObjectList(): List<JSONObject> {
        if (this == null) return emptyList()
        return buildList {
            for (index in 0 until length()) optJSONObject(index)?.let { add(it) }
        }
    }

    private fun buildDetail(task: TaskType, result: EngineResult): String {
        val data = result.data
        return when (task) {
            TaskType.UNPACK -> buildString {
                append("${result.long("files_written")} / ${result.long("files_total")} files extracted")
                append(" · ${formatBytes(result.long("bytes_written"))}")
                if (result.long("files_failed") > 0) append(" · ${result.long("files_failed")} failed")
                if (result.long("files_skipped") > 0) append(" · ${result.long("files_skipped")} skipped")
                result.long("pak_version").takeIf { it > 0 }?.let { append(" · PAK v$it") }
            }
            TaskType.DECOMPILE -> buildString {
                append("${result.long("ok")} of ${result.long("total")} chunks decompiled")
                append(" · ${result.long("recovered")} used recovery")
                if (result.long("plain_text") > 0) append(" · ${result.long("plain_text")} plain text")
                append(" · ${result.long("failed")} failed")
            }
            TaskType.COMPILE -> buildString {
                val mode = if (result.string("mode") == "standard") "Standard Lua 5.3" else "PUBG Mobile format"
                append("$mode · ${result.long("ok")} of ${result.long("total")} compiled")
                append(" · ${result.long("failed")} failed")
            }
            TaskType.REPACK -> buildString {
                append("${result.long("succeeded")} patched · ${result.long("failed")} failed")
                val verification = data.optJSONObject("verification")
                if (verification != null) {
                    append(" · verified ${verification.optInt("ok")}/${verification.optInt("checked")}")
                } else if (!result.bool("verify", true)) {
                    append(" · verification off")
                }
                if (result.long("matched") > 0) append(" · ${result.long("matched")} matched from EDITTED")
                if (result.stringList("unmatched").isNotEmpty()) append(" · ${result.stringList("unmatched").size} unmatched")
            }
        }
    }

    private fun addActivity(
        task: String,
        title: String,
        detail: String,
        success: Boolean,
        durationMs: Long,
        output: String?,
    ) {
        viewModelScope.launch {
            addActivitySuspend(task, title, detail, success, durationMs, output)
        }
    }

    private suspend fun addActivitySuspend(
        task: String,
        title: String,
        detail: String,
        success: Boolean,
        durationMs: Long,
        output: String?,
    ) {
        val entry = ActivityEntry(
            task = task,
            title = title,
            detail = detail,
            success = success,
            durationMs = durationMs,
            output = output,
        )
        val updated = withContext(Dispatchers.IO) { logStore.add(entry) }
        activity = updated
    }

    private fun playFeedback(success: Boolean) {
        if (!prefs.soundEnabled) return
        runCatching {
            val tone = ToneGenerator(AudioManager.STREAM_NOTIFICATION, 55)
            tone.startTone(if (success) ToneGenerator.TONE_PROP_ACK else ToneGenerator.TONE_PROP_NACK, 140)
            viewModelScope.launch {
                delay(320)
                runCatching { tone.release() }
            }
        }
    }

    // ---------------------------------------------------------------------
    // Editor / file operations / export
    // ---------------------------------------------------------------------

    fun saveTextFile(file: File, text: String, onSaved: () -> Unit) {
        val root = workspaceRoot ?: return
        viewModelScope.launch {
            val error = withContext(Dispatchers.IO) {
                runCatching { repo.writeTextFile(root, file, text) }.exceptionOrNull()
            }
            if (error == null) {
                toastMessage = "Saved ${file.name}"
                onSaved()
                reloadWorkspaceNow()
            } else {
                toastMessage = "Save failed: ${error.message ?: error.javaClass.simpleName}"
            }
        }
    }

    fun deleteEntry(file: File, onDeleted: () -> Unit = {}) {
        val root = workspaceRoot ?: return
        viewModelScope.launch {
            val error = withContext(Dispatchers.IO) {
                runCatching { repo.deleteEntry(root, file) }.exceptionOrNull()
            }
            if (error == null) {
                toastMessage = "Deleted ${file.name}"
                onDeleted()
                reloadWorkspaceNow()
            } else {
                toastMessage = error.message ?: "Delete failed"
            }
        }
    }

    fun buildShareIntent(file: File): Intent? {
        return runCatching { repo.shareIntentFor(file) }.getOrNull()
    }

    fun buildViewIntent(file: File): Intent? {
        return runCatching { repo.viewIntentFor(file) }.getOrNull()
    }

    suspend fun listDirectory(relativePath: String): DirListing? {
        val root = workspaceRoot ?: return null
        return withContext(Dispatchers.IO) {
            runCatching {
                val dir = if (relativePath.isBlank()) root else File(root, relativePath)
                if (dir.isDirectory) repo.listDirectory(dir) else repo.listDirectory(root)
            }.getOrNull()
        }
    }

    suspend fun storageSpace(): StorageSpace? {
        val root = workspaceRoot ?: return null
        return withContext(Dispatchers.IO) {
            runCatching { repo.storageSpace(root) }.getOrNull()
        }
    }

    suspend fun readTextFile(file: File): String? {
        return withContext(Dispatchers.IO) {
            runCatching { repo.readTextFile(file, MAX_EDITOR_BYTES) }.getOrNull()
        }
    }

    fun relativePathOf(file: File): String {
        val root = workspaceRoot ?: return file.name
        return runCatching { file.relativeTo(root).path.replace(File.separatorChar, '/') }
            .getOrDefault(file.name)
    }

    fun exportActivityLog(uri: Uri) {
        val root = workspaceRoot
        viewModelScope.launch {
            val error = withContext(Dispatchers.IO) {
                runCatching {
                    val text = logStore.exportJson(activity, root?.absolutePath ?: "(not ready)", BuildConfig.VERSION_NAME)
                    val stream = getApplication<Application>().contentResolver.openOutputStream(uri, "wt")
                        ?: error("Provider returned no output stream")
                    stream.use { it.write(text.toByteArray(Charsets.UTF_8)) }
                }.exceptionOrNull()
            }
            toastMessage = if (error == null) "Activity log exported." else "Export failed: ${error.message}"
        }
    }

    fun clearActivity() {
        viewModelScope.launch {
            val updated = withContext(Dispatchers.IO) { logStore.clear() }
            activity = updated
            toastMessage = "Activity record cleared."
        }
    }

    companion object {
        private const val CATEGORY_ENTRY_LIMIT = 600
        private const val MAX_EDITOR_BYTES = 2_500_000L
    }
}
