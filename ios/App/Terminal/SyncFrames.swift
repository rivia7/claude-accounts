import Foundation

/// 终端的同步输出（DEC 2026：`CSI ?2026h` 开始、`CSI ?2026l` 结束；Codex、Antigravity 每画一帧都这样包着）在这里攒成一整块再交给 SwiftTerm，
/// 这两个标记不交。SwiftTerm 自己处理的话，每一帧结束时把整屏都标成要重画（`Terminal.endSynchronizedOutput` 的 `refresh`），4K 屏上一次
/// 7–16 毫秒，一秒几十次；攒好一起交，它照平常只重画变了的行。写到一半的一帧也画不出来：一整块是一次 feed，SwiftTerm 画在 feed 之后。
/// 开始了一直没结束的（程序死了），过 `timeout` 秒照原样交出去（和 SwiftTerm 一样）。Mac App、iOS App 共用这一份（macos/build.sh 把它编进 Mac App）
struct SyncFrames {
    static let begin = Array("\u{1b}[?2026h".utf8)
    static let end = Array("\u{1b}[?2026l".utf8)
    static let timeout = 1.0

    /// 正在攒一帧：收到了开始、还没收到结束
    private(set) var holding = false
    /// 第几次开始攒（等超时的照它认是不是还是那一次）
    private(set) var holds = 0
    private var held: [UInt8] = []
    /// 上一块最后几个字节可能是标记的前一半：和下一块接起来再看
    private var tail: [UInt8] = []

    /// 收到的一块：返回现在可以交给终端的（可能是空的）。开始、结束的标记拿掉，中间的攒着，到结束时接在后面一起交
    mutating func take<C: Collection>(_ bytes: C) -> [UInt8] where C.Element == UInt8 {
        let input = tail.isEmpty ? Array(bytes) : tail + bytes
        tail = []
        var out: [UInt8] = []
        var start = 0
        var i = 0
        let n = input.count
        func pass(_ upTo: Int) {
            guard upTo > start else { return }
            if holding {
                held.append(contentsOf: input[start..<upTo])
            } else {
                out.append(contentsOf: input[start..<upTo])
            }
        }
        while i < n {
            guard input[i] == 0x1b else {
                i += 1
                continue
            }
            let mark = input[i..<min(n, i + Self.begin.count)]
            if mark.count == Self.begin.count {
                if mark.elementsEqual(Self.begin) {
                    pass(i)
                    if !holding {
                        holding = true
                        holds += 1
                    }
                    i += mark.count
                    start = i
                    continue
                }
                if mark.elementsEqual(Self.end) {
                    pass(i)
                    if holding {
                        holding = false
                        out.append(contentsOf: held)
                        held = []
                    }
                    i += mark.count
                    start = i
                    continue
                }
            } else if Self.begin.starts(with: mark) || Self.end.starts(with: mark) {
                pass(i)
                tail = Array(mark)
                start = n
                break
            }
            i += 1
        }
        pass(n)
        return out
    }

    /// 攒着的、等着看的全部交出去（超时了，或者回放换了一段）：照原样画
    mutating func flush() -> [UInt8] {
        let out = held + tail
        held = []
        tail = []
        holding = false
        return out
    }
}
