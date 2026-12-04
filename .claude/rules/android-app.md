---
paths:
  - "android/app/**"
  - "android/box.sh"
  - "ios/App/**"
  - "ios/Glance/**"
  - "ios/Widgets/**"
  - "ios/Sounds/**"
  - "tests/android_kit.rs"
  - "docs/dev/android.md"
---

# Android App 和 iPhone App 的成对修改

`android/app` 照 iPhone App（`ios/App`）做：样子、口径、说法一样（docs/dev/android.md「App」），改了 iPhone 的这几样 Android 跟着改，反过来也一样。
协议核心、测试用的手机、App 的权限、签名和发布的成对修改在 `android.md`。

- 各页和字：`Texts.swift` ↔ `ui/Texts.kt`（同名的函数，说法一字不差；Android 自己的只有系统设置的叫法、`keystore` / `store` 两句失败、画不了终端的两句 `webViewMissing` / `webViewOld`、新版本的提示那三句 `appUpdate` / `appUpdateHint` / `appDownload`：iPhone 经 TestFlight 更新）；`Model/Demo.swift` ↔ `model/Demo.kt`（演示的电脑、会话、话题、时间、Team）；`Model/AppModel.swift` 的刷新间隔、配对的几步、会话的先后 ↔ `model/AppModel.kt`；各页 ↔ `ui/` 里同名的那一页（`RootView.swift` 的 `WelcomeView` ↔ `Welcome.kt`、`SessionsView` ↔ `Sessions.kt`、`PairSheet` ↔ `Pair.kt`、`SettingsView` ↔ `Settings.kt`）；账号的几页（docs/dev/android.md「账号的几页」）：`AccountsView` ↔ `Overview.kt`、`AccountDetailView` ↔ `AccountDetail.kt`、`UsageStatsView` ↔ `UsageStats.kt`、`CostStatsView` ↔ `CostStats.kt`、`SharingView` ↔ `Sharing.kt`，`CostSection`、`CostSessions`、`Charts`、`UsageViews`、`DeskArt` 同名，`RootView` 的标签 ↔ `Root.kt` 的 `Tabs`，`CostTexts.swift` ↔ `ui/CostTexts.kt`、`Texts.swift` 里账号的那一半 ↔ `ui/AccountTexts.kt`，`Model/Accounts.swift`、`Model/Pages.swift` ↔ `model/` 里同名的，`Demo.swift` 的 `DemoAccounts` ↔ `model/DemoAccounts.kt`（Mac App 的 `CostChart` 改了图的规矩，`CostChartTest` 跟着改）；`TestDriver.swift` ↔ `src/debug` 的 `TestDriver.kt`（说的话一样：`pair ok 配对编号`；账号的几页的 `--es screen` ↔ iPhone 的 `-screen`）
- 远程启动、远程管理（docs/dev/android.md 那一节）：`Views/LaunchSheet.swift`、`Views/ManageViews.swift` ↔ `ui/` 里同名的，`Texts.swift` 里这一半 ↔ `ui/LaunchTexts.kt`，`Model/AppModel.swift` 的 `LaunchTarget`、`ManageAsk`、`AliasResetAsk`、`ReorderTarget`、`TerminalGrid`（键 `terminalGrid`）↔ `model/Launch.kt`，`AppModel` 里请电脑做的几步同名，`DemoLaunch`、演示的远程管理 ↔ `model/Demo.kt`；`TestDriver` 的 `--es screen launch|reorder|manage-ask|alias-teams|alias-ask|list-manage|toast`、`--es launch` ↔ iPhone 的 `-screen`、`-test-launch`
- 推送（docs/dev/android.md「推送」）：`model/Notifier.kt` ↔ iOS `Model/Notifier.swift`（字、`GAP`、编号记多久、点了去哪儿）；`model/Pusher.kt` ↔ iOS `Model/Pusher.swift`（登记的规矩，设置里的键 `pushClosedToo`、`pushUsage`、`push <url>` 和 Memo 的样子）；
  `ui/PushTexts.kt` ↔ `SettingsView.swift` 的 `pushState`、`pushFooter`（说法一字不差；Android 自己的只有怎么收的那半句、「正在连接」、通知被关掉时那一句、省电优化那一句、常驻的那一条）；`ui/Overview.kt` 最下面那一句 ↔ `AccountsView` 的同一句；
  `res/raw/note_done.wav`、`note_ask.wav` ↔ `ios/Sounds/done.caf`、`ask.caf`（同样的采样；`SystemNotes` 的渠道编号带着采样的指纹，换了声音跟着换：`same_sounds` 都查）；
  `term.js` 收的 OSC 777 / 9（什么样的算通知）↔ iOS `Terminal/TerminalSurface.swift` 的同一处；`TestDriver.kt` 的 `--ez push`、`--ez sample-note` ↔ `box.sh` 的 `shots_on` ↔ `tests/android_kit.rs` 的 `direct_push`
- 终端（docs/dev/android.md「终端」）：`assets/term/` 的 `xterm.js`、`xterm.css` 和 `res/raw/xterm.txt` ↔ `server/web` 的 `xterm.js`、`xterm.css`、`xterm-LICENSE.txt`（一个字节不差，`same_xterm` 查；
  换版本一起换，`server/web/README.md` 的表）；`index.html` 的 `text-spacing-trim` ↔ `server/web/app.css` 同一句；`term.js` 的消息 ↔ `ui/TermView.kt` 的 `heard` / `tell`，页面目录里的文件 ↔ `TermView` 的 `FILES`；
  `term.js` 记的 kitty 键盘协议的标志、DECSET 1007、OSC 52 ↔ SwiftTerm 的做法；`model/Terminal.kt` 的 `TerminalSession` ↔ iOS `Model/AppModel.swift` 的 `TerminalSession`（`RESUME_GRACE_MS` ↔ `resumeGrace`）、
  `AppModel.kt` 的 `DETACH_SETTLE_MS` ↔ `detachSettle`；`ui/KeyBar.kt` ↔ `Terminal/KeyBar.swift`（键、先后、连发的间隔）；`ui/TermGeometry.kt` ↔ `Terminal/TerminalSurface.swift` 的 `TerminalBox`；
  `ui/TermInput.kt`（kit 没有的功能键、PageUp / PageDown 翻回滚）↔ SwiftTerm 的 `KittyKeyboardEncoder`、`pageUp`；`ui/TerminalScreen.kt` ↔ `Views/TerminalScreen.swift`（菜单、断了时那一句、结束会话前问的、全屏的两个小按钮）；`model/Demo.kt` 的 `DemoLink` ↔ `Demo.swift` 的 `DemoLink`（演示的输出、回显）
- 平板、键盘快捷键（docs/dev/android.md 那一节）：`Views/TerminalDeck.swift` ↔ `ui/TerminalDeck.kt`（`SessionsSplit`、`DeckLayout` 的摆法、每一格的标题栏、选几格）；`Model/AppModel.swift` 的 `wide`、`terminals`、`deckCells`（键 `deckCells`）、
  `present` / `show` / `focus` / `cycleTerminals` / `fitDeck` / `detach`、`syncFill` ↔ `model/AppModel.kt` 同名的（`fitDeck` 是 `setDeckCells`）；`CcaApp.swift` 的 `.commands`（键、名字、什么时候灰着）↔ `model/KeyCommand.kt`、
  `MainActivity` 的 `dispatchKeyEvent` / `onProvideKeyboardShortcuts`；`RootView` 的 `wide` ↔ `Design.kt` 的 `isWide`；`TestDriver` 的 `--es screen deck|deck-full` ↔ iPhone 的 `-screen deck|deck-full`，`--ez watch`、`key 名字` ↔ `box.sh` 的 `keys_check`
- 小组件（docs/dev/android.md「小组件」）：`ios/Glance/GlanceSnapshot.swift`、`GlanceSample.swift`、`App/Model/Glance+App.swift` ↔ `model/Glance.kt`（字段、`GlanceTimeline`、`GlanceLink` 的链接、`GlanceText` 的说法；`AppModel` 的 `updateGlance`、`openOverview` 同名）；
  `GlanceViews.swift` ↔ `widget/GlanceViews.kt`（排法、记号、说法）；`ios/Widgets/CcaWidgets.swift`（名字、说明、「工具」那一项）↔ `widget/AccountsWidget.kt`、`WidgetSetup.kt`、`strings.xml` 的 `widget_accounts*`；
  `TestDriver` 的 `--ez glance`、`--es screen widgets|widgets-more`（`GlanceGallery` ↔ `src/debug` 的 `widget/WidgetGallery.kt`）↔ iPhone 的 `-test-glance`、`-screen widgets|widgets-more`；说的 `glance …` ↔ `tests/android_kit.rs` 的 `widget`
- 新手引导（docs/dev/android.md「新手引导」）：`Views/Guide.swift` 的 `TutorialCard`（字、小图）、`CardSheet`、`TutorialSheet` / `WhatsNewSheet`、`PageDots`、`TipCard` ↔ `ui/Guide.kt` 同名的；`Guide`（键 `guide.tutorialDone`、`guide.dismissedTips`、`guide.whatsNewSeen`，提示卡片的编号，演示模式只在内存里）↔ `model/Guide.kt`；
  `RootView` 的 `guideReady` ↔ `AppState.guideReady`；各页顶上那一句：`AccountsView` 的 `cardsTip` / `compactTip`、`AccountDetailView.tip`、`UsageStatsView`、`CostStatsView` 的 `TipCard`、`Texts.costSessionsTip` ↔ `Overview.kt` 同名的、`AccountDetail.tip`、`UsageStats.tip`、`CostStats.tip`、`CostTexts.kt` 同名的；
  `SettingsView` 的「帮助」↔ `Settings.kt` 的「帮助」；iPad「帮助」菜单的「新手教程」⇧⌘/ ↔ `KeyCommand.Tutorial`；Mac App 的 `WhatsNew.onLaunch`（CcaKit）↔ `model/WhatsNew.kt`；
  `TestDriver` 的 `--es screen tutorial|whatsnew`、`--ei step`、`--es tips off` ↔ iPhone 的 `-screen tutorial|whatsnew`、`-step`、`-tips off`；App 改过的那次发布：`model/WhatsNew.kt` 最前面一条 ↔ `cca` 的 `ANDROID_APP`（`tests/android_kit.rs` 的 `released` 查）
