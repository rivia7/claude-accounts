import Foundation

// 手指拖动终端、会话里的程序自己翻页时（Claude Code 的全屏界面收滚轮，less、man 收方向键）怎么做得像手机上的列表一样跟手。
// 手机这头只能发滚轮、方向键，翻了几行要等那头重画、画面传回来才知道（隔着网络，几十到几百毫秒）。iOS App 的
// SizedTerminalView 照这里算，这几样不碰界面（ios/Tests/KitTests 测）：
// - ScreenShift：两帧之间是不是有一块连着的行整块挪了几行（翻页），挪的是屏幕上的哪几行（顶上、底下不动的不算）
// - WheelPacer：什么时候发几格。Claude Code 隔得近的滚轮会加速，所以每 50 毫秒最多发一次、一次最多 3 格；
//   照手指的速度和来回提前多要（画面传回来时手指已经又走了一个多来回）；松手停在手指停下的那一行，多要了的退回来
//   （一个来回里能发几次就发几次）；传回来的少了（被吞了一格）马上再要，晚到的照那头自己挪的算；那头没照着翻（到顶、到底了）
//   就当它停在那儿
// - ScrollTape：传回来的几帧拼成的一条（按行号记着每一截是哪几行），App 照它摆图
// - ScrollFollow：盖在会挪的那几行上的那一层每一帧摆在哪：一直跟着手指走，还有几行在路上时先走过去（没到的几行露出终端的底色，
//   到了补上）；拼出来的那一条到头了、那头翻不动了就像列表拉过头那样只再走一小段，用弹簧收回来；松手以后停在整行上
// - FramePacer：盖着的那一层每秒走几帧：屏幕最高，主线程跟不上时降到稳定的 60；DragStats：上一次拖动的几个数（「显示拖动统计」）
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
    /// 提前多要：手指每秒走 v 行时要到手指前面 v ×（leadRTT × 来回 + leadBase）+ leadLines 行（最多 reach 行）。画面传回来时手指
    /// 已经又走了一个来回，来回忽长忽短，每 50 毫秒才发一次：要的一直比手指先到，拼出来的那一条就一直在手指前面
    public static let leadRTT = 1.5
    public static let leadBase = 0.1
    public static let leadLines = 2.0
    /// 发了没见到的，最早发的那一下过了 hopeRTT × 来回 + hopeBase 秒还没传回来：不再指望它（到顶、到底了），画面不再往没拼出来的
    /// 地方走（expected）。从发的时候算，不从最近一次见到挪算：提前多要的那几下比手指早到，到了头手指还没到就收住了
    public static let hopeRTT = 1.5
    public static let hopeBase = 0.1
    /// 最近一次发的过了 quietRTT × 来回 + quietBase 秒：发的都该传回来了（再挪的是那头自己挪的；松手以后停稳了也要等到这时候：
    /// 不算数了的那几下——等太久不要了的、加速翻过了头当都到了的——也许还在路上）
    public static let quietRTT = 1.5
    public static let quietBase = 0.05
    /// 发了这么久（秒，至少）还没见到挪：那头没照着翻（到顶、到底了，或者这一下它不翻），不再等它
    public static let patience = 0.5
    /// 松手以后最近一次发的以后传回来过挪、那头又这么久（秒，至少；或者半个来回）没再挪：还没见到的当被吞了（toward）
    public static let lull = 0.1

    /// 一次最多几格（Claude Code：同一次写进去的不超过 3 格不加速）
    public let burst: Int
    /// 落后很多（手指甩得快）时一次最多几格：加速就加速，翻了几行照传回来的算（App 照挪动的那一块有几行定：一帧挪得太多就认不出来了）。
    /// 那头头一次传回来以前不用（头一次挪得太多也认不出来）
    public var rush: Int
    /// 提前多要最多几行（reach(rows:)）：那头翻得再远，手指那儿的几行在拼出来的那一条里也还留着
    public let reach: Int
    /// 提前多要（照手指的速度）：程序翻过一次以后才开（方向键也可能只是在挪光标，像 vim）
    public var leading = false
    public private(set) var asked = 0
    public private(set) var confirmed = 0
    /// 发出去到画面传回来要多久（秒）：照最近几次估
    public private(set) var rtt = 0.15
    /// 往哪边走（1 往回看、-1 往新的看、0 还没动）
    public private(set) var heading = 0
    /// 松手以后要停在哪一行（rest 定的，手指停下的那一行；那头自己挪了、翻不动了、再要了还不动照那头停下的地方改）
    public private(set) var goal: Int?
    private var lastSend = -Double.infinity
    private var lastHeard = -Double.infinity
    /// 发了还没见到的：什么时候发的、几格
    private var waiting: [(at: Double, n: Int)] = []
    /// 翻不动的那一头（expire 放弃的那几格往哪边：到顶、到底了）：往这边在路上的不指望（expected），那头往这边翻了就忘掉
    private var stuck = 0
    /// 这一次拖动里那头翻到过的最小、最大的一行（confirmed）：松手以后要停的那一行那头到过没有（expire）
    private var low = 0, high = 0
    /// 松手以后等太久、丢掉没见到的接着走过一次了，这以后还没见到那头照着翻（expire：再这样就停在那头停下的地方）
    private var retried = false
    /// 松手以后当被吞了不等了的那几格（什么时候发的、几格）：也许只是网络卡了还在路上。晚到了照那头自己挪的算（不改 goal，多翻了的
    /// 由 toward 退回来）；停稳前等它们（arrived），那头这么久（patience 或者 4 个来回）没再挪就不等了（expire）
    private var late: [(at: Double, n: Int)] = []
    /// 最近一次见到那头照着发的翻（松手以后还在往 goal 走：App 照它定还等不等）
    public private(set) var answeredAt = -Double.infinity

    /// rtt、leading：上一次拖动时估出来的（同一个会话里差不多）
    public init(burst: Int = 3, rush: Int = 8, rtt: Double = 0.15, leading: Bool = false, reach: Int = WheelPacer.reach(rows: 0)) {
        self.burst = burst
        self.rush = rush
        self.rtt = min(1, max(0.03, rtt))
        self.leading = leading
        self.reach = reach
    }

    /// 屏幕有 rows 行时提前多要最多几行：拼出来的那一条两头各留的（ScrollTape.keep）的四分之三
    public static func reach(rows: Int) -> Int {
        ScrollTape.keep(rows: rows) * 3 / 4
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
        let ahead = lead(for: velocity)
        let want = heading > 0 ? Int((target + ahead - 1e-6).rounded(.up)) : Int((target - ahead + 1e-6).rounded(.down))
        let short = want - asked
        // 发了没见到的不超过这么多（多要的那几行、一个半来回里手指走的，再加两次的量）：那头不照着翻（到顶了）时不越攒越多，
        // 回头时也差不出去多少
        let room = Int((ahead + abs(velocity) * rtt * 1.5).rounded(.up)) + 2 * burst - abs(asked - confirmed)
        guard short * heading > 0, room > 0 else { return 0 }
        let n = heading * min(abs(short), abs(short) > 3 * burst && lastHeard > -.infinity ? max(burst, rush) : burst, room)
        asked += n
        lastSend = now
        waiting.append((now, n))
        return n
    }

    /// 手指每秒走 velocity 行时提前多要几行（程序还没翻过时不多要）
    public func lead(for velocity: Double) -> Double {
        leading ? min(Double(reach), abs(velocity) * (Self.leadRTT * rtt + Self.leadBase) + Self.leadLines) : 0
    }

    /// 松手了（惯性也停了）：停在手指最近的那一行（goal）。提前多要了的、加速翻过了头的由 toward 退回来（画面照拼出来的那一条摆着，
    /// 看不出来）；那一头已经翻不动了（stuck）就停在那头停下的地方
    @discardableResult
    public mutating func rest(target: Double) -> Int {
        var g = Int(target.rounded())
        if stuck * (g - confirmed) > 0 { g = confirmed }
        goal = g
        retried = false
        return g
    }

    /// 松手以后又拖起来了
    public mutating func resume() {
        goal = nil
    }

    /// 往 goal 走：还没要到的现在要（带正负的格数，0 是不发）。最近一次发的以后传回来过挪、那头又静下来了（lull），还有没见到的：
    /// 当被吞了（Claude Code 停了一会儿以后的头一格：拖动开始的那一下、往回退的头一下），照见到的接着走，往回退也不再等它——等到
    /// expire 再要，再要的头一格又是停了一会儿以后的。也许只是网络卡了：记进 late，晚到了多翻的再退回来。一下也没传回来的（到顶、
    /// 到底了，或者整个被吞了）由 expire 等
    public mutating func toward(now: Double) -> Int {
        guard let goal else { return 0 }
        if !waiting.isEmpty, lastHeard > lastSend, now - lastHeard > max(Self.lull, rtt / 2) {
            late.append((lastSend, asked - confirmed))
            forget()
        }
        return drive(to: goal, now: now)
    }

    /// 要到 line（可以往回）：一次最多 burst 格、隔开 gap 秒（Claude Code 不加速），发了没见到的最多一个来回里能发的那几次（至少两次：
    /// 来回长、退得多时也退得快）；要往回时先等往前发的都见到（两头的混在一起，传回来的一帧分不清是哪一下的）
    private mutating func drive(to line: Int, now: Double) -> Int {
        guard now - lastSend >= Self.gap, line != asked, abs(asked - confirmed) < max(2, Int((rtt / Self.gap).rounded(.up))) * burst,
              (line - asked) * (asked - confirmed) >= 0 else { return 0 }
        let n = max(-burst, min(burst, line - asked))
        asked += n
        lastSend = now
        waiting.append((now, n))
        return n
    }

    /// 停稳了：松手了，那头停在了 goal，没有发了没见到的、不等了的也不在路上了（late），最近一次发的也该传回来了（quietRTT）
    public func arrived(now: Double) -> Bool {
        goal != nil && goal == confirmed && !pending && late.isEmpty && now - lastSend > Self.quietRTT * rtt + Self.quietBase
    }

    /// 画面挪了 k 行（ScreenShift 认出来的）
    public mutating func moved(_ k: Int, now: Double) {
        guard k != 0 else { return }
        // 没有发了没见到的、最近也没发过：那头自己挪的（停在最下面时来了新的输出）
        let alone = waiting.isEmpty && now - lastSend > Self.quietRTT * rtt + Self.quietBase
        let short = asked - confirmed
        confirmed += k
        lastHeard = now
        low = min(low, confirmed)
        high = max(high, confirmed)
        if stuck * k > 0 { stuck = 0 }
        var lateCame = false
        defer {
            // 松手以后那头自己挪过了要停的那一行：停在那头停下的地方（发过去的那几下翻过了头的由 toward 退回来；不等了的晚到了不算）
            if alone, !lateCame, let g = goal, k > 0 ? confirmed > g : confirmed < g { goal = confirmed }
        }
        guard short != 0, (short > 0) == (k > 0) else {
            asked += k   // 那头自己挪的（停在最下面时来了新的输出）、不等了的晚到了：要了的还在后面
            lateCame = came(k)
            return
        }
        leading = true
        answeredAt = now
        retried = false
        // 还有不等了的没到时不估来回：传回来的这一帧也许是它的（配给了后来再要的那一下，估出来的就短了）
        if late.isEmpty, let first = waiting.first {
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
        if left > 0 { _ = came(k > 0 ? left : -left) }
        if (confirmed - asked) * k > 0 || waiting.isEmpty {
            forget()   // 翻得比要的多（加速了、不等了的晚到了）：照那头的
        }
    }

    /// 最早发的那一下等太久了、这期间也没见到挪（每一帧问一下）：没见到的不要了，当那头停在 confirmed（到顶、到底了），往那边的
    /// 不再指望（stuck）。松手以后要停的那一行那头到过（再要的那一下整个被吞了）：接着往那儿走一次，再要了还不动才停在那头停下的
    /// 地方。不等了的（late）那头这么久没再挪也不等了。true 是刚放弃（不等了的到期不算）
    public mutating func expire(now: Double) -> Bool {
        late.removeAll { now - max($0.at, lastHeard) > max(Self.patience, 4 * rtt) }
        guard let first = waiting.first, now - max(first.at, lastHeard) > max(Self.patience, 4 * rtt) else { return false }
        forget()
        guard let g = goal, (low...high).contains(g) else {
            stuck = first.n > 0 ? 1 : -1
            if goal != nil { goal = confirmed }
            return true
        }
        if retried { goal = confirmed }
        retried = true
        return true
    }

    /// 发了没见到的都不算了：照那头翻到的重新算
    private mutating func forget() {
        asked = confirmed
        waiting.removeAll()
    }

    /// 那头挪了 k 行，里面有不等了的晚到了（同一个方向的）：到了的不再等。true 是有
    private mutating func came(_ k: Int) -> Bool {
        var left = abs(k), any = false
        while left > 0, let i = late.firstIndex(where: { $0.n * k > 0 }) {
            any = true
            if abs(late[i].n) <= left {
                left -= abs(late[i].n)
                late.remove(at: i)
            } else {
                late[i].n += k > 0 ? -left : left
                left = 0
            }
        }
        return any
    }

    /// 还在路上的那几下都到了以后，那头翻到哪一行（nil：没有在路上的，或者不指望了）：画面先照手指走到还没拼出来的地方
    /// （ScrollFollow.expect）。早该传回来的（hopeRTT）、往翻不动的那一头的（stuck）不指望
    public func expected(now: Double) -> Int? {
        let net = asked - confirmed
        guard net != 0, let first = waiting.first, stuck * net <= 0,
              now - first.at <= Self.hopeRTT * rtt + Self.hopeBase else { return nil }
        return asked
    }

    /// 那头翻到的地方比 target 往手指走的方向（heading）多出去几行，没多出去是 0：头一次盖上时画面摆在那头翻到的地方，
    /// 多出去的（多要的、程序加速多翻的）手指从那儿算起，画面不往回退
    public func ahead(of target: Double) -> Double {
        let d = Double(confirmed) - target
        return d * Double(heading) > 0 ? d : 0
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
        stuck = 0
        low = 0
        high = 0
        retried = false
        late.removeAll()
        answeredAt = -Double.infinity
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

    /// 最近这一帧以外，两头各留多少行（keep(rows:)）
    public let keep: Int
    public private(set) var pieces: [Piece] = []
    private var next = 0
    private var last: (region: Range<Int>, at: Int)?

    public init(keep: Int) {
        self.keep = keep
    }

    /// 屏幕有 rows 行时两头各留多少行：至少 16 行，屏幕高的留一屏
    public static func keep(rows: Int) -> Int {
        max(16, rows)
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
/// 一点不差：拼出来的那一条（lo...hi）还没到、但还有几行在路上时（expect）先走过去，没到的几行露出终端的底色，到了补上；
/// 再往外（那头翻不动了）像列表拉过头那样越拉越费劲，最多再走 stretch 行；那一条长了（新的几行到了）、target 跳了（松手停在整行上、
/// 那头没照着翻退回来）用临界阻尼的弹簧过去，不跳。在路上的不指望了（指望的少了）时画面已经走过去的那一截留着（reached）：
/// 手指按着、惯性带着时画面只跟着手指走，不自己往回退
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
    private var coming: Double?
    /// 不指望了时画面已经走到的、拼出来的那一条还没到的地方：再往外从这儿算拉过头；拼出来的赶上来了、手指退回那一条里就不要了
    private var reached: Double?

    public init() {}

    /// 拼出来的那一条能摆到哪：position 在 lo...hi 里时画面上没有空着的行
    public mutating func bound(lo: Double, hi: Double) {
        let before = goal
        self.lo = min(lo, hi)
        self.hi = max(lo, hi)
        if let r = reached, r >= self.lo, r <= self.hi { reached = nil }
        reshaped(from: before)
    }

    /// 还在路上的那几下都到了以后那头翻到的那一行（WheelPacer.expected；nil 是没有）：那一头先放开到这儿，没到的几行空着，
    /// 到了补上（拼出来的长了，画面不动）
    public mutating func expect(_ line: Int?) {
        let before = goal
        let next = line.map(Double.init), p = position
        if let c = coming, c > hi, p > max(hi, next ?? hi) {
            reached = max(reached ?? hi, min(c, p))
        } else if let c = coming, c < lo, p < min(lo, next ?? lo) {
            reached = min(reached ?? lo, max(c, p))
        }
        coming = next
        reshaped(from: before)
    }

    /// 手指（惯性）挪到了 t
    public mutating func follow(_ t: Double) {
        target = t
        if reached != nil, t >= lo, t <= hi { reached = nil }
        position = goal + err
    }

    /// target 跳到 t：画面不跳，弹簧带过去
    public mutating func jump(_ t: Double) {
        let before = goal
        target = t
        reshaped(from: before)
    }

    /// 要去的地方变了（goal 原来是 before）：画面不跳，差出去的交给弹簧
    private mutating func reshaped(from before: Double) {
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

    /// 停稳了：在目标上（拉过头的、还空着的不算）、几乎不动了
    public var settled: Bool {
        abs(err) < 0.002 && abs(errV) < 0.05 && target >= lo - 1e-9 && target <= hi + 1e-9
    }

    private var goal: Double {
        let top = max(hi, coming ?? hi, reached ?? hi), bottom = min(lo, coming ?? lo, reached ?? lo)
        if target > top { return top + Self.pull(target - top) }
        if target < bottom { return bottom - Self.pull(bottom - target) }
        return target
    }

    /// 拉过头 x 行时画面走多少（UIScrollView 拉过头的那条曲线：一开始走一半多，越拉越费劲，最多 stretch）
    static func pull(_ x: Double) -> Double {
        (1 - 1 / (x * 0.55 / stretch + 1)) * stretch
    }
}

/// 拖动时盖着的那一层每秒走几帧（docs/dev/ios.md「滚动」）。屏幕给得了 120 的（iPhone、iPad、Mac 的高刷屏）先照屏幕最高的走，跟手；
/// 拖着时 span 秒里漏了 missesDown 帧（两帧之间隔了一帧半以上：主线程忙不过来，多半是那头传回来一帧时整屏重画、拷图、拼图那十来毫秒）
/// 当场降到稳定的每秒 60 帧，这次 App 运行里记着；降了以后连着 cleanUp 次拖动一帧没漏、每画好一帧处理得够快（busyUp 毫秒以内）再试回去，
/// 试了又漏的下回要的次数翻倍（最多 cleanMax）；处理得慢的（大窗口的 Mac 上整屏画一帧就要五毫秒以上）连着 cleanMax 次一帧没漏也试一次，
/// 不会降了一次就一直是 60。「显示拖动统计」开着时可以固定（choice）。学到的那一档几个终端共用（这里）；每一次拖动的几个数各是各的
/// （Drag：iPad、平板的分栏里两格可以同时拖），拖完交回来定下一次照哪一档、出统计。这里只定什么时候换档，换档本身（CADisplayLink 的
/// preferredFrameRateRange、Android 隔几帧走一帧）在 App 里
public struct FramePacer: Sendable {
    /// 「拖动帧率」：自动、固定 60、屏幕最高
    public enum Choice: String, CaseIterable, Sendable {
        case auto, steady, fast

        public var title: String {
            switch self {
            case .auto: return "自动"
            case .steady: return "固定 60"
            case .fast: return "屏幕最高"
            }
        }
    }

    /// 照哪一档走：屏幕最高（iPhone、iPad 最多 120）、稳定的每秒 60 帧
    public enum Rate: Sendable {
        case fast, steady
    }

    /// 一次拖动（按下到停稳，含松手后的惯性）的几个数：每一次拖动一份，拖动的那一头拿着（begin 给，每一帧 frame 数，拖完交给 end）
    public struct Drag: Sendable {
        /// 什么时候拖起来的、那时是不是已经降了
        let began: Double
        let steadyAtBegin: Bool
        /// 这一次照哪一档走：拖着时只会降（自己漏得密，或者别的终端降了）
        public internal(set) var rate: Rate
        /// 走了几帧，头一帧、最后一帧在什么时候（平均每秒几帧）
        public internal(set) var ticks = 0
        var first = 0.0
        var last = 0.0
        /// 卡了几次：拖起来 warmup 秒以后两帧之间隔了一帧半以上的（换档、统计照同一个数）；照屏幕最高走时最近 span 秒里卡的那几帧在什么时候
        public internal(set) var hitches = 0
        var hits: [Double] = []
        /// 处理了几帧、最慢的那一帧画加拼一共几毫秒
        var events = 0
        var busy = 0.0
        /// 画一帧、拼一帧最长几毫秒（统计；Android 的画是页面拷一帧）
        public internal(set) var drawMs = 0.0
        public internal(set) var absorbMs = 0.0

        init(began: Double, rate: Rate) {
            self.began = began
            self.rate = rate
            steadyAtBegin = rate == .steady
        }

        /// 画好了一帧（iPhone、Mac：SwiftTerm 画；Android：页面拷），花了 ms 毫秒
        public mutating func drew(_ ms: Double) {
            drawMs = max(drawMs, ms)
        }

        /// 画好的一帧处理完了：画它 draw 毫秒、拷图拼进盖着的那一层 absorb 毫秒
        public mutating func event(draw: Double, absorb: Double) {
            events += 1
            busy = max(busy, draw + absorb)
            absorbMs = max(absorbMs, absorb)
        }
    }

    /// 两帧之间隔了这么多帧以上算漏了一帧（统计里「卡了几次」也照它数）
    public static let missAt = 1.5
    /// 拖起来以后这么久（秒）漏的不算（统计里也不算）：按下时当场画了一张、头一帧
    public static let warmup = 0.25
    /// span 秒里漏了 missesDown 帧就降
    public static let span = 1.0
    public static let missesDown = 3
    /// 稳定的 60 最少每秒这么多帧（量出来的屏幕帧率有抖动）：屏幕每秒两倍这么多帧以上（一帧短于 fastFrame 秒）才有得降，Android 隔几帧
    /// 走一帧也照它（stride）；90、100 的屏不降（降下来是 45、50）
    public static let steadyMin = 58.0
    public static let fastFrame = 1 / (2 * steadyMin)
    /// 降了以后：连着几次拖动一帧没漏、至少处理了 eventsUp 帧、每帧最多 busyUp 毫秒，试回屏幕最高；试了又漏的下回翻倍，最多 cleanMax 次。
    /// 处理得慢的那几次不算干净，可一帧没漏的连着 cleanMax 次（慢的也算）也试一次
    public static let cleanUp = 3
    public static let cleanMax = 24
    public static let eventsUp = 3
    public static let busyUp = 5.0

    public var choice = Choice.auto
    /// 自动时照哪一档（这次 App 运行里记着，几个终端共用）
    public private(set) var learned = Rate.fast
    /// 降了以后：连着几次干净的、几次一帧没漏的（处理得慢的也算），要连着几次干净的；正在试回去
    private var clean = 0
    private var quiet = 0
    private var need = FramePacer.cleanUp
    private var probing = false

    public init() {}

    /// 现在照哪一档（新拖起来的照它）
    public var rate: Rate {
        switch choice {
        case .auto: return learned
        case .steady: return .steady
        case .fast: return .fast
        }
    }

    /// 离上一帧 gap 秒、这一帧该是 interval 秒：漏了一帧没有
    public static func missed(gap: Double, interval: Double) -> Bool {
        interval > 0 && gap > missAt * interval
    }

    /// 拖起来了（now：秒）：这一次拖动的几个数从这里起
    public func begin(now: Double) -> Drag {
        Drag(began: now, rate: rate)
    }

    /// 这一次拖动走了一帧：离上一帧 gap 秒，这一帧该是 interval 秒（CADisplayLink 的 targetTimestamp - timestamp）。true：这一次拖动
    /// 刚降到稳定的 60（自己漏得密，或者别的终端刚降了），App 跟着换档
    public mutating func frame(_ d: inout Drag, now: Double, gap: Double, interval: Double) -> Bool {
        if d.ticks == 0 { d.first = now }
        d.ticks += 1
        d.last = now
        if Self.missed(gap: gap, interval: interval), now - d.began > Self.warmup {
            d.hitches += 1
            if choice == .auto, learned == .fast, d.rate == .fast, interval < Self.fastFrame {
                d.hits.append(now)
                d.hits.removeAll { now - $0 > Self.span }
                if d.hits.count >= Self.missesDown { stepDown() }
            }
        }
        guard d.rate == .fast, rate == .steady else { return false }
        d.rate = .steady
        return true
    }

    private mutating func stepDown() {
        learned = .steady
        clean = 0
        quiet = 0
        if probing {
            need = min(need * 2, Self.cleanMax)
            probing = false
        }
    }

    /// 这一次拖动到此为止：交出统计（behind：手指带着走的几帧里没跟上的；rttMs：估出来的来回，本地的回滚没有），再看下一次要不要换回
    /// 屏幕最高
    public mutating func end(_ d: Drag, behind: Int, rttMs: Double?) -> DragStats {
        learn(d)
        return DragStats(fps: DragStats.fps(ticks: d.ticks, seconds: d.last - d.first), choice: choice, rate: d.rate, hitches: d.hitches,
                         behind: behind, drawMs: d.drawMs, absorbMs: d.absorbMs, rttMs: rttMs)
    }

    /// 拖完的这一次算不算数：照屏幕最高拖完的看试回去成没成；降了以后的看干净的、一帧没漏的又多了一次没有，够了就试回去
    private mutating func learn(_ d: Drag) {
        guard choice == .auto else { return }
        if d.rate == .fast {
            // 试回来的这一次一帧没漏、处理过几帧（那头翻了）：试成了；没处理过几帧的不算数，下一次接着试
            if probing, d.hitches == 0, d.events >= Self.eventsUp {
                probing = false
                need = Self.cleanUp
            }
            return
        }
        // 拖着拖着降下来的那一次不算，拖着时别的终端已经试回去了的也不算；漏了的两样都重新数，有一帧处理得慢的只是干净的重新数，
        // 没处理过几帧的（那头没翻）不算数
        guard d.steadyAtBegin, learned == .steady else { return }
        if d.hitches > 0 {
            clean = 0
            quiet = 0
        } else {
            if d.busy > Self.busyUp {
                clean = 0
            } else if d.events >= Self.eventsUp {
                clean += 1
            }
            if d.events >= Self.eventsUp { quiet += 1 }
        }
        guard clean >= need || quiet >= Self.cleanMax else { return }
        learned = .fast
        clean = 0
        quiet = 0
        probing = true
    }

    /// Android：屏幕每秒 refresh 帧时照 rate 这一档隔几帧走一帧。稳定的 60 不低于每秒 steadyMin 帧：120、144、165 的屏两帧走一帧，180 的
    /// 三帧，240 的四帧，100、90 的不降。iPhone、Mac 换档照系统（preferredFrameRateRange），用不着它（和 Android 的对照测试用）
    public static func stride(_ rate: Rate, refresh: Double) -> Int {
        guard rate == .steady, refresh.isFinite, refresh >= 2 * steadyMin else { return 1 }
        return Int(refresh / steadyMin)
    }
}

/// 上一次拖动的几个数：「显示拖动统计」开着时 iPhone、iPad、Android 终端的菜单里，Mac App 终端上面那一行写着（几个 App 一样的说法）
public struct DragStats: Equatable, Sendable {
    /// 平均每秒几帧（fps(ticks:seconds:)）
    public var fps: Int
    public var choice: FramePacer.Choice
    /// 这一次拖完时照哪一档
    public var rate: FramePacer.Rate
    /// 卡了几次（拖起来 0.25 秒以后两帧之间隔了一帧半以上的：FramePacer.Drag.hitches）、手指带着走的几帧里没跟上的
    public var hitches: Int
    public var behind: Int
    /// 画一帧、拼一帧最长几毫秒（Android：页面拷一帧）
    public var drawMs: Double
    public var absorbMs: Double
    /// 估出来的来回（毫秒）：本地的回滚没有
    public var rttMs: Double?

    public init(fps: Int, choice: FramePacer.Choice, rate: FramePacer.Rate, hitches: Int, behind: Int, drawMs: Double, absorbMs: Double,
                rttMs: Double?) {
        self.fps = fps
        self.choice = choice
        self.rate = rate
        self.hitches = hitches
        self.behind = behind
        self.drawMs = drawMs
        self.absorbMs = absorbMs
        self.rttMs = rttMs
    }

    /// 还没拖过时写这一句
    public static let noneYet = "还没有拖动过"

    public var title: String {
        "上一次拖动：平均每秒 \(fps) 帧"
    }

    /// 几行（手机上终端的菜单里一行一项）：照哪一档、卡了几次、没跟上手指的几帧；画一帧、拼一帧最长几毫秒；估出来的来回
    public var lines: [String] {
        let mode = choice == .auto ? (rate == .steady ? "自动，降到了 60" : "自动") : choice.title
        var l = [mode + " · 卡了 \(hitches) 次 · 没跟上手指 \(behind) 帧",
                 "画一帧最长 " + String(format: "%.1f", drawMs) + " 毫秒 · 拼一帧最长 " + String(format: "%.1f", absorbMs) + " 毫秒"]
        if let rttMs { l.append("来回 " + String(format: "%.0f", rttMs) + " 毫秒") }
        return l
    }

    public var detail: String {
        lines.joined(separator: " · ")
    }

    /// 写成一行（Mac App 终端上面那一行）
    public var text: String {
        title + " · " + detail
    }

    /// 一次拖动走了 ticks 帧、从头一帧到最后一帧 seconds 秒：平均每秒几帧（不到两帧的是 0）
    public static func fps(ticks: Int, seconds: Double) -> Int {
        ticks >= 2 && seconds > 0 ? Int((Double(ticks - 1) / seconds).rounded()) : 0
    }
}
