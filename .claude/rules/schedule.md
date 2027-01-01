---
paths:
  - "cli/src/cmd/remote/schedule.rs"
  - "cli/src/cmd/remote/schedule/**"
  - "cli/src/cmd/remote/host/{job,ear,halt}.rs"
  - "tests/schedule.rs"
  - "tests/tool/fake_agent.rs"
  - "macos/Sources/CcaApp/SchedulePage.swift"
  - "macos/Sources/CcaKit/Model/ScheduleDraft.swift"
  - "macos/Sources/CcaKit/Model/ScheduleTexts.swift"
  - "macos/Sources/CcaKit/Protocol/Schedule.swift"
  - "macos/Tests/ContractTests/ScheduleTests.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Schedule.swift"
  - "ios/App/ScheduleTexts.swift"
  - "ios/App/Model/Schedule.swift"
  - "ios/App/Model/DemoSchedule.swift"
  - "ios/App/Views/ScheduleViews.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Schedule.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/Schedule.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/DemoSchedule.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ScheduleTexts.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/ScheduleViews.kt"
---

# 定时任务的成对修改

定下来的、怎么做的、怎么测见 `docs/dev/schedule.md`；会话模板、启动器、起会话、远程管理别的在 `launch.md`，续接在 `resume.md`，钩子和通知在 `notify.md`，协作的领队在 `swarm.md`。

- 命令：`cli.rs` 的子命令、选项、`USAGE` ↔ bash 的 `cmd_schedule`（`schedule_rows`、`schedule_ask`、`schedule_change`，`cca help`、`cca schedule --help` 两处的字）↔ PROTOCOL 9.8 的表 ↔ `CcaClient.swift` 的 `schedule…` ↔ `phone.rs` 替手机拼的那几条 ↔ 回归 10f6；
  题号 `schedule.preset`、`schedule.tool`、`schedule.template` ↔ PROTOCOL 4.6；同意项 `schedule_drop`（范围是这一次运行）：`cca` ↔ PROTOCOL 4.2 ↔ Swift 的 `ConsentItem` ↔ `ops.rs`（手机上同意了的由启动器带上范围）
- `--json`（`cli.rs` 的 `doc`、`run_doc`、`task_doc`、`pick_doc`、`preset_docs`；状态、原因码：`record.rs`、`pick.rs`、`run.rs` 的 `Miss`）↔ PROTOCOL 9.8 ↔ `Protocol/Schedule.swift` ↔ `macos/Tests/Fixtures/schedule_{list,run,pick}.json`、`events_schedule_drop.jsonl`（回归 10f6 另存一份真的，`ScheduleTests.swift`、`Generic.swift` 都查）；
  能力 `hello.schedule`：`gui_hello` ↔ PROTOCOL 2.1 ↔ `HelloDoc` ↔ `Fixtures/hello.json` ↔ 回归 10g
- 手机要的（`schedule_…` 那几个 op、字段的先后、回话的 `schedule` / `run` / `pick` / `started` / `same`、原因码）：`server/README.md`「启动器」↔ `phone.rs`（`Ask`、`Phone`）、`ops.rs` 的 `Op::Schedule` ↔ CcaRemoteKit 的 `Schedule.swift` ↔ `android/kit` 的 `Schedule.kt` ↔ 两个 `ccaguest` 的 `schedule`（参数、输出一样）↔
  两份 KitTests（`tests/kit/phone.rs` 的 `KIT_CHECKS` 数着）↔ `a_phone_plans_tasks`；`PlanOut` ↔ 两份 `TestDriver`；账号的状态里的 `schedule`：`status.rs` ↔ remote.md「手机上的账号」↔ `HostStatus.hasSchedule`。给手机的只有短名字和按配对算的编号（会话 id、提交号、账号表的键不给）；
  看不到账号的那几次只有 `RUN_SEEN` 以外的；没起成的原因：`Miss.who`、`Retry.who`、`Run.who`（说的是哪个账号）↔ `phone.rs` 的 `said`、`plain`（看不到它的换一句；原因码多了一种时看要不要加）↔ 推的通知（`status.rs` 的 `note_phones`：一个配对写一份）
- 三个 App 的字：`ScheduleTexts.swift`（Mac、iPhone 各一份）↔ `ui/ScheduleTexts.kt`：同名的一字不差；什么时候跑、做得怎么样、为什么用这个账号是 cca 说的（`when.rs`、`cli.rs` 的 `outcome`、`pick.rs` 的 `why`），App 里不另写
- 两个手机：`Model/Schedule.swift`（`ScheduleShelf`、`ScheduleDraft`、`ScheduleRunPage`）↔ `model/Schedule.kt`，`DemoSchedule.swift` ↔ `DemoSchedule.kt`，`AppModel` 的「定时任务」一节同名（`scheduleEvery`、`followSchedules`……），`Views/ScheduleViews.swift` ↔ `ui/ScheduleViews.kt`，都照 Mac 的 `SchedulePage.swift`；
  Android 的 `ScheduleTest.kt` 照演示数据走一遍；截图 `ios/test.sh` ↔ `android/box.sh` 的 `shots_on`、`-screen schedule…` ↔ `--es screen schedule…`；差别写进 ios.md、android.md 的对照
- 没人看着：`CCA_SCHEDULED=运行的编号[:sf]`（`schedule.rs` 的 `SCHEDULED`、`run.rs` 的 `with`）↔ bash 里认它的四处（`interactive`、`agy_env`、`core_offer`、`child_env` 去掉它）↔ `accounts.rs`（不记上次用的账号）、`safeguard.rs`、`hook.rs`（一定装钩子）↔ `fake_agent.rs` ↔ 回归 10f6、3e。启动路上新加的问题要想好这时候没人答。
  它在会话里安排不了以后的事：`cli.rs` 的 `inside`（会改任务的几条命令、`template.rs` 的 `add`、`rm`；新加的会改它们的命令也要看它）↔ 环境变量 `CCA_IN_SCHEDULE`（`INSIDE`：bash 的 `child_env` 带上；别放进 `KEEP_ENV`，你从会话里起的远程会话不算它的）↔ `swarm/state.rs` 的 `SWARM_KEEP`、`swarm.rs`（队员接着带）↔ `tests/setup.sh` 三个假程序记的 `ENV:` ↔ 回归 10f6、`a_run_does_not_plan_more`、`tests/swarm.rs`；Claude Code 自己的定时：`accounts.rs` 的 `run_args`（`CLAUDE_CODE_DISABLE_CRON`，换版本时重新核）↔ 10f6
- 起会话：`run.rs` 的 `with`、`args_of` ↔ `spawn_session`、`launch.rs` 的 `KEEP_ENV` ↔ 宿主的 `--job`（`host.rs`）；测试用的时限 `JOB_KEEP` ↔ `job.rs`、`clock.rs` 读的环境变量 ↔ `tests/schedule.rs`
- 这一轮怎么样了（`ear.rs`、`halt.rs`：`job.rs` 和协作的队员同一套）：终端标题的记号（`accounts.rs` 的 `run_args` 打开标题）、OSC 7501（bash 的 `agy_env`）、通知带着的 `kind`（`host.rs` 的 `note_kind`）↔ 各工具换版本时重新核（schedule.md「三种工具」）↔ `fake_agent.rs` 照着演 ↔ 回归 10f4、10f6；最后那条回复的读法在 `swarm/reply.rs`，和协作的队员共用。`RULES` 里「没有发现」那四个字 ↔ `job.rs` 照它不弹通知 ↔ `preset.rs` 各个任务的话
- 现成的任务（`preset.rs` 的 `ALL`；要改的是写定了的文件的，`files` 里写上：被 git 忽略时先说）↔ schedule.md「现成的任务」的表 ↔ parity.md、两份 README 写的几个 ↔ 两份 `DemoSchedule`、`Fixtures/schedule_list.json` 里的那几个。用到的命令 Claude Code 改了的跟着改
- 挑账号：`pick.rs` 的 `class` ↔ `usage.rs` 的 `use_first`（同一条规则）；基础套餐照 `Tool` 的档位（new-model、套餐改名时看）；订阅到哪天 `codex.rs` 的 `subscription_until`；用以前再查一次：`pick.rs` 的 `found` ↔ `cca usage --json` 的 `error_code`（PROTOCOL 3.1，多了一种时看是不是现在用不了）↔ 假的 `usage`（`usage-bad`）；`Cand::doc` ↔ `read`（手机照那条 cca 说的答，`CODES`）；`ASKS…` 几个时限 ↔ `CcaClient` 的 `.schedulePick`、PROTOCOL 1
- 在仓库里留下的：`branch.rs` 的目录名、分支名 ↔ `schedule::gone`（`link/shared.rs` 的 `trusted_dirs`、`drop_gone`）↔ uninstall.md；`~/.cca/remote/schedule` 在 `CCA_DIR_PRIVATE` 里。收拾 worktree 的都经 `clear`、`retire`（`swarm clean`）：会丢东西的（`needed`）留着，别处别直接 `worktree remove`；队员的照分支名（`swarm/…`）认
- 做完以后有人接着聊：`job.rs`（`taken`、`collect`、`job_over`）和 `record.rs`（`ok`、`settle`）一起看，宿主写的和它没写完时读出来的要一样。没有宿主替它收的改动只经 `branch.rs` 的 `again`：`sweep`、`gather`（合并、不要、删任务以前）、续接的会话结束时（bash `run_account` 最后的 `py remote-schedule back` ↔ `cli.rs` 的 `back`）↔ 回归 10f6、`changes_after_the_session`
- 要不要后台进程：有开着的任务（`clock.rs`）↔ `py remote-launcher wanted` ↔ bash 每条改任务的命令最后的 `remote_launcher_sync keep` ↔ `tests/schedule.rs`、回归 10f6
