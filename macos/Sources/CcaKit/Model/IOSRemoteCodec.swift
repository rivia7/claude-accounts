import Foundation

/// Swipt 远程画面与控制协议（`swipt-remote.1`，参考 Swipt `DeviceHub`）：
/// 服务端先发 `hello` 文本消息，随后以 13 字节头二进制记录流下发 RTP HEVC 视频包，并接收归一化触控、按键、文字输入与解锁请求。
nonisolated enum IOSRemoteProtocol {
    static let name = "swipt-remote.1"
}

nonisolated struct IOSRemoteHello: Decodable, Sendable, Equatable {
    nonisolated struct Screen: Decodable, Sendable, Equatable {
        let width: Double
        let height: Double
        let scale: Double
        let orientation: String
    }

    nonisolated struct Video: Decodable, Sendable, Equatable {
        let width: Int
        let height: Int
        let scale: Double
    }

    let type: String
    let name: String
    let model: String
    let os: String
    let build: String
    let screen: Screen
    let video: Video
}

nonisolated struct IOSRemotePoint: Sendable, Equatable {
    let x: Double
    let y: Double
}

nonisolated enum IOSRemoteInput: Sendable, Equatable {
    case touch([IOSRemotePoint])
    case button(String, down: Bool)
    case key(String)
    case text(String)
    case unlock
    case keyframe

    var message: String {
        let object: [String: Any]
        switch self {
        case .touch(let points):
            object = ["type": "touch", "points": points.map { ["x": $0.x, "y": $0.y] }]
        case .button(let name, let down):
            object = ["type": "button", "name": name, "down": down]
        case .key(let combo):
            object = ["type": "key", "combo": combo]
        case .text(let text):
            object = ["type": "text", "text": text]
        case .unlock:
            object = ["type": "unlock"]
        case .keyframe:
            object = ["type": "keyframe"]
        }
        let data = (try? JSONSerialization.data(withJSONObject: object)) ?? Data()
        return String(decoding: data, as: UTF8.self)
    }
}

/// 由一组 RTP HEVC 包重组出的一帧（Access Unit）。
nonisolated struct IOSAccessUnit: Sendable, Equatable {
    var nals: [Data] = []
    let timestamp: UInt32
    let profile: UInt16
    var damaged = false

    static func type(of nal: Data) -> Int {
        guard let first = nal.first else { return -1 }
        return Int((first >> 1) & 0x3f)
    }

    var isKeyframe: Bool {
        nals.contains { (16...23).contains(Self.type(of: $0)) }
    }

    /// 顺时针旋转几个 90° 后画面正立（来自 CoreDevice 显示服务在 RTP 扩展头 `0x9000` 里给出的方向）。
    var turns: Int {
        guard profile & 0xf000 == 0x9000 else { return 0 }
        return [0, 2, 3, 1][Int((profile >> 8) & 3)]
    }
}

/// 从 `swipt-remote.1` 二进制消息（13 字节记录头 + RTP 包）重组 RFC 7798 HEVC Access Unit：
/// 支持单 NALU、聚合包（AP=48）与分片包（FU=49），丢包时标记 `damaged` 以触发请求关键帧。
nonisolated struct IOSHEVCDepacketizer: Sendable {
    private var current: IOSAccessUnit?
    private var fragment: Data?
    private var lastSequence: UInt16?

    mutating func reset() {
        current = nil
        fragment = nil
        lastSequence = nil
    }

    /// 解析一条 `swipt-remote.1` 二进制消息（每条记录：`[8B 到达纳秒][1B RTCP 标志][4B 大端长度][RTP/RTCP 负载]`）。
    mutating func extractRecords(_ data: Data, into units: inout [IOSAccessUnit]) {
        data.withUnsafeBytes { raw in
            var offset = 0
            while offset + 13 <= raw.count {
                let length = Int(raw[offset + 9]) << 24
                    | Int(raw[offset + 10]) << 16
                    | Int(raw[offset + 11]) << 8
                    | Int(raw[offset + 12])
                let start = offset + 13
                guard length >= 0, start + length <= raw.count else { break }
                if raw[offset + 8] == 0 {
                    push(UnsafeRawBufferPointer(rebasing: raw[start ..< start + length]), into: &units)
                }
                offset = start + length
            }
        }
    }

    mutating func push(_ packet: UnsafeRawBufferPointer, into done: inout [IOSAccessUnit]) {
        let length = packet.count
        guard length >= 12, packet[0] >> 6 == 2 else { return }
        let marker = packet[1] & 0x80 != 0
        let sequence = UInt16(packet[2]) << 8 | UInt16(packet[3])
        let timestamp = UInt32(packet[4]) << 24 | UInt32(packet[5]) << 16 | UInt32(packet[6]) << 8 | UInt32(packet[7])
        var offset = 12 + 4 * Int(packet[0] & 0x0f)
        var profile: UInt16 = 0
        if packet[0] & 0x10 != 0 {
            guard length >= offset + 4 else { return }
            profile = UInt16(packet[offset]) << 8 | UInt16(packet[offset + 1])
            let words = Int(packet[offset + 2]) << 8 | Int(packet[offset + 3])
            offset += 4 + 4 * words
        }
        var end = length
        if packet[0] & 0x20 != 0 {
            guard end > 0 else { return }
            end -= Int(packet[end - 1])
        }
        guard offset + 2 <= end else { return }
        let gap = lastSequence.map { sequence != $0 &+ 1 } ?? false
        lastSequence = sequence
        if let unit = current, unit.timestamp != timestamp {
            var finished = unit
            if fragment != nil {
                finished.damaged = true
                fragment = nil
            }
            done.append(finished)
            current = nil
        }
        var unit = current ?? IOSAccessUnit(timestamp: timestamp, profile: profile)
        if gap {
            unit.damaged = true
            fragment = nil
        }
        let payload = UnsafeRawBufferPointer(rebasing: packet[offset ..< end])
        switch (payload[0] >> 1) & 0x3f {
        case 48:
            addAggregated(payload, to: &unit)
        case 49:
            addFragment(payload, to: &unit)
        default:
            unit.nals.append(Data(payload))
        }
        if marker {
            done.append(unit)
            current = nil
            fragment = nil
        } else {
            current = unit
        }
    }

    private func addAggregated(_ payload: UnsafeRawBufferPointer, to unit: inout IOSAccessUnit) {
        var at = 2
        while at + 2 <= payload.count {
            let size = Int(payload[at]) << 8 | Int(payload[at + 1])
            at += 2
            guard size > 0, at + size <= payload.count else {
                unit.damaged = true
                return
            }
            unit.nals.append(Data(UnsafeRawBufferPointer(rebasing: payload[at ..< at + size])))
            at += size
        }
    }

    private mutating func addFragment(_ payload: UnsafeRawBufferPointer, to unit: inout IOSAccessUnit) {
        guard payload.count > 3 else {
            unit.damaged = true
            return
        }
        let header = payload[2]
        let rest = UnsafeRawBufferPointer(rebasing: payload[3...])
        if header & 0x80 != 0 {
            var start = Data([(payload[0] & 0x81) | ((header & 0x3f) << 1), payload[1]])
            start.append(contentsOf: rest)
            fragment = start
        } else if fragment != nil {
            fragment?.append(contentsOf: rest)
        } else {
            unit.damaged = true
        }
        if header & 0x40 != 0, let complete = fragment {
            unit.nals.append(complete)
            fragment = nil
        }
    }
}
