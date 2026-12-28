---
paths:
  - "cli/src/cmd/risk/cemetery.rs"
  - "cli/src/cmd/risk/cemetery/**"
  - "cli/src/cmd/risk/marks.rs"
  - "macos/Sources/CcaKit/Protocol/Cemetery.swift"
  - "macos/Sources/CcaApp/CemeteryPage.swift"
  - "macos/Tests/ContractTests/CemeteryTests.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Cemetery.swift"
  - "ios/App/Views/Cemetery*.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Cemetery.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Cemetery*.kt"
  - "android/app/src/test/kotlin/com/cca/remote/CemeteryTest.kt"
---

# 「Claude 墓碑」的成对修改

账号能用多久、哪些被封了、花了多少，按套餐、按来源对比；只算 Claude 的官方账号。怎么算、那张夜景画的是什么见 docs/dev/risk.md「Claude 墓碑」；说法、风控的别的部分见 `risk.md`。

- **统计**：`cemetery.rs`（`build_claude_cemetery`、`summary` 的键）↔ `store.rs` 的 `PAST_KEYS`（`past_of` 算、`mark_account_banned` 记、`sync.rs` 只传给给它的那个 Team、`keep_aged` 留）和 `cost.rs` 的 `used`（`cost_used` ↔ `CostView::spent`）↔ `cca` 的帮助、`_gui hello` 的 `"cemetery":1`、`gui.rs` 顶层的 `cemetery` ↔ `macos/PROTOCOL.md` 2.1 / 2.2 ↔ Mac `Protocol/Cemetery.swift`、`CemeteryPage.swift`、`Texts.cemetery*`、夹具 `state.json`（`Generic.swift`、`RiskTests.swift`、`CemeteryTests.swift`）↔ `status.rs` 的 `cemetery_for`、`host_cemetery_of`、`cemetery_stats`、`cemetery_groups`（没有邮箱、账号表的键；在用的不给用了多久：内容一直变就一直重新上传）↔ iOS / Android `HostCemetery`、`CemeteryView.swift` / `Cemetery.kt`、`Texts.cemetery*`（照 Mac，两份手机一字不差）↔ 两份 `Demo` 的 `hostCemeteryDoc`、两份 `ccaguest` 的 `hostCemeteryJSON`、`KitTests`。
- **补标记**（移出、删除的账号后来被封）：`late`（`store.rs` 的 `mark_left_banned` 记、`all_active_tombstones` 去掉、`tomb_doc` / `tombs_in` 另放一个列表）、`mod.rs` 的 `left_account`、`mark_left`（说的那几句）↔ Mac `markGoneBanned`、`Texts.cemeteryMarkDetail` ↔ iOS / Android `Texts.cemeteryMarkAsk`、`RiskBan` 带 `retired` 那一项的 `id`（`status.rs` 的 `tomb_tag`、`left_seen` ↔ `ops.rs` 的 `left`）↔ 两份 `Demo` 的 `riskGone`。
- **分组**：`cemetery.rs` 的 `PLAN_GROUPS`、`SOURCE_GROUPS`（编号、名字、哪几组一直有）↔ PROTOCOL 2.2 的 `by_plan`、`by_source`、`plan_group` ↔ `status.rs` 的 `plans`、`sources` ↔ Mac `CemeteryPlan`、`CemeterySource` ↔ iOS / Android `HostCemetery.Axis`、`MarkItem` ↔ 三份 `Texts.cemeteryGroupName` ↔ `cemetery/show.rs`。
- **标记套餐、来源、属于哪个 Team**：`marks.rs`（能标成什么、`local.json` 的 `marks`、后标的为准）↔ `sync.rs` 里单独的一个列表 `marks`（旧版不认）↔ `mod.rs` 的 `cmd_risk_mark`（说的话、什么时候 `unsupported`）↔ `cca` 的 `cmd_risk`、帮助 ↔ PROTOCOL 2.2、4.1 的 `risk_mark` ↔ Mac `CcaCommand.riskMark`、`AppModel.markCemetery` ↔ `ops.rs` 的 `Op::RiskMark`（照编号找：在用的 `find`，封了、还在账号表里的 `buried`，不在了的 `left`，只有记录的 `stranger` ↔ `status.rs` 的 `host_cemetery_of` 给的 `id`）↔ `server/README.md` ↔ iOS / Android `ManageOp` 的同名一个、`AppModel.markCemetery`（排着队一个一个请）、`Texts.manageWhat` / `manageDone` ↔ 两份 `ccaguest` 的 `manage … risk_mark`、两份 `Demo` ↔ `tests/kit/phone.rs`、`tests/risk.rs`。
- **属于哪个 Team**（cca 看不出来的才选）：`cemetery.rs` 的 `left_of`（`team`、`team_open`）、`settle_teams`，`marks.rs` 的 `set_team`、`store.rs` 的 `follow_team` / `withdrawn_from`、`sync.rs` 的 `tomb_doc`（哪几样只传给给它的那个 Team ↔ `store.rs` 的 `giver` 照它认别的设备标记的是哪个 Team 给的）↔ PROTOCOL 2.2 的 `team`、`team_markable`、`teams` ↔ Mac `CemeteryMarkItem.team`、`StateCemetery.pickedTeam` / `teamless` ↔ `status.rs` 的 `team_pick`（手机只有 `this` / `unknown`，不给别的 Team 的名字）↔ `ops.rs` 的 `this` ↔ iOS / Android `HostCemetery.TeamPick`、`MarkItem.team`、`Texts.cemeteryTeamless`。
- **什么时候同步**：`sync.rs` 的 `changed`（刚标记、撤销的）、`sync_kick` / `sync_poll`（`cca risk`、会话结束，别处都经 `presence.rs` 的 `records_kick`，和额度、模型检测的结果一起起）↔ `CcaWatcher.swift` 看 `risk/` 的哪几个文件、PROTOCOL 1。
- **夜景**：`ios/App/Views/` 的 `CemeteryScene.swift`（摆在哪儿）、`CemeteryArt.swift`（画）、`CemeteryCard.swift`（叠、写字、点了哪一样）Mac 和 iPhone 用同一份（`macos/build.sh`、`macos/test.sh`）↔ Android `ui/` 的同名三份：数、画的先后、骰子（星星、草的位置）都一样；排法的规矩两边各查一遍：`CemeteryTests.swift` 的 `sceneLayout` ↔ `CemeteryTest.kt`。在用的灯照整小时摆（三个 App 都是：不然每更新一次整张重摆）。
- **夜景里会动的**（星星、烛火、灯、雾、流星）多大、多快、错开多少：`CemeteryArt.swift` 的 `NightStars`、`NightGlow`、`NightLights`、`drift` ↔ `CemeteryArt.kt` 的 `drawTwinkle`、`NightLights`、`drawMeteor`、`drift`；怎么走各是各的：`LayerStage.swift` 交给系统的渲染进程，Android 的 `Stage.kt` 照一个钟自己贴小图（总览的插画也用这两份）。
- **「分组对比」的卡片**：多宽才放两张、三张，名字和个数写不写一行：iOS、Mac 共用的 `EvenGrid`（`Layouts.swift`；最窄多宽写在用它的地方）、两边各写的 `CemeteryGroupCard.wide`（Mac 的宽一些）↔ Android `cemeteryColumns`、`CARD`、`CARD_WIDE`。
