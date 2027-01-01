import Foundation

// 「定时任务」的说法（PROTOCOL 9.8）：iPhone、Android 的 `Texts` 里同名的几个一字不差。什么时候跑、做得怎么样、为什么用这个账号是 cca 说的，原样放进来。

extension Texts {
    static let scheduleTitle = "定时任务"
    /// 页头下面的那一句
    static let scheduleAbout = "到点自动开一个会话去做定好的事：照会话模板启动，账号可以自动挑（先用快作废的、剩得多的额度，基础套餐不用）。"
    static let scheduleEmpty = "还没有定时任务。从推荐的任务里选一个，或者自己写一句。"
    /// 任务下面的那一句
    static let scheduleNote = "电脑那时在睡，醒来以后补最近的一次。没有人看着的会话不会问你信不信任文件夹；要你确认的操作会停下来等你，并通知你。"
    static let scheduleStoppedTitle = "后台进程没有运行，到点不会开始"
    static let scheduleStopped = "刚打开时需要等几秒；可在终端运行 cca remote launcher 查看状态"
    static let scheduleRemoveNote = "不再到点运行，它的运行记录也一起删除。做完后还开着的会话会结束，还没合并的分支留在仓库里。"

    /// 下一次是什么时候：「今天 03:10」「明天 03:10」「周三 03:10」，一周以后的写日期
    static func scheduleNext(_ epoch: Double, now: Double, calendar: Calendar = .current) -> String {
        guard epoch - now > 6 * 86400 else { return backTime(epoch: epoch, now: now, calendar: calendar, today: "今天 ") }
        return dayText(epoch, now: now, calendar: calendar) + " " + clock(epoch, calendar: calendar)
    }

    /// 任务的第二行：「工作日 03:10 · 下一次 明天 03:10」；关着的说已关闭
    static func scheduleWhen(_ t: ScheduleTask, now: Double, calendar: Calendar = .current) -> String {
        let next = t.on ? t.nextEpoch.map { "下一次 " + scheduleNext($0, now: now, calendar: calendar) } : "已关闭"
        return [nonEmpty(t.whenText), next].compactMap { $0 }.joined(separator: " · ")
    }

    /// 用哪个账号：指定的写名字；自动挑的写现在会用哪个、为什么
    static func scheduleAccount(_ t: ScheduleTask) -> String {
        if t.account != nil { return "账号：" + (t.accountName ?? "已经不在账号表里") }
        guard let p = t.pick else { return "账号：自动挑" }
        if let a = p.account {
            return "账号：自动挑，现在会用 " + scheduleWho(a, plan: p.plan) + (p.why.map { "，" + $0 } ?? "")
        }
        return "账号：自动挑" + (p.none.map { "，现在没有能用的：" + $0 } ?? "")
    }

    /// 「工作（Max 20x）」
    static func scheduleWho(_ account: String, plan: String?) -> String { account + (plan.map { "（\($0)）" } ?? "") }

    /// 到点了没起成、过一会儿再试的那一句
    static func scheduleRetry(_ r: ScheduleRetry, now: Double, calendar: Calendar = .current) -> String {
        let why = r.text ?? "没起成"
        return "这一次还没开始：" + why + (r.atEpoch.map { "。" + scheduleNext($0, now: now, calendar: calendar) + " 再试" } ?? "")
    }

    /// 一次运行的第二行：什么时候、哪个账号，手动跑的说一声
    static func scheduleRun(_ r: ScheduleRun, now: Double, calendar: Calendar = .current) -> String {
        [(r.atEpoch ?? r.dueEpoch).map { pastTime($0, now: now, calendar: calendar) }, r.account.map { scheduleWho($0, plan: r.plan) },
         r.manual ? "手动运行" : nil].compactMap { $0 }.joined(separator: " · ")
    }

    /// 一次运行下面的那一句：没做成、在等你的写为什么，做完了的写它说的头一段
    static func scheduleSaid(_ r: ScheduleRun) -> String? {
        if let t = r.text { return plainLine(t, max: 300) }
        return nonEmpty(plainLine(r.said.split(separator: "\n", omittingEmptySubsequences: true).first.map(String.init) ?? "", max: 300))
    }

    /// 现成的任务会不会改文件
    static func scheduleEdits(_ edits: Bool) -> String { edits ? "会改文件" : "只报告" }

    /// 现成任务的第二行：建议什么时候跑；只有一部分工具做得了的说是哪种；还要先做什么
    static func schedulePreset(_ p: SchedulePreset) -> String {
        let can = ToolID.allKnown.filter { p.prompt($0) != nil }
        let only = can.count < ToolID.allKnown.count ? "只有 " + can.map(cliProduct).joined(separator: "、") + " 能做" : nil
        return [nonEmpty(p.whenText), only, p.needs].compactMap { $0 }.joined(separator: " · ")
    }

    static let scheduleWeekdays = ["一", "二", "三", "四", "五", "六", "日"]
    static func scheduleWeeks(_ n: Int) -> String { n <= 1 ? "每周" : "每\(n == 2 ? "两" : n == 3 ? "三" : "四")周" }

    /// 「做什么」下面的那一句：话里会换的两处；Codex 不认开头的 /
    static func schedulePromptNote(_ prompt: String, tool: ToolID?) -> String? {
        let text = prompt.trimmingCharacters(in: .whitespacesAndNewlines)
        if tool == .codex, text.hasPrefix("/") { return "Codex 不认 / 开头的命令，会当成普通的一句话：要用技能，写 $ 加技能的名字" }
        var parts: [String] = []
        if text.contains("{新提交}") || text.contains("{commits}") { parts.append("{新提交} 会换成上次以来的提交，没有新提交这一次就不开会话") }
        if text.contains("{上次}") || text.contains("{last}") { parts.append("{上次} 会换成上次运行的时间") }
        return parts.isEmpty ? nil : parts.joined(separator: "；")
    }

    /// 鼠标停在任务上：交给会话的话、照哪个模板、在哪台手机上建的
    static func scheduleTaskHelp(_ t: ScheduleTask) -> String {
        [t.prompt, t.templateName.map { "会话模板：\($0)" }, t.by.map { "在「\($0)」上建的" }].compactMap { $0 }.joined(separator: "\n")
    }

    /// 不照模板、照工具自己的设置起会话的那一项
    static func scheduleOwnSettings(_ t: ToolID) -> String { cliProduct(t) + "（用它自己的设置）" }

    /// 一次运行的几件事，一行一件：什么时候、多久，哪个账号、为什么，在哪改的
    static func scheduleFacts(_ r: ScheduleRun, now: Double, calendar: Calendar = .current, path: (String) -> String) -> [String] {
        var out: [String] = []
        if let at = r.beganEpoch ?? r.atEpoch ?? r.dueEpoch {
            let took = r.overEpoch.flatMap { o in r.beganEpoch.map { span(o - $0) } }
            let spent = took.map { "，用了" + ($0.hasPrefix("不") ? "" : " ") + $0 } ?? ""   // 用了 9 分钟、用了不到 1 分钟
            out.append("时间：" + pastTime(at, now: now, calendar: calendar) + spent + (r.manual ? "，手动运行" : ""))
        }
        if let a = r.account {
            out.append("账号：" + scheduleWho(a, plan: r.plan) + (r.tool.map { "，" + cliProduct($0) } ?? "") + (r.why.map { "，" + $0 } ?? ""))
        }
        if let d = r.repo ?? r.dir { out.append("文件夹：" + path(d)) }
        if let b = r.branch { out.append("分支：" + b + (r.files > 0 ? "，改了 \(r.files) 个文件" : "") + (r.fate.flatMap(scheduleFate).map { "，" + $0 } ?? "")) }
        return out
    }

    private static func scheduleFate(_ f: ScheduleFate) -> String? {
        switch f {
        case .merged: return "已经合并"
        case .dropped: return "没有要"
        case .gone: return "分支已经没有了"
        default: return nil
        }
    }

    /// 改动还没定的那一句
    static func scheduleDecide(_ r: ScheduleRun) -> String {
        "它改了 \(r.files) 个文件，在单独的分支里，还没有合并" + (r.onto.map { "到 \($0)" } ?? "") + "。合并只在这台电脑上，不推送。"
    }

    static let scheduleAuto = "自动挑"
    static let scheduleAutoNote = "先用快作废的、剩得多的额度；基础套餐（Claude Pro、ChatGPT Plus、Google AI Pro 这些）不用"
    static let scheduleBranch = "在单独的 git 分支里做"
    static let scheduleBranchNote = "不动你正在改的文件，做完后由你决定合并还是不要；文件夹不在 git 仓库里的直接在里面做"

    /// 「看看会用哪个」里的一个账号
    static func scheduleCandidate(_ c: ScheduleCandidate, first: Bool) -> String {
        (c.usable ? (first ? "会用：" : "其次：") : "不用：") + scheduleWho(c.account, plan: c.plan) + (c.why.isEmpty ? "" : "，" + c.why)
    }
}
