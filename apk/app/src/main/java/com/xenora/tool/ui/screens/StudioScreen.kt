package com.xenora.tool.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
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
import androidx.compose.material.icons.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.ChatBubbleOutline
import androidx.compose.material.icons.rounded.Check
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.DataObject
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Info
import androidx.compose.material.icons.rounded.Inventory2
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Schedule
import androidx.compose.material.icons.rounded.Stop
import androidx.compose.material.icons.rounded.Storage
import androidx.compose.material.icons.rounded.Tune
import androidx.compose.material.icons.rounded.Unarchive
import androidx.compose.material.icons.rounded.UploadFile
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xenora.tool.core.AppLinks
import com.xenora.tool.core.EngineStatus
import com.xenora.tool.core.TaskPhase
import com.xenora.tool.core.TaskRunState
import com.xenora.tool.core.TaskType
import com.xenora.tool.core.ToolGroup
import com.xenora.tool.core.WorkspacePaths
import com.xenora.tool.ui.XenoraViewModel
import com.xenora.tool.ui.components.BodyText
import com.xenora.tool.ui.components.ChoiceChip
import com.xenora.tool.ui.components.KeyValue
import com.xenora.tool.ui.components.Kicker
import com.xenora.tool.ui.components.MonoText
import com.xenora.tool.ui.components.XenoraCard
import com.xenora.tool.ui.components.XenoraSwitchRow
import com.xenora.tool.ui.components.PrimaryButton
import com.xenora.tool.ui.components.ScreenTitle
import com.xenora.tool.ui.components.SecondaryButton
import com.xenora.tool.ui.components.SquareIconButton
import com.xenora.tool.ui.theme.XenoraColors
import com.xenora.tool.util.formatDuration
import com.xenora.tool.util.formatTimestamp
import com.xenora.tool.util.shortPath

@Composable
fun StudioScreen(
    viewModel: XenoraViewModel,
    onImport: (String) -> Unit,
    onOpenBrowser: (String) -> Unit,
    onOpenUrl: (String) -> Unit,
    onOpenAbout: () -> Unit,
) {
    val group = viewModel.studioGroup
    if (group == null) {
        ToolChooserScreen(
            viewModel = viewModel,
            onOpenBrowser = onOpenBrowser,
            onOpenUrl = onOpenUrl,
            onOpenAbout = onOpenAbout,
        )
    } else {
        ToolWorkspaceScreen(
            viewModel = viewModel,
            group = group,
            onImport = onImport,
            onOpenBrowser = onOpenBrowser,
        )
        BackHandler { viewModel.closeToolGroup() }
    }
}

/** Studio start screen: video banner, PAK/Lua tools, workspace snapshot and community. */
@Composable
private fun ToolChooserScreen(
    viewModel: XenoraViewModel,
    onOpenBrowser: (String) -> Unit,
    onOpenUrl: (String) -> Unit,
    onOpenAbout: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(XenoraColors.Ink)
            .verticalScroll(rememberScrollState())
            .padding(start = 18.dp, end = 18.dp, top = 14.dp, bottom = 26.dp),
    ) {
        StudioBannerVideo()
        Spacer(Modifier.height(18.dp))

        Row(verticalAlignment = Alignment.Top) {
            Column(Modifier.weight(1f)) {
                Kicker("Choose a tool")
                Spacer(Modifier.height(6.dp))
                ScreenTitle("What do you need to do?")
            }
            Spacer(Modifier.width(10.dp))
            SecondaryButton(
                text = "Options",
                onClick = { viewModel.showOptionsSheet = true },
                icon = Icons.Rounded.Tune,
                compact = true,
            )
        }
        Spacer(Modifier.height(16.dp))

        Row(
            modifier = Modifier.fillMaxWidth().height(IntrinsicSize.Min),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            ToolGroup.entries.forEach { toolGroup ->
                ToolGroupCard(
                    group = toolGroup,
                    onClick = { viewModel.openToolGroup(toolGroup) },
                    modifier = Modifier.weight(1f).fillMaxHeight(),
                )
            }
        }

        Spacer(Modifier.height(20.dp))
        WorkspaceSnapshotCard(viewModel = viewModel, onOpenBrowser = onOpenBrowser)
        Spacer(Modifier.height(20.dp))
        CommunityCard(onOpenUrl = onOpenUrl, onOpenAbout = onOpenAbout)
    }
}

/** Dedicated view for one tool. Its task cards and task runner follow the selected tool. */
@Composable
private fun ToolWorkspaceScreen(
    viewModel: XenoraViewModel,
    group: ToolGroup,
    onImport: (String) -> Unit,
    onOpenBrowser: (String) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(XenoraColors.Ink)
            .verticalScroll(rememberScrollState())
            .padding(start = 18.dp, end = 18.dp, top = 14.dp, bottom = 26.dp),
    ) {
        Row(verticalAlignment = Alignment.Top) {
            SquareIconButton(
                icon = Icons.Rounded.ArrowBack,
                contentDescription = "Back to tools",
                onClick = viewModel::closeToolGroup,
                size = 40,
            )
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Kicker(group.subtitle)
                Spacer(Modifier.height(5.dp))
                ScreenTitle(group.label)
            }
            Spacer(Modifier.width(10.dp))
            SecondaryButton(
                text = "Options",
                onClick = { viewModel.showOptionsSheet = true },
                icon = Icons.Rounded.Tune,
                compact = true,
            )
        }
        Spacer(Modifier.height(16.dp))

        Row(
            modifier = Modifier.fillMaxWidth().height(IntrinsicSize.Min),
            horizontalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            group.tasks.forEach { task ->
                TaskPickCard(
                    task = task,
                    selected = viewModel.activeTask == task,
                    onClick = { viewModel.selectTask(task) },
                    modifier = Modifier.weight(1f).fillMaxHeight(),
                )
            }
        }

        Spacer(Modifier.height(16.dp))

        val runningElsewhere = viewModel.taskState.phase == TaskPhase.RUNNING &&
            viewModel.taskState.task != null && viewModel.taskState.task != viewModel.activeTask
        if (runningElsewhere) {
            val runningTask = viewModel.taskState.task ?: viewModel.activeTask
            XenoraCard(
                modifier = Modifier.fillMaxWidth(),
                borderColor = XenoraColors.Warning.copy(alpha = 0.5f),
                backgroundColor = XenoraColors.Surface,
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(16.dp),
                        color = XenoraColors.Warning,
                        strokeWidth = 2.dp,
                    )
                    Spacer(Modifier.width(10.dp))
                    Column(Modifier.weight(1f)) {
                        Text(
                            text = "${runningTask.title} is still running",
                            color = XenoraColors.TextPrimary,
                            fontSize = 13.sp,
                            fontWeight = FontWeight.SemiBold,
                        )
                        Text(
                            text = "Wait for it to finish or cancel it before starting another task.",
                            color = XenoraColors.TextSecondary,
                            fontSize = 11.sp,
                            lineHeight = 15.sp,
                        )
                    }
                    Spacer(Modifier.width(8.dp))
                    SecondaryButton(
                        text = "View",
                        onClick = { viewModel.openTask(runningTask) },
                        compact = true,
                    )
                }
            }
            Spacer(Modifier.height(12.dp))
        }

        ActiveTaskCard(viewModel = viewModel, onImport = onImport, onOpenBrowser = onOpenBrowser)
        Spacer(Modifier.height(12.dp))
        ActiveTaskPanel(viewModel = viewModel, onOpenBrowser = onOpenBrowser)
        Spacer(Modifier.height(20.dp))

        GuidedStepsCard(viewModel = viewModel)
        Spacer(Modifier.height(20.dp))

        WorkspaceSnapshotCard(viewModel = viewModel, onOpenBrowser = onOpenBrowser)
    }
}

@Composable
private fun ToolGroupCard(
    group: ToolGroup,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    XenoraCard(
        modifier = modifier,
        onClick = onClick,
        contentPadding = PaddingValues(14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Box(
                modifier = Modifier
                    .size(30.dp)
                    .clip(RoundedCornerShape(10.dp))
                    .background(XenoraColors.Cyan.copy(alpha = 0.12f)),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = if (group == ToolGroup.PAK) Icons.Rounded.Storage else Icons.Rounded.DataObject,
                    contentDescription = null,
                    tint = XenoraColors.Cyan,
                    modifier = Modifier.size(16.dp),
                )
            }
            Spacer(Modifier.weight(1f))
            Icon(
                Icons.Rounded.ChevronRight,
                contentDescription = null,
                tint = XenoraColors.TextTertiary,
                modifier = Modifier.size(18.dp),
            )
        }
        Spacer(Modifier.height(10.dp))
        Text(
            text = group.label,
            color = XenoraColors.TextPrimary,
            fontSize = 15.sp,
            fontWeight = FontWeight.Bold,
        )
        Spacer(Modifier.height(3.dp))
        Text(
            text = group.subtitle,
            color = XenoraColors.TextSecondary,
            fontSize = 11.sp,
            lineHeight = 15.sp,
        )
    }
}

@Composable
private fun taskIcon(task: TaskType): ImageVector = when (task) {
    TaskType.UNPACK -> Icons.Rounded.Unarchive
    TaskType.REPACK -> Icons.Rounded.Inventory2
    TaskType.DECOMPILE -> Icons.Rounded.DataObject
    TaskType.COMPILE -> Icons.Rounded.Build
}

@Composable
private fun TaskPickCard(
    task: TaskType,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    XenoraCard(
        modifier = modifier,
        onClick = onClick,
        selected = selected,
        contentPadding = PaddingValues(14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            MonoText(
                text = task.number,
                color = if (selected) XenoraColors.Cyan else XenoraColors.TextTertiary,
                fontSize = 11,
                fontWeight = FontWeight.Bold,
            )
            Spacer(Modifier.weight(1f))
            Box(
                modifier = Modifier
                    .size(28.dp)
                    .clip(RoundedCornerShape(9.dp))
                    .background(if (selected) XenoraColors.Cyan.copy(alpha = 0.12f) else XenoraColors.SurfaceRaised),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = taskIcon(task),
                    contentDescription = null,
                    tint = if (selected) XenoraColors.Cyan else XenoraColors.TextSecondary,
                    modifier = Modifier.size(15.dp),
                )
            }
        }
        Spacer(Modifier.height(12.dp))
        Text(
            text = task.title,
            color = XenoraColors.TextPrimary,
            fontSize = 15.sp,
            fontWeight = FontWeight.Bold,
            lineHeight = 19.sp,
        )
        Spacer(Modifier.height(4.dp))
        Text(
            text = task.subtitle,
            color = if (selected) XenoraColors.CyanSoft else XenoraColors.TextSecondary,
            fontSize = 11.sp,
            lineHeight = 15.sp,
            maxLines = 2,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun ActiveTaskCard(
    viewModel: XenoraViewModel,
    onImport: (String) -> Unit,
    onOpenBrowser: (String) -> Unit,
) {
    val task = viewModel.activeTask
    val folder = viewModel.importFolderForTask(task)
    XenoraCard(modifier = Modifier.fillMaxWidth(), selected = true) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Kicker("Active task")
            Spacer(Modifier.weight(1f))
            MonoText(
                text = "${task.number} / 04",
                color = XenoraColors.TextTertiary,
                fontSize = 10,
                fontWeight = FontWeight.Bold,
            )
        }
        Spacer(Modifier.height(8.dp))
        Text(
            text = task.title,
            color = XenoraColors.TextPrimary,
            fontSize = 21.sp,
            fontWeight = FontWeight.Bold,
            lineHeight = 26.sp,
        )
        Spacer(Modifier.height(6.dp))
        BodyText(task.description, color = XenoraColors.TextSecondary, fontSize = 12, lineHeight = 18)
        Spacer(Modifier.height(14.dp))

        PrimaryButton(
            text = viewModel.importLabelForTask(task),
            onClick = { onImport(folder) },
            modifier = Modifier.fillMaxWidth(),
            icon = Icons.Rounded.UploadFile,
            enabled = !viewModel.importInProgress,
        )
        Spacer(Modifier.height(8.dp))
        SecondaryButton(
            text = "Workspace files",
            onClick = { onOpenBrowser(folder) },
            modifier = Modifier.fillMaxWidth(),
            icon = Icons.Rounded.FolderOpen,
        )
        Spacer(Modifier.height(10.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(
                Icons.Rounded.Storage,
                contentDescription = null,
                tint = XenoraColors.TextTertiary,
                modifier = Modifier.size(13.dp),
            )
            Spacer(Modifier.width(6.dp))
            MonoText(
                text = "Import target: $folder",
                color = XenoraColors.TextSecondary,
                fontSize = 10,
            )
        }
        if (viewModel.importInProgress) {
            Spacer(Modifier.height(10.dp))
            Row(verticalAlignment = Alignment.CenterVertically) {
                CircularProgressIndicator(
                    modifier = Modifier.size(14.dp),
                    color = XenoraColors.Cyan,
                    strokeWidth = 2.dp,
                )
                Spacer(Modifier.width(8.dp))
                BodyText(viewModel.importMessage ?: "Importing…", color = XenoraColors.CyanSoft, fontSize = 12)
            }
        }
    }
}

@Composable
private fun ActiveTaskPanel(
    viewModel: XenoraViewModel,
    onOpenBrowser: (String) -> Unit,
) {
    val task = viewModel.activeTask
    val state = viewModel.taskState
    val stateBelongsToTask = state.task == task
    val isRunning = state.phase == TaskPhase.RUNNING && stateBelongsToTask

    XenoraCard(modifier = Modifier.fillMaxWidth()) {
        Kicker("Configure & run")
        Spacer(Modifier.height(10.dp))

        when (task) {
            TaskType.UNPACK -> UnpackConfig(viewModel)
            TaskType.REPACK -> RepackConfig(viewModel)
            TaskType.DECOMPILE -> DecompileConfig(viewModel)
            TaskType.COMPILE -> CompileConfig(viewModel)
        }

        Spacer(Modifier.height(14.dp))

        if (isRunning) {
            RunningBlock(viewModel, state)
        } else {
            val engineReady = viewModel.engineStatus is EngineStatus.Ready
            val canRun = viewModel.canRunTask(task)
            val hint = viewModel.readinessHint(task)
            Row(verticalAlignment = Alignment.Top) {
                Box(
                    Modifier
                        .padding(top = 5.dp)
                        .size(6.dp)
                        .clip(CircleShape)
                        .background(if (canRun) XenoraColors.Success else XenoraColors.Warning)
                )
                Spacer(Modifier.width(8.dp))
                BodyText(
                    text = hint,
                    modifier = Modifier.weight(1f),
                    color = if (canRun) XenoraColors.TextSecondary else XenoraColors.Warning,
                    fontSize = 12,
                    lineHeight = 17,
                )
            }
            Spacer(Modifier.height(12.dp))
            PrimaryButton(
                text = runLabel(task),
                onClick = { viewModel.startTask(task) },
                modifier = Modifier.fillMaxWidth(),
                enabled = canRun && engineReady && state.phase != TaskPhase.RUNNING,
                icon = Icons.Rounded.PlayArrow,
            )
            if (stateBelongsToTask && state.phase != TaskPhase.IDLE) {
                Spacer(Modifier.height(14.dp))
                ResultBlock(viewModel, state, onOpenBrowser)
            }
        }
    }
}

@Composable
private fun RunningBlock(viewModel: XenoraViewModel, state: TaskRunState) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(XenoraColors.SurfaceRaised)
            .border(1.dp, XenoraColors.Border, RoundedCornerShape(16.dp))
            .padding(14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            CircularProgressIndicator(
                modifier = Modifier.size(15.dp),
                color = XenoraColors.Cyan,
                strokeWidth = 2.dp,
            )
            Spacer(Modifier.width(9.dp))
            Text(
                text = state.message.ifEmpty { "Working…" },
                color = XenoraColors.TextPrimary,
                fontSize = 13.sp,
                fontWeight = FontWeight.SemiBold,
                modifier = Modifier.weight(1f),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.height(12.dp))
        val progress = state.progress
        if (progress != null) {
            LinearProgressIndicator(
                progress = { progress.coerceIn(0f, 1f) },
                modifier = Modifier.fillMaxWidth().height(5.dp).clip(RoundedCornerShape(50)),
                color = XenoraColors.Cyan,
                trackColor = XenoraColors.SurfaceHigh,
            )
        } else {
            LinearProgressIndicator(
                modifier = Modifier.fillMaxWidth().height(5.dp).clip(RoundedCornerShape(50)),
                color = XenoraColors.Cyan,
                trackColor = XenoraColors.SurfaceHigh,
            )
        }
        Spacer(Modifier.height(8.dp))
        Row(verticalAlignment = Alignment.CenterVertically) {
            val total = state.progressTotal
            MonoText(
                text = if (total != null && total > 0) {
                    "${state.progressCurrent} / $total" + (progress?.let { " · ${(it * 100).toInt()}%" } ?: "")
                } else {
                    "Preparing…"
                },
                color = XenoraColors.TextSecondary,
                fontSize = 10,
                modifier = Modifier.weight(1f),
            )
            SecondaryButton(
                text = "Cancel",
                onClick = { viewModel.cancelTask() },
                icon = Icons.Rounded.Stop,
                compact = true,
                contentColor = XenoraColors.Danger,
            )
        }
        val lastLog = state.logs.lastOrNull()
        if (!lastLog.isNullOrEmpty()) {
            Spacer(Modifier.height(8.dp))
            MonoText(
                text = lastLog,
                color = XenoraColors.TextTertiary,
                fontSize = 10,
                maxLines = 2,
            )
        }
    }
}

@Composable
private fun ResultBlock(
    viewModel: XenoraViewModel,
    state: TaskRunState,
    onOpenBrowser: (String) -> Unit,
) {
    val accent = when (state.phase) {
        TaskPhase.SUCCESS -> XenoraColors.Success
        TaskPhase.PARTIAL -> XenoraColors.Warning
        TaskPhase.CANCELLED -> XenoraColors.TextSecondary
        else -> XenoraColors.Danger
    }
    val icon = when (state.phase) {
        TaskPhase.SUCCESS -> Icons.Rounded.CheckCircle
        TaskPhase.PARTIAL -> Icons.Rounded.ErrorOutline
        TaskPhase.CANCELLED -> Icons.Rounded.Stop
        else -> Icons.Rounded.ErrorOutline
    }
    val label = when (state.phase) {
        TaskPhase.SUCCESS -> "Completed"
        TaskPhase.PARTIAL -> "Finished with issues"
        TaskPhase.CANCELLED -> "Cancelled"
        else -> "Failed"
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(16.dp))
            .background(accent.copy(alpha = 0.06f))
            .border(1.dp, accent.copy(alpha = 0.28f), RoundedCornerShape(16.dp))
            .padding(14.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Icon(icon, contentDescription = null, tint = accent, modifier = Modifier.size(18.dp))
            Spacer(Modifier.width(8.dp))
            Text(label, color = accent, fontSize = 12.sp, fontWeight = FontWeight.Bold, letterSpacing = 0.4.sp)
            Spacer(Modifier.weight(1f))
            val elapsed = state.result?.long("elapsed_ms") ?: 0L
            if (elapsed > 0) {
                Icon(Icons.Rounded.Schedule, contentDescription = null, tint = XenoraColors.TextTertiary, modifier = Modifier.size(12.dp))
                Spacer(Modifier.width(4.dp))
                MonoText(formatDuration(elapsed), color = XenoraColors.TextSecondary, fontSize = 10)
            }
        }
        Spacer(Modifier.height(8.dp))
        Text(
            text = state.message,
            color = XenoraColors.TextPrimary,
            fontSize = 13.sp,
            lineHeight = 18.sp,
            fontWeight = FontWeight.Medium,
        )

        val result = state.result
        if (result != null) {
            Spacer(Modifier.height(8.dp))
            ResultDetails(result)
        }

        if (state.failures.isNotEmpty()) {
            Spacer(Modifier.height(10.dp))
            Text(
                text = "Issues (${state.failures.size}${if (state.failures.size >= 30) "+" else ""})",
                color = XenoraColors.TextSecondary,
                fontSize = 11.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(Modifier.height(5.dp))
            state.failures.take(4).forEach { failure ->
                Column(Modifier.padding(vertical = 2.dp)) {
                    MonoText(failure.name, color = XenoraColors.TextSecondary, fontSize = 10)
                    Text(
                        text = failure.reason,
                        color = accent.copy(alpha = 0.9f),
                        fontSize = 11.sp,
                        lineHeight = 15.sp,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            if (state.failures.size > 4) {
                Spacer(Modifier.height(3.dp))
                Text("+ ${state.failures.size - 4} more issue(s)", color = XenoraColors.TextTertiary, fontSize = 11.sp)
            }
        }

        if (state.phase == TaskPhase.SUCCESS || state.phase == TaskPhase.PARTIAL) {
            val destination = when (state.task) {
                TaskType.UNPACK -> {
                    val stem = result?.string("pak")?.let { WorkspacePaths.splitExtension(it).first }
                    if (stem.isNullOrEmpty()) WorkspacePaths.PAK_UNPACK else "${WorkspacePaths.PAK_UNPACK}/$stem"
                }
                TaskType.REPACK -> WorkspacePaths.RESULT_PAK
                TaskType.DECOMPILE -> WorkspacePaths.LUA_UNPACK
                TaskType.COMPILE -> WorkspacePaths.EDITTED
                null -> null
            }
            if (destination != null) {
                Spacer(Modifier.height(12.dp))
                SecondaryButton(
                    text = "Browse ${destination.substringAfterLast('/')}",
                    onClick = { onOpenBrowser(destination) },
                    modifier = Modifier.fillMaxWidth(),
                    icon = Icons.Rounded.FolderOpen,
                    compact = true,
                )
            }
        }
    }
}

@Composable
private fun ResultDetails(result: com.xenora.tool.core.EngineResult) {
    val lines = buildList {
        when (result.task) {
            "unpack" -> {
                add("Written" to "${result.long("files_written")} / ${result.long("files_total")}")
                add("Skipped" to result.long("files_skipped").toString())
                add("Failed" to result.long("files_failed").toString())
                result.string("manifest")?.let { add("Manifest" to it.substringAfterLast('/')) }
            }
            "decompile" -> {
                add("Decompiled" to "${result.long("ok")} / ${result.long("total")}")
                add("Recovered" to result.long("recovered").toString())
                add("Plain text" to result.long("plain_text").toString())
                add("Failed" to result.long("failed").toString())
            }
            "compile" -> {
                add("Mode" to (result.string("mode") ?: "pubg"))
                add("Compiled" to "${result.long("ok")} / ${result.long("total")}")
                add("Failed" to result.long("failed").toString())
            }
            "repack" -> {
                add("Patched" to result.long("succeeded").toString())
                add("Failed" to result.long("failed").toString())
                add("Matched" to result.long("matched").toString())
                val verification = result.data.optJSONObject("verification")
                if (verification != null) {
                    add("Verified" to "${verification.optInt("ok")}/${verification.optInt("checked")}")
                } else {
                    add("Verified" to "off")
                }
            }
        }
    }
    if (lines.isEmpty()) return
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(RoundedCornerShape(12.dp))
            .background(XenoraColors.Ink.copy(alpha = 0.45f))
            .padding(horizontal = 10.dp, vertical = 6.dp),
    ) {
        lines.forEach { (label, value) -> KeyValue(label, value) }
    }
}

@Composable
private fun UnpackConfig(viewModel: XenoraViewModel) {
    ConfigLabel("PAK_ORIGINAL")
    if (viewModel.pakOriginals.isEmpty()) {
        ConfigEmpty("No .pak files yet. Import a PAK to start.")
        return
    }
    val selection = viewModel.selectedPakName
    viewModel.pakOriginals.take(6).forEach { entry ->
        SelectableRow(
            title = entry.name,
            subtitle = "${com.xenora.tool.util.formatBytes(entry.size)} · ${formatTimestamp(entry.lastModified)}",
            selected = entry.name == selection,
            onClick = { viewModel.selectPak(entry.name) },
        )
    }
    if (viewModel.pakOriginals.size > 6) {
        Spacer(Modifier.height(4.dp))
        BodyText("+ ${viewModel.pakOriginals.size - 6} more PAK file(s) — use Workspace files to manage them.", fontSize = 11)
    }
    Spacer(Modifier.height(10.dp))
    val stem = selection?.let { WorkspacePaths.splitExtension(it).first }
    KeyValue("Extract to", if (stem != null) "PAK_UNPACK/$stem" else "PAK_UNPACK/<pak>")
    KeyValue("Manifest", "manifest.json (repack index)")
    KeyValue("Helper folder", "Not created")
}

@Composable
private fun RepackConfig(viewModel: XenoraViewModel) {
    ConfigLabel("PAK_UNPACK")
    if (viewModel.unpackedPaks.isEmpty()) {
        ConfigEmpty("No unpacked PAK found. Run Unpack PAK first.")
        return
    }
    val selection = viewModel.selectedUnpackedName
    viewModel.unpackedPaks.take(6).forEach { pak ->
        SelectableRow(
            title = pak.name,
            subtitle = "manifest.json · ${formatTimestamp(pak.lastModified)}",
            selected = pak.name == selection,
            onClick = { viewModel.selectUnpackedPak(pak.name) },
        )
    }
    if (viewModel.unpackedPaks.size > 6) {
        Spacer(Modifier.height(4.dp))
        BodyText("+ ${viewModel.unpackedPaks.size - 6} more unpacked PAK(s).", fontSize = 11)
    }
    Spacer(Modifier.height(10.dp))
    KeyValue(
        label = "Original PAK",
        value = if (viewModel.repackSourceAvailable) "Found in PAK_ORIGINAL" else "Missing from PAK_ORIGINAL",
        valueColor = if (viewModel.repackSourceAvailable) XenoraColors.Success else XenoraColors.Warning,
    )
    KeyValue("Manifest entries", viewModel.selectedUnpackedInfo?.fileCount?.toString() ?: "—")
    KeyValue(
        label = "Matching EDITTED files",
        value = viewModel.matchedEditedCount.toString(),
        valueColor = if (viewModel.matchedEditedCount > 0) XenoraColors.Success else XenoraColors.Warning,
    )
    KeyValue("Output", viewModel.selectedUnpackedName?.let { "RESULT_PAK/$it.pak" } ?: "RESULT_PAK/<name>.pak")
    KeyValue(
        label = "Safety",
        value = buildString {
            append(if (viewModel.prefs.verifyRepack) "Verify on" else "Verify off")
            append(" · ")
            append(if (viewModel.prefs.fastRepack) "Fast levels" else "Full levels")
        },
    )
}

@Composable
private fun DecompileConfig(viewModel: XenoraViewModel) {
    KeyValue("LUA_ORIGINAL chunks", viewModel.counts.luaOriginal.toString())
    KeyValue("PAK_UNPACK chunks", viewModel.counts.luaInPakUnpack.toString())
    KeyValue("Existing LUA_UNPACK .lua", viewModel.counts.luaSources.toString())
    Spacer(Modifier.height(4.dp))
    XenoraSwitchRow(
        title = "Also scan PAK_UNPACK",
        subtitle = "Reads .lua / .luac files under extracted PAKs and mirrors them as PAK_UNPACK/<pak>/…",
        checked = viewModel.prefs.includePakUnpack,
        onCheckedChange = { checked -> viewModel.updatePrefs { it.copy(includePakUnpack = checked) } },
    )
    Spacer(Modifier.height(6.dp))
    KeyValue("Output", "LUA_UNPACK (mirrored, .luac → .lua)")
    KeyValue("Plain Lua source", "Copied unchanged")
}

@Composable
private fun CompileConfig(viewModel: XenoraViewModel) {
    KeyValue("LUA_UNPACK .lua sources", viewModel.counts.luaSources.toString())
    KeyValue("EDITTED files currently", viewModel.counts.editedFiles.toString())
    Spacer(Modifier.height(10.dp))
    ConfigLabel("OUTPUT FORMAT")
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        ChoiceChip(
            text = "PUBG Mobile",
            selected = viewModel.prefs.luaMode == "pubg",
            onClick = { viewModel.updatePrefs { it.copy(luaMode = "pubg") } },
        )
        ChoiceChip(
            text = "Standard Lua 5.3",
            selected = viewModel.prefs.luaMode == "standard",
            onClick = { viewModel.updatePrefs { it.copy(luaMode = "standard") } },
        )
    }
    Spacer(Modifier.height(10.dp))
    if (viewModel.prefs.luaMode == "pubg") {
        BodyText(
            text = "PUBG mode compiles with the stock Lua 5.3.6 compiler, then applies the inverse of the decompiler's transform (opcode rotation, string mask, compact line info). Always test the repacked PAK in-game; a device acceptance guarantee is not possible.",
            color = XenoraColors.TextSecondary,
            fontSize = 11,
            lineHeight = 16,
        )
    } else {
        BodyText(
            text = "Standard mode writes plain Lua 5.3 bytecode. Use it for archives or loaders that expect stock chunks.",
            color = XenoraColors.TextSecondary,
            fontSize = 11,
            lineHeight = 16,
        )
    }
    Spacer(Modifier.height(8.dp))
    KeyValue("Output", "EDITTED (mirrored paths)")
}

@Composable
private fun ConfigLabel(text: String) {
    Text(
        text = text,
        color = XenoraColors.TextTertiary,
        fontSize = 10.sp,
        fontWeight = FontWeight.SemiBold,
        letterSpacing = 1.3.sp,
        modifier = Modifier.padding(bottom = 6.dp),
    )
}

@Composable
private fun ConfigEmpty(text: String) {
    Text(
        text = text,
        color = XenoraColors.TextSecondary,
        fontSize = 12.sp,
        lineHeight = 17.sp,
        modifier = Modifier.padding(vertical = 4.dp),
    )
}

@Composable
private fun SelectableRow(
    title: String,
    subtitle: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val shape = RoundedCornerShape(13.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 3.dp)
            .clip(shape)
            .background(if (selected) XenoraColors.Cyan.copy(alpha = 0.08f) else XenoraColors.SurfaceRaised)
            .border(1.dp, if (selected) XenoraColors.Cyan.copy(alpha = 0.55f) else XenoraColors.Border, shape)
            .clickable(onClick = onClick)
            .padding(horizontal = 11.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(Modifier.weight(1f)) {
            Text(
                text = title,
                color = XenoraColors.TextPrimary,
                fontSize = 12.sp,
                fontWeight = FontWeight.SemiBold,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(2.dp))
            Text(
                text = subtitle,
                color = XenoraColors.TextSecondary,
                fontSize = 10.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        Spacer(Modifier.width(8.dp))
        Box(
            modifier = Modifier
                .size(18.dp)
                .clip(CircleShape)
                .background(if (selected) XenoraColors.Cyan else Color.Transparent)
                .border(1.dp, if (selected) XenoraColors.Cyan else XenoraColors.TextTertiary, CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            if (selected) {
                Icon(Icons.Rounded.Check, contentDescription = null, tint = XenoraColors.Ink, modifier = Modifier.size(12.dp))
            }
        }
    }
}

private fun runLabel(task: TaskType): String = when (task) {
    TaskType.UNPACK -> "Start unpack"
    TaskType.REPACK -> "Start repack"
    TaskType.DECOMPILE -> "Start decompile"
    TaskType.COMPILE -> "Start compile"
}

@Composable
private fun GuidedStepsCard(viewModel: XenoraViewModel) {
    val task = viewModel.activeTask
    val counts = viewModel.counts
    val steps: List<Triple<String, String, Boolean>> = when (task) {
        TaskType.UNPACK -> listOf(
            Triple("Import a PAK", "Copy your .pak into PAK_ORIGINAL.", counts.pakOriginals > 0),
            Triple("Unpack with manifest", "Extract the archive and manifest.json into PAK_UNPACK.", counts.unpackedPaks > 0),
            Triple("Know the next step", "Lua chunks inside PAK_UNPACK can be decompiled; finished archives land in RESULT_PAK.", counts.results > 0),
        )
        TaskType.REPACK -> listOf(
            Triple("Unpacked source ready", "PAK_UNPACK/<name> contains manifest.json.", counts.unpackedPaks > 0),
            Triple("Edits prepared", "Compile Lua or place edited files in EDITTED.", counts.editedFiles > 0),
            Triple("Patch and verify", "The patched archive is written to RESULT_PAK.", counts.results > 0),
        )
        TaskType.DECOMPILE -> listOf(
            Triple("Compiled Lua available", "Add chunks to LUA_ORIGINAL or unpack a PAK that contains them.", counts.luaOriginal > 0 || counts.luaInPakUnpack > 0),
            Triple("Recover readable source", "Output is mirrored into LUA_UNPACK with .luac renamed to .lua.", counts.luaSources > 0),
            Triple("Edit and compile", "Open LUA_UNPACK in Files, edit, then compile into EDITTED.", counts.editedFiles > 0),
        )
        TaskType.COMPILE -> listOf(
            Triple("Readable source ready", "Decompile chunks or import .lua files into LUA_UNPACK.", counts.luaSources > 0),
            Triple("Build bytecode", "Compile every .lua into EDITTED using the selected format.", counts.editedFiles > 0),
            Triple("Repack", "Use Repack PAK to patch EDITTED files into RESULT_PAK.", counts.results > 0),
        )
    }
    XenoraCard(modifier = Modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Kicker("Guided flow")
                Spacer(Modifier.height(5.dp))
                Text("Three steps, in order.", color = XenoraColors.TextPrimary, fontSize = 17.sp, fontWeight = FontWeight.Bold)
            }
            Box(
                modifier = Modifier
                    .size(34.dp)
                    .clip(RoundedCornerShape(11.dp))
                    .background(XenoraColors.SurfaceRaised)
                    .border(1.dp, XenoraColors.Border, RoundedCornerShape(11.dp)),
                contentAlignment = Alignment.Center,
            ) {
                Icon(taskIcon(task), contentDescription = null, tint = XenoraColors.Cyan, modifier = Modifier.size(17.dp))
            }
        }
        Spacer(Modifier.height(12.dp))
        steps.forEachIndexed { index, (title, body, done) ->
            if (index > 0) {
                Box(
                    Modifier
                        .padding(start = 13.dp)
                        .width(1.dp)
                        .height(10.dp)
                        .background(XenoraColors.Border)
                )
            }
            Row(verticalAlignment = Alignment.Top) {
                Box(
                    modifier = Modifier
                        .size(27.dp)
                        .clip(CircleShape)
                        .background(if (done) XenoraColors.Cyan else XenoraColors.SurfaceRaised)
                        .border(1.dp, if (done) XenoraColors.Cyan else XenoraColors.Border, CircleShape),
                    contentAlignment = Alignment.Center,
                ) {
                    if (done) {
                        Icon(Icons.Rounded.Check, contentDescription = "Completed", tint = XenoraColors.Ink, modifier = Modifier.size(15.dp))
                    } else {
                        MonoText("${index + 1}", color = XenoraColors.TextSecondary, fontSize = 10, fontWeight = FontWeight.Bold)
                    }
                }
                Spacer(Modifier.width(11.dp))
                Column(Modifier.weight(1f).padding(bottom = 2.dp)) {
                    Text(
                        title,
                        color = if (done) XenoraColors.TextPrimary else XenoraColors.TextSecondary,
                        fontSize = 13.sp,
                        fontWeight = FontWeight.SemiBold,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(body, color = XenoraColors.TextSecondary, fontSize = 11.sp, lineHeight = 16.sp)
                }
            }
        }
    }
}

@Composable
private fun WorkspaceSnapshotCard(
    viewModel: XenoraViewModel,
    onOpenBrowser: (String) -> Unit,
) {
    val counts = viewModel.counts
    val tiles = listOf(
        Triple(WorkspacePaths.PAK_ORIGINAL, "PAK", counts.pakOriginals),
        Triple(WorkspacePaths.PAK_UNPACK, "UNPACKED", counts.unpackedPaks),
        Triple(WorkspacePaths.LUA_ORIGINAL, "LUA", counts.luaOriginal),
        Triple(WorkspacePaths.LUA_UNPACK, "SOURCE", counts.luaSources),
        Triple(WorkspacePaths.EDITTED, "EDITED", counts.editedFiles),
        Triple(WorkspacePaths.RESULT_PAK, "RESULT", counts.results),
    )
    XenoraCard(modifier = Modifier.fillMaxWidth()) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Column(Modifier.weight(1f)) {
                Kicker("Workspace snapshot")
                Spacer(Modifier.height(5.dp))
                Text("Everything stays local.", color = XenoraColors.TextPrimary, fontSize = 17.sp, fontWeight = FontWeight.Bold)
            }
            SquareIconButton(
                icon = Icons.Rounded.Refresh,
                contentDescription = "Refresh workspace",
                onClick = { viewModel.refreshWorkspace() },
                size = 34,
            )
        }
        Spacer(Modifier.height(6.dp))
        MonoText(
            text = shortPath(viewModel.workspaceRoot?.absolutePath ?: "Preparing workspace…", 48),
            color = XenoraColors.TextSecondary,
            fontSize = 10,
        )
        Spacer(Modifier.height(12.dp))
        tiles.chunked(2).forEachIndexed { rowIndex, rowTiles ->
            if (rowIndex > 0) Spacer(Modifier.height(8.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                rowTiles.forEach { (folder, unit, count) ->
                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(14.dp))
                            .background(XenoraColors.SurfaceRaised)
                            .border(1.dp, XenoraColors.Border, RoundedCornerShape(14.dp))
                            .clickable { onOpenBrowser(folder) }
                            .padding(horizontal = 11.dp, vertical = 10.dp),
                    ) {
                        Row(verticalAlignment = Alignment.CenterVertically) {
                            Icon(
                                Icons.Rounded.FolderOpen,
                                contentDescription = null,
                                tint = XenoraColors.Cyan,
                                modifier = Modifier.size(13.dp),
                            )
                            Spacer(Modifier.width(5.dp))
                            MonoText(folder, color = XenoraColors.TextSecondary, fontSize = 9, maxLines = 1, fontWeight = FontWeight.Bold)
                        }
                        Spacer(Modifier.height(5.dp))
                        Text(
                            text = "$count",
                            color = XenoraColors.TextPrimary,
                            fontSize = 20.sp,
                            fontWeight = FontWeight.Bold,
                            fontFamily = FontFamily.Monospace,
                        )
                        Text(unit.lowercase(), color = XenoraColors.TextTertiary, fontSize = 9.sp, letterSpacing = 0.8.sp)
                    }
                }
            }
        }
    }
}

@Composable
private fun CommunityCard(
    onOpenUrl: (String) -> Unit,
    onOpenAbout: () -> Unit,
) {
    XenoraCard(modifier = Modifier.fillMaxWidth()) {
        Kicker("Community")
        Spacer(Modifier.height(5.dp))
        Text("Built for modders.", color = XenoraColors.TextPrimary, fontSize = 17.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(5.dp))
        BodyText(
            text = "No uploads, no telemetry, no background downloads. Everything is processed by the engine bundled inside this app.",
            color = XenoraColors.TextSecondary,
            fontSize = 12,
            lineHeight = 17,
        )
        Spacer(Modifier.height(12.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            LinkPill("Owner", Icons.Rounded.Person) { onOpenUrl(AppLinks.OWNER_URL) }
            LinkPill("Community", Icons.Rounded.ChatBubbleOutline) { onOpenUrl(AppLinks.COMMUNITY_URL) }
            LinkPill("About", Icons.Rounded.Info) { onOpenAbout() }
        }
    }
}

@Composable
private fun LinkPill(label: String, icon: ImageVector, onClick: () -> Unit) {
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
