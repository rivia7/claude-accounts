import Foundation

// 手指拖动终端、会话里的程序自己翻页时（Claude Code 的全屏界面收滚轮，less、man 收方向键）怎么做得像手机上的列表一样跟手。
// 手机这头只能发滚轮、方向键，翻了几行要等那头重画、画面传回来才知道（隔着网络，几十到几百毫秒）。iOS App 的
// SizedTerminalView 照这里算，这几样不碰界面（ios/Tests/KitTests 测）：
// - ScreenShift：两帧之间是不是有一块连着的行整块挪了几行（翻页），挪的是屏幕上的哪几行（顶上、底下不动的不算）
// - WheelPacer：什么时候发几格。Claude Code 隔得近的滚轮会加速，所以每 50 毫秒最多发一次、一次最多 3 格；
//   照手指的速度提前多要一点（画面传回来时手指已经又走了一段）；那头没照着翻（到顶、到底了）就当它停在那儿
// - ScrollTape：传回来的几帧拼成的一条（按行号记着每一截是哪几行），App 照它摆图
// - ScrollFollow：盖在会挪的那几行上的那一层每一帧摆在哪：跟着手指走；拼出来的那一条到头了就像列表拉过头那样只再走一小段，
//   新的几行到了用弹簧赶上去；松手以后停在整行上（那头停下的地方）
// 为什么这样做、Claude Code 实测的数见 docs/dev/ios.md「滚动」

/// 两帧之间一块连着的行整块往下挪了 k 行（k 是负的：往上挪），挪完在屏幕上是第 top..<bottom 行：往下挪的最上面 k 行、
/// 往上挪的最下面 -k 行是新露出来的。顶上、底下不动的那几行（Claude Code 的输入框、往回翻时顶上那一行提问、
/// 「Jump to bottom」那一行）不在里面
public struct ScreenShift: Equatable, Sendable {
    public let k: Int
    public let top: Int
    public let bottom: Int

    public init(k: Int, top: Int, bottom: Int) {
        self.k = k
        self.top = top
        self.bottom = bottom
    }

    public var region: Range<Int> {
        top..<bottom
    }

    /// old、new：两帧每一行的字（行尾的空白去掉）。挪过的那一块里，有字、挪过以后对得上、原地却对不上的行（证据）
    /// 不到 least 行的不算：空行、一样的几行到处都对得上，看不出挪没挪。对得上的不止一种挪法时取证据多的，再取挪动的那一块大的、
    /// 挪得少的
    public static func find(old: [String], new: [String], least: Int = 3) -> ScreenShift? {
        let n = min(old.count, new.count)
        guard n > least else { return nil }
        let ho = old.prefix(n).map(\.hashValue), hn = new.prefix(n).map(\.hashValue)
        func same(_ i: Int, _ j: Int) -> Bool {
            hn[i] == ho[j] && new[i] == old[j]
        }
        var best: (k: Int, a: Int, b: Int, proof: Int)?
        func consider(_ k: Int, _ a: Int, _ b: Int, _ proof: Int) {
            guard let c = best else {
                best = (k, a, b, proof)
                return
            }
            if (proof, b - a, -abs(k)) > (c.proof, c.b - c.a, -abs(c.k)) { best = (k, a, b, proof) }
        }
        for k in -(n - least)...(n - least) where k != 0 {
            // new[i] 和 old[i - k] 对得上的连着的几段
            let lo = max(0, k), hi = min(n, n + k)
            var start = -1, proof = 0
            for i in lo...hi {
                if i < hi, same(i, i - k) {
                    if start < 0 {
                        start = i
                        proof = 0
                    }
                    if !new[i].isEmpty, !same(i, i) { proof += 1 }
                } else if start >= 0 {
                    consider(k, start, i, proof)
                    start = -1
                }
            }
        }
        guard let b = best, b.proof >= least else { return nil }
        return b.k > 0 ? ScreenShift(k: b.k, top: b.a - b.k, bottom: b.b) : ScreenShift(k: b.k, top: b.a, bottom: b.b - b.k)
    }
}

/// 一帧一帧地看：和认过的上一帧比，是整块挪了（翻页）、没挪（原地改了几行也算），还是认不出来。认不出来的多半是画了一半的一帧
/// （一帧分几次传过来，SwiftTerm 先画了前一半：上面挪了、下面还没动），不拿它当上一帧，等下一帧；接连几帧都认不出来是整屏换了
public struct ScreenWatch: Sendable {
    public enum Seen: Equatable, Sendable {
        case moved(ScreenShift)
        case same
        case unsure
        case lost
    }

    /// 认过的上一帧
    public private(set) var rows: [String]
    /// 挪动的那一块（屏幕上的行）：认出来过一次才有
    public private(set) var region: Range<Int>?
    private var misses = 0

    public init(rows: [String], region: Range<Int>? = nil) {
        self.rows = rows
        self.region = region.flatMap { $0.upperBound <= rows.count && $0.count >= 4 ? $0 : nil }
    }

    public mutating func see(_ new: [String]) -> Seen {
        guard new.count == rows.count else { return .lost }
        if let s = ScreenShift.find(old: rows, new: new), fits(s.region) {
            rows = new
            region = s.region
            misses = 0
            return .moved(s)
        }
        let band = region ?? 0..<new.count
        if band.filter({ rows[$0] == new[$0] }).count * 10 >= band.count * 6 {
            if let r = region { region = Self.trimmed(r, old: rows, new: new) }
            rows = new
            misses = 0
            return .same
        }
        misses += 1
        return misses >= 3 ? .lost : .unsure
    }

    /// 没挪的一帧里原地变了的只有这一块最上面、最下面的一两行：那是不跟着挪的（Claude Code 从最底下往回翻的头一下整块都挪，
    /// 下一帧才在第一行冒出钉住的那一问、最后一行冒出「Jump to bottom」），从这一块里去掉。中间也有变了的（程序在原地改内容）
    /// 不动；去掉以后不到原来的七成也不动
    static func trimmed(_ r: Range<Int>, old: [String], new: [String]) -> Range<Int> {
        let edge = 2
        let changed = r.filter { old[$0] != new[$0] }
        guard !changed.isEmpty, changed.allSatisfy({ $0 < r.lowerBound + edge || $0 >= r.upperBound - edge }) else { return r }
        let top = changed.filter { $0 < r.lowerBound + edge }.map { $0 + 1 }.max() ?? r.lowerBound
        let bottom = changed.filter { $0 >= r.upperBound - edge }.min() ?? r.upperBound
        guard bottom - top >= 4, (bottom - top) * 10 >= r.count * 7 else { return r }
        return top..<bottom
    }

    /// 挪动的那一块像不像真的：头一次至少占屏幕的四成；以后和上次的那一块重合七成以上（画了一半的一帧只挪了上面一截）
    private func fits(_ r: Range<Int>) -> Bool {
        guard let known = region else { return r.count >= 4 && r.count * 5 >= rows.count * 2 }
        let both = max(0, min(r.upperBound, known.upperBound) - max(r.lowerBound, known.lowerBound))
        return both * 10 >= known.count * 7
    }
}

/// 什么时候发几格滚轮（方向键）。行数往下拖、往回看是正：target 是手指要到的地方（第一帧算 0），那头照着翻了（moved）多少记在
/// confirmed，发出去了还没见到的记在 asked 里。只在手指走的方向上发，不往回拉（手指停住时不来回抖）
public struct WheelPacer: Sendable {
    /// 两次之间至少隔开多久（秒）。Claude Code 2.1.336 实测：隔开 40 毫秒以上的一格滚一行，隔得近的加速（16 毫秒一格的滚到
    /// 一格 6 行）；同一次写进去的不超过 3 格、隔开 50 毫秒以上的正好滚几行
    public static let gap = 0.05
    /// 每秒走不到这么多行算停着
    public static let still = 0.5
    /// 多要的那一点（行）：画面上露出半行时那一行也要有
    public static let margin = 0.3
    /// 发了这么久（秒，至少）还没见到挪：那头没照着翻（到顶、到底了，或者这一下它不翻），不再等它
    public static let patience = 0.5

    /// 一次最多几格（Claude Code：同一次写进去的不超过 3 格不加速）
    public let burst: Int
    /// 落后很多（手指甩得快）时一次最多几格：加速就加速，翻了几行照传回来的算（App 照挪动的那一块有几行定：一帧挪得太多就认不出来了）
    public var rush: Int
    /// 提前多要（照手指的速度）：程序翻过一次以后才开（方向键也可能只是在挪光标，像 vim）
    public var leading = false
    public private(set) var asked = 0
    public private(set) var confirmed = 0
    /// 发出去到画面传回来要多久（秒）：照最近几次估
    public private(set) var rtt = 0.15
    /// 往哪边走（1 往回看、-1 往新的看、0 还没动）
    public private(set) var heading = 0
    /// 松手以后要停在哪一行（rest 定的；那头翻过了头、翻不动了照那头停下的地方改）
    public private(set) var goal: Int?
    private var lastSend = -Double.infinity
    private var lastHeard = -Double.infinity
    /// 发了还没见到的：什么时候发的、几格
    private var waiting: [(at: Double, n: Int)] = []

    /// rtt、leading：上一次拖动时估出来的（同一个会话里差不多）
    public init(burst: Int = 3, rush: Int = 8, rtt: Double = 0.15, leading: Bool = false) {
        self.burst = burst
        self.rush = rush
        self.rtt = min(1, max(0.03, rtt))
        self.leading = leading
    }

    /// 还有发了没见到的
    public var pending: Bool {
        asked != confirmed
    }

    /// 现在该发几格（带正负，0 是不发）：手指要到 target、每秒走 velocity 行。hold：手指按着不动了一会儿，那头停到手指最近的
    /// 那一行（提前多要了的退回来：松手时画面不再往前滑）
    public mutating func due(target: Double, velocity: Double, now: Double, hold: Bool = false) -> Int {
        if hold { return drive(to: Int(target.rounded()), now: now) }
        if velocity > Self.still { heading = 1 } else if velocity < -Self.still { heading = -1 }
        guard heading != 0, now - lastSend >= Self.gap else { return 0 }
        let lead = leading ? abs(velocity) * rtt + Self.margin : 0
        let want = heading > 0 ? Int((target + lead - 1e-6).rounded(.up)) : Int((target - lead + 1e-6).rounded(.down))
        let short = want - asked
        // 发了没见到的不超过这么多：那头不照着翻（到顶了）时不越攒越多，回头时也差不出去多少
        let room = max(2 * burst, Int((abs(velocity) * rtt * 1.5).rounded(.up)) + 2 * burst) - abs(asked - confirmed)
        guard short * heading > 0, room > 0 else { return 0 }
        let n = heading * min(abs(short), abs(short) > 3 * burst ? max(burst, rush) : burst, room)
        asked += n
        lastSend = now
        waiting.append((now, n))
        return n
    }

    /// 松手了（惯性也停了）：定下停在哪一行（goal）。已经要了的照算（提前多要的那一点算手指甩出去的），没要够的要到 target 最近的整行
    @discardableResult
    public mutating func rest(target: Double) -> Int {
        let near = Int(target.rounded())
        let g = heading > 0 ? max(asked, near) : heading < 0 ? min(asked, near) : near
        goal = g
        return g
    }

    /// 松手以后又拖起来了
    public mutating func resume() {
        goal = nil
    }

    /// 往 goal 走：还没要到的现在要（带正负的格数，0 是不发）
    public mutating func toward(now: Double) -> Int {
        guard let goal else { return 0 }
        return drive(to: goal, now: now)
    }

    /// 要到 line（可以往回）：一次最多 burst 格，发了没见到的不超过两次的量
    private mutating func drive(to line: Int, now: Double) -> Int {
        guard now - lastSend >= Self.gap, line != asked, abs(asked - confirmed) < 2 * burst else { return 0 }
        let n = max(-burst, min(burst, line - asked))
        asked += n
        lastSend = now
        waiting.append((now, n))
        return n
    }

    /// 停稳了：松手了，那头停在了 goal，没有发了没见到的
    public var arrived: Bool {
        goal != nil && goal == confirmed && !pending
    }

    /// 画面挪了 k 行（ScreenShift 认出来的）
    public mutating func moved(_ k: Int, now: Double) {
        guard k != 0 else { return }
        let short = asked - confirmed
        confirmed += k
        lastHeard = now
        defer {
            // 松手以后那头翻过了要停的那一行（加速了、自己挪了）：停在那头停下的地方
            if let g = goal, k > 0 ? confirmed > g : confirmed < g { goal = confirmed }
        }
        guard short != 0, (short > 0) == (k > 0) else {
            asked += k   // 那头自己挪的（停在最下面时来了新的输出）：要了的还在后面
            return
        }
        leading = true
        if let first = waiting.first {
            rtt = min(1, max(0.03, rtt * 0.7 + (now - first.at) * 0.3))
        }
        var left = abs(k)
        while left > 0, let w = waiting.first {
            if abs(w.n) <= left {
                left -= abs(w.n)
                waiting.removeFirst()
            } else {
                waiting[0].n = w.n > 0 ? w.n - left : w.n + left
                left = 0
            }
        }
        if (confirmed - asked) * k > 0 || waiting.isEmpty {
            asked = confirmed   // 翻得比要的多（加速了）：照那头的
            waiting.removeAll()
        }
    }

    /// 最早发的那一下等太久了、这期间也没见到挪（每一帧问一下）：当那头停在 confirmed，没见到的不要了。true 是刚放弃
    public mutating func expire(now: Double) -> Bool {
        guard let first = waiting.first, now - max(first.at, lastHeard) > max(Self.patience, 4 * rtt) else { return false }
        asked = confirmed
        waiting.removeAll()
        if goal != nil { goal = confirmed }
        return true
    }

    /// 新的一次拖动：从这一帧算起（rtt、程序翻不翻留着）
    public mutating func restart() {
        asked = 0
        confirmed = 0
        heading = 0
        goal = nil
        lastSend = -Double.infinity
        lastHeard = -Double.infinity
        waiting.removeAll()
    }
}

/// 传回来的几帧拼成的一条：每一截是一帧里挪动的那几行。行号：第一帧屏幕上的第 r 行是 r，那头往下挪了 P 行以后屏幕上的第 r 行是
/// r - P。最后一截是最近的一帧（盖在前面的上面），前面的是以前几帧里挪出屏幕的（往回拖时还用得着），离得远的不留（每一截在手机上是
/// 一条整屏宽的图）
public struct ScrollTape: Sendable {
    public struct Piece: Equatable, Sendable {
        public let id: Int
        public let lines: Range<Int>
        /// 这一截是那头翻到第几行时的画面（App 从那一帧的图里裁：屏幕上的第 lines.lowerBound + at 行起）
        public let at: Int
    }

    /// 最近这一帧以外，两头各留多少行
    public let keep: Int
    public private(set) var pieces: [Piece] = []
    private var next = 0
    private var last: (region: Range<Int>, at: Int)?

    public init(keep: Int) {
        self.keep = keep
    }

    /// 最近的一帧：屏幕上挪动的是 region 这几行，那头翻到了 at。返回这一帧的那一截、从上一帧里留下的几截（App 从上一帧的图里裁）、
    /// 不要了的几截的编号
    public mutating func land(region: Range<Int>, at: Int) -> (current: Piece, kept: [Piece], dropped: [Int]) {
        let lines = (region.lowerBound - at)..<(region.upperBound - at)
        var kept: [Piece] = [], dropped: [Int] = []
        if let last, let cur = pieces.last {
            pieces.removeLast()
            dropped.append(cur.id)
            // 上一帧挪动的那几行里，这一帧也在挪的那一块（盖在上面、不跟着挪的那几行不留），减掉这一帧自己就有的
            let rows = max(last.region.lowerBound, region.lowerBound)..<max(last.region.lowerBound, region.lowerBound, min(last.region.upperBound, region.upperBound))
            let old = (rows.lowerBound - last.at)..<(rows.upperBound - last.at)
            for r in Self.minus(old, lines) {
                let p = Piece(id: next, lines: r, at: last.at)
                next += 1
                pieces.append(p)
                kept.append(p)
            }
        }
        let window = (lines.lowerBound - keep)..<(lines.upperBound + keep)
        pieces.removeAll { p in
            let gone = lines.lowerBound <= p.lines.lowerBound && p.lines.upperBound <= lines.upperBound || !p.lines.overlaps(window)
            if gone { dropped.append(p.id) }
            return gone
        }
        kept.removeAll { k in dropped.contains(k.id) }
        let current = Piece(id: next, lines: lines, at: at)
        next += 1
        pieces.append(current)
        last = (region, at)
        return (current, kept, dropped)
    }

    /// 拼出来的、连着最近这一帧的那一段（行号）
    public var covered: Range<Int>? {
        guard let cur = pieces.last else { return nil }
        var lo = cur.lines.lowerBound, hi = cur.lines.upperBound
        var grew = true
        while grew {
            grew = false
            for p in pieces where p.lines.lowerBound <= hi && p.lines.upperBound >= lo {
                if p.lines.lowerBound < lo || p.lines.upperBound > hi {
                    lo = min(lo, p.lines.lowerBound)
                    hi = max(hi, p.lines.upperBound)
                    grew = true
                }
            }
        }
        return lo..<hi
    }

    /// a 减掉 b：剩下的零到两段
    static func minus(_ a: Range<Int>, _ b: Range<Int>) -> [Range<Int>] {
        guard a.overlaps(b) else { return a.isEmpty ? [] : [a] }
        var out: [Range<Int>] = []
        if a.lowerBound < b.lowerBound { out.append(a.lowerBound..<b.lowerBound) }
        if b.upperBound < a.upperBound { out.append(b.upperBound..<a.upperBound) }
        return out
    }
}

/// 盖在会挪的那几行上的那一层每一帧摆在哪（position，行，和 WheelPacer 的 target 一样往回看是正）。手指（惯性）挪到哪就跟到哪，
/// 一点不差；拼出来的那一条到头了（lo...hi 以外：再挪就露出空着的行）像列表拉过头那样越拉越费劲，最多再走 stretch 行；
/// 那一条长了（新的几行到了）、target 跳了（松手停在整行上、那头没照着翻退回来）用临界阻尼的弹簧过去，不跳
public struct ScrollFollow: Sendable {
    /// 拉过头最多再走几行
    public static let stretch = 2.0
    /// 弹簧多快（每秒）：差出去的 0.15 秒左右收回来
    public static let omega = 32.0
    public private(set) var position = 0.0
    public private(set) var target = 0.0
    private var err = 0.0
    private var errV = 0.0
    private var lo = 0.0
    private var hi = 0.0

    public init() {}

    /// 拼出来的那一条能摆到哪：position 在 lo...hi 里时画面上没有空着的行
    public mutating func bound(lo: Double, hi: Double) {
        let before = goal
        self.lo = min(lo, hi)
        self.hi = max(lo, hi)
        err -= goal - before
        position = goal + err
    }

    /// 手指（惯性）挪到了 t
    public mutating func follow(_ t: Double) {
        target = t
        position = goal + err
    }

    /// target 跳到 t：画面不跳，弹簧带过去
    public mutating func jump(_ t: Double) {
        let before = goal
        target = t
        err -= goal - before
        position = goal + err
    }

    /// 画面就摆在 p（那头已经翻到那儿、这一层刚盖上时），再用弹簧去 target
    public mutating func hold(_ p: Double) {
        err = p - goal
        errV = 0
        position = p
    }

    /// 过了 dt 秒
    public mutating func step(_ dt: Double) {
        let w = Self.omega, e = err, v = errV, x = exp(-w * dt)
        err = (e + (v + w * e) * dt) * x
        errV = (v - w * (v + w * e) * dt) * x
        position = goal + err
    }

    /// 停稳了：在目标上（拉过头的不算）、几乎不动了
    public var settled: Bool {
        abs(err) < 0.002 && abs(errV) < 0.05 && target >= lo - 1e-9 && target <= hi + 1e-9
    }

    private var goal: Double {
        if target > hi { return hi + Self.pull(target - hi) }
        if target < lo { return lo - Self.pull(lo - target) }
        return target
    }

    /// 拉过头 x 行时画面走多少（UIScrollView 拉过头的那条曲线：一开始走一半多，越拉越费劲，最多 stretch）
    static func pull(_ x: Double) -> Double {
        (1 - 1 / (x * 0.55 / stretch + 1)) * stretch
    }
}
