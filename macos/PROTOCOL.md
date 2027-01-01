# cca App ⇄ cca 的接口（GUI_API 1）

cca App（`macos/`）只经这里写的接口和 cca 打交道：**不读 `~/.cca` 里的文件、不解析中文输出、不在 Swift 里重算 cca 的规则**
（账号目录名、端口、Team 给的配置、用量是否过期……都由 cca 算好给出）。改这里的格式要同时改 cca、Swift 模型
（`macos/Sources/CcaKit/Protocol/`）和回归测试（`tests/regress.sh` 的 10g 节，提问会话是 10h 节）。

兼容规则：

- 只能**加**字段、加枚举值、加事件类型；App 遇到不认识的字段、枚举值、事件类型一律忽略（枚举按字符串收，不认识的当“其它”）。
- 删字段、改含义才升 `GUI_API`（`cca _gui hello` 的 `api`）。App 声明自己支持的范围，不在范围内就提示更新。
- 每份 JSON 文档都带 `"version": 1` 和 `"kind"`。时间一律是 Unix 秒（浮点数），字段名以 `_epoch` 或 `_at` 结尾
  （`usage --json` 里沿用的 `fetched_at`、`generated_at`、`resets_at` 是旧字段，保留原样，App 用对应的 `*_epoch`）。
- JSON 只写到 stdout；给人看的文字照旧写 stderr，App 只在“详情”里原样显示（提问会话的等待页还显示最新的一行，见 4.6），不解析。

## 1. 怎么运行 cca

- 可执行文件：`~/.local/bin/cca`，没有就 `~/.cca/bin/cca`；开发模式下 `cca gui` 会用 `open --env CCA_GUI_CCA=<路径>` 告诉 App。
- 每次调用都是一个新进程：stdin 接 `/dev/null`，自己一个会话（`POSIX_SPAWN_SETSID`），取消时给整个进程组发 SIGTERM，3 秒后 SIGKILL。
  这样 cca 永远打不开 `/dev/tty`，所有需要回答的地方都按“非交互”处理（例外是提问会话，见 4.6；界面里的终端另有一套，见 9.3）。
- 环境：继承 App 的环境，去掉 `CCA_TTY`、`CCA_YES`、`CCA_SKIP_CHECK`、`CCA_GRANT`、`CCA_EVENTS`、`CCA_RO`、`CCA_PROMPT`、`CCA_DIALOG`；`PATH` 后面补上
  `$HOME/.local/bin:/opt/homebrew/bin:/usr/local/bin`；设 `CCA_GUI=1`、`NO_COLOR=1`；按需设 `CCA_EVENTS`、`CCA_GRANT`（见 4）、`CCA_PROMPT`（见 4.6）。
- **绝不**设 `CCA_TTY`、`CCA_YES`、`CCA_SKIP_CHECK`，绝不调用 `cca _api-key`。读 API key 只用 `cca [codex] key 账号 --show`（4.10），
  它的 stdout 只能经内存里的管道读，不能按 `runsToCompletion` 接到文件。
- `cca codex …` 只在 `hello.tools.codex.enabled` 为真时才能调用：没有 `~/.cca/codex.json` 时运行任何 `cca codex …` 都会把它建出来，
  Team 给这台设备的 Codex 账号随即被自动加进来、分走端口。`cca agy …`（Antigravity）同理，只在 `hello.tools.agy.enabled` 为真时调用。
- 下文写成 `cca [codex] …` 的命令，Gemini 账号的前缀是 `agy`（`_gui state` 的 `cli_prefix`）。Gemini 账号的桌面 App 是 Antigravity App（`cca agy app`，4.0.22 起；
  4.0.21 及以前的 cca 不按账号打开它：`features.app` 是 false、`can_why.app` 是 `unsupported`；Google 的 Gemini App 只在客户端更新里，见 8）。它没有第三方 API 账号
  （`tools[].features`，2.2）：`limit-resets`、`reset`、`add api` 这些它都没有，App 不调（调了 cca 也只回 `fail` 的 `unsupported`）；
  它的 `billing` 打开 Google Builders Hub 的福利页（原来叫 Google 开发者计划的权益页；3.8.0-beta.3 起；以前的 cca 给它的 `can.billing` 总是 false，调了也只回 `unsupported`）。它的用量（`cca agy usage`）格式和别的工具不一样：几组额度（3.1 的 `quota_groups`），没有 5 小时、本周这些窗口；
  每周用量每组各记一份（2.2 的 `usage_weeks_groups`，`usage_weeks` 恒为 null）。3.6.10 及以前的 cca 给它的 `features.usage` 是 false（App 不显示、不调），更早的 `cca agy usage` 只回 `unsupported`。
- 同一个账号（工具 + 键）的 `app` / `web` / `billing` / `limit-resets` / `mail open` / `rename` / `ios test` 一次只跑一个（同一个资料目录绝不能开两份），`devices`、`key --show` / `key --forget` 也是同一个账号一次一个；`usage` 每个工具一次一个；同一个账号的 `reset`
  一次一个；`router sync` 全局一次一个，`relay use|prefer|ip|speedtest`（2.5）和它排同一个队；`update 版本号`、`gui update` 全局一次一个（一个接着一个）。`_gui hello|state|live|mail-list`、`update --check --json`
  随时可以跑。`clients check|mode|auto-install|install` 共用一个客户端更新闸门，不能重叠执行（见 8）。`remote on|off|inline|lan|allow|unpair|end|rename|unshare`、写了给谁或者 `--link` 的 `remote share`（9.7）、
  `remote template add|rm`、`remote dirs add|rm`、`swarm stop|clean`、`schedule add|edit|on|off|rm|run|merge|drop`（9.8）全局一次一个（都改配对表、共享的表、开关、模板、授权目录、定时任务和会话）；`remote share <会话> --json`（9.7，只读）随时可以跑，App 自己保证同一个弹层一次一个；`swarm list --json`、`swarm board --json`、`swarm route --show --json`（9.6）随时可以跑，App 自己保证一次一个；`swarm route --set|--reset` 一次一个；`schedule list --json`、`schedule log <运行> --json`、`schedule pick … --json`（9.8）随时可以跑，App 自己保证各自一次一个；`remote list --json` 随时可以跑，App 自己保证一次一个（服务器给每台设备限了流，见 9.1）；
  `remote template list --json` 也是 App 自己保证一次一个；`remote projects … --json`、`remote launch … --json`（9.5）排成一队、一次一个，不和改配对表的那几条排队；`remote review`（9.2，4.1.6 起）一次一个，也不和改配对表的那几条排队。
- 建议的超时：`hello` 5 秒、`state` 15 秒、`live` 30 秒、`_gui mail-list` 45 秒（连 Gmail）、`usage` 150 秒、`check` 180 秒（App 定时检测几个账号时 300 秒）、`app` / `web` / `billing` / `limit-resets` / `mail open` 120 秒、`router sync` 180 秒、`gui update` 300 秒、
  `rename`、`reorder` 60 秒、`update --check --json` 150 秒、`update 版本号` 300 秒、`devices --json` 30 秒、
  `key --show` / `key --forget` 40 秒（cca 读钥匙串最多等 30 秒）、`cost sync --json` 300 秒（第一次要把会话记录全读一遍）。
  `cost sync` 全局一次一个。`remote list --json`、`remote allow`、`remote unpair` 40 秒（要问一次中转的服务器；取消配对被限流时 cca 自己再试两次），
  `remote on|off`、`remote inline|lan on|off` 30 秒，`remote end` 60 秒（会话里的程序不理会时 cca 等宿主强行结束它，约 5 秒，再等它收场；别的机器上的会话还要问服务器、经服务器接上），
  `remote share <会话> --json`、`remote share <会话> --link … --json` 40 秒（要问一次 Team 的服务器），`remote share <会话> <设备…>`、`remote unshare` 90 秒（一台设备、一个共享告诉服务器一次，最多 8 个），
  `remote rename` 40 秒（别的机器上的会话要问一次服务器、等那边的宿主回话），`remote review` 40 秒（要等会话宿主、评审回话：cca 自己最多等 15 秒，别的机器上的会话还要经服务器接上）。
  `remote template list --json`、`remote template add|rm`、`remote dirs add|rm` 30 秒（只读写这台 Mac 上的文件；`template add` 要在模板的文件夹里做一遍启动前的检查），
  `remote allow … launch on|off` 和别的 `remote allow` 一样 40 秒（还要装上、卸掉启动器）。
  `remote projects … --json` 70 秒（问服务器、进那台机器的启动器、等它回话最多 25 秒；那台机器隔 3 秒才接同一台设备一次，刚进过的再等一次，9.5），
  `remote launch … --json` 110 秒（同上，再等新会话在服务器上登记好最多 45 秒）。
  `swarm list --json` 30 秒（问一遍每个队员的会话宿主），`swarm stop` 40 秒，`swarm clean` 120 秒（删 git worktree、分支，9.6）；`swarm board --json`、
  `swarm route --show --json`、`swarm route --set|--reset` 15 秒（只读写这台 Mac 上的文件），`swarm route "<活>" --json` 30 秒（设了外部判别器时最多等它 10 秒）。
  `schedule list --json`、`schedule log <运行> --json` 30 秒（只读这台 Mac 上的文件，不查额度），`schedule add|edit|on|off|rm|run` 40 秒（要装上、卸掉后台进程；`run` 起了就回来，不等它做完），
  `schedule merge|drop` 120 秒（在仓库里合并、删分支），`schedule pick … --json` 260 秒（太旧的额度要一个接一个重新查，最多 6 个账号，180 秒以后不再查下一个，一个最多 60 秒；9.8）。
  `cost hook on|off` 60 秒（改共享的设置前要等别的命令同步完账号），一次一个。`cost line on|off` 30 秒（只改 config.json），一次一个。`cost review <模型>` 30 秒（只改 config.json，统计在后台），一次一个。
  `fingerprint KEY --json` 6 小时（一个账号要几分钟，可这台设备上一次只检测一个账号：排在别的检测后面要等它们，3.6「排队」），同一个账号一次一个；
  `fingerprint threshold <百分比>` 30 秒（只改 config.json）。`session-limits <项> <数>`、`[codex|agy] reviewer <工具:账号>|off`、`[codex|agy] reviewer --model|--effort|--fast …` 30 秒（只改 config.json），
  一次一个（三种工具的会话的那几份也是一个接一个）。
  `relay use|prefer|ip|speedtest` 300 秒（可能同步路由器；测速约半分钟），`relay test --json` 120 秒（一项最多等 6 秒，一次测 10 个），App 自己保证一次一个。
- `app`、`web`、`billing`、`limit-resets`、`mail open`、`router sync`、`relay use|prefer|ip|speedtest`、`browser backup|restore|push|pull`、`browser sync now`、`reset`、`ios test` 一旦开始就要让它们跑完：App 退出（或崩溃）时它们不能跟着被杀（cca 往 stderr 写字时管道没人读会被 SIGPIPE 杀掉，
  可能 App 没打开、路由器同步了却没记下；重置额度用掉了一次却没记下重置后的用量；手机停在没锁屏的样子，4.15「等多久」）。所以这几条命令的 stdout / stderr 接到文件，跑完再读，不限时；
  进度和结果看事件文件。
- `clients install TOKEN` 同样运行至完成，退出 App 不终止安装事务；`clients mode`、`clients auto-install` 可取消，`clients check` 平时也可取消，
  但允许了自动更新（文档的 `auto_install` 为 true，见 8）时检查完可能马上安装，要和 `install` 一样运行至完成。检查建议超时 900 秒，
  安装的下载/事务超时由后端控制，`clients status` 30 秒（要现跑 `claude --version`、`codex --version`，刚更新完第一次启动较慢），`clients mode`、`clients auto-install` 30 秒。
- App 侧的刷新提示（不读内容，只当作“该重新跑一次 `_gui state`”的信号）：cca 保证这些文件的位置不变——`~/.cca` 下的 `accounts.json`、
  `codex.json`、`agy.json`、`config.json`、各账号目录里的 `usage.json`、`health.json`、`fingerprint.json`（模型检测的结论，2.2 的 `fingerprint`）、`fingerprint.lock`（这台设备上正在检测、排着队：
  2.2 的 `fingerprint_busy`，开始排队、轮到了、结束时改写）、`fingerprint/claims.json`（别的设备正在检测哪些账号，也是 `fingerprint_busy`：cca 在后台和它们对，变了才改写；
  `fingerprint/` 里别的文件不算）、`cli-<数字>.json`（命令行会话的登记，见 2.2 的
  `cli`：出现、消失都要重新读 `state`；只认这个文件名，`*.tmp` 不算），`live/cli-<数字>.json`（cca 启动的 Claude Code 会话这次花了多少，见 2.2 的
  `cli.usd`：会话里金额每变一分改写一次，App 因为它重新读 `state` 最少隔 20 秒、最后一次变了以后照样读一次；同样只认这个文件名），`core/config.yaml`（内置代理的配置，见 7：
  App 看不见时也要马上重新读 `state`），`cost/local.json`、`cost/session-usage.json`（这台设备上每个会话各花了多少，App 的「会话与评审」，见 2.2 的 `cost_sessions`、`cost_sessions_by_usd`）、`review/log/<会话的 id>.json`（并行评审评完一次就改写，见 2.2 的 `reviews`；只认这个位置，`review/` 里别的文件不算）和各个 Team 的
  `cost/team.<编号>.remote.json`、`cost/team.<编号>.sync.json`（折合金额：这台设备的统计、别的设备经 Team 的服务器同步来的、同步的状态，见 2.2 的 `cost`；
  编号是 32 个小写十六进制字符），`cost/safeguard.json`（触发 SafeGuard 的次数，见 2.2 的 `safeguard`：多了一次、别的设备又传来了才改写；`cost/` 里别的文件不算），
  `presence/team.<编号>.status.json`（设备统计报没报上去，
  见 2.2 的 `config.hubs`）、`presence/team.<编号>.usage.json`（Team 里别的设备查到、同步过来的额度，见 2.2 的 `usage`：收到的和上次一样时不改写），`risk/local.json`、`risk/team.<编号>.remote.json`（账号风控、「Claude 墓碑」：这台设备的记录和标记、别的设备经 Team 的服务器同步来的，见 2.2 的 `risk`、`cemetery`；
  收到的和上次一样时不改写。`risk/` 里别的文件不算：`sync.json` 每同步一次都改写，`state` 不读它），以及 `bin/cca`（换了就重新 `hello`）。另有多账号协作的看板 `swarm/<协作的编号>/board.jsonl`（9.6 的 `board_file`，
  编号是 16 个小写十六进制字符；只认这个文件名）：它变了不读 `state`，只是开着的「看板」再要一次 `swarm board --json`。还有会话共享给了谁 `remote/share/shares.json`（9.7：对方打开了链接、到期了、
  在终端里改了；一个都没有时没有这个文件）：它变了也不读 `state`，「远程会话」一页看得见时马上再查一次 `remote list --json`。定时任务的 `remote/schedule/tasks.json`、
  `remote/schedule/runs/<运行的编号>.json`（9.8：到点开始了、做完了、在终端里改了；编号是 16 个小写十六进制字符，`remote/schedule/` 里别的文件不算）：同样不读 `state`，「定时任务」看得见时再要一次 `schedule list --json`。3.6.0 以前还有维护者的映射 `policy/policy.json` 和经维护者的服务器同步的
  `cost/remote.json`、`cost/sync.json`、`presence/status.json`（不带 Team 编号的那几份）：3.6.0 的 cca 启动时删掉，不再写，App 也不看了；
  桌面 App 的 bundle id：Claude App `com.anthropic.claudefordesktop`、ChatGPT App `com.openai.codex`、Antigravity App `com.google.antigravity`（它们启动、退出时刷新 `app.running`）。
  Gemini App `com.google.GeminiMacOS` 只和客户端更新有关（退出时见 8 的 `auto_install_pending`、`running`），不刷新 `state`。

## 2. 只读的查询：`cca _gui hello | state | live`

都不经过自动更新和 Team 的配置同步（不会中途换成新版本的 cca），不改 `~/.cca` 里的任何文件（`state`、`live` 在 `CCA_RO=1` 下运行：
账号表按 Team 给的配置对账、分配端口都只在内存里算，结果照样反映在输出里；`live` 经 SSH 连路由器时，ssh 自己会建复用连接的
`~/.cca/cm-*`，第一次连时往 `~/.cca/known_hosts` 记主机公钥）。打印了 JSON 就退出 0（内容里可以带 `errors`）；
非 0 表示内部错误，stdout 不保证有 JSON。

### 2.1 `cca _gui hello`（只用 bash，约 20 毫秒）

```json
{
  "version": 1, "kind": "hello", "api": 1, "prompt": 1,
  "cca_version": "2.9.0", "edition": "public", "dev_mode": false, "installed": true,
  "self": "/Users/me/.cca/bin/cca", "home": "/Users/me/.cca",
  "tools": {
    "claude": {"enabled": true, "bin": "/Users/me/.local/bin/claude"},
    "codex": {"enabled": false, "bin": null},
    "agy": {"enabled": false, "bin": null}
  },
  "gui": {"app": "/Users/me/Applications/cca.app", "app_version": "2.9.0", "staged_version": null}
}
```

- `reorder`：有 `cca [codex] reorder`（4.7），App 调整账号顺序后写回账号表；没有这个字段（旧版 cca）时顺序只记在 App 里。
- `prompt`：提问会话（4.6）的版本。没有这个字段（旧版 cca）或者版本不认识时，App 不开提问会话，流程走终端交接（6）。
- `forms`：配置路由器、配置本机 Clash、账号表能在 App 里填表（4.6）。没有这个字段时这三条走终端交接。
- `dock`：有 `cca _dock-tidy`（6）：终端交接退出系统终端以后，交给 cca 去掉程序坞「最近使用的 App」里它留下的图标。没有这个字段时交接脚本不调它（旧版 cca 会把不认识的 `_dock-tidy` 当成启动账号）。
- `install_cli`：有 `cca [codex|agy] install-cli`（辅助安装：用 claude / codex / agy 的官方安装脚本装命令，先直连，不通时问过再经内置代理的一个节点装）。
  App 在账号的 `can_why.cli` 是 `tool_missing` 的地方（账号页“未安装 X 命令”旁边）给「安装 X 命令…」，`fail` 的 `tool_missing` 也补救成它，都交给终端（6）。
  没有这个字段（旧版 cca）时都不给。
- `cost`：有折合金额（`_gui state` 的 `cost`、`cost_total`，`cca cost sync --json`，见 2.2、3.5）。没有这个字段（旧版 cca）时
  App 不显示折合金额、不调 `cost sync`。
- `cost_line`：有「状态栏里的本次金额」（`cca cost line on|off`，3.5；`_gui state` 的 `config.cost_line`、账号的 `cli.usd`，2.2）。没有这个字段（旧版 cca）时
  App 不给这个开关（旧版 cca 没有 `cost line`）。
- `mail`：有邮箱助手的 App 入口（账号页的「邮箱」一节，4.11：`cca mail setup [--account]`、`cca _gui mail-list`、`cca mail open --msg`、`cca mail forget`，
  见 2.2 的 `can.mail` / `account.mail`、2.4）。没有这个字段（旧版 cca）时 App 不显示「邮箱」一节、不调这些命令（旧版 cca 没有 `mail list`，`cca mail setup` 会被当成启动账号）。
- `mail_code`（3.8.1 起）：ChatGPT、Gemini 的账号也有邮箱助手（登录时 OpenAI、Google 发来的验证码一到，cca 就把它复制到这台 Mac 的剪贴板）：账号的 `can.mail_code`（2.2）、
  `cca _gui mail-list --tool codex|agy`（2.4）、`cca codex|agy mail setup|open|forget|trust-forwarder`（4.11），Team 的「信任的转发中转」「收登录邮件的 Gmail」（4.14）也列这两种工具的账号。
  没有这个字段（3.8.0 及更早）时 App 只给 Claude 的账号这些入口（那时的 cca 只认 Claude 的）。
- `ios_login`（新加的）：有通过 Swipt 远程 iOS 设备完成 OAuth 登录的入口（账号页的「iOS 登录」一节，4.15：`cca [codex|agy] ios setup|import|bind|test|auto|forget`、
  `cca [codex|agy] login <账号> --ios`，见 2.2 的 `can.ios_login`、`account.ios_login`、`config.ios_login`）。现在是 1。没有这个字段（旧版 cca）时 App 不显示「iOS 登录」一节、不调 `cca ios`。
- `remote`：有远程会话的 App 入口（「远程会话」一页，见 9：`cca remote list --json`、配对、`cca remote attach`）。现在是 1。没有这个字段（旧版 cca）
  或者版本不认识时 App 不显示这一页、不调这些命令（旧版 cca 会把 `remote` 当成启动账号的参数）。
- `remote_end`：有 `cca remote end <会话的 id>`（结束一个会话，9.2：这台 Mac 上的；别的机器上的还要会话的 `can_end`，9.1）。没有这个字段（3.5.2-beta.2 及更早）时 App 不给「结束…」。
- `remote_web`：有 `cca remote pair --web`（和手机配对：手机上的 cca App（iPhone、Android）扫二维码接入；3.5.3 是手机浏览器里中转服务器给的那一页，9.2；提问页里有
  `kind` 是 `qr` 的字段，4.6）。没有这个字段（3.5.3-beta.1 及更早）时 App 不给「和手机配对…」。
- `remote_launch`：有远程启动（手机用这台 Mac 上的模板新建会话，9.4：`cca remote template list --json`、`cca remote template add|rm`、
  `cca remote allow <配对的 id> launch on|off`，`remote list --json` 的 `peers[].launch`、`launcher`）。没有这个字段（3.7.5 及更早）时 App 不显示
  「远程启动」一节、不给「允许远程启动」、不调这些命令（旧版 cca 没有 `remote template`）。
- `remote_launch_machines`：远程启动不只给手机（9.4、9.5）：配对过的电脑也能打开「允许远程启动」（`cca remote allow <配对的 id> launch on`
  不再只认 `peers[].web`），这台 Mac 也能用配对过的另一台机器上的模板在那台机器上新建会话（`remote list --json` 的 `peer_launchers`、
  `cca remote launch … --json`）。没有这个字段（3.7.6 及更早）时 App 只给手机那一行「允许远程启动」，不给「新建会话…」。
- `remote_dirs`（4.2.8 起）：远程启动的模板可以不写文件夹，启动的那一头从授权目录里挑一个项目（9.4、9.5）：`remote template add` 不给 `--dir`、
  `remote template list --json` 的 `dirs`、`cca remote dirs add|rm`、`peer_launchers[].templates[].pick`、`cca remote projects … --json`、`remote launch … --dir`。
  没有这个字段（4.2.7 及更早）时模板必须写文件夹：App 的弹层里只能选一个文件夹，不给「授权目录」。
- `remote_manage`：有远程管理（9.2）：手机上的 cca App 能让这台 Mac 马上查一次用量、统计折合金额、开关远程会话和状态栏里的本次金额、改账号的别名和顺序、重置额度
  （有 `cost_line` 的 cca 还能开关状态栏里的本次金额，state 里有 `config.cost_review` 的还能换 Codex 自动审查的等效模型，有 `config.fingerprint_threshold` 的还能改模型检测的阈值，有 `config.session_limits` 的还能改会话限制，有 `config.reviewer` 的还能换并行评审的账号（里面有 `choices` 的还能换模型、思考强度、快速模式），有 `config.relay` 的还能换代理中转、换优先用哪个 Team 的中转、测速、改优选 IP、测延迟）
  （`cca remote allow <配对的 id> manage on|off`，`remote list --json` 的 `peers[].manage`；同一个启动器替它运行同样的 cca 命令）。没有这个字段
  （3.8.0-beta.6 及更早）时 App 不给「允许远程管理」。
- `resume`（4.2.6 起）：能续接以前的会话（6：`cca resume <会话的 id> [@账号] [--review]`）：`cost_sessions[]`、`reviews[]` 的 `resume`（2.2）看它。没有这个字段时
  App 不给「续接」（旧版 cca 会把 `resume` 当成启动账号的参数）。
- `schedule`（新加的）：有定时任务（9.8）：到点照会话模板自动开一个会话去做定好的事（`cca schedule …`、同意项 `schedule_drop`）。现在是 1。没有这个字段（旧版 cca）时
  「远程会话」页没有「定时任务」、不调 `cca schedule`（旧版 cca 会把 `schedule` 当成启动账号的参数）。
- `remote_fill`（3.9.3 起）：全屏显示的终端能叫会话照它排（9.3「全屏」：App 往伪终端里写 `ESC _ cca;fill=1 ESC \`）。没有这个字段（3.9.2 及更早）时
  App 不写这一句：那时的接入端不认得它，会当成按键送给会话（Esc 会打断 Claude Code 正在做的事）；全屏时会话照旧取各处都画得下的大小。
- `remote_rename`（3.9.5 起）：有 `cca remote rename <会话的 id> <别名>`（给会话起别名，9.2），`remote list --json` 的会话有 `alias`、`can_rename`（9.1）。
  没有这个字段（3.9.4 及更早）时 App 不给「重命名…」。
- `remote_image`（3.9.5 起）：界面里的终端能贴图片（9.3「贴图片」：App 往伪终端里写 `ESC _ cca;image=路径 ESC \`）。没有这个字段（3.9.4 及更早）时
  App 不写这一句（那时的接入端会把它当成按键送给会话），⌘V、右键粘贴照旧只贴字。
- `remote_review`（4.1.6 起）：Codex、Antigravity 的会话里评审等着定的意见能在远程会话里定交不交：`remote list --json` 的会话有 `review`（9.1），
  有 `cca remote review <会话编号前缀> pass|decline [意见编号…]`（9.2）；开着评审的会话（三种工具的）能让评审从头开始：`review` 里有 `by`，
  有 `cca remote review <会话编号前缀> new`。没有这个字段时 App 不给终端上面、会话那一行底下的「交给 …」「不交」和右键的「评审从头开始」（会话里的 `review` 也不看）。
- `remote_share`（新加的）：能共享会话（9.7）：把这台 Mac 上的一个会话给 Team 里的别的设备看、操作，或者经一个链接给 Team 外面的人看（只能看）。有 `cca remote share`、`cca remote unshare`，
  `remote list --json` 的会话有 `can_share`、`shares`、`shared`（9.1），`cca remote join` 也认共享的链接。现在是 1。没有这个字段（旧版 cca）时 App 不给「共享…」，「输入配对码…」也只认配对码
  （旧版 cca 没有 `remote share`）。
- `reviewers`（4.1.6 起）：三种工具的会话各请谁评审：state 有 `config.reviewers`（2.2），有 `cca codex reviewer …`、`cca agy reviewer …`（和 `cca reviewer …`
  一样的参数，评的是 Codex、Antigravity 的会话）。没有这个字段时 App 只给 Claude Code 的会话那一份（`config.reviewer`、`cca reviewer …`）。
- `review_launch`（4.1.28 起）：并行评审照会话打开。`config.reviewer`、`config.reviewers` 只是选好由谁评审，启动时带 `--review` 的会话才评审：
  `cca [codex|agy] @账号 --review`（6）、`cca [codex] swarm … --review`（9.6）、`cca remote launch … --review`（9.5）。现在是 1。没有这个字段（4.1.27 及更早）时
  选了以后新启动的会话都评审：App 照那样说，不给「带并行评审打开」和弹层里的「并行评审」，也不传 `--review`（旧版 cca 会把它当成给工具的参数）。
- `swarm`（新加的）：有多账号协作（9.6）：`cca [codex] swarm @领队 --allow …`（开协作，App 交给终端）、`cca swarm list --json`、`cca swarm stop|clean`
  （同意项 `swarm_stop`、`swarm_clean`，4.2）、看板和判别器（`cca swarm board`、`cca swarm route`），`remote list --json` 的会话有 `swarm`、`turn`（9.1）。现在是 1。
  没有这个字段（旧版 cca）时 App 不给「开协作…」、
  不按协作把会话分在一起、不调 `cca swarm`（旧版 cca 会把 `swarm` 当成启动账号的参数）。
- `hub`：3.5.2 的 cca 有（自己的同步服务器 `cca hub …`，那时的 4.13）；3.5.3 起去掉了，不再给（自己的几台设备之间同步改用 Team）。
  那时的 App 看不到它就不显示「自己的同步服务器」、不调 `cca hub`；现在的 App 不读它。
- `team`：有 Team（`cca team …`，4.14；`_gui state` 的 `config.teams`、账号的 `team`）。现在是 1。没有这个字段（旧版 cca）、不是 App 认识的
  版本时：不显示 Team 的那一块、不按 Team 筛选账号、不调 `cca team`。
- `team_config`：有导出、导入、修改 Team 的配置（`cca team export` / `import` / `edit`，3.6.14 起，4.14）。现在是 1。没有这个字段（旧版 cca）时
  App 不给「导出配置…」「导入配置…」「在终端里修改配置…」（旧版 cca 的 `team import` 只认 `--mine`，没有 `team export`、`team edit`）。
- `team_upgrade`（新加的）：有 `cca team upgrade <Team>`（升级、续费浏览器服务：选一种、在浏览器里付款，或者输激活码，4.14）。现在是 1。没有这个字段（旧版 cca）时
  App 的「升级、续费…」还是以前的「输入激活码…」（`cca team activate <Team> --code`）。
- `browser_sync`（4.1.1 起）：账号的浏览器用完自动和云端同步（2.2 的 `browser.sync`），能把所有账号一起备份、一起开关（`cca browser backup --all`、`cca browser sync on|off --all`，4.4b）。
  现在是 1。没有这个字段（旧版 cca）时 App 的「共享与同步」页没有「浏览器」。
- `browser_sync_now`（4.1.2 起）：备份和同步分开：有 `cca browser sync now [KEY | --all]`（账号的「立即同步」、「全部同步」，4.4b），`browser backup --all` 只备份这台管的账号（2.2 的 `browser.owner`），
  Team 给的账号只有建 Team 的设备 `browser push`。现在是 1。没有这个字段（4.1.1）时那里还是一个「全部备份并同步」。
- `edition`（3.8.13 起）：这一版 cca 是 `public`（公开版，从公开仓库更新）还是 `private`（私有版：私有仓库的发布，版本号多一段编号，像 `3.8.13.1`；
  从私有仓库更新，要能读它的 GitHub 令牌，见 2.2 的 `config.private_token`、docs/dev/release.md「私有版」）。没有这个字段（旧版 cca）当作 `public`。
- `edition_switch`（3.8.13 起）：有 `cca update private [--token]`（换成私有版、重新输入令牌：提问会话 `update.token`，4.6）和 `cca update public [--forget]`
  （换回公开版，`--forget` 顺带删掉令牌）；做完是 `result` 的 `edition`，换了版本的接着照 5 换上同版本的 App。现在是 1。没有这个字段（旧版 cca）时 App 不给这几个入口。
- `risk`（新加的）：有官方账号本地三维风控、同工具多账号关联图谱与 30 天封号墓碑防连坐（`cca [codex|agy] risk`、`_gui state` 的 `config.risk`、账号的 `risk` 和顶层的 `risk`，docs/dev/risk.md）。现在是 1。没有这个字段（旧版 cca）时 App 的「账号风控」页没有「风险检测」（`cemetery` 也没有的，侧栏没有这一页），账号页没有「账号风控」一节。
- `cemetery`（新加的）：有「Claude 墓碑」（Claude 账号用了多久、哪些被封了：`cca risk cemetery [--json]`、`_gui state` 顶层的 `cemetery`，docs/dev/risk.md「Claude 墓碑」）。现在是 1。没有这个字段（旧版 cca）时 App 的「账号风控」页没有「Claude 墓碑」。
  按套餐、按来源对比，标记套餐和来源（`cca risk mark`）：2.2 的 `cemetery` 里有 `by_plan` 才有；选账号属于哪个 Team（`cca risk mark … team …`）：那一项的 `team_markable` 是 `true` 才有。
- `safeguard`（新加的）：有每个 Claude 账号触发 SafeGuard 的次数和按次数退避的提醒（`cca risk safeguard [账号…] [--json]`、`_gui state` 顶层和账号的 `safeguard`、`config.risk.safeguard`，docs/dev/risk.md「SafeGuard」）。现在是 1。
  没有这个字段（旧版 cca）时 App 的「账号风控」页没有「SafeGuard」，账号页没有这一节。
- `usage_sync`（新加的）：额度在 Team 的设备之间同步（3.1 的 `by`，docs/dev/usage.md「额度同步」）：这台设备上没登录的 Team 账号也有 `usage`，对它们运行 `usage --json` 是从 Team 拿别的设备最近查到的。现在是 1。
  没有这个字段（旧版 cca）时没登录的账号没有用量，App 的「刷新用量」对它们点不了。
- `installed`：`~/.cca/config.json` 在不在。为 false 时 App 显示“先在终端里运行 cca install”（可以用终端交接，见 6）。
- `tools.claude.enabled` 恒为 true；`tools.codex.enabled` = `~/.cca/codex.json` 存在，`tools.agy.enabled` = `~/.cca/agy.json` 存在
  （旧版 cca 没有 `tools.agy`，当作没启用）。`bin` 是找到的 `claude` / `codex` / `agy`，没装为 null。App 只认识的工具才显示，`tools` 里别的键忽略。
  有 `tools.agy` 就是这一版 cca 有 Antigravity（3.1.0 起）。App 把这一版 cca 有的工具一样列出来（总览的组、侧栏和菜单栏的工具切换、工具栏「＋」），
  没启用的、`bin` 是 null（没装那个命令）的也列：加它的第一个账号跑 `cca codex add` / `cca agy add`（这就启用了它；加账号用不着命令，账号页再装，
  `install_cli`）；查用量这些别的命令照旧要 `enabled`。3.7.12 及以前的 App 只列启用了的，没启用的在侧栏底下给「启用 ChatGPT 账号」「启用 Antigravity 账号」
  （Antigravity 还要 `bin` 不是 null）
- `gui.app_version`：装着的 cca.app 的版本（没装为 null）；`gui.staged_version`：已经下载校验好、等 App 退出后再换上的版本（没有为 null）。
- App 的版本号和 `cca_version` 不同时提示“更新并重新打开”（运行 `cca gui update --relaunch <App 的 pid>`，然后自己退出）。

### 2.2 `cca _gui state`（只读快照，各工具一起，不联网）

```json
{
  "version": 1, "kind": "state", "generated_at": 1794042000.0, "cca_version": "2.9.0",
  "errors": [],
  "notices": [{"code": "policy_added", "tool": "claude", "key": "工作(bob@example.com)", "node": "US-B"}],
  "config": {
    "route_pref": "auto",
    "router": {"configured": true, "host": "192.0.2.10", "ssh_port": 22, "proxy_host": "192.0.2.10"},
    "local": {"configured": true, "client": "builtin", "name": "内置代理",
              "udp": {"node": null, "state": "off", "installed": false, "running": false, "other_vpn": null, "paused": false}},
    "nodes": ["US-A", "US-B", "US-C", "US-D"],
    "min_trust": 50, "leak_check": true, "update": "auto", "cost_line": true,
    "cost_review": {"model": "codex-auto-review", "as": "gpt-6-luna", "default": "gpt-6-luna",
                    "choices": [{"id": "gpt-6.2-astra", "name": "GPT-6.2 Astra"}, …, {"id": "gpt-6-luna", "name": "GPT-6 Luna"}, …]},
    "fingerprint_threshold": {"default": 60, "min": 1, "max": 99, "choices": [30, 35, 40, …, 95], "tools": {"claude": 70, "codex": 60, "agy": 60}},
    "session_limits": {"claude_max": {"value": 3, "default": 5, "max": 99, "choices": [0, 1, 2, …, 50]},
                       …（claude_gap、claude_acct、claude_burst、claude_global）
                       "max": {"value": 10, "default": 10, "max": 99, "choices": [0, 1, 2, …, 50]},
                       "gap": {"value": 3, "default": 3, "max": 60, "choices": [0, 1, 2, 3, 5, 10, 15, 30]},
                       "acct": {"value": 3, "default": 3, "max": 99, "choices": [0, 1, …, 20], "window": 60},
                       "burst": {"value": 4, "default": 4, "max": 99, "choices": [0, 2, …, 20], "window": 10},
                       "global": {"value": 12, "default": 12, "max": 999, "choices": [0, 4, …, 100], "window": 60}},
    "reviewer": {"tool": "codex", "id": "bob-example-com-5e1f0a", "key": "备用(bob@example.com)", "name": "备用",
                 "model": "gpt-6.2-astra", "effort": "xhigh", "fast": true,
                 "default": {"model": "gpt-6.3-astra", "effort": "xhigh", "fast": true},
                 "choices": {"models": ["gpt-6.3-astra", "gpt-6.2-astra", …], "efforts": ["low", "medium", "high", "xhigh", "max"], "fast": true}},
    "reviewers": {"claude": {…同 reviewer…},
                  "codex": {"tool": "claude", "id": "alice-example-com-3c4d5e", "key": "工作(alice@example.com)", "name": "工作",
                            "model": null, "effort": null, "fast": false, "default": {"model": "opus", "effort": "xhigh", "fast": false},
                            "choices": {"models": ["fable", "opus", "sonnet", "haiku"], "efforts": ["low", "medium", "high", "xhigh", "max"], "fast": true}},
                  "agy": {"tool": null, "id": null, "key": null, "name": null, "model": null, "effort": null, "fast": null, "default": null, "choices": null}},
    "relay": {"router": [{"team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "name": "书房组", "use": "SG-CF",
                          "relays": [{"name": "HK-A", "kind": "proxy"},
                                     {"name": "SG-CF", "kind": "cf", "ips": ["192.0.2.31", …], "ips_epoch": 1793782800, "ips_by": "test"}],
                          "nodes": [{"name": "US-B"}, {"name": "US-C"}], "pending": false}],
              "local": […]},
    "private_token": {"saved": false, "hint": null, "saved_epoch": null, "bad": false},
    "policy": {"configured": false, "repo": null, "next_check_epoch": null, "state": "off", "accounts": 0, "parked": 0},
    "hubs": [
      {"kind": "team", "url": "https://team.example.com:18445", "host": "team.example.com:18445", "state": "ok", "error": null,
       "checked_epoch": 1794041500.0, "accounts": 1, "name": "studio-mac", "members": null, "joined_epoch": null, "can_invite": false,
       "pinned": null, "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "team_name": "书房组"}
    ]
  },
  "routing": {
    "first_port": 7901, "pool_size": 8,
    "sync": "ok", "local_sync": "n/a",
    "slots": [
      {"slot": 1, "group": "CCA-1", "port": 7901, "tool": "claude", "key": "alice@example.com", "node": "US-A", "local_node": "US-A"},
      {"slot": 2, "group": "CCA-2", "port": 7902, "tool": "claude", "key": "工作(bob@example.com)", "node": "US-B", "local_node": "US-B2"},
      {"slot": 3, "group": "CCA-3", "port": 7903, "tool": null, "key": null, "node": "REJECT", "local_node": "REJECT"}
    ],
    "nodes": [{"name": "US-A", "local_name": "US-A", "users": [{"tool": "claude", "key": "alice@example.com"}]}]
  },
  "tools": [
    {
      "id": "claude", "label": "Claude", "app_label": "Claude App", "cli_prefix": [],
      "enabled": true, "bin": "/Users/me/.local/bin/claude",
      "app": {"installed": true, "path": "/Applications/Claude.app"},
      "chrome": true,
      "settings_problems": [], "errors": [], "last": "alice@example.com",
      "accounts": [ "…账号，见下…" ]
    },
    {"id": "codex", "label": "ChatGPT", "app_label": "ChatGPT App", "cli_prefix": ["codex"], "enabled": false, "bin": null,
     "app": {"installed": false, "path": null}, "chrome": true, "settings_problems": [], "errors": [], "last": null, "accounts": []},
    {"id": "agy", "label": "Gemini", "app_label": "Antigravity App", "cli_prefix": ["agy"],
     "features": {"app": true, "api": false, "usage": true, "cost": true, "actual_models": true}, "enabled": false, "bin": null,
     "app": {"installed": false, "path": null}, "chrome": true, "settings_problems": [], "errors": [], "last": null, "accounts": []}
  ]
}
```

工具（`tools[]`，顺序固定：claude、codex、agy；`codex.json`、`agy.json` 不存在时 `enabled` 为 false、`accounts` 是空的）：

- `label`：这种工具的模型名，说账号、额度时用：`Claude`、`ChatGPT`、`Gemini`（cca 的提示里「X 账号」的 X 也是它；3.8.14 及以前给 codex、agy 的是 `Codex`、`Antigravity`）。说终端里的程序（会话、通知、客户端更新）时 App 照 `id` 写程序名 Claude Code、Codex、Antigravity（docs/dev/accounts.md「叫法」）。
  App 用自己的同一套叫法（`Texts.product`），不显示这一项。
- `features`：这个工具有没有桌面 App（`app`）、第三方 API 账号（`api`）、App 里显示的用量（`usage`：5 小时、本周这些窗口，3.1）、
  折合金额（`cost`）。Claude、Codex 都是 true；Antigravity 有 `app`（Antigravity App，4.0.22 起；以前是 false）、`usage`（几组额度，3.1 的 `quota_groups`，账号的 `usage` 是缓存里的这些；
  每周用量每组各记一份：账号的 `usage_weeks_groups`）和 `cost`（3.7.2 起；以前是 false），没有 `api`。3.6.10 及以前的 cca 给 Antigravity 的 `usage` 是 false：账号的 `usage` 一直是 null，`can_why.usage`
  是 `unsupported`，App 不显示、不调 `cca agy usage`。旧版 cca 没有这一项：Antigravity 当作都没有，别的都有（`cost` 除外：没有这个键当作没有）。
  `actual_models`（新加的）：有「实际模型」（账号的 `actual_models`、顶层的 `actual_models`，见下面）：会话记录里每次请求既有选的模型、也有服务器报的实际回答的模型，现在只有 Antigravity 是 true；
  没有这个键（旧版 cca）当作没有。

账号（`tools[].accounts[]`，顺序就是账号表的顺序）：

```json
{
  "key": "工作(bob@example.com)", "id": "bob-example-com-1a2b3c",
  "alias": "工作", "email": "bob@example.com", "name": "工作", "label": "工作（bob@example.com）",
  "kind": "oauth",
  "login": "logged_in", "login_email": "bob@example.com", "plan": "Max", "plan_tier": "advanced",
  "node": "US-B", "port": 7902, "slot": 2, "group": "CCA-2",
  "pinned": true, "pinned_node": "US-B", "alias_locked": false, "exit_tz": true, "exit_match": {"result": "ok", "muted": false, "message": ""}, "is_last": false, "hub": "team", "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b",
  "team_aliases": [{"team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "name": "书房组", "alias": "工作"}],
  "api": null,
  "badge": {"label": "工", "color": "#30A46C"},
  "app": {"running": false, "pid": null},
  "cli": {"running": true, "sessions": 1, "since_epoch": 1794041000.5, "usd": 1.25, "usd_sessions": 1, "hosted": {"3a3a…（32 个十六进制字符）": 1.25}},
  "can": {"app": true, "web": true, "billing": true, "limit_resets": true, "usage": true, "check": true, "cli": true, "api_key": true, "mail": true, "mail_code": false, "custom_proxy": true, "exit_tz": true, "fingerprint": true, "browser": true},
  "can_why": {},
  "api_key": {"saved": true, "hint": "sk-ant-…x7Qa", "source": "keychain", "shared": true, "saved_epoch": 1794020000.0,
              "from_device": "dan-air", "sync_error": null},
  "mail": {"configured": true, "user": "team-login@gmail.com", "source": "default", "auto": true, "gives": "link", "forwarder": null,
           "team_forwarders": {"team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "team_name": "书房组", "domains": ["relay.example.com"], "local": null},
           "team_gmail": null},
  "usage": { "…用量条目，见 3.1…" },
  "usage_weeks": { "…每周用量，见下面…" },
  "usage_weeks_groups": null,
  "cost": { "…折合金额，见下面…" },
  "health": { "…出口检测结果，见 3.3…" },
  "fingerprint": { "…上次模型检测的结论，见 3.6…" },
  "fingerprint_busy": null,
  "browser": { "…账号浏览器的资料：编号和本机的备份，见下面…" }
}
```

第三方 API 账号：`kind: "api"`、`login: "api"`、`email: ""`、`plan: ""`、`plan_tier: ""`、`badge: null`、`api: {"host": "api.example.com", "model": "model-x"}`
（**绝不**带 key）；直连的没有端口：`node`、`port`、`slot`、`group` 都是 null；走节点的照常有。`usage`、`usage_weeks`、`usage_weeks_groups`、`cost` 恒为 null。

- `login`：`logged_in` | `logged_out` | `email_mismatch`（登录的不是这个账号，`login_email` 是实际登录的）| `api`。
- `plan`：套餐的显示名（`Max`、`Pro 200`、Antigravity 的 `Ultra`……），不知道为 `""`。
- `plan_tier`：套餐的档位，cca 按结构化的账号信息算好（Claude：组织类型 + 额度倍数，倍数缺失才看官方的套餐名；ChatGPT：原始的套餐值），
  **App 不从 `plan` 的文字猜**（官方随时改叫法）：`entry`（Free、Go）| `standard`（Pro、Plus、Team、Business、Enterprise、Edu 等）|
  `advanced`（Max、Pro 100 / 200、Team Premium、Business Premium）| `premium`（Ultra、Pro 500）。不知道为 `""`：没登录、登录的不是这个账号（Team 里别的设备查到过额度的照那台设备上看到的，`plan` 也是，见 `usage`）、
  第三方 API 账号、认不出的新套餐（这时 `plan` 可能仍有值）。没有这个字段（旧版 cca）当作 `""`。
- `pinned`：Team 给的配置锁定了这个账号的节点（`pinned_node` 是配置要的节点，已按改名换算）；App 里不提供改节点。3.6.0 以前维护者的映射
  也这样锁定节点。
- `alias_locked`：这个账号的别名是 Team 给的，那个 Team 的管理员锁定了别名（3.5.3-beta.7 起，4.14）：`cca rename` 改不了（`alias_locked`），
  App 里不提供改别名。几个 Team 都给了它别名时看的是这台设备照的那个（「恢复默认别名」选过的，没选过是先加入的那个）。没有这个字段（旧版 cca）当作 false。
- `exit_tz`（3.9.3 起）：时区跟出口开没开（4.4a）：开着时 cca 打开这个账号专属的 Chrome、Claude App / ChatGPT App 带上出口所在地的时区（`TZ`，
  取自出口检测），网页里的时间和出口 IP 对得上；终端里的会话不受影响。新加的账号默认开（true）；3.9.12 起升级上来时已有的官方账号关掉（false，只做一次，4.4a）。
  没有这个字段（旧版 cca）当作 true；能不能开关看 `can.exit_tz`。
- `exit_match`（4.1.0 起）：这个账号的浏览器、App 会报给网站的时区和语言，跟出口所在地对不对得上（照最近一次的出口检测 3.3 的 `health` 算，不联网）：
  `{result, muted, message}`。`result`：`ok` | `mismatch`（对不上：打开浏览器、App 以前 cca 会先问，4.2 的 `exit_mismatch`）| `unknown`（有没比成的：没拿到出口
  所在地的时区、读不到系统的语言设置、不知道那里用什么语言）；`muted`：对不上的这几样用户选过「以后不再问」了；`message`：给人看的那句话，对得上时是空的。App 原样写在「时区跟出口」
  的开关下面，不自己比。还没测过出口、换了节点还没再测、第三方 API 账号、Linux 上是 null；4.1.0 以前测的没记语言，时区对不上的照样是 `mismatch`，别的也算还没测过；旧版 cca 没有这个字段，当作 null。
- `team_aliases`（3.8.6 起）：「恢复默认别名」能改回哪几个 Team 给的别名，`[{team: Team 的编号, name: Team 的名字, alias: 别名, locked?: true}]`，照加入 Team 的先后
  （先加入的那个锁定了别名时只有它；这台设备是管理员的 Team 给的也在里面）。`locked` 只在是 true 时有：那个 Team 的管理员锁定了别名（选了它以后这台设备上改不了，cca 问用哪个时也这样说）。没有 Team 给它别名（第三方 API 账号、键里没有邮箱的也是）时是 `[]`，
  App 不给「恢复默认别名」；只有一个时 App 带着它的 `team` 直接运行 `cca [codex|agy] rename KEY --team <编号>`，几个时走提问会话（`alias.team`，4.4）。
  别名已经是其中一个的也照样给（再点一次是「以后跟着它改」）。没有这个字段（旧版 cca）当作 `[]`。
- `team_dropped`（3.9.6 起）：Team 不再给这台设备、这台设备本来就有的账号（不是 Team 加进来的，像加入 Team 以前就在账号表里的：Team 加进来的照旧自动移出账号列表，`team_parked`），
  还没定删除还是保留：`{team: Team 的编号, name: Team 的名字}`（名字读不出来——退出了那个 Team——时没有 `name`）。App 在页顶的提示条里问「删除…」「保留」，
  照着运行 `cca team dropped delete|keep 工具:邮箱…`（4.14；删除 3.9.18 起，先要同意 `dropped_delete`；3.9.17 及以前的 App 问的是「收起来」「留着」，
  运行 `park|keep`，照样能用）。定过了（保留）、Team 又给回来了、第三方 API 账号**没有这一项**；旧版 cca 也没有。
- `is_last`：上次在命令行里用的账号（多账号协作的队员起的不算：账号是领队点的）。
- `hub`：这个账号的设备统计、记下的 API key、折合金额经哪台服务器和别的设备同步（`config.hubs[].kind`）：`team`（某个 Team 的同步服务器：
  这个 Team 给这台设备的账号，4.14；是哪个 Team 看账号的 `team`）| null（不同步：这台设备自己的账号——要在几台设备之间同步，建一个 Team
  把它们放进去——、第三方 API 账号、账号表里没写邮箱的，或者该走的那一台这台设备用不了——Team 的服务器还没接上、关掉了设备统计）。
  App 不认识的值当 null：3.5.2 的 cca 还会给 `own`（自己的同步服务器，3.5.3 去掉了），3.6.0 以前的还会给 `maintainer`（维护者的服务器：
  映射里的官方账号，3.6.0 去掉了）。旧版 cca 没有这个字段：当作 null（以前的 App 把 `can.devices` 为真的当作 `maintainer`）。
- `team`：这个账号是哪个 Team 给的（Team 的编号，4.14）；不是 Team 给的账号**没有这一项**。只说是谁给的，不看那个 Team 的服务器这台设备
  用不用得了（用不了时 `hub` 是 null，`team` 照样有）。同一个账号几个 Team 都给了时是先加入的那个。旧版 cca 没有这个字段：当作不是 Team 给的。
- `badge`：和 `~/Applications` 里启动器图标右下角一样的标识（文字 + 颜色），App 用它当头像；API 账号为 null。
- `app.running` / `app.pid`：这个账号的桌面 App（Claude 账号是 Claude App，Codex 账号是 ChatGPT App）在不在运行。
- `cli`：经 cca 启动（`cca @账号`、`cxa @账号`、`aga @账号`、菜单里选的）、还在运行的命令行会话：`sessions` 几个，`running` 等于 `sessions > 0`，
  `since_epoch` 是最早那个会话开始的时间（Unix 秒），没有会话时为 null。官方账号、第三方 API 账号都有；`cca usage`、登录、`app-server`
  起的 claude、codex、agy 不算，没经 cca 启动的也不算。cca 启动工具前在账号目录登记 `cli-<cca 的进程号>.json`，工具一退出就删；cca 被 `kill -9`、
  断电留下的登记，`state` 按进程号 + 进程的启动时间核对（对不上不算，也不删文件）。没有这个字段（旧版 cca）当作没有会话。
  `usd`、`usd_sessions`：这些会话里记下了花多少的（官方账号，`config.cost_line` 开着）这次合计花了多少美元（从这次启动算起：续接的会话不带以前的）、
  是几个会话的。谁记的：Claude Code 是它自己按 API 标价算的、状态栏每次刷新时记；Antigravity 是 cca 照它的会话库、按 cca 的价格表折算的，状态栏每次刷新时记（读不了会话库时不算）；
  Codex 是 cca 照它的会话记录、按 cca 的价格表折算的，每回答完一轮记一次（后两个是新加的）。一个都没有时没有这两项（第三方 API 账号，状态栏关着，用户自己配了状态栏的 Claude Code 会话，
  打印模式这些不画状态栏的）。App 在「在用」那句话后面写「本次 $x」。金额每变一分，cca 改写一次账号目录下的 `live/cli-<数字>.json`（见 1）。旧版 cca 没有这两项。
  `hosted`（新加的，旧版 cca 没有）：其中放在远程会话里运行的各花了多少，`{会话的编号: 美元}`（会话的编号是 9.1 的 `sessions[].id`；没有时不带）：
  App 在「远程会话」页这台 Mac 上的会话那一行写「本次 $x」。
  “在用”（总览里画成在用、头像右下角的绿点）由 App 自己判断：`app.running || cli.running`；账号有问题（没登录、端口连不上……）时照样算在用，问题跟在后面。
- `can` / `can_why`：按钮可不可用、为什么不可用。原因码：`api_account`（第三方 API 账号没有 App / 网页版 / 订阅用量）、
  `app_missing`（没装对应的桌面 App）、`no_chrome`（这个账号没有能用的浏览器：网页版不能经账号的出口打开；差哪一步看 `browser.setup`）、
  `not_logged_in`（没登录，查不了用量）、`tool_missing`（没装 claude / codex / agy）、`unsupported`（这个工具没有这个功能：4.0.21 及以前的 cca 给 Antigravity 的 `app`；3.6.10 及以前的 cca 给它的 `usage` 也是）。`cli` 是能不能在终端里打开（`cca [codex] @账号`，
  第三方 API 账号也可以）；旧版 cca 没有这一项，当作不能。`policy_lock` 3.6.0 起总是 false（以前是能不能请求维护者把节点锁进映射，
  那时的 4.8；接口只加不删，cca 照旧给），App 不读。`gemini` 4.0.24 起也总是 false（4.0.23 是能不能把 gemini.google.com 开成账号专属的 Chrome 里的
  App 窗口：`cca agy gemini`；和网页版是同一个网页，去掉了，那条命令改开网页版；接口只加不删，cca 照旧给），App 不读。
  `billing` 是能不能打开控制台的账单页（`cca [codex] billing 账号`，用账号自己的浏览器实例和出口；订阅附带的每月 API 额度和余额只在那里显示，官方没有查询接口，
  所以 App 只给入口、不显示数字；Gemini 账号打开的是 Google Builders Hub 的福利页：Google AI Pro / Ultra 附带的每月 Google Cloud 额度在那里领、看余额）：
  条件和 `web` 一样（3.8.0-beta.3 以前的 cca 给 Gemini 账号的总是 false），也走同样的步骤、事件和同意。打开后 cca 把账号的邮箱放进剪贴板（这些登录页不认网址里的邮箱参数），
  `result` 的说明里会讲；`limit-resets` 也一样，网页版（`web`）不动剪贴板。同样没有对应的 `can_why`：不能就不显示这个入口；旧版 cca 没有这一项，当作不能。
  `limit_resets` 是能不能打开 claude.ai 的用量页（`cca limit-resets 账号`，Claude 账号的重置次数和到期日只在那里显示）：只有 Claude 的账号有，其余条件和 `web` 一样，也没有对应的 `can_why`；旧版 cca 没有这一项，当作不能。
  `devices` 是账号页有没有「设备」一节（3.4）：账号经某台服务器同步（`hub` 不是 null）：Team 给的账号、那个 Team 的服务器这台设备用得了
  （取到了配置、接上了服务器，4.14），config.json 里没写 `"presence": false`。同样没有对应的 `can_why`：没有就不显示这一节、不调 `devices`；旧版 cca 没有这一项，当作没有。
  `api_key` 是能不能记下 / 显示 / 复制 API key（4.10）：新版 cca 的所有账号都是 true；旧版 cca 没有这一项，当作不能，不显示入口。
  `cost` 是账号页有没有「折合金额」一节、折合金额页里有没有这一行：Claude、Codex、Antigravity 的账号（工具的 `features.cost`；Antigravity 3.7.2 起；第三方 API 账号 4.0.12 以后也有（4.0.12 及以前是 false；4.0.24 及以前只有这台设备的，4.0.25 起经这台设备加入的第一个 Team 同步，名字一样的算同一个账号：`cost.sync` 见下面）），
  config.json 里没写 `"cost": false`。没登录的也是 true（照样显示以前记下的）。同样没有对应的 `can_why`；旧版 cca 没有这一项，当作没有。
  `mail` 是账号页有没有「邮箱」一节（4.11，邮箱助手；交出去的是登录链接）：只有 Claude 的官方账号、账号表里写了邮箱时为 true（和 `hello.mail` 一起把关）。
  `mail_code`（3.8.1 起）是 ChatGPT、Gemini 的官方账号有没有这一节（交出去的是验证码：复制到这台 Mac 的剪贴板）：账号表里写了邮箱时为 true（和 `hello.mail`、`hello.mail_code` 一起把关）；
  两项不会都是 true。分成两项是因为 3.8.0 的 App 只看 `mail`、交给终端的命令不带工具的前缀：ChatGPT、Gemini 的账号也报在 `mail` 上的话，那里会当成 Claude 的命令跑。
  同样没有对应的 `can_why`：不能就不显示这一节、不调 `mail` 的命令；旧版 cca 没有这两项，当作没有。
  `custom_proxy` 是能不能给这个账号换上自定义代理（`cca [codex|agy] node use 账号`，提问会话，4.6 的 `node.custom`）：Team 的配置锁定了节点的官方账号是 false，
  别的（包括第三方 API 账号）都是 true。同样没有对应的 `can_why`：不能就不显示这个入口；旧版 cca 没有这一项，当作不能。
  `exit_tz`（3.9.3 起）是能不能开关时区跟出口（`cca [codex|agy] tz 账号 on|off`，4.4a）：macOS 上的官方账号是 true，第三方 API 账号、Linux 上是 false。
  没有对应的 `can_why`：不能就不显示开关；旧版 cca 没有这一项，当作不能。
  `browser`（4.0.27 起）是账号页有没有「浏览器」一节（安装引导、配置、备份、恢复、导出、导入，4.4b）：macOS 上的官方账号是 true，第三方 API 账号、Linux 上是 false
  （和 `exit_tz` 一样）。浏览器没装也是 true（备份、恢复用不着它；导出、导入要用，没装时 cca 说 `no_chrome`）。没有对应的 `can_why`：不能就不显示这一节；
  旧版 cca 没有这一项，当作不能。
  `fingerprint`（新加的）是能不能检测模型（`cca [codex|agy] fingerprint 账号 --json`，3.6）：官方账号、第三方 API 账号都能查，和 `cli` 一样要装了 claude / codex / agy
  （不能时看 `can_why.cli`）。旧版 cca 没有这一项，当作不能，也不显示「模型检测」一节。4.0.25 起 Team 给的账号、这台设备是那个 Team 的成员时也不能
  （只在 Team 的管理员设备上检测，docs/dev/fingerprint.md「谁来检测」）：`can_why.fingerprint` 是 `team_admin`，App 照样显示「模型检测」一节（结论是管理员设备检测、
  经 Team 同步过来的），「检测模型」灰着，说只在管理员设备上检测。
- `api_key`：存没存 API key（4.10）。官方账号的是**记下备查**的（比如控制台里建的 key：只存进这台 Mac 的钥匙串，cca 绝不拿它登录或启动账号，
  那样会变成按量计费）；第三方 API 账号的是启动要用的那把。`saved`：存了没有（第三方 API 账号换了服务商、和存的时候域名不一样的算没存）；
  `hint`：掩码，存的时候 cca 算好的（开头 8 个字符里最后一个 `-` 以前的前缀 + `…` + 最后 4 个字符，例如 `sk-ant-…x7Qa`；短于 24 个字符的 key
  没有掩码，是 `""`，App 画圆点）；`source`：`keychain`（钥匙串里）| `table`（账号表的 `key` 字段里，明文；只有第三方 API 账号有）| `""`（没存）。
  `state` 不读钥匙串，掩码照 config.json 里记的说；**明文只在用户点「显示」「复制」时经 `key --show` 要**。旧版 cca 没有这个字段，当作 null。
  官方账号记下的那一把会同步给登录了这个账号的其他设备时（4.10），还有：`shared`：会不会同步（经某台服务器同步的 Claude、ChatGPT 官方账号：
  和 `can.devices` 是同一批账号，Antigravity 除外；不同步的是 false）；`saved_epoch`：什么时候记下的（这台 Mac 记下的，或者别的设备
  记下、同步来的；不知道是 null）；`from_device`：从哪台设备同步来的（那台服务器上它的名字；这台 Mac 自己记下的是 null）；`sync_error`：最近一次
  没同步成的原因（给人看的话；成了、不同步的是 null）。旧版 cca 没有这几项：当作不同步。
- `mail`：这个账号的邮箱助手状态（账号页的「邮箱」一节，4.11；只在 `can.mail` 或 `can.mail_code` 为 true 的账号上有，否则为 null）。只读 config.json 和 Team 的配置、**不碰钥匙串**：
  `configured`：解析得到收登录邮件的 Gmail 了没有（这个账号单独配的覆盖、Team 给的（3.8.0 起），或默认那个）；`user`：那个 Gmail 地址（没配置为 null）；
  `source`：`account`（这个账号单独配了 Gmail，或者 Team 给了它一个：看 `team_gmail`；单独配的按邮箱记，同一个邮箱的 Claude、ChatGPT、Gemini 账号共用一份）| `default`（用的是默认那个，三种工具的账号共用）| `null`（没配置）；
  `auto`：登录时自不自动打开登录邮件里的链接（ChatGPT、Gemini 的：自不自动把验证码复制到剪贴板）；`gives`（3.8.1 起）：交出去的是什么，`link`（Claude：登录链接）| `code`（ChatGPT、Gemini：验证码），旧版 cca 没有，当作 `link`；
  `forwarder`：这个账号登记的「信任转发中转」域名（4.11，不安全的开关，默认 null）；Team 给的账号总是 null（照 Team 的配置，见下一项）。
  `team_forwarders`（3.7.11 起；以前的 cca 没有，当作 null）：这个账号是 Team 给的时候是 `{"team": Team 的编号, "team_name": 名字, "domains": [域名…], "local": 域名 | null}`——
  信任哪些转发中转由这个 Team 的配置定（`domains`：给每个账号的加上单独给这个账号的（3.8.0 起，4.14「信任的转发中转」），合起来的一份；`[]` 是一个都不信；每一项也认它的子域名），这台设备上改不了；`local` 是这台设备以前给它登记过、
  现在不算数的那一个（没有是 null）。不是 Team 给的是 null。
  `team_gmail`（3.8.0 起；以前的 cca 没有，当作 null）：这个账号收登录邮件的 Gmail 是 Team 给的（管理员 `cca team mail`，4.14「收登录邮件的 Gmail」）时是
  `{"team": Team 的编号, "team_name": 名字, "user": Gmail 地址, "local": 地址 | null}`——这时 `user` 就是它、`source` 是 `account`、`configured` 是 true，应用专用密码在
  那个 Team 的配置里（不在钥匙串里），这台设备上改不了（`mail setup --account` 是 `fail` 的 `mail_team`）；`local` 是这台设备给它单独配过、现在不算数的那个地址
  （没有是 null）。不是 Team 给的、没给 Gmail 的是 null。
  旧版 cca 没有 `mail` 这一项：当作 null（不显示「邮箱」一节）。应用专用密码存不存在、能不能连上，要调 `cca _gui mail-list`（2.4）才知道。
- `ios_login`（新加的）：这个账号通过 Swipt 操控远程 iOS 设备登录的配置（账号页的「iOS 登录」一节，4.15；只在 `can.ios_login` 为 true 的官方账号上有，第三方 API 账号为 null）。
  `{"ready": true, "source": "account" | "team" | "resolver" | "none", "device": "iPhone-1" | null, "browser": "safari" | "chrome", "browser_mode": "auto" | "safari" | "chrome", "auto": true, "ssh": "ops@192.0.2.10:22" | null, "hub_port": 8923 | null, "team": {"name": "书房组", "device": "iPhone-1"} | null, "prepares": false, "held": null}`。
  `ready`：登录时能不能用 iOS 设备（绑定了设备名、Team 指定了，或者有设备解析程序：全局配的 `resolver`，4.1.13 起还有 Team 写的）；`held` 是 `ask` 时也是 true（登录、测试时先问），是 `missing` 时是 false；`source`：`account`（这台设备上单独绑定了设备，按邮箱记，三种工具共用）| `team`（4.1.11 起：给这个账号的 Team 指定的，4.14「登录用的 iPhone」；`device` 是管理员写的那个名字，`ssh` 这台设备自己没配时是 Team 说的）| `resolver`（由设备解析程序按账号匹配：全局配的，4.1.13 起还有 Team 写的）| `none`（未配置）；
  `team`（4.1.11 起；没有、旧版 cca 是 null）：Team 指定的是哪台，单独绑定了别的设备（`source` 是 `account`）时也有：绑定盖住了它，App 说得出来；
  `browser`：实际打开登录页的手机浏览器（`@icloud.com`、`@me.com`、`@mac.com` 默认 `safari`，其余默认 `chrome`）；`browser_mode`：配置里写的是 `auto` 还是固定某一种；
  `prepares`、`held`（4.1.13 起；旧版 cca 没有这两项：App 当作 `source` 是 `resolver` 的才要准备、没有等着同意的）：`prepares` 是登录、测试以前先由设备解析程序准备手机（换代理、改定位，可能要几分钟），「测试」时按钮旁边写清楚；
  `held` 是要先经 Team 的设备解析程序、它现在用不了：`ask`（还没在这台设备上同意过，或者管理员换了路径）| `missing`（这台设备上没有它、运行不了），不是这样的是 null。单独绑定了设备的账号不经它，两项是 false、null；
  `auto`：点「登录…」或首次启动没登录时是否默认走 iOS 设备（这台设备上说过的照这台设备的，没说过时照给这个账号的 Team 的，4.1.13 起）；`hub_port`：验证时连控机 `swipt-server hub` 的覆盖端口（未单独设置时为 null，按默认 8923）。`config.ios_login` 给全局默认设置：`{"configured": bool, "auto": bool, "ssh": string | null, "ssh_key": string | null, "config_home": string | null, "resolver": string | null, "hub_port": int | null, "hub_token_file": string | null, "screen": bool, "helper": {…}, "teams": […]}`（`screen`，4.1.11 起：登录时显示手机的实时画面，4.15；旧版 cca 没有这一项，App 不给这个开关）。旧版 cca 没有这两项：当作 null。
  `config.ios_login.helper`（4.1.13 起；旧版 cca 没有这一项，App 不给这个选择）：登录的脚本没走完时请谁看着手机屏幕接着做（4.15「脚本没走完时」），`{"mode": "ask" | "off" | "account", "key": string | null, "name": string | null}`：每次问、不请、这个 Gemini 账号（`key` 是它在 `agy` 里的键，`name` 是显示的名字；只有 `account` 时有）。选的账号删掉了的当 `ask`，退出登录了的照样给（到时候 cca 会问）；不认得的 `mode` 当 `ask`。
  `config.ios_login.teams`（4.1.13 起；没有哪个 Team 写了是 `[]`，旧版 cca 没有这一项）：这台设备在的 Team 里哪几个写了怎么连手机（4.14「登录用的 iPhone」），照加入的先后，一项是
  `{"id": Team 的编号, "name", "ssh", "ssh_key", "config_home", "resolver", "hub_port", "hub_token_file"（六项和上面全局的一个意思，没写是 null）, "key_fingerprint", "host_fingerprint", "resolver_over_ssh": bool, "auto": bool, "state"}`。登录它给的账号时直接照它的，这台设备上什么都不用配；
  `key_fingerprint`、`host_fingerprint`（4.1.19 起；旧版 cca 没有这两项）：Team 的配置里带着登录控机用的 SSH 私钥、控机的主机密钥时，是它们的指纹（`SHA256:…`），没带的是 null。私钥本身不给 App；带着它时 `ssh_key`（各台设备自己备着的那把在哪）是 null；
  `resolver_over_ssh`（4.2.2 起；旧版 cca 没有这一项：当作 false）：`resolver` 就在手机接着的那台 Mac 上，是那里的路径。登录时 cca 经 SSH 在那里运行它，这台设备上不用有它、不用同意，`state` 不会是 `ask`、`missing`；
  `state` 是在这台设备上用得怎么样：`used`（照着用）| `ask`（它的 `resolver` 还没在这台设备上同意过，换了路径的也是）| `missing`（它的 `resolver` 这台设备上没有、运行不了）| `own`（这台设备上自己配的盖过了它；私钥在哪不一样不算，Team 带着私钥、这台设备上自己用的是另一把时算）。App 在账号页照给这个账号的那个 Team（账号的 `team`）的 `state` 说一句、给「同意运行…」「改用 Team 的…」（4.15「用 Team 的设置」），不认得的当 `used`。
- `usage`：最近一次的用量（缓存，不联网），官方账号才有，没有为 null。Team 给的账号（`can.devices`）取这台设备查到的和 Team 里别的设备查到、同步过来的里面新的那一份，
  同步过来的带 `by`（哪台设备查到的，3.1）。`login` 不是 `logged_in` 的只有同步过来的（hello 有 `usage_sync`；旧版 cca 一直是 null）：`plan`、`plan_tier` 照它，`use_first` 恒为 null
  （这台设备上用不了这个账号）。同步是 cca 在后台做的：一台设备查到了马上放上去，别的设备在 App 问 `devices --json`（3.4）这些时顺带拿过来，拿到新的就改写 1 里的那个文件。
- `usage_weeks`：每周用量（账号页的「每周用量」、侧栏的「用量统计」）：最近 12 周每周用到这一周额度的百分之几，和这几周的统计。
  Claude、OpenAI 都不给以前的用量，这是 cca 每次查到用量时（`cca usage`、重置额度）记在账号目录里的，从开始记的那一周起一周一周长出来；
  没有记录为 null（还没查到过、第三方 API 账号；旧版 cca 没有这个字段，同样当作 null）。没登录的官方账号也照样给以前记下的；Team 里别的设备查到、同步过来的一样记。
  `state` 只读：比记下的新的用量（Claude Code 自己的缓存）只在内存里并进来。

  ```json
  "usage_weeks": {
    "since_epoch": 1787047200.0,
    "weeks": [
      {"start_epoch": 1793088000.0, "end_epoch": 1793692800.0, "used_percent": 72, "resets": 0, "last_epoch": 1793691300.0, "current": false, "partial": false},
      {"start_epoch": 1793692800.0, "end_epoch": 1794297600.0, "used_percent": 41, "resets": 0, "last_epoch": 1794041100.0, "current": true, "partial": false}
    ],
    "summary": {"weeks": 11, "average_percent": 84, "maxed": 3, "under_half": 0}
  }
  ```

  - `since_epoch`：从什么时候开始记的（最早记下的一次，可能早于列出的这几周）。
  - `weeks[]`：按时间排好，只列结束在最近 12 周里的。一项是本周额度（`seven_day`）的一个窗口：`end_epoch` 是它的重置时间，`start_epoch`
    往前 7 天；中间重新计时的（下一周在这一周结束前就开始了，例如官方重置了额度），`end_epoch` 是下一周开始的时候。
  - `used_percent`：这一周用到额度的百分之几：这一周查到的最高的；比最高的低了超过 5 个百分点算中间重置过（`resets` 加一），重置前的加上，
    所以可能超过 100。`last_epoch`：最后一次查到的时间。
  - `current`：还没过完的这一周（最多一项，是最后一项）。`partial`：过完的一周里，结束前一天一次也没查到（之后用的没记下，实际可能更多）；
    用完了的（100% 及以上）不算。
  - `summary`：`weeks` 里过完的那几周（`current` 为 false 的）的统计，百分比按四舍五入后的整数算：`weeks` 几周，`average_percent` 平均每周
    （一周都没过完时为 null），`maxed` 用完（100% 及以上）的几周，`under_half` 没用到一半的几周。

  App 只排版、不重算：条的高低、哪一周填灰色、统计的数字都照这里的。
- `usage_weeks_groups`：Antigravity 各组额度的每周用量（账号页每组一节「每周用量 · 组名」，「用量统计」里每组一行）。agy 的额度分几组
  （3.1 的 `quota_groups`），各有各的本周额度和重置时间，cca 每次查到用量时有本周额度的组各记一份（按本周额度那个桶的 `id` 认，组名改了照样接上）。
  只给 agy 的官方账号（没登录的也照样给以前记下的）；别的工具、还没有记录的是 null（旧版 cca 没有这个字段，同样当作 null）；有的话不空，
  最多 8 组。Gemini 账号的 `usage_weeks` 恒为 null。

  ```json
  "usage_weeks_groups": [
    {"id": "gemini-pro-week", "name": "Gemini Pro", "since_epoch": 1793500000.0,
     "weeks": [{"start_epoch": 1793664000.0, "end_epoch": 1794268800.0, "used_percent": 75, "resets": 0, "last_epoch": 1794041998.0, "current": true, "partial": false}],
     "summary": {"weeks": 0, "average_percent": null, "maxed": 0, "under_half": 0}}
  ]
  ```

  - `id`：认这一组的（不重复）；`name`：agy 给的组名（英文，App 照 `quota_groups` 的组名一样翻译）。
  - `since_epoch`、`weeks`、`summary`：和 `usage_weeks` 一样。最近 12 周里没有记录的组不列；一组都没有时照列（`weeks` 是空的）。
- `cost`：折合金额（账号页的「折合金额」、侧栏的「折合金额」页）：这个账号用 Claude Code / Codex / Antigravity 干的活，按官方 API 的标价
  （Anthropic、OpenAI、Google 的 Gemini API；Antigravity 里的 Claude 模型按 Anthropic 的）折成美元，
  **不是实际花费**（订阅不按这个收费），只给 `can.cost` 为真的账号。cca 在后台读共享的会话记录（`~/.claude/projects`、`~/.codex/sessions`、
  `~/.gemini/antigravity-cli/conversations`，只取用量数字；Antigravity 的会话里没有账号的身份，只有经 `cca agy` 启动的认得出是哪个账号的，
  别的算进 `cost_total.unattributed`），按登录的账号身份、按小时累计，价格表写在 cca 里（`prices_date` 是核实价格的日期）。经某台服务器同步的账号（`hub`），
  各台设备算的加密后经那台服务器交换（`sync`），这里是所有设备加起来的。还没有任何记录（还没统计过、这个账号没用过）为 null。
  `state` 只读：读 cca 已经统计好的，不现读会话记录；要更新就运行 `cca cost sync --json`（3.5）。

  ```json
  "cost": {
    "currency": "USD", "prices_date": "2026-11-13", "since_epoch": 1793750400.0,
    "weeks": [
      {"start_epoch": 1793692800.0, "end_epoch": 1794297600.0, "basis": "quota", "current": true, "partial": false,
       "usd": 182.41, "requests": 2210, "unpriced_requests": 0,
       "tokens": {"input": 120334, "output": 802112, "cache_read": 210334112, "cache_write": 4011223}}
    ],
    "days": [
      {"start_epoch": 1794009600.0, "end_epoch": 1794096000.0, "date": "2026-11-13", "current": true, "partial": false,
       "usd": 31.2, "requests": 410, "unpriced_requests": 0,
       "tokens": {"input": 20100, "output": 160200, "cache_read": 40100223, "cache_write": 801100}}
    ],
    "summary": {"weeks_usd": 812.4, "current_usd": 182.41, "average_usd": 210.3, "average_weeks": 3,
                "days_usd": 640.2, "today_usd": 31.2, "average_day_usd": 20.04, "average_days": 30, "requests": 9120, "unpriced_requests": 4,
                "weeks_cache_hit": 0.9807, "days_cache_hit": 0.9799},
    "devices": [
      {"id": "SHA256:…", "name": "studio-mac", "me": true, "revoked": false, "synced_epoch": 1794041000.0, "stale": false, "used": true,
       "weeks_usd": [182.41], "days_usd": [31.2],
       "summary": {"weeks_usd": 812.4, "current_usd": 182.41, "average_usd": 210.3, "average_weeks": 3,
                   "days_usd": 640.2, "today_usd": 31.2, "average_day_usd": 20.04, "average_days": 30,
                   "weeks_cache_hit": 0.9807, "days_cache_hit": 0.9799},
       "diag": {"cca": "3.6.0", "claude_code": "2.1.316", "claude_code_old": true,
                "why": [{"code": "old_claude_code", "last_epoch": 1793923200.0, "claude_code": "2.1.316"}]},
       "models": [{"model": "claude-opus-5-5", "weeks": {"usd": 790.1, "requests": 8804, "unpriced_requests": 0, "cache_hit": 0.9803},
                   "days": {"usd": 620.0, "requests": 6102, "unpriced_requests": 0, "cache_hit": 0.9812}},
                  {"model": null, "weeks": {"usd": 22.3, "requests": 316, "unpriced_requests": 4, "cache_hit": 0.9891},
                   "days": {"usd": 20.2, "requests": 290, "unpriced_requests": 4, "cache_hit": 0.9891}}]}
    ],
    "unpriced_models": ["o3"],
    "models": [
      {"model": "claude-opus-5-5",
       "weeks": {"usd": 790.1, "requests": 8804, "unpriced_requests": 0, "cache_hit": 0.9803,
                 "tokens": {"input": 110334, "output": 780112, "cache_read": 200334112, "cache_write": 3911223}},
       "days": {"usd": 620.0, "requests": 6102, "unpriced_requests": 0, "cache_hit": 0.9812,
                "tokens": {"input": 80100, "output": 600200, "cache_read": 150100223, "cache_write": 2801100}}},
      {"model": null,
       "weeks": {"usd": 22.3, "requests": 316, "unpriced_requests": 4, "cache_hit": 0.9891,
                 "tokens": {"input": 10000, "output": 22000, "cache_read": 10000000, "cache_write": 100000}},
       "days": {"usd": 20.2, "requests": 290, "unpriced_requests": 4, "cache_hit": 0.9891,
                "tokens": {"input": 9000, "output": 20000, "cache_read": 9000000, "cache_write": 90000}}}
    ],
    "sync": {"state": "ok", "message": null, "checked_epoch": 1794041000.0, "hub": "team",
             "missing": [{"name": "carol-air", "used_epoch": 1794000000.0}]}
  }
  ```

  - `weeks[]`：按时间排好、首尾相接，最多 13 项，只列结束在最近 12 周里的（和 `usage_weeks` 同一个范围）。一项是一个周期：
    有 `usage_weeks` 记下的本周额度窗口的地方用它（`basis: "quota"`，和每周用量的柱子对得上），没有的时段按本地时间周一零点切
    （`basis: "calendar"`；Antigravity 的几组各有各的窗口，不照哪一组切，都是这样）；不到一天的零头并进相邻的那一项。`current`：还没过完的那一项（最后一项）。
  - `days[]`：最近 30 个本地日历日（夏令时的那天是 23 或 25 小时），最后一项是今天（`current`）。`date` 是本地日期，App 只拿来显示。
  - 用量按小时累计，跨过边界的那一个小时整个算在它的中点所在的那一项里（半小时时区的零点前后最多差一个小时的用量）。
  - `usd`：这一项折成多少美元（小数，App 自己按位数显示）；`requests` 请求数；`unpriced_requests`：其中没有公开价格的模型的请求数
    （只计数、不算钱，模型名在 `unpriced_models`）；`tokens`：输入（不含缓存）、输出、缓存读、缓存写的 token 数，只给账号合计、不给每台设备。
  - `partial`：这一项开始时还没有记录（`since_epoch` 落在它里面或者后面），数字可能偏小。`since_epoch`：这个账号最早的一条记录
    （所有设备里最早的）。
  - `summary`：`weeks_usd` 列出的周期加起来，`current_usd` 当前这一项，`average_usd` 过完的、不是 `partial`、至少 6 天的周期平均
    （`average_weeks` 是算了几项：一项都没有时 `average_usd` 是 null、`average_weeks` 是 0），`days_usd` 30 天加起来，`today_usd` 今天，
    `average_day_usd` 过完的、不是 `partial` 的那几天的平均（今天不算；`average_days` 是算了几天，一天都没有时 null 和 0；
    旧版 cca 没有这两项，App 当作没有平均每天、不写），`requests` / `unpriced_requests` 列出的周期加起来。
    `weeks_cache_hit`、`days_cache_hit`（3.7.6 起）：列出的周期、30 天的缓存命中率，缓存读 ÷（输入 + 缓存读 + 缓存写）：各项的 token
    先加起来再除（不是把各项、各台设备的比率平均）；四位小数，1 只给全读缓存的（别的最多 0.9999），没有输入（这一段没有用量）时为 null。
    三种工具都按 `tokens` 的四项算：Codex 的 `input_tokens` 含缓存读、缓存写，cca 记的输入是减掉它们的；Antigravity 不说缓存写了多少
    （都在输入里）。App 千分之一往下取，写成「97.3%」；旧版 cca 没有这两项，App 不显示缓存命中率。
  - `devices[]`：有记录的设备（这台设备在最前，别的按 30 天的金额从多到少，cca 排好的），没有记录的不列（3.7.4 及以前的 cca 例外：
    别的设备最近有回复认不出账号时，没有这个账号的记录也列出来，数字都是 0，`used` 是 false）；只有这台设备时只有一项。
    `id`：认同一台机器用的。传了机器标识的设备（config.json 里有 `device_id` 的：同步路由器时生成，16 个小写十六进制字符；
    同一台机器经各台服务器传的都带着它）是这个标识，别的（旧版 cca、没有标识的）是它在那台服务器上的设备指纹
    （`SHA256:…`）；这台设备是自己的 `device_id`，没有时是 `"local"`。App 只拿它在各账号、设备菜单之间认同一台设备，不解释。
    `name`：那台服务器上的名字（Team 的管理员给这台设备起的名字），这台设备没开设备统计时是主机名。
    `me`：这台设备。`revoked`：3.6.6 起总是 false——被 Team 的管理员移除了的、自己退出了的设备不列（服务器删掉它同步过的，
    合计里也不再有它）；3.6.5 及以前是这台设备的 key 作废了（数字是那以前同步来的，照样算进合计；和现在某台设备是同一台机器、
    或者同名的，当作同一台换了 key，并进那一项，不重复计）。`synced_epoch`：这些数字是什么时候的（别的设备最后一次同步上来的时间；
    这台设备是最后一次统计的时间），`stale`：超过 36 小时没同步上来（那台设备没开、断网、cca 太旧），之后用的可能还没算进来。
    `used`：那台设备用过这个账号（列出的周期里有请求）；3.7.5 起总是 true，3.7.4 及以前只为诊断列出来的那种是 false（App 不列它：设备菜单看
    那台设备时不列这个账号，账号页的设备菜单不列那台设备，折合金额页账号下面也不列）。旧版 cca 没有这一项，当作 true。
    `weeks_usd`、`days_usd` 和 `weeks`、`days` 一一对应；`summary` 同上（没有 `requests`、`unpriced_requests`；缓存命中率是那台设备自己的 token 算的）。平均按整个账号的那几周、那几天算
    （`average_weeks`、`average_days` 和账号的一样），所以各台设备的平均加起来就是整个账号的（旧版 cca 的设备 `summary` 没有
    `average_weeks`、`average_days`、`average_day_usd`）。App 看「本机」时用 `me` 为真的那一台，看另一台设备时按 `id` 找那一台
    （那台设备没有这个账号的记录时没有，App 当作都是 0）。
    `diag`：那台设备的诊断（这台设备的是本机统计的，别的设备的是它同步上来的；旧版 cca 的设备、旧版 cca 输出里没有，为 null）。
    `cca`：那台设备的 cca 版本；`claude_code`：它命令行里最近用的 Claude Code 版本（没有为 null）；`claude_code_old`：这个版本还不在会话里
    写账号信息（2.1.317 以前，cca 比的版本；3.7.4 及以前的 App 据此提醒更新 Claude Code）；`why[]`：最近 30 天里那台设备上有 Claude 的回复认不出是哪个账号的，
    为什么（每个原因一项，没有条数）。`code`：`old_claude_code`（Claude Code 太旧，又不是经 cca 启动的）| `claude_app`（Claude App 里的
    Code 会话，从来不带账号信息）| `unknown`（别的：登录的不是 cca 里的账号、不是经 cca 启动的……；不认识的值也当它说）；`last_epoch`：最近一次
    （别的设备传来的只到 UTC 的天）；`claude_code`：那时的 Claude Code 版本（没有为 null）。认不出的用量不知道是哪个账号的，所以那台设备用的
    每个账号都带着同一份。3.7.5 起 App 不显示诊断（这些不是漏统计的原因；3.7.4 及以前在那台设备那一行、提示里说“有用量没算进来”和原因）。
    `models`：那台设备按模型分开的（同下面的 `models[]`，`tokens` 是那台设备自己的；3.9.1 及以前的 cca 没有 `tokens`）；各台设备的加起来就是账号的（金额、请求数、token）。
    旧版 cca 没有这一项，当作 `[]`。
  - `models[]`：按模型分开的金额（3.6.8 起；旧版 cca 没有这一项，App 不显示按模型的那一块）。每一项：`model` 是模型名（会话记录里的写法：
    小写，去掉了 `[1m]` 这类后缀和末尾的日期；会话记录里没写时是 `""`，App 写「没写模型名」），`null` 是没有按模型记下的那一部分（合计减去
    各个模型的：3.6.7 及以前的 cca 统计的、旧版 cca 的设备传来的、传的时候为了放得下去掉了明细的；不会是负的）；`weeks`：列出的周期
    （`weeks[]`）加起来，`days`：30 天（`days[]`）加起来，各有 `usd`、`requests`、`unpriced_requests`（没有标价的模型也列：`usd` 是 0、
    `unpriced_requests` 是它的请求数）、`cache_hit`（3.7.6 起：这一段的缓存命中率，算法同 `summary`）、`tokens`（同上：这一段的四种 token；
    3.9.1 及以前的 cca 只有账号的 `models[]` 带，设备的、`cost_total` 的没有，App 当作没有、不写）。各项加起来就是 `summary` 的 `weeks_usd`、`days_usd`、`requests`、
    `unpriced_requests`（四舍五入的差别以外）。按 `weeks.usd`、`weeks.requests` 从多到少，再按 `days.usd`、模型名排，`null` 那一项总在最后；
    两段里都没有请求、没有金额、没有 token 的不列，没有记录时为 `[]`。照 Claude Code 写在会话记录里的合计补上的用量（docs/dev/cost.md「补缺口」）
    只加金额和 token、不加请求数：只有补上的那部分的模型（Haiku 的小请求这类）可以是 `usd` 大于 0、`requests` 是 0（App 不写请求数）；
    没有标价的模型只补 token，可以金额、请求数都是 0、只有 `tokens`（App 照没有用量不显示；3.9.1 及以前的 cca 不列它。留着是为了 token
    加得起来：各台设备的加起来是账号的，各账号的加起来是 `cost_total` 的）。
    `priced_as`（3.6.14 起，只在有名字的模型上，没有这一项时照它自己的标价、或者
    没有公开价格）：cca 的价格表里还没有的新版本（Claude 的 `claude-<系列>-<版本>`：opus、sonnet、haiku、fable、mythos；OpenAI 的
    `gpt-<版本>-<档>`：astra、sol、terra、luna、codex）按同一系列里不比它新、最新的那个的标价估算，这里是那个模型的名字：金额是估算的，
    App 在金额前面写「≈」、列表下面说检测到了哪个新模型。认不出系列的（`o3` 这类）照旧没有公开价格；别的设备上的 cca
    太旧时它那一份照旧算作没有标价（`unpriced_requests`）。cca 收录了它的价格以后（新版本）从头重算，这一项就没了。
    Codex 的自动审查（`config.cost_review.model`，现在是 `codex-auto-review`）官方没有公开价格：按设置里的模型估算（`config.cost_review.as`，默认 `gpt-6-luna`，
    `cca cost review`，3.5），`priced_as` 是那个模型。App 照 `config.cost_review.model` 认出这一行（不写死模型名），列表下面的说法和新模型的分开（说在设置里换）。
  - `sync`：设备间同步的状态。`hub`：经哪台服务器同步（和账号的 `hub` 一样：`team`；第三方 API 账号 4.0.25 起经这台设备加入的第一个 Team，也是 `team`、账号的 `hub` 还是 null；`local_only`、`off` 时是 null。
    App 不认识的值当 null：3.6.0 以前的 cca 还会给 `maintainer`；旧版 cca 没有这个字段，也当 null）。`state`：`ok`（同步过，
    `checked_epoch` 是最后一次成功的时间）| `pending`（会同步，还没同步过）|
    `local_only`（只有这台设备：账号不经哪台服务器同步——不是 Team 给的（第三方 API 账号 4.0.24 及以前总是它或 `off`），或者该走的那一台这台设备用不了）| `off`（config.json 里写了 `"presence": false`）|
    `not_logged_in`（3.6.5 及以前：这台设备上没登录这个账号，解不开别的设备的数据，显示上次同步来的；3.6.6 起 Team 给的账号
    不用登录也同步，不再有它）|
    `error`（最近一次没同步成，`message` 是给人看的原因，显示上次同步来的）。不认识的值当 `error` 显示（3.6.0 以前的 cca 还会给 `old_server`：
    维护者的服务器还不支持，`message` 照样说原因）。
    `missing`：30 天内用过这个账号、却没同步过金额的设备（多半是 cca 太旧），`used_epoch` 是它最近一次用这个账号的时间；没有为 `[]`。
    合计里不含它们的用量：App 要说明“还有 N 台设备没有算进来”。

  App 只排版、不重算：柱的高低、哪一根是浅色（`partial`）、平均和合计都照这里的。
- `health`：最近一次的出口检测结果（启动、`cca check` 时记下的），从没测过为 null。
- `fingerprint`（新加的）：上次模型检测的结论（3.6，`cca [codex|agy] fingerprint` 记下的）：`{checked_epoch: 检测的时间, data_built_at: 参考库的日期, models: [...],
  by: 在哪台设备上检测的, auto: 是不是自动检测的, next_epoch: 主动检测最早什么时候能再做}`，`models` 的每一项和 3.6 的 `result.models[]` 一样（旗舰在前）。
  结论照现在的阈值说（3.9.20 起，`config.fingerprint_threshold`，3.6「阈值」）：改了阈值，下一次读的 `state` 里已有的结论就跟着变（存着的文件不改）。
  登录了这个账号的设备经 Team 共用一份结论：别的设备检测的也写在这里（没有 Team 的只有这台设备自己的）。`by` 是设备的名字（Team 里登记的，没有的是主机名；
  旧的结论是 null），`auto` 是 cca 自己定时检测的（3.6「频率」），`next_epoch` 是上次算数的检测以后 2 小时（现在就能检测是 null）：App 照它灰掉「检测模型」，
  不自己算间隔。没检测过（旧版 cca 也是）为 null；跳过的那一次（没登录、端口连不上……）不改它。
  App 在账号页「模型检测」一节照它画；只供参考的、过了很久的照样显示，写上是什么时候、在哪台设备上检测的。
- `fingerprint_busy`（新加的）：正在检测这个账号时是 `{by: 哪台设备, since: 开始的时间, here: 是不是这台设备}`（这台设备上的：App 点的、终端里的、自动检测的；
  别的设备的：经 Team 看到它正在检测这个账号），没在检测为 null（旧版 cca 没有这一项）。App 照它说「正在检测」、灰掉「检测模型」。
  3.9.20 起这台设备上一次只检测一个账号（3.6「排队」）：排着队等着检测的多一个 `queued: true`（`here` 是 true，`since` 是开始排队的时间；轮到它开始检测时
  去掉 `queued`、`since` 换成开始检测的时间），App 说「排队等待检测」、照样灰掉「检测模型」。旧版 cca 没有 `queued`：当作 false。
  4.0.25 起排到了这台设备、在等同一个 Team 里别的设备检测完时（3.6「一次只有一台设备」）还带 `wait_by: 那台设备的名字`（照样 `queued`），
  App 说「排队等待检测：mini 正在检测（同一个 Team 里一次只有一台设备检测）…」；没在排队时不带，旧版 cca 没有。
- `browser`（4.0.27 起）：账号专属的浏览器（账号页「浏览器」一节，4.4b；只给 `can.browser` 为真的账号，别的是 null，旧版 cca 没有这一项）。只读账号目录和 Team 的配置，
  不碰资料目录里的东西、不开浏览器：
  `{"kind": "cca-chromium", "id": "9f2c41d07ab35e68", "chip": "Apple M3", "created_epoch": 1794041000, "device": "mini", "from": null, "cloud_synced_epoch": null, "team_profile": true, "cloud": "save", "sync": {…},
    "setup": {…}, "offer": null, "config": {…}, "kernel": {…}, "used": true, "keep": 5,
    "backups": [{"id": "20261216-121459", "at_epoch": 1794100499, "size": 1014784, "files": 122, "auto": null}]}`
  - `kind`（新加的）：现在拿哪个浏览器打开它：`cca-chromium`（启用了独立浏览器的账号）| `system-chrome`（没启用的：这台 Mac 上的 Google Chrome，个数不限）；现在打不开（差哪一步看 `setup`）是 null。不认识的当 `cca-chromium`；旧版 cca 没有这一项。
  - `id`：这份资料的编号（16 个十六进制字符）：第一次经 cca 打开这个账号的浏览器时定下，改别名、恢复备份都不变，导入别的 Mac 导出的那一份时换成那一份的
    （同一份资料搬到哪都是这个编号）。还没打开过、也没从云端取下来过（4.4b）是 null（`created_epoch`、`device` 也是）。`created_epoch` 是定下的时间（整秒），`device` 是在哪台设备上定下的（主机名）。
  - `chip`：网站看到的芯片（`Apple M3` 这样），没定下的、用 Google Chrome 的（没有固定的）是 null；有 `config` 时照它的 `now`（机型、屏幕也有）。
  - `from`：这份资料是从别的 Mac 导入的时候是 `{"device": 导出的设备, "made_epoch": 导出的时间, "at_epoch": 导入的时间}`，没导入过是 null。
  - `used`：资料目录里有没有东西（打开过、导入过）：没有时「在这台 Mac 上备份」灰着（cca 也会说 `browser_empty`）。
  - `keep`：每个账号留几份备份（多了删最旧的；恢复用的那一份不删）。
  - `backups[]`：这台 Mac 上的备份，最新的在前：`id` 是备份的编号（`YYYYmmdd-HHMMSS`，同一秒的第二份加 `-2`），`at_epoch` 是备份的时间，`size`（字节）、`files`
    （文件数，缓存不算），`auto`：`null`（手动备份）| `restore`（恢复以前自动备份的那一份现在的）| `import`（导入以前自动备份的）| `pull`（从云端恢复以前的）| `migrate`（换浏览器内核以前的），别的值当作自动备份。
    备份只在这台 Mac 上恢复得了（Cookie 用这台 Mac 钥匙串里的密钥加密着）；换 Mac 用导出、导入，或者云端备份。
  - `team_profile`：这个账号在 Team 的独立浏览器里；`cloud_synced_epoch` 是这台 Mac 上次上传、恢复的时间，没有过是 null。
  - `cloud`（新加的）：这个账号现在用得了云端备份的哪几样：`save`（存、取回都能：付费的套餐）| `load`（存不了新的，以前存的还取得回来：套餐到期了，或者换回免费版以前存过）| null（没有：免费版没有云端备份，或者没启用）。
    App 照它给「存到云端」「从云端恢复…」，null 时两样都不给。旧版 cca 没有这一项：照 `team_profile`，是 true 就当 `save`。
  - `sync`（4.1.1 起；`cloud` 不是 `save` 的是 null）：在这台 Mac 上用完自动和云端同步（docs/dev/browser.md「自动同步」）：`{"auto": true, "pending": true, "note": {"code": "newer", "why": "云端有别的设备存的新一份：…", "at_epoch": 1794041000}}`。
    `auto`：开着没有（默认开着；退出浏览器后存到云端，打开前换上别的设备存的新一份，这台 Mac 上还没登录过的一开始就用云端的），App 给一个开关，运行 `browser sync on|off`（4.4b）；`pending`：用过、还没存上去（浏览器开着，或者上次没存成）；`note`：上一次为什么没存，存上了、关着的、又用过了的是 null。
    `code`：`newer`（浏览器开着的时候云端有了别的设备存的新一份，退出再打开就换上）| `behind`（别的设备存的为准：两台同时用过、那边是后用的，或者这里没登录、那边登录着；下次打开时换上）| `logged_out`（这里退出了登录，没有拿它换掉云端登录着的那一份）| `no_chrome`（登录状态还是 Google Chrome 存的：用独立浏览器打开一次就接着同步）| 4.1 的 `browser_*`（没连上、太大这些），
    `why` 是给人看的一句话，原样显示（不认识的 `code` 也一样）。后台存了、没存成都写进账号目录的 `browser.json`：App 看着它，变了就再读一次 `state`。
  - `owner`（4.1.2 起）：这台 Mac 给它在云端单独留一份、一键备份它（不是 Team 给的，或者给它的 Team 是这台建的）；`false` 的是别人建的 Team 给的（这台是成员，给了管理员身份的也是）：
    这台只和云端同步，App 不给「存到云端」，「全部备份」不算它（docs/dev/browser.md「备份和同步分开」）。旧版 cca 没有这一项，当作 `true`。
  - `setup`（新加的）：这个账号的浏览器打得开了没有、还差哪一步（docs/dev/browser.md「安装引导」；用着 Google Chrome 的也是都好了）：
    `{"ready": false, "step": "slot", "action": "enable", "team": "5d0c…", "team_name": "书房组", "admin": true, "why": "「书房组」的 Pro 还有 18 个名额（已用 2/20）",
      "steps": [{"id": "kernel", "done": true}, {"id": "slot", "done": false}]}`。`step`：`kernel`（下载安装）| `slot`（给这个账号启用）| `ready`；`action` 是下一步做什么：`install`（下载；还没有激活过的 Team 时顺带开免费版，
    不用填什么）| `enable` | `enroll`（它的 Team 还没激活、它不在 Team 里：开免费版，顺带给它启用，也不用填什么）| `upgrade`（名额满了、套餐到期了：换一个账号，或者输激活码）| `roster`（和网关对一遍）| `sync`（同步 Team 的配置）| `ask`（这台设备是成员：请管理员做，App 不给按钮），`ready` 时是 null，不认识的当作能接着做；
    `why` 是给人看的一句话，原样显示。`team` 是说的哪个 Team 的编号（还没有是 null）、`admin` 是这台设备管得了它。4.1.0-beta.4 最前面还有一步 `service`（激活浏览器服务，`activate` | `renew`），后来的没有了。
    没 `ready` 时 App 在这一节里说 `why`、给一个按钮，按了跑 `cca [codex|agy] browser setup KEY`（4.4b 的提问会话，后面几步它自己接着做）；账号页的「网页版」这时把 `cca [codex|agy] web KEY` 当提问会话跑：弄好了接着打开。旧版 cca 没有这一项：照 `can_why.web` 的 `no_chrome` 提示。
  - `offer`（新加的）：用着 Google Chrome、能换成独立浏览器的账号（只有 `kind` 是 `system-chrome` 的；Intel 的 Mac 上没有）换过去差哪一步，和 `setup` 一样的样子；别的是 null。App 在「更多」里给「换成独立浏览器…」（`action` 是 `ask` 的不给），
    跑的也是 `cca [codex|agy] browser setup KEY`：登录状态会带过去。不催，不算差了什么。
  - `config`（新加的；用 Google Chrome 的是 null）：网站看到的是什么样的电脑、和 Team 给这个账号定的一样不一样（docs/dev/browser.md「配置的同步」）：
    `{"state": "synced", "team": "书房组", "rev": 2, "at_epoch": 1794041000, "by": "mini", "now": {"model": "MacBook Air (13-inch, 2025)", "chip": "Apple M4", "cores": 10, "gpu_cores": 8, "memory_gb": 16, "screen": "1470×956", "os": "15.5.0", "storage_gb": 256},
      "theirs": null, "own_kept": true, "pick": {"model": "apple-m4-air13-8g", "os": "15.5.0", "team": true}}`。`state`：`none`（Team 没给它定，这几项 Team 的都是 null）| `first`（还没打开过：第一次打开时用 Team 的）| `synced`（用的就是 Team 的这一版）| `pending`（Team 换了新的一版，下次打开时换上）|
    `differs`（用的是这台 Mac 自己的，和 Team 的不一样：不悄悄换，App 给「改用 Team 的」），不认识的当 `none`。`rev`、`at_epoch`、`by` 是 Team 的第几版、什么时候、在哪台设备上定的；`now` 是现在这一份（还没有是 null，各项认不出的是 null；
    `model` 是 Geekbench 单核排行上的机型名（4.1.2 及以前是「MacBook Air 13"」这样的）；`gpu_cores`（新加的）是 GPU 的核数，同一款分 GPU 的核数时分得清（网站看不到，认不出的是 null）；
    `memory_gb`、`storage_gb` 是这台「电脑」的内存、硬盘，GB，总是这一款 Mac 真卖过的那几种之一，App 照写，整 TB 的硬盘写成 TB；4.1.1 及以前的 `memory_gb` 是网页读到的那一档，最多 8；`host`（4.1.6 起，只在是 true 时有）：网站看到的是这台 Mac 的真实硬件（过验证，docs/dev/browser.md「真实硬件」），`model` 是「真实硬件」，`gpu_cores`、`screen` 是 null，别的几项是这台的：App 只写「真实硬件」，不写它们），
    `theirs` 是 Team 定的那一份（和现在的一样、没有时是 null）；`own_kept`：这台 Mac 自己原来的还留着，能换回去（`browser config own`）。
    `pick`（新加的）：能给它指定机型和 macOS 的版本（`browser config set`，4.4b）；现在打不开的是 null，App 不给「机型和系统…」。`model` 是现在的机型的编号、`os` 是系统的版本（下次打开时要用的那一份：机型不给选了的是接替它的那一款；用这台 Mac 的真实硬件的是 `host`（4.1.6 起），`os` 是这台的系统；还没有的是 null）；
    `team`：改的是 Team 给它定的那一份（这台设备管得了这个 Team、用的就是 Team 的）：这台 Mac 的浏览器没开着的当场换上（`state` 是 `synced`），开着的、拿到这个账号的别的 Mac 下次打开时换上；false 是只改这台 Mac 的。
  - `kernel`（新加的；用 Google Chrome 的、现在打不开的是 null）：`{"version": "159.0.8154.108-cca.2", "auto": false, "newer": "159.0.8154.108-cca.3"}`（docs/dev/browser.md「内核的自动更新」）：`version` 是下次打开它用哪一版 CCA-Chromium，
    `auto` 是跟不跟着自动更新内核（默认跟着；关了的停在 `version` 这一版），`newer` 是停在旧版的、这台 Mac 上已经装着的更新的那一版（没有是 null）。App 给一个开关，运行 `browser kernel auto on|off`（4.4b）。

`config`：

- `route_pref`：`auto`（连得上路由器走路由器，连不上走本机 Clash）| `router` | `local`。
- `router.configured`：配置过路由器；`proxy_host` 是账号端口所在的主机（可能和 `host` 不同）。
- `local.configured` / `client`：本机 Clash（`builtin` | `""`）。3.3.0-beta.8 起本机出口只有内置代理（`builtin`，App 要托管它的内核，
  见 7）；以前配的 `clash-verge` / `manual` 当作没配置，报 `""`。`name` 是给人看的名字（现在总是 `内置代理`），App 照着显示。
- `local.udp`：本机 UDP 走节点（`cca local udp`，见 7.1）。只在 macOS 上（Linux 上是 null；旧版 cca 没有这一项，当作 null）：
  `{"node": "US-A" | null, "state": "off" | "ok" | "stale" | "missing" | "undefined", "installed": bool, "running": bool, "other_vpn": "utun5" | null, "paused": bool}`。`node` 是设的节点（没开是 null）；
  `state`：`off` 没开（本机客户端不是内置代理时也是 `off`）| `ok` 装着的就是设的这一份 | `stale` 装着的配置旧了（节点的定义变了、cca 更新了：
  再打开一次，要输管理员密码）| `missing` 设了，系统服务却不在了 | `undefined` 内置代理里已经没有这个节点转发 UDP 的定义；`installed`：root 的系统服务
  装着（不管开没开）；`running`：root 的内核在跑（`ok` 却没在跑：刚开机还没起来，或者系统设置里没允许它在后台运行）。认不出的 `state` 当作有问题，
  提示在终端里运行 `cca local udp` 看。`other_vpn`：别的 VPN、代理客户端的 TUN 接管了这台 Mac 的流量，root 那边先让给了它（内核停着，`running`
  是 false）时那块虚拟网卡的名字，它关掉后自动接回节点（见 7.1），App 不提示重新打开；没让开是 null（旧版 cca 没有这个字段，当作 null）。
  `paused`：在家暂停着（`ok`、没在跑也是正常的：在家时路由器已经让这台 Mac 的 UDP 出了大陆，cca 先停着本机的，出门在外时自动再打开，见 7.1；
  旧版 cca 没有这个字段，当作 false）。
- `onboarded`：这台机器走过配置向导、或者已经有账号/配过路由器/配过本机客户端。`false` 时 App 首页给个「开始配置」的欢迎（`WelcomeBanner`），
  点了走配置向导（`cca _onboard` 提问会话，要 `hello.forms`）。旧版 cca 没有这个字段：当作已配置，不弹向导。
- `cost_line`：cca 启动的会话（官方账号）在状态栏里显示不显示本次金额、上下文和额度（用户自己配了状态栏的工具不加；`cca cost line on|off`，3.5）：config.json 里
  没写 `"cost_line": false` 时是 true。折合金额关掉了（`"cost": false`）时开着也不显示，这一项照样照 `cost_line` 给。旧版 cca 没有这个字段：App 不显示开关。
- `cost_review`：Codex 的自动审查按哪个模型的价格折算（`cca cost review`，3.5；docs/dev/cost.md「自动审查的等效模型」）：`{"model": 自动审查用的模型（会话记录里的名字，
  现在是 "codex-auto-review"）, "as": 现在按哪个, "default": 默认按哪个（现在是 "gpt-6-luna"）, "choices": [{"id": 模型名, "name": 好读的名字}…]}`，`choices` 照价格表的先后，
  `as` 一定在里面。App 在设置的「折合金额」里给一个选择栏（选项和名字照 `choices`，`default` 那一项后面写「（默认）」），选了运行 `cca cost review <id>`；
  `models[]` 里 `model` 是它的那一行，估算的说法也照它认。只管这台设备统计的那一份（别的设备的金额照它们自己的设置算）。旧版 cca 没有这个字段：App 不显示这一栏。
- `fingerprint_threshold`（3.9.20 起）：模型检测的阈值（3.6「阈值」）：`{"default": 60, "min": 1, "max": 99, "choices": [30, 35, …, 95], "tools": {"claude": 60, "codex": 60, "agy": 60}}`。
  `tools` 是三种工具现在的阈值（百分比的整数：回答像要的模型的比例不到它算疑似降智），三种都有；`min`、`max` 是能设的范围，`choices` 是给选的几档。
  App 在设置里给「模型检测」一节，App 里显示的工具各一个下拉（选项照 `choices`，再加上现在的值：终端里能设成别的数；`default` 那一项后面写「（默认）」），
  选了运行 `cca [codex|agy] fingerprint threshold <百分比>`。旧版 cca 没有这个字段：App 不显示这一节。
- `session_limits`（4.0.22 起）：官方账号的会话限制（docs/dev/usage.md「命令行会话登记」；第三方 API 账号不限）：每一项一个
  `{"value": 现在的, "default": 默认的, "max": 能设的最大的, "choices": [给选的几档…]}`，按时间窗口算的另有 `window`（窗口多长，秒）。数都是整数，最小是 0，
  0 是不限（`gap` 是不用隔）。项：`max`（单账号同时运行的会话最多几个）、`gap`（同一账号两次启动至少隔几秒）、`acct`（单账号 `window` 秒内最多启动几个）、
  `burst`、`global`（所有账号 `window` 秒内最多启动几个：短的那个、长的那个）。4.1.18 及以前只有这五项，三种工具的官方账号一起用；以后的另有同样的五项，名字前面
  带 `claude_`（`claude_max`……），默认更严：Claude 的账号照它们，不带的五项只管 ChatGPT、Gemini 的账号，两组各算各的。
  App 在设置里给「会话限制」一节（有 `claude_*` 的分「Claude」「ChatGPT、Gemini」两组，Claude 在前），照这个先后各一个下拉（选项照 `choices`，
  再加上现在的值：终端里能设成别的数；0 写「不限」，`default` 那一项后面写「（默认）」；不认得的项不显示），选了运行 `cca session-limits <项> <数>`。
  以后启动的会话照新的算，已经开着的不受影响。旧版 cca 没有这个字段：App 不显示这一节。
- `risk`（新加的，hello 有 `risk`）：官方账号的风控策略（`cca risk set`）：`claude` / `codex` / `agy`（新加的，`{"value": true, "default": true}`：这种工具的账号查不查，默认只有 `claude` 是 true；旧版的 cca 没有这三项：三种都查，App 不显示开关）、`intercept`（`{"value": false, "default": false}`：启动前是否拦截出口撞车、跨设备冲突、同仓急切与会话污染；默认不拦，4.1.24 及以前默认拦，App 照 `default` 说。打分、标签、关联不看它；关着时 App 不列下面三项）、`cooldown`（同仓短时切号冷却分钟数，默认 5，0 是不检查）、`travel`（跨国出口跳变拦截窗口分钟数，默认 60，0 是不检查）、`quarantine`（死号近期活跃仓库隔离期小时数，默认 48，0 是不检查）；同时各官方账号有 `accounts[].risk`（0–100 风险评分、等级、疑似封禁、因子与关联账号；没开检测的工具是 null，只有确认过封禁的账号和落在它用过的出口上的账号有），顶层有 `state.risk`（按工具分域的多账号关联边、≥70% 高危关联簇、30 天脱敏封号墓碑与仓库豁免；没开检测的工具只有后两样）。
  另有 `safeguard`（新加的，hello 有 `safeguard`；`{"value": true, "default": true}`）：Claude 账号触发 SafeGuard 以后提不提醒（`cca risk set safeguard on|off`，顶层的 `safeguard`）。和检测开没开、启动前问不问都没有关系，关掉以后次数照样统计。
- `reviewer`（新加的）：并行评审请哪个账号、用什么模型（docs/dev/review.md）：打开了并行评审的 Claude Code 会话（启动时带 `--review`：hello 的 `review_launch`；4.1.27 及更早是选了以后 cca 启动的都打开）每做完一轮（4.1.32 以后的版本，做很久的一轮中途也看），请这个 ChatGPT 或 Gemini 账号在旁边看一遍。每一项总在：`tool`（`codex`、`agy`）、
  `id`（账号目录名，同 `tools[].accounts[].id`）、`key`、`name`（账号表的键、给人看的名字）。都是 null 是没选；`key`、`name` 是 null、`tool`、`id` 有是选的账号不在账号表里了（这时不评审，带 `--review` 的启动不了）。
  `model`、`effort`、`fast` 是现在用的模型、思考强度、快速模式，`default` 是没另外设过时的那一份，`choices` 是能换成哪些（`models`、`efforts` 两个字符串数组，`fast` 是有没有快速模式）：
  `models` 是 cca 知道的几个，现在用的可以不在里面（终端里能写别的）；第三方 API 账号的是空的（不知道它的接口有哪些），没另外设过时 `model`、`effort` 是 null（照账号自己的设置）。
  ChatGPT 的账号共用一份设置，Gemini 的共用一份，第三方 API 账号各是各的。没选时这几项都是 null；4.1.0 及以前没有这几项（App 只给选账号那一栏）。
  App 在设置里给「并行评审」一节，一个下拉：关闭、每个 ChatGPT 和 Gemini 账号（没登录的注明），说清楚对话会发给那个账号的服务商、用它的额度；选了运行 `cca reviewer <工具>:<id>`，
  关掉（hello 有 `review_launch` 时是「不评审」：不选了）是 `cca reviewer off`（在这里选就是同意，没有另外的同意项）；有 `choices` 时下面还有「模型」「思考强度」「快速模式」，`default` 里的那一项后面写「（默认）」，选了运行
  `cca reviewer --model|--effort|--fast <值>`（选默认的那一项写 `default`：以后 cca 换了默认的跟着换）。选的账号不在了时把它写成「已不在列表中」的一项。换了账号、模型对正在评审的会话也管用（从下一次评审起）；没打开评审的会话要重新启动才有。
  旧版 cca 没有这个字段：App 不显示这一节。4.1.6 起它就是 `reviewers.claude`（留着给旧版 App）。
- `reviewers`（4.1.6 起，hello 有 `reviewers`）：三种工具的会话各请谁评审：`{"claude": …, "codex": …, "agy": …}`，照 `TOOLS` 的先后三项都在（没启用的工具也有），
  每一项和 `reviewer` 一模一样的样子，评的是那种工具的会话：`claude` 的请 ChatGPT 或 Gemini 账号（`tool` 是 `codex`、`agy`），`codex` 的请 Claude 或 Gemini（`claude`、`agy`），
  `agy` 的请 Claude 或 ChatGPT（`claude`、`codex`）：同一种工具自己评自己不行。Claude 账号的默认是 `opus`、`xhigh`、不开快速模式。改的命令前面带那种工具的前缀：
  `cca reviewer …`（Claude Code 的会话）、`cca codex reviewer …`、`cca agy reviewer …`，参数和 `reviewer` 的一样。Codex、Antigravity 的会话里评审有问题时显示在会话里，
  下一句话开头写 `+评审` 才交给会话里的模型（不写就不交）；远程会话里点按钮定（9.1 的 `review`、9.2 的 `cca remote review`）。
  选好了（`key` 不是 null）、hello 又有 `review_launch` 的那种工具，App 在启动会话的地方才给「并行评审」（6、9.5、9.6）。
  App 在设置里给「并行评审」一节里一种工具的会话一块（启用了的工具，照 `TOOLS` 的先后）：「Claude Code 的会话」「Codex 的会话」「Antigravity 的会话」各一个下拉（不评审、另外两种启用了的工具的账号）和那几个模型的选项。
  旧版 cca 没有这个字段：App 只给 `reviewer` 那一份。
- `relay`（新加的）：代理中转（2.5；docs/dev/relay.md）：账号的节点从这里直接连不上时，先连到哪个中转。`router`（配置了路由器才有）是路由器上的、`local`（用内置代理时才有）
  是内置代理的：两边各选各的。各是一个数组，一个 Team 一项，同 2.5 的 `teams[]`，没有 `now` 和测出来的那几项（不问内核，只读这台设备记着的）。路由器那一份的每一项另有
  `pending`：这台设备改过、还没写到路由器上（没同意重载路由器上的 Clash），同步路由器（`cca router sync`，要先同意 `router_reload`）以后才生效；App 在那一项下面说一句、给「同步路由器」。
  有哪些中转、哪些节点要经它由 Team 的管理员定（`cca team relay`，只在命令行里）；没有 Team 定过、旧版 cca 没有这个字段：App 不显示「代理中转」一节。
  账号的节点在几个 Team 里都要经中转连时，只能经其中一个 Team 的：这几个 Team 的那一项另有 `prefer`、`prefer_open`、`shared`（2.5），App 给一个选单选优先用哪个 Team 的
  （`cca relay prefer`）；没有共用的节点、旧版 cca 没有这几个字段，不放这一行。
- `browser_plans`（新加的）：浏览器服务有哪几档（`cca team plans --json` 是同一份；docs/dev/browser.md「套餐」），从低到高：
  `[{"id": "free", "label": "Free", "tier": "entry", "paid": false, "profiles": 3, "seats": 10000, "vault_versions": 0, "vault_max_bytes": 0, "teams": 2, "swap_hours": 72}, …]`。`label` 原样显示；`tier` 是档位，
  取值和画法同账号的 `plan_tier`（`entry` | `standard` | `advanced` | `premium`，不认识的、空的只写名字）；`profiles` 是几个独立浏览器、`vault_versions`、`vault_max_bytes` 是云端给每个账号留几份、一份最大多少（免费版没有云端备份，都是 0：App 写「没有」）；
  `seats` 是以前的设备上限，现在各档都不限设备（写 10000，给还列着它的旧 App 看），App 不再显示；`teams` 是一台设备上最多几个 Team 用它（不限是 null），`swap_hours` 是换一个账号要等几小时（0 是不用等）。数字只说签发时给多少，一个 Team 手里有多少照 `config.teams[].browser_plan`（4.14）。App 在 Team 卡片的「各档对照」里列出来；旧版 cca 没有这个字段：不给这个入口。
- `private_token`（3.8.13 起）：私有版（hello 的 `edition`）从私有仓库更新用的 GitHub 令牌：`saved`（存着没有）、`hint`（掩码，像 `github_pat_…wxyz`；
  没存是 null）、`saved_epoch`（什么时候存的）、`bad`（GitHub 不认它了：过期了、被撤销了、看不到私有仓库了，自动更新、检查更新时发现的；重新输入、
  GitHub 又认了就是 false）。只读 `~/.cca/update` 里记下的，不读钥匙串、不联网。令牌本身不进 state。私有版上 `bad` 是 true、或者 `saved` 是 false 时
  私有版收不到更新：App 在窗口顶上提示，按钮是「重新输入令牌…」（`cca update private --token`，提问会话）。旧版 cca 没有这个字段：当作没存、不提示。
- `policy`：3.6.0 起总是 `{"configured": false, "repo": null, "next_check_epoch": null, "state": "off", "accounts": 0, "parked": 0}`。
  以前是维护者共享的账号（维护者的映射，那时的 4.12）：3.6.0 去掉了，Team 代替它（4.14）；接口只加不删，cca 照旧给这一份关着的，App 不读
  （3.6.0 以前的 cca 给的 `on`、`pending` 也不管：App 不再有维护者的共享的入口）。
- `hubs`：这台设备经哪几台服务器和别的设备同步（设备统计、记下的 API key、折合金额）：各个 Team 的（4.14：这台设备加入了、取到了配置、
  接上了服务器时；照加入的先后）；都没有是 `[]`。旧版 cca 没有这个字段：当作 `[]`。每一项：`kind`：`team`（多两项：`team` 是 Team 的编号，
  `team_name` 是它的名字）。App 不认识的 `kind` 跳过：3.5.2 的 cca 还会给 `own`（自己的同步服务器，3.5.3 去掉了），3.6.0 以前的还会给
  `maintainer`（维护者的服务器，在最前面；3.6.0 去掉了）；`url`、`host`（地址，`host` 是显示用的主机和端口）；`state`：`ok`（最近一次成了）|
  `pending`（还没同步过）| `error`（最近一次没成，`error` 是给人看的原因），不认识的当 `error`；`checked_epoch`：最近一次成功的时间（没有为 null）；
  `accounts`：经它同步的账号数（各工具加起来；用不了时 0）；`name`：这台设备在它上面的名字（上次同步折合金额时服务器说的，没同步过是 null）。
  `members`、`joined_epoch`、`pinned` 总是 null，`can_invite` 总是 false：以前只有自己的同步服务器才有值，接口只加不删，照旧给；App 不读。

`routing`：

- `slots`：端口池的每个槽位（数量是 `pool_size`，8 的倍数）。`tool` / `key` 为 null 的是空槽位（`node` 是 `REJECT`）。
  `local_node` 是内置代理的节点定义里的叫法（按服务器地址认：路由器上改了名、还没同步时也认得出；没配内置代理、认不出时和 `node` 一样）。
- `sync`：路由器和这台 Mac 上的账号表一致吗。`ok` | `pending`（下次启动账号时会同步，也可以点“同步路由器”）| `n/a`（没配置路由器）。
- `local_sync`：本机 Clash 的端口池是否最新，`ok` | `pending` | `n/a`（没配置本机 Clash）。内置代理的内核在运行时 cca 自己让它跟上
  （改了账号表、重新选了可选节点、删了自定义节点、Team 的配置变了之后马上，在家启动账号时在后台；内核由 `_core run` 起时照最新的配置起），`pending` 只在这之间、
  重新加载没成功时出现：分流页的「现在更新」运行 `local setup`（已经配置过时不再问，让内核就绪、重新加载）。
- `nodes`：可选节点和用它的账号。

`errors[]`：`{"code": "config_unreadable" | "table_unreadable" | "account_unreadable", "tool": "claude" | "codex" | "agy" | null, "message": "…"}`（文件读不了；
`account_unreadable` 是某个账号目录里的登录状态文件读不了，这个账号当作没登录）。
`tools[].errors[]`：账号表校验不过的地方，`{"code": "table_invalid", "message": "…"}`（有它时启动会失败，App 提示在终端里 `cca [codex] edit`）。
`tools[].settings_problems[]`：共享设置里会盖掉账号代理 / 接口 / 凭证的项，形如 `"settings.json:ANTHROPIC_BASE_URL"`（只用来显示）。
`tools[].chrome`：这台机器上有没有能用的浏览器（Google Chrome 或者 CCA-Chromium）：网页版要它才能经账号的出口打开；一个账号打不打得开看它自己的 `can.web`。
`notices[]`：只读对账时“本来会做”的改动（照 Team 给这台设备的配置），下一次真正运行 cca 时会写进去：
`{"code": "policy_added", "tool", "key", "node"}`（加入 Team 给的账号；`key` 是对完别名以后的键，同一轮里换了别名的不另有 `policy_alias`）、`{"code": "policy_alias", "tool", "key"（新键）, "old_key"}`（补上别名，
或者照 Team 改了的别名跟着改、和别的账号撞了换成「Team 的名字-别名」、空出来了换回 Team 给的；3.8.7 起还有别名是 Team 起的、现在没有 Team 给它别名、
Team 把它给了别的账号时让出来：`key` 是只写邮箱的新键）、`{"code": "policy_pinned", "tool", "key", "node", "old_node"}`（照 Team 锁定的节点改）、`{"code": "nodes_filled", "node"}`；
3.8.8 起还有 `{"code": "nodes_pruned", "node"}`：没有配置路由器、在外面走内置代理的设备上，可选节点里这台设备上没有定义、也没有账号在用的节点去掉（多半是 Team 以前给过、
后来不给了的；不是照 Team 的配置改的，只是对账时一起说）。Team 不再给这台设备的账号还有两种（以前的 cca 就有，3.8.8 才写进这里）：
`{"code": "team_parked", "tool", "key"}`（Team 加进来的账号移出账号列表：从账号表去掉，登录目录和钥匙串留着，再给回来时照原来的键加回去）、
`{"code": "team_busy", "tool", "key"}`（要移出的账号还有命令行会话在运行：先不移，会话结束后的下一条命令再移）；3.9.6 起还有
`{"code": "team_dropped", "tool", "key", "team", "team_name"}`（Team 不再给的账号是这台设备本来就有的：留在账号表里，等用户定删除还是保留，账号的 `team_dropped`；
`team` 是 Team 的编号，`team_name` 是它的名字，读不出来时是空的）、
`{"code": "team_sorted", "tool"}`（Team 的账号列表变了——加了、去掉了、换了先后——，这个工具的账号表里 Team 给的账号照它重新排先后：排在一起、照 Team 的先后，
这台设备自己的账号位置不动；账号表的先后变了，端口、路由器、启动器的颜色照旧不变，`base_order`。Team 的列表不变时不再排：用户自己调过的先后留着）。
名字里的 `policy` 是以前维护者的映射（3.6.0 去掉了）留下的叫法，没有改。

`cost_total`（顶层，折合金额页的页头）：所有账号的折合金额加起来（4.0.12 以后含第三方 API 账号的）；3.9.8 起也加上不在账号表里、cca 管过的账号（`removed`）。
3.9.8～3.9.12 还加上了认不出是哪个账号的（`unattributed.cost`，`unattributed.counted`），3.9.13 起不加：合计只算 cca 管过的账号。config.json 里写了 `"cost": false`、没有 Claude、Codex、Antigravity 的账号（4.0.12 及以前只看官方账号）时为 null
（旧版 cca 没有这个字段，同样当作 null）。

```json
"cost_total": {
  "currency": "USD", "prices_date": "2026-11-13",
  "current_usd": 340.2, "weeks_usd": 3021.5, "average_usd": 812.0, "average_day_usd": 70.1, "days_usd": 2101.0, "today_usd": 33.0,
  "weeks_cache_hit": 0.9736, "days_cache_hit": 0.9741,
  "days": [{"start_epoch": 1794009600.0, "end_epoch": 1794096000.0, "date": "2026-11-13", "current": true, "usd": 33.0}],
  "by_tool": {"claude": {"current_usd": 300.1, "weeks_usd": 2800.2, "average_usd": 760.0, "average_day_usd": 65.0, "days_usd": 1950.0, "today_usd": 31.2},
              "codex": {"current_usd": 40.1, "weeks_usd": 221.3, "average_usd": 52.0, "average_day_usd": 5.1, "days_usd": 151.0, "today_usd": 1.8}},
  "models": [{"model": "claude-opus-5-5", "weeks": {"usd": 2790.0, "requests": 29800, "unpriced_requests": 0},
              "days": {"usd": 1945.0, "requests": 20500, "unpriced_requests": 0}},
             {"model": "gpt-6.2-astra", "weeks": {"usd": 221.3, "requests": 2400, "unpriced_requests": 0},
              "days": {"usd": 151.0, "requests": 1600, "unpriced_requests": 0}},
             {"model": null, "weeks": {"usd": 10.2, "requests": 120, "unpriced_requests": 0},
              "days": {"usd": 5.0, "requests": 60, "unpriced_requests": 0}}],
  "me": {
    "current_usd": 182.41, "weeks_usd": 1812.4, "average_usd": 430.3, "average_day_usd": 41.2, "days_usd": 1240.2, "today_usd": 31.2,
    "days": [{"start_epoch": 1794009600.0, "end_epoch": 1794096000.0, "date": "2026-11-13", "current": true, "usd": 31.2}],
    "by_tool": {"claude": {"current_usd": 182.41, "weeks_usd": 1812.4, "average_usd": 430.3, "average_day_usd": 41.2, "days_usd": 1240.2, "today_usd": 31.2},
                "codex": {"current_usd": 0.0, "weeks_usd": 0.0, "average_usd": null, "average_day_usd": null, "days_usd": 0.0, "today_usd": 0.0}},
    "models": [{"model": "claude-opus-5-5", "weeks": {"usd": 1812.4, "requests": 19400, "unpriced_requests": 0},
                "days": {"usd": 1240.2, "requests": 13300, "unpriced_requests": 0}}]
  },
  "devices": [
    {"id": "SHA256:…", "name": "studio-mac", "me": true, "revoked": false, "stale": false,
     "current_usd": 182.41, "weeks_usd": 1812.4, "average_usd": 430.3, "average_day_usd": 41.2, "days_usd": 1240.2, "today_usd": 31.2,
     "days": [{"start_epoch": 1794009600.0, "end_epoch": 1794096000.0, "date": "2026-11-13", "current": true, "usd": 31.2}],
     "by_tool": {"claude": {"current_usd": 182.41, "weeks_usd": 1812.4, "average_usd": 430.3, "average_day_usd": 41.2, "days_usd": 1240.2, "today_usd": 31.2},
                 "codex": {"current_usd": 0.0, "weeks_usd": 0.0, "average_usd": null, "average_day_usd": null, "days_usd": 0.0, "today_usd": 0.0}},
     "models": [{"model": "claude-opus-5-5", "weeks": {"usd": 1812.4, "requests": 19400, "unpriced_requests": 0},
                 "days": {"usd": 1240.2, "requests": 13300, "unpriced_requests": 0}}]},
    {"id": "SHA256:…", "name": "carol-air", "me": false, "revoked": false, "stale": true,
     "current_usd": 157.79, "weeks_usd": 1209.1, "average_usd": 381.7, "average_day_usd": 28.9, "days_usd": 860.8, "today_usd": 1.8,
     "days": [{"start_epoch": 1794009600.0, "end_epoch": 1794096000.0, "date": "2026-11-13", "current": true, "usd": 1.8}],
     "by_tool": {"claude": {"current_usd": 117.69, "weeks_usd": 987.8, "average_usd": 329.7, "average_day_usd": 23.8, "days_usd": 709.8, "today_usd": 0.0},
                 "codex": {"current_usd": 40.1, "weeks_usd": 221.3, "average_usd": 52.0, "average_day_usd": 5.1, "days_usd": 151.0, "today_usd": 1.8}},
     "models": [{"model": "claude-opus-5-5", "weeks": {"usd": 977.6, "requests": 10400, "unpriced_requests": 0},
                 "days": {"usd": 704.8, "requests": 7200, "unpriced_requests": 0}},
                {"model": "gpt-6.2-astra", "weeks": {"usd": 221.3, "requests": 2400, "unpriced_requests": 0},
                 "days": {"usd": 151.0, "requests": 1600, "unpriced_requests": 0}},
                {"model": null, "weeks": {"usd": 10.2, "requests": 120, "unpriced_requests": 0},
                 "days": {"usd": 5.0, "requests": 60, "unpriced_requests": 0}}]}
  ],
  "scan": {"state": "ready", "updated_epoch": 1794041000.0},
  "removed": [{"tool": "claude", "emails": ["old@example.com"], "accounts": 2, "cost": {…}}],
  "unattributed": {"days_usd": 12.3, "requests": 40, "claude_code": "2.1.330", "claude_code_old": false, "app_hook": "off", "counted": false,
                   "why": [{"code": "claude_app", "last_epoch": 1794031200.0, "claude_code": null}],
                   "cost": {"currency": "USD", "prices_date": "2026-11-13", "since_epoch": 1791158400.0, "weeks": […], "days": […],
                            "summary": {…}, "devices": […], "unpriced_models": [], "models": […], "sync": {…}},
                   "unsynced": [{"id": "SHA256:…", "name": "old-air"}]}
}
```

- 各账号的周期不一样（额度窗口各自的重置时间），所以没有按周加起来的柱子：`current_usd` 是各账号当前那一项加起来，`weeks_usd`、`days_usd`、
  `today_usd` 同理；`average_usd`、`average_day_usd` 是有平均值的账号的平均加起来（一个都没有为 null）。`days[]` 是最近 30 个本地日历日，
  各账号加起来（日期是共同的）。
- 3.9.8 起顶层、`me`、`devices[]` 的几项（金额、平均、`days[]`、缓存命中率、`models[]`）里，「各账号」还包括 `removed[]`（3.9.11 起含别的设备上的那几份：
  `me` 只算其中这台设备的，`devices[]` 算那一台的；也进它那个工具的 `by_tool`）。3.9.8～3.9.12 还包括 `unattributed.cost`（所有设备的：`me` 是其中这台设备的
  那一份，`devices[]` 是那一台的；认不出的不分工具，不在 `by_tool` 里：`by_tool` 加起来再加上它才是总数），`unattributed.counted` 为真；3.9.13 起不包括
  （`counted` 为假，`by_tool` 加起来就是总数）。以前的 cca 没有 `counted`，几项都不含这两样。
- `weeks_cache_hit`、`days_cache_hit`（3.7.6 起）：缓存命中率，各账号的 token 先加起来再算（不是各账号的比率平均；`me` 是各账号里这台设备的、
  `devices[]` 是那台设备的），算法同账号的 `summary`，没有输入时为 null；`by_tool`、`me`、`devices[]` 里也有，`models[]` 的每一段有 `cache_hit`。
- `by_tool`：按工具分开的同样几项，只列启用了的工具（`agy` 3.7.2 起）；3.9.8 起含这个工具的 `removed`，不含 `unattributed`。
- `models[]`：所有账号按模型加起来（3.6.8 起），一项的样子、排法和账号的 `models[]` 一样（`tokens` 也是各账号的加起来；3.9.1 及以前的 cca 没有 `tokens`）；`me`、`devices[]` 里也有，
  各自的加起来（旧版 cca 没有：App 不显示按模型的那一块）。3.9.8 起也含 `removed[]` 的；`unattributed.cost` 的只有 3.9.8～3.9.12 含（`counted`）。
- `me`：只算这台设备的同样几项（`days`、`by_tool` 也有，工具和顶层的一样）：各账号里 `me` 为真的那台设备的 `summary`、`days_usd` 加起来，
  这台设备没有记录的账号不算（App 的「本机」）。顶层的几项是所有设备的。旧版 cca 没有这一项，App 的本机合计写「—」。
- `devices[]`：按设备分开加起来的同样几项（App 的设备菜单），每台多几项：`id`、`name`、`me`（和账号里 `devices[]` 的一样）、
  `revoked`（3.6.6 起总是 false：移除了的设备不列；以前是哪个账号里同步来的说撤销了就是）、`stale`（每个账号里都很久没同步上来；App 在菜单里标出来）。这台设备总在第一项（和 `me`
  一样的数字，哪个账号都没用过时都是 0）；别的设备按 `id` 归到一起，只算 `used` 的（只为诊断列出来的不算，一个账号都没用过的不列），
  按 30 天的金额从多到少排（一样多按名字、再按 id）。（3.6.5 及以前：撤销了的 key 只在一个账号里并进同名的那一台，别的账号里只有撤销了的那份时，它在这里单独一项。）
  各台设备加起来就是顶层的。旧版 cca 没有这一项（App 的菜单里只有所有设备、本机）。
  3.6.8 起，只有认不出是哪个账号的用量的设备（`unattributed.cost.devices[]` 里有、哪个账号都没用过）也列出来，列在最后（按它认不出的那 30 天的金额
  从多到少），几项都是 0、`models` 是 `[]`，App 看它时只有「无法识别账号」那一部分有数字。3.9.8～3.9.12 别的设备的几项含它认不出账号的那一份，
  这样的设备和别的一起按 30 天的金额排。
- `scan.state`：`ready`（统计过，`updated_epoch` 是最后一次）| `scanning`（正在统计：第一次要把会话记录全读一遍，可能要一会儿）|
  `never`（还没统计过：App 显示“正在统计”并运行一次 `cost sync`）。
- `unattributed`：这台设备最近 30 天里认不出是哪个账号的用量（会话记录里没有账号信息）：`days_usd`、`requests` 只给以前的 App
  “另有多少没算进来”这一句用。`why`、`claude_code`、`claude_code_old` 和这台设备的 `devices[].diag` 一样（旧版 cca 没有：App 当作 `[]`、null、false）；
  3.7.5 起 App 不显示它们（3.7.4 及以前说原因，`claude_code_old` 为真时提醒这台设备更新 Claude Code）。
  `app_hook`（3.6.9 起）：这台设备记不记 Claude App 里 Code 会话的账号（`cca cost hook`，3.5）：`on` | `off`；不是 macOS 时是 null，
  旧版 cca 没有。3.7.5 起 App 不用它（3.7.4 及以前是 `off`、`why` 里又有 `claude_app` 时在这一句旁边给「记下账号…」）。
  - `cost`（3.6.8 起）：认不出是哪个账号的用量，所有设备的：每台设备经它在的各个 Team（有它用的账号的那几个）的服务器传一份
    （和账号的那一份同一种密文、同一把密钥，账号摘要是固定的那一个，见 server/README.md「折合金额」），这里是这台设备的和别的设备传来的。
    和账号的 `cost` 一样的样子（`weeks[]` 都按日历周切：`basis` 都是 `calendar`，没有额度窗口），`summary`、`devices[]`、`models[]`、
    `unpriced_models`、`since_epoch` 的意思都一样，各台设备带着自己的 `diag`；`devices[]` 只列有这种用量的设备（这台设备没有时也不列），
    同一台机器经几个 Team 传的并成一项。`sync`：最近同步过它的那台服务器的（`missing` 总是 `[]`；不在 Team 里是 `local_only`、
    关了设备统计是 `off`：只有这台设备的）。哪台设备都没有这种用量时为 null。3.9.8～3.9.12 顶层、`me`、`devices[]` 的几项含它（`by_tool` 不含），
    以前的、3.9.13 起的 cca 都不含它。App 把它单独列一行「无法识别账号」，看所有设备时用 `summary`、`days[]`，看某一台时用 `devices[]` 里 `id` 一样的那一项（没有就是 0）；
    算进了合计（`counted`）、合计分工具列时，合计里另有一行「无法识别账号」。旧版 cca 没有这一项：App 只照 `days_usd`、`requests` 说这台设备的。
  - `counted`（3.9.8 起）：`cost` 算没算进顶层、`me`、`devices[]` 的几项。3.9.8～3.9.12 总是 true；3.9.13 起总是 false（维护者定的：
    合计只算 cca 管过的账号，认不出是哪个账号的说不准是不是）。以前的 cca 没有这一项，当作 false。为假时 App 说「无法识别账号的用量不计入合计」。
  - `unsynced`（3.6.8 起）：设备菜单（`devices[]`）里还没传过认不出的用量的别的设备（cca 太旧，或者还没同步过）：`[{"id", "name"}]`，
    App 说明这几台的没有算进来；没有为 `[]`，旧版 cca 没有这一项，当作 `[]`。传过、没有这种用量的设备不在这里，也不在 `cost.devices[]` 里。
- `removed[]`（3.9.8 起；以前的 cca 没有，当作 `[]`）：不在账号表里、cca 管过的账号（删掉的、Team 不再分配而移出的）的用量，
  一个启用了的工具一项（照 claude、codex、agy 的先后；最近 12 周里哪台设备都没有请求的工具没有这一项）。cca 管过的（3.9.13 起）：在这台设备的账号表里
  待过（cca 记着，删掉以后也留着，docs/dev/cost.md「cca 管过的账号」）、Team 不再分配而移出账号列表的、Team 给过的；Antigravity 的、第三方 API 账号的（4.0.12 以后）都是（只从 cca 记下的运行、会话认出）。
  不经 cca 直接登录的、记不出邮箱的不算（3.9.8～3.9.12 算了：那时也含它们）。`tool`；`emails`：邮箱（小写、排好序；账号表里这个工具列着的邮箱不算）；
  `accounts`：一共几个账号（3.9.13 起就是 `emails` 的个数，4.0.12 以后另加第三方 API 账号：它们没有邮箱，不在 `emails` 里；3.9.8～3.9.12 另加记不出邮箱的身份，一个身份算一个；这台设备的身份和别的设备传来的
  同一个邮箱算一个）；`cost`：和账号的 `cost` 一样的样子（`weeks[]` 按日历周切，`devices[]` 是用过它们的设备，
  这台设备用过时在最前）。有这台设备上的；3.9.11 起还有以前经 Team 同步过（cca 接入过：这台设备记着它的同步状态）、现在不在账号表里的账号
  在别的设备上的那几份：这台设备照样从服务器取别的设备传的、自己的不再传，最近 14 周哪台设备都没有传过的不再取；关掉了设备统计时没有
  （3.9.8～3.9.10 的 cca 只有这台设备的，`devices[]` 只有它）。4.0.25 起还有 Team 里别的设备上有、这台设备的账号表里没有的第三方 API 账号（经这台设备加入的
  第一个 Team 照各台设备传的清单取来的，名字一样的算同一个；不在 `emails` 里，算在 `accounts` 里）。算进了顶层、`me`（其中这台设备的那一份）、`devices[]` 里用过它们的那几台和
  `by_tool` 里这个工具的。App 在这个工具那一组最后列一行「不在列表里的账号」（名字下面是邮箱），看一台设备时那台用过它们才列（金额是那台的）；
  不认识的工具、没有 `cost` 的那一项不要。

`cost_sessions`（顶层，2026-12-01 起；Mac App 侧栏「折合金额」下面的「会话与评审」，4.1.0 及以前叫「会话用量」）：这台设备近 30 天的会话各花了多少，最后一条回复新的在前，
每种工具最多 100 个（以前的 cca 是几种工具一共 100 个），各工具的放在一起（只有启用了的工具的；App 按工具分组）。只在这台设备上统计（`cost/session-usage.json`），不经 Team 同步：别的设备上的会话不在这里。
`cost_total` 是 null 时它也是 null（旧版 cca 没有这个字段，同样当作 null：App 不显示这一块）；还没统计过、近 30 天没有会话时是 `[]`。

```json
"cost_sessions": [
  {"tool": "claude", "id": "5f3c2a10-8d4e-4b7a-9c1e-2a6f0b3d7e91", "topic": "给登录页加上短信验证码", "cwd": "/Users/alice/work/app",
   "first_epoch": 1794031200, "last_epoch": 1794041000, "usd": 12.4321, "gap_usd": 0.0, "requests": 186, "unpriced_requests": 0,
   "tokens": {"input": 41230, "output": 98211, "cache_read": 8233190, "cache_write": 412003}, "cache_hit": 0.9474,
   "accounts": [{"account": "工作(alice@example.com)", "email": "alice@example.com", "usd": 12.4321, "requests": 186}],
   "models": [{"model": "claude-opus-5-5", "usd": 12.1, "requests": 160, "unpriced_requests": 0},
              {"model": "claude-sonnet-5-7", "usd": 0.3321, "requests": 26, "unpriced_requests": 0, "priced_as": "claude-sonnet-5-6"}],
   "reviewed": {"count": 9, "found": 2, "last": "ok", "at_epoch": 1794041700},
   "resume": {"account": "工作(alice@example.com)", "why": null, "was": null, "running": false}},
  {"tool": "codex", "id": "019a7c3e-2222-7000-8000-000000000007", "topic": null, "cwd": "/Users/alice/work/app", …,
   "review_of": {"session": "5f3c2a10-8d4e-4b7a-9c1e-2a6f0b3d7e91", "tool": "claude", "topic": "给登录页加上短信验证码"}, "resume": null}
]
```

- `id`：会话的 id。Claude Code 是主会话记录的文件名（子代理、workflow 的代理的回复算进它们所在的会话），Codex 是会话记录里第一个 `session_meta` 的 `session_id`（子代理的记录里是主对话的，算进主对话；没有这一项的是 `id`）
  （续接、分叉出来的会话里复制来的历史不重复算），Antigravity 是会话库的 id。同一个 `tool` 里不重复。
- `topic`（新加的，总在）：内容简介，最多 80 个字：工具自己给会话起的标题（用户改过名字的是那个名字），没有标题时 Claude Code 是用户最后说的一句、Codex 和 Antigravity 是第一句；找不到的为 null。
  统计时现查，会话记录删掉了还留着最后一次查到的。App 拿它当这一行的标题，账号写在小字里；旧版 cca 没有这一项：照旧先写账号。
- `reviewed`（新加的）：并行评审（docs/dev/review.md）评过的会话才有：评过几次（`count`）、几次有确凿的问题（`found`）、最后一次的结果（`last`，取值同 `reviews` 的 `result`）和时间。
  4.1.6 以前只有 Claude Code 的会话有，4.1.6 起 Codex、Antigravity 的会话也可能有（`config.reviewers`）。
- `review_of`（新加的）：这个会话是评审自己的对话才有：评的是哪个会话（`session`）、那是哪种工具的（`tool`，4.1.6 起；没有这一项的是 `claude`）、它的内容简介（可以是 null）。
  评审是另一种工具的（4.1.6 以前只有 Codex、Antigravity 评 Claude Code 的会话）。同一个会话不会两样都有（评过的就不再标评的是谁）。这时 `topic` 是 null，
  `cwd` 写的是被评审的那个会话的（评审自己的那个目录是用完就删的副本）。App 的标题写「评审：<那个会话的内容简介>」，到导图里找那一项要工具和会话的 id 都对上。
- `cwd`：工作目录（Claude Code 是这个会话第一条算进来的回复里的，Codex 是 `session_meta` 的）；Antigravity 的会话库里没有、会话记录里没写的为 null。
- `resume`（新加的，hello 有 `resume`）：续接它（6 的 `cca resume`）时用哪个账号。null 是续接不了：会话记录已经没了、Codex 里归档了，或者是评审自己的对话。
  `account` 是最后用它的那个账号（这种工具的账号表里的键）；null 是要先选一个，`why` 说为什么：`gone`（不在账号列表里了）、`dropped`（Team 不再分配，还没定删除还是保留：
  账号的 `team_dropped`）、`unknown`（认不出是谁的），`was` 是原来的账号怎么叫（邮箱；只有评审的记录认得出时是那时的名字；不知道的为 null）。`account` 不是 null 时 `why`、`was` 都是 null。
  `running` 是现在开着：先不能续接（两边会往同一份记录里写）；状态栏关着的会话认不出来，是 false。
- `first_epoch`、`last_epoch`：算进来的第一条、最后一条回复的时间（整秒）。`usd`、`requests`、`unpriced_requests`、`tokens`、`cache_hit` 的意思和账号的
  `summary` 一样，只算这个会话的：补缺口补上的金额、token 也在里面（docs/dev/cost.md「补缺口」），`gap_usd` 是其中补的多少（补的不加请求数）；
  `cache_hit` 没有输入时为 null。
- `accounts[]`：这个会话用过的账号（会话里可以换账号），金额多的在前，各项加起来是这个会话的：`account` 是账号表里的键（不是这个工具在 cca 里的账号
  时为 null；第三方 API 账号 4.0.12 以后也有），`email` 是会话记录里写的账号（认不出是谁的为 null，`account` 也是 null；第三方 API 账号的为 null）。
- `models[]`：金额多的前 3 个模型，一项的意思同账号的 `models[]`（`priced_as`：价格表里还没有、按同系列的标价估算的新模型）。
- App 的「会话与评审」页「用量」那一半照它按工具分组列这台 Mac 上的会话：请求都用的没有公开价格的模型（`usd` 是 0、`unpriced_requests` 等于 `requests`）时金额写「没有公开价格」，
  `models[]` 里有带 `priced_as` 的时金额前面加「≈」；`account` 是 null 的写「无法识别账号」（有 `email` 时写邮箱）。
  手机上的是配对的电脑从这里挑了放上去的（docs/dev/remote.md「手机上的账号」的 `cost.sessions`）。

`cost_sessions_by_usd`（顶层，2026-12-03 起；同一页的「按金额」）：同样是这台设备近 30 天的会话，挑的是每种工具金额最多的 100 个，
金额多的在前（按没四舍五入的金额比，一样多时最后一条回复新的在前），各工具的放在一起。一项和 `cost_sessions` 的一模一样（同一个会话两份里都有时内容相同）。
两份从同一批会话里挑：一种工具近 30 天不到 100 个会话时两份是同样那几个、只是先后不同；多的时候各挑各的，按时间排不进前 100 个的贵的会话在这里。
`cost_sessions` 是 null 时它也是 null；旧版 cca 没有这个字段：App 不给「按金额」，照 `cost_sessions` 列。

- App 页头上「按时间」「按金额」两个切换（记在 App 的设置里，默认按时间）：按金额时照它分组，每组里的先后就是它的先后。
  手机上按金额看的是配对的电脑从这里挑了放上去的（docs/dev/remote.md「手机上的账号」的 `cost.sessions_by_usd`）。

`reviews`（顶层，新加的）：并行评审（docs/dev/review.md）评过的会话（4.1.6 起三种工具的都有，以前只有 Claude Code 的）、各自请过谁、评的结果。总是数组（没评过是空的），折合金额关着也有；最近 30 天的，最后评审的在前，最多 50 个。
只有时间、结果、几条，没有对话和意见的内容；只在这台设备上，不同步。

```json
"reviews": [
  {"tool": "claude", "session": "5f3c2a10-8d4e-4b7a-9c1e-2a6f0b3d7e91", "topic": "给登录页加上短信验证码", "cwd": "/Users/alice/work/app",
   "account": "工作(alice@example.com)", "name": "工作", "at_epoch": 1794041700,
   "by": [{"tool": "codex", "account": "备用(bob@example.com)", "name": "备用", "session": "019a7c3e-2222-7000-8000-000000000007",
           "model": "gpt-6.3-astra", "effort": "xhigh", "fast": true, "count": 9, "found": 2,
           "rounds": [{"at_epoch": 1794032580, "secs": 132, "result": "found", "confirmed": 2, "suspects": 1},
                      {"at_epoch": 1794041700, "secs": 64, "result": "ok", "confirmed": 0, "suspects": 0}]}],
   "resume": {"account": "工作(alice@example.com)", "why": null, "was": null, "running": false}}
]
```

- `tool`（4.1.6 起）是被评审的会话是哪种工具的（`claude`、`codex`、`agy`；没有这一项的旧记录是 `claude`）。`session` 是那个会话的 id（`cost_sessions` 里同一个 `tool` 的 `id`；不同工具的 id 可能一样：
  App 拿工具和 id 一起认）；`topic`、`cwd` 可以是 null。`account` 是会话用的账号在那种工具的账号表里的键，不在账号表里了是 null，`name` 是那时的名字。
- `resume`（新加的）同 `cost_sessions` 的，同一个会话两处说的一样；折合金额关着时这里照样有。
- `by[]` 是请过的评审，先请的在前，最多最后的 6 个：评审的一个对话一项（换了账号、对话太长时另起一个，各是一项）。`tool` 是另外两种工具里的一种（被评的是 Claude Code 的会话时是 `codex` 或 `agy`），`account`、`name` 同上（那个工具的账号表）；`session` 是它自己的
  会话 id（`cost_sessions` 里带 `review_of` 的那一行；没开成对话的为 null）；`model`、`effort`、`fast` 是实际用的（前两个不知道时为 null）；`count` 一共评了几次、`found` 几次有确凿的问题。
- `rounds[]` 是最后的几次，先评的在前，最多 20 次：`result` 是 `ok`（没问题）、`found`（有确凿的问题）、`suspect`（没有确凿的，只有待核实的）、`failed`（没评成；不认识的取值照没评成画）；
  `confirmed`、`suspects` 是确凿的、待核实的各几条；`secs` 是用了多少秒。
- App 的「会话与评审」页页头上「用量」「评审导图」两个切换（记在 App 的设置里，默认用量）：导图照它画，左边是会话（第二行先写是哪个程序：「Codex · 账号 · 目录」）、右边连着请过的评审，圆点是每次的结果。
  导图顶上是「并行评审怎么用」（几句说明，点标题展开、收起：记在 App 的设置里，没点过的还没有评过的会话时展开着）。旧版 cca 没有这个字段：App 不给这个切换。
  手机上的是配对的电脑从这里挑了放上去的（docs/dev/remote.md「手机上的账号」的 `reviews`）。

`safeguard`（顶层和 `tools[].accounts[]` 里各一个，新加的，hello 有 `safeguard`；`cca risk safeguard --json` 给的也是它）：Claude 的 safeguards 拦下来的次数，和按次数退避的提醒（docs/dev/risk.md「SafeGuard」）。只有 Claude 的账号（第三方 API 账号也算）
有，ChatGPT、Gemini 的账号是 `null`；数字和提醒都由 cca 算好，App 不重算：

```json
"safeguard": {
  "today": 2, "week": 3, "month": 5, "total": 12, "last_epoch": 1794041700.46,
  "kinds": [{"code": "cyber", "text": "网络安全", "count": 9}, {"code": "", "text": "没写类别", "count": 1}],
  "level": 2, "pause": {"minutes": 30, "until_epoch": 1794043500.46}, "next_minutes": 60, "alert_epoch": 1794041700.46
}
```

- 账号的：`today`、`week`、`month`、`total` 是今天、这一周（周一起）、这个月（这台 Mac 的时区）、数得到的全部各几次，这台设备的和别的设备经 Team 的服务器同步来的合在一起，同一次只算一次；`last_epoch` 是最近一次，没触发过是 `null`。
  没触发过的也有这一项，都是 0。
- `kinds` 按类别各几次，多的在前：`code` 是官方的类别（`cyber`、`bio`……，还会有新的；空的是没写类别，在最后），`text` 是给人看的说法（不认得的类别就是 `code`）。很早的只留着次数，不在这里，加起来可以比 `total` 少。
- 退避：第一次触发建议停 15 分钟，每多一次翻一倍，最多 24 小时；安静满一天降一级。`level` 是现在第几级（0 是没有触发过，或者安静了好几天）；`pause` 是现在建议停到什么时候（`until_epoch`）、停多久（`minutes`），过了的、关着提醒的（顶层的 `warn`）是 `null`；
  `next_minutes` 是再触发一次建议停多久。App 只比时间，不重算。
- `alert_epoch`：最近一次该弹通知的那一次触发（第 1、2、4、8 级才弹，免得一次一条），没有是 `null`。App 记着弹过的：它比记着的新、`pause` 还没过才弹一条。只是提醒：不拦、不问，也不建议换个账号接着发。
- 顶层的：`{"on": true, "warn": true, "since_epoch": 1790000000.0, "day_ends_epoch": …, "week_ends_epoch": …, "month_ends_epoch": …, "unattributed": {"today": 0, "week": 0, "month": 1, "total": 1}}`。`on`：数着没有（折合金额关着时会话记录没人读，数不了：
  以前数到的照样给）；`warn`：提不提醒（`config.risk.safeguard`）；`since_epoch`：从什么时候起的会话记录都看过，还没统计过是 `null`；三个 `…_ends_epoch`：今天、这一周、这个月到什么时候，过了的 App 当成 0 次（没有别的变化时不会重读状态）；
  `unattributed`：认不出是哪个账号的几次。
- 只数 Claude Code 写进会话记录里的（包括 Claude App 里的 Claude Code、子代理），网页、Claude App 里的对话看不到。

`actual_models`（`tools[].accounts[]` 里和顶层各一个，新加的，工具的 `features.actual_models` 为 true 才有：现在只有 Antigravity；`cca agy cost actual --json` 给的也是它）：近 30 天每次请求选的模型，
和服务器报的、实际回答的模型是否一致（docs/dev/cost.md「实际模型」）。读的是 Antigravity 自己的会话库（每次请求既记着界面上选的模型，也记着服务器报的模型名），跟着折合金额一起统计：
折合金额关着（`cost_total` 是 null）时没有；只在这台设备上，不经 Team 同步。结论由 cca 判，App 只照着说、上色：

```json
"actual_models": {
  "days": 30, "requests": 1840, "differs": 37,
  "rows": [
    {"source": "cli", "asked": "Gemini Carbon (High)", "actual": "gemini-4-carbon-ultra-b", "verdict": "variant", "requests": 37,
     "first_epoch": 1798088400, "last_epoch": 1798174800},
    {"source": "cli", "asked": null, "actual": "gemini-4-carbon", "verdict": "same", "requests": 1803,
     "first_epoch": 1795600800, "last_epoch": 1798182000}
  ],
  "more": 0
}
```

- 账号的：这个账号经 cca 启动的 agy 会话里的请求（是哪个账号的照折合金额认）。`requests` 一共几次请求，`differs` 其中几次不是照着选的模型答的（`variant`、`other` 都算）；近 30 天没有请求、
  第三方 API 账号、别的工具的账号是 `null`，旧版 cca 没有这一项。
- `rows` 一行一种：`source` 请求是从哪来的（`cli`：agy 命令行；`app`：Antigravity App）；`asked` 选的模型（会话库里记的界面上的名字，像 `Gemini Carbon (High)`）；`actual` 服务器报的模型名；
  `verdict`：`same`（就是选的模型）、`variant`（选的模型的变体：名字比选的多出几段，像 `gemini-4-carbon-ultra-b`，多半是灰度、试验中的版本）、`other`（不是选的模型：别的系列、别的版本、别的思考的档）；
  还会有新的，App 不认得的当 `other`。`requests` 几次；`first_epoch`、`last_epoch` 头一次、最近一次所在的小时。`same` 的那几行不分选的是哪种写法、哪一档：`asked` 是 `null`，`actual` 去掉了思考的档。
  先后：`other`、`variant`（最近的在前）、`same`（次数多的在前），最多 12 行，`more` 是没列出的还有几种。
- 顶层的：`{"days": 30, "unattributed": {…}}`。`unattributed` 是无法识别账号的那一份（和账号的一样，没有是 `null`）：Antigravity App 里的请求、不经 cca 直接运行 agy 的请求
  （各 Gemini 账号共用同一份会话库，cca 只记下了它启动的 agy 会话是哪个账号的）。折合金额用不了、没启用 Antigravity 时整个是 `null`，旧版 cca 没有这一项。
- 只比对服务器报的模型名，不看回答的内容：名称一致不代表没有「降智」（那个是 3.6 的模型检测）。Claude Code、Codex 的会话记录里每次请求只有一个模型名，比对不出（docs/dev/parity.md）。
- App：Gemini 账号的账号页上「实际模型」一节（在「模型检测」下面）：账号自己的那一份，下面是无法识别账号的（各 Gemini 账号的页上是同一份）；两份都没有时没有这一节。
  手机上的是配对的电脑放上去的（docs/dev/remote.md「手机上的账号」的 `act`）。

`cemetery`（顶层，新加的，hello 有 `cemetery`；`cca risk cemetery --json` 给的也是它）：Claude 账号用了多久、哪些被封了（docs/dev/risk.md「Claude 墓碑」）。只算 Claude 的官方账号（第三方 API 账号、ChatGPT、Gemini 的都不算），
数字都由 cca 算好，App 不重算：

```json
{
  "total_accounts": 10, "active_accounts": 5, "banned_accounts": 3, "retired_accounts": 2, "unknown_accounts": 1,
  "early_accounts": 1, "early_pct": 50.0,
  "survival_48h_pct": 83.3, "survival_7d_pct": 83.3, "survival_14d_pct": 83.3, "survival_30d_pct": 41.7,
  "curve": [{"secs": 86400, "pct": 83.3}, {"secs": 2160000, "pct": 41.7}],
  "median_lifespan_secs": 1123200, "shortest_lifespan_secs": 86400, "longest_lifespan_secs": 2160000,
  "banned_usd": 3923.1, "banned_average_usd": 1961.55, "banned_requests": 18940,
  "by_plan": [
    {"id": "ultra", "label": "Ultra", "total_accounts": 2, "active_accounts": 1, "banned_accounts": 1, "retired_accounts": 0,
     "unknown_accounts": 0, "early_accounts": 1, "early_pct": 100.0, "survival_48h_pct": 50.0, "survival_7d_pct": 50.0,
     "survival_14d_pct": 50.0, "survival_30d_pct": 50.0, "curve": [{"secs": 86400, "pct": 50.0}],
     "median_lifespan_secs": 86400, "shortest_lifespan_secs": 86400, "longest_lifespan_secs": 86400,
     "banned_usd": 642.8, "banned_average_usd": 642.8, "banned_requests": 3120}
  ],
  "by_source": [],
  "buckets": [
    {"id": "under_48h", "label": "48 小时内", "banned": 1, "active": 1},
    {"id": "d2_7", "label": "2～7 天", "banned": 0, "active": 0}
  ],
  "active": [
    {"key": "工作(bob@example.com)", "name": "工作", "email": "bob@example.com", "plan": "Ultra", "plan_tier": "premium",
     "plan_marked": false, "plan_group": "ultra", "source": "own", "node": "US-B", "born_epoch": 1790042000, "age_secs": 4000000, "under_48h": false, "usd": 1385.36, "requests": 6304}
  ],
  "tombs": [
    {"id": "hank-example-com-0a1b2c", "key": null, "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "tombstone_id": "deadbeef12345678",
     "status": "banned", "reason": "官方返回 OAuthAccountOnHoldError（账号被冻结）",
     "name": "主力二号", "email": "hank@example.com", "plan": "Ultra", "plan_tier": "premium",
     "plan_marked": true, "plan_group": "ultra", "source": "bought", "nodes": ["US-Burn"], "team_markable": false,
     "born_epoch": 1793912400, "end_epoch": 1793998800, "lifespan_secs": 86400, "under_48h": true,
     "usd": 642.8, "requests": 3120, "protected": true}
  ],
  "retired": [],
  "teams": [{"id": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "name": "书房组"}]
}
```

- 一个账号只在一个列表里：`active` 在账号表里、没有封号记录的；`tombs` 有封号记录的（在不在账号表里都算）；`retired` cca 管过、不在账号表里了、没有封号记录的，**不算封号**。
  `*_accounts` 是各列表的长度，`total_accounts` 是三个加起来。
- `tombs`、`retired` 每一项一个样子。`status`：`banned`（标记过已封号：`cca risk banned`）| `parked`（移出了账号表，登录信息还留着）| `removed`（从账号表删掉了；这两种能补标记：`cca risk banned <email>`）；`reason`：为什么，一句话，没有是空的；
  `id`：这一项的编号（界面认行用）；`key`：还在账号表里的是它的键，不然是 `null`；`team`：不在账号表里、哪个 Team 给过它（编号），不是 Team 给的、不知道的是 `null`；
  `team_markable`（新加的）：cca 说不准它是哪个 Team 给的，能由人选（下面的标记），选过的也是 `true`；封号记录、套餐和来源只传给 `team` 那个 Team 的设备，`team` 是 `null`、不在 `teams` 里的只留在这台设备上；
  `tombstone_id`：封号记录的编号，在这台设备上标记的才有（只有它在这里能用 `cca risk unban` 撤销），别的是 `null`；`protected`：标记封号还不到 30 天，别的账号不能用它用过的出口
  （移出、删除以后才补标记的一直是 `false`：只算进「Claude 墓碑」的统计，不影响别的账号，也不在顶层 `risk` 的封号记录里）。
  别的设备标记、这台设备没有过的账号，只有封号记录里遮过的名字，`email` 是空的。
- 用了多久：从第一次用它（有请求的第一个小时，各台设备的一起看）算起，在用的算到现在（`age_secs`），移出、删除的算到最后一次用它，封了的算到标记以前最后一次还能用的时候（`end_epoch`）。没有使用记录的说不出来：
  `born_epoch`、`age_secs` / `lifespan_secs` 是 `null`（`end_epoch` 封了的是标记的时间，别的也是 `null`），App 写「没有使用记录」，不写成 0。
- `unknown_accounts`：封了的里说不出用了多久的几个，下面几项都没算它们。`early_accounts` / `early_pct`：48 小时内被封的几个、占封了的百分之几。`median_` / `shortest_` / `longest_lifespan_secs`：封了的用了多久。没有封了的、都说不出用了多久时是 `null`（`early_accounts` 是 0）。
  `buckets`：按用了多久分五段（`under_48h`、`d2_7`、`d7_14`、`d14_30`、`over_30d`），各有几个封了的、在用的。
- `survival_*_pct`：用满 48 小时、7 天、14 天、30 天还没被封的占百分之几（Kaplan–Meier 估计）：在用的、移出删除的只算它们已经用过的那些天。没有账号用过那么久时是 `null`。
  `curve`（新加的）：整条曲线，每次有账号被封以后还剩百分之几：`secs` 是用了多久，从小到大；第一级以前是 100%，一个都没封的是空的。
- `by_plan`、`by_source`（新加的，上面的例子没写全）：按套餐、按来源各分几组，每组除了编号 `id`、叫法 `label`，另有和顶层一样的那几项（`total_accounts` 到 `banned_requests`，带 `curve`）。
  `by_plan` 一直有 `pro`、`max`、`ultra`，有别的套餐的账号时另有 `other`（「其他套餐」）；`by_source` 一直有 `own`（「自养」）、`bought`（「外采」）；看不出是什么套餐、没标过来源的账号放在最后的 `unknown`（「没标记」），没有这样的账号就没有这一组。
  三个列表里每一项的 `plan_group`、`source` 是它在哪一组（同上面的 `id`）；`plan_marked`：`plan` 是人标的（在用的照官方的账号信息，看不出来的才照标记）。
- 标记（`cca risk mark <账号|编号> [plan pro|max|ultra|default] [source own|bought|default] [team <Team 的编号>|default]`，`default` 清掉）：账号写 `key` 或 `email`，两样都没有的（别的设备标记封号的、这台设备没有过的账号）写 `tombs` 那一项的 `id`。来源哪个列表里的都能标；套餐：
  在用的、`plan_marked` 是 `false` 又看得出套餐的不能标（`unsupported`）；`team`（新加的）：`team_markable` 是 `true` 的才能选（别的 `unsupported`），选 `teams` 里的一个（没有这个 Team 是 `team_no_team`），以后这个账号的封号记录、套餐和来源同步给它的设备，
  清掉、改成另一个的，原来那个 Team 的设备下次同步时去掉以前收到的封号记录。
- `teams`（新加的）：这台设备现在和哪几个 Team 的设备同步着，编号和名字，照加入的先后；一个都没有是空的（那时没有 `team_markable`）。
- `usd` / `requests`、`banned_*`：折合金额（美元）和请求数，最多算 14 周的；`banned_average_usd` 只在有用量记录的那几个里平均，一个都没有是 `null`。折合金额关着（config.json 里写了 `"cost": false`）时这几项都是 `null`。

`can_why` 各项可能的值：`app`：`api_account` | `app_missing` | `tool_missing`（ChatGPT App 打开前要用 codex 命令检查设置）| `unsupported`（4.0.21 及以前的 cca 给的 Antigravity）；
`web`：`api_account` | `no_chrome`；`usage`：`api_account` | `tool_missing` | `not_logged_in` | `unsupported`（3.6.10 及以前的 cca 给的 Antigravity，登没登录都是它）；`cli`：`tool_missing`；`fingerprint`：`team_admin`（4.0.25 起：Team 给的账号，这台设备是那个 Team 的成员；装没装工具看 `cli`）；`check` 总是可用。

### 2.3 `cca _gui live`（只读，要联网：连路由器或本机内置代理的内核）

按 `route_pref` 选看哪一边（环境变量 `CCA_ROUTE=router|local` 可以指定看另一边）：

```json
{
  "version": 1, "kind": "live", "generated_at": 1794042010.0,
  "route": "router", "route_pref": "auto", "at_home": true, "proxy_host": "192.0.2.10",
  "router": {"configured": true, "host": "192.0.2.10", "reachable": true, "backend": "OpenClash",
             "running": true, "hook": true, "cron": true, "error": null},
  "local": {"configured": true, "client": "builtin", "name": "内置代理", "running": null, "error": null},
  "slots": [
    {"slot": 1, "group": "CCA-1", "port": 7901, "tool": "claude", "key": "alice@example.com",
     "expected": "US-A", "selected": "US-A", "in_kernel": true, "listening": true, "reachable": true, "state": "ok"}
  ],
  "summary": {"ok": 1, "drift": 0, "closed": 0, "unknown": 0, "empty": 7}
}
```

- `route`：`router` | `local` | `none`（哪边都没配置）。`at_home`：算不算在家（连得上路由器（1 秒探测），而且不是只经 VPN、ZeroTier
  这类虚拟网卡连得到）；`router.reachable` 是经哪块网卡都算的连得上（只经虚拟网卡连得到时 `at_home` 是 false、它是 true）。`proxy_host`：账号端口现在在哪台机器上
  （看路由器时是路由器的地址，看本机时是 `127.0.0.1`，`none` 时为 null），App 显示「地址:端口」用它。
- `router.error` / `local.error`：`null` 或 `{"code": "unreachable" | "status_failed" | "not_configured" | "not_running", "message": "…"}`。
  `router.backend`：`OpenClash` | `ShellCrash` | null。`local.running`：本机内置代理的内核的控制接口能不能连上
  （没看这一边时为 null）。
- 槽位：`expected` 是应该选中的节点（这台 Mac 的账号表算出来的；看本机时是本机的叫法），`selected` 是内核里现在选中的（拿不到为 null），
  `in_kernel`：内核里有没有这个组，`listening`：路由器 / 本机上这个端口在不在监听（拿不到为 null），`reachable`：这台 Mac 连不连得上这个端口。
- `state`：`ok` | `drift`（选中的不是应选的，同步路由器能修好）| `closed`（这台 Mac 连不上这个端口）| `unknown`（拿不到选中的节点）| `empty`（空槽位）。
- 慢：路由器那边要几秒。只在窗口可见时查：分流页打开时每 60 秒一次；总览（首页）不定时查，切到它、窗口变得可见时上次的超过 2 分钟才查一次，操作（同步路由器等）之后也查。

### 2.4 `cca _gui mail-list [--tool codex|agy] [--account KEY] [小时]`（只读，要联网：连 Gmail）

账号页的「邮箱」一节（4.11）展开 / 点刷新时按需拉一次（像 `live` 一样联网、慢几秒）。`--account KEY` 时连这个账号解析到的 Gmail（这个账号单独配的，
或默认那个）、只列发给它的登录相关邮件；不写时连默认 Gmail、跨账号列。`--tool codex|agy`（3.8.1 起，要 `hello.mail_code`）列的是这种工具的账号的验证码邮件（OpenAI、Google 发的），
`--account` 也照这种工具的账号表认；不写是 Claude 的。`CCA_RO=1` 下运行，只读 IMAP（不标已读、不改不删），**绝不含登录链接、验证码本身**（只给“样子”）。
默认看最近 24 小时（可写别的，最多 336）。要 `hello.mail`（没有就不调）。

```json
{
  "version": 1, "kind": "mail-list", "generated_at": 1794042020, "hours": 24,
  "account": "工作", "key": "工作(alice@example.com)", "user": "team-login@gmail.com",
  "folders": ["所有邮件", "垃圾邮件"], "truncated": false,
  "rows": [
    {
      "got_epoch": 1794041900, "folder": "所有邮件",
      "subject": "Your secure link to Claude is here",
      "from": ["no-reply-abc123@mail.anthropic.com"], "to": ["alice@example.com"],
      "account": {"key": "工作(alice@example.com)", "name": "工作"},
      "dkim": [{"result": "pass", "domain": "mail.anthropic.com"}],
      "verdict": {"ok": true, "why": null, "why_text": null},
      "link_shape": "https://claude.ai/magic-link（# 后面 67 个字符，不显示）",
      "openable": true, "via": null, "gives": "link",
      "msg": {"folder": "[Gmail]/All Mail", "uid": 12345, "uidvalidity": 678}
    }
  ],
  "error": null
}
```

- `error`：`null`，或 `{"code": …, "message": "…"}`。`code`：`not_configured`（没配置邮箱助手）| `no_password`（钥匙串 / 密钥文件里没有应用专用密码）|
  `route`（连接方式写错了）| `connect`（连 Gmail 出错：网络、代理、证书、认证）。有 `error` 时 `rows` 是空的（`user` 可能已给出）。
- 每封邮件（按收到时间倒序，最多 50 封，`truncated` 为真表示还有更多）：`got_epoch` Gmail 收到的时间；`folder` 给人看的邮件夹名；
  `subject`、`from`、`to` 是邮件头里的（发件人写的，照实显示，不参与判断；`--tool codex|agy` 时 `subject` 里一串 6～8 位的数字换成同样多个 `•`：OpenAI 把验证码写在标题里，cca 3.8.1 起）；`account` 按收件人认出的账号（`{key, name}`，认不出为 null）；
  `dkim` 是 Gmail 写的验证结果（`[{result, domain}]`，不是 Gmail 写的为 null，没有 DKIM 为空数组）。
- `verdict`：cca 的核对结论。`ok` 为真表示是这个账号的真登录邮件（发件的公司——Claude 的是 Anthropic，ChatGPT 的是 OpenAI，Antigravity 的是 Google——发的、Gmail 验过它的签名、收件人对、
  标题像登录邮件；Google 发到辅助邮箱的，签名盖住的正文里还要写着这个账号，不然是 `to`）；
  `why` 是没通过的原因码（`subject` | `from` | `dkim` | `unsigned` | `to` | `nolink` | `nocode`（3.8.1 起：验证码邮件里没找到验证码）| `old` | `dup`），`why_text` 是给人看的那句话（`ok` 时都是 null）。
- `link_shape`：登录链接的“样子”（协议、主机、路径，`#` / `?` 后面只说有多长，**不含链接内容**；验证码是「验证码，6 位数字（不显示）」这样，只说几位）；只有 `verdict.ok` 时才有，否则 null。
- `openable`：能不能在这个账号的浏览器里打开（验证码：能不能复制到剪贴板；`verdict.ok` 且认出了账号）。`msg` 是打开时要回传的不透明句柄（`{folder, uid, uidvalidity}`，
  只有 `openable` 时才有）：交给 `cca mail open KEY --msg 文件夹:uid:uidvalidity`（4.11）。App 只用它当句柄，不解析。「在浏览器打开」另外要这个工具的 `chrome` 为真（2.2）；验证码的「复制验证码」用不着浏览器。
- `via`：这封是怎么通过核对的。`null`（或没有这个字段）= 发件的公司直签（安全）；`"forwarder"` = 经这个账号信任的转发中转认的（这台设备给它登记的；Team 给的账号是 Team 的配置里的，见 2.2 的 `mail.team_forwarders`；不安全，4.11）——
  App 在这类行上标明「经可信中转（不安全）」。`why == "subject"` 的「非登录邮件」App 默认折叠隐藏、给个开关展开。
- `gives`（3.8.1 起）：这封里交出去的是什么，`link`（登录链接）| `code`（验证码），和账号的 `mail.gives`（2.2）一样；旧版 cca 没有这个字段，当作 `link`。

### 2.5 `cca relay`（代理中转）

账号的节点从这里直接连不上时，先连到一个中转，再从中转连到节点；网站看到的出口还是账号的节点。三种连法：Team 给的一个普通节点、Team 给的一个走 Cloudflare 的节点
（可以连优选 IP）、网络直连（不经中转）。分流页的「代理中转」一节照 `config.relay`（2.2）列，改动和测延迟运行这几条（都是无交互命令，App 总是写明 `--team 编号` 和
`--router` 或 `--local`；不写时 cca 照账号现在走的那条路）：

- `cca relay use 节点|direct`：换中转（`direct` 是网络直连）。只切内核里的策略组，不重载、不断开会话；路由器上还没有配进去时要先同步，可能要重载（先问）。
- `cca relay prefer Team`（新加的，有 `prefer` 字段的 cca 才有）：账号的节点在几个 Team 里都要经中转连时，优先用哪个 Team 的中转（写它的编号；一个节点只能经一个 Team 的，
  后选的在前，只在别的 Team 里的节点照各自的）。另一边还没选过的也照它。路由器上要重载一次（先问），内置代理直接重新加载配置。不写 Team 时要能提问（4.6 的 `relay.prefer`）。
- `cca relay speedtest 节点`：给走 Cloudflare 的中转测速，换成最快的 5 个优选 IP。在账号走的那条路上测：路由器的就在路由器上跑；约半分钟，最多用 90 MB 流量。
- `cca relay ip 节点 IP…|off`：自己填优选 IP（最多 10 个，先用前面的，不通换下一个），`off` 是不用优选 IP，连中转自己的域名。
- `cca relay test --json`：经每个中转、每个优选 IP 连一次海外，再经现在的中转连一次账号的节点。不改东西，stdout 是下面的文档。

除了测延迟，改好、核实内核在用以后都是 `result` 的 `relay`，`message` 是给人看的那句话：App 原样显示，再读一次 `state`。内置代理的内核没在运行时也是它（「记下了：…起来就照它」）。
换的是节点都经别的 Team 的中转连的那个 Team 时也是它（`message` 说它的节点现在经哪个 Team 的）。
优选 IP 变了、换了优先用哪个 Team 的，路由器要重载一次配置：先要同意 `router_reload` / `router_restart`（4.2），这时已经记下了，`fail` 是 `sync_failed`；带着同意重跑同一条就写进去（`speedtest`
10 分钟内测过的不再测一遍），不同意的下次同步时再问：App 这时不说「没有做任何改动」，说已经记下、路由器下次同步以后生效。内置代理重新加载配置不用问，开着的会话不断。
没成的：连不上路由器 `no_router`；测速没测出来 `relay_speed`（连接被透明代理、TUN 转到了别处，Cloudflare 的地址一个都连不上，它不认中转的域名……），优选 IP 不变；记下了、
内核没跟上 `sync_failed`；没有这个中转、填的不是 IP、没有共用的节点（`prefer`）`error`。

```json
{
  "version": 1, "kind": "relay", "place": "router", "running": true,
  "teams": [
    {"team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "name": "书房组", "use": "SG-CF", "now": "SG-CF",
     "relays": [{"name": "HK-A", "kind": "proxy", "ms": 182},
                {"name": "SG-CF", "kind": "cf", "ips": ["192.0.2.31", "192.0.2.32"], "ips_epoch": 1793782800, "ips_by": "test",
                 "ms": 96, "ips_ms": {"192.0.2.31": 96, "192.0.2.32": null}}],
     "direct_ms": null,
     "nodes": [{"name": "US-B", "ms": 243}, {"name": "US-C", "ms": null}]}
  ]
}
```

- `place`：说的是哪一边（`router` | `local`）；`running`：问得到那一边的内核（没在运行、连不上路由器是 false，这时没有测出来的那几项）。
- `teams[]`：定了中转、这台设备的账号用得着它的 Team 各一项。`use`：这台设备选的，`relays[]` 里的名字或者 `direct`（没选过是第一个中转）；`now`：内核里现在用的，
  问不到是 null。`relays[]`：`kind` 是 `proxy`（普通节点）| `cf`（走 Cloudflare 的，才有 `ips`、能测速）。`ips` 是优选 IP（先用前面的），空的是没有；定过的另有 `ips_epoch`（什么时候）
  和 `ips_by`（`test` 测出来的 | `hand` 自己填的）。`nodes[]`：经这个 Team 的中转连的节点里，这台设备的账号用着的那几个（分流页里的名字）。
- 账号的节点在几个 Team 里都要经中转连时（新加的；一个节点只能经一个 Team 的），共用着节点的那几个 Team 另有：`prefer`（布尔，没有这个键的 Team 没有共用的）：现在优先用的是不是
  它的，`true` 的最多一个；`prefer_open`（`true`，选过了没有这个键）：它的共用节点里有还没选过优先用谁的，现在照默认的先后；`shared[]`：共用的节点里经别的 Team 的中转连的，
  `{name, team}`，`team` 是哪个 Team 的（编号），这些不在 `nodes[]` 里。一个 Team 的 `nodes[]` 是空的、有 `shared[]` 时，换它的中转要等改成优先用它才起作用。
  共用路由器的别的设备的 Team 也算进来（上次同步时看到的）：经它的中转连、这台设备又不在里面时 `team` 是 null，这时可以没有哪个 Team 的 `prefer` 是 `true`。
- 测出来的是毫秒数，连不上是 null，没测没有这个键：`relays[].ms`、`direct_ms`（网络直连）是经它到海外，`ips_ms` 是各个优选 IP（里面没有的是还没配进内核，路由器要重载一次），
  `nodes[].ms` 是账号的节点经现在的中转。
- 路由器上的那一份几台设备共用一份（谁最后改的算谁的，各台的 Team 要的节点合在一起分，同步路由器时合并），内置代理的是这台设备自己的。别的设备换了路由器上的，这台设备的 `config.relay` 到下次同步才是新的。

## 3. 用量、出口检测

### 3.1 `cca [codex] usage [账号…] --json`

不写账号查全部；写了就只查这几个（App 自动刷新时只查到期的账号，带 `CCA_USAGE_JOBS=2`：最多同时查两个，默认 4）。
App 自动刷新时另带 `CCA_USAGE_POLL=App 的进程号`（3.8.0 起）：带着事件文件运行时 cca 在结束时记下这次的结果（`~/.cca/remote/usage-poll.json`，
照 4.3 认：成功了清掉；带着它的要同意、别的失败记下；取消的、要到终端里做的不算；不带它的失败只清掉「没查成」），配对的手机上这台 Mac
的一栏照它说「刷新 X 的用量需要你的同意」「后台刷新 X 的用量失败」，和 App 页顶的一样；这个进程不在了（App 退出了）就不算。

格式和以前一样，文档另加 `"kind": "usage"` 和 `generated_epoch`，每个账号的条目**新增**：

```json
{
  "account": "alice@example.com", "key": "alice@example.com", "email": "alice@example.com", "plan": "Max",
  "source": "cache", "fetched_at": "2026-11-07T08:40:00Z", "fetched_epoch": 1794039600.0, "age_seconds": 2400, "stale": true,
  "error": "出口端口 7901 不通", "error_code": "port", "error_detail": "7901",
  "five_hour": {"utilization": 13.0, "resets_at": "2026-11-07T10:13:30.123456+00:00", "resets_epoch": 1794045210.12, "reset": false},
  "seven_day": {"utilization": 41.0, "resets_at": "2026-11-10T00:00:00+00:00", "resets_epoch": 1794297600.0, "reset": false},
  "seven_day_opus": null,
  "seven_day_sonnet": {"utilization": 60.0, "resets_at": "…", "resets_epoch": 1794297600.0, "reset": false},
  "seven_day_oauth_apps": null,
  "model_scoped": [{"name": "Sonnet", "utilization": 60.0, "resets_at": "…", "resets_epoch": 1794297600.0, "reset": false}],
  "extra_usage": null,
  "use_first": {"left_percent": 59, "from_epoch": 1794211200.0, "until_epoch": 1794297600.0},
  "outdated_login_plan": "Pro"
}
```

- `source`：`live`（这次查到的）| `cache`（没查到，用上次的，或者 Team 里别的设备查到的）| `none`（没有数据）。
- `by`（新加的，旧版 cca 没有）：这份数据是 Team 里别的设备查到、同步过来的，这是那台设备的名字（给人看的，照写），`fetched_epoch` 是在那台设备上查到的时间（换成了这台设备的钟）；
  这台设备自己查到的没有这个字段。有它时 `source` 总是 `cache`。App 写「3 分钟前在 mini 上查询」；登录着的账号自己没查到（`error_code` 有值）时也可能带着它：
  数字是别的设备的，错是这台设备的，两样都说。
- `error_code`（`error` 是给人看的文字）：`login` | `mismatch` | `noclient` | `route` | `port` | `region` | `trace` | `unsupported` | `timeout` | `nolimits` | `auth` | `error`，没出错为 null。
  `noclient`（新加的）：没装这个工具的命令，但 Team 里别的设备查到过（一份都没有时照旧整条命令失败，`fail` 的 `tool_missing`）。
  `auth`：登录凭证失效了（Codex 说 token 刷新不了、服务器回 401；改过密码、在别处退出过都会这样），本地的登录信息还在，所以 `_gui state` 的 `login` 还是 `logged_in`，要重新登录（`cca [codex] login 账号`）。
  Claude 登录失效时 Claude Code 只回“没有用量”，分不清原因，是 `nolimits`。
- `stale`：数据超过 10 分钟（Antigravity 是 30 分钟：查一次要经账号的出口起 agy、十几秒，App 查得比别的工具慢）。`reset`：这个窗口的重置时间已经过了（显示“已重置”，不要显示旧的百分比）。
- 窗口：Claude 有 `five_hour`、`seven_day`、`seven_day_opus`、`seven_day_sonnet`、`seven_day_oauth_apps`；Codex 只有 `five_hour`、`seven_day`，
  另有 `credits`（`{"hasCredits": true, "unlimited": false, "balance": "12.5"}`）和 `reset_credits`（`{"availableCount": 2, "next_expires_epoch": …, …}`）。
- Antigravity（`cca agy usage --json`，文档带 `"tool": "agy"`）没有固定的几个窗口：条目里没有 `five_hour`、`seven_day` 这些字段，额度在
  `quota_groups`（没有数据时为 null）：agy 自己查到的几组额度（`agy usage`，1.5.22 起有；以前是打印模式的 `/usage`，回的一样），`[{"name", "description", "buckets": [...]}]`，每个额度
  agy 给的几项原样：`id`、`name`、`description`、`window`（agy 的叫法，比如 `5h`、`weekly`）、`slot`（cca 认出的窗口：`five_hour` | `seven_day`，
  认不出为 null；App 照它摆、叫法和别的工具一样，不认 agy 的叫法；3.6.10 及以前的 cca 没有这一项）、`disabled`（停用了，不显示百分比）、
  `remaining_fraction`、`remaining_amount`（没有百分比时可能有：还剩几次）；cca 另加和用量窗口一样的四项：`utilization`（用了百分之几，
  `100 × (1 − remaining_fraction)`，两位小数；没有百分比为 null）、`resets_at`（agy 给的 UTC 时间，原样）、`resets_epoch`（认不出为 null）、
  `reset`。agy 没给的几项为 null。`quota_description` 是 agy 对这些额度的说明（没有为 null）。agy 账号的 `error_code` 另有这几种意思：
  `auth`（agy 要重新登录：它说要登录，或者打出了登录网址、cca 马上停掉它；刷新登录时网络出错的不算，是 `error`）、`unsupported`（还没有 `agy usage` 的旧版 agy，`agy update` 升级后再试；`error_detail` 是装的版本或者 agy 的原话）、
  `error`（`error_detail` 是 agy 的原话，或者 cca 说的「刷新登录时网络出错（登录不一定失效）：原因」）。`_gui state` 里 agy 账号的 `usage` 是缓存里的这些（3.6.10 及以前的 cca 一直是 null）。
  App 怎么显示：账号页一组一块，每组照 Claude 的样子画 5 小时、本周；侧栏、菜单栏面板、总览卡片的小条写各组里同一个窗口用得最多的那个；
  算不算额度用完（总览、账号页那句话、菜单栏图标的标记）看用得最少的那个：一组一般是一类模型，一组用完了别的组的模型照样能用。
  App 里不放 agy 给的英文：组名的 `… models` 写成“… 模型”、` and ` 写成顿号（`QuotaGroup.displayName`），组和额度的 `description`、
  `quota_description` 不显示，认不出窗口的额度叫“其他额度”（不用 agy 给的 `name`）。
  旧版 cca 没有 `quota_groups`、`quota_description`（`cca agy usage` 只回 `unsupported`）。
- 没有 5 小时限制的账号（Claude 的 Ultra 这类套餐，ChatGPT 的 Pro 500）：查到了用量（`source` 不是 `none`）、`seven_day` 有而 `five_hour` 是 null（接口没给 5 小时的窗口）。
  App 这时不画 5 小时那一行（侧栏、菜单栏面板、总览卡片、账号页）；没查到用量时照常画成“—”。5 小时的窗口还没开始计时（0%、没有重置时间）不算，照常画。
- `model_scoped[]`：按模型的每周额度（Claude 的 Fable；Codex 另外计的额度）。Claude 的条目在 cca 认得出时**另有**它和本周总额度的关系：
  `allowance_percent_of_weekly`（最多能用本周总额度的百分之几，例如 50）、`used_percent_of_weekly`（已经用掉本周总额度的百分之几）；认不出时
  没有这两个字段。`utilization` 是这个模型自己那份额度用了多少。
  用量取的是 Claude Code 自己那份更新的缓存时（它没有这一项），cca 照上次查到的有哪几个模型从缓存的 `limits` 里补上（取不到照搬上次的）：
  查用量的那几秒里条目不会少几行，App 不用自己留着旧的。
- `reset_credits`（Codex，还能重置几次额度，codex 原样给的）：`availableCount` 次数；`credits[]` 每一次的明细（可能比次数少，codex 只给了次数时
  没有），`id`、`title`（没有为 null，界面上叫“完整重置”）、`status`（`available` 才能用）、`expiresAt` / `grantedAt`（codex 原样给的）。cca 另加：
  每一次的 `expires_epoch`（Unix 秒，不过期为 null），和还能用的里面最早过期的那次的 `next_expires_epoch`（都不过期、没有明细时为 null；
  App 显示“最早一次几号过期”用它，不自己挑）。重置见 4.5。
- `outdated_login_plan`（只有 Claude 的条目有，Codex 的没有这个字段）：Claude Code 登录时记下的套餐（查用量时它回报的 `subscription_type`）
  和账号现在的套餐（官方资料里的种类：Pro / Max / Team / Enterprise）对不上时，是记下的那个的叫法（`"Pro"`）；对得上、不知道时为 null。
  Claude Code 只在登录时记套餐，之后升级、降级都不改（2.1.322 核实），所以它还按旧套餐显示（启动横幅、`/status` 里写 Claude Pro）、按旧套餐处理；
  额度由服务器按实际的套餐算，不受影响。重新登录（`cca login 账号`）才会更新：cca 经它登录之前把记下的作废，下一次查用量对上了就是 null。
  App 照它说一句、给「重新登录…」，不自己比（`plan` 是账号现在的套餐）。没有这个字段（旧版 cca）当作 null。
- `use_first`（周结算提醒，不提示时为 null）：本周额度（`seven_day`；Antigravity 是各组的本周额度里用得最少的那个，3.6.15 起，以前恒为 null）快重置了、还剩不少，建议先用这个账号，别浪费。`left_percent` 是本周还剩
  百分之几（整数：`100 - 四舍五入后的 utilization`，和显示的百分比一致）；`from_epoch` 是本周重置前 24 小时，`until_epoch` 是本周的重置时间。
  **App 拿当前时间和 `[from_epoch, until_epoch)` 比**（快照可能放了好几分钟），区间外当作没有；规则（24 小时、至少 20%）由 cca 定，App 不重算。
  cca 给 null 的情况：没有重置时间、本周窗口已经 `reset`、剩得不到 20%、这次查询说明账号现在用不了（`error_code` 是 `login` / `mismatch` / `noclient` /
  `route` / `port` / `trace` / `region` / `nolimits` / `auth`；`timeout`、`error`、`unsupported` 不算，照缓存里的数）。登录、线路、出口、纯净度、
  泄露、5 小时的额度用完或快用完时不提示，由 App 按各自的状态挡（`Diagnosis`）。只给图形界面：终端里 cca 不提示。旧版 cca 没有这个字段，当作 null。
- 退出码 1 表示没有一个账号有数据（JSON 照样输出）。查询会经各账号的出口，最慢 2 分钟左右。要查的账号这台设备上一个都查不了时（没登录，或者没装这个工具）不碰出口、
  不同步路由器，只从 Team 拿一次别的设备查到的（最多 5 秒）；有登录着的时两样同时做。
- `_gui state` 里的 `usage` 是同样的条目（`source` 是 `cache` 或 `none`）。
- App 自动刷新（`UsagePolling`）只查登录着的；Team 里别的设备刚查过的等它也到了间隔再查，但自己最多半小时没查就查一次（登录在这台设备上还能不能用，查了才知道），
  上次没查到的只照自己的间隔。

### 3.2 `cca [codex] check [账号…] --json`

不写账号测全部；写了就只测这几个（App 定时检测只测到期的账号）。人看的文字照旧写 stderr，stdout 输出：

```json
{
  "version": 1, "kind": "check", "tool": "claude", "generated_at": 1794042100.0, "route": "router",
  "accounts": [{"key": "alice@example.com", "name": "alice@example.com", "node": "US-A", "port": 7901, "health": { "…3.3…" }}],
  "shared_exit_ips": ["203.0.113.1"]
}
```

`shared_exit_ips`：几个账号共用的出口 IP（不该出现）。`route`：`router` | `local` | null（没有走端口的账号）。

### 3.3 出口检测结果（`health`）

每次启动账号（命令行、桌面 App）和 `cca check` 都会记进账号目录的 `health.json`，`_gui state` 里的 `health` 就是它（加上 `age_seconds`、`stale`、`applies`）：

```json
{
  "version": 1, "checked_at": 1794041000.0, "age_seconds": 1000, "stale": false, "applies": true,
  "source": "launch", "kind": "exit", "route": "router", "node": "US-A", "port": 7901,
  "result": "ok",
  "ip": "203.0.113.1", "country": "US", "org": "Example Networks", "trust": 97, "trust_label": "极度纯净",
  "tags": ["住宅IP"], "restricted_region": null,
  "message": "203.0.113.1 · US · Example Networks · 纯净度 97（极度纯净） · 住宅IP", "why": null, "note": "",
  "leak": {"dns": "ok", "webrtc": "ok", "line": "DNS 未发现地区异常 · WebRTC：STUN 出口一致（浏览器状态未验证）", "dns_message": "", "webrtc_message": ""},
  "timezone": "America/Los_Angeles", "languages": {"browser": "zh-TW", "app": "zh-TW"}
}
```

- `source`：`launch` | `check`。`kind`：`exit`（官方账号：claude.ai / chatgpt.com 看到的出口）| `api`（第三方 API 账号：接口连不连得上）。
- `route`：`router` | `local` | `direct`（直连的第三方 API 账号，不经端口）| null。`port`、`node` 直连时为 null。
- `result`：`ok` | `low_purity`（纯净度低于设定）| `restricted`（出口在这个工具不能用的地区，`restricted_region` 是地区名；3.8.0-beta.3 起照各家自己的名单，以前三种工具都照 Claude 的）| `no_exit`（拿不到出口 IP）|
  `no_score`（检测服务没给评分）| `port_closed` | `api_ok` | `api_unreachable`。
- `why`：`no_exit`、`api_unreachable` 时的原因，一句话、没有句号（`节点的服务器没有回应`），里面没有节点和接口的地址；别的结果、没看出原因是 null，
  旧版 cca 没有这个字段。`message` 里已经带着它；有话要多说时（可能是什么造成的）在 `note` 里。cca 试了两次都没成才算这两种。
- `trust`：0–100，没有评分为 null。`stale`：超过 6 小时。`applies`：测的时候用的节点和账号现在的节点相同（换了节点就是旧结果）。
- `leak`：没测（关掉了泄露检测、出口本身就不对）为 null。`dns`：`ok` | `leak` | `failed` | null；`webrtc`：`ok` | `leak`（STUN 看到中国大陆的地址）| `note`（看到的地址和出口不同，但不是中国大陆的：只作提醒，不算问题）| `failed`（包括看到了别的地址、归属地查不到）| null；
  `*_message` 是发现风险或备注时给人看的说明。`ok` 仅表示宿主探针未发现该项异常，不是浏览器实测结论；空结果、超时及信息不足使用 `failed`。
- `timezone`、`languages`（4.1.0 起）：出口所在地的时区（IANA 的名字，没拿到是 null）；测的时候这个账号的浏览器、桌面 App 排第一的语言（`browser`、`app`，读不到的是 null；
  第三方 API 账号、Linux 上整个是 null）。cca 照它们算账号的 `exit_match`（2.2），App 不自己比。

### 3.4 `cca [codex] devices KEY --json`：账号连着的设备

`can.devices` 为真的账号，账号页看得见时 App 马上运行一次，之后每分钟一次（低优先级；用户 15 分钟没碰电脑时不查），点「刷新」时不降优先级。
3.6.16 起 App 还不写账号定时问一次（`cca [codex|agy] devices --json`，这个工具里有 `can.devices` 的账号时；低优先级、超时 60 秒，看得见时每 2 分钟、看不见时 10 分钟，走开了不查）：
总览里这台 Mac 上没在用、别的设备上在用（别的设备的 `state` 是 `in_use`）的账号也是在用，写出是哪台（卡片上「在用（Mac-mini）」，提示里「在「Mac-mini」上在用」）；查成以后 15 分钟还没再查成就不标了。
cca 问这个账号走的那台服务器（账号的 `hub`：给它的那个 Team 的同步服务器——钉住邀请里的证书公钥，用这台设备加入时的设备密钥签名；
直连），把服务器给的相对秒数换成这台 Mac 的时钟：

```json
{
  "version": 1, "kind": "devices", "generated_epoch": 1794042000.0, "tool": "claude", "me": "studio-mac",
  "idle_after": 600, "offline_after": 150, "reporting_error": null,
  "hubs": [{"kind": "team", "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "me": "studio-mac", "idle_after": 600, "offline_after": 150, "reporting_error": null}],
  "accounts": [{"key": "工作(bob@example.com)", "id": "bob-example-com-1a2b3c", "hub": "team", "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "devices": [
    {"id": "SHA256:…", "name": "studio-mac", "me": true, "state": "in_use", "cli": 2, "app": false,
     "since_epoch": 1794034800.0, "last_active_epoch": 1794041940.0, "last_used_epoch": 1794041940.0, "seen_epoch": 1794041985.0}
  ]}]
}
```

- `hubs[]`：这台设备用得了的每台服务器一项（`kind` 和 `config.hubs` 的一样、先后也一样）：`me`：这台 Mac 在它上面的名字（Team 的管理员
  给这台设备起的名字），它还不认这台 Mac 时为 null；`idle_after`、`offline_after`：它的设置（秒），旧的服务器没给时为 null；
  这一次没问它（要问的账号都不走它）时这三项都是 null。`reporting_error`：这台 Mac 最近一次没报到它的原因（给人看的话），报成了是 null（问没问都有）。
  `kind` 是 `team` 的那一项多一个 `team`（Team 的编号：可能同时在几个 Team 里，各一项）；经 Team 的服务器问的账号（`hub` 是 `team`）也多一个 `team`。
  顶层的 `me`、`idle_after`、`offline_after`、`reporting_error` 是问了的第一台的（一台都没问时 `me` 这三项是 null）；旧版 cca 只有这几项、
  没有 `hubs`（那时只有维护者的服务器）：App 用顶层的这几项。3.6.0 以前的 cca 还会给 `kind` 是 `maintainer` 的一项、`hub` 是 `maintainer`
  的账号（维护者的服务器，3.6.0 去掉了）：App 照样按 `kind`、`team` 配对着显示，不当成哪个 Team 的。问的服务器有一台没成就是退出码 1
  （App 每次只问一个账号）。
- `accounts`：问的账号（不写账号时是这个工具里经服务器同步的全部官方账号），`hub` 是问的哪一台（App 用 `hubs` 里这一台的设置和名字），
  `devices` 是 30 天内经 cca 用过它的设备，这台 Mac 排第一，其余按 `in_use`、`idle`、`offline`、`none`，同一种里最近用过的在前（cca 排好的，
  App 不重排）。设备的 `id` 是它在那台服务器上的设备指纹。
- `state`：`in_use`（开着会话或桌面 App，`idle_after` 秒内有动静）| `idle`（开着，很久没动静）| `none`（都关了）|
  `offline`（开着会话却超过 `offline_after` 秒没回报：可能休眠、断网、被强行结束，不知道现在还用不用）。不认识的值当 `none` 显示。
  动静：命令行会话看它终端的最后输入、输出时间，桌面 App 看它进程树用的 CPU（cca 和服务器算，App 不重算）。
- `cli`：开着几个命令行会话，`app`：桌面 App（`cca app` 打开的）开没开；离线时是最后一次回报时的。
- 时间（都是这台 Mac 的时钟，可能是 null）：`since_epoch` 开着的会话里最早那个从什么时候开始；`last_active_epoch` 开着的会话最后一次有动静
  （闲置从这时算起）；`last_used_epoch` 上次使用（会话都关了也留着）；`seen_epoch` 最后一次收到它的回报。
- 失败：退出码 1，没有 stdout，`fail` 事件的 `code` 是 `devices_unavailable`，`message` 是原因（连不上服务器、服务器还不认这台 Mac、
  证书指纹对不上、时钟差太多……）：App 留着上次查到的，旁边显示原因。用不了（Team 的服务器还没接上、关掉了、
  账号不经服务器同步）时是 `devices_off`，`can.devices` 为假时 App 本来就不会调用。
- 这台 Mac 自己的上报不经 App：经 cca 启动经服务器同步的账号（命令行会话、`cca app`）时 cca 在后台起一个上报进程（各台服务器各报各的账号），
  会话都关了它自己退出。

### 3.5 `cca cost sync [--now] --json`：统计折合金额

不带 `codex` 前缀（一次统计 Claude 和 Codex 两个工具）。先在前台把共享的会话记录里新增的部分读进来（第一次要全读一遍，可能要几十秒；
之后一般不到一秒），再和别的设备同步（经服务器同步的账号：各台服务器各一轮；一台都用不了就跳过）。结果在 `_gui state` 的 `cost`、`cost_total` 里，
这里只说统计和同步得怎么样：

```json
{
  "version": 1, "kind": "cost_sync", "generated_epoch": 1794042000.0,
  "scan": {"state": "ready", "updated_epoch": 1794042000.0, "files": 190, "read_bytes": 123456, "records": 120, "first": false},
  "sync": {"state": "ok", "message": null, "checked_epoch": 1794042000.0,
           "hubs": [{"kind": "team", "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "state": "ok", "message": null, "checked_epoch": 1794042000.0}]}
}
```

- `scan`：`files` 看了几个会话记录文件，`read_bytes` 这次读了多少字节（Codex 压缩过的会话记录按解开以后的算），`records` 这次新算进来几条用量，`first` 这次是不是第一次全读。
- `sync.state`：`ok` | `skipped`（不用同步：没有经服务器同步的账号、这台设备用不了哪台服务器）|
  `error`（`message` 是原因）| `waiting`（上次失败了，还没到重试的时候；`--now` 不等）。3.6.0 以前的 cca 还会给 `old_server`（维护者的服务器太旧），
  App 当不认识的值。`sync.hubs[]` 是各台服务器的（多一项 `kind`；`kind` 是 `team` 的再多一项 `team`：Team 的编号），
  顶层的 `state`、`message`、`checked_epoch` 是其中最要紧的那一台的（`error`、`waiting`、`ok`、`skipped` 依次）；
  旧版 cca 没有 `hubs`。每个账号的同步状态在 `_gui state` 的 `cost.sync`。
- 退出码：0 统计好了（同步失败也是 0，看 `sync`）；1 没统计成（`fail` 事件的 `code` 是 `cost_unavailable`，`message` 是原因，比如读不了、
  另一个统计一直没结束）；2 用不了（`cost_off`：config.json 里写了 `"cost": false`，或者没有 Claude、Codex、Antigravity 的账号；4.0.12 及以前只看官方账号）。
- App 何时运行：`hello.cost` 有、`cost_total` 不是 null 时，看得见金额（折合金额页、账号页的「折合金额」）时每 5 分钟一次，
  看不见时每 30 分钟一次（低优先级；用户 15 分钟没碰电脑、过热时不跑）；`scan.state` 是 `never` 时马上跑一次。用户点「刷新」时带 `--now`，不降优先级。
  会话结束、`cca usage`、`cca devices` 时 cca 自己也会在后台统计（最多 5 分钟一次），App 看 `cost/` 里那几个文件变了就重读 `state`（见 1）。

`cca cost hook on|off`（3.6.9 起，只有 macOS）：Claude App 里的 Code 会话不在会话记录里写账号（`why` 的 `claude_app`）。打开后 cca 在共享的
`~/.claude/settings.json` 里加一条 SessionStart hook，App 里的会话开始时记下会话 id 和 App 登录的账号，之后的统计按它算进那个账号
（只认这台设备上 cca 里的官方账号，别的照旧认不出；打开以前的会话照旧认不出）。打开要同意（`consent.cost_hook`，4.2）；成了 `result` 的 `cost_hook`，
本来就是这样也是它。折合金额关掉了时 `on` 失败（`fail` 的 `cost_off`）；共享的设置不是合法的 JSON、是指向不存在的文件的链接、改不了时失败
（`error`，`message` 说清楚），什么都不改。关掉折合金额以后（下一次统计时：会话结束、`cca usage` 时 cca 在后台起的那一次，或者 `cost sync`）、卸载 cca 时 cca 自己去掉这条 hook。现在开没开看 2.2 的 `unattributed.app_hook`。

`cca cost line on|off`：cca 启动的会话（官方账号；第三方 API 账号的不显示）显示本次金额、上下文和额度：Claude Code 的状态栏里是本次金额、上下文（用了多少 token、占模型上限的百分比）和 5 小时 / 每周的额度、
Antigravity 的是本次金额、上下文和 5 小时 / 每周的额度；Codex 0.172 起的底栏是 cca 画的（只有本次金额、上下文、5 小时 / 每周的额度），更早的版本底栏只显示上下文和 5 小时 / 每周的额度；Codex 的金额 cca 照会话记录算（2.2 的 `cli.usd`、`cli.hosted`）；用户自己配了状态栏（Codex 是底栏）的工具不加、照用户的（这样的 Claude Code 会话不记本次）；
账号的模型检测（3.6）照现在的阈值是疑似降智时，cca 的那一段最前面加一句提醒（「Opus 疑似降智」；Claude Code、Antigravity 的是红的，Codex 0.173 起是红的），没有时和以前一样；
会话结束时终端里也说一句这次花了多少。默认开：`off` 在 config.json 里写 `"cost_line": false`，`on` 去掉它；之后启动的会话才照它，开着的不变。
不用同意；成了 `result` 的 `cost_line`（本来就是这样也是它），`message` 是给人看的那句话（折合金额关着时说一句开着也不显示），App 原样显示、再读一次 `state`。
现在开没开看 2.2 的 `config.cost_line`；不带参数的 `cost line` 在终端里说现在开没开。

`cca cost review <模型>|default`：Codex 的自动审查（`codex-auto-review`，官方没有公开价格）按哪个模型的价格折算，模型是 2.2 `config.cost_review.choices` 里的一个 `id`，
`default` 改回默认（`gpt-6-luna`）。写进 config.json（`cost_review_as`，默认的不写），折合金额开着时马上在后台从头统计一遍（统计完金额照新的算，App 照常看 `cost/` 变了重读，1）。
不用同意；成了 `result` 的 `cost_review`（本来就是这样也是它），`message` 是给人看的那句话（折合金额关着时说一句不统计），App 原样显示、再读一次 `state`。
不认识的模型 `fail`（`error`，`message` 列出能选的），什么都不改。现在按哪个看 2.2 的 `config.cost_review`；不带参数的 `cost review` 在终端里说现在按哪个、能换成哪些。

`cca [codex|agy] cost [账号…] [--days] [--json]`：在终端里看折合金额（按账号、按模型的请求数、token、金额，按周，`--days` 按天；docs/dev/cost.md「在终端里看」）。
只读（和 `_gui state` 一样不现读会话记录），App 不用它。`--json` 给脚本：`{"version": 1, "kind": "cost", "tool": "claude", "generated_epoch": …,
"accounts": [{"alias": "alice", "email": "alice@example.com", "cost": {…}}], "cost_total": {…}}`：`cost`、`cost_total` 和 2.2 里的一样，`accounts` 只有这个工具
开着折合金额的账号（第三方 API 账号 4.0.12 以后也有，`email` 是空的；带账号时只有那几个，照给的先后）。不带账号的那张表里，不在账号表里的这个工具的账号（2.2 的 `cost_total.removed`：这台设备上的，3.9.11 起
还有以前经 Team 同步过的在别的设备上的）
在最后并成一行「不在列表里的账号」，算进合计，表下面说一句是哪些（3.9.8 起）；认不出是哪个账号的不分工具，表下面说一句它有多少、未计入
（3.9.8～3.9.12 说连同它一共多少）。退出码：0；1 账号不对（不认识的；4.0.12 及以前第三方 API 账号也是）、参数不对；2 用不了（`fail` 事件的 `cost_off`：
折合金额关着、没有这三种工具的账号、还没装好）。

`cca [codex|agy] cost sessions [账号…] [--limit N] [--sort time|usd] [--json]`（2026-12-01 起）：在终端里看这台设备上每个会话各花了多少（会话用量，docs/dev/cost.md「每个会话的用量」）。
只读，App 不用它（App 用 2.2 的 `cost_sessions`、`cost_sessions_by_usd`）。只列这个工具的会话，默认最后一条回复新的在前；`--sort usd`（2026-12-03 起）
金额多的在前（近 30 天全部会话里金额最多的，同 2.2 的 `cost_sessions_by_usd`）。默认 20 个（`--limit` 最多 500）；带账号时只列用过这几个账号的。
`--json` 给脚本：`{"version": 1, "kind": "cost_sessions", "tool": "claude", "sort": "time", "generated_epoch": …, "sessions": […], "more": 0}`：`sort` 是怎么排的
（`time` 或 `usd`，2026-12-03 起；以前的 cca 没有这一项，是 `time`），`sessions` 的每一项和 2.2 的 `cost_sessions` 一样（近 30 天的，不受那里每种工具最多 100 个的限制；也有 `topic`、`reviewed`、`review_of`、`resume`），
`more` 是还有几个没列出。退出码同 `cost`：0（没有会话也是 0）；1 账号不对、参数不对（`--limit` 不是正整数、`--sort` 不是 `time` 或 `usd`）；2 用不了（`fail` 事件的 `cost_off`）。

`cca agy cost actual [账号…] [--json]`（新加的；工具的 `features.actual_models` 为 true 才有：现在只有 Antigravity）：在终端里看实际模型（2.2 的 `actual_models`，docs/dev/cost.md「实际模型」）。
只读，App 不用它（App 用 2.2 的）。不带账号：这个工具的官方账号一个一段（近 30 天没有请求的不列），最后是无法识别账号的；带账号时只有那几个（没有请求的说一句）。
`--json` 给脚本：`{"version": 1, "kind": "cost_actual", "tool": "agy", "generated_epoch": …, "days": 30, "accounts": [{"key": "…", "alias": "…", "email": "…", "actual_models": {…}}], "unattributed": {…}}`：
`actual_models`、`unattributed` 和 2.2 里的一样（没有记录是 `null`；带账号时 `unattributed` 是 `null`）。退出码同 `cost`：0（没有记录也是 0）；1 账号不对、参数不对，还有 `cca cost actual`、`cca codex cost actual`
（`fail` 事件的 `unsupported`：Claude Code、Codex 的会话记录里每次请求只有一个模型名，比对不出）；2 用不了（`fail` 事件的 `cost_off`）。

### 3.6 `cca [codex|agy] fingerprint [账号…] --json`：模型检测（查「降智」）

给每个账号的旗舰、次旗舰两个系列（Claude 是 Fable、Opus，ChatGPT 是 Astra、Sol，Gemini 是 Carbon、Neon）各出 3 道题（写三百来个数），照 lm-detector
的参考库看回复像哪个模型（docs/dev/fingerprint.md）。经账号自己的出口、在工具平时用的**交互会话**里问（不用打印模式），会用掉一点额度；一个账号几分钟
（一道题最多等 4 分钟），App 只查一个账号（`fingerprint KEY --json`），带着事件文件。人看的进度照旧写 stderr，stdout 输出：

频率（docs/dev/fingerprint.md「频率」）：同一个账号主动检测 2 小时内最多一次；cca 每天 6 点、18 点以后各自动检测一次（`--auto`：辅助程序在后台起，
用登录着的设备里先轮到的那一台，没检测成的这半天里隔一阵再试；第三方 API 账号不自动检测），App 不用定时跑。登录了这个账号的设备经 Team 共用一份记录（哪台设备检测的、自动的还是主动的都算），
没有 Team 的只看这台设备。没到时候的、正在检测的不检测（`skipped.why` 是 `recent`、`done`、`busy`）。别的设备检测完的结论、正在检测的，cca 隔几分钟在后台
和它们对一遍（同一份的「同步」：App 开着时跟着 3.4 的 `cca devices` 来，最多 45 秒一次），变了就改写 `fingerprint.json`、`fingerprint/claims.json`（1）：App 照平时那样
重新读 `state` 就是新的，不用自己来问。

谁来检测、一次只有一台设备（4.0.25 起，docs/dev/fingerprint.md 那两节）：Team 给的账号只在那个 Team 的管理员设备上检测，成员设备上 `skipped.why` 是 `admin`
（2.2 的 `can_why.fingerprint` 是 `team_admin`）；同一个 Team 里同一时间只有一台设备在检测（哪个账号、哪种工具都算），排到了这台设备的接着排队等别的设备检测完
（2.2 的 `fingerprint_busy.wait_by`），连不上这台设备在的哪个 Team 的服务器时不检测（`offline`）。

排队（3.9.20 起，docs/dev/fingerprint.md「排队」）：这台设备上一次只检测一个账号：三种工具的、自动和主动的、终端里和 App、手机上点的排一个队，先来的先查，
上一个查完随机隔 1～3 分钟再开始下一个（3.9.19 及更早几个账号同时查）。排着队的账号 2.2 的 `fingerprint_busy` 带 `queued`，再检测它是 `busy`；
命令排到、查完才退出（前面有几个账号时要等好一阵），排着的时候被结束（App 关掉、SIGTERM、Ctrl-C）就不等了、退出码 130，这个账号不再算在排队。

```json
{
  "version": 1, "kind": "fingerprint", "tool": "claude", "generated_epoch": 1794042100.0,
  "data": {"built_at": "2026-11-20T00:00:00Z", "sha256": "…", "models": 10},
  "accounts": [
    {"key": "alice@example.com", "label": "alice@example.com", "skipped": null, "last": null,
     "result": {"checked_epoch": 1794042100.0, "data_built_at": "2026-11-20T00:00:00Z", "models": [
       {"series": "fable", "label": "Fable", "request": "fable", "served": "claude-fable-5-2", "asked": 3, "valid": 3,
        "verdict": "ok", "tentative": false, "share": 0.98, "threshold": 60, "confidence": 0.98, "like": "Fable",
        "top": {"id": "claude-fable-5-2", "name": "Claude Fable 5.2", "p": 0.91}, "note": null},
       {"series": "opus", "label": "Opus", "request": "opus", "served": "claude-opus-5-5", "asked": 3, "valid": 3,
        "verdict": "downgraded", "tentative": false, "share": 0.11, "threshold": 60, "confidence": 0.86, "like": "Sonnet",
        "top": {"id": "claude-sonnet-5-5", "name": "Claude Sonnet 5.5", "p": 0.8}, "note": null}]}},
    {"key": "工作(bob@example.com)", "label": "工作（bob@example.com）", "result": null,
     "skipped": {"why": "port", "msg": "7902", "text": "账号的端口 7902 连不上"}, "last": { "…上次的结论，同 result…" }}
  ]
}
```

- `data`：这次用的参考数据（lm-detector 的参考库和检测器，cca 缓存在 `~/.cca/fingerprint/data.bin`，一天看一次有没有新的；检测的账号用的是里面还没有的新版本时，一小时没看过就马上再看一次）：`built_at` 是参考库的日期，`models` 是收录了几个模型。
  都没检测、这台设备还没有参考数据时是 null。
- `accounts[]`：照给的先后。检测了的有 `result`（存进账号目录的 `fingerprint.json`，2.2 的 `fingerprint` 就是它），`skipped` 是 null；没检测的
  `result` 是 null，`skipped` 说为什么：`why` 是 `login`（没登录）| `mismatch`（登录的不是这个账号，`msg` 是登录的邮箱）| `route`（账号的出口没核实成）|
  `port`（账号的端口连不上，`msg` 是端口）| `region`（出口在受限的地区，`msg` 是出口检测的那句话）| `trace`（出口检测没成，`msg` 是原因，没有时是空的）| `apikey`（第三方 API 账号还没存 key）|
  `prepare`（准备账号目录没成）| `recent`（新加的：2 小时内检测过）| `done`（新加的，`--auto`：这半天检测过）| `busy`（新加的：这台或别的设备正在检测这个账号）|
  `admin`（4.0.25 起：Team 给的账号，这台设备是那个 Team 的成员）| `offline`（4.0.25 起：连不上这台设备在的哪个 Team 的服务器）|
  `error`（别的，`msg` 是原因），`text` 是给人看的那句话（`recent`、`done`、`busy`、`admin`、`offline` 的 `msg` 也是它：「11:00 在 mini 上检测过，13:00 以后可以再检测」
  「mini 正在检测这个账号」）；`last` 是上次的结论（没检测过是 null），不被这次覆盖。
- `result.models[]`：一个系列一项，旗舰在前。`request` 是让工具用的模型（Claude Code 的别名 `fable`、`opus`；Codex、agy 的模型表里这个系列最新的那个），
  工具的模型表里没有这个系列时是 null（`verdict` 是 `failed`，`note` 说清楚）；`served` 是工具记下的实际用的模型（没记是 null）；`asked`、`valid` 是出了几道题、
  其中几道的回复检测器用上了（`valid` 不大于 `asked`，一组比三份、最多是 3）。原定出 3 道；4.0.9 以后没问出检测器用得上的回复的题补问（凑得齐三份才补），一个系列最多补 2 道，
  `asked` 可以是 4、5。4.0.9 及以前 `valid` 数的是答出来的回复，检测器不要的（像每行开头带标号的）也算在里面。`verdict`：`ok`（回答像要的那个系列的比例不低于阈值：系列里的版本不细分）| `downgraded`（疑似降智：比例不到阈值，除了要的系列
  最像的是同一家更低的系列、认不出系列的旧型号或者别家的模型）| `mismatch`（比例不到阈值，除了要的系列最像的是同一家更高的系列：和要的不一样，不算降智）|
  `other_vendor`（3.9.19 及更早：像别家的模型。3.9.20 起不再给，像别家的也是 `downgraded`；别的设备以前记下的还可能读到，App 当疑似降智说）| `unavailable`（账号用不了这个模型：工具报错，或者改用了别的模型，`note` 说是哪个；套餐不含的没有问，见下面的 `not_in_plan`）|
  `limit`（额度用完了）| `login`（没登录）| `unscorable`（有效回复不够、回复前用了工具、回复是空的；账号用的是参考数据里还没有的新版本、照同系列的旧版本比又不正常，`note` 说「参考数据里还没有 claude-opus-5-6」）| `not_model`（回复里的数不像模型直接写的）| `failed`（别的：超时、出错，`note` 是原因）。
  App 不认识的值当 `failed`。`like` 是结论说的那一组（`ok` 时是要的系列；别的是除了要的系列概率最大的那一组：系列名 `Sonnet`、旧型号 `gpt-5.4`、别家 `DeepSeek`），`confidence` 是那一组在参考库里的概率（0～1，
  没有概率时 null：参考数据的校准和检测器对不上），`top` 是那一组里最像的模型（`p` 是它自己的概率，可能是 null），这三个只在 `ok`、`downgraded`、`mismatch`、`other_vendor` 时有，
  别的是 null。`share`（3.9.20 起）是回答像要的那个系列的比例（要的系列那一组在参考库里的概率，0～1；有效回复不到三份时是照参考数据校准用的温度从这几份换算的，4.0.0 及以前没有；参考数据的校准和检测器对不上时、别的设备 4.0.0 及以前记下的有效回复不到三份的和 3.9.19 及以前记下的不正常的结论是 null），
  `threshold`（3.9.20 起）是下这个结论用的阈值（百分比的整数），只在上面那四种结论时有，别的是 null。有 `share` 的结论是读的时候照现在的阈值下的：`share` 乘 100 四舍五入，不低于阈值是 `ok`，
  不到的看除了要的系列概率最大的那一组（同一家更高的系列 `mismatch`，别的 `downgraded`）；没有概率时照最像的那一组（不管阈值）。
  App 把比例写成百分之几放在结论后面（「正常 92%」「疑似降智 22%」），不正常的再说阈值和 `confidence`（「阈值 60%，另有 78% 像 Claude Sonnet 5.5」），没有 `share` 的只写结论。`tentative`：只供参考（有效回复不到三份、没有概率、最像的那一组不到 40%；4.0.9 以后还有一种：检测器照原样读得出来的回复不够三份，用上了去掉行首标号才读得出来的），App 只在说明里注明「仅供参考」，颜色照结论。`note` 是 cca 的说明（没有是 null），App 原样显示。
  `not_in_plan`（4.0.1 起，只在这时有）：账号的套餐不含这个模型，没有问（照三家的官方文档：Claude 的 Pro、Team 标准席位用 Fable 要另外付费，ChatGPT 的 Free、Go 没有 Astra、Sol，Gemini 的 Free、Plus 没有 Carbon、Neon……，docs/dev/fingerprint.md「套餐和模型」），是检测时套餐的叫法；这时 `verdict` 是 `unavailable`，`asked` 是 0，`note` 说「Pro 套餐不含 Fable（要另外付费），不检测」。最高一档的套餐、认不出的套餐、第三方 API 账号照常检测。两个系列都不含的账号不排队、不起会话，照样有 `result`、算一次检测。
  把握是在参考库收录的模型里比出来的：没收录的模型认不出来。
- 退出码：0 至少检测了一个账号（各系列的结论看 `verdict`）；1 一个都没检测成（JSON 照样输出；设了 `CCA_EVENTS` 时每个账号另有一条 `fail` 事件，`code` 照
  `skipped.why`：`login` → `not_logged_in`、`mismatch` → `login_mismatch`、`port` → `port_closed`、`region` → `region_restricted`、`trace` → `no_exit_ip`、
  `apikey` → `key_missing`、`recent` 和 `done` → `fp_recent`、`busy` → `fp_busy`、`admin` → `fp_admin`、`offline` → `fp_offline`，别的是 `error`；`message` 是那句话，几个账号时前面加「账号：」）。下载不了参考数据时不输出 JSON，退出码 1，`fail` 的 `fp_data`；共享设置里有会盖掉账号设置的配置时
  `settings_conflict`（同 4.1）。
- 每问完一道题就删掉那次会话在本机留下的记录（会话记录、历史、Codex 的线程库、agy 的对话和摘要……，docs/dev/fingerprint.md「检测完清理」），不算进折合金额和会话用量
  （用掉的额度在 5 小时、每周的用量里照样看得到）。工作目录是 `~/.cca/fingerprint/work`。没检测过的账号 2.2 的 `fingerprint` 是 null。
- App 何时运行：只在用户点账号页「模型检测」一节的「检测模型」时（要 `can.fingerprint`；`fingerprint_busy` 不是 null、`fingerprint.next_epoch` 还没到时灰着），
  定时的检测是 cca 自己做的；同一个账号一次一个，跑着的时候不挡这个账号别的操作；别的账号正在检测时照样能点（cca 排着队等，`fingerprint_busy.queued`，见上面的「排队」）。做完再读一次 `state`；没检测的（`skipped.why` 是 `recent`、`done`、`busy`）
  提示 `skipped.text`。配对的手机经远程管理请电脑做（`fingerprint`，server/README.md「启动器」），结论、`by`、`next_epoch` 和 `fingerprint_busy` 在手机上账号的
  状态里（`fp`、`fpb`，docs/dev/remote.md「手机上的账号」）；手机也能改阈值（远程管理的 `fp_threshold`）。

阈值（3.9.20 起，docs/dev/fingerprint.md「阈值」）：`cca [codex|agy] fingerprint threshold <百分比>|default`：回答像要的模型的比例（`share`）不到多少算疑似降智，每种工具一个。
百分比是 1～99 的整数（可以带 `%`），`default` 改回默认（60）。写进 config.json（`fp_threshold`，默认的不写），已有的结论读的时候照新的说（2.2 的 `fingerprint`、
`--json` 的 `last`），不用再检测。不用同意；成了 `result` 的 `fp_threshold`（本来就是这样也是它），`message` 是给人看的那句话，App 原样显示、再读一次 `state`。
不认得的值 `fail`（`error`，`message` 说能写什么），退出码 1，什么都不改。现在是多少看 2.2 的 `config.fingerprint_threshold`；不带参数的在终端里说现在是多少、怎么改。

## 4. 事件和同意（`CCA_EVENTS`、`CCA_GRANT`）

### 4.1 事件文件

运行会改东西的命令（`app`、`web`、`billing`、`limit-resets`、`check`、`usage`、`router sync`、`relay use|prefer|ip|speedtest`、`gui update`、`rename`、`reorder`、`reset`、`update 版本号`、
`key --forget`、`mail open`、`mail forget`、`remote on|off|allow|unpair`、`remote inline|lan on|off`、`remote review`、`team sync|leave|invite|revoke|grant|map|export|import|reset-aliases|dropped`、`cost hook on|off`、`cost line on|off`、`cost review`、`fingerprint threshold`、`session-limits`、`[codex|agy] reviewer`）、检查更新（`update --check --json`）、查设备（`devices --json`、`team devices --json`）、统计折合金额（`cost sync --json`）、模型检测（`fingerprint --json`，3.6）和读 API key（`key --show`）时（查不了的原因看 `fail` 事件），App 给一个新的空文件路径 `CCA_EVENTS=<文件>`，
cca 往里追加 JSON 行（一行一个事件）。不设就什么都不写；写不了也不影响命令本身。cca 的退出码、stderr 和不设时完全一样。
提问会话另有 `ask` 事件（见 4.6）。

```jsonl
{"v":1,"ev":"step","code":"preflight"}
{"v":1,"ev":"consent","item":"router_reload","scope":"OpenClash","grant":"router_reload:OpenClash","title":"需要重载 OpenClash","question":"现在重载吗？","detail":"…","severity":"warn","default":"yes"}
{"v":1,"ev":"terminal","code":"login","argv":["login","alice@example.com"],"display":"cca login alice@example.com","message":"alice@example.com 还没登录…"}
{"v":1,"ev":"fail","code":"port_closed","message":"端口 192.0.2.10:7901 不通。为避免走错出口，已停止。…"}
{"v":1,"ev":"result","code":"opened","route":"router","node":"US-A","port":7901,"message":"已打开 alice@example.com 的 Claude App，出口 US-A（端口 7901）"}
```

- `step.code`（打开 App 的进度）：`sync`（同步路由器）| `preflight`（检测出口）| `prepare`（准备账号目录）| `open`（打开 App）。
- `screen`（4.1.11 起，只在提问会话的 `login <账号> --ios` 里，4.15）：手机的实时画面。`label` 是哪台手机；带 `ws`（`ws://127.0.0.1:<端口>/ws/<一次性凭证>`，`swipt-remote.1`）和 `web`（同一个画面的本机网页）是开着了，
  另带 `hands`（true）是轮到人操作（停在 `ios.verify` 那一问上），没有它只能看；带 `why`（一句话）是这次看不了（登录照样进行）；都没有是现在没有画面：结束了（cca 接着就给手机锁屏），或者前面没看成、到 `ios.verify` 又去看一次（开没开好接着再发一条）。开始找手机时就可能发，什么时候开好什么时候发（可能在 `ios.verify` 问出来以后），轮到谁变了再发一次（地址不变）：
  App 只照最后一条，不从别处推断。画面自己断了 App 重新连（控机换了、手机换网络），连到 cca 说结束为止。
- `result.code`：`opened`（打开了 App / 网页版 / 登录邮件里的链接；3.8.1 起 ChatGPT、Gemini 的 `mail open` 也是它：验证码复制到了剪贴板）| `activated`（已经开着，切到了前面）| `key_forgotten`（`key --forget`：删掉了官方账号记下的 API key，本来就没有时也是它，带 `tool`、`key`）| `mail_forgotten`（`mail forget`：移除了邮箱助手的设置，带 `tool`、`key`，移默认时 `key` 是 null）| `ios_ready` / `ios_forgotten` / `ios_tested` / `ios_logged_in`（4.15：iOS 远程设备登录配置好（4.1.13 起 `ios import` 也是它）、移除、连通测试通过、在 iOS 设备上完成登录，单账号操作带 `tool`、`key`）；提问会话（4.6）做完时是 `added` | `key_saved` | `removed` | `saved`（账号表保存了）| `router_ready` | `local_ready` | `local_udp`（本机 UDP 走节点：打开、换节点、关掉、删掉系统服务，7.1）| `mail_ready`（邮箱助手配好了，带 `tool`、`key`，配默认时 `key` 是 null）| `onboarded`（配置向导 `_onboard` 走完了，中途各步的结果被它盖掉），带 `tool`、`key`（删除时 `key` 是 null），`added` 时 App 选中这个账号；远程会话（9.2）是 `remote_paired`（和另一台机器配好了，`remote pair` / `remote join`；`remote join` 打开了共享链接也是它，9.7）| `remote_updated`（开关、对方能做什么、取消配对、结束会话，远程启动的模板和「允许远程启动」改好了，9.4；4.1.6 起评审的意见定了交不交（`remote review`，9.2）也是它；会话共享好了、停止了，9.7，也是它），`message` 是给人看的那句话，App 原样显示、再查一次 `remote list --json`；多账号协作（9.6）是 `swarm_updated`（`swarm stop`、`swarm clean`、`swarm route --set|--reset` 做完了），`message` 是给人看的那句话，App 原样显示、再查一次 `swarm list --json` 和 `remote list --json`；定时任务（9.8）是 `schedule_updated`（`schedule add|edit|on|off|rm|run|merge|drop` 做完了），`message` 是给人看的那句话（带 `--json` 加、改的是空的），App 原样显示、再要一次 `schedule list --json`；Team（4.14）是 `team_created` / `team_deployed` / `team_joined` / `team_left` / `team_revoked`（`cca team new` / `deploy` / `join` / `leave` / `revoke`）/ `team_exported` / `team_imported`（3.6.14 起，`cca team export` / `import`）/ `team_admin_added` / `team_admin_removed`（3.6.15 起，`cca team admin add` / `remove`）/ `team_mail`（3.8.0 起，`cca team mail`：给账号设好 / 不再给收登录邮件的 Gmail）/ `team_password`（3.8.9 起，`cca team password`：给 ChatGPT、Gemini 账号设好 / 不再给登录密码）/ `team_ios`（4.1.11 起，`cca team ios`：指定、不再指定登录用的 iPhone，改怎么连它们）/ `team_entry_added` / `team_entry_removed` / `team_entry_used`（新加的，`cca team entry add` 和 `attach` / `rm` / `use`：加好了、去掉了入口，这台设备手动加上了入口的地址），`message` 是给人看的那句话；`alias_reset`（3.8.6 起，恢复默认别名：`rename KEY --team` 带着 `tool`、`key`（新的键），`team reset-aliases` 的 `key` 是 null，4.4、4.14），`message` 是给人看的那句话，App 原样显示、再读一次 `state`；`team_dropped`（3.9.6 起，`team dropped delete|keep|park`：Team 不再给的账号删除了、保留了、移出账号列表了，4.14），`message` 是给人看的那句话，App 原样显示、再读一次 `state`；`cost_hook`（3.6.9 起，`cost hook on|off` 改好了，3.5）、`exit_tz`（3.9.3 起，`tz 账号 on|off` 改好了，带 `tool`、`key`，4.4a）、`cost_line`（`cost line on|off` 改好了，3.5）、`cost_review`（`cost review` 改好了，3.5）、`fp_threshold`（3.9.20 起，`[codex|agy] fingerprint threshold` 改好了，带 `tool`，3.6）、`session_limits`（4.0.22 起，`session-limits` 改好了，本来就是这样也是它，2.2）、`risk_settings` / `risk_unmute` / `risk_banned` / `risk_unban` / `risk_mark`（新加的，`[codex|agy] risk set|unmute|banned|unban`、`risk mark` 做完了，App 原样显示 `message`、再读一次 `state`）、`reviewer`（新加的，`[codex|agy] reviewer 工具:账号|off`、`[codex|agy] reviewer --model|--effort|--fast …` 改好了，本来就是这样也是它，2.2）、`relay`（新加的，`relay use|ip|speedtest` 做好了，2.5），`message` 是给人看的那句话，App 原样显示、再读一次 `state`；`browser_backup` / `browser_restore` / `browser_export` / `browser_import`（4.0.27 起，`[codex|agy] browser backup|restore|export|import` 做完了，带 `tool`、`key`，4.4b）/ `browser_push` / `browser_pull`（`[codex|agy] browser push|pull` 云端零知识同步/恢复做完了，带 `tool`、`key`）/ `browser_kernel`（`[codex|agy] browser kernel install|update|rollback` 做完了；`browser kernel auto on|off` 改好了的另带 `tool`、`key`）/ `browser_setup`（新加的，`[codex|agy] browser setup` 走完了：专属的浏览器打得开了，带 `tool`、`key`）/ `browser_config`（新加的，`[codex|agy] browser config team|own|set` 换好了，本来就是这样也是它，带 `tool`、`key`）/ `browser_sync`（4.1.1 起，`[codex|agy] browser sync on|off` 改好了，带 `tool`、`key`；`--all` 的不带）/ `browser_backup_all`（4.1.1 起，`browser backup --all` 都做完了）/ `browser_sync_now`（4.1.2 起，`browser sync now` 都做完了）/ `team_activated` / `team_browser_profile` / `team_browser_config`（`cca team activate` / `cca team browser-profile` / `cca team browser-config`（新加的）做好了，4.14），`message` 是给人看的那句话，App 原样显示、再读一次 `state`；`edition`（3.8.13 起，`update private|public`：换成私有版、
  换回公开版、更新到最新的私有版、换好了令牌、删掉了令牌，`message` 是给人看的那句话：App 原样显示，重新 `hello`，`cca_version` 变了就照 5 换上同版本的 App）（3.5.2 的 cca 还有自己的同步服务器的 `hub_joined`、`hub_removed`、`hub_left`、`hub_deployed`、`hub_hosted`，3.5.3 去掉了；3.6.0 以前还有
  维护者的共享的 `policy_on`、`policy_off`，3.6.0 去掉了，4.12）。`result.route`：`router` | `local` | `direct` | null。
- `fail.code`：`error`（其它）| `app_missing` | `api_account` | `tool_missing` | `table_invalid` | `sync_failed` | `no_router` | `port_closed` |
  `local_unavailable` | `node_missing`（在外面时本机 Clash 里没有这个节点）| `settings_conflict`（共享设置、项目设置或启动参数里有会盖掉账号自己设置的配置；`message` 说清楚是哪份文件、哪几项、怎么办（Codex、agy 的 3.6.15 起也说；以前只有一句笼统的话），Claude、Antigravity 共享的那份可以 `cca settings fix`、`cca agy settings fix`）| `region_restricted` | `no_exit_ip` |
  `low_purity` | `not_logged_in` | `login_mismatch` | `api_unreachable` | `open_failed` | `app_profile_unsupported` |
  `exit_mismatch`（4.1.0 起，打开账号的浏览器、桌面 App 以前：时区或者语言跟出口所在地对不上，没同意就没打开，4.2）|
  `risk_burned_exit` / `risk_account_banned` / `risk_exit_collision` / `risk_cross_device` / `risk_impossible_travel` / `risk_dead_repo` / `risk_repo_handoff` / `risk_session_pollution`（新加的，启动前风控拦截未放行或命中烧毁出口/封号墓碑强拦，4.2）|
  `no_chrome`（这个账号没有能用的浏览器：没装 Google Chrome，或者独立浏览器还没装好）| `invalid_url`（不是 HTTP/HTTPS 地址）| `login_unsupported`（客户端不支持独立登录流程）|
  `alias_invalid`（改别名：新别名不合规、和别的账号重了、第三方 API 账号不能去掉别名、键里没有邮箱的官方账号不能改；恢复默认别名：Team 给的别名和
  这台设备上别的账号的重了、加上邮箱太长，`team reset-aliases` 做完了带着的「有几个这次没改」也是它，在 `result` 前面）|
  `alias_locked`（改别名：别名是 Team 给的，管理员锁定了；恢复默认别名：先加入的 Team 锁定了别名，只能用它给的，4.14）|
  `alias_no_team`（3.8.6 起，恢复默认别名：没有 Team 给这个账号别名、写的 Team 没给它别名、没有这个 Team，4.4）|
  `account_missing`（改别名、`node use`：没有这个账号）| `no_reset_credit`（重置额度：没有能用的重置机会了）|
  `reset_unsupported`（重置额度：这个版本的 codex 不支持，升级后再试）| `cancelled`（提问会话被取消，或用户在确认页答了“不做”）| `app_running`（删除账号：它的桌面 App 还开着）|
  `devices_unavailable`（`devices --json`：设备统计的服务器那边没成，见 3.4）| `devices_off`（`devices --json`：这台 Mac 用不了设备统计）|
  `key_missing`（`key --show`：这个账号还没存 API key）| `keychain_unavailable`（`key --show` 读不了钥匙串、`key` 存不进去，比如锁着、超时）|
  `unsupported`（这种账号没有这个功能：Antigravity 的 `limit-resets`、`add api`，4.0.21 及以前的 cca 的 `cca agy app`；旧版 cca 的 `cca agy usage`、3.8.0-beta.3 以前的 `cca agy billing` 也是它）|
  `cost_unavailable`（`cost sync`：没统计成，见 3.5）| `cost_off`（`cost sync`：折合金额关掉了、没有可统计的账号）|
  `mail_connect`（邮箱助手：连不上 Gmail，网络 / 代理 / 证书 / 认证，见 4.11）| `mail_team`（3.7.11 起，`mail trust-forwarder`：这个账号是 Team 给的，
  信任哪些转发中转照 Team 的配置，这台设备上登记不了；3.8.0 起 `mail setup --account`：这个账号收登录邮件的 Gmail 是 Team 给的，这台设备上配不了，4.11）| `node_pinned`（`node use`：Team 的配置锁定了这个账号的节点）|
  `hub_ssh`（`team deploy` 在 App 里问的服务器登录不上：密码错了三次、主机密钥和记下的不一样，4.6 的 `hub.deploy`、`hub.password`；
  删除 Team 时登录不上的不是它：问要不要照样删，`team.keep_server`）|
  `fp_data`（新加的，`fingerprint`：下载不了模型检测的参考数据，3.6）| `fp_recent`（新加的，`fingerprint`：2 小时内检测过，`--auto` 是这半天检测过，3.6）|
  `fp_busy`（新加的，`fingerprint`：这台或别的设备正在检测这个账号，3.9.20 起也是这台设备上它在排队等着检测，3.6）|
  `fp_admin`（4.0.25 起，`fingerprint`：Team 给的账号，这台设备是那个 Team 的成员，只在管理员设备上检测，3.6）|
  `fp_offline`（4.0.25 起，`fingerprint`：连不上这台设备在的哪个 Team 的同步服务器，不知道别的设备是不是正在检测，不检测，3.6）|
  `relay_speed`（新加的，`relay speedtest`：没测出能用的优选 IP，`message` 说为什么；原来的不变，2.5）|
  `browser_open`、`browser_busy`、`browser_empty`、`browser_none`、`browser_exists`、`browser_short`、`browser_pass`、`browser_foreign`、`browser_newer`、`browser_mismatch`、`browser_no_account`、`browser_chrome`、`browser_quota`、`browser_team_key`、`browser_no_cloud`、`browser_cloud`（4.0.27 起，账号浏览器的资料与 Team 零知识云备份配额：见 4.4b）|
  `browser_setup`（安装引导没走完）、`browser_service_off`（这台设备上还没有激活过浏览器服务的 Team，单独下载内核时）、`browser_download`（没下载成：断了的下次接着下）、`browser_kernel_busy`（别处正在下载安装）、`browser_kernel_bad`（下载的、装着的不对）、`browser_config_none`（没有能换的配置；账号用的是 Google Chrome，没有能指定的机型、cca 管不了它的更新）、`browser_config_bad`（指定的机型、系统不行：没有这个机型、这一款装不了这一版系统；`message` 说为什么）、`browser_backup_part`（4.1.1 起，`browser backup --all`：有的账号没备份成，别的照样做完了；`message` 说做好了几个、哪几个没成、为什么）、`browser_sync_part`（4.1.2 起，`browser sync now`：有的账号没同步成，别的照样做完了，`message` 同上；只同步一个的没成也是它，`message` 说为什么）、`browser_license`（独立浏览器打开以前要的授权没拿到：第一次打开、换了配置以后要连一次授权网关；`message` 说为什么）（新加的，4.4b）|
  `update_token`（3.8.13 起，私有版：还没有私有仓库的 GitHub 令牌、GitHub 不认它、看不到私有仓库、读不了钥匙串里的令牌；App 的补救是「重新输入令牌…」）|
  `team_…`（Team 的命令没成、做完了带着的提醒，4.14）。3.5.2 的 cca 还有自己的同步服务器的 `hub_…`（`hub_link`、`hub_denied`……），3.5.3 去掉了；
  3.6.0 以前还有维护者的映射的 `policy_unavailable`（`policy pull --json` 拉不到）、`policy_off_busy`（`policy off`：共享的账号正在用），3.6.0 去掉了（4.9、4.12）；
  不认识的 `hub_`、`team_` 开头的当 `error`，照 `message` 说。
  可能有好几条，最后一条是最终原因。
- `terminal`：这一步要在终端里完成（登录之类）。`argv` 是 `cca` 后面的参数（ChatGPT 账号带 `codex`，Gemini 账号带 `agy`），`display` 是给人看、能直接复制进终端的
  完整命令（只有字母数字和 `@%+=:,./_-` 的参数照写，别的加单引号，例如 `cca login '工作(bob@example.com)'`）。
  `code`：`login` | `router_sync` | `router_setup` | `local_setup` | `api_key` | `edit`（账号表有表单改不了的问题：不是 JSON、键写错了）| `hub_deploy`（部署 Team 的同步服务器：服务器只认密钥，这台 Mac 的私钥有密码、或者要用别的私钥，`argv` 是 `team deploy <Team 编号的前 8 位> 目标 -p 端口`；删除 Team 时卸载它的同步服务器也是这个码，`argv` 是 `team leave <Team 编号的前 8 位> 目标 [-p 端口]`；3.5.2 的 cca 部署自己的同步服务器时是 `hub deploy 目标 -p 端口`）| `browser_setup`（新加的：账号专属的浏览器还没准备好，`argv` 是 `browser setup <账号>`）。App 能在表单里做的（`router_setup`、`local_setup`，要 `hello.forms`；`browser_setup`）直接开表单，别的走终端交接。

### 4.2 同意

需要用户同意的地方，cca 在非交互时不会自作主张：记一条 `consent` 事件，然后照旧拒绝（退出码和以前一样）。
App 弹原生对话框，用户同意后，带上 `CCA_GRANT=<grant>[,<grant>…]` **重新运行同一条命令**。

| item | scope | 什么情况 | 默认 |
|---|---|---|---|
| `router_reload` | 后端名（`OpenClash` / `ShellCrash`） | 端口池要调整、中转的优选 IP 变了（2.5），路由器要重载一次配置（约 20 秒，局域网的新连接会中断） | yes |
| `router_restart` | 后端名 | 运行配置不见了、或刚写进了参考节点，只能重启一次（所有连接都会断一下） | yes |
| `low_purity` | 出口 IP | 出口纯净度低于设定，问是否仍然用这个出口启动 | no |
| `exit_mismatch` | 账号目录名和对不上的那几样（`<state 里账号的 id>:<出口的国家>:<时区>:<语言>`，对得上的那一样是空的：`bob-example-com-1a2b3c:US:Asia/Taipei:`） | `app`、`web`、`billing`、`limit-resets`、`login-page`、`mail open`（4.1.0 起）：这个账号的浏览器或者桌面 App 会报给网站的时区、语言，跟出口所在地对不上（多半是「时区跟出口」关着）。`detail` 说哪里对不上、怎么对上。同意的办法不止一种（有 `choices`）：`exit_mismatch.follow:<范围>` 打开这个账号的「时区跟出口」（4.4a）再打开，这样对得上的才有；`exit_mismatch:<范围>` 这次照样打开；`exit_mismatch.keep:<范围>` 照样打开，以后对不上的还是这几样时不再问（改一次「时区跟出口」的开关就重新问）。只对这个账号的这几样有效：出口换了国家、这台 Mac 换了时区要重新问 | no |
| `risk_conflict` | 冲突类型与当前上下文摘要（如 `exit:…`、`xdev:…`、`travel:…`、`deadrepo:…`、`repo:…`、`pollute:…`）；`remote launch`（9.5）的是那台机器给的 8 位摘要 | 官方账号启动会话、打开桌面 App / 网页版、登录或远程启动前命中高危风控冲突（同工具出口撞车、Team 跨设备同时活跃、短时跨国跳变、死号仓库隔离期、同仓短时切号接力、跨号会话污染）。带 `choices`（如 `once`「这次照样启动」、`mute`「照样启动，这个项目以后不再问」、`sanitize`「复制一份再继续」、`fresh`「开新对话」），`refuse` 是「不启动」 | no |
| `codex_fallback_off` | 空 | 第一次打开 ChatGPT App：用 `codex features disable system_proxy_fallback` 在共享的 config.toml 里关掉系统代理回退 | yes |
| `builtin_core` | 空 | 在外面，这台 Mac 上没有 Clash 客户端：改用内置代理（第一次要下载约 21MB 的内核，见 7） | yes |
| `reset_credit` | 账号目录名（`state` 里账号的 `id`） | 重置额度会用掉一次重置机会（见 4.5） | no |
| `dropped_delete` | 要删的账号目录名（`state` 里账号的 `id`），几个时照命令行的先后用 `+` 连起来 | `cca team dropped delete`（3.9.18 起）：删除 Team 不再分配、这台设备本来就有的账号，和 `cca rm` 一样退出登录，删掉登录凭证、浏览器资料和账号目录（共享的会话、记忆和设置不受影响）；以后 Team 再分配时要重新登录（`question` 说删哪个、几个，`detail` 列出账号、删掉什么，ChatGPT 账号建过 git 工作树的也说）。手机上的远程管理删的也问它（经启动器交给手机） | no |
| `alias_reset` | 要改的那张单子的编号（16 个十六进制字符：优先的 Team、只算哪台服务器的、要改的和不改的账号一样就一样） | `cca team reset-aliases` 不能交互时（3.8.6 起；手机上的远程管理经 `--hub` 运行它）：把这几个账号的别名改回 Team 给的（`question` 说几个，`detail` 列出要改的、让出别名的和这次不改的）。App 走提问会话，问的是 `alias.reset_all`（4.6），不会收到它 | yes |
| `browser_restore` | 账号目录名和备份的编号（`<state 里账号的 id>:<backups[].id>`） | `cca [codex\|agy] browser restore`（4.0.27 起，4.4b）：用这份备份换掉账号浏览器现在的资料（登录状态、Local Storage、书签、历史都换成那时候的）；现在的先自动备份一份（`auto` 是 `restore`），换错了还能换回来。手机上的远程管理恢复的也问它（经启动器交给手机）。同意只对这一份备份有效 | yes |
| `browser_pull` | 账号目录名和云端版本（`<state 里账号的 id>:<版本或 latest>`） | `cca [codex\|agy] browser pull`（4.4b）：用 Team 云端保存的零知识加密备份换掉账号浏览器现在的资料（登录状态、Local Storage、书签和固定硬件指纹都换成云端那一份）；现在的先自动留一份本机备份（`auto` 是 `pull`），换错了还能换回来 | yes |
| `browser_config` | 账号目录名和换成哪一份（`<state 里账号的 id>:team`、`:own`，或者 `:set:<机型的编号>:<系统的版本>`，没写的那一样是 `-`） | `cca [codex\|agy] browser config team\|own`、写了机型或系统的 `browser config set`（新加的，4.4b）：这个账号的浏览器改用 Team 定的配置，换回这台 Mac 自己原来的，或者给它指定机型和 macOS 的版本。`detail` 说从什么样的电脑换成什么样的、哪几台跟着换；换了机型，网站会当成换了一台电脑，可能要重新验证登录（只换系统的，看着像是升级了系统），Cookie 这些不动。改用 Team 的、还没打开过或者 Team 换了新的一版（`first`、`pending`）时不问；App 里指定机型和系统走提问会话，自己选的就是同意，不会收到它。手机上的远程管理也问它 | yes |
| `key_forget` | 账号目录名 | 删掉官方账号记下的 API key（只删 cca 在钥匙串里记的这一份，控制台里的 key 不受影响；会同步的账号，登录了它的其他设备上的也删；见 4.10） | no |
| `install_proxy` | 节点名 | 辅助安装（`install-cli`）直连拿不到安装脚本、或者直连没装成：经内置代理的这个节点装（本机临时起一个只走它的代理端口，装完就停）。App 平时把 `install-cli` 交给终端，在终端里问 | yes |
| `remote_pair` | 空；和手机配对（`cca remote pair --web`）时是 `web` | `cca remote pair`：这台机器显示一个配对码；在另一台机器上输入它以后，那台机器可以经中转的服务器（加入的某个 Team 的，9.2）看和操作这台机器上开着远程会话的会话（两头之间加密；之后能改成只看、不让，或者取消配对）。这台设备用得了不止一台中转服务器时，`detail` 末尾说这次配对记在哪一台上（对方看得到的只是走这台服务器的会话）。App 里是提问会话（「远程会话」页的「显示配对码…」，9.2），当场问；终端里问之前先把这段说明打出来 范围是 `web` 时说的是手机：手机在浏览器里输入配对码以后可以看和操作这台机器的会话；那一页是中转的服务器给的，内容照样在两头之间加密，但管着服务器的人能换掉那一页的代码（`detail` 里写着） | yes |
| `remote_end` | 会话的 id（`remote list --json` 的 `sessions[].id`，32 个十六进制字符） | `cca remote end`：结束一个会话（这台机器上的，或者别的机器上 `can_end` 的），等于关掉它的终端——里面的程序收到通知（SIGHUP）后自己退出，几秒钟还不退出就被强行结束；它正在做的那一步会中断，接着的各处都断开。`detail` 开头是列表里这个会话的那一行（编号、工具、账号、文件夹；别的机器上的还写着在哪台机器上）。同意只对这一个会话有效 | no |
| `remote_launch` | 配对的 id（`remote list --json` 的 `peers[].id`，32 个十六进制字符） | `cca remote allow <配对的 id> launch on`（9.4）：让这台配对的设备（手机；有 `hello.remote_launch_machines` 时配对过的电脑也行）能用这台机器上的模板新建会话，不用人在这台机器前面。起的会话和在终端里启动的一样：用它挑的账号（这台机器上模板的那个工具、经同一台中转服务器的账号都能挑；3.7.9 及以前的 cca 是模板定的账号）、在模板写的文件夹里运行（没写的，它从授权目录里挑一个项目：授权目录和它们里面的文件夹都行，4.2.8 起）、带着模板的参数（模板里有 `--dangerously-skip-permissions` 这类参数的话，它起的会话也不问就执行命令）；这台机器上会装一个登录以后自己起来的后台进程等它来。`detail` 说现在有几个模板、授权了哪些目录、怎么关掉（终端里问之前先打出来）。只给能看和操作这台机器的（`incoming` 是 `control`；3.7.6 的 cca 还只给手机：`peers[].web`），不是的 cca 不问、直接 `fail`。同意只对这一台有效；关掉（`launch off`）不用同意 | no |
| `remote_manage` | 配对的 id（`peers[].id`） | `cca remote allow <配对的 id> manage on`（9.2）：让这台手机能在手机上管理这台机器，不用人在这台机器前面：马上查一次用量、统计折合金额、开关远程会话和 Claude Code 状态栏里的本次金额、改账号的别名（也能改回 Team 给的）和顺序、用掉 ChatGPT 账号重置额度的机会（每次重置都先在手机上问）。能管的账号和它在手机上看得到的一样（会话经同一台中转服务器的）；这台机器上会装一个登录以后自己起来的后台进程等它来（和远程启动是同一个）。只给能看和操作这台机器的手机（`incoming` 是 `control`、`peers[].web`），不是的 cca 不问、直接 `fail`。同意只对这一台有效；关掉（`manage off`）不用同意 | no |
| `remote_share` | 给 Team 外面的链接：`<会话的 id>:link`；让 Team 里的设备操作：`<会话的 id>:<设备的编号,…>:control`（编号照命令行的先后用 `,` 连起来） | `cca remote share`（新加的，9.7）：把这台机器上的一个会话共享给别人。给 Team 外面的人一个只能看的链接（`--link`）、让 Team 里的设备操作会话（`--control`：等于能在这台机器上用这个账号让会话里的工具执行命令）都问；给 Team 里的设备只能看的不问。`detail` 开头是这个会话的那一行，说对方看得到什么、做得了什么、多久、怎么停；让 Team 里的设备操作的最后写着各台的核对码（就是设备的编号：名单是 Team 的服务器说的，要紧的时候和对方对一下，对方运行 `cca remote share` 看得到自己的）。同意只对这一个会话、这几台、这一种有效。手机上的远程管理共享的也问它（经启动器交给手机） | no |
| `team_leave` | Team 的编号（32 个十六进制字符） | `cca team leave`（这台设备是成员）：服务器上移除这台设备，这台设备上这个 Team 的配置都删掉；以后要再加入要管理员重新发邀请 | no |
| `team_delete` | Team 的编号 | `cca team leave`（这台设备是管理员）：删除这个 Team——部署过同步服务器的先经 SSH 卸掉它（`detail` 说登录哪台（端口、部署时写的私钥：App 里删除照它登录）、删掉哪个目录；没记下部署到哪的照部署的默认猜，也说怎么写清楚），这台设备上就没有这个 Team 的根密钥了，这个 Team 再没有谁能邀请、移除设备、改配置（别的设备照旧用着手里的配置）。App 里是提问会话（「删掉这个 Team…」，4.14），当场问 | no |
| `team_admin_add` | 设备在 Team 里的编号 | `cca team admin add`（3.6.15 起，只有建 Team 的设备能）：让这台设备也当管理员：它拿到这个 Team 的全部设置（各台设备的配置的密钥、节点的密码），能邀请、移除设备、改账号和节点；收回以后它已经看过的收不回来 | no |
| `team_admin_remove` | 设备在 Team 里的编号 | `cca team admin remove`（3.6.15 起）：收回它的管理员身份：服务器不再认它，管理员共用的密钥换一把、各台设备的配置重新发布；它已经看过的节点密码收不回来，要紧的话换掉 | no |
| `team_revoke` | 设备在 Team 里的编号（16 个十六进制字符） | `cca team revoke`：管理员移除一台设备（或者撤回还没用掉的邀请）：服务器就此不认它的密钥，给它的配置、它同步过的折合金额删掉（3.6.6 起），管理员这边也不再列它；它已经拿到的节点凭证收不回来 | no |
| `team_entry_rm` | Team 的编号和入口的地址（`<编号>:<主机:端口>`） | `cca team entry <Team> rm <入口>`（新加的，只有建 Team 的设备能）：去掉这个 Team 的一个入口（4.14）：服务器不再认它转来的连接，各台设备同步到新的配置以后不再经它走，只连得上它、连不上服务器的设备从此同步不到配置、接不了远程会话。`detail` 另说那台机器上的程序怎么办：这台设备经 SSH 装的，接着登录哪台（端口、装的时候写的私钥）、卸掉哪个目录；带 `--keep`、不是这台设备装的，说留着、怎么自己卸载。App 里是提问会话（「去掉…」，4.14），当场问 | no |
| `team_config` | Team 的编号和这份文件的摘要（`<编号>:<文件的 SHA-256 前 16 位>`） | `cca team import <Team> <文件>`、`cca team edit`（3.6.14 起）：照文件整份换掉这个 Team 的配置（账号走哪个节点、别名、锁定别名、安装客户端用的节点、信任的转发中转、节点的定义），再发布给各台设备。`detail` 是会改的几项，一项一句（「。」结尾），有提醒时最后是「注意：」和提醒（走的节点这份配置里没有定义、这台设备上也没有，新的定义和这台设备上已有的节点同名，`cca team edit` 打开以后配置在别处改过）。终端里问之前先一行一项打出来。同意以后、带着同意重跑之前文件又改过的话范围对不上，cca 照新的内容再发一次 consent（App 再问一次） | yes；要去掉账号时 no |
| `ios_import` | Team 的编号和它写的那几项的摘要（`<编号>:<16 位十六进制>`） | 用一个 Team 写好的 iOS 登录设置（4.1.13 起，4.15「用 Team 的设置」）：`cca ios import`，以及登录（`login --ios`）、`ios test` 时那个账号要先经它的设备解析程序、这台设备上还没同意过的。要同意的是两样，`detail` 都说清楚：让 cca 在这台设备上运行它的 `resolver`（路径是 Team 的管理员写的；换了路径再问一次；它在手机接着的那台 Mac 上的（`resolver_over_ssh`）不问）；去掉这台设备上自己配的几项、改照它的（各个账号单独绑定的手机不变）。管理员又改过的话范围对不上，cca 照新的内容再发一次 consent（App 再问一次）。不同意就什么都不改，登录、测试也不往下走 | 要运行它的程序时 no；只是去掉自己配的 yes |
| `team_ios_key` | Team 的编号和私钥的指纹（`<编号>:SHA256:…`） | `cca team ios <Team> --host`、`--from-here`、`--ssh-key <私钥文件>`（4.1.19 起，管理员；4.14「登录用的 iPhone」）：把登录手机接着的那台 Mac 用的 SSH 私钥放进 Team 的配置。拿到这个 Team 的账号的每台设备都会有它，能用它登录那台 Mac，不只是操控手机；以后移除一台设备收不回来，`detail` 都说清楚（连同指纹、是哪台 Mac）。只在换上一把新的时问，还是原来那一把的不问 | no |
| `team_forwarders` | Team 的编号和改完以后整份名单的摘要（`<编号>:<摘要>`：给每个账号的域名排好序一行一个，3.8.0 起再接上单独给账号的「邮箱 域名」一行一个（照邮箱、域名排好），最后不带换行，它的 SHA-256 前 16 位；没有单独给账号的时候就是给每个账号的那几行） | `cca team forwarder <Team> [<账号>] <域名…>`、`cca team import`（3.7.11 起，管理员）：让这个 Team 给的账号（3.8.1 起三种工具的，以前只有 Claude 的；写了账号的只是这一个，3.8.0 起）在每台拿到它们的设备上信任这些转发中转（4.11）——经它们转来、标注来自 Anthropic（ChatGPT 的是 OpenAI，Antigravity 的是 Google）的登录邮件也会认，没有密码学依据；别名一旦泄露，知道的人能经中转发来伪造的登录邮件。各台设备上关不掉。只在比现在宽（给每个账号的、单独给哪个账号的多了它原来盖不住的域名）时问，`question` 说的是宽了的那几份（像「确定让「书房组」给的账号 alice@example.com 信任转发中转 c.example.org？（不安全，见说明）」；3.8.0 说的是「给的 Claude 账号」）；`import` 先问 `team_config`，同意了再问它（App 把两次的授权一起带上重跑） | no |
| `cost_hook` | 空 | `cca cost hook on`（3.5）：在共享的 `~/.claude/settings.json` 里加一条 SessionStart hook，Claude App 里的 Code 会话开始时运行 cca，记下会话 id 和 App 登录的账号（不读对话的内容），折合金额按它算；命令行里的会话不受影响。`detail` 里说怎么去掉 | yes |
| `settings_fix` | 这次要改的摘要（16 位十六进制：文件、原文的摘要和要去掉的几项，文件变了就对不上） | `cca settings fix`：先把共享的 `~/.claude/settings.json`（`settings.local.json`）整份备份在旁边，再只去掉会盖掉各账号设置的几项（第三方 API、代理、云厂商开关、账号目录这类，连同官方账号用不了的模型名）；`cca agy settings fix`：同样先备份共享的 `~/.gemini/antigravity-cli/settings.json`，再只去掉 Google Cloud 项目那几项（`gcp`）。App 不运行这条命令，在终端里问 | yes |
| `swarm` | 圈定的账号和上限的摘要（16 个十六进制字符：上限和排好的「工具 TAB 账号的编号」一行行，SHA-256 的前 16 位；圈的先后不同也是同一个） | `cca [codex] swarm @领队 --allow 工具:账号,… [--max N]`（9.6）：开一次多账号协作——这个会话当领队，cca 给它一组工具（MCP），它用圈定的账号开队员：每个队员是那个账号完整的会话（它自己的登录、出口、额度），在仓库的 `.cca-swarm/` 下自己的 git worktree 和分支里改文件，跑命令等用户接进它的会话里确认；领队退出时队员一起结束。`detail` 说队员在哪改（不在 git 仓库里时说队员和领队在同一个文件夹里改）、最多同时开几个、能用哪几个账号。同意只对这一次（这些账号、这个上限）有效。App 把开协作交给终端（9.6），在终端里问 | yes |
| `swarm_stop` | 协作的编号（16 个十六进制字符）；只结束一个队员时是 `<编号>:<队员的名字>` | `cca swarm stop <协作> [队员]`（9.6）：结束整个协作（全部队员；领队在远程会话里时也结束它）或者一个队员，等于关掉它们的终端：正在做的那一步会中断；worktree、分支和对话都留着。`detail` 开头是这次协作的那一句（编号、进行中还是已结束、领队、文件夹、还算数的队员）。同意只对这一次协作（这一个队员）有效 | no |
| `swarm_clean` | 协作的编号 | `cca swarm clean <协作>`（9.6）：清掉结束了的协作留下的：没有没提交的改动的 worktree 删掉（被 .gitignore 忽略的文件一起删），分支上的提交别的分支都有了的（没有新提交的、已经合进去的）删掉；还有没合进去的分支留着，会丢东西的 worktree（没提交的改动、子模块里没推送的提交、里面还开着程序）整个留着；都清干净了记录也删掉。还在进行的不清（cca 直接 `fail`） | yes |

| `schedule_drop` | 运行的编号（16 个十六进制字符） | `cca schedule drop <运行>`（9.8）：不要定时任务这一次的改动：它的分支（和还在的 worktree）删掉，找不回来。`detail` 开头是哪个任务的哪一次、改了几个文件、在哪个分支。你正在用的分支和工作区不动。同意只对这一次运行有效 | no |

- `grant` 是 `item:scope`（scope 为空时就是 `item`），App 原样回传，不要自己拼。范围对不上的授权不算（同意了重载 OpenClash，不等于同意重载 ShellCrash；
  同意了用某个 IP 启动，换了 IP 要重新问）。
- 对话框只用事件里的 `title`、`question`、`detail`、`severity`、`default`、`choices`、`refuse`。
- `choices`（4.1.0 起，同意的办法不止一种的才有：现在是 `exit_mismatch`）：`[{"grant": "exit_mismatch.follow:…", "label": "用出口的时区打开，以后都这样"}, …]`，一种一个按钮，用户选哪种就
  回传哪种的 `grant`；`refuse` 是不同意的那个按钮上的字（「不打开」），它是默认的。外面的 `grant` 是平常的那种同意，也在 `choices` 里：不认 `choices` 的旧 App 照它问是 / 否。
- 授权只在这一次操作（连同它的重跑）里有效，不保存、不用于别的操作。
- 3.6.0 以前还有 `policy_off`（范围 `all`：`cca policy off` 关掉维护者的共享，4.12），3.6.0 去掉了。

### 4.3 App 的重跑流程

1. 用新的 `CCA_EVENTS` 文件和到目前为止同意过的授权运行命令（第一次没有授权）。
2. 退出码 0：成功（没用上的 `consent` 事件忽略）。
3. 退出码非 0 且有还没授权的 `consent`：逐个弹框；全部同意就把它们的 `grant`（有 `choices` 的是选的那一种的）加进去回到 1；有一个不同意就停下，显示“没有同意，没有做任何改动”（不是错误）。
4. 退出码非 0 且有 `terminal`：提示“需要在终端里完成”，按钮【在终端里运行】【复制命令】【取消】。
5. 否则失败：显示最后一条 `fail` 的 `message`（按 `code` 给补救按钮，例如 `port_closed` → 同步路由器，`table_invalid` → 在终端里 `cca edit`），
   stderr 的最后几行放在“详情”里。
6. 最多重跑 3 轮；同意过的（看事件外面的 `grant`，选的是哪一种都算）被再次要求就停下（防止死循环）。

### 4.4 改别名：`cca [codex] rename KEY 新别名`

- 只换账号表里的键（值和顺序都不变）：官方账号按邮箱、第三方 API 账号按 `id` 认，账号目录、登录、浏览器资料、端口、“上次使用”都不变，
  路由器的同步摘要也不变（不用同步）；`~/Applications` 里的启动器跟着改名。不交互、不联网。
- 新别名写 `-` 去掉别名，只留邮箱（第三方 API 账号必须有别名）。别名的规则由 cca 判断（最多 12 个汉字或 24 个字母，不能有空格、引号、
  括号、反斜杠或 @，同一个工具里不能重名），App 不自己判断。
- 别名是 Team 给的、那个 Team 的管理员锁定了别名的（账号的 `alias_locked`）改不了：`alias_locked`。
- 成功：退出码 0，stdout 只有一行新的键（App 选中它）。不行：退出码非 0，`fail` 事件的 `code` 是 `alias_invalid`、`alias_locked` 或 `account_missing`，
  `message` 是给人看的原因（App 显示在改名的弹层里，弹层不关）。
- **恢复默认别名**（3.8.6 起）：`cca [codex|agy] rename KEY --team [Team]` 改回 Team 给的别名（账号的 `team_aliases` 里的一个），记下用的是哪个 Team 的：
  以后照它（那个 Team 的管理员改了别名跟着改，在几个 Team 里的不再照加入的先后，锁定也照它；这台设备是那个 Team 的管理员也跟）；在这台设备上自己改了别名
  （`rename KEY 新别名`）就不再跟，又照加入的先后。先加入的 Team 锁定了别名时只能用它给的。`Team` 写编号（App 写 `team_aliases[].team`）、名字或者
  编号的开头；没写、又有几个 Team 给了它别名时问（提问会话的 `alias.team`，默认是现在照的那个；不是提问会话、终端也没有时就是它），只有一个时不问。
  成功：退出码 0，stdout 只有一行新的键（别名本来就是它给的也一样：键不变，只是记下以后跟着它），`result` 的 `alias_reset`（带 `key`）。不行：退出码非 0，
  `fail` 的 `alias_no_team`（没有 Team 给它别名、这个 Team 没给它、没有这个 Team）、`alias_locked`（先加入的 Team 锁定了别名）、`alias_invalid`
  （Team 给的别名和这台设备上别的账号的重了：先给那个账号换个别名）或 `account_missing`。所有账号一起改回是 `cca team reset-aliases`（4.14）。

### 4.4a 时区跟出口：`cca [codex|agy] tz KEY [on|off]`（3.9.3 起）

- 开关一个官方账号的「时区跟出口」（2.2 账号的 `exit_tz`、`can.exit_tz`）。新加的账号默认开；`off` 把账号记进这个工具的 `exit_tz_off`，`on` 去掉。不交互、不联网、不用同意。
  对不上时选过的「以后不再问」（4.2 的 `exit_mismatch`）这时不再算数：关着的、对不上的下次打开又会问。
- 3.9.12 起升级上来时（config.json 里还没有 `exit_tz_old_off`）已有的官方账号记进各自工具的 `exit_tz_off`，只做一次：之后自己打开的不会再被关掉；
  在那之前读的 `state`（只读）也已经照这样给。
- 只管以后打开的：开着的 Chrome、App 要退出后再经 cca 打开才换（cca 打开已经开着、时区不一样的实例时说一句，照样切到前面）。出口检测没给时区时这次用这台 Mac 的时区，说一句。
- 改好了：退出码 0，stdout 没有输出，`result` 的 `exit_tz`（带 `tool`、`key`），`message` 是给人看的那句话，App 原样显示、再读一次 `state`。
  不带 `on|off`：只在 stdout 说 `on` 或 `off`（没有事件）。退出码非 0 时 `fail` 的 `code`：`account_missing`（没有这个账号）、`unsupported`（第三方 API 账号）；写错了开关的没有 `code`。

### 4.4b 账号的浏览器：`cca [codex|agy] browser setup|config|kernel|backup|restore|export|import|push|pull|sync`（4.0.27 起）

每个官方账号的浏览器（启用了独立浏览器的是 CCA-Chromium，别的是这台 Mac 上的 Google Chrome，cca 用 `--user-data-dir` 开它）固定用账号目录里的一份资料，有个编号（2.2 账号的 `browser`）。都要 `can.browser`（macOS 上的官方账号）；
动资料的那几条（`backup`、`restore`、`export`、`import`、`push`、`pull`）都要先退出这个账号的浏览器（开着时 `fail` 的 `browser_open`；cca 拿着它的启动锁做，这中间不会打开它）。docs/dev/browser.md。

- `browser setup KEY`（新加的）：安装引导，给这个账号换上独立浏览器，提问会话：照 2.2 的 `setup`（用着 Google Chrome 的是 `offer`）从还差的那一步往下走，做过的跳过——下载安装浏览器（约 150 MB，进度在 stderr 的最新一行；还没有激活过的 Team 时先开免费版，什么都不问：一个 Team 都没有时 cca 自己建一个只在这台 Mac 上的「个人组」）、
  给这个账号启用（`enroll` 的先开免费版、把它放进只在这台 Mac 上的 Team）。名额没满时从头到尾什么都不问；满了、套餐到期了是 `browser.setup_full`、`browser.setup_swap`、`team.activate_code`。
  走完 `result` 的 `browser_setup`（带 `tool`、`key`）；本来就都好了也是它，什么都不问。没走完是 `fail`：`cancelled`、`browser_quota`（要请管理员做，或者移出的名额还没空出来）、`browser_setup`、下载那几个（`browser_download`……）、`team_…`。
  别的命令（`web`、`login`、`login-page`、`mail open`）要用这个账号的浏览器、现在打不开时（用着 Google Chrome 的打得开，不走这里）：提问会话里当场接着做（下载、占名额之前先问 `browser.kernel_install`、`browser.setup_slot`），不能问时 `fail` 的 `no_chrome` / `browser_quota`
  加一个 `terminal` 事件（`code` 是 `browser_setup`，`argv` 就是这条命令）：App 照它直接开安装引导，不走终端。绝不退回系统默认的浏览器。
- `browser config team|own KEY`（新加的）：这个账号的浏览器改用 Team 定的配置（`team`）、换回这台 Mac 自己原来的（`own`，2.2 的 `config.own_kept` 是 true 才有）。无交互命令，要同意（4.2 的 `browser_config`）；做完 `result` 的 `browser_config`，
  下次打开它的浏览器时生效，开着的窗口不受影响。没有能换的：`browser_config_none`。不带 `team`、`own` 时在终端里说现在是什么样的电脑、和 Team 的一样不一样（给人看，App 不用）。
- `browser config set KEY [--model 机型的编号|host] [--macos 版本]`（新加的，2.2 的 `config.pick` 不是 null 才给）：给这个账号的浏览器指定机型和 macOS 的版本（docs/dev/browser.md「指定机型和系统」）。App 不带那两样、跑成提问会话：先问机型（`browser.config_model`），再问这一款装得上的系统
  （`browser.config_os`）。改的是哪一份由 cca 定（2.2 的 `pick.team`），问的那几句里说清楚。带着机型或系统的（手机上的远程管理）是无交互命令，要同意（4.2 的 `browser_config`）；只写机型时系统不变，这一款装不上的换成它装得上的最新一版。做完 `result` 的 `browser_config`，下次打开时生效。
  4.1.6 起机型也可以是 `host`：这台 Mac 的真实硬件（过验证，docs/dev/browser.md「真实硬件」，默认的），不带 `--macos`（写了、读不出这台的硬件是 `browser_config_bad`），问的时候选了它不再问系统。
  不行的：`browser_config_bad`（没有这个机型、装不了这一版系统）、`browser_config_none`（用的是 Google Chrome）、`browser_quota`（这个月给这个账号换机型的次数用完了）、`team_…`（改 Team 的那一份时）。有哪些机型、系统：`browser config models`（给人看，App 不用）。
- `browser kernel auto on|off KEY`（新加的，2.2 的 `kernel` 不是 null 才给）：这个账号的浏览器跟不跟着自动更新内核。`off` 停在它上次打开时用的那一版，不再换；`on` 下次打开时用这台 Mac 上最新的那一版。只管这台 Mac，不交互、不联网、不用同意；做完 `result` 的 `browser_kernel`（带 `tool`、`key`）。
  用 Google Chrome 的：`browser_config_none`。新内核在后台怎么查、怎么装见 8 的「账号浏览器的内核」。
- `browser backup KEY`：把资料目录（缓存不算）复制一份进账号目录的 `browser-backups/`，每个账号留 `keep` 份。只存在这台 Mac 上，云端没有（往云端存的是 `browser sync now`、`browser push`）。不交互、不联网、不用同意。做完 `result` 的 `browser_backup`（带 `tool`、`key`），
  `message` 是给人看的那句话，App 原样显示、再读一次 `state`。资料目录是空的（还没打开过、也没从云端取下来过）：`fail` 的 `browser_empty`。
- `browser restore KEY [编号]`：用一份备份（`backups[].id`；不写是最新的那份）换掉现在的资料，现在的先自动备份一份。要同意（4.2 的 `browser_restore`，范围是账号和那一份备份）：
  App 弹窗问，同意了带着 `CCA_GRANT` 重跑。做完 `result` 的 `browser_restore`。没有这份备份：`fail` 的 `browser_none`。
- `browser export KEY 文件 [--force]`：把登录状态（Cookie）、Local Storage 和书签导出成用口令加密的文件（PBKDF2 + AES-256-GCM），
  在另一台 Mac 上导入同一个账号。提问会话（`browser.export`：口令和再输一遍，一页问完；太短、两遍不一样带着原因重问）。App 先用保存面板问存在哪（问过要不要换掉已有的，
  所以带 `--force`）。做完 `result` 的 `browser_export`。没有能用的浏览器：`no_chrome`；资料目录里没有登录状态：`browser_empty`；文件已经有了、没带 `--force`：`browser_exists`。
- `browser import [KEY] 文件`：导入另一台 Mac 导出的文件。提问会话：先问口令（`browser.pass`，不对的带着原因重问），打开看是哪个账号的、哪台设备什么时候导出的，再确认
  （`browser.import`），现在的先自动备份一份（`auto` 是 `import`），换上导出的那一份，资料的编号也换成那一份的（`from` 记着从哪来）。写了 KEY 时要是同一个账号（同一种工具、
  同一个邮箱，不是时 `browser_mismatch`）；不写时照文件里的邮箱找这个工具的账号（没有：`browser_no_account`，先加上这个账号）。App 先用打开面板选文件，从账号页点的带上 KEY。
  做完 `result` 的 `browser_import`。文件不是 cca 导出的：`browser_foreign`；是更新的 cca 导出的、这一版认不出：`browser_newer`。
- 退出码非 0 时 `fail` 的 `code` 另外还有：`account_missing`、`unsupported`（第三方 API 账号）、`browser_busy`（它的浏览器正在启动、查不了 Chrome 进程）、
  `browser_chrome`（后台的 Chrome 没起来、没读写成；打开浏览器时的是账号换了一种浏览器、登录状态没搬过来，先没打开，再打开一次会重新搬）、`browser_short`（口令不到 8 个字符：cca 先查过、带着原因重问，一般见不到）、`browser_pass`（口令不对，试了 5 次）、
  `cancelled`；`message` 是给人看的那句话，App 原样显示。
- `browser push [KEY]` / `browser pull [KEY] [版本]`（2.2 的 `cloud`：`save` 两样都给，`load` 只给 `pull`）：已加入启用了 `browser_service` 的 Team 且在 `browser_profiles` 配额槽位内的账号，用 Team 按账号授权隔离下发的 256-bit `browser_keys` 做端到端 `AES-256-GCM` 零知识加密同步/恢复（同 Team 内导出 `.ccab` 也默认免口令，加 `--passphrase` 才问口令）。`pull` 先问同意（4.2 的 `browser_pull`），现在的资料先留一份 `auto` 为 `pull` 的本机备份；做完 `result` 的 `browser_push`、`browser_pull`。超出免费版配额（`≤ 2 个免费 Team × ≤ 3 个独立 Profile`）：`browser_quota`；本机未获授该账号的 Team 密钥：`browser_team_key`；未激活云服务、免费版（没有云端备份）、套餐到期了还要存新的：`browser_no_cloud`（`message` 说怎么办）。以前存过的，换回免费版、到期以后照样取得回来。4.1.2 起 Team 给的账号只有建 Team 的设备 `push`（在云端单独留一份）：别的设备是 `team_owner`（它们只同步，2.2 的 `browser.owner` 是 false）。
- `browser sync on|off KEY`（4.1.1 起，2.2 的 `sync` 不是 null 才给）：这个账号的浏览器在这台 Mac 上自动和云端同步没有。只改这台 Mac 上的记录，不交互、不联网、不用同意；做完 `result` 的 `browser_sync`（带 `tool`、`key`），存不了云端的是 `browser_no_cloud`。
  `cca browser sync on|off --all`（没有工具的前缀，要 `hello.browser_sync`）：三种工具存得了云端的账号一起开、一起关，`result` 的 `browser_sync` 不带 `tool`、`key`。同步本身在后台做（`web`、`login` 这些打开浏览器以前换上新的一份，退出以后存上去），没有事件，看 2.2 的 `sync`。打开以前没问到云端、有新的一份却没换上时照样打开（用的还是这台 Mac 上的），`web` 的 `result` 的 `message` 最后说一句为什么（4.1.12 起，App 原样显示）。
  这台 Mac 上还没登录过的账号，浏览器的资料一开始就用云端的（4.1.17 起）：后台先取下来（没有事件，2.2 的 `browser` 跟着变），`web`、`login` 打开以前还没有的当场取。没取到的第一次不打开：退出码非 0，`fail` 是 `browser_cloud`，`message` 说为什么、再试一次会怎样；再来一次还是不行就照样打开，`result` 的 `message` 最后说打开是没登录的。
  `web` 没打开时最后一条 `fail` 总是具体的原因（4.1.17 起；以前后面还跟着一条笼统的 `open_failed`，App 显示的就是它）。
- `cca browser backup --all`（4.1.1 起，没有工具的前缀，要 `hello.browser_sync`）：三种工具这台管的（4.1.2 起：`browser.owner` 不是 false 的）、用过浏览器的账号一个个来：开着自动同步的先换上云端的新一份（和打开以前一样），再在这台 Mac 上备份一份、在云端单独留一份；关着自动同步的、用 Google Chrome 的只在这台 Mac 上备份；浏览器开着的跳过。
  不用同意，要跑完（见 1）。做完 `result` 的 `browser_backup_all`，`message` 说备份了几个、几个在云端也有了、几个开着；有的没备份成是 `fail` 的 `browser_backup_part`（别的照样做完了）。做完再读一次 `state`。
- `cca [codex|agy] browser sync now [KEY]`、`cca browser sync now --all`（4.1.2 起，要 `hello.browser_sync_now`）：账号的「立即同步」、「全部同步」，每台设备都能做：存得了云端、开着自动同步的账号现在就和云端同步一遍——先换上别的设备存的新一份（和打开以前一样），
  再把这台的存上去（自动存的那一份）；浏览器开着的只存不换，关着自动同步的不动。不用同意，要跑完（见 1）。做完 `result` 的 `browser_sync_now`，`message` 说同步好了几个、几个还没在这台 Mac 上用过（4.1.12 起单独数，以前算在同步好了的里面）、几个开着、几个以别的设备存的为准、几个关着；
  有的没同步成是 `fail` 的 `browser_sync_part`（别的照样做完了）；一个存得了云端的都没有是 `browser_no_cloud`。做完再读一次 `state`。
  写了 KEY 的 `result` 带 `tool`、`key`，`message` 说这个账号做成了什么（存到云端了、换上了哪台设备的、云端已经是最新的、这台 Mac 上还没用过它没有要存的、关了自动同步没动它……，4.1.12 起；以前也是数几个、不带 `tool`、`key`），App 原样显示；云端新的一份没问到、没换上的也算没同步成。
- 不带子命令的 `cca browser [KEY]` 在终端里说用的是哪个浏览器、是什么样的电脑、有哪些备份，`cca browser list` 一个账号一行说所有账号的（给人看，App 不用）。

### 4.7 账号表的顺序：`cca [codex] reorder 账号…`

按这个顺序排账号表（没写到的账号接在后面，先后不变）。不交互、不输出，退出码 0 是成功。菜单、编号跟着变；端口池、路由器的摘要、启动器和头像的颜色
按调整之前的顺序（config.json 的 `order_base`，记账号目录名），不用同步路由器、不用重新加载本机 Clash。App 拖动账号、置顶之后写回：官方账号在前，第三方 API 账号在后，各组里和界面上一样（置顶的在前）。

### 4.8 请求维护者锁定节点（3.6.0 去掉了）

3.6.0 以前的 cca 有 `cca [codex] policy request 账号`：写一条给维护者运行的命令（`./policy.sh lock …`），请求把这个账号的节点锁进维护者的映射
（账号的 `can.policy_lock`），App 复制给用户。3.6.0 起维护者的映射去掉了，节点由 Team 的管理员在 Team 的配置里定（`cca team map`，4.14），
没有请求这一步：`can.policy_lock` 总是 false（2.2），App 不显示这个入口、不调这条命令。

### 4.9 定时拉维护者的映射（3.6.0 去掉了）

3.6.0 以前配置了维护者的映射（`state.config.policy.configured`）时 App 每小时运行一次 `cca policy pull --json`（成功时 stdout 一行 `kind` 是
`policy_pull` 的文档，拉不到是 `fail` 的 `policy_unavailable`），节点分流页、账号的菜单里还有「拉取映射」。3.6.0 起去掉了：`config.policy`
总是关着的那一份（2.2），App 不再定时拉、不显示这些入口。Team 的配置由 cca 自己同步（启动时在后台；手动是 `cca team sync`，4.14）。

### 4.10 API key：`cca [codex] key KEY [--show | --forget]`

- 记下 / 更换（`cca [codex] key KEY`，不带参数）：提问会话（4.6，`key.secret`）。第三方 API 账号是换它启动要用的 key；官方账号是**记一把备查**的
  （比如控制台里建的 key：存进这台 Mac 的钥匙串，cca 绝不拿它登录或启动这个账号）。存好后 `result` 是 `key_saved`。
- 显示 / 复制（`--show`）：stdout **原样**是 key（不换行、没有别的字）；第三方 API 账号和启动时取的一样（账号表的 `key` 字段优先，再是钥匙串里
  这个服务商的）。**只经内存里的管道读**（不能接到文件，见 1），读完马上丢：不放进被观察的状态、不进提示、不进读屏、不进日志。
  没有：退出码 1，`fail` 的 `code` 是 `key_missing`；钥匙串读不了：`keychain_unavailable`。App 复制时自己写剪贴板：标成机密
  （`org.nspasteboard.ConcealedType`，剪贴板管理器不记），60 秒后剪贴板还是它就清掉，退出 App 前也清。
- 删除（`--forget`，只给官方账号）：要同意（4.2 的 `key_forget`，默认不删），删好是 `result` 的 `key_forgotten`；第三方 API 账号的 key 启动要用，
  不在这里删（`fail` 的 `api_account`）。删除账号（`rm`）、`restore` 时 cca 一起删（只删这台 Mac 上的）。
- 同步（官方账号记下的那一把，`api_key.shared` 为 true 的账号）：Team 给的 Claude、ChatGPT 官方账号、开着设备统计时，在一台设备上记下、换掉、
  删掉（`--forget`），cca 经那个 Team 的服务器同步给登录了这个账号的其他设备：服务器只存密文，密钥由 Team 的配置里的盐、邮箱和账号的登录身份派生，
  只有登录过这个账号的设备解得开；新的胜出。什么时候同步由 cca 定（记下、删掉后马上，之后 `usage`、`devices` 时顺带，最多 10 分钟一次），
  同步来的 key 写进这台 Mac 的钥匙串和 config.json，App 收到 config.json 变了的刷新提示后重新读 `state` 就看得到（`from_device`）；
  这台 Mac 上还没有、点「显示」「复制」时 `--show` 先同步一次再读。App 不做别的，同步不了的原因照 `sync_error` 说。

### 4.5 重置额度：`cca codex reset KEY --json`

ChatGPT 账号（Codex 的官方账号）有重置机会时（`usage` 里 `reset_credits.availableCount > 0`），用掉一次就把 5 小时和每周的用量清零
（codex 里 `/usage` 的 Redeem reset）。和 `usage` 一样经账号自己的出口：

1. 先查一次还能重置几次（顺便存下用量）。没有机会了：`fail` 的 `no_reset_credit`；codex 太旧（不给次数、没有这个接口）：`reset_unsupported`；
   查不了时按原因：`not_logged_in` | `login_mismatch` | `local_unavailable` | `port_closed` | `region_restricted` | `no_exit_ip` | `error`。
2. 有机会：要同意（`consent`，`reset_credit:<账号目录名>`，默认不同意；`detail` 写着用掉哪一次、还剩几次），App 弹框同意后带上授权重跑。
   这条命令一旦开始就要跑完（见 1）：同意之后就会用掉一次。
3. 用掉最早过期的那一次（没有明细时由 OpenAI 挑），重置了就再读一次用量。stdout 输出：

```json
{"version": 1, "kind": "reset", "tool": "codex", "generated_epoch": 1794042060.0, "key": "frank@example.com",
 "outcome": "reset", "message": "已重置 frank@example.com 的额度（现在 5h 0% · 周 0%）", "usage": { "…3.1 的用量条目，重置后的…" }}
```

- `outcome`：`reset`（重置了）| `already_redeemed`（这一次早就重置过了，也算成了）| `nothing_to_reset`（用量还不需要重置，**没有扣次数**）；
  这三种退出码 0。`no_credit`（这一次已经不能用了）不输出文档：`fail` 的 `no_reset_credit`，退出码 1。已经请求重置、结果却不知道
  （超时、codex 出错）：`fail` 的 `error`，`message` 说可能已经用掉了一次、刷新用量看看。
- `usage` 是重置后的用量（读不到为 null：App 自己再刷新一次用量）；`message` 是给人看的一句话，App 照着提示。
  重置前后读到的用量都记进每周用量（2.2 的 `usage_weeks`）：这一周算中间重置过一次，重置前用掉的照样算进这一周。

### 4.6 提问会话：在 App 里问完的流程

添加账号这类要问好几个问题的命令，App 和命令行用**同一份流程、同一套校验**：一个 cca 进程跑完整条流程，每问一页就发一条 `ask` 事件，App 把这一页
显示成控件，答案写回管道。分支、默认值、校验都在 cca 里，App 里没有问题的文案和规则；cca 新增提问时 App 自动显示。

- 版本：`hello.prompt`（现在是 1）。没有这个字段、或者版本不认识：不开提问会话，走终端交接（6）。配置路由器、配置本机 Clash、账号表的表单另外要 `hello.forms`（现在是 1）：旧版 cca 这几条问的是终端里的那一套（比如 SSH 密码要在终端里输），没有这个字段时走终端。
- 怎么运行：和平时一样（stdin 接 `/dev/null`、自己一个会话、`CCA_EVENTS`），多两样：设 `CCA_PROMPT=1`；**fd 3 接答案管道的读端**。stdout / stderr 接文件
  （App 退出时 cca 不会被 SIGPIPE 杀掉），不限时。只给下面表里的流程用，不要给 `app`、`web`、`billing`、`limit-resets`、`usage`、`check`（`web` 只有一种例外：账号专属的浏览器还没准备好，2.2 的 `browser.setup`；一步步弄好了接着打开，不顺带登录）。
- `CCA_PROMPT=1`、`CCA_EVENTS`、fd 3 三样都有，cca 才进提问会话；缺一样就和平时的非交互一样（比如要终端的命令直接报错）。
- 同意（4.2）在提问会话里当场问，不用带 `CCA_GRANT` 重跑。

```jsonl
{"v":1,"ev":"ask","seq":1,"q":"add.basic","title":"添加 Claude 账号","message":"","fields":[{"id":"email","kind":"text","label":"登录邮箱","default":"","value":"","error":"","hint":"…","optional":false},{"id":"alias","kind":"text","label":"别名（可选）","default":"","value":"","error":"","hint":"…","optional":true}]}
```

- `seq`：这个事件文件里的第几页，答案要带上（重复点击发出来的旧答案序号对不上，cca 丢掉）。
- `q`：题号，全局唯一（下面的映射表）。App 不靠它决定显示什么：不认识的题号照样按字段显示。
- `title`、`message`：页标题和说明，可以为空。
- `fields[]`：这一页的字段。`id`（答案要带上）、`kind`、`label`、`default`、`value`（重问时上次填的，**密文永远是空的**）、`error`（上次的答案为什么不行，显示在输入框下面）、
  `hint`、`optional`，以及下表里各类型自己的。

| `kind` | 控件 | 答案 | 另外的字段 |
|---|---|---|---|
| `text` | 输入框 | 文字（一行） | |
| `secret` | 密文框 | 文字（一行），不回显、不重填 | |
| `choice` | 单选 | 选中项的 `value`；`optional` 时可以空着（“不选”的说法在 `skip`） | `options: [{value, label, note}]`，`default` 是预选项的 `value` |
| `multi` | 多选 | 选中项的 `value`，空格隔开 | `options`、`min`（至少选几个） |
| `confirm` | 是 / 否两个按钮（一页只有它） | `y` / `n` | `detail`、`severity`；`default` 是回车时的答案 |
| `code` | 只显示的一段文字（`value`），带“复制”。一行的短文字（配对码）App 放大居中，多行的小字、能滚动 | 不用回答（不写答案） | |
| `qr` | 只显示的一个链接（`value`）：App 画成二维码（手机上的 cca App 扫），下面写着链接，带“复制”。只有和手机配对那一页（`remote.pair_web`）用，要 `hello.remote_web`：cca 只在 `remote pair --web` 里发它，旧版 App 不会调这条命令 | 不用回答（不写答案） | |

字段还可以带：`section`（分组的小标题，相邻的同一组放在一起）、`style`（`choice` 写 `menu` 时是一行里的弹出菜单，字段多的表单用；选中只有一个选项时只显示它）。页面还可以带 `submit`（提交按钮的说法，空的是“继续”）。这几个都是新加的，旧版 App 忽略它们照样能显示。

答案：每个字段一行 `<seq> <字段 id> <值>\n`（只有一个字段的页，字段 id 就是 `v`），按 `fields` 的顺序写进 fd 3；值里不能有换行。字段都是 `code`、`qr` 的一页没有要回答的
（`remote.pair`、`remote.pair_web`：cca 在等另一台机器、手机输入配对码，等到了自己收场）：App 只给「取消」（关掉答案管道），不给「继续」、什么都不写。一页的字段对不上（id 不对）时 cca 按取消处理，免得把值放错地方。
App 只拦空着的必填项，别的校验都是 cca 做的：不合格时同一个 `q` 带着 `error` 和已填的值再发一条 `ask`。

- 一页还没回答时，cca 也可能自己发新的一页（边等边干活的页：状态变了带着新的说明再发一页，等到了直接发下一页；3.6.0 以前等维护者加公钥的那一页
  `onboard.policy` 是这样，现在的 cca 没有这样的页，App 照样支持）：
  App 照常换成新的这一页；还没交答案时来的是同一题（题号相同），用户已经改了的选择留着（新的一页上还能选的才算），别的题、交了答案之后的重问照 cca 给的值。
  只是换了说明再发的同一题（题号、字段、选项都不变），换页前发出的答案 cca 照样认；别的旧答案序号对不上，cca 丢掉。
- 取消：App 关掉答案管道。cca 读到 EOF 就发 `fail cancelled` 然后退出（SIGTERM），**绝不当成回车取默认值**（默认“是”的确认不能因为 App 退出就被同意了）。App 崩溃、退出时同样。
  在 iOS 设备上登录的（参数里有 `--ios`）等 cca 退出了才算取消完：它退出以前在给手机锁屏、收尾，这个账号还在忙。
- 显示不了的一页（字段类型不认识、选择题没有选项）：App 关掉管道，失败页上有“改在终端里完成”，不能漏掉问题。
- 等待（cca 在干活，没在问）：App 显示 stderr 最新的一行，原样显示，不解析。超过 30 秒没结束时给“停止”按钮（给进程组发 SIGTERM，3 秒后还在就 SIGKILL；在 iOS 设备上登录的，参数里有 `--ios`，“停止”一直都在；cca 给手机锁屏、收完尾才退出，App 等着它，11 分钟后才 SIGKILL；停的那一下正好做完的，退出码是 0，照做完算）。
- 结束：退出码 0：做完了（有 `result` 事件时显示它的 `message`，带 `key` 时选中这个账号；没有 `result` 表示用户选了不做）；退出码 0 但有 `fail` 事件：做完了，要提醒（比如路由器没同步成）。
  退出码非 0：有 `terminal` 事件就走终端交接，否则显示最后一条 `fail`。
- 密钥（`secret` 字段）只经答案管道：不进命令行、环境变量、事件文件、输出文件。cca 读进没有 export 的变量，校验和存储都经管道给辅助程序；错误文案是固定的，不回显输入。
  App 里密文不放进被观察的状态，交出去马上清掉。**第三方 API 的 key 会短暂经过 App 的内存**（这是用户选的：比终端里输入方便，换来这一点暴露面）。

题号（提问）和控件的对应（`cca` 里新加一个提问时要写进这张表，回归的 lint 守着）：

| 题号 | 命令 | 控件 | 问什么 |
|---|---|---|---|
| `onboard.team` | `_onboard`（配置向导的「加入 Team」，一般是第 1 步） | `confirm`（默认否） | 有没有 Team 的邀请链接（`detail` 说 Team 是什么：管理员定好账号和出口节点、给每台设备发邀请）。答有接着 `team.join`（可以留空：先不加入；加入没成不耽误向导做完：原因是 `fail` 事件，最后的 `result` 还是 `onboarded`）；答没有（默认）直接到下一步。已经在 Team 里时不问 |
| `hub.deploy` | `team deploy <Team>`（App 里，不写服务器）；`team entry <Team> add`（新加的，App 里不写机器：这个 Team 的入口装到哪台，标题、说明说的是入口，地址那一栏叫「机器地址」、不预填，SSH 用户预填 root、端口 22；写的是这台设备装过的那台——入口那一行的「更新…」——也问这一页，预填它；登录不上、认不认密码、加公钥和部署一样往下问） | `text` ×3 | 这个 Team 的同步服务器部署到哪（标题、说明里说的是哪个 Team）：服务器地址（校验 host；部署时记下了装到哪台的预填它，没记下、Team 接着服务器时预填它的地址；`message` 说是更新，填别的是搬过去，记下了私钥的还说照哪把登录）、SSH 用户（校验 sshuser，`optional`：空着照 ssh 的配置；预填记下的，记下的没写用户时是空的；没记下的 root）、SSH 端口（校验 port，预填记下的，没有是 22）。填完 cca 先查登录得上不（什么都不装；填的就是记下的那台时照部署时写的私钥，App 里没法写 `-i`）：连不上（地址、端口不对……）带着 ssh 说的原因重问；这台设备的密钥（记下的私钥）登录不了、服务器认密码时接着问 `hub.password`；不认这台设备的密钥又不让用密码时接着 `hub.pubkey`（照记下的私钥登录的不问，是 `fail` 的 `hub_ssh`，原因里说不认哪把私钥）；主机密钥和记下的不一样是 `fail` 的 `hub_ssh`。题号、原因码里的 `hub` 是 3.5.2 部署自己的同步服务器（`hub deploy`）时起的，照旧 |
| `hub.password` | `team deploy <Team>`（App 里）；`team leave <Team>`（App 里删除 Team：卸载它的同步服务器时）；`team entry <Team> add` / `rm`（新加的：装、卸入口时） | `secret` | 服务器的 SSH 密码（这台设备的密钥登录不了时）：只用在这一次部署（卸载）（经 `SSH_ASKPASS` 交给 ssh，不进命令行、环境变量、事件），不保存，也不在服务器上留下公钥；不对时带着原因重问，最多问三次（第三次还不对：部署时是 `fail` 的 `hub_ssh`，卸载时接着问 `team.keep_server`；错得太多，服务器上的 fail2ban 这类会封这个地址）。不让 root 用密码登录的服务器，密码对了也说不对（这边分不出来）：用户是 root 时原因里提醒换成能免密码 sudo 的用户 |
| `hub.pubkey` | `team deploy <Team>`、`team leave <Team>`、`team entry <Team> add` / `rm`（App 里；「在终端里部署」「在终端里卸载」交给终端的命令照是哪一种） | `code`、`choice` | 服务器只认 SSH 密钥、不认这台设备的（不让用密码）：有密钥时 `cmd`（`code`：在服务器上运行的那一行，把这台设备的公钥加进 `~/.ssh/authorized_keys`）和 `next`（`retry` 加好了，再试 / `terminal` 在终端里部署（卸载））；再试还不认时带着原因（`cmd` 的 `error`）重问，这回认密码了接着 `hub.password`。还没有密钥时只有 `next`（`keygen` 生成一把 `~/.ssh/id_ed25519`，ed25519、没有密码，生成了再问这一页 / `terminal`）。选 `terminal`：`terminal` 事件（`code` 是 `hub_deploy`，`argv` 带上服务器和端口），退出码非 0。照部署时写的私钥（`-i`）登录（部署、删除时填的就是记下的那台）、服务器不认它的不问这一页（加这台设备的公钥没用）：部署是 `fail` 的 `hub_ssh`，删除接着 `team.keep_server`，原因里都说不认哪把私钥 |
| `team.keep_server` | `team leave <Team>`（管理员删除 Team：同意以后，卸载它的同步服务器没成时） | `confirm`（默认否，`severity` 是 `warn`） | 仍然删掉这个 Team 吗、服务器上的服务留着：`detail` 说为什么没卸成（SSH 登录不上、那个目录里没装、装着别的 Team 的……）和服务器上怎么自己卸载（`sudo sh cca-hub-install.sh --uninstall --dir 目录`）。答是：删掉这台设备上的（`result` 的 `team_left`）；答否（默认）：什么都不删，按取消收场（`fail` 的 `cancelled`）。终端里没人能答时不删，原因里说确定只删这台设备上的就加 `--keep-server` |
| `hub.platform` | `team hosted <Team>`（没写平台时；App 不调这条命令，一般在终端里问） | `choice` | 部署到哪个托管平台：`railway`（海外的，要它的账号和命令行工具）/ `sealos`（国内的，要实名，在网页上填表单）。取消就是不部署。**从这一版起不再问**（只剩 Railway：没写平台就是它，写 `sealos` 是 `fail` 的 `team_usage`）；这一行留着给以前的版本 |
| `team.entry_use` | `team entry <Team> use`（新加的，App 里不写地址） | `text` | 手动添加入口地址：这台设备连不上这个 Team 的服务器、手里的配置里又还没有入口时，填管理员告诉的入口地址（`https://地址:端口`）。cca 先经它问一次服务器（证书照这个 Team 钉住的那张核对），通了才记下、马上同步一次配置，成了 `result` 的 `team_entry_used`；地址写得不对、经它连不上服务器、证书对不上时带着原因重问 |
| `team.new` | `team new`（App 里，不写名字） | `text` | 新建 Team：名字（校验 teamname：1～64 个字符，不能有控制字符）。建在这台设备上（它是管理员），接着问 `team.accounts`（这台设备上没有能放的账号时不问），成了 `result` 的 `team_created`（`message` 说放进了几个账号），接着要部署它的同步服务器 |
| `team.accounts` | `team new`（没写 `--accounts` 时） | `multi`（`optional`，`min` 是 0） | 这台设备上哪些账号连同现在走的节点、别名放进新建的 Team：每个选项是一个账号（`label` 是工具、别名和邮箱，`note` 是走哪个节点、已经在哪个 Team 里），只列能放的（自己加的官方账号，和这台设备当管理员的别的 Team 里的）。自己加的预先选好：写在 `value` 里、`default` 是空的（都不勾交上来是空的答案：一个都不放）。页上有 `submit`（「新建」）。3.5.5 起；以前的 cca 新建时不问，建的是空的 Team |
| `team.join` | `team join` | `secret` | Team 的邀请链接（`cca-team1.` 开头的一行：管理员发给这台设备的，一个邀请只能加入一台设备）。链接不对（少了一截、不是邀请链接）、服务器不认、过期了、用过了（`team_link`、`team_denied`、`team_expired`、`team_used`）时带着原因（`error`）重问。配置向导、终端里的安装（`onboard.team`、`install.team` 答有）问的这一页是可选的（`optional`）：留空交上来是先不加入，接着往下做 |
| `team.mail` | `team mail <Team> <账号> [<Gmail 地址>]`、`team mail <Team> --default [<Gmail 地址>]`（4.1.17 起）（App 里） | `text`、`secret` | 管理员给 Team 的账号（3.8.1 起三种工具的，以前只有 Claude 的）设收登录邮件的 Gmail，或者设默认的那个（一页问完，4.14「收登录邮件的 Gmail」）：Gmail 地址（校验 gmail，预填写了的、现在的）、它的应用专用密码（校验 `any`，Gmail 的密码带空格）。cca 登录一次核对过才存、发布；Gmail 不认密码、地址不对时带着原因重问，连不上是 `fail` 的 `mail_connect` |
| `team.mail_address` | `team mail`（终端） | `text` | 终端流程：收登录邮件的 Gmail 地址（预填现在的；地址不对时重问）。App 里用 `team.mail` 一页问完 |
| `team.mail_password` | `team mail`（终端） | `secret` | 终端流程：这个 Gmail 的应用专用密码（cca 登录一次核对过才存；Gmail 不认时重问）。只经答案管道 |
| `team.password` | `team password <Team> <工具:邮箱>`（App 里） | `secret`、`secret` | 管理员给 Team 的 ChatGPT、Gemini 账号设登录密码（3.8.9 起，一页问完，4.14「登录密码」）：登录密码（`pw`）、再输一遍（`pw2`），都校验 `any`。两遍不一样、密码的样子不对（空的、有换行这些控制字符、超过 256 个字节）时带着原因重问；cca 不登录核对，存上、发布 |
| `team.ios_device` | `team ios <Team> <账号>`（不写设备名） | `text` | 管理员给 Team 的账号指定在哪台 iPhone 上登录（4.1.11 起，4.14「登录用的 iPhone」）：Swipt 里的设备名（`device`，校验 `ios_device`，预填现在的）。样子不对（空的、有控制字符、用 `-` 开头、带着令牌的网址）时带着原因重问 |
| `team.ios_host` | `team ios <Team> --host` | `text` ×6（都可选） | 怎么连登录用的 iPhone（4.14「登录用的 iPhone」），和 `ios.setup` 一样的六项：控机 SSH 地址（`ssh`，校验 `ios_ssh`）、SSH 私钥（`ssh_key`，校验 `ios_key`：读得了、没有口令的 OpenSSH 私钥）、控机上的 Swipt 配置目录（`config_home`，校验 `ios_dir`，能写 `*`）、设备解析程序（`resolver`，校验 `ios_program`）、Device Hub 端口（`hub_port`，校验 `ios_hub_port`）、控机上的 Device Hub 令牌文件（`hub_token_file`，校验 `ios_token_file`）。私钥写的是**这台设备上**的文件，放进配置的是它的内容（4.1.19 起；以前写的是各台设备上的路径）：现在带着一把时预填它的指纹，不动就是不变，清空是去掉；现在写着路径的（以前的写法）空着，`hint` 里说是哪个路径，留空就不变。换上一把新的，接着问同意（`consent.team_ios_key`，4.2）。解析程序的路径要写全（`~/` 或 `/` 开头）；控机的地址也写了的，接着问它在哪台机器上（`team.ios_resolver`）。别的几项预填现在的，留空是不写（4.1.11、4.1.12 只有 `ssh` 和叫 `dir` 的配置目录） |
| `team.ios_resolver` | 同上（控机的地址、设备解析程序都写了以后） | `choice` | 设备解析程序在哪台机器上（4.2.2 起，4.14「登录用的 iPhone」）：`on` 手机接着的那台 Mac（各台设备登录时经 SSH 用那里的这一份，不用各自装、各自同意）、`off` 各台设备（每台都要装，那里的人同意过才用）。默认是现在的，没写过的是 `off` |
| `team.password_new` | `team password`（终端） | `secret` | 终端流程：登录密码（输入时不显示；空的是取消）。只经答案管道 |
| `team.password_again` | `team password`（终端） | `secret` | 终端流程：再输一遍（两遍不一样时从 `team.password_new` 重问）。只经答案管道 |
| `team.upgrade` | `team upgrade`、`team activate`（到期了）、`browser setup`（选了升级、到期了） | `choice` | 买哪一种（新加的，4.14「升级、续费」）：选项的值是 `档位:天数`，`label` 带着价钱（「续 Pro 30 天  $9」「换成 Max 一年  ¥1149」），`note` 是给几个独立浏览器；正在用的那一档排在最前（默认是第一项），更小的不列。最后两项是换另一种钱标价（`usd` / `cny`，选了再问一次这一题）、`code`（有激活码：接着问 `team.activate_code`）。`message` 说现在是哪一档、怎么收钱。授权网关没有开通在线付款时没有这一题，直接是 `team.activate_code`；上一次开的付款页后来付好了的，一题都不问，直接换上 |
| `team.pay` | 同上（选了买哪一种以后） | `code` | 等付款的那一页：cca 已经用系统默认的浏览器打开了付款页（Stripe 的，卡号这些只填在那上面），字段 `url` 是它的链接，没打开时复制过去用。**没有要回答的**：付好了 cca 自己换上、发 `result` 的 `team_activated` 退出；付款页过期、钱退回去了是 `fail`（`team_pay_closed`、`team_pay_refunded`）；过期了还没问到结果的是 `team_pay_pending`（别说成没付：付过的以后在后台换上）。App 取消（关掉答案管道）时只是不等了：以后付好的，下一次运行 cca 时在后台换上 |
| `team.activate_code` | `team activate --code`、`team upgrade --code`、`team upgrade`（选了有激活码，或者授权网关没有开通在线付款） | `secret` | 激活码（它决定是哪一档；经 stdin 交给辅助程序）。没有这个激活码时带着原因重问，5 次都不对是 `fail` 的 `team_bad_code`。终端里空的是取消 |
| `team.browser_model` | `team browser-config <Team> new <账号>`（没写机型时） | `choice` | 给账号重新生成一份浏览器配置（新加的，4.14）：什么样的电脑。第一项 `host` 是每台 Mac 用自己的真实硬件（4.1.6 起，默认），`any` 是随机选一种（4.1.5 及以前是第一项、默认），别的是机型的编号。`message` 说网站会看到它换了一台电脑、各台 Mac 下次打开时换上 |
| `install.team` | `install`（终端，服务器上直连不通时） | `confirm`（默认否） | 有没有 Team 的邀请链接：有就加入（接着 `team.join`，可以留空：先不加入），节点用 Team 的配置带的；没有就粘贴一条自己的代理当出口（`node add` 那一套）。只在终端里问 |
| `onboard.net` | `_onboard`（配置向导的「网络出口」，一般是第 2 步） | `choice` | 这台 Mac 怎么给账号联网：路由器 / 没有路由器（内置代理）/ 先跳过。路由器或本机的客户端已经配好时不问。加入了 Team 时 `message` 说网络出口配好后 Team 给的账号自动加进来 |
| `onboard.add` | `_onboard`（配置向导的「添加账号」，一般是第 3 步） | `confirm` | 还没有账号：现在添加第一个账号吗（默认是）；Team 给的账号这次加进来了：还要再添加一个吗（默认否，`message` 说加了谁）。开始时已经有账号的不问。接着走 `onboard.tool`、`add.basic` / `add.node`，不要求配置了路由器 |
| `onboard.tool` | `_onboard`（`onboard.add` 答是以后，3.6.15 起） | `choice` | 添加哪种账号：`claude` / `codex` / `agy`（默认 `claude`）。三种都列，这台 Mac 上没装那个命令的也列，它的 `note` 里说加好以后在账号页安装（3.7.12 及以前只列装了命令的，codex、agy 都没装时不问）。选了的工具的账号走 `add.basic` / `add.node`，结果事件 `added` 的 `tool` 是它 |
| `install.tool` | `install`（终端，三种工具都还没有账号、「现在新增第一个账号？」答是以后） | `choice` | 和 `onboard.tool` 同样的三项（默认 `claude`），终端里列编号；没装那个命令的说明里说选了以后问要不要装上：接着问要不要用官方安装脚本装上（服务器上直连不通时经内置代理装），再走 `add.basic` / `add.node`。已经有账号时不问，改问有账号的工具里没装的命令要不要装。只在终端里问（App 里是配置向导的 `onboard.tool`）；3.7.12 及以前终端里只加 Claude Code 的账号、只问 Claude Code 装不装 |
| `resume.session` | `resume`（终端，没写续接哪个会话时；`agy resume` 只列 Antigravity 的） | `choice` | 续接哪个会话：近 30 天能续接的，最后使用的在前，最多 50 个，一项是多久以前、哪个程序的、哪个账号的、在哪个文件夹、内容（默认是最近的那个）。只在终端里问（App 总是写明会话的 id，交给终端：6） |
| `add.basic` | `[codex] add` | `text` ×2 | 登录邮箱（校验 email）、别名（可选，校验 alias） |
| `add.node` | `[codex] add` | `choice` | 出口节点。Team 的配置锁定了这个邮箱的节点时不问。能用内置代理时末尾有一项「自定义代理…」，选它接着问 `node.custom`；没有路由器、还没有可选节点时只有这一项（`message` 说明） |
| `node.custom` | `[codex] add`（选节点时「自定义代理…」）/ `[codex\|agy] node use 账号` | `text` | 粘贴一条代理链接当出口节点：分享链接（vmess/vless/ss/trojan/hysteria2/tuic）、`socks5://用户:密码@主机:端口`、`http(s)://用户:密码@主机:端口`；cca 拿内置代理的内核校验，不合格带着原因重问；多行 Clash 配置在终端 `cca node add`。配置了路由器的，节点随后写进路由器的配置文件（要重启时接着问 `consent.router_restart`） |
| `local.builtin` | `local setup` / 在外面首次启动 | `confirm` | 用内置代理吗（cca 跑一个 mihomo 内核，每个账号一个本机端口走各自节点） |
| `local.udp` | `local udp on [节点]` | `choice` | 这台 Mac 自己的 UDP（WebRTC、QUIC）经哪个节点出去：只列转发 UDP 的节点。不写节点、设过的和装着的都没有（或者认不出、不转发 UDP）时才问；接着系统会弹授权框（管理员密码，不经 App，见 2.2 的 `config.local.udp`） |
| `api.basic` | `[codex] add api` | `text`、`text`、`secret`、`text` | 别名、接口地址（校验 url）、API key、模型（可选，校验 model） |
| `api.node` | `[codex] add api` | `choice` | 出口节点（第一项是直连）。没有可选节点时不问 |
| `key.secret` | `[codex] key 账号` | `secret` | API key（第三方 API 账号：换 key；官方账号：记一把备查的，页上的 `message` 说明 cca 不拿它启动） |
| `rm.confirm` | `[codex] rm 账号` | `confirm`（默认否） | 确认删除 |
| `alias.team` | `[codex\|agy] rename 账号 --team` | `choice` | 恢复默认别名：账号在几个 Team 里都有别名时用哪个 Team 给的（选项是这几个 Team，`note` 是它给的别名、现在用的是不是它、锁定了没有；默认是现在照的那个）。只有一个时不问（4.4） |
| `alias.team_all` | `team reset-aliases` | `choice` | 恢复所有账号的默认别名：有账号在几个 Team 里都有别名、命令里没写 Team 时，优先用哪个 Team 给的（选项是这些账号在的 Team，`note` 是给了其中几个；`message` 说是哪几个账号；它没给别名的账号照原来的）（4.14） |
| `alias.reset_all` | `team reset-aliases` | `confirm`（默认是） | 把这几个账号的别名改回 Team 给的？`detail` 列出要改的（工具 账号 → 新别名）、让出别名的（3.8.7 起：别名是 Team 起的、现在没有 Team 给它别名了，要改成的就是它：改回只写邮箱）和这次不改的（新的别名被别的账号占着），都已经是 Team 给的时不问（4.14） |
| `node.replace` | 同步路由器的流程里 | `choice`（可以不选） | 节点在路由器上不见了，换成哪个 |
| `relay.prefer` | `relay prefer`（不写 Team）、`local setup`、同步路由器的流程里 | `choice` | 账号的节点在几个 Team 里都要经中转连，优先用哪个 Team 的中转（选项是这几个 Team 的编号，`note` 是它有哪些中转，默认是现在用的那个；`message` 说是哪几个节点）（2.5）。除了 `relay prefer`，只在还没选过时问，一个流程只问一次 |
| `router.basic` | `router setup` | `text` ×3 | 路由器地址（校验 host）、SSH 用户（校验 sshuser）、SSH 端口（校验 port），预填现在的；连不上时带着原因重问 |
| `router.password` | `router setup` | `secret` | SSH 密码（只在密钥还不能登录时问；错了带着原因重问）。只经答案管道：cca 用 `SSH_ASKPASS` 交给 ssh，经私有目录里的 FIFO，读一次 |
| `router.nodes` | `router setup` | `multi`（至少一个） | 账号可用的出口节点（现在的预先选好；还有账号在用的不能去掉） |
| `edit.form` | `[codex] edit` | `choice`（`menu`）、`text` | 账号表的常用项，一页：每个官方账号的节点（Team 的配置锁定了的只有一个选项，答案不算数）；第三方 API 账号的接口地址、模型、出口、环境变量（只有 Claude 的有）。不显示 key。见下 |
| `install.node` | `[codex\|agy] install-cli`、用到没装的命令时 | `choice` | Team 的配置没指定安装用的节点（或者这台机器没有它的定义）时：经内置代理的哪个节点装（只用这一次，选了就算同意）。App 平时把 `install-cli` 交给终端 |
| `schedule.preset` | `schedule add`（终端，什么选项都没写时） | `choice` | 定时任务做什么：现成的任务（9.8 的 `presets`，会改文件的注明），最后一项是自己写一句。只在终端里问（App 的弹层里填好、参数都给全） |
| `schedule.tool` | `schedule add`（终端，还没有做得了它的会话模板时） | `choice` | 用哪个工具做：`claude` / `codex` / `agy`（照它自己的设置启动，加的时候顺手建一个这样的会话模板）。只在终端里问 |
| `schedule.template` | `schedule add`（终端，做得了它的会话模板不止一个时） | `choice` | 照哪个会话模板启动。只有一个时不问（说一句是哪个）。只在终端里问 |
| `mail.setup` | `[codex\|agy] mail setup [--account]` | `text`、`secret` | 邮箱助手（App 里一页问完，4.11）：收登录邮件的 Gmail 地址（校验 gmail，预填上次的）、应用专用密码（校验 `any`，Gmail 的密码带空格）。cca 登录一次核对过才存进钥匙串；地址 / 密码不对、连不上时带着原因重问 |
| `mail.address` | `mail setup`（终端） | `text` | 邮箱助手的终端流程：收登录邮件的 Gmail 地址（预填上次的；地址不对、要换地址时重问）。App 里用 `mail.setup` 一页问完 |
| `mail.password` | `mail setup`（终端） | `secret` | 邮箱助手的终端流程：这个 Gmail 的应用专用密码（cca 登录一次核对过才存进钥匙串；不对时重问）。只经答案管道 |
| `mail.forwarder` | `[codex\|agy] mail trust-forwarder` | `text` | 「信任转发中转」要信任的中转域名（像 relay.example.com）。问之前 / 之后都有不安全的警告（页面 `message` + 随后的 `consent.mail_trust_forwarder`，4.11）。Claude 的账号，3.8.1 起也有 ChatGPT、Gemini 的；Team 给的账号不问（`fail` 的 `mail_team`，3.7.11 起） |
| `ios.setup` | `[codex\|agy] ios setup`（不带参数） | `text` ×6（都可选） | 配置全局 Swipt 远程连接（4.15）：控机 SSH 地址（`ssh`，校验 `ios_ssh`）、SSH 私钥路径（`ssh_key`，校验 `ios_path`）、Swipt 配置目录（`config_home`，校验 `ios_path`）、外部设备解析程序（`resolver`，校验 `ios_path`）、Device Hub 端口（`hub_port`，默认 8923，校验 `ios_hub_port`）、Device Hub 令牌文件路径（`hub_token_file`，默认控机 `~/.config/swipt/hub-token`，校验 `ios_path`）。4.1.13 起预填着现在的，清空是去掉那一项（以前的 cca 是空着的，整份换成填的） |
| `ios.bind` | `[codex\|agy] ios bind <账号>`（不写设备名） | `text` ×4 | 给这个账号绑定 Swipt iOS 设备（4.15）：设备名（必填，校验 `ios_device`）、浏览器（可选，`auto`/`safari`/`chrome`，校验 `ios_browser`）、单独的 SSH 地址与 Swipt 配置目录（可选） |
| `ios.helper` | `[codex\|agy] login --ios`、`login-page --ios` | `choice` | 手机上登录的脚本没走完（找不到按钮、打不开 App 这些），要不要请一个 Gemini 账号看着手机屏幕接着做（4.1.13 起，4.15「脚本没走完时」）：这台设备上登录着的 Gemini 账号一个一项（值是账号的 `id`，`note` 是套餐和额度用了多少；正要登录的就是它的、Gemini 的额度用完了的不列；默认头一个），再加 `skip`（这次不用）、`off`（以后都不用）。`message` 说清楚停在哪、用谁的额度、什么会发给 Google、谁的额度用完了（什么时候恢复）。选了账号、选了 `off` 的记下来（`config.ios_login.helper`），以后不再问；记着的那个这一次请不了（额度用完了、正要登录的就是它）时再问，那一次选的账号不记。请的账号做到一半额度用完了、还有别的可以请的也再问一次 |
| `ios.verify` | `[codex\|agy] login --ios`、`login-page --ios` | `text`（可选） | 手机登录页遇到人机验证、两步验证或密码输入（退出码 20；4.1.13 起，请 Gemini 接着做时它说要人来的也是）：手机保持亮屏停在该页面，轮到人操作。看得到手机的画面时（控机的 `swipt-server hub` 连得上）App 登录窗口里那个画面从只能看变成能点按、输入（`screen` 事件的 `hands`，4.1）；问的时候画面还没开好的，开好了马上就能操作；用户完成后点继续（留空，cca 接着操作、取回授权码），也可直接粘贴授权码。`message` 里写着为什么停下、要人做什么，Codex 的还有最晚几点要做完（它的登录从头到尾只等 10 分钟）；答的时候登录已经自己结束了的，`fail` 的 `message` 说为什么，不再操作手机。交了答案画面还开着、又变回只能看，拿到授权码以后 cca 先结束它、再锁屏 |
| `ios.code` | `[codex\|agy] login --ios` | `text` | 手动贴入的授权码格式或 `state` 对不上时重问；留空取消 |
| `remote.pair` | `remote pair` | `code` | 显示配对码的那一页（字段 id 是 `code`，`value` 是配对码 `XXXX-XXXX-XXXX-XXXX`，10 分钟内有效、只能用一次）。**没有要回答的**：另一台机器输入了，cca 自己发 `result` 的 `remote_paired` 退出；过期、服务器那边没成是 `fail`。App 取消（关掉答案管道）时 cca 把后台的配对停掉、告诉服务器作废这个配对码。前面先问 `consent.remote_pair`（4.2） |
| `remote.pair_web` | `remote pair --web` | `qr`、`code` | 和手机配对的那一页：字段 `url`（`qr`：给 iPhone 上的 cca App 的链接 `cca-remote://pair?v=1&u=服务器的地址&p=证书公钥的指纹…&c=配对码&n=机器名[&t=Team 的名字]`，格式见 docs/dev/ios.md「二维码里的链接」；3.5.3 的 cca 给的是网页端的地址 `https://主机[:端口]/`。App 只管画，不解析）、`code`（配对码，和 `remote.pair` 的一样）。**没有要回答的**，收场、取消和 `remote.pair` 一样。前面先问 `consent.remote_pair`（范围是 `web`） |
| `remote.code` | `remote join` | `text` | 另一台机器上显示的配对码（16 个字母和数字，大小写、横线随意；空着是取消），或者别人给的共享链接（`cca-remote://share?…`，要 `hello.remote_share`，9.7）。不对、过期、服务器那边没成都是 `fail`（配对码错了不重问：那一头试错几次就作废，要重新显示一个；链接打开过、收回了、过了 10 分钟的一样） |
| `update.token` | `update private [--token]` | `secret` | 私有版的 GitHub 令牌（3.8.13 起）：换成私有版时还没存、`--token`、GitHub 不认存着的了才问；页上的 `message` 说要什么样的令牌（细粒度、只选私有仓库、Contents 只读）、存在哪。cca 拿它要一次私有仓库的发布列表，GitHub 认了才存进钥匙串；不像令牌的、GitHub 不认的带着原因（`error`）重问，连不上 GitHub、存不进钥匙串是 `fail`（`error`、`update_token`）。只经答案管道 |
| `browser.export` | `[codex\|agy] browser export KEY 文件 --force`（App 里） | `secret`、`secret` | 导出账号浏览器的资料（4.0.27 起，4.4b）：口令（`pw`）、再输一遍（`pw2`），都校验 `any`。不到 8 个字符、两遍不一样时带着原因重问；cca 不记下口令，经 stdin 交给辅助程序 |
| `browser.pass_new` | `browser export`（终端） | `secret` | 终端流程：口令（空的是取消；不到 8 个字符重问）。只经答案管道 |
| `browser.pass_again` | `browser export`（终端） | `secret` | 终端流程：再输一遍（两遍不一样时从 `browser.pass_new` 重问）。只经答案管道 |
| `browser.pass` | `[codex\|agy] browser import [KEY] 文件` | `secret` | 这份导出的口令（4.0.27 起，4.4b；终端里空的是取消）：cca 用它打开文件看看，不对的带着原因（`error`）重问，5 次都不对是 `fail` 的 `browser_pass`。只经答案管道 |
| `browser.import` | `browser import` | `confirm` | 换上导入的那一份以前确认：`title` 说哪个账号，问题说是哪台设备、什么时候导出的、几条 Cookie，`detail` 说带过来什么、现在的先自动备份一份、有的网站要重新登录。默认 yes |
| `browser.kernel_install` | `web` / `login` / `login-page` / `mail open` | `confirm` | 这个账号没有能用的浏览器、还没装 `CCA-Chromium`：现在下载安装吗（`detail` 说多大、免费版就能用或者从哪个 Team 的通道、装在 `~/.cca` 里）。默认 yes；答否这次就不打开（绝不退回系统默认的浏览器）。自己运行 `browser setup` 的不问这一题 |
| `browser.setup_slot` | `web` / `login` / `login-page` / `mail open` | `confirm` | 给这个账号启用独立浏览器吗（新加的，占它的 Team 一个名额：`detail` 说还有几个，或者先开免费版）。默认 yes。自己运行 `browser setup` 的不问这一题 |
| `browser.setup_full` | `browser setup`（名额满了；`web` 这些顺带走到的） | `choice` | 怎么办（新加的）：付费的 `swap` 换下一个不用的账号（默认）/ `upgrade` 升级（接着问 `team.upgrade`）；免费版当场换不了，是 `upgrade`（默认）/ `rm` 移出一个不用的（名额 72 小时后空出来：移出以后是 `fail` 的 `browser_quota`，到时候再来）。套餐到期了的不问它，直接是 `team.upgrade`。4.1.0 的测试版里 `upgrade` 叫 `code`（直接问激活码） |
| `browser.setup_swap` | 同上（选了 `swap`、`rm`） | `choice` | 换下（移出）哪个账号：各项的值是 `工具:邮箱`。`message` 说它在终端里照常能用、浏览器资料留着 |
| `browser.config_model` | `[codex\|agy] browser config set KEY`（没写机型、系统时） | `choice` | 给账号的浏览器指定哪一款 Mac（新加的，4.4b）：选项的值是机型的编号，`label` 是那一行（`MacBook Pro 14" · Apple M4 Pro · 14 核`），`note` 是最早的系统；读得出这台 Mac 的硬件时第一项是 `host`（4.1.6 起：`label` 是「真实硬件」，`note` 是这台的那一行），选了它不再问 `browser.config_os`；默认是现在的。`message` 说网站会看到什么（有 `host` 时先说默认用它）、改的是哪一份。取消就是不改（`cancelled`） |
| `browser.config_os` | 同上（选了机型以后） | `choice` | 哪一版 macOS（新加的）：只列这一款装得上的，新的在前；默认是现在的，装不上的默认是它装得上的最新一版。`message` 同上 |
| `consent.<item>` | 流程里需要同意时 | `confirm`；同意的办法不止一种的是 `choice` | 4.2 的同意，默认值和 `severity` 不变。`consent.exit_mismatch` 是 `choice`：值是 `follow`（对得上的才有）、`once`、`keep`，一个都不先选（`default` 是空的），取消就是不打开 |

3.6.0 以前还有维护者的共享的 `policy.repo`、`onboard.policy`（`cca policy on`，4.12），3.6.0 去掉了。

账号表的表单（`edit.form`）：字段 id 是 `n<编号>`（节点）、`u<编号>`（接口地址）、`m<编号>`（模型）、`e<编号>`（环境变量），编号是账号在表里的位置，App 不解释。不合格时同一个 `q` 带着 `error` 和已填的值再发一条，都合格才写账号表；
`message` 里可能说账号表刚刚变了（Team 的配置更新了、别处改过）：这时显示的是最新的内容，再确认一次。接口地址换了域名时，账号表里写的 `key` 字段删掉（是旧服务商的），保存后当场问新的 key（`key.secret`）。
App 不碰账号表文件，也看不到 key；表单改不了的问题（不是 JSON、键写错了、有不认识的字段）发 `terminal` 事件（`code` 是 `edit`）走终端。

命令行功能和 App 的对应：

| 命令 | App 里 | 方式 |
|---|---|---|
| `_onboard`（配置向导） | 首页欢迎卡片的「开始配置」（`state.config.onboarded == false` 时出现） | 提问会话（要 `hello.forms`；旧版 cca 退回终端 `cca install`）。三步：加入 Team（`onboard.team` → `team.join`；已经在 Team 里时没有这一步）→ 网络出口（`onboard.net`）→ 添加账号（`onboard.add`），页标题写着第几步、共几步（只数这次要问的；只有一步时不写）；做完 `result` 的 `onboarded`。3.5.2 的 cca 是四步：先问维护者共享的账号（`onboard.share` → `onboard.policy`），最后问自己的同步服务器（`onboard.hub` → `hub.join`） |
| `[codex\|agy] add`、`[codex] add api` | 工具栏「＋」、总览各组的「添加」和空着的工位、侧栏账号列表上的「＋」（工具切换里 cca 有的工具都列）、配置向导第 3 步（`onboard.tool`） | 提问会话 |
| `[codex] key` | 账号页「…」、右键菜单、API key 那一行的「记录…」「输入…」 | 提问会话 |
| `[codex\|agy] node use 账号` | 账号页「网络出口」一节的「自定义代理…」（`can.custom_proxy`，要 `hello.forms`） | 提问会话（`node.custom`，配置了路由器的接着同步：要重启时问 `consent.router_restart`）；做完 `result` 的 `saved`，带 `key` |
| `[codex] key KEY --show`、`--forget` | API key 那一行的眼睛、「复制」；「…」、右键菜单里的「删除记下的 API key…」 | 无交互命令（4.10；`--show` 只经内存里的管道读，`--forget` 要同意） |
| `[codex] rm` | 账号页「…」、右键菜单 | 提问会话 |
| `[codex] rename` | 账号页的名字 | 无交互命令（4.4） |
| `[codex\|agy] tz 账号 on\|off` | 账号页「网络出口」一节和账号菜单里的「时区跟出口」（要 `can.exit_tz`；账号页上下面写着 `exit_match` 的那句话） | 无交互命令（4.4a）；`result` 的 `exit_tz` |
| `[codex\|agy] browser setup 账号` | 账号页「浏览器」一节没准备好时的那个按钮；「网页版」这时也是它（要账号的 `browser.setup`） | 提问会话（多半一句都不问，4.4b）；`result` 的 `browser_setup` |
| `[codex\|agy] browser config team\|own 账号` | 账号页「浏览器」一节的「改用 Team 的」、「更多」里的「换回这台 Mac 自己的」（要账号的 `browser.config`） | 无交互命令（4.4b），要同意（`browser_config`）；`result` 的 `browser_config` |
| `[codex\|agy] browser config set 账号` | 账号页「浏览器」一节的「更多」里的「机型和系统…」（要 `browser.config.pick`） | 提问会话（`browser.config_model`、`browser.config_os`，4.4b）；`result` 的 `browser_config` |
| `[codex\|agy] browser kernel auto on\|off 账号` | 同上，「更多」里的「自动更新内核」（要 `browser.kernel`） | 无交互命令（4.4b）；`result` 的 `browser_kernel` |
| `[codex\|agy] browser sync on\|off 账号` | 同上，「更多」里的「自动同步到云端」，和「共享与同步」页的「浏览器」里每个账号的开关（要 `browser.sync`） | 无交互命令（4.4b）；`result` 的 `browser_sync` |
| `[codex\|agy] browser sync now 账号` | 同上，「更多」里的「立即同步」（要 `hello.browser_sync_now`、账号的 `browser.sync`；关着自动同步时灰着） | 无交互命令（4.4b）；`result` 的 `browser_sync_now`（带 `tool`、`key`） |
| `browser sync on\|off --all`、`browser backup --all`、`browser sync now --all` | 「共享与同步」页的「浏览器」里的总开关、「全部备份并同步」（要 `hello.browser_sync`）；4.1.2 起分成「全部备份」「全部同步」（要 `hello.browser_sync_now`） | 无交互命令（4.4b）；`result` 的 `browser_sync`、`browser_backup_all`、`browser_sync_now` |
| `[codex\|agy] browser backup 账号`、`browser restore 账号 编号`、`browser push 账号`、`browser pull 账号` | 账号页「浏览器」一节的「更多」：「在这台 Mac 上备份」「恢复到…」「存到云端」「从云端恢复…」（要 `can.browser`；云端的照 `cloud`，「存到云端」还要 `owner` 不是 false） | 无交互命令（4.4b）；恢复要同意（`browser_restore`、`browser_pull`）；`result` 的 `browser_backup`、`browser_restore`、`browser_push`、`browser_pull` |
| `[codex\|agy] browser export 账号 文件 --force`、`browser import 账号 文件` | 账号页「浏览器」一节的「更多」：「导出…」「导入…」（要 `can.browser`；先用保存 / 打开面板选文件） | 提问会话（`browser.export`；`browser.pass`、`browser.import`）；`result` 的 `browser_export`、`browser_import` |
| `team activate <Team>`、`team upgrade <Team>`、`team browser-profile <Team> add\|rm\|swap …`、`team browser-config <Team> set\|new …` | 「共享与同步」里 Team 卡片的「浏览器服务」、「更多」里的「升级、续费…」（要 `hello.team_upgrade`；4.14；激活、升级要管理员的设备） | 激活是提问会话（免费版不问），升级、续费也是（`team.upgrade`、`team.pay`、`team.activate_code`）；别的无交互命令，`new` 是提问会话（`team.browser_model`）；`result` 的 `team_activated`、`team_browser_profile`、`team_browser_config` |
| `[codex\|agy] fingerprint 账号 --json` | 账号页「模型检测」一节的「检测模型」（要 `can.fingerprint`） | 无交互命令（3.6），几分钟（这台设备上别的账号在检测时排着队等，3.6「排队」）；做完再读一次 `state` |
| `[codex\|agy] fingerprint threshold <百分比>\|default` | 设置里「模型检测」那一节各工具的阈值（要 state 的 `config.fingerprint_threshold`） | 无交互命令（3.6「阈值」）；`result` 的 `fp_threshold`；不带参数的在终端里自己运行 |
| `session-limits <项> <数>\|default` | 设置里「会话限制」那一节的各项（要 state 的 `config.session_limits`） | 无交互命令（2.2）；不认得的项、数 `fail`（`error`），退出码 1；`result` 的 `session_limits`；不带参数的在终端里自己运行 |
| `reviewer 工具:账号\|off` | 设置里「并行评审」那一节的「评审账号」，评审导图顶上的「更换」（要 state 的 `config.reviewer`）；有 `config.reviewers` 时是那一节的「Claude Code 的会话」 | 无交互命令（2.2）；不是 `codex` / `agy` 的账号、没有这个账号 `fail`（`error`），退出码 1；`result` 的 `reviewer`；不带参数的在终端里自己运行（在终端里还能写 `--account 账号`，不说是哪种工具的，App 不用），`--json` 是现在选的和正在评审的会话，`reviewer log [--json]` 是评审过的会话（`{"version": 1, "kind": "review_log", "sessions": […]}`，一项同 2.2 的 `reviews`，不限个数）（docs/dev/review.md） |
| `reviewer --model\|--effort\|--fast <值>\|default` | 同一节的「模型」「思考强度」「快速模式」（要 `config.reviewer.choices`） | 无交互命令（2.2）：换现在选着的那种工具的，`--fast` 是 `on`、`off`，`default` 是改回默认的；还没选由谁评审、不认得的值 `fail`（`error`），退出码 1；`result` 的 `reviewer` |
| `codex reviewer 工具:账号\|off`、`agy reviewer 工具:账号\|off`、`codex\|agy reviewer --model\|--effort\|--fast <值>\|default` | 同一节的「Codex 的会话」「Antigravity 的会话」和它们下面的那几项（要 hello 的 `reviewers` 和 state 的 `config.reviewers`；那种工具没启用时 App 不给） | 同上两行，评的是 Codex、Antigravity 的会话：`工具` 是另外两种里的一种（`codex reviewer` 是 `claude`、`agy`，`agy reviewer` 是 `claude`、`codex`），同一种的 `fail`（`error`），退出码 1；`result` 的 `reviewer` |
| `relay use\|prefer\|speedtest\|ip …`、`relay test --json` | 分流页的「代理中转」一节（要 state 的 `config.relay`）：选单、「优先用哪个 Team 的中转」、「测速」「自己填…」「不用优选 IP」、标题上的「测延迟」 | 无交互命令 + 同意重跑（2.5）；`result` 的 `relay`；不带参数的在终端里自己运行 |
| `[codex\|agy] rename KEY --team [Team]` | 账号页「…」、右键菜单的「恢复默认别名」，改别名弹层里的「恢复默认别名」（账号的 `team_aliases` 不是空的才有） | 只有一个 Team 给了它别名时带着它的编号，无交互命令；几个时提问会话（`alias.team`）；做完 `result` 的 `alias_reset`，带 `key`（4.4） |
| `team reset-aliases` | 「共享与同步」页标题右边的「恢复默认别名…」（有账号的 `team_aliases` 不是空的时才有） | 提问会话（`alias.team_all`、`alias.reset_all`）；做完 `result` 的 `alias_reset`（4.14） |
| `team dropped delete\|keep 工具:邮箱…` | 页顶的提示条「「Team 的名字」不再分配 …」的「删除…」「保留」（几个账号时「全部删除…」「全部保留」），几个账号时「逐个选择」的菜单（有账号带着 `team_dropped` 时才有） | 无交互命令，跑完为止；删除先 `consent.dropped_delete`（4.2），同意后带 `CCA_GRANT` 重跑（4.3）；做完 `result` 的 `team_dropped`（4.14） |
| `[codex] reorder` | 拖动账号、置顶 | 无交互命令（4.7） |
| `[codex] devices KEY --json` | 账号页的「设备」（看得见时每分钟一次、「刷新」） | 无交互命令（3.4） |
| `[codex\|agy] devices --json` | 总览：别的设备上在用的账号（每 2 分钟，看不见时 10 分钟；3.6.16 起） | 无交互命令（3.4） |
| `team new`、`team join`、`team deploy <Team>`、`team leave <Team>`（管理员） | 「共享与同步」页「加入或新建 Team」的「新建 Team…」「粘贴邀请链接…」，Team 卡片上管理员的「部署到我的服务器…」（还没接上服务器时）、「更多」里的「更新服务器、搬到别的服务器…」「删掉这个 Team…」（要 `hello.team`） | 提问会话（`team.new`；`team.join`；`hub.deploy`、`hub.password`、`hub.pubkey`；`consent.team_delete`、`hub.password`、`hub.pubkey`、`team.keep_server`，4.14）；做完 `result` 的 `team_created` / `team_joined` / `team_deployed` / `team_left` |
| `team entry <Team> add`、`team entry <Team> rm <入口>`、`team entry <Team> use`（新加的） | Team 卡片上建 Team 的设备展开的「入口」一块：「添加入口…」、每个入口的「更新…」（这台设备装的：`add <用户@主机>`）和「去掉…」、留在那台机器上的「卸载…」（也是 `rm`）；别的设备「更多」里的「手动添加入口地址…」（`config.teams[].entries` 不是 null 的 Team 才有） | 提问会话（`hub.deploy`、`hub.password`、`hub.pubkey`；`consent.team_entry_rm`、`hub.password`、`hub.pubkey`；`team.entry_use`，4.14）；做完 `result` 的 `team_entry_added` / `team_entry_removed` / `team_entry_used` |
| `team export <Team> <文件> --force`、`team import <Team> <文件>`、`team edit <Team>` | 管理员的「更多」里的「导出配置…」（保存面板选文件：面板问过覆盖，所以带 `--force`）、「导入配置…」（打开面板选文件）、「在终端里修改配置…」（要 `hello.team_config`） | `export` 是无交互命令（`result` 的 `team_exported`）；`import` 是无交互命令 + 同意重跑（`consent.team_config`），做完 `result` 的 `team_imported`；`edit` 交给终端（6；提问会话里是 `terminal` 事件的 `team_edit`） |
| `team sync`、`team devices <Team> --json`、`team invite`、`team grant`、`team rename`、`team map`、`team alias`（含 `--lock` / `--unlock`）、`team revoke`、`team admin`（3.6.15 起）、`team leave`（成员） | 同一页标题右边的「同步配置」；管理员展开的设备、账号（「复制邀请链接」、每台设备能用哪些账号、「改名…」、各个账号走哪个节点、「改别名…」、「锁定别名」、「移除…」、建 Team 的设备的「设为管理员…」「收回管理员…」）；「更多」里的「退出这个 Team…」 | 无交互命令（`revoke`、`admin`、`leave` 先同意：`consent.team_revoke`、`consent.team_admin_add` / `team_admin_remove`、`consent.team_leave`；`invite` 的 stdout 只经内存里的管道读，4.14） |
| `team forwarder <Team> [<账号>] <域名…>`、`team forwarder <Team> [<账号>] off` | 管理员的「信任的转发中转（不安全）」一块：给每个账号的那一行「修改…」「不再信任」（`team devices --json` 有 `mail_forwarders` 时才有，3.7.11 起）；标题上的「单独给一个账号…」、单独设了的账号各一行「修改…」「不再信任」（有 `account_forwarders` 时才有，3.8.0 起） | 无交互命令 + 同意重跑（`consent.team_forwarders`，名单变宽时才问）；跑完为止（4.14） |
| `team mail <Team> <账号>`、`team mail <Team> <账号> off` | 管理员的「收登录邮件的 Gmail」一块：「给一个账号设…」、设了的账号各一行「修改…」「不再给」（`team devices --json` 有 `account_gmail` 时才有，3.8.0 起） | 提问会话（`team.mail`），做完 `result` 的 `team_mail`；`off` 是无交互命令（`result` 的 `team_mail`）；都跑完为止（4.14） |
| `team mail <Team> --default`、`team mail <Team> --default off`、`team mail <Team> <账号> --default` | 同一块（`team devices --json` 有 `default_gmail` 时才有，4.1.17 起）：默认的那一行「设默认的…」「修改…」「不要默认的」；有默认的时，单独设了的、不用默认的账号「改用默认的」（代替「不再给」），标题上的菜单里「不用默认的」（是上面的 `<账号> off`） | 前一个是提问会话（`team.mail`），后两个是无交互命令；做完都是 `result` 的 `team_mail`；都跑完为止（4.14） |
| `team password <Team> <工具:邮箱>`、`team password <Team> <工具:邮箱> off` | 管理员的「登录密码」一块：「给一个账号设…」、设了的账号各一行「修改…」「不再给」（`team devices --json` 有 `login_passwords` 时才有，3.8.9 起；只列 `login_passwords` 里列着的工具的账号） | 提问会话（`team.password`），做完 `result` 的 `team_password`；`off` 是无交互命令（`result` 的 `team_password`）；都跑完为止（4.14） |
| `team ios <Team> <邮箱>`、`team ios <Team> --host`、`team ios <Team> <邮箱> off`、`team ios <Team> --from-here`、`team ios <Team> --auto on\|off` | 管理员的「登录用的 iPhone」一块：「给一个账号指定…」、指定了的账号各一行「修改…」「不再指定」；怎么连那些手机的那一行的「填写…」「修改…」「照这台 Mac 上的写」，和「默认走 iPhone」的开关（`team devices --json` 有 `ios_login` 时才有这一块，4.1.11 起；它里面有 `auto` 时才有后两样，4.1.13 起） | 提问会话（`team.ios_device`；`team.ios_host`、`team.ios_resolver`），做完 `result` 的 `team_ios`；`off`、`--from-here`、`--auto` 是无交互命令（`result` 的 `team_ios`）；都跑完为止（4.14） |
| `[codex] edit` | 工具栏「＋」、账号表校验不过的提示 | 提问会话（表单）；表单改不了时走终端 |
| `router setup`、`local setup` | 工具栏「＋」、分流页（含端口池旧了时的「现在更新」）、失败页的补救按钮、`terminal` 事件 | 提问会话（要 `hello.forms`；旧版 cca 走终端） |
| `[codex] usage`、`check`、`app`、`web`、`billing`、`limit-resets`、`codex reset`、`router sync`、`update`、`clients`、`gui update` | 各自的按钮 | 无交互命令 + 同意重跑 |
| `update private [--token]`、`update public [--forget]` | 设置里「更新」一节的「换成私有版…」「换回公开版…」「重新输入令牌…」、私有版收不到更新时窗口顶上的「重新输入令牌…」（要 `hello.edition_switch`；开发模式不给） | `update private` 是提问会话（`update.token`）；`update public` 是无交互命令，先确认（App 自己问）；做完 `result` 的 `edition`，换了版本的接着照 5 换上同版本的 App、重新打开 |
| `[codex\|agy] mail setup [--account]` | 账号页「邮箱」一节的「配置 / 更换」（`mail.team_gmail` 是 null 的账号才有） | 提问会话（`mail.setup`；要 `hello.mail`，ChatGPT、Gemini 的账号另要 `hello.mail_code`，4.11） |
| `[codex\|agy] mail trust-forwarder <账号>` | 「邮箱」一节的「信任转发中转（不安全）」开关（`mail.team_forwarders` 是 null 的账号才有） | 提问会话（`mail.forwarder` + `consent.mail_trust_forwarder`，4.11）；关闭是 `cca mail trust-forwarder <账号> off` |
| `_gui mail-list [--tool]`、`[codex\|agy] mail open --msg`、`mail forget` | 「邮箱」一节的列表 / 刷新、每封的「在浏览器打开」（ChatGPT、Gemini 的是「复制验证码」）、「移除」 | 无交互命令（4.11、2.4；`mail open` 进 `launch:` 闸门） |
| `remote list --json` | 「远程会话」页（看得见时每 15 秒一次、「刷新」；要 `hello.remote`，9.1） | 无交互命令 |
| `remote pair`、`remote join` | 「远程会话」页「已配对的机器」的「显示配对码…」「输入配对码或共享链接…」（没有 `hello.remote_share` 时是「输入配对码…」） | 提问会话（`consent.remote_pair` + `remote.pair` / `remote.code`，9.2） |
| `remote share <会话的 id> --json` | 「远程会话」页这台 Mac 上的会话那一行的「共享…」（要 `hello.remote_share` 和会话的 `can_share`，9.7）：打开弹层时 | 无交互命令（只读） |
| `remote share <会话的 id> <设备的编号…> --for <多久> [--control]` | 那个弹层里给 Team 里的设备的「共享」 | 无交互命令，能操作的先 `consent.remote_share`（4.2、9.7）；`result` 的 `remote_updated` |
| `remote share <会话的 id> --link --for <多久> --json` | 那个弹层里给 Team 外面的「生成链接…」 | 无交互命令，先 `consent.remote_share`；stdout 只经内存里的管道读（9.7） |
| `remote unshare <共享的编号 \| 会话的 id>` | 弹层里每个共享、会话底下那一行的「停止共享」（后一个停的是这个会话的全部）；「共享给你的」那一组每个会话的「不再显示」 | 无交互命令，不用同意（9.7）；`result` 的 `remote_updated` |
| `remote pair --web` | 「远程会话」页「已配对的机器」的「和手机配对…」（要 `hello.remote_web`） | 提问会话（`consent.remote_pair` 范围 `web` + `remote.pair_web`，9.2） |
| `remote on\|off`、`remote allow`、`remote unpair` | 「远程会话」页的开关、每台机器那一行的菜单和「取消配对」 | 无交互命令（9.2） |
| `remote attach [-r] <会话的 id>` | 「远程会话」页每个会话的「接入」「只看」 | 界面里的终端（App 开的伪终端，9.3） |
| `remote end <会话的 id>` | 「远程会话」页会话那一行的「结束…」（要 `hello.remote_end`；别的机器上的会话还要 `can_end`、接得上） | 无交互命令，先 `consent.remote_end`（4.2、9.2） |
| `remote template list --json` | 「远程会话」页的「远程启动」一节（这一页打开时、「刷新」、改过东西以后；要 `hello.remote_launch`，9.4） | 无交互命令 |
| `remote rename <会话的 id> <别名>` | 「远程会话」页会话那一行右键的「重命名…」（要 `hello.remote_rename` 和会话的 `can_rename`） | 无交互命令（9.2） |
| `remote review <会话的 id> pass\|decline <意见编号…>` | 会话那一行底下、接着它的终端上面（全屏时浮在终端上面）的「交给 …」「不交」（要 `hello.remote_review` 和会话的 `review`） | 无交互命令（9.2）；成了、67 以后再查一次 `remote list --json` |
| `remote review <会话的 id> new` | 会话那一行、它的终端那一格右键的「评审从头开始」（要 `hello.remote_review` 和会话的 `review.by`） | 无交互命令（9.2）；67 以后再查一次 `remote list --json` |
| `remote dirs add\|rm <文件夹>` | 「远程启动」一节「授权目录」的「添加…」「移除」，新建模板弹层里的「添加授权目录…」（要 `hello.remote_dirs`） | 无交互命令（9.4） |
| `remote projects <配对的 id> --json` | 「新建会话…」的弹层里选了 `pick` 的模板、点「刷新」（要 `hello.remote_dirs`，9.5） | 无交互命令，只读 |
| `remote template add … [--replace <编号>] [--model …] [--effort …] [--fast on\|off] --args-line …`、`remote template rm <编号>` | 「远程启动」一节的「新建模板…」、每个模板的「修改…」「删除…」（要 `hello.remote_launch`；模型这几项要 `choices`） | 无交互命令（参数都给全，cca 不问；9.4） |
| `schedule list --json` | 「远程会话」页的「定时任务」（打开时、「刷新」、改过东西以后、`remote/schedule/` 里的文件变了时；要 `hello.schedule`，9.8） | 无交互命令，只读 |
| `schedule pick <模板>\|--tool <工具> [--account <账号>] --json` | 加、改定时任务的弹层里「看看现在用哪个」 | 无交互命令（太旧的额度重新查一次，9.8） |
| `schedule log <运行> --json` | 一次运行的「详情」：它最后说的全文 | 无交互命令，只读 |
| `schedule add …`、`schedule edit <任务> …`、`schedule on\|off\|rm\|run <任务>` | 「定时任务」的「添加任务…」、现成任务的「添加…」、每个任务的开关、「现在运行」「修改…」「删除…」 | 无交互命令（参数都给全，cca 不问；删除 App 自己先问一句，9.8）；`result` 的 `schedule_updated` |
| `schedule merge <运行>`、`schedule drop <运行>` | 改了文件、还没定要不要的运行的「合并」「不要了…」 | 无交互命令，`drop` 先 `consent.schedule_drop`（4.2、9.8）；`result` 的 `schedule_updated` |
| `schedule open <运行>` | 结束了的运行的「续接」 | 终端（6）；会话还开着的 App 照 `sid` 在界面里的终端接入（9.3） |
| `schedule`（`add` 什么都不写，`list`、`log`、`presets`、`pick` 不带 `--json`） | 没有入口 | 终端里自己运行 |
| `remote allow <配对的 id> launch on\|off` | 「已配对的机器」里手机那一行的「允许远程启动」（要 `hello.remote_launch`；有 `hello.remote_launch_machines` 时电脑那一行也有） | 无交互命令，打开时先 `consent.remote_launch`（4.2、9.4） |
| `remote allow <配对的 id> manage on\|off` | 「已配对的机器」里手机那一行的「允许远程管理」（要 `hello.remote_manage`；电脑那一行没有） | 无交互命令，打开时先 `consent.remote_manage`（4.2、9.2） |
| `remote launch <配对的 id> <模板的编号> --digest <摘要> --size <列>x<行> [--dir <项目>] [--account <账号的编号>] [--review] [--line <开场白>] --json` | 「可以接入的会话」里允许这台 Mac 远程启动的那台机器那一组的「新建会话…」（要 `hello.remote_launch_machines`，9.5） | 无交互命令；起好了 App 接着 `remote attach`（9.3） |
| `remote`（`status`、`peers`、不带 `--json` 的 `list`、不带 `--json` 的 `template`、`dirs`、`launcher`、不带 `--json` 的 `launch` 和 `projects`） | 没有入口 | 终端里自己运行 |
| `cost line on\|off` | 设置里「状态栏」一节的「在状态栏里显示本次金额、上下文和额度」（要 `hello.cost_line`） | 无交互命令（3.5）；`result` 的 `cost_line` |
| `cost review <模型>\|default` | 设置里「折合金额」的「Codex 自动审查的等效模型」（要 state 的 `config.cost_review`） | 无交互命令（3.5）；`result` 的 `cost_review`；不带参数的在终端里自己运行 |
| `cost hook on` | 没有入口（3.7.5 起；3.7.4 及以前是折合金额页「认不出账号」那一句旁边的「记下账号…」） | 无交互命令，先 `consent.cost_hook`（4.2）；`on`、`off` 和不带参数的 `cost hook`（看开没开）都在终端里自己运行 |
| `[codex] login` | 账号页「登录…」 | 终端 |
| `install` | 引导页 | 终端 |
| `[codex\|agy] install-cli` | 账号页“未安装 X 命令”旁边的「安装 X 命令…」、`tool_missing` 失败的补救按钮（要 `hello.install_cli`） | 终端 |
| `local udp on`、`pick`、`off`、`uninstall` | 节点分流页的「本机 UDP」一行（内置代理时才有）、账号页 WebRTC 泄露旁边的按钮 | 提问会话（`local.udp`；装、删系统服务时系统自己弹授权框，不经 App，7.1） |
| `router uninstall`、`local off`、`local udp`（查看） | 没有入口 | 终端里自己运行 |
| `[codex\|agy] mail`（`setup`、`open`、`forget`） | 账号页的「邮箱」一节（4.11；要 `hello.mail`，旧版 cca 没有入口） | 提问会话（`setup`）/ 无交互命令 |
| `[codex\|agy] ios`（`setup`、`import`、`bind`、`test`、`auto`、`forget`）、`[codex\|agy] login <账号> --ios` | 账号页的「iOS 登录」一节、账号菜单的「在 iOS 设备上登录…」（4.15；要 `hello.ios_login`） | `setup`、`bind`、`login --ios` 是提问会话；`import <Team>`、`forget --team <Team>`（要 `config.ios_login.teams`）、`test`、`auto`、`forget`、`setup --screen on\|off`（要 `config.ios_login.screen`）、`setup --helper …`（要 `config.ios_login.helper`）是无交互命令：`import`、`test` 可能要同意 `ios_import` |
| `mail`（`status`、`test`） | 没有入口 | 终端里自己运行（诊断用） |
| `[codex\|agy] @账号 [--review]`、`router ssh` | 账号页「终端」、侧栏账号右键的「在终端里打开」（带 `--review` 的见 6）/ 没有入口 | 终端（本身就是终端程序） |
| `resume <会话的 id> [@账号] [--review]` | 「会话与评审」页一个会话的「续接」、「换个账号续接」（要 `hello.resume` 和会话的 `resume`） | 终端（6）；不写会话的、`agy resume` 在终端里自己运行 |
| `uninstall`（`restore` 是同一条命令） | 没有入口 | 终端（要求 cca App 先退出） |

### 4.11 邮箱助手：账号页的「邮箱」一节

要 `hello.mail` 且账号的 `can.mail` 为真（Claude 的官方账号、账号表里写了邮箱：交出去的是登录链接），或者另有 `hello.mail_code` 且账号的 `can.mail_code` 为真
（3.8.1 起：ChatGPT、Gemini 的官方账号、写了邮箱：交出去的是 OpenAI、Google 发来的验证码）。账号的 `mail`（2.2）给这一节的状态（走默认 / 单独配 / 没配置、自不自动打开 / 复制）；
只读 config.json，不碰钥匙串。各账号默认共用一个 Gmail（默认那个，三种工具的账号共用），也可以单独给某个账号配一个（覆盖默认）。单独配的 Gmail、信任的转发中转按邮箱记：
同一个邮箱的 Claude、ChatGPT、Gemini 账号共用一份。登录链接、验证码是一次性凭证，**始终不交给 App**：列表只有元数据和“样子”（验证码只说几位），
打开由 cca 自己在账号的浏览器里完成，验证码由 cca 自己放进这台 Mac 的剪贴板。ChatGPT、Gemini 的命令带工具的前缀（`cca codex mail …`、`cca agy mail …`）。

- **配置 / 更换**（`mail setup`）：提问会话（`mail.setup`）。配默认用 `cca mail setup`，给这个账号单独配用 `cca mail setup --account KEY`（ChatGPT、Gemini 的账号带工具的前缀；配默认时前缀只换说明的话，配的是同一个默认）。一页问 Gmail 地址 + 应用专用密码，
  cca 登录一次核对过才存（这里配的应用专用密码只进这台机器的钥匙串 / 密钥文件，**绝不进 Team 的配置、不经哪台服务器同步**；Team 的管理员给账号设的 Gmail 是另一回事，见下面「Team 给的 Gmail」）；成功发 `result` 的 `mail_ready`，连不上发 `fail` 的 `mail_connect`，存不进发 `keychain_unavailable`。
- **列表**（`cca _gui mail-list [--tool codex|agy] --account KEY [小时]`，2.4）：这一节展开 / 点刷新时按需拉一次（联网、慢几秒；不随开页自动拉）。每封登录相关邮件给元数据、Gmail 验证、核对结论、
  链接的样子（验证码只说几位）；通过核对的（`openable`）带一个不透明句柄 `msg`。
- **在浏览器打开**（`cca mail open KEY --msg 文件夹:uid:uidvalidity`）：把句柄原样回传，cca 重新取这封、再核对一遍、在这个账号专属的浏览器里打开里面的登录链接
  （复用登录时那套出口 / 浏览器检查，进 `launch:<tool>:<key>` 闸门）。成功发 `result` 的 `opened`；已经打开过、邮件不在了、没通过核对时退出非 0，原因在 stderr（App 读尾部）。
  打开按钮还要这个工具的 `chrome`（2.2）为真。
- **复制验证码**（3.8.1 起，ChatGPT、Gemini 的账号：`cca codex|agy mail open KEY --msg 文件夹:uid:uidvalidity`）：同样把句柄原样回传，cca 重新取这封、再核对一遍，
  把里面的验证码放进这台 Mac 的剪贴板（经 `pbcopy` 的 stdin，不进命令行、环境变量和日志，也不显示），在登录页上粘贴（⌘V）就行；不开浏览器、不检测出口，用不着 `chrome`。
  成功发 `result` 的 `opened`（`message` 说复制到剪贴板了）；已经用过、邮件不在了、没通过核对时退出非 0，原因在 stderr。登录时盯着 Gmail 的那一路也一样：
  验证码一到就放进剪贴板，开着弹窗时弹一条通知（不带验证码）。
- **移除**（`cca mail forget`）：`--account KEY` 只移这个账号单独配的（改回默认）；`--default` 只移默认（各账号单独配的留着）；不带参数移全部（`cca restore` 也用）。
  成功发 `result` 的 `mail_forgotten`。地址没有别处再用了才删钥匙串里的应用专用密码。
- **信任转发中转（不安全，默认关，每个账号各自一个开关）**（`cca mail trust-forwarder <账号> <中转域名> | off`）：有些隐私别名 / 转发服务（如 `relay.example.com`）
  会把发件的公司（Anthropic；ChatGPT 的是 OpenAI，Antigravity 的是 Google）的 DKIM 签名去掉、用自己的域名重签，cca 因此**正确地**拒掉这类邮件（没有密码学依据证明真来自那家公司）。开了这个开关、登记某个中转域名 F 后，cca 对这个账号
  额外接受「F 的 DKIM 签过且覆盖 From/To/Subject/Reply-To + From 显示名是这个账号的别名 + Reply-To 是单个那家公司域名的地址 + 标题像登录邮件」的邮件（Google 的验证码邮件 From 显示名不是这个账号时，F 的签名盖住的正文里要写着这个账号）。
  **这是安全降级**：信任从「只信发件的公司直签」降到「信这个中转 + 你的别名不泄露」——别名一旦泄露，知道的人可经 F 给你发伪造的登录邮件，打开后你会登进攻击者的账号
  （验证码：假的会被放进剪贴板，粘贴了只会登录失败；但按邮箱记，同一个邮箱的 Claude 账号也照这一项）。
  所以 App 的开关默认关、打开前弹**明确的不安全警告**（cca 先在 `mail.forwarder` 的页面 `message` 里说明、再发 `consent.mail_trust_forwarder` 确认；两处都讲清风险）。
  状态在 `account.mail.forwarder`（2.2，null = 没开）；经这个中转认的列表行带 `via: "forwarder"`（2.4），App 上标明「经可信中转（不安全）」。关闭是 `… off`。成功发 `result` 的 `mail_ready`。
- **Team 给的账号：Team 说了算**（3.7.11 起）：Team 给这台设备的账号（3.8.1 起三种工具的，以前只有 Claude 的）信任哪些转发中转由那个 Team 的配置定（管理员 `cca team forwarder`，4.14：给每个账号的，3.8.0 起加上单独给这个账号的；没写是一个都不信），
  这台设备上登记的不算数、也登记不了：`cca mail trust-forwarder <账号> <域名>` 不问、直接 `fail` 的 `mail_team`；`… off` 照样能清掉以前登记的（成功发 `result` 的 `mail_ready`）。
  状态在 `account.mail.team_forwarders`（2.2；有它时 `forwarder` 是 null）：App 不给开关，照它说「Team「名字」信任的转发中转 a、b（不安全）」（`domains` 是空的就说这个 Team
  不信任转发中转），`local` 不是 null 时另说一句这台设备登记的那个不算数。经这些中转认的列表行同样带 `via: "forwarder"`。Team 的名单第一次拿到、变了时 cca 在终端里说一声
  （不进 `_gui state` 的 `notices`），App 照 `mail.team_forwarders` 显示就行。
- **Team 给的 Gmail**（3.8.0 起）：Team 的管理员可以给它的账号（3.8.1 起三种工具的；按邮箱，同一个邮箱的几种账号共用）定一个收登录邮件的 Gmail（`cca team mail`，4.14；4.1.17 起也可以是 Team 默认的那个，这台设备上看不出分别），这个 Gmail 的应用专用密码跟着配置加密发给拿到这个账号的
  设备（不进这台设备的钥匙串）。这台设备就照它连（`_gui mail-list`、`mail open`、登录时盯着），默认那个、这台设备给它单独配的都不算数：`cca mail setup --account <账号>` 不问、
  直接 `fail` 的 `mail_team`；`mail forget --account` 照样能清掉这台设备以前单独配的（`result` 的 `mail_forgotten`）。状态在 `account.mail.team_gmail`（2.2）：App 不给「配置 / 更换」，
  照它说「用「名字」给的 Gmail 地址」，`local` 不是 null 时另说一句这台设备单独配的那个不算数。Team 的配置里去掉了就改回这台设备配的。

### 4.12 维护者的共享（3.6.0 去掉了）

3.6.0 以前的 cca 有维护者共享的账号（维护者的映射，默认关着）：「共享与同步」页的开关运行 `cca policy on`（提问会话：`policy.repo`、
`onboard.policy` 这两题，做完 `result` 的 `policy_on` / `policy_off`）、`cca policy off`（要同意 `policy_off`，共享的账号正在用时 `fail` 的
`policy_off_busy`），`state.config.policy` 说开没开。3.6.0 起去掉了，Team（4.14）代替它：账号和节点由 Team 的管理员定、给每台设备发邀请。
cca 升级后第一次运行时删掉本机的映射、deploy key 和经维护者的服务器同步来的数据（不带 Team 编号的那几份，见 1）；开着共享、又不在哪个 Team 里的
设备在终端里提醒一次（向 Team 的管理员要邀请链接，`cca team join`）。`cca policy …` 只说一句已经去掉了、退出码 1。
`config.policy` 总是关着的那一份、账号的 `can.policy_lock` 总是 false（2.2）：接口只加不删，cca 照旧给，App 不读；「共享与同步」页和它在侧栏的
那一行看 `hello.team`（有 Team 才有这一页）。

### 4.13 自己的同步服务器（3.5.3 去掉了）

3.5.2 的 cca 有 `cca hub`：自己部署一台同步服务器，把自己的几台设备加进去，同步这台设备自己的官方账号的设备统计、折合金额、记下的 API key
（`hello.hub`、`config.hubs` 里 `kind` 是 `own` 的那一项、`hub_…` 的事件和同意、`hub.join` / `hub.hosted` / `onboard.hub` 这几题）。3.5.3 起去掉了：
自己的几台设备之间同步改用 Team（4.14：建一个 Team（新建时选上这台设备自己的账号，或者之后 `cca team import <Team> --mine`），部署它的服务器，
再给别的设备发邀请）。以前加入过、部署过的设备，cca 升级后第一次运行时删掉本机记着的加入信息、密钥和经它同步来的数据（服务器上的不管）。
`hello` 没有 `hub` 了，旧版的 App 照它不显示那一块、不调 `cca hub`；部署 Team 的服务器沿用了那时的题号（`hub.deploy`、`hub.password`、
`hub.pubkey`；`hub.platform` 从这一版起不再用：托管平台只剩 Railway，不用问）、原因码 `hub_ssh` 和交给终端的 `hub_deploy`。

### 4.14 Team：`cca team`

一个 Team 是一组设备加一份配置（哪些账号、各走哪个节点），管理员的设备维护、给每台设备发邀请；设备统计、折合金额、记下的 API key、
远程会话的中转都经这个 Team 自己的服务器。以前维护者共享的账号（3.6.0 去掉了，4.12）、自己的几台设备之间同步（3.5.2 的自己的同步服务器，
3.5.3 去掉了，4.13）都改用它（设计和分阶段的计划在 docs/dev/team.md）。`hello.team` 是 1 时 App 才用下面这些。

- **`_gui state`**：`config.teams`——这台设备在的 Team，照加入的先后，每一项和下面 `team ls --json` 的 `teams[]` 一样；**一个都不在时没有这个字段**
  （当作 `[]`）。账号的 `team`（2.2）是哪个 Team 给的。App 按它筛选账号（侧栏、总览、菜单栏面板共用一个选择：全部 / 某个 Team / 不在 Team 里的；
  只管显示，不影响账号表、启动器和排序），在「共享与同步」页列出各个 Team。

- **只读**：`cca team ls --json` → `{"version": 1, "kind": "team_list", "teams": [{id, name, role: "admin" | "member", coadmin（3.6.15 起：这台设备是成员、建 Team 的设备给了它管理员身份；以前的 cca 没有这一项：false）, url, host, device,
  state: "local"（管理员还没接上服务器）| "pending"（还没同步过配置）| "ok" | "removed"（被管理员移除了）| "lost"（服务器的记录没了，等管理员登记回去）| "error",
  error, seq, accounts, joined_epoch, server_level, server_update, entries, via}]}`，只看本机记着的、不联网。`entries`、`via`（新加的）见下面「入口」。`server_level`（3.7.1 起，以前的 cca 没有）：上次同步配置时问到的服务端级别（服务器的 `GET /v1/version`；没有这个地址的旧服务器照 `/v1/health`：认手机的 3.7.0 是 1，更早的是 0），没问到过是 null；`server_update`（3.7.1 起）：这个级别比这一版 cca 要的低时是 `{level, need, why}`（`why` 是 cca 给的一句话：旧服务器少了什么），不用更新、不知道是 null。App 在「共享与同步」的 Team 下面提示：建 Team 的设备给「更新服务器…」（同「更新服务器、搬到别的服务器…」），别的设备只说请管理员更新；更新后 cca 同步一次就没了。管理员的 `cca team devices <Team> --json` → `{"version": 1, "kind": "team_devices",
  "team", "name", "accounts": {工具: {邮箱: 节点}}, "aliases": {邮箱: 别名}, "tool_aliases": {工具: {邮箱: 别名}}, "alias_lock": 别名锁定着没有, "mail_forwarders": [域名…], "account_forwarders": {邮箱: [域名…]}, "account_gmail": {邮箱: Gmail 地址}, "default_gmail": {"user": Gmail 地址 | null, "off": [邮箱…]}, "login_passwords": {工具: [邮箱…]},
  "ios_login": {"devices": {邮箱: Swipt 里的设备名}, "ssh": 手机接着的那台 Mac | null, "config_home": 那台 Mac 上的 Swipt 配置目录 | null, "ssh_key": 各台设备上的私钥路径 | null, "resolver": 设备解析程序的路径 | null,
    "hub_port": int | null, "hub_token_file": 那台 Mac 上的令牌文件路径 | null, "key_fingerprint": 配置里带着的 SSH 私钥的指纹 | null, "host_fingerprint": 那台 Mac 的主机密钥的指纹 | null, "resolver_over_ssh": 设备解析程序是不是在手机接着的那台 Mac 上（不是就在各台设备上）, "auto": 登录默认走 iPhone 没有}（`ssh_key` 起的几项 4.1.13 起有，两个指纹 4.1.19 起，`resolver_over_ssh` 4.2.2 起，旧版 cca 没有当作 false：没有 `auto` 时 App 不给「照这台 Mac 上的写」和那个开关）,
  "nodes": [配置里带着定义的节点的名字…], "entries": 入口 | null（新加的，见下面「入口」；没有这一项时 App 不给「入口」这一块）,
  "devices": [{dev, label, name, state: "local" | "invited" | "joined" | "expired" | "left" | "revoked"（`left`、`revoked` 3.6.6 起不再有：
  退出了的、移除了的不再记，3.6.5 及以前的 cca 还给，App 不列它们）, me, grants: "all" | {工具: [邮箱…]},
  seq, have, seen_age, expires_epoch, problem, role（3.6.15 起：`owner` 建 Team 的那台 | `admin` 别的管理员 | `member`；以前的 cca 没有）}]}`（先问一次服务器、可能顺带发布；`problem` 是和服务器对一遍时发现的、要告诉管理员的一句话，
  没有是 null；`name`、`accounts`、`aliases`、`nodes` 是这个 Team 的配置，管理页一次要到的就是这一份，旧一点的 cca 没有这四项）。
  别名按工具记（`tool_aliases`，3.5.3-beta.6 起：各工具各编各的号，同一个邮箱在 Claude、Codex 里可以叫得不一样），有它时照它；
  `aliases` 是按邮箱的那一份（每个邮箱用它最前面那个工具里的），3.5.3-beta.5 只有它。`alias_lock`（3.5.3-beta.7 起；没有这一项时 App 不给锁定的开关）
  见下面「锁定别名」；`mail_forwarders`（3.7.11 起；没有这一项时 App 不给这一行）、`account_forwarders`（3.8.0 起：单独给哪几个账号的，按邮箱，3.8.1 起三种工具的账号都可能有；`{}` 是没有；没有这一项时 App 不给「单独给一个账号…」）见下面「信任的转发中转」；`account_gmail`（3.8.0 起：给哪几个账号（按邮箱；3.8.1 起三种工具的）单独设了收登录邮件的 Gmail，只有地址、不带应用专用密码，`{}` 是没有；没有这一项时 App 不给这一块）、`default_gmail`（4.1.17 起：默认的那个，`user` 是 null 是没有；`off` 是说了不用默认的账号，没有默认的时是 `[]`。没有这一项时 App 不给默认的那一行、「改用默认的」「不用默认的」）见下面「收登录邮件的 Gmail」；`login_passwords`（3.8.9 起：给哪几个账号设了登录密码，按工具，只有邮箱、不带密码；登录用密码的工具（`codex`、`agy`）都列上，没设的是 `[]`，App 只给列着的工具的账号这一块；没有这一项时 App 不给这一块）见下面「登录密码」；`ios_login`（4.1.11 起：给哪几个账号指定了登录用的 iPhone，按邮箱，没指定的 `devices` 是 `{}`，和怎么连那些手机；没有这一项时 App 不给这一块）见下面「登录用的 iPhone」。设备只有一个名字：`label`（管理员起的，界面上只用它）；`name` 是它在服务器上的名字，3.5.3-beta.7 起和服务器对一遍时照
  `label` 改成一样的（以前的设备加入时报的是主机名），App 不显示。`seq`、`have` 只用来比新旧：App 只说「配置是最新的」「还没同步到最新的配置」，不说第几版。
- **新建**（`cca team new [名字] [--accounts all|none|工具:邮箱,…]`）：App 里不写名字，提问会话里问（`team.new`），再问这台设备上哪些账号放进去
  （`team.accounts`，3.5.5 起）；成了 `result` 的 `team_created`（这时 `config.teams` 里它的
  `state` 是 `local`：还没接上服务器）。**部署**（`cca team deploy <Team> [用户@主机 …]`）：经 SSH 把这个 Team 的同步服务器装到自己的
  服务器上、接上；App 里不写服务器，在提问会话里问（`hub.deploy`、`hub.password`、`hub.pubkey`，登录不上时的原因码是 `hub_ssh`，4.6）；
  成了 `result` 的 `team_deployed`（`message` 里说手机的网页端开没开、证书拿到没有），地址是内网的另有 `fail` 的 `team_lan`、换了服务器
  原来那台上没收尾成的有 `team_forward`（做完了、带着提醒）。一台服务器上每个 Team 一个服务（`cca-team-<编号的前 8 位>`，带远程会话的中转、
  手机的网页端和给网页端要证书的证书助手），再运行是更新。没有服务器的：`cca team hosted <Team>`（终端里：生成部署到托管平台 Railway 的文件和步骤）。
- **入口**（`cca team entry <Team> …`，新加的；docs/dev/team.md「入口」）：服务器之外的地址。入口是另一台机器上只转连接的小程序（`cca-core team-entry`），
  设备连不上服务器、连得上它时经它走：同步配置、设备统计、折合金额、远程会话的中转都一样，证书还是服务器的那张（入口看不到内容）。
  `config.teams[].entries` 是这台设备记着的入口（`主机:端口`，照配置里的先后；没有是 `[]`；这个 Team 用不了入口——还没接上服务器、
  服务器的证书是照证书机构验的——是 null，以前的 cca 没有这一项：App 都不给入口的那几样），`via` 是这台设备现在经哪一个走（上一次是经它
  连上服务器的；直接连着、没有入口是 null）。App 在 Team 的卡片上说有几个入口、现在走哪条路。
  - **看**：管理员的 `team devices --json` 带着 `entries`（这个 Team 用不了入口是 null）：`{"server": 服务器的主机:端口 | null, "direct": 这台设备
    现在直接连服务器, "max": 最多几个入口, "entries": [{n（序号，1 起）, host, url, id（入口的密钥的编号，16 个十六进制字符；成员的设备不知道：null）,
    state: "ok"（在转连接）| "quiet"（有一阵没连上服务器了）| "never"（服务器启动以来还没连上来过）| "unknown"（这台设备问不到：只有建 Team 的设备
    问得到）, seen_epoch（最近一次连上服务器；没有是 null）, using（这台设备现在经它走）, target（这台设备经 SSH 把它装在了哪台：`用户@主机`；
    不是这台设备装的是 null）, stale（它还指着换服务器以前的那台，要再运行一次 `add`）}], "leftovers": [{host, id, target}]（已经不是入口、
    这台设备装的程序还留在那台机器上的）, "notes": [给人看的提醒…]}`。建 Team 的设备问的时候顺带问一次服务器各个入口的状态，别的管理员
    只有名单（`state` 都是 `unknown`）。App 在展开的「设备和账号」里列成「入口」一块。`cca team entry <Team> ls --json` 是同一份，
    外面多 `"version": 1, "kind": "team_entries", "team", "name", "role": "owner" | "admin" | "member"`（成员的设备也问得到：只有地址）；
    App 不用它。
  - **添加**（`cca team entry <Team> add [[用户@]主机] [-p SSH 端口] [-i 私钥] [--port 端口] [--host 公网地址] [--docker | --systemd]`，只有建 Team 的
    设备能）：经 SSH 把入口装到另一台机器上、在服务器上登记、发布配置，再运行是更新（换了服务器以后让它改指新的那台）。App 里不写机器，和部署
    一样在提问会话里问（`hub.deploy`、`hub.password`、`hub.pubkey`；地址那一栏叫「机器地址」）；入口那一行的「更新…」（`target` 不是 null 的
    才有）带上 `target`（`cca team entry <Team> add <用户@主机>`）：是这台设备装过的那台时照样问 `hub.deploy`，预填它（SSH 端口照那一次的，
    登录照那一次写的私钥），不是的不问、直接装。成了 `result` 的 `team_entry_added`（`message` 说是装好了还是已更新），地址是内网的另有 `fail` 的
    `team_lan`，装好了这台设备自己经它连不上服务器（多半是防火墙没放行）另有 `team_entry_reach`（都是做完了、带着提醒）。自己在那台机器上
    用安装脚本装的：`cca team entry <Team> attach https://入口:端口 公钥`（只在命令行里）。
  - **去掉**（`cca team entry <Team> rm <序号 | 主机:端口> [--keep]`，只有建 Team 的设备能）：要同意（`team_entry_rm`，范围是 `<Team 的编号>:<主机:端口>`，
    默认否）；去掉登记、发布配置，这台设备经 SSH 装的接着卸掉那台机器上的（`--keep` 不卸）。App 里是提问会话（登录不了时和部署一样问
    `hub.password`、`hub.pubkey`）；成了 `result` 的 `team_entry_removed`（`message` 说卸掉了哪台上的哪个目录、还是留着），登记去掉了、
    那台机器上的没卸成是 `fail` 的 `team_ssh`、`team_install`……（原因里说怎么再试、怎么自己卸载）。删除 Team 时这台设备装的入口先一起卸掉
    （`consent.team_delete` 的 `detail` 里说），没卸成不拦着，`team_left` 的 `message` 说哪台上的没卸掉。
  - **手动加上地址**（`cca team entry <Team> use [https://入口:端口]`，谁都能用）：这台设备连不上服务器、手里的配置里又还没有入口（同步不到
    新的配置）时，把管理员告诉的入口地址加上。cca 先经它问一次服务器，证书对得上才记下、马上同步一次；App 里不写地址，在提问会话里问
    （`team.entry_use`）。成了 `result` 的 `team_entry_used`。
  - 换了服务器（`team deploy` 到另一台）以后登记跟着挪过去，这台设备经 SSH 装的入口还指着原来那台时有 `fail` 的 `team_entries_stale`
    （做完了、带着提醒：各运行一次 `add`）。服务器的证书是照证书机构验的（没有钉住的指纹）、没开远程会话的中转的 Team 没有入口
    （`team_no_pin`、`team_no_relay`）；最多 8 个（`team_full`）。
- **同步配置**（`cca team sync`）：各个 Team 同步一次，有新的一版马上照它改账号表、同步路由器。跑完为止。
- **加入**（`cca team join`）：提问会话（`team.join`：一个密文输入框，贴邀请链接）。邀请是凭证、只能用一次，只经提问会话的管道交给 cca。
  成了 `result` 的 `team_joined`；加入了、配置还没同步下来时前面有 `fail` 的 `team_sync`（退出码照样是 0）。这台设备在 Team 里的名字用管理员发邀请时
  给它起的（邀请里带着；旧版本发的邀请里没有：用主机名，管理员那边对一遍时改成它起的）。
- **退出**（`cca team leave [Team]`）：要同意（成员是 `team_leave`、管理员是 `team_delete`，范围都是 Team 的编号，默认否），成了 `result` 的 `team_left`。
  管理员退出就是**删除**这个 Team（`cca team leave <Team> [[用户@]主机] [-p 端口] [-i 私钥] [--dir 目录] [--keep-server]`，3.6.3 起）：同意以后先经 SSH
  卸掉它的同步服务器（`cca team deploy` 记下的那台；以前的版本部署的照部署的默认猜：`root@`服务器的地址、`/opt/cca-team-<编号的前 8 位>`；
  托管平台上的、自己配的不卸，`detail` 里说要自己去删），卸好了再删这台设备上的。App 里是提问会话（`Handoff.teamDelete`）：登录不了时和部署一样问密码
  （`hub.password`）、给出加公钥那一行（`hub.pubkey`），卸不掉时问要不要照样删、服务器留着（`team.keep_server`）；`result` 的 `message` 说卸掉了哪台上的
  哪个目录。命令行里没人能答时卸不掉就不删（`fail` 的 `team_ssh`、`team_install`、`team_taken`……，原因里说加 `--keep-server`）。成员退出照旧是无交互命令
  （先同意再重跑）。
- **管理员**（3.6.15 起，`cca team admin <Team> [ls | add <设备> | remove <设备>]`）：建 Team 的设备（`role` 是 `admin`、`coadmin` 是 false）给一台加入了的设备
  管理员身份 / 收回。要同意（`team_admin_add` / `team_admin_remove`，范围是设备编号，默认否），成了 `result` 的 `team_admin_added` / `team_admin_removed`。
  别的管理员（`coadmin` 是 true）能做管理员的事（设备、账号、节点、别名、导入导出），不能删除 Team、部署 / 更新服务器、授予收回管理员身份（`fail` 的 `team_owner`）：
  它的「更多」里只有「退出这个 Team…」（成员退出，`team_leave`）。建 Team 的那台、别的管理员的设备不能直接移除（`team_owner` / `team_admin_dev`：先收回）。
  两位管理员同时改时后改的那位是 `team_busy`（重新运行）；服务器太旧是 `team_old`。
- **移除设备**（`cca team revoke <Team> <设备>`）：要同意（`team_revoke`，范围是设备的编号，默认否），成了 `result` 的 `team_revoked`。
  3.6.6 起移除了的设备从 `team devices --json` 里去掉（自己退出了的，下次和服务器对一遍时也去掉），它同步过的折合金额服务器删掉。
- **邀请**（`cca team invite <Team> <名字> [--accounts all|none|工具:邮箱,…]`；还在这个 Team 里的别的设备已经叫这个名字时是 `team_name`，
  3.5.3-beta.7 起）：邀请链接只打到 stdout 一行（说明在 stderr），在 Claude Code 的
  会话里（有 `CLAUDECODE`、没有 `CCA_EVENTS`）不给。它是那台设备的密钥：App **只经内存里的管道**读这一行，放进剪贴板（标成机密、60 秒后清掉），
  不进被观察的状态、不显示在界面上。
- **改授权**（`cca team grant <Team> <设备编号> all | none | +工具:邮箱 | -工具:邮箱 …`，几项照先后做）、**改节点**
  （`cca team map <Team> <工具> <邮箱> <节点>`）：改完发布，管理员自己这台的账号表马上照它对一遍。跑完为止。
- **改设备的名字**（`cca team rename <Team> <设备编号> <新名字>`，3.5.3-beta.5 起；名字 1～64 个字符、不能有控制字符，还在这个 Team 里的
  别的设备已经叫它时是 `team_name`）：`team devices --json` 里它的 `label` 换成新名字；加入了的设备在服务器上的名字（`name`）也跟着改
  （被别的设备用了时服务器在后面加 `-2`：`label` 也记成它），那台设备下次同步配置时它的 `config.teams[].device` 跟着变。还没加入的加入以后照它改，
  已经不在的只改 `label`。
  没有交互，不发布配置（配置里没有设备的名字）。
- **改别名**（`cca team alias <Team> <工具:邮箱> <新别名>`，3.5.3-beta.5 起；3.5.3-beta.6 起别名按工具记，写 `工具:邮箱` 只改这个工具里的，
  只写邮箱改它在的每个工具里的——App 写 `工具:邮箱`）：改完发布，跑完为止（和 `map` 一样）。别名不合规、同一个工具里别的账号已经叫它是
  `team_alias`，Team 里没有这个账号是 `team_no_account`。没起过别名的账号管理员这边默认编成「Team 的名字-1」「Team 的名字-2」……（各工具各编各的，
  3.9.6 起照它在这个工具的账号列表里排第几编号：去掉、插进账号后面的跟着重新编号，不再有空着的号；3.9.5 及以前用过的号不再用，下次改配置时照位置重编；
  3.7.10 及以前是 `team-1`、`team-2`……；改了 Team 的名字，默认编的跟着换成新名字的）。写成「Team 的名字-数字」的样子时只能是它的位置编出来的那个
  （写别的号是 `team_alias`：会和照位置编的撞），`team-数字` 也不能写。各台设备上照 Team 给的用着的跟着改（`notices` 的 `policy_alias`），自己改过的不动；
  3.9.6 起管理员自己这台也跟着 Team 给的别名改（以前不动）。
- **锁定别名**（`cca team alias <Team> --lock | --unlock`，3.5.3-beta.7 起）：改完发布，跑完为止（和 `alias` 一样）。锁定了：各台设备上这个 Team
  给的账号照 Team 给的别名用，自己改过的换回来（`notices` 的 `policy_alias`），`cca rename` 改不了（账号的 `alias_locked`，失败的原因 `alias_locked`）；
  管理员自己这台的账号表照旧跟着 Team 给的别名（3.9.6 起，没锁定时也跟），不锁：还能自己改。管理员照样能改别名（`cca team alias`），各台设备跟着换。解开以后又能自己改，现在用着的不变。
  旧版本的 cca 不认得锁定：照没锁定的用，更新以后才换。一个账号在几个 Team 里时只有这台设备照的那个 Team 的锁定算数（没选过是先加入的那个；
  先加入的那个锁定了，选过别的也换回它给的）。
- **恢复默认别名**（`cca team reset-aliases [Team]`，3.8.6 起；成员、管理员的设备都能用）：这台设备上 Team 给了别名的账号（三种工具的）都改回
  Team 给的，记下用的是哪个 Team 的、以后跟着它改（这台设备是管理员的 Team 给的也跟）。有账号在几个 Team 里都有别名、没写 Team 时先问优先哪个
  （`alias.team_all`；它没给别名的账号照原来选的，没选过照加入的先后；先加入的那个锁定了别名时只能是它）；再列出要改的、问过（`alias.reset_all`）
  才改，都已经是 Team 给的时不问。新的别名被别的账号占着的这次不改，做完了说是哪几个（`fail` 的 `alias_invalid`，在 `result` 前面）；占着它的账号的
  别名是 Team 起的、现在没有 Team 给它别名了的（3.8.7 起），那个账号让出来、改回只写邮箱（单子里单独列出，`result` 的 `message` 说让了几个）；
  一个都改不了是 `fail` 的 `alias_invalid`；没有 Team 给了别名的账号是 `fail` 的 `alias_no_team`。做完 `result` 的 `alias_reset`（`key` 是 null）。
  只改一个账号：`rename KEY --team`（4.4）。旧版 cca 没有这条命令：App 只在有账号带着 `team_aliases`（2.2）时给这个按钮。
  不能交互时（手机上的远程管理）不问 `alias.reset_all`，改发同意 `alias_reset`（4.2，范围是要改的那张单子的编号）；`--hub <Team 编号>` 只算会话经这个 Team 的服务器
  中转的账号（远程管理用，App 不带）。
- **Team 不再给的账号**（`cca team dropped [delete|keep all|工具:邮箱…]`，3.9.6 起，`delete` 3.9.18 起；成员、管理员的设备都能用）：Team 不再给这台设备、
  这台设备本来就有的账号（账号的 `team_dropped`，2.2）删除还是保留。删除（`delete`）和 `cca rm` 一样：退出登录，删掉登录凭证、浏览器资料和账号目录（共享的会话、
  记忆和设置不受影响），先要同意 `dropped_delete`（4.2，范围是这几个账号目录名；终端里照 `cca rm` 问，默认不删）；桌面 App 还开着的账号是 `fail` 的 `app_running`
  （什么都没删）。保留（`keep`）：以后就是这台设备自己的账号，不再问。`park` 是 3.9.17 及以前的 App 用的，照样认：移出账号列表（从账号表去掉，登录目录和钥匙串
  留着，Team 再给回来时照原来的键加回去，和 Team 加进来的账号一样；还有命令行会话在运行的先不移，会话结束后的下一条命令再移）。写 `all` 是所有还没定的，
  `工具:邮箱`（工具是 `claude`、`codex`、`agy`）是其中几个；不是还没定的账号是 `fail` 的 `team_no_account`（什么都没改），写法不对是 `team_usage`。
  删了、移出了跟着同步路由器、改启动器（像 `team sync`）。做完 `result` 的 `team_dropped`（`message` 说删了、保留了哪个或几个，移出了几个、几个还有会话在运行
  等结束再移）。不写参数是在终端里列出来问（`cca team sync`、`team leave` 以后、终端里选账号以前也问；App、手机上不问：App 照 `team_dropped` 在提示条里问，
  手机经远程管理请电脑做）。旧版 cca 没有这条命令：App 只在有账号带着 `team_dropped` 时给提示条。
- **导出、导入、修改配置**（`hello.team_config`，3.6.14 起；管理员）：`cca team export <Team> <文件> [--force]` 把这个 Team 的配置（账号走哪个节点、
  别名、锁定别名、安装客户端用的节点、信任的转发中转（3.7.11 起：`mail_forwarders`，没设不写；3.8.0 起单独给账号的写在那个账号里，也叫 `mail_forwarders`；按邮箱记，同一个邮箱的几种账号写在其中一处就行，写了几处要写得一样，不一样时导入是 `team_file`）、给账号设的收登录邮件的 Gmail（最外层的 `inbox_app_passwords` 是收件邮箱 → 应用专用密码，一个邮箱写一次，账号里的 `verify_inbox` 是它用哪个，用它自己的邮箱收的不写，最外层的 `default_verify_inbox` 是默认的那个：账号里没写的都用它，写 `false` 的不用；没设不写，有的话文件的 `version` 是 8。以前的文件照样能导入：4.1.17 及以前最外层的两项叫 `verify_inboxes`、`verify_inbox`，version 2 … 7；3.8.0、3.8.1 的 version 1 写在账号里，`gmail` 和 `gmail_password`）、代理中转（最外层的 `relay`：有哪些中转、哪些节点经它；没定不写，写了的文件 `version` 是 4）、节点的定义；设备和各台设备能用哪些账号不在里面）写成一个 JSON 文件（只给自己读写：节点的定义、应用专用密码都是密钥），
  成了 `result` 的 `team_exported`；文件已经有了、没写 `--force` 是 `fail` 的 `team_file`（App 的保存面板问过覆盖，所以总是带 `--force`）。
  `cca team import <Team> <文件>` 照这样一个文件（导出的、改过的）整份换掉这个 Team 的配置：文件不对（不是导出的、写错了、有不认得的项、
  节点的定义内核认不出）是 `fail` 的 `team_file`（`message` 一处处说）；和现在的一样时直接 `result` 的 `team_imported`、不问；不一样时要同意
  （`team_config`，范围是 Team 的编号和这份文件的摘要，`detail` 一项一句，要去掉账号时默认否），换好、发布以后 `result` 的 `team_imported`（`message` 说几台设备的
  配置发布了新的一版）。问过同意以后文件又改过了不换：重跑时范围对不上，照新的内容再问（终端里同一次运行中改了是 `team_file`）。`cca team edit <Team>` 只在终端里（编辑器）：提问会话里发 `terminal` 事件
  （`code` 是 `team_edit`），App 直接交给终端（6）。
- **信任的转发中转**（`cca team forwarder <Team> [<账号>] [域名… | off]`，3.7.11 起；管理员）：这个 Team 给的账号（3.8.1 起三种工具的，以前只有 Claude 的）在各台设备上信任哪些转发中转（4.11，不安全）。
  不写域名是看现在的（只说一句话；App 读 `team devices --json` 的 `mail_forwarders`，`[]` 是一个都不信）；写了是换成这些（几个域名用空格或逗号隔开，大写照小写认，
  每一项也认它的子域名；`off` 是一个都不信）：不是域名、是公共邮箱的域名（gmail.com、qq.com 这类）或者公共的后缀（co.uk 这类）是 `team_domain`；比现在宽（多了现在的
  盖不住的域名）要同意（`team_forwarders`，4.2，默认否），窄了、去掉不问；改完给拿到这些账号的设备发布，跑完为止（和 `alias` 一样）。导入的文件让名单变宽时先问
  `team_config`、再问 `team_forwarders`。带着的同意不是这一份名单的是 `team_consent`。设备上照它（4.11）：以前的 cca 不认得这一项，照一个都不信用；
  以前的 cca 当管理员发布配置时会把它丢掉（各台设备上就一个都不信了），几位管理员要一起更新。
  3.8.0 起还能单独给一个账号（`<账号>` 写它的邮箱，或者 `工具:邮箱`；按邮箱记，同一个邮箱的几种账号共用；App 有 `team devices --json` 的 `account_forwarders` 才给）：这个账号信任的是给每个账号的
  加上单独给它的，`off` 只去掉单独给它的；比它原来单独的宽（哪怕已经在给每个账号的里面）同样要同意，只发布给拿到这个账号的设备。这个 Team 里没有这个
  账号是 `team_no_account`（3.8.0 只认 Claude 的账号，写的是别的工具的是 `team_usage`）。以前的 cca 不认得单独给的：那里这个账号只照给每个账号的。
- **收登录邮件的 Gmail**（`cca team mail <Team> [<账号> [<Gmail 地址> | --default | off]]`，3.8.0 起；`cca team mail <Team> --default [<Gmail 地址> | off]`，4.1.17 起；管理员）：这个 Team 给的账号（3.8.1 起三种工具的，以前只有 Claude 的；按邮箱，同一个邮箱的几种账号共用）在各台设备上用哪个 Gmail 收登录邮件（4.11「Team 给的 Gmail」）。
  不写账号是看现在的（只说话；App 读 `team devices --json` 的 `account_gmail`）；写了账号（邮箱，可以写 `工具:邮箱`，像 `codex:bob@example.com`；3.8.0 只认 `claude:邮箱`）是给它设：问 Gmail 地址（写了就不问）和它的应用专用密码
  （App 里是提问会话 `team.mail` 一页，终端里是 `team.mail_address`、`team.mail_password`），cca 经这台设备连 Gmail 的方式登录一次核对过才存（Gmail 不认、地址不对时带着原因重问，
  连不上是 `fail` 的 `mail_connect`），再发布给拿到这个账号的设备，`result` 的 `team_mail`；`off` 是不再给（无交互命令，同样是 `result` 的 `team_mail`；各台设备改回它们自己配的）。
  不用同意。这个 Team 里没有这个账号是 `team_no_account`（3.8.0 只认 Claude 的账号，写的是别的工具的是 `team_usage`）。导入的文件里给的不登录核对（`detail` 里说一声）。应用专用密码跟着配置加密
  发给拿到这个账号的设备，那台设备的用户读得到它：最好每个账号用一个只收它的登录邮件的 Gmail；移除了设备收不回它已经拿到的密码，要在 Google 那边撤销、建一个新的再设。
  以前的 cca 不认得这一项（那里照它自己配的）；以前的 cca 当管理员发布配置时会把它丢掉，几位管理员要一起更新。
  默认的那个（4.1.17 起）：账号写成 `--default` 是给 Team 设、换默认的（同样问、核对），没单独设的账号都用它，以后加进来的也是；`--default off` 是不再有默认的（单独设了的不变）。
  `<账号> --default` 是让这个账号改用默认的（去掉单独设的；还没有默认的是 `team_mail_default`），单独设成和默认的一样的地址也算跟着默认的；有默认的时 `<账号> off` 是连默认的也不给它。
  发布时 cca 替跟着默认的账号填好，设备那头和单独设的一样（以前的 cca 也照它）；以前的 cca 当管理员发布时不会填，几位管理员同样要一起更新。这些账号的登录邮件都在一个 Gmail 里：
  只拿到其中一个账号的设备也读得到别的账号的，App 在这一块里写明，设备不都信得过的给账号单独设。
- **登录密码**（`cca team password <Team> [<账号> [off]]`，3.8.9 起；管理员）：这个 Team 给的 ChatGPT、Gemini 账号的登录密码（按工具记：同一个邮箱的两种账号各是各的；Claude 账号的登录不用密码）。
  跟着配置加密发给拿到这个账号的设备，那里登录它时 cca 在它专属的 Chrome 里自动填好、提交（经 macOS 的辅助功能，只填在 `auth.openai.com`、`accounts.google.com` 的登录页上、页面上是这个账号时；
  运行 cca 的终端要被允许用辅助功能，App 里登录用的是系统自带的「终端」）。不写账号是看现在的（只说话；App 读 `team devices --json` 的 `login_passwords`）；写了账号（`工具:邮箱`，像 `agy:bob@example.com`；
  这个 Team 里只有一种用密码登录的账号是这个邮箱时也可以只写邮箱）是给它设：问两遍密码（App 里是提问会话 `team.password` 一页，终端里是 `team.password_new`、`team.password_again`），
  经 stdin 交给辅助程序，不登录核对，存上、发布给拿到这个账号的设备，`result` 的 `team_password`；`off` 是不再给（无交互命令，同样是 `result` 的 `team_password`；各台设备登录时改回自己输）。
  不用同意。这个 Team 里没有这个账号是 `team_no_account`，写的是 Claude 账号是 `team_unsupported`，只写了邮箱、两种账号都有是 `team_ambiguous`，密码的样子不对（空的、有换行这些控制字符、超过 256 个字节）是 `team_bad_password`。
  导入、导出的文件里是账号那一行的 `password`（version 3）。拿到这个账号的设备的用户读得到这个密码：只把这个账号给信得过的设备；移除了设备收不回它已经拿到的密码，要在 OpenAI、Google 那边改密码再设。
  以前的 cca 不认得这一项（那里照旧自己输）；以前的 cca 当管理员发布配置时会把它丢掉，几位管理员要一起更新。
- **登录用的 iPhone**（`cca team ios <Team> [<账号> [<设备名> | off]]`、`cca team ios <Team> --from-here | --host | --auto on|off`，4.1.11 起；管理员）：这个 Team 给的账号在哪台 iPhone 上登录（Swipt 里的设备名；按邮箱记，同一个邮箱的几种账号共用），
  和怎么连那些 iPhone：同 `cca ios setup` 的六项（控机的 SSH 地址、登录它的 SSH 私钥、控机上的 Swipt 配置目录、设备解析程序、Device Hub 的端口和控机上的令牌文件），再加登录默认走不走 iPhone（`auto`，没写是走；4.1.11、4.1.12 只有 SSH 地址和配置目录）。
  也可以只写其中几项、只写手机或者只写怎么连。跟着配置加密发给拿到这个 Team 的账号的设备：那里什么都不用配，登录时直接照它（4.15「用 Team 的设置」），自己配过、自己绑定了设备的照自己的。
  设备名只写后面一截（`SE3-1`）也认得，cca 登录时到那台 Mac 上找完整的名字。SSH 私钥放进配置的是内容（4.1.19 起；以前只写它在各台设备上的路径，照样认）：写的是这台设备上的文件，新设备不用自己备；换上一把新的先问同意（`team_ios_key`，4.2）。那台 Mac 的主机密钥照这台设备的 known_hosts 一起放进去，
  各台设备连它时只认这一把，第一次连以前也记进自己的 known_hosts；这台设备没连过那台 Mac 时没有，各台设备第一次连上时各自记下（cca 说一声）。Swipt 的令牌不在里面，留在那台 Mac 上。不写账号是看现在的（只说话；App 读 `team devices --json` 的 `ios_login`）；
  设备解析程序在各台设备上运行：每台都要装，那里的人同意过才用（`ios_import`，4.2）。`--resolver-over-ssh on`（4.2.2 起；控机的地址、程序的路径都要有）是它就在手机接着的那台 Mac 上，`--resolver` 写的是那里的路径：各台设备登录时 cca 用上面的 SSH 在那里运行它，只有这一份，不用各自装、各自同意；请求里没有那台设备上的别名、怎么连控机，它给的 SSH 地址不算数。
  写了账号不写设备名是问（`team.ios_device`）；`--from-here` 整份照这台设备上配的写（家目录里的路径写成 `~/…`；这台设备上没配过是 `team_ios_host`），`--host` 是一页六项的表单（`team.ios_host`，控机的地址、程序都写了的再问程序在哪台机器上：`team.ios_resolver`；命令行里也能写 `--ssh`、`--ssh-key`、`--swipt-config`、`--resolver`、`--resolver-over-ssh`、`--hub-port`、`--hub-token-file`，只改写了的那几项），
  `--auto` 单独改默认；存上、发布，`result` 的 `team_ios`；`off` 是不再指定（无交互命令，同样是 `team_ios`）。
  别的几项不用同意。这个 Team 里没有这个账号是 `team_no_account`，设备名、怎么连写得不对（私钥这台设备上没有、带着口令也是）是 `team_ios_device`、`team_ios_host`。导入、导出的文件里是账号那一行的 `ios_device` 和最外层的 `ios_login`（只写了 SSH 地址、配置目录的是 version 5，用到别的几项的是 6，带着 SSH 私钥、主机密钥的是 9，写了 `resolver_over_ssh` 的是 10：以前的 cca 导不进去，不会丢着几项导）。
  以前的 cca 不认得这一项（那里照自己配的；4.1.11、4.1.12 只认 SSH 地址和配置目录，要设备解析程序才找得到手机的账号在那里照平常的方式登录；4.1.18 和以前的不认配置里的私钥，用那台设备自己的；不认 `resolver_over_ssh` 的照旧当成各台设备上的程序：那里有它、同意过才用）；以前的 cca 当管理员发布配置时会把不认得的几项丢掉，几位管理员要一起更新。
- **浏览器服务**（4.1.0 起；docs/dev/browser.md「套餐」「配置的同步」）：一个 Team 激活以后，它的设备能下载账号专属的浏览器（CCA-Chromium）、给几个账号启用独立浏览器，付费的还能把资料加密存到云端。分几档（2.2 的 `config.browser_plans`），
  只差给多少。`config.teams[].browser_plan`（`team ls --json`、`team devices --json` 的也是）：没激活过、也没给账号启用过是 null（旧版 cca 没有这个字段），不然是
  `{"activated": true, "plan": "max", "label": "Max", "tier": "advanced", "next": {"id": "ultra", "label": "Ultra", "tier": "premium"} | null, "paid": true, "max_profiles": 60, "used_profiles": 3, "max_seats": 10000, "vault_versions": 20,
  "vault_max_bytes": 20971520, "expires_epoch": 1825577000, "expired": false, "later": [{"plan": "pro", "label": "Pro", "days": 120}], "endpoint": "https://…" | null, "browser_profiles": {工具: [启用了独立浏览器的账号的邮箱…]}, "browser_configs": {工具: {邮箱: {"rev", "at_epoch", "by", "model", "chip", "host"?}}}, "idle_profiles": {工具: [还没启用的账号的邮箱…]} | null}`：
  `label`、`tier`、`next`（往上一档，名额要比现在的多；没有是 null）、`browser_configs`（给它们定的浏览器配置是什么样的电脑、第几版；用每台 Mac 自己的真实硬件时带 `"host": true`、`chip` 是 null）、`idle_profiles`（「启用账号」列它们；只给管得了这个 Team 的设备，成员的是 null）是新加的：没有 `label` 时 App 照 `plan` 写（首字母大写），`tier` 没有、不认识时只写名字。没激活的 `activated` 是 false、`plan` 是 `free`。`later`（新加的）：这一档用完以后接着用的（升档时原来剩的、排在后面的低一档的激活码），照先后，没有是空数组：App 在用到哪天后面接一句「之后接着用 X」；
  `expires_epoch`：免费版不到期，是 null；`expired`：到期了——启用过的账号照常打得开，再启用按免费版算、云端存不了新的（以前存的取得回来），直到续上。`max_seats` 是以前的设备上限，现在不限设备（写 10000），App 不再显示。
  这几档说的是 Team 的浏览器服务，和账号自己的套餐（`plan_tier`）是两回事：App 用同一套徽标，只放在 Team 那一块和账号页的「浏览器」一节里。
  - **激活**（`cca team activate <Team>`；管理员的设备）：提问会话。还没激活的开免费版（什么都不问），到期了的先和授权网关对一遍，还是到期就接着问 `team.upgrade`；`--code` 直接输激活码。成了 `result` 的 `team_activated`，`message` 说是哪一档、天数怎么算的。
  - **升级、续费**（`cca team upgrade <Team>`，`hello.team_upgrade`；管理员的设备）：提问会话。选一种（`team.upgrade`），cca 用系统默认的浏览器打开付款页、等着付好（`team.pay`），付好了自己换上；有激活码的也在这里输。授权网关没有开通在线付款时直接问激活码。
    价钱只在问的那一刻从授权网关拿（`team.upgrade` 的选项里），state 里没有。一次付清，到期不会自动扣款。等着付的时候关掉了那一页、退出了 App 也没关系：这一笔记着，付好以后下一次运行 cca 时在后台换上，或者再点一次「升级、续费…」。做完也是 `team_activated`。
    在线付的和激活码换来的天数一样算：同一档的接着往后加；更大的马上换上，原来剩的天数留着，等大的用完接着用；更小的排在后面。一个激活码只给一个 Team 用，同一个码在同一个 Team 再输一次什么都不变。退了款的不作数，
    各台设备过几天自己和授权网关对一遍（`cca _team-sync` 里，docs/dev/browser.md「授权网关」），换成免费版。
  - **启用哪些账号**（`cca team browser-profile <Team> add|rm <工具:邮箱>`、`swap <换下的> <换上的>`）：改完和网关对一遍、发布；`result` 的 `team_browser_profile`。名额满了是 `team_profile_limit`，免费版移出的名额 72 小时后才空出来（`team_swap_cooldown`）。
  - **给账号定的配置**（`cca team browser-config <Team> set <工具:邮箱>` 是用这台 Mac 现在的那一份，`new <工具:邮箱> [机型的编号 [系统的版本]]` 是重新生成一份）：启用独立浏览器的账号在发布时自动定下一份，跟着配置加密发给拿到这个账号的设备，
    各台 Mac 用同一份（2.2 账号的 `browser.config`）；改完发布，`result` 的 `team_browser_config`。没启用独立浏览器的是 `team_no_slot`，这台 Mac 上没有它的是 `team_no_local`，不认得的机型、这一款装不了的系统是 `team_bad_model`。给账号指定机型和系统从账号页走（`browser config set`，4.4b）：在现在这一份上改，不另外抽。
  - **各档对照**：`cca team plans [--json]`（`plans` 就是 `config.browser_plans`；App 读 state 的那一份）。
- 失败的原因（`fail` 事件的 `code`）是 `team_` 加上辅助程序的原因码：`team_link`、`team_name`、`team_joined`（已经在这个 Team 里）、`team_denied`、
  `team_expired`、`team_used`、`team_taken`、`team_full`、`team_pin`、`team_cert`、`team_unreachable`、`team_old`（不是 Team 的服务器）、`team_clock`、
  `team_busy`、`team_sign`、`team_key`（根密钥不见了）、`team_server`、`team_no_team`、`team_not_admin`、`team_not_attached`、`team_no_device`、`team_self`、
  `team_alias`、`team_no_account`、`team_unsupported`、`team_ambiguous`、`team_bad_password`（3.8.9 起，`cca team password`：见上面「登录密码」）、`team_mail_default`（4.1.17 起，`cca team mail <Team> <账号> --default`：这个 Team 还没有默认的 Gmail）、`team_ios_device`、`team_ios_host`（4.1.11 起，`cca team ios`：见上面「登录用的 iPhone」）、`ios_no_team`、`ios_program`（4.1.13 起，`cca ios import`：没有哪个 Team 写了怎么连手机；它的设备解析程序这台设备上没有、运行不了，4.15）、`team_domain`、`team_consent`（3.7.11 起：信任的转发中转写的不是域名、是公共邮箱的域名或者公共的后缀；带着的同意不是这一份名单的）、`team_accounts`（`cca team new --accounts` 写的账号这台设备上没有、不能放：什么都没建）、几位管理员（3.6.15 起）的 `team_owner`（只有建 Team 的设备能做；4.1.2 起 Team 给的账号的 `browser push` 也是，4.4b）、`team_already`（已经是管理员）、`team_not_admin_dev`（收回时：它本来就不是管理员）、`team_state`（还没加入、公钥没核对过的设备不能当管理员）、`team_admin_dev`（移除时：它还是管理员，先收回）、节点（`cca team node`，3.5.3-beta.8 起，只在命令行里）的 `team_no_node`、`team_node`（节点的定义不合格）、`team_node_used`（还有账号、
  别的节点、安装客户端用着它，或者它是中转）、代理中转（`cca team relay`，新加的，只在命令行里）的 `team_relay`（这个节点不能当中转、还不是中转、不能再经中转连）、
  浏览器服务（4.1.0 起，见上面）的 `team_bad_code`、`team_denied`（激活码用在别的 Team 上了、天数用完了、退款作废了，`message` 说是哪一种）、`team_auth`、`team_quota`、`team_busy`（也是这个网络今天开的免费版太多了）、`team_free_team_limit`（一台设备上最多 2 个免费版的 Team）、`team_profile_limit`、`team_swap_cooldown`、`team_not_found`（授权网关还没有更新）、在线付款的 `team_pay_closed`（付款页过期了，没有扣钱）、`team_pay_refunded`（这一笔的钱退回去了）、`team_pay_pending`（没等到结果，付过的以后自己换上）、`team_pay_missing`（授权网关那里没有这一笔）、`team_pay_off`（没有开通在线付款）、`team_bad_offer`（不卖这一种了）、`team_no_slot`、`team_no_local`、`team_bad_model`、`team_bad_plan`，
  入口（`cca team entry`，新加的，见上面「入口」）的 `team_no_entry`（没有这个入口）、`team_no_relay`、`team_no_pin`、`team_entry_key`（`attach` 写的公钥不对）、`team_entry_to`（那台机器连不上服务器的数据端口）、`team_full`、`team_host`、`team_pin`、`team_unreachable`、`team_old`、`team_clock`（那台机器的时钟差得太多），
  `team_usage`、`team_url`、`team_file`（导入、导出的文件不对、写不了，3.6.14 起也是导入的节点定义内核认不出）、`team_publish`（配置没存上：原因在说明里，连不上、被限流也是它），部署（`cca team deploy`）、删除 Team 时卸载
  （`cca team leave`）那一步的
  `team_ssh`、`team_ssh_hostkey`、`team_ssh_denied`、`team_root`、`team_deps`、`team_image`、`team_port`、`team_taken`、`team_host`、`team_start`、
  `team_install`（SSH、服务器上的安装脚本说的，见 docs/dev/team.md「经 SSH 装」；卸载时目录里没装也是 `team_install`；这一份 cca 没带 Linux 的服务端程序——安装脚本、托管平台的部署文件（`team hosted`）要带的就是它——也是 `team_install`，原因里说重新安装 cca）；做完了、带着的提醒（退出码 0）：`team_sync`、`team_publish`（邀请发了、配置还没存上）、`team_lan`、`team_entry_reach`、`team_entries_stale`（入口，见上面）、`team_forward`（换了服务器、
  原来那台上没收尾成）。App 不按这些原因码分别处理：`fail` 事件的 `message` 照原样显示。

### 4.15 iOS 远程设备登录：账号页的「iOS 登录」一节

要 `hello.ios_login` 且账号的 `can.ios_login` 为真（三种工具的官方账号）。通过 Swipt 在绑定、Team 指定或解析出的远程 iPhone 上打开 OAuth 登录页（`@icloud.com`、`@me.com`、`@mac.com` 默认用 Safari，其余邮箱默认用 Chrome），完成授权后自动提取回调网址或授权码回传给本机的 `claude` / `codex` / `agy`，最后清空手机剪贴板并锁屏。账号绑定按邮箱记：同一个邮箱的 Claude、ChatGPT、Gemini 账号共用同一份配置。登录网址、state、Team 登录密码只经 `swipt repl run` 的内存 stdin 传入，绝不出现在命令行参数、环境变量或事件文件里。

- **用哪台手机**：命令行写明的（`--ios <设备名>`）→ 这台设备上单独绑定的 → Team 指定的（4.1.11 起，4.14「登录用的 iPhone」：这台设备上什么都不用配）→ 设备解析程序找的（这台设备上全局配的，没配时是 Team 写的，4.1.13 起）。解析程序和 Team 指定的都有时，由解析程序准备 Team 指定的那台（请求里带着 `device`），
  给的是别的手机就停下（`fail` 说两边对不上）。Team 指定的手机现在用不了（连不上那台 Mac、没登记这台手机）：写明了 `--ios` 的（App 的「在 iOS 设备上登录」）是 `fail`，原因在 `message`，失败页上给「改在这台 Mac 上登录」（`login <账号> --local`，走终端交接）；
  终端里没写 `--ios` 的说一声、照平常的方式登录。这台设备上不想用它：`ios auto off --account <账号>`，或者自己绑定别的。
- **用 Team 的设置**（4.1.13 起；怎么连那些手机，4.14「登录用的 iPhone」）：登录 Team 给的账号时，怎么连照先后是：这个账号单独绑定时写的 → 这台设备上 `ios setup` 配的（配了哪几项照哪几项：控机不一样时 Team 的私钥、主机密钥、目录、Hub 都不用；自己写的私钥这台设备上没有时用 Team 给的）→ Team 写的，现用现读，不抄进这台设备的设置里：管理员改了，下次同步配置以后就照新的。
  Team 写的设备解析程序在手机接着的那台 Mac 上的（`resolver_over_ssh`），经 SSH 在那里运行，不用同意；没写 `--ios` 的登录先看一眼连不连得上、那里有没有它，不行的和上面「Team 指定的手机现在用不了」一样。别的是在这台设备上运行的，没同意过不运行：登录、`ios test` 要用到它时当场问（`ios_import`，4.2），同意了接着往下走；没同意、没法问（不是提问会话，也不在终端里）时，默认走手机的登录（没写 `--ios`）说一声、照平常的方式登录，写明 `--ios` 的登录和测试停下，原来的登录还在。这台设备上没有它的不问，也是这样。
  `cca [codex|agy] ios import [<Team>]`（无交互命令；先和 Team 同步一次，一次最多问每个 Team 一回）：同意它的解析程序、去掉这台设备上自己配的几项（这台设备上单独绑定的手机不变），一次说清楚、一起问；做完、本来就照着它都是 `ios_ready`。没有哪个 Team 写了是 `ios_no_team`；它的解析程序这台设备上没有、运行不了是 `ios_program`（`message` 里有它的路径）。
  `ios forget --team <Team>` 是不再运行它的解析程序（`ios_forgotten`）。App 照 `config.ios_login.teams[].state` 在账号页「iOS 登录」里说一句：`ask` 给「同意运行…」（`import`），`missing` 给「填它的路径…」（`ios setup`），`own` 给「改用 Team 的…」（`import`）；在这台设备上同意过的，「配置」菜单里有「不再运行…的设备解析程序」。
- **绑定设备**（`cca [codex|agy] ios bind <账号>`）：提问会话（`ios.bind`），填 Swipt 设备名、手机浏览器（`auto` / `safari` / `chrome`）及可选的单独 SSH / 配置目录；成功发 `result` 的 `ios_ready`。
- **全局设置**（`cca [codex|agy] ios setup`）：提问会话（`ios.setup`），填控机 SSH 地址、SSH 私钥路径、Swipt 配置目录、外部设备解析程序路径及可选的 Device Hub 端口与令牌路径；成功发 `result` 的 `ios_ready`。
- **连通测试**（`cca [codex|agy] ios test [<账号>]`）：无交互命令，经 Swipt 读取设备名、系统版本与锁屏状态；成功发 `result` 的 `ios_tested`。这个账号要先经 Team 的设备解析程序、还没同意过的，先发 `consent` 的 `ios_import`（4.1.13 起），同意了 App 带着授权重跑。
- **在 iOS 设备上登录**（`cca [codex|agy] login <账号> --ios`）：提问会话。平时无需任何回答直接完成并锁屏，发 `result` 的 `ios_logged_in`；若手机登录页遇到人机验证或两步验证，cca 不点击验证码，保持手机亮屏并发出 `ask` 的 `ios.verify`，用户完成验证后点继续，cca 接着操作、取回授权码并锁屏。账号的 `ios_login.ready && ios_login.auto` 为真时，点账号页的「登录…」也直接走这条提问会话；菜单里另留「在终端里用本机浏览器登录…」（`--local`）。
  要几分钟，所以 App 把它放在自己的窗口里，主窗口照常用、别的提问会话照样开得了，只有这个账号在忙（登录的命令从头到尾用着它现在的键：不改名、不删）。同一时间只在手机上登录一个；ChatGPT 账号在哪登录都一次一个（都要这台机器的 1455 端口）。关掉窗口登录照常进行，cca 问话、没登录成时 App 再把它打开。
- **脚本没走完时**（4.1.13 起）：登录的脚本停在找不到按钮、打不开 App 这些地方（不是要人验证的），cca 可以请一个 Gemini 账号接着做：用它经 cca 启动一个 Antigravity（Gemini Helium，medium），看着手机的截图一步一步地点、填、翻，只操作得了这台手机。登录页、信箱里看得到的内容会发给 Google；密码、登录网址、授权码不给它看，要填的由 cca 填。
  请谁照 `config.ios_login.helper`：没选过的、选的那个额度用完了的当场问（`ios.helper`）；没法问的（不是提问会话，也不在终端里）、没有登录着又还有额度的 Gemini 账号时不请，照脚本说的收场。App 在账号页「配置」菜单里给「脚本没走完时请 Gemini 接着做（所有账号）」：`ios setup --helper <账号的键>|ask|off`（无交互命令，`result` 的 `ios_ready`；没有这个账号、它没登录是 `fail`）。
  它每做一步 cca 往 stderr 说一声（流程页显示它的最后一行），最多 40 步、8 分钟（Codex 的登录从头到尾只等 10 分钟：剩得不够的不请）；手机的实时画面照样看得到。它说要人来的（人机验证、两步验证）照样问 `ios.verify`。它也没做成时，`fail` 的 `message` 里先是脚本为什么停下、后是它为什么没成。
- **手机的实时画面**（4.1.11 起）：控机上在跑 `swipt-server hub` 时，登录从找手机到锁屏前都看得到手机。cca 在本机 `127.0.0.1` 开一个只活这一次的桥（控机侧读取 `hub-token` 注入握手，令牌绝不进 `~/.cca`、参数、环境或事件文件），
  地址、现在能不能操作都经 `screen` 事件（4.1）给 App，App 放在登录窗口的左边，换页时不断开；关掉窗口就断开，再打开照最后一条 `screen` 重新连。cca 操作的时候只能看：点按、按键、文字由那个桥拦下，不靠 App 自己守着（App 也不发）；停下来要人验证的那一段才放行（鼠标、键盘、⌘V、主屏幕 / 电源 / 解锁）。
  拿到授权码后 cca 先结束画面、再锁屏（画面断开的那条系统通知就不会挡着下一次登录）。看不了时（控机上没有在跑 Hub、连不上）发带 `why` 的 `screen`，登录照样；设备解析程序还在准备手机时看不了的先不说，等它准备好了再看一次。原因 App 写在画面的位置上，`ios.verify` 那一页也看得到：那一页的说明可能刚写着画面还在连。终端里登录的在浏览器里打开同一个画面的本机网页（经 SSH 连过来的不开）；浏览器要能解 HEVC（Safari、Chrome）。
  不想看：`ios setup --screen off`（无交互命令，`result` 的 `ios_ready`；`config.ios_login.screen`），停下来要人验证时照样给画面（答完了就收走）：那时是用来操作的。
- **开关默认与移除**（`cca [codex|agy] ios auto on|off [--account <账号>]`、`ios forget [--account <账号> | --default | --team <Team>]`）：无交互命令，发 `result` 的 `ios_ready` / `ios_forgotten`。`auto` 在这台设备上没开关过时照给这个账号的 Team 的（4.1.13 起；Team 没说是开着）；`--default` 只去掉全局的几项，各账号绑定的手机、同意过的解析程序都留着。
- **等多久**：由外部设备解析程序准备手机的（4.1.13 起看 `ios_login.prepares`，`held` 是 `ask` 的同意以后也是；以前的 cca 是 `source` 为 `resolver`），测试和登录都先等它准备好（换代理、改定位），可能要几分钟；开始前 cca 往 stderr 说一声（流程页显示它的最后一行）。cca 一次最多等它 10 分钟，找手机和收尾（锁屏在最后）各算各的。App 不另设上限：`ios test` 跑完为止（见 1），登录是提问会话，本来就不限时。重新登录时先找到手机，再退出账号现在的登录：没找到时原来的登录还在。
- **没成时**：测试、登录的最后一条 `fail`（`error`）说的是原因（设备解析程序说的那一句、连不上控机、swipt 报的错、登录命令最后说的那句）。外面的程序说的缩成一句：带出来的整条命令（ssh 的地址、密钥路径、脚本）只留程序名，太长的去掉中间；没说原因就退出的，用它 stderr 的最后一行。4.1.9 和以前的 cca 不发，App 只写得出退出码，原因在「详情」里。

## 5. `cca gui`

- `cca gui`：打开 App；没装、或者版本和 cca 不同，先下载装好（只装和当前 cca 版本号相同的 App）。
- `cca gui update [--relaunch PID]`：下载校验好和 cca 同版本的 App；App 开着时先放着（`hello.gui.staged_version`），等它退出再换；
  给了 `--relaunch PID` 就等这个进程退出（最多 60 秒）后换上并重新打开。
- `cca gui` 和重新打开时带 `--args --window`：App 平时在后台启动，只有这样启动才开主窗口。App 已经开着时 `open` 不传参数，App 收到“重新打开”，同样显示主窗口。
- App 的「更新并重新打开」分两步：先照常运行 `cca gui update`（不带 `--relaunch`，等它结束，失败就显示原因、App 照常开着）；成功后
  （新版本已经下载好放着）再脱离 App 运行 `cca gui update --relaunch <自己的 pid>`（不设 CCA_EVENTS、不限时，输出接到文件），然后退出。
- 同一时间只开一份：cca 只安装、只更新 `~/Applications/cca.app`，自己放在别处的也打得开（macOS 按路径认，两份能一起开着）。App 启动时看自己是不是
  这一份（`CCA_GUI_APP` 换路径，和 cca 一样）：不是、这一份又在，就打开它、自己退出；没有这一份时让给先开着的。是这一份时，别处还有开着的、`/Applications`
  里还留着一份的，窗口顶上提示，用户点了才请它退出、移到废纸篓。开发模式（`CCA_GUI_CCA`）、演示数据、`macos/build/cca.app` 不管。
- `cca gui remove`：删掉 App，连同它留在 `~/Library` 里的缓存、窗口状态和设置（`defaults delete` 之后把空的设置文件也删掉）。
- 发布：每个版本的 GitHub Release 附带 `cca-app.zip` 和 `cca-app.zip.sig`（`ssh-keygen -Y sign`，命名空间 `cca-app`，和 cca 本身的签名
  `cca-release` 分开）；装在 `~/Applications/cca.app`（bundle id `local.cca.app`）。用 curl 下载、校验后解开，不经浏览器，所以没有隔离标记，
  Gatekeeper 不拦；自己用浏览器下载 zip 会被拦。
- 自动更新：cca 自动更新后，下一次运行 cca 时在后台下载对应版本的 App（App 开着就先放着）。
- 开发模式（cca 旁边有 `.git`）：`cca gui` 用 `macos/build.sh` 从源码编译，打开 `macos/build/cca.app`，不装进 `~/Applications`。

### 5.1 检查更新：`cca update --check --json`

要联网（GitHub），除了记下这次查到的（`~/.cca/update/check.json`，同一份文档：配对的手机上这台 Mac 的一栏照它说有没有新版本，
不再联网）什么都不改。按现在装的版本挑：**测试版上看更新的测试版和正式版，正式版上只看正式版**（自动更新、不带版本号的 `cca update`
不变，只装正式版）；**私有版只看私有仓库的私有版，公开版只看公开仓库的公开版**（换过去要 `cca update private|public`，2.1 的 `edition_switch`）。stdout 只有 JSON；一个版本都拿不到（网络不通）时退出码 1，原因是 `fail` 事件的 `message`（App 带着事件文件运行它）。

```json
{"version": 1, "kind": "update", "generated_epoch": 1794042000.0, "cca_version": "2.9.0-beta.10", "channel": "beta",
 "source": "releases", "latest": "2.9.0-beta.11", "available": true, "notes": "cca 2.9.0-beta.11：…",
 "url": "https://github.com/rivia7/claude-accounts/releases/tag/v2.9.0-beta.11", "published_epoch": 1794038400.0}
```

- `channel`：`stable` | `beta`。`latest`：这个版本跟着的最新版本（不一定比现在新）；`available`：比现在新。版本号的先后和 cca 一样：
  同号的测试版比正式版旧（`2.9.0-beta.12` 比 `2.9.0` 旧），测试版之间比 beta 后面的数；私有版多一段编号，排在同号的公开版后面、下一个公开版前面
  （`3.8.13` < `3.8.13.1` < `3.8.13.2` < `3.8.14-beta.1` < `3.8.14-beta.1.1` < `3.8.14`）。
- `edition`（3.8.13 起）：`public` | `private`，和 hello 的一样；App 只在它和 hello 的 `edition` 一样时提示（换了以后还没再查时记下的是另一种的）。
  私有版：列表是带着令牌从私有仓库拿的，拿不到没有 `releases/latest` 那条退路（`fail`：连不上是 `error`，令牌的问题是 `update_token`）。
- `source`：`releases`（GitHub 的发布列表，有更新说明）| `latest`（列表拿不到、被限流时退回 `releases/latest`：只看得到正式版，`notes` 为 null）。
- `notes`：GitHub Release 的更新说明（原样）；`url`：发布页。开发模式看 `hello.dev_mode`：App 不自动查、不提供安装（用 git pull 更新）。
- App：窗口或菜单栏面板看得见时一天最多自动查一次（`state.config.update` 是 `off`、开发模式时不自动查；查不了的 3 小时后再查），
  也可以手动「检查更新…」。只有 `latest` 比 `hello.cca_version` 新（按上面的先后）才提示。
  有新版本时提示「更新并重新打开」：先运行 `cca update <latest>`（照常带事件文件；失败就显示原因，什么都没换），成功后照 5 的两步换上
  同版本的 App、重新打开。「以后再说」只记在 App 自己的设置里（这个版本不再提示，手动检查时照样提示）。

## 6. 终端交接

`terminal` 事件、`hello.installed == false`、账号的「终端」按钮（`cca [codex] @账号`）、以及还没搬进提问会话（4.6）的入口（cca 不支持提问会话时也是），都在终端里运行对应的 cca 命令：App 在
`~/Library/Caches/local.cca.app/handoff/` 写一个临时的 `.command` 文件（`#!/bin/bash`，先把自己挪走再删掉，补好 `PATH`，去掉 `CCA_GUI` 等 App 给 cca 的变量，要换文件夹时先 `cd`，再运行逐个加了引号的
命令（cca 用找到的绝对路径），结束后在终端里等按任意键，退出码就是命令的；账号的会话结束后留在用户的登录 shell 里），`chmod 755` 后打开：账号的「终端」按钮用用户选的终端，别的命令都用系统自带的“终端”。都不需要“自动化”权限。
一小时前留下的 `.command` 文件 App 会清掉。用户回到 App（App 被激活）时重新读一次 `state`。

用的是系统自带的“终端”时，按了任意键（或者点了关闭、^C）以后脚本关掉这个窗口（窗口里只有这一个标签页时）；“终端”没有别的窗口了就退出它，免得它一直开在程序坞里。
`hello.dock` 有时再运行 `cca _dock-tidy <终端.app 的位置> <终端的进程号>`：cca 把活交给它自己的后台小 App（`~/.cca/dock/cca-dock.app`，经 LaunchServices 启动、`LSBackgroundOnly`，
不在程序坞里出现）就返回；小 App 等“终端”退出、LaunchServices 里没了它的记录，再去掉「最近使用的 App」里它留下的图标、重启一次程序坞（图标栏消失再出来，不到一秒）。
从这个窗口里起的进程都算“终端”的下属，还活着时 LaunchServices 留着“终端”的记录（`lsappinfo` 里是 `exited-with-subordinates`），重启的程序坞照着它又把“终端”加回去，
所以关窗口的这一段除了交出去什么都不留下。cca 打开的账号 Chrome、Claude / ChatGPT App 退出以后 cca 自己同样整理，不经 App。

有 `hello.review_launch`、这种工具的会话又选好了由谁评审（2.2 的 `config.reviewers`，`key` 不是 null）时，账号页「终端」的菜单里多一项「带并行评审打开」（里面是同样的那几个文件夹，
上面写着由谁评审），侧栏账号右键多一项「在终端里打开（带并行评审）」：命令后面加 `--review`，只管这次启动的会话，App 不记。没选好的不给（cca 会当场停下，说怎么选）。

续接以前的会话（要 `hello.resume`）：「会话与评审」页「用量」展开的一行、「评审导图」里会话的卡片上有「续接」，运行 `cca resume <会话的 id>`（会话的 `resume.account` 是 null 时用量里的按钮写「选一个账号续接」：
菜单里挑一个这种工具的账号，加上 `@<账号表的键>`；是账号时另有「换个账号续接」，带并行评审的加 `--review`；带着 `team_dropped` 的账号不列，先在页顶的提示条里定删除还是保留）。文件夹是 cca 自己定的（会话原来的那个），App 不 `cd`、不记进最近用过的文件夹；
用的终端和账号的「终端」按钮一样。`resume` 是 null（续接不了）的不给，`running` 是 true 的灰着、说还开着。cca 停下时（文件夹不在了、会话刚被打开……）原因写在终端里，
`fail` 事件的 `code`：`no_record`（没有这个会话、记录没了）、`running`（还开着）、`no_dir`（原来的文件夹不在了）、`need_account`（要先选一个账号，又没有终端能选）。

账号的会话用哪个终端、从哪个文件夹启动（最近用过的，所有账号共用），都记在 App 自己的设置里，不进 `~/.cca`，cca 不知道也不用知道。
App 按 bundle id 看这台 Mac 上装了哪些，没装的在选择列表里灰着、不能选。全自动：系统自带的“终端”、iTerm2、Warp、WezTerm、Hyper、cmux（把 `.command` 文件交给它们）、Ghostty、kitty、
Alacritty、Tabby、Rio（开新进程、参数里带上脚本：Ghostty、kitty 打开文件每次都要确认，Alacritty 不能打开文件，Tabby 每次运行前自己弹窗确认）。半自动：Termius、Wave 没有从外面运行命令的办法，
App 打开它，把 `cd 文件夹 && cca …`（cca 用绝对路径）放进剪贴板，用户在它的终端里粘贴运行，不写交接文件。没选过时用第一个装了的全自动第三方终端，都没有就是系统自带的；半自动的要用户自己选。
第三方终端 30 秒还没运行脚本（`.command` 还在）时，App 把它收回
（rename，和脚本开头的 `mv` 只有一边成功，不会跑两遍），弹窗问要不要改用系统自带的“终端”。

## 7. 内置代理（`cca _core run`）

在外面、这台 Mac 上又没有 Clash 客户端时，cca 用自己带的 mihomo 内核（`state.config.local.client == "builtin"`）。端口池和本机
Clash 的一样（`127.0.0.1:7901…`），配置、节点、切换都由 cca 管；**App 只负责让内核进程一直跑着**：

- `state` 里本机客户端是 `builtin` 时，App 运行 `cca _core run`：自己一个会话，stdin 接 `/dev/null`，不设 `CCA_EVENTS`，不限时，
  stdout / stderr 追加进 `~/Library/Caches/local.cca.app/core.log`（启动前超过 1 MB 就清空）。cca 照账号表生成配置后 `exec` 内核，
  所以这个进程就是内核本身。
- 进程退出了就隔一会儿重启：1、2、4…秒，最多 60 秒；跑够 60 秒才退出的从 1 秒重新算。重启前显示一条提示（退出码、日志最后几行），
  可以“现在重启”。
- **退出码 75**：内核已经由别的程序托管着（另一份 cca App，Linux 上的 `cca _core-keep`），cca 没动它、也没再起一个，stderr 说是谁。App 不当它停了
  （不提示），隔 60 秒再运行一次；那份 App 退出了就马上再运行。没有程序托管的内核（托管它的崩溃了）、这个 App 自己起的，`_core run` 照常停掉、换成新的。
  旧版 cca 一律停掉在跑的内核：两份 App 一起开着就一直互相停。
- 不再是 `builtin`（`cca local off`、换了客户端）时停掉：cca 改好 `config.json` 后删掉 `core/config.yaml`，App 看到后重新读 `state`、停掉内核
  （cca 会等它停下，免得旧内核还占着端口）。App 退出前停掉并等它退出（SIGTERM 进程组，3 秒后 SIGKILL）。App 崩溃时留下的内核，
  下一次 `cca _core run` 会按它的 pid 文件认出来停掉。
- cca 需要内核、App 又没开着时，在后台打开 App：`open -g <App> --args --core`。App 平时就在后台（只有菜单栏图标），带 `--core` 时什么情况下都不自己弹主窗口；
  用户从菜单栏打开主窗口时照常显示。App 开着时 cca 不再 `open`（会弹出主窗口），而是写 `core/config.yaml`：
  App 看到它变了就重新读 `state`、接着起内核（看不见时也读）。
- 演示数据（`CCA_GUI_FIXTURES`）不运行内核。

### 7.1 本机 UDP 走节点（`cca local udp`）

内置代理只管账号的端口：这台 Mac 自己的 UDP（浏览器的 WebRTC、QUIC 这些）照旧直连，在国内时 WebRTC 检测会看到大陆的地址。
`cca local udp on [节点]` 装一个 root 的系统服务（launchd 的 `local.cca.udp`，文件在 `/Library/Application Support/cca-udp`，日志
`/Library/Logs/cca-udp.log`）：它跑第二个 mihomo 内核、开 TUN，只把 UDP 交给这个节点；TCP、DNS（53 端口）、局域网和保留地址、
ZeroTier / Tailscale、代理内核自己的流量照旧直连。

- 只给内置代理（`config.local.client == "builtin"`），只在 macOS 上；只能选转发 UDP 的节点（定义里写了 `udp: true`，或者 hysteria、tuic、wireguard 这类）。
- 装、换节点、重新装、删掉时系统弹授权框问管理员密码（cca 碰不到密码，App 不参与）；root 那边的文件按摘要核对、内核校验过配置才换上，出错时原来的照跑。
  装好以后开、关只是 `~/.cca/udp/on` 这个开关文件（launchd 照它起停，开机后也照它），不用密码。`cca local off`、换客户端时一起关掉（系统服务留着）。
- App：照 `config.local.udp` 显示状态。打开（`local udp on`）、换节点（`local udp pick`：总是问）、重新装、关掉（`local udp off`）、删掉系统服务
  （`local udp uninstall`）都是提问会话，选节点的那一问是 `local.udp`（4.6）。做完是 `result` 事件 `local_udp`；授权框里点了取消是 `fail` 的
  `cancelled`（什么都没改）；没用内置代理时 `fail` 是 `local_unavailable`。
- 开着 TUN 时内置代理的内核要绑定物理网卡连节点：开、关之后 cca 当场重新加载在跑的内置代理（`routing.local_sync` 可能先是 `pending`，
  下次在外面启动账号时也会重新加载）。
- 别的 VPN、代理客户端的 TUN（Shadowrocket、Clash 的 TUN 模式、系统设置里全局的 VPN……）接管了这台 Mac 的流量时（路由表里经别的虚拟网卡、
  不限定网卡的默认路由或者 1.0.0.0/8 … 128.0.0.0/1 这几大段），root 那边停下内核让开，它的路由没了再接回（每 2 秒看一次）：两个 TUN 一起开会抢
  路由，经 cca 的 TUN 的连接回包被别的 TUN 截走、全断。让开时 `config.local.udp.other_vpn` 是那块网卡，UDP 照那个 VPN 的规则出去。
- 在家自动暂停：在家（经路由器）启动账号、检测出口（`cca check`）时开着它的话，cca 绕开它的 TUN、绑定物理网卡问一次 STUN；看到的都是大陆以外的地址
  （路由器已经让 UDP 经节点出去）就删掉开关文件（设的节点留着），`config.local.udp` 是 `state: "ok"`、`running: false`、`paused: true`，App 照常显示、
  不给「重新打开」。出门在外启动账号、检测出口时自动再打开（`paused` 变回 false）；在家暂停着、WebRTC 检测却看到大陆的地址时也重新打开。
  在家时手动打开（`local udp on`）也照开，下次在家检测时照这条规则再停。

## 8. 客户端更新（桌面客户端和终端工具）

管理 `com.anthropic.claudefordesktop`（Claude）、`com.openai.codex`（ChatGPT）和 `com.google.GeminiMacOS`（Gemini）三个桌面客户端，以及终端里的 Claude Code、Codex、Antigravity（`agy`）命令；和 cca 自身的 `update` 命令分开。

- `cca clients status --json`：只读本机状态，启动和进入客户端更新页时调用。
- `cca clients check [--force] --json`：检查并准备更新；没允许自动更新时不安装。后台不带 `--force`，每个客户端 6 小时最多查一次，节流由 cca 负责；用户点“立即检查”时加 `--force`。
  允许了自动更新时，检查完马上装上查到的（没到 6 小时、不再联网的那次也装已经下载好的）：桌面客户端开着、或者它自己的更新程序正在装时不装、不算出错，那一行
  `auto_install_pending` 为 true，等它退出；终端工具只装官方安装器装的（`can_install` 为 true 的那种），已经自己更新过的不装。装的时候出错和 `install` 一样写在那一行、退出码 1。
- `cca clients mode auto|off --json`：设置自动检查。默认 `auto`，含义是自动检查和准备软件包；设成 `off` 时连允许自动更新一起关掉。
- `cca clients auto-install on|off --json`：允许自动更新（默认不允许）。`on` 同时把模式设成 `auto`（不检查就查不到要装的）；打开它就是同意以后查到的更新都装，
  不再每次发 consent。只改设置，不检查、不安装：App 打开后自己接着跑一次后台的 `clients check`。
- `cca clients install TOKEN --json`：用户明确点击安装后调用；cca 返回 `client_update` consent，grant 为 `client_update:TOKEN`，默认不同意。
  TOKEN 绑定检查时的目标和软件包哈希，App 原样传递，不解析或生成。目标变化后原授权失效，必须重新检查；客户端已经自己更新到一样或更新的版本时，说的是已经是最新。
  停在征求同意以前的（凭据过期、客户端自己更新过了）退出码 1、没有文档：App 说完原因重新读一次 `clients status`。

以上命令均返回以下文档；不支持或内部错误时可能只有 fail 事件。字段缺失、null 和未知状态宽松处理。

```json
{
  "version": 1, "kind": "client_updates", "generated_epoch": 1794042000,
  "mode": "auto", "auto_install": false, "next_check_epoch": 1794063600,
  "clients": [{
    "id": "codex", "label": "ChatGPT", "path": "/Applications/ChatGPT.app",
    "installed_version": "1.0", "available_version": "1.1", "staged_version": "1.1",
    "status": "staged", "message": "软件包已准备好，等待确认安装。", "checked_epoch": 1794041940,
    "install_token": "opaque-checked-target-and-package-hash", "can_install": true,
    "package_version": "1.1", "package_build": "1100", "auto_install_pending": false
  }]
}
```

- `clients` 里 `id=claude`、`id=codex`、`id=gemini`、`id=cca-chromium`（`kind=desktop`；`gemini` 是 3.9.1 以后加的，`cca-chromium` 是默认账号浏览器内核 `CCA-Chromium`，装在 `~/.cca/kernels/cca-chromium`、支持多版本并存零停机热升级）、`id=claude-cli`、`id=codex-cli`、`id=agy-cli`（`kind=cli`；`agy-cli` 是 3.6.15 加的，以前的 cca 没有这一行）各一行（`status=missing` 是没装，UI 不显示）；UI 按数组显示，不因查询客户端状态而启用 Codex 账号。
- 终端工具（`kind=cli`）只查版本、不下载软件包：`status` 里的现在版本是现跑 `命令 --version`（空环境），最新版本从官方的公开地址查（官方安装器：Claude Code 是 `downloads.claude.ai` 的发布通道，跟用户设的 `autoUpdatesChannel`；Codex 是 GitHub 的 latest release；agy 是它的安装脚本查的那份清单 `manifests/<平台>.json`；npm、Homebrew 装的查 npm、Homebrew）。有新版本时 `status=available`，`available_version` 是新版本。官方安装器装的 `can_install=true`，`install` 运行它们自己的 `update` 命令（空环境、真 HOME；claude 用一次性的配置目录，不碰账号）；npm、Homebrew 装的 `can_install=false`，`message` 写着在终端里运行什么。
  一个客户端出问题写在它自己那一行，不影响另一个；`check`、`install` 有问题时退出码 1。`install` 的 TOKEN 只对它那一个客户端有效。
- `status`：`missing/current/checking/busy/unsupported/staged/available/running/blocked/error/updated/unverified/needs_recheck`，以后可增加；原因直接显示 `message`。
  `busy` 显示「正在更新」（另一次更新操作在跑，或者客户端自己的更新程序正在装它下载的），`unsupported` 显示「这个系统暂时没有可用的安装包」（Gemini 的更新源没给、没法去问时也是它，`message` 说清楚，见 8.1）。
  `running`：点了安装、桌面客户端还开着，只出现在那一次 `install` 的结果里；`message` 说开着的是哪一份（直接打开的、哪个账号的）、怎么才算退出。下载好的照样能装（`can_install` 为 true；4.1.26 及以前没有 token），App 看到桌面客户端退出时重新读一次 `clients status`，那一行回到 `staged`。
- `can_install` 与非空 `install_token` 决定安装按钮是否可用。`needs_recheck` 清空旧 token，UI 显示「要安装的版本变了，请重新检查后再安装」。
- `next_check_epoch`：下次该后台检查的时间（模式为 off、一个客户端都没装时为 null）。GUI 运行期间睡到这个时间再运行 `clients check`，窗口隐藏时也继续，不隔一会儿起一个进程；已经到了、这次没查成时 15 分钟后再来；
  没有这个字段时每小时看一次。有 `auto_install_pending` 的行时，cca 给的时间最多是 15 分钟以后。模式为 off、开发模式或演示数据时不自动检查，低电量模式、系统过热时往后推。定时器不发安装命令，重入时跳过；后台检查以低优先级（utility）运行。
- `auto_install`：用户允许了自动更新，只在模式是 `auto` 时为 true（旧版 cca 没有这个字段：当作没有这个开关，不显示）。
- **账号浏览器的内核**（`id=cca-chromium`，4.1.0 起；docs/dev/browser.md「内核的自动更新」）：这台 Mac 上有账号跟着自动更新内核（`browser kernel auto`，4.4b；默认都跟着）时，后台的 `clients check` 查到新版就下载装好，不看「允许自动更新」——它不用退出什么：
  开着的窗口照旧用原来那一版，账号下次打开时用新的。都关了自动更新的，那一行 `status=available`，`message` 说停着、怎么装。文档里另有 `"kernel_auto": true`（只在有账号跟着、装着内核时才有）：这时 App 让正在跑的后台检查跑完（下载约 150 MB），不半路杀掉。自动检查关掉了（模式为 off）时内核也不查。
- `auto_install_pending`（每一行；旧版 cca 没有，当作 false）：允许了自动更新、下载好了而桌面客户端还开着，等它退出后由 cca 自动装（这一行 `can_install` 照样为 true，安装按钮照样能用；
  `message` 说明在等什么）。GUI 看到 Claude / ChatGPT / Gemini 桌面 App 退出、又有这样的行时，过几秒（它自己的更新程序也在这时候装）跑一次后台的 `clients check`，还在等的过半分钟再跑一次。
- `needs`（每一行；旧版 cca 没有，当作没有）：要用户先做的事。现在只有 `app_management`：macOS 的「App管理」挡住了替换这个桌面客户端（macOS 13 起替换别的开发者的 App 要在「系统设置 › 隐私与安全性 › App管理」里允许过；权限算在 cca.app 头上）。下载好的照样能装（`status` 还是 `staged`、`can_install` 为 true，`message` 说要允许谁、怎么做）；这一次装不了、又没有能装的时 `status=blocked`。cca 记着它直到装上、或者没有要装的了；记着时允许了自动更新也不在后台装。
  App 在「客户端更新」页最上面放一条提示和「打开系统设置…」（打开 `x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles`），侧栏那一行标「需要权限」；在系统设置里打开开关后系统设置发来的退出请求（「退出并重新打开」）App 照办，重新打开以后回到「客户端更新」页。
- 没允许自动更新时，安装仅在用户点击并同意后进行。不管哪种，桌面客户端的主程序都退出了（各账号分别打开的也是）、它自己的更新程序没在换，才允许替换；
  退出以后还留着的辅助进程不算（浏览器扩展起的、MCP 服务、系统起的扩展、Gemini 菜单栏里的启动器；4.1.26 及以前也算，docs/dev/clients.md「退出了没有」）。不强杀进程，不注册 LaunchAgent，不修改原生 updater 设置。

### 8.1 在解压前验证官方归档签名

已安装、签名校验通过的 `local.cca.app` 在 Info.plist 声明整数 `CCAClientUpdateVerifier=1`。cca 先验证该能力字段，
不能通过启动旧版 App 探测未知参数。安装版调用 `~/Applications/cca.app/Contents/MacOS/cca`；开发测试调用新编译的
`macos/build/cca.app/Contents/MacOS/cca`：

```
cca.app/Contents/MacOS/cca --verify-client-update /absolute/package.zip BASE64_SIGNATURE
```

该入口在 NSApplication 初始化前退出，不打开窗口，不执行归档内代码。使用 CryptoKit Ed25519、映射只读文件，固定公钥
`mNfr1v9t63BfgDtlw4C8lRvSY6uMggIXABDOCi3tS6k=`，不接受参数或环境替换。退出 0 表示签名有效，1 表示签名或读取失败，2 表示参数错误。
官方签名只证明归档来源和完整性，不代表所有隔离行为已经兼容审计；解压和后续安装检查由后端完成。

Claude 的更新源（`https://api.anthropic.com/api/desktop/darwin/<架构>/squirrel/update`，Squirrel 的 json 格式，204 是没有更新）没有 Ed25519 签名，给的是
SHA-256 和大小：cca 下载后比对，解压后同样检查代码签名、Team ID、产品标识、版本和 Gatekeeper，不需要 cca.app 验签。这个接口要求带 `device_id`：每次现生成一个，
不用也不存账号实例里的标识。下载地址只认 `downloads.claude.ai`，增量包不用。

Gemini 的更新源是 Google 的 Omaha（`https://update.googleapis.com/service/update2/json`，POST 3.1 版的 json，回答开头是 `)]}'`）：请求只带产品标识、装着的版本、
Info.plist 的 `KSChannelID`（渠道）、系统版本和架构，`--force` 的还说明是用户在等（`installsource` 是 `ondemand`），不带 `userid`、`requestid`、`sessionid`、`installdate`、`brand`、`cohort`、`ping`。回答给 SHA-256 和大小，
cca 下载后比对；下载地址只认 `dl.google.com` 上 `/release2/gemini/` 下这个版本的 `.crx3`。包是 CRX3（`Cr24`、版本 3、头，后面是 zip）：cca 只查头的格式、
不验 CRX 的签名，解压后同样检查代码签名、Team ID、产品标识、版本和 Gatekeeper，不需要 cca.app 验签；zip 根上的 `manifest.json`、`_metadata/` 不解出来。
回答是 `noupdate` 又带着说明（比如 `bandwidth limit`）时是有新版本、这次不给这台 Mac（Google 给后台的检查限流，说明了用户在等就给）：那一行 `status=available`、没有
`available_version`，`message` 让用户点「立即检查」，不算出错，到时间照常再查；用户点过、已经下载好的那一份留着，那一行照样是 `staged`。不带说明的 `noupdate` 是已是最新。
用户在等时它也不给、这个地区不提供（`app` 的 `status` 是 `restricted`）、读不到 App 的更新渠道（Info.plist 的 `KSChannelID`；这时不问，不带渠道 Omaha 一律说没有更新）的，
那一行 `status=unsupported`，`message` 说为什么，同样不算出错。

## 9. 远程会话

终端里启动的会话可以放进“会话宿主”里运行：终端关了会话照样运行，之后在这台 Mac 上、在配对过的另一台机器上重新接入（看和操作同一个
Claude Code / Codex / Antigravity 的界面）。两台机器之间经服务器中转，内容端到端加密（细节、线上的格式见 docs/dev/remote.md、
server/README.md）。App 的「远程会话」一页列出可以接入的会话和配对过的机器，接入时在页里开一块终端。都要 `hello.remote` 是 App 认识的
版本（现在是 1）；和工具无关，命令没有 `codex` / `agy` 前缀；不经过自动更新和 Team 的配置同步。中转用的是各个 Team 的同步服务器（这台设备
加入了、取到了配置、接上了服务器的；3.6.0 以前还有维护者的服务器）：一台都用不了时（比如还不在哪个 Team 里）`remote list` 只列这台机器的会话
（和经链接共享给它的，9.7：那是对方的服务器），配对、接入别的机器时 `fail` 说用不了的原因。

### 9.1 `cca remote list [--local] --json`（只读；要联网：问中转的服务器，加入了 Team、打开过共享链接的才问）

```json
{
  "version": 1, "kind": "remote", "generated_epoch": 1794042000.0,
  "enabled": true, "inline": false, "lan": true,
  "relay": {"available": true, "message": null, "hubs": [{"team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "name": "「书房组」的服务器"}]},
  "sessions": [
    {"id": "3a3a…（32 个十六进制字符）", "short": "3a3a3a3a", "where": "local", "peer": null, "machine": null,
     "tool": "claude", "name": "工作", "cwd": "~/projects/site", "since_epoch": 1794040500.0, "viewers": 0,
     "local_terminal": true, "state": "ok", "access": "control", "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "usd": 1.25, "topic": "修复登录超时",
     "alias": "登录", "can_rename": true, "can_image": true, "can_end": true,
     "swarm": {"id": "0a1b2c3d4e5f6a7b", "role": "lead", "name": null}, "turn": null,
     "can_share": true, "shared": null,
     "shares": [{"id": "d1d1…（32 个十六进制字符）", "kind": "team", "name": "MacBook", "access": "control", "state": "ok",
                 "since_epoch": 1794041000.0, "until_epoch": null, "watching": true, "member": "0c0c0c0c0c0c0c0c"}]},
    {"id": "4b4b…", "short": "4b4b4b4b", "where": "local", "peer": null, "machine": null,
     "tool": "codex", "name": "备用", "cwd": "~/projects/site/.cca-swarm/0a1b2c3d-api", "since_epoch": 1794041100.0, "viewers": 0,
     "local_terminal": false, "state": "ok", "access": "control", "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "topic": null,
     "alias": null, "can_rename": true, "can_image": true, "can_end": true,
     "swarm": {"id": "0a1b2c3d4e5f6a7b", "role": "worker", "name": "api"},
     "turn": {"state": "done", "at_epoch": 1794041820.0, "limit": false, "code": null},
     "review": {"to": "ChatGPT", "n": 3, "items": [{"id": 4, "text": "api/retry.rs:42 重试没有上限"}, {"id": 4, "text": "api/retry.rs:57 退避没加抖动"}]}},
    {"id": "5c5c…", "short": "5c5c5c5c", "where": "peer", "peer": "b1b1…（32 个十六进制字符）", "machine": "office-linux",
     "tool": "claude", "name": "工作", "host_name": "主力", "cwd": "~/srv/api", "since_epoch": 1794034020.0, "viewers": 1,
     "local_terminal": null, "state": "ok", "access": "view", "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "topic": "看部署脚本为什么失败"},
    {"id": "7c7c…", "short": "7c7c7c7c", "where": "peer", "peer": "e2e2…（32 个十六进制字符）", "machine": "小王的 MacBook",
     "tool": "claude", "name": "", "cwd": "", "since_epoch": 1794041000.0, "viewers": 1,
     "local_terminal": null, "state": "ok", "access": "view", "team": null, "topic": null,
     "can_share": false, "shares": [], "shared": {"id": "e2e2…", "kind": "link", "until_epoch": 1794045600.0}}
  ],
  "peers": [
    {"id": "b1b1…", "short": "b1b1b1b1", "name": "office-linux", "incoming": "none", "shown": false,
     "paired_epoch": 1792314000.0, "state": "ok", "web": false, "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "launch": false, "manage": false, "resume": false}
  ],
  "errors": [],
  "launcher": {"running": false, "templates": 0, "peers": 0},
  "peer_launchers": [
    {"id": "6a6a…（32 个十六进制字符）", "peer": "b1b1…", "machine": "office-linux", "state": "ok",
     "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b", "more": 0,
     "templates": [{"id": "2b2b2b2b", "digest": "0a1b2c3d4e5f6a7b", "name": "修 bug", "tool": "claude", "account": "启动时选账号",
                    "host_account": "启动时选账号", "dir": "启动时选项目", "pick": true, "args": "--model opus", "line": true,
                    "model": null, "effort": "high", "fast": null,
                    "swarm": {"max": 3, "accounts": [{"tool": "codex", "name": "frank"}, {"tool": "agy", "name": "grace"}]}}],
     "accounts": [{"id": "a1a1a1a1a1a1a1a1", "tool": "claude", "name": "工作", "host_name": "主力"},
                  {"id": "a2a2a2a2a2a2a2a2", "tool": "claude", "name": "carol", "host_name": "carol"}],
     "reviews": {"claude": "codex"}}
  ]
}
```

- 退出 0 就有文档。没问到服务器不算失败：原因在 `errors` 里，这台 Mac 上的会话照给。`--local` 只列这台 Mac 上的（不联网，`peers[].state` 都是 `unknown`）。
- `enabled`：开关（`cca remote on`）。开着时，**之后**在终端里启动的会话才放进宿主里运行、才接得上；已经开着的不受影响。App 启动的桌面 App、
  网页版和它无关；App 发起的终端交接（账号页的「终端」）是普通的终端启动，照这个开关。
- `inline`（4.0.2 起，旧版 cca 没有：App 不显示这个开关）：在终端里启动的会话也用普通屏幕（`cca remote inline on`，默认关）：Claude Code、Codex、
  Antigravity 不进全屏（备用屏幕），输出留在终端自己的滚动记录里，手机上滑动时在手机的滚动记录里走。从手机、别的电脑远程启动的会话（9.4、9.5）
  总是这样，和这个开关无关。只管**之后**启动的会话。
- `lan`（4.0.2 起，旧版 cca 没有：App 不显示这个开关）：局域网直连（`cca remote lan on|off`，默认开）：同一个网络里配对过的设备直接连到
  这台 Mac 上的会话，不经 Team 的服务器中转（两头之间照样加密），连不上时照旧经服务器；关着时会话不在局域网里开端口。
- `relay.available`：这台 Mac 用不用得了中转（`relay.hubs` 不空：加入了 Team、接上了它的服务器）。为 false 时 `message` 说原因
  （还不在哪个 Team 里、Team 的服务器还没接上……），
  不能配对、列不出别的机器上的会话（`sessions` 里只有 `where: "local"` 的，和经链接共享给这台 Mac 的：`shared.kind` 是 `link`）；以前配对过别的机器时 `errors` 里另有一条 `relay_off`。
- `relay.hubs[]`（新加的，旧版 cca 没有）：用得了哪几台中转服务器，`{team, name}`——`team` 是 Team 的编号，`name` 是给人看的
  （「研发组」的服务器）；照加入的先后。每个 Team 给的账号的会话走这个 Team 自己的服务器中转，别的（这台设备自己的、第三方 API 的）走
  这台设备的「家」：加入的第一个 Team 的服务器（一个 Team 都没有时没有「家」：这些会话只能在这台机器上接入）。配对记在哪台服务器上，对方经它看得到的
  就是走那台的会话。有好几项时，显示配对码（`remote pair`、`remote pair --web`）App 先让用户选在哪台上配，选的写进参数：`--team <编号>`（9.2）；
  只有一项、没有这个字段时不写（不写时 cca 在「家」上配）。输入配对码不用选（cca 自己找得到是哪台）。3.6.0 以前的 cca 还会给维护者的那一台
  （`team` 是 null，排在最后；在它上面配对写 `--maintainer`）：App 不列它、不在它上面配对。
- `sessions[]`：一个可以接入的会话。`id` 是 `cca remote attach` 的参数，`short` 是给人看的前 8 位。
  - `where`：`local`（这台 Mac 上的）| `peer`（别的机器上的，`machine` 是那台机器的名字：配对过的，`peer` 是 `peers[].id`；共享给这台 Mac 的（`shared` 不是 null），`peer` 是共享的编号，`peers[]` 里没有它）。
  - `tool`：`claude` | `codex` | `agy`；`name`：账号的名字（这台 Mac 上的：别名，没起别名的是邮箱；别的机器上的只有短名字：别名，
    没起别名的是邮箱 @ 前面那一截；3.6.16 起，这台 Mac 上也有这个账号时是这台 Mac 上的别名：以接入的这一头为准）；`host_name`（3.6.16 起，只有别的机器上的有）：
    那台机器说的名字（它那里的别名）；`cwd`：启动时的文件夹（主目录写成 `~`）；`since_epoch`：什么时候启动的（那台机器没说、说的不像
    个时间时是 null）；`viewers`：现在有几处接着（不算启动它的那个终端）。别的机器上的这几样是那台机器说的，cca 去掉了控制字符和
    看不见的排版字符、截短了、数字核对过，App 当普通文字显示。
  - `local_terminal`：启动它的那个终端还开着吗（只有这台 Mac 上的知道；别的机器上的是 null）。
  - `usd`（新加的，旧版 cca 没有）：这台 Mac 上的会话这次花了多少美元（2.2 账号 `cli.hosted` 里的那一项：官方账号、`config.cost_line` 开着、
    记下了才有）；别的机器上的、没记下的没有这一项。App 先用 state 里的 `cli.hosted`（每次回复都跟着变，见 1），没有再用这一项。
  - `topic`（新加的，旧版 cca 没有）：会话的内容简介，就是会话的标题（Claude Code 写在终端标题里的，Codex 给会话起的标题、`/rename` 起的名字，
    Antigravity 状态栏里的会话标题），一行、最多 80 个字；还没有、那台机器上的 cca 旧时是 null。会话的宿主只记在内存里，变了再告诉别的机器
    （别的机器上的最多晚十来秒）。和别的机器说的那几样一样清理过，App 当普通文字显示：列表里写在名字下面，开着的终端那一排放进鼠标停上去的说明，
    终端上面那一行（全屏时窗口的副标题）写在文件夹后面（三种工具一样；App 不显示会话里的程序设的终端标题，9.3）。
  - `alias`（3.9.5 起，旧版 cca 没有）：用户给会话起的别名（`cca remote rename`，9.2：在这台 Mac、别的机器、手机上改的都是这一个，记在会话的宿主那里，
    会话结束就没了），一行、最多 40 个字；没起、那台机器上的 cca 旧时是 null。和 `topic` 一样清理过、一样晚几秒。App 照它叫这个会话：列表里的名字、
    开着的终端那一排、终端上面那一行（后面再写程序和账号）。
  - `can_rename`、`can_image`（3.9.5 起，旧版 cca 没有：当成 false）：这台 Mac 能给它改名（`cca remote rename`）、能在界面里的终端里贴图片（9.3「贴图片」）。
    宿主是新版、这台 Mac 能操作它（`access` 是 `control`）才是 true；`can_image` 还要会话里的程序认贴进来的图片（Claude Code、Codex、Antigravity 都认；以后加的工具先当不认）。
  - `can_end`（新加的，旧版 cca 没有：当成 false）：这台 Mac 结束得了它（`cca remote end`，9.2）。这台 Mac 上的总是 true；别的机器上的要那台机器让这台 Mac
    操作它（`access` 是 `control`）、那边的宿主说结束得了（那边的 cca 是 4.0.17 及以前的：只给远程启动的会话说）。App 在这一项是 true、接得上的别的机器上的会话
    那一行给「结束…」；这台 Mac 上的照旧只看 `hello.remote_end`（旧版 cca 没有这一项）。
  - `swarm`、`turn`（新加的，要 `hello.swarm`；旧版 cca 没有这两项、不在协作里的会话是 null）：多账号协作（9.6）。`swarm`：这个会话在哪一次协作里，
    `{id, role, name}`——`id` 是协作的编号（16 个十六进制字符，`cca swarm stop|clean` 的参数）；`role` 是 `lead`（领队：用户开协作的那个会话，它放进了
    宿主里运行才在列表里）| `worker`（队员：领队开的、没有终端的会话，总在列表里）；`name` 是队员的名字（小写字母、数字和 `-`，最多 24 个；领队的是 null）。
    `turn` 只有队员有：这一轮怎么样了，`{state, at_epoch, limit, code}`——`state` 是 `starting`（刚起来）| `working`（在干活）| `done`（做完了，等领队看）|
    `ask`（在等用户确认：用户接进去点，领队不能替用户点）| `failed`（出错停下了，`limit` 是 true 时是额度用完）| `ended`（里面的程序已经退出，`code` 是退出码；
    别的是 null）；`at_epoch` 是变成这样的时间。别的机器上的也有（那台机器的 cca 新时，说明里带着，变了几秒内就到；只有这几项，通知里的话不给）。
    App 把同一个 `swarm.id` 的队员挂在领队下面（领队不在列表里时照样按协作分在一起）、标出「协作」和状态；认不出的 `state` 当 `working`。
  - `review`（4.1.6 起，要 `hello.remote_review`；旧版 cca 没有这一项、没开评审的是 null 或者没有）：并行评审（docs/dev/review.md）在这个会话里找到的问题
    还没定交不交给会话里的模型，和谁在评。只有这台 Mac 能操作的（`access` 是 `control`）才有。
    `{to, n, items, by}`——`to` 是交给谁（会话里的模型那一家：Codex 的会话是 `ChatGPT`，Antigravity 的是 `Gemini`，Claude Code 的是 `Claude`；只是给人看的）；
    `by` 是谁在评（`ChatGPT`、`Gemini`、`Claude`，一行、最多 16 个字；开着评审就有，三种工具的会话都有；以前的 cca 没有这一项，没有等着定的时候整个 `review` 都没有）。
    `n` 是 0 的是没有等着定的、只是开着评审（Claude Code 的会话总是 0：交不交在它自己的输入框上面定）：App 不给那一排，只在右键菜单里给「评审从头开始」
    （运行 `cca remote review <会话的 id> new`，9.2；鼠标指着写「{by} 的对话不接着了，下一轮起一个新的」）。`n` 是一共有几条等着
    （不少于 `items` 的条数）；`items` 是最多 4 条，`{id, text}`：`id` 是哪一轮评审给的（几条可以是同一个 `id`，`cca remote review` 的参数），`text` 是那一条的
    开头，一行、最多 100 个字（和 `topic` 一样清理过，App 当普通文字显示）。会话里的人照样能在下一句话开头写 `+评审` 交给它、不写就不交，别处（手机、
    别的电脑）定了以后这一项也跟着没了（别的机器上的和 `topic` 一样，最多晚十来秒）。App 在会话那一行底下、接着它的终端上面（全屏时浮在终端上面）给一排：「评审有 3 条意见等着定交不交给 ChatGPT」和第一条，
    「交给 ChatGPT」「不交」（运行 `cca remote review`，9.2，意见编号是显示着的那几条的 `id`）；`to` 是空的，`n` 和 `items` 都说一条没有又没有 `by` 的当没有。
  - `state`：`ok`（接得上）| `busy`（宿主没有回应：这台 Mac 上的被挂起了、机器正忙；别的机器上的，3.8.0 起：那台机器连着服务器、
    却有一阵没说话了，被挂起了、睡着了，服务器的 `relay_list` 给的）| `offline`（那台机器暂时没连着服务器）。不是 `ok` 的 App 不给「接入」。
  - `access`：这台 Mac 接进去能做什么。`control`（看和操作）| `view`（那台机器只让看：App 只给「只看」，起 `attach` 时带 `-r`）。
    不让接入的机器上的会话不在列表里。
  - `can_share`、`shares`、`shared`（新加的，要 `hello.remote_share`；旧版 cca 没有：当成 false、空的、null）：会话共享（9.7）。
    `can_share`：能从这里共享出去——这台 Mac 上的、会话的宿主是有这个功能的 cca 起的、走得了中转；别的机器上的总是 false（要在它自己那台上共享）。
    `shares`：现在共享给了谁（只有这台 Mac 上的有，一个都没有、别的机器上的是空的），一项的样子见 9.7。App 在会话那一行底下写一句给了谁、能做什么、谁正在看，给「停止共享」。
    `shared`：它是别人共享给这台 Mac 的（自己的、配对过的机器上的是 null），`{id, kind, until_epoch}`：`id` 是共享的编号（`cca remote unshare` 用它是不再显示）；`kind` 是 `team`（Team 里的一台设备共享的）|
    `link`（打开链接来的：只能看，`team` 是 null）；`until_epoch` 是到什么时候，到会话结束的是 null。App 把它们单独分成一组「共享给你的」。这样的会话 `can_rename`、`can_end`、`can_share` 都是 false，`review` 是 null，`cwd` 是空的；
    `link` 的连账号的名字（`name`）、`topic` 也没有（那台机器不说）。
  - `team`（新加的，旧版 cca 没有）：这个会话属于哪个 Team（Team 的编号，名字照 `config.teams` 找）。这台 Mac 上的是它走哪个 Team 的服务器中转
    （账号是哪个 Team 给的就是那个 Team，别的是「家」：`relay.hubs` 的第一项）；别的机器上的是经哪个配对看到的，就是那个配对的 `peers[].team`。
    没有中转（一个 Team 都用不了）时是 null；共享给这台 Mac 的是 Team 里的设备共享的那个 Team，打开链接来的是 null。App 在会话那一行、终端的标题下面标出 Team 的名字。
- `peers[]`：配对过的机器。`id` 是 `cca remote allow|unpair` 的参数；`name` 是那台服务器上它的名字（Team 的管理员给它起的名字；
  没有时是它自己报的机器名）；
  `incoming`：它能对**这台 Mac** 的会话做什么，`control` | `view` | `none`（接不进来；这台 Mac 照样可以接入它的会话，看它那边怎么设）；
  `shown`：配对码是这台 Mac 显示的（是的话配对时 `incoming` 默认 `control`，否则默认 `none`）；`paired_epoch`；
  `web`：它是手机（`remote pair --web` 配的：3.7.0 起是 iPhone 上的 cca App，以前是网页端；只是给人看的，它能做什么照旧看 `incoming`；旧版 cca 没有这个字段，当成 false）；
  `team`：这个配对记在哪个 Team 的服务器上（Team 的编号；经它看得到的是这个 Team 的账号的会话）。3.6.0 起总有；3.6.0 以前的 cca 给的 null
  是维护者的那一台（3.6.0 的 cca 读配对表时去掉这样的配对），旧版 cca 没有这个字段：App 照样列出来，不标是哪个 Team 的；
  `state`：`ok` | `gone`（对方取消了配对，或者太久没用被服务器清掉了：App 标出来，让用户「取消配对」清掉这一头）| `unknown`（这次没问服务器、没问到）；
  `launch`（新加的，要 `hello.remote_launch`；旧版 cca 没有这个字段，当成 false）：它能用这台 Mac 上的模板新建会话（远程启动，9.4）。
  `incoming` 是 `control` 的才会是 true（改成只看、不让接入时 cca 一起关掉）；3.7.6 的 cca 只给手机（`web`），有 `hello.remote_launch_machines`
  的 cca 配对过的电脑也行。
  `manage`（新加的，要 `hello.remote_manage`；旧版 cca 没有这个字段，当成 false）：它能在手机上管理这台 Mac（远程管理，9.2）。只有手机（`web`）、
  `incoming` 是 `control` 的才会是 true（改成只看、不让接入时 cca 一起关掉）。
  `resume`（4.2.6 起；旧版 cca 没有这个字段）：它能在手机上续接这台 Mac 上以前的会话。4.2.8 起没有单独的开关：手机（`web`）、`incoming` 是 `control` 的
  都是 true，别的都是 false（4.2.6、4.2.7 要另外打开）。App 不读它。
- `launcher`（新加的，要 `hello.remote_launch`；旧版 cca 没有）：远程启动的启动器，`{running, templates, peers}`：在不在跑、有几个模板、
  有几台配对的设备能远程启动（9.4；远程管理的、只是能续接会话的手机不算在 `peers` 里，启动器也替它们开着）。
- `peer_launchers[]`（新加的，要 `hello.remote_launch_machines`；旧版 cca 没有）：配对过的机器上允许**这台 Mac** 远程启动的（那台机器上
  `cca remote allow <这台 Mac> launch on`），一个配对最多一项（9.5）。启动器不是会话：不在 `sessions` 里。`--local` 时是空的。
  - `id`：那台机器的启动器在服务器上的编号（32 个十六进制字符）；`peer`：是哪个配对的（`peers[].id`，`remote launch` 的第一个参数）；
    `machine`：那台机器的名字；`state`：`ok`（连着服务器，起得了）| `busy`（3.8.0 起：连着服务器却没有回应，可能睡着了）| `offline`（暂时连不上）；`team`：同 `sessions[].team`；
    `more`：那台机器上还有几个模板说明里放不下、没列出来。
  - `templates[]`：那台机器上能用的模板（那边用不了的不列）。`id`：8 个十六进制字符（`remote launch` 的第二个参数）；`digest`：模板的摘要
    （16 个十六进制字符，起的时候原样带上：那边改过了就不起）；`name`；`tool`；`account`：账号的名字（这台 Mac 上也有这个账号时是这台 Mac 上的
    别名，同 `sessions[].name`），`host_account`：那台机器说的名字——那台机器的 cca 3.7.10 起模板不带账号，这两项是给旧版 App 看的：能挑的只有一个时是它，
    不止一个时是「启动时选账号」；`dir`：那台机器上的文件夹（主目录写成 `~`）；`pick`（4.2.8 起）：模板没写文件夹，在哪个项目里启动要挑（先 `remote projects` 问
    那台机器有哪些，起的时候带 `--dir`，9.5），这时 `dir` 只是给人看的一句「启动时选项目」；`args`：参数拼成的一行（只是给人看）；
    `line`：能带一句开场白。`model`、`effort`、`fast`（3.9.5 起；那台机器的 cca 旧、没设的是 null）：模板另外设的模型、思考强度、快速模式（9.4），
    App 写在那一行的说明里（只是给人看：起的时候那台机器照它自己的模板带上）。`swarm`（那台机器的 cca 旧、模板不带协作的是 null）：带着「协作」的模板
    （9.4），起的会话当领队：`max` 是最多几个队员（1～8），`accounts` 是队员能用的账号 `[{tool, name}]`（那台机器说的名字，照它圈的先后，最多 32 个）；
    App 在那一行说「协作」和这几个账号（只是给人看）。这几样是那台机器说的，cca 去掉了控制字符、截短了，App 当普通文字显示。
  - `accounts`（新加的；那台机器的 cca 3.7.10 起才有，旧的是 null：模板用它自己的账号，不用挑、也不能 `--account`）：起会话时能挑的账号（那台机器上
    会话走这个配对的服务器的），`[{id, tool, name, host_name}]`。`id`：16 个十六进制字符，`remote launch --account` 的参数（按配对算的，和这台 Mac 上
    别处的账号编号不是一回事）；`tool`：只给 `tool` 和选着的模板一样的；`name`、`host_name`：同 `sessions[].name`、`host_name`。
  - `reviews`（4.1.28 起；那台机器的 cca 旧的是 null：起会话时打不开并行评审）：起会话时能打开并行评审的工具（9.5 的 `--review`），各由哪种工具的账号评审：
    `{"claude": "codex"}`。那台机器上选好了由谁评审的才在里面，一个都没有是 `{}`；只说是哪种工具，不说是哪个账号。
- `errors[]`：`{code, message}`，没问到别的机器上的会话的原因。`code`：`relay_off`（这台 Mac 用不了中转）| `relay_old`（服务器还不支持中转）|
  `relay_unreachable`（连不上）| `relay_denied`（服务器不认这台 Mac）| `relay_error`（别的）。`message` 是给人看的，App 原样显示。
- 刷新：这一页看得见时马上查一次，之后每 15 秒一次（低优先级），用户 15 分钟没碰键盘鼠标时不查；点「刷新」、做完 9.2、9.4、9.7 的命令、
  界面里的终端结束、共享的表变了（1 的 `remote/share/shares.json`）时各查一次。同一时间只跑一个：服务器给每台设备限了流（每 2 秒 1 次、最多攒 150 次；3.7.10 以前的服务器 30 次），查得太勤会让后面的配对、取消配对被拒。

### 9.2 配对、开关、对方能做什么

| 命令 | 做什么 | 方式 |
|---|---|---|
| `cca remote pair` | 这台 Mac 显示一个配对码；另一台机器输入以后，那台机器可以接入这台 Mac 上的会话（`incoming` 默认 `control`） | 提问会话（4.6）：先 `consent.remote_pair`，再 `remote.pair`（只显示配对码的一页，没有要回答的，App 只给「取消」）；配好了 `result` 的 `remote_paired` |
| `cca remote pair --web` | 和手机配对（要 `hello.remote_web`）：这台 Mac 显示一个二维码（里面有配对码）；手机上的 cca App（iPhone、Android）扫了以后，可以在手机上接入这台 Mac 上的会话（`incoming` 默认 `control`，`peers[].web` 是 true）。服务器不认手机（3.7.0 以前的、`--no-guests`）时 `fail`（`message` 说明要那个 Team 的管理员更新服务器） | 提问会话：先 `consent.remote_pair`（范围 `web`），再 `remote.pair_web`（链接画成二维码、配对码，没有要回答的）；配好了 `result` 的 `remote_paired` |
| `cca remote join` | 输入另一台机器显示的配对码；之后这台 Mac 可以接入那台机器上的会话（那台机器接不进这台 Mac，除非再 `allow`）。有 `hello.remote_share` 时也认别人给的共享链接（`cca-remote://share?…`，9.7）：打开以后只看得到那一个会话，不算配对、不进 `peers[]`，没加入 Team 的 Mac 也行 | 提问会话：`remote.code`；配好了、打开了都是 `result` 的 `remote_paired`（`message` 说是哪一种） |
| `cca remote pair [--web] --team <编号>` | 同上面两条，说清楚在哪台中转服务器上配对（3.6.0 以前还有在维护者的服务器上配的 `--maintainer`，App 不用）。不写时在这台设备的「家」上配（9.1 的 `relay.hubs`）；用得了不止一台时，同意的说明里多一句“这次配对记在哪台服务器上”（不写时还说怎么换一台）。3.5.3-beta.2 及更早的 cca 有好几台时不写就不出配对码（`fail` 的 `message` 列出有哪几台），所以 App 照旧先让用户选 | 同上 |
| `cca remote on` / `off` | 开关 | 无交互命令；`result` 的 `remote_updated` |
| `cca remote inline on` / `off` | 在终端里启动的会话也用普通屏幕（9.1 的 `inline`；要它不是 null） | 无交互命令；`result` 的 `remote_updated` |
| `cca remote lan on` / `off` | 局域网直连（9.1 的 `lan`；要它不是 null） | 无交互命令；`result` 的 `remote_updated` |
| `cca remote allow <配对的 id> control\|view\|none` | 改 `incoming`。改成只看、不让时，正接着的那一处几秒钟内断开 | 无交互命令；`result` 的 `remote_updated` |
| `cca remote unpair <配对的 id>` | 取消配对：两边都不能再接入对方，正接着的断开。App 先自己问一句（cca 不发 `consent`） | 无交互命令；`result` 的 `remote_updated` |
| `cca remote end <会话的 id>` | 结束一个会话：这台 Mac 上的（`where` 是 `local` 的），或者别的机器上 `can_end` 是 true 的（经服务器请那台机器的宿主结束）：等于关掉它的终端，里面的程序收到通知后退出，约 5 秒还不退出就被强行结束。会话真的结束了命令才返回。要 `hello.remote_end` | 无交互命令：第一次运行发 `consent.remote_end`（范围是会话的 id，4.2），App 弹框，同意后带 `CCA_GRANT` 重跑（4.3）；`result` 的 `remote_updated` |
| `cca remote review <会话编号的前缀> pass\|decline [意见编号…]` | 定评审等着的意见交不交给会话里的模型（4.1.6 起；要 `hello.remote_review` 和会话的 `review`，9.1）：`pass` 是交（会话的模型还在做的，接着就带进这一轮；停着的随用户在会话里说的下一句话带去），`decline` 是不交（会话照常往下）。意见编号是 9.1 `review.items[].id`，不写是等着的都算。这台 Mac 上的、别的机器上能操作的都行（别的机器上的经服务器说给那边的宿主，不用接进会话） | 无交互命令，不用同意；`result` 的 `remote_updated`（`message` 是 stdout 那一行） |
| `cca remote review <会话编号的前缀> new` | 让一个会话的并行评审从头开始（4.1.6 起；要 `hello.remote_review` 和会话的 `review.by`，9.1）：评审的那个对话不接着了，下一轮起一个新的对话（先给它看这个会话到现在的记录和它以前提过的最后几条，免得重复提）；正在评的那一轮不打断，评完再换。三种工具的会话都行，这台 Mac 上的、别的机器上能操作的都行 | 无交互命令，不用同意；`result` 的 `remote_updated`（`message` 是 stdout 那一行） |
| `cca remote rename <会话的 id> <别名>` | 给会话起别名（要 `hello.remote_rename` 和会话的 `can_rename`）：这台 Mac 上的、别的机器上能操作的都行。别名记在会话的宿主那里，各处（这台 Mac、别的机器、手机、终端里的 `cca remote list`）都照它显示，会话结束就没了。空的别名是去掉；cca 去掉控制字符、换行，截到 40 个字 | 无交互命令，不用同意；`result` 的 `remote_updated` |
| `cca remote allow <配对的 id> launch on\|off` | 这台配对的设备能不能用这台 Mac 上的模板新建会话（远程启动，9.4；要 `hello.remote_launch`）：改 `peers[].launch`，打开时装上、起来启动器，一台都没有了卸掉。只给 `incoming` 是 `control` 的，不是的 `fail`；没有 `hello.remote_launch_machines` 的 cca 还只给手机（`web`） | 无交互命令：打开时第一次运行发 `consent.remote_launch`（范围是配对的 id，4.2），App 弹框，同意后带 `CCA_GRANT` 重跑（4.3）；关掉不用同意；`result` 的 `remote_updated` |
| `cca remote allow <配对的 id> manage on\|off` | 这台手机能不能在手机上管理这台 Mac（远程管理；要 `hello.remote_manage`）：改 `peers[].manage`，打开时装上、起来启动器（和远程启动是同一个），一台都没有了卸掉。手机那头的「刷新用量」「统计折合金额」「开关远程会话」「状态栏里的本次金额」「自动审查的等效模型」「改别名」「排序」「重置额度」「删除、保留 Team 不再分配的账号」「代理中转」由启动器在这台 Mac 上运行同样的 cca 命令（不交互；要同意的重置额度、删除账号：cca 的问题交给手机问，手机上同意了再来），结果照常进 `_gui state` 和账号的状态。只给 `incoming` 是 `control` 的手机，不是的 `fail` | 无交互命令：打开时第一次运行发 `consent.remote_manage`（范围是配对的 id，4.2），App 弹框，同意后带 `CCA_GRANT` 重跑（4.3）；关掉不用同意；`result` 的 `remote_updated` |

- 配对是有方向的：显示配对码的那台机器上的会话，可以被输入配对码的那台接入。要双向，再 `allow … control`，不用配第二次。
- 续接以前的会话没有单独的开关（4.2.8 起）：`incoming` 是 `control` 的手机都能在手机上续接这台 Mac 上以前的会话（它的「会话与评审」里列着的）。手机只说续接哪个会话、
  换不换账号、带不带并行评审；文件夹、参数由启动器照这台 Mac 上的记录定（server/README.md「启动器」、docs/dev/launch.md「在手机上续接会话」）。所以有这样的手机时
  启动器总是装着、跑着：配好手机、把它改回 `control`、cca 更新以后各查一次。4.2.6、4.2.7 是一个开关（`cca remote allow <配对的 id> resume on|off`，
  同意项 `remote_resume`）：现在的 cca 收下 `resume on`、什么也不改（不再要同意），`resume off` 是 `fail`（说改成只看）；App 不调它。
- `allow`、`unpair` 的第一个参数也认名字（终端里用的），App 一律给 `peers[].id`：名字可能重。
- 配对码经过 App 的地方：`remote.pair`、`remote.pair_web` 那一页的 `value`（所以也在这次的事件文件里，App 用完照常删掉）、`remote.code` 的答案（只经答案管道）；
  App 不把它写进日志、设置，放在被观察的状态里只是为了显示，这一页关掉就没有了；点「复制」会进剪贴板。配对码是一次性的（用过、取消了、
  过了 10 分钟、试错几次都作废），不是长期的密钥；长期的密钥（配对后两头各自存进钥匙串）不经过 App。
- 失败都是 `fail` 事件（`code` 是 `error`，`message` 说原因：用不了中转、连不上服务器、配对码不对或过期、没有这个配对），取消是 `cancelled`。
- `remote end`：这台 Mac 上的会话都结束得了；别的机器上的要 `can_end` 是 true（9.1），App 在这几行、接得上时给「结束…」。退出码：没有这个会话 65、
  id 对上了好几个 64、结束不了（只让看、那边的 cca 旧）67（都带 `fail` 事件），说了以后会话没结束（宿主没有回应、经服务器没接上）是 1。
  界面里的终端正接着这个会话时不用另外处理：会话结束了接入端自己退出（9.3）。
- `remote review`：成了退出 0，stdout 是一行 `评审的意见定了交给 {to}：它还在做就接着带去，停着就随下一句话带去`（`pass`）或者 `评审的意见定了不交给 {to}`（`decline`），事件最后是
  `result`（`done`）的 `remote_updated`，`message` 是同一句。不成都带 `fail` 事件（`code` 是 `error`，`message` 说原因），退出码：参数不对、id 对上了好几个 64，没有这个会话（或者它刚结束）65、
  中转、配对出了问题 66，没有等着定的（别处已经定了、评审换了一轮、评审关了、只让看）67，说了以后没有回话（cca 最多等 15 秒：宿主、评审没回应）1。App 照 `remote rename` 处理：
  命令跑着时那两个按钮点不了；成了显示那一句，67 只提一句原因（不算出错）、这一排先收起来，两种都再查一次 `remote list --json`（列表里还是同一份时不再显示它）；别的失败照常弹出原因，这一排留着可以再点。
  `new`：成了 stdout 是一行 `评审从头开始：下一轮评审起一个新的对话，先给它看这个会话到现在的记录和它以前提过的几条`，事件同上；退出码同上，67 是这个会话没开评审
  （`message` 是「这个会话没开并行评审」），带了意见编号是 64。App 命令跑着时那一项点不了；成了显示那一句，67 只提一句原因、再查一次 `remote list --json`，别的失败照常弹出原因。
- `remote rename` 的退出码：没有这个会话 65、id 对上了好几个 64、别的机器上的会话没接上 66（都带 `fail` 事件）；只让看的、宿主是旧版的 67；
  说了以后没有回话（会话刚结束、那台机器没有回应）是 1。成了的话 stdout 是改好的别名（去掉的是空行）。

### 9.3 界面里的终端：`cca remote attach [-r] <会话的 id>`

接入一个会话就是运行这条命令。它是个普通的终端程序，所以 App 给它一个伪终端，自己画（SwiftTerm，见 macos/Vendor/SwiftTerm/README.md）：

- 怎么运行：App 开一对伪终端（`posix_openpt`），窗口大小先设成终端视图现在的列数、行数；进程的标准输入、输出、错误都是从的那一头，
  别的和平时一样（自己一个会话、信号恢复默认、只继承 0/1/2）。这样起来的进程一开始没有控制终端（macOS 上 `posix_spawn` 打开终端不会让它
  成为控制终端），cca 的接入端自己把标准输入认作控制终端（之后窗口大小变了才收得到 SIGWINCH）。不设 `CCA_EVENTS`，不限时。
- 环境：和平时一样（1），只是不设 `NO_COLOR`，设 `TERM=xterm-256color`。
- 参数：`remote attach <sessions[].id>`；只看不操作（用户选的，或者 `access` 是 `view`）在 id 前面加 `-r`。一律给完整的 id，不给前缀。
- 进出：伪终端上读到的字节原样交给终端视图；按键、鼠标、终端对查询的回答原样写回去；视图的大小变了改伪终端的窗口大小（`TIOCSWINSZ`）。
  cca 这一头说的话（接不上的原因、“会话已经结束”）也是写在这个终端上的，App 不另外解析。
- 连接断了：接着别的机器上的会话时网络断了（这台 Mac 睡了一觉、服务器重启、那台机器掉线又回来），接入端**自己重新接上**，App 不用管、
  也不要自己再起一个：它先把会话在终端上打开的模式关掉，在终端上说一句“连接断了，正在重新接上…”，隔 1～15 秒试一次（一共最多 5 分钟；
  服务器说那台机器上没有这个会话了，45 秒后就不再等），接上以后那边照新接入的补上模式、回放最近的输出、重画。等的这一阵敲的键不送过去
  （不攒着），断开的键（Ctrl-\ 再按 d）、Ctrl+C（下面「Ctrl+C」）和 SIGTERM 照样管用。那边这期间改成只让看了，接上以后在终端上说一句、按键不再送。没接上才退出（68）。
- 同时接着几个：App 可以同时开着几个终端（最多 100 个，3.7.10 起；以前 8 个），各是各的 `cca remote attach` 进程、各有一个伪终端，页顶一排里点哪个显示哪个，
  没在显示的照样接着、照样收输出。一个会话只开一个：已经接着、要的又是同一种接法（操作 / 只看）就换过去，不再运行一次；
  换一种接法是断开原来的再运行。没在显示的终端不改伪终端的窗口大小（停在上次显示时的）。
- 断开：给进程组发 SIGTERM（接入端收到就断开、退出码 0，会话在那边照常运行），3 秒后还在就 SIGKILL。用户在终端里按断开的键
  （先 Ctrl-\，再 d）也一样是进程自己退出。App 在这些时候断开一个终端：点「断开」、关掉它在页顶那一排里的那一格、换一种接法重新接入
  同一个会话；主窗口关了（被挡住、最小化、换到别的页、换到别的终端不算）、退出 App 时全部断开。
- 退出码：自己断开是 0；会话结束了是会话里那个程序的退出码（所以 0 也可能是会话正常结束了：App 看之后查到的列表里还有没有这个会话）；
  64 用法不对；65 没有这个会话；66 经服务器接入别的机器上的会话没成（连不上、那台机器不在线、对不上密钥）；68 宿主没了（没说会话结束
  连接就断了，或者这边太慢被它断开；别的机器上的会话是试了一阵没重新接上）；69 不在终端里；70 按键送不到会话里的程序时按了 Ctrl+C（3.9.9 起，
  会话在那边照常运行：下面「Ctrl+C」）。被信号杀掉是 128 + 信号。会话里的程序自己也可能正好用这几个数退出，分不出来：
  App 照这张表说的那一句只是提示，准话是接入端写在终端上的那一行。
- Ctrl+C（3.9.9 起）：按键送不到会话里的程序时，Ctrl+C 是关掉这个终端（会话在那边照常运行）；送得到时照常送给程序（Claude Code 靠它清空输入、
  连按两次退出，Codex 靠它中断），App 不拦。
  - App 自己认的：还没起来、结束了、没起来（`failed`）、只看的终端，按 ⌃C 就关掉它（和那一格的「关闭」一样，不经接入端；只看的在旧版的接入端下也是）。
  - 接入端认的：能操作、在运行的终端照常把 ⌃C 写进伪终端（0x03，开了 kitty 键盘协议、modifyOtherKeys 的是它们的写法）；接入端只在送不到程序的那一阵
    （连接断了、正在重新接上；那边改成只让看了）把它当成退出：照断开收场，退出码 70。App 看到 70、而且一分钟内用户在这个终端里按过 ⌃C，就关掉终端；
    没按过的（会话里的程序自己用 70 退出）照退出码表说「已断开，会话仍在运行」，终端留着。接入端重连时是阻塞着连的，按键最晚半分钟才看到，所以给一分钟。
  - App 外面的终端里（`cca remote attach`）一样：`-r` 只看的、那边只让看的、重新接上的那一阵按 Ctrl+C 断开退出（70）。
- 全屏（要 `hello.remote_fill`）：会话的大小平时取接着的各处都画得下的（启动它的终端、各处的 `cca remote attach`，列、行各取最小），窗口大的那边
  只用到左上角那一块。全屏显示一个终端时 App 叫会话照这个终端排：往伪终端里写一句 `ESC _ cca;fill=1 ESC \`（APC），不要了写 `ESC _ cca;fill=0 ESC \`。
  接入端认下这一句、不送给会话（`ESC _ cca;` 开头的整条都不送），告诉宿主；宿主只在最后打字的是这一处时照它排（一说要就算它打了字），
  别处打了字照旧取都画得下的，这边再打字又照它。比全屏小的终端（多半是启动它的那个）这一阵画乱了，那边打一个键、这边退出全屏都恢复。
  - 什么时候要：全屏显示着的那个终端、App 在前台时（能操作的；只看的不写，接入端也不理）；退出全屏、换到别的终端、App 换到后面去了不要。
  - 什么时候写：接入端开了原始模式以后（伪终端的设置里 `ICANON`、`ECHO` 都关着）。之前是 bash、还在连，写进去的会回显在终端上：
    等它有输出时再看。一个终端只在要不要变了时写一次。
  - 起终端时 cca 没有 `hello.remote_fill` 的，这个终端一直不写（之后 cca 换了新版，跑着的接入端还是原来那一个）。
  - 用户自己的终端里（App 外面）没有这句话可写：先按 Ctrl-\ 再按 f 一样（再按一次照旧）。
- 贴图片（要 `hello.remote_image` 和会话的 `can_image`，3.9.5 起）：Claude Code、Codex、Antigravity 收到一个图片文件的路径（粘贴进来的）就当成贴了这张图片，
  可会话在别的机器上时这台 Mac 上的文件、剪贴板它读不到。所以图片经会话的通道送过去：宿主存进那台机器的 `~/.cca/remote/paste/`（只有自己能读，
  会话结束时删掉），再把路径当成粘贴敲给里面的程序（9.1 的 `can_image` 是宿主说里面的程序认不认）。这台 Mac 上的会话一样走这条路。
  - App 怎么说：图片写进临时目录（`FileManager.temporaryDirectory`）下 `cca-paste/` 里的一个文件（目录 0700、文件 0600，文件名只用字母、数字、`.`、`_`、`-`），
    往伪终端里写一句 `ESC _ cca;image=<文件的绝对路径> ESC \`。接入端认下、不送给会话，只认这个名字的目录里、自己的普通文件（不认链接），
    读了就删（读不了也删），不比 10 MB 大、开头的几个字节是 PNG、JPEG、GIF、WebP 的才送。和「全屏」那一句一样，接入端开了原始模式才写。
  - 什么时候贴：⌘V、右键粘贴时剪贴板里是图片（截图、在别的 App 里拷的图片：没有字、只有图片数据的取 PNG；在访达里拷的一个图片文件：读它的内容，
    HEIC 这类转成 PNG）；把一个图片文件拖进终端。剪贴板里有字的照旧贴字；拖进来别的文件、几个文件时照「终端」的习惯敲进路径（`\` 转义，括号粘贴）。
  - 没贴上：App 这边贴不了的（不是图片、太大、写不了文件）弹一条提示；宿主那边没贴上的（太大、格式不认、里面的程序不收图片、存不下）
    接入端在终端上弹一条通知（OSC 777）说原因。
  - App 外面的终端里（`cca remote attach` 接着别的机器上的会话、能操作时）：Ctrl+V 是贴这台机器剪贴板里的图片（没有图片时照常把 Ctrl+V 送过去），
    拖进终端的一个图片文件（终端贴进来的是它的路径）也贴过去。
- 终端里的内容（可能有密钥、源码）只在 App 的内存里：不写文件、不进日志、不进事件文件；终端关掉就丢掉。贴的图片只在交给接入端的那一下写进临时文件，
  接入端读了就删。
- 内容来自另一台机器，App 不让它动这台 Mac：
  - 图形一概不画：Kitty 图形协议（它能让终端里的内容叫终端打开本机的文件，再把成不成回给对方）、sixel、iTerm2 的内联图片和传文件
    （OSC 1337）都不处理、不回话，问“是什么终端”时也不说支持 sixel。
  - 终端里的链接只开 `http` / `https`（别的协议、看着像本机路径的都不开）。
  - 会话里的程序往剪贴板放东西（OSC 52）：只在用户正看着这块终端时照办（主窗口在最前面、键盘焦点在终端上；几处接着时宿主只给主的
    那一处），别的时候丢掉；读剪贴板不给。（App 外面的 `cca remote attach`、网页端 3.6.16 起也把它放进控制端的剪贴板，条件是刚送过按键、鼠标，见 docs/dev/remote.md）
  - 用户自己的操作照终端的习惯来：用鼠标选中的字马上放进剪贴板（选中即复制）；右键粘贴剪贴板里的字（和 ⌘V 一样，程序开着括号粘贴模式时
    带上标记；只看的、没在运行的终端不粘）。会话里的程序开着鼠标模式时点击、拖动、滚轮照常交给它，按住 Option 或 Shift 拖才是选字。
    ⇧⏎ 是换行：程序没开 kitty 键盘协议时发 LF，不照 SwiftTerm 发 CR（Claude Code、Codex、Antigravity 都把 CR 当成发出去）。
  - 会话里的程序设的终端标题不显示（终端上面那一行写的是 9.1 的 `topic`）；不响铃；改窗口大小、位置这类请求不理。
  - 通知：接入端把别的机器上的会话推来的通知（会话里的钩子运行 `cca remote notify`；Claude Code、Codex、Antigravity 做完一轮、等着回答时
    cca 自己推，见 docs/dev/remote.md）写成 OSC 777 的 notify（`ESC ] 777 ; notify ; 标题 ; 正文 ESC \`）；会话里的程序自己写的 OSC 777、OSC 9
    （只有一段字；数字开头的是进度条，不算）一样对待。Codex 的会话里它自己写的 OSC 9 宿主换成推来的这一种，不原样给接入方（不会弹两次）。App 只认 `where` 是 `peer` 的会话的（这台 Mac 上的，钩子自己会弹），用户正看着这块终端时不弹，同一个终端 3 秒最多一条；
    标题、正文去掉控制字符、限长度，副标题是 App 自己写的「来自「机器名」 · 账号」。点通知回到这个终端。第一次弹的时候系统会问要不要允许 cca 发通知。

### 9.4 远程启动：`cca remote template`、`cca remote allow <配对的 id> launch on|off`

要 `hello.remote_launch`。允许远程启动的配对的设备能挑这台 Mac 上的一个模板新建会话、再接入它：iPhone 上的 cca App；有
`hello.remote_launch_machines` 的 cca 配对过的电脑也行（`cca remote launch`，Mac 上的 cca App，9.5）。模板写好用哪个工具、
带哪些参数，那边改不了；起的时候那边挑用哪个账号（这台 Mac 上这个工具的、会话走同一台中转服务器的，3.7.10 起；以前的模板定好了账号），能带一句开场白。
在哪个文件夹里起平常不写在模板里（4.2.8 起，要 `hello.remote_dirs`；以前的模板必须写）：那边从这台 Mac 的**授权目录**里挑一个项目——授权目录本身、它里面哪一层的文件夹都行，
隐藏的不行（docs/dev/launch.md「在哪个文件夹里启动」）；总在同一个文件夹里起的，模板写着它，那边换不了。授权目录整台 Mac 一份，哪个配对的设备都一样，只在这台 Mac 上加、去掉。
模板不分 Team（2026-12-02 起；3.7.12～3.9.0 每个模板归属一个 Team）：不管在哪个 Team 的服务器上配对的设备都看得到、用得了它，能挑的账号是会话走那台服务器的。等它们来的是这台 Mac 上的一个后台进程（启动器：有允许远程启动的设备时 cca 装上、起来，
macOS 上是 LaunchAgent；一台都没有了卸掉），经 Team 的服务器中转，和那边之间照样端到端加密（细节、线上的格式见 docs/dev/launch.md、
server/README.md）。模板只在这台 Mac 上改：App 的「远程会话」页「远程启动」一节列出模板，能新建、修改、删除，下面是授权目录，能添加、移除；「已配对的机器」里手机（cca 够新时
电脑也有）那一行有「允许远程启动」。

`cca remote template list --json`（只读，不联网）：

```json
{
  "version": 1, "kind": "remote_templates",
  "templates": [
    {"id": "1a2b3c4d", "name": "修 bug", "tool": "claude", "account": "", "account_key": null, "account_name": null,
     "dir": "", "args": ["--model", "opus", "--append-system-prompt", "说中文"],
     "args_line": "--model opus --append-system-prompt '说中文'", "line": true, "digest": "3f9a0c1d2e4b5a69",
     "team": null, "team_name": null, "problem": null, "model": null, "effort": "high", "fast": true,
     "swarm": {"allow": ["agy:grace-example-com-5c6d7e", "codex:frank-example-com-2b3c4d"], "max": 3}},
    {"id": "9c0d1e2f", "name": "笔记", "tool": "codex", "account": "", "account_key": null, "account_name": null,
     "dir": "/Users/me/notes", "args": [], "args_line": "", "line": true, "digest": "0f1e2d3c4b5a6978",
     "team": null, "team_name": null, "problem": "no_account", "model": "gpt-6.2-sol", "effort": null, "fast": null, "swarm": null}
  ],
  "teams": null,
  "launcher": {"running": true, "templates": 2, "peers": 1},
  "choices": {
    "claude": {"models": ["fable", "opus", "sonnet", "haiku"], "efforts": ["low", "medium", "high", "xhigh", "max"], "fast": true},
    "codex": {"models": ["gpt-6.3-astra", "gpt-6.2-astra", "…"], "efforts": ["low", "medium", "high", "xhigh", "max"], "fast": true},
    "agy": {"models": ["gemini-4-neon", "…"], "efforts": ["low", "medium", "high", "xhigh", "max"], "fast": false}
  },
  "dirs": [{"path": "/Users/me/projects", "exists": true}, {"path": "/Volumes/Work/clients", "exists": false}]
}
```

- 退出 0 就有文档；没有模板时 `templates` 是空的。
- `templates[]`：照加的先后（改过的位置不变），最多 16 个。
  - `id`：8 个十六进制字符，`add --replace`、`rm` 的参数。`name`：对方挑模板时看到的名字（不重名，最长 40 个字）。`tool`：`claude` | `codex` | `agy`。
  - `account`、`account_key`、`account_name`：3.7.10 起模板不带账号（起的时候挑），`account` 是空字符串、另两项是 null，只为 3.7.9 及以前的 App 留着
    （它当这个模板的账号没了：改模板时要先选一个账号才存得了，选的 cca 不理）。3.7.9 及以前的 cca 给的是存着的账号（邮箱）、账号表里现在的键、名字。
  - `dir`：在哪个文件夹里起（绝对路径；App 显示时主目录写成 `~`）；空字符串（4.2.8 起）是没写，启动的那一头从授权目录里挑一个项目（App 写「启动时选项目」）。`args`：起会话时带的参数，一项一个，原样交给工具（不经 shell）。
    `args_line`：`args` 拼成的一行，照 shell 的写法（要引的才用单引号引起来，空格隔开；没有参数是空字符串）：App 显示它、修改时填它，
    `add --args-line` 拆回去是原样。缺了这一项时 App 照同样的写法拼（不然改模板时参数会被清空）。
  - `line`：起会话时能带一句开场白（Claude Code、Codex 的模板，参数里还没有一句话的：除了选项和选项的值没有别的参数，也没有 `--`；
    Antigravity 的模板，参数里没有 `-i` / `--prompt-interactive`、也没有不是选项的参数的。以前的 cca 给 Antigravity 的模板一律是 false）。
  - `digest`：工具、文件夹、参数的摘要（16 个十六进制字符；3.7.9 及以前账号也算在里面；3.9.5 起另外设的模型、思考强度、快速模式也算，带着协作的连协作也算）：对方起会话时带回来，和现在的对不上（模板改过了）就不起。这一节 App 不用它（9.5 里用的是那台机器给的）。
  - `model`、`effort`、`fast`（3.9.5 起；旧版 cca 没有）：模板另外设的模型（字符串）、思考强度（`efforts` 里的一个）、快速模式（true 开、false 关），
    没设的是 null：起会话时照工具自己的设置（用户的设置文件、上次 `/model` 选的）。设了的起会话时放在模板的参数前面交给工具
    （Claude Code 和 Antigravity 是 `--model`、`--effort`、`--fast-mode on|off`，Codex 是 `-m`、`-c model_reasoning_effort=…`、`-c service_tier=…`）；
    参数里已经写了同一样的存不了（`add` 时 `fail`）。App 写在模板那一行的说明里，修改时填进弹层。
  - `swarm`（要 `hello.swarm`；旧版 cca 没有）：带着「协作」的模板（docs/dev/swarm.md「从模板开」），没有是 null。起的会话当多账号协作的领队
    （`cca [工具] swarm`，9.6），队员只能用 `allow` 里的账号、同时最多 `max` 个（1～8）。`allow`：`工具:账号的编号`（账号的编号是 2.2 里账号的
    `id`，改别名不变），照这个排好、不重复，最多 32 个；这台 Mac 上已经删掉了的账号还留着（`problem` 见下面）。
    只有 `claude`、`codex` 的模板能带（Antigravity 当不了领队）。圈账号、存模板就算同意了（起的时候 cca 不再问 `consent.swarm`）；对方挑的领队的账号在
    `allow` 里时，这一次不给队员用，只剩它一个时不起（对方收到 `swarm`）。App 写在那一行的说明里（「协作：队员用 …（最多 N 个）」），修改时填进弹层。
  - `team`、`team_name`：总是 null（接口只加不删，照旧给）。3.7.12～3.9.0 的 cca 给的是模板归属的 Team 的编号、名字（只有在这个 Team 的服务器上配对的设备
    看得到它）；3.7.11 及以前的 cca 没有这两项。App 不读。
  - `problem`：现在用不了的原因，用得了是 null（先后照下面）：`no_account`（这个工具一个账号都没有：先加一个）|
    `no_dir`（文件夹不在了）| `no_roots`（没写文件夹，又一个授权目录都没有——都不在了也算，4.2.8 起）| `bad_args`（不是交互的会话——打印模式、子命令这类跑完就退出的——或者带着这些参数启动前的检查过不了）|
    `no_relay`（这个工具的账号的会话都不经中转：这台 Mac 还不在哪个 Team 里，或者账号都归一个用不了它的服务器的 Team）|
    `no_swarm`（带着协作，`allow` 里的账号都不在这台 Mac 的账号表里了：改一下模板的「协作」；排在 `no_account` 后面）。3.7.12～3.9.0 的 cca 还有排在最前面的
    `no_team`（这台 Mac 已经退出了模板归属的 Team）。App 把原因标在那一行；不认识的值说“现在用不了”。某台配对的设备看不看得到一个用得了的模板，
    看这个工具有没有会话走它配对的那台服务器的账号（没有的不放进给它的说明）。
- `teams`：总是 null。3.7.12～3.9.0 的 cca 给的是模板能归属的 Team（`id`、`name`、`default`）：那时的 App 有它才让选 Team、存的时候带 `--team`；
  是 null 时那时的 App 当 cca 是旧版：不让选、不带 `--team`，和现在的一样。
- `launcher`：`running`：启动器在不在跑；`templates`：有几个模板；`peers`：有几台配对的设备能远程启动（`peers[].launch` 是 true 的）。
  `remote list --json` 里也有同样的一份（9.1）。有允许远程启动的设备时，App 在「远程启动」一节说一句启动器在不在跑。
- `choices`（3.9.5 起；旧版 cca 没有：App 不显示模型、思考强度、快速模式，存的时候也不带它们）：各个工具（键是 `tool`）能另外设的。
  `models`：常用的模型名（弹层里给的建议，照工具里 `/model` 列的先后；不在里面的也能填）；`efforts`：思考强度能选的几档（照先后）；
  `fast`：有没有快速模式（Antigravity 没有：弹层里不给，存的时候不带 `--fast`）。不认识的工具不管。
- `dirs`（4.2.8 起；旧版 cca 没有）：授权目录，照加的先后，最多 16 个：`path` 是绝对路径（`remote dirs rm` 的参数），`exists` 是文件夹还在不在（不在的标出来，能去掉；
  盘没接上时也是 false，接上了又能用）。cca 只看它在不在，不打开它：macOS 不会因此问要不要允许读「文稿」这些文件夹。
- 刷新：模板、授权目录只在这台 Mac 上改，不定时查：「远程会话」页打开时、点「刷新」、做完下面的命令以后各查一次；定时查到的 `remote list --json` 里
  `launcher.templates` 和手里的模板个数对不上（在终端里加过、删过）时再查一次（上次没查成的不跟着列表一遍遍查）。同一时间只跑一个。

| 命令 | 做什么 | 方式 |
|---|---|---|
| `cca remote template add --name <名字> --tool <工具> [--dir <文件夹>] [--replace <编号>] [--model <模型>] [--effort <思考强度>] [--fast on\|off] [--swarm-allow <工具:账号,…> [--swarm-max <N>]] (--args-line <一行参数> \| -- [参数…])` | 新建一个模板；带 `--replace` 是改那一个（编号、位置不变；整个换掉：没给的模型、思考强度、快速模式、协作就是不设）。`--swarm-allow`、`--swarm-max`（要 `hello.swarm`）：协作圈的账号（`工具:账号`，逗号隔开，账号照 `cca @账号` 那样认，App 给 `allow` 里那样的编号也认）、最多几个队员（1～8，不给是 4）；只给 `--swarm-max`、Antigravity 的模板、没有的账号 `fail`。`--model`、`--effort`、`--fast`（3.9.5 起，要 `choices`）：另外设的模型（最长 64 个字，不以 `-` 开头，不带控制字符）、思考强度（`choices[tool].efforts` 里的一个）、快速模式（`choices[tool].fast` 是 true 的工具才给）；值是空的等于没给；参数里已经写了同一样的 `fail`。模板不分 Team：3.7.12～3.9.0 的 App 给的 `--team <Team 的编号>` 认得、不理（写的是这台 Mac 不在的 Team 也一样），这一版的 App 不给。3.7.10 起不带账号（给了 `--account` 也不理；3.7.9 及以前的 cca 要它：照 `cca @账号` 那样认，存成邮箱，这一版的 App 不给，那样的 cca 会 `fail`）；`--dir` 要已经在，不给（或者是空的）就是启动时从授权目录里挑（要 `hello.remote_dirs`，以前的 cca 在终端里问、App 不给就 `fail`）。参数两种给法，只能用一种：`--args-line` 后面是照 shell 的写法写成的一行（App 一律用它，弹层里的那一行原样给；没有参数是空字符串），cca 拆成一项一项（空白隔开；单引号里的原样；双引号里反斜杠只让 `"`、`\` 原样；引号外的反斜杠让下一个字符原样；不展开 `~`、`$HOME`、`*`）；或者一项一项放在 `--` 后面（终端里用）。校验不过（参数那一行拆不开、名字重了、文件夹不在、模板太多、参数太多或者用不了）时 `fail`，`message` 说原因 | 无交互命令（都给全时不问；缺了的只在终端里问）；`result` 的 `remote_updated` |
| `cca remote template rm <编号>` | 删掉一个模板（也认名字，App 一律给编号）；已经用它起的会话照常运行。App 先自己问一句（cca 不发 `consent`） | 无交互命令；`result` 的 `remote_updated` |
| `cca remote dirs add <文件夹>` / `rm <文件夹>` | 加、去掉一个授权目录（要 `hello.remote_dirs`；App 给绝对路径）。`add`：要已经在；根目录、已经加过的、第 17 个 `fail`。`rm`：只是不再授权，文件夹不动，已经在里面起的会话照常运行；没有它的 `fail` | 无交互命令，不用同意；`result` 的 `remote_updated` |
| `cca remote allow <配对的 id> launch on\|off` | 这台配对的设备能不能用这台 Mac 上的模板新建会话（9.2） | 无交互命令；打开时先 `consent.remote_launch`（4.2、4.3）；`result` 的 `remote_updated` |

- App 里新建、修改模板是一个弹层：名字；工具（启用了的；这个工具还没有账号时说一句：存得了，加了账号才用得了）；
  Team（有 `teams` 时：归属哪个，不止一个时是下拉菜单，新建时先选上 `default` 的，改的时候是原来的——原来的退出了、没有归属的先选上 `default` 的；一个都没有时说先加入一个、存不了）；
  文件夹（有 `hello.remote_dirs` 时是两选一：「启动时选项目」，新建时默认是它，下面写着现在有哪些授权目录，一个都没有时能在这里添加；「固定一个文件夹」，打开面板选。没有时只能打开面板选一个）；有 `choices` 时：模型（一行字，留空是用工具自己的设置，旁边的菜单列着 `models`）、思考强度（默认 + `efforts` 的几档）、
  快速模式（默认 / 开 / 关；工具没有快速模式时说一句），换了工具时模型清空、思考强度新工具没有的回到默认；参数是一行字（修改时填 `args_line`），
  存的时候原样交给 cca（`--args-line`），App 不自己拆。cca 说不行（拆不开、校验不过）时原因写在弹层里，接着改。
  3.9.4 及以前的 App 不认 `choices`：改模板时不给这几项，存下的模板就没有了（`--replace` 是整个换掉，cca 不替它留着）。
  参数里不能写 `--review`（4.1.28 起 cca `fail`）：并行评审不写进模板，每次起会话时定（9.5）。
  有 `hello.swarm` 时工具是 Claude Code、Codex 的还有「协作」一节：开关「起的会话当领队」，打开以后照工具分组勾队员能用的账号（`_gui state` 里的账号，
  名字旁边是剩下的额度）、最多几个队员（1～8，默认 4）；一个都没勾时存不了。不认 `swarm` 的 App 改模板时不给这一节，存下的模板就没有协作了（同上）。
- 「授权目录」（要 `hello.remote_dirs`）在模板的下面：一行一个，「添加…」打开面板选文件夹，「移除」直接去掉（不删文件夹，能再加回来，不另外问）；一个都没有时说一句先添加一个。
- 「允许远程启动」：有 `hello.remote_launch_machines` 时手机、电脑那一行都有，没有时只给手机（`peers[].web`）；`incoming` 不是 `control` 时开关停用、
  旁边说先改成「查看和操作」（cca 也这么查）。
- 终端里给人看的：`cca remote template`（不带 `--json` 的 `list`）、`cca remote dirs`、`cca remote launcher [status|log]`；App 不用。

### 9.5 用配对过的另一台机器上的模板新建会话：`cca remote projects … --json`、`cca remote launch … --json`

要 `hello.remote_launch_machines`。9.4 反过来：配对过的另一台机器（它上面的 cca 3.7.7 起）允许这台 Mac 远程启动时（那台机器上
`cca remote allow <这台 Mac> launch on`），这台 Mac 能挑那台机器上的一个模板，在那台机器上新建会话、接入它，和 iPhone 上的 cca App 做的一样。
那台机器的启动器和它能用的模板在 `remote list --json` 的 `peer_launchers` 里（9.1，跟着列表定时查）。参数照那台机器写的模板，
这里改不了；账号起的时候挑（`peer_launchers[].accounts`；那台机器的 cca 3.7.9 及以前的照模板定的账号），模板没写文件夹的（`pick`，那台机器的 cca 4.2.8 起）
还要挑一个项目，能带一句开场白。

在那台机器上能挑哪些项目：`cca remote projects <配对的 id> --json`（要 `hello.remote_dirs`）：

```json
{"version": 1, "kind": "remote_projects", "peer": "b1b1…（32 个十六进制字符）", "machine": "office-linux",
 "roots": ["~/srv", "~/work"], "dirs": ["~/srv/api", "~/work/site", "~/srv", "~/srv/billing", "~/work", "~/work/notes"],
 "recent": 2, "more": 0, "partial": false}
```

- `roots`：那台机器的授权目录（还在的，照它加的先后）。`dirs`：能挑的文件夹，路径是那台机器上的、主目录写成 `~`，挑好的原样给 `remote launch --dir`：
  前 `recent` 个是近 30 天在里面开过会话的（最近的在最前面），后面照授权目录的先后、按名字排，授权目录本身在它里面那些的前面；不重复。列的是授权目录里第一层的文件夹、
  再往下两层里的 git 仓库、近 30 天用过的；没列出来的也能用（授权目录里哪一层的都行），App 只给列出来的。`more`：太多了、没列出来的有几个。`partial`：有的授权目录没读到
  （那台机器的系统在问要不要允许读，或者读得太慢），只列了它本身。这些是那台机器说的，cca 去掉了路径不对、带控制字符的，App 当普通文字显示。
- cca 要进那台机器的启动器问（端到端加密，几秒钟），只在选了 `pick` 的模板、点「刷新」时问，不跟着列表定时问。没成的 `fail`、退出码和下面的 `remote launch` 一样：
  那台机器一个授权目录都没有是 67（`message` 说到那台机器上加）；那台机器的 cca 是 4.2.7 及更早也是 67（那样的机器没有 `pick` 的模板，App 问不到这一步）。

`cca remote launch <配对的 id> <模板的编号> --digest <摘要> --size <列>x<行> [--dir <项目>] [--account <账号的编号>] [--review] [--line <开场白>] --json`：

```json
{"version": 1, "kind": "remote_launch", "id": "f7f7…（32 个十六进制字符）",
 "session": {"id": "f7f7…", "short": "f7f7f7f7", "where": "peer", "peer": "b1b1…", "machine": "office-linux", "tool": "claude", "name": "工作",
             "host_name": "主力", "cwd": "~/srv/api", "since_epoch": 1794042000.0, "viewers": 0, "local_terminal": null,
             "state": "ok", "access": "control", "team": "5d0c2a9be17f4c3e8a6b1d2f3e4c5a6b"}}
```

- 参数：`peer_launchers[].peer`、`templates[].id`、`templates[].digest`（原样带上：那台机器上改过了就不起）；`--size`：新会话一开始多大
  （20～500 列、5～300 行，超出的 cca 夹到范围里；接进去以后会话跟着接入的终端调）；`--dir`：挑的项目（`remote projects` 的 `dirs` 里的一个，原样带上）：
  模板的 `pick` 是 true 时必须写，不是的不能写；`--account`：挑的账号（`peer_launchers[].accounts[].id`；
  `accounts` 是 null 时不能写，能挑的只有一个时可以不写）；`--review`（4.1.28 起）：这个会话打开并行评审，由那台机器上选好的账号评审（`peer_launchers[].reviews` 里有这个模板的工具才能写）；`--line`：开场白（模板的 `line` 是 true 才能带；
  不能是空白、不超过 500 个字、不能有换行这些控制字符，不对的 cca `fail`）。cca 问服务器、进那台机器的启动器（端到端加密）、说要起哪个，
  等它回话（最多 25 秒），起好了再等新会话在服务器上登记好（最多 45 秒，每 1.5 秒问一次）才退出。
- 退出 0 就有文档：`id` 是新会话的编号；`session` 是 `remote list --json` 的 `sessions[]` 里它那一项，45 秒还没登记好时是 null
  （会话起来了，过一会儿列表里会有）。App 拿到 `session` 就照 9.3 接入它（`remote attach`，能操作）；是 null 时说一句，不接。
- 那台机器打开了「启动前检查风险」、发现了可以照样启动的风险时：退出码 2，什么都没起，`fail` 前面有一条 `consent`（`risk_conflict`，带 `choices`，4.2）。
  App 照 4.3 弹对话框问，同意了带着 `CCA_GRANT` 重跑同一条命令，几样风险一次问一样；选「不启动」的弹层留着（能换一个账号），不算没成。
  （4.1.29 及以前的 App 在这里不问，直接说没成。）
- 没成都有一条 `fail` 事件（`code` 是 `error`，`message` 说原因，stderr 上也是这一句）。退出码：64 参数不对（能挑的不止一个却没写 `--account`、要挑项目却没写 `--dir`、不用挑却写了、
  那台机器的 cca 是旧版却写了，那台机器上还没选由谁评审、cca 是旧版却写了 `--review`）；65 没有这个配对、这个模板、这个账号，那台机器现在没让这台 Mac 远程启动（或者它的启动器不在）；66 经服务器没成（连不上、
  那台机器不在线、没等到回话）；67 那台机器不起（模板在那边改过了、没有这个模板了、挑的账号没了或者改走别的 Team 的服务器、选来评审的账号没了、文件夹没了、挑的文件夹不在它的授权目录里了、那边的会话太多、
  起得太勤……`message` 是 cca 照那台机器给的原因说的）。
  App 把 `message` 写在弹层里，列表再查一次（模板、摘要可能变了）。
- App 里：「可以接入的会话」里允许这台 Mac 远程启动的那台机器自成一组（没有会话也有），标题旁边是「新建会话…」（那台机器 `state` 不是 `ok`、
  没有模板时停用）；点了是一个弹层：挑模板（只有一个时先选上）、模板是 `pick` 的挑项目（去问那台机器，问的时候说一声；「最近用过」一组，再一个授权目录一组，多了能按名字找，
  旁边是「刷新」；问不到时写原因；只有一个能挑时先选上；换了模板选着的还在）、挑账号（`accounts` 不是 null 时：这个模板的工具能挑的，只有一个时先选上；换了模板、
  选着的不在能挑的里面了就不选）、`reviews` 里有这个模板的工具时可以打开「并行评审」（每次打开弹层都是关着的；下面一句说由那台机器上选好的哪种工具的账号评审、这一轮的对话会发给它）、能带开场白的可以写一句，「新建会话」。`--size` 用上一次在这里开的终端的大小，
  还没开过是 120x36。
- 终端里：`cca remote projects [机器]` 列出能挑的项目，`cca remote launch`（不写模板）列出能用的模板，`cca remote launch [机器] <模板> [--dir 项目] [--account 账号] [--review] [--line 开场白]` 起好了在这个终端里接进去；App 不用。

### 9.6 多账号协作：`cca swarm list --json`、`cca swarm stop|clean`（要 `hello.swarm`）

协作是几个账号一起做一件事：用户开协作时圈定队员能用的账号，开协作的那个会话当**领队**（Claude Code 或者 Codex；Antigravity 当不了领队，
它的账号可以当队员），cca 给它一组工具（MCP），它照任务挑圈定的账号开**队员**、派活、看回复、合并改动。每个队员是那个账号完整的会话
（它自己的登录、出口、额度）：没有终端的远程会话（9.1 的 `swarm.role` 是 `worker`），在仓库里 `.cca-swarm/<编号的前 8 位>-<名字>` 这个 git worktree、
`swarm/<编号的前 8 位>/<名字>` 这个分支里改文件（不在 git 仓库里开的协作，队员和领队在同一个文件夹里改）；改文件不问，跑命令要等用户接进它的会话里确认
（领队替用户点不了）。队员的额度用完了就停下（`turn.state` 是 `failed`、`limit` 是 true），由领队决定怎么办，cca 不自己换账号。领队退出时队员一起结束，
worktree、分支和对话都留着。一个账号同时只当一个队员，领队自己的账号不当队员；同时最多几个队员是开协作时定的（默认 4 个，最多 8 个）。

```json
{"version": 1, "kind": "swarms", "generated_epoch": 1794042000.0,
 "swarms": [
  {"id": "0a1b2c3d4e5f6a7b", "dir": "/Users/me/projects/site", "repo": "/Users/me/projects/site", "active": true, "max": 4,
   "since_epoch": 1794041000.0, "lead": {"tool": "claude", "account": "工作"},
   "workers": [
     {"name": "api", "tool": "codex", "account": "备用", "state": "done", "sid": "4b4b…（32 个十六进制字符）",
      "branch": "swarm/0a1b2c3d/api", "dir": "/Users/me/projects/site/.cca-swarm/0a1b2c3d-api", "since_epoch": 1794041100.0, "limit": false,
      "model": "gpt-6.2-sol", "kind": "code"}
   ],
   "board": 15, "board_file": "/Users/me/.cca/swarm/0a1b2c3d4e5f6a7b/board.jsonl"}
 ]}
```

- 只读、不联网（问一遍这台 Mac 上每个队员的会话宿主），退出 0 就有文档。照开协作的先后，结束了的、清掉以前的也在。
- `id`：协作的编号（16 个十六进制字符；`swarm stop|clean` 的参数，写开头几位也行）；`dir`：开协作的文件夹；`repo`：它所在的 git 仓库的顶层（不在仓库里是空字符串）；
  `active`：还在进行（领队还开着）；`max`：同时最多几个队员；`since_epoch`；`lead`：领队的工具和账号（`account` 是这台 Mac 上的叫法：别名，没起别名的是邮箱）。
- `workers[]`：领队开过的队员，照开的先后（结束了的也在）。`name`：队员的名字（同 9.1 的 `swarm.name`；一次协作里不重名：它是分支名的一部分）；
  `tool`、`account`：哪种工具的哪个账号；`state`：9.1 `turn.state` 的那几种，再加 `stopped`（被结束了：`swarm stop`、领队结束了它、领队退出了）|
  `gone`（会话已经没了）；`limit`：额度用完了（只有 `state` 是 `failed` 时可能是 true）；`sid`：它的会话的 id（9.1 的 `sessions[].id`：会话还在时 App 照它接入、结束）；
  `branch`、`dir`：它的分支和 worktree（不在 git 仓库里时 `branch` 是空字符串、`dir` 是开协作的文件夹）。认不出的 `state` 当 `working`。
  `model`：领队给它的模型（空字符串是照那个工具自己的默认）；`kind`：判别器给这件活归的类（下面「判别器」；空字符串是旧的记录）。
- `board`：看板最新一条的编号（0 是还没有）；`board_file`：看板文件的路径，App 盯着它（变了再要 `swarm board --json`），不读它的内容。
- 开协作（App 的「开协作…」）：交给终端（6），在选好的文件夹里运行 `cca [codex] swarm @<领队的账号> --allow <工具>:<账号>,… [--max <N>] [--review]`。
  `<工具>` 是 `claude`、`codex`、`agy`，`<账号>` 写账号的别名、邮箱或编号（同 `cca @账号`）。cca 在终端里说明这次协作（能用的账号、在哪改）、问同意（4.2 的 `swarm`），
  同意了就在这个终端里起领队；之后领队和队员在「远程会话」页（9.1）里按协作分在一起（「远程会话」的开关关着时领队不在列表里，队员总在）。App 不用提问会话开协作：
  领队是个交互会话，要一个终端。手机上经带协作的模板开（9.4）。`--review`（要 `hello.review_launch`）：领队的会话打开并行评审，队员的不评；弹层里是「并行评审」这个开关，
  领队用的工具选好了由谁评审时才有，默认关着、不记。
- `cca swarm stop <协作> [<队员的名字>]`：结束整个协作（全部队员，领队在远程会话里时也结束它）或者一个队员。无交互命令，先 `consent.swarm_stop`（4.2，默认 no）；
  做完是 `result` 的 `swarm_updated`。只结束一个队员时，领队之后还能再开一个（名额空出来了）。
- `cca swarm clean <协作>`：清掉结束了的协作留下的 worktree 和分支（会丢东西的 worktree、还有没合进去的分支留着，`result` 的 `message` 说清了什么、留着什么、为什么；仓库已经不在了的只删记录，也说一句）。
  无交互命令，先 `consent.swarm_clean`（4.2）；还在进行的协作 cca 直接 `fail`。App 在结束了的协作上给「清理…」。

**看板**（docs/dev/swarm.md「共享看板和判别器」）：一次协作里所有会话共用的一份记录——领队派的活、每个队员每一轮的结果（cca 自动贴）、
判别器的结论、成员自己贴的话（领队、队员的 `swarm_post`）。cca 经各工具的钩子把别人新贴的放进每个会话的上下文。人在四端只看、不贴：要说的跟领队说。

```json
{"version": 1, "kind": "swarm_board", "id": "0a1b2c3d4e5f6a7b", "latest": 15, "more": 0,
 "entries": [
  {"n": 14, "at_epoch": 1794041500.0, "by": "api", "tool": "codex", "model": "gpt-6.2-sol", "kind": "result", "to": "",
   "text": "做完了：parse() 改成返回 Result；改了 src/parse.rs、tests/parse.rs", "full": true, "who": "api（Codex · gpt-6.2-sol）"},
  {"n": 15, "at_epoch": 1794041510.0, "by": "lead", "tool": "claude", "model": "", "kind": "post", "to": "web",
   "text": "先别动 src/parse.rs，等 #14 合进来", "full": false, "who": "lead"}
 ]}
```

- `cca swarm board <协作> [--since <N>] --json`：只读、不联网，退出 0 就有文档；协作找不到时 `fail`。`since` 以后的，照编号的先后，最多 200 条（多了给最新的，`more` 是没给的条数）。
  `latest`：最新一条的编号。`entries[]`：`n`（编号，从 1 起）、`at_epoch`、`by`（`lead` 或者队员的名字）、`tool`、`model`（贴的那个会话的工具和模型，模型不知道是空的）、
  `kind`（`task` 领队派的活、`result` 队员这一轮停下时 cca 贴的结果、`route` 判别器的结论、`post` 成员自己贴的；认不出的当 `post`）、`to`（给谁：空字符串是大家，
  `lead` 或者队员的名字）、`text`（一行，最多 200 个字）、`full`（另存了全文：长的话、队员回复的全文）、`who`（给人看的叫法：领队是 `lead`，队员是名字加程序名、模型）。
  字里只有成员的名字、程序名和模型名，没有账号、邮箱。
- `cca swarm board <协作> --entry <N> --json`：一条，`{"version": 1, "kind": "swarm_board_entry", "id": …, "entry": {…}}`，`entry` 是上面那样的一条、多一个 `full_text`
  （另存的全文，最多 64 KB，可以有换行；没另存的是那一行）；没有这一条时 `fail`。
- 不带 `--json` 是给人看的：一条一行（「12:03  #14 api（Codex · gpt-6.2-sol）做完了：…」）。

**判别器**：一件活交给哪个工具、哪个模型合适，单说一句适不适合 Claude Code。cca 在本地照偏好表、圈定账号的套餐、额度、上次的模型检测和本机的历史算，
只是建议：账号还是领队点。App 在「协作」一节的标题上给「判别器…」（偏好表，看、改、恢复默认的）：

```json
{"version": 1, "kind": "swarm_route", "custom": false, "default_since": "2026-12-10", "judge": false,
 "kinds": [
  {"kind": "code", "text": "改代码、跑测试", "models": [{"tool": "claude", "model": "fable", "label": "Claude Code · Fable"},
                                                    {"tool": "claude", "model": "opus", "label": "Claude Code · Opus"}]},
  {"kind": "review", "text": "只读代码（审查、找问题）", "models": []}
 ],
 "choices": [{"tool": "agy", "model": "gemini-4-carbon", "label": "Antigravity · Gemini 4 Carbon"}]}
```

- `cca swarm route --show --json`：只读。`kinds[]` 是六类（`code`、`review`、`text`、`research`、`vision`、`reason`，照这个先后；认不出的类不显示），`text` 是给人看的说法，
  `models` 是这一类先后列的模型（空的是不排先后：只看能不能用、额度和本机的历史）；`custom`：用的是用户改过的那一份（false 是 cca 默认的，`default_since` 是它哪天定的）；
  `choices`：能选的模型（三种工具的模型表）；`judge`：config.json 里设了外部判别器（`swarm_judge`，只能在终端里设）。`label` 原样显示。
- `cca swarm route --set <类> [<工具>:<模型>,…]`：改一类的先后（不写模型是不排先后）；`cca swarm route --reset`：回到 cca 默认的。无交互命令，不用同意；做完是 `result` 的
  `swarm_updated`（`message` 是改完的那一句），再读一次 `--show --json`。类、模型认不出时 `fail`。
- `cca swarm route "<活>" [--kind <类>] [--safeguard] [--swarm <协作>] --json`：判一次（只读，不贴看板）：`kind`、`kind_text`、`kind_by`（`lead` 给的、`guess` 照关键词猜的、
  `judge` 外部判别器改的）、`claude_code`（`yes` | `no` | `either`）、`fit`（那一句）、`candidates[]`（排好的：`tool`、`model`、`label`、`account`、`preferred`、
  `deprioritized`、`reasons[]`）、`excluded[]`（`tool`、`account`、`why`）、`judge`（`builtin` | `external`）、`advice_only`（总是 true），有时有 `note`；
  躲开 Claude 时（`--safeguard`：这件活可能被 Claude 的 safeguards 拦下，或者这次协作里同一类的活被拦过）有 `safeguard`（`by`：`lead` | `swarm`，`why` 是那一句），
  Claude 的模型都在 `excluded` 里、`claude_code` 是 `no`。`--swarm` 只看那次协作圈定的账号，不给是三种工具账号表里的全部。App 现在不用它。

### 9.7 会话共享：`cca remote share`、`cca remote unshare`（要 `hello.remote_share`）

把这台 Mac 上的**一个会话**给别人，不用配对：给 Team 里的别的设备（只能看，或者能操作），或者给 Team 外面的人一个一次性的链接（**只能看**，没有别的写法）。对方看得到的只有这一个会话，
改不了名、结束不了它、定不了评审的意见；能做什么由会话的宿主守着（docs/dev/remote.md「会话共享」），App 只管挑、显示、停。会话结束、到时间、停止共享就断开。
要会话的 `can_share`（9.1）；会话走哪个 Team 的服务器，就只能给那个 Team 里的设备。

`cca remote share <会话的 id> --json`：能共享给哪几台、现在共享给了谁（只读；要问一次 Team 的服务器）：

```json
{"version": 1, "kind": "remote_share", "session": "3a3a…（32 个十六进制字符）", "team_name": "研发组",
 "members": [{"id": "0c0c0c0c0c0c0c0c", "name": "MacBook", "seen_age": 12.0}, {"id": "1d1d1d1d1d1d1d1d", "name": "office-linux", "seen_age": null}],
 "shares": [
   {"id": "d1d1…（32 个十六进制字符）", "kind": "team", "name": "MacBook", "access": "control", "state": "ok",
    "since_epoch": 1794041000.0, "until_epoch": null, "watching": true, "member": "0c0c0c0c0c0c0c0c"},
   {"id": "e2e2…", "kind": "link", "name": "小王的 iPhone", "access": "view", "state": "ok",
    "since_epoch": 1794041100.0, "until_epoch": 1794044700.0, "watching": false},
   {"id": "f3f3…", "kind": "link", "name": "", "access": "view", "state": "waiting",
    "since_epoch": 1794041800.0, "until_epoch": 1794042400.0, "watching": false}],
 "error": null}
```

- `members`：这个 Team 里别的设备（没有这台 Mac 自己），最近连过服务器的在前。`id`：设备的编号（16 个十六进制字符，写给谁用它）；`name`：Team 里的名字，几台看着一样的后面带着编号的前 8 位（`MacBook（0c0c0c0c）`）；`seen_age`：多少秒以前连过服务器，还没来过是 null。
  没问到时是 null，原因在 `error` 里（连不上服务器、服务器太旧要 Team 的管理员更新、会话是旧版的 cca 起的……），App 原样显示；`shares` 照给。
- `shares[]`（9.1 的 `sessions[].shares` 也是它）：`id`：共享的编号（`remote unshare` 的参数）；`kind`：`team`（Team 里的一台设备，带着它的 `member`）| `link`（给 Team 外面的）；`name`：对方那台设备的名字（`link` 的是它自己说的，
  还没人打开时是空的）；`access`：`view` | `control`（`link` 的总是 `view`：App 不管写了什么都当只能看）；`state`：`waiting`（链接还没人打开）| `ok`；`until_epoch`：到什么时候（`waiting` 的是链接什么时候作废，到会话结束的是 null）；
  `watching`：现在正接着这个会话。不认识的 `kind` 当 Team 外面的、只能看。

| 命令 | 做什么 | 方式 |
|---|---|---|
| `cca remote share <会话的 id> <设备的编号…> --for <多久> [--control]` | 共享给 Team 里的这几台（最多 8 台）。`<多久>`：`end`（到会话结束；服务器最多记 7 天）或者 `30m`、`8h`、`1d` 这样的（最长 7 天）。不写 `--control` 是只能看。已经共享给它的换成这次说的（改能不能操作、改时间都这样改）。对方不用做什么：它下一次列会话时就有（「共享给你的」那一组） | 无交互命令；带 `--control` 的第一次运行发 `consent.remote_share`（范围是会话、这几台和 `control`，4.2），App 弹框，同意后带 `CCA_GRANT` 重跑（4.3）；`result` 的 `remote_updated`。几台里有没成的是 `fail`（`message` 说哪台没成、哪几台好了） |
| `cca remote share <会话的 id> --link --for <多久> --json` | 给 Team 外面的人一个链接：10 分钟内有效、只能一台设备打开一次，打开以后能看 `<多久>`（最长 `1d`）。stdout 是下面那一行 JSON | 无交互命令，第一次运行发 `consent.remote_share`（范围是会话和 `link`）；`result` 的 `remote_updated` |
| `cca remote unshare <编号>` | 停止共享，对方正接着的几秒钟内断开。共享的编号（`shares[].id`）停一个；会话的 id 停它的全部；别人共享给这台 Mac 的（9.1 的 `shared.id`）是不再显示它（对方那边也就没有了） | 无交互命令，不用同意；`result` 的 `remote_updated` |

```json
{"version": 1, "kind": "remote_share_link", "session": "3a3a…", "id": "f3f3…", "url": "cca-remote://share?v=1&u=…&p=…&c=…&n=…&t=…",
 "expires_epoch": 1794042400.0, "seconds": 3600}
```

- `url`：给对方的链接（手机上的 cca App 扫码、粘贴都行，电脑上粘贴进 `cca remote join`；格式见 docs/dev/ios.md「二维码里的链接」）；`id`：它在 `shares[]` 里的编号，对方打开以后也不变；`expires_epoch`：到这时候没人打开就作废；`seconds`：打开以后能看多少秒。
  链接里有一次性的配对码，谁先打开就是谁的：这条命令的 stdout 只经内存里的管道读（和 4.10 的 `--show` 一样，不能按 `runsToCompletion` 接到文件），App 只放在内存里、只给复制和画成二维码，
  复制的照密钥那样放（剪贴板标成机密，60 秒后清掉），弹层关掉就没有了。等对方打开的是 cca 另起的进程，App 退出也照等。
- 打开别人给的链接：「输入配对码或共享链接…」（`remote join`，`remote.code` 那一题，9.2）。打开的会话在 9.1 的列表里，`shared.kind` 是 `link`。没加入 Team 的 Mac 也能打开。
- 接入共享来的会话和别的一样是 `cca remote attach`（9.3），只能看的带 `-r`。对方停止共享、到期时接入端说一句、自己退出（68）；对方改了能不能操作、多久的，接入端自己照新的接回去。
- 退出码：没有这个会话、没有这个共享 65，编号对上了好几个 64，别的没成 1（写了给谁的、`--link` 的、`unshare` 都带 `fail` 事件）。
- App 里：这台 Mac 上的会话那一行、接着它的终端上面有「共享…」，点开一个弹层：上面选「Team 里的设备」还是「Team 外面的人」——前一种列出 `members`（能挑几台）、能做什么、多久，后一种只有多久；下面是「正在共享」，一行一个，各有「停止共享」。
  做成了什么、没做成的原因都写在弹层里，弹层不关；会话结束了就不能再共享。弹层开着时 `shares` 跟着最近一次查到的列表换。
- 终端里：`cca remote share`（不带会话：现在共享出去的都列出来；`--json` 是 `{"version": 1, "kind": "remote_shares", "shares": […]}`，一项多一个 `session`）、`cca remote share <会话>`（给人看的那一份）；不带 `--json` 时末尾都写着这台设备自己的核对码。App 不用。

### 9.8 定时任务：`cca schedule`（要 `hello.schedule`）

一个定时任务是：定好的一句话、照哪个会话模板启动（9.4）、在哪个文件夹里做、什么时候、用哪个账号。到点了后台的启动器（9.4 的 `launcher`，同一个后台进程）自己开一个会话去做，没有人看着：
不问信不信任这个文件夹，要人确认的操作停下来等，并通知。做完了记下它最后说的话，没人接着用就自己结束会话。电脑那时在睡，醒来以后补最近的那一次。怎么挑账号、怎么算做完、改动放在哪见 docs/dev/schedule.md。

`cca schedule list --json`（只读：不联网、不查额度、不打开项目里的东西）：

```json
{"version": 1, "kind": "schedule", "running": true,
 "tasks": [
  {"id": "1a2b3c4d", "name": "简化新代码", "preset": "simplify", "prompt": "/simplify {新提交} 这些提交改到的代码。…", "template": "0a1b2c3d", "template_name": "改代码",
   "tool": "claude", "dir": "/Users/me/projects/site", "days": [1, 2, 3, 4, 5], "times": ["03:10"], "weeks": 1, "when": "工作日 03:10",
   "account": null, "account_name": null, "pick": {"account": "工作", "plan": "Max 20x", "why": "本周的额度 10 小时后重置，还剩 45%", "none": null},
   "branch": true, "on": true, "by": null, "next_epoch": 1794078600.0, "retry": null, "problem": null, "problem_text": null}
 ],
 "runs": [
  {"id": "0a1b2c3d4e5f6a7b", "task": "1a2b3c4d", "name": "简化新代码", "state": "done", "live": false, "manual": false,
   "due_epoch": 1793992200.0, "at_epoch": 1793992201.0, "began_epoch": 1793992210.0, "over_epoch": 1793993100.0, "code": null, "text": null,
   "result": "做完了，改了 3 个文件（还没合并）", "prompt": "/simplify 1a2b3c4..5d6e7f8 这些提交改到的代码。…", "tool": "claude",
   "account_key": "工作(alice@example.com)", "account": "工作", "plan": "Max 20x", "why": "本周还剩 90%", "sid": "3a3a…（32 个十六进制字符）", "session": "…",
   "dir": "/Users/me/projects/site/.cca-schedule/…", "repo": "/Users/me/projects/site", "branch": "cca-schedule/…", "onto": "main", "base": "…", "commit": "…",
   "files": 3, "fate": null, "decide": true, "said": "整理了 3 处：…", "more": false, "open": "resume"}
 ],
 "presets": [
  {"id": "simplify", "name": "简化新代码", "about": "把新提交里重复、绕弯的代码理顺，不改行为", "edits": true, "days": [1, 2, 3, 4, 5], "times": ["03:10"], "weeks": 1,
   "when": "工作日 03:10", "prompts": {"claude": "/simplify {新提交} …", "codex": "把 {新提交} …", "agy": "把 {新提交} …"}, "needs": null}
 ]}
```

- `running`：后台的启动器在运行（有开着的任务它却没在运行，到点不会开始：App 说一句，补救是 `cca remote launcher`）。
- `tasks[]`，照加的先后。`id`：任务的编号（8 个十六进制字符，下面的命令都用它）；`preset`：从哪个现成的任务来的（自己写的是 null）；`prompt`：交给会话的话，原样（`{新提交}`、`{上次}` 到时候才换）；
  `template`、`template_name`、`tool`：会话模板和它的工具（模板没有了后两个是 null）；`dir`：在哪个文件夹里做；`days`：星期几（星期一是 1、星期日是 7）、`times`：几点（`HH:MM`，最多 6 个）、`weeks`：几周一轮（1～4），
  `when` 是它们给人看的样子，App 原样显示；`account`、`account_name`：指定的账号的编号和现在的名字，自动挑的都是 null；
  `pick`：自动挑的现在会用哪个（只看记着的额度，到点时旧的会重新查）：`account`、`plan`、`why`，一个能用的都没有时它们是 null、`none` 说为什么；指定了账号的是 null；
  `branch`：在单独的 git 分支里做；`on`：开着；`by`：在哪台手机上建的（这台 Mac 上建的是 null）；`next_epoch`：下一次（关着的是 null）；
  `retry`：到点了没起成、过一会儿再试（`due_epoch` 是哪一次、`at_epoch` 什么时候再试、`code`、`text` 为什么），没有是 null；
  `problem`、`problem_text`：现在跑不了的原因码和说法（`no_template` | `no_line` 模板的参数里已经有一句话了 | `need_dir` | `no_dir` | `bad_dir` 手机上建的、文件夹不在授权目录里了 | `no_swarm` | `no_account`），跑得了是 null。App 原样显示 `problem_text`，不认识的原因码照样。
- `runs[]`，最近的在前，一个任务留最近的几次（改动还没定要不要的一直留着）。`id`：运行的编号（16 个十六进制字符）；`task`、`name`：哪个任务和它那时的名字；`state`：`starting`（在启动）| `working` | `ask`（在等你）|
  `done` | `failed`（没做成）| `skipped`（没开始），认不出的当 `working`；`live`：会话还开着；`manual`：手动跑的；`due_epoch`、`at_epoch`、`began_epoch`、`over_epoch`：该什么时候跑、实际什么时候开始、会话开始做了、结束了（没有的是 null）；
  `result`：做得怎么样，给人看的几个字，App 原样显示；`code`、`text`：没做成、没开始的原因码和说法，在等你的那一句，改动没收好的（没提交成、停在别的分支上，合并以前要先处理好）为什么、还在哪里（都没有是 null）；`prompt`：这一次实际交给它的话；
  `tool`、`account_key`、`account`、`plan`、`why`：用了哪个账号、为什么是它；`sid`：会话的编号（9.1 的 `sessions[].id`）；`session`：会话记录里的编号；
  `dir`、`repo`、`branch`、`onto`、`base`、`commit`：在哪个文件夹里做的，单独的分支里做的另有仓库、分支、开始时仓库在哪个分支上、从哪个提交开始、最后一个提交；`files`：改了几个文件；
  `fate`：改动怎么处理的（`merged` | `dropped` | `gone` 分支没有了，还没处理是 null）；`decide`：改动等你定要不要（这一轮停下了就能定，会话还开着的先结束它；true 时 App 给「合并」「不要了…」）；
  `said`：它最后说的话（最多 400 个字，`more` 是还有没给的，全文在 `schedule log <运行> --json`）；`open`：`attach`（会话还开着：App 照 `sid` 接入）| `resume`（结束了，能续接：`cca schedule open <运行>`）| null。
- `presets[]`：现成的任务，照值不值得排的。`edits`：会改文件（不改的只报告）；`days`、`times`、`weeks`、`when`：什么时候跑合适；`prompts`：交给各种工具的话（没有的那种工具做不了）；`needs`：还要先做什么才用得了（没有是 null）。
- `cca schedule log <运行> --json`：上面 `runs[]` 那样的一个对象（另有 `version`、`kind` 是 `schedule_log`），`said` 是全文。没有这一次了是 `fail`。
- `cca schedule pick <模板>|--tool <工具> [--account <账号>] --json`：现在会用哪个账号（太旧的额度先重新查）：
  `{"version": 1, "kind": "schedule_pick", "tool": "claude", "accounts": [{"account", "key", "id", "plan", "usable", "code", "why", "five_hour_left", "weekly_left", "weekly_resets_epoch", "subscription_ends_epoch", "age_seconds", "sessions"}], "none": null}`。
  `accounts` 照会用的先后（用不了的在后面）；`usable` 是 false 时 `code`（`basic` 基础套餐 | `plan` 认不出套餐 | `api` | `login` 没登录、登录失效了 | `no_usage` | `quota` | `limit` | `exit` 出口现在用不了 | `dropped`）和 `why` 说为什么不用；
  `none`：一个能用的都没有时说为什么，有是 null。带 `--account` 的只有那一个（不看套餐）。

| 命令 | 做什么 | 方式 |
|---|---|---|
| `cca schedule add [--preset <现成的>] [--name <名字>] [--prompt <话>] (--template <模板的编号> \| --tool <工具>) [--dir <文件夹>] [--days <1,3,5>] [--weeks <1～4>] [--at <03:10,12:00>] [--account <账号>\|auto] [--branch on\|off]` | 加一个。`--preset`：没写的名字、话、时间照现成的；没有它时要写 `--name`、`--prompt`、`--at`。`--tool`：照这个工具自己的设置启动（没有这样的会话模板时顺手建一个）。`--dir`：模板没写文件夹的要给，写了的不能给。`--account`：账号的键、别名、邮箱，不给是自动挑。`--branch`：不给时文件夹在 git 仓库里就在单独的分支里做；写 `on` 而不在 git 仓库里、这件现成的任务要改的文件被 git 忽略了（改了带不回来）是 `fail` | 无交互命令；`result` 的 `schedule_updated`。没加成是 `fail`（`error`，`message` 说清楚），App 留着弹层 |
| `cca schedule edit <任务> …` | 改一个：同样的选项，只写要改的（没有 `--preset`、`--tool`）。换了工具的模板时原来指定的账号改成自动挑 | 同上 |
| `cca schedule on\|off <任务>` | 打开、关掉。打开的从现在算起，关着时该跑的不补 | 无交互命令；`result` 的 `schedule_updated` |
| `cca schedule run <任务>` | 现在就跑一次（关着的也行）。起了就回来（这一次已经记在 `runs[]` 里），做到哪看它 | 同上；跑不了的（模板、文件夹、账号没有了：任务的 `problem`）是 `fail`。上一次还在做的照样是 `result`：这一次记成没开始（`runs[]` 里 `skipped`、`busy`）。还有几次改动没定也照跑 |
| `cca schedule rm <任务>` | 删掉任务和它的记录；还没合并的分支留在仓库里（`message` 接着说在哪，还有没删掉的文件夹）。这一轮停下了、没人开着的会话先结束；正在跑的、有人开着它的会话的不能删（`fail`） | 无交互命令，App 先自己问一句；`result` 的 `schedule_updated` |
| `cca schedule merge <运行>` | 把它的改动合进仓库现在的分支（只在这台 Mac 上，不推送）。仓库换到了别的分支、你没提交的改动里有它也改了的文件、有冲突、它的改动还没收好的是 `fail`（`message` 说清楚），什么都没动 | 无交互命令；`result` 的 `schedule_updated` |
| `cca schedule drop <运行>` | 不要它的改动：分支删掉 | 无交互命令，先 `consent.schedule_drop`（4.2，默认 no）；`result` 的 `schedule_updated` |

- 会话结束以后又续接、改了文件的：续接的会话结束时收进同一个分支（`files`、`commit` 跟着变），已经合并过、不要过的也重新 `decide`。
- 定时任务的会话在「远程会话」的列表里和别的会话一样（9.1）；在它里面不能加、改、开关、删、起定时任务，也不能合并、删改动，加、改、删会话模板（都是 `fail`）。
- 手机上的「定时任务」经远程管理让这台 Mac 做同样的事（9.2 的 `remote_manage`）；文件夹只能选授权目录里的（9.4）。
