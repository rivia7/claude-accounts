package com.cca.remote.model

import com.cca.remote.kit.Attachment
import com.cca.remote.kit.ImagePaste
import com.cca.remote.kit.Note
import com.cca.remote.kit.Peer
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.Review
import com.cca.remote.kit.ReviewDecision
import com.cca.remote.ui.Texts
import com.cca.remote.ui.reviewDecided
import com.cca.remote.ui.reviewRestarted
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch

/** 接着的一个会话（kit 的 Attachment 或者演示的那种）：事件在主线程上出来（ios/App/Model/Backend.swift 的 TerminalLink） */
interface TerminalLink {
    var onOutput: (ByteArray) -> Unit

    /** 会话现在的大小（新的宿主说的；演示的不说） */
    var onSize: (Int, Int) -> Unit

    /** 回放的一段：会话照这么大（列、行）时写的输出（新的宿主说的，Attachment.onPast；演示的不说） */
    var onPast: ((Int, Int, ByteArray) -> Unit)?

    var onState: (Attachment.State) -> Unit

    var onExit: (Int) -> Unit

    /** 会话推来的通知（演示的没有）：TerminalSession 交给 Notifier 弹成这台手机的通知 */
    var onNote: (Note) -> Unit

    /** 会话的内容简介（新的宿主接上时说一次、变了再说，Attachment.onTopic；演示的不说：照说明里的） */
    var onTopic: (String) -> Unit

    fun start()

    fun nudge()

    fun input(data: ByteArray): Boolean

    fun resize(cols: Int, rows: Int)

    /** 全屏显示：会话照这块屏幕排（Attachment.fill；演示的不管） */
    fun fill(on: Boolean)

    fun detach()

    /** 结束会话（只给 SessionInfo.canEnd 的会话用）。回：送出去了没有；结束了照会话自己退出那样来 onExit、Closed("ended") */
    fun end(): Boolean

    /** 宿主说贴来的图片贴没贴上（PASTED） */
    var onPasted: (ImagePaste) -> Unit

    /** 贴一张图片（PNG、JPEG、GIF、WebP 的原样字节）：送出去了是 null（结果经 onPasted 来），没送出去的回原因 */
    fun pasteImage(data: ByteArray): ImagePaste?

    /** 接着、直接连着那台电脑（局域网直连，Attachment.direct），不经服务器中转；演示的总是 false */
    val direct: Boolean

    /**
     * 并行评审（宿主说的 REVIEW，接上时说一次、变了再说，Attachment.onReview）：等着定交不交的意见（Codex、Antigravity 的会话）、谁在评（开着评审的
     * 会话）；null 是没开、没有了。演示的那个 Codex 会话一接上就有一份
     */
    var onReview: (Review?) -> Unit

    /** 定显示着的那几条交不交（REVIEW_SET，Attachment.decideReview）：done 在主线程上回宿主回的结果；演示的过一会儿说定下了 */
    fun decideReview(send: Boolean, ids: List<Long>, done: (ReviewDecision) -> Unit)

    /** 评审从头开始（REVIEW_SET 的 anew，Attachment.restartReview）：done 在主线程上回宿主回的结果；演示的过一会儿说好了 */
    fun restartReview(done: (ReviewDecision) -> Unit)
}

/** kit 的 Attachment 当 TerminalLink 用（Swift 里是 extension Attachment: TerminalLink） */
class AttachmentLink(private val a: Attachment) : TerminalLink {
    override var onOutput: (ByteArray) -> Unit
        get() = a.onOutput
        set(v) {
            a.onOutput = v
        }

    override var onSize: (Int, Int) -> Unit
        get() = a.onSize
        set(v) {
            a.onSize = v
        }

    override var onPast: ((Int, Int, ByteArray) -> Unit)?
        get() = a.onPast
        set(v) {
            a.onPast = v
        }

    override var onState: (Attachment.State) -> Unit
        get() = a.onState
        set(v) {
            a.onState = v
        }

    override var onExit: (Int) -> Unit
        get() = a.onExit
        set(v) {
            a.onExit = v
        }

    override var onNote: (Note) -> Unit
        get() = a.onNote
        set(v) {
            a.onNote = v
        }

    override var onTopic: (String) -> Unit
        get() = a.onTopic
        set(v) {
            a.onTopic = v
        }

    override fun start() = a.start()

    override fun nudge() = a.nudge()

    override fun input(data: ByteArray): Boolean = a.input(data)

    override fun resize(cols: Int, rows: Int) = a.resize(cols, rows)

    override fun fill(on: Boolean) = a.fill(on)

    override fun detach() = a.detach()

    override fun end(): Boolean = a.end()

    override var onPasted: (ImagePaste) -> Unit
        get() = a.onPasted
        set(v) {
            a.onPasted = v
        }

    override fun pasteImage(data: ByteArray): ImagePaste? = a.pasteImage(data)

    override val direct: Boolean get() = a.direct

    override var onReview: (Review?) -> Unit
        get() = a.onReview
        set(v) {
            a.onReview = v
        }

    override fun decideReview(send: Boolean, ids: List<Long>, done: (ReviewDecision) -> Unit) = a.decideReview(send, ids, done)

    override fun restartReview(done: (ReviewDecision) -> Unit) = a.restartReview(done)
}

/** 终端那一页看的：接着的会话（列表里新查到的说明换上）、连接的状态、退出码、会话的内容简介 */
data class TermUi(
    val session: RemoteSession,
    val state: Attachment.State = Attachment.State.Connecting,
    /** 接着、直接连着那台电脑（局域网直连）：终端的菜单里说一句 */
    val direct: Boolean = false,
    val exitCode: Int? = null,
    /** 宿主说的内容简介（TOPIC：接上时说一次、变了再说）；还没说过（旧版的宿主、正在接）是 null */
    val hostTopic: String? = null,
    /** 回到前台以后的几秒（nudge）：挂起时断了的这会儿正重新接上 */
    val resuming: Boolean = false,
    /** 点了「结束会话」、送出去了：结束时不说退出码（是这台手机让它结束的） */
    val ending: Boolean = false,
    /**
     * 并行评审（宿主说的 REVIEW，接上时有就说、变了再说；只看的也收得到）：等着定交不交的意见（Review.pending：Codex、Antigravity 的会话）、
     * 谁在评（Review.by：开着评审的会话）；没开、没有、还没说是 null。每次接上时先清掉（断着的时候别处定过了的话宿主不再说），宿主那时还有的接着就说
     */
    val review: Review? = null,
    /** 点了「交给 …」「不交」「评审从头开始」、等宿主回话（那两个按钮先灰着） */
    val reviewDeciding: Boolean = false,
    /** 定了以后宿主回的那一句（ReviewStrip 在那一排说，过 REVIEW_SAID_MS 收起） */
    val reviewSaid: String? = null,
) {
    val isOpen: Boolean get() = state == Attachment.State.Open

    val isClosed: Boolean get() = state is Attachment.State.Closed

    /**
     * 会话的内容简介（终端上面那一行，三种工具一样：Claude Code 的终端标题、Codex 起的标题、Antigravity 的会话标题，cca 整理过的）：
     * 宿主接着时说的为准，变了马上跟着换；旧版的宿主不说，用列表里查到的说明里的（看着终端时不再查列表，晚一点）。空的是没有
     */
    val topic: String get() = hostTopic ?: session.info.topic

    /** 回到前台以后几秒里正在重新接上：终端上面不说断了（很快接上的话画面照旧、宿主重放，看不出断过；这几秒还没接上才说） */
    val quietlyReconnecting: Boolean
        get() = resuming && (state == Attachment.State.Retrying || state == Attachment.State.Connecting)
}

/**
 * 一个开着的终端（iPhone 的 TerminalSession）：哪个会话、连接的状态、会话的内容简介。画面（ui/TermView.kt）只管画，这里只管字节进出：
 * 头一次知道了这块屏幕排几列几行（sized）才接入，之后是改大小。都在主线程上调
 */
class TerminalSession(
    private val backend: Backend,
    val peer: Peer,
    session: RemoteSession,
    val readOnly: Boolean,
    private val scope: CoroutineScope,
    /** 刚远程启动的会话：头一次接入时服务器上可能还没有它（Attachment 的 fresh）；重新接入时不算 */
    private var fresh: Boolean = false,
    /** 打了字时记下这块屏幕的大小（下次远程启动照它起）；结束会话时在后台接的那一个不记 */
    private val grid: TerminalGrid? = null,
    /** 会话推来的通知交给它弹（结束会话时在后台接的那一个不弹） */
    private val notes: Notifier? = null,
) {
    private val mutable = MutableStateFlow(TermUi(session))
    val ui: StateFlow<TermUi> = mutable.asStateFlow()

    private var link: TerminalLink? = null
    private val pending = ArrayList<Pair<ByteArray, Pair<Int, Int>?>>()
    private var pendingBytes = 0

    /**
     * 终端的字节交给谁（画面接上以后设）：第二个参数不是 null 的是回放的一段，会话照这么大（列、行）时写的（Attachment.onPast：终端先排成
     * 这么大再画）。接上之前来的照先后攒着（一共最多 1 MiB）
     */
    var sink: ((ByteArray, Pair<Int, Int>?) -> Unit)? = null
        set(v) {
            field = v
            if (v != null && pending.isNotEmpty()) {
                val all = pending.toList()
                pending.clear()
                pendingBytes = 0
                for ((b, at) in all) v(b, at)
            }
        }

    /** 会话现在的大小（新的宿主说的：列、行）：null 是没说，会话照这台手机的窗口排 */
    var hostSize: Pair<Int, Int>? = null
        private set

    /** 宿主说了会话的大小交给谁（画面接上以后设） */
    var sizeSink: ((Int, Int) -> Unit)? = null

    /** 显示着它的画面（ui/TermView）：菜单里的「快捷键」、TestDriver 经它按键 */
    var surface: Any? = null

    /** 画面接键盘（TermView 设）：平板分栏里换成正在用的那一格、列表里点了已经显示着的那一个时（AppModel.show）；只看的只拿焦点 */
    var keyboard: (() -> Unit)? = null

    /** 显示着它的画面接键盘 */
    fun showKeyboard() {
        keyboard?.invoke()
    }

    /** 接上过（断了又接上时先把终端复位；换了一个画面时要宿主重放一遍） */
    var everOpen = false
        private set

    /** 叫会话照这块屏幕排（全屏显示着：AppModel.syncFill） */
    private var filling = false

    /** 这块屏幕排得下的（列、行）：画面量好告诉的（sized、reconnect） */
    private var screen: Pair<Int, Int>? = null

    /**
     * App 断开了它（close：返回、菜单里的「断开」）：之后画面再排版也不再接上。返回的动画里终端还在屏幕上，键盘收起来、大小一变就会
     * 再排一次：不挡住的话又接上一条没人管的连接，服务器上一直算着这台手机（列表上「另有 1 处接入」）
     */
    private var dropped = false
    private var resumeJob: Job? = null

    /** App 在后台待久了断开的（park）：回到前台时（nudge）照这块屏幕重新接上 */
    private var parked = false

    val session: RemoteSession get() = ui.value.session
    val state: Attachment.State get() = ui.value.state
    val isOpen: Boolean get() = ui.value.isOpen
    val isClosed: Boolean get() = ui.value.isClosed

    /** 点了「结束会话」、送出去了 */
    val ending: Boolean get() = ui.value.ending

    /** 这台手机结束得了这个会话（能操作的配对，远程启动的、终端里起的都算：宿主在会话的说明里说的；旧版的宿主不说） */
    val canEnd: Boolean get() = !readOnly && session.info.canEnd

    /**
     * 按键送得到会话里的程序：能操作、接着。送不到的时候（只看的、正在接、断了在重新连接、结束了）按 Ctrl+C 是关掉这个终端
     * （onCtrlC，和 Mac App、iPhone、cca remote attach 一样：docs/dev/remote.md「Ctrl+C 退出」）；送得到的照常送给程序
     */
    val keysReach: Boolean get() = !readOnly && isOpen

    /** 按键送不到程序时按了 Ctrl+C：关掉这个终端（AppModel 设：closeTerminal） */
    var onCtrlC: (() -> Unit)? = null

    /** 能贴图片：能操作、宿主说收图片（里面的程序认图片：SessionInfo.canImage）、接着 */
    val canPasteImage: Boolean get() = !readOnly && session.info.canImage && isOpen

    /** 贴图片的结果（AppModel.pasted）：这一头没送出去的原因、宿主回的贴没贴上 */
    var onPasted: ((ImagePaste) -> Unit)? = null

    /**
     * 贴一张图片（剪贴板里的、拖进来的：TermView 给，PNG、JPEG、GIF、WebP 的原样字节）：经会话的通道送给宿主，宿主存下来、把路径
     * 当成粘贴敲给里面的程序。没送出去的（不收图片、断着、太大、不是图片）马上说原因
     */
    fun pasteImage(data: ByteArray) {
        val l = link
        val refused = when {
            readOnly || !session.info.canImage -> ImagePaste.Tool
            l != null && isOpen -> l.pasteImage(data)
            else -> ImagePaste.Offline
        }
        refused?.let { onPasted?.invoke(it) }
    }

    /** 能定评审的意见交不交：能操作、接着，宿主列出了是哪几条（只看的只看得到那一句，没有按钮） */
    val canDecideReview: Boolean get() = !readOnly && isOpen && ui.value.review?.pending == true && !ui.value.review?.ids.isNullOrEmpty()

    /** 能让评审从头开始（终端菜单里的「评审从头开始」）：能操作、接着，宿主说了谁在评（开着评审，三种工具的会话都有） */
    val canRestartReview: Boolean get() = !readOnly && isOpen && ui.value.review?.by != null

    private var reviewSaidJob: Job? = null

    /**
     * 点了「交给 …」「不交」（send：交）：定的是显示着的那几条（Review.ids），交的等会话的模型接着做时带去。等宿主回话时按钮灰着，回了在那一排说一句
     * （Texts.reviewDecided），过几秒收起；定下了的宿主接着说没有了（REVIEW 是空的），那一排就没了
     */
    fun decideReview(send: Boolean) {
        val r = ui.value.review ?: return
        val l = link ?: return
        if (!canDecideReview || ui.value.reviewDeciding) return
        mutable.update { it.copy(reviewDeciding = true) }
        l.decideReview(send, r.ids) answered@{ d ->
            mutable.update { it.copy(reviewDeciding = false) }
            // 等着的时候断了（也算没有回应）：上面那一句说着断了，不再说评审
            if (d == ReviewDecision.Off && !isOpen) return@answered
            val said = Texts.reviewDecided(d, send, r.to) ?: return@answered
            sayReview(said)
        }
    }

    /** 点了终端菜单里的「评审从头开始」：评审的那个对话不接着了，下一轮起一个新的。和定交不交一样等宿主回话，回了在终端上面那一排说一句（Texts.reviewRestarted） */
    fun restartReview() {
        val l = link ?: return
        if (!canRestartReview || ui.value.reviewDeciding) return
        mutable.update { it.copy(reviewDeciding = true) }
        l.restartReview answered@{ d ->
            mutable.update { it.copy(reviewDeciding = false) }
            if (d == ReviewDecision.Off && !isOpen) return@answered
            val said = Texts.reviewRestarted(d) ?: return@answered
            sayReview(said)
        }
    }

    /** 宿主回的那一句：终端上面那一排说 REVIEW_SAID_MS */
    private fun sayReview(said: String) {
        mutable.update { it.copy(reviewSaid = said) }
        reviewSaidJob?.cancel()
        reviewSaidJob = scope.launch {
            delay(REVIEW_SAID_MS)
            mutable.update { it.copy(reviewSaid = null) }
        }
    }

    /** 列表里新查到的这个会话的说明（同一个会话）：换上 */
    fun adopt(s: RemoteSession) {
        if (s.sid != session.sid || s == session) return
        mutable.update { it.copy(session = s) }
    }

    /** 结束会话：宿主照关掉它的终端那样结束里面的程序，之后和会话自己退出一样（退出码、连接关上） */
    fun end() {
        val l = link ?: return
        if (!canEnd || !isOpen || !l.end()) return
        mutable.update { it.copy(ending = true) }
    }

    /** 全屏显示着它：叫会话照这块屏幕排（还没接上的，接上时说）。只看的不叫（宿主不理） */
    fun fill(on: Boolean) {
        val want = on && !readOnly
        if (want == filling) return
        filling = want
        link?.fill(want)
    }

    /** 画面排好版、知道了这块屏幕放得下几列几行：头一次是接入，之后是改大小 */
    fun sized(cols: Int, rows: Int) {
        screen = cols to rows
        link?.let {
            it.resize(cols, rows)
            return
        }
        if (isClosed || dropped) return
        val l = backend.link(peer, session, cols, rows, readOnly, fresh)
        // 换掉了的那一条（重新接入、关掉以后）再来的事件不算数
        l.onOutput = { b -> if (link === l) output(b) }
        l.onSize = { c, r -> if (link === l) hostSized(c, r) }
        l.onPast = { c, r, b -> if (link === l) output(b, c to r) }
        l.onState = { s -> if (link === l) changed(s) }
        l.onExit = { c -> if (link === l) mutable.update { it.copy(exitCode = c) } }
        l.onNote = { n -> if (link === l) noted(n) }
        l.onTopic = { t -> if (link === l) mutable.update { it.copy(hostTopic = t) } }
        l.onPasted = { r -> if (link === l) onPasted?.invoke(r) }
        l.onReview = { r -> if (link === l) mutable.update { it.copy(review = r) } }
        link = l
        if (filling) l.fill(true)
        l.start()
    }

    /**
     * 断了又接上（自己接上的、点了「重新接入」的）：宿主照新接入的补上模式、重放最近的输出。先让终端回到刚打开的样子——CAN（断的时候
     * 可能正写到一条序列的半中间）、RIS（整个复位）——不然重放的叠在原来的画面上（网页端、iPhone 也这样）
     */
    private fun changed(s: Attachment.State) {
        val open = s == Attachment.State.Open
        if (open) {
            if (everOpen) output(byteArrayOf(0x18, 0x1b, 0x63))
            everOpen = true
        }
        val direct = open && link?.direct == true
        // 等着定的意见照这一次接上以后宿主说的（接上的消息排在宿主说的前面）
        mutable.update { it.copy(state = s, direct = direct, review = if (open) null else it.review) }
    }

    private fun hostSized(c: Int, r: Int) {
        hostSize = c to r
        sizeSink?.invoke(c, r)
    }

    private fun output(b: ByteArray, at: Pair<Int, Int>? = null) {
        val s = sink
        if (s != null) {
            s(b, at)
        } else if (pendingBytes < 1 shl 20) {
            pending.add(b to at)
            pendingBytes += b.size
        }
    }

    /** 敲的键、终端回答的查询、滚轮：只看的不发 */
    fun send(b: ByteArray) {
        if (readOnly) return
        link?.input(b)
        // 打了字：新的宿主照这台手机的窗口排会话，下次远程启动就照这个大小起
        screen?.let { grid?.remember(it.first, it.second) }
    }

    /**
     * 会话推来一条通知（宿主转来的 NOTIFY，或者会话里的程序写的 OSC 777 / 9）：弹成这台手机的通知（Notifier）。别人共享来的不弹：
     * 守规矩的宿主本来就不推给它们，这里是不靠那台陌生的机器守规矩
     */
    fun noted(n: Note) {
        if (peer.share != null) return
        notes?.post(n, this)
    }

    /** 会话里的程序自己写的通知（OSC 777 / 9，终端的页面认出来的） */
    fun noted(title: String, body: String) = noted(Note(title = title, body = body))

    /** App 到了后台（AppModel.setForeground(false)）：在后台时断了、正在重新接的也不说断了；回到前台以后 nudge 再给几秒 */
    fun asleep() {
        resumeJob?.cancel()
        mutable.update { it.copy(resuming = true) }
    }

    /**
     * App 在后台待了一阵（AppModel.setForeground；iPhone 上这时系统挂起 App、收走连接）：断开（会话在电脑上照常运行），这个终端留着，
     * 回到前台时 nudge 照这块屏幕重新接上、宿主重放。推送的前台服务让进程在后台一直活着：不断开的话，看不见的终端一直收着输出、费流量；
     * 断开以后会话里的通知经直推来（这个会话还算开着：「已关闭的会话也推送」关着时也推它）
     */
    fun park() {
        val l = link ?: return
        if (dropped || isClosed) return
        parked = true
        link = null
        l.detach()
    }

    /** App 回到前台：还接着的照旧，挂起时断了的马上重新接上（Attachment.nudge），后台待久了断开的（park）重新接上；接上之前的几秒不说断了 */
    fun nudge() {
        if (parked) {
            parked = false
            screen?.let { (c, r) -> reconnect(c, r) }
        } else {
            link?.nudge()
        }
        mutable.update { it.copy(resuming = true) }
        resumeJob?.cancel()
        resumeJob = scope.launch {
            delay(RESUME_GRACE_MS)
            mutable.update { it.copy(resuming = false) }
        }
    }

    /** 重新接入（断了、没接上以后，用户点的；换了一个画面要宿主重放的）。App 已经断开了的不接，见 dropped */
    fun reconnect(cols: Int, rows: Int) {
        if (dropped) return
        link?.detach()
        link = null
        fresh = false
        mutable.update { it.copy(state = Attachment.State.Connecting, exitCode = null, ending = false) }
        sized(cols, rows)
    }

    /** 断开（会话在电脑上照常运行）：这个终端不再接（dropped） */
    fun close() {
        dropped = true
        parked = false
        resumeJob?.cancel()
        link?.detach()
        link = null
    }

    companion object {
        /** 回到前台以后这么久里正在重新接上的不说断了（Attachment.nudge 看连接还活不活着要 3 秒，接上一般一两秒） */
        const val RESUME_GRACE_MS = 5_000L

        /** 定了评审的意见以后那一句说多久（iPhone 的 reviewSaidFor） */
        const val REVIEW_SAID_MS = 4_000L
    }
}
