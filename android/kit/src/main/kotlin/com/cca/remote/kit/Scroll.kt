// 手指拖动终端、会话里的程序自己翻页时（Claude Code 的全屏界面收滚轮，less、man 收方向键）怎么做得像手机上的列表一样跟手（Scroll.swift，
// 一行对一行地照着写的）。手机这头只能发滚轮、方向键，翻了几行要等那头重画、画面传回来才知道（隔着网络，几十到几百毫秒）。
// 这几样不碰界面（guest 的 KitTests 和 Swift 的同一套对照）：
// - ScreenShift：两帧之间是不是有一块连着的行整块挪了几行（翻页），挪的是屏幕上的哪几行（顶上、底下不动的不算）
// - WheelPacer：什么时候发几格。Claude Code 隔得近的滚轮会加速，所以每 50 毫秒最多发一次、一次最多 3 格；
//   照手指的速度和来回提前多要（画面传回来时手指已经又走了一个多来回）；松手停在手指停下的那一行，多要了的退回来
//   （一个来回里能发几次就发几次）；传回来的少了（被吞了一格）马上再要，晚到的照那头自己挪的算；那头没照着翻（到顶、到底了）
//   就当它停在那儿
// - ScrollTape：传回来的几帧拼成的一条（按行号记着每一截是哪几行），App 照它摆图
// - ScrollFollow：盖在会挪的那几行上的那一层每一帧摆在哪：一直跟着手指走，还有几行在路上时先走过去（没到的几行露出终端的底色，
//   到了补上）；拼出来的那一条到头了、那头翻不动了就像列表拉过头那样只再走一小段，用弹簧收回来；松手以后停在整行上
// - FramePacer：盖着的那一层每秒走几帧：屏幕最高，主线程跟不上时降到稳定的 60；DragStats：上一次拖动的几个数（「显示拖动统计」）
// 为什么这样做、Claude Code 实测的数见 docs/dev/ios.md「滚动」
package com.cca.remote.kit

import java.util.Locale
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.exp
import kotlin.math.floor
import kotlin.math.max
import kotlin.math.min

/**
 * 一段连着的行（Swift 的 Range<Int>：lowerBound..<upperBound，不含 upperBound）。和 Swift 一样：倒着的造不出来，空的和谁都不重叠，
 * 只挨着的也不算重叠（Kotlin 的 IntRange 空的都相等，这里 5..<5 和 3..<3 不一样）
 */
data class Span(val lowerBound: Int, val upperBound: Int) {
    init {
        require(lowerBound <= upperBound) { "${lowerBound}..<${upperBound}" }
    }

    val count: Int get() = upperBound - lowerBound
    val isEmpty: Boolean get() = lowerBound == upperBound

    /** 里面的每一行 */
    val indices: IntRange get() = lowerBound until upperBound

    /** 有一行是两段都有的（Swift 的 overlaps） */
    fun overlaps(other: Span): Boolean =
        !(other.upperBound <= lowerBound || upperBound <= other.lowerBound || isEmpty || other.isEmpty)

    override fun toString(): String = "${lowerBound}..<${upperBound}"
}

/**
 * 两帧之间一块连着的行整块往下挪了 k 行（k 是负的：往上挪），挪完在屏幕上是第 top..<bottom 行：往下挪的最上面 k 行、
 * 往上挪的最下面 -k 行是新露出来的。顶上、底下不动的那几行（Claude Code 的输入框、往回翻时顶上那一行提问、
 * 「Jump to bottom」那一行）不在里面
 */
data class ScreenShift(val k: Int, val top: Int, val bottom: Int) {
    val region: Span get() = Span(top, bottom)

    companion object {
        /**
         * old、new：两帧每一行的字（行尾的空白去掉）。挪过的那一块里，有字、挪过以后对得上、原地却对不上的行（证据）
         * 不到 least 行的不算：空行、一样的几行到处都对得上，看不出挪没挪。对得上的不止一种挪法时取证据多的，再取挪动的那一块大的、
         * 挪得少的
         */
        fun find(old: List<String>, new: List<String>, least: Int = 3): ScreenShift? {
            val n = min(old.size, new.size)
            if (n <= least) return null
            fun same(i: Int, j: Int): Boolean = new[i] == old[j]
            var bk = 0
            var ba = 0
            var bb = 0
            var bp = -1
            fun consider(k: Int, a: Int, b: Int, proof: Int) {
                // Swift 比的是元组 (proof, b - a, -abs(k))：照字典序，大了才换（一样的留先来的）
                val better = bp < 0 || when {
                    proof != bp -> proof > bp
                    b - a != bb - ba -> b - a > bb - ba
                    else -> -abs(k) > -abs(bk)
                }
                if (better) {
                    bk = k
                    ba = a
                    bb = b
                    bp = proof
                }
            }
            for (k in -(n - least)..(n - least)) {
                if (k == 0) continue
                // new[i] 和 old[i - k] 对得上的连着的几段
                val lo = max(0, k)
                val hi = min(n, n + k)
                var start = -1
                var proof = 0
                for (i in lo..hi) {
                    if (i < hi && same(i, i - k)) {
                        if (start < 0) {
                            start = i
                            proof = 0
                        }
                        if (new[i].isNotEmpty() && !same(i, i)) proof += 1
                    } else if (start >= 0) {
                        consider(k, start, i, proof)
                        start = -1
                    }
                }
            }
            if (bp < least) return null
            return if (bk > 0) ScreenShift(bk, ba - bk, bb) else ScreenShift(bk, ba, bb - bk)
        }
    }
}

/**
 * 一帧一帧地看：和认过的上一帧比，是整块挪了（翻页）、没挪（原地改了几行也算），还是认不出来。认不出来的多半是画了一半的一帧
 * （一帧分几次传过来，先画了前一半：上面挪了、下面还没动），不拿它当上一帧，等下一帧；接连几帧都认不出来是整屏换了
 */
class ScreenWatch(rows: List<String>, region: Span? = null) {
    sealed class Seen {
        data class Moved(val shift: ScreenShift) : Seen()

        data object Same : Seen()

        data object Unsure : Seen()

        data object Lost : Seen()
    }

    /** 认过的上一帧（Swift 的数组是值：这里拷一份，传进来的列表以后改了也不碍事） */
    var rows: List<String> = rows.toList()
        private set

    /** 挪动的那一块（屏幕上的行）：认出来过一次才有 */
    var region: Span? = region?.takeIf { it.upperBound <= rows.size && it.count >= 4 }
        private set
    private var misses = 0

    fun see(new: List<String>): Seen {
        if (new.size != rows.size) return Seen.Lost
        val s = ScreenShift.find(rows, new)
        if (s != null && fits(s.region)) {
            rows = new.toList()
            region = s.region
            misses = 0
            return Seen.Moved(s)
        }
        val band = region ?: Span(0, new.size)
        if (band.indices.count { rows[it] == new[it] } * 10 >= band.count * 6) {
            region?.let { region = trimmed(it, rows, new) }
            rows = new.toList()
            misses = 0
            return Seen.Same
        }
        misses += 1
        return if (misses >= 3) Seen.Lost else Seen.Unsure
    }

    /** 挪动的那一块像不像真的：头一次至少占屏幕的四成；以后和上次的那一块重合七成以上（画了一半的一帧只挪了上面一截） */
    private fun fits(r: Span): Boolean {
        val known = region ?: return r.count >= 4 && r.count * 5 >= rows.size * 2
        val both = max(0, min(r.upperBound, known.upperBound) - max(r.lowerBound, known.lowerBound))
        return both * 10 >= known.count * 7
    }

    companion object {
        /**
         * 没挪的一帧里原地变了的只有这一块最上面、最下面的一两行：那是不跟着挪的（Claude Code 从最底下往回翻的头一下整块都挪，
         * 下一帧才在第一行冒出钉住的那一问、最后一行冒出「Jump to bottom」），从这一块里去掉。中间也有变了的（程序在原地改内容）
         * 不动；去掉以后不到原来的七成也不动
         */
        internal fun trimmed(r: Span, old: List<String>, new: List<String>): Span {
            val edge = 2
            val changed = r.indices.filter { old[it] != new[it] }
            if (changed.isEmpty() || !changed.all { it < r.lowerBound + edge || it >= r.upperBound - edge }) return r
            val top = changed.filter { it < r.lowerBound + edge }.map { it + 1 }.maxOrNull() ?: r.lowerBound
            val bottom = changed.filter { it >= r.upperBound - edge }.minOrNull() ?: r.upperBound
            if (!(bottom - top >= 4 && (bottom - top) * 10 >= r.count * 7)) return r
            return Span(top, bottom)
        }
    }
}

/**
 * 什么时候发几格滚轮（方向键）。行数往下拖、往回看是正：target 是手指要到的地方（第一帧算 0），那头照着翻了（moved）多少记在
 * confirmed，发出去了还没见到的记在 asked 里。只在手指走的方向上发，不往回拉（手指停住时不来回抖）。
 * rtt、leading：上一次拖动时估出来的（同一个会话里差不多）
 */
class WheelPacer(
    /** 一次最多几格（Claude Code：同一次写进去的不超过 3 格不加速） */
    val burst: Int = 3,
    /**
     * 落后很多（手指甩得快）时一次最多几格：加速就加速，翻了几行照传回来的算（App 照挪动的那一块有几行定：一帧挪得太多就认不出来了）。
     * 那头头一次传回来以前不用（头一次挪得太多也认不出来）
     */
    var rush: Int = 8,
    rtt: Double = 0.15,
    /** 提前多要（照手指的速度）：程序翻过一次以后才开（方向键也可能只是在挪光标，像 vim） */
    var leading: Boolean = false,
    /** 提前多要最多几行（reach(rows)）：那头翻得再远，手指那儿的几行在拼出来的那一条里也还留着 */
    val reach: Int = WheelPacer.reach(0),
) {
    var asked = 0
        private set
    var confirmed = 0
        private set

    /** 发出去到画面传回来要多久（秒）：照最近几次估 */
    var rtt: Double = min(1.0, max(0.03, rtt))
        private set

    /** 往哪边走（1 往回看、-1 往新的看、0 还没动） */
    var heading = 0
        private set

    /** 松手以后要停在哪一行（rest 定的，手指停下的那一行；那头自己挪了、翻不动了、再要了还不动照那头停下的地方改） */
    var goal: Int? = null
        private set
    private var lastSend = Double.NEGATIVE_INFINITY
    private var lastHeard = Double.NEGATIVE_INFINITY

    /** 发了还没见到的一下：什么时候发的、几格（Swift 的元组；先到的那一下只用掉一部分时改它的 n） */
    private class Wait(val at: Double, var n: Int)

    private val waiting = ArrayList<Wait>()

    /** 翻不动的那一头（expire 放弃的那几格往哪边：到顶、到底了）：往这边在路上的不指望（expected），那头往这边翻了就忘掉 */
    private var stuck = 0

    /** 这一次拖动里那头翻到过的最小、最大的一行（confirmed）：松手以后要停的那一行那头到过没有（expire） */
    private var low = 0
    private var high = 0

    /** 松手以后等太久、丢掉没见到的接着走过一次了，这以后还没见到那头照着翻（expire：再这样就停在那头停下的地方） */
    private var retried = false

    /**
     * 松手以后当被吞了不等了的那几格（什么时候发的、几格）：也许只是网络卡了还在路上。晚到了照那头自己挪的算（不改 goal，多翻了的
     * 由 toward 退回来）；停稳前等它们（arrived），那头这么久（patience 或者 4 个来回）没再挪就不等了（expire）
     */
    private val late = ArrayList<Wait>()

    /** 最近一次见到那头照着发的翻（松手以后还在往 goal 走：App 照它定还等不等） */
    var answeredAt = Double.NEGATIVE_INFINITY
        private set

    /** 还有发了没见到的 */
    val pending: Boolean get() = asked != confirmed

    /**
     * 现在该发几格（带正负，0 是不发）：手指要到 target、每秒走 velocity 行。hold：手指按着不动了一会儿，那头停到手指最近的
     * 那一行（提前多要了的退回来：松手时画面不再往前滑）
     */
    fun due(target: Double, velocity: Double, now: Double, hold: Boolean = false): Int {
        if (hold) return drive(roundAway(target).toInt(), now)
        if (velocity > still) heading = 1 else if (velocity < -still) heading = -1
        if (heading == 0 || now - lastSend < gap) return 0
        val ahead = lead(velocity)
        val want = if (heading > 0) ceil(target + ahead - 1e-6).toInt() else floor(target - ahead + 1e-6).toInt()
        val short = want - asked
        // 发了没见到的不超过这么多（多要的那几行、一个半来回里手指走的，再加两次的量）：那头不照着翻（到顶了）时不越攒越多，
        // 回头时也差不出去多少
        val room = ceil(ahead + abs(velocity) * rtt * 1.5).toInt() + 2 * burst - abs(asked - confirmed)
        if (short * heading <= 0 || room <= 0) return 0
        val most = if (abs(short) > 3 * burst && lastHeard > Double.NEGATIVE_INFINITY) max(burst, rush) else burst
        val n = heading * minOf(abs(short), most, room)
        asked += n
        lastSend = now
        waiting.add(Wait(now, n))
        return n
    }

    /** 手指每秒走 velocity 行时提前多要几行（程序还没翻过时不多要；Swift 的 lead(for:)） */
    fun lead(velocity: Double): Double =
        if (leading) min(reach.toDouble(), abs(velocity) * (leadRTT * rtt + leadBase) + leadLines) else 0.0

    /**
     * 松手了（惯性也停了）：停在手指最近的那一行（goal）。提前多要了的、加速翻过了头的由 toward 退回来（画面照拼出来的那一条摆着，
     * 看不出来）；那一头已经翻不动了（stuck）就停在那头停下的地方
     */
    fun rest(target: Double): Int {
        var g = roundAway(target).toInt()
        if (stuck * (g - confirmed) > 0) g = confirmed
        goal = g
        retried = false
        return g
    }

    /** 松手以后又拖起来了 */
    fun resume() {
        goal = null
    }

    /**
     * 往 goal 走：还没要到的现在要（带正负的格数，0 是不发）。最近一次发的以后传回来过挪、那头又静下来了（lull），还有没见到的：
     * 当被吞了（Claude Code 停了一会儿以后的头一格：拖动开始的那一下、往回退的头一下），照见到的接着走，往回退也不再等它——等到
     * expire 再要，再要的头一格又是停了一会儿以后的。也许只是网络卡了：记进 late，晚到了多翻的再退回来。一下也没传回来的（到顶、
     * 到底了，或者整个被吞了）由 expire 等
     */
    fun toward(now: Double): Int {
        val g = goal ?: return 0
        if (waiting.isNotEmpty() && lastHeard > lastSend && now - lastHeard > max(lull, rtt / 2)) {
            late.add(Wait(lastSend, asked - confirmed))
            forget()
        }
        return drive(g, now)
    }

    /**
     * 要到 line（可以往回）：一次最多 burst 格、隔开 gap 秒（Claude Code 不加速），发了没见到的最多一个来回里能发的那几次（至少两次：
     * 来回长、退得多时也退得快）；要往回时先等往前发的都见到（两头的混在一起，传回来的一帧分不清是哪一下的）
     */
    private fun drive(line: Int, now: Double): Int {
        if (!(now - lastSend >= gap && line != asked && abs(asked - confirmed) < max(2, ceil(rtt / gap).toInt()) * burst &&
                (line - asked) * (asked - confirmed) >= 0)
        ) {
            return 0
        }
        val n = max(-burst, min(burst, line - asked))
        asked += n
        lastSend = now
        waiting.add(Wait(now, n))
        return n
    }

    /** 停稳了：松手了，那头停在了 goal，没有发了没见到的、不等了的也不在路上了（late），最近一次发的也该传回来了（quietRTT） */
    fun arrived(now: Double): Boolean =
        goal != null && goal == confirmed && !pending && late.isEmpty() && now - lastSend > quietRTT * rtt + quietBase

    /** 画面挪了 k 行（ScreenShift 认出来的） */
    fun moved(k: Int, now: Double) {
        if (k == 0) return
        // 没有发了没见到的、最近也没发过：那头自己挪的（停在最下面时来了新的输出）
        val alone = waiting.isEmpty() && now - lastSend > quietRTT * rtt + quietBase
        val short = asked - confirmed
        confirmed += k
        lastHeard = now
        low = min(low, confirmed)
        high = max(high, confirmed)
        if (stuck * k > 0) stuck = 0
        var lateCame = false
        try {
            if (short == 0 || (short > 0) != (k > 0)) {
                asked += k // 那头自己挪的（停在最下面时来了新的输出）、不等了的晚到了：要了的还在后面
                lateCame = came(k)
                return
            }
            leading = true
            answeredAt = now
            retried = false
            // 还有不等了的没到时不估来回：传回来的这一帧也许是它的（配给了后来再要的那一下，估出来的就短了）
            val first = waiting.firstOrNull()
            if (late.isEmpty() && first != null) rtt = min(1.0, max(0.03, rtt * 0.7 + (now - first.at) * 0.3))
            var left = abs(k)
            while (left > 0) {
                val w = waiting.firstOrNull() ?: break
                if (abs(w.n) <= left) {
                    left -= abs(w.n)
                    waiting.removeAt(0)
                } else {
                    w.n = if (w.n > 0) w.n - left else w.n + left
                    left = 0
                }
            }
            if (left > 0) came(if (k > 0) left else -left)
            if ((confirmed - asked) * k > 0 || waiting.isEmpty()) {
                forget() // 翻得比要的多（加速了、不等了的晚到了）：照那头的
            }
        } finally {
            // （Swift 的 defer）松手以后那头自己挪过了要停的那一行：停在那头停下的地方（发过去的那几下翻过了头的由 toward 退回来；
            // 不等了的晚到了不算）
            val g = goal
            if (alone && !lateCame && g != null && (if (k > 0) confirmed > g else confirmed < g)) goal = confirmed
        }
    }

    /**
     * 最早发的那一下等太久了、这期间也没见到挪（每一帧问一下）：没见到的不要了，当那头停在 confirmed（到顶、到底了），往那边的
     * 不再指望（stuck）。松手以后要停的那一行那头到过（再要的那一下整个被吞了）：接着往那儿走一次，再要了还不动才停在那头停下的
     * 地方。不等了的（late）那头这么久没再挪也不等了。true 是刚放弃（不等了的到期不算）
     */
    fun expire(now: Double): Boolean {
        late.removeAll { now - max(it.at, lastHeard) > max(patience, 4 * rtt) }
        val first = waiting.firstOrNull() ?: return false
        if (!(now - max(first.at, lastHeard) > max(patience, 4 * rtt))) return false
        forget()
        val g = goal
        if (g == null || g !in low..high) {
            stuck = if (first.n > 0) 1 else -1
            if (goal != null) goal = confirmed
            return true
        }
        if (retried) goal = confirmed
        retried = true
        return true
    }

    /** 发了没见到的都不算了：照那头翻到的重新算 */
    private fun forget() {
        asked = confirmed
        waiting.clear()
    }

    /** 那头挪了 k 行，里面有不等了的晚到了（同一个方向的）：到了的不再等。true 是有 */
    private fun came(k: Int): Boolean {
        var left = abs(k)
        var any = false
        while (left > 0) {
            val i = late.indexOfFirst { it.n * k > 0 }
            if (i < 0) break
            any = true
            val w = late[i]
            if (abs(w.n) <= left) {
                left -= abs(w.n)
                late.removeAt(i)
            } else {
                w.n += if (k > 0) -left else left
                left = 0
            }
        }
        return any
    }

    /**
     * 还在路上的那几下都到了以后，那头翻到哪一行（null：没有在路上的，或者不指望了）：画面先照手指走到还没拼出来的地方
     * （ScrollFollow.expect）。早该传回来的（hopeRTT）、往翻不动的那一头的（stuck）不指望
     */
    fun expected(now: Double): Int? {
        val net = asked - confirmed
        val first = waiting.firstOrNull()
        if (net == 0 || first == null || stuck * net > 0 || !(now - first.at <= hopeRTT * rtt + hopeBase)) return null
        return asked
    }

    /**
     * 那头翻到的地方比 target 往手指走的方向（heading）多出去几行，没多出去是 0：头一次盖上时画面摆在那头翻到的地方，
     * 多出去的（多要的、程序加速多翻的）手指从那儿算起，画面不往回退（Swift 的 ahead(of:)）
     */
    fun ahead(target: Double): Double {
        val d = confirmed - target
        return if (d * heading > 0) d else 0.0
    }

    /** 新的一次拖动：从这一帧算起（rtt、程序翻不翻留着） */
    fun restart() {
        asked = 0
        confirmed = 0
        heading = 0
        goal = null
        lastSend = Double.NEGATIVE_INFINITY
        lastHeard = Double.NEGATIVE_INFINITY
        waiting.clear()
        stuck = 0
        low = 0
        high = 0
        retried = false
        late.clear()
        answeredAt = Double.NEGATIVE_INFINITY
    }

    companion object {
        /**
         * 两次之间至少隔开多久（秒）。Claude Code 2.1.336 实测：隔开 40 毫秒以上的一格滚一行，隔得近的加速（16 毫秒一格的滚到
         * 一格 6 行）；同一次写进去的不超过 3 格、隔开 50 毫秒以上的正好滚几行
         */
        const val gap = 0.05

        /** 每秒走不到这么多行算停着 */
        const val still = 0.5

        /**
         * 提前多要：手指每秒走 v 行时要到手指前面 v ×（leadRTT × 来回 + leadBase）+ leadLines 行（最多 reach 行）。画面传回来时手指
         * 已经又走了一个来回，来回忽长忽短，每 50 毫秒才发一次：要的一直比手指先到，拼出来的那一条就一直在手指前面
         */
        const val leadRTT = 1.5
        const val leadBase = 0.1
        const val leadLines = 2.0

        /**
         * 发了没见到的，最早发的那一下过了 hopeRTT × 来回 + hopeBase 秒还没传回来：不再指望它（到顶、到底了），画面不再往没拼出来的
         * 地方走（expected）。从发的时候算，不从最近一次见到挪算：提前多要的那几下比手指早到，到了头手指还没到就收住了
         */
        const val hopeRTT = 1.5
        const val hopeBase = 0.1

        /**
         * 最近一次发的过了 quietRTT × 来回 + quietBase 秒：发的都该传回来了（再挪的是那头自己挪的；松手以后停稳了也要等到这时候：
         * 不算数了的那几下——等太久不要了的、加速翻过了头当都到了的——也许还在路上）
         */
        const val quietRTT = 1.5
        const val quietBase = 0.05

        /** 发了这么久（秒，至少）还没见到挪：那头没照着翻（到顶、到底了，或者这一下它不翻），不再等它 */
        const val patience = 0.5

        /** 松手以后最近一次发的以后传回来过挪、那头又这么久（秒，至少；或者半个来回）没再挪：还没见到的当被吞了（toward） */
        const val lull = 0.1

        /** 屏幕有 rows 行时提前多要最多几行：拼出来的那一条两头各留的（ScrollTape.keep）的四分之三 */
        fun reach(rows: Int): Int = ScrollTape.keep(rows) * 3 / 4
    }
}

/**
 * 传回来的几帧拼成的一条：每一截是一帧里挪动的那几行。行号：第一帧屏幕上的第 r 行是 r，那头往下挪了 P 行以后屏幕上的第 r 行是
 * r - P。最后一截是最近的一帧（盖在前面的上面），前面的是以前几帧里挪出屏幕的（往回拖时还用得着），离得远的不留（每一截在手机上是
 * 一条整屏宽的图）
 */
class ScrollTape(
    /** 最近这一帧以外，两头各留多少行（keep(rows)） */
    val keep: Int,
) {
    data class Piece(
        val id: Int,
        val lines: Span,
        /** 这一截是那头翻到第几行时的画面（App 从那一帧的图里裁：屏幕上的第 lines.lowerBound + at 行起） */
        val at: Int,
    )

    /** land 的结果：这一帧的那一截、从上一帧里留下的几截（App 从上一帧的图里裁）、不要了的几截的编号（Swift 的元组） */
    data class Landed(val current: Piece, val kept: List<Piece>, val dropped: List<Int>)

    private val list = ArrayList<Piece>()

    /** 现在的几截（Swift 的数组是值：给的是一份拷贝） */
    val pieces: List<Piece> get() = list.toList()
    private var next = 0
    private var lastRegion: Span? = null
    private var lastAt = 0

    /** 最近的一帧：屏幕上挪动的是 region 这几行，那头翻到了 at */
    fun land(region: Span, at: Int): Landed {
        val lines = Span(region.lowerBound - at, region.upperBound - at)
        val kept = ArrayList<Piece>()
        val dropped = ArrayList<Int>()
        val last = lastRegion
        val cur = list.lastOrNull()
        if (last != null && cur != null) {
            list.removeAt(list.size - 1)
            dropped.add(cur.id)
            // 上一帧挪动的那几行里，这一帧也在挪的那一块（盖在上面、不跟着挪的那几行不留），减掉这一帧自己就有的
            val lo = max(last.lowerBound, region.lowerBound)
            val rows = Span(lo, maxOf(last.lowerBound, region.lowerBound, min(last.upperBound, region.upperBound)))
            val old = Span(rows.lowerBound - lastAt, rows.upperBound - lastAt)
            for (r in minus(old, lines)) {
                val p = Piece(next, r, lastAt)
                next += 1
                list.add(p)
                kept.add(p)
            }
        }
        val window = Span(lines.lowerBound - keep, lines.upperBound + keep)
        list.removeAll { p ->
            val gone = lines.lowerBound <= p.lines.lowerBound && p.lines.upperBound <= lines.upperBound || !p.lines.overlaps(window)
            if (gone) dropped.add(p.id)
            gone
        }
        kept.removeAll { k -> k.id in dropped }
        val current = Piece(next, lines, at)
        next += 1
        list.add(current)
        lastRegion = region
        lastAt = at
        return Landed(current, kept, dropped)
    }

    /** 拼出来的、连着最近这一帧的那一段（行号） */
    val covered: Span?
        get() {
            val cur = list.lastOrNull() ?: return null
            var lo = cur.lines.lowerBound
            var hi = cur.lines.upperBound
            var grew = true
            while (grew) {
                grew = false
                for (p in list) {
                    if (p.lines.lowerBound <= hi && p.lines.upperBound >= lo && (p.lines.lowerBound < lo || p.lines.upperBound > hi)) {
                        lo = min(lo, p.lines.lowerBound)
                        hi = max(hi, p.lines.upperBound)
                        grew = true
                    }
                }
            }
            return Span(lo, hi)
        }

    companion object {
        /** 屏幕有 rows 行时两头各留多少行：至少 16 行，屏幕高的留一屏 */
        fun keep(rows: Int): Int = max(16, rows)

        /** a 减掉 b：剩下的零到两段 */
        internal fun minus(a: Span, b: Span): List<Span> {
            if (!a.overlaps(b)) return if (a.isEmpty) emptyList() else listOf(a)
            val out = ArrayList<Span>()
            if (a.lowerBound < b.lowerBound) out.add(Span(a.lowerBound, b.lowerBound))
            if (b.upperBound < a.upperBound) out.add(Span(b.upperBound, a.upperBound))
            return out
        }
    }
}

/**
 * 盖在会挪的那几行上的那一层每一帧摆在哪（position，行，和 WheelPacer 的 target 一样往回看是正）。手指（惯性）挪到哪就跟到哪，
 * 一点不差：拼出来的那一条（lo..hi）还没到、但还有几行在路上时（expect）先走过去，没到的几行露出终端的底色，到了补上；
 * 再往外（那头翻不动了）像列表拉过头那样越拉越费劲，最多再走 stretch 行；那一条长了（新的几行到了）、target 跳了（松手停在整行上、
 * 那头没照着翻退回来）用临界阻尼的弹簧过去，不跳。在路上的不指望了（指望的少了）时画面已经走过去的那一截留着（reached）：
 * 手指按着、惯性带着时画面只跟着手指走，不自己往回退
 */
class ScrollFollow {
    var position = 0.0
        private set
    var target = 0.0
        private set
    private var err = 0.0
    private var errV = 0.0
    private var lo = 0.0
    private var hi = 0.0
    private var coming: Double? = null

    /** 不指望了时画面已经走到的、拼出来的那一条还没到的地方：再往外从这儿算拉过头；拼出来的赶上来了、手指退回那一条里就不要了 */
    private var reached: Double? = null

    /** 拼出来的那一条能摆到哪：position 在 lo..hi 里时画面上没有空着的行 */
    fun bound(lo: Double, hi: Double) {
        val before = goal
        this.lo = min(lo, hi)
        this.hi = max(lo, hi)
        reached?.let { r -> if (r >= this.lo && r <= this.hi) reached = null }
        reshaped(before)
    }

    /**
     * 还在路上的那几下都到了以后那头翻到的那一行（WheelPacer.expected；null 是没有）：那一头先放开到这儿，没到的几行空着，
     * 到了补上（拼出来的长了，画面不动）
     */
    fun expect(line: Int?) {
        val before = goal
        val next = line?.toDouble()
        val p = position
        val c = coming
        if (c != null && c > hi && p > max(hi, next ?: hi)) {
            reached = max(reached ?: hi, min(c, p))
        } else if (c != null && c < lo && p < min(lo, next ?: lo)) {
            reached = min(reached ?: lo, max(c, p))
        }
        coming = next
        reshaped(before)
    }

    /** 手指（惯性）挪到了 t */
    fun follow(t: Double) {
        target = t
        if (reached != null && t >= lo && t <= hi) reached = null
        position = goal + err
    }

    /** target 跳到 t：画面不跳，弹簧带过去 */
    fun jump(t: Double) {
        val before = goal
        target = t
        reshaped(before)
    }

    /** 要去的地方变了（goal 原来是 before）：画面不跳，差出去的交给弹簧 */
    private fun reshaped(before: Double) {
        err -= goal - before
        position = goal + err
    }

    /** 画面就摆在 p（那头已经翻到那儿、这一层刚盖上时），再用弹簧去 target */
    fun hold(p: Double) {
        err = p - goal
        errV = 0.0
        position = p
    }

    /** 过了 dt 秒 */
    fun step(dt: Double) {
        val w = omega
        val e = err
        val v = errV
        val x = exp(-w * dt)
        err = (e + (v + w * e) * dt) * x
        errV = (v - w * (v + w * e) * dt) * x
        position = goal + err
    }

    /** 停稳了：在目标上（拉过头的、还空着的不算）、几乎不动了 */
    val settled: Boolean get() = abs(err) < 0.002 && abs(errV) < 0.05 && target >= lo - 1e-9 && target <= hi + 1e-9

    private val goal: Double
        get() {
            val top = maxOf(hi, coming ?: hi, reached ?: hi)
            val bottom = minOf(lo, coming ?: lo, reached ?: lo)
            return when {
                target > top -> top + pull(target - top)
                target < bottom -> bottom - pull(bottom - target)
                else -> target
            }
        }

    companion object {
        /** 拉过头最多再走几行 */
        const val stretch = 2.0

        /** 弹簧多快（每秒）：差出去的 0.15 秒左右收回来 */
        const val omega = 32.0

        /**
         * 拉过头 x 行时画面走多少（UIScrollView 拉过头的那条曲线：一开始走一半多，越拉越费劲，最多 stretch）。Swift 的是 internal
         * （KitTests 和它编在一起）；guest 是另一个模块，这里公开
         */
        fun pull(x: Double): Double = (1 - 1 / (x * 0.55 / stretch + 1)) * stretch
    }
}

/**
 * 拖动时盖着的那一层每秒走几帧（Swift 的 FramePacer，docs/dev/ios.md「滚动」）。屏幕给得了 120 的先照屏幕最高的走，跟手；拖着时 span 秒里
 * 漏了 missesDown 帧（两帧之间隔了一帧半以上：主线程忙不过来）当场降到稳定的每秒 60 帧，这次 App 运行里记着；降了以后连着 cleanUp 次拖动
 * 一帧没漏、每画好一帧处理得够快（busyUp 毫秒以内）再试回去，试了又漏的下回要的次数翻倍（最多 cleanMax）；处理得慢的连着 cleanMax 次
 * 一帧没漏也试一次，不会降了一次就一直是 60。「显示拖动统计」开着时可以固定（choice）。学到的那一档几个终端共用（这里）；每一次拖动的
 * 几个数各是各的（Drag：平板的分栏里两格可以同时拖），拖完交回来定下一次照哪一档、出统计。这里只定什么时候换档，换档本身（隔几帧走一帧：
 * stride）在 App 里
 */
class FramePacer {
    /** 「拖动帧率」：自动、固定 60、屏幕最高（raw 是存在设置里的，和 Swift 的 rawValue 一样） */
    enum class Choice(val raw: String) {
        Auto("auto"),
        Steady("steady"),
        Fast("fast"),
        ;

        val title: String
            get() = when (this) {
                Auto -> "自动"
                Steady -> "固定 60"
                Fast -> "屏幕最高"
            }

        companion object {
            /** 存着的认不出（没存过）照自动 */
            fun of(raw: String?): Choice = entries.firstOrNull { it.raw == raw } ?: Auto
        }
    }

    /** 照哪一档走：屏幕最高、稳定的每秒 60 帧 */
    enum class Rate { Fast, Steady }

    /** 一次拖动（按下到停稳，含松手后的惯性）的几个数：每一次拖动一份，拖动的那一头拿着（begin 给，每一帧 frame 数，拖完交给 end） */
    class Drag internal constructor(internal val began: Double, rate: Rate) {
        /** 拖起来时是不是已经降了 */
        internal val steadyAtBegin = rate == Rate.Steady

        /** 这一次照哪一档走：拖着时只会降（自己漏得密，或者别的终端降了） */
        var rate = rate
            internal set

        /** 走了几帧，头一帧、最后一帧在什么时候（平均每秒几帧） */
        var ticks = 0
            internal set
        internal var first = 0.0
        internal var last = 0.0

        /** 卡了几次：拖起来 WARMUP 秒以后两帧之间隔了一帧半以上的（换档、统计照同一个数）；照屏幕最高走时最近 SPAN 秒里卡的那几帧在什么时候 */
        var hitches = 0
            internal set
        internal val hits = ArrayList<Double>()

        /** 处理了几帧、最慢的那一帧画加拼一共几毫秒 */
        internal var events = 0
        internal var busy = 0.0

        /** 画一帧、拼一帧最长几毫秒（统计；Android 的画是页面拷一帧） */
        var drawMs = 0.0
            private set
        var absorbMs = 0.0
            private set

        /** 画好了一帧（iPhone、Mac：SwiftTerm 画；Android：页面拷），花了 ms 毫秒 */
        fun drew(ms: Double) {
            drawMs = max(drawMs, ms)
        }

        /** 画好的一帧处理完了：画它 draw 毫秒、拷图拼进盖着的那一层 absorb 毫秒 */
        fun event(draw: Double, absorb: Double) {
            events += 1
            busy = max(busy, draw + absorb)
            absorbMs = max(absorbMs, absorb)
        }
    }

    var choice = Choice.Auto

    /** 自动时照哪一档（这次 App 运行里记着，几个终端共用） */
    var learned = Rate.Fast
        private set

    // 降了以后：连着几次干净的、几次一帧没漏的（处理得慢的也算），要连着几次干净的；正在试回去
    private var clean = 0
    private var quiet = 0
    private var need = CLEAN_UP
    private var probing = false

    /** 现在照哪一档（新拖起来的照它） */
    val rate: Rate
        get() = when (choice) {
            Choice.Auto -> learned
            Choice.Steady -> Rate.Steady
            Choice.Fast -> Rate.Fast
        }

    /** 拖起来了（now：秒）：这一次拖动的几个数从这里起 */
    fun begin(now: Double): Drag = Drag(now, rate)

    /** 这一次拖动走了一帧：离上一帧 gap 秒，这一帧该是 interval 秒。true：这一次拖动刚降到稳定的 60（自己漏得密，或者别的终端刚降了），App 跟着换档 */
    fun frame(d: Drag, now: Double, gap: Double, interval: Double): Boolean {
        if (d.ticks == 0) d.first = now
        d.ticks += 1
        d.last = now
        if (missed(gap, interval) && now - d.began > WARMUP) {
            d.hitches += 1
            if (choice == Choice.Auto && learned == Rate.Fast && d.rate == Rate.Fast && interval < FAST_FRAME) {
                d.hits.add(now)
                d.hits.removeAll { now - it > SPAN }
                if (d.hits.size >= MISSES_DOWN) stepDown()
            }
        }
        if (d.rate != Rate.Fast || rate != Rate.Steady) return false
        d.rate = Rate.Steady
        return true
    }

    private fun stepDown() {
        learned = Rate.Steady
        clean = 0
        quiet = 0
        if (probing) {
            need = min(need * 2, CLEAN_MAX)
            probing = false
        }
    }

    /** 这一次拖动到此为止：交出统计（behind：手指带着走的几帧里没跟上的；rttMs：估出来的来回，本地的回滚没有），再看下一次要不要换回屏幕最高 */
    fun end(d: Drag, behind: Int, rttMs: Double?): DragStats {
        learn(d)
        return DragStats(DragStats.fps(d.ticks, d.last - d.first), choice, d.rate, d.hitches, behind, d.drawMs, d.absorbMs, rttMs)
    }

    /** 拖完的这一次算不算数：照屏幕最高拖完的看试回去成没成；降了以后的看干净的、一帧没漏的又多了一次没有，够了就试回去 */
    private fun learn(d: Drag) {
        if (choice != Choice.Auto) return
        if (d.rate == Rate.Fast) {
            // 试回来的这一次一帧没漏、处理过几帧（那头翻了）：试成了；没处理过几帧的不算数，下一次接着试
            if (probing && d.hitches == 0 && d.events >= EVENTS_UP) {
                probing = false
                need = CLEAN_UP
            }
            return
        }
        // 拖着拖着降下来的那一次不算，拖着时别的终端已经试回去了的也不算；漏了的两样都重新数，有一帧处理得慢的只是干净的重新数，
        // 没处理过几帧的（那头没翻）不算数
        if (!d.steadyAtBegin || learned != Rate.Steady) return
        if (d.hitches > 0) {
            clean = 0
            quiet = 0
        } else {
            if (d.busy > BUSY_UP) {
                clean = 0
            } else if (d.events >= EVENTS_UP) {
                clean += 1
            }
            if (d.events >= EVENTS_UP) quiet += 1
        }
        if (clean < need && quiet < CLEAN_MAX) return
        learned = Rate.Fast
        clean = 0
        quiet = 0
        probing = true
    }

    companion object {
        /** 两帧之间隔了这么多帧以上算漏了一帧（统计里「卡了几次」也照它数） */
        const val MISS_AT = 1.5

        /** 拖起来以后这么久（秒）漏的不算（统计里也不算）：按下时的那一帧 */
        const val WARMUP = 0.25

        /** SPAN 秒里漏了 MISSES_DOWN 帧就降 */
        const val SPAN = 1.0
        const val MISSES_DOWN = 3

        /**
         * 稳定的 60 最少每秒这么多帧（量出来的屏幕帧率有抖动）：屏幕每秒两倍这么多帧以上（一帧短于 FAST_FRAME 秒）才有得降，隔几帧走一帧
         * 也照它（stride）；90、100 的屏不降（降下来是 45、50）
         */
        const val STEADY_MIN = 58.0
        const val FAST_FRAME = 1.0 / (2 * STEADY_MIN)

        /**
         * 降了以后：连着几次拖动一帧没漏、至少处理了 EVENTS_UP 帧、每帧最多 BUSY_UP 毫秒，试回屏幕最高；试了又漏的下回翻倍，最多 CLEAN_MAX 次。
         * 处理得慢的那几次不算干净，可一帧没漏的连着 CLEAN_MAX 次（慢的也算）也试一次
         */
        const val CLEAN_UP = 3
        const val CLEAN_MAX = 24
        const val EVENTS_UP = 3
        const val BUSY_UP = 5.0

        /** 离上一帧 gap 秒、这一帧该是 interval 秒：漏了一帧没有 */
        fun missed(gap: Double, interval: Double): Boolean = interval > 0 && gap > MISS_AT * interval

        /**
         * 屏幕每秒 refresh 帧时照 rate 这一档隔几帧走一帧（TermRoll 的 vsync）。稳定的 60 不低于每秒 STEADY_MIN 帧：120、144、165 的屏两帧
         * 走一帧，180 的三帧，240 的四帧，100、90 的不降
         */
        fun stride(rate: Rate, refresh: Double): Int =
            if (rate != Rate.Steady || !refresh.isFinite() || refresh < 2 * STEADY_MIN) 1 else (refresh / STEADY_MIN).toInt()
    }
}

/**
 * 上一次拖动的几个数（Swift 的 DragStats）：「显示拖动统计」开着时终端的菜单里写着（几个 App 一样的说法）。rate 是这一次拖完时照哪一档，
 * hitches 是拖起来 0.25 秒以后卡的几次（FramePacer.Drag.hitches），drawMs 是页面拷一帧（iPhone 是 SwiftTerm 画一帧），rttMs 是估出来的
 * 来回（本地的回滚没有）
 */
data class DragStats(
    val fps: Int,
    val choice: FramePacer.Choice,
    val rate: FramePacer.Rate,
    val hitches: Int,
    val behind: Int,
    val drawMs: Double,
    val absorbMs: Double,
    val rttMs: Double?,
) {
    val title: String get() = "上一次拖动：平均每秒 ${fps} 帧"

    /** 几行（终端的菜单里一行一项）：照哪一档、卡了几次、没跟上手指的几帧；画一帧、拼一帧最长几毫秒；估出来的来回 */
    val lines: List<String>
        get() {
            val mode = if (choice == FramePacer.Choice.Auto) (if (rate == FramePacer.Rate.Steady) "自动，降到了 60" else "自动") else choice.title
            val l = arrayListOf(
                "$mode · 卡了 ${hitches} 次 · 没跟上手指 ${behind} 帧",
                "画一帧最长 " + String.format(Locale.ROOT, "%.1f", drawMs) + " 毫秒 · 拼一帧最长 " +
                    String.format(Locale.ROOT, "%.1f", absorbMs) + " 毫秒",
            )
            rttMs?.let { l.add("来回 " + String.format(Locale.ROOT, "%.0f", it) + " 毫秒") }
            return l
        }

    val detail: String get() = lines.joinToString(" · ")

    /** 写成一行 */
    val text: String get() = "$title · $detail"

    companion object {
        /** 还没拖过时写这一句 */
        const val NONE_YET = "还没有拖动过"

        /** 一次拖动走了 ticks 帧、从头一帧到最后一帧 seconds 秒：平均每秒几帧（不到两帧的是 0） */
        fun fps(ticks: Int, seconds: Double): Int = if (ticks >= 2 && seconds > 0) roundAway((ticks - 1) / seconds).toInt() else 0
    }
}
