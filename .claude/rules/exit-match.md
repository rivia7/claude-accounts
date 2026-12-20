---
paths:
  - "cli/src/cmd/session/exit_match.rs"
  - "macos/Sources/CcaApp/Prompter.swift"
  - "macos/Sources/CcaApp/RouteSection.swift"
---

# 打开前比对、几种同意的办法的成对修改

打开账号的浏览器、桌面 App 以前比它报给网站的时区、语言和出口所在地，对不上时先问（bash 的 `exit_match`）；同意的办法不止一种时用 `consent_choose`。怎么实现、怎么测见 docs/dev/isolation.md「打开前比对」、docs/dev/gui-contract.md；时区跟出口（`cca tz`）在 isolation.md「时区跟出口」。

- 比的：`exit_match.rs` 的 `look`（打出 `EM_*`，bash `eval`）↔ bash 的 `exit_match`；参数 `look|keep|say` ↔ `cmd_tz`、`cmd_check` 的 `exit_match_say`。账号的浏览器只从 `open_chrome` 打开（不先比对的 `chrome_start` 别处不调）
- 对不上的那一条 `国家:时区:语言`（`Sides::sign`，**写法定了就不改**：存着的认它）↔ state 的 `exit_match_ok`（`core/ctx.rs` 里留着的那张名单）↔ 同意的范围 `账号目录名:国家:时区:语言`（`EM_SCOPE`）↔ `CCA_EXIT_MATCH` ↔ PROTOCOL 4.2
- 语言：`SPOKEN` ↔ `browser/identity.rs` 的 `languages_for_country`（cca 给独立浏览器设的不能自己对不上：单元测试守着）；桌面 App 的 bundle id（`app_lang`）↔ bash 的 `claude_app_path`、`codex_app_path`、`agy_app_path`
- 几种同意：`consent_choose` 的 `choices`、`refuse`、`项.值:范围` ↔ PROTOCOL 4.2、4.3、4.6 的 `consent.<item>` ↔ Swift 的 `ConsentEvent.choices`、`Prompter.choose`（默认的实现照是 / 否问）、`AlertPrompter`、`CcaClient` 带着同意重来的那一段 ↔ 夹具 `events_exit_mismatch.jsonl`（回归 10g 存一份真的给契约测试）
- 原因码 `exit_mismatch`：bash ↔ PROTOCOL 4.1 ↔ `FailCode`、`ConsentItem`
- `CCA_DIALOG`：`launchers.rs` 的模板（退出码 10 不再弹）、bash 的 `browser_open` ↔ 不带给工具和后台任务的几份名单：`child_env` 的 `UNSETS`、`main` 开头后台任务的那一行、`presence.rs` 的 `BG_ENV_DROP`、`corenet/keep.rs` 的 `KEEP_ENV_DROP`；对话框的参数（`cca-ask` 标题 说明 按钮…，打印第几个）↔ `tests/setup.sh` 假的 osascript
- 给人看的：`health.json` 的 `timezone`、`languages`（`gui.rs` 的 `cmd_health_save`，PROTOCOL 3.3）→ `exit_match.rs` 的 `state_view` ↔ PROTOCOL 2.2 的 `exit_match` ↔ Swift 的 `ExitMatch`、`RouteSection` ↔ 夹具 `state.json`
- 手机：`status.rs` 的 `tz_diff`（`{t, muted?}`，只给能远程管理的、和 `tz` 一起）↔ docs/dev/remote.md ↔ CcaRemoteKit、`android/kit` 的 `AccountExitDiff` ↔ 两份 ccaguest 的 `statusJSON` ↔ `ios/Tests/KitTests`、`KitTests2.kt` 的 `exitTzChecks`（`KIT_CHECKS`）↔
  iOS、Android 的 `ExitTzSection` ↔ 演示的「个人」（`Demo.swift` ↔ `DemoAccounts.kt`：打开开关就去掉）
- 沙箱：`CCA_LOCALTIME`（`session.rs` 的 `system_local_tz`，只在换过主目录时认）↔ `tests/setup.sh` 的 `$T/localtime`、regress.sh 里每一处 `env -i`、`tests/kit/fleet.rs`：新加的 `env -i` 漏了它，就照跑测试的这台机器的时区比；系统的语言 ↔ `setup.sh`、`fleet.rs` 写的 `.GlobalPreferences.plist`（另起的主目录没有它：打开时多一句「没法比对语言」）
