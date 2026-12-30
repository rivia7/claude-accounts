---
paths:
  - "cli/src/cmd/remote/lan.rs"
  - "cli/src/cmd/remote/link.rs"
  - "cli/src/cmd/remote/far.rs"
  - "cli/src/cmd/remote/attach.rs"
  - "cli/src/cmd/remote/manage.rs"
  - "cli/src/cmd/remote/status.rs"
  - "cli/src/cmd/remote/ops.rs"
  - "cli/src/cmd/remote/vt.rs"
  - "cli/src/cmd/remote/host.rs"
  - "cli/src/cmd/accounts.rs"
  - "cli/src/cmd/codex.rs"
  - "cli/src/cmd/agy.rs"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Lan.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Client.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Attachment.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Crypto.swift"
  - "ios/App/Terminal/TerminalSurface.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Lan.kt"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Client.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/TermView.kt"
  - "android/app/src/main/kotlin/com/cca/remote/LocalNetwork.kt"
  - "macos/Sources/CcaApp/RemoteSessionsPage.swift"
  - "tests/kit/fleet.rs"
---

# 普通屏幕、局域网直连的成对修改

远程会话里让手机拖着看更跟手的两样（4.0.2）：会话不进全屏（普通屏幕），同一个局域网里不经服务器直接连。怎么实现、怎么测见 docs/dev/remote.md「普通屏幕」「局域网直连」；
帧、配对、中转别的成对修改在 `remote.md`，滚动的在 `scroll.md`；写着 CcaRemoteKit 的，`android/kit` 同名的一起改（`android.md`）。

- 开关：config.json 的 `remote_inline`（默认关）、`remote_lan`（默认开）：`manage.rs` 的 `inline_on`、`lan_on` ↔ bash `cmd_remote` 的 `inline)`、`lan)` ↔ `remote list --json` 的
  `inline`、`lan`（PROTOCOL 9.1、9.2）↔ Swift 的 `RemoteDoc`、`RemoteSetting` ↔ `macos/Tests/Fixtures/remote_list.json` ↔ 账号的状态的 `inline`、`lan`（`status.rs`）↔
  CcaRemoteKit 的 `HostStatus.inlineOn`、`lanOn` ↔ MANAGE 的 `inline`、`lan`（`ops.rs` 的 `Op::Inline`、`Op::Lan`）↔ `ManageOp` ↔ server/README.md「启动器」↔ 回归 3e
- 普通屏幕的三种做法（`inline_screen()` ↔ bash 的 `ACC_INLINE` ↔ `py launch-args --inline`）：Claude Code 的 `--settings` 里 `"tui": "default"`（`accounts.rs` 的 `run_args`）、
  Codex 的 `--no-alt-screen`（`codex_launch_args`，`probe.json` 的 `inline` ↔ `tests/setup.sh` 假 codex 的 `codex_alt`）、agy 的 `altScreenMode`（`agy_launch_args`，
  只用它认的 `default`、`always`、`never`）；远程启动的会话总是：`CCA_REMOTE_HOSTED`（launch.md）
- 回放分段：HELLO 的标志 8 `FLAG_SIZED`、`PAST` 0x1f（`local.rs`）↔ `vt.rs` 的 `Ring` 的段、`host.rs` 的 `replay_past` ↔ `bridge` 原样转 ↔ server/README.md「两头之间的通道」↔
  `kit/relay.rs` 的 `Reader`（`<PAST 列 行>`）↔ CcaRemoteKit 的 `Frame.sized`、`Frame.past`、`pastPart`、`Attachment.onPast` ↔ iOS `TerminalSession` 的 `pending`、
  `SizedTerminalView.past` ↔ Android `TerminalSession` 的 `pending`、`TermView` 的 `sinkFn` 和页面的 `P`（排进 xterm.js 的写队列：`tests/android_term.mjs`）；回滚的行数：iOS、Android（`term.js`）5000 ↔ Mac 10000 ↔ docs/dev/remote.md
- 局域网直连的说明：`far.rs` 的 `dir_doc` 写的 `lan`、`lan_of` 读、`lan::MAX_ADDRS`（4）↔ server/README.md「会话的说明」↔ CcaRemoteKit 的 `SessionInfo.lan`、`lanMax`、
  `dirOpen` ↔ `tests/kit/phone.rs` 的 `dir` 里的 `lan`（和 `far.rs` 测试的同一份）↔ KitTests；地址变了再报说明的间隔 `ALIAS_GAP`；会话共享的没有这一项、不直接连（`share.md`）
- 直接连的那一段：没有开场白；宿主先读完 hello（`lan.rs` 的 `read_hello`：`crypto::HELLO_LEN`、开头 `CR 01 VER`、`HELLO_WAIT`、`PENDING_MAX`），认得配对、有名额才分子进程
  （`link.rs` 的 `Link::direct`、`room`，另算的名额 `DIRECT_PER_10S`、`YOUNG_FOR` ↔ 握手的总时限 `relay::HOST_WAIT` ↔ `lan_direct` 里握手说不完的那一段；
  分子进程时关掉的 fd：`closing`）↔ `relay.rs` 的 `handshake_host_from`、`handshake_viewer_in` ↔ server/README.md「局域网直连」↔
  `kit/relay.rs` 的 `SpecPeer::attach_direct` ↔ CcaRemoteKit `Link` 的 `Route.direct`、`Lan.dial`（握完手以前关掉的不交出去：`Gate`）
- 接入以前要有地址：手机列会话时记下的 `RemoteClient` 的 `lans`（启动器记一个空的），还没列到的先只列那一台（`learn`：列到了没有它说 `no_session` ↔
  `Attachment` 的 `fresh` 接着问）↔ `start.rs` 的 `fresh`（`cca remote launch` 等列到了才接）
- 同一个网段、先试哪几个：`lan.rs` 的 `near`（虚拟网卡不算、掩码是 0 不算）、`lan_addrs`（私有地址、`NOT_LAN`、`virtual_iface`）↔ `Lan.swift` 的 `ifaces`（`en`、`bridge`、`lo`）↔ `Lan.kt` 的 `prefixes`、
  `near`、`candidates`；等多久、没成以后多久不再试：`CONNECT_WAIT`、`HANDSHAKE_WAIT`、`SKIP_AFTER_MISS` ↔ `Lan.wait`、`Lan.skipAfterMiss`
- 防火墙：`firewall_on`、`firewall_said_on`（macOS 的 `socketfilterfw`，认不出的算开着）、`FIREWALL_AGAIN` ↔ `tests/remote_relay.rs` 的 `lan_direct` 里假的 `socketfilterfw` ↔
  Mac App 开关下面的那句话
- 直接连上了的说法：`attach.rs` 的「在同一个局域网里：直接连上了，不经服务器中转」↔ iOS、Android 终端菜单的「局域网直连」「经服务器中转」（`TerminalLink.direct`、`Attachment.direct`）↔
  两份 ccaguest 的 `direct`；手机本地网络的权限：`ios/cca.xcodeproj` 里两处 `NSLocalNetworkUsageDescription` ↔ Android 的 `ACCESS_LOCAL_NETWORK`（清单、
  `tests/android_kit.rs` 的 `PERMISSIONS`、`box.sh` 的 `APK_PERMISSIONS`；没同意时不直接连、问一次：`RemoteClient.lanAllowed` / `lanWanted` ↔ `LocalNetwork`，Android 才有）
- 测试的开关 `CCA_REMOTE_LAN`（`lan.rs` 的 `wanted_addrs`）↔ `tests/kit/fleet.rs` 的 `Device::new` 设成空的（别的用例都经服务器）↔ `lan_direct`、`lan_direct_from_the_phone`、
  `a_phone_launches_a_session` 换成 127.0.0.1（起的会话经 `launch.rs` 的 `KEEP_ENV` 带着它 ↔ `tests/remote_launch.rs` 核对）
