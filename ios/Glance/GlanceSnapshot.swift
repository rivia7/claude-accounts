import Foundation
import Security

// 这个文件夹（ios/Glance）App 和小组件（ios/Widgets）两个目标都编：App 照总览的口径算好写进去、截图时画；小组件只读、只画。
// 手机上「一眼看到的」（Mac App 的菜单栏面板那样）：docs/dev/ios.md「小组件」

/// 小组件显示的那一份「各个账号现在怎样」：App 每次取到各台电脑放上来的账号状态时算好（AppModel.updateGlance），存进和通知扩展、
/// 小组件共用的钥匙串分组（GlanceStore）。里面只有要显示的字和数——账号的别名、现在怎样、几条用量、头像的字和颜色、哪台电脑——
/// 没有密钥，也没有放上来时本来就不给的邮箱、账号表的键；小组件不联网、碰不到配对的密钥
struct GlanceSnapshot: Codable, Equatable, Sendable {
    /// App 取到这些的时候（小组件写「几分钟前」）
    var taken: Date
    /// 官方账号（第三方 API 没有额度），几台电脑上的同一个账号只有一份（和总览留的是同一份），照总览的先后
    var accounts: [GlanceAccount]
}

/// 一个账号（字段照 CcaRemoteKit 的 AccountStatus 和总览卡片）
struct GlanceAccount: Codable, Equatable, Identifiable, Sendable {
    /// 配对编号、这个配对里认这个账号的编号：点它打开 App 里这个账号的那一页
    var pid: String
    var account: String
    var id: String { pid + "/" + account }
    /// claude、codex、agy
    var tool: String
    var name: String
    /// 头像里的字、颜色（那台电脑给的「#RRGGBB」）
    var badge: String
    var color: String?
    var busy: Bool
    /// 现在怎样（总览卡片上那句话）；later：额度用完的窗口重置以后的样子（到了那时小组件换成它）
    var state: GlanceState
    var later: GlanceState? = nil
    /// 总览卡片上的小条：5 小时、本周、按模型（Antigravity 是各组里用得最多的）
    var meters: [GlanceMeter]

    func state(at d: Date) -> GlanceState {
        if let later, let at = later.from, d >= at { return later }
        return state
    }
}

struct GlanceState: Codable, Equatable, Sendable {
    /// 从什么时候起是这样（later 才有）
    var from: Date? = nil
    var line: String
    var mark: GlanceMark
    /// 建议先用（沙漏）
    var useFirst: Bool
    /// 高信噪比风控短标签（仅高风险、已封禁、疑似封禁或高危关联簇非空；旧快照缺省为 nil）
    var risk: String? = nil
}

/// 那句话前面的小记号（和总览一样，颜色只表达状态）：在用绿点、未登录灰点、账号不符 / 登录失效 / 节点选错了橙点、
/// 端口 / 出口有问题红点、额度用完灰色的月亮，空闲不画
enum GlanceMark: String, Codable, Sendable {
    case none, busy, loggedOut, warn, bad, usedUp
}

struct GlanceMeter: Codable, Equatable, Sendable {
    /// 「5h」「周」、模型名
    var label: String
    /// 用了百分之几；nil 是还没有数据（写「—」）
    var percent: Double?
    /// 什么时候重置（过了就写「已重置」）；reset：cca 已经算好是重置过的
    var resets: Date?
    var reset = false
    /// cca 说数据已经过时（灰着）
    var stale: Bool

    /// 和 CcaRemoteKit 的 UsageWindow.isReset 一样
    func isReset(at d: Date) -> Bool { reset || resets.map { $0 <= d } ?? false }
}

/// 存在和通知扩展、小组件共用的钥匙串分组里（各自 Info.plist 的 CcaKeychainGroup，和通知密钥同一个分组：CcaRemoteKit 的 NoteKeychain）；
/// 只在这台设备上，开机后第一次解锁以后就读得到（锁着屏时的小组件也要读）
enum GlanceStore {
    static let service = "cca.remote.glance"
    private static let account = "snapshot"

    static var group: String? {
        Bundle.main.object(forInfoDictionaryKey: "CcaKeychainGroup") as? String
    }

    static func read() -> GlanceSnapshot? {
        var q: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: service, kSecAttrAccount: account,
                                  kSecReturnData: true, kSecMatchLimit: kSecMatchLimitOne]
        if let group { q[kSecAttrAccessGroup] = group }
        var out: CFTypeRef?
        guard SecItemCopyMatching(q as CFDictionary, &out) == errSecSuccess, let d = out as? Data else { return nil }
        return try? JSONDecoder().decode(GlanceSnapshot.self, from: d)
    }

    /// 换成这一份（nil 是删掉：没有配对的电脑了）；写成了是 true
    @discardableResult
    static func write(_ s: GlanceSnapshot?) -> Bool {
        var base: [CFString: Any] = [kSecClass: kSecClassGenericPassword, kSecAttrService: service, kSecAttrAccount: account]
        if let group { base[kSecAttrAccessGroup] = group }
        guard let s else {
            let st = SecItemDelete(base as CFDictionary)
            return st == errSecSuccess || st == errSecItemNotFound
        }
        guard let data = try? JSONEncoder().encode(s) else { return false }
        let st = SecItemUpdate(base as CFDictionary, [kSecValueData: data] as CFDictionary)
        if st == errSecSuccess { return true }
        guard st == errSecItemNotFound else { return false }
        var add = base
        add[kSecValueData] = data
        add[kSecAttrAccessible] = kSecAttrAccessibleAfterFirstUnlockThisDeviceOnly
        add[kSecAttrSynchronizable] = false
        return SecItemAdd(add as CFDictionary, nil) == errSecSuccess
    }
}

/// 小组件什么时候重画（时间线上的那几个时候）：现在；「几分钟前更新」该换字的时候（GlanceText.updated 的分档，到一天为止）；
/// 这个工具的账号的用量到了重置时间、额度用完的到了恢复的时候（一天以内的）。数据换了 App 让小组件整个重来（reloadAllTimelines）
enum GlanceTimeline {
    static func dates(_ s: GlanceSnapshot?, tool: String, from now: Date) -> [Date] {
        var out: Set<Date> = [now]
        let end = now.addingTimeInterval(86400)
        func add(_ d: Date?) {
            if let d, d > now, d <= end { out.insert(d) }
        }
        if let s {
            for step in GlanceText.updatedSteps { add(s.taken.addingTimeInterval(step)) }
            for a in s.accounts where a.tool == tool {
                for m in a.meters { add(m.resets) }
                add(a.later?.from)
            }
        }
        return out.sorted()
    }
}

/// 点小组件打开 App 的哪儿（App 的 AppModel.open 认）：一个账号的那一页、总览的某个工具
enum GlanceLink {
    static func account(_ a: GlanceAccount) -> URL {
        url("account", [URLQueryItem(name: "p", value: a.pid), URLQueryItem(name: "a", value: a.account)])
    }

    static func overview(_ tool: String) -> URL {
        url("overview", [URLQueryItem(name: "t", value: tool)])
    }

    private static func url(_ host: String, _ q: [URLQueryItem]) -> URL {
        var c = URLComponents()
        c.scheme = "cca-remote"
        c.host = host
        c.queryItems = q
        return c.url ?? URL(string: "cca-remote://overview")!
    }
}
