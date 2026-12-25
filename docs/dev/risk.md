# 账号风控、多账号关联图谱与 30 天封号防连坐

本地嵌入式三层账号风控评分引擎、按工具分域的多账号关联图谱（Noisy-OR + 并查集高危簇）、启动前分级交互拦截与 30 天封号墓碑一阶污染传导（`cli/src/cmd/risk/`，零外部依赖、零远程模型推理、`CCA_RO=1` 只读安全）。三种工具（Claude Code / Codex / Antigravity）与四端（命令行、Mac App、iPhone App、Android App）一次对齐，Team 多设备经同步服务器端到端加密汇总活跃时间线与封号墓碑。

## 范围与分域隔离
- **默认只查 Claude**（维护者 2026-12-25 定的；4.1.19、4.1.20 三种工具都查，几个账号在同一个节点上时每次启动都问）：哪种工具查是三个开关（`settings.rs` 的 `WATCH`，`cca risk set claude|codex|agy on|off`，四端都能改），ChatGPT、Gemini 默认关。关着的工具（`RiskSettings::watches` 是假）：
  - 不打分、不标、不压「建议先用」，不认疑似封禁；启动前不问别的设备、不拦、不提示（`risk-view-fetch` 直接退出）；
  - 只留确认过封禁以后的保护：账号自身在墓碑保护中、命中烧毁出口的照样硬阻断，`_gui state` 里只有这几个账号有 `risk`（`model.rs` 的 `watched_report`，只剩 `confirmed_banned`、`burned_exit` 两种因子），一座墓碑都没有时什么都不算；
  - 轨迹照记、照样经 Team 同步：打开以后马上有得算，确认封禁时墓碑也写得全；
  - 点名看（`cca codex risk`、`--all`、`--json`）照样现算一份完整的，说一句平时没开。
- **仅评估官方账号**：第三方 API 账号（`is_api`）不计入单号风险、不建关联边、不受启动前风控拦截，也不参与封号防连坐。
- **严格按工具分域**：关联图谱与封号墓碑按 `claude`、`codex`、`agy` 独立分域；跨工具工作流（如 `cca reviewer` 用 ChatGPT 评 Claude Code 会话）绝不产生跨工具关联边。
- **高信噪比展示**：总览卡片、手机桌面小组件、`cca ls` 与选号菜单仅在账号处于**高风险（≥ 70 分）、已封号、疑似封号或落入 ≥ 70% 高危关联簇**时才展示短标签（低、中风险账号在 `cca ls` 输出逐字节不变）；高危状态同时压掉 `use_first`「建议先用」推荐。会话内状态栏保持原样，不弹后台风控推送。

## 叫法
给用户看的（四端的界面、命令行的输出、README）写右边的，左边的只在代码、测试和 docs/dev 里用（维护者 2026-12-25 要的：「表述更加简洁易懂，符合中文互联网表达习惯，对于不好翻译的英文专业术语可以保留原语言」）。

| 代码、这份文档里 | 给用户看的 |
| --- | --- |
| 风控评估、策略 | 账号风控、账号风控设置 |
| 封禁、疑似封禁 | 已封号、疑似封号 |
| 封号墓碑、立碑、解除墓碑 | 封号记录、标记为已封号、撤销封号标记（疑似的是「误报」） |
| 烧毁出口 | 已封号的账号用过的出口 |
| 死号仓库隔离期（`quarantine`） | 被封账号的项目隔离期 |
| 出口撞车 | 两个账号共用一个出口 |
| 跨国跳变（`travel`） | 短时间内出口换了国家、出口换国家间隔 |
| 同仓切号接力、冷却窗口（`cooldown`） | 这个项目刚换过账号、同一项目换账号间隔 |
| 跨号会话污染、脱敏副本 | 要继续的是另一个账号的对话、复制一份再继续 |
| 高危关联簇、关联边 | 关联度过高的账号、账号之间的关联 |
| 一阶污染传导 | 和已封号的「X」关联较深 |
| 连坐 | 牵连、一起被封 |
| 仓库切号豁免 | 不再提醒的项目 |
| 启动前拦截（`intercept`） | 启动前检查风险（`0` 的那几项是「不检查」，不是「不限」） |

- 说账号写「Claude 账号」，不写「同工具账号」「官方账号」（要和第三方 API 账号分开时除外）；仓库写「项目」，没有名字的写「项目 #编号」；分数写「高风险 · 85 分」，已封号、疑似封号的不带分数。
- IP、DNS、WebRTC、MCP、API key、Team、fork、CCA-Chromium 用原文。
- 总览、`cca ls` 里的短标签（`overview_glance_for`）前面没有别的字，自己就要说得清楚：「已封号」「疑似封号」「封号风险高（85 分）」「账号关联度高（75%）」。
- 启动前问的那一句：标题说出了什么事，正文说是哪个账号、哪个出口、为什么要紧，最后一句说建议怎么做；按钮写点了会怎样（「这次照样启动」「照样启动，这个项目以后不再问」「复制一份再继续」）。
- 建议（评分每一条的 `advice`、启动前问的 `RK_HOW`）是一句不带命令的话：App、手机照着显示，那里有按钮，手机上也没有终端。命令只在终端里跟在后面的括号里：`cca risk` 的是 `model.rs` 的 `factor_cmd`，启动前的看 `PreflightInput.cmds`（App 起的设了 `CCA_EVENTS`，和远程启动一样不带）。
- iPhone 和 Android 的说法一字不差，Mac 的意思一样；演示数据照 cca 说的写。

## 本地存储与脱敏
- 状态目录 `~/.cca/risk/`（目录 `0700`，文件 `0600`）：
  - `salt`：本机随机 32 位十六进制盐（16 字节）；
  - `local.json`（配 `risk.lock`）：本机近 14 天出口轨迹 `exits`、会话活跃记录 `runs`、结构化疑似封禁标记 `suspects`、30 天封号墓碑 `tombstones` 与同仓库切号豁免 `muted_repos`；
  - `sync.json`（配 `sync.lock`）与 `team.<tid>.remote.json`：各 Team 同步游标及从其他成员设备解开的近 14 天轨迹与墓碑缓存。
- **全摘要存储**：原始公网出口 IP、`/24`（IPv6 `/48`）网段、账号邮箱、Git 仓库远程 URL 或本地路径均不落盘，一律经 `HMAC-SHA256(盐, 域标签 + 值)` 截前 16 位十六进制（本机用 `local_salt`，Team 同步另存一份用 Team `salt` 算的 `*_th`）。
- **凭证级隔离**：`"risk/**"` 列入 `CCA_DIR_PRIVATE`（cca 启动的三种工具均挡住读写），`cca restore` 打包备份时排除 `risk/{salt,local.json,sync.json,team.*.remote.json}`。
- **`CCA_RO=1` 只读守则**：`cca _gui state` 评估风控时绝不创建目录、不写盐或状态文件、不发网络请求。
- **状态不碰项目目录**：不再问的仓库只存了摘要，界面上的目录名由 `digest.rs` 的 `repo_labels` 在内存里找（`cwd`、主目录、各份 `.claude.json` 的 `projects`）：一个这样的仓库都没有时哪个目录都不看；有的时候绕开 macOS 上一打开就弹「想访问…」的地方（`asks_first`：桌面、文稿、下载、`~/Library`、`/Volumes`），那里的仓库显示编号。`_gui state` 和传给手机的状态都走这里，对话框没人点就一直等着（4.1.19 每次把所有项目的 `.git/config` 读一遍，就这样卡住）。测试：`tests/risk.rs` 的 `state_keeps_out_of_guarded_folders`（`.git/config` 摆成没人写的管道）。

## 三层评分与关联图谱
1. **单账号风险分（0–100）**：
   - `0–29` 低风险，`30–69` 中风险，`70–100` 高风险；
   - 三层因子：
     - **网络与时空层**：出口地区受限 / 纯净度偏低 / DNS 或 WebRTC 泄露、时区语言不匹配、24 小时内多出口 IP / 跨国跳变（含跨 Team 设备 60 分钟内不可能旅行）、同工具出口撞车；
     - **行为与会话层**：跨设备同时活跃在线、同仓库短时切号接力、高频并发会话、跨号会话记录污染；
     - **官方反馈与防连坐层**：最近模型检测疑似降智、结构化疑似封禁报错（保底 ≥ 85 分）、已标定封号墓碑（固定 100 分）、同工具封号邻居的一阶污染传导加分（`+round(40 × P_link × 时间衰减)`）；
   - 存在当前生效硬冲突（烧毁出口、出口撞车、跨设备同时在线等）时风险分保底 ≥ 75。
2. **同工具两两关联度（0–100%）与高危簇**：
   - 对同工具每对官方账号的独立关联证据（共用节点 / 实测出口 IP / 同 `/24` 网段、未开 CCA-Chromium 独立浏览器指纹、同仓库高频交替、共享本地自定义 MCP / 技能 / 钩子配置、跨号续接历史）按 Noisy-OR 合成：`P = 1 - ∏(1 - p_k)`；
   - `P ≥ 70%` 的边经并查集聚合成「高危多账号关联簇」，提示分配独立静态出口并启用 CCA-Chromium 指纹隔离。

## 30 天封号墓碑与一阶污染传导
- **自动疑似捕获（仅限结构化错误）**：会话退出或查用量失败时，`ban.rs` 只检查结构化错误事件与鉴权错误字段（如 `OAuthAccountOnHoldError`、`account_suspended`、`account_deactivated`、`ACCOUNT_DISABLED`），**绝不扫描用户的提示词或模型的普通对话正文**；命中后记为 `suspect`（疑似封禁），提示用户核实。
- **手动确认与撤销**：
  - `cca [codex|agy] risk banned <账号>`（或界面上的「标记为已封号…」「确认被封…」）立下 30 天脱敏封号墓碑：只记工具、账号摘要、脱敏提示名、曾用节点与出口 IP 摘要、近期活跃仓库摘要、封号时刻的关联边快照及时间戳；即使随后 `cca rm` 删除死号，墓碑仍在本地与 Team 密文槽保留满 30 天；
  - `cca [codex|agy] risk unban <账号|记录编号>`（或界面上的「撤销封号标记」「误报」）可随时解除封号墓碑或清除疑似标记（Team 侧按 `max(banned_at, unbanned_at)` LWW 合并）。

## Team 端到端加密双通道同步
服务器全程没有 Team `salt`，解不开任何明文：
1. **实时在线信标（Channel 1）**：`presence_scan` 在 `/v1/report` 的 `units[aid].beacon` 附带 256 字节空格补齐密文（标签 `cca-risk-beacon-v1`，认证含 `aid` 与设备指纹 `fp`），内含当前出口国家、时区、节点与 `ip_th` / `net_th` / `repo_th`；`/v1/view` 原样带回，供启动前秒级判断跨设备同时活跃与跨国跳变。
2. **14 天轨迹与 30 天墓碑（Channel 2）**：复用 `/v1/ledger`（无需新增服务端路由），标签 `cca-risk-v1`（zlib 压缩 + 4 字节大端长度 + 1024 字节零填充）：
   - 每账号槽位：`presence_aid(salt, "cca-risk-v1:<tool>", email)`，同步该设备近 14 天的出口与仓库活跃轨迹；
   - Team 共享墓碑槽位：`presence_aid(salt, "cca-risk-tomb-v1", "")`，同步 30 天封号墓碑与撤销记录。

## 启动前 6 级交互拦截
下面的 1～5 级只查开着检测的工具（默认只有 Claude），0 级三种工具都查。
覆盖 `cca [codex|agy] @账号`、`cca app`、`cca web`、`cca login` / `login-page` / `mail open`、`cca swarm`（领队启动时查一次，队员带 `CCA_SWARM_WORKER` 不重复软问）以及 `cca remote launch`（启动器在起无头会话前同步检查，命中可放行冲突回 `risk_confirm` 让手机弹窗选择后带 `g` 重发，命中硬阻断回 `risk_blocked`）；后台无头辅助进程（并行评审 `CCA_REVIEWER`、iPhone 登录辅助 `CCA_IOS_HELPER`，同 `CCA_SWARM_WORKER`）无交互终端，跳过软询问但保留硬阻断。`cca usage`、`cca fingerprint` 与后台同步豁免。Team 账号启动前 `py risk-view-fetch` 与 `coffee_check` 并行执行（上限 3 秒）。

按优先级从高到低：
0. **硬阻断（不提供 `once` 强行放行，关了软拦截 `intercept=off` 也始终生效）**：
   - `risk_account_banned`：账号自身处于 30 天封号墓碑保护中；
   - `risk_burned_exit`：当前节点或出口 IP 命中 30 天内同工具死号墓碑的烧毁出口。
1. **同工具出口撞车（`risk_exit_collision`）**：与同工具另一官方账号同节点或同公网出口 IP → `once` / 不启动（默认）。
2. **跨设备冲突（Team 账号）**：
   - 另一台 Team 设备处于 `in_use`（< 10 分钟活跃）→ `risk_cross_device`（`once` / 不启动）；仅 `idle`（> 10 分钟）或服务器不可达时不阻断，只打一行提示；
   - `travel` 分钟内（默认 60 分钟）跨国出口跳变 → `risk_impossible_travel`（`once` / 不启动）。
3. **死号活跃仓库替身隔离期（`risk_dead_repo`，CLI / `swarm`，默认 48 小时）**：进入同工具刚封号账号近期活跃过的 Git 仓库 → `once` 放行时自动剥离全部 `--resume` / `--continue` / `resume` 续接参数，强制新开空白会话防 Ban Evasion 连坐。
4. **同仓库短时跨号接力（`risk_repo_handoff`，CLI / `swarm`，默认 5 分钟）**：同工具另一官方账号正在或刚在该仓库结束 → `once` / `mute`（「照样启动，这个项目以后不再问」，`cca risk unmute` 恢复）/ 不启动。
5. **跨号会话记录污染（`risk_session_pollution`，CLI）**：
   - Claude Code：目标会话属于他号或混有多个 `accountUuid` → `sanitize`（经 `resume.rs` 派生脱敏副本并改写参数）或 `once`；
   - Codex：`codex resume <id>` 指向他号 `creator_user_id` → `sanitize`（经 `codex_resume` 自动 fork 副本）或 `once`；
   - Antigravity：`--continue` / `--conversation` 指向他号近期对话 → `fresh`（剥离续接参数改开空白对话）或 `once`。

## 命令与测试
- 命令行：`cca [codex|agy] risk [账号…] [--all] [--json]`、`cca risk set [claude|codex|agy on|off | intercept on|off | cooldown <分> | travel <分> | quarantine <时> | default]`、`cca [codex|agy] risk unmute [项目编号|all] [--all]`、`cca [codex|agy] risk banned <账号>`、`cca [codex|agy] risk unban <账号|记录编号>`。
- 测试：
  - 辅助程序单元测试：`cd cli && cargo test --locked -p cca-core --bins risk`
  - 端到端黑盒与多设备同步测试：`cd cli && cargo test --profile kit -p cca-tests --test suite -- risk`
  - 四端协议与界面测试：`bash macos/test.sh`、`bash ios/test.sh --build`、`bash android/box.sh build`
