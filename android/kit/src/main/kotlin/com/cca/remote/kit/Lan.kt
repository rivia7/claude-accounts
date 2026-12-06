// 局域网直连（Lan.swift；docs/dev/remote.md「局域网直连」）：会话的说明里有宿主在局域网里的地址（SessionInfo.lan）、这台手机有一块网卡和它在同一个
// 网段里时，接入先直接连过去：不问服务器要票据、没有开场白，连上就握手（和经中转的一样：宿主要证明它有配对的密钥，证明不了的什么都
// 不发给它）。连不上、握手没成（不在同一个网络里、别处同一个网段的地址、电脑的防火墙挡着、这台手机没让 App 访问本地网络）就照旧经
// 服务器，那台电脑一分钟里不再试。和辅助程序 cli/src/cmd/remote/lan.rs 的 near、dial 一样
package com.cca.remote.kit

import java.net.Inet4Address
import java.net.NetworkInterface
import java.util.concurrent.CountDownLatch

object Lan {
    /** 一处地址连上、握完手最多等这么久（秒；辅助程序是连 0.8 秒、握手 1.5 秒） */
    const val wait = 2.5

    /** 直接连没成的那台电脑这么久里不再试（秒；辅助程序的 SKIP_AFTER_MISS） */
    const val skipAfterMiss = 60.0

    /**
     * 算这几种名字开头的网卡（Swift 的 en、bridge、lo）：Wi-Fi（wlan）、有线网卡（eth）、开着热点时连着它的那一块（ap、swlan）、USB 共享网络（rndis）、
     * 本机（lo：测试里宿主在 127.0.0.1 上）。蜂窝（rmnet、ccmni）、VPN（tun、ppp）、Wi-Fi 直连（p2p）这些不算：经它们连不到同一个局域网里的电脑
     */
    val prefixes = listOf("wlan", "eth", "ap", "swlan", "rndis", "lo")

    /** 这台手机的一块 IPv4 网卡：名字、地址、掩码（32 位，放在 Long 里：不带符号） */
    data class Iface(val name: String, val addr: Long, val mask: Long)

    /** 说明里的一个地址：IPv4 地址（32 位，放在 Long 里）、端口 */
    data class Addr(val ip: Long, val port: Int)

    /** 说明里的一个地址（`a.b.c.d:端口`）→ 地址和端口；样子不对的（多了前导的 0、正负号）、端口是 0 的是 null */
    fun parse(s: String): Addr? {
        val parts = s.split(":")
        if (parts.size != 2) return null
        val port = decimal(parts[1], 65535) ?: return null
        if (port == 0) return null
        val quad = parts[0].split(".")
        if (quad.size != 4) return null
        var ip = 0L
        for (q in quad) ip = (ip shl 8) or (decimal(q, 255) ?: return null).toLong()
        return Addr(ip, port)
    }

    /** 十进制的数（Swift 的 UInt8(q) 加 String(b) == q）：只有数字、没有多余的前导 0、不超过 max；不是的是 null */
    private fun decimal(s: String, max: Int): Int? {
        if (s.isEmpty() || s.length > 5 || s.any { it !in '0'..'9' }) return null
        val n = s.toInt()
        return if (n <= max && n.toString() == s) n else null
    }

    /**
     * 这台手机现在的 IPv4 网卡（开着的，名字照 prefixes）。系统不让读、读出错的是空的：不直接连，照旧经服务器。网卡的叫法各家一样
     * （Android 的 Wi-Fi 是 wlan0，模拟器、有线网卡是 eth0）；JVM 上跑的 ccaguest 照 Linux 的（lo、eth0）
     */
    fun ifaces(): List<Iface> {
        val all = try {
            NetworkInterface.getNetworkInterfaces()?.toList() ?: emptyList()
        } catch (e: Exception) {
            emptyList()
        }
        val out = ArrayList<Iface>()
        for (ni in all) {
            val up = try {
                ni.isUp
            } catch (e: Exception) {
                false
            }
            if (!up || prefixes.none { ni.name.startsWith(it) }) continue
            for (ia in ni.interfaceAddresses) {
                val a = ia.address as? Inet4Address ?: continue
                // 有的系统报出不对的位数（IPv4 的 128）：不算
                val bits = ia.networkPrefixLength.toInt()
                if (bits !in 0..32) continue
                val mask = if (bits == 0) 0L else (0xFFFFFFFFL shl (32 - bits)) and 0xFFFFFFFFL
                out.add(Iface(ni.name, v4(a.address), mask))
            }
        }
        return out
    }

    /** IPv4 地址的 4 个字节（网络字节序）→ 32 位的数 */
    private fun v4(b: ByteArray): Long = b.fold(0L) { acc, x -> (acc shl 8) or (x.toLong() and 0xff) }

    /** ip 和这台手机的某块网卡在同一个网段里（掩码是 0 的不算：那样什么地址都「在同一个网段里」） */
    fun near(ip: Long, mine: List<Iface>): Boolean = mine.any { it.mask != 0L && (it.addr and it.mask) == (ip and it.mask) }

    /** 说明里的地址里先试哪几个（主机、端口）：和这台手机现在的网卡在同一个网段里的，照说明里的先后 */
    fun candidates(lan: List<String>, mine: List<Iface>): List<Pair<String, Int>> =
        lan.mapNotNull { s -> parse(s)?.takeIf { near(it.ip, mine) }?.let { s.substringBefore(':') to it.port } }

    /**
     * 直接连 host:port、握手（Link 的 Route.Direct）：握完手回 Link（以后的事件照旧交给 events），没成回 null（events 一个都没收到）。
     * 阻塞到握完手或者没成（Link 自己最多等 wait 秒）：在后台线程上调（RemoteClient.link）
     */
    fun dial(
        host: String,
        port: Int,
        channel: Channel,
        cols: Int,
        rows: Int,
        readOnly: Boolean,
        first: ByteArray?,
        queue: SerialQueue,
        events: Link.Events,
    ): Link? {
        val gate = Gate()
        val ev = events.with(
            open = { direct -> if (gate.open()) events.open(direct) },
            close = { why -> if (gate.close()) events.close(why) },
        )
        val link = Link(host, port, Link.Route.Direct, channel, cols, rows, readOnly, first, queue, ev)
        link.start()
        return if (gate.await()) link else null
    }
}

/** 直接连的那一次：握完手以前关掉的不交出去（这一次算没成，照旧经服务器），握完手以后照常 */
private class Gate {
    private val done = CountDownLatch(1)
    private var opened = false
    private var ok = false

    /** 等到握完手（true）或者关掉（false） */
    fun await(): Boolean {
        done.await()
        return synchronized(this) { ok }
    }

    /** 握完手了：回 true（交给 events） */
    fun open(): Boolean {
        synchronized(this) {
            opened = true
            if (done.count > 0L) {
                ok = true
                done.countDown()
            }
        }
        return true
    }

    /** 关掉了：握完手以后的回 true（交给 events）；以前的回 false，这一次算没成 */
    fun close(): Boolean =
        synchronized(this) {
            if (done.count > 0L) done.countDown()
            opened
        }
}
