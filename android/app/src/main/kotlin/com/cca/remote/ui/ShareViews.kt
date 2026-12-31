// 会话共享的界面（docs/dev/remote.md「会话共享」；iPhone 的 Views/ShareViews.swift，照它做）：「共享会话」那一页，会话列表里别人共享来的一行。
// 共享、停止都是经远程管理请那台电脑做的（AppModel 的 share、makeShareLink、stopShare），共享给谁、能做什么照电脑说的显示
package com.cca.remote.ui

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.PersistableBundle
import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animate
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.SessionShare
import com.cca.remote.kit.ShareLife
import com.cca.remote.kit.ShareMember
import com.cca.remote.kit.SharedLink
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.ShareAsk
import com.cca.remote.model.SharePage
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlin.math.floor
import kotlin.math.roundToInt

/**
 * 「共享会话」那一页（iPhone 的 ShareSheet）：上面选给 Team 里的设备还是 Team 外面的人，各一块；下面是现在共享给了谁，能停。让对方操作、给 Team
 * 外面的链接，电脑上的 cca 要先问，就在这一页上问。开着时隔一会儿再问一次（有人打开了链接、开始看了）
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ShareScreen(model: AppModel, state: AppState, page: SharePage) {
    val close = { model.closeShare() }
    BackHandler { close() }
    val now by rememberNow(page.shares)
    val scope = rememberCoroutineScope()
    var refreshing by remember { mutableStateOf(false) }
    // 链接还没人打开时勤一点：打开了马上看得到是谁。App 在后台时不问
    val waiting = page.linkShare?.waiting == true
    LifecycleResumeEffect(page.key, waiting) {
        val job = scope.launch {
            while (true) {
                delay(if (waiting) 8_000L else 30_000L)
                model.fetchShare(page.key)
            }
        }
        onPauseOrDispose { job.cancel() }
    }
    Scaffold(
        containerColor = palette.grouped,
        topBar = {
            CenterAlignedTopAppBar(
                title = { SheetTitle(Texts.shareTitle, Texts.sessionName(page.session) + " · " + page.peer.name) },
                navigationIcon = { TextButton(onClick = close) { Text("关闭", style = Type.body) } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.grouped),
            )
        },
        bottomBar = { ShareBar(model, page) },
    ) { pad ->
        PullToRefreshBox(
            isRefreshing = refreshing,
            onRefresh = {
                scope.launch {
                    refreshing = true
                    try {
                        model.fetchShare(page.key)
                    } finally {
                        refreshing = false
                    }
                }
            },
            modifier = Modifier.fillMaxSize().padding(pad),
        ) {
            Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
                Column(Modifier.widthIn(max = PageColumn.width).fillMaxWidth().padding(horizontal = PageColumn.margin).padding(bottom = 28.dp)) {
                    GroupHeader(Texts.shareAbout)
                    if (page.ended) {
                        Group { IconNote(Glyph.Info, Texts.shareEnded) }
                    } else {
                        SegmentedChoice(listOf(false to Texts.shareInside, true to Texts.shareOutside), page.outside, "给谁", Modifier.fillMaxWidth()) { v ->
                            model.updateShare(page.key) { it.copy(outside = v) }
                        }
                        if (page.outside) ShareOutside(model, page, now) else ShareInside(model, page)
                    }
                    if (page.shares.isNotEmpty()) ShareGiven(model, page, now)
                }
            }
        }
    }
    // 电脑上的 cca 要先问的：问在这一页上。收起来的那一段动画里不再问（那时 shareFor 已经是 null）
    if (state.shareFor != null) page.ask?.let { ShareAskDialog(model, page, it) }
}

// ---- Team 里的设备

@Composable
private fun ShareInside(model: AppModel, page: SharePage) {
    val members = page.members
    val failed = page.membersError
    GroupHeader(page.team?.let { "「" + it + "」里的设备" } ?: Texts.shareInside)
    Group {
        when {
            failed != null -> {
                Warning(failed)
                RowDivider()
                ActionRow("重试", onClick = { model.loadShare(page.key) }, color = if (page.loading) palette.secondary else palette.accent, enabled = !page.loading)
            }
            members == null -> Loading("正在查询…")
            members.isEmpty() -> Text(Texts.shareNoMembers, style = Type.callout, color = palette.secondary, modifier = Modifier.padding(16.dp))
            else -> members.forEachIndexed { i, m ->
                if (i > 0) RowDivider()
                val picked = page.isChosen(m)
                MemberRow(m, page.current(m), picked, enabled = picked || page.picked.size < ManageOp.shareMax) { on ->
                    model.updateShare(page.key) { it.choose(m, on) }
                }
            }
        }
    }
    if (page.more > 0) GroupFooter(Texts.shareMore(page.more))
    if (failed != null || members?.isEmpty() == true) return
    Spacer(Modifier.height(22.dp))
    Group {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("对方", style = Type.body, color = palette.primary, modifier = Modifier.weight(1f))
            SegmentedChoice(listOf(false to Texts.shareAccess(false), true to Texts.shareAccess(true)), page.control, "对方能做什么") { v ->
                model.updateShare(page.key) { it.copy(control = v) }
            }
        }
        RowDivider()
        LifeRow(ShareLife.team, page.life, note = if (page.life == ShareLife.End) "最长 7 天" else null) { v ->
            model.updateShare(page.key) { it.copy(life = v) }
        }
    }
    GroupFooter(if (page.control) Texts.shareControlNote else Texts.shareViewNote)
}

/** Team 里的一台设备：名字、多久前来过；已经共享给它的说一声（再共享一次就是换掉）；点一下挑它、再点一下不挑了 */
@Composable
private fun MemberRow(m: ShareMember, current: SessionShare?, picked: Boolean, enabled: Boolean, pick: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth()
            .toggleable(value = picked, enabled = enabled, role = Role.Checkbox, onValueChange = pick)
            .alpha(if (enabled) 1f else 0.5f)
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            // 名字太长时省略中间的：几台名字一样时，编号写在最后面
            Text(m.name, style = Type.body.copy(fontWeight = FontWeight.Medium), color = palette.primary, maxLines = oneLine(), overflow = middleCut())
            // 已共享的写在第二行：放在名字后面，长一点的名字就看不全了
            Text(
                Texts.shareSeen(m.seenAge) + (current?.let { " · 已共享，" + Texts.shareAccess(it.control) } ?: ""),
                style = Type.caption,
                color = palette.secondary,
                maxLines = oneLine(),
                overflow = TextOverflow.Ellipsis,
            )
        }
        GlyphIcon(Glyph.Check, Modifier.alpha(if (picked) 1f else 0f), tint = palette.accent, size = 17.dp)
    }
}

/** 「共享多久」：右边点开是能选的几个；note：下面一行小字 */
@Composable
private fun LifeRow(all: List<ShareLife>, life: ShareLife, note: String?, pick: (ShareLife) -> Unit) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text("共享多久", style = Type.body, color = palette.primary)
            if (note != null) Text(note, style = Type.caption, color = palette.secondary)
        }
        FilterMenu(Texts.shareLife(life), on = false, spoken = "共享多久", choices = all.map { l -> MenuChoice(Texts.shareLife(l), l == life) { pick(l) } })
    }
}

// ---- Team 外面的人

@Composable
private fun ShareOutside(model: AppModel, page: SharePage, now: Double) {
    val context = LocalContext.current
    val link = page.link
    val s = page.linkShare
    GroupHeader(Texts.shareOutsideAbout)
    Group {
        if (link == null) {
            LifeRow(ShareLife.link, page.linkLife, note = "从对方打开链接时算起") { v -> model.updateShare(page.key) { it.copy(linkLife = v) } }
        } else {
            Column(
                Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 20.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                if (s?.waiting == true) ShareCode(link.url)
                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    GlyphIcon(
                        if (s == null) Glyph.XCircle else if (s.waiting) Glyph.Clock else Glyph.CheckCircle,
                        Modifier.padding(top = 2.dp),
                        tint = palette.primary,
                        size = 17.dp,
                    )
                    Text(Texts.shareLinkState(s, now), style = Type.callout.copy(fontFeatureSettings = Type.digits), color = palette.primary)
                }
                TagLine(spacing = 10.dp) {
                    if (s?.waiting == true) {
                        SmallButton("复制链接", onClick = {
                            copyLink(context, link)
                            model.updateShare(page.key) { it.copy(done = Texts.shareCopied, error = null) }
                        }, glyph = Glyph.Copy)
                    }
                    SmallButton(
                        "再开一个",
                        onClick = { model.updateShare(page.key) { it.forgetLink() } },
                        glyph = Glyph.Plus,
                        hint = "再给一个人：一个链接只能一台设备打开",
                    )
                }
            }
        }
    }
}

/**
 * 给对方扫的二维码（共享的链接）：白底黑点（深色外观下也是，相机认得出），一格是整数个像素、不插值，四周留白。链接变了才重算
 */
@Composable
private fun ShareCode(text: String) {
    val code = remember(text) { QrCode.of(text) } ?: return
    Canvas(
        Modifier.size(252.dp).background(Color.White, RoundedCornerShape(14.dp)).semantics {
            contentDescription = "给对方的手机扫的二维码"
            role = Role.Image
        },
    ) {
        val n = code.size
        val cell = floor((size.width - 32.dp.toPx()) / n).coerceAtLeast(1f)
        val from = floor((size.width - cell * n) / 2)
        for (y in 0 until n) {
            // 一行里挨着的黑格画成一条：格子之间没有缝
            var x = 0
            while (x < n) {
                val start = x
                while (x < n && code.black(x, y)) x++
                if (x > start) drawRect(Color.Black, Offset(from + start * cell, from + y * cell), Size((x - start) * cell, cell)) else x++
            }
        }
    }
}

/**
 * 复制共享的链接：标成敏感的，系统的剪贴板小窗里不显示内容（Android 13 起；ClipDescription.EXTRA_IS_SENSITIVE 是 API 33 才有的常量，更早的系统
 * 不认，放着也没事）。链接 10 分钟没人打开就作废，不用另外清
 */
private fun copyLink(c: Context, link: SharedLink) {
    val clip = ClipData.newPlainText("cca", link.url)
    clip.description.extras = PersistableBundle().apply { putBoolean("android.content.extra.IS_SENSITIVE", true) }
    c.getSystemService(ClipboardManager::class.java)?.setPrimaryClip(clip)
}

// ---- 正在共享

@Composable
private fun ShareGiven(model: AppModel, page: SharePage, now: Double) {
    GroupHeader(Texts.shareNow)
    Group {
        page.shares.forEachIndexed { i, s ->
            if (i > 0) RowDivider()
            Row(
                Modifier.fillMaxWidth().padding(start = 16.dp, end = 12.dp, top = 10.dp, bottom = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Column(Modifier.weight(1f).semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text(Texts.shareName(s), style = Type.body.copy(fontWeight = FontWeight.Medium), color = palette.primary, maxLines = oneLine(), overflow = middleCut())
                    Text(Texts.shareDetail(s, now), style = Type.caption.copy(fontFeatureSettings = Type.digits), color = palette.secondary)
                }
                SmallButton(
                    Texts.shareStop,
                    onClick = { model.stopShare(page.key, s) },
                    enabled = !page.busy,
                    hint = if (page.busy) null else if (s.waiting) "链接马上作废" else "对方马上就看不到了",
                )
            }
        }
    }
}

/**
 * 底下：上一次做成了什么、没做成的原因（读屏念出来），下面是主按钮。会话结束了、链接已经开好了（要再给一个人点「再开一个」）就没有主按钮，
 * 两样都没有时整条没有
 */
@Composable
private fun ShareBar(model: AppModel, page: SharePage) {
    val acts = !page.ended && (!page.outside || page.link == null)
    val wrong = page.error != null
    val said = page.error ?: page.done
    if (!acts && said == null) return
    Column(
        Modifier.fillMaxWidth().background(palette.grouped).navigationBarsPadding().padding(horizontal = 20.dp, vertical = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (said != null) {
            val tint = if (wrong) palette.orange else palette.secondary
            Row(
                Modifier.widthIn(max = 600.dp).semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                GlyphIcon(if (wrong) Glyph.Warning else Glyph.CheckCircle, Modifier.padding(top = 1.dp), tint = tint, size = 15.dp)
                Text(said, style = Type.footnote, color = tint)
            }
        }
        if (acts) {
            BigButton(
                if (page.outside) "生成链接…" else "共享",
                onClick = { if (page.outside) model.makeShareLink(page.key) else model.share(page.key) },
                modifier = Modifier.widthIn(max = 600.dp),
                enabled = if (page.outside) page.canMakeLink else page.canShare,
                busy = page.busy,
            )
        }
    }
}

/** 共享前电脑上的 cca 要先问的（让对方操作、给 Team 外面的链接）：照它问的那几句问，点了同意才做 */
@Composable
private fun ShareAskDialog(model: AppModel, page: SharePage, ask: ShareAsk) {
    val answer = { yes: Boolean -> model.answerShare(page.key, ask, yes) }
    AlertDialog(
        onDismissRequest = { answer(false) },
        title = { Text(ask.title) },
        text = { Text(listOf(ask.question, ask.detail).filter { it.isNotEmpty() }.joinToString("\n")) },
        confirmButton = {
            TextButton(onClick = { answer(true) }) { Text(if (ask.op is ManageOp.ShareLink) "生成链接" else "共享", color = palette.accent) }
        },
        dismissButton = { TextButton(onClick = { answer(false) }) { Text("取消") } },
    )
}

// ---- 会话列表里别人共享来的一行

/**
 * 别人共享给这台手机的一个会话（「共享给你的」里的一行）：状态点、名字、是哪台机器上的、共享到什么时候；点一下看它（只能看），已经开着它的终端的
 * 换过去。不想看了左滑、长按「不再显示」：共享也就没有了，对方那边看得到。左滑只露出按钮，不会一滑到底就去掉（和会话那几行的「结束」一样）
 */
@Composable
internal fun SharedRow(model: AppModel, state: AppState, p: Peer, now: Double) {
    val sid = p.share?.sid ?: return
    val l = state.listing(p)
    val s = l?.sessions?.firstOrNull { it.sid == sid }
    val failure = l?.failure
    val open = liveTerminal(state, p, sid)
    val attachable = s?.attachable == true
    val hint = when {
        s == null -> null
        attachable -> if (open != null) "已接入：切换到它的终端" else "打开终端查看这个会话"
        s.busy -> "对方的电脑没有回应（可能已休眠）"
        else -> "对方的电脑离线"
    }
    // 接不进去的说一声；字大到一行只有几个字时写到下面（同 SessionRow）
    val stateWords = if (attachable || l == null || failure != null) null else if (s?.busy == true) "无响应" else "离线"
    val below = fewWords()
    val sorting = state.sorting
    var menu by remember(p.pid) { mutableStateOf(false) }
    // 左滑：露出右边橙色的「不再显示」（滑过一半放手停在露出来，不然缩回去），点这一行先缩回去
    val reveal = with(LocalDensity.current) { SessionRow.swipeWidth.toPx() }
    var shift by remember(p.pid) { mutableFloatStateOf(0f) }
    val scope = rememberCoroutineScope()
    val settling = remember(p.pid) { mutableStateOf<Job?>(null) }
    fun settle(to: Float) {
        settling.value?.cancel()
        settling.value = scope.launch { animate(shift, to) { v, _ -> shift = v } }
    }
    LaunchedEffect(sorting) {
        if (sorting) {
            settling.value?.cancel()
            shift = 0f
        }
    }
    Box(Modifier.fillMaxWidth()) {
        if (shift < 0f) {
            Box(Modifier.matchParentSize(), contentAlignment = Alignment.CenterEnd) {
                Column(
                    Modifier.fillMaxHeight().width(SessionRow.swipeWidth).background(palette.orange)
                        .clickable(role = Role.Button) {
                            settling.value?.cancel()
                            shift = 0f
                            model.hideShared(p)
                        },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    GlyphIcon(Glyph.EyeSlash, tint = Color.White, size = 20.dp)
                    Text(Texts.shareHide, style = Type.caption.copy(fontWeight = FontWeight.SemiBold), color = Color.White)
                }
            }
        }
        Row(
            Modifier.fillMaxWidth()
                .offset { IntOffset(shift.roundToInt(), 0) }
                .then(if (shift != 0f) Modifier.background(palette.card) else Modifier)
                .semantics(mergeDescendants = true) {
                    if (!sorting) {
                        customActions = listOf(
                            CustomAccessibilityAction(Texts.shareHide) {
                                model.hideShared(p)
                                true
                            },
                        )
                    }
                }
                .pointerInput(p.pid, sorting) {
                    if (sorting) return@pointerInput
                    detectHorizontalDragGestures(
                        onDragStart = { settling.value?.cancel() },
                        onDragEnd = { settle(if (shift < -reveal / 2) -reveal else 0f) },
                        onDragCancel = { settle(0f) },
                    ) { change, dx ->
                        change.consume()
                        shift = (shift + dx).coerceIn(-reveal, 0f)
                    }
                }
                .then(
                    when {
                        sorting -> Modifier
                        attachable || shift != 0f -> Modifier.combinedClickable(
                            onClickLabel = hint,
                            role = Role.Button,
                            onLongClickLabel = "更多操作",
                            onLongClick = { menu = true },
                        ) {
                            if (shift != 0f) settle(0f) else if (s != null) model.attach(s, p, readOnly = true)
                        }
                        // 接不上的：点了没有反应，长按照样有菜单（不再显示）
                        else -> Modifier.pointerInput(p.pid) { detectTapGestures(onLongPress = { menu = true }) }
                    },
                )
                .padding(start = 16.dp, end = 14.dp, top = 11.dp, bottom = 11.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            StatusDot(if (s == null) Dot.Pending else if (attachable) Dot.On else if (s.busy) Dot.Busy else Dot.Off)
            Spacer(Modifier.width(12.dp))
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
                TagLine { name ->
                    Text(
                        s?.let { Texts.sessionName(it) } ?: Texts.sharedSession,
                        style = Type.body.copy(fontWeight = FontWeight.Medium),
                        color = palette.primary,
                        maxLines = oneLine(),
                        overflow = TextOverflow.Ellipsis,
                        modifier = name,
                    )
                    s?.let { Texts.sessionAside(it) }?.let {
                        Text(it, style = Type.subheadline, color = palette.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis, modifier = name)
                    }
                    Tag("只看", Glyph.Eye)
                    if (open != null) Tag("已接入", color = palette.green)
                }
                Text(
                    Texts.sharedDetail(p, now),
                    style = Type.caption.copy(fontFeatureSettings = Type.digits),
                    color = palette.secondary,
                    maxLines = oneLine(4),
                    overflow = TextOverflow.Ellipsis,
                )
                if (failure != null) Text(Texts.listFailure(failure.code), style = Type.caption, color = palette.orange)
                if (below) stateWords?.let { Text(it, style = Type.caption, color = palette.secondary) }
            }
            Spacer(Modifier.width(6.dp))
            when {
                attachable -> GlyphIcon(Glyph.Chevron, tint = palette.tertiary, size = 14.dp)
                l == null -> Spinner(14.dp)
                !below -> stateWords?.let { Text(it, style = Type.caption, color = palette.secondary) }
            }
        }
        DropdownMenu(menu, onDismissRequest = { menu = false }, offset = DpOffset(16.dp, 0.dp)) {
            MenuRow(Texts.shareHide, Glyph.EyeSlash) {
                menu = false
                model.hideShared(p)
            }
        }
    }
}
