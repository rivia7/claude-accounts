---
paths:
  - "cli/src/cmd/past.rs"
  - "cli/src/cmd/codex_resume.rs"
  - "cli/src/cmd/cost/sessions.rs"
  - "cli/src/cmd/review/log.rs"
  - "cli/src/cmd/session.rs"
  - "cli/src/cmd/meter/live.rs"
  - "cli/src/cmd/remote/launch.rs"
  - "cli/src/cmd/remote/schedule/again.rs"
  - "cli/src/cmd/remote/status.rs"
  - "cli/src/cmd/remote/peers.rs"
  - "cli/src/cmd/remote/template.rs"
  - "macos/Sources/CcaKit/Protocol/Cost.swift"
  - "macos/Sources/CcaKit/Model/CostTexts.swift"
  - "macos/Sources/CcaApp/CostSessions.swift"
  - "macos/Sources/CcaApp/Review.swift"
  - "macos/Tests/ContractTests/ResumeTests.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Launch.swift"
  - "ios/App/CostTexts.swift"
  - "ios/App/Model/Pages.swift"
  - "ios/App/Views/CostSessions.swift"
  - "ios/App/Views/ReviewMap.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Launch.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/Pages.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/CostTexts.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/CostSessions.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ReviewMap.kt"
---

# 续接以前的会话的成对修改

`cca resume`，App「会话与评审」里的「续接」（Mac 在终端里打开，手机请电脑的启动器打开）。怎么实现、怎么测见 docs/dev/accounts.md「续接以前的会话」、docs/dev/launch.md「在手机上续接会话」、
docs/dev/ios.md「在手机上续接会话」；那一页别的在 `review-map.md`、`cost.md`，启动器别的在 `launch.md`；写着 CcaRemoteKit 的，`android/kit` 同名的一起改（`android.md`）。

- 用哪个账号只有一处算（`past.rs` 的 `Desk::resume`）：`_gui state` 的 `cost_sessions[].resume`、`reviews[].resume`、`cca resume`、手机上的都是它，别在界面里另算 ↔ PROTOCOL 2.2、3.5 ↔ Swift 的 `SessionResume`、`ResumeWhy`（`why` 的取值）↔
  夹具 `state.json`、`Generic.swift` 的 `resumeInvariants` ↔ 回归 10f2.resume（那时的 state 存成 `$GF/state_resume.json` 给契约测试）
- 它看的几样：发布的 `session-usage.json` 的 `l`（最后用的身份）、`x`（记录没了；`sessions.rs` 的 `publish`、`record_of`）；评审记录的 `last`（`review/log.rs`）；现在开着哪个会话：三种工具写的 `live/cli-<进程号>.json` 的 `now`
  （`meter/{live,codex,agy}.rs`）↔ `session.rs` 的 `cli_open`
- 定时任务跑过的会话：`schedule/again.rs` 的 `Ran`（谁在用、文件夹、那一次的记录）、`back`（收拾掉的 worktree 再开一次）↔ `past.rs` 的 `sessions`、`Desk`、查文件夹在不在的那几处 ↔ `cca schedule open` ↔ 手机上一次运行的 `resume`（`schedule/phone.rs`，编号和会话用量那一行的一样）↔ 回归 10f6
- 命令：bash 的 `cmd_resume` ↔ `past-find`、`past-list`、`past-args` 的参数和给 `eval` 的 `PAST_…` ↔ `RESUME_USAGE`、`cca help` ↔ 两份 README ↔ PROTOCOL 的命令表、4.6 的 `resume.session`、6 ↔ Mac 的 `Handoff.resume`；
  `cca codex resume` 是 Codex 自己的（`dispatch` 的 `resume)`），两边共用 `codex_resume.rs` 的 `foreign`（要 `fork` 的）
- 参数只由 `cca resume` 定：启动器起的也是它（`spawn.rs` 的 `Spec.past`；`spawn_headless` 的命令、环境 ↔ 回归 10f2.resume 的 `rs_far`），`past-args` 在 `run_account` 登录以后再定一遍（`PAST_RESUME`：Codex 是接着还是分叉）；启动器手里的 `Plan.args` 只给风控看
- Team 不再分配、还没定的账号不当能选的：`menu` 的参数 ↔ Mac 的 `resumeAccounts`（`teamDropped`）↔ 两个手机的 `resumeAccounts`（`dropped`：`status.rs` 给能续接的手机也写，只有编号）↔ 启动器的 `dropped`（`past.rs` 的 `dropped`）
- 续接不了的原因码：`Miss::code`（`no_record`、`running`、`no_dir`）和 `need_account`、`dropped` ↔ PROTOCOL 6 ↔ LAUNCHED 的 `code`（server/README.md「启动器」、`launch.rs` 的 `fail_text`）↔ 两个手机的 `Texts.resumeFailure`、`AppModel.resume` 里顺手刷新的那几个
- 手机上不用另外打开（4.2.8 起，维护者定的：默认允许，别再加开关）：能操作这台机器的手机都能续接（`peers.rs` 的 `Peer::resumes`），只看的不能。所以有这样的手机，启动器就要在跑：配好手机（`pair --web`）、`allow … control`、换了版本以后
  （`update_after`）各跑一次 `remote_launcher_sync keep`（`remote-launcher wanted`）↔ PROTOCOL 9.2 ↔ 回归 11b3c；`remote_pair` 的 `web` 问的那句说清楚也能续接 ↔ `flow_remote_pair_--web.flow`、`tests/web_relay.rs`。
  4.2.6、4.2.7 是一个开关：`allow … resume on` 还收下、什么也不改，`off` 说改成只看；手机上 `SessionResume.ask` 那一句只说给这两版的电脑。`peers[].resume` ↔ PROTOCOL 9.1（App 不读）；hello 的 `resume` ↔ PROTOCOL 2.1 ↔ `HelloDoc.resume` ↔ `hello.json`、回归 10g
- 会话的编号（`status.rs` 的 `session_tag`，`launch.rs` 的 `of_session` 照它找回来）：会话用量那一行第 15 样、评审导图第 8 样（`Again::row`），明文的 `resume`、`resume_launch` ↔ docs/dev/remote.md「手机上的账号」↔ CcaRemoteKit 的 `HostResume`、`HostStatus.canResume`、`resumeLaunch` ↔
  两份 ccaguest 的 `resumeJSON`、`statusJSON` ↔ `tests/kit/phone.rs`、两份 KitTests ↔ 两份 Demo（`past(n)`、`again`）。会话 id 不给手机
- 启动器的说明的 `rs`（`template.rs` 的 `for_peer`）、LAUNCH 的 `s`（`Ask::parse` 的 `What::Session`：不和 `t`、`h`、`l`、`d` 一起）↔ server/README.md「启动器」↔ `LauncherInfo.canResume`、`LaunchAsk.payload(session:)`（Kotlin 的 `resumePayload`）↔ 两份 ccaguest 的 `launcherJSON`、`resume` ↔
  `kit/spec.rs`、`kit/phone.rs` 的 `against_the_spec`、`a_phone_resumes_a_session`、`tests/remote_launch.rs`
- 说法三端一样：`CostTexts` 的 `resume`、`resumeOther`、`resumePick`、`resumeReview`、`resumeWith`、`costSessionsTip`；为什么要选一个：Mac 照 `why` 说得具体（`resumeNote`），两个手机分不出来，只说「在这里用不了」（`resumeWhy`）。菜单：Mac 和 iOS 的 `SessionResumeItems`（`whole`：导图的卡片上只有这一个）↔ Android 的 `ResumeItems`（子菜单换成翻一页：`ResumePage`）
- 列表里的一行照会话认，不照第几个（刷新时换了先后，开着的菜单会续接到别的会话上）：Mac 的 `CostSession.id`、`ReviewedSession.id` ↔ 两个手机的 `CostSessionItem.id`、`ReviewedItem.id`（`HostResume.id`）↔ `AccountPagesTest` 的 `rowsFollowTheirSession`
