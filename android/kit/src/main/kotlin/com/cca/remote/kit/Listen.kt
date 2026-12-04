// 直推（Android 才有，没有对应的 Swift 文件：iPhone 的推送经 Apple 的推送服务）：登记了直推（RemoteClient.pushDirect）的手机连着
// Team 服务器的数据端口收通知（角色 listen，server/README.md「直推」，级别 4 起的服务器）。一台服务器一条连接：服务器先说 LISTEN
// （它那里这台手机的信箱里有几条），再把信箱里的通知一条一帧用 NOTE 发过来（宿主封给各个配对的，和推送里的是同一份：noteOpen 解），
// 手机处理完了说 ACK（服务器拿掉；没回执的换一条连接时再发一遍，所以同一条可能收到两次：照编号去重）。手机隔 ping 秒说一声 PING
// （服务器 idle 秒一个字节都没收到就断开；手机的网络常常几分钟没动静就被路上的 NAT 悄悄断掉），说了没回音就算断了。
// 一次连接：断了要不要重新连、隔多久由调用方定（App 的前台服务，A8）
package com.cca.remote.kit

import java.util.concurrent.Future

/** 收通知的连接上的帧：类型(1) 长度(2，大端) 内容（和宿主的控制连接同一种格式，PING、PONG、BYE 的类型也一样） */
object ListenFrame {
    /** 手机 → 服务器：说一声（服务器回 PONG，带回内容的前 16 个字节） */
    const val ping = 0x06
    const val pong = 0x07

    /** 手机 → 服务器：不收了 */
    const val bye = 0x09

    /** 服务器 → 手机：进来以后的头一帧 {"v":1,"queued":信箱里有几条} */
    const val listen = 0x0b

    /** 服务器 → 手机：一条通知 {"pid","id","note","age"}（age：在服务器上放了几秒） */
    const val note = 0x0c

    /** 手机 → 服务器：收到了这几条 {"ids":[通知的编号…]}；一帧最多 ackMax 个（服务器那边一个信箱最多这么多条，多了整帧不认） */
    const val ack = 0x0d
    const val ackMax = 32

    fun make(kind: Int, payload: ByteArray): ByteArray = byteArrayOf(kind.toByte()) + u16be(payload.size) + payload
}

/** 收到的一条：哪个配对的（服务器说的；解的时候密文自己再核对一遍）、通知的编号、封好的那一份、在服务器上放了几秒 */
class ListenedNote(val pid: String, val id: String, val blob: Map<String, Any?>, val age: Long) {
    /** 拿这个配对的通知密钥解开（同 openPushed，只是不用每把都试）：没有这个配对（取消了）、解不开（被改过）是 null */
    fun open(keys: List<NoteKey>): PushedNote? = keys.firstOrNull { it.pid == pid }?.let { noteOpen(it, blob) }

    override fun toString(): String = "ListenedNote(pid=$pid, id=$id, age=$age)"
}

/**
 * 一条收通知的连接。事件在 queue 上出来；start、ack、nudge、close 哪个线程上调都行。关掉的原因是一个词：closed（自己关的）、
 * lost（断了、说了 PING 没回音）、unreachable（连不上数据端口、连上了却等不到服务器回话）、ticket（票据不对、过期了，或者这台手机
 * 已经不是直推的了：重新连之前先 push_listen，它会说 no_direct）、error
 */
class Listener(
    host: String,
    port: Int,
    tid: String,
    tkey: ByteArray,
    /** 隔多久说一声（秒；push_listen 回的 ping）：App 的前台服务照它定闹钟（手机睡着时连接自己的定时器不走） */
    val ping: Double,
    private val queue: SerialQueue,
    private var events: Events,
    /** 说了 PING 多久没回音算断了（秒） */
    private val pongWait: Double = PONG_WAIT,
    /** 连上以后多久等不到服务器回话算连不上（秒） */
    private val answerWait: Double = ANSWER_WAIT,
) {
    class Events(
        /** 进来了：服务器的信箱里有几条（接着一条条发过来） */
        val open: (Int) -> Unit = {},
        /** 一条通知：处理完了（弹出来、记下了）再 ack */
        val note: (ListenedNote) -> Unit = {},
        val close: (String) -> Unit = {},
    )

    private val stream = TCPStream(host, port, queue)
    private val line: String
    private val expect: String
    private var open = false
    private var done = false
    private var started = false
    private val buf = Buf()
    private var timer: Future<*>? = null
    private var beat: Future<*>? = null

    /** 最后一次听到服务器（秒，单调时钟） */
    @Volatile
    var heard = monotonic()
        private set

    init {
        val (l, e) = relayLine(tid, tkey, role = "listen")
        line = l
        expect = e
    }

    /** 连上去（只头一次有用） */
    fun start() {
        queue.async {
            if (started || done) return@async
            started = true
            stream.onReady = { stream.send(utf8(line)) }
            stream.onData = { b -> guarded { feed(b) } }
            stream.onClose = { finish(if (open) "lost" else "unreachable") }
            stream.start()
            timer = queue.after(answerWait) { finish("unreachable") }
        }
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
        if (!open) {
            val nl = buf.indexOf(10)
            if (nl < 0) {
                if (buf.size > 200) throw Failed("error")
                return
            }
            val got = trimSpaces(String(buf.copy(0, nl), Charsets.UTF_8))
            buf.drop(nl + 1)
            // 服务器只会说这几个词；别的不原样往外传
            if (got != expect) throw Failed(if (got.startsWith("CCA-RELAY/1 ERR ")) "ticket" else "error")
            open = true
            timer?.cancel(false)
            timer = null
            beat = queue.every(ping, ping) { pingNow() }
        }
        // 一帧还没到齐的留着等后面的
        while (buf.size >= 3) {
            val n = ((buf[1].toInt() and 0xff) shl 8) or (buf[2].toInt() and 0xff)
            if (buf.size < 3 + n) return
            val kind = buf[0].toInt() and 0xff
            val payload = buf.copy(3, 3 + n)
            buf.drop(3 + n)
            frame(kind, payload)
        }
    }

    /** 样子不对的、不认识的帧不理（以后的服务器可能多说别的）；PONG 只是听到了服务器（heard 上面记过了） */
    private fun frame(kind: Int, payload: ByteArray) {
        when (kind) {
            ListenFrame.listen -> {
                val j = parsed(payload) ?: return
                val queued = jsonInt(j["queued"])?.takeIf { it in 0..Int.MAX_VALUE } ?: return
                events.open(queued.toInt())
            }
            ListenFrame.note -> noteOf(payload)?.let { events.note(it) }
        }
    }

    private fun noteOf(payload: ByteArray): ListenedNote? {
        val j = parsed(payload) ?: return null
        val pid = (j["pid"] as? String)?.takeIf { lowerHex(it, 32) } ?: return null
        val id = (j["id"] as? String)?.takeIf { Note.idOK(it) } ?: return null
        val blob = jsonObject(j["note"]) ?: return null
        val age = jsonInt(j["age"])?.takeIf { it >= 0 } ?: 0
        return ListenedNote(pid, id, blob, age)
    }

    /** 说一声 PING；pongWait 秒还没听到服务器：算断了（手机换了网络、睡过一觉，连接早就不通了） */
    private fun pingNow() {
        if (done || !open) return
        val sent = monotonic()
        guarded { stream.send(ListenFrame.make(ListenFrame.ping, ByteArray(0))) }
        queue.after(pongWait) { if (!done && heard < sent) finish("lost") }
    }

    /** 回到前台、网络换了（App 调）：马上说一声，没回音就算断了 */
    fun nudge() {
        queue.async { pingNow() }
    }

    /** 收到了这几条（处理完了再说：没说的，换一条连接时服务器再发一遍）。和 close 一样排在 queue 上：先调了 close 的不再发 */
    fun ack(ids: List<String>) {
        queue.async {
            if (done || !open) return@async
            for (part in ids.filter { Note.idOK(it) }.chunked(ListenFrame.ackMax)) {
                guarded { stream.send(ListenFrame.make(ListenFrame.ack, Json.bytes(mapOf("ids" to part)))) }
            }
        }
    }

    /** 不收了：说 BYE、断开 */
    fun close() {
        queue.async {
            if (done) return@async
            if (open) guarded { stream.send(ListenFrame.make(ListenFrame.bye, ByteArray(0))) }
            finish("closed")
        }
    }

    /** 在 queue 上调 */
    private fun finish(why: String) {
        if (done) return
        done = true
        timer?.cancel(false)
        beat?.cancel(false)
        stream.onClose = null
        // 刚交给连接的（ACK、BYE）先发出去再断：关得太快服务器收不到
        val s = stream
        queue.after(0.2) { s.close() }
        val close = events.close
        events = Events()
        close(why)
    }

    companion object {
        /** push_listen 没说、说的不在 PING_RANGE 里时隔多久说一声（秒，服务器的 LISTEN_PING） */
        const val PING_DEFAULT = 240L
        val PING_RANGE = 10L..3600L

        const val PONG_WAIT = 20.0
        const val ANSWER_WAIT = 25.0
    }
}
