// 「共享与同步」（iPhone 的 SharingView，照 Mac App 的 SharingPage、TeamsCard）：配对过的电脑在哪个 Team 里、在里面怎么样（配置同步了没有、
// 是不是管理员、分给它几个账号）。这台手机经这个 Team 的服务器和电脑配对、接入会话、看账号的状态。一个 Team 一块，里面是这个 Team 里的几台电脑；
// 照那台电脑上的 cca 给的说（config.teams 里这个配对所在的那一项，跟账号的状态一起放上来），这里只排版。加入、新建、邀请、退出都在电脑上做；
// Team 定了代理中转的，这里能换、能测速（RelaySection）；让这台手机远程管理的电脑，从这里点进它上面所有账号的浏览器（MachineBrowsers）
package com.cca.remote.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.heading
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.HostBrowserPlan
import com.cca.remote.kit.HostRelay
import com.cca.remote.kit.HostTeam
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.liveTier

@Composable
fun Sharing(model: AppModel, state: AppState, openSettings: () -> Unit) {
    val found = SharingGroups.of(state.peers) { state.listing(it) }
    TabPage(model, state, AppTab.Sharing.title, openSettings, mark = { SharingMark(22.dp) }) {
        pageItem("intro", top = 8.dp) {
            Text(
                "电脑所在的 Team：管理员定好每个账号走哪个节点、分给哪些设备；设备统计、折合金额经这个 Team 的服务器在几台设备之间同步。这台手机也经这台服务器和电脑配对、接入会话。",
                style = Type.callout,
                color = palette.secondary,
            )
        }
        for (g in found.teams) pageItem("team " + g.id, top = 22.dp) { TeamCard(model, state, g) }
        if (found.others.isNotEmpty()) pageItem("others", top = 22.dp) { OtherMachines(model, state, found.others) }
        pageItem("footer", top = 22.dp) {
            Text("加入或新建 Team、邀请设备、分配账号，请在电脑上的 cca App 的「共享与同步」中操作（或在终端运行 cca team）。", style = Type.footnote, color = palette.secondary)
        }
    }
}

/** 一个 Team 里的一台电脑：配对的那台、它放上来的这个 Team 的状态、这个 Team 的代理中转在它那里用的是哪个 */
data class TeamMachine(val peer: Peer, val team: HostTeam, val relays: List<HostRelay> = emptyList())

/** 一个 Team：同名、同一台服务器的算一个（几台电脑在同一个 Team 里） */
data class TeamGroup(val name: String, val host: String, val machines: List<TeamMachine>) {
    val id: String get() = name + Char(0) + host

    /** 浏览器服务是哪一档：几台电脑说的是同一个 Team 的，照管理员的那台的（成员的要等配置同步到） */
    val plan: HostBrowserPlan?
        get() = machines.firstOrNull { it.team.isAdmin && it.team.plan != null }?.team?.plan ?: machines.firstNotNullOfOrNull { it.team.plan }
}

/** 按 Team 分好的电脑（照配对的先后）；没放上来 Team 的状态的电脑另列，说为什么 */
data class SharingGroups(val teams: List<TeamGroup>, val others: List<Pair<Peer, String>>) {
    companion object {
        fun of(peers: List<Peer>, listing: (Peer) -> PeerListing?): SharingGroups {
            val teams = ArrayList<TeamGroup>()
            val others = ArrayList<Pair<Peer, String>>()
            for (p in peers) {
                val l = listing(p)
                if (l == null) {
                    others.add(p to "正在查询…")
                    continue
                }
                val st = l.status
                val f = l.failure
                if (l.gone) {
                    others.add(p to "对方已取消配对，需要重新配对才能继续使用。")
                } else if (st != null) {
                    val t = st.team
                    if (st.off) {
                        others.add(p to "电脑已不允许这台手机接入。")
                    } else if (t != null) {
                        val key = t.name + Char(0) + t.host
                        val i = teams.indexOfFirst { it.id == key }
                        val m = TeamMachine(p, t, st.relays)
                        if (i >= 0) teams[i] = teams[i].copy(machines = teams[i].machines + m)
                        else teams.add(TeamGroup(t.name, t.host, listOf(m)))
                    } else {
                        others.add(p to "电脑上的 cca 没有上传 Team 的状态：更新到最新版并查询一次用量后就会显示。")
                    }
                } else if (f != null) {
                    others.add(p to Texts.listFailure(f.code))
                } else {
                    others.add(
                        p to (
                            if (l.statusServed) "电脑还没上传状态：把电脑上的 cca 更新到最新版并查询一次用量后就会显示。"
                            else "这台电脑使用的服务器还不支持在手机上查看状态，需要管理员更新服务器。"
                            ),
                    )
                }
            }
            return SharingGroups(teams, others)
        }
    }
}

/** 一个 Team 的身份（iPhone 的 TeamIdentity），它那张卡片的标题：牌子、名字，下面是哪一档、电脑在里面是什么，再下面是服务器。颜色只在牌子上 */
@Composable
private fun TeamIdentity(g: TeamGroup) {
    val p = palette
    val plan = g.plan
    Row(
        Modifier.fillMaxWidth().semantics(mergeDescendants = true) { heading() },
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (plan != null) TierSeal(plan.liveTier, 40.dp)
        else Box(Modifier.size(40.dp), contentAlignment = Alignment.Center) { GlyphIcon(Glyph.People, tint = p.secondary, size = 26.dp) }
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(Texts.nonEmpty(g.name) ?: "Team", style = Type.title3, color = p.primary, maxLines = twoLines(), overflow = TextOverflow.Ellipsis)
            TagLine(spacing = 5.dp) {
                if (plan != null) {
                    Text(
                        if (plan.expired) plan.label + " 到期了" else plan.label,
                        style = Type.subheadline.copy(fontWeight = FontWeight.Medium),
                        color = if (plan.expired) p.orange else p.primary,
                        maxLines = oneLine(),
                        modifier = Modifier.semantics { contentDescription = Texts.browserPlanName(plan.label) + (if (plan.expired) "，到期了" else "") },
                    )
                    Text("·", style = Type.subheadline, color = p.secondary, modifier = Modifier.clearAndSetSemantics {})
                }
                Text(
                    Texts.teamStanding(owner = g.machines.any { it.team.isOwner }, admin = g.machines.any { it.team.isAdmin }),
                    style = Type.subheadline,
                    color = p.secondary,
                    maxLines = oneLine(),
                )
            }
            if (g.host.isNotEmpty()) {
                Text(
                    g.host,
                    style = Type.caption.copy(fontFamily = FontFamily.Monospace),
                    color = p.secondary,
                    maxLines = oneLine(),
                    overflow = middleCut(),
                    modifier = Modifier.semantics { contentDescription = "服务器 " + g.host },
                )
            }
        }
    }
}

/** 一个 Team 一块（Mac App 的 TeamBlock）：是哪一档、叫什么、服务器，浏览器服务给几个账号启用了，下面是在这个 Team 里的几台电脑 */
@Composable
private fun TeamCard(model: AppModel, state: AppState, g: TeamGroup) {
    val p = palette
    val plan = g.plan
    Column(
        Modifier.fillMaxWidth().background(p.tile, RoundedCornerShape(18.dp)).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        TeamIdentity(g)
        if (plan != null) InfoLine(Texts.teamBrowser(plan, nowEpoch()), Glyph.Globe, if (plan.expired) p.orange else null)
        // 代理中转的那一段说明只在头一台有它的电脑下面写
        val explain = g.machines.firstOrNull { it.relays.isNotEmpty() }?.peer?.pid
        for (m in g.machines) {
            HorizontalDivider(thickness = 0.5.dp, color = p.hairline)
            MachineInTeam(model, state, m, explainsRelay = m.peer.pid == explain)
        }
    }
}

/**
 * 一台电脑在这个 Team 里：名字和是不是管理员，状态（同步了没有）、服务器要不要更新、在里面叫什么和分给它几个账号、入口，它上面所有账号的浏览器
 * （代理中转那一段长，排在它后面就要往下滚两屏才看得到），代理中转（Team 定了的）
 */
@Composable
private fun MachineInTeam(model: AppModel, state: AppState, m: TeamMachine, explainsRelay: Boolean) {
    val p = palette
    val t = m.team
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        TagLine(Modifier.semantics(mergeDescendants = true) {}, spacing = 8.dp) { name ->
            Row(name, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                GlyphIcon(Glyph.Computer, tint = p.secondary, size = 18.dp)
                Text(m.peer.name, style = Type.body, fontWeight = FontWeight.Medium, color = p.primary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)
            }
            Texts.teamRole(t)?.let { Tag(it) }
        }
        InfoLine(Texts.teamState(t), MachineInTeam.glyph(t.state), MachineInTeam.tint(t.state, p))
        Texts.teamServerUpdate(t)?.let { InfoLine(it, Glyph.Upload, p.orange) }
        InfoLine(Texts.teamSummary(t, host = false), Glyph.PersonCircle)
        // 入口（服务器之外的地址）：有几个、这台电脑现在经哪条路连服务器
        Texts.teamEntries(t)?.let { InfoLine(it, Glyph.Branch) }
        MachineBrowsers(model, state, m.peer)
        if (m.relays.isNotEmpty()) RelaySection(model, state, m.peer, m.relays, explained = explainsRelay)
    }
}

/** 去一台电脑上所有账号的浏览器（BrowsersPage；Mac App「共享与同步」页的「浏览器」）的那一行：它让这台手机远程管理、能一起备份时才有 */
@Composable
private fun MachineBrowsers(model: AppModel, state: AppState, peer: Peer) {
    if (!state.canOpenBrowsers(peer)) return
    val p = palette
    Row(
        Modifier.fillMaxWidth()
            .clickable(role = Role.Button) { model.openBrowsers(peer) }
            .semantics(mergeDescendants = true) {}
            .padding(vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(Texts.browsersTitle, style = Type.callout.copy(fontWeight = FontWeight.Medium), color = p.primary)
            Text(Texts.browsersEntry, style = Type.caption, color = p.secondary)
        }
        GlyphIcon(Glyph.Chevron, tint = p.tertiary, size = 14.dp)
    }
}

object MachineInTeam {
    fun glyph(state: String): Glyph = when (state) {
        "ok" -> Glyph.CheckCircle
        "pending", "local" -> Glyph.Clock
        else -> Glyph.Warning
    }

    fun tint(state: String, p: Palette): Color? = when (state) {
        "ok" -> p.green
        "pending", "local" -> null
        else -> p.orange
    }
}

/** 一行说明（Mac App 的 InfoRow）：前面一个小图标（有颜色的是状态），字灰色（要处理的用状态的颜色） */
@Composable
private fun InfoLine(text: String, glyph: Glyph, tint: Color? = null) {
    val p = palette
    InfoLabel(text, glyph, tint = tint ?: p.secondary, style = Type.callout, textColor = if (tint == p.orange) p.orange else p.secondary)
}

/** 没放上来 Team 的状态的电脑：说为什么 */
@Composable
private fun OtherMachines(model: AppModel, state: AppState, rows: List<Pair<Peer, String>>) {
    val p = palette
    Column(
        Modifier.fillMaxWidth().background(p.tile, RoundedCornerShape(18.dp)).padding(18.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        Row(Modifier.semantics { heading() }, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            GlyphIcon(Glyph.Computer, tint = p.accent, size = 20.dp)
            Text("其他电脑", style = Type.headline, color = p.primary)
        }
        for ((peer, text) in rows) {
            HorizontalDivider(thickness = 0.5.dp, color = p.hairline)
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                MachineTitle(peer, tier = null)
                Text(text, style = Type.callout, color = p.secondary)
                MachineBrowsers(model, state, peer)
            }
        }
    }
}
