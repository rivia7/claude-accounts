import AppKit
import SwiftUI

/// 折合金额页最下面的「这台 Mac 上最近的会话」（cca 给的 `cost_sessions`，PROTOCOL 2.2）：一个会话一行，最后一条回复新的在前（cca 排好的），
/// 先列 `initial` 个，「显示全部」列出 cca 给的全部（最多 100 个）。点一行展开：起止时间、token、模型、用过的几个账号、补上的和估算的说明，
/// 「复制会话 ID」「在访达中显示」。只在看所有设备、本机时显示：会话只记在这台 Mac 上，不同步。数字都是 cca 给的，App 只排版
struct CostSessionsSection: View {
    let sessions: [CostSession]
    let scan: CostScan?
    let currency: String
    let now: Double
    /// 列出全部（命令行工具编不了 @State 宏：State 类型直接用）
    private let showAll = State(initialValue: false)
    /// 展开了的会话（CostSession.id）
    private let open = State<Set<String>>(initialValue: Self.openAtStart)
    /// 先列几个
    static let initial = 8
    #if DEBUG
    /// 截图模式（Snapshot 的 cost-sessions 场景）：一出来就展开着的会话
    static var openAtStart: Set<String> = []
    #else
    static let openAtStart: Set<String> = []
    #endif

    var body: some View {
        VStack(alignment: .leading, spacing: 8) {
            Text(Texts.costSessionsTitle)
                .font(.title3.weight(.semibold))
                .accessibilityAddTraits(.isHeader)
                .padding(.top, 10)
            Text(Texts.costSessionsCaption)
                .font(.caption)
                .foregroundStyle(.secondary)
                .fixedSize(horizontal: false, vertical: true)
            if sessions.isEmpty {
                if let empty = Texts.costSessionsEmpty(scan) {
                    Text(empty).foregroundStyle(.secondary)
                }
            } else {
                let shown = showAll.wrappedValue ? sessions : Array(sessions.prefix(Self.initial))
                VStack(spacing: 0) {
                    ForEach(Array(shown.enumerated()), id: \.element.id) { i, s in
                        if i > 0 { Divider().padding(.horizontal, 14) }
                        CostSessionRow(session: s, currency: currency, now: now, open: open.wrappedValue.contains(s.id)) {
                            withAnimation(.snappy(duration: 0.2)) {
                                if open.wrappedValue.contains(s.id) { open.wrappedValue.remove(s.id) } else { open.wrappedValue.insert(s.id) }
                            }
                        }
                    }
                }
                .padding(.vertical, 4)
                .background(RoundedRectangle(cornerRadius: 14, style: .continuous).fill(Surface.tile))
                if sessions.count > Self.initial {
                    Button(showAll.wrappedValue ? "收起" : "显示全部 \(sessions.count) 个会话") { showAll.wrappedValue.toggle() }
                        .buttonStyle(.link)
                        .font(.callout)
                }
            }
        }
    }
}

/// 一个会话一行：左边是账号的头像（只用过一个账号表里的账号时；用过几个的是金额最多的那个，认不出的是一个问号），名字是用过的账号
/// （同 cca cost sessions 的账号那一栏），下面一行小字是工具、目录、请求数；右边是最后使用的时间和金额。点了展开 / 收起细节
private struct CostSessionRow: View {
    @Environment(AppModel.self) private var model
    let session: CostSession
    let currency: String
    let now: Double
    let open: Bool
    let toggle: () -> Void
    /// 鼠标在不在这一行上
    private let hovering = State(initialValue: false)

    /// 账号表里的键 → 显示用的名字（别名，没有别名是邮箱）
    private func name(_ key: String) -> String? {
        model.state?.account(AccountRef(tool: session.tool, key: key))?.displayName
    }

    var body: some View {
        let s = session
        let who = Texts.costSessionAccount(s, name: name)
        VStack(alignment: .leading, spacing: 0) {
            Button(action: toggle) {
                HStack(spacing: 10) {
                    avatar
                    VStack(alignment: .leading, spacing: 3) {
                        Text(who).font(.body.weight(.medium)).lineLimit(1)
                        Text(Texts.costSessionLine(s, path: model.displayPath))
                            .font(.caption)
                            .foregroundStyle(.secondary)
                            .lineLimit(1)
                            .truncationMode(.middle)
                    }
                    Spacer(minLength: 12)
                    Text(Texts.costSessionTime(s.lastEpoch, now: now))
                        .font(.callout.monospacedDigit())
                        .foregroundStyle(.secondary)
                        .lineLimit(1)
                    Text(Texts.costSessionMoney(s, currency: currency))
                        .font(.callout.weight(.semibold).monospacedDigit())
                        .lineLimit(1)
                        .frame(minWidth: 76, alignment: .trailing)
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.tertiary)
                        .rotationEffect(.degrees(open ? 90 : 0))
                        .accessibilityHidden(true)
                }
                .padding(.horizontal, 14)
                .padding(.vertical, 10)
                .contentShape(Rectangle())
                .background(RoundedRectangle(cornerRadius: 10, style: .continuous)
                    .fill(hovering.wrappedValue ? Color.primary.opacity(0.05) : .clear)
                    .padding(.horizontal, 4))
            }
            .buttonStyle(.plain)
            .onHover { hovering.wrappedValue = $0 }
            .accessibilityElement(children: .ignore)
            .accessibilityLabel(who)
            .accessibilityValue(Texts.costSessionSummary(s, currency: currency, now: now, path: model.displayPath))
            .accessibilityHint(open ? "收起这个会话的细节" : "展开这个会话的细节")
            if open { details }
        }
    }

    /// 用过的账号里在账号表里的第一个（cca 排好的：金额最多的在前）
    private var tableAccount: Account? {
        for a in session.accounts {
            if let k = a.account, let found = model.state?.account(AccountRef(tool: session.tool, key: k)) { return found }
        }
        return nil
    }

    /// 账号的头像（不画在用的绿点：说的是这个会话，不是账号现在在不在用）；没有账号表里的账号时是一个问号（同「无法识别账号」那一行）
    @ViewBuilder
    private var avatar: some View {
        if let a = tableAccount {
            BadgeAvatar(account: a, size: 28)
                .accessibilityHidden(true)
        } else {
            Image(systemName: "questionmark")
                .font(.system(size: 13, weight: .semibold))
                .foregroundStyle(.secondary)
                .frame(width: 28, height: 28)
                .background(Circle().fill(Color.primary.opacity(0.08)))
                .accessibilityHidden(true)
        }
    }

    /// 展开以后：左边一栏说明、右边是 cca 给的数（可以选中复制），下面几句说明和两个操作
    private var details: some View {
        let s = session
        let rows: [(String, String)] = [
            ("时间", Texts.costSessionSpan(s, now: now)),
            ("token", Texts.costSessionTokens(s)),
            ("模型", Texts.costSessionModels(s, currency: currency)),
            ("账号", Texts.costSessionAccounts(s, currency: currency, name: name)),
        ].compactMap { k, v in v.map { (k, $0) } }
        return VStack(alignment: .leading, spacing: 10) {
            Grid(alignment: .leadingFirstTextBaseline, horizontalSpacing: 12, verticalSpacing: 5) {
                ForEach(rows, id: \.0) { k, v in
                    GridRow {
                        Text(k).foregroundStyle(.secondary)
                        Text(v)
                            .monospacedDigit()
                            .textSelection(.enabled)
                            .fixedSize(horizontal: false, vertical: true)
                    }
                }
            }
            ForEach(Texts.costSessionNotes(s, currency: currency, review: model.costReview?.model), id: \.self) { n in
                Label(n, systemImage: "info.circle")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            HStack(spacing: 8) {
                RowAction("复制会话 ID", systemImage: "doc.on.doc") { model.copy(s.sessionID) }
                    .help("复制这个会话的 ID：" + s.sessionID)
                if let d = s.cwd, FileManager.default.fileExists(atPath: d) {
                    RowAction("在访达中显示", systemImage: "folder") {
                        NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: d)])
                    }
                    .help(d)
                }
            }
        }
        .font(.callout)
        .padding(.leading, 14 + 28 + 10)
        .padding(.trailing, 14)
        .padding(.bottom, 12)
    }
}
