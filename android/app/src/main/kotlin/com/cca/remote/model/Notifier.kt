package com.cca.remote.model

import com.cca.remote.kit.Note
import com.cca.remote.kit.NoteCard
import com.cca.remote.kit.NoteSound
import com.cca.remote.kit.PushedNote
import com.cca.remote.kit.monotonic
import com.cca.remote.kit.nowEpoch
import com.cca.remote.kit.plainLine
import com.cca.remote.ui.Texts
import java.time.ZoneId
import java.util.WeakHashMap

/** 一条要弹的通知：字、响哪一声、点了回到哪里（NoteSink 再做成系统的通知） */
data class NoteShown(
    /** 宿主给的编号（旧版的宿主、会话里的程序自己写的没有，是空的）：系统的通知照它认，同一条只留一个 */
    val id: String,
    val title: String,
    val subtitle: String,
    val body: String,
    val sound: NoteSound,
    /** 哪个配对 */
    val peer: String,
    /** 哪个会话（点了接入它）；额度的通知是空的 */
    val sid: String,
    /** 这个终端是只看接的：点了照样只看 */
    val readOnly: Boolean,
    /** 额度的通知：哪个账号（点了打开它的那一页）；会话里的是 null */
    val account: String? = null,
)

/** 通知弹到哪里：App 里是系统的通知栏（SystemNotes），单元测试里记下来 */
fun interface NoteSink {
    fun show(n: NoteShown)
}

/**
 * 会话里的通知弹成这台手机的通知，点它回到那个会话的终端（iPhone 的 Notifier）。两条路来：
 * - 接着的会话推来的（宿主转来的 NOTIFY：会话里的钩子，cca 自己带的「做完了 / 在等你」、`cca remote notify`；或者会话里的程序自己写的
 *   OSC 777 / OSC 9）：post
 * - 直推（Pusher：App 在后台一直连着 Team 的服务器收的；iPhone 是推送服务和通知扩展）：pushed。额度的通知只经这条路来，点它打开那个账号的那一页
 * 同一条两条路都来了（App 开着、接着那个会话时）：照宿主给的编号（Note.id）只弹一次，先到的那一份算数。字的规矩和 Mac App 的
 * RemoteNotifier 一样（kit 的 NoteCard）：标题、正文清理过、限长度；来自哪台机器写在副标题的开头（App 自己写的，对方改不了）；
 * 一个终端几秒钟最多一条（kit 已经限过一次流：这里再守一道）。通知里没有终端的其它内容；响的是 App 里带着的那两声（NoteSound）。
 * 和 Mac 不一样的一处（iPhone 也这样）：App 在前台、正开着这个终端时也弹——手机放在一边等它做完时正要它响。都在主线程上调
 */
class Notifier(private val sink: NoteSink, private val clock: () -> Double = { monotonic() }) {
    /** 各个终端上一条的时间（终端没了跟着没了） */
    private val last = WeakHashMap<Any, Double>()

    /** 弹过的通知的编号（宿主给的）和什么时候：同一条经另一条路又来了不再弹 */
    private val shown = HashMap<String, Double>()

    /** 调试版的 TestDriver：弹出去的每一条也交给它（照样弹） */
    var spy: ((NoteShown) -> Unit)? = null

    /** 这个终端（key）离上一条够久了：记下这一次 */
    fun allow(key: Any, now: Double = clock()): Boolean {
        val t = last[key]
        if (t != null && now - t < GAP) return false
        last[key] = now
        return true
    }

    /** 这个编号的通知还没弹过：记下（以后再来就不弹）。没有编号的（旧版的宿主、会话里的程序自己写的）总是弹 */
    fun firstTime(id: String, now: Double = clock()): Boolean {
        if (id.isEmpty()) return true
        shown.entries.removeAll { now - it.value >= REMEMBER }
        if (id in shown) return false
        shown[id] = now
        return true
    }

    /** 接着的会话推来的一条（NOTIFY，或者会话里的程序写的 OSC 777 / 9） */
    fun post(n: Note, t: TerminalSession) {
        val machine = Texts.nonEmpty(t.session.info.machine) ?: t.peer.name
        val what = Texts.nonEmpty(plainLine(n.subtitle, NoteCard.titleMax)) ?: Texts.sessionName(t.session)
        val card = NoteCard.of(n.title, n.body, machine, what) ?: return
        if (!allow(t) || !firstTime(n.id)) return
        show(NoteShown(n.id, card.title, card.subtitle, card.body, card.sound, t.peer.pid, t.session.sid, t.readOnly))
    }

    /**
     * 直推收到的一条（解开了的）：会话里说的点了接入那个会话，额度的、触发 SafeGuard 的点了打开那个账号的那一页（字照这台手机的时区写：NoteCard）。
     * 弹了回 true；这一条经接着的会话已经弹过了、什么字都没有的回 false
     */
    fun pushed(p: PushedNote, now: Double = nowEpoch(), zone: ZoneId = ZoneId.systemDefault()): Boolean {
        val card = NoteCard.of(p, now, zone) ?: return false
        if (!firstTime(p.id)) return false
        show(NoteShown(p.id, card.title, card.subtitle, card.body, card.sound, p.pid, p.sid, false, p.account))
        return true
    }

    private fun show(n: NoteShown) {
        sink.show(n)
        spy?.invoke(n)
    }

    companion object {
        /** 同一个终端两条之间至少隔这么久（秒，和 iPhone、Mac App 一样） */
        const val GAP = 3.0

        /** 编号记多久（秒）：直推一般几秒内就到；服务器替睡着的手机攒着的，过了这么久再到的也不至于和接着的那份撞上 */
        const val REMEMBER = 600.0
    }
}
