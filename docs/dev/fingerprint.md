# 模型检测（查「降智」）

2026-12-04 维护者要的：「参考 lm-detector 这个项目为每个账号添加指纹检测，检查账号的旗舰模型和次旗舰模型是否出现了 "降智" 行为」。Claude 查 Fable、Opus，
ChatGPT 查 Astra、Sol，Gemini 查 Carbon、Neon。同一天又定了「禁止使用 -p 这种打印模式」：检测的会话都是交互的。

2026-12-05 又定了：
- 每个账号限频率，「所有登录了该账号的设备都共用一个频率限制」：主动检测 2 小时内至多一次，每天 6 点、18 点以后用有空的设备各自动检测一次（先说的每天 6 点一次，同一天改成 12 小时一次）。见「频率」。
- 「对于模型检测的特殊对话，我不希望保留在本地」：问完就删，不进会话用量、折合金额。见「检测完清理」。
- 说明简化、说得自然，「细节不用说这么清楚」。
- 说法是「疑似降智」，不说「有没有被偷偷换成别的模型」；「为 Claude / ChatGPT / Gemini 分别在全局设置中增加一个判断是否正常的阈值, 默认为 60%, 并在最终 GUI 结果中展示比例」。见「结论」「阈值」「界面」。
- 「模型检测的多个账号之间禁止并行，必须要排队，且保持一定的随机时间间隔」：这台设备上一次只检测一个账号，上一个查完随机隔 1～3 分钟再开始下一个。见「排队」。

2026-12-06 维护者问「检测低于阈值的时候，为什么也是黄色，且不显示比例」（那时有效回复不到三份的只看第一名、不说比例，只供参考的画成橙的）：改成有效回复不到三份的也算比例、比阈值，颜色只看结论。见「结论」「界面」。

2026-12-06 又要：「对于非最高级订阅，如果不支持旗舰模型调用，则不再测试，对于 Claude / ChatGPT / Gemini 各自查询官方文档构造一个映射表」。照三家的官方文档列了一张表，套餐不含的模型不再检测。见「套餐和模型」。

2026-12-06 又要：「修改 Claude Code / Codex / Antigravity 状态栏数据格式，如果检测结果出现疑似降智，则往状态栏中增加提醒，否则保持不变。」见「界面」的「状态栏」。

2026-12-07 一条反馈：一次检测里 Opus 的三份回复有一份一行一行写、每行开头标着「RowN:」（先说了一句「Need 322 numbers. I'll produce in rows of ~20, count carefully.」，写了 15 行、290 个数）。lm-detector 读回复时遇到字母就断开，这一份每一段只有二十来个数（至少要 178 个），它不要（打分细节里记的是读出 0 个），三份只用上两份，结论成了「正常 84%，仅供参考」；结果里的 `valid` 却写着 3。去掉行首的标号重算是 97%、不是仅供参考。照它改了三处：没问出检测器用得上的回复的题补问（凑得齐三份才补）；照原样读得出来的不够三份时才用去掉行首标号读得出来的，这样的结论只供参考；`valid` 数的是检测器用上的回复。见「出题」的「补问」、「结论」的「哪几份回复拿去比」。

2026-12-13 维护者要的：「限制模型检测只能在管理员设备上执行，且不能出现多设备同时检测的情况」（4.0.25 起）。Team 给的账号只在那个 Team 的管理员设备上检测，成员设备看管理员设备检测的结论；同一个 Team 里同一时间只有一台设备在检测（不管检测的是哪个账号）。见「谁来检测」「一次只有一台设备」。

四端都有：
- 命令行：`cca [codex|agy] fingerprint [账号…] [--json]`
- Mac App：账号页的「模型检测」
- 手机（iPhone、Android 的 App）：经远程管理请电脑做（`fingerprint`）
- 状态栏：cca 启动的 Claude Code、Codex、Antigravity 会话，疑似降智时最前面提醒一句（终端里、Mac App 和手机接着的远程会话里都看得到）

接口见 PROTOCOL 2.2（账号的 `fingerprint`、`fingerprint_busy`、`can.fingerprint`、`can_why.fingerprint`，`config.fingerprint_threshold`）、3.6；经 Team 共用的记录见 server/README.md 的「模型检测的记录」那一段。

## 做法

[lm-detector](https://github.com/Ikaleio/lm-detector)（MIT）的办法：
- 让模型「随手」写三百来个 1～355 之间的数。数的分布、先后、相邻的差，像指纹一样。
- 参考库收着各个模型照同样的题写的回复：LDA 加 kNN 排序，校准成概率，三份回复一组来比。

cca 照它的 Rust SDK 把打分搬进辅助程序（`cli/src/cmd/fingerprint/` 的 `features`、`ranker`、`codec`、`data`、`analysis`、`challenge`）：
- 许可在同目录的 `LICENSE-lm-detector`；出题的模板 `templates.json` 是原样拷贝。
- 和它的一致性数据逐项对得上（下面「测试」）。
- 采样（`sample.rs`）、回复用不用得上（`reply.rs`）、结论（`verdict.rs`）、结果（`report.rs`）是 cca 自己写的。移植来的那几个文件不为 cca 的需要改：读回复的宽严、补问都在 cca 自己这一层。

**参考数据**（bash 的 `fp_data`）：
1. 照 cca 的规矩用 `retry3 curl`，先要 `bundle.json`。
2. `py fp-parts` 照它说缺哪几块。和缓存的检测器一样时是 `same`，不用下载。
3. 一块块下载。`py fp-pack` 核对 sha256、解压，写成 `~/.cca/fingerprint/data.bin`：u32 小端的 bundle.json 长度、bundle.json、解压好的 `shared_detector.bin`（和 lm-detector 自己的缓存是同一种布局）。

- 来源 `FP_SOURCES`：它的网站 `lm.ikale.io/data/`；连不上时换国内的镜像（jsdmirror 上的 npm 包 `lmfpd-data`）。
- `checked` 的修改时间是上次查新的时间：一天以内不再查。只有一种例外（2026-12-22）：一个账号问完了、打分以前，发现它用的是参考库里还没有的新版本（`py fp-unlisted`，见「没打成分的」），一小时没查过的马上再查一次（一条命令检测几个账号时只看这一回），下载得到就照新的打分。
- 都下载不了时接着用旧的。一份都没有时是 `fp_data`，不起会话。
- `cca restore` 的备份不带 `data.bin`、工作目录和临时目录；各账号的 `fingerprint.json` 照样打包。

**每个账号**（bash 的 `fp_one`）：一个一个来，和这台设备上别处起的检测排一个队（「排队」）。
- 和查用量一样，先挡掉不该问的，记成 `skipped`：
  - 没登录、登录的不是这个账号
  - 出口没核实成、端口不通
  - 出口在受限的地区（`coffee_check region`）
  - 第三方 API 账号还没存 key
- 再像平时起会话一样：`py link`、`py device`（设备标识）、`child_env`（不带继承来的凭证、网关的开关），经账号的端口出去，起辅助程序的 `fp-sample`。
- 做完以后：`py link`、`py sync`（检测的会话问完就删了，不统计折合金额）。
- 一个账号做完了就打分、存下、告诉别的设备（2026-12-24 起，`py fp-store`，`report.rs` 的 `settle`），不等后面的账号。打完分的留在临时目录里（`i.done.json`），最后 `py fp-render` 照它们输出表格、JSON；`fp-store` 没做成的它补做。以前都做完了才一起打分、存下：几个账号要几十分钟，先检测完的别处看不到，后面的被打断了，检测完的也没留下。
- 开头先用 `py fp-gate` 问一遍这次该不该查（「频率」），不该查的不准备出口、不起会话；一个都不该查、参考数据也有的，不下载参考数据。

**出题**（`fp-sample`）：
- 旗舰、次旗舰各出 3 道（`challenge::generate`；`CCA_FP_ASKS` 只给测试用），要的是三份检测器用得上的回复；没问出来的补问（下面「补问」）。
- 一道题一个交互会话：在伪终端里起工具（120×40），题目就是开场白，回复从工具自己的会话记录里读。
- 答完了按两下 Ctrl+C 退出；3 秒还没退就结束它的进程组，再等 5 秒还没退就不等了（伪终端关掉以后系统会收走它）。
- 退出的这一路一直读着终端：工具退出时要把写给终端的交完，没人读就停在退出这一步。2026-12-05 实测，Claude Code 2.1.336 收到 SIGKILL 以后这样停了四十分钟。
- 出了下面这几种情况，不再出这个模型的下一道（`stops`）：登录失效、用不了这个模型、换了模型、额度用完、超时、没起来、被打断。没登录时下一个模型也不问。
- 一道题最多等 4 分钟（`SESSION_MAX`；测试里用 `CCA_FP_WAIT` 改）。起来 45 秒题目还没交出去时，看屏幕上是不是在要登录。
- **补问**（`sample.rs` 的 `more`、`another`）：原定的三道里有没问出检测器用得上的回复的，一道补一道，一个系列最多补 2 道（`EXTRA`），够三份就停。
  - 还凑得齐三份才补：剩下能补的都问出来也不够三份的不补。三道里问出两份的补一道，这一道又没问出来再补一道；问出一份的补两道，补的第一道又没问出来就停（四道）；三道全没问出来的照旧只问三道（回的都是空的、都先用了工具、都出错、每一道都带标号：这个账号眼下多半都这样回，再问只是白占时间、额度，也到不了三份照原样读的）。
  - 算没问出来的：回复检测器不要（`reply::accepted`：它读出来的数不到要的个数的 55%、至少 80 个；每行开头带标号的、写得太少的都是）、回复是空的、回答前用了工具、工具记下一个错误。上面 `stops` 的那几种照旧直接停，不补。
  - 补问的题现出（`generate(1)`），要的个数和这个系列出过的都不一样（lm-detector 一轮里几道题要的个数互不相同）。
  - 时间：补的这一道就算等满 `SESSION_MAX`，这个系列也不能超过三道题的时间（从这个系列的第一道起算）。所以一个账号最长要的时间没变：两个系列 × 3 道 × `SESSION_MAX`，24 分钟；别的设备占着这个账号的时间（`CLAIM_FOR`）、手机等结论的时间（`fingerprintAskFor`）都是 30 分钟，照它定的。
  - 为什么是补问：lm-detector 收录参考库时，遇到它不要的回复（「Too few valid integers」）就是把同一道题再问一次，默认最多 3 次（它的 `cli/sampling.ts` 的 `validateAccepted`、`--max-attempts`）。补问来的回复和参考库是一个口径；它自己的 `fpd detect` 一轮里不补问，少的那一份就按不到三份算。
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
    - `-m` 模型表（`Tool.models`）里这个系列排在最前面的那个，`model_reasoning_effort=low`。2026-12-16 起 Astra 要 `gpt-6.3-astra`（以前是 `gpt-6.2-astra`），Sol 要 `gpt-6.2-sol`。
    - `model_instructions_file`：用 `~/.cca/fingerprint/system.md` 换掉它自己的说明。
    - 工作目录事先信任：`-c projects={"<工作目录>"={trust_level="trusted"}}`（`guard.rs` 的 `trust_arg`）。原来写成 `projects."<工作目录>".trust_level=…`，Codex 0.175.0 的 `-c` 按点拆键、不管引号，遇到路径里的点（`~/.cca`）报 unknown configuration field、退出，出不了题（2026-12-09 改）。
    - 关掉这一版认得的工具（`CODEX_OFF`，照 `codex features list`）和几段说明（`CODEX_CONFIG`）；题目不记进 `history.jsonl`。
    - 照常带凭证防护。算的时候不带信任工作目录的那一项：照没信任过算，只读（和 Codex 0.175.0 以前一样）。Codex 见了信任会让工作目录可写，检测的会话用不着写文件（Claude Code 的检测会话一个工具都没有）。
  - 会话记录在 `<CODEX_HOME>/sessions/年/月/日/rollout-*.jsonl`，按工作目录和题目认出是哪一份。`task_complete` 就是答完了。
  - 关不掉的 `exec` 用过的回复不算数。
- **agy**
  - 参数：`--gemini_dir=<账号目录>`、`--settings`（挡住 `~/.cca` 里的登录凭证、信任工作目录）、`--model`、`--effort low`、`--prompt-interactive=题目`。
  - 登录存成文件（`AGY_FILE_ENV`），不自动更新。
  - 没有换系统提示、关工具的开关，照常起。
  - 会话记录在 `<账号目录>/antigravity-cli/brain/<对话>/.system_generated/logs/transcript_full.jsonl`，按题目认出是哪一个对话。`PLANNER_RESPONSE` 是 `DONE` 就是答完了。
  - 用过工具的回复不算数。

工作目录是 `~/.cca/fingerprint/work`：cca 自己的空目录，几个账号共用，会话记录和用户自己的项目分开。

## 套餐和模型

`plans.rs`。最高一档的套餐（`plan_tier` 是 `premium`：Claude 的 Ultra、ChatGPT 的 Pro 500、Gemini 的 Ultra）照常检测。别的套餐，官方文档说不含、或者要另外付费的那个模型不检测：问了只会是「要另外付费」「用不了这个模型」，白占排队的时间，要另外付费的还可能真的扣钱（Claude Code 在 Pro 上要 Fable 会弹「Fable now runs on usage credits」的框）。

2026-12-06 照官方文档查的（✓ 含在套餐的额度里，付费：要另外付费，✗ 没有；ChatGPT 那一张 2026-12-16 又对过一遍：GPT-6.3 Astra 和以前的 GPT-6.2 Astra 是同几种套餐；Claude 的 Opus 那一栏 2026-12-22 照 Claude Code 的文档又对过一遍：Opus 5.6 和以前的 Opus 5.5 是同几种套餐，Fable 那一栏同一天照「Claude Fable models on your plan」也对过，没变；Gemini 那一张 2026-12-22 也对过：多了 Gemini Helium，各种套餐都有）：

| Claude | Fable 5.2 | Opus 5.6 |
|---|---|---|
| Free | ✗ | ✗（Free 用不了 Claude Code） |
| Pro、Team 的标准席位 | 付费（usage credits） | ✓ |
| Max、Team Premium | ✓（最多每周额度的一半） | ✓ |
| Ultra | ✓（最多每周额度的一半） | ✓ |
| Enterprise、Edu | 看席位、看管理员开没开：照常检测 | 照常检测 |

| ChatGPT | GPT-6.3 Astra | GPT-6.2 Sol |
|---|---|---|
| Free、Go | ✗（只有 GPT-6 Luna） | ✗ |
| Plus、Pro 100 / 200 / 500、Business、Business Premium | ✓ | ✓ |
| Enterprise、Edu | 管理员开了才有：照常检测 | 同左 |

| Gemini | Gemini 4 Carbon | Gemini 4 Neon |
|---|---|---|
| Free、Plus | ✗（只有 Helium、Hydrogen） | ✗ |
| Pro（付费的）、Ultra | ✓ | ✓ |
| Pro 的普通试用 | ✗，可是认不出是不是试用：照常检测 | 同左 |
| Legacy、Standard（Gemini Code Assist 的档位） | 文档没说：照常检测 | 同左 |

来源（2026-12-06 读的）：
- Claude：[Claude Fable models on your plan](https://support.claude.com/en/articles/15424964-claude-fable-models-on-your-plan)、[Plans & pricing](https://claude.com/pricing)、[What is the Ultra plan?](https://support.claude.com/en/articles/17728952-what-is-the-ultra-plan)
- ChatGPT：[Codex pricing](https://learn.chatgpt.com/docs/pricing)（2026-12-16：「GPT-6.3 Astra and GPT-6.2 Sol are available on Plus, Pro, Business, Enterprise, and Edu in ChatGPT on the web, mobile, and desktop, and in the Codex app and CLI」，12-06 写的是 GPT-6.2 Astra；「As GPT-6.3 Astra rolls out, check the model picker or use `/model` in the Codex CLI to see which models you can use」）、[Models](https://learn.chatgpt.com/docs/models)（「On Free and Go plans, choose GPT-6 Luna」）、[ChatGPT Work and Codex](https://help.openai.com/en/articles/20001275-chatgpt-work-and-codex)
- Gemini：[Choose a model](https://antigravity.google/docs/models/)（「Gemini 4 Neon isn’t available on Free and Plus plans」「Gemini 4 Carbon is included on paid Google AI Pro plans」）、[Plans](https://antigravity.google/docs/plans/)

- 套餐和 `_gui state` 的 `plan`、`plan_tier` 一样取：用量缓存里的套餐，没有就用登录身份里的。Claude 照种类和额度档位认（`claude_plan_parts`、`claude_plan_tier`：显示的叫法是官方给的，改了名也认得）；ChatGPT、Gemini 照 cca 显示的叫法（`CODEX_PLANS`、`AGY_TIERS`），叫法改了表跟着改（单元测试查表里的名字 cca 都认得）。
- 表里没有的套餐、认不出的套餐、第三方 API 账号照常检测（不猜）。
- 不检测的那个系列：`verdict` 是 `unavailable`（账号用不了这个模型），`asked` 是 0，`note` 是「Pro 套餐不含 Fable（要另外付费），不检测」「Free 套餐不含 Astra，不检测」，结果里多一项 `not_in_plan`（检测时套餐的叫法，PROTOCOL 3.6）。App、手机照 `note` 说，不用改。
- 两个系列都不含（Claude 的 Free，ChatGPT 的 Free、Go，Gemini 的 Free、Plus）：`fp-sample` 一开始就记下结论、退出，不排队、不占着、不起会话，也不等上一个检测后的间隔（`fp_one` 核实出口那几步在它前面，照旧做）。
- 这样的结论也存下、算一次检测（2 小时内不再主动查，这半天不再自动查），和别的「账号用不了这个模型」一样：不算数的不存，账号页上就看不到为什么没查。
- 套餐改了：下一次检测照新的套餐（自动检测每半天一次）；存着的结论照检测时的说。
- 官方改了套餐、换了模型：照文档改 `PLANS` 和这一节（`.claude/rules/fingerprint.md` 列着）。

## 频率

`limit.rs`。
- 主动检测（命令行、App、手机上点的）：同一个账号 2 小时内最多一次（`MANUAL_GAP`；测试里用 `CCA_FP_GAP` 改）。自动的、主动的、哪台设备上的都算。
- 自动检测：每天 6 点、18 点以后各一次（`AUTO_HOURS`：一个「半天」从这两个钟点起），这半天检测过的（自动、主动都算）不再查。
- 算数的检测：有一个系列不是 `login`、`failed` 就算（`counts`；额度用完的也算，确实问过了）。不算数的不记，不挡下一次。
- 登录了这个账号的设备经 Team 的服务器共用一份记录（op `keys`，server/README.md「模型检测的记录」）：上次算数的检测（时间、设备、自动还是主动、结论）和正在检测的设备。
  - 走哪台服务器照 `route`：Team 给的账号走那个 Team 的。这台设备自己的账号、第三方 API 账号、设备统计关着的（`"presence": false`）只看这台设备上的记录。
  - 解不开时只看这台设备上的。联不上这台设备在的哪个 Team 的服务器时不检测（4.0.25 起，「一次只有一台设备」：不知道别的设备是不是正在检测；以前照这台设备上的查）。
  - 别的设备的结论比这台的新时，拿过来写进账号目录的 `fingerprint.json`（`import`，带着 `by`、`kind`），App、手机上看到的就是那台设备的结论。要检测的时候顺带拿（`fp-gate`、自动检测），平时靠「同步」。
  - 没在这台设备上登录过的账号也写：还没有账号目录的建出来（700，`account_dir`）。问服务器的那一会儿里账号删掉了（不在账号表里了）、`cca restore` 过了（没有 config.json）的不建。
- 设备的名字：Team 里登记的（服务器回的 `me_name`）；没有 Team 的是主机名的第一段（`machine_name`）。
- 一台设备上同一个账号同时只有一个检测：`fp-sample` 拿着账号目录里 `fingerprint.lock` 的锁。`_gui state` 拿共享锁看有没有在查（`fingerprint_busy` 的 `here`）。
- 占着（`claim`），防两台设备同时查：
  1. `fp-sample` 开始时拿锁、问服务器，和这台设备上的记录合起来定该不该查（`decide`）。
  2. 该查的写上自己占着（`CLAIM_FOR`：30 分钟后作废），等 4 秒（`SETTLE`，测试里用 `CCA_FP_SETTLE` 改）再问一次。服务器说最后写的不是自己（`me` 不是 true），就是别的设备同时也来占了，让给它。
  3. 做完（`fp-store`）写上结论、去掉占着；这次不算数的只去掉自己占着的。中途停掉的（Ctrl-C、App 里关掉），`fp-sample` 退出以前就去掉（2026-12-24 起；以前要等 30 分钟作废，这期间别的设备一直说「正在检测」，也查不了）。没写成的在后台接着写（「同步」）。
  4. 看到别的设备占着的记进 `~/.cca/fingerprint/claims.json`（放开了的去掉），`_gui state` 的 `fingerprint_busy` 照它说（过了 `until` 不算）。
- 不该查的记成 `skipped`：
  - `recent`：2 小时内检测过，「11:00 在 mini 上检测过，13:00 以后可以再检测」
  - `done`：自动检测这半天检测过
  - `busy`：「mini 正在检测这个账号」，这台设备上的是「这个账号正在检测」
  - `admin`：「这个账号是「书房组」给的，只在 Team 的管理员设备上检测」（「谁来检测」）
  - `offline`：「连不上「书房组」的同步服务器，不知道别的设备是不是正在检测：不检测」（「一次只有一台设备」）
- 自动检测怎么起（`auto_kick`）：上报进程（设备统计）每 10 分钟（和同步备查的 key 一起，`KEYSHARE_EVERY`）、`cca usage` 查完、会话结束（`py link 账号 cost`）时看一眼，这半天还没查完、30 分钟（`AUTO_RETRY`）以内没来过、电脑不是刚醒来的，在后台起 `cca _fp-auto`（辅助程序的 `fp-auto`）。
  - `fp-auto` 拿着 `auto.lock`（同时只有一个）：先补删（「检测完清理」），再把这台设备上登录着的官方账号问一遍，该查的一种工具起一次 `cca [codex|agy] fingerprint --auto 账号…`。
  - 哪台设备先起、先占住就是哪台查，别的看到它占着、查过了就不查。这台设备上没登录的账号等别的设备查。Team 给的账号只有那个 Team 的管理员设备查（「谁来检测」）。
  - 第三方 API 账号按用量付费：不自动检测。
  - 有别的设备占着的、联不上 Team 的服务器的、成员设备上管理员设备这半天的结论还没拿到的、没检测成等着再试的，30 分钟后再来；都查完了（或者都不该查）记进 `auto.json`（`slot`、`settled`、`tried`、`missed`），这半天不再起。
  - 没检测成的（2026-12-24 起）：起过检测，完了再问一遍还是该查（网断了、工具出错、出口没核实成、登录失效……；有一个系列有结论的算检测成了）。记进 `missed`（`工具:账号目录名` → 试过几次 `n`、什么时候再试 `next`），隔半小时、2 小时、4 小时各再试一次（`AUTO_AGAIN`），还不成就等下一个钟点。每试一次都要问几道题、占额度，所以这台设备上一个账号半天里最多试 4 次；别的设备各算各的，哪台查成了都不再试。以前没检测成也算查完了，要等到下一个钟点。
  - 电脑醒来（开机）不到 5 分钟（`AWAKE_FIRST`，测试里用 `CCA_FP_AWAKE` 改，回归的 `run` 设成 0：刚醒来、刚开机时跑也一样）先不起，只在 macOS 上看（`kern.waketime`）。睡着的 Mac 隔一阵自己醒来几秒到几分钟就又睡了，在那里面开始的，一道题没答完又睡着；`SESSION_MAX` 照钟走过的时间算（睡着的也算），醒来时已经超时。真的碰上了：2026-12-24 早上 6:35 一台 Mac 醒了 11 秒，开始检测，两个系列都没问出来，那时又没有再试，那个账号这半天就没有结论。检测到一半睡着的照样没检测成，靠上一条再试。
  - `CCA_FP_AUTO=off` 时不起：回归、suite、Linux 测试默认关着。没有给用户的开关。

## 同步

2026-12-24 起，`sync.rs`。平时和别的设备对一遍检测结果：一台设备检测完，别的设备几分钟里就看得到，不用等到自己也要检测。

起因：以前只有要检测的时候（`fp-gate`、自动检测）才问服务器。自动检测一天两次，早上问过的设备下一次要到 18 点，中间别的设备检测出来的，最多晚十来个小时才看得到。真的碰上了：一台 Mac 14:19 检测出 Fable、Opus 都正常，也传上去了，另一台到 17 点还写着前一天的「疑似降智」。

**对一轮**（`round`；bash 的 `cca _fp-sync`，辅助程序的 `fp-sync`）：一台服务器一个请求，取回它给的所有账号的记录（这台设备上没登录的也要：账号页上一样看得到结论），挨个比：
- 服务器上的新：`import`，写进 `fingerprint.json`（没在这台设备上登录过的账号先建账号目录：「频率」）。
- 这台设备上的新（检测完那一下没传成）：补传。不补传的：成员设备（「谁来检测」）；这台设备上正在检测、排着队的（检测完它自己传）；别的设备正占着的（会盖掉它占着的；它检测完会传上更新的）。
- 别的设备占着的记进 `claims.json`，放开了的去掉。
- 这台设备占着、其实没在检测的（检测到一半关机、被强制结束）：放开。
- 解不开的（伪造的、更新的 cca 换了写法）：不认，也不去盖掉它。
- 传完再照存着的看一遍：传的这一会儿里刚好检测完一个，它传的可能被这里旧的盖掉了，那就再传一次。

服务器一个请求最多收 64 个账号：`fetch`、`put_all` 照 `COST_BATCH` 分几次。以前全放在一个请求里，一个 Team 的账号超过 64 个时整个被拒，`fp-gate` 说成连不上服务器。

**谁来起**（`sync_kick`，在后台）：

| 什么时候 | 多久一次 |
|---|---|
| Mac App 开着账号页（`cca devices`） | 1 分钟 |
| Mac App 的窗口看得见（总览的「别的设备上在用」，也是 `cca devices`） | 2 分钟；藏起来时 10 分钟；重新打开窗口时马上 |
| 这台设备上有会话在用 Team 的账号（上报进程，`EVERY`） | 3 分钟 |
| 开着远程启动、远程管理的电脑（启动器，`EVERY_IDLE`）：没开着 App、没有会话时，手机上看到的靠它。它一直开着，每一次先重读各个 Team 的配置（`forget_grants`：起来以后才同步下来的、换了的、被移除的） | 10 分钟 |
| `cca ls`、选账号的菜单、`cca usage` 查完、会话结束 | 每一次（`cca ls` 这一次说的还是手里有的，下一次才是新的） |

- 离上一轮不到 45 秒（`GAP`）、这台设备不在哪个 Team 里（设备统计关着也算）、`CCA_FP_AUTO=off` 时不起。同时只有一轮（`sync.lock`）。
- 人走开了（电脑闲着）App 不问设备，也就不起；回来了接着问。
- 检测完那一下没传成（`finish`）：另起一个 `cca _fp-sync retry`，隔 5 秒、20 秒、1 分钟、5 分钟、15 分钟（`AGAIN`）各对一轮，成了为止；都不成的，网通了以后平时的那一轮补上。以前传一次没成就算了，别的设备一直看不到。

**对完**：有变化时手机上账号的状态跟着放一轮（`status_kick`）；App 看着 `fingerprint.json`、`claims.json`（PROTOCOL 1），自己会重新读 `_gui state`。
- `~/.cca/fingerprint/sync.json` 记着 `tried`（上一轮什么时候开始的）、`synced`（上次每台服务器都成了的那一轮）、`failed`（上一轮没问到、没传成的 Team）。「怎么没同步」先看它。
- `CCA_FP_SYNC`（秒）只给测试用：`GAP`、`EVERY_IDLE`、`AGAIN` 都换成它。
- 线上的格式、服务器没动。没升级的设备检测出来的，升级了的照样几分钟里拿到；没升级的还是要检测的时候才拿。

## 谁来检测

2026-12-13 起（4.0.25），`limit.rs` 的 `member_of`。Team 给的账号只在那个 Team 的管理员设备上检测：建 Team 的那台和别的管理员（`cca team admin add` 加的：`team.json` 的 `coadmin`）。成员设备上不检测，管理员设备检测的结论照样经服务器拿过来（「频率」），App、手机上看到的就是那一份。
- 认哪个 Team 照 `route`（和共用的记录走同一台服务器）。只读本机的 Team 文件，不联网；设备统计关着时照样认。
- 不是 Team 给的照常检测：这台设备自己的官方账号、第三方 API 账号（也守「一次只有一台设备」）。
- 成员设备上：
  - `fp-gate`、`fp-sample`：`skipped` 的 `admin`，「这个账号是「书房组」给的，只在 Team 的管理员设备上检测」，`fail` 事件的 `fp_admin`；不排队、不占，套餐不含的结论也不记（等管理员设备的）。排着队的时候成了成员的：排到了以后 `claim` 再认一次，也是 `admin`。
  - `_gui state`：`can.fingerprint` 是 false，`can_why.fingerprint` 是 `team_admin`。给手机的状态里没有 `fp_can`，有 `fp_why: "admin"`（给所有手机）。
  - 自动检测（`fp-auto`）不查这些账号；管理员设备这半天的结论还没拿到时，30 分钟后再来拿（`Gate::Admin` 的 `fresh`；平时「同步」先拿到）。
- Mac App、手机：这种账号也有「模型检测」一节，「检测模型」灰着（手机上没有），写上「这个账号是「书房组」给的，只在 Team 的管理员设备上检测，结论经 Team 同步过来。」（`fingerprintAdmin`，三个 App 一字不差；不知道 Team 的名字时写「这个账号是 Team 给的，…」）。还没检测过时接在「还没检测过。」后面，检测过的放在最下面那一行下面。
- 4.0.24 及以前的 cca 不守这一条：成员设备升级以前照样检测。

## 一次只有一台设备

2026-12-13 起（4.0.25），`lease.rs`。同一个 Team 里的设备同一时间最多一台在检测：检测的是哪个账号、哪种工具、是不是 Team 给的、自动还是主动的都一样（这台设备上的那一层是「排队」）。
- 每个 Team 的服务器上一份「正在检测」的记录：op `keys`，格式、密钥、认证和账号的那一份一样（server/README.md「模型检测的记录」），只用 `claim`；编号是 `presence_aid(盐, "cca-fp-v1", "fleet")`，和账号的碰不上。
- `fp-sample` 排到了这台设备、隔够了（「排队」）以后拿（`take`）：
  1. 问这台设备在的每个 Team 的服务器（`hubs`）：有别的设备占着、没过时候（`CLAIM_FOR`）的，接着排队等它，账号的锁文件里记上等的是哪台（`wait_by`），隔 20 秒左右（`WAIT`，上下随机四分之一）再看。
  2. 都没有：每台上写上自己占着，等 4 秒（`SETTLE`）再问，每台都说最后写的是自己才算拿到；有一台不是（别的设备同时来了）：放开自己写的，随机隔 5 秒左右（`RETRY`）从头来。
  3. 拿到了再占住这个账号（「频率」的 `claim`）；题问完就放开（`Lease` 的 drop：最后写的还是自己时写上不占着）。被杀掉、没放开的，过了 `CLAIM_FOR` 不算数。
- 一台设备在几个 Team 里：每个都要拿到（它检测的时候，这几个 Team 里别的设备都不检测）。
- 联不上哪个 Team 的服务器：隔 5 秒再试，3 次（`TRIES`）都不行就不检测：`skipped` 的 `offline`，「连不上「书房组」的同步服务器，不知道别的设备是不是正在检测：不检测」，`fail` 事件的 `fp_offline`。`fp-gate`、自动检测问的时候顺带问这一份，问不到的也说 `offline`。
- 没有 Team、设备统计关着（`"presence": false`：`hubs` 是空的）的设备没有要拿的，只守这台设备上的排队。
- 等着的时候：`_gui state` 的 `fingerprint_busy` 还是 `queued`，多一个 `wait_by`（PROTOCOL 2.2；给手机的 `fpb.wait_by`）。App、手机说「排队等待检测：mini 正在检测（同一个 Team 里一次只有一台设备检测）…」（`fingerprintBusy`）。终端里开始前说「mini 正在检测模型（同一个 Team 里一次只有一台设备检测），等它检测完再开始」（`py fp-queue` 的第二行）。
- `CCA_FP_WAIT` 只给测试用：改 `WAIT`、`RETRY`。
- 4.0.24 及以前的 cca 不认这一份：别的设备升级以前，和它们同时检测挡不住。

## 检测完清理

`clean.rs`。
- 每道题读到回复以后，删掉工具为这个会话记下的（`Finder::forget`）：
  - Claude Code：共享的 projects 里的会话记录（`<会话>.jsonl` 和同名目录）、history.jsonl 里这一句。
  - Codex：会话记录、session_index.jsonl 里那一行，会话库里这个会话的行（threads 的 id、各表的 thread_id：会话的内容、日志也在库里）。库在 `CODEX_SQLITE_HOME`（cca 设成 `~/.codex`），用系统的 sqlite3 一句一句删：一张表删不了，别的照删。
  - Antigravity：会话库、brain、批注、`cache/last_conversations.json` 里指向它的那一项（都是共享的），账号目录的摘要库里那一行。
- 改的都是共享的文件：jsonl 去掉几行时先写旁边的临时文件，这期间文件没变才换上（`drop_lines`）；没装 sqlite3 的不改库。
- 删掉的记进 `~/.cca/fingerprint/purged.json`（`工具:会话 id`，留 90 天）：统计折合金额、会话用量时不算，删之前已经统计到的也去掉（`cost/sessions.rs` 的 `prune`）。工作目录下的会话也不算：Claude Code 照工作目录起名的那个 projects 目录不读，Codex 的 `session_meta` 里工作目录是它的不算。
- 补删（`sweep`）：3.9.17 检测完不删；被打断的（Ctrl-C、关机）也会漏删。`fp-sample` 结束时、自动检测开始时扫一遍：工作目录下的 Claude Code、Codex 会话，各 agy 账号摘要库里工作目录的对话、「最近的会话」里的那一个。
  - 有检测在跑（拿着 `sample.lock` 的共享锁）时不扫：它们的会话还要读。
  - 上次扫的时间在 `swept`：扫过的只看近 3 天的 Codex 会话记录，没扫过的从 2026-12-04 看起。
- 用掉的额度照样算在 5 小时、每周的用量里（那是厂商算的）。

## 结论

**哪几份回复拿去比**（`reply.rs` 的 `pick`，`report.rs` 的 `model_result` 照它交给 `analyze_outputs`；一组最多三份。这一段和「出题」的「补问」的成对修改在 `.claude/rules/fingerprint-replies.md`）：
- lm-detector 读回复（`features.rs` 的 `parse_numbers`）：取最长的一段 1～355 的数，两个数之间有字母就断开；读出来的不到要的个数的 55%（至少 80 个）的回复它不要（`analyze_outputs` 把它当成空的）。`reply::accepted` 是同一个口径，采样（补不补问）和打分都用它。
- 它照原样要的回复先用，照出题的先后取三份，一个字不改地交给它：参考库收的就是它读出来的那些。
- 不够三份（补问以后还不够，或者再补也凑不齐、没补）时，才拿去掉行首标号以后它要的补上（`reply::unlabeled`）：
  - 行首的标号是一行里第一个冒号（`:`、`：`）以前有字母的那一段：「Row1:」「Row 2 (21-40):」「第 3 行：」「3行目：」。按里面的字母认是哪一种，要在两行以上的开头出现，出现得最多的那一种才算。
  - 只留带着那种标号的行里冒号后面的那一段。别的行（开场白、小结、空行，只出现一次的「Total: 322」）整行不要，标号后面还带着字母的行（「Row1: 12, 45（共 20 个）」）也不要：里面的数不是模型选的那一串。
  - 认不出这样的标号、去掉以后还是不够数的，照旧不要。
  - 用上了这样的回复，比出来的结论只供参考（`tentative`）：参考库里没有这样读出来的回复。存着的回复（`detail` 里）还是模型写的原样。
- `valid` 是检测器用上了几份（`analysis.used_outputs`），`asked` 是问了几道（补问的也算）。4.0.9 及以前 `valid` 数的是答出来的（不是空白的）回复，检测器不要的也算了进去：反馈里那一次写着 3，其实只用上 2 份。
- 一份它要的都没有时，照旧把答出来的交给它（最多三份），结论是有效的回答不够。

**打出分的**（`verdict.rs` 的 `judge`）：
- 参考库里的模型按系列合成几组：
  - 要的那个系列一组
  - 同一家的别的系列各一组
  - 认不出系列的旧型号合成一组
  - 别家的按家分组
- 要的那个系列那一组的概率加起来是「回答像要的模型的比例」（`share`），四舍五入到百分之几和阈值比（「阈值」，默认 60%）：

  | 比例 | 除了要的系列，概率最大的那一组 | 结论 |
  |---|---|---|
  | 不低于阈值 | （不看） | `ok` |
  | 低于阈值 | 同一家更高的系列 | `mismatch`（和要的不一样，不算降智） |
  | 低于阈值 | 同一家更低的系列、旧型号、别家 | `downgraded`（疑似降智） |

- 概率从哪来：
  - 三份有效回复：打分时校准过的（lm-detector 的闭集概率）
  - 一两份有效回复：lm-detector 不给概率（`analysis.rs` 照它，一致性测试逐项对），`verdict.rs` 照参考数据校准用的同一个温度（`data.calibration` 的 `tau`）把这几份的排序分换成概率（`ranker::calibrate`），一样算比例、比阈值。4.0.0 及以前这时只看第一名、不说比例
  - 参考数据的校准和检测器对不上（没有温度）：只看第一名，它那一组是要的系列 `ok`，更高的系列 `mismatch`，别的 `downgraded`；没有比例，不管阈值
- `other_vendor`（像别家的模型）是 3.9.19 及以前单列的：现在像别家的也算疑似降智，不再记它；以前记下的照样认，说成「疑似降智」。
- 两边最像的那一组都存着（`own`：要的系列；`alt`：除了它概率最大的，带着 `dir`：`higher`、`lower`、`other`）。结论照哪一边说 `like`、`confidence`、`top`：正常的说要的系列，别的说 `alt`。

- 系列里的版本不细分：要 Fable、回复像 Fable 5.1 也算正常（维护者说的是系列）。
- 各家系列的先后：
  - Claude：fable > opus > sonnet > haiku
  - GPT：astra > sol > terra > luna
  - Gemini：carbon > neon > argon > helium > hydrogen（只知道 Carbon 在 Neon 上面，别的都当作更低）
- 下面几种情况结论只供参考（`tentative`：说明里接「，仅供参考」，颜色照结论）：
  - 有效回复不到三份（比例是照温度从这几份换算的）
  - 没有概率：这时只看第一名
  - 概率最大的那一组不到 40%
  - 用上了去掉行首标号才读得出来的回复（上面「哪几份回复拿去比」；`report.rs` 记的，`verdict.rs` 不管）

**没打成分的**：
- 有效回复不够是 `unscorable`；数像程序生成的是 `not_model`（这两个是 lm-detector 判的）。
- 账号用的是参考库里还没有的新版本、照同系列的旧版本比又不正常时，也是 `unscorable`，`note` 写「参考数据里还没有 claude-opus-5-6」（2026-12-22）：新版本写出来的数和旧版本不一样，分不出是新版本，还是被换成了差的模型。比出来正常的照样是 `ok`。
  - 哪个版本照工具记下的模型名（`served`）认，和参考库收录的同系列的比版本号（`verdict.rs` 的 `version_of`、`listed`）；没记下名字、名字里读不出版本的（第三方 API 账号自己的模型名）照旧比。打分细节照样留在 `detail`。
  - 参考库收录新版本通常比模型出来晚不了几天，可是缓存一天才查一次新：这时马上再查一次（「参考数据」）。
  - 和别的 `unscorable` 一样算一次检测，不进总览、状态栏的提醒；存着的旧结论不重判，下一次检测换掉它。
  - 起因：2026-12-21 的 Claude Code 2.1.354 把 `opus` 换成了 Opus 5.6，缓存的参考数据是 12-18 的，12-22 早上自动检测的四个 Claude 账号的 Opus 全成了「和要的不一样」（比例 0.2%～43%），Fable 都正常。
- 一份有效回复都没有时，照最要紧的失败原因（`report.rs` 的 `FAIL_ORDER`）：
  - 没登录：`login`
  - 工具报错用不了、换成了别的模型：`unavailable`（`note` 写「Codex 改用了 …」）。订阅用不了也算这一种：Claude Code 记下的「can't use your Claude subscription, usually because a payment is past due」（会话记录里 `error` 是 `oauth_org_not_allowed`）。套餐不含、没有问的也是这一种（见「套餐和模型」）
  - 额度用完：`limit`
  - 回复前用了工具：`unscorable`
  - 回复是空的（工具记下这一轮完了，可是一个字都没有：真账号上 ChatGPT 的 Free 账号就是这样，Codex 连模型都没记下）：`unscorable`，`note` 写「回复是空的」，屏幕上最后的字留在这道题的 `detail` 里备查。空白的回复不算有效回复（4.0.0 及以前算，结果是「有效的回答不够」）；不停下，三道照样问完（同回复前用了工具；三道全是这样的不补问）。算判断不了而不是没检测成：算一次检测，不然自动检测每半小时又来一遍，照样是空的
  - 别的：`failed`

**存在哪**：账号目录的 `fingerprint.json`（600）。
- 里面是给人看、给界面的那一份（PROTOCOL 3.6 的 `result`），加上备查的 `detail`：打分细节、每道题的回复、工具记下的模型、用了多久。
- `detail` 里每道题还记着检测器怎么读的（`report.rs` 的 `read_samples`）：答出来的有 `numbers`（它照原样读得出几个数）、`minimum`（这道题至少要几个），每道题有 `used`（用没用上），去掉了行首标号才用上的多一项 `unlabeled`。检测的会话问完就删了，一次检测为什么补问、为什么只供参考，事后只能从这里看。打分细节的 `diagnostics` 只有交给检测器的那几份（最多三份，照交过去的先后，不是第几道题）：有它要的回复时，它不要的不交给它，那里就没有。4.0.9 及以前答出来的都交给它，它不要的在那里记的是 0 个数（`analyze_outputs` 打分以前就把不够数的当成空的了：反馈里看到的 `parsed_numbers = 0` 就是这么来的；现在一份它要的都没有时也是这样），它实际读出几个看 `numbers`。
- 没检测成的账号不动上次的结果。
- `_gui state` 只读这个文件（`report::state_view`）。

把握只是在参考库收录的模型里比出来的：没收录的（新出的版本、别家的新模型）认不出来。表格的最后一行写着参考数据的日期和收录了几个模型；App 和手机不再说这一句（2026-12-05 说明简化了）。

## 阈值

`threshold.rs`。回答像要的模型的比例不到阈值算疑似降智。
- 每种工具一个（Claude、ChatGPT、Gemini），1～99 的整数，默认 60。存在 config.json 的 `fp_threshold`（`{"claude": 70}`：默认的不写，全是默认的去掉这一项）。
- 改的地方：
  - 命令行：`cca [codex|agy] fingerprint threshold [百分比 | default]`；不带参数说现在是多少、怎么改。不认得的值（不在 1～99、不是整数）退出码 1，说能设哪些。
  - Mac App：设置里的「模型检测」，每种工具一个下拉（30%～95%，5 一档，`choices`；终端里改成了别的数时也列着它）。
  - 手机：那台电脑名字右边的「⋯」里「模型检测的阈值」，每种工具一个子菜单（Android 在同一个菜单里换一层；远程管理的 `fp_threshold`，launch.md「远程管理」；只列这台手机看得到账号的工具）。
- 改了以后已有的结果也照新的阈值说，不用再检测：`fingerprint.json` 存着比例和两边的细节，`_gui state`、`--json`、给手机的 `fp` 读的时候照现在的阈值重新下结论（`report.rs` 的 `view_of` → `rejudge`）。存着的文件不改。经 Team 拿到的别的设备的结论也照这台设备的阈值说。改完马上放一轮手机上的账号的状态（`status_kick`）。
- 存着的结论没有比例的（`upgrade`）：3.9.19 以前存的，和 3.9.20～4.0.0 存的有效回复不到三份的。这台设备上检测的（有打分细节）照细节重新算，有效回复不到三份的要温度（`tau_for`）：先找同一次检测里打出分的系列记下的（打分细节的 `calibration.tau`），没有时读这台设备缓存的参考数据的开头（`data::cached_calibration`，同一份参考数据才用：`data.sha256` 对得上；一次 `_gui state` 只读一次）；别的设备检测的，正常的把把握当比例（3.9.19 以前正常的把握就是要的系列那一组的概率），别的照存着的说、不显示比例。
- 界面拿到的：`_gui state` 的 `config.fingerprint_threshold`（PROTOCOL 2.2：默认的、范围、给选的、三种工具现在的）；手机经账号的状态拿到同一份（`fp_threshold`，remote.md「手机上的账号」）。每个系列的结果里也带着下结论用的 `threshold`。

## 排队

`queue.rs`。这台设备上一次只检测一个账号：三种工具的、自动和主动的、终端里和 App、手机上点的都排一个队，先来的先查。
- `cca [codex|agy] fingerprint 账号…` 一个一个检测（以前同时两个）。几条命令、App、手机、自动检测同时来的，在 `fp-sample` 里排：
  1. 先拿账号的 `fingerprint.lock`（同一个账号不会排两次），锁文件里记上在排队：`_gui state` 的 `fingerprint_busy` 带 `queued`，App、手机说「排队等待检测（一次只检测一个账号）…」，「检测模型」灰着，再检测这个账号说「这个账号在排队等着检测」（`fp_busy`）。
  2. 在 `~/.cca/fingerprint/queue/` 领一个号（开始排队的时间和进程号，进程拿着它的锁：进程没了号就作废，看到的顺手删掉），排到最前面、拿到 `queue.lock` 才往下走。
  3. 上一个真的问了的检测结束以后随机隔 1～3 分钟（`PAUSE`；`queue.json` 的 `next`）。
  4. 等同一个 Team 里别的设备检测完（「一次只有一台设备」），再问一遍该不该查（「频率」：排队的时候别的设备可能查过了，这时不起会话）。4.0.24 及以前先问该不该查、再隔那一会儿。
  5. 查完放开 `queue.lock`：这次起了会话的才让下一个隔一会儿，排到了却不该查的不耽误后面的。
- 排着的时候按 Ctrl-C（App 里关掉、结束进程也一样）：不等了，号作废，退出码 130。
- 查着的时候按 Ctrl-C：停掉后台的检测，等 `fp-sample` 结束它起的会话、写完结果退出了，再删这次的临时目录 `run.*`（bash 的 `stop_jobs`，最多等 5 秒左右），退出码 130。以前只发信号不等，`fp-sample` 收尾时往临时目录里写的赶上删的那一刻，目录就留下了（2026-12-16 回归在机器忙的时候碰上过一次）
- 终端里开始前说「正在检测模型：2 个账号一个一个来，每个要几分钟，中间随机隔一会儿」；前面有别的检测时再说「这台设备上还有 1 个模型检测在做或排着队，排在它们后面」（`py fp-queue`）。
- 远程管理的 `fingerprint` 不占着远程管理（`remote-manage-run --free`）：排着、查着的时候手机上别的管理照样能做（3.9.19 回 `running`）。
- App 等一次检测最多 6 小时（`CcaCommand` 的超时：排在几个账号后面要等好一阵），手机看账号的状态里的 `fpb`，排着队时照样说「排队等待检测」。
- `CCA_FP_PAUSE`（「最短-最长」或者一个秒数）只给测试用：回归的 `run`、suite 的设备、Linux 测试设成 0，回归 10f3 查间隔的用例设 2。
- `~/.cca/fingerprint/queue`、`queue.json` 不进 `cca restore` 的备份（`queue.lock` 是空文件，随它）。

## 界面
**命令行**：`cca [codex|agy] fingerprint [账号…]`
- 一个系列一行：账号、系列、结论和比例（「正常 92%」「疑似降智 22%」，`verdict_label`；没有比例的旧结论只写结论），后面是 `model_line`：正常的「像 Claude Fable 5.2」（参考库里最像的那个模型），不正常的「阈值 60%，另有 78% 像 Claude Sonnet 5.5」（除了要的系列最像的那一组的概率、组里最像的模型），只供参考的接「，仅供参考」；没比出来的是 cca 的说明（「回答前用了工具」「有效的回答不够」……）。跳过的账号一行说为什么，2 小时内检测过的说那一句（「11:00 在 mini 上检测过，13:00 以后可以再检测」），排着队的说「这个账号在排队等着检测」。
- 最后两行：「参考数据 2026-11-20（lm-detector，N 个模型）」「百分比是回答像要的模型的比例，不到 60% 算疑似降智（cca fingerprint threshold 改）」。
- `--json` 见 PROTOCOL 3.6。一个都没检测成时退出码 1；设了 `CCA_EVENTS` 时，一个账号一条 `fail` 事件。

**Mac App**：账号页「模型检测」一节（`FingerprintSection.swift`）。能检测（`can.fingerprint`）、检测过，或者只在管理员设备上检测（`can_why.fingerprint` 是 `team_admin`）时才有。
- 标题上是「检测模型」：正在检测、排着队（`fingerprint_busy`）、2 小时内检测过（`next_epoch` 还没到）时灰着，提示说为什么（`Texts.fingerprintWait`）；排着队时按钮写「排队中…」。
- 正在检测时一行「正在检测（已 3 分钟）…」，别的设备在检测的前面写上是哪台；排着队的「排队等待检测（一次只检测一个账号）…」，在等同一个 Team 里别的设备的「排队等待检测：mini 正在检测（同一个 Team 里一次只有一台设备检测）…」（`wait_by`；`Texts.fingerprintBusy`）。
- Team 给的账号、这台 Mac 是那个 Team 的成员（`team_admin`）：「检测模型」灰着，提示、最下面（没检测过时接在「还没检测过。」后面）说「这个账号是「书房组」给的，只在 Team 的管理员设备上检测，结论经 Team 同步过来。」（`Texts.fingerprintAdmin`，「谁来检测」）。
- 每个系列一行：结论和比例的标签（`Texts.fingerprintLabel`，「疑似降智 22%」），后面是 `Texts.fingerprintDetail`（同终端里的那一句）。
- 下面一行：「百分比是回答像要的模型的比例，不到 60% 算疑似降智（在设置里改）」（`Texts.fingerprintScale`：有比例时才有）。
- 最下面：「3 分钟前在 mini 上检测，13:00 以后可以再检测」，自动检测的写「自动检测」（`Texts.fingerprintFooter`）。
- 还没检测过：「看看 Fable、Opus 是否疑似降智（回答像要的模型的比例不到 60% 算）。每天自动查两次，也可以手动查；一次要几分钟，会用掉一点额度。」（`Texts.fingerprintAbout`；第三方 API 账号不说自动查的那半句）。
- 做完弹一句（「模型检测：Fable 正常 92% · Opus 疑似降智 22%」）；有疑似降智时用提醒的样子。没检测的（刚检测过、正在检测）弹 cca 说的那一句（`skipped.text`），一个都没检测成时弹 cca 说的原因。
- 设置里的「模型检测」：Claude、ChatGPT、Gemini 的阈值各一个下拉（只列 App 里显示的工具），下面一句说阈值是什么（`Texts.fingerprintThresholdCaption`）；选了运行 `cca [codex|agy] fingerprint threshold 百分比`，做完再读一次 `state`。
- App 不定时跑：自动检测是 cca 自己做的。
- 颜色（`Palette.fingerprint`，只看结论：只供参考的也一样，4.0.0 及以前的 App 把它画成橙的）：
  - 绿：正常
  - 红：疑似降智（以前记下的「像别家的模型」也是）
  - 橙：和要的不一样、判断不了、额度用完了
  - 灰：别的

**状态栏**（cost.md「状态栏里的本次金额」的「模型检测的提醒」）：cca 启动的会话里，cca 的那一段最前面提醒一句上次检测照现在的阈值是疑似降智的系列：「Opus 疑似降智」，几个系列是「Fable、Opus 疑似降智」（不带比例）。
- Claude Code、Antigravity 的是红的（设了 `NO_COLOR` 时不上色），Codex 0.173 起的底栏也是红的（0.172 和后面那一段同一个颜色）。
- 没有疑似降智的、没检测过时和以前一样；重新检测了、改了阈值，下一次刷新就照新的。
- 用户自己配了状态栏的工具没有 cca 的那一段，也就没有提醒；状态栏的开关（`cca cost line`）关着时也没有。
- 终端里、Mac App 和手机接着的远程会话里看到的是同一个（远程会话传的就是终端），App、手机不另做。

**手机**：
- 账号的状态里带这几样（remote.md「手机上的账号」）：
  - `fp`：上次的结论（带着在哪台设备上、是不是自动的、几点以后能再检测：`by`、`auto`、`next`；每个系列的比例 `share`、阈值 `threshold`），给所有手机
  - `fp_can`：能检测，只给能远程管理的手机
  - `fpb`：正在检测、排着队（哪台设备、从什么时候、`queued`、在等哪台设备 `wait_by`），给所有手机
  - `fp_why`：不能检测的原因，现在只有 `admin`（Team 给的账号、那台电脑是成员：「谁来检测」），给所有手机
  - 那台电脑的 `fp_threshold`（三种工具的阈值、给选的），给所有手机
- 账号页「模型检测」（iPhone `AccountDetailView` 的 `FingerprintSection`，Android `AccountDetail.kt` 的同名一块）和 Mac 的说法、颜色一样（标签带比例、百分比是什么那一行、排着队）；百分比那一行能远程管理时说「可在电脑名字右边的「⋯」里改」，不能时说「在电脑上的 cca 设置里改」。正在检测、排着队、`next` 还没到时「检测模型」灰着。`fp_why` 是 `admin` 的也有这一节，没有「检测模型」，说只在管理员设备上检测（`fingerprintAdmin`，和 Mac 一字不差）。
- 能远程管理时，电脑名字右边的「⋯」里有「模型检测的阈值」（「阈值」）。
- 能远程管理时，点「检测模型」发远程管理的 `fingerprint`（launch.md「远程管理」）：
  - 电脑过 15 秒回 `pending` 以后，手机记下请求的时间，显示「正在检测」，直到账号的状态里来了更新的结论（最多 30 分钟，`fingerprintAskFor`）。请了 5 分钟以后电脑封的状态里既没在检测、也没有新的结论，就当这次没检测（`fingerprintStartIn`：同一时刻别的设备先占住了这一类）。
  - 隔 15、40、120、240、420 秒各刷新一次。
  - 没检测的照电脑上 cca 说的那一句说：`fp_recent`、`fp_busy`、`fp_admin`、`fp_offline` 直接说那一句（和 Mac 的提示一样），别的前面加「这次没有检测：」。
- 不能远程管理的手机，写上在电脑上点「检测模型」或运行的命令。

**总览**：账号的总览里，上次检测的结论和用量放在一起，四端一个口径、一个说法（「Fable 正常 92%」）。成对修改在 `.claude/rules/overview.md`。
- 放哪些：比出了结论的系列（正常、疑似降智、和要的不一样；照现在的阈值说，带着比例）。没比出来的（账号用不了这个模型、额度用完了、没登录、判断不了、没检测成）不放：那是检测那一刻的事（留着的「额度用完了」会让人以为现在还是，Pro 的账号每个都会多一句「账号用不了这个模型」），只在账号页、`cca fingerprint` 的表格里说。没检测过的账号什么都不多。
- 登录有问题时不放：那时只说登录的事。App 和手机是没登录、登错号、登录失效；终端里是状态那一格不是「已登录」的官方账号（那一格只有已登录、未登录、邮箱不符三种）。
- 不用新的数据：Mac 取 `_gui state` 里账号的 `fingerprint`，手机取账号的状态里的 `fp`，接口没变。旧版 cca、旧版的宿主不给这两样时就没有这一行。
- 命令行：`cca [codex|agy] ls` 和选账号的菜单（同一份 `py rows`：`accounts.rs` 的 `cmd_rows`、`menu_lines`，结论取 `report.rs` 的 `glance`）。
  - 在用量那一格后面：「Fable 正常 92% · Opus 疑似降智 22%」。不上色（方向键的菜单自己画行）。
  - 一行放得下才放（宽度是 `term_cols` 给的）：放不下全部时只说不正常的（疑似降智、和要的不一样：`Glance.odd`），都正常的不说（原有的内容不挤掉）；不正常的再放不下，和别的行一样从右边截断。
  - 有结论的行把用量那一格补齐（最多 `USED_PAD` 32 列：再长的用量不截），各行的结论上下对齐；一行都没有用量时不留这一格。一个账号都没有结论时，输出和以前一个字节都不差。
- Mac App（`OfficePage.swift` 的 `DeskCheckMark`，取 `Employee.checked`）：卡片上在用量的小条下面，紧凑的一行里在状态那一句下面。
  - 一个系列一句，前面的小圆点是结论的颜色（`Palette.fingerprint`），字是灰的；几个系列排成一行，放不下时一个系列一行。
  - 鼠标指着：一个系列一行，带着账号页那一行后面的说明，最后是什么时候在哪台设备上检测的（`Texts.fingerprintGlanceHelp`：总览里不写时间，旧的结论在这里看得出来）。
  - 整张卡片的悬停提示、读屏念的那一句最后是「模型检测：Fable 正常 92% · Opus 疑似降智 22%」（`Texts.deskLabel`）。
- iPhone、Android（`AccountsView.swift`、`Overview.kt` 的 `DeskCheckMark`，取 `AccountMood.checked`）：一样的两处，紧凑的一行里在小标记那一行下面；手机上的卡片窄，通常一个系列一行。读屏念的整句最后也是「模型检测：…」。
- 提示卡片（三个 App 的 `cardsTip`、`compactTip`）各多一句：「用量下面（紧凑的是：状态下面）是上次模型检测的结论：绿点表示正常，红点表示疑似降智。」
- 没有改的：Mac 的侧栏和菜单栏面板、手机的小组件（地方小，只放用量）、`cca usage` 的表格。

## 测试

**单元**（`cargo test`）：
- `fingerprint/tests.rs`：解析数字的用例照 lm-detector 的 `sdk/conformance/parse.json`。
- `verdict.rs`：分组、先后、仅供参考；有效回复不到三份照温度算比例、比阈值，没有温度时只看第一名。
- `sample.rs`：三种会话记录、终端查询的回答、「Credits」框和订阅欠费的说法、退出时不会一直等（不理 Ctrl+C 和 SIGTERM、一直往终端里写的进程）、空回复（Codex 记下这一轮完了却没有回复、Claude Code 记下空的正文）不算有效回复；补问（`questions_without_a_usable_reply_are_asked_again`：够三份就停、最多补两道、凑不齐三份的不补——每一道问没问出来的 32 种情形挨个算，一道都不白问；一个系列不超过三道题的时间，一个账号最长要的时间比 `CLAIM_FOR` 短，补问的题要的个数不重复）。
- `reply.rs`：检测器要不要一份回复（55%、至少 80 个；照反馈里的样子造的回复它读出 21 个）；去掉行首标号（各种写法和文字的标号，开场白、小结、带说明的行不留，两种标号取多的，没有标号的不动）；随机造的三百份带标号的回复，去掉以后读出来的和写进去的一个不差（`any_labeled_reply_gives_back_its_numbers`）；挑回复的先后（照原样要的先用，不够才用去掉标号的，最多三份）。
- `report.rs` 的 `details_say_how_each_reply_was_read`：`valid` 数的是用上的；细节里每道题的 `numbers`、`minimum`、`used`、`unlabeled`，回复留着原样。
- `plans.rs`：三家的表（Pro、Team 的 Fable 要另外付费，Free、Go、Plus 两个都没有，Enterprise 这些照常检测），最高一档总是检测，Claude 照种类和额度档位认套餐，表里的名字 cca 都认得。
- `report.rs`：套餐不含、没有问的系列（`not_in_plan`）说成账号用不了这个模型，说明里说是哪个套餐不含。
- `limit.rs`：半天从几点起、该不该查（`decide`）、算不算数、记录封好解开（别的账号的编号解不开）；没检测成的再试（`a_failed_automatic_check_is_tried_again`：一直不成的隔半小时、2 小时、4 小时，一共 4 次，都在这半天里；有结论了不再记；没起过检测的不算次数，起过了没有结论的都算）；这台 Mac 醒着多久了从上次醒来算。
- `lease.rs`：「正在检测」那一份的编号和账号的碰不上、没有盐时算不出来，谁占着算数（别的设备的、自己上次没放开的、过了时候的、放开了的），等的时间上下随机。
- `sync.rs`：这台设备往服务器上放什么（这台的新、一样新、服务器上的新、别的设备占着的、自己没放开的），两轮之间隔多久（钟往回拨过的照样对）。
- `status.rs`：给手机的 `fp` 带 `by`、`auto`、`next`，比例到 0.01、阈值是整数（不在范围里的不给）；正在检测的 `fpb` 带 `queued`，排着队时带 `wait_by`；`fp_why` 给所有手机，只有 `admin`（`admin_only_fingerprints_told_to_every_phone`）；那台电脑的 `fp_threshold`。
- `threshold.rs`：认得的写法（`70`、`70%`、`default`），config.json 里不像样的照默认。
- `queue.rs`：隔多久的范围（`CCA_FP_PAUSE`）。
- `report.rs` 的 `verdicts_follow_the_threshold_when_read`：阈值改严、改松以后照新的说，存着的不动；3.9.19 以前存的照把握或打分细节算出比例；4.0.0 及以前存的有效回复不到三份的照同一次检测记下的温度补上，没有温度时照存着的说。
- `ops.rs`：远程管理的 `fp_threshold`（工具、1～99）。
- 状态栏的提醒：`report.rs` 的 `suspects_follow_the_threshold`、`cost/fmt.rs` 的 `suspect_note_goes_first`、`meter/codex_line.rs` 的 `footer_with_a_suspect_note`、`suspect_note_follows_the_file`；回归在 10f、10f2、10g2 的状态栏那几条后面（cost.md「状态栏里的本次金额」）。
- 总览里的那一格：`report.rs` 的 `the_overview_cell_holds_the_verdicts`（放哪些、照阈值说、没有比例的旧结论、不像样的文件）；`accounts.rs` 的 `menu_rows_carry_the_last_model_check`（没有结论时和以前一样；宽的终端里对齐；放不下全部时只说不正常的；都正常的不挤掉原有的内容；截断；一行都没有用量；很长的用量不截）。

**suite**：
- `presence::fingerprint_shared`：真的 Team 服务器、三台设备。一台用 `fp-sample` 占住（工具起不来，一道题也问不了），测试照 server/README.md 独立解开服务器上的那一份核对格式；别的设备说它正在检测、记进 `claims.json`。测试照文档封好检测完的那一份放上去：别的设备说「几点在哪台设备上检测过」、把结论存进 `fingerprint.json`。伪造的不认；最后写的是自己时占着的算自己的；占着的过了时候不算。开头三台都是成员：Team 给的账号 `fp-gate` 说 `admin`、`fp-sample` 不检测也不在服务器上占着，设备自己的账号照常；后面三台改成管理员（`coadmin`）再测上面这些。
- `presence::fingerprint_one_device_at_a_time`：别的设备占着服务器上「正在检测」的那一份时，`fp-queue` 的第二行说它，`fp-gate` 照样是 `go`，`fp-sample` 排着队等它（`_gui state` 的 `fingerprint_busy` 带 `wait_by`、`queued`）；它放开了接着检测，检测完放开（照文档独立解开核对）；服务器连不上时 `fp-gate` 说 `offline`，`fp-sample` 不检测（设备自己的账号也一样）。
- `presence::fingerprint_synced`（「同步」）：两台成员、两台管理员设备，各自起 `fp-sync`，测试照文档独立封好、解开服务器上的那一份。成员里有一台从没登录过这个账号：账号目录建出来（700），账号页上看得到结论，照旧是没登录。没传成的补传，成员设备只拿不传；别的设备开始检测、检测完，`_gui state` 跟着换；占着没放开的自己放开，不替别的设备放；解不开的不去盖掉；补传的那一下这台设备刚好检测完（假的 `curl` 在发出去以前换掉 `fingerprint.json`），服务器上留下的是新的；刚对过的不再问；`cca devices` 到时候了才在后台起一次；连不上的记下 Team 的名字，`fp-sync retry` 等连得上了传上去。
- `presence::fingerprint_stored_at_once`：`fp-store` 存下、传上去、放开占着的，没查成的只放开，跳过的不管；`fp-render` 照存好的说，不再问服务器；连不上时照样存下，在后台起 `_fp-sync retry`。
- `presence::fingerprint_interrupted`：`fp-sample` 问到一半收到 SIGTERM，退出时服务器上占着的已经放开。
- `presence::fingerprint_not_right_after_waking`（只在 macOS 上）：会话结束时，刚醒来不起自动检测，醒着有一会儿了的起。
- `remote_launch::the_launcher_keeps_up_with_the_teams`：启动器起来时 Team 的配置还没同步下来，不对；同步下来了开始对；被移除了不再对。
- `cost_view::detection_sessions_skipped`：工作目录下的 Claude Code、Codex 会话不进折合金额、会话用量，`purged.json` 里的也去掉。

**和 lm-detector 的打分逐项对**（`analyze.json`）要那一版的数据，仓库里不放：
- 命令：`CCA_FP_CONFORMANCE=<lm-detector>/sdk/conformance CCA_FP_DATA=<目录> cargo test --locked fingerprint`。
- 目录里放 `git show <最后改 analyze.json 的提交>:data/unified_bank.json` 和 `…:data/shared_detector.bin`。
- 2026-12-04 对 64d42271（2026-12-01）那一版：14 个用例都对上了。

**回归 10f3**：
- 假的参考数据（`cca-test fp-data`）：照 lm-detector 的格式造的小参考库，第 i 个模型认除以模型个数余 i 的那一类数。收着 Codex 检测要的那两个（`Tool.models` 里 Astra、Sol 排在最前面的）；`旧=新`（`claude-opus-5-5=claude-opus-5-6`）是换成收了新版本的那一份。
- 参考库里还没有的新版本（10f3.skip）：Claude Code 记着用的是 `claude-opus-5-6`、回复像 Sonnet。参考库没有它：打分以前再查一次有没有新的，还是没有就是判断不了、说参考数据里还没有它，Fable 照常，`cca ls` 里不放它；一小时以内再检测不再查（`--json` 存成 `guifx/fingerprint_unlisted.json` 交给契约测试）；参考库收了它：同一次检测里下载、照新的打分，正常。
- 假的 claude / codex / agy 的检测会话（`tests/tool/fake/fp.rs`）：照 `$CCA_T/fp_map` 回答，`fp.log` 记下每道题的参数。
- 测的有：下载、镜像、缓存，三种工具的参数和环境，各种结论，跳过的原因和事件，Ctrl-C，`_gui state`。
- 总览（`cca ls`）：两个系列都正常时官方账号、第三方 API 账号那一行用量后面有结论，窄的终端（`COLUMNS=60`）里不说；疑似降智的照样跟在后面，没比出结论的不放，把账号改成没登录以后只说未登录；`cca codex ls`（只有比出了结论的 Astra）、`cca agy ls` 各一条。
- 套餐（「套餐和模型」）：Claude 的 alice 改成 Pro，只问 Opus，Fable 说「Pro 套餐不含 Fable（要另外付费），不检测」，state 里有 `not_in_plan`；ChatGPT 的 dave 用量缓存里的套餐改成 free，两个都不问、不排队，不等上一个检测后的间隔（`CCA_FP_PAUSE=30` 也马上结束），结论存下、2 小时内不再查；Gemini 的 alice 登录 token 的档位改成 `g1-plus-tier`，两个都不问。前两个的 `--json` 存成 `guifx/fingerprint_plan.json`、`fingerprint_plan_free.json`，10h 的契约测试查套餐不含的系列一道都没问、说是哪个套餐不含。
- 空回复（假 codex 的 `empty`，照真账号上 ChatGPT 的 Free 账号记下的样子）：0/3 有效、判断不了、说回复是空的，三道照样问完（全没问出来，不补问），结论存下。
- 补问（假工具的 `rows`：一行 20 个数、每行开头标着「RowN:」，最前面一句打算怎么写，照反馈里那份回复的样子；`rows=N` 是只有前 N 道这样回）：
  - Fable 只有第一道这样回（`rows=1`）：补问一道，一共四道，用上的三份都是检测器照原样读的，结论和平时一样（不是仅供参考），细节里第一道 `used` 是 false、`numbers` 是 21。
  - Opus 每一道都这样回（`rows`）：再补也凑不齐三份照原样读的，不补问（三道），用去掉标号的三份比出结论，注明仅供参考；细节里那三份记着 `unlabeled`，回复还是原样。
  - `_gui state` 的 `asked`、`valid`、`tentative`；这一份存成 `guifx/state_fingerprint_reask.json`，10h 的契约测试解码问了不止三道的。
  - 写得太少的（`short`）、回答前用了工具的（`tools`）：三道全是这样，不补问；`short` 的 `valid` 是 0（检测器一份都没用上，不是答出来的 3 份）。排过序的（`sorted`）检测器读得出来，照常三道。
  - Codex（`rows=2`）：Astra 前两道这样回，原定的三道只问出一份，补问的两道都问出来了，一共五道，用上的三份都是照原样读的，不是仅供参考。Antigravity（`rows=1`）：Carbon 补问一道，补问的那个对话问完也删掉（`purged.json` 又记下 7 个）。
- 只有一份有效回复（`CCA_FP_ASKS=1`）：照参考数据的温度算比例、比阈值，注明仅供参考；拿掉存着的比例再读（4.0.0 及以前存的那样），照缓存的参考数据补上、和检测时算的一样，存着的文件不改；参考数据对不上时照存着的说。
- 阈值：`cca fingerprint threshold` 说默认的 60% 和怎么改；改成 70 以后 config.json 只记 Claude 的、`result` 事件带着那句话，已有的结果照 70% 说（`_gui state` 里比例 65% 的从正常变成疑似降智），`config.fingerprint_threshold` 是三种工具各自的；`cca codex fingerprint threshold 45%` 只改 ChatGPT 的；`default` 改回去，全是默认的去掉这一项；不在 1～99 的不改、说能写什么。表格最后一行说阈值。
- 排队：前面有检测在做时后来的排着（不起会话，`fingerprint_busy.queued`），排着队的账号再检测说在排队（`fp_busy`）；排着时 Ctrl-C 退出码 130、号收回；前面的做完接着检测，开始前说排在几个后面；两条命令同时检测两个账号，问题不交错，中间至少隔 `CCA_FP_PAUSE` 秒（假工具在 `fp.log` 每行记 `t=`）。一条命令检测两个账号：后一个还在检测时，前一个的结论已经存下、`_gui state` 看得到；这时 Ctrl-C，它留着。
- 频率：同一个账号接着检测的用例带 `CCA_FP_GAP=0`。2 小时内再检测：退出码 1、一行「几点在哪台设备上检测过，几点以后可以再检测」、不起会话、`fp_recent` 事件、`--json` 的 `skipped`；`fingerprint.json` 记着 `by`、`kind`，state 的 `next_epoch` 是 2 小时以后。检测卡住时再检测同一个账号：`fp_busy`，state 的 `fingerprint_busy`。
- 自动检测：`cca _fp-auto` 把这半天还没查过的官方账号各查一遍（第三方 API 账号不查），结论记着是自动的，`auto.json` 记下查完了；再起什么都不查，主动检测也要等；会话结束时在后台起它。没有 Team 时 `cca _fp-sync` 什么都不问、不说话（和别的设备对的在 suite 里）。
- 自动检测没检测成（10f3.auto）：Codex 一直出错的 dave 不存结论，`auto.json` 的 `missed` 记着；没到时候再起什么都不查，到时候了（测试把 `next` 改早）只再试它一个，第四次还不成算查完了、不再试；到了下一个钟点（测试把 `slot` 改早）照常检测，检测成了不再记着。
- 清理：三种工具检测完，会话记录、history、session_index、Codex 库里的行、agy 的会话库 / brain / 批注 / 最近的会话 / 摘要都没了，`purged.json`（600）记着；检测卡住被杀掉以后留下的，下一次补删。假工具照真的工具记下这些（`fp-claude`、`fp-codex` 写 history、session_index 和两个库，假 agy 写摘要库）。
- 假 claude 照 Claude Code 2.1.336 的样子记会话记录：思考、正文各一条（都带着 `stop_reason`），最后是 `turn_duration`。
- 「Credits」框：假 claude 的 `credits` / `credits=week` 照 Claude Code 2.1.336 的样子弹框，终端设成原始模式，收到的键在 `fp.log` 记 `FP-KEY`：cca 一个都不该按。
- `--json` 和 state 存进 `$T/guifx`，10h 的 `macos/test.sh` 拿去解码。

**手机那一头**：
- `tests/remote_launch.rs`：远程管理的 `fingerprint`、`fp_threshold` 运行哪条命令；检测模型跑着的时候别的远程管理照样做（不回 `running`）。
- `tests/kit/phone.rs`（`ios_kit`、`android_kit` 共用）：ccaguest 发 `fingerprint`、`fp_threshold`，账号的状态里的 `fp`、`fp_can`，那台电脑的 `fp_threshold`（真的 cca 给的默认值）。
- `ios/Tests/KitTests`、`android/guest` 的 KitTests（一项对一项）：解析、清理，套餐不含的那一项；`fp` 的 `by`、`auto`、`next`、`share`、`threshold`，`fpb` 的 `queued`、`wait_by`（只在排着队时认），`fp_why`，`fp_threshold`，`ManageOp.fpThreshold` 出的 JSON。
- Android 的单元测试：`TextsTest` 的几句说法（标签带比例、详情、套餐不含的说明、百分比那一行、排着队、在等别的设备、只在管理员设备上检测、阈值的几样）；`LaunchManageTest` 请了以后说正在检测、别处正在检测、刚检测过、第三方 API 账号不能检测，「⋯」里列哪几种工具的阈值，改阈值（改好了、本来就是、改回默认，下一轮的状态里结论照新的阈值说）；`AccountPagesTest` 等结论的几种情况（结论来了、过了 30 分钟、5 分钟还没开始）、演示的几个账号、演示里排队和改了阈值重判。截图：能请电脑检测的账号页滚到「模型检测」（`account-fp`）、只能看的（`account-fp-view`），「⋯」里阈值的两层（`machine-fp`、`machine-fp-claude`）。
- Mac 的契约测试（`FlowTests`、`UnitTests`）：几句说法（标签带比例、详情、套餐不含的说明、百分比那一行、最下面那一行、灰着的原因、别处在检测、排着队、在等别的设备、只在管理员设备上检测），设置里的阈值（解码、选项、改了运行的命令），`fp_recent`、`fp_busy`、`fp_admin`、`fp_offline`、`fp_threshold` 几个码；夹具 `state.json` 里 carol 是成员设备上 Team 给的账号（`team_admin`）。
- 总览里的那一行：Mac 的 `OfficeTests`（一个系列一句、读屏的整句、悬停的说明、没比出来的不放、登录有问题时不放而别的问题照放）和 `FlowTests`（夹具里三个账号的 `concluded`），截图模式的 `office`、`office-compact`；Android 的 `AccountPagesTest.overviewShowsTheLastModelCheck`（同样几条，拿演示的账号查）；iPhone 没有单元测试，看 `ios/test.sh` 的 `accounts`、`accounts-compact`、`accounts-codex` 几张截图。

**离线实测**（2026-12-04）：临时 HOME，假接口（Messages API、Responses SSE），用 `fp-sample` 起真的 Claude Code 2.1.336 和 Codex 0.174.0 的交互会话。题目交出去了，回复和实际用的模型都从会话记录里读出来了。

**真账号**（2026-12-05，维护者同意试一次，每种工具一个账号）：
- Codex：Astra、Sol 都正常（把握 100%），各 3/3 有效。
- Antigravity：Carbon 正常（71%）、Neon 正常（47%），各 3/3 有效。这是 agy 的那一半第一次在真的 agy 上跑。
- Claude Code，订阅正常的 Ultra 账号：Fable 正常（95%）、Opus 正常（98%），各 3/3 有效。这个账号第一次跑时，有 4 道题拿到的是空回复：只读到了思考那一条（见上面「三种工具怎么起」），已经改了。
- Claude Code，订阅欠费的 Max 账号：Fable 弹了上面说的「要另外付费」的框；Opus 的题目交出去以后，记下「can't use your Claude subscription … payment is past due」。两个都算用不了这个模型，没有打出分。
- 第一次试 Claude Code 时卡住了：不认识那个框，等到超时以后按了 Ctrl+C（它就换成 Sonnet 交了题目），退出时又没读终端，一直等。这几处都改了，再试一次 17 秒跑完。

## 没核实的
- 真账号上结论准不准。参考库是直接调接口收的，工具的会话多带了它们自己的东西：Claude Code 加了 `--safe-mode` 以后还剩下的、Codex 关不掉的那几段、agy 的整段系统提示。会不会让回复偏开，还没量过。真账号上 Codex、agy 的四个系列都判成了正常（agy 的把握 47%–71%，比 Codex 低）。
- 套餐表照的是官方文档（「套餐和模型」），跳过的那一步还没在真账号上跑过。12-05 的结果和表对得上：三个 Pro 的 Claude 账号要 Fable 都是「要另外付费」，Max 账号的 Fable 正常（98%，不欠费的 Max 含 Fable；那个欠费的 Max 账号弹的是「要另外付费」）；Free 的 ChatGPT 账号要 Astra、Sol 拿到的是空回复（那时空的也算有效回复，结果是「有效的回答不够」；现在 Free 照套餐表不检测，别的账号遇到空回复说「回复是空的」）。
- 参考库里还没有的新版本（「没打成分的」）只在假的参考数据、假工具上测过。认它靠工具记下的模型名：没记下名字的、名字里读不出版本的认不出来，照旧和同系列的旧版本比，可能认错。
- Codex 的 Astra 改查 `gpt-6.3-astra`（2026-12-16）以后还没在真账号上跑过。参考库（12-15 下的那一份）里有它；这台 Mac 上三个 ChatGPT 账号的 Codex 模型表里都有它。官方说它还在逐步放开：还没轮到的账号要它，照 `classify` 会记成「账号用不了这个模型」，这样的账号还没见过。
- 没检测成的再试、刚醒来不起（2026-12-24）还没在真的 Mac 上过过一夜。那种短暂的醒来内核也算醒来，是照真的记录看的：6:35 那一次内核日志里照样有 `gIOLastWakeAbsTime`、`PMRD: System Wake`，`kern.sleeptime` 对得上另一次短暂醒来以后的入睡（8:11）；没有在那几秒里读过 `kern.waketime`。
- 「同步」（2026-12-24）还没在真的几台设备之间看过：要等收结论的那台也装上带它的版本。起因里的那一次是在真的机器上核实的（服务器上早就有 14:19 的结论，这台设备没去拿）。
- 补问、去掉行首标号（2026-12-07）还没在真账号上跑过。反馈里的那一份回复不在这台设备上，测试里是照它说的样子造的（单元测试、假工具的 `rows`）。补问来的回复多半读得出来是照反馈推的（它说是模型一时的写法，不是账号的事）；模型每一道都带标号时不补问，走的是去掉标号的那一路。
