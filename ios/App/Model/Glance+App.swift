import CcaRemoteKit
import Foundation

// 写给小组件的那一份（ios/Glance 的 GlanceSnapshot）照总览的口径算：头条和前面的记号照 AccountMood（AccountsView 的 DeskMoodMark），
// 那句话是 Texts.mood，几条用量是 MiniUsage.rows（和总览卡片右边的小条一一对应）。AppModel.updateGlance 写、小组件只画

extension GlanceSnapshot {
    /// 官方账号（第三方 API 没有额度），几台电脑上的同一个账号只留一份（Pages.distinct，和用量统计页一样：留有用量的那一份）
    init(_ rows: [HostedAccount], taken: Date) {
        let now = taken.timeIntervalSince1970
        let one = Pages.distinct(rows.filter { !$0.account.isAPI }) { $0.account.usage != nil }
        self.init(taken: taken, accounts: one.map { GlanceAccount($0, now: now) })
    }
}

extension GlanceAccount {
    init(_ r: HostedAccount, now: Double) {
        let a = r.account
        let mood = AccountMood(a, now: now)
        // 额度用完的：到了恢复的时候（用完的窗口里最晚重置的那个）小组件换成那时的样子（数据还是这一份，只是过了重置时间）
        var later: GlanceState?
        if case .usedUp(let until?) = mood.trouble, until > now {
            later = GlanceState(AccountMood(a, now: until + 1), now: until + 1, from: Date(timeIntervalSince1970: until))
        }
        self.init(pid: r.peer.pid, account: a.id, tool: a.tool, name: a.name, badge: a.badge, color: a.color, busy: a.busy,
                  state: GlanceState(mood, now: now), later: later,
                  meters: a.usage.map { u in MiniUsage.rows(u, now: now).map { GlanceMeter($0, stale: u.stale) } } ?? [])
    }
}

extension GlanceState {
    init(_ m: AccountMood, now: Double, from: Date? = nil) {
        self.init(from: from, line: Texts.mood(m, now: now), mark: GlanceMark(m), useFirst: m.useFirst != nil)
    }
}

extension GlanceMark {
    /// 和总览卡片上那句话前面的一样（AccountsView 的 DeskMoodMark）：有问题时是问题的颜色，在用、没问题是绿点
    init(_ m: AccountMood) {
        switch m.trouble {
        case .usedUp?: self = .usedUp
        case .loggedOut?: self = .loggedOut
        case .wrongAccount?, .expired?, .wrongNode?: self = .warn
        case .exit?, .portClosed?: self = .bad
        case nil: self = m.busy ? .busy : .none
        }
    }
}

extension GlanceMeter {
    init(_ r: MiniUsage.Row, stale: Bool) {
        self.init(label: r.label, percent: r.window?.utilization, resets: r.window?.resetsEpoch.map { Date(timeIntervalSince1970: $0) },
                  reset: r.window?.reset ?? false, stale: stale)
    }
}
