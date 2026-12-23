package com.xenora.tool.ui.components

import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.ErrorOutline
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.LinearProgressIndicator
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
import com.xenora.tool.core.UpdateInfo
import com.xenora.tool.core.UpdatePhase
import com.xenora.tool.ui.XenoraViewModel
import com.xenora.tool.ui.theme.XenoraColors
import com.xenora.tool.util.formatBytes
import kotlin.math.roundToInt

/**
 * Popup shown automatically when the latest GitHub release is newer than the
 * installed version. Downloading and installing happen inside the app; no
 * browser or GitHub link is opened.
 */
@Composable
fun UpdateDialog(viewModel: XenoraViewModel) {
    val info = viewModel.updateInfo ?: return
    val phase = viewModel.updatePhase
    val dismissible = phase != UpdatePhase.DOWNLOADING

    val kicker = when (phase) {
        UpdatePhase.DOWNLOADING -> "Mengunduh update"
        UpdatePhase.READY -> "Update siap dipasang"
        UpdatePhase.FAILED -> "Update gagal"
        else -> "Update tersedia"
    }
    val title = when (phase) {
        UpdatePhase.DOWNLOADING -> "Mengunduh versi ${info.version}"
        UpdatePhase.READY -> "Versi ${info.version} siap dipasang"
        UpdatePhase.FAILED -> "Gagal memperbarui"
        else -> "Versi ${info.version} tersedia"
    }

    XenoraDialog(
        kicker = kicker,
        title = title,
        onDismiss = { if (dismissible) viewModel.dismissUpdateDialog() },
        footer = {
            when (phase) {
                UpdatePhase.AVAILABLE -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    PrimaryButton(
                        text = "Update sekarang",
                        onClick = viewModel::startUpdateDownload,
                        modifier = Modifier.fillMaxWidth(),
                        icon = Icons.Rounded.Download,
                        compact = true,
                    )
                    SecondaryButton(
                        text = "Nanti",
                        onClick = viewModel::dismissUpdateDialog,
                        modifier = Modifier.fillMaxWidth(),
                        compact = true,
                    )
                }
                UpdatePhase.DOWNLOADING -> SecondaryButton(
                    text = "Batalkan",
                    onClick = viewModel::cancelUpdateDownload,
                    modifier = Modifier.fillMaxWidth(),
                    compact = true,
                )
                UpdatePhase.READY -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    PrimaryButton(
                        text = "Install sekarang",
                        onClick = viewModel::installDownloadedUpdate,
                        modifier = Modifier.fillMaxWidth(),
                        icon = Icons.Rounded.CheckCircle,
                        compact = true,
                    )
                    SecondaryButton(
                        text = "Tutup",
                        onClick = viewModel::dismissUpdateDialog,
                        modifier = Modifier.fillMaxWidth(),
                        compact = true,
                    )
                }
                UpdatePhase.FAILED -> Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    PrimaryButton(
                        text = "Coba unduh lagi",
                        onClick = viewModel::startUpdateDownload,
                        modifier = Modifier.fillMaxWidth(),
                        icon = Icons.Rounded.Refresh,
                        compact = true,
                    )
                    SecondaryButton(
                        text = "Nanti",
                        onClick = viewModel::dismissUpdateDialog,
                        modifier = Modifier.fillMaxWidth(),
                        compact = true,
                    )
                }
                else -> Unit
            }
        },
    ) {
        when (phase) {
            UpdatePhase.DOWNLOADING -> DownloadingBody(viewModel)
            UpdatePhase.READY -> ReadyBody(info, viewModel)
            UpdatePhase.FAILED -> FailedBody(viewModel)
            else -> AvailableBody(info)
        }
    }
}

@Composable
private fun AvailableBody(info: UpdateInfo) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        XenoraMark(size = 44)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f)) {
            Text(
                text = "Xenora Tool ${info.version}",
                color = XenoraColors.TextPrimary,
                fontSize = 15.sp,
                fontWeight = FontWeight.Bold,
            )
            Spacer(Modifier.height(3.dp))
            val sizeLabel = if (info.sizeBytes > 0L) " · ${formatBytes(info.sizeBytes)}" else ""
            Text(
                text = "Terpasang: versi ${BuildConfig.VERSION_NAME}$sizeLabel",
                color = XenoraColors.TextSecondary,
                fontSize = 11.sp,
                lineHeight = 15.sp,
            )
        }
    }
    Spacer(Modifier.height(13.dp))
    Text(
        text = "Unduh langsung di dalam aplikasi dengan bilah progres — setelah selesai, pemasang Android akan terbuka otomatis.",
        color = XenoraColors.TextSecondary,
        fontSize = 12.sp,
        lineHeight = 18.sp,
    )
    val highlights = conciseUpdateNotes(info)
    if (highlights.isNotEmpty()) {
        Spacer(Modifier.height(13.dp))
        Text(
            text = "RINGKASAN UPDATE",
            color = XenoraColors.TextTertiary,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 1.4.sp,
        )
        Spacer(Modifier.height(6.dp))
        val shape = RoundedCornerShape(14.dp)
        Text(
            text = highlights.joinToString("\n") { "• $it" },
            color = XenoraColors.TextSecondary,
            fontSize = 11.sp,
            lineHeight = 16.sp,
            modifier = Modifier
                .fillMaxWidth()
                .clip(shape)
                .background(XenoraColors.SurfaceRaised)
                .border(1.dp, XenoraColors.BorderSoft, shape)
                .padding(horizontal = 11.dp, vertical = 10.dp),
        )
    }
}

/** Keeps update notes short: at most four essential points, never a full changelog. */
private fun conciseUpdateNotes(info: UpdateInfo): List<String> {
    val bulletPrefixes = listOf("- ", "* ", "• ")
    val bullets = info.notes.lineSequence()
        .map { it.trim() }
        .filter { line -> bulletPrefixes.any { line.startsWith(it) } }
        .map { line -> line.drop(2).trim() }
        .filter { it.isNotEmpty() }
        .take(4)
        .toList()
    if (bullets.isNotEmpty()) return bullets

    val plainLines = info.notes.lineSequence()
        .map { it.trim() }
        .filter { it.isNotEmpty() && !it.endsWith(":") }
        .take(4)
        .toList()
    return plainLines.ifEmpty { ReleaseInfo.UPDATE_HIGHLIGHTS.take(4) }
}

@Composable
private fun DownloadingBody(viewModel: XenoraViewModel) {
    val progress = viewModel.updateProgress.coerceIn(0f, 1f)
    val downloaded = viewModel.updateDownloadedBytes
    val total = viewModel.updateTotalBytes
    val percent = (progress * 100f).roundToInt().coerceIn(0, 100)

    Text(
        text = "Mengunduh APK update langsung dari server rilis. Biarkan aplikasi tetap terbuka sampai unduhan selesai — pemasangan akan dimulai otomatis.",
        color = XenoraColors.TextSecondary,
        fontSize = 12.sp,
        lineHeight = 18.sp,
    )
    Spacer(Modifier.height(16.dp))
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = "PROGRES UNDUHAN",
            color = XenoraColors.TextTertiary,
            fontSize = 10.sp,
            fontWeight = FontWeight.SemiBold,
            letterSpacing = 1.4.sp,
        )
        Text(
            text = if (total > 0L) "$percent%" else formatBytes(downloaded),
            color = XenoraColors.Cyan,
            fontFamily = FontFamily.Monospace,
            fontSize = 12.sp,
            fontWeight = FontWeight.Bold,
        )
    }
    Spacer(Modifier.height(9.dp))
    val barModifier = Modifier
        .fillMaxWidth()
        .height(7.dp)
        .clip(RoundedCornerShape(50))
    if (total > 0L) {
        LinearProgressIndicator(
            progress = { progress },
            modifier = barModifier,
            color = XenoraColors.Cyan,
            trackColor = XenoraColors.SurfaceHigh,
        )
    } else {
        LinearProgressIndicator(
            modifier = barModifier,
            color = XenoraColors.Cyan,
            trackColor = XenoraColors.SurfaceHigh,
        )
    }
    Spacer(Modifier.height(9.dp))
    Text(
        text = if (total > 0L) {
            "${formatBytes(downloaded)} / ${formatBytes(total)}"
        } else {
            "Terunduh: ${formatBytes(downloaded)}"
        },
        color = XenoraColors.TextSecondary,
        fontFamily = FontFamily.Monospace,
        fontSize = 11.sp,
    )
}

@Composable
private fun ReadyBody(info: UpdateInfo, viewModel: XenoraViewModel) {
    val bytes = if (viewModel.updateDownloadedBytes > 0L) {
        viewModel.updateDownloadedBytes
    } else {
        info.sizeBytes
    }
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(
            modifier = Modifier
                .size(38.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(XenoraColors.Success.copy(alpha = 0.10f))
                .border(1.dp, XenoraColors.Success.copy(alpha = 0.3f), RoundedCornerShape(12.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                Icons.Rounded.CheckCircle,
                contentDescription = null,
                tint = XenoraColors.Success,
                modifier = Modifier.size(20.dp),
            )
        }
        Spacer(Modifier.width(11.dp))
        Column(Modifier.weight(1f)) {
            Text(
                text = "Download selesai · ${formatBytes(bytes)}",
                color = XenoraColors.TextPrimary,
                fontSize = 14.sp,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(Modifier.height(2.dp))
            Text(
                text = "APK versi ${info.version} sudah tersimpan di perangkat.",
                color = XenoraColors.TextSecondary,
                fontSize = 11.sp,
                lineHeight = 15.sp,
            )
        }
    }
    Spacer(Modifier.height(12.dp))
    Text(
        text = "Pemasang paket Android akan terbuka untuk memasang update. Jika diminta, izinkan Xenora Tool memasang aplikasi. Setelah izin diberikan dan kembali ke aplikasi, pemasangan dilanjutkan otomatis.",
        color = XenoraColors.TextSecondary,
        fontSize = 12.sp,
        lineHeight = 18.sp,
    )
}

@Composable
private fun FailedBody(viewModel: XenoraViewModel) {
    Row(verticalAlignment = Alignment.CenterVertically) {
        Box(
            modifier = Modifier
                .size(38.dp)
                .clip(RoundedCornerShape(12.dp))
                .background(XenoraColors.Danger.copy(alpha = 0.10f))
                .border(1.dp, XenoraColors.Danger.copy(alpha = 0.3f), RoundedCornerShape(12.dp)),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                Icons.Rounded.ErrorOutline,
                contentDescription = null,
                tint = XenoraColors.Danger,
                modifier = Modifier.size(20.dp),
            )
        }
        Spacer(Modifier.width(11.dp))
        Text(
            text = "Update belum berhasil",
            color = XenoraColors.TextPrimary,
            fontSize = 14.sp,
            fontWeight = FontWeight.SemiBold,
            modifier = Modifier.weight(1f),
        )
    }
    Spacer(Modifier.height(12.dp))
    Text(
        text = viewModel.updateError
            ?: "Terjadi kesalahan saat memproses update. Periksa koneksi internet lalu coba lagi.",
        color = XenoraColors.TextSecondary,
        fontSize = 12.sp,
        lineHeight = 18.sp,
    )
}
