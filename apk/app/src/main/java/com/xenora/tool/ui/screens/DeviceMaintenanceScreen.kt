package com.xenora.tool.ui.screens

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Build
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.xenora.tool.core.DeviceStateStore
import com.xenora.tool.ui.components.BodyText
import com.xenora.tool.ui.components.Kicker
import com.xenora.tool.ui.components.PrimaryButton
import com.xenora.tool.ui.theme.XenoraColors

/**
 * Non-dismissible screen shown while the admin enables global maintenance mode.
 * Heartbeat polling keeps running so the app resumes automatically once the
 * admin turns maintenance off.
 */
@Composable
fun DeviceMaintenanceScreen(
    message: String,
    onClose: () -> Unit,
) {
    // Back is consumed so the maintenance screen cannot be skipped.
    BackHandler { }

    val body = message.trim().ifBlank { DeviceStateStore.DEFAULT_MAINTENANCE_MESSAGE }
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
                    .background(XenoraColors.Warning.copy(alpha = 0.10f))
                    .border(
                        1.dp,
                        XenoraColors.Warning.copy(alpha = 0.35f),
                        RoundedCornerShape(20.dp),
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    Icons.Rounded.Build,
                    contentDescription = null,
                    tint = XenoraColors.Warning,
                    modifier = Modifier.size(30.dp),
                )
            }
            Spacer(Modifier.height(18.dp))
            Kicker("Sedang maintenance", color = XenoraColors.Warning)
            Spacer(Modifier.height(8.dp))
            Text(
                text = "Xenora Tool sedang maintenance",
                color = XenoraColors.TextPrimary,
                fontSize = 22.sp,
                lineHeight = 27.sp,
                fontWeight = FontWeight.Bold,
                textAlign = TextAlign.Center,
            )
            Spacer(Modifier.height(10.dp))
            BodyText(
                text = body,
                color = XenoraColors.TextSecondary,
                fontSize = 13,
                lineHeight = 19,
                modifier = Modifier.fillMaxWidth(),
            )
            Spacer(Modifier.height(16.dp))
            val noteShape = RoundedCornerShape(12.dp)
            BodyText(
                text = "Aplikasi akan terbuka kembali otomatis setelah maintenance selesai. Status dicek setiap 60 detik.",
                color = XenoraColors.TextTertiary,
                fontSize = 11,
                lineHeight = 16,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(noteShape)
                    .background(XenoraColors.SurfaceRaised)
                    .border(1.dp, XenoraColors.BorderSoft, noteShape)
                    .padding(horizontal = 12.dp, vertical = 10.dp),
            )
            Spacer(Modifier.height(20.dp))
            PrimaryButton(
                text = "Tutup aplikasi",
                onClick = onClose,
                modifier = Modifier.fillMaxWidth(),
            )
        }
    }
}
