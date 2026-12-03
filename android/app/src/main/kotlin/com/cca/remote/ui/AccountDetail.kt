// 一个账号的那一页（iPhone 的 AccountDetailView，照 Mac App 的账号页，只能看）：头像、名字、套餐、在哪台电脑、现在怎么样和下一步做什么；用量（5 小时、
// 本周、分模型的，Antigravity 的几组）；每周用量的图（Antigravity 每组一张）；折合金额；网络出口；这个账号在那台电脑上的会话，点一个接入。
// 从折合金额页点进来的（PageRoute.Account 的 cost）打开时滚到「折合金额」那一节。改别名、时区跟出口、新建会话这些要电脑做的在 A7（远程管理、远程启动）
package com.cca.remote.ui

import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountNet
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.Peer
import com.cca.remote.kit.QuotaSlot
import com.cca.remote.kit.UsageText
import com.cca.remote.kit.UsageWindow
import com.cca.remote.model.AccountFlag
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AccountTrouble
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.costShown
import com.cca.remote.model.sessionsOf
import kotlinx.coroutines.delay

@Composable
fun AccountDetail(model: AppModel, state: AppState, ref: AccountRef, focusCost: Boolean, back: () -> Unit) {
    val now by rememberNow(state.fetchedAt)
    val list = rememberLazyListState()
    val found = state.account(ref)
    if (found == null) {
        PushedPage(model, state, "账号", back, list = list) {
            val peer = state.peers.firstOrNull { it.pid == ref.pid }
            if (peer != null && state.listing(peer) == null) {
                pageItem("querying", top = 40.dp) { Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) { Querying() } }
            } else {
                pageItem("missing", top = 60.dp) {
                    Column(Modifier.fillMaxWidth(), horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        GlyphIcon(Glyph.PersonQuestion, tint = palette.secondary, size = 48.dp)
                        Text("找不到这个账号", style = Type.title3, color = palette.primary)
                        Text("电脑上已没有这个账号，或已取消与这台手机的配对。", style = Type.callout, color = palette.secondary, textAlign = TextAlign.Center)
                    }
                }
            }
        }
        return
    }
    val (peer, a) = found
    val host = state.listing(peer)?.status
    val costShows = CostSection.shows(a, host)
    // 滚过了（只在头一次打开时滚：从终端返回时不再滚）
    var focused by rememberSaveable(ref) { mutableStateOf(false) }
    LaunchedEffect(ref, focusCost) {
        if (!focusCost || focused || !costShows) return@LaunchedEffect
        focused = true
        delay(250)
        list.animateScrollToItem(AccountDetail.costIndex(a))
    }
    // 每周用量的图右边留出和下面折合金额的纵轴一样宽的一栏：同一周的柱子上下对齐（和 Mac App 一样）
    CompositionLocalProvider(LocalWeeklyGutter provides CostChart.gutterLabels(state.costShown(a.cost), state.costDays)) {
        PushedPage(model, state, Texts.nonEmpty(a.name) ?: "账号", back, list = list) {
            pageItem("header", top = 8.dp) { AccountHeader(peer, a, now) }
            pageItem("usage", top = 26.dp) { UsageSection(a, now) }
            // Antigravity 的额度分几组：每组一节（电脑上的 cca 每组各记一份，和 Mac App 一样）
            if (!a.isAPI) {
                val groups = a.weeksGroups
                if (!groups.isNullOrEmpty()) {
                    for (g in groups) pageItem("weeks " + g.id, top = 26.dp) { WeeklySection(g.weeks, now, g.displayName, host?.weeksLeftOut ?: false) }
                } else {
                    pageItem("weeks", top = 26.dp) { WeeklySection(a.weeks, now, leftOut = host?.weeksLeftOut ?: false) }
                }
            }
            if (costShows) pageItem("cost", top = 26.dp) { CostSection(model, state, a, host, now) }
            // 出口检测（Mac App 账号页的「网络出口」；旧版的 cca 不放上来，没有这一节）
            a.net?.let { net -> pageItem("net", top = 26.dp) { NetSection(a, net, now) } }
            pageItem("sessions", top = 26.dp) { AccountSessions(model, state, peer, a, now) }
        }
    }
}

object AccountDetail {
    /** 「折合金额」那一节是这一页的第几项（头、用量、每周用量的一节或几组，然后是它） */
    fun costIndex(a: AccountStatus): Int = 2 + (if (a.isAPI) 0 else a.weeksGroups?.takeIf { it.isNotEmpty() }?.size ?: 1)
}

/**
 * 头像、名字、标签（工具、套餐，登录有问题时是登录状态：和 Mac App 账号页名字下面那一行一样）、哪台电脑（Team 给的账号后面是哪个 Team）；
 * 在用时下面一行说在用什么；再下面是「下一步」那句话（Advice）
 */
@Composable
private fun AccountHeader(peer: Peer, a: AccountStatus, now: Double) {
    val m = AccountMood(a, now)
    val p = palette
    Column(verticalArrangement = Arrangement.spacedBy(14.dp)) {
        Row(Modifier.semantics(mergeDescendants = true) {}, verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(14.dp)) {
            AccountAvatar(a, 58.dp)
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(Texts.nonEmpty(a.name) ?: "账号", style = Type.title2, color = p.primary, maxLines = 1, overflow = TextOverflow.Ellipsis)
                FirstThatFits(Modifier, { Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { AccountTags(a, m) } }, {
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { AccountTags(a, m) }
                })
                Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    SmallLabel(peer.name, Glyph.Computer)
                    a.team?.let { SmallLabel(it, Glyph.People) }
                }
            }
        }
        if (m.busy) {
            // 绿只表示在用（和 Mac App 的「在用」标签一样）
            Row(horizontalArrangement = Arrangement.spacedBy(7.dp), modifier = Modifier.semantics(mergeDescendants = true) {}) {
                GlyphIcon(Glyph.Bolt, tint = p.green, size = 17.dp, modifier = Modifier.padding(top = 2.dp))
                Text(Texts.working(a, now), style = Type.callout, color = p.green)
            }
        }
        AdviceLine(Advice.make(a, m, now))
    }
}

/** 哪个工具（Claude、ChatGPT、Gemini）、套餐（第三方 API 账号写「第三方 API」和它的模型）；登录有问题时说登录状态 */
@Composable
private fun AccountTags(a: AccountStatus, m: AccountMood) {
    Tag(Texts.toolName(a.tool))
    if (a.isAPI) {
        Tag("第三方 API", Glyph.Key, Brand.blue)
        a.model?.let { Tag(it) }
    } else if (a.plan.isNotEmpty()) {
        PlanBadge(a.plan, a.tier)
    }
    when (m.trouble) {
        AccountTrouble.LoggedOut -> Tag("未登录", color = SystemGray)
        AccountTrouble.WrongAccount -> Tag("登录的不是这个账号", color = palette.orange)
        AccountTrouble.Expired -> Tag(Texts.usageError("auth"), color = palette.orange)
        else -> {}
    }
}

/** 一行小灰字，前面一个小图标（哪台电脑、哪个 Team） */
@Composable
private fun SmallLabel(text: String, glyph: Glyph) {
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
        GlyphIcon(glyph, tint = palette.secondary, size = 13.dp)
        Text(text, style = Type.caption, color = palette.secondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
    }
}

/**
 * 账号页顶上那句话（Mac App 的 Advice）：这个账号现在能不能用、下一步做什么。只照 AccountMood 说，不重算规则；先后照 Mac App 的 Diagnosis.all
 * （取最要紧的那一条）：登录的问题、建议先用（只在没有挡路的问题时有）、出口有问题、额度用完（哪个窗口、几点恢复）、快用完（哪个窗口、用了多少、
 * 几点重置）、套餐过时、没装桌面 App、纯净度偏低、可能泄露、没检测过出口。登录、检测出口、同步路由器要在电脑上做（写上在电脑上点哪个、运行哪条
 * 命令）；端口池的实况（端口连不上、节点选错了）排在出口前面，那台电脑的界面 App 开着时才有
 */
data class Advice(val level: Level, val text: String) {
    /** Suggest：建议（建议先用），不是问题；Info：只是提示（套餐过时、没装桌面 App、没检测过出口）；Bad：用不了（出口有问题） */
    enum class Level { Ok, Suggest, Info, Warn, Bad }

    companion object {
        fun make(a: AccountStatus, m: AccountMood, now: Double): Advice {
            when (m.trouble) {
                AccountTrouble.LoggedOut -> return Advice(Level.Warn, "这个账号未登录：请在电脑上运行 " + Texts.loginCommand(a) + "，按提示登录。")
                AccountTrouble.WrongAccount -> return Advice(Level.Warn, "登录的不是这个账号：请在电脑上运行 " + Texts.loginCommand(a) + "，换成这个账号重新登录。")
                AccountTrouble.Expired -> return Advice(Level.Warn, "登录已失效（比如改过密码）：请在电脑上运行 " + Texts.loginCommand(a) + "，按提示重新登录。")
                else -> {}
            }
            // 建议先用只在没有挡路的问题时有（AccountMood），有就排最前（Mac App 一样）
            m.useFirst?.let { return Advice(Level.Suggest, Texts.useFirst(it, now) + "。") }
            val check = "在电脑上点「" + (if (a.isAPI) "检测连接" else "检测出口") + "」（或运行 " + Texts.checkCommand(a) + "）"
            when (val t = m.trouble) {
                AccountTrouble.PortClosed -> return Advice(Level.Bad, "这个账号的端口无法连接：请在电脑上点「同步路由器」（或运行 cca router sync），仍不行请检查路由器。")
                AccountTrouble.WrongNode -> return Advice(Level.Warn, "路由器给这个账号选错了节点：在电脑上点「同步路由器」（或运行 cca router sync）就能修好。")
                is AccountTrouble.Exit -> return Advice(Level.Bad, "出口有问题：" + Texts.healthResult(t.result, t.region) + "。" + check + "重新检测。")
                is AccountTrouble.UsedUp -> {
                    val b = a.blocking(now)
                    val name = b?.let { UsageText.window(it.slot) + "的" } ?: ""
                    val back = b?.resetsEpoch?.let { "，" + UsageText.backAt(it, now) } ?: ""
                    return Advice(Level.Warn, name + "额度已用完" + back + "。可以先换个账号。")
                }
                else -> {}
            }
            if (m.nearLimit) {
                pressed(a, now)?.let { (slot, w, pct) ->
                    val whenText = w.resetsEpoch?.let { "，" + Texts.resetText(it, now) } ?: ""
                    return Advice(Level.Warn, UsageText.window(slot) + "的额度即将用完（" + Texts.percent(pct) + whenText + "）。可以先换个账号。")
                }
            }
            m.outdatedPlan?.let { old ->
                return Advice(Level.Info, Texts.outdatedLoginPlan(old, a.plan) + "：在电脑上运行 " + Texts.loginCommand(a) + " 重新登录后会更新。")
            }
            for (f in m.flags) {
                when (f) {
                    AccountFlag.NearLimit -> continue
                    AccountFlag.NoApp -> return Advice(Level.Info, Texts.canWhy("app_missing", a.tool) + "：可以先在电脑上用网页版。")
                    AccountFlag.LowPurity -> return Advice(Level.Warn, "出口 IP 的纯净度偏低，用的时候注意风险。")
                    AccountFlag.Leak -> return Advice(Level.Warn, "DNS 或 WebRTC 可能泄露，详情看下面的网络出口。")
                    AccountFlag.NeverChecked -> return Advice(
                        Level.Info,
                        if (a.isAPI) "第一次使用这个接口？" + check + "检查能否连接。" else "第一次使用这个账号？先" + check + "，查看出口位置和纯净度。",
                    )
                }
            }
            return Advice(Level.Ok, "一切正常。")
        }

        /** 快用完了的那个窗口（90% 以上、还没重置，5 小时在前：和 AccountStatus.nearLimit 同一个规则） */
        private fun pressed(a: AccountStatus, now: Double): Triple<QuotaSlot, UsageWindow, Double>? {
            for (sw in a.usage?.pressureWindows(now) ?: emptyList()) {
                val w = sw.window ?: continue
                val pct = w.utilization ?: continue
                if (!w.isReset(now) && pct >= 90) return Triple(sw.slot, w, pct)
            }
            return null
        }
    }
}

/**
 * 「下一步」那句话：图标、颜色跟着轻重（和 Mac App 的 AdviceLine 一样：正常是绿的勾，建议先用是强调色的沙漏，提示是强调色的 i，要处理的是橙色的叹号，
 * 用不了的是红色的八角形）
 */
@Composable
fun AdviceLine(advice: Advice) {
    val p = palette
    val (glyph, color) = when (advice.level) {
        Advice.Level.Ok -> Glyph.CheckFill to p.green
        Advice.Level.Suggest -> Glyph.HourglassFill to p.accent
        Advice.Level.Info -> Glyph.InfoFill to p.accent
        Advice.Level.Warn -> Glyph.ExclamationFill to p.orange
        Advice.Level.Bad -> Glyph.OctagonX to p.red
    }
    Row(
        Modifier.fillMaxWidth().background(color.copy(alpha = 0.08f), RoundedCornerShape(12.dp)).padding(horizontal = 14.dp, vertical = 10.dp)
            .semantics(mergeDescendants = true) {},
        horizontalArrangement = Arrangement.spacedBy(9.dp),
    ) {
        GlyphIcon(glyph, tint = color, size = 18.dp, modifier = Modifier.padding(top = 1.5.dp))
        Text(advice.text, style = Type.callout, color = p.primary)
    }
}

/**
 * 这个账号在那台电脑上开着的会话（照会话说明里的账号摘要认）：点一个接入，终端推到这一页上面，返回时回到这里。
 * 「新建会话」（远程启动）在 A7
 */
@Composable
private fun AccountSessions(model: AppModel, state: AppState, peer: Peer, a: AccountStatus, now: Double) {
    val l = state.listing(peer)
    val sessions = l?.sessionsOf(a) ?: emptyList()
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        SectionTitle("会话")
        if (sessions.isEmpty()) {
            Text(
                AccountSessions.empty(a, launch = false, remoteOff = l?.status?.remoteOn == false),
                style = Type.callout,
                color = palette.secondary,
                modifier = Modifier.fillMaxWidth().tile(palette.tile).padding(14.dp),
            )
        } else {
            Column(Modifier.fillMaxWidth().clip(RoundedCornerShape(14.dp)).background(palette.tile)) {
                sessions.forEachIndexed { i, s ->
                    if (i > 0) RowDivider(36.dp)
                    SessionRow(s, Texts.sessionDetail(s, now, state.sessionCents(s, peer)), onOpen = { model.attach(s, peer, readOnly = false) })
                }
            }
        }
    }
}

object AccountSessions {
    /**
     * 没有会话时那句话：怎么启动一个。那台电脑上没装这个工具的命令时终端里起不来；「远程会话」的开关关着时终端里启动的接不上
     * （远程启动的照样接得上：它总是放进宿主里）。launch：能在这里「新建会话」（A7）
     */
    fun empty(a: AccountStatus, launch: Boolean, remoteOff: Boolean): String {
        val none = "电脑上暂无这个账号可接入的会话。"
        val launchHint = if (launch) "点「新建会话」在电脑上启动一个" else ""
        if (a.whyCLI == "tool_missing") {
            return none + Texts.canWhy("tool_missing", a.tool) + "，无法在终端里启动这个账号" + (if (launch) "；可以" + launchHint else "") + "。"
        }
        if (remoteOff) {
            return none + (if (launch) launchHint + "；" else "") + "电脑上「远程会话」的开关关着，在终端里启动的会话接不上：先在电脑上打开它（或运行 cca remote on）。"
        }
        return none + (
            if (launch) launchHint + "，或在电脑的终端里运行 " + Texts.launchCommand(a) + "。"
            else "在电脑的终端里运行 " + Texts.launchCommand(a) + " 启动一个，就会显示在这里。"
            )
    }
}

/**
 * 网络出口（Mac App 账号页「网络出口」一节里出口检测的那一部分）：最近一次检测的结果（标题旁边）、纯净度、DNS / WebRTC 的泄露检测、什么时候测的、
 * 过时了没有。线路（端口、节点、出口 IP、运营商）手机上没有：电脑不放上来；检测要在电脑上做（「检测出口」，或者运行 cca check 账号）
 */
@Composable
private fun NetSection(a: AccountStatus, net: AccountNet, now: Double) {
    val p = palette
    // 旧结果（过时、换了节点）是灰的：它说的不是现在的出口（和 Mac App 一样）
    val dim = net.stale || !net.applies
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            SectionTitle("网络出口", Modifier.weight(1f))
            if (net.checked) Tag(Texts.healthResult(net.result, net.region), color = if (dim) SystemGray else p.health(net.result))
        }
        Column(Modifier.fillMaxWidth().tile(p.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
            if (!net.checked) {
                Text(
                    if (a.isAPI) "尚未检测。在电脑上点「检测连接」（或运行 " + Texts.checkCommand(a) + "），检查接口能否连接。"
                    else "尚未检测。在电脑上点「检测出口」（或运行 " + Texts.checkCommand(a) + "），查看这个账号的出口 IP、地区、纯净度，以及 DNS / WebRTC 是否有泄露风险。",
                    style = Type.callout,
                    color = p.secondary,
                )
            } else {
                if (!net.applies) InfoLabel("节点已更换：这是旧节点的结果，请在电脑上重新检测新的出口。", Glyph.Swap, tint = p.primary, style = Type.callout)
                if (!a.isAPI && (net.trust != null || net.dns != null || net.webrtc != null)) {
                    // 一行放不下时纯净度单独一行、DNS 和 WebRTC 一行，再放不下才一个一行
                    FirstThatFits(
                        Modifier,
                        { Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { TrustTag(net, dim); LeakTags(net, dim) } },
                        {
                            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                                TrustTag(net, dim)
                                Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) { LeakTags(net, dim) }
                            }
                        },
                        { Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { TrustTag(net, dim); LeakTags(net, dim) } },
                    )
                }
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    net.checkedEpoch?.let { Text(Texts.agoPhrase(now - it) + (if (net.atLaunch) "启动时检测" else "检测"), style = Type.caption, color = p.secondary) }
                    if (net.stale) InfoLabel("结果已经过时", Glyph.ClockAlert, tint = p.orange)
                }
            }
        }
    }
}

/** 纯净度的小标签（Mac App 的 HealthSummary：颜色跟着检测的结果） */
@Composable
private fun TrustTag(net: AccountNet, dim: Boolean) {
    val t = net.trust ?: return
    Tag("纯净度 " + t + (net.trustLabel?.let { " · " + it } ?: ""), color = if (dim) SystemGray else palette.health(net.result))
}

/** 泄露检测的小标签（Mac App 的 HealthSummary：有泄露检测时 DNS、WebRTC 两个都放） */
@Composable
private fun LeakTags(net: AccountNet, dim: Boolean) {
    if (net.dns == null && net.webrtc == null) return
    Tag(Texts.leak(net.dns, "DNS"), color = if (dim) SystemGray else palette.leak(net.dns))
    Tag(Texts.leak(net.webrtc, "WebRTC"), color = if (dim) SystemGray else palette.leak(net.webrtc))
}
