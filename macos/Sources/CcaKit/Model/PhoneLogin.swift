import Foundation

/// 在 iOS 设备上登录的那一次（AppModel.phoneLogin）：哪个账号，问答走到哪了。
struct PhoneLogin: Equatable {
    /// cca 在做什么（账号旁边、菜单栏面板里照它写）
    enum Step: Sendable, Equatable {
        /// 在手机上操作
        case working
        /// 停下来在等人：问了一页（人机验证、请不请 Gemini、贴授权码）
        case waiting
        /// 用户停的：给手机锁屏、收尾
        case stopping
    }

    let ref: AccountRef
    let flow: FlowModel
    let started = Date()

    /// 已经结束了（没登录成、做完了要提醒，窗口里只剩那一页话）是 nil
    @MainActor var step: Step? {
        guard flow.isRunning else { return nil }
        if flow.stopping { return .stopping }
        return flow.phase == .working ? .working : .waiting
    }

    static func == (a: PhoneLogin, b: PhoneLogin) -> Bool { a.ref == b.ref && a.flow == b.flow }

    // MARK: 窗口多大、放在哪

    static let margin: CGFloat = 22
    static let gap: CGFloat = 22
    /// 右边那一页的宽（左边的手机用剩下的）
    static let pageWidth: CGFloat = 372
    /// 里面多大：头一次打开、最小（手机的画面还有 244 × 434）
    static let windowSize = CGSize(width: 730, height: 642)
    static let windowMinSize = CGSize(width: 682, height: 556)

    /// 头一次打开放在哪（屏幕的坐标，左下角是原点）：主窗口右边，放不下放左边，和它顶上对齐；两边都放不下就靠屏幕右边、往下错开一点，露出主窗口的
    /// 标题。没有主窗口时在屏幕中间
    static func place(_ size: CGSize, beside main: CGRect?, in room: CGRect) -> CGPoint {
        guard let main else { return CGPoint(x: room.midX - size.width / 2, y: room.midY - size.height / 2) }
        let gap: CGFloat = 12
        var at = CGPoint(x: main.maxX + gap, y: main.maxY - size.height)
        if at.x + size.width > room.maxX {
            at.x = main.minX - gap - size.width
            if at.x < room.minX { at = CGPoint(x: room.maxX - size.width, y: at.y - 44) }
        }
        at.x = max(room.minX, at.x)
        at.y = max(room.minY, min(at.y, room.maxY - size.height))
        return at
    }
}

/// 在 iOS 设备上登录的窗口要做什么（AppHooks.phoneLogin；App 里是 PhoneLoginWindow）。
enum PhoneLoginSignal: Equatable, Sendable {
    /// 用户要看它（开始登录、点了「显示窗口」）：打开，放到最前面
    case show
    /// 要人过来（停下来问、没登录成、做完了要提醒）：露出来，但不把键盘从正在用的窗口里抢走；App 不在最前面时另外弹一条通知
    case attention(PhoneLoginNotice)
    /// 完了：关掉。登录好了的带着一句话，看不到主窗口上的提示时弹成通知
    case close(PhoneLoginNotice?)
}

/// 在 iOS 设备上登录的通知：字和点了打开哪个账号。
struct PhoneLoginNotice: Equatable, Sendable {
    var account: AccountRef
    var title: String
    var subtitle: String
    var body: String
}
