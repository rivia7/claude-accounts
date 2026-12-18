// 一台电脑的「代理中转」（iPhone 的 RelaySection，Mac App 分流页的同一节，docs/dev/relay.md）：这个 Team 的节点从那台电脑上先连到哪个中转，
// 走 Cloudflare 的中转连哪些优选 IP。有哪些中转、哪些节点要经它由 Team 的管理员定，这里选用哪一个；路由器上的、内置代理的各选各的，一边一块。
// 那台电脑让这台手机远程管理时能换、能测速、能自己填、能测延迟（都在电脑上运行 cca relay，说法照它回的），没让的只看得到用的是哪个。
// 优选 IP 的地址不放到手机上，只有几个、什么时候定的。那台电脑在几个 Team 里、节点在几个 Team 里都要经中转连时，一个节点只能经一个 Team 的：
// 现在经别的 Team 的另写一行，能管理的可以改成优先用这个 Team 的
package com.cca.remote.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.IconButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.focus.FocusRequester
import androidx.compose.ui.focus.focusRequester
import androidx.compose.ui.layout.Layout
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.disabled
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.Constraints
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.HostRelay
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.Toast

/** explained：带着开头那一段说明（同一个 Team 里几台电脑都有时只写一遍） */
@Composable
fun RelaySection(model: AppModel, state: AppState, peer: Peer, relays: List<HostRelay>, explained: Boolean = true) {
    val p = palette
    Column(Modifier.fillMaxWidth().padding(top = 4.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text(Texts.relayTitle, style = Type.callout.copy(fontWeight = FontWeight.Medium), color = p.primary)
        if (explained) RelayNote(Texts.relayCaption)
        for (r in relays) key(r.place) { RelayRows(model, state, peer, r) }
        if (!state.manageable(peer)) RelayNote(Texts.relayOnComputer)
    }
}

@Composable
private fun RelayNote(text: String) {
    Text(text, style = Type.caption, color = palette.secondary)
}

/**
 * 一边（路由器、内置代理）的几行：哪些节点、用哪个中转，经别的 Team 的中转连的节点，走 Cloudflare 的中转各一行优选 IP，测出来的延迟。要经中转的
 * 节点都经别的 Team 的时（allAway）换中转、测速不起作用：只剩那一行和「优先用这个 Team 的中转」
 */
@Composable
private fun RelayRows(model: AppModel, state: AppState, peer: Peer, relay: HostRelay) {
    val p = palette
    val manage = state.manageable(peer)
    val blocked = state.manageBlocked(peer)
    val running = state.managingOp(peer)
    // 正在给哪个中转填优选 IP（那个中转的编号）；写错了的留着，下次打开还在
    var filling by rememberSaveable { mutableStateOf<String?>(null) }
    var draft by rememberSaveable { mutableStateOf("") }
    // 优选 IP 是多久以前定的（iPhone 每分钟一次）
    val now by rememberNow(state.status(peer))
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(Texts.relayPlace(relay.place), style = Type.footnote.copy(fontWeight = FontWeight.SemiBold), color = p.secondary, modifier = Modifier.weight(1f))
            if (manage && !relay.allAway) {
                ManageAction("测延迟", "测试中…", Glyph.Refresh, busy = running == ManageOp.RelayTest(relay.place), blocked = blocked, hint = Texts.relayTestHelp) {
                    model.manage(ManageOp.RelayTest(relay.place), peer)
                }
            }
        }
        if (!relay.allAway) {
            // 一行放不下（节点的名字长、字号大）时选单在下面
            SideOrBelow(
                label = { Text(Texts.relayLabel(relay), style = Type.callout, color = p.primary) },
                choice = { RelayChoice(model, peer, relay, manage, blocked, running) },
            )
        }
        if (relay.awayCount > 0) {
            RelayLine(Texts.relayAway(relay), Glyph.People)
            if (manage) {
                ManageAction(
                    Texts.relayPreferThis,
                    "正在更换…",
                    Glyph.Swap,
                    busy = running == ManageOp.RelayPrefer(relay.place),
                    blocked = blocked,
                    hint = Texts.relayPreferHelp,
                ) {
                    model.manage(ManageOp.RelayPrefer(relay.place), peer)
                }
            }
        }
        if (relay.waiting) RelayLine(Texts.relayWaiting, Glyph.Clock)
        if (!relay.allAway) {
            for (h in relay.hops.filter { it.cf }) {
                key(h.id) { RelayIPRow(model, peer, relay, h, now, manage, blocked, running) { filling = h.id } }
            }
        }
        for (line in state.relayDelays(peer, relay.place)) {
            Text(line, style = Type.callout.copy(fontFeatureSettings = Type.digits), color = p.secondary)
        }
    }
    val hop = filling?.let { id -> relay.hops.firstOrNull { it.id == id } }
    if (hop != null) {
        RelayIPsDialog(
            hop,
            draft,
            onDraft = { draft = it },
            onSave = {
                filling = null
                val ips = HostRelay.ips(draft)
                if (ips == null) {
                    model.showToast(Texts.relayIPsBad, Toast.Style.Warning)
                } else {
                    draft = ""
                    if (ips.isNotEmpty()) model.manage(ManageOp.RelayIPs(relay.place, hop.id, ips), peer)
                }
            },
            onCancel = {
                filling = null
                draft = ""
            },
        )
    }
}

/** 用哪个：能换的是选单（正在换的先显示换成的那个、转圈），不能的只写出来 */
@Composable
private fun RelayChoice(model: AppModel, peer: Peer, relay: HostRelay, manage: Boolean, blocked: String?, running: ManageOp?) {
    val p = palette
    val moving = (running as? ManageOp.RelayUse)?.takeIf { it.place == relay.place }?.relay
    val use = moving ?: relay.use
    val title = relay.hops.firstOrNull { it.id == use }?.let { Texts.relayChoice(it) } ?: Texts.relayDirectChoice
    if (!manage) {
        Text(title, style = Type.callout, color = p.secondary)
        return
    }
    var open by remember { mutableStateOf(false) }
    fun pick(r: String) {
        if (r != use) model.manage(ManageOp.RelayUse(relay.place, r), peer)
    }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (moving != null) Spinner(14.dp)
        Box {
            FilterChipLabel(
                title,
                modifier = Modifier
                    .alpha(if (blocked == null) 1f else 0.45f)
                    .clickable(enabled = blocked == null, onClickLabel = "选择") { open = true }
                    .semantics {
                        contentDescription = Texts.relayLabel(relay)
                        stateDescription = title + (blocked?.let { "，" + it } ?: "")
                        role = Role.DropdownList
                        if (blocked != null) disabled()
                    },
            )
            ChoiceMenu(
                open,
                { open = false },
                relay.hops.map { h -> MenuChoice(Texts.relayChoice(h), h.id == use) { pick(h.id) } } +
                    MenuChoice(Texts.relayDirectChoice, use == HostRelay.direct) { pick(HostRelay.direct) },
            )
        }
    }
}

/** 一个走 Cloudflare 的中转：有几个优选 IP、什么时候定的；能管理的右边是测速、自己填、不用优选 IP */
@Composable
private fun RelayIPRow(
    model: AppModel,
    peer: Peer,
    relay: HostRelay,
    h: HostRelay.Hop,
    now: Double,
    manage: Boolean,
    blocked: String?,
    running: ManageOp?,
    onFill: () -> Unit,
) {
    val p = palette
    val speeding = running == ManageOp.RelaySpeed(relay.place, h.id)
    val saving = (running as? ManageOp.RelayIPs)?.let { it.place == relay.place && it.relay == h.id } == true
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        Box(Modifier.weight(1f)) { RelayLine(if (speeding) h.name + "：" + Texts.relaySpeeding else Texts.relayIPs(h, now), Glyph.Bolt) }
        if (speeding || saving) {
            Box(Modifier.size(32.dp), contentAlignment = Alignment.Center) { Spinner(16.dp) }
        } else if (manage) {
            var open by remember { mutableStateOf(false) }
            Box {
                IconButton(
                    onClick = { open = true },
                    enabled = blocked == null,
                    modifier = Modifier.size(32.dp).semantics {
                        contentDescription = Texts.relayIPsTitle(h)
                        blocked?.let { stateDescription = it }
                    },
                ) {
                    GlyphIcon(Glyph.Ellipsis, tint = if (blocked == null) p.accent else p.tertiary, size = 20.dp)
                }
                DropdownMenu(open, onDismissRequest = { open = false }) {
                    MenuRow("测速", Glyph.Gauge, sub = Texts.relaySpeedHelp) {
                        open = false
                        model.manage(ManageOp.RelaySpeed(relay.place, h.id), peer)
                    }
                    MenuRow("自己填…", Glyph.Pencil) {
                        open = false
                        onFill()
                    }
                    if (h.ips > 0) {
                        MenuRow("不用优选 IP", Glyph.XCircle) {
                            open = false
                            model.manage(ManageOp.RelayIPs(relay.place, h.id, emptyList()), peer)
                        }
                    }
                }
            }
        }
    }
}

/** 一行说明（「共享与同步」那一页的 InfoLine）：前面一个小图标，字灰色 */
@Composable
private fun RelayLine(text: String, glyph: Glyph) {
    val p = palette
    InfoLabel(text, glyph, tint = p.secondary, style = Type.callout, textColor = p.secondary)
}

/** 自己填优选 IP（iPhone 的 alert 里一个输入框）：几个用空格或逗号隔开，空的不改 */
@Composable
private fun RelayIPsDialog(h: HostRelay.Hop, draft: String, onDraft: (String) -> Unit, onSave: () -> Unit, onCancel: () -> Unit) {
    val focus = remember { FocusRequester() }
    AlertDialog(
        onDismissRequest = onCancel,
        title = { Text(Texts.relayIPsTitle(h)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(Texts.relayIPsMessage(h))
                OutlinedTextField(
                    draft,
                    onDraft,
                    modifier = Modifier.fillMaxWidth().focusRequester(focus),
                    singleLine = true,
                    placeholder = { Text("192.0.2.1 192.0.2.2") },
                    keyboardOptions = KeyboardOptions(
                        capitalization = KeyboardCapitalization.None,
                        autoCorrectEnabled = false,
                        keyboardType = KeyboardType.Uri,
                        imeAction = ImeAction.Done,
                    ),
                    keyboardActions = KeyboardActions(onDone = { onSave() }),
                )
                // 和输入框在同一个组合里（对话框的窗口另外组合）：输入框装上以后才要焦点
                LaunchedEffect(Unit) { focus.requestFocus() }
            }
        },
        confirmButton = { TextButton(onClick = onSave) { Text("保存") } },
        dismissButton = { TextButton(onClick = onCancel) { Text("取消") } },
    )
}

/**
 * 说明和选单（iPhone 的 ViewThatFits）：一行放得下时说明在左、选单在右，放不下时说明占满一行（可以折行）、选单在下面。
 * 和 FirstThatFits 不同，两样都只组合一份（选单正在换时转圈）
 */
@Composable
private fun SideOrBelow(label: @Composable () -> Unit, choice: @Composable () -> Unit) {
    Layout(
        content = {
            Box { label() }
            Box { choice() }
        },
        modifier = Modifier.fillMaxWidth(),
    ) { ms, c ->
        val gap = 10.dp.roundToPx()
        val loose = c.copy(minWidth = 0, minHeight = 0)
        val pick = ms[1].measure(loose)
        val width = if (c.hasBoundedWidth) c.maxWidth else ms[0].maxIntrinsicWidth(c.maxHeight) + gap + pick.width
        val side = ms[0].maxIntrinsicWidth(c.maxHeight) + gap + pick.width <= width
        if (side) {
            val text = ms[0].measure(Constraints(maxWidth = maxOf(width - gap - pick.width, 0)))
            val h = maxOf(text.height, pick.height)
            layout(width, h) {
                text.place(0, (h - text.height) / 2)
                pick.place(width - pick.width, (h - pick.height) / 2)
            }
        } else {
            val text = ms[0].measure(loose)
            val v = 8.dp.roundToPx()
            layout(width, text.height + v + pick.height) {
                text.place(0, 0)
                pick.place(0, text.height + v)
            }
        }
    }
}
