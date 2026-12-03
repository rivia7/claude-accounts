package com.cca.remote.ui

import android.os.Handler
import android.os.Looper
import android.util.Size
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.lifecycle.awaitInstance
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.viewinterop.AndroidView
import androidx.lifecycle.compose.LocalLifecycleOwner
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.launch
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean

/**
 * 相机扫二维码（iPhone 用 VisionKit）：CameraX 取景、ZXing 认（不经 Google 的 ML Kit）。只认二维码，认出一个就交出去、不再认。
 * 白底黑码、黑底白码（终端里打出来的二维码在深色背景上是反的）都认
 */
@Composable
fun Scanner(onFound: (String) -> Unit, modifier: Modifier = Modifier) {
    val ctx = LocalContext.current
    val owner = LocalLifecycleOwner.current
    val scope = rememberCoroutineScope()
    val found by rememberUpdatedState(onFound)
    var broken by remember { mutableStateOf(false) }
    if (broken) {
        Box(modifier.background(palette.tile), contentAlignment = Alignment.Center) {
            Text("无法打开相机，请使用下方的「粘贴」。", style = Type.callout, color = palette.secondary)
        }
        return
    }
    val view = remember {
        PreviewView(ctx).apply {
            scaleType = PreviewView.ScaleType.FILL_CENTER
            // TextureView：裁成圆角、和别的内容叠在一起时画得对
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
        }
    }
    AndroidView(factory = { view }, modifier = modifier)
    DisposableEffect(owner) {
        val worker = Executors.newSingleThreadExecutor()
        val done = AtomicBoolean(false)
        val main = Handler(Looper.getMainLooper())
        var provider: ProcessCameraProvider? = null
        val job = scope.launch {
            try {
                val p = ProcessCameraProvider.awaitInstance(ctx)
                provider = p
                val preview = Preview.Builder().build()
                preview.setSurfaceProvider(view.surfaceProvider)
                val analysis = ImageAnalysis.Builder()
                    .setResolutionSelector(
                        ResolutionSelector.Builder()
                            .setResolutionStrategy(ResolutionStrategy(Size(1280, 720), ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER))
                            .build(),
                    )
                    .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                    .build()
                analysis.setAnalyzer(worker, QrAnalyzer { text -> if (done.compareAndSet(false, true)) main.post { found(text) } })
                val selector = if (p.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) CameraSelector.DEFAULT_BACK_CAMERA else CameraSelector.DEFAULT_FRONT_CAMERA
                p.unbindAll()
                p.bindToLifecycle(owner, selector, preview, analysis)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                broken = true
            }
        }
        onDispose {
            job.cancel()
            provider?.unbindAll()
            worker.shutdown()
        }
    }
}

/** 一帧一帧交给 QrReader（Qr.kt）认：只用亮度那一面（YUV 的 Y） */
private class QrAnalyzer(private val found: (String) -> Unit) : ImageAnalysis.Analyzer {
    private val reader = QrReader()
    private var buf = ByteArray(0)

    override fun analyze(image: ImageProxy) {
        try {
            val plane = image.planes[0]
            val stride = plane.rowStride
            val w = image.width
            val h = image.height
            val need = stride * h
            if (buf.size != need) buf = ByteArray(need)
            val b = plane.buffer
            b.rewind()
            // 最后一行可能没补齐到 rowStride：有多少拿多少
            b.get(buf, 0, minOf(b.remaining(), need))
            reader.read(buf, stride, w, h)?.let(found)
        } catch (e: Exception) {
            // 这一帧认不了（格式不对之类）：等下一帧
        } finally {
            image.close()
        }
    }
}
