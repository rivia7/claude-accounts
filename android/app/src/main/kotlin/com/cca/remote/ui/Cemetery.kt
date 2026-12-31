// 一台电脑上的 Claude 墓碑（iPhone 的 CemeteryView.swift、Mac App 的 CemeteryContent；「账号风控」页切换过来的那一样，说明、切换在 Risk.kt）：Claude 账号一般能用多久。
// 从上往下：夜景（坡是存活率，碑是已封号的，灯是没被封的：CemeteryCard.kt）；分组对比（按套餐、按来源各一张小的，点一组整页只看它）；几格数字；
// 已封号的、在用的、已移出或删除的各一个列表，允许远程管理时套餐、来源在这里标。数字都是电脑上算好的，说法在 Texts.cemetery…，和 iPhone 的一样
package com.cca.remote.ui

import androidx.compose.animation.Crossfade
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.snap
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.IntrinsicSize
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.LazyListState
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.BasicText
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.PageRoute
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.floor
import kotlin.math.max

/** 这一页滚到哪儿、已封号的怎么排、从夜景上点过来的是哪一行。列表里一行是 LazyColumn 的一项，编号就是账号的编号：看不见的也滚得到 */
@Stable
internal class CemeteryPage(val list: LazyListState, private val scope: CoroutineScope, private val half: Int) {
    /** 这一页的几项，照先后（cemeteryItems 每次摆的时候重新记） */
    var keys: List<Any> = emptyList()
    var order by mutableStateOf(HostCemetery.SortOrder.Recent)

    /** 亮着的那一行 */
    var lit by mutableStateOf<String?>(null)
        private set

    /** 滚到这一项：middle 是放在中间（half 是一行的一半多高），不然放在最上面。它前面还有说明、切换那几项：照看得见的那一项排第几来数 */
    private suspend fun scroll(key: Any, middle: Boolean, motion: Boolean) {
        val at = keys.indexOf(key)
        val seen = list.layoutInfo.visibleItemsInfo.firstOrNull { it.key in keys } ?: return
        if (at < 0) return
        val i = seen.index + at - keys.indexOf(seen.key)
        val off = if (middle) half - list.layoutInfo.viewportSize.height / 2 else 0
        if (motion) list.animateScrollToItem(i, off) else list.scrollToItem(i, off)
    }

    /** 滚回夜景 */
    fun top(motion: Boolean) {
        scope.launch { scroll(SCENE, false, motion) }
    }

    /** 滚到列表里的一行，亮一下 */
    fun reveal(id: String, motion: Boolean) {
        lit = id
        scope.launch { scroll(id, true, motion) }
        scope.launch {
            delay(1800)
            if (lit == id) lit = null
        }
    }

    /** 截图用的（TestDriver 的 --es scroll）：compare、tombs、end（最后） */
    suspend fun open(to: String) {
        if (to == "end") list.scrollToItem(list.layoutInfo.totalItemsCount - 1) else scroll("cemetery-$to", false, false)
    }

    companion object {
        /** 夜景那一项的编号 */
        const val SCENE = "cemetery-scene"
    }
}

@Composable
internal fun rememberCemeteryPage(): CemeteryPage {
    val list = rememberLazyListState()
    val scope = rememberCoroutineScope()
    val half = with(LocalDensity.current) { 60.dp.roundToPx() }
    return remember(list, scope, half) { CemeteryPage(list, scope, half) }
}

/** 照电脑给的这一份画（全部的，或者选中的一组的）；在用的用了多久照现在的时间算 */
internal fun cemeteryScene(cm: HostCemetery, now: Double) = CemeteryScene(
    stones = cm.tombs.map { t ->
        CemeteryScene.Stone(t.id, t.name, t.lifespanSecs?.toDouble(), t.cents.toDouble(), t.lifespanSecs?.let { Texts.cemeteryShortSpan(it) } ?: "", t.planTier)
    },
    lanterns = cm.active.mapNotNull { a -> a.bornEpoch?.let { CemeteryScene.Lantern(a.id, a.name, max(now - it, 0.0), gone = false) } } +
        cm.retired.mapNotNull { t -> t.lifespanSecs?.let { CemeteryScene.Lantern(t.id, t.name, it.toDouble(), gone = true) } },
    given = cm.stats.curve.map { CemeteryScene.Drop(it.secs, it.pct) },
    rates = cm.stats.rates,
)

/** tab：「账号风控」推在哪一页里：点一个在用的账号接着往里推；motion：能不能动 */
internal fun LazyListScope.cemeteryItems(
    model: AppModel,
    state: AppState,
    peer: Peer,
    host: HostStatus,
    all: HostCemetery,
    page: CemeteryPage,
    now: Double,
    motion: Boolean,
    tab: AppTab,
) {
    val axis = state.cemeteryAxis
    val group = state.cemeteryGroupID?.let { id -> all.groups(axis).firstOrNull { it.id == id } }
    val cm = group?.let { all.only(it, axis) } ?: all
    val stats = cm.stats
    // 在用的灯飘在哪儿照现在的时间算，一小时挪一次：这一页隔十几秒更新一次，每次都挪的话整张夜景每次都要重摆、重画
    val hour = floor(now / 3600) * 3600
    val whole = cemeteryScene(all, hour)
    val longest = whole.longest
    val markable = all.grouped && state.manageable(peer)
    val keys = ArrayList<Any>()

    fun piece(key: String, top: Dp = 22.dp, type: String? = null, moving: Boolean = false, content: @Composable () -> Unit) {
        keys += key
        pageItem(key, top, type, moving) { content() }
    }

    // 几行放在一张卡片里，一行是一项：头一行、最后一行带圆角；下面可能还有几句小字
    fun <T> rows(items: List<T>, id: (T) -> String, row: @Composable (T) -> Unit) = items.forEachIndexed { i, item ->
        piece(id(item), top = if (i == 0) 10.dp else 0.dp, type = "row") {
            val up = if (i == 0) 14.dp else 0.dp
            val down = if (i == items.lastIndex) 14.dp else 0.dp
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(up, up, down, down)).background(palette.tile)) {
                if (i > 0) RowDivider(56.dp)
                row(item)
            }
        }
    }

    fun foot(key: String, vararg lines: String?) {
        val said = lines.filterNotNull()
        if (said.isEmpty()) return
        piece(key, top = 10.dp) {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) { for (t in said) Text(t, style = Type.caption, color = palette.secondary) }
        }
    }

    val open = { id: String -> model.push(tab, PageRoute.Account(AccountRef(peer.pid, id))) }
    // 点了夜景上的一块碑、一盏灯：在用的去它的账号页，别的滚到列表里它那一行
    val reveal = { id: String -> if (all.active.any { it.id == id }) open(id) else page.reveal(id, motion) }
    // 点一组只看它，再点一次看全部；换了哪一组在最上面看，滚回去
    val pick = { id: String ->
        model.setCemeteryGroup(if (state.cemeteryGroupID == id) null else id)
        page.top(motion)
    }

    piece(CemeteryPage.SCENE, moving = true) {
        LaunchedEffect(Unit) {
            val to = state.cemeteryScroll ?: return@LaunchedEffect
            model.setCemeteryScroll(null)
            delay(300)
            page.open(to)
        }
        Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
            // 换一组：两张叠着淡过去。淡出去的那一张照它自己的那一组画
            Crossfade(group?.let { axis to it.id }, animationSpec = if (motion) tween(350) else snap(), label = "cemetery") { shown ->
                val by = shown?.first ?: axis
                val g = all.groups(by).firstOrNull { it.id == shown?.second }
                val shownCm = g?.let { all.only(it, by) } ?: all
                CemeteryHero(shownCm, if (g == null) whole else cemeteryScene(shownCm, hour), by, g, now, motion, reveal) { model.setCemeteryGroup(null) }
            }
            Text(Texts.cemeteryRateNote, Modifier.keptLayer(), style = Type.caption, color = palette.secondary)
        }
    }
    if (all.grouped) piece("cemetery-compare") { CemeteryCompare(model, all, whole, axis, group, hour, markable, pick) }
    if (stats.bannedAccounts > 0) piece("cemetery-figures") { CemeteryFigures(stats) }

    val tombs = cm.sortedTombs(page.order)
    piece("cemetery-tombs") { CemeteryTombsHead(stats, tombs, whole = group == null, if (markable) cm.teamless else 0, page) }
    if (stats.bannedAccounts > 0) {
        rows(tombs, { it.id }) { CemeteryGoneRow(model, state, peer, it, now, longest, markable, page.lit == it.id) }
        foot(
            "cemetery-tombs-foot",
            Texts.cemeteryRest(stats.bannedAccounts, tombs.size),
            if (tombs.any { it.lifespanSecs != null }) Texts.cemeteryLifeHelp else null,
        )
    }
    if (stats.activeAccounts > 0 && cm.active.isNotEmpty()) {
        piece("cemetery-active") { CemeteryHead("在用（${stats.activeAccounts}）") }
        rows(cm.active, { it.id }) { a ->
            CemeteryActiveRow(model, state, peer, a, host.accounts.firstOrNull { it.id == a.id }, now, longest, markable) { open(a.id) }
        }
        foot("cemetery-active-foot", Texts.cemeteryRest(stats.activeAccounts, cm.active.size))
    }
    if (cm.retired.isNotEmpty()) {
        piece("cemetery-retired") {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                CemeteryHead("已移出或删除（${stats.retiredAccounts}）")
                CemeteryNote(Texts.cemeteryRetiredNote + if (state.manageable(peer)) Texts.cemeteryRetiredMark else "")
            }
        }
        rows(cm.retired, { it.id }) { CemeteryGoneRow(model, state, peer, it, now, longest, markable, page.lit == it.id) }
        foot("cemetery-retired-foot", Texts.cemeteryRest(stats.retiredAccounts, cm.retired.size))
    }
    page.keys = keys
}

// ---- 夜景

@Composable
private fun CemeteryHero(
    cm: HostCemetery,
    scene: CemeteryScene,
    axis: HostCemetery.Axis,
    group: HostCemetery.Group?,
    now: Double,
    motion: Boolean,
    reveal: (String) -> Unit,
    all: () -> Unit,
) {
    val stats = cm.stats
    val text = Texts.cemeteryAccounts(stats)
    val words = CemeteryWords(
        rates = Texts.cemeteryRates(stats), rate = Texts.cemeteryRateLabel, span = Texts.cemeterySpanLabel, stone = Texts.cemeteryStoneLabel,
        lantern = Texts.cemeteryLanternLabel, gone = Texts.cemeteryGoneLabel, spoken = Texts.cemeterySceneLabel(stats),
    )
    CemeteryCard(
        scene, words, motion,
        point = { pointed(cm, scene, it, now) },
        open = { f ->
            when (f) {
                is CemeteryLayout.Focus.Stone -> reveal(f.id)
                is CemeteryLayout.Focus.Lantern -> reveal(f.id)
                is CemeteryLayout.Focus.Ground -> {}
            }
        },
        modifier = Modifier.clip(RoundedCornerShape(18.dp)),
    ) {
        Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                if (group != null) CemeteryGroupChip(axis, group, all)
                CemeteryHeadline(if (group == null || stats.totalAccounts > 0) text.first else Texts.cemeteryGroupCounts(stats), Type.title3, Color.White, Modifier.weight(1f, fill = false))
            }
            if (group == null) CemeteryHeadline(text.second, Type.footnote, Color.White.copy(alpha = 0.7f))
        }
    }
}

/** 夜景左上角的一行字：放不下就缩到七成为止。读屏的那一整句在图上（CemeteryWords.spoken），这里不再念 */
@Composable
private fun CemeteryHeadline(text: String, style: TextStyle, color: Color, modifier: Modifier = Modifier) = BasicText(
    text,
    modifier.clearAndSetSemantics {},
    style = style.copy(color = color, fontFeatureSettings = Type.digits),
    maxLines = 1,
    autoSize = TextAutoSize.StepBased(minFontSize = style.fontSize * 0.7f, maxFontSize = style.fontSize),
)

/** 只看着哪一组；点了回到全部账号 */
@Composable
private fun CemeteryGroupChip(axis: HostCemetery.Axis, g: HostCemetery.Group, all: () -> Unit) {
    val dim = Color.White.copy(alpha = 0.7f)
    Row(
        Modifier.clip(CircleShape).background(Color.White.copy(alpha = 0.16f)).clickable(role = Role.Button, onClick = all)
            .clearAndSetSemantics { contentDescription = Texts.cemeteryAll }
            .padding(horizontal = 10.dp, vertical = 5.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(5.dp),
    ) {
        CemeteryGroupMark(axis, g.id, 11.dp, tint = dim)
        Text(g.label, style = Type.subheadline.copy(fontWeight = FontWeight.SemiBold), color = Color.White, maxLines = 1)
        GlyphIcon(Glyph.Cross, tint = dim, size = 11.dp)
    }
}

/** 夜景上点着的那一样说什么：名字、下面几行 */
private fun pointed(cm: HostCemetery, scene: CemeteryScene, f: CemeteryLayout.Focus, now: Double): Pair<String, List<String>>? {
    fun of(id: String): Pair<String, List<String>>? {
        (cm.tombs + cm.retired).firstOrNull { it.id == id }?.let { return it.name to Texts.cemeteryPointed(it) + Texts.cemeteryTapAgain }
        return cm.active.firstOrNull { it.id == id }?.let { it.name to Texts.cemeteryPointed(it, now) + Texts.cemeteryTapAgain }
    }
    return when (f) {
        is CemeteryLayout.Focus.Stone -> of(f.id)
        is CemeteryLayout.Focus.Lantern -> of(f.id)
        is CemeteryLayout.Focus.Ground -> Texts.cemeteryReading(f.secs, scene.pct(f.secs)).let { (span, pct) -> pct to listOf(span) }
    }
}

// ---- 分组对比

/** 一组的记号：套餐是档位的小徽记，来源是一个图标；没标记的是问号 */
@Composable
private fun CemeteryGroupMark(axis: HostCemetery.Axis, id: String, size: Dp, tint: Color = palette.secondary) {
    val tier = if (axis == HostCemetery.Axis.Plan) mapOf("pro" to "standard", "max" to "advanced", "ultra" to "premium")[id] else null
    if (tier != null) {
        TierMark(tier, size)
        return
    }
    val glyph = when (id) {
        "own" -> Glyph.Leaf
        "bought" -> Glyph.Cart
        HostCemetery.unmarked -> Glyph.QuestionCircle
        else -> Glyph.Ellipsis
    }
    GlyphIcon(glyph, tint = tint, size = size * 1.2f)
}

/** 对比用的小图多高（dp） */
private const val HILL = 84f

/** 分组对比的几张小卡片：一张至少这么宽（再窄的话小图下面那四个百分数挤在一起；字调大以后要宽些：cemeteryColumns）、隔多远（dp） */
private const val CARD = 230f
private const val CARD_GAP = 12f

/** 卡片里至少这么宽（dp），几个在用、几个已封号才和名字写在一行，下面两样也排一行：两张一排时都竖着排，不会一张一个样 */
private const val CARD_WIDE = 300

/** n 张卡片一行放几张：放得下几张就几张，每行都排得满（三张在只放得下两张的地方一行一张，不空出一格；iPhone 的 EvenGrid） */
internal fun cemeteryColumns(width: Float, n: Int, big: Float = 1f): Int {
    val card = CARD + 100 * (big - 1)
    val fit = ((width + CARD_GAP) / (card + CARD_GAP)).toInt().coerceIn(1, max(n, 1))
    return (fit downTo 1).first { n % it == 0 }
}

/**
 * 按套餐、按来源各分几组，一组一张小的夜景，横轴和碑的大小是同一个标准（whole，全部账号的那一张）；点一组，整页只看它。没标记的不占一格：
 * 下面说一句还有几个，点了只看它们。now：照哪一刻画（一小时换一次）
 */
@Composable
private fun CemeteryCompare(
    model: AppModel,
    all: HostCemetery,
    whole: CemeteryScene,
    axis: HostCemetery.Axis,
    group: HostCemetery.Group?,
    now: Double,
    markable: Boolean,
    pick: (String) -> Unit,
) {
    val none = HostCemetery.unmarked
    val groups = all.groups(axis)
    val unmarked = groups.firstOrNull { it.id == none }?.stats?.totalAccounts ?: 0
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        CemeteryHead(Texts.cemeteryCompare) {
            SegmentedChoice(HostCemetery.Axis.entries.map { it to Texts.cemeteryAxisLabel(it) }, axis, Texts.cemeteryCompare) { model.setCemeteryAxis(it) }
        }
        if (axis == HostCemetery.Axis.Source && unmarked == all.stats.totalAccounts) {
            CemeteryNote(Texts.cemeteryNoSource(markable))
            return@Column
        }
        val cards = groups.filter { it.id != none }
        BoxWithConstraints(Modifier.fillMaxWidth()) {
            val n = cemeteryColumns(maxWidth.value, cards.size, textScale(Type.caption))
            val cell = (maxWidth.value - CARD_GAP * (n - 1)) / n
            Column(verticalArrangement = Arrangement.spacedBy(CARD_GAP.dp)) {
                for (row in cards.chunked(n)) {
                    Row(Modifier.fillMaxWidth().height(IntrinsicSize.Min), horizontalArrangement = Arrangement.spacedBy(CARD_GAP.dp)) {
                        for (g in row) CemeteryGroupCard(axis, g, all, whole, cell, now, on = group?.id == g.id) { pick(g.id) }
                    }
                }
            }
        }
        if (unmarked > 0) {
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                CemeteryNote(Texts.cemeteryUnmarked(axis, unmarked))
                Text(
                    if (group?.id == none) Texts.cemeteryAll else Texts.cemeteryOnlyUnmarked,
                    style = Type.callout,
                    color = palette.accent,
                    modifier = Modifier.clickable(role = Role.Button) { pick(none) },
                )
            }
        }
    }
}

/** 一组的一张小卡片；cell：这一格多宽（dp）；whole：全部账号的，横轴和碑的大小照它 */
@Composable
private fun RowScope.CemeteryGroupCard(
    axis: HostCemetery.Axis,
    group: HostCemetery.Group,
    all: HostCemetery,
    whole: CemeteryScene,
    cell: Float,
    now: Double,
    on: Boolean,
    pick: () -> Unit,
) {
    val p = palette
    val s = group.stats
    val empty = s.totalAccounts == 0
    val shape = RoundedCornerShape(14.dp)
    val hill = remember(all, group, axis, cell, now) {
        CemeteryLayout(cemeteryScene(all.only(group, axis), now), Size(cell - 24, HILL), mini = true, longest = whole.longest, most = whole.most)
    }
    Box(
        Modifier.weight(1f).fillMaxHeight().clip(shape).background(p.tile)
            .then(if (on) Modifier.border(2.dp, p.accent, shape) else Modifier)
            .semantics {
                contentDescription = group.label + "，" + Texts.cemeteryGroupLabel(s)
                selected = on
            }
            .clickable(enabled = !empty, role = Role.Button, onClick = pick),
    ) {
        Column(Modifier.fillMaxWidth().clearAndSetSemantics {}.padding(12.dp), verticalArrangement = Arrangement.spacedBy(9.dp)) {
            FirstThatFits(
                Modifier.fillMaxWidth(),
                {
                    Row(Modifier.widthIn(min = CARD_WIDE.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        CemeteryGroupName(axis, group)
                        Spacer(Modifier.weight(1f))
                        CemeteryCounts(s)
                    }
                },
                {
                    Column(verticalArrangement = Arrangement.spacedBy(5.dp)) {
                        CemeteryGroupName(axis, group)
                        CemeteryCounts(s)
                    }
                },
            )
            CemeteryMini(hill, Modifier.fillMaxWidth().height(HILL.dp).clip(RoundedCornerShape(10.dp)).alpha(if (empty) 0.45f else 1f))
            CemeteryRates(s, hill)
            CemeteryFacts(s)
        }
    }
}

@Composable
private fun CemeteryGroupName(axis: HostCemetery.Axis, g: HostCemetery.Group) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        CemeteryGroupMark(axis, g.id, 12.dp)
        Text(g.label, style = Type.headline, color = palette.primary, maxLines = oneLine())
    }
}

@Composable
private fun CemeteryCounts(s: HostCemetery.Stats) =
    Text(Texts.cemeteryGroupCounts(s), style = Type.caption.copy(fontFeatureSettings = Type.digits), color = palette.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)

/** 四处的存活率，写在小图上那四个点的下面 */
@Composable
private fun CemeteryRates(s: HostCemetery.Stats, hill: CemeteryLayout) {
    val small = hill.zone < 48
    Box(Modifier.fillMaxWidth().height(32.dp)) {
        CemeteryScene.marks.zip(Texts.cemeteryRates(s)).forEach { (secs, said) ->
            Column(Modifier.centered(hill.x(secs), 0f), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(2.dp)) {
                FixedText(said.second, if (small) 10f else 13f, palette.primary, weight = FontWeight.SemiBold)
                FixedText(said.first, if (small) 9f else 10f, palette.secondary)
            }
        }
    }
}

/** 被封前用了多久、平均花了多少：放得下就排一行 */
@Composable
private fun CemeteryFacts(s: HostCemetery.Stats) {
    if (s.bannedAccounts == 0) {
        if (s.totalAccounts > 0) Text(Texts.cemeteryNoneBanned, style = Type.caption, color = palette.secondary)
        return
    }
    val facts = Texts.cemeteryGroupFacts(s)
    FirstThatFits(
        Modifier.fillMaxWidth(),
        {
            Row(Modifier.widthIn(min = CARD_WIDE.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                facts.forEachIndexed { i, f ->
                    if (i > 0) Spacer(Modifier.weight(1f))
                    CemeteryFact(f)
                }
            }
        },
        { Column(verticalArrangement = Arrangement.spacedBy(4.dp)) { for (f in facts) CemeteryFact(f) } },
    )
}

@Composable
private fun CemeteryFact(f: Pair<String, String>) {
    val p = palette
    Text(
        buildAnnotatedString {
            withStyle(SpanStyle(color = p.secondary)) { append(f.first + " ") }
            withStyle(SpanStyle(fontWeight = FontWeight.SemiBold, fontFeatureSettings = Type.digits)) { append(f.second) }
        },
        style = Type.caption, color = p.primary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis,
    )
}

// ---- 几格数字

/** 有账号被封了才有：「48 小时内被封」和「封号前的折合金额」 */
@Composable
private fun CemeteryFigures(s: HostCemetery.Stats) {
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        CemeteryTile("48 小时内被封", Glyph.Bolt, Texts.cemeteryEarly(s))
        Texts.cemeteryCost(s)?.let { CemeteryTile("封号前的折合金额", Glyph.Dollar, it) }
    }
}

/** 一格：标题、大字一行、小字一行 */
@Composable
private fun CemeteryTile(title: String, glyph: Glyph, text: Pair<String, String>) {
    val p = palette
    Column(
        Modifier.fillMaxWidth().tile(p.tile).padding(14.dp).semantics(mergeDescendants = true) {},
        verticalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            GlyphIcon(glyph, tint = p.secondary, size = 14.dp)
            Text(title, style = Type.caption.copy(fontWeight = FontWeight.Medium), color = p.secondary)
        }
        Text(text.first, style = Type.title3.copy(fontFeatureSettings = Type.digits), color = p.primary)
        Text(text.second, style = Type.caption.copy(fontFeatureSettings = Type.digits), color = p.secondary)
    }
}

// ---- 列表

@Composable
private fun CemeteryNote(text: String) = Text(text, style = Type.callout, color = palette.secondary)

/** 一节的标题，右边可能有排序、切换 */
@Composable
private fun CemeteryHead(title: String, action: @Composable () -> Unit = {}) {
    SideOrBelow(below = 10.dp, left = { name -> Text(title, style = Type.title3, color = palette.primary, modifier = name.semantics { heading() }) }, right = action)
}

/** 「已封号」：能换先后，没有时说怎么记；whole：是全部账号的，不是选中的一组的；teamless：几个要选属于哪个 Team */
@Composable
private fun CemeteryTombsHead(s: HostCemetery.Stats, tombs: List<HostCemetery.TombItem>, whole: Boolean, teamless: Int, page: CemeteryPage) {
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        CemeteryHead(if (s.bannedAccounts == 0) "已封号" else "已封号（${s.bannedAccounts}）") {
            if (tombs.size > 1) CemeteryOrderMenu(page.order) { page.order = it }
        }
        if (s.bannedAccounts == 0) CemeteryNote(if (whole) Texts.cemeteryNoBans else Texts.cemeteryNoBansHere)
        else if (tombs.any { it.protected }) CemeteryNote(Texts.cemeteryBannedNote)
        if (teamless > 0) CemeteryNote(Texts.cemeteryTeamless(teamless))
    }
}

/** 菜单里的一项，选着的前面打勾 */
@Composable
private fun CheckedItem(text: String, on: Boolean, pick: () -> Unit) = DropdownMenuItem(
    text = { Text(text, style = Type.callout) },
    onClick = pick,
    leadingIcon = { Box(Modifier.size(18.dp)) { if (on) GlyphIcon(Glyph.Check, tint = palette.accent, size = 18.dp) } },
    modifier = Modifier.semantics { selected = on },
)

@Composable
private fun CemeteryOrderMenu(order: HostCemetery.SortOrder, onOrder: (HostCemetery.SortOrder) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        FilterChipLabel(Texts.cemeterySortLabel(order), modifier = Modifier.clickable(role = Role.Button) { open = true })
        DropdownMenu(open, onDismissRequest = { open = false }) {
            for (o in HostCemetery.SortOrder.entries) {
                CheckedItem(Texts.cemeterySortLabel(o), o == order) {
                    open = false
                    onOrder(o)
                }
            }
        }
    }
}

/**
 * 不在用了的一个账号：叫什么、什么套餐、哪来的、花了多少、用了多久、为什么；允许远程管理时，在那台电脑上标记的封号能撤销（「⋯」里），已移出或删除的
 * 能补标记。lit：从夜景上点过来的，亮一下
 */
@Composable
private fun CemeteryGoneRow(model: AppModel, state: AppState, peer: Peer, item: HostCemetery.TombItem, now: Double, longest: Double, markable: Boolean, lit: Boolean) {
    val p = palette
    val banned = item.status == "banned"
    val able = state.manageable(peer)
    val free = state.manageBlocked(peer) == null
    var marking by remember(item.id) { mutableStateOf(false) }
    val glow by animateFloatAsState(if (lit) 0.16f else 0f, if (lit) snap() else tween(500), label = "lit")
    Column(
        Modifier.fillMaxWidth().background(p.accent.copy(alpha = glow)).padding(horizontal = 14.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(9.dp),
    ) {
        CemeteryRowTop(
            item.name, item.cents, item.requests,
            icon = { CemeteryRowIcon(if (banned) CemeteryPainter.Glyph.Stone else CemeteryPainter.Glyph.Gone, item.planTier) },
            marks = { CemeteryMarks(model, state, peer, Marked(item), now, markable) },
        ) {
            item.tombstoneID?.takeIf { able }?.let { tomb -> CemeteryMore(free) { model.manage(ManageOp.RiskUnbanTomb("claude", tomb), peer) } }
        }
        CemeteryLife(item.lifespanSecs, longest, if (banned) p.red else p.secondary)
        Text(Texts.cemeteryGone(item, now), style = Type.caption.copy(fontFeatureSettings = Type.digits), color = p.secondary)
        if (item.protected || (able && !banned)) {
            SideOrBelow(left = { if (item.protected) Tag("30 天保护期内", color = p.orange) }) {
                if (able && !banned) SmallButton("标记为已封号…", onClick = { marking = true }, enabled = free)
            }
        }
    }
    if (marking) {
        BanConfirmDialog(
            text = Texts.cemeteryMarkAsk(item, now),
            onConfirm = {
                marking = false
                model.manage(ManageOp.RiskBan(item.id), peer)
            },
            onCancel = { marking = false },
        )
    }
}

/** 「⋯」：撤销在那台电脑上标记的封号 */
@Composable
private fun CemeteryMore(enabled: Boolean, undo: () -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        Box(
            Modifier.size(24.dp).clip(CircleShape).clickable(enabled, role = Role.Button) { open = true }.semantics { contentDescription = "更多" },
            contentAlignment = Alignment.Center,
        ) { GlyphIcon(Glyph.Dots, tint = if (enabled) palette.secondary else palette.tertiary, size = 18.dp) }
        DropdownMenu(open, onDismissRequest = { open = false }) {
            DropdownMenuItem(
                text = { Text("撤销封号标记", style = Type.callout) },
                onClick = {
                    open = false
                    undo()
                },
                leadingIcon = { GlyphIcon(Glyph.Undo, size = 18.dp) },
            )
        }
    }
}

/** 在用的一个账号：点了去它的账号页 */
@Composable
private fun CemeteryActiveRow(
    model: AppModel,
    state: AppState,
    peer: Peer,
    item: HostCemetery.ActiveAccount,
    account: AccountStatus?,
    now: Double,
    longest: Double,
    markable: Boolean,
    open: () -> Unit,
) {
    val p = palette
    Column(
        Modifier.fillMaxWidth().clickable(role = Role.Button, onClickLabel = "打开账号", onClick = open).padding(horizontal = 14.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(9.dp),
    ) {
        CemeteryRowTop(
            item.name, item.cents, item.requests,
            icon = { if (account != null) AccountAvatar(account, 32.dp) else Box(Modifier.size(32.dp).background(p.chip, CircleShape)) },
            marks = { CemeteryMarks(model, state, peer, Marked(item), now, markable) },
        ) {
            Box(Modifier.size(24.dp), contentAlignment = Alignment.Center) { GlyphIcon(Glyph.Chevron, tint = p.tertiary, size = 14.dp) }
        }
        CemeteryLife(item.bornEpoch?.let { max(now - it, 0.0).toInt() }, longest, p.green)
        Text(Texts.cemeteryActive(item, now), style = Type.caption.copy(fontFeatureSettings = Type.digits), color = p.secondary)
    }
}

/** 一行最前面的小图：夜色的底上一块碑、一盏灭了的灯 */
@Composable
private fun CemeteryRowIcon(kind: CemeteryPainter.Glyph, tier: String) {
    val stone = kind == CemeteryPainter.Glyph.Stone
    Box(
        Modifier.size(32.dp).clip(RoundedCornerShape(8.dp)).background(Brush.verticalGradient(listOf(hexColor(0x141D49), hexColor(0x3B336F)))),
        contentAlignment = Alignment.Center,
    ) { CemeteryGlyph(kind, if (stone) 25f else 21f, Modifier.offset(y = (if (stone) 2.5f else 0f).dp), tier) }
}

/**
 * 一行的上半：图标；名字，下面是套餐、来源、属于哪个 Team（一行排不下的换行）；花了多少；最右边的「⋯」、箭头。系统的字号调大以后，花了多少写到
 * 名字下面
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun CemeteryRowTop(
    name: String,
    cents: Int,
    requests: Int,
    icon: @Composable () -> Unit,
    marks: @Composable () -> Unit,
    last: @Composable () -> Unit,
) = RoomFor(80.dp, 200.dp) { tall ->
    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        icon()
        Column(Modifier.weight(1f).padding(start = 4.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(name, style = Type.callout.copy(fontWeight = FontWeight.SemiBold), color = palette.primary, maxLines = oneLine(), overflow = middleCut())
            FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) { marks() }
            if (tall) CemeteryAmount(cents, requests, below = true)
        }
        if (!tall) CemeteryAmount(cents, requests)
        last()
    }
}

/** 用了多久：几天，右边一条分五格的（48 小时内、2～7 天、7～14 天、14～30 天、30 天以上，和夜景的横轴一样），走到哪儿填到哪儿 */
@Composable
private fun CemeteryLife(secs: Int?, longest: Double, color: Color) {
    val p = palette
    val track = p.track
    Row(
        Modifier.fillMaxWidth().clearAndSetSemantics { contentDescription = secs?.let { "用了 " + Texts.cemeteryShortSpan(it) } ?: Texts.cemeteryNoUse },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Text(
            secs?.let { Texts.cemeteryShortSpan(it) } ?: "—",
            style = Type.callout.copy(fontWeight = FontWeight.SemiBold, fontFeatureSettings = Type.digits),
            color = if (secs == null) p.secondary else p.primary,
            maxLines = 1,
            modifier = Modifier.widthIn(min = 58.dp * textScale(Type.callout)),
        )
        Canvas(Modifier.weight(1f).height(6.dp)) {
            val gap = 3.dp.toPx()
            val w = (size.width - gap * 4) / 5
            val r = CornerRadius(size.height / 2)
            for (i in 0 until 5) {
                val at = Offset(i * (w + gap), 0f)
                drawRoundRect(track, at, Size(w, size.height), r)
                val part = secs?.let { CemeteryScene.part(it.toDouble(), i, longest).toFloat() } ?: 0f
                if (part > 0) drawRoundRect(color.copy(alpha = 0.85f), at, Size(max(w * part, 5.dp.toPx()), size.height), r)
            }
        }
    }
}

/** 花了多少、几次请求；没有用量记录的不写。below：写在名字下面（靠左） */
@Composable
private fun CemeteryAmount(cents: Int, requests: Int, below: Boolean = false) {
    if (requests == 0) return
    Column(horizontalAlignment = if (below) Alignment.Start else Alignment.End, verticalArrangement = Arrangement.spacedBy(3.dp)) {
        Text(Texts.money(cents.toLong()), style = Type.callout.copy(fontWeight = FontWeight.SemiBold, fontFeatureSettings = Type.digits), color = palette.primary, maxLines = 1)
        Text("${Texts.grouped(requests.toLong())} 次请求", style = Type.caption2.copy(fontFeatureSettings = Type.digits), color = palette.secondary, maxLines = 1)
    }
}

// ---- 标记套餐、来源、属于哪个 Team

/**
 * 一个账号的套餐和来源（在用的、不在用了的都是这几项）；planMarkable：套餐能标（在用的，套餐照官方的账号信息，看不出来的才能标）；
 * team：电脑上的 cca 说不准来自哪个 Team 的才有
 */
private class Marked(
    val id: String,
    val plan: String,
    val tier: String,
    val planGroup: String,
    val planMarked: Boolean,
    val planMarkable: Boolean,
    val source: String,
    val team: HostCemetery.TeamPick? = null,
) {
    constructor(t: HostCemetery.TombItem) : this(t.id, t.plan, t.planTier, t.planGroup, t.planMarked, true, t.source, t.team)
    constructor(a: HostCemetery.ActiveAccount) : this(a.id, a.plan, a.planTier, a.planGroup, a.planMarked, a.planMarkable, a.source)
}

/** 能标的点了选；标不了的（在用的、套餐看得出来的，只看的手机）是普通的徽章 */
@Composable
private fun CemeteryMarks(model: AppModel, state: AppState, peer: Peer, a: Marked, now: Double, markable: Boolean) {
    if (markable && a.planMarkable) {
        CemeteryMarkMenu(model, state, peer, a.id, HostCemetery.MarkItem.Plan, a.planGroup, a.plan, a.planMarked, now)
    } else if (a.plan.isNotEmpty()) {
        PlanBadge(a.plan, a.tier)
    }
    val from = Texts.cemeterySourceName(a.source)
    if (markable) {
        CemeteryMarkMenu(model, state, peer, a.id, HostCemetery.MarkItem.Source, a.source, from, a.source != HostCemetery.unmarked, now)
    } else if (from.isNotEmpty()) {
        CemeteryChip(HostCemetery.MarkItem.Source, a.source, from)
    }
    if (markable && a.team != null) {
        val set = a.team == HostCemetery.TeamPick.This
        CemeteryMarkMenu(model, state, peer, a.id, HostCemetery.MarkItem.Team, if (set) a.team.raw else "", null, set, now)
    }
}

/**
 * 标一项的菜单：标过的、看得出来的写着是什么，别的是虚线框的「标记套餐」「标记来源」「属于哪个 Team」；text：官方的账号信息里看得出来的写法（Max 5x），
 * null 照选的那一样叫什么写；marked：是人标的，能清掉
 */
@Composable
private fun CemeteryMarkMenu(
    model: AppModel,
    state: AppState,
    peer: Peer,
    account: String,
    item: HostCemetery.MarkItem,
    value: String,
    text: String?,
    marked: Boolean,
    now: Double,
) {
    // 刚标的、排着队的先照选的显示
    val mine = state.cemeteryMarked(peer, account, item, now)
    val id = mine ?: value
    val team = state.status(peer)?.team?.name?.ifEmpty { null } ?: peer.team.orEmpty()
    val shown = text?.takeIf { mine == null } ?: if (id in item.choices) Texts.cemeteryMarkName(item, id, team) else ""
    val clearable = mine?.isNotEmpty() ?: marked
    val ask = Texts.cemeteryMarkLabel(item)
    var open by remember(account, item) { mutableStateOf(false) }
    fun mark(v: String) {
        open = false
        if (v != id || !clearable) model.markCemetery(account, item, v, peer)
    }
    Box {
        CemeteryChip(
            item, id, shown.ifEmpty { ask }, empty = shown.isEmpty(), menu = true,
            modifier = Modifier.clip(pillShape()).clickable(state.canMark(peer), role = Role.Button) { open = true }
                .semantics { contentDescription = if (shown.isEmpty()) ask else "$ask，现在是$shown" },
        )
        DropdownMenu(open, onDismissRequest = { open = false }) {
            for (c in item.choices) CheckedItem(Texts.cemeteryMarkName(item, c, team), c == id) { mark(c) }
            if (clearable) {
                HorizontalDivider(thickness = 0.5.dp, color = palette.hairline)
                DropdownMenuItem(
                    text = { Text(Texts.cemeteryClearMark, style = Type.callout, color = palette.red) },
                    onClick = { mark("") },
                    leadingIcon = { Spacer(Modifier.size(18.dp)) },
                )
            }
        }
    }
}

/** 和 PlanBadge 一样的小胶囊；能点开的右边一个小箭头，还没标的是虚线框 */
@Composable
private fun CemeteryChip(item: HostCemetery.MarkItem, id: String, text: String, modifier: Modifier = Modifier, empty: Boolean = false, menu: Boolean = false) {
    val p = palette
    val round = 11.dp * textScale(Type.caption)
    Row(
        modifier.then(
            if (!empty) Modifier.background(p.chip, pillShape()) else Modifier.drawBehind {
                val w = 0.8.dp.toPx()
                val dash = PathEffect.dashPathEffect(floatArrayOf(3.dp.toPx(), 2.dp.toPx()))
                drawRoundRect(
                    p.secondary.copy(alpha = 0.55f), Offset(w / 2, w / 2), Size(size.width - w, size.height - w),
                    CornerRadius(minOf((size.height - w) / 2, round.toPx())),
                    style = Stroke(w, pathEffect = dash),
                )
            },
        ).heightIn(min = 18.dp).padding(horizontal = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        if (!empty) {
            when (item) {
                HostCemetery.MarkItem.Plan -> CemeteryGroupMark(HostCemetery.Axis.Plan, id, 9.dp)
                HostCemetery.MarkItem.Source -> CemeteryGroupMark(HostCemetery.Axis.Source, id, 9.dp)
                HostCemetery.MarkItem.Team -> GlyphIcon(Glyph.People, tint = p.secondary, size = 13.dp)
            }
        }
        // 一个就比整行宽的（名字很长的 Team）省略，箭头留着
        Text(
            text, Modifier.weight(1f, fill = false), style = Type.caption.copy(fontWeight = FontWeight.Medium), color = p.secondary, maxLines = oneLine(2),
            overflow = TextOverflow.Ellipsis,
        )
        if (menu) GlyphIcon(Glyph.Down, tint = p.tertiary, size = 9.dp)
    }
}
