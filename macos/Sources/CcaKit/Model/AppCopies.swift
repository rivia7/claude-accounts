import Foundation

/// 同一时间只开一份 cca App。cca 只安装、只更新 `~/Applications/cca.app`（cca 的 GUI_APP）；自己放进 /Applications 的、留在别的文件夹里的也打得开，
/// macOS 按路径认，两份能一起开着：菜单栏上两个图标，用量、出口检测各查一遍（内置代理的内核只归一份，见 CoreHost）。留下的是 cca 装的那一份：
/// - 启动时（`launch`，还没有窗口）：不是 cca 装的，打开 cca 装的那一份、自己退出；没装那一份时让给先开着的。
/// - cca 装的那一份开着时（`others`）：别处还有开着的（不认这条规矩的旧版，它装好以前就开着的）、/Applications 里还留着一份的，
///   窗口顶上提示；退出它、移到废纸篓都由用户点。
/// 这里只判断；谁开着、打开、退出在 CcaApp 的 `CopyWatch`。
enum AppCopies {
    /// 开着的一份：.app 的路径（`canonical` 的写法）、进程号、进程什么时候起的
    struct Running: Equatable, Sendable {
        let path: String
        let pid: Int32
        let started: TimeInterval

        /// 比另一份先开着（同时起的看进程号：两边算出来的先后一样，不会互相让）
        func isBefore(_ o: Running) -> Bool { (started, pid) < (o.started, o.pid) }
    }

    enum Launch: Equatable, Sendable {
        case stay
        /// 打开这个路径的那一份（已经开着就是切过去），自己退出
        case open(String)
        /// 同一份已经开着（`open -n` 又起了一个）：切到那个进程，自己退出
        case leave(Int32)
    }

    static func launch(me: Running, installed: String, installedExists: Bool, running: [Running]) -> Launch {
        let earlier = running.filter { $0.pid != me.pid && $0.isBefore(me) }.sorted { $0.isBefore($1) }
        if let same = earlier.first(where: { $0.path == me.path }) { return .leave(same.pid) }
        guard me.path != installed else { return .stay }
        return installedExists ? .open(installed) : earlier.first.map { .open($0.path) } ?? .stay
    }

    /// 要提示的另外几份：开着的在前，再是没开着、还留在那里的（left；用户说过保留的不提示，开着时照样提示）。自己不是 cca 装的那一份时没有
    static func others(me: String, installed: String, running: [String], left: [String], kept: Set<String>) -> [OtherCopy] {
        guard me == installed else { return [] }
        var done: Set<String> = [me]
        func take(_ paths: [String], running: Bool) -> [OtherCopy] {
            paths.filter { !isDevBuild($0) && done.insert($0).inserted }.map { OtherCopy(path: $0, running: running) }
        }
        return take(running, running: true) + take(left.filter { !kept.contains($0) && !$0.contains("/.Trash/") }, running: false)
    }

    /// 开发时编出来的（`macos/build.sh` 的默认位置）：不算另一份
    static func isDevBuild(_ path: String) -> Bool { path.hasSuffix("/macos/build/cca.app") }

    /// 这个路径的 .app 的 bundle id；不在、读不了时是 nil（直接读 Info.plist：`Bundle` 会记着以前读到的）
    static func bundleID(_ path: String) -> String? {
        guard let d = FileManager.default.contents(atPath: path + "/Contents/Info.plist"),
              let plist = try? PropertyListSerialization.propertyList(from: d, format: nil) as? [String: Any] else { return nil }
        return plist["CFBundleIdentifier"] as? String
    }

    /// 一个 .app 只有一种写法：解析链接，大小写照磁盘上的；不在时原样
    static func canonical(_ path: String) -> String {
        guard let real = realpath(path, nil) else { return path }
        defer { free(real) }
        return String(cString: real)
    }
}

/// 别处的另一份 cca App（窗口顶上提示）
struct OtherCopy: Equatable, Sendable, Identifiable {
    let path: String
    let running: Bool
    var id: String { path }
}
