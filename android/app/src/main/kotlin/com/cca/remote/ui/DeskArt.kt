// 总览里一个账号的插画（ios/App/Views/DeskArt.swift，iPhone 照 Mac App 的 DeskArt.swift 搬的，画法一样；Canvas 画的，没有图片资源）：
// 桌子、显示器、椅子、坐着的人（身子是账号色，脸是账号的头像）。设计空间 240×168，按宽度缩放。显示器上是这个账号此刻的状态；不动的画一次留着，会动的部分
// （打字、滚动的代码、热气、zZ、犯困时点头）另画在上面，只在 animate 时走（系统没关动画、没开省电模式；几个工位照同一个钟，见 Stage.kt）。
// 额度快用完（或者用完了、还开着）时在用、空闲的人犯困：头一点一点，头顶一个快没电的电池在闪。家具一律中性灰（不带含义），账号色只用在人、地毯和屏幕上。
// 画面参考办公室，界面上的字照实说（在用、空闲、额度用完、几点恢复、未登录、账号不符），不用比喻的词
package com.cca.remote.ui

import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.IntentFilter
import android.database.ContentObserver
import android.os.Handler
import android.os.Looper
import android.os.PowerManager
import android.provider.Settings
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathFillType
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.clipPath
import androidx.compose.ui.graphics.drawscope.clipRect
import androidx.compose.ui.graphics.drawscope.scale
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.core.content.ContextCompat
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.UsageText
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AccountTrouble
import kotlinx.coroutines.delay
import kotlin.math.PI
import kotlin.math.max
import kotlin.math.sin

/** 人的姿势 */
enum class DeskPose {
    /** 没人：椅子推开，账号色的外套搭在椅背上（未登录、登录失效） */
    Away,

    /** 坐着一个陌生人（登录的不是这个账号） */
    Stranger,

    /** 趴在桌上（额度用完了） */
    Sleeping,

    /** 扶着额头冒汗（出口有问题：最近一次出口检测；路由器上那一格的实况——端口连不上、节点选错了） */
    Sweating,

    /** 前倾打字（在用） */
    Typing,

    /** 往后靠、端着杯子（空闲） */
    Relaxed,
}

/** 显示器上演的 */
sealed interface DeskScreen {
    data class Login(val warn: Boolean) : DeskScreen

    data object Asleep : DeskScreen

    data class NoSignal(val severe: Boolean) : DeskScreen

    data object Standby : DeskScreen

    /** 只有命令行 */
    data object Terminal : DeskScreen

    /** 只有桌面 App */
    data object Chat : DeskScreen

    /** 两样都开着 */
    data object Split : DeskScreen
}

/** 一个账号画成什么样（照 Mac App 的 Employee.pose、screen、drowsy：在用时总是在打字，有问题时问题照样记着）；backAt：额度用完了、几点恢复（显示器上写） */
data class DeskLook(val pose: DeskPose, val screen: DeskScreen, val drowsy: Boolean, val backAt: Double?) {
    /** 有没有会动的 */
    val moves: Boolean get() = pose != DeskPose.Away && pose != DeskPose.Stranger

    /** 照哪一种钟走：只有热气、zZ、汗的慢一些就够 */
    val beat: Beat get() = if (pose == DeskPose.Typing || drowsy) Beat.Usual else Beat.Slow

    companion object {
        operator fun invoke(a: AccountStatus, m: AccountMood): DeskLook {
            val t = m.trouble
            val back = (t as? AccountTrouble.UsedUp)?.until
            if (m.busy) {
                // 旧版的宿主不说在用什么：当作只有命令行
                val screen = if (a.appOpen && a.cliSessions > 0) DeskScreen.Split else if (a.appOpen) DeskScreen.Chat else DeskScreen.Terminal
                return DeskLook(DeskPose.Typing, screen, t is AccountTrouble.UsedUp || m.nearLimit, null)
            }
            val (pose, screen) = when (t) {
                AccountTrouble.LoggedOut -> DeskPose.Away to DeskScreen.Login(false)
                AccountTrouble.Expired -> DeskPose.Away to DeskScreen.Login(true)
                AccountTrouble.WrongAccount -> DeskPose.Stranger to DeskScreen.Login(true)
                is AccountTrouble.Exit, AccountTrouble.PortClosed -> DeskPose.Sweating to DeskScreen.NoSignal(true)
                AccountTrouble.WrongNode -> DeskPose.Sweating to DeskScreen.NoSignal(false)
                is AccountTrouble.UsedUp -> DeskPose.Sleeping to DeskScreen.Asleep
                null -> DeskPose.Relaxed to DeskScreen.Standby
            }
            return DeskLook(pose, screen, t == null && m.nearLimit, if (pose == DeskPose.Sleeping) back else null)
        }
    }
}

/**
 * 系统允许画动画（没在系统设置里关掉动画、没开省电模式）：不然画静止的那一帧（iPhone 的减少动态效果、低电量模式）。
 * 开着这一页时改了也马上跟着（iPhone 的环境值一样）：听省电模式变了的广播、系统设置里动画时长的那一项。
 * covered：上面盖着一整页（终端、配对……：AppState.covered）。滑进来盖严了就停：底下的看不见（平板上的新手引导只盖中间一块，后面是压暗的，也停），
 * 动一下却要整个窗口重画一遍；一拿开马上接着动
 */
@Composable
fun rememberMotion(covered: Boolean): Boolean {
    val context = LocalContext.current
    var allowed by remember(context) { mutableStateOf(motionAllowed(context)) }
    DisposableEffect(context) {
        val saver = object : BroadcastReceiver() {
            override fun onReceive(c: Context, i: Intent) {
                allowed = motionAllowed(context)
            }
        }
        val scale = object : ContentObserver(Handler(Looper.getMainLooper())) {
            override fun onChange(selfChange: Boolean) {
                allowed = motionAllowed(context)
            }
        }
        ContextCompat.registerReceiver(context, saver, IntentFilter(PowerManager.ACTION_POWER_SAVE_MODE_CHANGED), ContextCompat.RECEIVER_NOT_EXPORTED)
        context.contentResolver.registerContentObserver(Settings.Global.getUriFor(Settings.Global.ANIMATOR_DURATION_SCALE), false, scale)
        onDispose {
            context.unregisterReceiver(saver)
            context.contentResolver.unregisterContentObserver(scale)
        }
    }
    val hidden by produceState(false, covered) {
        if (covered) delay(500)
        value = covered
    }
    return allowed && !hidden
}

private fun motionAllowed(context: Context): Boolean {
    val scale = Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f)
    val saving = context.getSystemService(PowerManager::class.java)?.isPowerSaveMode == true
    return scale > 0f && !saving
}

object DeskScene {
    const val designWidth = 240f
    const val designHeight = 168f

    /** 账号色（启动器的颜色，那台电脑给的）；没有时是中性的灰蓝 */
    fun accent(a: AccountStatus): Color = hexColor(a.color) ?: hexColor(0x7A8699)
}

/**
 * 一个工位（iPhone 的 DeskScene）。animate：让它动起来；now：「几点恢复」按这个时间算；width：画多宽（高照 240×168 的比例）。宽度由外面给：
 * 总览一行的卡片一样高（IntrinsicSize.Min），里面不能用 BoxWithConstraints
 */
@Composable
fun DeskScene(account: AccountStatus, look: DeskLook, animate: Boolean, now: Double, width: Dp, modifier: Modifier = Modifier) {
    val dark = palette.dark
    val accent = DeskScene.accent(account)
    val painter = remember(look.pose, look.screen, accent, dark, account.isAPI, look.drowsy) {
        DeskPainter(look.pose, look.screen, accent, OfficePalette(dark), account.isAPI, look.drowsy)
    }
    val t = stageClock(animate && look.moves, look.beat)
    Box(modifier.size(width, width * (DeskScene.designHeight / DeskScene.designWidth)).clearAndSetSemantics {}) {
        val s = width.value / DeskScene.designWidth
        Canvas(Modifier.fillMaxSize().keptLayer()) { inDesign { painter.draw(this) } }
        if (look.moves) Canvas(Modifier.fillMaxSize().ownLayer()) { inDesign { painter.drawMoving(this, t.value) } }
        DeskFace(account, painter, s, t)
        look.backAt?.let { until ->
            // 额度用完时显示器上写几点恢复
            val r = painter.screenRect
            val full = with(LocalDensity.current) { (8.5f * s).dp.toSp() }
            Box(
                Modifier.offset(((r.left + 4) * s).dp, ((r.center.y + 9 - 6) * s).dp).width(((r.width - 8) * s).dp).height((12 * s).dp),
                contentAlignment = Alignment.Center,
            ) {
                BasicText(
                    UsageText.backTime(until, now),
                    style = TextStyle(color = OfficePalette.moon, fontSize = full, fontWeight = FontWeight.SemiBold, textAlign = TextAlign.Center, fontFeatureSettings = Type.digits),
                    maxLines = 1,
                    autoSize = TextAutoSize.StepBased(minFontSize = full * 0.6f, maxFontSize = full),
                )
            }
        }
    }
}

/** 坐标照设计空间写 */
private inline fun DrawScope.inDesign(block: DrawScope.() -> Unit) = (size.width / DeskScene.designWidth).let { k -> scale(k, k, Offset.Zero, block) }

/** 放在设计空间里某一点（中心）、多大（设计空间的单位）的一样东西；turned：再挪、转 */
@Composable
private fun Placed(x: Float, y: Float, size: Float, s: Float, turned: Modifier = Modifier, content: @Composable () -> Unit) {
    Box(
        Modifier.offset(((x - size / 2) * s).dp, ((y - size / 2) * s).dp).size((size * s).dp).then(turned),
        contentAlignment = Alignment.Center,
    ) { content() }
}

/** 脸（账号的头像）；陌生人是灰色的问号，真主人的头像别在显示器角上；没人时别在外套上。犯困时头往前垂下去（nod） */
@Composable
private fun DeskFace(account: AccountStatus, p: DeskPainter, s: Float, t: State<Double>) {
    when (p.pose) {
        DeskPose.Away -> Placed(DeskPainter.coat.center.x + p.chairShift, DeskPainter.coat.top + 18, 15f, s) {
            AccountAvatar(account, (15 * s).dp, dot = false)
        }
        DeskPose.Stranger -> {
            Placed(p.head.x, p.head.y, 30f, s) {
                Box(Modifier.fillMaxSize().background(p.palette.stranger, CircleShape), contentAlignment = Alignment.Center) {
                    val q = with(LocalDensity.current) { (15 * s).dp.toSp() }
                    BasicText("?", style = TextStyle(color = Color.White, fontSize = q, fontWeight = FontWeight.Bold))
                }
            }
            Placed(p.monitor.right - 3, p.monitor.top + 3, 16f, s) { AccountAvatar(account, (16 * s).dp, dot = false) }
        }
        else -> {
            val turned = when {
                p.pose == DeskPose.Sleeping -> Modifier.rotate(-14f)
                // 时间只在摆这一层的时候读：每一帧只挪画好的那一张，不重排、不重画
                p.drowsy -> Modifier.graphicsLayer {
                    compositingStrategy = CompositingStrategy.Offscreen
                    val n = p.nod(t.value).toFloat()
                    translationX = (-3 * n * s).dp.toPx()
                    translationY = (6.5f * n * s).dp.toPx()
                    rotationZ = -20f * n
                }
                else -> Modifier
            }
            Placed(p.head.x, p.head.y, p.headSize, s, turned) { AccountAvatar(account, (p.headSize * s).dp, dot = false) }
        }
    }
}

/** 工位的配色。家具在浅色、深色下各一套中性灰；屏幕本来就是深色的，两种外观一样 */
class OfficePalette(val dark: Boolean) {
    val deskTop = hexColor(if (dark) 0x77756F else 0xD9D6D0)
    val deskFront = hexColor(if (dark) 0x615F5A else 0xC4C0B8)
    val drawer = hexColor(if (dark) 0x4E4C48 else 0xADA8A0)
    val chairBack = hexColor(if (dark) 0x8D96A3 else 0x4B525C)
    val chairSeat = hexColor(if (dark) 0x707A88 else 0x3A4048)
    val chairPole = hexColor(if (dark) 0xA3ADBB else 0x6B7280)
    val frame = hexColor(if (dark) 0x2A2F37 else 0x252A32)
    val keyboard = hexColor(if (dark) 0x9AA1AD else 0x6B7280)

    // 杯子、汗要比卡片的底色深出一截：浅色的杯子和底色几乎一样，热气就成了飘着的灰点
    val mug = hexColor(if (dark) 0xD9DBE0 else 0xBFC4CC)
    val steam = if (dark) hexColor(0xE5E9F0).copy(alpha = 0.5f) else hexColor(0x6B7280).copy(alpha = 0.55f)
    val zzz = hexColor(if (dark) 0xB3C2DD else 0x5C6B86)
    val sweat = hexColor(if (dark) 0x9FB4C7 else 0x6F8FB0)
    val pants = hexColor(if (dark) 0x4B5260 else 0x3A4048)
    val stranger = hexColor(if (dark) 0x6E7580 else 0x8B929C)

    companion object {
        val moon = hexColor(0xB3C2DD)
        val screenOff = hexColor(0x07090C)
        val screenLogin = hexColor(0x1B2A44)
        val screenStandby = hexColor(0x10151C)
        val screenTerminal = hexColor(0x0D1319)
        val screenChat = hexColor(0x161E29)
        val screenNoSignal = hexColor(0x1C1517)
        val codeGrey = hexColor(0x9AA7B8)
        val orange = Color(0xFFFF9500)
        val red = Color(0xFFFF3B30)
    }
}

/** 颜色再淡一些（iPhone 的 opacity：乘在原来的透明度上） */
private fun Color.fade(k: Double): Color = copy(alpha = alpha * k.toFloat().coerceIn(0f, 1f))

/** 画一个工位：不动的（draw）、会动的（drawMoving，t 是秒）；laptop：外包（第三方 API 账号）：桌上是笔记本，不是显示器；drowsy：犯困（只在打字、往后靠这两个姿势时是 true） */
class DeskPainter(
    val pose: DeskPose,
    val screen: DeskScreen,
    val accent: Color,
    val palette: OfficePalette,
    val laptop: Boolean,
    val drowsy: Boolean = false,
) {
    // ---- 几何（设计空间 240×168，y 向下）

    companion object {
        val coat = Rect(Offset(186f, 50f), Size(32f, 50f))
        private val codeWidths = listOf(0.62f, 0.40f, 0.78f, 0.30f, 0.55f, 0.70f, 0.45f, 0.36f, 0.66f, 0.50f, 0.28f, 0.58f)
        private const val CODE_LINE = 7.0

        /**
         * 屏幕里滚动的代码这一刻从第几行起、往上挪了多少（设计空间里的点；每秒走 12 点）。用 Double 算：t 是开机以来的秒数，开着几个月的
         * 乘 12 上亿，Float 在这么大时只精确到 8，代码一顿一顿的
         */
        internal fun codeScroll(t: Double): Pair<Long, Float> {
            val travel = t * 12
            return (travel / CODE_LINE).toLong() to (travel % CODE_LINE).toFloat()
        }
    }

    /** 没人时椅子往后推一点 */
    val chairShift: Float get() = if (pose == DeskPose.Away) 14f else 0f

    val monitor: Rect get() = if (laptop) Rect(Offset(52f, 58f), Size(62f, 44f)) else Rect(Offset(30f, 34f), Size(90f, 62f))
    val screenRect: Rect get() = monitor.deflate(if (laptop) 3f else 4f)

    val hip: Offset get() = Offset(if (pose == DeskPose.Relaxed) 193f else 190f, 104f)

    val shoulder: Offset
        get() = when (pose) {
            DeskPose.Typing, DeskPose.Stranger -> Offset(179f, 68f)
            DeskPose.Relaxed -> Offset(197f, 67f)
            DeskPose.Sleeping -> Offset(160f, 86f)
            DeskPose.Sweating -> Offset(186f, 67f)
            DeskPose.Away -> Offset.Zero
        }

    val head: Offset
        get() = when (pose) {
            DeskPose.Typing, DeskPose.Stranger -> Offset(171f, 46f)
            DeskPose.Relaxed -> Offset(194f, 44f)
            DeskPose.Sleeping -> Offset(142f, 94f)
            DeskPose.Sweating -> Offset(184f, 45f)
            DeskPose.Away -> Offset.Zero
        }

    val headSize: Float get() = if (pose == DeskPose.Sleeping) 26f else 30f

    /**
     * 犯困时头往下垂了多少（0…1）：3.6 秒一个来回，前一半醒着，然后慢慢垂下去、一下子抬起来（打了个盹又惊醒）。
     * 静止的那一帧（Beat.STILL）落在垂到大半的时候：不动时也看得出在犯困
     */
    fun nod(t: Double): Double {
        if (!drowsy) return 0.0
        val u = (t / 3.6 + 0.6).mod(1.0)
        return when {
            u < 0.5 -> 0.0
            u < 0.8 -> {
                val x = (u - 0.5) / 0.3
                x * x * (3 - 2 * x)
            }
            u < 0.86 -> 1 - (u - 0.8) / 0.06
            else -> 0.0
        }
    }

    /** 趴着时身子从胯弯过弓起来的背、低下去接到头上（二次曲线的控制点）；别的姿势身子是直的 */
    val back: Offset? get() = if (pose == DeskPose.Sleeping) Offset(178f, 78f) else null

    /** 手会动：打字的、犯困时端着杯子的 */
    private val armMoves: Boolean get() = pose == DeskPose.Typing || (pose == DeskPose.Relaxed && drowsy)

    /** 手臂：从肩到手（elbow 是二次曲线的控制点） */
    private fun arm(t: Double): Triple<Offset, Offset, Offset>? =
        when (pose) {
            DeskPose.Typing -> {
                val bob = (1.4 * sin(2 * PI * 3 * t) * (1 - nod(t))).toFloat() // 犯困：头垂下去时手停下
                Triple(Offset(177f, 74f), Offset(158f, 102f), Offset(128f, 102f + bob))
            }
            DeskPose.Stranger -> Triple(Offset(177f, 74f), Offset(158f, 102f), Offset(128f, 102f))
            // 犯困：端着杯子的手跟着往下沉一点
            DeskPose.Relaxed -> Triple(Offset(195f, 74f), Offset(182f, 104f), Offset(160f, 100f + 2.5f * nod(t).toFloat()))
            DeskPose.Sleeping -> Triple(Offset(162f, 100f), Offset(152f, 108f), Offset(122f, 104f))
            DeskPose.Sweating -> Triple(Offset(182f, 74f), Offset(160f, 74f), Offset(170f, 51f))
            DeskPose.Away -> null
        }

    private fun DrawScope.rr(x: Float, y: Float, w: Float, h: Float, r: Float, c: Color, stroke: Float = 0f) =
        drawRoundRect(c, Offset(x, y), Size(w, h), CornerRadius(r), style = if (stroke > 0) Stroke(stroke) else androidx.compose.ui.graphics.drawscope.Fill)

    private fun DrawScope.oval(x: Float, y: Float, w: Float, h: Float, c: Color) = drawOval(c, Offset(x, y), Size(w, h))

    private fun roundRectPath(x: Float, y: Float, w: Float, h: Float, r: Float): Path =
        Path().apply { addRoundRect(androidx.compose.ui.geometry.RoundRect(x, y, x + w, y + h, CornerRadius(r))) }

    private val armColor: Color get() = accent.mix(Color.Black, 0.2f)

    // ---- 画

    /** 不动的那些：会动的位置空着 */
    fun draw(d: DrawScope) =
        with(d) {
            // 地毯
            oval(54f, 143f, 180f, 15f, accent.copy(alpha = if (palette.dark) 0.26f else 0.15f))
            drawChairBack()
            if (pose != DeskPose.Away) drawBody()
            drawChairSeat()
            if (pose != DeskPose.Away) drawLegs()
            if (pose == DeskPose.Away) drawCoat()
            drawDesk()
            drawMonitor()
            drawKeyboardAndMug()
            if (!armMoves) drawArm(Beat.STILL)
            if (drowsy) drawLowBattery()
        }

    /** 会动的，画在上面（没人、坐着陌生人的工位没有）：每一帧都重画，只放真会动的 */
    fun drawMoving(d: DrawScope, t: Double) =
        with(d) {
            val r = screenRect
            when (screen) {
                DeskScreen.Terminal -> drawCode(r, t)
                DeskScreen.Chat -> drawTyping(r, t)
                DeskScreen.Split -> {
                    drawCode(halves.first, t)
                    drawTyping(halves.second, t)
                }
                else -> {}
            }
            if (armMoves) drawArm(t)
            when (pose) {
                // 只有端着杯子（空闲）时冒热气：打字时小臂压着杯口，热气像是从胳膊上冒出来的
                DeskPose.Relaxed -> drawSteam(t)
                DeskPose.Sleeping -> drawZzz(t)
                DeskPose.Sweating -> drawSweat(t)
                else -> {}
            }
            // 电池剩下的那一格，静止的那一帧亮着
            if (drowsy && (t / 1.2).mod(1.0) < 0.6) rr(battery.left + 2.5f, battery.top + 2.5f, 4f, battery.height - 5, 1f, OfficePalette.orange)
        }

    private fun DrawScope.drawArm(t: Double) {
        val (from, elbow, hand) = arm(t) ?: return
        val p = Path().apply {
            moveTo(from.x, from.y)
            quadraticTo(elbow.x, elbow.y, hand.x, hand.y)
        }
        drawPath(p, if (pose == DeskPose.Stranger) palette.stranger.mix(Color.Black, 0.2f) else armColor, style = Stroke(7f, cap = StrokeCap.Round))
    }

    private fun DrawScope.drawChairBack() = rr(182 + chairShift, 46f, 32f, 58f, 12f, palette.chairBack)

    private fun DrawScope.drawChairSeat() {
        val dx = chairShift
        rr(166 + dx, 102f, 50f, 8f, 4f, palette.chairSeat)
        rr(189 + dx, 110f, 4f, 27f, 1f, palette.chairPole)
        drawLine(palette.chairPole, Offset(172 + dx, 139f), Offset(210 + dx, 139f), 3.5f, StrokeCap.Round)
        for (x in listOf(174f, 191f, 208f)) oval(x + dx - 3, 140f, 6f, 6f, palette.chairSeat)
    }

    private fun DrawScope.drawBody() {
        val torso = Path().apply {
            moveTo(hip.x, hip.y)
            val b = back
            if (b != null) quadraticTo(b.x, b.y, shoulder.x, shoulder.y) else lineTo(shoulder.x, shoulder.y)
        }
        drawPath(torso, if (pose == DeskPose.Stranger) palette.stranger else accent, style = Stroke(26f, cap = StrokeCap.Round))
    }

    private fun DrawScope.drawLegs() {
        val leg = Path().apply {
            moveTo(hip.x - 2, 106f)
            lineTo(164f, 110f)
            lineTo(163f, 135f)
        }
        drawPath(leg, palette.pants, style = Stroke(9f, cap = StrokeCap.Round, join = StrokeJoin.Round))
    }

    private fun DrawScope.drawCoat() {
        val r = coat.translate(chairShift, 0f)
        rr(r.left, r.top, r.width, r.height, 10f, accent)
        val lapel = Path().apply {
            moveTo(r.left + 8, r.top + 2)
            lineTo(r.center.x, r.top + 16)
            lineTo(r.right - 8, r.top + 2)
        }
        drawPath(lapel, accent.mix(Color.Black, 0.3f), style = Stroke(2f, cap = StrokeCap.Round, join = StrokeJoin.Round))
    }

    private fun DrawScope.drawDesk() {
        rr(20f, 116f, 142f, 34f, 3f, palette.deskFront)
        rr(12f, 108f, 158f, 8f, 3f, palette.deskTop)
        // 抽屉
        rr(116f, 121f, 40f, 12f, 2f, palette.drawer, stroke = 1f)
        rr(116f, 136f, 40f, 11f, 2f, palette.drawer, stroke = 1f)
        for (y in listOf(127f, 141.5f)) rr(131f, y - 1, 10f, 2f, 1f, palette.drawer)
    }

    private fun DrawScope.drawMonitor() {
        val m = monitor
        if (laptop) {
            // 笔记本：屏幕 + 薄薄的底座
            rr(m.left, m.top, m.width, m.height, 4f, palette.frame)
            rr(m.left - 7, 102f, m.width + 14, 6f, 2f, palette.keyboard.copy(alpha = 0.9f))
        } else {
            rr(m.left, m.top, m.width, m.height, 7f, palette.frame)
            if (palette.dark) rr(m.left, m.top, m.width, m.height, 7f, Color.White.copy(alpha = 0.3f), stroke = 0.6f)
            rr(m.center.x - 4, m.bottom, 8f, 8f, 1f, palette.frame)
            rr(m.center.x - 19, m.bottom + 8, 38f, 4f, 2f, palette.frame)
        }
        val r = screenRect
        val shape = roundRectPath(r.left, r.top, r.width, r.height, if (laptop) 2f else 4f)
        clipPath(shape) {
            when (val sc = screen) {
                is DeskScreen.Login -> {
                    drawPath(shape, OfficePalette.screenLogin)
                    drawLock(r.center, if (sc.warn) OfficePalette.orange else Color.White.copy(alpha = 0.9f))
                }
                DeskScreen.Asleep -> {
                    drawPath(shape, OfficePalette.screenOff)
                    val moon = Path().apply {
                        addOval(Rect(Offset(r.center.x - 6, r.top + 7), Size(12f, 12f)))
                        addOval(Rect(Offset(r.center.x - 2, r.top + 4.5f), Size(12f, 12f)))
                        fillType = PathFillType.EvenOdd
                    }
                    drawPath(moon, OfficePalette.moon)
                }
                is DeskScreen.NoSignal -> {
                    drawPath(shape, OfficePalette.screenNoSignal)
                    drawWarning(r.center, if (sc.severe) OfficePalette.red else OfficePalette.orange)
                }
                DeskScreen.Standby -> {
                    drawPath(shape, OfficePalette.screenStandby)
                    drawPower(r.center)
                }
                DeskScreen.Terminal -> drawPath(shape, OfficePalette.screenTerminal)
                DeskScreen.Chat -> {
                    drawPath(shape, OfficePalette.screenChat)
                    drawChat(r)
                }
                DeskScreen.Split -> {
                    val (left, right) = halves
                    drawRect(OfficePalette.screenTerminal, left.topLeft, left.size)
                    drawRect(OfficePalette.screenChat, right.topLeft, right.size)
                    drawChat(right)
                    drawLine(Color.White.copy(alpha = 0.12f), Offset(r.center.x, r.top), Offset(r.center.x, r.bottom), 0.8f)
                }
            }
        }
    }

    private fun DrawScope.drawKeyboardAndMug() {
        if (!laptop) rr(98f, 103f, 44f, 5f, 2f, palette.keyboard)
        // 趴着时杯子在头底下，露出的一截夹在头和身子中间：不画
        if (pose == DeskPose.Sleeping) return
        rr(148f, 96f, 12f, 12f, 2.5f, palette.mug)
        drawArc(palette.mug, -80f, 160f, false, Offset(160f - 3.5f, 102f - 3.5f), Size(7f, 7f), style = Stroke(1.8f))
    }

    // ---- 屏幕里

    /** 两样都开着时：左半边是终端，右半边是聊天 */
    private val halves: Pair<Rect, Rect>
        get() = screenRect.let { r -> Rect(r.left, r.top, r.center.x, r.bottom) to Rect(r.center.x, r.top, r.right, r.bottom) }

    /** 滚动的代码：账号色和灰色的行，出了屏幕的不画 */
    private fun DrawScope.drawCode(r: Rect, t: Double) = clipRect(r.left, r.top, r.right, r.bottom) {
        val lineH = CODE_LINE.toFloat()
        val (start, offset) = codeScroll(t)
        val count = (r.height / lineH).toInt() + 2
        for (i in 0 until count) {
            val idx = start + i
            val y = r.top + 5 + i * lineH - offset
            val indent = if (Math.floorMod(idx, 4L) == 2L) 6f else 0f
            val w = (r.width - 12 - indent) * codeWidths[Math.floorMod(idx, codeWidths.size.toLong()).toInt()]
            val color = if (Math.floorMod(idx, 3L) == 0L) accent.fade(0.95) else OfficePalette.codeGrey.copy(alpha = 0.8f)
            rr(r.left + 5 + indent, y, w, 3f, 1.5f, color)
        }
        if ((t * 2).toLong() % 2 == 0L) rr(r.left + 5, r.bottom - 8, 4f, 4f, 0.5f, accent)
    }

    /** 聊天：对方的灰气泡、自己的账号色气泡，对方正在输入的那个气泡（三个点在 drawTyping） */
    private fun DrawScope.drawChat(r: Rect) {
        val grey = OfficePalette.codeGrey.copy(alpha = 0.55f)
        rr(r.left + 5, r.top + 6, r.width * 0.5f, 9f, 4.5f, grey)
        rr(r.right - 5 - r.width * 0.56f, r.top + 19, r.width * 0.56f, 9f, 4.5f, accent.fade(0.9))
        typing(r)?.let { rr(it.left, it.top, it.width, it.height, 4.5f, grey) }
    }

    /** 对方正在输入的气泡在哪儿；屏幕矮（笔记本）放不下的没有 */
    private fun typing(r: Rect): Rect? = Rect(Offset(r.left + 5, r.top + 32), Size(22f, 9f)).takeIf { it.bottom < r.bottom }

    private fun DrawScope.drawTyping(r: Rect, t: Double) {
        val box = typing(r) ?: return
        for (k in 0 until 3) {
            val a = 0.3 + 0.7 * max(0.0, sin(2 * PI * (1.5 * t - k / 3.0)))
            oval(box.left + 5 + k * 5, box.center.y - 1.25f, 2.5f, 2.5f, Color.White.fade(a))
        }
    }

    private fun DrawScope.drawLock(p: Offset, color: Color) {
        rr(p.x - 7, p.y - 1, 14f, 10f, 2f, color)
        drawArc(color, 180f, 180f, false, Offset(p.x - 4.5f, p.y - 1 - 4.5f), Size(9f, 9f), style = Stroke(2f))
    }

    private fun DrawScope.drawWarning(p: Offset, color: Color) {
        val tri = Path().apply {
            moveTo(p.x, p.y - 9)
            lineTo(p.x + 9.5f, p.y + 7)
            lineTo(p.x - 9.5f, p.y + 7)
            close()
        }
        drawPath(tri, color, style = Stroke(2f, join = StrokeJoin.Round))
        rr(p.x - 1, p.y - 4, 2f, 6f, 1f, color)
        oval(p.x - 1.2f, p.y + 3, 2.4f, 2.4f, color)
    }

    private fun DrawScope.drawPower(p: Offset) {
        val c = accent.fade(0.85)
        drawArc(c, -60f, 300f, false, Offset(p.x - 6.5f, p.y - 6.5f), Size(13f, 13f), style = Stroke(1.8f, cap = StrokeCap.Round))
        drawLine(c, Offset(p.x, p.y - 8), Offset(p.x, p.y - 2), 1.8f, StrokeCap.Round)
    }

    // ---- 效果

    private fun DrawScope.drawSteam(t: Double) {
        for (k in 0 until 3) {
            val p = (t / 2.4 + k / 3.0).mod(1.0)
            val x = (154 + 2.5 * sin(2 * PI * p + k)).toFloat()
            val y = (93 - 14 * p).toFloat()
            val r = (1.6 + 1.2 * p).toFloat()
            oval(x - r, y - r, r * 2, r * 2, palette.steam.fade(1 - p))
        }
    }

    private fun DrawScope.drawZzz(t: Double) {
        for (k in 0 until 3) {
            val p = (t / 3.2 + k / 3.0).mod(1.0)
            val size = (5 * (0.6 + 0.5 * p)).toFloat()
            val o = Offset((138 + 8 * p).toFloat(), (76 - 24 * p).toFloat()) // 从头顶飘上去
            val z = Path().apply {
                moveTo(o.x, o.y)
                lineTo(o.x + size, o.y)
                lineTo(o.x, o.y + size)
                lineTo(o.x + size, o.y + size)
            }
            drawPath(z, palette.zzz.fade(sin(PI * p)), style = Stroke(1.5f, cap = StrokeCap.Round, join = StrokeJoin.Round))
        }
    }

    /** 犯困：头顶一个快没电的电池（橙色），不跟着头动，好认。剩下的那一格在 drawMoving 里闪 */
    private fun DrawScope.drawLowBattery() {
        val b = battery
        rr(b.left, b.top, b.width, b.height, 3f, OfficePalette.orange, stroke = 1.5f)
        rr(b.right + 1, b.center.y - 2.25f, 2f, 4.5f, 1f, OfficePalette.orange) // 正极
    }

    private val battery: Rect get() = Rect(Offset(head.x - 11.5f, head.y - headSize / 2 - 17), Size(20f, 10f))

    private fun DrawScope.drawSweat(t: Double) {
        val p = (t / 1.4).mod(1.0)
        val o = Offset(202f, (36 + 10 * p).toFloat())
        val drop = Path().apply {
            moveTo(o.x, o.y - 4)
            quadraticTo(o.x + 5, o.y + 3, o.x, o.y + 3)
            quadraticTo(o.x - 5, o.y + 3, o.x, o.y - 4)
        }
        drawPath(drop, palette.sweat.fade(1 - p))
    }
}
