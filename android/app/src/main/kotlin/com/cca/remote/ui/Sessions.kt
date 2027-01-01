package com.cca.remote.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animate
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.State
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalViewConfiguration
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.HostLauncher
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.SessionInfo
import com.cca.remote.kit.SwarmTag
import com.cca.remote.kit.SwarmTurn
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.LaunchTarget
import com.cca.remote.model.RemoteMode
import com.cca.remote.model.TerminalSession
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

/**
 * 会话列表（iPhone 的 SessionsView）：一台电脑一组（照配对的先后），组里是它上面这台手机能接入的会话；别人只共享给这台手机看的会话另一组，在最后
 * （ShareViews.kt 的 SharedRow）。看得见时 15 秒查一次，下拉也查。「排序」：拖动右边的把手调整会话的先后，不点它也能长按一行拖（读屏用这一行的「上移」「下移」）。那台电脑让这台手机远程启动、
 * 远程管理时，组里有「新建会话」「打开远程会话」，电脑的名字右边是「⋯」。有电脑有定时任务时，顶上切换看会话还是定时任务（ScheduleViews.kt）
 */
@Composable
fun Sessions(model: AppModel, state: AppState, openSettings: () -> Unit) {
    BackHandler(state.sorting) { model.setSorting(false) }
    val now by rememberNow(state.fetchedAt)
    TabPage(
        model, state, "远程会话", openSettings,
        mark = { RemoteMark(22.dp) },
        extra = {
            if (state.remoteModeShown == RemoteMode.Sessions && (state.sorting || state.sortable)) {
                TextButton(
                    onClick = { model.setSorting(!state.sorting) },
                    // 读屏说双击做什么（iPhone 的提示是「拖动会话右边的把手调整先后」：TalkBack 只说双击以后做什么）
                    modifier = Modifier.semantics {
                        onClick(label = if (state.sorting) "结束排序" else "调整会话的先后") {
                            model.setSorting(!state.sorting)
                            true
                        }
                    },
                ) {
                    Text(if (state.sorting) "完成" else "排序", style = Type.body)
                }
            }
        },
        background = palette.grouped,
    ) {
        if (state.demo) pageItem("demo") { Box(Modifier.padding(bottom = 4.dp)) { DemoBanner(model, "会话") } }
        state.appUpdateBanner?.let { v -> pageItem("app-update") { Box(Modifier.padding(bottom = 4.dp)) { AppUpdateBanner(model, v) } } }
        // 有电脑有定时任务：切换看会话还是定时任务（Mac App 的同一个切换）
        if (state.scheduleOffered) pageItem("mode", top = 4.dp) { RemoteModePicker(model, state) }
        if (state.remoteModeShown == RemoteMode.Schedule) {
            scheduleSections(model, state, now)
            return@TabPage
        }
        for (p in state.peers) {
            pageItem("h " + p.pid) { MachineHead(model, state, p) }
            pageItem("g " + p.pid) { Machine(model, state, p, now) }
        }
        if (state.shares.isNotEmpty()) {
            pageItem("h shared") {
                Row(
                    Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 20.dp, bottom = 8.dp).semantics(mergeDescendants = true) { heading() },
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    GlyphIcon(Glyph.People, tint = palette.secondary, size = 18.dp)
                    Text(Texts.shareGroup, style = Type.subheadline.copy(fontWeight = FontWeight.SemiBold), color = palette.primary)
                }
            }
            pageItem("g shared") {
                Group(Modifier.clip(RoundedCornerShape(12.dp))) {
                    state.shares.forEachIndexed { i, p ->
                        key(p.pid) {
                            if (i > 0) RowDivider(start = 36.dp)
                            SharedRow(model, state, p, now)
                        }
                    }
                }
            }
        }
        pageItem("footer") { Footer(state, now) }
    }
}

/**
 * 一台电脑那一组上面的标题行（会话、定时任务两边都用）：那台电脑让这台手机远程管理时右边是「⋯」（刷新用量、统计折合金额、恢复默认别名、开关远程会话和状态栏
 * 里的本次金额）
 */
@Composable
internal fun MachineHead(model: AppModel, state: AppState, p: Peer) {
    Row(Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 20.dp, bottom = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        MachineTitle(p, state.teamTier(p.team, p), Modifier.weight(1f), viewOnly = state.listing(p)?.status?.allow == "view")
        if (state.manageable(p)) Box(Modifier.headerSlot()) { MachineMenu(model, state, p) }
    }
}

/** 现在的时间（秒）：每 30 秒更新一次（「已运行」「几分钟前查询」），查到新的列表时也更新 */
@Composable
fun rememberNow(key: Any?): State<Double> =
    produceState(nowEpoch(), key) {
        while (true) {
            value = nowEpoch()
            delay(30_000)
        }
    }

/**
 * 一台电脑下面的那一组：还没查到、对方取消了配对、没问到、不让接入、没有会话，或者它的会话；那台电脑让这台手机远程启动时下面是「新建会话」，
 * 「远程会话」的开关关着、让这台手机远程管理时再下面是「打开远程会话」。左滑一行露出的「结束」不出这一组的圆角
 */
@Composable
private fun Machine(model: AppModel, state: AppState, p: Peer, now: Double) {
    val l = state.listing(p)
    val failure = l?.failure
    Group(Modifier.clip(RoundedCornerShape(12.dp))) {
        when {
            l == null -> Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Spinner()
                Text("正在查询…", style = Type.callout, color = palette.secondary)
            }
            l.gone -> {
                IconNote(Glyph.Info, "对方已取消配对，需要重新配对才能继续使用。")
                RowDivider()
                ActionRow("移除", onClick = { model.unpair(p) }, color = palette.red)
            }
            failure != null -> IconNote(Glyph.Warning, Texts.listFailure(failure.code), palette.orange)
            // 那台电脑改成了不让这台手机接入
            l.status?.off == true && l.sessions.isEmpty() -> IconNote(Glyph.NoSign, "电脑已不允许这台手机接入。")
            else -> {
                val launcher = state.launcher(p)
                val manageable = state.manageable(p)
                val remoteOff = l.status?.remoteOn == false
                if (l.sessions.isEmpty()) {
                    Text(
                        Texts.noSessions(launch = launcher != null, remoteOff = remoteOff, manage = manageable),
                        style = Type.callout,
                        color = palette.secondary,
                        modifier = Modifier.padding(16.dp),
                    )
                } else {
                    SessionRows(model, state, p, l, now)
                }
                if (launcher != null) {
                    RowDivider()
                    LaunchRow(model, p, launcher)
                }
                // 「远程会话」的开关关着、电脑让这台手机远程管理：在这里就能请它打开（终端里启动的会话才接得上）
                if (remoteOff && manageable) {
                    RowDivider()
                    OpenRemoteRow(model, state, p)
                }
            }
        }
    }
}

/**
 * 「新建会话」：那台电脑让这台手机远程启动会话时才有（它的启动器在服务器上登记着），点了打开挑模板的那一页。启动器不在线、电脑上还没有模板时
 * 点不了（和 Mac App 一样），右边说为什么
 */
@Composable
private fun LaunchRow(model: AppModel, p: Peer, launcher: HostLauncher) {
    val usable = launcher.usable && launcher.info.templates.isNotEmpty()
    val hint = when {
        !launcher.usable -> if (launcher.busy) "电脑没有回应（可能已休眠）" else "电脑暂时没有连接服务器"
        usable -> "选择一个模板，在电脑上启动新会话"
        else -> "电脑上还没有能用的模板"
    }
    ActionRow(
        "新建会话",
        onClick = { model.openLaunch(LaunchTarget(p)) },
        glyph = Glyph.Plus,
        color = if (usable) palette.accent else palette.secondary,
        enabled = usable,
        hint = hint,
    ) {
        if (!launcher.usable) {
            Text(if (launcher.busy) "无响应" else "离线", style = Type.caption, color = palette.secondary)
        } else if (launcher.info.templates.isEmpty()) {
            Text("暂无模板", style = Type.caption, color = palette.secondary)
        }
    }
}

/** 「打开远程会话」：请电脑打开「远程会话」的开关；请不了时灰着，右边说为什么（正在打开时不说） */
@Composable
private fun OpenRemoteRow(model: AppModel, state: AppState, p: Peer) {
    val blocked = state.manageBlocked(p)
    val running = state.managingOp(p)
    ActionRow(
        if (running == ManageOp.Remote(true)) "正在打开远程会话…" else "打开远程会话",
        onClick = { model.manage(ManageOp.Remote(true), p) },
        glyph = Glyph.Play,
        color = if (blocked == null) palette.accent else palette.secondary,
        enabled = blocked == null,
        hint = blocked ?: "请电脑打开「远程会话」：之后在终端里启动的会话可以接入",
    ) {
        if (blocked != null && running == null) {
            Text(blocked, style = Type.caption, color = palette.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f, fill = false))
        }
    }
}

/**
 * 一台电脑的会话，照这台手机记着的先后。拖动调整先后，只在这一组里挪：排序时拖右边的把手，不点「排序」也能长按一行拖（和 iPhone 一样）；
 * 读屏用这一行的「上移」「下移」。拖的时候照开始拖时的那一份排（列表刷新了也不打断），放手时交给 AppModel.moveSessions（对上现在的列表、整组记下来）。
 * 长按了没挪就放手：弹出这一行的菜单（iPhone 长按弹出的那几项）。
 * 同一次多账号协作的几行是一块（AppModel.sessionBlocks：领队在前，队员缩进挂在下面）：拖、「上移」「下移」都整块挪，只有每一块的第一行
 * （不在协作里的、领队；领队不在列表里时是第一个队员）拖得动，键是它的会话编号
 */
@Composable
private fun SessionRows(model: AppModel, state: AppState, p: Peer, l: PeerListing, now: Double) {
    val sorted = state.sessions(l)
    val blocks = AppModel.sessionBlocks(sorted)
    val ids = blocks.map { it.first().sid }
    val byId = blocks.associateBy { it.first().sid }
    // 这几样只建一次：手势（pointerInput）不跟着重组换新，读的写的要一直是同一份
    var order by remember { mutableStateOf(ids) }
    val drag = remember { DragOrder<String>() }
    // 长按以后离按下的地方最远到过多远（没过手指的抖动范围就放手：弹出菜单；按住时指尖来回的抖动不累加）、菜单开在哪一行
    var away by remember { mutableStateOf(Offset.Zero) }
    var travel by remember { mutableFloatStateOf(0f) }
    var menuFor by remember { mutableStateOf<String?>(null) }
    val slop = LocalViewConfiguration.current.touchSlop
    val latestIds by rememberUpdatedState(ids)
    val latestListing by rememberUpdatedState(l)
    val latestById by rememberUpdatedState(byId)
    val latestState by rememberUpdatedState(state)
    val haptic = LocalHapticFeedback.current
    val shown = if (drag.dragging != null) order else ids

    fun start(sid: String) {
        order = latestIds
        drag.start(sid)
        away = Offset.Zero
        travel = 0f
    }

    fun move(amount: Offset) {
        away += amount
        travel = maxOf(travel, away.getDistance())
        order = drag.drag(order, amount.y) { it }
    }

    // 一块一块的先后（块里第一行的会话编号）展开成全部会话的先后
    fun all(heads: List<String>): List<String> = heads.flatMap { h -> latestById[h]?.map { it.sid } ?: listOf(h) }

    // released：放手了（不是被打断）；menu：长按拖的（不是排序时拖把手）
    fun end(released: Boolean, menu: Boolean) {
        val sid = drag.dragging ?: return
        val next = order
        val still = travel < slop
        drag.stop()
        if (still) {
            // 接得上的、能看看板的（多账号协作的领队：会话离线了也看得了）才有菜单
            val first = latestById[sid]?.first()
            if (released && menu && first != null && (first.attachable || latestState.canOpenBoard(first, latestListing.peer))) menuFor = sid
        } else {
            model.moveSessions(latestListing, all(next))
        }
    }

    // 读屏的「上移」「下移」：照现在的列表挪一块
    fun step(sid: String, by: Int): Boolean {
        val at = latestIds.indexOf(sid)
        if (at < 0 || at + by !in latestIds.indices) return false
        model.moveSessions(latestListing, all(latestIds.moved(at, at + by)))
        return true
    }

    Column {
        shown.forEachIndexed { i, sid ->
            val block = byId[sid] ?: return@forEachIndexed
            val s = block.first()
            key(sid) {
                Column(drag.row(sid, palette.card)) {
                    if (i > 0) RowDivider(start = 36.dp)
                    val handle = Modifier.pointerInput(sid) {
                        detectDragGestures(
                            onDragStart = { _: Offset -> start(sid) },
                            onDragEnd = { end(released = true, menu = false) },
                            onDragCancel = { end(released = false, menu = false) },
                        ) { change, amount ->
                            change.consume()
                            move(amount)
                        }
                    }
                    val lift = if (state.sorting) {
                        Modifier
                    } else {
                        Modifier.pointerInput(sid) {
                            detectDragGesturesAfterLongPress(
                                onDragStart = { _: Offset ->
                                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
                                    start(sid)
                                },
                                onDragEnd = { end(released = true, menu = true) },
                                onDragCancel = { end(released = false, menu = true) },
                            ) { change, amount ->
                                change.consume()
                                move(amount)
                            }
                        }
                    }
                    val actions = buildList {
                        if (i > 0) add(CustomAccessibilityAction("上移") { step(sid, -1) })
                        if (i < shown.lastIndex) add(CustomAccessibilityAction("下移") { step(sid, 1) })
                    }
                    SessionRow(
                        model, state, p, s, now,
                        menu = menuFor == sid,
                        onMenu = { open -> menuFor = if (open) sid else null },
                        sorting = state.sorting,
                        handle = handle,
                        lift = lift,
                        actions = actions,
                        nested = s.info.swarm?.worker == true,
                        swarmNote = swarmNote(block),
                    )
                    // 同一次协作的另外几行（队员）：跟着第一行挪，自己拖不动、长按直接弹出菜单；几行之间不画分隔线，看得出是一块
                    for (w in block.drop(1)) {
                        key(w.sid) {
                            SessionRow(
                                model, state, p, w, now,
                                menu = menuFor == w.sid,
                                onMenu = { open -> menuFor = if (open) w.sid else null },
                                sorting = state.sorting,
                                movable = false,
                                nested = w.info.swarm?.worker == true,
                            )
                        }
                    }
                }
            }
        }
    }
}

/** 一次多账号协作的第一行里的那一句（Texts.swarmSummary：几个队员、几个在等你……；iPhone 的 MachineSection.swarmNote）；不在协作里的没有 */
internal fun swarmNote(block: List<RemoteSession>): String? {
    val first = block.firstOrNull()?.info?.swarm ?: return null
    return Texts.swarmSummary(block.filter { it.info.swarm?.worker == true }.map { it.info.turn }, lead = !first.worker)
}

/**
 * 多账号协作的标签（iPhone 的 SwarmLine，Mac App 的 SwarmTags）：领队是「领队」，队员是「队员 名字」和它这一轮怎么样了（做完了绿、在等你橙、
 * 出错了红；读屏接着念这个状态是什么意思）；一次协作的第一行后面再写这次协作现在怎么样
 */
@Composable
private fun SwarmLine(tag: SwarmTag, turn: SwarmTurn?, note: String?) {
    TagLine { name ->
        if (tag.worker) {
            Tag("队员 " + tag.name)
            Box(Modifier.clearAndSetSemantics { contentDescription = Texts.swarmTurn(turn) + "。" + Texts.swarmTurnHelp(turn) }) {
                Tag(Texts.swarmTurn(turn), color = swarmColor(turn))
            }
        } else {
            Tag("领队", Glyph.People)
        }
        note?.let { Text(it, style = Type.caption, color = palette.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis, modifier = name) }
    }
}

/** 协作的队员左边那道竖线：离行的左边 21 dp（缩进的那 18 dp 里），上下照内容（去掉行上下的 11 dp） */
private fun DrawScope.drawRule(color: Color) {
    val x = 21.dp.toPx()
    val pad = 11.dp.toPx()
    drawLine(color, Offset(x, pad), Offset(x, size.height - pad), strokeWidth = 1.dp.toPx())
}

@Composable
private fun swarmColor(t: SwarmTurn?): Color? =
    when (t?.state) {
        SwarmTurn.State.Done -> palette.green
        SwarmTurn.State.Ask -> palette.orange
        SwarmTurn.State.Failed -> palette.red
        else -> null
    }

/** 接不上的会话（iPhone 的 state(ending:)）：正在结束；宿主没有回应（被挂起了、睡着了）是「无响应」；离线 */
@Composable
private fun SessionState(s: RemoteSession, ending: Boolean) {
    if (ending) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            Spinner(14.dp)
            Text("正在结束…", style = Type.caption, color = palette.secondary)
        }
    } else if (!s.attachable) {
        Text(if (s.busy) "无响应" else "离线", style = Type.caption, color = palette.secondary)
    }
}

/**
 * 一个会话：状态点、名字（起了别名的是别名，后面灰着写是哪个程序、哪个账号）、内容简介、在哪个文件夹、开了多久；点一下接入（终端那一页）。
 * 已经开着它的终端的（平板分栏里显示着的：「已接入」）换过去（和 Mac App 的「切换」一样）。长按弹出菜单（接入、只看，不操作；开着的是切换到
 * 它的终端、换一种接法、断开；起别名（重命名）；共享给别人；能操作的还能结束会话：先问一句；多账号协作的领队还有「看板」，会话离线了也有），会话列表里
 * 左滑露出「结束」、领队右滑露出「看板」（iPhone 的 swipeActions；账号页里没有：swipable）。正在结束的右边转圈、写「正在结束…」。
 * lift：会话列表里长按拖的手势（长按了没挪就放手时由它弹出菜单，见 SessionRows）；null 时长按直接弹出菜单（账号页）。actions：读屏的「上移」「下移」。
 * movable：排序时有没有把手（同一次协作的队员跟着第一行挪，自己没有）；nested：协作的队员，缩进、左边一道竖线，挂在领队下面（Mac App 的 SwarmBlock）；
 * swarmNote：一次协作的第一行里那一句（swarmNote）
 */
@Composable
internal fun SessionRow(
    model: AppModel,
    state: AppState,
    p: Peer,
    s: RemoteSession,
    now: Double,
    menu: Boolean,
    onMenu: (Boolean) -> Unit,
    sorting: Boolean = false,
    swipable: Boolean = true,
    handle: Modifier = Modifier,
    lift: Modifier? = null,
    actions: List<CustomAccessibilityAction> = emptyList(),
    movable: Boolean = true,
    nested: Boolean = false,
    swarmNote: String? = null,
) {
    val ending = s.sid in state.endingSessions
    // 字大到右边那几个字占掉三分之一行时，它写到下面
    val below = fewWords()
    val detail = Texts.sessionDetail(s, now, state.sessionCents(s, p))
    val canEnd = s.attachable && s.info.canEnd && !ending
    var confirming by remember(s.sid) { mutableStateOf(false) }
    // 正在起别名（弹出的框）；宿主说改得了的（能操作、电脑上的 cca 认）、没在等上一次改名的回话时才能改
    var renaming by remember(s.sid) { mutableStateOf(false) }
    val canRename = s.attachable && s.info.canRename && s.sid !in state.renamingSessions
    // 共享给 Team 里的设备、Team 外面的人（经远程管理请那台电脑做）
    val canShare = s.attachable && !ending && state.canOpenShare(s, p)
    // 这个会话在 App 里开着、还接着的终端（平板分栏里显示着的；手机上看得到列表时一个都没接着）：点一下换过去，不再接一次
    val open = liveTerminal(state, p, s.sid)
    // 多账号协作的领队：这次协作的看板（电脑让这台手机管理它时，经远程管理要；会话离线了也看得了）
    val canBoard = !sorting && state.canOpenBoard(s, p)
    val hint = when {
        !s.attachable -> if (s.busy) "电脑没有回应（可能已休眠）" else "电脑离线"
        open != null -> "已接入：切换到它的终端"
        s.info.viewOnly -> "打开终端查看这个会话"
        else -> "打开终端，查看和操作这个会话"
    } + (if (canBoard) "。长按或右滑可以看这次协作的看板" else "")
    val reattach = open?.let { if (it.readOnly) "改成可以操作（重新接入）" else "改成只看（重新接入）" }
    // 左滑：露出右边红色的「结束」；领队右滑：露出左边蓝色的「看板」（滑过一半放手停在露出来，不然缩回去）；点这一行先缩回去
    val reveal = with(LocalDensity.current) { SessionRow.swipeWidth.toPx() }
    var shift by remember(s.sid) { mutableFloatStateOf(0f) }
    val scope = rememberCoroutineScope()
    val swipesEnd = swipable && canEnd && !sorting
    val swipesBoard = swipable && canBoard
    val swipes = swipesEnd || swipesBoard
    // 缩回去、停在露出来的动画：一次只有一个，手指又按上来、点了「结束」时停掉（不然和手指抢着改 shift）
    val settling = remember(s.sid) { mutableStateOf<Job?>(null) }
    fun settle(to: Float) {
        settling.value?.cancel()
        settling.value = scope.launch { animate(shift, to) { v, _ -> shift = v } }
    }
    LaunchedEffect(swipesEnd, swipesBoard) {
        if ((!swipesEnd && shift < 0f) || (!swipesBoard && shift > 0f)) {
            settling.value?.cancel()
            shift = 0f
        }
    }
    val menuActions = buildList {
        addAll(actions)
        if (s.attachable && !sorting) {
            if (open != null) {
                if (!s.info.viewOnly && reattach != null) {
                    add(CustomAccessibilityAction(reattach) {
                        model.attach(s, p, readOnly = !open.readOnly)
                        true
                    })
                }
                add(CustomAccessibilityAction("断开") {
                    model.closeTerminal(open)
                    true
                })
            } else {
                add(CustomAccessibilityAction("只看，不操作") {
                    model.attach(s, p, readOnly = true)
                    true
                })
            }
            if (canRename) {
                add(CustomAccessibilityAction("重命名…") {
                    renaming = true
                    true
                })
            }
            if (canShare) {
                add(CustomAccessibilityAction(Texts.shareMenu) {
                    model.openShare(s, p)
                    true
                })
            }
            if (canEnd) {
                add(CustomAccessibilityAction("结束会话…") {
                    confirming = true
                    true
                })
            }
        }
        if (canBoard) {
            add(CustomAccessibilityAction("看板") {
                model.openBoard(s, p)
                true
            })
        }
    }
    val longPress = lift == null && (s.attachable || canBoard) && !sorting
    // 协作的队员左边那道竖线（iPhone 的 .quaternary）：内容那么高、离行的左边 21 dp
    val rule = palette.hairline
    Box(Modifier.fillMaxWidth()) {
        if (shift > 0f) {
            Box(Modifier.matchParentSize(), contentAlignment = Alignment.CenterStart) {
                Column(
                    Modifier.fillMaxHeight().width(SessionRow.swipeWidth).background(palette.accent)
                        .clickable(role = Role.Button) {
                            settling.value?.cancel()
                            shift = 0f
                            model.openBoard(s, p)
                        },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    GlyphIcon(Glyph.Board, tint = Color.White, size = 20.dp)
                    Text("看板", style = Type.caption.copy(fontWeight = FontWeight.SemiBold), color = Color.White)
                }
            }
        }
        if (shift < 0f) {
            Box(Modifier.matchParentSize(), contentAlignment = Alignment.CenterEnd) {
                Column(
                    Modifier.fillMaxHeight().width(SessionRow.swipeWidth).background(palette.red)
                        .clickable(role = Role.Button) {
                            settling.value?.cancel()
                            shift = 0f
                            confirming = true
                        },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    GlyphIcon(Glyph.Stop, tint = Color.White, size = 20.dp)
                    Text("结束", style = Type.caption.copy(fontWeight = FontWeight.SemiBold), color = Color.White)
                }
            }
        }
        Row(
            // testTag：box.sh 的 drag_check 经 uiautomator 找这几行。长按拖的手势在 clickable 里面：先收到抬手，拖完放手不算点开
            Modifier.fillMaxWidth()
                .offset { IntOffset(shift.roundToInt(), 0) }
                .then(if (shift != 0f) Modifier.background(palette.card) else Modifier)
                .testTag("session")
                .semantics { if (menuActions.isNotEmpty()) customActions = menuActions }
                .pointerInput(s.sid, swipesEnd, swipesBoard) {
                    if (!swipes) return@pointerInput
                    detectHorizontalDragGestures(
                        onDragStart = { settling.value?.cancel() },
                        onDragEnd = {
                            settle(
                                when {
                                    shift < -reveal / 2 -> -reveal
                                    shift > reveal / 2 -> reveal
                                    else -> 0f
                                },
                            )
                        },
                        onDragCancel = { settle(0f) },
                    ) { change, dx ->
                        change.consume()
                        shift = (shift + dx).coerceIn(if (swipesEnd) -reveal else 0f, if (swipesBoard) reveal else 0f)
                    }
                }
                .combinedClickable(
                    enabled = (s.attachable || canBoard || shift != 0f) && !sorting,
                    onClickLabel = hint,
                    role = Role.Button,
                    onLongClickLabel = if (longPress) "更多操作" else null,
                    onLongClick = if (longPress) ({ onMenu(true) }) else null,
                ) {
                    if (shift != 0f) settle(0f) else if (s.attachable) model.attach(s, p, readOnly = open?.readOnly ?: false)
                }
                .then(lift ?: Modifier)
                .then(if (nested) Modifier.drawBehind { drawRule(rule) } else Modifier)
                .padding(start = if (nested) 34.dp else 16.dp, end = if (sorting) 4.dp else 14.dp, top = 11.dp, bottom = 11.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            StatusDot(if (s.attachable) Dot.On else if (s.busy) Dot.Busy else Dot.Off)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                TagLine { name ->
                    Text(
                        Texts.sessionName(s),
                        style = Type.body.copy(fontWeight = FontWeight.Medium),
                        color = palette.primary,
                        maxLines = oneLine(),
                        overflow = TextOverflow.Ellipsis,
                        modifier = name,
                    )
                    // 起了别名的：后面再写是哪个程序、哪个账号（和 Mac App 一样）
                    Texts.sessionAside(s)?.let {
                        Text(it, style = Type.subheadline, color = palette.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis, modifier = name)
                    }
                    if (s.info.viewOnly) Tag("只看", Glyph.Eye)
                    if (open != null) Tag("已接入", color = palette.green)
                }
                s.info.swarm?.let { SwarmLine(it, s.info.turn, swarmNote) }
                // 内容简介（会话的标题）：有才有
                Texts.nonEmpty(s.info.topic)?.let {
                    Text(it, style = Type.subheadline, color = palette.primary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)
                }
                // 并行评审有意见等着定交不交（Codex、Antigravity 的会话，能操作的配对才有：会话的说明里的 review；Mac App 会话那一行底下的那一排）：
                // 接进去在终端上面定
                s.info.review?.takeIf { it.pending }?.let { r ->
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        GlyphIcon(Glyph.Bubble, tint = palette.secondary, size = 14.dp)
                        Text(Texts.reviewWaiting(r.n, r.to), style = Type.caption, color = palette.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)
                    }
                }
                // 共享着的（会话的说明里的 shared，能操作的配对才有）：给了几个；给了谁在长按菜单的「共享…」里看
                if (s.info.shared > 0) {
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(5.dp)) {
                        GlyphIcon(Glyph.People, tint = palette.secondary, size = 14.dp)
                        Text(Texts.shareRow(s.info.shared), style = Type.caption, color = palette.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)
                    }
                }
                if (detail.isNotEmpty()) {
                    Text(
                        detail,
                        style = Type.caption.copy(fontFeatureSettings = Type.digits),
                        color = palette.secondary,
                        maxLines = oneLine(4),
                        overflow = middleCut(),
                    )
                }
                if (below) SessionState(s, ending)
            }
            Spacer(Modifier.width(6.dp))
            when {
                sorting && !movable -> {}
                sorting ->
                    Box(handle.size(44.dp).semantics { contentDescription = "拖动调整先后" }, contentAlignment = Alignment.Center) {
                        GlyphIcon(Glyph.Handle, tint = palette.tertiary, size = 22.dp)
                    }
                ending || !s.attachable -> if (!below) SessionState(s, ending)
                else -> GlyphIcon(Glyph.Chevron, tint = palette.tertiary, size = 14.dp)
            }
        }
        // 长按弹出的菜单（iPhone 的 contextMenu）：接得上时、能看看板时有
        DropdownMenu(menu && (s.attachable || canBoard), onDismissRequest = { onMenu(false) }, offset = DpOffset(16.dp, 0.dp)) {
            // 领队离线了：只有「看板」
            if (s.attachable && open != null) {
                MenuRow("切换到它的终端", Glyph.ArrowCircle) {
                    onMenu(false)
                    model.show(open)
                }
                if (!s.info.viewOnly && reattach != null) {
                    MenuRow(reattach, if (open.readOnly) Glyph.Keyboard else Glyph.Eye) {
                        onMenu(false)
                        model.attach(s, p, readOnly = !open.readOnly)
                    }
                }
                MenuRow("断开", Glyph.XCircle, sub = "会话仍在电脑上运行") {
                    onMenu(false)
                    model.closeTerminal(open)
                }
            } else if (s.attachable) {
                if (!s.info.viewOnly) {
                    MenuRow("接入", Glyph.Terminal) {
                        onMenu(false)
                        model.attach(s, p, readOnly = false)
                    }
                }
                MenuRow("只看，不操作", Glyph.Eye) {
                    onMenu(false)
                    model.attach(s, p, readOnly = true)
                }
            }
            // 起别名：记在会话里，电脑上、Mac App、别的手机都照它显示
            if (canRename) {
                MenuRow("重命名…", Glyph.Pencil) {
                    onMenu(false)
                    renaming = true
                }
            }
            if (canShare) {
                MenuRow(Texts.shareMenu, Glyph.People) {
                    onMenu(false)
                    model.openShare(s, p)
                }
            }
            if (canEnd) {
                MenuRow("结束会话…", Glyph.Stop, color = palette.red) {
                    onMenu(false)
                    confirming = true
                }
            }
            // 多账号协作的领队：这次协作的看板
            if (canBoard) {
                MenuRow("看板", Glyph.Board, sub = Texts.swarmBoardHint(s.info.swarm?.board ?: 0)) {
                    onMenu(false)
                    model.openBoard(s, p)
                }
            }
        }
    }
    if (confirming) EndSessionDialog(s, onDismiss = { confirming = false }) { model.end(s, p) }
    if (renaming) {
        SessionRenameDialog(s, p, onDismiss = { renaming = false }) { alias -> model.rename(s, p, alias) }
    }
}

/**
 * 给会话起个别名（iPhone 的 alert 里一个输入框）：打开时是现在的别名；「去掉别名」（起过的才有）。点了保存、去掉别名先关掉自己再 onRename
 */
@Composable
private fun SessionRenameDialog(s: RemoteSession, p: Peer, onDismiss: () -> Unit, onRename: (String) -> Unit) {
    var draft by remember(s.sid) { mutableStateOf(s.info.alias) }
    val focus = remember { FocusRequester() }
    val save = {
        onDismiss()
        onRename(draft)
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("给会话起个别名") },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(
                    "「" + Texts.sessionTitle(s) + "」（在「" + p.name + "」上）。别名记在会话里：电脑、Mac App、手机上都显示这个名字，会话结束后就没了。最多 " +
                        SessionInfo.aliasMax + " 个字。",
                )
                OutlinedTextField(
                    draft,
                    { draft = it },
                    modifier = Modifier.fillMaxWidth().focusRequester(focus),
                    singleLine = true,
                    label = { Text("别名") },
                    placeholder = { Text("比如「修登录超时」") },
                    keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                    keyboardActions = KeyboardActions(onDone = { save() }),
                )
                // 和输入框在同一个组合里（对话框的窗口另外组合）：输入框装上以后才要焦点
                LaunchedEffect(Unit) { focus.requestFocus() }
            }
        },
        confirmButton = { TextButton(onClick = save) { Text("保存") } },
        dismissButton = {
            Row {
                if (s.info.alias.isNotEmpty()) {
                    TextButton(onClick = {
                        onDismiss()
                        onRename("")
                    }) { Text("去掉别名") }
                }
                TextButton(onClick = onDismiss) { Text("取消") }
            }
        },
    )
}

/** 这个会话在 App 里开着、还接着的终端：断了、结束了的不算（跟着终端的状态变，不等下一次查列表） */
@Composable
internal fun liveTerminal(state: AppState, p: Peer, sid: String): TerminalSession? {
    val t = state.openTerminal(sid, p.pid) ?: return null
    val ui by t.ui.collectAsState()
    return if (ui.isClosed) null else t
}

/** 结束会话前问的一句（iPhone 的 alert；会话列表、终端那一页一样）：点了「结束会话」先关掉自己再 onEnd */
@Composable
internal fun EndSessionDialog(s: RemoteSession, onDismiss: () -> Unit, onEnd: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("结束这个会话？") },
        text = { Text(Texts.endSessionWarning(s)) },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onEnd()
            }) { Text("结束会话", color = palette.red) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("取消") } },
    )
}

object SessionRow {
    /** 左滑露出来的「结束」有多宽 */
    val swipeWidth = 88.dp
}

@Composable
private fun Footer(state: AppState, now: Double) {
    Column(Modifier.fillMaxWidth().padding(start = 16.dp, end = 16.dp, top = 16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        val at = state.fetchedAt
        if (state.loading && at == null) {
            Spinner(16.dp)
        } else if (at != null) {
            Text(Texts.agoPhrase(now - at) + "查询", style = Type.footnote.copy(fontFeatureSettings = Type.digits), color = palette.secondary)
        }
        Text(
            if (state.sharedOnly) Texts.sharedOnlyFooter
            else "只有电脑上用 cca 启动、且打开了「之后启动的会话可以重新接入」的会话才会显示在这里。断开后，会话仍在电脑上运行。",
            style = Type.footnote,
            color = palette.secondary,
        )
        Spacer(Modifier.height(4.dp))
    }
}
