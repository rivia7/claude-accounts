import SwiftUI

/// 账号页的「实际模型」一节（Gemini 的官方账号；PROTOCOL 2.2 的 `actual_models`）：近 30 天这个账号每次请求选的模型，和服务器报的、实际回答的
/// 模型是否一致（不一致的在前）；下面是这台电脑上无法识别账号的那一份（Antigravity App 里的、直接运行 agy 的：各 Gemini 账号的页上是同一份）。
/// 读的是 Antigravity 自己的会话库，结论由 cca 判，这里只照着说、上色（Texts.actual…、Palette.actual）。出不出现看 AppModel.actualModelsShown
struct ActualModelsSection: View {
    @Environment(AppModel.self) private var model
    let account: Account

    var body: some View {
        let shared = model.state?.actualModels
        let now = Date().timeIntervalSince1970
        VStack(alignment: .leading, spacing: 14) {
            SectionHeader(Texts.actualTitle) { EmptyView() }
            if let own = account.actualModels {
                ActualModelsBlock(models: own, now: now)
            } else {
                Text(Texts.actualNone(days: shared?.days ?? 30))
                    .font(.callout)
                    .foregroundStyle(.secondary)
            }
            if let rest = shared?.unattributed {
                ActualModelsBlock(title: Texts.actualUnattributed, models: rest, note: Texts.actualUnattributedNote, now: now)
            }
            Text(Texts.actualCaption + Texts.actualFootnote)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
        }
    }
}

/// 一份：那一句（几次请求、几次不一致）、一张表（结论、有 App 里的请求时的来源、选的模型、实际模型、请求、时间；放不下时先去掉时间，
/// 名字再长的截短）、没列出的还有几种、说明。一致的那几行不写选的模型（几种写法、几档并成了一行）
private struct ActualModelsBlock: View {
    var title: String?
    let models: ActualModels
    var note: String?
    let now: Double

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text((title.map { $0 + " · " } ?? "") + Texts.actualSummary(models))
                .font(.callout)
                .fixedSize(horizontal: false, vertical: true)
            ViewThatFits(in: .horizontal) {
                table(days: true)
                table(days: false)
            }
            .font(.callout)
            if models.more > 0 {
                Text(Texts.actualMore(models.more))
                    .font(.caption)
                    .foregroundStyle(.secondary)
            }
            if let note {
                Text(note)
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
        }
    }

    private func table(days: Bool) -> some View {
        let c = Texts.actualColumns
        let sources = models.showsSource
        return Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 16, verticalSpacing: 6) {
            GridRow {
                Text(c.verdict)
                if sources { Text(c.source) }
                Text(c.asked)
                Text(c.actual)
                Text(c.requests).gridColumnAlignment(.trailing)
                if days { Text(c.days) }
            }
            .font(.caption)
            .foregroundStyle(.secondary)
            ForEach(models.rows) { r in
                GridRow {
                    Tag(text: Texts.actualVerdict(r.verdict), color: Palette.actual(r.verdict))
                    if sources {
                        Text(Texts.actualSource(r.source)).foregroundStyle(.secondary)
                    }
                    Text(r.asked ?? "")
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                    Text(r.actual)
                        .lineLimit(1)
                        .truncationMode(.middle)
                        .textSelection(.enabled)
                    Text(Texts.grouped(r.requests)).monospacedDigit()
                    if days {
                        Text(Texts.actualDays(r, now: now))
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                    }
                }
            }
        }
    }
}
