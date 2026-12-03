// 存东西的地方（ios/App/Model/Backend.swift 的 KeychainStore）：密钥（这台手机在每台服务器上的身份、每个配对的密钥）封好以后存 App 自己的目录，
// 封的钥匙在 Android 的密钥库里（KeystoreBox，取不出来，换机、备份都带不走）；配对表（不是秘密：机器名、服务器地址和指纹）存旁边的 peers.json。
// 这一份不碰 android.*：单元测试（src/test）换一把普通的钥匙测
package com.cca.remote.model

import com.cca.remote.kit.Json
import com.cca.remote.kit.RemoteFailure
import com.cca.remote.kit.RemoteStore
import com.cca.remote.kit.b64
import com.cca.remote.kit.jsonObject
import com.cca.remote.kit.unb64
import com.cca.remote.kit.utf8
import java.io.File
import java.io.FileOutputStream
import java.io.IOException
import javax.crypto.Cipher
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec

/**
 * 封、开一项密钥：AES-GCM，封好的是「版本号 1、12 个字节的 IV、密文和 16 个字节的标签」。附带的数据是这一项的键：
 * 文件里两项对调了、改过了都开不了
 */
abstract class SecretBox {
    protected abstract fun key(): SecretKey

    fun seal(plain: ByteArray, aad: String): ByteArray =
        try {
            val c = Cipher.getInstance(GCM)
            c.init(Cipher.ENCRYPT_MODE, key())
            c.updateAAD(utf8(aad))
            val body = c.doFinal(plain)
            val iv = c.iv
            if (iv == null || iv.size != IV) throw RemoteFailure("keystore")
            byteArrayOf(VERSION) + iv + body
        } catch (e: RemoteFailure) {
            throw e
        } catch (e: Exception) {
            // 密钥库出错（GeneralSecurityException，也有不少是运行时的 ProviderException）
            throw RemoteFailure("keystore")
        }

    /** 开不了（不是这把钥匙封的、被改过、键对不上、密钥库出错）是 null */
    fun open(sealed: ByteArray, aad: String): ByteArray? {
        if (sealed.size < 1 + IV + TAG / 8 || sealed[0] != VERSION) return null
        return try {
            val c = Cipher.getInstance(GCM)
            c.init(Cipher.DECRYPT_MODE, key(), GCMParameterSpec(TAG, sealed, 1, IV))
            c.updateAAD(utf8(aad))
            c.doFinal(sealed, 1 + IV, sealed.size - 1 - IV)
        } catch (e: Exception) {
            null
        }
    }

    companion object {
        const val GCM = "AES/GCM/NoPadding"
        const val IV = 12
        const val TAG = 128
        const val VERSION: Byte = 1
    }
}

/**
 * kit 的 RemoteStore：密钥是 secrets.json（键 → 封好的，base64），配对表是 peers.json，都在 dir 里，写的时候先写临时文件再换名。
 * 读过的密钥表留在内存里（只有这一个进程、这一个对象写它）。读不了、开不了的当作没有：kit 照没有的办（身份重新生成，配对的密钥
 * 没了的那台电脑列表上说「手机上缺少这个配对的密钥，请重新配对」）
 */
class FileStore(dir: File, private val box: SecretBox) : RemoteStore {
    private val lock = Any()
    private val secretsFile = File(dir, "secrets.json")
    private val peersFile = File(dir, "peers.json")
    private var cache: Map<String, String>? = null

    override fun secret(key: String): ByteArray? =
        synchronized(lock) {
            val sealed = secrets()[key]?.let { unb64(it) } ?: return null
            box.open(sealed, key)
        }

    override fun setSecret(key: String, value: ByteArray?) {
        synchronized(lock) {
            val next = LinkedHashMap(secrets())
            if (value == null) {
                if (next.remove(key) == null) return
            } else {
                next[key] = box.seal(value, key).b64
            }
            save(secretsFile, Json.bytes(next))
            cache = next
        }
    }

    override fun peersData(): ByteArray? = synchronized(lock) { read(peersFile) }

    override fun setPeersData(data: ByteArray) {
        synchronized(lock) { save(peersFile, data) }
    }

    private fun secrets(): Map<String, String> =
        cache ?: LinkedHashMap<String, String>().also { m ->
            read(secretsFile)?.let { jsonObject(Json.parse(it)) }?.forEach { (k, v) -> if (v is String) m[k] = v }
            cache = m
        }

    private fun read(f: File): ByteArray? =
        try {
            if (f.isFile) f.readBytes() else null
        } catch (e: IOException) {
            null
        }

    private fun save(f: File, data: ByteArray) {
        try {
            writeAtomically(f, data)
        } catch (e: IOException) {
            throw RemoteFailure("store")
        }
    }
}

/** 先写到旁边的临时文件、落盘，再换名（同一个目录里换名是原子的）：断电、被杀掉的时候要么是旧的、要么是新的 */
fun writeAtomically(f: File, data: ByteArray) {
    val dir = f.absoluteFile.parentFile ?: throw IOException("没有上一级目录：$f")
    if (!dir.isDirectory && !dir.mkdirs()) throw IOException("建不了 $dir")
    val tmp = File(dir, f.name + ".tmp")
    FileOutputStream(tmp).use { out ->
        out.write(data)
        out.fd.sync()
    }
    if (!tmp.renameTo(f)) {
        tmp.delete()
        throw IOException("换不了名：$tmp")
    }
}
