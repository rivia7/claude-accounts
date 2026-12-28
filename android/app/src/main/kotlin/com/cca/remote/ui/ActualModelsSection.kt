// 账号详情页的「实际模型」一节（iPhone 的 ActualModelsSection.swift，照 Mac App 账号页的同一节：Gemini 的官方账号；宿主的 act）：近 30 天这个账号
// 每次请求选的模型，和服务器报的、实际回答的模型是否一致（不一致的在前）；下面是那台电脑上无法识别账号的那一份（Antigravity App 里的、直接运行 agy 的：
// 各 Gemini 账号的页上是同一份）。读的是 Antigravity 自己的会话库，结论是电脑上的 cca 判的，这里只照着说、上色（Texts.actual…、Palette.actual）。
// 出不出现看 AccountDetail.actualShows
package com.cca.remote.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.ActualModels

/** unattributed：那台电脑上无法识别账号的那一份（HostStatus.actualModels） */
@Composable
fun ActualModelsSection(account: AccountStatus, unattributed: ActualModels?, now: Double) {
    val p = palette
    val own = account.actualModels
    Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
        SectionTitle(Texts.actualTitle)
        Column(Modifier.fillMaxWidth().tile(p.tile).padding(14.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            if (own != null) {
                ActualModelsBlock(null, own, null, now)
            } else {
                Text(Texts.actualNone(unattributed?.days ?: 30), style = Type.callout, color = p.secondary)
            }
            if (unattributed != null) {
                RowDivider(0.dp)
                ActualModelsBlock(Texts.actualUnattributed, unattributed, Texts.actualUnattributedNote, now)
            }
            Text(Texts.actualCaption + Texts.actualFootnote, style = Type.caption, color = p.secondary)
        }
    }
}

/**
 * 一份：那一句（几次请求、几次不一致）、一种一行（结论的小标签、实际模型、几次；下面一句是选的模型、有 App 里的请求时的来源、时间）、
 * 没列出的还有几种、说明。一致的那几行不写选的模型（几种写法、几档并成了一行）
 */
@Composable
private fun ActualModelsBlock(title: String?, models: ActualModels, note: String?, now: Double) {
    val p = palette
    Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
        Text((if (title != null) "$title · " else "") + Texts.actualSummary(models), style = Type.callout, color = p.primary)
        for (r in models.rows) {
            // 一种读屏念成一句（iPhone 的 accessibilityElement(children: .combine)）
            Column(Modifier.semantics(mergeDescendants = true) {}, verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Tag(Texts.actualVerdict(r.shownVerdict), color = p.actual(r.shownVerdict))
                    Text(
                        r.actual, style = Type.callout.copy(fontWeight = FontWeight.Medium), color = p.primary, maxLines = 1,
                        overflow = TextOverflow.MiddleEllipsis, modifier = Modifier.weight(1f),
                    )
                    Text(Texts.actualRequests(r.requests), style = Type.callout.copy(fontFeatureSettings = Type.digits), color = p.secondary, maxLines = 1)
                }
                val detail = Texts.actualDetail(r, source = models.showsSource, now = now)
                if (detail.isNotEmpty()) Text(detail, style = Type.caption, color = p.secondary)
            }
        }
        if (models.more > 0) Text(Texts.actualMore(models.more), style = Type.caption, color = p.secondary)
        if (note != null) Text(note, style = Type.caption, color = p.secondary)
    }
}
