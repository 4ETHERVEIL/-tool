package com.xenora.tool.ui.components

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.GridView
import androidx.compose.material.icons.rounded.Settings
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xenora.tool.BuildConfig
import com.xenora.tool.R
import com.xenora.tool.core.EngineStatus
import com.xenora.tool.core.MainTab
import com.xenora.tool.core.UidClipboard
import com.xenora.tool.ui.XenoraViewModel
import com.xenora.tool.ui.theme.XenoraColors

/** Xenora X mark from the app icon, shown in the header and welcome dialog. */
@Composable
fun XenoraMark(modifier: Modifier = Modifier, size: Int = 40) {
    val shape = RoundedCornerShape(13.dp)
    Box(
        modifier = modifier
            .size(size.dp)
            .clip(shape)
            .background(XenoraColors.SurfaceRaised)
            .border(1.dp, XenoraColors.Border, shape),
        contentAlignment = Alignment.Center,
    ) {
        Image(
            painter = painterResource(R.drawable.ic_xenora_x),
            contentDescription = null,
            modifier = Modifier.size((size * 0.72f).dp),
        )
    }
}

@Composable
fun XenoraHeader(viewModel: XenoraViewModel) {
    val context = LocalContext.current
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(XenoraColors.Ink)
            .statusBarsPadding()
            .padding(start = 18.dp, end = 18.dp, top = 10.dp, bottom = 10.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            XenoraMark(size = 40)
            Spacer(Modifier.width(11.dp))
            Column(Modifier.weight(1f)) {
                Text(
                    text = "XENORA TOOL",
                    color = XenoraColors.TextPrimary,
                    fontSize = 16.sp,
                    fontWeight = FontWeight.Bold,
                    letterSpacing = 1.3.sp,
                )
                Spacer(Modifier.height(3.dp))
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Box(
                        Modifier
                            .size(5.dp)
                            .clip(RoundedCornerShape(50))
                            .background(XenoraColors.TextTertiary)
                    )
                    Spacer(Modifier.width(5.dp))
                    Text(
                        text = "LOCAL WORKSPACE",
                        color = XenoraColors.TextSecondary,
                        fontSize = 9.sp,
                        fontWeight = FontWeight.SemiBold,
                        letterSpacing = 1.4.sp,
                    )
                    Spacer(Modifier.width(8.dp))
                    VersionBadge(BuildConfig.VERSION_NAME)
                }
            }
            Spacer(Modifier.width(8.dp))
            Column(horizontalAlignment = Alignment.End) {
                Text(
                    text = "UID · SALIN",
                    color = XenoraColors.TextTertiary,
                    fontSize = 8.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 1.0.sp,
                )
                Spacer(Modifier.height(3.dp))
                val uidShape = RoundedCornerShape(9.dp)
                Row(
                    modifier = Modifier
                        .clip(uidShape)
                        .background(XenoraColors.SurfaceRaised)
                        .border(1.dp, XenoraColors.Border, uidShape)
                        .clickable { UidClipboard.copy(context, viewModel.deviceUid) }
                        .padding(horizontal = 8.dp, vertical = 5.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = viewModel.deviceUid,
                        color = XenoraColors.CyanSoft,
                        fontFamily = FontFamily.Monospace,
                        fontSize = 10.sp,
                        fontWeight = FontWeight.Bold,
                        maxLines = 1,
                    )
                    Spacer(Modifier.width(5.dp))
                    Icon(
                        Icons.Rounded.ContentCopy,
                        contentDescription = "Salin UID",
                        tint = XenoraColors.CyanSoft,
                        modifier = Modifier.size(12.dp),
                    )
                }
            }
        }

        Spacer(Modifier.height(10.dp))

        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            val engineColor = when (viewModel.engineStatus) {
                is EngineStatus.Ready -> XenoraColors.Success
                is EngineStatus.Checking -> XenoraColors.TextSecondary
                is EngineStatus.Unavailable -> XenoraColors.Danger
            }
            val engineText = when (val status = viewModel.engineStatus) {
                is EngineStatus.Ready -> "Engine ${status.version.version} · ${status.version.lua}"
                is EngineStatus.Checking -> "Checking native engine…"
                is EngineStatus.Unavailable -> "Engine unavailable"
            }
            StatusPill(
                text = engineText,
                color = engineColor,
                modifier = Modifier.weight(1f),
            )
            val storageColor = when {
                viewModel.workspaceRoot != null && !viewModel.usingFallback -> XenoraColors.Success
                viewModel.usingFallback -> XenoraColors.Warning
                else -> XenoraColors.TextSecondary
            }
            val storageText = when {
                viewModel.workspaceRoot != null && !viewModel.usingFallback -> "XENORA READY"
                viewModel.usingFallback -> "APP FALLBACK"
                else -> "PREPARING"
            }
            StatusPill(text = storageText, color = storageColor)
        }
    }
}

@Composable
fun XenoraBottomBar(
    selected: MainTab,
    onSelect: (MainTab) -> Unit,
) {
    Column(Modifier.fillMaxWidth().background(XenoraColors.Ink)) {
        Hairline()
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .navigationBarsPadding()
                .padding(horizontal = 14.dp, vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            MainTab.entries.forEach { tab ->
                val active = tab == selected
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .clip(RoundedCornerShape(16.dp))
                        .background(if (active) XenoraColors.SurfaceRaised else Color.Transparent)
                        .clickable { onSelect(tab) }
                        .padding(vertical = 8.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Box(
                        modifier = Modifier
                            .size(width = 42.dp, height = 28.dp)
                            .clip(RoundedCornerShape(10.dp))
                            .background(if (active) XenoraColors.Cyan.copy(alpha = 0.10f) else Color.Transparent),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = when (tab) {
                                MainTab.STUDIO -> Icons.Rounded.GridView
                                MainTab.FILES -> Icons.Rounded.FolderOpen
                                MainTab.SETTINGS -> Icons.Rounded.Settings
                            },
                            contentDescription = tab.label,
                            tint = if (active) XenoraColors.Cyan else XenoraColors.TextTertiary,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                    Spacer(Modifier.height(4.dp))
                    Text(
                        text = tab.label,
                        color = if (active) XenoraColors.Cyan else XenoraColors.TextSecondary,
                        fontSize = 10.sp,
                        fontWeight = if (active) FontWeight.Bold else FontWeight.Medium,
                        letterSpacing = 0.4.sp,
                    )
                }
            }
        }
    }
}
