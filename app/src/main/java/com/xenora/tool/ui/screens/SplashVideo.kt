package com.xenora.tool.ui.screens

import android.app.Activity
import android.net.Uri
import android.widget.VideoView
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat
import com.xenora.tool.R

/**
 * Full-screen video splash shown once per cold start.
 *
 * The bundled clip plays once (muted) on a black background and the main UI is
 * revealed when it finishes. Tapping anywhere or pressing Back skips it, and
 * any playback error falls through to the app instead of blocking launch.
 */
@Composable
fun SplashVideoScreen(
    onFinished: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val context = LocalContext.current
    val currentOnFinished by rememberUpdatedState(onFinished)
    val videoUri = remember(context.packageName) {
        Uri.parse("android.resource://${context.packageName}/${R.raw.splash_video}")
    }
    val window = (context as? Activity)?.window

    BackHandler { currentOnFinished() }

    DisposableEffect(window) {
        if (window == null) {
            onDispose { }
        } else {
            // Hide the system bars while the video plays, then restore them
            // when the splash leaves the composition.
            val controller = WindowCompat.getInsetsController(window, window.decorView)
            controller.systemBarsBehavior =
                WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            controller.hide(WindowInsetsCompat.Type.systemBars())
            onDispose {
                controller.show(WindowInsetsCompat.Type.systemBars())
            }
        }
    }

    Box(
        modifier = modifier
            .fillMaxSize()
            .background(Color.Black),
        contentAlignment = Alignment.Center,
    ) {
        AndroidView(
            modifier = Modifier.fillMaxSize(),
            factory = { ctx ->
                VideoView(ctx).apply {
                    setBackgroundColor(android.graphics.Color.BLACK)
                    setVideoURI(videoUri)
                    setOnPreparedListener { player ->
                        player.isLooping = false
                        player.setVolume(0f, 0f)
                        start()
                    }
                    setOnCompletionListener { currentOnFinished() }
                    setOnErrorListener { _, _, _ ->
                        currentOnFinished()
                        true
                    }
                }
            },
        )
        // Transparent layer on top of the VideoView so any tap reliably skips.
        Box(
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(Unit) {
                    detectTapGestures { currentOnFinished() }
                },
        )
    }
}
