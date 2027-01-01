# CLAUDE.md

`cca` 按 GitHub Releases 分发，是单个签名文件：bash 3.2 主体 + 路由器端的 busybox ash（`router_sh`）和 ruby（`router_rb`），最后接着四种机器的辅助程序（`cca-core`，Rust，源码在 `cli/`；bash 里的 `py 子命令 …` 就是运行它，名字沿用内嵌 Python 时的，在 `cli/src` 里按名字找）。新功能的 bash 部分写进 `cca`，辅助程序的部分写进 `cli/src`。管三种工具的账号：Claude Code（`cca …`）、Codex（`cca codex …`）、Antigravity（`cca agy …`）。模型名和程序名是两回事：说账号、额度、套餐写模型名 Claude、ChatGPT、Gemini（`Tool.label`），说终端里的程序（会话、通知、状态栏、设置、安装和更新）写程序名 Claude Code、Codex、Antigravity（`Tool.product`），见 docs/dev/accounts.md「叫法」。

这一份每次会话整份加载，只放每次都要守的、要一起改的和索引。别的分三层：`tests/`、`macos/`、`cli/`、`ios/` 的 CLAUDE.md 和 `.claude/rules/*.md`（看 `paths`）在 Read 对应文件时加载，`cat`/`rg` 不算（先读）；`docs/dev/` 索引在「细节在哪」，改行为顺手改它。各层有大小上限（`tests/claude_md_size.sh`），局部细节别往这加。

## 命令
- `bash -n cca && bash -n install.sh` — 快速语法检查
- 项目的 hook（`.claude/settings.json`）：改完文件跑 `.claude/hooks/quick-lint.sh`（`bash -n`、`cca-test lint`、`rustfmt --check`、CLAUDE.md 的大小）；会话开始时 `tree-status.sh` 说出未提交的改动、在跑的回归和发布、同一份检出里别的会话
- `cd cli && cargo build --release --locked` — 编辅助程序（仓库里的 `cca` 用 `cli/target/release/cca-core`，改了 `cli/src` 要重编）；`cargo test --locked`、`cargo fmt`、`cargo clippy --workspace --all-targets -- -D warnings`（Linux 那一半用 `tests/box.sh cargo`）。见 docs/dev/rust.md
- `bash tests/regress.sh` — 全流程回归，约 9 分钟；只在 macOS 上跑，全用假的，不联网、不碰真实 `~/.cca`；小改动跑 `--changed` 就够。`bash tests/linux.sh [--docker [镜像…]]` — Linux 上的测试，要联网。都见 tests/CLAUDE.md
- `bash macos/build.sh`、`bash macos/test.sh` — 编界面 App、跑契约测试（只要命令行工具，见 macos/CLAUDE.md）；`bash ios/test.sh [--build]`、`bash ios/testflight.sh [--upload]` — 编 iOS App、截图，传 TestFlight（要 Xcode，见 docs/dev/ios.md）
- `bash android/box.sh test` — Android App：在测试机的 Docker 里编、跑单元测试、在模拟器里截图（测试机的地址放 `.env`，见 docs/dev/android.md）；`bash android/box.sh e2e` — 协议核心、测试用的手机和真的服务器、真的 cca 端到端
- `./release.sh "更新说明"` — 发布，约 35 分钟，放到后台跑（见「发布」）

## 发布
- 照着做：维护者输入 `/release`（`.claude/skills/release/SKILL.md`，Claude 不自己调用）；release.sh 的步骤、测试版的「先发后验」、自动更新见 docs/dev/release.md
- 正式版必须 release.sh 全流程、回归过了才发；发布前改大 `cca` 的 `VERSION`，在 `macos/Sources/CcaKit/Model/WhatsNew.swift` 最前面写好这一版的更新说明（没有就不发），提交后工作区要干净
- `X.Y.Z-beta.N` 是测试版（pre-release，自动更新和一键安装都不装）；「先发后验」只给测试版、只在维护者要求时用
- 改动要发版才会到已安装的机器（包括维护者的 Mac）；`cca` 旁边有 `.git` 时是开发模式，不自动更新

## 每次都要守的

### bash 和辅助程序
- 非 ASCII 字符前的变量一律写 `${VAR}`（bash 3.2 在 UTF-8 下把多字节字符的首字节吞进变量名；回归 lint 查，见 `tests/lint_dollar.sh`；C locale 下看不出来，测这类脚本带 `LANG=en_US.UTF-8`）
- 交互输入从 fd 3 读（终端或 `CCA_TTY` 答案文件），提示写 stderr，stdout 只输出数据（很多函数靠 `$(...)` 取返回值）
- bash 3.2：`read -t` 超时的退出码是 1、和读到头一样，看等了多久分开（`gui_answer_wait`）；`$(…)` 里解析不了 `case` 的右括号（放进函数）；函数调用前的赋值只在这次调用里有效（`FAIL_CODE=代码 die …`）
- 每次 `py` 都是一个新进程（约 4 毫秒，一条命令起十几二十次）：辅助程序启动的路上不加东西（cli/CLAUDE.md）；bash 里同一条命令反复要的记下来（`load_router`），一起要的合成一个子命令（`sync-state`）。`stat` 在 macOS 上是 `-f`、GNU / busybox 上是 `-c`（GNU 的 `-f` 是文件系统的信息）
- 辅助程序怎么找到（`helper_find`、`HELPER_SUMS`、只有仓库里的 `cca` 认 `CCA_HELPER`）见 docs/dev/rust.md；`cca` 的最后一行是 `exit`，后面别加东西
- bash ↔ 辅助程序的约定（子命令的参数、stdout 的格式、退出码）两边一起改；辅助程序的依赖是白名单，加新的先问维护者
- 替换已安装的脚本只能用 `mv`（bash 边读边执行，原地覆盖会读到半截）；联网下载一律用 `retry3`
- Linux 上别用 `cmp`、`diff`（最小安装没有 diffutils，`! cmp` 恒为真），比文件用 `sha256_of`；只在 macOS 上能做的命令开头 `mac_only`（docs/dev/linux.md）
- 不靠 python3：要算的写进 `cli/src`，测试用的写进 `tests/`（Rust 的 `kit`、`cca-test`、`suite`）或者 sh；回归守着（`cca-test lint nopython`）

### 安全和隔离
- 密钥绝不进任何进程的命令行和环境变量（docs/dev/secrets.md）
- `child_env` 一律不带继承来的 `ANTHROPIC_*`、`CLAUDE_CODE_OAUTH_TOKEN`、云厂商 / 网关的开关（`INHERITED_RE`：shell 里的 `ANTHROPIC_BASE_URL` 会把官方账号的登录 token 发到别的地址），Codex、agy 各有名单（docs/dev/isolation.md）
- 历史、记忆、配置和跨账号续接是硬性要求：共享的由 `CLAUDE_SHARED` / `CODEX_SHARED` / `AGY_SHARED` 明确列出，未知的新状态默认独立，不用隔离这些数据来做设备隔离；`prepare_device`（账号目录的 `device.json`）必须在 `Lock` 内调用，重新登录、改别名不重置
- 切节点（路由器、本机内核）必须 GET 回读核实，失败不能以端口开放放行；探针、控制接口用的 curl 第一个参数是 `-q`，走代理时 `--noproxy ''`，直连时 `--noproxy '*'`
- 泄露检测、隔离检查失败或没有结果不能当没问题；Chrome 没装、旧版 Codex 不支持独立登录时停下，不退回默认浏览器
- Claude App 多开只认 `--user-data-dir`，同一个资料目录绝不开两份
- `~/.cca` 里新加凭证类的文件：补进 `CCA_DIR_PRIVATE`（cca 启动的三种工具照它挡住读写），`cca restore` 的备份也别打包它（bsdtar 的 `--exclude` 不锚定开头，写具体文件名）
- 仓库是公开的：代码和测试里不放真实节点名、路由器 IP、邮箱；测试用 `US-A`…`US-D`、`HK-A`、`192.0.2.10`、`example.com`

### 路由器
- 会让 OpenClash 重载的操作先征得同意（路由器端返回 3 → `allow_reload`），cron 永远不重载（局域网新连接会断约 20 秒）
- 改了 `router_sh` / `router_rb` 会变同步摘要，已安装的机器下次启动自动重新部署；只有官方账号的账号表，`router_accounts` 的输出要和以前逐字节一样（不然所有机器升级后都要重新部署）
- 路由器端只用 busybox 一定有的命令（OpenWrt 默认的没有 `cksum`）。见 docs/dev/router.md

### 账号表和工具
- 账号身份按邮箱（`acct_id`）；账号表的键是 `别名(邮箱)`，改别名不影响登录目录和端口
- 账号表的值是字符串（官方账号的节点）或对象（第三方 API 账号）：读值用 `is_api` / `node_of`；端口用 `routed(c, t, tool)`、跨工具用 `pool(c)`；端口、上次使用经 `T.state(c)`，不直接碰 `c['ports']`
- 依赖账号先后的逻辑（端口池、路由器的摘要、启动器和头像的颜色）用 `base_order`，不直接遍历账号表（不然调一次顺序就要同步路由器、换颜色）
- 工具差异集中在辅助程序的 `Tool`（`cli/src/core/tool.rs`，当前的是 `t()`）和 bash 的 `TOOL`（`tool xxx` 调成对的 `claude_xxx` / `codex_xxx`）；`TOOLS` 的顺序 claude、codex、agy 不能变（端口池按它分）。见 docs/dev/accounts.md
- 三种工具一样的地位：Claude 有的功能，Codex、agy 能做的都要做，一起做、一起测，列工具的文案三种都列；做不了的用开关和 `unsupported` 说清楚，记进 docs/dev/parity.md（补上一项就改它）

### 几端一起做
- 一个功能有四端：命令行（macOS、Linux）、Mac App、iPhone App、Android App（两个手机 App 的数据是配对的电脑放上来的，操作经远程管理在电脑那头运行 cca）。新功能、改了的行为同一次四端都做好、一起测，不往以后放；手机上的操作怎么加见 ios/CLAUDE.md，Android 照 iPhone 做（android/CLAUDE.md）；真做不了的（要电脑上的浏览器、终端、钥匙串）写进 docs/dev/ios.md「做不了、不做的」并说清楚为什么，只是 Android 做不了的写进 docs/dev/android.md「和 iPhone 的对照」

### 界面 App 的接口
- App 只经 `macos/PROTOCOL.md` 和 cca 打交道。改了 `_gui hello|state|live`、`--json` 输出、`health.json`、事件，同时改 PROTOCOL.md、Swift 模型（`macos/Sources/CcaKit/Protocol`）和 regress 的 10g；只能加字段，删改要升 `GUI_API`
- `cca _gui state|live` 在 `CCA_RO=1` 下跑：只在内存里对账，不写文件、不往 stderr 说（辅助程序里新加的对账也守这条）
- 要用户同意的一律用 `consent[_choose] 项 范围 …`（带范围、原样匹配、不保存）；问题只经提问的基元（`ask`、`confirm`、`ask_secret`、`ask_fields`、`pick_node`……），别处不读 fd 3；有 `q=` 的题号写进 PROTOCOL 4.6 的映射表。事件、`fail_warn` / `FAIL_CODE`、提问会话见 docs/dev/gui-contract.md

## 要一起改的
- `INHERITED_RE`（bash）↔ `CRED_ENV`（`cli/src/core/base.rs`）：同一份名单；Claude Code 新增 provider 开关时补上（`strings` 二进制里找 `CLAUDE_CODE_USE_`），`CRED_ENV` 加了名字看 `SETTINGS_KINDS` 要不要补
- `CODEX_INHERITED_RE` ↔ `codex_settings_problems`（Codex 新增会改地址、换凭证的设置或环境变量时）
- 让 agy 把登录存成文件的环境变量：bash 的 `agy_env` ↔ `AGY_FILE_ENV`（`cli/src/core/tool.rs`）↔ `login/agy.rs` 的 `AGY_FILE_TOKENS`；探测的做法变了要换缓存的文件名 `PROBE_FILE`（旧版 cca 还读原来那一份）
- `install.sh` 下载前查的 ↔ `cca install` 的 `need_deps`；两份 `pkg_hint`
- 版本的先后：bash 的 `ver_gt` ↔ 辅助程序的 `ver_key` ↔ Swift 的 `AppVersion` ↔ Android 的 `AppVersion.kt`
- `CORE_VERSION` 和四个 `CORE_SHA256_*` 一起换（macOS 的两行后面别加注释：mkver 的 sed 按整行换）
- `RELEASE_KEY`：`cca` ↔ `install.sh` ↔ `~/.ssh/cca_release_ed25519.pub`
- 辅助程序的四个目标：`helper_find` ↔ `cca-core pack` 的 `TARGETS`（`cli/src/cmd/pack.rs`）↔ `release.sh` 的 `TARGETS` ↔ `install.sh` 查的机器种类；`HELPER_SUMS=""` 那一行由 `cca-core pack` 填；接在后面的那几段的格式 ↔ `helper_unpack` ↔ `cli/src/cmd/hub/payload.rs`（它的 `LINUX` 要在 `TARGETS` 里）
- bash 里 `py 子命令` 的参数和输出 ↔ `cli/src/cmd/` 里那个子命令（`CMDS` 表）
- App 的接口：PROTOCOL.md ↔ Swift 模型 ↔ regress 的 10g；`router_sh` 的 `status` 输出 ↔ `cmd_gui_live` 的 `GUI_SLOT_RE`
- `VERSION` ↔ `WhatsNew.swift` 最前面的 `ReleaseNote`（`macos/test.sh` 查用词和先后）
- `README.md` ↔ `README.en.md`：同样的小节、内容；`docs/images/` 的截图用 App 调试版的截图模式截，界面改了要重截
- 各块的成对修改在 `.claude/rules/`；只改 `cca` 里 bash 那一侧的这些函数时，自己先读那一份。这几块新的成对修改也写进去：
  - `team*.md` — Team（服务器、部署、证书助手、线上格式、节点、入口、界面里的 Team）：`cmd_team`、`team_deploy`、`hub_deploy_*`
  - `remote.md` — 远程会话（中转、网页端、iOS 的 App、SwiftTerm、配对）：`remote_*`、`run_account` 的 `HOSTCMD`
  - `launch.md`、`launch-dirs.md` — 远程启动、远程管理：`remote_template`、`remote_allow_launch`、`launcher_*`、`remote_prepare` 的 `CCA_REMOTE_HOSTED`
  - `phone-accounts.md`、`usage-sync.md` — 手机上账号、用量、折合金额那几页，额度的通知、同步
  - `notify.md` — Codex、agy 的「做完了 / 在等你」，在这台 Mac 上弹的：`_remote-hook`、`_agy-statusline`、`run_account` 的 `LAUNCH_ARGS`
  - `cost*.md` — 折合金额、状态栏里的本次金额：`cmd_cost`、`cost_hook`、`cost_line`、`_session-start`、`_claude-status`、`py agy-session-end`、`py session-end-line`
  - `login*.md` — 登录密码自动填、在 iPhone 上登录：`cmd_login_page`、`team_password`、`ios_*`、`team_ios`
  - `rename-paste.md`（别名、贴图片）、`screen-lan.md`（普通屏幕、局域网直连）、`end-session.md`（结束会话）、`resume.md`（续接：`cmd_resume`）、`share*.md`（会话共享：`remote_share`）— `cmd_remote` 的 `rename)`、`inline)`、`lan)`、`end)`，`ACC_INLINE`
  - `fingerprint.md` — 模型检测（查「降智」）：`cmd_fingerprint`、`fp_data`、`fp_one`
  - `overview.md` — 总览里上次模型检测的结论：`cmd_list`、`menu` 的 `py rows`
  - `swarm.md` — 多账号协作：`cmd_swarm`、`run_account` 的 `SWARM_ID`
  - `session-limits.md` — 会话限制：`cmd_session_limits`
  - `schedule.md` — 定时任务：`cmd_schedule`
  - `risk.md`、`cemetery.md`、`safeguard.md` — 账号风控：`cmd_risk`、`risk_preflight`、`_risk-sync`
  - `review*.md` — 并行评审、mod、三种工具互评：`cmd_reviewer`、`review_*`、`cca_args`
  - `browser.md`、`browser-{plans,account,sync}.md`（套餐；机型、内核；同步）、`exit-match.md`（`exit_match`）— 账号浏览器：`browser_*`、`kernel_hook`、`team_{activate,upgrade,buy,pay,browser}*`
  - `relay.md` — 代理中转、参考节点：`cmd_relay`、`relay_*`、`team_relay`、`fill_plan`、`VIRTUAL_IFACE_RE`

## 细节在哪
`docs/dev/` 下（各块怎么测也在里面）：
- `rust.md` — 辅助程序：cca 怎么找到它、编和测、规矩、依赖
- `gui-contract.md` — 给 App 的接口：`_gui hello|state|live`、事件、`consent`、提问会话和题号、`CCA_RO`
- `onboarding.md` — 配置向导（`cca _onboard`）、路由器和账号表的表单
- `accounts.md` — 账号表的值、`base_order`、三种工具的差异（`Tool`、`cxa` / `aga`、CODEX_HOME、Codex 的 app-server）、`cca resume`
- `parity.md` — 三种工具的功能对照：差在哪、还没补的、做不了的
- `isolation.md` — 设备标识、共享的历史 / 记忆 / 配置、`child_env`、共享设置（`cca settings`）、隔离检查、打开前比对
- `browser.md` — 账号浏览器：安装引导、套餐和在线付款、配置的同步、备份、导出导入
- `secrets.md` — 钥匙串和密钥文件、第三方 API 的 key、备查的 key
- `usage.md` — 查用量、额度和它的同步、周结算提醒、重置额度、登录失效、套餐档位、命令行会话登记
- `cost.md` — 折合金额：统计和同步、状态栏的本次金额、会话用量、实际模型
- `fingerprint.md` — 模型检测：打分、交互会话里出题、结论
- `risk.md` — 账号风控、SafeGuard、关联图谱、启动前的拦截、Claude 墓碑
- `schedule.md` — 定时任务（`cca schedule`）：挑账号、单独的分支、现成的任务
- `presence.md` — 设备统计、共享记下的 API key
- `team.md` — Team：命令、邀请、节点、服务器和部署、本机的状态、迁移、登录密码、阶段表
- `ios-login.md` — 在 iPhone 上登录（Swipt）、实时画面
- `fill.md` — 参考节点：Team 的配置带的节点写进路由器
- `router.md` — 路由器端：OpenClash / ShellCrash、几台设备共用、节点改名
- `local-proxy.md` — 内置代理：mihomo 内核、拷节点、`cca node`、本机 UDP 走节点；代理中转在 `relay.md`
- `network.md` — 在家在外、出口检测、DNS / WebRTC 泄露检测
- `linux.md` — Linux 上安装、服务器上登录、不用路由器，`tests/linux.sh` 测什么
- `clients.md` — 辅助安装 claude / codex / agy、客户端统一更新
- `release.md` — release.sh 的步骤、先发后验、自动更新、`update_after`、检查更新、`cca gui`
- `mail.md` — 邮箱助手（`cca mail`）
- `remote.md` — 远程会话：宿主、配对、中转、加密、会话共享、网页端、手机上的账号、Codex / agy 的通知、证书助手
- `launch.md` — 远程启动（`cca remote launch` / `template`）、后台的启动器、无头的宿主、远程管理
- `swarm.md` — 多账号协作（`cca swarm`）：领队和队员、MCP 工具、实测
- `review.md` — 并行评审（`cca reviewer`）：mod 和接收进程、评审的 Codex / agy
- `ios.md` — iOS App：阶段表、和 Mac 的对照、二维码里的链接、`ccaguest`、TestFlight
- `android.md` — Android App：阶段表、和 iPhone 的对照、测试机上的环境和版本（`android/box.sh`）、结构、版本号
- `push.md` — 推送（APNs）：宿主封给手机、Team 的服务器转、推送网关 `cca-core team-push`、部署
- `desktop.md` — 程序坞整理、三个桌面 App 多开、启动器图标
- `uninstall.md` — 卸载（`cca uninstall` / `cca restore`）：先后、要清掉的、不删的、测试的坑
