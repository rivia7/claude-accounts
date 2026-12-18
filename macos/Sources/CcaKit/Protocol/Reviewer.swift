import Foundation

/// 并行评审请哪个账号（PROTOCOL 2.2 的 `config.reviewer`；`cca reviewer`）：Claude Code 的会话每做完一轮，请这个 ChatGPT 或 Gemini 账号
/// 在旁边看一遍。关着时几项都是 nil
struct ReviewerSetting: Decodable, Sendable, Equatable {
    /// 哪种工具的账号；关着是 nil（cca 写 null）
    var tool: ToolID?
    /// 账号的 `id`（账号目录名）：改别名不变
    var id: String?
    /// 账号表的键、显示的名字；选的账号不在账号表里了时是 nil
    var key: String?
    var name: String?

    enum CodingKeys: String, CodingKey { case tool, id, key, name }

    init(from decoder: Decoder) throws {
        let c = try decoder.container(keyedBy: CodingKeys.self)
        tool = c.string(.tool).flatMap { $0.isEmpty ? nil : ToolID(rawValue: $0) }
        id = c.string(.id)
        key = c.string(.key)
        name = c.string(.name)
    }

    /// 设置里现在选着的那一项
    var choice: ReviewerChoice {
        guard let tool, let id, !id.isEmpty else { return .off }
        return .account(tool, id: id)
    }
}

/// 设置里「评审账号」的一个选项
enum ReviewerChoice: Hashable, Sendable {
    case off
    /// 哪种工具的哪个账号（账号的 `id`）
    case account(ToolID, id: String)

    /// `cca reviewer` 后面那个参数
    var argument: String {
        switch self {
        case .off: return "off"
        case .account(let t, let id): return "\(t.rawValue):\(id)"
        }
    }
}
