import CcaRemoteKit
import Foundation
import Security

/// 界面背后的那一头：真的（RemoteClient，连服务器）或者演示（DemoBackend，本地模拟，不联网）
@MainActor
protocol Backend: AnyObject {
    var isDemo: Bool { get }
    func peers() -> [Peer]
    /// 别人只共享给这台手机看的会话（RemoteClient.shares：一个会话一项，不算配对的电脑）
    func shares() -> [Peer]
    /// 配对的电脑和它们上面的会话，再是共享来的会话
    func list() async -> [PeerListing]
    func pair(_ invite: PairInvite, progress: @escaping @Sendable (PairStep) -> Void) async throws -> Peer
    @discardableResult func unpair(_ peer: Peer) async -> Bool
    /// fresh：刚远程启动的会话（服务器上可能还没有它：Attachment 的 fresh）
    func link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Bool, fresh: Bool) -> TerminalLink
    /// 远程启动（CcaRemoteKit 的 Launch.swift）：请那台电脑的启动器照模板起一个会话，等它回话。account：挑的账号（说明里能挑的那几个
    /// 之一）；旧版的 cca 的说明里没有能挑的账号，是 nil（用模板自己定的账号）；dir：选的项目（projects 列的一个），模板写了文件夹的是 nil；
    /// review：这个会话打开并行评审（说明里说能打开的才给）
    func launch(peer: Peer, launcher: HostLauncher, template: LaunchTemplate, account: LaunchAccount?, dir: String?, cols: Int, rows: Int,
                line: String?, review: Bool, grant: String?) async -> LaunchResult
    /// 问那台电脑起会话时能选哪些项目（CcaRemoteKit 的 Projects.swift，RemoteClient.projects）：没写文件夹的模板用
    func projects(peer: Peer, launcher: HostLauncher) async -> ProjectsResult
    /// 续接以前的一个会话（Launch.swift，RemoteClient.resume）：请那台电脑的启动器接着它再起一次，等它回话。session：它的编号（HostResume.id）；
    /// account：换成哪个账号（AccountStatus.id），nil 是它原来的
    func resume(peer: Peer, launcher: HostLauncher, session: String, account: String?, cols: Int, rows: Int, review: Bool, grant: String?) async -> LaunchResult
    /// 远程管理（CcaRemoteKit 的 Manage.swift）：请那台电脑的启动器做一样（马上查用量、统计折合金额、开关远程会话和状态栏里的本次金额、改别名、排序、
    /// 重置额度：在电脑上运行 cca 的同一条命令），等它回话
    func manage(peer: Peer, launcher: HostLauncher, op: ManageOp) async -> ManageResult
    /// 多账号协作的看板、判别器的偏好表（CcaRemoteKit 的 Board.swift，RemoteClient.swarm）：进那台电脑的启动器要、改，它自己答
    func swarm(peer: Peer, launcher: HostLauncher, op: ManageOp) async -> SwarmReply
    /// 会话共享（CcaRemoteKit 的 Share.swift，RemoteClient.sharing）：请那台电脑共享、停止共享，问它共享给了谁
    func sharing(peer: Peer, launcher: HostLauncher, op: ManageOp) async -> ShareReply
    /// 定时任务（CcaRemoteKit 的 Schedule.swift，RemoteClient.schedule）：问那台电脑有哪些、最近怎么样，请它加、改、开关、现在就跑、合并或者不要改动
    func schedule(peer: Peer, launcher: HostLauncher, ask: ScheduleAsk) async -> ScheduleReply
    /// 给会话起别名（CcaRemoteKit 的 RemoteClient.rename：进这个会话，头一帧是 RENAME，等宿主回话）；空的是去掉。只给 SessionInfo.canRename 的会话用
    func rename(peer: Peer, session: RemoteSession, alias: String) async -> RenameResult
    /// 这台手机在这台服务器上的指纹（电脑那头 `cca remote peers` 看得到同一个）
    func fingerprint(on server: ServerRef) -> String?
    /// 配对的电脑所在的服务器（每台一次）
    func servers() -> [ServerRef]
    /// 这台手机到这台服务器现在怎么走（RemoteClient.paths：有哪些入口、现在经哪个；演示的直接连着）
    func paths(on server: ServerRef) -> ServerPaths
    /// 在这台服务器上登记推送（Pusher）；sids：只推这几个会话，nil 是都推；usage：也推额度的通知，nil 是不说
    func pushSet(on server: ServerRef, token: String, env: String, sids: [String]?, usage: Bool?) async -> PushSetResult
    /// 通知扩展用的通知密钥照配对表重写一遍（一样就不动）
    func syncNoteKeys()
}

/// 接着的一个会话（Attachment 或者演示的那种）：事件在主线程上出来
@MainActor
protocol TerminalLink: AnyObject {
    var onOutput: (Bytes) -> Void { get set }
    /// 会话现在的大小（新的宿主说的；演示的不说）
    var onSize: (Int, Int) -> Void { get set }
    /// 回放的一段：会话照这么大（列、行）时写的输出（新的宿主说的，Attachment.onPast；演示的不说）
    var onPast: ((Int, Int, Bytes) -> Void)? { get set }
    var onState: (Attachment.State) -> Void { get set }
    var onExit: (Int32) -> Void { get set }
    /// 会话推来的通知（演示的没有）
    var onNote: (Note) -> Void { get set }
    /// 会话的内容简介（新的宿主接上时说一次、变了再说，Attachment.onTopic；演示的不说：照说明里的）
    var onTopic: (String) -> Void { get set }
    func start()
    func nudge()
    @discardableResult func input(_ data: Bytes) -> Bool
    func resize(cols: Int, rows: Int)
    /// 全屏显示：会话照这块屏幕排（Attachment.fill；演示的不管）
    func fill(_ on: Bool)
    func detach()
    /// 宿主说贴来的图片贴上了没有（pasteImage 送出去的一张一个；旧版的宿主不回）
    var onPasted: (ImagePaste) -> Void { get set }
    /// 结束会话（只给 SessionInfo.canEnd 的会话用）。回：送出去了没有；结束了照会话自己退出那样来 onExit、closed("ended")
    @discardableResult func end() -> Bool
    /// 贴一张图片（只给 SessionInfo.canImage 的会话用）：nil 是送出去了，不然是没送的原因（Attachment.pasteImage）
    func pasteImage(_ data: Bytes) -> ImagePaste?
    /// 接着、直接连着那台电脑（局域网直连，Attachment.direct），不经服务器中转；演示的总是 false
    var direct: Bool { get }
    /// 并行评审（宿主说的 REVIEW，接上时说一次、变了再说，Attachment.onReview）：等着定交不交的意见（Codex、Antigravity 的会话）、谁在评（开着评审的
    /// 会话）；nil 是没开、没有了。演示的那个 Codex 会话一接上就有一份
    var onReview: (Review?) -> Void { get set }
    /// 定显示着的那几条交不交（REVIEW_SET，Attachment.decideReview）：宿主回的结果；演示的过一会儿说定下了
    func decideReview(send: Bool, ids: [Int]) async -> ReviewDecision
    /// 评审从头开始（REVIEW_SET 的 anew，Attachment.restartReview）：宿主回的结果；演示的过一会儿说好了
    func restartReview() async -> ReviewDecision
}

extension Attachment: TerminalLink {}

/// 真的那一头：CcaRemoteKit 的 RemoteClient，密钥存钥匙串
@MainActor
final class LiveBackend: Backend {
    let client: RemoteClient

    init(deviceName: String) {
        client = RemoteClient(store: KeychainStore.shared, deviceName: deviceName)
    }

    var isDemo: Bool { false }
    func peers() -> [Peer] { client.peers() }
    func shares() -> [Peer] { client.shares() }
    func list() async -> [PeerListing] { await client.list() }

    func pair(_ invite: PairInvite, progress: @escaping @Sendable (PairStep) -> Void) async throws -> Peer {
        try await client.pair(invite, progress: progress)
    }

    func unpair(_ peer: Peer) async -> Bool { await client.unpair(peer) }

    func link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Bool, fresh: Bool) -> TerminalLink {
        Attachment(client: client, peer: peer, sid: session.sid, cols: cols, rows: rows, readOnly: readOnly || session.info.viewOnly, fresh: fresh)
    }

    func launch(peer: Peer, launcher: HostLauncher, template: LaunchTemplate, account: LaunchAccount?, dir: String?, cols: Int, rows: Int,
                line: String?, review: Bool, grant: String?) async -> LaunchResult {
        await client.launch(peer, launcher: launcher.sid, template: template, cols: cols, rows: rows, line: line, account: account?.id,
                            dir: dir, review: review, grant: grant)
    }

    func projects(peer: Peer, launcher: HostLauncher) async -> ProjectsResult {
        await client.projects(peer, launcher: launcher.sid)
    }

    func resume(peer: Peer, launcher: HostLauncher, session: String, account: String?, cols: Int, rows: Int, review: Bool, grant: String?) async -> LaunchResult {
        await client.resume(peer, launcher: launcher.sid, session: session, cols: cols, rows: rows, account: account, review: review, grant: grant)
    }

    func manage(peer: Peer, launcher: HostLauncher, op: ManageOp) async -> ManageResult {
        await client.manage(peer, launcher: launcher.sid, op: op)
    }

    func swarm(peer: Peer, launcher: HostLauncher, op: ManageOp) async -> SwarmReply {
        await client.swarm(peer, launcher: launcher.sid, op: op)
    }

    func sharing(peer: Peer, launcher: HostLauncher, op: ManageOp) async -> ShareReply {
        await client.sharing(peer, launcher: launcher.sid, op: op)
    }

    func schedule(peer: Peer, launcher: HostLauncher, ask: ScheduleAsk) async -> ScheduleReply {
        await client.schedule(peer, launcher: launcher.sid, ask)
    }

    func rename(peer: Peer, session: RemoteSession, alias: String) async -> RenameResult {
        await client.rename(peer, sid: session.sid, alias: alias)
    }

    func fingerprint(on server: ServerRef) -> String? { client.fingerprint(on: server) }

    func servers() -> [ServerRef] { client.servers() }

    func paths(on server: ServerRef) -> ServerPaths { client.paths(on: server) }

    func pushSet(on server: ServerRef, token: String, env: String, sids: [String]?, usage: Bool?) async -> PushSetResult {
        await client.pushSet(on: server, token: token, env: env, sids: sids, usage: usage)
    }

    /// 存进 App 和通知扩展共用的钥匙串分组（NoteKeychain）：通知扩展只拿得到这几把，拿不到配对的密钥
    func syncNoteKeys() {
        try? NoteKeychain.write(client.noteKeys(), group: NoteKeychain.group)
    }
}

/// 密钥（这台手机在每台服务器上的身份、每个配对的密钥）存钥匙串：只在这台设备上（不进 iCloud 钥匙串、不跟着备份到别的设备），
/// 开机后第一次解锁以后才读得到。配对表（不是秘密：机器名、服务器地址和指纹）存在 App 自己的目录里。这些都在 App 自己的钥匙串分组里
/// （默认的那个：.entitlements 里 keychain-access-groups 的第一个）；通知扩展读的通知密钥另在和它、小组件共用的分组里（NoteKeychain），
/// 写给小组件的那一份也在那里（GlanceStore）。
/// 钥匙串里的东西删掉 App 以后还在：重新装的第一次打开时清掉（配对表已经没了，留着的密钥用不上）
final class KeychainStore: RemoteStore, @unchecked Sendable {
    static let shared = KeychainStore()
    private let service = "cca.remote"
    private let lock = NSLock()

    private var peersURL: URL {
        let dir = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask)[0]
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        return dir.appendingPathComponent("peers.json")
    }

    private init() {
        let d = UserDefaults.standard
        if !d.bool(forKey: "installed") {
            SecItemDelete([kSecClass: kSecClassGenericPassword, kSecAttrService: service] as CFDictionary)
            SecItemDelete([kSecClass: kSecClassGenericPassword, kSecAttrService: NoteKeychain.service] as CFDictionary)
            SecItemDelete([kSecClass: kSecClassGenericPassword, kSecAttrService: GlanceStore.service] as CFDictionary)
            d.set(true, forKey: "installed")
        }
    }

    func secret(_ key: String) -> Bytes? {
        let q: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: service, kSecAttrAccount: key,
                                  kSecReturnData: true, kSecMatchLimit: kSecMatchLimitOne]
        var out: CFTypeRef?
        guard lock.withLock({ SecItemCopyMatching(q as CFDictionary, &out) }) == errSecSuccess, let d = out as? Data else { return nil }
        return Bytes(d)
    }

    func setSecret(_ key: String, _ value: Bytes?) throws {
        let base: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: service, kSecAttrAccount: key]
        try lock.withLock {
            SecItemDelete(base as CFDictionary)
            guard let value else { return }
            var add = base
            add[kSecValueData] = Data(value)
            add[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
            add[kSecAttrSynchronizable] = false
            let st = SecItemAdd(add as CFDictionary, nil)
            guard st == errSecSuccess else { throw RemoteFailure("keychain", status: Int(st)) }
        }
    }

    func peersData() -> Data? {
        try? Data(contentsOf: peersURL)
    }

    func setPeersData(_ data: Data) throws {
        try data.write(to: peersURL, options: [.atomic, .completeFileProtectionUntilFirstUserAuthentication])
    }
}
