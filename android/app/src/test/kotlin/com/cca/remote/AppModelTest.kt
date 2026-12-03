package com.cca.remote

import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.ServerRef
import com.cca.remote.model.AppModel
import com.cca.remote.model.Backend
import com.cca.remote.model.DemoBackend
import com.cca.remote.model.Prefs
import com.cca.remote.model.settled
import kotlinx.coroutines.asCoroutineDispatcher
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.util.concurrent.CountDownLatch
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit

/** AppModel 里配对的几步（界面的线程换成一条普通的线程） */
class AppModelTest {
    private val link = "cca-remote://pair?v=1&u=https%3A%2F%2Fexample.com&p=sha256%2F%2F" + "A".repeat(43) + "%3D" +
        "&c=ABCD-EFGH-JKMN-PQRS&n=box"

    private class MemPrefs : Prefs {
        private val m = HashMap<String, String>()

        override fun get(key: String): String? = m[key]

        override fun set(key: String, value: String?) {
            if (value == null) m.remove(key) else m[key] = value
        }
    }

    /** 配对一直等着电脑确认（像网络慢、电脑上还没点），被中断时记下来 */
    private class Waiting : Backend {
        val asked = CountDownLatch(1)
        val stopped = CountDownLatch(1)

        override val isDemo = false
        override var deviceName = "我的 Android 手机"

        override fun peers(): List<Peer> = emptyList()

        override fun list(): List<PeerListing> = emptyList()

        override fun pair(invite: PairInvite, progress: (PairStep) -> Unit): Peer {
            progress(PairStep.Asking)
            asked.countDown()
            try {
                Thread.sleep(60_000)
            } catch (e: InterruptedException) {
                stopped.countDown()
                throw e
            }
            throw AssertionError("取消了还在配")
        }

        override fun unpair(peer: Peer) = true

        override fun fingerprint(server: ServerRef): String? = null
    }

    /** 点了「取消」：阻塞着等电脑的那条线程被中断（kit 的 pair 照没配成的收尾，不再存配对），页面回到没在配对 */
    @Test
    fun cancellingStopsTheWaitingPair() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val b = Waiting()
            val model = AppModel(MemPrefs(), { b }, "我的 Android 手机", main)
            val inv = PairInvite.parse(link) ?: throw AssertionError("链接认不出来")
            runBlocking(main) { model.pair(inv) }
            assertTrue("开始配对", b.asked.await(5, TimeUnit.SECONDS))
            runBlocking(main) { model.cancelPairing() }
            assertTrue("取消以后还在等电脑", b.stopped.await(5, TimeUnit.SECONDS))
            Thread.sleep(200)
            assertNull(model.state.value.pairing)
            assertTrue(model.state.value.peers.isEmpty())
        } finally {
            main.close()
        }
    }

    /** 演示的数据，当成真的（拖完的先后写进设置） */
    private class Listed : Backend by DemoBackend() {
        override val isDemo = false
    }

    /** 拖完的那一组对上现在的列表（拖的时候又查了一次）：没了的去掉，新来的照它现在的位置插回去 */
    @Test
    fun settlingADrag() {
        assertEquals(listOf("b", "a", "c"), settled(listOf("b", "a", "c"), listOf("a", "b", "c")))
        assertEquals(listOf("a", "c"), settled(listOf("b", "a", "c"), listOf("a", "c")))
        assertEquals(listOf("d", "b", "a", "c"), settled(listOf("b", "a", "c"), listOf("d", "a", "b", "c")))
        assertEquals(listOf("b", "a", "c", "d"), settled(listOf("b", "a", "c"), listOf("a", "b", "c", "d")))
        assertEquals(listOf("d", "c", "a"), settled(listOf("b", "c", "a"), listOf("d", "a", "c")))
        assertEquals(emptyList<String>(), settled(listOf("a"), emptyList()))
    }

    /** 拖完记下来，重开 App 还是这个先后；没挪动的不记；演示模式的只在这一次里，不写进设置 */
    @Test
    fun movedSessionsAreKept() {
        val main = Executors.newSingleThreadExecutor().asCoroutineDispatcher()
        try {
            val prefs = MemPrefs()
            val model = AppModel(prefs, { Listed() }, "我的 Android 手机", main)
            runBlocking(main) { model.fetch() }
            val s = model.state.value
            val l = s.listings.getValue(s.peers.first().pid)
            val ids = s.sessions(l).map { it.sid }
            assertEquals(3, ids.size)
            runBlocking(main) { model.moveSessions(l, ids) }
            assertNull("没挪动的不记", prefs.get("sessionOrder"))
            val next = listOf(ids[1], ids[0], ids[2])
            runBlocking(main) { model.moveSessions(l, next) }
            assertEquals(next, model.state.value.sessions(l).map { it.sid })
            val again = AppModel(prefs, { Listed() }, "我的 Android 手机", main)
            runBlocking(main) { again.fetch() }
            assertEquals(next, again.state.value.sessions(l).map { it.sid })

            val demoPrefs = MemPrefs()
            val demo = AppModel(demoPrefs, { Listed() }, "我的 Android 手机", main)
            runBlocking(main) {
                demo.enterDemo()
                demo.fetch()
            }
            val d = demo.state.value
            val dl = d.listings.getValue(d.peers.first().pid)
            val dn = d.sessions(dl).map { it.sid }.reversed()
            runBlocking(main) { demo.moveSessions(dl, dn) }
            assertEquals(dn, demo.state.value.sessions(dl).map { it.sid })
            assertNull("演示的不写进设置", demoPrefs.get("sessionOrder"))
        } finally {
            main.close()
        }
    }
}
