import CcaRemoteKit
import Foundation

// 定时任务的说法（docs/dev/schedule.md「手机上」）：和 Mac App 的 ScheduleTexts.swift 同名的几个一字不差（那边的「这台电脑」在这里是「那台电脑」）。什么时候跑、
// 做得怎么样、为什么用这个账号是那台电脑上的 cca 说的，原样放进来。Android 的 ui/ScheduleTexts.kt 照这一份

extension Texts {
    static let scheduleTitle = "定时任务"
    /// 切换下面的那一句
    static let scheduleAbout = "到点自动开一个会话去做定好的事：照会话模板启动，账号可以自动挑（先用快作废的、剩得多的额度，基础套餐不用）。"
    static let scheduleEmpty = "还没有定时任务。从推荐的任务里选一个，或者自己写一句。"
    /// 任务下面的那一句
    static let scheduleNote = "电脑那时在睡，醒来以后补最近的一次。没有人看着的会话不会问你信不信任文件夹；要你确认的操作会停下来等你，并通知你。"
    static let scheduleRemoveNote = "不再到点运行，它的运行记录也一起删除。做完后还开着的会话会结束，还没合并的分支留在仓库里。"

    /// 下一次是什么时候：「今天 03:10」「明天 03:10」「周三 03:10」，一周以后的写日期
    static func scheduleNext(_ epoch: Double, now: Double) -> String {
        guard epoch - now > 6 * 86400 else { return UsageText.backTime(epoch: epoch, now: now, today: "今天 ") }
        return dayText(epoch, now: now) + " " + UsageText.clock(epoch)
    }

    /// 任务的第二行：「工作日 03:10 · 下一次 明天 03:10」；关着的说已关闭
    static func scheduleWhen(_ t: ScheduleTask, now: Double) -> String {
        let next = t.on ? t.nextEpoch.map { "下一次 " + scheduleNext($0, now: now) } : "已关闭"
        return [nonEmpty(t.whenText), next].compactMap { $0 }.joined(separator: " · ")
    }

    /// 用哪个账号：指定的写名字；自动挑的写现在会用哪个、为什么。这台手机看不到那个账号（它不经这个配对所在的服务器中转）的说一声
    static func scheduleAccount(_ t: ScheduleTask) -> String {
        if t.fixed { return "账号：" + (t.accountName ?? scheduleUnseen) }
        guard let p = t.pick else { return "账号：自动挑" }
        if p.hidden { return "账号：自动挑，现在会用的" + scheduleUnseen }
        if let a = p.name {
            return "账号：自动挑，现在会用 " + scheduleWho(a, plan: p.plan) + (p.why.map { "，" + $0 } ?? "")
        }
        return "账号：自动挑" + (p.none.map { "，现在没有能用的：" + $0 } ?? "")
    }

    /// 那个账号不经这个配对所在的服务器中转，那台电脑不给名字
    static let scheduleUnseen = "这台手机看不到"

    /// 「工作（Max 20x）」
    static func scheduleWho(_ account: String, plan: String?) -> String { account + (plan.map { "（\($0)）" } ?? "") }

    /// 到点了没起成、过一会儿再试的那一句
    static func scheduleRetry(_ r: ScheduleRetry, now: Double) -> String {
        let why = r.text ?? "没起成"
        return "这一次还没开始：" + why + (r.atEpoch.map { "。" + scheduleNext($0, now: now) + " 再试" } ?? "")
    }

    /// 一次运行的第二行：什么时候、哪个账号，手动跑的说一声
    static func scheduleRun(_ r: ScheduleRun, now: Double) -> String {
        [(r.atEpoch ?? r.dueEpoch).map { pastTime($0, now: now) }, r.hidden ? "用的账号" + scheduleUnseen : r.accountName.map { scheduleWho($0, plan: r.plan) },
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
        let can = AccountShelf.knownTools.filter { p.prompt($0) != nil }
        let only = can.count < AccountShelf.knownTools.count ? "只有 " + can.compactMap(cliProduct).joined(separator: "、") + " 能做" : nil
        return [nonEmpty(p.whenText), only, p.needs].compactMap { $0 }.joined(separator: " · ")
    }

    static let scheduleWeekdays = ["一", "二", "三", "四", "五", "六", "日"]
    static func scheduleWeeks(_ n: Int) -> String { n <= 1 ? "每周" : "每\(n == 2 ? "两" : n == 3 ? "三" : "四")周" }

    /// 「做什么」下面的那一句：话里会换的两处；Codex 不认开头的 /
    static func schedulePromptNote(_ prompt: String, tool: String?) -> String? {
        let text = prompt.trimmingCharacters(in: .whitespacesAndNewlines)
        if tool == "codex", text.hasPrefix("/") { return "Codex 不认 / 开头的命令，会当成普通的一句话：要用技能，写 $ 加技能的名字" }
        var parts: [String] = []
        if text.contains("{新提交}") || text.contains("{commits}") { parts.append("{新提交} 会换成上次以来的提交，没有新提交这一次就不开会话") }
        if text.contains("{上次}") || text.contains("{last}") { parts.append("{上次} 会换成上次运行的时间") }
        return parts.isEmpty ? nil : parts.joined(separator: "；")
    }

    /// 一次运行的几件事，一行一件：什么时候、多久，哪个账号、为什么，在哪改的
    static func scheduleFacts(_ r: ScheduleRun, now: Double) -> [String] {
        var out: [String] = []
        if let at = r.beganEpoch ?? r.atEpoch ?? r.dueEpoch {
            let took = r.overEpoch.flatMap { o in r.beganEpoch.map { span(o - $0) } }
            let spent = took.map { "，用了" + ($0.hasPrefix("不") ? "" : " ") + $0 } ?? ""   // 用了 9 分钟、用了不到 1 分钟
            out.append("时间：" + pastTime(at, now: now) + spent + (r.manual ? "，手动运行" : ""))
        }
        if r.hidden {
            out.append("账号：" + scheduleUnseen + "，只看得到什么时候跑的、做得怎么样")
        } else if let a = r.accountName {
            out.append("账号：" + scheduleWho(a, plan: r.plan) + (r.tool.flatMap(cliProduct).map { "，" + $0 } ?? "") + (r.why.map { "，" + $0 } ?? ""))
        }
        if let d = r.dir { out.append("文件夹：" + d) }
        if let b = r.branch { out.append("分支：" + b + (r.files > 0 ? "，改了 \(r.files) 个文件" : "") + (r.fate.map { "，" + scheduleFate($0) } ?? "")) }
        return out
    }

    private static func scheduleFate(_ f: ScheduleFate) -> String {
        switch f {
        case .merged: return "已经合并"
        case .dropped: return "没有要"
        case .gone: return "分支已经没有了"
        }
    }

    /// 改动还没定的那一句
    static func scheduleDecide(_ r: ScheduleRun) -> String {
        "它改了 \(r.files) 个文件，在单独的分支里，还没有合并" + (r.onto.map { "到 \($0)" } ?? "") + "。合并只在那台电脑上，不推送。"
    }

    static let scheduleAuto = "自动挑"
    static let scheduleAutoNote = "先用快作废的、剩得多的额度；基础套餐（Claude Pro、ChatGPT Plus、Google AI Pro 这些）不用"
    static let scheduleBranch = "在单独的 git 分支里做"
    static let scheduleBranchNote = "不动你正在改的文件，做完后由你决定合并还是不要；文件夹不在 git 仓库里的直接在里面做"

    /// 「看看会用哪个」里的一个账号
    static func scheduleCandidate(_ c: ScheduleCandidate, first: Bool) -> String {
        (c.usable ? (first ? "会用：" : "其次：") : "不用：") + (c.hidden ? "一个" + scheduleUnseen + "的账号" : scheduleWho(c.name, plan: c.plan))
            + (c.why.isEmpty ? "" : "，" + c.why)
    }

    // MARK: 只有手机才有的

    /// 那台电脑让这台手机远程管理、不让它远程启动会话：能看、关、删、合并，不能加、改、现在就跑
    static let scheduleViewOnly = "电脑不允许这台手机远程启动会话，所以不能在这里新建、修改和运行。请在 Mac 上打开 cca App 的「远程会话」，在「已配对的机器」中为这台手机打开「允许远程启动」（或在终端运行 cca remote allow 手机名称 launch on）。"

    /// 几点是哪里的几点：手机和电脑可能不在一个时区
    static let scheduleClock = "几点照那台电脑的时间"

    /// 指定了一个这台手机看不到的账号（改的时候不动它就还是它）
    static let scheduleUnseenPick = "电脑上指定的账号"

    /// 看会用哪个账号，那台电脑还在一个个重新查额度、先回了一声：查到的它记着，再看一次就快了
    static let schedulePicksPending = "电脑还在查各个账号的额度，过一会儿再看一次"

    /// 更早的几次
    static func scheduleMore(_ n: Int) -> String { "更早的 \(n) 次没有列出来，在电脑上的 cca App 里看" }

    /// 那几台电脑上的 cca 还没有定时任务
    static func scheduleMissing(_ names: [String]) -> String {
        names.map { "「\($0)」" }.joined(separator: "、") + "上的 cca 更新到最新版以后，这里才有它的定时任务。"
    }

    /// 已经关了的那一页没有存成（原因接在后面）
    static func scheduleNotSaved(_ name: String) -> String { "定时任务「\(name)」没有保存：" }

    /// 请电脑做的哪一样（manageWhat）
    static func scheduleWhat(_ ask: ScheduleAsk) -> String {
        switch ask {
        case .list: return "读取定时任务"
        case .log: return "读取运行记录"
        case .pick: return "查看会用哪个账号"
        case .add: return "添加定时任务"
        case .edit: return "修改定时任务"
        case .turn(_, let on): return on ? "打开定时任务" : "关闭定时任务"
        case .remove: return "删除定时任务"
        case .run: return "运行定时任务"
        case .merge: return "合并改动"
        case .drop: return "删除改动"
        }
    }

    /// 弹层里「添加」「保存」现在点不了是差什么；都填好了是 nil
    static func scheduleLacks(name: String, prompt: String, template: Bool, place: Bool, days: Bool) -> String? {
        let n = name.unicodeScalars.count, p = prompt.unicodeScalars.count
        if n > ScheduleTask.nameMax { return "名字太长了：\(n) 个字（最多 \(ScheduleTask.nameMax) 个）" }
        if p > ScheduleTask.promptMax || prompt.utf8.count > ScheduleTask.promptBytes { return "交给会话的话太长了：\(p) 个字（最多 \(ScheduleTask.promptMax) 个）" }
        if name.isEmpty { return "写一个名字" }
        if prompt.isEmpty { return "写上到点以后交给会话的那句话" }
        if !template { return "选择一个会话模板" }
        if !place { return "选择在哪个项目里做" }
        if !days { return "选择星期几" }
        return nil
    }

    /// 在手机上点「合并」时先问的那一句（手机上看不到改了什么）
    static func scheduleMergeTitle(_ r: ScheduleRun) -> String { "合并「\(r.name)」的改动？" }

    /// 没要到、没做成：那台电脑说的原因。cca 自己说的原因本身就说全了，照它说
    static func scheduleFailure(_ ask: ScheduleAsk, code: String, text: String) -> String {
        switch code {
        case "no_launch": return scheduleViewOnly
        case "no_task": return "电脑上已没有这个定时任务，列表已刷新"
        case "no_run": return "电脑上已没有这次运行的记录，列表已刷新"
        case "no_template": return "这个模板已被删除。列表已刷新，请重新选择"
        case "no_account": return "选择的账号在电脑上已不存在（可能已删除或改了登录）。列表已刷新，请重新选择"
        case "denied", "rate", "running", "spawn", "bad", "host_consent", "changed": return manageFailure(.schedule(ask), code: code, text: text)
        default: return nonEmpty(text) ?? manageWhat(.schedule(ask)) + "失败，请稍后再试"
        }
    }
}
