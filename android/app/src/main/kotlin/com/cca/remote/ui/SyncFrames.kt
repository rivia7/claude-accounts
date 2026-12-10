package com.cca.remote.ui

import java.io.ByteArrayOutputStream
import kotlin.math.min

/**
 * 终端的同步输出（DEC 2026：CSI ?2026h 开始、CSI ?2026l 结束；Codex、Antigravity 每画一帧都这样包着，cca 起的 Claude Code 也是）在这里攒成
 * 一整块再交给页面，这两个标记不交（iPhone、Mac 的 SyncFrames.swift，一句对一句）：xterm.js 5.5 不认这一对标记，一帧分在几次交给页面的
 * 输出里时会先画出半帧；攒好一起交是一次 write，画出来的总是整帧。开始了一直没结束的（程序死了），过 TIMEOUT_MS 照原样交出去
 */
internal class SyncFrames {
    /** 正在攒一帧：收到了开始、还没收到结束 */
    var holding = false
        private set

    /** 第几次开始攒（等超时的照它认是不是还是那一次） */
    var holds = 0
        private set

    private val held = ByteArrayOutputStream()

    /** 上一块最后几个字节可能是标记的前一半：和下一块接起来再看 */
    private var tail = ByteArray(0)

    /** 收到的一块：返回现在可以交给页面的（可能是空的）。开始、结束的标记拿掉，中间的攒着，到结束时接在后面一起交 */
    fun take(bytes: ByteArray): ByteArray {
        val input = if (tail.isEmpty()) bytes else tail + bytes
        tail = ByteArray(0)
        val out = ByteArrayOutputStream()
        var start = 0
        var i = 0
        val n = input.size

        fun pass(upTo: Int) {
            if (upTo <= start) return
            (if (holding) held else out).write(input, start, upTo - start)
        }
        while (i < n) {
            if (input[i] != ESC) {
                i += 1
                continue
            }
            val m = min(n, i + BEGIN.size) - i
            if (m == BEGIN.size) {
                if (startsAt(input, i, m, BEGIN)) {
                    pass(i)
                    if (!holding) {
                        holding = true
                        holds += 1
                    }
                    i += m
                    start = i
                    continue
                }
                if (startsAt(input, i, m, END)) {
                    pass(i)
                    if (holding) {
                        holding = false
                        held.writeTo(out)
                        held.reset()
                    }
                    i += m
                    start = i
                    continue
                }
            } else if (startsAt(input, i, m, BEGIN) || startsAt(input, i, m, END)) {
                pass(i)
                tail = input.copyOfRange(i, n)
                start = n
                break
            }
            i += 1
        }
        pass(n)
        return out.toByteArray()
    }

    /** 攒着的、等着看的全部交出去（超时了，或者回放换了一段）：照原样画 */
    fun flush(): ByteArray {
        val out = held.toByteArray() + tail
        held.reset()
        tail = ByteArray(0)
        holding = false
        return out
    }

    companion object {
        val BEGIN = "\u001b[?2026h".toByteArray()
        val END = "\u001b[?2026l".toByteArray()
        const val TIMEOUT_MS = 1000L
        private const val ESC: Byte = 0x1b

        /** a 从 at 起的 len 个字节是 mark 的开头 */
        private fun startsAt(a: ByteArray, at: Int, len: Int, mark: ByteArray): Boolean {
            for (k in 0 until len) if (a[at + k] != mark[k]) return false
            return true
        }
    }
}
