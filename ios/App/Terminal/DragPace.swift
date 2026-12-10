#if canImport(CcaRemoteKit)
import CcaRemoteKit
#endif
import Foundation
import Observation

/// 拖动时盖着的那一层每秒走几帧、上一次拖动的几个数（docs/dev/ios.md「滚动」）。iPhone、iPad 的手指拖动和 Mac 上触控板上下滑共用
/// 这一份（Mac App 由 macos/build.sh 编进去）：几时换档照 FramePacer（几个终端共用，这次 App 运行里记着），换档本身在两份
/// SizedTerminalView 的 startRoll、tick。「显示拖动统计」开着时 iPhone、iPad 终端的菜单里、Mac App 终端上面那一行写着上一次拖动的
/// 几个数（DragStats），还能固定帧率（「拖动帧率」；关着时照自动）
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

    /// 现在照哪一档
    var rate: FramePacer.Rate {
        pacer.rate
    }

    /// 拖起来了（now：秒）
    func begin(now: Double) {
        pacer.begin(now: now)
    }

    /// 每一帧一次（FramePacer.frame）。true：刚降到稳定的 60，这就换
    func frame(now: Double, gap: Double, interval: Double) -> Bool {
        pacer.frame(now: now, gap: gap, interval: interval)
    }

    /// 画好的一帧处理完了：一共 ms 毫秒
    func event(busy ms: Double) {
        pacer.event(busy: ms)
    }

    /// 这一次拖动到此为止：记下几个数（照拖完时的那一档），再看下一次要不要换回屏幕最高。ticks：走了几帧，seconds：从头一帧到
    /// 最后一帧几秒；rttMs：估出来的来回（本地的回滚没有）
    func end(ticks: Int, seconds: Double, hitches: Int, behind: Int, drawMs: Double, absorbMs: Double, rttMs: Double?) {
        last = DragStats(fps: DragStats.fps(ticks: ticks, seconds: seconds), choice: pacer.choice, rate: pacer.rate, hitches: hitches,
                         behind: behind, drawMs: drawMs, absorbMs: absorbMs, rttMs: rttMs)
        _ = pacer.end()
    }
}
