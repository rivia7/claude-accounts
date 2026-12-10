import CcaRemoteKit
import Foundation
import Observation

// 多账号协作的看板、判别器的偏好表那两页（docs/dev/swarm.md「共享看板和判别器」；Mac App 的 SwarmBoardModel、SwarmRouteDraft）：经远程管理
// 向那台电脑要（CcaRemoteKit 的 Board.swift），请求在 AppModel 里（openBoard、loadBoard、openRoute……）。Android 的 model/Swarm.kt 照这一份

/// 「看板」那一页：哪台电脑上的哪次协作、要到的看板、展开看的全文
@MainActor @Observable
final class SwarmBoardPage: Identifiable {
    let peer: Peer
    /// 协作的编号（领队的 SwarmTag.id）
    let swarm: String
    /// 领队的会话的叫法（标题下面写它）
    let lead: String
    /// 要到的看板（还没要到是 nil）
    var board: SwarmBoard?
    /// 没要到的原因（有看板时也可能有：这一次没刷新成）
    var error: String?
    var loading = false
    /// 正在要的时候又要了一次（看板又变了、下拉刷新）：这一次回来再要一次
    var again = false
    /// 展开着的全文（编号 → 全文）、正在要全文的、没要到的原因
    var opened: [Int: String] = [:]
    var fetching: Set<Int> = []
    var fullErrors: [Int: String] = [:]

    init(peer: Peer, swarm: String, lead: String) {
        self.peer = peer
        self.swarm = swarm
        self.lead = lead
    }

    /// 协作编号的头 8 位（终端里 cca swarm board 认它）
    var short: String { String(swarm.prefix(8)) }
}

/// 「判别器」那一页：那台电脑上的偏好表，正在改的那一类和挑的模型
@MainActor @Observable
final class SwarmRoutePage: Identifiable {
    let peer: Peer
    var route: SwarmRoute?
    var error: String?
    var loading = false
    var saving = false
    /// 正在改的那一类（SwarmRoute.kindIDs 里的；nil 是没在改）、挑好的先后
    var editing: String?
    var picked: [SwarmRouteChoice] = []

    init(peer: Peer) {
        self.peer = peer
    }

    /// 改这一类：从它现在的先后开始
    func edit(_ k: SwarmRouteKind) {
        editing = k.kind
        picked = k.models
        error = nil
    }

    func cancel() {
        editing = nil
        picked = []
    }

    /// 还能加的（能选的里面没挑的，照电脑给的先后）
    var addable: [SwarmRouteChoice] { (route?.choices ?? []).filter { !picked.contains($0) } }
    var canAdd: Bool { picked.count < SwarmRoute.modelsMax && !addable.isEmpty }

    func add(_ c: SwarmRouteChoice) {
        guard canAdd, !picked.contains(c) else { return }
        picked.append(c)
    }

    func remove(_ c: SwarmRouteChoice) { picked.removeAll { $0 == c } }

    /// 往前（by -1）、往后（by 1）挪一个
    func move(_ c: SwarmRouteChoice, by d: Int) {
        guard let i = picked.firstIndex(of: c), picked.indices.contains(i + d) else { return }
        picked.swapAt(i, i + d)
    }

    /// 和电脑上现在的不一样（保存才有用）
    var changed: Bool {
        guard let k = editing, let now = route?.kind(k) else { return false }
        return now.models != picked
    }
}
