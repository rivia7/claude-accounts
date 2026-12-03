package com.cca.remote.kit

import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.io.ByteArrayOutputStream
import java.io.DataInputStream
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.Base64
import java.util.concurrent.LinkedBlockingQueue
import java.util.concurrent.TimeUnit
import javax.crypto.spec.SecretKeySpec

/**
 * Listen.kt 对着一个假的服务器（本机的端口）：开场白和证明（照 server/README.md「直推」另算一遍，不用 kit 的 Mac）、拆开到的帧、
 * 不认识的和样子不对的不理、回执一帧最多 32 个、PING 没回音算断了、几种关掉的原因。和真的服务器的端到端在 tests/android_kit.rs
 */
class ListenTest {
    private val tid = "0123456789abcdef0123456789abcdef"
    private val tkey = ByteArray(32) { it.toByte() }

    private fun proof(msg: String): String {
        val m = javax.crypto.Mac.getInstance("HmacSHA256")
        m.init(SecretKeySpec(tkey, "HmacSHA256"))
        return Base64.getUrlEncoder().withoutPadding().encodeToString(m.doFinal(msg.toByteArray()))
    }

    private fun frame(kind: Int, payload: String): ByteArray {
        val b = payload.toByteArray()
        return byteArrayOf(kind.toByte(), (b.size shr 8).toByte(), b.size.toByte()) + b
    }

    /** 假服务器那头的一条连接 */
    private class Far(private val sock: Socket) : AutoCloseable {
        private val input = DataInputStream(sock.getInputStream())

        init {
            sock.soTimeout = 10_000
        }

        /** 一行（不带换行） */
        fun line(): String {
            val b = ByteArrayOutputStream()
            while (true) {
                val c = input.read()
                if (c < 0 || c == '\n'.code) break
                b.write(c)
            }
            return b.toString(Charsets.UTF_8)
        }

        /** 一帧：类型、内容；读到头是 null */
        fun frame(): Pair<Int, ByteArray>? {
            val kind = input.read()
            if (kind < 0) return null
            val payload = ByteArray(input.readUnsignedShort())
            input.readFully(payload)
            return kind to payload
        }

        fun send(b: ByteArray) {
            sock.getOutputStream().apply {
                write(b)
                flush()
            }
        }

        override fun close() = sock.close()
    }

    /** 连到 port 的一条，事件一件一行记在 got 里 */
    private fun listener(port: Int, got: LinkedBlockingQueue<String>, ping: Double = 60.0, pongWait: Double = 20.0) = Listener(
        "127.0.0.1", port, tid, tkey, ping, SerialQueue("listen-test"),
        Listener.Events(
            open = { got.put("open $it") },
            note = { got.put("note ${it.pid} ${it.id} ${it.age}") },
            close = { got.put("close $it") },
        ),
        pongWait = pongWait,
    )

    private fun next(got: LinkedBlockingQueue<String>): String? = got.poll(10, TimeUnit.SECONDS)

    /** 连上来，查开场白里的证明，回 OK（另带上 after 一起发） */
    private fun accept(srv: ServerSocket, after: ByteArray = ByteArray(0)): Far {
        val far = Far(srv.accept())
        val parts = far.line().split(" ")
        assertEquals(listOf("CCA-RELAY/1", "listen", tid), parts.take(3))
        val cn = parts[3]
        assertEquals(proof("clisten$tid$cn"), parts[4])
        assertEquals(5, parts.size)
        far.send("CCA-RELAY/1 OK ${proof("s$tid$cn")}\n".toByteArray() + after)
        return far
    }

    private fun server() = ServerSocket(0, 4, InetAddress.getLoopbackAddress())

    @Test
    fun notesAcksAndBye() {
        server().use { srv ->
            val got = LinkedBlockingQueue<String>()
            val l = listener(srv.localPort, got)
            l.start()
            // OK 和 LISTEN 一起到，LISTEN 拆在帧头中间
            val hello = frame(ListenFrame.listen, """{"v":1,"queued":2}""")
            val far = accept(srv, hello.copyOfRange(0, 2))
            Thread.sleep(100)
            far.send(hello.copyOfRange(2, hello.size))
            assertEquals("open 2", next(got))
            val pid = "ab".repeat(16)
            fun note(p: String, id: String, age: String = "7") =
                frame(ListenFrame.note, """{"pid":"$p","id":"$id","note":{"v":1,"n":"x","c":"y"},"age":$age}""")
            // 不认识的帧、样子不对的（配对编号、通知编号不对，note 不是对象）不理
            far.send(
                frame(0x7f, "?") + note("AB".repeat(16), "0123456789abcdef") + note(pid, "0123") +
                    frame(ListenFrame.note, """{"pid":"$pid","id":"0123456789abcdef","note":"x","age":1}""") +
                    note(pid, "0123456789abcdef") + note(pid, "fedcba9876543210", "-3"),
            )
            assertEquals("note $pid 0123456789abcdef 7", next(got))
            assertEquals("note $pid fedcba9876543210 0", next(got))
            // 回执：一帧最多 32 个，样子不对的编号不带
            l.ack((0 until 40).map { "%016x".format(it) } + "not-an-id")
            val sizes = (0 until 2).map {
                val (kind, payload) = far.frame()!!
                assertEquals(ListenFrame.ack, kind)
                (parsed(payload)!!["ids"] as List<*>).size
            }
            assertEquals(listOf(32, 8), sizes)
            // 不收了：说 BYE、断开
            l.close()
            assertEquals("close closed", next(got))
            assertEquals(ListenFrame.bye, far.frame()?.first)
            assertNull(far.frame())
            far.close()
        }
    }

    @Test
    fun silentServerIsLost() {
        server().use { srv ->
            val got = LinkedBlockingQueue<String>()
            val l = listener(srv.localPort, got, ping = 0.3, pongWait = 1.0)
            l.start()
            val far = accept(srv)
            // 头一声回了 PONG：还连着
            val (kind, payload) = far.frame()!!
            assertEquals(ListenFrame.ping, kind)
            far.send(byteArrayOf(ListenFrame.pong.toByte(), 0, payload.size.toByte()) + payload)
            assertEquals(ListenFrame.ping, far.frame()?.first)
            // 往后不回：算断了
            assertEquals("close lost", next(got))
            assertNull(got.poll(500, TimeUnit.MILLISECONDS))
            far.close()
        }
    }

    @Test
    fun refusedAndWrongAnswers() {
        server().use { srv ->
            for ((answer, why) in listOf("CCA-RELAY/1 ERR ticket" to "ticket", "CCA-RELAY/1 OK AAAA" to "error")) {
                val got = LinkedBlockingQueue<String>()
                listener(srv.localPort, got).start()
                Far(srv.accept()).use { far ->
                    far.line()
                    far.send("$answer\n".toByteArray())
                    assertEquals("close $why", next(got))
                }
            }
        }
    }

    @Test
    fun droppedConnections() {
        server().use { srv ->
            // 还没回话就断了：连不上
            var got = LinkedBlockingQueue<String>()
            listener(srv.localPort, got).start()
            Far(srv.accept()).use { it.line() }
            assertEquals("close unreachable", next(got))
            // 进来以后断了
            got = LinkedBlockingQueue()
            listener(srv.localPort, got).start()
            accept(srv, frame(ListenFrame.listen, """{"v":1,"queued":0}""")).close()
            assertEquals("open 0", next(got))
            assertEquals("close lost", next(got))
        }
        // 没人在听的端口
        val port = server().use { it.localPort }
        val got = LinkedBlockingQueue<String>()
        listener(port, got).start()
        assertEquals("close unreachable", next(got))
    }
}
