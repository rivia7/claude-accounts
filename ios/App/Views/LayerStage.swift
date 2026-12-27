import SwiftUI

// 一直在动的画（「Claude 墓碑」的夜景、总览的插画）里会动的那几样。每一样先画成一张小图（`Sprite`），挪、转、放大缩小、明暗交给 Core Animation：
// 在系统的渲染进程里走，App 这边每一帧什么都不做。以前是 SwiftUI 的 TimelineView 一帧一帧重画，每一次整个窗口都跟着重新排版，页面上的东西越多越费。
// Mac App 和 iPhone App 共用这一份。

/// 来回的摆动：在 `mid` 上下各 `size`，每秒走 `speed` 弧度，0 秒时在 `phase`
struct SineWave {
    var mid: CGFloat = 0
    let size: CGFloat
    let speed: Double
    var phase = 0.0

    /// 不动的时候都停在这一刻：静止的一张也是设计过的
    static let still = 0.37

    func at(_ t: Double) -> CGFloat { mid + size * CGFloat(sin(speed * t + phase)) }

    /// 不动的时候在哪儿
    var rest: CGFloat { at(Self.still) }
}

private extension Double {
    /// 一圈 `n`，落在 0…n 里
    func wrapped(_ n: Double) -> Double { self - (self / n).rounded(.down) * n }
}

/// 一块会动的画：摆些什么、各怎么动。数一样的不重摆
protocol StageArt: Equatable {
    /// 坐标是照多宽写的：放在多宽的地方就整个放大缩小，改窗口的大小时不用重摆。nil 是照实际的大小写的
    var span: CGFloat? { get }
    @MainActor func build(_ stage: StageBuilder)
}

extension StageArt {
    var span: CGFloat? { nil }
}

/// 出现的时候：直接在那儿、慢慢亮起来、从左往右展开
enum StageEntrance { case none, fade, unroll }

/// 把一块会动的画放进 SwiftUI。`running` 是 false 时停在 `SineWave.still` 那一刻
struct LayerStage<Art: StageArt> {
    let art: Art
    let running: Bool
    var entrance = StageEntrance.none
}

#if os(macOS)
import AppKit

typealias StageHost = NSView

extension LayerStage: NSViewRepresentable {
    func makeNSView(context: Context) -> StageView<Art> { StageView(entrance) }
    func updateNSView(_ view: StageView<Art>, context: Context) { view.show(art, in: context.environment, running: running) }
}
#else
import UIKit

typealias StageHost = UIView

extension LayerStage: UIViewRepresentable {
    func makeUIView(context: Context) -> StageView<Art> { StageView(entrance) }
    func updateUIView(_ view: StageView<Art>, context: Context) { view.show(art, in: context.environment, running: running) }
}
#endif

final class StageView<Art: StageArt>: StageHost {
    private let root = CALayer()
    /// 摆东西的那一层：照 `span` 写的在这里放大缩小
    private let canvas = CALayer()
    private var entrance: StageEntrance
    private var art: Art?
    /// 屏幕几倍、浅色还是深色
    private var look: (CGFloat, ColorScheme) = (0, .light)
    /// 摆着的这些小图是照放大几倍画的；0 是还没摆、要重摆
    private var drawn: CGFloat = 0
    private var running = false
    private var moves: [StageMove] = []
    /// 动画正走着
    private var moving = false

    init(_ entrance: StageEntrance) {
        self.entrance = entrance
        super.init(frame: .zero)
        root.addSublayer(canvas)
        #if os(macOS)
        wantsLayer = true
        root.isGeometryFlipped = true   // y 向下，和 SwiftUI、iPhone 一样
        layer?.addSublayer(root)
        #else
        isUserInteractionEnabled = false
        layer.addSublayer(root)
        #endif
    }

    required init?(coder: NSCoder) { nil }

    #if os(macOS)
    /// 只是画在那里：点击、悬停都落到下面
    override func hitTest(_ point: NSPoint) -> NSView? { nil }

    override func viewDidMoveToWindow() {
        super.viewDidMoveToWindow()
        settle()
    }

    override func setFrameSize(_ newSize: NSSize) {
        super.setFrameSize(newSize)
        settle()
    }
    #else
    override func didMoveToWindow() {
        super.didMoveToWindow()
        settle()
    }

    override func layoutSubviews() {
        super.layoutSubviews()
        settle()
    }
    #endif

    func show(_ art: Art, in env: EnvironmentValues, running: Bool) {
        let look = (env.displayScale, env.colorScheme)
        if art != self.art || look != self.look { (self.art, self.look, drawn) = (art, look, 0) }
        self.running = running
        settle()
    }

    /// 照现在的样子：该摆的摆上，该动的动起来，不该动的停在 `still` 那一刻
    private func settle() {
        guard window != nil, let art, bounds.width > 0 else {
            moving = false   // 离开窗口时系统把动画都去掉了：回来再加
            return
        }
        let zoom = art.span.map { bounds.width / $0 } ?? 1, fine = max((zoom * 4).rounded(.up) / 4, 0.25)
        quietly {
            root.frame = CGRect(origin: .zero, size: bounds.size)
            canvas.setAffineTransform(CGAffineTransform(scaleX: zoom, y: zoom))
            guard drawn != fine else { return }
            let stage = StageBuilder(scale: look.0 * fine, scheme: look.1)
            art.build(stage)
            canvas.sublayers = stage.layers
            (moves, moving, drawn) = (stage.moves, false, fine)
        }
        enter()
        guard running != moving else { return }
        moving = running
        let now = CACurrentMediaTime()
        for m in moves { if running { m.start(now) } else { m.stop() } }
    }

    /// 第一次出现时走一遍；那时候不许动的话直接就在那儿
    private func enter() {
        let how = entrance
        entrance = .none
        guard running, how != .none else { return }
        let a: CABasicAnimation
        if how == .fade {
            a = CABasicAnimation(keyPath: "opacity")
            (a.fromValue, a.toValue) = (0, 1)
        } else {
            // 前沿 90 点宽淡出去的一块遮罩，从左边推到底；走完就去掉（一直留着的话每一帧都要多合成一次）
            let edge: CGFloat = 90, w = bounds.width + edge, mask = CAGradientLayer()
            mask.colors = [CGColor(gray: 0, alpha: 1), CGColor(gray: 0, alpha: 1), CGColor(gray: 0, alpha: 0)]
            mask.locations = [0, NSNumber(value: Double((w - edge) / w)), 1]
            (mask.startPoint, mask.endPoint) = (CGPoint(x: 0, y: 0.5), CGPoint(x: 1, y: 0.5))
            mask.frame = CGRect(x: 0, y: 0, width: w, height: bounds.height)
            root.mask = mask
            a = CABasicAnimation(keyPath: "position.x")
            (a.fromValue, a.toValue) = (-w / 2, w / 2)
        }
        a.duration = 1.3
        a.timingFunction = CAMediaTimingFunction(name: .easeInEaseOut)
        CATransaction.begin()
        CATransaction.setCompletionBlock { [root] in root.mask = nil }
        (root.mask ?? root).add(a, forKey: "enter")
        CATransaction.commit()
    }

    private func quietly(_ change: () -> Void) {
        CATransaction.begin()
        CATransaction.setDisableActions(true)
        change()
        CATransaction.commit()
    }
}

/// 一个图层的一样属性怎么动。从哪儿接着走照现在的时刻算：停了再动、重摆一遍，都接在同一处
struct StageMove {
    fileprivate let layer: CALayer
    fileprivate let key: String
    fileprivate let animation: CAAnimation
    /// 这个时刻走到一圈里的第几秒
    fileprivate let place: (Double) -> Double

    fileprivate func start(_ now: Double) {
        animation.timeOffset = place(now)
        layer.add(animation, forKey: key)
    }

    fileprivate func stop() { layer.removeAnimation(forKey: key) }
}

/// 摆一块画：坐标 y 向下
@MainActor
final class StageBuilder {
    /// 小图一点画几个像素；浅色还是深色
    private let scale: CGFloat
    private let scheme: ColorScheme
    fileprivate var layers: [CALayer] = []
    fileprivate var moves: [StageMove] = []

    fileprivate init(scale: CGFloat, scheme: ColorScheme) {
        self.scale = scale
        self.scheme = scheme
    }

    /// 空的一层，里面的跟着它挪、转
    func group(at: CGPoint, into parent: CALayer? = nil) -> CALayer { add(CALayer(), at, parent) }

    /// 一个窗口：里面的坐标从 `r` 的左上角算，出去的看不见
    func window(_ r: CGRect, into parent: CALayer? = nil) -> CALayer {
        let layer = CALayer()
        layer.anchorPoint = .zero
        layer.bounds.size = r.size
        layer.masksToBounds = true
        return add(layer, r.origin, parent)
    }

    /// 一张小图：图里的 `pin`（0…1）落在 `at`，转、放大缩小也绕着它
    @discardableResult
    func put(_ image: CGImage?, size: CGSize, at: CGPoint, pin: CGPoint = CGPoint(x: 0.5, y: 0.5), opacity: CGFloat = 1, into parent: CALayer? = nil) -> CALayer {
        let layer = CALayer()
        layer.contents = image
        layer.contentsScale = scale
        layer.bounds.size = size
        layer.anchorPoint = pin
        layer.opacity = Float(opacity)
        return add(layer, at, parent)
    }

    /// 一个视图画成的图
    func picture(_ view: some View) -> CGImage? {
        let r = ImageRenderer(content: view.environment(\.colorScheme, scheme))
        r.scale = scale
        return r.cgImage
    }

    /// 画一张 `size` 大的图
    func render(_ size: CGSize, _ draw: @escaping (inout GraphicsContext) -> Void) -> CGImage? {
        picture(Canvas { c, _ in draw(&c) }.frame(width: size.width, height: size.height))
    }

    /// 同上，画一次一直用：`key` 一样的就是同一张
    func sprite(_ key: String, _ size: CGSize, _ draw: @escaping (inout GraphicsContext) -> Void) -> CGImage? {
        let id = "\(key) \(scale) \(scheme)"
        if let done = Self.sprites[id] { return done }
        if Self.sprites.count > 300 { Self.sprites = [:] }   // 拖着改窗口的大小时，一路上每一种大小都画了一张
        let image = render(size, draw)
        Self.sprites[id] = image
        return image
    }

    private static var sprites: [String: CGImage] = [:]

    private func add(_ layer: CALayer, _ at: CGPoint, _ parent: CALayer?) -> CALayer {
        layer.position = at
        if let parent { parent.addSublayer(layer) } else { layers.append(layer) }
        return layer
    }

    /// 一样属性照正弦来回。`value`：摆到这儿时是多少（不给就是那个数）；它不是直着变的（贴着坡走的雾）要分几步
    func swing(_ layer: CALayer, _ key: String, _ w: SineWave, steps: Int = 1, _ value: (CGFloat) -> Any = { $0 }) {
        set(layer, key, value(w.rest))
        let half = Double.pi / w.speed, a: CAPropertyAnimation
        if steps == 1 {
            let k = CABasicAnimation(keyPath: key)
            (k.fromValue, k.toValue) = (value(w.mid - w.size), value(w.mid + w.size))
            k.timingFunction = CAMediaTimingFunction(controlPoints: 0.3642, 0, 0.6358, 1)   // 半个正弦
            a = k
        } else {
            let k = CAKeyframeAnimation(keyPath: key)
            k.values = (0...steps).map { value(w.mid - w.size * CGFloat(cos(.pi * Double($0) / Double(steps)))) }
            a = k
        }
        a.duration = half
        a.autoreverses = true
        repeating(a, layer, key) { ($0 + (w.phase + .pi / 2) / w.speed).wrapped(2 * half) }
    }

    /// 一样属性一圈一圈地走：一圈 `secs` 秒，分 `steps` 步，走到 u（0…1）时是 `value(u)`；`late` 是比别的先走了几秒，`jumps` 是一步一步地跳
    func cycle(_ layer: CALayer, _ key: String, secs: Double, late: Double = 0, steps: Int, jumps: Bool = false, _ value: (Double) -> Any) {
        set(layer, key, value(((SineWave.still + late) / secs).wrapped(1)))
        cycle(layer, key, secs: secs, late: late, jumps: jumps, (0...steps).map { (Double($0) / Double(steps), value(Double($0) / Double(steps))) })
    }

    /// 同上，每一步自己说在什么时候（0…1）。不动的时候是摆上去的样子
    func cycle(_ layer: CALayer, _ key: String, secs: Double, late: Double = 0, jumps: Bool = false, _ frames: [(at: Double, value: Any)]) {
        let a = CAKeyframeAnimation(keyPath: key)
        a.keyTimes = frames.map { NSNumber(value: $0.at) }
        a.values = (jumps ? frames.dropLast() : frames[...]).map(\.value)   // 跳着走的，最后一步只说到什么时候为止
        if jumps { a.calculationMode = .discrete }
        a.duration = secs
        repeating(a, layer, key) { ($0 + late).wrapped(secs) }
    }

    /// 摆成这样。整个放大缩小时只写 x、y：z 也不是 1 的图层，软件画的（截图）不照着放大缩小
    private func set(_ layer: CALayer, _ key: String, _ value: Any) {
        for k in key == "transform.scale" ? [key + ".x", key + ".y"] : [key] { layer.setValue(value, forKeyPath: k) }
    }

    private func repeating(_ a: CAPropertyAnimation, _ layer: CALayer, _ key: String, _ place: @escaping (Double) -> Double) {
        a.repeatCount = .infinity
        a.isRemovedOnCompletion = false   // iPhone 上退到后台时系统把别的都去掉，回来就不动了
        a.preferredFrameRateRange = CAFrameRateRange(minimum: 15, maximum: 30, preferred: 30)
        moves.append(StageMove(layer: layer, key: key, animation: a, place: place))
    }
}
