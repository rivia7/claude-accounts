import Foundation

// 远程会话的终端里用触控板（妙控鼠标）上下滑：画面跟着手指走（docs/dev/remote.md「Mac 上用触控板滚动」）。不碰界面的这两样在这里
// （契约测试测），怎么发滚轮、方向键、怎么拼画面是和 iOS App 共用的那一套（ios/CcaRemoteKit 的 Scroll.swift、ios/App/Terminal/ScrollVeil.swift），
// 接在 SizedTerminalView 上（TerminalSurface.swift）：
// - TrackpadSwipe：一次滑动里手指（含系统给的惯性）到了哪一行、什么时候算松手停下
// - LocalFill：本地的回滚跟着手指走时，让 SwiftTerm 翻到哪一行画一帧拼进盖着的那一层

/// 触控板上下滑的一次：手指放上去拖到停稳，含系统接着给的惯性。SizedTerminalView 把滚动事件的 phase / momentumPhase 换成 `Step`
/// 交给它；行数和 iPhone 上的一样：往回看（往上翻）是正，开始那一刻算 0。
///
/// 系统先报手指的那几下（began、changed…、ended），手指甩出去了紧接着报惯性（momentum 的 began、changed…、ended）；按住不动再抬起的，
/// ended 以后什么都不来：等 `liftWait` 秒没等到惯性就算停下（之后才来的惯性照样接着滑）。惯性滑着时手指又放上去，系统停掉惯性、
/// 报 mayBegin：画面停在那儿（和 iPhone 上按住滑着的列表一样），接着拖是 began，没拖就抬起是 cancelled。惯性一帧报一下，隔了
/// `glideWait` 秒还没来（没报停就不报了）也算停下
struct TrackpadSwipe {
    enum Step: Equatable {
        /// 手指放上去了，还没动（mayBegin）
        case touch
        /// 开始拖（began）、拖着（changed）：这一下走了多少点（往回看是正）
        case begin(Double)
        case move(Double)
        /// 手指抬起来了（ended）：后面可能还跟着惯性
        case lift(Double)
        /// 没拖起来就抬起来了（cancelled）
        case cancel
        /// 惯性：开始、接着（走了多少点）、停了
        case glideBegin(Double)
        case glide(Double)
        case glideEnd
    }

    enum Outcome: Equatable {
        case none
        /// 算停下了：照现在手指的位置定停在哪一行
        case settle
        /// 停下以后又动起来了（又拖起来了、来得晚的惯性）：接着走
        case resume
        /// 按住了惯性：画面就停在现在的位置
        case hold
    }

    /// 抬起来以后等惯性最多等多久（秒）：系统在抬起的那一下后面紧跟着报惯性
    static let liftWait = 0.08
    /// 惯性隔了这么久（秒）没报下一下，算停了
    static let glideWait = 0.25

    /// 手指（含惯性）到哪一行了（停下时 SizedTerminalView 改成停的那一行）
    var finger = 0.0
    /// 手指按在触控板上：拖着，或者按住了惯性。一次滑动从开始拖（began、changed）的那一下起，所以开始时是按着的
    private(set) var touching = true
    /// 在惯性里
    private(set) var gliding = false
    /// 按住停了惯性，还没拖起来
    private(set) var held = false
    /// 算停下了：松手（没等到惯性）、惯性停了、按住以后没拖就抬起
    private(set) var released = false
    private var liftedAt: Double?
    private var glidedAt: Double?

    /// 一个滚动事件。cell：一行多高（点）
    mutating func apply(_ step: Step, cell: Double, now: Double) -> Outcome {
        let rows = { (points: Double) in cell > 0 ? points / cell : 0 }
        switch step {
        case .touch:
            guard gliding else { return .none }
            gliding = false
            touching = true
            held = true
            return .hold
        case .begin(let d):
            let again = released
            touching = true
            held = false
            gliding = false
            released = false
            liftedAt = nil
            finger += rows(d)
            return again ? .resume : .none
        case .move(let d):
            guard touching, !released else { return .none }
            held = false
            finger += rows(d)
            return .none
        case .lift(let d):
            guard touching, !released else { return .none }
            finger += rows(d)
            touching = false
            held = false
            liftedAt = now
            return .none
        case .cancel:
            touching = false
            held = false
            gliding = false
            return settle()
        case .glideBegin(let d):
            guard !touching else { return .none }
            let again = released
            gliding = true
            released = false
            liftedAt = nil
            glidedAt = now
            finger += rows(d)
            return again ? .resume : .none
        case .glide(let d):
            guard gliding else { return .none }
            glidedAt = now
            finger += rows(d)
            return .none
        case .glideEnd:
            guard gliding else { return .none }
            gliding = false
            return settle()
        }
    }

    /// 每一帧问一下：抬起来以后等不到惯性、惯性不报了，算停下
    mutating func tick(now: Double) -> Outcome {
        if gliding, let g = glidedAt, now - g > Self.glideWait {
            gliding = false
            return settle()
        }
        guard let t = liftedAt, !touching, !gliding, !released, now - t > Self.liftWait else { return .none }
        return settle()
    }

    private mutating func settle() -> Outcome {
        liftedAt = nil
        guard !released else { return .none }
        released = true
        return .settle
    }
}

/// 本地的回滚（SwiftTerm 自己的：Claude Code 平常的样子、Codex 往回翻都在这里）跟着手指走时，盖着的那一层拼的是 SwiftTerm 在几个整行上
/// 画的几帧（它只会照整行画）。行号和 ScrollTape 的一样：开始时屏幕上的第 r 行是 r，往回翻了 P 行以后屏幕上的第 r 行是 r - P
enum LocalFill {
    /// 画面要摆到 position（行，往回看是正）时，拼出来的那一条（covered：连着的行号）还缺哪一边、让 SwiftTerm 翻到第几行（P）画一帧；
    /// 不缺是 nil。往手指走的方向（heading：1 往回看、-1 往新的看）多算一行（画面挪到一半时下一行已经在了）、多翻半屏（不用每过一行
    /// 画一次）。lo...hi：P 能取的（最新那一屏、最早那一屏），超出去的画面是拉过头，没有行
    static func next(position: Double, heading: Int, covered: Range<Int>?, lo: Int, hi: Int, rows: Int) -> Int? {
        guard rows > 0, lo <= hi, position.isFinite else { return nil }
        let p = min(max(position, Double(lo)), Double(hi))
        guard let c = covered else { return min(max(Int(p.rounded()), lo), hi) }
        let top = max(Int((-p).rounded(.down)) - (heading > 0 ? 1 : 0), -hi)
        let bottom = min(Int((Double(rows) - p).rounded(.up)) + (heading < 0 ? 1 : 0), rows - lo)
        guard top < bottom, top < c.lowerBound || bottom > c.upperBound else { return nil }
        let lead = rows / 2
        let at: Int
        if top < c.lowerBound {
            // 缺上面（更早的）：画一帧最上面一行不晚于 top 的
            at = -top + (heading > 0 ? lead : 0)
        } else {
            // 缺下面（更新的）：画一帧最下面一行不早于 bottom - 1 的
            at = rows - bottom - (heading < 0 ? lead : 0)
        }
        return min(max(at, lo), hi)
    }
}
