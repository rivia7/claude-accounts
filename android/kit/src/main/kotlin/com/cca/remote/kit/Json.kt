// JSON：Swift 那边用系统的 JSONSerialization，这里自己写一份（:kit 不带 JSON 的库）。读成 Kotlin 的值：对象是 Map<String, Any?>
// （照出现的先后；同一个键写了两次的取后一个），数组是 List<Any?>，字符串，true / false，数（整数、放得下 Long 的是 Long，别的是 Double），
// JSON 的 null 读成 null（和没有这一项一样：Swift 那边判断「有没有、是不是 null」的地方都是一样对待的）。
// 写出来是紧凑的（没有空格）、键排好序（JSONSerialization 的 .sortedKeys）、非 ASCII 原样，和 Swift 写的一样
package com.cca.remote.kit

import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import java.nio.charset.CodingErrorAction

object Json {
    /** 最多套几层（太深的不认，免得栈溢出） */
    const val depthMax = 512

    /** 换页符（JSON 的 \f） */
    private val formFeed = 12.toChar()

    /** UTF-8 的 JSON → 值；不是 JSON（不是 UTF-8、样子不对、后面还有别的）是 null。JSON 的 null 也是 null */
    fun parse(bytes: ByteArray): Any? {
        val text = decodeUtf8(bytes) ?: return null
        return parse(text)
    }

    fun parse(text: String): Any? =
        try {
            Parser(text).document()
        } catch (e: Malformed) {
            null
        }

    /** 紧凑的 JSON；sorted：对象的键排好序（false 时照 Map 自己的先后） */
    fun encode(value: Any?, sorted: Boolean = true): String = StringBuilder().also { write(it, value, sorted) }.toString()

    fun bytes(value: Any?, sorted: Boolean = true): ByteArray = utf8(encode(value, sorted))

    /** JSON 的字符串：引号、反斜杠、控制字符转义（常见的几个用短的写法，别的写成 4 位十六进制），别的原样 */
    fun quote(s: String): String = StringBuilder().also { writeString(it, s) }.toString()

    private fun decodeUtf8(b: ByteArray): String? =
        try {
            Charsets.UTF_8.newDecoder()
                .onMalformedInput(CodingErrorAction.REPORT)
                .onUnmappableCharacter(CodingErrorAction.REPORT)
                .decode(ByteBuffer.wrap(b))
                .toString()
        } catch (e: CharacterCodingException) {
            null
        }

    private fun write(out: StringBuilder, v: Any?, sorted: Boolean) {
        when (v) {
            null -> out.append("null")
            is Boolean -> out.append(if (v) "true" else "false")
            is String -> writeString(out, v)
            is Int, is Long, is Short, is Byte -> out.append(v.toString())
            is Double -> out.append(number(v))
            is Float -> out.append(number(v.toDouble()))
            is Map<*, *> -> {
                out.append('{')
                val keys = v.keys.map { it as? String ?: throw IllegalArgumentException("JSON 对象的键要是字符串：$it") }
                var first = true
                for (k in if (sorted) keys.sorted() else keys) {
                    if (!first) out.append(',')
                    first = false
                    writeString(out, k)
                    out.append(':')
                    write(out, v[k], sorted)
                }
                out.append('}')
            }
            is Iterable<*> -> {
                out.append('[')
                var first = true
                for (x in v) {
                    if (!first) out.append(',')
                    first = false
                    write(out, x, sorted)
                }
                out.append(']')
            }
            is Array<*> -> write(out, v.asList(), sorted)
            else -> throw IllegalArgumentException("写不成 JSON：${v::class.java.name}")
        }
    }

    /**
     * 数：整数（绝对值小于 10^15）写成整数；别的小数照平常的写法（1764736000.123、0.0001，最短的、读回来还是这个数），
     * 太大、太小的（10^21 以上、10^-6 以下）照 Java 的指数写法（1.0E-7，JSON 认）；不是有限的数写不了
     */
    private fun number(d: Double): String {
        require(d.isFinite()) { "JSON 里写不了 $d" }
        if (d == Math.floor(d) && Math.abs(d) < 1e15) return d.toLong().toString()
        val a = Math.abs(d)
        return if (a >= 1e-6 && a < 1e21) java.math.BigDecimal.valueOf(d).stripTrailingZeros().toPlainString() else d.toString()
    }

    private fun writeString(out: StringBuilder, s: String) {
        out.append('"')
        for (c in s) {
            when {
                c == '"' -> out.append("\\\"")
                c == '\\' -> out.append("\\\\")
                c == '\n' -> out.append("\\n")
                c == '\r' -> out.append("\\r")
                c == '\t' -> out.append("\\t")
                c == '\b' -> out.append("\\b")
                c == formFeed -> out.append("\\f")
                c < ' ' -> out.append('\\').append('u').append(String.format("%04x", c.code))
                else -> out.append(c)
            }
        }
        out.append('"')
    }

    private class Malformed : Exception()

    private class Parser(private val s: String) {
        private var at = 0
        private var depth = 0

        fun document(): Any? {
            space()
            val v = value()
            space()
            if (at != s.length) throw Malformed()
            return v
        }

        private fun space() {
            while (at < s.length && (s[at] == ' ' || s[at] == '\t' || s[at] == '\n' || s[at] == '\r')) at++
        }

        private fun value(): Any? {
            if (at >= s.length) throw Malformed()
            return when (s[at]) {
                '{' -> nested { obj() }
                '[' -> nested { arr() }
                '"' -> str()
                't' -> word("true", true)
                'f' -> word("false", false)
                'n' -> word("null", null)
                else -> num()
            }
        }

        private inline fun <T> nested(f: () -> T): T {
            if (++depth > depthMax) throw Malformed()
            val v = f()
            depth--
            return v
        }

        private fun word(w: String, v: Any?): Any? {
            if (!s.startsWith(w, at)) throw Malformed()
            at += w.length
            return v
        }

        private fun obj(): Map<String, Any?> {
            at++
            val m = LinkedHashMap<String, Any?>()
            space()
            if (at < s.length && s[at] == '}') {
                at++
                return m
            }
            while (true) {
                space()
                if (at >= s.length || s[at] != '"') throw Malformed()
                val k = str()
                space()
                if (at >= s.length || s[at] != ':') throw Malformed()
                at++
                space()
                m[k] = value()
                space()
                if (at >= s.length) throw Malformed()
                when (s[at++]) {
                    ',' -> continue
                    '}' -> return m
                    else -> throw Malformed()
                }
            }
        }

        private fun arr(): List<Any?> {
            at++
            val l = ArrayList<Any?>()
            space()
            if (at < s.length && s[at] == ']') {
                at++
                return l
            }
            while (true) {
                space()
                l.add(value())
                space()
                if (at >= s.length) throw Malformed()
                when (s[at++]) {
                    ',' -> continue
                    ']' -> return l
                    else -> throw Malformed()
                }
            }
        }

        private fun str(): String {
            at++
            val out = StringBuilder()
            while (true) {
                if (at >= s.length) throw Malformed()
                val c = s[at++]
                when {
                    c == '"' -> break
                    c == '\\' -> {
                        if (at >= s.length) throw Malformed()
                        when (s[at++]) {
                            '"' -> out.append('"')
                            '\\' -> out.append('\\')
                            '/' -> out.append('/')
                            'b' -> out.append('\b')
                            'f' -> out.append(formFeed)
                            'n' -> out.append('\n')
                            'r' -> out.append('\r')
                            't' -> out.append('\t')
                            'u' -> out.append(hex4())
                            else -> throw Malformed()
                        }
                    }
                    c < ' ' -> throw Malformed()
                    else -> out.append(c)
                }
            }
            // 单独的半个代理对（Swift 的字符串装不下它，JSONSerialization 不认）
            val r = out.toString()
            var i = 0
            while (i < r.length) {
                val c = r[i]
                if (Character.isHighSurrogate(c)) {
                    if (i + 1 >= r.length || !Character.isLowSurrogate(r[i + 1])) throw Malformed()
                    i += 2
                } else if (Character.isLowSurrogate(c)) {
                    throw Malformed()
                } else {
                    i++
                }
            }
            return r
        }

        private fun hex4(): Char {
            if (at + 4 > s.length) throw Malformed()
            var v = 0
            for (i in 0 until 4) {
                val d = hexValue(s[at + i])
                if (d < 0) throw Malformed()
                v = v * 16 + d
            }
            at += 4
            return v.toChar()
        }

        private fun num(): Any {
            val start = at
            if (at < s.length && s[at] == '-') at++
            if (at >= s.length) throw Malformed()
            if (s[at] == '0') {
                at++
            } else if (s[at] in '1'..'9') {
                while (at < s.length && s[at] in '0'..'9') at++
            } else {
                throw Malformed()
            }
            var whole = true
            if (at < s.length && s[at] == '.') {
                whole = false
                at++
                val d = at
                while (at < s.length && s[at] in '0'..'9') at++
                if (at == d) throw Malformed()
            }
            if (at < s.length && (s[at] == 'e' || s[at] == 'E')) {
                whole = false
                at++
                if (at < s.length && (s[at] == '+' || s[at] == '-')) at++
                val d = at
                while (at < s.length && s[at] in '0'..'9') at++
                if (at == d) throw Malformed()
            }
            val text = s.substring(start, at)
            if (whole) text.toLongOrNull()?.let { return it }
            return text.toDouble()
        }
    }
}

/** JSON 的对象（Swift 的 as? [String: Any]）；不是是 null */
@Suppress("UNCHECKED_CAST")
fun jsonObject(x: Any?): Map<String, Any?>? = (x as? Map<*, *>)?.takeIf { m -> m.keys.all { it is String } } as Map<String, Any?>?

/** JSON 的数组（as? [Any]） */
@Suppress("UNCHECKED_CAST")
fun jsonArray(x: Any?): List<Any?>? = x as? List<Any?>

/** 都是字符串的数组（as? [String]：有一项不是字符串就是 null） */
fun jsonStrings(x: Any?): List<String>? = jsonArray(x)?.let { l -> if (l.all { it is String }) l.map { it as String } else null }
