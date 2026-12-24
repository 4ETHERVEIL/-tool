package com.xenora.tool.core

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.widget.Toast

/** Copies the device UID to the system clipboard and shows a short toast. */
object UidClipboard {
    fun copy(context: Context, uid: String) {
        val value = uid.trim()
        if (value.isEmpty()) return
        val appContext = context.applicationContext
        val clipboard = appContext.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        val copied = runCatching {
            clipboard?.setPrimaryClip(ClipData.newPlainText("Xenora UID", value))
            clipboard != null
        }.getOrDefault(false)
        val message = if (copied) "UID disalin: $value" else "Gagal menyalin UID"
        Toast.makeText(appContext, message, Toast.LENGTH_SHORT).show()
    }
}
