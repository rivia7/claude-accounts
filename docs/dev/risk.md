# 账号风控、多账号关联图谱与 30 天封号防连坐

本地嵌入式三层账号风控评分引擎、按工具分域的多账号关联图谱（Noisy-OR + 并查集高危簇）、启动前分级交互拦截与 30 天封号墓碑一阶污染传导（`cli/src/cmd/risk/`，零外部依赖、零远程模型推理、`CCA_RO=1` 只读安全）。三种工具（Claude Code / Codex / Antigravity）与四端（命令行、Mac App、iPhone App、Android App）一次对齐，Team 多设备经同步服务器端到端加密汇总活跃时间线与封号墓碑。

## 范围与分域隔离
- **默认只查 Claude**（维护者 2026-12-25 定的；4.1.19、4.1.20 三种工具都查，几个账号在同一个节点上时每次启动都问）：哪种工具查是三个开关（`settings.rs` 的 `WATCH`，`cca risk set claude|codex|agy on|off`，四端都能改），ChatGPT、Gemini 默认关。关着的工具（`RiskSettings::watches` 是假）：
  - 不打分、不标、不压「建议先用」，不认疑似封禁；启动前不问别的设备、不拦、不提示（`risk-view-fetch` 直接退出）；
  - 只留确认过封禁以后的保护：账号自身在墓碑保护中、命中烧毁出口的照样硬阻断，`_gui state` 里只有这几个账号有 `risk`（`model.rs` 的 `watched_report`，只剩 `confirmed_banned`、`burned_exit` 两种因子），一座墓碑都没有时什么都不算；
  - 轨迹照记、照样经 Team 同步：打开以后马上有得算，确认封禁时墓碑也写得全；
  - 点名看（`cca codex risk`、`--all`、`--json`）照样现算一份完整的，说一句平时没开。
- **启动前默认不查，风险照样统计**（维护者 2026-12-26 定的：「修改默认为关闭风险检查，但会统计 Claude 账号的风险」；4.1.19～4.1.24 默认查）：启动前问不问是单独的一个开关 `intercept`（`cca risk set intercept on`，四端都能改），要它开着、那种工具也开着检测才问（`RiskSettings::asks`）。关着的时候：
  - 开着检测的工具照样打分、标短标签、画关联、认疑似封禁，压掉「建议先用」；分数和开着时一样（`model.rs` 不看 `intercept`：硬冲突照样保底 75 分）；
  - 启动前不去问 Team 的服务器别的设备在不在用（`risk-view-fetch` 直接退出，远程启动也不问），下面的 1～5 级不查，也没有「在别的设备上还开着会话」那种提示；
  - 确认过封禁的照样硬阻断（0 级）；跨账号续接 Claude Code 的对话照样自动复制一份（`py claude-resume`，不问），Codex 的照 `codex_resume`；
  - 三项间隔（`cooldown`、`travel`、`quarantine`）只有启动前的检查用：关着时界面上不列，命令行改了说一句打开以后才用得上。
  config.json 里只写和默认不一样的：以前特意打开过的（那时是默认的，没写下来）升级以后也是关着的，要的话再打开。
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
| 墓碑页的阵亡、早夭、生前、生存率 | 已封号、48 小时内被封、封号前、存活率（只有名字「Claude 墓碑」留着，维护者 2026-12-25 定的） |
| `plan`、`source` 标记，`own`、`bought`、`unknown` | 标记套餐、标记来源，自养、外采、没标记（档位不起中文的叫法：Pro、Max、Ultra） |

- 说账号写「Claude 账号」，不写「同工具账号」「官方账号」（要和第三方 API 账号分开时除外）；仓库写「项目」，没有名字的写「项目 #编号」；分数写「高风险 · 85 分」，已封号、疑似封号的不带分数。
- IP、DNS、WebRTC、MCP、API key、Team、fork、CCA-Chromium 用原文。
- 总览、`cca ls` 里的短标签（`overview_glance_for`）前面没有别的字，自己就要说得清楚：「已封号」「疑似封号」「封号风险高（85 分）」「账号关联度高（75%）」。
- 启动前问的那一句：标题说出了什么事，正文说是哪个账号、哪个出口、为什么要紧，最后一句说建议怎么做；按钮写点了会怎样（「这次照样启动」「照样启动，这个项目以后不再问」「复制一份再继续」）。
- 建议（评分每一条的 `advice`、启动前问的 `RK_HOW`）是一句不带命令的话：App、手机照着显示，那里有按钮，手机上也没有终端。命令只在终端里跟在后面的括号里：`cca risk` 的是 `model.rs` 的 `factor_cmd`，启动前的看 `PreflightInput.cmds`（App 起的设了 `CCA_EVENTS`，和远程启动一样不带）。
- iPhone 和 Android 的说法一字不差，Mac 的意思一样；演示数据照 cca 说的写。

## 本地存储与脱敏
- 状态目录 `~/.cca/risk/`（目录 `0700`，文件 `0600`）：
  - `salt`：本机随机 32 位十六进制盐（16 字节）；
  - `local.json`（配 `risk.lock`）：本机近 14 天出口轨迹 `exits`、会话活跃记录 `runs`、结构化疑似封禁标记 `suspects`、30 天封号墓碑 `tombstones` 与同仓库切号豁免 `muted`，「Claude 墓碑」的标记 `marks` 和改了 Team 的封号记录 `withdrawn`；
  - `sync.json`（配 `sync.lock`）与 `team.<tid>.remote.json`：各 Team 同步游标及从其他成员设备解开的近 14 天轨迹、墓碑和标记的缓存。App 看着后一个：收到的和上次一样时不改写（不然每几分钟重读一次状态）；前一个每次同步都改写，App 不看。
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
   - 存在当前生效硬冲突（烧毁出口、出口撞车、跨设备同时在线等）时风险分保底 ≥ 75，启动前查不查都一样。
2. **同工具两两关联度（0–100%）与高危簇**：
   - 对同工具每对官方账号的独立关联证据（共用节点 / 实测出口 IP / 同 `/24` 网段、未开 CCA-Chromium 独立浏览器指纹、同仓库高频交替、共享本地自定义 MCP / 技能 / 钩子配置、跨号续接历史）按 Noisy-OR 合成：`P = 1 - ∏(1 - p_k)`；
   - `P ≥ 70%` 的边经并查集聚合成「高危多账号关联簇」，提示分配独立静态出口并启用 CCA-Chromium 指纹隔离。

## 30 天封号墓碑与一阶污染传导
- **自动疑似捕获（仅限结构化错误）**：会话退出或查用量失败时，`ban.rs` 只检查结构化错误事件与鉴权错误字段（如 `OAuthAccountOnHoldError`、`account_suspended`、`account_deactivated`、`ACCOUNT_DISABLED`），**绝不扫描用户的提示词或模型的普通对话正文**；命中后记为 `suspect`（疑似封禁），提示用户核实。
- **手动确认与撤销**：
  - `cca [codex|agy] risk banned <账号>`（或界面上的「标记为已封号…」「确认被封…」）立下 30 天脱敏封号墓碑：只记工具、账号摘要、脱敏提示名、曾用节点与出口 IP 摘要、近期活跃仓库摘要、封号时刻的关联边快照及时间戳，在哪台设备上标记的（`by`，短主机名；4.1.21 及以前写的都是「本机」，`store.rs` 的 `marked_by` 认得），和它用了多久、花了多少、什么套餐（`PAST_KEYS`，「Claude 墓碑」要的）；已移出或删除的 Claude 账号也能补标记，那种记录不防连坐（「Claude 墓碑」）；即使随后 `cca rm` 删除死号，墓碑仍在本地与 Team 密文槽保留满 30 天，本地一共留一年：过了 30 天只给「Claude 墓碑」统计，不再防连坐；
  - `cca [codex|agy] risk unban <账号|记录编号>`（或界面上的「撤销封号标记」「误报」）可随时解除封号墓碑或清除疑似标记（Team 侧按 `max(banned_at, unbanned_at)` LWW 合并）。

## Team 端到端加密双通道同步
服务器全程没有 Team `salt`，解不开任何明文：
1. **实时在线信标（Channel 1）**：`presence_scan` 在 `/v1/report` 的 `units[aid].beacon` 附带 256 字节空格补齐密文（标签 `cca-risk-beacon-v1`，认证含 `aid` 与设备指纹 `fp`），内含当前出口国家、时区、节点与 `ip_th` / `net_th` / `repo_th`；`/v1/view` 原样带回，供启动前秒级判断跨设备同时活跃与跨国跳变。
2. **14 天轨迹与 30 天墓碑（Channel 2）**：复用 `/v1/ledger`（无需新增服务端路由），标签 `cca-risk-v1`（zlib 压缩 + 4 字节大端长度 + 1024 字节零填充）：
   - 每账号槽位：`presence_aid(salt, "cca-risk-v1:<tool>", email)`，同步该设备近 14 天的出口与仓库活跃轨迹；
   - Team 共享墓碑槽位：`presence_aid(salt, "cca-risk-tomb-v1", "")`，同步 30 天以内标记的封号墓碑（不带疑似封禁时看到的原因）和 30 天以内撤销的，这台设备上的都传给每个 Team；`PAST_KEYS` 那几样（用了多久、花了多少、什么套餐）只传给给它的那个 Team（记录的 `team`，只在本机）；
     只剩统计用的（补标记的、标记了 30 天以上的）整条都只传给那个 Team，放在另一个列表 `late` 里（4.1.21 及以前的 cca 不读它，不会拿它拦人），传到满一年：很久以后才更新、才加入的设备也收得到（4.1.24 及以前过了 30 天就不传了）。标记它的设备不在 Team 里了的，别的设备以前收到的自己接着留（`sync.rs` 的 `keep_aged`，撤销了的不留）；
   - 这个 Team 给的账号都不在账号表里了的设备，也照样同步墓碑槽。
3. **什么时候同步 Channel 2**（`_risk-sync`，都在后台、同时只跑一轮）：标记、撤销以后马上一次（正在跑的那一轮跑完接着跑）；开着会话时上报进程隔几分钟一次，会话结束、`cca risk`、`cca ls` 也顺带一次；没开着会话的，App 定时查设备（`cca devices`，开着窗口 2 分钟一次、收起来 10 分钟一次）、查用量时，后台的启动器（10 分钟一次）顺带一次（`sync_poll`，隔 170 秒以上才真的跑）：维护者 2026-12-26 要的「让只开着 App 的 Mac 也自动收标记」。手机不走这个同步，照它配对的那台电脑显示。

## 启动前 6 级交互拦截
默认只有 0 级，三种工具都查。1～5 级打开 `intercept` 以后才查，只查开着检测的工具（默认只有 Claude）。
覆盖 `cca [codex|agy] @账号`、`cca app`、`cca web`、`cca login` / `login-page` / `mail open`、`cca swarm`（领队启动时查一次，队员带 `CCA_SWARM_WORKER` 不重复软问）以及 `cca remote launch`（启动器在起无头会话前同步检查，命中可放行冲突回 `risk_confirm` 让手机弹窗选择后带 `g` 重发，命中硬阻断回 `risk_blocked`）；后台无头辅助进程（并行评审 `CCA_REVIEWER`、iPhone 登录辅助 `CCA_IOS_HELPER`，同 `CCA_SWARM_WORKER`）无交互终端，跳过软询问但保留硬阻断。`cca usage`、`cca fingerprint` 与后台同步豁免。Team 账号启动前 `py risk-view-fetch` 与 `coffee_check` 并行执行（上限 3 秒）。

按优先级从高到低：
0. **硬阻断（不提供 `once` 强行放行，没打开 `intercept` 也始终生效）**：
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

## Claude 墓碑
看 Claude 账号一般能用多久、哪些被封了、花了多少，不同套餐、自养和外采的差多少：`cca risk cemetery [--json]`、App 和手机「账号风控」页的「Claude 墓碑」（标题下面和「风险检测」切换；4.1.22 是单独的一页，维护者 2026-12-25 要的并进来。`cli/src/cmd/risk/cemetery.rs`；`_gui state` 顶层的 `cemetery`，PROTOCOL 2.2；手机上的见 remote.md「手机上的账号」的 `cemetery`）。只算 Claude 的官方账号：第三方 API 账号不算，ChatGPT、Gemini 的没做（parity.md；`cca codex|agy risk cemetery` 退出 1，`unsupported`）。

- **一个账号只归一类**（维护者 2026-12-25 定的，原来把移出、删除的也当成封了）：
  - 已封号：有封号墓碑的，不管还在不在账号表里；撤销了的不算；
  - 在用：在账号表里、没有墓碑的（疑似封号的也算在用）；
  - 已移出或删除：cca 管过、不在账号表里了、没有墓碑的（名单是折合金额的 `managed`，cost.md「不在账号表里的账号」）。单独列出来，不算封号：不知道它们后来怎么样了。
- **用了多久**：从第一次用它算起，是有请求的头一个小时（各台设备的合起来：`CostView::spent`。小时数据只留 14 周，头尾两个小时另记在 `cost/local.json` 的 `used` 里，cost.md「cca 管过的账号」），没有用量记录的看账号目录里 `sessions.jsonl` 的头尾。在用的算到现在；移出、删除的算到最后一次用它；封了的算到标记以前最后一次还能用的时候（最后一次请求、最后一次查到用量）：什么时候封的没有准信，标记往往晚几天。没有使用记录的写「没有使用记录」，存活率、「48 小时内被封」和用了多久都不算它（界面上说清楚另有几个不算在内），不当成 0。
- **存活率**（48 小时、7 天、14 天、30 天）用乘积极限法（Kaplan–Meier）估：没封的只算到它用过的那么久（右删失）。没有一个账号用到过那么久、又没有全部被封时说不准，是 null，界面上写「—」，不写成 100%。
  整条曲线是 `curve`：每次有账号被封以后还剩百分之几，App 的夜景照它画，不自己从四个数里连。
- **套餐和来源**（维护者 2026-12-26 要的：「支持用户手动标记被封禁的是 Pro, Max 还是 Ultra, 并展示不同订阅级别这个维度的情况」「自养还是外采」）：
  - 按这两样各分几组（`PLAN_GROUPS`、`SOURCE_GROUPS`），每组算和总的一样的那几项（`Tally`：总的也是它算的）。Pro、Max、Ultra、自养、外采一直列着；别的套餐（Free、Team……）、没标记的有账号才列；
  - 套餐照官方的账号信息，标记封号时顺手记下（`PAST_KEYS`）。更早标记的、账号目录已经删掉的看不出来，由人标；来源只有人知道，只能标；
  - `cca risk mark <账号|记录编号> [plan pro|max|ultra|default] [source own|bought|default]`，App、手机上点账号下面的小胶囊（手机的 `risk_mark`）。**来源在用的、移出了的也能标**：只标被封的那几个，那一组的存活率里就只有被封的，没法比；套餐在用的不用标（官方说得出：`unsupported`），说不出来的才能标；
  - 记在 `local.json` 的 `marks`（`marks.rs`）：一个账号一条，只有摘要。套餐、来源各记着什么时候标的，哪台设备上标得晚照哪台的；清掉也是一次标记（值是空的），不然别的设备上的旧标记又回来。只传给给它的那个 Team，放在墓碑槽里另一个列表 `marks`（旧版 cca 不看它），收到的存进 `team.<tid>.remote.json`、再往外传时带上：换了电脑也还在。
    比现在晚一天以上的时间不认，最多记 256 个账号。
- **不在账号表里的账号是哪个 Team 给的**（`cemetery.rs` 的 `left_of`；它的封号记录、套餐和来源只传给那个 Team 的设备）：
  - cca 自己看得出来的：移出的时候记着的（`parked`）、现在哪个 Team 的配置里有它（`policy_sources`：只在这台设备上删掉的）；都没有的看折合金额经哪个 Team 同步过它（`CostView::synced_via`：最后一次用它以后大约 14 周里都有）。看出来了就写进它的封号记录和标记（`settle_teams`，每次同步以前看一遍）：用量过期以后照样说得出，以前标记的也接着传出去；
  - 看不出来的（删掉很久了、不是 Team 给的）由人选：`cca risk mark <账号> team <Team 名字|default>`，App、手机上那一行的「属于哪个 Team」（维护者 2026-12-26 要的：「给不知道来自哪个 Team 的账号加一个「属于哪个 Team」的选项，选了就跟着同步」）。没选的只留在这台设备上，「已封号」那一节说一句有几个。看得出来的不能选（`unsupported`），没有和哪个 Team 的设备同步时也不用选；
  - 选的记在 `marks` 那一条的 `team`，只在本机；它的封号记录跟着改（`store.rs` 的 `follow_team`）。改选别的、清掉了：原来那个 Team 的设备收到一条只有编号的撤销（`withdrawn`，在 `late` 里，时间写成很早以前，哪一版 cca 都当它过期了），去掉以前收到的那一条；别的设备自己标记的不受影响；
  - 手机上只能选它配对的那个 Team（`cemetery_for` 的 `team_pick`，请求里写 `this`），也不说还有别的：看不出来的只经家里那一台服务器的配对给（`left_seen`）。
- **墓碑里记着的那几样**（`PAST_KEYS`：从什么时候用到什么时候、金额、请求数、套餐；`past_of` 在标记的时候算好）：账号删掉、用量过期以后还说得出，那个 Team 里没有这个账号的设备也说得出。4.1.21 及以前标记的没有它们：现在还有用量的照现在的算。
- **移出或删除以后补标记**（`cca risk banned <邮箱>`、那一行的「标记为已封号…」、手机的 `risk_ban`；`store.rs` 的 `mark_left_banned`）：
  - 只给「Claude 墓碑」统计，不防连坐：记录里有 `late`，`all_active_tombstones` 不给它，所以不拦启动、不加风险分、不在「账号风控」的封号记录里，也没有「30 天保护期内」。什么时候封的没有准信，它以前用过的出口、项目现在多半是别的账号在用，拦下来会误伤；
  - 记录里没有节点、出口、项目、关联账号，编号另算（和正式标记的不会撞上）；`banned_at` 是补标记的时间，用了多久照旧算到最后一次用它。没有使用记录的也能标记，说清楚算不出用了多久；
  - 写哪个：账号表里完全对得上的（别名、邮箱、键、账号目录名）、写的是编号的，说的是账号表里的；然后才找不在账号表里的（`cemetery.rs` 的 `left_named`：邮箱、账号目录名、移出以前的别名，不分大小写，要写全），几个都叫这个名字的停下来让人写邮箱；
  - 只有 Claude 能这样（ChatGPT、Gemini 没有「Claude 墓碑」，parity.md）。`cca risk unban` 一样的写法；以后又加回账号表、正式标记了，补的那条自己撤销。
- 账号删掉以后 cca 只记得它的邮箱，不记得别名。
- 别的设备标记的在这里撤不掉（`tombstone_id` 是 null，界面上不给「撤销封号标记」），要到标记它的那台设备上撤。
- **不拖慢 `_gui state`**：用量借 `CostView` 这一次已经读好的，不在账号表里的账号的套餐只从 `.claude.json` 里挑出 `oauthAccount` 那一段看（`oauth_peek`），会话记录只读头尾；不写文件，不碰项目目录。

### 那张夜景
三个 App 的「Claude 墓碑」最上面是一张画出来的夜景（维护者 2026-12-26 要的：「需要更加酷炫和吸引人的视觉图效果」），没有图片资源，浅色、深色外观下都是夜里的样子。画的都是数据：

- 坡沿就是存活率的曲线：从左到右是用了多久（48 小时、7 天、14 天、30 天四处隔得一样远，再往右是 30 天以上），有账号被封就矮一级，掉到底是 0%；颜色跟着高低走（青绿 → 琥珀 → 玫红）。再往右没有账号用过那么久的地方不亮；
- 一块碑是一个已封号的账号，立在它用到的那一天，花得越多越大，刻着用了几天、套餐的记号（写得下时还有名字；写字的地方会被前面的碑挡住的只刻两道线）；没有使用记录的立在最右边另一小块地上。挤不下时先缩小，再往坡下多摆两排，0% 那条线跟着抬高一点，最下面一排才不出边；
- 一盏灯是一个在用的账号，用得越久飘得越靠右；灭了的是已移出或删除的；
- 指着（手机上点）一块碑、一盏灯、坡上一处，说它是谁、那时还剩多少；再点就去那一行 / 账号页。星星、烛火、灯、雾动不动照系统的「减少动态效果」、低电量模式，看不见时停下；
- 下面「分组对比」一组一张小图，横轴、碑的大小照同一个标准，点一张整页只看那一组。没标记的不画成一组，说一句还有几个；一个来源都没标过时只说可以怎么标；
- 图上有的都另写成字：四处的存活率、几个在用几个已封号、下面的列表，读屏念一整句。图下面那句说明写着存活率怎么估的。

怎么写的：Mac 和 iPhone 共用 `ios/App/Views/` 的三份（`macos/build.sh` 编进去）：`CemeteryScene.swift` 管摆在哪儿（纯计算，`macos/test.sh` 拿随机的数据查：碑不叠、不出边、灯不挡碑），`CemeteryArt.swift` 管画，`CemeteryCard.swift` 管叠起来、写字、点了哪一样；Android 照它们写了同名的三份（`ui/`），`CemeteryTest.kt` 查同样的几条，星星、草的位置用同一个骰子，画出来一样。
旧版 cca 没有 `curve` 的，坡照四处的存活率画；没有 `by_plan` 的，没有「分组对比」，也不能标记。命令行的那一页（`cemetery/show.rs`）用方块字画同一道坡，按套餐、按来源各一张小表；在终端里才上色（bash 的 `cmd_risk` 带 `--color`，设了 `NO_COLOR` 不带）。

## 命令与测试
- 命令行：`cca [codex|agy] risk [账号…] [--all] [--json]`、`cca risk cemetery [--json]`、`cca risk mark <账号|记录编号> [plan 值] [source 值] [team Team]`、`cca risk set [claude|codex|agy on|off | intercept on|off | cooldown <分> | travel <分> | quarantine <时> | default]`、`cca [codex|agy] risk unmute [项目编号|all] [--all]`、`cca [codex|agy] risk banned <账号>`、`cca [codex|agy] risk unban <账号|记录编号>`（Claude 的另认不在账号表里了的，「Claude 墓碑」）。
- 测试：
  - 辅助程序单元测试：`cd cli && cargo test --locked -p cca-core --bins risk`
  - 端到端黑盒与多设备同步测试：`cd cli && cargo test --profile kit -p cca-tests --test suite -- risk`（「Claude 墓碑」是 `claude_cemetery_cli_app_and_phone`，补标记是 `late_marks_count_but_never_block`，套餐和来源是 `plan_and_source_marks_split_the_cemetery`；经 Team 传的、选属于哪个 Team 的、没有会话也同步的在 `team_dual_channel_e2e_sync_and_cross_device` 里，手机上标记的在 `remote_launch_and_manage_risk_flow` 里）
  - 四端协议与界面测试：`bash macos/test.sh`、`bash ios/test.sh --build`、`bash android/box.sh build`
