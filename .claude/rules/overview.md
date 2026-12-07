---
paths:
  - "cli/src/cmd/accounts.rs"
  - "cli/src/cmd/fingerprint/report.rs"
  - "macos/Sources/CcaApp/OfficePage.swift"
  - "macos/Sources/CcaKit/Model/Employee.swift"
  - "macos/Sources/CcaKit/Protocol/Fingerprint.swift"
  - "ios/App/Views/AccountsView.swift"
  - "ios/App/Model/Accounts.swift"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Overview.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/Accounts.kt"
---

# 账号总览里模型检测那一行的成对修改

账号的总览里，上次模型检测的结论和用量放在一起：终端的 `cca [codex|agy] ls` 和选账号的菜单、Mac App 的总览、iPhone 和 Android 的「总览」。怎么实现、怎么测见 `docs/dev/fingerprint.md`「界面」的「总览」。模型检测别的成对修改在 `fingerprint.md`；总览别的（那句话、记号、用量的小条、小组件）在 `phone-accounts.md`、`android-app.md`。

- 放哪些（比出了结论的系列：正常、疑似降智、和要的不一样，照现在的阈值说；没比出来的不放）：`report.rs` 的 `glance_in`（`compared`、`rejudged`）↔ Mac 的 `FingerprintResult.concluded`（`FingerprintVerdict.compared`）↔ CcaRemoteKit、`android/kit` 的 `AccountFingerprint.Model.compared`（iOS、Android 的 `AccountMood.checked` 照它挑）。结论码多了一种（`fingerprint.md`「结论码」那一条）时，这三处的 `compared` 一起看
- 什么时候不放（登录有问题时只说登录的事）：`accounts.rs` 的 `cmd_rows`（官方账号要 `short_state` 是「已登录」）↔ Mac 的 `Employee.checked`（`trouble` 是 `.absent`、`.wrongPerson`、`.expired` 时空着）↔ iOS、Android 的 `AccountMood`（登录有问题的那一路不带 `checked`）
- 说法（「Fable 正常 92%」，几个系列用「 · 」隔开，整句前面加「模型检测：」）：`report.rs` 的 `glance_in`（`verdict_label`）↔ Mac `Texts.fingerprintGlance` ↔ iOS `Texts.fingerprintGlance` ↔ Android `ui/AccountTexts.kt` 的 `fingerprintGlance`；读屏、悬停的整句最后那一段：三个 App 的 `deskLabel`；Mac 鼠标指着时的说明 `Texts.fingerprintGlanceHelp`（手机上没有悬停，不做）
- 样子（6 点的圆点是 `Palette.fingerprint` 的颜色，字是灰的；一行放不下时一个系列一行；卡片上在用量的小条下面，紧凑的一行里在那句话下面、和它左边对齐）：Mac `OfficePage.swift` 的 `DeskCheckMark` ↔ iOS `AccountsView.swift` 的 `DeskCheckMark` ↔ Android `Overview.kt` 的 `DeskCheckMark`、`DeskCheckItem`；提示卡片多的那一句：三个 App 的 `cardsTip`、`compactTip`，一字不差
- 终端里的那一格：`accounts.rs` 的 `menu_lines`（`USED_PAD`；放不下全部时只说 `Glance.odd`）↔ bash 的 `cmd_list`、`menu` 给 `py rows` 的宽度（`term_cols`）。没有结论的行要和以前一个字节都不差：回归里按整行认账号那一行的用例靠它
- 测试：`report.rs` 的 `the_overview_cell_holds_the_verdicts`、`accounts.rs` 的 `menu_rows_carry_the_last_model_check` ↔ 回归 10f3 的 `cca ls` 那几条 ↔ Mac 的 `OfficeTests`、`FlowTests`（`concluded`）↔ Android 的 `AccountPagesTest.overviewShowsTheLastModelCheck`；演示里有结论的账号：iOS `Demo.swift` 的 `DemoAccounts.fp` ↔ Android `model/DemoAccounts.kt`（两边的截图、Android 的测试照它）
- 没放这一行的地方（地方小，只放用量）：Mac 的侧栏和菜单栏面板、手机的小组件（`ios/Glance`、Android 的 `widget/`）、`cca usage` 的表格。要加的话四端一起加，文档的「总览」跟着改
