import CcaRemoteKit
import SwiftUI

/// 账号详情页的「实际模型」一节（Mac App 账号页的同一节：Gemini 的官方账号；宿主的 act）：近 30 天这个账号每次请求选的模型，和服务器报的、
/// 实际回答的模型是否一致（不一致的在前）；下面是那台电脑上无法识别账号的那一份（Antigravity App 里的、直接运行 agy 的：各 Gemini 账号的页上
/// 是同一份）。读的是 Antigravity 自己的会话库，结论是电脑上的 cca 判的，这里只照着说、上色（Texts.actual…、Palette.actual）
struct ActualModelsSection: View {
    let account: AccountStatus
    /// 那台电脑上无法识别账号的那一份（HostStatus.actualModels）
    let unattributed: ActualModels?
    let now: Double

    /// 出不出现（Mac App 的 AppModel.actualModelsShown）：Gemini 的官方账号，它自己有记录，或者那台电脑上有无法识别账号的
    static func shows(_ a: AccountStatus, host: HostStatus?) -> Bool {
        !a.isAPI && a.tool == "agy" && (a.actualModels != nil || host?.actualModels != nil)
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text(Texts.actualTitle).font(.headline)
            VStack(alignment: .leading, spacing: 12) {
                if let own = account.actualModels {
                    ActualModelsBlock(models: own, now: now)
                } else {
                    Text(Texts.actualNone(days: unattributed?.days ?? 30)).foregroundStyle(.secondary)
                }
                if let rest = unattributed {
                    Divider()
                    ActualModelsBlock(title: Texts.actualUnattributed, models: rest, note: Texts.actualUnattributedNote, now: now)
                }
                Text(Texts.actualCaption + Texts.actualFootnote).font(.caption).foregroundStyle(.secondary)
            }
            .font(.callout)
            .fixedSize(horizontal: false, vertical: true)
            .padding(14)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
        }
    }
}

/// 一份：那一句（几次请求、几次不一致）、一种一行（结论的小标签、实际模型、几次；下面一句是选的模型、有 App 里的请求时的来源、时间）、
/// 没列出的还有几种、说明。一致的那几行不写选的模型（几种写法、几档并成了一行）
private struct ActualModelsBlock: View {
    var title: String?
    let models: ActualModels
    var note: String?
    let now: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text((title.map { $0 + " · " } ?? "") + Texts.actualSummary(models))
            ForEach(models.rows) { r in
                VStack(alignment: .leading, spacing: 4) {
                    HStack(alignment: .firstTextBaseline, spacing: 8) {
                        Tag(text: Texts.actualVerdict(r.shownVerdict), color: Palette.actual(r.shownVerdict))
                        Text(r.actual).font(.callout.weight(.medium)).lineLimit(1).truncationMode(.middle)
                        Spacer(minLength: 4)
                        Text(Texts.actualRequests(r.requests)).monospacedDigit().foregroundStyle(.secondary).lineLimit(1).layoutPriority(1)
                    }
                    let detail = Texts.actualDetail(r, source: models.showsSource, now: now)
                    if !detail.isEmpty {
                        Text(detail).font(.caption).foregroundStyle(.secondary)
                    }
                }
                .accessibilityElement(children: .combine)
            }
            if models.more > 0 {
                Text(Texts.actualMore(models.more)).font(.caption).foregroundStyle(.secondary)
            }
            if let note {
                Text(note).font(.caption).foregroundStyle(.secondary)
            }
        }
    }
}
