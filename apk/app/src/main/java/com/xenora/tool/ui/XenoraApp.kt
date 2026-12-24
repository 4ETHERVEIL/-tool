package com.xenora.tool.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xenora.tool.core.MainTab
import com.xenora.tool.core.UpdatePhase
import com.xenora.tool.ui.components.AboutDialog
import com.xenora.tool.ui.components.AnnouncementDialog
import com.xenora.tool.ui.components.XenoraBottomBar
import com.xenora.tool.ui.components.XenoraHeader
import com.xenora.tool.ui.components.OptionsDialog
import com.xenora.tool.ui.components.UpdateDialog
import com.xenora.tool.ui.components.WelcomeDialog
import com.xenora.tool.ui.screens.FileOverlay
import com.xenora.tool.ui.screens.FilesScreen
import com.xenora.tool.ui.screens.SettingsScreen
import com.xenora.tool.ui.screens.StudioScreen
import com.xenora.tool.ui.screens.WorkspaceBrowserScreen
import com.xenora.tool.ui.theme.XenoraColors
import kotlinx.coroutines.delay
import java.io.File

@Composable
fun XenoraApp(
    viewModel: XenoraViewModel,
    onPickFiles: (String) -> Unit,
    onExportLog: () -> Unit,
    onOpenUrl: (String) -> Unit,
    onShare: (File) -> Unit,
    onView: (File) -> Unit,
) {
    var previewFile by remember { mutableStateOf<File?>(null) }
    var showAbout by remember { mutableStateOf(false) }

    Box(Modifier.fillMaxSize().background(XenoraColors.Ink)) {
        if (viewModel.showWorkspaceBrowser) {
            WorkspaceBrowserScreen(
                viewModel = viewModel,
                onBack = { viewModel.closeWorkspaceBrowser() },
                onOpenFile = { previewFile = it },
            )
            BackHandler { viewModel.closeWorkspaceBrowser() }
        } else {
            Column(Modifier.fillMaxSize().background(XenoraColors.Ink)) {
                XenoraHeader(viewModel = viewModel)
                Box(Modifier.fillMaxWidth().weight(1f)) {
                    when (viewModel.activeTab) {
                        MainTab.STUDIO -> StudioScreen(
                            viewModel = viewModel,
                            onImport = onPickFiles,
                            onOpenBrowser = { path -> viewModel.openWorkspaceBrowser(path) },
                            onOpenUrl = onOpenUrl,
                            onOpenAbout = { showAbout = true },
                        )
                        MainTab.FILES -> FilesScreen(
                            viewModel = viewModel,
                            onImport = onPickFiles,
                            onOpenBrowser = { path -> viewModel.openWorkspaceBrowser(path) },
                            onOpenFile = { previewFile = it },
                        )
                        MainTab.SETTINGS -> SettingsScreen(
                            viewModel = viewModel,
                            onExportLog = onExportLog,
                            onOpenUrl = onOpenUrl,
                            onOpenAbout = { showAbout = true },
                        )
                    }
                }
                XenoraBottomBar(
                    selected = viewModel.activeTab,
                    onSelect = viewModel::selectTab,
                )
            }
        }

        // Transient message (import results, save/delete errors, storage changes)
        val toast = viewModel.toastMessage
        if (toast != null) {
            LaunchedEffect(toast) {
                delay(2800)
                if (viewModel.toastMessage == toast) viewModel.clearToast()
            }
            Box(
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .fillMaxWidth()
                    .navigationBarsPadding()
                    .padding(horizontal = 18.dp)
                    .padding(bottom = if (viewModel.showWorkspaceBrowser) 18.dp else 86.dp),
            ) {
                val shape = RoundedCornerShape(16.dp)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(shape)
                        .background(XenoraColors.SurfaceHigh)
                        .border(1.dp, XenoraColors.Cyan.copy(alpha = 0.3f), shape)
                        .clickable { viewModel.clearToast() }
                        .padding(horizontal = 14.dp, vertical = 11.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        Icons.Rounded.Info,
                        contentDescription = null,
                        tint = XenoraColors.Cyan,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(Modifier.width(9.dp))
                    Text(
                        text = toast,
                        color = XenoraColors.TextPrimary,
                        fontSize = 12.sp,
                        lineHeight = 17.sp,
                        fontWeight = FontWeight.Medium,
                        modifier = Modifier.weight(1f),
                    )
                }
            }
        }

        // Full-screen file viewer / editor sits above all tabs and the browser.
        previewFile?.let { file ->
            FileOverlay(
                viewModel = viewModel,
                file = file,
                onClose = { previewFile = null },
                onShare = onShare,
                onView = onView,
            )
        }
    }

    if (viewModel.showWelcome) {
        WelcomeDialog(onDismiss = viewModel::dismissWelcome)
    }
    val updateInfo = viewModel.updateInfo
    val updateDialogVisible = !viewModel.showWelcome && !showAbout && !viewModel.showOptionsSheet &&
        updateInfo != null &&
        !viewModel.updateDialogDismissed &&
        viewModel.updatePhase != UpdatePhase.IDLE &&
        viewModel.updatePhase != UpdatePhase.CHECKING
    if (updateDialogVisible) {
        UpdateDialog(viewModel = viewModel)
    }
    if (viewModel.showOptionsSheet) {
        OptionsDialog(viewModel = viewModel, onDismiss = { viewModel.showOptionsSheet = false })
    }
    if (showAbout) {
        AboutDialog(onDismiss = { showAbout = false })
    }
    val announcement = viewModel.announcement
    if (!viewModel.deviceBlocked && !viewModel.deviceMaintenance && announcement != null &&
        !viewModel.showWelcome && !showAbout && !viewModel.showOptionsSheet &&
        !updateDialogVisible
    ) {
        AnnouncementDialog(
            announcement = announcement,
            onDismiss = viewModel::dismissAnnouncement,
        )
    }
}
