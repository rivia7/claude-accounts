---
paths:
  - "cli/src/cmd/fingerprint/**"
  - "tests/tool/fake/fp.rs"
  - "macos/Sources/CcaKit/Protocol/Fingerprint.swift"
  - "macos/Sources/CcaApp/FingerprintSection.swift"
  - "macos/Tests/Fixtures/fingerprint.json"
  - "docs/dev/fingerprint.md"
---

# 模型检测的成对修改

模型检测（查「降智」，`cca [codex|agy] fingerprint`）。怎么实现、怎么测见 `docs/dev/fingerprint.md`；手机上的账号、远程管理另见 `phone-accounts.md`、`launch.md`；下面 iOS、CcaRemoteKit 的每一处 Android 都有同名的（`android.md`、`android-app.md`）。

- 移植的打分（`features`、`ranker`、`codec`、`data`、`analysis`、`challenge`）↔ lm-detector 的 Rust SDK：和它的一致性数据逐项对（`tests.rs`，设了 `CCA_FP_CONFORMANCE`、`CCA_FP_DATA` 才跑）；`templates.json` 是原样拷贝（测试比字节）；
  `DATA_SCHEMA`、`DETECTOR_SCHEMA` ↔ lm-detector 发布的参考数据（`bundle.json`）：它换了格式，`fp_data` 下载的新数据就读不了
- 参考数据：缓存的布局（`data.rs` 的 `pack` / `unpack` / `cached_calibration`：u32 小端的长度、bundle.json、检测器）、`bundle_parts` ↔ bash `fp_data`（`FP_SOURCES`、`py fp-parts` / `fp-pack` 的参数和输出 `same`）↔ 假的 `cca-test fp-data`（`fake/fp.rs`，照 lm-detector 的 `sync-data.ts` 造的）↔ 回归 10f3
- 结论码（`verdict.rs` 的 `judge`、`report.rs` 的 `failure_of`；`other_vendor` 只剩旧记录，当疑似降智：`ok`、`downgraded`、`mismatch`、`other_vendor`、`unavailable`、`limit`、`login`、`unscorable`、`not_model`、`failed`）↔ PROTOCOL 3.6 ↔ Swift 的 `FingerprintVerdict`（`Generic.swift` 的 EnumAudit）↔ CcaRemoteKit 的 `AccountFingerprint.Model.verdicts` ↔ 两边的 `Texts.fingerprintVerdict`、`Palette.fingerprint`（Mac `Format.swift` ↔ iOS `Design.swift`）↔ `report.rs` 的 `verdict_text`、`verdict_color`
- 跳过的原因：bash `fp_one` 写的 `why`（`login`、`mismatch`、`route`、`port`、`region`、`trace`、`apikey`、`prepare`、`error`）和 `limit.rs` 的 `Gate::why`（`recent`、`done`、`busy`）↔ `report.rs` 的 `skip_text`、`skip_code`（`fail` 事件的 code）↔ PROTOCOL 3.6 ↔ Swift 的 `FingerprintSkip`、`AppModel.checkModels` 照 `skipped.text` 提示的那几种 ↔ 回归 10f3 的 `evq`；`fp_data`、`fp_recent`、`fp_busy` ↔ PROTOCOL 4.1 的原因码 ↔ `Codes.swift` ↔ iOS `Texts.manageFailure`
- 频率（文档「频率」）：`limit.rs` 的 `MANUAL_GAP`（2 小时）、`AUTO_HOURS`（6 点、18 点）、`CLAIM_FOR`、`counts`、`decide`、`Gate::text` 的说法 ↔ PROTOCOL 2.2（`fingerprint` 的 `by`、`auto`、`next_epoch`，`fingerprint_busy`）、3.6「频率」↔ Swift 的 `FingerprintResult`、`FingerprintBusy` ↔ `status.rs` 的 `fp_of`（`by`、`auto`、`next`）、`fpb` ↔ remote.md「手机上的账号」↔ CcaRemoteKit 的 `AccountFingerprint`、`AccountFingerprintBusy` ↔ `ccaguest` 的 `fingerprintJSON`、`busyJSON` ↔ 两边的 `Texts.fingerprintAbout`（「每天自动查两次」）、`fingerprintWait`、`fingerprintFooter` ↔ 回归 10f3 的 `fgre`；自动检测从哪里起（`auto_kick`：`presence.rs` 的上报进程、`usage.rs`、`link/mod.rs` 的会话结束）↔ 文档；测试里不起自动检测的 `CCA_FP_AUTO=off`：回归的 `run` 等几处 ↔ `tests/kit/fleet.rs` 的 `Device` ↔ `tests/usage_view.rs` ↔ `tests/linux.sh`（`CCA_FP_PAUSE=0` 同这几处）
- 经 Team 共用的记录：`limit.rs` 的 `Rec`（明文的字段）、`LABEL`、`seal` / `open`（账号摘要、密钥、补齐）↔ server/README.md 的「模型检测的记录」↔ `tests/presence.rs` 的 `fingerprint_shared`（照文档独立封、解）；服务器上的 `keys`（`MAX_KEY_BLOB`、`max_keys`）要放得下这一份
- 检测完清理（`clean.rs`）：三种工具删哪些（会话记录、history、session_index、Codex 的会话库、agy 的会话库 / brain / 批注 / 最近的会话 / 摘要库）↔ 真的工具记在哪（新版本多了存会话的地方跟着删）↔ 假工具照它们写的（`fake/fp.rs` 的 history、session_index、`state_5.sqlite`、`logs_1.sqlite`、摘要库的表结构）↔ 回归 10f3 的清理用例；`purged`、`is_work`、`claude_work_dirs` ↔ 统计时跳过的地方（`cost.rs`、`cost/agy.rs`、`cost/sessions.rs` 的 `prune`）↔ `tests/cost_view.rs` 的 `detection_sessions_skipped`
- 采样（`sample.rs`）：三种工具的参数、找会话记录的办法（`Finder`、`claude_look` / `codex_look` / `agy_look`）↔ 假工具照真的工具写的记录（`fake/fp.rs` 的 `fp-claude`、`fp-codex`，`fake/agy.rs` 认 `--prompt-interactive=`）↔ 回归 10f3 核对的参数；Codex 能关的工具 `CODEX_OFF` 照 `codex features list`；屏幕上认的字（`TRUST_WORDS`、`LOGIN_WORDS`、「Credits」框的 `SWITCH_WORDS`、`switch_reason`）、`classify` 认的错误说法 ↔ 真的工具的说法（`strings` 它的程序找）↔ 假 claude 的 `credits_box`
- 套餐（文档「套餐和模型」）：`plans.rs` 的 `PLANS` ↔ 三家的官方文档 ↔ 套餐的名字（`Tool::plan` / `plan_tier`、`claude_plan_parts`、`CODEX_PLANS`、`AGY_TIERS`）↔ PROTOCOL 3.6 的 `not_in_plan` ↔ 回归 10f3
- 结果：`report.rs` 的 `account_result`（存进 `fingerprint.json`）、`summary_of` / `state_view`（`_gui state` 的 `fingerprint`）、`--json`（`kind: fingerprint`）↔ PROTOCOL 2.2、3.6 ↔ Swift 的 `Protocol/Fingerprint.swift` ↔ `macos/Tests/Fixtures/fingerprint.json`、`state.json` ↔ 回归 10f3 存的 `guifx/fingerprint*.json`、`state_fingerprint.json`；`can.fingerprint`（`gui.rs`）↔ PROTOCOL 2.2 ↔ Swift 的 `Can.fingerprint`
- 给手机的：`status.rs` 的 `fp_of`（`FP_MODELS`）、`fp_can` ↔ remote.md「手机上的账号」↔ CcaRemoteKit 的 `AccountFingerprint`（`modelsMax`）、`AccountStatus.fingerprintCan` ↔ `ccaguest` 的 `fingerprintJSON` ↔ `ios/Tests/KitTests` ↔ iOS 演示数据 `DemoAccounts.fp`；远程管理的 `fingerprint`（`ops.rs` 的 `Op::Fingerprint`）↔ server/README.md「启动器」↔ `Manage.swift` 的 `ManageOp.fingerprint` ↔ `tests/remote_launch.rs`、`tests/kit/phone.rs`；手机等结论的 `AppModel.fingerprintAskFor`（30 分钟）要比一个账号最长要的时间长（两个系列 × 3 道 × `SESSION_MAX`）
- 说法一个口径：Mac 的 `Texts.fingerprintVerdict`、`fingerprintDetail`、`fingerprintToast`、`fingerprintFooter`、`fingerprintAbout`、`fingerprintRunning`、`fingerprintBusy`、`fingerprintWait` ↔ iOS 的 `Texts.fingerprint*` ↔ `report.rs` 的表格（`model_line`、最后一行）；手机等结论时的 `fingerprintStartIn`（5 分钟）要比电脑上检测前要做的（下参考数据、准备出口）长
- 阈值：`threshold.rs` 的 `DEFAULT`、`MIN`、`MAX`、`CHOICES`（config.json 的 `fp_threshold`）↔ PROTOCOL 2.2 `config.fingerprint_threshold`、3.6 ↔ Swift 的 `FingerprintThresholdSetting` ↔ `status.rs` 给手机的 `fp_threshold` ↔ CcaRemoteKit 的 `HostFpThreshold`、`ManageOp.thresholdRange` ↔ `ops.rs` 的 `FpThreshold`；读的时候重判（`verdict.rs` 的 `code_for`、`report.rs` 的 `rejudge`、`upgrade`）↔ `verdict_label`、`model_line` ↔ 两边 `Texts` 的 `fingerprintLabel`、`fingerprintDetail`、`fingerprintScale`
- 排队：`queue.rs`（`PAUSE`、`queue/`、`queue.json`）、账号 LOCK 的 `queued` ↔ `fingerprint_busy.queued` ↔ `fpb` 的 `queued` ↔ 两边的 `fingerprintBusy`、`fingerprintWait`；Mac `CcaCommand.fingerprint` 的超时、远程管理的 `--free` 要等得了排队
- `~/.cca/fingerprint/` 下的缓存、工作目录、临时目录 ↔ `cca restore` 备份的 `--exclude`（`fingerprint/data.bin`、`work`、`run.*`、`dl.*`、`queue`、`queue.json`）；那里新加的文件别用 `run.`、`dl.` 开头（共享锁叫 `sample.lock`：回归照 `run.*` 查临时目录删干净了）
