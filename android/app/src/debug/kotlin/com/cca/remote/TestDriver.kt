package com.cca.remote

import android.app.Activity
import androidx.activity.ComponentActivity
import android.content.Context
import android.content.Intent
import android.os.Bundle
import android.util.Log
import com.cca.remote.kit.Attachment
import com.cca.remote.kit.Json
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteClient
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.Shortcuts
import com.cca.remote.kit.jsonObject
import com.cca.remote.kit.nowEpoch
import com.cca.remote.kit.random
import com.cca.remote.kit.utf8
import com.cca.remote.model.AccountLayout
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AccountShelf
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppTab
import com.cca.remote.model.CostScope
import com.cca.remote.model.FileStore
import com.cca.remote.model.PageRoute
import com.cca.remote.model.KeystoreBox
import com.cca.remote.model.PairPhase
import com.cca.remote.model.TerminalSession
import com.cca.remote.ui.KeyBarKeys
import com.cca.remote.ui.TermView
import com.cca.remote.ui.Texts
import com.cca.remote.ui.tap
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import java.io.File
import java.lang.ref.WeakReference
import java.security.KeyStore

/**
 * 只在调试版里（发布版的那一份在 src/release，什么都不做）：android/box.sh 截图、tests/android_kit.rs 的 in_the_emulator 用 am start 带的参数
 * 让 App 自己摆好界面、走一遍（不点界面），结果一行一行打到 logcat（标签 cca-test）：
 * - --es run 记号：先说一句 run 记号，读 logcat 的从这一句往后认（不靠清掉 logcat：有的系统上 logcat -c 时不时清不掉）
 * - --ez demo true：进演示模式；--es screen pair|pair-confirm|pair-done|pair-failed|sorting|sessions|settings|licenses：摆出那一页
 *   （sorting 是会话列表在排序，sessions 是不在排序：都换到底下的「远程会话」）；terminal|terminal-full|terminal-view：（演示模式里）接入第一台电脑的会话，
 *   terminal-full 再全屏显示，terminal-view 接的是只让看的那个，等演示的输出放完 → terminal ready
 * - --es screen accounts|account|account-cost|stats|cost|cost-sessions|sharing（照 iPhone 的 -screen）：换到底下那一页（accounts 是总览，
 *   account 是总览里推进去的一个账号，account-cost 是从折合金额页点进去的那一个，cost-sessions 是折合金额页上点进去的「会话用量」、展开一个）
 *   → screen ready（找不到那个账号是 screen fail no_account）。另带 --es tool 工具、--es plan 套餐、--es team outside|team:名字、
 *   --es layout compact：总览看哪个工具的、只看哪种套餐、按 Team 筛、紧凑的样子；--ez days true：折合金额按天看；--es scope d:设备编号：
 *   只看一台设备；--ei account 第几个（从 0 数，各台电脑的账号接着数）：哪个账号。带了 --es screen 时这几样没写的照默认（上次记下的不算）
 * - --es name 名字：这台手机的名称（配对时告诉电脑）
 * - --es update 版本：当成配对的电脑说了 App 有这个新版本（会话列表上面的提示条、设置的「关于」里的那一行；截图用）
 * - --es pair 链接：直接配对（不问那一句）→ pair ok 配对编号 / pair fail App 说的那句话
 * - --ez list true：（配好以后）查到每台电脑的会话 → list 配对编号 几个 会话编号:on|busy|off,… / list 配对编号 gone / list 配对编号 fail 原因；
 *   一台都没查到是 list fail none
 * - --ez unpair true：取消和第一台电脑的配对 → unpaired 配对编号
 * - --es selftest store：密钥库、封好的密钥文件自己试一遍（Store.kt）→ selftest store ok / selftest store fail 哪一步
 * - --ez order true：第一台电脑的会话现在的先后（拖动排过的）→ order 会话编号,…（等查到，最多五秒；没查到是 order fail none）。
 *   box.sh 的 drag_check 拖完以后不停掉 App、再开一次带它
 * - --ez phase true：（上面的都做完以后）说配对那一页在哪一步 → phase none|choosing|confirm 机器名|working|done 配对编号|failed 那句话。
 *   经链接打开（am start -a android.intent.action.VIEW -d 链接 --es run 记号 --ez phase true）时看清单里的 intent-filter 把它交给了 App
 * - --ez attach true：（配好以后）等会话列出来，接入第一个在线的 → session 会话编号、state connecting|open|retrying|closed 原因（变一次说一次，
 *   接上或者关了为止）。下面几项接上以后照这个先后做（照 iPhone 的 TestDriver，tests/android_kit.rs 的 in_the_emulator）：
 *   - --es type 文字：敲进去（\r 结尾）→ typed
 *   - --ez keys true：点按键条的 Esc、Shift Tab、/、上，「快捷键」菜单里的「选模型」（Claude Code 的 Alt+P），再点「换行」→ keys legacy；
 *     然后敲 kitty（\r 结尾：假的客户端照它开 kitty 键盘协议），等终端开了，点 Esc、Shift Tab、换行再敲一个 \r → keys kitty
 *   - --ez wheel true：等会话开了鼠标上报，当成手指往下拖了三行 → wheel（会话那头收到三格往上的滚轮）
 *   - --ez leave true：先自己查一次列表 → attached viewers 几处（服务器数的接入）；再像按了返回那样退出终端页 → left ok（还留着是
 *     left fail 1）；回到列表以后 App 自己再查到的 → left viewers 几处（不是 0 时后面另说返回后几秒查到的、几秒时没了）。
 *     不带 attach、单独带它（不停掉 App 再开一次）时退出的是开着的那个终端
 * - --ez sizes true：终端照多大排了 → shown 列 行；报给会话的这台手机的窗口大小 → natural 列 行
 */
object TestDriver {
    private const val TAG = "cca-test"
    private val keys = setOf(
        "run", "demo", "screen", "name", "update", "pair", "list", "unpair", "selftest", "order", "phase", "attach", "type", "keys", "wheel", "sizes", "leave",
        "tool", "plan", "team", "layout", "days", "scope", "account",
    )
    private var activity: WeakReference<ComponentActivity>? = null
    private val scope = MainScope()
    private var job: Job? = null

    fun handle(activity: Activity, intent: Intent, model: AppModel): String? {
        val e = intent.extras ?: return null
        if (e.keySet().none { it in keys }) return null
        e.getString("run")?.let { say("run " + it) }
        this.activity = (activity as? ComponentActivity)?.let { WeakReference(it) }
        TermView.sizeSpy = if (e.getBoolean("sizes")) ({ say(it) }) else null
        e.getString("name")?.let { model.setDeviceName(it) }
        if (e.getBoolean("demo")) model.enterDemo()
        val ctx = activity.applicationContext
        job?.cancel()
        job = scope.launch { run(ctx, e, model) }
        return e.getString("screen")?.takeIf { it == "settings" || it == "licenses" }
    }

    private fun say(line: String) {
        Log.i(TAG, line)
    }

    private suspend fun run(ctx: Context, e: Bundle, model: AppModel) {
        e.getString("selftest")?.let { what ->
            val result = if (what == "store") withContext(Dispatchers.IO) { storeTest(ctx) } else "fail unknown"
            say("selftest " + what + " " + result)
        }
        e.getString("update")?.let { model.showAppUpdate(it) }
        e.getString("screen")?.let { pages(model, e) }
        when (val screen = e.getString("screen")) {
            "pair" -> model.startPairing()
            "pair-confirm" -> model.open(demoLink())
            "pair-done" -> model.state.value.peers.firstOrNull()?.let { model.showPairing(PairPhase.Done(it)) }
            "pair-failed" -> model.showPairing(PairPhase.Failed(null, Texts.pairFailure("no_pairing")))
            "sorting" -> {
                model.setTab(AppTab.Sessions)
                model.setSorting(true)
            }
            "sessions" -> {
                model.setTab(AppTab.Sessions)
                model.setSorting(false)
            }
            "accounts", "account", "account-cost", "stats", "cost", "cost-sessions", "sharing" -> accountPage(model, e, screen)
            "terminal", "terminal-full", "terminal-view" -> demoTerminal(model, e.getString("screen") ?: "")
        }
        e.getString("pair")?.let { link ->
            val inv = PairInvite.parse(link) ?: return say("pair fail link")
            model.pair(inv)
            while (true) {
                delay(100)
                when (val p = model.state.value.pairing) {
                    is PairPhase.Done -> say("pair ok " + p.peer.pid)
                    is PairPhase.Failed -> return say("pair fail " + p.message)
                    else -> continue
                }
                break
            }
            model.cancelPairing()
        }
        if (e.getBoolean("list")) list(model)
        if (e.getBoolean("unpair")) {
            val p = model.state.value.peers.firstOrNull() ?: return say("unpair fail none")
            model.unpair(p)
            repeat(100) {
                if (model.state.value.peers.none { it.pid == p.pid }) return say("unpaired " + p.pid)
                delay(100)
            }
            say("unpair fail still")
        }
        if (e.getBoolean("order")) order(model)
        if (e.getBoolean("phase")) say("phase " + phase(model.state.value.pairing))
        if (e.getBoolean("attach")) {
            terminal(e, model)
        } else if (e.getBoolean("leave")) {
            // 单独带着它：开着的那个终端（前一次打开时接上的；tests/android_kit.rs 截完图再带它开一次，不停掉 App）
            val t = model.state.value.terminal ?: return say("left fail no_terminal")
            leave(model, t)
        }
    }

    /**
     * 截图用：总览看哪个工具、只看哪种套餐、按 Team 筛、紧凑的样子，折合金额按周还是按天、看哪台设备（没写的照默认：上次截图记下的不算；
     * 只在调试版里，记在这台模拟器的设置里）
     */
    private fun pages(model: AppModel, e: Bundle) {
        model.setAccountTool(e.getString("tool") ?: "claude")
        model.setAccountPlan(e.getString("plan") ?: "")
        model.setAccountTeam(AccountShelf.TeamPick.of(e.getString("team")))
        model.setAccountLayout(AccountLayout.of(e.getString("layout")))
        model.setCostDays(e.getBoolean("days"))
        model.setCostScope(CostScope.of(e.getString("scope")) ?: CostScope.All)
    }

    /** 截图用：换到底下的那一页（账号的几页），推进去一个账号或者会话用量 */
    private suspend fun accountPage(model: AppModel, e: Bundle, screen: String) {
        // 等列表查回来（演示的数据一下就有）
        for (i in 0 until 50) {
            if (model.state.value.fetchedAt != null) break
            delay(100)
        }
        val tab = when (screen) {
            "accounts", "account" -> AppTab.Overview
            "stats" -> AppTab.Stats
            "cost", "cost-sessions", "account-cost" -> AppTab.Cost
            else -> AppTab.Sharing
        }
        model.setTab(tab)
        model.popToRoot(tab)
        when (screen) {
            "account", "account-cost" -> {
                val s = model.state.value
                val all = s.peers.flatMap { p -> (s.listing(p)?.status?.accounts ?: emptyList()).map { AccountRef(p.pid, it.id) } }
                val ref = all.getOrNull(e.getInt("account", 0)) ?: return say("screen fail no_account")
                model.push(tab, PageRoute.Account(ref, cost = screen == "account-cost"))
            }
            "cost-sessions" -> {
                model.setCostSessionsOpenOne(true)
                model.push(tab, PageRoute.CostSessions)
            }
        }
        say("screen ready")
    }

    /** 截图用（演示模式）：接入第一台电脑的一个会话（terminal-view 是只让看的那个），等演示的输出放完 */
    private suspend fun demoTerminal(model: AppModel, screen: String) {
        val view = screen == "terminal-view"
        var target: Pair<Peer, RemoteSession>? = null
        for (i in 0 until 50) {
            val s = model.state.value
            val p = s.peers.firstOrNull()
            target = p?.let { s.listings[it.pid] }?.sessions?.firstOrNull { it.attachable && it.info.viewOnly == view }?.let { p to it }
            if (target != null) break
            delay(100)
        }
        val (p, s) = target ?: return say("terminal fail no_session")
        model.attach(s, p, readOnly = false)
        if (screen == "terminal-full") model.setTerminalFullScreen(true)
        // 演示的输出一段一段地放，五秒多放完
        delay(6_500)
        say("terminal ready")
    }

    /** --ez attach true 和接上以后的几项（见最上面） */
    private suspend fun terminal(e: Bundle, model: AppModel) {
        var target: Pair<Peer, RemoteSession>? = null
        for (i in 0 until 60) {
            model.fetch()
            val s = model.state.value
            target = s.peers.firstNotNullOfOrNull { p -> s.listings[p.pid]?.sessions?.firstOrNull { it.attachable }?.let { p to it } }
            if (target != null) break
            delay(500)
        }
        val (peer, session) = target ?: return say("attach fail no_session")
        say("session " + session.sid)
        model.attach(session, peer, readOnly = false)
        val t = model.state.value.terminal ?: return say("attach fail no_terminal")
        var last = ""
        for (i in 0 until 300) {
            val now = word(t.state)
            if (now != last) {
                say("state " + now)
                last = now
            }
            if (t.isOpen || t.isClosed) break
            delay(100)
        }
        if (!t.isOpen) return
        e.getString("type")?.let { text ->
            delay(300)
            t.send(utf8(text + "\r"))
            say("typed")
        }
        if (e.getBoolean("keys") && !keys(t)) return
        if (e.getBoolean("wheel")) {
            var rolled = false
            for (i in 0 until 300) {
                if ((t.surface as? TermView)?.fingerDown(3) == true) {
                    rolled = true
                    break
                }
                delay(100)
            }
            say(if (rolled) "wheel" else "wheel fail")
            if (!rolled) return
        }
        if (e.getBoolean("leave")) leave(model, t)
    }

    private fun word(s: Attachment.State): String =
        when (s) {
            Attachment.State.Connecting -> "connecting"
            Attachment.State.Open -> "open"
            Attachment.State.Retrying -> "retrying"
            is Attachment.State.Closed -> "closed " + s.why
        }

    /** 按键条、「快捷键」菜单：照会话里的程序现在要的写法发（宿主那头的终端把收到的回显出来，测试照它对） */
    private suspend fun keys(t: TerminalSession): Boolean {
        val v = t.surface as? TermView
        if (v == null || !v.tapAll("Esc", "Shift Tab", "/", "上") || !v.shortcut("选模型") || !v.tapAll("换行")) {
            say("keys fail no_key")
            return false
        }
        say("keys legacy")
        t.send(utf8("kitty\r"))
        var on = false
        for (i in 0 until 300) {
            delay(100)
            if (v.kittyFlags != 0) {
                on = true
                break
            }
        }
        if (!on) {
            say("keys fail no_kitty")
            return false
        }
        if (!v.tapAll("Esc", "Shift Tab", "换行")) {
            say("keys fail no_key")
            return false
        }
        // 开了 kitty 键盘协议的换行不是 LF：再敲一个回车把这一行交出去（不然留在那头的行缓冲里，后面敲的命令就对不上了）
        t.send(utf8("\r"))
        say("keys kitty")
        return true
    }

    /** 像手指那样依次点按键条上的这几个键（按读屏念的找，没有另给的是键上的字）；有一个找不到回 false */
    private fun TermView.tapAll(vararg names: String): Boolean {
        val bar = listOf(KeyBarKeys.esc, KeyBarKeys.ctrl) + KeyBarKeys.middle + KeyBarKeys.arrows
        for (n in names) tap(bar.firstOrNull { it.name == n } ?: return false)
        return true
    }

    /** 点「快捷键」菜单里的这一项 */
    private fun TermView.shortcut(title: String): Boolean {
        val s = Shortcuts.groups(session.session.info.tool).flatMap { it.items }.firstOrNull { it.title == title } ?: return false
        press(s.key)
        return true
    }

    /** 像手指往下拖了 rows 行（往回看）：会话开了鼠标上报时是滚轮（回 true），没开时不动（回 false） */
    private fun TermView.fingerDown(rows: Int): Boolean {
        if (session.readOnly || !session.isOpen || !mouse || !pageReady) return false
        scrollLines(-rows, width / 2f, height / 2f)
        return true
    }

    /** --ez leave true：返回会话列表就断开（和 iPhone 一样），服务器上这台手机的那一处接入跟着没了 */
    private suspend fun leave(model: AppModel, t: TerminalSession) {
        val sid = t.session.sid

        fun viewers(): String = model.state.value.listings[t.peer.pid]?.sessions?.firstOrNull { it.sid == sid }?.viewers?.toString() ?: "none"
        // 先查一次（别处正在查的话等它查完）：接着时服务器数的接入
        val before = model.state.value.fetchedAt
        for (i in 0 until 50) {
            model.fetch()
            if (model.state.value.fetchedAt != before) break
            delay(200)
        }
        say("attached viewers " + viewers())
        // 像按了返回：经 Activity 的返回分发（终端那一页的 BackHandler 接着）
        val a = activity?.get() ?: return say("left fail no_activity")
        a.onBackPressedDispatcher.onBackPressed()
        for (i in 0 until 100) {
            if (model.state.value.terminal == null) break
            delay(100)
        }
        if (model.state.value.terminal != null) return say("left fail 1")
        say("left ok")
        val left = nowEpoch()
        var first: Pair<String, Double>? = null
        for (i in 0 until 300) {
            val at = model.state.value.fetchedAt
            if (at != null && at > left) {
                first = viewers() to at - left
                break
            }
            delay(100)
        }
        val f = first ?: return say("left viewers fail")
        if (f.first == "0") return say("left viewers 0")
        // 还算着：接着查，看多久以后才没了（失败时一起说出来：是等得不够，还是别的）
        var gone: Double? = null
        for (i in 0 until 40) {
            delay(250)
            model.fetch()
            if (viewers() == "0") {
                gone = nowEpoch() - left
                break
            }
        }
        say(
            "left viewers " + f.first + "（返回后 " + "%.2f".format(f.second) + " 秒查到；" +
                (gone?.let { "%.2f".format(it) + " 秒时没了" } ?: "10 秒内一直在") + "）",
        )
    }

    private fun phase(p: PairPhase?): String =
        when (p) {
            null -> "none"
            PairPhase.Choosing -> "choosing"
            is PairPhase.Confirm -> "confirm " + p.invite.machine
            is PairPhase.Working -> "working"
            is PairPhase.Done -> "done " + p.peer.pid
            is PairPhase.Failed -> "failed " + p.message
        }

    /** 等每台配对的电脑都查到（最多一分钟），一台一行 */
    private suspend fun list(model: AppModel) {
        repeat(120) {
            model.fetch()
            val s = model.state.value
            if (s.peers.isNotEmpty() && s.peers.all { s.listings.containsKey(it.pid) }) {
                for (p in s.peers) say("list " + p.pid + " " + describe(s.listings.getValue(p.pid)))
                return
            }
            delay(500)
        }
        say("list fail none")
    }

    /** 第一台电脑的会话照现在的先后（拖动排过的） */
    private suspend fun order(model: AppModel) {
        repeat(50) {
            val s = model.state.value
            val l = s.peers.firstOrNull()?.let { s.listings[it.pid] }
            if (l != null) {
                say("order " + s.sessions(l).joinToString(",") { it.sid })
                return
            }
            delay(100)
        }
        say("order fail none")
    }

    private fun describe(l: PeerListing): String {
        l.failure?.let { return "fail " + it.code }
        if (l.gone) return "gone"
        val rows = l.sessions.joinToString(",") { it.sid + ":" + if (it.attachable) "on" else if (it.busy) "busy" else "off" }
        return (l.sessions.size.toString() + " " + rows).trim()
    }

    /** 确认那一页（经链接打开时）截图用的链接：演示的服务器、随便的指纹和配对码 */
    private fun demoLink(): String {
        fun pct(s: String) = s.toByteArray().joinToString("") { b ->
            val c = b.toInt() and 0xff
            if (c in 0x30..0x39 || c in 0x41..0x5a || c in 0x61..0x7a || c == 0x2d || c == 0x2e || c == 0x5f || c == 0x7e) c.toChar().toString() else "%%%02X".format(c)
        }
        val pin = "sha256//" + "A".repeat(43) + "="
        return "cca-remote://pair?v=1&u=" + pct("https://demo.example.com") + "&p=" + pct(pin) + "&c=ABCD-EFGH-JKMN-PQRS&n=" + pct("工作室的 Mac mini") + "&t=" + pct("示例 Team")
    }

    /**
     * 密钥库和封好的密钥文件（Store.kt）在这台机器上真的用得了：封了能开、换了实例（重新从密钥库取钥匙、从文件读）还能开、文件里两项对调了
     * 开不了、上面的 RemoteClient 重开以后还是同一个身份。用一把单独的钥匙、一个临时目录，试完删掉
     */
    private fun storeTest(ctx: Context): String {
        val alias = "cca.remote.selftest"
        val dir = File(ctx.cacheDir, "selftest")
        dir.deleteRecursively()
        try {
            val idKey = "id https://example.com"
            val pKey = "p " + "ab".repeat(16)
            val secret = random(32)
            FileStore(dir, KeystoreBox(alias)).apply {
                setSecret(idKey, secret)
                setSecret(pKey, random(32))
            }
            val again = FileStore(dir, KeystoreBox(alias))
            if (again.secret(idKey)?.contentEquals(secret) != true) return "fail reopen"
            again.setSecret(pKey, null)
            if (FileStore(dir, KeystoreBox(alias)).secret(pKey) != null) return "fail delete"
            FileStore(dir, KeystoreBox(alias)).setSecret(pKey, random(32))
            val f = File(dir, "secrets.json")
            val m = jsonObject(Json.parse(f.readBytes())) ?: return "fail file"
            f.writeBytes(Json.bytes(mapOf(idKey to m[pKey], pKey to m[idKey])))
            val swapped = FileStore(dir, KeystoreBox(alias))
            if (swapped.secret(idKey) != null || swapped.secret(pKey) != null) return "fail swapped"
            val server = ServerRef.of("https://example.com", emptyList()) ?: return "fail server"
            val ids = File(dir, "client")
            val one = RemoteClient(FileStore(ids, KeystoreBox(alias)), "x").fingerprint(server)
            val two = RemoteClient(FileStore(ids, KeystoreBox(alias)), "x").fingerprint(server)
            if (one == null || one != two) return "fail identity"
            return "ok"
        } catch (e: Exception) {
            return "fail " + e.javaClass.simpleName + " " + e.message
        } finally {
            dir.deleteRecursively()
            try {
                KeyStore.getInstance(KeystoreBox.PROVIDER).apply { load(null) }.deleteEntry(alias)
            } catch (e: Exception) {
                say("selftest cleanup " + e.javaClass.simpleName)
            }
        }
    }
}
