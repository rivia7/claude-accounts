import Foundation

/// 小组件的样子用的一份（加小组件时的预览、还没取到数据时系统画的占位：系统把字画成灰条）：几个说明用的账号，不是谁的真账号
enum GlanceSample {
    static func snapshot(now: Date = Date()) -> GlanceSnapshot {
        func meter(_ label: String, _ p: Double, hours: Double) -> GlanceMeter {
            GlanceMeter(label: label, percent: p, resets: now.addingTimeInterval(hours * 3600), stale: false)
        }
        func account(_ n: Int, _ tool: String, _ name: String, _ badge: String, _ color: String, busy: Bool, line: String,
                     mark: GlanceMark, meters: [GlanceMeter]) -> GlanceAccount {
            GlanceAccount(pid: "sample", account: "\(n)", tool: tool, name: name, badge: badge, color: color, busy: busy,
                          state: GlanceState(line: line, mark: mark, useFirst: false), meters: meters)
        }
        return GlanceSnapshot(taken: now.addingTimeInterval(-120), accounts: [
            account(1, "claude", "工作", "工", "#5B7CFA", busy: true, line: "在用", mark: .busy,
                    meters: [meter("5h", 42, hours: 2), meter("周", 63, hours: 50)]),
            account(2, "claude", "个人", "个", "#2BB3A3", busy: false, line: "空闲", mark: .none,
                    meters: [meter("5h", 8, hours: 4), meter("周", 21, hours: 100)]),
            account(3, "claude", "备用", "备", "#E0A030", busy: false, line: "额度已用完，16:00 恢复", mark: .usedUp,
                    meters: [meter("5h", 100, hours: 1), meter("周", 77, hours: 30)]),
            account(4, "codex", "工作", "工", "#5B7CFA", busy: false, line: "空闲", mark: .none,
                    meters: [meter("5h", 12, hours: 3), meter("周", 35, hours: 70)]),
            account(5, "agy", "工作", "工", "#5B7CFA", busy: false, line: "空闲", mark: .none,
                    meters: [meter("5h", 0, hours: 5), meter("周", 18, hours: 90)]),
        ])
    }
}
