---
paths:
  - "cli/src/cmd/swarm.rs"
  - "cli/src/cmd/swarm/**"
  - "cli/src/cmd/remote/spawn.rs"
  - "cli/src/cmd/remote/host.rs"
  - "cli/src/cmd/remote/template.rs"
  - "cli/src/cmd/remote/launch.rs"
  - "macos/Sources/CcaKit/Protocol/Swarm.swift"
  - "macos/Sources/CcaKit/Model/RemoteSwarm.swift"
  - "macos/Sources/CcaApp/SwarmViews.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Order.swift"
  - "ios/App/Views/SessionsView.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Order.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/Sessions.kt"
  - "tests/swarm.rs"
---

# 多账号协作的成对修改

`cca [codex] swarm`：一个会话当领队，经 cca 注入的 MCP 服务开几个别的账号的队员（无头的会话宿主、各自的 worktree）。怎么实现、怎么测、实测和定下来的见
docs/dev/swarm.md；看板、钩子、判别器的在 `swarm-board.md`；远程会话、远程启动、结束会话别的成对修改在 `remote.md`、`launch.md`、`end-session.md`；写着 CcaRemoteKit 的，`android/kit` 同名的一起改。

- 开协作：bash `cmd_swarm`（`--allow`、`--max`、`--id`、`--review`（`review-launch.md`）、终端里多选的 `py swarm-pick`、`consent swarm`）↔ `swarm-new`（参数、输出的变量、`scope` 算同意的范围）↔
  PROTOCOL 4.2、9.6 ↔ Mac 的 `TerminalHandoff.swarm`、`SwarmSheet` ↔ 回归 10f4；范围同一套：`swarm::template_lead`（模板起的经 `CCA_GRANT`）
- 记录 `~/.cca/swarm/<编号>/swarm.json`（`state.rs`：字段、锁、700 / 600、`SWARM_KEEP`、`lead_gone`）↔ `CCA_DIR_PRIVATE` 的 `swarm/**`（回归的 `P1=`）↔ 10f4
- 领队：`mcp.rs` 的 `lead_args`（Claude Code 的 `--mcp-config=`、`--allowedTools`；Codex 的 `-c mcp_servers.cca_swarm.*`、`default_tools_approval_mode`、
  `tool_timeout_sec` 比 `swarm_wait` 最长的久）↔ `launch-args --swarm` ↔ `run_account` 的 `SWARM_ID` / `SWARM_SEAL`、`HOSTCMD` 的 `--swarm 编号:lead`、收尾的
  `py swarm-end` ↔ 10f4。agy 当不了领队（`mcp_config.json` 是共享的）：`cmd_swarm`、`template.rs` 的报错 ↔ parity.md
- MCP 工具（名字、参数、说明、出错的话）：`mcp.rs` 的 `tools_doc` 和各个 `swarm_*` ↔ docs/dev/swarm.md「怎么用」↔ `tests/swarm.rs`
- 队员：`spawn::spawn_headless`（`KEEP_ENV` 加 `SWARM_KEEP`、`CCA_SWARM_WORKER`）↔ bash 认 `CCA_SWARM_WORKER` 的几处（预先信任、Claude Code 的
  `StopFailure` 钩子 `:sf`、agy 的 `trustedWorkspaces`、`set-last` 不记上次用的）↔ 10f4 最后一段；放行参数（第 7 条：`--permission-mode default` + `Edit(//worktree/**)`、Codex 不加
  `-s`、agy `--mode accept-edits`）↔ docs/dev/swarm.md「放行程度」↔ parity.md；Codex 预先信任的 `-c projects={…}`（`guard.rs` 的 `trust_arg`：0.175.0 的 `-c`
  不认带引号的键）↔ 凭证防护的 `Opts::projects` ↔ 模型检测的 `codex_args` ↔ `tests/swarm.rs`、回归 10f3；worktree、分支的名字（`git.rs`）↔ PROTOCOL 9.6 ↔ Mac `genericSwarms`
- 宿主的 `--swarm`（`host.rs` 的 `Worker`、`LEAD_CHECK` / `CCA_SWARM_CHECK`、`CCA_SWARM_{LINGER,QUIET,STUCK}`、这一轮的 `turn`：`host/ear.rs`、停下了没人说的 `host/halt.rs`，和定时任务同一套，见 `schedule.md`）、本机的帧 `SAY` / `SAID` / `PEEK` / `TURN`
  （`local.rs`）↔ `link.rs` 的 `bridge` 不转 SAY、PEEK ↔ `tests/remote_relay.rs` 的 `swarm_turns_reach_the_other_machine`、`tests/remote_host.rs` 的
  `headless_sessions`（队员不按没人接入结束）；SAY 打进去的样子（`say_body`：括号粘贴、换行、控制字符）↔ 它的单元测试；通知带的 `kind`、`ref`：`hook.rs`、
  `agy.rs` 的 `cmd_agy_turn_wait`、`manage.rs` 的 `notify_host`；回复照会话记录读（`reply.rs`：三种工具的格式、额度用完的认法）↔ 假的队员程序 `tests/tool/fake_agent.rs`（`cca-test fake-agent`）
- 会话的 `swarm`、`turn`：`local.rs` 的 `SwarmTag`、`Turn`（编号、名字的规矩、`at` 的范围）↔ `far.rs` 的 `dir_doc` / `Said` ↔ server/README.md「会话的说明」↔
  CcaRemoteKit `Crypto.swift` 的 `SwarmTag`、`SwarmTurn`、`dirOpen` ↔ `tests/kit/phone.rs` 的 `dir` ↔ KitTests；`remote list --json`（`manage.rs` 的
  `list_doc`、`far_entry`）↔ PROTOCOL 9.1 ↔ Swift 的 `RemoteSwarmTag`、`RemoteTurn` ↔ `macos/Tests/Fixtures/remote_list.json`
- `swarm list|stop|clean`（`clean` 收 worktree、分支经 `schedule/branch.rs` 的 `retire`）：`cmd_swarm_list`（`--json`）↔ PROTOCOL 9.6 ↔ `SwarmsDoc`、`SwarmSection` ↔ `Fixtures/swarm_list.json`、回归存的 `guifx/swarm_list.json`；
  文字版的说法（`turn_word`、程序名 `product_of`）↔ Mac `Texts.swarmTurn` ↔ 10f4；
  同意项 `swarm`、`swarm_stop`、`swarm_clean` ↔ PROTOCOL 4.2 ↔ `ConsentItem`；hello 的 `swarm` ↔ PROTOCOL 2.1 ↔ `HelloDoc.swarm` ↔ `Fixtures/hello.json`
- 模板的协作：`template.rs` 的 `TplSwarm`（`--swarm-allow`、`--swarm-max`、摘要、`launch_doc` 的 `sw`、`problem` 的 `no_swarm`、`swarm_text`）↔ bash
  `remote_template` ↔ PROTOCOL 9.4 ↔ Swift 的 `RemoteTemplateSwarm`、模板弹层的「协作」↔ server/README.md「启动器」↔ `far.rs` 的 `FarSwarm` ↔
  CcaRemoteKit 的 `LaunchSwarm` ↔ 两份 ccaguest 的 `swarmJSON` ↔ KitTests；起的时候：`launch.rs` 的 `spawn_session` → `template_lead`，都不剩是 LAUNCHED 的
  `swarm` ↔ 两个手机的 `Texts.launchFailure`、刷新列表的那几个 code ↔ `start.rs` 的 `refused_text` ↔ `tests/remote_launch.rs` 的 `a_swarm_template_launches_a_lead`、回归 11b3c
- 定时任务开的协作（schedule.md「会话里」「单独的分支」）：`crew.rs` 问到的（队员的 `turn`）↔ `host/job.rs` 的 `ask_crew`、`weigh`、`crew_asks` ↔ `host.rs` 的 `crew`（队员自己不推通知）↔
  `schedule/run.rs` 的 `LEAD`、`LEAD_IN`、`LEAD_OUT` ↔ `mcp.rs` 的 `swarm_commit`（`merged`：`schedule/branch.rs` 的 `take` 当场合好）↔ 收拾时的 `swarm::tidy` ↔ `tests/schedule.rs` 的
  `a_lead_and_its_workers`、假程序的 `@start`、`@take`
- 分组的样子：`SessionOrder.swarmed`（`Order.swift` ↔ `Order.kt`）↔ Mac 的 `RemoteRow.rows`；手机上一次协作是一块（只拖得动第一行）：iOS `AppModel` 的
  `sessionBlock`、`stepSessions` ↔ Android `AppModel` 的 `sessionBlock`、`sessionBlocks`；说法：Mac `Texts` 的 `swarmTurn`、`swarmTurnHelp`、`swarmSummary` ↔
  iOS、Android `Texts` 的同名几个和 `templateSwarm`（一字不差）；演示的协作：`Demo.swift` 的 `DemoSwarm` ↔ `Demo.kt`
- 结束：领队结束就是整个协作结束（第 4 条，手机上不另加 MANAGE；定时任务的领队由它的宿主先叫队员收场：`swarm::part` ↔ `job.rs`）↔ 两个手机的 `Texts.endSessionWarning`、`manage.rs` 的 `swarm_tail`（`cca remote end` 问的那一行）↔
  docs/dev/swarm.md「手机上结束协作」
