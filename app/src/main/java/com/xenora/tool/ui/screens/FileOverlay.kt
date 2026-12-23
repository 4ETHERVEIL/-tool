package com.xenora.tool.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.OpenInNew
import androidx.compose.material.icons.rounded.Save
import androidx.compose.material.icons.rounded.Share
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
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
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xenora.tool.core.WorkspacePaths
import com.xenora.tool.ui.XenoraViewModel
import com.xenora.tool.ui.components.BodyText
import com.xenora.tool.ui.components.Hairline
import com.xenora.tool.ui.components.KeyValue
import com.xenora.tool.ui.components.Kicker
import com.xenora.tool.ui.components.MonoText
import com.xenora.tool.ui.components.XenoraCard
import com.xenora.tool.ui.components.XenoraDialog
import com.xenora.tool.ui.components.SecondaryButton
import com.xenora.tool.ui.components.SquareIconButton
import com.xenora.tool.ui.components.StatusPill
import com.xenora.tool.ui.theme.XenoraColors
import com.xenora.tool.util.extensionOf
import com.xenora.tool.util.formatBytes
import com.xenora.tool.util.formatTimestamp
import java.io.File

/**
 * Full-screen overlay for a workspace file. Readable UTF-8 text opens in the
 * built-in editor; binary / oversized files show an info sheet with share,
 * open-with and delete actions. Deletion always asks for confirmation.
 */
@Composable
fun FileOverlay(
    viewModel: XenoraViewModel,
    file: File,
    onClose: () -> Unit,
    onShare: (File) -> Unit,
    onView: (File) -> Unit,
) {
    var loaded by remember(file.absolutePath) { mutableStateOf(false) }
    var isText by remember(file.absolutePath) { mutableStateOf(false) }
    var original by remember(file.absolutePath) { mutableStateOf("") }
    var text by remember(file.absolutePath) { mutableStateOf("") }
    var confirmDiscard by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }

    LaunchedEffect(file.absolutePath) {
        val content = viewModel.readTextFile(file)
        if (content != null) {
            isText = true
            original = content
            text = content
        } else {
            isText = false
        }
        loaded = true
    }

    val dirty = loaded && isText && text != original

    BackHandler {
        if (dirty) confirmDiscard = true else onClose()
    }

    when {
        !loaded -> {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .background(XenoraColors.Ink)
                    .statusBarsPadding()
                    .navigationBarsPadding(),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    SquareIconButton(
                        icon = Icons.Rounded.ArrowBack,
                        contentDescription = "Close",
                        onClick = onClose,
                        size = 38,
                    )
                    Spacer(Modifier.width(11.dp))
                    Column(Modifier.weight(1f)) {
                        Text(file.name, color = XenoraColors.TextPrimary, fontSize = 15.sp, fontWeight = FontWeight.Bold, maxLines = 1, overflow = TextOverflow.Ellipsis)
                        MonoText(viewModel.relativePathOf(file), color = XenoraColors.TextSecondary, fontSize = 9)
                    }
                }
                Hairline()
                Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    CircularProgressIndicator(color = XenoraColors.Cyan, strokeWidth = 2.dp, modifier = Modifier.size(24.dp))
                }
            }
        }
        isText -> {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .background(XenoraColors.Ink)
                    .statusBarsPadding()
                    .navigationBarsPadding()
                    .imePadding(),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, top = 8.dp, bottom = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    SquareIconButton(
                        icon = Icons.Rounded.ArrowBack,
                        contentDescription = "Close editor",
                        onClick = { if (dirty) confirmDiscard = true else onClose() },
                        size = 38,
                    )
                    Spacer(Modifier.width(10.dp))
                    Column(Modifier.weight(1f)) {
                        Text(
                            text = file.name,
                            color = XenoraColors.TextPrimary,
                            fontSize = 14.sp,
                            fontWeight = FontWeight.Bold,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                        MonoText(
                            text = viewModel.relativePathOf(file),
                            color = XenoraColors.TextSecondary,
                            fontSize = 9,
                        )
                    }
                    SquareIconButton(
                        icon = Icons.Rounded.Save,
                        contentDescription = "Save file",
                        onClick = {
                            viewModel.saveTextFile(file, text) { original = text }
                        },
                        tint = XenoraColors.Cyan,
                        active = dirty,
                        size = 36,
                    )
                    Spacer(Modifier.width(6.dp))
                    SquareIconButton(
                        icon = Icons.Rounded.Share,
                        contentDescription = "Share file",
                        onClick = { onShare(file) },
                        size = 36,
                    )
                    Spacer(Modifier.width(6.dp))
                    SquareIconButton(
                        icon = Icons.Rounded.Delete,
                        contentDescription = "Delete file",
                        onClick = { confirmDelete = true },
                        tint = XenoraColors.Danger,
                        size = 36,
                    )
                }
                Hairline()
                Row(
                    modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    val lines = if (text.isEmpty()) 0 else text.count { it == '\n' } + 1
                    MonoText(
                        text = "${text.length} chars · $lines lines · UTF-8",
                        color = XenoraColors.TextSecondary,
                        fontSize = 10,
                        modifier = Modifier.weight(1f),
                    )
                    StatusPill(
                        text = if (dirty) "UNSAVED" else "SAVED",
                        color = if (dirty) XenoraColors.Warning else XenoraColors.Success,
                    )
                }
                TextField(
                    value = text,
                    onValueChange = { text = it },
                    modifier = Modifier
                        .fillMaxWidth()
                        .weight(1f)
                        .padding(horizontal = 12.dp)
                        .padding(bottom = 10.dp),
                    shape = RoundedCornerShape(16.dp),
                    textStyle = TextStyle(
                        fontFamily = FontFamily.Monospace,
                        fontSize = 13.sp,
                        lineHeight = 20.sp,
                        color = XenoraColors.TextPrimary,
                    ),
                    colors = TextFieldDefaults.colors(
                        focusedContainerColor = XenoraColors.Surface,
                        unfocusedContainerColor = XenoraColors.Surface,
                        disabledContainerColor = XenoraColors.Surface,
                        focusedTextColor = XenoraColors.TextPrimary,
                        unfocusedTextColor = XenoraColors.TextPrimary,
                        cursorColor = XenoraColors.Cyan,
                        focusedIndicatorColor = XenoraColors.Cyan.copy(alpha = 0.45f),
                        unfocusedIndicatorColor = XenoraColors.Border,
                        disabledIndicatorColor = XenoraColors.Border,
                    ),
                )
            }
        }
        else -> {
            BinaryFileView(
                viewModel = viewModel,
                file = file,
                onClose = onClose,
                onShare = { onShare(file) },
                onView = { onView(file) },
                onDeleteRequest = { confirmDelete = true },
            )
        }
    }

    if (confirmDiscard) {
        XenoraDialog(
            kicker = "Unsaved changes",
            title = "Discard your edits?",
            onDismiss = { confirmDiscard = false },
            footer = {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    SecondaryButton(
                        text = "Keep editing",
                        onClick = { confirmDiscard = false },
                        modifier = Modifier.weight(1f),
                        compact = true,
                    )
                    SecondaryButton(
                        text = "Discard",
                        onClick = {
                            confirmDiscard = false
                            onClose()
                        },
                        modifier = Modifier.weight(1f),
                        compact = true,
                        contentColor = XenoraColors.Danger,
                    )
                }
            },
        ) {
            BodyText(
                text = "${file.name} has unsaved changes. Leaving the editor now will lose them.",
                color = XenoraColors.TextSecondary,
                fontSize = 12,
                lineHeight = 18,
            )
        }
    }

    if (confirmDelete) {
        XenoraDialog(
            kicker = "Delete file",
            title = "Delete ${file.name}?",
            onDismiss = { confirmDelete = false },
            footer = {
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    SecondaryButton(
                        text = "Cancel",
                        onClick = { confirmDelete = false },
                        modifier = Modifier.weight(1f),
                        compact = true,
                    )
                    SecondaryButton(
                        text = "Delete",
                        onClick = {
                            confirmDelete = false
                            viewModel.deleteEntry(file) { onClose() }
                        },
                        modifier = Modifier.weight(1f),
                        compact = true,
                        contentColor = XenoraColors.Danger,
                    )
                }
            },
        ) {
            BodyText(
                text = "This permanently removes the file from the XENORA workspace. Built-in folders and files outside the workspace cannot be deleted.",
                color = XenoraColors.TextSecondary,
                fontSize = 12,
                lineHeight = 18,
            )
        }
    }
}

@Composable
private fun BinaryFileView(
    viewModel: XenoraViewModel,
    file: File,
    onClose: () -> Unit,
    onShare: () -> Unit,
    onView: () -> Unit,
    onDeleteRequest: () -> Unit,
) {
    val ext = extensionOf(file.name)
    val compiledLua = WorkspacePaths.hasExtension(file.name, "luac")
    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(XenoraColors.Ink)
            .statusBarsPadding()
            .navigationBarsPadding(),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            SquareIconButton(
                icon = Icons.Rounded.ArrowBack,
                contentDescription = "Close file details",
                onClick = onClose,
                size = 38,
            )
            Spacer(Modifier.width(11.dp))
            Column(Modifier.weight(1f)) {
                Text("File details", color = XenoraColors.TextPrimary, fontSize = 16.sp, fontWeight = FontWeight.Bold)
                MonoText(viewModel.relativePathOf(file), color = XenoraColors.TextSecondary, fontSize = 9)
            }
        }
        Hairline()
        Column(
            modifier = Modifier
                .fillMaxSize()
                .verticalScroll(rememberScrollState())
                .padding(horizontal = 18.dp, vertical = 16.dp),
        ) {
            Kicker(if (compiledLua) "Compiled Lua chunk" else "Binary or large file")
            Spacer(Modifier.height(6.dp))
            Text(
                text = file.name,
                color = XenoraColors.TextPrimary,
                fontSize = 21.sp,
                fontWeight = FontWeight.Bold,
                lineHeight = 26.sp,
            )
            Spacer(Modifier.height(12.dp))
            XenoraCard(modifier = Modifier.fillMaxWidth()) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        modifier = Modifier
                            .size(38.dp)
                            .clip(RoundedCornerShape(12.dp))
                            .background(XenoraColors.SurfaceRaised)
                            .border(1.dp, XenoraColors.Border, RoundedCornerShape(12.dp)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(Icons.Rounded.FolderOpen, contentDescription = null, tint = XenoraColors.Cyan, modifier = Modifier.size(18.dp))
                    }
                    Spacer(Modifier.width(11.dp))
                    Column(Modifier.weight(1f)) {
                        Text("Not opened in the text editor", color = XenoraColors.TextPrimary, fontSize = 13.sp, fontWeight = FontWeight.SemiBold)
                        Spacer(Modifier.height(2.dp))
                        Text(
                            text = if (compiledLua || ext == "lua") {
                                "The file is not plain UTF-8 text — it may be compiled bytecode. Use info below to share or delete it."
                            } else {
                                "Binary files and files above 2.5 MB are shown here instead of the editor."
                            },
                            color = XenoraColors.TextSecondary,
                            fontSize = 11.sp,
                            lineHeight = 15.sp,
                        )
                    }
                }
                Spacer(Modifier.height(12.dp))
                KeyValue("Size", formatBytes(file.length()))
                KeyValue("Modified", formatTimestamp(file.lastModified()))
                KeyValue("Extension", if (ext.isEmpty()) "none" else ".$ext")
                KeyValue("Location", viewModel.relativePathOf(file))
            }
            Spacer(Modifier.height(14.dp))
            SecondaryButton(
                text = "Share file",
                onClick = onShare,
                modifier = Modifier.fillMaxWidth(),
                icon = Icons.Rounded.Share,
            )
            Spacer(Modifier.height(8.dp))
            SecondaryButton(
                text = "Open with another app",
                onClick = onView,
                modifier = Modifier.fillMaxWidth(),
                icon = Icons.Rounded.OpenInNew,
            )
            Spacer(Modifier.height(8.dp))
            SecondaryButton(
                text = "Delete file",
                onClick = onDeleteRequest,
                modifier = Modifier.fillMaxWidth(),
                icon = Icons.Rounded.Delete,
                contentColor = XenoraColors.Danger,
            )
            Spacer(Modifier.height(10.dp))
            BodyText(
                text = "Sharing uses Android's document sharing with temporary read access to this single file only.",
                color = XenoraColors.TextTertiary,
                fontSize = 11,
                lineHeight = 16,
            )
        }
    }
}
