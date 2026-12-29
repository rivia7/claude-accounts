---
paths:
  - "cli/src/server/entry.rs"
  - "cli/src/server/entry/**"
  - "cli/src/cmd/team/route.rs"
  - "cli/src/cmd/team/admin/entry.rs"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Route.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Route.kt"
---

# Team 的入口的成对修改

入口：另一台机器上只转连接的小程序（`cca-core team-entry`），连不上 Team 的服务器、连得上它的设备经它走。怎么实现、怎么测见 docs/dev/team.md「入口」；
Team 别的成对修改在 `team.md`，远程会话的在 `remote.md`，手机的在 `phone-accounts.md`、`android.md`、`android-app.md`。只改 bash 的 `team_entry*` 时自己先读这一份。

- 入口对服务器说的那一行、`team_entries`（线上的格式）：server/README.md「入口」↔ `cli/src/server/entry.rs`、`relay.rs` 的 `entry_line` / `entry_check` / `hand_api`、`wire.rs` 的 `entry_line` ↔
  `tests/kit/spec.rs` 的 `EntryKey`、`entry_open`（照文档独立写的）↔ `tests/remote_relay.rs` 的 `the_entry_line_by_the_spec`
- 上限：`route::ALT_MAX` ↔ 服务端的 `MAX_TEAM_ENTRIES` ↔ CcaRemoteKit、`android/kit` 的 `Routes.altMax`；入口连服务器等多久（`pipe.rs` 的 `Knobs`）比 `remote/relay.rs` 的 `dial` 等的短
- 服务端的级别 5 只有 `cca team entry` 的管理员那几样要：`SERVER_NEED` 不跟着加（`admin/entry.rs` 的 `post` 遇到 404 说先更新服务器）
- 安装脚本的入口模式（`server/hub-install.sh` 的 `--entry-to`、服务名 `cca-entry-<编号的前 8 位>`、`.env` 的 `CCA_ENTRY_TO`、`data/entry.key`）↔ `cmd/hub/deploy.rs` 的 `entry_install` / `entry_uninstall` ↔
  `admin/entry.rs` 的 `svc_of` ↔ `tests/kit/hubbox.rs`（假服务器照样起 `team-entry`）、`tests/kit/server.rs` 的 `entry_argv`
- 命令：bash 的 `team_entry*`、`TEAM_ENTRY_USAGE` ↔ 辅助程序 `team-entries`（各样的 stdout、原因码写在 `admin/entry.rs` 各自的函数上）；同意项 `team_entry_rm`、题号 `team.entry_use`、
  结果 `team_entry_added` / `team_entry_removed` / `team_entry_used`、提醒 `team_entry_reach` / `team_entries_stale`：`cca` ↔ PROTOCOL 4.2、4.6、4.14 ↔ Swift 的 `Codes.swift` ↔ 回归 11b3d
- 给 App 的：`admin/entry.rs` 的 `listing_doc` / `view`、`team_rows` 的 `entries` / `via` ↔ PROTOCOL 4.14「入口」↔ Swift 的 `Protocol/Team.swift`（`TeamEntries`）↔
  `macos/Tests/Fixtures/state.json`、`team_devices.json`、三份 `flow_team_entry_*.flow` ↔ 回归 11b3d 存的 `$T/guifx4`
- 设备怎么知道入口：配置的 `server.alt`（`doc_problems` 照 `route::alt_ok`）↔ 同步时写进 team.json 的 `alt`（`core/team.rs` 的 `Team::alt`）；邀请的 `a`（`doc.rs`）↔ server/README.md 的邀请；
  配对链接的 `a=`（`pair.rs` 的 `link_of`、`LINK_ALT`）↔ 两份 `PairInvite` ↔ docs/dev/ios.md「二维码里的链接」
- 走哪个地址的规矩（先后、歇多久、记录的样子）：`route.rs` ↔ `Route.swift` ↔ `Route.kt`，三处的测试是同一组数（`ios/Tests/KitTests`、`KitTests.kt` 的「入口」那几项）；
  请求什么时候换地址：`presence.rs` 的 `hub_curl`（`curl_once` 的 `-w` 那一行 ↔ `tests/kit/fleet.rs` 记录 curl 的 `sent`）↔ 两份 `Requester.post`；
  数据端口：`remote/relay.rs` 的 `dial`（6 秒、`DIAL_BUDGET`）↔ 两份 `Link` 的 `dialWait`、`dialBudget` ↔ `Listen.kt` 的 `Listener`
- 放给手机的：`status.rs` 的 `team_of`（`entries`、`via`、`ENTRY_TEXT`）↔ docs/dev/remote.md「手机上的账号」↔ 两份 `HostTeam` ↔ 两份 ccaguest 的 `statusJSON`、`paths` ↔ 两份演示数据 ↔
  `tests/kit/phone.rs` 的 `a_phone_behind_an_entry`；手机记着的那一份（`net <地址>`，`Client` 的 `setEntries`、`paths`、`forgetNet`）两边同名
- 字：Mac 的 `Texts.teamEntries` ↔ iOS `CostTexts.swift` ↔ Android `ui/CostTexts.kt` 的同名一句（手机上是「这台电脑」）；`Texts.peerEntry` iOS ↔ Android（`Backend.paths` 两边都有）；
  入口那一行的状态：bash `team_entry_ls` 说的 ↔ Mac 的 `Texts.teamEntryLine`
