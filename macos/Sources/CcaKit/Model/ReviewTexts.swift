import Foundation

// 并行评审的字：设置里的「并行评审」、「会话与评审」页的「评审导图」。iPhone、Android 上同名的几个一字不差。
// 一次评审的几句和终端里的 `cca reviewer log` 一样的说法（cli/src/cmd/review/log.rs）。

extension Texts {
    // MARK: 设置、导图顶上那一行

    /// 「并行评审」的选项（`config.reviewer`）：哪种账号、叫什么；没登录的注明（选了也评不了）
    static func reviewerChoice(_ a: Account) -> String {
        "\(product(a.tool)) · \(a.displayName)" + (a.login == .loggedOut ? "（未登录）" : "")
    }

    /// 选着的账号不在账号列表里了（删掉了）
    static func reviewerGone(_ tool: ToolID) -> String { "\(product(tool)) 的账号（已不在列表中）" }

    static let reviewerCaption = "Claude Code 的会话每做完一轮，就请这个 ChatGPT 或 Gemini 账号把这一轮看一遍。它在项目的副本里查代码、跑命令和测试，不联网，改不了你的项目；查资料可以看网页。有问题的在会话里说出来，在输入框上面选交不交给 Claude（没选的，发下一句话时问一句）；在会话里输入 /reviewer 可以接着问它。每一轮的对话会发给这个账号的服务商，用这个账号的额度。选了以后新启动的会话才有；换账号、换模型、关闭对开着的会话也生效。"
    static let reviewerNeedsAccount = "Claude Code 的会话每做完一轮，可以请一个 ChatGPT 或 Gemini 账号把这一轮看一遍。先添加一个 ChatGPT 或 Gemini 账号。"

    /// 「模型」「思考强度」的选项：默认的注明；nil 是没另外设（第三方 API 账号）
    static func reviewerOption(_ value: String?, usual: String?) -> String {
        (value ?? "照账号自己的设置") + (value == usual ? "（默认）" : "")
    }

    static func reviewerFast(_ on: Bool, usual: Bool) -> String { (on ? "开" : "关") + (on == usual ? "（默认）" : "") }

    /// 「gpt-6.3-astra · xhigh · Fast」
    static func reviewerKnobs(model: String?, effort: String?, fast: Bool) -> String {
        [model, effort, fast ? "Fast" : nil].compactMap { $0 }.joined(separator: " · ")
    }

    /// 评审导图顶上那一行：现在请谁、用什么模型
    static func reviewerNow(_ r: ReviewerSetting, knobs k: ReviewerKnobs) -> String {
        guard let t = r.tool, r.choice != .off else { return "并行评审关着：新启动的会话不会评审。" }
        guard let name = r.name else { return "现在请的是 \(product(t)) 的账号，已不在列表中：换一个，或者关掉。" }
        let used = reviewerKnobs(model: k.model ?? "账号自己的模型", effort: k.effort, fast: k.fast)
        return "现在请 \(product(t)) · \(name) 评审" + (r.choices == nil ? "。" : "，用 \(used)。")
    }

    // MARK: 评审导图（reviews）

    static let sessionsViewUsage = "用量"
    static let sessionsViewMap = "评审导图"

    static let reviewMapSubtitle = "这台 Mac 上近 30 天评审过的 Claude Code 会话，最后评审的在前；记录只在这台 Mac 上，没有对话和意见的内容。"

    static let reviewMapTip = "左边是 Claude Code 的会话，连着的是请过的评审：每张卡片是评审的一个对话，换了账号、对话太长时会另起一个。"
        + "圆点是最后几次的结果，鼠标指着能看到时间和几条。点击卡片查看那个会话的用量。"

    /// 一个评过的会话都没有时
    static func reviewMapEmpty(on: Bool) -> String {
        on ? "还没有评审过的会话：新启动的 Claude Code 会话每做完一轮，结果显示在这里。"
            : "还没有评审过的会话。打开并行评审以后，新启动的 Claude Code 会话每做完一轮就请选定的 ChatGPT 或 Gemini 账号看一遍，结果显示在这里。"
    }

    /// 没有内容简介的会话
    static let sessionUntitled = "（没有标题）"

    /// 圆点的图例、最后一次怎样
    static func reviewResult(_ r: ReviewResult) -> String {
        switch r {
        case .ok: return "没问题"
        case .found: return "有问题"
        case .suspect: return "有待核实的"
        case .failed: return "没评成"
        default: return r.rawValue
        }
    }

    /// 一次的结果：「有问题（2 条，另有 1 条待核实）」
    static func reviewOutcome(_ r: ReviewRound) -> String {
        switch r.result {
        case .found where r.suspects > 0: return "有问题（\(r.confirmed) 条，另有 \(r.suspects) 条待核实）"
        case .found: return "有问题（\(r.confirmed) 条）"
        case .suspect: return "没有确凿的问题，\(r.suspects) 条待核实"
        default: return reviewResult(r.result)
        }
    }

    /// 圆点的说明：「16:58 有问题（2 条），用时 1 分 12 秒」
    static func reviewRound(_ r: ReviewRound, now: Double, calendar: Calendar = .current) -> String {
        let s = Int(r.secs.rounded())
        let took = s <= 0 ? "" : "，用时 " + (s < 60 ? "\(s) 秒" : s % 60 == 0 ? "\(s / 60) 分钟" : "\(s / 60) 分 \(s % 60) 秒")
        return costSessionTime(r.atEpoch, now: now, calendar: calendar) + " " + reviewOutcome(r) + took
    }

    /// 「评了 6 次，2 次有问题」
    static func reviewCount(_ count: Int, found: Int) -> String {
        "评了 \(count) 次" + (found > 0 ? "，\(found) 次有问题" : "")
    }

    /// 评审卡片的第二行：「ChatGPT · gpt-6.3-astra · xhigh · Fast」
    static func reviewTalkLine(_ t: ReviewTalk) -> String {
        [product(t.tool), reviewerKnobs(model: t.model, effort: t.effort, fast: t.fast)].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// 读屏念的一张评审卡片
    static func reviewTalkSummary(_ t: ReviewTalk, name: String, now: Double, calendar: Calendar = .current) -> String {
        [name, reviewTalkLine(t), reviewCount(t.count, found: t.found), t.rounds.last.map { "最后一次 " + reviewRound($0, now: now, calendar: calendar) }]
            .compactMap { $0 }.joined(separator: "，")
    }

    /// 会话用量里评审过的会话名字后面的小标记：「评审 6 次」；圆点是最后一次的结果
    static func reviewedMark(_ r: CostSessionReviewed) -> String { "评审 \(r.count) 次" }

    /// 小标记的说明
    static func reviewedHelp(_ r: CostSessionReviewed, now: Double, calendar: Calendar = .current) -> String {
        let last = r.atEpoch.map { costSessionTime($0, now: now, calendar: calendar) + " " } ?? ""
        return "并行评审" + reviewCount(r.count, found: r.found) + "；最后一次 " + last + reviewResult(r.last)
    }

    /// 展开以后的「评审」：请过谁、各评了几次，一个对话一行；导图里没有它了（只带最后的 50 个会话）时只说几次
    static func costSessionReviews(_ s: CostSession, review: ReviewedSession?, name: (ReviewTalk) -> String) -> String? {
        guard let r = s.reviewed else { return nil }
        guard let review else { return reviewCount(r.count, found: r.found) }
        return review.by.map { t in
            "\(name(t))（\(reviewTalkLine(t))）" + reviewCount(t.count, found: t.found) + (t.rounds.last.map { "，最后一次" + reviewOutcome($0) } ?? "")
        }.joined(separator: "\n")
    }
}
