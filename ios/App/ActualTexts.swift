import CcaRemoteKit
import Foundation

/// 实际模型的说法（账号详情页的「实际模型」一节）：和 Mac App 的 Texts.actual…（macos/Sources/CcaKit/Model/ActualTexts.swift）、Android 的
/// 同名几个一字不差；手机上不排成表，一种一行，下面一句是选的模型、来源、时间（actualDetail）
extension Texts {
    static let actualTitle = "实际模型"
    /// 这一节比的是什么
    static let actualCaption = "每次请求选的模型，和服务器报的、实际回答的模型是否一致。"
    /// 无法识别账号的那一段：名字、它下面的说明
    static let actualUnattributed = "无法识别账号"
    static let actualUnattributedNote = "Antigravity App 里的请求、直接运行 agy 的请求：各 Gemini 账号共用同一份会话库，无法识别属于哪个账号。"
    /// 最后那一句：只比对名字，不是模型检测
    static let actualFootnote = "只比对服务器报的模型名：名称一致不代表没有「降智」，那个用「模型检测」查。变体是名称比选的模型多出几段的版本（多半是灰度、试验中的）。"

    /// 结论的叫法（先换成认得的：ActualModels.Row.shownVerdict；cca 以后多出的别的结论当不一致）
    static func actualVerdict(_ v: String) -> String {
        switch v {
        case "same": return "一致"
        case "variant": return "变体"
        default: return "不一致"
        }
    }

    /// 请求是从哪来的（不认得的照 cca 给的写）
    static func actualSource(_ s: String) -> String {
        switch s {
        case "cli": return "命令行"
        case "app": return "App"
        default: return s
        }
    }

    /// 那一句：「近 30 天 1,234 次请求，其中 12 次与选的模型不一致」「近 30 天 1,234 次请求，实际回答的都是选的模型」
    static func actualSummary(_ m: ActualModels) -> String {
        let head = "近 \(m.days) 天 \(grouped(m.requests)) 次请求，"
        return head + (m.differs > 0 ? "其中 \(grouped(m.differs)) 次与选的模型不一致" : "实际回答的都是选的模型")
    }

    /// 这个账号没有记录（无法识别账号的有）
    static func actualNone(days: Int) -> String {
        "近 \(days) 天没有请求记录。"
    }

    /// 没列出的还有几种
    static func actualMore(_ n: Int) -> String {
        "还有 \(n) 种没有列出。"
    }

    /// 一种有几次请求：「1,503 次」
    static func actualRequests(_ n: Int) -> String {
        "\(grouped(n)) 次"
    }

    /// 头一次到最近一次（都是所在的小时）：同一天只写一个，同一个月的后面只写日（「12 月 24 日–25 日」）
    static func actualDays(_ r: ActualModels.Row, now: Double) -> String {
        guard let first = r.firstEpoch ?? r.lastEpoch, let last = r.lastEpoch ?? r.firstEpoch else { return "" }
        let cal = Calendar.current
        let head = dayText(first, now: now)
        let a = cal.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: first))
        let b = cal.dateComponents([.year, .month, .day], from: Date(timeIntervalSince1970: last))
        if a.year == b.year, a.month == b.month {
            return a.day == b.day ? head : head + "–\(b.day ?? 0) 日"
        }
        return head + "–" + dayText(last, now: now)
    }

    /// 一种下面的那一句：选的模型（一致的不写）、来源（有 App 里的请求时才写）、时间：「选的模型 Gemini Carbon (High) · App · 12 月 24 日–25 日」
    static func actualDetail(_ r: ActualModels.Row, source: Bool, now: Double) -> String {
        [r.asked.map { "选的模型 " + $0 }, source ? actualSource(r.source) : nil, nonEmpty(actualDays(r, now: now))].compactMap { $0 }
            .joined(separator: " · ")
    }
}
