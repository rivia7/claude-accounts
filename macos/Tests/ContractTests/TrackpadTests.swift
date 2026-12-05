import Foundation

// 远程会话的终端里用触控板上下滑（TrackpadScroll.swift）：一次滑动的几个阶段、本地的回滚该让 SwiftTerm 翻到哪一行画一帧。
// 接在真的视图上、合成触控板事件的端到端在调试版里（ScrollCheck.swift，docs/dev/remote.md「Mac 上用触控板滚动」）
func trackpadTests() {
    section("触控板上下滑")
    let cell = 15.0
    func near(_ a: Double, _ b: Double) -> Bool { abs(a - b) < 1e-9 }
    // 拖、抬起、没有惯性：等一会儿算停下
    var s = TrackpadSwipe()
    check("开始拖", s.apply(.begin(15), cell: cell, now: 0) == .none && s.touching && near(s.finger, 1))
    _ = s.apply(.move(30), cell: cell, now: 0.01)
    _ = s.apply(.move(-7.5), cell: cell, now: 0.02)
    check("拖着：点数换成行（往回看是正）", near(s.finger, 2.5), "\(s.finger)")
    check("抬起", s.apply(.lift(0), cell: cell, now: 0.03) == .none && !s.touching && !s.released)
    check("抬起后马上还不算停下（可能还有惯性）", s.tick(now: 0.05) == .none && !s.released)
    check("等不到惯性：停下", s.tick(now: 0.03 + TrackpadSwipe.liftWait + 0.01) == .settle && s.released)
    check("停下以后不再停一次", s.tick(now: 1) == .none)
    check("停下以后手指的 changed 不跟", s.apply(.move(30), cell: cell, now: 1.1) == .none && near(s.finger, 2.5))
    check("来得晚的惯性照样接着滑", s.apply(.glideBegin(15), cell: cell, now: 1.2) == .resume && s.gliding && !s.released && near(s.finger, 3.5))
    _ = s.apply(.glide(15), cell: cell, now: 1.21)
    check("惯性停了：停下", s.apply(.glideEnd, cell: cell, now: 1.3) == .settle && s.released && !s.gliding && near(s.finger, 4.5), "\(s.finger)")
    // 甩出去：抬起后紧接着惯性
    var g = TrackpadSwipe()
    _ = g.apply(.begin(0), cell: cell, now: 0)
    _ = g.apply(.move(-45), cell: cell, now: 0.01)
    _ = g.apply(.lift(0), cell: cell, now: 0.02)
    check("抬起后紧接着惯性", g.apply(.glideBegin(-30), cell: cell, now: 0.025) == .none && g.gliding)
    _ = g.apply(.glide(-15), cell: cell, now: 0.03)
    check("惯性还在报：过了等抬起的那一会儿也不算停下", g.tick(now: 0.2) == .none && !g.released && g.gliding)
    check("惯性也照点数走", near(g.finger, -6), "\(g.finger)")
    // 惯性滑着时手指放上去：停住；没拖就抬起：停下；又拖起来：接着走
    check("按住了惯性", g.apply(.touch, cell: cell, now: 0.1) == .hold && g.touching && g.held && !g.gliding)
    check("按住以后剩下的惯性不跟", g.apply(.glide(-15), cell: cell, now: 0.11) == .none && g.apply(.glideEnd, cell: cell, now: 0.12) == .none
          && near(g.finger, -6))
    check("没拖就抬起：停下", g.apply(.cancel, cell: cell, now: 0.2) == .settle && g.released && !g.touching)
    check("又拖起来：接着走", g.apply(.begin(15), cell: cell, now: 0.3) == .resume && g.touching && !g.released && near(g.finger, -5))
    // 惯性不报了（没报停）：隔一会儿也算停下
    var q = TrackpadSwipe()
    _ = q.apply(.begin(0), cell: cell, now: 0)
    _ = q.apply(.lift(-30), cell: cell, now: 0.01)
    _ = q.apply(.glideBegin(-15), cell: cell, now: 0.02)
    _ = q.apply(.glide(-15), cell: cell, now: 0.03)
    check("惯性刚报过：不算停下", q.tick(now: 0.03 + TrackpadSwipe.glideWait - 0.01) == .none && q.gliding)
    check("惯性不报了：停下", q.tick(now: 0.03 + TrackpadSwipe.glideWait + 0.01) == .settle && q.released && !q.gliding
          && near(q.finger, -4), "\(q.finger)")
    var h = TrackpadSwipe()
    check("没在惯性里时手指放上去不算按住", h.apply(.touch, cell: cell, now: 0) == .none && !h.held)
    check("一行的高度不对时不走", h.apply(.move(30), cell: 0, now: 0) == .none && h.finger == 0)

    // 本地的回滚：开始时屏幕上是第 0..<10 行，往回还能翻 100 行，往新的还能翻 5 行
    func fill(_ p: Double, _ heading: Int, _ covered: Range<Int>?) -> Int? {
        LocalFill.next(position: p, heading: heading, covered: covered, lo: -5, hi: 100, rows: 10)
    }
    check("盖着的够：不画", fill(0, 0, 0..<10) == nil)
    check("往回翻：缺上面的一行，多翻半屏", fill(0.4, 1, 0..<10) == 7, "\(String(describing: fill(0.4, 1, 0..<10)))")
    check("翻过的够看：不画", fill(4.5, 1, -7..<10) == nil)
    check("再往回：又缺上面的", fill(6.2, 1, -7..<10) == 13, "\(String(describing: fill(6.2, 1, -7..<10)))")
    check("往新的翻：缺下面的，多翻半屏（到最新那一屏为止）", fill(-0.3, -1, 0..<10) == -5, "\(String(describing: fill(-0.3, -1, 0..<10)))")
    check("往回翻到最早那一屏为止", fill(99.5, 1, -95..<(-80)) == 100)
    check("拉过头：最早那一屏有了就不画", fill(101.7, 1, -100..<(-80)) == nil)
    check("最新那一屏也一样", fill(-7, -1, -3..<15) == nil)
    check("还没有拼的：画手指最近的那一行", fill(2.6, 1, nil) == 3)
    check("停着时只要看得见的那几行", fill(0.5, 0, -1..<10) == nil && fill(0.5, 0, 0..<10) == 1)
}
