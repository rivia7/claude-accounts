package com.cca.remote.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectDragGesturesAfterLongPress
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.LargeTopAppBar
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.State
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.shadow
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.onSizeChanged
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.platform.testTag
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.zIndex
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import kotlinx.coroutines.delay

/**
 * 会话列表（iPhone 的 SessionsView）：一台电脑一组（照配对的先后），组里是它上面这台手机能接入的会话。看得见时 15 秒查一次，
 * 下拉也查。「排序」：拖动右边的把手调整会话的先后，不点它也能长按一行拖（读屏用这一行的「上移」「下移」）
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Sessions(model: AppModel, state: AppState, openSettings: () -> Unit) {
    val scroll = TopAppBarDefaults.exitUntilCollapsedScrollBehavior()
    val download = rememberDownload(model)
    BackHandler(state.sorting) { model.setSorting(false) }
    Scaffold(
        Modifier.nestedScroll(scroll.nestedScrollConnection),
        containerColor = palette.grouped,
        topBar = {
            LargeTopAppBar(
                title = { PageTitle("远程会话", state.demo) },
                navigationIcon = { Box(Modifier.size(48.dp), contentAlignment = Alignment.Center) { RemoteMark(22.dp) } },
                actions = {
                    if (state.sorting || state.sortable) {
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
                    IconButton(onClick = { model.startPairing() }, modifier = Modifier.semantics { contentDescription = "和另一台电脑配对" }) {
                        GlyphIcon(Glyph.Qr)
                    }
                    IconButton(onClick = openSettings, modifier = Modifier.semantics { contentDescription = "设置" }) { GlyphIcon(Glyph.Gear) }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.grouped, scrolledContainerColor = palette.grouped),
                scrollBehavior = scroll,
            )
        },
    ) { pad ->
        val now by rememberNow(state.fetchedAt)
        val dir = LocalLayoutDirection.current
        PullToRefreshBox(
            isRefreshing = state.refreshing,
            onRefresh = { model.pullRefresh() },
            modifier = Modifier.fillMaxSize().padding(top = pad.calculateTopPadding()),
        ) {
            LazyColumn(
                Modifier.fillMaxSize(),
                contentPadding = PaddingValues(
                    start = pad.calculateStartPadding(dir) + 16.dp,
                    end = pad.calculateEndPadding(dir) + 16.dp,
                    top = 4.dp,
                    bottom = pad.calculateBottomPadding() + 28.dp,
                ),
                horizontalAlignment = Alignment.CenterHorizontally,
            ) {
                if (state.demo) {
                    item(key = "demo") {
                        Box(Modifier.widthIn(max = 640.dp).padding(bottom = 4.dp)) {
                            Banner(Glyph.Sparkles, palette.accent, "演示模式", "这里的电脑和会话是模拟的，不联网。") {
                                SmallButton("退出演示", onClick = { model.leaveDemo() })
                            }
                        }
                    }
                }
                state.appUpdateBanner?.let { v ->
                    item(key = "app-update") {
                        Box(Modifier.widthIn(max = 640.dp).padding(bottom = 4.dp)) {
                            Banner(Glyph.Download, palette.accent, Texts.appUpdate(v), Texts.appUpdateHint) {
                                SmallButton("下载", onClick = download)
                                SmallButton("以后再说", onClick = { model.dismissAppUpdate() }, color = palette.secondary)
                            }
                        }
                    }
                }
                for (p in state.peers) {
                    item(key = "h " + p.pid) { Column(Modifier.widthIn(max = 640.dp)) { MachineHeader(p, state.listing(p)) } }
                    item(key = "g " + p.pid) { Column(Modifier.widthIn(max = 640.dp)) { Machine(model, state, p, now) } }
                }
                item(key = "footer") { Column(Modifier.widthIn(max = 640.dp)) { Footer(state, now) } }
            }
        }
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

/** 一台电脑的标题行（和 Mac App 的 MachineLine 一样：电脑图标、名字、标签） */
@Composable
private fun MachineHeader(p: Peer, l: PeerListing?) {
    Row(
        Modifier.fillMaxWidth().padding(start = 4.dp, end = 4.dp, top = 20.dp, bottom = 8.dp).semantics(mergeDescendants = true) { heading() },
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
        p.team?.let { Tag(it) }
        // 那台电脑只让这台手机看、不让操作
        if (l?.status?.allow == "view") Tag("只看", Glyph.Eye)
    }
}

/** 一台电脑下面的那一组：还没查到、对方取消了配对、没问到、不让接入、没有会话，或者它的会话 */
@Composable
private fun Machine(model: AppModel, state: AppState, p: Peer, now: Double) {
    val l = state.listing(p)
    val failure = l?.failure
    Group {
        when {
            l == null -> Row(Modifier.padding(16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Spinner()
                Text("正在查询…", style = Type.callout, color = palette.secondary)
            }
            l.gone -> {
                Note(Glyph.Info, palette.secondary, "对方已取消配对，需要重新配对才能继续使用。")
                RowDivider()
                ActionRow("移除", onClick = { model.unpair(p) }, color = palette.red)
            }
            failure != null -> Note(Glyph.Warning, palette.orange, Texts.listFailure(failure.code), textColor = palette.orange)
            // 那台电脑改成了不让这台手机接入
            l.status?.off == true && l.sessions.isEmpty() -> Note(Glyph.NoSign, palette.secondary, "电脑已不允许这台手机接入。")
            l.sessions.isEmpty() ->
                Text(
                    Texts.noSessions(launch = false, remoteOff = l.status?.remoteOn == false),
                    style = Type.callout,
                    color = palette.secondary,
                    modifier = Modifier.padding(16.dp),
                )
            else -> SessionRows(model, state, p, l, now)
        }
    }
}

@Composable
private fun Note(glyph: Glyph, tint: androidx.compose.ui.graphics.Color, text: String, textColor: androidx.compose.ui.graphics.Color = palette.secondary) {
    Row(Modifier.fillMaxWidth().padding(16.dp), horizontalArrangement = Arrangement.spacedBy(10.dp)) {
        GlyphIcon(glyph, tint = tint, size = 18.dp, modifier = Modifier.padding(top = 1.dp))
        Text(text, style = Type.callout, color = textColor)
    }
}

/**
 * 一台电脑的会话，照这台手机记着的先后。拖动调整先后，只在这一组里挪：排序时拖右边的把手，不点「排序」也能长按一行拖（和 iPhone 一样）；
 * 读屏用这一行的「上移」「下移」。拖的时候照开始拖时的那一份排（列表刷新了也不打断），放手时交给 AppModel.moveSessions（对上现在的列表、整组记下来）
 */
@Composable
private fun SessionRows(model: AppModel, state: AppState, p: Peer, l: PeerListing, now: Double) {
    val sorted = state.sessions(l)
    val ids = sorted.map { it.sid }
    val byId = sorted.associateBy { it.sid }
    // 这几样只建一次：手势（pointerInput）不跟着重组换新，读的写的要一直是同一份
    var order by remember { mutableStateOf(ids) }
    var dragging by remember { mutableStateOf<String?>(null) }
    var offset by remember { mutableFloatStateOf(0f) }
    val heights = remember { HashMap<String, Int>() }
    val latestIds by rememberUpdatedState(ids)
    val latestListing by rememberUpdatedState(l)
    val haptic = LocalHapticFeedback.current
    val shown = if (dragging != null) order else ids

    fun start(sid: String) {
        order = latestIds
        dragging = sid
        offset = 0f
    }

    // 挪过相邻那一行的一半就和它换位置
    fun drag(sid: String, dy: Float) {
        offset += dy
        val at = order.indexOf(sid)
        if (offset > 0 && at in 0 until order.lastIndex) {
            val h = heights[order[at + 1]] ?: 0
            if (h > 0 && offset > h / 2f) {
                order = moved(order, at, at + 1)
                offset -= h
            }
        } else if (offset < 0 && at > 0) {
            val h = heights[order[at - 1]] ?: 0
            if (h > 0 && -offset > h / 2f) {
                order = moved(order, at, at - 1)
                offset += h
            }
        }
    }

    fun end() {
        if (dragging == null) return
        val next = order
        dragging = null
        offset = 0f
        model.moveSessions(latestListing, next)
    }

    // 读屏的「上移」「下移」：照现在的列表挪一格
    fun step(sid: String, by: Int): Boolean {
        val at = latestIds.indexOf(sid)
        if (at < 0 || at + by !in latestIds.indices) return false
        model.moveSessions(latestListing, moved(latestIds, at, at + by))
        return true
    }

    Column {
        shown.forEachIndexed { i, sid ->
            val s = byId[sid] ?: return@forEachIndexed
            key(sid) {
                val lifted = dragging == sid
                Column(
                    Modifier.zIndex(if (lifted) 1f else 0f)
                        .graphicsLayer { translationY = if (lifted) offset else 0f }
                        .then(if (lifted) Modifier.shadow(8.dp).background(palette.card) else Modifier)
                        .onSizeChanged { heights[sid] = it.height },
                ) {
                    if (i > 0) RowDivider(start = 36.dp)
                    val handle = Modifier.pointerInput(sid) {
                        detectDragGestures(
                            onDragStart = { _: Offset -> start(sid) },
                            onDragEnd = { end() },
                            onDragCancel = { end() },
                        ) { change, amount ->
                            change.consume()
                            drag(sid, amount.y)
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
                                onDragEnd = { end() },
                                onDragCancel = { end() },
                            ) { change, amount ->
                                change.consume()
                                drag(sid, amount.y)
                            }
                        }
                    }
                    val actions = buildList {
                        if (i > 0) add(CustomAccessibilityAction("上移") { step(sid, -1) })
                        if (i < shown.lastIndex) add(CustomAccessibilityAction("下移") { step(sid, 1) })
                    }
                    SessionRow(
                        s,
                        Texts.sessionDetail(s, now, state.sessionCents(s, p)),
                        sorting = state.sorting,
                        handle = handle,
                        lift = lift,
                        actions = actions,
                        onOpen = { model.attach(s, p, readOnly = false) },
                    )
                }
            }
        }
    }
}

private fun moved(list: List<String>, from: Int, to: Int): List<String> = list.toMutableList().apply { add(to, removeAt(from)) }

/** 一个会话：状态点、名字、内容简介、在哪个文件夹、开了多久；点一下接入（终端那一页）。lift：长按拖的手势；actions：读屏的「上移」「下移」 */
@Composable
private fun SessionRow(
    s: RemoteSession,
    detail: String,
    sorting: Boolean,
    handle: Modifier,
    lift: Modifier,
    actions: List<CustomAccessibilityAction>,
    onOpen: () -> Unit,
) {
    val hint = when {
        !s.attachable -> if (s.busy) "电脑没有回应（可能已休眠）" else "电脑离线"
        s.info.viewOnly -> "打开终端查看这个会话"
        else -> "打开终端，查看和操作这个会话"
    }
    Row(
        // testTag：box.sh 的 drag_check 经 uiautomator 找这几行。长按拖的手势在 clickable 里面：先收到抬手，拖完放手不算点开
        Modifier.fillMaxWidth()
            .testTag("session")
            .semantics { if (actions.isNotEmpty()) customActions = actions }
            .clickable(enabled = s.attachable && !sorting, onClickLabel = hint, role = Role.Button, onClick = onOpen)
            .then(lift)
            .padding(start = 16.dp, end = if (sorting) 4.dp else 14.dp, top = 11.dp, bottom = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        StatusDot(if (s.attachable) Dot.On else if (s.busy) Dot.Busy else Dot.Off)
        Spacer(Modifier.width(12.dp))
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    Texts.sessionTitle(s),
                    style = Type.body.copy(fontWeight = FontWeight.Medium),
                    color = palette.primary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (s.info.viewOnly) Tag("只看", Glyph.Eye)
            }
            // 内容简介（会话的标题）：有才有
            Texts.nonEmpty(s.info.topic)?.let {
                Text(it, style = Type.subheadline, color = palette.primary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }
            if (detail.isNotEmpty()) {
                Text(
                    detail,
                    style = Type.caption.copy(fontFeatureSettings = Type.digits),
                    color = palette.secondary,
                    maxLines = 1,
                    overflow = TextOverflow.MiddleEllipsis,
                )
            }
        }
        Spacer(Modifier.width(6.dp))
        when {
            sorting ->
                Box(handle.size(44.dp).semantics { contentDescription = "拖动调整先后" }, contentAlignment = Alignment.Center) {
                    GlyphIcon(Glyph.Handle, tint = palette.tertiary, size = 22.dp)
                }
            // 宿主没有回应（被挂起了、睡着了）是「无响应」
            !s.attachable -> Text(if (s.busy) "无响应" else "离线", style = Type.caption, color = palette.secondary)
            else -> GlyphIcon(Glyph.Chevron, tint = palette.tertiary, size = 14.dp)
        }
    }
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
            "只有电脑上用 cca 启动、且打开了「之后启动的会话可以重新接入」的会话才会显示在这里。断开后，会话仍在电脑上运行。",
            style = Type.footnote,
            color = palette.secondary,
        )
        Spacer(Modifier.height(4.dp))
    }
}
