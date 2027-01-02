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
- **从哪进**：Mac App 侧栏的「账号风控」，手机总览里每台电脑名字下面的「账号风控」那一行（`MachineRisk`；4.1.24 以前在那台电脑的「⋯」里，维护者 2026-12-26 要手机上也看得见），能看不能管的电脑也有。两边同样的字：下面一句是几条封号记录（没有时说这一页有什么），右边是「N 个需留意」（红），没有时是「N 个建议暂停」（橙：触发了 SafeGuard），再没有是「N 个封号」（橙）。这一页有三样，标题下面切换：风险检测、SafeGuard、Claude 墓碑。
- **高信噪比展示**：总览卡片、手机桌面小组件、`cca ls` 与选号菜单仅在账号处于**高风险（≥ 70 分）、已封号、疑似封号或落入 ≥ 70% 高危关联簇**时才展示短标签（低、中风险账号在 `cca ls` 输出逐字节不变）；高危状态同时压掉 `use_first`「建议先用」推荐。风险评分不进会话里的状态栏、不弹通知、不推送；触发 SafeGuard 的是刚刚发生的事，另算（下面「SafeGuard」）。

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
| 被 safeguards 拦下、refusal | 触发 SafeGuard（用户的叫法；不写「违规」「被限制」） |
| 退避、`level`、`pause`、`next_minutes` | 建议停到 17:25、再触发一次建议停 1 小时 |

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
   - 服务器一次最多回 512 KB 的密文（照问的先后给，墓碑槽在最前面），设备、账号多的 Team 一次回不完：剩下的只有认证码，同一轮里带着已经拿到的（`have`）接着要，直到都有了（`fetch_rest`）。中途没要成的，那几台设备照上一次收到的，不当成它们没用过这个账号。4.1.25 及以前只要一次：排在后面的账号一直收不到别的设备的轨迹，跨国跳变查不出来；
   - 这个 Team 给的账号都不在账号表里了的设备，也照样同步墓碑槽。
3. **什么时候同步 Channel 2**（`_risk-sync`，都在后台、同时只跑一轮）：标记、撤销以后马上一次（正在跑的那一轮跑完接着跑）；开着会话时上报进程隔几分钟一次，会话结束、`cca risk`、`cca ls` 也顺带一次；没开着会话的，App 定时查设备（`cca devices`，开着窗口 2 分钟一次、收起来 10 分钟一次）、查用量时，后台的启动器（10 分钟一次）顺带一次（`sync_poll`，隔 170 秒以上才真的跑）：维护者 2026-12-26 要的「让只开着 App 的 Mac 也自动收标记」。手机不走这个同步，照它配对的那台电脑显示。

## 启动前 6 级交互拦截
默认只有 0 级，三种工具都查。1～5 级打开 `intercept` 以后才查，只查开着检测的工具（默认只有 Claude）。
覆盖 `cca [codex|agy] @账号`、`cca app`、`cca web`、`cca login` / `login-page` / `mail open` 以及 `cca remote launch`（启动器在起无头会话前同步检查，命中可放行冲突回 `risk_confirm`，来起的那一头——手机、Mac App、终端——先问用户，选好后带 `g` 重发：launch.md「启动前先问」；命中硬阻断回 `risk_blocked`）；后台无头辅助进程（并行评审 `CCA_REVIEWER`、iPhone 登录辅助 `CCA_IOS_HELPER`）没人看着，跳过软询问但保留硬阻断。评审、iPhone 登录辅助的出口纯净度低于设定时也不问，说一声照样启动（`preflight`；2026-12-28 以前评审就停在这里），也不记会话轨迹（`risk-record`：它们在副本、空文件夹里跑，每次都像另一个项目）。`cca usage`、`cca fingerprint` 与后台同步豁免。Team 账号启动前 `py risk-view-fetch` 与 `coffee_check` 并行执行（上限 3 秒）。

每一样的授权（`CCA_GRANT`、终端里答了以后的 `RISK_OK`）用逗号隔开、原样比对，范围里只写编号、国家和摘要，不写节点名（里面什么字都可能有）：有逗号的会拆成两截、对不上，同意了还接着问，没完没了（4.1.29 及以前的「两个账号共用一个出口」就是这样）。

按优先级从高到低：
0. **硬阻断（不提供 `once` 强行放行，没打开 `intercept` 也始终生效）**：
   - `risk_account_banned`：账号自身处于 30 天封号墓碑保护中；
   - `risk_burned_exit`：当前节点或出口 IP 命中 30 天内同工具死号墓碑的烧毁出口。
1. **同工具出口撞车（`risk_exit_collision`）**：与同工具另一官方账号同节点或同公网出口 IP → `once` / 不启动（默认）。
2. **跨设备冲突（Team 账号）**：
   - 另一台 Team 设备处于 `in_use`（< 10 分钟活跃）→ `risk_cross_device`（`once` / 不启动）；仅 `idle`（> 10 分钟）或服务器不可达时不阻断，只打一行提示；
   - `travel` 分钟内（默认 60 分钟）跨国出口跳变 → `risk_impossible_travel`（`once` / 不启动）。
3. **死号活跃仓库替身隔离期（`risk_dead_repo`，CLI，默认 48 小时）**：进入同工具刚封号账号近期活跃过的 Git 仓库 → `once` 放行时自动剥离全部 `--resume` / `--continue` / `resume` 续接参数，强制新开空白会话防 Ban Evasion 连坐。
4. **同仓库短时跨号接力（`risk_repo_handoff`，CLI，默认 5 分钟）**：同工具另一官方账号正在或刚在该仓库结束 → `once` / `mute`（「照样启动，这个项目以后不再问」，`cca risk unmute` 恢复）/ 不启动。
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
    比现在晚一天以上的时间不认，最多记 256 个账号；
  - 别的设备标记封号的、这台设备没有过的账号，这里只有那条封号记录，标的传给哪个 Team 照记录看（`store.rs` 的 `giver`）：30 天以内的记录每个 Team 都传，带着用了多久、花了多少的，或者放在 `late` 里的那一份才是给它的那个 Team 传来的；只从一个 Team 收到的就算它的，都看不出来的只留在这台设备上。
    4.1.25 及以前照先加入的那个 Team，会传给不相干的：更新以后再标一次，给它的那个 Team 就收得到了，已经传给别的 Team 的收不回来（里面只有摘要和标成了什么）。那台设备自己的账号，记录里没有摘要：照记录的编号记（`tomb`），只在这台设备上管用（4.1.25 及以前标了不起作用）。
- **不在账号表里的账号是哪个 Team 给的**（`cemetery.rs` 的 `left_of`；它的封号记录、套餐和来源只传给那个 Team 的设备）：
  - cca 自己看得出来的：移出的时候记着的（`parked`）、现在哪个 Team 的配置里有它（`policy_sources`：只在这台设备上删掉的）；都没有的看折合金额经哪个 Team 同步过它（`CostView::synced_via`：最后一次用它以后大约 14 周里都有）。看出来了就写进它的封号记录和标记（`settle_teams`，每次同步以前看一遍）：用量过期以后照样说得出，以前标记的也接着传出去；
  - 还在账号表里的不在这里找：现在哪个 Team 给它就是哪个的，没有 Team 给的就是自己的——以前给过、后来不给了、留在账号表里的（`team_dropped`），折合金额经那个 Team 同步过也不算。后台的同步、手机上请的不经 `ctx`，账号表要自己读（`core/model.rs` 的 `table_quiet`）；账号表、设置读不出来时不知道哪些还在，那一轮不补（4.1.25 后台没读账号表，把每个账号都当成不在了：这样的自有账号标记封号以后，用了多久、花了多少、来源会传给以前给过它的 Team；传出去了的不会自己收回，撤销封号再标记一次就换成不带 Team 的）；
  - 看不出来的（删掉很久了、不是 Team 给的）由人选：`cca risk mark <账号> team <Team 名字|default>`，App、手机上那一行的「属于哪个 Team」（维护者 2026-12-26 要的：「给不知道来自哪个 Team 的账号加一个「属于哪个 Team」的选项，选了就跟着同步」）。没选的只留在这台设备上，「已封号」那一节说一句有几个。看得出来的不能选（`unsupported`），没有和哪个 Team 的设备同步时也不用选；
  - 选的记在 `marks` 那一条的 `team`，只在本机；它的封号记录跟着改（`store.rs` 的 `follow_team`）。改选别的、清掉了：原来那个 Team 的设备收到一条只有编号的撤销（`withdrawn`，在 `late` 里，时间写成很早以前，哪一版 cca 都当它过期了），去掉以前收到的那一条；别的设备自己标记的不受影响；
  - 手机上只能选它配对的那个 Team（`cemetery_for` 的 `team_pick`，请求里写 `this`），也不说还有别的：看不出来的只经家里那一台服务器的配对给（`left_seen`）。
- **墓碑里记着的那几样**（`PAST_KEYS`：从什么时候用到什么时候、金额、请求数、套餐；`past_of` 在标记的时候算好）：账号删掉、用量过期以后还说得出，那个 Team 里没有这个账号的设备也说得出。4.1.21 及以前标记的没有它们：现在还有用量的照现在的算。
- **移出或删除以后补标记**（`cca risk banned <邮箱>`、那一行的「标记为已封号…」、手机的 `risk_ban`；`store.rs` 的 `mark_left_banned`）：
  - 只给「Claude 墓碑」统计，不防连坐：记录里有 `late`，`all_active_tombstones` 不给它，所以不拦启动、不加风险分、不在「账号风控」的封号记录里，也没有「30 天保护期内」。什么时候封的没有准信，它以前用过的出口、项目现在多半是别的账号在用，拦下来会误伤；
  - 记录里没有节点、出口、项目、关联账号，编号另算（和正式标记的不会撞上）；`banned_at` 是补标记的时间，用了多久照旧算到最后一次用它。没有使用记录的也能标记，说清楚算不出用了多久。传不到哪个 Team 的（不知道是哪个给的，或者这台设备已经退出了给它的那个）说一句只留在这台设备上、怎么选 Team；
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
天空、坡、碑画一次就留着；会动的（星星、烛火、灯、雾、流星）各先画成一张小图。Mac、iPhone 上怎么挪、转、明暗交给系统的渲染进程（`LayerStage.swift`，总览的插画也用它），App 每一帧什么都不做；Android 没有给 App 用的这一套，照一个钟一秒贴 12 次（`Stage.kt`：星星 6 次，流星走的那 0.9 秒 24 次，都踩在同一格上、一起画），不动的都留成图：android.md「一直在动的画」。指着一块碑只另画那一块亮的，坡不重画（Android 是点一下才亮，重画一次）。在用的灯照整小时摆：每更新一次都挪的话，整张夜景每次都要重摆。下面的列表很长时头几行先出来，剩下的接着几帧里补上（`Staged`；Android 是 LazyColumn）。
旧版 cca 没有 `curve` 的，坡照四处的存活率画；没有 `by_plan` 的，没有「分组对比」，也不能标记。命令行的那一页（`cemetery/show.rs`）用方块字画同一道坡，按套餐、按来源各一张小表；在终端里才上色（bash 的 `cmd_risk` 带 `--color`，设了 `NO_COLOR` 不带）。

## SafeGuard
Claude 觉得请求有风险时会把回复拦下来（官方叫 safeguards，API 里是 `stop_reason: "refusal"`）。这里数每个 Claude 账号触发过几次——今天、本周、本月、整个历史，触发以后按次数退避地提醒（维护者 2026-12-28 要的：「增加对每个Claude帐号触发SafeGuard的次数统计，包括当日，本周，本月，整个历史，并增加指数回退策略进行警告」；怎么算一次、停多久、在哪提醒是做的时候定的）。
`cli/src/cmd/cost/guard.rs` 从会话记录里数、存、和别的设备合计，`cli/src/cmd/risk/safeguard.rs` 管今天 / 本周 / 本月、退避和说的话；`_gui state` 的 `accounts[].safeguard`、顶层的 `safeguard`（PROTOCOL 2.2）。

- **怎么算一次**（`guard.rs` 的 `step`：照 Claude Code 自己写进会话记录的那几行认，2.1.358 离线实测；不看对话说了什么，不按关键词猜）：
  - 四种行：写了一半才被拦的回复（`stop_reason` 是 `refusal`，`stop_details.category`）、重试以前 Claude Code 自己加的那一句（`refusalRetry: true`）、换成后备模型的（`model_refusal_fallback`，`trigger` 是 `refusal`，`apiRefusalCategory`）、没有后备模型的（`model_refusal_no_fallback`）；
  - 拦下以后 Claude Code 怎么做（2.1.341 离线实测，假的 API 回 `stop_reason: "refusal"`）：先照原来的模型重试一次，再被拦就换成后备模型 Opus 4.8，往后**整个会话**都用它（`scope: "session"`、`originalModel`、`fallbackModel`）。settings.json 里 `switchModelsOnFlag: false` 时不换，停在「Session paused … 1. Switch to Opus 4.8 2. Edit prompt and retry …」上等人选：记录里只有被拦下的和重试的两条、没有 `turn_duration`，`Notification` 钩子是 `permission_prompt`、`message` 是「Session paused」；
  - 一次 = 一份记录里从被拦下到接着往下走（回了别的话，或者人又说了一句）。Claude Code 会先照原样重试一次，又被拦才换模型或者停下来，这几行是同一次；重试就过了的哪儿都没写类别，记成「没写类别」；
  - 记第一行的时间（毫秒），也照它去重：分叉出来的、拷到另一台设备上的会话记录里时间一样；
  - 子代理被拦只写在它自己的记录里，照样数；对话、工具结果里引用到这几行的不算；
  - 只看得到 Claude Code 的会话记录：网页、Claude App 里的对话、别的程序直接调 API 的数不到，界面上说清楚。
- **跟着折合金额那一遍读**：哪个账号的也照它认，第三方 API 账号也算，认不出的另列（`unattributed`）。关了折合金额就不数了，以前数到的还在。升级以后从头读一遍，已经有的会话记录都数得上；只增不减、怎么存、怎么经 Team 合计见 cost.md「触发 SafeGuard 的次数」。
- **退避**（`backoff`，每次照各次的时间从头算，不另存状态）：触发一次升一级，第 n 级建议停 `15 分钟 × 2^(n-1)`，最多 24 小时（第 8 级）；安静满 24 小时降一级；60 秒以内的几次只升一级（一起派出去的几个子代理常常前后脚都被拦），次数照算。
- **只提醒**：不拦、不问，不算进风险评分；和检测哪些账号（`claude`）、启动前检不检查（`intercept`）没有关系，第三方 API 账号也提醒。官方没说过触发多了会怎样：不写成会限制、会封号，也不建议换个账号接着发。
- **在哪提醒**（正建议停着的时候）：
  - 会话里：状态栏前面红的一句（`line_note`；有用户自己的状态栏的照旧只运行用户的）。它直接看会话记录的末尾，不等下一轮统计，看到还没数进去的顺手起一次统计；
  - 终端：启动那个账号以前说一句（`risk-preflight` 的 `RK_WARNS`；定时任务、并行评审、iPhone 登录辅助没人看着，不说），`cca ls`、选号菜单里的短标签，`cca risk` 里那个账号下面一行（建议停的时候过了也说几次）；
  - Mac App、手机：总览卡片、账号页、「账号风控」那一行，不标「建议先用」；
  - 通知也退避：升到第 1、2、4、8 级的那一次才弹（`alert`）。Mac App 自己在本机弹（`SafeguardNotifier`，同一次只弹一次），手机的经推送（push.md「触发 SafeGuard 的通知」）。
- **开关**：`cca risk set safeguard on|off`（`settings.rs` 的 `SAFEGUARD`，默认开），四端的「触发 SafeGuard 后提醒」是同一个。关着的都不提醒，次数照样统计。
- **看**：`cca risk safeguard [账号…] [--json]`、App 和手机「账号风控」页的「SafeGuard」、Claude 账号的账号页。ChatGPT、Gemini 的没做（parity.md；`cca codex|agy risk safeguard` 退出 1，`unsupported`）。
- 没试过的：没有拿真账号故意去触发。会话记录的样子照离线的假接口（真的 Claude Code）和维护者机器上以前真的被拦过的那几次核对。

## 命令与测试
- 命令行：`cca [codex|agy] risk [账号…] [--all] [--json]`、`cca risk safeguard [账号…] [--json]`、`cca risk cemetery [--json]`、`cca risk mark <账号|记录编号> [plan 值] [source 值] [team Team]`、`cca risk set [claude|codex|agy on|off | intercept on|off | cooldown <分> | travel <分> | quarantine <时> | safeguard on|off | default]`、`cca [codex|agy] risk unmute [项目编号|all] [--all]`、`cca [codex|agy] risk banned <账号>`、`cca [codex|agy] risk unban <账号|记录编号>`（Claude 的另认不在账号表里了的，「Claude 墓碑」）。
- 测试：
  - 辅助程序单元测试：`cd cli && cargo test --locked -p cca-core --bins risk`
  - 端到端黑盒与多设备同步测试：`cd cli && cargo test --profile kit -p cca-tests --test suite -- risk`（「Claude 墓碑」是 `claude_cemetery_cli_app_and_phone`，补标记是 `late_marks_count_but_never_block`，套餐和来源是 `plan_and_source_marks_split_the_cemetery`；经 Team 传的、选属于哪个 Team 的、没有会话也同步的在 `team_dual_channel_e2e_sync_and_cross_device` 里，手机上标记的在 `remote_launch_and_manage_risk_flow` 里）
  - SafeGuard：怎么认那几行、去重、存的样子是 `cost/guard.rs` 的单元测试，退避、按日历算、读会话记录末尾是 `risk/safeguard.rs` 的；从会话记录数到 `_gui state`、状态栏、命令行的表是 `tests/cost_view.rs` 的 `safeguard_counts`，提醒和开关是 `tests/risk.rs` 的 `safeguard_reminders`，几台设备合计是 `tests/presence.rs` 的 `cost_sync_safeguard`，手机上的次数和通知在 `tests/kit/phone.rs` 的 `accounts_reach_the_phone`；造那几行用 `kit::safeguard`。Mac 的是 `SafeguardTests.swift`，Android 的是 `SafeguardTest.kt`
  - 四端协议与界面测试：`bash macos/test.sh`、`bash ios/test.sh --build`、`bash android/box.sh build`
