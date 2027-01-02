// 账号的几页和会话列表共用的骨架（iPhone 的 PageToolbar、各页的 ScrollView）：底下五个位置的一页是大标题，左上角是这一页的图标（和 Mac App
// 侧栏里的一样），右上角是这一页自己的按钮、配对、设置；推进去的一页（账号页、会话与评审）左上角是返回。都能下拉刷新（再查一次）。内容是一列，
// 宽屏时居中、最宽照版心（`PageColumn`：640，含两边的页边，iPhone 的 pageColumn）。还有几页共用的小东西：一台电脑的标题行、一块带图标的说明、两三种排法里挑放得下的那一种
package com.cca.remote.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.remember
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.layout.IntrinsicMeasurable
import androidx.compose.ui.layout.IntrinsicMeasureScope
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.Measurable
import androidx.compose.ui.layout.MeasurePolicy
import androidx.compose.ui.layout.MeasureResult
import androidx.compose.ui.layout.MeasureScope
import androidx.compose.ui.layout.SubcomposeLayout
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.Peer
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState

/** 底下五个位置的一页：大标题（演示模式时下面一行「演示模式」）、左上角 mark、右上角 extra（这一页自己的）和配对、设置 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun TabPage(
    model: AppModel,
    state: AppState,
    title: String,
    openSettings: () -> Unit,
    mark: @Composable () -> Unit,
    extra: @Composable RowScope.() -> Unit = {},
    background: Color = palette.page,
    list: LazyListState = rememberLazyListState(),
    content: LazyListScope.() -> Unit,
) {
    val scroll = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()
    Scaffold(
        Modifier.nestedScroll(scroll.nestedScrollConnection),
        containerColor = background,
        topBar = {
            LargeTopAppBar(
                modifier = Modifier.keptLayer(),
                title = { PageTitle(title, state.demo) },
                navigationIcon = { Box(Modifier.size(48.dp).clearAndSetSemantics {}, contentAlignment = Alignment.Center) { mark() } },
                actions = {
                    extra()
                    IconButton(onClick = { model.startPairing() }, modifier = Modifier.semantics { contentDescription = "和另一台电脑配对" }) {
                        GlyphIcon(Glyph.Qr)
                    }
                    IconButton(onClick = openSettings, modifier = Modifier.semantics { contentDescription = "设置" }) { GlyphIcon(Glyph.Gear) }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = background, scrolledContainerColor = background),
                scrollBehavior = scroll,
            )
        },
    ) { pad -> PageList(model, state, pad, list, content) }
}

/** 推进去的一页（账号页、会话与评审）：左上角返回；large 是大标题，不然是小标题（iPhone 的 inline） */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PushedPage(
    model: AppModel,
    state: AppState,
    title: String,
    back: () -> Unit,
    large: Boolean = false,
    list: LazyListState = rememberLazyListState(),
    content: LazyListScope.() -> Unit,
) {
    val bg = palette.page
    val scroll = if (large) TopAppBarDefaults.exitUntilCollapsedScrollBehavior() else TopAppBarDefaults.pinnedScrollBehavior()
    val colors = TopAppBarDefaults.topAppBarColors(containerColor = bg, scrolledContainerColor = bg)
    Scaffold(
        Modifier.nestedScroll(scroll.nestedScrollConnection),
        containerColor = bg,
        topBar = {
            val kept = Modifier.keptLayer()
            if (large) {
                LargeTopAppBar({ PageTitle(title, state.demo) }, kept, navigationIcon = { BackButton(back) }, colors = colors, scrollBehavior = scroll)
            } else {
                TopAppBar({ PageTitle(title, state.demo) }, kept, navigationIcon = { BackButton(back) }, colors = colors, scrollBehavior = scroll)
            }
        },
    ) { pad -> PageList(model, state, pad, list, content) }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PageList(model: AppModel, state: AppState, pad: PaddingValues, list: LazyListState, content: LazyListScope.() -> Unit) {
    val dir = LocalLayoutDirection.current
    PullToRefreshBox(
        isRefreshing = state.refreshing,
        onRefresh = { model.pullRefresh() },
        modifier = Modifier.fillMaxSize().padding(top = pad.calculateTopPadding()),
    ) {
        LazyColumn(
            Modifier.fillMaxSize(),
            state = list,
            contentPadding = PaddingValues(
                start = pad.calculateStartPadding(dir) + PageColumn.margin,
                end = pad.calculateEndPadding(dir) + PageColumn.margin,
                top = 4.dp,
                bottom = pad.calculateBottomPadding() + 28.dp,
            ),
            horizontalAlignment = Alignment.CenterHorizontally,
            content = content,
        )
    }
}

/**
 * 一列里的一项：宽屏时居中、照版心最宽多少（`PageColumn.inner`）；top：和上一项隔多远；type：一样的几项（一行行的卡片、账号）写同一个，滚动时
 * 接着用滚走的那一项的，不用从头建。整项留成一张图（keptLayer）：滚动时、别处有东西在动时只贴它，画到这一项外面去的会被切掉。moving：里面有一直在动的（插画、夜景），
 * 不整项留，那几样和旁边不动的各自分层
 */
fun LazyListScope.pageItem(key: Any, top: Dp = 0.dp, type: Any? = null, moving: Boolean = false, content: @Composable ColumnScope.() -> Unit) =
    item(key, type) {
        val kept = if (moving) Modifier else Modifier.keptLayer()
        Column(Modifier.widthIn(max = PageColumn.inner).fillMaxWidth().then(kept).padding(top = top), content = content)
    }

/** 演示模式的提示条（会话列表、总览的最上面） */
@Composable
fun DemoBanner(model: AppModel, what: String) {
    Banner(Glyph.Sparkles, palette.accent, "演示模式", "这里的电脑和" + what + "是模拟的，不联网。") {
        SmallButton("退出演示", onClick = { model.leaveDemo() })
    }
}

/** App 有新版本（会话列表、总览的最上面；A5）：下载、以后再说 */
@Composable
fun AppUpdateBanner(model: AppModel, version: String) {
    val download = rememberDownload(model)
    Banner(Glyph.Download, palette.accent, Texts.appUpdate(version), Texts.appUpdateHint) {
        SmallButton("下载", onClick = download)
        SmallButton("以后再说", onClick = { model.dismissAppUpdate() }, color = palette.secondary)
    }
}

/**
 * 一台电脑的标题行（iPhone 的 MachineHeader，总览、用量统计、折合金额、共享与同步、会话列表共用）：电脑图标、名字、Team 和它的牌子
 * （tier：AppState.teamTier）；viewOnly：那台电脑只让看
 */
@Composable
fun MachineTitle(p: Peer, tier: String?, modifier: Modifier = Modifier, viewOnly: Boolean = false) {
    TagLine(modifier.semantics(mergeDescendants = true) { heading() }, spacing = 8.dp) { name ->
        Row(name, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            GlyphIcon(Glyph.Computer, tint = palette.secondary, size = 18.dp)
            Text(
                p.name,
                style = Type.subheadline.copy(fontWeight = FontWeight.SemiBold),
                color = palette.primary,
                maxLines = oneLine(),
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
        }
        p.team?.let { TeamTag(it, tier) }
        if (viewOnly) Tag("只看", Glyph.Eye)
    }
}

/** 一块说明（iPhone 总览里的 note）：前面一个图标，字和图标一个颜色，浅色的底 */
@Composable
fun PageNote(text: String, glyph: Glyph, tint: Color = palette.secondary) {
    Row(Modifier.fillMaxWidth().tile(palette.tile).padding(14.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        GlyphIcon(glyph, tint = tint, size = 18.dp, modifier = Modifier.padding(top = 1.dp))
        Text(text, style = Type.callout, color = tint)
    }
}

/** 一句带图标的灰字（iPhone 的 Label(…, systemImage:).font(.caption).foregroundStyle(.secondary)） */
@Composable
fun InfoLabel(text: String, glyph: Glyph = Glyph.Info, tint: Color = palette.secondary, style: TextStyle = Type.caption, textColor: Color = tint) {
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp), modifier = Modifier.semantics(mergeDescendants = true) {}) {
        GlyphIcon(glyph, tint = tint, size = 14.dp, modifier = Modifier.padding(top = 1.dp))
        Text(text, style = style, color = textColor)
    }
}

/** 「正在查询…」 */
@Composable
fun Querying() {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Spinner(16.dp)
        Text("正在查询…", style = Type.callout, color = palette.secondary)
    }
}

/** 开关左边的字，pending 时后面转着圈（正在请电脑改）：占满开关以外的宽，系统的字号调大以后折行，不把右边的开关挤到卡片外面 */
@Composable
internal fun RowScope.SwitchLabel(text: String, enabled: Boolean, pending: Boolean) {
    Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Text(text, style = Type.callout, color = if (enabled) palette.primary else palette.secondary, modifier = Modifier.weight(1f, fill = false))
        if (pending) Spinner(14.dp)
    }
}

/** 盖在上面的那一页（共享会话、定时任务的两页）的标题：大字一行，下面小字一行（iPhone 的 principal 那两行） */
@Composable
internal fun SheetTitle(title: String, sub: String) {
    Column(Modifier.semantics(mergeDescendants = true) {}, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(title, style = Type.headline, maxLines = 1)
        // 页头多高是定死的：系统的字号调大以后一行写不下时缩小，最小到平常那么大
        val shrink = if (bigText()) TextAutoSize.StepBased(minFontSize = Type.caption.fontSize / textScale(Type.caption), maxFontSize = Type.caption.fontSize) else null
        Text(sub, style = Type.caption, color = palette.secondary, maxLines = 1, overflow = TextOverflow.Ellipsis, autoSize = shrink)
    }
}

/** 一节的标题（读屏当标题念） */
@Composable
fun SectionTitle(text: String, modifier: Modifier = Modifier, style: TextStyle = Type.headline) {
    Text(text, style = style, color = palette.primary, modifier = modifier.semantics { heading() })
}

/**
 * 几种排法里挑第一个放得下的（iPhone 的 ViewThatFits(in: .horizontal)）：照各自最宽要多宽（maxIntrinsicWidth）挑，最后一个总是放得下。
 * 几种都在（只量、只放挑中的那一个），所以里面别放会一直跑的东西
 */
@Composable
fun FirstThatFits(modifier: Modifier = Modifier, vararg choices: @Composable () -> Unit) {
    Layout(
        content = { for (c in choices) Box { c() } },
        modifier = modifier,
    ) { measurables, constraints ->
        val pick = measurables.indices.firstOrNull { i ->
            i == measurables.lastIndex || measurables[i].maxIntrinsicWidth(constraints.maxHeight) <= constraints.maxWidth
        } ?: 0
        val placeable = measurables[pick].measure(constraints.copy(minWidth = 0))
        layout(maxOf(placeable.width, constraints.minWidth), placeable.height) { placeable.place(0, 0) }
    }
}

/**
 * 同 FirstThatFits，只是排到了才组合：后面几种平常用不到、东西又多时用它（折合金额的合计）。外面的不能照内容量它：放在 IntrinsicSize、
 * FirstThatFits 里面会出错
 */
@Composable
fun FirstThatFitsLazily(modifier: Modifier = Modifier, vararg choices: @Composable () -> Unit) {
    SubcomposeLayout(modifier) { constraints ->
        fun choice(i: Int): Measurable = subcompose(i) { Box { choices[i]() } }.first()
        var i = 0
        var pick = choice(0)
        while (i < choices.lastIndex && pick.maxIntrinsicWidth(constraints.maxHeight) > constraints.maxWidth) pick = choice(++i)
        val placeable = pick.measure(constraints.copy(minWidth = 0))
        layout(maxOf(placeable.width, constraints.minWidth), placeable.height) { placeable.place(0, 0) }
    }
}

/** 挑排法时不算它多宽：会自己折行的一句话。算进去的话一整句不折行要那么宽，总是「放不下」 */
@Composable
fun Folding(content: @Composable () -> Unit) = Layout(content, measurePolicy = FoldingPolicy)

private object FoldingPolicy : MeasurePolicy {
    override fun MeasureScope.measure(measurables: List<Measurable>, constraints: Constraints): MeasureResult {
        val all = measurables.map { it.measure(constraints) }
        return layout(all.maxOfOrNull { it.width } ?: 0, all.maxOfOrNull { it.height } ?: 0) { for (p in all) p.place(0, 0) }
    }

    override fun IntrinsicMeasureScope.minIntrinsicWidth(measurables: List<IntrinsicMeasurable>, height: Int): Int = 0

    override fun IntrinsicMeasureScope.maxIntrinsicWidth(measurables: List<IntrinsicMeasurable>, height: Int): Int = 0
}

/** 系统的字号调大了（Android 14 起大的字放大得少一些，照正文下面的小字算） */
@Composable
internal fun bigText(): Boolean = textScale(Type.caption) > 1f

/**
 * 平常最多写 usual 行、写不下就省略的：系统的字号调大以后一行写不了几个字，改成最多 big 行（iPhone 的同名几个）。省略中间的（MiddleEllipsis）
 * 只有一行时才行，所以跟它一起用的 overflow 是 middleCut
 */
@Composable
internal fun lines(usual: Int, big: Int): Int = if (bigText()) big else usual

/** 平常只写一行的（名字、一行说明） */
@Composable
internal fun oneLine(big: Int = 3): Int = lines(1, big)

/** 平常最多两行的（现在怎么样、内容简介） */
@Composable
internal fun twoLines(big: Int = 5): Int = lines(2, big)

/** 字大到一行只有几个字了（iPhone 上是「辅助功能」里的那几档，isAccessibilitySize）：右边的状态、按钮也写到下面 */
@Composable
internal fun fewWords(): Boolean = textScale(Type.caption) >= 1.8f

@Composable
internal fun middleCut(): TextOverflow = if (bigText()) TextOverflow.Ellipsis else TextOverflow.MiddleEllipsis

/**
 * 名字后面跟着几样标签的一行（iPhone 的 TagLine）：平常是一行，标签先占着，名字写不下就省略；系统的字号调大以后一行放不下的换到下一行，
 * 名字不再被标签挤成「工…」。name：里面要让着别的那一样（名字）带上它。外面先问它多高的（IntrinsicSize 的那几行卡片、PaneColumn）别用：
 * FlowRow 照每样最窄能有多窄算，中文是一个字，折成两行也只答一行的高
 */
@Composable
fun TagLine(modifier: Modifier = Modifier, spacing: Dp = 6.dp, content: @Composable (name: Modifier) -> Unit) {
    if (bigText()) {
        FlowRow(
            modifier,
            horizontalArrangement = Arrangement.spacedBy(spacing),
            verticalArrangement = Arrangement.spacedBy(4.dp),
            itemVerticalAlignment = Alignment.CenterVertically,
        ) { content(Modifier) }
    } else {
        Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(spacing)) {
            content(Modifier.weight(1f, fill = false))
        }
    }
}

/**
 * 左边是名字（和标签），右边是一个数、一个标签、一个按钮的一行（iPhone 的 SideOrBelow）：平常照旧一行；系统的字号调大以后一行放不下时，右边的写到
 * 下面，左边的放不下也换行。name：左边那几样里要让着别的那一样带上它（同 TagLine）
 */
@Composable
fun SideOrBelow(
    modifier: Modifier = Modifier,
    spacing: Dp = 8.dp,
    below: Dp = 6.dp,
    left: @Composable (name: Modifier) -> Unit,
    right: @Composable () -> Unit,
) {
    if (bigText()) {
        BelowIfTight(modifier, spacing, below, left = { TagLine(spacing = spacing, content = left) }) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(spacing)) { right() }
        }
    } else {
        Row(modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(spacing)) {
            Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(spacing)) {
                left(Modifier.weight(1f, fill = false))
            }
            right()
        }
    }
}

/**
 * 左右两样（iPhone 的 ViewThatFits）：一行放得下时左边的在左、右边的靠右，放不下时左边的占满一行（可以折行）、右边的在下面。和 FirstThatFits
 * 不同，两样都只组合一份：里面开着的菜单、转着的圈不会有两个
 */
@Composable
internal fun BelowIfTight(modifier: Modifier = Modifier, spacing: Dp, below: Dp, left: @Composable () -> Unit, right: @Composable () -> Unit) {
    val d = LocalDensity.current
    Layout(
        content = {
            Box { left() }
            Box { right() }
        },
        modifier = modifier.fillMaxWidth(),
        measurePolicy = remember(d, spacing, below) { BelowIfTightPolicy(with(d) { spacing.roundToPx() }, with(d) { below.roundToPx() }) },
    )
}

/**
 * BelowIfTight 怎么排。先问它多高的（平板分栏的一格在动画里问断了时那一句：TerminalDeck.kt 的 PaneColumn）也照同样的规矩答：不写的话系统拿
 * measure 去试，试的时候右边的总是占满一行宽，回回答的都是上下排的高
 */
internal class BelowIfTightPolicy(private val spacing: Int, private val below: Int) : MeasurePolicy {
    /** 右边的占掉多宽，连它前面的空；没有东西的不留空 */
    private fun taken(right: Int): Int = if (right > 0) spacing + right else 0

    override fun MeasureScope.measure(measurables: List<Measurable>, constraints: Constraints): MeasureResult {
        val loose = constraints.copy(minWidth = 0, minHeight = 0)
        val r = measurables[1].measure(loose)
        val want = measurables[0].maxIntrinsicWidth(constraints.maxHeight) + taken(r.width)
        val width = if (constraints.hasBoundedWidth) constraints.maxWidth else want
        if (want <= width) {
            val l = measurables[0].measure(Constraints(maxWidth = width - taken(r.width)))
            val h = maxOf(l.height, r.height)
            return layout(width, h) {
                l.placeRelative(0, (h - l.height) / 2)
                r.placeRelative(width - r.width, (h - r.height) / 2)
            }
        }
        val l = measurables[0].measure(loose)
        val v = if (r.height > 0) below else 0
        return layout(width, l.height + v + r.height) {
            l.placeRelative(0, 0)
            r.placeRelative(0, l.height + v)
        }
    }

    override fun IntrinsicMeasureScope.minIntrinsicHeight(measurables: List<IntrinsicMeasurable>, width: Int): Int {
        val rw = minOf(measurables[1].maxIntrinsicWidth(Constraints.Infinity), width)
        val rh = measurables[1].minIntrinsicHeight(rw)
        if (measurables[0].maxIntrinsicWidth(Constraints.Infinity) + taken(rw) <= width) {
            return maxOf(measurables[0].minIntrinsicHeight(width - taken(rw)), rh)
        }
        return measurables[0].minIntrinsicHeight(width) + (if (rh > 0) below else 0) + rh
    }

    override fun IntrinsicMeasureScope.maxIntrinsicHeight(measurables: List<IntrinsicMeasurable>, width: Int): Int = minIntrinsicHeight(measurables, width)
}

/**
 * 一行里并排的几样（左边是名字，右边是几个数）放不放得下（iPhone 的同名一个）：系统的字号调大以后右边的把名字挤成「工…」，这时换一种排法
 * （content(true)：右边的写到名字下面）。照这一块多宽、字大几倍算（fixed 是不跟字号的那几样，text 是平常的字号下字要多宽），不看写了什么，
 * 所以一页里的几行一起换。平常的字号下总是并排，也不多量一遍。要量时里面是另外组合的，外面的不能照内容量它（同 FirstThatFitsLazily）
 */
@Composable
fun RoomFor(fixed: Dp, text: Dp, content: @Composable (tall: Boolean) -> Unit) {
    val big = textScale(Type.caption)
    if (big <= 1f) content(false) else BoxWithConstraints(Modifier.fillMaxWidth()) { content(maxWidth < fixed + text * big) }
}
