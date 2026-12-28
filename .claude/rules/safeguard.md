---
paths:
  - "cli/src/cmd/cost/guard.rs"
  - "cli/src/cmd/risk/safeguard.rs"
  - "macos/Sources/CcaKit/Protocol/Safeguard.swift"
  - "macos/Sources/CcaKit/Model/SafeguardAlerts.swift"
  - "macos/Sources/CcaApp/Safeguard*.swift"
  - "macos/Tests/ContractTests/SafeguardTests.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Safeguard.swift"
  - "ios/App/Views/SafeguardView.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Safeguard.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Safeguard.kt"
  - "android/app/src/test/kotlin/com/cca/remote/SafeguardTest.kt"
  - "tests/kit/safeguard.rs"
---

# 触发 SafeGuard 的次数和提醒的成对修改

每个 Claude 账号触发 SafeGuard 的次数（今天、本周、本月、历史）和按次数退避的提醒。怎么算一次、停多久、在哪提醒见 docs/dev/risk.md「SafeGuard」；怎么存、怎么和别的设备合计见 docs/dev/cost.md「触发 SafeGuard 的次数」；风控的别的部分见 `risk.md`。

- **不许说的**：不写「违规」「限制」「封号」，不建议换个账号接着发（官方没说过触发多了会怎样）；只提醒，不拦、不问。
- **认哪几行**：Claude Code 写进会话记录的那几种（`guard.rs` 的 `marked`、`step`，改了规矩要改 `COST_BUILD`）↔ `risk/safeguard.rs` 的 `tail_hits`（状态栏看会话记录的末尾）↔ 多账号协作认队员被拦的 `swarm/reply.rs` ↔ `tests/kit/safeguard.rs` 造的行；类别的说法只有 `kind_text` 一份（协作也用它）。
- **存的**：scan.json 的 `guard`（`row_ok`）；`cost/safeguard.json`（`Hits::doc` / `parse`；以前的一直要读得了：只增不减，会话记录删掉以后重算补不回来）↔ PROTOCOL 1 ↔ Mac 的 `CcaWatcher`（照文件名盯）↔ `cca restore` 的备份带着它；同步的 `sg`（`sent`、`sent_ok`）↔ server/README.md「折合金额的密文」。
- **给 App 的**：`Tally::doc`、`Guards::doc` ↔ hello 的 `safeguard`（bash 的 `gui_hello`）↔ PROTOCOL 2.1、2.2 ↔ Mac `Protocol/Safeguard.swift`、`HelloDoc.safeguard` ↔ 夹具 `hello.json`、`state.json`（`Generic.swift` 查不变量）↔ `cca risk safeguard --json`；`gui.rs` 在建议停着时去掉 `use_first`。
- **给手机的**：`status.rs` 的 `guard_of`（`sg`）、`host_of` 的 `safeguard` ↔ remote.md「手机上的账号」↔ CcaRemoteKit / `android/kit` 的 `SafeguardCounts`、`AccountSafeguard`、`HostSafeguard` ↔ 两份 `ccaguest` 的 `statusJSON`、两份 `Demo` ↔ 两份 KitTests ↔ `tests/kit/phone.rs`。
- **通知**：该弹的那几级（`Backoff::alert`）↔ Mac `SafeguardAlerts`、`SafeguardNotifier`、`Texts.safeguardNote` ↔ `status.rs` 的 `slow_down`、`slow_plan`、`slow_note`（没有 `kind`：旧手机解不开新的 `kind`）↔ server/README.md「推送」、push.md ↔ 两份手机的 `SafeguardNote`、`SafeguardText`、`NoteCard`；手机的开关和额度的是同一个（`Pusher.usageNotes`，「额度、SafeGuard 通知」）。
- **字**：Mac `Texts.safeguard…` ↔ iOS `Texts.swift` ↔ Android `AccountTexts.kt` 的同名几个（一字不差）；几点的写法：辅助程序的 `until_text` ↔ Mac `Texts.safeguardPause` ↔ 两份 `SafeguardText.pause`；「触发以后怎么办」：`ADVICE` ↔ 三份 `safeguardHow`；改完开关说的 `switch_text` ↔ 两份 `Texts.manageDone`、两份 `Demo`。
- **开关 `safeguard`**：`risk/settings.rs` 的 `SAFEGUARD`、`reminds`（提醒的地方都经 `Guards::tally` 看它，次数不看）↔ bash `cmd_risk` 的用法和帮助 ↔ `ops.rs` 的 `risk_set` ↔ server/README.md「启动器」↔ 两份 `ManageOp.riskSafeguard`；存在哪、怎么给 App 和手机同 `risk.md` 的「设置项」。
- **页面**：「账号风控」的第二样 `RiskView.safeguard`（Mac）↔ `RiskMode.safeguard`（两份手机）；内容 `SafeguardContent`、账号页的 `SafeguardSection`、总览上的记号（Mac `Employee.safeguardUntil`、`DeskSafeguardMark`）三端同名同样；侧栏、总览那一行的标签见 `risk.md`「一页三样」。
