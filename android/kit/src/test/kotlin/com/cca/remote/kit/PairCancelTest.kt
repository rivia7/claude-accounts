package com.cca.remote.kit

import com.sun.net.httpserver.HttpsConfigurator
import com.sun.net.httpserver.HttpsServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test
import java.io.File
import java.net.InetSocketAddress
import java.net.URLEncoder
import java.nio.file.Files
import java.security.KeyStore
import java.security.cert.X509Certificate
import java.util.Collections
import java.util.concurrent.CountDownLatch
import java.util.concurrent.ExecutorService
import java.util.concurrent.Executors
import java.util.concurrent.TimeUnit
import javax.net.ssl.KeyManagerFactory
import javax.net.ssl.SSLContext

/**
 * 配对到一半取消（App 用 runInterruptible 跑 pair：取消是线程的中断，见 Client.kt 的 stopIfInterrupted）。对着本机的一个假服务器
 * （HTTPS，证书是 JDK 的 keytool 现做的、钉住它）：等电脑回话（pair_get）时中断，就不再往下配、不存配对，告诉服务器这次作废
 * （同一个 rid 的 pair_close）。和真的服务器的端到端在 tests/android_kit.rs
 */
class PairCancelTest {
    private class MemStore : RemoteStore {
        val secrets = HashMap<String, ByteArray>()
        var peers: ByteArray? = null

        override fun secret(key: String): ByteArray? = secrets[key]

        override fun setSecret(key: String, value: ByteArray?) {
            if (value == null) secrets.remove(key) else secrets[key] = value
        }

        override fun peersData(): ByteArray? = peers

        override fun setPeersData(data: ByteArray) {
            peers = data
        }
    }

    /** 假服务器：记下每个请求（op、内容）；pair_get 等 release 放行（最多 10 秒，和真的一样）；回的都是 {"ok":true} */
    private class Fake(dir: File) : AutoCloseable {
        val ops: MutableList<Pair<String, Map<String, Any?>>> = Collections.synchronizedList(ArrayList())
        val waiting = CountDownLatch(1)
        val release = CountDownLatch(1)
        val pin: String
        private val pool: ExecutorService = Executors.newCachedThreadPool()
        private val server: HttpsServer

        init {
            // 只给这一次测试用的钥匙文件（临时目录，测完删掉），口令随便写
            val pass = "throwaway".toCharArray()
            val file = File(dir, "server.p12")
            val keytool = File(File(System.getProperty("java.home"), "bin"), "keytool").path
            val p = ProcessBuilder(
                keytool, "-genkeypair", "-alias", "server", "-keyalg", "EC", "-groupname", "secp256r1",
                "-dname", "CN=127.0.0.1", "-validity", "2", "-storetype", "PKCS12",
                "-keystore", file.path, "-storepass", String(pass), "-keypass", String(pass),
            ).redirectErrorStream(true).start()
            val said = p.inputStream.readBytes().toString(Charsets.UTF_8)
            check(p.waitFor() == 0) { "keytool：" + said }
            val ks = KeyStore.getInstance("PKCS12")
            file.inputStream().use { ks.load(it, pass) }
            pin = pinOf((ks.getCertificate("server") as X509Certificate).encoded) ?: error("证书里找不到公钥")
            val kmf = KeyManagerFactory.getInstance(KeyManagerFactory.getDefaultAlgorithm())
            kmf.init(ks, pass)
            val tls = SSLContext.getInstance("TLS")
            tls.init(kmf.keyManagers, null, null)
            server = HttpsServer.create(InetSocketAddress("127.0.0.1", 0), 0)
            server.httpsConfigurator = HttpsConfigurator(tls)
            server.executor = pool
            server.createContext("/v1/") { ex ->
                val op = ex.requestURI.path.removePrefix("/v1/")
                ops.add(op to (jsonObject(Json.parse(ex.requestBody.readBytes())) ?: emptyMap()))
                if (op == "pair_get") {
                    waiting.countDown()
                    release.await(10, TimeUnit.SECONDS)
                }
                val out = "{\"ok\":true}".toByteArray()
                ex.responseHeaders.add("Content-Type", "application/json")
                ex.sendResponseHeaders(200, out.size.toLong())
                ex.responseBody.use { it.write(out) }
            }
            server.start()
        }

        val url: String get() = "https://127.0.0.1:" + server.address.port

        override fun close() {
            release.countDown()
            server.stop(0)
            pool.shutdownNow()
        }
    }

    private fun enc(s: String) = URLEncoder.encode(s, "UTF-8")

    @Test
    fun interruptedWhileWaitingClosesThePairing() {
        val dir = Files.createTempDirectory("pair-cancel").toFile()
        try {
            Fake(dir).use { fake ->
                val link = "cca-remote://pair?v=1&u=" + enc(fake.url) + "&p=" + enc(fake.pin) + "&c=ABCD-EFGH-JKMN-PQRS&n=box"
                val inv = PairInvite.parse(link) ?: throw AssertionError("链接认不出来：" + link)
                val store = MemStore()
                val client = RemoteClient(store, "测试手机")
                var thrown: Throwable? = null
                val t = Thread {
                    try {
                        client.pair(inv)
                    } catch (e: Throwable) {
                        thrown = e
                    }
                }
                t.start()
                assertTrue("没等到 pair_get", fake.waiting.await(60, TimeUnit.SECONDS))
                t.interrupt()
                fake.release.countDown()
                t.join(30_000)
                assertFalse("中断以后还在配", t.isAlive)
                assertTrue("应该停在中断上：" + thrown, thrown is InterruptedException)
                val ops = synchronized(fake.ops) { fake.ops.toList() }
                assertEquals(listOf("pair_put", "pair_get", "pair_close"), ops.map { it.first })
                assertEquals(ops[0].second["rid"], ops[2].second["rid"])
                assertTrue(client.peers().isEmpty())
                // 只剩这台手机在这台服务器上的身份，没有配对的密钥
                assertEquals(1, store.secrets.size)
                assertTrue(store.secrets.keys.single().startsWith("id "))
            }
        } finally {
            dir.deleteRecursively()
        }
    }
}
