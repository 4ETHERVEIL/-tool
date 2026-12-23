package com.xenora.tool.ui.screens

import android.app.Activity
import android.content.Context
import android.graphics.Matrix
import android.graphics.SurfaceTexture
import android.media.MediaPlayer
import android.net.Uri
import android.view.Surface
import android.view.TextureView
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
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
import kotlinx.coroutines.delay

/**
 * Full-screen video splash shown once per cold start.
 *
 * The bundled clip plays once (muted) on a black background and the main UI is
 * revealed when it finishes. Tapping anywhere or pressing Back skips it, and
 * any playback error or safety timeout falls through to the app instead of
 * blocking launch.
 *
 * Rendering uses a [TextureView] instead of a [android.widget.VideoView]
 * (SurfaceView): on Android 12 and below a SurfaceView hosted through
 * `AndroidView` can play audio/advance playback while staying black because
 * the SurfaceView surface sits behind the Compose content. A TextureView is
 * composited with the window, so the frames are always visible.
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

    // Safety net: never leave the user stuck on a black screen if playback
    // fails silently on an unusual device. The clip is 16.7 s long.
    LaunchedEffect(Unit) {
        delay(25_000)
        currentOnFinished()
    }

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
                SplashVideoView(
                    context = ctx,
                    videoUri = videoUri,
                    onFinished = { currentOnFinished() },
                )
            },
        )
        // Transparent layer on top of the video so any tap reliably skips.
        Box(
            modifier = Modifier
                .fillMaxSize()
                .pointerInput(Unit) {
                    detectTapGestures { currentOnFinished() }
                },
        )
    }
}

/**
 * TextureView-backed one-shot, muted video player that scales the clip to fit
 * the screen (letterboxed, aspect ratio preserved) and reports completion or
 * failure exactly once.
 */
private class SplashVideoView(
    context: Context,
    private val videoUri: Uri,
    private val onFinished: () -> Unit,
) : TextureView(context), TextureView.SurfaceTextureListener {

    private val playerContext: Context = context.applicationContext
    private var player: MediaPlayer? = null
    private var surface: Surface? = null
    private var videoWidth = 0
    private var videoHeight = 0
    private var finished = false

    init {
        surfaceTextureListener = this
    }

    override fun onSurfaceTextureAvailable(st: SurfaceTexture, width: Int, height: Int) {
        if (finished || player != null) return
        val mp = MediaPlayer()
        player = mp
        try {
            mp.setDataSource(playerContext, videoUri)
            val output = Surface(st)
            surface = output
            mp.setSurface(output)
            mp.isLooping = false
            mp.setVolume(0f, 0f)
            mp.setOnVideoSizeChangedListener { _, w, h ->
                videoWidth = w
                videoHeight = h
                applyFitCenter()
            }
            mp.setOnPreparedListener { prepared ->
                videoWidth = prepared.videoWidth
                videoHeight = prepared.videoHeight
                applyFitCenter()
                prepared.start()
            }
            mp.setOnCompletionListener { finish() }
            mp.setOnErrorListener { _, _, _ ->
                finish()
                true
            }
            mp.prepareAsync()
        } catch (error: Exception) {
            finish()
        }
    }

    override fun onSurfaceTextureSizeChanged(st: SurfaceTexture, width: Int, height: Int) {
        applyFitCenter()
    }

    override fun onSurfaceTextureDestroyed(st: SurfaceTexture): Boolean {
        releasePlayer()
        return true
    }

    override fun onSurfaceTextureUpdated(st: SurfaceTexture) = Unit

    override fun onDetachedFromWindow() {
        releasePlayer()
        super.onDetachedFromWindow()
    }

    private fun finish() {
        if (finished) return
        finished = true
        post { onFinished() }
    }

    private fun applyFitCenter() {
        if (videoWidth <= 0 || videoHeight <= 0 || width == 0 || height == 0) return
        val viewWidth = width.toFloat()
        val viewHeight = height.toFloat()
        val scale = minOf(viewWidth / videoWidth, viewHeight / videoHeight)
        val matrix = Matrix()
        matrix.setScale(
            (videoWidth * scale) / viewWidth,
            (videoHeight * scale) / viewHeight,
            viewWidth / 2f,
            viewHeight / 2f,
        )
        setTransform(matrix)
    }

    private fun releasePlayer() {
        val activeSurface = surface
        val activePlayer = player
        surface = null
        player = null
        runCatching { activePlayer?.setSurface(null) }
        runCatching { activeSurface?.release() }
        runCatching { activePlayer?.release() }
    }
}
