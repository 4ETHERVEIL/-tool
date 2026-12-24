package com.xenora.tool.ui.components

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.sp
import com.xenora.tool.core.DeviceAnnouncement
import com.xenora.tool.ui.theme.XenoraColors

/** One-time dialog for the latest active announcement sent by the admin panel. */
@Composable
fun AnnouncementDialog(
    announcement: DeviceAnnouncement,
    onDismiss: () -> Unit,
) {
    XenoraDialog(
        kicker = "Pengumuman",
        title = announcement.title,
        onDismiss = onDismiss,
        footer = {
            PrimaryButton(
                text = "Tutup",
                onClick = onDismiss,
                modifier = Modifier.fillMaxWidth(),
                compact = true,
            )
        },
    ) {
        Text(
            text = announcement.body,
            color = XenoraColors.TextSecondary,
            fontSize = 13.sp,
            lineHeight = 19.sp,
        )
    }
}
