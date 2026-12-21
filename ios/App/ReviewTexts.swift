import CcaRemoteKit
import Foundation

// 并行评审的字：远程管理菜单里的「并行评审」、「会话与评审」页的「评审导图」和会话那几行里的评审。Mac App 的 ReviewTexts.swift 里同名的几个
// 说法一样（手机上多说是哪台电脑、这台手机看不到的账号），Android 的 ui/ReviewTexts.kt 照这一份一字不差。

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

    /// 选之前先说清楚的那一句
    static let reviewerNote = "Claude Code 每做完一轮请它看一遍：对话会发给这个账号的服务商，用它的额度"

    /// 「模型」「思考强度」的选项：默认的注明；nil 是没另外设（第三方 API 账号）
    static func reviewerOption(_ value: String?, usual: String?) -> String {
        (value ?? "照账号自己的设置") + (value == usual ? "（默认）" : "")
    }

    static func reviewerFast(_ on: Bool, usual: Bool) -> String { (on ? "开" : "关") + (on == usual ? "（默认）" : "") }

    /// 「gpt-6.3-astra · xhigh · Fast」
    static func reviewerKnobs(model: String?, effort: String?, fast: Bool) -> String {
        [model, effort, fast ? "Fast" : nil].compactMap { $0 }.joined(separator: " · ")
    }

    /// 评审导图顶上一台电脑的那一行：现在请谁、用什么模型（Mac 的 Texts.reviewerNow）
    static func reviewerLine(_ r: HostReviewer, accounts: [AccountStatus], knobs: HostReviewerKnobs?) -> String {
        switch r {
        case .off: return "并行评审关着：新启动的会话不会评审。"
        case .gone(let t): return "现在请的是 \(toolName(t)) 的账号，已不在列表中：换一个，或者关掉。"
        case .hidden(let t): return "现在请的是 \(toolName(t)) 的账号，这台手机看不到是哪个。"
        case .account(let t, let id):
            guard let a = accounts.first(where: { $0.id == id }) else { return "现在请的是 \(toolName(t)) 的账号，这台手机看不到是哪个。" }
            let used = knobs.map { reviewerKnobs(model: $0.now.model ?? "账号自己的模型", effort: $0.now.effort, fast: $0.now.fast) }
            return "现在请 \(toolName(t)) · \(a.name) 评审" + (used.map { "，用 \($0)。" } ?? "。")
        }
    }

    // MARK: 评审导图（宿主的 reviews）

    static let sessionsViewUsage = "用量"
    static let sessionsViewMap = "评审导图"

    static let reviewMapSubtitle = "各台电脑上最近评审过的 Claude Code 会话，最后评审的在前；记录只在那台电脑上，没有对话和意见的内容。"

    static let reviewMapTip = "上面是 Claude Code 的会话，下面连着的是请过的评审：每张卡片是评审的一个对话，换了账号、对话太长时会另起一个。"
        + "圆点是最后几次的结果，点击卡片查看各是什么时候、有几条。"

    /// 一个评过的会话都没有时。手机分不出是没有还是电脑上的 cca 太旧，两样一起说
    static func reviewMapEmpty(on: Bool) -> String {
        (on ? "还没有评审过的会话：新启动的 Claude Code 会话每做完一轮，结果显示在这里。"
            : "还没有评审过的会话。打开并行评审以后，新启动的 Claude Code 会话每做完一轮就请选定的 ChatGPT 或 Gemini 账号看一遍，结果显示在这里。")
            + "电脑上的 cca 要比 4.1.0 新才会上传。"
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

    /// 评审的账号叫什么：看得到的照账号列表，已经不在列表里的是那时的名字，别的 Team 的看不到
    static func reviewTalkName(_ t: HostReviewTalk, accounts: [AccountStatus]) -> String {
        guard let id = t.account else { return t.name ?? "这台手机看不到的账号" }
        return accounts.first { $0.id == id }.flatMap { nonEmpty($0.name) } ?? "其他账号"
    }

    /// 会话用的 Claude 账号叫什么（同 costSessionAccount）
    static func reviewAccountName(_ r: HostReview, accounts: [AccountStatus]) -> String {
        guard let id = r.account else { return r.name ?? "无法识别账号" }
        return accounts.first { $0.id == id }.flatMap { nonEmpty($0.name) } ?? "其他账号"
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
