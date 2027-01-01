import CcaRemoteKit
import Foundation
import Observation

// 「远程会话」页里的「定时任务」（docs/dev/schedule.md「手机上」；Mac App 的 ScheduleDraft.swift）：几台电脑的合在一起怎么排、加一个和改一个时填的东西、
// 一次运行的详情。请求在 AppModel 里（schedule、saveSchedule、loadScheduleRun……），都是经远程管理请那台电脑上的 cca 做的。Android 的 model/Schedule.kt 照这一份

/// 「远程会话」页看哪一样（Mac App 的 RemoteView；AppModel.remoteMode 记着，默认会话）：可以接入的会话，还是定时任务
enum RemoteMode: String {
    case sessions, schedule
}

/// 一台电脑的定时任务（页上的一组）。同一台电脑经几个 Team 配对时有几份：任务、运行都是那几个，只是各自看得到的账号不一样。合成一组，一个任务、一次运行用看得到
/// 它的账号的那个配对给的那一份；点它的按钮也经那个配对（Row.peer）
struct ScheduleShelf: Identifiable {
    /// 一个配对要到的：me 是那台电脑的编号（HostCost.me，空的认不出），at 是什么时候要到的
    struct Source {
        let peer: Peer
        var me = ""
        /// 那台电脑让这台手机远程管理
        var manageable = true
        var doc: HostSchedule?
        var at = 0.0
    }

    struct Row<Item: Identifiable>: Identifiable where Item.ID == String {
        let peer: Peer
        let item: Item
        var id: String { item.id }
    }

    /// 标题写的、新建任务用的配对：能加任务的在前，再是要到了的、能管理的
    let peer: Peer
    /// 这台电脑的几个配对
    let peers: [Peer]
    let manageable: Bool
    /// 要到了（一份都没要到时下面几样是空的）
    let loaded: Bool
    let canAdd: Bool
    let tasks: [Row<ScheduleTask>]
    let runs: [Row<ScheduleRun>]
    let more: Int
    let presets: [SchedulePreset]

    var id: String { peers.first?.pid ?? peer.pid }

    /// 照一个现成的任务加过几个
    func added(_ p: SchedulePreset) -> Int { tasks.filter { $0.item.preset == p.id }.count }

    /// 照配对的先后一台电脑一组（me 一样的是同一台）
    static func make(_ all: [Source]) -> [ScheduleShelf] {
        var groups: [[Source]] = []
        for s in all {
            if !s.me.isEmpty, let i = groups.firstIndex(where: { $0[0].me == s.me }) { groups[i].append(s) } else { groups.append([s]) }
        }
        return groups.map(one)
    }

    private static func one(_ g: [Source]) -> ScheduleShelf {
        // 有哪些任务、运行照最后要到的那一份：刚在一个配对上删了、加了的，别的配对手里的还是旧的
        let docs = g.compactMap { s in s.doc.map { (peer: s.peer, doc: $0, at: s.at) } }.sorted { $0.at > $1.at }
        let main = g.first { $0.doc?.canAdd == true } ?? g.first { $0.doc != nil } ?? g.first(where: \.manageable) ?? g[0]
        func pick<Item: Identifiable>(_ ids: [Item], _ find: (HostSchedule, String) -> Item?, sees: (Item) -> Bool) -> [Row<Item>] where Item.ID == String {
            ids.compactMap { x in
                let found = docs.compactMap { d in find(d.doc, x.id).map { Row(peer: d.peer, item: $0) } }
                return found.first { sees($0.item) } ?? found.first
            }
        }
        return ScheduleShelf(
            peer: main.peer, peers: g.map(\.peer), manageable: g.contains(where: \.manageable), loaded: !docs.isEmpty,
            canAdd: main.doc?.canAdd == true,
            tasks: pick(docs.first?.doc.tasks ?? [], { $0.task($1) }, sees: { $0.fixed ? $0.account != nil : $0.pick?.hidden != true }),
            runs: pick(docs.first?.doc.runs ?? [], { $0.run($1) }, sees: { !$0.hidden }),
            more: docs.first?.doc.more ?? 0, presets: docs.first?.doc.presets ?? [])
    }
}

/// 一天里的一个时间（时间那一排的一格）：从零点起几分钟
struct ScheduleTime: Identifiable, Equatable {
    let id = UUID()
    var minutes: Int

    init(minutes: Int) { self.minutes = min(max(minutes, 0), 24 * 60 - 1) }

    /// `HH:MM`；看不懂是 nil
    init?(_ text: String) {
        let p = text.split(separator: ":", omittingEmptySubsequences: false).map { Int($0) }
        guard p.count == 2, let h = p[0], let m = p[1], (0..<24).contains(h), (0..<60).contains(m) else { return nil }
        self.init(minutes: h * 60 + m)
    }

    var text: String { String(format: "%02d:%02d", minutes / 60, minutes % 60) }
}

/// 用哪个账号：自动挑、指定一个（账号的编号，LaunchAccount.id），或者电脑上指定的那个这台手机看不到（不改就还是它）
enum ScheduleAccount: Hashable {
    case auto
    case one(String)
    case unseen
}

/// 加一个、改一个时填的东西（Mac App 的同名一个）。发给那台电脑的只写和现成的任务、原来不一样的；话对不对、时间行不行由 cca 查，不行的原因写在弹层里
@MainActor @Observable
final class ScheduleDraft: Identifiable {
    let peer: Peer
    /// 改的是哪一个（加的时候是 nil）
    let original: ScheduleTask?
    /// 从哪个现成的任务来的：加的时候是照着加的那个，改的时候是它原来照着加的那个（换了工具，话跟着换）；自己写的是 nil
    let preset: SchedulePreset?
    var name: String
    /// 要说的话
    var prompt: String
    /// 选着的会话模板；改的时候原来的那个这台手机上没列出来，也没换的是 nil
    private(set) var template: LaunchTemplate?
    /// 在哪个文件夹里做（模板没写文件夹的才有用）；还没选是空的
    var dir: String
    /// 星期几（星期一是 1、星期日是 7）、几周一轮、几点
    var days: Set<Int>
    var weeks: Int
    var times: [ScheduleTime]
    var account: ScheduleAccount {
        didSet { if account != oldValue { forgetPicks() } }
    }
    /// 在单独的 git 分支里做。加的时候关掉才写（不写时文件夹在 git 仓库里就是）
    var branch: Bool
    /// 「看看会用哪个」问到的
    private(set) var picks: SchedulePick?
    var picksLoading = false
    var picksError: String?
    /// 没存成的原因（写在弹层里）
    var error: String?
    /// 正在存（按钮先停用）
    var saving = false

    init(peer: Peer, original: ScheduleTask? = nil, preset: SchedulePreset? = nil) {
        self.peer = peer
        self.original = original
        self.preset = preset
        let when = original?.when ?? preset?.when ?? ScheduleWhen(days: ScheduleWhen.everyDay, times: ["03:00"])
        name = original?.name ?? preset?.name ?? ""
        prompt = original?.prompt ?? ""
        dir = original?.dir ?? ""
        days = Set(when.days)
        weeks = min(max(when.weeks, 1), ScheduleWhen.weeksMax)
        times = when.times.compactMap(ScheduleTime.init)
        account = original.map(Self.account) ?? .auto
        branch = original?.branch ?? true
    }

    private static func account(_ t: ScheduleTask) -> ScheduleAccount {
        t.fixed ? t.account.map { .one($0) } ?? .unseen : .auto
    }

    /// 那个会话用哪个工具；还没选模板是 nil
    var tool: String? { template?.tool ?? original?.tool }
    /// 换了模板（加的时候总是）
    var moved: Bool { original == nil || template.map { $0.id != original?.template } ?? false }
    /// 模板写好了的文件夹；没写是 nil（在 dir 里做）
    var fixedDir: String? { template.flatMap { $0.pick ? nil : Texts.nonEmpty($0.dir) } }
    /// 在哪个文件夹里做；还没选是 nil
    var place: String? { fixedDir ?? Texts.nonEmpty(dir) }

    /// 选会话模板。换了工具：话还是现成的那一句的跟着换成给它的，指定的账号不是这种工具的了
    func choose(_ t: LaunchTemplate) {
        let old = tool
        if template?.id != t.id { forgetPicks() }
        template = t
        if prompt.isEmpty || old.flatMap({ preset?.prompt($0) }) == prompt { prompt = preset?.prompt(t.tool) ?? prompt }
        if let old, old != t.tool { account = .auto }
    }

    /// 那台电脑的授权目录里的（能选的）问到了：选着的不在里面的不算了，只有一个时替人选上。改的时候没换模板的照原来的（可以在授权目录外面）
    func settle(_ dirs: [String]) {
        guard fixedDir == nil else { return }
        let kept = !moved && dir == (original?.dir ?? "")
        if !dir.isEmpty, !kept, !dirs.contains(dir) { dir = "" }
        if dir.isEmpty, dirs.count == 1 { dir = dirs[0] }
    }

    func take(_ p: SchedulePick) {
        picks = p
        picksError = nil
    }

    private func forgetPicks() {
        picks = nil
        picksError = nil
    }

    // 时间那几行

    var canAddTime: Bool { times.count < ScheduleWhen.timesMax }

    /// 再加一个时间：最后一个以后六小时（已经有了的往后挪）
    func addTime() {
        guard canAddTime else { return }
        var m = ((times.last?.minutes ?? 180 - 360) + 360 + 1440) % 1440
        while times.contains(where: { $0.minutes == m }) { m = (m + 30) % 1440 }
        times.append(ScheduleTime(minutes: m))
    }

    func removeTime(_ t: ScheduleTime) {
        guard times.count > 1 else { return }
        times.removeAll { $0.id == t.id }
    }

    /// 给 cca 的样子：几点照先后、不重复；星期几从星期一起
    var when: ScheduleWhen {
        ScheduleWhen(days: days.sorted(), times: Set(times.map(\.minutes)).sorted().map { ScheduleTime(minutes: $0).text }, weeks: weeks)
    }

    private var cleanName: String { name.trimmingCharacters(in: .whitespacesAndNewlines) }
    private var cleanPrompt: String { prompt.trimmingCharacters(in: .whitespacesAndNewlines) }

    /// 还差什么才能存；都填好了是 nil
    var lacks: String? {
        Texts.scheduleLacks(name: cleanName, prompt: cleanPrompt, template: template != nil || original != nil, place: place != nil, days: !days.isEmpty)
    }

    /// 写过字、改过的：弹层不让一拉就关掉（「取消」照样关得掉）
    var typed: Bool {
        cleanName != (original?.name ?? preset?.name ?? "") || cleanPrompt != (original?.prompt ?? tool.flatMap { preset?.prompt($0) } ?? "")
    }

    /// 请那台电脑加、改的那几项；改的时候什么都没动是空的
    var change: ScheduleChange {
        var c = ScheduleChange()
        let w = when
        if moved { c.template = template?.id }
        if let t = original {
            if cleanName != t.name { c.name = cleanName }
            if cleanPrompt != t.prompt { c.prompt = cleanPrompt }
            if fixedDir == nil, moved || dir != (t.dir ?? "") { c.dir = dir }
            if w != t.when { c.when = w }
            if account != Self.account(t) { c.account = accountTag }
            if branch != t.branch { c.branch = branch }
            return c
        }
        c.preset = preset?.id
        if cleanName != preset?.name { c.name = cleanName }
        if preset == nil || cleanPrompt != tool.flatMap({ preset?.prompt($0) }) { c.prompt = cleanPrompt }
        if fixedDir == nil { c.dir = dir }
        if w != preset?.when { c.when = w }
        if case .one = account { c.account = accountTag }
        if !branch { c.branch = false }
        return c
    }

    /// 空的是自动挑
    private var accountTag: String? {
        switch account {
        case .auto: return ""
        case .one(let id): return id
        case .unseen: return nil
        }
    }
}

/// 一次运行的「详情」那一页：列表里的那一份（说的话最多 400 个字）先显示着，全文再要一次；开着的时候记录变了跟着换。看不到账号的那几次电脑不给全文，不要
@MainActor @Observable
final class ScheduleRunPage: Identifiable {
    /// 电脑上的 cca 要先问的（不要这些改动了）：它问的几句原样问，同意了带上同意再请一次
    struct Ask: Identifiable {
        let id = UUID()
        let title: String
        let question: String
        let detail: String
    }

    let peer: Peer
    private(set) var run: ScheduleRun
    var loading = false
    /// 要着的时候记录又变了：要完再要一次
    var again = false
    var error: String?
    var ask: Ask?

    init(peer: Peer, run: ScheduleRun) {
        self.peer = peer
        self.run = run
    }

    func take(_ r: ScheduleRun) {
        run = r
        error = nil
    }
}
