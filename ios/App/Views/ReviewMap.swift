import CcaRemoteKit
import SwiftUI

/// 「会话与评审」页的「评审导图」（各台电脑放上来的 reviews，Review.swift；Mac App 的 ReviewMapContent）：提示卡片下面是「并行评审怎么用」，再下面是
/// 各台电脑现在请谁评审、用什么模型（三种工具的会话各一句；让这台手机远程管理的能就地换），下面一个会话一棵（Claude Code、Codex、Antigravity 的
/// 会话都有）：会话在上面，请过的评审缩进在下面、用线连着（手机窄，Mac 上是左右两栏）。圆点是最后几次的结果；手机上没有鼠标指着看，点评审的卡片
/// 展开，写着各是什么时候、有几条。那台电脑让这台手机续接的，会话的卡片上有「续接」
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
            ReviewGuide(empty: found.items.isEmpty)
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
                    Text(Texts.reviewMapEmpty(on: hosts.contains { $0.host.reviewerOn }, perSession: hosts.contains { $0.host.reviewPerSession }))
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

    /// 圆点各是什么意思：一行，字调大了一行放不下时两个一行，再放不下就一个个换行
    private var legend: some View {
        ViewThatFits(in: .horizontal) {
            HStack(spacing: 12) { legend([.ok, .suspect, .found, .failed]) }.ownWidth()
            VStack(alignment: .leading, spacing: 6) {
                HStack(spacing: 12) { legend([.ok, .suspect]) }
                HStack(spacing: 12) { legend([.found, .failed]) }
            }
            .ownWidth()
            ChipFlow(spacing: 12, lines: 6) { legend([.ok, .suspect, .found, .failed]) }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .accessibilityHidden(true)
    }

    private func legend(_ results: [ReviewResult]) -> some View {
        ForEach(results, id: \.self) { r in
            HStack(spacing: 5) {
                ReviewDot(result: r)
                Text(Texts.reviewResult(r)).lineLimit(1)
            }
        }
    }
}

/// 一台电脑现在请谁评审、用什么模型（named：几台电脑时写上是哪台）：三种工具的会话各选一份的（宿主的 reviewers）一种一句，最后说只评启动时打开了的
/// （旧版的 cca 没有这一句），都没选的只说一句（Mac App 的 ReviewerLine）；让这台手机远程管理的，右边是「更换」（和总览「⋯」里的「并行评审」是同一个菜单）
private struct ReviewerLine: View {
    @Environment(AppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var size
    let peer: Peer
    let host: HostStatus
    let named: Bool

    /// 一种工具的会话一句；旧版的 cca 只有 Claude Code 的会话那一句
    private var lines: [String] {
        guard !host.reviewers.isEmpty else {
            return [Texts.reviewerLine(host.reviewer ?? .off, accounts: host.accounts, knobs: host.reviewerKnobs)]
        }
        guard host.reviewerOn else { return [Texts.reviewerAllOff(perSession: host.reviewPerSession)] }
        return host.reviewers.map { Texts.reviewerLine(for: $0.tool, $0.reviewer, accounts: host.accounts, knobs: $0.knobs) }
            + (host.reviewPerSession ? [Texts.reviewerWhen] : [])
    }

    var body: some View {
        // 字调大以后，「更换」放到几句话的下面
        RoomFor(fixed: 46, text: 230) { tall in
            if tall {
                VStack(alignment: .leading, spacing: 8) {
                    words
                    change(tall: true).padding(.leading, 18 * size.scale(.callout) + 10)
                }
            } else {
                HStack(alignment: .center, spacing: 10) {
                    words
                    Spacer(minLength: 4)
                    change(tall: false)
                }
            }
        }
        .padding(.horizontal, 14)
        .padding(.vertical, 10)
    }

    private var words: some View {
        HStack(alignment: .firstTextBaseline, spacing: 10) {
            Image(systemName: host.reviewerOn ? "checkmark.circle" : "circle.dashed")
                .foregroundStyle(.secondary)
                .frame(width: 18 * size.scale(.callout))
                .accessibilityHidden(true)
            VStack(alignment: .leading, spacing: 2) {
                if named { Text(peer.name).font(.callout.weight(.medium)).oneLine() }
                ForEach(Array(lines.enumerated()), id: \.offset) { _, text in
                    Text(text)
                        .font(named ? .caption : .callout)
                        .foregroundStyle(named ? .secondary : .primary)
                        .fixedSize(horizontal: false, vertical: true)
                }
            }
        }
        .accessibilityElement(children: .combine)
    }

    @ViewBuilder
    private func change(tall: Bool) -> some View {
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
                    Text(busy ? "更换中…" : "更换").oneLine(2)
                }
                .font(.caption.weight(.medium))
            }
            .buttonStyle(.bordered)
            .buttonBorderShape(.capsule)
            .controlSize(.small)
            .fixedSize(horizontal: !tall, vertical: true)
            .accessibilityLabel("更换「\(peer.name)」的评审账号、模型")
        }
    }
}

/// 并行评审请哪个账号、用什么模型（Mac App 设置里的「并行评审」；总览「⋯」的那一项、评审导图顶上的「更换」里都是它）。电脑上的 cca 三种工具的会话
/// 各选一份的（宿主的 reviewers：新版的 cca）一种工具的会话一个子菜单：Claude Code、Codex、Antigravity 的会话，下面一行是现在请的谁（ReviewerOptions）；
/// 旧版的 cca 只有 Claude Code 的会话那一份，照旧直接列在这里
struct ReviewerMenu: View {
    let peer: Peer
    let host: HostStatus

    var body: some View {
        if host.reviewers.isEmpty {
            if let rv = host.reviewer {
                ReviewerOptions(peer: peer, host: host, block: HostToolReviewer(tool: "claude", reviewer: rv, knobs: host.reviewerKnobs))
            }
        } else {
            ForEach(host.reviewers.filter { Self.offered(host, $0) }) { b in
                Menu {
                    ReviewerOptions(peer: peer, host: host, block: b, perTool: true)
                } label: {
                    // 没选的写「不评审」：和点进去的那一项、Mac 设置里的一样（Texts.reviewerOff；「关闭」是旧版 cca 只有一份时的说法）
                    MenuLabel(Texts.reviewerFor(b.tool),
                              note: b.reviewer == .off ? Texts.reviewerOff : Texts.reviewerNow(b.reviewer, accounts: host.accounts, knobs: b.knobs),
                              systemImage: b.reviewer == .off ? "circle.dashed" : "checkmark.circle")
                }
            }
        }
    }

    /// 能请谁评审 tool 的会话：这台手机看得到的另外两种工具的账号（Claude Code 的会话是 ChatGPT、Gemini 账号……），照那台电脑上的先后
    static func accounts(_ st: HostStatus?, reviewing tool: String = "claude") -> [AccountStatus] {
        let can = HostReviewer.tools(reviewing: tool)
        return (st?.accounts ?? []).filter { can.contains($0.tool) }
    }

    /// 给不给这一份：开着的总能关掉；关着、一个能请的账号都没有的不给
    static func offered(_ st: HostStatus, _ b: HostToolReviewer) -> Bool {
        b.reviewer != .off || !accounts(st, reviewing: b.tool).isEmpty
    }

    /// 给不给这一项：有一份给的（HostStatus.reviewerBlocks）；旧版的 cca（没有 reviewer）没有
    static func offered(_ st: HostStatus?) -> Bool {
        guard let st else { return false }
        return st.reviewerBlocks.contains { offered(st, $0) }
    }
}

/// 一种工具的会话（block.tool）请哪个账号、用什么模型：这台手机看得到的另外两种工具的账号，选了就请电脑换（cca [codex|agy] reviewer，MANAGE 的
/// reviewer 带 `t`）；评审账号看得到、那台电脑给了能选哪些时，再有模型、思考强度、快速模式（Antigravity 没有快速模式，第三方 API 账号不知道有哪些
/// 模型）。选的是默认的那一项时请它改回默认：以后 cca 换了默认的跟着换。perTool：三种工具各一份时（关掉那一项叫「不评审」）
struct ReviewerOptions: View {
    @Environment(AppModel.self) private var model
    let peer: Peer
    let host: HostStatus
    let block: HostToolReviewer
    var perTool = false

    var body: some View {
        let rv = block.reviewer, tool = block.tool
        let other = Texts.reviewerOther(rv)
        let now = other == nil ? rv.accountID : ""
        // 每一项直接放在这一段里、自己打勾：放一个 .inline 的 Picker，它在菜单里自己又是一段，外面这一段只套着它时标题（那句说明）就不画了
        Section(Texts.reviewerNote(tool, perSession: host.reviewPerSession)) {
            choice(perTool ? Texts.reviewerOff : "关闭", id: nil, now: now)
            ForEach(ReviewerMenu.accounts(host, reviewing: tool)) { a in choice(Texts.reviewerChoice(a), id: a.id, now: now) }
            if let other { choice(other, id: "", now: now) }
        }
        if let id = rv.accountID, let k = block.knobs {
            Section { knobs(k, account: id) }
        }
    }

    /// 请谁评审的一项：现在请的（now）打着勾，再点它不算；id 是 "" 的（现在请的、这台手机看不到的那个账号）只写出来
    private func choice(_ title: String, id: String?, now: String?) -> some View {
        Toggle(title, isOn: Binding(get: { id == now }, set: { on in
            if on, id != "" { model.manage(.reviewer(account: id, tool: block.tool), on: peer) }
        }))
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

    private func set(_ knob: ReviewerKnob, _ account: String) { model.manage(.reviewerKnob(account: account, knob, tool: block.tool), on: peer) }
}

/// 导图顶上的「并行评审怎么用」（Mac App 的 ReviewGuide）：点标题展开、收起（记着：AppModel.reviewGuideOpen；没点过的，还没有评过的会话时展开着，
/// 有了就收起）。几步和 Mac、Android 上的一字不差，最后一句说在哪选（手机上的说法）。字能选中拷贝（终端里的命令）；不画框、不上色
private struct ReviewGuide: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motion) private var motion
    /// 还没有评过的会话（没点过时照它展开）
    let empty: Bool

    var body: some View {
        let open = model.reviewGuideOpen ?? empty
        VStack(alignment: .leading, spacing: 10) {
            Button {
                withAnimation(motion(.snappy(duration: 0.2))) { model.reviewGuideOpen = !open }
            } label: {
                HStack(spacing: 6) {
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .cappedSize()
                        .rotationEffect(.degrees(open ? 90 : 0))
                        .frame(minWidth: 12)
                    Text(Texts.reviewGuideTitle).font(.callout.weight(.semibold)).foregroundStyle(.primary)
                    Spacer(minLength: 0)
                }
                .contentShape(Rectangle())
            }
            .buttonStyle(.plain)
            .accessibilityValue(open ? "已展开" : "已收起")
            .accessibilityHint(open ? "收起这几句说明" : "展开这几句说明")
            if open {
                VStack(alignment: .leading, spacing: 6) {
                    ForEach(Array(Texts.reviewGuideSteps.enumerated()), id: \.offset) { i, step in
                        HStack(alignment: .firstTextBaseline, spacing: 6) {
                            Text("\(i + 1).").monospacedDigit().foregroundStyle(.secondary).frame(minWidth: 16, alignment: .trailing)
                            Text(step).fixedSize(horizontal: false, vertical: true)
                        }
                    }
                    Text(Texts.reviewGuideWhere)
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                        .padding(.leading, 22)
                        .padding(.top, 2)
                }
                .font(.callout)
                .textSelection(.enabled)
                .padding(.leading, 18)
            }
        }
        .frame(maxWidth: .infinity, alignment: .leading)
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
    @Environment(AppModel.self) private var model
    @Environment(\.dynamicTypeSize) private var size
    let item: ReviewedItem
    /// 几台电脑时写上是哪台的
    let machine: String?
    let now: Double
    let open: Set<String>
    let toggle: (String) -> Void

    private var review: HostReview { item.review }

    /// 那种工具的账号里找（被评审的会话、评审各是各的工具）
    private func account(_ tool: String, _ id: String?) -> AccountStatus? {
        id.flatMap { i in item.host.accounts.first { $0.id == i && $0.tool == tool } }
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
                let color = account(t.tool, t.account)?.color.flatMap { Color(hexString: $0) } ?? Color(uiColor: .systemGray)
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
        // 先写是哪个程序（三种工具的会话都有）
        let dir = review.dir.map { Texts.wholeDir($0, huge: size >= .accessibility3) }
        let line = [machine, Texts.reviewSessionLine(review, who: who, path: dir)].compactMap { $0 }.joined(separator: " · ")
        let time = "最后评审 " + Texts.costSessionTime(review.atEpoch, now: now)
        let words = HStack(alignment: .top, spacing: 10) {
            ReviewAvatar(account: account(review.tool, review.account), size: ReviewBranch.avatar)
            VStack(alignment: .leading, spacing: 3) {
                Text(review.topic ?? Texts.sessionUntitled)
                    .font(.callout.weight(.medium))
                    .foregroundStyle(review.topic == nil ? .secondary : .primary)
                    .twoLines()
                Text(line).font(.caption).foregroundStyle(.secondary).twoLines().truncationMode(.middle)
                Text(time).font(.caption.monospacedDigit()).foregroundStyle(.secondary).oneLine()
            }
            Spacer(minLength: 0)
        }
        .accessibilityElement(children: .ignore)
        .accessibilityLabel(Texts.reviewerFor(review.tool) + "：" + [review.topic ?? Texts.sessionUntitled, line, time].joined(separator: "，"))
        let past = review.resume.map { PastSession(peer: item.peer, tool: review.tool, resume: $0, topic: review.topic, dir: review.dir) }
        // 字调大以后，「续接」放到下面
        return RoomFor(fixed: 56, text: past == nil ? 0 : 200) { tall in
            if tall {
                VStack(alignment: .leading, spacing: 8) {
                    words
                    if let past { resumeMenu(past, tall: true).padding(.leading, ReviewBranch.avatar + 10) }
                }
            } else {
                HStack(alignment: .center, spacing: 10) {
                    words
                    if let past { resumeMenu(past, tall: false) }
                }
            }
        }
        .modifier(ReviewCardLook())
    }

    /// 卡片右边的「续接」：一个菜单，用原来的账号、换一个、带并行评审（用量里展开的那两个按钮合成一个，卡片上放不下两个）
    private func resumeMenu(_ past: PastSession, tall: Bool) -> some View {
        let mine = model.resumeAccount(past)
        let working = model.resuming[past.peer.pid] == past.resume.id
        return Menu {
            if let note = SessionResumeItems.note(model, past, mine: mine) { Text(note) }
            SessionResumeItems(past: past, mine: mine, whole: true).disabled(!SessionResumeItems.ready(model, past))
        } label: {
            HStack(spacing: 4) {
                if working { ProgressView().controlSize(.mini) } else { Image(systemName: "terminal") }
                Text(working ? Texts.resuming : Texts.resume).oneLine(2)
            }
            .font(.caption.weight(.medium))
        }
        .buttonStyle(.bordered)
        .buttonBorderShape(.capsule)
        .controlSize(.small)
        .fixedSize(horizontal: !tall, vertical: true)
        .accessibilityLabel("续接「\(review.topic ?? Texts.sessionUntitled)」")
    }

    private func talkCard(_ t: HostReviewTalk, id: String) -> some View {
        let name = Texts.reviewTalkName(t, accounts: item.host.accounts)
        let shown = open.contains(id)
        let last = t.rounds.last.map {
            Text(Texts.pastTime($0.atEpoch, now: now)).font(.caption.monospacedDigit()).foregroundStyle(.secondary)
        }
        return Button { toggle(id) } label: {
            HStack(alignment: .top, spacing: 10) {
                ReviewAvatar(account: account(t.tool, t.account), size: ReviewBranch.avatar)
                VStack(alignment: .leading, spacing: 4) {
                    // 字调大以后，最后一次是什么时候写到名字下面
                    RoomFor(fixed: 28, text: 155) { tall in
                        HStack(spacing: tall ? 4 : 8) {
                            VStack(alignment: .leading, spacing: 4) {
                                Text(name).font(.callout.weight(.medium)).oneLine().truncationMode(.middle)
                                if tall { last.fixedSize(horizontal: false, vertical: true) }
                            }
                            Spacer(minLength: tall ? 0 : 4)
                            if !tall { last.fixedSize() }
                            Image(systemName: "chevron.right")
                                .font(.caption2.weight(.semibold))
                                .foregroundStyle(.tertiary)
                                .cappedSize()
                                .rotationEffect(.degrees(shown ? 90 : 0))
                        }
                    }
                    Text(Texts.reviewTalkLine(t)).font(.caption).foregroundStyle(.secondary).twoLines()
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
            Text(Texts.reviewCount(t.count, found: t.found)).oneLine()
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
