// 协议核心的对照测试（ios/Tests/KitTests 的那一份照搬，一项对一项）：tests/kit/phone.rs 的 against_the_spec 用 tests/kit/spec.rs
// （照 server/README.md 独立写的那一份）出数据，这里逐项核对；这一份算出来的（封的配对消息、发的记录、拼的 LAUNCH、签名）写到输出文件里，
// 再由 Rust 那头核对。用法：ccaguest kit-tests 输入.json 输出.json（stdout：不对的一项一行 FAIL，最后「通过 N，失败 M」）
package com.cca.remote.guest

import com.cca.remote.kit.Attachment
import com.cca.remote.kit.BoardEntry
import com.cca.remote.kit.Channel
import com.cca.remote.kit.ChannelException
import com.cca.remote.kit.DroppedChoice
import com.cca.remote.kit.Frame
import com.cca.remote.kit.HostRelay
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.HostTeam
import com.cca.remote.kit.Identity
import com.cca.remote.kit.ImagePaste
import com.cca.remote.kit.Json
import com.cca.remote.kit.Lan
import com.cca.remote.kit.LaunchAsk
import com.cca.remote.kit.LaunchProjects
import com.cca.remote.kit.LaunchResult
import com.cca.remote.kit.LaunchSwarm
import com.cca.remote.kit.Link
import com.cca.remote.kit.LinkKey
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ManageResult
import com.cca.remote.kit.ManageWait
import com.cca.remote.kit.Note
import com.cca.remote.kit.NoteBudget
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerShare
import com.cca.remote.kit.ProjectsResult
import com.cca.remote.kit.RemoteClient
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.RemoteStore
import com.cca.remote.kit.RenameResult
import com.cca.remote.kit.Requester
import com.cca.remote.kit.ReviewerKnob
import com.cca.remote.kit.RouteRec
import com.cca.remote.kit.Routes
import com.cca.remote.kit.SerialQueue
import com.cca.remote.kit.ServerNet
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.SessionOrder
import com.cca.remote.kit.SessionShare
import com.cca.remote.kit.SessionSharing
import com.cca.remote.kit.ShareLife
import com.cca.remote.kit.ShareMember
import com.cca.remote.kit.ShareReply
import com.cca.remote.kit.SharedLink
import com.cca.remote.kit.SwarmBoard
import com.cca.remote.kit.SwarmReply
import com.cca.remote.kit.SwarmRoute
import com.cca.remote.kit.SwarmRouteChange
import com.cca.remote.kit.SwarmRouteChoice
import com.cca.remote.kit.SwarmRouteKind
import com.cca.remote.kit.SwarmTag
import com.cca.remote.kit.SwarmTurn
import com.cca.remote.kit.clean
import com.cca.remote.kit.cleanLines
import com.cca.remote.kit.codeBytes
import com.cca.remote.kit.codeText
import com.cca.remote.kit.dirKeys
import com.cca.remote.kit.dirOpen
import com.cca.remote.kit.hex
import com.cca.remote.kit.jsonArray
import com.cca.remote.kit.jsonBool
import com.cca.remote.kit.jsonInt
import com.cca.remote.kit.jsonNumber
import com.cca.remote.kit.jsonObject
import com.cca.remote.kit.jsonStrings
import com.cca.remote.kit.launchKeys
import com.cca.remote.kit.launchOpen
import com.cca.remote.kit.monotonic
import com.cca.remote.kit.nowEpoch
import com.cca.remote.kit.pairKeys
import com.cca.remote.kit.pairMsg
import com.cca.remote.kit.pairOpen
import com.cca.remote.kit.pairSecret
import com.cca.remote.kit.pinOf
import com.cca.remote.kit.relayLine
import com.cca.remote.kit.u32be
import com.cca.remote.kit.unhex
import com.cca.remote.kit.utf8
import java.io.ByteArrayOutputStream
import java.io.File
import java.io.IOException
import java.net.InetAddress
import java.net.ServerSocket
import java.net.Socket
import java.util.Collections
import java.util.concurrent.CountDownLatch
import java.util.concurrent.atomic.AtomicInteger
import java.util.concurrent.atomic.AtomicReference

/** 配对时这一份封的配对消息里的设备名（tests/android_kit.rs 的 Phone.name 是同一个） */
const val PHONE_NAME = "我的 Android 手机"

private var passed = 0
private var failed = 0

internal fun check(ok: Boolean, what: String) {
    if (ok) {
        passed += 1
    } else {
        failed += 1
        put("FAIL ${what}")
    }
}

/** 十六进制（不是字符串、不像的是空的） */
internal fun hx(x: Any?): ByteArray = unhex(x as? String ?: "") ?: ByteArray(0)

/** 一组 JSON 对象（不是的去掉） */
internal fun objects(x: Any?): List<Map<String, Any?>> = jsonArray(x)?.mapNotNull { jsonObject(it) } ?: emptyList()

/** 两份字节一样（都没有也算一样） */
internal fun eq(a: ByteArray?, b: ByteArray?): Boolean = if (a == null || b == null) a == null && b == null else a.contentEquals(b)

internal fun str(b: ByteArray): String = String(b, Charsets.UTF_8)

/** 收一条记录的结果：short（还不够一条）、throws（该断开）、内容的十六进制 */
private fun opened(ch: Channel, b: ByteArray): String =
    try {
        ch.open(b)?.data?.hex ?: "short"
    } catch (e: ChannelException) {
        "throws"
    }

/** 0、7、14……（截成一个字节）：kit::spec 发的记录的内容 */
private fun sevens(n: Int): ByteArray = ByteArray(n) { (it * 7).toByte() }

fun kitTests(input: File, output: File): Int {
    val v = runCatching { jsonObject(Json.parse(input.readBytes())) }.getOrNull()
    if (v == null) {
        put("用法：ccaguest kit-tests 输入.json 输出.json")
        return 64
    }
    val out = HashMap<String, Any?>()

    // 配对码
    for (c in objects(v["codes"])) {
        val b = hx(c["hex"])
        val text = c["text"] as? String ?: ""
        check(codeText(b) == text, "codeText ${text}")
        check(eq(codeBytes(text), b), "codeBytes ${text}")
        check(eq(codeBytes(text.lowercase().replace("-", " ")), b), "codeBytes 小写、空格 ${text}")
        check(pairKeys(b).rid == c["rid"] as? String, "rid ${text}")
    }
    check(eq(codeBytes("IL0O-0000-0000-0000"), codeBytes("1100-0000-0000-0000")), "I L 当 1、O 当 0")
    for (bad in jsonStrings(v["bad_codes"]) ?: emptyList()) check(codeBytes(bad) == null, "不认 ${bad}")

    // 配对：电脑（a）那一份 kit::spec 封的，这边解开；这边（b）封一份给 kit::spec 解；两边算出同一把 P
    jsonObject(v["pair"])?.let { p ->
        val k = pairKeys(hx(p["code"]))
        val rid = k.rid
        val o = pairOpen(k.keys, rid, "a", p["msg_a"])
        check(o?.fp == p["fp_a"] as? String && eq(o?.n, hx(p["n_a"])) && o?.name == p["name_a"] as? String, "解开电脑那一份")
        check(pairOpen(k.keys, rid, "b", p["msg_a"]) == null, "角色不对解不开")
        check(pairOpen(pairKeys(hx(p["other_code"])).keys, rid, "a", p["msg_a"]) == null, "配对码不对解不开")
        val s = pairSecret(k.kc, hx(p["n_a"]), hx(p["nb"]), p["fp_a"] as? String ?: "", p["fp_b"] as? String ?: "")
        check(eq(s.first, hx(p["p"])) && s.second == p["pid"] as? String, "P 和配对编号")
        out["msg_b"] = pairMsg(k.keys, rid, "b", p["fp_b"] as? String ?: "", hx(p["nb"]), PHONE_NAME)
        // 共享一个会话的：宿主在里面多写两项，share（给看哪个会话、看多少秒）和一把只用这一次的公钥 x
        val want = jsonObject(p["share"]) ?: emptyMap()
        val lent = pairOpen(k.keys, rid, "a", p["msg_share"])
        val offer = lent?.share
        check(
            lent?.fp == p["fp_a"] as? String && offer?.sid == want["sid"] as? String && offer?.ttl == jsonNumber(want["ttl"]) &&
                eq(offer?.x, hx(p["x_a"])) && o != null && o.share == null,
            "共享一个会话的：读得出给看哪个会话、看多久、一次性的公钥；普通的配对没有这几项",
        )
        val odd = jsonArray(p["share_odd"]) ?: emptyList()
        check(
            odd.size == 10 && odd.all { pairOpen(k.keys, rid, "a", it) == null },
            "写着 share、样子又不对的：不猜它是配对还是共享，当解不开",
        )
        // 这边放的那一份也带一把，两边算出同一把 P（kit::spec 拿它自己的私钥算一遍）；公钥不像样的不算
        val once = LinkKey()
        val link = once.secret(s.first, offer?.x ?: ByteArray(0))
        val bad = listOf(ByteArray(0), ByteArray(31) { 1 }, ByteArray(32))
        check(
            link != null && !eq(link.first, s.first) && link.second != s.second && !eq(LinkKey().pub, once.pub) &&
                bad.all { once.secret(s.first, it) == null },
            "共享的链接：密钥里掺着一次性的 X25519，不像样的公钥不算",
        )
        val mine = pairMsg(k.keys, rid, "b", p["fp_b"] as? String ?: "", hx(p["nb"]), PHONE_NAME, once.pub)
        out["link"] = mapOf("msg" to mine, "p" to (link?.first?.hex ?: ""), "pid" to (link?.second ?: ""))
    }

    // 会话的说明
    jsonObject(v["dir"])?.let { d ->
        val keys = dirKeys(hx(d["p"]))
        val pid = d["pid"] as? String ?: ""
        val sid = d["sid"] as? String ?: ""
        val info = dirOpen(keys, pid, sid, d["blob"])
        val w = jsonObject(d["want"]) ?: emptyMap()
        check(
            info?.machine == w["machine"] as? String && info?.tool == w["tool"] as? String && info?.name == w["name"] as? String &&
                info?.cwd == w["cwd"] as? String && info?.since == jsonNumber(w["since"]) && info?.viewOnly == (w["view"] as? Boolean),
            "会话的说明：${info}",
        )
        check(dirOpen(keys, pid, sid.reversed(), d["blob"]) == null, "会话编号不对解不开")
        check(dirOpen(keys, pid, sid, d["forged"]) == null, "别的密钥封的不认")
        val control = dirOpen(keys, pid, sid, d["control"])
        check(control?.viewOnly == false && control.since == 0.0, "没写 access 是能操作；since 不是数是 0")
        check(
            info?.topic == w["topic"] as? String && control?.topic == "",
            "会话的内容简介：换行、几个空白并成一个空格，看不见的字符去掉，最多 80 个字；没有是空的：${info?.topic}",
        )
        check(
            dirOpen(keys, pid, sid, d["ends"])?.canEnd == true && info?.canEnd == false && control?.canEnd == false,
            "说明里 end 是 true（能操作的配对：远程启动的、终端里起的会话都算）才结束得了",
        )
        check(listOf("ends_view", "ends_odd", "ends_one").all { dirOpen(keys, pid, sid, d[it])?.canEnd == false }, "只让看的、end 不是 true 的：结束不了")
        check(
            info?.alias == w["alias"] as? String && control?.alias == "",
            "会话的别名：和内容简介一样清理，最多 40 个字；没有是空的：${info?.alias}",
        )
        val tools = dirOpen(keys, pid, sid, d["tools"])
        val odd = dirOpen(keys, pid, sid, d["tools_odd"])
        check(
            tools?.canRename == true && tools?.canImage == true && info?.canRename == false && info?.canImage == false &&
                control?.canRename == false && control?.canImage == false && odd?.canRename == false && odd?.canImage == false,
            "说明里 rename、image 是 true（能操作的配对）才改得了名、贴得了图片；只让看的写了也不算，不是 true 的不算",
        )
        // 会话共享（Share.kt）：共享得了、现在共享着几个（只给能操作的配对）；别人只共享给这台手机看的，说明里只留那几样
        val lend = dirOpen(keys, pid, sid, d["share"])
        val lendView = dirOpen(keys, pid, sid, d["share_view"])
        val lendOdd = dirOpen(keys, pid, sid, d["share_odd"])
        check(
            lend?.canShare == true && lend.shared == 3L && lendView?.canShare == false && lendView.shared == 0L && lendOdd?.canShare == false &&
                lendOdd.shared == 0L && control?.canShare == false && control.shared == 0L,
            "说明里 share 是 true（能操作的配对）才共享得了，shared 是现在共享着几个；只让看的写了也不算，不是 true 的、负数不算",
        )
        check(
            lend?.canEnd == true && lend.lan.size == 1 && lend.watched ==
                SessionInfo(machine = "box", tool = "claude", name = "", cwd = "", since = 1763800000.5, viewOnly = true, alias = "部署"),
            "别人只共享给这台手机看的：只留程序、机器、别名、什么时候起的，总是只看：${lend?.watched}",
        )
        val lanWant = jsonStrings(w["lan"]) ?: emptyList()
        check(
            lanWant.size == 4 && dirOpen(keys, pid, sid, d["lan"])?.lan == lanWant && info?.lan == emptyList<String>(),
            "宿主在局域网里的地址：IPv4 的 IP:端口，样子不对的、端口是 0 的不要，最多 4 个（和辅助程序 far.rs 的 lan_of 一样）；没有是空的",
        )
        // 多账号协作（说明里的 swarm、turn；和辅助程序 local.rs 的 SwarmTag::from_dict、Turn::from_dict 一样）
        val swarmCases = objects(d["swarm"])
        val swarmWrong = swarmCases.filter { c ->
            val got = dirOpen(keys, pid, sid, c["blob"])
            val w = jsonObject(c["want"]) ?: emptyMap()
            val ws = jsonObject(w["swarm"])?.let {
                SwarmTag.of(it["id"] as? String ?: "", jsonBool(it["worker"]) == true, it["name"] as? String ?: "", jsonInt(it["board"]) ?: 0)
            }
            val wt = jsonObject(w["turn"])?.let { t ->
                SwarmTurn.State.of(t["state"] as? String)?.let { SwarmTurn(it, jsonNumber(t["at"]) ?: 0.0, jsonBool(t["limit"]) == true, jsonInt(t["code"])) }
            }
            got == null || got.swarm != ws || got.turn != wt
        }
        check(
            swarmCases.size > 10 && swarmWrong.isEmpty() && info?.swarm == null && info?.turn == null,
            "多账号协作（说明里的 swarm、turn）：领队、队员和名字、这一轮怎么样了；编号、名字、role、状态样子不对的当没有，at、limit、code 不对的当没写：${swarmWrong.size} 个不对",
        )
    }

    // 局域网直连（Lan.kt，和辅助程序 lan.rs 的 near 一样）：说明里的地址的样子、和这台手机的网卡在不在同一个网段
    check(Lan.parse("192.0.2.20:52011") == Lan.Addr(0xC0000214L, 52011), "地址和端口")
    check(
        listOf(
            "192.0.2.20", "192.0.2.20:0", "192.0.2.20:65536", "192.0.02.20:5", "192.0.2:5", "a.b.c.d:5", "192.0.2.20:+5", " 192.0.2.20:5",
            "192.0.2.256:5", ":5", "[::1]:3",
        ).all { Lan.parse(it) == null },
        "样子不对的地址不认",
    )
    val mine = listOf(Lan.Iface("wlan0", 0xC0000205L, 0xFFFFFF00L), Lan.Iface("lo", 0x7F000001L, 0xFF000000L), Lan.Iface("eth0", 0xC6336407L, 0L))
    check(
        Lan.near(0xC0000214L, mine) && Lan.near(0x7F000001L, mine) && !Lan.near(0xC0000314L, mine) && !Lan.near(0xC6336409L, mine),
        "同一个网段：照网卡的掩码比；掩码是 0 的网卡不算",
    )
    check(
        Lan.candidates(listOf("198.51.100.9:9", "192.0.2.20:52011", "bad", "127.0.0.1:7"), mine).map { "${it.first}:${it.second}" } ==
            listOf("192.0.2.20:52011", "127.0.0.1:7"),
        "先试哪几个：同一个网段里的，照说明里的先后",
    )
    val here = Lan.ifaces()
    check(here.any { it.name.startsWith("lo") && it.addr == 0x7F000001L && it.mask == 0xFF000000L }, "这台机器的网卡里有本机的 127.0.0.1/8：${here}")
    check(here.all { i -> Lan.prefixes.any { i.name.startsWith(it) } }, "VPN、蜂窝这些网卡不算：${here}")

    // 改名、贴图片的帧（和辅助程序 local.rs 的 RENAME、RENAMED、IMAGE、PASTED 一样）；RENAMED 的内容照别名清理；贴图片这一头先看格式、大小
    check(Frame.rename == 0x0c && Frame.renamed == 0x1d && Frame.image == 0x0d && Frame.pasted == 0x1c, "改名、贴图片的帧的类型")
    check(Frame.imageMax == 10 shl 20 && Frame.imageChunk == 256 shl 10 && ImagePaste.max == Frame.imageMax, "一张图片最大 10 MB，一帧最多 256 KB")
    check(
        RenameResult.parse(utf8(" 修\t登录\u0007 ")) == RenameResult.Done("修 登录") && RenameResult.parse(ByteArray(0)) == RenameResult.Done(""),
        "RENAMED：现在的别名（清理过），空的是去掉了",
    )
    check(
        Frame.topic == 0x1b && SessionInfo.topicText(utf8(" 修\n登录\u202e\t超时\u0007 ")) == "修 登录 超时" &&
            SessionInfo.topicText(utf8("长".repeat(100))).length == SessionInfo.topicMax && SessionInfo.topicText(ByteArray(0)) == "",
        "TOPIC：会话现在的内容简介（照说明里的 topic 清理、最多 80 个字），空的是没有",
    )
    fun bytesOf(vararg b: Int) = ByteArray(b.size) { b[it].toByte() }
    check(
        ImagePaste.format(bytesOf(0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 0)) == "png" &&
            ImagePaste.format(bytesOf(0xff, 0xd8, 0xff, 0xe0)) == "jpg" && ImagePaste.format(utf8("GIF89a…")) == "gif" &&
            ImagePaste.format(utf8("RIFF\u0000\u0000\u0000\u0000WEBPVP8 ")) == "webp" && ImagePaste.format(utf8("just text")) == null &&
            ImagePaste.format(utf8("RIFF\u0000\u0000\u0000\u0000WAVE")) == null,
        "图片的格式照开头的几个字节认（和辅助程序的 image_kind 一样）",
    )
    check(
        ImagePaste.check(utf8("GIF87a")) == null && ImagePaste.check(utf8("text")) == ImagePaste.Kind &&
            ImagePaste.check(bytesOf(0xff, 0xd8, 0xff) + ByteArray(Frame.imageMax)) == ImagePaste.Big,
        "送之前先看：不是图片、太大的不送",
    )
    check(
        (0..5).map { ImagePaste.reply(it) } ==
            listOf(ImagePaste.Pasted, ImagePaste.Big, ImagePaste.Kind, ImagePaste.Tool, ImagePaste.Save, ImagePaste.Save),
        "PASTED 的那个字节",
    )
    reviewWaitChecks()

    // 握手和记录：kit::spec 扮演宿主
    val c = jsonObject(v["chan"])
    fun channel(c: Map<String, Any?>): Channel? =
        Channel.create(hx(c["p"]), c["pid"] as? String ?: "", c["sid"] as? String ?: "", c["fph"] as? String ?: "", c["fpv"] as? String ?: "")
    val ch = c?.let { channel(it) }
    if (c != null && ch != null) {
        check(eq(ch.hello(hx(c["nv"])), hx(c["hello"])), "hello")
        val bad = hx(c["reply"])
        bad[40] = (bad[40].toInt() xor 1).toByte()
        val probe = channel(c)!!
        probe.hello(hx(c["nv"]))
        check(probe.confirm(bad) == null, "宿主的证明不对：不回确认")
        check(eq(ch.confirm(hx(c["reply"])), hx(c["confirm"])), "确认")
        var buf = ByteArray(0)
        for (r in jsonStrings(c["records"]) ?: emptyList()) buf += hx(r)
        var at = 0
        val got = ArrayList<Int>()
        var allOK = true
        try {
            while (true) {
                val rec = ch.open(buf, at) ?: break
                at += rec.used
                got.add(rec.data.size)
                allOK = allOK && rec.data.contentEquals(sevens(rec.data.size))
            }
        } catch (e: ChannelException) {
            allOK = false
        }
        val lens = jsonArray(c["lens"])?.mapNotNull { jsonInt(it)?.toInt() } ?: emptyList()
        check(got == lens && allOK && at == buf.size, "收宿主的记录 ${got}")
        // 一半的一条：还不够
        val tail = hx(c["tail"])
        check(opened(ch, tail.copyOfRange(0, minOf(20, tail.size))) == "short", "不够一条")
        val tampered = tail.copyOf()
        tampered[12] = (tampered[12].toInt() xor 1).toByte()
        check(opened(ch, tampered) == "throws", "改过的记录：断开")
        check(opened(ch, hx(jsonStrings(c["records"])?.firstOrNull())) == "throws", "重放的（序号不对）：断开")
        check(opened(ch, tail) == "09", "接着的那一条照收")
        out["records"] = lens.map { n -> runCatching { ch.seal(sevens(n)).hex }.getOrDefault("") }
        check(runCatching { ch.seal(ByteArray(16385)) }.isFailure, "超长的不封")
    }

    // 接上了、送得出去是同一下：连接说接上了，过一会儿才交回来（局域网直连总是这样，机器忙时隔得更久），这中间敲的键、贴的图、结束会话照样送
    val far = c?.let { channel(it) }
    val server = ServerRef.of("https://example.com", emptyList())
    if (far != null && server != null) {
        val back = CountDownLatch(1) // 下面试完了才交回来
        val att = Attachment(Peer("", "", "", 0.0, server, null), "", 80, 24, readOnly = false) { cols, rows, events ->
            val l = Link("127.0.0.1", 9, Link.Route.Direct, far, cols, rows, false, null, SerialQueue("kit-tests.link"), events)
            events.open(l)
            back.await()
            l
        }
        att.start()
        val until = monotonic() + 10
        while (att.state != Attachment.State.Open && monotonic() < until) Thread.sleep(1)
        check(
            att.state == Attachment.State.Open && att.direct && att.input(byteArrayOf(13)) && att.pasteImage(utf8("GIF87a")) == null && att.end(),
            "说接上了，这时敲的键、贴的图、结束会话就送得出去",
        )
        back.countDown()
        att.detach()
        check(att.state == Attachment.State.Closed("detached") && !att.input(byteArrayOf(13)) && !att.end(), "断开了：不送")
    }

    // 开场白
    jsonObject(v["relay"])?.let { r ->
        val (line, expect) = relayLine(r["tid"] as? String ?: "", hx(r["tkey"]), r["cn"] as? String)
        check(line == r["line"] as? String && expect + "\n" == r["expect"] as? String, "开场白")
    }

    // 帧
    check(
        Frame.make(Frame.hello, byteArrayOf(1, 0) + Frame.size(80, 24)).contentEquals(byteArrayOf(1, 0, 0, 0, 6, 1, 0, 0, 80, 0, 24)),
        "HELLO 帧",
    )
    check(Frame.validSize(2, 1000) && !Frame.validSize(1, 24) && !Frame.validSize(80, 1001), "窗口大小的范围")
    check(Frame.sized == 8 && Frame.past == 0x1f, "回放分段：HELLO 的标志 8、PAST 帧 0x1f（local.rs 的 FLAG_SIZED、PAST）")
    val pastAt = Frame.pastPart(byteArrayOf(0, 160.toByte(), 0, 48) + utf8("ab"))
    check(pastAt?.size == (160 to 48) && eq(pastAt?.bytes, utf8("ab")), "回放的一段：大小和输出")
    val pastOdd = Frame.pastPart(byteArrayOf(0, 1, 0, 24, 7))
    check(
        pastOdd != null && pastOdd.size == null && eq(pastOdd.bytes, byteArrayOf(7)) && Frame.pastPart(byteArrayOf(0, 80, 0)) == null,
        "回放的一段：大小不在范围里的照旧画，不到 4 个字节的不认",
    )

    // 证书的公钥指纹（和 openssl 算的一样）
    for (s in objects(v["spki"])) check(pinOf(hx(s["der"])) == s["pin"] as? String, "公钥指纹 ${s["what"] ?: ""}")
    check(pinOf(byteArrayOf(0x30, 0x03, 0x02, 0x01, 0x01)) == null, "不是证书")

    // 二维码里的链接
    for (l in objects(v["links"])) {
        val inv = PairInvite.parse(l["link"] as? String ?: "")
        check(
            inv?.server?.url == l["url"] as? String && inv?.server?.pins == jsonStrings(l["pins"]) && inv?.let { codeText(it.code) } == l["code"] as? String &&
                inv?.machine == l["name"] as? String && inv?.team == l["team"] as? String &&
                inv?.entries == (jsonStrings(l["entries"]) ?: emptyList<String>()) && inv?.share == jsonBool(l["share"]),
            "链接 ${l["link"] ?: ""}",
        )
    }
    for (bad in jsonStrings(v["bad_links"]) ?: emptyList()) check(PairInvite.parse(bad) == null, "不认的链接 ${bad}")

    // 文字的清理
    check(clean("a\u001b[31mb\u202ec\u007f", 48) == "a[31mbc", "去掉控制字符")
    check(clean("  一二三四五  ", 5) == "一二三", "先按码位限长、再去掉两头的空白（和 core.js 的 clean 一样）")
    check(clean(42L, 10) == "", "不是字符串")

    // 会话推来的通知（NOTIFY 帧里的 JSON）：和辅助程序的 Note::parse 一样（attach.rs 的 notes_become_terminal_notifications 用的同一条）
    val note = Note.parse(utf8("""{"title": "a\u001b]52;c;x\u0007b", "subtitle": "\u202eevil", "body": "line1\nline2"}"""))
    check(note == Note(title = "a]52;c;xb", subtitle = "evil", body = "line1line2"), "通知：控制字符、双向控制字符去掉")
    check(Note.parse(utf8("""{"title": " ", "subtitle": "只有副标题", "body": 3}""")) == null, "通知：没有标题也没有正文的不算")
    check(Note.parse(utf8("做完了")) == null && Note.parse(utf8("""["做完了"]""")) == null, "通知：不是 JSON 对象")
    check(Note.parse(utf8("""{"body": "${"字".repeat(300)}"}"""))?.body?.length == 240, "通知：正文最多 240 个字")
    check(Note.parse(utf8("""{"title": "做完了", "id": "0123456789abcdef"}"""))?.id == "0123456789abcdef", "通知：带着编号")
    check(Note.parse(utf8("""{"title": "做完了", "id": "0123456789ABCDEF"}"""))?.id == "", "通知：编号不是那个样子的当没有")
    val budget = NoteBudget(100.0)
    check((0 until 6).map { budget.take(100.0) } == listOf(true, true, true, true, true, false), "通知的限流：一下子最多 5 条")
    check(budget.take(103.0) && !budget.take(103.0), "通知的限流：之后每 3 秒一条")

    // 推送的通知、弹出来的字（KitTests2.kt）
    pushChecks(v)
    // 账号的状态（KitTests2.kt）
    statusChecks(v)
    // 额度的通知（KitTests2.kt）
    usageChecks(v)
    safeguardChecks(v)

    // 远程启动：启动器的说明（kit::spec 封的，和辅助程序的 launch_seal 一样），这边解开、清理；LAUNCH 帧这边出（Rust 那头核对），
    // LAUNCHED 的回话这边读
    jsonObject(v["launch"])?.let { ln ->
        val p = hx(ln["p"])
        val pid = ln["pid"] as? String ?: ""
        val sid = ln["sid"] as? String ?: ""
        val keys = launchKeys(p)
        val info = launchOpen(keys, pid, sid, ln["blob"])
        val w = jsonObject(ln["want"]) ?: emptyMap()
        val wt = objects(w["t"])
        check(
            info != null && info.machine == w["machine"] as? String && info.more == jsonInt(w["more"]) && info.templates.size == wt.size,
            "启动器的说明：${info?.machine} ${info?.more} ${info?.templates?.size ?: -1} 个模板",
        )
        for ((t, x) in (info?.templates ?: emptyList()).zip(wt)) {
            check(
                t.id == x["i"] as? String && t.digest == x["h"] as? String && t.name == x["n"] as? String && t.tool == x["k"] as? String &&
                    t.account == x["a"] as? String && t.aid == (x["aid"] as? String ?: "") && t.dir == x["d"] as? String &&
                    t.args == x["x"] as? String && t.line == jsonBool(x["l"]),
                "模板：${t}",
            )
            check(
                t.model == (x["mo"] as? String ?: "") && t.effort == (x["ef"] as? String ?: "") && t.fast == jsonBool(x["fa"]) &&
                    t.pick == jsonBool(x["p"]),
                "模板另外设的模型、思考强度、快速模式（清理过；没设的是空的、nil），要不要选项目：${t.model} ${t.effort} ${t.fast} ${t.pick}",
            )
        }
        val swarmWant = wt.map { x ->
            jsonObject(x["sw"])?.let { s ->
                LaunchSwarm((jsonInt(s["m"]) ?: 0L).toInt(), objects(s["a"]).map { LaunchSwarm.Account(it["k"] as? String ?: "", it["n"] as? String ?: "") })
            }
        }
        check(
            info?.templates?.map { it.swarm } == swarmWant && swarmWant.any { it != null },
            "带着协作的模板（sw）：最多几个队员、队员能用的账号（不认识的工具、没名字的不要，名字清理过）；样子不对的当普通的模板",
        )
        // 能挑的账号（3.7.10 起）：编号、工具不对的、重复的丢掉，名字清理过
        val wa = objects(w["accounts"])
        check(info?.accounts?.size == wa.size, "能挑的账号：${info?.accounts?.size ?: -1} 个")
        for ((a, x) in (info?.accounts ?: emptyList()).zip(wa)) {
            check(
                a.id == x["i"] as? String && a.tool == x["k"] as? String && a.name == x["n"] as? String && a.aid == (x["aid"] as? String ?: ""),
                "能挑的账号：${a}",
            )
        }
        info?.templates?.firstOrNull()?.let { t0 ->
            check(info.accountsFor(t0)?.map { it.id } == wa.filter { it["k"] as? String == t0.tool }.map { it["i"] as? String ?: "" }, "按模板的工具挑账号")
        }
        // 能打开并行评审的工具（rv，4.1.28 起）：不认识的工具、自己评自己的不要
        check(
            info?.reviews == (jsonObject(w["rv"]) ?: emptyMap<String, Any?>()) && info?.templates?.map { info.reviewerFor(it) } == listOf("codex", null),
            "能打开并行评审的工具：${info?.reviews}",
        )
        if (ln.containsKey("old_blob")) {
            val o = launchOpen(keys, pid, sid, ln["old_blob"])
            check(
                o != null && o.accounts == null && o.templates.firstOrNull()?.let { o.accountsFor(it) } == null && o.reviews == null,
                "旧版的 cca 的说明：没有 accounts（模板用它自己的账号，不用挑）、rv（打不开并行评审）",
            )
        }
        check(launchOpen(keys, pid, sid, ln["forged"]) == null, "启动器的说明：别的密钥封的不认")
        check(launchOpen(keys, pid, sid, ln["dir"]) == null, "启动器的说明：会话的说明不是它")
        check(dirOpen(dirKeys(p), pid, sid, ln["blob"]) == null, "启动器的说明不是会话的说明（旧的 App 当它不存在）")
        check(launchOpen(keys, pid, ln["other_sid"] as? String ?: "", ln["blob"]) == null, "启动器的说明：编号不对解不开")
        jsonObject(ln["ask"])?.let { a ->
            val id = a["t"] as? String ?: ""
            val h = a["h"] as? String ?: ""
            val cols = jsonInt(a["c"])?.toInt() ?: 0
            val rows = jsonInt(a["r"])?.toInt() ?: 0
            out["launch_frame"] = LaunchAsk.frame(id, h, cols, rows, a["l"] as? String, a["a"] as? String)?.hex ?: ""
            out["launch_frame_plain"] = LaunchAsk.frame(id, h, cols, rows)?.hex ?: ""
            out["launch_frame_review"] = LaunchAsk.frame(id, h, cols, rows, account = a["a"] as? String, review = true)?.hex ?: ""
            out["launch_frame_dir"] = LaunchAsk.frame(id, h, cols, rows, account = a["a"] as? String, dir = a["d"] as? String, review = true)?.hex ?: ""
            out["projects_frame"] = LaunchAsk.projects.hex
            val old = a["s"] as? String ?: ""
            out["resume_frame"] = LaunchAsk.resumeFrame(old, cols, rows, a["a"] as? String, review = true)?.hex ?: ""
            out["resume_frame_plain"] = LaunchAsk.resumeFrame(old, cols, rows)?.hex ?: ""
            for (bad in jsonStrings(ln["bad_lines"]) ?: emptyList()) {
                check(LaunchAsk.frame(id, h, cols, rows, bad) == null, "开场白不能发：${bad.take(40)}")
            }
            for (bad in jsonStrings(ln["bad_dirs"]) ?: emptyList()) {
                check(LaunchAsk.frame(id, h, cols, rows, dir = bad) == null, "选的文件夹不能发：${bad.take(40)}")
            }
        }
        for (row in objects(ln["launched"])) {
            val payload = hx(row["payload_hex"])
            val want: LaunchResult? = jsonObject(row["want"])?.let { x ->
                if (jsonBool(x["ok"]) == true) {
                    LaunchResult.Launched(x["sid"] as? String ?: "")
                } else {
                    LaunchResult.Refused(x["code"] as? String ?: "", x["text"] as? String ?: "")
                }
            }
            val got = LaunchResult.parse(payload)
            check(got == want, "LAUNCHED ${str(payload).take(80)}：${got}")
        }
    }
    // LAUNCH 帧（不靠输入的几条）：键的先后、转义、范围，和辅助程序 launch.rs 的 Ask::parse 认的一样
    val tid = "0123abcd"
    val dg = "0123456789abcdef"
    val askOK = LaunchAsk.payload(tid, dg, 80, 24)
    check(askOK?.let { str(it) } == """{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24}""", "LAUNCH 的内容")
    check(
        eq(LaunchAsk.frame(tid, dg, 80, 24), askOK?.let { byteArrayOf(Frame.launch.toByte()) + u32be(it.size) + it }) &&
            Frame.launch == 0x09 && Frame.launched == 0x18,
        "LAUNCH 帧",
    )
    check(
        LaunchAsk.payload(tid, dg, 20, 300, """看 "a\b" 好""")?.let { str(it) } ==
            """{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":20,"r":300,"l":"看 \"a\\b\" 好"}""",
        "LAUNCH 的开场白：引号、反斜杠转义，非 ASCII 原样",
    )
    check(listOf(19 to 24, 501 to 24, 80 to 4, 80 to 301).all { LaunchAsk.payload(tid, dg, it.first, it.second) == null }, "LAUNCH：大小不在范围里不发")
    check(LaunchAsk.payload("0123ABCD", dg, 80, 24) == null && LaunchAsk.payload(tid, "0123456789abcde", 80, 24) == null, "LAUNCH：编号、摘要不对不发")
    check(
        LaunchAsk.payload(tid, dg, 80, 24, "好", "89abcdef01234567")?.let { str(it) } ==
            """{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"l":"好","a":"89abcdef01234567"}""" &&
            LaunchAsk.payload(tid, dg, 80, 24, account = "89abcdef01234567")?.let { str(it) } ==
            """{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"a":"89abcdef01234567"}""",
        "LAUNCH 的账号：a 放在最后（开场白后面）",
    )
    check(
        LaunchAsk.payload(tid, dg, 80, 24, account = "89abcdef01234567", review = true, grant = "risk_conflict:claude:a1b2c3d4")?.let { str(it) } ==
            """{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"a":"89abcdef01234567","rv":true,"g":"risk_conflict:claude:a1b2c3d4"}""",
        "LAUNCH 打开并行评审：rv 放在账号后面、风控授权前面",
    )
    projectChecks(objects(jsonObject(v["launch"])?.get("projects")), tid, dg)
    check(
        listOf("89ABCDEF01234567", "89abcdef0123456", "89abcdef012345678", "", "zzzzzzzzzzzzzzzz").all { LaunchAsk.payload(tid, dg, 80, 24, account = it) == null },
        "LAUNCH：账号的编号不是 16 个小写的十六进制字符不发",
    )
    val was = "89abcdef01234567"
    check(
        LaunchAsk.resumePayload(was, 80, 24)?.let { str(it) } == """{"v":1,"s":"89abcdef01234567","c":80,"r":24}""" &&
            LaunchAsk.resumePayload(was, 80, 24, "0123456789abcdef", true, "risk_conflict:claude:a1b2c3d4")?.let { str(it) } ==
            """{"v":1,"s":"89abcdef01234567","c":80,"r":24,"a":"0123456789abcdef","rv":true,"g":"risk_conflict:claude:a1b2c3d4"}""",
        "LAUNCH 续接以前的会话：s 换下 t、h，后面几样的先后一样",
    )
    check(
        LaunchAsk.resumePayload(tid, 80, 24) == null && LaunchAsk.resumePayload("89ABCDEF01234567", 80, 24) == null &&
            LaunchAsk.resumePayload(was, 19, 24) == null && LaunchAsk.resumePayload(was, 80, 24, account = tid) == null &&
            LaunchAsk.resumePayload(was, 80, 24, grant = "x") == null,
        "LAUNCH 续接以前的会话：编号、大小、账号、授权不像样的不发",
    )
    check(
        LaunchAsk.lineOK("字".repeat(500)) && !LaunchAsk.lineOK("字".repeat(501)) && !LaunchAsk.lineOK("") && !LaunchAsk.lineOK(" \u3000") &&
            !LaunchAsk.lineOK("a\u007f") && !LaunchAsk.lineOK("a\u0085b") && LaunchAsk.lineOK("a\u2028b"),
        "开场白：500 个字以内、不是空白、没有控制字符",
    )
    check(LaunchAsk.clamp(9999, 1) == (500 to 5) && LaunchAsk.clamp(3, 900) == (20 to 300), "新会话的大小夹到范围里")
    val newSid = "ab".repeat(16)
    check(
        LaunchResult.parse(utf8("""{"v":1,"ok":true,"sid":"${newSid}"}""")) == LaunchResult.Launched(newSid) &&
            LaunchResult.parse(utf8("""{"v":1,"ok":false,"code":"no_dir","text":" 文件夹\u001b没了 "}""")) == LaunchResult.Refused("no_dir", "文件夹没了") &&
            LaunchResult.parse(utf8("""{"v":1,"ok":false,"code":"spawn"}""")) == LaunchResult.Refused("spawn", ""),
        "LAUNCHED：起来了、没起（原因清理过）",
    )
    for (
        bad in listOf(
            """{"v":2,"ok":true,"sid":"${newSid}"}""", """{"v":1,"ok":1,"sid":"${newSid}"}""", """{"v":1,"ok":true,"sid":"${newSid.uppercase()}"}""",
            """{"v":1,"ok":false,"code":"No-Dir"}""", """{"v":1,"ok":false,"code":"no_dir\n"}""", """{"v":1,"ok":false}""", """["ok"]""", "起来了",
        )
    ) {
        check(LaunchResult.parse(utf8(bad)) == null, "LAUNCHED 不认：${bad}")
    }

    // 远程管理（Manage.kt）：只让远程管理的那一份说明（kit::spec 封的：launch 是 false、m）、两样都让的；MANAGE 帧这边出（键的先后、
    // 转义、范围，和辅助程序 ops.rs 的 Op::parse 认的一样；真的启动器认不认在 kit::phone 的 a_phone_manages_the_host），MANAGED 这边读
    jsonObject(v["launch"])?.let { ln ->
        val p = hx(ln["p"])
        val pid = ln["pid"] as? String ?: ""
        val sid = ln["sid"] as? String ?: ""
        val keys = launchKeys(p)
        val full = launchOpen(keys, pid, sid, ln["blob"])
        check(full?.canLaunch == true && full.canManage == false, "能远程启动、没让远程管理的说明：能起会话、不能管理")
        val m = launchOpen(keys, pid, sid, ln["manage_blob"])
        val manageOnly = m?.canLaunch == false && m.canManage
        check(manageOnly && m?.templates?.isEmpty() == true && m.accounts?.isEmpty() == true, "只让远程管理的说明：不能起会话、能管理")
        val both = launchOpen(keys, pid, sid, ln["both_blob"])
        check(both?.canLaunch == true && both.canManage && both.templates.size == 1, "两样都让的说明")
        val rs = launchOpen(keys, pid, sid, ln["resume_blob"])
        check(
            rs?.canResume == true && !rs.canLaunch && !rs.canManage && rs.reviews == null && full?.canResume == false && m?.canResume == false,
            "只让续接会话的说明：不能起会话、不能管理；没说的不能续接",
        )
    }
    val macc = "0011223344556677"
    val macc2 = "8899aabbccddeeff"
    fun mp(op: ManageOp): String? = op.payload?.let { str(it) }
    check(mp(ManageOp.Usage(null, null)) == """{"v":1,"op":"usage"}""", "MANAGE：查用量（不说哪个）")
    check(mp(ManageOp.Usage("codex", macc)) == """{"v":1,"op":"usage","k":"codex","a":"0011223344556677"}""", "MANAGE：查一个账号的用量")
    check(
        mp(ManageOp.Cost) == """{"v":1,"op":"cost"}""" && mp(ManageOp.Remote(false)) == """{"v":1,"op":"remote","on":false}""" &&
            mp(ManageOp.Remote(true)) == """{"v":1,"op":"remote","on":true}""" &&
            mp(ManageOp.CostLine(true)) == """{"v":1,"op":"cost_line","on":true}""" && mp(ManageOp.CostLine(false)) == """{"v":1,"op":"cost_line","on":false}""" &&
            mp(ManageOp.Inline(true)) == """{"v":1,"op":"inline","on":true}""" && mp(ManageOp.Lan(false)) == """{"v":1,"op":"lan","on":false}""",
        "MANAGE：统计折合金额、开关远程会话、开关状态栏里的本次金额、普通屏幕、局域网直连",
    )
    check(
        mp(ManageOp.CostReview("gpt-6.2-astra")) == """{"v":1,"op":"cost_review","m":"gpt-6.2-astra"}""" &&
            mp(ManageOp.CostReview("GPT-6")) == null && mp(ManageOp.CostReview("")) == null && mp(ManageOp.CostReview("a\"b")) == null &&
            mp(ManageOp.CostReview("-x")) == null && mp(ManageOp.CostReview("a".repeat(49))) == null,
        "MANAGE：换自动审查的等效模型（不像模型名的不发）",
    )
    check(
        mp(ManageOp.Rename(macc, " 主力 \"a\\b\"\u3000")) == """{"v":1,"op":"rename","a":"0011223344556677","n":"主力 \"a\\b\""}""",
        "MANAGE：改别名（去掉首尾的空白、转义）",
    )
    check(mp(ManageOp.Rename(macc, "  ")) == """{"v":1,"op":"rename","a":"0011223344556677","n":""}""", "MANAGE：空的别名是去掉别名")
    check(
        mp(ManageOp.TeamAlias(macc, macc2)) == """{"v":1,"op":"team_alias","a":"0011223344556677","t":"8899aabbccddeeff"}""",
        "MANAGE：恢复默认别名（改回哪个 Team 给的）",
    )
    check(
        mp(ManageOp.TeamAliasAll(null, null)) == """{"v":1,"op":"team_alias_all"}""" &&
            mp(ManageOp.TeamAliasAll(macc2, null)) == """{"v":1,"op":"team_alias_all","t":"8899aabbccddeeff"}""" &&
            mp(ManageOp.TeamAliasAll(macc2, macc)) == """{"v":1,"op":"team_alias_all","t":"8899aabbccddeeff","s":"0011223344556677"}""",
        "MANAGE：一起恢复默认别名（优先哪个 Team、同意了的那张单子）",
    )
    check(
        mp(ManageOp.Reorder("claude", listOf(macc2, macc))) == """{"v":1,"op":"reorder","k":"claude","o":["8899aabbccddeeff","0011223344556677"]}""",
        "MANAGE：排序",
    )
    check(
        mp(ManageOp.Reset(macc, false)) == """{"v":1,"op":"reset","a":"0011223344556677"}""" &&
            mp(ManageOp.Reset(macc, true)) == """{"v":1,"op":"reset","a":"0011223344556677","g":"reset_credit"}""",
        "MANAGE：重置额度（同意了带 g）",
    )
    check(eq(ManageOp.Cost.frame, ManageOp.Cost.payload?.let { byteArrayOf(Frame.manage.toByte()) + u32be(it.size) + it }), "MANAGE 帧")
    check(Frame.manage == 0x0a && Frame.managed == 0x19, "MANAGE、MANAGED 的类型")
    val badOps = listOf(
        ManageOp.Usage("vim", null), ManageOp.Usage(null, "ABCDEF0123456789"), ManageOp.Rename(macc, "-x"),
        ManageOp.Rename(macc, "a\nb"), ManageOp.Rename(macc, "长".repeat(65)), ManageOp.Rename("0011", "x"),
        ManageOp.Reorder("claude", emptyList()), ManageOp.Reorder("claude", listOf(macc, macc)), ManageOp.Reorder("vim", listOf(macc)),
        ManageOp.Reorder("claude", List(65) { macc }), ManageOp.Reset("x", true),
        ManageOp.TeamAlias(macc, "8899AABBCCDDEEFF"), ManageOp.TeamAlias("x", macc2),
        ManageOp.TeamAliasAll("x", null), ManageOp.TeamAliasAll(null, "alias_reset"),
    )
    badOps.forEachIndexed { i, op -> check(op.payload == null, "MANAGE：工具、编号、别名、个数不对的不发（第 ${i} 个）") }
    // 时区跟出口：开关的 MANAGE（cca tz 账号 on|off），账号的状态里的 tz（KitTests2.kt）
    check(
        mp(ManageOp.ExitTz(macc, true)) == """{"v":1,"op":"exit_tz","a":"0011223344556677","on":true}""" &&
            mp(ManageOp.ExitTz(macc, false)) == """{"v":1,"op":"exit_tz","a":"0011223344556677","on":false}""" &&
            mp(ManageOp.ExitTz("8899AABBCCDDEEFF", true)) == null && mp(ManageOp.ExitTz("x", false)) == null,
        "MANAGE：开关时区跟出口（编号不对的不发）",
    )
    exitTzChecks(macc)
    // Team 不再给、还没定删除还是保留：MANAGE（cca team dropped delete|keep|park），账号的状态里的 dropped（status.rs 的 doc_for：只给能远程管理的手机）
    check(
        mp(ManageOp.TeamDropped(macc, DroppedChoice.Delete(false))) == """{"v":1,"op":"team_rm","a":"0011223344556677"}""" &&
            mp(ManageOp.TeamDropped(macc, DroppedChoice.Delete(true))) == """{"v":1,"op":"team_rm","a":"0011223344556677","g":"dropped_delete"}""" &&
            mp(ManageOp.TeamDropped(macc, DroppedChoice.Keep)) == """{"v":1,"op":"team_keep","a":"0011223344556677"}""" &&
            mp(ManageOp.TeamDropped(macc, DroppedChoice.Park)) == """{"v":1,"op":"team_park","a":"0011223344556677"}""" &&
            mp(ManageOp.TeamDropped("8899AABBCCDDEEFF", DroppedChoice.Delete(true))) == null && mp(ManageOp.TeamDropped("x", DroppedChoice.Keep)) == null,
        "MANAGE：Team 不再给的账号删除（同意了带 g）、保留、移出账号列表（编号不对的不发）",
    )
    val dropAsk = """{"v":1,"ok":false,"code":"consent","item":"dropped_delete","title":"删除账号","question":"删除 Claude 账号 a？","detail":"会退出登录"}"""
    check(
        ManageResult.parse(utf8(dropAsk)) == ManageResult.Consent("dropped_delete", "删除账号", "删除 Claude 账号 a？", "会退出登录", ""),
        "MANAGED：删除要先同意（dropped_delete）：照电脑上的 cca 问的那几句",
    )
    droppedChecks(macc)
    // 账号浏览器的资料：MANAGE（cca browser backup|restore），账号的状态里的 browser（KitTests2.kt；status.rs 的 browser_of：只给能远程管理的手机、能备份的账号）
    check(
        mp(ManageOp.BrowserBackup(macc)) == """{"v":1,"op":"browser_backup","a":"0011223344556677"}""" &&
            mp(ManageOp.BrowserRestore(macc, "20261216-121459", false)) ==
            """{"v":1,"op":"browser_restore","a":"0011223344556677","b":"20261216-121459"}""" &&
            mp(ManageOp.BrowserRestore(macc, "20261216-121459-2", true)) ==
            """{"v":1,"op":"browser_restore","a":"0011223344556677","b":"20261216-121459-2","g":"browser_restore"}""" &&
            mp(ManageOp.BrowserBackup("8899AABBCCDDEEFF")) == null && mp(ManageOp.BrowserRestore("x", "20261216-121459", false)) == null &&
            mp(ManageOp.BrowserRestore(macc, "latest", false)) == null &&
            mp(ManageOp.BrowserRestore(macc, "20261216-121459-1234", false)) == null &&
            mp(ManageOp.BrowserRestore(macc, "2026121a-121459", false)) == null &&
            mp(ManageOp.BrowserRestore(macc, "20261216-121459-", false)) == null &&
            mp(ManageOp.BrowserRestore(macc, "20261216:121459", false)) == null,
        "MANAGE：备份、恢复浏览器的资料（同意了带 g；编号、备份的编号不对的不发）",
    )
    val browserAsk = """{"v":1,"ok":false,"code":"consent","item":"browser_restore","title":"恢复 a 的浏览器资料",""" +
        """"question":"用 2026-12-16 12:14 的这份手动备份（554 B）换掉 a 现在的浏览器资料吗？","detail":"现在的先自动备份一份"}"""
    check(
        ManageResult.parse(utf8(browserAsk)) == ManageResult.Consent(
            "browser_restore", "恢复 a 的浏览器资料", "用 2026-12-16 12:14 的这份手动备份（554 B）换掉 a 现在的浏览器资料吗？", "现在的先自动备份一份", "",
        ),
        "MANAGED：恢复浏览器的资料要先同意（browser_restore）：照电脑上的 cca 问的那几句",
    )
    check(
        mp(ManageOp.BrowserConfig(macc, true, false)) == """{"v":1,"op":"browser_config","a":"0011223344556677","b":"team"}""" &&
            mp(ManageOp.BrowserConfig(macc, false, true)) ==
            """{"v":1,"op":"browser_config","a":"0011223344556677","b":"own","g":"browser_config"}""" &&
            mp(ManageOp.BrowserConfig("x", true, false)) == null,
        "MANAGE：浏览器改用 Team 定的配置、换回电脑自己的（同意了带 g；编号不对的不发）",
    )
    check(
        mp(ManageOp.BrowserPick(macc, "apple-m4-mbp14", "27.3.0", false)) ==
            """{"v":1,"op":"browser_config","a":"0011223344556677","b":"set","m":"apple-m4-mbp14","os":"27.3.0"}""" &&
            mp(ManageOp.BrowserPick(macc, "apple-m4-mbp14", "27.3.0", true)) ==
            """{"v":1,"op":"browser_config","a":"0011223344556677","b":"set","m":"apple-m4-mbp14","os":"27.3.0","g":"browser_config"}""" &&
            mp(ManageOp.BrowserPick("x", "apple-m4-mbp14", "27.3.0", false)) == null &&
            mp(ManageOp.BrowserPick(macc, "Apple M4", "27.3.0", false)) == null && mp(ManageOp.BrowserPick(macc, "-m4", "27.3.0", false)) == null &&
            mp(ManageOp.BrowserPick(macc, "", "27.3.0", false)) == null && mp(ManageOp.BrowserPick(macc, "apple-m4-mbp14", "最新的", false)) == null &&
            mp(ManageOp.BrowserPick(macc, "apple-m4-mbp14", "", false)) == null &&
            mp(ManageOp.BrowserPick(macc, "apple-m4-mbp14", "26.123456789.1234", false)) == null &&
            mp(ManageOp.BrowserPick(macc, "host", "", false)) == """{"v":1,"op":"browser_config","a":"0011223344556677","b":"set","m":"host"}""" &&
            mp(ManageOp.BrowserPick(macc, "host", "", true)) ==
            """{"v":1,"op":"browser_config","a":"0011223344556677","b":"set","m":"host","g":"browser_config"}""" &&
            mp(ManageOp.BrowserPick(macc, "host", "27.3.0", false)) == null,
        "MANAGE：给浏览器指定机型和系统（同意了带 g；编号、机型、系统的样子不对的不发；用那台电脑的真实硬件 host 的不带系统）",
    )
    check(
        mp(ManageOp.BrowserKernel(macc, true)) == """{"v":1,"op":"browser_kernel","a":"0011223344556677","on":true}""" &&
            mp(ManageOp.BrowserKernel(macc, false)) == """{"v":1,"op":"browser_kernel","a":"0011223344556677","on":false}""" &&
            mp(ManageOp.BrowserKernel("x", false)) == null,
        "MANAGE：浏览器跟不跟着自动更新内核（编号不对的不发）",
    )
    check(
        mp(ManageOp.BrowserSync(macc, false)) == """{"v":1,"op":"browser_sync","a":"0011223344556677","on":false}""" &&
            mp(ManageOp.BrowserSync(null, true)) == """{"v":1,"op":"browser_sync","on":true}""" &&
            mp(ManageOp.BrowserSync("x", true)) == null && mp(ManageOp.BrowserSync("", true)) == null &&
            mp(ManageOp.BrowserBackupAll) == """{"v":1,"op":"browser_backup_all"}""" &&
            mp(ManageOp.BrowserSyncNow(null)) == """{"v":1,"op":"browser_sync_now"}""" &&
            mp(ManageOp.BrowserSyncNow(macc)) == """{"v":1,"op":"browser_sync_now","a":"0011223344556677"}""" &&
            mp(ManageOp.BrowserSyncNow("x")) == null && mp(ManageOp.BrowserSyncNow("")) == null,
        "MANAGE：浏览器和云端自动同步、现在就同步（一个账号的，或者看得到的一起；编号不对的不发）、一键备份",
    )
    browserChecks(macc)
    teamPlanChecks()
    // 模型检测：MANAGE（cca fingerprint 账号），账号的状态里的 fp（结论，哪台手机都给）、fp_can（status.rs 的 doc_for：只给能远程管理的手机）
    check(
        mp(ManageOp.Fingerprint(macc)) == """{"v":1,"op":"fingerprint","a":"0011223344556677"}""" &&
            mp(ManageOp.Fingerprint("8899AABBCCDDEEFF")) == null && mp(ManageOp.Fingerprint("x")) == null,
        "MANAGE：检测模型（编号不对的不发）",
    )
    check(
        mp(ManageOp.FpThreshold("claude", 70)) == """{"v":1,"op":"fp_threshold","k":"claude","p":70}""" &&
            mp(ManageOp.FpThreshold("agy", 1)) == """{"v":1,"op":"fp_threshold","k":"agy","p":1}""" &&
            mp(ManageOp.FpThreshold("codex", 99)) == """{"v":1,"op":"fp_threshold","k":"codex","p":99}""" &&
            mp(ManageOp.FpThreshold("codex", 0)) == null && mp(ManageOp.FpThreshold("codex", 100)) == null &&
            mp(ManageOp.FpThreshold("gemini", 60)) == null,
        "MANAGE：改模型检测的阈值（工具不认得、不在 1～99 的不发）",
    )
    check(
        mp(ManageOp.SessionLimit("max", 5)) == """{"v":1,"op":"session_limit","i":"max","x":5}""" &&
            mp(ManageOp.SessionLimit("claude_max", 3)) == """{"v":1,"op":"session_limit","i":"claude_max","x":3}""" &&
            mp(ManageOp.SessionLimit("global", 0)) == """{"v":1,"op":"session_limit","i":"global","x":0}""" &&
            mp(ManageOp.SessionLimit("global", 999)) == """{"v":1,"op":"session_limit","i":"global","x":999}""" &&
            mp(ManageOp.SessionLimit("max", -1)) == null && mp(ManageOp.SessionLimit("max", 1000)) == null &&
            mp(ManageOp.SessionLimit("smooth", 1)) == null && mp(ManageOp.SessionLimit("", 1)) == null && mp(ManageOp.SessionLimit("claude_", 1)) == null,
        "MANAGE：改会话限制（不认得的项、不在 0～999 的不发）",
    )
    check(
        mp(ManageOp.Reviewer(macc)) == """{"v":1,"op":"reviewer","on":true,"a":"0011223344556677"}""" &&
            mp(ManageOp.Reviewer(null)) == """{"v":1,"op":"reviewer","on":false}""" && mp(ManageOp.Reviewer("")) == null && mp(ManageOp.Reviewer("x")) == null,
        "MANAGE：换并行评审的账号、关掉（编号不对的不发，不当成关掉）",
    )
    check(
        mp(ManageOp.ReviewerKnob(macc, ReviewerKnob.Model("gpt-6.2-sol"))) == """{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","m":"gpt-6.2-sol"}""" &&
            mp(ManageOp.ReviewerKnob(macc, ReviewerKnob.Effort(null))) == """{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","e":"default"}""" &&
            mp(ManageOp.ReviewerKnob(macc, ReviewerKnob.Fast(false))) == """{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","f":false}""" &&
            mp(ManageOp.ReviewerKnob(macc, ReviewerKnob.Fast(null))) == """{"v":1,"op":"reviewer","on":true,"a":"0011223344556677","f":"default"}""" &&
            mp(ManageOp.ReviewerKnob("x", ReviewerKnob.Fast(true))) == null && mp(ManageOp.ReviewerKnob(macc, ReviewerKnob.Model("--json"))) == null &&
            mp(ManageOp.ReviewerKnob(macc, ReviewerKnob.Model("a b"))) == null && mp(ManageOp.ReviewerKnob(macc, ReviewerKnob.Effort("HIGH"))) == null,
        "MANAGE：换评审的模型、思考强度、快速模式（编号不对、名字发不了的不发）",
    )
    reviewerToolChecks(macc, macc2)
    relayChecks()
    swarmChecks()
    fingerprintChecks(macc)
    check(ManageOp.aliasOK("长".repeat(64)) && ManageOp.aliasOK("") && !ManageOp.aliasOK("a\u007f"), "别名：64 个字以内、没有控制字符")
    check(ManageOp.trimmed("\u3000 x \n") == "x", "别名：去掉首尾的空白")
    check(ManageResult.parse(utf8("""{"v":1,"ok":true}""")) == ManageResult.Done(""), "MANAGED：做了")
    check(
        ManageResult.parse(utf8("""{"v":1,"ok":true,"text":" 2 个账号的别名改回了 Team 给的\u0007 "}""")) == ManageResult.Done("2 个账号的别名改回了 Team 给的"),
        "MANAGED：做了，带着 cca 说的那句（清理过）",
    )
    check(ManageResult.parse(utf8("""{"v":1,"ok":true,"pending":true}""")) == ManageResult.Pending, "MANAGED：开始做了")
    check(
        ManageResult.parse(utf8("""{"v":1,"ok":false,"code":"alias_locked","text":" 别名\u001b是 Team 定的 "}""")) ==
            ManageResult.Refused("alias_locked", "别名是 Team 定的"),
        "MANAGED：没做（原因清理过）",
    )
    val consentReply =
        """{"v":1,"ok":false,"code":"consent","item":"reset_credit","title":"重置 bob 的额度","question":"现在用掉一次重置机会吗？","detail":"还剩 2 次","text":"x"}"""
    check(
        ManageResult.parse(utf8(consentReply)) == ManageResult.Consent("reset_credit", "重置 bob 的额度", "现在用掉一次重置机会吗？", "还剩 2 次", ""),
        "MANAGED：要先同意",
    )
    val aliasAsk =
        """{"v":1,"ok":false,"code":"consent","item":"alias_reset","title":"恢复默认别名","question":"把这 1 个账号的别名改回 Team 给的？","detail":"要改的：…","s":"0123456789abcdef"}"""
    check(
        ManageResult.parse(utf8(aliasAsk)) ==
            ManageResult.Consent("alias_reset", "恢复默认别名", "把这 1 个账号的别名改回 Team 给的？", "要改的：…", "0123456789abcdef"),
        "MANAGED：一起恢复默认别名要先同意（带着那张单子的编号）",
    )
    check(
        ManageResult.parse(utf8(aliasAsk.replace("0123456789abcdef", "0123456789ABCDEF"))) ==
            ManageResult.Consent("alias_reset", "恢复默认别名", "把这 1 个账号的别名改回 Team 给的？", "要改的：…", ""),
        "MANAGED：单子的编号样子不对的不要",
    )
    check(
        ManageResult.parse(utf8("""{"v":1,"ok":false,"code":"consent","text":"x"}""")) == ManageResult.Refused("consent", "x"),
        "MANAGED：要同意却没说同意什么的当作没做",
    )
    for (bad in listOf("""{"v":2,"ok":true}""", """{"v":1,"ok":"yes"}""", """{"v":1,"ok":false}""", """{"v":1,"ok":false,"code":"Bad"}""", "做了")) {
        check(ManageResult.parse(utf8(bad)) == null, "MANAGED 不认：${bad}")
    }

    // 签名：Rust 那头拿 ssh-keygen -Y verify 核对
    jsonObject(v["sign"])?.let { s ->
        Identity.of(hx(s["raw"]))?.let { id -> out["sign"] = mapOf("pub" to id.pub, "fp" to id.fp, "sig" to id.sign(hx(s["data"]))) }
    }

    output.writeBytes(Json.bytes(out))

    // 会话的先后（SessionOrder，App 的「远程会话」页拖动排的）：记着的在前、照记着的先后，没记着的接在后面、照原来的先后；排过的一组写在
    // 最前面；最多记 limit 个（多了的从最后去掉）。和 Mac App 的 RemoteOrder 同一个规矩
    run {
        val o = SessionOrder(listOf("c", "a", "", "c", "b"))
        check(o.ids == listOf("c", "a", "b"), "会话的先后：去掉重复的、空的")
        check(o.sorted(listOf("d", "b", "e", "a")) { it } == listOf("a", "b", "d", "e"), "会话的先后：记着的照记着的先后，没记着的接在后面")
        check(SessionOrder().sorted(listOf("d", "b", "e")) { it } == listOf("d", "b", "e"), "会话的先后：没排过的照原样")
        o.record(listOf("b", "a"))
        check(o.ids == listOf("b", "a", "c") && o.sorted(listOf("a", "c", "b")) { it } == listOf("b", "a", "c"), "会话的先后：排过的一组写在最前面")
        val big = SessionOrder((0 until 500).map { it.toString() })
        check(big.ids.size == SessionOrder.limit && big.ids.last() == (SessionOrder.limit - 1).toString(), "会话的先后：最多记 ${SessionOrder.limit} 个")
        big.record(listOf("x"))
        check(
            big.ids.size == SessionOrder.limit && big.ids.first() == "x" && big.ids.last() == (SessionOrder.limit - 2).toString(),
            "会话的先后：多了的从最后去掉",
        )
        // 多账号协作：同一次的放在一起，排在领队的位置（领队不在：第一个队员的位置），队员照原来的先后接在领队后面
        val sa = "a".repeat(16)
        val sb = "b".repeat(16)
        val tags = mapOf(
            "L" to SwarmTag.of(sa, false)!!, "w1" to SwarmTag.of(sa, true, "w1")!!, "w2" to SwarmTag.of(sa, true, "w2")!!,
            "v" to SwarmTag.of(sb, true, "v")!!,
        )
        check(
            SessionOrder.swarmed(listOf("w1", "x", "L", "v", "w2", "y")) { tags[it] } == listOf("x", "L", "w1", "w2", "v", "y") &&
                SessionOrder.swarmed(listOf("x", "y")) { tags[it] } == listOf("x", "y"),
            "会话的先后：同一次协作的放在一起，领队在前、队员照原来的先后接在后面；领队不在时排在第一个队员的位置",
        )
    }

    // 按键（KitTests2.kt）
    keyChecks()
    // 一台电脑经几个 Team 配对时放上来几份（KitTests2.kt）、手指拖动终端时的平滑滚动、屏幕上自己滚的一块（KitTests3.kt）、
    // 账号风控与防连坐墓碑（KitTests2.kt）
    perMachineChecks()
    scrollChecks()
    panelChecks()
    riskChecks(macc, macc2)
    // 入口（Route.kt）、请求和数据端口换地址
    entryChecks(v)
    // 会话共享（Share.kt）
    shareChecks(v, macc, macc2)
    // 定时任务（KitTests3.kt）
    scheduleChecks(macc, macc2)

    put("通过 ${passed}，失败 ${failed}")
    return if (failed == 0) 0 else 1
}

// ---- 测试里的小服务器（请求、数据端口换地址的那几项用）

/** 在 127.0.0.1 上听一个随便挑的端口，每进来一条连接就在另一条线上交给 serve（读、写、关都是它的事） */
private class MiniServer(private val serve: (Socket) -> Unit) {
    private val server = ServerSocket(0, 16, InetAddress.getByName("127.0.0.1"))
    private val count = AtomicInteger(0)

    val port: Int get() = server.localPort

    /** 进来过几条连接 */
    val hits: Int get() = count.get()

    init {
        Thread({
            while (true) {
                val s = try {
                    server.accept()
                } catch (e: IOException) {
                    break
                }
                count.incrementAndGet()
                Thread({ runCatching { serve(s) } }, "kit-tests.conn").apply { isDaemon = true }.start()
            }
        }, "kit-tests.accept").apply { isDaemon = true }.start()
    }
}

/** 一个没人听的端口（连它马上就是连不上） */
private fun closedPort(): Int = ServerSocket(0, 1, InetAddress.getByName("127.0.0.1")).use { it.localPort }

/** 一条连接上读到换行为止的一行（不带换行）；对面关了、太长了就是读到的那些 */
private fun sockLine(s: Socket): String {
    val out = ByteArrayOutputStream()
    val input = s.getInputStream()
    while (out.size() < 4096) {
        val c = try {
            input.read()
        } catch (e: IOException) {
            -1
        }
        if (c < 0 || c == 10) break
        out.write(c)
    }
    return String(out.toByteArray(), Charsets.UTF_8)
}

/** 读完一个 HTTP 请求（头，加上 Content-Length 那么长的内容） */
private fun sockRequest(s: Socket) {
    val input = s.getInputStream()
    val head = ByteArrayOutputStream()
    var tail = 0 // 最后读到的四个字节
    while (head.size() < 65536 && tail != 0x0D0A0D0A) {
        val c = input.read()
        if (c < 0) break
        head.write(c)
        tail = (tail shl 8) or c
    }
    val lines = String(head.toByteArray(), Charsets.ISO_8859_1).lowercase().split("\r\n")
    var left = lines.firstOrNull { it.startsWith("content-length:") }?.substring(15)?.trim()?.toIntOrNull() ?: 0
    val buf = ByteArray(4096)
    while (left > 0) {
        val n = input.read(buf, 0, minOf(left, buf.size))
        if (n <= 0) break
        left -= n
    }
}

private fun sockSay(s: Socket, text: String) {
    runCatching {
        val out = s.getOutputStream()
        out.write(utf8(text))
        out.flush()
    }
}

/** 回一个 200，内容是这段 JSON */
private fun sockHTTP(s: Socket, json: String) {
    sockSay(s, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: " + utf8(json).size + "\r\nConnection: close\r\n\r\n" + json)
}

/** 像数据端口那样：读开场白、记下来，回 reply 给的那一行，过一会儿断开 */
private fun relayish(s: Socket, heard: MutableList<String>, reply: (String) -> String) {
    val line = sockLine(s)
    heard.add(line)
    sockSay(s, reply(line))
    Thread.sleep(400)
    s.close()
}

/** 开场白里的随机数（CCA-RELAY/1 view 票据 随机数 证明） */
private fun relayNonce(line: String): String = line.split(" ").filter { it.isNotEmpty() }.getOrNull(3) ?: ""

/** 入口（Route.kt）、请求和数据端口换地址：和 Swift 的 KitTests 最后那几段一项对一项 */
private fun entryChecks(v: Map<String, Any?>) {
    // ---- 服务器有几个地址时的先后和记性。和 cca 的 cli/src/cmd/team/route.rs 的测试是同一组数
    val a = "https://a.example.com:18443"
    val b = "https://b.example.com:18445"
    val c = "https://192.0.2.10:18445"
    val all = listOf(a, b, c)

    fun rec(url: String, vararg down: Triple<String, Long, Long>): RouteRec =
        RouteRec(url, 5L, down.associate { it.first to RouteRec.Down(it.second, it.third) })
    val hp = Routes.hostPort("https://[2001:db8::1]:443/")
    val odd = listOf(
        "", "b.example.com", "b.example.com:0", "b.example.com:65536", "b.example.com:123456", "b example.com:1", "-b.example.com:1",
        "b.example.com-:1", "[::1:443", "[zz::1]:443", "https://b.example.com:1", "b.example.com:1/", "例.example.com:1",
        "a".repeat(76) + ":1234",
    )
    val many = (0..Routes.altMax).map { "192.0.2.$it:18445" }
    check(
        Routes.entryURL("b.example.com:18445") == b && Routes.entryURL("[2001:db8::1]:443") == "https://[2001:db8::1]:443" &&
            Routes.entryURL("192.0.2.10:00443") == "https://192.0.2.10:443" && odd.all { Routes.entryURL(it) == null } &&
            Routes.hostPort(b) == ("b.example.com" to 18445) && hp == ("2001:db8::1" to 443) &&
            Routes.hostPort("https://b.example.com") == null && Routes.hostPort("https://b.example.com:0") == null &&
            Routes.hostPort("http://b.example.com:18445") == null && Routes.entryText("$b/") == "b.example.com:18445" &&
            listOf(1L, 2L, 3L, 6L, 7L, 60L).map { Routes.rest(it) } == listOf(1800L, 3600L, 7200L, 57600L, 86400L, 86400L) &&
            Routes.entryURLs(listOf("b.example.com:18445", "a.example.com:18443", "nope", "b.example.com:18445", "192.0.2.10:18445"), a) ==
            listOf(b, c) &&
            Routes.entryURLs(many, a).size == Routes.altMax,
        "入口的地址：主机:端口 的样子（和 cca 认的一样）、歇多久、重复的和服务器自己的不要、最多 8 个",
    )
    // 机器 1 连不上服务器 A、连得上入口 B：先试 A（没通）、B 通了；以后先走 B，A 歇够了再试一次，还不通就歇得更久
    val fresh = RouteRec()
    val r1 = Routes.settled(all, fresh, b, listOf(a), 100L)
    val r2 = r1?.let { Routes.settled(all, it, b, listOf(a), 1900L) }
    val r3 = r2?.let { Routes.settled(all, it, a, emptyList(), 6000L) }
    check(
        Routes.order(all, fresh, 100L) == all && r1 == RouteRec(b, 100L, mapOf(a to RouteRec.Down(1L, 100L))) &&
            r1?.let { Routes.order(all, it, 200L) } == listOf(b, c, a) && r1?.let { Routes.settled(all, it, b, emptyList(), 200L) } == null &&
            r1?.let { Routes.order(all, it, 100L + 1799L) } == listOf(b, c, a) && r1?.let { Routes.order(all, it, 100L + 1800L) } == listOf(a, b, c) &&
            r2 == RouteRec(b, 100L, mapOf(a to RouteRec.Down(2L, 1900L))) &&
            r2?.let { Routes.order(all, it, 1900L + 3599L) } == listOf(b, c, a) && r2?.let { Routes.order(all, it, 1900L + 3600L) } == listOf(a, b, c) &&
            r3 == RouteRec(a, 6000L) && r3?.let { Routes.order(all, it, 6001L) } == all,
        "先后跟着通的那个走：连不上的歇 30 分钟、再不通加倍，歇够了先试服务器自己的地址，它通了就回到直连",
    )
    // 一个都不通（断网）：全试一遍，各记一次；还歇着时再试不重复记；网好了上次通的那个先
    val r = rec(b, Triple(a, 3L, 1000L))
    val off = Routes.settled(all, r, null, listOf(b, c, a), 1100L)
    check(
        Routes.order(all, r, 1100L) == listOf(b, c, a) && off == rec(b, Triple(a, 3L, 1000L), Triple(b, 1L, 1100L), Triple(c, 1L, 1100L)) &&
            off?.let { Routes.order(all, it, 1200L) } == listOf(b, a, c) &&
            off?.let { Routes.settled(all, it, null, listOf(b, a, c), 1200L) } == null &&
            off?.let { Routes.settled(all, it, b, emptyList(), 1300L) } == rec(b, Triple(a, 3L, 1000L), Triple(c, 1L, 1100L)) &&
            off?.let { Routes.order(all, it, 10L) } == listOf(a, b, c),
        "一个都不通：各记一次，还歇着时再试不重复记，都歇着时上次通的先；钟被往回拨了的不算歇着",
    )
    // 地址换了（管理员去掉了一个入口、服务器搬了）：不在名单里的记录清掉，上次通的不在了就照名单的先后
    val old = rec(b, Triple(a, 1L, 100L), Triple(c, 2L, 100L))
    val o2 = Routes.settled(listOf(a, c), old, c, emptyList(), 200L)
    check(
        Routes.order(listOf(a, c), old, 200L) == listOf(a, c) && o2 == RouteRec(c, 200L, mapOf(a to RouteRec.Down(1L, 100L))) &&
            o2?.let { Routes.settled(listOf(a, c), it, b, listOf(b), 300L) } == null &&
            o2?.let { Routes.order(emptyList(), it, 300L) } == emptyList<String>(),
        "地址换了：不在名单里的记录清掉、通了没通都不记，上次通的不在了照名单的先后",
    )
    // 存着的那一份：入口和两条路各记各的；坏了的当没记过
    val net = ServerNet(listOf(b, c), RouteRec(b, 100L, mapOf(a to RouteRec.Down(1L, 100L))), RouteRec(c, 7L))
    val stored = """{"v":1,"alt":["https://b.example.com:18445","http://x.example.com:1","https://b.example.com:18445",7,"https://c.example.com"],""" +
        """"api":{"url":"u","at":"x","down":{"a":{"n":0,"at":1},"b":{"n":2,"at":9},"c":7}},"relay":[]}"""
    val read = ServerNet.of(utf8(stored))
    check(
        ServerNet.of(net.data) == net && !net.isEmpty && ServerNet.of(null).isEmpty && ServerNet.of(utf8("{")).isEmpty &&
            ServerNet.of(utf8("""{"v":2,"alt":["https://b.example.com:18445"]}""")).isEmpty &&
            read.alt == listOf(b) && read.api == RouteRec("u", 0L, mapOf("b" to RouteRec.Down(2L, 9L))) && read.relay == RouteRec(),
        "存着的入口和先后：写出去读回来一样；坏了的、别的版本的当没记过，样子不对的地址、记录不要",
    )

    // Team 的 entries、via（status.rs 的 team_of）
    fun team(e: Any?, via: Any?): HostTeam? {
        val j = HashMap<String, Any?>()
        j["name"] = "T"
        j["role"] = "member"
        j["state"] = "ok"
        if (e != null) j["entries"] = e
        if (via != null) j["via"] = via
        return HostTeam.fromJson(j)
    }
    val t = team(listOf("a.example.com:18445", " a.example.com:18445 ", "b.example.com:1\u0007", 5L, ""), "b.example.com:1")
    check(
        t?.entries == listOf("a.example.com:18445", "b.example.com:1") && t?.via == "b.example.com:1" &&
            team(listOf("a.example.com:18445"), "c.example.com:1")?.via == null &&
            team(emptyList<Any?>(), "a.example.com:1")?.let { it.entries == emptyList<String>() && it.via == null } == true &&
            team(null, "a.example.com:18445")?.let { it.entries == null && it.via == null } == true &&
            team("a.example.com:1", null)?.entries == null &&
            team((1..12).map { "192.0.2.$it:18445" }, null)?.entries?.size == 8,
        "Team 的 entries、via：清理过、不重复、最多 8 个；via 不在入口里的不算；没有 entries（用不了入口、旧版的宿主）是 nil",
    )

    // ---- 请求换地址（Requester.post，和 cca 的 hub_curl 一个规矩）：只有确实没发出去的才换下一个地址
    val server = ServerRef.of("https://127.0.0.1:9", emptyList())
    val me = Identity.of(Identity.generate())
    if (server != null && me != null) {
        val ok = MiniServer { s ->
            sockRequest(s)
            sockHTTP(s, """{"ok":true,"who":"ok"}""")
            s.close()
        }
        // 收下了请求、过一阵才回话（服务器替 pair_get 等着的时候就是这样）
        val slow = MiniServer { s ->
            sockRequest(s)
            Thread.sleep(1500)
            sockHTTP(s, """{"ok":true,"who":"slow"}""")
            s.close()
        }
        // 收下了请求、不回话就断了
        val drop = MiniServer { s ->
            sockRequest(s)
            s.close()
        }
        // 接了不说话：TLS 的握手完不成
        val stall = MiniServer { s ->
            Thread.sleep(4000)
            s.close()
        }
        val settledTo = AtomicReference<Pair<String?, List<String>>?>(null)

        // 照这个先后发一个请求：说了什么、用了几秒
        fun ask(order: List<String>): Pair<String, Double> {
            val req = Requester(server, me, Requester.Book(order = { order }, settle = { good, failed -> settledTo.set(good to failed) }))
            req.connectWait = 0.5
            req.plain = true
            val began = monotonic()
            val said = try {
                "who " + (req.post("ping", emptyMap())["who"] as? String ?: "")
            } catch (e: Exception) {
                "fail " + ((e as? RemoteFailure)?.code ?: "error")
            }
            return said to monotonic() - began
        }

        fun at(scheme: String, port: Int): String = "$scheme://127.0.0.1:$port"
        val dead = at("https", closedPort())
        val hung = at("https", stall.port)
        val good = at("http", ok.port)
        val q1 = ask(listOf(dead, hung, good))
        check(
            q1.first == "who ok" && q1.second < 3.5 && ok.hits == 1 && settledTo.get() == (good to listOf(dead, hung)),
            "请求换地址：连不上的、握手完不成的（连接的那一段等到点就换）不算发出去了，换下一个；通了的、没通的都记下：$q1 ${settledTo.get()}",
        )
        val late = at("http", slow.port)
        val q2 = ask(listOf(late, good))
        check(
            q2.first == "who slow" && q2.second > 1.2 && ok.hits == 1 && slow.hits == 1 && settledTo.get() == (late to emptyList<String>()),
            "请求发出去了、回话来得慢：等它，不换地址重发（连接的那一段到点了也不叫停）：$q2 ${settledTo.get()}",
        )
        val q3 = ask(listOf(at("http", drop.port), good))
        check(
            q3.first == "fail unreachable" && ok.hits == 1 && settledTo.get() == (null to emptyList<String>()),
            "请求发出去了、没等到回话：说不准服务器收没收到，不换地址重发：$q3 ${settledTo.get()}",
        )
    }

    // ---- 数据端口换地址（Link，和 cca 的 dial 一个规矩）：没到中转的换下一个，中转回了话就是结果
    jsonObject(v["chan"])?.let { ch ->
        fun chan(): Channel? =
            Channel.create(hx(ch["p"]), ch["pid"] as? String ?: "", ch["sid"] as? String ?: "", ch["fph"] as? String ?: "", ch["fpv"] as? String ?: "")
        val tid = "0123456789abcdef".repeat(2)
        val tkey = ByteArray(32) { 7 }
        val heard: MutableList<String> = Collections.synchronizedList(ArrayList<String>()) // 各个地址听到的开场白
        val good = MiniServer { s -> relayish(s, heard) { relayLine(tid, tkey, relayNonce(it)).second + "\n" } }
        val entryish = MiniServer { s -> relayish(s, heard) { "CCA-ENTRY/1 ERR unknown\n" } }
        val hangup = MiniServer { s -> s.close() }
        val nohost = MiniServer { s -> relayish(s, heard) { "CCA-RELAY/1 ERR nohost\n" } }

        fun target(port: Int, url: String): Link.Target = Link.Target("127.0.0.1", port, url)
        chan()?.let { far ->
            val routedTo = AtomicReference<Pair<String?, List<String>>?>(null)
            val l = Link(
                listOf(target(closedPort(), "u0"), target(entryish.port, "u1"), target(hangup.port, "u2"), target(good.port, "u3")),
                Link.Route.Relay(tid, tkey), far, 80, 24, false, null, SerialQueue("kit-tests.dial"), Link.Events(),
                routed = { ok, failed -> routedTo.set(ok to failed) },
            )
            l.start()
            val until = monotonic() + 15
            while (routedTo.get() == null && monotonic() < until) Thread.sleep(2)
            val nonces = synchronized(heard) { heard.toList() }.map { relayNonce(it) }
            check(
                routedTo.get() == ("u3" to listOf("u0", "u1", "u2")) && nonces.size == 2 && nonces.toSet().size == 2 && good.hits == 1,
                "数据端口换地址：连不上的、对面是入口说转不了的、接了就断的换下一个（每个地址一句新的开场白），中转回了 OK 的就是它：${routedTo.get()} $nonces",
            )
            l.detach()
        }
        chan()?.let { far ->
            val routedTo = AtomicReference<Pair<String?, List<String>>?>(null)
            val closed = AtomicReference<String?>(null)
            val l = Link(
                listOf(target(nohost.port, "u0"), target(good.port, "u1")),
                Link.Route.Relay(tid, tkey), far, 80, 24, false, null, SerialQueue("kit-tests.dial2"), Link.Events(close = { closed.set(it) }),
                routed = { ok, failed -> routedTo.set(ok to failed) },
            )
            l.start()
            val until = monotonic() + 15
            while (closed.get() == null && monotonic() < until) Thread.sleep(2)
            check(
                closed.get() == "nohost" && routedTo.get() == ("u0" to emptyList<String>()) && good.hits == 1,
                "中转回了话（宿主这会儿不在）就是结果：不换地址再试，这条路记成通的：${closed.get()} ${routedTo.get()}",
            )
        }
    }
}

/** 代理中转（Relay.kt；辅助程序 ops.rs 的 Op::Relay）：和 Swift 的 KitTests 一项对一项 */
private fun relayChecks() {
    fun mp(op: ManageOp): String? = op.payload?.let { String(it, Charsets.UTF_8) }
    val r = HostRelay.Place.Router
    val l = HostRelay.Place.Local
    check(
        mp(ManageOp.RelayUse(r, "9e6c92")) == """{"v":1,"op":"relay","w":"router","n":"9e6c92"}""" &&
            mp(ManageOp.RelayUse(l, HostRelay.direct)) == """{"v":1,"op":"relay","w":"local","n":"direct"}""" &&
            mp(ManageOp.RelayPrefer(l)) == """{"v":1,"op":"relay_prefer","w":"local"}""" &&
            mp(ManageOp.RelaySpeed(l, "9e6c92")) == """{"v":1,"op":"relay_speed","w":"local","n":"9e6c92"}""" &&
            mp(ManageOp.RelayIPs(r, "9e6c92", listOf("192.0.2.1", "2001:db8::1"))) ==
            """{"v":1,"op":"relay_ip","w":"router","n":"9e6c92","ips":["192.0.2.1","2001:db8::1"]}""" &&
            mp(ManageOp.RelayIPs(r, "9e6c92", emptyList())) == """{"v":1,"op":"relay_ip","w":"router","n":"9e6c92","ips":[]}""" &&
            mp(ManageOp.RelayTest(r)) == """{"v":1,"op":"relay_test","w":"router"}""" &&
            mp(ManageOp.RelayUse(r, "SG-CF")) == null && mp(ManageOp.RelayUse(r, "9E6C92")) == null &&
            mp(ManageOp.RelaySpeed(r, HostRelay.direct)) == null && mp(ManageOp.RelayIPs(r, "x", emptyList())) == null &&
            mp(ManageOp.RelayIPs(r, "9e6c92", listOf("relay.example.com"))) == null &&
            mp(ManageOp.RelayIPs(r, "9e6c92", (1..11).map { "192.0.2.$it" })) == null,
        "MANAGE：代理中转（换、优先用这个 Team 的、测速、填优选 IP、测延迟；代号不对的、不是 IP 地址的、多于 10 个的不发）",
    )
    check(
        ManageWait.timeout(ManageOp.RelaySpeed(l, "9e6c92")) == 90.0 && ManageWait.timeout(ManageOp.RelayTest(l)) == 90.0 &&
            ManageWait.timeout(ManageOp.RelayUse(l, "9e6c92")) == 30.0 && ManageWait.timeout(ManageOp.Cost) == 30.0,
        "测速、测延迟多等一会儿：没测成的原因、测出来的延迟只在回话里",
    )
    // 不是 IP 地址的：例子都用写文档的地址段（tests/android_kit.rs 的 no_keys_or_addresses 不让 android/ 下有像真实地址的四段数字），
    // 组播的没有写文档用的，拼出来
    val bad = listOf(
        "192.0.2", "192.0.2.1.5", "192.0.2.01", "192.0.2.256", "192.0.2.x", "example.com", "0.0.0.0", listOf(224, 0, 0, 1).joinToString("."),
        "1:2", ":::", "1::2::3", "12345::", "::", "ff02::1", "fe80::1%en0", "1:2:3:4:5:6:7:8:9", "1::2:3:4:5:6:7:8", "192.0.2.1 x",
    )
    check(
        HostRelay.ips("192.0.2.1 192.0.2.2，2001:db8::1、192.0.2.1\n") == listOf("192.0.2.1", "192.0.2.2", "2001:db8::1") &&
            HostRelay.ips(" ") == emptyList<String>() && HostRelay.ips("::1;192.0.2.9") == listOf("::1", "192.0.2.9") &&
            HostRelay.ips("1:2:3:4:5:6:7:8") == listOf("1:2:3:4:5:6:7:8") && bad.all { HostRelay.ips(it) == null } &&
            HostRelay.ips((1..10).joinToString(",") { "192.0.2.$it" })?.size == 10 &&
            HostRelay.ips((1..11).joinToString(",") { "192.0.2.$it" }) == null,
        "优选 IP 的写法（空格、逗号、顿号隔开，重复的只留一个；有一个不是 IP 地址、多于 10 个时不认）",
    )
}

/** 只在内存里的配对表和密钥 */
private class MemStore : RemoteStore {
    private val secrets = HashMap<String, ByteArray>()
    private var peers: ByteArray? = null

    override fun secret(key: String): ByteArray? = secrets[key]

    override fun setSecret(key: String, value: ByteArray?) {
        if (value != null) secrets[key] = value else secrets.remove(key)
    }

    override fun peersData(): ByteArray? = peers

    override fun setPeersData(data: ByteArray) {
        peers = data
    }
}

/**
 * 会话共享（Share.kt）：MANAGE 的四样（和辅助程序 ops.rs 的 Op::parse 认的一样）、MANAGED 的回话（share_reply、share_done），配对表里别人共享来的
 * 那几项。和 Swift 的 KitTests 一项对一项
 */
private fun shareChecks(v: Map<String, Any?>, macc: String, macc2: String) {
    fun mp(op: ManageOp): String? = op.payload?.let { String(it, Charsets.UTF_8) }
    val s1 = "ab".repeat(16)
    val s2 = "cd".repeat(16)
    check(
        mp(ManageOp.ShareList(s1)) == """{"v":1,"op":"share_list","sid":"$s1"}""" && mp(ManageOp.Unshare(s2)) == """{"v":1,"op":"unshare","id":"$s2"}""",
        "MANAGE：看会话共享给了谁、停止一个共享",
    )
    check(
        mp(ManageOp.Share(s1, listOf(macc, macc2), false, ShareLife.End, false)) ==
            """{"v":1,"op":"share","sid":"$s1","to":["$macc","$macc2"],"on":false,"for":"end"}""" &&
            mp(ManageOp.Share(s1, listOf(macc), true, ShareLife.Week, true)) ==
            """{"v":1,"op":"share","sid":"$s1","to":["$macc"],"on":true,"for":"7d","g":"remote_share"}""",
        "MANAGE：共享给 Team 里的设备（给谁、能不能操作、多久都写着；同意了带 g）",
    )
    check(
        mp(ManageOp.ShareLink(s1, ShareLife.HalfHour, false)) == """{"v":1,"op":"share_link","sid":"$s1","for":"30m"}""" &&
            mp(ManageOp.ShareLink(s1, ShareLife.Day, true)) == """{"v":1,"op":"share_link","sid":"$s1","for":"1d","g":"remote_share"}""",
        "MANAGE：给 Team 外面的人一个链接（同意了带 g）",
    )
    val nine = (0..8).map { "000000000000000$it" }
    val bad = listOf(
        ManageOp.ShareList("abababab"), ManageOp.ShareList(s1.uppercase()), ManageOp.Unshare(macc), ManageOp.ShareLink("x", ShareLife.Hour, false),
        ManageOp.ShareLink(s1, ShareLife.End, true), ManageOp.ShareLink(s1, ShareLife.Week, true),
        ManageOp.Share(s1, emptyList(), false, ShareLife.End, false), ManageOp.Share(s1, nine, false, ShareLife.End, false),
        ManageOp.Share(s1, listOf(macc, macc), false, ShareLife.End, false), ManageOp.Share(s1, listOf("home-mini"), false, ShareLife.End, false),
        ManageOp.Share(s1, listOf(macc), false, ShareLife.HalfHour, false), ManageOp.Share("x", listOf(macc), true, ShareLife.End, true),
    )
    check(
        bad.all { it.payload == null } && mp(ManageOp.Share(s1, nine.take(8), false, ShareLife.End, false)) != null,
        "MANAGE：会话、设备、共享的编号样子不对的，一台都没说、重复、超过 8 台的，链接到会话结束、超过一天的都不发",
    )
    check(
        ManageWait.timeout(ManageOp.Share(s1, listOf(macc), false, ShareLife.End, false)) == 90.0 &&
            ManageWait.timeout(ManageOp.ShareLink(s1, ShareLife.Hour, false)) == 90.0 && ManageWait.timeout(ManageOp.ShareList(s1)) == 30.0 &&
            ManageWait.timeout(ManageOp.Unshare(s1)) == 30.0,
        "共享要问 Team 的服务器：多等一会儿",
    )

    val given = mapOf(
        "id" to s2, "kind" to "team", "name" to "home-mini", "access" to "control", "state" to "ok", "since_epoch" to 1794000000L,
        "until_epoch" to null, "watching" to true, "member" to macc,
    )
    val open = mapOf(
        "id" to s1, "kind" to "link", "name" to "", "access" to "view", "state" to "waiting", "since_epoch" to 1794000000L,
        "until_epoch" to 1794000600L, "watching" to false,
    )
    val mine = SessionShare(s2, outside = false, name = "home-mini", control = true, watching = true, member = macc)
    val link = SessionShare(s1, outside = true, name = "", waiting = true, until = 1794000600.0)
    fun read(j: Map<String, Any?>): ShareReply? = ShareReply.parse(Json.bytes(j + ("v" to 1L)))
    fun said(j: Map<String, Any?>): ShareReply? = read(j + ("ok" to true))
    fun row(id: String, name: String, seen: Any?): Map<String, Any?> = mapOf("id" to id, "name" to name, "seen_age" to seen)
    val listed = mapOf(
        "team" to "Team A", "members" to listOf(row(macc, "home-mini", 12.5), row(macc2, " \u0007", null), row("X", "编号不对的", 1L)), "more" to 2L,
        "shares" to listOf(given, open, mapOf("id" to "x")), "error" to null,
    )
    check(
        said(mapOf("share" to listed)) == ShareReply.Listed(
            SessionSharing(
                "Team A", listOf(ShareMember(macc, "home-mini", 12.5), ShareMember(macc2, macc2)), more = 2, shares = listOf(mine, link),
            ),
        ),
        "MANAGED：能共享给谁、现在共享给了谁（编号不对的不要，没有名字的拿编号当名字）",
    )
    val unknown = mapOf("team" to null, "members" to null, "more" to 0L, "shares" to emptyList<Any?>(), "error" to " 服务器要\u001b更新 ")
    check(
        said(mapOf("share" to unknown)) == ShareReply.Listed(SessionSharing(null, null, shares = emptyList(), error = "服务器要更新")) &&
            said(mapOf("share" to mapOf("team" to "Team A", "members" to emptyList<Any?>()))) == null && said(mapOf("share" to 5L)) == null,
        "MANAGED：没问到能共享给谁（原因清理过）；没说共享给了谁的不认",
    )
    val odd = SessionShare.fromJson(
        mapOf("id" to s1, "kind" to "guest", "name" to "a\u202eb", "access" to "control", "state" to "ok", "until_epoch" to -5L, "member" to macc),
    )
    check(
        odd == SessionShare(s1, outside = true, name = "ab") && !SessionShare(s1, outside = true, name = "", control = true).control,
        "共享的一项：不说是 Team 里的都当外面的，外面的写着能操作也只能看",
    )
    check(
        said(mapOf("text" to " 已经共享给「home-mini」（能操作）\u0007", "shares" to listOf(given))) ==
            ShareReply.Done("已经共享给「home-mini」（能操作）", listOf(mine), null) &&
            said(mapOf("text" to "已经停止共享")) == ShareReply.Done("已经停止共享", null, null) && said(mapOf("pending" to true)) == ShareReply.Pending,
        "MANAGED：共享好了、停了（会话已经不在了的没有 shares）、一时没做完",
    )
    val links = objects(v["links"])
    fun linked(share: Boolean): String = links.firstOrNull { jsonBool(it["share"]) == share }?.get("link") as? String ?: ""
    val url = linked(true)
    check(
        said(mapOf("text" to "共享链接好了", "link" to url, "id" to s1, "until" to 1794000600L, "shares" to listOf(open))) ==
            ShareReply.Done("共享链接好了", listOf(link), SharedLink(s1, url, 1794000600.0)) &&
            linked(false).isNotEmpty() && said(mapOf("text" to "", "link" to linked(false), "id" to s1, "shares" to emptyList<Any?>())) == null &&
            said(mapOf("text" to "", "link" to "https://example.com/", "id" to s1, "shares" to emptyList<Any?>())) == null &&
            said(mapOf("text" to "", "link" to url, "shares" to emptyList<Any?>())) == null,
        "MANAGED：开好的链接；不是共享链接的（配对的、别的网址）、没有编号的不认",
    )
    fun ask(item: String): ShareReply? = read(
        mapOf(
            "ok" to false, "code" to "consent", "item" to item, "title" to "共享给 Team 外面的人", "question" to "给一个只能看的链接吗？",
            "detail" to "长".repeat(700), "text" to "要先同意",
        ),
    )
    check(
        ask("remote_share") == ShareReply.Consent("共享给 Team 外面的人", "给一个只能看的链接吗？", "长".repeat(600)) &&
            ask("remote_pair") == ShareReply.Refused("host_consent", ""),
        "MANAGED：要先同意的（说明最多 600 个字）；问的不是共享的不替它同意",
    )
    check(
        read(mapOf("ok" to false, "code" to "no_share", "text" to "这个共享已经没有了：刷新一下")) ==
            ShareReply.Refused("no_share", "这个共享已经没有了：刷新一下") && ShareReply.parse(utf8("好了")) == null,
        "MANAGED：没做的原因；样子不对的不认",
    )

    // 配对表：别人共享来的那几项和配对的分开，到点了的不算；没有 share 的旧文件照样读
    val store = MemStore()
    val now = nowEpoch()
    val server = ServerRef.of("https://192.0.2.10:18443", emptyList())!!
    val other = ServerRef.of("https://192.0.2.11:18443", emptyList())!!
    store.setPeersData(
        utf8("""[{"pid":"$s1","fp":"SHA256:a","name":"box","at":1794000000.5,"server":{"url":"https://192.0.2.10:18443","pins":[]}}]"""),
    )
    val client = RemoteClient(store, "x")
    val box = Peer(s1, "SHA256:a", "box", 1794000000.5, server, null)
    check(client.peers() == listOf(box) && client.shares().isEmpty(), "以前的配对表（没有 share）照样读：都是配对的")
    val lent = Peer(s2, "SHA256:b", "build-mac", now, other, "Team A", PeerShare(s1, now + 600))
    val over = Peer(macc + macc, "SHA256:b", "build-mac", now, other, "Team A", PeerShare(s2, now - 1))
    store.setPeersData(Json.bytes(listOf(lent, box, over).map { it.toJson() }))
    store.setSecret("p $s1", ByteArray(32) { 1 })
    store.setSecret("p $s2", ByteArray(32) { 2 })
    check(
        client.peers() == listOf(box) && client.shares() == listOf(lent) && client.servers() == listOf(server) &&
            client.noteKeys().map { it.pid } == listOf(s1),
        "别人共享来的会话不算配对的机器（不登记推送、不拿它的通知密钥）；到点了的不算",
    )
    val att = Attachment(client, lent, s1, 80, 24, readOnly = false)
    val why = try {
        client.link(lent, s2, 80, 24, readOnly = false, queue = SerialQueue("kit-tests.share"), events = Link.Events())
        "?"
    } catch (e: RemoteFailure) {
        e.code
    }
    check(att.readOnly && why == "no_session", "别人共享来的：总是只看，只接得了那一个会话（别的不去问服务器）")
}

/**
 * 起会话时选项目（Projects.kt；辅助程序的 dirs.rs、launch.rs 的 Ask::parse）：回话（rows 是 kit::spec 出的）、问的那一帧、选的文件夹、怎么分组。tid、dg 是模板的
 * 编号、摘要
 */
private fun projectChecks(rows: List<Map<String, Any?>>, tid: String, dg: String) {
    for (row in rows) {
        val payload = hx(row["payload_hex"])
        val want: ProjectsResult? = jsonObject(row["want"])?.let { x ->
            if (jsonBool(x["ok"]) == true) {
                ProjectsResult.Listed(
                    LaunchProjects(
                        jsonStrings(x["roots"]) ?: emptyList(), jsonStrings(x["dirs"]) ?: emptyList(), (jsonInt(x["recent"]) ?: -1L).toInt(),
                        jsonInt(x["more"]) ?: -1L, jsonBool(x["part"]) == true,
                    ),
                )
            } else {
                ProjectsResult.Refused(x["code"] as? String ?: "", x["text"] as? String ?: "")
            }
        }
        val got = ProjectsResult.parse(payload)
        check(got == want, "能选的项目 ${str(payload).take(80)}：${got}")
    }
    val projectsAsk = utf8("""{"v":1,"dirs":true}""")
    check(
        LaunchAsk.payload(tid, dg, 80, 24, "好", "89abcdef01234567", "~/网站 \"a\\b\"", true)?.let { str(it) } ==
            """{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"l":"好","a":"89abcdef01234567","d":"~/网站 \"a\\b\"","rv":true}""" &&
            eq(LaunchAsk.projects, byteArrayOf(Frame.launch.toByte()) + u32be(projectsAsk.size) + projectsAsk),
        "LAUNCH 选的项目：d 放在账号后面、rv 前面；问能选哪些的那一帧",
    )
    val longDir = { c: String, n: Int -> "~/" + c.repeat(n) }
    check(
        listOf("~", longDir("x", 1022), longDir("字", 340)).all { LaunchAsk.dirOK(it) } &&
            listOf("", longDir("x", 1023), longDir("字", 341), "~/a\nb").none { LaunchAsk.dirOK(it) },
        "选的文件夹：1024 个字节以内、没有控制字符",
    )
    val places = LaunchProjects(
        listOf("~/Projects", "~", "~/Projects/big"),
        listOf("~/srv/api", "~/Projects/Site", "~/Projects", "~/Projects/blog", "~/Projects/big/x", "~/notes", "/data/x"), recent = 2,
    )
    check(
        places.groups() == listOf(
            LaunchProjects.Group(null, listOf("~/srv/api", "~/Projects/Site")),
            LaunchProjects.Group("~/Projects", listOf("~/Projects", "~/Projects/blog")), LaunchProjects.Group("~", listOf("~/notes")),
            LaunchProjects.Group("~/Projects/big", listOf("~/Projects/big/x")), LaunchProjects.Group("", listOf("/data/x")),
        ),
        "能选的项目分组：最近用过的在前，再照授权目录的先后，在几个里面的算最里面那个的：${places.groups()}",
    )
    check(
        places.groups(" site ").map { it.dirs } == listOf(listOf("~/Projects/Site")) &&
            places.groups("PROJECTS").map { it.root } == listOf(null, "~/Projects", "~/Projects/big") && places.groups("没有").isEmpty(),
        "按名字找项目：不分大小写，两头的空白不算",
    )
}

/** 多账号协作的看板、判别器的偏好表（Board.kt；辅助程序 ops.rs 的 Op::parse、swarm_reply）：和 Swift 的 KitTests 一项对一项 */
private fun swarmChecks() {
    fun mp(op: ManageOp): String? = op.payload?.let { String(it, Charsets.UTF_8) }
    fun reply(j: String): SwarmReply? = SwarmReply.parse(utf8(j))
    val swid = "0123456789abcdef"
    check(
        mp(ManageOp.SwarmBoard(swid, null, null)) == """{"v":1,"op":"swarm_board","w":"0123456789abcdef"}""" &&
            mp(ManageOp.SwarmBoard(swid, 12, null)) == """{"v":1,"op":"swarm_board","w":"0123456789abcdef","f":12}""" &&
            mp(ManageOp.SwarmBoard(swid, 0, 3)) == """{"v":1,"op":"swarm_board","w":"0123456789abcdef","f":0,"e":3}""" &&
            mp(ManageOp.SwarmBoard(swid, -1, null)) == null && mp(ManageOp.SwarmBoard(swid, null, 0)) == null &&
            mp(ManageOp.SwarmBoard("0123456789ABCDEF", null, null)) == null && mp(ManageOp.SwarmBoard("x", null, null)) == null,
        "MANAGE：要看板（协作的编号不对、since 小于 0、entry 不是正数的不发）",
    )
    fun set(kind: String, models: List<String>) = ManageOp.SwarmRoute(SwarmRouteChange.Set(kind, models))
    check(
        mp(ManageOp.SwarmRoute(SwarmRouteChange.Show)) == """{"v":1,"op":"swarm_route"}""" &&
            mp(set("code", listOf("claude:fable", "agy:gemini-4-carbon"))) ==
            """{"v":1,"op":"swarm_route","c":"code","ms":["claude:fable","agy:gemini-4-carbon"]}""" &&
            mp(set("review", emptyList())) == """{"v":1,"op":"swarm_route","c":"review","ms":[]}""" &&
            mp(ManageOp.SwarmRoute(SwarmRouteChange.Reset)) == """{"v":1,"op":"swarm_route","r":true}""" &&
            mp(set("poetry", emptyList())) == null &&
            mp(set("code", listOf("claude:fable", "claude:fable"))) == null &&
            mp(set("code", (1..9).map { "codex:m$it" })) == null &&
            mp(set("code", listOf("gemini:x"))) == null && mp(set("code", listOf("claude:-x"))) == null &&
            mp(set("code", listOf("claude:a,b"))) == null && mp(set("code", listOf("fable"))) == null,
        "MANAGE：判别器的偏好表（看、改一类、回到默认的；类不认得、模型重复、多于 8 个、工具不认得、模型名用不了的不发）",
    )
    val boardReply = """{"v":1,"ok":true,"board":{"version":1,"kind":"swarm_board","id":"0123456789abcdef","latest":7,"more":2,"entries":[""" +
        """{"n":3,"at_epoch":1794000300.5,"by":"w1","tool":"codex","model":"gpt-6.2-sol","kind":"result","to":"","text":" 做完了\u0007 ","full":true,""" +
        """"who":"w1（Codex · gpt-6.2-sol）","full_text":"全文"},""" +
        """{"n":2,"at_epoch":1e12,"by":"lead","tool":"claude","model":"","kind":"task","to":"w1","text":"派活","full":"yes","who":""},""" +
        """{"n":2,"at_epoch":5,"by":"dup","kind":"post","text":"重复的编号"},{"n":0,"by":"lead","kind":"post","text":"编号不对"},""" +
        """{"n":4,"at_epoch":"x","by":"lead","kind":"weird","text":"认不出的种类当留言"}]}}"""
    check(
        reply(boardReply) == SwarmReply.Board(
            SwarmBoard.of(
                7, 2,
                listOf(
                    BoardEntry.of(2, 0.0, "lead", tool = "claude", kind = BoardEntry.Kind.Task, to = "w1", text = "派活"),
                    BoardEntry.of(
                        3, 1794000300.5, "w1", tool = "codex", model = "gpt-6.2-sol", kind = BoardEntry.Kind.Result, text = "做完了", full = true,
                        who = "w1（Codex · gpt-6.2-sol）",
                    ),
                    BoardEntry.of(4, 0.0, "lead", kind = BoardEntry.Kind.Post, text = "认不出的种类当留言"),
                ),
            ),
        ),
        "MANAGED：看板（照编号排；编号不是正整数、重复的不要，时间不在 0～1e11 里是 0，认不出的种类当留言，字清理过，看板里不带全文）",
    )
    val entryReply = """{"v":1,"ok":true,"entry":{"n":3,"at_epoch":1794000300.5,"by":"w1","tool":"codex","model":"gpt-6.2-sol","kind":"result",""" +
        """"to":"","text":"做完了","full":true,"who":"w1（Codex · gpt-6.2-sol）","full_text":"  摘要\r\n\r\n- a\u0007.rs\r- b\u202e.rs\t(改)\n  "}}"""
    check(
        reply(entryReply) == SwarmReply.Entry(
            BoardEntry.of(
                3, 1794000300.5, "w1", tool = "codex", model = "gpt-6.2-sol", kind = BoardEntry.Kind.Result, text = "做完了", full = true,
                who = "w1（Codex · gpt-6.2-sol）", fullText = "摘要\n\n- a.rs\n- b.rs\t(改)",
            ),
        ) &&
            cleanLines("x", 0) == "" && cleanLines(5, 10) == "" && cleanLines("一二三四", 2) == "一二",
        "MANAGED：一条的全文（换行、tab 留着，\\r\\n、\\r 当换行，控制字符、双向控制字符去掉，按字数截、两头的空白去掉）",
    )
    val routeReply = """{"v":1,"ok":true,"route":{"version":1,"kind":"swarm_route","custom":true,"default_since":"2026-12-10","judge":false,"kinds":[""" +
        """{"kind":"text","text":"纯文字","models":[{"tool":"agy","model":"gemini-4-carbon","label":"Antigravity · Gemini 4 Carbon"}]},""" +
        """{"kind":"code","text":"改代码","models":[{"tool":"claude","model":"fable","label":"Claude Code · Fable"},""" +
        """{"tool":"claude","model":"fable","label":"重复"},{"tool":"gemini","model":"x"},{"tool":"codex","model":"-x"}]},""" +
        """{"kind":"poetry","text":"x","models":[]}],""" +
        """"choices":[{"tool":"claude","model":"fable","label":"Claude Code · Fable"},{"tool":"agy","model":"gemini-4-carbon","label":""}]}}"""
    val fable = SwarmRouteChoice.of("claude", "fable", "Claude Code · Fable")!!
    val odd = reply("""{"v":1,"ok":true,"route":{"default_since":"2026-1-10","judge":true,"kinds":[{"kind":"vision"}],"choices":5}}""")
    check(
        reply(routeReply) == SwarmReply.Route(
            SwarmRoute.of(
                true, "2026-12-10", false,
                listOf(
                    SwarmRouteKind.of("code", "改代码", listOf(fable)),
                    SwarmRouteKind.of("text", "纯文字", listOf(SwarmRouteChoice.of("agy", "gemini-4-carbon", "Antigravity · Gemini 4 Carbon")!!)),
                ),
                listOf(fable, SwarmRouteChoice.of("agy", "gemini-4-carbon")!!),
            ),
        ) &&
            odd == SwarmReply.Route(SwarmRoute.of(false, null, true, listOf(SwarmRouteKind.of("vision", "vision", emptyList())), emptyList())) &&
            SwarmRouteChoice.of("agy", "gemini-4-carbon")?.label == "gemini-4-carbon",
        "MANAGED：偏好表（类照认得的先后、不认得的不要；模型重复、工具不认得、名字用不了的不要；日期样子不对的不认；没给说法的照原名）",
    )
    check(
        reply("""{"v":1,"ok":false,"code":"no_swarm","text":" 没有\u001b这次协作 "}""") == SwarmReply.Refused("no_swarm", "没有这次协作") &&
            reply("""{"v":1,"ok":true}""") == null && reply("""{"v":2,"ok":true,"board":{"entries":[]}}""") == null &&
            reply("""{"v":1,"ok":false,"code":"No Swarm"}""") == null &&
            reply("""{"v":1,"ok":true,"board":{"latest":3}}""") == null &&
            reply("""{"v":1,"ok":true,"board":{"entries":[],"latest":-4,"more":-1}}""") == SwarmReply.Board(SwarmBoard.of(0, 0, emptyList())),
        "MANAGED：看板、偏好表没做（原因清理过）；样子不对的、什么都没给的不认",
    )
    val ok = { m: String -> SwarmRouteChoice.modelOK(m) }
    check(
        ok("gpt-6.2-sol") && ok("claude-opus-5-5") && ok("a".repeat(64)) && ok("模型") && !ok("") && !ok("a".repeat(65)) &&
            !ok("-x") && !ok(" x") && !ok("x\u3000") && !ok("a,b") && !ok("a\u0007") && !ok("a\u202eb") && !ok("a\u00adb") &&
            !ok("\ufeffa") && !ok("a\u200b") &&
            SwarmRoute.specOK("codex:gpt-6.2-sol") && SwarmRoute.specOK("agy:a:b") && !SwarmRoute.specOK("fable") &&
            !SwarmRoute.specOK("gemini:x") && !SwarmRoute.specOK("claude:"),
        "偏好表里的模型名：1～64 个字，两头没有空白，不以 - 开头，没有逗号、控制字符、双向控制字符；「工具:模型」的工具要认得",
    )
    val host = { x: Any? ->
        val j = linkedMapOf<String, Any?>("v" to 1L, "machine" to "m")
        if (x != null) j["swarm"] = x
        HostStatus.fromJson(j, 0.0, 0.0)?.swarm
    }
    check(
        host(1L) == 1L && host(2L) == 2L && host(-2L) == 0L && host("1") == 0L && host(1.5) == 0L && host(null) == 0L,
        "账号的状态里的 swarm（那台电脑上的 cca 能开多账号协作）：不小于 0 的整数，别的、旧版的宿主不给是 0",
    )
}
