---
paths:
  - "cli/src/cmd/fingerprint/limit.rs"
  - "cli/src/cmd/fingerprint/lease.rs"
  - "cli/src/cmd/fingerprint/queue.rs"
  - "cli/src/cmd/fingerprint/sample.rs"
  - "cli/src/cmd/fingerprint/sync.rs"
  - "cli/src/cmd/fingerprint/report.rs"
  - "cli/src/cmd/gui.rs"
  - "cli/src/cmd/remote/status.rs"
  - "macos/Sources/CcaApp/FingerprintSection.swift"
  - "macos/Sources/CcaKit/Protocol/Fingerprint.swift"
  - "ios/App/Views/AccountDetailView.swift"
  - "ios/App/Model/Pages.swift"
  - "android/app/src/main/kotlin/com/cca/remote/ui/AccountDetail.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/Pages.kt"
  - "tests/presence.rs"
  - "docs/dev/fingerprint.md"
---

# 模型检测的排队、谁来检测、一次只有一台设备、和别的设备同步的成对修改

这台设备上一次只检测一个账号（排队）；Team 给的账号只在 Team 的管理员设备上检测、同一个 Team 里同一时间只有一台设备在检测（2026-12-13 维护者要的）。怎么实现、怎么测见 `docs/dev/fingerprint.md`「排队」「谁来检测」「一次只有一台设备」「同步」；模型检测别的成对修改在 `fingerprint.md`，iOS、CcaRemoteKit 的每一处 Android 都有同名的。

- 排队：`queue.rs`（`PAUSE`、`queue/`、`queue.json`）、账号 LOCK 的 `queued` ↔ `fingerprint_busy.queued` ↔ `fpb` 的 `queued` ↔ 三个 App 的 `fingerprintBusy`、`fingerprintWait`；Mac `CcaCommand.fingerprint` 的超时、远程管理的 `--free` 要等得了排队（也要等得了别的设备）
- 谁是管理员设备：`limit.rs` 的 `member_of`（账号是谁给的照 `route`；`load_team` 的 `Role::Admin`、`Team::coadmin`：`core/team.rs` 认角色的办法变了这里跟着看）↔ `gui.rs` 的 `can_why.fingerprint`（`team_admin`）↔ `status.rs` 的 `fp_why`（`admin`，给所有手机）↔ PROTOCOL 2.2 ↔ Swift 的 `CanWhy.teamAdmin`、夹具 `state.json` 的 carol ↔ CcaRemoteKit 的 `AccountStatus.fingerprintWhy`、`fingerprintAdminOnly` ↔ 两份 `ccaguest` 的 `statusJSON` ↔ `ios/Tests/KitTests`、`KitTests2.kt`（`KIT_CHECKS`）↔ remote.md「手机上的账号」
- 跳过的原因 `Gate::Admin`、`Gate::Offline`（`why` 是 `admin`、`offline`，`text` 的说法）↔ `report.rs` 的 `skip_code`（`fp_admin`、`fp_offline`）、`skip_text` ↔ PROTOCOL 3.6、4.1 ↔ `Codes.swift` 的 `FailCode` ↔ iOS `Texts.manageFailure`、Android `LaunchTexts.kt` 的同一处 ↔ `tests/presence.rs` 写死的那两句；`limit.rs` 的 `after`（自动检测这半天还要再来的：`Busy`、`Offline`、没 `fresh` 的 `Admin`、没检测成等着再试的）
- 自动检测没检测成再试、刚醒来不起：`limit.rs` 的 `AUTO_AGAIN`、`AWAKE_FIRST`、`after`、`auto.json` 的 `missed` ↔ 文档「频率」、PROTOCOL 3.6「频率」、两份 README（「最多再试 3 次」）↔ 回归 10f3.auto、`tests/presence.rs` 的 `fingerprint_not_right_after_waking`（`CCA_FP_AWAKE`；回归的 `run` 默认是 0）
- 「正在检测」的那一份：`lease.rs`（编号 `presence_aid(盐, LABEL, "fleet")`、`Rec` 只用 `claim`、`take` / `release`、`WAIT`、`RETRY`、`TRIES`）↔ server/README.md「模型检测的记录」↔ `tests/presence.rs` 的 `fingerprint_one_device_at_a_time`（照文档独立封、解）；`limit.rs` 的 `Rec`、`seal` / `open`、`gates` 顺带问的那一份跟着它
- 等别的设备：账号 LOCK 的 `wait_by`（`Held::waiting`）↔ `busy_view` ↔ `fingerprint_busy.wait_by`（PROTOCOL 2.2）↔ `status.rs` 的 `fpb.wait_by` ↔ Swift 的 `FingerprintBusy.waitBy` ↔ CcaRemoteKit 的 `AccountFingerprintBusy.waitBy` ↔ `ccaguest` 的 `busyJSON` ↔ 三个 App 的 `fingerprintBusy`（一字不差）；`py fp-queue` 的两行 ↔ bash `cmd_fingerprint` 读的那两行
- 说法：「只在 Team 的管理员设备上检测」三个 App 的 `fingerprintAdmin` 一字不差（Mac 的 `FlowTests`、Android 的 `TextsTest` 查）；什么时候显示「模型检测」一节（Mac `AccountDetail.swift`、iOS `AccountDetailView`、Android 的 `fpShows`）三个一起改
- 几台电脑上的同一个账号总览留哪一份：`Pages.overview` 的先后（能请电脑检测的 `fingerprintCan` 是最后一项）iOS ↔ Android（`AccountPagesTest.overviewListsEachAccountOnce`）↔ remote.md「手机上的账号」
- 和别的设备对一遍结果：`sync.rs` 的 `sync_kick`（`GAP`、`EVERY`、`EVERY_IDLE`）↔ 起它的几处（`presence.rs` 的 `agent_loop`、`cmd_presence_view`，`usage.rs`，`link/mod.rs`，`accounts.rs` 的 `cmd_rows`，`remote/launch.rs` 的 `serve`；除了 `link/mod.rs`，都经 `presence.rs` 的 `records_kick`，和额度、账号风控的记录一起起）↔ bash 的 `_fp-sync`（两处：不往事件文件里写的名单、分派）；一直开着的进程（`agent_loop`、`serve`）起它以前先 `forget_grants`（`tests/remote_launch.rs` 的 `the_launcher_keeps_up_with_the_teams`）↔ App 多久问一次 `cca devices`（`Scheduler` 的 `devicesInterval`、`elsewhereInterval`，`AppModel.elsewhereHidden`：要比 `GAP` 长）↔ 文档「同步」的表、PROTOCOL 3.6 ↔ `tests/presence.rs` 的 `fingerprint_synced`。线上还是那一份记录：格式不变，server/README.md「模型检测的记录」写着什么时候取、什么时候补放
- 一个请求放几个账号：`limit.rs` 的 `fetch`、`put_all`（`COST_BATCH`）↔ 服务端的 `MAX_ACCOUNTS`（多了整个被拒）
- 别的设备正在检测哪些：`claims.json`（`note_claims`：没变不写）↔ `busy_view` ↔ Mac `CcaWatcher.statePaths` ↔ PROTOCOL 1 ↔ `UnitTests.swift` 的 `watcherTests`
- 检测完一个就存下、传上去：bash `cmd_fingerprint` 循环里的 `fp-unlisted`、`fp-store` ↔ `report.rs` 的 `settle`、`i.done.json`、`cmd_fp_render`（没有它时补做）↔ `finish`（没传成：`retry_kick`；被打断：`sample.rs` 最后那一段）↔ 回归 10f3.queue、`tests/presence.rs` 的 `fingerprint_stored_at_once`、`fingerprint_interrupted`
