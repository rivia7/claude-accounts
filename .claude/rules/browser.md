---
paths:
  - "cli/src/cmd/browser.rs"
  - "cli/src/cmd/browser/**"
  - "macos/Sources/CcaApp/BrowserSection.swift"
  - "macos/Sources/CcaKit/Protocol/Browser.swift"
  - "macos/Tests/ContractTests/BrowserTests.swift"
  - "tests/browser_data.rs"
  - "tests/kit/chromefake.rs"
  - "tests/tool/fake_chrome.rs"
  - "docs/dev/browser.md"
---

# 账号浏览器的资料的成对修改

每个官方账号的专属 Chrome 一直用的那一份资料：编号和记录、这台 Mac 上的备份和恢复、换一台 Mac 的导出和导入（4.0.27 起，只在 macOS 上）。
怎么实现、怎么测见 docs/dev/browser.md；远程管理的帧、启动器别的成对修改在 `launch.md`，手机上账号的状态别的在 `phone-accounts.md`。

- 命令：bash 的 `cmd_browser_data`（`browser_account`、`browser_closed`、`browser_export_pass`、`browser_import_pass`）↔ 辅助程序 `browser-data`
  （`status|backup|pick|restore|export|peek|import`：参数、stdout 一行一项、没做成的一行 `原因码\t原因`、退出码 1）↔ PROTOCOL 4.4b、命令表 ↔
  Swift 的 `CcaCommand.browserBackup`、`browserRestore`（导出、导入经提问会话：`Handoff.browserExport`、`browserImport`）↔ 回归 10h、`tests/browser_data.rs`
- 原因码：`browser.rs`、bash 里的 `browser_*` ↔ PROTOCOL 4.1 的 `fail` 的 `code` ↔ `Codes.swift` 的 `FailCode` ↔ iPhone、Android 的 `Texts.manageFailure`
  （手机能见到的：`browser_open`、`browser_busy`、`browser_empty` 照 cca 说的，`browser_none` 刷新列表）；`result.code` 的 `browser_backup|restore|export|import` ↔ `ResultCode`
- 同意项 `browser_restore`（范围 `账号目录名:备份的编号`）：bash 的 `consent` ↔ PROTOCOL 4.2 ↔ `ConsentItem.browserRestore` ↔ `ops.rs` 的 `Op::BrowserRestore` 交给 cca 的 `CCA_GRANT` ↔
  两个手机的 `ManageAsk`（照 cca 问的那几句，「恢复」，不是红的）；提问会话的题号 `browser.export`、`browser.pass_new`、`browser.pass_again`、`browser.pass`、`browser.import` ↔ PROTOCOL 4.6
- `_gui state` 账号的 `browser`、`can.browser`（`browser.rs` 的 `state_view`、`gui.rs`）↔ PROTOCOL 2.2 ↔ Swift 的 `Protocol/Browser.swift` ↔ 夹具 `state.json`（`Generic.swift` 查不变量）↔ 回归的 `state_browser.json`
- 手机上账号的状态的 `browser`（`status.rs` 的 `browser_of`：只给能远程管理的手机、`can.browser` 的账号，最多 `BROWSER_BACKUPS` 份，新的在前）↔ CcaRemoteKit、`android/kit` 的 `AccountBrowser`
  （`backupsMax`、`stampOK`、`keep` 的默认 = `browser.rs` 的 `KEEP`）↔ 两份 ccaguest 的 `browserJSON` ↔ `ios/Tests/KitTests`、`KitTests2.kt`（`KIT_CHECKS`）↔ `tests/kit/phone.rs`；
  备份的编号的样子：`browser.rs` 的 `stamp_ok` ↔ `ops.rs` 认的 ↔ 两个 `stampOK`
- MANAGE 的 `browser_backup`、`browser_restore`（`a`、`b`）：`ops.rs` ↔ server/README.md「启动器」↔ `ManageOp.browserBackup`、`browserRestore`（Kotlin 的 `BrowserBackup`、`BrowserRestore`）↔
  两份 ccaguest 的 `manage … browser_backup|browser_restore` ↔ `kit/relay.rs` 的 `MANAGE_CCA` ↔ `tests/kit/phone.rs`、`tests/remote_launch.rs` 的 `a_phone_manages_the_host`
- 手机上的那一节和说法：iOS `AccountDetailView` ↔ Android `AccountDetail.kt` 的 `BrowserSection`、两份 `AccountDetail.tip`；`Texts.browser*`、`manageWhat`、`manageDone`、`manageFailure` 的浏览器那几句
  iPhone ↔ Android 一字不差；演示的 `DemoAccounts.browser`、`DemoTweaks.browserBackups` 和回的话（照 cca 的说法）两份一样；Mac 的 `BrowserSection`、`Texts` 改了说法，手机的跟着看
- 导出的文件（`pack.rs` 的 `CCAB`、`VERSION`、头、`ROUNDS`；`browser.rs` 带哪些路径的 `import_path_ok`、`PASS_MIN`、`FILE_MAX`、`FILES_MAX`）↔ docs/dev/browser.md「导出、导入」↔ `tests/browser_data.rs`；
  改了格式加 `VERSION`（更旧的 cca 读到说 `browser_newer`）
- 假的 Chrome：`kit::chromefake`（CDP 的那几个方法、Cookie 库、沙箱里的密钥）↔ `cdp.rs` 用到的方法、`ARGS`；`chrome_binary` 只在 HOME 换过时认 `CCA_CHROME_APP`（测试里绝不起真的 Chrome）
- 私有：`browser-backups`（`BACKUPS`）↔ `accounts.rs` 的 `CCA_DIR_PRIVATE`（`guard.rs` 的测试）↔ `cca restore` 备份的 `--exclude`（uninstall.md）；`cca rm` 连同备份一起删的那句
