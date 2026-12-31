// 远程启动时选项目（docs/dev/launch.md「在哪个文件夹里启动」）：模板没写文件夹的（LaunchTemplate.pick，cca 4.2.8 起），起之前先进启动器问那台电脑能选
// 哪些——它的主人授权的目录本身和里面的文件夹，手机上加不了、改不了——选一个，起的时候带回去（LAUNCH 的 d）。问的也是 LAUNCH 帧（`{"v":1,"dirs":true}`），
// 不算起会话。格式见 server/README.md「启动器」，和辅助程序的 dirs.rs（那台电脑说的）、start.rs 的 FarProjects（别的电脑上读的）是同一套
import Foundation

/// 那台电脑上能选的项目。路径是那台电脑上的，它的主目录写成 `~`；选好的原样带回去
public struct LaunchProjects: Sendable, Equatable {
    /// 授权目录，照那台电脑上加的先后
    public let roots: [String]
    /// 能选的文件夹：前 recent 个是近 30 天在里面开过会话的（最近的在最前面），后面照授权目录的先后、按名字排（授权目录本身在它里面那些的前面）
    public let dirs: [String]
    public let recent: Int
    /// 太多了、没列出来的有几个
    public let more: Int
    /// 有的授权目录没读到（那台电脑的系统在问要不要允许读，或者读得太慢）：只列了它本身
    public let partial: Bool

    /// 最多认多少个（那台电脑自己最多列 400 个）
    static let listMax = 1000

    public init(roots: [String], dirs: [String], recent: Int = 0, more: Int = 0, partial: Bool = false) {
        self.roots = roots
        self.dirs = dirs
        self.recent = recent
        self.more = more
        self.partial = partial
    }

    /// LAUNCHED 里的那几项；没有这两张单子的是 nil。不是路径的、带不回去的（LaunchAsk.dirOK）不要：显示的和带回去的要一样
    init?(json j: [String: Any]) {
        guard let tops = j["roots"] as? [Any], let all = j["dirs"] as? [Any] else { return nil }
        let path = { (x: Any) -> String? in
            (x as? String).flatMap { ($0 == "~" || $0.hasPrefix("~/") || $0.hasPrefix("/")) && LaunchAsk.dirOK($0) ? $0 : nil }
        }
        let first = jsonInt(j["recent"]) ?? 0
        let kept = all.prefix(Self.listMax).enumerated().compactMap { i, x in path(x).map { (i, $0) } }
        self.init(roots: tops.prefix(Self.listMax).compactMap(path), dirs: kept.map(\.1), recent: kept.filter { $0.0 < first }.count,
                  more: max(jsonInt(j["more"]) ?? 0, 0), partial: jsonBool(j["part"]) == true)
    }

    /// 摆出来的一组
    public struct Group: Sendable, Equatable, Identifiable {
        /// 哪个授权目录里的；nil 是最近用过的，空的是哪个授权目录里的都不是（那台电脑不会这样说）
        public let root: String?
        public let dirs: [String]
        public var id: String { root ?? "recent" }

        public init(root: String?, dirs: [String]) {
            self.root = root
            self.dirs = dirs
        }
    }

    /// 分好组的：最近用过的一组，再照授权目录的先后一个一组（在几个授权目录里的算最里面那个的），空的组不要。filter：只要路径里有这几个字的
    /// （不分大小写）。和 Mac App 的 RemoteProjectsDoc.groups 一样
    public func groups(filter: String = "") -> [Group] {
        let want = filter.trimmingCharacters(in: .whitespacesAndNewlines).lowercased()
        let hit = dirs.indices.filter { want.isEmpty || dirs[$0].lowercased().contains(want) }
        let home = { (d: String) -> String in roots.filter { d == $0 || d.hasPrefix($0 + "/") }.max { $0.count < $1.count } ?? "" }
        let rest = Dictionary(grouping: hit.filter { $0 >= recent }.map { dirs[$0] }, by: home)
        let first = Group(root: nil, dirs: hit.filter { $0 < recent }.map { dirs[$0] })
        return ([first] + (roots + [""]).map { Group(root: $0, dirs: rest[$0] ?? []) }).filter { !$0.dirs.isEmpty }
    }
}

/// 问那台电脑能选哪些项目的结果（RemoteClient.projects）
public enum ProjectsResult: Equatable, Sendable {
    case listed(LaunchProjects)
    /// 启动器说不行：原因码（denied、rate、no_roots，App 的 Texts.launchFailure 照它说）、那台电脑写的原因（清理过，可能是空的）
    case refused(code: String, text: String)
    /// 没等到启动器回话：同 LaunchResult 的
    case failed(RemoteFailure)

    /// LAUNCHED 帧的内容：`{"v":1,"ok":true,"roots":[…],"dirs":[…],"recent":几个,"more":几个,"part":true}`（part 可以没有），或者说不行（同
    /// LaunchResult.parse）；样子不对是 nil
    public static func parse(_ payload: Bytes) -> ProjectsResult? {
        guard let j = parsed(payload), jsonInt(j["v"]) == 1, let ok = jsonBool(j["ok"]) else { return nil }
        if ok { return LaunchProjects(json: j).map(ProjectsResult.listed) }
        guard let code = j["code"] as? String, codeWord(code) else { return nil }
        return .refused(code: code, text: clean(j["text"], 300))
    }
}

extension ProjectsResult: LauncherReply {}
