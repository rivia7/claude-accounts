---
paths:
  - "cli/src/cmd/remote/ops.rs"
  - "macos/Sources/CcaKit/Model/ShareTexts.swift"
  - "macos/Sources/CcaApp/RemoteShareViews.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Share.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/PairInvite.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Client.swift"
  - "ios/App/Model/Share.swift"
  - "ios/App/ShareTexts.swift"
  - "ios/App/Views/ShareViews.swift"
  - "ios/App/Views/PairSheet.swift"
  - "ios/App/Views/SessionsView.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Share.kt"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/PairInvite.kt"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Client.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/Share.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ShareTexts.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ShareViews.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Pair.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Sessions.kt"
  - "tests/kit/phone.rs"
---

# 手机上会话共享的成对修改

手机两头都有：打开别人的共享链接（只能看），把自己电脑上的会话共享给别人（经远程管理）。怎么实现、怎么测见 docs/dev/ios.md「会话共享」；线上的格式、宿主、命令行、Mac App 的接口在 `share.md`，远程管理别的在 `launch.md`，
两个手机之间的在 `android.md`、`android-app.md`、`android-terminal.md`。

- 远程管理的四样 `share_list`、`share`、`share_link`、`unshare`（字段、`for` 的几档、回话的 `share` / `shares` / `link` / `id` / `until`、`code`、等多久）：server/README.md「启动器」↔ `ops.rs` 的 `Op::parse`、`share_reply`、`share_done`（一行共享是 `share.rs` 的 `Given::row`）↔
  `Share.swift` / `Share.kt`（`ManageOp` 的四样、`ShareReply.parse`、`ShareLife`）、`Manage.swift` 的 `ManageWait` ↔ 两份 ccaguest 的 `share` ↔ KitTests、`tests/kit/phone.rs` 的 `a_phone_shares_a_session`、`remote_share::from_a_phone`
- 同意项 `remote_share` 的范围启动器自己算（手机只说同意了没有）：`ops.rs` ↔ bash `remote_share` 里的那两个范围；链接经管道回来（`--out`），不写进文件、不进参数
- 手机动得了哪些：只有走它自己配对那台服务器的会话、共享（`share.rs` 的 `session_on`、`given_on`）↔ `from_a_phone`；「共享…」什么时候有：`canOpenShare`（说明里的 `share` 加上 `manageable`）两边同名
- 别人共享来的（`Peer.share`）绝不当成配对的电脑：`peers()` / `shares()` 分开，新加的「每台电脑一份」的页面、推送、小组件、远程管理照旧只用 `peers()`；接入总是只看（`Attachment`、`watched`）；没有了是 `unshared`（↔ 两边 `Texts` 断开的那句、`NO_RECONNECT` / `canReconnect` 那张表）↔ `a_phone_opens_a_shared_session`、真的 App 里的 `a_shared_session_in_the_simulator` ↔ `a_shared_session_in_the_emulator`（box 那一头共用 `phone::SharedOut`，App 那一头是两个 `TestDriver` 的 `-test-pair` / `--es pair`、`-test-attach` / `--ez attach`）
- 有哪几页：`started`、`sharedOnly` 两边同名（`RootView` ↔ `Root.kt` 的 `Home`）；打开链接走配对那几步（`PairSheet` ↔ `Pair.kt`）：经系统打开先问一句，扫码、粘贴直接打开
- 那一页：`SharePage`（`take` / `took`、`choose`、`linkShare`、`changes`）两边同名 ↔ Mac 的 `RemoteShareDraft`；`ShareSheet` ↔ `ShareScreen` ↔ Mac 的 `RemoteShareSheet`；隔多久再问（8 秒、30 秒）两边一样；一次最多挑几台 `ManageOp.shareMax` ↔ `share.rs` 的 `PER_SESSION`
- 说法：Mac 的 `ShareTexts.swift` ↔ iOS 的 `ShareTexts.swift` 上半 ↔ Android 的 `ShareTexts.kt` 一字不差；下半（打开链接那几页、列表里那一行）两个手机一样；打不开的几句 `openShareFailure`（原因码 ↔ 服务器 `pair_commit` 回的）两个手机一样；
  演示的 `DemoShares` 里问的那两段（`controlDetail`、`linkDetail`）↔ bash `remote_share` 里 `consent` 的说明，两边 `Demo` 一样
- 截图：`-screen share|share-control|share-link|shared-only|shared-ask` ↔ `--es screen` 同名的 ↔ `ios/test.sh`、`box.sh` 的 `shots_on` ↔ docs/dev/ios.md、docs/dev/android.md；Mac 的场景 `remote-shared`、`remote-share`（`Snapshot.swift`）
