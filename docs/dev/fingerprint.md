# 模型检测（查「降智」）

2026-12-04 维护者要的：「参考 lm-detector 这个项目为每个账号添加指纹检测，检查账号的旗舰模型和次旗舰模型是否出现了 "降智" 行为」。Claude 查 Fable、Opus，
ChatGPT 查 Astra、Sol，Gemini 查 Carbon、Neon。同一天又定了「禁止使用 -p 这种打印模式」：检测的会话都是交互的。

2026-12-05 又定了：
- 每个账号限频率，「所有登录了该账号的设备都共用一个频率限制」：主动检测 2 小时内至多一次，每天 6 点、18 点以后用有空的设备各自动检测一次（先说的每天 6 点一次，同一天改成 12 小时一次）。见「频率」。
- 「对于模型检测的特殊对话，我不希望保留在本地」：问完就删，不进会话用量、折合金额。见「检测完清理」。
- 说明简化、说得自然，「细节不用说这么清楚」。
- 说法是「疑似降智」，不说「有没有被偷偷换成别的模型」；「为 Claude / ChatGPT / Gemini 分别在全局设置中增加一个判断是否正常的阈值, 默认为 60%, 并在最终 GUI 结果中展示比例」。见「结论」「阈值」「界面」。
- 「模型检测的多个账号之间禁止并行，必须要排队，且保持一定的随机时间间隔」：这台设备上一次只检测一个账号，上一个查完随机隔 1～3 分钟再开始下一个。见「排队」。

四端都有：
- 命令行：`cca [codex|agy] fingerprint [账号…] [--json]`
- Mac App：账号页的「模型检测」
- 手机（iPhone、Android 的 App）：经远程管理请电脑做（`fingerprint`）

接口见 PROTOCOL 2.2（账号的 `fingerprint`、`fingerprint_busy`、`can.fingerprint`，`config.fingerprint_threshold`）、3.6；经 Team 共用的记录见 server/README.md 的「模型检测的记录」那一段。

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

**每个账号**（bash 的 `fp_one`）：一个一个来，和这台设备上别处起的检测排一个队（「排队」）。
- 和查用量一样，先挡掉不该问的，记成 `skipped`：
  - 没登录、登录的不是这个账号
  - 出口没核实成、端口不通
  - 出口在受限的地区（`coffee_check region`）
  - 第三方 API 账号还没存 key
- 再像平时起会话一样：`py link`、`py device`（设备标识）、`child_env`（不带继承来的凭证、网关的开关），经账号的端口出去，起辅助程序的 `fp-sample`。
- 做完以后：`py link`、`py sync`（检测的会话问完就删了，不统计折合金额）。
- 开头先用 `py fp-gate` 问一遍这次该不该查（「频率」），不该查的不准备出口、不起会话；一个都不该查、参考数据也有的，不下载参考数据。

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

工作目录是 `~/.cca/fingerprint/work`：cca 自己的空目录，几个账号共用，会话记录和用户自己的项目分开。

## 频率

`limit.rs`。
- 主动检测（命令行、App、手机上点的）：同一个账号 2 小时内最多一次（`MANUAL_GAP`；测试里用 `CCA_FP_GAP` 改）。自动的、主动的、哪台设备上的都算。
- 自动检测：每天 6 点、18 点以后各一次（`AUTO_HOURS`：一个「半天」从这两个钟点起），这半天检测过的（自动、主动都算）不再查。
- 算数的检测：有一个系列不是 `login`、`failed` 就算（`counts`；额度用完的也算，确实问过了）。不算数的不记，不挡下一次。
- 登录了这个账号的设备经 Team 的服务器共用一份记录（op `keys`，server/README.md「模型检测的记录」）：上次算数的检测（时间、设备、自动还是主动、结论）和正在检测的设备。
  - 走哪台服务器照 `route`：Team 给的账号走那个 Team 的。这台设备自己的账号、第三方 API 账号、设备统计关着的（`"presence": false`）只看这台设备上的记录。
  - 服务器联不上、解不开时也只看这台设备上的，不挡检测。
  - 别的设备的结论比这台的新时，拿过来写进账号目录的 `fingerprint.json`（`import`，带着 `by`、`kind`）。`fp-gate`、自动检测问过以后，App、手机上看到的就是那台设备的结论。
- 设备的名字：Team 里登记的（服务器回的 `me_name`）；没有 Team 的是主机名的第一段（`machine_name`）。
- 一台设备上同一个账号同时只有一个检测：`fp-sample` 拿着账号目录里 `fingerprint.lock` 的锁。`_gui state` 拿共享锁看有没有在查（`fingerprint_busy` 的 `here`）。
- 占着（`claim`），防两台设备同时查：
  1. `fp-sample` 开始时拿锁、问服务器，和这台设备上的记录合起来定该不该查（`decide`）。
  2. 该查的写上自己占着（`CLAIM_FOR`：30 分钟后作废），等 4 秒（`SETTLE`，测试里用 `CCA_FP_SETTLE` 改）再问一次。服务器说最后写的不是自己（`me` 不是 true），就是别的设备同时也来占了，让给它。
  3. 做完（`fp-render`）写上结论、去掉占着；这次不算数的只去掉自己占着的。
  4. 看到别的设备占着的记进 `~/.cca/fingerprint/claims.json`，`_gui state` 的 `fingerprint_busy` 照它说（过了 `until` 不算）。
- 不该查的记成 `skipped`：
  - `recent`：2 小时内检测过，「11:00 在 mini 上检测过，13:00 以后可以再检测」
  - `done`：自动检测这半天检测过
  - `busy`：「mini 正在检测这个账号」，这台设备上的是「这个账号正在检测」
- 自动检测怎么起（`auto_kick`）：上报进程（设备统计）每一轮、`cca usage` 查完、会话结束（`py link 账号 cost`）时看一眼，这半天还没查完、30 分钟（`AUTO_RETRY`）以内没来过的，在后台起 `cca _fp-auto`（辅助程序的 `fp-auto`）。
  - `fp-auto` 拿着 `auto.lock`（同时只有一个）：先补删（「检测完清理」），再把这台设备上登录着的官方账号问一遍，该查的一种工具起一次 `cca [codex|agy] fingerprint --auto 账号…`。
  - 哪台设备先起、先占住就是哪台查，别的看到它占着、查过了就不查。这台设备上没登录的账号等别的设备查。
  - 第三方 API 账号按用量付费：不自动检测。
  - 有别的设备占着的，30 分钟后再来；都查完了（或者都不该查）记进 `auto.json`（`slot`、`settled`），这半天不再起。
  - `CCA_FP_AUTO=off` 时不起：回归、suite、Linux 测试默认关着。没有给用户的开关。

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

**打出分的**（`verdict.rs` 的 `judge`）：
- 参考库里的模型按系列合成几组：
  - 要的那个系列一组
  - 同一家的别的系列各一组
  - 认不出系列的旧型号合成一组
  - 别家的按家分组
- 有校准过的概率时，要的那个系列那一组的概率加起来是「回答像要的模型的比例」（`share`），四舍五入到百分之几和阈值比（「阈值」，默认 60%）：

  | 比例 | 除了要的系列，概率最大的那一组 | 结论 |
  |---|---|---|
  | 不低于阈值 | （不看） | `ok` |
  | 低于阈值 | 同一家更高的系列 | `mismatch`（和要的不一样，不算降智） |
  | 低于阈值 | 同一家更低的系列、旧型号、别家 | `downgraded`（疑似降智） |

- 没有校准过的概率时只看第一名：它那一组是要的系列 `ok`，更高的系列 `mismatch`，别的 `downgraded`。没有比例，不管阈值。
- `other_vendor`（像别家的模型）是 3.9.19 及以前单列的：现在像别家的也算疑似降智，不再记它；以前记下的照样认，说成「疑似降智」。
- 两边最像的那一组都存着（`own`：要的系列；`alt`：除了它概率最大的，带着 `dir`：`higher`、`lower`、`other`）。结论照哪一边说 `like`、`confidence`、`top`：正常的说要的系列，别的说 `alt`。

- 系列里的版本不细分：要 Fable、回复像 Fable 5.1 也算正常（维护者说的是系列）。
- 各家系列的先后：
  - Claude：fable > opus > sonnet > haiku
  - GPT：astra > sol > terra > luna
  - Gemini：carbon > neon > argon > hydrogen（只知道 Carbon 在 Neon 上面，别的都当作更低）
- 下面几种情况结论只供参考（`tentative`）：
  - 有效回复不到三份
  - 没有校准过的概率：这时只看第一名
  - 概率最大的那一组不到 40%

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

把握只是在参考库收录的模型里比出来的：没收录的（新出的版本、别家的新模型）认不出来。表格的最后一行写着参考数据的日期和收录了几个模型；App 和手机不再说这一句（2026-12-05 说明简化了）。

## 阈值

`threshold.rs`。回答像要的模型的比例不到阈值算疑似降智。
- 每种工具一个（Claude、ChatGPT、Gemini），1～99 的整数，默认 60。存在 config.json 的 `fp_threshold`（`{"claude": 70}`：默认的不写，全是默认的去掉这一项）。
- 改的地方：
  - 命令行：`cca [codex|agy] fingerprint threshold [百分比 | default]`；不带参数说现在是多少、怎么改。不认得的值（不在 1～99、不是整数）退出码 1，说能设哪些。
  - Mac App：设置里的「模型检测」，每种工具一个下拉（30%～95%，5 一档，`choices`；终端里改成了别的数时也列着它）。
  - 手机：那台电脑名字右边的「⋯」里「模型检测的阈值」，每种工具一个子菜单（Android 在同一个菜单里换一层；远程管理的 `fp_threshold`，launch.md「远程管理」；只列这台手机看得到账号的工具）。
- 改了以后已有的结果也照新的阈值说，不用再检测：`fingerprint.json` 存着比例和两边的细节，`_gui state`、`--json`、给手机的 `fp` 读的时候照现在的阈值重新下结论（`report.rs` 的 `view_of` → `rejudge`）。存着的文件不改。经 Team 拿到的别的设备的结论也照这台设备的阈值说。改完马上放一轮手机上的账号的状态（`status_kick`）。
- 3.9.19 以前存的结论没有比例（`upgrade`）：这台设备上检测的（有打分细节）照细节重新算；别的设备检测的，正常的把把握当比例（那时正常的把握就是要的系列那一组的概率），别的照存着的说、不显示比例。
- 界面拿到的：`_gui state` 的 `config.fingerprint_threshold`（PROTOCOL 2.2：默认的、范围、给选的、三种工具现在的）；手机经账号的状态拿到同一份（`fp_threshold`，remote.md「手机上的账号」）。每个系列的结果里也带着下结论用的 `threshold`。

## 排队

`queue.rs`。这台设备上一次只检测一个账号：三种工具的、自动和主动的、终端里和 App、手机上点的都排一个队，先来的先查。
- `cca [codex|agy] fingerprint 账号…` 一个一个检测（以前同时两个）。几条命令、App、手机、自动检测同时来的，在 `fp-sample` 里排：
  1. 先拿账号的 `fingerprint.lock`（同一个账号不会排两次），锁文件里记上在排队：`_gui state` 的 `fingerprint_busy` 带 `queued`，App、手机说「排队等待检测（一次只检测一个账号）…」，「检测模型」灰着，再检测这个账号说「这个账号在排队等着检测」（`fp_busy`）。
  2. 在 `~/.cca/fingerprint/queue/` 领一个号（开始排队的时间和进程号，进程拿着它的锁：进程没了号就作废，看到的顺手删掉），排到最前面、拿到 `queue.lock` 才往下走。
  3. 再问一遍该不该查（「频率」：排队的时候别的设备可能查过了，这时不起会话）。
  4. 上一个真的问了的检测结束以后随机隔 1～3 分钟（`PAUSE`；`queue.json` 的 `next`）才起第一个会话。
  5. 查完放开 `queue.lock`：这次起了会话的才让下一个隔一会儿，排到了却不该查的不耽误后面的。
- 排着的时候按 Ctrl-C（App 里关掉、结束进程也一样）：不等了，号作废，退出码 130。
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

**Mac App**：账号页「模型检测」一节（`FingerprintSection.swift`）。能检测（`can.fingerprint`）或者检测过才有。
- 标题上是「检测模型」：正在检测、排着队（`fingerprint_busy`）、2 小时内检测过（`next_epoch` 还没到）时灰着，提示说为什么（`Texts.fingerprintWait`）；排着队时按钮写「排队中…」。
- 正在检测时一行「正在检测（已 3 分钟）…」，别的设备在检测的前面写上是哪台；排着队的「排队等待检测（一次只检测一个账号）…」（`Texts.fingerprintBusy`）。
- 每个系列一行：结论和比例的标签（`Texts.fingerprintLabel`，「疑似降智 22%」），后面是 `Texts.fingerprintDetail`（同终端里的那一句）。
- 下面一行：「百分比是回答像要的模型的比例，不到 60% 算疑似降智（在设置里改）」（`Texts.fingerprintScale`：有比例时才有）。
- 最下面：「3 分钟前在 mini 上检测，13:00 以后可以再检测」，自动检测的写「自动检测」（`Texts.fingerprintFooter`）。
- 还没检测过：「看看 Fable、Opus 是否疑似降智（回答像要的模型的比例不到 60% 算）。每天自动查两次，也可以手动查；一次要几分钟，会用掉一点额度。」（`Texts.fingerprintAbout`；第三方 API 账号不说自动查的那半句）。
- 做完弹一句（「模型检测：Fable 正常 92% · Opus 疑似降智 22%」）；有疑似降智时用提醒的样子。没检测的（刚检测过、正在检测）弹 cca 说的那一句（`skipped.text`），一个都没检测成时弹 cca 说的原因。
- 设置里的「模型检测」：Claude、ChatGPT、Gemini 的阈值各一个下拉（只列 App 里显示的工具），下面一句说阈值是什么（`Texts.fingerprintThresholdCaption`）；选了运行 `cca [codex|agy] fingerprint threshold 百分比`，做完再读一次 `state`。
- App 不定时跑：自动检测是 cca 自己做的。
- 颜色（`Palette.fingerprint`）：
  - 绿：正常
  - 红：疑似降智（以前记下的「像别家的模型」也是）
  - 橙：仅供参考的，和要的不一样、判断不了、额度用完了
  - 灰：别的

**手机**：
- 账号的状态里带三样（remote.md「手机上的账号」）：
  - `fp`：上次的结论（带着在哪台设备上、是不是自动的、几点以后能再检测：`by`、`auto`、`next`；每个系列的比例 `share`、阈值 `threshold`），给所有手机
  - `fp_can`：能检测，只给能远程管理的手机
  - `fpb`：正在检测、排着队（哪台设备、从什么时候、`queued`），给所有手机
  - 那台电脑的 `fp_threshold`（三种工具的阈值、给选的），给所有手机
- 账号页「模型检测」（iPhone `AccountDetailView` 的 `FingerprintSection`，Android `AccountDetail.kt` 的同名一块）和 Mac 的说法一样（标签带比例、百分比是什么那一行、排着队）；百分比那一行能远程管理时说「可在电脑名字右边的「⋯」里改」，不能时说「在电脑上的 cca 设置里改」。正在检测、排着队、`next` 还没到时「检测模型」灰着。
- 能远程管理时，电脑名字右边的「⋯」里有「模型检测的阈值」（「阈值」）。
- 能远程管理时，点「检测模型」发远程管理的 `fingerprint`（launch.md「远程管理」）：
  - 电脑过 15 秒回 `pending` 以后，手机记下请求的时间，显示「正在检测」，直到账号的状态里来了更新的结论（最多 30 分钟，`fingerprintAskFor`）。请了 5 分钟以后电脑封的状态里既没在检测、也没有新的结论，就当这次没检测（`fingerprintStartIn`：同一时刻别的设备先占住了这一类）。
  - 隔 15、40、120、240、420 秒各刷新一次。
  - 没检测的照电脑上 cca 说的那一句说：`fp_recent`、`fp_busy` 直接说那一句（和 Mac 的提示一样），别的前面加「这次没有检测：」。
- 不能远程管理的手机，写上在电脑上点「检测模型」或运行的命令。

## 测试

**单元**（`cargo test`）：
- `fingerprint/tests.rs`：解析数字的用例照 lm-detector 的 `sdk/conformance/parse.json`。
- `verdict.rs`：分组、先后、仅供参考。
- `sample.rs`：三种会话记录、终端查询的回答、「Credits」框和订阅欠费的说法、退出时不会一直等（不理 Ctrl+C 和 SIGTERM、一直往终端里写的进程）。
- `report.rs`。
- `limit.rs`：半天从几点起、该不该查（`decide`）、算不算数、记录封好解开（别的账号的编号解不开）。
- `status.rs`：给手机的 `fp` 带 `by`、`auto`、`next`，比例到 0.01、阈值是整数（不在范围里的不给）；正在检测的 `fpb` 带 `queued`；那台电脑的 `fp_threshold`。
- `threshold.rs`：认得的写法（`70`、`70%`、`default`），config.json 里不像样的照默认。
- `queue.rs`：隔多久的范围（`CCA_FP_PAUSE`）。
- `report.rs` 的 `verdicts_follow_the_threshold_when_read`：阈值改严、改松以后照新的说，存着的不动；3.9.19 以前存的照把握或打分细节算出比例。
- `ops.rs`：远程管理的 `fp_threshold`（工具、1～99）。

**suite**：
- `presence::fingerprint_shared`：真的 Team 服务器、三台设备。一台用 `fp-sample` 占住（工具起不来，一道题也问不了），测试照 server/README.md 独立解开服务器上的那一份核对格式；别的设备说它正在检测、记进 `claims.json`。测试照文档封好检测完的那一份放上去：别的设备说「几点在哪台设备上检测过」、把结论存进 `fingerprint.json`。伪造的不认；最后写的是自己时占着的算自己的；占着的过了时候不算。
- `cost_view::detection_sessions_skipped`：工作目录下的 Claude Code、Codex 会话不进折合金额、会话用量，`purged.json` 里的也去掉。

**和 lm-detector 的打分逐项对**（`analyze.json`）要那一版的数据，仓库里不放：
- 命令：`CCA_FP_CONFORMANCE=<lm-detector>/sdk/conformance CCA_FP_DATA=<目录> cargo test --locked fingerprint`。
- 目录里放 `git show <最后改 analyze.json 的提交>:data/unified_bank.json` 和 `…:data/shared_detector.bin`。
- 2026-12-04 对 64d42271（2026-12-01）那一版：14 个用例都对上了。

**回归 10f3**：
- 假的参考数据（`cca-test fp-data`）：照 lm-detector 的格式造的小参考库，第 i 个模型认除以模型个数余 i 的那一类数。
- 假的 claude / codex / agy 的检测会话（`tests/tool/fake/fp.rs`）：照 `$CCA_T/fp_map` 回答，`fp.log` 记下每道题的参数。
- 测的有：下载、镜像、缓存，三种工具的参数和环境，各种结论，跳过的原因和事件，Ctrl-C，`_gui state`。
- 阈值：`cca fingerprint threshold` 说默认的 60% 和怎么改；改成 70 以后 config.json 只记 Claude 的、`result` 事件带着那句话，已有的结果照 70% 说（`_gui state` 里比例 65% 的从正常变成疑似降智），`config.fingerprint_threshold` 是三种工具各自的；`cca codex fingerprint threshold 45%` 只改 ChatGPT 的；`default` 改回去，全是默认的去掉这一项；不在 1～99 的不改、说能写什么。表格最后一行说阈值。
- 排队：前面有检测在做时后来的排着（不起会话，`fingerprint_busy.queued`），排着队的账号再检测说在排队（`fp_busy`）；排着时 Ctrl-C 退出码 130、号收回；前面的做完接着检测，开始前说排在几个后面；两条命令同时检测两个账号，问题不交错，中间至少隔 `CCA_FP_PAUSE` 秒（假工具在 `fp.log` 每行记 `t=`）。
- 频率：同一个账号接着检测的用例带 `CCA_FP_GAP=0`。2 小时内再检测：退出码 1、一行「几点在哪台设备上检测过，几点以后可以再检测」、不起会话、`fp_recent` 事件、`--json` 的 `skipped`；`fingerprint.json` 记着 `by`、`kind`，state 的 `next_epoch` 是 2 小时以后。检测卡住时再检测同一个账号：`fp_busy`，state 的 `fingerprint_busy`。
- 自动检测：`cca _fp-auto` 把这半天还没查过的官方账号各查一遍（第三方 API 账号不查），结论记着是自动的，`auto.json` 记下查完了；再起什么都不查，主动检测也要等；会话结束时在后台起它。
- 清理：三种工具检测完，会话记录、history、session_index、Codex 库里的行、agy 的会话库 / brain / 批注 / 最近的会话 / 摘要都没了，`purged.json`（600）记着；检测卡住被杀掉以后留下的，下一次补删。假工具照真的工具记下这些（`fp-claude`、`fp-codex` 写 history、session_index 和两个库，假 agy 写摘要库）。
- 假 claude 照 Claude Code 2.1.336 的样子记会话记录：思考、正文各一条（都带着 `stop_reason`），最后是 `turn_duration`。
- 「Credits」框：假 claude 的 `credits` / `credits=week` 照 Claude Code 2.1.336 的样子弹框，终端设成原始模式，收到的键在 `fp.log` 记 `FP-KEY`：cca 一个都不该按。
- `--json` 和 state 存进 `$T/guifx`，10h 的 `macos/test.sh` 拿去解码。

**手机那一头**：
- `tests/remote_launch.rs`：远程管理的 `fingerprint`、`fp_threshold` 运行哪条命令；检测模型跑着的时候别的远程管理照样做（不回 `running`）。
- `tests/kit/phone.rs`（`ios_kit`、`android_kit` 共用）：ccaguest 发 `fingerprint`、`fp_threshold`，账号的状态里的 `fp`、`fp_can`，那台电脑的 `fp_threshold`（真的 cca 给的默认值）。
- `ios/Tests/KitTests`、`android/guest` 的 KitTests（一项对一项）：解析、清理；`fp` 的 `by`、`auto`、`next`、`share`、`threshold`，`fpb` 的 `queued`，`fp_threshold`，`ManageOp.fpThreshold` 出的 JSON。
- Android 的单元测试：`TextsTest` 的几句说法（标签带比例、详情、百分比那一行、排着队、阈值的几样）；`LaunchManageTest` 请了以后说正在检测、别处正在检测、刚检测过、第三方 API 账号不能检测，「⋯」里列哪几种工具的阈值，改阈值（改好了、本来就是、改回默认，下一轮的状态里结论照新的阈值说）；`AccountPagesTest` 等结论的几种情况（结论来了、过了 30 分钟、5 分钟还没开始）、演示的几个账号、演示里排队和改了阈值重判。截图：能请电脑检测的账号页滚到「模型检测」（`account-fp`）、只能看的（`account-fp-view`），「⋯」里阈值的两层（`machine-fp`、`machine-fp-claude`）。
- Mac 的契约测试（`FlowTests`、`UnitTests`）：几句说法（标签带比例、详情、百分比那一行、最下面那一行、灰着的原因、别处在检测、排着队），设置里的阈值（解码、选项、改了运行的命令），`fp_recent`、`fp_busy`、`fp_threshold` 几个码。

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
