// 账号的几页和会话列表共用的骨架（iPhone 的 PageToolbar、各页的 ScrollView）：底下五个位置的一页是大标题，左上角是这一页的图标（和 Mac App
// 侧栏里的一样），右上角是这一页自己的按钮、配对、设置；推进去的一页（账号页、会话与评审）左上角是返回。都能下拉刷新（再查一次）。内容是一列，
// 宽屏时居中、最宽照版心（`PageColumn`：640，含两边的页边，iPhone 的 pageColumn）。还有几页共用的小东西：一台电脑的标题行、一块带图标的说明、两三种排法里挑放得下的那一种
package com.cca.remote.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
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
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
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
    Row(
        modifier.semantics(mergeDescendants = true) { heading() },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        GlyphIcon(Glyph.Computer, tint = palette.secondary, size = 18.dp)
        Text(
            p.name,
            style = Type.subheadline.copy(fontWeight = FontWeight.SemiBold),
            color = palette.primary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f, fill = false),
        )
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
