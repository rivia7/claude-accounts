---
paths:
  - "cli/src/cmd/remote/hook.rs"
  - "cli/src/cmd/remote/popup.rs"
  - "cli/src/cmd/remote/host.rs"
  - "cli/src/cmd/remote/host/codex_wait.rs"
  - "cli/src/cmd/remote/vt.rs"
  - "cli/src/cmd/codex.rs"
  - "cli/src/cmd/agy.rs"
  - "tests/tool/fake/codex.rs"
  - "tests/tool/fake/agy.rs"
  - "tests/tool/fake_client.rs"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Push.swift"
---

# Codex、Antigravity 通知（和这台 Mac 上弹的）的成对修改

只跟 Codex、Antigravity 会话的「做完了 / 在等你」、三种工具在这台 Mac 上弹的通知、经同样的钩子和终端标题说的会话的内容简介有关（Claude Code 的钩子本身在 `remote.md`）。怎么实现、怎么测见 docs/dev/remote.md「Codex、Antigravity 的通知」。

- Codex 的 notify：`codex.rs` 的 `codex_launch_args` 写的 `-c notify=[<cca>, "_remote-hook", "--codex"(, "--run"|"--mark", 账号目录名, 进程号)(, "--then", 用户的)]` ↔ bash 的 `_remote-hook`（`shift` 以后原样交给 `py remote-hook`）↔ `hook.rs` 的 `cmd_remote_hook` / `codex_hook`（`--codex [--run|--mark 目录名 进程号] [--then JSON] 载荷`；`--run`、`--mark` 见 cost.md）↔ 假 codex（`tests/setup.sh` 的 `codex_notify`、`hold_after`、`cca-test codex-notify`）：开着的会话的命令行里写着这条命令，改名、改参数的话旧的写法也要一直认
- Codex 在等你：`CODEX_NOTIFY_TUI`（tui.* 那三项）↔ `vt.rs` 的 `osc_note_text`（认哪种序列）↔ `hook.rs` 的 `codex_osc_note`（认哪几句英文，Codex 换了写法跟着换）↔ `codex_probe` 探测时带的（`CODEX_NOTIFY_PROBE` + `CODEX_NOTIFY_TUI`：和启动时加的要是同一套，不然探测说认、启动时报错退出）↔ 假客户端的 `osc`、假 codex 的 `codex_osc` / `codex_nocfg`；`probe.json` 的 `notify`：探测的做法变了要让旧的缓存失效（读缓存时要求有这一项）
- Codex 在等你的先压着、停下来等你一会儿了才推：`vt.rs` 的 `osc_state`（OSC 7501 的写法：Codex 的 `terminal_program_status.rs`，`state=` 的取值、`app=codex`）↔ `hook.rs` 的 `Until`（哪一种等 Codex 停下来等你、哪一种等它不干活：照 Codex 的 `desired_program_status` 什么时候报 blocked）↔ `host/codex_wait.rs`（规矩、`CODEX_NOTE_WAIT`、`CCA_CODEX_NOTE_WAIT`）↔ 假客户端的 `state`、`note` ↔ `tests/remote_relay.rs` 的 `codex_waits_are_told_when_codex_stops` ↔ docs/dev/remote.md；没报过状态的 Codex 照旧当场推（假 codex、`codex_notes_reach_the_other_machine` 测的是这一种）；notify 推来的「做完了」等这一轮的最后一帧再定：`host.rs` 的 `done_reqs` / `done_tick` / `DONE_SETTLE`（比 `manage.rs` 的 `notify_host` 等回话的 1 秒短）↔ `local.rs` 的 `NOTIFIED`（只回这台机器上说 `NOTIFY_REQ` 的）↔ `notify_host` 的 Ok(true) ↔ `hook.rs` 的 `deliver` / `deliver_to`（不弹）↔ `codex_wait.rs` 的 `absorbs_done` ↔ 假客户端的 `;;`、`spawn`、`sleep` ↔ `codex_waits_are_told_when_codex_stops`
- Codex 另起的会话做完了不推：`hook.rs` 的 `side_turn`（会话库 `threads.source` 的写法：Codex 的 `SessionSource` / `SubAgentSource`，换了写法跟着换）、`title_reply`（生成标题那一次的回复）↔ `codex.rs` 的 `thread_row`（库在哪：`CODEX_SQLITE_HOME` ↔ bash 的 `codex_env`）↔ `codex_notes_reach_the_other_machine`
- Codex 交互不交互（`codex_interactive`）：`CODEX_BATCH` ↔ `settings.rs` 的 `CODEX_VALUES`（带值的选项）↔ 新版 codex 的子命令（`codex --help`）
- agy 的状态栏命令：`agy_launch_args` 写的（`meter.rs` 的 `status_command`：辅助程序在时直接起 `agy-statusline`，不在时 `<cca> _agy-statusline`）参数 `账号目录名 会话标记 [--pid 进程号 [--quiet]] [--then 命令]` ↔ bash 开头那一行（找到辅助程序就交给 `agy-statusline`）↔ `cmd_agy_statusline`（也认没有会话标记、没有 `--pid` 的旧写法）↔ 假 agy 的 `statusline`（`agy_states` 的「状态 [ask] [task] [sub] [queued] [conv=…] [reply] [ctx=…] [quota=…] [model=…] [usd=…]」、`agy_title`、`hold_after`）；`AGY_BUSY`、`turn_step` / `agy_bg` / `resolve_topic` 用到的状态栏 JSON 的字段（`agent_state` 的取值、`tool_confirmation_pending`、`task_count`、`subagents` 的 `status`、`pending_input_count`、`conversation_id`、`conversation_title`、`cwd`）↔ agy 的文档
- agy 排上的通知等一会儿再推：`spawn_waiter` 起的 `agy-turn-wait 账号目录名 会话标记 编号 done|failed|ask [会话宿主的编号 | 进程号.启动时间]` ↔ `cmd_agy_turn_wait`（等着的进程还在跑时换了版本：新的辅助程序也要认旧的参数）；到点时会话结束了的不推：`to_deliver` ↔ `session.rs` 的 `cli_run_over` ↔ bash 的 `session_close`（紧跟工具退出）；`agy-turns/<会话标记>` 的一行 JSON（`Turn::line` / `parse`，3.7.11 及以前的「状态 0|1 0|1」也认）；`AGY_DONE_WAIT`、`AGY_ASK_WAIT`、`CCA_AGY_NOTE_WAIT` ↔ docs/dev/remote.md ↔ 回归 10f2
- 套着另起的 cca 不算外面宿主的（通知、简介、`hs`）：`host_in`（只认宿主直接起的进程下面的）↔ `cli_run_live_among` ↔ `spawn_session`（无头的宿主直接起 cca）↔ `nested_runs_are_not_the_outer_session`
- 通知的字：`codex_done`、`codex_osc_note`、`agy_note` 的标题照 Claude Code 的那几种写（`done_text`、`ask_text`）；按标题结尾的「做完了」挑声音：`popup.rs` 的 `sound`、iOS 的 `NoteSound`（CcaRemoteKit 的 `Push.swift`，额度的通知照 `event` 挑）↔ 这几处的标题
- 这台 Mac 上弹：config.json 的 `popup`（`popup::on`）↔ `cca help` 的配置说明（只在 macOS 上的那一段）↔ README（两份）↔ docs/dev/remote.md。测试里弹的都要到假的 osascript：回归沙箱的（`tests/setup.sh`）、suite 设备的（`kit::fleet` 的 `OSASCRIPT`）；新的测试夹具里起 cca 的 Codex / agy 会话、`remote-hook --codex`、宿主的 codex 会话、带着 `CLAUDE_CODE_ENTRYPOINT=cli` 调 `remote-hook` 时，PATH 上也放一个
- Claude Code 在这台 Mac 上弹（`hook.rs` 的 `cmd_remote_hook`，只给 `CLAUDE_CODE_ENTRYPOINT` 是 cli 的）：`accounts.rs` 的 `claude_hooks` 带不带那三个钩子（远程会话开着或者 `popup_on`）↔ 回归 3e 的 `rs_pop`、`fx.rs` 的 `hookless`（先 `strip_notify`：popup 开着时官方账号的 `--settings` 里都有它们）；认用户自己会弹的钩子（`user_pops`：读哪几份设置、`NOTIFIER_WORDS`、matcher 的规矩、`words` 怎么找脚本）↔ docs/dev/remote.md「cca 自己带的钩子」↔ 回归 3e 最后那几条、`hook.rs` 的 `users_own_popups`
- 会话的内容简介（PROTOCOL 9.1 的 `topic`，docs/dev/remote.md「会话的内容简介」）：Claude Code 的终端标题（`vt.rs` 的 `osc_title`、`hook.rs` 的 `claude_topic`：前面的记号、默认的「Claude Code」，Claude Code 换了写法跟着换）、Codex 的 notify（`codex_topic`：`title_reply`、`thread_row` 的 `name`，Codex 换了库的写法跟着换）、agy 的状态栏命令（`agy_turn` 的 `Noted.topic`：`conversation_title`，没有时按 `conversation_id` 查 `annotations/<会话 id>.pbtxt` 和 `conversation_summaries.db`，agy 换了写法跟着换）→ `manage.rs` 的 `topic_host`（`TOPIC_REQ`）→ `host.rs` 的 `set_topic` → `link.rs`（`TOPIC_GAP`）↔ 假客户端的 `title` ↔ `tests/remote_relay.rs` 的 `pair_list_attach`、`codex_notes_reach_the_other_machine`、`agy_topics_reach_the_other_machine`；怎么清理、最长几个字（`local.rs` 的 `topic_text`、`TOPIC_MAX`）↔ `server/web/core.js` 的 `TOPIC_MAX`、`dirOpen` ↔ CcaRemoteKit 的 `SessionInfo.topicMax`、`dirOpen` ↔ Mac App 的 `RemoteSession`（`plainLine`，80）↔ `tests/kit/phone.rs` 的 `dir`、`tests/web_relay.rs` 的 `the_same_numbers`
