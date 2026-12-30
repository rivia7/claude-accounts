// 接入一个会话（Attachment.swift）：一条连接从开场白、握手到收发（Link），断了照辅助程序的办法重新接上（Attachment）。
// 常量和 cli/src/cmd/remote/attach.rs、server/web/core.js 的同名常量一样。Swift 的 DispatchQueue 在这里是 SerialQueue（一次只跑一件事的
// 执行器），主线程是 mainExecutor（App 换成界面的线程）
package com.cca.remote.kit

import java.util.Locale
import java.util.concurrent.Callable
import java.util.concurrent.ExecutionException
import java.util.concurrent.Executor
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.Future
import java.util.concurrent.ScheduledThreadPoolExecutor
import java.util.concurrent.TimeUnit

/**
 * 一次只跑一件事、照交来的先后跑的执行器（Swift 的串行 DispatchQueue）：async、after（过一会儿）、every（每隔一阵）、sync（跑完拿回结果）。
 * 闲了一会儿线程自己退掉，不用了不用关
 */
class SerialQueue(name: String) : Executor {
    @Volatile
    private var thread: Thread? = null

    private val pool =
        ScheduledThreadPoolExecutor(1) { r -> Thread(r, name).apply { isDaemon = true }.also { thread = it } }.apply {
            setKeepAliveTime(5, TimeUnit.SECONDS)
            allowCoreThreadTimeOut(true)
            removeOnCancelPolicy = true
        }

    private fun guard(f: () -> Unit): Runnable =
        Runnable {
            try {
                f()
            } catch (e: Throwable) {
                // 和 Swift 那边一样不该有；出了就说出来（不然 ScheduledThreadPoolExecutor 不声不响地吞掉）
                System.err.println("cca kit: " + e)
                e.printStackTrace()
            }
        }

    override fun execute(command: Runnable) {
        pool.execute(guard { command.run() })
    }

    fun async(f: () -> Unit) {
        pool.execute(guard(f))
    }

    /** 过 secs 秒跑；回的可以 cancel(false) */
    fun after(secs: Double, f: () -> Unit): Future<*> = pool.schedule(guard(f), (secs * 1e9).toLong(), TimeUnit.NANOSECONDS)

    /** 过 first 秒跑一次，之后每隔 period 秒（上一次跑完算起）一次 */
    fun every(first: Double, period: Double, f: () -> Unit): Future<*> =
        pool.scheduleWithFixedDelay(guard(f), (first * 1e9).toLong(), (period * 1e9).toLong(), TimeUnit.NANOSECONDS)

    /** 在这个队列上跑完拿回结果（已经在这个队列上就直接跑） */
    fun <T> sync(f: () -> T): T {
        if (Thread.currentThread() === thread) return f()
        try {
            return pool.submit(Callable { f() }).get()
        } catch (e: ExecutionException) {
            throw e.cause ?: e
        }
    }
}

/** 主线程（Swift 的 DispatchQueue.main）：Attachment 的回调在这上面出来。App 启动时换成界面的线程；ccaguest 用这一个 */
@Volatile
var mainExecutor: Executor = SerialQueue("cca.main")

/** 阻塞的活（请求服务器、连数据端口）在这里跑（Swift 的 Task） */
val kitIO: ExecutorService =
    Executors.newCachedThreadPool { r -> Thread(r, "cca.io").apply { isDaemon = true } }

/**
 * 秒，单调时钟，睡眠的时间也算（Swift 用 CLOCK_MONOTONIC，苹果的系统上睡眠也算）：手机锁屏睡过一阵回来，「多久没听到对面」「试了多久」
 * 照真过去的时间算——不然睡了十分钟还以为刚听到过对面，连接早断了也要再等一分钟才看出来。JVM 的 nanoTime 在 Linux 上不算睡眠的时间：
 * App 启动时换成 SystemClock.elapsedRealtimeNanos
 */
@Volatile
var monotonicClock: () -> Double = { System.nanoTime() / 1e9 }

fun monotonic(): Double = monotonicClock()

/** 收到的字节攒在这里（前面用掉的丢掉，不每次挪） */
internal class Buf {
    var data = ByteArray(4096)
        private set
    var start = 0
        private set
    var end = 0
        private set

    val size: Int get() = end - start

    operator fun get(i: Int): Byte = data[start + i]

    fun append(b: ByteArray) {
        if (end + b.size > data.size) {
            val live = size
            if (live + b.size <= data.size / 2 + data.size / 4 && start > 0) {
                System.arraycopy(data, start, data, 0, live)
            } else {
                val nd = ByteArray(maxOf(data.size * 2, live + b.size))
                System.arraycopy(data, start, nd, 0, live)
                data = nd
            }
            start = 0
            end = live
        }
        System.arraycopy(b, 0, data, end, b.size)
        end += b.size
    }

    fun drop(n: Int) {
        start += n
        if (start >= end) {
            start = 0
            end = 0
        }
    }

    fun indexOf(b: Byte): Int {
        for (i in start until end) if (data[i] == b) return i - start
        return -1
    }

    fun copy(from: Int, to: Int): ByteArray = data.copyOfRange(start + from, start + to)
}

/**
 * 一处接入：一条 TCP 连接进数据端口（局域网直连的是直接连到宿主，Lan.kt）。事件在 queue 上出来。关掉的原因是一个词：
 * detached（自己断开的）、ended（会话结束了）、lost（连接断了）、unreachable（连不上数据端口）、refused（宿主不认这个配对）、
 * version、auth（对面证明不了它有密钥：什么都没发给它）、nohost（那台机器这会儿没连着服务器）、busy、ticket、error；
 * 进启动器的（远程启动，Launch.kt；远程管理，Manage.kt）收到回话以后是 launched、managed
 */
class Link(
    /**
     * 服务器有别的地址（入口）时照这个先后一个个试：连不上的、对面不是中转的（入口说它连不上服务器）换下一个——票据这时还没用掉；
     * 中转回了话（不让进、宿主不在）、等不到回话的就是结果
     */
    targets: List<Target>,
    private val route: Route,
    private val channel: Channel,
    private var cols: Int,
    private var rows: Int,
    private val readOnly: Boolean,
    /** 握手以后的头一帧：null 是 HELLO（接入会话）；进启动器时是 LAUNCH（Launch.kt：不发 HELLO、不用心跳，等它回话） */
    private val first: ByteArray? = null,
    private val queue: SerialQueue,
    private var events: Events,
    /** 走哪个地址有结果了：告诉记先后的那一份（good：通了的那个；failed：连不上的那几个）。只说一次 */
    private var routed: ((good: String?, failed: List<String>) -> Unit)? = null,
) {
    /** 只有一个地址的（局域网直连、测试） */
    constructor(
        host: String,
        port: Int,
        route: Route,
        channel: Channel,
        cols: Int,
        rows: Int,
        readOnly: Boolean,
        first: ByteArray? = null,
        queue: SerialQueue,
        events: Events,
    ) : this(listOf(Target(host, port)), route, channel, cols, rows, readOnly, first, queue, events)

    /**
     * 数据端口的一个地址：服务器自己的（端口是票据里说的），或者一个入口（它只有一个端口，接口和数据都走它）。
     * url：记先后时叫它什么（Route.kt；直接连宿主的不记，空着）
     */
    data class Target(val host: String, val port: Int, val url: String = "")

    class Events(
        /** 握完手了：把这条连接交出去，这一下起就能送东西（RemoteClient.link 要晚一点才返回它：局域网直连是握完手才返回的） */
        val open: (Link) -> Unit = {},
        val output: (ByteArray) -> Unit = {},
        /** 会话现在的大小（列数、行数） */
        val size: (Int, Int) -> Unit = { _, _ -> },
        /** 回放的一段（Frame.past：写的时候会话多大，范围外的是 null；这一段输出） */
        val past: (Pair<Int, Int>?, ByteArray) -> Unit = { _, _ -> },
        val exit: (Int) -> Unit = {},
        val note: (Note) -> Unit = {},
        /** 宿主说的会话的内容简介（TOPIC 帧的内容，还没整理） */
        val topic: (ByteArray) -> Unit = {},
        /** 启动器的回话（LAUNCHED 帧的内容；只在进启动器的连接上） */
        val launched: (ByteArray) -> Unit = {},
        /** 启动器的回话（MANAGED 帧的内容；只在进启动器的连接上） */
        val managed: (ByteArray) -> Unit = {},
        /** 宿主说图片贴上了没有（PASTED 的那个字节，ImagePaste.reply） */
        val pasted: (Int) -> Unit = {},
        /** 宿主说别名改好了（RENAMED 的内容：现在的别名） */
        val renamed: (ByteArray) -> Unit = {},
        /** 并行评审等着定交不交的意见（REVIEW 的内容，还没解：空的是没有了） */
        val review: (ByteArray) -> Unit = {},
        /** 定交不交的回话（REVIEWED 的那个字节，ReviewDecision.reply） */
        val reviewed: (Int) -> Unit = {},
        val close: (String) -> Unit = {},
    ) {
        /** 换掉握完手、关掉这两样的一份（局域网直连：握完手以前关掉的不交出去，Lan.dial） */
        fun with(open: (Link) -> Unit, close: (String) -> Unit): Events =
            Events(open, output, size, past, exit, note, topic, launched, managed, pasted, renamed, review, reviewed, close)
    }

    private enum class Phase { Line, Reply, Open }

    /** 经服务器中转（票据：先说开场白那一行，服务器回了 OK 再握手），还是直接连宿主（局域网直连：没有开场白，连上就握手） */
    sealed class Route {
        class Relay(val tid: String, val tkey: ByteArray) : Route()

        data object Direct : Route()
    }

    private val targets: List<Target> = targets.ifEmpty { listOf(Target("", 1)) }

    /** 正在试第几个地址、从什么时候开始连的（单调时钟）、连不上的那几个 */
    private var at = 0
    private var began = 0.0
    private val missed = ArrayList<String>()

    /** 现在这个地址连上了（开场白发出去了） */
    private var ready = false

    /** 现在这个地址连了多久：到 dialWait 还没连上就换下一个 */
    private var knock: Future<*>? = null
    private var stream = TCPStream(this.targets[0].host, this.targets[0].port, queue)
    private var line: String
    private var expect: String
    private var phase = Phase.Line
    private val buf = Buf()
    private val plain = Buf()
    private var done = false

    /** 要会话照这块屏幕排（全屏：RESIZE 带上 Frame.fill）；还没接上时说的，HELLO 以后接着说 */
    private var fill = false
    private var timer: Future<*>? = null
    private var beat: Future<*>? = null

    /** 最后一次听到对面（秒，单调时钟） */
    var heard = monotonic()
        private set

    /** 心跳上一次轮到的时候（单调时钟）：隔了好久才轮到的那一下是 App 挂起过 */
    private var beatAt = 0.0

    /** 直接连着宿主（局域网直连），不经服务器中转 */
    val direct: Boolean = route is Route.Direct

    init {
        when (route) {
            is Route.Relay -> {
                val (l, e) = relayLine(route.tid, route.tkey)
                line = l
                expect = e
            }
            Route.Direct -> {
                line = ""
                expect = ""
                phase = Phase.Reply
            }
        }
    }

    fun start() {
        queue.async {
            began = monotonic()
            dial()
            // 等宿主那头连上来（服务器最多等它 10 秒）、握手：太久就算了。直接连的只等 Lan.wait（没成的照旧经服务器）
            timer = queue.after(if (direct) Lan.wait else 25.0) {
                // 连上了、等不到回话（在等宿主连上来）：这条路是通的；还没连上的算连不上
                if (phase == Phase.Line) settle(ready)
                finish(if (phase == Phase.Line) "nohost" else "lost")
            }
        }
    }

    /** 连现在这个地址（在 queue 上） */
    private fun dial() {
        val s = stream
        ready = false
        s.onReady = {
            if (stream === s) {
                ready = true
                knock?.cancel(false)
                knock = null
                // 直接连的连上就说 hello（握手）；经中转的先说开场白，服务器回了 OK 再说
                s.send(if (direct) channel.hello() else utf8(line))
            }
        }
        s.onData = { b -> if (stream === s) guarded { feed(b) } }
        s.onClose = {
            // 还没等到服务器回话就断了（连不上、入口转不到服务器）：票据还没用掉，换下一个地址
            if (stream === s && !(phase == Phase.Line && next())) {
                if (phase == Phase.Line) settle(false)
                finish(if (phase == Phase.Line) "unreachable" else "lost")
            }
        }
        s.start()
        if (at + 1 < targets.size) {
            knock = queue.after(dialWait) { if (stream === s && !ready && phase == Phase.Line) next() }
        }
    }

    /** 现在这个地址没通：换下一个再试（在 queue 上）。没有下一个了、试得太久了是 false */
    private fun next(): Boolean {
        val r = route
        if (done || direct || phase != Phase.Line || at + 1 >= targets.size || monotonic() - began > dialBudget || r !is Route.Relay) return false
        missed.add(targets[at].url)
        knock?.cancel(false)
        knock = null
        val old = stream
        old.onReady = null
        old.onData = null
        old.onClose = null
        old.close()
        at += 1
        buf.drop(buf.size)
        // 开场白重新算（里面有随机数）：和 cca 一样，每个地址说一句新的
        val (l, e) = relayLine(r.tid, r.tkey)
        line = l
        expect = e
        stream = TCPStream(targets[at].host, targets[at].port, queue)
        dial()
        return true
    }

    /** 走哪个地址有结果了（在 queue 上，只说一次）：ok 是现在这个地址通了（中转回了话），不然它也算连不上的 */
    private fun settle(ok: Boolean) {
        val f = routed ?: return
        routed = null
        if (targets.size <= 1) return
        f(if (ok) targets[at].url else null, if (ok) missed.toList() else missed + targets[at].url)
    }

    private class Failed(val why: String) : Exception(why)

    private fun guarded(f: () -> Unit) {
        try {
            f()
        } catch (e: Failed) {
            finish(e.why)
        } catch (e: Exception) {
            finish("error")
        }
    }

    private fun feed(data: ByteArray) {
        if (done) return
        heard = monotonic()
        buf.append(data)
        if (phase == Phase.Line) {
            val nl = buf.indexOf(10)
            if (nl < 0) {
                if (buf.size > 200) {
                    // 不是中转说的话：这个地址没到中转
                    if (next()) return
                    settle(false)
                    throw Failed("error")
                }
                return
            }
            val got = trimSpaces(String(buf.copy(0, nl), Charsets.UTF_8))
            buf.drop(nl + 1)
            if (got != expect) {
                if (got.startsWith("CCA-RELAY/1 ERR ")) {
                    // 中转回了话（不让进、宿主不在）：这条路是通的，这就是结果。它只会说这几个词；别的不原样往外传
                    settle(true)
                    val words = mapOf("ticket" to "ticket", "bad" to "ticket", "nohost" to "nohost", "taken" to "ticket", "sessions" to "busy", "slow" to "ticket")
                    throw Failed(words[got.substring(16)] ?: "error")
                }
                // 入口说的（CCA-ENTRY/1 ERR …：它连不上服务器、服务器不认它）、别的程序：没到中转，票据还没用掉——换下一个地址
                if (next()) return
                settle(false)
                throw Failed("error")
            }
            settle(true)
            phase = Phase.Reply
            stream.send(channel.hello())
        }
        if (phase == Phase.Reply) {
            // 宿主不认这个配对、版本不一样：回 4 个字节 "CR" 7F 原因 就断开
            if (buf.size >= 4 && buf[2] == 0x7F.toByte()) throw Failed(if (buf[3] == 4.toByte()) "version" else "refused")
            if (buf.size < 68) return
            val confirm = channel.confirm(buf.copy(0, 68)) ?: throw Failed("auth")
            buf.drop(68)
            stream.send(confirm)
            phase = Phase.Open
            timer?.cancel(false)
            timer = null
            if (first != null) {
                // 进的是启动器：头一帧说要起哪个，一会儿就回话（等多久由调用方定）
                write(first)
            } else {
                write(Frame.make(Frame.hello, byteArrayOf(1, ((if (readOnly) Frame.readOnly else 0) or Frame.zoom or Frame.sized).toByte()) + Frame.size(cols, rows)))
                if (fill) write(Frame.make(Frame.resize, Frame.size(cols, rows) + byteArrayOf(Frame.fill.toByte())))
                // 两头每 20 秒说一声（空的记录），60 秒没听到对面就算断了。隔了 30 秒以上才轮到的这一下：App 挂起过（切到后台、锁屏），
                // 挂起时内核替它收着的还没交上来，这一下只说一声、不算账（回到前台时 Attachment.nudge 另外看）
                beatAt = monotonic()
                beat = queue.every(20.0, 20.0) {
                    val now = monotonic()
                    val late = now - beatAt > 30
                    beatAt = now
                    if (!late && now - heard > 60) {
                        finish("lost")
                    } else {
                        guarded { stream.send(channel.seal(ByteArray(0))) }
                    }
                }
            }
            events.open(this)
        }
        if (phase == Phase.Open) records()
    }

    private fun records() {
        while (true) {
            val rec = channel.open(buf.data, buf.start, buf.end) ?: break
            buf.drop(rec.used)
            plain.append(rec.data)
        }
        while (!done && plain.size >= 5) {
            val n = readU32(plain.data, plain.start + 1)
            if (n > Frame.max) throw Failed("error")
            if (plain.size < 5 + n) break
            val kind = plain[0].toInt() and 0xff
            val payload = plain.copy(5, 5 + n.toInt())
            plain.drop(5 + n.toInt())
            if (kind == Frame.output) {
                events.output(payload)
            } else if (kind == Frame.exit) {
                val code = if (payload.size >= 4) readU32(payload, 0).toInt() else 0
                events.exit(code)
                finish("ended")
            } else if (kind == Frame.notify) {
                // 会话推来的通知：解不开、什么字都没有的不算
                Note.parse(payload)?.let { events.note(it) }
            } else if (kind == Frame.topic) {
                // 会话的内容简介（空的是没有）：接上时说一次，变了再说
                events.topic(payload)
            } else if (kind == Frame.past) {
                // 回放的一段：不到 4 个字节的不认
                Frame.pastPart(payload)?.let { events.past(it.size, it.bytes) }
            } else if (kind == Frame.sessionSize && payload.size >= 4) {
                // 会话现在的大小：不在范围里的不理
                val c = ((payload[0].toInt() and 0xff) shl 8) or (payload[1].toInt() and 0xff)
                val r = ((payload[2].toInt() and 0xff) shl 8) or (payload[3].toInt() and 0xff)
                if (Frame.validSize(c, r)) events.size(c, r)
            } else if (kind == Frame.launched && first != null) {
                // 启动器的回话：它回完就断开，这一头也收了
                events.launched(payload)
                finish("launched")
            } else if (kind == Frame.managed && first != null) {
                events.managed(payload)
                finish("managed")
            } else if (kind == Frame.pasted && payload.isNotEmpty()) {
                events.pasted(payload[0].toInt() and 0xff)
            } else if (kind == Frame.renamed) {
                // 改别名（RemoteClient.rename：头一帧就是 RENAME）的回话：回完这一头就收了
                events.renamed(payload)
                if (first != null) finish("renamed")
            } else if (kind == Frame.review && first == null) {
                // 并行评审等着定的意见（空的是没有了）：接上时有就说一次，变了再说
                events.review(payload)
            } else if (kind == Frame.reviewed && first == null && payload.isNotEmpty()) {
                events.reviewed(payload[0].toInt() and 0xff)
            }
            // 别的帧（宿主那头已经滤掉了）不理
        }
    }

    /** 帧的字节切成记录发出去 */
    private fun write(bytes: ByteArray) {
        if (phase != Phase.Open || done) return
        var at = 0
        while (at < bytes.size) {
            val end = minOf(at + Channel.recordMax, bytes.size)
            stream.send(channel.seal(bytes.copyOfRange(at, end)))
            at = end
        }
    }

    fun input(data: ByteArray) {
        queue.async {
            if (readOnly || data.isEmpty()) return@async
            guarded {
                var at = 0
                while (at < data.size) {
                    val end = minOf(at + 8192, data.size)
                    write(Frame.make(Frame.input, data.copyOfRange(at, end)))
                    at = end
                }
            }
        }
    }

    /**
     * 贴一张图片（原样的字节）：拆成 IMAGE 帧（每帧的数据最多 Frame.imageChunk）发出去。只在接进了会话、能操作的连接上（HELLO 以后：
     * 还没接上的不发，调用方先看 Attachment 的状态）
     */
    fun image(data: ByteArray) {
        queue.async {
            if (readOnly || first != null || data.isEmpty() || data.size > Frame.imageMax) return@async
            guarded {
                var at = 0
                while (at < data.size) {
                    val end = minOf(at + Frame.imageChunk, data.size)
                    write(Frame.make(Frame.image, u32be(data.size) + u32be(at) + data.copyOfRange(at, end)))
                    at = end
                }
            }
        }
    }

    /** 窗口大小变了、全屏了没有（fill：照这块屏幕排；不要的不带第 5 个字节，和旧版一样） */
    fun resize(cols: Int, rows: Int, fill: Boolean) {
        queue.async {
            if (!Frame.validSize(cols, rows) || (cols == this.cols && rows == this.rows && fill == this.fill)) return@async
            this.cols = cols
            this.rows = rows
            this.fill = fill
            guarded { write(Frame.make(Frame.resize, Frame.size(cols, rows) + (if (fill) byteArrayOf(Frame.fill.toByte()) else ByteArray(0)))) }
        }
    }

    /** 自己断开（会话接着运行） */
    fun detach() {
        queue.async {
            guarded { write(Frame.make(Frame.detach, ByteArray(0))) }
            finish("detached")
        }
    }

    /** 请宿主结束会话（END）。连接留着：宿主结束了它会发 exit，和会话自己退出一样收场 */
    fun end() {
        queue.async {
            if (readOnly) return@async
            guarded { write(Frame.make(Frame.end, ByteArray(0))) }
        }
    }

    /**
     * 定并行评审等着的意见交不交、让评审从头开始（REVIEW_SET，内容是 ReviewDecision.payload、ReviewDecision.anew）：只在接进了会话、能操作的连接上。
     * 宿主回 REVIEWED（events.reviewed）
     */
    fun reviewSet(payload: ByteArray) {
        queue.async {
            if (readOnly || first != null) return@async
            guarded { write(Frame.make(Frame.reviewSet, payload)) }
        }
    }

    /** 当成连接断了（外面看出来的：App 挂起过，好一阵没听到对面） */
    fun lost(why: String = "lost") {
        queue.async { finish(why) }
    }

    /** 回到前台（Attachment.nudge）：马上说一声（宿主 60 秒没听到这一头就断开）。回：多久没听到对面了（秒） */
    fun wake(): Double =
        queue.sync {
            if (!done && phase == Phase.Open && first == null) guarded { stream.send(channel.seal(ByteArray(0))) }
            monotonic() - heard
        }

    /** 多久没听到对面了（秒） */
    fun quiet(): Double = queue.sync { monotonic() - heard }

    /** 在 queue 上调 */
    fun finish(why: String) {
        if (done) return
        done = true
        timer?.cancel(false)
        beat?.cancel(false)
        knock?.cancel(false)
        // 还没有结果就收了（自己断开、调用方不等了）：连不上的那几个照样记下
        val told = routed
        routed = null
        if (told != null && missed.isNotEmpty()) told(null, missed.toList())
        stream.onClose = null
        // 刚交给连接的（DETACH）先发出去再断：关得太快对面收不到
        val s = stream
        queue.after(0.2) { s.close() }
        val close = events.close
        events = Events()
        close(why)
    }

    companion object {
        /**
         * 后面还有别的地址时，一个地址最多连这么久（秒）就换下一个；换地址再试最多到这时候（票据 30 秒内有效，后面还有握手）。
         * 和 cca 的 dial_one、DIAL_BUDGET 一样
         */
        const val dialWait = 6.0
        const val dialBudget = 12.0
    }
}

/**
 * 一个会话在这台设备上的接入：断了（网络断了、App 被切到后台、服务器重启）照辅助程序的办法重新接上。
 * 事件在主线程（mainExecutor）上出来。
 */
class Attachment(
    val peer: Peer,
    val sid: String,
    private var cols: Int,
    private var rows: Int,
    readOnly: Boolean,
    /**
     * 刚远程启动的会话（Launch.kt）：它那头的转接进程可能还没在服务器上登记，头 45 秒里服务器说没有这个会话时隔 1.5 秒再问，
     * 状态照旧是正在接入。接上过一次以后和别的会话一样
     */
    val fresh: Boolean = false,
    /** 连一次：经服务器，或者局域网直连（RemoteClient.link）。KitTests 换成自己的，不联网 */
    private val dial: (cols: Int, rows: Int, events: Link.Events) -> Link,
) {
    constructor(client: RemoteClient, peer: Peer, sid: String, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean = false) :
        this(peer, sid, cols, rows, readOnly, fresh, { c, r, events ->
            client.link(peer, sid, c, r, readOnly, SerialQueue("cca.remote.link"), events)
        })

    /** 只看。别人只共享给这台手机看的会话（Peer.share）总是只看 */
    val readOnly: Boolean = readOnly || peer.share != null

    sealed class State {
        data object Connecting : State()

        data object Open : State()

        data object Retrying : State()

        /**
         * 不再接了。原因是 Link 的那几个词，再加 gone（会话不在了）、unpaired（配对没了）、unshared（别人共享来的会话，对方不再共享了）、
         * gave_up（一直没接上）
         */
        data class Closed(val why: String) : State()
    }

    private val queue = SerialQueue("cca.remote.attachment")

    /** 照这块屏幕排（fill）：重新接上的连接也照它说 */
    private var filling = false
    private var link: Link? = null
    private var attempt = 0
    private var flaps = 0
    private var tries = 0
    private var openedAt = 0.0
    private var startedAt = 0.0
    private var everOpen = false
    private var since: Double? = null
    private var missing: Double? = null
    private var timer: Future<*>? = null
    private var stateNow: State = State.Connecting

    /** 这一次接上的连接直接连着宿主（局域网直连） */
    private var directNow = false

    /** 会话推来的通知限流（几次重新接上算一处，和辅助程序的接入端一样） */
    private val notes = NoteBudget()

    /** 终端的字节、状态、退出码、会话推来的通知（主线程上） */
    @Volatile
    var onOutput: (ByteArray) -> Unit = {}

    /**
     * 会话现在的大小（列数、行数；主线程上，和终端的字节一样按到的先后）：新的宿主接上时说一次、变了再说。旧的宿主不说——
     * 它照旧把这台手机的窗口算进会话的大小，会话不会比这块屏幕大
     */
    @Volatile
    var onSize: (Int, Int) -> Unit = { _, _ -> }

    /**
     * 回放的一段（主线程上，和终端的字节一样按到的先后）：新的宿主接入时把最近的输出按写的时候会话多大一段一段给（Frame.past），
     * 最后一段是会话现在的大小。终端照这一段的大小排好再画，回滚里的历史就和写的时候一样折行。没设的（ccaguest）当成终端的字节交给
     * onOutput；旧的宿主照旧给一整段
     */
    @Volatile
    var onPast: ((Int, Int, ByteArray) -> Unit)? = null

    @Volatile
    var onState: (State) -> Unit = {}

    @Volatile
    var onExit: (Int) -> Unit = {}

    @Volatile
    var onNote: (Note) -> Unit = {}

    /**
     * 会话的内容简介（主线程上；整理过，空的是没有）：新的宿主每次接上时说一次（在回放前面），变了再说。旧的宿主不说——
     * 照会话的说明里的 SessionInfo.topic
     */
    @Volatile
    var onTopic: (String) -> Unit = {}

    /** 宿主说贴来的图片贴上了没有（pasteImage 送出去的一张一个回话；旧版的宿主不回；主线程上） */
    @Volatile
    var onPasted: (ImagePaste) -> Unit = {}

    /**
     * 并行评审（主线程上；null 是没开、没有了）：有等着定交不交给会话里的模型的意见（Review.pending）、开着评审（Review.by）时，新的宿主每次接上时
     * 说一次（在回放前面），变了再说；只看的也收得到（按钮只给能操作的）。等着定的只有 Codex、Antigravity 的会话有；旧的宿主只说等着定的
     */
    @Volatile
    var onReview: (Review?) -> Unit = {}

    /**
     * 送出去还没回话的定交不交、评审从头开始（decideReview、restartReview）：App 一次只送一个（几个一起等着时宿主谁先定下先回谁，不保证先后），
     * 回话交给最早的那一个；连接换了的、等了 ReviewDecision.wait 的算 Off。在 queue 上动
     */
    private val reviewAsks = ArrayList<Pair<Int, (ReviewDecision) -> Unit>>()
    private var reviewSeq = 0

    /** 开始接（回调都设好以后调一次） */
    fun start() {
        queue.async {
            startedAt = monotonic()
            connect(retrying = false)
        }
    }

    val state: State get() = queue.sync { stateNow }

    /** 接着、直接连着宿主（局域网直连，Lan.kt：和那台电脑在同一个局域网里），不经服务器中转。状态变成 Open 时已经定了 */
    val direct: Boolean get() = queue.sync { stateNow == State.Open && directNow }

    private fun set(s: State) {
        stateNow = s
        mainExecutor.execute { onState(s) }
    }

    private fun connect(retrying: Boolean) {
        attempt += 1
        val me = attempt
        val events = Link.Events(
            open = { l -> queue.async { opened(me, l) } },
            output = { b -> queue.async { if (attempt == me) mainExecutor.execute { onOutput(b) } } },
            size = { c, r -> queue.async { if (attempt == me) mainExecutor.execute { onSize(c, r) } } },
            past = { at, b ->
                queue.async {
                    if (attempt == me) {
                        mainExecutor.execute {
                            val p = onPast
                            if (at != null && p != null) p(at.first, at.second, b) else onOutput(b)
                        }
                    }
                }
            },
            exit = { code -> queue.async { if (attempt == me) mainExecutor.execute { onExit(code) } } },
            note = { n -> queue.async { if (attempt == me && notes.take()) mainExecutor.execute { onNote(n) } } },
            topic = { b ->
                queue.async {
                    if (attempt == me) {
                        val t = SessionInfo.topicText(b)
                        mainExecutor.execute { onTopic(t) }
                    }
                }
            },
            pasted = { code -> queue.async { if (attempt == me) mainExecutor.execute { onPasted(ImagePaste.reply(code)) } } },
            review = { b ->
                queue.async {
                    if (attempt == me) {
                        val r = Review.parse(b)
                        mainExecutor.execute { onReview(r) }
                    }
                }
            },
            reviewed = { code -> queue.async { if (attempt == me) answerReview(ReviewDecision.reply(code)) } },
            close = { why -> queue.async { closed(me, why) } },
        )
        val cols = this.cols
        val rows = this.rows
        kitIO.execute {
            try {
                val l = dial(cols, rows, events)
                queue.async {
                    if (attempt != me) {
                        l.detach()
                    } else {
                        link = l
                        l.resize(this.cols, this.rows, filling) // 连的这一阵改了大小、全屏了的
                    }
                }
            } catch (e: Exception) {
                val code = (e as? RemoteFailure)?.code ?: "error"
                queue.async { failed(me, code, retrying) }
            }
        }
    }

    private fun failed(me: Int, code: String, retrying: Boolean) {
        if (attempt != me) return
        if (code == "no_session" && fresh && !everOpen && monotonic() - startedAt < freshFor) {
            // 刚起的会话还没在服务器上登记：过一会儿再问（不算断了重新接）
            timer = queue.after(freshGap) { if (attempt == me) connect(retrying) }
            return
        }
        if (code == "no_session") {
            // 第一次就没有：会话不在了。重新接的时候：多半是结束了，也可能是那头正在重连，留一阵
            if (!retrying) return stop("gone")
            val m = missing ?: monotonic()
            missing = m
            if (monotonic() - m > missingFor) return stop("gone")
            return later()
        }
        if (code == "unshared") return stop(code)
        if (code == "denied" || code == "unknown_device") return stop("unpaired")
        if (!retrying && code !in listOf("unreachable", "rate", "busy")) return stop(code)
        missing = null
        later()
    }

    /**
     * 握完手了。这时就把连接记下（connect 等 dial 回来才记，那要晚一点，机器忙时更晚）：不然已经说接上了、手里还没有连接，
     * 中间敲的键、贴的图、结束会话都送不出去
     */
    private fun opened(me: Int, l: Link) {
        if (attempt != me) return
        link = l
        directNow = l.direct
        everOpen = true
        openedAt = monotonic()
        since = null
        missing = null
        set(State.Open)
    }

    private fun closed(me: Int, why: String) {
        if (attempt != me) return
        spy?.invoke("drop $why")
        link = null
        dropReviewAsks()
        if (why in listOf("detached", "ended", "refused", "version", "auth")) return stop(why)
        if (stateNow == State.Open) {
            flaps = if (monotonic() - openedAt < 10) flaps + 1 else 0
            if (flaps >= flapsMax) return stop("gave_up")
            tries = flaps // 刚接上就断的：间隔从长一点的起步，别一秒一次地问服务器
        }
        later()
    }

    private fun later() {
        val s = since ?: monotonic()
        since = s
        if (monotonic() - s > retryFor) return stop("gave_up")
        val gap = retryGap[minOf(tries, retryGap.size - 1)]
        tries += 1
        set(State.Retrying)
        val me = attempt
        timer = queue.after(gap) { if (attempt == me) connect(retrying = true) }
    }

    private fun stop(why: String) {
        attempt += 1
        timer?.cancel(false)
        dropReviewAsks()
        set(State.Closed(why))
    }

    /**
     * App 回到前台、显示它的终端时（App 调）：
     * - 接着的：马上说一声（宿主 60 秒没听到这一头就断开）。好一阵没听到对面了（手机把 App 挂起过：切到后台、锁屏）先等几秒——挂起时
     *   内核替它收着的这会儿才交上来；还是什么都没听到才当成连接断了，和真的断了一样重新接（不等 60 秒的那次检查）
     * - 断着、正在等下一次的：马上再试；在后台挂起时试了多久、试了几次都不算（不然挂了五分钟回来，头一次没接上就算放弃了）
     * - 一直没接上、放弃了的（gave_up）：从头再试，像点了「重新接入」
     */
    fun nudge() {
        queue.async {
            val s = stateNow
            when {
                s == State.Open -> {
                    val l = link ?: return@async
                    val q = l.wake()
                    spy?.invoke(String.format(Locale.ROOT, "wake %.1f", q))
                    if (q <= quietFor) return@async
                    queue.after(wakeGrace) {
                        val q2 = l.quiet()
                        spy?.invoke(String.format(Locale.ROOT, "grace %.1f", q2))
                        if (link !== l || stateNow != State.Open || q2 <= quietFor) return@after
                        l.lost("quiet") // 它的 close 回来走 closed：和真的断了一样重新接（原因另是一个词，spy 分得出是这里断的）
                    }
                }
                s == State.Retrying -> {
                    timer?.cancel(false)
                    forgetTries()
                    connect(retrying = true)
                }
                s == State.Closed("gave_up") -> {
                    timer?.cancel(false)
                    forgetTries()
                    set(State.Retrying)
                    connect(retrying = true)
                }
                else -> {}
            }
        }
    }

    /** 重新接了多久、几次、刚接上就断了几次都从头算（回到前台时：在后台挂起的那一阵不算） */
    private fun forgetTries() {
        since = null
        tries = 0
        flaps = 0
    }

    /** 敲的键、粘贴的字。回：送出去了没有（断着、还没接上时不送，也不攒着等接上——迟到的按键比丢了的更糟） */
    fun input(data: ByteArray): Boolean =
        queue.sync {
            val l = link
            if (stateNow != State.Open || l == null) {
                false
            } else {
                l.input(data)
                true
            }
        }

    fun resize(cols: Int, rows: Int) {
        queue.async {
            if (!Frame.validSize(cols, rows)) return@async
            this.cols = cols
            this.rows = rows
            link?.resize(cols, rows, filling)
        }
    }

    /**
     * 全屏显示：会话照这块屏幕的大小排（on），不管电脑上的终端画不画得下；false 照旧（这台手机打字时照它和别处都画得下的排）。
     * 宿主只在这台手机是最后打字的那一处时照它排，一说要就算它打了字。只看的说了也不算（宿主不理）
     */
    fun fill(on: Boolean) {
        queue.async {
            filling = on
            link?.resize(cols, rows, on)
        }
    }

    /**
     * 贴一张图片（PNG、JPEG、GIF、WebP 的原样字节，最大 10 MB）：经会话的通道送给宿主，宿主存进那台电脑的 ~/.cca/remote/paste/、把路径
     * 当成粘贴敲给会话里的程序（Claude Code、Codex、Antigravity 照它贴上这张图），贴没贴上经 onPasted 回来。只给说明里说了收图片的会话
     * （SessionInfo.canImage）。回：null 是送出去了；不然是没送的原因（不是图片、太大、断着或者还没接上、只看）
     */
    fun pasteImage(data: ByteArray): ImagePaste? {
        if (readOnly) return ImagePaste.Tool
        ImagePaste.check(data)?.let { return it }
        return queue.sync {
            val l = link
            if (stateNow != State.Open || l == null) {
                ImagePaste.Offline
            } else {
                l.image(data)
                null
            }
        }
    }

    /**
     * 结束会话：只给说明里说了结束得了的（SessionInfo.canEnd：能操作的配对，远程启动的、终端里起的都算；别的宿主不理）。回：送出去了没有
     * （断着、还没接上、只看时不送）。宿主结束了它以后和会话自己退出一样：onExit，状态是 Closed("ended")
     */
    fun end(): Boolean =
        queue.sync {
            val l = link
            if (stateNow != State.Open || readOnly || l == null) {
                false
            } else {
                l.end()
                true
            }
        }

    /**
     * 定并行评审等着的意见交不交给会话里的模型（REVIEW_SET）：send 是交，ids 是定的哪几条（显示着的那几条：Review.ids）。只给能操作的、接着的
     * （宿主那头的转接进程只替能操作的配对转）。done 在主线程上回结果：宿主回的（定下了、那几条已经不在等了、评审没开着），等了 ReviewDecision.wait
     * 秒没回话、等着时断了的是 Off；断着、还没接上、只看的马上回 Offline（没送出去）
     */
    fun decideReview(send: Boolean, ids: List<Long>, done: (ReviewDecision) -> Unit) = reviewAsk(ReviewDecision.payload(send, ids), done)

    /**
     * 让这个会话的评审从头开始（REVIEW_SET 的 ReviewDecision.anew，三种工具的会话都行）：评审的那个对话不接着了，下一轮起一个新的。
     * 和 decideReview 一样只给能操作的、接着的，宿主回 Ok（交给接收进程了）、Off（没开评审、没有回应、旧版的宿主）
     */
    fun restartReview(done: (ReviewDecision) -> Unit) = reviewAsk(ReviewDecision.anew, done)

    /** 送一个 REVIEW_SET，等宿主回 REVIEWED（decideReview、restartReview） */
    private fun reviewAsk(payload: ByteArray, done: (ReviewDecision) -> Unit) {
        queue.async {
            val l = link
            if (readOnly || stateNow != State.Open || l == null) {
                mainExecutor.execute { done(ReviewDecision.Offline) }
                return@async
            }
            reviewSeq += 1
            val n = reviewSeq
            reviewAsks.add(n to done)
            l.reviewSet(payload)
            queue.after(ReviewDecision.wait) {
                val i = reviewAsks.indexOfFirst { it.first == n }
                if (i < 0) return@after
                val ask = reviewAsks.removeAt(i)
                mainExecutor.execute { ask.second(ReviewDecision.Off) }
            }
        }
    }

    /** 宿主回了 REVIEWED：交给最早送出去的那一个（在 queue 上调） */
    private fun answerReview(d: ReviewDecision) {
        if (reviewAsks.isEmpty()) return
        val ask = reviewAsks.removeAt(0)
        mainExecutor.execute { ask.second(d) }
    }

    /** 连接没了：还没回话的都算 Off（新的连接上宿主不会替旧的回；在 queue 上调） */
    private fun dropReviewAsks() {
        if (reviewAsks.isEmpty()) return
        val asks = reviewAsks.toList()
        reviewAsks.clear()
        mainExecutor.execute { asks.forEach { it.second(ReviewDecision.Off) } }
    }

    /** 自己断开（会话接着运行） */
    fun detach() {
        queue.async {
            if (stateNow is State.Closed) return@async
            val l = link
            link = null
            attempt += 1
            timer?.cancel(false)
            l?.detach()
            dropReviewAsks()
            set(State.Closed("detached"))
        }
    }

    companion object {
        val retryGap = doubleArrayOf(1.0, 2.0, 4.0, 8.0, 15.0) // 秒；之后一直 15
        const val retryFor = 300.0 // 一共试这么久
        const val missingFor = 45.0 // 服务器说没有这个会话：多半是结束了，再等这么久就不等了
        const val flapsMax = 5 // 接上不到 10 秒又断，连着这么多次就不再试
        const val freshFor = 45.0 // 刚远程启动的会话：还没接上过时，服务器说没有它不算结束，这么久里接着问
        const val freshGap = 1.5 // 那时隔多久问一次
        const val quietFor = 25.0 // 回到前台时这么久没听到对面（宿主没事时 20 秒说一声）：可能挂起时断了
        const val wakeGrace = 3.0 // 那就再等这么久（挂起时内核收着的这会儿才交上来），还没听到才算断了

        /**
         * 测试、查问题用（App 的测试驱动）：断开的原因（drop lost：连接断了或者 60 秒没听到对面；drop quiet：
         * 回到前台时 nudge 看出来的）、回到前台时多久没听到对面了（wake 秒数；等了 wakeGrace 再看的 grace 秒数）。在 queue 上调
         */
        @Volatile
        var spy: ((String) -> Unit)? = null
    }
}

/** 贴图片（Attachment.pasteImage）：这一头送没送出去、宿主贴没贴上（PASTED 的那个字节：辅助程序 local.rs 的 PASTE_OK…PASTE_SAVE） */
enum class ImagePaste(val raw: String) {
    /** 宿主贴上了：存下来、把路径当成粘贴敲给了会话里的程序 */
    Pasted("pasted"),

    /** 太大（最大 Frame.imageMax：10 MB） */
    Big("big"),

    /** 不是 PNG、JPEG、GIF、WebP */
    Kind("kind"),

    /** 会话里的程序不收图片，或者这个会话贴不了（只看的） */
    Tool("tool"),

    /** 那台电脑上存不下（别的没贴上的原因也算这一种） */
    Save("save"),

    /** 断着、还没接上：没送出去 */
    Offline("offline"),
    ;

    companion object {
        /** 一张图片最多多大（字节） */
        const val max = Frame.imageMax

        /** 宿主回的那个字节 */
        fun reply(b: Int): ImagePaste =
            when (b) {
                0 -> Pasted
                1 -> Big
                2 -> Kind
                3 -> Tool
                else -> Save
            }

        /** 图片的格式（照开头的几个字节认，和辅助程序的 image_kind 一样）：png、jpg、gif、webp；别的是 null */
        fun format(data: ByteArray): String? {
            fun at(i: Int, p: ByteArray): Boolean = data.size >= i + p.size && p.indices.all { data[i + it] == p[it] }
            val png = byteArrayOf(0x89.toByte(), 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a)
            if (at(0, png)) return "png"
            if (at(0, byteArrayOf(0xff.toByte(), 0xd8.toByte(), 0xff.toByte()))) return "jpg"
            if (at(0, utf8("GIF87a")) || at(0, utf8("GIF89a"))) return "gif"
            if (data.size >= 12 && at(0, utf8("RIFF")) && at(8, utf8("WEBP"))) return "webp"
            return null
        }

        /** 送之前这一头先看一遍：太大、不是认得的图片的不送（null 是能送） */
        fun check(data: ByteArray): ImagePaste? {
            if (data.size > max) return Big
            return if (format(data) == null) Kind else null
        }
    }
}

/** 给会话起别名的结果（RemoteClient.rename） */
sealed class RenameResult {
    /** 改好了：宿主清理过的别名（空的是去掉了） */
    data class Done(val alias: String) : RenameResult()

    /** 没等到回话：RemoteFailure 的原因（另有 timeout：旧版的宿主不回、会话刚结束；cancelled、bad_ask） */
    data class Failed(val failure: RemoteFailure) : RenameResult()

    companion object {
        /** 从要票据算起最多等多久（秒）：比辅助程序 remote-rename 说了以后等的 15 秒长 */
        const val timeout = 25.0

        /** RENAMED 的内容（现在的别名，UTF-8）：照说明里的别名那样整理 */
        fun parse(payload: ByteArray): RenameResult? =
            Done(clean(words(String(payload, Charsets.UTF_8)).joinToString(" "), SessionInfo.aliasMax))
    }
}
