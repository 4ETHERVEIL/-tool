package com.xenora.tool.ui.screens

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
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Lock
import androidx.compose.material.icons.rounded.Schedule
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xenora.tool.core.UidClipboard
import com.xenora.tool.ui.components.BodyText
import com.xenora.tool.ui.components.Kicker
import com.xenora.tool.ui.components.PrimaryButton
import com.xenora.tool.ui.theme.XenoraColors
import kotlinx.coroutines.delay
import java.time.Duration
import java.time.Instant
import java.time.OffsetDateTime
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.util.Locale

/**
 * Non-dismissible screen shown while the admin has blocked this device's UID.
 * Heartbeat polling keeps running in the background so unblocking restores
 * the app automatically.
 */
@Composable
fun DeviceBlockedScreen(
    uid: String,
    blockedUntil: String?,
    blockedReason: String,
    onClose: () -> Unit,
) {
    // Back is consumed so the blocked screen cannot be skipped.
    BackHandler { }
    val context = LocalContext.current
    val temporary = !blockedUntil.isNullOrBlank()
    val expiryLabel = remember(blockedUntil) {
        blockedUntil?.let(::formatBlockedUntil)
    }
    val remainingLabel = rememberRemainingTime(blockedUntil)
    val description = if (temporary) {
        if (expiryLabel != null) {
            "Akses Xenora Tool untuk perangkat ini diblokir sementara sampai $expiryLabel. Aplikasi akan terbuka otomatis setelah waktu ban habis."
        } else {
            "Akses Xenora Tool untuk perangkat ini diblokir sementara. Aplikasi akan terbuka otomatis setelah waktu ban habis."
        }
    } else {
        "Akses Xenora Tool untuk perangkat ini telah diblokir permanen oleh admin. Hubungi admin untuk membuka blokir."
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(XenoraColors.Ink)
            .statusBarsPadding()
            .navigationBarsPadding()
            .padding(horizontal = 24.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .verticalScroll(rememberScrollState())
                .padding(vertical = 20.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            Box(
                modifier = Modifier
                    .size(64.dp)
                    .clip(RoundedCornerShape(20.dp))
                    .background(XenoraColors.Danger.copy(alpha = 0.10f))
                    .border(
                        1.dp,
                        XenoraColors.Danger.copy(alpha = 0.35f),
                        RoundedCornerShape(20.dp),
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    Icons.Rounded.Lock,
                    contentDescription = null,
                    tint = XenoraColors.Danger,
                    modifier = Modifier.size(30.dp),
                )
            }
            Spacer(Modifier.height(18.dp))
            Kicker(
                if (temporary) "Akses diblokir sementara" else "Akses diblokir permanen",
                color = XenoraColors.Danger,
            )
            Spacer(Modifier.height(8.dp))
            Text(
                text = "Perangkat ini diblokir",
                color = XenoraColors.TextPrimary,
                fontSize = 22.sp,
                lineHeight = 27.sp,
                fontWeight = FontWeight.Bold,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(10.dp))
            BodyText(
                text = description,
                color = XenoraColors.TextSecondary,
                fontSize = 13,
                lineHeight = 19,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(16.dp))
            val cardShape = RoundedCornerShape(12.dp)
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(cardShape)
                    .background(XenoraColors.SurfaceRaised)
                    .border(1.dp, XenoraColors.BorderSoft, cardShape)
                    .padding(horizontal = 12.dp, vertical = 10.dp),
            ) {
                Text(
                    text = "ALASAN BAN",
                    color = XenoraColors.TextTertiary,
                    fontSize = 9.sp,
                    fontWeight = FontWeight.SemiBold,
                    letterSpacing = 1.1.sp,
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    text = blockedReason.trim().ifBlank { "Diblokir oleh admin" },
                    color = XenoraColors.TextPrimary,
                    fontSize = 13.sp,
                    lineHeight = 18.sp,
                    fontWeight = FontWeight.Medium,
                )
            }
            if (temporary) {
                Spacer(Modifier.height(10.dp))
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clip(cardShape)
                        .background(XenoraColors.Danger.copy(alpha = 0.08f))
                        .border(1.dp, XenoraColors.Danger.copy(alpha = 0.25f), cardShape)
                        .padding(horizontal = 12.dp, vertical = 10.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Icon(
                        Icons.Rounded.Schedule,
                        contentDescription = null,
                        tint = XenoraColors.Danger,
                        modifier = Modifier.size(16.dp),
                    )
                    Spacer(Modifier.width(9.dp))
                    Column(Modifier.weight(1f)) {
                        Text(
                            text = "SISA WAKTU",
                            color = XenoraColors.TextTertiary,
                            fontSize = 9.sp,
                            fontWeight = FontWeight.SemiBold,
                            letterSpacing = 1.1.sp,
                        )
                        Spacer(Modifier.height(3.dp))
                        Text(
                            text = remainingLabel ?: expiryLabel ?: "Sedang dihitung…",
                            color = XenoraColors.TextPrimary,
                            fontSize = 13.sp,
                            lineHeight = 18.sp,
                            fontWeight = FontWeight.Bold,
                        )
                    }
                }
            }
            Spacer(Modifier.height(16.dp))
            val uidShape = RoundedCornerShape(12.dp)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(uidShape)
                    .background(XenoraColors.SurfaceRaised)
                    .border(1.dp, XenoraColors.BorderSoft, uidShape)
                    .clickable { UidClipboard.copy(context, uid) }
                    .padding(horizontal = 12.dp, vertical = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "UID  $uid",
                    color = XenoraColors.CyanSoft,
                    fontFamily = FontFamily.Monospace,
                    fontSize = 12.sp,
                    fontWeight = FontWeight.Bold,
                    modifier = Modifier.weight(1f),
                )
                Icon(
                    Icons.Rounded.ContentCopy,
                    contentDescription = "Salin UID",
                    tint = XenoraColors.CyanSoft,
                    modifier = Modifier.size(15.dp),
                )
                Spacer(Modifier.width(5.dp))
                Text(
                    text = "Salin",
                    color = XenoraColors.CyanSoft,
                    fontSize = 11.sp,
                    fontWeight = FontWeight.SemiBold,
                )
            }
            Spacer(Modifier.height(20.dp))
            PrimaryButton(
                text = "Tutup aplikasi",
                onClick = onClose,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(10.dp))
            BodyText(
                text = "Status perangkat dicek otomatis setiap 60 detik.",
                color = XenoraColors.TextTertiary,
                fontSize = 11,
                lineHeight = 16,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}

@Composable
private fun rememberRemainingTime(blockedUntil: String?): String? {
    val expiry = remember(blockedUntil) { parseBlockedInstant(blockedUntil) }
    var now by remember { mutableStateOf(Instant.now()) }
    LaunchedEffect(expiry) {
        if (expiry == null) return@LaunchedEffect
        while (true) {
            now = Instant.now()
            if (!expiry.isAfter(now)) break
            delay(1000L)
        }
    }
    return expiry?.let { formatRemaining(it, now) }
}

private fun formatRemaining(expiry: Instant, now: Instant): String {
    val totalSeconds = Duration.between(now, expiry).seconds
    if (totalSeconds <= 0L) return "Waktu habis, membuka akses…"
    val days = totalSeconds / 86_400
    val hours = (totalSeconds % 86_400) / 3_600
    val minutes = (totalSeconds % 3_600) / 60
    val seconds = totalSeconds % 60
    return when {
        days > 0 -> "$days hari $hours jam"
        hours > 0 -> "$hours jam $minutes menit"
        minutes > 0 -> "$minutes menit $seconds detik"
        else -> "$seconds detik"
    }
}

private fun parseBlockedInstant(raw: String?): Instant? {
    if (raw.isNullOrBlank()) return null
    return runCatching { OffsetDateTime.parse(raw).toInstant() }.getOrNull()
        ?: runCatching { Instant.parse(raw) }.getOrNull()
}

private fun formatBlockedUntil(raw: String): String? {
    val instant = parseBlockedInstant(raw) ?: return null
    val formatter = DateTimeFormatter
        .ofPattern("dd MMM yyyy, HH:mm", Locale("id", "ID"))
        .withZone(ZoneId.systemDefault())
    return formatter.format(instant)
}
