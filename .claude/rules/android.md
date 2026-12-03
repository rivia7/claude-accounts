---
paths:
  - "android/kit/**"
  - "android/guest/**"
  - "android/app/**"
  - "android/box.sh"
  - "ios/App/**"
  - "ios/CcaRemoteKit/**"
  - "ios/tools/ccaguest/**"
  - "ios/Tests/KitTests/**"
  - "tests/ios_kit.rs"
  - "tests/android_kit.rs"
  - "tests/kit/phone.rs"
  - "docs/dev/android.md"
  - "release.sh"
---

# Android 的协议核心、测试用的手机、App 的成对修改

Android App 的协议核心 `android/kit`（Kotlin）是 `ios/CcaRemoteKit`（Swift）的另一份：一个文件对一个文件、名字一样，行为照 Swift 的（移植的约定见 docs/dev/android.md「结构」）。界面那一半（`android/app`）照 iPhone App（`ios/App`）做，成对修改在最后。

- remote.md、phone-accounts.md、launch.md、notify.md、cost.md 里写着 CcaRemoteKit 的那一处，`android/kit` 的同名 Kotlin 一起改（`Status.swift` ↔ `Status.kt`……）；Swift 新加的文件这边也加一个同名的
- 测试用的手机 `ccaguest` 两份，命令、参数、输出、退出码一样：`ios/tools/ccaguest` ↔ `android/guest` 的 `Main.kt`（`statusJSON`、`costJSON`、`netJSON`、`reviewJSON`、`launcherJSON`、`pushedJSON` 的键）；Android 的另有 `kit-tests`、`push-set direct`、`listen`
- 对照测试：`ios/Tests/KitTests` ↔ `android/guest` 的 `KitTests.kt`、`KitTests2.kt`（`ccaguest kit-tests`，一项对一项：Swift 那边加了一项这边跟着加，`tests/kit/phone.rs` 的 `KIT_CHECKS` 改成新的项数）↔ `tests/kit/phone.rs` 的 `against_the_spec`（出数据、核对两份写回的）；Android 那一份封配对消息用的设备名 `PHONE_NAME` ↔ `tests/android_kit.rs` 的 `Phone.name`
- 直推（Android 才有，没有对应的 Swift 文件；服务器的级别 4）：线上的格式（`push_set` 的 `env: direct`、`push_listen`、数据端口的 `listen`、`F_LISTEN` / `F_NOTE` / `F_ACK`、信箱的 `BOX_*`、`LISTEN_PING` / `LISTEN_IDLE`）：server/README.md「推送」的「直推」↔ 服务端（`remote.rs` 的 `route`、`box_*`，`remote/ops.rs` 的 `push_set`、`push_listen`，`relay.rs` 的 `listen`、`listen_frame`、`ack_ids`）↔ `tests/kit/relay.rs` 的 `F_LISTEN`…（`tests/web_relay.rs` 的 `app_guest_gets_direct_pushes`）↔ `Listen.kt`（`ListenFrame`、`Listener`）、`Client.kt` 的 `pushDirect`、`listen` ↔ `ccaguest` 的 `push-set direct`、`listen` ↔ `tests/android_kit.rs` 的 `direct_pushes_reach_the_phone`（只有 Android 跑，不进 `kit::phone` 的共用用例）、`kit/src/test` 的 `ListenTest`
- 手机的端到端用例在 `tests/kit/phone.rs`（iPhone、Android 共用，`Phone` 说测哪一份）：`tests/ios_kit.rs`、`tests/android_kit.rs` 只是各自编出、指给它 `ccaguest`，加用例两边的 `MODULE` 都加一行、都转给它（`android_kit` 的 `shared_cases` 查）。Android 的那几个在测试机上跑（`bash android/box.sh e2e`），这台 Mac 上的回归里是跳过的：改了 `android/kit`、`android/guest`、这几个用例或者协议的格式，提交前跑它
- App ↔ iPhone App（样子、口径、说法一样，docs/dev/android.md「App」）：改了 iPhone 的这几样 Android 跟着改，反过来也一样：`Texts.swift` ↔ `ui/Texts.kt`（同名的函数，说法一字不差；Android 自己的只有系统设置的叫法、`keystore` / `store` 两句失败、画不了终端的两句 `webViewMissing` / `webViewOld`、新版本的提示那三句 `appUpdate` / `appUpdateHint` / `appDownload`：iPhone 经 TestFlight 更新）；`Model/Demo.swift` ↔ `model/Demo.kt`（演示的电脑、会话、话题、时间、Team）；`Model/AppModel.swift` 的刷新间隔、配对的几步、会话的先后 ↔ `model/AppModel.kt`；各页 ↔ `ui/` 里同名的那一页（`RootView.swift` 的 `WelcomeView` ↔ `Welcome.kt`、`SessionsView` ↔ `Sessions.kt`、`PairSheet` ↔ `Pair.kt`、`SettingsView` ↔ `Settings.kt`）；账号的几页（docs/dev/android.md「账号的几页」）：`AccountsView` ↔ `Overview.kt`、`AccountDetailView` ↔ `AccountDetail.kt`、`UsageStatsView` ↔ `UsageStats.kt`、`CostStatsView` ↔ `CostStats.kt`、`SharingView` ↔ `Sharing.kt`，`CostSection`、`CostSessions`、`Charts`、`UsageViews`、`DeskArt` 同名，`RootView` 的标签 ↔ `Root.kt` 的 `Tabs`，`CostTexts.swift` ↔ `ui/CostTexts.kt`、`Texts.swift` 里账号的那一半 ↔ `ui/AccountTexts.kt`，`Model/Accounts.swift`、`Model/Pages.swift` ↔ `model/` 里同名的，`Demo.swift` 的 `DemoAccounts` ↔ `model/DemoAccounts.kt`（Mac App 的 `CostChart` 改了图的规矩，`CostChartTest` 跟着改）；`TestDriver.swift` ↔ `src/debug` 的 `TestDriver.kt`（说的话一样：`pair ok 配对编号`；账号的几页的 `--es screen` ↔ iPhone 的 `-screen`）
- 远程启动、远程管理（docs/dev/android.md 那一节）：`Views/LaunchSheet.swift`、`Views/ManageViews.swift` ↔ `ui/` 里同名的，`Texts.swift` 里这一半 ↔ `ui/LaunchTexts.kt`，`Model/AppModel.swift` 的 `LaunchTarget`、`ManageAsk`、`AliasResetAsk`、`ReorderTarget`、`TerminalGrid`（键 `terminalGrid`）↔ `model/Launch.kt`，`AppModel` 里请电脑做的几步同名，`DemoLaunch`、演示的远程管理 ↔ `model/Demo.kt`；`TestDriver` 的 `--es screen launch|reorder|manage-ask|alias-teams|alias-ask|list-manage|toast`、`--es launch` ↔ iPhone 的 `-screen`、`-test-launch`
- 签名和发布、新版本的提示（docs/dev/android.md 那两节）：证书的摘要 `box.sh` 的 `CERT_SHA256` ↔ docs/dev/android.md（`tests/android_kit.rs` 查一样；钥匙别换）；下载的固定链接 `AppModel.APK_URL` ↔ cca 的 `UPDATE_REPO` ↔ release.sh 附的 `cca-android.apk` ↔ 两份 README ↔ `cca remote pair --web` 的那一句；`ANDROID_APP`：bash `_remote-status` 的 `CCA_ANDROID_APP` ↔ `status.rs` 的 `android_of`、`host_of` 的 `android` ↔ `:kit` 的 `HostStatus.androidApp`（Swift 没有）↔ `ccaguest` 的 `statusJSON` ↔ `KitTests2.kt`、`tests/kit/phone.rs` 的 `want_more`；算不算改了 App：release.sh 的 `apk_paths` ↔ docs/dev/android.md「新版本的提示」↔ 发布的 skill 第 2 节
- App 的权限、对外开放的界面（`AndroidManifest.xml`）↔ `tests/android_kit.rs` 的 `PERMISSIONS`、`EXPORTED`；依赖带进来的权限 `LIBRARY_PERMISSIONS` ↔ `box.sh` 的 `APK_PERMISSIONS`（加了依赖、换了版本，`box.sh release` 核对签好的）；`TestDriver.kt` 认的参数、说的话 ↔ `android/box.sh` 的 `app`、`again`、`said`、`store_check`、`drag_check`、`shots_on` ↔ `tests/android_kit.rs` 的 `AppSays`、`in_the_emulator`
- 终端（docs/dev/android.md「终端」）：`assets/term/` 的 `xterm.js`、`xterm.css` 和 `res/raw/xterm.txt` ↔ `server/web` 的 `xterm.js`、`xterm.css`、`xterm-LICENSE.txt`（一个字节不差，`same_xterm` 查；
  换版本一起换，`server/web/README.md` 的表）；`index.html` 的 `text-spacing-trim` ↔ `server/web/app.css` 同一句；`term.js` 的消息 ↔ `ui/TermView.kt` 的 `heard` / `tell`，页面目录里的文件 ↔ `TermView` 的 `FILES`；
  `term.js` 记的 kitty 键盘协议的标志、DECSET 1007、OSC 52 ↔ SwiftTerm 的做法；`model/Terminal.kt` 的 `TerminalSession` ↔ iOS `Model/AppModel.swift` 的 `TerminalSession`（`RESUME_GRACE_MS` ↔ `resumeGrace`）、
  `AppModel.kt` 的 `DETACH_SETTLE_MS` ↔ `detachSettle`；`ui/KeyBar.kt` ↔ `Terminal/KeyBar.swift`（键、先后、连发的间隔）；`ui/TermGeometry.kt` ↔ `Terminal/TerminalSurface.swift` 的 `TerminalBox`；
  `ui/TermInput.kt`（kit 没有的功能键、PageUp / PageDown 翻回滚）↔ SwiftTerm 的 `KittyKeyboardEncoder`、`pageUp`；`ui/TerminalScreen.kt` ↔ `Views/TerminalScreen.swift`（菜单、断了时那一句、结束会话前问的、全屏的两个小按钮）；`model/Demo.kt` 的 `DemoLink` ↔ `Demo.swift` 的 `DemoLink`（演示的输出、回显）
