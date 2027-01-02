import Foundation

// 远程会话（PROTOCOL 9）：命令的样子、列表的解码、只显示的页面（配对码）、「远程会话」一页什么时候查、
// 界面里的终端（起进程、字节进出、大小、断开、结束）、真的伪终端。

/// 假的终端句柄：记下写了什么、改过的大小、断开了几次；测试自己喂输出、报退出。
final class FakeTerminal: TerminalHandle, @unchecked Sendable {
    let arguments: [String]
    let cols: Int
    let rows: Int
    private let onEvent: @Sendable (PtyEvent) -> Void
    private let lock = NSLock()
    private var _written = Data()
    private var _sizes: [[Int]] = []
    private var _closed = 0
    private var _raw = true

    init(arguments: [String], cols: Int, rows: Int, onEvent: @escaping @Sendable (PtyEvent) -> Void) {
        self.arguments = arguments
        self.cols = cols
        self.rows = rows
        self.onEvent = onEvent
    }

    var written: Data { lock.withLock { _written } }
    var sizes: [[Int]] { lock.withLock { _sizes } }
    var closed: Int { lock.withLock { _closed } }
    /// 接入端开了原始模式没有（`inputIsRaw`）：测试自己改
    var raw: Bool {
        get { lock.withLock { _raw } }
        set { lock.withLock { _raw = newValue } }
    }
    var inputIsRaw: Bool { raw }

    func write(_ data: Data) { lock.withLock { _written.append(data) } }
    func resize(cols: Int, rows: Int) { lock.withLock { _sizes.append([cols, rows]) } }
    func close() { lock.withLock { _closed += 1 } }
    func emit(_ e: PtyEvent) { onEvent(e) }
}

/// 伪终端上读到的东西（线程安全）。
private final class PtyLog: @unchecked Sendable {
    private let lock = NSLock()
    private var _text = ""
    private var _exit: Int32?
    var text: String { lock.withLock { _text } }
    var exit: Int32? { lock.withLock { _exit } }
    func add(_ e: PtyEvent) {
        lock.withLock {
            switch e {
            case .output(let d): _text += String(decoding: d, as: UTF8.self)
            case .exited(let c): _exit = c
            }
        }
    }
}

private final class RemoteSwitch: @unchecked Sendable {
    private let lock = NSLock()
    private var _failing = false
    var failing: Bool {
        get { lock.withLock { _failing } }
        set { lock.withLock { _failing = newValue } }
    }
}

func remoteProtocolTests() {
    section("远程会话：命令和文档")
    let auto = CcaCommand.remoteList(local: false, auto: true)
    check("命令：cca remote list --json；定时刷新低优先级，点「刷新」的不降", auto.arguments == ["remote", "list", "--json"] && auto.isBackground
          && !CcaCommand.remoteList(local: false, auto: false).isBackground && !auto.runsToCompletion && auto.tool == nil && auto.key == nil)
    check("只要这台 Mac 上的", CcaCommand.remoteList(local: true, auto: false).arguments == ["remote", "list", "--local", "--json"])
    check("开关", CcaCommand.remoteSwitch(on: true).arguments == ["remote", "on"] && CcaCommand.remoteSwitch(on: false).arguments == ["remote", "off"])
    check("另外两个开关：普通屏幕、局域网直连（和改配对表的排队）",
          CcaCommand.remoteSetting(.inline, on: true).arguments == ["remote", "inline", "on"]
          && CcaCommand.remoteSetting(.lan, on: false).arguments == ["remote", "lan", "off"]
          && CcaCommand.remoteSetting(.lan, on: true).gate == CcaCommand.remoteSwitch(on: true).gate)
    let pid = String(repeating: "b1", count: 16)
    check("改对方能做什么、取消配对：按配对的 id", CcaCommand.remoteAllow(peer: pid, access: .view).arguments == ["remote", "allow", pid, "view"]
          && CcaCommand.remoteUnpair(peer: pid).arguments == ["remote", "unpair", pid])
    check("改配对表的几条一个接一个", CcaCommand.remoteAllow(peer: pid, access: .none).gate == CcaCommand.remoteUnpair(peer: pid).gate
          && CcaCommand.remoteSwitch(on: true).gate != nil)
    check("配对是提问会话（App 里问完）", Handoff.remotePair.arguments == ["remote", "pair"] && Handoff.remoteJoin.arguments == ["remote", "join"]
          && Handoff.remotePair.inApp && Handoff.remoteJoin.inApp && !Handoff.remotePair.needsForms)
    check("结果码认识", ResultCode.remotePaired.isKnown && ResultCode.remoteUpdated.isKnown && ConsentItem.remotePair.isKnown)
    let sid = String(repeating: "3a", count: 16)
    check("结束会话：按会话的 id，和改配对表的几条一个接一个；同意项认识", CcaCommand.remoteEnd(session: sid).arguments == ["remote", "end", sid]
          && CcaCommand.remoteEnd(session: sid).gate == CcaCommand.remoteUnpair(peer: pid).gate && !CcaCommand.remoteEnd(session: sid).runsToCompletion
          && CcaCommand.remoteEnd(session: sid).tool == nil && ConsentItem.remoteEnd.isKnown && ConsentItem.remoteEnd.rawValue == "remote_end")
    check("hello 的 remote_end；旧版 cca 没有", (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1,"remote_end":1}"#.utf8)))?.remoteEnd == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1}"#.utf8)))?.remoteEnd == nil)
    check("hello 的 remote", (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1}"#.utf8)))?.remote == 1)
    check("改名：按会话的 id 和别名（空的是去掉），和改配对表的几条一个接一个",
          CcaCommand.remoteRename(session: sid, alias: "修 bug").arguments == ["remote", "rename", sid, "修 bug"]
          && CcaCommand.remoteRename(session: sid, alias: "").arguments == ["remote", "rename", sid, ""]
          && CcaCommand.remoteRename(session: sid, alias: "x").gate == CcaCommand.remoteUnpair(peer: pid).gate
          && CcaCommand.remoteRename(session: sid, alias: "x").tool == nil && !CcaCommand.remoteRename(session: sid, alias: "x").runsToCompletion)
    check("hello 的 remote_rename、remote_image（改名、终端里贴图片）；3.9.4 及更早的 cca 没有",
          (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1,"remote_rename":1,"remote_image":1}"#.utf8))).map { $0.remoteRename == 1 && $0.remoteImage == 1 } == true
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1}"#.utf8))).map { $0.remoteRename == nil && $0.remoteImage == nil } == true)
    let rr = CcaCommand.remoteReview(session: sid, send: true, ids: [3, 5])
    check("定评审的意见交不交（cca remote review <会话的 id> pass|decline <编号…>，4.1.6 起）：没有编号的是全部；自己一个闸门（不排在改配对表的后面）、等得比 cca 等评审的 15 秒长，和工具无关",
          rr.arguments == ["remote", "review", sid, "pass", "3", "5"]
          && CcaCommand.remoteReview(session: sid, send: false, ids: []).arguments == ["remote", "review", sid, "decline"]
          && rr.gate == "remote-review" && rr.gate != CcaCommand.remoteUnpair(peer: pid).gate && rr.timeout >= 30 && rr.timeout <= 60
          && rr.tool == nil && rr.key == nil && !rr.runsToCompletion && !rr.isBackground)
    let rn = CcaCommand.remoteReviewNew(session: sid)
    check("评审从头开始（cca remote review <会话的 id> new，4.1.6 起）：和定交不交同一个闸门、一样等，和工具无关",
          rn.arguments == ["remote", "review", sid, "new"] && rn.gate == rr.gate && rn.timeout == rr.timeout
          && rn.tool == nil && rn.key == nil && !rn.runsToCompletion && !rn.isBackground)
    check("hello 的 remote_review（远程会话里定评审的意见）、reviewers（三种工具的会话各请谁评审）：4.1.6 起，旧版 cca 没有",
          (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1,"remote_review":1,"reviewers":1}"#.utf8))).map { $0.remoteReview == 1 && $0.reviewers == 1 } == true
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1}"#.utf8))).map { $0.remoteReview == nil && $0.reviewers == nil } == true)
    check("hello 的 review_launch（启动时打开了的会话才评审）：4.1.28 起，旧版 cca 没有",
          (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"reviewers":1,"review_launch":1}"#.utf8)))?.reviewLaunch == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"reviewers":1}"#.utf8))).map { $0.reviewLaunch == nil } == true)
    check("hello 的 remote_fill（全屏时照这个终端排）；3.9.2 及更早的 cca 没有",
          (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1,"remote_fill":1}"#.utf8)))?.remoteFill == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1}"#.utf8)))?.remoteFill == nil)
    check("旧版 cca 的 hello 没有 remote", (try? DocumentDecoder.decode(HelloDoc.self, from: Data(tinyHello.utf8)))?.remote == nil)

    guard let d = fixture("remote_list.json"), let doc = try? DocumentDecoder.decode(RemoteDoc.self, from: d) else {
        check("夹具 remote_list.json", false)
        return
    }
    check("列表：开关、中转、会话、配对过的机器", doc.enabled && doc.relayAvailable && doc.sessions.count == 7 && doc.peers.count == 4 && doc.errors.isEmpty)
    let local = doc.sessions.first { $0.isLocal }, far = doc.sessions.filter { !$0.isLocal && $0.shared == nil }
    check("这台 Mac 上的会话：知道启动它的终端还开着", local?.localTerminal == true && local?.peer == nil && local?.access == .control && local?.attachable == true)
    check("配对过的机器上的：哪个配对的、机器名、只让看的、不在线的",
          far.count == 3 && far.allSatisfy { $0.peer != nil && $0.machine != nil && $0.localTerminal == nil }
          && far.contains { $0.access == .view && $0.tool == .codex } && far.contains { $0.state == .offline && !$0.attachable })
    check("会话的 peer 都是配对过的机器；别人共享过来的是共享的编号，不在配对里", far.allSatisfy { s in doc.peers.contains { $0.id == s.peer } }
          && doc.sessions.filter { $0.shared != nil }.allSatisfy { s in s.peer == s.shared?.id && !doc.peers.contains { $0.id == s.peer } })
    check("配对过的机器：它能做什么、谁显示的配对码、对方取消了的", doc.peers.map(\.incoming) == [.none, .control, .control, .view]
          && doc.peers.map(\.shown) == [false, true, true, true] && doc.peers.last?.state == .gone)
    check("配对过的机器里有一台是手机上的网页端", doc.peers.map(\.web) == [false, false, true, false] && doc.peers[2].name == "我的 iPhone")
    let lab = "0123456789abcdef0123456789abcdef", study = "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"
    check("用得了的中转服务器（各个 Team 的）、配对记在哪个 Team 的服务器上", doc.relayHubs.map(\.id) == [lab, study]
          && doc.relayHubs.map(\.name) == ["「研发组」的服务器", "「书房组」的服务器"]
          && doc.peers.map(\.team) == [study, lab, lab, study])
    check("在哪台服务器上配对写进命令里；只用得了一台时不写",
          Handoff.remotePair.on(doc.relayHubs[0]).arguments == ["remote", "pair", "--team", lab]
          && Handoff.remotePairWeb.on(doc.relayHubs[1]).arguments == ["remote", "pair", "--web", "--team", study]
          && Handoff.remotePair.on(nil) == Handoff.remotePair && Handoff.remotePair.on(doc.relayHubs[0]).inApp)
    let old = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(#"{"version":1,"kind":"remote","relay":{"available":true,"message":null},"sessions":[],"peers":[{"id":"aa"}]}"#.utf8))
    check("旧版 cca 没有这两项：不用选服务器，配对不标是哪个 Team 的", old?.relayHubs.isEmpty == true && old?.peers.first?.team == nil)
    check("这台 Mac 的另外两个开关（inline、lan，4.0.2 起）照给；旧版 cca 没有时是 nil（不显示）",
          doc.inline == false && doc.lan == true && old?.inline == nil && old?.lan == nil)
    // 3.6.0 以前的 cca：还列维护者的那台中转服务器（team 是 null）、经它配的配对（team 是 null）
    let before = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(#"""
        {"version":1,"kind":"remote","relay":{"available":true,"message":null,"hubs":[{"team":"\#(lab)","name":"「研发组」的服务器"},{"team":null,"name":"维护者的服务器"}]},
         "sessions":[],"peers":[{"id":"aa","team":null},{"id":"bb","team":"\#(lab)"}]}
        """#.utf8))
    check("3.6.0 以前的 cca：维护者的那台中转服务器去掉（不在它上面配对、不写 --maintainer）；经它配的配对照样列出来，不标是哪个 Team 的",
          before?.relayHubs.map(\.id) == [lab] && before?.relayHubs.map(\.arguments) == [["--team", lab]] && before?.peers.map(\.team) == [nil, lab])
    check("按 id 找会话", doc.session(far[0].id)?.machine == "office-linux" && doc.session("nope") == nil)
    check("会话的内容简介（topic，新加的）：有的照给，null、没有这一项的是 nil",
          local?.topic == "修复登录超时" && far[0].topic == "看部署脚本为什么失败" && far.dropFirst().allSatisfy { $0.topic == nil })
    let odd = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(#"{"version":1,"kind":"remote","sessions":[{"id":"aa","topic":"  "},{"id":"bb","topic":"a\tb\#("\u{202e}")c"},{"id":"cc","topic":7}],"peers":[]}"#.utf8))
    check("内容简介：空白的当没有，控制字符、看不见的排版字符去掉，类型不对的当没有",
          odd?.sessions.map(\.topic) == [nil, "abc", nil], String(describing: odd?.sessions.map(\.topic)))
    check("别名（alias）、能不能改名、贴图片（can_rename、can_image，新加的）：没起别名的是 nil；旧版 cca 没有这几项的是 nil、false",
          local?.alias == nil && local?.canRename == true && local?.canImage == true
          && far.first { $0.state == .offline }?.alias == "读书笔记"
          && far.first { $0.access == .view }.map { $0.alias == nil && !$0.canRename && !$0.canImage } == true)
    let aliased = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(#"{"version":1,"kind":"remote","sessions":[{"id":"aa","alias":" a\tb ","can_rename":true,"can_image":true,"access":"view"},{"id":"bb","alias":"","access":"control","can_rename":true,"can_image":"yes"}],"peers":[]}"#.utf8))
    check("别名：空白的当没有、去掉控制字符；只看的会话改不了名、贴不了图片（cca 本来就不给 true），类型不对的当 false",
          aliased?.sessions.map(\.alias) == ["ab", nil] && aliased?.sessions.map(\.canRename) == [false, true]
          && aliased?.sessions.map(\.canImage) == [false, false], String(describing: aliased?.sessions.map(\.alias)))
    let endable = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(#"{"version":1,"kind":"remote","sessions":[{"id":"aa","access":"view","can_end":true},{"id":"bb","access":"control"},{"id":"cc","access":"control","can_end":"yes"},{"id":"dd","access":"control","can_end":true}],"peers":[]}"#.utf8))
    check("结束得了（can_end，新加的）：这台 Mac 上的、别的机器上能操作的照给；只看的结束不了（cca 本来就不给 true），旧版 cca 没有这一项、类型不对的当 false",
          local?.canEnd == true && far.first { $0.access == .control && $0.attachable }?.canEnd == true && far.first { $0.access == .view }?.canEnd == false
          && endable?.sessions.map(\.canEnd) == [false, false, false, true], String(describing: endable?.sessions.map(\.canEnd)))
    check("别的机器上的会话：名字以这台 Mac 为准，那台机器说的另给", far[0].name == "工作" && far[0].hostName == "主力"
          && doc.sessions.filter(\.isLocal).allSatisfy { $0.hostName == nil })
    let waiting = doc.sessions.first { $0.review?.pending == true }
    check("评审等着定的意见（review，4.1.6 起）：这台 Mac 能操作的 Codex、Antigravity 的会话才有；交给谁、几条、列出来的几条（编号可能一样）、谁在评；null、没有这一项的是 nil",
          doc.sessions.filter { $0.review?.pending == true }.map(\.short) == ["4b4b4b4b"] && waiting?.tool == .codex && waiting?.access == .control
          && waiting?.review.map { $0.to == "ChatGPT" && $0.count == 3 && $0.items.map(\.id) == [4, 4] && $0.ids == [4] && $0.by == "Claude"
              && $0.firstText == "api/retry.rs:42 重试没有上限：接口一直超时时会一直重试下去" } == true)
    let idle = doc.sessions.first { $0.short == "5c5c5c5c" }?.review
    check("开着评审、没有等着定的（n 是 0，说了谁在评：三种工具的会话都可能有）：照读，没有那一排（pending 是 false）",
          idle.map { $0.to == "Claude" && $0.count == 0 && $0.items.isEmpty && $0.ids.isEmpty && $0.by == "ChatGPT" && !$0.pending } == true
          && doc.sessions.filter { $0.review != nil }.count == 2, String(describing: idle))
    check("那一排的字（和手机上的一字不差）：几条、交给谁，两个按钮；鼠标指着看列出来的几条，没列出来的说还有几条",
          waiting?.review.map { Texts.reviewWaiting($0.count, to: $0.to) } == "评审有 3 条意见等着定交不交给 ChatGPT"
          && Texts.reviewPass("Gemini") == "交给 Gemini" && Texts.reviewDecline == "不交"
          && waiting?.review.map(Texts.reviewWaitingHelp) == "api/retry.rs:42 重试没有上限：接口一直超时时会一直重试下去\napi/retry.rs:57 退避的时间没加抖动，几个请求会同时重试\n还有 1 条")
    let rv = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(#"""
        {"version":1,"kind":"remote","sessions":[
          {"id":"aa","access":"control","review":{"to":"Gemini","n":7,"items":[{"id":2,"text":"a\tb"},{"id":-1,"text":"x"},{"text":"没有编号"},{"id":3,"text":7},{"id":4,"text":"4"},{"id":5,"text":"5"},{"id":6,"text":"6"}]}},
          {"id":"bb","access":"view","review":{"to":"ChatGPT","n":1,"items":[{"id":1,"text":"只看的"}]}},
          {"id":"cc","access":"control","review":{"to":"","n":1,"items":[{"id":1,"text":"没说交给谁"}]}},
          {"id":"dd","access":"control","review":{"to":"ChatGPT","n":0,"items":[]}},
          {"id":"ee","access":"control","review":{"to":"ChatGPT","n":"几条","items":"x"}},
          {"id":"ff","access":"control","review":{"to":"ChatGPT","n":1}},
          {"id":"gg","access":"control","review":"x"},
          {"id":"hh","access":"control","review":{"to":"ChatGPT","n":2000,"items":[{"id":1,"text":"\#(String(repeating: "长", count: 150))"}]}},
          {"id":"ii","access":"control","review":{"to":"Claude","n":0,"items":[],"by":"Gemini"}},
          {"id":"jj","access":"control","review":{"to":"Claude","n":0,"items":[],"by":""}},
          {"id":"kk","access":"control","review":{"to":"Claude","by":"\#(String(repeating: "评", count: 30))\t"}},
          {"id":"ll","access":"control","review":{"to":"Claude","n":0,"by":7}}
        ],"peers":[]}
        """#.utf8))
    let rs = rv?.sessions.map(\.review) ?? [], aa = rs.first ?? nil
    check("review 宽容地读：编号不对的那一条不要，字不对的当空的，最多 4 条、每条最多 100 个字、去掉控制字符；只看的会话没有（定不了）；没说交给谁、一条都不等、不是对象的当没有；n 不比列出来的少、最多 999",
          rs.map { $0?.count } == [7, nil, nil, nil, nil, 1, nil, 999, 0, nil, 0, nil] && aa?.items.map(\.id) == [2, 3, 4, 5]
          && aa?.items.map(\.text) == ["ab", "", "4", "5"] && aa?.firstText == "ab" && aa?.ids == [2, 3, 4, 5]
          && rs[5]?.items.isEmpty == true && rs[5]?.ids == [] && rs[5]?.firstText == nil && rs[7]?.items.first?.text.count == 100,
          String(describing: rs.map { $0?.count }))
    check("鼠标指着的：字是空的那几条不列；一条字都没有时是空的（不显示）", aa.map(Texts.reviewWaitingHelp) == "ab\n4\n5\n还有 4 条"
          && rs[5].map(Texts.reviewWaitingHelp) == "")
    check("谁在评（by）：一条都不等、说了谁在评的照读（没有 n 的当 0），空的、不是字的当没说；最多 16 个字、去掉控制字符",
          rs[8]?.by == "Gemini" && rs[8]?.pending == false && rs[10].map { $0.by?.count == 16 && $0.by?.hasPrefix("评评") == true && $0.by?.contains("\t") == false } == true
          && aa?.by == nil && aa?.pending == true, String(describing: rs.map { $0?.by }))

    let problem = #"{"version":1,"kind":"remote","generated_epoch":1,"enabled":false,"relay":{"available":false,"message":"先加入或者新建一个 Team：远程会话经 Team 的服务器中转"},"sessions":[{"id":"aa","where":"zz_new","state":"zz","access":"zz"},{"short":"没有 id"}],"peers":[{"id":"bb","incoming":"zz"}],"errors":[{"code":"relay_off","message":"先加入或者新建一个 Team：远程会话经 Team 的服务器中转"},{"code":"zz_new","message":"别的"}]}"#
    let pd = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(problem.utf8))
    check("用不了中转：原因照给；没有 id 的行丢掉，不认识的值留着", pd?.relayAvailable == false && pd?.relayMessage == "先加入或者新建一个 Team：远程会话经 Team 的服务器中转"
          && pd?.sessions.count == 1 && pd?.sessions.first?.short == "aa" && pd?.sessions.first?.attachable == false
          && pd?.peers.first?.incoming.isKnown == false && pd?.errors.map(\.code.isKnown) == [true, false])

    // 文字
    let s = far.first { $0.viewers == 1 }!
    check("会话的名字和第二行", Texts.remoteTitle(s) == "Claude Code · 工作"
          && Texts.remoteDetail(s, now: (s.sinceEpoch ?? 0) + 7980) == "~/srv/api · 已运行 2 小时 13 分 · 另有 1 处接入", Texts.remoteDetail(s, now: (s.sinceEpoch ?? 0) + 7980))
    check("这台 Mac 上的会话说启动它的终端还在不在", Texts.remoteDetail(local!, now: (local!.sinceEpoch ?? 0) + 60).hasSuffix("启动它的终端仍开着"))
    check("这台 Mac 上的会话这次花了多少（usd，新加的）：接在已运行后面；别的机器上的没有", local?.usd == 1.25 && far.allSatisfy { $0.usd == nil }
          && Texts.remoteDetail(local!, now: (local!.sinceEpoch ?? 0) + 60, usd: local?.usd).hasSuffix(" · 本次 $1.25 · 启动它的终端仍开着"))
    check("接不上的说原因", Texts.remoteStateNote(far.first { $0.state == .offline }!) == "那台机器离线" && Texts.remoteStateNote(s) == nil)
    check("终端结束后的那句话：这边断开的、会话结束的、没接上的",
          Texts.remoteEnded(code: 0, closedByUser: true, listed: true) == "已断开，会话仍在运行"
          && Texts.remoteEnded(code: 0, closedByUser: false, listed: false) == "会话已结束"
          && Texts.remoteEnded(code: 3, closedByUser: false, listed: false) == "会话已结束（退出码 3）"
          && Texts.remoteEnded(code: 0, closedByUser: false, listed: true) == "已断开，会话仍在运行"
          && Texts.remoteEnded(code: 66, closedByUser: false, listed: true) == "无法经服务器连接那台机器"
          && Texts.remoteEnded(code: 65, closedByUser: false, listed: false).hasPrefix("找不到这个会话")
          && Texts.remoteEnded(code: 68, closedByUser: false, listed: true).hasPrefix("连接已断开"))

    check("终端的标题（对方写的）显示之前过滤：控制字符、改文字方向的、零宽的去掉，换行当空格，截短",
          Texts.plainLine("a\u{1b}[31mb\r\nc\u{202e}d\u{200b}e\u{2028}f\u{e0041}g\u{feff}", max: 50) == "a[31mbcde fg"
          && Texts.plainLine("  ✳ 写测试 — 工作  ", max: 50) == "✳ 写测试 — 工作" && Texts.plainLine(String(repeating: "长", count: 300), max: 120).count == 120)
    let bare = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(#"{"version":1,"kind":"remote","sessions":[{"id":"aa"}],"peers":[{"id":"bb"}]}"#.utf8))
    check("缺的字段往保守的方向取：不算接得上、只看；配对的不让接入、状态不知道", bare?.sessions.first?.attachable == false && bare?.sessions.first?.access == .view
          && bare?.peers.first?.incoming == RemoteAccess.none && bare?.peers.first?.state == .unknown && bare?.enabled == false && bare?.relayAvailable == false)

    // 只显示的页面（配对码）：没有要回答的
    let page = #"{"v":1,"ev":"ask","seq":2,"q":"remote.pair","title":"和另一台机器配对","message":"M","fields":[{"id":"code","kind":"code","label":"配对码","value":"7K2M-9QXD-4HTP-W3NB","hint":"正在等"}]}"#
    let ask = EventLog.parseLine(Data(page.utf8))?.ask
    check("配对码那一页：能显示、没有要回答的", ask?.isDisplayable == true && ask?.displayOnly == true && ask?.fields.first?.value == "7K2M-9QXD-4HTP-W3NB")
    let mixed = AskEvent(seq: 1, q: "x", title: "", message: "", fields: [PromptField(id: "c", kind: .code), PromptField(id: "next", kind: .choice,
                                                                                                                      options: [PromptOption(value: "1", label: "a")])])
    check("带着选择题的代码页还是要回答的", !mixed.displayOnly && !AskEvent(seq: 1, q: "x", title: "", message: "", fields: []).displayOnly)

    // 和手机配对（cca remote pair --web）：一页里是手机上打开的地址（画成二维码）和配对码，都不用回答
    let webPage = #"{"v":1,"ev":"ask","seq":2,"q":"remote.pair_web","title":"和手机配对","message":"M","fields":[{"id":"url","kind":"qr","label":"手机上打开","value":"https://relay.example.com:18445/"},{"id":"code","kind":"code","label":"配对码","value":"7K2M-9QXD-4HTP-W3NB"}]}"#
    let webAsk = EventLog.parseLine(Data(webPage.utf8))?.ask
    check("和手机配对那一页：二维码的字段认识、能显示、没有要回答的", PromptKind.qr.isKnown && webAsk?.isDisplayable == true && webAsk?.displayOnly == true
          && webAsk?.fields.map(\.kind) == [.qr, .code] && webAsk?.fields.first?.value == "https://relay.example.com:18445/")
    check("和手机配对是提问会话，参数带 --web", Handoff.remotePairWeb.arguments == ["remote", "pair", "--web"] && Handoff.remotePairWeb.inApp
          && !Handoff.remotePairWeb.needsForms)
    check("hello 的 remote_web；旧版 cca 没有", (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1,"remote_web":1}"#
        .utf8)))?.remoteWeb == 1
          && (try? DocumentDecoder.decode(HelloDoc.self, from: Data(#"{"version":1,"kind":"hello","api":1,"remote":1}"#.utf8)))?.remoteWeb == nil)
    let withPhone = try? DocumentDecoder.decode(RemoteDoc.self, from: Data(
        #"{"version":1,"kind":"remote","sessions":[],"peers":[{"id":"aa","name":"我的 iPhone","shown":true,"web":true},{"id":"bb","name":"box","shown":true}]}"#.utf8))
    check("配对的是手机（iPhone 上的 cca App 扫的二维码）：记着（旧版 cca 没有这个字段：不算）；那一行说是用手机扫码配的",
          withPhone?.peers.map(\.web) == [true, false]
          && Texts.remotePeerDetail(withPhone!.peers[0], now: 0).contains("用手机扫码")
          && Texts.remotePeerDetail(withPhone!.peers[1], now: 0).contains("配对码是这台 Mac 显示的"))
}

@MainActor func remoteFlowTests() async {
    section("远程会话：配对码那一页")
    let s = ScriptedSession()
    var ends: [FlowModel.End] = []
    let f = FlowModel(handoff: .remotePair, session: s) { _, e in ends.append(e) }
    s.feed(.ask(AskEvent(seq: 1, q: "consent.remote_pair", title: "和另一台机器配对", message: "",
                         fields: [PromptField(id: "v", kind: .confirm, label: "显示配对码吗？", defaultValue: "y")])))
    _ = await waitUntil { if case .asking = f.phase { return true }; return false }
    f.confirm(true)
    check("先问要不要显示配对码", s.answers == [["1 v y"]])
    s.feed(.ask(AskEvent(seq: 2, q: "remote.pair", title: "和另一台机器配对", message: "在另一台机器上输入",
                         fields: [PromptField(id: "code", kind: .code, label: "配对码", value: "7K2M-9QXD-4HTP-W3NB")])))
    _ = await waitUntil { if case .asking(let e) = f.phase { return e.seq == 2 }; return false }
    check("配对码那一页不能提交", !f.canSubmit)
    f.submit()
    check("点了也不交答案（cca 对不上字段会停下），页面还在", s.answers.count == 1 && { if case .asking(let e) = f.phase { return e.seq == 2 }; return false }())
    s.feed(.result(ResultEvent(code: .remotePaired, route: nil, node: nil, port: nil, message: "已经和「home-mini」配对", tool: .claude, key: nil)))
    s.finish(0)
    _ = await waitUntil { !ends.isEmpty }
    check("对方输入了：cca 自己收场，带结果", ends.first == .success(ResultEvent(code: .remotePaired, route: nil, node: nil, port: nil,
                                                                              message: "已经和「home-mini」配对", tool: .claude, key: nil)))

    let s2 = ScriptedSession()
    var ends2: [FlowModel.End] = []
    let f2 = FlowModel(handoff: .remotePair, session: s2) { _, e in ends2.append(e) }
    s2.feed(.ask(AskEvent(seq: 1, q: "remote.pair", title: "", message: "", fields: [PromptField(id: "code", kind: .code, value: "X")])))
    _ = await waitUntil { if case .asking = f2.phase { return true }; return false }
    f2.cancel()
    check("不想配了：取消关掉答案管道（cca 把后台的配对停掉）", s2.closed == 1 && ends2 == [.cancelled])
}

@MainActor func remoteModelTests() async {
    section("远程会话：页面和终端")
    guard let helloData = fixture("hello.json"), let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let list = fixture("remote_list.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具", false)
        return
    }
    let hello = String(decoding: helloData, as: UTF8.self)

    // 旧版 cca：没有这一页
    do {
        let old = hello.replacingOccurrences(of: #""remote": 1,"#, with: "")
        let t = ScriptedTransport { request, _ in
            if request.arguments == ["_gui", "hello"] { return response(0, stdout: old) }
            if request.arguments == ["_gui", "state"] { return response(0, stdout: state) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.start()
        m.setMainVisible(true)
        m.selection = .remoteSessions
        m.refreshRemote(manual: true)
        m.setRemoteEnabled(true)
        m.pairRemote(show: true)
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("旧版 cca（hello 没有 remote）：没有这一页，不查、不调命令", !m.remoteAvailable && m.selection == .office && !m.scheduler.remotePollingRunning
              && !t.requests.contains { $0.arguments.first == "remote" } && t.started.isEmpty && m.flow == nil)
        m.shutdown()
    }

    // 有这一页、还不能结束会话的 cca（3.5.2-beta.2）：不给「结束」，也不调那条命令
    do {
        let old = hello.replacingOccurrences(of: #""remote_end": 1,"#, with: "")
        let t = ScriptedTransport { request, _ in
            if request.arguments == ["_gui", "hello"] { return response(0, stdout: old) }
            if request.arguments == ["_gui", "state"] { return response(0, stdout: state) }
            if request.arguments.prefix(2) == ["remote", "list"] { return response(0, stdout: list) }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
        let m = makeModel(t)
        await m.start()
        m.refreshRemote(manual: true)
        let got = await waitUntil { m.remote.doc != nil }
        if let near = m.remote.doc?.sessions.first(where: { $0.isLocal }) { m.endRemote(near) }
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("hello 没有 remote_end：有这一页，不能结束会话", got && m.remoteAvailable && !m.remoteEndAvailable
              && !t.requests.contains { $0.arguments.prefix(2) == ["remote", "end"] })
        m.shutdown()
    }

    let sw = RemoteSwitch()
    let t = ScriptedTransport { request, _ in
        if request.arguments == ["_gui", "hello"] { return response(0, stdout: hello) }
        if request.arguments == ["_gui", "state"] { return response(0, stdout: state) }
        if request.arguments.prefix(2) == ["remote", "list"] {
            if sw.failing { return response(1, stderr: "读不了会话目录\n") }
            return response(0, stdout: list)
        }
        if request.arguments.first == "remote" {
            return response(0, [.result(ResultEvent(code: .remoteUpdated, route: nil, node: nil, port: nil, message: "「office-linux」只能看这台机器上的会话"))])
        }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    let log = HookLog()
    let scheduler = Scheduler()
    scheduler.remoteInterval = 3600
    let m = makeModel(t, log: log, scheduler: scheduler)
    await m.start()
    // 模板（远程启动，RemoteLaunchTests）跟着这一页查：这里只看列表和改配对表的几条
    func asked() -> [[String]] { t.requests.map(\.arguments).filter { $0.first == "remote" && $0.dropFirst().first != "template" } }
    check("cca 有远程会话", m.remoteAvailable)
    check("看不见的时候不查", !m.scheduler.remotePollingRunning && asked().isEmpty)
    m.setMainVisible(true)
    m.selection = .remoteSessions
    check("打开这一页：马上查一次，之后定时查", m.scheduler.remotePollingRunning)
    check("查到了", await waitUntil { m.remote.doc?.sessions.count == 7 }, "\(asked())")
    check("问的是 cca remote list --json", asked().first == ["remote", "list", "--json"] && m.remote.error == nil && m.remote.fetchedEpoch == 1794042000)

    sw.failing = true
    m.refreshRemote(manual: true)
    check("查不成：上次查到的照样显示，旁边说原因", await waitUntil { m.remote.error != nil && !m.remoteLoading } && m.remote.doc?.sessions.count == 7,
          m.remote.error ?? "nil")
    sw.failing = false
    m.refreshRemote(manual: true)
    check("又查成了：原因去掉", await waitUntil { m.remote.error == nil && !m.remoteLoading })

    // 改对方能做什么：做完说一句、再查一次
    let peer = m.remote.doc!.peers[1]
    let n = asked().count
    m.setRemoteAccess(peer, peer.incoming)
    check("没变的不调命令", asked().count == n && !m.remoteBusy)
    m.setRemoteAccess(peer, .view)
    check("改成只看：cca remote allow <配对的 id> view，做完再查一次",
          await waitUntil { asked().count >= n + 2 && !m.remoteBusy } && asked()[n] == ["remote", "allow", peer.id, "view"]
          && asked().last == ["remote", "list", "--json"], "\(asked().suffix(3))")
    check("显示 cca 说的那句话", m.toast?.text.contains("只能看这台机器上的会话") == true, "\(String(describing: m.toast))")
    m.unpairRemote(peer)
    check("取消配对", await waitUntil { asked().contains(["remote", "unpair", peer.id]) && !m.remoteBusy })
    m.setRemoteEnabled(false)
    check("关掉开关", await waitUntil { asked().contains(["remote", "off"]) && !m.remoteBusy })

    // 结束会话：这台 Mac 上的；别的机器上的要那边说结束得了（can_end）、现在接得上
    let endable = m.remote.doc?.sessions ?? []
    if let near = endable.first(where: { $0.isLocal }), let away = endable.first(where: { !$0.isLocal && $0.canEnd && $0.attachable }),
       let viewOnly = endable.first(where: { $0.access == .view }), let offline = endable.first(where: { !$0.isLocal && $0.canEnd && !$0.attachable }) {
        check("cca 能结束会话（hello.remote_end）", m.remoteEndAvailable && m.canEndRemote(near) && m.canEndRemote(away))
        let k = asked().count
        m.endRemote(viewOnly)
        m.endRemote(offline)
        check("别的机器上只让看的、现在接不上的会话不给结束", !m.canEndRemote(viewOnly) && !m.canEndRemote(offline) && asked().count == k && !m.remoteBusy)
        m.endRemote(near)
        check("结束这台 Mac 上的会话：cca remote end <会话的 id>，做完再查一次",
              await waitUntil { asked().count >= k + 2 && !m.remoteBusy } && asked()[k] == ["remote", "end", near.id]
              && asked().last == ["remote", "list", "--json"], "\(asked().suffix(3))")
        let j = asked().count
        m.endRemote(away)
        check("结束别的机器上的会话：同一条命令（cca 经服务器请那边的宿主结束），做完再查一次",
              await waitUntil { asked().count >= j + 2 && !m.remoteBusy } && asked()[j] == ["remote", "end", away.id]
              && asked().last == ["remote", "list", "--json"], "\(asked().suffix(3))")
    } else {
        check("夹具里有这台 Mac 上的、别的机器上结束得了的、只看的、接不上的会话", false)
    }

    // 配对：提问会话
    let session = ScriptedSession()
    t.sessions = [session]
    m.pairRemote(show: true)
    check("显示配对码：在 App 里问（cca remote pair）", await waitUntil { m.flow != nil } && t.started.last == ["remote", "pair"])
    let before = asked().count
    session.feed(.result(ResultEvent(code: .remotePaired, route: nil, node: nil, port: nil, message: "已经和「home-mini」配对", tool: .claude, key: nil)))
    session.finish(0)
    check("配好了：马上再查一次（列出那台机器和它上面的会话）", await waitUntil { m.flow == nil && asked().count > before })

    // 界面里的终端
    _ = await waitUntil { !m.remoteLoading }
    let far = m.remote.doc!.sessions.first { !$0.isLocal && $0.access == .control && $0.attachable }!
    m.attachRemote(far, readOnly: false)
    guard let term = m.remoteTerminal else {
        check("接入：这一页换成终端", false)
        return
    }
    check("接入：这一页换成终端；还没量好大小，进程还没起", term.status == .waiting && t.terminals.isEmpty && m.selection == .remoteSessions && log.shown > 0)
    term.resize(cols: 132, rows: 40)
    guard let h = t.terminals.first else {
        check("界面量好大小：起 cca remote attach", false)
        return
    }
    check("界面量好大小：起 cca remote attach <会话的 id>，带着列数行数", h.arguments == ["remote", "attach", far.id] && h.cols == 132 && h.rows == 40
          && term.status == .running)
    h.emit(.output(Data("abc".utf8)))
    h.emit(.output(Data("def".utf8)))
    var drawn = ""
    term.sink = { drawn += String(decoding: $0, as: UTF8.self) }
    check("视图接上来之前的输出先攒着，接上来时按顺序交给它", drawn == "abcdef")
    h.emit(.output(Data("ghi".utf8)))
    check("之后的直接给视图", drawn == "abcdefghi")
    term.write(Data("ls\r".utf8))
    term.resize(cols: 100, rows: 30)
    check("按键原样写给伪终端；大小变了只改大小，不再起进程", h.written == Data("ls\r".utf8) && h.sizes == [[100, 30]] && t.terminals.count == 1)
    m.selection = .office
    check("换到别的页：终端还接着", term.status == .running && h.closed == 0 && m.remoteTerminal === term)
    m.mainWindowClosed()
    check("主窗口关了：断开（发信号，等进程自己退出）", h.closed == 1 && term.closedByUser && term.status == .running)
    let listed = asked().count
    h.emit(.exited(0))
    let again = await waitUntil { asked().count > listed }
    check("进程退出：终端留着（看得到最后的输出），再查一次列表", term.status == .ended(0) && m.remoteTerminal === term && again)
    _ = await waitUntil { !m.remoteLoading }
    let back = asked().count
    m.closeRemoteTerminal()
    let once = await waitUntil { asked().count == back + 1 && !m.remoteLoading }
    check("返回列表：早就结束了的，现在查一次", m.remoteTerminal == nil && once)

    // Ctrl+C（PROTOCOL 9.3）：按键送不到程序时关掉终端；能操作、在运行的送给接入端，接入端在重连的那一阵认它退出（70）时关掉
    m.attachRemote(far, readOnly: false)
    let quitting = m.remoteTerminal!
    check("Ctrl+C：还没起进程时是关掉", quitting.ctrlCCloses)
    quitting.resize(cols: 80, rows: 24)
    check("Ctrl+C：能操作、在运行时送给接入端，不由 App 关", !quitting.ctrlCCloses)
    quitting.pressedCtrlC()
    _ = await waitUntil { !m.remoteLoading }
    let beforeQuit = asked().count
    t.terminals.last!.emit(.exited(70))
    let quitAsked = await waitUntil { asked().count > beforeQuit }
    check("这边按过 Ctrl+C、接入端退出码 70：关掉这个终端、回到列表，再查一次",
          m.remoteTerminals.isEmpty && m.remoteTerminal == nil && quitAsked && !quitting.closedByUser)
    _ = await waitUntil { !m.remoteLoading }
    m.attachRemote(far, readOnly: false)
    let selfQuit = m.remoteTerminal!
    selfQuit.resize(cols: 80, rows: 24)
    t.terminals.last!.emit(.exited(70))
    check("没按过 Ctrl+C（会话里的程序自己用 70 退出）：终端留着", m.remoteTerminal === selfQuit && selfQuit.status == .ended(70)
          && selfQuit.ctrlCCloses && Texts.remoteEnded(code: 70, closedByUser: false, listed: false) == "已断开，会话仍在运行")
    selfQuit.pressedCtrlC(at: Date().addingTimeInterval(-RemoteTerminal.ctrlCWindow - 1))
    check("按过、但是一分钟以前：不算", !selfQuit.quitByCtrlC())
    selfQuit.pressedCtrlC()
    check("刚按过、退出码 70：算", selfQuit.quitByCtrlC())
    m.closeRemoteTerminal(selfQuit)
    _ = await waitUntil { !m.remoteLoading }

    // 只让看的会话：带 -r；会话自己结束（这一段起了几个接入端从这里数）
    let beforeView = t.terminals.count
    let viewOnly = m.remote.doc!.sessions.first { $0.access == .view }!
    m.attachRemote(viewOnly, readOnly: false)
    m.remoteTerminal?.resize(cols: 80, rows: 24)
    check("那台机器只让看：带 -r", m.remoteTerminal?.readOnly == true && t.terminals.last?.arguments == ["remote", "attach", "-r", viewOnly.id])
    check("只看的在运行：Ctrl+C 是关掉（按键送不到程序）", m.remoteTerminal?.isRunning == true && m.remoteTerminal?.ctrlCCloses == true)
    t.terminals.last?.emit(.exited(3))
    check("会话自己结束：记下退出码，不算这边断开的", m.remoteTerminal?.status == .ended(3) && m.remoteTerminal?.closedByUser == false)
    // 同时接着几个：再接入另一个会话，原来的终端留着
    m.attachRemote(far, readOnly: true)
    m.remoteTerminal?.resize(cols: 80, rows: 24)
    let first = t.terminals.last!
    check("再接入别的会话：原来那个终端留着，新的排在后面、显示的是它",
          m.remoteTerminals.map { $0.session.id } == [viewOnly.id, far.id] && m.remoteTerminal?.session.id == far.id
          && first.arguments == ["remote", "attach", "-r", far.id])
    m.attachRemote(viewOnly, readOnly: true)
    m.remoteTerminal?.resize(cols: 80, rows: 24)
    let second = t.terminals.last!
    check("已经结束的那个会话再接入：原地换成新的终端，别的照样接着",
          m.remoteTerminals.map { $0.session.id } == [viewOnly.id, far.id] && m.remoteTerminals.first?.status == .running
          && m.remoteTerminal?.session.id == viewOnly.id && first.closed == 0 && t.terminals.count == beforeView + 3 && m.remoteAttachedCount == 2)
    m.attachRemote(far, readOnly: true)
    check("已经接着的会话再接入（同一种接法）：换过去，不再接一次", m.remoteTerminal?.session.id == far.id && t.terminals.count == beforeView + 3 && m.remoteTerminals.count == 2)
    _ = await waitUntil { !m.remoteLoading }
    let swapped = asked().count
    m.attachRemote(far, readOnly: false)
    m.remoteTerminal?.resize(cols: 80, rows: 24)
    check("换一种接法（只看换成操作）：原地换成新的，原来的断开",
          first.closed == 1 && m.remoteTerminals.map { $0.session.id } == [viewOnly.id, far.id] && m.remoteTerminals.last?.readOnly == false
          && t.terminals.last?.arguments == ["remote", "attach", far.id] && second.closed == 0)
    let third = t.terminals.last!
    check("断开的那一刻不查列表：等它的进程真的退出", asked().count == swapped)
    first.emit(.exited(0))
    let after = await waitUntil { asked().count == swapped + 1 && !m.remoteLoading }
    check("原来那个进程退出了：查一次", after)

    // 切换：会话列表和各个终端排成一排
    m.showRemoteList()
    check("回到会话列表：终端照样接着", m.remoteTerminal == nil && m.remoteTerminals.count == 2 && m.remoteAttachedCount == 2 && second.closed == 0)
    m.cycleRemote(by: 1)
    let hop1 = m.remoteTerminal?.session.id
    m.cycleRemote(by: 1)
    let hop2 = m.remoteTerminal?.session.id
    m.cycleRemote(by: 1)
    check("往后换：列表 → 第一个 → 第二个 → 转回列表", hop1 == viewOnly.id && hop2 == far.id && m.remoteTerminal == nil)
    m.cycleRemote(by: -1)
    check("往前换：从列表转到最后一个", m.remoteTerminal?.session.id == far.id)
    m.cycleRemote(by: -1)
    check("往前换：从最后一个到它前面那个", m.remoteTerminal?.session.id == viewOnly.id)
    m.selection = .office
    m.cycleRemote(by: 1)
    check("在别的页时换：先到这一页，显示的还是上次那个（不跳过没看见的）", m.selection == .remoteSessions && m.remoteTerminal?.session.id == viewOnly.id)
    m.selection = .office
    m.showRemoteList()
    check("回到会话列表：人也到这一页", m.selection == .remoteSessions && m.remoteTerminal == nil)
    m.selection = .office
    m.showRemoteTerminal(m.remoteTerminals[0])
    check("换到一个终端：回到这一页、显示它", m.selection == .remoteSessions && m.remoteTerminal?.session.id == viewOnly.id)

    // 页顶那一排里拖着换位置（拖的手势落到第几格就是 moveRemoteTerminal 的第几格）、右键「左移」「右移」（stepRemoteTerminal）
    let order = { m.remoteTerminals.map { $0.session.id } }
    let one = m.remoteTerminals[0], two = m.remoteTerminals[1]
    check("拖到后面那一格上：挪过去，显示的还是原来那个、终端照样接着",
          m.moveRemoteTerminal(one, to: 1) && order() == [far.id, viewOnly.id] && m.remoteTerminal === one && m.remoteAttachedCount == 2 && second.closed == 0)
    check("落回自己原来的位置、拖出头（照最后一格算）：不动",
          !m.moveRemoteTerminal(one, to: 1) && !m.moveRemoteTerminal(one, to: 9) && order() == [far.id, viewOnly.id])
    m.showRemoteList()
    m.cycleRemote(by: 1)
    check("⇧⌘] 照换过的先后：列表 → 现在排第一的", m.remoteTerminal === two)
    m.stepRemoteTerminal(one, by: -1)
    check("右键「左移」：往前挪一格", order() == [viewOnly.id, far.id])
    m.stepRemoteTerminal(one, by: -1)
    m.stepRemoteTerminal(two, by: 1)
    m.stepRemoteTerminal(one, by: 0)
    check("到头了再左移、右移：不动", order() == [viewOnly.id, far.id])
    m.stepRemoteTerminal(one, by: 1)
    m.stepRemoteTerminal(one, by: -1)
    check("右移再左移：回到原处", order() == [viewOnly.id, far.id] && m.remoteTerminals[0] === one && m.remoteTerminals[1] === two)
    m.showRemoteTerminal(one)

    // 全屏显示：只在这一页显示着一个终端时有；换终端、关掉正显示的那个照样全屏，回到列表、换页、关掉最后一个、主窗口关了都退出
    check("显示着终端：能全屏，还没全屏", m.canRemoteFullScreen && !m.remoteFullScreenShown)
    m.toggleRemoteFullScreen()
    check("全屏显示（⌘⏎）：说一声怎么退出", m.remoteFullScreenShown && m.toast?.text.contains("⌘⏎") == true, "\(String(describing: m.toast))")
    m.cycleRemote(by: 1)
    let fs1 = m.remoteTerminal?.session.id
    m.cycleRemote(by: 1)
    check("全屏时只在终端之间换（不换到会话列表），换过去的照样全屏",
          fs1 == far.id && m.remoteTerminal?.session.id == viewOnly.id && m.remoteFullScreenShown)
    m.cycleRemote(by: -1)
    check("全屏时往前换：转到最后一个", m.remoteTerminal?.session.id == far.id && m.remoteFullScreenShown)
    m.toggleRemoteFullScreen()
    check("再按一次：退出全屏，显示的还是这个终端", !m.remoteFullScreenShown && !m.remoteFullScreen && m.remoteTerminal?.session.id == far.id)
    m.setRemoteFullScreen(true)
    m.showRemoteList()
    check("回到会话列表：退出全屏", !m.remoteFullScreen && !m.remoteFullScreenShown && !m.canRemoteFullScreen)
    m.setRemoteFullScreen(true)
    m.toggleRemoteFullScreen()
    check("会话列表不能全屏", !m.remoteFullScreen)
    m.showRemoteTerminal(m.remoteTerminals[0])
    m.setRemoteFullScreen(true)
    m.selection = .office
    let leftFull = m.remoteFullScreen
    m.selection = .remoteSessions
    check("换到别的页：退出全屏；回来不自己全屏", !leftFull && !m.remoteFullScreenShown && m.remoteTerminal?.session.id == viewOnly.id)
    m.selection = .office
    m.setRemoteFullScreen(true)
    check("别的页不能全屏", !m.remoteFullScreen && !m.canRemoteFullScreen)
    m.selection = .remoteSessions

    // 全屏显示着的那个终端叫会话照它排（PROTOCOL 9.3「全屏」）：往伪终端里写一句；退出全屏、换到别的终端、App 换到后面去了说不要了，
    // 回到前台又叫；只看的不叫
    let fillOn = Data("\u{1b}_cca;fill=1\u{1b}\\".utf8), fillOff = Data("\u{1b}_cca;fill=0\u{1b}\\".utf8)
    check("cca 认得（hello.remote_fill）：接入的终端都记着", m.remoteFillAvailable && m.remoteTerminals.allSatisfy(\.fills))
    let w0 = third.written, viewed = second.written
    m.setRemoteFullScreen(true)
    check("全屏显示只看的那个：不叫", m.remoteFullScreenShown && m.remoteTerminal?.readOnly == true && third.written == w0 && second.written == viewed)
    m.cycleRemote(by: 1)
    check("换到能操作的那个：叫它照这个终端排", m.remoteTerminal?.session.id == far.id && third.written == w0 + fillOn)
    m.resignedActive()
    check("App 换到后面去了：说不要了", third.written == w0 + fillOn + fillOff)
    m.becameActive()
    check("回到前台：又叫", third.written == w0 + fillOn + fillOff + fillOn)
    m.cycleRemote(by: 1)
    check("全屏时换到别的终端：说不要了", third.written == w0 + fillOn + fillOff + fillOn + fillOff)
    m.cycleRemote(by: 1)
    m.toggleRemoteFullScreen()
    check("退出全屏：说不要了；只看的那个一直没写过",
          third.written == w0 + fillOn + fillOff + fillOn + fillOff + fillOn + fillOff && second.written == viewed)
    // 贴图片（PROTOCOL 9.3「贴图片」）：写进临时目录的 cca-paste/（只有自己能读），往伪终端里说一句它的路径；只看的、不是图片的、太大的不写
    let farTerminal = m.remoteTerminals.first { $0.session.id == far.id }!, viewTerminal = m.remoteTerminals.first { $0.session.id == viewOnly.id }!
    let png = Data([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]) + Data(repeating: 7, count: 32)
    let w1 = third.written, v1 = second.written
    check("cca 认得（hello.remote_image）、会话收图片（can_image）、能操作的终端：能贴；只看的不能",
          m.remoteImageAvailable && farTerminal.images && farTerminal.canPasteImage && !viewTerminal.canPasteImage)
    let pasteWhy = farTerminal.pasteImage(png)
    let said = String(decoding: third.written.suffix(from: w1.count), as: UTF8.self)
    let pastedPath = said.hasPrefix("\u{1b}_cca;image=") && said.hasSuffix("\u{1b}\\") ? String(said.dropFirst(12).dropLast(2)) : ""
    let pastedMode = (try? FileManager.default.attributesOfItem(atPath: pastedPath))?[.posixPermissions] as? NSNumber
    check("贴一张 PNG：存进 cca-paste/（只有自己能读），往伪终端里说一句它的路径",
          pasteWhy == nil && pastedPath.hasPrefix(RemoteTerminal.pasteDirectory().path + "/") && pastedPath.hasSuffix(".png")
          && FileManager.default.contents(atPath: pastedPath) == png && pastedMode?.intValue == 0o600, said)
    try? FileManager.default.removeItem(atPath: pastedPath)
    check("不是图片、太大的：不写，说原因；只看的终端：不写",
          farTerminal.pasteImage(Data("hello".utf8)) == "只能贴 PNG、JPEG、GIF、WebP 的图片"
          && farTerminal.pasteImage(png + Data(count: RemoteTerminal.imageMax)) == "图片太大了（最大 10 MB）"
          && viewTerminal.pasteImage(png) != nil && third.written == w1 + Data(said.utf8) && second.written == v1)
    check("图片的格式照开头的几个字节认（和 cca 的 image_kind 一样）",
          RemoteTerminal.imageKind(png) == "png" && RemoteTerminal.imageKind(Data([0xff, 0xd8, 0xff, 0xe0])) == "jpg"
          && RemoteTerminal.imageKind(Data("GIF89a..".utf8)) == "gif" && RemoteTerminal.imageKind(Data("RIFF\0\0\0\0WEBPVP8 ".utf8)) == "webp"
          && RemoteTerminal.imageKind(Data("RIFF".utf8)) == nil)
    m.showRemoteTerminal(m.remoteTerminals[0])
    let tabs = Texts.remoteTabs(m.remoteTerminals.map(\.session))
    check("开着的终端那一排里的名字：只写账号的短名字", tabs == ["dave", "工作"], tabs.joined(separator: " / "))
    let here = m.remote.doc!.sessions.first(where: \.isLocal)!
    var codexTwin = far, elsewhere = far, twin = far, mailName = far, home = far
    codexTwin.tool = .codex
    elsewhere.machine = "home-mini"
    twin.id = String(repeating: "ab", count: 16); twin.short = "abababab"
    mailName.name = "alice@example.com"
    home.cwd = "~"
    let named: [([RemoteSession], [String])] = [
        ([here, far], ["工作 · site", "工作 · api"]),
        ([far, codexTwin], ["工作 · Claude Code", "工作 · Codex"]),
        ([far, elsewhere], ["工作 · office-linux", "工作 · home-mini"]),
        ([far, twin], ["工作 · 5c5c5c5c", "工作 · abababab"]),
        ([far, home, viewOnly], ["工作 · api", "工作", "dave"]),
        ([mailName], ["alice"]),
    ]
    for (list, want) in named {
        let got = Texts.remoteTabs(list)
        check("名字一样时只补分得开它们的那一项：" + want.joined(separator: " / "), got == want, got.joined(separator: " / "))
    }
    var aliasedFar = far, aliasedHere = here
    aliasedFar.alias = "部署"
    aliasedHere.alias = "部署"
    check("起了别名的写别名（那一排、会话的名字）；别名一样的照样补分得开它们的那一项",
          Texts.remoteTabs([aliasedFar, viewOnly]) == ["部署", "dave"] && Texts.remoteTabs([aliasedFar, aliasedHere]) == ["部署 · api", "部署 · site"]
          && Texts.remoteName(aliasedFar) == "部署" && Texts.remoteName(far) == "Claude Code · 工作", Texts.remoteTabs([aliasedFar, aliasedHere]).joined(separator: " / "))
    check("那一格的说明：内容简介，再是程序和账号、在哪、文件夹；断开了的说一声",
          Texts.remoteTabHelp(far, ended: false) == "看部署脚本为什么失败\nClaude Code · 工作 · office-linux · ~/srv/api"
          && Texts.remoteTabHelp(viewOnly, ended: true) == "Codex · dave · office-linux · ~/srv/jobs · 已经断开"
          && Texts.remoteTabHelp(here, ended: false) == "修复登录超时\nClaude Code · 工作 · 这台 Mac · ~/projects/site",
          Texts.remoteTabHelp(far, ended: false))
    check("「全部 N 个」里的一项：名字、内容简介，只看的、断开了的",
          Texts.remoteTabMenuItem("工作", topic: far.topic, readOnly: true, ended: true) == "工作 · 看部署脚本为什么失败 · 只看 · 已断开"
          && Texts.remoteTabMenuItem("dave", topic: nil, readOnly: false, ended: false) == "dave")
    let offline = m.remote.doc!.sessions.first { !$0.attachable }!
    m.attachRemote(offline, readOnly: false)
    check("cca 说接不上的会话不接", m.remoteTerminals.count == 2 && m.remoteTerminal?.session.id == viewOnly.id)

    // 关掉一个：别的照样接着
    m.setRemoteFullScreen(true)
    m.closeRemoteTerminal()
    check("关掉正显示的那个：断开它，换到旁边的一个，别的照样接着",
          second.closed == 1 && m.remoteTerminals.map { $0.session.id } == [far.id] && m.remoteTerminal?.session.id == far.id && third.closed == 0)
    check("全屏时关掉正显示的那个：换到的那个照样全屏", m.remoteFullScreenShown)
    // 没量好大小就关掉
    m.attachRemote(viewOnly, readOnly: true)
    let pending = m.remoteTerminal!
    let started = t.terminals.count
    m.showRemoteList()
    m.closeRemoteTerminal(pending)
    check("还没起进程就关掉：不起了；关的不是正显示的：显示的不变",
          pending.status == .ended(0) && t.terminals.count == started && m.remoteTerminal == nil && m.remoteTerminals.count == 1)

    // 开满了不再接
    var extra: [RemoteSession] = []
    for i in 0..<AppModel.remoteTerminalLimit {
        var s = far
        s.id = String(format: "%032lx", 0xabc000 + i)
        extra.append(s)
        m.attachRemote(s, readOnly: false)
    }
    check("最多同时开 \(AppModel.remoteTerminalLimit) 个终端：再多的不接，说一声",
          m.remoteTerminals.count == AppModel.remoteTerminalLimit && m.remoteTerminal(for: extra.last!) == nil && m.toast?.text.contains("最多同时打开") == true
          && m.remoteTerminal?.session.id == extra[extra.count - 2].id && third.closed == 0,
          "\(m.remoteTerminals.count) \(String(describing: m.toast))")
    // 关掉排在最后的那个（正显示着）：换到它前面的；关到一个不剩：回到列表
    m.closeRemoteTerminal()
    check("关掉正显示的、排在最后的那个：换到它前面的一个",
          m.remoteTerminals.count == AppModel.remoteTerminalLimit - 1 && m.remoteTerminal?.session.id == extra[extra.count - 3].id)
    for s in extra { if let x = m.remoteTerminal(for: s) { m.closeRemoteTerminal(x) } }
    check("一个个关掉：剩下原来那一个，显示的换成它", m.remoteTerminals.map { $0.session.id } == [far.id] && m.remoteTerminal?.session.id == far.id)
    let lone = m.remoteTerminals[0]
    m.setRemoteFullScreen(true)
    m.closeRemoteTerminal()
    check("关掉最后一个：回到会话列表，它的进程断开", m.remoteTerminals.isEmpty && m.remoteTerminal == nil && m.remoteShown == nil && third.closed == 1 && lone.closedByUser)
    check("全屏时关掉最后一个：退出全屏", !m.remoteFullScreen && !m.remoteFullScreenShown)
    third.emit(.exited(0))
    m.attachRemote(far, readOnly: false)
    m.remoteTerminal?.resize(cols: 80, rows: 24)
    let fifth = t.terminals.last!

    // 主窗口关了、退出 App：开着的都断开
    m.attachRemote(viewOnly, readOnly: true)
    m.remoteTerminal?.resize(cols: 80, rows: 24)
    let fourth = t.terminals.last!
    m.setRemoteFullScreen(true)
    let fullBeforeClose = m.remoteFullScreenShown
    m.mainWindowClosed()
    check("全屏时主窗口关了：退出全屏", fullBeforeClose && !m.remoteFullScreen)
    check("主窗口关了：开着的终端都断开（终端留着，看得到最后的输出）",
          fifth.closed == 1 && fourth.closed == 1 && fourth.arguments == ["remote", "attach", "-r", viewOnly.id] && m.remoteTerminals.count == 2)
    fifth.emit(.exited(0)); fourth.emit(.exited(0))
    m.closeAllRemoteTerminals()
    m.attachRemote(far, readOnly: false)
    m.remoteTerminal?.resize(cols: 80, rows: 24)
    m.attachRemote(viewOnly, readOnly: true)
    m.remoteTerminal?.resize(cols: 80, rows: 24)
    let last2 = t.terminals.suffix(2)
    m.shutdown()
    check("退出 App：开着的终端都断开", last2.count == 2 && last2.allSatisfy { $0.closed == 1 })

    // 还没接上视图时输出太多：只留最近的
    let big = RemoteTerminal(session: far, readOnly: false) { args, cols, rows, onEvent in FakeTerminal(arguments: args, cols: cols, rows: rows, onEvent: onEvent) }
    check("右键粘贴：还没起来时不粘", !big.canPaste)
    big.begin(cols: 80, rows: 24)
    check("起不了两次", { big.begin(cols: 10, rows: 10); return big.status == .running }())
    let watcher = RemoteTerminal(session: far, readOnly: true) { args, cols, rows, onEvent in FakeTerminal(arguments: args, cols: cols, rows: rows, onEvent: onEvent) }
    watcher.begin(cols: 80, rows: 24)
    check("右键粘贴：在运行的才粘，只看的不粘", big.canPaste && watcher.isRunning && !watcher.canPaste)
    // 照这个终端排：接入端开了原始模式才写（之前是 bash、还在连，写进去的会回显在终端上），等它有输出了再看；只看的、cca 不认得的不写
    let starts: RemoteTerminal.Starter = { args, cols, rows, onEvent in try t.startTerminal(args, cols: cols, rows: rows, onEvent: onEvent) }
    let filler = RemoteTerminal(session: far, readOnly: false, fills: true, starter: starts)
    filler.begin(cols: 80, rows: 24)
    let fh = t.terminals.last!
    fh.raw = false
    filler.fill(true)
    fh.emit(.output(Data("正在接入…\r\n".utf8)))
    check("接入端还没开原始模式：先不写", fh.written.isEmpty)
    fh.raw = true
    fh.emit(.output(Data("screen".utf8)))
    fh.emit(.output(Data("more".utf8)))
    filler.fill(true)
    check("开了以后有输出：写一次", fh.written == fillOn)
    filler.fill(false)
    check("不要了：写 0", fh.written == fillOn + fillOff)
    fh.emit(.exited(0))
    filler.fill(true)
    check("进程退出了：不写", fh.written == fillOn + fillOff)
    let viewer = RemoteTerminal(session: far, readOnly: true, fills: true, starter: starts)
    viewer.begin(cols: 80, rows: 24)
    let vh = t.terminals.last!
    let olderCca = RemoteTerminal(session: far, readOnly: false, fills: false, starter: starts)
    olderCca.begin(cols: 80, rows: 24)
    let oh = t.terminals.last!
    viewer.fill(true)
    olderCca.fill(true)
    vh.emit(.output(Data("x".utf8)))
    oh.emit(.output(Data("x".utf8)))
    check("只看的、cca 不认得的（旧的接入端会把这一句当成按键送给会话）不写", vh.written.isEmpty && oh.written.isEmpty && vh !== oh)
    let failing = RemoteTerminal(session: far, readOnly: false) { _, _, _, _ in throw TerminalUnsupported() }
    failing.begin(cols: 80, rows: 24)
    check("起不来：说原因", { if case .failed(let why) = failing.status { return !why.isEmpty }; return false }() && failing.hasEnded && !failing.canPaste)

    // 换成了没有远程会话的旧版 cca：页面没了，开着的终端也断开
    let t2 = ScriptedTransport { request, _ in
        if request.arguments == ["_gui", "hello"] { return response(0, stdout: sw.failing ? hello.replacingOccurrences(of: #""remote": 1,"#, with: "") : hello) }
        if request.arguments == ["_gui", "state"] { return response(0, stdout: state) }
        if request.arguments.prefix(2) == ["remote", "list"] { return response(0, stdout: list) }
        return response(0, stdout: SampleDocs.clientUpdates)
    }
    sw.failing = false
    let m2 = makeModel(t2)
    await m2.start()
    m2.setMainVisible(true)
    m2.selection = .remoteSessions
    _ = await waitUntil { m2.remote.doc != nil }
    m2.attachRemote(far, readOnly: false)
    m2.remoteTerminal?.resize(cols: 80, rows: 24)
    sw.failing = true
    await m2.connect()
    check("cca 换成了没有远程会话的旧版：回总览，开着的终端断开", !m2.remoteAvailable && m2.selection == .office && m2.remoteTerminal == nil
          && t2.terminals.last?.closed == 1 && !m2.scheduler.remotePollingRunning)
    m2.shutdown()
}

/// 回归用：App 真正的伪终端（ProcessTransport.startTerminal）对真的 cca remote attach（regress.sh 10h）。
/// contract-tests --terminal-smoke cca路径 会话的id 停止文件 [先要看到的字 [要敲的一行 敲完要看到的字 [全屏以后要看到的字 再敲的一行 敲完要看到的字]]]：
/// 接上去，等看到那几个字，敲一行，等看到回应；再像全屏时一样叫会话照这个终端排（接入端开了原始模式以后写 `ESC _ cca;fill=1 ESC \`，
/// `RemoteTerminal.fill`），等看到会话说的大小，再敲一行（那一句漏给了会话的话，回应就不是原样）；停止文件出现了就断开（和 App 的「断开」一样），
/// 打印 `exit=退出码 bytes=读到的字节数`。
/// 退出码：0 都对上了、断开后接入端的退出码是 0；70 没等到先要看到的字；71 没等到回应；72 断开后退出码不是 0；73 还没让断开它自己退出了；
/// 74 叫了以后没等到会话说的大小（或者接入端一直没开原始模式）；75 叫了以后再敲的一行没等到原样的回应；76 还没叫就看到了那个大小（测不出叫没叫成）。
func terminalSmoke(_ args: [String]) async -> Int32 {
    let env = ProcessInfo.processInfo.environment
    guard args.count >= 3 else { return 64 }
    let t = ProcessTransport(ccaPath: args[0], baseEnvironment: env, home: env["HOME"] ?? NSHomeDirectory(),
                             eventsDirectory: tmpRoot.appendingPathComponent("smoke-events"),
                             runsDirectory: tmpRoot.appendingPathComponent("smoke-runs"))
    defer { try? FileManager.default.removeItem(at: tmpRoot) }
    let log = PtyLog()
    guard let h = try? t.startTerminal(["remote", "attach", args[1]], cols: 90, rows: 28, onEvent: { log.add($0) }) else { return 65 }
    func wait(_ timeout: Double, _ cond: () -> Bool) async -> Bool {
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if cond() || log.exit != nil { return cond() }
            try? await Task.sleep(nanoseconds: 50_000_000)
        }
        return cond()
    }
    func report() { print("exit=\(log.exit.map(String.init) ?? "none") bytes=\(log.text.utf8.count)") }
    func fail(_ code: Int32) -> Int32 {
        FileHandle.standardError.write(Data(("看到的：" + log.text.suffix(400) + "\n").utf8))
        h.close()
        report()
        return code
    }
    if args.count >= 4, !(await wait(15) { log.text.contains(args[3]) }) { return fail(70) }
    if args.count >= 6 {
        h.resize(cols: 100, rows: 30)
        h.write(Data((args[4] + "\r").utf8))
        if !(await wait(15) { log.text.contains(args[5]) }) { return fail(71) }
    }
    if args.count >= 9 {
        if log.text.contains(args[6]) { return fail(76) }
        if !(await wait(15) { h.inputIsRaw }) { return fail(74) }
        h.write(Data("\u{1b}_cca;fill=1\u{1b}\\".utf8))
        if !(await wait(15) { log.text.contains(args[6]) }) { return fail(74) }
        h.write(Data((args[7] + "\r").utf8))
        if !(await wait(15) { log.text.contains(args[8]) }) { return fail(75) }
    }
    _ = await wait(120) { FileManager.default.fileExists(atPath: args[2]) }
    if log.exit != nil {
        report()
        return 73
    }
    h.close()
    _ = await wait(10) { false }
    report()
    return log.exit == 0 ? 0 : 72
}

func ptyProcessTests() async {
    section("伪终端上的进程")
    func start(_ script: String, cols: Int = 100, rows: Int = 30) -> (PtyProcess, PtyLog)? {
        let log = PtyLog()
        var spec = ProcessSpec(executable: "/bin/sh", arguments: ["-c", script], environment: ["PATH": "/usr/bin:/bin", "TERM": "xterm-256color"], timeout: nil)
        spec.killGrace = 1
        guard let p = try? PtyProcess(spec: spec, cols: cols, rows: rows, onEvent: { log.add($0) }) else { return nil }
        return (p, log)
    }
    func wait(_ timeout: Double = 15, _ cond: () -> Bool) async -> Bool {   // 等到了就走；机器慢的时候（回归里和别的抢着跑）多等一会儿
        let deadline = Date().addingTimeInterval(timeout)
        while Date() < deadline {
            if cond() { return true }
            try? await Task.sleep(nanoseconds: 20_000_000)
        }
        return cond()
    }

    guard let (p, log) = start(#"[ -t 0 ] && [ -t 1 ] && [ -t 2 ] && echo istty; stty size; echo "term=$TERM"; printf 'ready\n'; read x; echo "got:$x"; stty size; read y; exit 7"#) else {
        check("开伪终端、起进程", false)
        return
    }
    check("标准输入、输出、错误都是终端；窗口大小是给的那个；环境照给",
          await wait { log.text.contains("ready") } && log.text.contains("istty") && log.text.contains("30 100") && log.text.contains("term=xterm-256color"), log.text)
    p.resize(cols: 120, rows: 40)
    p.write(Data("hello\n".utf8))
    check("写进去的是它的输入；改过的大小它读得到", await wait { log.text.contains("got:hello") && log.text.contains("40 120") }, log.text)
    p.write(Data("\n".utf8))
    check("退出码", await wait { log.exit != nil } && log.exit == 7, "\(String(describing: log.exit))")
    let seen = log.text
    p.write(Data("x".utf8))
    p.resize(cols: 10, rows: 10)
    p.close()
    try? await Task.sleep(nanoseconds: 200_000_000)
    check("退出以后再写、改大小、断开：什么都不发生（退出码、读到的都不变）", log.exit == 7 && log.text == seen && !p.inputIsRaw)

    // 原样收字节了没有（App 往里写自己的话之前看它：RemoteTerminal.fill）：主的那头读到的就是从的那头的设置
    guard let (p5, log5) = start(#"echo cooked; read x; stty raw -echo; echo now-raw; read y; stty sane; echo back; read z"#) else {
        check("开伪终端、起进程", false)
        return
    }
    check("行模式（bash、还没开原始模式的接入端）：不算", await wait { log5.text.contains("cooked") } && !p5.inputIsRaw, log5.text)
    p5.write(Data("go\n".utf8))
    check("里面的程序开了原始模式：算", await wait { log5.text.contains("now-raw") } && p5.inputIsRaw, log5.text)
    p5.write(Data("\n".utf8))
    check("又回到行模式（接入端退出时还原）：不算", await wait { log5.text.contains("back") } && !p5.inputIsRaw, log5.text)
    p5.close()
    _ = await wait { log5.exit != nil }

    guard let (p2, log2) = start(#"trap 'echo bye; exit 0' TERM; echo ready; while :; do sleep 0.1; done"#) else {
        check("开伪终端、起进程", false)
        return
    }
    _ = await wait { log2.text.contains("ready") }
    let t0 = Date()
    p2.close()
    // killGrace 是 1 秒：退出码 0、说了 bye 就是自己收场的（被 SIGKILL 的是 137、来不及说）
    check("断开：SIGTERM，进程自己收场", await wait { log2.exit != nil } && log2.exit == 0 && log2.text.contains("bye"),
          "\(String(describing: log2.exit)) \(log2.text) \(Date().timeIntervalSince(t0))")

    guard let (p3, log3) = start(#"trap '' TERM; echo ready; while :; do sleep 0.1; done"#) else {
        check("开伪终端、起进程", false)
        return
    }
    _ = await wait { log3.text.contains("ready") }
    let t1 = Date()
    p3.close()
    check("不理 SIGTERM 的：过一会儿（killGrace）SIGKILL", await wait { log3.exit != nil } && log3.exit == 128 + SIGKILL && Date().timeIntervalSince(t1) >= 0.9,
          "\(String(describing: log3.exit)) \(Date().timeIntervalSince(t1))")

    guard let (_, log4) = start("head -c 3000000 /dev/zero | tr '\\0' 'x'; echo; echo END") else {
        check("开伪终端、起进程", false)
        return
    }
    check("输出多的一个字节不丢，读完了才报退出",
          await wait(20) { log4.exit != nil } && log4.text.hasSuffix("END\r\n") && log4.text.filter { $0 == "x" }.count == 3_000_000,
          "\(log4.text.count) \(String(describing: log4.exit))")

    let bad = ProcessSpec(executable: "/nonexistent/cca", arguments: [], environment: [:], timeout: nil)
    check("起不来：抛错，不留下伪终端", (try? PtyProcess(spec: bad, cols: 80, rows: 24, onEvent: { _ in })) == nil)
}

// MARK: - 评审的意见交不交（cca remote review，4.1.6 起）

/// 这一回 cca 怎么答：退出码、fail 的原因；查列表时给哪一份
private final class ReviewScript: @unchecked Sendable {
    private let lock = NSLock()
    private var _code: Int32 = 0
    private var _list = ""
    var code: Int32 {
        get { lock.withLock { _code } }
        set { lock.withLock { _code = newValue } }
    }
    var list: String {
        get { lock.withLock { _list } }
        set { lock.withLock { _list = newValue } }
    }
}

/// Codex、Antigravity 的会话里评审等着定的意见（PROTOCOL 9.1 的 `review`、9.2 的 `cca remote review`）：旧版 cca 不给那一排；按了跑哪条命令（只定列出来的几条）、
/// 正在定时按钮停用、做完说 cca 的那一句并再查一次（查回来的还是那一份时先收着，换了一份的再给）；别处定过了（67）提一句，别的错弹框、那一排留着
@MainActor func remoteReviewTests() async {
    section("远程会话：评审的意见交不交")
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }),
          let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let list = fixture("remote_list.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("夹具", false)
        return
    }
    let sid = String(repeating: "4b", count: 16)
    /// 列表里那个会话的 review 换成别的（夹具里它在一行里）
    func listWith(review: String) -> String {
        list.split(separator: "\n", omittingEmptySubsequences: false)
            .map { $0.contains(#""review": {"to": "ChatGPT""#) ? #"      "review": \#(review),"# : String($0) }.joined(separator: "\n")
    }
    let script = ReviewScript()
    script.list = list
    func transport(_ hello: String) -> ScriptedTransport {
        ScriptedTransport { request, _ in
            switch request.arguments {
            case ["_gui", "hello"]: return response(0, stdout: hello)
            case ["_gui", "state"]: return response(0, stdout: state)
            case let a where a.prefix(2) == ["remote", "list"]: return response(0, stdout: script.list)
            case let a where a.prefix(2) == ["remote", "review"] && a.dropFirst(3).first == "new":
                switch script.code {
                case 0:
                    let line = "评审从头开始：下一轮评审起一个新的对话，先给它看这个会话到现在的记录和它以前提过的几条"
                    return response(0, [.result(ResultEvent(code: .remoteUpdated, route: nil, node: nil, port: nil, message: line))], stdout: line + "\n")
                case 67: return response(67, [.fail(FailEvent(code: .error, message: "这个会话没开并行评审"))])
                default: return response(script.code, [.fail(FailEvent(code: .error, message: "评审没有回应：这个会话的并行评审可能刚关掉了"))])
                }
            case let a where a.prefix(2) == ["remote", "review"]:
                let to = "ChatGPT", pass = a.dropFirst(3).first == "pass"
                switch script.code {
                case 0:
                    let line = pass ? "评审的意见定了交给 \(to)：它还在做就接着带去，停着就随下一句话带去" : "评审的意见定了不交给 \(to)"
                    return response(0, [.result(ResultEvent(code: .remoteUpdated, route: nil, node: nil, port: nil, message: line))], stdout: line + "\n")
                case 67: return response(67, [.fail(FailEvent(code: .error, message: "说的那几条已经不在等了（别处定过了，或者评审换了一轮）"))])
                default: return response(script.code, [.fail(FailEvent(code: .error, message: "评审没有回话：等一会儿再试"))])
                }
            default: return response(0, stdout: SampleDocs.clientUpdates)
            }
        }
    }

    // 旧版 cca（hello 没有 remote_review）：列表里有也不给，不跑命令
    do {
        let t = transport(hello.replacingOccurrences(of: #""remote_review": 1, "#, with: ""))
        let m = makeModel(t)
        await m.start()
        m.refreshRemote(manual: true)
        _ = await waitUntil { m.remote.doc != nil }
        if let s = m.remote.doc?.session(sid) { m.decideRemoteReview(s, send: true) }
        try? await Task.sleep(nanoseconds: 100_000_000)
        check("旧版 cca（hello 没有 remote_review）：会话里有 review 也不给那一排，不跑 cca remote review",
              m.remote.doc?.session(sid)?.review != nil && !m.remoteReviewAvailable && m.remote.doc?.session(sid).flatMap { m.remoteReview($0) } == nil
              && !t.requests.contains { $0.arguments.prefix(2) == ["remote", "review"] })
        m.shutdown()
    }

    let t = transport(hello)
    let m = makeModel(t)
    await m.start()
    func asked() -> [[String]] { t.requests.map(\.arguments).filter { $0.first == "remote" && $0.dropFirst().first != "template" } }
    m.refreshRemote(manual: true)
    _ = await waitUntil { m.remote.doc != nil && !m.remoteLoading }
    guard let s = m.remote.doc?.session(sid), let r = m.remoteReview(s) else {
        check("夹具里这台 Mac 上的 Codex 会话有评审等着定的意见", false)
        return
    }
    check("那一排：这台 Mac 能操作的、有 review 的会话才有（别的会话没有）",
          m.remoteReviewAvailable && r.to == "ChatGPT" && r.count == 3
          && (m.remote.doc?.sessions ?? []).filter { m.remoteReview($0) != nil }.map(\.id) == [sid])
    let n = asked().count
    m.decideRemoteReview(s, send: true)
    let busy = m.remoteReviewPending.contains(sid)
    m.decideRemoteReview(s, send: false)
    let done = await waitUntil { !m.remoteReviewPending.contains(sid) && asked().count >= n + 2 && !m.remoteLoading }
    check("按「交给 ChatGPT」：cca remote review <会话的 id> pass <列出来的几条的编号>（一样的编号只写一次）；正在定时按钮停用、再按不跑",
          busy && done && asked()[n] == ["remote", "review", sid, "pass", "4"]
              && asked().filter { $0.prefix(2) == ["remote", "review"] }.count == 1, "\(asked().suffix(3))")
    check("做完：显示 cca 说的那一句，再查一次列表", m.toast?.text == "评审的意见定了交给 ChatGPT：它还在做就接着带去，停着就随下一句话带去" && m.toast?.style == .success
          && asked().last == ["remote", "list", "--json"], "\(String(describing: m.toast))")
    check("查回来的还是那一份（宿主还没换）：那一排收着，不再给", m.remote.doc?.session(sid)?.review == r && m.remoteReview(m.remote.doc!.session(sid)!) == nil)

    // 评审又说了新的：换了一份的照给
    script.list = listWith(review: #"{"to": "ChatGPT", "n": 1, "items": [{"id": 5, "text": "api/limit.rs:12 限流的计数没有按用户分开"}]}"#)
    m.refreshRemote(manual: true)
    _ = await waitUntil { m.remote.doc?.session(sid)?.review?.ids == [5] && !m.remoteLoading }
    guard let s2 = m.remote.doc?.session(sid), let r2 = m.remoteReview(s2) else {
        check("评审又说了新的：那一排又有了", false)
        return
    }
    check("评审又说了新的：那一排又有了，说的是新的那几条", r2.ids == [5] && r2.firstText == "api/limit.rs:12 限流的计数没有按用户分开")

    // 别处定过了（退出码 67）：不算出错，提一句原因，那一排收起，再查一次
    script.code = 67
    let k = asked().count
    m.decideRemoteReview(s2, send: false)
    _ = await waitUntil { !m.remoteReviewPending.contains(sid) && asked().count >= k + 2 && !m.remoteLoading }
    check("按「不交」：cca remote review <会话的 id> decline <编号>", asked()[k] == ["remote", "review", sid, "decline", "5"], "\(asked().suffix(3))")
    check("别处定过了、评审换了一轮（67）：不弹框，提一句 cca 说的原因；那一排收起，再查一次",
          m.sheet == nil && m.toast?.style == .info && m.toast?.text == "说的那几条已经不在等了（别处定过了，或者评审换了一轮）"
              && m.remoteReview(m.remote.doc!.session(sid)!) == nil && asked().last == ["remote", "list", "--json"], "\(String(describing: m.toast))")

    // 别的错（评审没回话、连不上）：弹框说原因，那一排留着（可以再按）
    script.list = listWith(review: #"{"to": "ChatGPT", "n": 2, "items": [{"id": 6, "text": "第六轮的一条"}]}"#)
    m.refreshRemote(manual: true)
    _ = await waitUntil { m.remote.doc?.session(sid)?.review?.ids == [6] && !m.remoteLoading }
    script.code = 1
    if let s3 = m.remote.doc?.session(sid) { m.decideRemoteReview(s3, send: true) }
    _ = await waitUntil { m.sheet != nil && !m.remoteReviewPending.contains(sid) }
    if case .failure(let info)? = m.sheet {
        check("别的错：弹框说 cca 给的原因，那一排留着（可以再按）", info.title == "没能定下评审的意见" && info.failure.message == "评审没有回话：等一会儿再试"
              && m.remote.doc?.session(sid).flatMap { m.remoteReview($0) }?.ids == [6])
    } else {
        check("别的错：弹框说 cca 给的原因，那一排留着（可以再按）", false, "\(String(describing: m.sheet))")
    }
    m.shutdown()

    // 评审从头开始（review.by：三种工具的会话都有）：夹具里另一台机器上的 Claude Code 会话开着评审、没有等着定的（n 是 0）
    do {
        script.list = list
        script.code = 0
        let t = transport(hello)
        let m = makeModel(t)
        await m.start()
        func asked() -> [[String]] { t.requests.map(\.arguments).filter { $0.first == "remote" && $0.dropFirst().first != "template" } }
        m.refreshRemote(manual: true)
        _ = await waitUntil { m.remote.doc != nil && !m.remoteLoading }
        let cs = String(repeating: "5c", count: 16)
        guard let c = m.remote.doc?.session(cs), let codex = m.remote.doc?.session(sid) else {
            check("夹具里另一台机器上的 Claude Code 会话", false)
            return
        }
        check("开着评审的会话（说了谁在评）：右键菜单里有「评审从头开始」；没有等着定的没有那一排，有等着定的两样都有",
              m.remoteReview(c) == nil && m.remoteReviewer(c) == "ChatGPT" && m.remoteReview(codex) != nil && m.remoteReviewer(codex) == "Claude"
              && Set((m.remote.doc?.sessions ?? []).filter { m.remoteReviewer($0) != nil }.map(\.id)) == [sid, cs]
              && Texts.reviewAnew == "评审从头开始" && Texts.reviewAnewHint("ChatGPT") == "ChatGPT 的对话不接着了，下一轮起一个新的")
        let n = asked().count
        m.restartRemoteReview(c)
        let busy = m.remoteReviewPending.contains(cs)
        m.restartRemoteReview(c)
        _ = await waitUntil { !m.remoteReviewPending.contains(cs) && m.toast != nil }
        check("点「评审从头开始」：cca remote review <会话的 id> new；正在做时再点不跑；做完显示 cca 说的那一句",
              busy && asked().dropFirst(n).filter { $0.prefix(2) == ["remote", "review"] } == [["remote", "review", cs, "new"]]
                  && m.toast?.text == Texts.reviewRestarted && m.toast?.style == .success,
              "\(asked().suffix(3)) \(String(describing: m.toast))")
        script.code = 67
        let k = asked().count
        m.restartRemoteReview(c)
        _ = await waitUntil { !m.remoteReviewPending.contains(cs) && asked().count >= k + 2 && !m.remoteLoading }
        check("评审已经关了（67）：不弹框，提一句 cca 说的原因，再查一次列表", m.sheet == nil && m.toast?.style == .info && m.toast?.text == "这个会话没开并行评审"
              && asked()[k] == ["remote", "review", cs, "new"] && asked().last == ["remote", "list", "--json"], "\(String(describing: m.toast))")
        script.code = 1
        m.restartRemoteReview(c)
        _ = await waitUntil { m.sheet != nil && !m.remoteReviewPending.contains(cs) }
        if case .failure(let info)? = m.sheet {
            check("别的错：弹框说 cca 给的原因", info.title == "没能让评审从头开始" && info.failure.message == "评审没有回应：这个会话的并行评审可能刚关掉了")
        } else {
            check("别的错：弹框说 cca 给的原因", false, "\(String(describing: m.sheet))")
        }
        m.shutdown()
    }
}
