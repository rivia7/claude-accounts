---
paths:
  - "cli/src/cmd/risk/**"
  - "macos/Sources/CcaKit/Protocol/Risk.swift"
  - "macos/Sources/CcaApp/RiskPage.swift"
  - "macos/Sources/CcaApp/RiskSection.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Risk.swift"
  - "ios/App/Views/RiskView.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Risk.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Risk.kt"
---

# 账号风控与封号防连坐的成对修改

官方账号三层风控评分、同工具关联图谱、启动前 6 级拦截与 30 天封号墓碑防连坐（三种工具都做，默认只查 Claude、只打分，启动前不问；第三方 API 账号豁免）。设计细节与算法见 `docs/dev/risk.md`。

- **给用户看的说法（docs/dev/risk.md「叫法」的表：内部的词不上界面）**：
  `cli/src/cmd/risk/*.rs` 说的话、`cca` 的帮助和 `risk_preflight` ↔ Mac `Texts.risk*`、`RiskPage.swift`、`RiskSection.swift`、`Guide.swift` ↔ iOS `Texts.swift`、`RiskView.swift` ↔ Android `AccountTexts.kt`、`LaunchTexts.kt`、`Risk.kt`（和 iOS 一字不差）↔ 两份手机的 `Demo`（照 cca 说的写）↔ `tests/risk.rs`、`RiskTests.swift`、`LaunchManageTest.kt` 比对的那几句 ↔ 两份 README。
- **设置项（`config.risk` / `risk_settings`）**：
  `cli/src/cmd/risk/settings.rs`（`INT_KNOBS`：`cooldown`、`travel`、`quarantine`，`INTERCEPT`：启动前问不问，默认不问，和 `WATCH`：哪种工具的账号查，默认只有 `claude`；用到打分、标签的新地方先看 `RiskSettings::watches`，平时的一份用 `model::watched_report`，启动前问什么、提示什么的看 `RiskSettings::asks`；打分不看 `intercept`；`safeguard`：触发 SafeGuard 以后提不提醒，见 `safeguard.md`）↔ `macos/PROTOCOL.md` 2.2 `config.risk` ↔ `macos/Sources/CcaKit/Protocol/Risk.swift`（`RiskSettings`）↔ `cli/src/cmd/remote/status.rs`（`risk_settings`）↔ `ios/CcaRemoteKit/Sources/CcaRemoteKit/Risk.swift` 与 `android/kit/.../Risk.kt`（`HostRiskSettings`）↔ 两份 `ccaguest` 的 `riskSettingsJSON` ↔ 两份手机 `Demo` 的 `riskSettingsDoc` ↔ `tests/kit/phone.rs`。
- **单号风控与关联图谱快照**：
  `cli/src/cmd/risk/model.rs`（`account_gui_doc`、`tool_gui_doc`）↔ `cli/src/cmd/gui.rs`（`accounts[].risk`、顶层 `risk`、`_gui hello` 的 `features.risk`）↔ `macos/PROTOCOL.md` 2.1 / 2.2 / 9.9 ↔ `macos/Sources/CcaKit/Protocol/Risk.swift` ↔ `cli/src/cmd/remote/status.rs`（`acct_risk_of`、`host_risk_of`：邮箱、IP、路径绝不放上手机，账号换成按配对算的 16 位编号）↔ iOS / Android `AccountRisk`、`HostRisk` ↔ 两份 `ccaguest`（`accountRiskJSON`、`hostRiskJSON`）。
- **高信噪比与推荐联动**：
  低、中风险账号在 `cca ls`（`cli/src/cmd/accounts.rs`）、总览卡片（Mac `DeskCard`、iOS `AccountsView`、Android `Overview.kt`）与手机桌面小组件（`Glance`）**不显示**风控标签；仅 `needs_warning`（高风险 ≥ 70、封禁、疑似封禁、≥ 70% 高危关联簇）展示短标签并压掉 `useFirst`。注意 Android `Overview.kt` 的 `deskLabel` 里 `账号风控：…` 必须排在 `模型检测` 前面（单元测试断言 `模型检测` 在句尾），`AccountDetail.kt` 的 `"risk"` 节必须排在 `"fingerprint"` 后面（保持 `costIndex` 与 `fingerprintIndex` 不变）。
- **启动前拦截与远程启动 `risk_confirm` / `risk_blocked`**：
  bash `cca` 的 `risk_preflight`（与 `coffee_check` 并行起 `py risk-view-fetch`；`tests/isolation_{apps,browser}.rs` 里有它的替身）↔ `cli/src/cmd/risk/preflight.rs` ↔ `macos/PROTOCOL.md` 4.6 题号表（`consent.risk_*`）↔ `cli/src/cmd/remote/launch.rs` / `start.rs`（LAUNCH 的 `"g"`，LAUNCHED 的 `"risk_confirm"` 与 `"risk_blocked"`；授权的样子 `grant_ok`、`wire_scope`；`start.rs` 的 `RiskPrompt::event` 和 bash 的 `consent_choose` 记的一个样子，少了 `grant` Mac App 不问 ↔ `macos/Tests/Fixtures/events_remote_launch.jsonl` ↔ `tests/remote_launch.rs`、`RemoteLaunchTests.swift`）↔ `server/README.md`「启动器」↔ Mac `RemoteLaunch.swift` + iOS / Android `LaunchAsk.grantOK`、`LaunchRiskPrompt`、`LaunchResult.riskConfirm` / `RiskConfirm` ↔ 两份 `ccaguest` `launch --grant`。没人看着的（并行评审、iPhone 登录辅助）不问：`review-record.md`。
- **远程管理与命令行操作**：
  bash `cmd_risk` ↔ `cli/src/cmd/risk/mod.rs`（`set`、`unmute`、`banned`、`unban`；评分加了新的一条、要用命令处理的，命令写进 `model.rs` 的 `factor_cmd`，不写进 `advice`）↔ `cli/src/cmd/remote/ops.rs`（MANAGE 的 `risk_set`、`risk_unmute`、`risk_ban`、`risk_unban`）↔ `server/README.md` ↔ iOS / Android `ManageOp` 与 `Texts.manageWhat` / `manageDone` ↔ 两份 `ccaguest` `manage`。
- **Team 双通道加密同步与隐私防护**：
  `cli/src/cmd/risk/sync.rs`（`cca-risk-beacon-v1`、`cca-risk-v1`、`cca-risk-tomb-v1`）↔ `cli/src/server/wire.rs` & `store/presence.rs`（`units[aid].beacon` 透传）、`store/sync.rs` 的 `cost_sync`（一次回多少、照什么先后 ↔ `fetch_rest` 接着要）↔ `server/README.md`；`~/.cca/risk/**` 必须留在 `cli/src/cmd/accounts.rs` 的 `CCA_DIR_PRIVATE`（`guard.rs` 的测试、回归的 `P1=`、docs/dev/isolation.md）及 `cca` `cmd_restore` 的 `--exclude` 名单中。
- **「账号风控」一页三样（风险检测、SafeGuard、Claude 墓碑，标题下面切换，记着上次看的；只有一样时就是它）**：
  Mac `AppModel.riskView`、`RiskPage.swift`、侧栏那一行 `RiskSidebarRow`（`RiskMark`、`Texts.riskSidebarSubtitle`、右边的标签）↔ iPhone `RiskMode`、`AppModel.riskModeShown`、`RiskView.swift`、总览那一行 `MachineRisk`（`AccountsView.swift`；`RiskMark`、`Texts.riskEntry`、`riskEntryTag`、`HostStatus.riskHigh`）↔ Android 的同名几样（`Pages.kt`、`AppModel.kt`、`Risk.kt`、`Overview.kt`、`Marks.kt`、`AccountTexts.kt`）；切换上的、那一行的字三端一样。
- **Claude 墓碑**：成对修改在 `cemetery.md`（统计、补标记、分组、标记套餐和来源、夜景）；封号记录、标记和撤销封号还是这里管。**SafeGuard**：在 `safeguard.md`。
