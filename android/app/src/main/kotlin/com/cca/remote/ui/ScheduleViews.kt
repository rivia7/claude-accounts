// 「远程会话」页的「定时任务」（docs/dev/schedule.md「手机上」；iPhone 的 Views/ScheduleViews.swift，照它做；Mac App 的 SchedulePage.swift）：那台电脑到点自己照
// 会话模板开一个会话去做定好的事。上面是有哪些任务、最近几次做得怎么样，下面是能照着加的现成任务；加、改、现在就跑、合并都是经远程管理请那台电脑上的 cca
// 做的（AppModel 的 schedule、saveScheduleTask……），什么时候跑、做得怎么样照电脑说的显示
package com.cca.remote.ui

import androidx.activity.compose.BackHandler
import androidx.compose.animation.core.animate
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TimeInput
import androidx.compose.material3.TimeInputDefaults
import androidx.compose.material3.TimePicker
import androidx.compose.material3.TimePickerDefaults
import androidx.compose.material3.TimePickerLayoutType
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.CustomAccessibilityAction
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.customActions
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.DpOffset
import androidx.compose.ui.unit.IntOffset
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.SchedulePreset
import com.cca.remote.kit.ScheduleRun
import com.cca.remote.kit.ScheduleRunState
import com.cca.remote.kit.ScheduleTask
import com.cca.remote.kit.ScheduleWhen
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.RemoteMode
import com.cca.remote.model.ScheduleAccount
import com.cca.remote.model.ScheduleDraft
import com.cca.remote.model.ScheduleDropAsk
import com.cca.remote.model.ScheduleRunPage
import com.cca.remote.model.ScheduleShelf
import com.cca.remote.model.ScheduleTime
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch
import kotlin.math.roundToInt

/** 「远程会话」页顶上的切换：会话、定时任务（有电脑有定时任务时才有） */
@Composable
internal fun RemoteModePicker(model: AppModel, state: AppState) {
    val shown = state.remoteModeShown
    SegmentedChoice(listOf(RemoteMode.Sessions to "会话", RemoteMode.Schedule to Texts.scheduleTitle), shown, "看什么", Modifier.fillMaxWidth()) {
        model.setRemoteMode(it)
    }
    if (shown == RemoteMode.Schedule) GroupFooter(Texts.scheduleAbout)
}

/** 一台电脑一组，先后照配对的；几台都有时，运行、推荐的那两节的标题后面写上是哪台 */
internal fun LazyListScope.scheduleSections(model: AppModel, state: AppState, now: Double) {
    val shelves = state.scheduleShelves
    val named = shelves.size > 1
    for (s in shelves) {
        pageItem("sh " + s.id) { MachineHead(model, state, s.peer) }
        pageItem("st " + s.id) { TaskSection(model, state, s, now) }
        if (s.runs.isNotEmpty()) pageItem("sr " + s.id) { RunSection(model, s, named, now) }
        if (s.manageable && s.presets.isNotEmpty()) pageItem("sp " + s.id) { PresetSection(model, state, s, named) }
    }
    val missing = state.scheduleMissing
    if (missing.isNotEmpty()) pageItem("s missing", top = 14.dp) { GroupFooter(Texts.scheduleMissing(missing)) }
}

/** 小标题：「最近的运行」，几台电脑时后面写上是哪台 */
private fun heading(title: String, shelf: ScheduleShelf, named: Boolean): String = if (named) title + " · " + shelf.peer.name else title

/** 一组里的一行。id 认是哪一行：增减了，别的行记着的（滑开着、菜单开着）还是它自己的；start：和上一行之间的线从哪儿画起 */
private class GroupRow(val id: String, val start: Dp = 16.dp, val content: @Composable () -> Unit)

/** 一组：行与行之间一条线；滑开露出来的不出圆角 */
@Composable
private fun RowGroup(rows: List<GroupRow>) {
    Group(Modifier.clip(RoundedCornerShape(12.dp))) {
        rows.forEachIndexed { i, r ->
            key(r.id) {
                if (i > 0) RowDivider(r.start)
                r.content()
            }
        }
    }
}

/** 一句带图标的话（callout 那么大；小字那么大的用 InfoLabel） */
@Composable
private fun NoteLine(text: String, glyph: Glyph, tint: Color) {
    Row(Modifier.semantics(mergeDescendants = true) {}, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        GlyphIcon(glyph, Modifier.padding(top = 2.dp), tint = tint, size = 17.dp)
        Text(text, style = Type.callout, color = palette.primary)
    }
}

/** 一行里的字和右边的按钮、开关；tall：右边的写到下面（字大到一行只有几个字时） */
@Composable
private fun RowWithControl(modifier: Modifier, tall: Boolean, control: @Composable () -> Unit, content: @Composable ColumnScope.() -> Unit) {
    if (tall) {
        Column(modifier, verticalArrangement = Arrangement.spacedBy(10.dp)) {
            Column(verticalArrangement = Arrangement.spacedBy(3.dp), content = content)
            control()
        }
    } else {
        Row(modifier, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp), content = content)
            control()
        }
    }
}

/** 一行里名字下面的那几行小字 */
@Composable
private fun SmallLine(text: String, maxLines: Int = Int.MAX_VALUE, overflow: TextOverflow = TextOverflow.Ellipsis) {
    Text(text, style = Type.caption.copy(fontFeatureSettings = Type.digits), color = palette.secondary, maxLines = maxLines, overflow = overflow)
}

@Composable
private fun RowName(text: String, modifier: Modifier = Modifier) {
    Text(
        text, style = Type.body.copy(fontWeight = FontWeight.Medium), color = palette.primary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis,
        modifier = modifier,
    )
}

// ---- 任务

/** 一台电脑的任务（上面的标题是那台电脑，和「会话」那一边一样），最下面「新建任务…」 */
@Composable
private fun TaskSection(model: AppModel, state: AppState, shelf: ScheduleShelf, now: Double) {
    val p = palette
    val asking = shelf.peers.any { it.pid in state.schedulesAsking }
    val why = shelf.peers.firstNotNullOfOrNull { state.scheduleFailures[it.pid] }
    val blocked = state.manageBlocked(shelf.peer)
    val rows = ArrayList<GroupRow>()
    if (!shelf.manageable) {
        rows += GroupRow("denied") { SheetText(Texts.manageFailure(ManageOp.Schedule(ScheduleAsk.Listed(null)), "denied", "")) }
    } else {
        if (why != null) {
            rows += GroupRow("why") { Warning(why) }
            rows += GroupRow("retry") {
                ActionRow("重试", onClick = { for (x in shelf.peers) model.loadSchedule(x) }, color = if (asking) p.secondary else p.accent, enabled = !asking)
            }
        }
        if (shelf.loaded) {
            if (shelf.tasks.isEmpty()) rows += GroupRow("empty") { SheetText(Texts.scheduleEmpty) }
            for (t in shelf.tasks) rows += GroupRow(t.item.id) { TaskRow(model, state, t.peer, t.item, shelf.canAdd, now) }
            if (shelf.canAdd) {
                rows += GroupRow("new") {
                    ActionRow(
                        "新建任务…", onClick = { model.newScheduleTask(null, shelf.peer) }, glyph = Glyph.Plus,
                        color = if (blocked == null) p.accent else p.secondary, enabled = blocked == null, hint = blocked ?: "选择做什么、什么时候做",
                    )
                }
            }
        } else if (why == null) {
            rows += GroupRow("asking") { Loading("正在查询…") }
        }
    }
    RowGroup(rows)
    if (shelf.loaded && shelf.manageable) GroupFooter(if (shelf.canAdd) Texts.scheduleNote else Texts.scheduleViewOnly)
}

/** 一个任务（样子像系统的闹钟）：点一下改它，右边开、关；右滑、长按现在就跑，左滑、长按删除 */
@Composable
private fun TaskRow(model: AppModel, state: AppState, peer: Peer, t: ScheduleTask, canAdd: Boolean, now: Double) {
    val on = state.scheduleOn(t, peer)
    val blocked = state.manageBlocked(peer)
    val problem = t.problemText
    val runs = canAdd && blocked == null && problem == null
    var removing by remember { mutableStateOf(false) }
    val edit = { model.editScheduleTask(t, peer) }
    val run = { model.schedule(ScheduleAsk.Run(t.id), peer) }
    val remove = { removing = true }
    SwipeRow(
        hint = if (canAdd) "修改这个任务" else "看这个任务",
        tap = edit,
        right = if (runs) RowAct("现在运行", Glyph.Play, palette.accent, run) else null,
        left = if (blocked == null) RowAct("删除", Glyph.Trash, palette.red, remove) else null,
        menu = listOfNotNull(
            if (runs) RowAct("现在运行", Glyph.Play, null, run) else null,
            RowAct(if (canAdd) "修改…" else "查看…", Glyph.Pencil, null, edit),
            if (blocked == null) RowAct("删除…", Glyph.Trash, palette.red, remove) else null,
        ),
        control = {
            // 打开要那台电脑允许远程启动，关掉不用
            Switch(
                checked = on,
                onCheckedChange = { model.schedule(ScheduleAsk.Turn(t.id, it), peer) },
                enabled = blocked == null && (on || canAdd),
                modifier = Modifier.semantics { contentDescription = "打开「" + t.name + "」" + (if (blocked == null) "" else "，" + blocked) },
                // 正在请电脑改的那几秒点不了：颜色只淡一点，不变灰
                colors = SwitchDefaults.colors(
                    checkedTrackColor = palette.green, checkedBorderColor = palette.green,
                    disabledCheckedTrackColor = palette.green.copy(alpha = 0.5f), disabledCheckedBorderColor = Color.Transparent,
                ),
            )
        },
    ) {
        TagLine { name ->
            RowName(t.name, name)
            t.tool?.let { Texts.cliProduct(it) }?.let { Tag(it) }
        }
        SmallLine(Texts.scheduleWhen(t, now))
        t.dir?.let { SmallLine(it, oneLine(), middleCut()) }
        if (problem != null) {
            InfoLabel(problem, Glyph.Warning, tint = palette.orange, textColor = palette.secondary)
        } else {
            SmallLine(Texts.scheduleAccount(t))
            val retry = t.retry
            if (t.on && retry != null) InfoLabel(Texts.scheduleRetry(retry, now), Glyph.Clock, tint = palette.orange, textColor = palette.secondary)
        }
    }
    if (removing) RemoveTask(t, onDismiss = { removing = false }) { model.schedule(ScheduleAsk.Remove(t.id), peer) }
}

/** 滑开露出来的一个、长按菜单里的一项。color 是 null：菜单里平常的颜色 */
private class RowAct(val text: String, val glyph: Glyph, val color: Color?, val run: () -> Unit)

/**
 * 能左右滑、长按的一行（会话那几行的做法，Sessions.kt 的 SessionRow）：right 是往右滑在左边露出来的，left 是往左滑在右边露出来的，滑过一半放手停在露出来，不然
 * 缩回去，不会一滑到底就做了（iPhone 的 swipeActions，allowsFullSwipe: false）；滑开着时点这一行先缩回去。长按弹出 menu 里的几项，读屏在这一行的「操作」里
 */
@Composable
private fun SwipeRow(
    hint: String,
    tap: () -> Unit,
    right: RowAct?,
    left: RowAct?,
    menu: List<RowAct>,
    control: @Composable () -> Unit,
    content: @Composable ColumnScope.() -> Unit,
) {
    val reveal = with(LocalDensity.current) { SessionRow.swipeWidth.toPx() }
    var shift by remember { mutableFloatStateOf(0f) }
    var open by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    // 缩回去、停在露出来的动画：一次只有一个，手指又按上来、点了露出来的那个时停掉（不然和手指抢着改 shift）
    val settling = remember { mutableStateOf<Job?>(null) }
    fun settle(to: Float) {
        settling.value?.cancel()
        settling.value = scope.launch { animate(shift, to) { v, _ -> shift = v } }
    }
    fun press(a: RowAct) {
        settling.value?.cancel()
        shift = 0f
        a.run()
    }
    val goesRight = right != null
    val goesLeft = left != null
    LaunchedEffect(goesRight, goesLeft) {
        if ((!goesLeft && shift < 0f) || (!goesRight && shift > 0f)) {
            settling.value?.cancel()
            shift = 0f
        }
    }
    Box(Modifier.fillMaxWidth()) {
        if (right != null && shift > 0f) Box(Modifier.matchParentSize(), contentAlignment = Alignment.CenterStart) { SwipeFace(right) { press(right) } }
        if (left != null && shift < 0f) Box(Modifier.matchParentSize(), contentAlignment = Alignment.CenterEnd) { SwipeFace(left) { press(left) } }
        RowWithControl(
            Modifier.fillMaxWidth()
                .offset { IntOffset(shift.roundToInt(), 0) }
                .then(if (shift != 0f) Modifier.background(palette.card) else Modifier)
                .semantics {
                    customActions = menu.map { a ->
                        CustomAccessibilityAction(a.text) {
                            a.run()
                            true
                        }
                    }
                }
                .pointerInput(goesRight, goesLeft) {
                    if (!goesRight && !goesLeft) return@pointerInput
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
                        shift = (shift + dx).coerceIn(if (goesLeft) -reveal else 0f, if (goesRight) reveal else 0f)
                    }
                }
                .combinedClickable(onClickLabel = hint, role = Role.Button, onLongClickLabel = "更多操作", onLongClick = { open = true }) {
                    if (shift != 0f) settle(0f) else tap()
                }
                .padding(start = 16.dp, end = 14.dp, top = 11.dp, bottom = 11.dp),
            tall = fewWords(),
            control = control,
            content = content,
        )
        DropdownMenu(open, onDismissRequest = { open = false }, offset = DpOffset(16.dp, 0.dp)) {
            for (a in menu) {
                MenuRow(a.text, a.glyph, color = a.color) {
                    open = false
                    a.run()
                }
            }
        }
    }
}

/** 滑开露出来的那一块：底色、图标、字 */
@Composable
private fun SwipeFace(a: RowAct, press: () -> Unit) {
    Column(
        Modifier.fillMaxHeight().width(SessionRow.swipeWidth).background(a.color ?: palette.accent).clickable(role = Role.Button, onClick = press),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.Center,
    ) {
        GlyphIcon(a.glyph, tint = Color.White, size = 20.dp)
        Text(a.text, style = Type.caption.copy(fontWeight = FontWeight.SemiBold), color = Color.White)
    }
}

/** 删除以前问一句 */
@Composable
private fun RemoveTask(t: ScheduleTask, onDismiss: () -> Unit, remove: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("删除定时任务「" + t.name + "」？") },
        text = { Text(Texts.scheduleRemoveNote) },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                remove()
            }) { Text("删除", color = palette.red) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("取消") } },
    )
}

// ---- 最近的运行

/** 先列几次、几个（几乎每个仓库都用得上的任务在前面），别的点「全部 …」 */
private const val FEW_RUNS = 5
private const val FEW_PRESETS = 4

@Composable
private fun RunSection(model: AppModel, shelf: ScheduleShelf, named: Boolean, now: Double) {
    var open by rememberSaveable { mutableStateOf(false) }
    val all = shelf.runs
    val shown = if (open) all else all.take(FEW_RUNS)
    val rows = ArrayList<GroupRow>()
    for (r in shown) rows += GroupRow(r.item.id) { RunRow(model, r.peer, r.item, now) }
    if (all.size > FEW_RUNS) rows += GroupRow("all") { ActionRow(if (open) "收起" else "全部 " + all.size + " 次", onClick = { open = !open }) }
    GroupHeader(heading("最近的运行", shelf, named))
    RowGroup(rows)
    if (shelf.more > 0 && (open || all.size <= FEW_RUNS)) GroupFooter(Texts.scheduleMore(shelf.more))
}

/** 一次运行：点一下看详情；会话还开着的右边「接入」 */
@Composable
private fun RunRow(model: AppModel, peer: Peer, r: ScheduleRun, now: Double) {
    val attach = r.live && r.sid != null
    RowWithControl(
        Modifier.fillMaxWidth()
            .clickable(onClickLabel = "看这一次的详情", role = Role.Button) { model.openScheduleRun(r, peer) }
            .padding(start = 16.dp, end = 14.dp, top = 11.dp, bottom = 11.dp),
        tall = attach && fewWords(),
        control = {
            if (attach) {
                SmallButton("接入", onClick = { model.openScheduleSession(r, peer) }, hint = "打开终端，接着看、接着说")
            } else {
                GlyphIcon(Glyph.Chevron, tint = palette.tertiary, size = 14.dp)
            }
        },
    ) {
        // 「做完了，改了 3 个文件（还没合并）」这样的长：名字后面放不下时写到下一行（TagLine 平常的字号下不换行）
        FlowRow(
            horizontalArrangement = Arrangement.spacedBy(6.dp),
            verticalArrangement = Arrangement.spacedBy(4.dp),
            itemVerticalAlignment = Alignment.CenterVertically,
        ) {
            RowName(r.name)
            ScheduleRunTag(r)
        }
        SmallLine(Texts.scheduleRun(r, now))
        Texts.scheduleSaid(r)?.let { SmallLine(it, twoLines()) }
    }
}

/** 做得怎么样（cca 说的那几个字）：在等你是橙的，没做成是红的，做完了是绿的，别的不上色 */
@Composable
private fun ScheduleRunTag(r: ScheduleRun) {
    Tag(
        r.result,
        color = when (r.state) {
            ScheduleRunState.Ask -> palette.orange
            ScheduleRunState.Failed -> palette.red
            ScheduleRunState.Done -> palette.green
            else -> null
        },
    )
}

// ---- 推荐的任务

@Composable
private fun PresetSection(model: AppModel, state: AppState, shelf: ScheduleShelf, named: Boolean) {
    var open by rememberSaveable { mutableStateOf(false) }
    val all = shelf.presets
    val shown = if (open) all else all.take(FEW_PRESETS)
    val blocked = state.manageBlocked(shelf.peer)
    val rows = ArrayList<GroupRow>()
    for (p in shown) {
        rows += GroupRow(p.id) { PresetRow(p, shelf.added(p), shelf.canAdd, blocked) { model.newScheduleTask(p, shelf.peer) } }
    }
    if (all.size > FEW_PRESETS) rows += GroupRow("all") { ActionRow(if (open) "收起" else "全部 " + all.size + " 个", onClick = { open = !open }) }
    GroupHeader(heading("推荐的任务", shelf, named))
    RowGroup(rows)
}

/** 一个现成的任务：做什么、会不会改文件、建议什么时候跑；点一下照它加一个 */
@Composable
private fun PresetRow(p: SchedulePreset, added: Int, canAdd: Boolean, blocked: String?, add: () -> Unit) {
    Row(
        Modifier.fillMaxWidth()
            .clickable(enabled = canAdd && blocked == null, onClickLabel = "照它添加一个任务", role = Role.Button, onClick = add)
            .semantics { if (canAdd && blocked != null) stateDescription = blocked }
            .padding(start = 16.dp, end = 14.dp, top = 11.dp, bottom = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            TagLine { name ->
                RowName(p.name, name)
                Tag(Texts.scheduleEdits(p.edits))
                if (added > 0) Tag(if (added == 1) "已添加" else "已添加 " + added + " 个", Glyph.Check)
            }
            Text(p.about, style = Type.subheadline, color = palette.primary)
            SmallLine(Texts.schedulePreset(p))
        }
        if (canAdd) GlyphIcon(Glyph.Plus, tint = if (blocked == null) palette.accent else palette.tertiary, size = 22.dp)
    }
}

// ---- 加一个、改一个

/**
 * 「新建定时任务」「修改定时任务」（iPhone 的 ScheduleTaskSheet）：名字、要说的话、照哪个会话模板、在哪个项目里、什么时候、用哪个账号、在不在单独的分支里。模板、
 * 授权哪些目录在那台电脑上定，这里只能选。那台电脑不让这台手机远程启动时只能看（改不了），还能删除。填着的在 AppState.scheduleDraft 里，只有两个输入框里正打着的
 * 字先记在输入框自己那里（DraftField）
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ScheduleTaskScreen(model: AppModel, state: AppState, draft: ScheduleDraft) {
    val peer = draft.peer
    val launcher = state.launcher(peer)
    // 能改（加）
    val writes = launcher != null
    val enabled = writes && !draft.saving
    val original = draft.original
    val dirs = state.projects[peer.pid]?.dirs
    // 「选择项目」那一页开着、写过字又按了返回（先问一句）、要删除（先问一句）
    var choosing by rememberSaveable(draft.key) { mutableStateOf(false) }
    var leaving by remember(draft.key) { mutableStateOf(false) }
    var removing by remember(draft.key) { mutableStateOf(false) }
    val change: ((ScheduleDraft) -> ScheduleDraft) -> Unit = { f -> model.updateScheduleDraft(draft.key, f) }
    val close = { model.closeScheduleDraft() }

    // 那台电脑能选哪些项目问到了：选着的不在里面的不算了，只有一个时替人选上
    LaunchedEffect(draft.key, dirs) { if (dirs != null) change { it.settle(dirs) } }

    // 换了模板：上次没存成的原因不算了；新的这个没写文件夹的，看选着的项目还能不能用（还没问过能选哪些就去问）
    fun choose(t: LaunchTemplate) {
        change { d -> d.choose(t).copy(error = null).let { if (dirs != null) it.settle(dirs) else it } }
        if (dirs == null && draft.choose(t).fixedDir == null) model.loadProjects(peer)
    }

    // 滚到哪儿：去了「选择项目」那一页再回来还在那儿
    val scroll = rememberScrollState()
    BackHandler {
        when {
            choosing -> choosing = false
            // 写过字的先问一句（正在存的不问：关了也照样存）；「取消」照样一下就关
            writes && draft.typed && !draft.saving -> leaving = true
            else -> close()
        }
    }
    if (choosing) {
        ProjectPage(model, state, peer, Texts.nonEmpty(draft.dir), back = { choosing = false }) { dir ->
            change { it.copy(dir = dir, error = null) }
            choosing = false
        }
        return
    }
    Scaffold(
        modifier = Modifier.imePadding(),
        containerColor = palette.grouped,
        topBar = {
            CenterAlignedTopAppBar(
                title = { SheetTitle(if (original == null) "新建定时任务" else "修改定时任务", peer.name) },
                navigationIcon = { TextButton(onClick = close) { Text(if (writes) "取消" else "关闭", style = Type.body) } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.grouped),
            )
        },
        bottomBar = { if (writes) TaskBar(draft) { model.saveScheduleTask(draft.key) } },
    ) { pad ->
        Box(Modifier.fillMaxSize().padding(pad), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = PageColumn.width).fillMaxWidth().verticalScroll(scroll).padding(horizontal = PageColumn.margin).padding(bottom = 20.dp)) {
                val preset = draft.preset
                if (!writes) {
                    Spacer(Modifier.height(14.dp))
                    Group { SheetText(Texts.scheduleViewOnly) }
                } else if (original == null && preset != null) {
                    Spacer(Modifier.height(14.dp))
                    Group {
                        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                            Text(preset.about + "。", style = Type.callout, color = palette.primary)
                            preset.needs?.let { NoteLine(it, Glyph.Info, palette.orange) }
                        }
                    }
                }
                GroupHeader("名字")
                Group { DraftField(draft.name, draft.key, 0, "比如「每天检查一遍」", enabled, single = true) { s -> change { it.copy(name = s) } } }
                GroupHeader("做什么")
                Group { DraftField(draft.prompt, draft.key, draft.reworded, "到点以后交给会话的那句话", enabled, single = false) { s -> change { it.copy(prompt = s) } } }
                Texts.schedulePromptNote(draft.prompt, draft.tool)?.let { GroupFooter(it) }
                TaskTemplates(state, draft, enabled) { choose(it) }
                if (draft.template != null || original != null) TaskPlace(model, state, draft, enabled) { choosing = true }
                GroupHeader("什么时候")
                WhenRows(draft, enabled, change)
                GroupFooter(Texts.scheduleClock)
                TaskAccount(model, state, draft, enabled, change)
                Spacer(Modifier.height(22.dp))
                Group { SwitchRow(Texts.scheduleBranch, draft.branch, enabled) { on -> change { it.copy(branch = on) } } }
                GroupFooter(Texts.scheduleBranchNote)
                if (original != null) TaskMore(model, state, draft, original, writes) { removing = true }
            }
        }
    }
    // 收起来的那一段动画里不再问（那时 scheduleDraft 已经是 null）
    if (state.scheduleDraft == null) return
    if (leaving) LeaveDraft(original == null, onDismiss = { leaving = false }, leave = close)
    if (removing && original != null) {
        RemoveTask(original, onDismiss = { removing = false }) {
            close()
            model.schedule(ScheduleAsk.Remove(original.id), peer)
        }
    }
}

/**
 * 名字、要说的话的输入框：正打着的字记在它自己这里，改了再告诉 AppModel（绕一圈回来晚一拍，光标会跳、输入法拼着的字会断）。key：哪一次打开的；
 * again 变了（换了模板，话换成了给那种工具的）：照 value 换上新的那一句
 */
@Composable
private fun DraftField(value: String, key: Long, again: Int, placeholder: String, enabled: Boolean, single: Boolean, change: (String) -> Unit) {
    var text by remember(key, again) { mutableStateOf(value) }
    TextField(
        value = text,
        onValueChange = {
            text = it
            change(it)
        },
        enabled = enabled,
        modifier = Modifier.fillMaxWidth(),
        textStyle = Type.body,
        placeholder = { Text(placeholder) },
        singleLine = single,
        minLines = if (single) 1 else 3,
        maxLines = if (single) 1 else 12,
        keyboardOptions = if (single) KeyboardOptions(imeAction = ImeAction.Done) else KeyboardOptions.Default,
        colors = TextFieldDefaults.colors(
            focusedContainerColor = Color.Transparent,
            unfocusedContainerColor = Color.Transparent,
            disabledContainerColor = Color.Transparent,
            focusedIndicatorColor = Color.Transparent,
            unfocusedIndicatorColor = Color.Transparent,
            disabledIndicatorColor = Color.Transparent,
        ),
    )
}

/** 照哪个会话模板。改的时候原来的那个没有列出来（文件夹没有了、模板删了）：不换就还照它 */
@Composable
private fun TaskTemplates(state: AppState, draft: ScheduleDraft, enabled: Boolean, choose: (LaunchTemplate) -> Unit) {
    val launcher = state.launcher(draft.peer)
    val original = draft.original
    val rows = ArrayList<GroupRow>()
    if (original != null && draft.template == null) {
        rows += GroupRow("old") {
            ChoiceRow(original.templateName ?: "原来的模板已经没有了", original.tool?.let { Texts.cliProduct(it) }, picked = original.templateName != null, enabled = enabled, pick = null)
        }
    }
    if (launcher != null) {
        val all = state.scheduleTemplates(draft, launcher)
        for (t in all) {
            rows += GroupRow(t.id, start = 58.dp) { TemplateRow(t, account = null, withAccount = false, picked = t.id == draft.template?.id, enabled = enabled) { choose(t) } }
        }
        if (all.isEmpty()) {
            rows += GroupRow("none") {
                SheetText(
                    if (launcher.info.templates.isEmpty()) {
                        "电脑上还没有能用的模板。请在 Mac 上打开 cca App 的「远程会话」，在「远程启动」中点「新建模板…」（或在终端运行 cca remote template add），模板就会显示在这里。"
                    } else {
                        "电脑上的模板都做不了这个任务：参数里已经有一句话了，或者它用的工具没有这个命令。"
                    },
                )
            }
        }
    }
    if (rows.isEmpty()) return
    GroupHeader("会话模板")
    RowGroup(rows)
}

/** 在哪个项目里做：模板写好了文件夹的照它；没写的点了去「选择项目」那一页选（还没问到能选哪些时说在读，没问到的说原因） */
@Composable
private fun TaskPlace(model: AppModel, state: AppState, draft: ScheduleDraft, enabled: Boolean, choose: () -> Unit) {
    val fixed = draft.fixedDir
    val pid = draft.peer.pid
    val inRow = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 11.dp)
    GroupHeader("在哪个项目里做")
    if (fixed != null) {
        Group { ProjectLabel(fixed, null, inRow) }
        GroupFooter("由模板固定")
        return
    }
    val rows = ArrayList<GroupRow>()
    if (state.projects[pid] != null) {
        rows += GroupRow("dir") { ProjectPicked(Texts.nonEmpty(draft.dir), enabled, choose) }
    } else {
        if (draft.dir.isNotEmpty()) rows += GroupRow("dir") { ProjectLabel(draft.dir, null, inRow) }
        if (pid in state.projectsAsking) rows += GroupRow("asking") { Loading("正在读取电脑上的项目…") }
    }
    state.projectsFailure[pid]?.let { why ->
        rows += GroupRow("why") { Warning(why) }
        rows += GroupRow("again") { ActionRow("重新读取", onClick = { model.loadProjects(draft.peer) }, enabled = enabled && pid !in state.projectsAsking) }
    }
    RowGroup(rows)
}

/** 用哪个账号：自动挑（下面能先看看会用哪个），或者指定一个 */
@Composable
private fun TaskAccount(model: AppModel, state: AppState, draft: ScheduleDraft, enabled: Boolean, change: ((ScheduleDraft) -> ScheduleDraft) -> Unit) {
    val now by rememberNow(state.fetchedAt)
    val launcher = state.launcher(draft.peer)
    val accounts = state.status(draft.peer)?.accounts.orEmpty()
    val original = draft.original
    val template = draft.template
    val auto = draft.account == ScheduleAccount.Auto
    fun row(id: String, title: String, note: String?, a: ScheduleAccount) =
        GroupRow(id) { ChoiceRow(title, note, picked = draft.account == a, enabled = enabled) { change { it.use(a) } } }
    val rows = ArrayList<GroupRow>()
    rows += row("auto", Texts.scheduleAuto, Texts.scheduleAutoNote, ScheduleAccount.Auto)
    if (auto && template != null) rows += GroupRow("picks") { Picks(model, state, draft, enabled) }
    // 电脑上指定的那个这台手机看不到：不改就还是它，换了也换得回来
    if (draft.account == ScheduleAccount.Unseen || (original != null && original.fixed && original.account == null)) {
        rows += row("unseen", Texts.scheduleUnseenPick, Texts.scheduleUnseen, ScheduleAccount.Unseen)
    }
    if (template != null && launcher != null) {
        for (a in launcher.info.accountsFor(template).orEmpty()) {
            rows += GroupRow(a.id, start = 58.dp) {
                PickRow(a, LaunchSheet.statusOf(a, accounts), picked = draft.account == ScheduleAccount.One(a.id), now = now, enabled = enabled) {
                    change { it.use(ScheduleAccount.One(a.id)) }
                }
            }
        }
    } else if (draft.account is ScheduleAccount.One) {
        original?.accountName?.let { n -> rows += GroupRow("one") { ChoiceRow(n, null, picked = true, enabled = enabled, pick = null) } }
    }
    GroupHeader("账号")
    RowGroup(rows)
}

/** 「看看会用哪个」：现在自动挑的话用哪个，别的为什么不用 */
@Composable
private fun Picks(model: AppModel, state: AppState, draft: ScheduleDraft, enabled: Boolean) {
    val p = draft.picks
    if (p != null) {
        val first = p.accounts.firstOrNull { it.usable }
        Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 11.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            p.none?.let { Text(it, style = Type.footnote, color = palette.orange) }
            for (c in p.accounts) Text(Texts.scheduleCandidate(c, c == first), style = Type.footnote, color = if (c == first) palette.primary else palette.secondary)
        }
    } else if (draft.picksLoading) {
        Loading("正在查看各个账号的额度…")
    } else {
        val blocked = state.manageBlocked(draft.peer)
        val can = enabled && blocked == null
        Column {
            draft.picksError?.let {
                Warning(it)
                RowDivider()
            }
            ActionRow("看看会用哪个", onClick = { model.loadSchedulePicks(draft.key) }, color = if (can) palette.accent else palette.secondary, enabled = can, hint = blocked)
        }
    }
}

/** 改的时候最下面：现在运行、删除（做完的提示在底下，这一页关掉） */
@Composable
private fun TaskMore(model: AppModel, state: AppState, draft: ScheduleDraft, t: ScheduleTask, writes: Boolean, remove: () -> Unit) {
    val blocked = state.manageBlocked(draft.peer)
    val free = blocked == null && !draft.saving
    val runs = free && t.problemText == null
    Spacer(Modifier.height(22.dp))
    Group {
        if (writes) {
            ActionRow(
                "现在运行",
                onClick = {
                    model.closeScheduleDraft()
                    model.schedule(ScheduleAsk.Run(t.id), draft.peer)
                },
                color = if (runs) palette.accent else palette.secondary, enabled = runs, hint = blocked ?: t.problemText,
            )
            RowDivider()
        }
        ActionRow("删除任务…", onClick = remove, color = if (free) palette.red else palette.secondary, enabled = free, hint = blocked)
    }
}

/** 底下：没存成的原因、还差什么，下面是「添加」「保存」 */
@Composable
private fun TaskBar(draft: ScheduleDraft, save: () -> Unit) {
    val lacks = draft.lacks
    val error = draft.error
    Column(
        Modifier.fillMaxWidth().background(palette.grouped).navigationBarsPadding().padding(horizontal = 20.dp, vertical = 10.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        if (error != null) {
            Row(
                Modifier.widthIn(max = 600.dp).semantics(mergeDescendants = true) { liveRegion = LiveRegionMode.Polite },
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                GlyphIcon(Glyph.Warning, Modifier.padding(top = 1.dp), tint = palette.orange, size = 15.dp)
                Text(error, style = Type.footnote, color = palette.orange)
            }
        } else if (lacks != null) {
            Text(lacks, style = Type.footnote, color = palette.secondary, textAlign = TextAlign.Center, modifier = Modifier.widthIn(max = 600.dp))
        }
        BigButton(if (draft.original == null) "添加" else "保存", onClick = save, modifier = Modifier.widthIn(max = 600.dp), enabled = lacks == null, busy = draft.saving)
    }
}

/** 写过字、按了返回：先问一句（iPhone 的那一页这时往下拉关不掉，只有「取消」关得掉） */
@Composable
private fun LeaveDraft(adding: Boolean, onDismiss: () -> Unit, leave: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(if (adding) "不添加这个任务了？" else "不保存这次修改？") },
        text = { Text("写的内容不会保留。") },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                leave()
            }) { Text(if (adding) "不添加" else "不保存", color = palette.red) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("继续编辑") } },
    )
}

/** 一个能选的：名字、下面一句，右边的勾。pick 是 null：只是写着它，点不了 */
@Composable
private fun ChoiceRow(title: String, note: String?, picked: Boolean, enabled: Boolean, pick: (() -> Unit)?) {
    Row(
        Modifier.fillMaxWidth()
            .then(
                if (pick == null) Modifier.semantics(mergeDescendants = true) { selected = picked }
                else Modifier.selectable(selected = picked, enabled = enabled, role = Role.RadioButton, onClick = pick),
            )
            .alpha(if (enabled) 1f else 0.5f)
            .padding(horizontal = 16.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(title, style = Type.body.copy(fontWeight = FontWeight.Medium), color = palette.primary)
            if (note != null) Text(note, style = Type.caption, color = palette.secondary)
        }
        Check(picked)
    }
}

// ---- 什么时候

/** 星期几那一排的几种：每天、工作日、周末，别的是自选 */
private enum class DayKind(val title: String, val days: Set<Int>) {
    Every("每天", (1..7).toSet()),
    Workdays("工作日", (1..5).toSet()),
    Weekend("周末", setOf(6, 7)),
    Custom("自选", emptySet()),
}

/** 星期几、几周一轮、几点 */
@Composable
private fun WhenRows(draft: ScheduleDraft, enabled: Boolean, change: ((ScheduleDraft) -> ScheduleDraft) -> Unit) {
    // 点了「自选」：几天正好是上面哪一种时也显示七天给人点
    var picking by rememberSaveable(draft.key) { mutableStateOf(false) }
    // 正在改第几个时间
    var editing by remember(draft.key) { mutableStateOf<Int?>(null) }
    val kind = if (picking) DayKind.Custom else DayKind.entries.firstOrNull { it.days == draft.days } ?: DayKind.Custom
    val rows = ArrayList<GroupRow>()
    rows += GroupRow("kind") {
        Box(Modifier.fillMaxWidth().alpha(if (enabled) 1f else 0.5f).padding(horizontal = 16.dp, vertical = 12.dp)) {
            SegmentedChoice(DayKind.entries.map { it to it.title }, kind, "星期几", Modifier.fillMaxWidth()) { k ->
                if (enabled) {
                    picking = k == DayKind.Custom
                    if (k != DayKind.Custom) change { it.copy(days = k.days) }
                }
            }
        }
    }
    if (kind == DayKind.Custom) rows += GroupRow("days") { WeekDays(draft.days, enabled) { d -> change { it.toggleDay(d) } } }
    rows += GroupRow("weeks") {
        Row(
            Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text("几周一轮", style = Type.body, color = palette.primary, modifier = Modifier.weight(1f))
            if (enabled) {
                FilterMenu(
                    Texts.scheduleWeeks(draft.weeks), on = false, spoken = "几周一轮",
                    choices = (1..ScheduleWhen.weeksMax).map { n -> MenuChoice(Texts.scheduleWeeks(n), n == draft.weeks) { change { it.copy(weeks = n) } } },
                )
            } else {
                Text(Texts.scheduleWeeks(draft.weeks), style = Type.body, color = palette.secondary)
            }
        }
    }
    draft.times.forEachIndexed { i, t ->
        rows += GroupRow("time " + i) { TimeRow(t, enabled, edit = { editing = i }, remove = if (draft.times.size > 1) ({ change { it.removeTime(i) } }) else null) }
    }
    if (draft.canAddTime) {
        rows += GroupRow("more") {
            ActionRow(
                "加一个时间", onClick = { change { it.addTime() } }, glyph = Glyph.Plus, color = if (enabled) palette.accent else palette.secondary,
                enabled = enabled, hint = "一天里再加一个时间",
            )
        }
    }
    RowGroup(rows)
    val at = editing
    val time = at?.let { draft.times.getOrNull(it) }
    if (at != null && time != null) {
        TimeDialog(time, onDismiss = { editing = null }) { m ->
            editing = null
            change { it.setTime(at, m) }
        }
    }
}

/** 七天；字大到一行放不下时一行四天 */
@Composable
private fun WeekDays(days: Set<Int>, enabled: Boolean, toggle: (Int) -> Unit) {
    val all = (1..7).toList()
    val rows = if (fewWords()) listOf(all.take(4), all.drop(4)) else listOf(all)
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        for (row in rows) {
            Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                for (d in row) DayChip(d, d in days, enabled, Modifier.weight(1f)) { toggle(d) }
                // 第二行和第一行对齐
                if (rows.size > 1 && row.size < 4) Spacer(Modifier.weight(1f))
            }
        }
    }
}

/** 星期几的一天：选着的底色深一些、带边（和筛选的胶囊一个样子，FilterChipLabel） */
@Composable
private fun DayChip(day: Int, on: Boolean, enabled: Boolean, modifier: Modifier, toggle: () -> Unit) {
    val p = palette
    val shape = pillShape(17.dp)
    val name = Texts.scheduleWeekdays[day - 1]
    Box(
        modifier.heightIn(min = 34.dp).clip(shape)
            .background(if (on) p.primary.copy(alpha = 0.12f) else p.tile)
            .border(if (on) 1.dp else 0.5.dp, if (on) p.primary.copy(alpha = 0.28f) else p.hairline, shape)
            .toggleable(value = on, enabled = enabled, role = Role.Checkbox) { toggle() }
            .semantics { contentDescription = "周" + name }
            .alpha(if (enabled) 1f else 0.5f),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            name, style = Type.callout.copy(fontWeight = if (on) FontWeight.SemiBold else FontWeight.Normal), color = p.primary,
            modifier = Modifier.clearAndSetSemantics {},
        )
    }
}

/** 一个时间：点右边的钟点改；remove：去掉它（只剩一个时没有） */
@Composable
private fun TimeRow(t: ScheduleTime, enabled: Boolean, edit: () -> Unit, remove: (() -> Unit)?) {
    Row(
        Modifier.fillMaxWidth().padding(start = 16.dp, end = if (remove == null) 16.dp else 4.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text("几点", style = Type.body, color = palette.primary, modifier = Modifier.weight(1f))
        Box(
            Modifier.clip(RoundedCornerShape(8.dp)).background(palette.chip)
                .clickable(enabled = enabled, onClickLabel = "换一个时间", role = Role.Button, onClick = edit)
                .padding(horizontal = 12.dp, vertical = 6.dp),
        ) {
            Text(t.text, style = Type.body.copy(fontFeatureSettings = Type.digits), color = if (enabled) palette.primary else palette.secondary)
        }
        if (remove != null) {
            IconButton(onClick = remove, enabled = enabled, modifier = Modifier.semantics { contentDescription = "去掉 " + t.text }) {
                GlyphIcon(Glyph.Minus, tint = if (enabled) palette.secondary else palette.tertiary, size = 22.dp)
            }
        }
    }
}

/**
 * 选一个钟点（24 小时制：cca 的说法、任务那几行写的都是）。屏幕矮（手机横过来）放不下表盘时是两个输入框。数字的格子有多大是 M3 定死的，里面的字不跟系统的字号
 * （平常就够大）
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun TimeDialog(t: ScheduleTime, onDismiss: () -> Unit, pick: (Int) -> Unit) {
    val time = rememberTimePickerState(initialHour = t.minutes / 60, initialMinute = t.minutes % 60, is24Hour = true)
    val short = LocalConfiguration.current.screenHeightDp < 600
    val chosen = palette.accent.copy(alpha = 0.16f)
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text("几点") },
        text = {
            val d = LocalDensity.current
            CompositionLocalProvider(LocalDensity provides Density(d.density, minOf(d.fontScale, 1f))) {
                if (short) {
                    val fields = OutlinedTextFieldDefaults.colors(
                        focusedContainerColor = chosen,
                        unfocusedContainerColor = palette.tile,
                        focusedTextColor = palette.accent,
                        unfocusedTextColor = palette.primary,
                        focusedBorderColor = palette.accent,
                        unfocusedBorderColor = Color.Transparent,
                    )
                    TimeInput(time, colors = TimeInputDefaults.colors(timeTextFieldColors = fields))
                } else {
                    val dial = TimePickerDefaults.colors(
                        clockDialColor = palette.tile,
                        clockDialSelectedContentColor = Color.White,
                        clockDialContentColor = palette.primary,
                        selectorColor = palette.accent,
                        timeSelectorSelectedContainerColor = chosen,
                        timeSelectorContainerColor = palette.tile,
                        timeSelectorSelectedContentColor = palette.accent,
                        timeSelectorContentColor = palette.primary,
                    )
                    TimePicker(time, colors = dial, layoutType = TimePickerLayoutType.Vertical)
                }
            }
        },
        confirmButton = { TextButton(onClick = { pick(time.hour * 60 + time.minute) }) { Text("完成") } },
        dismissButton = { TextButton(onClick = onDismiss) { Text("取消") } },
    )
}

// ---- 一次运行的详情

/**
 * 一次运行（iPhone 的 ScheduleRunSheet）：做得怎么样、什么时候、用的哪个账号（为什么）、在哪改的；改动还没定的「合并…」「不要了…」（cca 要先问的在这一页上问），
 * 会话还开着的「接入」、结束了的「续接」；下面是它最后说的话（全文）、这一次交给它的话。开着的时候记录变了跟着换，下拉再要一次
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ScheduleRunScreen(model: AppModel, state: AppState, page: ScheduleRunPage) {
    val r = page.run
    val close = { model.closeScheduleRun() }
    BackHandler { close() }
    val now by rememberNow(r)
    val scope = rememberCoroutineScope()
    var refreshing by remember { mutableStateOf(false) }
    var merging by remember(page.key) { mutableStateOf(false) }
    Scaffold(
        containerColor = palette.grouped,
        topBar = {
            CenterAlignedTopAppBar(
                title = { SheetTitle(r.name, page.peer.name) },
                navigationIcon = { TextButton(onClick = close) { Text("关闭", style = Type.body) } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.grouped),
            )
        },
    ) { pad ->
        PullToRefreshBox(
            isRefreshing = refreshing,
            onRefresh = {
                scope.launch {
                    refreshing = true
                    try {
                        model.fetchScheduleRun(page.key)
                    } finally {
                        refreshing = false
                    }
                }
            },
            modifier = Modifier.fillMaxSize().padding(pad),
        ) {
            Box(Modifier.fillMaxSize().verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
                Column(Modifier.widthIn(max = PageColumn.width).fillMaxWidth().padding(horizontal = PageColumn.margin).padding(top = 14.dp, bottom = 28.dp)) {
                    Group {
                        Column(Modifier.fillMaxWidth().padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                            ScheduleRunTag(r)
                            val facts = Texts.scheduleFacts(r, now)
                            if (facts.isNotEmpty()) {
                                SelectionContainer {
                                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                        for (s in facts) Text(s, style = Type.subheadline, color = palette.secondary)
                                    }
                                }
                            }
                            r.text?.let {
                                val failed = r.state == ScheduleRunState.Failed
                                NoteLine(it, if (failed) Glyph.ExclamationFill else Glyph.Info, if (failed) palette.red else palette.orange)
                            }
                        }
                    }
                    page.error?.let { why ->
                        Spacer(Modifier.height(22.dp))
                        Group {
                            Warning(why)
                            RowDivider()
                            ActionRow("重试", onClick = { model.loadScheduleRun(page.key) }, color = if (page.loading) palette.secondary else palette.accent, enabled = !page.loading)
                        }
                    }
                    if (r.decide) RunDecide(model, state, page) { merging = true }
                    RunSession(model, state, page)
                    if (r.said.isNotEmpty()) {
                        GroupHeader("它说的")
                        Group {
                            LongText(r.said)
                            if (r.more && page.loading) Loading("正在读取全文…")
                        }
                    }
                    Texts.nonEmpty(r.prompt)?.let {
                        GroupHeader("交给它的话")
                        Group { LongText(it) }
                    }
                }
            }
        }
    }
    // 收起来的那一段动画里不再问（那时 scheduleRunFor 已经是 null）
    if (state.scheduleRunFor == null) return
    if (merging) {
        MergeDialog(r, onDismiss = { merging = false }) { model.schedule(ScheduleAsk.Merge(r.id), page.peer, page.key) }
    }
    page.ask?.let { DropDialog(model, page, it) }
}

/** 一大段话（它说的、交给它的）：能选中拷贝 */
@Composable
private fun LongText(text: String) {
    SelectionContainer { Text(text, style = Type.callout, color = palette.primary, modifier = Modifier.fillMaxWidth().padding(16.dp)) }
}

/** 改动还没定：合并、不要了。正在请电脑做的那一样写着「正在…」、转着圈（不要了要请两次：先问、同意了再请，两次都算） */
@Composable
private fun RunDecide(model: AppModel, state: AppState, page: ScheduleRunPage, merge: () -> Unit) {
    val r = page.run
    val blocked = state.manageBlocked(page.peer)
    val asked = state.scheduleAsked(page.peer)
    val merging = asked == ScheduleAsk.Merge(r.id)
    val dropping = asked is ScheduleAsk.Drop
    val ok = blocked == null
    Spacer(Modifier.height(22.dp))
    Group {
        ActionRow(if (merging) "正在合并…" else "合并…", onClick = merge, color = if (ok) palette.accent else palette.secondary, enabled = ok, hint = blocked) {
            if (merging) Spinner(16.dp)
        }
        RowDivider()
        ActionRow(
            if (dropping) "正在处理…" else "不要了…",
            onClick = { model.schedule(ScheduleAsk.Drop(r.id, granted = false), page.peer, page.key) },
            color = if (ok) palette.red else palette.secondary, enabled = ok, hint = blocked,
        ) { if (dropping) Spinner(16.dp) }
    }
    GroupFooter(Texts.scheduleDecide(r))
}

/** 会话还开着的接进去，结束了的续接（和「会话与评审」里的一样） */
@Composable
private fun RunSession(model: AppModel, state: AppState, page: ScheduleRunPage) {
    val r = page.run
    if (r.live && r.sid != null) {
        Spacer(Modifier.height(22.dp))
        Group { ActionRow("接入", onClick = { model.openScheduleSession(r, page.peer) }, glyph = Glyph.Terminal) }
        GroupFooter("打开它的终端，接着看、接着说")
        return
    }
    val past = state.scheduleSession(r, page.peer) ?: return
    Spacer(Modifier.height(22.dp))
    Group { Box(Modifier.fillMaxWidth().padding(16.dp)) { SessionResumeRow(model, state, past) } }
}

/** 合并以前先问一句（手机上看不到改了什么） */
@Composable
private fun MergeDialog(r: ScheduleRun, onDismiss: () -> Unit, merge: () -> Unit) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(Texts.scheduleMergeTitle(r)) },
        text = { Text(Texts.scheduleDecide(r)) },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                merge()
            }) { Text("合并") }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text("取消") } },
    )
}

/** 电脑上的 cca 要先问的（不要这些改动了）：照它问的那几句问，同意了才删 */
@Composable
private fun DropDialog(model: AppModel, page: ScheduleRunPage, ask: ScheduleDropAsk) {
    val answer = { yes: Boolean -> model.answerScheduleDrop(page.key, yes) }
    AlertDialog(
        onDismissRequest = { answer(false) },
        title = { Text(ask.title) },
        text = { Text(listOf(ask.question, ask.detail).filter { it.isNotEmpty() }.joinToString("\n")) },
        confirmButton = { TextButton(onClick = { answer(true) }) { Text("不要了", color = palette.red) } },
        dismissButton = { TextButton(onClick = { answer(false) }) { Text("取消") } },
    )
}
