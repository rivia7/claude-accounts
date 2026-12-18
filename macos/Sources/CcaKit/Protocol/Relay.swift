import Foundation

/// 代理中转从哪儿连出去（`config.relay` 的两份、`cca relay --json` 的 `place`）：路由器上的 Clash，还是这台 Mac 的内置代理。两边从不同的网络
/// 连出去，各选各的
enum RelayPlace: String, Sendable, Hashable, CaseIterable {
    case router, local
}

/// 经一个中转（或者节点）连海外要多久（`cca relay test --json`）
enum RelayDelay: Sendable, Equatable {
    case ms(Int)
    /// 不通（cca 给的是 null）
    case unreachable
}

/// 一个 Team 的代理中转在一边（路由器 / 内置代理）的样子：`config.relay.router[]`、`local[]` 的一项（PROTOCOL 2.2），`cca relay --json` 的
/// `teams[]` 也是它（另有 `now` 和测出来的几项，PROTOCOL 2.5）。账号的节点从那一边直接连不上时先连到中转，经它再到节点
struct RelayTeam: Decodable, Sendable, Equatable, Identifiable {
    /// `use`、`now` 里说「网络直连」（不经中转）的写法
    static let direct = "direct"

    /// 一个中转（Team 里的一个节点）
    struct Node: Decodable, Sendable, Equatable, Identifiable {
        var name: String
        /// 走 Cloudflare 的：能测速、能连优选 IP
        var cf: Bool
        /// 连哪些优选 IP（先用前面的）；空的是照节点自己的域名连
        var ips: [String]
        /// 优选 IP 什么时候定的；没定过是 nil
        var ipsEpoch: Double?
        /// 是测速挑的（不是自己填的）
        var ipsTested: Bool
        /// 测过才有
        var delay: RelayDelay?

        var id: String { name }

        enum CodingKeys: String, CodingKey {
            case name, kind, ips, ms
            case ipsEpoch = "ips_epoch"
            case ipsBy = "ips_by"
        }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let n = nonEmpty(c.string(.name)) else {
                throw DecodingError.dataCorruptedError(forKey: .name, in: c, debugDescription: "缺 name")
            }
            name = n
            cf = c.string(.kind) == "cf"
            ips = c.lossyArray(String.self, .ips) ?? []
            ipsEpoch = c.double(.ipsEpoch)
            ipsTested = c.string(.ipsBy) == "test"
            delay = c.relayDelay(.ms)
        }
    }

    /// 要经中转连、这台设备的账号在用的一个节点（和 `routing.nodes[].name` 一个叫法）
    struct Via: Decodable, Sendable, Equatable {
        var name: String
        /// 账号的节点经现在的中转到海外要多久；测过才有
        var delay: RelayDelay?

        enum CodingKeys: String, CodingKey { case name, ms }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let n = nonEmpty(c.string(.name)) else {
                throw DecodingError.dataCorruptedError(forKey: .name, in: c, debugDescription: "缺 name")
            }
            name = n
            delay = c.relayDelay(.ms)
        }
    }

    /// 和别的 Team 共用着的一个节点（都要它经自己的中转连），现在经那个 Team 的中转连
    struct Shared: Decodable, Sendable, Equatable {
        var name: String
        /// 经的是哪个 Team 的（它的编号）；共用路由器的别的设备的 Team、这台不在里面的是 nil
        var team: String?

        enum CodingKeys: String, CodingKey { case name, team }

        init(from decoder: Decoder) throws {
            let c = try decoder.container(keyedBy: CodingKeys.self)
            guard let n = nonEmpty(c.string(.name)) else {
                throw DecodingError.dataCorruptedError(forKey: .name, in: c, debugDescription: "缺 name")
            }
            name = n
            team = nonEmpty(c.string(.team))
        }
    }

    /// Team 的编号（命令里的 `--team`）
    var team: String
    var name: String
    /// 选的是哪个中转（节点名，或者 `direct`）
    var use: String
    /// 内核里现在用的是哪个；没问、问不到是 nil
    var now: String?
    var relays: [Node]
    /// 网络直连到海外要多久；测过才有
    var directDelay: RelayDelay?
    var nodes: [Via]
    /// 路由器上的那一份：这台设备改过、还没写到路由器上（没同意重载路由器上的 Clash），同步路由器以后才生效
    var pending: Bool
    /// 账号的节点在几个 Team 里都要经中转连时（一个节点只能经一个 Team 的）：现在优先用的是不是它的（共用路由器的别的设备的 Team 排在前面时哪个
    /// 都不是）。没有共用的节点、旧版 cca 是 nil
    var prefer: Bool?
    /// 它的共用节点里有还没选过优先用谁的：现在照默认的先后
    var preferOpen: Bool
    /// 共用的节点里经别的 Team 的中转连的（不在 `nodes` 里）
    var shared: [Shared]

    var id: String { team }
    /// 它的节点现在都经别的 Team 的中转连：换它的中转要等改成优先用它才起作用
    var allAway: Bool { nodes.isEmpty && !shared.isEmpty }
    /// 选的是网络直连：账号的节点这时不经中转
    var isDirect: Bool { use == Self.direct }

    enum CodingKeys: String, CodingKey {
        case team, name, use, now, relays, nodes, pending, prefer, shared
        case directMs = "direct_ms"
        case preferOpen = "prefer_open"
    }

    /// 没有编号、没有中转的不要（照没有这一项）
    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        guard let t = nonEmpty(c.string(.team)) else {
            throw DecodingError.dataCorruptedError(forKey: .team, in: c, debugDescription: "缺 team")
        }
        team = t
        name = nonEmpty(c.string(.name)) ?? String(t.prefix(8))
        relays = c.lossyArray(Node.self, .relays) ?? []
        guard let first = relays.first else {
            throw DecodingError.dataCorruptedError(forKey: .relays, in: c, debugDescription: "没有中转")
        }
        use = nonEmpty(c.string(.use)) ?? first.name
        now = nonEmpty(c.string(.now))
        directDelay = c.relayDelay(.directMs)
        nodes = c.lossyArray(Via.self, .nodes) ?? []
        pending = c.bool(.pending) ?? false
        prefer = c.bool(.prefer)
        preferOpen = c.bool(.preferOpen) ?? false
        shared = c.lossyArray(Shared.self, .shared) ?? []
    }
}

extension KeyedDecodingContainer {
    /// 一项延迟：没有这个键是没测（nil），null、不是数的是不通
    fileprivate func relayDelay(_ key: Key) -> RelayDelay? {
        guard contains(key) else { return nil }
        return int(key).map { .ms($0) } ?? .unreachable
    }
}

/// `config.relay`（PROTOCOL 2.2）：各个 Team 的代理中转，路由器上的、内置代理的各一份（用得着哪一边给哪一边）。没有 Team 定中转、旧版 cca 没有这个字段：
/// nil，分流页不放「代理中转」一节
struct RelayConfig: Decodable, Sendable, Equatable {
    var router: [RelayTeam]
    var local: [RelayTeam]

    enum CodingKeys: String, CodingKey { case router, local }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        router = c.lossyArray(RelayTeam.self, .router) ?? []
        local = c.lossyArray(RelayTeam.self, .local) ?? []
    }

    func teams(_ p: RelayPlace) -> [RelayTeam] { p == .router ? router : local }
}

/// `cca relay test --json`（PROTOCOL 2.5）：一边的各个 Team 的中转和测出来的延迟
struct RelayDoc: CcaDocument, Equatable {
    static let expectedKind: String? = "relay"

    var place: RelayPlace?
    /// 那一边的内核问得到（在运行、连得上）；问不到就没有延迟
    var running: Bool
    var teams: [RelayTeam]

    enum CodingKeys: String, CodingKey { case place, running, teams }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        place = c.string(.place).flatMap(RelayPlace.init(rawValue:))
        running = c.bool(.running) ?? false
        teams = c.lossyArray(RelayTeam.self, .teams) ?? []
    }
}
