package com.cca.remote

import com.cca.remote.kit.Attachment
import com.cca.remote.kit.ImagePaste
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.SessionInfo
import com.cca.remote.model.DemoLink
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.CopyOnWriteArrayList
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import java.util.concurrent.atomic.AtomicInteger

/** 演示的终端（DemoLink，和 iPhone 的一字不差）：放的那一段、敲的回显、结束会话 */
class DemoLinkTest {
    private val e = Char(0x1b).toString()

    private fun session(viewOnly: Boolean = false, canEnd: Boolean = true, online: Boolean = true) =
        RemoteSession("1".repeat(32), SessionInfo("m", "claude", "工作", "~/srv/api", 0.0, viewOnly, canEnd = canEnd), online, 0)

    @Test
    fun keysAreNotTyped() {
        val bytes = (e + "a" + e + "[Z" + "x" + e + "[1;5A" + e + "OA" + "y" + e + "[27u" + e).toByteArray()
        assertEquals("xy", String(DemoLink.plain(bytes)))
    }

    @Test
    fun theScript() {
        val script = DemoLink.script(session())
        assertEquals(listOf(80L, 250L, 300L, 500L, 350L, 600L, 500L, 400L, 300L, 500L, 700L, 300L, 200L), script.map { it.first })
        assertTrue(script[1].second.contains("● Claude Code"))
        assertTrue(script.last().second.endsWith("›" + e + "[0m "))
        assertTrue(DemoLink.script(session(viewOnly = true)).last().second.contains("（只看：电脑只允许查看这个会话）"))
    }

    /** 贴图片：接上以后才收；认得的图片一会儿以后在打的这一行里接上「[Image #1] 」、说贴上了；认不出的马上说；只看的不收 */
    @Test
    fun pastingImages() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val png = byteArrayOf(0x89.toByte(), 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0)
            val l = DemoLink(session(), false, CoroutineScope(main))
            val out = StringBuffer()
            val open = CountDownLatch(1)
            val pasted = CountDownLatch(1)
            l.onOutput = { out.append(String(it)) }
            l.onState = { if (it == Attachment.State.Open) open.countDown() }
            l.onPasted = { if (it == ImagePaste.Pasted) pasted.countDown() }
            assertEquals(ImagePaste.Offline, runBlocking(main) { l.pasteImage(png) })
            runBlocking(main) { l.start() }
            assertTrue(open.await(5, TimeUnit.SECONDS))
            assertEquals(ImagePaste.Kind, runBlocking(main) { l.pasteImage("x".toByteArray()) })
            assertNull(runBlocking(main) { l.pasteImage(png) })
            assertTrue(pasted.await(5, TimeUnit.SECONDS))
            assertTrue(out.toString(), out.contains("[Image #1] "))
            val v = DemoLink(session(viewOnly = true), true, CoroutineScope(main))
            val vOpen = CountDownLatch(1)
            v.onState = { if (it == Attachment.State.Open) vOpen.countDown() }
            runBlocking(main) { v.start() }
            assertTrue(vOpen.await(5, TimeUnit.SECONDS))
            assertEquals(ImagePaste.Tool, runBlocking(main) { v.pasteImage(png) })
        } finally {
            main.close()
        }
    }

    @Test
    fun typingAndEnding() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val l = DemoLink(session(), false, CoroutineScope(main))
            val out = StringBuffer()
            val states = CopyOnWriteArrayList<Attachment.State>()
            val exit = AtomicInteger(-1)
            val open = CountDownLatch(1)
            val closed = CountDownLatch(1)
            val ended = CountDownLatch(1)
            l.onOutput = { out.append(String(it)) }
            l.onState = {
                states += it
                if (it == Attachment.State.Open) open.countDown()
                if (it is Attachment.State.Closed) closed.countDown()
            }
            l.onExit = { exit.set(it) }
            l.ended = { ended.countDown() }
            runBlocking(main) {
                assertFalse("接上之前不收", l.input("x".toByteArray()))
                l.start()
            }
            assertTrue(open.await(5, TimeUnit.SECONDS))
            runBlocking(main) { assertTrue(l.input("hi".toByteArray() + byteArrayOf(0x7f) + "o".toByteArray() + e.toByteArray() + "[A\r\n".toByteArray())) }
            assertTrue(out.toString(), out.contains("hi\b \bo"))
            assertTrue(out.toString(), out.contains("这句话会发送给电脑上的 Claude Code。"))
            runBlocking(main) { assertTrue(l.end()) }
            assertTrue(closed.await(5, TimeUnit.SECONDS))
            assertTrue(ended.await(1, TimeUnit.SECONDS))
            assertEquals(129, exit.get())
            assertEquals(Attachment.State.Closed("ended"), states.last())
            runBlocking(main) { assertFalse("结束了不再收", l.input("x".toByteArray())) }
        } finally {
            main.close()
        }
    }

    @Test
    fun viewOnlyAndOffline() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val view = DemoLink(session(viewOnly = true), true, CoroutineScope(main))
            val off = DemoLink(session(online = false), false, CoroutineScope(main))
            val states = CopyOnWriteArrayList<Attachment.State>()
            val done = CountDownLatch(2)
            view.onState = { if (it == Attachment.State.Open) done.countDown() }
            off.onState = {
                states += it
                if (it is Attachment.State.Closed) done.countDown()
            }
            runBlocking(main) {
                view.start()
                off.start()
            }
            assertTrue(done.await(5, TimeUnit.SECONDS))
            assertEquals(Attachment.State.Closed("nohost"), states.last())
            runBlocking(main) {
                assertFalse(view.input("x".toByteArray()))
                assertFalse(view.end())
            }
        } finally {
            main.close()
        }
    }
}
