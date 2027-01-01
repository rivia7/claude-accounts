package com.cca.remote

import com.cca.remote.kit.Attachment
import com.cca.remote.kit.HostLauncher
import com.cca.remote.kit.ImagePaste
import com.cca.remote.kit.LaunchAccount
import com.cca.remote.kit.LaunchResult
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ManageResult
import com.cca.remote.kit.Note
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.ProjectsResult
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.RenameResult
import com.cca.remote.kit.Review
import com.cca.remote.kit.ReviewDecision
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.ScheduleReply
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.ShareReply
import com.cca.remote.kit.SwarmReply
import com.cca.remote.model.Backend
import com.cca.remote.model.TermUi
import com.cca.remote.model.TerminalLink
import com.cca.remote.model.TerminalSession
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/** 记下 TerminalSession 对它做了什么的接入（宿主那头的事由测试自己调 onState、onOutput……） */
internal class FakeLink(val cols: Int, val rows: Int, val readOnly: Boolean, val fresh: Boolean) : TerminalLink {
    override var onOutput: (ByteArray) -> Unit = {}
    override var onSize: (Int, Int) -> Unit = { _, _ -> }
    override var onPast: ((Int, Int, ByteArray) -> Unit)? = null
    override var onState: (Attachment.State) -> Unit = {}
    override var onExit: (Int) -> Unit = {}
    override var onNote: (Note) -> Unit = {}
    override var onTopic: (String) -> Unit = {}
    override var direct = false
    val calls = ArrayList<String>()
    val sent = ByteArrayOutputStream()

    override fun start() {
        calls += "start"
    }

    override fun nudge() {
        calls += "nudge"
    }

    override fun input(data: ByteArray): Boolean {
        sent.write(data)
        return true
    }

    override fun resize(cols: Int, rows: Int) {
        calls += "resize $cols $rows"
    }

    override fun fill(on: Boolean) {
        calls += "fill $on"
    }

    override fun detach() {
        calls += "detach"
    }

    override fun end(): Boolean {
        calls += "end"
        return true
    }

    override var onPasted: (ImagePaste) -> Unit = {}

    /** 送出去了的图片（和 kit 的 Attachment 一样先查一遍：太大的、认不出的不送，回原因） */
    val images = ArrayList<ByteArray>()

    override fun pasteImage(data: ByteArray): ImagePaste? {
        ImagePaste.check(data)?.let { return it }
        images += data
        return null
    }

    override var onReview: (Review?) -> Unit = {}

    /** 送出去了的定交不交（交不交、哪几条、回话交给谁）：宿主的回话由测试调 */
    val reviewAsks = ArrayList<Triple<Boolean, List<Long>, (ReviewDecision) -> Unit>>()

    override fun decideReview(send: Boolean, ids: List<Long>, done: (ReviewDecision) -> Unit) {
        reviewAsks += Triple(send, ids, done)
    }

    /** 送出去了的「评审从头开始」（回话交给谁）：宿主的回话由测试调 */
    val restartAsks = ArrayList<(ReviewDecision) -> Unit>()

    override fun restartReview(done: (ReviewDecision) -> Unit) {
        restartAsks += done
    }
}

/** 只会接入的后端：接入的都是 FakeLink，记在 made 里 */
internal class Links : Backend {
    val made = ArrayList<FakeLink>()
    override val isDemo = false
    override var deviceName = "我的 Android 手机"

    override fun peers(): List<Peer> = emptyList()

    override fun list(): List<PeerListing> = emptyList()

    override fun pair(invite: PairInvite, progress: (PairStep) -> Unit): Peer = throw AssertionError("没配对")

    override fun unpair(peer: Peer) = true

    override fun fingerprint(server: ServerRef): String? = null

    override fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink =
        FakeLink(cols, rows, readOnly, fresh).also { made += it }

    override fun launch(
        peer: Peer,
        launcher: HostLauncher,
        template: LaunchTemplate,
        account: LaunchAccount?,
        dir: String?,
        cols: Int,
        rows: Int,
        line: String?,
        review: Boolean,
        grant: String?,
    ): LaunchResult = throw AssertionError("没远程启动")

    override fun projects(peer: Peer, launcher: HostLauncher): ProjectsResult = throw AssertionError("没问能选哪些项目")

    override fun resume(peer: Peer, launcher: HostLauncher, session: String, account: String?, cols: Int, rows: Int, review: Boolean, grant: String?): LaunchResult =
        throw AssertionError("没续接会话")

    override fun manage(peer: Peer, launcher: HostLauncher, op: ManageOp): ManageResult = throw AssertionError("没远程管理")

    override fun swarm(peer: Peer, launcher: HostLauncher, op: ManageOp): SwarmReply = throw AssertionError("没要看板")

    override fun sharing(peer: Peer, launcher: HostLauncher, op: ManageOp): ShareReply = throw AssertionError("没共享")

    override fun schedule(peer: Peer, launcher: HostLauncher, ask: ScheduleAsk): ScheduleReply = throw AssertionError("没安排定时任务")

    override fun rename(peer: Peer, session: RemoteSession, alias: String): RenameResult = throw AssertionError("没起别名")
}

/** TerminalSession：头一次排好版才接入、之后是改大小；断了又接上时先复位终端；App 断开了的不再接；只看的什么都不发 */
class TerminalSessionTest {
    private val server = ServerRef.of("https://example.com", emptyList()) ?: throw AssertionError("服务器")
    private val peer = Peer("p".repeat(32), "SHA256:x", "工作室的 Mac", 0.0, server, "示例 Team")
    private val scope = CoroutineScope(Dispatchers.Unconfined)

    private fun session(canEnd: Boolean = false, viewers: Int = 0, image: Boolean = false) =
        RemoteSession("ab".repeat(16), SessionInfo("m", "claude", "工作", "~/srv/api", 0.0, false, canEnd = canEnd, canImage = image), true, viewers)

    private val png = byteArrayOf(0x89.toByte(), 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0)

    /**
     * 贴图片：会话收图片、接着时交给接入（宿主说的结果经 onPasted 来）；还没接上、程序不收、只看的马上说原因，不送；太大的、认不出的接入那一头
     * 先查（kit 的 Attachment.pasteImage），也马上说
     */
    @Test
    fun pastingImages() {
        val b = Links()
        val said = ArrayList<ImagePaste>()
        val t = TerminalSession(b, peer, session(image = true), false, scope)
        t.onPasted = { said += it }
        assertFalse(t.canPasteImage)
        t.pasteImage(png)
        assertEquals("还没接上", listOf(ImagePaste.Offline), said)
        t.sized(80, 24)
        val l = b.made.single()
        l.onState(Attachment.State.Open)
        assertTrue(t.canPasteImage)
        t.pasteImage(png)
        assertEquals(1, l.images.size)
        assertEquals("送出去了：等宿主说", 1, said.size)
        l.onPasted(ImagePaste.Pasted)
        t.pasteImage(ByteArray(ImagePaste.max + 1))
        t.pasteImage("not an image".toByteArray())
        assertEquals(listOf(ImagePaste.Offline, ImagePaste.Pasted, ImagePaste.Big, ImagePaste.Kind), said)
        assertEquals(1, l.images.size)
        // 程序不收图片的、只看的：不送
        for (other in listOf(TerminalSession(b, peer, session(), false, scope), TerminalSession(b, peer, session(image = true), true, scope))) {
            val got = ArrayList<ImagePaste>()
            other.onPasted = { got += it }
            other.sized(80, 24)
            b.made.last().onState(Attachment.State.Open)
            assertFalse(other.canPasteImage)
            other.pasteImage(png)
            assertEquals(listOf(ImagePaste.Tool), got)
            assertTrue(b.made.last().images.isEmpty())
        }
    }

    /**
     * 并行评审等着定的意见（终端上面那一排）：宿主说了才有，每次接上时先清掉；能操作、接着的才定得了，定的是显示着的那几条，等回话时不再送；
     * 回了说一句（和 cca remote review 一样）；等着时断了的不说；只看的看得到、定不了
     */
    @Test
    fun reviewDecisions() {
        val b = Links()
        val t = TerminalSession(b, peer, session(), false, scope)
        t.sized(80, 24)
        val l = b.made.single()
        val waiting = Review.of("ChatGPT", 3, listOf(Review.Item(3, "改了登录"), Review.Item(5, "第二条")))
        l.onState(Attachment.State.Open)
        assertEquals(null, t.ui.value.review)
        assertFalse(t.canDecideReview)
        l.onReview(waiting)
        assertEquals(waiting, t.ui.value.review)
        assertTrue(t.canDecideReview)
        t.decideReview(true)
        t.decideReview(false)
        assertEquals("等回话时不再送", 1, l.reviewAsks.size)
        assertEquals(true to listOf(3L, 5L), l.reviewAsks[0].first to l.reviewAsks[0].second)
        assertTrue(t.ui.value.reviewDeciding)
        l.reviewAsks[0].third(ReviewDecision.Ok)
        assertFalse(t.ui.value.reviewDeciding)
        assertEquals("评审的意见定了交给 ChatGPT：它还在做就接着带去，停着就随下一句话带去", t.ui.value.reviewSaid)
        l.onReview(null)
        assertFalse(t.canDecideReview)
        // 断了又接上：先清掉，宿主那时还有的接着说
        l.onReview(waiting)
        l.onState(Attachment.State.Retrying)
        assertEquals("断着的时候还显示着", waiting, t.ui.value.review)
        assertFalse(t.canDecideReview)
        l.onState(Attachment.State.Open)
        assertEquals(null, t.ui.value.review)
        l.onReview(waiting)
        t.decideReview(false)
        l.reviewAsks[1].third(ReviewDecision.Stale)
        assertEquals("说的那几条已经不在等了（别处定过了，或者评审换了一轮）", t.ui.value.reviewSaid)
        t.decideReview(false)
        l.reviewAsks[2].third(ReviewDecision.Ok)
        assertEquals("评审的意见定了不交给 ChatGPT", t.ui.value.reviewSaid)
        // 等着的时候断了：不说评审（上面说着断了）
        val t2 = TerminalSession(b, peer, session(), false, scope)
        t2.sized(80, 24)
        val l2 = b.made.last()
        l2.onState(Attachment.State.Open)
        l2.onReview(waiting)
        t2.decideReview(true)
        l2.onState(Attachment.State.Retrying)
        l2.reviewAsks.single().third(ReviewDecision.Off)
        assertEquals(null, t2.ui.value.reviewSaid)
        assertFalse(t2.ui.value.reviewDeciding)
        // 只看的
        val v = TerminalSession(b, peer, session(), true, scope)
        v.sized(80, 24)
        val lv = b.made.last()
        lv.onState(Attachment.State.Open)
        lv.onReview(waiting)
        assertEquals(waiting, v.ui.value.review)
        assertFalse(v.canDecideReview)
        v.decideReview(true)
        assertTrue(lv.reviewAsks.isEmpty())
    }

    /**
     * 评审从头开始（终端菜单里的那一项）：宿主说了谁在评（开着评审）才有，没有等着定的意见也有（那一排没有）；旧版的宿主不说谁在评，没有这一项；
     * 能操作、接着的才送，等回话时不再送；回了在那一排说一句（和 cca remote review … new 一样）；只看的没有
     */
    @Test
    fun reviewRestarts() {
        val b = Links()
        val t = TerminalSession(b, peer, session(), false, scope)
        t.sized(80, 24)
        val l = b.made.single()
        l.onState(Attachment.State.Open)
        assertFalse(t.canRestartReview)
        l.onReview(Review.of("ChatGPT", 2, listOf(Review.Item(3, "改了登录"))))
        assertTrue("旧版的宿主只说等着定的：只能定交不交", t.canDecideReview)
        assertFalse(t.canRestartReview)
        val idle = Review.of("Claude", 0, emptyList(), by = "ChatGPT")
        l.onReview(idle)
        assertEquals(idle, t.ui.value.review)
        assertFalse("没有等着定的：那一排没有按钮", t.canDecideReview)
        assertTrue(t.canRestartReview)
        t.restartReview()
        t.restartReview()
        assertEquals("等回话时不再送", 1, l.restartAsks.size)
        assertTrue(t.ui.value.reviewDeciding)
        l.restartAsks[0](ReviewDecision.Ok)
        assertFalse(t.ui.value.reviewDeciding)
        assertEquals("评审从头开始：下一轮评审起一个新的对话，先给它看这个会话到现在的记录和它以前提过的几条", t.ui.value.reviewSaid)
        t.restartReview()
        l.restartAsks[1](ReviewDecision.Off)
        assertEquals("评审没有回应：这个会话的并行评审可能刚关掉了", t.ui.value.reviewSaid)
        assertTrue("没送过定交不交", l.reviewAsks.isEmpty())
        // 只看的
        val v = TerminalSession(b, peer, session(), true, scope)
        v.sized(80, 24)
        val lv = b.made.last()
        lv.onState(Attachment.State.Open)
        lv.onReview(idle)
        assertFalse(v.canRestartReview)
        v.restartReview()
        assertTrue(lv.restartAsks.isEmpty())
    }

    /** 按键送不送得到会话里的程序（送不到时 Ctrl+C 是关掉终端）：能操作、接着的才送得到 */
    @Test
    fun keysReachOnlyAnOpenControllingTerminal() {
        val b = Links()
        val t = TerminalSession(b, peer, session(), false, scope)
        assertFalse("还没接上", t.keysReach)
        t.sized(80, 24)
        val l = b.made.single()
        l.onState(Attachment.State.Open)
        assertTrue(t.keysReach)
        l.onExit(0)
        l.onState(Attachment.State.Closed("ended"))
        assertFalse("结束了", t.keysReach)
        val v = TerminalSession(b, peer, session(), true, scope)
        v.sized(80, 24)
        b.made.last().onState(Attachment.State.Open)
        assertFalse("只看的", v.keysReach)
    }

    @Test
    fun firstLayoutAttachesThenResizes() {
        val b = Links()
        val t = TerminalSession(b, peer, session(), readOnly = false, scope = scope, fresh = true)
        assertTrue("排好版之前不接", b.made.isEmpty())
        t.sized(57, 30)
        val l = b.made.single()
        assertEquals(listOf<Any>(57, 30, false, true), listOf<Any>(l.cols, l.rows, l.readOnly, l.fresh))
        t.sized(80, 24)
        assertEquals(listOf("start", "resize 80 24"), l.calls)
        assertEquals(1, b.made.size)
    }

    @Test
    fun outputWaitsForTheScreen() {
        val b = Links()
        val t = TerminalSession(b, peer, session(), false, scope)
        t.sized(80, 24)
        val l = b.made.single()
        l.onState(Attachment.State.Open)
        l.onOutput("ab".toByteArray())
        l.onOutput("cd".toByteArray())
        val got = ByteArrayOutputStream()
        t.sink = { b, _ -> got.write(b) }
        assertEquals("abcd", got.toString())
        l.onOutput("e".toByteArray())
        assertEquals("abcde", got.toString())
    }

    /** 回放的几段（Attachment.onPast）带着会话当时的大小，和平常的输出照先后交给画面；接上画面以前来的也照先后攒着 */
    @Test
    fun pastPartsKeepTheirSizesInOrder() {
        val b = Links()
        val t = TerminalSession(b, peer, session(), false, scope)
        t.sized(80, 24)
        val l = b.made.single()
        l.onState(Attachment.State.Open)
        l.onPast?.invoke(160, 48, "a".toByteArray())
        l.onOutput("b".toByteArray())
        l.onPast?.invoke(80, 24, "c".toByteArray())
        val got = ArrayList<String>()
        t.sink = { bytes, at -> got += (at?.let { "${it.first}x${it.second}:" } ?: "") + String(bytes) }
        assertEquals(listOf("160x48:a", "b", "80x24:c"), got)
        l.onPast?.invoke(100, 30, "d".toByteArray())
        l.onOutput("e".toByteArray())
        assertEquals(listOf("160x48:a", "b", "80x24:c", "100x30:d", "e"), got)
    }

    /** 终端的菜单里说的「局域网直连」：接着、接入说是直接连着的时候才是；断了、在重新连接时不是 */
    @Test
    fun directOnlyWhileOpen() {
        val b = Links()
        val t = TerminalSession(b, peer, session(), false, scope)
        t.sized(80, 24)
        val l = b.made.single()
        l.direct = true
        assertFalse(t.ui.value.direct)
        l.onState(Attachment.State.Open)
        assertTrue(t.ui.value.direct)
        l.onState(Attachment.State.Retrying)
        assertFalse(t.ui.value.direct)
        l.direct = false
        l.onState(Attachment.State.Open)
        assertFalse("经服务器中转", t.ui.value.direct)
    }

    @Test
    fun reopeningResetsTheTerminalAndOldLinksAreIgnored() {
        val b = Links()
        val t = TerminalSession(b, peer, session(), false, scope, fresh = true)
        val got = ByteArrayOutputStream()
        t.sink = { b, _ -> got.write(b) }
        t.sized(80, 24)
        val first = b.made.single()
        first.onState(Attachment.State.Open)
        first.onState(Attachment.State.Closed("gave_up"))
        t.reconnect(70, 20)
        assertEquals("detach", first.calls.last())
        val second = b.made[1]
        assertEquals(listOf<Any>(70, 20, false), listOf<Any>(second.cols, second.rows, second.fresh))
        assertEquals(Attachment.State.Connecting, t.state)
        // 换掉了的那一条再来的事件不算数
        first.onOutput("old".toByteArray())
        first.onState(Attachment.State.Open)
        assertEquals(Attachment.State.Connecting, t.state)
        second.onState(Attachment.State.Open)
        second.onOutput("new".toByteArray())
        // 接上过的再接上：先 CAN、RIS，宿主重放的不叠在原来的画面上
        assertArrayEquals(byteArrayOf(0x18, 0x1b, 0x63) + "new".toByteArray(), got.toByteArray())
    }

    @Test
    fun closedTerminalsDoNotReattach() {
        val b = Links()
        val t = TerminalSession(b, peer, session(), false, scope)
        t.sized(80, 24)
        t.close()
        assertEquals("detach", b.made.single().calls.last())
        t.sized(60, 20)
        t.reconnect(60, 20)
        assertEquals(1, b.made.size)
    }

    @Test
    fun viewOnlyNeverSends() {
        val b = Links()
        val t = TerminalSession(b, peer, session(canEnd = true), readOnly = true, scope = scope)
        t.fill(true)
        t.sized(80, 24)
        val l = b.made.single()
        l.onState(Attachment.State.Open)
        t.send("x".toByteArray())
        t.end()
        assertFalse(t.canEnd)
        assertEquals(0, l.sent.size())
        assertEquals("只看的不叫照这块屏幕排、不结束", listOf("start"), l.calls)
        assertTrue(l.readOnly)
    }

    @Test
    fun endingAndFilling() {
        val b = Links()
        val t = TerminalSession(b, peer, session(canEnd = true), false, scope)
        t.fill(true) // 还没接上：接上时说
        t.end() // 没接上不结束
        t.sized(80, 24)
        val l = b.made.single()
        assertEquals(listOf("fill true", "start"), l.calls)
        l.onState(Attachment.State.Open)
        t.send("hi".toByteArray())
        assertEquals("hi", l.sent.toString())
        t.end()
        assertTrue(t.ui.value.ending)
        assertEquals("end", l.calls.last())
        l.onExit(129)
        l.onState(Attachment.State.Closed("ended"))
        assertEquals(129, t.ui.value.exitCode)
        assertTrue(t.isClosed)
    }

    /**
     * 终端上面那一行的内容简介（三种工具一样）：宿主接着时说的为准（空的也算：没有），变了跟着换；还没说过（旧版的宿主、正在接）照列表里
     * 查到的说明；换掉了的那一条再来的不算
     */
    @Test
    fun topicsAndNewerListings() {
        val b = Links()
        val listed = RemoteSession("ab".repeat(16), SessionInfo("m", "agy", "工作", "~/srv/api", 0.0, false, topic = "说明里的"), true, 0)
        val t = TerminalSession(b, peer, listed, false, scope)
        assertEquals("说明里的", t.ui.value.topic)
        t.sized(80, 24)
        val l = b.made.single()
        l.onTopic("修 登录 超时")
        assertEquals("修 登录 超时", t.ui.value.topic)
        assertEquals("说明里的", t.ui.value.session.info.topic)
        l.onTopic("")
        assertEquals("宿主说没有：不再用说明里旧了的那一份", "", t.ui.value.topic)
        t.adopt(RemoteSession("ab".repeat(16), SessionInfo("m", "agy", "工作", "~/srv/api", 0.0, false, topic = "列表里新的"), true, 1))
        assertEquals("宿主说的为准", "", t.ui.value.topic)
        // 列表里新查到的同一个会话换上（像能不能结束），别的会话不理
        t.adopt(RemoteSession("cd".repeat(16), SessionInfo("m", "codex", "", "", 0.0, false), true, 0))
        assertEquals("ab".repeat(16), t.session.sid)
        t.adopt(session(canEnd = true, viewers = 2))
        assertTrue(t.session.info.canEnd)
        assertEquals(2, t.session.viewers)
    }

    @Test
    fun quietWhileResuming() {
        val s = session()
        assertTrue(TermUi(s, Attachment.State.Retrying, resuming = true).quietlyReconnecting)
        assertTrue(TermUi(s, Attachment.State.Connecting, resuming = true).quietlyReconnecting)
        assertFalse(TermUi(s, Attachment.State.Retrying).quietlyReconnecting)
        assertFalse(TermUi(s, Attachment.State.Closed("gave_up"), resuming = true).quietlyReconnecting)
    }
}
