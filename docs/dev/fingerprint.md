# 模型检测（查「降智」）

2026-12-04 维护者要的：「参考 lm-detector 这个项目为每个账号添加指纹检测，检查账号的旗舰模型和次旗舰模型是否出现了 "降智" 行为」。Claude 查 Fable、Opus，
ChatGPT 查 Astra、Sol，Gemini 查 Carbon、Neon。同一天又定了「禁止使用 -p 这种打印模式」：检测的会话都是交互的。

三端都有：
- 命令行：`cca [codex|agy] fingerprint [账号…] [--json]`
- Mac App：账号页的「模型检测」
- 手机：经远程管理请电脑做（`fingerprint`）

接口见 PROTOCOL 2.2（账号的 `fingerprint`、`can.fingerprint`）、3.6。

## 做法

[lm-detector](https://github.com/Ikaleio/lm-detector)（MIT）的办法：
- 让模型「随手」写三百来个 1～355 之间的数。数的分布、先后、相邻的差，像指纹一样。
- 参考库收着各个模型照同样的题写的回复：LDA 加 kNN 排序，校准成概率，三份回复一组来比。

cca 照它的 Rust SDK 把打分搬进辅助程序（`cli/src/cmd/fingerprint/` 的 `features`、`ranker`、`codec`、`data`、`analysis`、`challenge`）：
- 许可在同目录的 `LICENSE-lm-detector`；出题的模板 `templates.json` 是原样拷贝。
- 和它的一致性数据逐项对得上（下面「测试」）。
- 采样（`sample.rs`）、结论（`verdict.rs`）、结果（`report.rs`）是 cca 自己写的。

**参考数据**（bash 的 `fp_data`）：
1. 照 cca 的规矩用 `retry3 curl`，先要 `bundle.json`。
2. `py fp-parts` 照它说缺哪几块。和缓存的检测器一样时是 `same`，不用下载。
3. 一块块下载。`py fp-pack` 核对 sha256、解压，写成 `~/.cca/fingerprint/data.bin`：u32 小端的 bundle.json 长度、bundle.json、解压好的 `shared_detector.bin`（和 lm-detector 自己的缓存是同一种布局）。

- 来源 `FP_SOURCES`：它的网站 `lm.ikale.io/data/`；连不上时换国内的镜像（jsdmirror 上的 npm 包 `lmfpd-data`）。
- `checked` 的修改时间是上次查新的时间：一天以内不再查。
- 都下载不了时接着用旧的。一份都没有时是 `fp_data`，不起会话。
- `cca restore` 的备份不带 `data.bin`、工作目录和临时目录；各账号的 `fingerprint.json` 照样打包。

**每个账号**（bash 的 `fp_one`）：在后台跑，最多同时 `CCA_FP_JOBS` 个，默认 2。
- 和查用量一样，先挡掉不该问的，记成 `skipped`：
  - 没登录、登录的不是这个账号
  - 出口没核实成、端口不通
  - 出口在受限的地区（`coffee_check region`）
  - 第三方 API 账号还没存 key
- 再像平时起会话一样：`py link`、`py device`（设备标识）、`child_env`（不带继承来的凭证、网关的开关），经账号的端口出去，起辅助程序的 `fp-sample`。
- 做完以后：`py link 账号 cost`（统计折合金额）、`py sync`。

**出题**（`fp-sample`）：
- 旗舰、次旗舰各出 3 道（`challenge::generate`；`CCA_FP_ASKS` 只给测试用）。
- 一道题一个交互会话：在伪终端里起工具（120×40），题目就是开场白，回复从工具自己的会话记录里读。
- 答完了按两下 Ctrl+C 退出；3 秒还没退就结束它的进程组，再等 5 秒还没退就不等了（伪终端关掉以后系统会收走它）。
- 退出的这一路一直读着终端：工具退出时要把写给终端的交完，没人读就停在退出这一步。2026-12-05 实测，Claude Code 2.1.336 收到 SIGKILL 以后这样停了四十分钟。
- 出了下面这几种情况，不再出这个模型的下一道（`stops`）：登录失效、用不了这个模型、换了模型、额度用完、超时、没起来、被打断。没登录时下一个模型也不问。
- 一道题最多等 4 分钟（`SESSION_MAX`；测试里用 `CCA_FP_WAIT` 改）。起来 45 秒题目还没交出去时，看屏幕上是不是在要登录。
- 终端的查询（DA1、DA2、光标位置、颜色……）由它替终端答：agy 不答 DA2 就不往下走，Codex 问不到光标位置就报错退出。
- 工作目录事先信任过。屏幕上还是问信不信任时，算没起来（`start`），不替用户答。
- 屏幕上问要不要换个模型时（`SWITCH_WORDS`），一个键都不按，马上结束会话：
  - Claude Code 2.1.336 起，要的模型要另外付费（usage credits），或者这个模型这周的额度用完了时，它在交题目以前弹一个框。
  - 2026-12-05 真账号上看到的：先「Fable 5.2 now uses usage credits · Checking usage credits…」，再「Fable 5.2 runs on usage credits, purchased separately from your plan. You don't have usage credits yet.」，选项「Switch to Sonnet 4.6 and continue」「Set up usage credits on claude.ai」。
  - 它的程序里还有一种「Credits」框：「Fable now runs on usage credits. Switch models?」「You've reached your Fable limit for this week. Switch models?」，选项里有「Continue with usage credits」。
  - 按 Ctrl+C、Esc 它都当成换成默认的模型，接着就拿那个模型把题目交出去了（同一天真账号上看到的）。所以屏幕上说着 usage credits 时，退出也不按键（`NO_KEYS`），直接结束进程组。
  - 结论：要另外付费的算用不了这个模型（`unavailable`，说明是「要另外付费：」加上框里那几句），这周的额度用完了算 `limit`。另外花钱的那一项绝不选。
- 超时的时候题目还没交出去（停在别的什么框上）：也不按键，直接结束进程组。

**三种工具怎么起**：尽量和参考库收录时一样，只带一段系统提示 `SYSTEM`（lm-detector 的 env-03）。
- **Claude Code**
  - 参数：`--safe-mode`（不读 CLAUDE.md、技能、钩子、MCP）、`--strict-mcp-config`、`--tools ""`、`--model fable|opus`（别名：跟着账号能用的最新那一版）、`--effort low`、`--system-prompt`、`--session-id`。
  - 会话记录在 `<配置目录>/projects/<工作目录>/<会话>.jsonl`。2.1.336 一个内容块记一条（思考、正文各一条，同一个 `message.id`），每一条都带着整条消息的 `stop_reason`。带着 `stop_reason` 而且有正文（或者工具调用）的那一条才算答完，只有思考的那一条不算；记下 `system` 的 `turn_duration`（这一轮完了）也算。
  - 第三方 API 账号带 `--settings`（地址、`apiKeyHelper`）：key 不进命令行、环境变量。
  - 起之前同步账号的 `.claude.json`，顺带记上信任工作目录。
- **Codex**
  - 参数：
    - `-m` 模型表里这个系列最新的那个，`model_reasoning_effort=low`。
    - `model_instructions_file`：用 `~/.cca/fingerprint/system.md` 换掉它自己的说明。
    - 工作目录事先信任。
    - 关掉这一版认得的工具（`CODEX_OFF`，照 `codex features list`）和几段说明（`CODEX_CONFIG`）；题目不记进 `history.jsonl`。
    - 照常带凭证防护。
  - 会话记录在 `<CODEX_HOME>/sessions/年/月/日/rollout-*.jsonl`，按工作目录和题目认出是哪一份。`task_complete` 就是答完了。
  - 关不掉的 `exec` 用过的回复不算数。
- **agy**
  - 参数：`--gemini_dir=<账号目录>`、`--settings`（挡住 `~/.cca` 里的登录凭证、信任工作目录）、`--model`、`--effort low`、`--prompt-interactive=题目`。
  - 登录存成文件（`AGY_FILE_ENV`），不自动更新。
  - 没有换系统提示、关工具的开关，照常起。
  - 会话记录在 `<账号目录>/antigravity-cli/brain/<对话>/.system_generated/logs/transcript_full.jsonl`，按题目认出是哪一个对话。`PLANNER_RESPONSE` 是 `DONE` 就是答完了。
  - 用过工具的回复不算数。

工作目录是 `~/.cca/fingerprint/work`：cca 自己的空目录，几个账号共用，会话记录和用户自己的项目分开。采样的会话照常算进折合金额和会话用量（那几道题确实用了额度）。

## 结论

**打出分的**（`verdict.rs` 的 `judge`）：
- 参考库里的模型按系列合成几组：
  - 要的那个系列一组
  - 同一家的别的系列各一组
  - 认不出系列的旧型号合成一组
  - 别家的按家分组
- 有校准过的概率时，按组把概率加起来，最大的那一组定结论：

  | 最大的那一组 | 结论 |
  |---|---|
  | 要的那个系列 | `ok` |
  | 同一家更低的系列、旧型号 | `downgraded` |
  | 同一家更高的系列 | `mismatch`（和要的不一样，不算降智） |
  | 别家 | `other_vendor` |

- 系列里的版本不细分：要 Fable、回复像 Fable 5.1 也算正常（维护者说的是系列）。
- 各家系列的先后：
  - Claude：fable > opus > sonnet > haiku
  - GPT：astra > sol > terra > luna
  - Gemini：carbon > neon > argon > hydrogen（只知道 Carbon 在 Neon 上面，别的都当作更低）
- 下面几种情况结论只供参考（`tentative`）：
  - 有效回复不到三份
  - 没有校准过的概率：这时只看第一名
  - 定结论的那一组概率不到 40%

**没打成分的**：
- 有效回复不够是 `unscorable`；数像程序生成的是 `not_model`（这两个是 lm-detector 判的）。
- 一份有效回复都没有时，照最要紧的失败原因（`report.rs` 的 `FAIL_ORDER`）：
  - 没登录：`login`
  - 工具报错用不了、换成了别的模型：`unavailable`（`note` 写「Codex 改用了 …」）。订阅用不了也算这一种：Claude Code 记下的「can't use your Claude subscription, usually because a payment is past due」（会话记录里 `error` 是 `oauth_org_not_allowed`）
  - 额度用完：`limit`
  - 回复前用了工具：`unscorable`
  - 别的：`failed`

**存在哪**：账号目录的 `fingerprint.json`（600）。
- 里面是给人看、给界面的那一份（PROTOCOL 3.6 的 `result`），加上备查的 `detail`：打分细节、每道题的回复、工具记下的模型、用了多久。
- 没检测成的账号不动上次的结果。
- `_gui state` 只读这个文件（`report::state_view`）。

把握只是在参考库收录的模型里比出来的：没收录的（新出的版本、别家的新模型）认不出来。表格的最后一行、App 和手机都会说这一句，并附上参考库的日期。

## 界面
**命令行**：`cca [codex|agy] fingerprint [账号…]`
- 一个系列一行：账号、系列、结论，再接着像什么和把握、仅供参考、有效几份、cca 的说明。跳过的账号一行说为什么。
- 最后一行是参考数据的日期和收录的模型数。
- `--json` 见 PROTOCOL 3.6。一个都没检测成时退出码 1；设了 `CCA_EVENTS` 时，一个账号一条 `fail` 事件。

**Mac App**：账号页「模型检测」一节（`FingerprintSection.swift`）。能检测（`can.fingerprint`）或者检测过才有。
- 标题上是「检测模型」；检测中显示已经等了多久。
- 每个系列一行：结论的标签，后面接 `Texts.fingerprintDetail`。
- 下面写什么时候检测的、参考数据的日期。
- 做完弹一句；有疑似降智、换了别家时用提醒的样子。一个都没检测成时，弹出 cca 说的原因。
- 不定时跑：要几分钟，还用额度。
- 颜色（`Palette.fingerprint`）：
  - 绿：正常
  - 红：疑似降智、换了别家
  - 橙：仅供参考的，和要的不一样、判断不了、额度用完了
  - 灰：别的

**手机**：
- 账号的状态里带两样（remote.md「手机上的账号」）：
  - `fp`：上次的结论，给所有手机
  - `fp_can`：能检测，只给能远程管理的手机
- 账号页「模型检测」（`AccountDetailView` 的 `FingerprintSection`）和 Mac 的说法一样。
- 能远程管理时，点「检测模型」发远程管理的 `fingerprint`（launch.md「远程管理」）：
  - 电脑过 15 秒回 `pending` 以后，手机记下请求的时间，一直显示「电脑正在检测」，直到账号的状态里来了更新的结论（最多 30 分钟，`fingerprintAskFor`）。
  - 隔 15、40、120、240、420 秒各刷新一次。
  - 没检测成时，照电脑上 cca 说的那一句说。
- 不能远程管理的手机，写上在电脑上运行的命令。

## 测试

**单元**（`cargo test`）：
- `fingerprint/tests.rs`：解析数字的用例照 lm-detector 的 `sdk/conformance/parse.json`。
- `verdict.rs`：分组、先后、仅供参考。
- `sample.rs`：三种会话记录、终端查询的回答、「Credits」框和订阅欠费的说法、退出时不会一直等（不理 Ctrl+C 和 SIGTERM、一直往终端里写的进程）。
- `report.rs`。

**和 lm-detector 的打分逐项对**（`analyze.json`）要那一版的数据，仓库里不放：
- 命令：`CCA_FP_CONFORMANCE=<lm-detector>/sdk/conformance CCA_FP_DATA=<目录> cargo test --locked fingerprint`。
- 目录里放 `git show <最后改 analyze.json 的提交>:data/unified_bank.json` 和 `…:data/shared_detector.bin`。
- 2026-12-04 对 64d42271（2026-12-01）那一版：14 个用例都对上了。

**回归 10f3**：
- 假的参考数据（`cca-test fp-data`）：照 lm-detector 的格式造的小参考库，第 i 个模型认除以模型个数余 i 的那一类数。
- 假的 claude / codex / agy 的检测会话（`tests/tool/fake/fp.rs`）：照 `$CCA_T/fp_map` 回答，`fp.log` 记下每道题的参数。
- 测的有：下载、镜像、缓存，三种工具的参数和环境，各种结论，跳过的原因和事件，Ctrl-C，`_gui state`。
- 假 claude 照 Claude Code 2.1.336 的样子记会话记录：思考、正文各一条（都带着 `stop_reason`），最后是 `turn_duration`。
- 「Credits」框：假 claude 的 `credits` / `credits=week` 照 Claude Code 2.1.336 的样子弹框，终端设成原始模式，收到的键在 `fp.log` 记 `FP-KEY`：cca 一个都不该按。
- `--json` 和 state 存进 `$T/guifx`，10h 的 `macos/test.sh` 拿去解码。

**手机那一头**：
- `tests/remote_launch.rs`：远程管理的 `fingerprint` 运行哪条命令。
- `tests/ios_kit.rs`：ccaguest 发 `fingerprint`，账号的状态里的 `fp`、`fp_can`。
- `ios/Tests/KitTests`：解析、清理。

**离线实测**（2026-12-04）：临时 HOME，假接口（Messages API、Responses SSE），用 `fp-sample` 起真的 Claude Code 2.1.336 和 Codex 0.174.0 的交互会话。题目交出去了，回复和实际用的模型都从会话记录里读出来了。

**真账号**（2026-12-05，维护者同意试一次，每种工具一个账号）：
- Codex：Astra、Sol 都正常（把握 100%），各 3/3 有效。
- Antigravity：Carbon 正常（71%）、Neon 正常（47%），各 3/3 有效。这是 agy 的那一半第一次在真的 agy 上跑。
- Claude Code，订阅正常的 Ultra 账号：Fable 正常（95%）、Opus 正常（98%），各 3/3 有效。这个账号第一次跑时，有 4 道题拿到的是空回复：只读到了思考那一条（见上面「三种工具怎么起」），已经改了。
- Claude Code，订阅欠费的 Max 账号：Fable 弹了上面说的「要另外付费」的框；Opus 的题目交出去以后，记下「can't use your Claude subscription … payment is past due」。两个都算用不了这个模型，没有打出分。
- 第一次试 Claude Code 时卡住了：不认识那个框，等到超时以后按了 Ctrl+C（它就换成 Sonnet 交了题目），退出时又没读终端，一直等。这几处都改了，再试一次 17 秒跑完。

## 没核实的
- 真账号上结论准不准。参考库是直接调接口收的，工具的会话多带了它们自己的东西：Claude Code 加了 `--safe-mode` 以后还剩下的、Codex 关不掉的那几段、agy 的整段系统提示。会不会让回复偏开，还没量过。真账号上 Codex、agy 的四个系列都判成了正常（agy 的把握 47%–71%，比 Codex 低）。
- 订阅里带不带 Fable：欠费的那个 Max 账号的框说 Fable 5.2「purchased separately from your plan」，Ultra 账号能直接用。不欠费的 Max 账号怎样，还不知道；要另外付费的话，那种账号的旗舰只能说用不了这个模型。
- 参考库里有没有工具现在给的那几个版本：没有的话，只能比到同系列的旧版本（版本不细分，照样算正常），也可能认错。
