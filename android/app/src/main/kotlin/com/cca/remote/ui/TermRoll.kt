package com.cca.remote.ui

import com.cca.remote.kit.FramePacer
import com.cca.remote.kit.ScreenWatch
import com.cca.remote.kit.ScrollFollow
import com.cca.remote.kit.ScrollTape
import com.cca.remote.kit.Span
import com.cca.remote.kit.WheelPacer
import com.cca.remote.kit.roundAway
import com.cca.remote.model.DragPace
import java.util.Locale
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow

/** 现在上下拖是什么（iPhone 的 SizedTerminalView.ScrollTarget）：xterm.js 自己的回滚、滚轮（会话开着鼠标上报）、方向键（备用屏幕上没开鼠标上报） */
internal enum class ScrollTarget { Native, Wheel, Arrows }

/**
 * 手指拖着、会话里的程序自己翻页（iPhone 的 SizedTerminalView「拖动」，docs/dev/ios.md「滚动」、android.md「终端」）：手指拖到哪
 * （finger，行）由 :kit 的 WheelPacer 定什么时候发几格；页面每画好一帧交来那一帧每一行的字（drew），ScreenWatch 认出整块挪了几行，
 * 那一帧里的那几行拼进 ScrollVeil（盖在会挪的那几行上），ScrollFollow 定那一层每一帧摆在哪（tick：每一帧一次，TermView 经 Choreographer
 * 叫 vsync）。松手后照惯性滑，停在手指（惯性）停下的那一行（那头翻过了的退回来），盖着的撤掉。xterm.js 自己的回滚（Native）也归这里：
 * Mac 的「本地的回滚」，页面在几个整行上画的几帧拼成一条跟着手指走（LocalFill 定让页面翻到哪一行画），停下时页面翻到停的那一行、
 * 画好了再撤掉盖着的。行数往下拖、往回看是正。不碰 android.*：手指、页面、每一帧经 Host，单元测试在 JVM 上直接调
 */
internal class TermRoll(private val host: Host, private val pace: DragPace = DragPace.shared) {
    interface Host {
        /** 现在上下拖是什么 */
        val target: ScrollTarget

        /** 终端照多大排了（列、行）；还没排好是 null */
        val grid: Pair<Int, Int>?

        /** 一行多高（CSS 像素，终端原样大小时的：松手后的惯性照它算多快算停了） */
        val cell: Double

        /** 说给页面（assets/term/term.js：r 第几次（本地的回滚带 1）、r0、f 留着第几帧、g、y、u、j 翻过去画、e 到此为止，一帧里的几句攒成一条 z） */
        fun tell(s: String)

        /** n 格滚轮（往回看是正：往上），在 x、y（TermView 的坐标）那一格；几格一次写出去 */
        fun wheel(n: Int, x: Float, y: Float)

        /** n 下方向键（往回看是正：上），照程序要的写法一次写出去 */
        fun arrows(n: Int)

        /** 每一帧叫一次 tick：开、关 */
        fun frames(on: Boolean)
    }

    /** 页面拷下的一帧：编号、每一行的字、本地的回滚那时翻到了第几行（Swift 的元组） */
    private class Drawn(val frame: Int, val rows: List<String>, val at: Int = 0, val ms: Double = 0.0)

    /** 认出来的会挪的那一块（屏幕上的行）、那时终端多大（Swift 的元组） */
    private class Known(val region: Span, val cols: Int, val rows: Int)

    /** testSwipe 当成的那一下手指（Swift 的元组）：moved 是已经拖了几行 */
    private class Swipe(val rows: Double, val seconds: Double, val fling: Double, val start: Double, val halfway: () -> Unit, val done: (String) -> Unit) {
        var moved = 0.0
    }

    /**
     * 一次拖动：按下到停稳（含松手后的惯性）。按下时屏幕上的那一帧算 0（iPhone 的 Roll；最后那几样是统计：rolled 后面的那一串、
     * 拖完交给 DragPace 的几个数）
     */
    private class Roll(val epoch: Int, val target: ScrollTarget, val cols: Int, val rows: Int, val cell: Double, val pacer: WheelPacer) {
        val follow = ScrollFollow()

        /** 认过的上一帧（按下时那一帧交来以后才有） */
        var watch: ScreenWatch? = null

        /** 盖着的那一层：认出会挪的那一块以后才有；整屏换了（lost）就不盖了 */
        var veil: ScrollVeil? = null
        var lost = false

        /** 认过的上一帧（编号）：还没盖上时，认出会挪的那一块以后它是拼出来的那一条的头一截（based：页面留着它） */
        var base: Int? = null

        /** 手指（惯性）到哪了、每秒走几行；上一帧时手指在哪、最近一次在动是什么时候 */
        var finger = 0.0
        var speed = 0.0
        var seen = 0.0
        var movedAt = 0.0
        var touching = true

        /** 手指按住了惯性，还没拖起来 */
        var held = false
        var gliding = false

        /** 松手了（惯性也停了：停在哪一行是 pacer.goal）、什么时候 */
        var released = false
        var stoppedAt = 0.0

        /** 滚轮报在哪（手指在哪，TermView 的坐标） */
        var x = 0f
        var y = 0f
        var last = 0.0

        /** 什么时候拖起来的（按下时的那一帧要等页面交来：BASE_WAIT） */
        var startedAt = 0.0

        /** 页面刚拷下的一帧（下一次 tick 里处理） */
        var drawn: Drawn? = null

        /** 走了几帧、头一帧在什么时候（DragPace 的平均每秒几帧） */
        var ticks = 0
        var firstTick = 0.0
        var frames = 0
        var shown = 0
        var stretch = 0.0
        var follows = 0
        var behind = 0
        var rested: Int? = null
        var hitches = 0
        var drawMs = 0.0
        var absorbMs = 0.0
        var back = 0.0

        /** 本地的回滚：页面说的能翻到哪（最新那一屏、最早那一屏；头一帧交来以前不知道），让页面翻过去画的第几次、页面画到了第几次、什么时候说的 */
        var local: Pair<Int, Int>? = null
        var fill = 0
        var filled = 0
        var askedAt = 0.0

        /** 本地的回滚：让页面翻过去画了几次（Mac 的 drawsAsked）、手指带着走时有几帧露出了还没拼上的行 */
        var draws = 0
        var blank = 0

        /** track 上一帧的手指、画面，手指往哪走，往那边最远到过哪（Swift 的元组） */
        private class Tracked(var finger: Double, var shown: Double, var heading: Double, var peak: Double)

        private var tracked: Tracked? = null

        /**
         * 这一帧盖着的那一层摆好了（手指或惯性在 finger）：手指带着走时离手指半行以上的算没跟上（拉过头的几行 tick 里另算）；
         * 手指往一个方向走以来画面最远到过哪、又往回退了几行（back：手指按着、惯性带着时画面不该自己往回退）
         */
        fun track(finger: Double) {
            if (veil == null || released) return
            follows += 1
            if (abs(follow.position - finger) > 0.5) behind += 1
            val p = follow.position
            val t = tracked ?: Tracked(finger, p, 0.0, p).also { tracked = it }
            val turn = if (finger > t.finger + 1e-9) 1.0 else if (finger < t.finger - 1e-9) -1.0 else t.heading
            if (turn != t.heading) {
                t.heading = turn
                t.peak = t.shown
            }
            t.peak = if (t.heading > 0) max(t.peak, p) else min(t.peak, p)
            val d = (t.peak - p) * t.heading
            if (d > back) back = d
            t.finger = finger
            t.shown = p
        }

        /**
         * rolled 后面那一截（和 iPhone 的 Roll.metrics 一样）：拉过头最多几行（还没拼上、空着的也算），手指带着走的几帧里没跟上的几帧，
         * 松手停在哪一行（rest），两帧之间隔了一帧半以上的次数（主线程卡住了），页面拷一帧（iPhone 是 SwiftTerm 画一帧）、处理一帧最长
         * 各几毫秒，估出来的来回（毫秒），手指带着走时画面往回退得最多的几行
         */
        val metrics: String
            get() = String.format(
                Locale.ROOT,
                "stretch %.2f follow %d behind %d rest %d hitch %d draw %.1f absorb %.1f rtt %.0f back %.2f",
                stretch, follows, behind, rested ?: 0, hitches, drawMs, absorbMs, pacer.rtt * 1000, back,
            )
    }

    private var roll: Roll? = null

    /** 上一次认出来的会挪的那一块：下一次一按下就能盖上，不用等认出来 */
    private var known: Known? = null

    /** 上一次估出来的来回要多久、程序是不是照着翻（同一个会话里差不多） */
    private var rttSeen = 0.15
    private var leadSeen = false
    private var swipe: Swipe? = null

    /** 拖了几次（页面拷下的每一帧带着是第几次的：上一次的晚到了不认） */
    private var rolls = 0

    /** 这一帧里要说给页面的（flush 攒成一条：页面一起办完再画，不会先照旧的位置画一帧） */
    private val said = ArrayList<String>()

    private fun say(s: String) {
        said.add(s)
    }

    /** 攒着的说给页面：一句照原样，几句是 z 加换行隔开的几句（每一句里都没有换行） */
    private fun flush() {
        if (said.isEmpty()) return
        host.tell(if (said.size == 1) said[0] else "z" + said.joinToString("\n"))
        said.clear()
    }

    /**
     * 上一次拖动的结果（TestDriver 用）：那头翻了几行（本地的回滚是停在第几行）、处理了几帧、其中自己画的几帧（这边总是 0：都是页面拷下来的）、
     * 盖着的那一层摆了几次、让页面翻过去画了几次（draws，只有本地的回滚有）、手指带着走时露出没拼上的行的几帧（blank），后面是 Roll.metrics
     */
    var rolled: String? = null
        private set

    /** Choreographer 上一次叫是什么时候；最近几次叫的间隔（秒，vsyncSeen 个，最多 VSYNC_KEEP，下一个写在 vsyncNext）、量出来的一帧多长；还要跳过几次 */
    private var vsyncAt = Double.NaN
    private val vsyncGaps = DoubleArray(VSYNC_KEEP)
    private var vsyncSeen = 0
    private var vsyncNext = 0
    private var vsyncPeriod = Double.NaN
    private var vsyncSkip = 0

    /**
     * Choreographer 每一帧叫一次（TermView 的 rollFrame；now：这一帧的时刻，秒；refresh：屏幕报的每秒几帧）。一帧多长照最近几次叫的
     * 间隔里最短的那个：屏幕报的不一定是给这个 App 的（省电、系统限了帧率时 120 的屏只叫 60 次），主线程卡了的间隔只会更长。停了一会儿
     * 再叫的这一次就走、间隔从头量（量出来以前照上回量的，没量过照屏幕报的）。降到稳定的 60 时（DragPace）隔几次走一次：120、144 的
     * 两次走一次；走的那一次 tick
     */
    fun vsync(now: Double, refresh: Double) {
        val gap = now - vsyncAt
        vsyncAt = now
        if (!(gap < VSYNC_STALE)) {
            vsyncSeen = 0
            vsyncNext = 0
            vsyncSkip = 0
        } else if (gap > VSYNC_MIN) {
            vsyncGaps[vsyncNext] = gap
            vsyncNext = (vsyncNext + 1) % VSYNC_KEEP
            vsyncSeen = min(vsyncSeen + 1, VSYNC_KEEP)
            var shortest = gap
            for (i in 0 until vsyncSeen) shortest = min(shortest, vsyncGaps[i])
            vsyncPeriod = shortest
        }
        if (vsyncSkip > 0) {
            vsyncSkip -= 1
            return
        }
        val period = if (vsyncPeriod.isNaN()) 1 / refresh else vsyncPeriod
        val stride = pace.stride(1 / period)
        vsyncSkip = stride - 1
        tick(now, stride * period)
    }

    /**
     * 手指按下：惯性停住（和列表一样）。没拖起来就松开的，停在最近的一行（letGo）。本地的回滚松了手、正往整行上靠时按下：到此为止
     * （Mac 点了终端也是），页面先翻到停的那一行，点的网址、选的字照它找
     */
    fun touchDown() {
        val r = roll ?: return
        if (r.released) {
            if (r.target == ScrollTarget.Native) end()
            return
        }
        if (!r.gliding) return
        r.gliding = false
        r.speed = 0.0
        r.touching = true
        r.held = true
    }

    /** 按住停了惯性、没拖起来就松开了（拖起来了的经 lifted、cancelled 收尾）：停下。回 true 是这一下用掉了（不算点了一下） */
    fun letGo(now: Double): Boolean {
        val r = roll ?: return false
        if (!r.held) return false
        r.held = false
        r.touching = false
        settle(r, now)
        return true
    }

    /** 上下拖起来了：这一次归这里（回 true）；终端还没排好、页面还没量好一格多大时不归（TermView 照旧一行一行地翻 xterm.js 的回滚） */
    fun began(now: Double): Boolean {
        val r = roll ?: start(now) ?: return false
        r.touching = true
        r.held = false
        r.gliding = false
        r.released = false
        r.pacer.resume()
        return true
    }

    /** 拖着：手指又走了 lines 行，在 x、y */
    fun dragged(lines: Double, x: Float, y: Float, now: Double) {
        // 拖着的时候这一次拖动停了（会话改了大小：按方向键翻 less 算打字，会话改成照手机排；程序换了）：照新的画面接着拖
        val r = roll ?: start(now) ?: return
        r.finger += lines
        r.x = x
        r.y = y
    }

    /** 松手：每秒还走 speed 行；fling（够快：TermView 照 FLING_MIN 算）就照惯性滑，不然停下 */
    fun lifted(speed: Double, fling: Boolean, now: Double) {
        val r = roll ?: return
        r.touching = false
        if (fling) {
            r.gliding = true
            r.speed = speed
        } else {
            settle(r, now)
        }
    }

    /** 拖着的时候被打断了（系统收走了这一串触摸、多了一个手指）：停下 */
    fun cancelled(now: Double) {
        val r = roll ?: return
        r.touching = false
        settle(r, now)
    }

    /** 页面刚拷下的一帧（第 epoch 次拖动里的第 frame 帧，每一行的字；拷它花了 ms 毫秒）：下一次 tick 里处理，没处理的只留最新的一帧 */
    fun drew(epoch: Int, frame: Int, rows: List<String>, ms: Double) {
        val r = roll ?: return
        if (epoch != r.epoch || r.target == ScrollTarget.Native) return
        // 按下时的那一帧还没处理：留着它，认的从它算起（之后的不顶掉）
        if (r.watch == null && r.drawn != null) return
        r.drawn = Drawn(frame, rows, ms = ms)
        r.drawMs = max(r.drawMs, ms)
    }

    /**
     * 本地的回滚：页面刚画好的一帧（第 epoch 次拖动里的第 frame 帧；那时翻到了 at、能翻到 lo..hi，让翻过去画的已经画到了第 filled 次；
     * 拷它花了 ms 毫秒）：下一次 tick 里拼进去，没处理的只留最新的一帧（每一帧都是整屏、知道翻到了哪）
     */
    fun drewLocal(epoch: Int, frame: Int, ms: Double, at: Int, lo: Int, hi: Int, filled: Int) {
        val r = roll ?: return
        if (epoch != r.epoch || r.target != ScrollTarget.Native) return
        r.drawn = Drawn(frame, emptyList(), at, ms)
        r.local = lo to hi
        r.filled = max(r.filled, filled)
        r.drawMs = max(r.drawMs, ms)
    }

    /** 本地的回滚：页面认不出开始时的那一行了（清了回滚、挤掉的行多过了它）：到此为止，不再翻 */
    fun lost(epoch: Int) {
        val r = roll ?: return
        if (epoch == r.epoch && r.target == ScrollTarget.Native) end(keep = true)
    }

    /** 这边打了字、粘贴了（页面滚到最下面）：本地的回滚到此为止，不再翻；程序自己翻页的照旧（iPhone 也是） */
    fun typed() {
        val r = roll ?: return
        if (r.target == ScrollTarget.Native) end(keep = true)
    }

    /**
     * 拖起来的那一刻：照现在屏幕上的这一帧算起（页面马上重画一遍、拷下来交过来：上一次认出过会挪的那一块的、本地的回滚，交来就盖上）
     */
    private fun start(now: Double): Roll? {
        val target = host.target
        val g = host.grid ?: return null
        if (host.cell <= 0.0) return null
        val wheel = target == ScrollTarget.Wheel
        val pacer = WheelPacer(
            burst = if (wheel) 3 else 6,
            rush = if (wheel) 8 else 12,
            rtt = rttSeen,
            leading = leadSeen,
            reach = WheelPacer.reach(g.second),
        )
        rolls += 1
        val r = Roll(rolls, target, g.first, g.second, host.cell, pacer)
        roll = r
        pace.begin(now)
        r.last = now
        r.startedAt = now
        say(if (target == ScrollTarget.Native) "r$rolls 1" else "r$rolls")
        flush()
        host.frames(true)
        return r
    }

    /** 松手了（惯性也停了）：停在哪一行（程序自己翻页的由 WheelPacer 定，本地的回滚是手指最近的那一行），画面用弹簧过去 */
    private fun settle(r: Roll, now: Double) {
        if (r.released) return
        r.released = true
        r.gliding = false
        r.speed = 0.0
        r.stoppedAt = now
        if (r.target == ScrollTarget.Native) {
            val n = roundAway(r.finger).toInt()
            r.finger = (r.local?.let { (lo, hi) -> n.coerceIn(lo, hi) } ?: n).toDouble()
        } else {
            r.finger = r.pacer.rest(r.finger).toDouble()
            r.rested = r.finger.toInt()
        }
        r.follow.jump(r.finger)
    }

    /** 每一帧一次（now：这一帧的时刻，秒；interval：一帧多长）。和 iPhone 的 tick 一句对一句（KitTests 的 drag 照它的先后） */
    fun tick(now: Double, interval: Double) {
        val r = roll ?: run {
            host.frames(false)
            return
        }
        val gap = now - r.last
        if (FramePacer.missed(gap, interval)) r.hitches += 1
        // 主线程跟不上屏幕最高的那一档（漏帧漏得密）：当场降到稳定的 60（vsync 照 stride 隔几次走一次）
        pace.frame(now, gap, interval)
        if (r.ticks == 0) r.firstTick = now
        r.ticks += 1
        val dt = min(max(gap, 0.0), 0.05)
        r.last = now
        // 程序不翻了（关了鼠标上报、离开了备用屏幕）、终端换了大小：到此为止，露出底下 xterm.js 画的
        val g = host.grid
        if (host.target != r.target || g == null || g.first != r.cols || g.second != r.rows) {
            end()
            return
        }
        absorb(r, now)
        swiping(r, now)
        if (r.gliding) {
            r.finger += r.speed * dt
            r.speed *= DECELERATION.pow(dt * 1000)
            // 本地的回滚滑过了头（往外走着）：很快停下，再弹回那一头（UIScrollView 滑到头那样）
            val b = r.local
            if (r.target == ScrollTarget.Native && b != null && (r.finger > b.second && r.speed > 0 || r.finger < b.first && r.speed < 0)) {
                r.speed *= EDGE_DECELERATION.pow(dt * 1000)
            }
            if (abs(r.speed) * r.cell < GLIDE_END) settle(r, now)
        } else if (r.touching && dt > 0) {
            // 手指的速度：照这一帧走了多少平滑一下（手指停住时不再有移动的事件）
            val inst = (r.finger - r.seen) / dt
            r.speed += (inst - r.speed) * (1 - exp(-dt / 0.05))
            if (abs(r.speed) >= HOLD_SPEED) r.movedAt = now
        }
        r.seen = r.finger
        if (!r.released) r.follow.follow(r.finger)
        if (r.target == ScrollTarget.Native) {
            local(r, now, dt)
        } else {
            program(r, now, dt)
        }
        r.veil?.show(r.follow.position)
        if (r.veil != null) r.shown += 1
        r.track(r.finger)
        if (r.released) {
            val done = if (r.target == ScrollTarget.Native) r.follow.settled else r.pacer.arrived(now) && (r.veil == null || r.follow.settled)
            val quiet = now - max(r.stoppedAt, r.pacer.answeredAt)
            if (done || quiet > max(SETTLE_MAX, 6 * r.pacer.rtt) || now - r.stoppedAt > SETTLE_CAP) end()
        }
        flush()
    }

    /** 程序自己翻页的这一帧：照节奏发滚轮、方向键，画面照手指走、还在路上的先走过去 */
    private fun program(r: Roll, now: Double, dt: Double) {
        val n = when {
            // 页面还没交来按下时的那一帧（iPhone 按下时当场画一张）：先不发，不然那一帧里也许已经翻过了、认的少算（最多等 BASE_WAIT）
            r.watch == null && now - r.startedAt < BASE_WAIT -> 0
            r.released -> r.pacer.toward(now)
            else -> r.pacer.due(r.finger, r.speed, now, hold = r.touching && now - r.movedAt > HOLD_AFTER)
        }
        if (n != 0) push(n, r)
        r.pacer.expire(now)
        // 松手以后 goal 改了（到顶翻不动了、那头自己挪了）：照 goal 停（多要了的、加速翻过了头的由 toward 退回手指停下的那一行）
        val goal = r.pacer.goal
        if (r.released && goal != null && goal.toDouble() != r.finger) {
            r.finger = goal.toDouble()
            r.follow.jump(r.finger)
        }
        // 还在路上的那几行：画面先照手指走过去（没到的空着，到了补上）
        r.follow.expect(r.pacer.expected(now))
        r.veil?.bounds?.let { (lo, hi) -> r.follow.bound(lo, hi) }
        r.follow.step(dt)
        r.veil?.bounds?.let { (lo, hi) -> r.stretch = maxOf(r.stretch, r.follow.position - hi, lo - r.follow.position) }
    }

    /**
     * 本地的回滚这一帧（Mac 的 tick 里 native 的那一路）：画面照手指摆，拉过头照真的头尾（页面说的 lo..hi）；盖着的那一层还缺的几行
     * 让页面翻过去画（fill）
     */
    private fun local(r: Roll, now: Double, dt: Double) {
        val b = r.local
        if (b != null) r.follow.bound(b.first.toDouble(), b.second.toDouble())
        r.follow.step(dt)
        if (b == null) return
        fill(r, b, now)
        val p = r.follow.position
        r.stretch = maxOf(r.stretch, p - b.second, b.first - p)
        val v = r.veil?.bounds
        if (v != null && !r.released && max(0.0, min(p, b.second.toDouble()) - v.second) + max(0.0, v.first - max(p, b.first.toDouble())) > 0.05) r.blank += 1
    }

    /**
     * 本地的回滚：盖着的那一层摆到现在的位置还缺的几行，让页面翻过去画（j 翻到第几行 第几次；LocalFill）。页面过两三帧才交来（Mac 一帧里
     * 当场画两次）：一次只等一帧，往手指走的方向多算这么久手指走的；盖上以前不翻（底下的 xterm.js 翻过去露得出来）
     */
    private fun fill(r: Roll, b: Pair<Int, Int>, now: Double) {
        val v = r.veil ?: return
        if (r.filled < r.fill && now - r.askedAt < FILL_WAIT) return
        val heading = if (r.released) 0 else if (r.speed > HOLD_SPEED) 1 else if (r.speed < -HOLD_SPEED) -1 else 0
        val covered = v.bounds?.let { (lo, hi) -> Span(roundAway(-hi).toInt(), r.rows - roundAway(lo).toInt()) }
        val ahead = if (heading == 0) 0 else ceil(abs(r.speed) * FILL_LEAD).toInt()
        val at = LocalFill.next(r.follow.position, heading, covered, b.first, b.second, r.rows, ahead) ?: return
        r.fill += 1
        r.askedAt = now
        r.draws += 1
        say("j$at ${r.fill}")
    }

    /** 处理页面刚拷下的那一帧：本地的回滚照翻到的那一行拼进去；程序自己翻页的认出挪了几行再拼 */
    private fun absorb(r: Roll, now: Double) {
        val d = r.drawn ?: return
        r.drawn = null
        val began = System.nanoTime()
        try {
            r.frames += 1
            if (r.target == ScrollTarget.Native) {
                val v = r.veil
                if (v != null) {
                    v.land(d.frame, Span(0, r.rows), d.at)
                } else {
                    // 头一帧过两三帧才交来（Mac 拖起来时当场画）：画面先摆在这一帧翻到的地方（屏幕上正是它，看不出盖上），再用弹簧赶上手指
                    r.local?.let { (lo, hi) -> r.follow.bound(lo.toDouble(), hi.toDouble()) }
                    r.follow.hold(d.at.toDouble())
                    cover(r, d.frame, Span(0, r.rows), d.at)
                }
                return
            }
            val w = r.watch
            if (w == null) {
                val start = known?.takeIf { it.cols == r.cols && it.rows == r.rows }?.region
                val first = ScreenWatch(d.rows, start)
                r.watch = first
                first.region?.let { cover(r, d.frame, it) }
                based(r, d.frame)
                return
            }
            when (val seen = w.see(d.rows)) {
                is ScreenWatch.Seen.Moved -> {
                    val s = seen.shift
                    val before = r.pacer.confirmed
                    r.pacer.moved(s.k, now)
                    r.pacer.rush = max(r.pacer.burst, min(if (r.target == ScrollTarget.Wheel) 8 else 12, s.region.count / 4))
                    val v = r.veil
                    val base = r.base
                    if (v != null) {
                        v.land(d.frame, s.region, r.pacer.confirmed)
                    } else if (!r.lost && base != null) {
                        // 头一次认出会挪的那一块：上一帧、这一帧拼起来盖上，画面先摆在那头已经翻到的地方（屏幕上正是这一帧），再赶上手指；
                        // 那头翻过了手指（多要的、加速多翻的）：手指从那头翻到的地方算起，画面不往回退
                        cover(r, base, s.region, before)
                        r.veil?.land(d.frame, s.region, r.pacer.confirmed)
                        r.veil?.bounds?.let { (lo, hi) -> r.follow.bound(lo, hi) }
                        if (!r.released) {
                            val ahead = r.pacer.ahead(r.finger)
                            r.finger += ahead
                            r.seen += ahead
                            r.follow.follow(r.finger)
                        }
                        r.follow.hold(r.pacer.confirmed.toDouble())
                    }
                    based(r, d.frame)
                }
                ScreenWatch.Seen.Same -> {
                    // 原地冒出来、不跟着挪的那几行（ScreenWatch 去掉了）露出底下 xterm.js 画的
                    r.veil?.let { v -> v.land(d.frame, w.region ?: v.region, r.pacer.confirmed) }
                    based(r, d.frame)
                }
                ScreenWatch.Seen.Unsure -> {}
                ScreenWatch.Seen.Lost -> {
                    // 整屏换了：不盖了，这一次拖动照旧发滚轮、方向键
                    r.lost = true
                    r.base = null
                    uncover(r)
                }
            }
        } finally {
            // 拷它、处理它一共多久（FramePacer 看够不够快、统计里的「拼一帧最长」）
            val ms = (System.nanoTime() - began) / 1e6
            r.absorbMs = max(r.absorbMs, ms)
            pace.event(d.ms + ms)
        }
    }

    /**
     * 认过的上一帧是第 frame 帧：还没盖上时头一次盖上从它拷，说给页面留着它（页面只留最近几帧：App 卡一下、那头接着画的多了会扔掉；
     * iPhone 留着的是那一张图）
     */
    private fun based(r: Roll, frame: Int) {
        r.base = frame
        if (r.veil == null && !r.lost) say("f$frame")
    }

    /** 盖上：从这一帧（第 frame 帧）起拼 */
    private fun cover(r: Roll, frame: Int, region: Span, at: Int = 0) {
        val v = ScrollVeil(ScrollTape.keep(r.rows), ::say)
        v.land(frame, region, at)
        r.veil = v
        if (r.target != ScrollTarget.Native) v.bounds?.let { (lo, hi) -> r.follow.bound(lo, hi) }
        v.show(r.follow.position)
    }

    private fun uncover(r: Roll) {
        val v = r.veil ?: return
        v.remove()
        r.veil = null
    }

    /**
     * 这一次拖动到此为止（停稳了、程序不翻了、终端不在了、打了字）：撤掉盖着的，记下认出来的那一块、估出来的来回。本地的回滚让页面
     * 先翻到看着的那一行（停稳了的就是停的那一行，和盖着的那一层一模一样），画好了那一帧再撤掉（e 第几行：看不出换过）；keep 的不翻
     * （e：打了字，页面自己滚到最下面；认不出开始时的那一行了）
     */
    fun end(keep: Boolean = false) {
        val r = roll ?: return
        roll = null
        host.frames(false)
        var moved = r.pacer.confirmed
        if (r.target == ScrollTarget.Native) {
            val b = r.local
            if (keep) {
                moved = b?.first ?: 0
                say("e")
            } else {
                // 还在往整行上靠（松了手又按下）：先摆到那一行，撤掉时和底下画的一样
                val n = roundAway(if (r.released) r.finger else r.follow.position).toInt()
                moved = b?.let { (lo, hi) -> n.coerceIn(lo, hi) } ?: n
                r.veil?.show(moved.toDouble())
                if (b != null && n <= b.first) {
                    // 停在最新那一屏：页面滚到最下面（b）。照上一帧说的那一行翻的话，这两三帧里又来了的几行翻不到、页面还当是翻上去了，往后的输出不跟着走
                    say("e")
                    say("b")
                } else {
                    say("e$moved")
                }
            }
            r.veil = null
        } else {
            uncover(r)
            say("r0")
            r.watch?.region?.let { known = Known(it, r.cols, r.rows) }
            rttSeen = r.pacer.rtt
            leadSeen = r.pacer.leading
        }
        flush()
        pace.end(
            r.ticks, r.last - r.firstTick, r.hitches, r.behind, r.drawMs, r.absorbMs,
            if (r.target == ScrollTarget.Native) null else r.pacer.rtt * 1000,
        )
        val got = "$moved frames ${r.frames} rendered 0 veil ${r.shown} draws ${r.draws} blank ${r.blank} " + r.metrics
        rolled = got
        swipe?.let {
            swipe = null
            it.done(got)
        }
    }

    /** 发 n 格（往回看是正）：滚轮在手指那一格，方向键照程序要的写法；一次写出去 */
    private fun push(n: Int, r: Roll) {
        if (r.target == ScrollTarget.Wheel) host.wheel(n, r.x, r.y) else host.arrows(n)
    }

    /**
     * TestDriver 用：当成手指在 x、y 往下拖 rows 行（seconds 秒匀速拖完；负的是往上拖），松手时每秒还走 fling 行；拖动的那一路和手指的
     * 一样。halfway：松手的那一刻（盖着的那一层正在挪）。停稳了交出 rolled（拖不了是 no）
     */
    fun testSwipe(rows: Double, seconds: Double, fling: Double, x: Float, y: Float, now: Double, halfway: () -> Unit, done: (String) -> Unit) {
        if (roll != null) return done("no")
        val r = start(now) ?: return done("no")
        r.x = x
        r.y = y
        swipe = Swipe(rows, max(seconds, 0.01), fling, now, halfway, done)
    }

    /** testSwipe：手指照时间匀速往下拖，拖完松手。和手势一样每一帧加上这一帧拖的（头一次盖上时手指会被挪到那头翻到的地方） */
    private fun swiping(r: Roll, now: Double) {
        val s = swipe ?: return
        if (!r.touching) return
        val p = min(1.0, (now - s.start) / s.seconds)
        r.finger += s.rows * p - s.moved
        s.moved = s.rows * p
        if (p < 1) return
        r.touching = false
        r.seen = r.finger
        if (s.fling != 0.0) {
            r.gliding = true
            r.speed = s.fling
        } else {
            settle(r, now)
        }
        s.halfway()
    }

    companion object {
        /** 松手后的惯性每毫秒剩下多少：和 UIScrollView 的 .normal 一样（iPhone 的 deceleration） */
        const val DECELERATION = 0.998

        /** 松手时手指每秒走不到这么多 CSS 像素（终端原样大小时的，iPhone 的点）的不滑（flingMin） */
        const val FLING_MIN = 150.0

        /** 惯性慢到每秒这么多 CSS 像素以下就停（glideEnd） */
        const val GLIDE_END = 30.0

        /** 手指每秒走不到这么多行、按着不动这么久（秒）算停住了（那头退到手指最近的那一行） */
        const val HOLD_SPEED = 0.5
        const val HOLD_AFTER = 0.12

        /**
         * 松手以后盖到什么时候：那头这么久（秒，或者 6 个来回）没照着发的翻就不等了，一共最多 SETTLE_CAP 秒（往回退得多、来回长时一直在翻
         * 就接着等；那头一直在动——停在最下面时一直有新的输出——也不一直盖着）
         */
        const val SETTLE_MAX = 1.5
        const val SETTLE_CAP = 4.0

        /** 按下时的那一帧最多等多久（秒）才开始发：页面卡住了也不一直不动（平常一两帧就到） */
        const val BASE_WAIT = 0.25

        /** 本地的回滚：让页面翻过去画的那一帧过这么久（秒）没交来就再说一次；往手指走的方向多算手指这么久（秒）走的几行（页面两三帧才交来） */
        const val FILL_WAIT = 0.5
        const val FILL_LEAD = 0.1

        /** 本地的回滚滑过了头时惯性每毫秒剩下多少：几十毫秒里停下，再弹回那一头 */
        const val EDGE_DECELERATION = 0.97

        /**
         * vsync：一帧多长照最近这么多次叫的间隔里最短的；隔这么久（秒）以上的是停了一会儿再叫的（从头量），这么短以下的不当真（屏幕最多
         * 每秒 240 帧）
         */
        const val VSYNC_KEEP = 8
        const val VSYNC_STALE = 0.05
        const val VSYNC_MIN = 1.0 / 240
    }
}
