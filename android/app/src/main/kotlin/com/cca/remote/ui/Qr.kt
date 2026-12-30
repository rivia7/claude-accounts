package com.cca.remote.ui

import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.EncodeHintType
import com.google.zxing.LuminanceSource
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.ReaderException
import com.google.zxing.WriterException
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel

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

/**
 * 给对方扫的二维码（共享的链接，ShareViews.kt 照它画）：size × size 格，black 说哪一格是黑的；四周没有留白（画的时候留）。容错选中等：屏幕上扫，
 * 不用为污损留余量（和 iPhone、Mac App 的一样）
 */
class QrCode private constructor(val size: Int, private val cells: BooleanArray) {
    fun black(x: Int, y: Int): Boolean = cells[y * size + x]

    companion object {
        /** 空的、太长的是 null。链接全是 ASCII；有别的字的写成 UTF-8（不写的话 zxing 当 Latin-1，认出来是问号） */
        fun of(text: String): QrCode? {
            if (text.isEmpty() || text.length > 1024) return null
            val hints = HashMap<EncodeHintType, Any>()
            hints[EncodeHintType.ERROR_CORRECTION] = ErrorCorrectionLevel.M
            hints[EncodeHintType.MARGIN] = 0
            if (text.any { it.code > 0x7e }) hints[EncodeHintType.CHARACTER_SET] = "UTF-8"
            // 宽高给 0：一格一个点，正好放得下
            val m = try {
                QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0, hints)
            } catch (e: WriterException) {
                return null
            }
            val n = m.width
            return QrCode(n, BooleanArray(n * n) { m.get(it % n, it / n) })
        }
    }
}
