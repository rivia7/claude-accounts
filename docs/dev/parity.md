# 三种工具的功能对照（Claude Code / Codex / Antigravity）

原则（根目录 CLAUDE.md「账号表和工具」那一条）：三种工具一样的地位。Claude 有的功能，Codex（ChatGPT 账号）、Antigravity（`agy`）能做的都要做；新功能三种一起做、一起测，列工具的文案三种都列（`cca help`、README 两份、App、手机、PROTOCOL、docs/dev）。上游做不到、cca 的规矩不许的，给 `Tool` 加开关、用 `FAIL_CODE=unsupported` 说清楚，并在下面「做不了的」写明卡在哪、等什么，不能默默只做 Claude 的。补上一项、发现新的差异，就改这一份。

2026-11-28 照代码和文档核对（HEAD 2e4c2b9，VERSION 3.7.13：4e9da05 的「三种工具一样的地位」在这一版发布了）；之后补上的（3.8.0-beta.3 发布）：Antigravity 的远程启动带开场白、`cca agy settings fix`、`cca agy key` 和还原时删它的测试、文案里漏了的 Antigravity、Antigravity 的每周用量（每组额度各记一份）、Linux 上测 Antigravity（`tests/linux.sh`，2026-11-28 在测试机上 53 条全过）、Codex 和 Antigravity 的凭证防护（isolation.md「Codex、agy 的凭证防护」；Linux 上的 Codex 也加）、出口地区的名单按工具分（network.md）、Antigravity 的权益页（`cca agy billing`）。再之后：Codex 的凭证防护在 ~/.cca 落在能写的地方时把它本身写成只读（原来「还没补的」第 1 条，isolation.md「Codex、agy 的凭证防护」）。2026-11-29：`cca agy install-cli` 用官方安装脚本实测装上了（clients.md）；Antigravity 的开场白、凭证防护、开关下重新登录、福利页（原来叫开发者计划的权益页）在登录着的账号上核实过（原来「还没补的」第 1 条的大半：launch.md、isolation.md、accounts.md、usage.md）；ChatGPT App 里本地的 Codex 任务起的会话带着 `creator_user_id`、对得上 cca 打开 App 的那个账号，折合金额照样认得出（原来的第 2 条，cost.md「ChatGPT App 起的 Codex 会话」）；Codex 压缩过的会话记录（`.jsonl.zst`）折合金额也读了（cost.md）；邮箱助手补上了 ChatGPT、Gemini 的账号（验证码复制到剪贴板，原来「做不了的」里的一条，mail.md「验证码」）。2026-12-01：Codex、Antigravity 的本次金额（原来「还没补的」第 4 条，cost.md「状态栏里的本次金额」）。2026-12-02：客户端更新加上了 Gemini 桌面 App（clients.md）；`cca agy app`、App 的账号页不再说「Gemini 账号没有桌面 App」，改说 cca 还不能按账号打开它（下面「做不了的」）。2026-12-11：Gemini 账号能按账号打开 Antigravity App 了（`cca agy app`、启动器「Antigravity 别名」、App 的账号页，4.0.22，desktop.md「Antigravity App」；原来「做不了的」第一条的一半，Google 的 Gemini App 还不能）。2026-12-13：4.0.23 加过 Gemini 的 App 窗口（`cca agy gemini`、启动器「Gemini 别名」），4.0.24 去掉了：和网页版是同一个网页，Gemini 账号用网页版（desktop.md「Gemini 的 App 窗口（4.0.23 加、4.0.24 去掉）」）。差异是怎么实现的（`Tool`、bash 的 `TOOL` 和 `tool xxx`）见 accounts.md「三种工具的差异」。

## 写新功能时
- 先按三种工具想：要么三种都做，要么给 `Tool` 加能力开关（照 `has_app`、`has_api`、`has_usage`、`has_cost`，`_gui state` 的 `features`），做不了的那种 `FAIL_CODE=unsupported`，再在「做不了的」写一条。App、手机只看 `features`、`can` / `can_why`，不按工具名猜（gui-contract.md）
- 测试三种都要有：Codex 的在回归 10f、Antigravity 的在 10f2（假 `agy` 是 `cca-test fake-agy`），Linux 上的在 `tests/linux.sh`
- 文案：列工具的地方三种都列；只有一两种有的，写明另一种为什么没有（像「Antigravity 没有快速模式」）
- 再核对一遍的做法：`Tool`（`cli/src/core/tool.rs`）的开关；`cca` 里 `[ "$TOOL" = … ]`、`case "$TOOL"`、`FAIL_CODE=unsupported` 的分支；各份 docs/dev 和 PROTOCOL 的 `features` / `can_why`；漏写的文案 grep 只列了两种的写法（「Claude Code、Codex」「claude / codex」「Claude、ChatGPT」「Claude / Codex」「Claude、Codex」），去掉带 agy、Gemini、Antigravity 的行；PROTOCOL 里的 `cca [codex] …` 照它开头的约定也指 `cca agy …`

## 对照
✓ 做了，✗ 没有（下面「还没补的」或「做不了的」里有它），— 这个工具没有这回事；括号里是做法不同的地方。

| 功能 | Claude Code | Codex | Antigravity |
|---|---|---|---|
| 添加官方账号、在账号的 Chrome 里登录（补 `login_hint`） | ✓ | ✓（经 app-server） | ✓（授权码贴回终端） |
| 服务器上登录（`login-page`） | ✓ | ✓ | ✓（授权码） |
| 登错号、登录失效 | ✓（失效分不清，`nolimits`） | ✓（`auth`） | ✓（`auth`：agy 打出登录网址） |
| 第三方 API 账号 | ✓（带 `env`） | ✓（Responses 接口，没有 `env`） | ✗ |
| 官方账号记下备查的 API key | ✓ | ✓ | ✓ |
| 记下的 key 经 Team 同步给别的设备（keyshare） | ✓ | ✓ | ✗ |
| 设备标识、共享白名单、配置三方合并 | ✓ | ✓ | ✓ |
| 跨账号续接（换个账号接着做以前的会话） | ✓（`--resume`、`--continue`：别的账号的换成脱敏的副本，isolation.md） | ✓（`cca codex resume` / `fork`：0.168 起 Codex 自己的列表里只有当前账号的，cca 列出所有账号的，别的账号的分叉一份，accounts.md「Codex 的跨账号续接」；会话里的 `/resume` 不行，见「做不了的」） | ✓（`--continue`、`--conversation`：会话库共用，agy 不分账号） |
| 续接以前的会话（`cca resume`，App 和手机「会话与评审」里的「续接」：用原来的账号、在原来的文件夹里打开，账号没有了的先选一个；accounts.md「续接以前的会话」、launch.md「在手机上续接会话」） | ✓（关了状态栏时认不出它是不是还开着） | ✓（`cca codex resume` 照旧是 Codex 自己的；归档了的要先 `codex unarchive`） | ✓（`cca agy resume` 只列它的；有的会话库里没记文件夹：终端里在当前文件夹打开，手机上续接不了） |
| 继承的环境变量过滤、启动前查设置、`settings` 的说明 | ✓ | ✓ | ✓（只有 `gcp` 一类） |
| `settings fix` | ✓ | ✗（TOML，见「做不了的」） | ✓（只去掉 `gcp` 一类） |
| 挡住 `~/.cca` 里的凭证（`CCA_DIR_PRIVATE`，isolation.md） | ✓（`--add-dir`、`--disallowedTools`） | ✓（`-c` 定义、选中的权限配置，macOS、Linux 都加；扩展 `:workspace` 的再把 ~/.cca 本身写成只读；用户自己定了沙箱时不加、说一句） | ✓（`--settings` 的 `permissions`；终端里的命令也挡住，2026-11-29 在登录着的会话里核实） |
| 出口检测、纯净度、DNS / WebRTC 泄露、不可用地区（各家自己的名单，network.md） | ✓（claude.ai 的 trace） | ✓（chatgpt.com） | ✓（www.cloudflare.com） |
| 时区跟出口（账号的 Chrome、桌面 App 带出口的 `TZ`，`tz`，isolation.md） | ✓（Chrome、Claude App） | ✓（Chrome、ChatGPT App） | ✓（Chrome、Antigravity App） |
| 打开前比对（账号的浏览器、桌面 App 的时区和语言跟出口所在地对不上时先问再打开，isolation.md） | ✓ | ✓ | ✓ |
| 代理中转（账号的节点经中转、Cloudflare 的优选 IP 或者网络直连连，`cca relay`、`cca team relay`，relay.md） | ✓ | ✓ | ✓（按节点，和工具无关：三种一样） |
| 账号浏览器的资料（编号、本机的备份和恢复、导出和导入，`browser`，browser.md；macOS 上的官方账号） | ✓ | ✓ | ✓ |
| 换成独立浏览器的安装引导、按账号固定的配置和它经 Team 的同步、给账号指定机型和 macOS 的版本、自动更新内核和每个账号的开关（`browser setup`、`browser config`、`browser kernel auto`，browser.md）；浏览器服务的套餐（按独立浏览器的个数，三种工具一起算） | ✓ | ✓ | ✓ |
| 账号浏览器和云端自动同步、所有账号一起看、一键备份、立即同步、全部同步（`browser sync`、`browser list`、`browser backup --all`、`browser sync now [账号 | --all]`：三种工具的账号一起，browser.md） | ✓ | ✓ | ✓（Google 的登录绑着设备，换到别的 Mac 上可能要重新登录） |
| 模型检测（旗舰、次旗舰像不像要的那个系列，查「降智」：`fingerprint`，fingerprint.md；频率经 Team 共用、每天自动检测两次、检测完清理、阈值每种工具一个、这台设备上排队一个一个来，三种工具一样） | ✓（Fable、Opus；`--safe-mode`、不给工具、换成检测用的系统提示） | ✓（Astra、Sol；换成检测用的说明文件，关不掉的 `exec` 用过的回复不算） | ✓（Carbon、Neon；换不了系统提示、关不了工具：用过工具的回复不算；2026-12-05 真账号上跑通了） |
| 账号风控、同工具多账号关联图谱、启动前 6 级拦截与 30 天封号墓碑防连坐（`risk`，risk.md；按工具独立分域，第三方 API 账号豁免，Team 双通道端到端加密同步活跃时间线与墓碑，四端一致；启动前的 1～5 级三种工具都默认不查，`cca risk set intercept on` 打开：维护者 2026-12-26 要的） | ✓（默认查；跨号会话污染可选 `resume.rs` 派生脱敏副本，启动前不查时自动派生；捕获 `OAuthAccountOnHoldError` 等结构化封禁特征） | ✓（默认不查，`cca risk set codex on` 打开：维护者 2026-12-25 要的；跨号 `codex resume` 污染可选自动 fork 副本；捕获 `account_deactivated` 等结构化封禁特征） | ✓（默认不查，`cca risk set agy on` 打开；跨号续接污染可选剥离 `--continue` / `--conversation` 改开新会话；捕获 `ACCOUNT_DISABLED` 等结构化封禁特征） |
| Claude 墓碑（账号用了多久、哪些被封了、花了多少，按套餐、按来源对比：`risk cemetery`；标记套餐和来源、选它属于哪个 Team：`risk mark`；risk.md「Claude 墓碑」，四端都有） | ✓ | 没做：它只统计 Claude 账号，退出 1（`unsupported`）；封号记录照记，移出或删除以后补标记的、套餐和来源的标记也没有（只给它用） | 同左 |
| 触发 SafeGuard 的次数（今天、本周、本月、历史）和按次数退避的提醒（`risk safeguard`、`risk set safeguard`，risk.md「SafeGuard」，四端都有） | ✓（第三方 API 账号也数） | 没做：维护者要的是 Claude 账号的；Codex 拒绝时回的是普通的话，会话记录里没有能认的记号，退出 1（`unsupported`） | 同左 |
| 查用量 | ✓（5 小时、本周、分模型） | ✓（5 小时、本周、重置次数） | ✓（几组额度） |
| 额度在 Team 的设备之间同步（哪台设备查到了，没登录这个账号、没装这个工具的设备也看得到，usage.md「额度同步」，四端都有） | ✓ | ✓ | ✓（登录信息里看不出套餐：套餐照 Team 里看得出的设备放的那份带着） |
| 每周用量统计（`usage_weeks`、用量统计页） | ✓ | ✓ | ✓（每组额度各记一份：`usage_weeks_groups`，usage.md） |
| 周结算提醒、额度用完 / 恢复的通知 | ✓ | ✓ | ✓（看用得最少的那组） |
| 套餐档位 | ✓ | ✓ | ✓（要经 cca 开过交互会话，或 Team 里别的设备记下） |
| 重置额度 / 看重置次数 | ✓（`limit-resets` 开网页） | ✓（`reset`） | — |
| 账单页（订阅附带的 API 额度） | ✓ | ✓ | ✓（Google Builders Hub 的福利页） |
| 折合金额（含经 Team 同步） | ✓ | ✓ | ✓（只认得出经 cca 启动的；Linux 上要 `sqlite3`） |
| 第三方 API 账号的折合金额（4.0.25 起经这台设备加入的第一个 Team 同步，名字一样的算一个账号；cost.md「第三方 API 账号」） | ✓（照会话开始的记录认账号） | ✓（照 notify 的 `--mark` 记下的对话认账号；对不上的老请求只有一个第三方 API 账号时算它的） | ✗（还没有第三方 API 账号：下面「Antigravity 的第三方 API 账号」） |
| 在终端里看折合金额（按账号、按模型的请求数、token、金额，cost.md「在终端里看」） | ✓（`cca cost`） | ✓（`cca codex cost`） | ✓（`cca agy cost`） |
| 会话用量（这台设备上每个会话各花了多少、在说什么：App 和手机「会话与评审」一页的「用量」、终端，cost.md「每个会话的用量」） | ✓（`cca cost sessions`） | ✓（`cca codex cost sessions`） | ✓（`cca agy cost sessions`；会话库里没有工作目录，账号同上只认得出经 cca 启动的） |
| 实际模型（每次请求选的模型和服务器报的、实际回答的模型是否一致：账号页和手机上的「实际模型」一节、终端，cost.md「实际模型」，四端都有） | —（会话记录里每次请求只有一个模型名，没得对：`cca cost actual` 是 `unsupported`） | —（同左：`cca codex cost actual`） | ✓（`cca agy cost actual`：会话库里两个名字都记着；Antigravity App 里的、不经 cca 启动的 agy 的认不出账号，单独一份） |
| 状态栏里的本次金额、上下文和 5 小时 / 每周的额度，模型检测疑似降智时最前面的提醒（cca 启动的会话，`cca cost line`，cost.md「状态栏里的本次金额」） | ✓（Claude Code 自己算的那个数，上下文照它给的最近一次请求；第三方 API 账号不带；用户自己配了状态栏的不加，这样的会话不记本次；提醒是红的） | ✓（0.172 起底栏由 cca 画：本次 cca 照会话记录算，上下文、额度照 Codex 给的快照；更早的版本底栏只有上下文和额度，金额在 App、手机、`cca remote list` 和结束时那一句里；用户自己配了底栏的不动，本次照样记；提醒 0.173 起是红的，0.172 和后面那一段同一个颜色，更早的版本没有） | ✓（本次 cca 照会话库算，上下文照 agy 给的 `used_percentage`，5 小时、每周的额度照现在这个模型那一组；用户自己配了状态栏的只显示用户的，本次照样记；提醒是红的） |
| 没有公开价格的自动审查按哪个模型估算（`cca cost review`，cost.md「自动审查的等效模型」） | —（没有这种请求） | ✓（`codex-auto-review`，默认按 GPT-6 Luna） | —（没有这种请求） |
| 设备统计（`devices`） | ✓ | ✓ | ✓（只有命令行会话） |
| 会话限制（官方账号同时运行几个会话、启动得多勤，`cca session-limits`：usage.md「命令行会话登记」） | ✓（自己的一份，默认的数更严：维护者 2026-12-25 要的） | ✓（和 Antigravity 一份） | ✓（和 Codex 一份） |
| 网页版（`web`） | ✓ claude.ai | ✓ chatgpt.com | ✓ gemini.google.com |
| 桌面 App 多开、启动器、程序坞整理 | ✓（Claude App） | ✓（ChatGPT App） | ✓（Antigravity App：它不认换登录的参数，cca 给每个账号一个自己的 HOME、把 `cca agy login` 的登录拷给它，后台的看守核对它的后台服务、它另开的浏览器走账号的出口；desktop.md「Antigravity App」。Google 的 Gemini App 还不能，见「做不了的」） |
| Team 给的登录密码，登录时在账号的 Chrome 里自动填（`cca team password`，3.8.9 起，team.md「登录密码」） | —（登录不用密码：登录邮件里的链接） | ✓（`auth.openai.com`） | ✓（`accounts.google.com`；登录完的授权码也接住，不用贴） |
| 邮箱助手（登录邮件转发到一个 Gmail，登录时 cca 认出来交出去） | ✓（登录链接：在账号的 Chrome 里打开） | ✓（验证码：复制到剪贴板，3.8.1 起；格式还没拿真实的邮件核对过） | ✓（同左，Google 发的） |
| 经 Swipt 在远程 iOS 设备上登录（`cca [codex\|agy] ios`、`login --ios`，Apple 邮箱用 Safari、其余用 Chrome，自动回传授权码并锁屏；登录时看得到手机的实时画面；脚本没走完时可以请一个 Gemini 账号看着屏幕接着做；哪台手机、怎么连可以由 Team 写好，`cca team ios`、`cca ios import`，按邮箱、三种账号共用：ios-login.md） | ✓（回调网址 / `code#state` 转交本机回调） | ✓（同左，经 app-server 的本机回调，支持 Team 登录密码） | ✓（从手机 Chrome 取回授权码写给 `agy` 的 stdin，支持 Team 登录密码） |
| 远程会话（会话宿主、接入、手机） | ✓ | ✓ | ✓ |
| 普通屏幕（不进全屏，输出留在终端的回滚里、手机上拖着看不卡：远程启动的总是，终端里启动的照 `cca remote inline`，4.0.2 起：remote.md「普通屏幕」） | ✓（`--settings` 里 `"tui": "default"`） | ✓（`--no-alt-screen`：帮助里有它的版本；旧的照旧全屏） | ✓（本来就不进；共享的设置里 `altScreenMode` 是 `always` 时改回 `default`） |
| 屏幕上自己滚的一块，在手机、Mac App 的远程会话里直接拖着翻（2026-12-31：ios.md「滚动」的「屏幕上自己滚的一块」） | ✓（/btw 的面板、评审的窗口） | ✓（翻着看的几屏：Ctrl+T 的记录、/diff、要你同意的改动。它的 /btw、/side 本来就写进终端的回滚里，照旧拖着看） | ✓（/btw，按 Tab 展开了的） |
| 做完了 / 在等你推给接着它的地方 | ✓（cca 带的钩子） | ✓（notify；在等你只在宿主里） | ✓（状态栏的命令） |
| 远程会话的内容简介（会话的标题，会话列表里写在名字下面、终端上面那一行写在文件夹后面：remote.md「会话的内容简介」） | ✓（终端标题） | ✓（notify：生成的标题、会话库里的名字） | ✓（状态栏命令：`conversation_title`，没有时查 `annotations` 和摘要库） |
| 这台 Mac 上弹通知（`popup`） | ✓（cca 带的钩子；用户自己的钩子已经会弹的那一种不弹） | ✓ | ✓ |
| 在等你等一会儿再推：马上答了的不推，一件事一条（remote.md「Codex、Antigravity 的通知」「cca 自己带的钩子」） | ✓（Claude Code 自己：确认、提问没人答 6 秒后才发 `Notification`；它停着等你，这一轮不会先「做完了」） | ✓（在等你只在宿主里：宿主照 OSC 7501 压着 6 秒；这一轮停在等你决定上时「做完了」咽下；子代理、生成标题这些另起的会话做完了不推） | ✓（`AGY_ASK_WAIT` 6 秒；要你确认、问你问题（会话库里等你答的 ask_question）时排着的「做完了」撤掉） |
| 远程会话的别名（`cca remote rename`、App 和手机上的「重命名…」，3.9.5 起：remote.md「会话的别名」） | ✓ | ✓ | ✓（记在宿主那里，和工具无关） |
| 会话共享（给 Team 里的设备看或者操作，经一次性链接给 Team 外面的人只能看：remote.md「会话共享」） | ✓ | ✓ | ✓（宿主管着，和工具无关） |
| 远程会话里贴图片（别的机器、App、手机上的剪贴板、拖进来的图片，3.9.5 起：remote.md「贴图片」） | ✓（贴进来的图片路径） | ✓（同左） | ✓（同左） |
| 远程启动（模板；启动时从授权目录里选项目，4.2.8 起：launch.md「在哪个文件夹里启动」） | ✓ | ✓ | ✓ |
| 远程启动带开场白（`line`） | ✓（`-- 开场白`） | ✓（同左） | ✓（`--prompt-interactive=开场白`，launch.md） |
| 模板另外设模型、思考强度（3.9.5 起，launch.md「模型、思考强度、快速模式」） | ✓（`--model`、`--effort`） | ✓（`-m`、`-c model_reasoning_effort=…`） | ✓（`--model`、`--effort`） |
| 模板另外设快速模式 | ✓（`--fast-mode on\|off`） | ✓（`-c service_tier=…`） | ✗（agy 没有快速模式：`Tool.has_fast` 是 false，`choices.agy.fast` 是 false，App 不给这一项，`--fast` 说「Antigravity 没有快速模式」） |
| 定时任务（到点照会话模板开一个会话，把写好的一句话交给它做；账号自动挑临期的、剩得多的，基础套餐不用；改动放在单独的 git 分支里：`cca schedule`，四端都有，schedule.md） | ✓（17 个现成的任务，有现成命令的直接用：`/simplify`、`/doctor prompt-audit`……） | ✓（16 个：`/fewer-permission-prompts` 只有 Claude Code 有；别的写成平常的话。只有它的登录里写着订阅到哪天，快到期的也先用） | ✓（16 个，同左；订阅到哪天不知道） |
| 多账号协作：当领队（`cca swarm`，swarm.md：cca 注入派活的 MCP 工具；手机经带「协作」的模板开） | ✓（`--mcp-config=`，免确认的 `--allowedTools`） | ✓（`-c mcp_servers.cca_swarm.*`，工具不用批准） | ✗（见「做不了的」：MCP 只从共享的配置读） |
| 多账号协作：当队员（那个账号自己的会话，在自己的 worktree 里；改文件不问、命令等你；额度用完就停下） | ✓（`--permission-mode default` 加 worktree 的 `Edit`；worktree 记在账号的 `.claude.json` 里信任；额度用完照 `StopFailure` 钩子、会话记录认） | ✓（沙箱里的命令直接跑，出沙箱才问：见「做不了的」；worktree 经 `-c projects={…}` 信任；额度用完照 OSC 7501 的 `error`、会话记录认） | ✓（`--mode accept-edits`；worktree 经 `--settings` 的 `trustedWorkspaces` 信任；额度用完的样子离线看不到，照出错和 `classify` 认，真账号上还没核对） |
| 多账号协作的看板：别人新贴的进上下文（swarm.md「共享看板和判别器」：新开、压缩以后给快照，平时只给新的） | ✓（`--settings` 的 `SessionStart`、`UserPromptSubmit`、`PostToolUse` 钩子） | ✓（`-c hooks={…}` 带着 cca 算好的信任记录：0.175.0 起，探测说认才加；还是弹「Hooks need review」时宿主替队员选不信任、告诉领队） | ✓（只当队员：worktree 里的工作区插件的 `SessionStart`、`PreInvocation`，压缩以后看会话记录的 `CHECKPOINT`；不在 git 仓库里时没有，见「做不了的」） |
| 多账号协作的看板：自己看、贴（`swarm_post`、`swarm_board`） | ✓（领队、队员：`--mcp-config=`） | ✓（领队、队员：`-c mcp_servers.cca_swarm.*`） | ✓（只当队员：插件的 `mcp_config.json`，`permissions.allow` 放行；第一轮用不了，见「做不了的」） |
| 多账号协作：队员被模型的 safeguards 拦下（宿主照会话记录认、贴结果、记下，这次协作里同一类的活判别器躲开；swarm.md「Claude 的 safeguards」） | ✓（2.1.341 的 `refusalRetry`、`model_refusal_fallback`：重试、换成后备模型、停下等人选） | ✗（Codex 没有拦下以后整个会话换模型、停下等人选的事：拒答只是一条回复，照常贴结果） | ✗（同左；Antigravity 里的 Claude 模型判别器照 Claude 算、一起躲开） |
| 并行评审：被评审的会话（每做完一轮请选定的另一种工具的账号看一遍，做很久的一轮中途也看，意见显示在会话里、用户同意了才带给模型，状态栏里写着谁在评、上次有没有问题，配对过的手机收到通知；`cca [codex\|agy] reviewer` 选由谁评审，启动时带 `--review` 的会话才评审（4.1.28 起；命令行、App、远程启动、协作的领队都能打开），review.md） | ✓（经 Claude Code 的 mod，每个会话一份；输入框上面的按钮定交不交，`/reviewer` 接着问它，`/reviewer --account` 列出能选的账号、用方向键换一个，`/reviewer --new` 让它从头开始） | ✓（2026-12-21 起，经它的钩子 `UserPromptSubmit`、`PostToolUse`、`Stop`：意见在它用完下一个工具时显示，停着的在下一句话时，一句话开头写 `+评审` 才交给模型，正在做的这一轮里就到，写 `+重开评审` 让它从头开始，写 `+换评审` 列出能选的账号、写编号换一个，远程会话里点按钮、选菜单；没有接着问它的窗口、用方向键选的名单：钩子开不了窗口，只能显示一段字） | ✓（2026-12-21 起，经全局的插件 `~/.gemini/config/plugins/cca-review` 的 `PreInvocation`、`Stop`：同 Codex） |
| 并行评审：当评审的账号（在项目的副本里跑命令、跑测试，命令不联网；模型、思考强度选得了；同一种工具的会话不评：要的是另一家的模型来看） | ✓（2026-12-21 起，给 Codex、Antigravity 的会话评：后台的交互会话（伪终端里的 Claude Code，不用打印模式），它的沙箱；快速模式选得了；网页只开几个写文档的网站，官方账号另有它的网页搜索） | ✓（`app-server`，它的沙箱；快速模式选得了；网页只有它自带的搜索、查的是存好的；第三方 API 账号也行，不带搜索） | ✓（`acp`，自己的一份设置、它的沙箱；没有快速模式；网页一个一个打开，只许公网上的 https；`swiftc` 在它的沙箱里跑不起来） |
| Team：账号表、别名、固定节点、给了马上加进来 | ✓ | ✓（马上加进来：3.7.13 起） | ✓（同左） |
| Team：恢复默认别名（在几个 Team 里时选用哪个的，以后跟着它改） | ✓ | ✓ | ✓（没有启动器要跟着改名） |
| 配置向导、`cca install` 先问加哪种 | ✓ | ✓ | ✓ |
| 辅助安装（`install-cli`） | ✓ | ✓ | ✓（安装脚本会往 shell 的配置文件里加一行 PATH，clients.md） |
| 客户端更新：终端里的命令 | ✓ | ✓ | ✓（3.6.15 起） |
| 客户端更新：桌面 App | ✓ | ✓ | ✓（Google 的 Gemini App，3.9.1 以后；后台检查 Google 会限流，这时那一行让用户点「立即检查」，clients.md） |
| App：总览、账号页、用量 | ✓ | ✓ | ✓（几组额度） |
| App：用量统计页 | ✓ | ✓ | ✓（每组额度一行） |
| App：折合金额页 | ✓ | ✓ | ✓ |
| 手机：总览、账号、折合金额 | ✓ | ✓ | ✓ |
| 手机：用量统计 | ✓ | ✓ | ✓（每组额度一行） |
| Linux 上的测试（`tests/linux.sh`） | ✓ | ✓ | ✓（假的 agy 是回归里那个 `fake-agy`） |
| 卸载、还原 | ✓ | ✓ | ✓ |

## 还没补的（能做，先后照用处排）
1. **真机核对 Antigravity 剩下的**：`agy update` 从旧版升上来（1.5.19 时装不回旧版，等下一个版本，clients.md）；两个 Gemini 账号会不会经 agy 的 authstore 互相影响（accounts.md「还没核实的」，要有第二个 Gemini 账号）；没开 Cloud 结算的账号上福利页是什么样（usage.md「API 额度」）
2. **拿真实的邮件核对邮箱助手的验证码规则**（3.8.1 起，mail.md「验证码」）：OpenAI、Google 的发件地址、标题、正文的说法是照公开的说明写的；头一回用时跑 `cca codex mail test` / `cca agy mail test`，不认的照真实的邮件改 `MAIL_RULES`。验证码只放进剪贴板，用户自己粘贴（cca 往网页里填的只有 Team 给的登录密码）
3. **拿真的登录页核对自动填 Team 给的登录密码**（3.8.9 起，team.md「登录密码」）：Google 的邮箱页、密码页 2026-11-30 在真的页面上走过一遍（team.md「真的登录页上试过的」，照它改了三处）；还没试过的：OpenAI 的密码页、agy 登录完跳到的那一页上接授权码（要一次真的登录走到底）。头一回真用时看一遍，不对的照真的页面改 `fill.rs` 的 `decide`
4. **拿真的 Codex、agy 核对本次金额**（2026-12-01 做好，cost.md「状态栏里的本次金额」）：Codex 的底栏加的几项（照 0.172 的程序写的；2026-12-02 用真的 0.172.0 起过：都认，上下文那两项画出来了，额度那两项要 ChatGPT 登录才画、还没看到）、notify 起的时候这一轮的会话记录写完了没有（结束时会再读一遍）只用假的 codex 测过；agy 的上下文、周额度、本次 2026-12-02 用真的 1.5.21 核对过（一句话的会话，cost.md「状态栏里的本次金额」Antigravity 那一条：`used_percentage` 就是 `/context` 的那个数，额度的桶名、`model` 的写法照实际的改了测试，本次和会话库对得上；agy 自己的 `cost` 订阅的账号不给），Claude、Orchestrator 模型时 `model` 的写法和状态栏刷新时会话库写好了没有也看过了（都写好了）；还没看过的：GPT 模型时 `model` 的写法（这个账号没有 GPT 的模型）
5. **Antigravity App 剩下的**（4.0.22，desktop.md「Antigravity App」）：App 的设备标识（安装号、机器号）还没按账号固定；客户端更新里还没有它（它有自己的更新器）；代理另开的浏览器、App 里发消息还没在真账号上试过（2026-12-11 在真账号上走过打开、登录、出口，desktop.md）
6. **并行评审的 Codex、Antigravity 会话、Claude Code 当评审和一轮做到一半时的评审在真账号上走一遍**（2026-12-21 做的，review.md「Codex、agy 的会话」「Claude Code 当评审」；中途的 2026-12-28，「一轮做到一半时」）：真的 Codex 0.179.0、agy 1.6.1、Claude Code 2.1.353 在离线的实验里（假的 API）核对过钩子收到的字段、显示出来的样子、Claude Code 的评审 mod 领话和它的沙箱；经 cca 一路起来的：Claude Code 当评审 2026-12-22 用真的 2.1.355 离线走过（第三方 API 账号、假的 API；4.1.6、4.1.7 给副本记的信任不管用，每一轮都没评成，这一次才看出来），Antigravity 的会话那一头同一天用真的 1.6.2 离线走过（没经 bash 起），Codex 的只在 suite 里用假的程序测过；2026-12-28 三种工具的会话都用真的程序（Claude Code 2.1.358、Codex 0.180.0、Antigravity 1.6.4）离线从头到尾走过一遍（没经 bash 起）。意见在会话闲着时到的，要等下一句话才显示：两种工具都没有随时往会话里写的办法
7. **定时任务在真账号上走一遍**（2027-01-01 做的，schedule.md「没验证的、没做的」）：三种工具都只在离线的实验里（真的程序、假的 API）看过开场白里的命令、自己报的状态，从头到尾的只用假的程序跑过；额度用完时各家停在哪一屏也没看过

## 做不了的（卡在上游或 cca 的规矩，条件变了再做）
- **Google 的 Gemini 桌面 App 按账号打开**：它（`com.google.GeminiMacOS`，客户端更新里管它的更新，clients.md）不在沙盒里、带着 `keychain-access-groups`，登录多半存在钥匙串里，没看到按资料目录分开的办法（2026-12-02 只看了签名里的权限，没实测）。2026-12-13 又看了 1.153.4 的程序：登录存在钥匙串的 `EQHXZ8M8AV.com.google.GeminiMacOS` 分组里（开几份、拷几份都共用这一份），App 里有自己的换账号；联网经 URLSession / WebKit，照系统的代理设置（只有 gRPC 那一段读 `HTTP(S)_PROXY`），出口也分不开（只看了程序里的字和签名的权限，没实测）。所以 Gemini 账号用 Gemini 开网页版（`cca agy web`，账号专属的 Chrome；4.0.23 开成 App 窗口的 `cca agy gemini` 4.0.24 去掉了，desktop.md）。要等它能按资料目录多开、登录也存在资料目录里（Claude App 多开只认 `--user-data-dir` 的规矩一样适用）。Gemini 账号的桌面 App 是 Antigravity App（4.0.22 起：它也不认换登录的参数，cca 给每个账号一个自己的 HOME，desktop.md「Antigravity App」）
- **Antigravity 的第三方 API 账号**：`api_problems` 拒收对象，`AGY_INHERITED_RE` 挡着 `GEMINI_*`、`GOOGLE_API_KEY`。agy 要是只从环境变量读 key，就违反「密钥绝不进命令行和环境变量」：先核实它有没有像 Claude 的 `apiKeyHelper`、Codex 的 `auth.command` 那样从命令里拿 key 的办法，有才做
- **Antigravity 记下的 key 经 Team 同步**：派生密钥要一个只有登录了这个账号的设备才知道的身份（`Tool.share_ident`：Claude 的 `accountUuid`、Codex 的 `chatgpt_user_id`）；agy 的登录文件里 cca 只读邮箱、不碰 token，没有这样的身份（presence.md）
- **Antigravity 的重置额度**：Google 没有重置次数（`limit-resets` 回 `unsupported`）
- **Antigravity 的快速模式**（远程启动的模板，3.9.5 起）：agy 1.5.22 没有快速模式（没有 `--fast-mode` 这类参数、设置），模板只能设模型、思考强度（`Tool.has_fast` 是 false，
  `cca remote template add --fast` 说「Antigravity 没有快速模式」，App 的弹层里写着这一句）。agy 加了再补
- **Antigravity 的折合金额认账号、套餐**：会话库里没有账号的身份，只认得出经 cca 启动的那几次运行（不经 cca 的算认不出账号；同一个账号同一秒起的几个 agy 共用一份日志、互相盖掉，交互的会话靠状态栏记下的会话补上，打印模式、ACP 只能靠日志里剩下的）；套餐 1.5 起只有交互会话的状态栏给。都是上游给的信息不够，cca 已经尽量补了（cost.md、accounts.md「agy 的套餐」）
- **Antigravity 当多账号协作的领队**（2026-12-09，swarm.md「实测」）：agy 1.5.26 的 `--settings` 不收 `mcpServers`，MCP 服务只从
  `<gemini_dir>/config/mcp_config.json` 读，这个文件经 `AGY_SHARED` 共享（改它就是改所有会话的），工作目录、`--add-dir` 里的都不读。
  `cca agy swarm` 说「Antigravity 当不了领队」，Antigravity 的模板带「协作」说「Antigravity 当不了协作的领队」；能当队员。agy 能从启动参数加 MCP 服务了再补
- **Antigravity 的队员第一轮用不了看板的工具、不在 git 仓库里时看不到看板**（2026-12-10，swarm.md「共享看板和判别器」）：agy 的 `--settings` 不收
  `hooks`、`mcpServers`，只能经 worktree 里的工作区插件接；插件里的 MCP 服务第二句话起模型才看得到（派的活是第一句：开场白里说清楚，要问的
  写进最后的回复），钩子从第一句起就给。协作开在普通文件夹里时队员和领队在同一个文件夹，不往用户的文件夹里写插件：agy 的队员看不到看板、
  贴不了，它这一轮的结果照样由宿主贴上去。agy 能从启动参数加钩子、MCP 服务了再补
- **Codex 队员「每个命令都先问」**（第 7 条，swarm.md「放行程度」）：0.174 的 `-a` 只剩 `on-request`、`never`，`untrusted` 起不来；沙箱里的命令
  （worktree 可写、不联网）直接跑，要出沙箱才问。队员不加 `-s`（加了 cca 的凭证防护就让路）。Codex 再给出逐条确认的办法再改
- **Codex 会话里的 `/resume` 看不到别的账号的会话**（2026-12-18，accounts.md「Codex 的跨账号续接」）：0.168 起 Codex 写死了只列当前账号的，
  没有设置能关，它在 Codex 自己的界面里，cca 插不进去。退出来用 `cca codex resume`。Codex 给了开关再补
- **Codex 的 `settings fix`**：TOML 改写会丢注释，只说是哪几项、让用户手动删（isolation.md）
- **Codex 在等你（不在会话宿主里时）**：Codex 的 `notify` 只给一轮做完了；在等你只能靠宿主读终端里的 OSC 9（remote.md「Codex、Antigravity 的通知」），不放进宿主的会话 cca 看不到，只有终端自己的提醒。等 Codex 的 notify 给出在等你的事件再补
- **Codex 0.172 以前的底栏里的本次金额**：`tui.status_line` 只能挑 Codex 自带的几项，接不了外部命令，带金额的那两项只有企业版的工作区有；cca 只加上下文和 5 小时、每周的额度，金额在 App、手机、`cca remote list` 和结束时那一句里说。0.172 起用它的实验功能「自定义状态栏」补上了（2026-12-02，cost.md「Codex 的自定义底栏」：cca 的 MCP 服务画整条底栏，只有本次金额、上下文和额度那一段，`omit_tools_from` 让模型看不到这个服务）

## 只有一种工具才有、不用补的（厂商自己的功能）
- Claude：`limit-resets`（claude.ai 的用量页）、分模型的每周额度（`seven_day_opus`、`seven_day_sonnet`……）、`outdated_login_plan`、`cca cost hook`（Claude App 里的 Code 会话不写 `session-owner`，要它记下账号；Codex 的会话按 `session_meta` 的 `creator_user_id` 认，ChatGPT App 起的也带着它，cost.md）
- Codex：`cca codex reset` 和剩下的重置次数、profile、ChatGPT App 打开前要同意关掉 `system_proxy_fallback`
- Antigravity：几组额度（`quota_groups`）、状态栏的命令记套餐、登录存成文件的探测（`agy_probe`）、实际模型（2026-12-28，cost.md「实际模型」：会话库里每次请求既记着选的模型、也记着服务器报的模型名，`Tool.has_actual`、`features.actual_models`；Claude Code、Codex 的会话记录里每次请求只有一个模型名，对不出来，`cca cost actual`、`cca codex cost actual` 是 `unsupported`）
- 折合金额的补缺口（2026-12-01，cost.md「补缺口」）只有 Claude 要：Claude Code 有的请求不进会话记录，照它退出时写的合计补上；Codex 每次请求一条 `token_count`（维护者的 144 份会话记录里加起来和累计的一样多），agy 的会话库每次请求一行

## 反过来：Claude 比另两种少的
- 登录失效：Claude Code 的 `get_usage` 分不清是失效还是网络（`nolimits`，usage.md），Codex、agy 都说得清。上游

## 文案
- 2026-11-28 补齐了列工具时漏了 Antigravity 的地方（随 3.8.0-beta.3 发布）：`cca help`（第一行、`devices`、`clients status`，Codex、Antigravity 两节加了 `settings`）、`cca` 开头的注释、`cca restore` 说的 `key --show`；客户端更新（App 的页面和教程、README 两份、PROTOCOL 8）；折合金额（App、手机里「还没有……账号」，`cost_total` 是 null 的条件：PROTOCOL 2.2 / 3.5 和 Swift、辅助程序里的注释）；手机网页端的说明；macos/CLAUDE.md、macos/README.md、docs/dev 的几份；项目的 `.claude/hooks/tree-status.sh` 也认得出同一份检出里的 agy；补上 Antigravity 的每周用量以后，去掉了 App、手机的用量统计页和 README 两份里「暂时没有按周的统计」那一句
- 剩下只写了 Claude、Codex（或 Claude、ChatGPT）的，都是确实只有这两种的：第三方 API 账号、记下的 key 经 Team 同步（keyshare）、服务器上登录时的本机回调（agy 是授权码贴回）、测试里只造了这两种账号的用例
