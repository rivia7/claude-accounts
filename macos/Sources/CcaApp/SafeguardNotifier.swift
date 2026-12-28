import AppKit
import UserNotifications

/// 触发 SafeGuard 的通知：照 CcaKit 的 SafeguardAlerts，cca 说该弹的那一次弹一条（「触发了 SafeGuard」「今天第 2 次，建议停到 16:00 再用」），
/// 点它打开那个账号。开关是 cca 的（「触发 SafeGuard 后提醒」），这里只记弹过哪一次；演示模式不弹
@MainActor
final class SafeguardNotifier {
    static let shared = SafeguardNotifier()

    weak var model: AppModel?
    private var alerts: SafeguardAlerts?
    private var asked = false

    private static let memoKey = "safeguard.notes.memo"

    /// 账号的状态可能变了（AppModel 的 hooks.accountsChanged）
    func check() {
        guard let model, !model.isFixtureMode, model.phase == .ready, model.safeguardAvailable else { return }
        let now = Date().timeIntervalSince1970
        var a = alerts ?? Self.load()
        let notes = a.update(model.accounts(.claude), total: model.state?.safeguard, now: now)
        if a != alerts {
            alerts = a
            UserDefaults.standard.set(try? JSONEncoder().encode(a), forKey: Self.memoKey)
        }
        guard !notes.isEmpty else { return }
        let requests = notes.map { Self.request($0, now: now) }
        let center = UNUserNotificationCenter.current()
        RemoteNotifier.installDelegate()
        let send = { for r in requests { center.add(r) { _ in } } }
        if asked { return send() }
        asked = true
        center.requestAuthorization(options: [.alert, .sound]) { ok, _ in
            if ok { DispatchQueue.main.async { send() } }
        }
    }

    private static func request(_ n: SafeguardAlerts.Note, now: Double) -> UNNotificationRequest {
        let t = Texts.safeguardNote(n, now: now)
        let content = UNMutableNotificationContent()
        content.title = t.title
        content.subtitle = t.subtitle
        content.body = t.body
        content.sound = .default
        content.threadIdentifier = "usage:" + n.account.description   // 和同一个账号的额度通知叠在一起
        content.userInfo = ["tool": n.account.tool.rawValue, "account": n.account.key]   // 点了打开账号（UsageNotifier.open）
        return UNNotificationRequest(identifier: n.identifier, content: content, trigger: nil)
    }

    private static func load() -> SafeguardAlerts {
        UserDefaults.standard.data(forKey: memoKey).flatMap { try? JSONDecoder().decode(SafeguardAlerts.self, from: $0) } ?? SafeguardAlerts()
    }
}
