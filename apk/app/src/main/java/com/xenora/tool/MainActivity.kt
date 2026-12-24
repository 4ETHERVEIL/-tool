package com.xenora.tool

import android.Manifest
import android.content.Intent
import android.net.Uri
import android.os.Build
import android.os.Bundle
import android.provider.Settings
import androidx.activity.ComponentActivity
import androidx.activity.SystemBarStyle
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.viewModels
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.platform.LocalContext
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.lifecycleScope
import androidx.lifecycle.repeatOnLifecycle
import com.xenora.tool.core.AppIntegrity
import com.xenora.tool.core.DeviceControl
import com.xenora.tool.core.DeviceIdentity
import com.xenora.tool.ui.XenoraApp
import com.xenora.tool.ui.XenoraViewModel
import com.xenora.tool.ui.screens.DeviceBlockedScreen
import com.xenora.tool.ui.screens.DeviceMaintenanceScreen
import com.xenora.tool.ui.screens.SplashVideoScreen
import com.xenora.tool.ui.screens.StorageAccessScreen
import com.xenora.tool.ui.screens.TamperDetectedScreen
import com.xenora.tool.ui.theme.XenoraTheme
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

class MainActivity : ComponentActivity() {

    private val viewModel: XenoraViewModel by viewModels()

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge(
            statusBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
            navigationBarStyle = SystemBarStyle.dark(android.graphics.Color.TRANSPARENT),
        )
        val trusted = AppIntegrity.isTrusted(applicationContext)
        if (!trusted && savedInstanceState == null) {
            reportTamperToAdmin()
        }
        // Only touch the ViewModel when the APK is trusted; accessing it starts
        // the first device heartbeat during the splash video.
        val trustedViewModel: XenoraViewModel? = if (trusted) viewModel else null
        setContent {
            XenoraTheme {
                val vm = trustedViewModel
                if (!trusted || vm == null) {
                    TamperDetectedScreen(onClose = { finish() })
                } else {
                    var showSplash by rememberSaveable { mutableStateOf(true) }
                    if (showSplash) {
                        SplashVideoScreen(onFinished = { showSplash = false })
                    } else {
                        XenoraRoot(
                            viewModel = vm,
                            onCloseApp = { finish() },
                        )
                    }
                }
            }
        }
    }

    /**
     * Sends the tamper diagnosis (UID, device info, reason, package, signer)
     * to the admin panel without blocking the tamper screen.
     */
    private fun reportTamperToAdmin() {
        val appContext = applicationContext
        lifecycleScope.launch(Dispatchers.IO) {
            runCatching {
                val diagnosis = AppIntegrity.diagnose(appContext) ?: return@runCatching
                DeviceControl.reportTamper(DeviceIdentity.uid(appContext), diagnosis)
            }
        }
    }
}

@Composable
private fun XenoraRoot(
    viewModel: XenoraViewModel,
    onCloseApp: () -> Unit,
) {
    val context = LocalContext.current
    val permissionLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.RequestPermission(),
    ) {
        viewModel.refreshStorageAndWorkspace()
    }
    val requestStorage: () -> Unit = {
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) {
            val direct = runCatching {
                context.startActivity(
                    Intent(
                        Settings.ACTION_MANAGE_APP_ALL_FILES_ACCESS_PERMISSION,
                        Uri.parse("package:${context.packageName}"),
                    )
                )
            }.isSuccess
            if (!direct) {
                runCatching {
                    context.startActivity(Intent(Settings.ACTION_MANAGE_ALL_FILES_ACCESS_PERMISSION))
                }.onFailure {
                    viewModel.notify("Cannot open storage access settings on this device.")
                }
            }
        } else {
            permissionLauncher.launch(Manifest.permission.WRITE_EXTERNAL_STORAGE)
        }
    }

    val lifecycleOwner = LocalLifecycleOwner.current
    LaunchedEffect(lifecycleOwner) {
        lifecycleOwner.repeatOnLifecycle(Lifecycle.State.RESUMED) {
            while (true) {
                viewModel.refreshDeviceStatus()
                delay(60_000L)
            }
        }
    }

    when {
        viewModel.deviceBlocked -> DeviceBlockedScreen(
            uid = viewModel.deviceUid,
            blockedUntil = viewModel.deviceBlockedUntil,
            onClose = onCloseApp,
        )
        viewModel.deviceMaintenance -> DeviceMaintenanceScreen(
            message = viewModel.maintenanceMessage,
            onClose = onCloseApp,
        )
        !viewModel.storageGranted -> StorageAccessScreen(
            viewModel = viewModel,
            onRequestStorage = requestStorage,
        )
        else -> XenoraMainContent(viewModel = viewModel)
    }
}

@Composable
private fun XenoraMainContent(viewModel: XenoraViewModel) {
    val context = LocalContext.current
    var pendingImportFolder by remember { mutableStateOf<String?>(null) }

    val importLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.OpenMultipleDocuments(),
    ) { uris ->
        val folder = pendingImportFolder
        if (folder != null && uris.isNotEmpty()) {
            viewModel.importUris(uris, folder)
        }
    }

    val exportLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.CreateDocument("application/json"),
    ) { uri ->
        if (uri != null) viewModel.exportActivityLog(uri)
    }

    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                viewModel.onAppResumed()
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    XenoraApp(
        viewModel = viewModel,
        onPickFiles = { folder ->
            pendingImportFolder = folder
            // "*/*" lets providers expose .pak / .luac files that are
            // often typed as application/octet-stream. Extension
            // validation happens in WorkspaceRepository.importUri.
            importLauncher.launch(arrayOf("*/*"))
        },
        onExportLog = {
            exportLauncher.launch("xenora-activity-log.json")
        },
        onOpenUrl = { url ->
            runCatching {
                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(url)))
            }.onFailure {
                viewModel.notify("No browser is available to open this link.")
            }
        },
        onShare = { file ->
            val intent = viewModel.buildShareIntent(file)
            if (intent == null) {
                viewModel.notify("Cannot prepare ${file.name} for sharing.")
            } else {
                runCatching { context.startActivity(intent) }.onFailure {
                    viewModel.notify("Nothing is available to share with.")
                }
            }
        },
        onView = { file ->
            val intent = viewModel.buildViewIntent(file)
            if (intent == null) {
                viewModel.notify("Cannot prepare ${file.name} to open.")
            } else {
                runCatching {
                    context.startActivity(Intent.createChooser(intent, "Open ${file.name}"))
                }.onFailure {
                    viewModel.notify("No app can open ${file.name}.")
                }
            }
        },
    )
}
