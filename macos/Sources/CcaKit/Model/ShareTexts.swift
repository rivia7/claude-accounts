import Foundation

// 会话共享的说法（PROTOCOL 9.7）：`share` 开头的在 iPhone、Android 的 `Texts` 里也有同名的，一字不差（那里说的是配对的电脑上的会话）。
// 能做什么照 cca 的说法：只能看、能操作。
extension Texts {
    static let shareMenu = "共享…"
    static let shareTitle = "共享会话"
    static let shareAbout = "对方看到的就是这个会话的终端，看不到别的会话。内容端到端加密，服务器看不到；随时可以停止，会话结束后也就没有了。"
    static let shareInside = "Team 里的设备"
    static let shareOutside = "Team 外面的人"
    static let shareOutsideAbout = "给一个链接，对方只能看，打不了字。10 分钟内有效，只能一台设备打开：手机用 cca App 扫码，电脑在 cca 里粘贴链接，都不用加入 Team。"
    static let shareNoMembers = "这个 Team 里还没有别的设备"
    static let shareViewNote = "看得到终端里的内容，打不了字"
    static let shareControlNote = "对方打的字和你自己打的一样，能让它改文件、跑命令；共享前会先问你一次"
    static let shareNow = "正在共享"
    static let shareStop = "停止共享"
    static let shareGroup = "共享给你的"
    static let shareHide = "不再显示"
    static let shareLinkGone = "这个链接已经作废了"

    static func shareAccess(_ a: RemoteAccess) -> String { a == .control ? "能操作" : "只能看" }

    static func shareLife(_ l: RemoteShareLife) -> String {
        switch l {
        case .end: return "到会话结束"
        case .halfHour: return "30 分钟"
        case .hour: return "1 小时"
        case .workday: return "8 小时"
        case .day: return "1 天"
        case .week: return "7 天"
        }
    }

    /// Team 里一台设备多久前来过：「在线」「3 小时前在线」「还没来过」（和 `cca remote share` 一样）
    static func shareSeen(_ age: Double?) -> String {
        guard let age else { return "还没来过" }
        return age < 180 ? "在线" : ago(age) + "前在线"
    }

    /// 以后的某个时刻：今天的写几点，明天的写「明天 09:00」，再远写星期几（最远 7 天）
    static func shareTime(_ epoch: Double, now: Double, calendar: Calendar = .current) -> String {
        let d = Date(timeIntervalSince1970: epoch), n = Date(timeIntervalSince1970: now)
        let days = calendar.dateComponents([.day], from: calendar.startOfDay(for: n), to: calendar.startOfDay(for: d)).day ?? 0
        if days <= 0 { return clock(epoch, calendar: calendar) }
        return days == 1 ? "明天 " + clock(epoch, calendar: calendar) : weekdayTime(epoch, calendar: calendar)
    }

    /// 到什么时候：「到 15:30」「到会话结束」
    static func shareUntil(_ epoch: Double?, now: Double, calendar: Calendar = .current) -> String {
        epoch.map { "到 " + shareTime($0, now: now, calendar: calendar) } ?? "到会话结束"
    }

    /// 共享给了谁：设备的名字；链接还没人打开的说一声
    static func shareName(_ s: RemoteShare) -> String {
        s.waiting ? "还没人打开的链接" : nonEmpty(s.name) ?? String(s.id.prefix(8))
    }

    /// 它的第二行：「能操作 · 到会话结束 · 正在看」「Team 外面的 · 只能看 · 到 15:30」「只能看 · 15:30 以前有效」
    static func shareDetail(_ s: RemoteShare, now: Double, calendar: Calendar = .current) -> String {
        if s.waiting {
            return [shareAccess(s.access), s.untilEpoch.map { shareTime($0, now: now, calendar: calendar) + " 以前有效" }].compactMap { $0 }.joined(separator: " · ")
        }
        return [s.kind == .link ? "Team 外面的" : nil, shareAccess(s.access), shareUntil(s.untilEpoch, now: now, calendar: calendar), s.watching ? "正在看" : nil]
            .compactMap { $0 }.joined(separator: " · ")
    }

    /// 会话底下那一行：「共享给「MacBook」（能操作，正在看）、「小王的 iPhone」（只能看），另有 1 个链接还没人打开」
    static func shareLine(_ all: [RemoteShare]) -> String {
        let who = all.filter { !$0.waiting }.map { "「\(shareName($0))」（\(shareAccess($0.access))\($0.watching ? "，正在看" : "")）" }
        let waiting = all.filter(\.waiting).count
        if who.isEmpty { return waiting > 1 ? "\(waiting) 个共享链接还没人打开" : "共享链接还没人打开" }
        return "共享给" + who.joined(separator: "、") + (waiting > 0 ? "，另有 \(waiting) 个链接还没人打开" : "")
    }

    /// 别人共享给你的那一行：在哪台机器上、共享到什么时候：「小王的 MacBook · 共享到 15:30」
    static func sharedDetail(_ s: RemoteSession, _ shared: RemoteShared, now: Double, calendar: Calendar = .current) -> String {
        [nonEmpty(s.machine) ?? "另一台机器", "共享" + shareUntil(shared.untilEpoch, now: now, calendar: calendar)].joined(separator: " · ")
    }

    /// 刚开好的链接下面那一句：还没人打开 / 谁打开了 / 作废了
    static func shareLinkState(_ s: RemoteShare?, now: Double, calendar: Calendar = .current) -> String {
        guard let s else { return shareLinkGone }
        if s.waiting { return "还没人打开" + (s.untilEpoch.map { "，\(shareTime($0, now: now, calendar: calendar)) 以前有效" } ?? "") }
        return "「\(shareName(s))」打开了：只能看，\(shareUntil(s.untilEpoch, now: now, calendar: calendar))"
    }
}
