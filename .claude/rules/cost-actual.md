---
paths:
  - "cli/src/cmd/cost/actual.rs"
  - "cli/src/cmd/cost/agy.rs"
  - "cli/src/cmd/cost/table.rs"
  - "tests/tool/fake/agy.rs"
  - "macos/Sources/CcaKit/Protocol/ActualModels.swift"
  - "macos/Sources/CcaKit/Model/ActualTexts.swift"
  - "macos/Sources/CcaApp/ActualModelsSection.swift"
  - "macos/Tests/ContractTests/ActualModelsTests.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/ActualModels.swift"
  - "ios/App/ActualTexts.swift"
  - "ios/App/Views/ActualModelsSection.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/ActualModels.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ActualTexts.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ActualModelsSection.kt"
  - "android/app/src/test/kotlin/com/cca/remote/ActualModelsTest.kt"
---

# 实际模型的成对修改

Gemini 账号每次请求选的模型，和服务器报的、实际回答的模型是否一致：`cca agy cost actual`，四端账号页的「实际模型」一节（2026-12-28）。怎么实现、怎么测见 docs/dev/cost.md「实际模型」；
折合金额别的成对修改在 `cost.md`，手机上账号别的在 `phone-accounts.md`；写着 CcaRemoteKit、iPhone 的，Android 同名的一起改（`android.md`、`android-app.md`）。

- **读什么**：会话库 `gen_metadata` 的字段号（1.19 服务器报的模型名、1.21 选的模型在界面上的名字、1.4.7 回复 id）和 `steps` 的 9.7（`cost/agy.rs` 的 `gen_row`、`Gens`、`learn`）↔ 假 agy 的 `reply_into`（`ASKED`）、
  `agy-reply`（`tests/tool/fake/` 的 `agy.rs`、`mod.rs`）；两个目录 `conv_dir`、`app_conv_dir` ↔ `AGY_SHARED` 的 `antigravity/conversations`（各账号共用，所以 App 里的认不出账号；改成按账号分的话这里跟着改）；
  认不出账号的命令行回复先放着：`AGY_DEFER` ↔ 回归 10f2.note 里 `agy-reply` 的「几秒以前」
- **存的**：scan.json 的 `actual`（`actual.rs` 的 `row_ok`，键 `来源|选的|实际`；`cost.rs` 核对的 `dicts`）、local.json 的 `actual`（`recent`、`sum_of`）：样子、记的规则变了要改 `COST_BUILD`（每台设备从头统计一遍）。
  结论读的时候现判（`verdict`、`view`）：判的规则改了不用改它。只在这台设备上：别加进 `cost_content`、`orphan_content`
- **判的规则**：`verdict`（`EFFORTS`、`VENDORS`、`NOT_MODEL`）↔ `actual.rs` 的 `verdicts_on_real_names`、`verdicts_follow_the_rules_for_any_names`；变体的标价是另一处认「多出几段」的：`agy.rs` 的 `gemini_priced_by`（`priced_as`）
- **给界面的**：`view` 的字段（`days`、`requests`、`differs`、`more`，`rows[]` 的 `source`、`asked`、`actual`、`verdict`、`requests`、`first_epoch`、`last_epoch`）、`gui.rs` 的 `actual_models`（账号的、顶层的 `unattributed`）、
  `features.actual_models`（`Tool.has_actual`）↔ PROTOCOL 2.2 ↔ Swift 的 `ActualModels`、`StateActualModels`、`ActualVerdict`、`ActualSource`（认不出的照样留着）↔ 夹具 `state_agy.json` ↔ `ActualModelsTests.swift` ↔
  `Generic.swift` 的 `actualModelsInvariants`（回归 10f2.note 存的 `state_actual.json` 经 10h.app 给它）
- **命令**：bash 的 `cost_actual`（参数、Claude 和 ChatGPT 账号的 `unsupported`、`cost_show` 的用法里只有 agy 列 `actual`）↔ 辅助程序的 `cost-actual`（`cost.rs` 的 `CMDS`、`table.rs` 的 `actual_show`、`View::actual`）↔ PROTOCOL 3.5 ↔
  `cca help`、两份 README ↔ 回归 10f2.note、10g.cost
- **给手机的**：`status.rs` 的 `act_of`（`ACT_ROWS`；账号那一行和 `host_of` 的 `act`，太长时和每周用量一起去掉）↔ remote.md「手机上的账号」↔ CcaRemoteKit 的 `ActualModels`（`rowsMax`）、`AccountStatus.actualModels`、
  `HostStatus.actualModels` ↔ 两份 `ccaguest` 的 `actualJSON` ↔ 两份 KitTests（一项对一项，`KIT_CHECKS`）↔ `tests/kit/phone.rs`（`gem_act`、整机的 `act`）↔ 两份 Demo 的 `actualDoc`
- **说法**（四处一字不差）：`table.rs` 的 `actual_*`（`actual_like_the_app` 钉着）↔ Mac 的 `ActualTexts.swift` ↔ iPhone 的 `ActualTexts.swift` ↔ Android 的 `ActualTexts.kt`（`ActualModelsTest`）：标题、那一句、结论和来源的叫法、
  哪几天、「无法识别账号」的说明、最后那一句（终端里说 `cca agy fingerprint`，App 里说「模型检测」）；颜色：一致绿、变体橙、不一致红，Mac `Format.swift` ↔ iOS `Design.swift` ↔ Android `Marks.kt` 的 `Palette.actual`
- **什么时候有这一节**：Gemini 的官方账号，它自己有记录、或者有无法识别账号的：Mac 的 `AppModel.actualModelsShown` ↔ iPhone 的 `ActualModelsSection.shows` ↔ Android 的 `AccountDetail.actualShows`；
  截图 `-screen account-actual`（`ios/test.sh`）↔ `--es screen account-actual`（`android/box.sh`；`AccountDetail.actualIndex` 照前面有几节数：账号页加了、挪了节跟着改）
