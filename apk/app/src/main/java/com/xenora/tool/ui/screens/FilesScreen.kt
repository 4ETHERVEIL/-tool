package com.xenora.tool.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.DataObject
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Inventory2
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Unarchive
import androidx.compose.material.icons.rounded.UploadFile
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xenora.tool.core.FileEntry
import com.xenora.tool.core.MainTab
import com.xenora.tool.core.WorkspacePaths
import com.xenora.tool.ui.XenoraViewModel
import com.xenora.tool.ui.components.BodyText
import com.xenora.tool.ui.components.ChoiceChip
import com.xenora.tool.ui.components.EmptyStateCard
import com.xenora.tool.ui.components.Kicker
import com.xenora.tool.ui.components.ListRow
import com.xenora.tool.ui.components.MonoText
import com.xenora.tool.ui.components.XenoraCard
import com.xenora.tool.ui.components.PrimaryButton
import com.xenora.tool.ui.components.SecondaryButton
import com.xenora.tool.ui.components.SquareIconButton
import com.xenora.tool.ui.theme.XenoraColors
import com.xenora.tool.util.formatBytes
import com.xenora.tool.util.formatTimestamp
import java.io.File

@Composable
fun FilesScreen(
    viewModel: XenoraViewModel,
    onImport: (String) -> Unit,
    onOpenBrowser: (String) -> Unit,
    onOpenFile: (File) -> Unit,
) {
    val category = viewModel.filesCategory
    val isInputs = viewModel.filesSegment == 0
    val chips = if (isInputs) {
        listOf(WorkspacePaths.PAK_ORIGINAL, WorkspacePaths.LUA_ORIGINAL)
    } else {
        listOf(WorkspacePaths.PAK_UNPACK, WorkspacePaths.LUA_UNPACK, WorkspacePaths.EDITTED, WorkspacePaths.RESULT_PAK)
    }

    LaunchedEffect(category, viewModel.workspaceRevision) {
        viewModel.refreshCategory()
    }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .background(XenoraColors.Ink),
        contentPadding = PaddingValues(start = 18.dp, end = 18.dp, top = 14.dp, bottom = 28.dp),
    ) {
        item(key = "header") {
            Kicker("Files")
            Spacer(Modifier.height(6.dp))
            Text(
                text = "ORIGINAL WORKSPACE",
                color = XenoraColors.TextPrimary,
                fontSize = 25.sp,
                fontWeight = FontWeight.Bold,
                letterSpacing = 0.4.sp,
                lineHeight = 30.sp,
            )
            Spacer(Modifier.height(4.dp))
            Text(
                text = "PAK unpack originals.",
                color = XenoraColors.CyanSoft,
                fontSize = 13.sp,
                fontWeight = FontWeight.Medium,
            )
            Spacer(Modifier.height(4.dp))
            BodyText(
                text = "Inputs live in PAK_ORIGINAL and LUA_ORIGINAL. Results from each task land in PAK_UNPACK, LUA_UNPACK, EDITTED and RESULT_PAK.",
                color = XenoraColors.TextSecondary,
                fontSize = 12,
                lineHeight = 17,
            )
            Spacer(Modifier.height(14.dp))
        }

        item(key = "segments") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(15.dp))
                    .background(XenoraColors.Surface)
                    .border(1.dp, XenoraColors.Border, RoundedCornerShape(15.dp))
                    .padding(4.dp),
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                SegmentButton(
                    text = "Inputs",
                    selected = isInputs,
                    onClick = { viewModel.selectFilesSegment(0) },
                    modifier = Modifier.weight(1f),
                )
                SegmentButton(
                    text = "Results",
                    selected = !isInputs,
                    onClick = { viewModel.selectFilesSegment(1) },
                    modifier = Modifier.weight(1f),
                )
            }
            Spacer(Modifier.height(12.dp))
        }

        item(key = "chips") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                chips.forEach { folder ->
                    ChoiceChip(
                        text = folder,
                        selected = folder == category,
                        onClick = { viewModel.selectFilesCategory(folder) },
                    )
                }
            }
            Spacer(Modifier.height(12.dp))
        }

        item(key = "actions") {
            val importable = viewModel.canImportInto(category)
            if (importable) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    PrimaryButton(
                        text = viewModel.importLabelForCategory(category),
                        onClick = { onImport(category) },
                        modifier = Modifier.weight(1f),
                        enabled = !viewModel.importInProgress,
                        icon = Icons.Rounded.UploadFile,
                        compact = true,
                    )
                    Spacer(Modifier.width(8.dp))
                    SquareIconButton(
                        icon = Icons.Rounded.Refresh,
                        contentDescription = "Refresh files",
                        onClick = { viewModel.refreshWorkspace() },
                        size = 44,
                    )
                }
                Spacer(Modifier.height(8.dp))
                SecondaryButton(
                    text = "Workspace files",
                    onClick = { onOpenBrowser(category) },
                    modifier = Modifier.fillMaxWidth(),
                    icon = Icons.Rounded.FolderOpen,
                    compact = true,
                )
            } else {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    PrimaryButton(
                        text = "Workspace files",
                        onClick = { onOpenBrowser(category) },
                        modifier = Modifier.weight(1f),
                        icon = Icons.Rounded.FolderOpen,
                        compact = true,
                    )
                    Spacer(Modifier.width(8.dp))
                    SquareIconButton(
                        icon = Icons.Rounded.Refresh,
                        contentDescription = "Refresh files",
                        onClick = { viewModel.refreshWorkspace() },
                        size = 44,
                    )
                }
                Spacer(Modifier.height(8.dp))
                BodyText(
                    text = "$category is generated by the engine. Import new inputs from the Inputs segment or Studio.",
                    color = XenoraColors.TextTertiary,
                    fontSize = 11,
                    lineHeight = 15,
                )
            }
            Spacer(Modifier.height(16.dp))
        }

        item(key = "listheader") {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    text = "FILES IN $category",
                    color = XenoraColors.TextTertiary,
                    fontSize = 10.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 1.5.sp,
                    modifier = Modifier.weight(1f),
                )
                if (viewModel.categoryLoading) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(13.dp),
                        color = XenoraColors.Cyan,
                        strokeWidth = 2.dp,
                    )
                    Spacer(Modifier.width(6.dp))
                }
                val count = if (category == WorkspacePaths.PAK_UNPACK) viewModel.categoryFolders.size else viewModel.categoryEntries.size
                MonoText(
                    text = count.toString(),
                    color = XenoraColors.TextSecondary,
                    fontSize = 10,
                    fontWeight = FontWeight.Bold,
                )
            }
            Spacer(Modifier.height(8.dp))
        }

        if (category == WorkspacePaths.PAK_UNPACK) {
            val folders = viewModel.categoryFolders
            if (folders.isEmpty() && !viewModel.categoryLoading) {
                item(key = "empty") {
                    EmptyStateCard(
                        icon = Icons.Rounded.Unarchive,
                        title = "No unpacked PAK yet",
                        body = "Run Unpack PAK from Studio. Each archive is extracted into PAK_UNPACK/<name> with its manifest.json.",
                        action = {
                            SecondaryButton(
                                text = "Open Studio",
                                onClick = { viewModel.selectTab(MainTab.STUDIO) },
                                compact = true,
                            )
                        },
                    )
                    Spacer(Modifier.height(16.dp))
                }
            } else {
                items(folders, key = { "dir:${it.name}" }) { entry ->
                    ListRow(
                        icon = Icons.Rounded.Folder,
                        title = entry.name,
                        subtitle = "${entry.childCount} item(s) · ${formatTimestamp(entry.lastModified)}",
                        iconTint = XenoraColors.Cyan,
                        trailing = {
                            Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = XenoraColors.TextTertiary, modifier = Modifier.size(18.dp))
                        },
                        onClick = { onOpenBrowser("${WorkspacePaths.PAK_UNPACK}/${entry.name}") },
                    )
                }
            }
        } else {
            val entries = viewModel.categoryEntries
            if (entries.isEmpty() && !viewModel.categoryLoading) {
                item(key = "empty") {
                    EmptyStateCard(
                        icon = iconForCategory(category),
                        title = emptyTitle(category),
                        body = emptyBody(category),
                        action = {
                            when (category) {
                                WorkspacePaths.PAK_ORIGINAL, WorkspacePaths.LUA_ORIGINAL, WorkspacePaths.LUA_UNPACK -> {
                                    SecondaryButton(
                                        text = viewModel.importLabelForCategory(category),
                                        onClick = { onImport(category) },
                                        icon = Icons.Rounded.UploadFile,
                                        compact = true,
                                    )
                                }
                                else -> {
                                    SecondaryButton(
                                        text = "Open Studio",
                                        onClick = { viewModel.selectTab(MainTab.STUDIO) },
                                        compact = true,
                                    )
                                }
                            }
                        },
                    )
                    Spacer(Modifier.height(16.dp))
                }
            } else {
                items(entries, key = { "file:${it.relativePath}" }) { entry ->
                    CategoryFileRow(category = category, entry = entry, onClick = { onOpenFile(entry.file) })
                }
            }
        }

        if (viewModel.categoryTruncated) {
            item(key = "truncated") {
                Spacer(Modifier.height(6.dp))
                BodyText(
                    text = "Showing the first ${viewModel.categoryEntries.size} files. Open Workspace files to browse the complete tree.",
                    color = XenoraColors.Warning,
                    fontSize = 11,
                    lineHeight = 16,
                )
            }
        }

        item(key = "guide") {
            Spacer(Modifier.height(18.dp))
            InputGuideCard(activeCategory = category)
        }
    }
}

@Composable
private fun SegmentButton(
    text: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val shape = RoundedCornerShape(11.dp)
    Box(
        modifier = modifier
            .clip(shape)
            .background(if (selected) XenoraColors.Cyan.copy(alpha = 0.12f) else Color.Transparent)
            .border(1.dp, if (selected) XenoraColors.Cyan.copy(alpha = 0.5f) else Color.Transparent, shape)
            .clickable(onClick = onClick)
            .padding(vertical = 9.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            color = if (selected) XenoraColors.Cyan else XenoraColors.TextSecondary,
            fontSize = 12.sp,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            letterSpacing = 0.3.sp,
        )
    }
}

@Composable
private fun CategoryFileRow(category: String, entry: FileEntry, onClick: () -> Unit) {
    val icon = when (category) {
        WorkspacePaths.RESULT_PAK -> Icons.Rounded.Inventory2
        WorkspacePaths.LUA_UNPACK -> Icons.Rounded.Code
        WorkspacePaths.LUA_ORIGINAL -> Icons.Rounded.DataObject
        WorkspacePaths.EDITTED -> Icons.Rounded.Build
        else -> Icons.Rounded.Description
    }
    val tint = when (category) {
        WorkspacePaths.RESULT_PAK -> XenoraColors.Success
        WorkspacePaths.EDITTED -> XenoraColors.Warning
        else -> XenoraColors.Cyan
    }
    ListRow(
        icon = icon,
        title = if (category == WorkspacePaths.PAK_ORIGINAL || category == WorkspacePaths.RESULT_PAK) entry.name else entry.relativePath,
        subtitle = "${formatBytes(entry.size)} · ${formatTimestamp(entry.lastModified)}",
        iconTint = tint,
        outlinedIcon = true,
        trailing = {
            Icon(Icons.Rounded.ChevronRight, contentDescription = null, tint = XenoraColors.TextTertiary, modifier = Modifier.size(18.dp))
        },
        onClick = onClick,
    )
}

private fun iconForCategory(category: String) = when (category) {
    WorkspacePaths.PAK_ORIGINAL -> Icons.Rounded.Inventory2
    WorkspacePaths.LUA_ORIGINAL -> Icons.Rounded.DataObject
    WorkspacePaths.LUA_UNPACK -> Icons.Rounded.Code
    WorkspacePaths.EDITTED -> Icons.Rounded.Build
    WorkspacePaths.RESULT_PAK -> Icons.Rounded.FolderOpen
    else -> Icons.Rounded.Description
}

private fun emptyTitle(category: String): String = when (category) {
    WorkspacePaths.PAK_ORIGINAL -> "No original PAK yet"
    WorkspacePaths.LUA_ORIGINAL -> "No compiled Lua yet"
    WorkspacePaths.LUA_UNPACK -> "No readable Lua source yet"
    WorkspacePaths.EDITTED -> "EDITTED is empty"
    WorkspacePaths.RESULT_PAK -> "No result PAK yet"
    else -> "Nothing here yet"
}

private fun emptyBody(category: String): String = when (category) {
    WorkspacePaths.PAK_ORIGINAL -> "Import a .pak archive here, then run Unpack PAK in Studio. PAK_ORIGINAL is never modified."
    WorkspacePaths.LUA_ORIGINAL -> "Import compiled .lua or .luac chunks here, then run Decompile Lua from Studio."
    WorkspacePaths.LUA_UNPACK -> "Run Decompile Lua to mirror readable source here, or import .lua files to edit and compile."
    WorkspacePaths.EDITTED -> "Run Compile Lua from Studio. Compiled .lua files are mirrored here and matched by the repack step."
    WorkspacePaths.RESULT_PAK -> "Run Repack PAK from Studio. Patched archives are written here without touching PAK_ORIGINAL."
    else -> "Nothing to show."
}

@Composable
private fun InputGuideCard(activeCategory: String) {
    val steps = listOf(
        Triple("01", "PAK_ORIGINAL", "Unpack PAK  →  PAK_UNPACK/<name> + manifest.json"),
        Triple("02", "PAK_UNPACK · LUA_ORIGINAL", "Decompile Lua  →  LUA_UNPACK (mirrored .lua)"),
        Triple("03", "LUA_UNPACK", "Compile Lua  →  EDITTED (PUBG or standard Lua 5.3)"),
        Triple("04", "EDITTED", "Repack PAK  →  RESULT_PAK/<name>.pak"),
    )
    XenoraCard(modifier = Modifier.fillMaxWidth()) {
        Kicker("Input guide")
        Spacer(Modifier.height(5.dp))
        Text("Where every file goes.", color = XenoraColors.TextPrimary, fontSize = 17.sp, fontWeight = FontWeight.Bold)
        Spacer(Modifier.height(10.dp))
        steps.forEachIndexed { index, (number, folder, description) ->
            val active = folder.split(" · ").any { it == activeCategory } ||
                (activeCategory == WorkspacePaths.PAK_UNPACK && folder.contains(WorkspacePaths.PAK_UNPACK))
            if (index > 0) Spacer(Modifier.height(8.dp))
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(13.dp))
                    .background(if (active) XenoraColors.Cyan.copy(alpha = 0.06f) else XenoraColors.SurfaceRaised)
                    .border(1.dp, if (active) XenoraColors.Cyan.copy(alpha = 0.35f) else XenoraColors.BorderSoft, RoundedCornerShape(13.dp))
                    .padding(horizontal = 11.dp, vertical = 9.dp),
                verticalAlignment = Alignment.Top,
            ) {
                MonoText(number, color = XenoraColors.Cyan, fontSize = 10, fontWeight = FontWeight.Bold)
                Spacer(Modifier.width(10.dp))
                Column(Modifier.weight(1f)) {
                    Text(
                        text = folder,
                        color = XenoraColors.TextPrimary,
                        fontSize = 11.sp,
                        fontWeight = FontWeight.Bold,
                        fontFamily = FontFamily.Monospace,
                    )
                    Spacer(Modifier.height(2.dp))
                    Text(description, color = XenoraColors.TextSecondary, fontSize = 11.sp, lineHeight = 15.sp)
                }
            }
        }
        Spacer(Modifier.height(10.dp))
        BodyText(
            text = "Tap any file to inspect it. Readable UTF-8 Lua and text files open in the built-in editor; binary files show info, share and delete actions.",
            color = XenoraColors.TextTertiary,
            fontSize = 11,
            lineHeight = 16,
        )
    }
}
