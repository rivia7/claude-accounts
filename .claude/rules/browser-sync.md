---
paths:
  - "cli/src/cmd/browser/sync.rs"
  - "cli/src/cmd/browser/cloud.rs"
  - "cli/src/cmd/team/commercial.rs"
  - "cli/src/server/commercial.rs"
  - "cli/src/server/commercial/ledger.rs"
  - "macos/Sources/CcaApp/BrowserSection.swift"
  - "macos/Sources/CcaApp/BrowsersPage.swift"
  - "ios/App/Views/BrowsersView.swift"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Browsers.kt"
  - "tests/browser_sync.rs"
---

# 账号浏览器的云端备份、自动同步、一键备份的成对修改

怎么定的、怎么算见 docs/dev/browser.md（「套餐」「自动同步」「一键备份、所有账号的浏览器」「授权网关」）。套餐、网关别的在 `browser-plans.md`，指定机型和系统、内核在 `browser-account.md`，别的在 `browser.md`。

- 云端备份谁有：`plans.rs` 的 `Plan::cloud`（`versions`）↔ `commercial.rs` 的 `saves_cloud_at` ↔ 网关的 `Standing::cloud`、`vault_auth`（402 `no_cloud`；取回不看套餐）↔ `cloud.rs` 的 `need_plan`、`of`（`browser.cloud`：`save` | `load` | null）↔ PROTOCOL 2.2 ↔ Swift 的 `BrowserProfile.cloud` ↔ 网页 `home.*.html` ↔ 两份 README
- 自动同步：`py browser-sync open|missing|fetch|store|wait|due|used|owned|able|list|auto`（`store` 的 `after|now|hand`：后台的、「立即同步」「全部同步」的、建 Team 的设备在云端单独留的一份）（参数、stdout、退出码）↔ bash 的 `browser_swap_in`（`open 账号 [hand|login|anyway]` 一行「哪一种\t给人看的」：`say`、`new`、`kept`、`stop`）、`chrome_start`（`wait`）、`browser_sync_watch`、`cmd_browser_bg`（`_browser-sync`：`main` 里后台任务的那一串也有它）、`browser_sync_set|all|now`、`browser_sync_one`、`browser_backup_one|all`（`store` 的代号：`saved|same|unused|off|open|member`、没存上的 `last.code`）、`team_bg_sync`；
  `session.rs` 的 `B_SYNC`、`sync::opening`；`sh-dock-wait --every`。`browser.json` 的 `sync`、`cloud`（`tid`、`rev`、`sum`、`login`）和存上去的那一份里的 `used`：旧的没有，照没有算
- 还没在这台 Mac 上登录过的先取云端的：`sync.rs` 的 `never_in`、`Step`（`stop` ↔ bash 的 `BN_STOP`、`BROWSER_ANYWAY`（`open … anyway`）、`fail` 的 `browser_cloud`）、`missing`、`fetch`（↔ `browser_fetch_all|bg`、`_browser-sync fetch`、`team_bg_sync` 的 `TEAM_BG`、`team_settle`）、`FIRST_*` 几个秒数加起来（< PROTOCOL 1 里 `web` 的 120 秒）；登录以前的 `login_browser`、`browser_before_login` 在退出现在的登录以前调 ↔ 回归 10h.web ↔ 三份 `Texts.browserSyncHelp`、`cca help`、两份 README
- 手里的 Team 配置旧了：网关的 402 `stale_roster`（`vault_auth`、`ledger.rs` 的 `takes`、`--roster-grace`）、打不开的一份、没有凭证 ↔ `cloud.rs` 的 `Vault::catch_up`（没更新的网关、没更新的 cca 都要能用）↔ Team 目录的 `unsettled` ↔ bash 的 `team_unsettled`、`team_hook`、`team_bg_sync`、`team_settle` ↔ 回归 10h.web ↔ docs/dev/team.md「配置什么时候同步」
- 网关的 `auto`、`expect`、409 `moved`（`server/commercial.rs` 的 `replaces`、`vault_turn`）↔ `cloud.rs` 的 `Put`、`Version`：没更新的网关不认，也要能用；管理员的设备 `browser_service.lead`、建 Team 的设备 `owner`（以它为准、只有它在云端单独留一份）：`team/commercial.rs` 的 `lead_of`、`owner_of`、`lead_due`、`AccountBrowserAccess.leads|creator`、`owns` ↔ `cloud.rs` 的 `push`（`team_owner`）↔ `admin.rs` 的 `cmd_team_devices` ↔ docs/dev/team.md「设备拿到的配置」
- 给 App 的：hello 的 `browser_sync`、`browser_sync_now`，账号的 `browser.sync`（`auto`、`pending`、`note`）、`browser.owner`，`result.code` 的 `browser_sync`、`browser_backup_all`、`browser_sync_now`，`fail` 的 `browser_backup_part`、`browser_sync_part` ↔ PROTOCOL 2.1、2.2、4.1、4.4b ↔ Swift 的 `BrowserSync`、`BrowserProfile.owner|backsUp`、`HelloDoc.browserSync|browserSyncNow`、`CcaCommand.browserSync|browserSyncAll|browserBackupAll|browserSyncNow|browserSyncOne` ↔ 夹具 ↔ 回归 10g、10h；没问到、没换上云端新的一份的那一句（`BN_KEPT`、`WEB_KEPT`）也在 `web`、`browser_sync_now` 的结果里
- 手机的这几样：账号的状态的 `browser.sync`（`on`、`why`）、`browser.owner`、外层的 `browser_all`、`browser_now`、`browser_now_one`（没有它的电脑不看 `a`、都同步：手机不给「立即同步」）、`hw` 里的 macOS ↔ docs/dev/remote.md ↔ `AccountBrowser.Sync`、`.backsUp`、`HostStatus.browserAll`、`.browserNow`、`.browserNowOne`；MANAGE 的 `browser_sync`、`browser_backup_all`、`browser_sync_now`（`a` 可以没有；`WAIT_TEST` ↔ `ManageWait`）↔ server/README.md「启动器」↔ 两份 ccaguest、KitTests、`tests/kit/phone.rs`、`kit/relay.rs`
- 所有账号的那一页：Mac「共享与同步」页的「浏览器」（`BrowsersPage.swift`，`AppModel.sharingView`）↔ iPhone `BrowsersView.swift`（`BrowsersRef`）↔ Android `ui/Browsers.kt`（`PageRoute.Browsers`），手机从「共享与同步」页那台电脑下面进（两边的 `MachineBrowsers`），`-screen browsers` ↔ `--es screen browsers` ↔ Mac 截图的 `browsers`；`Texts.browsers*`、`browserSync*` 一字不差；每行的「更多」就是账号页的那一份（`BrowserMenu`）：「备份」写明只在哪台电脑上（Mac「在这台 Mac 上备份」，两个手机「在电脑上备份」）
