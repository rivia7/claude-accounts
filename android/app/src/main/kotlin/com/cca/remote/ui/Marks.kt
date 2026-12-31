// 账号的几页用的几样小部件（ios/App/Design.swift 里同名的那几样）：用量条、账号的头像、套餐的徽记、几页的图标、下拉筛选的按钮、
// 用量 / 出口检测 / 泄露检测的颜色。颜色只表达状态（绿 / 橙 / 红），正常时尽量不出现；不为装饰上色、画框
package com.cca.remote.ui

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.wrapContentWidth
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountRisk
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.ReviewResult

/** 系统的灰（iOS 的 systemGray）：认不出的出口检测结果、没有颜色的头像 */
val SystemGray = Color(0xFF8E8E93)

/** 0xRRGGBB 的颜色（iPhone 的 Color(hex:)） */
fun hexColor(hex: Long): Color = Color(0xFF000000 or (hex and 0xFFFFFF))

/** 「#RRGGBB」（账号头像的颜色，那台电脑给的）；样子不对的是 null（iPhone 的 Color(hexString:)） */
fun hexColor(s: String?): Color? {
    if (s == null || s.length != 7 || !s.startsWith("#")) return null
    val v = s.substring(1).toLongOrNull(16) ?: return null
    return hexColor(v)
}

/** 掺一点别的颜色（iPhone 的 Color.mix(with:by:)） */
fun Color.mix(other: Color, by: Float): Color = lerp(this, other, by)

/** 用量的颜色档（和 Mac App 的 Palette.usage 一样：固定的语义色）：70% 以下绿、70–89% 橙、90% 以上红 */
fun Palette.usage(percent: Double): Color = if (percent >= 90) red else if (percent >= 70) orange else green

/** 出口检测的结果（Mac App 的 Palette.health）：正常是绿的，纯净度偏低、没有评分是橙的，用不了的是红的，认不出的是灰的 */
fun Palette.health(r: String): Color =
    when (r) {
        "ok", "api_ok" -> green
        "low_purity", "no_score" -> orange
        "restricted", "no_exit", "port_closed", "api_unreachable" -> red
        else -> SystemGray
    }

/**
 * 模型检测的结论（Mac App 的 Palette.fingerprint）：正常绿、疑似降智（以前记下的「像别家的模型」也是）红，和要的不一样、判断不了、
 * 额度用完了橙。只看结论：只供参考的也一样，只在后面的说明里注明
 */
fun Palette.fingerprint(v: String): Color =
    when (v) {
        "ok" -> green
        "downgraded", "other_vendor" -> red
        "mismatch", "unscorable", "not_model", "limit" -> orange
        else -> SystemGray
    }

/** 实际模型的结论（Mac App 的 Palette.actual）：一致绿、变体橙、不一致（认不出的结论也是）红 */
fun Palette.actual(v: String): Color =
    when (v) {
        "same" -> green
        "variant" -> orange
        else -> red
    }

/** 并行评审一次的结果（Mac App 的 Palette.review）：没问题绿、有问题红、有待核实的橙、没评成灰（导图里是空心的圈） */
fun Palette.review(r: ReviewResult): Color =
    when (r) {
        ReviewResult.Ok -> green
        ReviewResult.Found -> red
        ReviewResult.Suspect -> orange
        ReviewResult.Failed -> SystemGray
    }

/** DNS / WebRTC 的泄露检测（Mac App 的 Palette.leak） */
fun Palette.leak(s: String?): Color =
    when (s) {
        "ok" -> green
        "leak" -> red
        "failed" -> orange
        else -> secondary
    }

/** 账号风控等级与封号状态的颜色（Mac App 的 Palette.risk）：封号、疑似封禁、高风险红；中风险或处于高危关联簇橙；低风险绿 */
fun Palette.risk(r: AccountRisk): Color =
    when {
        r.banned || r.suspect != null || r.level == AccountRisk.Level.High -> red
        r.level == AccountRisk.Level.Medium || r.highCluster -> orange
        else -> green
    }

/** 用量条的底槽、数据旧了时填的灰（iPhone 的 Surface.track、Meter.dimColor） */
val Palette.track: Color get() = primary.copy(alpha = 0.09f)
val Palette.dim: Color get() = secondary.copy(alpha = 0.6f)

/** 内容的版心：平板、横屏时不铺满整个宽度、放在中间（iPhone 的 pageColumn）；四周的空白写在它后面，算在 640 里面 */
fun Modifier.pageColumn(): Modifier = fillMaxWidth().wrapContentWidth(Alignment.CenterHorizontally).widthIn(max = PageColumn.width)

/**
 * 版心多宽（iPhone 的 pageColumn：最宽 640，两边的页边也算在里面，iPad 上放内容的是 600）。页边 iPhone 是 20，这边的标签页、推进去的页、设置是 16：
 * 常见的 Android 手机最窄 360dp，放内容的 328 和最窄的 iPhone（375 − 40 = 335）差不多
 */
object PageColumn {
    val width = 640.dp
    val margin = 16.dp

    /** 页边在列表外面（LazyColumn 的 contentPadding）时，里面的一项最宽多少 */
    val inner = width - margin * 2
}

/** 用量条（Mac App 的 Meter）：灰色的底槽，按用了多少填上颜色；数据旧了填灰色（不靠透明度） */
@Composable
fun Meter(fraction: Double, color: Color, modifier: Modifier = Modifier, height: Dp = 6.dp, dim: Boolean = false) {
    val p = palette
    Canvas(modifier.fillMaxWidth().height(height).clearAndSetSemantics {}) {
        val h = size.height
        val r = CornerRadius(h / 2, h / 2)
        drawRoundRect(p.track, cornerRadius = r)
        if (fraction > 0) {
            val w = maxOf(size.width * minOf(fraction, 1.0).toFloat(), h)
            drawRoundRect(if (dim) p.dim else color, size = Size(w, h), cornerRadius = r)
        }
    }
}

/**
 * 账号的头像（Mac App 的 BadgeAvatar）：启动器的颜色和上面的字（那台电脑给的）；没有时是灰色的人像，第三方 API 是钥匙。
 * 在用（那台电脑上桌面 App 开着、命令行里有会话）时右下角一个绿点（dot：总览的插画里的脸不画）
 */
@Composable
fun AccountAvatar(account: AccountStatus, size: Dp = 34.dp, dot: Boolean = true) {
    val p = palette
    Box(Modifier.size(size).clearAndSetSemantics {}) {
        Box(
            Modifier.size(size).background(hexColor(account.color) ?: SystemGray.copy(alpha = 0.6f), CircleShape)
                .border(0.5.dp, Color.White.copy(alpha = 0.18f), CircleShape),
            contentAlignment = Alignment.Center,
        ) {
            if (account.badge.isNotEmpty()) {
                val full = with(LocalDensity.current) { (size * 0.44f).toSp() }
                BasicText(
                    account.badge,
                    Modifier.padding(size * 0.1f),
                    style = TextStyle(color = Color.White, fontWeight = FontWeight.SemiBold, fontSize = full),
                    maxLines = 1,
                    autoSize = TextAutoSize.StepBased(minFontSize = full * 0.5f, maxFontSize = full),
                )
            } else {
                GlyphIcon(if (account.isAPI) Glyph.KeyFill else Glyph.PersonFill, tint = Color.White, size = size * 0.52f)
            }
        }
        if (dot && account.busy) {
            val d = maxOf(size * 0.28f, 8.dp)
            Box(
                Modifier.align(Alignment.BottomEnd).offset(1.dp, 1.dp).size(d)
                    .background(p.green, CircleShape).border(1.5.dp, if (p.dark) Color.Black else Color.White, CircleShape),
            )
        }
    }
}

/** Logo 的整条渐变：只给最高档：套餐的四角星、Team 的身份牌（iPhone 的 Brand.spectrum） */
private val spectrum = listOf(Brand.blue, Brand.violet, Brand.rose, Brand.amber)

/** 档位的颜色（iPhone 的 TierStyle），身份牌的底用它：灰、蓝、紫、Logo 的整条渐变 */
object TierStyle {
    /** 最低一档的灰 */
    val entry = hexColor(0x8E95A1)

    fun paint(tier: String): Brush {
        fun tint(c: Color) = Brush.linearGradient(listOf(c.mix(Color.White, 0.2f), c))
        return when (tier) {
            "premium" -> Brush.linearGradient(spectrum)
            "advanced" -> tint(Brand.violet)
            "standard" -> tint(Brand.blue)
            else -> SolidColor(entry)
        }
    }

    /** 付费的几档（牌子是实心的） */
    fun paid(tier: String?): Boolean = tier == "standard" || tier == "advanced" || tier == "premium"
}

/**
 * Team 的身份牌（iPhone 的 TierSeal）：浏览器服务是哪一档，画成一块实心的牌子。和账号自己的套餐（PlanBadge：灰胶囊里一颗小徽记）是两种画法，
 * 一眼分得开：免费版是空心的，Pro 蓝、Max 紫、Ultra 是 Logo 的整条渐变。颜色只在牌子上：旁边的字、那一排的底都是中性的
 */
@Composable
fun TierSeal(tier: String, size: Dp = 36.dp) {
    val shape = RoundedCornerShape(size * 0.28f)
    val paid = TierStyle.paid(tier)
    Box(
        Modifier.size(size).clearAndSetSemantics {}
            .then(if (paid) Modifier.background(TierStyle.paint(tier), shape) else Modifier.border(maxOf(size * 0.055f, 1.dp), TierStyle.entry, shape)),
        contentAlignment = Alignment.Center,
    ) {
        if (paid) TierMark(tier, size * 0.5f, flat = Color.White) else TierMark(tier, size * 0.46f)
    }
}

/**
 * 账号、配对的电脑旁边说是哪个 Team 的（iPhone 的 TeamTag）：小牌子加 Team 的名字，不写档位的字（不然和账号自己的套餐「Max」分不清）；
 * 不知道是哪一档的（没激活浏览器服务、旧版的电脑）前面是人像
 */
@Composable
fun TeamTag(name: String, tier: String?) {
    Row(
        Modifier.background(palette.chip, pillShape()).padding(start = if (tier == null) 8.dp else 5.dp, top = 3.dp, end = 8.dp, bottom = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (tier != null) TierSeal(tier, 13.dp) else GlyphIcon(Glyph.People, tint = palette.secondary, size = 12.dp)
        Text(name, style = Type.caption.copy(fontWeight = FontWeight.Medium), color = palette.secondary, maxLines = oneLine(2), overflow = TextOverflow.Ellipsis)
    }
}

/**
 * 套餐档位的小徽记（Mac App 的 TierMark，一档比一档足）：entry 灰色圆圈、standard 蓝色圆点、advanced 紫色菱形、premium Logo 渐变的四角星。
 * 套餐徽章、总览按套餐筛的胶囊、Team 的身份牌都用它（账号的档位界面上不写字，只有这个样子）；flat：一种颜色画整个徽记（身份牌里是白的）
 */
@Composable
fun TierMark(tier: String, size: Dp, flat: Color? = null) {
    Canvas(Modifier.size(size).clearAndSetSemantics {}) {
        val w = this.size.width
        fun tint(c: Color): Brush =
            flat?.let { SolidColor(it) } ?: Brush.linearGradient(listOf(c.mix(Color.White, 0.25f), c), start = Offset.Zero, end = Offset(w, w))
        when (tier) {
            "entry" -> drawCircle(flat ?: TierStyle.entry, radius = w / 2 - w * 0.14f - w * 0.08f, style = Stroke(width = w * 0.16f))
            "standard" -> drawCircle(tint(Brand.blue), radius = w / 2 - w * 0.08f)
            "advanced" -> rotate(45f) {
                val inset = w * 0.17f
                drawRoundRect(tint(Brand.violet), topLeft = Offset(inset, inset), size = Size(w - 2 * inset, w - 2 * inset), cornerRadius = CornerRadius(w * 0.16f))
            }
            "premium" -> {
                // 圆润的四角星：四条边向里弯
                val m = w / 2
                val tips = listOf(Offset(m, 0f), Offset(w, m), Offset(m, w), Offset(0f, m))
                val star = Path().apply {
                    moveTo(tips[0].x, tips[0].y)
                    for (i in 0 until 4) {
                        val a = tips[i]
                        val b = tips[(i + 1) % 4]
                        quadraticTo(m + (a.x + b.x - w) * 0.12f, m + (a.y + b.y - w) * 0.12f, b.x, b.y)
                    }
                    close()
                }
                drawPath(star, flat?.let { SolidColor(it) } ?: Brush.linearGradient(spectrum, start = Offset.Zero, end = Offset(w, w)))
            }
        }
    }
}

/** 套餐徽章（Mac App 的 PlanBadge）：中性的胶囊和字，颜色只在前面的小徽记上（档位是那台电脑上的 cca 给的 plan_tier，不按名字猜） */
@Composable
fun PlanBadge(plan: String, tier: String) {
    Row(
        Modifier.heightIn(min = 18.dp).background(palette.chip, pillShape()).padding(horizontal = 7.dp).semantics(mergeDescendants = true) {}
            .clearAndSetSemantics { contentDescription = Texts.planName(plan) },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (tier in listOf("entry", "standard", "advanced", "premium")) TierMark(tier, 9.dp)
        Text(plan, style = Type.caption.copy(fontWeight = FontWeight.Medium), color = palette.secondary, maxLines = oneLine(2), overflow = TextOverflow.Ellipsis)
    }
}

/** 「总览」的图标（Mac App 的 OverviewMark）：同一套颜色的 2×2 圆角方块（每块一个颜色，从浅到深） */
@Composable
fun OverviewMark(size: Dp = 22.dp) {
    Canvas(Modifier.size(size).clearAndSetSemantics {}) {
        val w = this.size.width
        val gap = w * 0.12f
        val b = (w - gap) / 2
        for ((i, c) in listOf(Brand.blue, Brand.rose, Brand.teal, Brand.amber).withIndex()) {
            val o = Offset((i % 2) * (b + gap), (i / 2) * (b + gap))
            drawRoundRect(
                Brush.linearGradient(listOf(c.mix(Color.White, 0.25f), c), start = o, end = Offset(o.x + b, o.y + b)),
                topLeft = o, size = Size(b, b), cornerRadius = CornerRadius(b * 0.32f),
            )
        }
    }
}

/**
 * 「用量统计」「折合金额」「会话与评审」「共享与同步」「账号风控」的图标（Mac App 的 StatsMark、CostMark、SessionsMark、SharingMark、RiskMark）：
 * 粗圆的线（线宽是边长的 0.15，和 Logo 一样）、不带底，Logo 的两种颜色渐变过去（左上角先掺一点白）
 */
@Composable
private fun StrokeMark(size: Dp, from: Color, to: Color, line: Float = 0.15f, path: (Float) -> Path) {
    Canvas(Modifier.size(size).clearAndSetSemantics {}) {
        val w = this.size.width
        val shade = Brush.linearGradient(
            0f to from.mix(Color.White, 0.25f), 0.35f to from, 1f to to,
            start = Offset(0.15f * w, 0f), end = Offset(0.85f * w, w),
        )
        drawPath(path(w), shade, style = Stroke(width = w * line, cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}

/** 三根高低不同的柱子，蓝渐变到紫 */
@Composable
fun StatsMark(size: Dp = 22.dp) =
    StrokeMark(size, Brand.blue, Brand.violet) { w ->
        Path().apply {
            moveTo(0.20f * w, 0.84f * w); lineTo(0.20f * w, 0.56f * w)
            moveTo(0.50f * w, 0.84f * w); lineTo(0.50f * w, 0.16f * w)
            moveTo(0.80f * w, 0.84f * w); lineTo(0.80f * w, 0.40f * w)
        }
    }

/** 美元符号（一笔 S，上下各露出一小截竖线），琥珀渐变到玫红 */
@Composable
fun CostMark(size: Dp = 22.dp) =
    StrokeMark(size, Brand.amber, Brand.rose) { w ->
        fun c(x1: Float, y1: Float, x2: Float, y2: Float, x: Float, y: Float, p: Path) = p.cubicTo(x1 * w, y1 * w, x2 * w, y2 * w, x * w, y * w)
        Path().apply {
            moveTo(0.71f * w, 0.30f * w)
            c(0.68f, 0.24f, 0.60f, 0.21f, 0.50f, 0.21f, this)
            c(0.39f, 0.21f, 0.29f, 0.27f, 0.29f, 0.355f, this)
            c(0.29f, 0.44f, 0.40f, 0.475f, 0.50f, 0.50f, this)
            c(0.60f, 0.525f, 0.71f, 0.56f, 0.71f, 0.645f, this)
            c(0.71f, 0.73f, 0.61f, 0.79f, 0.50f, 0.79f, this)
            c(0.40f, 0.79f, 0.32f, 0.76f, 0.29f, 0.70f, this)
            moveTo(0.50f * w, 0.08f * w); lineTo(0.50f * w, 0.21f * w)
            moveTo(0.50f * w, 0.79f * w); lineTo(0.50f * w, 0.92f * w)
        }
    }

/** 一张明细（三行，每行一个圆点、一道长短不一的线），琥珀渐变到玫红：会话与评审（Mac App 的 SessionsMark） */
@Composable
fun SessionsMark(size: Dp = 22.dp) =
    StrokeMark(size, Brand.amber, Brand.rose) { w ->
        Path().apply {
            for ((y, end) in listOf(0.22f to 0.86f, 0.50f to 0.72f, 0.78f to 0.80f)) {
                moveTo(0.14f * w, y * w); lineTo(0.141f * w, y * w)
                moveTo(0.40f * w, y * w); lineTo(end * w, y * w)
            }
        }
    }

/** 扣在一起的两个环，青绿渐变到紫 */
@Composable
fun SharingMark(size: Dp = 22.dp) =
    StrokeMark(size, Brand.teal, Brand.violet) { w ->
        Path().apply {
            addOval(androidx.compose.ui.geometry.Rect(Offset(0.10f * w, 0.27f * w), Size(0.46f * w, 0.46f * w)))
            addOval(androidx.compose.ui.geometry.Rect(Offset(0.44f * w, 0.27f * w), Size(0.46f * w, 0.46f * w)))
        }
    }

/** 一面盾牌（线比别的细一点），青绿渐变到蓝 */
@Composable
fun RiskMark(size: Dp = 22.dp) =
    StrokeMark(size, Brand.teal, Brand.blue, line = 0.135f) { w ->
        Path().apply {
            moveTo(0.50f * w, 0.10f * w); lineTo(0.84f * w, 0.24f * w)
            cubicTo(0.84f * w, 0.60f * w, 0.68f * w, 0.80f * w, 0.50f * w, 0.90f * w)
            cubicTo(0.32f * w, 0.80f * w, 0.16f * w, 0.60f * w, 0.16f * w, 0.24f * w)
            close()
        }
    }

/**
 * 下拉筛选的按钮（总览的按 Team 筛、折合金额的看哪台设备；iPhone 的 FilterChipLabel）：和按套餐筛的胶囊一个样子，中性色、不用强调色。
 * 筛着（不是「全部」）时和选着的胶囊一样底色深一些、带边；右边的上下箭头说点开是一个菜单。seal：筛着的那个 Team 是哪一档（图标换成它的牌子）
 */
@Composable
fun FilterChipLabel(title: String, glyph: Glyph? = null, on: Boolean = false, modifier: Modifier = Modifier, seal: String? = null) {
    val p = palette
    val shape = pillShape(15.dp)
    Row(
        modifier.heightIn(min = 30.dp)
            .background(if (on) p.primary.copy(alpha = 0.12f) else p.tile, shape)
            .border(if (on) 1.dp else 0.5.dp, if (on) p.primary.copy(alpha = 0.28f) else p.hairline, shape)
            .padding(horizontal = 11.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (seal != null) TierSeal(seal, 15.dp) else if (glyph != null) GlyphIcon(glyph, tint = p.primary, size = 13.dp)
        Text(
            title, style = Type.footnote.copy(fontWeight = if (on) FontWeight.SemiBold else FontWeight.Medium), color = p.primary,
            maxLines = oneLine(2), overflow = middleCut(), modifier = Modifier.weight(1f, fill = false),
        )
        GlyphIcon(Glyph.UpDown, tint = p.secondary, size = 12.dp)
    }
}
