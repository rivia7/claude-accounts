// 字节的小工具：十六进制、base64、大端整数、常量时间比较、随机数、SSH 的长度前缀字符串（ios/CcaRemoteKit 的 Bytes.swift）
package com.cca.remote.kit

import java.security.SecureRandom
import java.util.Base64

/** 字符串的 UTF-8 */
fun utf8(s: String): ByteArray = s.toByteArray(Charsets.UTF_8)

private val HEX = "0123456789abcdef".toCharArray()

/** 小写的十六进制 */
val ByteArray.hex: String
    get() {
        val out = CharArray(size * 2)
        for ((i, b) in withIndex()) {
            val v = b.toInt() and 0xff
            out[2 * i] = HEX[v ushr 4]
            out[2 * i + 1] = HEX[v and 15]
        }
        return String(out)
    }

/** 一个十六进制的字（0-9、a-f、A-F，只认 ASCII：Java 的 Character.digit 还认全角的、别的文字里的数字）的值；不是是 -1 */
fun hexValue(c: Char): Int = when (c) {
    in '0'..'9' -> c - '0'
    in 'a'..'f' -> c - 'a' + 10
    in 'A'..'F' -> c - 'A' + 10
    else -> -1
}

/** 小写十六进制 → 字节；不是（大写、单数个、别的字符）是 null */
fun unhex(s: String): ByteArray? {
    if (s.length % 2 != 0) return null
    fun v(c: Char): Int = when (c) {
        in '0'..'9' -> c - '0'
        in 'a'..'f' -> c - 'a' + 10
        else -> -1
    }
    val out = ByteArray(s.length / 2)
    for (i in out.indices) {
        val hi = v(s[2 * i])
        val lo = v(s[2 * i + 1])
        if (hi < 0 || lo < 0) return null
        out[i] = (hi shl 4 or lo).toByte()
    }
    return out
}

/** 标准的 base64（带 =） */
val ByteArray.b64: String
    get() = Base64.getEncoder().encodeToString(this)

/** 网址里用的 base64（-、_，不带 =） */
val ByteArray.b64url: String
    get() = Base64.getUrlEncoder().withoutPadding().encodeToString(this)

/**
 * 标准的 base64 → 字节。只认 A-Z a-z 0-9 + / 和最多两个结尾的 =（和 core.js 的 unb64 一样严），
 * 长度要是 4 的倍数（和 Bytes.swift 一样：苹果的解码不收没补齐的；Java 的收，所以这里先查）
 */
fun unb64(s: String): ByteArray? {
    var pad = 0
    for (c in s) {
        when (c) {
            '=' -> pad++
            in 'A'..'Z', in 'a'..'z', in '0'..'9', '+', '/' -> if (pad > 0) return null
            else -> return null
        }
    }
    if (pad > 2 || s.length % 4 != 0) return null
    return try {
        Base64.getDecoder().decode(s)
    } catch (e: IllegalArgumentException) {
        null
    }
}

/** 8 个字节的大端整数 */
fun u64be(n: Long): ByteArray = ByteArray(8) { (n ushr (56 - 8 * it)).toByte() }

fun u16be(n: Int): ByteArray = byteArrayOf((n ushr 8).toByte(), n.toByte())

fun u32be(n: Int): ByteArray = byteArrayOf((n ushr 24).toByte(), (n ushr 16).toByte(), (n ushr 8).toByte(), n.toByte())

/** 从 at 起 4 个字节的大端整数 */
fun readU32(b: ByteArray, at: Int = 0): Long =
    (b[at].toLong() and 0xff shl 24) or (b[at + 1].toLong() and 0xff shl 16) or
        (b[at + 2].toLong() and 0xff shl 8) or (b[at + 3].toLong() and 0xff)

/** 比两段字节：不因为前几个字节不一样就早回（认证码的比较） */
fun same(a: ByteArray, b: ByteArray): Boolean {
    if (a.size != b.size) return false
    var d = 0
    for (i in a.indices) d = d or (a[i].toInt() xor b[i].toInt())
    return d == 0
}

private val rng = SecureRandom()

/** 系统的随机数 */
fun random(n: Int): ByteArray = ByteArray(n).also { rng.nextBytes(it) }

/** SSH 的字符串：4 个字节的大端长度，加上内容 */
fun sshString(b: ByteArray): ByteArray = u32be(b.size) + b
