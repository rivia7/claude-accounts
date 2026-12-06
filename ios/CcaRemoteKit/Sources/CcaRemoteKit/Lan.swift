// 局域网直连（docs/dev/remote.md「局域网直连」）：会话的说明里有宿主在局域网里的地址（SessionInfo.lan）、这台手机有一块网卡和它在同一个
// 网段里时，接入先直接连过去：不问服务器要票据、没有开场白，连上就握手（和经中转的一样：宿主要证明它有配对的密钥，证明不了的什么都
// 不发给它）。连不上、握手没成（不在同一个网络里、别处同一个网段的地址、电脑的防火墙挡着、这台手机没让 App 访问本地网络）就照旧经
// 服务器，那台电脑一分钟里不再试。和辅助程序 cli/src/cmd/remote/lan.rs 的 near、dial 一样
import Darwin
import Foundation

enum Lan {
    /// 一处地址连上、握完手最多等这么久（秒；辅助程序是连 0.8 秒、握手 1.5 秒）
    static let wait = 2.5
    /// 直接连没成的那台电脑这么久里不再试（秒；辅助程序的 SKIP_AFTER_MISS）
    static let skipAfterMiss = 60.0

    /// 这台手机的一块 IPv4 网卡：名字、地址、掩码（主机字节序）
    struct Iface: Equatable {
        let name: String
        let addr: UInt32
        let mask: UInt32
    }

    /// 说明里的一个地址（`a.b.c.d:端口`）→ (地址, 端口)；样子不对的（多了前导的 0、正负号）、端口是 0 的是 nil
    static func parse(_ s: String) -> (ip: UInt32, port: UInt16)? {
        let parts = s.split(separator: ":", omittingEmptySubsequences: false)
        guard parts.count == 2, let port = UInt16(parts[1]), port != 0, String(port) == parts[1] else { return nil }
        let quad = parts[0].split(separator: ".", omittingEmptySubsequences: false)
        guard quad.count == 4 else { return nil }
        var ip: UInt32 = 0
        for q in quad {
            guard let b = UInt8(q), String(b) == q else { return nil }
            ip = ip << 8 | UInt32(b)
        }
        return (ip, port)
    }

    /// 这台手机现在的 IPv4 网卡（开着的）：Wi-Fi 和有线网卡（en…）、开着个人热点时连着它的那一块（bridge…）、本机（lo…：测试里宿主在
    /// 127.0.0.1 上）。蜂窝（pdp_ip…）、VPN（utun…、ipsec…）这些不算：经它们连不到同一个局域网里的电脑
    static func ifaces() -> [Iface] {
        var head: UnsafeMutablePointer<ifaddrs>?
        guard getifaddrs(&head) == 0, let first = head else { return [] }
        defer { freeifaddrs(head) }
        var out = [Iface]()
        for p in sequence(first: first, next: { $0.pointee.ifa_next }) {
            let i = p.pointee
            guard i.ifa_flags & UInt32(IFF_UP) != 0, let a = i.ifa_addr, a.pointee.sa_family == UInt8(AF_INET), let m = i.ifa_netmask else {
                continue
            }
            let name = String(cString: i.ifa_name)
            guard ["en", "bridge", "lo"].contains(where: { name.hasPrefix($0) }) else { continue }
            out.append(Iface(name: name, addr: v4(a), mask: v4(m)))
        }
        return out
    }

    /// sockaddr 里的 IPv4 地址（主机字节序）。掩码的 sockaddr 可能比 sockaddr_in 短（sa_len 只到最后一个不是 0 的字节）：只读 sa_len 个
    /// 字节，后面的当 0
    private static func v4(_ sa: UnsafeMutablePointer<sockaddr>) -> UInt32 {
        var b = [UInt8](repeating: 0, count: 8)
        let n = min(Int(sa.pointee.sa_len), b.count)
        b.withUnsafeMutableBytes { $0.copyMemory(from: UnsafeRawBufferPointer(start: UnsafeRawPointer(sa), count: n)) }
        return UInt32(b[4]) << 24 | UInt32(b[5]) << 16 | UInt32(b[6]) << 8 | UInt32(b[7])
    }

    /// ip 和这台手机的某块网卡在同一个网段里（掩码是 0 的不算：那样什么地址都「在同一个网段里」）
    static func near(_ ip: UInt32, _ mine: [Iface]) -> Bool {
        mine.contains { $0.mask != 0 && $0.addr & $0.mask == ip & $0.mask }
    }

    /// 说明里的地址里先试哪几个：和这台手机现在的网卡在同一个网段里的，照说明里的先后
    static func candidates(_ lan: [String], mine: [Iface]) -> [(host: String, port: UInt16)] {
        lan.compactMap { s in
            guard let a = parse(s), near(a.ip, mine), let host = s.split(separator: ":").first else { return nil }
            return (String(host), a.port)
        }
    }

    /// 直接连 host:port、握手（Link 的 direct）：握完手回 Link（以后的事件照旧交给 events），没成回 nil（events 一个都没收到）
    static func dial(host: String, port: UInt16, channel: Channel, cols: Int, rows: Int, readOnly: Bool, first: Bytes?,
                     queue: DispatchQueue, events: Link.Events) async -> Link? {
        let gate = Gate()
        var ev = events
        ev.open = { direct in if gate.open() { events.open(direct) } }
        ev.close = { why in if gate.close() { events.close(why) } }
        let link = Link(host: host, port: port, route: .direct, channel: channel, cols: cols, rows: rows, readOnly: readOnly, first: first,
                        queue: queue, events: ev)
        let ok = await withCheckedContinuation { (c: CheckedContinuation<Bool, Never>) in
            gate.wait(c)
            link.start()
        }
        return ok ? link : nil
    }
}

/// 直接连的那一次：握完手以前关掉的不交出去（这一次算没成，照旧经服务器），握完手以后照常
private final class Gate: @unchecked Sendable {
    private let lock = NSLock()
    private var waiting: CheckedContinuation<Bool, Never>?
    private var opened = false

    func wait(_ c: CheckedContinuation<Bool, Never>) {
        lock.withLock { waiting = c }
    }

    /// 握完手了：回 true（交给 events）
    func open() -> Bool {
        let c = lock.withLock { () -> CheckedContinuation<Bool, Never>? in
            opened = true
            defer { waiting = nil }
            return waiting
        }
        c?.resume(returning: true)
        return true
    }

    /// 关掉了：握完手以后的回 true（交给 events）；以前的回 false，这一次算没成
    func close() -> Bool {
        let (was, c) = lock.withLock { () -> (Bool, CheckedContinuation<Bool, Never>?) in
            defer { waiting = nil }
            return (opened, waiting)
        }
        c?.resume(returning: false)
        return was
    }
}
