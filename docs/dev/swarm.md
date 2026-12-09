# 多账号协作（`cca swarm`）

一个会话当领队，按用户圈定的账号开几个队员：每个队员是那个账号自己的完整会话（自己的配置目录、设备标识、出口、额度），在各自的
git worktree 里并行干活；领队经 cca 注入的一组 MCP 工具派活、等结果、看改动、替队员提交。三种工具的账号能混在一起用（Claude、ChatGPT、
Gemini）。2026-12-08 研究过两条路（Claude Code 自带的 agent teams 做不成多账号：队员跑在领队进程里只能用领队的登录，换了配置目录的分屏队员
收不到信），2026-12-09 维护者选了 cca 自己协调的这一条，并定了下面几条。还没发布。

## 定下来的（2026-12-09，别重新讨论）
1. 账号由用户圈定、领队点名：开协作时选好允许用的账号，领队开队员时从里面点名；cca 告诉它各账号剩下的额度，不替它挑
2. 额度用完就停下：队员停下、交给领队，不自动换号、不跨账号续接
3. 领队是一个会话：cca 给它注入一组 MCP 工具，拆任务、汇总由模型做
4. 领队退出，队员一起结束：worktree、分支、对话都留着
5. 手机经模板发起：电脑上的模板加一项「协作」（圈定的账号、上限），不改「手机只能照模板启动」
6. 叫法：界面、说明里叫「协作」，两种角色叫「领队 / 队员」；命令行是 `cca swarm`（`cca team` 已经是 Team）
7. 队员只放行改文件，命令等用户：要确认时队员停下，领队收到「在等你」，用户在 Mac 或手机的「远程会话」里接进去点；领队不能替用户点

Claude 定的默认（维护者没定，可以改）：领队自己的账号不能当队员；一个账号同时只有一个队员；队员默认最多 4 个、上限 8 个。

和计划不一样的三处，维护者 2026-12-09 同意了：手机上结束领队就是结束整个协作，不另加 MANAGE `swarm_stop`（下面「手机上结束协作」）；
「开协作…」「清理…」只在电脑上（ios.md「做不了、不做的」）；Codex 的队员没有「每个命令都先问」（下面「放行程度」、parity.md「做不了的」）。

## 怎么用
- 命令行：在仓库里 `cca [codex] swarm [@领队] [--allow 工具:账号,…] [--max N] [-- 参数…]`。没给 `--allow` 时在终端里按编号多选（附登录、
  套餐和剩下的额度，`py swarm-pick`），问一次同意（`consent swarm`，范围是圈定的账号和上限的摘要），照常起领队（`run_account`）。
  `cca swarm list [--json]`（不带 `--json` 的给人看：队员这一轮怎么样了、程序名，说法和 App 的一样）、`cca swarm stop <协作> [队员]`
  （问 `swarm_stop`）、`cca swarm clean <协作>`（问 `swarm_clean`：删没有改动的 worktree、没有新提交的分支）。Linux 上一样用
- Mac App：「远程会话」页里同一次协作的会话分在一起（领队在前、队员缩进挂在下面，标签「领队」「队员 名字」和这一轮怎么样了），
  「协作」一节（`swarm list --json`）有「开协作…」（交给系统的终端，PROTOCOL 9.6）、「结束…」「清理…」；模板的弹层有「协作」一节
- 手机（iPhone、Android）：会话列表里一样分在一起（`SessionOrder.swarmed`，只拖得动每一块的第一行，整块一起挪），领队的那一行写着几个
  队员、几个在等你；带着「协作」的模板在「新建会话」里写着队员用哪些账号；结束会话前问的那句话说清楚领队、队员各会怎样
- 领队在会话里用这些 MCP 工具（名字都带 `swarm_`）：`swarm_accounts`（圈定的账号、额度）、`swarm_start`、`swarm_send`、`swarm_wait`、
  `swarm_read`、`swarm_status`、`swarm_peek`、`swarm_diff`、`swarm_commit`、`swarm_stop`

## 怎么做的
- bash 的 `cmd_swarm` → `py swarm-new`（解析名单、算同意的范围、写 `~/.cca/swarm/<编号>/swarm.json`，600，锁着；`swarm/**` 在
  `CCA_DIR_PRIVATE` 里：三种工具都读写不了）→ 设 `SWARM_ID`、`SWARM_SEAL` 照常 `run_account`：`py launch-args --swarm 编号:封记` 给领队加
  MCP 服务（`swarm/mcp.rs` 的 `lead_args`：Claude Code 的 `--mcp-config=`、`--allowedTools=mcp__cca_swarm__*`；Codex 的
  `-c mcp_servers.cca_swarm.*`、`default_tools_approval_mode`、`tool_timeout_sec`），`HOSTCMD` 带 `--swarm 编号:lead`；收尾
  `py swarm-end` 结束全部队员
- MCP 服务（`swarm-mcp`）单线程，查祖先进程里有这次协作的领队（`swarm.json` 记着它的进程号和启动时间），封记对得上才干活；stdin 关了
  不算领队退出（`/mcp` 重连会重启它）
- 队员：`spawn::spawn_headless` 双 fork 起 `remote-host --headless --detach --swarm 编号:worker:名字 … -- cca [codex|agy] @账号 -- <放行参数>`，
  完整的 `run_account`（那个账号自己的配置目录、设备标识、出口），环境只带 `KEEP_ENV`（加 `SWARM_KEEP`）和 `CCA_SWARM_WORKER`。
  起之前查登录、建 worktree（`<仓库>/.cca-swarm/<id8>-<名字>`，分支 `swarm/<id8>/<名字>`）、预先信任工作目录（无头的队员没人点：
  Claude Code 的记在账号的 `.claude.json`，agy 的经 `--settings` 的 `trustedWorkspaces`，Codex 的经 `-c projects={…}`，`guard.rs` 的
  `trust_arg`）。队员启动不记那种工具「上次用的」账号（`set-last` 看 `CCA_SWARM_WORKER`：账号是领队点的，不是用户挑的）
- 宿主的 `--swarm`（`host.rs` 的 `Worker`）：不按没人接入结束，每 `LEAD_CHECK` 秒（`CCA_SWARM_CHECK`）看领队的 cca 还在不在，不在就结束；
  回合状态 `turn`（SAY 或回车 → working，带 `kind` 的通知 → done / ask / failed，程序退出 → ended），会话记录认出额度用完时 `limit`。
  打字只走本机的 `SAY` 帧（括号粘贴再回车；`link.rs` 的 `bridge` 不转），变了的 `turn` 经 `TURN` 帧到转接进程，马上重封说明（`ALIAS_GAP`）
- 回复读会话记录的最后一轮（`reply.rs`），通知只当这一轮结束的信号；提交由 cca-core 在沙箱外做（Codex 的沙箱让 `.git` 只读）

## 从模板开
电脑上的模板（`cca remote template add … --swarm-allow 工具:账号,… [--swarm-max N]`、Mac App 模板弹层的「协作」）存 `swarm{allow,max}`：
`allow` 是 `工具:账号的编号`、排好，只在设了时进摘要 `h` 和启动器的说明（`sw`：`m` 和给人看的 `a[{k,n}]`，server/README.md「启动器」），
旧模板的摘要不变；只有 Claude Code、Codex 的模板能带（Antigravity 当不了领队）。存模板就算同意过：起的时候（`launch.rs` 的
`spawn_session`）`swarm::template_lead` 去掉手机挑的领队的账号、账号表里没了的，经 `CCA_GRANT` 的 `swarm:范围` 起
`cca [工具] swarm @账号 --allow … --max N --id 编号`；一个都不剩时 LAUNCHED 的 `code` 是 `swarm`（两个手机的 `Texts.launchFailure`、
`start.rs` 的 `refused_text` 照它说，列表刷新）。Mac App 上模板的 `problem` 是 `no_swarm`。

## 手机上结束协作（2026-12-09，Claude 定的，维护者同意）
计划里本来给远程管理加一个 MANAGE `swarm_stop`，没做：第 4 条定了领队退出队员一起结束，所以手机结束领队（已有的 `END`，能操作的配对）
就是结束整个协作；单个队员也用 `END`（队员是无头的会话，一直结束得了）。结束前问的那句话（两个手机的 `Texts.endSessionWarning`、
`cca remote end` 的 `--show` 那一行，`manage.rs` 的 `swarm_tail`）说清楚。差的只有：领队不在远程会话里（「远程会话」的开关关着时起的、
走别的 Team 的服务器的）时手机只能一个个结束队员——要整个结束就在电脑上 `cca swarm stop`、Mac App 的「结束…」。

## 测试
- `tests/swarm.rs`（suite，unit 一节的 `suite_ok swarm`；队员是真的无头宿主里跑着的假程序 `cca-test fake-agent`，`tests/tool/fake_agent.rs`）：假的领队经 MCP 开协作、派活、等结果、读回复、看改动、提交；额度用完、确认框；
  Codex（带着预先信任的 `-c projects={…}`）、agy 的队员；领队被杀了队员自己结束；stop、clean；`remote list --json` 的 `swarm`、`turn`，
  `remote-end --show` 的那一句。
  `tests/remote_relay.rs` 的 `swarm_turns_reach_the_other_machine`：说明里的 `swarm`、`turn` 到别的机器（`TURN` 以后马上重封），别的机器硬发的
  `SAY`、`PEEK` 不转；`tests/remote_host.rs` 的 `headless_sessions` 最后一段：队员一直没人接入也不结束（`CCA_HEADLESS_IDLE` 不管它），
  `cca remote end` 照常结束它；`host.rs` 的单元测试 `what_say_types`：SAY 的那一句开着、没开括号粘贴时各打成什么样，哪些不打；
  `tests/remote_launch.rs` 的 `a_swarm_template_launches_a_lead`：带协作的模板起领队、同意的范围、挑的领队不当队员、`swarm`
- 回归 10f4：`cca swarm` 的参数、不开的几种、`CCA_TTY` 多选、同意（终端里、App 的 `consent` 事件和 `CCA_GRANT`）、Claude Code 和 Codex 领队的
  注入参数、MCP 服务认不认领队、`swarm.json` 的权限、list / stop / clean（文字版写程序名）、help、队员的信任、`StopFailure` 钩子、
  不记上次用的；存下的 `swarm list --json`
  由 10g 最后的 App 契约测试解码。11b3c：带协作的模板（`list --json` 的 `swarm`、摘要、文字列表那一行、Antigravity 的模板带不了），
  存下的列表由那一节的契约测试解码
- 手机：`tests/kit/phone.rs` 的 `dir` 里的 `swarm`（19 个样子，和 `local.rs` 的 `SwarmTag::from_dict`、`Turn::from_dict` 同一个规矩）、
  启动器说明里的 `sw`；`ios/Tests/KitTests`、`KitTests.kt` 各 3 项；Android 的 `TextsTest.swarm`；两个演示模式里 MacBook Air 上有一次协作
  （Claude 的领队，ChatGPT、Gemini 的队员），第一个模板带着「协作」
- Mac App：`SwarmTests.swift`、fixtures（`remote_list.json`、`remote_templates.json`、`swarm_list.json`）

## 实测（2026-12-09）
真的 Claude Code 2.1.339、Codex 0.174.0、agy 1.5.26，假的 API（Claude 的 Messages、Codex 的 Responses），临时的 HOME、配置目录，代理指向
关着的端口；都是伪终端里的交互会话（不用 `-p`、`codex exec`），没碰真账号。agy 离线跑不了模型（`plan model not specified`），只看得到界面。

### 领队：注入 MCP 服务
- Claude Code：`--mcp-config=<内联 JSON>`（要写成 `=`）。服务拿到 Claude Code 的整个环境。起来时先问 `server/discover`（回「没有这个方法」
  就行）、再 `initialize`、`notifications/initialized`、`tools/list`。MCP 工具默认藏在 ToolSearch 后面，服务的配置里写 `"alwaysLoad": true`
  才直接进提示（起来时等这个服务最多 5 秒）。`--allowedTools=mcp__cca_swarm__*` 免确认。调用超过 120 秒转成后台任务：模型被告知，做完时
  再叫醒它（`swarm_wait` 正合适）；Esc 发 `notifications/cancelled`（`AbortError: user-cancel`）；配置里的 `toolTimeoutMs` 不管用
- Codex：`-c mcp_servers.cca_swarm.command|args|env`，工具成一个命名空间 `mcp__cca_swarm`。服务的环境只有 HOME、PATH（加上 Codex 自己的
  目录）、TERM 和配置的 `env`：`CCA_HOME` 这些要经 `env` 给。MCP 工具默认每次都要用户批准，加
  `default_tools_approval_mode="approve"` 就不问。`tool_timeout_sec` 管用（设 5 秒：5.0 秒时取消，发 `notifications/cancelled`
  「MCP request cancelled by caller」，模型拿到 `tool call failed`）；不设时 75 秒的调用照样回来。Esc 一样发取消。服务在沙箱外：
  `-s workspace-write` 下照样写得了 `$CCA_HOME/swarm`、连得上 `$CCA_HOME/remote` 下的 socket
- agy：`--settings` 不收 `mcpServers`（`unknown setting`）；MCP 只从 `<gemini_dir>/config/mcp_config.json` 读（cca 经 `AGY_SHARED` 共享，
  改它就是改所有会话的），工作目录的 `.agents/mcp_config.json`、`--add-dir` 的目录里的都不读。所以这一版 agy 不能当领队，能当队员
  （parity.md「做不了的」）

### 回合结束、额度用完
- Claude Code：正常做完是 `Stop`；API 出错（429 也是）是 `StopFailure`（`error: "rate_limit"`、`last_assistant_message`），不发 `Stop`、
  不重试；会话记录里最后一条 assistant 是 `isApiErrorMessage: true`、`error: "rate_limit"`、`apiErrorStatus`、`model: "<synthetic>"`。
  确认框是 `PermissionRequest`（带 `tool_name`）加 `Notification`（`permission_prompt`）；Esc 打断时什么都不发。`StopFailure`
  在 2.1.72 和 2.1.100 之间才有（npm 的 2.1.72 没有、2.1.100 有）；2.1.339 遇到不认识的钩子事件弹一个挡住启动的 SettingsWarning
  （「Unknown hook event … was ignored」，要选 Continue），所以只给认得它的版本加
- Codex：正常做完发 notify（`agent-turn-complete`）和 OSC 7501 `state=done:app=codex`；429（`usage_limit_reached`）不重试、
  不发 notify，发 OSC 7501 `state=error:app=codex`，会话记录里是 `task_complete`，`last_agent_message: null`、
  `error: {message, codex_error_info: "usage_limit_exceeded"}`；要批准时 OSC 9「Approval requested by …」加 OSC 7501
  `state=blocked:app=codex:kind=permission`
- agy：额度用完的样子离线看不到，靠已有的 `agy-turn-wait`（出错了）和模型检测的 `classify`；真账号上再核对

### 往队员里打字
三种工具都一样：多行的话用括号粘贴（`ESC [200~ … ESC [201~`）送进去、再送回车（隔 0～50 毫秒），交出去的是一条、只交一次。

### worktree
`<仓库>/.cca-swarm/<id8>-<名字>`，`.cca-swarm/` 写进 `.git/info/exclude`：主仓库信任过时 Claude Code、Codex 在 worktree 里都不问信任；
没信任过时 Codex 问「Trust this folder?」（在 worktree 里问的是整个仓库：「Trusting will apply to the repository root」），队员带
`-c projects={"<worktree>"={trust_level="trusted"}}` 就不问了（下面「Codex 的预先信任」）；agy 照样问「Do you trust the contents of
this project?」（父目录在 `trustedWorkspaces` 里也不算），队员的 `--settings` 带上 `trustedWorkspaces: [worktree]` 就不问了（共享的
settings.json 不动）。

### Codex 的预先信任（0.175.0，2026-12-09）
真账号试用时 Codex 的队员停在「Trust this folder?」上（仓库没被那个账号信任过；Claude Code、agy 的队员本来就预先信任）。离线核对：真的
Codex 0.175.0，临时的 HOME、CODEX_HOME，仓库的路径里带点，worktree 照 cca 的放法，伪终端里的交互会话：
- 0.175.0 的界面经 app-server 的 `config/read` 问这个文件夹信任了没有，命令行的 `-c` 也算进去
- `-c projects."<路径>".trust_level="trusted"` 不行：`-c` 按点拆键、不管引号，路径里有点（worktree 的 `.cca-swarm`、`~/.cca`）就报
  `unknown configuration field 'projects.*.…' for -c/--config`、Codex 退出。模型检测给 Codex 出题原来就这么写（工作目录
  `~/.cca/fingerprint/work`），0.175.0 起出不了题，一起改了（fingerprint.md）
- `-c projects={"<路径>"={trust_level="trusted"}}`（整张表写在值里，`guard.rs` 的 `trust_arg`）：不问了，写 worktree 本身、写仓库的主目录
  都行；合并进 config.toml 的 `[projects]`（`-c` 里只写了别的文件夹时，config.toml 里记过的照样算），不写回 config.toml
- cca 的凭证防护算 Codex 这一次用什么沙箱时也认它（`Opts::projects`、`with_cli_projects`）：不在 git 仓库里时记过信任是
  workspace-write，不认的话协作开在普通文件夹里时 Codex 的队员改不了文件（isolation.md）。模型检测算凭证防护时故意不带它：检测的会话照旧
  只读（fingerprint.md）

### 放行程度（第 7 条）
- Claude Code：`--permission-mode default`（2.1.339 自己的默认改成了 auto 模式，要写明）加 `--allowedTools=Edit(//<worktree>/**)`：
  worktree 里的 Write / Edit 不问，外面的问；`npm test` 这类命令问；`echo hi > worktree 里的文件` 算改文件、不问。用户自己的
  `permissions.allow` 照样算数
- Codex：0.174 的 `-a` 只剩 `on-request`、`never`，`approval_policy="untrusted"` 起不来（「is no longer supported」），没有
  「每个命令都先问」：沙箱里的命令（worktree 可写、不联网）直接跑，要出沙箱才问。队员不加 `-s`（加了 cca 的凭证防护就让路，
  `guard.rs` 的 `Opts.own`），只加预先信任的 `-c projects={…}`（上面「Codex 的预先信任」）。记在 parity.md「做不了的」
- agy：`--mode accept-edits`（`--help`：accept-edits、auto、plan）；离线跑不了工具，没实测；用户自己的 `permissions.allow`
  （像 `command(*)`）照样算数

## 真账号试用（2026-12-09）
领队是 Claude 的账号，队员是 ChatGPT、Gemini 的账号各一个（Claude Code 2.1.340、Codex 0.175.0、agy 1.5.27），在一个小仓库里各写一个文件。
同意、注入的工具、`swarm_accounts`（登录、套餐、额度）、两个队员各在自己的 worktree 和分支里干活、做完了、在等你（领队说清楚卡在哪、等着，
不替用户点）、`swarm_read` / `swarm_diff` / `swarm_commit`（提交在队员的分支上，main 没动）、领队退出后 4 秒内队员都结束（worktree、分支
留着）、`swarm list`、`swarm clean` 都对；三个会话各用各的配置目录、各走各的出口（各自账号的端口）。找到三处，都改了：Codex 的队员停在
信任提示上（「实测」的「Codex 的预先信任」）；`swarm list` 的文字版露出 `gone`、`claude` 这些内部的词（改成和 App 一样的说法、程序名）；
队员启动时换掉了那种工具「上次用的」账号（`set-last` 对队员不记）。没走到的：队员跑命令时等用户确认。Gemini 的队员跑 `wc -l` 没问，是因为
用户自己共享的 agy 设置放行了 `command(*)`（用户的放行规则照样算数）；Codex 沙箱里的命令本来就不问（「实测」的「放行程度」）。

改完以后（同一天晚上）复查了一次：领队还是 Claude 的账号，队员只开 ChatGPT 的一个（Claude Code 2.1.340、Codex 0.175.0）。队员的参数带着
`-c projects={"<worktree>"={trust_level="trusted"}}`，没问信任，大约 20 秒做完，中间没有「在等你」；共享的 `~/.codex/config.toml` 和各个
Codex 账号的同步基准跟试用前逐字节一样（没写进信任）；`swarm list` 写「进行中」、领队「… · Claude Code」、队员「… · Codex 做完了」，领队
退出后是「已结束」「会话没了」；Codex 上次用的账号没变；领队退出后 2 秒内队员结束，`swarm clean` 删了 worktree、留着有提交的分支、删了
记录。领队是用户自己在终端里开的会话，在没信任过的文件夹里照样先问一次信任（Claude Code 自己问的，cca 不替用户答）。
