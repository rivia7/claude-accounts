// 协议核心的对照测试：ios/Tests/KitTests/main.swift 里手指拖动终端时的平滑滚动（Scroll.kt / Scroll.swift，docs/dev/ios.md「滚动」）、最后那一段
// 定时任务（Schedule.kt / Schedule.swift），一项对一项。KitTests.kt 的 kitTests 最后调它们（scrollChecks、panelChecks、scheduleChecks）
package com.cca.remote.guest

import com.cca.remote.kit.DragStats
import com.cca.remote.kit.FramePacer
import com.cca.remote.kit.HostResume
import com.cca.remote.kit.Json
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ManageWait
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.ScheduleChange
import com.cca.remote.kit.ScheduleFate
import com.cca.remote.kit.ScheduleReply
import com.cca.remote.kit.ScheduleRunState
import com.cca.remote.kit.ScheduleWhen
import com.cca.remote.kit.ScreenPanel
import com.cca.remote.kit.ScreenShift
import com.cca.remote.kit.ScreenWatch
import com.cca.remote.kit.ScrollFollow
import com.cca.remote.kit.ScrollTape
import com.cca.remote.kit.Span
import com.cca.remote.kit.WheelPacer
import com.cca.remote.kit.roundAway
import com.cca.remote.kit.utf8
import kotlin.math.abs
import kotlin.math.ceil
import kotlin.math.exp
import kotlin.math.max
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sign

/**
 * 照 Claude Code 2.1.336 全屏界面的样子造的几帧（40 行：往回翻时第 0 行是那一问、第 34 行是「Jump to bottom」，35–39 行是输入框那一截）
 * 认不认得出挪了几行、几帧拼成的一条、什么时候发几格、盖着的那一层摆在哪
 */
internal fun scrollChecks() {
    fun screen(first: Int, header: Boolean = true, pill: Boolean = true): List<String> {
        val rows = ArrayList<String>()
        for (r in 0 until 35) {
            if (r == 0 && header) {
                rows.add("❯ LONG list please")
            } else if (r == 34 && pill) {
                rows.add("                Jump to bottom (click) ↓")
            } else {
                val n = first + r
                rows.add(if (n % 7 == 3) "" else "  - line ${n} ${listOf("alpha", "bravo", "charlie")[n % 3]}")
            }
        }
        return rows + listOf("                                   ◐ medium · /effort", "─".repeat(55), "❯", "─".repeat(55), "  ⏵⏵ auto mode on (shift+tab to cycle)")
    }
    val moved = { k: Int, top: Int, bottom: Int -> ScreenWatch.Seen.Moved(ScreenShift(k, top, bottom)) }
    val same = ScreenWatch.Seen.Same
    val s0 = screen(100)
    check(ScreenShift.find(s0, screen(97)) == ScreenShift(3, 1, 34), "滚动：往回翻 3 行，挪的是第 1..<34 行（那一问、Jump to bottom 不动）")
    check(ScreenShift.find(s0, screen(105)) == ScreenShift(-5, 1, 34), "滚动：往新的翻 5 行")
    check(
        ScreenShift.find(screen(100, header = false, pill = false), screen(97, header = false, pill = false)) == ScreenShift(3, 0, 35),
        "滚动：停在最下面时挪的是第 0..<35 行",
    )
    check(ScreenShift.find(s0, s0) == null, "滚动：没挪")
    val changed = s0.toMutableList()
    changed[10] = "  - something else"
    check(ScreenShift.find(s0, changed) == null, "滚动：原地改了一行不算挪")
    val alike = List(30) { "│ same │" } + listOf("fixed")
    check(ScreenShift.find(alike, alike) == null, "滚动：几行一模一样的看不出挪没挪")
    check(ScreenShift.find(s0, screen(71)) == ScreenShift(29, 1, 34), "滚动：一下挪 29 行，对得上的有字的还有 3 行")
    check(ScreenShift.find(s0, screen(70)) == null, "滚动：对得上的有字的不到 3 行认不出来")

    // 一帧分两次画：先画了上面一半（挪了）、下面还没动。不拿它当上一帧，下一帧（画完了）照没画的那一帧比
    val w = ScreenWatch(s0, Span(1, 34))
    val half = screen(97).toMutableList()
    for (r in 18 until 34) half[r] = s0[r]
    check(w.see(half) == ScreenWatch.Seen.Unsure, "滚动：画了一半的一帧认不出来")
    check(w.see(screen(97)) == moved(3, 1, 34) && w.rows == screen(97), "滚动：画完了照上一帧认")
    val header = screen(97).toMutableList()
    header[0] = "❯ another question"
    check(w.see(header) == same, "滚动：只有那一问换了是没挪")
    val other = (0 until 40).map { "other screen ${it}" }
    check(
        w.see(other) == ScreenWatch.Seen.Unsure && w.see(other) == ScreenWatch.Seen.Unsure && w.see(other) == ScreenWatch.Seen.Lost,
        "滚动：接连三帧认不出来是整屏换了",
    )
    val fresh = ScreenWatch(screen(100, header = false, pill = false))
    check(fresh.see(screen(97, header = false, pill = true)) == moved(3, 0, 34) && fresh.region == Span(0, 34), "滚动：头一次认出来的那一块")
    // 从最底下往回翻：头一帧整块（0..<35）都挪了，下一帧原地在第 0 行冒出那一问、第 34 行冒出 Jump to bottom：这两行不跟着挪
    val bottom = ScreenWatch(screen(100, header = false, pill = false))
    check(bottom.see(screen(97, header = false, pill = false)) == moved(3, 0, 35) && bottom.region == Span(0, 35), "滚动：从最底下往回翻的头一下整块都挪")
    check(bottom.see(screen(97)) == same && bottom.region == Span(1, 34), "滚动：原地冒出来的那一问、Jump to bottom 从挪动的那一块里去掉：${bottom.region}")
    check(bottom.see(screen(94)) == moved(3, 1, 34) && bottom.region == Span(1, 34), "滚动：去掉以后接着认")
    val inPlace = ScreenWatch(screen(100, header = false, pill = false))
    inPlace.see(screen(97, header = false, pill = false))
    val edits = screen(97).toMutableList()
    edits[17] = "  - changed in place"
    check(inPlace.see(edits) == same && inPlace.region == Span(0, 35), "滚动：中间也有原地变了的，最上面、最下面那几行照旧算挪动的那一块")
    val lower = screen(97, header = false, pill = false).toMutableList()
    lower[33] = "  ✻ Thinking…"
    lower[34] = "  more"
    inPlace.see(screen(97, header = false, pill = false))
    check(inPlace.see(lower) == same && inPlace.region == Span(0, 33), "滚动：只有最下面两行原地变了，去掉这两行")
    val small = ScreenWatch(s0)
    val corner = s0.toMutableList()
    for (r in 2 until 12) corner[r] = s0[r - 1]
    corner[1] = "new"
    check(small.see(corner) != moved(1, 1, 12), "滚动：头一次只挪了一小块（不到四成）不算")

    // 节奏：手指每秒 20 行往回拖一秒、按着不动，那头 0.1 秒以后照着翻（一格一行）
    val p = WheelPacer()
    val arrive = ArrayList<Pair<Double, Int>>()
    var t = 0.0
    var okBurst = true
    var okGap = true
    var lastT = -1.0
    while (t < 1.6) {
        val target = min(t, 1.0) * 20
        for (a in arrive) if (a.first <= t) p.moved(a.second, t)
        arrive.removeAll { it.first <= t }
        val v = if (t < 1.0) 20.0 else 0.0
        val n = p.due(target, v, t, hold = t >= 1.12)
        if (n != 0) {
            okBurst = okBurst && abs(n) <= 3
            okGap = okGap && (lastT < 0 || t - lastT >= WheelPacer.gap - 1e-9)
            lastT = t
            arrive.add(t + 0.1 to n)
        }
        p.expire(t)
        t += 1.0 / 120
    }
    check(okBurst && okGap, "滚动的节奏：一次最多 3 格、隔开 50 毫秒以上")
    check(p.confirmed == p.asked && p.confirmed == 20, "滚动的节奏：手指到 20 行按着，那头停在 20 行（提前多要的退回来）：${p.confirmed}")
    check(abs(p.rtt - 0.1) < 0.03, "滚动的节奏：估出来的来回 ${p.rtt}")
    check(p.rest(20.0) == 20 && p.arrived(t), "滚动的节奏：松手停在手指那一行")
    // 松手时还没要够：要到手指最近的那一行；发过去的翻过了头（加速了）退回来；那头自己挪了（来了新的输出）照那头的；翻不动了停在原地
    val q = WheelPacer()
    q.due(2.0, 10.0, 0.0)
    q.moved(2, 0.1)
    check(q.rest(4.4) == 4 && !q.arrived(0.1) && q.toward(0.1) == 2 && q.toward(0.12) == 0, "滚动的节奏：松手以后要够")
    q.moved(3, 0.2)
    check(q.goal == 4 && !q.arrived(0.2) && q.toward(0.2) == -1, "滚动的节奏：加速翻过了头，退回手指停下的那一行")
    q.moved(-1, 0.3)
    check(q.confirmed == 4 && !q.arrived(0.3) && q.arrived(0.5), "滚动的节奏：退回来了（最后发的那一下也该传回来了才算停稳）")
    q.moved(-2, 1.0)
    check(q.goal == 2 && q.arrived(1.0), "滚动的节奏：松手以后那头自己挪了：停在那头停下的地方")
    val stuck = WheelPacer()
    stuck.due(3.0, 10.0, 0.0)
    stuck.rest(3.0)
    check(stuck.expire(1.0) && stuck.goal == 0 && stuck.arrived(1.0), "滚动的节奏：翻不动了停在原地")
    // 翻不动的那一头：再往那边发的不指望、松手停在那头停下的地方；那头往那边翻了就接着指望
    stuck.resume()
    stuck.due(4.0, 10.0, 1.0)
    check(stuck.pending && stuck.expected(1.0) == null && stuck.rest(4.0) == 0, "滚动的节奏：翻不动的那一头不指望")
    stuck.resume()
    stuck.moved(1, 1.05)
    check(stuck.expected(1.05) == stuck.asked, "滚动的节奏：那头又往那边翻了，接着指望")
    // 手指按着不动：提前多要了的退回来；往前发的还没见到时先不往回要（两头的混在一起，传回来的一帧分不清是哪一下的）
    val hold = WheelPacer(leading = true)
    hold.due(1.0, 6.0, 0.0)
    check(hold.asked == 3 && hold.due(1.2, 0.0, 0.06, hold = true) == 0, "滚动的节奏：往前发的还没见到，先不往回要")
    hold.moved(hold.asked, 0.1)
    val back = hold.due(1.2, 0.0, 0.2, hold = true)
    check(hold.asked == 1 && back == -2, "滚动的节奏：按着不动退到手指最近的那一行：${back}")
    // 提前多要：画面传回来时手指已经又走了一个多来回，拼出来的那一条要比手指先到（程序翻过一次以后；最多 reach 行）
    val lead = WheelPacer(rtt = 0.1, reach = WheelPacer.reach(40))
    check(
        lead.reach == 30 && WheelPacer.reach(10) == 12 && ScrollTape.keep(10) == 16 && ScrollTape.keep(40) == 40,
        "滚动的节奏：最多多要拼出来的那一条两头各留的四分之三",
    )
    check(lead.lead(30.0) == 0.0, "滚动的节奏：程序还没翻过不多要")
    lead.leading = true
    check(
        abs(lead.lead(30.0) - (30 * (1.5 * 0.1 + 0.1) + 2)) < 1e-9 && lead.lead(500.0) == 30.0,
        "滚动的节奏：照手指的速度和来回多要：${lead.lead(30.0)}",
    )
    val first = lead.due(0.5, 30.0, 0.0)
    check(first == 3, "滚动的节奏：那头还没传回来过，一次最多 3 格：${first}")
    lead.moved(3, 0.1)
    val second = lead.due(3.5, 30.0, 0.1)
    check(second == 8, "滚动的节奏：落后多了一次 8 格：${second}")
    // 在路上的：画面先往那儿走；1.5 个来回加 0.1 秒还没传回来的不指望
    val way = WheelPacer(rtt = 0.1, leading = true)
    way.due(0.5, 6.0, 0.0)
    check(way.asked == 3 && way.expected(0.2) == 3, "滚动的节奏：在路上的那几下到了，那头翻到第 3 行")
    check(way.pending && way.expected(0.26) == null, "滚动的节奏：早该传回来的不指望")
    way.moved(3, 0.3)
    check(way.expected(0.3) == null, "滚动的节奏：都到了")
    // 松手以后往回退时那头吞了一格（停了一会儿以后的头一格）：传回来的少了、那头又静下来了，马上照见到的再要（等太久了再要，
    // 再要的头一格又是停了一会儿以后的）。被吞了的也许只是晚到（网络卡了）：停稳前等它，到了照那头自己挪的算、多翻的退回来
    for (late in listOf(false, true)) {
        val quiet = WheelPacer(rtt = 0.1)
        quiet.moved(5, 0.0)
        quiet.rest(3.0)
        val backed = quiet.toward(0.0)
        quiet.moved(-1, 0.1)
        check(
            backed == -2 && quiet.toward(0.15) == 0 && quiet.toward(0.25) == -1 && quiet.asked == 3,
            "滚动的节奏：传回来的少了，静下来了马上再要",
        )
        quiet.moved(-1, 0.35)
        check(quiet.confirmed == 3 && !quiet.arrived(0.45), "滚动的节奏：被吞了的也许还在路上，先不算停稳")
        if (late) {
            quiet.moved(-1, 0.5)
            check(quiet.goal == 3 && quiet.toward(0.5) == 1, "滚动的节奏：被吞了的晚到了，不当那头自己挪的，多翻的退回来")
            quiet.moved(1, 0.6)
            check(quiet.confirmed == 3 && quiet.arrived(0.85), "滚动的节奏：晚到的退回来了")
        } else {
            check(
                !quiet.expire(0.8) && !quiet.arrived(0.8) && !quiet.expire(0.9) && quiet.arrived(0.9),
                "滚动的节奏：那头一直没再挪，不等了",
            )
        }
    }
    // 再要的那一下整个被吞了（一下也没传回来）：等太久了再要一次，还不动停在那头停下的地方
    val deaf = WheelPacer(rtt = 0.1)
    deaf.moved(5, 0.0)
    deaf.rest(3.0)
    deaf.toward(0.0)
    deaf.moved(-1, 0.1)
    check(
        deaf.toward(0.25) == -1 && !deaf.expire(0.7) && deaf.expire(0.8) && deaf.goal == 3 && deaf.toward(0.8) == -1,
        "滚动的节奏：再要的也没动静，等太久了再要一次",
    )
    check(deaf.expire(1.35) && deaf.goal == 4 && deaf.arrived(1.35), "滚动的节奏：还不动，停在那头停下的地方")
    // 往前发的有一格被吞了（拖动开始的那一下）：松手要往回退时它一直没见到，传回来过以后那头静下来了就不等它，往回退
    val lost = WheelPacer(rtt = 0.1)
    lost.due(3.0, 10.0, 0.0)
    lost.moved(2, 0.1)
    lost.rest(1.0)
    check(lost.toward(0.15) == 0 && lost.toward(0.25) == -1 && lost.asked == 1, "滚动的节奏：往前发的有一格一直没见到，不等它，往回退")
    // 要停的那一行那头没到过（到顶了）：传回来的少了先再要一次，还不动等太久了就停在那头停下的地方
    val edge = WheelPacer(rtt = 0.1)
    edge.due(3.0, 10.0, 0.0)
    edge.moved(2, 0.1)
    edge.rest(3.0)
    check(
        edge.toward(0.25) == 1 && !edge.expire(0.7) && edge.expire(0.8) && edge.goal == 2 && edge.arrived(0.8),
        "滚动的节奏：要停的那一行那头没到过，停在那头停下的地方",
    )
    // 往回退：一个来回里能发几次就发几次（每次最多 3 格、隔开 50 毫秒），来回长、退得多也退得快
    val pipe = WheelPacer(rtt = 0.29)
    pipe.moved(30, 0.0)
    pipe.rest(0.0)
    val piped = ArrayList<Pair<Double, Int>>()
    t = 0.0
    while (t < 0.6) {
        val n = pipe.toward(t)
        if (n != 0) piped.add(t to n)
        t += 1.0 / 120
    }
    check(
        piped.size == 6 && piped.all { it.second == -3 } && piped.zipWithNext().all { (x, y) -> y.first - x.first >= WheelPacer.gap - 1e-9 },
        "滚动的节奏：来回 0.29 秒，一个来回里往回发 6 次：${piped.map { it.second }}",
    )
    // 松手以后发过去的那一下挪得多、分两帧画：后一帧也是照着发的翻的（刚发过），不当那头自己挪的，接着退回手指停下的那一行
    val tail = WheelPacer(rtt = 0.1)
    tail.moved(13, 0.0)
    tail.rest(10.0)
    tail.toward(1.0)
    tail.moved(-3, 1.1)
    tail.moved(-1, 1.12)
    check(tail.goal == 10 && !tail.arrived(1.15) && tail.toward(1.15) == 1, "滚动的节奏：刚发过的那一下又挪了一帧，不当那头自己挪的")
    // 那头翻不动（到顶了）：发了没见到的不越攒越多，等一会儿当它停在那儿
    for (leading in listOf(false, true)) {
        val top = WheelPacer(leading = leading)
        var most = 0
        t = 0.0
        while (t < 2) {
            top.due(t * 30, 30.0, t)
            most = max(most, top.asked - top.confirmed)
            top.expire(t)
            t += 1.0 / 120
        }
        val cap = ceil(top.lead(30.0) + 30 * top.rtt * 1.5).toInt() + 2 * top.burst
        check(most <= cap, "滚动的节奏：到顶了发出去没见到的有数（${if (leading) "多要" else "不多要"}）：${most} / ${cap}")
        check(top.expire(10.0) || !top.pending, "滚动的节奏：等太久当它停在那儿")
        check(top.asked == top.confirmed && top.confirmed == 0, "滚动的节奏：到顶了停在原地")
    }
    // 加速了（一格翻了两行）：照那头的
    val fast = WheelPacer()
    fast.due(2.0, 10.0, 0.0)
    fast.moved(5, 0.1)
    check(fast.asked == 5 && fast.confirmed == 5 && !fast.pending, "滚动的节奏：翻得比要的多照那头的")
    // 那头自己挪的（停在最下面时来了新的输出）：要了的还在后面
    val own = WheelPacer()
    own.due(3.0, 10.0, 0.0)
    own.moved(-1, 0.05)
    check(own.asked == 2 && own.confirmed == -1, "滚动的节奏：那头自己往上挪了一行")
    check(own.due(1.0, -10.0, 0.04) == 0, "滚动的节奏：50 毫秒以内不再发")
    check(own.due(1.0, -10.0, 0.05) == -1 && own.asked == 1, "滚动的节奏：手指往回走，往回要")

    // 拼出来的那一条：第一帧（第 1..<34 行，翻到 0）、往回翻 3 行、再翻 3 行，最下面挪出去的几行留着
    val tape = ScrollTape(40)
    val a = tape.land(Span(1, 34), 0)
    check(a.current.lines == Span(1, 34) && a.kept.isEmpty() && a.dropped.isEmpty(), "拼起来：第一帧")
    val b = tape.land(Span(1, 34), 3)
    check(
        b.current.lines == Span(-2, 31) && b.kept.map { it.lines } == listOf(Span(31, 34)) && b.kept[0].at == 0 && b.dropped == listOf(a.current.id),
        "拼起来：挪出去的 3 行留着",
    )
    val c = tape.land(Span(1, 34), 6)
    check(
        c.current.lines == Span(-5, 28) && c.kept.map { it.lines } == listOf(Span(28, 31)) && tape.covered == Span(-5, 34),
        "拼起来：连着的一段 ${tape.covered}",
    )
    // 原地改了（同一个位置又一帧）：换掉最近的那一截，以前的不动
    val d = tape.land(Span(1, 34), 6)
    check(d.kept.isEmpty() && d.dropped == listOf(c.current.id) && tape.covered == Span(-5, 34), "拼起来：原地又一帧")
    // 停在最下面时挪的是 0..<35，往回翻以后是 1..<34：盖在上面的那一行（Jump to bottom）不留
    val tape2 = ScrollTape(40)
    tape2.land(Span(0, 35), 0)
    val e = tape2.land(Span(1, 34), 3)
    check(e.kept.map { it.lines } == listOf(Span(31, 34)), "拼起来：只留两帧都在挪的那几行：${e.kept.map { it.lines }}")
    // 往回拖、又往新的拖：拼出来的那一条两头都有，离得远的不留
    val tape3 = ScrollTape(10)
    tape3.land(Span(1, 34), 0)
    for (at in 3..30 step 3) tape3.land(Span(1, 34), at)
    check(tape3.covered == Span(-29, 16), "拼起来：一头只留 keep 行左右（碰到边的那一截整个留着）：${tape3.covered}")
    tape3.land(Span(1, 34), 25)
    check(tape3.covered == Span(-29, 16) && tape3.pieces.lastOrNull()?.lines == Span(-24, 9), "拼起来：往回拖用得上以前的：${tape3.covered}")

    // 跟着手指：拼出来的那一条够的地方一点不差；到头了只再走一小段；新的几行到了、松手停在整行上用弹簧过去，不跳
    val f = ScrollFollow()
    f.bound(0.0, 3.0)
    f.follow(2.4)
    check(f.position == 2.4, "跟着手指：够的地方一点不差")
    f.follow(10.0)
    check(f.position > 3 && f.position < 3 + ScrollFollow.stretch, "跟着手指：到头了只再走一小段：${f.position}")
    val before = f.position
    f.bound(0.0, 12.0)
    check(abs(f.position - before) < 1e-9, "跟着手指：拼出来的长了，画面不跳")
    val path = ArrayList<Double>()
    repeat(60) {
        f.step(1.0 / 120)
        path.add(f.position)
    }
    check(
        abs(f.position - 10) < 0.01 && path.zipWithNext().all { (x, y) -> y >= x - 1e-9 } && path.all { it <= 10 + 1e-6 },
        "跟着手指：0.5 秒以内赶上，一路往前、不冲过头：${f.position}",
    )
    f.jump(11.0)
    check(abs(f.position - 10) < 0.01, "跟着手指：松手停在整行上，画面不跳")
    repeat(60) { f.step(1.0 / 120) }
    check(f.settled && abs(f.position - 11) < 0.002, "跟着手指：停稳在整行上：${f.position}")
    f.jump(14.0)
    repeat(120) { f.step(1.0 / 120) }
    check(!f.settled && f.position < 12 + ScrollFollow.stretch, "跟着手指：要停的那一行还没拼出来：停不稳，只拉过头一点")
    // 还有几行在路上：先跟着手指走过去（没到的几行空着），过了那儿才拉过头；到了画面不跳；不指望了弹回拉过头的地方
    val g = ScrollFollow()
    g.bound(0.0, 3.0)
    g.expect(8)
    g.follow(6.5)
    check(g.position == 6.5 && !g.settled, "跟着手指：在路上的那几行先走过去")
    g.follow(10.0)
    check(g.position > 8 && g.position < 8 + ScrollFollow.stretch, "跟着手指：过了在路上的那几行才拉过头：${g.position}")
    g.follow(6.5)
    g.bound(0.0, 8.0)
    g.expect(null)
    check(g.position == 6.5, "跟着手指：到了，画面不跳")
    val h = ScrollFollow()
    h.bound(0.0, 3.0)
    h.expect(-6)
    h.follow(-4.0)
    check(h.position == -4.0, "跟着手指：往新的那头也一样")
    h.expect(null)
    repeat(60) { h.step(1.0 / 120) }
    check(h.position == -4.0 && !h.settled, "跟着手指：不指望了，画面留在走到的地方，不自己往回退：${h.position}")
    h.follow(-7.0)
    check(abs(h.position + 4 + ScrollFollow.pull(3.0)) < 1e-9, "跟着手指：不指望了，再往外从走到的地方算拉过头：${h.position}")
    h.follow(-2.0)
    check(h.position == -2.0, "跟着手指：不指望了，手指往回带画面跟着回来")
    h.follow(1.0)
    h.follow(-4.0)
    check(abs(h.position + ScrollFollow.pull(4.0)) < 1e-9, "跟着手指：手指退回拼出来的那一条里以后，空着的那一截不留了：${h.position}")
    // 指望的少了（往回要了、过了时候的不算了）：画面走过去的那一截也留着；拼出来的赶上来了就不要了
    val k = ScrollFollow()
    k.bound(0.0, 3.0)
    k.expect(12)
    k.follow(10.0)
    k.expect(9)
    repeat(60) { k.step(1.0 / 120) }
    check(k.position == 10.0, "跟着手指：指望的少了，画面留在走到的地方：${k.position}")
    k.bound(0.0, 11.0)
    k.expect(null)
    k.follow(14.0)
    check(abs(k.position - 11 - ScrollFollow.pull(3.0)) < 1e-9, "跟着手指：拼出来的赶上来了，从那一条的头算拉过头：${k.position}")
    // 头一次盖上：那头翻过了手指多少（往手指走的方向），没翻过是 0
    val ah = WheelPacer(rtt = 0.1)
    ah.due(1.0, 10.0, 0.0)
    ah.moved(3, 0.1)
    check(ah.ahead(1.0) == 2.0 && ah.ahead(4.0) == 0.0, "头一次盖上：那头翻过了手指 2 行；没翻到手指的是 0")

    // 拖动时每秒走几帧（FramePacer）：屏幕最高；1 秒里漏了 3 帧（拖起来头 0.25 秒的不算）当场降到稳定的 60，这次 App 运行里记着；
    // 降了以后连着 3 次干净的拖动试回去，试了又漏的下回要 6 次；处理得慢的连着 24 次一帧没漏也试一次；60、100 的屏没得降；固定的两档
    // 照选的；每一次拖动的几个数各是各的（两格同时拖）
    val fastFrame = 1.0 / 120
    val lateGap = 0.02
    val steadyRate = FramePacer.Rate.Steady
    val fastRate = FramePacer.Rate.Fast

    fun cleanDrag(p: FramePacer, t: Double, busy: Double = 3.0): FramePacer.Rate {
        val d = p.begin(t)
        for (i in 1..4) {
            d.event(busy, 0.0)
            p.frame(d, t + 0.3 + i * 0.1, 1.0 / 60, 1.0 / 60)
        }
        p.end(d, 0, null)
        return p.rate
    }

    // 照屏幕最高拖（t 拖起来）、在 times 这几刻各卡了一下：每一帧 frame 交回来的
    fun lateDrag(p: FramePacer, t: Double, times: List<Double>): List<Boolean> {
        val d = p.begin(t)
        val r = times.map { p.frame(d, it, lateGap, fastFrame) }
        p.end(d, 0, null)
        return r
    }
    val fp = FramePacer()
    check(fp.rate == fastRate, "拖动的帧率：先照屏幕最高")
    check(
        !FramePacer.missed(0.012, fastFrame) && FramePacer.missed(0.013, fastFrame) && !FramePacer.missed(1.0, 0.0),
        "拖动的帧率：两帧之间隔了一帧半以上才算漏了一帧",
    )
    val fd = fp.begin(0.0)
    val early = listOf(0.1, 0.15, 0.2).map { fp.frame(fd, it, lateGap, fastFrame) }
    val sparse = listOf(0.5, 1.6, 2.7).map { fp.frame(fd, it, lateGap, fastFrame) }
    check(
        !early.contains(true) && !sparse.contains(true) && fp.rate == fastRate && fd.hitches == 3,
        "拖动的帧率：拖起来头 0.25 秒漏的不算（统计里也不算），漏得稀（1 秒里不到 3 帧）不降",
    )
    val dense = listOf(4.0, 4.3, 4.6).map { fp.frame(fd, it, lateGap, fastFrame) }
    check(dense == listOf(false, false, true) && fp.rate == steadyRate && fd.rate == steadyRate, "拖动的帧率：1 秒里漏了 3 帧当场降到稳定的 60")
    check(fp.end(fd, 0, null).rate == steadyRate && fp.rate == steadyRate, "拖动的帧率：降下来的那一次拖完了照旧是 60")
    val ups = (0 until 3).map { cleanDrag(fp, 10.0 + it * 10) }
    check(ups == listOf(steadyRate, steadyRate, fastRate), "拖动的帧率：降了以后连着 3 次一帧没漏、每帧处理得够快，试回屏幕最高")
    val slow = FramePacer()
    lateDrag(slow, 0.0, listOf(1.0, 1.2, 1.4))
    val slowUps = listOf(cleanDrag(slow, 10.0), cleanDrag(slow, 20.0, busy = 7.0), cleanDrag(slow, 30.0), cleanDrag(slow, 40.0))
    check(slowUps == List(4) { steadyRate } && cleanDrag(slow, 50.0) == fastRate, "拖动的帧率：处理一帧太慢（7 毫秒）的那一次不算，重新数")
    val idle = FramePacer()
    lateDrag(idle, 0.0, listOf(1.0, 1.2, 1.4))
    val idleUps = listOf(cleanDrag(idle, 10.0), cleanDrag(idle, 20.0))
    val untouched = idle.begin(30.0)
    idle.end(untouched, 0, null)
    val neutral = idle.rate
    check(
        idleUps == listOf(steadyRate, steadyRate) && neutral == steadyRate && cleanDrag(idle, 40.0) == fastRate,
        "拖动的帧率：没处理过几帧的那一次（那头没翻）不算数，也不重新数",
    )
    val again = lateDrag(fp, 100.0, listOf(100.5, 100.7, 100.9))
    val six = (0 until 6).map { cleanDrag(fp, 200.0 + it * 10) }
    check(again == listOf(false, false, true) && six == List(5) { steadyRate } + fastRate, "拖动的帧率：试回去又漏了，降回 60，下回要连着 6 次")
    val shy = fp.begin(300.0)
    for (i in 1..4) fp.frame(shy, 300.3 + i * 0.01, fastFrame, fastFrame)
    fp.end(shy, 0, null)
    lateDrag(fp, 310.0, listOf(310.5, 310.6, 310.7))
    val twelve = (0 until 12).map { cleanDrag(fp, 400.0 + it * 10) }
    check(twelve == List(11) { steadyRate } + fastRate, "拖动的帧率：试回去的那一次没处理过几帧（那头没翻）不算试成，又漏了照样翻倍（12 次）")
    val good = fp.begin(600.0)
    for (i in 1..4) {
        good.event(3.0, 0.0)
        fp.frame(good, 600.3 + i * 0.01, fastFrame, fastFrame)
    }
    fp.end(good, 0, null)
    lateDrag(fp, 610.0, listOf(610.5, 610.6, 610.7))
    val three = (0 until 3).map { cleanDrag(fp, 700.0 + it * 10) }
    check(three == listOf(steadyRate, steadyRate, fastRate), "拖动的帧率：试回去成了，以后再降下来照旧要 3 次")
    // 处理一帧一直慢（大窗口的 Mac 上整屏画一帧五毫秒以上）：不算干净的，可一帧没漏的连着 24 次也试一次，不会一直是 60（漏了的重新数）
    val big = FramePacer()
    lateDrag(big, 0.0, listOf(1.0, 1.2, 1.4))
    val heavy12 = (0 until 12).map { cleanDrag(big, 10.0 + it * 10, busy = 9.0) }
    val missed60 = big.begin(200.0)
    for (i in 1..4) {
        missed60.event(9.0, 0.0)
        big.frame(missed60, 200.3 + i * 0.1, if (i == 2) 0.04 else 1.0 / 60, 1.0 / 60)
    }
    big.end(missed60, 0, null)
    val heavy24 = (0 until 24).map { cleanDrag(big, 300.0 + it * 10, busy = 9.0) }
    check(
        heavy12 == List(12) { steadyRate } && missed60.hitches == 1 && heavy24 == List(23) { steadyRate } + fastRate,
        "拖动的帧率：处理一帧一直慢（大窗口的 Mac）的不算干净，可一帧没漏的连着 24 次也试一次（漏了的重新数）",
    )
    val sixty = FramePacer()
    val hundred = FramePacer()
    val s6 = sixty.begin(0.0)
    val h1 = hundred.begin(0.0)
    val s60 = listOf(1.0, 1.1, 1.2, 1.3).map { sixty.frame(s6, it, 0.04, 1.0 / 60) }
    val h100 = listOf(1.0, 1.1, 1.2, 1.3).map { hundred.frame(h1, it, 0.02, 0.01) }
    check(
        !s60.contains(true) && sixty.rate == fastRate && !h100.contains(true) && hundred.rate == fastRate && h1.hitches == 4,
        "拖动的帧率：屏幕本来就是 60、100 的没得降（100 的降下来是 50），卡了照样数",
    )
    val fixed = FramePacer()
    fixed.choice = FramePacer.Choice.Fast
    val pinned = fixed.begin(0.0)
    val f120 = listOf(1.0, 1.1, 1.2, 1.3).map { fixed.frame(pinned, it, lateGap, fastFrame) }
    val fixedFast = !f120.contains(true) && fixed.end(pinned, 0, null).rate == fastRate && fixed.rate == fastRate
    fixed.choice = FramePacer.Choice.Steady
    check(fixedFast && fixed.rate == steadyRate && fixed.learned == fastRate, "拖动的帧率：固定的两档照选的，不自己换")
    // 一次拖动的几个数：头一帧离按下 0.05 秒（按下时当场画、拼了一张），往后每秒 120 帧，中间卡了一下
    val sp = FramePacer()
    val sd = sp.begin(0.0)
    sd.drew(4.2)
    sd.drew(6.5)
    sd.event(4.2, 1.1)
    sd.event(6.5, 0.4)
    for (k in 1..121) sp.frame(sd, k / 120.0, if (k == 1) 0.05 else if (k == 61) lateGap else fastFrame, fastFrame)
    val ss = sp.end(sd, 2, 80.0)
    check(
        ss == DragStats(120, FramePacer.Choice.Auto, fastRate, 1, 2, 6.5, 1.1, 80.0) && sp.rate == fastRate,
        "拖动的帧率：一次拖动的几个数在这一次里数：头 0.25 秒卡的不算，画一帧、拼一帧各取最长，平均每秒几帧照头一帧到最后一帧：${ss.text}",
    )
    // 两格同时拖（iPad、平板的分栏）：几时换档共用，几个数各是各的
    val two = FramePacer()
    val paneA = two.begin(0.0)
    val aFirst = listOf(1.0, 1.2).map { two.frame(paneA, it, lateGap, fastFrame) }
    val paneB = two.begin(1.25)
    val aThird = two.frame(paneA, 1.4, lateGap, fastFrame)
    val bFollows = two.frame(paneB, 1.41, fastFrame, fastFrame)
    check(
        aFirst == listOf(false, false) && aThird && bFollows && paneB.rate == steadyRate && paneA.hitches == 3 && paneB.hitches == 0 &&
            paneB.ticks == 1,
        "拖动的帧率：两格同时拖各数各的，一格拖起来不清掉另一格数着的；一格降了另一格下一帧跟着降",
    )
    two.end(paneA, 0, null)
    two.end(paneB, 0, null)
    val twoUps = (0 until 2).map { cleanDrag(two, 10.0 + it * 10) }
    val paneC = two.begin(40.0)
    val paneD = two.begin(40.05)
    for (i in 1..4) {
        paneC.event(3.0, 0.0)
        paneD.event(3.0, 0.0)
        two.frame(paneC, 40.3 + i * 0.1, 1.0 / 60, 1.0 / 60)
        two.frame(paneD, 40.35 + i * 0.1, 1.0 / 60, 1.0 / 60)
    }
    two.end(paneC, 0, null)
    val probed = two.rate
    val stillSixty = two.end(paneD, 0, null).rate
    val failed = lateDrag(two, 50.0, listOf(50.5, 50.6, 50.7))
    val sixAgain = (0 until 6).map { cleanDrag(two, 60.0 + it * 10) }
    check(
        twoUps == listOf(steadyRate, steadyRate) && probed == fastRate && stillSixty == steadyRate && failed == listOf(false, false, true) &&
            sixAgain == List(5) { steadyRate } + fastRate,
        "拖动的帧率：试回去时另一格还在照 60 拖，它拖完不算试成（这一次又漏了照样翻倍）",
    )
    val auto120 = FramePacer.stride(fastRate, 120.0)
    val strides = listOf(120.0, 119.6, 144.0, 165.0, 180.0, 240.0, 100.0, 90.0, 60.0).map { FramePacer.stride(steadyRate, it) }
    check(
        auto120 == 1 && strides == listOf(2, 2, 2, 2, 3, 4, 1, 1, 1),
        "拖动的帧率：稳定的 60 不低于每秒 58 帧：120、144、165 的屏两帧走一帧，180 的三帧，240 的四帧，100、90、60 的不降",
    )
    // 上一次拖动的几个数（「显示拖动统计」）：几个 App 一样的说法
    val ds = DragStats(112, FramePacer.Choice.Auto, FramePacer.Rate.Fast, 3, 2, 9.43, 2.06, 81.6)
    check(
        ds.title == "上一次拖动：平均每秒 112 帧" &&
            ds.detail == "自动 · 卡了 3 次 · 没跟上手指 2 帧 · 画一帧最长 9.4 毫秒 · 拼一帧最长 2.1 毫秒 · 来回 82 毫秒" &&
            ds.text == ds.title + " · " + ds.detail &&
            ds.lines == listOf("自动 · 卡了 3 次 · 没跟上手指 2 帧", "画一帧最长 9.4 毫秒 · 拼一帧最长 2.1 毫秒", "来回 82 毫秒"),
        "拖动统计：说法：${ds.text}",
    )
    val down = ds.copy(rate = FramePacer.Rate.Steady, rttMs = null)
    val fixed60 = ds.copy(choice = FramePacer.Choice.Steady)
    val top = ds.copy(choice = FramePacer.Choice.Fast)
    check(
        down.detail.startsWith("自动，降到了 60 · ") && !down.detail.contains("来回") && fixed60.detail.startsWith("固定 60 · ") &&
            top.detail.startsWith("屏幕最高 · "),
        "拖动统计：降下来的、本地的回滚（没有来回）、固定的两档",
    )
    check(
        DragStats.fps(121, 1.0) == 120 && DragStats.fps(1, 0.5) == 0 && DragStats.fps(30, 0.5) == 58 && DragStats.NONE_YET == "还没有拖动过",
        "拖动统计：平均每秒几帧",
    )

    // 隔着网络拖：假的那一头 0.08 秒来回（忽长忽短；也试来回长的、中间卡一下的、时不时晚到一阵的），像 Codex（一格一行），或者像
    // Claude Code（一次多于 3 格、隔得近的加速，停了一会儿以后的头一格有时被吞，一次挪得多的分两帧画）；拼、跟、松手、到什么时候撤掉照
    // App 的做法（每一帧的先后，头一次认出会挪的那一块才盖上，holdSpeed、holdAfter、settleMax、settleCap 这几个数照 iPhone 的 App 抄的，
    // drag）。手指带着走的每一帧盖着的那一层都跟着手指走（这一帧走的和手指走的差不到一半），手指按着、惯性带着时不往回退，撤掉以后在路上的
    // 都到了，那头停在手指停下的那一行；到顶了空着的有数、停在顶上
    val plans = listOf(
        Triple("慢慢拖", listOf(Stroke(1.5, 12.0)), 0.0),
        Triple("拖了甩出去", listOf(Stroke(1.0, 30.0)), 30.0),
        Triple("忽快忽慢", listOf(Stroke(0.6, 10.0), Stroke(0.5, 35.0), Stroke(0.4, 5.0), Stroke(0.6, 25.0)), 0.0),
        Triple("拖过去又拖回来", listOf(Stroke(0.8, 20.0), Stroke(0.8, -20.0)), 0.0),
    )
    for (claude in listOf(false, true)) {
        val who = if (claude) "像 Claude Code" else "像 Codex"
        for ((name, plan, fling) in plans) {
            var bad = 0
            var moving = 0
            var off = 0
            var ended = true
            for (seed in 1L..6L) {
                val r = drag(claude, plan, fling = fling, seed = seed)
                bad += r.bad
                moving += r.moving
                off = max(off, abs(r.final - r.rest))
                ended = ended && r.ended
            }
            check(moving > 0 && bad * 100 <= moving, "隔着网络拖（${who}，${name}）：跟着手指走：没跟上的 ${bad} / ${moving} 帧")
            check(ended && off <= (if (claude) 1 else 0), "隔着网络拖（${who}，${name}）：松手以后那头停在手指停下的那一行（差 ${off}）、停稳了")
        }
        var blank = 0.0
        val stops = HashSet<Int>()
        for (seed in 1L..6L) {
            val r = drag(claude, listOf(Stroke(1.0, 30.0)), top = 10, seed = seed)
            blank = max(blank, r.blank)
            stops.add(r.rest)
            stops.add(r.final)
        }
        check(blank <= 6 && stops == setOf(10), "隔着网络拖（${who}）到顶：空着的最多 ${blank} 行，停在顶上：${stops.sorted()}")
        // 松手后 0.1 秒起网络卡了 0.25 秒（上下行都晚到）、来回 0.3 秒时快拖急停：晚到的不当被吞了再要一遍，往回退得多也退得完
        var off = 0
        for (seed in 1L..6L) {
            val s = drag(claude, listOf(Stroke(1.0, 30.0)), stall = 1.1 to 0.25, seed = seed)
            val far = drag(claude, listOf(Stroke(0.8, 50.0)), rtt = 0.3, seed = seed)
            off = maxOf(off, abs(s.final - s.rest), abs(far.final - far.rest))
        }
        check(off <= (if (claude) 1 else 0), "隔着网络拖（${who}）：网络卡了一下、来回长，撤掉以后那头也停在手指停下的那一行（差 ${off}）")
        // 手指按着、惯性带着时盖着的那一层不往回退（2026-12-05 真机上 Claude Code 里按着时画面自己往最新的那头退几行）：时不时晚到一阵的
        // （在路上的不指望了）、来回长的、拖了按住的、到顶了按住的、甩出去的；没认出过会挪的那一块的（头一次盖上时那头已经翻过了手指）。
        // 不晚到的那几种松手以后也照旧停准、没认出过的照旧跟得上
        val backs = listOf(
            BackPlan("晚到一阵", listOf(Stroke(1.0, 40.0)), 0.0, 400, 0.08, 0.1, true),
            BackPlan("晚到一阵、拖了按住", listOf(Stroke(0.5, 30.0), Stroke(0.8, 0.0)), 0.0, 400, 0.08, 0.1, true),
            BackPlan("晚到一阵、甩出去", listOf(Stroke(1.0, 30.0)), 30.0, 400, 0.08, 0.1, true),
            BackPlan("来回 0.3 秒", listOf(Stroke(0.8, 50.0)), 0.0, 400, 0.3, 0.0, true),
            BackPlan("到顶按住", listOf(Stroke(0.5, 30.0), Stroke(1.0, 0.0)), 0.0, 10, 0.08, 0.0, true),
            BackPlan("头一次盖上、慢慢拖", listOf(Stroke(1.2, 8.0)), 0.0, 400, 0.08, 0.0, false),
            BackPlan("头一次盖上、越拖越快", listOf(Stroke(0.2, 4.0), Stroke(0.3, 15.0), Stroke(0.6, 30.0)), 0.0, 400, 0.08, 0.0, false),
            BackPlan("头一次盖上、拖了按住", listOf(Stroke(0.3, 10.0), Stroke(0.8, 0.0)), 0.0, 400, 0.08, 0.0, false),
            BackPlan("头一次盖上、晚到一阵", listOf(Stroke(1.0, 20.0)), 0.0, 400, 0.08, 0.1, false),
        )
        for (b in backs) {
            val tag = "${who}，${b.name}"
            var back = 0.0
            var apart = 0
            var bad = 0
            var moving = 0
            for (seed in 1L..6L) {
                val r = drag(claude, b.plan, fling = b.fling, top = b.top, rtt = b.rtt, spikes = b.spikes, known = b.known, seed = seed)
                back = max(back, r.back)
                apart = max(apart, abs(r.final - r.rest))
                bad += r.bad
                moving += r.moving
            }
            check(back <= 0.25, "隔着网络拖（${tag}）：手指按着、惯性带着时画面不往回退（最多退 ${back} 行）")
            if (b.spikes == 0.0) {
                check(apart <= (if (claude) 1 else 0), "隔着网络拖（${tag}）：松手以后那头停在手指停下的那一行（差 ${apart}）")
            }
            if (b.spikes == 0.0 && !b.known) {
                check(bad * 100 <= moving, "隔着网络拖（${tag}）：盖上以后跟着手指走：没跟上的 ${bad} / ${moving} 帧")
            }
        }
        // 主线程跟不上、降到每秒 60 帧时（FramePacer）：照样跟着手指走，松手以后那头停在手指停下的那一行
        for ((name, plan, fling) in plans) {
            var bad = 0
            var moving = 0
            var off = 0
            var ended = true
            for (seed in 1L..6L) {
                val r = drag(claude, plan, fling = fling, hz = 60.0, seed = seed)
                bad += r.bad
                moving += r.moving
                off = max(off, abs(r.final - r.rest))
                ended = ended && r.ended
            }
            val tag = "${who}，${name}，每秒 60 帧"
            check(moving > 0 && bad * 100 <= moving, "隔着网络拖（${tag}）：跟着手指走：没跟上的 ${bad} / ${moving} 帧")
            check(ended && off <= (if (claude) 1 else 0), "隔着网络拖（${tag}）：松手以后那头停在手指停下的那一行（差 ${off}）、停稳了")
        }
    }
    // 拖屏幕上自己滚的一块（ScreenPanel，照真的几屏的大小）：Claude Code 的 /btw 一下方向键翻 3 行（上一次记下了的、头一次要学的），
    // Antigravity、Codex 的一下一行，评审的窗口一下几行写在键里（全屏界面里收滚轮）。照样跟着手指走、不往回退，松手停在停得住的、离手指
    // 最近的那一行；到了头停在头上
    val keys = ScreenPanel.Means.Keys
    val shifted = ScreenPanel.Means.Shifted
    val spans = ScreenPanel.Means.Strides
    val blocks = listOf(
        Block("/btw", ScreenPanel(shifted, Span(7, 38)), 3, 3),
        Block("/btw 头一次", ScreenPanel(shifted, Span(7, 38)), 3, 1),
        Block("/btw 手机上", ScreenPanel(shifted, Span(6, 21)), 3, 3),
        Block("agy 的 /btw", ScreenPanel(keys, Span(3, 34), above = 60), 1, 1),
        Block("Codex 的记录", ScreenPanel(keys, Span(1, 40)), 1, 1),
        Block("评审", ScreenPanel(spans, Span(5, 26), above = 60), 1, 1),
        Block("评审 手机上", ScreenPanel(spans, Span(4, 12), above = 60), 1, 1),
        Block("评审 全屏", ScreenPanel(ScreenPanel.Means.Mouse, Span(22, 30), above = 60), 1, 1),
    )
    for (b in blocks) {
        val wheel = b.panel.means == ScreenPanel.Means.Mouse
        var bad = 0
        var moving = 0
        var off = 0
        var back = 0.0
        var far = 0.0
        var ended = true
        for ((_, plan, fling) in plans) {
            for (seed in 1L..3L) {
                val r = drag(wheel, plan, fling = fling, panel = b.panel, key = b.key, step = b.step, seed = seed)
                bad += r.bad
                moving += r.moving
                off = max(off, abs(r.final - r.rest))
                back = max(back, r.back)
                ended = ended && r.ended
                // 松手停在离手指最近的、停得住的那一行（一格 3 行的差不到一格半）：和一格一行时停的比
                if (fling == 0.0 && !wheel) {
                    val one = drag(false, plan, panel = b.panel, key = 1, step = 1, seed = seed)
                    far = max(far, abs(r.rest - one.rest).toDouble())
                }
            }
        }
        check(
            moving > 0 && bad * 20 <= moving && back <= 0.25,
            "拖屏幕上的一块（${b.name}）：跟着手指走（没跟上的 ${bad} / ${moving} 帧）、不往回退（${back} 行）",
        )
        check(
            ended && off <= (if (wheel) 1 else 0) && far <= 2,
            "拖屏幕上的一块（${b.name}）：松手停在离手指最近的、停得住的那一行（差 ${off}，离手指 ${far} 行）",
        )
        val stops = HashSet<Int>()
        var slow = 0.0
        var miss = 0
        val uneven = listOf(Stroke(0.6, 10.0), Stroke(0.5, 35.0), Stroke(0.4, 5.0), Stroke(0.6, 25.0))
        for (seed in 1L..3L) {
            stops.add(drag(wheel, listOf(Stroke(1.0, 30.0)), top = 10, panel = b.panel, key = b.key, step = b.step, seed = seed).final)
            for ((rtt, spikes) in listOf(0.3 to 0.0, 0.08 to 0.1)) {
                val r = drag(wheel, uneven, rtt = rtt, spikes = spikes, panel = b.panel, key = b.key, step = b.step, seed = seed)
                slow = max(slow, r.back)
                miss = max(miss, abs(r.final - r.rest))
            }
        }
        check(stops == setOf(10), "拖屏幕上的一块（${b.name}）：到顶停在顶上：${stops.sorted()}")
        check(
            slow <= 0.25 && miss <= (if (wheel) 1 else 0),
            "拖屏幕上的一块（${b.name}）：来回长、时不时晚到一阵：不往回退（${slow} 行），停准（差 ${miss}）",
        )
    }
}

/**
 * 屏幕上自己滚的一块（ScreenPanel）：照真的几屏造（Claude Code 2.1.358、Codex 0.180.0、Antigravity CLI 1.6.6）。认错了方向键会发到输入框里，
 * 像又不是的都要认不出来
 */
internal fun panelChecks() {
    val keys = ScreenPanel.Means.Keys
    val shifted = ScreenPanel.Means.Shifted
    val strides = ScreenPanel.Means.Strides
    val mouse = ScreenPanel.Means.Mouse
    val rule = "─".repeat(44)
    val prompt = listOf("", rule, "❯", rule, "  ⏵⏵ auto mode on · ← for agents", "                        ◐ medium · /effort", "")

    fun find(
        tool: String,
        rows: List<String>,
        row: Int,
        col: Int = 5,
        cols: Int = 44,
        tracking: Boolean = false,
        bar: ScreenPanel.Bar? = null,
    ): ScreenPanel? = ScreenPanel.find(tool, rows, cols, tracking, bar, row, col)

    // Claude Code 的 /btw（44×24，问的话长、提示折成两行）：从第 first 条露起
    fun aside(first: Int): List<String> = listOf(
        "",
        "❯ /btw what is the list, and why is this",
        "  question so long that it certainly has to",
        "  wrap on a narrow phone screen?",
        "",
        "  /btw what is the list, and why is this qu…",
        "",
    ) + (0 until 13).map { "    - SIDE line ${first + it} of 80" } + listOf("", "  ↑/↓ to scroll · c to copy · f to fork ·", "  esc to close", "")
    val btw = ScreenPanel(shifted, Span(6, 21))
    check(
        listOf(5, 6, 12, 20, 22, 23).all { find("claude", aside(1), it) == btw } && find("claude", aside(1), 3) == null &&
            find("claude", aside(1), 0) == null,
        "自己滚的一块：Claude Code 的 /btw 收带 ⇧ 的方向键，按在它上面那几行对话上的不是",
    )
    val short = aside(1).subList(4, 20) + listOf("  ↑/↓ to scroll · c to copy · f to fork · esc to close", "")
    check(find("claude", short, 8) == ScreenPanel(shifted, Span(2, 16)), "自己滚的一块：提示只有一行的 /btw")
    check(
        find("claude", aside(1).dropLast(1) + prompt, 12) == null && find("claude", aside(1).map { it.replace("esc to ", "or ") }, 12) == null,
        "自己滚的一块：对话里写着那句提示、下面还有输入框的不是；没说 esc 的不是",
    )
    val line = "▔".repeat(44)
    val full = listOf("❯ hello", "", "⏺ ok, done.", "", line) + aside(1).drop(5)
    check(
        find("claude", full, 10, tracking = true) == ScreenPanel(mouse, Span(6, 21)) &&
            find("claude", full, 2, tracking = true) == ScreenPanel(mouse, Span(0, 4)) &&
            find("claude", full.map { if (it == line) "" else it }, 10, tracking = true) == null,
        "自己滚的一块：全屏界面里的 /btw 收滚轮，线上面的是对话；没有那条线的照整个屏幕",
    )
    check(
        find("codex", aside(1), 12) == null && find("", aside(1), 12) == null && find("claude", aside(1), 24) == null &&
            find("claude", emptyList(), 0) == null,
        "自己滚的一块：别的工具不照 Claude Code 的认；屏幕外面的不是",
    )

    // 评审的窗口（44×24）：上面还有 up 行，里面露着 6 行
    fun framed(inner: List<String>, close: String): List<String> =
        listOf("╭" + "─".repeat(40) + close + "─╮") + inner.map { "│ " + it.padEnd(40) + " │" } + listOf("╰" + "─".repeat(42) + "╯")

    fun review(up: Int, all: Int = 60, close: String = "✕", title: String = "↑↓ 翻看 · Esc 关上 · gpt"): List<String> {
        val down = all - up - 6
        val more = listOf(if (up > 0) "↑ $up more" else "", if (down > 0) "↓ $down more" else "").filter { it.isNotEmpty() }.joinToString(" · ")
        val inner = listOf(title, "") + (0 until 6).map { "- finding ${up + it}" } + listOf(more, "", "ask: ...")
        return listOf("⏺ ok, done.", "", "") + framed(inner, close) + listOf("") + prompt
    }

    fun window(up: Int?): ScreenPanel = ScreenPanel(strides, Span(4, 12), above = up)
    check(
        listOf(3, 4, 8, 12, 14, 15).all { find("claude", review(20), it) == window(20) } &&
            listOf(1, 2, 16, 18).all { find("claude", review(20), it) == null },
        "自己滚的一块：评审的窗口收写着几行的键，按在框外面的不是",
    )
    check(
        find("claude", review(0), 8) == window(0) && find("claude", review(54), 8) == window(54) &&
            find("claude", review(20, all = 1300), 8) == window(20) &&
            find("claude", review(1234, all = 2000).map { it.replace("↑ 1234", "↑ 1,234") }, 8) == window(1234),
        "自己滚的一块：窗口里写着上面还有几行（到头的只写一半）",
    )
    val still = review(20).map { if (ScreenPanel.isMore(it)) "│" + " ".repeat(42) + "│" else it }
    check(
        find("claude", still, 8) == null && find("claude", review(20, close = "─"), 8) == null &&
            find("claude", review(20, title = "Esc 关上 · gpt"), 8) == null &&
            find("claude", still, 8, tracking = true) == ScreenPanel(mouse, Span(4, 15)),
        "自己滚的一块：没写还有几行的（装得下）、不是窗口的框（没有 ✕）、标题不是「↑↓ 翻看」开头的（别的 mod 的窗口、旧版 cca 的）在普通屏幕上不是",
    )
    check(
        find("claude", review(20), 8, tracking = true) == ScreenPanel(mouse, Span(4, 12), above = 20) &&
            find("claude", review(20), 1, tracking = true) == ScreenPanel(mouse, Span(0, 3)) && find("claude", review(20), 18, tracking = true) == null,
        "自己滚的一块：全屏界面里窗口上面的是对话，下面的照整个屏幕",
    )
    check(
        ScreenPanel.isMore("│ ↑ 45 more · ↓ 19 more │") && ScreenPanel.isMore("↓ 1,204 more") && !ScreenPanel.isMore("│ and 45 more │") &&
            !ScreenPanel.isMore("│ ↑ more │") && !ScreenPanel.isMore("↑ 1 more · ↓ 2 more · 3") && !ScreenPanel.isMore(""),
        "自己滚的一块：哪一行写着还有几行",
    )

    // 停靠在右边的（100 列，竖线在第 60 列、一直到第 34 行）：左边是对话（里面有张顶到第 0 行的表格），底下是输入框
    val docked = (0 until 40).map { r ->
        val left = if (r < 12) "│ a $r" + " ".repeat(20 - "$r".length) + "│ b │" else "talk $r"
        val right = when (r) {
            0 -> " ".repeat(38) + "✕"
            31 -> "↑ 54 more"
            33 -> "ask: ..."
            else -> "- finding $r"
        }
        when {
            r < 35 -> left.padEnd(60) + "│" + right
            r == 35 || r == 37 -> "─".repeat(100)
            r == 36 -> "❯"
            else -> ""
        }
    }
    val bar = ScreenPanel.Bar.find(40, 100) { r, c -> docked[r].getOrNull(c) }
    check(
        bar == ScreenPanel.Bar(60, 35) && ScreenPanel.Bar.find(40, 100) { r, c -> if (r < 7 && c == 60) '│' else null } == null &&
            ScreenPanel.wantsBar("claude", true, docked[0]) && !ScreenPanel.wantsBar("claude", false, docked[0]) &&
            !ScreenPanel.wantsBar("codex", true, docked[0]) && !ScreenPanel.wantsBar("claude", true, docked[1]),
        "自己滚的一块：停靠着的窗口的竖线是最右边那一条，不到 8 行的不算；没有 ✕ 的不找",
    )
    check(
        find("claude", docked, 10, 80, 100, true, bar) == ScreenPanel(mouse, Span(0, 35), Span(61, 100), 54) &&
            find("claude", docked, 10, 20, 100, true, bar) == ScreenPanel(mouse, Span(0, 35), Span(0, 60)) &&
            find("claude", docked, 36, 20, 100, true, bar) == null && find("claude", docked, 10, 80, 100, true) == null,
        "自己滚的一块：停靠着的窗口、它左边的对话各看各的几列",
    )

    // Antigravity 的 /btw（展开了的，44×24）
    fun agy(first: Int, hint: String? = null): List<String> =
        listOf("  /work", "", " ┃ /btw what is the list", " ┃") + (0 until 14).map { " ┃   • SIDE line ${first + it} of 80" } +
            (hint?.let { listOf(it) } ?: listOf(" ┃ ↑/↓ to scroll ($first-${first + 13} of 80) — Tab to", " ┃ collapse · Enter/Esc to dismiss")) +
            listOf(rule, ">", rule, "? for shortcuts")
    check(
        listOf(2, 3, 10, 18, 19).all { find("agy", agy(52), it) == ScreenPanel(keys, Span(2, 18), above = 51) } &&
            listOf(0, 1, 20, 21).all { find("agy", agy(52), it) == null },
        "自己滚的一块：Antigravity 展开了的 /btw 收方向键",
    )
    check(
        find("agy", agy(1, " ┃ ... (truncated) — Tab to expand · Enter/Esc to dismiss"), 10) == null &&
            find("agy", agy(52).map { if (it == rule) "" else it }, 10) == null && find("agy", agy(52), 10, tracking = true) == null &&
            find("claude", agy(52), 10) == null,
        "自己滚的一块：没展开的、下面不是输入框的、开着鼠标上报的不是",
    )

    // Codex 翻着看的几屏
    val pager = listOf("/ T R A N S C R I P T / / / / / / / / / / / /", "› hello") + (0 until 19).map { "  • line $it" } +
        listOf("⌃space select", " ↑/↓ to scroll · pgup/pgdn to page", " q close")
    check(
        find("codex", pager, 0) == ScreenPanel(keys, Span(1, 24)) &&
            find("codex", listOf("/ D I F F / / / / /") + pager.drop(1), 23) == ScreenPanel(keys, Span(1, 24)) &&
            find("codex", pager, 5, tracking = true) == null && find("claude", pager, 5) == null && find("codex", pager.drop(1), 5) == null &&
            find("codex", listOf("/ d i f f / / / / /") + pager.drop(1), 5) == null &&
            find("codex", listOf("/ A / B /") + pager.drop(1), 5) == null,
        "自己滚的一块：Codex 的记录、/diff 收方向键，对话不是",
    )

    check(
        ScreenPanel.plain("a\u0000b\u0000 \u0000") == "a b" && ScreenPanel.plain("\u0000\u0000") == "" && ScreenPanel.plain("  对话 ") == "  对话",
        "自己滚的一块：没写过的格子当空格，行尾的空白去掉",
    )
    val side = ScreenPanel(mouse, Span(0, 35), Span(61, 100), 54)
    check(
        side.inside(40, 5) == 34 to 61 && side.inside(3, 120) == 3 to 99 && btw.inside(2, 200) == 6 to 200 && btw.inside(9, 3) == 9 to 3,
        "自己滚的一块：手指拖出去了的滚轮也报在它里面",
    )
    fun bytes(n: Int, means: ScreenPanel.Means, app: Boolean = false): String = String(ScreenPanel.bytes(n, means, app), Charsets.UTF_8)
    check(
        bytes(2, keys) == "\u001b[A\u001b[A" && bytes(-1, keys, app = true) == "\u001bOB" && bytes(1, shifted, app = true) == "\u001b[1;2A" &&
            bytes(-2, shifted) == "\u001b[1;2B\u001b[1;2B" && bytes(0, keys) == "" && bytes(3, mouse) == "",
        "自己滚的一块：方向键怎么写",
    )
    check(
        (1..7).all { bytes(it, strides) == "\u001b[1;${it + 1}A" && bytes(-it, strides) == "\u001b[1;${it + 1}B" } &&
            (8..14).all { bytes(it, strides) == "\u001b[18;${it - 6}~" && bytes(-it, strides) == "\u001b[19;${it - 6}~" } &&
            bytes(20, strides, app = true) == "\u001b[18;8~" && bytes(0, strides) == "",
        "自己滚的一块：一下几行写在修饰里，1～7 行方向键、8～14 行 F7、F8",
    )
    check(
        window(3).same(window(40)) && !window(3).same(btw) && !window(3).same(null) &&
            btw.cap == 10 && window(3).cap == 6 && window(null).cap == 3 && btw.burst(6) == 6 && window(3).burst(14) == 6 &&
            ScreenPanel(mouse, Span(4, 12), above = 3).burst(8) == 4,
        "自己滚的一块：还是不是那一块、一次最多几格",
    )

    // 只看那一块的几行（ScreenWatch）：说的都是屏幕上的行
    val up3 = ScreenWatch.Seen.Moved(ScreenShift(3, 7, 20))
    val w = ScreenWatch(aside(40), panel = btw)
    check(
        w.rows.size == 15 && w.region == null && w.see(aside(37), btw, 1.0) == up3 && w.region == Span(7, 20) &&
            ScreenWatch(aside(40), Span(7, 20), btw).region == Span(7, 20) && ScreenWatch(aside(40), Span(2, 20), btw).region == null,
        "只看一块：/btw 往回翻 3 行，挪的是屏幕上的第 7..<20 行",
    )
    check(
        w.see(aside(37), null, 2.0) == ScreenWatch.Seen.Unsure && w.missing && !w.gone(2.1) && w.see(aside(34), btw, 2.15) == up3 &&
            !w.missing && !w.gone(9.0),
        "只看一块：有一帧不在（画了一半）先不发，回来了接着认",
    )
    w.see(aside(34), null, 3.0)
    w.see(aside(34), null, 3.1)
    check(w.missing && !w.gone(3.19) && w.gone(3.21), "只看一块：不见了 0.2 秒：没了")
    val moved = ScreenWatch(aside(40), panel = btw)
    moved.see(aside(40), ScreenPanel(shifted, Span(4, 21)), 1.0)
    check(moved.missing && moved.gone(1.0), "只看一块：换了地方（长高了）马上算没了")

    // 窗口里只露 6 行：它自己写着上面还有几行，一下挪得再多也认得出；只写了数、别的还没画完的不算
    fun seen(from: Int, next: List<String>, up: Int?): Pair<ScreenWatch.Seen, Boolean> {
        val one = ScreenWatch(review(from), panel = window(if (up == null) null else from))
        val s = one.see(next, window(up), 1.0)
        return Pair(s, one.stirred)
    }

    fun shift(k: Int): ScreenWatch.Seen = ScreenWatch.Seen.Moved(ScreenShift(k, 6, 12))
    check(
        seen(40, review(39), 39).first == shift(1) && seen(40, review(35), 35).first == shift(5) && seen(20, review(29), 29).first == shift(-9),
        "只看一块：照窗口自己写的数认：1 行、5 行（只剩一行对得上）、9 行（一行都不剩）",
    )
    val half = seen(40, review(40), 35)
    val blind = seen(40, review(35), null)
    check(
        half == ScreenWatch.Seen.Unsure to false && blind == ScreenWatch.Seen.Unsure to true,
        "只看一块：数变了、画面还没动的等下一帧；没写数的一下挪 5 行认不出来，只知道动了",
    )

    // 一格翻几行照传回来的学（WheelPacer）：先发一格看看，见到了再接着发；次数、没见到的几行都不超过这一块装得下的
    fun pacer(means: ScreenPanel.Means, panel: ScreenPanel?): WheelPacer = WheelPacer(means, panel, screen = 24, rtt = 0.1, leading = true)
    val k = pacer(shifted, btw)
    val whole = pacer(keys, null)
    val tall = pacer(strides, ScreenPanel(strides, Span(4, 25), above = 3))
    val full24 = pacer(mouse, ScreenPanel(mouse, Span(4, 12), above = 3))
    check(
        k.burst == 6 && k.rush == 7 && k.cap == 10 && k.learns && k.step == 1 && whole.rush == 12 && !whole.learns &&
            pacer(strides, window(3)).burst == 6 && tall.burst == 14 && tall.rush == 14 && !tall.learns &&
            full24.burst == 3 && full24.rush == 4 && !full24.learns,
        "一格几行：只有收方向键的一块要学；一次最多几格照那一块多高",
    )
    val one = k.due(10.0, 40.0, 1.0)
    val none = k.due(12.0, 40.0, 1.06)
    k.moved(3, 1.1)
    val some = k.due(13.0, 40.0, 1.12)
    check(
        one == 1 && none == 0 && k.step == 3 && k.confirmed == 3 && some == 2 && k.asked == 9,
        "一格几行：头一格一共翻了 3 行，接着一次发 2 格（不到 7 行）：$one $none $some",
    )
    k.moved(6, 1.2)
    check(k.rest(16.4) == 15 && k.rest(16.6) == 18 && k.toward(1.3) == 2, "一格几行：松手停在停得住的、离手指最近的那一行")
    k.moved(1, 1.4) // 到头了，两格只翻了一行
    k.expire(2.2)
    check(k.goal == 10 && k.confirmed == 10 && !k.pending && k.toward(2.3) == 0 && k.arrived(2.9), "一格几行：到了头停在那头停下的地方")

    // 画面动了、可认不出挪了几行：手指走几行就发几格，不当没翻一遍一遍再要
    val b = pacer(shifted, btw)
    var sent = 0
    for (i in 0 until 240) {
        val t = 1 + i / 60.0
        val f = min(20.0, i / 3.0)
        val n = b.due(f, if (f < 20) 20.0 else 0.0, t, hold = f >= 20 && t > 2.2)
        sent += n
        if (n != 0 || i % 7 == 3) b.stirred()
        b.expire(t)
    }
    check(b.blind && sent > 5 && sent <= 24, "认不出挪了几行：手指走 20 行一共发 $sent 格，按着不动不再发")

    // 一下几行写在键里的（评审的窗口）：一次只一下在路上，传回来（或者该传回来的时候过了）才有下一下；只翻了一截的是碰到了头，剩下的不等
    val s = pacer(strides, ScreenPanel(strides, Span(4, 25), above = 60))
    val first = s.due(6.0, 30.0, 1.0)
    val held = s.due(12.0, 30.0, 1.2)
    s.moved(first, 1.21)
    val next = s.due(14.0, 30.0, 1.22)
    val lost = s.due(20.0, 30.0, 1.6)
    check(
        first in 7..14 && held == 0 && next > 0 && lost > 0 && s.confirmed == first && s.asked == first + next + lost,
        "一次只一下在路上：$first $held $next $lost",
    )
    val e = pacer(strides, ScreenPanel(strides, Span(4, 25), above = 2))
    val asked = e.due(6.0, 30.0, 1.0)
    e.moved(2, 1.1)
    check(
        asked > 2 && !e.pending && e.expected(1.1) == null && e.rest(9.0) == 2 && e.due(1.0, -30.0, 1.12) < 0,
        "只翻了一截：到头了，马上往回翻得动",
    )
}

/** 拖屏幕上自己滚的一块（Swift 的元组）：叫什么、哪一块、一下方向键翻几行、上一次记下的是几行 */
private class Block(val name: String, val panel: ScreenPanel, val key: Int, val step: Int)

/** 隔着网络拖用的伪随机数（Swift 的 Lcg：64 位的线性同余，乘、加照 2 的 64 次方绕回，取高 53 位） */
private class Lcg(var s: Long) {
    fun unit(): Double {
        s = s * 6364136223846793005L + 1442695040888963407L
        return (s ushr 11).toDouble() / (1L shl 53).toDouble()
    }
}

/** 一段手指：拖多久（秒）、每秒走几行（Swift 的元组） */
private data class Stroke(val dur: Double, val v: Double)

/**
 * 查不往回退的一种拖法（Swift 的元组）：叫什么、手指怎么走、松手时每秒还走几行、那头几行到顶、来回几秒、多少的一次晚到一阵、
 * 认出过会挪的那一块没有
 */
private data class BackPlan(
    val name: String,
    val plan: List<Stroke>,
    val fling: Double,
    val top: Int,
    val rtt: Double,
    val spikes: Double,
    val known: Boolean,
)

/**
 * drag 的结果（Swift 的元组）：手指带着走的几帧里没跟上的、一共几帧，拉过头最多几行（还没拼上、空着的也算），松手停在哪一行，
 * 撤掉以后那头最后停在哪一行，撤掉时停稳了没有，手指按着、惯性带着时画面往回退得最多的几行，传回来的一帧里挪得最多的几行
 */
private data class Dragged(
    val bad: Int,
    val moving: Int,
    val blank: Double,
    val rest: Int,
    val final: Int,
    val ended: Boolean,
    val back: Double,
    val jump: Int,
)

/**
 * 隔着网络拖一次（KitTests 的 drag，一句对一句）：手指照 plan 走（松手时每秒还走 fling 行就照惯性滑），那头 top 行到顶，来回 rtt 秒，
 * stall（从什么时候起卡多久）里该到的卡完了才到，spikes 是多少的一次晚到一阵；known：认出过会挪的那一块（一按下就盖上）。
 * panel：拖的是屏幕上的一块（ScreenPanel）；收方向键的一格翻 key 行（step：上一次记下的），分几帧翻完（实测 Claude Code 2.1.358 的 /btw：
 * 一次收到 6 下，18 行分 13、4、1 三帧；3 下的 9 行分 6、3），到了头只翻得了一截；一下几行写在修饰里的（Strides）照写的翻，几下前后脚到、
 * 一起读到的一下都不翻
 */
private fun drag(
    claude: Boolean,
    plan: List<Stroke>,
    fling: Double = 0.0,
    top: Int = 400,
    rtt: Double = 0.08,
    stall: Pair<Double, Double>? = null,
    spikes: Double = 0.0,
    known: Boolean = true,
    hz: Double = 120.0,
    panel: ScreenPanel? = null,
    key: Int = 1,
    step: Int = 1,
    seed: Long,
): Dragged {
    val rng = Lcg(seed * 7919 + 17)
    val region = if (panel != null) Span(1, panel.rows.count - 1) else Span(1, 34)
    val arrows = panel?.means == ScreenPanel.Means.Keys || panel?.means == ScreenPanel.Means.Shifted
    val strides = panel?.means == ScreenPanel.Means.Strides
    // 每一帧多长：App 照屏幕最高（120）走，主线程跟不上时降到 60（FramePacer）
    val dt = 1.0 / hz
    val pacer = WheelPacer(panel?.means ?: ScreenPanel.Means.Mouse, panel, screen = 40, rtt = 0.1, leading = true, step = step)
    val follow = ScrollFollow()
    val tape = ScrollTape(ScrollTape.keep(40))
    val writes = ArrayList<Pair<Double, Int>>()
    val frames = ArrayList<Pair<Double, Int>>()
    var remote = 0
    var seen = 0
    var lastUp = 0.0
    var lastDown = 0.0
    var lastWrite = -10.0

    // 收方向键的：收到了还没翻的几行、下一帧什么时候翻；传回来的一帧（几帧攒在一起的）里挪得最多的几行
    var pending = 0
    var turn = 0.0
    var jump = 0

    // spikes：这么多的一次晚到 0.15–0.35 秒（Wi-Fi 时不时卡一下、那头画一帧慢）
    fun oneWay(): Double {
        val d = rtt / 2 * (1 + 0.3 * (rng.unit() * 2 - 1))
        return if (spikes > 0 && rng.unit() < spikes) d + 0.15 + 0.2 * rng.unit() else d
    }

    // 卡住的那一段里该到的（上下行都是）卡完了才到
    fun late(t: Double): Double = stall?.let { (at, dur) -> if (t >= at && t < at + dur) at + dur else t } ?: t

    // 到了的几下那头翻（像 Claude Code 的照它的样子多翻、少翻），画好的一帧（挪得多的分两帧）传回来
    fun deliver(until: Double) {
        while (arrows) {
            val w = writes.firstOrNull()
            if (w != null && w.first <= until && (pending == 0 || w.first <= turn)) {
                writes.removeAt(0)
                if (pending == 0) turn = max(turn, w.first + 0.003)
                pending += w.second * key
            } else if (pending != 0 && turn <= until) {
                val n = min(abs(pending), max(4, abs(pending) * 3 / 4)) * pending.sign
                val before = remote
                pending -= n
                remote = max(0, min(top, remote + n))
                lastDown = max(lastDown, late(turn + oneWay()))
                turn += 0.016
                if (remote != before) frames.add(lastDown to remote)
            } else {
                return
            }
        }
        while (strides && writes.isNotEmpty() && writes[0].first <= until) {
            val w = writes[0]
            val same = writes.takeWhile { it.first - w.first < 0.002 }.size
            repeat(same) { writes.removeAt(0) }
            val to = max(0, min(top, remote + w.second))
            if (same != 1 || to == remote) continue
            jump = max(jump, abs(to - remote))
            remote = to
            lastDown = max(lastDown, late(w.first + 0.016 + oneWay()))
            frames.add(lastDown to remote)
        }
        while (writes.isNotEmpty() && writes[0].first <= until) {
            val w = writes.removeAt(0)
            var lines = abs(w.second)
            if (claude) {
                val gap = w.first - lastWrite
                if (lines > 3) lines += roundAway((lines - 3) * 0.6).toInt()
                if (gap < 0.04) lines = roundAway(lines * 1.5).toInt()
                if (gap >= 0.3 && rng.unit() < 0.5) lines -= 1
            }
            lastWrite = w.first
            val before = remote
            remote = max(0, min(top, remote + if (w.second > 0) lines else -lines))
            if (remote == before) continue
            val parts = if (claude && abs(remote - before) > 5) 2 else 1
            for (part in 1..parts) {
                lastDown = max(lastDown, late(w.first + 0.003 * part + oneWay()))
                frames.add(lastDown to if (part == parts) remote else before + (remote - before) / 2)
            }
        }
    }

    fun bounds(): Pair<Double, Double>? {
        val c = tape.covered ?: return null
        return (region.upperBound - c.upperBound).toDouble() to (region.lowerBound - c.lowerBound).toDouble()
    }
    val total = plan.sumOf { it.dur }
    fun speed(t: Double): Double {
        var start = 0.0
        var prev = 0.0
        for (s in plan) {
            if (t < start + s.dur) return if (t - start < 0.04) prev + (s.v - prev) * (t - start) / 0.04 else s.v
            start += s.dur
            prev = s.v
        }
        return 0.0
    }
    // 认出过会挪的那一块的一按下就盖上；没认出过的等头一次认出来再盖（App 的 known）
    var covered = known
    if (known) {
        tape.land(region, 0)
        bounds()?.let { (lo, hi) -> follow.bound(lo, hi) }
    }
    var finger = 0.0
    var v = 0.0
    var seenFinger = 0.0
    var movedAt = 0.0
    var now = 0.0
    var stoppedAt = 0.0
    var touching = true
    var gliding = false
    var released = false
    var prevFinger = 0.0
    var prevPos = 0.0
    var bad = 0
    var moving = 0
    var blank = 0.0
    var rest = 0
    var ended = false

    // 往回退：手指（惯性）往一个方向走以来盖着的那一层最远到过哪（peak），之后往反方向回来了多少
    var heading = 0.0
    var peak = 0.0
    var back = 0.0
    fun settle() {
        released = true
        gliding = false
        v = 0.0
        stoppedAt = now
        finger = pacer.rest(finger).toDouble()
        rest = finger.toInt()
        follow.jump(finger)
    }
    while (now < total + 6) {
        now += dt
        deliver(now)
        // 画好的一帧下一次才认（SwiftTerm 照每秒 60 帧合并着画）
        var latest: Int? = null
        while (frames.isNotEmpty() && frames[0].first <= now - 1.0 / 60) {
            latest = frames.removeAt(0).second
        }
        val at = latest
        if (at != null && at != seen) {
            val before = pacer.confirmed
            pacer.moved(at - seen, now)
            pacer.fit(region)
            jump = max(jump, abs(at - seen))
            seen = at
            if (covered) {
                tape.land(region, pacer.confirmed)
            } else {
                covered = true
                tape.land(region, before)
                tape.land(region, pacer.confirmed)
                bounds()?.let { (lo, hi) -> follow.bound(lo, hi) }
                if (!released) {
                    val ahead = pacer.ahead(finger)
                    finger += ahead
                    seenFinger += ahead
                    follow.follow(finger)
                }
                follow.hold(pacer.confirmed.toDouble())
                peak = follow.position
                heading = pacer.heading.toDouble()
            }
        }
        if (touching) {
            if (now >= total) {
                touching = false
                if (fling != 0.0) {
                    gliding = true
                    v = fling
                } else {
                    settle()
                }
            } else {
                finger += speed(now) * dt
                v += ((finger - seenFinger) / dt - v) * (1 - exp(-dt / 0.05))
                if (abs(v) >= 0.5) movedAt = now
            }
        } else if (gliding) {
            finger += v * dt
            v *= 0.998.pow(dt * 1000)
            if (abs(v) * 14 < 30) settle()
        }
        seenFinger = finger
        if (!released) follow.follow(finger)
        val n = if (released) pacer.toward(now) else pacer.due(finger, v, now, hold = touching && now - movedAt > 0.12)
        if (n != 0) {
            lastUp = max(lastUp, late(now + oneWay()))
            writes.add(lastUp to n)
        }
        pacer.expire(now)
        val goal = pacer.goal
        if (released && goal != null && goal.toDouble() != finger) {
            finger = goal.toDouble()
            follow.jump(finger)
        }
        follow.expect(pacer.expected(now))
        bounds()?.let { (lo, hi) -> follow.bound(lo, hi) }
        follow.step(dt)
        if (!released && covered) {
            bounds()?.let { (lo, hi) -> blank = maxOf(blank, follow.position - hi, lo - follow.position) }
            if (abs(finger - prevFinger) >= 0.02) {
                moving += 1
                val ratio = (follow.position - prevPos) / (finger - prevFinger)
                if (!(ratio >= 0.5 && ratio <= 1.5)) bad += 1
            }
            val turn = if (finger > prevFinger + 1e-9) 1.0 else if (finger < prevFinger - 1e-9) -1.0 else heading
            if (turn != heading) {
                heading = turn
                peak = prevPos
            }
            peak = if (heading > 0) max(peak, follow.position) else min(peak, follow.position)
            back = max(back, (peak - follow.position) * heading)
        }
        prevFinger = finger
        prevPos = follow.position
        // 停稳了，或者那头这么久没照着发的翻、一共盖了这么久：撤掉（App 的 settleMax、settleCap）
        if (released) {
            ended = pacer.arrived(now) && follow.settled
            if (ended || now - max(stoppedAt, pacer.answeredAt) > max(1.5, 6 * pacer.rtt) || now - stoppedAt > 4) break
        }
    }
    // 撤掉以后还在路上的照样到：那头最后停在哪
    deliver(Double.POSITIVE_INFINITY)
    if (arrows) rest = pacer.goal ?: rest // 到了头、一格翻几行的停不住的那一行：照最后定下来的
    return Dragged(bad, moving, blank, rest, remote, ended, back, jump)
}

/**
 * 定时任务（Schedule.kt）：MANAGE 的 schedule_…（和辅助程序 schedule/phone.rs 的 Ask::parse 认的一样）、MANAGED 的回话。和 Swift 的 KitTests 一项对一项
 */
internal fun scheduleChecks(macc: String, macc2: String) {
    val task = "0a1b2c3d"
    val run = "0123456789abcdef"
    val tpl = "00000001"
    fun ask(a: ScheduleAsk): String? = ManageOp.Schedule(a).payload?.let { String(it, Charsets.UTF_8) }
    check(
        ask(ScheduleAsk.Listed(null)) == """{"v":1,"op":"schedule_list"}""" && ask(ScheduleAsk.Listed(run)) == """{"v":1,"op":"schedule_list","h":"$run"}""" &&
            ask(ScheduleAsk.Log(run)) == """{"v":1,"op":"schedule_log","id":"$run"}""" &&
            ask(ScheduleAsk.Pick(tpl)) == """{"v":1,"op":"schedule_pick","t":"$tpl"}""",
        "MANAGE：看有哪些定时任务、一次运行的全部、会用哪个账号",
    )
    check(
        ask(ScheduleAsk.Turn(task, true)) == """{"v":1,"op":"schedule_on","id":"$task"}""" &&
            ask(ScheduleAsk.Turn(task, false)) == """{"v":1,"op":"schedule_off","id":"$task"}""" &&
            ask(ScheduleAsk.Remove(task)) == """{"v":1,"op":"schedule_rm","id":"$task"}""" &&
            ask(ScheduleAsk.Run(task)) == """{"v":1,"op":"schedule_run","id":"$task"}""",
        "MANAGE：打开、关掉、删掉、现在就跑",
    )
    check(
        ask(ScheduleAsk.Merge(run)) == """{"v":1,"op":"schedule_merge","id":"$run"}""" &&
            ask(ScheduleAsk.Drop(run, false)) == """{"v":1,"op":"schedule_drop","id":"$run"}""" &&
            ask(ScheduleAsk.Drop(run, true)) == """{"v":1,"op":"schedule_drop","id":"$run","g":"schedule_drop"}""",
        "MANAGE：合并、不要那些改动（同意了带 g）",
    )
    check(
        ask(ScheduleAsk.Add(ScheduleChange(template = tpl, preset = "prompt-audit"))) == """{"v":1,"op":"schedule_add","t":"$tpl","p":"prompt-audit"}""",
        "MANAGE：照现成的任务加一个",
    )
    val whole = ScheduleChange(
        template = tpl, name = " 整理 ", prompt = " /simplify\n说\"清楚\"\t\\ ", dir = "~/w",
        whenRuns = ScheduleWhen(listOf(1, 3), listOf("03:10", "12:00"), 2), account = "", branch = false,
    )
    check(
        ask(ScheduleAsk.Add(whole)) ==
            """{"v":1,"op":"schedule_add","t":"$tpl","n":"整理","l":"/simplify\n说\"清楚\"\t\\","d":"~/w","days":[1,3],"at":["03:10","12:00"],"w":2,"a":"auto","br":false}""",
        "MANAGE：自己写的加一个（首尾的空白去掉，换行、tab 写成两个字符的）",
    )
    check(
        ask(ScheduleAsk.Edit(task, ScheduleChange(account = macc, branch = true))) == """{"v":1,"op":"schedule_edit","id":"$task","a":"$macc","br":true}""",
        "MANAGE：改一个，只写改了的",
    )
    fun edit(c: ScheduleChange): ScheduleAsk = ScheduleAsk.Edit(task, c)
    fun late(days: List<Int>, times: List<String>, weeks: Int = 1): ScheduleAsk = edit(ScheduleChange(whenRuns = ScheduleWhen(days, times, weeks)))
    val bad = listOf(
        ScheduleAsk.Listed("x"), ScheduleAsk.Log(task), ScheduleAsk.Pick("claude"), ScheduleAsk.Turn(run, true), ScheduleAsk.Remove(""), ScheduleAsk.Merge(task),
        ScheduleAsk.Add(ScheduleChange(preset = "simplify")), ScheduleAsk.Add(ScheduleChange(template = tpl)), ScheduleAsk.Add(ScheduleChange(template = tpl, prompt = "x")),
        ScheduleAsk.Add(ScheduleChange(template = tpl, preset = "Simplify!")), edit(ScheduleChange()),
        edit(ScheduleChange(preset = "simplify")), edit(ScheduleChange(name = " ")),
        edit(ScheduleChange(name = "长".repeat(41))), edit(ScheduleChange(prompt = "a\u001bb")),
        edit(ScheduleChange(dir = "")), edit(ScheduleChange(account = "甲")),
        late(emptyList(), listOf("03:00")), late(listOf(8), listOf("03:00")), late(listOf(1, 1), listOf("03:00")),
        late(listOf(1), emptyList()), late(listOf(1), listOf("3:00")), late(listOf(1), listOf("24:00")),
        late(listOf(1), listOf("03:60")), late(listOf(1), listOf("03:00"), 5),
    )
    check(
        bad.all { ManageOp.Schedule(it).payload == null },
        "MANAGE：编号、时间、名字、话样子不对的，没说照哪个模板、做什么的，什么都没改的都不发",
    )
    // 最长的一句话（4000 个字、12000 个字节）加上最长的路径也发得出去；再长一点的不发
    val wide = "😀".repeat(2666) + "\n".repeat(1333) + "x"
    val far = "/" + "a".repeat(1023)
    check(
        ScheduleChange.promptOK(wide) &&
            utf8(ask(ScheduleAsk.Add(ScheduleChange(template = tpl, name = "长".repeat(40), prompt = wide, dir = far))) ?: "").size > 14000 &&
            !ScheduleChange.promptOK("字".repeat(4001)) && !ScheduleChange.promptOK("😀".repeat(3001)) && !ScheduleChange.promptOK(" \n"),
        "MANAGE：最长的一句话也放得下",
    )
    fun wait(a: ScheduleAsk): Double = ManageWait.timeout(ManageOp.Schedule(a))
    check(
        wait(ScheduleAsk.Pick(tpl)) == 90.0 && wait(ScheduleAsk.Merge(run)) == 90.0 && wait(ScheduleAsk.Drop(run, true)) == 90.0 &&
            wait(ScheduleAsk.Run(task)) == 30.0 && wait(ScheduleAsk.Listed(null)) == 30.0,
        "定时任务里慢的那几样多等一会儿",
    )

    fun read(j: Map<String, Any?>): ScheduleReply? = ScheduleReply.parse(Json.bytes(j + ("v" to 1L)))
    fun said(j: Map<String, Any?>): ScheduleReply? = read(j + ("ok" to true))
    val t1 = mapOf(
        "id" to task, "name" to "简化新代码\u0007", "preset" to "simplify", "prompt" to "/simplify {新提交}\n说清楚", "template" to tpl,
        "template_name" to "日常", "tool" to "claude", "dir" to "~/w", "days" to listOf(1L, 2L, 9L), "times" to listOf("03:10", "25:00"), "weeks" to 1L,
        "when" to "周一、周二 03:10", "pick" to mapOf("account" to macc, "account_name" to "工作", "plan" to "Max 20x", "why" to "本周还剩 80%"),
        "branch" to true, "on" to true, "by" to "我的 iPhone", "next_epoch" to 1794000000L,
        "retry" to mapOf("at_epoch" to 1793990000L, "code" to "quota", "text" to "额度都不够了"),
    )
    val t2 = mapOf(
        "id" to "0a1b2c3e", "name" to "查依赖", "prompt" to "x", "template" to "x", "fixed" to true, "days" to listOf(7L), "times" to listOf("09:00"),
        "weeks" to 9L, "when" to "周日 09:00", "branch" to false, "on" to false, "problem" to "no_template", "problem_text" to "模板没有了",
    )
    val r1 = mapOf(
        "id" to run, "task" to task, "name" to "简化新代码", "state" to "done", "live" to false, "manual" to true, "at_epoch" to 1793900000L,
        "began_epoch" to 1793900010L, "over_epoch" to 1793900600.5, "tool" to "claude", "account" to macc, "account_name" to "工作", "plan" to "Max 20x",
        "why" to "本周还剩 80%", "dir" to "~/w", "branch" to "cca-schedule/x", "onto" to "main", "files" to 3L, "decide" to true,
        "result" to "做完了，改了 3 个文件（还没合并）", "said" to "理顺了\n\n三处", "more" to true, "resume" to listOf(macc2, macc),
    )
    val r2 = mapOf(
        "id" to "1123456789abcdef", "task" to task, "name" to "简化新代码", "state" to "working", "live" to true, "manual" to false,
        "due_epoch" to 1793990000L, "at_epoch" to 1793990001L, "hidden" to true, "tool" to "agy", "result" to "正在做", "decide" to false,
    )
    val p1 = mapOf(
        "id" to "simplify", "name" to "简化新代码", "about" to "把新代码理顺", "edits" to true, "days" to listOf(1L, 2L, 3L, 4L, 5L), "times" to listOf("03:10"),
        "weeks" to 1L, "when" to "工作日 03:10", "prompts" to mapOf("claude" to "/simplify {新提交}", "gemini" to "x", "codex" to " "),
    )
    val whole1 = mapOf(
        "h" to run, "add" to true, "tasks" to listOf(t1, t2, mapOf("id" to "x")), "runs" to listOf(r2, r1, mapOf("id" to 5L)), "more" to 4L,
        "presets" to listOf(p1, mapOf("id" to "A")),
    )
    val got = said(mapOf("schedule" to whole1, "text" to "加好了：「简化新代码」", "started" to run)) as? ScheduleReply.Done
    val doc = got?.schedule
    if (got == null || doc == null) {
        check(false, "MANAGED：定时任务的那一份读得出来")
        return
    }
    check(
        got.text == "加好了：「简化新代码」" && got.started == run && doc.digest == run && doc.canAdd && doc.more == 4L &&
            doc.tasks.map { it.id } == listOf(task, "0a1b2c3e") && doc.runs.map { it.id } == listOf("1123456789abcdef", run) &&
            doc.presets.map { it.id } == listOf("simplify"),
        "MANAGED：定时任务的那一份（编号不对的不要）、做完说的那句、是哪一次",
    )
    val (a, b) = doc.tasks
    check(
        a.name == "简化新代码" && a.prompt == "/simplify {新提交}\n说清楚" && a.whenRuns == ScheduleWhen(listOf(1, 2), listOf("03:10")) &&
            a.whenText == "周一、周二 03:10" && !a.fixed && a.pick?.name == "工作" && a.pick?.account == macc && a.pick?.hidden == false &&
            a.by == "我的 iPhone" && a.retry?.text == "额度都不够了" && a.nextEpoch == 1794000000.0,
        "定时任务：名字、话（留着换行）、什么时候、会用哪个账号、等着再试的",
    )
    check(
        b.fixed && b.account == null && b.accountName == null && b.pick == null && b.template == "" && b.tool == null && b.whenRuns.weeks == 4 &&
            !b.on && b.nextEpoch == null && b.problemText == "模板没有了",
        "定时任务：指定了一个看不到的账号、模板没有了的",
    )
    val (other, done) = doc.runs
    check(
        done.state == ScheduleRunState.Done && done.manual && done.resume == HostResume(macc2, macc) && done.sid == null && done.files == 3L &&
            done.decide && done.fate == null && done.said == "理顺了\n\n三处" && done.more && done.prompt == null && done.overEpoch == 1793900600.5 &&
            doc.runsOf(task).size == 2,
        "一次运行：做得怎么样、改了几个文件、怎么续接",
    )
    check(
        other.hidden && other.account == null && other.state == ScheduleRunState.Working && other.live && other.said.isEmpty() && !other.decide,
        "一次运行：用看不到的账号跑的只说有这一次",
    )
    check(
        doc.presets[0].prompts == mapOf("claude" to "/simplify {新提交}") && doc.presets[0].prompt("codex") == null && doc.presets[0].edits &&
            doc.preset("simplify") != null,
        "现成的任务：认得的工具、有话的才算做得了",
    )
    val one = said(mapOf("run" to r1 + mapOf("prompt" to "/simplify a..b", "said" to "长".repeat(500), "more" to false, "fate" to "merged")))
    val full = (one as? ScheduleReply.Run)?.run
    check(
        full?.prompt == "/simplify a..b" && full.said.length == 500 && full.fate == ScheduleFate.Merged && said(mapOf("run" to mapOf("id" to "x"))) == null,
        "MANAGED：一次运行的全部",
    )
    val whom = said(
        mapOf(
            "pick" to mapOf(
                "accounts" to listOf(
                    mapOf("usable" to true, "hidden" to true),
                    mapOf("account" to macc, "account_name" to "工作", "plan" to "Pro", "usable" to false, "code" to "basic", "why" to "基础套餐"),
                    mapOf("account" to "x"),
                ),
            ),
        ),
    )
    val picked = (whom as? ScheduleReply.Picked)?.pick
    check(
        picked != null && picked.accounts.map { it.hidden } == listOf(true, false) && picked.accounts.map { it.usable } == listOf(true, false) &&
            picked.accounts[1].code == "basic" && picked.none == null,
        "MANAGED：会用哪个账号（看不到的只说有一个）",
    )
    fun consent(item: String): ScheduleReply? = read(
        mapOf(
            "ok" to false, "code" to "consent", "item" to item, "title" to "不要这些改动", "question" to "删掉吗？", "detail" to "找不回来", "text" to "要先同意",
        ),
    )
    check(
        said(mapOf("same" to true)) == ScheduleReply.Same && said(mapOf("pending" to true)) == ScheduleReply.Pending &&
            said(mapOf("text" to "关掉了")) == ScheduleReply.Done("关掉了", null, null) &&
            consent("schedule_drop") == ScheduleReply.Consent("不要这些改动", "删掉吗？", "找不回来") &&
            consent("reset_credit") == ScheduleReply.Refused("host_consent", "") &&
            read(mapOf("ok" to false, "code" to "no_launch", "text" to "还不能")) == ScheduleReply.Refused("no_launch", "还不能") &&
            ScheduleReply.parse(utf8("好了")) == null,
        "MANAGED：没变、一时没做完、没带列表的、要先同意的、没做的",
    )
}
