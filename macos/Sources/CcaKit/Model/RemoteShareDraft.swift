import Foundation

// 会话共享的弹层（PROTOCOL 9.7，「共享…」）：给 Team 里的哪几台、能做什么、多久；给 Team 外面的人开一个只能看的链接；正在共享给谁。

/// 共享多久（`cca remote share --for` 的值，挑几个常用的；最长多久由 cca 守着：链接 1 天，Team 里的设备 7 天）
enum RemoteShareLife: String, CaseIterable, Sendable {
    /// 到会话结束（只给 Team 里的设备）
    case end
    case halfHour = "30m"
    case hour = "1h"
    case workday = "8h"
    case day = "1d"
    case week = "7d"

    static let team: [RemoteShareLife] = [.end, .hour, .workday, .day, .week]
    static let link: [RemoteShareLife] = [.halfHour, .hour, .workday, .day]
}

/// 「共享…」弹层里填的、看的东西（这套工具链里 @State 用不了：放在被观察的对象里）。共享出去、停止都由 cca 做，不行的原因（cca 说的）写在弹层里。
@MainActor @Observable
final class RemoteShareDraft: Identifiable {
    nonisolated let id = UUID()
    /// 共享哪个会话（打开弹层时列表里的那一份）
    let session: RemoteSession
    /// 给谁：false 是 Team 里的设备，true 是 Team 外面的人（开一个链接）
    var outside = false
    /// Team 里能共享给哪几台（cca 问 Team 的服务器要来的）；还没要到、没要成是 nil
    private(set) var members: [RemoteShareMember]?
    /// 会话走哪个 Team 的服务器（给人看的名字）
    private(set) var team: String?
    /// 设备没要到的原因
    var membersError: String?
    var loading = false
    /// 挑中的设备（编号）
    private(set) var chosen: Set<String> = []
    /// 让它们操作（cca 会先问）；默认只能看
    var control = false
    var life = RemoteShareLife.end
    var linkLife = RemoteShareLife.hour
    /// 现在共享给了谁：弹层开着时跟着最近一次查到的换
    private(set) var shares: [RemoteShare]
    /// 刚开好的链接（只在内存里，关掉弹层就没有了）
    private(set) var link: RemoteShareLinkDoc?
    /// 正在交给 cca（按钮先停用）
    var busy = false
    /// 做成了什么（cca 说的那句）、没做成的原因
    var done: String?
    var error: String?
    /// 会话已经结束了：共享不了了
    private(set) var ended = false

    init(session: RemoteSession) {
        self.session = session
        shares = session.shares
    }

    /// 一个会话最多共享给几个（cca 的 `PER_SESSION`）：一次挑的不超过它
    static let limit = 8

    /// 挑中的设备，照列出来的先后（`cca remote share` 后面写的）
    var picked: [String] { (members ?? []).map(\.id).filter(chosen.contains) }

    func isChosen(_ m: RemoteShareMember) -> Bool { chosen.contains(m.id) }

    func choose(_ m: RemoteShareMember, _ on: Bool) {
        if !on { chosen.remove(m.id) } else if chosen.count < Self.limit { chosen.insert(m.id) }
    }

    /// 这台现在有的共享（再共享一次就是换掉它）
    func current(_ m: RemoteShareMember) -> RemoteShare? { shares.first { $0.member == m.id } }

    var canShare: Bool { !busy && !ended && !picked.isEmpty }
    var canMakeLink: Bool { !busy && !ended }

    /// 刚开好的链接现在怎么样了：还没人打开、打开了，或者已经没有了（到期作废、停掉了）
    var linkShare: RemoteShare? { link.flatMap { l in shares.first { $0.id == l.id } } }

    /// 问到了能共享给谁、现在共享给了谁
    func take(_ doc: RemoteShareDoc) {
        members = doc.members
        team = doc.teamName ?? team
        membersError = doc.members == nil ? doc.error ?? "无法获取 Team 里的设备" : nil
        shares = doc.shares
        chosen = chosen.filter { id in doc.members?.contains { $0.id == id } == true }
    }

    /// 会话列表查到了新的：共享给了谁跟着换；这台 Mac 上已经没有它了就是结束了
    func take(_ doc: RemoteDoc) {
        guard let s = doc.session(session.id), s.isLocal else {
            ended = true
            shares = []
            return
        }
        ended = false
        shares = s.shares
    }

    func shared() { chosen = [] }

    func made(_ doc: RemoteShareLinkDoc) { link = doc }

    /// 收起链接（再开一个）
    func forgetLink() { link = nil }
}

extension RemoteShareDraft: Equatable {
    nonisolated static func == (a: RemoteShareDraft, b: RemoteShareDraft) -> Bool { a === b }
}
