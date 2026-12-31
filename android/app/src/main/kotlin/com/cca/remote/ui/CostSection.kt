// 账号页的「折合金额」（iPhone 的 CostSection，照 Mac App 的）：按官方 API 的价格把这个账号用掉的 token 折成美元（不是实际花费）：所有设备加起来，
// 或者只算设备菜单里选的那一台（用过它的有两台以上时才有菜单；和折合金额页共用一个设置）。按周还是按天（也和折合金额页共用），一张柱状图（右边是
// 纵轴的刻度；点一根柱子，下面那一行换成那一项的金额、请求数），图下面一行是本周 / 平均 / 合计 / 缓存命中，再下面是这一周 / 今天（点了柱子时是
// 那一项）的 token（看所有设备时）；开始时还没有记录的那一项颜色浅（图例）；按模型的、没有公开价格的模型；账号太多、电脑没放按模型、按设备的时
// 说一句；同步的状态。从几月几日开始有记录、按谁的价格折算、价格表的日期、多久以前统计的一直写在最下面
package com.cca.remote.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountCost
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.HostStatus
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.Peer
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.CostScope
import com.cca.remote.model.CostScopeOption
import com.cca.remote.model.costScopeShownFor

/**
 * peer：账号在哪台电脑上：那台电脑让这台手机远程管理时标题右边是「刷新」（Mac App 的同一个：立即统计，并与这个账号的其他设备同步；第三方 API 账号 cca 4.0.25 起也同步）
 */
@Composable
fun CostSection(model: AppModel, state: AppState, account: AccountStatus, host: HostStatus?, now: Double, peer: Peer) {
    val days = state.costDays
    val c = account.cost
    val scope = state.costScopeShownFor(c)
    val options = c?.let { CostSection.options(it) } ?: emptyList()
    // 点了的那一根柱子：换了按周 / 按天、换了设备就不算了
    var picked by remember(days, scope) { mutableStateOf<Double?>(null) }
    val manage = peer.takeIf { state.manageable(it) }
    val refresh: @Composable (Boolean) -> Unit = { compact ->
        if (manage != null) {
            ManageAction(
                "刷新", "刷新中…", Glyph.Refresh,
                busy = state.managingOp(manage) == ManageOp.Cost,
                blocked = state.manageBlocked(manage),
                hint = "请电脑立即统计，并与这个账号的其他设备同步",
                compact = compact,
            ) { model.manage(ManageOp.Cost, manage) }
        }
    }
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        // 一行放不下时「刷新」只画图标；还放不下（设备的名字长、手机窄）时选设备、按周按日换到第二行，再放不下（系统的字号大）时一样一行：不把它们挤成省略号
        FirstThatFits(
            Modifier.fillMaxWidth(),
            {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    SectionTitle("折合金额", Modifier.weight(1f))
                    CostPickers(model, c, scope, options, days)
                    refresh(false)
                }
            },
            {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                    SectionTitle("折合金额", Modifier.weight(1f))
                    CostPickers(model, c, scope, options, days)
                    refresh(true)
                }
            },
            {
                Column(horizontalAlignment = Alignment.End, verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        SectionTitle("折合金额", Modifier.weight(1f))
                        refresh(false)
                    }
                    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) { CostPickers(model, c, scope, options, days) }
                }
            },
            {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        SectionTitle("折合金额", Modifier.weight(1f))
                        refresh(false)
                    }
                    CostPickers(model, c, scope, options, days)
                }
            },
        )
        if (c != null) {
            CostChartTile(c, host, scope, days, now, picked) { picked = it }
        } else {
            Text(
                if (host?.costLeftOut == true) "电脑上的账号较多，折合金额没有上传（请在电脑上的 cca App 中查看）。" else Texts.costEmpty(account.tool),
                style = Type.callout,
                color = palette.secondary,
                modifier = Modifier.fillMaxWidth().tile(palette.tile).padding(14.dp),
            )
        }
        Text(
            listOfNotNull(
                c?.sinceEpoch?.let { Texts.costSince(it, account.tool, now) },
                Texts.costFootnote(listOf(account.tool), host?.cost?.pricesDate),
                Texts.costFreshness(host?.cost, now),
            ).joinToString(""),
            style = Type.caption,
            color = palette.secondary,
        )
    }
}

object CostSection {
    /**
     * 这个账号的那一页有没有这一节：有数据（第三方 API 账号只在有数据时有：cca 4.0.12 及以前不算它们的）；或者那台电脑开着折合金额
     * （官方账号），只是没放上来、还没有记录
     */
    fun shows(a: AccountStatus, host: HostStatus?): Boolean = a.cost != null || (!a.isAPI && (host?.cost != null || host?.costLeftOut == true))

    /** 设备菜单里的几台：用过这个账号的（cca 排好的：放上来的那台在前，别的按 30 天的金额从多到少）；以前的 cca 没给编号的不列 */
    fun options(c: AccountCost): List<CostScopeOption> = c.devices.filter { it.key.isNotEmpty() }.map { CostScopeOption(it.key, Texts.costMenuName(it), it.name) }
}

/** 选设备（用过它的有两台以上时）、按周还是按天（有数据时） */
@Composable
private fun CostPickers(model: AppModel, c: AccountCost?, scope: CostScope, options: List<CostScopeOption>, days: Boolean) {
    if (options.size >= 2) CostScopePicker(options, scope, onPick = { model.setCostScope(it) })
    if (c != null) CostGranularityPicker(days) { model.setCostDays(it) }
}

/** full 是整个账号的；看一台设备时画那一台的（各项的起止、颜色浅不浅照账号的）。请求数、没有公开价格的模型 cca 只给整个账号的 */
@Composable
private fun CostChartTile(full: AccountCost, host: HostStatus?, scope: CostScope, days: Boolean, now: Double, picked: Double?, onPick: (Double?) -> Unit) {
    val p = palette
    val c = full.scoped(scope.key) ?: full
    val all = scope == CostScope.All
    val device = scope.key?.let { k -> full.devices.firstOrNull { it.key == k }?.name }
    val bars = c.periods(days)
    val hit = bars.firstOrNull { it.id == picked }
    val notes = Texts.costNotes(full, scope, now)
    val small = Type.caption.copy(fontFeatureSettings = Type.digits)
    Column(Modifier.fillMaxWidth().tile(p.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
        if (bars.any { it.cents > 0 }) {
            CostBarChart(
                bars, days, CostChart.domain(listOf(full.periods(days)), days, now), CostChart.niceTop(CostChart.maxUSD(listOf(bars))), now,
                Modifier.height(chartHeight(150.dp)), requests = all, picked = picked, onPick = onPick,
            )
            Text(hit?.let { Texts.costBarDetail(it, days, all, now) } ?: Texts.costCaption(c, days), style = small, color = p.secondary)
            if (all) {
                val shown = hit ?: bars.lastOrNull { it.current }
                shown?.let { Texts.costPeriodTokens(it, hit != null, days, now) }?.let { Text(it, style = small, color = p.secondary) }
            }
            if (bars.any { it.partial && it.cents > 0 }) CostPartialLegend()
        } else {
            Text(Texts.costNoUsage(device, days), style = Type.callout, color = p.secondary)
        }
        val models = c.models
        if (models != null && models.any { !it.range(days).isEmpty }) {
            HorizontalDivider(thickness = 0.5.dp, color = p.hairline)
            CostModelList(models, days, CostChart.modelOther(c, days), host?.costReview?.model)
        }
        if (all) Texts.costUnpriced(full.unpricedModels, full.unpricedRequests)?.let { Text(it, style = Type.caption, color = p.secondary) }
        if (full.models == null && host?.cost?.brief == true) {
            Text("电脑上的账号较多，按模型、按设备的金额没有上传（请在电脑上的 cca App 中查看）。", style = Type.caption, color = p.secondary)
        }
        if (notes.isNotEmpty()) Column(verticalArrangement = Arrangement.spacedBy(6.dp)) { for (n in notes) CostNoteLine(n) }
    }
}
