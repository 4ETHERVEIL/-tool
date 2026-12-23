package com.xenora.tool.ui.screens

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Article
import androidx.compose.material.icons.rounded.ChevronRight
import androidx.compose.material.icons.rounded.Code
import androidx.compose.material.icons.rounded.DataObject
import androidx.compose.material.icons.rounded.Description
import androidx.compose.material.icons.rounded.Folder
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.InsertDriveFile
import androidx.compose.material.icons.rounded.Inventory2
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.CircularProgressIndicator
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
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xenora.tool.core.DirEntry
import com.xenora.tool.core.DirListing
import com.xenora.tool.core.StorageSpace
import com.xenora.tool.core.WorkspacePaths
import com.xenora.tool.ui.XenoraViewModel
import com.xenora.tool.ui.components.BodyText
import com.xenora.tool.ui.components.Hairline
import com.xenora.tool.ui.components.Kicker
import com.xenora.tool.ui.components.MonoText
import com.xenora.tool.ui.components.XenoraCard
import com.xenora.tool.ui.components.SquareIconButton
import com.xenora.tool.ui.theme.XenoraColors
import com.xenora.tool.util.formatBytes
import com.xenora.tool.util.formatTimestamp
import java.io.File

@Composable
fun WorkspaceBrowserScreen(
    viewModel: XenoraViewModel,
    onBack: () -> Unit,
    onOpenFile: (File) -> Unit,
) {
    val root = viewModel.workspaceRoot
    val relativePath = viewModel.browserRelativePath
    val revision = viewModel.workspaceRevision

    var listing by remember { mutableStateOf<DirListing?>(null) }
    var listingPath by remember { mutableStateOf<String?>(null) }
    var space by remember { mutableStateOf<StorageSpace?>(null) }
    var loading by remember { mutableStateOf(true) }
    var loadError by remember { mutableStateOf<String?>(null) }
    var localRefresh by remember { mutableStateOf(0) }

    LaunchedEffect(root, relativePath, revision, localRefresh) {
        if (root == null) {
            listing = null
            listingPath = null
            loading = false
            return@LaunchedEffect
        }
        loading = true
        loadError = null
        // Drop entries from the previous folder so navigating never shows stale rows.
        if (listingPath != relativePath) {
            listing = null
        }
        val loaded = viewModel.listDirectory(relativePath)
        val loadedSpace = viewModel.storageSpace()
        listing = loaded
        listingPath = relativePath
        space = loadedSpace
        loadError = if (loaded == null) "Folder cannot be read: $relativePath" else null
        loading = false
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(XenoraColors.Ink)
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        // Top bar
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 14.dp, end = 14.dp, top = 10.dp, bottom = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SquareIconButton(
                icon = Icons.Rounded.ArrowBack,
                contentDescription = "Back",
                onClick = onBack,
                size = 38,
            )
            Spacer(Modifier.width(11.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    text = "Workspace browser",
                    color = XenoraColors.TextPrimary,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.Bold,
                )
                MonoText(
                    text = root?.absolutePath?.let { it.trimEnd('/') + "/" } ?: "Preparing workspace…",
                    color = XenoraColors.TextSecondary,
                    fontSize = 10,
                )
            }
            SquareIconButton(
                icon = Icons.Rounded.Refresh,
                contentDescription = "Refresh folder",
                onClick = {
                    viewModel.refreshWorkspace()
                    localRefresh += 1
                },
                size = 38,
            )
        }
        Hairline()

        // Breadcrumb + summary (Indonesian labels as in the reference layout)
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .background(XenoraColors.Surface)
                .padding(horizontal = 14.dp, vertical = 9.dp),
        ) {
            val segments = relativePath.split('/').filter { it.isNotEmpty() }
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .horizontalScroll(rememberScrollState()),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                val rootLabel = root?.absolutePath?.let { it.trimEnd('/') + "/" } ?: "/XENORA/"
                MonoText(
                    text = rootLabel,
                    color = if (segments.isEmpty()) XenoraColors.Cyan else XenoraColors.TextSecondary,
                    fontSize = 11,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier
                        .clip(RoundedCornerShape(6.dp))
                        .clickable { viewModel.openBrowserDirectory("") }
                        .padding(horizontal = 3.dp, vertical = 2.dp),
                )
                segments.forEachIndexed { index, segment ->
                    val target = segments.take(index + 1).joinToString("/")
                    val isLast = index == segments.lastIndex
                    Text(
                        text = "/",
                        color = XenoraColors.TextTertiary,
                        fontSize = 11.sp,
                        fontFamily = FontFamily.Monospace,
                        modifier = Modifier.padding(horizontal = 1.dp),
                    )
                    MonoText(
                        text = segment,
                        color = if (isLast) XenoraColors.Cyan else XenoraColors.TextSecondary,
                        fontSize = 11,
                        fontWeight = if (isLast) FontWeight.Bold else FontWeight.Normal,
                        modifier = Modifier
                            .clip(RoundedCornerShape(6.dp))
                            .clickable { viewModel.openBrowserDirectory(target) }
                            .padding(horizontal = 3.dp, vertical = 2.dp),
                    )
                }
            }
            Spacer(Modifier.height(5.dp))
            val folderCount = listing?.folderCount ?: 0
            val fileCount = listing?.fileCount ?: 0
            val freeText = space?.let { formatBytes(it.freeBytes).replace('.', ',') } ?: "—"
            MonoText(
                text = "Folder: $folderCount  File: $fileCount  Penyimpanan: $freeText",
                color = XenoraColors.TextSecondary,
                fontSize = 10,
            )
            if (viewModel.usingFallback) {
                Spacer(Modifier.height(4.dp))
                BodyText(
                    text = "Storage access belum diberikan — workspace aktif memakai folder fallback aplikasi.",
                    color = XenoraColors.Warning,
                    fontSize = 10,
                    lineHeight = 14,
                )
            }
        }
        Hairline()

        // Two-pane area
        Row(modifier = Modifier.fillMaxWidth().weight(1f)) {
            FolderSidebar(
                viewModel = viewModel,
                root = root,
                relativePath = relativePath,
                modifier = Modifier
                    .width(126.dp)
                    .fillMaxHeight()
                    .background(XenoraColors.Surface)
                    .verticalScroll(rememberScrollState()),
            )
            Box(
                modifier = Modifier
                    .width(1.dp)
                    .fillMaxHeight()
                    .background(XenoraColors.BorderSoft)
            )
            Column(modifier = Modifier.weight(1f).fillMaxHeight()) {
                when {
                    root == null -> {
                        Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                            CircularProgressIndicator(color = XenoraColors.Cyan, strokeWidth = 2.dp, modifier = Modifier.size(22.dp))
                        }
                    }
                    loadError != null -> {
                        Box(Modifier.fillMaxSize().padding(18.dp), contentAlignment = Alignment.Center) {
                            XenoraCard(modifier = Modifier.fillMaxWidth()) {
                                Kicker("Folder error", color = XenoraColors.Danger)
                                Spacer(Modifier.height(6.dp))
                                BodyText(loadError ?: "Cannot open folder.", color = XenoraColors.TextPrimary, fontSize = 12)
                                Spacer(Modifier.height(10.dp))
                                MonoText(
                                    text = "Tap Refresh or go back to XENORA root.",
                                    color = XenoraColors.TextSecondary,
                                    fontSize = 10,
                                )
                            }
                        }
                    }
                    else -> {
                        val entries = listing?.entries.orEmpty()
                        if (loading && listing == null) {
                            // Show a spinner while the first page of a folder loads.
                            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                                CircularProgressIndicator(color = XenoraColors.Cyan, strokeWidth = 2.dp, modifier = Modifier.size(22.dp))
                            }
                        } else if (entries.isEmpty()) {
                            Box(
                                modifier = Modifier.fillMaxSize().padding(22.dp),
                                contentAlignment = Alignment.Center,
                            ) {
                                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                                    Box(
                                        modifier = Modifier
                                            .size(44.dp)
                                            .clip(RoundedCornerShape(14.dp))
                                            .background(XenoraColors.Surface)
                                            .border(1.dp, XenoraColors.Border, RoundedCornerShape(14.dp)),
                                        contentAlignment = Alignment.Center,
                                    ) {
                                        Icon(Icons.Rounded.FolderOpen, contentDescription = null, tint = XenoraColors.Cyan, modifier = Modifier.size(21.dp))
                                    }
                                    Spacer(Modifier.height(10.dp))
                                    Text("This folder is empty.", color = XenoraColors.TextPrimary, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                                    Spacer(Modifier.height(4.dp))
                                    Text(
                                        text = "Use the import buttons in Files to add inputs, or run a task in Studio.",
                                        color = XenoraColors.TextSecondary,
                                        fontSize = 11.sp,
                                        lineHeight = 16.sp,
                                        textAlign = androidx.compose.ui.text.style.TextAlign.Center,
                                    )
                                }
                            }
                        } else {
                            LazyColumn(
                                modifier = Modifier.fillMaxSize(),
                                contentPadding = androidx.compose.foundation.layout.PaddingValues(horizontal = 10.dp, vertical = 8.dp),
                            ) {
                                items(entries, key = { it.name }) { entry ->
                                    BrowserEntryRow(
                                        entry = entry,
                                        onFolderClick = { viewModel.openBrowserDirectory(joinRelative(relativePath, entry.name)) },
                                        onFileClick = { onOpenFile(entry.file) },
                                    )
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

private fun joinRelative(base: String, name: String): String =
    if (base.isBlank()) name else "${base.trimEnd('/')}/$name"

@Composable
private fun FolderSidebar(
    viewModel: XenoraViewModel,
    root: File?,
    relativePath: String,
    modifier: Modifier = Modifier,
) {
    val counts = viewModel.counts
    val countFor: Map<String, Int> = mapOf(
        WorkspacePaths.PAK_ORIGINAL to counts.pakOriginals,
        WorkspacePaths.PAK_UNPACK to counts.unpackedPaks,
        WorkspacePaths.LUA_ORIGINAL to counts.luaOriginal,
        WorkspacePaths.LUA_UNPACK to counts.luaSources,
        WorkspacePaths.EDITTED to counts.editedFiles,
        WorkspacePaths.RESULT_PAK to counts.results,
    )
    Column(modifier = modifier.padding(vertical = 10.dp)) {
        MonoText(
            text = "WORKSPACE",
            color = XenoraColors.TextTertiary,
            fontSize = 8,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.padding(horizontal = 11.dp, vertical = 4.dp),
        )
        SidebarRow(
            label = "XENORA",
            icon = Icons.Rounded.FolderOpen,
            selected = relativePath.isBlank(),
            count = null,
            onClick = { viewModel.openBrowserDirectory("") },
        )
        Spacer(Modifier.height(6.dp))
        MonoText(
            text = "ROOT FOLDERS",
            color = XenoraColors.TextTertiary,
            fontSize = 8,
            fontWeight = FontWeight.Bold,
            modifier = Modifier.padding(horizontal = 11.dp, vertical = 4.dp),
        )
        WorkspacePaths.FOLDERS.forEach { folder ->
            val selected = relativePath == folder || relativePath.startsWith("$folder/")
            SidebarRow(
                label = folder,
                icon = Icons.Rounded.Folder,
                selected = selected,
                count = countFor[folder],
                onClick = { viewModel.openBrowserDirectory(folder) },
            )
        }
        Spacer(Modifier.height(10.dp))
        Box(
            Modifier
                .padding(horizontal = 11.dp)
                .fillMaxWidth()
                .height(1.dp)
                .background(XenoraColors.BorderSoft)
        )
        Spacer(Modifier.height(8.dp))
        MonoText(
            text = root?.name ?: "XENORA",
            color = XenoraColors.TextTertiary,
            fontSize = 9,
            modifier = Modifier.padding(horizontal = 11.dp),
        )
        Spacer(Modifier.height(2.dp))
        MonoText(
            text = "6 folders · local only",
            color = XenoraColors.TextTertiary,
            fontSize = 8,
            modifier = Modifier.padding(horizontal = 11.dp),
        )
    }
}

@Composable
private fun SidebarRow(
    label: String,
    icon: ImageVector,
    selected: Boolean,
    count: Int?,
    onClick: () -> Unit,
) {
    val shape = RoundedCornerShape(10.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 7.dp, vertical = 2.dp)
            .clip(shape)
            .background(if (selected) XenoraColors.Cyan.copy(alpha = 0.10f) else Color.Transparent)
            .border(1.dp, if (selected) XenoraColors.Cyan.copy(alpha = 0.3f) else Color.Transparent, shape)
            .clickable(onClick = onClick)
            .padding(horizontal = 7.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Icon(
            imageVector = icon,
            contentDescription = null,
            tint = if (selected) XenoraColors.Cyan else XenoraColors.TextSecondary,
            modifier = Modifier.size(13.dp),
        )
        Spacer(Modifier.width(5.dp))
        Text(
            text = label,
            color = if (selected) XenoraColors.Cyan else XenoraColors.TextPrimary,
            fontSize = 9.sp,
            fontWeight = if (selected) FontWeight.Bold else FontWeight.Medium,
            fontFamily = FontFamily.Monospace,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        if (count != null) {
            Text(
                text = count.toString(),
                color = if (selected) XenoraColors.CyanSoft else XenoraColors.TextTertiary,
                fontSize = 8.sp,
                fontFamily = FontFamily.Monospace,
            )
        }
    }
}

@Composable
private fun BrowserEntryRow(
    entry: DirEntry,
    onFolderClick: () -> Unit,
    onFileClick: () -> Unit,
) {
    val shape = RoundedCornerShape(13.dp)
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 2.dp)
            .clip(shape)
            .clickable(onClick = if (entry.isDirectory) onFolderClick else onFileClick)
            .padding(horizontal = 7.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(32.dp)
                .clip(RoundedCornerShape(10.dp))
                .background(
                    when {
                        entry.isDirectory -> XenoraColors.Cyan.copy(alpha = 0.09f)
                        isCodeName(entry.name) -> XenoraColors.Warning.copy(alpha = 0.08f)
                        isPakName(entry.name) -> XenoraColors.Success.copy(alpha = 0.08f)
                        else -> XenoraColors.SurfaceRaised
                    }
                )
                .border(1.dp, XenoraColors.BorderSoft, RoundedCornerShape(10.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = fileIcon(entry),
                contentDescription = null,
                tint = when {
                    entry.isDirectory -> XenoraColors.Cyan
                    isCodeName(entry.name) -> XenoraColors.Warning
                    isPakName(entry.name) -> XenoraColors.Success
                    else -> XenoraColors.TextSecondary
                },
                modifier = Modifier.size(16.dp),
            )
        }
        Spacer(Modifier.width(9.dp))
        Column(Modifier.weight(1f)) {
            Text(
                text = entry.name,
                color = XenoraColors.TextPrimary,
                fontSize = 12.sp,
                fontWeight = if (entry.isDirectory) FontWeight.Bold else FontWeight.Medium,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Spacer(Modifier.height(1.dp))
            val subtitle = if (entry.isDirectory) {
                "${entry.childCount} item(s)"
            } else {
                "${formatBytes(entry.size)} · ${formatTimestamp(entry.lastModified)}"
            }
            Text(
                text = subtitle,
                color = XenoraColors.TextSecondary,
                fontSize = 9.sp,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (entry.isDirectory) {
            Icon(
                Icons.Rounded.ChevronRight,
                contentDescription = null,
                tint = XenoraColors.TextTertiary,
                modifier = Modifier.size(16.dp),
            )
        }
    }
}

private fun isCodeName(name: String): Boolean =
    WorkspacePaths.hasExtension(name, "lua", "luac", "txt", "json", "ini", "md", "xml", "log", "cfg", "properties")

private fun isPakName(name: String): Boolean = WorkspacePaths.hasExtension(name, "pak")

private fun fileIcon(entry: DirEntry): ImageVector = when {
    entry.isDirectory -> Icons.Rounded.Folder
    WorkspacePaths.hasExtension(entry.name, "lua", "luac") -> Icons.Rounded.Code
    WorkspacePaths.hasExtension(entry.name, "pak") -> Icons.Rounded.Inventory2
    WorkspacePaths.hasExtension(entry.name, "json", "ini", "txt", "md", "xml", "log", "cfg", "properties") -> Icons.Rounded.Article
    WorkspacePaths.hasExtension(entry.name, "uasset", "uexp", "ubulk", "umap") -> Icons.Rounded.DataObject
    WorkspacePaths.hasExtension(entry.name, "png", "jpg", "jpeg", "webp") -> Icons.Rounded.Description
    else -> Icons.Rounded.InsertDriveFile
}
