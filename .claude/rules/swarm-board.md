---
paths:
  - "cli/src/cmd/swarm/board.rs"
  - "cli/src/cmd/swarm/inject.rs"
  - "cli/src/cmd/swarm/route.rs"
  - "cli/src/cmd/swarm/result.rs"
  - "cli/src/cmd/swarm/mcp.rs"
  - "cli/src/cmd/remote/ops.rs"
  - "macos/Sources/CcaKit/Protocol/Swarm.swift"
  - "macos/Sources/CcaApp/SwarmViews.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Board.swift"
  - "ios/App/Model/Swarm.swift"
  - "ios/App/Views/SwarmViews.swift"
  - "android/kit/src/main/kotlin/com/cca/remote/kit/Board.kt"
  - "android/app/src/main/kotlin/com/cca/remote/model/Swarm.kt"
  - "android/app/src/main/kotlin/com/cca/remote/ui/SwarmViews.kt"
  - "tests/swarm.rs"
  - "tests/tool/fake_agent.rs"
---

# 多账号协作的看板、判别器的成对修改

一次协作共用的看板（派的活、每一轮的结果、判别器的结论、成员贴的话）经三种工具的钩子进每个会话，判别器建议一件活交给哪个工具、哪个模型。
怎么实现、怎么测见 docs/dev/swarm.md「共享看板和判别器」；协作别的成对修改在 `swarm.md`；写着 CcaRemoteKit 的，`android/kit` 同名的一起改。

- 看板（`board.rs`：`board.jsonl` 的字段、`LINE_MAX`、`FULL_MAX`、`line_of` 的写法、`HEAD`、`SNAP_MAX` / `DELTA_MAX` 和放不下时那两句、`shown_to`）↔
  docs/dev/swarm.md「看板上有什么」「怎么到每个会话」↔ `tests/swarm.rs` 的 `the_board_is_shared`、`hooks_hand_each_member_the_new_lines`；
  `swarm board --json`、`--entry N --json`（`board_doc`、`entry_doc`）↔ PROTOCOL 9.6 ↔ Swift 的 `SwarmBoardDoc`、`SwarmBoardEntryDoc` ↔
  `macos/Tests/Fixtures/swarm_board*.json`、回归 10f4 存的 `guifx/swarm_board*.json`（`Generic.swift` 查不变量）
- 钩子：`swarm-hook` 的输出（Claude Code、Codex 的 `hookSpecificOutput`，agy 的 `injectSteps`、`CHECKPOINT`）↔ `inject.rs`（`hook_command`、
  `claude_hooks`、`codex_hooks_arg`；`codex_trust_hash` 照 Codex 的算法：变了单元测试的三组数跟着换（用真的 Codex 重新写下）；`agy_plugin`、`AGY_SERVER`、`agy_allow`）↔
  `accounts.rs` 的 `claude_hooks`、`codex.rs` 的 `codex_probe` 的 `hooks`（`CODEX_HOOKS_SINCE`）、`agy.rs` 的 `agy_permissions`、`git.rs` 的
  `exclude_plugin` ↔ bash 开头的 `_swarm-hook`（开着的会话里写着这条命令：改名的话旧名字也要一直认）、`run_account` 的 `CCA_SWARM_LEAD` ↔ 回归 10f4；
  宿主替 Codex 的队员选不信任：`host.rs` 的 `review_scan`（认的那两句英文，Codex 换了写法跟着换）、`REVIEW_LOOK` ↔ `result.rs` 的 `untrusted`
- MCP 的 `swarm_route`、`swarm_post`、`swarm_board`、队员的服务（`--worker`）、`swarm_send` 的两种、`swarm_wait` 的 `posted_to_you`：`mcp.rs` ↔
  docs/dev/swarm.md「MCP 工具和说法」↔ `tests/swarm.rs` ↔ 假的队员程序的 `@post`、`@board`（`fake_agent.rs` 的 `mcp_command`：三种工具放 MCP
  服务的地方，`mcp.rs` 的 `worker_args`、`inject::agy_plugin` 改了跟着改）
- 宿主贴的结果（`result.rs` 的说法、`FILES_SHOWN`、`SUMMARY_MAX`、`summary_of` 认的「摘要：」↔ 队员的开场白 `opening`；`host.rs` 的 `RESULT_LOOK`）↔
  docs/dev/swarm.md ↔ `tests/swarm.rs`
- 判别器（`route.rs`：`KINDS` 和说法、`guess`、`DEFAULT` / `DEFAULT_SINCE`、排掉和往后排的理由、`swarm_judge` 的输入输出和 `JUDGE_WAIT`、
  `route-history.jsonl`）↔ docs/dev/swarm.md「判别器」↔ PROTOCOL 9.6（`swarm route --show --json`、判一次的 `--json`）↔ Swift 的 `SwarmRouteDoc`、
  `SwarmKind` ↔ `Fixtures/swarm_route.json`、回归存的 `guifx/swarm_route.json` ↔ `tests/swarm.rs` 的 `the_judge_advises`
- Claude 的 safeguards：`reply.rs` 的 `Flag`（认 `refusalRetry`、`model_refusal_fallback` 那几个名字，Claude Code 换了写法跟着换）↔ 假的队员程序的
  `@flag` ↔ `result.rs` 的说法、`record_flag` ↔ `route.rs` 的 `Guard`、`flagged_in`、`is_claude`、`SAFEGUARD_RULE` ↔ `mcp.rs` 的 `safeguard_prop`、
  `hint`、`worker_doc` 的 `safeguard` ↔ docs/dev/swarm.md「Claude 的 safeguards」↔ PROTOCOL 9.6 ↔ 三个 App 的 `swarmRouteAbout` ↔
  `tests/swarm.rs` 的 `safeguards_keep_work_off_claude`
- 手机：MANAGE `swarm_board`（`w`、`f`、`e`）、`swarm_route`（`c`、`ms`、`r`）：`ops.rs` 的 `Op::parse`、`swarm_reply`（启动器自己答：`swarm::phone_board`、
  `route_change`、`route_doc`，`route_spec_ok`、`ROUTE_MODELS_MAX`）↔ server/README.md「启动器」↔ CcaRemoteKit 的 `Board.swift`、`Manage.swift` ↔
  两份 ccaguest 的 `swarm` ↔ KitTests、`KitTests.kt` ↔ `tests/kit/phone.rs` 的 `a_phone_manages_the_host`（协作那一段）；领队说明里的 `swarm.board`
  （`SwarmTag`）↔ server/README.md「会话的说明」↔ CcaRemoteKit 的 `SwarmTag.board`；说法：两个手机的 `Texts.swarmBoard*`、`swarmRoute*`
  一字不差（`swarmRouteSaved` ↔ `swarm-route --set` 说的那句）↔ Mac 的 `Texts` 同名几个；演示的看板 `Demo.swift` 的 `DemoSwarm` ↔ `Demo.kt`
