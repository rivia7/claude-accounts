---
paths:
  - "cli/src/core/relay.rs"
  - "cli/src/cmd/relay.rs"
  - "cli/src/cmd/corenet/relay.rs"
  - "cli/src/cmd/corenet/bind.rs"
  - "cli/src/cmd/team/admin/relay.rs"
  - "macos/Sources/CcaApp/RelaySection.swift"
  - "macos/Sources/CcaKit/Protocol/Relay.swift"
  - "macos/Tests/ContractTests/RelayTests.swift"
  - "ios/App/Views/RelaySection.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Relay.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Relay.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/RelaySection.kt"
  - "docs/dev/relay.md"
  - "docs/dev/fill.md"
---

# 代理中转、参考节点的成对修改

账号的节点经一个中转（Team 的普通节点、走 Cloudflare 的节点带优选 IP、网络直连）连：Team 的管理员定有哪些（`cca team relay`），每台设备自己选、测速（`cca relay`）；
几个 Team 都要同一个节点经中转连时先问优先用哪个 Team 的（`cca relay prefer`）。
怎么实现、怎么测见 docs/dev/relay.md；远程管理的帧、启动器别的成对修改在 `launch.md`，手机上账号的状态别的在 `phone-accounts.md`。

- 存的样子：Team 配置的 `relay`（`team/admin/relay.rs` 的 `TeamRelay`、`device_relay`；导出的配置文件 `version` 4）、config.json 的 `relay`（`core/relay.rs`：`Set`、`Place`、
  `RELAY_MAX`、`IPS_MAX`、`ip_ok`、`node_name_ok`）↔ docs/dev/relay.md「谁定什么」↔ PROTOCOL 2.2 的 `config.relay`（`state_doc`、`team_doc`，路由器那一份的 `pending`）、2.5、4.14 ↔
  Swift 的 `Protocol/Relay.swift` ↔ 夹具 `state.json`、`state_agy.json`（两个 Team）、`relay_router.json`、`relay_local.json`（`RelayTests.swift`；`Generic.swift` 查不变量）
- 优先用哪个 Team 的（`prefer`）：`core/relay.rs` 的 `rank`、`lands`、`Land::open` ↔ `team_doc` 的 `prefer`、`prefer_open`、`shared` ↔ PROTOCOL 2.5 ↔ Swift 的同名字段、`AppModel.relayRivals`；
  问的那一句 `relay.prefer`：bash 的 `relay_ask`（哪几处先问：`router_sync`、`route_local`、`core_setup`、`relay_use`、`sync_if_changed` 的第三列、`LOCAL_RELAY_ASK`）↔ PROTOCOL 4.6 ↔ 回归 11b4r
- 命令：bash 的 `cmd_relay`（`relay_*`）↔ 辅助程序 `relay-show|check|use|prefer|ip|slots|speed`（`CMDS`：参数、stdout、退出码）↔ PROTOCOL 2.5、命令表、4.1 的 `result.code` `relay`、
  `fail.code` `relay_speed` ↔ `ResultCode.relay`、`FailCode.relaySpeed`、`CcaCommand` 的几条；`team_relay` ↔ `team-relay`（`USAGE`、`TEAM_RELAY_USAGE`）↔ PROTOCOL 的 `team_relay`
- 内核里的样子两份一起改：内置代理的 `corenet/relay.rs`（`Relayed`、`How`）↔ `router_rb` 的「代理中转」那一段：组名 `CCA-RELAY-<t>[-<n>[-<IP>]]`（`group_of`、`id_of`）、
  fallback 的 `url` / `interval` / `timeout` / `lazy`、副本的 `at_ip`（`core/relay.rs` ↔ ruby 的 `at_ip`）、哪些节点不加 `dialer-proxy`（自己写了的、本身是中转的）；
  内置代理的网络直连 `NET`（`CCA-DIRECT`）↔ `bind.rs` 给它绑定的虚拟网卡。没有中转时两边生成的配置、`router_accounts` 的输出和以前逐字节一样（回归查）
- 路由器的账号表（`relay` 每一项的 `group`、`nodes`、`via`、`use`、`at`、`prefer`、`for`）：`relay::listed`、`router_lines`（select 文件最后几行）↔ `router_rb` 读的 `acc['relay']` ↔ `select_relay`、`relay_probe(s)`、`relay_state`；
  几台设备共用的 `merge_router`（`for` 各写各的、`via` 照全部设备的重新分，别的设备要的记进 config.json 的 `relay.others`）、`evict_router` ↔ `router.rs` 的同步、移除；`status` 的「代理中转 →」那几行 ↔ `cmd_gui_live` 的 `GUI_SLOT_RE`（只认「槽位」，别让它认进去）
- 测速：`cf_speed_sh` 的输出（`S`、`R`、`E` 行，`E` 的原因码）↔ `cmd/relay.rs` 的 `best`、`plan` ↔ bash 的 `relay_speed_why`、`relay_speed_run`、`CF_AS_CORE` ↔
  假的 curl（`tests/setup.sh` 的 `cfcurl`）↔ docs/dev/relay.md「优选 IP 和测速」；域名只进 curl 的配置（`-K -`），不上命令行
- 手机上账号的状态的 `relay`（`status.rs` 的 `relay_of`：中转的代号、名字、优选 IP 几个，不带地址；`away*`，`away_by` 只给能管理的：`relay_plain`）↔ CcaRemoteKit 的 `Relay.swift`、`android/kit` 的 `Relay.kt`
  （`hopsMax` = `RELAY_MAX`、`ipsMax` = `IPS_MAX`、`ipOK` = `ip_ok`、`direct` = `RELAY_DIRECT`）↔ 两份 ccaguest 的 `relayJSON` ↔ `ios/Tests/KitTests`、`KitTests.kt`、`KitTests2.kt`（`KIT_CHECKS`）↔ `tests/kit/phone.rs`
- MANAGE 的 `relay`、`relay_prefer`、`relay_speed`、`relay_ip`、`relay_test`（`ops.rs` 的 `Op::Relay`、`RELAY_LATER`、`WAIT_TEST`，路由器要重载的同意回 `RELAY_LATER`）↔ server/README.md「启动器」↔
  `ManageOp.relay*`（Kotlin 的 `RelayUse`、`RelayPrefer`、`RelaySpeed`、`RelayIPs`、`RelayTest`）、两个 `ManageWait.timeout` ↔ 两份 ccaguest 的 `manage … relay*` ↔ `kit/relay.rs` 的 `MANAGE_CCA` ↔
  `tests/kit/phone.rs`、`tests/remote_launch.rs` 的 `a_phone_manages_the_host`
- 说法：辅助程序的 `use_say`、bash 的 `relay_follow`、`relay_ip` 说的那句（手机照它说：别带路由器的地址）↔ 两个手机的 `manageDone`；Mac 的 `Texts`「代理中转」↔ iPhone `Texts.relay*` ↔ Android `LaunchTexts.kt`
  一字不差（`manageWhat`、`managePending`、`manageFailure` 的 `relay_gone`）；演示的 `Demo.swift` 的 `relayDoc`、回的话 ↔ `DemoAccounts.kt`、`Demo.kt`
- 参考节点：`fill_plan` ↔ `router_rb` 的 `--fill-source`（同一套规则；`router_rb` 认中转的节点对不上名字时也按它的 `nkey`）
- `VIRTUAL_IFACE_RE`：bash ↔ `cli/src/cmd/corenet/bind.rs`
