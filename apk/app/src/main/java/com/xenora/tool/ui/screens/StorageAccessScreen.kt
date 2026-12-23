package com.xenora.tool.ui.screens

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
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.FolderOpen
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material.icons.rounded.Shield
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.xenora.tool.core.WorkspacePaths
import com.xenora.tool.ui.XenoraViewModel
import com.xenora.tool.ui.components.BodyText
import com.xenora.tool.ui.components.Kicker
import com.xenora.tool.ui.components.MonoText
import com.xenora.tool.ui.components.PrimaryButton
import com.xenora.tool.ui.components.SecondaryButton
import com.xenora.tool.ui.components.XenoraCard
import com.xenora.tool.ui.components.XenoraMark
import com.xenora.tool.ui.theme.XenoraColors

/**
 * Blocking first-run gate: the app cannot enter the main UI until shared
 * storage access is granted. Re-checks automatically whenever the activity
 * resumes (for example after returning from the system All files access page).
 */
@Composable
fun StorageAccessScreen(
    viewModel: XenoraViewModel,
    onRequestStorage: () -> Unit,
) {
    val lifecycleOwner = LocalLifecycleOwner.current
    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                viewModel.refreshStorageAndWorkspace()
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(XenoraColors.Ink)
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(horizontal = 22.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState()),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            XenoraMark(size = 64)
            Spacer(Modifier.height(18.dp))
            Kicker("Storage access")
            Spacer(Modifier.height(8.dp))
            Text(
                text = "Aktifkan akses storage dulu.",
                color = XenoraColors.TextPrimary,
                fontSize = 24.sp,
                fontWeight = FontWeight.Bold,
                lineHeight = 29.sp,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(8.dp))
            BodyText(
                text = "Xenora Tool membutuhkan All files access untuk membuat dan mengelola enam folder workspace di /storage/emulated/0/XENORA/. Aplikasi tidak dapat masuk sebelum akses ini diaktifkan.",
                color = XenoraColors.TextSecondary,
                fontSize = 13,
                lineHeight = 19,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(16.dp))
            XenoraCard(
                modifier = Modifier.fillMaxWidth(),
                borderColor = XenoraColors.Cyan.copy(alpha = 0.28f),
            ) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Icon(
                        Icons.Rounded.FolderOpen,
                        contentDescription = null,
                        tint = XenoraColors.Cyan,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(Modifier.width(8.dp))
                    MonoText(
                        text = "/storage/emulated/0/XENORA/",
                        color = XenoraColors.CyanSoft,
                        fontSize = 11,
                        fontWeight = FontWeight.Bold,
                    )
                }
                Spacer(Modifier.height(10.dp))
                WorkspacePaths.FOLDERS.chunked(2).forEachIndexed { index, rowFolders ->
                    if (index > 0) Spacer(Modifier.height(6.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        rowFolders.forEach { folder ->
                            Text(
                                text = folder,
                                color = XenoraColors.TextSecondary,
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
            }
            Spacer(Modifier.height(18.dp))
            PrimaryButton(
                text = "Review storage access",
                onClick = onRequestStorage,
                modifier = Modifier.fillMaxWidth(),
                icon = Icons.Rounded.Shield,
            )
            Spacer(Modifier.height(10.dp))
            SecondaryButton(
                text = "Cek ulang",
                onClick = { viewModel.refreshStorageAndWorkspace() },
                modifier = Modifier.fillMaxWidth(),
                icon = Icons.Rounded.Refresh,
                compact = true,
            )
            Spacer(Modifier.height(10.dp))
            BodyText(
                text = "Di Android 11+, aktifkan \"Allow access to manage all files\" lalu kembali ke aplikasi. Aplikasi akan otomatis masuk setelah akses diberikan.",
                color = XenoraColors.TextTertiary,
                fontSize = 11,
                lineHeight = 16,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}
