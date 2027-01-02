// 颜色、字号、几样公共的小部件（照 ios/App/Design.swift：Logo 的几个颜色，别处用系统那几种灰、绿、橙；分组的列表照 iOS 的 insetGrouped）
package com.cca.remote.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import android.content.res.Configuration
import android.net.Uri
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.requiredSize
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.LocalMinimumInteractiveComponentSize
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.Immutable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.graphics.lerp
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.zIndex
import com.cca.remote.R
import com.cca.remote.model.AppModel
import com.cca.remote.model.Appearance
import com.cca.remote.model.Toast

object Brand {
    val blue = Color(0xFF3B7BFF)
    val violet = Color(0xFF7C5CFF)
    val rose = Color(0xFFEC4C8C)
    val teal = Color(0xFF14B8A6)
    val amber = Color(0xFFF5A524)
}

/** 系统的那几种颜色（iOS 的 systemGroupedBackground、secondaryLabel、systemGreen……），深浅色各一套 */
@Immutable
class Palette(
    val dark: Boolean,
    /** 分组的列表底下的那层（会话列表、设置） */
    val grouped: Color,
    /** 账号几页的底（iOS 的系统背景：浅色是白的、深色是黑的；上面的小块是 tile） */
    val page: Color,
    /** 分组的列表里一组的底色 */
    val card: Color,
    val primary: Color,
    val secondary: Color,
    val tertiary: Color,
    /** 内容层的色块（不是玻璃）：比背景深一点 / 亮一点（iOS 的 Surface.tile） */
    val tile: Color,
    val hairline: Color,
    /** 标签的底（iOS 的 quaternary） */
    val chip: Color,
    val accent: Color,
    val green: Color,
    val orange: Color,
    val red: Color,
)

/** 浅色、深色的两套：界面经 palette 取现在的那一套；小组件（widget/GlanceViews）两套都交给桌面（Android 12 起桌面照深浅色挑，更早的画的时候定） */
internal val LightPalette = Palette(
    dark = false,
    grouped = Color(0xFFF2F2F7),
    page = Color.White,
    card = Color.White,
    primary = Color(0xFF1C1C1E),
    secondary = Color(0xFF6C6C70),
    tertiary = Color(0xFFAEAEB2),
    tile = Color(0x0B000000),
    hairline = Color(0x1F000000),
    chip = Color(0x14000000),
    accent = Brand.blue,
    green = Color(0xFF34C759),
    orange = Color(0xFFFF9500),
    red = Color(0xFFFF3B30),
)

internal val DarkPalette = Palette(
    dark = true,
    grouped = Color.Black,
    page = Color.Black,
    card = Color(0xFF1C1C1E),
    primary = Color.White,
    secondary = Color(0xFF98989F),
    tertiary = Color(0xFF5A5A5F),
    tile = Color(0x14FFFFFF),
    hairline = Color(0x26FFFFFF),
    chip = Color(0x24FFFFFF),
    accent = Color(0xFF5B92FF),
    green = Color(0xFF30D158),
    orange = Color(0xFFFF9F0A),
    red = Color(0xFFFF453A),
)

val LocalPalette = staticCompositionLocalOf { LightPalette }

/** 现在的颜色 */
val palette: Palette
    @Composable get() = LocalPalette.current

/** 字号照 iOS 的几档（title2、headline、body、callout、subheadline、footnote、caption） */
object Type {
    val title1 = TextStyle(fontSize = 28.sp, lineHeight = 34.sp, fontWeight = FontWeight.Bold)
    val title2 = TextStyle(fontSize = 22.sp, lineHeight = 28.sp, fontWeight = FontWeight.SemiBold)
    val title3 = TextStyle(fontSize = 20.sp, lineHeight = 25.sp, fontWeight = FontWeight.SemiBold)
    val headline = TextStyle(fontSize = 17.sp, lineHeight = 22.sp, fontWeight = FontWeight.SemiBold)
    val body = TextStyle(fontSize = 17.sp, lineHeight = 22.sp)
    val callout = TextStyle(fontSize = 16.sp, lineHeight = 21.sp)
    val subheadline = TextStyle(fontSize = 15.sp, lineHeight = 20.sp)
    val footnote = TextStyle(fontSize = 13.sp, lineHeight = 18.sp)
    val caption = TextStyle(fontSize = 12.sp, lineHeight = 16.sp)
    val caption2 = TextStyle(fontSize = 11.sp, lineHeight = 13.sp)

    /** 数字等宽（iOS 的 monospacedDigit）：时间、金额一直在变的那几行 */
    const val digits = "tnum"
}

/** 外观照设置（跟随系统、浅色、深色），Material 的那几样（按钮、输入框、对话框）也用这几种颜色 */
@Composable
fun CcaTheme(appearance: Appearance, content: @Composable () -> Unit) {
    val dark = when (appearance) {
        Appearance.System -> isSystemInDarkTheme()
        Appearance.Light -> false
        Appearance.Dark -> true
    }
    val p = if (dark) DarkPalette else LightPalette
    val scheme = if (dark) {
        darkColorScheme(
            primary = p.accent,
            onPrimary = Color.White,
            secondaryContainer = Color(0xFF3A3A3C),
            onSecondaryContainer = Color.White,
            background = Color.Black,
            onBackground = Color.White,
            surface = Color.Black,
            onSurface = Color.White,
            onSurfaceVariant = p.secondary,
            surfaceContainerLowest = Color.Black,
            surfaceContainerLow = Color(0xFF1C1C1E),
            surfaceContainer = Color(0xFF1C1C1E),
            surfaceContainerHigh = Color(0xFF2C2C2E),
            surfaceContainerHighest = Color(0xFF3A3A3C),
            outline = Color(0xFF545458),
            outlineVariant = Color(0xFF38383A),
            error = p.red,
        )
    } else {
        lightColorScheme(
            primary = p.accent,
            onPrimary = Color.White,
            secondaryContainer = Color(0xFFE5E5EA),
            onSecondaryContainer = Color(0xFF1C1C1E),
            background = Color.White,
            onBackground = Color(0xFF1C1C1E),
            surface = Color.White,
            onSurface = Color(0xFF1C1C1E),
            onSurfaceVariant = p.secondary,
            surfaceContainerLowest = Color.White,
            surfaceContainerLow = Color(0xFFF2F2F7),
            surfaceContainer = Color(0xFFF2F2F7),
            surfaceContainerHigh = Color.White,
            surfaceContainerHighest = Color(0xFFE5E5EA),
            outline = Color(0xFFC6C6C8),
            outlineVariant = Color(0xFFE5E5EA),
            error = p.red,
        )
    }
    CompositionLocalProvider(LocalPalette provides p) {
        MaterialTheme(colorScheme = scheme, content = content)
    }
}

/** 页头的标题：演示模式时下面一行写着「演示模式」（iOS 的 demoSubtitle：每一页都写）；center：居中的页头（配对那一页） */
@Composable
fun PageTitle(text: String, demo: Boolean, center: Boolean = false) {
    Column(horizontalAlignment = if (center) Alignment.CenterHorizontally else Alignment.Start) {
        Text(text, maxLines = 1)
        if (demo) Text("演示模式", style = Type.caption, color = palette.secondary, maxLines = 1)
    }
}

/** 小胶囊（标签、套餐、Team、筛选）的形状（iOS 的 PillShape）：系统的字号调大以后字可能折成两行，圆角照一行字的来，不跟着变高。half：平常一行时高的一半 */
@Composable
internal fun pillShape(half: Dp = 11.dp): Shape = if (bigText()) RoundedCornerShape(half * textScale(Type.caption)) else CircleShape

/** 标签：浅灰的胶囊（iOS 的 Tag）。glyph 在字前面；color 是字前面的小圆点（有 glyph 时是图标的颜色） */
@Composable
fun Tag(text: String, glyph: Glyph? = null, color: Color? = null) {
    Row(
        Modifier.background(palette.chip, pillShape()).padding(horizontal = 8.dp, vertical = 3.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (glyph != null) {
            GlyphIcon(glyph, tint = color ?: palette.secondary, size = 12.dp)
        } else if (color != null) {
            Box(Modifier.size(6.dp).background(color, CircleShape))
        }
        Text(text, style = Type.caption.copy(fontWeight = FontWeight.Medium), color = if (color == null) palette.secondary else palette.primary, maxLines = oneLine(2))
    }
}

/** 状态点：接着、在线是实心绿；没有回应是橙圈；不在线、断了是灰圈；还在接是淡的 */
enum class Dot { On, Busy, Off, Pending }

@Composable
fun StatusDot(kind: Dot) {
    val p = palette
    Canvas(Modifier.size(8.dp)) {
        val r = size.minDimension / 2
        val ring = Stroke(width = 1.5.dp.toPx())
        when (kind) {
            Dot.On -> drawCircle(p.green, r)
            Dot.Busy -> drawCircle(p.orange, r - ring.width / 2, style = ring)
            Dot.Off -> drawCircle(p.secondary, r - ring.width / 2, style = ring)
            Dot.Pending -> drawCircle(p.chip, r)
        }
    }
}

/** 提示条：按严重程度染一层很淡的颜色，图标和文字，下面是按钮（iOS 的 Banner） */
@Composable
fun Banner(glyph: Glyph, tint: Color, title: String, message: String = "", actions: @Composable RowScope.() -> Unit = {}) {
    val shape = RoundedCornerShape(14.dp)
    Column(
        Modifier.fillMaxWidth().background(tint.copy(alpha = 0.09f), shape).border(0.5.dp, tint.copy(alpha = 0.24f), shape)
            .padding(horizontal = 14.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
            GlyphIcon(glyph, tint = tint, size = 18.dp, modifier = Modifier.padding(top = 1.dp).width(22.dp))
            Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                Text(title, style = Type.callout.copy(fontWeight = FontWeight.SemiBold), color = palette.primary)
                if (message.isNotEmpty()) Text(message, style = Type.footnote, color = palette.secondary)
            }
        }
        // 字调大以后一行放不下几个按钮时换行
        FlowRow(Modifier.padding(start = 32.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) { actions() }
    }
}

/** 卡片（实的色块）：图标、标题、内容（iOS 的 Card） */
@Composable
fun Tile(title: String, glyph: Glyph, content: @Composable () -> Unit) {
    Column(
        Modifier.fillMaxWidth().background(palette.tile, RoundedCornerShape(18.dp)).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            GlyphIcon(glyph, tint = palette.accent, size = 20.dp)
            Text(title, style = Type.headline, color = palette.primary)
        }
        content()
    }
}

/**
 * 去另一页的那一行（iOS 的 EntryTile：总览里的「账号风控」、折合金额页的「会话与评审」）的样子：内容、右边的箭头、底色，整行都点得到。宽要内容
 * 自己撑满（Modifier.weight(1f)）；hint：读屏说点了做什么
 */
@Composable
fun EntryTile(hint: String, onClick: () -> Unit, content: @Composable RowScope.() -> Unit) {
    Row(
        Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(palette.tile)
            .clickable(onClickLabel = hint, role = Role.Button, onClick = onClick)
            .semantics(mergeDescendants = true) {}
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        content()
        GlyphIcon(Glyph.Chevron, tint = palette.tertiary, size = 14.dp)
    }
}

/**
 * 页面上的主按钮（iOS 的 glassButton(prominent: true)、controlSize(.large)）：整行宽的胶囊。enabled 是 false 时灰着；busy：前面转圈，点不了；
 * prominent 是 false 时是旁边那个次要的（iOS 的 glassButton(prominent: false)：浅色底、强调色的字）
 */
@Composable
fun BigButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    glyph: Glyph? = null,
    enabled: Boolean = true,
    busy: Boolean = false,
    prominent: Boolean = true,
) {
    Button(
        onClick = onClick,
        enabled = enabled && !busy,
        modifier = modifier.fillMaxWidth().heightIn(min = 50.dp),
        shape = CircleShape,
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 8.dp),
        colors = ButtonDefaults.buttonColors(
            containerColor = if (prominent) palette.accent else palette.accent.copy(alpha = 0.13f),
            contentColor = if (prominent) Color.White else palette.accent,
            disabledContainerColor = palette.chip,
            disabledContentColor = palette.tertiary,
        ),
    ) {
        if (busy) {
            Spinner(18.dp, LocalContentColor.current)
            Spacer(Modifier.width(8.dp))
        } else if (glyph != null) {
            GlyphIcon(glyph, tint = LocalContentColor.current, size = 20.dp)
            Spacer(Modifier.width(8.dp))
        }
        Text(text, style = Type.headline, textAlign = TextAlign.Center)
    }
}

/**
 * 按钮照自己的样子占地方。M3 的按钮矮于 48dp 时在四周占够 48dp（好点中）：高度写死的话这一截被压掉，只写最低多高（heightIn，系统的字号大了
 * 跟着字长高）就把上下撑开了。点得中的范围不靠它，照旧放宽到 48dp（ViewConfiguration.minimumTouchTargetSize）
 */
@Composable
fun Snug(content: @Composable () -> Unit) = CompositionLocalProvider(LocalMinimumInteractiveComponentSize provides Dp.Unspecified, content = content)

/**
 * 小按钮（iOS 的 .bordered、controlSize(.small)）：浅色底、强调色的字，glyph 在字前面；prominent 是实心的（.borderedProminent：强调色底、
 * 白字）。enabled 是 false 时灰着；hint：读屏说点了做什么（点不了时说为什么）
 */
@Composable
fun SmallButton(
    text: String,
    onClick: () -> Unit,
    color: Color = palette.accent,
    glyph: Glyph? = null,
    enabled: Boolean = true,
    hint: String? = null,
    prominent: Boolean = false,
) = Snug {
    Button(
        onClick = onClick,
        enabled = enabled,
        modifier = Modifier.heightIn(min = 32.dp).semantics {
            if (hint != null) {
                if (enabled) {
                    onClick(label = hint) {
                        onClick()
                        true
                    }
                } else {
                    stateDescription = hint
                }
            }
        },
        shape = CircleShape,
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 4.dp),
        colors = ButtonDefaults.buttonColors(
            containerColor = if (prominent) color else color.copy(alpha = 0.13f),
            contentColor = if (prominent) Color.White else color,
            disabledContainerColor = palette.chip,
            disabledContentColor = palette.tertiary,
        ),
    ) {
        if (glyph != null) {
            GlyphIcon(glyph, tint = LocalContentColor.current, size = 16.dp)
            Spacer(Modifier.width(6.dp))
        }
        Text(text, style = Type.subheadline.copy(fontWeight = FontWeight.Medium), textAlign = TextAlign.Center)
    }
}

/** cca 的 Logo（启动器图标的前景那一层：四笔，照 server/web/logo.svg）。那一层是 108 的格子，字形占中间的 42 */
@Composable
fun BrandMark(size: Dp) {
    Box(Modifier.size(size).clearAndSetSemantics {}, contentAlignment = Alignment.Center) {
        Image(painterResource(R.drawable.ic_launcher_foreground), contentDescription = null, modifier = Modifier.requiredSize(size * 108f / 42f))
    }
}

/** 「远程会话」的图标（和 Mac App 侧栏里的一样）：终端的提示符，紫渐变到玫红 */
@Composable
fun RemoteMark(size: Dp = 22.dp) {
    Canvas(Modifier.size(size)) {
        val w = this.size.width
        fun p(x: Float, y: Float) = Offset(x * w, y * w)
        val g = Path().apply {
            moveTo(0.16f * w, 0.24f * w)
            lineTo(0.46f * w, 0.50f * w)
            lineTo(0.16f * w, 0.76f * w)
            moveTo(0.56f * w, 0.78f * w)
            lineTo(0.86f * w, 0.78f * w)
        }
        val shade = Brush.linearGradient(
            0f to lerp(Brand.violet, Color.White, 0.25f),
            0.35f to Brand.violet,
            1f to Brand.rose,
            start = p(0.15f, 0f),
            end = p(0.85f, 1f),
        )
        drawPath(g, shade, style = Stroke(width = w * 0.15f, cap = StrokeCap.Round, join = StrokeJoin.Round))
    }
}

// ---- 分组的列表（iOS 的 insetGrouped）：组的标题、圆角的一组、组下面的说明

/** 一组：圆角的底，里面的行之间有分隔线（rows 里各自画，用 RowDivider） */
@Composable
fun Group(modifier: Modifier = Modifier, content: @Composable () -> Unit) {
    Column(modifier.fillMaxWidth().background(palette.card, RoundedCornerShape(12.dp))) { content() }
}

/** 一组里两行之间的线（从字开始的地方画起） */
@Composable
fun RowDivider(start: Dp = 16.dp) {
    HorizontalDivider(Modifier.padding(start = start), thickness = 0.5.dp, color = palette.hairline)
}

@Composable
fun GroupHeader(text: String) {
    Text(text, style = Type.footnote, color = palette.secondary, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 22.dp, bottom = 7.dp))
}

@Composable
fun GroupFooter(text: String) {
    Text(text, style = Type.footnote, color = palette.secondary, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 7.dp))
}

/**
 * 一组里点得了的一行（设置里的「和另一台电脑配对」「开源许可」，会话列表里的「新建会话」）。enabled 是 false 时点不了；hint：读屏说点了做什么
 * （点不了时说为什么）
 */
@Composable
fun ActionRow(
    text: String,
    onClick: () -> Unit,
    glyph: Glyph? = null,
    color: Color = palette.accent,
    enabled: Boolean = true,
    hint: String? = null,
    trailing: @Composable RowScope.() -> Unit = {},
) {
    Row(
        Modifier.fillMaxWidth()
            .clickable(enabled = enabled, onClickLabel = hint, role = Role.Button, onClick = onClick)
            .semantics { if (!enabled && hint != null) stateDescription = hint }
            .padding(horizontal = 16.dp, vertical = 13.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (glyph != null) GlyphIcon(glyph, tint = color, size = 22.dp)
        Text(text, style = Type.body, color = color, modifier = Modifier.weight(1f))
        trailing()
    }
}

/**
 * 「下载」新版本的安装包（会话列表上面的提示条、设置的「关于」）：在浏览器里打开发布页上的固定链接（AppModel.APK_URL），下好了点开就装；
 * 这台手机上没有能打开网页的 App 时底下说一句
 */
@Composable
fun rememberDownload(model: AppModel): () -> Unit {
    val context = LocalContext.current
    return remember(context, model) {
        {
            val opened = try {
                context.startActivity(Intent(Intent.ACTION_VIEW, Uri.parse(AppModel.APK_URL)).addCategory(Intent.CATEGORY_BROWSABLE))
                true
            } catch (e: ActivityNotFoundException) {
                false
            }
            if (!opened) model.showToast("这台手机上没有能打开网页的 App", Toast.Style.Warning)
        }
    }
}

/** 转圈：正在查、正在配 */
@Composable
fun Spinner(size: Dp = 18.dp, color: Color = palette.secondary) {
    CircularProgressIndicator(Modifier.size(size).ownLayer(), color = color, strokeWidth = 2.dp)
}

// ---- 底下浮着的一句提示（iOS 的 ToastView）：有几行画几行，整页都放不下才截掉末尾；几秒后自己消失，点一下也消失，读屏念出来

@Composable
fun ToastHost(toast: Toast?, lift: Dp = 0.dp, onDismiss: () -> Unit) {
    // lift：底下那一排（五个位置）有多高：浮在它上面
    Box(Modifier.fillMaxSize().navigationBarsPadding().padding(start = 20.dp, end = 20.dp, bottom = 16.dp + lift), contentAlignment = Alignment.BottomCenter) {
        // 收起来的那一段动画里 toast 已经是 null：画的还是刚才那一句
        val last = remember { mutableStateOf<Toast?>(null) }
        if (toast != null) last.value = toast
        AnimatedVisibility(toast != null, enter = slideInVertically { it } + fadeIn(), exit = slideOutVertically { it } + fadeOut()) {
            val t = last.value ?: return@AnimatedVisibility
            val (glyph, color) = when (t.style) {
                Toast.Style.Success -> Glyph.CheckFill to palette.green
                Toast.Style.Warning -> Glyph.WarningFill to palette.orange
                Toast.Style.Info -> Glyph.Info to palette.accent
            }
            Surface(
                Modifier.widthIn(max = 560.dp).shadow(10.dp, RoundedCornerShape(20.dp)).clickable(onClick = onDismiss)
                    .semantics { liveRegion = LiveRegionMode.Assertive; contentDescription = t.text },
                shape = RoundedCornerShape(20.dp),
                color = if (palette.dark) Color(0xFF2C2C2E) else Color.White,
            ) {
                Row(Modifier.padding(horizontal = 16.dp, vertical = 11.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    GlyphIcon(glyph, tint = color, size = 18.dp)
                    Text(t.text, style = Type.callout, color = palette.primary, overflow = TextOverflow.Ellipsis, textAlign = TextAlign.Start)
                }
            }
        }
    }
}

/** 一组里带图标的一句（会话列表里一台电脑那一组的说明、新建会话那一页的提示）：图标和字一个颜色 */
@Composable
internal fun IconNote(glyph: Glyph, text: String, tint: Color = palette.secondary) {
    Row(Modifier.fillMaxWidth().padding(16.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        GlyphIcon(glyph, tint = tint, size = 18.dp, modifier = Modifier.padding(top = 1.dp))
        Text(text, style = Type.callout, color = tint)
    }
}

/** 一组里正在向电脑要的那一行：转圈和一句话 */
@Composable
internal fun Loading(text: String) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Spinner(16.dp)
        Text(text, style = Type.callout, color = palette.secondary)
    }
}

/** 一组里没要到的原因（iPhone 的 Label 带 exclamationmark.triangle，橙色） */
@Composable
internal fun Warning(text: String) {
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        GlyphIcon(Glyph.Warning, Modifier.padding(top = 2.dp), tint = palette.orange, size = 16.dp)
        Text(text, style = Type.callout, color = palette.orange)
    }
}

/**
 * 拖着调整先后（会话列表、调整账号顺序那一页；iPhone 是列表自带的）：拖着的是哪一行（dragging）、跟着手指挪了多远（offset）、各行多高；
 * 挪过相邻那一行的一半就和它换位置（offset 跟着减掉那一行的高）。用 remember 留住一份：手势（pointerInput）不跟着重组换新，读的写的要一直是同一份
 */
internal class DragOrder<K : Any> {
    var dragging by mutableStateOf<K?>(null)
        private set
    private var offset by mutableFloatStateOf(0f)
    private val heights = HashMap<K, Int>()

    fun start(key: K) {
        dragging = key
        offset = 0f
    }

    fun stop() {
        dragging = null
        offset = 0f
    }

    /** 手指又往下挪了 dy（往上是负的）：list 是现在的先后（keyOf 取一行的键），回挪过以后的（没换位置就是 list） */
    fun <T> drag(list: List<T>, dy: Float, keyOf: (T) -> K): List<T> {
        offset += dy
        val at = list.indexOfFirst { keyOf(it) == dragging }
        if (offset > 0 && at in 0 until list.lastIndex) {
            val h = heights[keyOf(list[at + 1])] ?: 0
            if (h > 0 && offset > h / 2f) {
                offset -= h
                return list.moved(at, at + 1)
            }
        } else if (offset < 0 && at > 0) {
            val h = heights[keyOf(list[at - 1])] ?: 0
            if (h > 0 && -offset > h / 2f) {
                offset += h
                return list.moved(at, at - 1)
            }
        }
        return list
    }

    /** 一行的修饰：拖着的浮在别的行上面、跟着手指、带阴影（底色 bg）；量下这一行多高 */
    fun row(key: K, bg: Color): Modifier {
        val lifted = dragging == key
        return Modifier.zIndex(if (lifted) 1f else 0f)
            .graphicsLayer { translationY = if (lifted) offset else 0f }
            .then(if (lifted) Modifier.shadow(8.dp).background(bg) else Modifier)
            .onSizeChanged { heights[key] = it.height }
    }
}

/** from 那一项挪到 to */
internal fun <T> List<T>.moved(from: Int, to: Int): List<T> = toMutableList().apply { add(to, removeAt(from)) }

/** 平板（展开的折叠屏也算）：最窄的一边有 600 dp（终端的字号、按键条照它变大；App 自己不弹软键盘：TermView.takeKeyboard） */
internal val Configuration.isTablet: Boolean get() = smallestScreenWidthDp >= 600

/**
 * 平板上够宽（iPad 的 horizontalSizeClass 是 regular）：「远程会话」分栏、旁边是那一排页（AppState.wide，MainActivity 照窗口设）。
 * 平板横着竖着一般都够（720 dp 放得下会话列表、旁边那一排页和终端那一栏）；分屏时窄的那一半不算；手机横过来再宽也不算（iPhone 也这样）
 */
internal val Configuration.isWide: Boolean get() = isTablet && screenWidthDp >= 720

/** 接着实体键盘：软键盘不出来、不占地方，按键条照样在下面（TerminalScreen、TerminalDeck）；平板、分屏里打开会话照旧接键盘（TermView.takeKeyboard） */
internal val Configuration.hardKeys: Boolean
    get() = keyboard != Configuration.KEYBOARD_NOKEYS && hardKeyboardHidden == Configuration.HARDKEYBOARDHIDDEN_NO
