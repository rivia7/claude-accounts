// 远程启动（docs/dev/ios.md「新建会话（远程启动）」）：允许远程启动的手机挑那台电脑上写好的一个模板（工具、参数）、在哪个项目里起（模板没写文件夹的：
// Projects.swift）和那台电脑上这个工具的一个账号（3.7.10 起模板不带账号：说明里的 accounts），那台电脑起一个新的会话，手机接着接入它。那台电脑上常驻的启动器（cli/src/cmd/remote/launch.rs）在服务器上登记成一个“会话”，
// 它的说明（有哪些模板）用另一把密钥封给这台手机（launchOpen：旧的 App 拿会话说明的密钥解不开，当它不存在）。点了模板：进启动器
// （和接入会话一样的票据、开场白、握手），头一帧说要起哪个（LAUNCH，不发 HELLO），等它回话（LAUNCHED）。格式见 server/README.md
// 「启动器」，和辅助程序的 launch.rs、template.rs、crypto.rs 的 launch_seal，tests/kit/spec.rs 的 launch_seal 是同一套
import Foundation

/// 那台电脑上的一个模板（启动器的说明里的一项，清理过）
public struct LaunchTemplate: Sendable, Equatable, Hashable, Identifiable {
    /// 编号（8 个小写的十六进制字符）
    public let id: String
    /// 摘要（16 个小写的十六进制字符）：工具、文件夹、参数算出来的（3.7.9 及以前还有账号），起会话时带回去；那台电脑上改过了就对不上
    /// （changed）
    public let digest: String
    public let name: String
    /// claude、codex、agy
    public let tool: String
    /// 账号（给人看的短名字）。3.7.10 起的电脑写的是给旧版的 App 看的：能挑的只有一个时是它，几个时是「启动时选账号」——有
    /// `LauncherInfo.accounts` 时不用它
    public let account: String
    /// 账号摘要（和账号的状态、会话的说明里的一样；那台电脑不在 Team 里时、3.7.10 起能挑的不止一个时是空的）
    public let aid: String
    /// 文件夹（~/… 的样子）；要选项目的（pick）是那台电脑写的一句话（「启动时选项目」）
    public let dir: String
    /// 模板没写文件夹，起的时候要选一个项目（说明里的 p，4.2.8 起）：先 RemoteClient.projects 问那台电脑能选哪些，选的带回去（LAUNCH 的 d）
    public let pick: Bool
    /// 参数（照 shell 的写法引起来、空格隔开；太长的截断了，最后是 …）
    public let args: String
    /// 能不能带开场白（会话起来以后当作头一句话）
    public let line: Bool
    /// 那台电脑上另外设的模型、思考强度（清理过；没设的、那台电脑上的 cca 是旧版的是空的）、快速模式（没设是 nil）：3.9.5 起
    public let model: String
    public let effort: String
    public let fast: Bool?
    /// 带着「协作」的模板（说明里的 sw）：起的会话当多账号协作的领队；普通的模板、那台电脑上的 cca 是旧版的是 nil
    public let swarm: LaunchSwarm?

    public init(id: String, digest: String, name: String, tool: String, account: String, aid: String = "", dir: String, args: String,
                line: Bool, model: String = "", effort: String = "", fast: Bool? = nil, swarm: LaunchSwarm? = nil, pick: Bool = false) {
        self.id = id
        self.digest = digest
        self.name = name
        self.tool = tool
        self.account = account
        self.aid = aid
        self.dir = dir
        self.pick = pick
        self.args = args
        self.line = line
        self.model = model
        self.effort = effort
        self.fast = fast
        self.swarm = swarm
    }

    /// 模板的工具只能是这几个
    static let tools: Set<String> = ["claude", "codex", "agy"]
}

/// 模板的「协作」（启动器的说明里的 sw：`{"m":最多几个队员,"a":[{"k":工具,"n":短名字}…]}`）。只是给人看的：队员用哪些账号是那台电脑上的模板定的，
/// 起会话时手机挑不了（领队自己挑）。m 不在 1～maxLimit、没有 a 的当没有；a 里不认识的工具、没有名字的那一项不要，最多看 accountsMax 项
/// （和辅助程序 far.rs 的 FarSwarm 一样）
public struct LaunchSwarm: Sendable, Equatable, Hashable {
    /// 队员能用的一个账号：工具、那台电脑上给人看的短名字
    public struct Account: Sendable, Equatable, Hashable {
        public let tool: String
        public let name: String

        public init(tool: String, name: String) {
            self.tool = tool
            self.name = name
        }
    }

    /// 同时最多几个队员
    public let max: Int
    /// 队员能用的账号（照那台电脑上圈的先后）
    public let accounts: [Account]
    /// 最多几个队员（辅助程序 swarm.rs 的 MAX_LIMIT）
    public static let maxLimit = 8
    /// 说明里最多几个账号（辅助程序 template.rs 的 ALLOW_MAX）
    public static let accountsMax = 32

    public init(max: Int, accounts: [Account]) {
        self.max = max
        self.accounts = accounts
    }

    /// 说明里的那一项
    init?(json j: Any?) {
        guard let d = j as? [String: Any], let m = jsonInt(d["m"]), (1...Self.maxLimit).contains(m), let a = d["a"] as? [Any] else { return nil }
        self.init(max: m, accounts: a.prefix(Self.accountsMax).compactMap { x in
            guard let o = x as? [String: Any], let k = o["k"] as? String, LaunchTemplate.tools.contains(k) else { return nil }
            let n = clean(o["n"], 64)
            return n.isEmpty ? nil : Account(tool: k, name: n)
        })
    }
}

/// 那台电脑上起会话时能挑的一个账号（启动器的说明里的 accounts，3.7.10 起）：模板用到的工具的、会话经这台服务器中转的
public struct LaunchAccount: Sendable, Equatable, Hashable, Identifiable {
    /// 编号（16 个小写的十六进制字符，按配对算的，和账号的状态里的编号一样）：起会话时带回去（LAUNCH 的 a）
    public let id: String
    /// claude、codex、agy
    public let tool: String
    /// 名字（那台电脑上的别名的短名字）
    public let name: String
    /// 账号摘要（和账号的状态、会话的说明里的一样；那台电脑不在 Team 里时是空的）
    public let aid: String

    public init(id: String, tool: String, name: String, aid: String = "") {
        self.id = id
        self.tool = tool
        self.name = name
        self.aid = aid
    }
}

/// 启动器的说明：那台电脑叫什么、这台手机能起的模板、说明里放不下的还有几个、起会话时能挑的账号、能不能打开并行评审
public struct LauncherInfo: Sendable, Equatable {
    public let machine: String
    public let templates: [LaunchTemplate]
    public let more: Int
    /// 能挑的账号（3.7.10 起）；那台电脑上的 cca 是旧版时是 nil：模板用它自己的账号，起的时候不说用哪个
    public let accounts: [LaunchAccount]?
    /// 起会话时能打开并行评审的工具，各由哪种工具评审（说明里的 rv，像 `{"claude":"codex"}`，4.1.28 起）：那台电脑上选好了由谁评审的才有；
    /// 那台电脑上的 cca 是旧版时是 nil：起的时候打不开
    public let reviews: [String: String]?
    /// 这台手机能照模板起会话：只让远程管理、没让远程启动的那一份说明（3.8.0 起）里写着 `"launch":false`、没有模板
    public let canLaunch: Bool
    /// 这台手机能管理那台电脑（说明里的 `m`，3.8.0 起；Manage.swift）
    public let canManage: Bool
    /// 这台手机能续接那台电脑上以前的会话（说明里的 `rs`；旧版的 cca 没有这一项）：LaunchAsk 的 session。能操作那台电脑的手机都能，不用另外允许
    /// （4.2.6、4.2.7 的 cca 要另外打开）
    public let canResume: Bool

    public init(machine: String, templates: [LaunchTemplate], more: Int = 0, accounts: [LaunchAccount]? = nil,
                reviews: [String: String]? = nil, canLaunch: Bool = true, canManage: Bool = false, canResume: Bool = false) {
        self.machine = machine
        self.templates = templates
        self.more = more
        self.accounts = accounts
        self.reviews = reviews
        self.canLaunch = canLaunch
        self.canManage = canManage
        self.canResume = canResume
    }

    /// 用这个模板起会话时能挑的账号（模板的那个工具的）；那台电脑上的 cca 是旧版时是 nil
    public func accounts(for t: LaunchTemplate) -> [LaunchAccount]? {
        accounts.map { list in list.filter { $0.tool == t.tool } }
    }

    /// 用这个模板起会话时打开并行评审的话由哪种工具评审（claude、codex、agy）；打不开是 nil
    public func reviewer(for t: LaunchTemplate) -> String? { reviews?[t.tool] }
}

/// 一台电脑上的启动器（列会话时认出来的，PeerListing.launcher）。和 Mac App 的 `RemoteLauncher`（这台 Mac 上的后台进程在不在跑）
/// 不是一回事：名字也分开
public struct HostLauncher: Sendable, Equatable {
    /// 它在服务器上登记成的那个会话的编号：进启动器要的是它的票据
    public let sid: String
    public let info: LauncherInfo
    /// 启动器这会儿连着服务器
    public let online: Bool
    /// 连着服务器却有一阵没说话了（那台机器睡着了；3.8.0 起的服务器才给）：起不了
    public let busy: Bool
    /// 起得了会话（Mac App 的 RemotePeerLauncher.online：state 是 ok）
    public var usable: Bool { online && !busy }

    public init(sid: String, info: LauncherInfo, online: Bool, busy: Bool = false) {
        self.sid = sid
        self.info = info
        self.online = online
        self.busy = online && busy
    }
}

/// P 派生的“启动器的说明”的密钥（和会话的说明的不是同一把：互相解不开）
func launchKeys(_ p: Bytes) -> SealKeys {
    SealKeys(from: Mac(key: hmac(p, Bytes(utf8: "cca-remote/v1/launch"))))
}

/// 解开启动器的说明：认证带着配对编号、启动器的编号（别的配对的、别的密钥封的、会话的说明都解不开）；不是 v1 的是 nil。
/// 模板：编号、摘要、工具不是那个样子的不要，编号和前面留下的重复的不要（留头一个）；字照会话的说明那样清理、限长度。另外设的
/// 模型、思考强度、快速模式（mo、ef、fa，3.9.5 起）：不是字的、不是真假的当没设。要选项目的（p）只认 true。
/// 能挑的账号（accounts）同样：编号、工具不是那个样子的、编号重复的不要；没有这一项（旧版的 cca）是 nil，不是列表的当作空的
/// （和辅助程序 far.rs 的 launcher_of 一样）。能打开并行评审的工具（rv）：不认识的工具、自己评自己的不要；没有这一项是 nil，不是对象的当作空的。
/// `launch` 是 false 的不能起会话（只让远程管理、续接会话），`m` 是 true 的能管理那台电脑，`rs` 是 true 的能续接那台电脑上以前的会话
func launchOpen(_ keys: SealKeys, pid: String, sid: String, _ blob: Any?) -> LauncherInfo? {
    guard let pt = unseal("cca-remote-launch", keys, [pid, sid], blob), let j = parsed(pt), jsonInt(j["v"]) == 1 else { return nil }
    var seen = Set<String>()
    var rows = [LaunchTemplate]()
    for x in j["t"] as? [Any] ?? [] {
        guard let t = x as? [String: Any], let id = t["i"] as? String, lowerHex(id, 8), let h = t["h"] as? String, lowerHex(h, 16),
              let k = t["k"] as? String, LaunchTemplate.tools.contains(k), !seen.contains(id)
        else { continue }
        seen.insert(id)
        let aid = (t["aid"] as? String).flatMap { lowerHex($0, 32) ? $0 : nil } ?? ""
        rows.append(LaunchTemplate(id: id, digest: h, name: clean(t["n"], 40), tool: k, account: clean(t["a"], 64), aid: aid,
                                   dir: clean(t["d"], 200), args: clean(t["x"], 300), line: jsonBool(t["l"]) == true,
                                   model: clean(t["mo"], 64), effort: clean(t["ef"], 16), fast: jsonBool(t["fa"]),
                                   swarm: LaunchSwarm(json: t["sw"]), pick: jsonBool(t["p"]) == true))
    }
    var accounts: [LaunchAccount]?
    if let raw = j["accounts"] {
        var list = [LaunchAccount]()
        for x in raw as? [Any] ?? [] {
            guard let a = x as? [String: Any], let id = a["i"] as? String, lowerHex(id, 16), let k = a["k"] as? String,
                  LaunchTemplate.tools.contains(k), !list.contains(where: { $0.id == id })
            else { continue }
            let aid = (a["aid"] as? String).flatMap { lowerHex($0, 32) ? $0 : nil } ?? ""
            list.append(LaunchAccount(id: id, tool: k, name: clean(a["n"], 64), aid: aid))
        }
        accounts = list
    }
    let reviews = j["rv"].map { raw in
        (raw as? [String: Any] ?? [:]).reduce(into: [String: String]()) { out, x in
            guard let by = x.value as? String, by != x.key, LaunchTemplate.tools.isSuperset(of: [x.key, by]) else { return }
            out[x.key] = by
        }
    }
    return LauncherInfo(machine: clean(j["machine"], 48), templates: rows, more: max(jsonInt(j["more"]) ?? 0, 0), accounts: accounts,
                        reviews: reviews, canLaunch: jsonBool(j["launch"]) != false, canManage: jsonBool(j["m"]) == true,
                        canResume: jsonBool(j["rs"]) == true)
}

/// 要起哪个（LAUNCH 帧的内容）：`{"v":1,"t":编号,"h":摘要,"c":列,"r":行,"l":开场白,"a":账号,"d":文件夹,"rv":true}`，紧凑的 JSON、非 ASCII 原样、键照这个
/// 先后，没有开场白时不带 l，不说用哪个账号（那台电脑上的 cca 是旧版）时不带 a，模板写了文件夹的不带 d，不打开并行评审时不带 rv。续接以前的会话时
/// 没有 t、h、l、d，换成 `"s":会话的编号`，不带 a 是用它原来的账号。和辅助程序 launch.rs 的 `Ask::parse` 是一对：它不认的这里就不发
public enum LaunchAsk {
    /// 新会话的大小（列、行）的范围
    public static let cols = 20...500
    public static let rows = 5...300
    /// 开场白最多几个字（按 Unicode 码位数，和辅助程序的 chars().count() 一样）
    public static let lineMax = 500
    /// 选的文件夹的路径最多多少个字节（辅助程序 dirs.rs 的 PATH_MAX）
    public static let dirMax = 1024
    /// LAUNCH 的内容最长多少个字节
    static let payloadMax = 4096

    /// 开场白能不能发：不是空白，不超过 500 个字，没有控制字符（换行、制表符也算）
    public static func lineOK(_ s: String) -> Bool {
        let u = s.unicodeScalars
        return u.count <= lineMax && !u.allSatisfy { $0.properties.isWhitespace } && !u.contains { $0.properties.generalCategory == .control }
    }

    /// 选的文件夹能不能发：有字，不太长，没有控制字符这些看不见的（那台电脑列出来的都是这样的）
    public static func dirOK(_ s: String) -> Bool {
        !s.isEmpty && s.utf8.count <= dirMax && clean(s, .max) == s
    }

    /// 问那台电脑能选哪些项目的那一帧（不是要起会话）
    static let projects = Frame.make(Frame.launch, Bytes(utf8: "{\"v\":1,\"dirs\":true}"))

    /// 远程启动的风控一次性授权能不能发（和辅助程序 launch.rs 的 Ask::parse 一样）：`risk_conflict` 开头，1～160 个可见 ASCII 字节（0x21～0x7E）
    public static func grantOK(_ s: String) -> Bool {
        let u = Array(s.utf8)
        return (1...160).contains(u.count) && s.hasPrefix("risk_conflict") && u.allSatisfy { (0x21...0x7E).contains($0) }
    }

    /// 大小夹到范围里（App 上次用的、照屏幕算的）
    public static func clamp(cols c: Int, rows r: Int) -> (cols: Int, rows: Int) {
        (min(max(c, cols.lowerBound), cols.upperBound), min(max(r, rows.lowerBound), rows.upperBound))
    }

    /// LAUNCH 的内容。dir：选的文件夹（LaunchProjects.dirs 里的一个；模板写了文件夹的不给）。编号、摘要、账号（LaunchAccount.id）不是那个样子，大小不在
    /// 范围里，开场白不能发（空的、空白、太长、有控制字符），文件夹不能发，或者风控授权不像样：nil
    public static func payload(id: String, digest: String, cols c: Int, rows r: Int, line: String? = nil, account: String? = nil,
                               dir: String? = nil, review: Bool = false, grant: String? = nil) -> Bytes? {
        guard lowerHex(id, 8), lowerHex(digest, 16) else { return nil }
        let what = "\"t\":\"\(id)\",\"h\":\"\(digest)\""
        return payload(what, cols: c, rows: r, line: line, account: account, dir: dir, review: review, grant: grant)
    }

    /// 续接以前的一个会话：session 是它的编号（HostResume.id），account 是换成哪个账号（AccountStatus.id；nil：用它原来的）。不能发是 nil（同上）
    public static func payload(session: String, cols c: Int, rows r: Int, account: String? = nil, review: Bool = false,
                               grant: String? = nil) -> Bytes? {
        guard lowerHex(session, 16) else { return nil }
        return payload("\"s\":\"\(session)\"", cols: c, rows: r, line: nil, account: account, dir: nil, review: review, grant: grant)
    }

    private static func payload(_ what: String, cols c: Int, rows r: Int, line: String?, account: String?, dir: String?, review: Bool,
                                grant: String?) -> Bytes? {
        guard cols.contains(c), rows.contains(r) else { return nil }
        var s = "{\"v\":1,\(what),\"c\":\(c),\"r\":\(r)"
        if let line {
            guard lineOK(line) else { return nil }
            s += ",\"l\":" + quoted(line)
        }
        if let account {
            guard lowerHex(account, 16) else { return nil }
            s += ",\"a\":\"\(account)\""
        }
        if let dir {
            guard dirOK(dir) else { return nil }
            s += ",\"d\":" + quoted(dir)
        }
        if review { s += ",\"rv\":true" }
        if let grant {
            guard grantOK(grant) else { return nil }
            s += ",\"g\":" + quoted(grant)
        }
        let b = Bytes(utf8: s + "}")
        return b.count <= payloadMax ? b : nil
    }

    /// 整个 LAUNCH 帧（类型、4 个字节的大端长度、内容）；不能发是 nil（同 payload）
    public static func frame(id: String, digest: String, cols c: Int, rows r: Int, line: String? = nil, account: String? = nil,
                             dir: String? = nil, review: Bool = false, grant: String? = nil) -> Bytes? {
        payload(id: id, digest: digest, cols: c, rows: r, line: line, account: account, dir: dir, review: review, grant: grant)
            .map { Frame.make(Frame.launch, $0) }
    }

    public static func frame(session: String, cols c: Int, rows r: Int, account: String? = nil, review: Bool = false,
                             grant: String? = nil) -> Bytes? {
        payload(session: session, cols: c, rows: r, account: account, review: review, grant: grant).map { Frame.make(Frame.launch, $0) }
    }

    /// JSON 的字符串：引号、反斜杠转义，控制字符写成 \u00XX（开场白里本来就不许有），别的原样（MANAGE 的别名也用它）
    static func quoted(_ s: String) -> String {
        var out = String.UnicodeScalarView()
        out.append("\"")
        for u in s.unicodeScalars {
            switch u {
            case "\"", "\\":
                out.append("\\")
                out.append(u)
            case _ where u.value < 0x20:
                out.append(contentsOf: String(format: "\\u%04x", u.value).unicodeScalars)
            default:
                out.append(u)
            }
        }
        out.append("\"")
        return String(out)
    }
}

/// 远程启动命中启动前可放行风控冲突时，电脑发回的确认单（LAUNCHED 的 `code == "risk_confirm"` 里的 `risk`）：
/// 手机原样弹出选项，用户点其中一个后带上它的 `grant`（LAUNCH 的 `g`）再发一次启动请求
public struct LaunchRiskPrompt: Equatable, Sendable {
    public struct Choice: Equatable, Sendable, Identifiable {
        public let grant: String
        public let label: String

        public var id: String { grant }

        public init(grant: String, label: String) {
            self.grant = grant
            self.label = label
        }

        init?(json: Any?) {
            guard let j = json as? [String: Any], let g = j["grant"] as? String, LaunchAsk.grantOK(g),
                  let label = Texts0.nonEmpty(clean(j["label"], 64))
            else { return nil }
            self.init(grant: g, label: label)
        }
    }

    public let scope: String
    public let defaultPick: String
    public let title: String
    public let text: String
    public let how: String
    public let choices: [Choice]

    public init(scope: String, defaultPick: String = "no", title: String, text: String, how: String = "", choices: [Choice]) {
        self.scope = scope
        self.defaultPick = defaultPick
        self.title = title
        self.text = text
        self.how = how
        self.choices = choices
    }

    init?(json: Any?) {
        guard let j = json as? [String: Any] else { return nil }
        let choices = (j["choices"] as? [Any] ?? []).prefix(6).compactMap(Choice.init(json:))
        guard !choices.isEmpty, let title = Texts0.nonEmpty(clean(j["title"], 80)) else { return nil }
        self.init(scope: clean(j["scope"], 80),
                  defaultPick: Texts0.nonEmpty(clean(j["default"], 24)) ?? "no",
                  title: title,
                  text: clean(j["text"], 300),
                  how: clean(j["how"], 240),
                  choices: choices)
    }
}

/// 远程启动的结果（RemoteClient.launch）
public enum LaunchResult: Equatable, Sendable {
    /// 起来了：新会话的编号（接着用 Attachment 接入它，fresh）
    case launched(sid: String)
    /// 命中启动前高危风控冲突（非烧毁出口硬阻断）：需要先在手机上确认选项，再带上对应的 grant 重发一次 LAUNCH
    case riskConfirm(LaunchRiskPrompt)
    /// 启动器说不起：原因码（denied、changed、need_account、bad_dir、risk_blocked……，续接会话的另有 no_record、running，App 的 Texts.launchFailure 照它说）、
    /// 那台电脑写的原因（清理过，可能是空的）
    case refused(code: String, text: String)
    /// 没等到启动器回话。原因是服务器、这一头的（RemoteFailure 的那些：unreachable、no_session……）、连接关掉的那几个词（Link：
    /// nohost、lost、refused……），另有 timeout（20 秒没回话）、cancelled（调用方不等了）、bad_ask（大小、开场白、选的文件夹不能发）
    case failed(RemoteFailure)

    /// LAUNCHED 帧的内容：`{"v":1,"ok":true,"sid":新会话的编号}` 或者 `{"v":1,"ok":false,"code":原因码,"text":原因}`（`code` 是 `risk_confirm` 时另有 `risk`）；样子不对是 nil
    public static func parse(_ payload: Bytes) -> LaunchResult? {
        guard let j = parsed(payload), jsonInt(j["v"]) == 1, let ok = jsonBool(j["ok"]) else { return nil }
        if ok {
            guard let sid = j["sid"] as? String, lowerHex(sid, 32) else { return nil }
            return .launched(sid: sid)
        }
        guard let code = j["code"] as? String, codeWord(code) else { return nil }
        if code == "risk_confirm", let prompt = LaunchRiskPrompt(json: j["risk"]) {
            return .riskConfirm(prompt)
        }
        return .refused(code: code, text: clean(j["text"], 300))
    }
}

extension LaunchResult: LauncherReply {}

/// 启动器的原因码的样子：小写字母和下划线，1～32 个
func codeWord(_ s: String) -> Bool {
    (1...32).contains(s.utf8.count) && s.utf8.allSatisfy { (0x61...0x7A).contains($0) || $0 == 0x5F }
}

/// 进启动器的连接上等的回话（LaunchResult、ProjectsResult、ManageResult）：没等到时是哪一种
protocol LauncherReply: Sendable {
    static func failed(_ f: RemoteFailure) -> Self
}

/// 起一条进启动器的连接（open：要票据、起 Link，头一帧是 LAUNCH 或者 MANAGE；改别名时进的是会话，头一帧是 RENAME），等它回话：先到的那一个算数——它的回话（read 读成的，
/// 读不懂是 error）、连接关了、timeout 秒到了（从调用算起）、调用方的 Task 取消了（cancelled）
func awaitReply<R: LauncherReply>(timeout: Double, read: @escaping (Bytes) -> R?,
                                  _ open: @escaping (Link.Events) async throws -> Link) async -> R {
    let wait = ReplyWait<R>()
    let events = {
        var e = Link.Events()
        let got: (Bytes) -> Void = { b in wait.end(read(b) ?? .failed(RemoteFailure("error"))) }
        e.launched = got
        e.managed = got
        e.renamed = got
        e.close = { why in wait.end(.failed(RemoteFailure(why))) }
        return e
    }()
    return await withTaskCancellationHandler {
        await withCheckedContinuation { (cont: CheckedContinuation<R, Never>) in
            wait.begin(cont, timeout: timeout)
            Task {
                do {
                    wait.hold(try await open(events))
                } catch {
                    wait.end(.failed(error as? RemoteFailure ?? RemoteFailure("error")))
                }
            }
        }
    } onCancel: {
        wait.end(.failed(RemoteFailure("cancelled")))
    }
}

/// 远程启动：等 LAUNCHED（awaitReply）
func awaitLaunch(timeout: Double = LaunchWait.timeout, _ open: @escaping (Link.Events) async throws -> Link) async -> LaunchResult {
    await awaitReply(timeout: timeout, read: LaunchResult.parse, open)
}

enum LaunchWait {
    /// 起会话、问能选哪些项目：从要票据算起，最多等这么久（秒）。那台电脑读一遍授权目录最多 8 秒（dirs.rs 的 LIST_WAIT）
    static let timeout = 20.0
}

/// 等启动器回话（awaitReply）：只认头一个结果，之后来的不理；到了就关掉连接、不再计时
final class ReplyWait<R: LauncherReply>: @unchecked Sendable {
    private let lock = NSLock()
    private var cont: CheckedContinuation<R, Never>?
    private var result: R?
    private var link: Link?
    private var timer: DispatchWorkItem?

    func begin(_ c: CheckedContinuation<R, Never>, timeout: Double) {
        let early: R? = lock.withLock {
            if result == nil { cont = c }
            return result
        }
        if let early { return c.resume(returning: early) }
        let w = DispatchWorkItem { [weak self] in self?.end(.failed(RemoteFailure("timeout"))) }
        lock.withLock { timer = w }
        DispatchQueue.global().asyncAfter(deadline: .now() + timeout, execute: w)
    }

    /// 连接建好了：结束时关掉它（已经结束了的马上关）
    func hold(_ l: Link) {
        let over = lock.withLock { () -> Bool in
            if result == nil { link = l }
            return result != nil
        }
        if over { l.lost() }
    }

    func end(_ r: R) {
        let taken: (CheckedContinuation<R, Never>?, Link?, DispatchWorkItem?)? = lock.withLock {
            guard result == nil else { return nil }
            result = r
            defer { (cont, link, timer) = (nil, nil, nil) }
            return (cont, link, timer)
        }
        guard let (c, l, t) = taken else { return }
        t?.cancel()
        l?.lost()
        c?.resume(returning: r)
    }
}
