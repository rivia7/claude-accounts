---
paths:
  - "cli/src/cmd/remote/manage.rs"
  - "cli/src/cmd/remote/attach.rs"
  - "cli/src/cmd/remote/far.rs"
  - "cli/src/cmd/remote/link.rs"
  - "cli/src/cmd/remote/host.rs"
  - "macos/Sources/CcaKit/Protocol/Remote.swift"
  - "macos/Sources/CcaApp/RemoteSessionsPage.swift"
  - "ios/CcaRemoteKit/**"
  - "ios/App/Views/TerminalScreen.swift"
  - "ios/App/Views/SessionsView.swift"
  - "ios/tools/ccaguest/**"
  - "android/kit/**"
  - "android/guest/**"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Sessions.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/TerminalScreen.kt"
  - "tests/remote_relay.rs"
  - "tests/remote_launch.rs"
  - "tests/remote_host.rs"
  - "tests/kit/phone.rs"
---

# 结束会话的成对修改

结束一个远程会话（等于关掉它的终端）：这台机器上的 `cca remote end`，配对过的机器上的 `cca remote end 编号` 和 Mac App 的「结束…」，手机上的「结束会话」。
能操作的配对结束得了终端里起的、远程启动的会话（终端里起的 2026-12-09 起；4.0.17 及以前的宿主只给远程启动的）。怎么实现、怎么测见 docs/dev/remote.md「结束一个会话」；
帧、配对别的成对修改在 `remote.md`，远程启动的在 `launch.md`；写着 CcaRemoteKit 的，`android/kit` 同名的一起改（`android.md`）。

- 线上的：`far.rs` 的 `dir_doc` 给的 `end`（能操作的配对）↔ `link.rs` 的 `bridge` 放行 `END` 的条件（能操作的配对、说过 HELLO 的；会话共享给的不放：`share.md`）↔ `host.rs` 的 `end`（只看的说了不算）↔
  server/README.md「会话的说明」「两头之间的通道」↔ CcaRemoteKit 的 `SessionInfo.canEnd`、`Attachment.end`、`Frame.end` ↔ 两份 ccaguest 的 `attach --end` ↔
  `tests/kit/phone.rs` 的 `session_ends`、`a_phone_launches_a_session`、`tests/remote_launch.rs`（只看的硬发 `END`）、`remote_relay.rs` 的 `the_other_implementation_and_what_the_host_enforces`（没说 HELLO 的、只看的硬发 `END`）
- 命令：辅助程序 `remote-end`（`manage.rs` 的 `cmd_remote_end`：这台机器上的；对不上时 `attach.rs` 的 `end_far`：参数、`--show` 那一行、退出码 64～67）↔
  bash `cmd_remote` 的 `end)`（`consent remote_end`）↔ PROTOCOL 4.2、9.2 ↔ `tests/remote_host.rs` 的 `end_a_session`、`tests/remote_relay.rs` 的 `ends_from_the_other_machine`、回归 3e
- 列表：`Far.end` ↔ `remote list --json` 的 `can_end`（`manage.rs` 的 `list_doc`、`far_entry`）↔ PROTOCOL 9.1 ↔ Swift 的 `RemoteSession.canEnd`、`AppModel.canEndRemote` ↔
  `macos/Tests/Fixtures/remote_list.json`、`RemoteTests.swift`；等多久：`CcaClient` 的 `.remoteEnd` ↔ PROTOCOL 开头的超时（`end_far` 等 `EXIT` 的 `END_GRACE` 加 15 秒比它短）
- 问的那一句：iOS 的 `Texts.endSessionWarning` ↔ Android 的 `Texts.endSessionWarning`（一字不差）；Mac App 照 cca 的同意事件问（bash `end)` 里 `consent` 的那几句）
- 多账号协作：结束领队就是结束整个协作（队员一起结束，docs/dev/swarm.md「手机上结束协作」）：问的那一句里说（两个手机的 `endSessionWarning`、
  `manage.rs` 的 `swarm_tail`：这台机器上的和 `end_far` 的 `--show` 那一行都接上它）↔ `tests/swarm.rs` 的 `limits_and_asks_stop_the_turn`；别的成对修改在 `swarm.md`
