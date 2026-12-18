import AppKit

/// 同一时间只开一份 cca App（规矩写在 CcaKit 的 AppCopies）：启动时让给该留下的那一份（`handOver`）；cca 装的那一份开着时，
/// 看着别处的另一份开没开着、还在不在，告诉 AppModel（窗口顶上提示），照用户点的请它退出、移到废纸篓。
/// 开发、演示、截图用的不管：cca 用 CCA_GUI_CCA 打开的、macos/build 里编出来的、演示数据。
@MainActor
final class CopyWatch {
    nonisolated private static let id = Bundle.main.bundleIdentifier ?? ""
    /// cca 装的那一份（cca 的 GUI_APP，换路径用一样的环境变量）、自己是哪一份
    nonisolated private static let installed = AppCopies.canonical(
        nonEmpty(ProcessInfo.processInfo.environment["CCA_GUI_APP"]) ?? NSHomeDirectory() + "/Applications/cca.app")
    nonisolated private static let me = AppCopies.canonical(Bundle.main.bundlePath)
    nonisolated static let applies: Bool = {
        let env = ProcessInfo.processInfo.environment
        return !id.isEmpty && me.hasSuffix(".app") && !AppCopies.isDevBuild(me)
            && nonEmpty(env["CCA_GUI_CCA"]) == nil && nonEmpty(env["CCA_GUI_FIXTURES"]) == nil
    }()

    /// 入口里调用（还没有 NSApplication，菜单栏图标、窗口都没有）：该让给另一份时打开它，返回 true，调用的就退出。
    /// 看到那一份真的开着了才让：打不开、没起来时这一份照常用
    nonisolated static func handOver() -> Bool {
        guard applies else { return false }
        let mine = AppCopies.Running(path: me, pid: getpid(), started: startTime(getpid()) ?? Date().timeIntervalSince1970)
        switch AppCopies.launch(me: mine, installed: installed, installedExists: AppCopies.bundleID(installed) == id, running: running()) {
        case .stay:
            return false
        case .leave(let pid):
            NSRunningApplication(processIdentifier: pid)?.activate()
            return true
        case .open(let path):
            guard open(path) else { return false }
            for _ in 0..<100 {   // 最多等 5 秒
                if running().contains(where: { $0.path == path }) { return true }
                usleep(50_000)
            }
            return false
        }
    }

    /// 和直接打开那一份一样：自己收到的参数交给它；已经开着时它收到“重新打开”，显示主窗口
    nonisolated private static func open(_ path: String) -> Bool {
        let p = Process()
        p.executableURL = URL(fileURLWithPath: "/usr/bin/open")
        p.arguments = [path, "--args"] + CommandLine.arguments.dropFirst()
        do { try p.run() } catch { return false }
        p.waitUntilExit()
        return p.terminationStatus == 0
    }

    /// 开着的别的几份。刚退出的系统还列一会儿：进程已经没有了的不算
    nonisolated private static func running() -> [AppCopies.Running] {
        NSRunningApplication.runningApplications(withBundleIdentifier: id).compactMap { a in
            guard a.processIdentifier != getpid(), let url = a.bundleURL, let t = startTime(a.processIdentifier) else { return nil }
            return AppCopies.Running(path: AppCopies.canonical(url.path), pid: a.processIdentifier, started: t)
        }
    }

    /// 这个进程什么时候起的（Unix 秒）；没有这个进程时是 nil
    nonisolated private static func startTime(_ pid: pid_t) -> TimeInterval? {
        var info = proc_bsdinfo()
        let size = Int32(MemoryLayout<proc_bsdinfo>.size)
        guard proc_pidinfo(pid, PROC_PIDTBSDINFO, 0, &info, size) == size else { return nil }
        return TimeInterval(info.pbi_start_tvsec) + TimeInterval(info.pbi_start_tvusec) / 1_000_000
    }

    private let model: AppModel
    private var observation: NSKeyValueObservation?
    /// 这次运行期间见过开着的：退出以后还留在那里的也提示
    private var seen: Set<String> = []
    private var pending: Task<Void, Never>?

    init(model: AppModel) {
        self.model = model
        model.hooks.quitCopy = { [weak self] in await self?.quit($0) ?? true }
        model.hooks.trashCopy = { [weak self] in await self?.trash($0) ?? true }
        // cca App 没有 Dock 图标（LSUIElement）：它的启动、退出系统不发通知，只能看这个列表
        observation = NSWorkspace.shared.observe(\.runningApplications, options: [.old, .new]) { [weak self] _, change in
            let copies = ((change.newValue ?? []) + (change.oldValue ?? [])).filter { $0.bundleIdentifier == CopyWatch.id && $0.processIdentifier != getpid() }
            guard !copies.isEmpty else { return }
            let paths = copies.compactMap { $0.bundleURL.map { AppCopies.canonical($0.path) } }
            let quit = change.kind == .removal
            Task { @MainActor in self?.changed(paths, quit: quit) }
        }
        refresh()
    }

    private func changed(_ paths: [String], quit: Bool) {
        seen.formUnion(paths)
        pending?.cancel()
        if quit {
            gone()
            return
        }
        // 刚打开的那一份可能自己会让（handOver）：过一会儿还开着才提示
        pending = Task { [weak self] in
            try? await Task.sleep(nanoseconds: 1_500_000_000)
            if !Task.isCancelled { self?.refresh() }
        }
    }

    /// 另一份退出了：内置代理的内核是它托管的话，这一份马上接着运行（再来一次没关系：已经在运行就不动），提示跟着变
    private func gone() {
        model.otherCopyQuit()
        refresh()
    }

    /// 重新看一遍（开着的变了、App 到前面来了：用户可能在访达里删掉了那一份）
    func refresh() {
        let open = Self.running().map(\.path)
        seen.formUnion(open)
        let left = (["/Applications/cca.app"] + seen.sorted()).map(AppCopies.canonical).filter { AppCopies.bundleID($0) == Self.id }
        let others = AppCopies.others(me: Self.me, installed: Self.installed, running: open, left: left, kept: model.keptCopies)
        if others != model.otherCopies { model.otherCopies = others }
    }

    /// 请它退出，不强行结束。开着主窗口时头一次它只回到后台（AppExit），所以隔 1.5 秒再请；请了两次窗口还开着，就是有没处理完的对话框。
    /// 退出前它要停内置代理的内核，最多等 9 秒。看到它的进程没了就接着运行内核、更新提示，不等系统的通知（上面的 KVO 要晚 1.5 秒上下才到）
    private func quit(_ path: String) async -> Bool {
        for i in 0..<90 {
            let apps = Self.running().filter { $0.path == path }.compactMap { NSRunningApplication(processIdentifier: $0.pid) }
            guard !apps.isEmpty else {
                gone()
                return true
            }
            if i % 15 == 0 {
                if i >= 30, apps.contains(where: { $0.activationPolicy == .regular }) { return false }
                apps.forEach { $0.terminate() }
            }
            try? await Task.sleep(nanoseconds: 100_000_000)
        }
        return false
    }

    /// 不让动（要管理员权限、系统的“App 管理”没允许）时在访达里选中它
    private func trash(_ path: String) async -> Bool {
        let url = URL(fileURLWithPath: path)
        let ok = await withCheckedContinuation { c in
            NSWorkspace.shared.recycle([url]) { _, error in c.resume(returning: error == nil) }
        }
        if !ok { NSWorkspace.shared.activateFileViewerSelecting([url]) }
        refresh()
        return ok
    }
}
