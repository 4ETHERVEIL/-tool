package com.xenora.tool.ui.screens

import android.content.Context
import android.graphics.Matrix
import android.graphics.SurfaceTexture
import android.media.MediaPlayer
import android.net.Uri
import android.view.Surface
import android.view.TextureView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.unit.dp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import com.xenora.tool.R
import com.xenora.tool.ui.theme.XenoraColors

/**
 * Muted looping video banner shown at the top of the Studio start screen.
 *
 * Uses a [TextureView] (not VideoView/SurfaceView) so the frames composite
 * correctly with Compose on Android 12 and below, matching [SplashVideoScreen].
 */
@Composable
fun StudioBannerVideo(modifier: Modifier = Modifier) {
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    val videoUri = remember(context.packageName) {
        Uri.parse("android.resource://${context.packageName}/${R.raw.studio_video}")
    }
    var playerView by remember { mutableStateOf<StudioVideoView?>(null) }

    DisposableEffect(lifecycleOwner) {
        val observer = LifecycleEventObserver { _, event ->
            when (event) {
                Lifecycle.Event.ON_RESUME -> playerView?.resumePlayback()
                Lifecycle.Event.ON_PAUSE -> playerView?.pausePlayback()
                else -> Unit
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }

    AndroidView(
        modifier = modifier
            .fillMaxWidth()
            .aspectRatio(16f / 9f)
            .clip(RoundedCornerShape(20.dp))
            .background(XenoraColors.Surface),
        factory = { ctx ->
            StudioVideoView(ctx, videoUri).also { playerView = it }
        },
        onRelease = { released ->
            playerView = null
            released.releasePlayer()
        },
    )
}

private class StudioVideoView(
    context: Context,
    private val videoUri: Uri,
) : TextureView(context), TextureView.SurfaceTextureListener {

    private val playerContext: Context = context.applicationContext
    private var player: MediaPlayer? = null
    private var surface: Surface? = null
    private var videoWidth = 0
    private var videoHeight = 0
    private var prepared = false

    init {
        surfaceTextureListener = this
    }

    override fun onSurfaceTextureAvailable(st: SurfaceTexture, width: Int, height: Int) {
        if (player != null) return
        val mp = MediaPlayer()
        player = mp
        try {
            mp.setDataSource(playerContext, videoUri)
            val output = Surface(st)
            surface = output
            mp.setSurface(output)
            mp.isLooping = true
            mp.setVolume(0f, 0f)
            mp.setOnVideoSizeChangedListener { _, w, h ->
                videoWidth = w
                videoHeight = h
                applyFitCenter()
            }
            mp.setOnPreparedListener { preparedPlayer ->
                prepared = true
                videoWidth = preparedPlayer.videoWidth
                videoHeight = preparedPlayer.videoHeight
                applyFitCenter()
                preparedPlayer.start()
            }
            mp.setOnErrorListener { _, _, _ -> true }
            mp.prepareAsync()
        } catch (error: Exception) {
            releasePlayer()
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

    fun pausePlayback() {
        if (!prepared) return
        runCatching { player?.pause() }
    }

    fun resumePlayback() {
        if (!prepared) return
        runCatching {
            val mp = player
            if (mp != null && !mp.isPlaying) mp.start()
        }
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

    fun releasePlayer() {
        val activeSurface = surface
        val activePlayer = player
        surface = null
        player = null
        prepared = false
        runCatching { activePlayer?.setSurface(null) }
        runCatching { activeSurface?.release() }
        runCatching { activePlayer?.release() }
    }
}
