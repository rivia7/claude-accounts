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

# 账号专属浏览器与资料的成对修改

每个官方账号默认用 `CCA-Chromium` 反检测内核（`~/.cca/kernels/cca-chromium`）与同一份固定指纹资料（`browser.json` 的 `id` + `fingerprint`，冷启动写 `cca-identity.json` 并经一次性 `.oscrypt-*.key` 注入钥匙串主密钥；Intel 未装时回退 Google Chrome）。怎么实现、怎么测见 docs/dev/browser.md；远程管理的帧、启动器别的成对修改在 `launch.md`，手机上账号的状态别的在 `phone-accounts.md`。

- 命令：bash 的 `cmd_browser_data` / `cmd_browser_kernel` / `ensure_browser` ↔ 辅助程序 `browser-data`（`status|backup|pick|restore|mode|kind|team-export|export|peek|import|push|pull|cloud`）与 `browser-kernel`、`team-activate`、`team-browser-profile`、`commercial-server` ↔ PROTOCOL 4.4b、4.6、5.2 ↔ Swift 的 `CcaCommand.browserBackup|browserRestore|browserPush|browserPull`、`Handoff.browserExport|browserImport` ↔ 回归 10h、`tests/browser_data.rs`
- 原因码：`browser.rs`、bash 里的 `browser_*`（含 `browser_quota|team_key|no_cloud|cloud`）↔ PROTOCOL 4.1 的 `fail` 的 `code` ↔ `Codes.swift` 的 `FailCode` ↔ iPhone、Android 的 `Texts.manageFailure`
  （手机能见到的：`browser_open`、`browser_busy`、`browser_empty` 照 cca 说的，`browser_none` 刷新列表）；`result.code` 的 `browser_backup|restore|export|import|push|pull|kernel`、`team_activated|browser_profile` ↔ `ResultCode`
- 同意项 `browser_restore`（范围 `账号目录名:备份的编号`）、`browser_pull`（范围 `账号目录名:云端版本`）：bash 的 `consent` ↔ PROTOCOL 4.2 ↔ `ConsentItem` ↔ `ops.rs` 的 `Op::BrowserRestore` 交给 cca 的 `CCA_GRANT` ↔
  两个手机的 `ManageAsk`；提问会话题号 `browser.export`、`browser.pass_new`、`browser.pass_again`、`browser.pass`、`browser.import`、`browser.kernel_install`、`team.activate_otp`、`team.activate_code` ↔ PROTOCOL 4.6
- `_gui state` 账号的 `browser`（含只读 `chip`、`cloud_synced_epoch`、`team_profile`，`auto` 含 `restore|import|pull|migrate`）、`can.browser`（`browser.rs` 的 `state_view`、`gui.rs`）↔ PROTOCOL 2.2 ↔ Swift 的 `Protocol/Browser.swift`、`Texts.swift` ↔ `CcaWatcher`（`kernels/cca-chromium/current.json` → `.state`）↔ 夹具 `state.json` ↔ 回归的 `state_browser.json`
- 手机上账号的状态的 `browser`（`status.rs` 的 `browser_of`：含可选 `chip`，最多 `BROWSER_BACKUPS` 份，新的在前）↔ CcaRemoteKit、`android/kit` 的 `AccountBrowser`
  （`backupsMax`、`stampOK`、`keep` 的默认 = `browser.rs` 的 `KEEP`）↔ 两份 ccaguest 的 `browserJSON` ↔ `ios/Tests/KitTests`、`KitTests2.kt`（`KIT_CHECKS`）↔ `tests/kit/phone.rs`
- MANAGE 的 `browser_backup`、`browser_restore`（`a`、`b`）：`ops.rs` ↔ server/README.md「启动器」↔ `ManageOp.browserBackup`、`browserRestore`（Kotlin 的 `BrowserBackup`、`BrowserRestore`）↔
  两份 ccaguest 的 `manage … browser_backup|browser_restore` ↔ `kit/relay.rs` 的 `MANAGE_CCA` ↔ `tests/kit/phone.rs`、`tests/remote_launch.rs` 的 `a_phone_manages_the_host`
- 手机上的那一节和说法：iOS `AccountDetailView` ↔ Android `AccountDetail.kt` 的 `BrowserSection`、两份 `AccountDetail.tip`；`Texts.browser*`、`manageWhat`、`manageDone`、`manageFailure` 的浏览器那几句
  iPhone（`ios/App/Texts.swift`）↔ Android（`LaunchTexts.kt`）一字不差；Mac 的 `BrowserSection`、`Texts` 改了说法，手机的跟着看
- 导出的文件与离线 Cookie（`pack.rs` 的 `CCAB`、`VERSION = 1`；`browser.rs` 的 `import_path_ok` 含书签、Local Storage、Session Storage、IndexedDB；`cookies.rs` 钥匙串 `cca-browser-safe-storage` 主密钥 + SQLite `v11`/`v10` 加解密，延迟 `dlopen` `libsqlite3.dylib`）↔ docs/dev/browser.md ↔ `tests/browser_data.rs`
- 假的浏览器：`kit::chromefake`（`install_cca_chromium` + 独立 SQLite `v11` 读写交叉核验；`install` 假 `Google Chrome.app` 测旧资料迁移与 Intel 回退）；沙箱测试只在 `home_swapped()` 时认 `CCA_CHROMIUM_APP` / `CCA_SYSTEM_CHROME_APP` / `CCA_CHROME_APP`
- 私有：`chrome`（含临时 `.oscrypt-*.key` 与 `cca-identity.json`）及 `browser-backups` 在 `CCA_DIR_PRIVATE` 里；`cca restore` 备份排除 `*/browser-backups` 与 `kernels`，`secrets-forget all` 清除 `cca-browser-safe-storage` 主密钥
