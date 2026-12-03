// 这台设备在一台服务器上的身份（Identity.swift）：一把 Ed25519（BouncyCastle：Android 13 以前系统里没有），请求照 OpenSSH 的 SSHSIG 签名
// （命名空间 cca-presence）
package com.cca.remote.kit

import java.security.MessageDigest
import java.security.SecureRandom
import org.bouncycastle.crypto.params.Ed25519PrivateKeyParameters
import org.bouncycastle.crypto.signers.Ed25519Signer

class Identity private constructor(private val key: Ed25519PrivateKeyParameters) {
    /** ssh-ed25519 公钥的 blob */
    val blob: ByteArray = sshString(utf8("ssh-ed25519")) + sshString(key.generatePublicKey().encoded)

    /** ssh-ed25519 base64 */
    val pub: String = "ssh-ed25519 " + blob.b64

    /** SHA256:base64（不带 =），服务器、电脑那一头认这台设备靠它 */
    val fp: String = "SHA256:" + sha256(blob).b64.replace("=", "")

    /** 32 个字节的私钥（存起来的就是它） */
    val raw: ByteArray get() = key.encoded

    /** ssh-keygen -Y sign 那种签名（OpenSSH 的 PROTOCOL.sshsig），PEM 那样的文本 */
    fun sign(data: ByteArray): String {
        val digest = MessageDigest.getInstance("SHA-512").digest(data)
        val rest = sshString(utf8("cca-presence")) + sshString(ByteArray(0)) + sshString(utf8("sha512"))
        val msg = utf8("SSHSIG") + rest + sshString(digest)
        val signer = Ed25519Signer()
        signer.init(true, key)
        signer.update(msg, 0, msg.size)
        val sig = signer.generateSignature()
        val out = utf8("SSHSIG") + byteArrayOf(0, 0, 0, 1) + sshString(blob) + rest +
            sshString(sshString(utf8("ssh-ed25519")) + sshString(sig))
        return "-----BEGIN SSH SIGNATURE-----\n" + out.b64.chunked(70).joinToString("\n") + "\n-----END SSH SIGNATURE-----\n"
    }

    companion object {
        /** 32 个字节的私钥；不对是 null */
        fun of(raw: ByteArray): Identity? {
            if (raw.size != 32) return null
            return try {
                Identity(Ed25519PrivateKeyParameters(raw, 0))
            } catch (e: IllegalArgumentException) {
                null
            }
        }

        /** 新的一把：32 个字节的私钥 */
        fun generate(): ByteArray = Ed25519PrivateKeyParameters(SecureRandom()).encoded
    }
}
