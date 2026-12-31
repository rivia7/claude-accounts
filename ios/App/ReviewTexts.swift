import CcaRemoteKit
import Foundation

// 并行评审的字：远程管理菜单里的「并行评审」、「会话与评审」页的「评审导图」「并行评审怎么用」和会话那几行里的评审、「新建会话」里打开它的开关、
// 终端上面等着定的意见那一排。Mac App 的 ReviewTexts.swift 里同名的几个说法一样（手机上多说是哪台电脑、这台手机看不到的账号；「并行评审怎么用」的
// 几步、那一排的字一字不差），Android 的 ui/ReviewTexts.kt 照这一份一字不差。
// perSession：那台电脑的 HostStatus.reviewPerSession（4.1.28 起选好的只管由谁评审，启动时打开了的会话才评审）；false 是旧版 cca 的说法（选了以后
// 新启动的会话都评审）。

extension Texts {
    // MARK: 请谁评审、用什么模型（宿主的 reviewer）

    /// 一个选项：哪种账号、叫什么；没登录的注明（选了也评不了）（Mac 的 Texts.reviewerChoice）
    static func reviewerChoice(_ a: AccountStatus) -> String {
        "\(toolName(a.tool)) · \(a.name)" + (a.login == "logged_out" ? "（未登录）" : "")
    }

    /// 选着的账号不在这台手机看得到的账号里：别的 Team 的、删掉了的（Mac 的 Texts.reviewerGone）；别的是 nil
    static func reviewerOther(_ r: HostReviewer) -> String? {
        switch r {
        case .hidden(let t): return "\(toolName(t)) 的账号（这台手机看不到）"
        case .gone(let t): return "\(toolName(t)) 的账号（已不在列表中）"
        case .off, .account: return nil
        }
    }

    /// 菜单里「并行评审」下面那一行：现在请的是谁、用什么模型（旧版的 cca、看不到的账号没有模型）
    static func reviewerNow(_ r: HostReviewer, accounts: [AccountStatus], knobs: HostReviewerKnobs? = nil) -> String {
        guard let id = r.accountID else { return reviewerOther(r) ?? "关闭" }
        let used = knobs.map { reviewerKnobs(model: $0.now.model, effort: $0.now.effort, fast: $0.now.fast) } ?? ""
        return [accounts.first { $0.id == id }.map(reviewerChoice) ?? "已打开", used].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// 选之前先说清楚的那一句（tool：评哪种工具的会话）
    static func reviewerNote(_ tool: String = "claude", perSession: Bool) -> String {
        let who = cliProduct(tool) ?? tool
        return (perSession ? "启动时打开了并行评审的 \(who) 会话，" : "\(who) ") + "每做完一轮请它看一遍，做很久的一轮中途也看：对话会发给这个账号的服务商，用它的额度"
    }

    /// 三种工具的会话各选一份时（宿主的 reviewers）一份的叫法：评哪种工具的会话（Mac 的 Texts.reviewerFor）
    static func reviewerFor(_ reviewed: String) -> String { "\(cliProduct(reviewed) ?? reviewed) 的会话" }
    /// 这种工具的会话不请评审（Mac 的 Texts.reviewerOff）
    static let reviewerOff = "不评审"

    /// 「⋯」里「并行评审」下面那一行，三种工具的会话各选一份时：哪几种选好了评审账号（旧版的 cca 选了就开着：有评审）；都没选是「还没选评审账号」（「关闭」）
    static func reviewerSummary(_ blocks: [HostToolReviewer], perSession: Bool) -> String {
        let on = blocks.filter { $0.reviewer != .off }.map { cliProduct($0.tool) ?? $0.tool }
        guard !on.isEmpty else { return perSession ? "还没选评审账号" : "关闭" }
        return on.joined(separator: "、") + (perSession ? " 的会话选好了评审账号" : " 的会话有评审")
    }

    /// 选的账号当不了这种工具的会话的评审（MANAGED 的 unsupported：同一种工具的、认不出的）
    static func reviewerUnsupported(_ tool: String) -> String {
        let can = HostReviewer.tools(reviewing: tool).map(toolName)
        return can.isEmpty ? "这个账号不能当评审" : "这个账号不能当评审（只有 \(can.joined(separator: "、")) 账号可以）"
    }

    /// 「模型」「思考强度」的选项：默认的注明；nil 是没另外设（第三方 API 账号）
    static func reviewerOption(_ value: String?, usual: String?) -> String {
        (value ?? "照账号自己的设置") + (value == usual ? "（默认）" : "")
    }

    static func reviewerFast(_ on: Bool, usual: Bool) -> String { (on ? "开" : "关") + (on == usual ? "（默认）" : "") }

    /// 「gpt-6.3-astra · xhigh · Fast」
    static func reviewerKnobs(model: String?, effort: String?, fast: Bool) -> String {
        [model, effort, fast ? "Fast" : nil].compactMap { $0 }.joined(separator: " · ")
    }

    /// 评审导图顶上一台电脑的那一行：现在请谁、用什么模型（Mac 的 Texts.reviewerNow；旧版的 cca：只有 Claude Code 的会话那一份）
    static func reviewerLine(_ r: HostReviewer, accounts: [AccountStatus], knobs: HostReviewerKnobs?) -> String {
        switch r {
        case .off: return reviewerAllOff(perSession: false)
        case .gone(let t): return "现在请的是 \(toolName(t)) 的账号，已不在列表中：换一个，或者关掉。"
        case .hidden(let t): return "现在请的是 \(toolName(t)) 的账号，这台手机看不到是哪个。"
        case .account(let t, let id):
            guard let a = accounts.first(where: { $0.id == id }) else { return "现在请的是 \(toolName(t)) 的账号，这台手机看不到是哪个。" }
            return "现在请 \(toolName(t)) · \(a.name) 评审" + reviewerUsed(knobs)
        }
    }

    /// 三种工具的会话各选一份时那一行里的一句（Mac 的 Texts.reviewerNow(for:)）：「Codex 的会话请 Claude · 工作 评审，用 opus · high。」
    static func reviewerLine(for reviewed: String, _ r: HostReviewer, accounts: [AccountStatus], knobs: HostReviewerKnobs?) -> String {
        let who = reviewerFor(reviewed)
        switch r {
        case .off: return "\(who)不评审。"
        case .gone(let t): return "\(who)请的是 \(toolName(t)) 的账号，已不在列表中：换一个，或者关掉。"
        case .hidden(let t): return "\(who)请的是 \(toolName(t)) 的账号，这台手机看不到是哪个。"
        case .account(let t, let id):
            guard let a = accounts.first(where: { $0.id == id }) else { return "\(who)请的是 \(toolName(t)) 的账号，这台手机看不到是哪个。" }
            return "\(who)请 \(toolName(t)) · \(a.name) 评审" + reviewerUsed(knobs)
        }
    }

    /// 哪一份都没选（Mac 的 Texts.reviewerAllOff）
    static func reviewerAllOff(perSession: Bool) -> String {
        perSession ? "还没选由谁评审：选好以后，启动会话时可以打开并行评审。" : "并行评审关着：新启动的会话不会评审。"
    }
    /// 选好了的那几句后面的一句（perSession；Mac 的 Texts.reviewerWhen）
    static let reviewerWhen = "只评启动时打开了并行评审的会话。"

    /// 「，用 gpt-6.3-astra · xhigh · Fast。」；旧版的 cca、看不到的账号没给模型时只有句号
    private static func reviewerUsed(_ knobs: HostReviewerKnobs?) -> String {
        knobs.map { "，用 \(reviewerKnobs(model: $0.now.model ?? "账号自己的模型", effort: $0.now.effort, fast: $0.now.fast))。" } ?? "。"
    }

    // MARK: 启动会话时打开（「新建会话」：LaunchAsk 的 review）

    static let reviewLaunch = "并行评审"
    /// 开关下面的一句：由谁评审（电脑只说选好的是哪种工具的账号）、对话会发给它。lead：起的会话当领队（只评领队，队员没有评审）（Mac 的 Texts.reviewLaunchNote）
    static func reviewLaunchNote(_ tool: String, lead: Bool = false) -> String {
        "\(lead ? "领队" : "")每做完一轮，请电脑上选好的 \(toolName(tool)) 账号看一遍，做很久的一轮中途也看：对话会发给它，用这个账号的额度。只对这次启动的会话生效。"
    }

    // MARK: 评审导图（宿主的 reviews）

    static let sessionsViewUsage = "用量"
    static let sessionsViewMap = "评审导图"

    static let reviewMapSubtitle = "各台电脑上最近评审过的会话，最后评审的在前；记录只在那台电脑上，没有对话和意见的内容。"

    static let reviewMapTip = "上面是评审过的会话（Claude Code、Codex 或 Antigravity 的），下面连着的是请过的评审：每张卡片是评审的一个对话，换了账号、对话太长时会另起一个。"
        + "圆点是最后几次的结果，点击卡片查看各是什么时候、有几条。"

    /// 一个评过的会话都没有时（on：有一种工具的会话选了评审）。手机分不出是没有还是电脑上的 cca 太旧，两样一起说
    static func reviewMapEmpty(on: Bool, perSession: Bool) -> String {
        let how = perSession
            ? (on ? "还没有评审过的会话：启动时打开了并行评审的会话每做完一轮，结果显示在这里。"
                : "还没有评审过的会话。先给一种工具的会话选好评审账号（另一种工具的），启动会话时打开并行评审，每做完一轮就请它看一遍，结果显示在这里。")
            : (on ? "还没有评审过的会话：选了评审的那几种工具，新启动的会话每做完一轮，结果显示在这里。"
                : "还没有评审过的会话。给一种工具的会话选了评审账号（另一种工具的）以后，新启动的会话每做完一轮就请它看一遍，结果显示在这里。")
        return how + "电脑上的 cca 要比 4.1.0 新才会上传。"
    }

    /// 导图里被评审的那个会话的第二行（Mac 的 Texts.reviewSessionLine）：「Codex · 账号名 · ~/work/api」
    static func reviewSessionLine(_ r: HostReview, who: String, path: String?) -> String {
        ([cliProduct(r.tool) ?? r.tool, who] + [path].compactMap { $0 }).joined(separator: " · ")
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
    /// 只有手机上有的最后一句（Mac 上说的是设置里的「并行评审」）
    static let reviewGuideWhere = "在哪选：电脑名字右边的「⋯」里的「并行评审」（电脑要允许这台手机远程管理），或者电脑的终端里的 cca reviewer、cca codex reviewer、cca agy reviewer"

    // MARK: 远程会话里等着定的意见（宿主的 REVIEW、会话说明里的 review）

    /// 那一排的说明、会话列表里那一行：「评审有 2 条意见等着定交不交给 ChatGPT」
    static func reviewWaiting(_ n: Int, to: String) -> String { "评审有 \(n) 条意见等着定交不交给 \(to)" }
    static func reviewPass(_ to: String) -> String { "交给 \(to)" }
    static let reviewDecline = "不交"

    /// 读屏念的那几条（Mac 鼠标指着看的）：列出来的几条（一条一行），没列出来的说还有几条；一条的字都没有时是空的
    static func reviewWaitingHelp(_ r: Review) -> String {
        let lines = r.items.map(\.text).filter { !$0.isEmpty }
        guard !lines.isEmpty else { return "" }
        let more = r.n - lines.count
        return (lines + (more > 0 ? ["还有 \(more) 条"] : [])).joined(separator: "\n")
    }

    static func reviewPassHelp(_ to: String) -> String { "把这几条意见交给 \(to)：它还在做就接着带去，停着就随你的下一句话带去" }
    static func reviewDeclineHelp(_ to: String) -> String { "这几条意见不交给 \(to)，会话照常往下" }

    /// 点了以后宿主回的（REVIEWED，和 cca remote review 说的一样）；没送出去的（断着）不说
    static func reviewDecided(_ d: ReviewDecision, send: Bool, to: String) -> String? {
        switch d {
        case .ok: return send ? "评审的意见定了交给 \(to)：它还在做就接着带去，停着就随下一句话带去" : "评审的意见定了不交给 \(to)"
        case .stale: return "说的那几条已经不在等了（别处定过了，或者评审换了一轮）"
        case .off: return "评审没有回应：这个会话的并行评审可能刚关掉了"
        case .offline: return nil
        }
    }

    /// 终端菜单里的一项（Mac App 会话那一行、终端那一格的右键菜单里同一句）：评审的那个对话不接着了，下一轮起一个新的
    static let reviewAnew = "评审从头开始"
    /// 那一项下面的小字（Mac App 鼠标指着看的）：谁在评
    static func reviewAnewHint(_ by: String) -> String { "\(by) 的对话不接着了，下一轮起一个新的" }

    /// 点了「评审从头开始」以后宿主回的（REVIEWED，和 cca remote review … new 说的一样）；没送出去的（断着）不说
    static func reviewRestarted(_ d: ReviewDecision) -> String? {
        switch d {
        case .ok: return "评审从头开始：下一轮评审起一个新的对话，先给它看这个会话到现在的记录和它以前提过的几条"
        case .stale, .off: return "评审没有回应：这个会话的并行评审可能刚关掉了"
        case .offline: return nil
        }
    }

    /// 太长、那几台电脑没放上来（同会话用量的 costSessionsLeftOut）
    static func reviewMapLeftOut(_ names: [String]) -> String {
        names.joined(separator: "、") + " 上的内容较多，评审的记录没有上传（请在电脑上的 cca App 中查看）。"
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
        }
    }

    /// 一次的结果：「有问题（2 条，另有 1 条待核实）」
    static func reviewOutcome(_ r: HostReviewRound) -> String {
        switch r.result {
        case .found where r.suspects > 0: return "有问题（\(r.confirmed) 条，另有 \(r.suspects) 条待核实）"
        case .found: return "有问题（\(r.confirmed) 条）"
        case .suspect: return "没有确凿的问题，\(r.suspects) 条待核实"
        default: return reviewResult(r.result)
        }
    }

    /// 展开以后的一次：「16:58 有问题（2 条）」
    static func reviewRound(_ r: HostReviewRound, now: Double) -> String {
        costSessionTime(r.atEpoch, now: now) + " " + reviewOutcome(r)
    }

    /// 「评了 6 次，2 次有问题」
    static func reviewCount(_ count: Int, found: Int) -> String {
        "评了 \(count) 次" + (found > 0 ? "，\(found) 次有问题" : "")
    }

    /// 评审卡片的第二行：「ChatGPT · gpt-6.3-astra · xhigh · Fast」
    static func reviewTalkLine(_ t: HostReviewTalk) -> String {
        [toolName(t.tool), reviewerKnobs(model: t.model, effort: t.effort, fast: t.fast)].filter { !$0.isEmpty }.joined(separator: " · ")
    }

    /// 评审的账号叫什么：看得到的照账号列表（评审用的那种工具的账号里找），已经不在列表里的是那时的名字，别的 Team 的看不到
    static func reviewTalkName(_ t: HostReviewTalk, accounts: [AccountStatus]) -> String {
        guard let id = t.account else { return t.name ?? "这台手机看不到的账号" }
        return accounts.first { $0.id == id && $0.tool == t.tool }.flatMap { nonEmpty($0.name) } ?? "其他账号"
    }

    /// 会话用的账号叫什么（那种工具的账号里找：同 costSessionAccount）
    static func reviewAccountName(_ r: HostReview, accounts: [AccountStatus]) -> String {
        guard let id = r.account else { return r.name ?? "无法识别账号" }
        return accounts.first { $0.id == id && $0.tool == r.tool }.flatMap { nonEmpty($0.name) } ?? "其他账号"
    }

    /// 读屏念的一张评审卡片
    static func reviewTalkSummary(_ t: HostReviewTalk, name: String, now: Double) -> String {
        [name, reviewTalkLine(t), reviewCount(t.count, found: t.found), t.rounds.last.map { "最后一次 " + reviewRound($0, now: now) }]
            .compactMap { $0 }.joined(separator: "，")
    }

    /// 会话用量里评审过的会话的小标记：「评审 6 次」；圆点是最后一次的结果
    static func reviewedMark(_ r: SessionReviewed) -> String { "评审 \(r.count) 次" }

    /// 展开以后的「评审」、读屏念的：「评了 6 次，2 次有问题；最后一次没问题」
    static func reviewedHelp(_ r: SessionReviewed) -> String {
        reviewCount(r.count, found: r.found) + "；最后一次" + reviewResult(r.last)
    }
}
