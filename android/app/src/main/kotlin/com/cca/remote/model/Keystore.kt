package com.cca.remote.model

import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import java.security.KeyStore
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey

/**
 * 封密钥的那把钥匙（Store.kt 的 SecretBox）：Android 密钥库里的 AES-256，只在这台设备上、这个 App 里用得了，取不出来；
 * 卸载 App 时系统一起删掉（iPhone 那边要自己清钥匙串里留下的，这里不用）。
 * 不要求屏幕解着锁：以后的前台服务锁屏时也要用配对的密钥（和 iPhone 的「第一次解锁以后」一样；开机后第一次解锁以前 App 本来也起不来）
 */
class KeystoreBox(private val alias: String = ALIAS) : SecretBox() {
    @Volatile private var cached: SecretKey? = null

    override fun key(): SecretKey =
        cached ?: synchronized(this) {
            cached ?: (existing() ?: generate()).also { cached = it }
        }

    private fun existing(): SecretKey? {
        val ks = KeyStore.getInstance(PROVIDER).apply { load(null) }
        return ks.getKey(alias, null) as? SecretKey
    }

    private fun generate(): SecretKey {
        val g = KeyGenerator.getInstance(KeyProperties.KEY_ALGORITHM_AES, PROVIDER)
        g.init(
            KeyGenParameterSpec.Builder(alias, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                .setKeySize(256)
                .build(),
        )
        return g.generateKey()
    }

    companion object {
        const val PROVIDER = "AndroidKeyStore"
        const val ALIAS = "cca.remote.store"
    }
}
