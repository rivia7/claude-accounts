package com.cca.remote.ui

import com.cca.remote.kit.Span
import com.cca.remote.kit.roundAway
import kotlin.math.ceil
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min

/**
 * 本地的回滚（xterm.js 自己的：Claude Code 平常的样子、Antigravity、只看的会话往回翻都在这里）跟着手指走时，盖着的那一层拼的是页面在
 * 几个整行上画的几帧（xterm.js 只会照整行画）：Mac 的 LocalFill（macos/Sources/CcaKit/Model/TrackpadScroll.swift，docs/dev/remote.md
 * 「Mac 上用触控板滚动」）。行号和 ScrollTape 的一样：开始时屏幕上的第 r 行是 r，往回翻了 P 行以后屏幕上的第 r 行是 r - P。
 * 和 Mac 不一样的只有 ahead：Mac 让 SwiftTerm 当场翻过去画，页面要过两三帧才交来，往手指走的方向再多算手指这么久走的几行
 */
internal object LocalFill {
    /**
     * 画面要摆到 position（行，往回看是正）时，拼出来的那一条（covered：连着的行号）还缺哪一边、让页面翻到第几行（P）画一帧；
     * 不缺是 null。往手指走的方向（heading：1 往回看、-1 往新的看）多算一行（画面挪到一半时下一行已经在了）、再多算 ahead 行（最多到
     * 画出来的那一帧还连着看得见的那几行：甩得快时不跳过去），多翻半屏（不用每过一行画一次）。lo..hi：P 能取的（最新那一屏、最早那一屏），
     * 超出去的画面是拉过头，没有行
     */
    fun next(position: Double, heading: Int, covered: Span?, lo: Int, hi: Int, rows: Int, ahead: Int = 0): Int? {
        if (rows <= 0 || lo > hi || !position.isFinite()) return null
        val p = min(max(position, lo.toDouble()), hi.toDouble())
        val c = covered ?: return min(max(roundAway(p).toInt(), lo), hi)
        val lead = rows / 2
        val more = min(max(ahead, 0), max(0, rows - lead - 2))
        val top = max(floor(-p).toInt() - (if (heading > 0) 1 + more else 0), -hi)
        val bottom = min(ceil(rows - p).toInt() + (if (heading < 0) 1 + more else 0), rows - lo)
        if (top >= bottom || !(top < c.lowerBound || bottom > c.upperBound)) return null
        val at = if (top < c.lowerBound) {
            // 缺上面（更早的）：画一帧最上面一行不晚于 top 的
            -top + (if (heading > 0) lead else 0)
        } else {
            // 缺下面（更新的）：画一帧最下面一行不早于 bottom - 1 的
            rows - bottom - (if (heading < 0) lead else 0)
        }
        return min(max(at, lo), hi)
    }
}
