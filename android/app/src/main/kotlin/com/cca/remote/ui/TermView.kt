package com.cca.remote.ui

import android.annotation.SuppressLint
import android.app.Activity
import android.content.ActivityNotFoundException
import android.content.ClipData
import android.content.ClipboardManager
import android.content.ContentResolver
import android.content.Context
import android.content.ContextWrapper
import android.content.Intent
import android.content.res.AssetManager
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Color
import android.graphics.Rect
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.text.InputType
import android.util.Log
import android.view.ActionMode
import android.view.Choreographer
import android.view.DragEvent
import android.view.HapticFeedbackConstants
import android.view.KeyCharacterMap
import android.view.KeyEvent
import android.view.Menu
import android.view.MenuItem
import android.view.MotionEvent
import android.view.VelocityTracker
import android.view.View
import android.view.ViewConfiguration
import android.view.inputmethod.BaseInputConnection
import android.view.inputmethod.EditorInfo
import android.view.inputmethod.InputConnection
import android.view.inputmethod.InputMethodManager
import android.webkit.RenderProcessGoneDetail
import android.webkit.WebMessage
import android.webkit.WebMessagePort
import android.webkit.WebResourceRequest
import android.webkit.WebResourceResponse
import android.webkit.WebSettings
import android.webkit.WebView
import android.webkit.WebViewClient
import android.widget.FrameLayout
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.view.ViewCompat
import androidx.core.view.WindowInsetsCompat
import com.cca.remote.BuildConfig
import com.cca.remote.kit.ImagePaste
import com.cca.remote.kit.Json
import com.cca.remote.kit.KeyEncoder
import com.cca.remote.kit.KeyMode
import com.cca.remote.kit.ScreenPanel
import com.cca.remote.kit.TermKey
import com.cca.remote.kit.b64
import com.cca.remote.kit.unb64
import com.cca.remote.kit.utf8
import com.cca.remote.model.TerminalSession
import java.io.ByteArrayInputStream
import java.io.ByteArrayOutputStream
import java.nio.ByteBuffer
import java.nio.charset.CharacterCodingException
import kotlin.math.abs
import kotlin.math.hypot
import kotlin.math.min
import kotlin.math.pow

/**
 * 一个会话的终端（iPhone 的 TerminalSurface 加 SwiftTerm 的视图）：WebView 里的 xterm.js 只管画（assets/term/），键盘、按键条、
 * 缩放、滚动是这里的（原生的）。
 *
 * 和页面之间经 WebMessagePort，一条消息是一段字，头一个字说是哪一种：
 * - 这里 → 页面：o<base64> 会话的输出；s 列 行 终端照多大排；P 列 行 回放的一段照这么大排（只改行列：接着的 o 是这一段，会话当时这么大）；v 缩放 x y 怎么摆（CSS 像素）；l 行数 回滚（负的往回看）；
 *   b 滚到最下面；w 格数 列 行 滚轮（负的往上，几格一次交回来）；p<字> 粘贴（括号粘贴模式照终端的）；t 要屏幕上的字；k 列 行 这一格上的网址；
 *   手指拖着跟着走（TermRoll、ScrollVeil）：r 第几次拖动 / r0 开始、停止拷画好的每一帧（翻 xterm.js 自己的回滚时是 r 第几次 1，手指按着的
 *   也许是屏幕上自己滚的一块、还没定的是 r 第几次 2：定了是它说 i，定了是回滚的接着说 j、e），f 第几帧
 *   留着这一帧（还没盖上时：头一次盖上从它拷），g<JSON> 拼进盖着的那一层，y 行 那一层摆在哪，u 撤掉，z<几句，换行隔开>（一帧里说的这几句
 *   一起办完再画）；自己的回滚另有 j 第几行 第几次（翻到那一行重画一遍）、e [第几行]（到此为止：翻到那一行，画好了再撤掉盖着的）
 * - 页面 → 这里：ready 格宽 格高 像素比；d<字>、B<base64> 要发给会话的（终端回答的查询、滚轮、粘贴）；
 *   m 鼠标上报 备用屏 滚轮换方向键 方向键用SS3 kitty标志；c<base64> 往剪贴板里放（OSC 52）；x<字> 屏幕上的字；
 *   L<网址>（没有是空的）；n<JSON 的 [标题, 正文]> 会话里的程序自己写的通知（OSC 777、9）；e<页面出的错>；
 *   R第几次 编号 毫秒 最新 竖线 几行\n第 0 行的字\n…（r 以后每画好一帧：第几次拖动、拷下来留着的编号、拷它花的毫秒、停在最新那一屏是 1，
 *   停靠在右边的窗口的那条竖线在第几列、有几行（没有是 0 0；有的话每一行在那一列前面隔一个制表符），屏幕上每一行的字；自己的回滚是
 *   R第几次 编号 毫秒 翻到第几行 最新那一屏 最早那一屏 画到了第几次\n，还没定的带着字、定了的不带）；X第几次（自己的回滚认不出开始时的那一行了）
 *
 * 页面由这里给（shouldInterceptRequest：只给 assets/term/ 里那四个文件，别的一律 404），CSP 不让它连任何地方；WebView 不读文件、
 * 不开新窗口、不跳转、不报 Safe Browsing，手指一个都不交给它。只看的会话不接键盘
 */
@SuppressLint("ViewConstructor", "SetJavaScriptEnabled")
class TermView(
    context: Context,
    val session: TerminalSession,
    tablet: Boolean,
    /** 一出来就接键盘（只看的只拿焦点）：整页的终端都接；平板分栏里只有正在用的那一格接（iPhone 的 TerminalHost.autofocus）；平板、分屏里弹不弹见 takeKeyboard */
    private val autofocus: Boolean = true,
) : FrameLayout(context) {
    private val fontSize = termFontSize(tablet)
    private val main = Handler(Looper.getMainLooper())
    private var web: WebView? = null
    private var port: WebMessagePort? = null

    // 页面量的：一格多大（CSS 像素）、一个 CSS 像素是几个屏幕像素
    internal var pageReady = false
        private set
    private var cellW = 0f
    private var cellH = 0f
    private var dpr = 1f

    // 会话里的程序现在要的（页面写完一段说的）
    internal var mouse = false
        private set
    private var altScreen = false
    private var altScroll = true
    private var appCursor = false

    /** 会话里的程序开着的 kitty 键盘协议的标志（0 是没开） */
    var kittyFlags = 0
        private set

    /** 终端照多大排了（列、行）；报给会话的这块屏幕原样放得下的 */
    private var grid: Pair<Int, Int>? = null
    private var natural: Pair<Int, Int>? = null
    private var geo: TermGeometry? = null
    private var frame = TermFrame()

    /** 换了画面（这个会话原来显示在别的画面里、页面重建了）：接上以后要宿主重放一遍 */
    private var replay = session.everOpen

    /** 按键条上的 Ctrl 亮着：下一个在键盘上打的字带上 Ctrl，用掉就灭（SwiftTerm 的 controlModifier） */
    var ctrl by mutableStateOf(false)

    /** 输入法正在拼的字（拼音、假名……）：提交了才发出去，没提交时显示在终端下面 */
    var composing by mutableStateOf("")
        private set

    /** 长按弹出的那一小条里的「选择文字」（屏幕上的字放进一个能选的框里） */
    var onSelect: (() -> Unit)? = null

    /** 要接键盘（点了终端、刚打开；平板、分屏里刚打开的不一定：takeKeyboard）；点了「收起键盘」就不要了。按键条照它和键盘在不在出来 */
    var wantsKeyboard by mutableStateOf(false)
        private set

    /** 在这一格按下、还没松开的实体键盘的键（键码）：按住时焦点换了过来的，连发不算是在这一格按的（onKeyDown） */
    private var downKey = 0

    /** 拿到了焦点（点了它、接了键盘）：平板分栏里算正在用的那一格（AppModel.focus；iPhone 的 SizedTerminalView.onFocus） */
    var onFocus: (() -> Unit)? = null

    private val keyboardFn: () -> Unit = { takeKeyboard() }

    private var askedText: ((String) -> Unit)? = null
    private var askedLink: ((String) -> Unit)? = null

    /** 同步输出的一帧攒齐了再交给页面（SyncFrames，和 iPhone 一样） */
    private val frames = SyncFrames()

    /** 已经在等着超时的是第几次开始攒的（watchHold） */
    private var holdWatched = 0
    private val sinkFn: (ByteArray, Pair<Int, Int>?) -> Unit = { b, at ->
        if (at != null) {
            // 回放的一段是会话照这么大时写的（宿主的 PAST）：攒着的先交给页面（同步输出攒着的半帧照原样），终端的行列先改成这么大再画
            // （页面的 P：只改行列，这一层的大小、缩放不动）。最后一段是会话现在的大小，改回去时 xterm.js 照现在的宽度重新折行
            show(frames.flush())
            flush()
            tell("P " + at.first + " " + at.second)
        }
        show(frames.take(b))
        watchHold()
    }

    /** 同步输出开始了一直没结束的（程序死了）：过 SyncFrames.TIMEOUT_MS 照原样交 */
    private fun watchHold() {
        if (!frames.holding || frames.holds == holdWatched) return
        holdWatched = frames.holds
        val hold = frames.holds
        main.postDelayed({ if (frames.holding && frames.holds == hold) show(frames.flush()) }, SyncFrames.TIMEOUT_MS)
    }

    private fun show(b: ByteArray) {
        if (b.isNotEmpty()) out(b)
    }
    private val sizeFn: (Int, Int) -> Unit = { _, _ ->
        // 大小和输出按到的先后：攒着的输出先交给页面，再换大小
        flush()
        place()
    }

    init {
        setBackgroundColor(Color.BLACK)
        // 只看的也拿焦点（不接键盘）：盖在会话列表上面的时候，接着实体键盘的焦点不留在下面那一页
        isFocusable = true
        isFocusableInTouchMode = true
        // 接着实体键盘时系统给拿着焦点的视图盖一层灰的（焦点高亮）：终端不要
        defaultFocusHighlightEnabled = false
        descendantFocusability = FOCUS_BLOCK_DESCENDANTS
        build()
        session.surface = this
        session.keyboard = keyboardFn
    }

    // ---- 页面

    private fun build() {
        val w = WebView(context)
        w.isFocusable = false
        w.isFocusableInTouchMode = false
        w.importantForAccessibility = IMPORTANT_FOR_ACCESSIBILITY_NO_HIDE_DESCENDANTS
        w.isVerticalScrollBarEnabled = false
        w.isHorizontalScrollBarEnabled = false
        w.overScrollMode = OVER_SCROLL_NEVER
        w.setBackgroundColor(Color.BLACK)
        with(w.settings) {
            javaScriptEnabled = true
            allowFileAccess = false
            allowContentAccess = false
            domStorageEnabled = false
            javaScriptCanOpenWindowsAutomatically = false
            setSupportMultipleWindows(false)
            setSupportZoom(false)
            builtInZoomControls = false
            displayZoomControls = false
            textZoom = 100
            cacheMode = WebSettings.LOAD_NO_CACHE
            safeBrowsingEnabled = false
            setGeolocationEnabled(false)
        }
        w.webViewClient = Client()
        addView(w, LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.MATCH_PARENT))
        web = w
        w.loadUrl(ORIGIN + "/term/index.html?fs=" + fontSize)
    }

    private inner class Client : WebViewClient() {
        override fun shouldInterceptRequest(view: WebView, request: WebResourceRequest): WebResourceResponse = serve(view.context.assets, request.url)

        override fun shouldOverrideUrlLoading(view: WebView, request: WebResourceRequest): Boolean = true

        override fun onPageFinished(view: WebView, url: String) {
            if (view === web) connect(view)
        }

        /** 页面的进程没了（系统收走了内存、崩了）：换一个新的 WebView，接上以后要宿主重放一遍 */
        override fun onRenderProcessGone(view: WebView, detail: RenderProcessGoneDetail): Boolean {
            if (view === web) main.post { rebuild() }
            return true
        }
    }

    /** 页面加载完：交给它一个端口（只认这个来源），之后经它一来一回 */
    private fun connect(w: WebView) {
        if (port != null) return
        val ports = w.createWebMessageChannel()
        ports[0].setWebMessageCallback(
            object : WebMessagePort.WebMessageCallback() {
                override fun onMessage(p: WebMessagePort?, message: WebMessage?) {
                    message?.data?.let { heard(it) }
                }
            },
            main,
        )
        w.postWebMessage(WebMessage("cca", arrayOf(ports[1])), Uri.parse(ORIGIN))
        port = ports[0]
    }

    /** 说给页面 */
    private fun tell(s: String) {
        port?.postMessage(WebMessage(s))
    }

    private fun heard(s: String) {
        if (s.isEmpty()) return
        val rest = s.substring(1)
        when (s[0]) {
            'r' -> pageReady(s)
            'd' -> session.send(utf8(rest))
            'B' -> unb64(rest)?.let { session.send(it) }
            'm' -> modes(rest)
            'c' -> clip(rest)
            'x' -> askedText.also { askedText = null }?.invoke(rest)
            'L' -> askedLink.also { askedLink = null }?.invoke(rest)
            'n' -> note(rest)
            'R' -> drewFrame(rest)
            'X' -> rest.trim().toIntOrNull()?.let { roller.lost(it) }
            'e' -> Log.w(TAG, rest)
        }
    }

    /** 会话里的程序自己写的通知（页面认出来的 [标题, 正文]）：交给终端（TerminalSession.noted → Notifier：限流、清理、弹出来） */
    private fun note(s: String) {
        val a = Json.parse(s) as? List<*> ?: return
        val title = a.getOrNull(0) as? String ?: return
        val body = a.getOrNull(1) as? String ?: return
        session.noted(title, body)
    }

    private fun pageReady(s: String) {
        val p = s.split(' ')
        val w = p.getOrNull(1)?.toFloatOrNull() ?: return
        val h = p.getOrNull(2)?.toFloatOrNull() ?: return
        cellW = w
        cellH = h
        dpr = p.getOrNull(3)?.toFloatOrNull()?.takeIf { it > 0f } ?: resources.displayMetrics.density
        pageReady = true
        session.sizeSink = sizeFn
        measureSoon()
    }

    private fun modes(s: String) {
        val p = s.trim().split(' ')
        if (p.size < 5) return
        mouse = p[0] == "1"
        altScreen = p[1] == "1"
        altScroll = p[2] == "1"
        appCursor = p[3] == "1"
        kittyFlags = p[4].toIntOrNull() ?: 0
    }

    // ---- 输出

    private val outBuf = ByteArrayOutputStream()
    private var flushing = false

    /** 会话的输出：攒到这一轮主线程的事做完，一起交给页面 */
    private fun out(b: ByteArray) {
        outBuf.write(b)
        if (flushing) return
        flushing = true
        main.post { flush() }
    }

    private fun flush() {
        flushing = false
        if (outBuf.size() == 0) return
        val all = outBuf.toByteArray()
        outBuf.reset()
        var i = 0
        while (i < all.size) {
            val n = minOf(CHUNK, all.size - i)
            tell("o" + all.copyOfRange(i, i + n).b64)
            i += n
        }
    }

    // ---- 大小、缩放

    private val measuring = Runnable { measure() }

    override fun onSizeChanged(w: Int, h: Int, oldw: Int, oldh: Int) {
        super.onSizeChanged(w, h, oldw, oldh)
        if (BuildConfig.DEBUG) sizeSpy?.invoke("view " + w + " " + h)
        measureSoon()
    }

    /** 这块屏幕变了（键盘弹出、收起、转屏）：等它停下来再量（头一次 0.05 秒，之后 0.15 秒，和 iPhone 一样） */
    private fun measureSoon() {
        main.removeCallbacks(measuring)
        main.postDelayed(measuring, if (natural == null) 50L else 150L)
    }

    /** 量这块屏幕原样放得下几列几行，报给会话（头一次是接入）；再照会话的大小摆好终端 */
    private fun measure() {
        if (!pageReady || width == 0 || height == 0) return
        val n = TermGeometry.fitting(width.toFloat(), height.toFloat(), cellW * dpr, cellH * dpr)
        if (n != natural || replay) {
            natural = n
            if (BuildConfig.DEBUG) sizeSpy?.invoke("natural " + n.first + " " + n.second)
            if (replay && session.isOpen) session.reconnect(n.first, n.second) else session.sized(n.first, n.second)
            replay = false
        }
        place()
    }

    /** 终端照会话的大小排（宿主说了的照它，没说的照这块屏幕放得下的），再照 TermGeometry 的规矩缩放、摆好 */
    private fun place() {
        if (!pageReady || width == 0 || height == 0) return
        val g = session.hostSize ?: natural ?: return
        val next = TermGeometry(width.toFloat(), height.toFloat(), g.first * cellW * dpr, g.second * cellH * dpr)
        val before = geo
        frame = if (g != grid) {
            grid = g
            tell("s " + g.first + " " + g.second)
            if (BuildConfig.DEBUG) sizeSpy?.invoke("shown " + g.first + " " + g.second)
            next.bottom(next.fit)
        } else if (before == null || before.atBottom(frame)) {
            next.bottom(frame.zoom)
        } else {
            next.clamp(frame)
        }
        geo = next
        // 终端排好了大小再要会话的输出（接上之前攒着的一起来）。攒着的里可能有回放的几段（各段照写的时候的大小，sinkFn 的 P）：交完以后
        // 再说一次现在的大小，页面排在那几段后面改回来（term.js 的 s；iPhone 接上以后照 hostSize 排的那一下）
        if (session.sink !== sinkFn) {
            session.sink = sinkFn
            flush()
            tell("s " + g.first + " " + g.second)
        }
        show()
    }

    private var showing = false

    /** 照 frame 摆（一轮主线程里改了几次的只说最后一次） */
    private fun show() {
        if (showing) return
        showing = true
        main.post {
            showing = false
            val f = frame
            tell("v " + f.zoom + " " + f.tx / dpr + " " + f.ty / dpr)
        }
    }

    /** 这台手机的窗口大小（重新接入时用） */
    val size: Pair<Int, Int> get() = natural ?: (80 to 24)

    private fun cellAt(x: Float, y: Float): Pair<Int, Int>? {
        val g = grid ?: return null
        return geo?.cellAt(frame, x, y, g.first, g.second)
    }

    // ---- 手指

    private enum class Drag { None, Scroll, Pan, Pinch, Pressed }

    private var drag = Drag.None
    private var downX = 0f
    private var downY = 0f
    private var lastX = 0f
    private var lastY = 0f
    private var pinchD = 0f
    private var pinchX = 0f
    private var pinchY = 0f
    private var acc = 0f
    private var tracker: VelocityTracker? = null
    private var gliding: Runnable? = null
    private val slop = ViewConfiguration.get(context).scaledTouchSlop.toFloat()
    private val longPress = Runnable {
        if (drag == Drag.None) {
            drag = Drag.Pressed
            performHapticFeedback(HapticFeedbackConstants.LONG_PRESS)
            pressBar(downX, downY)
        }
    }

    /** 手指都归这里，不交给 WebView（页面不拿焦点、不弹它自己的输入法、不选字） */
    override fun onInterceptTouchEvent(ev: MotionEvent): Boolean = true

    /**
     * 一个手指上下拖是滚动（像 iPhone：会话开了鼠标上报的是滚轮，备用屏上的是方向键，别的是回滚；只看的、没接着的总是回滚），都跟着手指走
     * （TermRoll：滚轮、方向键照节奏发，回滚让页面翻过去画；画面是拼好的那一条跟着手指挪，松手照惯性滑、停在整行上；滑着时按下停住）；
     * 页面还没量好时回滚一行一行地翻、松手时带着速度再滑一段。比屏幕宽时左右拖是平移。两个手指是缩放、平移。点一下：点在网址上打开它，
     * 别处接键盘。长按：在按的地方弹出一小条（粘贴、选择文字）
     */
    @SuppressLint("ClickableViewAccessibility")
    override fun onTouchEvent(ev: MotionEvent): Boolean {
        val t = tracker ?: VelocityTracker.obtain().also { tracker = it }
        t.addMovement(ev)
        when (ev.actionMasked) {
            MotionEvent.ACTION_DOWN -> {
                stopGlide()
                bar?.finish()
                roller.touchDown()
                drag = Drag.None
                rollDrag = false
                downX = ev.x
                downY = ev.y
                lastX = ev.x
                lastY = ev.y
                acc = 0f
                main.postDelayed(longPress, ViewConfiguration.getLongPressTimeout().toLong())
            }
            MotionEvent.ACTION_POINTER_DOWN -> {
                main.removeCallbacks(longPress)
                if (rollDrag) roller.cancelled(now()) else roller.letGo(now())
                rollDrag = false
                drag = Drag.Pinch
                pinchFrom(ev, -1)
            }
            MotionEvent.ACTION_POINTER_UP -> if (drag == Drag.Pinch) pinchFrom(ev, ev.actionIndex)
            MotionEvent.ACTION_MOVE -> move(ev)
            MotionEvent.ACTION_UP -> {
                main.removeCallbacks(longPress)
                when (drag) {
                    // 按下停住了跟着手指走的惯性、没拖就松开：停在最近的一行，不算点了一下
                    Drag.None -> if (!roller.letGo(now())) tap(ev.x, ev.y)
                    Drag.Scroll -> {
                        t.computeCurrentVelocity(1000)
                        if (rollDrag) lift(t.yVelocity) else glide(t.yVelocity, ev.x, ev.y)
                    }
                    else -> roller.letGo(now())
                }
                release()
            }
            MotionEvent.ACTION_CANCEL -> {
                main.removeCallbacks(longPress)
                if (rollDrag) roller.cancelled(now()) else roller.letGo(now())
                release()
            }
        }
        return true
    }

    private fun release() {
        drag = Drag.None
        rollDrag = false
        tracker?.recycle()
        tracker = null
    }

    private fun move(ev: MotionEvent) {
        when (drag) {
            Drag.Pinch -> if (ev.pointerCount >= 2) pinchMove(ev)
            Drag.Pressed -> {}
            else -> {
                if (drag == Drag.None) {
                    val dx = ev.x - downX
                    val dy = ev.y - downY
                    if (hypot(dx, dy) < slop) return
                    main.removeCallbacks(longPress)
                    drag = if (abs(dx) > abs(dy) && geo?.wide(frame) == true) Drag.Pan else Drag.Scroll
                    // 这一次拖动跟着手指走（TermRoll）；页面还没量好的照旧一行一行地翻 xterm.js 的回滚
                    if (drag == Drag.Scroll) rollDrag = roller.began(downX, downY, now())
                }
                val dx = ev.x - lastX
                val dy = ev.y - lastY
                lastX = ev.x
                lastY = ev.y
                if (drag == Drag.Pan) {
                    geo?.let { frame = it.pan(frame, dx, 0f) }
                    show()
                } else if (rollDrag) {
                    val step = cellH * dpr * frame.zoom
                    if (step > 0f) roller.dragged((dy / step).toDouble(), ev.x, ev.y, now())
                } else {
                    fingerScroll(dy, ev.x, ev.y)
                }
            }
        }
    }

    /** 两指的中点、距离（跳过正在抬起的那一个） */
    private fun pinchFrom(ev: MotionEvent, skip: Int) {
        val idx = (0 until ev.pointerCount).filter { it != skip }
        if (idx.size < 2) {
            pinchD = 0f
            return
        }
        val a = idx[0]
        val b = idx[1]
        pinchX = (ev.getX(a) + ev.getX(b)) / 2f
        pinchY = (ev.getY(a) + ev.getY(b)) / 2f
        pinchD = hypot(ev.getX(a) - ev.getX(b), ev.getY(a) - ev.getY(b))
    }

    private fun pinchMove(ev: MotionEvent) {
        val g = geo ?: return
        val x = (ev.getX(0) + ev.getX(1)) / 2f
        val y = (ev.getY(0) + ev.getY(1)) / 2f
        val d = hypot(ev.getX(0) - ev.getX(1), ev.getY(0) - ev.getY(1))
        var f = frame
        if (pinchD > 0f && d > 0f) f = g.zoomAt(f, d / pinchD, pinchX, pinchY)
        frame = g.pan(f, x - pinchX, y - pinchY)
        pinchX = x
        pinchY = y
        pinchD = d
        show()
    }

    /** 手指上下移了 dy：一格的高度算一下（往下拖是往回看），一次最多 8 下 */
    private fun fingerScroll(dy: Float, x: Float, y: Float) {
        val step = cellH * dpr * frame.zoom
        if (step <= 0f) return
        acc += dy
        val n = (acc / step).toInt()
        if (n == 0) return
        acc -= n * step
        scrollLines(-n.coerceIn(-STEP_MAX, STEP_MAX), x, y)
    }

    /** 滚 lines 行（负的往回看）：照 scrollTarget 发给会话（滚轮、方向键）或者翻 xterm.js 的回滚 */
    internal fun scrollLines(lines: Int, x: Float, y: Float) {
        when (scrollTarget) {
            ScrollTarget.Wheel -> (nearest(x, y) ?: (0 to 0)).let { (col, row) -> wheelAt(lines, row, col) }
            ScrollTarget.Arrows -> arrowKeys(lines)
            ScrollTarget.Native -> tell("l $lines")
        }
    }

    /** x、y 最近的是第几列、第几行（终端外面的也算；还没排好是 null） */
    private fun nearest(x: Float, y: Float): Pair<Int, Int>? {
        val g = grid ?: return null
        return geo?.nearest(frame, x, y, g.first, g.second)
    }

    /** lines 格滚轮（负的往上、往回看），报在第 row 行、第 col 列：页面照会话要的写法编好，几格一次交回来发出去 */
    private fun wheelAt(lines: Int, row: Int, col: Int) = tell("w $lines $col $row")

    /** lines 下方向键（负的是上），照程序要的写法（DECCKM 开着时是 SS3），一次写出去 */
    private fun arrowKeys(lines: Int) {
        val one = ESC + (if (appCursor) "O" else "[") + (if (lines < 0) "A" else "B")
        session.send(utf8(one.repeat(abs(lines))))
    }

    // ---- 手指拖着、会话里的程序自己翻页（TermRoll；docs/dev/android.md「终端」）

    /**
     * 现在上下拖是什么（iPhone 的 scrollTarget）：页面没好、只看的、没接着的总是 xterm.js 自己的回滚（发不了键）。手指按着的是屏幕上自己滚的
     * 一块时另算（TermRoll）
     */
    internal val scrollTarget: ScrollTarget
        get() = when {
            !pageReady || session.readOnly || !session.isOpen -> ScrollTarget.Native
            mouse -> ScrollTarget.Wheel
            altScreen && altScroll -> ScrollTarget.Arrows
            else -> ScrollTarget.Native
        }

    private val roller = TermRoll(
        object : TermRoll.Host {
            override val target: ScrollTarget get() = scrollTarget
            override val tool: String?
                get() = if (pageReady && session.keysReach && (mouse || !altScreen)) session.session.info.tool else null
            override val grid: Pair<Int, Int>? get() = this@TermView.grid
            override val cell: Double get() = cellH.toDouble()

            override fun cellAt(x: Float, y: Float): Pair<Int, Int>? = nearest(x, y)?.let { (col, row) -> row to col }

            override fun tell(s: String) = this@TermView.tell(s)

            override fun wheel(n: Int, row: Int, col: Int) = wheelAt(-n, row, col)

            override fun keys(n: Int, means: ScreenPanel.Means) = session.send(ScreenPanel.bytes(n, means, appCursor))

            override fun frames(on: Boolean) = rollFrames(on)
        },
    )

    /** 这一次拖动归 roller（拖起来时会话要滚轮、方向键） */
    private var rollDrag = false
    private var frameOn = false
    private val frameCb = Choreographer.FrameCallback { t -> rollFrame(t) }

    /** roller 要每一帧叫它一次（Choreographer：照屏幕的刷新率，iPhone 的 CADisplayLink）的时候开着 */
    private fun rollFrames(on: Boolean) {
        if (on == frameOn) return
        frameOn = on
        val c = Choreographer.getInstance()
        if (on) c.postFrameCallback(frameCb) else c.removeFrameCallback(frameCb)
    }

    private fun rollFrame(nanos: Long) {
        if (!frameOn) return
        // 一帧多长、降到稳定的 60 时隔几次走一次归 roller（照实际叫的间隔；屏幕报的刷新率只在还没量过时用）
        roller.vsync(nanos / 1e9, (display?.refreshRate?.takeIf { it >= 1f } ?: 60f).toDouble())
        if (frameOn) Choreographer.getInstance().postFrameCallback(frameCb)
    }

    /** 和 Choreographer 给的帧的时刻一样的钟（秒） */
    private fun now(): Double = System.nanoTime() / 1e9

    /** 归 roller 的这一次拖动松手了：手指每秒走 v 像素（往下是正），够快（终端原样大小时每秒 FLING_MIN 点）就照惯性滑 */
    private fun lift(v: Float) {
        val scale = dpr * frame.zoom
        val step = cellH * scale
        if (step <= 0f) return roller.cancelled(now())
        roller.lifted((v / step).toDouble(), abs(v / scale) > TermRoll.FLING_MIN, now())
    }

    /**
     * 页面拷下的一帧（拖着的时候每画好一帧一次）：头一行是第几次拖动、编号、拷它花的毫秒、停没停在最新那一屏、停靠着的窗口的那条竖线，
     * 后面一行一行是屏幕上每一行的字；翻 xterm.js 自己的回滚时毫秒后面是翻到第几行、能翻到哪、画到了第几次，字只有还没定拖的是什么时才带
     */
    private fun drewFrame(s: String) {
        val nl = s.indexOf('\n')
        if (nl < 0) return
        val head = s.substring(0, nl).split(' ')
        val ms = head.getOrNull(2)?.toDoubleOrNull() ?: return
        val n = head.filterIndexed { i, _ -> i != 2 }.map { it.toIntOrNull() ?: return }
        val rows = if (nl + 1 < s.length) s.substring(nl + 1).split('\n') else emptyList()
        when (n.size) {
            6 -> roller.drewLocal(n[0], n[1], ms, n[2], n[3], n[4], n[5], ScreenText(rows))
            5 -> roller.drew(n[0], n[1], ScreenText(rows, if (n[3] > 0) ScreenPanel.Bar(n[3], n[4]) else null), ms, newest = n[2] == 1)
        }
    }

    /**
     * TestDriver 用：当成手指在终端当中往下拖 rows 行（seconds 秒匀速拖完；负的是往上拖），松手时每秒还走 fling 行，拖动的那一路和手指的
     * 一样（TermRoll.testSwipe）。终端比这一块矮的时候（会话照电脑上的窗口排、缩小了画）摆在上面，这一块的当中就不在终端上了。halfway：
     * 松手的那一刻；停稳了交出 TermRoll.rolled（拖不了是 no）
     */
    internal fun testSwipe(rows: Double, seconds: Double, fling: Double, halfway: () -> Unit, done: (String) -> Unit) {
        val g = geo
        val w = if (g == null) width.toFloat() else min(width.toFloat(), g.contentW * frame.zoom)
        val h = if (g == null) height.toFloat() else min(height.toFloat(), g.contentH * frame.zoom)
        roller.testSwipe(rows, seconds, fling, w / 2, h / 2, now(), halfway, done)
    }

    /** 终端照多大排了（列、行；TestDriver 用） */
    internal val shownGrid: Pair<Int, Int>? get() = grid

    /** 松手时还在滑：照 iPhone 的减速（每毫秒乘 0.996），慢到一定程度停 */
    private fun glide(vy: Float, x: Float, y: Float) {
        val dp = resources.displayMetrics.density
        if (abs(vy) < GLIDE_FROM * dp) return
        var v = vy
        var last = SystemClock.uptimeMillis()
        val r = object : Runnable {
            override fun run() {
                val now = SystemClock.uptimeMillis()
                val dt = (now - last).coerceAtLeast(1L).toFloat()
                last = now
                v *= DECAY.pow(dt)
                if (abs(v) < GLIDE_TO * dp) {
                    gliding = null
                    return
                }
                fingerScroll(v * dt / 1000f, x, y)
                postOnAnimation(this)
            }
        }
        gliding = r
        postOnAnimation(r)
    }

    private fun stopGlide() {
        gliding?.let { removeCallbacks(it) }
        gliding = null
    }

    private fun tap(x: Float, y: Float) {
        val c = cellAt(x, y)
        if (!pageReady || c == null) {
            focusKeyboard()
            return
        }
        askedLink = { url -> if (!openLink(url)) focusKeyboard() }
        tell("k " + c.first + " " + c.second)
    }

    /** 只开 http、https 的、有主机名的网址（交给浏览器） */
    private fun openLink(url: String): Boolean {
        val u = Uri.parse(url)
        if ((u.scheme != "http" && u.scheme != "https") || u.host.isNullOrEmpty()) return false
        return try {
            context.startActivity(Intent(Intent.ACTION_VIEW, u).addCategory(Intent.CATEGORY_BROWSABLE))
            true
        } catch (e: ActivityNotFoundException) {
            false
        }
    }

    /** 屏幕上看得到的那几行字（「选择文字」） */
    fun screenText(got: (String) -> Unit) {
        if (!pageReady) return got("")
        askedText = got
        tell("t")
    }

    // ---- 长按的那一小条、粘贴

    /** 长按弹出的那一小条（系统的浮动工具条） */
    private var bar: ActionMode? = null

    /**
     * 长按：在按的地方弹出一小条（系统的浮动工具条，和输入框里长按一样；iPhone 上是 SwiftTerm 长按弹的那一条）：粘贴（能粘贴时）、
     * 选择文字。再按终端、盖上一整页、终端没了就收起来
     */
    private fun pressBar(x: Float, y: Float) {
        bar?.finish()
        bar = startActionMode(
            object : ActionMode.Callback2() {
                override fun onCreateActionMode(mode: ActionMode, menu: Menu): Boolean {
                    if (canPaste) menu.add(Menu.NONE, PASTE, 0, "粘贴")
                    if (onSelect != null) menu.add(Menu.NONE, SELECT, 1, "选择文字")
                    return menu.size() > 0
                }

                override fun onPrepareActionMode(mode: ActionMode, menu: Menu) = false

                override fun onActionItemClicked(mode: ActionMode, item: MenuItem): Boolean {
                    mode.finish()
                    when (item.itemId) {
                        PASTE -> paste()
                        SELECT -> onSelect?.invoke()
                    }
                    return true
                }

                override fun onDestroyActionMode(mode: ActionMode) {
                    if (bar === mode) bar = null
                }

                override fun onGetContentRect(mode: ActionMode, view: View, outRect: Rect) {
                    outRect.set(x.toInt(), y.toInt(), x.toInt() + 1, y.toInt() + 1)
                }
            },
            ActionMode.TYPE_FLOATING,
        )
    }

    /**
     * 能粘贴：能打字（不是只看的、接着、没盖着一整页）、剪贴板里有字，或者只有图片、会话收图片（只看说明不读内容：Android 12 起读了系统会
     * 提示「已粘贴」）
     */
    val canPaste: Boolean
        get() = !session.readOnly && session.isOpen && !covered && pageReady &&
            (clipboardHasText(context) || session.canPasteImage && clipboardImageOnly(context))

    /**
     * 粘贴（长按的那一小条、终端的菜单、实体键盘的 Ctrl+Alt+V）：剪贴板里只有图片、会话收图片时贴图片（pasteImage）；不然贴字，交给页面
     * （xterm.js 的 paste：换行换成回车，程序开了括号粘贴模式时前后包上，和 iPhone 的 SwiftTerm 一样）。贴了回 true
     */
    fun paste(): Boolean {
        if (session.readOnly || !session.isOpen || covered || !pageReady) return false
        if (session.canPasteImage) clipboardImageUri(context)?.let {
            pasteImage(it)
            return true
        }
        val text = clipboardText(context) ?: return false
        // 页面滚到最下面：正跟着手指走的这一次拖动到此为止
        roller.typed()
        tell("p" + text)
        return true
    }

    // ---- 贴图片（docs/dev/remote.md「贴图片」，和 Mac App、iPhone 一样）

    /**
     * 贴一张图片（剪贴板里的、拖进来的）：在后台读出它的内容（PNG、JPEG、GIF、WebP 原样取，别的格式——HEIC 这类——转成 PNG：imageBytes），
     * 读好了在主线程上交给会话（TerminalSession.pasteImage：经会话的通道送给宿主，宿主存下来、把路径敲给里面的程序；没送出去的马上说原因）。
     * 读不出来的不贴（和 iPhone 一样不说）。done：读完了（拖进来的放开读的权限）
     */
    private fun pasteImage(uri: Uri, done: () -> Unit = {}) {
        val resolver = context.applicationContext.contentResolver
        Thread {
            val data = imageBytes(resolver, uri)
            main.post {
                done()
                if (data != null) session.pasteImage(data)
            }
        }.start()
    }

    /**
     * 拖进终端的一张图片（从「文件」「相册」、别的 App 里拖来的；平板上分屏时常用，和 iPad、Mac App 把图片拖进终端一样）：会话收图片、
     * 能操作、接着、没盖着一整页时才接（拖着的里有图片）；放下时只认一张，请系统给读它的权限，读完放开。别的拖动照常交给里面的页面
     */
    override fun dispatchDragEvent(event: DragEvent): Boolean {
        val d = event.clipDescription
        val wanted = d != null && !covered && session.canPasteImage && ClipImage.has(List(d.mimeTypeCount) { d.getMimeType(it) })
        if (!wanted) return super.dispatchDragEvent(event)
        if (event.action == DragEvent.ACTION_DROP) {
            val clip = event.clipData
            val uri = clip?.takeIf { it.itemCount == 1 }?.getItemAt(0)?.uri ?: return false
            val grant = activity()?.requestDragAndDropPermissions(event)
            pasteImage(uri) { grant?.release() }
        }
        return true
    }

    /** 这个终端所在的那一页（拖进来的图片要它向系统要读的权限；在不在分屏里） */
    private fun activity(): Activity? {
        var c: Context? = context
        while (c is ContextWrapper) {
            if (c is Activity) return c
            c = c.baseContext
        }
        return null
    }

    // ---- 键盘

    private val imm: InputMethodManager? get() = context.getSystemService(InputMethodManager::class.java)

    /** 实体键盘上按了的死键（´ ^ ¨……）：等下一个键合成（DeadKeys） */
    private val dead = DeadKeys(KeyCharacterMap::getDeadChar)

    /** 接键盘（能打字的会话）：点了终端；App 自己接的（刚打开这些）经 takeKeyboard */
    fun focusKeyboard() {
        if (session.readOnly) return
        wantsKeyboard = true
        requestFocus()
        imm?.showSoftInput(this, 0)
    }

    fun hideKeyboard() {
        wantsKeyboard = false
        imm?.hideSoftInputFromWindow(windowToken, 0)
    }

    /**
     * 盖着一整页（配对、新建会话、调整顺序：AppState.overlaid）：不收按键、输入法打的字（实体键盘打的不进被盖住的会话），收起键盘；
     * 拿掉以后原来接着键盘的接回去
     */
    var covered = false
        set(on) {
            if (field == on) return
            field = on
            if (on) {
                bar?.finish()
                held = wantsKeyboard && hasFocus()
                if (held) imm?.hideSoftInputFromWindow(windowToken, 0)
            } else if (held) {
                held = false
                // 盖上以前接着键盘的照样弹回来（平板、分屏里也是：用户自己点出来的）；盖着时 App 要接的照 takeKeyboard（平板、分屏里不一定弹）
                if (current) post { if (wantsKeyboard) focusKeyboard() else takeKeyboard() }
            }
        }

    /** 盖着时接着键盘、或者要接键盘（拿掉以后接回去） */
    private var held = false

    /** 正在用的那一格（手机上整页的终端总是）：盖着的那一页拿掉以后只有它接回键盘（新建会话起来了，正在用的是新会话那一格） */
    var current = true

    override fun onAttachedToWindow() {
        super.onAttachedToWindow()
        // 能打字的会话一打开就接键盘（手机上，iPhone 也这样）；只看的只拿焦点。平板分栏里不是正在用的那一格不接；盖着一整页时等拿掉再接；
        // 平板、展开的折叠屏上和分屏里没接实体键盘时只拿焦点（takeKeyboard）
        if (autofocus) post { takeKeyboard() }
    }

    /** 离开了窗口：跟着手指走的这一次拖动到此为止（iPhone 的 didMoveToWindow） */
    override fun onDetachedFromWindow() {
        roller.end()
        super.onDetachedFromWindow()
    }

    /**
     * App 自己接键盘（刚打开、平板分栏里换到这一格、盖着的那一页拿掉）：能打字的接键盘；只看的只拿焦点（接着实体键盘时焦点不留在别处），
     * 别的格弹着的软键盘收起来。平板、展开的折叠屏上和分屏、自由窗口里没接实体键盘时也只拿焦点、不弹（TermInput.popsKeyboard：软键盘要盖住
     * 一大片），点了终端才弹；软键盘正在别的终端上弹着的照样接过来（不多占地方）。盖着一整页时等拿掉再接
     */
    fun takeKeyboard() {
        if (covered) {
            held = true
            return
        }
        val config = resources.configuration
        if (!session.readOnly && TermInput.popsKeyboard(config.isTablet, windowed(), config.hardKeys, keyboardOnTerminal())) {
            focusKeyboard()
        } else {
            wantsKeyboard = false
            requestFocus()
            imm?.hideSoftInputFromWindow(windowToken, 0)
        }
    }

    /** 在分屏、自由窗口里（isInMultiWindowMode：Motion.kt 的 barsStay 一样看） */
    private fun windowed(): Boolean = activity()?.isInMultiWindowMode == true

    /**
     * 键盘已经在这一页的终端上：这一格刚点过、要着键盘（平板分栏里点了这一格的终端，软键盘还在弹出来的路上），或者软键盘正弹着、
     * 接着它的是别的终端（分栏里换一格时：键盘本来就在）
     */
    private fun keyboardOnTerminal(): Boolean {
        val f = rootView.findFocus() as? TermView ?: return false
        if (!f.wantsKeyboard) return false
        return f === this || ViewCompat.getRootWindowInsets(this)?.isVisible(WindowInsetsCompat.Type.ime()) == true
    }

    override fun onFocusChanged(gainFocus: Boolean, direction: Int, previouslyFocusedRect: Rect?) {
        super.onFocusChanged(gainFocus, direction, previouslyFocusedRect)
        downKey = 0
        if (gainFocus) onFocus?.invoke()
    }

    override fun onCheckIsTextEditor(): Boolean = !session.readOnly

    override fun onCreateInputConnection(outAttrs: EditorInfo): InputConnection? {
        if (session.readOnly) return null
        // 不要输入法的候选、自动更正（终端里的字一个一个算数）；中文、日文的输入法照常拼，提交了才发
        outAttrs.inputType = InputType.TYPE_CLASS_TEXT or InputType.TYPE_TEXT_FLAG_NO_SUGGESTIONS or InputType.TYPE_TEXT_FLAG_MULTI_LINE
        outAttrs.imeOptions = EditorInfo.IME_ACTION_NONE or EditorInfo.IME_FLAG_NO_ENTER_ACTION or
            EditorInfo.IME_FLAG_NO_EXTRACT_UI or EditorInfo.IME_FLAG_NO_FULLSCREEN
        outAttrs.initialSelStart = 0
        outAttrs.initialSelEnd = 0
        return Input(this)
    }

    override fun onKeyDown(keyCode: Int, event: KeyEvent): Boolean {
        if (event.repeatCount == 0) {
            downKey = keyCode
        } else if (keyCode != downKey && TermInput.ctrlC(keyCode, event.isCtrlPressed, event.isAltPressed, event.isShiftPressed, event.isMetaPressed)) {
            // 按住 Ctrl+C 关掉了上一格、焦点到了这一格：后面的连发不是在这一格按的，吞掉（不然这一格的程序收到一串 Ctrl+C，Claude Code 两下就退出了）
            return true
        }
        return key(event) || super.onKeyDown(keyCode, event)
    }

    override fun onKeyUp(keyCode: Int, event: KeyEvent): Boolean {
        if (keyCode == downKey) downKey = 0
        return super.onKeyUp(keyCode, event)
    }

    /** 按键条、「快捷键」菜单按的键：照会话里的程序现在要的写法编（kitty 键盘协议开没开、方向键用不用 SS3），和打的字一样经 typedKeys。只看的不发 */
    fun press(k: TermKey) {
        if (session.readOnly || covered) return
        typedKeys(KeyEncoder.bytes(k, mode()))
    }

    private fun mode() = KeyMode(kittyFlags, appCursor)

    /** 敲的发出去，终端滚到最下面（和 iPhone 上一样）：正跟着手指走的这一次拖动到此为止 */
    private fun typedBytes(b: ByteArray) {
        roller.typed()
        session.send(b)
        tell("b")
    }

    /** 打一个字（死键的那个符号） */
    private fun typedChar(cp: Int) = typedBytes(utf8(String(Character.toChars(cp))))

    /** 输入法提交的一段字（带着换行的一段是粘贴：交给页面） */
    internal fun typed(text: String) {
        if (session.readOnly || covered || text.isEmpty()) return
        val b = TermInput.typed(text, ctrl, mode())
        ctrl = false
        if (b == null) {
            // 粘贴：页面滚到最下面
            roller.typed()
            tell("p" + text)
        } else {
            typedKeys(b)
        }
    }

    /**
     * 打的字、实体键盘的键、按键条和「快捷键」菜单按的键（iPhone 的这几样都经 SwiftTerm 的 send 到 typed）：按键送不到会话里的程序时
     * （正在接、断了在重新连接、结束了）的 Ctrl+C 是关掉这个终端（TerminalSession.onCtrlC），别的照常发
     */
    private fun typedKeys(b: ByteArray) {
        if (!session.keysReach && KeyEncoder.isCtrlC(b)) {
            session.onCtrlC?.invoke()
            return
        }
        typedBytes(b)
    }

    internal fun composingNow(text: String) {
        if (composing != text) composing = text
    }

    /** 一个按键事件（实体键盘、输入法发的退格和回车）：不归终端的（返回键、音量键、单按的修饰键……）回 false */
    internal fun key(event: KeyEvent): Boolean {
        val code = event.keyCode
        if (covered || KeyEvent.isModifierKey(code)) return false
        // 只看的终端不接键盘（不弹软键盘），实体键盘的键到不了程序：Ctrl+C 是关掉这个终端（docs/dev/remote.md「Ctrl+C 退出」），别的键不归终端
        if (session.readOnly) {
            if (!TermInput.ctrlC(code, event.isCtrlPressed, event.isAltPressed, event.isShiftPressed, event.isMetaPressed)) return false
            if (event.repeatCount == 0) session.onCtrlC?.invoke()
            return true
        }
        val ms = event.metaState
        val keep = ms and (KeyEvent.META_CTRL_MASK or KeyEvent.META_META_MASK).inv()
        // 右边的 Alt 在有 AltGr 的键盘布局里是打字用的（德文键盘的 AltGr+Q 是 @）：连着它取得到字就是这个字，取不到（美式键盘）才算 Alt
        val altGr = if (ms and KeyEvent.META_ALT_RIGHT_ON != 0 && ms and KeyEvent.META_ALT_LEFT_ON == 0) event.getUnicodeChar(keep) else 0
        val c = if (altGr != 0) altGr else event.getUnicodeChar(keep and KeyEvent.META_ALT_MASK.inv())
        val withAlt = event.isAltPressed && altGr == 0
        val withCtrl = event.isCtrlPressed
        val shift = event.isShiftPressed
        val meta = event.isMetaPressed
        // Ctrl+Alt+V 粘贴（iPad 的 ⌘V：⌘ 在这边是 Ctrl+Alt，KeyCommand；Termux 也这样），Ctrl+V 照常发给程序（Claude Code 拿它贴图片）
        if (code == KeyEvent.KEYCODE_V && withCtrl && withAlt && !shift && !meta) {
            // 按住不放的不连着贴
            if (event.repeatCount == 0) paste()
            return true
        }
        if (c and KeyCharacterMap.COMBINING_ACCENT != 0) {
            // 死键：先记着，和下一个字合成
            val before = dead.press(c and KeyCharacterMap.COMBINING_ACCENT_MASK)
            if (before != 0) typedChar(before)
            return true
        }
        val accent = dead.pending
        val composed = dead.composed(c, !withCtrl && !withAlt && !meta)
        val char = if (composed > 0) composed else c
        // PageUp、PageDown 不带修饰键、程序没开 DECCKM、不在备用屏上：翻这台手机上的回滚（SwiftTerm 也这样；备用屏上没有回滚，发给程序）
        val page = (code == KeyEvent.KEYCODE_PAGE_UP || code == KeyEvent.KEYCODE_PAGE_DOWN) &&
            !withCtrl && !withAlt && !shift && !meta && !appCursor && !altScreen
        val latched = ctrl && char > 0
        val b = if (page) {
            null
        } else {
            // 不算 Shift 的字（小写的字母）：和 Ctrl、Alt 一起按的照它报（TermInput.hardware）
            val p = event.getUnicodeChar(ms and NOT_PLAIN.inv())
            val plain = if (p and KeyCharacterMap.COMBINING_ACCENT != 0) p and KeyCharacterMap.COMBINING_ACCENT_MASK else p
            TermInput.hardware(code, char, plain, withCtrl || latched, withAlt, shift, meta, mode()) ?: return false
        }
        // 记着的死键这一下用掉了：合不成的先打出这个符号
        dead.clear()
        if (accent != 0 && composed <= 0) typedChar(accent)
        if (b == null) {
            val rows = grid?.second ?: 24
            tell("l " + (if (code == KeyEvent.KEYCODE_PAGE_UP) -rows else rows))
            return true
        }
        if (latched) ctrl = false
        typedKeys(b)
        return true
    }

    // ---- 剪贴板

    /**
     * 会话里的程序往剪贴板里放字（OSC 52；Claude Code 的 /copy 这样做）：只在 App 在前台、终端接着键盘时放（点了「收起键盘」、盖着一整页
     * 就不算；iPhone 也这样），最多 1 MiB、要是正经的 UTF-8。只看的（别人共享来的都是）不放。读剪贴板的页面不答
     */
    private fun clip(b64: String) {
        if (session.readOnly || !wantsKeyboard || covered || !hasFocus() || !hasWindowFocus()) return
        val bytes = unb64(b64) ?: return
        if (bytes.isEmpty() || bytes.size > CLIP_MAX) return
        val text = try {
            Charsets.UTF_8.newDecoder().decode(ByteBuffer.wrap(bytes)).toString()
        } catch (e: CharacterCodingException) {
            return
        }
        copyText(context, text)
    }

    // ---- 收尾

    /** 关掉页面：端口、WebView */
    private fun dropPage() {
        port?.close()
        port = null
        web?.let {
            removeView(it)
            it.destroy()
        }
        web = null
        pageReady = false
    }

    /** 页面的进程没了：换一个新的 WebView，接上以后要宿主重放（画面是空的） */
    private fun rebuild() {
        if (web == null) return
        roller.end()
        dropPage()
        grid = null
        natural = null
        geo = null
        replay = session.everOpen
        if (session.sink === sinkFn) session.sink = null
        build()
    }

    /** 终端那一页没了（返回、换了会话）：放开会话、关掉 WebView */
    fun dispose() {
        main.removeCallbacksAndMessages(null)
        stopGlide()
        roller.end()
        bar?.finish()
        if (session.sink === sinkFn) session.sink = null
        if (session.sizeSink === sizeFn) session.sizeSink = null
        if (session.surface === this) session.surface = null
        if (session.keyboard === keyboardFn) session.keyboard = null
        onFocus = null
        dropPage()
    }

    companion object {
        private const val TAG = "cca-term"

        /** 长按的那一小条里的两项 */
        private const val PASTE = 1
        private const val SELECT = 2
        private const val HOST = "appassets.androidplatform.net"
        private const val ORIGIN = "https://" + HOST
        private val ESC = Char(0x1b).toString()

        /** 不算这几样修饰键时键上的字：TermView.key 的 plain */
        private const val NOT_PLAIN =
            KeyEvent.META_CTRL_MASK or KeyEvent.META_ALT_MASK or KeyEvent.META_META_MASK or KeyEvent.META_SHIFT_MASK or KeyEvent.META_CAPS_LOCK_ON

        /** 一条消息最多带这么多字节的输出（base64 以前） */
        private const val CHUNK = 192 * 1024

        /** 会话往剪贴板里放的最多这么多字节 */
        private const val CLIP_MAX = 1 shl 20

        /** 手指拖动一次最多滚几下 */
        private const val STEP_MAX = 8

        /** 松手时快过这个（dp/秒）才接着滑，慢到这个就停；每毫秒乘 DECAY（和 iPhone 的一样） */
        private const val GLIDE_FROM = 150f
        private const val GLIDE_TO = 40f
        private const val DECAY = 0.996f

        /** xterm.js 5.5 要的最低的 Chromium（WebView）大版本 */
        const val MIN_WEBVIEW = 80

        /** TestDriver 用（只在调试版里说）：终端照多大排了（shown 列 行）、报给会话的这块屏幕的大小（natural 列 行）、这一块改了大小（view 宽 高，像素） */
        @Volatile
        var sizeSpy: ((String) -> Unit)? = null

        /** 页面要的文件：只给 assets/term/ 里的这几个 */
        private val FILES = mapOf(
            "index.html" to "text/html",
            "term.js" to "text/javascript",
            "xterm.js" to "text/javascript",
            "xterm.css" to "text/css",
        )

        private val NO_STORE = mapOf("Cache-Control" to "no-store")

        /** 页面只能用自己的脚本、样式（xterm.js 的 DOM 画法要内联的样式），什么都连不了、读不了 */
        private const val CSP =
            "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"

        fun serve(assets: AssetManager, url: Uri): WebResourceResponse {
            val name = url.path?.removePrefix("/term/")
            val type = name?.let { FILES[it] }
            if (url.scheme != "https" || url.host != HOST || name == null || type == null) {
                return WebResourceResponse("text/plain", "utf-8", 404, "Not Found", NO_STORE, ByteArrayInputStream(ByteArray(0)))
            }
            val headers = if (name == "index.html") NO_STORE + ("Content-Security-Policy" to CSP) else NO_STORE
            return WebResourceResponse(type, "utf-8", 200, "OK", headers, assets.open("term/" + name))
        }

        /** 这台机器的 WebView 画不了终端时说为什么（没有 WebView、版本太旧）；画得了是 null */
        fun webProblem(): String? {
            val pkg = try {
                WebView.getCurrentWebViewPackage()
            } catch (e: Exception) {
                null
            }
            val version = pkg?.versionName ?: return Texts.webViewMissing
            val major = version.substringBefore('.').toIntOrNull()
            return if (major == null || major < MIN_WEBVIEW) Texts.webViewOld(version, MIN_WEBVIEW) else null
        }
    }
}

/** 放进剪贴板（终端里的「全部复制」、会话里的程序经 OSC 52 放的） */
internal fun copyText(c: Context, text: String) {
    c.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(ClipData.newPlainText("cca", text))
}

/** 剪贴板里的文字，原样（Android 10 起只有在前台的 App 读得到；12 起系统会提示「cca 已粘贴剪贴板里的内容」）；没有、是空的是 null */
internal fun clipboardText(c: Context): String? {
    val cm = c.getSystemService(ClipboardManager::class.java) ?: return null
    val clip = cm.primaryClip ?: return null
    if (clip.itemCount == 0) return null
    return clip.getItemAt(0).coerceToText(c)?.toString()?.takeIf { it.isNotEmpty() }
}

/** 剪贴板里有没有字：只看说明（MIME 类型），不读内容，系统不提示 */
internal fun clipboardHasText(c: Context): Boolean =
    c.getSystemService(ClipboardManager::class.java)?.primaryClipDescription?.hasMimeType("text/*") == true

/** 剪贴板里只有图片、没有字（ClipImage.only）：只看说明，不读内容，系统不提示 */
internal fun clipboardImageOnly(c: Context): Boolean {
    val d = c.getSystemService(ClipboardManager::class.java)?.primaryClipDescription ?: return false
    return ClipImage.only(List(d.mimeTypeCount) { d.getMimeType(it) })
}

/** 剪贴板里只有图片时那张图片的地址（读了剪贴板：只在用户点了「粘贴」、按了 Ctrl+Alt+V 时调）；不是只有图片、没有地址是 null */
internal fun clipboardImageUri(c: Context): Uri? {
    if (!clipboardImageOnly(c)) return null
    val clip = c.getSystemService(ClipboardManager::class.java)?.primaryClip ?: return null
    return (0 until clip.itemCount).firstNotNullOfOrNull { clip.getItemAt(it).uri }
}

/**
 * 一张图片的内容（在后台调）：最多读到比上限（ImagePaste.max）多一个字节，超过上限的送之前 ImagePaste.check 说太大。PNG、JPEG、GIF、
 * WebP 原样取；别的格式（HEIC 这类，系统解得开的）转成 PNG，和 iPhone 的 clipboardImage 一样（原图就超过上限的不转：压缩过的图转成 PNG
 * 只会更大）；解不开的原样交出去，check 说只能贴那几种。读不出来是 null（不贴，和 iPhone 一样不说）
 */
internal fun imageBytes(resolver: ContentResolver, uri: Uri): ByteArray? {
    val raw = try {
        resolver.openInputStream(uri)?.use { input -> readUpTo(input, ImagePaste.max) }
    } catch (e: Exception) {
        null
    } ?: return null
    if (ImagePaste.format(raw) != null || raw.size > ImagePaste.max) return raw
    return try {
        val bitmap = BitmapFactory.decodeByteArray(raw, 0, raw.size) ?: return raw
        ByteArrayOutputStream().also { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }.toByteArray()
    } catch (e: OutOfMemoryError) {
        raw
    }
}

/** 从流里读，最多读到 max + 1 个字节（超过 max 就不再读） */
private fun readUpTo(input: java.io.InputStream, max: Int): ByteArray {
    val out = ByteArrayOutputStream()
    val buf = ByteArray(64 * 1024)
    while (out.size() <= max) {
        val n = input.read(buf, 0, minOf(buf.size, max + 1 - out.size()))
        if (n < 0) break
        out.write(buf, 0, n)
    }
    return out.toByteArray()
}

/**
 * 输入法接的那一头（照 Termux 的做法）：编辑框里只放正在拼的字，一提交就整段发出去、清空——输入法要删字时编辑框是空的，
 * 只能发退格键（sendKeyEvent）或者 deleteSurroundingText，这两样都当退格发
 */
private class Input(private val v: TermView) : BaseInputConnection(v, true) {
    override fun commitText(text: CharSequence?, newCursorPosition: Int): Boolean {
        super.commitText(text, newCursorPosition)
        send()
        return true
    }

    override fun finishComposingText(): Boolean {
        super.finishComposingText()
        send()
        return true
    }

    override fun setComposingText(text: CharSequence?, newCursorPosition: Int): Boolean {
        super.setComposingText(text, newCursorPosition)
        v.composingNow(text?.toString() ?: "")
        return true
    }

    override fun deleteSurroundingText(beforeLength: Int, afterLength: Int): Boolean {
        val e = editable
        if (e == null || e.isEmpty()) {
            repeat(beforeLength.coerceIn(0, 64)) { v.press(TermKey(TermKey.Base.Backspace)) }
            return true
        }
        return super.deleteSurroundingText(beforeLength, afterLength)
    }

    override fun sendKeyEvent(event: KeyEvent): Boolean {
        if (event.action == KeyEvent.ACTION_DOWN) v.key(event)
        return true
    }

    override fun performEditorAction(actionCode: Int): Boolean {
        v.press(TermKey(TermKey.Base.Enter))
        return true
    }

    /** 拼好的、提交了的：整段发出去，编辑框清空 */
    private fun send() {
        val e = editable ?: return
        val s = e.toString()
        e.clear()
        v.composingNow("")
        if (s.isNotEmpty()) v.typed(s)
    }
}

/** 终端的字号（xterm.js 的 px）：手机 12、平板 14（Root.kt 的 GridGuess 照它估新会话的大小） */
internal fun termFontSize(tablet: Boolean): Int = if (tablet) 14 else 12
