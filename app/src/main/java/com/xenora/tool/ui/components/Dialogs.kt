package com.xenora.tool.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.CheckCircle
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xenora.tool.BuildConfig
import com.xenora.tool.core.ReleaseInfo
import com.xenora.tool.core.WorkspacePaths
import com.xenora.tool.ui.XenoraViewModel
import com.xenora.tool.ui.theme.XenoraColors

@Composable
fun WelcomeDialog(viewModel: XenoraViewModel, onDismiss: () -> Unit) {
    XenoraDialog(
        kicker = "Welcome · Version ${BuildConfig.VERSION_NAME}",
        title = "Your local PAK & Lua workspace.",
        onDismiss = onDismiss,
        footer = {
            PrimaryButton(
                text = "Get started",
                onClick = onDismiss,
                modifier = Modifier.fillMaxWidth(),
                compact = true,
            )
        },
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            XenoraMark(size = 48)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    text = "XENORA TOOL",
                    color = XenoraColors.TextPrimary,
                    fontSize = 15.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 1.1.sp,
                )
                Spacer(Modifier.height(3.dp))
                Text(
                    text = "Unpack, decompile, edit, compile and repack — entirely on this device.",
                    color = XenoraColors.TextSecondary,
                    fontSize = 12.sp,
                    lineHeight = 17.sp,
                )
            }
        }
        Spacer(Modifier.height(14.dp))
        Text(
            text = "SIX WORKSPACE FOLDERS",
            color = XenoraColors.TextTertiary,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 1.4.sp,
        )
        Spacer(Modifier.height(7.dp))
        WorkspacePaths.FOLDERS.chunked(2).forEachIndexed { index, rowFolders ->
            if (index > 0) Spacer(Modifier.height(6.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                rowFolders.forEach { folder ->
                    Text(
                        text = folder,
                        color = XenoraColors.CyanSoft,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.Bold,
                        modifier = Modifier
                            .weight(1f)
                            .clip(RoundedCornerShape(9.dp))
                            .background(XenoraColors.SurfaceRaised)
                            .border(1.dp, XenoraColors.BorderSoft, RoundedCornerShape(9.dp))
                            .padding(horizontal = 8.dp, vertical = 7.dp),
                    )
                }
            }
        }
        Spacer(Modifier.height(13.dp))
        Text(
            text = "THE PIPELINE",
            color = XenoraColors.TextTertiary,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 1.4.sp,
        )
        Spacer(Modifier.height(6.dp))
        Text(
            text = "1  Unpack PAK  →  PAK_UNPACK\n2  Decompile Lua  →  LUA_UNPACK\n3  Edit & Compile Lua  →  EDITTED\n4  Repack PAK  →  RESULT_PAK",
            color = XenoraColors.TextSecondary,
            fontSize = 12.sp,
            lineHeight = 20.sp,
        )
        Spacer(Modifier.height(13.dp))
        val location = if (viewModel.usingFallback) {
            "Full storage access is not granted yet, so the app is using its private fallback folder. Tap Review storage access in Settings to move to /storage/emulated/0/XENORA/."
        } else {
            "Files live in /storage/emulated/0/XENORA/. Open the Files tab to browse, edit and manage them."
        }
        Text(location, color = XenoraColors.TextSecondary, fontSize = 12.sp, lineHeight = 18.sp)
    }
}

@Composable
fun AboutDialog(onDismiss: () -> Unit) {
    XenoraDialog(
        kicker = "About",
        title = "Xenora Tool ${BuildConfig.VERSION_NAME}",
        onDismiss = onDismiss,
        footer = {
            PrimaryButton(
                text = "Close",
                onClick = onDismiss,
                modifier = Modifier.fillMaxWidth(),
                compact = true,
            )
        },
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            XenoraMark(size = 40)
            Spacer(Modifier.width(11.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    text = "Fitur versi ${BuildConfig.VERSION_NAME}",
                    color = XenoraColors.TextPrimary,
                    fontSize = 14.sp,
                    fontWeight = FontWeight.SemiBold,
                )
                Spacer(Modifier.height(2.dp))
                Text(
                    text = "Daftar fitur mengikuti catatan Release aplikasi.",
                    color = XenoraColors.TextSecondary,
                    fontSize = 11.sp,
                    lineHeight = 15.sp,
                )
            }
        }
        Spacer(Modifier.height(14.dp))
        ReleaseInfo.FEATURES.forEachIndexed { index, feature ->
            if (index > 0) Spacer(Modifier.height(9.dp))
            Row(verticalAlignment = Alignment.Top) {
                Icon(
                    Icons.Rounded.CheckCircle,
                    contentDescription = null,
                    tint = XenoraColors.Cyan,
                    modifier = Modifier.padding(top = 1.dp).size(14.dp),
                )
                Spacer(Modifier.width(8.dp))
                Text(
                    text = feature,
                    color = XenoraColors.TextSecondary,
                    fontSize = 12.sp,
                    lineHeight = 17.sp,
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}

@Composable
fun OptionsDialog(viewModel: XenoraViewModel, onDismiss: () -> Unit) {
    val prefs = viewModel.prefs
    XenoraDialog(
        kicker = "Preferences",
        title = "Processing preferences",
        onDismiss = onDismiss,
        footer = {
            PrimaryButton(
                text = "Done",
                onClick = onDismiss,
                modifier = Modifier.fillMaxWidth(),
                compact = true,
            )
        },
    ) {
        Text(
            text = "REPACK",
            color = XenoraColors.TextTertiary,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 1.4.sp,
        )
        XenoraSwitchRow(
            title = "Verify repack output",
            subtitle = "Re-open the patched archive and compare hashes. Keep this on unless you need raw speed.",
            checked = prefs.verifyRepack,
            onCheckedChange = { checked -> viewModel.updatePrefs { it.copy(verifyRepack = checked) } },
        )
        XenoraSwitchRow(
            title = "Fast repack levels",
            subtitle = "Try fewer compression levels. Faster, but some edited files may not fit their original slot.",
            checked = prefs.fastRepack,
            onCheckedChange = { checked -> viewModel.updatePrefs { it.copy(fastRepack = checked) } },
        )
        Spacer(Modifier.height(6.dp))
        Hairline()
        Spacer(Modifier.height(10.dp))
        Text(
            text = "DECOMPILE",
            color = XenoraColors.TextTertiary,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 1.4.sp,
        )
        XenoraSwitchRow(
            title = "Scan PAK_UNPACK for Lua",
            subtitle = "Also read .lua / .luac chunks inside extracted PAKs. Output is mirrored under PAK_UNPACK/<name>/… in LUA_UNPACK.",
            checked = prefs.includePakUnpack,
            onCheckedChange = { checked -> viewModel.updatePrefs { it.copy(includePakUnpack = checked) } },
        )
        Spacer(Modifier.height(4.dp))
        Hairline()
        Spacer(Modifier.height(10.dp))
        Text(
            text = "COMPILE",
            color = XenoraColors.TextTertiary,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 1.4.sp,
        )
        Spacer(Modifier.height(8.dp))
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            ChoiceChip(
                text = "PUBG Mobile",
                selected = prefs.luaMode == "pubg",
                onClick = { viewModel.updatePrefs { it.copy(luaMode = "pubg") } },
            )
            ChoiceChip(
                text = "Standard Lua 5.3",
                selected = prefs.luaMode == "standard",
                onClick = { viewModel.updatePrefs { it.copy(luaMode = "standard") } },
            )
        }
        Spacer(Modifier.height(7.dp))
        Text(
            text = if (prefs.luaMode == "pubg") {
                "PUBG Mobile format: stock Lua 5.3.6 output transformed with the inverse of the decompiler's PUBG layout. Device acceptance is not guaranteed — always test in-game."
            } else {
                "Standard Lua 5.3: plain little-endian Lua 5.3 bytecode accepted by stock interpreters."
            },
            color = XenoraColors.TextSecondary,
            fontSize = 11.sp,
            lineHeight = 16.sp,
        )
        Spacer(Modifier.height(10.dp))
        Hairline()
        Spacer(Modifier.height(4.dp))
        XenoraSwitchRow(
            title = "Completion sound",
            subtitle = "Play a short local tone when a task finishes or fails.",
            checked = prefs.soundEnabled,
            onCheckedChange = { checked -> viewModel.updatePrefs { it.copy(soundEnabled = checked) } },
        )
    }
}
