---
paths:
  - "cli/src/cmd/risk/**"
  - "macos/Sources/CcaKit/Protocol/Risk.swift"
  - "macos/Sources/CcaKit/Protocol/Cemetery.swift"
  - "macos/Sources/CcaApp/RiskPage.swift"
  - "macos/Sources/CcaApp/CemeteryPage.swift"
  - "macos/Sources/CcaApp/RiskSection.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Risk.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Cemetery.swift"
  - "ios/App/Views/RiskView.swift"
  - "ios/App/Views/CemeteryView.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Risk.kt"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Cemetery.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Risk.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Cemetery.kt"
---

# 账号风控与封号防连坐的成对修改

官方账号三层风控评分、同工具关联图谱、启动前 6 级拦截与 30 天封号墓碑防连坐（三种工具都做，默认只查 Claude；第三方 API 账号豁免）。设计细节与算法见 `docs/dev/risk.md`。

- **给用户看的说法（docs/dev/risk.md「叫法」的表：内部的词不上界面）**：
  `cli/src/cmd/risk/*.rs` 说的话、`cca` 的帮助和 `risk_preflight` ↔ Mac `Texts.risk*`、`RiskPage.swift`、`RiskSection.swift`、`Guide.swift` ↔ iOS `Texts.swift`、`RiskView.swift` ↔ Android `AccountTexts.kt`、`LaunchTexts.kt`、`Risk.kt`（和 iOS 一字不差）↔ 两份手机的 `Demo`（照 cca 说的写）↔ `tests/risk.rs`、`RiskTests.swift`、`LaunchManageTest.kt` 比对的那几句 ↔ 两份 README。
- **设置项（`config.risk` / `risk_settings`）**：
  `cli/src/cmd/risk/settings.rs`（`INT_KNOBS`：`cooldown`、`travel`、`quarantine`，`intercept`，和 `WATCH`：哪种工具的账号查，默认只有 `claude`；用到打分、标签、拦截的新地方先看 `RiskSettings::watches`，平时的一份用 `model::watched_report`）↔ `macos/PROTOCOL.md` 2.2 `config.risk` ↔ `macos/Sources/CcaKit/Protocol/Risk.swift`（`RiskSettings`）↔ `cli/src/cmd/remote/status.rs`（`risk_settings`）↔ `ios/CcaRemoteKit/Sources/CcaRemoteKit/Risk.swift` 与 `android/kit/.../Risk.kt`（`HostRiskSettings`）↔ 两份 `ccaguest` 的 `riskSettingsJSON` ↔ 两份手机 `Demo` 的 `riskSettingsDoc` ↔ `tests/kit/phone.rs`。
- **单号风控与关联图谱快照**：
  `cli/src/cmd/risk/model.rs`（`account_gui_doc`、`tool_gui_doc`）↔ `cli/src/cmd/gui.rs`（`accounts[].risk`、顶层 `risk`、`_gui hello` 的 `features.risk`）↔ `macos/PROTOCOL.md` 2.1 / 2.2 / 9.9 ↔ `macos/Sources/CcaKit/Protocol/Risk.swift` ↔ `cli/src/cmd/remote/status.rs`（`acct_risk_of`、`host_risk_of`：邮箱、IP、路径绝不放上手机，账号换成按配对算的 16 位编号）↔ iOS / Android `AccountRisk`、`HostRisk` ↔ 两份 `ccaguest`（`accountRiskJSON`、`hostRiskJSON`）。
- **高信噪比与推荐联动**：
  低、中风险账号在 `cca ls`（`cli/src/cmd/accounts.rs`）、总览卡片（Mac `DeskCard`、iOS `AccountsView`、Android `Overview.kt`）与手机桌面小组件（`Glance`）**不显示**风控标签；仅 `needs_warning`（高风险 ≥ 70、封禁、疑似封禁、≥ 70% 高危关联簇）展示短标签并压掉 `useFirst`。注意 Android `Overview.kt` 的 `deskLabel` 里 `账号风控：…` 必须排在 `模型检测` 前面（单元测试断言 `模型检测` 在句尾），`AccountDetail.kt` 的 `"risk"` 节必须排在 `"fingerprint"` 后面（保持 `costIndex` 与 `fingerprintIndex` 不变）。
- **启动前拦截与远程启动 `risk_confirm` / `risk_blocked`**：
  bash `cca` 的 `risk_preflight`（与 `coffee_check` 并行起 `py risk-view-fetch`；`tests/isolation_{apps,browser}.rs` 里有它的替身）↔ `cli/src/cmd/risk/preflight.rs` ↔ `macos/PROTOCOL.md` 4.6 题号表（`consent.risk_*`）↔ `cli/src/cmd/remote/launch.rs` / `start.rs`（LAUNCH 的 `"g"`，LAUNCHED 的 `"risk_confirm"` 与 `"risk_blocked"`）↔ `server/README.md`「启动器」↔ Mac `RemoteLaunch.swift` + iOS / Android `LaunchAsk.grantOK`、`LaunchRiskPrompt`、`LaunchResult.riskConfirm` / `RiskConfirm` ↔ 两份 `ccaguest` `launch --grant`。
- **远程管理与命令行操作**：
  bash `cmd_risk` ↔ `cli/src/cmd/risk/mod.rs`（`set`、`unmute`、`banned`、`unban`；评分加了新的一条、要用命令处理的，命令写进 `model.rs` 的 `factor_cmd`，不写进 `advice`）↔ `cli/src/cmd/remote/ops.rs`（MANAGE 的 `risk_set`、`risk_unmute`、`risk_ban`、`risk_unban`）↔ `server/README.md` ↔ iOS / Android `ManageOp` 与 `Texts.manageWhat` / `manageDone` ↔ 两份 `ccaguest` `manage`。
- **Team 双通道加密同步与隐私防护**：
  `cli/src/cmd/risk/sync.rs`（`cca-risk-beacon-v1`、`cca-risk-v1`、`cca-risk-tomb-v1`）↔ `cli/src/server/wire.rs` & `store/presence.rs`（`units[aid].beacon` 透传）↔ `server/README.md`；`~/.cca/risk/**` 必须留在 `cli/src/cmd/accounts.rs` 的 `CCA_DIR_PRIVATE`（`guard.rs` 的测试、回归的 `P1=`、docs/dev/isolation.md）及 `cca` `cmd_restore` 的 `--exclude` 名单中。
- **「账号风控」一页两样（风险检测、Claude 墓碑，标题下面切换，记着上次看的；只有一样时就是它）**：
  Mac `AppModel.riskView`、`RiskPage.swift`、`Texts.riskSidebarSubtitle` ↔ iPhone `RiskMode`、`AppModel.riskModeShown`、`RiskView.swift`、`Texts.riskEntry` ↔ Android 的同名几样（`Pages.kt`、`AppModel.kt`、`Risk.kt`、`AccountTexts.kt`）；切换上的字三端一样。
- **Claude 墓碑（docs/dev/risk.md「Claude 墓碑」；只算 Claude 的官方账号）**：
  `cli/src/cmd/risk/cemetery.rs`（`build_claude_cemetery`、`summary` 的键）↔ `store.rs` 的 `PAST_KEYS`（`past_of` 算、`mark_account_banned` 记、`sync.rs` 只传给给它的那个 Team、`keep_aged` 留）、补标记的 `late`（`mark_left_banned` 记、`all_active_tombstones` 去掉、`tomb_doc` / `tombs_in` 另放一个列表）和 `cost.rs` 的 `used`（`cost_used` ↔ `CostView::spent`）↔ `cca` 的帮助、`_gui hello` 的 `"cemetery":1`、`gui.rs` 顶层的 `cemetery` ↔ `macos/PROTOCOL.md` 2.1 / 2.2 ↔ Mac `Protocol/Cemetery.swift`、`CemeteryPage.swift`、`Texts.cemetery*`、夹具 `state.json`（`Generic.swift`、`RiskTests.swift`）↔ `status.rs` 的 `cemetery_for`、`host_cemetery_of`（没有邮箱、账号表的键；在用的不给用了多久：内容一直变就一直重新上传）↔ iOS / Android `HostCemetery`、`CemeteryView.swift` / `Cemetery.kt`、`Texts.cemetery*`（照 Mac，两份手机一字不差）↔ 两份 `Demo` 的 `hostCemeteryDoc`、两份 `ccaguest` 的 `hostCemeteryJSON`、`KitTests`。
  给不在账号表里的补标记：`mod.rs` 的 `left_account`、`mark_left`（说的那几句）↔ Mac `markGoneBanned`、`Texts.cemeteryMarkDetail` ↔ iOS / Android `Texts.cemeteryMarkAsk`、`RiskBan` 带 `retired` 那一项的 `id`（`status.rs` 的 `tomb_tag`、`left_seen` ↔ `ops.rs` 的 `left`）↔ 两份 `Demo` 的 `riskGone`。
