// 和服务器说话（Net.swift）：签了名的请求（HTTPS，证书照二维码里的指纹钉住，和 cca 的设备一样）、进数据端口的 TCP 连接。
// 都是阻塞的：App 在后台的线程上调（Android 不让在界面的线程上联网），ccaguest 直接调
package com.cca.remote.kit

import java.io.IOException
import java.io.InputStream
import java.net.HttpURLConnection
import java.net.InetAddress
import java.net.InetSocketAddress
import java.net.MalformedURLException
import java.net.Proxy
import java.net.Socket
import java.net.URL
import java.security.KeyStore
import java.security.cert.CertificateException
import java.security.cert.X509Certificate
import java.util.concurrent.Executor
import java.util.concurrent.LinkedBlockingQueue
import javax.net.ssl.HostnameVerifier
import javax.net.ssl.HttpsURLConnection
import javax.net.ssl.SSLContext
import javax.net.ssl.SSLSocket
import javax.net.ssl.SSLSocketFactory
import javax.net.ssl.TrustManagerFactory
import javax.net.ssl.X509TrustManager

/**
 * 出了什么事：界面照 code 说话。code 是服务器说的 error（^[a-z_]{1,32}$），或者这边的：unreachable（没问到）、
 * pin（证书和二维码里的指纹对不上）、code（配对码不对）、no_pairing、no_answer、bad_peer、error
 */
data class RemoteFailure(
    val code: String,
    /** 服务器回的状态码（没问到是 0） */
    val status: Int = 0,
) : Exception(code)

// ---- 证书的公钥指纹

/** DER 的一项：标签、内容的范围 [body, end)、整项的范围 [at, end) */
private class Tlv(val tag: Int, val body: Int, val end: Int)

private fun tlv(b: ByteArray, at: Int): Tlv? {
    if (at + 2 > b.size) return null
    val tag = b[at].toInt() and 0xff
    var len = b[at + 1].toInt() and 0xff
    var head = 2
    if (len and 0x80 != 0) {
        val n = len and 0x7F
        if (n !in 1..4 || at + 2 + n > b.size) return null
        var l = 0L
        for (i in 0 until n) l = (l shl 8) or (b[at + 2 + i].toLong() and 0xff)
        if (l > Int.MAX_VALUE) return null
        len = l.toInt()
        head += n
    }
    if (at.toLong() + head + len > b.size) return null
    return Tlv(tag, at + head, at + head + len)
}

/** 证书（DER）里的 SubjectPublicKeyInfo（整项）：curl 的 --pinnedpubkey 算的就是它的 SHA-256 */
fun spki(certificate: ByteArray): ByteArray? {
    val cert = tlv(certificate, 0)?.takeIf { it.tag == 0x30 } ?: return null
    val tbs = tlv(certificate, cert.body)?.takeIf { it.tag == 0x30 } ?: return null
    var at = tbs.body
    val fields = ArrayList<Pair<Int, Tlv>>()
    while (at < tbs.end) {
        val f = tlv(certificate, at) ?: break
        fields.add(at to f)
        at = f.end
    }
    // [0] 版本（可以没有）、序列号、签名算法、签发者、有效期、主体、公钥
    val rest = if (fields.firstOrNull()?.second?.tag == 0xA0) fields.drop(1) else fields
    if (rest.size < 6 || rest[5].second.tag != 0x30) return null
    return certificate.copyOfRange(rest[5].first, rest[5].second.end)
}

fun pinOf(certificate: ByteArray): String? = spki(certificate)?.let { "sha256//" + sha256(it).b64 }

/**
 * HTTPS：有指纹时只认指纹对得上的证书（自签的，不看证书机构、名字），没有时照系统的证书机构验。
 * TLS 至少 1.2（和 iPhone 的 App 一样：照 ATS 的下限）
 */
class PinnedTrust(val pins: List<String>) {
    /** 上一次握手时证书对不上（给出 pin 这个原因，不笼统地说连不上） */
    @Volatile
    var pinFailed: Boolean = false
        private set

    val socketFactory: SSLSocketFactory
    val hostnameVerifier: HostnameVerifier

    init {
        val tm: X509TrustManager =
            if (pins.isEmpty()) {
                systemTrust()
            } else {
                object : X509TrustManager {
                    override fun checkClientTrusted(chain: Array<out X509Certificate>?, authType: String?): Unit = throw CertificateException()

                    override fun checkServerTrusted(chain: Array<out X509Certificate>?, authType: String?) {
                        val pin = chain?.firstOrNull()?.let { pinOf(it.encoded) }
                        if (pin == null || pin !in pins) {
                            pinFailed = true
                            throw CertificateException("pin")
                        }
                    }

                    override fun getAcceptedIssuers(): Array<X509Certificate> = arrayOf()
                }
            }
        val ctx = SSLContext.getInstance("TLS")
        ctx.init(null, arrayOf(tm), null)
        socketFactory = Tls12(ctx.socketFactory)
        hostnameVerifier = if (pins.isEmpty()) HttpsURLConnection.getDefaultHostnameVerifier() else HostnameVerifier { _, _ -> true }
    }

    private fun systemTrust(): X509TrustManager {
        val f = TrustManagerFactory.getInstance(TrustManagerFactory.getDefaultAlgorithm())
        f.init(null as KeyStore?)
        return f.trustManagers.filterIsInstance<X509TrustManager>().first()
    }
}

/** 只开 TLS 1.2、1.3 */
private class Tls12(private val base: SSLSocketFactory) : SSLSocketFactory() {
    private fun fix(s: Socket): Socket {
        (s as? SSLSocket)?.let { t -> t.enabledProtocols = t.enabledProtocols.filter { it == "TLSv1.2" || it == "TLSv1.3" }.toTypedArray() }
        return s
    }

    override fun getDefaultCipherSuites(): Array<String> = base.defaultCipherSuites

    override fun getSupportedCipherSuites(): Array<String> = base.supportedCipherSuites

    override fun createSocket(): Socket = fix(base.createSocket())

    override fun createSocket(s: Socket?, host: String?, port: Int, autoClose: Boolean): Socket = fix(base.createSocket(s, host, port, autoClose))

    override fun createSocket(host: String?, port: Int): Socket = fix(base.createSocket(host, port))

    override fun createSocket(host: String?, port: Int, localHost: InetAddress?, localPort: Int): Socket =
        fix(base.createSocket(host, port, localHost, localPort))

    override fun createSocket(host: InetAddress?, port: Int): Socket = fix(base.createSocket(host, port))

    override fun createSocket(address: InetAddress?, port: Int, localAddress: InetAddress?, localPort: Int): Socket =
        fix(base.createSocket(address, port, localAddress, localPort))
}

/** 发签了名的请求（POST /v1/<op>，格式见 server/README.md「请求」） */
class Requester(val server: ServerRef, val identity: Identity) {
    private val trust = PinnedTrust(server.pins)
    private val lock = Any()

    /** 这台设备的钟和服务器差多少秒（服务器说钟不准时照它的时间再发一次） */
    private var skew = 0.0

    /** 回服务器的 JSON；不是 200 抛 RemoteFailure */
    fun post(op: String, extra: Map<String, Any?>, again: Boolean = true): Map<String, Any?> {
        val ts = nowEpoch() + synchronized(lock) { skew }
        val obj = LinkedHashMap(extra)
        obj["v"] = 1
        obj["op"] = op
        obj["key"] = identity.fp
        obj["ts"] = ts
        obj["nonce"] = random(16).hex
        val body = Json.bytes(obj)
        val sig = identity.sign(body)
        val url = try {
            URL(server.url + "/v1/" + op)
        } catch (e: MalformedURLException) {
            throw RemoteFailure("error")
        }
        val status: Int
        val data: ByteArray?
        try {
            val c = url.openConnection(Proxy.NO_PROXY) as HttpsURLConnection // 和 cca 的 --noproxy 一样：不经系统设置的代理（中转是端到端加密的）
            c.sslSocketFactory = trust.socketFactory
            c.hostnameVerifier = trust.hostnameVerifier
            c.connectTimeout = TIMEOUT_MS // 服务器替 pair_get 最多等 10 秒：给得比它长；手机的网络半死不活时不一直挂着
            c.readTimeout = TIMEOUT_MS
            c.useCaches = false
            c.instanceFollowRedirects = false
            c.requestMethod = "POST"
            c.doOutput = true
            c.setRequestProperty("Content-Type", "application/json")
            c.setRequestProperty("X-Cca-Sig", utf8(sig).b64)
            c.setFixedLengthStreamingMode(body.size)
            c.outputStream.use { it.write(body) }
            status = c.responseCode
            data = (if (status >= HttpURLConnection.HTTP_BAD_REQUEST) c.errorStream else c.inputStream)?.use { readAll(it) }
        } catch (e: IOException) {
            throw RemoteFailure(if (trust.pinFailed) "pin" else "unreachable")
        }
        val j = data?.let { jsonObject(Json.parse(it)) }
        if (status == 200 && j != null && j["ok"] == true) return j
        val err = (j?.get("error") as? String)?.takeIf { ERROR_WORD.matches(it) } ?: "error"
        if (err == "clock" && again) {
            val now = jsonNumber(j?.get("now"))
            if (now != null && now.isFinite()) {
                synchronized(lock) { skew = now - nowEpoch() }
                return post(op, extra, again = false)
            }
        }
        throw RemoteFailure(err, status)
    }

    private fun readAll(s: InputStream): ByteArray = s.readBytes()

    companion object {
        const val TIMEOUT_MS = 25_000
        private val ERROR_WORD = Regex("^[a-z_]{1,32}$")
    }
}

/** 现在的时间（秒，1970 年起） */
fun nowEpoch(): Double = System.currentTimeMillis() / 1000.0

// ---- 数据端口

/**
 * 一条 TCP 连接：收到的字节、连上了、断开都经回调出来，回调在 queue 上（一个一次只跑一件事的执行器，和 Swift 的 DispatchQueue 一样）。
 * start、send、close 也只在 queue 上调。连接、读、写各在自己的线程上（阻塞的），不占着 queue
 */
class TCPStream(private val host: String, private val port: Int, private val queue: Executor) {
    var onData: ((ByteArray) -> Unit)? = null
    var onReady: (() -> Unit)? = null
    var onClose: (() -> Unit)? = null

    /** 正在连的、连上了的那一个（主机名解析出几个地址时一个个试，换一个就是新的一个）：close 关的是它 */
    @Volatile
    private var socket: Socket? = null
    private val outbox = LinkedBlockingQueue<ByteArray>()

    @Volatile
    private var closed = false
    private var started = false

    fun start() {
        if (started) return
        started = true
        if (closed) {
            queue.execute { finish() }
            return
        }
        Thread({ run() }, "cca-tcp").apply { isDaemon = true }.start()
    }

    private fun run() {
        val s = connect()
        if (s == null) {
            queue.execute { finish() }
            return
        }
        queue.execute { if (!closed) onReady?.invoke() }
        Thread({ write(s) }, "cca-tcp-w").apply { isDaemon = true }.start()
        val buf = ByteArray(64 * 1024)
        try {
            val input = s.getInputStream()
            while (true) {
                val n = input.read(buf)
                if (n < 0) break
                if (n > 0) {
                    val chunk = buf.copyOf(n)
                    queue.execute { if (!closed) onData?.invoke(chunk) }
                }
            }
        } catch (e: IOException) {
            // 断了、关了
        }
        queue.execute { finish() }
    }

    /**
     * 连上。连不上（没有网、端口不通）不等着重试，交给上面的退避。主机名解析出几个地址时一个个试：Swift 的 NWConnection 自己在 IPv6、IPv4
     * 之间换，这里照着做，手机的网络 IPv6 坏着时不至于一直连不上；不是最后一个的最多等 FALLBACK_MS 就换下一个。都连不上、关了是 null
     */
    private fun connect(): Socket? {
        val all = try {
            InetAddress.getAllByName(host)
        } catch (e: Exception) {
            return null
        }
        for ((i, a) in all.withIndex()) {
            if (closed) return null
            val s = Socket(Proxy.NO_PROXY) // 不经系统设置的代理
            socket = s
            try {
                s.tcpNoDelay = true
                s.connect(InetSocketAddress(a, port), if (i < all.lastIndex) FALLBACK_MS else Requester.TIMEOUT_MS)
                if (!closed) return s
            } catch (e: Exception) {
                // 换下一个
            }
            quietly(s)
        }
        return null
    }

    private fun write(s: Socket) {
        try {
            val out = s.getOutputStream()
            while (true) {
                val b = outbox.take()
                if (b === STOP) break
                out.write(b)
                out.flush()
            }
        } catch (e: IOException) {
            queue.execute { finish() }
        } catch (e: InterruptedException) {
            // 不用了
        }
    }

    fun send(b: ByteArray) {
        if (closed) return
        outbox.put(b)
    }

    fun close() {
        if (closed) return
        closed = true
        shut()
    }

    private fun shut() {
        outbox.put(STOP)
        socket?.let { quietly(it) }
    }

    /** 关掉（已经关了的不管） */
    private fun quietly(s: Socket) {
        try {
            s.close()
        } catch (e: IOException) {
            // 已经关了
        }
    }

    private fun finish() {
        if (!closed) {
            closed = true
            shut()
        }
        val f = onClose
        onClose = null
        f?.invoke()
    }

    private companion object {
        val STOP = ByteArray(0)

        /** 解析出几个地址时，不是最后一个的最多等这么久（毫秒）就换下一个 */
        const val FALLBACK_MS = 5_000
    }
}
