package com.cca.remote.ui

import com.google.zxing.BinaryBitmap
import com.google.zxing.LuminanceSource
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader

/**
 * 从相机的一帧里认二维码（Scanner.kt 一帧一帧交过来）：只用亮度那一面（YUV 的 Y，每行 stride 个字节，前 width 个是这一行的）。
 * 先照原样认，认不出再反过来认（终端里打出来的二维码在深色背景上是黑底白码）。认不出是 null。不碰 android.*：单元测试直接测它
 */
class QrReader {
    private val reader = QRCodeReader()

    fun read(y: ByteArray, stride: Int, width: Int, height: Int): String? {
        val src = PlanarYUVLuminanceSource(y, stride, height, 0, 0, minOf(width, stride), height, false)
        return decode(src) ?: decode(src.invert())
    }

    private fun decode(src: LuminanceSource): String? =
        try {
            reader.decode(BinaryBitmap(HybridBinarizer(src))).text
        } catch (e: ReaderException) {
            null
        } finally {
            reader.reset()
        }
}
