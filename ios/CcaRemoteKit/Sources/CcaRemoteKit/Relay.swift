// 代理中转（docs/dev/relay.md）：从那台电脑上直接连不上的节点，先连到一个中转，再从中转连到节点。有哪些中转是 Team 的管理员定的，用哪个、走
// Cloudflare 的连哪些优选 IP 是每台电脑自己的：账号的状态里带着（宿主的 relay，status.rs 的 relay_of），远程管理能换、能测速（Manage.swift 的 relay…）。
// 只有这个配对所在的 Team 的
import Foundation

/// 那台电脑上一边的代理中转
public struct HostRelay: Equatable, Sendable, Identifiable {
    /// 哪一边：路由器上的账号、走内置代理的账号，各用各的
    public enum Place: String, Equatable, Sendable {
        case router, local
    }

    /// 一个中转
    public struct Hop: Equatable, Sendable, Identifiable {
        /// 代号（6 个小写十六进制字符）：远程管理用它说是哪个（名字里什么字都可能有）
        public let id: String
        public let name: String
        /// 走 Cloudflare 的：能测速、能填优选 IP
        public let cf: Bool
        /// 有几个优选 IP（地址不给手机）；0 是没有，连的是它自己的域名
        public let ips: Int
        /// 优选 IP 什么时候定的（没定过是 nil）、是不是测速挑的（不是的话是自己填的）
        public let at: Double?
        public let tested: Bool

        public init(id: String, name: String, cf: Bool = false, ips: Int = 0, at: Double? = nil, tested: Bool = false) {
            self.id = id
            self.name = name
            self.cf = cf
            self.ips = ips
            self.at = at
            self.tested = tested
        }

        init?(json x: Any?) {
            guard let j = x as? [String: Any], let id = j["id"] as? String, HostRelay.idOK(id) else { return nil }
            let cf = jsonBool(j["cf"]) ?? false
            let name = clean(j["name"], 64)
            self.init(id: id, name: name.isEmpty ? id : name, cf: cf, ips: cf ? min(max(jsonInt(j["ips"]) ?? 0, 0), 99) : 0,
                      at: cf ? finiteNumber(j["at"]) : nil, tested: cf && jsonBool(j["test"]) == true)
        }
    }

    /// 网络直连（不经中转）：`use`、ManageOp.relayUse 里的
    public static let direct = "direct"
    /// 最多认几个中转（辅助程序 core/relay.rs 的 RELAY_MAX）、几个优选 IP（IPS_MAX）
    static let hopsMax = 16
    public static let ipsMax = 10

    public let place: Place
    /// 有哪些中转（照 Team 定的先后）
    public let hops: [Hop]
    /// 用的是哪个：一个中转的 id，或者 `direct`
    public let use: String
    /// 要经它连的节点：前几个的名字、一共几个
    public let nodes: [String]
    public let count: Int
    /// 改过的还没同步到路由器上：要在那台电脑上同步（会重载路由器上的 Clash）以后才生效
    public let waiting: Bool
    /// 在几个 Team 里都要经中转连、现在经别的 Team 的中转连的节点（一个节点只能经一个 Team 的）：前几个的名字、一共几个。远程管理能改成优先用
    /// 这个配对的 Team 的（ManageOp.relayPrefer）
    public let away: [String]
    public let awayCount: Int
    /// 经哪个 Team 的；经几个的、那台电脑没让这台手机远程管理的不说（nil）
    public let awayBy: String?

    public var id: String { place.rawValue }
    /// 用着的那个中转；网络直连是 nil
    public var current: Hop? { hops.first { $0.id == use } }

    /// 要经中转的节点现在都经别的 Team 的：换这个 Team 的中转不起作用，先要改成优先用它的
    public var allAway: Bool { count == 0 && awayCount > 0 }

    public init(place: Place, hops: [Hop], use: String, nodes: [String] = [], count: Int = 0, waiting: Bool = false, away: [String] = [],
                awayCount: Int = 0, awayBy: String? = nil) {
        self.place = place
        self.hops = hops
        self.use = use
        self.nodes = nodes
        self.count = count
        self.waiting = waiting
        self.away = away
        self.awayCount = awayCount
        self.awayBy = awayBy
    }

    /// 认不出是哪一边的、一个中转都没有的不要；用的那个不在里面时当网络直连
    init?(json x: Any?) {
        guard let j = x as? [String: Any], let w = (j["w"] as? String).flatMap(Place.init(rawValue:)) else { return nil }
        var seen = Set<String>()
        let hops = (j["relays"] as? [Any] ?? []).prefix(Self.hopsMax).compactMap { Hop(json: $0) }.filter { seen.insert($0.id).inserted }
        guard !hops.isEmpty else { return nil }
        let (nodes, count) = Self.names(j["nodes"], j["count"])
        let (away, awayCount) = Self.names(j["away"], j["away_count"])
        let by = clean(j["away_by"], 64)
        let use = j["use"] as? String ?? ""
        self.init(place: w, hops: hops, use: seen.contains(use) ? use : Self.direct, nodes: nodes, count: count, waiting: jsonBool(j["wait"]) ?? false,
                  away: away, awayCount: awayCount, awayBy: awayCount > 0 && !by.isEmpty ? by : nil)
    }

    /// 前几个节点的名字、一共几个（不比名字少）
    private static func names(_ x: Any?, _ n: Any?) -> ([String], Int) {
        let names = (x as? [Any] ?? []).prefix(8).map { clean($0, 64) }.filter { !$0.isEmpty }
        return (names, max(min(max(jsonInt(n) ?? 0, 0), 1_000_000), names.count))
    }

    /// 账号的状态里的 `relay`：一边一项，重复的不要；没有（Team 没定中转、旧版的宿主不给）是空的
    static func list(json x: Any?) -> [HostRelay] {
        var seen = Set<String>()
        return (x as? [Any] ?? []).prefix(4).compactMap { HostRelay(json: $0) }.filter { seen.insert($0.id).inserted }
    }

    /// 中转的代号能不能发：6 个小写十六进制字符
    static func idOK(_ s: String) -> Bool { lowerHex(s, 6) }

    /// 手机上填的优选 IP（空格、逗号、顿号、换行隔开，重复的只留一个）；一个不像 IP 地址、超过 10 个时是 nil。空的是没填
    public static func ips(_ text: String) -> [String]? {
        var out: [String] = []
        for p in text.split(whereSeparator: { $0.isWhitespace || [",", "，", "、", ";", "；"].contains($0) }) where !out.contains(String(p)) {
            guard ipOK(String(p)) else { return nil }
            out.append(String(p))
        }
        return out.count <= ipsMax ? out : nil
    }

    /// 能不能当优选 IP：IPv4、IPv6 地址，不是组播、不是 0.0.0.0（同辅助程序 core/relay.rs 的 ip_ok；那台电脑上的 cca 还会再查一遍）
    static func ipOK(_ s: String) -> Bool {
        let digits = Set("0123456789"), hex = Set("0123456789abcdefABCDEF")
        if !s.contains(":") {
            let v4 = s.split(separator: ".", omittingEmptySubsequences: false)
            let ok = { (p: Substring) in (1...3).contains(p.count) && p.allSatisfy(digits.contains) && (p.count == 1 || p.first != "0") && Int(p)! <= 255 }
            return v4.count == 4 && v4.allSatisfy(ok) && s != "0.0.0.0" && !(224...239).contains(Int(v4[0])!)
        }
        // IPv6：几组 1～4 位十六进制，最多一个 ::
        let halves = s.components(separatedBy: "::")
        let groups = halves.flatMap { $0.isEmpty ? [] : $0.split(separator: ":", omittingEmptySubsequences: false) }
        guard halves.count <= 2, halves.count == 2 ? groups.count <= 7 : groups.count == 8,
              groups.allSatisfy({ (1...4).contains($0.count) && $0.allSatisfy(hex.contains) })
        else { return false }
        let multicast = groups.first.map { $0.count == 4 && $0.lowercased().hasPrefix("ff") } ?? false
        return !multicast && groups.contains { $0.contains { $0 != "0" } }
    }
}
