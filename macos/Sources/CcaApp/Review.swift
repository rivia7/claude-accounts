import AppKit
import SwiftUI

// 并行评审（docs/dev/review.md）在界面里的几处：设置里「并行评审」那一节（ReviewerSection；导图顶上的「评审设置…」弹出来的也是它），启动会话的弹层里的开关（ReviewToggle），
// 「会话与评审」页的「评审导图」（ReviewMapContent，页面本身在 CostSessions.swift；顶上是「并行评审怎么用」ReviewGuide），
// 「远程会话」页里 Codex、Antigravity 的会话等着定的意见（RemoteSessionsPage.swift 的 RemoteReviewStrip）。

/// 请哪个账号评审、用什么模型（state 的 `config.reviewers`，PROTOCOL 2.2）：一种工具的会话一份（显示着的工具，照总览的先后），选另外两种工具的
/// 账号或者「不评审」，各自的模型、思考强度、快速模式；一份一块，最下面一段说明。旧版 cca（没有 `config.reviewers`）只有 Claude Code 的会话那一份
/// （`config.reviewer`），照原来的一块；没有 `choices` 时只能选账号
struct ReviewerSection: View {
    @Environment(AppModel.self) private var model

    var body: some View {
        let tools = model.reviewedTools
        if model.reviewersPerTool {
            ForEach(Array(tools.enumerated()), id: \.element) { i, t in
                Section {
                    block(t, label: Texts.reviewerFor(t), off: Texts.reviewerOff)
                    if model.reviewerAccounts(for: t).isEmpty && model.reviewerChoice(t) == .off { caption(Texts.reviewerNeedsAccount(t)) }
                    if i == tools.count - 1 { caption(Texts.reviewerCaption(perSession: model.reviewPerSession)) }
                } header: {
                    if i == 0 { Text("并行评审") }
                }
            }
        } else if tools.contains(.claude) {
            Section {
                block(.claude, label: "评审账号", off: "关闭")
                caption(model.reviewerAccounts(for: .claude).isEmpty && model.reviewerChoice(.claude) == .off
                        ? Texts.reviewerNeedsAccountClaude : Texts.reviewerCaptionClaude)
            } header: {
                Text("并行评审")
            }
        }
    }

    /// 评一种工具的会话的那一份：请哪个账号、模型这几项
    @ViewBuilder
    private func block(_ t: ToolID, label: String, off: String) -> some View {
        if let picked = model.reviewer(t) {
            let accounts = model.reviewerAccounts(for: t)
            let choice = model.reviewerChoice(t)
            let busy = model.reviewerPending[t] != nil || model.reviewerKnobPending[t] != nil
            Picker(label, selection: Binding(get: { model.reviewerChoice(t) }, set: { model.setReviewer(t, $0) })) {
                Text(off).tag(ReviewerChoice.off)
                ForEach(accounts.filter { $0.accountID != nil }) { a in
                    Text(Texts.reviewerChoice(a)).tag(ReviewerChoice.account(a.tool, id: a.accountID ?? ""))
                }
                // 选着的账号不在上面这些里（删掉了、那种工具没启用）：也要有一项，不然选择栏是空的
                if case .account(let rt, let id) = choice, !accounts.contains(where: { $0.tool == rt && $0.accountID == id }) {
                    Text(picked.key == nil ? Texts.reviewerGone(rt) : "\(Texts.product(rt)) · \(picked.name ?? id)").tag(choice)
                }
            }
            .disabled(busy)
            // 正在换账号时先不给：换好以后的模型、档位是那个账号的
            if model.reviewerPending[t] == nil, let choices = picked.choices, let now = model.reviewerKnobs(t) {
                knobs(t, picked, choices, now).disabled(busy)
            }
        }
    }

    private func caption(_ text: String) -> some View {
        Text(text)
            .font(.caption)
            .foregroundStyle(.secondary)
            .fixedSize(horizontal: false, vertical: true)
    }

    /// 模型、思考强度、快速模式。第三方 API 账号不知道有哪些模型：没另外设过（在终端里设）就不给「模型」
    @ViewBuilder
    private func knobs(_ t: ToolID, _ r: ReviewerSetting, _ choices: RemoteTemplateChoices, _ now: ReviewerKnobs) -> some View {
        if !r.models.isEmpty {
            Picker("模型", selection: Binding(get: { now.model }, set: { model.setReviewerKnob(t, .model($0 == r.usual.model ? nil : $0)) })) {
                options(r.models, usual: r.usual.model)
            }
        }
        Picker("思考强度", selection: Binding(get: { now.effort }, set: { model.setReviewerKnob(t, .effort($0 == r.usual.effort ? nil : $0)) })) {
            options(choices.efforts, usual: r.usual.effort)
        }
        if choices.fast {
            Picker("快速模式", selection: Binding(get: { now.fast }, set: { model.setReviewerKnob(t, .fast($0 == r.usual.fast ? nil : $0)) })) {
                Text(Texts.reviewerFast(true, usual: r.usual.fast)).tag(true)
                Text(Texts.reviewerFast(false, usual: r.usual.fast)).tag(false)
            }
        }
    }

    @ViewBuilder
    private func options(_ values: [String], usual: String?) -> some View {
        if usual == nil { Text(Texts.reviewerOption(nil, usual: nil)).tag(String?.none) }
        ForEach(values, id: \.self) { v in Text(Texts.reviewerOption(v, usual: usual)).tag(Optional(v)) }
    }
}

/// 启动会话的弹层里的「并行评审」（「开协作」、在别的机器上「新建会话」）：这个会话每做完一轮（做很久的一轮中途也看）请选好的账号看一遍（`--review`），默认关着、不记；下面一句说
/// 由谁评审、对话会发给它。选好了由谁评审的才放
struct ReviewToggle: View {
    let on: Binding<Bool>
    let note: String

    var body: some View {
        VStack(alignment: .leading, spacing: 5) {
            Toggle(Texts.reviewLaunch, isOn: on)
                .toggleStyle(.checkbox)
            Text(note).font(.caption).foregroundStyle(.secondary).fixedSize(horizontal: false, vertical: true)
        }
        .frame(maxWidth: .infinity, alignment: .leading)
    }
}

// MARK: - 评审导图

/// 「会话与评审」页的「评审导图」（cca 给的 `reviews`，PROTOCOL 2.2）：顶上是「并行评审怎么用」，现在请谁评审，评过的会话（三种工具的）各请过谁、
/// 最后几次怎样。「这张图怎么看」的提示卡片有评过的会话才有（说的是那些卡片）
struct ReviewMapContent: View {
    @Environment(AppModel.self) private var model
    let now: Double
    /// 列出全部
    let all: Binding<Bool>
    /// 点了一个会话（CostSession.id）：到「用量」里看它
    let reveal: (String) -> Void
    /// 先列几个
    static let initial = 12

    var body: some View {
        let sessions = model.state?.reviews ?? []
        let shown = all.wrappedValue ? sessions : Array(sessions.prefix(Self.initial))
        VStack(alignment: .leading, spacing: 18) {
            ReviewGuide()
            if !sessions.isEmpty {
                TipCard(id: .reviewMap, title: "这张图怎么看", message: Texts.reviewMapTip)
            }
            VStack(alignment: .leading, spacing: 12) {
                ReviewerLine()
                if sessions.isEmpty {
                    Text(Texts.reviewMapEmpty(on: model.reviewerOn, perSession: model.reviewPerSession))
                        .foregroundStyle(.secondary)
                        .fixedSize(horizontal: false, vertical: true)
                } else {
                    legend
                    ForEach(shown) { s in
                        ReviewTree(review: s, now: now, listed: model.listedSessions, reveal: reveal)
                            .id(Self.anchor(s.id))
                    }
                }
            }
            if sessions.count > Self.initial {
                Button(all.wrappedValue ? "收起" : "显示全部 \(sessions.count) 个会话") { all.wrappedValue.toggle() }
                    .buttonStyle(.link)
                    .font(.callout)
            }
        }
    }

    /// 滚过去认的：这个会话（ReviewedSession.id）的那一棵
    static func anchor(_ id: String) -> String { "review:" + id }

    private var legend: some View {
        HStack(spacing: 14) {
            ForEach([ReviewResult.ok, .suspect, .found, .failed], id: \.self) { r in
                HStack(spacing: 5) {
                    ReviewDot(result: r)
                    Text(Texts.reviewResult(r))
                }
            }
        }
        .font(.caption)
        .foregroundStyle(.secondary)
        .accessibilityHidden(true)
    }
}

/// 导图顶上那一行：现在请谁、用什么模型（一种工具的会话一句，最后说只评启动时打开了的；都没选的只说一句）；「评审设置…」就地改（和设置窗口里的是同一节）
private struct ReviewerLine: View {
    @Environment(AppModel.self) private var model
    private let open = State<Bool>(initialValue: false)

    private var lines: [String] {
        let tools = model.reviewedTools
        if !model.reviewersPerTool {
            return tools.contains(.claude) ? model.reviewer(.claude).map { [Texts.reviewerNow($0, knobs: model.reviewerKnobs(.claude) ?? $0.knobs)] } ?? [] : []
        }
        guard model.reviewerOn else { return tools.isEmpty ? [] : [Texts.reviewerAllOff(perSession: model.reviewPerSession)] }
        return tools.compactMap { t in model.reviewer(t).map { Texts.reviewerNow(for: t, $0, knobs: model.reviewerKnobs(t) ?? $0.knobs) } }
            + (model.reviewPerSession ? [Texts.reviewerWhen] : [])
    }

    var body: some View {
        let lines = lines
        if !lines.isEmpty {
            InfoRow(Text(lines.joined(separator: "\n")), systemImage: model.reviewerOn ? "checkmark.circle" : "circle.dashed") {
                RowAction("评审设置…", systemImage: "slider.horizontal.3") { open.wrappedValue = true }
                    .popover(isPresented: Binding(get: { open.wrappedValue }, set: { open.wrappedValue = $0 }), arrowEdge: .bottom) {
                        Form { ReviewerSection() }
                            .formStyle(.grouped)
                            .frame(width: 440)
                            .fixedSize(horizontal: false, vertical: true)
                    }
            }
        }
    }
}

/// 导图顶上的「并行评审怎么用」：点标题展开、收起（记在设置里；没点过的，还没有评过的会话时展开着，有了就收起）。几步和 iPhone、Android 上的一字不差，
/// 最后一句说在哪选（只有 Mac 上有）。字能选中复制（终端里的命令）。不画框、不上色：和下面的那一行一样是页面上的字
private struct ReviewGuide: View {
    @Environment(AppModel.self) private var model
    @Environment(\.motionAllowed) private var motion

    var body: some View {
        let open = model.reviewGuideShown
        VStack(alignment: .leading, spacing: 10) {
            Button { withMotion(motion) { model.toggleReviewGuide() } } label: {
                HStack(spacing: 6) {
                    Image(systemName: "chevron.right")
                        .font(.caption.weight(.semibold))
                        .foregroundStyle(.secondary)
                        .rotationEffect(.degrees(open ? 90 : 0))
                        .frame(width: 12)
                    Text(Texts.reviewGuideTitle).font(.callout.weight(.semibold))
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

/// 一次的结果：一个小圆点，没评成的是空心的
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

/// 一个会话和请过的评审：左边是被评审的会话（三种工具的都有，第二行先写是哪个程序），从它分出几条线（那个评审账号的颜色，和分流图一样），各连着评审的一个对话。
/// 最近在用的那个对话的线是实的，以前的淡一些
private struct ReviewTree: View {
    @Environment(AppModel.self) private var model
    let review: ReviewedSession
    let now: Double
    let listed: Set<String>
    let reveal: (String) -> Void

    private static let sessionHeight: CGFloat = 88
    private static let talkHeight: CGFloat = 72
    private static let gap: CGFloat = 10
    /// 会话卡片上「续接」占的宽（卡片里的字让开它）
    private static let resumeWidth: CGFloat = 58

    private func talkY(_ i: Int, _ height: CGFloat) -> CGFloat {
        let n = CGFloat(review.by.count)
        let stack = n * Self.talkHeight + (n - 1) * Self.gap
        return (height - stack) / 2 + CGFloat(i) * (Self.talkHeight + Self.gap) + Self.talkHeight / 2
    }

    var body: some View {
        let n = CGFloat(review.by.count)
        let height = max(Self.sessionHeight, n * Self.talkHeight + (n - 1) * Self.gap)
        GeometryReader { g in
            let left = max(g.size.width * 0.38, 190)
            let wire = min(max(g.size.width * 0.12, 40), 140)
            let right = max(g.size.width - left - wire, 0)
            ZStack(alignment: .topLeading) {
                wires(height).frame(width: wire, height: height).offset(x: left)
                sessionCard
                    .frame(width: left, height: Self.sessionHeight)
                    .position(x: left / 2, y: height / 2)
                ForEach(Array(review.by.enumerated()), id: \.offset) { i, t in
                    talkCard(t)
                        .frame(width: right, height: Self.talkHeight)
                        .position(x: left + wire + right / 2, y: talkY(i, height))
                }
            }
        }
        .frame(height: height)
        .padding(14)
        .background(RoundedRectangle(cornerRadius: Radius.tile, style: .continuous).fill(Surface.tile))
    }

    private func account(_ tool: ToolID, _ key: String?) -> Account? {
        key.flatMap { model.state?.account(AccountRef(tool: tool, key: $0)) }
    }

    /// 最近评过的那个对话
    private var latest: Int? {
        review.by.indices.max { (review.by[$0].rounds.last?.atEpoch ?? 0) < (review.by[$1].rounds.last?.atEpoch ?? 0) }
    }

    private func wires(_ height: CGFloat) -> some View {
        Canvas { ctx, size in
            for (i, t) in review.by.enumerated() {
                let a = CGPoint(x: 0, y: height / 2), b = CGPoint(x: size.width, y: talkY(i, height))
                var p = Path()
                p.move(to: a)
                let dx = size.width * 0.5
                p.addCurve(to: b, control1: CGPoint(x: a.x + dx, y: a.y), control2: CGPoint(x: b.x - dx, y: b.y))
                let color = account(t.tool, t.account)?.lineColor ?? .gray
                ctx.stroke(p, with: .color(color.opacity(i == latest ? 1 : 0.4)), style: StrokeStyle(lineWidth: 2.5, lineCap: .round))
            }
        }
        .accessibilityHidden(true)
    }

    private var sessionCard: some View {
        let a = account(review.tool, review.account)
        let who = a?.displayName ?? review.name ?? "无法识别账号"
        let line = Texts.reviewSessionLine(review, who: who, path: review.cwd.map(model.displayPath))
        let at = Texts.costSessionTime(review.atEpoch, now: now), time = "最后评审 " + at
        let again = SessionResumeMenu.offered(model, review.tool, review.resume)
        return ReviewCard(id: review.id, session: review.session, cwd: review.cwd, resume: review.resume.map { (review.tool, $0) }, listed: listed, reveal: reveal) {
            HStack(alignment: .top, spacing: 10) {
                BadgeAvatar(badge: a?.badge, isAPI: a?.isAPI ?? false, size: 26)
                VStack(alignment: .leading, spacing: 3) {
                    Text(review.topic ?? Texts.sessionUntitled)
                        .font(.callout.weight(.medium))
                        .foregroundStyle(review.topic == nil ? .secondary : .primary)
                        .lineLimit(2)
                        .multilineTextAlignment(.leading)
                    Text(line).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                    // 右边给「续接」留着地方：窗口窄时先不写「最后评审」
                    ViewThatFits(in: .horizontal) {
                        Text(time).fixedSize()
                        Text(at).lineLimit(1)
                    }
                    .font(.caption.monospacedDigit()).foregroundStyle(.secondary)
                    .padding(.trailing, again ? Self.resumeWidth : 0)
                }
            }
        }
        .help(review.topic ?? Texts.sessionUntitled)
        .accessibilityLabel(Texts.reviewerFor(review.tool) + "：" + [review.topic ?? Texts.sessionUntitled, line, time].joined(separator: "，"))
        // 叠在卡片上面：卡片自己是一个按钮（查看用量），里面放不了第二个
        .overlay(alignment: .bottomTrailing) {
            if again, let r = review.resume {
                SessionResumeMenu(tool: review.tool, session: review.session, resume: r).padding(.trailing, 8).padding(.bottom, 7)
            }
        }
    }

    private func talkCard(_ t: ReviewTalk) -> some View {
        let a = account(t.tool, t.account)
        let name = a?.displayName ?? t.name ?? "无法识别账号"
        return ReviewCard(id: t.sessionID, session: t.session, cwd: nil, listed: listed, reveal: reveal) {
            HStack(alignment: .top, spacing: 10) {
                BadgeAvatar(badge: a?.badge, isAPI: a?.isAPI ?? false, size: 24)
                VStack(alignment: .leading, spacing: 4) {
                    HStack(spacing: 8) {
                        Text(name).font(.callout.weight(.medium)).lineLimit(1).truncationMode(.middle)
                        Spacer(minLength: 4)
                        if let last = t.rounds.last {
                            Text(Texts.costSessionTime(last.atEpoch, now: now))
                                .font(.caption.monospacedDigit()).foregroundStyle(.secondary).fixedSize()
                        }
                    }
                    Text(Texts.reviewTalkLine(t)).font(.caption).foregroundStyle(.secondary).lineLimit(1).truncationMode(.middle)
                    rounds(t)
                }
            }
        }
        .accessibilityLabel("评审：" + Texts.reviewTalkSummary(t, name: name, now: now))
    }

    /// 最后几次的结果（先评的在左边）和一共几次：放不下时少画几个圆点
    private func rounds(_ t: ReviewTalk) -> some View {
        ViewThatFits(in: .horizontal) {
            ForEach([20, 12, 6], id: \.self) { n in
                HStack(spacing: 8) {
                    HStack(spacing: 3) {
                        ForEach(Array(t.rounds.suffix(n).enumerated()), id: \.offset) { _, r in
                            ReviewDot(result: r.result).help(Texts.reviewRound(r, now: now))
                        }
                    }
                    Text(Texts.reviewCount(t.count, found: t.found)).fixedSize()
                }
            }
            Text(Texts.reviewCount(t.count, found: t.found)).lineLimit(1)
        }
        .font(.caption.monospacedDigit())
        .foregroundStyle(.secondary)
    }
}

/// 导图里的一张卡片（和分流图的节点一个样子）。在「用量」里列着的点了过去看；右键能续接这个会话（和卡片右下角的「续接」一样；评审自己的对话不能）、复制会话的编号
private struct ReviewCard<Content: View>: View {
    @Environment(AppModel.self) private var model
    /// CostSession.id；没开成对话的是 nil
    let id: String?
    let session: String?
    let cwd: String?
    /// 哪种工具的会话、怎么续接；续接不了的是 nil
    var resume: (ToolID, SessionResume)?
    let listed: Set<String>
    let reveal: (String) -> Void
    @ViewBuilder let content: () -> Content
    private let hovering = State(initialValue: false)

    var body: some View {
        let target = id.flatMap { listed.contains($0) ? $0 : nil }
        Group {
            if let target {
                Button { reveal(target) } label: { card(hover: hovering.wrappedValue) }
                    .buttonStyle(.plain)
                    .onHover { hovering.wrappedValue = $0 }
                    .accessibilityHint("查看这个会话的用量")
            } else {
                card(hover: false).accessibilityElement(children: .ignore)
            }
        }
        .contextMenu {
            if let session, let (tool, r) = resume, model.resumeAvailable {
                SessionResumeItems(tool: tool, session: session, resume: r, whole: true)
                Divider()
            }
            if let target { Button("查看用量") { reveal(target) } }
            if let session { Button("复制会话 ID") { model.copy(session) } }
            if let cwd, FileManager.default.fileExists(atPath: cwd) {
                Button("在访达中显示") { NSWorkspace.shared.activateFileViewerSelecting([URL(fileURLWithPath: cwd)]) }
            }
        }
    }

    private func card(hover: Bool) -> some View {
        let shape = RoundedRectangle(cornerRadius: Radius.medium, style: .continuous)
        return content()
            .padding(.horizontal, 12)
            .padding(.vertical, 9)
            .frame(maxWidth: .infinity, maxHeight: .infinity, alignment: .leading)
            .background(shape.fill(.background))
            .overlay(shape.fill(.primary.opacity(hover ? 0.05 : 0)))
            .overlay(shape.strokeBorder(Surface.hairline, lineWidth: 0.5))
            .contentShape(Rectangle())
    }
}
