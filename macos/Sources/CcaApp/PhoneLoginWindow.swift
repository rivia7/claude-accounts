import AppKit
import SwiftUI
import UserNotifications

/// 在 iOS 设备上登录的窗口（PROTOCOL 4.15）：一次要几分钟，手机的画面和 cca 问的放在这里，主窗口照常用。关掉它登录照常进行，要人过来时它自己再出来；
/// 没登录成、做完了要提醒的，关掉就算看过了。什么时候打开、叫人、关掉由 AppModel 说（`hooks.phoneLogin`），这里管窗口和通知。
@MainActor
final class PhoneLoginWindow: NSObject, NSWindowDelegate {
    static let shared = PhoneLoginWindow()
    weak var model: AppModel?
    /// 截图模式：窗口放到别的后面，不抢焦点
    var quiet = false
    /// 开着的窗口（关掉就不留了，下次重新建）
    private(set) var window: NSWindow?
    private let picture = IOSPicture()
    private var asked = false

    /// 认得出是它：数主窗口、设置窗口的地方不算它（WindowOpener、截图）
    final class Frame: NSWindow {}
    static func owns(_ w: NSWindow) -> Bool { w is Frame }

    private static let frameName = "phone-login"
    private static let noteID = "cca.phone-login"

    func handle(_ signal: PhoneLoginSignal) {
        switch signal {
        case .show:
            withdrawNote()
            guard let w = open() else { return }
            if quiet { w.orderBack(nil) } else { WindowOpener.shared.show(w, now: { [weak self] in self?.window }) }
        case .attention(let notice):
            guard let w = open() else { return }
            if quiet { return w.orderBack(nil) }
            if NSApp.activationPolicy() != .regular { NSApp.setActivationPolicy(.regular) }
            if w.isMiniaturized { w.deminiaturize(nil) }
            w.orderFront(nil)   // 不要键盘：用户可能正在主窗口、别的 App 里打字
            guard !NSApp.isActive else { return }
            NSApp.requestUserAttention(.informationalRequest)
            post(notice)
        case .close(let notice):
            window?.close()
            withdrawNote()
            // 登录好了：主窗口上有一条提示，看不到它时弹通知
            if let notice, !NSApp.isActive || model?.mainVisible != true { post(notice) }
        }
    }

    // MARK: 窗口

    private func open() -> NSWindow? {
        guard let model, let login = model.phoneLogin else { return nil }
        if let window {   // 开着：上一次没登录成的那一页留着时又开了一次
            window.title = login.flow.handoff.title
            return window
        }
        let w = Frame(contentRect: NSRect(origin: .zero, size: PhoneLogin.windowSize),
                      styleMask: [.titled, .closable, .miniaturizable, .resizable], backing: .buffered, defer: false)
        w.title = login.flow.handoff.title
        w.isReleasedWhenClosed = false
        w.isRestorable = false
        w.contentMinSize = PhoneLogin.windowMinSize
        w.collectionBehavior = [.moveToActiveSpace, .fullScreenAuxiliary]   // 到用户现在的桌面上来；主窗口全屏时能放在它上面
        let host = NSHostingView(rootView: PhoneLoginView(picture: picture).environment(model))
        host.sizingOptions = []   // 多大由窗口定，不跟着里面的字变
        w.contentView = host
        w.delegate = self
        // 演示模式不记位置（也不照真的 App 记下的来）
        if model.isFixtureMode || !w.setFrameUsingName(Self.frameName) {
            let main = WindowOpener.shared.main
            let room = (main?.screen ?? NSScreen.main)?.visibleFrame ?? .zero
            w.setFrameOrigin(PhoneLogin.place(w.frame.size, beside: main?.frame, in: room))
        }
        if !model.isFixtureMode { w.setFrameAutosaveName(Self.frameName) }
        window = w
        return w
    }

    func windowWillClose(_ notification: Notification) {
        guard let w = window, notification.object as? NSWindow === w else { return }
        window = nil
        picture.show(nil, handsOn: false)   // 没人看着：画面断开，再打开时重新连
        w.setFrameAutosaveName("")
        DispatchQueue.main.async { w.contentView = nil }
        model?.closePhoneLogin()   // 只剩一页话的（没登录成、要提醒）：看过了；还在登录的不动
    }

    /// 要退出 cca 了，有账号正在 iOS 设备上登录：退不退（停掉登录，手机由 cca 自己锁屏）。已经在停的不用问
    static func confirmQuit(_ model: AppModel) -> Bool {
        guard model.phoneLoginRunning(), let login = model.phoneLogin, !login.flow.stopping else { return true }
        let alert = NSAlert()
        alert.messageText = Texts.phoneLoginLine(model.accountName(login.ref), .working, stopping: false)
        alert.informativeText = "现在退出，这次登录就停掉了。cca 会接着给手机锁屏。"
        alert.addButton(withTitle: "不退出")
        alert.addButton(withTitle: "停止登录并退出")
        NSApp.activate()
        return alert.runModal() == .alertSecondButtonReturn
    }

    // MARK: 通知

    /// 一次只有一条：新的换掉旧的
    private func post(_ n: PhoneLoginNotice) {
        guard let model, !model.isFixtureMode else { return }
        let content = UNMutableNotificationContent()
        content.title = n.title
        content.subtitle = n.subtitle
        content.body = n.body
        content.sound = .default
        content.userInfo = ["phoneLogin": true, "tool": n.account.tool.rawValue, "account": n.account.key]
        let request = UNNotificationRequest(identifier: Self.noteID, content: content, trigger: nil)
        let center = UNUserNotificationCenter.current()
        RemoteNotifier.installDelegate()
        if asked { return center.add(request) { _ in } }
        asked = true
        center.requestAuthorization(options: [.alert, .sound]) { ok, _ in
            if ok { DispatchQueue.main.async { center.add(request) { _ in } } }
        }
    }

    private func withdrawNote() {
        guard asked else { return }
        UNUserNotificationCenter.current().removeDeliveredNotifications(withIdentifiers: [Self.noteID])
    }

    /// 点了通知：还在登录、有话要看的打开这个窗口，已经登录好了的打开那个账号
    static func openFromNote(tool: String, key: String) {
        if let model = shared.model, model.phoneLogin != nil {
            model.showPhoneLogin()
        } else {
            UsageNotifier.open(tool: tool, key: key)
        }
    }
}

/// 窗口里：左边是手机（跟着窗口放大），右边是流程现在的这一页（宽不变，长了自己滚）。
private struct PhoneLoginView: View {
    /// 左边的手机照这两样：给看的画面、轮没轮到人操作
    private struct Phone: Equatable {
        var picture: ScreenEvent?
        var handsOn: Bool
    }

    @Environment(AppModel.self) private var model
    let picture: IOSPicture

    var body: some View {
        if let flow = model.phoneLogin?.flow {
            HStack(alignment: .top, spacing: PhoneLogin.gap) {
                IOSRemoteBox(session: picture.session,
                             idle: Texts.phonePictureIdle(why: flow.screen?.why, on: model.state?.config?.iosLogin?.screen ?? true,
                                                          had: flow.hadPicture, running: flow.isRunning),
                             label: flow.screen?.label)
                ScrollView {
                    FlowContent(flow: flow) { model.closePhoneLogin() }
                        .frame(maxWidth: .infinity, alignment: .leading)
                }
                .scrollBounceBehavior(.basedOnSize)
                .scrollClipDisabled()   // 玻璃按钮的影子不被切掉
                .frame(width: PhoneLogin.pageWidth)
            }
            .padding(PhoneLogin.margin)
            .onChange(of: Phone(picture: flow.picture, handsOn: flow.handsOn), initial: true) { _, now in
                picture.show(now.picture, handsOn: now.handsOn)
            }
        }
    }
}
