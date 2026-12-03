package com.cca.remote.kit

import org.junit.Assert.assertArrayEquals
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BytesTest {
    @Test
    fun hexBothWays() {
        val b = byteArrayOf(0, 1, 0x7f, 0x80.toByte(), 0xff.toByte())
        assertEquals("00017f80ff", b.hex)
        assertArrayEquals(b, unhex("00017f80ff"))
        assertArrayEquals(ByteArray(0), unhex(""))
    }

    @Test
    fun unhexIsStrict() {
        for (bad in listOf("0", "0A", "zz", "0x", " 00", "00 ")) assertNull(bad, unhex(bad))
    }

    // RFC 4648 第 10 节的向量；+ / 和 - _ 的那两个字节
    @Test
    fun base64Vectors() {
        val vectors = listOf("" to "", "f" to "Zg==", "fo" to "Zm8=", "foo" to "Zm9v", "foob" to "Zm9vYg==", "fooba" to "Zm9vYmE=", "foobar" to "Zm9vYmFy")
        for ((plain, enc) in vectors) {
            assertEquals(enc, utf8(plain).b64)
            assertArrayEquals(utf8(plain), unb64(enc))
        }
        val b = byteArrayOf(0xfb.toByte(), 0xff.toByte())
        assertEquals("+/8=", b.b64)
        assertEquals("-_8", b.b64url)
    }

    // 和 Bytes.swift 一样不收的（"Zg"：苹果的解码不收没补齐的，这里也不收）
    @Test
    fun unb64IsStrict() {
        for (bad in listOf("Zg", "Zg=", "Zg===", "Z=g=", "Zm9v\n", "-_8=", "Z g==")) assertNull(bad, unb64(bad))
    }

    @Test
    fun bigEndian() {
        assertEquals("0102030405060708", u64be(0x0102030405060708).hex)
        assertEquals("ffffffffffffffff", u64be(-1).hex)
        assertEquals("0102", u16be(0x0102).hex)
        assertEquals("01020304", u32be(0x01020304).hex)
        assertEquals(0xfffffffeL, readU32(unhex("00fffffffe")!!, 1))
    }

    @Test
    fun sameComparesEverything() {
        assertTrue(same(utf8("abc"), utf8("abc")))
        assertFalse(same(utf8("abc"), utf8("abd")))
        assertFalse(same(utf8("abc"), utf8("ab")))
        assertTrue(same(ByteArray(0), ByteArray(0)))
    }

    @Test
    fun randomAndSshString() {
        assertEquals(32, random(32).size)
        assertFalse(random(32).contentEquals(random(32)))
        assertEquals("00000003616263", sshString(utf8("abc")).hex)
    }
}
