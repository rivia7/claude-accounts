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
协议核心、测试用的手机、App 的权限、签名和发布的成对修改在 `android.md`；终端、会话列表、平板的在 `android-terminal.md`。

- 各页和字：`Texts.swift` ↔ `ui/Texts.kt`（同名的函数，说法一字不差；Android 自己的只有系统设置的叫法、`keystore` / `store` 两句失败、画不了终端的两句 `webViewMissing` / `webViewOld`、新版本的提示那三句 `appUpdate` / `appUpdateHint` / `appDownload`：iPhone 经 TestFlight 更新）；`Model/Demo.swift` ↔ `model/Demo.kt`（演示的电脑、会话、话题、时间、Team）；`Model/AppModel.swift` 的刷新间隔、提示停多久（`Toast.stay`）、配对的几步、会话的先后 ↔ `model/AppModel.kt`；各页 ↔ `ui/` 里去掉 `View` / `Sheet` 的同名一页（`RootView.swift` 的 `WelcomeView` ↔ `Welcome.kt`）；账号的几页（docs/dev/android.md「账号的几页」）：`AccountsView` ↔ `Overview.kt`，`AccountDetailView`、`UsageStatsView`、`CostStatsView`、`SharingView` 同上，`CostSection`、`CostSessions`、`Charts`、`UsageViews` 同名，`DeskArt.swift`、`DeskPainter.swift`（画法和 Mac App 共用）↔ `DeskArt.kt`，`RootView` 的标签 ↔ `Root.kt` 的 `Tabs`，`CostTexts.swift` ↔ `ui/CostTexts.kt`、`Texts.swift` 里账号的那一半 ↔ `ui/AccountTexts.kt`，`Model/Accounts.swift`、`Model/Pages.swift` ↔ `model/` 里同名的，`Demo.swift` 的 `DemoAccounts` ↔ `model/DemoAccounts.kt`（Mac App 的 `CostChart` 改了图的规矩，`CostChartTest` 跟着改）；`TestDriver.swift` ↔ `src/debug` 的 `TestDriver.kt`（说的话一样；`--es screen` ↔ iPhone 的 `-screen`）
- 远程启动、远程管理（docs/dev/android.md 那一节）：`Views/LaunchSheet.swift`、`Views/ManageViews.swift` ↔ `ui/` 里同名的，`Texts.swift` 里这一半 ↔ `ui/LaunchTexts.kt`，`Model/AppModel.swift` 的 `LaunchTarget`、`ManageAsk`、`AliasResetAsk`、`ReorderTarget`、`BrowserPickTarget`、`TerminalGrid`（键 `terminalGrid`）↔ `model/Launch.kt`，`AppModel` 里请电脑做的几步同名，`DemoLaunch`、演示的远程管理 ↔ `model/Demo.kt`；`TestDriver` 这几页的 `--es screen`、`--es launch` ↔ iPhone 的 `-screen`、`-test-launch`
- 3.9.5 以后补的几样（docs/dev/android.md「账号的几页」「远程启动、远程管理」）：会话用量的排法（`CostSessionOrder`，设置里的键 `costSessionOrder`；`CostSessionOrderPicker`、`Pages.costSessionsOfferUSD`）、「不在列表里的账号」（`Pages` 的 `removedShares`、`costRemoved`、`costGroups`，`CostRemovedRow`）和「无法识别账号」（单独列着、不算进合计）、合计的几份（`CostTotal.parts` ↔ iPhone 的 `CostTotalTile` 里算的）、一台电脑经几个 Team 配对时那几样只算一份（`Pages.perMachine` ↔ iPhone 用 `HostCost.perMachine` 的几处）、Team 不再分配的账号（`AccountDetail` 的 `DroppedSection`、`ManageOp.TeamDropped` 的 `DroppedChoice`；删除先问，同意项 `dropped_delete`）、模型检测（`AccountDetail` 的 `FingerprintSection`、`fingerprintIndex`，`AppState.fingerprintAsked`，「⋯」里的阈值 `MachineMenu.thresholdTools`，演示的 `DemoAccounts.fp`、`DemoTweaks` 的 `fingerprint`（排队）、`fpThreshold`、`rejudge`；说法、颜色见 fingerprint.md：`ui/AccountTexts.kt` 的 `fingerprint*`、`ui/Marks.kt`）、模板另设的模型等（`Texts.templateKnobs`）：两边同名，iPhone 改了计法、说法这边跟着改
- 会话与评审（「用量」「评审导图」、选评审的账号和模型、`ReviewTexts`）：两边同名，成对修改在 `review-map.md`；会话共享的在 `share-phones.md`
- 推送（docs/dev/android.md「推送」）：`model/Notifier.kt` ↔ iOS `Model/Notifier.swift`（字、`GAP`、编号记多久、点了去哪儿）；`model/Pusher.kt` ↔ iOS `Model/Pusher.swift`（登记的规矩，设置里的键 `pushClosedToo`、`pushUsage`、`push <url>` 和 Memo 的样子）；
  `ui/PushTexts.kt` ↔ `SettingsView.swift` 的 `pushState`、`pushFooter`（说法一字不差，Android 自己的几句见 docs/dev/android.md「推送」）；`ui/Overview.kt` 最下面那一句 ↔ `AccountsView` 的同一句；
  `res/raw/note_done.wav`、`note_ask.wav` ↔ `ios/Sounds/done.caf`、`ask.caf`（同样的采样；`SystemNotes` 的渠道编号带着采样的指纹，换了声音跟着换：`same_sounds` 都查）；
  `term.js` 收的 OSC 777 / 9（什么样的算通知）↔ iOS `Terminal/TerminalSurface.swift` 的同一处；`TestDriver.kt` 的 `--ez push`、`--ez sample-note` ↔ `box.sh` 的 `shots_on` ↔ `tests/android_kit.rs` 的 `direct_push`
- 小组件（docs/dev/android.md「小组件」）：`ios/Glance/GlanceSnapshot.swift`、`GlanceSample.swift`、`App/Model/Glance+App.swift` ↔ `model/Glance.kt`（字段、`GlanceTimeline`、`GlanceLink` 的链接、`GlanceText` 的说法；`AppModel` 的 `updateGlance`、`openOverview` 同名）；
  `GlanceViews.swift` ↔ `widget/GlanceViews.kt`（排法、记号、说法）；`ios/Widgets/CcaWidgets.swift`（名字、说明、「工具」那一项）↔ `widget/AccountsWidget.kt`、`WidgetSetup.kt`、`strings.xml` 的 `widget_accounts*`；
  `TestDriver` 的 `--ez glance`、`--es screen widgets|widgets-more`（`GlanceGallery` ↔ `src/debug` 的 `widget/WidgetGallery.kt`）↔ iPhone 的 `-test-glance`、`-screen widgets|widgets-more`；说的 `glance …` ↔ `tests/android_kit.rs` 的 `widget`
- 新手引导（docs/dev/android.md「新手引导」）：`Views/Guide.swift` 的 `TutorialCard`（字、小图）、`CardSheet`、`TutorialSheet` / `WhatsNewSheet`、`PageDots`、`TipCard` ↔ `ui/Guide.kt` 同名的；`Guide`（键 `guide.tutorialDone`、`guide.dismissedTips`、`guide.whatsNewSeen`，提示卡片的编号，演示模式只在内存里）↔ `model/Guide.kt`；
  `RootView` 的 `guideReady` ↔ `AppState.guideReady`；各页顶上那一句：`AccountsView` 的 `cardsTip` / `compactTip`、`AccountDetailView.tip`、`UsageStatsView`、`CostStatsView` 的 `TipCard`、`Texts.costSessionsTip` ↔ `Overview.kt` 同名的、`AccountDetail.tip`、`UsageStats.tip`、`CostStats.tip`、`CostTexts.kt` 同名的；
  `SettingsView` 的「帮助」↔ `Settings.kt` 的「帮助」；iPad「帮助」菜单的「新手教程」⇧⌘/ ↔ `KeyCommand.Tutorial`；Mac App 的 `WhatsNew.onLaunch`（CcaKit）↔ `model/WhatsNew.kt`；
  `TestDriver` 的 `--es screen tutorial|whatsnew`、`--ei step`、`--es tips off` ↔ iPhone 同名的 `-screen`、`-step`、`-tips`；App 改过的那次发布：`model/WhatsNew.kt` 最前面一条 ↔ `cca` 的 `ANDROID_APP`（`tests/android_kit.rs` 的 `released` 查）
- 和 iPhone 的对照（docs/dev/android.md 那一节）：补上一项、改出新的差别时改它；版心 iOS `Design.swift` 的 `pageColumn`（最宽 640，含两边的页边）↔ `ui/Marks.kt` 的 `PageColumn`、`Modifier.pageColumn`；
  动画只在系统允许时动：iOS 的减少动态效果、低电量模式 ↔ `DeskArt.kt` 的 `rememberMotion`（省电模式、动画时长，开着时改了也跟着；盖着一整页时也停）；会一直动的：iOS 的 `LayerStage.swift` ↔ `ui/Stage.kt`（不动时都停在 0.37 秒那一刻；那一项写 `pageItem(moving = true)`，别的整项留成一张图，画到外面的会被切掉：docs/dev/android.md「一直在动的画」）
