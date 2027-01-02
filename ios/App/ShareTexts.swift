import CcaRemoteKit
import Foundation

// 会话共享的说法：上面一半和 Mac App 的 ShareTexts.swift 同名、一字不差（能做什么照 cca 的说法：只能看、能操作），下面是手机上才有的（会话那一行里的一句、
// 打开别人给的链接那几页）。Android 的 ui/ShareTexts.kt 照这一份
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

    static func shareAccess(control: Bool) -> String { control ? "能操作" : "只能看" }

    static func shareLife(_ l: ShareLife) -> String {
        switch l {
        case .end: return "到会话结束"
        case .halfHour: return "30 分钟"
        case .hour: return "1 小时"
        case .workday: return "8 小时"
        case .day: return "1 天"
        case .week: return "7 天"
        }
    }

    /// Team 里一台设备多久前来过：「在线」「3 小时前在线」「还没来过」
    static func shareSeen(_ age: Double?) -> String {
        guard let age else { return "还没来过" }
        return age < 180 ? "在线" : agoPhrase(age) + "在线"
    }

    /// 到什么时候：「到 15:30」「到 明天 09:00」「到会话结束」
    static func shareUntil(_ epoch: Double?, now: Double) -> String {
        epoch.map { "到 " + UsageText.backTime(epoch: $0, now: now) } ?? "到会话结束"
    }

    /// 共享给了谁：设备的名字；链接还没人打开的说一声
    static func shareName(_ s: SessionShare) -> String {
        s.waiting ? "还没人打开的链接" : nonEmpty(s.name) ?? String(s.id.prefix(8))
    }

    /// 它的第二行：「能操作 · 到会话结束 · 正在看」「Team 外面的 · 只能看 · 到 15:30」「只能看 · 15:30 以前有效」
    static func shareDetail(_ s: SessionShare, now: Double) -> String {
        if s.waiting {
            return [shareAccess(control: false), s.until.map { UsageText.backTime(epoch: $0, now: now) + " 以前有效" }].compactMap { $0 }.joined(separator: " · ")
        }
        return [s.outside ? "Team 外面的" : nil, shareAccess(control: s.control), shareUntil(s.until, now: now), s.watching ? "正在看" : nil]
            .compactMap { $0 }.joined(separator: " · ")
    }

    /// 别人共享给你的那一行：在哪台机器上、共享到什么时候：「小王的 MacBook · 共享到 15:30」
    static func sharedDetail(_ p: Peer, now: Double) -> String {
        [nonEmpty(p.name) ?? "另一台机器", "共享" + shareUntil(p.share?.until, now: now)].joined(separator: " · ")
    }

    /// 刚开好的链接下面那一句：还没人打开 / 谁打开了 / 作废了
    static func shareLinkState(_ s: SessionShare?, now: Double) -> String {
        guard let s else { return shareLinkGone }
        if s.waiting { return "还没人打开" + (s.until.map { "，\(UsageText.backTime(epoch: $0, now: now)) 以前有效" } ?? "") }
        return "「\(shareName(s))」打开了：只能看，\(shareUntil(s.until, now: now))"
    }

    // MARK: 手机上才有的

    static let shareNoList = "无法获取 Team 里的设备"
    /// 电脑回的看不懂（两边的版本对不上）
    static let shareUnreadable = "电脑回的内容无法识别，请把本 App 和电脑上的 cca 都更新到最新版"
    static let shareEnded = "这个会话已经结束了"
    /// 复制了链接
    static let shareCopied = "链接已复制：只发给要看的那个人"

    /// 设备太多，没都列出来
    static func shareMore(_ n: Int) -> String { "还有 \(n) 台没列出来：要共享给它们，请在电脑上操作" }

    /// 会话那一行里（共享着的）：给了几个（含还没人打开的链接）
    static func shareRow(_ n: Int) -> String { n > 1 ? "正在共享（\(n) 个）" : "正在共享" }

    /// 会话列表里只有别人共享来的（没配对过电脑）时底下那一句
    static let sharedOnlyFooter = "这里是别人共享给你的会话：只能看，到时间或者对方停止共享后就没有了。要看自己电脑上的会话，先和那台电脑配对。"
    /// 欢迎页、扫码那一页说的
    static let sharedScanHint = "别人把会话共享给你时，也是扫描对方的二维码，或者粘贴对方发来的链接。"
    /// 共享来的会话还没查到（正在查、没连上服务器）时的名字
    static let sharedSession = "共享的会话"

    static let openShareTitle = "打开共享的会话"

    static func openShareAsk(_ machine: String?) -> String {
        nonEmpty(machine).map { "打开「\($0)」共享给你的会话？" } ?? "打开别人共享给你的会话？"
    }

    static let openShareNote = "只能看，打不了字。这个链接只能一台设备打开：打开以后，别的手机、电脑就不能再用它了。"

    /// 正在打开的那一页：谁共享的、经哪台服务器
    static func openShareFrom(_ inv: PairInvite) -> String {
        "「\(nonEmpty(inv.machine) ?? "对方")」共享的会话，经 \(inv.server.host) 中转"
    }

    static func openShareDone(_ p: Peer) -> String { "已打开「\(p.name)」共享的会话" }

    /// 打开好了的那一页的说明：到什么时候、以后在哪里看
    static func openShareDoneNote(_ p: Peer, now: Double) -> String {
        "只能看，共享\(shareUntil(p.share?.until, now: now))。之后在「远程会话」的「\(shareGroup)」里可以再打开。"
    }

    static let openShareFailed = "没能打开"

    /// 「不再显示」以后底下说的
    static func sharedHidden(_ p: Peer) -> String { "已去掉「\(p.name)」共享给你的会话" }
}
