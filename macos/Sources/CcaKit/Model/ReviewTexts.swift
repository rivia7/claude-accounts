import Foundation

// 并行评审的字：设置里的「并行评审」、「会话与评审」页的「评审导图」和「并行评审怎么用」、远程会话里等着定的意见。
// 「并行评审怎么用」的几句（reviewGuideTitle、reviewGuideSteps）、启动会话时的「并行评审」（reviewLaunch；下面那一句 reviewLaunchNote 手机上说「电脑上选好的」）、
// 远程会话里的那一排（reviewWaiting、reviewPass、reviewDecline）和菜单里的「评审从头开始」（reviewAnew）和 iPhone、Android 上同名的一字不差。
// perSession：`AppModel.reviewPerSession`（4.1.28 起选好的只管由谁评审，启动时打开了的会话才评审）；false 是旧版 cca 的说法（选了以后新启动的会话都评审）。
// 一次评审的几句和终端里的 `cca reviewer log` 一样的说法（cli/src/cmd/review/log.rs）。

extension Texts {
    // MARK: 设置、导图顶上那一行

    /// 「并行评审」的选项（`config.reviewer`）：哪种账号、叫什么；没登录的注明（选了也评不了）
    static func reviewerChoice(_ a: Account) -> String {
        "\(product(a.tool)) · \(a.displayName)" + (a.login == .loggedOut ? "（未登录）" : "")
    }

    /// 选着的账号不在账号列表里了（删掉了）
    static func reviewerGone(_ tool: ToolID) -> String { "\(product(tool)) 的账号（已不在列表中）" }

    /// 设置里一份的选择栏叫什么：评哪种工具的会话（`config.reviewers` 的一份）
    static func reviewerFor(_ reviewed: ToolID) -> String { "\(cliProduct(reviewed)) 的会话" }
    /// 这种工具的会话不请评审
    static let reviewerOff = "不评审"

    /// 设置里「并行评审」最下面那一段（三种工具各选一份的：`config.reviewers`）
    static func reviewerCaption(perSession: Bool) -> String {
        (perSession ? "这里只选由谁评审，启动时打开了的会话才评审：在账号页「终端」的菜单里选「\(reviewOpen)」，或者在终端里启动时加 --review。"
            + "打开以后，会话每做完一轮，就请选的账号把这一轮看一遍，做很久的一轮中途也看。"
            : "每种工具的会话每做完一轮，就请选的另一种工具的账号把这一轮看一遍。")
            + "它在项目的副本里查代码、跑命令和测试，不联网，改不了你的项目；查资料可以看网页。"
            + "有问题的在会话里说出来，你定交不交给会话里的模型：Claude Code 的会话在输入框上面选（没选的，发下一句话时问一句），输入 /reviewer 可以接着问它；"
            + "Codex、Antigravity 的会话是下一句话开头写 +评审 才交（在 cca App、手机上接着会话时也可以点终端上面的按钮）。"
            + "每一轮的对话会发给评审账号的服务商，用那个账号的额度。"
            + (perSession ? "换账号、换模型、选「\(reviewerOff)」对开着的会话也生效。" : "选了以后新启动的会话才有；换账号、换模型、关闭对开着的会话也生效。")
    }
    /// 这种工具的会话没有能请的账号（另外两种工具的一个都没有）
    static func reviewerNeedsAccount(_ reviewed: ToolID) -> String {
        let others = ToolID.allKnown.filter { $0 != reviewed }.map(product).joined(separator: " 或 ")
        return "评审 \(cliProduct(reviewed)) 的会话要用另一种工具的账号：先添加一个 \(others) 账号。"
    }

    /// 旧版 cca（没有 `config.reviewers`）只评 Claude Code 的会话：设置里只有这一份，用这两句
    static let reviewerCaptionClaude = "Claude Code 的会话每做完一轮，就请这个 ChatGPT 或 Gemini 账号把这一轮看一遍。它在项目的副本里查代码、跑命令和测试，不联网，改不了你的项目；查资料可以看网页。有问题的在会话里说出来，在输入框上面选交不交给 Claude（没选的，发下一句话时问一句）；在会话里输入 /reviewer 可以接着问它。每一轮的对话会发给这个账号的服务商，用这个账号的额度。选了以后新启动的会话才有；换账号、换模型、关闭对开着的会话也生效。"
    static let reviewerNeedsAccountClaude = "Claude Code 的会话每做完一轮，可以请一个 ChatGPT 或 Gemini 账号把这一轮看一遍。先添加一个 ChatGPT 或 Gemini 账号。"

    /// 「模型」「思考强度」的选项：默认的注明；nil 是没另外设（第三方 API 账号）
    static func reviewerOption(_ value: String?, usual: String?) -> String {
        (value ?? "照账号自己的设置") + (value == usual ? "（默认）" : "")
    }

    static func reviewerFast(_ on: Bool, usual: Bool) -> String { (on ? "开" : "关") + (on == usual ? "（默认）" : "") }

    /// 「gpt-6.3-astra · xhigh · Fast」
    static func reviewerKnobs(model: String?, effort: String?, fast: Bool) -> String {
        [model, effort, fast ? "Fast" : nil].compactMap { $0 }.joined(separator: " · ")
    }

    /// 评审导图顶上那一行：现在请谁、用什么模型（旧版 cca：只有 Claude Code 的会话那一份）
    static func reviewerNow(_ r: ReviewerSetting, knobs k: ReviewerKnobs) -> String {
        guard let t = r.tool, r.choice != .off else { return reviewerAllOff(perSession: false) }
        guard let name = r.name else { return "现在请的是 \(product(t)) 的账号，已不在列表中：换一个，或者关掉。" }
        return "现在请 \(product(t)) · \(name) 评审" + reviewerUsed(r, knobs: k)
    }

    /// 三种工具各选一份时那一行里的一句：「Codex 的会话请 Claude · 工作 评审，用 claude-opus-5-5 · high。」
    static func reviewerNow(for reviewed: ToolID, _ r: ReviewerSetting, knobs k: ReviewerKnobs) -> String {
        let who = reviewerFor(reviewed)
        guard let t = r.tool, r.choice != .off else { return "\(who)不评审。" }
        guard let name = r.name else { return "\(who)请的是 \(product(t)) 的账号，已不在列表中：换一个，或者关掉。" }
        return "\(who)请 \(product(t)) · \(name) 评审" + reviewerUsed(r, knobs: k)
    }

    /// 哪一份都没选
    static func reviewerAllOff(perSession: Bool) -> String {
        perSession ? "还没选由谁评审：选好以后，启动会话时可以打开并行评审。" : "并行评审关着：新启动的会话不会评审。"
    }
    /// 选好了的那几句后面的一句（perSession）
    static let reviewerWhen = "只评启动时打开了并行评审的会话。"

    /// 「，用 gpt-6.3-astra · xhigh · Fast。」；旧版 cca 没给能换的模型时只有句号
    private static func reviewerUsed(_ r: ReviewerSetting, knobs k: ReviewerKnobs) -> String {
        r.choices == nil ? "。" : "，用 \(reviewerKnobs(model: k.model ?? "账号自己的模型", effort: k.effort, fast: k.fast))。"
    }

    // MARK: 启动会话时打开（`--review`）

    /// 账号页「终端」的菜单里的那一项
    static let reviewOpen = "带并行评审打开"
    /// 这一项里那几个文件夹上面的一行：由谁评审（账号不在列表里了的打不开，不会到这里）
    static func reviewOpenBy(_ r: ReviewerSetting) -> String { "由 \(reviewerName(r)) 评审" }
    /// 选着的评审账号：「ChatGPT · 工作」
    static func reviewerName(_ r: ReviewerSetting) -> String { [r.tool.map(product), r.name].compactMap { $0 }.joined(separator: " · ") }

    /// 弹层里的开关（「开协作」、在别的机器上「新建会话」）
    static let reviewLaunch = "并行评审"
    /// 开关下面的一句：由谁评审、对话会发给它。lead：起的会话当领队（只评领队，队员没有评审）
    static func reviewLaunchNote(_ r: ReviewerSetting, lead: Bool = false) -> String { reviewLaunchNote("请 \(reviewerName(r)) ", lead) }
    /// 在别的机器上起的：那台机器上选好的账号，它的说明里只写着是哪种工具的
    static func reviewLaunchNote(_ tool: ToolID, lead: Bool = false) -> String { reviewLaunchNote("请那台机器上选好的 \(product(tool)) 账号", lead) }
    private static func reviewLaunchNote(_ who: String, _ lead: Bool) -> String {
        "\(lead ? "领队" : "")每做完一轮，\(who)看一遍，做很久的一轮中途也看：对话会发给它，用这个账号的额度。只对这次启动的会话生效。"
    }

    // MARK: 评审导图（reviews）

    static let sessionsViewUsage = "用量"
    static let sessionsViewMap = "评审导图"

    static let reviewMapSubtitle = "这台 Mac 上近 30 天评审过的会话，最后评审的在前；记录只在这台 Mac 上，没有对话和意见的内容。"

    static let reviewMapTip = "左边是评审过的会话（Claude Code、Codex 或 Antigravity 的），连着的是请过的评审：每张卡片是评审的一个对话，换了账号、对话太长时会另起一个。"
        + "圆点是最后几次的结果，鼠标指着能看到时间和几条。点击卡片查看那个会话的用量。"

    /// 一个评过的会话都没有时（on：有一种工具的会话选了评审）
    static func reviewMapEmpty(on: Bool, perSession: Bool) -> String {
        if perSession {
            return on ? "还没有评审过的会话：启动时打开了并行评审的会话每做完一轮，结果显示在这里。"
                : "还没有评审过的会话。先给一种工具的会话选好评审账号（另一种工具的），启动会话时打开并行评审，每做完一轮就请它看一遍，结果显示在这里。"
        }
        return on ? "还没有评审过的会话：选了评审的那几种工具，新启动的会话每做完一轮，结果显示在这里。"
            : "还没有评审过的会话。给一种工具的会话选了评审账号（另一种工具的）以后，新启动的会话每做完一轮就请它看一遍，结果显示在这里。"
    }

    /// 导图里被评审的那个会话的第二行：「Codex · 账号名 · ~/work/api」
    static func reviewSessionLine(_ r: ReviewedSession, who: String, path: String?) -> String {
        ([cliProduct(r.tool), who] + [path].compactMap { $0 }).joined(separator: " · ")
    }

    // MARK: 并行评审怎么用（导图顶上那一块）

    static let reviewGuideTitle = "并行评审怎么用"
    static let reviewGuideSteps = [
        "选：给 Claude Code、Codex、Antigravity 的会话各选一个评审账号（另一种工具的）；只选好，会话不会自己评审",
        "开：要评审的会话，启动时打开：在终端里加 --review（像 cca --review、cca codex --review），在 cca App、手机上启动时打开「并行评审」；只对这个会话生效",
        "每做完一轮，评审在项目的一份副本里看一遍；做很久的一轮，刚动手时看它打算怎么做，中途隔一阵再看。有问题的显示在会话里，状态栏里有它用的模型、账号和上次的结果",
        "Claude Code 的会话：输入框上面按 1 交给 Claude、按 2 不交，都没按的发下一句话时问你；输入 /reviewer 打开评审的窗口接着问它，/reviewer --model 模型 换它用的模型",
        "Codex、Antigravity 的会话：下一句话开头写 +评审 才把意见交给 ChatGPT、Gemini，不写就不交；在 cca App、手机上接着会话时点终端上面的「交给 …」「不交」",
        "要换一个账号来评审：Claude Code 的会话输入 /reviewer --account，用方向键选；Codex、Antigravity 的会话一句话开头写 +换评审，照列出来的编号选。这台电脑上同一种工具的会话都跟着换",
        "要评审从头开始（它的对话不接着了，下一轮起一个新的）：Claude Code 的会话输入 /reviewer --new，Codex、Antigravity 的会话一句话开头写 +重开评审；在 cca App、手机上从会话的菜单里选「评审从头开始」",
        "电脑和手机配对过的：评审有意见时，手机会收到通知",
        "每一轮的对话会发给评审的那一家，用那个账号的额度；中途看的也用",
    ]
    /// 只有 Mac 上有的最后一句
    static let reviewGuideWhere = "在哪选：设置里的「并行评审」，或者终端里的 cca reviewer、cca codex reviewer、cca agy reviewer"

    // MARK: 远程会话里等着定的意见（remote list 的 review）

    /// 那一排的说明：「评审有 2 条意见等着定交不交给 ChatGPT」
    static func reviewWaiting(_ n: Int, to: String) -> String { "评审有 \(n) 条意见等着定交不交给 \(to)" }
    static func reviewPass(_ to: String) -> String { "交给 \(to)" }
    static let reviewDecline = "不交"

    /// 鼠标指着那一排：列出来的几条（一条一行），没列出来的说还有几条；一条的字都没有时是空的
    static func reviewWaitingHelp(_ r: RemoteReview) -> String {
        let lines = r.items.map(\.text).filter { !$0.isEmpty }
        guard !lines.isEmpty else { return "" }
        let more = r.count - lines.count
        return (lines + (more > 0 ? ["还有 \(more) 条"] : [])).joined(separator: "\n")
    }

    static func reviewPassHelp(_ to: String) -> String { "把这几条意见交给 \(to)：它还在做就接着带去，停着就随你的下一句话带去" }
    static func reviewDeclineHelp(_ to: String) -> String { "这几条意见不交给 \(to)，会话照常往下" }
    /// 定的时候已经不在等了（退出码 67），cca 没说原因时：和 cca、iPhone 上的那一句一样
    static let reviewGone = "说的那几条已经不在等了（别处定过了，或者评审换了一轮）"

    // MARK: 评审从头开始（会话那一行、终端那一格的右键菜单：remote list 的 review.by）

    /// 菜单里的一项（iPhone、Android 终端的菜单里同一句）：评审的那个对话不接着了，下一轮起一个新的
    static let reviewAnew = "评审从头开始"
    /// 鼠标指着那一项（手机上那一项下面的小字）：谁在评
    static func reviewAnewHint(_ by: String) -> String { "\(by) 的对话不接着了，下一轮起一个新的" }
    /// 做好了、cca 没说什么时（和 cca remote review … new、手机上说的一样）
    static let reviewRestarted = "评审从头开始：下一轮评审起一个新的对话，先给它看这个会话到现在的记录和它以前提过的几条"
    /// 已经没开评审了（退出码 67），cca 没说原因时：和 cca 说的一样
    static let reviewAnewOff = "这个会话没开并行评审"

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
