import Foundation

// 同步输出（DEC 2026）攒成一整块再交给 SwiftTerm：ios/App/Terminal/SyncFrames.swift（Mac App、iOS App 共用）。

func syncFramesTests() {
    section("远程会话的终端：同步输出攒成一整块")
    let esc = "\u{1b}"
    let begin = "\(esc)[?2026h", end = "\(esc)[?2026l"
    func run(_ chunks: [String]) -> (outs: [String], frames: SyncFrames) {
        var f = SyncFrames()
        let outs = chunks.map { String(decoding: f.take(Array($0.utf8)), as: UTF8.self) }
        return (outs, f)
    }

    var r = run(["没有标记的\(esc)[31m输出\(esc)[0m"])
    check("没有同步输出的原样交出去", r.outs == ["没有标记的\(esc)[31m输出\(esc)[0m"] && !r.frames.holding)

    r = run(["前\(begin)一帧\(end)后"])
    check("一块里的一整帧：标记拿掉，前后照原样", r.outs == ["前一帧后"] && !r.frames.holding && r.frames.holds == 1, "\(r.outs)")

    r = run(["a\(begin)一帧的", "前半", "后半\(end)b"])
    check("一帧分在几块里：攒到结束一起交", r.outs == ["a", "", "一帧的前半后半b"] && !r.frames.holding, "\(r.outs)")

    r = run(["x\(esc)[?20", "26h中间\(esc)[?2026", "l尾"])
    check("标记本身被切开：接上下一块再认", r.outs == ["x", "", "中间尾"], "\(r.outs)")

    r = run(["\(esc)[?2026", "$p"])
    check("像标记开头的别的序列（问支不支持同步输出）照原样交", r.outs == ["", "\(esc)[?2026$p"], "\(r.outs)")

    r = run(["清到行尾\(esc)[K"])
    check("块尾是别的转义序列：不等下一块", r.outs == ["清到行尾\(esc)[K"], "\(r.outs)")

    r = run(["字\(esc)", "[31m红"])
    check("块尾只有一个 ESC：和下一块接起来交", r.outs == ["字", "\(esc)[31m红"], "\(r.outs)")

    r = run(["多余的结束\(end)照常"])
    check("没开始的结束标记只是拿掉", r.outs == ["多余的结束照常"] && !r.frames.holding, "\(r.outs)")

    r = run(["\(begin)外\(begin)里\(end)后"])
    check("攒着时又来一个开始：还是同一帧", r.outs == ["外里后"] && r.frames.holds == 1, "\(r.outs)")

    var f = SyncFrames()
    _ = f.take(Array("\(begin)没结束的\(esc)[?20".utf8))
    let flushed = String(decoding: f.flush(), as: UTF8.self)
    check("超时：攒着的和半个标记照原样交出去", flushed == "没结束的\(esc)[?20" && !f.holding, flushed)
    check("交完以后照常", String(decoding: f.take(Array("下一块".utf8)), as: UTF8.self) == "下一块")

    // 随便切：交出去的接起来就是拿掉标记的原文，每次交完都不停在一帧的中间
    var stream: [UInt8] = []
    var stripped: [UInt8] = []
    var inside: Set<Int> = []   // 拿掉标记以后，落在一帧中间的位置（交到这里为止就是交了半帧）
    var seed: UInt64 = 7
    func next(_ n: Int) -> Int {
        seed = seed &* 6364136223846793005 &+ 1442695040888963407
        return Int((seed >> 33) % UInt64(n))
    }
    let pieces = ["行\r\n", "\(esc)[2K", "\(esc)[?25l", "\(esc)[?25h", "\(esc)[3A", "──", "\(esc)[?2026$p", "x"]
    for _ in 0..<300 {
        let framed = next(3) > 0
        if framed { stream += Array(begin.utf8) }
        let start = stripped.count
        for _ in 0..<(1 + next(6)) {
            let p = Array(pieces[next(pieces.count)].utf8)
            stream += p
            stripped += p
        }
        if framed {
            stream += Array(end.utf8)
            for i in (start + 1)..<stripped.count { inside.insert(i) }
        }
    }
    var g = SyncFrames()
    var got: [UInt8] = []
    var cutMidFrame = 0
    var i = 0
    while i < stream.count {
        let n = min(stream.count - i, 1 + next(40))
        got += g.take(stream[i..<(i + n)])
        if inside.contains(got.count) { cutMidFrame += 1 }
        i += n
    }
    got += g.flush()
    check("随便切开：交出去的接起来就是拿掉标记的原文", got == stripped, "\(got.count) / \(stripped.count)")
    check("随便切开：每次交完都不停在一帧的中间", cutMidFrame == 0, "\(cutMidFrame)")
}
