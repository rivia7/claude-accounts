package com.cca.remote.model

import com.cca.remote.kit.Attachment
import com.cca.remote.kit.Note
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.hex
import com.cca.remote.kit.nowEpoch
import com.cca.remote.kit.random
import com.cca.remote.ui.Texts
import kotlinx.coroutines.CoroutineDispatcher
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/**
 * 演示模式（ios/App/Model/Demo.swift 的 DemoBackend）：两台模拟的电脑、四个会话（一个只看、一个无响应、一个不在线），配对照样走一遍
 * （配上的是假的），不联网、不碰密钥库；接入是演示的终端（DemoLink）。账号的状态照 iPhone 的演示数据（DemoAccounts），启动器（A7）以后补上。
 * main 是界面的线程（演示的终端在它上面一段一段地放输出）
 */
class DemoBackend(main: CoroutineDispatcher) : Backend {
    private val started = nowEpoch()
    private val all = ArrayList<Peer>()
    private val scope = CoroutineScope(SupervisorJob() + main)

    /** 点了「结束会话」结束了的：不再列 */
    private val ended = HashSet<String>()

    /** 远程管理改过的（A7） */
    private val tweaks = DemoTweaks()

    init {
        val server = ServerRef.of("https://demo.example.com", emptyList()) ?: error("演示的服务器地址")
        val now = nowEpoch()
        all += Peer("a1".repeat(16), "SHA256:demo-studio", "工作室的 Mac mini", now - 86400 * 9, server, "示例 Team")
        all += Peer("b2".repeat(16), "SHA256:demo-laptop", "MacBook Air", now - 86400 * 2, server, "示例 Team")
    }

    override val isDemo: Boolean get() = true

    override var deviceName: String = ""

    @Synchronized
    override fun peers(): List<Peer> = all.toList()

    override fun list(): List<PeerListing> {
        Thread.sleep(350)
        val t = started
        return peers().map { p ->
            val sessions =
                when (p.pid.take(2)) {
                    "a1" -> listOf(
                        // 照模板远程启动的（这台手机结束得了）
                        RemoteSession(
                            "1".repeat(32),
                            SessionInfo(p.name, "claude", "工作", "~/srv/api", t - 2 * 3600 - 640, false, aid(1), canEnd = true, topic = "看部署脚本为什么失败"),
                            online = true,
                            viewers = 0,
                        ),
                        RemoteSession(
                            "2".repeat(32),
                            SessionInfo(p.name, "codex", "个人", "~/notes", t - 25 * 60, true, aid(2), topic = "整理这周的读书笔记"),
                            online = true,
                            viewers = 1,
                        ),
                        // 电脑连着服务器，这个会话的宿主却没有回应（终端里被挂起了）：「无响应」，接不上
                        RemoteSession(
                            "5".repeat(32),
                            SessionInfo(p.name, "claude", "备用", "~/Projects/docs", t - 50 * 60, false, aid(3)),
                            online = true,
                            viewers = 0,
                            busy = true,
                        ),
                    )
                    "b2" -> listOf(
                        RemoteSession(
                            "3".repeat(32),
                            SessionInfo(p.name, "claude", "账号 2", "~/Projects/site", t - 86400 - 3600, false, aid(4), topic = "修复登录超时"),
                            online = false,
                            viewers = 0,
                        ),
                    )
                    else -> emptyList()
                }
            val listed = synchronized(this) { sessions.filter { it.sid !in ended } }
            val status = synchronized(this) { DemoAccounts.status(p.pid, p.name, nowEpoch(), tweaks) }
            PeerListing(p, gone = false, sessions = listed, failure = null, status = status, statusServed = true)
        }
    }

    override fun pair(invite: PairInvite, progress: (PairStep) -> Unit): Peer {
        progress(PairStep.Deriving)
        Thread.sleep(600)
        progress(PairStep.Asking)
        Thread.sleep(500)
        progress(PairStep.Confirming)
        Thread.sleep(400)
        val p = Peer(random(16).hex, "SHA256:demo", Texts.nonEmpty(invite.machine) ?: "演示的电脑", nowEpoch(), invite.server, invite.team)
        synchronized(this) { all += p }
        return p
    }

    @Synchronized
    override fun unpair(peer: Peer): Boolean {
        all.removeAll { it.pid == peer.pid }
        return true
    }

    override fun fingerprint(server: ServerRef): String = "SHA256:demo"

    override fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink {
        val sid = session.sid
        return DemoLink(session, readOnly || session.info.viewOnly, scope).also { l ->
            l.ended = { synchronized(this) { ended += sid } }
        }
    }

    companion object {
        /** 第 n 个演示账号的摘要 */
        fun aid(n: Int): String = DemoAccounts.aid(n)
    }
}

/**
 * 演示的终端（iPhone 的 DemoLink）：一段预先写好的输出（一点一点放出来），之后是一个提示符，敲的字回显，回车后答一句“这是演示”。
 * 「新建会话」起的会话刚起来的样子（开场白）跟远程启动一起做（A7）
 */
class DemoLink(
    private val session: RemoteSession,
    private val readOnly: Boolean,
    private val scope: CoroutineScope,
) : TerminalLink {
    override var onOutput: (ByteArray) -> Unit = {}
    override var onSize: (Int, Int) -> Unit = { _, _ -> }
    override var onState: (Attachment.State) -> Unit = {}
    override var onExit: (Int) -> Unit = {}
    override var onNote: (Note) -> Unit = {}
    private val line = StringBuilder()
    private var closed = false
    private var opened = false

    /** 结束了（点了「结束会话」）：演示的那一头不再列它 */
    var ended: () -> Unit = {}

    override fun start() {
        onState(Attachment.State.Connecting)
        scope.launch {
            delay(500)
            if (closed) return@launch
            if (!session.attachable) {
                onState(Attachment.State.Closed("nohost"))
                return@launch
            }
            opened = true
            onState(Attachment.State.Open)
            for ((ms, text) in script(session)) {
                delay(ms)
                if (closed) return@launch
                say(text)
            }
        }
    }

    private fun say(s: String) = onOutput(s.toByteArray(Charsets.UTF_8))

    override fun nudge() {}

    override fun input(data: ByteArray): Boolean {
        if (!opened || closed || readOnly) return false
        val text = String(plain(data), Charsets.UTF_8)
        var i = 0
        while (i < text.length) {
            val cp = text.codePointAt(i)
            i += Character.charCount(cp)
            when {
                // 换行（按键条上的「换行」、实体键盘的 Shift+回车）：另起一行接着打，不发出去（和三个工具一样）
                cp == '\n'.code -> {
                    line.append(' ')
                    say("\r\n  ")
                }
                cp == '\r'.code -> {
                    // Swift 里 \r\n 是一个字：一起算一次回车
                    if (i < text.length && text[i] == '\n') i++
                    val said = line.toString().trim()
                    line.setLength(0)
                    say(
                        if (said.isEmpty()) {
                            PROMPT
                        } else {
                            "\r\n\r\n  " + DIM + "（演示）在真实的会话中，这句话会发送给电脑上的 " + (Texts.cliProduct(session.info.tool) ?: "程序") + "。" +
                                OFF + "\r\n" + PROMPT
                        },
                    )
                }
                cp == 0x7f || cp == 0x08 -> if (line.isNotEmpty()) {
                    val last = line.codePointBefore(line.length)
                    line.setLength(line.length - Character.charCount(last))
                    say("\b \b")
                }
                cp >= 0x20 -> {
                    line.appendCodePoint(cp)
                    say(String(Character.toChars(cp)))
                }
            }
        }
        return true
    }

    override fun resize(cols: Int, rows: Int) {}

    override fun fill(on: Boolean) {}

    override fun detach() {
        if (closed) return
        closed = true
        onState(Attachment.State.Closed("detached"))
    }

    /** 结束会话：和真的一样，里面的程序收到 SIGHUP 退出（128 + 1），一会儿以后连接关上 */
    override fun end(): Boolean {
        if (!opened || closed || readOnly || !session.info.canEnd) return false
        scope.launch {
            delay(400)
            if (closed) return@launch
            closed = true
            say("\r\n")
            ended()
            onExit(129)
            onState(Attachment.State.Closed("ended"))
        }
        return true
    }

    companion object {
        private val ESC = Char(0x1b).toString()
        private val DIM = ESC + "[2m"
        private val OFF = ESC + "[0m"
        private val GREEN = ESC + "[32m"
        private val VIOLET = ESC + "[38;5;141m"
        private val BOLD = ESC + "[1m"
        private val PROMPT = "\r\n" + VIOLET + "›" + OFF + " "

        /** 预先写好的那一段（等多久、放什么），和 iPhone 的一字不差 */
        fun script(s: RemoteSession): List<Pair<Long, String>> {
            val tool = Texts.cliProduct(s.info.tool) ?: "会话"
            return listOf(
                80L to ESC + "[2J" + ESC + "[H" + DIM + "演示：这是示意画面，不是真实的会话。输入的内容只在这台手机上显示，不会发送到任何地方。" + OFF + "\r\n\r\n",
                250L to VIOLET + BOLD + "● " + tool + OFF + "  " + DIM + s.info.cwd + OFF + "\r\n\r\n",
                300L to VIOLET + "›" + OFF + " 把 api 的单元测试跑一遍，挂了的修好\r\n\r\n",
                500L to "  先跑一遍看看现在的情况。\r\n\r\n",
                350L to "  " + GREEN + "⏺" + OFF + " " + BOLD + "Bash" + OFF + "(npm test)\r\n",
                600L to "    " + DIM + "⎿  Tests: 2 failed, 46 passed, 48 total" + OFF + "\r\n\r\n",
                500L to "  两个挂的都在 " + BOLD + "src/date.ts" + OFF + "：时区换算少算了夏令时。改一下：\r\n\r\n",
                400L to "  " + GREEN + "⏺" + OFF + " " + BOLD + "Update" + OFF + "(src/date.ts)\r\n",
                300L to "    " + DIM + "⎿  改了 1 处，加了 3 行、删了 1 行" + OFF + "\r\n\r\n",
                500L to "  " + GREEN + "⏺" + OFF + " " + BOLD + "Bash" + OFF + "(npm test)\r\n",
                700L to "    " + DIM + "⎿  Tests: 48 passed, 48 total" + OFF + "\r\n\r\n",
                300L to "  全部通过了。\r\n",
                200L to if (s.info.viewOnly) "\r\n" + DIM + "（只看：电脑只允许查看这个会话）" + OFF + "\r\n" else PROMPT,
            )
        }

        /** 按键条、「快捷键」发来的转义序列（Esc、Shift+Tab、方向键、Alt 加字……）演示里不理，不把后半截当成字显示出来 */
        fun plain(data: ByteArray): ByteArray {
            val out = java.io.ByteArrayOutputStream()
            var i = 0
            while (i < data.size) {
                if (data[i] != 0x1b.toByte()) {
                    out.write(data[i].toInt())
                    i++
                    continue
                }
                i++
                if (i >= data.size) break
                if (data[i] == 0x5b.toByte()) {
                    // CSI：到 0x40–0x7e 的那一个为止
                    i++
                    while (i < data.size && (data[i].toInt() and 0xff) !in 0x40..0x7e) i++
                    i++
                } else {
                    // SS3（ESC O 再一个）、Alt 加一个字
                    i += if (data[i] == 0x4f.toByte()) 2 else 1
                }
            }
            return out.toByteArray()
        }
    }
}
