// 服务器有几个地址时走哪一个：服务器自己的那一个，加上入口——别的机器上只转连接的小程序（cca-core team-entry），这台手机连不上
// 服务器、连得上入口时经它走（docs/dev/team.md「入口」）。证书还是服务器的那一张（入口只转字节、看不到内容），所以钉住的指纹不变；
// 没有指纹的服务器（照证书机构验的）没有入口。先后和记性照 cca 的那一份（cli/src/cmd/team/route.rs：一样的规矩、一样的数）：
//
// - 服务器自己的地址排在最前面，然后是上次通的那一个，然后是别的
// - 试过连不上的歇一阵（30 分钟起、每次加倍、最多一天），歇着的排到最后。只是排到最后：一个都不通时照样全试一遍，记错了也不会再也不试
// - 接口（HTTPS 的请求）和数据端口（远程会话的连接）各记各的：防火墙可能只拦其中一个
//
// 入口是哪几个：配对时二维码里带着（PairInvite.entries），以后照电脑放上来的 Team 状态里的那一份换（HostTeam.entries）。
// 记在 RemoteStore 里（键是 "net " 加服务器的地址），只在变了的时候写
import Foundation

/// 各记各的两条路
enum RouteLane: String, Sendable {
    /// 接口：HTTPS 的请求（Requester.post）
    case api
    /// 数据端口：远程会话的连接（Link）
    case relay
}

/// 一条路记着的：上次通的地址、什么时候换成它的、歇着的地址（连着几次没通、最近一次是什么时候）。时间是秒（1970 年起）
struct RouteRec: Equatable, Sendable {
    struct Down: Equatable, Sendable {
        var n: Int
        var at: Int
    }

    var url = ""
    var at = 0
    var down = [String: Down]()

    init(url: String = "", at: Int = 0, down: [String: Down] = [:]) {
        self.url = url
        self.at = at
        self.down = down
    }

    /// 存着的那一份读回来：不是对象的、少了的当没记过
    init(json x: Any?) {
        guard let j = x as? [String: Any] else { return }
        url = j["url"] as? String ?? ""
        at = roundedInt(j["at"]) ?? 0
        for (u, d) in j["down"] as? [String: Any] ?? [:] {
            guard let d = d as? [String: Any], let n = roundedInt(d["n"]), n > 0, let at = roundedInt(d["at"]) else { continue }
            down[u] = Down(n: n, at: at)
        }
    }

    var json: [String: Any] {
        ["url": url, "at": at, "down": down.mapValues { ["n": $0.n, "at": $0.at] }]
    }

    /// 这个地址还歇着：记着没通，还没到再试的时候（钟被往回拨了的不算歇着）
    func resting(_ url: String, now: Int) -> Bool {
        guard let d = down[url] else { return false }
        return (0..<Routes.rest(d.n)).contains(now &- d.at)
    }
}

enum Routes {
    /// 入口最多这么多个（cca 的 ALT_MAX、服务器的 MAX_TEAM_ENTRIES 也是它）
    static let altMax = 8
    /// 连不上的地址第一次歇多久（秒），以后每次加倍，最多 restMax
    static let restFirst = 1800
    static let restMax = 86400
    /// 入口的地址（主机:端口）最多这么长
    static let entryMax = 80

    /// 连着 n 次没通以后歇多久
    static func rest(_ n: Int) -> Int {
        min(restFirst << min(max(n - 1, 0), 16), restMax)
    }

    /// 先后：没歇着的在前（服务器自己的、上次通的、别的），歇着的在后（都歇着时上次通的先）。urls 的第一个是服务器自己的地址
    static func order(_ urls: [String], _ rec: RouteRec, now: Int) -> [String] {
        var natural = [String]()
        let last = urls.first { $0 == rec.url }
        for u in [urls.first, last].compactMap({ $0 }) + urls where !natural.contains(u) {
            natural.append(u)
        }
        var out = natural.filter { !rec.resting($0, now: now) }
        var later = natural.filter { rec.resting($0, now: now) }
        // 都歇着（断网了一阵）：上次通的那个先
        if out.isEmpty, let last, let i = later.firstIndex(of: last) {
            later.remove(at: i)
            later.insert(last, at: 0)
        }
        out += later
        return out
    }

    /// 试完一轮以后记着的该是什么样（good：通了的那个；failed：这一轮连不上的）。没变是 nil
    static func settled(_ urls: [String], _ rec: RouteRec, good: String?, failed: [String], now: Int) -> RouteRec? {
        var new = rec
        new.down = new.down.filter { urls.contains($0.key) }
        for u in failed where urls.contains(u) {
            if let d = new.down[u] {
                // 还歇着时又试了一次（别的都不通，轮到它）：不重复记，不然断网时每个请求都要写一次
                if !new.resting(u, now: now) {
                    new.down[u] = RouteRec.Down(n: min(d.n, Int.max - 1) + 1, at: now)
                }
            } else {
                new.down[u] = RouteRec.Down(n: 1, at: now)
            }
        }
        if let g = good, urls.contains(g) {
            new.down[g] = nil
            // 还没记过的当作一直走服务器自己的地址：它通了不用写
            let current = new.url.isEmpty ? (urls.first ?? "") : new.url
            if current != g {
                new.url = g
                new.at = now
            }
        }
        return new == rec ? nil : new
    }

    /// `主机:端口`（二维码里的 a、电脑放上来的 Team 状态里的 entries 的写法；IPv6 带方括号）拆开。主机是 IPv4、方括号里的 IPv6、
    /// 域名（字母、数字、点、连字符，头尾是字母数字），端口 1～65535——和 cca 认的一样（presence.rs 的 PRESENCE_URL_RE）；不对是 nil
    static func entryParts(_ text: String) -> (host: String, port: UInt16)? {
        let s = Array(text.utf8)
        guard !s.isEmpty, s.count <= entryMax, let colon = s.lastIndex(of: 0x3A) else { return nil }
        let digits = s[(colon + 1)...]
        guard (1...5).contains(digits.count), digits.allSatisfy({ (0x30...0x39).contains($0) }),
              let port = UInt16(String(decoding: digits, as: UTF8.self)), port > 0
        else { return nil }
        let h = s[..<colon]
        let alnum = { (c: UInt8) in (0x30...0x39).contains(c) || (0x41...0x5A).contains(c) || (0x61...0x7A).contains(c) }
        if h.first == 0x5B {
            let inner = h.dropFirst().dropLast()
            guard h.last == 0x5D, (2...39).contains(inner.count),
                  inner.allSatisfy({ (0x30...0x39).contains($0) || (0x41...0x46).contains($0) || (0x61...0x66).contains($0) || $0 == 0x3A })
            else { return nil }
            return (String(decoding: inner, as: UTF8.self), port)
        }
        guard let a = h.first, let z = h.last, h.count <= 253, alnum(a), alnum(z), h.allSatisfy({ alnum($0) || $0 == 0x2E || $0 == 0x2D })
        else { return nil }
        return (String(decoding: h, as: UTF8.self), port)
    }

    /// `主机:端口` → `https://主机:端口`（记先后、发请求用的写法；端口前面多写的 0 去掉）；不对是 nil
    static func entryURL(_ text: String) -> String? {
        entryParts(text).map { "https://" + ($0.host.contains(":") ? "[" + $0.host + "]" : $0.host) + ":" + String($0.port) }
    }

    /// `https://主机:端口` → 主机（IPv6 不带方括号）和端口；没写端口的、不对的是 nil
    static func hostPort(_ url: String) -> (host: String, port: UInt16)? {
        guard url.hasPrefix("https://") else { return nil }
        var rest = url.dropFirst(8)
        if rest.hasSuffix("/") { rest = rest.dropLast() }
        return entryParts(String(rest))
    }

    /// `https://主机:端口` → `主机:端口`（给人看的）
    static func entryText(_ url: String) -> String {
        var rest = url.hasPrefix("https://") ? url.dropFirst(8) : url[...]
        if rest.hasSuffix("/") { rest = rest.dropLast() }
        return String(rest)
    }

    /// 一串 `主机:端口` → 入口的地址：写法不对的、重复的、和服务器自己的地址一样的不要，最多 altMax 个
    static func entryURLs(_ texts: [String], primary: String) -> [String] {
        var out = [String]()
        for t in texts {
            guard let u = entryURL(t), u != primary, !out.contains(u), out.count < altMax else { continue }
            out.append(u)
        }
        return out
    }
}

/// 一台服务器的入口和两条路记着的：存在 RemoteStore 里的那一份（`{"v": 1, "alt": [地址…], "api": 记录, "relay": 记录}`）
struct ServerNet: Equatable, Sendable {
    /// 入口的地址（https://主机:端口，最多 Routes.altMax 个）
    var alt = [String]()
    var api = RouteRec()
    var relay = RouteRec()

    init() {}

    /// 存着的读回来：没有的、坏了的当没记过
    init(data: Bytes?) {
        guard let data, let j = (try? JSONSerialization.jsonObject(with: Data(data))) as? [String: Any], roundedInt(j["v"]) == 1 else { return }
        for u in j["alt"] as? [Any] ?? [] {
            guard let u = u as? String, Routes.hostPort(u) != nil, !alt.contains(u), alt.count < Routes.altMax else { continue }
            alt.append(u)
        }
        api = RouteRec(json: j["api"])
        relay = RouteRec(json: j["relay"])
    }

    var data: Bytes {
        let j: [String: Any] = ["v": 1, "alt": alt, "api": api.json, "relay": relay.json]
        return Bytes((try? JSONSerialization.data(withJSONObject: j, options: [.sortedKeys])) ?? Data())
    }

    subscript(lane: RouteLane) -> RouteRec {
        get { lane == .api ? api : relay }
        set {
            if lane == .api { api = newValue } else { relay = newValue }
        }
    }

    /// 什么都没记（不用存）
    var isEmpty: Bool { self == ServerNet() }
}

/// 这台手机到一台服务器现在怎么走（设置页里说经哪个入口；测试也看它）
public struct ServerPaths: Sendable, Equatable {
    /// 这台服务器的入口（主机:端口；没有是空的）
    public let entries: [String]
    /// 请求现在经哪个入口发（主机:端口）；直接连服务器自己的地址、还没记过是 nil
    public let api: String?
    /// 远程会话的连接现在经哪个入口；同上
    public let relay: String?

    public init(entries: [String] = [], api: String? = nil, relay: String? = nil) {
        self.entries = entries
        self.api = api
        self.relay = relay
    }
}
