// 给新手的引导（iPhone 的 Views/Guide.swift）：新手教程和「更新了什么」的卡片（CardSheet：一张一页，左右划或点按钮翻，下面是第几页），
// 各页顶上的提示卡片（TipCard：讲一句这一页怎么看，点「知道了」就不再出现）。弹没弹、翻到第几张、关掉了哪几张在 model/Guide.kt，
// 更新说明的内容在 model/WhatsNew.kt；自己弹的时机在 Root.kt
package com.cca.remote.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.EnterTransition
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.shrinkVertically
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.paneTitle
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AccountTrouble
import com.cca.remote.model.AppModel
import com.cca.remote.model.CardArt
import com.cca.remote.model.CardPoint
import com.cca.remote.model.DemoAccounts
import com.cca.remote.model.Guide
import com.cca.remote.model.Tip
import kotlinx.coroutines.launch

/** 教程的一张卡片（iPhone 的 TutorialCard，讲的是手机上的这几页）：上面一幅小图（用 App 里真的部件画），下面标题和几条带图标的要点 */
class TutorialCard(val title: String, val points: List<CardPoint>, val art: CardArt) {
    companion object {
        val all: List<TutorialCard> = listOf(
            TutorialCard(
                "在手机上看电脑上的账号和会话",
                listOf(
                    CardPoint(Glyph.Qr, "和电脑上的 cca 配对一次（扫电脑上的二维码），这里就能看到那台电脑上的账号、用量和会话；可以配对好几台电脑。"),
                    CardPoint(Glyph.LockShield, "内容端到端加密：经 Team 的服务器转发，服务器看不到；账号的状态里也没有邮箱。"),
                    CardPoint(Glyph.Grid, "底下五页（平板上在左边）和 Mac 上 cca App 的左边一栏一样：总览、用量统计、折合金额、远程会话、共享与同步。"),
                ),
                CardArt.Pair,
            ),
            TutorialCard(
                "总览：哪个在用，哪个额度已用完",
                listOf(
                    CardPoint(Glyph.Grid, "每台电脑一组，每个账号一张卡片；最上面切换 Claude、ChatGPT、Gemini，还可以只看一种套餐。"),
                    CardPoint(Glyph.Computer, "图里的屏幕在动，说明这个账号正在用；趴在桌上表示额度已用完，屏幕上显示几点恢复；椅子空着表示未登录，灰色的人表示登录的不是这个账号。"),
                    CardPoint(Glyph.Hourglass, "右下角的沙漏表示建议先用（本周额度快重置了、还剩不少）；左下角的小票是还能重置额度的次数。"),
                    CardPoint(Glyph.HandTap, "点击一张卡片，进这个账号的页面：额度、每周用量、折合金额，还有它在电脑上的会话。"),
                ),
                CardArt.Office,
            ),
            TutorialCard(
                "用量统计、折合金额",
                listOf(
                    CardPoint(Glyph.ChartBar, "「用量统计」把每个账号每周用了多少排在一起：哪个总不够用、哪个常常剩一大半，一眼看出来。"),
                    CardPoint(Glyph.Dollar, "「折合金额」按官方 API 的价格把每个账号用掉的 token 折算成美元，方便比较哪个用得多；订阅并不按此收费。"),
                    CardPoint(Glyph.Calendar, "折合金额可以按周或按天看；几台电脑上的同一个账号只列一次。"),
                ),
                CardArt.Stats,
            ),
            TutorialCard(
                "远程会话：在手机上接着用",
                listOf(
                    CardPoint(Glyph.Terminal, "「远程会话」列出电脑上用 cca 启动的会话：点一个接入，可以操作，也可以只看。"),
                    CardPoint(Glyph.Undo, "离开终端就自动断开，会话仍在电脑上运行，再点它就能接回；平板上右边能同时显示几个终端。"),
                    CardPoint(Glyph.Plus, "电脑上打开了「允许远程启动」时，可以照电脑上的模板新建会话；远程新建的会话也能在这里结束。"),
                    CardPoint(Glyph.HandPinch, "在终端里双指捏合缩放、手指拖动滚动；终端下面的按键条有 Esc、Ctrl、⇧Tab、换行和方向键（收起键盘以后也在），点 ⌘ 看这个工具常用的快捷键。"),
                ),
                CardArt.Sessions,
            ),
            TutorialCard(
                "通知和设置",
                listOf(
                    CardPoint(Glyph.Bell, "会话做完了、在等你时会通知你，锁屏时也能收到；账号的额度用完、恢复时也会通知（可以在设置中关闭）。"),
                    CardPoint(Glyph.People, "「共享与同步」显示电脑在哪个 Team 里；加入、邀请、分配账号都在电脑上操作。"),
                    CardPoint(Glyph.Gear, "右上角的齿轮打开设置：配对的电脑、通知、外观。想再看一遍这个教程，点设置里的「新手教程」；每次更新了什么在「更新说明」里。"),
                ),
                CardArt.Notify,
            ),
        )
    }
}

/** 卡片的一页（新手教程的一步、更新说明的一张）：小图、一行小字（第几步、哪一版）、标题、要点 */
private class CardPage(val art: CardArt, val caption: String, val title: String, val points: List<CardPoint>)

/**
 * 新手教程、更新说明（iPhone 是弹出的一页）：手机上盖住整个屏幕，从下面滑上来；平板上（isTablet：iPad 弹出的那种）是中间一张卡片，
 * 点外面收起。从设置里打开的也盖在设置上面。返回也是收起（教程记作看过）
 */
@Composable
fun GuideOverlay(model: AppModel, guide: Guide.State) {
    val open = guide.sheet != null
    // 收起来的那一段动画里 sheet 已经是 null：画的还是刚才那一张
    val last = remember { mutableStateOf<Guide.Sheet?>(null) }
    guide.sheet?.let { last.value = it }
    // 返回键交给最后登记的：弹出来时才登记，排在底下那几页（推进去的账号页、平板全屏的终端……）前面。一直登记着的话，那几页后来重新登记
    // （从设置回来、换页）就排到它前面，返回先退了下面的，引导还盖着
    if (open) BackHandler { model.guide.dismissSheet() }
    val content: @Composable () -> Unit = { last.value?.let { s -> key(s) { GuideSheet(model, s, guide.step) } } }
    if (LocalConfiguration.current.isTablet) {
        AnimatedVisibility(open, enter = fadeIn(tween(200)), exit = fadeOut(tween(200))) {
            Box(Modifier.fillMaxSize()) {
                // 卡片外面那一层：点了收起（读屏点不到，用返回、卡片上的按钮）
                Box(
                    Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.32f)).clearAndSetSemantics {}
                        .pointerInput(Unit) { detectTapGestures { model.guide.dismissSheet() } },
                )
                // 让开系统栏，离边上至少 24dp，最大 540 × 720（先 padding、widthIn 再 fillMaxWidth：外面定死了的宽，里面的 widthIn 改不了）
                Box(Modifier.fillMaxSize().windowInsetsPadding(WindowInsets.safeDrawing).padding(24.dp), contentAlignment = Alignment.Center) {
                    Surface(
                        Modifier.widthIn(max = 540.dp).fillMaxWidth().heightIn(max = 720.dp).fillMaxHeight(),
                        shape = RoundedCornerShape(24.dp),
                        color = palette.page,
                        shadowElevation = 12.dp,
                        content = content,
                    )
                }
            }
        }
    } else {
        AnimatedVisibility(open, enter = slideInVertically(tween(300)) { it }, exit = slideOutVertically(tween(250)) { it }) {
            Surface(Modifier.fillMaxSize(), color = palette.page) {
                Box(Modifier.windowInsetsPadding(WindowInsets.safeDrawing)) { content() }
            }
        }
    }
}

@Composable
private fun GuideSheet(model: AppModel, sheet: Guide.Sheet, step: Int) {
    when (sheet) {
        Guide.Sheet.Tutorial -> {
            val cards = TutorialCard.all
            val pages = cards.mapIndexed { k, c -> CardPage(c.art, "第 " + (k + 1) + " 步，共 " + cards.size + " 步", c.title, c.points) }
            CardSheet(model, "新手教程", pages, step, "步") { i, go -> TutorialFooter(model, i, pages.size, go) }
        }
        is Guide.Sheet.Notes -> {
            val pages = sheet.notes.map { n -> CardPage(n.art, n.version + " 更新了什么", n.title, n.points) }
            CardSheet(model, "更新说明", pages, step, "张") { i, go -> NotesFooter(model, i, pages.size, go) }
        }
    }
}

/**
 * 卡片（iPhone 的 CardSheet）：一页一张，上面一幅小图，下面一行小字、标题和几条带图标的要点；左右划翻页，最下面是第几页（PageDots）和按钮。
 * 页面太长（字放大了、横着）时每一页自己滚。name：读屏说的这是什么；unit：一页叫什么（「步」「张」）
 */
@Composable
private fun CardSheet(model: AppModel, name: String, pages: List<CardPage>, step: Int, unit: String, footer: @Composable (Int, (Int) -> Unit) -> Unit) {
    val pager = rememberPagerState(initialPage = step.coerceIn(0, pages.lastIndex)) { pages.size }
    val scope = rememberCoroutineScope()
    LaunchedEffect(pager) { snapshotFlow { pager.currentPage }.collect { model.guide.setStep(it) } }
    val go: (Int) -> Unit = { k -> scope.launch { pager.animateScrollToPage(k) } }
    val i = pager.currentPage
    Column(Modifier.fillMaxSize().semantics { paneTitle = name }) {
        HorizontalPager(pager, Modifier.weight(1f).fillMaxWidth(), verticalAlignment = Alignment.Top) { k ->
            Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) { CardPageView(pages[k]) }
        }
        Column(
            Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 8.dp, bottom = 18.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            if (pages.size > 1) PageDots(pages.size, i, unit, go)
            Box(Modifier.widthIn(max = 600.dp).fillMaxWidth()) { footer(i, go) }
        }
    }
}

@Composable
private fun CardPageView(p: CardPage) {
    Column(
        Modifier.widthIn(max = PageColumn.width).fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 28.dp, bottom = 8.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        Box(
            Modifier.fillMaxWidth().height(188.dp).background(palette.tile, RoundedCornerShape(18.dp)).clearAndSetSemantics {},
            contentAlignment = Alignment.Center,
        ) {
            // 示意的小图，高是定死的：里面的字不跟着字号放大
            val d = LocalDensity.current
            CompositionLocalProvider(LocalDensity provides Density(d.density, minOf(d.fontScale, 1f))) { CardArtView(p.art) }
        }
        Column(Modifier.padding(horizontal = 4.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(p.caption, style = Type.caption.copy(fontWeight = FontWeight.Medium, fontFeatureSettings = Type.digits), color = palette.secondary)
                Text(p.title, style = Type.title2, color = palette.primary, modifier = Modifier.semantics { heading() })
            }
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                for (pt in p.points) {
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        GlyphIcon(pt.glyph, Modifier.padding(top = 1.dp).width(22.dp), tint = palette.accent, size = 19.dp)
                        Text(pt.text, style = Type.callout, color = palette.primary.copy(alpha = 0.85f))
                    }
                }
            }
        }
    }
}

/** 教程最下面的按钮：第一张能跳过，最后一张能从头再看、开始使用 */
@Composable
private fun TutorialFooter(model: AppModel, i: Int, count: Int, go: (Int) -> Unit) {
    val last = i == count - 1
    CardButtons(
        lead = if (last) CardButton("从头再看") { go(0) } else if (i == 0) CardButton("跳过") { model.guide.finishTutorial() } else null,
        back = if (i > 0) CardButton("上一步") { go(i - 1) } else null,
        next = if (last) CardButton("开始使用") { model.guide.finishTutorial() } else CardButton("下一步") { go(i + 1) },
    )
}

/** 更新说明最下面的按钮：一次更新一张（最新的在前），最后一张「知道了」 */
@Composable
private fun NotesFooter(model: AppModel, i: Int, count: Int, go: (Int) -> Unit) {
    val last = i == count - 1
    CardButtons(
        lead = if (last) null else CardButton("关闭") { model.guide.dismissSheet() },
        back = if (i > 0) CardButton("上一张") { go(i - 1) } else null,
        next = if (last) CardButton("知道了") { model.guide.dismissSheet() } else CardButton("更早的版本") { go(i + 1) },
    )
}

private class CardButton(val title: String, val action: () -> Unit)

/** 卡片最下面的按钮（iPhone 的 CardButtons）：一行；放不下（字放大了）时不要「上一步」「上一张」（点上面的点、往右划也能回去），再放不下就上下排 */
@Composable
private fun CardButtons(lead: CardButton?, back: CardButton?, next: CardButton) {
    val first = lead ?: back
    FirstThatFits(
        Modifier.fillMaxWidth(),
        {
            FooterRow {
                lead?.let { SheetButton(it.title, onClick = it.action) }
                back?.let { SheetButton(it.title, onClick = it.action) }
                Spacer(Modifier.weight(1f))
                SheetButton(next.title, prominent = true, onClick = next.action)
            }
        },
        {
            FooterRow {
                first?.let { SheetButton(it.title, onClick = it.action) }
                Spacer(Modifier.weight(1f))
                SheetButton(next.title, prominent = true, onClick = next.action)
            }
        },
        {
            Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                SheetButton(next.title, prominent = true, onClick = next.action)
                first?.let { SheetButton(it.title, onClick = it.action) }
            }
        },
    )
}

@Composable
private fun FooterRow(content: @Composable RowScope.() -> Unit) =
    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(10.dp), verticalAlignment = Alignment.CenterVertically, content = content)

/** 卡片下面的按钮（iPhone 的 .glass、.glassProminent，controlSize(.large)）：胶囊；prominent 是强调色的底、白字 */
@Composable
private fun SheetButton(text: String, prominent: Boolean = false, onClick: () -> Unit) {
    Button(
        onClick = onClick,
        modifier = Modifier.height(48.dp),
        shape = CircleShape,
        contentPadding = PaddingValues(horizontal = 20.dp),
        colors = ButtonDefaults.buttonColors(
            containerColor = if (prominent) palette.accent else palette.accent.copy(alpha = 0.13f),
            contentColor = if (prominent) Color.White else palette.accent,
        ),
    ) { Text(text, style = Type.headline, maxLines = 1, softWrap = false) }
}

/** 第几页（iPhone 的 PageDots）：一排点，现在这一页是一根短条，点哪个点就跳到哪一页；超过 MAX_DOTS 页只写「3 / 37」 */
@Composable
private fun PageDots(count: Int, current: Int, unit: String, select: (Int) -> Unit) {
    if (count > MAX_DOTS) {
        Text(
            (current + 1).toString() + " / " + count,
            style = Type.callout.copy(fontFeatureSettings = Type.digits),
            color = palette.secondary,
            modifier = Modifier.semantics { contentDescription = "第 " + (current + 1) + " " + unit + "，共 " + count + " " + unit },
        )
        return
    }
    Row {
        for (k in 0 until count) {
            val on = k == current
            val w by animateDpAsState(if (on) 18.dp else 7.dp, tween(200), label = "dot")
            Box(
                Modifier.clickable(role = Role.Tab) { select(k) }
                    .semantics {
                        contentDescription = "第 " + (k + 1) + " " + unit
                        selected = on
                    }
                    .padding(vertical = 8.dp, horizontal = 4.dp),
            ) { Box(Modifier.size(w, 7.dp).background(if (on) palette.primary else palette.primary.copy(alpha = 0.18f), CircleShape)) }
        }
    }
}

private const val MAX_DOTS = 12

/** 卡片上的小图（iPhone 的 TutorialArt）：用 App 里真的部件画（示意，点不了、读屏不念）。总览那张的工位是演示模式里的账号（静止的一帧） */
@Composable
private fun CardArtView(art: CardArt) {
    when (art) {
        CardArt.Pair -> PairArt()
        CardArt.Office -> OfficeArt()
        CardArt.Stats -> StatsArt()
        CardArt.Sessions -> SessionsArt()
        CardArt.Notify -> NotifyArt()
        CardArt.Logo -> BrandMark(92.dp)
    }
}

/** 电脑和手机，中间一把锁（端到端加密） */
@Composable
private fun PairArt() {
    val p = palette
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Canvas(Modifier.size(74.dp, 48.dp)) {
            val s = 2.2.dp.toPx()
            val w = size.width
            val h = size.height
            drawRoundRect(p.secondary, Offset(w * 0.12f, s / 2), Size(w * 0.76f, h * 0.76f), CornerRadius(4.dp.toPx()), style = Stroke(s))
            drawLine(p.secondary, Offset(s, h - s), Offset(w - s, h - s), s * 1.3f, StrokeCap.Round)
        }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Dashes()
            Box(Modifier.size(40.dp).background(p.accent.copy(alpha = 0.12f), CircleShape), contentAlignment = Alignment.Center) {
                Canvas(Modifier.size(15.dp, 19.dp)) {
                    val w = size.width
                    val h = size.height
                    val s = 2.2.dp.toPx()
                    drawArc(p.accent, 180f, 180f, false, Offset(w * 0.2f, s / 2), Size(w * 0.6f, h * 0.6f), style = Stroke(s))
                    drawLine(p.accent, Offset(w * 0.2f, h * 0.3f + s / 2), Offset(w * 0.2f, h * 0.46f), s)
                    drawLine(p.accent, Offset(w * 0.8f, h * 0.3f + s / 2), Offset(w * 0.8f, h * 0.46f), s)
                    drawRoundRect(p.accent, Offset(0f, h * 0.44f), Size(w, h * 0.56f), CornerRadius(2.5.dp.toPx()))
                }
            }
            Dashes()
        }
        Canvas(Modifier.size(30.dp, 52.dp)) {
            val s = 2.2.dp.toPx()
            val w = size.width
            drawRoundRect(p.secondary, Offset(s / 2, s / 2), Size(w - s, size.height - s), CornerRadius(7.dp.toPx()), style = Stroke(s))
            drawLine(p.secondary, Offset(w * 0.38f, 5.5.dp.toPx()), Offset(w * 0.62f, 5.5.dp.toPx()), 2.dp.toPx(), StrokeCap.Round)
        }
    }
}

@Composable
private fun Dashes() {
    Row(horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        repeat(3) { Box(Modifier.size(7.dp, 3.dp).background(palette.tertiary, CircleShape)) }
    }
}

/** 三个工位：在用、额度用完（趴在桌上，屏幕上写几点恢复）、没登录或登录失效（椅子空着） */
@Composable
private fun OfficeArt() {
    val now = remember { nowEpoch() }
    val picks = remember(now) { GuideArt.officePicks(now) }
    BoxWithConstraints(Modifier.fillMaxSize().padding(horizontal = 10.dp), contentAlignment = Alignment.Center) {
        val w = minOf((maxWidth - 8.dp) / 3, 150.dp)
        Row(horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
            for ((a, m) in picks) DeskScene(a, DeskLook(a, m), animate = false, now = now, width = w)
        }
    }
}

/** 每周用量的一排条（填得越满用得越多），下面是折合金额的一排柱子 */
@Composable
private fun StatsArt() {
    val p = palette
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        ArtRow("每周用量") {
            for (u in GuideArt.used) Canvas(Modifier.size(9.dp, 56.dp)) { weekBar(u, GuideArt.usedTop, p.usage(u), p.track, size) }
        }
        ArtRow("折合金额") {
            for (d in GuideArt.usd) Canvas(Modifier.size(9.dp, 44.dp)) { costColumn(d, GuideArt.usdTop, p.bar, size) }
        }
    }
}

@Composable
private fun ArtRow(label: String, bars: @Composable RowScope.() -> Unit) {
    Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
        Text(label, style = Type.caption, color = palette.secondary, modifier = Modifier.width(56.dp))
        Row(verticalAlignment = Alignment.Bottom, horizontalArrangement = Arrangement.spacedBy(6.dp), content = bars)
    }
}

/** 会话列表的一行（已接入）和它的终端 */
@Composable
private fun SessionsArt() {
    val mono = TextStyle(fontFamily = FontFamily.Monospace, fontSize = 12.sp, lineHeight = 16.sp)
    val prompt = Color(0xFFB79CFF)
    Column(Modifier.fillMaxWidth().padding(horizontal = 26.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            StatusDot(Dot.On)
            Text("重构登录流程", style = Type.subheadline.copy(fontWeight = FontWeight.SemiBold), color = palette.primary, modifier = Modifier.weight(1f))
            Text("已接入", style = Type.caption, color = palette.green)
        }
        Column(Modifier.fillMaxWidth().background(Color.Black, RoundedCornerShape(10.dp)).padding(12.dp), verticalArrangement = Arrangement.spacedBy(5.dp)) {
            Text("› 把登录拆成两步，测试也补上", style = mono, color = prompt, maxLines = 1, overflow = TextOverflow.Clip)
            Text("● 改好了 3 个文件，测试全部通过", style = mono, color = Color.White.copy(alpha = 0.86f), maxLines = 1, overflow = TextOverflow.Clip)
            Text("› ▍", style = mono, color = prompt, maxLines = 1)
        }
    }
}

/** 锁屏上的两条通知：会话做完了、额度恢复了 */
@Composable
private fun NotifyArt() {
    Column(Modifier.fillMaxWidth().padding(horizontal = 22.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        NoteBanner("Claude Code 做完了", "工作室的 Mac mini · 重构登录流程")
        NoteBanner("额度恢复了", "5 小时的额度恢复了，可以接着用了")
    }
}

@Composable
private fun NoteBanner(title: String, body: String) {
    Row(
        Modifier.fillMaxWidth().background(palette.card, RoundedCornerShape(16.dp)).padding(10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Box(Modifier.background(palette.page, RoundedCornerShape(8.dp)).padding(6.dp)) { BrandMark(22.dp) }
        Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(title, style = Type.footnote.copy(fontWeight = FontWeight.SemiBold), color = palette.primary, maxLines = 1, modifier = Modifier.weight(1f))
                Text("现在", style = Type.caption2, color = palette.secondary)
            }
            Text(body, style = Type.caption, color = palette.secondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
        }
    }
}

/** 小图用的数（单元测试照它们查） */
object GuideArt {
    /** 每周用量的一排（%，满格是 112%：超过 100% 的整根是颜色）、折合金额的一排（美元，最高 6） */
    val used = listOf(58.0, 74.0, 112.0, 81.0, 66.0, 47.0, 95.0, 70.0, 39.0, 88.0, 77.0, 63.0)
    const val usedTop = 112.0
    val usd = listOf(3.2, 4.1, 5.6, 4.4, 3.9, 2.8, 5.1, 4.0, 2.2, 4.8, 4.5, 3.6)
    const val usdTop = 6.0

    /** 总览那张的三个工位（演示模式里两台电脑的账号）：在用、额度用完、未登录或登录失效；找不到的不画 */
    fun officePicks(now: Double): List<Pair<AccountStatus, AccountMood>> {
        val all = listOf("a1", "b2").flatMap { DemoAccounts.status(it.repeat(16), "", now)?.accounts ?: emptyList() }.map { it to AccountMood(it, now) }
        return listOfNotNull(
            all.firstOrNull { it.second.busy },
            all.firstOrNull { !it.second.busy && it.second.trouble is AccountTrouble.UsedUp },
            all.firstOrNull { !it.second.busy && (it.second.trouble == AccountTrouble.Expired || it.second.trouble == AccountTrouble.LoggedOut) },
        )
    }
}

// ---- 提示卡片

/**
 * 页面顶上的提示卡片那一项（和 Page.kt 的 pageItem 一样宽；iPhone 的 TipCard 放在同一个位置）。这一项一直在：点过「知道了」的是空的、
 * 不占地方，后面各项是第几项不跟着变（AccountDetail.costIndex 照这样数）；点了「知道了」淡出、收起，下面的跟着挪上来（iPhone 的
 * withAnimation(.snappy)）。top、bottom：和上一项、下一项隔多远（收起来就没有了）；title：卡片上的标题（说的不是整页时换一句）
 */
fun LazyListScope.tipItem(model: AppModel, guide: Guide.State, tip: Tip, message: String, top: Dp, bottom: Dp = 0.dp, title: String = "这一页怎么看") =
    pageItem("tip " + tip.key) {
        AnimatedVisibility(guide.shows(tip), enter = EnterTransition.None, exit = fadeOut() + shrinkVertically(shrinkTowards = Alignment.Top)) {
            TipCard(title, message, Modifier.padding(top = top, bottom = bottom)) { model.guide.dismiss(tip) }
        }
    }

/** 提示卡片（iPhone、Mac App 的 TipCard）：给新手讲一句这一页怎么看；点「知道了」就不再显示（设置里的「重新显示提示卡片」让它们回来） */
@Composable
private fun TipCard(title: String, message: String, modifier: Modifier, dismiss: () -> Unit) {
    val shape = RoundedCornerShape(14.dp)
    val accent = palette.accent
    Row(
        modifier.fillMaxWidth().background(accent.copy(alpha = 0.07f), shape).border(0.5.dp, accent.copy(alpha = 0.2f), shape).padding(14.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        GlyphIcon(Glyph.Lightbulb, Modifier.width(24.dp), tint = accent, size = 22.dp)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            // 手机窄：「知道了」放在标题那一行的右边，说明占满整个宽度（Mac 上是最右边一栏）
            SideOrBelow(left = { name ->
                Text(title, style = Type.callout.copy(fontWeight = FontWeight.SemiBold), color = palette.primary, modifier = name.semantics { heading() })
            }) { SmallButton("知道了", onClick = dismiss, hint = "不再显示这张提示") }
            Text(message, style = Type.callout.copy(lineHeight = 23.sp), color = palette.secondary)
        }
    }
}
