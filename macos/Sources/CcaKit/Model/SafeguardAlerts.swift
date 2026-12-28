import Foundation

/// 触发 SafeGuard 的通知（App 自己弹的，CcaApp 的 SafeguardNotifier 弹；要不要是 cca 的 `config.risk.safeguard`）：一个账号到了 cca 说该弹的那一次
/// （`alert_epoch`：第 1、2、4、8 级，docs/dev/risk.md「SafeGuard」）、建议停的时候还没过，弹一条。同一次只弹一次，弹过的记着（App 的设置里）。
/// 和 cca 推给配对的手机的（cli/src/cmd/remote/status.rs 的 slow_plan）是同一个规则
struct SafeguardAlerts: Equatable, Codable {
    /// 要弹的一条
    struct Note: Equatable {
        let account: AccountRef
        /// 认账号（Account.stableID，改别名不变）
        let stable: String
        let name: String
        let today: Int
        let untilEpoch: Double
        let alertEpoch: Double

        /// 通知的标识：同一个账号只留最新的一条
        var identifier: String { "cca.safeguard.\(stable)" }
    }

    /// 账号 → 弹过的那一次触发的时间
    var memo: [String: Double] = [:]

    /// 照现在的状态看要弹的，记下弹过的。总：顶层的 safeguard；没有它、关着提醒时不弹（也不记：打开以后还在建议停的会弹一条）
    mutating func update(_ accounts: [Account], total: StateSafeguard?, now: Double) -> [Note] {
        guard let total, total.warn else { return [] }
        var out: [Note] = []
        for a in accounts {
            guard let g = a.safeguard, let alert = g.alertEpoch, let until = g.pausedUntil(now: now) else { continue }
            if let done = memo[a.stableID], done >= alert - 0.5 { continue }
            memo[a.stableID] = alert
            out.append(Note(account: a.ref, stable: a.stableID, name: a.displayName, today: total.counts(g.counts, now: now).today,
                            untilEpoch: until, alertEpoch: alert))
        }
        return out
    }
}
