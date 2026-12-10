package com.cca.remote.ui

import android.content.Context
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.WindowInsetsSides
import androidx.compose.foundation.layout.displayCutout
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.isImeVisible
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.only
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.LocalContentColor
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.IconButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.SemanticsPropertyReceiver
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.compose.ui.window.PopupProperties
import com.cca.remote.kit.Attachment
import com.cca.remote.kit.DragStats
import com.cca.remote.kit.FramePacer
import com.cca.remote.model.AppModel
import com.cca.remote.model.Appearance
import com.cca.remote.model.DragPace
import com.cca.remote.model.TermUi
import com.cca.remote.model.TerminalSession
import kotlin.math.roundToInt

/** 这台手机的终端放得下几列几行（重新接入时用；还没排好是 80 × 24） */
val TerminalSession.terminalSize: Pair<Int, Int> get() = (surface as? TermView)?.size ?: (80 to 24)

/** 状态点：接着是绿的；正在接是淡的；断了、在重新连接是橙圈；关了是灰圈 */
fun Attachment.State.dot(): Dot =
    when (this) {
        Attachment.State.Open -> Dot.On
        Attachment.State.Connecting -> Dot.Pending
        Attachment.State.Retrying -> Dot.Busy
        is Attachment.State.Closed -> Dot.Off
    }

/** 断了能再接一次的（连接上的问题）：不是会话没了、配对没了、电脑不让、版本不对、认不出对方 */
private val NO_RECONNECT = setOf("ended", "gone", "unpaired", "refused", "version", "auth")

/** 全屏时那两个小按钮放在哪：竖着时顶上摄像头那一条的右边、横着时右边那一截里（系统栏收起来以后空着的那一截） */
private enum class Ear { Top, End }

/** 全屏、没有挖孔时终端上面空出来的细的那一条：两个小按钮（28）加上下各 4 */
private val THIN_BAR = 36.dp

/**
 * 一个会话的终端（iPhone 的 TerminalScreen）：整页黑底的终端，顶上是哪个会话、在哪台电脑（哪个 Team）；断了、结束了在终端上面说一句，
 * 可以重新接入。返回时断开（会话在电脑上照常运行，AppModel.leaveTerminal）；右上角的菜单里有快捷键、一直显示按键条、全屏显示、选择文字、
 * 换一种接法（只看 / 操作：重新接入）、断开。结束得了的会话（能操作的）另有「结束会话」（先问一句）。全屏显示（AppState.terminalFullScreen）时顶上那一栏、
 * 系统的状态栏和导航栏都收起来，只留终端和右上角的两个小按钮（进出全屏的动画见 Motion.kt）。整页总是深色（和 Mac App 里的终端一样）。
 * pinned 是「一直显示按键条」（AppState.keysPinned）
 */
@Composable
fun TerminalScreen(model: AppModel, t: TerminalSession, full: Boolean, demo: Boolean, covered: Boolean, pinned: Boolean) {
    CcaTheme(Appearance.Dark) { TerminalPage(model, t, full, demo, covered, pinned) }
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun TerminalPage(model: AppModel, t: TerminalSession, full: Boolean, demo: Boolean, covered: Boolean, pinned: Boolean) {
    val ui by t.ui.collectAsState()
    val config = LocalConfiguration.current
    val tablet = config.isTablet
    val problem = remember { TermView.webProblem() }
    var view by remember(t) { mutableStateOf<TermView?>(null) }
    var confirmingEnd by remember(t) { mutableStateOf(false) }
    var selecting by remember(t) { mutableStateOf<String?>(null) }
    val select = { view?.screenText { selecting = it } ?: Unit }
    // 返回：全屏时先退出全屏，不然断开、回到列表
    BackHandler { if (full) model.setTerminalFullScreen(false) else model.leaveTerminal() }
    val writable = !t.readOnly && ui.isOpen
    val density = LocalDensity.current
    val cut = WindowInsets.displayCutout
    // 挖孔、刘海旁边空着的那一截（全屏时两个小按钮放这里；没有时放在终端上面细的一条里）。分屏、自由窗口里状态栏收不起来、
    // 挖孔旁边是状态栏：也放在细的那一条里
    val stay = barsStay()
    val ear = when {
        stay -> null
        with(density) { cut.getTop(density).toDp() } >= 32.dp -> Ear.Top
        with(density) { cut.getRight(density, LocalLayoutDirection.current).toDp() } >= 32.dp -> Ear.End
        else -> null
    }
    // 这一层盖在会话列表上面：点在没有控件的地方（状态那一行、按键条的空隙、说明）也算这一层的，不漏到下面那一页
    // （Box 自己不接手指，Compose 会接着往下面找）
    Box(Modifier.fillMaxSize().background(Color.Black).pointerInput(Unit) {}) {
        // 进出全屏：顶上那一栏跟着动画滑上去、滑下来，终端一下子换成最后的大小、从原来的地方挪过去（Motion.kt，iPhone 的 .snappy(duration: 0.25)）
        SlideAway(
            !full,
            BarSide.Top,
            Modifier.fillMaxSize().windowInsetsPadding(termInsets(full)),
            bar = { TopBar(model, t, ui, demo, view, pinned, onEnd = { confirmingEnd = true }, onSelect = select) },
        ) {
            Column(Modifier.fillMaxSize()) {
                // 全屏、旁边没有空着的那一截（没有挖孔的屏幕）：顶上空出细的一条放那两个小按钮（按钮另外盖在上面）
                if (full && ear == null) Spacer(Modifier.height(THIN_BAR))
                Column(Modifier.weight(1f).fillMaxWidth().glide(full)) {
                    if (problem == null) StatusBar(model, t, ui, closable = full)
                    TermSurface(t, problem, Modifier.weight(1f).fillMaxWidth(), covered = covered, onSelect = select) { view = it }
                    // 按键条（TermInput.keyBar）：「一直显示按键条」开着（默认）时能打字、没关掉的会话一直有，键盘不在时多一个回车；关着时
                    // 要了键盘、软键盘出来了才有（接着实体键盘时没有软键盘，按键条照样在下面）
                    val v = view
                    val typing = v != null && v.wantsKeyboard && (WindowInsets.isImeVisible || config.hardKeys)
                    val bar = TermInput.keyBar(pinned, t.readOnly, ui.isOpen, ui.isClosed, typing)
                    if (v != null && bar != TermInput.Bar.None) KeyBar(v, ui.session.info.tool, tablet, enter = bar == TermInput.Bar.KeysAndEnter)
                }
            }
        }
        // 两个小按钮跟着进出全屏淡入淡出（iPhone 一样）：在挖孔、刘海旁边空着的那一截里，没有时在终端上面空出来的细的那一条里（盖在上面、
        // 不占地方：退出全屏时淡出，终端照样一下子换成最后的大小）
        AnimatedVisibility(full, enter = fadeIn(snappy()), exit = fadeOut(snappy())) {
            if (ear != null) {
                EarButtons(model, writable, view, ear)
            } else {
                Row(
                    Modifier.fillMaxWidth().windowInsetsPadding(termInsets(true).only(WindowInsetsSides.Top + WindowInsetsSides.Horizontal))
                        .height(THIN_BAR).padding(horizontal = 12.dp),
                    horizontalArrangement = Arrangement.spacedBy(6.dp, Alignment.End),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    FullScreenButtons(model, writable, view)
                }
            }
        }
    }
    if (confirmingEnd) EndSessionDialog(ui.session, onDismiss = { confirmingEnd = false }) { t.end() }
    selecting?.let { text -> SelectText(LocalContext.current, text) { selecting = null } }
}

/**
 * 终端那一块：画终端的 TermView（画不了的说为什么）和输入法正在拼的字。整页的终端、平板分栏里的每一格都用它：autofocus 是一出来就接键盘
 * （分栏里只有正在用的那一格），onFocus 是它拿到了焦点（分栏里算正在用的那一格），onView 是画面换了（关掉时是 null）
 */
@Composable
internal fun TermSurface(
    t: TerminalSession,
    problem: String?,
    modifier: Modifier,
    autofocus: Boolean = true,
    onFocus: (() -> Unit)? = null,
    covered: Boolean = false,
    onSelect: () -> Unit,
    onView: (TermView?) -> Unit,
) {
    val tablet = LocalConfiguration.current.isTablet
    var view by remember(t) { mutableStateOf<TermView?>(null) }
    Box(modifier.semantics { contentDescription = "终端：" + Texts.sessionName(t.session) }) {
        if (problem != null) {
            WebProblem(problem)
        } else {
            key(t) {
                AndroidView(
                    factory = { c ->
                        TermView(c, t, tablet, autofocus).also { v ->
                            v.onSelect = onSelect
                            v.onFocus = onFocus
                            view = v
                            onView(v)
                        }
                    },
                    modifier = Modifier.fillMaxSize(),
                    update = { v ->
                        v.onFocus = onFocus
                        v.current = autofocus
                        v.covered = covered
                    },
                    onRelease = { v ->
                        v.dispose()
                        if (view === v) {
                            view = null
                            onView(null)
                        }
                    },
                )
            }
        }
        // 输入法正在拼的字（拼音、假名……）：提交了才发出去
        val composing = view?.composing.orEmpty()
        if (composing.isNotEmpty()) {
            Text(
                composing,
                color = Color.White,
                style = TextStyle(fontSize = 16.sp, textDecoration = TextDecoration.Underline),
                modifier = Modifier.align(Alignment.BottomStart).padding(8.dp)
                    .background(Color(0xFF2C2C2E), RoundedCornerShape(6.dp)).padding(horizontal = 8.dp, vertical = 4.dp),
            )
        }
    }
}

/** 顶上那一栏（不全屏时）：返回、哪个会话（状态点、只看的眼睛）、在哪台电脑；收起键盘、结束会话、终端的菜单 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TopBar(model: AppModel, t: TerminalSession, ui: TermUi, demo: Boolean, view: TermView?, pinned: Boolean, onEnd: () -> Unit, onSelect: () -> Unit) {
    TopAppBar(
        title = {
            Column(Modifier.semantics(mergeDescendants = true) {}) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    StatusDot(ui.state.dot())
                    Text(
                        Texts.sessionName(ui.session),
                        style = Type.subheadline.copy(fontWeight = FontWeight.SemiBold),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    if (t.readOnly) GlyphIcon(Glyph.Eye, Modifier.semantics { contentDescription = "只看" }, size = 14.dp)
                }
                Text(
                    Texts.terminalPlace(t.peer, ui.session, ui.topic, demo),
                    style = Type.caption,
                    color = palette.secondary,
                    maxLines = 1,
                    overflow = TextOverflow.MiddleEllipsis,
                )
            }
        },
        navigationIcon = { BackButton { model.leaveTerminal() } },
        actions = {
            if (!t.readOnly && ui.isOpen) {
                IconButton(onClick = { view?.hideKeyboard() }, modifier = Modifier.semantics { contentDescription = "收起键盘" }) {
                    GlyphIcon(Glyph.KeyboardDown)
                }
            }
            if (t.canEnd && ui.isOpen && !ui.ending) {
                IconButton(onClick = onEnd, modifier = Modifier.semantics { endHint(onEnd) }) { GlyphIcon(Glyph.Stop) }
            }
            TerminalMenu(model, t, ui, view, fullShown = false, pinned = pinned, onSelect = onSelect)
        },
        windowInsets = WindowInsets(0, 0, 0, 0),
        colors = TopAppBarDefaults.topAppBarColors(
            containerColor = Color.Black,
            scrolledContainerColor = Color.Black,
            titleContentColor = Color.White,
            navigationIconContentColor = Color.White,
            actionIconContentColor = Color.White,
        ),
    )
}

/**
 * 终端的菜单（整页终端的右上角；平板分栏里每一格的右上角）：快捷键（这个会话的工具常用的，和按键条上的「快捷键」一样，不弹键盘也能按；
 * 只看的、没接着的没有；iPhone 的子菜单，没有按键条那份最上面的标题）、一直显示按键条（pinned：AppState.keysPinned，开着时右边一个勾；
 * 按键条留在终端下面，收起键盘以后也在；显示着的几个终端一起换，记着）、全屏显示 / 退出全屏（Mac App 的「全屏显示远程会话」）、
 * 选择文字、粘贴（Android 才有的，长按终端弹的那一小条里也有：屏幕上的字放进一个能选的框里；能打字、剪贴板里有字时才有粘贴）、
 * 换一种接法（那台电脑只让看的没有这一项）、断开（结束了、断了的是「关闭」；整页的终端断开以后回到列表，分栏里拿掉这一格）、
 * 接着时怎么连着的（局域网直连 / 经服务器中转，不能点）。
 * deck：平板分栏里的那几格（整页的终端是 null）：不止一格时最后是「往前挪一格」「往后挪一格」（和前一格、后一格对调；按住标题栏拖到另一格上也行）
 */
@Composable
internal fun TerminalMenu(
    model: AppModel,
    t: TerminalSession,
    ui: TermUi,
    view: TermView?,
    fullShown: Boolean,
    pinned: Boolean,
    onSelect: () -> Unit,
    deck: List<TerminalSession>? = null,
) {
    var open by remember { mutableStateOf(false) }
    var keys by remember { mutableStateOf(false) }
    var rates by remember { mutableStateOf(false) }
    val st by model.state.collectAsState()
    // 剪贴板里有没有字（会话收图片时也看有没有图片）：打开菜单时看一次
    val pasteable = remember(open) { open && view?.canPaste == true }
    // 在分栏里第几格（不止一格时才有换位置那两项）
    val at = if (deck != null && deck.size > 1) deck.indexOfFirst { it === t } else -1
    BackHandler(open) {
        if (keys) {
            keys = false
        } else if (rates) {
            rates = false
        } else {
            open = false
        }
    }
    Box {
        IconButton(
            onClick = {
                keys = false
                rates = false
                open = true
            },
            modifier = Modifier.semantics {
                contentDescription = "终端选项"
                onClick(label = "快捷键、按键条、全屏显示、选择文字、粘贴、改成只看或可以操作、断开、拖动统计" + if (at >= 0) "、换位置" else "") {
                    keys = false
                    rates = false
                    open = true
                    true
                }
            },
        ) { GlyphIcon(Glyph.Ellipsis) }
        DropdownMenu(open, onDismissRequest = { open = false }, properties = PopupProperties(focusable = false)) {
            if (keys) {
                ShortcutItems(ui.session.info.tool, titled = false) {
                    open = false
                    view?.press(it)
                }
            } else if (rates) {
                // 「拖动帧率」那一层（iPhone 的 Picker）：选着的打勾
                for (c in FramePacer.Choice.entries) {
                    MenuRow(c.title, Glyph.Clock, checked = c == st.dragRate) {
                        open = false
                        model.setDragRate(c)
                    }
                }
            } else {
                if (!t.readOnly && ui.isOpen && view != null) {
                    MenuRow("快捷键", Glyph.Command, more = true) { keys = true }
                    MenuRow("一直显示按键条", Glyph.BarBottom, checked = pinned) {
                        open = false
                        model.setKeysPinned(!pinned)
                    }
                }
                MenuRow(if (fullShown) "退出全屏" else "全屏显示", if (fullShown) Glyph.Contract else Glyph.Expand) {
                    open = false
                    model.toggleTerminalFullScreen()
                }
                if (view != null) {
                    MenuRow("选择文字", Glyph.Copy) {
                        open = false
                        onSelect()
                    }
                    if (pasteable) {
                        MenuRow("粘贴", Glyph.Paste) {
                            open = false
                            view.paste()
                        }
                    }
                }
                if (!ui.session.info.viewOnly && !ui.isClosed) {
                    MenuRow(if (t.readOnly) "改成可以操作（重新接入）" else "改成只看（重新接入）", if (t.readOnly) Glyph.Keyboard else Glyph.Eye) {
                        open = false
                        model.attach(ui.session, t.peer, readOnly = !t.readOnly)
                    }
                }
                MenuRow(if (ui.isClosed) "关闭" else "断开", Glyph.XCircle, sub = if (ui.isClosed) null else "会话仍在电脑上运行") {
                    open = false
                    model.closeTerminal(t)
                }
                // 怎么连着的（和 cca remote attach 接上时说的那一句一样）：局域网直连的不经服务器
                if (ui.isOpen) {
                    HorizontalDivider(thickness = 0.5.dp)
                    MenuRow(if (ui.direct) "局域网直连" else "经服务器中转", if (ui.direct) Glyph.Wifi else Glyph.Server, enabled = false) {}
                }
                // 拖动的统计（默认关，iPhone 的 DragStatsItems）：开着时写着上一次拖动的几个数（DragPace），还能固定「拖动帧率」
                HorizontalDivider(thickness = 0.5.dp)
                MenuRow("显示拖动统计", Glyph.Gauge, checked = st.dragStats) {
                    open = false
                    model.setDragStats(!st.dragStats)
                }
                if (st.dragStats) {
                    MenuRow("拖动帧率", Glyph.Clock, sub = st.dragRate.title, more = true) { rates = true }
                    val s by DragPace.shared.last.collectAsState()
                    MenuRow(s?.title ?: DragStats.NONE_YET, Glyph.ChartBar, sub = s?.lines?.joinToString("\n"), enabled = false) {}
                }
                if (deck != null && at >= 0) {
                    HorizontalDivider(thickness = 0.5.dp)
                    MenuRow("往前挪一格", Glyph.ArrowLeft, enabled = at > 0) {
                        open = false
                        model.stepTerminal(t, -1)
                    }
                    MenuRow("往后挪一格", Glyph.ArrowRight, enabled = at < deck.size - 1) {
                        open = false
                        model.stepTerminal(t, 1)
                    }
                }
            }
        }
    }
}

/** 「结束会话」那个按钮的读屏（整页的终端、平板分栏里的每一格）：说它是什么、点两下做什么（iPhone 的 accessibilityHint） */
internal fun SemanticsPropertyReceiver.endHint(onEnd: () -> Unit) {
    contentDescription = "结束会话"
    onClick(label = "关掉电脑上的这个会话") {
        onEnd()
        true
    }
}

/**
 * 菜单里的一项（终端的菜单、电脑的「⋯」、会话的长按菜单）：图标、字、下面一行小字；more：点了换成下一层（右边一个箭头）；
 * checked：一个开关（开着时右边一个勾，读屏念开着、关着；iPhone 的菜单里是打勾的那种）
 */
@Composable
internal fun MenuRow(
    text: String,
    glyph: Glyph,
    sub: String? = null,
    more: Boolean = false,
    enabled: Boolean = true,
    color: Color? = null,
    checked: Boolean? = null,
    onClick: () -> Unit,
) {
    DropdownMenuItem(
        text = {
            if (sub == null) {
                Text(text, color = color ?: Color.Unspecified)
            } else {
                // 上下各留一点（DropdownMenuItem 上下不留、只保证 48dp 高）：小字只有一行的照旧是 48dp 高，字折了行的一项一项分得开
                Column(Modifier.padding(vertical = 6.dp)) {
                    Text(text, color = color ?: Color.Unspecified)
                    Text(sub, style = Type.caption, color = palette.secondary)
                }
            }
        },
        onClick = onClick,
        enabled = enabled,
        leadingIcon = { GlyphIcon(glyph, size = 20.dp, tint = color ?: LocalContentColor.current) },
        trailingIcon = when {
            more -> ({ GlyphIcon(Glyph.Chevron, size = 16.dp) })
            checked == true -> ({ GlyphIcon(Glyph.Check, tint = palette.accent, size = 18.dp) })
            else -> null
        },
        modifier = if (checked != null) Modifier.semantics { toggleableState = ToggleableState(checked) } else Modifier,
    )
}

/**
 * 终端上面那一句：正在接入、断了在重新连接、结束了（会话自己退出、退出码不是 0 的说退出码）；断了的可以「重新接入」。接着时没有这一行；
 * 回到前台以后的几秒里正在重新接上时也没有（TermUi.quietlyReconnecting）。closable：全屏时（菜单收起来了）断了、结束了的另有「关闭」
 */
@Composable
internal fun StatusBar(model: AppModel, t: TerminalSession, ui: TermUi, closable: Boolean) {
    val text = Texts.linkState(ui.state) ?: return
    if (ui.quietlyReconnecting) return
    val closed = ui.state as? Attachment.State.Closed
    // 这台手机让它结束的（退出码是被 SIGHUP 结束的 129）不说退出码
    val code = ui.exitCode
    val exit = if (closed?.why == "ended" && !ui.ending && code != null && code != 0) Texts.exited(code) else null
    val fg = Color.White.copy(alpha = 0.85f)
    Row(
        Modifier.fillMaxWidth().background(Color.White.copy(alpha = 0.08f)).padding(horizontal = 14.dp, vertical = 9.dp).semantics(mergeDescendants = true) {},
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (ui.state == Attachment.State.Connecting || ui.state == Attachment.State.Retrying) {
            CircularProgressIndicator(Modifier.size(16.dp), color = Color.White, strokeWidth = 2.dp)
        } else {
            GlyphIcon(Glyph.Info, tint = fg, size = 18.dp)
        }
        Text(exit ?: text, style = Type.footnote, color = fg, modifier = Modifier.weight(1f))
        if (closed != null && closed.why !in NO_RECONNECT) {
            PillButton("重新接入") {
                val s = t.terminalSize
                t.reconnect(s.first, s.second)
            }
        }
        if (closable && closed != null) PillButton("关闭") { model.closeTerminal(t) }
    }
}

@Composable
private fun PillButton(text: String, onClick: () -> Unit) {
    Box(
        Modifier.height(30.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.16f)).clickable(role = Role.Button, onClick = onClick)
            .padding(horizontal = 12.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(text, style = Type.footnote.copy(fontWeight = FontWeight.Medium), color = Color.White)
    }
}

/** 全屏的两个小按钮：收起键盘（能打字时）、退出全屏 */
@Composable
private fun FullScreenButtons(model: AppModel, writable: Boolean, view: TermView?) {
    if (writable) RoundButton(Glyph.KeyboardDown, "收起键盘") { view?.hideKeyboard() }
    RoundButton(Glyph.Contract, "退出全屏") { model.setTerminalFullScreen(false) }
}

@Composable
private fun RoundButton(g: Glyph, label: String, onClick: () -> Unit) {
    Box(
        Modifier.size(28.dp).clip(CircleShape).background(Color.White.copy(alpha = 0.18f)).clickable(role = Role.Button, onClick = onClick)
            .semantics { contentDescription = label },
        contentAlignment = Alignment.Center,
    ) {
        GlyphIcon(g, tint = Color.White, size = 15.dp)
    }
}

/**
 * 全屏时放在系统栏收起来以后空着的那一截里的两个小按钮（不挡终端）：竖着时在顶上挖孔那一条的右边（离右边多远照那一条有多高，
 * 圆角跟着大），横着时在右边那一截里竖着排（离开圆角）。照 iPhone 的 FullScreenControls
 */
@Composable
private fun EarButtons(model: AppModel, writable: Boolean, view: TermView?, ear: Ear) {
    val density = LocalDensity.current
    val dir = LocalLayoutDirection.current
    val cut = WindowInsets.displayCutout
    val top = cut.getTop(density)
    val right = cut.getRight(density, dir)
    val size = with(density) { 28.dp.roundToPx() }
    val gap = with(density) { 6.dp.roundToPx() }
    val n = if (writable) 2 else 1
    val long = n * size + (n - 1) * gap
    BoxWithConstraints(Modifier.fillMaxSize()) {
        val w = constraints.maxWidth
        if (ear == Ear.Top) {
            Row(
                Modifier.offset { IntOffset(w - right - (top * 0.3f).roundToInt() - long, (top - size) / 2) },
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) { FullScreenButtons(model, writable, view) }
        } else {
            val below = with(density) { 40.dp.roundToPx() }
            Column(
                Modifier.offset { IntOffset(w - right / 2 - size / 2, top + below) },
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) { FullScreenButtons(model, writable, view) }
        }
    }
}

/** 这台手机的 WebView 画不了终端（没有、太旧）：说为什么、怎么办 */
@Composable
private fun WebProblem(text: String) {
    Column(
        Modifier.fillMaxSize().padding(24.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        GlyphIcon(Glyph.Warning, tint = palette.orange, size = 32.dp)
        Spacer(Modifier.height(12.dp))
        Text(text, style = Type.callout, color = Color.White.copy(alpha = 0.85f), textAlign = TextAlign.Center)
    }
}

/**
 * 选择文字（Android 才有的：iPhone 上 SwiftTerm 长按就能选）：屏幕上看得到的那几行放进一个能选的框里，选一段用系统的「复制」，
 * 或者全部复制
 */
@Composable
internal fun SelectText(ctx: Context, text: String, done: () -> Unit) {
    AlertDialog(
        onDismissRequest = done,
        title = { Text("选择文字") },
        text = {
            SelectionContainer {
                Text(
                    text.ifBlank { "（屏幕上没有文字）" },
                    style = Type.caption.copy(fontFamily = FontFamily.Monospace),
                    color = palette.primary,
                    modifier = Modifier.verticalScroll(rememberScrollState()),
                )
            }
        },
        confirmButton = {
            TextButton(onClick = {
                copyText(ctx, text)
                done()
            }) { Text("全部复制") }
        },
        dismissButton = { TextButton(onClick = done) { Text("完成") } },
    )
}
