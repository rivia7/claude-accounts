# 远程启动

配对的设备照这台机器上的模板新建一个会话：这台机器前面不用有人。起来的会话和在终端里启动的一样
（同一个账号的环境、出口、隔离），那一头马上接进去；这台机器上照样 `cca remote attach` 得到、`cca remote end` 得了。2026-11-26 维护者定的（「支持远程启动 cca，
并支持添加若干启动参数的模板」）。随 3.7.6 发布（2026-11-27），那时只给手机（iOS 上的 cca App，配对过的「访客」），iPhone 上的 App 在第六个 TestFlight 构建里（20261126.183151）；协议核心和真的 cca、真的服务器端到端测过（下面「测试」），真机、真的 LaunchAgent 还没试。
2026-11-27 维护者又定了 Mac 上的 App 也要能远程启动（「macOS 客户端也需要支持远程启动会话」）：配对过的电脑也能打开远程启动，装着 cca 的机器用
`cca remote launch`、Mac 上的 cca App 用「新建会话…」照那台机器上的模板起（下面「在别的机器上起」）；随 3.7.7 发布（2026-11-27）：真的辅助程序、真的服务器端到端测过（`a_machine_launches_a_session`），App 有契约测试和截图，两台真的电脑之间、App 里点「新建会话…」还没试。
同一天维护者又定了模板里不放账号（「远程会话模板中不需要指定账号，应该是在使用模版要启用远程会话时选择账号」）：起会话时那一头挑（下面「起的时候挑账号」）；
一起定的「同时至多 100 个会话」见 remote.md「一台设备 100 个会话」。随 3.7.10 发布（2026-11-27）：真的辅助程序、真的服务器端到端测过，两个 App 有测试和截图，真机、两台真的电脑之间还没试。
同一天维护者又定了新建模板要选归属的 Team（「新建模版需要选择归属的Team组」）：只有在这个 Team 的服务器上配对的设备看得到、起得了它。
随 3.7.12 发布（2026-11-28）。2026-12-02 维护者改了主意（「新建会话的模版，对被调用设备而言不需要区分 Team」）：模板不再分 Team（下面「模板不分 Team」），还没发布。
同一天维护者又说手机上结束不了照模板起的会话（「iOS端按照模版新建的远程会话，无法在iOS上结束」）：能操作的配对结束得了远程启动的会话（下面「起的会话」），
iPhone 上的 App 在终端页给「结束会话」；随 3.7.12 发布（2026-11-28）：真的辅助程序、真的服务器端到端测过，App 在演示模式里截图看过、模拟器里端到端测过，iPhone 上的 App 在第十一个 TestFlight 构建里（20261127.162027），真机上还没试。
2026-11-28 维护者又让手机能管理这台机器（「这几项继续做」，下面「远程管理」；做法是 Claude 提的，维护者还没看过）：随 3.8.0-beta.7 发布（2026-11-29）：真的辅助程序、真的服务器端到端测过
（`a_phone_manages_the_host`），Mac 上的 App 有契约测试，iPhone 上的 App 在第十六个 TestFlight 构建里（20261128.183933），真机上还没试。
2026-12-31 维护者要「会话与评审」里以前的会话能续接（下面「在手机上续接会话」，也用这个后台进程），随 4.2.6 发布，那时要单独打开。同一天维护者又定了两样
（「续接会话默认都是允许的，不需要额外加一个开关按钮；模板默认不指定目录，实际启动的时候可以选择授权目录的子目录项目启动」），随 4.2.8 发布：能操作这台机器的手机都能续接；
模板平常不写文件夹，启动的时候从授权目录里选一个项目（下面「在哪个文件夹里启动」）。

定下来的（别重新讨论）：
- 只能照模板起：那一头（手机、配对过的电脑）只挑模板、挑项目、挑账号、给窗口大小和一句开场白、开不开并行评审（4.1.28 起），参数都在这台机器上定好（`cca remote template`）。项目只能挑这台机器授权目录里的
  （2026-12-31 维护者定的：下面「在哪个文件夹里启动」；模板写了文件夹的就在那里，换不了），账号只能挑这台机器的账号表里模板那个工具的、会话走同一台服务器的（下面「起的时候挑账号」）。
  那一头给不了任意的命令、参数、授权目录以外的文件夹。续接以前的会话不照模板：手机只说得出是列着的哪个会话，文件夹、参数照旧是这台机器定的（下面「在手机上续接会话」）
- 授权目录只能在这台机器上加、去掉：手机、别的电脑改不了，只能在它们里面挑
- 只给能操作这台机器的配对：能看和操作（`incoming` 是 `control`）、单独打开过远程启动（`launch`，打开要同意：同意项 `remote_launch`，
  范围是配对编号，默认不同意）。改成只让看、不让接入时 `launch` 跟着清掉，改回来不跟着回来。3.7.6 还要是手机（`web`）；2026-11-27 起手机、电脑都行
  （`peers.rs` 的 `can_launch` 只看 `incoming`）
- 开场白放进参数：模板能带开场白（`line`）时，那一头给的那句交给客户端的参数（`template.rs` 的 `line_args`），不是起来以后往终端里敲。
  claude、codex：最后一个参数（`-- 开场白`），参数里还没有一句话的才能带（除了选项和选项的值没有别的参数，也没有 `--`）。参数里已经有一句话的再接一句：
  claude 只拿头一句、那一头给的那句不理（2.1.332：多出来的参数它不拦也不用），codex 起不来（0.172.0：`unexpected argument`），所以不给带（`template.rs` 的 `has_words`）。
  agy 不认参数里的话（1.5.18：`agy -- 一句话`、`agy 一句话` 都报 `unexpected argument`、退出码 2，没登录也是先查参数；话只能经 `-p` / `--print`、
  `-i` / `--prompt-interactive` 或者标准输入给）：开场白是一项 `--prompt-interactive=开场白`（以 `-` 开头的也不会被当成选项）；参数里已经有
  `-i` / `--prompt-interactive`、有不是选项的参数或者 `--` 的不给带（`agy.rs` 的 `agy_line_ok`）。2026-11-28 离线核对过（临时 HOME、代理指向关着的端口）：
  伪终端里 `--prompt-interactive=-看看 README` 照常进到界面（没登录：登录页），参数不报错；登录了的 agy 把它当头一句发出去（`agy --help`：「Run an
  initial prompt interactively and continue the session」）：2026-11-29 维护者在登录着的账号上核实了（agy 1.5.19，`cca agy @别名 --prompt-interactive="请只回复 CCA"`：
  这一句当第一句发了出去，回的是 CCA；远程启动给的是同一项参数）
- 服务器不为它改：启动器在每台走得到的 Team 服务器上登记成一个“会话”（`relay_host`，占这台设备的一个会话名额：3.7.10 起的服务器 101 个，以前的 8 个）；
  那一头和它握手、说要起哪个，跟接入会话一样
- 模板的摘要（`h`）：那一头列出来以后这台机器上改了模板，拿旧的摘要来起是 `changed`，不照改过的起
- 模板不分 Team（2026-12-02）：不管在哪个 Team 的服务器上配对的设备都看得到、起得了它；能挑的账号照旧只有会话走那台服务器的（下面「模板不分 Team」）
- 新会话的大小是那一头说的（列 20～500、行 5～300）：iPhone 上的 App 记着在会话里打字那一刻的窗口（新的宿主就是那时照手机排会话）；从没打过字照屏幕算、高只算一半（键盘会弹出来）。
  `cca remote launch` 用这个终端的大小；Mac 上的 App 用上一次在「远程会话」页开的终端的大小，还没开过是 120x36
- 刚起的会话服务器可能还不知道：手机接入时服务器说 `no_session` 不算会话结束，45 秒内每 1.5 秒再问（CcaRemoteKit `Attachment` 的 `fresh`；
  还没列到的先只列那一台电脑，列到了拿说明里局域网的地址直接连：`RemoteClient.learn`）；
  `cca remote launch` 是先等它在 `relay_list` 里出现再接（`start.rs` 的 `FRESH_FOR`、`FRESH_GAP`，同样的 45 秒、1.5 秒）
- 起的会话的环境只带白名单（`KEEP_ENV`，下面「起的会话」）；模板、日志里没有凭证，不进 `CCA_DIR_PRIVATE`
- macOS 上后台进程是用户的 LaunchAgent，Linux 上是用户 crontab 里的两行（`@reboot` 和每 10 分钟一次 `serve --if-down`）：都不用 root

## 模板（`cca remote template`）

- 存在 `~/.cca/remote/templates.json`（600，改之前拿 `Lock`）：`{"v":1,"templates":[{"id","name","tool","dir","args","at","model"?,"effort"?,"fast"?}]}`
  （后三项 3.9.5 起、设了才有，下面「模型、思考强度、快速模式」）。
  `id` 是 8 个小写十六进制字符；`dir` 是绝对路径，要已经在，空的（4.2.8 起，平常都不写）是启动的时候选（下面「在哪个文件夹里启动」）。账号不在模板里（起的时候挑）：3.7.9 及以前的模板带着的 `account`、3.7.12～3.9.0 的带着的 `team` 读的时候不理、存的时候不再写
- 辅助程序 `cli/src/cmd/remote/template.rs`（`remote-template list [--json | --team 编号] | add 名字 工具 文件夹 [--replace 编号] [--model 模型] [--effort 思考强度] [--fast on|off] (-- 参数… | --args-line 一行) | rm 名字或编号`，
  照位置认：名字、参数那一行本身是 `--` 也认得对；`--replace`（还有旧版的 App 给的 `--team`：认得、不理）在参数前面，先后都行）；bash 的 `remote_template`：`cca remote template [list [--json]]`、
  `add [--name][--tool][--dir][--replace 编号] [-- 参数… | --args-line 一行参数]`（名字、工具没写的在终端里 `ask`，文件夹不问，界面 App 都给全；3.7.9 及以前的 App 还会给 `--account`、3.7.12～3.9.0 的还会给 `--team`：认得、不理）、`rm 名字或编号`。
  `add` 的 stdout 是 `编号<TAB>名字`（存好以后才说）；终端里的 `list` 一行是 `编号  名字  工具  文件夹  参数`（没写文件夹的那一栏是「启动时选项目」）
- 参数两种给法，只能用一种：一项一项放在 `--` 后面（终端里），或者照 shell 的写法写成的一行（`--args-line`：界面 App 一律用它，弹层里的那一行原样给），
  辅助程序 `sh_split` 拆（`shlex.split` 的 POSIX 规则：不展开 `~`、`$`、通配符；拆不开说「参数里的引号没有配对」「参数最后多了一个 \」）。
  反过来 `args_line`（`list --json`）是 `sh_quote` 一项项拼的（要引的才用单引号），拆回去是原样：App 显示、修改都用它，不自己拆、拼
- 存之前查：名字 1～40 个字、不重复；最多 16 个（`MAX`）；参数最多 64 个、合起来 4096 字节；只能起交互的会话（`-p`、子命令这类跑完就退出的不行：
  `claude_interactive` / `codex_interactive` / `agy_interactive`）；参数过得了启动前的检查（`args_problems`：带着参数的 launch-check 比不带的多出来的问题）
- 用不了的（`problem`，先后照这个）：`no_account`（这个工具一个账号都没有）、`no_dir`（写着的文件夹没了）、`no_roots`（没写文件夹，又没有授权目录；4.2.8 起）、`bad_args`（共享的设置变了也会这样）、
  `no_relay`（这个工具的账号的会话都不经哪个 Team 的服务器）。3.7.12～3.9.0 还有 `no_team`。
  `list --json` 给界面 App（PROTOCOL 9.4）：`templates[]` 多 `args_line`、`line`、`digest`、`problem`，`team`、`team_name` 和顶上的 `teams` 总是 null（3.7.12～3.9.0 的 App 照它当模板没有归属），`launcher` 是 `{running, templates, peers}`，`dirs` 是授权目录（4.2.8 起）；
  给 3.7.9 及以前的 App 的 `account` 是空字符串、`account_key`、`account_name` 是 null（它当这个模板的账号没了：改模板时要先选一个账号才存得了，选的 cca 不理）
- 摘要 `digest`：`hex(SHA256(紧凑 JSON [工具, 文件夹, 参数数组]))` 的前 16 个字符（名字不算：改名不算改过；没写文件夹的那一项是空的；3.7.9 及以前账号也算在里面）；
  另外设了模型、思考强度、快速模式的，数组多第 4 项 `{"model","effort","fast"}`（只放设了的，照这个先后）：没设的模板摘要和以前一样，升级后不用重新挑

## 模型、思考强度、快速模式

2026-12-03 维护者要的「新建会话模版支持设置默认模型和思考强度和快速模式」。模板可以另外设这三样（都可以不设：不设的照工具自己的设置——
用户的设置文件、上次 `/model` 选的）。存在模板里（`model`、`effort`、`fast`），起会话时放在 `--` 后面、模板的参数前面（`Template::knob_args`）：

| | Claude Code | Codex | Antigravity |
|---|---|---|---|
| 模型 | `--model 名字` | `-m 名字` | `--model 名字` |
| 思考强度 | `--effort 档` | `-c model_reasoning_effort="档"` | `--effort 档` |
| 快速模式 | `--fast-mode on\|off` | `-c service_tier="priority"`（开）/ `"default"`（关） | 没有（`unsupported`，parity.md） |

- 几档思考强度三种工具都是 `low`、`medium`、`high`、`xhigh`、`max`（`EFFORTS`；Claude Code 2.1.335 的 `--effort`、Codex 0.173 的 `model_reasoning_effort`、
  Antigravity 1.5.22 的 `--effort`）。工具的差异在 `Tool` 的 `models`（弹层里给的建议，照各工具 `/model` 列的先后，静态的：模型名换得勤，填别的也行）、
  `efforts`、`has_fast`；`list --json` 的 `choices` 原样给 App（PROTOCOL 9.4）
- Claude Code 开着快速模式、模型写的是别名时，起的时候换成有快速模式的那一代（`core/tool.rs` 的 `FAST_PIN`、`fast_model`，2026-12-22）：`opus` → `claude-opus-5-5`，`[1m]` 留着。
  别名跟着最新的那一代走：Claude Code 2.1.354 起 `opus` 是 Opus 5.6，它的快速模式在 Anthropic 自己的接口（含订阅）上还没开放，只有 Google Cloud 上有（[Fast mode](https://code.claude.com/docs/en/fast-mode)）。离线实测（2.1.354）：`--model opus --fast-mode on` 用的是 5.6、标准速度，
  只在屏幕底下有一行小字（「Opus 5.6 runs at standard speed · /fast switches to Opus 5.5」）；设置文件里写着 `opus` 再加 `--fast-mode on` 的，Claude Code 自己留在 5.5、是快的；`--model claude-opus-5-5 --fast-mode on`（带 `[1m]` 的也是）是快的。
  存的、摘要、给人看的那一句还是写的那个。不换的：写全了的名字（要的就是它）、第三方 API 账号（`opus` 指的是它自己的模型）、写在模板参数里的 `--model opus`（参数一个字不改地给工具）、
  没设快速模式的。并行评审的 Claude Code 用的是同一个 `fast_model`。最新的 Opus 有了快速模式就去掉那一行
- 存之前查（`knobs_of`）：模型 1～64 个字、前后没有空白、不以 `-` 开头（不然会被当成选项）、不带控制字符和看不见的排版字符（`model_ok`）；思考强度是那几档之一；
  快速模式只给有它的工具、值是 `on` / `off`；参数里已经写了同一样（`args_knobs`：Claude Code、Antigravity 的 `--model`、`--effort`、`--fast-mode`，
  单横线、`=值` 也算；Codex 的 `-m`、`--model`，`-c` / `--config` 后面的 `model`、`model_reasoning_effort`、`service_tier`）说「参数里已经设了…」：
  两处都写了不知道哪个算（工具自己是后面的盖前面的）。`--` 后面的不看。值是空的等于没给；`--replace` 整个换掉，没给的就是不设
- 读的时候（`row_of`）照样查：一项不对整个模板丢掉（和别的字段一样：文件被人改坏了，不能起一个和看到的不一样的会话）；`null` 当没设
- 给人看的一句（`knobs_text`：`模型 opus · 思考强度 high · 快速模式 开`）：终端里 `cca remote template` 一行的最后、`cca remote launch` 列的模板、
  Mac App 模板那一行和别的机器上的模板（`Texts.templateKnobs`）、iPhone 的「新建会话」里模板那一行（`Texts.templateKnobs`）
- 启动器的说明里模板那一行多 `mo`、`ef`、`fa`（设了才有，server/README.md「启动器」）：手机、别的电脑照它写给人看；起的时候启动器用的是自己的模板，
  对方给不了、改不了（摘要对不上就不起）
- 界面：Mac App 的模板弹层有 `choices` 时给三项（模型一行字 + 建议的菜单、思考强度、快速模式；PROTOCOL 9.4）；iPhone 上不改模板（模板只在电脑上改），
  只在挑模板时看到这一句

## 带「协作」的模板

Claude Code、Codex 的模板可以带「协作」（`--swarm-allow 工具:账号,… [--swarm-max N]`、Mac App 弹层里的「协作」一节）：起的会话当多账号协作的领队，
队员只能用圈的账号。存模板就算同意过；手机挑的领队的账号这一次不当队员，圈的只剩它（或者账号表里都没了）时不起，LAUNCHED 的 `code` 是 `swarm`。
存法、摘要、说明里的 `sw`、起的命令见 docs/dev/swarm.md「从模板开」

## 模板不分 Team

2026-11-27 维护者定过每个模板归属一个 Team（「新建模版需要选择归属的Team组」，3.7.12～3.9.0）；2026-12-02 改了主意（「新建会话的模版，对被调用设备而言不需要区分 Team」）：
模板是这台机器的，不分 Team。

- 看得到、起得了的：不管在哪个 Team 的服务器上配对的设备。给那一头的说明照旧按服务器各算各的（`LaunchDoc::build`）：能挑的账号只有会话走这台服务器的
  （下面「起的时候挑账号」），这个工具一个这样的账号都没有的模板不放进这台服务器的说明；起会话时 `launch` 只认编号、摘要
- 3.7.12～3.9.0 存的 `team`（写坏了的也一样）读的时候不理，下次存的时候去掉；旧版的 App 给的 `--team`（哪怕是这台机器不在的 Team）认得、不理。
  `list --json` 的 `teams`、`team`、`team_name` 照旧给、总是 null：那时的 App 照「旧版 cca」处理（不让选 Team、不带 `--team`），不用升 `GUI_API`
- 不在哪个 Team 里也建得了（那时的 `NO_TEAM_WHY` 去掉了）：用不了，`problem` 是 `no_relay`
- 打开远程启动之前说那台设备能用几个模板：`remote-allow --show` 最后多一列这个配对在哪个 Team 的服务器上，bash 照它 `remote-template list --team 编号` 数
  （有地方启动、这个工具有会话走那台服务器的账号的：和给它的说明里的一样）

## 起的时候挑账号

2026-11-27 起（3.7.10）：模板不带账号，那一头起会话时挑。

- 能挑的（`template.rs` 的 `picks`）：模板那个工具的账号表里的账号，照账号表的先后，会话走这台服务器的（`relay.rs` 的 `session_hub`：Team 给的走那个 Team 的，
  这台机器自己的、第三方 API 的走「家」）。别的 Team 给的（会话走那个 Team 的服务器）不在里面：在那个 Team 的配对上挑
- 说明里多一项 `accounts`（server/README.md「启动器」）：说明里的模板用到的工具的能挑的账号，一个工具最多 16 个（`PICKS_MAX`），各带按配对算的编号
  （`status.rs` 的 `account_tag`：和手机「账号」页里同一个账号的编号一样，手机照它找头像、额度；换别名不变，别的配对、服务器看不出是哪个账号）、工具、
  短名字、账号摘要（Team 给的才有）。一个能挑的都没有的模板不放进说明。模板那一行的 `a`、`aid` 留给旧版的 App、cca（它们不认 `accounts`）：
  能挑的只有一个时是它的短名字和账号摘要，几个时 `a` 是「启动时选账号」（`ANY_ACCOUNT`）、没有 `aid`
- LAUNCH 多一项 `a`（挑的账号的编号）。启动器（`launch.rs` 的 `pick_account`）照这个配对的密钥算各个能挑的账号的编号来找：找不到是 `no_account`（删了、换了邮箱，
  或者是别的配对的编号），找到了但会话不走这台服务器是 `other_hub`；没说的（旧版的 App、cca）能挑的只有一个就用它，一个都没有是 `no_account`，几个是
  `need_account`（叫它更新）。起会话前重读各个 Team 的配置（`forget_grants`：启动器常驻，`grants()` 一个进程只读一次，账号可能刚改归别的 Team）
- 那一头：iPhone 的「新建会话」选了模板再选账号（ios.md「新建会话（远程启动）」）；`cca remote launch … --account 账号`（下面「在别的机器上起」）；
  Mac 上的 App 的「新建会话…」（PROTOCOL 9.5）。那台机器的 cca 是 3.7.9 及以前的（说明里没有 `accounts`）时照旧：模板用它自己的账号，不用挑

## 在哪个文件夹里启动

2026-12-31 维护者定的（「模板默认不指定目录，实际启动的时候可以选择授权目录的子目录项目启动」），4.2.8 起：模板平常不写文件夹，那一头起会话时从这台机器的授权目录里选一个项目。
总在同一个文件夹里的照样能写进模板（`--dir`、Mac App 里的「固定一个文件夹」），那一头换不了；以前的模板都写着文件夹，照旧。下面的细节是 Claude 定的，维护者还没看过。

- 授权目录（`cli/src/cmd/remote/dirs.rs`）存在 `~/.cca/remote/dirs.json`（600，改之前拿 `Lock`）：`{"v":1,"dirs":["/绝对路径"…]}`，最多 16 个（`MAX`），根目录不行。整台机器一份，不分设备、模板、Team。
  `cca remote dirs [list | add 文件夹 | rm 文件夹]`（bash 的 `remote_dirs`，辅助程序 `remote-dirs`），Mac 的 App 在「远程启动」那一节里加、移除。加的时候不另外问：用得上它的只有同意过远程启动的设备，
  打开远程启动时问的那段话说了里面的文件夹都行、现在是哪几个。`cca remote template add` 在终端里、一个授权目录都没有时顺带问一个
- 能选的（`check`）：授权目录本身，和它下面哪一层的文件夹。隐藏的（`.git`、`.claude` 这些）、`..` 不行；照写的看一遍，链接都解开了再看一遍：经符号链接跑到外面去的不行。
  不在里面的是 `bad_dir`，已经没有了的是 `no_dir`。列的时候、起的时候各查一遍，不信那一头说的
- 列给人选的（`projects`）：授权目录本身、它下面一层的文件夹，再往下两层里的 git 仓库（项目分了组放的；仓库里面不再看）。不列隐藏的、链接、`node_modules` 这类（`SKIP`）、macOS 的包（`PACKAGES`）、
  主目录里系统的那几个（`HOME_SYSTEM`）。近 30 天开过会话的在前（折合金额统计好的：`Published::folders`），开在没列着的子目录里的把那里也列上，不能选的（隐藏的工作树、删掉了的）算它上面那个项目的。
  最多 400 个（`LIST_MAX`），没列出来的有几个写在 `more`
- macOS 第一次打开「桌面」「文稿」「下载」、iCloud 云盘、外接的盘里的文件夹会先问用户，没人答就一直等着。所以授权目录里面有什么只在那一头问的时候读：一个目录一个线程，合起来最多 8 秒（`LIST_WAIT`），
  没读到的只列它本身、说一声（`part`）。别处（`_gui state`、`template list`、启动器的说明、账号的状态）只看它在不在：`stat` 不问。后台进程起来时、授权目录改了时另起一个进程各打开一下（`remote-dirs peek`）：
  要问的趁人在电脑前就问
- 启动器的说明里这样的模板多 `"p":true`，`d` 只是给人看的一句「启动时选项目」（`ANY_DIR`）；一个授权目录都没有时不放进说明。那一头先问有哪些项目（LAUNCH 的 `{"v":1,"dirs":true}`，`launch.rs` 的 `projects_for`：
  只回给允许了远程启动的；不算起会话，`launch.log` 里不记），起的时候说选了哪个（LAUNCH 的 `d`）。`place`：没说的是 `need_dir`，模板写着文件夹又另说一个的是 `bad`。
  参数照选的那个文件夹再查一遍（`args_problems`；存模板时还不知道在哪，参数里写的文件在不在不算）。`launch.log` 里模板的名字后面写着选的文件夹
- 那一头：两个手机的「新建会话」里多一节「在哪个项目里启动」，点开是一页各个项目（最近用过的在前，能按名字查找；ios.md「新建会话（远程启动）」）；`cca remote projects [机器]` 列出来，
  `cca remote launch … --dir 项目`（下面「在别的机器上起」）；Mac 上的 App 的「新建会话…」（PROTOCOL 9.5）。只有一个能选时先选上；选的用不了了（`bad_dir`、`no_dir`），三端都再问一遍有哪些、原因留着
- 版本不一样时：旧版的 App、cca 照 `d` 显示「启动时选项目」，硬起的回 `need_dir`（叫它更新）；那台机器的 cca 是 4.2.7 及以前的，模板都写着文件夹（说明里没有 `p`），照旧
- 不做的：手机上加、去掉授权目录（放开哪些文件夹只由坐在那台机器前面的人定）；一个模板、一台设备一份授权目录

## 起会话时打开并行评审

4.1.28 起：给一种工具的会话选好由谁评审（`cca [codex|agy] reviewer`）不等于打开，启动时带 `--review` 的会话才评审（review.md「起会话时打开并行评审」），远程启动的也一样：
每次起的时候那一头定，默认不开。模板里不写它（`add` 时参数里 `--` 前面有 `--review` 的不存，说起的时候再定），摘要不变。

- 说明里多一项 `rv`（server/README.md「启动器」）：能挑的账号用到的工具里选好了由谁评审的，各由哪种工具的账号评审（`LaunchDoc.reviews`，`review.rs` 的 `reviewer_for`：选的账号不在账号表里了的不算）。
  只说是哪种工具：那台机器上的账号，配对的那一头不一定看得到。选了、换了由谁评审，说明跟着变（`stamp` 也看 config.json）
- LAUNCH 多一项 `rv`。启动器起之前再看一次（`launch_checked`）：没选、选的账号没了是 `no_reviewer`，不起一个没有评审的会话；开了的在 cca 的参数里加 `--review`（`spawn_session`，
  放在 `--` 前面；带「协作」的模板只给领队的会话开）
- 那一头：`cca remote launch … --review`（下面「在别的机器上起」）、Mac 上的 App 和两个手机 App「新建会话」里的「并行评审」。`rv` 里有选着的模板的工具时才给，下面一句说由那台机器上选好的哪种工具的账号评审、
  对话会发给它；默认关着，每次打开都是，不记
- 版本不一样时：那台机器的 cca 是 4.1.27 及以前的（说明里没有 `rv`）时没有这个开关，它选了由谁评审以后起的会话都评审；旧版的 App、cca 起的（LAUNCH 里没有 `rv`）没有评审

## 打开（`cca remote allow 配对的名字 launch on|off`）

- bash 的 `remote_allow_launch`：`py remote-allow --show 名字`（`配对编号<TAB>名字<TAB>web<TAB>incoming<TAB>launch`）认出是谁；打开时不是 control 的直接停（3.7.6 不是手机的也停），
  先把要做的说清楚（能用几个模板、没写文件夹的从哪几个授权目录里选、模板里有 `--dangerously-skip-permissions` 这类参数的话那一头起的也不问就执行、要装一个后台进程），再 `consent remote_launch 配对编号 … n`
- 改好（`py remote-allow 名字 launch on|off`，peers.json 那一行只在 true 时写 `"launch": true`）以后 `remote_launcher_sync`：`py remote-launcher wanted`（有要后台进程接着的配对，或者有开着的定时任务：
  退出码 0）就 `remote_launcher_install`，没有了就 `remote_launcher_remove`。配好手机、改 `incoming`、取消配对、cca 换了版本以后（`update_after`）也照配对表装卸，但用 `remote_launcher_sync keep`：
  装着的 LaunchAgent 不重写（plist 里是装的时候的 PATH、LANG：在 App 里、ssh 进来时跑的命令环境不一样，重写要先 `bootout`，正在起的会话会被打断），
  只有开关远程启动时才照这一次的环境换。Linux 上没装（crontab 里没有那两行）时卸载不碰 crontab（`remote_launcher_installed`）
- `cca remote` 的状态里多一句「远程启动开着」；`cca remote launcher [status]` 说哪几台配对的设备、后台进程在不在跑、几个模板、几个授权目录、最近一次；`cca remote launcher log` 列日志

## 后台进程（`cca remote launcher serve`）

- macOS：`~/Library/LaunchAgents/local.cca.remote-launcher.plist`（辅助程序 `remote-launcher plist cca的路径` 写：`ProgramArguments` 是 `[cca, remote, launcher, serve]`、
  `RunAtLoad`、`KeepAlive {SuccessfulExit: false}`（出错退出了才再起，正常退出——没有要接着的配对了——不再起）、`ThrottleInterval 30`、`AbandonProcessGroup`、
  `EnvironmentVariables {PATH, LANG, CCA_HOME}`（装的时候的）。`remote_launcher_install`：内容变了（cca 挪了地方、PATH 变了）才先 `bootout`、换文件；
  再 `launchctl bootstrap gui/<uid>`（已经装着时它说 `Bootstrap failed: 5`，不算）、`kickstart gui/<uid>/local.cca.remote-launcher`（没在跑的起来）。卸载 `bootout`、删掉文件、`py remote-launcher stop`
- Linux：`cron_tagged`（和内置代理开机起内核的那一行共用）管两行，记号 `# cca-remote-launcher`：`@reboot cca remote launcher serve --if-down`、
  `*/10 * * * *` 同样的一行（`--if-down`：已经在跑就不说话地退出）；装上时另外马上起一个（perl 的 setsid）。没有 crontab 命令时装不上，只说一句
- 只有一个：`launcher.lock`（flock；别的进程问它在不在跑时只拿共享锁、一下就放开）。状态在 `launcher.json`（600：进程号、开始的时间、每个 Team 的会话编号 `sids`——
  重启以后照旧用它，那一头不会多看到一个启动器）。`cca remote launcher serve` 在终端里也能直接跑（已经有一个时说一句就退出）
- 循环（`serve`）：每 3 秒（`CHECK_EVERY`）看配对表变了没有，照要接着的配对（`served_peers`：允许了远程启动、远程管理的，和能操作这台机器的手机——默认就能续接会话）算出要连哪几台服务器，一台一个转接进程（`remote-link --launcher`）；
  一台都不用了、也没有开着的定时任务就退出（退出码 0）。同一圈里看定时任务到点没有（`schedule/clock.rs`，schedule.md「到点」：另起一个进程去起它）。每 3 秒看辅助程序的文件还在不在、每 30 秒（`SELF_EVERY`）看 cca 换没换版本：没了、换了就收场、经 cca 重新执行自己（进程号不变，launchd 照旧管着）。
  转接进程退出码 3（这台服务器用不了：不在 Team 里了、太旧）的 600 秒后再试（`OFF_RETRY`；配对表变了马上试）。每 10 分钟顺带在后台和别的设备对一遍模型检测的结果（fingerprint.md「同步」）
- 转接进程（和会话的转接进程合用 `link.rs` 的 `Link`：看配对表、连服务器和退避、分子进程、收场）：照会话那样拿票据、连数据端口，ANNOUNCE 里给每个要接着的配对一份启动器的说明（最多 6 台：`PEERS_MAX`；允许了远程启动、远程管理的在前，只是能续接的手机在后、新配的在前：`in_turn`）：看配对表的时候顺便看模板文件、授权目录、各个工具的账号表、各个 Team 的配置变了没有
  （`template::stamp`），变了马上重算，不然每 60 秒（`DOC_EVERY`）重算一遍（文件夹没了、账号的别名变了也跟着变）；重算之前重读各个 Team 的配置（`forget_grants`）。那一头接进来（JOIN）分出一个子进程（最多 4 个、10 秒内最多分 8 次：`link.rs` 的 `MAX_KIDS`、`FORKS_PER_10S`，超了不理）：握手（只认这一个配对）、
  等它的头一个 LAUNCH（最多 20 秒，别的帧不理；缺了哪一项都是 `bad`）、现读配对表和模板再查一遍、起会话、回 LAUNCHED、断开，
  在 `launch.log`（600，64 KB 换成 `launch.log.1`）记一行 `时间  配对的名字  模板的名字  起了会话 编号前 8 位` 或 `没起（code）`（不记开场白、参数）。
  同一个配对两次接进来不到 3 秒（`JOIN_GAP`）：照样接、回 `rate`（不理的话那一头要等到服务器说启动器不在，说的原因就错了；这一次不算进间隔）
- 配对的密钥读不出来（钥匙串一时读不了：登录以后还没解锁之类）的配对先不接，30 秒（`link.rs` 的 `SECRET_RETRY`）后再读，不用等配对表变；
  启动器在 `launch.log` 里记一句（每个配对一次，读出来以前不再记）
- 查的先后（`launch`）：这个配对还让不让（`denied`）、一分钟里起成了 4 个没有（`rate`）、有没有这个模板（`no_template`）、摘要对不对（`changed`）、用哪个账号
  （`pick_account`：`no_account`、`other_hub`、`need_account`，上面「起的时候挑账号」）、文件夹（`place`：`no_dir`、`need_dir`、`bad_dir`，上面「在哪个文件夹里启动」）、参数（`bad_args`）、带了开场白模板却不让带（`bad`）、要打开并行评审却没选好由谁评审（`no_reviewer`）、
  这台机器走这台服务器的会话到上限没有（`busy`：`sessions_max`，同步配置时记下的服务器级别——sync.json 的 `level`——到 3 是 100 个，不到、没问到过是 7 个：
  3.7.10 起的服务器给一台设备 101 个、以前的 8 个，启动器自己占一个）、带协作的模板圈的账号还剩不剩（`swarm`，上面「带「协作」的模板」）、挑的官方账号单号并发会话满了没有（`account_busy`）或触碰新建频率窗口（`rate`，见 usage.md「命令行会话登记」）、起没起来（`spawn`：4 秒内等不到新会话的 socket）。给那一头看的话在 `fail_text`（`cca remote launch` 不用它：照 `code` 自己说，`start.rs` 的 `refused_text`）
- 会话的通道上（`link.rs` 的 `bridge`）不转 LAUNCH：接着一个会话的那一头起不了别的

## 起的会话

- `remote-host --headless --sid 编号 --size 列x行 工具 账号键 名字 -- cca [codex|agy] @账号键 [--review] -- [模型、思考强度、快速模式的参数…] 模板的参数… [开场白]`（`spawn_session`；
  另外设的那几样见上面「模型、思考强度、快速模式」；开场白：claude、codex 是
  `-- 开场白`，agy 是 `--prompt-interactive=开场白`），当前目录是模板写着的文件夹、那一头选的项目，
  自己一个会话（setsid），标准输入输出是 /dev/null。宿主直接起 cca（中间不隔别的进程）：会话里的钩子、状态栏命令往上找宿主时
  （`manage.rs` 的 `host_in`），宿主直接起的那个进程下面的才算这个会话的，再往下还有登记了命令行会话的 cca 的算套着另起的
  （remote.md「推到哪」）；这里要是隔了一层，远程启动的会话的通知、内容简介、本次金额就都认不到宿主了
- 环境只带 `KEEP_ENV`：`HOME USER LOGNAME PATH LANG LC_ALL LC_CTYPE TMPDIR SHELL SSH_AUTH_SOCK __CF_USER_TEXT_ENCODING COLORTERM TERM_PROGRAM TERM_PROGRAM_VERSION CCA_HOME CCA_HELPER CCA_KEYSTORE CCA_REMOTE_LAN TZ CCA_HEADLESS_LINGER CCA_HEADLESS_IDLE`，
  再加 `TERM=xterm-256color`、`CCA_REMOTE=1`、`CCA_REMOTE_HOSTED=会话编号`。后台进程的环境是 launchd / cron 给的，别的不该带进会话；`CCA_KEYSTORE`（密钥存成文件，只给测试）
  要和启动器一样：会话的转接进程照它找配对的密钥；`CCA_REMOTE_LAN`（只给测试）同理：转接进程照它开局域网直连的端口（remote.md「局域网直连」）。之后 cca 照常 `child_env`（isolation.md），客户端看到的和在终端里启动的一样
- bash 的 `remote_prepare`：`CCA_REMOTE_HOSTED` 有值时不再套一层宿主（已经在无头的宿主里了），但算在宿主里（Codex 的 `--hosted`）；这个变量只认这一次，unset 掉、不传给客户端
- 起的会话总是用普通屏幕（4.0.2 起，不进全屏：手机上拖着看的是本地的回滚，remote.md「普通屏幕」）：`CCA_REMOTE_HOSTED` 有值时辅助程序的 `inline_screen()` 是真，
  三种工具照它加参数；终端里启动的会话照 `cca remote inline` 的开关
- 无头的宿主（`host.rs` 的 `--headless`）：没有启动它的终端，大小先照 `--size`，之后照接进来的（remote.md 的「几个终端接着同一个会话」）。客户端退出时还没人接入过：
  留着等人接上来看它最后说了什么（`CCA_HEADLESS_LINGER`，默认 600 秒），接上的那一处收到退出码；一直没人接入：`CCA_HEADLESS_IDLE`（默认 900 秒）后照 `cca remote end` 那样结束
- 那一头结束得了它（2026-11-27 维护者说的「iOS端按照模版新建的远程会话，无法在iOS上结束」）：说明文件里记着 `headless`（`Meta.headless`），给能操作的配对的会话的说明里
  多一项 `"end": true`，转接进程只替这样的配对转 `END`（remote.md「结束一个会话」）：宿主照 `cca remote end` 那样结束它，那一头收到退出码（被 SIGHUP 结束的是 129）。
  iPhone 上的 App 在终端页右上角给「结束会话」（先问一句，ios.md「App」）。2026-12-09 起终端里起的会话也一样（能操作的配对都结束得了，`headless` 不再管这个，
  remote.md「结束一个会话」）；4.0.17 及以前的宿主只给无头的会话写 `end`

## 启动前先问（`risk_confirm`）

出模板的那台机器打开了启动前的检查（`cca risk set intercept on`，默认关着；risk.md「启动前 6 级交互拦截」）、发现了可以照样启动的风险时，启动器不起，回 `risk_confirm`，
带着问的几句和几种照样启动的办法（LAUNCHED 的 `risk`）。哪一头来起的都先问，选了照样启动的带着它给的授权（LAUNCH 的 `g`）再来一次：

- 手机弹对话框（`LaunchRiskPrompt`）。Mac 的界面 App：`cca remote launch … --json` 记一条 `consent` 事件就退出（2），App 的 `AlertPrompter` 弹对话框，同意了带着 `CCA_GRANT` 重跑；
  选「不启动」的弹层留着，能换一个账号。终端里当场列出来让人选编号，回车是不启动（1）。后两种都是 `start.rs` 的 `RiskPrompt`：事件要和 bash 的 `consent_choose` 记的一个样子，少了 `grant` App 就不认
- 几样风险一样一样地问。手机每次只带回最后选的那一项，前面同意过的由启动器写在后一样的每个授权前面（`launch_checked` 的 `prior`）；`start.rs` 自己都带着，问以前去掉同意过的（`unsaid`）
- 授权里写的是那一样风险的摘要（`wire_scope`，8 位），不写原文：原文里有账号的目录名（照邮箱起的）、节点名，手机只带得回 160 个字符以内、看得见的 ASCII（`grant_ok`）。
  启动器认出来以后换回完整的，起会话时给 cca 的是它自己算的那一份，不是那一头带来的
- 离上一次接进来不到 3 秒是 `rate`（`JOIN_GAP`）：手机自己等够了再来（`joinGap`），`start.rs` 带着授权再来时碰上了，等够了再说一次
- 4.1.29 及以前：Mac 的界面 App 不问、直接说没起成（事件里没有 `grant`，`startRemoteLaunch` 也没给 `prompter`），终端里没法照样启动：更新来起的这一头就好。
  两个账号共用的节点名字里有中文、空格、逗号的，怎么同意都起不来；手机上连着碰到两样的，来回问个没完：这两种要更新出模板的那台机器

## 在别的机器上起（`cca remote launch`）

2026-11-27 起：装着 cca 的机器也能当远程启动的那一头，用配对过的另一台机器上的模板在那台机器上新建会话（那台机器上
`cca remote allow 这台的名字 launch on`；那台的 cca 也要是这以后的：3.7.6 的不让电脑打开）。

- 列出来：`far.rs` 的 `fetch` 问 `relay_list` 时，会话的说明解不开的再用 `crypto.rs` 的 `launch_open` 试，解得开的是启动器（`FarLauncher`，一个配对认头一个）；
  `launcher_of` 照 server/README.md「启动器」读说明：编号、摘要、工具不对的、编号重复的丢掉，名字、账号、文件夹、参数照会话的说明那样去掉控制字符、截短，`more` 夹在 0～99；
  能挑的账号（`accounts`，`FarAccount`）同样丢掉编号、工具不对的和重复的，旧版的 cca 没有这一项（`None`：模板用它自己的账号）。
  账号的名字照会话那样换成这台机器上的别名（`rename_here`），那台机器说的留在 `host_account` / `host_name`。`remote-list --json` 多一项 `peer_launchers`
  （`manage.rs` 的 `launcher_entry`，PROTOCOL 9.1）；终端里的 `cca remote list` 有启动器时在 stderr 说一句去 `cca remote launch` 看模板
- 辅助程序 `cli/src/cmd/remote/start.rs`（`remote-launch [机器] [模板] [--dir 项目] [--account 账号] [--review] [--line 开场白] [--size 列x行] [--digest 摘要] [--json]`；bash 的 `cca remote launch` 原样交给它，
  关掉 fd 3）：不写模板时列出各台机器上能用的（`机器  编号  名字  工具  账号  文件夹  参数`，账号是起的时候能挑的那几个），写了照名字或者编号认（只有一台机器上有这个模板时不用写机器；
  机器照 `cca remote allow` 那样认：名字、配对编号的前几位）。`--account`（`pick_for`）认编号（`peer_launchers[].accounts[].id`）和名字（这台机器上的别名、那台机器说的名字；
  重名的要用编号）：能挑的只有一个时不用写，几个时不写是 64，没有这个账号 65；那台机器的 cca 是旧版（说明里没有 `accounts`）时不能写（64）。`--review`（`review_ok`）：说明的 `rv` 里有这个模板的工具才行，不然是 64，说那台机器上还没选由谁评审，或者它的 cca 是旧版。先查完（在不在终端里、开场白、模板的 `line`、启动器连没连着服务器）再连：不然起了接不进去。
  拿票据、握手（`attach.rs` 的 `dial`，和接入会话一样）、发 LAUNCH、等 LAUNCHED（`ANSWER_WAIT` 25 秒：启动器等 LAUNCH 20 秒、起会话最多 4 秒、读有哪些项目最多 8 秒），
  起成了再问 `relay_list` 等它登记好（`FRESH_FOR` 45 秒，每 `FRESH_GAP` 1.5 秒问一次：服务器给每台设备限了流，问得太勤别的命令会被拒），
  然后在这个终端里接进去（`attach_launched`：之后和 `cca remote attach` 一样）
- 在哪个项目里启动（模板没写文件夹的：`FarTemplate.pick`，说明的 `p`）：`--dir` 写路径（`~/…` 是那台机器的主目录：这台机器的 shell 把 `~` 换成了自己的，`home_tilde` 换回来）的原样说给那台机器、由它核对；
  写名字的先问那台机器有哪些项目（`projects_on`），照路径的最后一截、几截找（`FarProjects::find`：没有一模一样的再不分大小写；对上几个是 64、没有是 65）；没写的在终端里列出来问（输入编号，或者名字的一部分，
  只剩一个就是它；回车不启动，1），`--json` 的不问（64）。模板写着文件夹的不能 `--dir`（64）
- `cca remote projects [机器] [--json]`（`remote-projects`）：那台机器上能选的项目，一行一个，最近用过的在前；只有一台机器让这台远程启动时不用写机器。`--json` 是给界面 App 的（PROTOCOL 9.5）
- 退出码：1 问了、不启动，2 `--json` 的要先问用户（上面「启动前先问」），64 用法不对、对上了好几个模板（项目、账号），65 没有这台机器、这个模板（项目、账号）、那台机器没让这台远程启动（或者它的启动器不在），66 经服务器没成（连不上、那台机器不在线、
  没等到回话、45 秒还没登记好），67 那台机器不起（LAUNCHED 的 `code` 照这一头说：`refused_text`，比如 `changed` 是「模板在那台机器上改过了：刷新一下再起」；
  不认识的 `code` 用那台机器写的 `text`），69 不在终端里（不带 `--json` 时）。原因写 stderr，设了 `CCA_EVENTS` 时另记一条 `fail` 事件（`code` 是 `error`）
- `--json`（界面 App，PROTOCOL 9.5）：不接进去，等登记好以后打出 `{"version":1,"kind":"remote_launch","id":新会话的编号,"session":remote list 里它那一项或者 null}`；
  `--digest` 是 App 列出来时看到的摘要（不写时用这次现查到的）
- 同一个配对两次接进启动器不到 3 秒是 `rate`（启动器的 `JOIN_GAP`）：一次 `cca remote launch` 只接一回，要先问有哪些项目、要先问用户的多接一回（`start.rs` 等够了再接）。App 的 `remote projects`、`remote launch` 排着队、一次只跑一个
- 界面 App：`peer_launchers` 在「可以接入的会话」里自成一组（`RemoteSessionsPage` 的 `SessionGroup.launcher`，没有会话也有），标题旁边是「新建会话…」：
  弹层 `RemoteLaunchSheet`（`RemoteLaunchDraft`：挑模板，只有一个时先选上；挑项目：模板没写文件夹时，`AppModel.loadRemoteProjects` 跑 `cca remote projects … --json`，照授权目录分组、多的能找，选的用不了了（退出码 67）再读一遍；挑账号：这个模板的工具能挑的，只有一个时先选上，换了别的工具的模板、选着的不在能挑的里面了就不选，
  那台机器的 cca 是旧版时不挑、不给 `--account`；`reviews` 里有这个模板的工具时可以打开「并行评审」；能带开场白的写一句），`AppModel.startRemoteLaunch` 跑 `cca remote launch … --json`
  （`CcaCommand.remoteStart`），起好了照 PROTOCOL 9.3 接入（能操作）；要先问的弹对话框（上面「启动前先问」）；没成把 cca 说的原因写在弹层里、再查一次列表；`session` 是 null 时说一句、不接。
  要 `hello.remote_launch_machines`：3.7.6 的 cca 没有，App 照旧只给手机那一行「允许远程启动」，没有「新建会话…」

## 远程管理（`cca remote allow 手机的名字 manage on|off`）

手机（iOS 上的 cca App）让这台机器做 Mac 上的 cca App 做的那几样：马上查一次用量、马上统计折合金额、开关远程会话、开关状态栏里的本次金额（2026-11-30 起，和这个功能同一次做）、开关账号的时区跟出口（3.9.3 起，isolation.md「时区跟出口」）、改账号的别名、恢复默认别名（一个账号、所有账号一起：3.8.6 起，2026-11-30 维护者要的、和 Mac App 同一次做）、排账号的先后、
重置 ChatGPT 账号的额度、检测模型（新加的，fingerprint.md：和这个功能同一次做）、改模型检测的阈值（3.9.20 起，fingerprint.md「阈值」：和阈值同一次做）、改会话限制（4.0.22 起，usage.md「命令行会话登记」：和能调同一次做）、备份和恢复账号浏览器的资料（4.0.27 起，browser.md：和这个功能同一次做）、换账号浏览器的配置、给它指定机型和系统、开关自动更新内核（4.1.0 起，browser.md「配置的同步」「指定机型和系统」「内核的自动更新」：都和功能同一次做）、一键备份所有账号的浏览器、开关和云端的自动同步（4.1.1 起，browser.md「一键备份」「自动同步」：和功能同一次做）、全部同步（4.1.2 起，browser.md「备份和同步分开」：和功能同一次做）、立即同步一个账号的（4.1.12 起，同上）、换并行评审的账号、模型、思考强度、快速模式（新加的，review.md：都和功能同一次做）、换代理中转、换优先用哪个 Team 的中转、给走 Cloudflare 的中转测速和改优选 IP、测延迟（新加的，relay.md：和这个功能同一次做）、共享会话和停止共享（新加的，remote.md「会话共享」：和这个功能同一次做）、看和加、改、开关、删、现在就跑定时任务，合并或者不要它改的东西（新加的，schedule.md「手机上」：和这个功能同一次做）。
2026-11-28 维护者让做（「这几项继续做」，对着 ios.md「还没补的」里的〔操作〕：先是查用量、统计折合金额、开关远程会话，再往后是重置额度、改别名、排序）；
下面的做法是 Claude 提的，维护者还没看过。辅助程序、cca、Mac 上的 App 这一半有测试（下面「测试」），手机那一半（iOS 上的 App：哪里有这几个按钮、等回话、重置额度前在手机上问）见 ios.md「远程管理」。

这一份定的（维护者没看过）：
- 每台手机单独打开（配对表的 `manage`；同意项 `remote_manage`，范围是配对编号，默认不同意），只给能看和操作的手机（`web`、`incoming` 是 `control`：`peers.rs` 的 `can_manage`）；
  改成只看、不让接入时跟着清掉，改回来不跟着回来。配对过的电脑不给：电脑上的 cca App 只管它自己那一台
- 走远程启动的那条路：同一个后台进程（启动器）、同一份说明（多一项 `m`）、同样的接法（握手以后头一帧是 MANAGE），服务器不用改
- 启动器在这台机器上运行 Mac 上的 App 用的同一条 cca 命令：`cca [codex|agy] usage 账号… --json`、`cca cost sync --now --json`、`cca remote on|off`、`cca cost line on|off`、`cca cost review 模型`、`cca [codex|agy] tz 账号 on|off`（API 账号回 `unsupported`）、
  `cca [codex|agy] rename 账号 新别名|-`、`cca [codex|agy] rename 账号 --team Team 的编号`、`cca team reset-aliases [Team 的编号] --hub 这台服务器的 Team 的编号`、
  `cca team dropped delete|keep|park 工具:邮箱`（3.9.6 起，`delete` 3.9.18 起：Team 不再给、这台机器本来就有的账号删除、保留，3.9.17 及以前的手机请的是移出账号列表；删除和 `cca rm` 一样要同意 `dropped_delete`：cca 问的那几句交给手机问，手机上同意了带着 `g` 再来，启动器替它带上 `dropped_delete:账号目录名`；工具、邮箱由启动器照账号的编号找，第三方 API 账号回 `no_account`，不是还没定的——Team 又给回来了、在电脑上定过了——cca 说的 `team_no_account` 也转成 `no_account`，手机照它刷新）、
  `cca [codex|agy] reorder 账号…`、`cca codex reset 账号 --json`、`cca [codex|agy] fingerprint 账号 --json`、`cca [codex|agy] fingerprint threshold 百分比`、`cca [codex|agy] browser backup 账号`、`cca [codex|agy] browser restore 账号 备份的编号`、`cca [codex|agy] browser config team|own 账号`、`cca [codex|agy] browser config set 账号 --model 机型 --macos 版本`、`cca [codex|agy] browser kernel auto on|off 账号`、`cca [codex|agy] browser sync on|off 账号`（API 账号回 `unsupported`）、`cca browser sync on|off --all 工具:账号…`、`cca browser backup --all 工具:账号…`、`cca [codex|agy] browser sync now 账号`（4.1.12 起；API 账号回 `unsupported`）、`cca browser sync now --all 工具:账号…`（几个账号一起的：启动器把这台手机看得到的官方账号都写上，一个都没有是 `no_account`）、`cca [codex|agy] reviewer 工具:账号目录名 [--model 模型|default] [--effort 强度|default] [--fast on|off|default]`、`cca [codex|agy] reviewer off`（MANAGE 的 `t` 说是哪种工具的会话；和它同一种工具的账号回 `unsupported`）、`cca relay use 中转|direct`、`cca relay prefer`、`cca relay speedtest 中转`、`cca relay ip 中转 IP…|off`、`cca relay test`（都带 `--team Team 的编号 --local|--router`）、`cca remote share 会话 设备的编号… --for 多久 [--control]`、`cca remote share 会话 --link --for 多久 --json`、`cca remote unshare 共享的编号`。能不能改（Team 锁定的别名、要不要同意）照 cca 自己的规矩，不另写一份
- 检测模型一个账号要几分钟，那台机器上别的账号在检测时还要排着队等（fingerprint.md「排队」）：一般先回 `pending`。3.9.20 起它不拿 `manage.lock`（`remote-manage-run --free`），
  这期间别的管理照做，同一个账号再请一次由 cca 回 `fp_busy`（3.9.19 拿着，别的管理回 `running`）；结论随做完放的那一轮账号的状态（`fp`）
  到手机，一个都没检测成时 cca 的 `fail` 事件（`not_logged_in`、`port_closed`……）照下面的 `answer` 回给手机。手机只在账号的状态里有 `fp_can`（能远程管理、装了这个工具）时给这个按钮
- 账号只认这台手机看得到的（会话走这台服务器的，和「账号的状态」里的一样），用按配对算的编号：手机拿不到账号表的键、邮箱。排序只排这几个，看不到的（别的 Team 给的）在账号表里的位置不动；
  查用量不查第三方 API 账号（没有订阅的用量）
- 重置额度要同意（会用掉一次机会）：cca 不交互时记一条 consent 事件、不做；启动器把问的几句交给手机（`code` 是 `consent`），手机上同意了再来一次（`g`），
  启动器替它带上 `CCA_GRANT`——范围（账号）是启动器自己算的。恢复账号浏览器的资料（`browser_restore`，4.0.27 起）一样：范围是「账号目录名:备份的编号」（手机说是哪一份），
  也是启动器自己算的；换账号浏览器的配置（`browser_config`，4.1.0 起）也是：范围是「账号目录名:team」（或者 `own`，指定机型和系统的是「账号目录名:set:机型:版本」）。开关自动更新内核、开关自动同步、一键备份、立即同步、全部同步不用同意：只记在那台电脑上、随时改得回来，备份不动现在的资料。别的同意（以后的 cca 在这几样里加了的）手机替不了：回 `host_consent`
- 恢复默认别名：Team 用按配对算的编号（`status.rs` 的 `team_tag`，和账号的状态里 `team_aliases` 的 `id` 一样），启动器照它找回是哪个 Team（`plan`）；不是给了这个账号
  别名的 Team（一起恢复时是手机看得到的账号里没有 Team 给了别名的）回 `alias_no_team`。一起恢复（`team_alias_all`）：有账号在几个 Team 里都有别名时手机先问优先哪个
  （没说是 `changed`），cca 只算会话经这台服务器中转的账号（`--hub`）。cca 不交互时不问 `alias.reset_all`，改成 `consent alias_reset 单子的编号`（`aliases.rs` 的 `bulk`：
  优先的 Team、这台服务器、各行的 SHA-256 前 16 位）：启动器把问的几句和编号（`s`）交给手机，手机上同意了带着 `s` 再来，启动器替它带上 `CCA_GRANT=alias_reset:编号`；
  这中间单子变了，cca 再要同意，启动器回 `changed`。做完了把 cca 说的那句（`result`，`fail` 的提醒接在后面）交给手机（`text`）
- 代理中转（relay.md「四端」）：手机说哪一边（`w`：`router`、`local`）、哪个中转（`n`：中转的代号 `relay::id_of`，`direct` 是网络直连），启动器照这个配对的 Team 的配置找回名字，
  没有这个代号的回 `relay_gone`；`relay_prefer` 只说哪一边：优先用的是这个配对的 Team 的，手机不能替别的 Team 选；优选 IP（`ips`）最多 10 个、要像 IP。路由器上要重载 Clash 才生效的（同意项 `router_reload`、`router_restart`）手机替不了：cca 不交互时已经记下，
  启动器回做完了、`text` 是 `RELAY_LATER`（说在电脑上同步），不带着同意再来；别的同意照旧 `host_consent`。测速、测延迟要半分钟上下：启动器等 75 秒（`WAIT_TEST`），手机等 90 秒；一键备份、同步账号的浏览器（一个、所有的；一个几秒，要先换上云端新的一份的长一些）也等这么久
- 共享会话（remote.md「会话共享」）：手机先请 `share_list`（能共享给 Team 里的哪几台、现在共享给了谁）：只读，启动器自己答（`share_reply`），不起 cca。只动得了走这个配对那台服务器的会话（`share::session_on`，没有是 `no_session`）
  和它的共享（`given_on`，没有是 `no_share`）；给哪几台、只能看还是能操作、多久都要写清楚，少说一样是 `bad`，不当成默认的。给 Team 外面的 `share_link` 没有「能操作」这一项。
  让 Team 里的设备能操作、给链接要同意（`remote_share`）：范围启动器自己算（`会话:设备的编号_…:control`、`会话:link`），手机上同意了带 `g` 再来。链接只在这一次的回话里：`remote-manage-run --out` 把那条命令的 stdout 经管道交回来
  （`Piped`：边等边拿已经写了的，不等还开着管道的后台进程），不写进文件、`launch.log`；读不出链接就算没做成。先回 `pending` 就拿不到链接了，所以也等 75 秒。做完了的回话带着现在共享给了谁（`shares`），手机不用再问一次
- 定时任务（schedule.md「手机上」，op 都叫 `schedule_…`，`schedule/phone.rs`）：看列表、看一次运行的全文由启动器的子进程读文件直接答，不起 cca，也不占远程管理的位子；看会用哪个账号（`cca schedule pick --json`，同样经 `--out` 照它说的答；要重新查几个账号的额度，等 75 秒）也不占。
  改的是 `cca schedule add|edit|on|off|rm|run|merge|drop`，做完了的回话带着新的列表。加、改、打开、现在就跑等于让这台机器以后照手机说的开会话：另要允许它远程启动，没有的是 `no_launch`；文件夹只能在授权目录里。
  不要一次运行的改动要同意（`schedule_drop`），范围启动器自己算
- 回给手机的字（cca 说的原因、问的几句）照账号的状态的明文那样去掉邮箱（只留 @ 前面那一截）、地址、端口号（`ops.rs` 的 `tidy`）

怎么做的（`cli/src/cmd/remote/ops.rs`）：
- 打开：bash 的 `remote_allow_manage`（`py remote-allow --show` 的第 7 列是 `manage`）：不是手机、不能操作的直接停；先说清楚（能做的几样、能管哪些账号、重置额度每次先在手机上问、
  要装后台进程），再 `consent remote_manage 配对编号 … n`；改好以后 `remote_launcher_sync`（`py remote-launcher wanted`：有允许远程启动或者远程管理的配对；
  `wanted launch`、`wanted manage` 只看一样，给人看的说明用）。`cca remote launcher` 多一句「远程管理开着」
- 启动器：接着哪几台、连哪几台服务器看 `served_peers`（`launches() || manages()`）；说明是 `LaunchDoc::for_peer(密钥, launch, manage)`；配对表里只改了 `launch`、`manage`
  （`incoming` 没变）时 `Link::refresh` 也换上新的配对，`served_shape` 变了就重发说明
- 子进程：`wait_ask` 等头一帧（LAUNCH 或者 MANAGE，20 秒）；MANAGE 交给 `ops::serve`：现读配对表看还让不让（`denied`）、接得太勤（`rate`：`JOIN_GAP`；一分钟起成 4 个会话的上限只管 LAUNCH）、
  `Op::parse`（`bad`）、`plan`（要运行的命令、要带的同意；`no_account`、`unsupported`、`changed`、`alias_no_team`）、`run`；回完 MANAGED 断开
- `run`：起 `remote-manage-run [--free] [--out] 事件文件 '[[命令…]…]' [同意]`（自己一个会话；环境只带 `KEEP_ENV` 加 `CCA_SELF`），等它最多 15 秒（`WAIT`，测试里用 `CCA_MANAGE_WAIT` 改短）：
  再久先回 `pending`，命令照样跑完；手机断开了、转接进程不在了也不等
- `remote-manage-run`：拿着 `~/.cca/remote/manage.lock`（同一时间只做一样；拿不到退出码 75，回 `running`；`--free` 的不拿：检测模型，3.9.20 起，cca 自己排队）一条条运行，每条一个事件文件（`cca usage` 结束时照它记这一次查的结果，
  几条混在一起就记错了），跑完接到总的那一份后面；`CCA_GRANT` 只给这几条命令；做完放一轮账号的状态（`status_kick`：手机照它看结果）。起它的子进程不在了就删掉事件文件，
  放了一小时还没人删的下一次管理时删掉
- `answer`：退出码 75 → `running`；事件里有 consent：没同意过的重置额度 → `consent`（问的几句），一起恢复默认别名的 `alias_reset` → 还没带 `s` 时 `consent` 加上 `s`、
  带了还要同意是 `changed`，别的 → `host_consent`；查用量不管退出码都是做了（各个账号查没查成在账号的状态里）；
  退出码 0 → 做了（一起恢复默认别名、开关状态栏里的本次金额另带 `text`：cca 的 result 事件里那一句）；有 fail 事件、原因码是小写字母和下划线 → 那个码和那句话；别的 → `failed`
- `launch.log` 记一行 `时间  配对的名字  远程管理：刷新用量  做了`（`开始做了`、`没做（code）`；不记别名、账号）

## 在手机上续接会话

2026-12-31 维护者要的（「会话与评审模块中，历史会话支持使用对应账号（如果该账号不在 Team 中则让我选择一个新的账号）resume 启动」）：手机的「会话与评审」里列着的以前的会话，点「续接」，
那台电脑在会话原来的文件夹里、用它原来的账号把它打开，手机接进去。认会话、挑账号、定文件夹和参数的规矩和 `cca resume`、Mac App 的「续接」是同一份（accounts.md「续接以前的会话」），
这里只写手机这一半。做法是 Claude 定的，维护者还没看过。

定下来的：
- 默认就能，没有开关（2026-12-31 维护者定的：「续接会话默认都是允许的，不需要额外加一个开关按钮」）：能看和操作这台机器的手机都能（`peers.rs` 的 `resumes`：`web` 而且 `incoming` 是 `control`），只看的不能；
  电脑没有这一样，以前的会话只列给手机看。照模板新建会话（远程启动）照旧要另外打开。4.2.6、4.2.7 是单独的一个开关（同意项 `remote_resume`）：配对表里那时写的 `resume` 不看、不再写，
  `cca remote allow 名字 resume on` 说不用打开了（退出码 0），`resume off` 说改成只看
- 手机说的只有：哪个会话（`s`）、用哪个账号（`a`，不说的用它原来的）、窗口大小、开不开并行评审（`rv`）、启动前那几问的授权（`g`）。文件夹、参数由这台电脑照记录定（和授权目录没有关系：总是会话原来的文件夹）；带了模板、开场白、文件夹的是 `bad`
- 会话 id 照旧不给手机：给的是按配对算的编号（`status.rs` 的 `session_tag`，和账号的编号一样的算法），和用哪个账号一起放在「账号的状态」里会话用量、评审导图的每一行（remote.md「手机上的账号」）。
  只放给能续接的配对。原来的账号这个配对看不到（别的 Team 的）的和已经没有了的一样，只放编号：手机上要挑一个
- 能挑的账号照「起的时候挑账号」：这个工具的、会话走这台服务器的（手机列的是「账号的状态」里这个工具的那几个，启动器拿 `template::picks` 核对）。Team 不再分配、还没定删除还是保留的不列也不让用：
  「账号的状态」里那一行的 `dropped`（能续接的手机也有，只有编号：不说是哪个 Team），硬要用的启动器回 `dropped`

怎么做的：
- 等它来的后台进程（和远程启动、远程管理是同一个）：配好手机（`cca remote pair --web`：问的那段话里说了也能续接、要装后台进程）、改回能操作的、cca 换了版本以后的第一条命令（`update_after`：以前配好的手机，后台进程没装过）
  各跑一次 `remote_launcher_sync keep`；改成只看、取消配对以后，没有别的要它接着的配对就卸掉。`cca remote launcher` 说「续接会话：N 台能操作这台电脑的手机可以续接以前的会话」
- 启动器的说明多一项 `rs`（`LaunchDoc::for_peer`）；没有允许远程启动的手机收到的没有模板和账号、`launch` 是 false（也没有 `rv`：由谁评审手机照「账号的状态」的 `reviewers`）。
  电脑的 cca 会不会这一样看「账号的状态」的 `resume_launch`，这个配对能不能续接看 `resume`：会而不能的，只看的手机上什么都不说；能操作的那是 4.2.6、4.2.7 没打开开关的电脑，手机在展开的会话下面说把它的 cca 更新一下
- LAUNCH 里是 `s`、没有 `t` 和 `h`（`launch.rs` 的 `What::Session`）。查的先后（`launch_checked` → `of_session`）：能不能续接（`denied`，那句话说的是改成 `control`）、起得太勤（`rate`，和照模板起的算在一起）、
  有没有这个会话（`no_record`：近 30 天的里没有了、记录没了、评审自己的对话、Codex 里归档了的）、是不是还开着（`running`）、文件夹（`no_dir`：不在了，或者没记下是哪个——终端里能就在当前文件夹接，这里没有「当前文件夹」）、
  账号（`need_account`：原来的用不了、手机又没说换哪个；说了的 `no_account`、`other_hub` 同模板，`dropped`：Team 不再分配、还没定的），后面的（`no_reviewer`、`busy`、`account_busy`、`risk_confirm`、`spawn`……）和照模板起的一样。
  带着一句说得更具体的原因（`LaunchOut::Said`：哪个文件夹不在了）；`cca remote launch` 起不了以前的会话，`start.rs` 的 `refused_text` 不用管这几个
- 起会话还是 `spawn_session`，运行的是 `cca resume 会话 id @账号键 [--review]`（`Spec.past`），和终端里、Mac App 里同一条命令：给工具什么参数由它定。启动器不自己拼：Codex 的账号还没登录时，
  要等在那个会话里登录好才知道以前的会话是不是别人建的（接着还是分叉一份，accounts.md「参数」）。`Plan.args`（`past.rs` 的 `args`，照这会儿知道的）只交给启动前的风控看；风控改过参数的
  （复制好了一份、改成开新对话）照改过的起，不再是接着原来的那个。别的账号的 Claude Code 会话照样由起来的 cca 换成脱敏的副本
- `launch.log` 里模板的名字那一栏写「续接以前的会话」，不写是哪个会话
- 手机上：ios.md「在手机上续接会话」

## 线上的格式

见 server/README.md「启动器」：说明的密钥 `Kl = HMAC(P, "cca-remote/v1/launch")`、标签 `cca-remote-launch`（会话的说明的密钥解不开它：旧的 App 当它不存在），
帧 LAUNCH `0x09`（那一头 → 启动器；照模板起的说 `t`、`h`，续接以前的会话的说 `s`，问有哪些项目的说 `dirs`）、LAUNCHED `0x18`（启动器 → 那一头），远程管理的 MANAGE `0x0a`、MANAGED `0x19`。五份实现里有四份要认它：辅助程序（`crypto.rs` 的 `launch_seal` / `launch_open`、`template.rs` 的 `launch_doc`、
`launch.rs` 的 `Ask`；那一头是 `far.rs` 的 `launcher_of`、`start.rs`）、`tests/kit/spec.rs`、CcaRemoteKit 的 `Launch.swift`、`Manage.swift`，Android 的 `android/kit` 里同名的 `Launch.kt`、`Manage.kt`；网页端（`server/web/core.js`）不做远程启动。

## 手机、界面 App

- iPhone：会话列表里有启动器的电脑下面多一行「新建会话」，选模板、选项目（模板没写文件夹的）、选账号、开不开并行评审、开场白、起来了马上接进去；见 ios.md「新建会话（远程启动）」
- iPhone：电脑让这台手机远程管理时，总览、远程会话两页那台电脑一组的「⋯」（刷新用量、统计折合金额、调整顺序、恢复默认别名、开关远程会话、开关状态栏里的本次金额），账号页的改别名、恢复默认别名、刷新用量、重置额度，折合金额的「刷新」，共享与同步页里那台电脑的代理中转，会话的「共享…」；
  只让远程管理的启动器（说明里 `launch` 是 false）不放「新建会话」；见 ios.md「远程管理」
- Mac 的界面 App：「远程会话」页最下面一节管模板（新建、改、删；参数是一行字：cca 给 `args_line`、存的时候 `--args-line` 原样交给 cca 拆，App 不自己拆）、授权目录（添加、移除：要 `hello.remote_dirs`），手机那一行有「允许远程启动」开关（先弹同意；
  cca 有 `hello.remote_launch_machines` 时电脑那一行也有）；要 `hello.remote_launch`。用别的机器上的模板起：上面「在别的机器上起」。见 PROTOCOL 9.4、9.5、macos/README.md
- iPhone：能操作那台电脑时，「会话与评审」里展开的会话、导图上会话的卡片有「续接」；没有允许远程启动的启动器同样不放「新建会话」；见 ios.md「在手机上续接会话」
- Mac 的界面 App：手机那一行还有「允许远程管理」开关（先弹同意，`consent.remote_manage`；电脑那一行没有）；要 `hello.remote_manage`。见 PROTOCOL 9.2

## 测试

- `tests/remote_launch.rs`（suite 的 `remote_launch`）：真的服务器、真的启动器（`remote-launcher serve`，`CCA_SELF` 指着假的客户端），手机是照 server/README.md
  独立实现的那一头（`kit::relay::SpecPeer`）：只有一台只能看的手机时启动器马上退出；只让看的打不开；起一个（说明里能挑的账号、挑了的账号，参数、开场白、大小、环境、
  当前目录照模板和手机说的）、马上接进去、退出码；经会话的通道发的 LAUNCH 不理；日志；SIGTERM 重启以后同一个编号；关掉以后说明里没有模板了（启动器还在：能操作的手机续接会话要它），改成只看以后它自己退出、说明没了。`what_the_launcher_refuses`：
  模板改过了、没有这个模板、接得太勤、请求不对（账号的编号不是那个样子也是）、没有这个账号、文件夹没了；`what_changed_on_the_host`：参数里已经有一句话的不能带开场白（说明里的 `l`、带了是 `bad`）、
  能挑的账号（另一个 Team 给的不在里面；编号按配对算的，两台手机看到的不一样）、模板不分 Team（旧版的 App 给的 `--team` 不理，`list --json` 的 `teams`、`team`、`team_name` 是 null，
  `list --team` 数的是那台服务器用得了的）、没有这个模板（`no_template`）、不说挑哪个而能挑的不止一个（`need_account`）、拿另一台手机的编号（`no_account`）、
  挑的账号后来归另一个 Team 了（`other_hub`：常驻的启动器重读 Team 的配置）、参数后来过不了检查（`bad_args`）、会话已经有 7 个（服务器的级别不到 3 时 `busy`，到 3 照起）、
  关掉一台手机的远程启动以后它看不到模板，改成只看以后收不到说明、要不来票据（另一台照旧）。`denied` 只在配对表改了、转接进程还没看到的那 3 秒里出得来，没有单独测。
  `an_agy_template_takes_the_line_as_an_option`：agy 的模板（这台机器自己的 agy 账号）能带开场白、客户端收到的是 `--prompt-interactive=开场白`（以 `-` 开头的也是一项），
  参数里已经有 `-i` 的说明里 `l` 是 false、带了是 `bad`；单元：`template.rs` 的 `opening_lines`
  `a_phone_launches_a_session` 的最后：手机结束远程启动的会话（说明里的 `end`；改成只看以后说明里没有它，硬发 `END` 也不转；改回能操作以后发 `END`：`<EXIT 129>`、会话没了）
- `tests/remote_launch.rs` 的 `a_machine_launches_a_session`：两台真的设备配对，盒子上的启动器允许 mac（不是手机）：`remote-list --json` 的 `peer_launchers`（模板的各项、
  账号的名字）、不写模板时列出来、起之前就停的（不在终端里 69、开场白里有控制字符 64、没有这台机器 / 这个模板 65，启动器的日志是空的）、
  能挑的账号（`peer_launchers[].accounts`）、`--account` 写了没有的账号是 65、`--json --size --line --digest --account` 起一个（文档、会话那一项、没有事件；日志里不记开场白）再接进去（大小、参数）、终端里起一个马上接进去（能挑的只有一个：不写 `--account`；退出码）、
  摘要不对 67 和 `fail` 事件、关掉以后启动器退出、`peer_launchers` 空了、再起是 65。单元：`start.rs` 的 `answers_from_the_launcher`、`sizes_and_lines`，
  `far.rs` 的 `launcher_docs_from_the_other_side`
- `tests/remote_launch.rs` 的 `a_phone_manages_the_host`（远程管理；假的 cca 是 `MANAGE_CCA`：记下参数、带没带同意、用的哪个事件文件，按参数记 consent / fail 事件、慢一点）：
  只看的打不开、`--show` 的第 7 列、`wanted` 三种、`list --json` 的 `manage`（`launcher.peers` 不算它）；只让远程管理的说明（没有模板、账号，`launch` 是 false、`m`）、
  再打开远程启动的说明（和原来一样，多一个 `m`）；查用量（一个工具一条、各用各的事件文件，放一轮账号的状态）、改别名、去掉别名、排序、开远程会话；cca 的原因码和去掉邮箱的那句话
  （`alias_locked`）、要别的同意的（`host_consent`）；重置额度先回 `consent`（问的几句去掉邮箱、地址），带 `g` 再来时启动器自己算的范围、同意只给那一条；
  恢复默认别名（`--team` 带的是 Team 的编号，别的配对算的、没给这个账号别名的 Team 是 `alias_no_team`）、一起恢复（没说优先哪个是 `changed`、先回 `consent` 带着 `s`、
  带 `s` 再来时的同意、过时的 `s` 是 `changed`、别的配对算的编号是 `alias_no_team`、做完了的 `text`）；`unsupported`、`no_account`、`changed`、`bad`、`rate`（被拒的不运行命令）；跑得久的先回 `pending`、跑着的时候别的是 `running`、跑完事件文件删掉；`launch.log`；
  只让远程管理的手机起会话是 `denied`、关掉远程管理以后说明里没有 `m`、MANAGE 是 `denied`；改成只看两样都关、启动器退出；代理中转（Team 还没定时 `relay_gone`；定了以后换中转、
  路由器那一份改优选 IP、改成优先用这个 Team 的只记下、回 `RELAY_LATER`，测速没测成照 cca 说的原因、去掉地址，测延迟的那句；运行的命令带着 `--team`、哪一边，没有带着 `router_reload` 再来）。单元：`ops.rs` 的 `asks`、`answers`、`events_and_texts`
- 在哪个文件夹里启动：`tests/remote_launch.rs` 的 `a_phone_picks_a_project`（没有授权目录时说明里没有这样的模板、问有哪些是 `no_roots`；列出来的先后、不列的、最近用过的；没说的、不在授权目录里的
  （`..`、经链接出去的、隐藏的）、没有了的、写着文件夹又另说一个的都不起；起在选的文件夹里、`launch.log` 写着它；去掉授权目录以后以前列过的也不起）、`a_machine_picks_a_project`（`remote-projects`、它的 `--json`，`--dir` 写路径、名字，
  终端里问，`--json` 的不问；对不上的各说为什么）；手机那一头是 `kit/phone.rs` 的 `a_phone_launches_a_session`（ccaguest 的 `projects`、`launch … --dir`），真的 App 是 `ios_kit` 的 `a_launch_in_the_simulator`、`android_kit` 的 `a_launch_in_the_emulator`；单元：`dirs.rs`（能选哪些、列哪些、先后、线上的那一份）、
  `launch.rs` 的 `where_to_start`、`asking_for_the_projects`、`who_the_launcher_serves_first`，`template.rs` 的 `a_folder_picked_when_it_starts`，`start.rs` 的 `projects_on_the_other_side`；两份 KitTests 和 `against_the_spec`；
  回归 11b3c（`cca remote dirs` 的增删、不在了的、一个都没有时、加模板时顺带问的那一个）；App：`RemoteLaunchTests.swift`（模板的弹层、授权目录、「新建会话…」里选项目、没问到、选的没有了、旧版的 cca）、
  Android 的 `LaunchManageTest`（`launchInAChosenProject`、`projectsThatCannotBeRead`、`aProjectThatIsGone`、`projectTexts`）、两个手机在模拟器里的 `launch-project`、`launch-projects`
- 续接以前的会话：`tests/remote_launch.rs` 的 `a_phone_resumes_a_session`（真的服务器、真的启动器：只看的手机、电脑不能，能操作的手机就能、不用另外打开；没有允许远程启动时的说明、「账号的状态」里的编号、用原来的账号在原来的文件夹里起（客户端收到的参数、当前目录），
  换一个账号，三种工具；`denied`、`need_account`、`no_account`、`dropped`（手机那一行只有编号，保留以后照旧能用）、`no_record`、`running`、`no_dir`、`bad`，改成只看以后说明和编号都没了；日志里不写是哪个会话）、`a_risky_resume_asks_first`（换账号续接时先问的两样风险：选「复制一份再继续」起的是去掉标识的那一份、原来的不动，选「直接继续」起的还是 `cca resume`、启动器自己不复制）；
  手机那一头是 `kit/phone.rs` 的 `a_phone_resumes_a_session`；
  单元：`launch.rs` 的 `Ask`、`template.rs` 的 `for_peer`、`peers.rs` 的 `resumes`、`status.rs` 的 `topics_and_reviews_for_the_phone`；两份 KitTests 和 `against_the_spec`（说明的 `rs`、带 `s` 的 LAUNCH、
  行里的编号）；`tests/web_relay.rs` 的 `waits_for_phones`（配好手机装上后台进程，改成只看、取消配对卸掉）；回归 11b3c（同上，`remote_list_resume.json`，以前的 `resume on|off` 各说什么）、Team 那一节的最后（换了版本以后的第一条命令给以前配好的手机装上后台进程）、10f2.resume 的 `rs_far`（照 `spawn_headless` 的命令和环境，在无头的宿主里起真的 `cca resume 会话 @账号`，三种工具）；App：`macos/Tests/ContractTests/ResumeTests.swift`
- 共享会话的四样：`tests/remote_share.rs` 的 `from_a_phone`（真的服务器、真的启动器、真的 cca：先问再带同意、链接只在回话里、没有的会话、走别的 Team 的服务器的共享动不了、关掉远程管理以后什么都做不了），手机那一头是 `kit/phone.rs` 的 `a_phone_shares_a_session`；单元：`ops.rs` 的 `share_asks`、`share_answers`、`what_a_finished_command_wrote`
- `tests/remote_host.rs` 的 `headless_sessions`：无头的宿主（参数不对、接入、没人接入时留多久、多久结束）
- `tests/ios_kit.rs`：`against_the_spec` 的 `launch`（启动器的说明解开、清理——能挑的账号也是，旧版的说明没有 `accounts`——，拼 LAUNCH（带 `a`）、读 LAUNCHED，和 `kit::spec` 对）；`a_phone_launches_a_session`：ccaguest
  对着真的启动器列模板和能挑的账号、挑 alice 起会话、`--fresh` 接进去（起的会话在 127.0.0.1 上开局域网直连的端口：直接连上，说 `direct`）；`a_phone_manages_the_host`：ccaguest 对着真的启动器远程管理（假的 cca 是 `MANAGE_CCA`）：只让远程管理的说明
  （`launch` 是 false、`m`）、再开远程启动、查用量、改别名、重置额度先 `consent` 再带同意（启动器算的范围）、`alias_locked`、恢复默认别名和一起恢复（`team_aliases`、先 `consent` 再带 `--scope`、做完了的那句）、关掉以后 `denied`
- 回归 11b3c 里远程管理的开关：电脑打不开（不问同意）、App 打开先发 `consent.remote_manage`、同意以后打开（后台进程已经在跑：不重装、不重起）、
  `remote_list_manage.json`、hello 的 `remote_manage`、关掉远程启动时后台进程留着、改成只看一起关掉并卸掉、关掉不用同意；
  App：`macos/Tests/ContractTests/RemoteManageTests.swift`
- 回归：3e（`CCA_REMOTE_HOSTED` 不再套一层）；11b3c 在和手机配好以后（阁楼组的服务器）：模板的增删改（不问 Team；旧版的 App 给的 `--team`，写了这台机器不在的 Team 也收下、不存）、`--args-line`、`--json`（给 App 的测试数据 `remote_templates.json`、
  `remote_list_launch.json`）、打开要同意（终端、App；配对过的电脑也问，同意的范围是它的配对编号）、LaunchAgent 的内容和装卸（假的 launchctl 的用户域：照 `ProgramArguments` 真的起后台进程，`bootout` 停掉）、
  改别的配对时不重写 LaunchAgent（keep）、打开时内容变了才换、改成只看 / 取消配对时卸掉；12：`cca restore` 卸掉 LaunchAgent（确认清单里说一句）。
  `-- 开场白` 里提到 `--settings` 不算（3 节第三方 API 账号那几条）。Linux 的 crontab 那一支：`tests/web_relay.rs` 在测试机上跑时走（假的 crontab，配好手机装上、改成只看和取消配对卸掉）
- 启动前先问：`tests/remote_launch.rs` 的 `a_risky_launch_asks_first`（连着两样风险，共用的节点名字里有中文、空格、逗号、emoji：手机、终端、`--json` 三种都一样一样问得出来，同意了起得来，不启动的什么都不起，「以后不再问」那台机器记得住；
  事件的字段和 App 的契约测试用的 `macos/Tests/Fixtures/events_remote_launch.jsonl` 一样）、`a_quick_yes_waits_for_the_launcher`（真的隔 3 秒）；单元 `start.rs` 的 `a_risk_that_may_be_waved_through`、`launch.rs` 的 `risk_grants_fit_the_phones`；
  App：`RemoteLaunchTests.swift` 的 `remoteLaunchGuestTests`（弹对话框，不启动的弹层留着，照样启动的带着授权重跑）；这台机器自己起的（bash）节点名字里有逗号的：`tests/risk.rs` 的 `headless_helpers_skip_soft_asks_but_keep_hard_blocks`
- 起会话时打开并行评审：`tests/remote_launch.rs` 的 `a_session_opens_with_review`（说明的 `rv` 跟着选的变；不说的不开、开了的命令带 `--review`、没选好的是 `no_reviewer`；`remote-launch --review` 两种不行的各说为什么；
  模板里写 `--review` 存不了）；单元 `launch.rs` 的 `Ask`、`template.rs` 的 `for_peer`、`start.rs` 的 `review_ok`、`far.rs` 的 `launcher_docs_from_the_other_side`；两份 KitTests 和 `against_the_spec`（解开说明的 `rv`、拼 LAUNCH 的 `rv`）、
  `a_phone_launches_a_session`（ccaguest 的 `launch … --review`）；App：`RemoteLaunchTests.swift`、Android 的 `LaunchManageTest.launchWithReview`
- 模型、思考强度、快速模式：单元 `template.rs` 的 `knobs_go_into_the_digest_and_the_args`（没设的摘要不变、三种工具的参数、开着快速模式时别名换成哪个）、`knobs_in_add`（不对的、和参数重复的、Antigravity 的快速模式），
  `tool.rs` 的 `fast_mode_keeps_an_opus_that_has_it`；`tests/remote_launch.rs` 的 `a_fast_template_names_an_opus_that_has_it`（官方账号换、第三方 API 账号不换、说明里照写的）；
  `far.rs` 的 `launcher_docs_from_the_other_side`（`mo`、`ef`、`fa` 清理）；`tests/remote_launch.rs` 的 `an_agy_template_takes_the_line_as_an_option`（说明里的 `ef`、没设的不放，
  客户端收到的 `--effort` 在模板的参数前面）；`tests/ios_kit.rs` 的 `against_the_spec`（`mo` 里的控制字符、太长）、`a_phone_launches_a_session`（`--effort high --fast on`：
  ccaguest 列出来的 `mo`、`ef`、`fa`，客户端收到 `--effort high --fast-mode on --model opus`）；回归 11b3c（`--replace` 带 `--effort --fast`、终端里那一行的最后、
  `--json` 的 `model`、`effort`、`fast` 和 `choices`、不对的三种说原因不存）
- App：`macos/Tests/ContractTests/RemoteLaunchTests.swift`（模板的弹层：不选 Team、存的时候不带 `--team`，3.7.12～3.9.0 的 cca 给的 `teams`、`no_team` 照样读；模型这几项：命令带 `--model --effort --fast`、
  `choices` 和三项的解码、没有 `choices` 的旧 cca、那一行的说明、`remoteTemplateDraftTests` 换工具时清掉的；`remoteLaunchGuestTests`：「新建会话…」的弹层、挑账号、起不成、起好了接入、还没登记好、旧版的那台机器不挑账号；3.7.6 的 cca 没有 `remote_launch_machines`）；iOS：`ios/Tests/KitTests` 的 `launch`、模拟器里的演示模式（`-screen launch`：挑账号的那一节；`launch-project`、`launch-projects`：选项目）

## 没验证的

- 真的 LaunchAgent：登录以后起不起来、launchd 给的环境里找不找得到 claude / codex / agy（PATH 是装的时候的）、从 LaunchAgent 起的进程读不读得了钥匙串里配对的密钥
- 真机上起会话；TestFlight 还没传带这一页的构建
- 在哪个文件夹里启动：真机上选项目、两台真的电脑之间 `--dir`；macOS 第一次打开「文稿」这些里面的授权目录时系统问的那一下（`remote-dirs peek`、没人答时手机上看到的那一句）只照系统的规矩写的，没真的碰过
- 在手机上续接会话：真机上点「续接」、更新以后给以前配好的手机装上的后台进程、真的 LaunchAgent 起来的 cca 续接真的会话（三种工具都只在假的客户端上走过）
- 两台真的电脑之间（真的 Team 服务器、真的 LaunchAgent）用 `cca remote launch`、Mac 上的 App 起会话；App 里「新建会话…」的弹层只在契约测试里走过，没人点过
- 模型、思考强度、快速模式（3.9.5）：三种工具认这几个参数是照它们的 `--help` 和程序里的字查的（Claude Code 2.1.335、Codex 0.173、Antigravity 1.5.22），
  没用真的账号起过一个带着它们的会话；Mac App 弹层里的三项只在契约测试里走过、截图模式里看过（`remote-template`），没人点过
- 启动前先问：两台真的电脑之间、真的手机上没走过。Mac App 的对话框在真的 App 里弹过（演示数据，「新建会话…」的弹层开着：不启动的弹层留着，「以后不再问」的带着授权重跑、弹层关掉），按钮是脚本点的
- 起会话时打开并行评审：真机上的开关、两台真的电脑之间 `--review`，真的评审账号跟着远程启动的会话评审过没有
- 挑账号：真机上的「用哪个账号」、两台真的电脑之间 `--account`；新的 App 对着 3.7.9 及以前的那台机器（不挑账号）只在契约测试、ccaguest 里走过
- 手机上结束会话：真机上点「结束会话」（模拟器里演示模式走过、ccaguest 对着真的 cca 走过）；网页端不给结束（`server/web/core.js` 不认 `end`）
- 模板不分 Team：两个 Team 的服务器上配对的两台真的设备都看得到同一个模板，只在 `what_changed_on_the_host`（真的服务器）里走过
- Linux 上的 crontab 两行、开机以后起来
- 代理中转经远程管理：只在假的 cca（`MANAGE_CCA`）、演示模式里走过；真的路由器上测速、改优选 IP、换优先用哪个 Team 的以后在电脑上同步的那一步没走过
- 远程管理：真的 cca（不是 `MANAGE_CCA`）经启动器跑这几条命令（LaunchAgent 的环境里查用量要起 claude / codex / agy、读钥匙串）、真机上点；手机上同意重置额度以后真的用掉一次机会；恢复默认别名、一起恢复只在 ccaguest 对着假的 cca、回归里不交互地跑 `cca team reset-aliases --hub` 走过
