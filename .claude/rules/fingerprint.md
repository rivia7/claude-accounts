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

模型检测（查「降智」，`cca [codex|agy] fingerprint`）。怎么实现、怎么测见 `docs/dev/fingerprint.md`；手机上账号的状态另见 `phone-accounts.md`，远程管理见 `launch.md`。

- 移植的打分（`features`、`ranker`、`codec`、`data`、`analysis`、`challenge`）↔ lm-detector 的 Rust SDK：和它的一致性数据逐项对（`tests.rs`，设了 `CCA_FP_CONFORMANCE`、`CCA_FP_DATA` 才跑）；`templates.json` 是原样拷贝（测试比字节）；
  `DATA_SCHEMA`、`DETECTOR_SCHEMA` ↔ lm-detector 发布的参考数据（`bundle.json`）：它换了格式，`fp_data` 下载的新数据就读不了
- 参考数据：缓存的布局（`data.rs` 的 `pack` / `unpack`：u32 小端的长度、bundle.json、检测器）、`bundle_parts` ↔ bash `fp_data`（`FP_SOURCES`、`py fp-parts` / `fp-pack` 的参数和输出 `same`）↔ 假的 `cca-test fp-data`（`tests/tool/fake/fp.rs`，照 lm-detector 的 `sync-data.ts` 造的）↔ 回归 10f3
- 结论码（`verdict.rs` 的 `judge`、`report.rs` 的 `failure_of`：`ok`、`downgraded`、`mismatch`、`other_vendor`、`unavailable`、`limit`、`login`、`unscorable`、`not_model`、`failed`）↔ PROTOCOL 3.6 ↔ Swift 的 `FingerprintVerdict`（`Generic.swift` 的 EnumAudit）↔ CcaRemoteKit 的 `AccountFingerprint.Model.verdicts` ↔ 两边的 `Texts.fingerprintVerdict`、`Palette.fingerprint`（Mac `Format.swift` ↔ iOS `Design.swift`）↔ `report.rs` 的 `verdict_text`、`verdict_color`（终端里的说法、颜色）
- 跳过的原因：bash `fp_one` 写的 `why`（`login`、`mismatch`、`route`、`port`、`region`、`trace`、`apikey`、`prepare`、`error`）↔ `report.rs` 的 `skip_text`、`skip_code`（`fail` 事件的 code）↔ PROTOCOL 3.6 ↔ Swift 的 `FingerprintSkip` ↔ 回归 10f3 的 `evq`；`fp_data` ↔ PROTOCOL 4.1 的原因码 ↔ `Codes.swift` 的 `fpData`
- 采样（`sample.rs`）：三种工具的参数、找会话记录的办法（`Finder`、`claude_look` / `codex_look` / `agy_look`）↔ 假工具照真的工具写的记录（`fake/fp.rs` 的 `fp-claude`、`fp-codex`，`fake/agy.rs` 认 `--prompt-interactive=`）↔ 回归 10f3 核对的参数；Codex 能关的工具 `CODEX_OFF` 照 `codex features list`；屏幕上认的字（`TRUST_WORDS`、`LOGIN_WORDS`、「Credits」框的 `SWITCH_WORDS`、`switch_question`）、`classify` 认的错误说法 ↔ 真的工具的说法（`strings` 它的程序找）↔ 假 claude 的 `credits_box`
- 结果：`report.rs` 的 `account_result`（存进 `fingerprint.json`）、`summary_of` / `state_view`（`_gui state` 的 `fingerprint`）、`--json`（`kind: fingerprint`）↔ PROTOCOL 2.2、3.6 ↔ Swift 的 `Protocol/Fingerprint.swift` ↔ `macos/Tests/Fixtures/fingerprint.json`、`state.json` ↔ 回归 10f3 存的 `guifx/fingerprint*.json`、`state_fingerprint.json`；`can.fingerprint`（`gui.rs`）↔ PROTOCOL 2.2 ↔ Swift 的 `Can.fingerprint`
- 给手机的：`status.rs` 的 `fp_of`（`FP_MODELS`）、`fp_can` ↔ remote.md「手机上的账号」↔ CcaRemoteKit 的 `AccountFingerprint`（`modelsMax`）、`AccountStatus.fingerprintCan` ↔ `ccaguest` 的 `fingerprintJSON` ↔ `ios/Tests/KitTests` ↔ iOS 演示数据 `DemoAccounts.fp`；远程管理的 `fingerprint`（`ops.rs` 的 `Op::Fingerprint`）↔ server/README.md「启动器」↔ `Manage.swift` 的 `ManageOp.fingerprint` ↔ `tests/remote_launch.rs`、`tests/ios_kit.rs`；手机等结论的 `AppModel.fingerprintAskFor`（30 分钟）要比 cca 一个账号最长要的时间长（两个系列 × 3 道 × `SESSION_MAX`）
- 说法一个口径：Mac 的 `Texts.fingerprintVerdict`、`fingerprintDetail`、`fingerprintToast`、`fingerprintFooter`、`fingerprintAbout`、`fingerprintRunning` ↔ iOS 的 `Texts.fingerprint*` ↔ `report.rs` 的表格（`model_line`、最后一行）
- `~/.cca/fingerprint/` 下的缓存、工作目录、临时目录 ↔ `cca restore` 备份的 `--exclude`（`fingerprint/data.bin`、`work`、`run.*`、`dl.*`）
