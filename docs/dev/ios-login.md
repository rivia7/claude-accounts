# 在 iPhone 上登录（Swipt：`cca login --ios`、`cca ios`，4.1.8 起）

登录要在浏览器里点「继续」、收验证。账号平时在一台 iPhone 上用的，cca 经 [Swipt](https://github.com/swipt-automation/swipt) 操控那台手机：在它的 Safari / Chrome 里打开登录页、
点到底、取回授权码，交给这台机器上等着的 claude / codex / agy，再锁屏。三种工具都能（parity.md）；App 的接口在 PROTOCOL 4.15，Team 那一半在 team.md「iOS 登录」。

手机接在一台 Mac 上（下面叫控机：那里装着 Swipt）；cca 可以就在控机上跑，也可以在别的机器上（连同 Linux）经 SSH 让控机跑 `swipt`。

## 设置（config.json 的 `ios`，各台机器自己的）

`{"auto", "screen", "helper", "ssh", "ssh_key", "config_home", "resolver", "hub_port", "hub_token_file", "accounts": {账号: {"device", "browser", "auto", "ssh", …}}, "teams": {Team 的编号: {"resolver": 同意过的路径}}}`：`cca ios setup|bind|auto|import|forget` 改它。
账号的键是 `acct_id`（按邮箱：同一个邮箱的三种账号共用一台）。`auto` 默认开：知道用哪台手机就默认在手机上登录（账号单独说的 → 这台机器说的 → Team 说的，`auto_of`）；`cca login 账号 --ios [设备]`、`--local` 说这一次的。
`helper`（4.1.13 起）是脚本没走完时请哪个 Gemini 账号接着做（`acct_id`）；没有这一项是每次问，`"off"` 是不请（下面「脚本没走完时」）。
这里没有密钥：`ssh_key` 是私钥的路径，`hub_token_file` 是**控机上**令牌文件的路径。「怎么连」的六项（`ssh`……`hub_token_file`）读成一个 `Host`（`ios_host.rs`），和 Team 写的键一样。

## 用哪台手机（`ios.rs` 的 `resolve_target`）

先后：`--ios <设备>` 写明的 → 这台机器上绑定的（`cca ios bind`）→ 给账号的 Team 指定的（4.1.11 起，`team_phone`）→ 设备解析程序按账号找的（`resolver`：这台机器上配的，没配时是给账号的 Team 写的，4.1.13 起；它可以在手机接着的那台 Mac 上，见下面「程序在那台 Mac 上」）。

- 写明的、绑定的不经设备解析程序。Team 指定的**经它**：配了它，就是要它先给手机对好代理和定位；请求里带着 `device`，它给的不是这一台（`same_phone`）就让它还原、停下，
  它没成也停下，不绕过它直接连。指定了的它不用再按账号找：登录前说的那一句是「正在准备 … 的 iOS 设备 SE3-1」，没指定的才是「正在找」。
  好处是不靠它的登记表里有这个账号、只对得上一台，不是快：2026-12-24 三次真机登录里它跑了 57～97 秒，按账号查手机只占开头约 2.4 秒，其余是解锁、对代理和定位、测出口，指定了照样要做。
- 设备解析程序：stdin 一个 JSON `{"version": 1, "op": "resolve", "tool", "key", "email", "alias", "node", "device"（4.1.11 起，Team 指定了才有）, "ssh", "ssh_key"（4.1.19 起：cca 会用的地址、私钥文件，知道才有）}`，stdout 最后一个 JSON 是
  `{"ok", "error", "device", "label", "expected_name", "browser", "ssh", "ssh_key", "config_home", "hub_port", "hub_token_file", "hub_device", "cleanup", "cleanup_state"}`（除了 `device` 都可以没有）；
  `cleanup` 是 true 时用完再叫它一次（`"op": "cleanup"`，带着 `cleanup_state`）。一次最多等 `RESOLVER_WAIT`（10 分钟）。
- 怎么连：照绑定时单独写的、这台机器上配的；没配控机、本机也没有登记着这台手机的 swipt 时，照 Team 说的那台 Mac。私钥、主机密钥见下面「经 SSH 连控机」。
- 不默认在手机上登录、说不清用哪台的照平常登录。`login_use_ios`（bash）问 `py ios-ready`：0 用手机、1 不用、3 是 Team 指定的手机现在用不了（stdout 说为什么）：没写 `--ios` 的说一声、照平常的方式登录
  （拿到账号的人不一定连得上那台 Mac），写明了 `--ios` 的（App 的「在 iOS 设备上登录」）停下来说原因。一次登录只问一次、前后都照它。

### 用 Team 的设置（`ios_import.rs`，4.1.13 起）

管理员在 Team 里写好怎么连（`cca team ios Team --from-here`、`--host`，team.md「iOS 登录」），拿到账号的机器就不用各自 `cca ios setup`。现用现读：登录时直接照手里那份 Team 的配置，不抄进这台机器的 `config.json`，
管理员改了下次同步就是新的。这台机器上自己配过的一项项盖过它（`Host::or`）；自己配的控机不是 Team 说的那一台时，Team 的私钥、配置目录、Device Hub 说的都是另一台 Mac 的，整份不用，只剩设备解析程序（`Host::at`）。

设备解析程序在手机接着的那台 Mac 上的（下面「程序在那台 Mac 上」），和别的几项一样直接用。在各台设备上的不能就这么用：它在这台机器上运行，路径是管理员写的，它从 stdin 收到的又有管理员写的字（别名、设备名）。所以：

- 这台机器上的人同意过**这个 Team 的这个路径**才运行（`prep`；记在 `ios.teams`），换了路径再问；自己配了设备解析程序的用自己的，不问。系统自带的程序、shell、脚本解释器、带 `..` 的路径 Team 里写不进去（`team_problem`）。
- 没同意（`held` 是 `ask`）、这台机器上没有它（`missing`）时都停下，不当 Team 没写它：手机的代理、定位是它对的，不经它登录，出口会不对。没写 `--ios` 的照平常的方式登录（`ios-ready` 的 3），写明了的停下，原来的登录还在。
  同意过、后来不见了的照样去叫它，由它报「没有这个文件」。
- 什么时候问：`cca ios import [Team]`；登录、`cca ios test` 要用到它时（`ios_agree`，写明了设备的不经它、不问）。问的是同意项 `ios_import`（`编号:摘要`，摘要是 Team 现在写的几项和会换掉的自己的几项：哪边变了都要再问），默认「不」；
  能当场问的是终端、提问会话，App 的「测试 iOS 设备连接」不是提问会话：发 `consent`、弹框、带着授权重跑。后台的、管道里的不问，照没同意的办。
- `cca ios import` 还把这台机器上自己配的、盖过了 Team 的几项去掉（一起说清楚、一次问完；绑定的手机不动；Team 没给私钥、它写的那把这台机器上又没有时，自己的 `ssh_key` 留着）。`cca ios forget --team Team` 是不再运行它的设备解析程序，退出那个 Team 时也去掉。
- 给 App 的：账号的 `prepares`、`held`，`config.ios_login.teams` 的 `state`（`used` | `ask` | `missing` | `own`，`state_of`），PROTOCOL 2.2、4.15「用 Team 的设置」。

### 程序在那台 Mac 上（`ios_over_ssh.rs`，4.2.2 起）

设备解析程序在各台设备上运行的话，每台都要装一份，连同它要用的东西（登记表、别的程序、依赖），新成员的机器上什么都没有，就只能照平常的方式登录。管理员写 `cca team ios Team --resolver 路径 --resolver-over-ssh on`
（配置里是 `resolver_over_ssh`）以后只要一份：放在手机接着的那台 Mac 上，各台设备登录时经 SSH 去那里运行它，拿到的是哪台手机。它不在成员的机器上运行，所以不问同意，也不看这台机器上有没有它（`prep`、`resolver_state`）。

- **谁说了算**：只有 Team 能写这一项，和 `ssh`、`resolver` 都在、都合格才算（`doc_ios`；不然当成在各台设备上的，要那里的人同意）。这台机器上自己配了设备解析程序的照旧用自己的，在这台机器上运行，路径写得一样也是两份；
  只自己配了控机的，去自己那台上找 Team 写的路径（`link_to_mac`）。
- **告诉它什么**：`version`、`op`、`tool`、`email`、`node`，Team 指定了的 `device`。不带 `ssh`、`ssh_key`（它就在那台 Mac 上）和 `key`、`alias`（成员给账号起的名字）。一样从 stdin 给，不进 ssh 的命令行。
  它回的 `ssh`、`ssh_key` 不看：那是站在那台 Mac 上说的。没回 `config_home`（或者带着 `*`）时照它给的设备名去那里登记着的里面找（`locate`）。收尾（`op` 是 `cleanup`）也经 SSH。
- **怎么起它**（`RUNNER`、`command`）：sshd 把命令交给登录 shell 的 `-c`，所以拼成一行 `exec /usr/bin/perl -e …`（系统自带的，那里不用另外装什么）。非交互的 SSH 没有 Homebrew 的路径，补在 `PATH` 最后。路径里有空格、引号、中文都行，
  只有登录 shell 是 tcsh 时不能有 `!`（它在单引号里也认）。退出码是它自己的；255 留给 ssh（没连上、断了），它自己的 255 换成 254。
- **断开了怎么办**：这一头没了（按了停止、网断了），sshd 不管还在跑的程序，它会接着占着手机。所以那段 perl 每 5 秒往 stderr 写一个空行，写不进去就是断开了：给它和它起的（单独一个进程组）发一次 INT，和在这台机器上按 Ctrl-C 一样，
  让它收尾；只发一次，再来一次会打断收尾。反过来那台 Mac 没了：ssh 每 15 秒问一声，4 次没有回音就断（`ServerAliveInterval`、`ServerAliveCountMax`）。一次一样最多等 `RESOLVER_WAIT`。
- **登录以前先看一眼**（`ios-ready` 的 `program_there` → `ready`，最多等 `PROBE_WAIT` 连上）：连不上那台 Mac、那里没有它、不能运行的，没写 `--ios` 时说一声、照平常的方式登录，写明了的停下来说。只看在不在，不运行它。
- **旧版本**（4.2.1 和以前的）的 cca 不认得这一项，照旧当成各台设备上的程序：那里没有的照平常的方式登录。所以成员要先更新；几位管理员也要一起更新，旧版本发布配置时会丢掉它。

### 经 SSH 连控机（`ios_ssh.rs`）

新的设备上没有登录控机的私钥，也没连过它：以前要自己备好私钥、在终端里 ssh 一次收下指纹。4.1.19 起管理员把**私钥本身**和控机的主机密钥放进 Team 的配置（team.md「iOS 登录」），设备上什么都不用备。
登录、找手机、叫那台 Mac 上的设备解析程序、看画面、请 Gemini 接着做都经同一个 `Link`（会话文件里是 `ssh`、`ssh_key`、`lent`、`pinned`），`Link::to` 定用什么：

- 私钥：自己写了的（`cca ios setup --ssh-key`、绑定时写的）照自己的，那个文件不在了的不算；不然是 Team 给的；都没有就照 `~/.ssh/config`、系统默认的。Team 的只在它说的就是要连的那台 Mac 时用（`TeamPhone::is_at`）。
  ssh 只认文件：第一次要连时写成 `~/.cca/teams/<编号>/ios_key`（600，先写旁边的再换上；只有这一个地方有它），带 `IdentitiesOnly=yes`（不把这台机器 agent 里的钥匙一把把递过去）、`AddKeysToAgent=no`。
  Team 换了一把、去掉了，同步到新的配置时这个文件跟着换、删掉（`key_follow`，下面的 `ios_host` 也是）；退出 Team 时整个目录删掉。
- 主机密钥：Team 给了的只认那一把，第一次就核对得了，不是「第一次见到谁就信谁」：连以前写成 `~/.cca/teams/<编号>/ios_host`（known_hosts 的写法，就一行），`UserKnownHostsFile` 指着它、`StrictHostKeyChecking=yes`，
  带着 `HostKeyAlias`（地址是 `~/.ssh/config` 里的别名的，也找得到那一行）。
  同时记进这台机器的 `~/.ssh/known_hosts`（`record`，说一声）：设备解析程序、人自己也要连控机，照的是平常的那一份，所以叫它以前就记好。和 `accept-new` 一样，那里没记过这台机器的才记；已经记着另一把的不动，说一次怎么办——
  不然管理员写个地址，就能给成员早就信任的主机再加一把密钥。写不进 known_hosts 的也只说一次，cca 自己照样连。
  Team 没给的（管理员那台机器没连过它、或者连的是自己配的控机）用 `accept-new`：第一次连上时由 ssh 记下，cca 说一声。两种以后变了都不连，说清楚怎么办（`why`）。
- 参数里一律 `BatchMode=yes`（不问密码、不问指纹：没人在旁边答），不转发 SSH agent、X11（控机的地址可能是 Team 给的）。私钥不进命令行、环境变量，也不进说的话：错误里只有文件名和指纹（`Key` 的 `Debug` 也是）。
- 只收没有口令的 OpenSSH 私钥（`Key::parse`：`-----BEGIN OPENSSH PRIVATE KEY-----`，中间怎么换行都认）。带口令的没人能在各台设备上输；旧的 PEM 写法、安全密钥（`sk-`）的说怎么换一把。

### 照名字找手机（`ios_find.rs`，4.1.11 起）

`swipt -d` 只认配置目录里 `swipt/devices.json` 记着的完整名字，一台手机一个配置目录时还得先知道是哪个目录；管理员写的多半是手机上贴的号（`SE3-1`，登记的是 `iPhone-SE3-1`）。
所以 Team 指定的、配置目录写了 `*` 的先看一眼那里登记了哪些手机（`locate`）：完整的名字一样最好，不然是「只少了前面一截」的那一台（`SE3-1` 不会认成 `SE3-11`、`SE3-21`），对得上好几台就停下说有哪些。
控机上用系统自带的 perl（`LISTER`，脚本经 stdin 的 JSON 拿目录），只打出目录和名字：`devices.json` 里的网址带着手机的令牌，不离开控机。连不上、没登记，在这一步就说得清楚。
绑定时自己写了名字、目录里没有 `*` 的照原样交给 swipt，不先看（和以前一样）。

## 一次登录的先后

bash 的 `ios_remote_login`（Claude、Codex）、`ios_agy_login`、`ios_login_page_run`（`cca login-page --ios`：别的机器上发起的登录，授权码打到 stdout、放进剪贴板），都在自己的临时目录里：

1. `ios_screen_start`：在后台开手机画面（下面）；
2. `py ios-resolve`：定下手机，写会话文件 `ios.json`（600；没有令牌、登录网址）；成了才退出账号现在的登录（`login_drop_kept`：没找到手机时原来的登录还在）；
3. 起工具的登录命令，拿到登录网址（写在 `url`，不进命令行）；
4. `ios_collect_code`：`py ios-run … start` 让手机打开登录页、一路点到底（脚本经 `swipt repl run -` 的 stdin 跑，头一行是 `const CFG = {…}`；`swipt_script` 照阶段拼：几个阶段都用的在 `ios_script.js`，
   从头走到尾的在 `ios_flow.js`，一次一步的在 `ios_step.js`；整行的注释、空行、缩进不带，整份要小于 60000 字节，一次放得进一个管道），从打开登录页算起最多 180 秒（`ios.rs` 的 `LOGIN_WAIT`）。退出码 0 是拿到了，`RC_HELPER`（21）是脚本没走完、可以请 Gemini 接着做（下面「脚本没走完时」），`RC_NEED_HUMAN`（20）是停在人机验证、两步验证、要密码的地方，或者到点了还没走完：手机亮着，问 `ios.verify`，答完了 `py ios-run … collect` 接着走。这个账号登录不了的（在审核、被停用，没有能用 Claude Code 的套餐，浏览器里登录的是别的账号），
   看到那一页就停（退出码 1），照手机上的原话说。
   Codex 给出登录网址以后自己只等 10 分钟（`ios_agent.rs` 的 `CODEX_WAIT`），过了授权也没用。所以退出码 20 时 stdout 头一行是为什么停下、要人做什么，Codex 的第二行是最晚几点要做完，都写在那一问里（App 里只看得到那一问）；`login-page --ios` 的是在别的机器上开始的，不知道是几点，只说尽快。登录已经自己结束了的（`ios_login_gone`：要叫人、要请 Gemini 以前，还有答完以后都看），当场说清楚为什么、锁屏，不再问、也不再让手机接着走；
5. 先结束画面、等它断开，再锁屏（`ios-run … lock`，后台做，退出以前等它）。开着画面时 `ios-run` 带 `keep`：拿到授权码自己不锁屏。没开画面时照旧在同一次里锁；
6. `ios_finish`（各个登录的 EXIT）：画面、锁屏都收尾，`py ios-cleanup` 给没锁上的锁上、让设备解析程序还原。取消、Ctrl-C、App 的「停止」都走这里。

手机没事、swipt 却报超时的有两处，脚本自己再试，别处不直接调：打开 App 一律经 `launchApp`（swipt 只等 3.5 秒，iOS 27 上有时 App 已经打开了才答：照前台是哪个 App 认，看了 5.5 秒还不是它才再打开，最多 3 次），
读屏幕一律经 `readAgain`（`readScreen`、`readText`）。没装、锁着、断开了这些再试也没用的当场报错。

swipt 有时认不出前台是哪个 App：Chrome 打开了、就在屏幕上，它还说前台是主屏幕（2026-12 在两台 iPhone SE 上；重开手机上的 Swipt 也一样，它列出来的 App 里又有 Chrome，为什么还不知道，判断在 Swipt 仓库的 `internal/device/foreground.go`。4.1.12 以前信了它，试 3 次就算没成）。
所以不是苹果自己的 App、或者头一次没成的，再看一眼屏幕上是哪个（`appOnScreen`，只读最上面一层），记在 `unseen`。系统自己的一句提问（通知、电量、定位……）盖在上面时，屏幕上的也是主屏幕：替人点「不允许」「以后」、
只有一个按钮的那一个（`refuseQuestion`）；别的留给人点，把那一句写进错误里。
别的进程盖在浏览器上的一页（Apple 登录的那一页、iOS 问密码的那两句，见下面）照平常的读法只剩一个空壳：`sheetOver` 只读前台那个 App、带着 `full` 再读一次，还读不到就看图上的字；认不出来的盖了 12 秒就停下，请人看一眼。

网页上要点的一律先滑到点得到的地方（`scrollTo`）。2026-12-23 在四台 iPhone SE、模拟器里的 iOS 27.2 上看到的：

- 在屏幕外的，Safari 里读屏幕时根本没有（「邮件」里有，标着 `offScreen`）：往下滑，直到找到、或者滑不动了（看得到的一样都没挪地方。长的短的都算：中文的页面可能每一行都很短）。
- 被键盘盖住的也读不到（填完邮箱，「Continue with email」就正好在键盘底下）：没找到时先点「Done」（键盘上面那一条）收起键盘，再往下滑。填完了要按的按钮，读得到就点，读不到就按回车（`submit`）。
- Safari 的工具栏浮在网页上，它上面 16 点以内点下去也归它，网页收不到，所以要露在屏幕高度的 0.82 以上才点（SE 从 0.85、高一些的从 0.89 起点不到）。网页来了 4～11 秒以后，Safari 在最上面加一条「Claude App」，把网页往下推 68 点，
  SE 上「Continue with email」正好落在那里。过了 10 秒还是登录页、又没说在加载（按回车送出的，键盘可能盖着那几个字：先收起来再看），就再点一次，一共最多 3 次：每点一次都会再发一封信，只有最后一封里的链接能用。
- 网页滑过以后工具栏缩成一小条，没有「Tabs」了：先点一下展开（`pickFromTabsMenu`）。
- 授权页比小屏幕长，写着登录的是谁的那一行在按钮的下面：两样都看到了、是这个账号，才点「Authorize」。没有套餐、在审核的那一页也先往下找这一行：浏览器里登录的可能是别的账号，不能说成这个账号没有套餐。
- 问 cookie 的那一条盖在网页上，点它的「Reject」。

授权以后手机停在打不开的 `http://localhost:端口/…`（Claude、Codex）。Safari 的地址栏平时只写 `localhost`，点开了才是整个地址，而且读到的、复制出来的都不带 `http://`（`matchCallbackString` 补上）。
读完把地址栏关上：iOS 27 上那个按钮叫 Close，按 Esc 关不掉（2026-12-23 在模拟器里的 iOS 27.2 上看到的；4.1.8～4.1.10 认不出这样的地址，用 Safari 的登录都走不完）。

上一次没登录成的话，浏览器还停在那时的页面上（没有套餐、在审核、填验证码……），而新的一页过 3～7 秒才来，这以前屏幕上一直是旧的。点了会往下走的按钮、交了邮箱、密码、验证码以后也一样。
所以打开登录网址以前、点了交了以后，先记下那一页（`leaving`：滑着看过的几屏都算上），它还在就等着，不照它下结论、不再点、不再交（`oldPageStays`）：不然会多要一封信、多同意一次，或者把刚交了密码的那一页当成还要密码，停下来叫人。
照标题认：有一个原来没有的就是新的一页（Google 每一页最下面那几个都一样，一半的字相同）；没有标题的才比长一点的字，一个都没有的不算（旧的清掉了、新的还没来）。最多等 10 秒，看得出还在加载的（`isComing`：Safari 的「停止」按钮照编号 `StopButton` 认，它写着「Close」，网页、地址栏上也有写着这个的）30 秒。旧的页面上键盘开着、看不到地址栏，先收起来。

不是 iCloud 的邮箱用 Chrome 登录、到 Gmail 里收信（没装 Gmail 的到「邮件」里找）。和 Safari 不一样的：

- 标签页的列表一直在读到的内容里，藏在网页后面，每一页叫什么都有（「localhost」「Check your email」）：`appElements` 把它们去掉，不然别的标签页会被当成这一页写的。
- 地址栏平时是个按钮，点开才是能写的那一格（`textView`，不是 `textField`）；新的标签页上是中间那一条「Search Google or type URL」，网页滑过以后缩成一小条（`findChromeAddressBar`）。
- 登录网址先让 Chrome 带着它打开（`startChromeWith`：`launchApplication` 的 `url`，`https` 写成 `googlechromes`）：不点「New tab」、不碰地址栏，也没有能不能粘贴的那一问，6 秒左右。它在标签页列表的最后新开一页；停在新标签页的话用的是那一页，它不一定在最后，
  所以还有别的页时先点一下「New tab」（`closeTab` 照先后回登录的那一页）。「All tabs」上的数多了、看着的不是新标签页，才算打开了。旧版 swipt 不认 `url` 的、没打开的，照下面的办法粘贴。
- 别的网址只能粘贴进去（`openTyped`、`pasteOver`；从 Gmail 里复制的链接读不出来，也只能这样）：Chrome 的建议盖在地址栏上，`accessibility.setText` 点不到那一格（等 2 秒，报 `OmniboxPopupTableViewAccessibilityIdentifier`）。粘贴时 iOS 先问「“Chrome” would like to paste from …」，
  过最多 0.7 秒才出来：点「Allow Paste」，看到网址真的在那一格里了才按回车。空着按回车就回到新标签页；停在那里的再打开一次，最多两次。粘贴不进去的停下来说。网页里的格子照旧用 `setText`。
- 登录另开一个标签页（只有一个新标签页的就用它），看信里链接的再开一个，用完从列表里关掉（`openInNewTab`、`closeTab`）：原来开着的都不动。
- Gmail 读不得内容（iOS 27 上报 `unsupported value: -Inf`），只认图上的字。一封信占三行；几点来的看右边那一栏，Claude 的主题里还写着几时几分几秒发的，早于这一次的不要。那是手机当地的时间：手机在哪个时区不用知道，只比不到一刻钟的那一截（`ofEarlierAttempt`）。
- 信刚到的时候点它，可能一点反应都没有。所以点完先看列表还在不在，在就再点（最多 5 次），开了的才记成看过。2026-12-24 就是没看：当它开了，在列表里往下滑、点左上角，点开的是不相干的一封，要的那一封再也没点，等到超时。
- 链接在信里的「Sign in」按钮里，长按它、点「Copy Link」。复制的是网址，不是文字，`device.pasteboard()` 读出来是 `null`、和什么都没复制一样：留在剪贴板里，直接粘贴进第二个标签页（`copied`），是登录链接才打开，用完清空剪贴板。

Google、OpenAI 的页面（`cca agy login --ios`、`cca codex login --ios`）：

- 每一页等它来了（`hasCome`：Chrome 里网页没来的几秒是空的，地址栏却已经写着网站）都找表示同意的按钮（`sayYes`、`SAY_YES`），不看标题写的是什么：Antigravity 是 Google 自己的应用，最后一页问的是「Make sure that you downloaded this app from Google」，标题里没有它的名字，「Sign in」在 SE 的屏幕下面、
  往下滑一次才有（2026-12-24 在真的手机上读到的）。以前要在标题里看到「Antigravity」才往下找，一直等到超时。
- 是给谁的多半写在按钮上面，滑到按钮那里时已经看不到了。所以先回到最上面，一屏一屏往下找（`seeFromTop`；到顶、到底照滚动条上的百分数），看过的几屏里写着别人的邮箱、没有要登录的那个（`mailsOn`）就不替人点，停下来说是给谁的。请来的模型点这样的按钮，`ios_step.js` 也先这样看：只照上面写的字认，
  不管它自己说不说是按钮（有的只在 `traits` 里说）；元素读不出来、只有图的，图上写着要登录的邮箱才点。
- 顺路问要不要通行密钥、恢复用的手机号的，点「Not now」「Skip」这样的（`PUT_OFF`），不点旁边的「Continue」：那是答应别的事。两个按钮一上一下时「Not now」可能在屏幕外，所以找到的按钮要在屏幕高度的 0.64 以上，看得到它下面还有什么。
- 选账号的列表里没有要登录的那一个时点最后一行「Use another account」，再填邮箱（`ourRow`；列表可能比屏幕长，先往下找）。后面每一页上也写着这个账号，是个退回列表的按钮，所以只在「Choose an account」那一页上点它。
- Antigravity 登录完跳到 `https://antigravity.google/oauth-callback`。它一打开就把网址里的授权码去掉，只写在网页上，下面是「Copy to clipboard」：先认网页上的字，再点那个按钮、读剪贴板，不看地址栏。那几个字过四五秒才写出来（先是空的，再只有「Docs | Twitter」），
  等着就行；在英国的话，网页最下面接着冒出一条问 cookie 的（「Agree」「No thanks」），盖不到授权码。
  网页上折成几行的不当成整个授权码（真的有 73 个字，在一行里）。重新载入过的那一页没有授权码（「No authorization code found」），上一次登录留下的那一页写着的是旧的（几行接起来，整个比：`codeOn`、`codeOfBefore`）：都重新打开登录网址。
- 密码只填在那家自己的网站上（`PAGES`；地址栏被键盘盖着、缩起来了就先让它出来，`seeHost`），只填一次。Google 的密码页写着「To continue, first verify it's you」：有密码那一格的不当成两步验证。Safari 键盘上面那一条也有一个「Next」，只是去下一格，
  和「Done」在一排的不点（`submit`）。
- 用 Safari 的，iOS 自己会来问密码（照 Swipt 仓库里的记录，cca 还没在真的手机上碰到过）：点进那一格过 1～2 秒问要不要填它存着的那一个（「Fill Password」），交上去以后问要不要存（「Save Password?」）。底下的网页读起来和原来一样，点、按键却都到不了它。所以填完等 1.5 秒、先把它关上再按回车（`fillPassword`）；
  填过密码以后、人在手机上帮过一把以后，每一页都先看有没有盖着（`refusedPassword`，一次登录最多关 5 回），请来的模型每做一步的前后也看，都说不要。要不要存的那一句有时在平常读到的内容里、按钮有位置，有时没有（那就用 `accessibility.perform` 按）。填以前问的那一句记录里只有后一种样子，两种都认；
  只点那一句自己的按钮（`refusePasswords`）：网页上也可能有「Not now」，Safari 加载时也有「Close」。
- ChatGPT 账号可能是用 Google、Apple 注册的，OpenAI 自己转过去。Google 的照上面的走，只是不填密码（cca 记着的是 ChatGPT 的）。Apple 的要触控 ID 或者锁屏密码，停下等人（`BY_APPLE`：网页、iOS 自己弹出来的都算）：2026-12-24 在真的手机上，打开登录网址 OpenAI 什么都没问就转走了，地址栏先写着 `appleid.apple.com`，
  三四秒以后 iOS 盖上自己的一页，前台成了主屏幕、照平常的读法什么都没有，脚本不认得，一直等到超时。现在地址栏写着 Apple 的、盖着的是那一页的（`coveredBy`）都马上停下。点了「Sign In」以后，没设触控 ID 的手机上是输锁屏密码的一页（「Enter iPhone Passcode」，照 Swipt 仓库里的记录，也是别的进程的）；实时画面里的点按和手指点的一样送到手机，照理也点得到这两页，不用走到手机旁边（还没有试过）。
  打开 App、按 Home 键会把那一页弄没，点了它的「Cancel」也是，所以人说好了、接着走的时候先看它还在不在：确认完它要过几秒才收起来，等 8 秒，还在就再问。没读到的、盖着的认不出是什么的都当成还在，先不去打开浏览器；后来读到的是主屏幕本身（有图标，上面什么都没盖着），再打开它。
- OpenAI 要密码而 cca 没有的，点「Log in with a one-time code」收信；说要设一个密码注册的是没有这个账号，不拿记着的密码去注册，停下等人（`wantsSignUp`）。信里的验证码交上去还在要的，点一次网页上的按钮再试，还不行就停下，不反复交。
- 人在手机上过了那一关，那一页可能过几秒才走：接着走的头 10 秒里看到还是它，不停下（`grace`）。登录以前就停着的那一页、空白的一页、不相干的网站上（`isElsewhere`；Apple 的那一页没有了，Safari 就回到登录以前的那一页）什么都不填、不点，过了 12 秒重新打开登录网址，一共最多两次；
  头一回登录时，公司自己的登录页不算不相干。

2026-12-24 在一台真的手机上（iPhone SE，用 Chrome）登录成了一次 Gemini 账号，没有人碰过手机：打开 Chrome 到取回授权码 55 秒，浏览器里登录着这个账号，所以没有选账号、没有要密码（登录网址里带着邮箱），
直接就是「是不是从 Google 下载的」那一页。那次在空的页面上白翻了几下，去掉以后还没有再试。ChatGPT 的同一天试过三次（Safari，用 Apple 注册的账号），都没有登录成：头一次不认得 Apple 的那一页；后两次 10 秒左右就认出来、停下来等人，可是 10 分钟里没有人去点，Codex 的登录作废了。
Apple 的那一页在手机上一直亮着，到 10 分钟时还在；过了时限才答的，当场说清楚、锁了屏。人确认以后的几步还没有在真的手机上走过。
Google 的密码页、转到 Apple 的网页、要注册的，是 Swipt 仓库里的记录；OpenAI 别的几页没有见过真的（空白的浏览器打开它的登录网址，先来的是 Cloudflare 的验证：手机上碰到就停下等人）。

2026-12-24 在一台真的手机上（iOS 27.3）用 Chrome 登录成了两次。头一次有两段是人做的（把网址、链接粘贴进地址栏，看 6 位数字、填进去）；第二次每一步都是脚本自己走的，中间停过一回：上面那封信没点开，改好了从那里接着走（`collect`），
打开信到取回授权码 75 秒。连起来一次不停地走完，照这两段算约 2 分钟（时限 3 分钟），还没有在真的手机上试过。
退出 claude.ai 再打开它的登录页，可能先来一页 Cloudflare 的人机验证（那天就来了，人点过去的）；平时登录不退出它。

锁屏、按 Home 键、打开 App、换标签页（`switchTab`）以前先等 1.8 秒（`waitAxIdle`）：swipt 读完屏幕、解锁以后，那条连接过 1 秒才断；没断就锁屏、按 Home 键、打开 App，手机可能从此读不出屏幕、也解不开（锁屏、按 Home 键的 2026-12-23 在真的手机上碰到过，打开 App 的照 Swipt 仓库里的说明）。
换标签页是 2026-12-24 碰到的：读完 0.2 秒就点 Chrome 的「New tab」，从那以后读什么都没有答复，截图、点按照常；等 1.8 秒的那次登录换了 4 回，都没事。
等几分钟不会好（隔 8 小时再看，大多又解得开了）。有的重连 swipt 就好了；按 Home 键、换标签页的那两次（`no answer to deviceAPIVersion within 7s`）重连没用，还要重启手机上的 `axauditd`。

从「邮件」回 Safari 先按 Home 键、点主屏幕上的图标（`tapSafariIcon`），8 秒左右，按之前、点之前各等的 1.8 秒算在里面。主屏幕读不出来（只读一次）、上面没有那个图标、点了 3 秒还没到 Safari，才请求打开；从主屏幕打开、打开「邮件」一直是请求。
不先请求，是因为一次登录里头一回从「邮件」请求打开 Safari 总是没有用：过了 11 秒，手机上还是「邮件」，再请求一次才切过去，一共 14～16 秒（后面几回一次就成，3.7 秒左右）。再请求也不能急：报超时以后马上再来、隔 4.9 秒再来都没用，隔 5.5 秒以上的都一次就成。
为什么头一次没用还不知道（都是 2026-12-23 在一台 iPhone SE 上量的）。

## 脚本没走完时：请 Gemini 接着做（`ios_agent.rs`、`ios_step.js`，4.1.13 起）

脚本是照各个网页、App 现在的样子写的：它们改了版、冒出没见过的一页，脚本就停在那里。这时可以请一个模型看着屏幕接着做。维护者 2026-12-24 定的：用 Gemini Helium、medium（`MODEL`、`EFFORT`），账号由用户选，经 cca 启动。

- **什么时候**：脚本的结果里有 `stuck`，也就是登录已经开始、看着屏幕的人也许过得去的：找不到要点的、读不出、App 没打开、到点了还没走完、没等到信。再试也没用的不算（`hopeless`：手机断开了、锁着、没装那个 App），这个账号登录不了的
  （停用、没有套餐、登录着别的账号）、要人验证的也不算，照旧。没有登录着的 Gemini 账号、它们的额度都用完了（说一声是谁、什么时候恢复）、选了不请、这一次已经请过 `TIMES`（2）回的也照旧（`may_help`）。
- **先后**：`ios-run` 把脚本说的记在会话文件里（`left`），手机亮着，退出码 `RC_HELPER`；bash 的 `ios_helper_pick` 照 `py ios-helpers` 问请谁（`q=ios.helper`，选了账号、选了「以后都不用」的记进 `helper`），`py ios-assist … <账号编号 | ->`
  接着做，stdout、退出码和 `ios-run` 一样；`-` 是不请，照 `left` 收场。选着的就是正要登录的这个账号时，这一次另选一个，不改选好的。它说要人来的（`give_up` 带 `human`）退出码 20，照旧问 `ios.verify`，答完了接着走的是脚本。
- **额度**：记着的用量里 Gemini 那一组用完了、还没到重置时间的账号不列，问的时候说它什么时候恢复（`no_quota`；同一个账号里 Claude 的那一组不管）；列着的写「额度已用 84%」，不光写一个百分数（2026-12-24 就是把用掉的看成了剩下的，请了一个用完了的）。
  平时请的那个用完了：这一次另选一个，不改选好的。请了才知道的（agy 单独说的那一句是额度用完了，后面写着「Resets in 11h53m9s」）记在会话文件的 `spent` 里，这一回不算在 `TIMES` 里；还有别的可以请的，`ios-assist` 的退出码又是 21，bash 再问一次。
- **起的是什么**：`cca agy @账号 -- acp --sandbox`（`kid.rs`：和并行评审同一套，环境只有白名单里的几个），带着 `CCA_IOS_HELPER=<编号>`，所以是那个账号自己的登录和出口。`launch_args` 给它另一份数据目录（`~/.cca/ios/<编号>.agy`，登录、对话链到账号自己的），
  里面的设置只许用手机的几个工具，命令、读写文件、打开网页都不许；加不上时不启动。它的文件夹是空的。做完了 `~/.cca/ios` 里的都删掉，对话收进那个账号的归档（不在 `agy resume` 的列表里，折合金额照样算在那个账号上）。
- **工具**：MCP 服务 `cca_phone`（`look`、`tap`、`scroll`、`type`、`enter`、`open`、`mail_link`、`wait`、`give_up`）。agy 照 `session/new` 里写的起 `cca-core ios-tool <socket>`，它只把两头接起来；真正做事的是 `ios-assist`，socket 只认自己起的那个 agy 下面的进程。
  工具一步是手机上跑一次 `ios_step.js`（2～3 秒）：做完了等页面停下来，把前台是哪个 App、屏幕上的每一项（编号、种类、文字、位置）和截图交回去。
- **做得了什么由 `ios_step.js` 照当时屏幕上的定**，不靠它听话（网页、邮件里可能写着给它的话）：主屏幕上只点浏览器、邮件的图标；邮件里只能找信、打开信、返回；网页上删除、付款、注册、退出这些不点，不是邮箱的登录方式不点，写着别的邮箱的不点，
  系统问的只能选不同意；字只往登录那家网站的页面上填；点「Authorize」以前照样先看清楚授权的是哪个账号。网页上是人机验证、两步验证的，什么都不做，马上请人；每一步动手以前先认一遍（`challengeOn`），上一步以后才冒出来的也认得。
- **不给它看的**：登录网址、state、密码、拿到的授权码，信里的链接和链接后面的 6 位数字（`mail_link` 记在 `ios-assist` 里）。它只说「填邮箱」「填密码」「填验证码」，内容由 cca 填。页面上写着的、信箱列表里的（连同 ChatGPT 信里的 6 位验证码）它看得到，也就发给了 Google：
  问的时候、App 的菜单里都写着。
- **有限**：`STEPS_MAX`（40）步、`HELP_WAIT`（480 秒），连着 `MISS_MAX`（4）步没做成就算了；还没做完就停下来说话的，催它 `NUDGES`（3）次。它也没做成时，两边为什么停下都说。
  Codex 给出登录网址以后自己只等 10 分钟（`CODEX_WAIT`），过了授权也没用：剩下不到 2 分钟就不请，请了的到那以前停下。
- 用户按停止：它不等 agy 自己退，手机照旧由 `ios_finish` 锁屏。

agy 1.6.3 上量过的（2026-12-24，离线：假的登录、假的 API）：

- 工具结果里的图，一张不超过 10240 字节才真的交给模型；大的它换成一行 `[Resource offloaded to file:///…]`，而那个文件我们不许它读，模型就只有文字。没有设置能改。一个结果里放几张都行（试过 8 张），所以截图切成几张，每张不超过 10000 字节、
  前后重着 20 点（`pieces`；质量 0.1 的 JPEG 字还读得清，登录页 2 张、信箱列表 3 张左右）。
- `_meta.antigravity.eagerMcpServers` 里写着的服务，它的工具一开头就在模型手里；不写的话只告诉它有这么一个服务。`systemPrompt.append` 接在系统提示最后。工具等得到 95 秒（`STEP_WAIT` 是 90）。
- 权限照数据目录里的 `settings.json`（`acp` 不认 `--settings`）：`allow` 里有 `mcp(cca_phone/*)` 就不问。`search_web` 不归 `deny` 管，它能搜网页。请求没成（没登录、额度用完了）不是错误，只说一段「⚠ …」。

它还没有真的操作过手机：2026-12-24 那次登录里请了两回，选的账号额度正好用完了，一步都没走。

## 实时画面（`py ios-remote`，`ios_remote.rs`；4.1.11 起）

控机上在跑 `swipt-server hub`（默认 `127.0.0.1:8923`，令牌 `~/.config/swipt/hub-token`）时才有；没有时说一句，登录照样。

- cca 起一个只活这一次的桥：只听 `127.0.0.1` 的随机端口，地址里带 128 位一次性凭证（`ws://…/ws/<凭证>` 给 App 的 `IOSRemoteView`，`http://…/#<凭证>` 是本机网页 `ios_viewer.html`）。上游是控机的 Hub：
  控机就是本机时直接连，在别处时经 SSH 跑一段 perl（`REMOTE_PERL_BRIDGE`）把两头接起来，令牌在控机上读、放进握手头，不到这台机器上来。有人看才连上游；几个人看各连各的（Hub 自己共用一路画面）。
- 手机还没找好就能先开：桥等着会话文件；Team 指定了是哪台、又要等设备解析程序好几分钟的，先照 `peek`（只看手机在哪，不叫解析程序）开着，让人看得到它在给手机换代理。那时看不了不算完、也不说（`find_picture`）：
  解析程序可能给出别的 `hub_port`、令牌文件，也可能正要把 Hub 跑起来，等会话文件写好了再看一次，还看不了才说为什么。会话文件里的地址和正在看的不一样、那边也看得了，才断开、换过去（`follow`）。
- 名字、目录里可以有中文、空格：写进网址的设备名、`devices.json` 里没转义的路径都转成 `%XX`（Hub 按解开以后的比）；perl 从 JSON 读来的是字，拼路径、写套接字以前先换成 UTF-8 的字节，不然直接报错退出，cca 只看得出「连不上」。
- 只能看 / 能操作由桥分（`Viewer::take`），不靠 App、网页守着：会话文件旁边有 `.hands` 时（bash 在问 `ios.verify` 的前后放上、拿掉）点按、按键、文字才放行，别的时候只放行要一帧完整画面的和松手的。脚本点到一半时插进来的一下会点错地方，
  按着不放更会让 Swipt 一直等着。收回来的时候、断开以前，还按着的替他松开（`let_go`）。
- 告诉谁、说什么都由桥自己定（`Teller`，每 250 毫秒看一次，变了才说），画面什么时候开好都接得上：
  - App 里发 `screen` 事件（PROTOCOL 4.1）：在哪、轮没轮到人（`hands`）。能不能操作 App 只照它，不从 `ios.verify` 那一问推断——控机连得慢时，画面在问出来以后才开好；
  - 终端里打出网页的链接、在默认浏览器里打开（地址经 stdin 给 `osascript`），经 SSH 连过来的、不是交互的不开；Linux 只打链接；
  - `cca ios setup --screen off` 关掉以后平时不开，要人验证时照样开（`ask-app`、`ask-link`）：App 里只在那一问的时候有画面，答完了收走。bash 等它 5 秒（`ios_screen_start`）：等到了，那一问里就写着在哪；没等到的不耽误问，
    说一声画面还在连、`.hands` 里写上字，开好了、没连上都由桥接着说；
  - 看不了的：App 里总是说（`screen` 的 `why`，两种页上都显示；到验证那一问又去看时先发一条空的，把前一次的原因收掉，免得和「还在连」写在一页上）；终端里说过一次就不重复，
    只有刚说了「还在连」的才再说（`no_picture`）。
- 网页（`ios_viewer.html`）里画面坏了自己恢复：解码器出过错就不能再用（显卡进程重启、有一帧的数据坏了），而手机发来的参数集每次都一样，所以连同记着的参数集一起丢掉、要一帧完整的画面，来了就重新建一个；屏幕不动时显卡进程重启，解码器不报错、
  画布却空了，听 `contextrestored`。要完整画面一秒最多一次，这一秒里又要的到时候补上（屏幕不动，手机不会自己再发）。
  App 的 `IOSVideoPipeline` 一样：有一帧解不了时渲染器的 `status` 还是正常的（macOS 27 上试过），只有 `didFailToDecode` 那条通知，听到了就要。
- 起它的不能是 bash 的函数（`py`）：`$!` 要是它本身，TERM 才到得了、`wait` 才等得到画面真的断开。它每 250 毫秒看一次父进程和会话文件，cca 没了自己退。
- 画面结束要在锁屏以前：录屏停下来的那条系统通知在下一次锁屏 / 解锁时出，锁了屏再断开，它会挡着下一次登录。

## 测试

- `cargo test`：`login::ios*`（先后、名字、目录、Team 的设备解析程序同意过才运行、自己配的怎么盖过 Team 的、`remote_swipt_command`、在那台 Mac 上起设备解析程序的那段 perl（这台机器上有的几种 shell 都真的跑一遍，断开时只收到一次中断、来得及收尾）、桥：没有凭证进不来、令牌不出现、只有轮到人时能操作、断开以前松开、换上游、先看不了的等会话文件再看一次、
  什么时候告诉人什么、中文的名字和目录——控机那一段 perl 真的跑）；`tests/ios_kit.rs` 的 `login_script`（`tests/ios_script.mjs`：三份脚本拼起来对着一台假的手机跑，Safari、「邮件」、Chrome、Gmail 各是照真的手机上读到的写的，要 Node；`step_*` 是一次一步的，截图切成的几张也在这里核对大小）；`tests/ios_view.rs`（`tests/ios_viewer.mjs`：网页的脚本对着假的浏览器跑，
  解码器坏了、画布空了、重新连接。要 Node）。真的解码要在真的浏览器里看：假手机推一路 HEVC，在无界面的 Chrome 里喂一帧长度写错的、经 CDP 的 `Browser.crashGpuProcess` 让显卡进程重启。
- regress `10f2.ios`：假的 `swipt`（`tests/setup.sh`：核对脚本经 stdin、网址不进命令行）、假 ssh 的 `swiptmac`（控机：自己的 HOME、自己的 swipt）、`ios_hub.rb`（假的 Device Hub）、`ios_view.rb`（扮 App：看画面、在不该点的时候点一下）。
  `$T/swipt_need_human` 停一次等人，`$T/swipt_hold` 让手机的操作停住（测试要在这时候看画面），`$T/swipt_fail` 是报错；`$T/hub_hold` 让控机的画面一直连不上（`late_run`：等那一问出来了才放开，测画面来得晚），
  等画面的 5 秒用 `CCA_SCREEN_WAIT=1` 调短。
- 请 Gemini 接着做：suite 的 `ios_helper`（真的 `cca-core`，bash 那一头由假的 `cca` 顶着：能请谁、给它的限制、每个工具、看到什么、不该看的没看到、没做成的各种、停止、第二回）；`tests/tool/fake/ios.rs`（假的 swipt、假 agy 的 `acp`：照 `ios_helper` 里一行一步地用工具，
  收到什么记在 `helper.log`；超过 10240 字节的图和真的一样不给）；regress `10f2.gem`（真的 cca 从头走一遍：怎么问、怎么记、怎么起 agy、限制加没加上）。
  真的 agy 离线跑一遍：临时的 HOME 里放一份假的登录文件，`CLOUD_CODE_URL` 指到本机假的 API（回的是照着用工具的 `functionCall`），`ios-assist` 起的 `CCA_SELF` 换成直接 `exec agy` 的脚本；看请求里的 `functionResponse` 有没有 `inlineData`。agy 换了大版本就跑一次。
- App：契约测试 `FlowTests` 的 `iosRemoteTests`（事件、谁能操作、画面晚到；拿真的解码器喂坏的一帧，看它自己要一帧完整的）；`flow-ios-verify`、`flow-ios`（画面）、`flow-ios-nopicture`、`flow-ios-failed`、`account-ios` 几个截图场景。
- 真的手机上：要维护者同意（真的账号、真的手机）。
