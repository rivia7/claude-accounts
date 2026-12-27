---
paths:
  - "cli/src/cmd/session/limit.rs"
  - "cli/src/cmd/session.rs"
  - "macos/Sources/CcaKit/Protocol/SessionLimits.swift"
---

# 会话限制的成对修改

官方账号的会话并发和新建频率的限制（4.0.21 起，第三方 API 账号不限）和能调的那几项（4.0.22 起：`cca session-limits`、Mac App 设置里的「会话限制」、手机经远程管理改）。
分两组各算各的：Claude 的（名字带 `claude_`，默认更严：维护者要的，改默认的数先问），ChatGPT、Gemini 的；4.1.18 及以前三种工具是一份。
怎么实现、怎么测见 docs/dev/usage.md「命令行会话登记」；并行评审的排队（`REVIEWER_WAIT`）在 `review-record.md`；远程管理的帧、启动器别的成对修改在 `launch.md`。

- 能调的几项：`limit.rs` 的 `KNOBS`（项、默认、最大、能选的；默认的数也写在 `cca help`、两份 README、docs/dev/usage.md 里）↔ config.json 的 `session_limits`（`CFG_KEY`，只写和默认不一样的）↔
  PROTOCOL 2.2 的 `config.session_limits`（`doc`）↔ Swift 的 `SessionLimitsSetting`（`Key`、`groups`）↔ `macos/Tests/Fixtures/state.json`、`FlowTests` ↔ `status.rs` `host_of` 的 `session_limits` ↔
  CcaRemoteKit、`android/kit` 的 `HostSessionLimits`（`keys`、`groups`；`ManageOp.sessionLimitRange` 是最大的那个 `max`）↔ 两份 ccaguest 的 `limitsJSON` ↔ `tests/kit/phone.rs` ↔ 两份 Demo 的 `limitDefaults`、`limitsDoc`
- 命令：bash 的 `cmd_session_limits` ↔ 辅助程序 `session-limits`（`status`、`项 数`、`default`；stdout 一句话，退出码 3 是不认的项、数）↔ PROTOCOL 的命令表、`result.code` 的 `session_limits` ↔
  Swift 的 `CcaCommand.sessionLimit`、`ResultCode.sessionLimits` ↔ 回归里 `cca session-limits` 那四条；MANAGE 的 `session_limit`（`i`、`x`）：`ops.rs` 的 `Op::SessionLimit` ↔
  server/README.md「启动器」↔ `ManageOp.sessionLimit` ↔ 两份 ccaguest 的 `manage … session_limit` ↔ `kit/relay.rs` 的 `MANAGE_CCA` ↔ `tests/kit/phone.rs`、`tests/remote_launch.rs`
- 说法：`limit.rs` 的 `describe`（改完说的那句）↔ iPhone、Android 的 `Texts.sessionLimitSaid`（电脑没说时手机照它说）；组名、一项的名字、选项：Mac 的 `Texts.sessionLimitWho`、`sessionLimitLabel`、`sessionLimitChoice` ↔
  iPhone、Android 同名的三个（一字不差）；拦下时那几句（`SessionBlock`、`RateScope`）↔ 回归、`tests/swarm.rs` 查的字；远程启动满额（`account_busy`）的说法不写死个数（上限能调）：`launch.rs`、`start.rs` ↔ 两个手机的 `Texts.launchFailure`
