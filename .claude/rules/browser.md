---
paths:
  - "cli/src/cmd/browser.rs"
  - "cli/src/cmd/browser/**"
  - "cli/src/cmd/team/plans.rs"
  - "cli/src/cmd/team/browserconf.rs"
  - "cli/src/cmd/team/commercial.rs"
  - "cli/src/server/commercial.rs"
  - "macos/Sources/CcaApp/BrowserSection.swift"
  - "macos/Sources/CcaKit/Protocol/Browser.swift"
  - "macos/Tests/ContractTests/BrowserTests.swift"
  - "tests/browser_data.rs"
  - "tests/browser_plans.rs"
  - "tests/kit/chromefake.rs"
  - "tests/tool/fake_chrome.rs"
  - "docs/dev/browser.md"
---

# 账号专属浏览器与资料的成对修改

每个官方账号默认用 `CCA-Chromium` 反检测内核（`~/.cca/kernels/cca-chromium`）与同一份固定指纹资料（`browser.json` 的 `id` + `fingerprint`，冷启动写 `cca-identity.json` 并经一次性 `.oscrypt-*.key` 注入钥匙串主密钥；Intel 未装时回退 Google Chrome）。怎么实现、怎么测见 docs/dev/browser.md；远程管理的帧、启动器别的成对修改在 `launch.md`，手机上账号的状态别的在 `phone-accounts.md`。

- 命令：bash 的 `cmd_browser_data` / `cmd_browser_kernel` / `cmd_browser_setup` / `cmd_browser_config` / `ensure_browser`、`team_activate*` / `team_plans` / `team_browser_*` ↔ 辅助程序 `browser-data`（`status|backup|pick|restore|mode|kind|team-export|export|peek|import|push|pull|cloud|config`）与 `browser-kernel`、`browser-setup`、`team-activate`、`team-plans`、`team-browser-profile`、`team-browser-config`、`commercial-server` ↔ PROTOCOL 4.4b、4.6、4.14、5.2 ↔ Swift 的 `CcaCommand.browser*|teamBrowser*`、`Handoff.browser*|teamActivate|teamBrowserConfigNew` ↔ 回归 10h、`tests/browser_data.rs`、`tests/browser_plans.rs`
- 安装引导（两步，免费版一句都不问；旧电脑的 `service` 手机、App 还认）：`setup.rs` 的 `Step`、`Action`、`why`、`BS_*` ↔ bash `browser_setup` 的 `case` ↔ PROTOCOL 2.2 的 `setup` ↔ Swift 的 `BrowserStep`、`BrowserAction`、`Texts.browserStep*` ↔ `status.rs` 的 `need` ↔ 两个手机的 `Texts.browserNeed`；`terminal` 事件 `browser_setup` ↔ `TerminalCode`
- 套餐：`plans.rs` 的 `PLANS`（`commercial.rs` 的 `FREE_*`）↔ docs/dev/browser.md「套餐」的表 ↔ 两份 README ↔ 夹具 `state.json` 的 `browser_plans`；Team 的身份牌（`plans.rs` 的 `plate`、`card`、`marks_line` ↔ 三个 App 的 `TierSeal`、`TeamIdentity`、`TeamTag`，`role_say` ↔ `Texts.teamStanding`）；`config.teams[].browser_plan` ↔ PROTOCOL 4.14 ↔ Swift 的 `Protocol/Team.swift`、`TeamsCard`；手机：`status.rs` 的 `team_of` 的 `plan` ↔ `HostTeam.plan`（`HostBrowserPlan`）↔ 两份 ccaguest 的 `statusJSON`、`Texts.teamBrowser`。改了表，网关要重新部署。授权网关：`server/commercial.rs`（接口、原因码）、`ledger.rs`（账本、天数怎么算、`Redeemed`）↔ `commercial.rs` 的 `gateway_fault`、`redeemed_line`、`later_of`、`refresh_plan` ↔ bash `team_activated`（`py team-activate` 的 9 行）、`team_bg_sync` ↔ `tests/browser_plans.rs`；`later` ↔ PROTOCOL 4.14 ↔ `BrowserPlanLater` ↔ 手机的 `plan.then`
- 配置的同步：`config.rs` 的 `FIELDS`（**默认值定了就不改**：打包时省掉的项照它补；加一项只能加在后面、带默认值）、指纹策略的版本 `fp_v`（`identity.rs` 的 `FINGERPRINT_POLICY_VERSION`、`upgrade_policy`：打包、比较、就地升级同一条）、`entry_ok` ↔ `doc.rs` 的 `doc_problems` ↔ team.md「设备拿到的配置」；`State` ↔ PROTOCOL 2.2 的 `config.state` ↔ Swift 的 `BrowserConfigState` ↔ `status.rs` 的 `cfg` ↔ 三份 `Texts.browserComputerNote`
- 原因码：`browser.rs`、bash 里的 `browser_*`（含 `browser_quota|team_key|no_cloud|cloud`）↔ PROTOCOL 4.1 的 `fail` 的 `code` ↔ `Codes.swift` 的 `FailCode` ↔ iPhone、Android 的 `Texts.manageFailure`
  （手机能见到的：`browser_open`、`browser_busy`、`browser_empty` 照 cca 说的，`browser_none`、`browser_config_none` 刷新列表）；`result.code` 的 `browser_backup|restore|export|import|push|pull|kernel|setup|config`、`team_activated|team_browser_profile|team_browser_config` ↔ `ResultCode`
- 同意项 `browser_restore`（范围 `账号目录名:备份的编号`）、`browser_config`（`账号目录名:team|own`）、`browser_pull`（`账号目录名:云端版本`）：bash 的 `consent` ↔ PROTOCOL 4.2 ↔ `ConsentItem` ↔ `ops.rs` 的 `Op::BrowserRestore`、`BrowserConfig` 交给 cca 的 `CCA_GRANT` ↔
  两个手机的 `ManageAsk`；提问会话题号 `browser.export`、`browser.pass_new`、`browser.pass_again`、`browser.pass`、`browser.import`、`browser.kernel_install`、`browser.setup_slot|full|swap`、`team.activate_code`、`team.browser_model` ↔ PROTOCOL 4.6
- `_gui state` 账号的 `browser`（含只读 `chip`、`cloud_synced_epoch`、`team_profile`、`setup`、`config`，`auto` 含 `restore|import|pull|migrate`）、`can.browser`（`browser.rs` 的 `state_view`、`gui.rs`）↔ PROTOCOL 2.2 ↔ Swift 的 `Protocol/Browser.swift`、`Texts.swift` ↔ `CcaWatcher`（`kernels/cca-chromium/current.json` → `.state`）↔ 夹具 `state.json` ↔ 回归的 `state_browser.json`
- 手机上账号的状态的 `browser`（`status.rs` 的 `browser_of`：含可选 `chip`、`need`、`hw`、`cfg`、`rev`、`hwt`、`own`，最多 `BROWSER_BACKUPS` 份，新的在前）↔ CcaRemoteKit、`android/kit` 的 `AccountBrowser`
  （`backupsMax`、`stampOK`、`keep` 的默认 = `browser.rs` 的 `KEEP`）↔ 两份 ccaguest 的 `browserJSON` ↔ `ios/Tests/KitTests`、`KitTests2.kt`（`KIT_CHECKS`）↔ `tests/kit/phone.rs`
- MANAGE 的 `browser_backup`、`browser_restore`、`browser_config`（`a`、`b`）：`ops.rs` ↔ server/README.md「启动器」↔ `ManageOp.browserBackup|browserRestore|browserConfig`（Kotlin 的首字母大写）↔
  两份 ccaguest 的 `manage … browser_backup|browser_restore|browser_config` ↔ `kit/relay.rs` 的 `MANAGE_CCA` ↔ `tests/kit/phone.rs`、`tests/remote_launch.rs` 的 `a_phone_manages_the_host`
- 账号页「浏览器」一节（三端一样：平时两行，操作都在「更多」里；加东西先放进菜单，不加行，docs/dev/browser.md）：Mac `BrowserSection.swift` ↔ iOS `AccountDetailView` ↔ Android `AccountDetail.kt` 的 `BrowserSection`、`BrowserMenu`、两份 `AccountDetail.tip`；`Texts.browser*`、`manageWhat`、`manageDone`、`manageFailure` 的浏览器那几句
  iPhone（`ios/App/Texts.swift`）↔ Android（`LaunchTexts.kt`）一字不差；Mac 的 `BrowserSection`、`Texts` 改了说法，手机的跟着看
- 导出的文件与离线 Cookie（`pack.rs` 的 `CCAB`、`VERSION = 1`；`browser.rs` 的 `import_path_ok` 含书签、Local Storage、Session Storage、IndexedDB；`cookies.rs` 钥匙串 `cca-browser-safe-storage` 主密钥 + SQLite `v11`/`v10` 加解密，延迟 `dlopen` `libsqlite3.dylib`）↔ docs/dev/browser.md ↔ `tests/browser_data.rs`
- 假的浏览器：`kit::chromefake`（`install_cca_chromium` + 独立 SQLite `v11` 读写交叉核验；`install` 假 `Google Chrome.app` 测旧资料迁移与 Intel 回退）；沙箱测试只在 `home_swapped()` 时认 `CCA_CHROMIUM_APP` / `CCA_SYSTEM_CHROME_APP` / `CCA_CHROME_APP`
- 私有：`chrome`（含临时 `.oscrypt-*.key` 与 `cca-identity.json`）及 `browser-backups` 在 `CCA_DIR_PRIVATE` 里；`cca restore` 备份排除 `*/browser-backups` 与 `kernels`，`secrets-forget all` 清除 `cca-browser-safe-storage` 主密钥
