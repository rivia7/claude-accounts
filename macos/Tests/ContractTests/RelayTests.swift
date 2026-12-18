import Foundation

// 代理中转（PROTOCOL 2.2 的 `config.relay`、2.5 的 `cca relay`）：账号的节点先连到哪个中转，走 Cloudflare 的中转连哪些优选 IP。

private let studio = "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"

func relayProtocolTests() {
    section("代理中转：命令、码、state 里的字段、说法")
    let use = CcaCommand.relayUse(team: studio, place: .router, name: "HK-A")
    let sp = CcaCommand.relaySpeed(team: studio, place: .local, node: "SG-CF")
    let ip = CcaCommand.relayIPs(team: studio, place: .router, node: "SG-CF", ips: ["192.0.2.1", "192.0.2.2"])
    let test = CcaCommand.relayTest(.local)
    check("命令：relay use / speedtest / ip 写明是哪个 Team 的、哪一边的；网络直连是 direct，不用优选 IP 是 off",
          use.arguments == ["relay", "use", "HK-A", "--team", studio, "--router"]
          && CcaCommand.relayUse(team: studio, place: .local, name: RelayTeam.direct).arguments == ["relay", "use", "direct", "--team", studio, "--local"]
          && sp.arguments == ["relay", "speedtest", "SG-CF", "--team", studio, "--local"]
          && ip.arguments == ["relay", "ip", "SG-CF", "192.0.2.1", "192.0.2.2", "--team", studio, "--router"]
          && CcaCommand.relayIPs(team: studio, place: .router, node: "SG-CF", ips: []).arguments == ["relay", "ip", "SG-CF", "off", "--team", studio, "--router"]
          && test.arguments == ["relay", "test", "--json", "--local"])
    check("改的三条跑完为止、和同步路由器排队；测延迟只读，不占闸门",
          [use, sp, ip].allSatisfy { $0.runsToCompletion && $0.gate == "router-sync" && !$0.isBackground && $0.tool == nil && $0.key == nil }
          && !test.runsToCompletion && test.gate == nil && test.timeout >= 60)
    check("relay 是认得的结果码，relay_speed 是认得的失败原因",
          ResultCode.allKnown.contains(.relay) && FailCode.allKnown.contains(.relaySpeed))
    if let old = loadFixture(StateDoc.self, "state_nocodex.json") {
        check("旧版 cca、没有 Team 定中转：没有 config.relay", old.config != nil && old.config?.relay == nil)
    }
    guard let s = loadFixture(StateDoc.self, "state.json"), let r = s.config?.relay else {
        check("state.json 有 config.relay", false)
        return
    }
    let t = r.router.first
    check("config.relay：路由器上的、内置代理的各一份；没有编号的、没有中转的 Team 不要，没有名字的中转不要",
          r.teams(.router).map(\.name) == ["书房组"] && r.teams(.local).map(\.team) == [studio] && t?.use == "SG-CF" && r.local.first?.isDirect == true
          && t?.relays.map(\.name) == ["HK-A", "SG-CF"] && t?.relays.map(\.cf) == [false, true] && t?.relays.last?.ips.count == 5
          && t?.relays.last?.ipsTested == true && t?.relays.last?.ipsEpoch == 1793782800 && t?.nodes.map(\.name) == ["US-B", "US-C"]
          && t?.now == nil && t?.relays.first?.delay == nil && t?.pending == true && r.local.first?.pending == false)
    let cf = t?.relays.last, bare = r.local.first?.relays.last
    check("说法：哪些节点怎么连、选单里的几项、优选 IP 有几个、什么时候测的",
          t.map(Texts.relayLabel) == "「书房组」的 US-B、US-C 怎么连" && t?.relays.map(Texts.relayChoice) == ["经 HK-A", "经 SG-CF（Cloudflare）"]
          && cf.map { Texts.relayIPs($0, now: 1793782800 + 3 * 86400 + 60) } == "SG-CF 的优选 IP：5 个，3 天前测的"
          && bare.map { Texts.relayIPs($0, now: 0) } == "SG-CF 没有优选 IP，连的是它自己的域名"
          && Texts.relayName(RelayTeam.direct) == "网络直连" && t.map(Texts.relayDelays) == [])
    var many = t
    many?.nodes = ["US-A", "US-B", "US-C", "US-D"].compactMap { n in t.flatMap { var v = $0.nodes.first; v?.name = n; return v } }
    check("节点多时只写两个；账号没有用到它的节点时只说 Team",
          many.map(Texts.relayLabel) == "「书房组」的 US-A、US-B 等 4 个节点怎么连"
          && { many?.nodes = []; return many.map(Texts.relayLabel) }() == "「书房组」的节点怎么连")
    guard let doc = loadFixture(RelayDoc.self, "relay_router.json"), let got = doc.teams.first,
          let stopped = loadFixture(RelayDoc.self, "relay_local.json") else {
        check("读 relay test --json", false)
        return
    }
    check("relay test --json：测过的有毫秒数，null 是连不上，没有这个键是没测；内核没在运行时没有延迟",
          doc.place == .router && doc.running && got.now == "SG-CF" && got.relays.map(\.delay) == [.ms(182), .ms(96)] && got.directDelay == .unreachable
          && got.nodes.map(\.delay) == [.ms(243), .unreachable] && stopped.place == .local && !stopped.running
          && stopped.teams.first?.directDelay == nil && stopped.teams.first?.nodes.first?.delay == nil)
    check("测出来的两行：各个中转和网络直连；账号的节点经现在的中转",
          Texts.relayDelays(got) == ["中转的延迟：HK-A 182 毫秒，SG-CF 96 毫秒，网络直连 连不上", "节点的延迟（经 SG-CF）：US-B 243 毫秒，US-C 连不上"]
          && (stopped.teams.first.map(Texts.relayDelays) ?? ["x"]).isEmpty, "\(Texts.relayDelays(got))")
}

@MainActor func relayModelTests() async {
    section("代理中转：App 里换中转、测速、填优选 IP、测延迟")
    guard let hello = fixture("hello.json").map({ String(decoding: $0, as: UTF8.self) }),
          let state = fixture("state.json").map({ String(decoding: $0, as: UTF8.self) }),
          let tested = fixture("relay_router.json").map({ String(decoding: $0, as: UTF8.self) }) else {
        check("读演示数据", false)
        return
    }
    let reload = consentEvent("router_reload", "OpenClash"), grant = "router_reload:OpenClash"
    func transport() -> ScriptedTransport {
        ScriptedTransport { r, _ in
            let a = r.arguments
            if a == ["_gui", "hello"] { return response(0, stdout: hello) }
            if a == ["_gui", "state"] { return response(0, stdout: state) }
            if a.prefix(2) == ["relay", "test"] { return response(0, stdout: tested) }
            if a.prefix(3) == ["relay", "use", "HK-A"] { return response(0, [.result(ResultEvent(code: .relay, message: "「书房组」的账号经 HK-A 连（路由器）"))]) }
            if a.prefix(3) == ["relay", "ip", "SG-CF"], a.contains("x") { return response(1, [.fail(FailEvent(code: .error, message: "「x」不是能连的 IP 地址"))]) }
            if a.first == "relay" {   // speedtest、ip：路由器上要重载一次
                guard r.grants.contains(grant) else { return response(1, [reload, .fail(FailEvent(code: .syncFailed, message: "记下了，要等路由器重载一次才生效"))]) }
                return response(0, [.result(ResultEvent(code: .relay, message: "「SG-CF」换成了测出来最快的几个优选 IP（路由器）"))])
            }
            return response(0, stdout: SampleDocs.clientUpdates)
        }
    }
    func runs(_ t: ScriptedTransport) -> [[String]] { t.requests.map(\.arguments).filter { $0.first == "relay" } }

    let t = transport()
    let m = makeModel(t, prompter: ScriptedPrompter([true]))
    await m.start()
    guard let team = m.relayTeams(.router).first else {
        check("演示数据里有代理中转", false)
        m.shutdown()
        return
    }
    m.useRelay(team, .router, name: "SG-CF")   // 本来就是它
    m.useRelay(team, .router, name: "NOPE")    // 没有这个中转
    check("本来就选着的、没有的中转：不发命令", m.relayJob == nil && runs(t).isEmpty)
    m.testRelays(.router)
    check("测延迟：relay test --json --router，结果放在那一边",
          await waitUntil { m.relayTesting == nil && m.relayDelays[.router] != nil } && runs(t) == [["relay", "test", "--json", "--router"]]
          && m.relayDelays[.router]?.first?.relays.first?.delay == .ms(182))
    m.useRelay(team, .router, name: "HK-A")
    check("换中转：选单马上是新的，另一边的不受影响", m.relayUse(team, .router) == "HK-A" && m.relayTeams(.local).first.map { m.relayUse($0, .local) } == "direct")
    m.speedRelay(team, .router, node: "SG-CF")   // 正在换：不同时做第二样
    check("换中转：relay use，提示 cca 的那句话；上次测的延迟不算数了",
          await waitUntil { m.relayJob == nil } && runs(t).last == ["relay", "use", "HK-A", "--team", studio, "--router"] && runs(t).count == 2
          && m.toast?.text == "「书房组」的账号经 HK-A 连（路由器）" && m.relayDelays[.router] == nil, "\(runs(t)) \(m.toast?.text ?? "")")
    m.speedRelay(team, .router, node: "SG-CF")
    check("测速：正在测的那个中转说正在测速", m.relaySpeeding(team, .router, node: "SG-CF") && !m.relaySpeeding(team, .local, node: "SG-CF"))
    check("测速：路由器要重载时先问，同意了带着授权重跑",
          await waitUntil { m.relayJob == nil } && t.requests.filter { $0.arguments.prefix(2) == ["relay", "speedtest"] }.map(\.grants) == [[], [grant]]
          && m.toast?.text == "「SG-CF」换成了测出来最快的几个优选 IP（路由器）", "\(m.toast?.text ?? "")")
    m.relayDraft = .init(team: studio, place: .router, node: "SG-CF", text: "x")
    m.setRelayIPs(team, .router, node: "SG-CF", ips: ["x"])
    _ = await waitUntil { m.relayJob == nil && m.sheet != nil }
    if case .failure(let info)? = m.sheet {
        check("填的不是 IP：弹框说 cca 给的原因，输入框留着", info.failure.message == "「x」不是能连的 IP 地址" && m.relayDraft != nil)
    } else {
        check("填的不是 IP：弹框说 cca 给的原因，输入框留着", false)
    }
    m.shutdown()

    let t2 = transport()
    let m2 = makeModel(t2, prompter: ScriptedPrompter([false]))
    await m2.start()
    m2.relayDraft = .init(team: studio, place: .router, node: "SG-CF", text: "192.0.2.1")
    m2.setRelayIPs(team, .router, node: "SG-CF", ips: ["192.0.2.1"])
    check("不让路由器现在重载：已经记下了，说下次同步以后生效（不说「没有做任何改动」），输入框收起",
          await waitUntil { m2.relayJob == nil } && runs(t2).count == 1 && m2.toast?.text == Texts.relayLater && m2.relayDraft == nil, "\(m2.toast?.text ?? "")")
    m2.shutdown()
}
