package com.xenora.tool.ui.screens

import android.os.Build
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ChatBubbleOutline
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Replay
import androidx.compose.material.icons.rounded.Save
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material.icons.rounded.Storage
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xenora.tool.BuildConfig
import com.xenora.tool.core.ActivityEntry
import com.xenora.tool.core.AppLinks
import com.xenora.tool.core.EngineStatus
import com.xenora.tool.core.WorkspacePaths
import com.xenora.tool.ui.XenoraViewModel
import com.xenora.tool.ui.components.BodyText
import com.xenora.tool.ui.components.Hairline
import com.xenora.tool.ui.components.KeyValue
import com.xenora.tool.ui.components.Kicker
import com.xenora.tool.ui.components.ListRow
import com.xenora.tool.ui.components.MonoText
import com.xenora.tool.ui.components.XenoraCard
import com.xenora.tool.ui.components.XenoraDialog
import com.xenora.tool.ui.components.PrimaryButton
import com.xenora.tool.ui.components.ScreenTitle
import com.xenora.tool.ui.components.SecondaryButton
import com.xenora.tool.ui.components.SquareIconButton
import com.xenora.tool.ui.components.StatusPill
import com.xenora.tool.ui.theme.XenoraColors
import com.xenora.tool.util.formatDuration
import com.xenora.tool.util.formatTimestamp

@Composable
fun SettingsScreen(
    viewModel: XenoraViewModel,
    onRequestStorage: () -> Unit,
    onExportLog: () -> Unit,
    onOpenUrl: (String) -> Unit,
    onOpenAbout: () -> Unit,
) {
    var showActivity by remember { mutableStateOf(false) }
    var showWorkspaceControls by remember { mutableStateOf(false) }
    var confirmClear by remember { mutableStateOf(false) }

    Box(Modifier.fillMaxSize()) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .background(XenoraColors.Ink)
                .verticalScroll(rememberScrollState())
                .padding(start = 18.dp, end = 18.dp, top = 14.dp, bottom = 28.dp),
        ) {
            Kicker("Control center")
            Spacer(Modifier.height(6.dp))
            ScreenTitle("Set the guardrails.")
            Spacer(Modifier.height(5.dp))
            BodyText(
                text = "Storage access, workspace tools, diagnostics and app preferences — all in one place.",
                color = XenoraColors.TextSecondary,
                fontSize = 12,
                lineHeight = 17,
            )

            Spacer(Modifier.height(18.dp))
            SectionHeading("Access")
            Spacer(Modifier.height(8.dp))
            AccessCard(viewModel = viewModel, onRequestStorage = onRequestStorage)

            Spacer(Modifier.height(20.dp))
            SectionHeading("Your workspace")
            Spacer(Modifier.height(8.dp))
            XenoraCard(modifier = Modifier.fillMaxWidth(), contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 10.dp, vertical = 6.dp)) {
                ListRow(
                    icon = Icons.Rounded.Storage,
                    title = "Workspace controls",
                    subtitle = "Folder counts, refresh and open the workspace browser",
                    trailing = { Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = XenoraColors.TextTertiary, modifier = Modifier.size(18.dp)) },
                    onClick = { showWorkspaceControls = true },
                )
                Hairline()
                ListRow(
                    icon = Icons.Rounded.FolderOpen,
                    title = "Open XENORA folder",
                    subtitle = viewModel.workspaceRoot?.absolutePath ?: "Preparing workspace…",
                    trailing = { Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = XenoraColors.TextTertiary, modifier = Modifier.size(18.dp)) },
                    onClick = { viewModel.openWorkspaceBrowser("") },
                )
                Hairline()
                ListRow(
                    icon = Icons.Rounded.Tune,
                    title = "Processing preferences",
                    subtitle = "Repack verification, fast levels, Lua mode, scan range, sound",
                    trailing = { Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = XenoraColors.TextTertiary, modifier = Modifier.size(18.dp)) },
                    onClick = { viewModel.showOptionsSheet = true },
                )
            }

            Spacer(Modifier.height(20.dp))
            SectionHeading("Diagnostics")
            Spacer(Modifier.height(8.dp))
            EngineCard(viewModel = viewModel)
            Spacer(Modifier.height(10.dp))
            ActivityCard(
                viewModel = viewModel,
                onView = { showActivity = true },
                onExport = onExportLog,
                onClear = { confirmClear = true },
            )

            Spacer(Modifier.height(20.dp))
            SectionHeading("Release protection")
            Spacer(Modifier.height(8.dp))
            SafeguardsCard()

            Spacer(Modifier.height(20.dp))
            VersionCard(viewModel = viewModel)

            Spacer(Modifier.height(12.dp))
            LinksCard(
                onOpenUrl = onOpenUrl,
                onOpenAbout = onOpenAbout,
                onReplayWelcome = { viewModel.replayWelcome() },
            )
        }
    }

    if (showActivity) {
        ActivityDialog(
            entries = viewModel.activity,
            onDismiss = { showActivity = false },
            onExport = onExportLog,
            onClear = {
                showActivity = false
                confirmClear = true
            },
        )
    }
    if (showWorkspaceControls) {
        WorkspaceControlsDialog(
            viewModel = viewModel,
            onDismiss = { showWorkspaceControls = false },
            onOpenBrowser = {
                showWorkspaceControls = false
                viewModel.openWorkspaceBrowser("")
            },
        )
    }
    if (confirmClear) {
        XenoraDialog(
            kicker = "Activity record",
            title = "Clear the activity record?",
            onDismiss = { confirmClear = false },
            footer = {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    SecondaryButton(
                        text = "Keep record",
                        onClick = { confirmClear = false },
                        modifier = Modifier.weight(1f),
                        compact = true,
                    )
                    PrimaryButton(
                        text = "Clear record",
                        onClick = {
                            confirmClear = false
                            viewModel.clearActivity()
                        },
                        modifier = Modifier.weight(1f),
                        compact = true,
                    )
                }
            },
        ) {
            BodyText(
                text = "This removes all ${viewModel.activity.size} stored activity entries from app-private storage. Files in your XENORA workspace are not affected.",
                color = XenoraColors.TextSecondary,
                fontSize = 12,
                lineHeight = 18,
            )
        }
    }
}

@Composable
private fun SectionHeading(text: String) {
    Text(
        text = text.uppercase(),
        color = XenoraColors.TextTertiary,
        fontSize = 10.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = 1.7.sp,
    )
}

@Composable
private fun AccessCard(viewModel: XenoraViewModel, onRequestStorage: () -> Unit) {
    val ready = viewModel.workspaceRoot != null && !viewModel.usingFallback
    val accent = if (ready) XenoraColors.Success else XenoraColors.Warning
    XenoraCard(modifier = Modifier.fillMaxWidth(), borderColor = accent.copy(alpha = 0.28f)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Kicker("Storage access")
            Spacer(Modifier.weight(1f))
            StatusPill(text = if (ready) "READY" else "NEEDED", color = accent)
        }
        Spacer(Modifier.height(8.dp))
        Text(
            text = if (ready) "/storage/emulated/0/XENORA/" else "Full workspace access needed",
            color = XenoraColors.TextPrimary,
            fontSize = 16.sp,
            fontWeight = FontWeight.Bold,
        )
        Spacer(Modifier.height(5.dp))
        BodyText(
            text = if (ready) {
                "Xenora Tool can read and write the six workspace folders directly in shared storage."
            } else {
                "Grant All files access so the six folders live at /storage/emulated/0/XENORA/. Until then the app uses its private fallback folder with the same layout."
            },
            color = XenoraColors.TextSecondary,
            fontSize = 12,
            lineHeight = 17,
        )
        Spacer(Modifier.height(10.dp))
        MonoText(
            text = viewModel.workspaceRoot?.absolutePath ?: "Preparing workspace…",
            color = XenoraColors.CyanSoft,
            fontSize = 10,
            maxLines = 3,
        )
        if (!ready && viewModel.usingFallback) {
            Spacer(Modifier.height(4.dp))
            BodyText(
                text = "Active root is the app fallback. Files there are removed when the app is uninstalled.",
                color = XenoraColors.Warning,
                fontSize = 11,
                lineHeight = 15,
            )
        }
        Spacer(Modifier.height(12.dp))
        SecondaryButton(
            text = "Review storage access",
            onClick = onRequestStorage,
            modifier = Modifier.fillMaxWidth(),
            icon = Icons.Rounded.Shield,
            compact = true,
        )
    }
}

@Composable
private fun EngineCard(viewModel: XenoraViewModel) {
    XenoraCard(modifier = Modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Kicker("Native engine")
                Spacer(Modifier.height(4.dp))
                Text("xenora-engine", color = XenoraColors.TextPrimary, fontSize = 16.sp, fontWeight = FontWeight.Bold)
            }
            when (val status = viewModel.engineStatus) {
                is EngineStatus.Ready -> StatusPill("READY", XenoraColors.Success)
                is EngineStatus.Checking -> Row(verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(modifier = Modifier.size(13.dp), color = XenoraColors.Cyan, strokeWidth = 2.dp)
                    Spacer(Modifier.width(6.dp))
                    MonoText("CHECKING", color = XenoraColors.TextSecondary, fontSize = 10)
                }
                is EngineStatus.Unavailable -> StatusPill("UNAVAILABLE", XenoraColors.Danger)
            }
        }
        Spacer(Modifier.height(10.dp))
        when (val status = viewModel.engineStatus) {
            is EngineStatus.Ready -> {
                KeyValue("Engine version", status.version.version)
                KeyValue("Lua compiler", status.version.lua)
                KeyValue("Device ABIs", Build.SUPPORTED_ABIS.joinToString(", "))
                KeyValue("Workspace root", if (viewModel.usingFallback) "App fallback" else "Shared storage")
            }
            is EngineStatus.Checking -> {
                BodyText("Running the bundled engine's version check…", fontSize = 12)
            }
            is EngineStatus.Unavailable -> {
                BodyText(
                    text = status.message,
                    color = XenoraColors.Danger,
                    fontSize = 12,
                    lineHeight = 17,
                )
                Spacer(Modifier.height(6.dp))
                BodyText(
                    text = "Build the native engine with scripts/build-engine.sh (or the GitHub Actions workflow) so libxenora_engine.so is packaged in the APK.",
                    color = XenoraColors.TextSecondary,
                    fontSize = 11,
                    lineHeight = 16,
                )
            }
        }
        Spacer(Modifier.height(10.dp))
        SecondaryButton(
            text = "Re-check engine",
            onClick = { viewModel.refreshEngine() },
            icon = Icons.Rounded.Refresh,
            compact = true,
        )
    }
}

@Composable
private fun ActivityCard(
    viewModel: XenoraViewModel,
    onView: () -> Unit,
    onExport: () -> Unit,
    onClear: () -> Unit,
) {
    val activity = viewModel.activity
    XenoraCard(modifier = Modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Kicker("Activity record")
            Spacer(Modifier.weight(1f))
            MonoText("${activity.size} / 200", color = XenoraColors.TextSecondary, fontSize = 10, fontWeight = FontWeight.Bold)
        }
        Spacer(Modifier.height(8.dp))
        Text("Recent results, stored locally.", color = XenoraColors.TextPrimary, fontSize = 16.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(5.dp))
        val latest = activity.firstOrNull()
        BodyText(
            text = if (latest == null) {
                "No tasks recorded yet. Run any Studio task and its real outcome will appear here."
            } else {
                "Latest: ${latest.title} · ${formatTimestamp(latest.timestamp)}"
            },
            color = XenoraColors.TextSecondary,
            fontSize = 12,
            lineHeight = 17,
        )
        Spacer(Modifier.height(12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SecondaryButton(
                text = "View record",
                onClick = onView,
                modifier = Modifier.weight(1f),
                icon = Icons.Rounded.Schedule,
                compact = true,
            )
            SecondaryButton(
                text = "Export activity log",
                onClick = onExport,
                modifier = Modifier.weight(1.25f),
                icon = Icons.Rounded.Save,
                compact = true,
            )
        }
        if (activity.isNotEmpty()) {
            Spacer(Modifier.height(8.dp))
            SecondaryButton(
                text = "Clear log",
                onClick = onClear,
                modifier = Modifier.fillMaxWidth(),
                contentColor = XenoraColors.Danger,
                compact = true,
            )
        }
    }
}

@Composable
private fun SafeguardsCard() {
    val bullets = listOf(
        "On-device engine — the app declares no INTERNET permission.",
        "PAK_ORIGINAL is never overwritten; repacks only write into RESULT_PAK.",
        "Repack verification is on by default and deletes output archives that fail checks.",
        "Workspace operations are confined to the XENORA root and its six built-in folders.",
        "Compiled Lua runs nowhere inside the app; bytecode is produced by a sandboxed compiler shim.",
    )
    XenoraCard(modifier = Modifier.fillMaxWidth()) {
        Kicker("Release protection")
        Spacer(Modifier.height(5.dp))
        Text("Built with safeguards.", color = XenoraColors.TextPrimary, fontSize = 17.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(10.dp))
        bullets.forEachIndexed { index, bullet ->
            if (index > 0) Spacer(Modifier.height(8.dp))
            Row(verticalAlignment = Alignment.Top) {
                Icon(
                    Icons.Rounded.CheckCircle,
                    contentDescription = null,
                    tint = XenoraColors.Success,
                    modifier = Modifier.padding(top = 1.dp).size(14.dp),
                )
                Spacer(Modifier.width(8.dp))
                Text(bullet, color = XenoraColors.TextSecondary, fontSize = 12.sp, lineHeight = 17.sp, modifier = Modifier.weight(1f))
            }
        }
    }
}

@Composable
private fun VersionCard(viewModel: XenoraViewModel) {
    XenoraCard(modifier = Modifier.fillMaxWidth(), selected = true) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Kicker("Version")
                Spacer(Modifier.height(4.dp))
                Text("Version ${BuildConfig.VERSION_NAME}", color = XenoraColors.TextPrimary, fontSize = 19.sp, fontWeight = FontWeight.Bold)
                Spacer(Modifier.height(3.dp))
                BodyText("Xenora Tool · native PAK & Lua workspace", color = XenoraColors.TextSecondary, fontSize = 12)
            }
            Box(
                modifier = Modifier
                    .size(42.dp)
                    .clip(RoundedCornerShape(14.dp))
                    .background(XenoraColors.Cyan.copy(alpha = 0.10f))
                    .border(1.dp, XenoraColors.Cyan.copy(alpha = 0.3f), RoundedCornerShape(14.dp)),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = BuildConfig.VERSION_NAME,
                    color = XenoraColors.Cyan,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Bold,
                )
            }
        }
        Spacer(Modifier.height(10.dp))
        KeyValue("Application ID", BuildConfig.APPLICATION_ID)
        KeyValue("Version code", BuildConfig.VERSION_CODE.toString())
        KeyValue(
            label = "Engine",
            value = (viewModel.engineStatus as? EngineStatus.Ready)?.version?.let { "xenora-engine ${it.version}" } ?: "not ready",
        )
    }
}

@Composable
private fun LinksCard(
    onOpenUrl: (String) -> Unit,
    onOpenAbout: () -> Unit,
    onReplayWelcome: () -> Unit,
) {
    XenoraCard(modifier = Modifier.fillMaxWidth()) {
        Kicker("About & community")
        Spacer(Modifier.height(5.dp))
        Text("Xenora links.", color = XenoraColors.TextPrimary, fontSize = 17.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(5.dp))
        BodyText(
            text = "Connect with the owner and community, or open About to see the feature list for this release.",
            color = XenoraColors.TextSecondary,
            fontSize = 12,
            lineHeight = 17,
        )
        Spacer(Modifier.height(12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            SettingsLinkPill("Owner", Icons.Rounded.Person) { onOpenUrl(AppLinks.OWNER_URL) }
            SettingsLinkPill("Community", Icons.Rounded.ChatBubbleOutline) { onOpenUrl(AppLinks.COMMUNITY_URL) }
            SettingsLinkPill("About", Icons.Rounded.Info) { onOpenAbout() }
        }
        Spacer(Modifier.height(12.dp))
        SecondaryButton(
            text = "Replay welcome",
            onClick = onReplayWelcome,
            icon = Icons.Rounded.Replay,
            compact = true,
        )
    }
}

@Composable
private fun SettingsLinkPill(label: String, icon: ImageVector, onClick: () -> Unit) {
    val shape = RoundedCornerShape(50)
    Row(
        modifier = Modifier
            .clip(shape)
            .background(XenoraColors.SurfaceRaised)
            .border(1.dp, XenoraColors.Border, shape)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(icon, contentDescription = null, tint = XenoraColors.Cyan, modifier = Modifier.size(13.dp))
        Spacer(Modifier.width(5.dp))
        Text(label, color = XenoraColors.TextPrimary, fontSize = 11.sp, fontWeight = FontWeight.SemiBold)
    }
}

@Composable
private fun ActivityDialog(
    entries: List<ActivityEntry>,
    onDismiss: () -> Unit,
    onExport: () -> Unit,
    onClear: () -> Unit,
) {
    XenoraDialog(
        kicker = "Diagnostics",
        title = "Activity record",
        onDismiss = onDismiss,
        footer = {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (entries.isNotEmpty()) {
                    SecondaryButton(
                        text = "Clear log",
                        onClick = onClear,
                        modifier = Modifier.weight(1f),
                        contentColor = XenoraColors.Danger,
                        compact = true,
                    )
                }
                PrimaryButton(
                    text = "Close",
                    onClick = onDismiss,
                    modifier = Modifier.weight(1f),
                    compact = true,
                )
            }
        },
    ) {
        if (entries.isEmpty()) {
            BodyText(
                text = "No tasks have been recorded yet. Each completed, partial, failed or cancelled Studio task is stored here with its real duration and output path.",
                color = XenoraColors.TextSecondary,
                fontSize = 12,
                lineHeight = 18,
            )
        } else {
            BodyText(
                text = "${entries.size} stored entr${if (entries.size == 1) "y" else "ies"} · newest first · exported via system document picker",
                color = XenoraColors.TextTertiary,
                fontSize = 11,
                lineHeight = 16,
            )
            Spacer(Modifier.height(8.dp))
            entries.take(50).forEach { entry ->
                ActivityEntryRow(entry)
                Spacer(Modifier.height(7.dp))
            }
            if (entries.size > 50) {
                BodyText(
                    text = "Showing the latest 50 entries. Export the activity log to get all ${entries.size}.",
                    color = XenoraColors.Warning,
                    fontSize = 11,
                    lineHeight = 16,
                )
            }
            Spacer(Modifier.height(4.dp))
            SecondaryButton(
                text = "Export activity log",
                onClick = onExport,
                icon = Icons.Rounded.Save,
                compact = true,
            )
        }
    }
}

@Composable
private fun ActivityEntryRow(entry: ActivityEntry) {
    val accent = if (entry.success) XenoraColors.Success else XenoraColors.Warning
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(14.dp))
            .background(XenoraColors.SurfaceRaised)
            .border(1.dp, XenoraColors.BorderSoft, RoundedCornerShape(14.dp))
            .padding(11.dp),
    ) {
        Row(verticalAlignment = Alignment.Top) {
            Icon(
                imageVector = if (entry.success) Icons.Rounded.CheckCircle else Icons.Rounded.ErrorOutline,
                contentDescription = null,
                tint = accent,
                modifier = Modifier.padding(top = 1.dp).size(15.dp),
            )
            Spacer(Modifier.width(8.dp))
            Column(Modifier.weight(1f)) {
                Text(entry.title, color = XenoraColors.TextPrimary, fontSize = 12.sp, fontWeight = FontWeight.SemiBold, lineHeight = 16.sp)
                Spacer(Modifier.height(2.dp))
                MonoText(
                    text = "${entry.task} · ${formatTimestamp(entry.timestamp)}" + if (entry.durationMs > 0) " · ${formatDuration(entry.durationMs)}" else "",
                    color = XenoraColors.TextSecondary,
                    fontSize = 9,
                    maxLines = 2,
                )
            }
        }
        if (entry.detail.isNotBlank()) {
            Spacer(Modifier.height(6.dp))
            Text(entry.detail, color = XenoraColors.TextSecondary, fontSize = 11.sp, lineHeight = 16.sp)
        }
        if (!entry.output.isNullOrBlank()) {
            Spacer(Modifier.height(4.dp))
            MonoText(entry.output, color = XenoraColors.TextTertiary, fontSize = 9, maxLines = 2)
        }
    }
}

@Composable
private fun WorkspaceControlsDialog(
    viewModel: XenoraViewModel,
    onDismiss: () -> Unit,
    onOpenBrowser: () -> Unit,
) {
    val counts = viewModel.counts
    val rows = listOf(
        Triple(WorkspacePaths.PAK_ORIGINAL, "original .pak archives", counts.pakOriginals),
        Triple(WorkspacePaths.PAK_UNPACK, "unpacked PAK folders + manifests", counts.unpackedPaks),
        Triple(WorkspacePaths.LUA_ORIGINAL, ".lua / .luac inputs", counts.luaOriginal),
        Triple(WorkspacePaths.LUA_UNPACK, "readable Lua sources", counts.luaSources),
        Triple(WorkspacePaths.EDITTED, "compiled / edited files", counts.editedFiles),
        Triple(WorkspacePaths.RESULT_PAK, "repacked archives", counts.results),
    )
    XenoraDialog(
        kicker = "Your workspace",
        title = "Workspace controls",
        onDismiss = onDismiss,
        footer = {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                SecondaryButton(
                    text = "Refresh",
                    onClick = { viewModel.refreshWorkspace() },
                    modifier = Modifier.weight(1f),
                    icon = Icons.Rounded.Refresh,
                    compact = true,
                )
                PrimaryButton(
                    text = "Open browser",
                    onClick = onOpenBrowser,
                    modifier = Modifier.weight(1.15f),
                    icon = Icons.Rounded.FolderOpen,
                    compact = true,
                )
            }
        },
    ) {
        MonoText(
            text = viewModel.workspaceRoot?.absolutePath ?: "Preparing workspace…",
            color = XenoraColors.CyanSoft,
            fontSize = 10,
            maxLines = 3,
        )
        Spacer(Modifier.height(10.dp))
        rows.forEachIndexed { index, (folder, description, count) ->
            if (index > 0) Spacer(Modifier.height(7.dp))
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(12.dp))
                    .background(XenoraColors.SurfaceRaised)
                    .border(1.dp, XenoraColors.BorderSoft, RoundedCornerShape(12.dp))
                    .clickable {
                        onDismiss()
                        viewModel.openWorkspaceBrowser(folder)
                    }
                    .padding(horizontal = 10.dp, vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column(Modifier.weight(1f)) {
                    MonoText(folder, color = XenoraColors.TextPrimary, fontSize = 10, fontWeight = FontWeight.Bold)
                    Spacer(Modifier.height(2.dp))
                    Text(description, color = XenoraColors.TextSecondary, fontSize = 10.sp)
                }
                Text(
                    text = count.toString(),
                    color = XenoraColors.Cyan,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 13.sp,
                    fontWeight = FontWeight.Bold,
                )
                Spacer(Modifier.width(4.dp))
                Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = XenoraColors.TextTertiary, modifier = Modifier.size(16.dp))
            }
        }
        Spacer(Modifier.height(10.dp))
        BodyText(
            text = "Built-in folders cannot be deleted. The engine only writes inside the active workspace root; files and subfolders you add can be removed from the browser.",
            color = XenoraColors.TextTertiary,
            fontSize = 11,
            lineHeight = 16,
        )
    }
}
