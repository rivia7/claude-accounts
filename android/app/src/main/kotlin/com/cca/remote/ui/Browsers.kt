// 一台电脑上所有账号的浏览器（iPhone 的 BrowsersView，Mac App「共享与同步」页的「浏览器」；从「共享与同步」页上那台电脑、账号页「浏览器」一节的「更多」推进来）：
// 每个账号的浏览器在网站看来是什么样的电脑（机型、芯片、macOS 的版本）、上次备份和自动同步，各自能改；「全部备份」「全部同步」（旧版的电脑是一个「全部备份
// 并同步」）请电脑一次做完（浏览器开着的它跳过、说一声），「自动同步到云端」一起开、一起关。列的是这台手机看得到、那台电脑能备份的账号（账号的状态里有 browser）。那台电脑能一起做（browser_all，
// cca 4.1.1 起）才有这一页（AppState.canOpenBrowsers）；要同意的由电脑上的 cca 说清楚、在这里问，和账号页一样
package com.cca.remote.ui

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.semantics.toggleableState
import androidx.compose.ui.state.ToggleableState
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountBrowser
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AccountShelf
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.BrowserPickTarget
import com.cca.remote.model.PageRoute

/** tab：推在哪一页里（总览、用量统计、折合金额、共享与同步）：点一个账号接着往里推 */
@Composable
fun BrowsersPage(model: AppModel, state: AppState, pid: String, tab: AppTab, back: () -> Unit) {
    val now by rememberNow(state.fetchedAt)
    val peer = state.peers.firstOrNull { it.pid == pid }
    val host = peer?.let { state.status(it) }
    PushedPage(model, state, Texts.browserTitle, back) {
        if (peer == null || host == null || !state.canOpenBrowsers(peer)) {
            pageItem("none", top = 8.dp) {
                if (peer != null && state.listing(peer) == null) Querying()
                else Text("电脑不让这台手机远程管理了，或已取消与这台手机的配对。", style = Type.callout, color = palette.secondary)
            }
            return@PushedPage
        }
        val accounts = Browsers.accounts(host.accounts)
        pageItem("summary", top = 8.dp) {
            Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
                Text(Texts.browsersSummary(accounts.size, peer.name), style = Type.callout, color = palette.secondary)
                if (host.browserNow) Actions(model, state, peer, accounts) else SaveButton(model, state, peer, accounts)
            }
        }
        pageItem("sync", top = 22.dp) { SyncCard(model, state, peer, accounts.filter { it.browser?.sync != null }) }
        for ((tool, group) in Browsers.groups(accounts)) {
            pageItem("group " + tool, top = 12.dp) {
                StatsTile(Texts.toolName(tool)) {
                    group.forEachIndexed { i, a ->
                        if (i > 0) RowDivider(Browsers.inset + Browsers.lead)
                        a.browser?.let { BrowserRow(model, state, peer, a, it, tab, now) }
                    }
                }
            }
        }
        // 还没准备好的各说差哪一步，怎么做在这里说一次
        if (accounts.any { it.browser?.need != null }) pageItem("need", top = 22.dp) { InfoLabel(Texts.browserNeedNote) }
        pageItem("uploaded", top = 22.dp) { InfoLabel(UploadedLine.text(listOf(peer to host), now), Glyph.Clock) }
    }
}

object Browsers {
    val inset: Dp = 14.dp

    /** 头像和它右边的空：下面一排、分隔线从名字的位置开始 */
    val lead: Dp = 42.dp

    /** 列哪几个：那台电脑能备份的（第三方 API 账号没有自己的浏览器） */
    fun accounts(all: List<AccountStatus>): List<AccountStatus> = all.filter { it.browser != null }

    /** 按工具分组（cca 的工具先后，认不出的排在最后），组里照那台电脑上的先后 */
    fun groups(accounts: List<AccountStatus>): List<Pair<String, List<AccountStatus>>> {
        val known = AccountShelf.knownTools
        return (known + (accounts.map { it.tool }.toSet() - known.toSet()).sorted())
            .map { t -> t to accounts.filter { it.tool == t } }
            .filter { it.second.isNotEmpty() }
    }
}

/** 「全部备份并同步」（旧版的电脑，cca browser backup --all）：用过浏览器的账号都在电脑上备份一份，开着自动同步的再存到云端。电脑请不了时灰着，下面一句说为什么 */
@Composable
private fun SaveButton(model: AppModel, state: AppState, peer: Peer, accounts: List<AccountStatus>) {
    val blocked = state.manageBlocked(peer)
    val running = state.managingOp(peer)
    val saving = running is ManageOp.BrowserBackupAll
    val cloud = accounts.any { it.browser?.sync?.on == true }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        BigButton(
            if (saving) Texts.browserSavingAll else Texts.browsersSave(cloud),
            onClick = { model.manage(ManageOp.BrowserBackupAll, peer) },
            modifier = Modifier.semantics { stateDescription = blocked ?: Texts.browsersSaveHint(cloud) },
            glyph = Glyph.Server,
            enabled = blocked == null && accounts.any { it.browser?.used == true },
            busy = saving,
        )
        if (running == null && blocked != null) Text(blocked, style = Type.caption, color = palette.secondary)
    }
}

/**
 * 备份、同步分开的两个按钮（电脑是 cca 4.1.2 起：HostStatus.browserNow；iPhone 的 BrowsersActions）：「全部备份」只备份电脑管的账号（AccountBrowser.backsUp：
 * Team 给的由建 Team 的设备备份，cca browser backup --all），「全部同步」让存得了云端、开着自动同步的现在就和云端同步一遍（cca browser sync now --all），
 * 都关着自动同步时灰着。电脑请不了时都灰着，下面一句说为什么
 */
@Composable
private fun Actions(model: AppModel, state: AppState, peer: Peer, accounts: List<AccountStatus>) {
    val blocked = state.manageBlocked(peer)
    val running = state.managingOp(peer)
    val mine = accounts.filter { it.browser?.backsUp == true }
    val synced = accounts.filter { it.browser?.sync != null }
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        val backup: @Composable (Modifier) -> Unit = { m ->
            val saving = running is ManageOp.BrowserBackupAll
            val cloud = mine.any { it.browser?.sync?.on == true }
            BigButton(
                if (saving) Texts.browserBackingUp else Texts.browsersSave(false),
                onClick = { model.manage(ManageOp.BrowserBackupAll, peer) },
                modifier = m.semantics { stateDescription = blocked ?: Texts.browsersBackupHint(cloud) },
                glyph = Glyph.Server,
                enabled = blocked == null && mine.any { it.browser?.used == true },
                busy = saving,
                prominent = synced.isEmpty(),
            )
        }
        val sync: @Composable (Modifier) -> Unit = { m ->
            val syncing = running == ManageOp.BrowserSyncNow(null)
            BigButton(
                if (syncing) Texts.browserSyncingAll else Texts.browsersSyncNow,
                onClick = { model.manage(ManageOp.BrowserSyncNow(null), peer) },
                modifier = m.semantics { stateDescription = blocked ?: Texts.browsersSyncNowHint },
                glyph = Glyph.CloudSync,
                enabled = blocked == null && synced.any { state.browserSyncOn(peer, it) == true },
                busy = syncing,
            )
        }
        val side: @Composable () -> Unit = {
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                if (mine.isNotEmpty()) backup(Modifier.weight(1f))
                if (synced.isNotEmpty()) sync(Modifier.weight(1f))
            }
        }
        if (bigText()) {
            // 字调大以后，半行放不下一个按钮时上下排
            FirstThatFits(Modifier.fillMaxWidth(), side, {
                Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    if (mine.isNotEmpty()) backup(Modifier)
                    if (synced.isNotEmpty()) sync(Modifier)
                }
            })
        } else {
            side()
        }
        if (running == null && blocked != null) Text(blocked, style = Type.caption, color = palette.secondary)
    }
}

/**
 * 「自动同步到云端」：云端存得上的账号一起开、一起关（cca browser sync on|off --all）；单独关着几个时说一声（拨一下都打开）。一个能存的都没有时只说为什么。
 * 拨一下请电脑改，等它回话时开关显示要改成的样子，之后照下一轮账号的状态
 */
@Composable
private fun SyncCard(model: AppModel, state: AppState, peer: Peer, accounts: List<AccountStatus>) {
    val on = accounts.count { state.browserSyncOn(peer, it) == true }
    val all = accounts.isNotEmpty() && on == accounts.size
    Column(Modifier.fillMaxWidth().tile(palette.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (accounts.isEmpty()) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) { SyncTitle(false) }
        } else {
            BrowserSwitch(all, state.manageBlocked(peer), "请电脑把能存到云端的账号一起打开或关掉", Modifier.fillMaxWidth(), { model.manage(ManageOp.BrowserSync(null, !all), peer) }) {
                Row(Modifier.weight(1f), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    SyncTitle((state.managingOp(peer) as? ManageOp.BrowserSync)?.let { it.account == null } == true)
                }
            }
        }
        Text(Texts.browsersSyncAbout(on, accounts.size), style = Type.caption, color = palette.secondary)
    }
}

@Composable
private fun RowScope.SyncTitle(pending: Boolean) {
    GlyphIcon(Glyph.Cloud, tint = palette.secondary, size = 18.dp)
    Text(Texts.browserSyncTitle, style = Type.callout, color = palette.primary, modifier = Modifier.weight(1f, fill = false))
    if (pending) Spinner(14.dp)
}

/** 一个开关：整行点得了，读屏说开、关和点了做什么；电脑请不了时灰着、说为什么（和「时区跟出口」的一样） */
@Composable
private fun BrowserSwitch(on: Boolean, blocked: String?, hint: String, modifier: Modifier, toggle: () -> Unit, label: @Composable RowScope.() -> Unit) {
    Row(
        modifier
            .clickable(enabled = blocked == null, role = Role.Switch, onClickLabel = hint, onClick = toggle)
            .semantics {
                toggleableState = ToggleableState(on)
                blocked?.let { stateDescription = (if (on) "开" else "关") + "，" + it }
            },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        label()
        Switch(
            checked = on,
            onCheckedChange = null,
            enabled = blocked == null,
            colors = SwitchDefaults.colors(checkedTrackColor = palette.green, checkedBorderColor = palette.green),
        )
    }
}

/**
 * 一个账号一行：头像和名字（点了推进它的账号页）、网站看到的是什么样的电脑（还没准备好的说差哪一步）、上次备份，右边是「更多」；下面一排是
 * 「机型和系统…」和「自动同步」的开关（没有独立浏览器、存不了云端的没有）
 */
@Composable
private fun BrowserRow(model: AppModel, state: AppState, peer: Peer, a: AccountStatus, b: AccountBrowser, tab: AppTab, now: Double) {
    val p = palette
    val blocked = state.manageBlocked(peer)
    val macs = state.status(peer)?.macs
    val picks = b.pick != null && macs != null
    val sync = state.browserSyncOn(peer, a)
    // 还没准备好、也没打开过的：说差哪一步，不说网站看到的是什么样的电脑
    val waiting = if (b.id == null) b.need else null
    val menu: @Composable () -> Unit = {
        BrowserMenu(model, state, peer, a, b, now, blocked, AccountDetail.browserWorking(state.managingOp(peer), a.id), inPage = true)
    }
    // 字大到一行只有几个字时，「更多」也放到下面
    val below = fewWords()
    Column(Modifier.fillMaxWidth().padding(horizontal = Browsers.inset, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            Row(
                Modifier.weight(1f)
                    .clickable(onClickLabel = "打开这个账号", role = Role.Button) { model.push(tab, PageRoute.Account(AccountRef(peer.pid, a.id))) }
                    .semantics(mergeDescendants = true) {},
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                AccountAvatar(a, 30.dp)
                Column(verticalArrangement = Arrangement.spacedBy(3.dp)) {
                    Text(
                        Texts.nonEmpty(a.name) ?: "账号", style = Type.body.copy(fontWeight = FontWeight.Medium), color = p.primary,
                        maxLines = oneLine(), overflow = TextOverflow.Ellipsis,
                    )
                    Text(waiting?.let { Texts.browserNeed(it) } ?: Texts.browserComputer(b), style = Type.callout, color = p.primary)
                    if (waiting == null) Text(Texts.browsersNote(b, a.team, now), style = Type.caption, color = p.secondary)
                }
            }
            if (!below) menu()
        }
        if (picks || sync != null || below) {
            val pick: @Composable () -> Unit = {
                ManageAction(Texts.browserPick, Texts.browserSwitching, Glyph.Computer, busy = false, blocked = blocked, hint = "给这个账号的浏览器选一款 Mac 和一版 macOS") {
                    model.openBrowserPick(BrowserPickTarget(peer, a.id))
                }
            }
            val toggle: @Composable (Boolean) -> Unit = { on ->
                BrowserSwitch(on, blocked, Texts.browserSyncHelp, Modifier, { model.manage(ManageOp.BrowserSync(a.id, !on), peer) }) {
                    Text("自动同步", style = Type.callout, color = p.secondary)
                }
            }
            // 字放大了一行放不下时上下两行
            FirstThatFits(
                Modifier.fillMaxWidth().padding(start = if (below) 0.dp else Browsers.lead),
                {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                        if (picks) pick()
                        Spacer(Modifier.weight(1f))
                        sync?.let { toggle(it) }
                        if (below) menu()
                    }
                },
                {
                    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        if (picks) pick()
                        sync?.let { toggle(it) }
                        if (below) menu()
                    }
                },
            )
        }
    }
}
