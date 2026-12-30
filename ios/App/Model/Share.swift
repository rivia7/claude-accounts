import CcaRemoteKit
import Foundation
import Observation

// 会话共享的那一页（docs/dev/remote.md「会话共享」；Mac App 的 RemoteShareDraft）：经远程管理请那台电脑共享、停止共享（CcaRemoteKit 的
// Share.swift），请求在 AppModel 里（openShare、fetchShare、share……）。Android 的 model/Share.kt 照这一份

/// 电脑上的 cca 要先问的（让对方操作、给 Team 外面的链接）：它问的几句原样在手机上问，同意了带着同意再请一次
struct ShareAsk: Identifiable {
    let id = UUID()
    /// 同意了要发的那一样（granted 是 true 的）
    let op: ManageOp
    let title: String
    let question: String
    let detail: String
}

/// 「共享会话」那一页：哪台电脑上的哪个会话，给 Team 里的哪几台、能做什么、多久；给 Team 外面的人开的链接；正在共享给谁
@MainActor @Observable
final class SharePage: Identifiable {
    let peer: Peer
    /// 共享哪个会话（打开这一页时列表里的那一份）
    let session: RemoteSession
    /// 给谁：false 是 Team 里的设备，true 是 Team 外面的人（开一个链接）
    var outside = false
    /// Team 里能共享给哪几台（那台电脑问 Team 的服务器要来的）；还没要到、没要成是 nil
    private(set) var members: [ShareMember]?
    /// 还有几台没列出来（设备太多：在电脑上共享给它们）
    private(set) var more = 0
    /// 会话走哪个 Team 的服务器（给人看的名字）
    private(set) var team: String?
    /// 设备没要到的原因
    var membersError: String?
    var loading = false
    /// 挑中的设备（编号）
    private(set) var chosen: Set<String> = []
    /// 让它们操作（电脑上的 cca 会先问）；默认只能看
    var control = false
    var life = ShareLife.end
    var linkLife = ShareLife.hour
    /// 现在共享给了谁
    private(set) var shares: [SessionShare] = []
    /// 刚开好的链接（只在内存里，关掉这一页就没有了）
    private(set) var link: SharedLink?
    /// 正在请电脑共享、停止共享（按钮先停用）
    var busy = false
    /// 做成了什么（电脑上的 cca 说的那句）、没做成的原因
    var done: String?
    var error: String?
    /// 电脑说没有这个会话了；列表里看不到它了（那台电脑一时没连着服务器的话，回来了就又有）
    private(set) var over = false
    var missing = false
    /// 会话已经结束了：共享不了了
    var ended: Bool { over || missing }
    /// 电脑上的 cca 要先问的（这一页上弹出来问）
    var ask: ShareAsk?
    /// 共享给了谁改过几次：问的时候以后又改过的，问到的那一份共享是旧的（take 的 since）
    private(set) var changes = 0

    init(peer: Peer, session: RemoteSession) {
        self.peer = peer
        self.session = session
    }

    /// 挑中的设备，照列出来的先后
    var picked: [String] { (members ?? []).map(\.id).filter(chosen.contains) }

    func isChosen(_ m: ShareMember) -> Bool { chosen.contains(m.id) }

    /// 挑一台、不挑了：一个会话最多共享给几个，一次挑的不超过它
    func choose(_ m: ShareMember, _ on: Bool) {
        if !on { chosen.remove(m.id) } else if chosen.count < ManageOp.shareMax { chosen.insert(m.id) }
    }

    /// 这台现在有的共享（再共享一次就是换掉它）
    func current(_ m: ShareMember) -> SessionShare? { shares.first { $0.member == m.id } }

    var canShare: Bool { !busy && !ended && !picked.isEmpty }
    var canMakeLink: Bool { !busy && !ended }

    /// 刚开好的链接现在怎么样了：还没人打开、打开了，或者已经没有了（到期作废、停掉了）
    var linkShare: SessionShare? { link.flatMap { l in shares.first { $0.id == l.id } } }

    /// 问到了能共享给谁、现在共享给了谁；since：问的时候的 changes（那以后又改过的话，问到的共享是旧的，只换设备）
    func take(_ s: SessionSharing, since: Int) {
        members = s.members
        more = s.more
        team = s.team ?? team
        membersError = s.members == nil ? s.error ?? Texts.shareNoList : nil
        chosen = chosen.filter { id in s.members?.contains { $0.id == id } == true }
        if since == changes { shares = s.shares }
    }

    /// 共享、停止做完了：电脑说的现在共享给了谁；nil 是会话已经不在了
    func take(_ now: [SessionShare]?) {
        changes += 1
        if let now { shares = now } else { gone() }
    }

    func gone() {
        over = true
        shares = []
    }

    func shared() { chosen = [] }

    func made(_ l: SharedLink) { link = l }

    /// 收起链接（再开一个）
    func forgetLink() { link = nil }
}
