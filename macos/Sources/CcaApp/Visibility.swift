import AppKit
import SwiftUI

/// 报告所在窗口看不看得见（遮挡状态、最小化、关闭、成为 / 不再是主窗口时重新算）。
/// 主窗口和菜单栏面板各放一个：AppModel 只在看得见时跑定时器、读 live。
struct WindowObserver: NSViewRepresentable {
    /// 所在的窗口换了（菜单栏面板要记下自己的窗口，好在主窗口出来时收起）。
    var onWindow: ((NSWindow?) -> Void)?
    /// 窗口关了（不是被挡住、最小化）：主窗口用它断开没人看着的终端。
    var onClose: (() -> Void)?
    let onChange: (Bool) -> Void

    func makeNSView(context: Context) -> ObserverView {
        let v = ObserverView()
        v.onChange = onChange
        v.onWindow = onWindow
        v.onClose = onClose
        return v
    }

    func updateNSView(_ v: ObserverView, context: Context) {
        v.onChange = onChange
        v.onWindow = onWindow
        v.onClose = onClose
    }

    static func dismantleNSView(_ v: ObserverView, coordinator: ()) {
        v.stop()
    }
}

final class ObserverView: NSView {
    var onChange: ((Bool) -> Void)?
    var onWindow: ((NSWindow?) -> Void)?
    var onClose: (() -> Void)?
    private var tokens: [NSObjectProtocol] = []
    private var last: Bool?

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        stopObserving()
        onWindow?(window)
        guard let w = window else {
            report(false)
            return
        }
        let nc = NotificationCenter.default
        let names: [Notification.Name] = [NSWindow.didChangeOcclusionStateNotification, NSWindow.willCloseNotification,
                                          NSWindow.didMiniaturizeNotification, NSWindow.didDeminiaturizeNotification,
                                          NSWindow.didBecomeKeyNotification, NSWindow.didResignKeyNotification,
                                          NSWindow.didChangeScreenNotification]
        for name in names {
            tokens.append(nc.addObserver(forName: name, object: w, queue: .main) { [weak self] note in
                let closing = note.name == NSWindow.willCloseNotification
                MainActor.assumeIsolated {
                    self?.evaluate(closing: closing)
                    if closing { self?.onClose?() }
                }
            })
        }
        evaluate(closing: false)
    }

    func stop() {
        stopObserving()
        report(false)
    }

    private func stopObserving() {
        for t in tokens { NotificationCenter.default.removeObserver(t) }
        tokens.removeAll()
    }

    private func evaluate(closing: Bool) {
        guard let w = window else {
            report(false)
            return
        }
        report(!closing && w.isVisible && !w.isMiniaturized && w.occlusionState.contains(.visible))
    }

    private func report(_ v: Bool) {
        guard v != last else { return }
        last = v
        onChange?(v)
    }

    deinit {
        for t in tokens { NotificationCenter.default.removeObserver(t) }
    }
}

/// 持续的动画（侧栏里最高档头像的光晕流动、总览的插画）能不能走：所在的窗口 / 面板看得见，而且没开“减少动态效果”。
/// 主窗口和菜单栏面板的根上各设一次（motionScope），下面的视图只读它；没设的地方（截图、教程的示意图）是 false，不动。
private struct MotionAllowedKey: EnvironmentKey {
    static let defaultValue = false
}

extension EnvironmentValues {
    var motionAllowed: Bool {
        get { self[MotionAllowedKey.self] }
        set { self[MotionAllowedKey.self] = newValue }
    }
}

extension View {
    /// 按这个窗口看不看得见（AppModel 的 mainVisible / panelVisible）设 motionAllowed
    func motionScope(_ visible: KeyPath<AppModel, Bool>) -> some View {
        modifier(MotionScope(visible: visible))
    }
}

/// 单独一层：窗口变得看得见 / 看不见时只有它和读 motionAllowed 的视图重算，不连累整个窗口。
private struct MotionScope: ViewModifier {
    @Environment(AppModel.self) private var model
    @Environment(\.accessibilityReduceMotion) private var reduceMotion
    let visible: KeyPath<AppModel, Bool>

    func body(content: Content) -> some View {
        content.environment(\.motionAllowed, model[keyPath: visible] && !reduceMotion)
    }
}

/// 一次性的动画（展开细节、换一页、提示出现）也只在 motionAllowed 时走：不然照样改，只是不带动画
/// （开了「减少动态效果」、窗口看不见、截图）。allowed 是视图从环境里读的 motionAllowed
func withMotion<Result>(_ allowed: Bool, _ animation: Animation = .snappy, _ body: () throws -> Result) rethrows -> Result {
    try withAnimation(allowed ? animation : nil, body)
}

extension View {
    /// `.animation(_:value:)`，只在 motionAllowed 时带动画
    func motionAnimation<V: Equatable>(_ animation: Animation = .snappy, value: V) -> some View {
        modifier(MotionAnimation(animation: animation, value: value))
    }
}

private struct MotionAnimation<V: Equatable>: ViewModifier {
    @Environment(\.motionAllowed) private var allowed
    let animation: Animation
    let value: V

    func body(content: Content) -> some View {
        content.animation(allowed ? animation : nil, value: value)
    }
}

/// 主窗口、在 iOS 设备上登录的窗口的开和关，连带 App 是普通 App（有 Dock 图标）还是在后台（只有菜单栏图标）。
/// 打开主窗口的办法：SwiftUI 的 openWindow 只能从视图里拿到，主窗口和菜单栏面板出现时登记。
@MainActor
final class WindowOpener {
    static let shared = WindowOpener()
    var open: (() -> Void)?
    /// 菜单栏面板的窗口和 SwiftUI 收起它的办法（面板出现时登记）。
    weak var panel: NSWindow?
    var dismissPanel: (() -> Void)?

    /// 占着 Dock 图标的窗口：主窗口、设置、在 iOS 设备上登录的（菜单栏面板、弹层、对话框不算）。
    private var windows: [NSWindow] {
        NSApp.windows.filter { $0.styleMask.contains(.titled) && !($0 is NSPanel) && $0.sheetParent == nil && ($0.isVisible || $0.isMiniaturized) }
    }

    /// 开着的主窗口（缩到 Dock 里的也算）
    var main: NSWindow? {
        windows.first { !PhoneLoginWindow.owns($0) && $0.identifier?.rawValue.contains("Settings") != true }
    }

    func showMain() {
        bringForward({ [weak self] in self?.main }) {
            if let open {
                open()
            } else if let w = NSApp.windows.first(where: { $0.canBecomeMain && !($0 is NSPanel) && !PhoneLoginWindow.owns($0) }) {
                w.makeKeyAndOrderFront(nil)
            }
        }
    }

    /// 自己建的窗口（在 iOS 设备上登录的）放到最前面。now：稍后再放一次时是哪个窗口（这期间关掉了就没有）
    func show(_ w: NSWindow, now: @escaping () -> NSWindow?) {
        bringForward(now) {
            if w.isMiniaturized { w.deminiaturize(nil) }
            w.makeKeyAndOrderFront(nil)
        }
    }

    private func bringForward(_ window: @escaping () -> NSWindow?, opening: () -> Void) {
        hidePanel()
        let fromBackground = NSApp.activationPolicy() != .regular
        if fromBackground { NSApp.setActivationPolicy(.regular) }
        NSApp.activate()
        opening()
        guard fromBackground else { return }
        // 刚换成普通 App 时激活不一定马上生效，窗口又是新建的：稍等再激活一次，把窗口放到最前面，免得压在别的 App 下面
        Task {
            try? await Task.sleep(nanoseconds: 150_000_000)
            NSApp.activate()
            let w = window()
            w?.makeKeyAndOrderFront(nil)
            w?.orderFrontRegardless()
        }
    }

    /// 主窗口要出来了，菜单栏面板收起来。先走 SwiftUI 自己的收起；还开着时像再点一下菜单栏图标那样收起；
    /// 最后才直接关窗口（只关窗口的话 SwiftUI 还以为面板开着，下次点图标要点两下）。
    private func hidePanel() {
        guard let panel, panel.isVisible else { return }
        dismissPanel?()
        Task { [weak self] in
            try? await Task.sleep(nanoseconds: 120_000_000)
            guard panel.isVisible else { return }
            self?.statusButtons.first { $0.state == .on }?.performClick(nil)
            try? await Task.sleep(nanoseconds: 120_000_000)
            if panel.isVisible { panel.close() }
        }
    }

    /// 菜单栏图标的按钮（每块屏幕一个）。
    private var statusButtons: [NSStatusBarButton] {
        func find(_ v: NSView?) -> NSStatusBarButton? {
            guard let v else { return nil }
            if let b = v as? NSStatusBarButton { return b }
            return v.subviews.lazy.compactMap(find).first
        }
        return NSApp.windows.filter { String(describing: type(of: $0)).contains("NSStatusBar") }.compactMap { find($0.contentView) }
    }

    /// 回到后台。窗口上还挂着弹层（问题没答完之类）时不关，和点窗口的关闭按钮一样要先处理它：切回来让用户看到。在 iOS 设备上登录的照常进行。
    func toBackground() {
        let open = windows
        if let busy = open.first(where: { $0.attachedSheet != nil }) {
            NSApp.activate()
            busy.makeKeyAndOrderFront(nil)
            return
        }
        open.forEach { $0.close() }
    }

    /// 最后一个窗口关掉了：收起 Dock 图标。
    func windowWillClose(_ window: NSWindow) {
        guard windows.contains(window), windows.count == 1, NSApp.activationPolicy() == .regular else { return }
        NSApp.setActivationPolicy(.accessory)
    }
}

/// 退出分两种：真的退出（菜单栏面板和应用菜单的“退出”、更新后重新打开、注销关机）和“不看了”（Dock 里的“退出”、⌘Q），后一种只回到后台。
/// 没有 Dock 图标时收到的退出请求（脚本、活动监视器）无所谓回到后台，照办。客户端更新等着「App管理」的权限时（PROTOCOL 8 的 `needs`），
/// 别的进程发来的退出请求也照办：系统设置的「退出并重新打开」要 cca 真的退出，权限才生效、才重新打开得了。
@MainActor
enum AppExit {
    private static var confirmed = false
    /// 系统要注销、重启、关机了。
    static var systemEnding = false

    static func quit() {
        confirmed = true
        NSApp.terminate(nil)
        confirmed = false   // 走到这里是没退成（窗口上挂着弹层时 AppKit 不让退出）：这次不算数，免得下次 Dock 里的“退出”真的退出
    }

    static func shouldExit(policy: NSApplication.ActivationPolicy, event: NSAppleEventDescriptor?, permissionPending: Bool = false) -> Bool {
        confirmed || systemEnding || policy != .regular || systemQuit(event) || (permissionPending && quitFromElsewhere(event))
    }

    /// 别的进程发来的退出事件，不是 Dock 里的“退出”（那个只回到后台）。看不出是谁发的也算别的进程
    static func quitFromElsewhere(_ event: NSAppleEventDescriptor?) -> Bool {
        guard let event, event.eventClass == AEEventClass(kCoreEventClass), event.eventID == AEEventID(kAEQuitApplication) else { return false }
        guard let pid = event.attributeDescriptor(forKeyword: AEKeyword(keySenderPIDAttr))?.int32Value, pid > 0 else { return true }
        return NSRunningApplication(processIdentifier: pid)?.bundleIdentifier != "com.apple.dock"
    }

    /// 为了让「App管理」的权限生效退出的：记下时间，系统设置重新打开 cca 时直接回到「客户端更新」页（AppDelegate 启动时取）
    private static let reopenKey = "reopen.clientUpdates"

    static func markReopen() {
        UserDefaults.standard.set(Date().timeIntervalSince1970, forKey: reopenKey)
    }

    /// 刚才是不是为这个退出的（10 分钟以内）；看过就清掉
    static func takeReopen() -> Bool {
        let at = UserDefaults.standard.double(forKey: reopenKey)
        guard at > 0 else { return false }
        UserDefaults.standard.removeObject(forKey: reopenKey)
        return Date().timeIntervalSince1970 - at < 600
    }

    /// 注销、重启、关机发来的退出事件里写着原因；拦住它们，系统会说 cca 中断了关机。
    static func systemQuit(_ event: NSAppleEventDescriptor?) -> Bool {
        let reason = event?.attributeDescriptor(forKeyword: AEKeyword(kAEQuitReason)) ?? event?.paramDescriptor(forKeyword: AEKeyword(kAEQuitReason))
        guard let code = reason?.enumCodeValue else { return false }
        return [kAELogOut, kAEReallyLogOut, kAEShowRestartDialog, kAERestart, kAEShowShutdownDialog, kAEShutDown].contains(code)
    }
}
