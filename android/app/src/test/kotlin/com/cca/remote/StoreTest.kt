package com.cca.remote

import com.cca.remote.kit.Json
import com.cca.remote.kit.RemoteClient
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.jsonObject
import com.cca.remote.kit.random
import com.cca.remote.kit.utf8
import com.cca.remote.model.FileStore
import com.cca.remote.model.SecretBox
import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.security.ProviderException
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/** Store.kt（封好的密钥存文件）：换一把普通的 AES 钥匙测（Android 的密钥库只在设备上有：box.sh 在模拟器里另试一遍，TestDriver 的 storeTest） */
class StoreTest {
    @get:Rule
    val tmp = TemporaryFolder()

    private class PlainBox(private val k: SecretKey) : SecretBox() {
        override fun key(): SecretKey = k
    }

    private fun box() = PlainBox(KeyGenerator.getInstance("AES").apply { init(256) }.generateKey())

    @Test
    fun secretsReadBackFromAnotherInstance() {
        val dir = tmp.newFolder()
        val b = box()
        val one = random(32)
        val two = random(32)
        FileStore(dir, b).apply {
            setSecret("id https://example.com", one)
            setSecret("p " + "ab".repeat(16), two)
        }
        val again = FileStore(dir, b)
        assertArrayEquals(one, again.secret("id https://example.com"))
        assertArrayEquals(two, again.secret("p " + "ab".repeat(16)))
        assertNull(again.secret("id https://other.example.com"))
        // 文件里没有明文
        val text = File(dir, "secrets.json").readText()
        assertFalse(text.contains(java.util.Base64.getEncoder().encodeToString(one)))
        assertTrue(text.contains("id https://example.com"))
    }

    @Test
    fun removingASecret() {
        val dir = tmp.newFolder()
        val b = box()
        val s = FileStore(dir, b)
        s.setSecret("a", random(8))
        s.setSecret("b", random(8))
        s.setSecret("a", null)
        s.setSecret("missing", null)
        assertNull(FileStore(dir, b).secret("a"))
        assertNotNull(FileStore(dir, b).secret("b"))
        assertEquals(setOf("b"), jsonObject(Json.parse(File(dir, "secrets.json").readBytes()))?.keys)
    }

    @Test
    fun swappedOrTamperedEntriesDoNotOpen() {
        val dir = tmp.newFolder()
        val b = box()
        FileStore(dir, b).apply {
            setSecret("a", random(16))
            setSecret("b", random(16))
        }
        val f = File(dir, "secrets.json")
        val m = jsonObject(Json.parse(f.readBytes()))!!
        // 两项对调：附带的数据是键，开不了
        f.writeBytes(Json.bytes(mapOf("a" to m["b"], "b" to m["a"])))
        assertNull(FileStore(dir, b).secret("a"))
        assertNull(FileStore(dir, b).secret("b"))
        // 改了一个字节
        val sealed = java.util.Base64.getDecoder().decode(m["a"] as String)
        sealed[sealed.size - 1] = (sealed[sealed.size - 1].toInt() xor 1).toByte()
        f.writeBytes(Json.bytes(mapOf("a" to java.util.Base64.getEncoder().encodeToString(sealed))))
        assertNull(FileStore(dir, b).secret("a"))
    }

    @Test
    fun anotherKeyCannotOpen() {
        val dir = tmp.newFolder()
        FileStore(dir, box()).setSecret("a", random(16))
        assertNull(FileStore(dir, box()).secret("a"))
    }

    @Test
    fun aBrokenFileReadsAsEmpty() {
        val dir = tmp.newFolder()
        val b = box()
        File(dir, "secrets.json").writeText("{not json")
        val s = FileStore(dir, b)
        assertNull(s.secret("a"))
        val v = random(4)
        s.setSecret("a", v)
        assertArrayEquals(v, FileStore(dir, b).secret("a"))
    }

    @Test
    fun peersAreWrittenWhole() {
        val dir = File(tmp.root, "not-yet")
        val s = FileStore(dir, box())
        assertNull(s.peersData())
        s.setPeersData(utf8("[1]"))
        s.setPeersData(utf8("[1,2]"))
        assertArrayEquals(utf8("[1,2]"), FileStore(dir, box()).peersData())
        // 换名以后不留临时文件
        assertEquals(listOf("peers.json"), dir.list()!!.sorted())
    }

    @Test
    fun aKeystoreFailureIsAStoreFailure() {
        val broken = object : SecretBox() {
            override fun key(): SecretKey = throw ProviderException("密钥库坏了")
        }
        val s = FileStore(tmp.newFolder(), broken)
        try {
            s.setSecret("a", random(4))
            fail("应该失败")
        } catch (e: RemoteFailure) {
            assertEquals("keystore", e.code)
        }
    }

    @Test
    fun theClientKeepsItsIdentity() {
        val dir = tmp.newFolder()
        val b = box()
        val server = ServerRef.of("https://example.com", emptyList())!!
        val one = RemoteClient(FileStore(dir, b), "x").fingerprint(server)
        val two = RemoteClient(FileStore(dir, b), "x").fingerprint(server)
        assertNotNull(one)
        assertEquals(one, two)
        // 钥匙换了（像卸载重装：密钥库里的钥匙没了）：旧的开不了，当作没有，生成新的身份
        assertTrue(RemoteClient(FileStore(dir, box()), "x").fingerprint(server) != one)
    }
}
