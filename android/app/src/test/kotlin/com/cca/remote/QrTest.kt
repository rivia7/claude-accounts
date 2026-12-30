package com.cca.remote

import com.cca.remote.ui.QrCode
import com.cca.remote.ui.QrReader
import com.google.zxing.BarcodeFormat
import com.google.zxing.qrcode.QRCodeWriter
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Test

/** 扫码（Qr.kt）：照相机交来的样子拼一帧（每行比画面宽、补齐到 stride），白底黑码、终端里那样的黑底白码都认得出来；自己画给对方扫的也认得出来 */
class QrTest {
    private val link = "cca-remote://pair?v=1&u=https%3A%2F%2Fexample.com%3A8443&p=sha256%2F%2F" + "A".repeat(43) + "%3D" +
        "&c=ABCD-EFGH-JKMN-PQRS&n=%E5%B7%A5%E4%BD%9C%E5%AE%A4&t=%E7%A4%BA%E4%BE%8B"

    /** 一帧 width × height 的亮度，每行 stride 个字节；二维码画在中间偏左上，背景和二维码四周留的白边一个颜色 */
    private fun frame(text: String, inverted: Boolean, stride: Int, width: Int, height: Int): ByteArray {
        val m = QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 360, 360)
        val dark: Byte = 0x18
        val light: Byte = 0xE8.toByte()
        val y = ByteArray(stride * height) { if (inverted) dark else light }
        val (x0, y0) = 40 to 30
        for (r in 0 until m.height) {
            for (c in 0 until m.width) {
                y[(y0 + r) * stride + x0 + c] = if (m.get(c, r) != inverted) dark else light
            }
        }
        return y
    }

    @Test
    fun readsAPairingLink() {
        val r = QrReader()
        assertEquals(link, r.read(frame(link, false, 704, 640, 480), 704, 640, 480))
        assertEquals(link, r.read(frame(link, true, 704, 640, 480), 704, 640, 480))
        // 同一个对象接着认下一帧
        assertEquals(link, r.read(frame(link, false, 640, 640, 480), 640, 640, 480))
    }

    @Test
    fun nothingToRead() {
        assertNull(QrReader().read(ByteArray(704 * 480) { 0x60 }, 704, 640, 480))
    }

    /** 给对方扫的二维码（QrCode；共享的链接，ShareViews.kt 照它画）：照 App 里那样白底黑点画出来（一格 5 个像素，四周留 4 格），扫得回来 */
    @Test
    fun drawsWhatTheOtherPhoneReads() {
        val dark: Byte = 0x18
        val light: Byte = 0xE8.toByte()
        for (text in listOf(link.replace("//pair?", "//share?"), "共享的会话")) {
            val code = QrCode.of(text) ?: throw AssertionError("画不了：" + text)
            val side = (code.size + 8) * 5
            val y = ByteArray(side * side) { i ->
                val r = i / side / 5 - 4
                val c = i % side / 5 - 4
                if (r in 0 until code.size && c in 0 until code.size && code.black(c, r)) dark else light
            }
            assertEquals(text, QrReader().read(y, side, side, side))
        }
        assertNull("空的", QrCode.of(""))
        assertNotNull(QrCode.of("x".repeat(1024)))
        assertNull("太长的", QrCode.of("x".repeat(1025)))
    }
}
