package com.cca.remote.model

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

/**
 * 演示模式（ios/App/Model/Demo.swift 的 DemoBackend）：两台模拟的电脑、四个会话（一个只看、一个无响应、一个不在线），配对照样走一遍
 * （配上的是假的），不联网、不碰密钥库。账号的状态（A6）、启动器（A7）、终端里的输出（A4）照 iPhone 的演示数据以后补上
 */
class DemoBackend : Backend {
    private val started = nowEpoch()
    private val all = ArrayList<Peer>()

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
            PeerListing(p, gone = false, sessions = sessions, failure = null, status = null, statusServed = true)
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

    companion object {
        /** 第 n 个演示账号的摘要（和 iPhone 的 DemoAccounts.aid 一样） */
        fun aid(n: Int): String = "c%x".format(n).repeat(16)
    }
}
