---
paths:
  - "cli/src/cmd/remote/launch.rs"
  - "cli/src/cmd/remote/template.rs"
  - "cli/src/cmd/remote/peers.rs"
  - "cli/src/cmd/remote/local.rs"
  - "cli/src/cmd/remote/crypto.rs"
  - "cli/src/cmd/remote/host.rs"
  - "cli/src/cmd/remote/link.rs"
  - "cli/src/cmd/remote/start.rs"
  - "cli/src/cmd/remote/far.rs"
  - "tests/remote_launch.rs"
  - "tests/remote_host.rs"
  - "tests/ios_kit.rs"
  - "tests/kit/spec.rs"
  - "tests/kit/relay.rs"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Launch.swift"
  - "ios/CcaRemoteKit/Sources/CcaRemoteKit/Attachment.swift"
  - "ios/App/Views/LaunchSheet.swift"
  - "ios/App/Views/TerminalScreen.swift"
  - "macos/Sources/CcaKit/Model/RemoteLaunch.swift"
  - "macos/Sources/CcaKit/Protocol/Remote.swift"
  - "macos/Sources/CcaApp/RemoteSessionsPage.swift"
  - "macos/Tests/ContractTests/RemoteLaunchTests.swift"
  - "macos/Tests/Fixtures/remote_templates.json"
  - "server/README.md"
  - "docs/dev/launch.md"
---

# 远程启动的成对修改

只跟远程启动、远程管理有关：配对的手机、电脑照这台机器上的模板新建会话，手机请电脑做的那几样。怎么实现、怎么测见 `docs/dev/launch.md`；远程会话别的成对修改在 `remote.md`。

- 线上的格式：启动器的说明（`Kl`、标签 `cca-remote-launch`、明文的字段和长度、补齐、`DOC_MAX`）、模板的摘要 `h`、LAUNCH `0x09` / LAUNCHED `0x18`（字段、范围、`code`）：
  `server/README.md`「启动器」↔ 辅助程序（`crypto.rs` 的 `launch_seal`、`template.rs` 的 `launch_doc` / `digest`、`launch.rs` 的 `Ask::parse`、`local.rs` 的 `LAUNCH` / `LAUNCHED`）↔
  `tests/kit/spec.rs`（照文档独立写的）↔ `tests/kit/relay.rs` 的 `LAUNCH` / `LAUNCHED` ↔ CcaRemoteKit 的 `Launch.swift`（`tests/ios_kit.rs` 的 `against_the_spec`、`ios/Tests/KitTests`）
- LAUNCH 只在手机和启动器之间：会话的通道（`link.rs` 的 `bridge`）不转它 ↔ `tests/remote_launch.rs` 里经会话的通道发它的那一句
- LAUNCHED 的 `code`：`launch.rs` 的 `launch` / `pick_account` / `fail_text` ↔ `server/README.md` ↔ CcaRemoteKit 的 `LaunchResult`、iOS App 的 `Texts.launchFailure`（哪几个要刷新列表）↔ `start.rs` 的 `refused_text`
- 刚起的会话接入时的宽限：CcaRemoteKit `Attachment` 的 `freshFor`、`freshGap`（45 秒、1.5 秒）↔ `start.rs` 的 `FRESH_FOR`、`FRESH_GAP` ↔ docs/dev/launch.md；`launch.rs` 的 `SPAWN_WAIT` 比它短得多
- 起的会话：`spawn_session` 的参数 ↔ `host.rs` 的 `--headless` 那几个参数、`CCA_HEADLESS_LINGER` / `CCA_HEADLESS_IDLE` ↔ `tests/remote_host.rs` 的 `headless_sessions`；
  环境 `KEEP_ENV` ↔ docs/dev/launch.md ↔ `tests/remote_launch.rs` 核对的那几个；`CCA_REMOTE_HOSTED`：`spawn_session` ↔ bash 的 `remote_prepare` ↔ 回归 3e；
  那一头结束它：`Meta.headless` ↔ `far.rs` 的 `dir_doc` 给的 `end` ↔ `link.rs` 的 `bridge` 放行 `END` 的条件 ↔ server/README.md「会话的说明」「两头之间的通道」↔
  CcaRemoteKit 的 `SessionInfo.canEnd`、`Attachment.end`、`Frame.end` ↔ iOS 的 `TerminalScreen` ↔ `ccaguest attach --end`（`tests/ios_kit.rs`）、`tests/remote_launch.rs`
- 模板：bash `remote_template` 的参数（`--args-line`）↔ 辅助程序 `remote-template add` ↔ Mac App 的 `CcaCommand`（模板命令）；拆那一行的规矩（`sh_split`）↔ PROTOCOL 9.4；
  `args_line` 的拼法（`sh_quote`）↔ Swift 缺这一项时的 `shellQuoteIfNeeded`；`list --json` ↔ PROTOCOL 9.4 ↔ Swift 的 `RemoteTemplatesDoc` ↔
  `macos/Tests/Fixtures/remote_templates.json`、回归 11b3c 写的 `guifx3/remote_templates.json`；`problem` 的取值 ↔ Swift 的 `RemoteTemplateProblem`、`Texts`；
  模板不分 Team：旧版 App 给的 `--team`（辅助程序 `add`、bash `remote_template` 都收下、不理）、总是 null 的 `teams`、`team`、`team_name` ↔ PROTOCOL 9.4 ↔ 回归 11b3c、`tests/remote_launch.rs`；
  `list --team`（数那台服务器用得了的）和 `LaunchDoc::build` 放进说明的是同一个条件（文件夹在、有会话走那台服务器的账号）↔ `remote-allow --show` 最后一列 ↔ bash `remote_allow_launch`；
  模型等：`Tool.models`/`efforts`/`has_fast` ↔ `choices` ↔ `RemoteTemplateChoices`；`knob_args` ↔ `args_knobs`；`mo`/`ef`/`fa` ↔ `launcher_of` ↔ `Launch.swift` ↔ ccaguest；`knobs_text` ↔ `templateKnobs`
- 开关：peers.json 的 `launch`（`peers.rs` 的 `can_launch`：只有 control 的读得出 true；3.7.6 还要是手机）、`remote list --json` 的 `peers[].launch`、`launcher`（`launch::summary`）↔ PROTOCOL 9.1 ↔
  Swift 的 `RemotePeer.launch`、`RemoteLauncher` ↔ `macos/Tests/Fixtures/remote_list.json`；同意项 `remote_launch`：`cca` ↔ PROTOCOL 4.2 ↔ Swift 的 `ConsentItem`；
  hello 的 `remote_launch`、`remote_launch_machines`：`cca` ↔ PROTOCOL 2.1 ↔ `HelloDoc.remoteLaunch`、`remoteLaunchMachines` ↔ `macos/Tests/Fixtures/hello.json`
- 在别的机器上起（`cca remote launch`，docs/dev/launch.md「在别的机器上起」）：读启动器的说明 `far.rs` 的 `launcher_of` ↔ server/README.md「启动器」↔ 写的那头 `template.rs` 的 `launch_doc`；
  `remote-launch`（`start.rs`：参数、退出码、`--json` 的文档）↔ bash `cmd_remote` 的 `launch)` ↔ PROTOCOL 9.5 ↔ Swift 的 `CcaCommand.remoteStart`（超时比 `ANSWER_WAIT` 加 `FRESH_FOR` 长）、
  `RemoteLaunchStartDoc`；`start.rs` 的 `COLS`、`ROWS`、`LINE_MAX` ↔ `launch.rs` 的 `Ask::parse`、`LINE_MAX`；`peer_launchers`（`manage.rs` 的 `launcher_entry`）↔ PROTOCOL 9.1 ↔
  Swift 的 `RemotePeerLauncher`、`RemotePeerTemplate`、`RemotePeerAccount` ↔ `macos/Tests/Fixtures/remote_list.json`（`Generic.swift` 查它的不变量）
- 起的时候挑账号（docs/dev/launch.md「起的时候挑账号」）：能挑的 `template.rs` 的 `picks`（说明里的 `accounts`）↔ `launch.rs` 的 `pick_account`（同一份）；
  账号的编号是 `status.rs` 的 `account_tag`，和「账号的状态」里同一个账号的编号一样（iOS 的 `LaunchSheet` 照它找头像、额度：别分开改）；
  不认 `accounts` 的旧 App、cca 看模板那一行的 `a`、`aid`（`ANY_ACCOUNT`）；`--account`：`start.rs` 的 `pick_for` ↔ PROTOCOL 9.5 ↔ Mac App 的 `RemoteLaunchDraft`
- 会话的上限：`launch.rs` 的 `sessions_max`（服务器的级别到 3 是 100 个，不到是 7 个）↔ 服务端 `limits.rs` 的 `sessions_dev`（101）↔ `server::LEVEL`、
  `team::SERVER_NEED`；Mac App 的 `remoteTerminalLimit`（100）
- 远程管理（docs/dev/launch.md「远程管理」）：MANAGE `0x0a` / MANAGED `0x19`（`op`、字段、`code`）、说明的 `m`、`launch`：server/README.md「启动器」↔ `ops.rs`（`Op::parse`、`answer`）、
  `template.rs` 的 `for_peer` ↔ `kit/relay.rs` ↔ CcaRemoteKit 的 `Manage.swift`（`ios/Tests/KitTests`、`ccaguest manage`、`tests/ios_kit.rs`）、iOS 的 `Texts`；
  一起恢复默认别名的 `alias_reset`（范围是 `aliases.rs` 的 `bulk` 算的编号）：`team_reset_aliases` ↔ `answer` ↔ PROTOCOL 4.2 ↔ `ConsentItem` ↔ `ManageResult.consent` 的 `scope`；
  `ops.rs` 的 `WAIT` 比 `ManageWait` 短，`launch.rs` 的 `JOIN_GAP` 比 iOS 的 `AppModel.joinGap` 短；开关 `manage`、`--show` 第 7 列、
  同意项 `remote_manage`、hello 的 `remote_manage`：`cca` ↔ PROTOCOL 2.1、4.2、9.1 ↔ Swift 的 `HelloDoc`、`RemotePeer`、`ConsentItem` ↔ `macos/Tests/Fixtures`
- 后台进程：bash 的 `REMOTE_LAUNCHER_LABEL` ↔ `launch.rs` 的 `LABEL`；`plist_text` ↔ 回归 11b3c 核对 LaunchAgent 的那一条 ↔ `tests/setup.sh` 假的 launchctl 的用户域（`gui/<uid>`）；
  Linux 的记号 `REMOTE_LAUNCHER_TAG`（crontab 那两行，改了的话旧的那两行也要认得、删得掉）；`cca restore` 先 `remote_launcher_remove`（docs/dev/uninstall.md）
