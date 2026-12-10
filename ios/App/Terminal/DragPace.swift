#if canImport(CcaRemoteKit)
import CcaRemoteKit
#endif
import Foundation
import Observation
import QuartzCore

/// 拖动时盖着的那一层每秒走几帧、上一次拖动的几个数（docs/dev/ios.md「滚动」）。iPhone、iPad 的手指拖动和 Mac 上触控板上下滑共用
/// 这一份（Mac App 由 macos/build.sh 编进去）：几时换档照 FramePacer（学到的那一档几个终端共用，这次 App 运行里记着；每一次拖动的
/// 几个数是 begin 交出去的 FramePacer.Drag，两份 SizedTerminalView 的 Roll 拿着：iPad 的分栏里两格可以同时拖），换档本身是 apply
/// （startRoll、tick 里）。「显示拖动统计」开着时 iPhone、iPad 终端的菜单里、Mac App 终端上面那一行写着上一次拖动的几个数（DragStats），
/// 还能固定帧率（「拖动帧率」；关着时照自动）
@MainActor
@Observable
final class DragPace {
    static let shared = DragPace()

    /// 「显示拖动统计」：默认关，记着（UserDefaults 的 dragStats）
    var showStats = UserDefaults.standard.bool(forKey: DragPace.statsKey) {
        didSet {
            UserDefaults.standard.set(showStats, forKey: Self.statsKey)
            pacer.choice = effective
        }
    }

    /// 「拖动帧率」：自动、固定 60、屏幕最高（显示统计时才管用）
    var choice = FramePacer.Choice(rawValue: UserDefaults.standard.string(forKey: DragPace.rateKey) ?? "") ?? .auto {
        didSet {
            UserDefaults.standard.set(choice.rawValue, forKey: Self.rateKey)
            pacer.choice = effective
        }
    }

    /// 上一次拖动的几个数（这次 App 运行里还没拖过是 nil）
    private(set) var last: DragStats?

    @ObservationIgnored private var pacer = FramePacer()

    static let statsKey = "dragStats"
    static let rateKey = "dragRate"

    private init() {
        pacer.choice = effective
    }

    private var effective: FramePacer.Choice {
        showStats ? choice : .auto
    }

    /// 现在照哪一档（新拖起来的照它）
    var rate: FramePacer.Rate {
        pacer.rate
    }

    /// 拖起来了（now：秒）：这一次拖动的几个数从这里起，拖动的那一头拿着
    func begin(now: Double) -> FramePacer.Drag {
        pacer.begin(now: now)
    }

    /// 这一次拖动走了一帧（FramePacer.frame）。true：这一次拖动刚降到稳定的 60，这就换（apply）
    func frame(_ d: inout FramePacer.Drag, now: Double, gap: Double, interval: Double) -> Bool {
        pacer.frame(&d, now: now, gap: gap, interval: interval)
    }

    /// 这一次拖动到此为止：记下几个数，再看下一次要不要换回屏幕最高。behind：手指带着走的几帧里没跟上的；rttMs：估出来的来回（本地的
    /// 回滚没有）
    func end(_ d: FramePacer.Drag, behind: Int, rttMs: Double?) {
        last = pacer.end(d, behind: behind, rttMs: rttMs)
    }

    /// 盖着的那一层照这一档走：屏幕最高（iPhone、iPad 是 ProMotion 的 120，Mac 照系统给的）、稳定的 60
    static func apply(_ rate: FramePacer.Rate, to link: CADisplayLink) {
        if rate == .steady {
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 60, preferred: 60)
        } else {
            #if os(macOS)
            link.preferredFrameRateRange = .default
            #else
            link.preferredFrameRateRange = CAFrameRateRange(minimum: 60, maximum: 120, preferred: 120)
            #endif
        }
    }
}
