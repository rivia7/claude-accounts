import CcaRemoteKit
import SwiftUI

/// 「会话与评审」页的「评审导图」（各台电脑放上来的 reviews，Review.swift；Mac App 的 ReviewMapContent）：最上面是各台电脑现在请谁评审、用什么
/// 模型（让这台手机远程管理的能就地换），下面一个会话一棵：会话在上面，请过的评审缩进在下面、用线连着（手机窄，Mac 上是左右两栏）。
/// 圆点是最后几次的结果；手机上没有鼠标指着看，点评审的卡片展开，写着各是什么时候、有几条
struct ReviewMapContent: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion
    let hosts: [(peer: Peer, host: HostStatus)]
    let now: Double
    /// 列出全部
    @Binding var all: Bool
    /// 展开了的评审（ReviewTree.talkID）
    @Binding var open: Set<String>
    /// 先列几个（Mac 是 12 个）
    static let initial = 6

    var body: some View {
        let found = Pages.reviews(hosts)
        let settings = Pages.reviewerHosts(hosts)
        let machines = Set(found.items.map(\.peer.fp)).count > 1
        VStack(alignment: .leading, spacing: 18) {
            TipCard(id: .reviewMap, title: "这张图怎么看", message: Texts.reviewMapTip)
            if !settings.isEmpty {
                VStack(spacing: 0) {
                    ForEach(Array(settings.enumerated()), id: \.element.peer.pid) { i, h in
                        if i > 0 { Divider().padding(.leading, 42) }
                        ReviewerLine(peer: h.peer, host: h.host, named: settings.count > 1)
                    }
                }
                .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
            }
            if !found.leftOut.isEmpty {
                Label(Texts.reviewMapLeftOut(found.leftOut.map(\.name)), systemImage: "info.circle")
                    .font(.caption)
                    .foregroundStyle(.secondary)
                    .fixedSize(horizontal: false, vertical: true)
            }
            if found.items.isEmpty {
                if found.leftOut.isEmpty {
                    Text(Texts.reviewMapEmpty(on: hosts.contains { ($0.host.reviewer ?? .off) != .off }))
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            } else {
                VStack(alignment: .leading, spacing: 12) {
                    legend
                    ForEach(all ? found.items : Array(found.items.prefix(Self.initial))) { x in
                        ReviewTree(item: x, machine: machines ? x.peer.name : nil, now: now, open: open) { id in
                            withAnimation(motion(.snappy(duration: 0.2))) {
                                if open.contains(id) { open.remove(id) } else { open.insert(id) }
                            }
                        }
                    }
                }
                if found.items.count > Self.initial {
                    Button(all ? "收起" : "显示全部 \(found.items.count) 个会话") { all.toggle() }
                        .font(.callout)
                }
            }
        }
    }

    /// 圆点各是什么意思：一行，字调大了一行放不下时两个一行
    private var legend: some View {
        ViewThatFits(in: .horizontal) {
            legendRow([.ok, .suspect, .found, .failed])
            VStack(alignment: .leading, spacing: 6) {
                legendRow([.ok, .suspect])
                legendRow([.found, .failed])
            }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .accessibilityHidden(true)
    }

    private func legendRow(_ results: [ReviewResult]) -> some View {
        HStack(spacing: 12) {
            ForEach(results, id: \.self) { r in
                HStack(spacing: 5) {
                    ReviewDot(result: r)
                    Text(Texts.reviewResult(r)).lineLimit(1)
                }
            }
        }
    }
}

/// 一台电脑现在请谁评审、用什么模型（named：几台电脑时写上是哪台）；让这台手机远程管理的，右边是「更换」（和总览「⋯」里的「并行评审」是同一个菜单）
private struct ReviewerLine: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let host: HostStatus
    let named: Bool

    var body: some View {
        let setting = host.reviewer ?? .off
        let text = Texts.reviewerLine(setting, accounts: host.accounts, knobs: host.reviewerKnobs)
        HStack(alignment: .center, spacing: 10) {
            HStack(alignment: .firstTextBaseline, spacing: 10) {
                Image(systemName: setting == .off ? "circle.dashed" : "checkmark.circle")
                    .foregroundStyle(.secondary)
                    .frame(width: 18)
                    .accessibilityHidden(true)
                VStack(alignment: .leading, spacing: 2) {
                    if named { Text(peer.name).font(.callout.weight(.medium)).lineLimit(1) }
                    Text(text)
                        .font(named ? .caption : .callout)
                        .foregroundStyle(named ? .secondary : .primary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
            .accessibilityElement(children: .combine)
            Spacer(minLength: 4)
            if model.manageable(peer), ReviewerMenu.offered(host) {
                let running = model.managingOp(on: peer)
                let busy = running.map { op in
                    switch op {
                    case .reviewer, .reviewerKnob: return true
                    default: return false
                    }
                } ?? false
                Menu {
                    if let blocked = model.manageBlocked(peer) { Text(blocked) }
                    ReviewerMenu(peer: peer, host: host).disabled(model.manageBlocked(peer) != nil)
                } label: {
                    HStack(spacing: 4) {
                        if busy { ProgressView().controlSize(.mini) } else { Image(systemName: "slider.horizontal.3") }
                        Text(busy ? "更换中…" : "更换").lineLimit(1)
                    }
                    .font(.caption.weight(.medium))
                }
                .buttonStyle(.bordered)
                .buttonBorderShape(.capsule)
                .controlSize(.small)
                .fixedSize()
                .accessibilityLabel("更换「\(peer.name)」的评审账号、模型")
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
    }
}

/// 并行评审请哪个账号、用什么模型（Mac App 设置里的「并行评审」；总览「⋯」的那一项、评审导图顶上的「更换」里都是它）：这台手机看得到的 ChatGPT、
/// Gemini 账号，选了就请电脑换（cca reviewer）；评审账号看得到、那台电脑给了能选哪些时，再有模型、思考强度、快速模式（Antigravity 没有快速模式，
/// 第三方 API 账号不知道有哪些模型）。选的是默认的那一项时请它改回默认：以后 cca 换了默认的跟着换
struct ReviewerMenu: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let host: HostStatus

    var body: some View {
        if let rv = host.reviewer {
            let other = Texts.reviewerOther(rv)
            Section(Texts.reviewerNote) {
                Picker("评审账号", selection: Binding(get: { other == nil ? rv.accountID : "" }, set: { id in
                    if id != rv.accountID || other != nil, id != "" { model.manage(.reviewer(account: id), on: peer) }
                })) {
                    Text("关闭").tag(String?.none)
                    ForEach(Self.accounts(host)) { a in Text(Texts.reviewerChoice(a)).tag(String?.some(a.id)) }
                    if let other { Text(other).tag(String?.some("")) }
                }
                .pickerStyle(.inline)
                .labelsHidden()
            }
            if let id = rv.accountID, let k = host.reviewerKnobs {
                Section { knobs(k, account: id) }
            }
        }
    }

    @ViewBuilder
    private func knobs(_ k: HostReviewerKnobs, account: String) -> some View {
        if !k.models.isEmpty {
            Picker("模型", selection: Binding(get: { k.now.model }, set: { m in
                if m != k.now.model { set(.model(m == k.usual.model ? nil : m), account) }
            })) {
                options(k.models, usual: k.usual.model)
            }
            .pickerStyle(.menu)
        }
        if !k.efforts.isEmpty {
            Picker("思考强度", selection: Binding(get: { k.now.effort }, set: { e in
                if e != k.now.effort { set(.effort(e == k.usual.effort ? nil : e), account) }
            })) {
                options(k.efforts, usual: k.usual.effort)
            }
            .pickerStyle(.menu)
        }
        if k.hasFast {
            Picker("快速模式", selection: Binding(get: { k.now.fast }, set: { on in
                if on != k.now.fast { set(.fast(on == k.usual.fast ? nil : on), account) }
            })) {
                Text(Texts.reviewerFast(true, usual: k.usual.fast)).tag(true)
                Text(Texts.reviewerFast(false, usual: k.usual.fast)).tag(false)
            }
            .pickerStyle(.menu)
        }
    }

    /// 没有默认的（第三方 API 账号）多一项「照账号自己的设置」
    @ViewBuilder
    private func options(_ values: [String], usual: String?) -> some View {
        if usual == nil { Text(Texts.reviewerOption(nil, usual: nil)).tag(String?.none) }
        ForEach(values, id: \.self) { v in Text(Texts.reviewerOption(v, usual: usual)).tag(String?.some(v)) }
    }

    private func set(_ knob: ReviewerKnob, _ account: String) { model.manage(.reviewerKnob(account: account, knob), on: peer) }

    /// 能请谁评审：这台手机看得到的 ChatGPT、Gemini 账号（Claude Code 是被评审的），照那台电脑上的先后
    static func accounts(_ st: HostStatus?) -> [AccountStatus] {
        (st?.accounts ?? []).filter { HostReviewer.tools.contains($0.tool) }
    }

    /// 给不给这一项：开着的总能关掉；关着、一个能请的账号都没有的不给；旧版的 cca（没有 reviewer）没有
    static func offered(_ st: HostStatus?) -> Bool {
        guard let rv = st?.reviewer else { return false }
        return rv != .off || !accounts(st).isEmpty
    }
}

/// 一次的结果：一个小圆点，没评成的是空心的（Mac App 的 ReviewDot）
private struct ReviewDot: View {
    let result: ReviewResult

    var body: some View {
        Group {
            if result == .failed {
                Circle().strokeBorder(.secondary, lineWidth: 1.3)
            } else {
                Circle().fill(Palette.review(result))
            }
        }
        .frame(width: 7, height: 7)
    }
}

/// 一个会话和请过的评审（Mac App 的 ReviewTree）：会话的卡片下面，一个评审一行，从会话往下分出来的线是那个评审账号的颜色；最近在用的那个对话的线
/// 是实的，以前的淡一些
private struct ReviewTree: View {
    let item: ReviewedItem
    /// 几台电脑时写上是哪台的
    let machine: String?
    let now: Double
    let open: Set<String>
    let toggle: (String) -> Void

    private var review: HostReview { item.review }

    private func account(_ id: String?) -> AccountStatus? {
        id.flatMap { i in item.host.accounts.first { $0.id == i } }
    }

    private func talkID(_ i: Int) -> String { item.id + ":" + String(i) }

    /// 最近评过的那个对话
    private var latest: Int? {
        review.by.indices.max { (review.by[$0].rounds.last?.atEpoch ?? 0) < (review.by[$1].rounds.last?.atEpoch ?? 0) }
    }

    var body: some View {
        VStack(alignment: .leading, spacing: 0) {
            sessionCard
            ForEach(Array(review.by.enumerated()), id: \.offset) { i, t in
                let color = account(t.account)?.color.flatMap { Color(hexString: $0) } ?? Color(uiColor: .systemGray)
                talkCard(t, id: talkID(i))
                    .padding(.top, ReviewBranch.gap)
                    .padding(.leading, ReviewBranch.width)
                    .background(alignment: .leading) {
                        ReviewBranch(last: i == review.by.count - 1, color: color.opacity(i == latest ? 1 : 0.4))
                            .frame(width: ReviewBranch.width)
                    }
            }
        }
        .padding(12)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
    }

    private var sessionCard: some View {
        let who = Texts.reviewAccountName(review, accounts: item.host.accounts)
        // 目录里的「/」后面不断行（同 costSessionLine）
        let line = [machine, who, review.dir.map { $0.replacingOccurrences(of: "/", with: "/\u{2060}") }].compactMap { $0 }.joined(separator: " · ")
        let time = "最后评审 " + Texts.costSessionTime(review.atEpoch, now: now)
        return HStack(alignment: .top, spacing: 10) {
            ReviewAvatar(account: account(review.account), size: ReviewBranch.avatar)
            VStack(alignment: .leading, spacing: 3) {
                Text(review.topic ?? Texts.sessionUntitled)
                    .font(.callout.weight(.medium))
                    .foregroundStyle(review.topic == nil ? .secondary : .primary)
                    .lineLimit(2)
                Text(line).font(.caption).foregroundStyle(.secondary).lineLimit(2).truncationMode(.middle)
                Text(time).font(.caption.monospacedDigit()).foregroundStyle(.secondary).lineLimit(1)
            }
            Spacer(minLength: 0)
        }
        .modifier(ReviewCardLook())
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("Claude Code 的会话：" + [review.topic ?? Texts.sessionUntitled, line, time].joined(separator: "，"))
    }

    private func talkCard(_ t: HostReviewTalk, id: String) -> some View {
        let name = Texts.reviewTalkName(t, accounts: item.host.accounts)
        let shown = open.contains(id)
        return Button { toggle(id) } label: {
            HStack(alignment: .top, spacing: 10) {
                ReviewAvatar(account: account(t.account), size: ReviewBranch.avatar)
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 8) {
                        Text(name).font(.callout.weight(.medium)).lineLimit(1).truncationMode(.middle)
                        Spacer(minLength: 4)
                        if let last = t.rounds.last {
                            Text(Texts.pastTime(last.atEpoch, now: now))
                                .font(.caption.monospacedDigit()).foregroundStyle(.secondary).fixedSize()
                        }
                        Image(systemName: "chevron.right")
                            .font(.caption2.weight(.semibold))
                            .foregroundStyle(.tertiary)
                            .rotationEffect(.degrees(shown ? 90 : 0))
                    }
                    Text(Texts.reviewTalkLine(t)).font(.caption).foregroundStyle(.secondary).lineLimit(2)
                    rounds(t)
                    if shown { details(t) }
                }
            }
            .modifier(ReviewCardLook())
            .contentShape(Rectangle())
        }
        .buttonStyle(.plain)
        .disabled(t.rounds.isEmpty)
        .accessibilityElement(children: .ignore)
        .accessibilityLabel("评审：" + Texts.reviewTalkSummary(t, name: name, now: now))
        .accessibilityValue(shown ? t.rounds.reversed().map { Texts.reviewRound($0, now: now) }.joined(separator: "；") : "")
        .accessibilityHint(shown ? "收起最后几次的结果" : "展开最后几次的结果")
    }

    /// 最后几次的结果（先评的在左边）和一共几次：放不下时少画几个圆点
    private func rounds(_ t: HostReviewTalk) -> some View {
        ViewThatFits(in: .horizontal) {
            ForEach([8, 5], id: \.self) { n in
                HStack(spacing: 8) {
                    HStack(spacing: 3) {
                        ForEach(Array(t.rounds.suffix(n).enumerated()), id: \.offset) { _, r in ReviewDot(result: r.result) }
                    }
                    Text(Texts.reviewCount(t.count, found: t.found)).fixedSize()
                }
            }
            Text(Texts.reviewCount(t.count, found: t.found)).lineLimit(1)
        }
        .font(.caption.monospacedDigit())
        .foregroundStyle(.secondary)
    }

    /// 展开以后：最后几次各是什么时候、有几条，新的在上面
    private func details(_ t: HostReviewTalk) -> some View {
        VStack(alignment: .leading, spacing: 4) {
            Divider().padding(.vertical, 2)
            ForEach(Array(t.rounds.reversed().enumerated()), id: \.offset) { _, r in
                HStack(alignment: .firstTextBaseline, spacing: 6) {
                    ReviewDot(result: r.result)
                    Text(Texts.reviewRound(r, now: now)).fixedSize(horizontal: false, vertical: true)
                }
            }
            if t.count > t.rounds.count {
                Text("更早的 \(t.count - t.rounds.count) 次只在电脑上看得到。").foregroundStyle(.secondary)
            }
        }
        .font(.caption.monospacedDigit())
    }
}

/// 导图里的头像：看得到的账号是它自己的，看不到、不在账号列表里了的是一个问号（同会话用量）
private struct ReviewAvatar: View {
    let account: AccountStatus?
    let size: CGFloat

    var body: some View {
        if let account {
            AccountAvatar(account: account, size: size, dot: false)
        } else {
            Image(systemName: "questionmark")
                .font(.system(size: size * 0.46, weight: .semibold))
                .foregroundStyle(.secondary)
                .frame(width: size, height: size)
                .background(Circle().fill(Color.primary.opacity(0.08)))
                .accessibilityHidden(true)
        }
    }
}

/// 导图里一张卡片的样子（Mac App 的 ReviewCard）
private struct ReviewCardLook: ViewModifier {
    func body(content: Content) -> some View {
        let shape = RoundedRectangle(cornerRadius: Radius.medium, style: .continuous)
        content
            .padding(.horizontal, ReviewBranch.inset)
            .padding(.vertical, ReviewBranch.top)
            .frame(maxWidth: .infinity, alignment: .leading)
            .background(shape.fill(Color(uiColor: .systemBackground)))
            .overlay(shape.strokeBorder(Surface.hairline, lineWidth: 0.5))
    }
}

/// 会话到一个评审的那一段线：从上面那张卡片的头像正下方下来，拐个弯指着这个评审的头像；后面还有评审时竖着的那一段接着往下（中性色：它是几条线共用的），
/// 只有最后一条从头到尾是自己的颜色
private struct ReviewBranch: View {
    let last: Bool
    let color: Color

    static let avatar: CGFloat = 26
    /// 卡片里左右、上下的留白
    static let inset: CGFloat = 12
    static let top: CGFloat = 10
    /// 两张卡片之间
    static let gap: CGFloat = 10
    /// 评审的卡片缩进多少；竖线在会话的头像正下方
    static let width: CGFloat = 46
    private static let trunk = inset + avatar / 2
    private static let bend: CGFloat = 10

    var body: some View {
        Canvas { ctx, size in
            let x = Self.trunk, y = Self.gap + Self.top + Self.avatar / 2
            let style = StrokeStyle(lineWidth: 2.5, lineCap: .round)
            if !last {
                var rest = Path()
                rest.move(to: CGPoint(x: x, y: 0))
                rest.addLine(to: CGPoint(x: x, y: size.height))
                ctx.stroke(rest, with: .color(Color(uiColor: .systemGray3)), style: StrokeStyle(lineWidth: 2))
            }
            var p = Path()
            p.move(to: CGPoint(x: x, y: last ? 0 : y - Self.bend))
            p.addLine(to: CGPoint(x: x, y: y - Self.bend))
            p.addQuadCurve(to: CGPoint(x: x + Self.bend, y: y), control: CGPoint(x: x, y: y))
            p.addLine(to: CGPoint(x: size.width, y: y))
            ctx.stroke(p, with: .color(color), style: style)
        }
        .accessibilityHidden(true)
    }
}
