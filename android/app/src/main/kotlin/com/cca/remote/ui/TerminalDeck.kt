package com.cca.remote.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.animateColorAsState
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.consumeWindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawing
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.VerticalDivider
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.SideEffect
import androidx.compose.runtime.Stable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.layout.LayoutCoordinates
import androidx.compose.ui.layout.layoutId
import androidx.compose.ui.layout.onGloballyPositioned
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.IntSize
import androidx.compose.ui.unit.coerceIn
import androidx.compose.ui.unit.dp
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.Appearance
import com.cca.remote.model.TermUi
import com.cca.remote.model.TerminalSession
import kotlin.math.roundToInt

// 平板的分栏（够宽时，AppState.wide；iPad 的 TerminalDeck.swift）：「远程会话」一页左边是会话列表（和手机上同一页），右边同时显示几个终端
// （1、2、4 格，右上角选；Mac App 是一次显示一个，平板的屏幕放得下几个）。从别的页接入的终端也放到这里（和 Mac App 一样，终端都在
// 「远程会话」页里）。接着的就是这几格：点一格就在它里面打字（四周一圈强调色的那一格）；格子不够时新开的换掉正在用的那一格，换下来的、
// 菜单里断开的、格子改少了放不下的断开，换到别的页时都断开（AppState.terminals）。按住一格的标题栏拖到另一格上，两格对调位置（每一格的
// 菜单里也能往前、往后挪一格：AppModel.swapTerminals；Mac App 是在页顶那一排里拖着换位置）。
// 全屏显示（AppState.terminalFullScreen：右上角的按钮、每一格的菜单、接着键盘时的快捷键）：左边的会话列表、旁边那一排页、上面那一栏、
// 系统的状态栏和导航栏都收起来（iPad 留着状态栏：收起来以后顶上让出的反而更高；Android 收起来就是铺满），几格照样摆、铺满屏幕；
// 右上角那一格的标题栏最右边是「退出全屏」

/**
 * 分栏时的「远程会话」：左边一栏是会话列表，右边是终端的格子（TerminalDeck）。左边那一栏可以收起来（格子上面最左边的按钮），终端更宽；
 * 全屏时收起来（退出全屏后照原来的）。左边一栏宽是窗口的 32%，320～400（iPad 的 NavigationSplitView 是 320～460，平常 400）
 */
@Composable
fun SessionsSplit(model: AppModel, state: AppState, openSettings: () -> Unit) {
    val full = state.terminalFullScreenShown
    var listShown by rememberSaveable { mutableStateOf(true) }
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val listWidth = (maxWidth * 0.32f).coerceIn(320.dp, 400.dp)
        val listVisible = !full && listShown
        // 收起、打开会话列表（全屏时也收起来）：终端那一栏一下子换成新的宽度，列表盖在上面滑出去、滑进来，几格的框跟着动画挪（Motion.kt）
        SlideAway(
            listVisible,
            BarSide.Start,
            Modifier.fillMaxSize(),
            bar = {
                Row(Modifier.fillMaxHeight()) {
                    // 这一栏不挨着右边的屏幕边：右边的系统栏、挖孔归终端那一栏让开
                    Box(Modifier.width(listWidth).fillMaxHeight().consumeWindowInsets(WindowInsets.safeDrawing.only(WindowInsetsSides.End))) {
                        Sessions(model, state, openSettings)
                    }
                    VerticalDivider(thickness = 0.5.dp, color = palette.hairline)
                }
            },
        ) {
            // 左边有会话列表时终端那一栏不挨着左边的屏幕边
            // （照系统栏在的时候让：退出全屏时状态栏、导航栏还在动画里出来，终端不跟着一帧一帧变）
            val side = if (listVisible) Modifier.consumeWindowInsets(termInsets(false).only(WindowInsetsSides.Start)) else Modifier
            TerminalDeck(model, state, listShown, onList = { listShown = !listShown }, Modifier.fillMaxSize().then(side))
        }
    }
}

/**
 * 右边的格子：一个整块；两个左右并排（竖着的窄长条时上下）；三个是左边一个、右边上下两个（竖着时上面两个、下面一个通栏）；四个是二乘二。
 * 上面一栏：收起 / 显示会话列表、「终端」、最多同时显示几个、全屏显示。没有显示着的终端时说点左边的会话接入。正在用的那一格能打字、
 * 接着键盘时下面是按键条（和整页的终端一样）
 */
@Composable
private fun TerminalDeck(model: AppModel, state: AppState, listShown: Boolean, onList: () -> Unit, modifier: Modifier) {
    val full = state.terminalFullScreenShown
    val terms = state.terminals
    // 各格的画面：按键条接正在用的那一格的
    val views = remember { mutableStateMapOf<TerminalSession, TermView>() }
    // 按住一格的标题栏拖着换位置
    val drag = remember { DeckDrag() }
    drag.density = LocalDensity.current.density
    // 头一次摆出来时就在的几格（换到这一页、变宽时放进来的）不淡入，之后放进来的淡入（在这里算：几格是在量大小时才排的，
    // 那时候这一次的 SideEffect 已经记下它们了）
    val seen = remember { HashSet<TerminalSession>(terms) }
    val fresh = terms.filterTo(HashSet()) { it !in seen }
    SideEffect { seen.addAll(terms) }
    // 换布局（几格、先后、全屏、会话列表）时几格的框跟着动画挪（Motion.kt 的 glide）；键盘弹出、转屏一下子换过去
    val layout = Triple(terms, full, listShown)
    BackHandler(full) { model.setTerminalFullScreen(false) }
    // 几格之间、四周是终端的黑底，全屏和平时一样（照 iPad、Mac App：终端那一块不留浅色的边，全屏只是把周围的收起来）。平时上面一栏和它上面的
    // 状态栏照常是这一页的底色，黑底从上面一栏的下沿铺到屏幕边：左右、下面的窗口边距（导航栏、挖孔、键盘）在黑底里面让，上面一栏另外让左右的；
    // 全屏时整块变黑，跟着动画变过去，上面一栏滑上去、淡掉
    val bg by animateColorAsState(if (full) Color.Black else palette.page, snappy(), label = "deck")
    val insets = termInsets(full)
    SlideAway(
        !full,
        BarSide.Top,
        modifier.drawBehind { drawRect(bg) }.windowInsetsPadding(insets.only(WindowInsetsSides.Top)),
        bar = { Box(Modifier.windowInsetsPadding(insets.only(WindowInsetsSides.Horizontal))) { DeckBar(model, state, listShown, onList) } },
    ) {
        val black = if (terms.isEmpty()) Modifier else Modifier.background(Color.Black)
        Column(Modifier.fillMaxSize().then(black).windowInsetsPadding(insets.only(WindowInsetsSides.Horizontal + WindowInsetsSides.Bottom))) {
            if (terms.isEmpty()) {
                DeckEmpty(state.deckCells, Modifier.weight(1f).fillMaxWidth())
            } else {
                BoxWithConstraints(Modifier.weight(1f).fillMaxWidth().padding(8.dp).onGloballyPositioned { drag.box = it }) {
                    val frames = DeckLayout.frames(terms.size, maxWidth.value, maxHeight.value, 8f)
                    val corner = DeckLayout.topTrailing(frames)
                    drag.terms = terms
                    drag.frames = frames
                    val target = drag.target
                    terms.forEachIndexed { i, t ->
                        val f = frames.getOrNull(i) ?: return@forEachIndexed
                        key(t) {
                            TerminalPane(
                                model, state, t,
                                focused = state.terminal === t,
                                single = terms.size == 1,
                                exitFullScreen = full && i == corner,
                                drag = drag,
                                dropTarget = target === t,
                                onView = { v -> if (v != null) views[t] = v else views.remove(t) },
                                frame = f,
                                layout = layout,
                                fresh = remember { t in fresh },
                            )
                        }
                    }
                    // 跟着手指的是拖着的那个会话的名字
                    drag.from?.let { DragLabel(it, drag.at) }
                }
                val t = state.terminal
                val v = t?.let { views[it] }
                if (t != null && v != null) DeckKeys(t, v, state.keysPinned)
            }
        }
    }
}

/** 上面一栏（不全屏时）：收起 / 显示左边的会话列表；「终端」；最多同时显示几个；全屏显示（有终端时） */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DeckBar(model: AppModel, state: AppState, listShown: Boolean, onList: () -> Unit) {
    val bg = palette.page
    TopAppBar(
        title = { if (state.terminals.isNotEmpty()) Text("终端", style = Type.headline) },
        navigationIcon = {
            IconButton(onClick = onList, modifier = Modifier.semantics { contentDescription = if (listShown) "收起会话列表" else "显示会话列表" }) {
                GlyphIcon(Glyph.Sidebar)
            }
        },
        actions = {
            DeckCellsPicker(state.deckCells) { model.setDeckCells(it) }
            if (state.terminals.isNotEmpty()) {
                IconButton(
                    onClick = { model.setTerminalFullScreen(true) },
                    modifier = Modifier.semantics {
                        contentDescription = "全屏显示"
                        onClick(label = "会话列表、旁边那一排都收起来，终端铺满屏幕") {
                            model.setTerminalFullScreen(true)
                            true
                        }
                    },
                ) { GlyphIcon(Glyph.Expand) }
            }
        },
        windowInsets = WindowInsets(0, 0, 0, 0),
        colors = TopAppBarDefaults.topAppBarColors(containerColor = bg, scrolledContainerColor = bg),
    )
}

/** 最多同时显示几个终端（iPad 的分段选择：一个、两个、四个；AppModel.DECK_CHOICES） */
@Composable
private fun DeckCellsPicker(cells: Int, onPick: (Int) -> Unit) {
    val options = listOf(Triple(1, Glyph.Rect, "一个"), Triple(2, Glyph.Split, "两个"), Triple(4, Glyph.Grid, "四个"))
    SingleChoiceSegmentedButtonRow(Modifier.width(150.dp).height(32.dp).semantics { contentDescription = "最多同时显示几个终端" }) {
        options.forEachIndexed { i, (n, g, label) ->
            SegmentedButton(
                selected = cells == n,
                onClick = { onPick(n) },
                shape = SegmentedButtonDefaults.itemShape(i, options.size),
                icon = {},
                modifier = Modifier.semantics { contentDescription = label },
            ) { GlyphIcon(g, size = 18.dp) }
        }
    }
}

/** 没有显示着的终端（iPad 的 ContentUnavailableView） */
@Composable
private fun DeckEmpty(cells: Int, modifier: Modifier) {
    Column(modifier.padding(32.dp), verticalArrangement = Arrangement.Center, horizontalAlignment = Alignment.CenterHorizontally) {
        GlyphIcon(Glyph.Split, tint = palette.secondary, size = 44.dp)
        Spacer(Modifier.height(14.dp))
        Text("没有显示的终端", style = Type.title3, color = palette.primary, textAlign = TextAlign.Center)
        Spacer(Modifier.height(6.dp))
        Text(
            "点左边的会话接入，终端显示在这里；最多同时显示 " + cells + " 个（右上角可以改）。",
            style = Type.callout,
            color = palette.secondary,
            textAlign = TextAlign.Center,
        )
    }
}

/**
 * 分栏里按住一格的标题栏拖着换位置（iPad 的 DeckDraggable、DeckDrop；Mac App 是在页顶那一排里拖着换位置）：拖着哪一格、手指在格子那一块里的
 * 哪儿（像素）。手指底下的另一格亮（target），松手两格对调（AppModel.swapTerminals）；拖回它自己身上、拖到格子外面的不动
 */
@Stable
private class DeckDrag {
    /** 拖着的那一格；null 是没在拖 */
    var from by mutableStateOf<TerminalSession?>(null)

    /** 手指在格子那一块里的哪儿（像素） */
    var at by mutableStateOf(Offset.Zero)

    // 每次组合时更新：几格、各格摆在哪（dp）、一个 dp 几个像素、格子那一块
    var terms: List<TerminalSession> = emptyList()
    var frames: List<DeckFrame> = emptyList()
    var density = 1f
    var box: LayoutCoordinates? = null

    /** 手指底下的那一格（拖着的那一格自己不算） */
    val target: TerminalSession?
        get() {
            val f = from ?: return null
            val i = DeckLayout.at(frames, at.x / density, at.y / density) ?: return null
            return terms.getOrNull(i)?.takeIf { it !== f }
        }

    /** 开始拖（长按了标题栏）：header 是那一行，local 是手指在那一行里的哪儿 */
    fun start(t: TerminalSession, header: LayoutCoordinates?, local: Offset) {
        val b = box?.takeIf { it.isAttached } ?: return
        val h = header?.takeIf { it.isAttached } ?: return
        at = b.localPositionOf(h, local)
        from = t
    }

    fun move(delta: Offset) {
        if (from != null) at += delta
    }

    /** 松手：落在另一格上就两格对调 */
    fun end(model: AppModel) {
        val f = from
        val to = target
        from = null
        if (f != null && to != null) model.swapTerminals(f, to)
    }

    fun cancel() {
        from = null
    }
}

/** 拖着一格换位置时跟着手指的那个名字（iPad 拖着时的预览：会话的名字和终端的图标） */
@Composable
private fun DragLabel(t: TerminalSession, at: Offset) {
    val ui by t.ui.collectAsState()
    val shape = RoundedCornerShape(10.dp)
    Row(
        Modifier.offset { IntOffset(at.x.roundToInt() + 12, at.y.roundToInt() + 12) }
            .shadow(6.dp, shape).background(palette.card, shape).padding(horizontal = 12.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        GlyphIcon(Glyph.Terminal, size = 16.dp)
        Text(Texts.sessionName(ui.session), style = Type.subheadline.copy(fontWeight = FontWeight.SemiBold), color = palette.primary, maxLines = 1)
    }
}

/**
 * 分栏里的一格：上面一行是哪个会话（状态点、名字，只看的有眼睛；下面一行哪台电脑、文件夹）和它的按钮（结束会话、菜单），断了、结束了
 * 说一句，下面是终端。正在用的那一格四周一圈强调色（键盘打的字进它）；点这一格就用它（只看的点上面那一行）。single：只有这一格，不用标出
 * 正在用的，也没得换位置；exitFullScreen：全屏时右上角的那一格，标题栏最右边是「退出全屏」（全屏前那个按钮在上面一栏的同一处）。
 * 不止一格时按住上面那一行能拖（drag），拖到另一格上两格对调（那一格这时整格罩一层强调色：dropTarget）。frame：摆在哪、多大；layout 变了
 * （换布局）时从原来的地方、原来的大小跟着动画挪过去，终端照最后的大小排（PaneColumn）；fresh：后放进来的，淡入
 */
@Composable
private fun TerminalPane(
    model: AppModel,
    state: AppState,
    t: TerminalSession,
    focused: Boolean,
    single: Boolean,
    exitFullScreen: Boolean,
    drag: DeckDrag,
    dropTarget: Boolean,
    onView: (TermView?) -> Unit,
    frame: DeckFrame,
    layout: Any,
    fresh: Boolean,
) {
    val ui by t.ui.collectAsState()
    val problem = remember { TermView.webProblem() }
    var view by remember(t) { mutableStateOf<TermView?>(null) }
    var confirmingEnd by remember(t) { mutableStateOf(false) }
    var selecting by remember(t) { mutableStateOf<String?>(null) }
    val select = { view?.screenText { selecting = it } ?: Unit }
    val marked = focused && !single
    // 换成正在用的那一格（点了上面那一行、换了会话）时接键盘；刚放进来的那一格出来时自己接（TermView 的 autofocus）
    var was by remember(t) { mutableStateOf(focused) }
    LaunchedEffect(focused) {
        if (focused && !was) t.showKeyboard()
        was = focused
    }
    // 这一格最后多大（像素，和 size() 一样取整）：终端照它排
    val final = with(LocalDensity.current) { IntSize(frame.w.dp.roundToPx(), frame.h.dp.roundToPx()) }
    CcaTheme(Appearance.Dark) {
        val shape = RoundedCornerShape(12.dp)
        Box(
            Modifier.offset(frame.x.dp, frame.y.dp).size(frame.w.dp, frame.h.dp).glide(layout, resize = true)
                .then(if (fresh) Modifier.appear() else Modifier),
        ) {
            PaneColumn(
                final,
                Modifier.fillMaxSize().clip(shape).background(Color.Black)
                    .border(if (marked) 2.dp else 1.dp, if (marked) palette.accent else Color.White.copy(alpha = 0.12f), shape),
            ) {
                PaneHeader(model, state, t, ui, focused, marked, exitFullScreen, view, drag.takeIf { !single }, onEnd = { confirmingEnd = true }, onSelect = select)
                if (problem == null) {
                    StatusBar(model, t, ui, closable = false)
                    ReviewStrip(t, ui)
                }
                TermSurface(t, problem, Modifier.layoutId(PANE_TERM), autofocus = focused, onFocus = { model.focus(t) }, covered = state.overlaid, onSelect = select) {
                    view = it
                    onView(it)
                }
            }
            // 别的一格拖到这里（松手就对调）：整格罩一层强调色
            if (dropTarget) {
                Box(Modifier.matchParentSize().clip(shape).background(palette.accent.copy(alpha = 0.18f)).border(3.dp, palette.accent, shape))
            }
        }
    }
    if (confirmingEnd) EndSessionDialog(ui.session, onDismiss = { confirmingEnd = false }) { t.end() }
    selecting?.let { text -> SelectText(LocalContext.current, text) { selecting = null } }
}

/** PaneColumn 里的终端那一块（layoutId） */
private const val PANE_TERM = "term"

/**
 * 一格里面竖着排：上面几行（标题栏、断了时说的那一句）照这一格现在画的大小排，终端（layoutId 是 PANE_TERM）照这一格最后的大小
 * （final，像素）排、从左上角摆，超出去的由外面剪掉：换布局的动画里框、标题栏一帧一帧变，终端只改一次大小。终端多高照上面几行在
 * 最后的宽度下多高算：框已经是最后的宽度（没在动画里，或者只变了高度）时就是量出来的；动画里宽度还没到时问它们在最后的宽度下要多高
 * （minIntrinsicHeight：断了时那一句在窄的时候折成两行，动画里终端也不跟着变），所以上面几行里不能用 SubcomposeLayout
 * （BoxWithConstraints、LazyRow 这些问不了）
 */
@Composable
private fun PaneColumn(final: IntSize, modifier: Modifier, content: @Composable () -> Unit) {
    Layout(content, modifier) { ms, c ->
        val term = ms.firstOrNull { it.layoutId == PANE_TERM }
        val rest = ms.filter { it !== term }
        val settled = c.maxWidth == final.width
        val guess = if (settled) 0 else rest.sumOf { it.minIntrinsicHeight(final.width) }
        val top = rest.map { it.measure(c.copy(minHeight = 0)) }
        val used = if (settled) top.sumOf { it.height } else guess
        val shown = term?.measure(Constraints.fixed(final.width, (final.height - used).coerceAtLeast(0)))
        layout(c.maxWidth, c.maxHeight) {
            var y = 0
            for (p in top) {
                p.place(0, y)
                y += p.height
            }
            shown?.place(0, y)
        }
    }
}

/** 一格上面那一行：点了用这一格（读屏说「在这一格里打字」）；正在用的那一格底色亮一点 */
@Composable
private fun PaneHeader(
    model: AppModel,
    state: AppState,
    t: TerminalSession,
    ui: TermUi,
    focused: Boolean,
    marked: Boolean,
    exitFullScreen: Boolean,
    view: TermView?,
    drag: DeckDrag?,
    onEnd: () -> Unit,
    onSelect: () -> Unit,
) {
    val haptic = LocalHapticFeedback.current
    var header by remember { mutableStateOf<LayoutCoordinates?>(null) }
    // 不止一格时：按住这一行拖到另一格上，两格对调（在 clickable 里面：拖完放手不算点了这一格）
    val dragging = if (drag == null) {
        Modifier
    } else {
        Modifier.onGloballyPositioned { header = it }.pointerInput(t, drag) {
            detectDragGesturesAfterLongPress(
                onDragStart = { p ->
                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                    drag.start(t, header, p)
                },
                onDragEnd = { drag.end(model) },
                onDragCancel = { drag.cancel() },
            ) { change, delta ->
                change.consume()
                drag.move(delta)
            }
        }
    }
    Row(
        Modifier.fillMaxWidth().background(Color.White.copy(alpha = if (marked) 0.1f else 0.05f)).padding(start = 12.dp, end = 2.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Column(
            Modifier.weight(1f)
                .semantics(mergeDescendants = true) { selected = focused }
                .clickable(onClickLabel = if (focused) null else "在这一格里打字", role = Role.Button) { model.focus(t) }
                .then(dragging)
                .padding(vertical = 7.dp),
            verticalArrangement = Arrangement.spacedBy(1.dp),
        ) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                StatusDot(ui.state.dot())
                Text(
                    Texts.sessionName(ui.session),
                    style = Type.subheadline.copy(fontWeight = FontWeight.SemiBold),
                    color = Color.White,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (t.readOnly) GlyphIcon(Glyph.Eye, Modifier.semantics { contentDescription = "只看" }, tint = Color.White, size = 14.dp)
            }
            Text(
                Texts.terminalPlace(t.peer, ui.session, ui.topic, state.demo),
                style = Type.caption2,
                color = palette.secondary,
                maxLines = 1,
                overflow = TextOverflow.MiddleEllipsis,
            )
        }
        if (t.canEnd && ui.isOpen && !ui.ending) {
            IconButton(onClick = onEnd, modifier = Modifier.semantics { endHint(onEnd) }) { GlyphIcon(Glyph.Stop, tint = Color.White) }
        }
        TerminalMenu(model, t, ui, view, fullShown = state.terminalFullScreenShown, onSelect = onSelect, deck = state.terminals)
        if (exitFullScreen) {
            IconButton(onClick = { model.setTerminalFullScreen(false) }, modifier = Modifier.semantics { contentDescription = "退出全屏" }) {
                GlyphIcon(Glyph.Contract, tint = Color.White)
            }
        }
    }
}

/**
 * 按键条：正在用的那一格的，放在几格下面（TermInput.keyBar，和整页的终端一样）。「一直显示按键条」开着（pinned，默认）时能打字、没关掉的
 * 一直有，键盘不在时多一个回车；关着时要了键盘、软键盘出来了才有（接着实体键盘时没有软键盘，按键条照样在下面）
 */
@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun DeckKeys(t: TerminalSession, v: TermView, pinned: Boolean) {
    val ui by t.ui.collectAsState()
    val typing = v.wantsKeyboard && (WindowInsets.isImeVisible || LocalConfiguration.current.hardKeys)
    val bar = TermInput.keyBar(pinned, t.readOnly, ui.isOpen, ui.isClosed, typing)
    if (bar != TermInput.Bar.None) {
        CcaTheme(Appearance.Dark) { KeyBar(v, ui.session.info.tool, tablet = true, enter = bar == TermInput.Bar.KeysAndEnter) }
    }
}

/** 一格摆在哪儿：x、y、宽、高（dp，从格子那一块的左上角量） */
data class DeckFrame(val x: Float, val y: Float, val w: Float, val h: Float)

/** 几格怎么摆在这块地方里（iPad 的 DeckLayout；gap：格子之间留的缝） */
object DeckLayout {
    /** 这一点（dp，从格子那一块的左上角量）落在哪一格里；落在缝里、外面是 null */
    fun at(frames: List<DeckFrame>, x: Float, y: Float): Int? =
        frames.indexOfFirst { x >= it.x && x < it.x + it.w && y >= it.y && y < it.y + it.h }.takeIf { it >= 0 }

    /** 右上角的那一格（顶上一排最右边的）：全屏时「退出全屏」放在它的标题栏里 */
    fun topTrailing(frames: List<DeckFrame>): Int? = frames.indices.filter { frames[it].y == 0f }.maxByOrNull { frames[it].x + frames[it].w }

    fun frames(count: Int, width: Float, height: Float, gap: Float): List<DeckFrame> {
        val w = maxOf(width, 0f)
        val h = maxOf(height, 0f)
        val tall = h > w
        val hw = maxOf((w - gap) / 2, 0f)
        val hh = maxOf((h - gap) / 2, 0f)
        return when {
            count <= 0 -> emptyList()
            count == 1 -> listOf(DeckFrame(0f, 0f, w, h))
            count == 2 && tall -> listOf(DeckFrame(0f, 0f, w, hh), DeckFrame(0f, hh + gap, w, hh))
            count == 2 -> listOf(DeckFrame(0f, 0f, hw, h), DeckFrame(hw + gap, 0f, hw, h))
            count == 3 && tall -> listOf(DeckFrame(0f, 0f, hw, hh), DeckFrame(hw + gap, 0f, hw, hh), DeckFrame(0f, hh + gap, w, hh))
            count == 3 -> listOf(DeckFrame(0f, 0f, hw, h), DeckFrame(hw + gap, 0f, hw, hh), DeckFrame(hw + gap, hh + gap, hw, hh))
            else -> listOf(
                DeckFrame(0f, 0f, hw, hh),
                DeckFrame(hw + gap, 0f, hw, hh),
                DeckFrame(0f, hh + gap, hw, hh),
                DeckFrame(hw + gap, hh + gap, hw, hh),
            )
        }
    }
}
