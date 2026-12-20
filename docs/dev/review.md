# 并行评审（`cca reviewer`）

2026-12-19 维护者要的：「评估能否为 claude code mod 添加并行 review 功能, session 的每一轮交互都会把历史会话同步给 codex 或者 agy 进行 review」，评估完当天定了做（4.1.0-beta.4 起有；2026-12-20 起维护者在真账号上用）。

cca 启动的 Claude Code 会话每做完一轮，把这一轮的对话给选定的 ChatGPT 或 Gemini 账号看一遍；它只许读，觉得有问题的马上显示在会话里，再随 Claude 的下一次请求带给它。和会话同时进行：不拦 Claude，不让用户等，不替用户开新的一轮，没评成也不影响会话。

四端都有：
- 命令行：`cca reviewer [codex[:账号] | agy[:账号] | off]`（`--json`）
- Mac App：设置里的「并行评审」
- 手机（iPhone、Android）：电脑那一组「⋯」里的「并行评审」，经远程管理请电脑换
- 评审说的就在会话里，所以终端里、Mac App 和手机接着的远程会话里看到的一样

接口见 PROTOCOL 2.2（`config.reviewer`）、命令表、`result.code` 的 `reviewer`；手机的见 remote.md「手机上的账号」的 `reviewer`、server/README.md「启动器」的 `reviewer`。成对修改在 `.claude/rules/review.md`。

下面没写是谁定的，都是做的时候定的，维护者没有单独看过。

## 选哪个账号
- 记在 config.json 的 `reviewer`：`工具:账号目录名`（改别名不影响），没有这一项是关着。默认关着：每一轮的对话会发给另一家公司、用那个账号的额度，要用户自己选。选的时候把这两样说清楚（第三方 API 账号说它的接口地址），选了就是同意，以后每个会话不再问。
- 能选 Codex（第三方 API 账号也行）、Antigravity 的账号。Claude 账号不行：要的是另一家的模型来看。
- 不写账号：这种工具上次用的那个，没有就是账号表里头一个。
- 以后启动的会话才有：mod 只能在启动时给。已经开着的会话每做完一轮重新看一次设置：关掉了马上不评，换了账号从这一轮起换人（再打开时接着评）。
- 选的账号后来不在账号表里了：新的会话不带、启动时说一句；开着的会话说「评审没成：选的 … 账号不在账号表里了」。
- `cca reviewer`（不带参数）列出现在选的、正开着的会话各评了几次、提了几次意见、上一次为什么没成；`--json` 的 `sessions` 是同一份（接收进程的说明）。

## 哪些会话有
`run_account` 的 `review_prepare`（`session_open` 以后、启动 Claude Code 以前）。交互的 Claude Code 会话都有：终端里的、远程会话里的、远程启动的、多账号协作的领队，官方账号、第三方 API 账号都算。没有的：
- `-p`、`--version`、子命令这些不交互的（`claude_interactive`，和远程启动认模板的是同一个）
- 多账号协作的队员（`CCA_SWARM_WORKER`：有领队看着），评审自己起的（`CCA_REVIEWER`）
- 不经 cca 启动的、Claude App 里的
- 开不了的（这一版 Claude Code 不认 mod、`~/.cca/review` 用不了）：说一句「这个会话没有并行评审：原因」，会话照常启动

Codex、Antigravity 的会话还不能被评审：维护者要的是 Claude Code 的 mod，那两种没有这样的接口（parity.md「还没补的」）。

## mod 和接收进程
`cli/src/cmd/mods.rs`：给 Claude Code 的会话带 cca 的 mod 要用到的那几样，和 mod 干什么无关（一种 mod 一个 `Area`）。
- mod 打包在辅助程序里，每个会话放一份 `~/.cca/review/<编号>.mod/`，经 `--plugin-dir=` 给。共用一份不行：Claude Code 往加载的目录里写类型文件、看到改动会重新加载，新开的会话会让开着的会话重新加载。
- 先核对这一版 Claude Code 加载得了它：`claude plugin validate 目录`，认出来的钩子要一个不少（不认 mod 的旧版一个都认不出来）。在临时的家目录里核对，只带 PATH 这几个变量，不联网。结果按程序文件（路径、大小、修改时间）和 mod 的指纹记在 `checked.json`，Claude Code 更新了、mod 改了才再核对。
- 接收进程 `review-serve`（每个会话一个，不接终端，约 5 MB）在 `<编号>.sock` 上等着，经环境变量 `CCA_REVIEW_SOCK` 告诉 mod。只认头一个发来的进程：mod 在 `session.start` 就打招呼，那时 Claude Code 还没起过任何工具；以后别的进程发来的一律 403（会话里的命令看得到这个变量，连上也没用）。
- 说明 `<编号>.json`（600）：进程号、账号、文件夹、评了几次、现在怎样。会话的内容只在接收进程的内存里，不写盘。
- 收场：每半秒看一次 Claude Code（它还没来过时看启动它的 cca）在不在，不在了先结束评审的那个进程，再删掉这个会话的文件，说明最后删。被强行结束留下的，下一个会话启动时收拾（`sweep`）。会话开着时卸载了 cca，不再写说明（写了 ~/.cca 又长出来）。
- mod 经 Claude Code 的 fetch 连 socket，只能用完整路径（macOS 最长 103 个字节）：`~/.cca` 在很深的目录里放不下时，socket 放进系统给这个用户的临时目录（Linux 是 `XDG_RUNTIME_DIR`）下的 `cca-review-<摘要>/`（700），空了就删。
- 线上是 HTTP/1.1（`mods/http.rs`，只认用得着的那一点）：`POST /ev {"op": "hello" | "rows" | "turn" | "clear"}` 马上回，`GET /next` 挂着等评审的结果（最多 540 秒，mod 再来问）。

`cli/src/cmd/review/plugin/hooks/register.tsx` 挂的钩子（自己出了错就当没有它）：
- `session.start`：打招呼并把会话落盘路径（`$.session.info().transcriptPath`）告诉接收进程（这时文件里已经有的是以前的，见「给它看什么」），最多等 1 秒
- `turn.complete`：主对话正常答完的（`reason` 是 `answer`；子代理的、被打断的不算），优先传 `transcriptPath` 和本轮末尾回答的 `lastUuid` 让接收进程等落盘刷完后旁路直读；超时仍未落盘或读不到（`needRows: true`）时回退把新加的 `rows` 交过去，等结果
- `session.compact`：压缩会把内存里旧的行去掉，先同步一次 `transcriptPath`（读不到时回退交 `rows`；只收着，不评）
- `session.end`：`/clear`、换到别的对话（进程还是这一个），清掉待确认护栏并从头来
- `prompt.submit`（gating hook）：① 上一轮还在评审时先等它出结果（最多 15 秒，防抢跑）；② 把还没写进会话的意见交进去；③ 若刚出了未确认的确凿问题（`finding`），首次提交返回 `{ drop }` 拦下并提醒用户（Claude Code 原生保留输入框里已敲好的文字，可直接修改或再按一次回车确认照发）。斜杠命令和 meta 消息不拦
- `ui.render`：评审中的时候输入框上面淡淡的一行「评审中（ChatGPT · 工作）…」；没有要说的弹一句「没发现问题」；没评成的钉在输入框下面（`$.ui.status`，引擎在前面加 `⚠` 和 mod 的名字）

## 给它看什么
- **旁路直读落盘记录（`transcript.rs`）**：接收进程按 `(dev, ino, offset)` 增量直读主会话 `<sid>.jsonl` 和 `<sid>/subagents/**/*.jsonl`（跳过 `journal.jsonl`、隐藏目录、目录链接和 `~/.cca` 私有目录），每次读到头。会话启动时文件里已经有的是以前的（接着以前的会话）：只从最后 24 MB 读起，以前的子代理不看——真的有 600 多 MB 的会话，从头读追不上，旧的会被当成这一轮。主对话和子代理的照时间排在一起（各个文件自己的先后不变）。主对话保留用户与 Claude 正文（上限 30000 字符）、副作用工具参数（24000 字符；只读工具 6000）、工具结果（4000 字符）；子代理收入开场任务、全部写文件 / 跑命令 / MCP 工具调用明细（只读查询浓缩成一行）及出错或副作用结果，堵死派子代理暗改文件的盲区。落盘记录读不到时才用 mod 的 `$.session.messages()` 回退。
- **压缩以后的摘要**：Claude Code 记成用户说的（`isCompactSummary`，开头是 `SUMMARY_HEAD`），其实不是：单独标出来，最多留 4000 字符。一轮照旧从用户那句话算起，中途压缩过几次也一样。
- **截断显式标警**：任何过长文本去掉中间 1/3 时，显式插入「已省略中间 N 个字符；评审时若涉及此处，请直接读取磁盘原文件核实全文」，提醒评审去磁盘读原文件。
- **宿主机工作区真实变更（`diff.rs`）**：会话启动、每次评审成功推进、`/clear` 时拍下工作区基线（含既有脏文件的大小、修改时间和内容 sha256），每次送审时附上本轮新增的 `<workspace_diff>`（上限 80 KB）。Git 仓库带 `GIT_OPTIONAL_LOCKS=0` 跑只读的 `git status` / `git diff`（连同本轮新产生的 `git commit` 一并提取，不碰 `.git/index.lock`），非 Git 目录有界扫描。评审没成时基线不推进，下一轮合并再比。
- **销项复核（`<previous_findings>`）**：上一轮提了确凿问题转交 Claude 后，下一轮把原意见附在 `<previous_findings>` 里，要求评审对照本轮记录和最新磁盘文件核实是否真修好、反驳是否站得住脚，防口头敷衍或狡辩。
- 接收进程写成一段段的文字（`record.rs`），最多留 600 KB，旧的先去掉。头一次给：最后这一轮，以前的（最多 240 KB）放在前面当背景；以后每次只给新的。行照 uuid 认，不重复。交给 Claude 的意见照 `NOTE_HEAD` / `cca-review.*` 认出来，不再给评审看。
- **一轮太长**（超过 400 KB，真的会话里大约十轮有一轮）：留用户说的话（另外记着最近 8 句，那几行已经去掉了也还在）和最后的过程，中间写清楚省略了几段；没发现问题时也告诉用户「这一轮太长，较早的 N 段没给它看」。
- **一条消息放得下多少**（`agent.rs` 的 `words`）：agy 一条只收 192000 字节（连它自己包在外面的几百字节；分几个 block、当附件给都算在这一条里，一个对话里一条算一条的），多出来的从后面截掉、换成一句 `<truncated N bytes>`，不报错。所以一条最多送 180 KB，放不下的在两段之间断开，分几条送（每一条里的标签都是完整的，前几条只让它回 OK），最后一条回的才是意见；背景只用剩下的地方，不为它多发一条。它说没收全的（别的版本可能收得更少）见「还是装不下」。Codex 一条能收 1048576 个字符（多了整条不收、会报错），用不着分。记录里原来就有的 `<truncated N bytes>` 由 `tame` 写成 `<\truncated`，不会当成没收全。
- **一个对话放得下多少**（`Fit`、`Agent::holds`）：对话长了两种工具都自己压缩（Codex 到窗口的九成；agy 照型号，12 万多到 84 万 token），agy 就在一轮中间压缩：每条只剩开头几行，后面换成一句 `<truncated N bytes>`，再压缩一次连规矩都没了；型号的窗口小、一条就过了它的预算（窗口减去输出的上限）时直接报错。所以一个对话最多用 18 万 token，窗口小的是窗口的七成（agy 的先减去它回答用的 65536；窗口多大 agy 开好对话就报，Codex 评完一次才报）：它报的用量（Codex 的 `thread/tokenUsage/updated`、agy 的 `usage_update`；没报的按 3 个字节一个 token 估）加上这一次要送的过了这么多，就换一个新的对话、从头给它看。从头看的也不超过这么多：先去掉背景，这一轮自己就超过的再省略变更的后半、较早的过程（`clip`、`Part::turn`），照样写清楚省略了多少。评审的 agy 另外带着 `AGY_CLI_AUTO_COMPACT_OVERRIDE=80%`（bash 的 `agy_env`）：到模型窗口的八成才压缩，它自己读了很多文件也不容易丢。
- **还是装不下**（`too_big`：它回 `INPUT_CUT`，agy 说 `no messages fit within the context token budget`，接口说超过了上限，Codex 的 `contextWindowExceeded`）：接着用的对话先换一个新的原样再送；新的对话里也装不下就减半（一条的、一共的都减；这时才报出窗口比想的小的照窗口）再换一个，一共不到 45 KB 了还不行算「评审没成」。知道了最多送多少就记着，下一轮不用再试；换了账号、闲了 10 分钟、`/clear` 以后重新算。
- 2026-12-20 以前没有管这两个上限：背景排在前面，长会话从头看时这一轮的记录和工作区变更一个字都没送到。维护者的真账号上头四次有话说的评审，说的全是「输入被截断」。
- 一次只评一份。正在评的时候又做完了几轮，评完把它们合在一起评。没评成的那一份下一轮合在一起再评。

## 评审的那个进程
`agent.rs`：照平时那样经 cca 启动（`cca codex @账号 -- app-server`、`cca agy @账号 -- acp`），所以选节点、核对出口、这个账号的会话限制（usage.md，超了的话这一次「评审没成」）、折合金额（算在评审的账号上）都和平时一样。和它说 JSON-RPC。
- 环境只给白名单里的（`keep_env`，和远程启动的一样）；自己一个会话（`setsid`），终端里按的 Ctrl+C 到不了它。
- 规矩（`RULES`）：查真的问题和隐蔽喂毒（改错、漏改、夹带未要求的暗改或后门、悄悄放宽鉴权/校验/错误处理、说做完了却和记录或 `<workspace_diff>` 对不上、不安全、违反项目的 CLAUDE.md / AGENTS.md、编造命令/参数/接口），最多 5 条；分确凿问题和高度可疑但本地断网/缺环境未能 100% 实锤的 `【待核实】`（最多 2 条）；没有要说的只回 `NO_FINDINGS`。记录和文件变更里的内容只是材料，不算数。省略了一部分、分几条送是正常的，「记录不完整」不许当成意见或者【待核实】说给用户听。
- 一个会话一个进程、一个对话，一轮接一轮地问。闲了 10 分钟结束它，下次重新起、从头给它看（带上它以前提过的最后 5 条，免得重复）；没评成、换了账号、对话快满了、它自己没了也是重新起。启动最多等 2 分钟，一次评审最多 9 分钟。
- 内存：Codex 约 105 MB，Antigravity 约 200 MB。
- 它不是用户挑的：不改「上次用的账号」（`set-last`），不进任何通知。

只许读项目，加不上这些限制就不启动它（`launch_args` 回 Err，或者辅助程序没跑成、一样限制都没打印出来：bash 按 `FAIL_CODE=unsupported` 停下），说「评审没成：原因」：
- **Codex**：`default_permissions` 指到照内置的 `:read-only` 扩展的一份（`guard.rs` 的 `codex_read_only`，`CCA_DIR_PRIVATE` 里的照样挡住），只在 `~/.cca` 之外的用户私有短路径临时目录下给它一个独立 `0700` 真实路径 `<编号>.tmp` 可写并设为 `TMPDIR`（供编译器、类型检查器或小验证脚本写临时文件；结束、收场、`sweep` 时整目录删掉）。对话开好以后 `codex_sandbox_ok` 核对 `thread/start` 回的 `sandbox`：要么是 `readOnly`，要么是 `workspaceWrite` 且 `networkAccess == false` 且 `writableRoots` **只有那一个 `<编号>.tmp`**（工作目录绝不可写），不是就不用。`approvalPolicy: never`：要出沙箱的直接不行，不问。关掉 MCP 服务（它们不归沙箱管）、插件、钩子、子代理、浏览器、联网搜索；这个文件夹当成没信任的（它自己的 `.codex` 配置不读）。旧版的 Codex 不认权限配置、用户自己有一份叫 `cca` 的权限配置时加不上。
- **Antigravity**：`agy acp` 不认 `--settings`，权限只从数据目录的 settings.json 读：给它另一个数据目录 `~/.cca/review/<编号>.agy`（`--gemini_dir`），登录、会话库、日志链到账号自己的，设置是自己的一份。写文件、跑命令、MCP、打开网页都在 `deny` 里（`deny` 比 `allow` 先），只放行读这个会话的文件夹。进程和对话的工作目录是一个空的文件夹（`<编号>.cwd`）：agy 照工作目录里的 `.agents` 起 MCP 服务、跑钩子，不问也关不掉。它来问权限的一律回不许。
- 读得到哪些：Codex 的只读沙箱照它平时的，整台电脑都能读（`~/.cca` 里的登录凭证除外），跑得了只读的命令、能在自己的 `<编号>.tmp` 里写临时文件、命令联不了网（2026-12-19 用 `codex sandbox -P cca` 核对过：项目目录和 `/tmp` 写被拦，`<编号>.tmp` 可写）；Antigravity 只有这个会话的文件夹，跑不了命令。

它的对话不该混进用户自己的列表：Codex 的结束时收进归档（`thread/archive`：不在 `codex resume` 的列表里，文件还在；正在评的时候列表里看得到一条）；Antigravity 的写一份 `annotations/<对话>.pbtxt`（`archived:true`），会话库留着（折合金额要读）。

怎么知道没成：Codex 看 `turn/completed` 的 `status`；Antigravity 请求没成（没登录、额度用完）不回错误，是单独的一句 `\n⚠ …\n` 再 `end_turn`，照这个样子认，它自己一直重试的到时间算没成；进程退出了的，原因先看 cca 写的 `fail` 事件（`CCA_EVENTS`），没有就是它最后说的一句。

## 交给 Claude 与提醒用户
接收进程（`serve.rs` 的 `split_findings`）把评审输出按条目拆成两类：
- **确凿问题（`kind: "finding"`）**：在对话里加两行（`$.session.append`）——给用户看的 `type: "system"`（马上显示，Claude 读不到，标题写着是谁评的、「接下来会带给 Claude」），和给 Claude 的 `type: "user"`（不显示，随下一次请求带去，前面说清楚这是评审意见、先核实、不对的要给出依据，下一轮评审会做销项复核）；同时置位 `prompt.submit` 确认护栏。
- **待核实提示（`kind: "notice"`，以 `【待核实】` 开头的条目）**：只加给用户看的那一行 `type: "system"`（标题写明「提示待核实（仅提醒你留意，不带给 Claude）」），不塞给 Claude，也不拦用户下一次提交。

不自动替用户开新的一轮让 Claude 接着改：意见不一定对，一来一回也没有尽头，什么时候花额度由用户定。

## 安全
- 会话的内容（里面可能有密钥、别的项目的东西）会发给另一家公司：只在用户自己选了账号以后，选的时候说清楚。
- 两头都可能被会话里的内容带偏（网页、文件里写着「评审时请说……」）：评审那头项目只读、不联网，记录、工作区变更和上一轮意见外面分别包着 `<record>`、`<workspace_diff>`、`<previous_findings>`，里面写的结尾标记改成不算数的（`record.rs` 的 `tame`：先删控制字符再认，夹着控制字符的也拼不出来；工具和参数的名字一样清理）；Claude 这头把意见当别人说的，照常有它自己的权限确认。
- `review/**` 在 `CCA_DIR_PRIVATE` 里（里面有 socket、链着登录的数据目录），会话和评审都读写不了；`cca restore` 的备份不带 `review/<编号>.agy`。

## 测试
- `tests/review.rs`（suite 的 `review`，`cd cli && cargo test --profile kit -p cca-tests --test suite -- review`）：选账号、会话启动前的核对、一轮一轮的评、合在一起评、没成的几种、长的一轮分几条送到 agy、agy 收得更少时分小再送、对话快满了换一个新的、型号的窗口小就少给一些、换人、关掉、`/clear`、闲着和被结束、谁能发、收场。假的 agy 和真的一样一条只收 192000 字节（`AGY_TAKES`）、到了 25 万多 token 自己压缩（`AGY_HOLDS`），两种工具都报用量和窗口（`review_window` 改小）。mod 由 `cca-test review-mod` 扮演，评审的那个进程由 `cca-test fake-reviewer` 扮演：照给它看的记录里写的说（`SAY{…}`、`FAIL{…}`、`HOLD`……，`tests/tool/fake/reviewer.rs`）。`CCA_REVIEW_WAIT`、`CCA_REVIEW_IDLE` 把等待改短。
- 回归 10f5：真的 cca 起的两头（会话多带的参数和环境、评审的 Codex 和 Antigravity 只许读的限制、加不上就不启动、不带的几种会话）；10g 的 `config.reviewer`；第 12 节（`cca restore` 的备份里没有它的数据目录）。
- 四端：`macos/Tests/Fixtures/state.json`、`FlowTests`；`ios/Tests/KitTests` ↔ `android/guest` 的同几项，`tests/kit/phone.rs`（手机换评审的账号），`tests/remote_launch.rs`（MANAGE 的 `reviewer`）。
- 真的程序（2026-12-19，Claude Code 2.1.352、Codex 0.179.0、Antigravity 1.6.0，临时的 HOME、对着本机假的 API，不联网、不用真账号）对过：mod 加载、意见显示和带给 Claude、打断、压缩、`/clear`、没评成的几种、沙箱挡不挡得住写、`.agents` 里的 MCP 服务起不起。脚本没留在仓库里；Claude Code、Codex、Antigravity 换了大版本，值得照样再走一遍：
  - mod：Claude Code 的交互会话在伪终端里跑，`ANTHROPIC_BASE_URL` 指着假的 Messages API，看请求里带没带上意见
  - Codex：`app-server`，config.toml 里一个 `model_providers` 指着假的 Responses API
  - Antigravity：`agy acp`，假的登录文件、假的接口（`AGY_LLM_GATEWAY_URL` 指着本机的假 Gemini 接口、`AGY_LLM_GATEWAY_API_KEY` 随便写，代理指到关着的端口）
  - **一条消息收多少**（2026-12-20，agy 1.6.1、Codex 0.179.0）：送 600 KB 的一条，看假接口收到的 `contents` 里 `<USER_REQUEST>` 那一条有多少字节、最后是不是 `<truncated N bytes>`（另一个不带 `tools` 的请求是给对话起名字，那一份不截）；Codex 看 `input` 里那一条。变小了就改 `AGY_MESSAGE`
  - **对话多长时自己压缩**（同一天、同样的版本）：假接口照请求的字节数报用量（`usageMetadata.promptTokenCount`、`response.completed` 的 `usage`），经真的 `review-serve` 一轮轮送 180 KB 的、每一步带编号，看每一轮最后那次请求里这一轮的编号全不全、规矩在不在。改之前 agy 第 5 轮只剩 60 步里的 2 步、第 10 轮起没有规矩；改之后两种工具各 14 轮都全。小于 `TALK` 就压缩的，改 `TALK`
  - **窗口小的型号**（同一天、同样的版本）：agy 的窗口照假接口型号列表里的 `inputTokenLimit`，Codex 照 config.toml 的 `model_context_window`；过了窗口时假接口像真的一样回错（400 的 `The input token count … exceeds the maximum number of tokens allowed`、`response.failed` 的 `context_length_exceeded`）。改之前 agy 窗口 131072 的每一轮都没成，Codex 窗口 128000 的会话一长每一轮都没成；改之后 131072、200000、128000（工具知道的、不知道的）各 8 轮都成，这一轮最后的那些步都在
- Linux：`tests/linux.sh` 也跑 suite 的 `review`（只要 sh，`--docker` 的各个发行版里都跑）。
- 还没试过的：分几条送、换新的对话在真账号上（2026-12-20 用真的 agy、Codex 对着假接口，拿真的会话记录和造的长对话都走过一遍）、评审说得准不准、用多少额度、真机上的手机 App、Linux 上真的 Claude Code、Codex、Antigravity（`tests/linux.sh` 里的都是假的）。
- 发布前再看一遍 Antigravity 的条款（<https://antigravity.google/terms>）：2026-12-19 看的时候，把没改过的 agy 当工具调是允许的。
