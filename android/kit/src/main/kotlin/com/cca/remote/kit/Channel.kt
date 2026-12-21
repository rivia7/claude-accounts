// 两头之间的加密通道（Channel.swift；这一头总是接入方）：握手、记录。格式照 server/README.md「远程会话的中转 → 握手、记录」
package com.cca.remote.kit

enum class ChannelError { Length, Auth, Pad, TooLong }

class ChannelException(val error: ChannelError) : Exception(error.name)

class Channel private constructor(
    private val ka: Mac,
    private val pid: ByteArray,
    private val sid: ByteArray,
    private val fps: ByteArray,
) {
    private var nv = ByteArray(0)
    private var sendSeq = 0L
    private var recvSeq = 0L
    private var out: SealKeys? = null
    private var inn: SealKeys? = null

    /** 收到的一条记录：内容、用掉的字节数 */
    class Opened(val data: ByteArray, val used: Int)

    /** 接入方 → 宿主（52 个字节）。nv：测试给定的随机数 */
    fun hello(nv: ByteArray? = null): ByteArray {
        this.nv = nv ?: random(32)
        return utf8("CR") + byteArrayOf(1, version) + this.nv + pid
    }

    /** 宿主回的 68 个字节 → 该发的确认（35 个字节）；宿主的证明不对是 null（之后什么都不该再发） */
    fun confirm(reply: ByteArray): ByteArray? {
        if (reply.size != 68 || reply[0] != 0x43.toByte() || reply[1] != 0x52.toByte() || reply[2] != 2.toByte() || reply[3] != version) {
            return null
        }
        val nh = reply.copyOfRange(4, 36)
        val tagH = reply.copyOfRange(36, 68)
        val ctx = byteArrayOf(version) + pid + sid + nv + nh + fps
        if (!same(tagH, ka.mac(utf8("host$NUL"), ctx))) return null
        val tagV = ka.mac(utf8("viewer$NUL"), ctx, tagH)
        val ks = Mac(ka.mac(utf8("session$NUL"), ctx, tagH, tagV))
        fun key(name: String) = Mac(ks.mac(utf8(name)))
        out = SealKeys(key("v2h-enc"), key("v2h-mac"))
        inn = SealKeys(key("h2v-enc"), key("h2v-mac"))
        return utf8("CR") + byteArrayOf(3) + tagV
    }

    /** 一条记录：序号(8) 密文长度(2) 密文 认证(16)。明文是 长度(2) 内容 零补齐到 32 的整数倍 */
    fun seal(data: ByteArray): ByteArray {
        val o = out
        if (o == null || data.size > recordMax) throw ChannelException(ChannelError.TooLong)
        var pt = u16be(data.size) + data
        pt += ByteArray((32 - pt.size % 32) % 32)
        val seq = u64be(sendSeq)
        sendSeq++
        xorStream(o.enc, seq, pt)
        val head = seq + u16be(pt.size)
        return head + pt + o.mac.mac(head, pt).copyOf(16)
    }

    /** buf[from, to) 开头的一条记录 → (内容, 用掉的字节数)；还不够一条是 null；长度、序号、认证、补齐不对抛 ChannelException（该断开） */
    fun open(buf: ByteArray, from: Int = 0, to: Int = buf.size): Opened? {
        val i = inn ?: throw ChannelException(ChannelError.Auth)
        val count = to - from
        if (count < 10) return null
        val n = ((buf[from + 8].toInt() and 0xff) shl 8) or (buf[from + 9].toInt() and 0xff)
        if (n > recordMax + 2 + 31 || n % 32 != 0 || n == 0) throw ChannelException(ChannelError.Length)
        if (count < 26 + n) return null
        val head = buf.copyOfRange(from, from + 10)
        val ct = buf.copyOfRange(from + 10, from + 10 + n)
        val tag = buf.copyOfRange(from + 10 + n, from + 26 + n)
        if (!same(head.copyOf(8), u64be(recvSeq)) || !same(tag, i.mac.mac(head, ct).copyOf(16))) {
            throw ChannelException(ChannelError.Auth)
        }
        recvSeq++
        xorStream(i.enc, head.copyOf(8), ct)
        val size = ((ct[0].toInt() and 0xff) shl 8) or (ct[1].toInt() and 0xff)
        if (size > n - 2) throw ChannelException(ChannelError.Pad)
        for (k in 2 + size until n) if (ct[k] != 0.toByte()) throw ChannelException(ChannelError.Pad)
        return Opened(ct.copyOfRange(2, 2 + size), 26 + n)
    }

    companion object {
        const val version: Byte = 1
        const val recordMax = 16384

        /** p：配对的密钥；fpH、fpV：配对时记下的宿主（电脑）、自己的指纹。编号不是 32 个十六进制字符是 null */
        fun create(p: ByteArray, pid: String, sid: String, fpH: String, fpV: String): Channel? {
            val pidB = unhex(pid)?.takeIf { it.size == 16 } ?: return null
            val sidB = unhex(sid)?.takeIf { it.size == 16 } ?: return null
            return Channel(Mac(hmac(p, utf8("cca-remote/v1/auth"))), pidB, sidB, utf8(fpH + NUL + fpV + NUL))
        }
    }
}

// ---- 帧（记录里装的，和 cca 在一台机器上用的同一套：cli/src/cmd/remote/local.rs）

object Frame {
    const val hello = 0x01
    const val input = 0x02
    const val resize = 0x03
    const val detach = 0x04
    const val output = 0x12
    const val exit = 0x13
    const val notify = 0x16

    /** 会话现在的大小（列数、行数，和 size 一样）：新的宿主只给 HELLO 里说了能缩放的，接上时说一次（在回放前面），变了再说 */
    const val sessionSize = 0x17

    /** 远程启动（Launch.kt）：接入方 → 启动器，要起哪个模板（握手以后的头一帧，不发 HELLO）；启动器 → 接入方，起没起成（回完就断开） */
    const val launch = 0x09
    const val launched = 0x18

    /** 远程管理（Manage.kt）：接入方 → 启动器，要那台机器做哪一样；启动器 → 接入方，做没做成（回完就断开） */
    const val manage = 0x0a
    const val managed = 0x19

    /**
     * 结束会话（接入方 → 宿主，没有内容）：只在说明里说了这台手机结束得了的会话上发（SessionInfo.canEnd：能操作的配对，远程启动的、终端里起的都算）；
     * 宿主那头的转接进程只替这样的转。结束了和会话自己退出一样：宿主发 exit、关上
     */
    const val end = 0x07

    /**
     * 改别名（接入方 → 宿主，内容是别名的 UTF-8，空的是去掉；不用先 HELLO：RemoteClient.rename 握手以后头一帧就是它）、改好了（宿主 →
     * 接入方，内容是现在的别名，宿主清理过）。只在说明里说了改得了的会话上发（SessionInfo.canRename：能操作的配对、cca 3.9.5 起的宿主）
     */
    const val rename = 0x0c
    const val renamed = 0x1d

    /**
     * 贴图片（接入方 → 宿主，`总长(4) 偏移(4) 数据`，大端，HELLO 以后；一张图拆成几帧，每帧的数据最多 imageChunk）、贴上了没有
     * （宿主 → 接入方，一个字节，ImagePaste.reply）。只在说明里说了收图片的会话上发（SessionInfo.canImage）
     */
    const val image = 0x0d
    const val pasted = 0x1c

    /**
     * 会话的内容简介（宿主 → 接入方，UTF-8，宿主清理过；空的是没有）：新的宿主在 HELLO 以后说一次（在回放前面），变了再说
     * （cli/src/cmd/remote/local.rs 的 TOPIC）。终端上面那一行照它写（SessionInfo.topicText 再整理一遍）；旧的宿主不说
     */
    const val topic = 0x1b

    /**
     * 并行评审有等着定交不交给会话里的模型的意见（宿主 → 接入方，JSON：Review；空的是没有了）：新的宿主在 HELLO 以后有就说一次（在 TOPIC 后面、
     * 回放前面），变了再说；只看的也收得到（看得到终端，按钮只给能操作的）。只有 Codex、Antigravity 的会话有（cli/src/cmd/remote/local.rs 的 REVIEW）
     */
    const val review = 0x22

    /**
     * 定交不交（接入方 → 宿主，JSON `{"send":交不交,"ids":[意见的编号…]}`：ReviewDecision.payload；不用先 HELLO，宿主那头的转接进程只替能操作的
     * 配对转）、定下了没有（宿主 → 说的那一处，一个字节：ReviewDecision.reply）。local.rs 的 REVIEW_SET、REVIEWED
     */
    const val reviewSet = 0x10
    const val reviewed = 0x23

    /** 一张图片最多多大、一帧最多带多少（辅助程序的 IMAGE_MAX、IMAGE_CHUNK） */
    const val imageMax = 10 shl 20
    const val imageChunk = 256 shl 10

    /**
     * HELLO 的标志：只看；能缩放（会话和这块屏幕不一样大时缩小了画、拖着看：新的宿主一接上、这台手机打了字时照它排，别处打了字
     * 照别处排，会话多大经 sessionSize 告诉它）
     */
    const val readOnly = 1
    const val zoom = 4

    /** HELLO 的标志：回放要按写的时候的大小一段一段给（past；cli/src/cmd/remote/local.rs 的 FLAG_SIZED）。旧的宿主不认，照旧给一整段 output */
    const val sized = 8

    /**
     * 回放的一段（宿主 → 接入方，`列(2) 行(2) 输出`）：这一段是会话照这个大小时写的。只给 HELLO 里说了 sized 的，代替回放的那一个
     * output，按先后一段接一段，最后一段是会话现在的大小（local.rs 的 PAST）
     */
    const val past = 0x1f

    /**
     * RESIZE 的第 5 个字节（可以没有）里的一位：照这一处排——全屏显示时会话照这块屏幕的大小排，比电脑上的终端大也照它。
     * 只在这台手机是最后打字的那一处时算（一说要就算它打了字）；旧的宿主只看前 4 个字节（cli/src/cmd/remote/local.rs 的 FILL）
     */
    const val fill = 1
    const val max = 1 shl 20

    fun make(kind: Int, payload: ByteArray): ByteArray = byteArrayOf(kind.toByte()) + u32be(payload.size) + payload

    fun size(cols: Int, rows: Int): ByteArray = u16be(cols) + u16be(rows)

    fun validSize(cols: Int, rows: Int): Boolean = cols in 2..1000 && rows in 2..1000

    /** past 帧的内容：写的时候会话多大（不在范围里的是 null，这一段照旧画）和这一段输出；不到 4 个字节的不认 */
    fun pastPart(p: ByteArray): PastPart? {
        if (p.size < 4) return null
        val c = ((p[0].toInt() and 0xff) shl 8) or (p[1].toInt() and 0xff)
        val r = ((p[2].toInt() and 0xff) shl 8) or (p[3].toInt() and 0xff)
        return PastPart(if (validSize(c, r)) c to r else null, p.copyOfRange(4, p.size))
    }
}

/** 回放的一段（Frame.pastPart）：写的时候会话多大（列、行；不在范围里的是 null）、这一段输出 */
class PastPart(val size: Pair<Int, Int>?, val bytes: ByteArray)

/**
 * 开场白（中转那一头）：CCA-RELAY/1 <角色> <票据> <cn> <证明>，和服务器该回的那一行。角色：接入会话的是 view；Android 收直推的通知的是
 * listen（Listen.kt）
 */
fun relayLine(tid: String, tkey: ByteArray, cn: String? = null, role: String = "view"): Pair<String, String> {
    val c = cn ?: random(8).hex
    val k = Mac(tkey)
    return "CCA-RELAY/1 $role $tid $c ${k.mac(utf8("c$role$tid$c")).b64url}\n" to "CCA-RELAY/1 OK ${k.mac(utf8("s$tid$c")).b64url}"
}
