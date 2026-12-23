# 在 iPhone 上登录（Swipt：`cca login --ios`、`cca ios`，4.1.8 起）

登录要在浏览器里点「继续」、收验证。账号平时在一台 iPhone 上用的，cca 经 [Swipt](https://github.com/swipt-automation/swipt) 操控那台手机：在它的 Safari / Chrome 里打开登录页、
点到底、取回授权码，交给这台机器上等着的 claude / codex / agy，再锁屏。三种工具都能（parity.md）；App 的接口在 PROTOCOL 4.15，Team 那一半在 team.md「iOS 登录」。

手机接在一台 Mac 上（下面叫控机：那里装着 Swipt）；cca 可以就在控机上跑，也可以在别的机器上（连同 Linux）经 SSH 让控机跑 `swipt`。

## 设置（config.json 的 `ios`，各台机器自己的）

`{"auto", "screen", "ssh", "ssh_key", "config_home", "resolver", "hub_port", "hub_token_file", "accounts": {账号: {"device", "browser", "auto", "ssh", …}}}`：`cca ios setup|bind|auto|forget` 改它。
账号的键是 `acct_id`（按邮箱：同一个邮箱的三种账号共用一台）。`auto` 默认开：知道用哪台手机就默认在手机上登录；`cca login 账号 --ios [设备]`、`--local` 说这一次的。
里面没有密钥：`ssh_key` 是私钥的路径，`hub_token_file` 是**控机上**令牌文件的路径。

## 用哪台手机（`ios.rs` 的 `resolve_target`）

先后：`--ios <设备>` 写明的 → 这台机器上绑定的（`cca ios bind`）→ 给账号的 Team 指定的（4.1.11 起，`team_phone`）→ 设备解析程序按账号找的（`resolver`）。

- 写明的、绑定的不经设备解析程序。Team 指定的**经它**：这台机器上配了它，就是要它先给手机对好代理和定位；请求里带着 `device`，它给的不是这一台（`same_phone`）就让它还原、停下，
  它没成也停下，不绕过它直接连。
- 设备解析程序：stdin 一个 JSON `{"version": 1, "op": "resolve", "tool", "key", "email", "alias", "node", "device"（4.1.11 起，Team 指定了才有）}`，stdout 最后一个 JSON 是
  `{"ok", "error", "device", "label", "expected_name", "browser", "ssh", "ssh_key", "config_home", "hub_port", "hub_token_file", "hub_device", "cleanup", "cleanup_state"}`（除了 `device` 都可以没有）；
  `cleanup` 是 true 时用完再叫它一次（`"op": "cleanup"`，带着 `cleanup_state`）。一次最多等 `RESOLVER_WAIT`（10 分钟）。
- 怎么连：照这台机器上配的；没配控机、本机也没有登记着这台手机的 swipt 时，照 Team 说的那台 Mac。私钥总是这台机器自己的（`ssh_key`，没写就照 `~/.ssh/config`）；
  `BatchMode`：不问密码、不问指纹；不转发 SSH agent、X11（`ssh_argv`：控机的地址可能是 Team 给的）。
- 不默认在手机上登录、说不清用哪台的照平常登录。`login_use_ios`（bash）问 `py ios-ready`：0 用手机、1 不用、3 是 Team 指定的手机现在用不了（stdout 说为什么）：没写 `--ios` 的说一声、照平常的方式登录
  （拿到账号的人不一定连得上那台 Mac），写明了 `--ios` 的（App 的「在 iOS 设备上登录」）停下来说原因。一次登录只问一次、前后都照它。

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
4. `ios_collect_code`：`py ios-run … start` 让手机打开登录页、一路点到底（`ios_script.js` 经 `swipt repl run -` 的 stdin 跑，头一行是 `const CFG = {…}`），从打开登录页算起最多 180 秒
   （`ios.rs` 的 `LOGIN_WAIT`）。退出码 0 是拿到了，`RC_NEED_HUMAN`（20）是停在人机验证、两步验证、要密码的地方，或者到点了还没走完：手机亮着，问 `ios.verify`，答完了 `py ios-run … collect` 接着走。这个账号登录不了的（在审核、被停用，没有能用 Claude Code 的套餐，浏览器里登录的是别的账号），
   看到那一页就停（退出码 1），照手机上的原话说；
5. 先结束画面、等它断开，再锁屏（`ios-run … lock`，后台做，退出以前等它）。开着画面时 `ios-run` 带 `keep`：拿到授权码自己不锁屏。没开画面时照旧在同一次里锁；
6. `ios_finish`（各个登录的 EXIT）：画面、锁屏都收尾，`py ios-cleanup` 给没锁上的锁上、让设备解析程序还原。取消、Ctrl-C、App 的「停止」都走这里。

手机没事、swipt 却报超时的有两处，脚本（`ios_script.js`）自己再试，别处不直接调：打开 App 一律经 `launchApp`（swipt 只等 3.5 秒，iOS 27 上有时 App 已经打开了才答：照前台是哪个 App 认，看了 5.5 秒还不是它才再打开，最多 3 次），
读屏幕一律经 `readAgain`（`readScreen`、`readText`）。没装、锁着、断开了这些再试也没用的当场报错。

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

上一次没登录成的话，浏览器还停在那时的页面上（没有套餐、在审核、填验证码……），而新的一页过 3～7 秒才来，这以前屏幕上一直是旧的。所以打开登录网址以前先记下
页面上的字：字换了，或者过了 10 秒（Safari 还在加载就再等，最多 30 秒），才照屏幕上的下结论、去点（`oldPageStays`）。旧的页面上键盘开着、看不到地址栏，先收起来。

锁屏、按 Home 键、打开 App 以前先等 1.8 秒（`waitAxIdle`）：swipt 读完屏幕、解锁以后，那条连接过 1 秒才断；没断就锁屏、按 Home 键、打开 App，手机可能从此读不出屏幕、也解不开（锁屏、按 Home 键的 2026-12-23 在真的手机上碰到过，打开 App 的照 Swipt 仓库里的说明）。
等几分钟不会好（隔 8 小时再看，大多又解得开了）。有的重连 swipt 就好了；按 Home 键的那次（`no answer to deviceAPIVersion within 7s`）重连没用，还要重启手机上的 `axauditd`。

从「邮件」回 Safari 先按 Home 键、点主屏幕上的图标（`tapSafariIcon`），8 秒左右，按之前、点之前各等的 1.8 秒算在里面。主屏幕读不出来（只读一次）、上面没有那个图标、点了 3 秒还没到 Safari，才请求打开；从主屏幕打开、打开「邮件」一直是请求。
不先请求，是因为一次登录里头一回从「邮件」请求打开 Safari 总是没有用：过了 11 秒，手机上还是「邮件」，再请求一次才切过去，一共 14～16 秒（后面几回一次就成，3.7 秒左右）。再请求也不能急：报超时以后马上再来、隔 4.9 秒再来都没用，隔 5.5 秒以上的都一次就成。
为什么头一次没用还不知道（都是 2026-12-23 在一台 iPhone SE 上量的）。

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

- `cargo test`：`login::ios*`（先后、名字、目录、`remote_swipt_command`、桥：没有凭证进不来、令牌不出现、只有轮到人时能操作、断开以前松开、换上游、先看不了的等会话文件再看一次、
  什么时候告诉人什么、中文的名字和目录——控机那一段 perl 真的跑）；`tests/ios_kit.rs` 的 `login_script`（`tests/ios_script.mjs`：`ios_script.js` 对着一台假的手机跑，要 Node）；`tests/ios_view.rs`（`tests/ios_viewer.mjs`：网页的脚本对着假的浏览器跑，
  解码器坏了、画布空了、重新连接。要 Node）。真的解码要在真的浏览器里看：假手机推一路 HEVC，在无界面的 Chrome 里喂一帧长度写错的、经 CDP 的 `Browser.crashGpuProcess` 让显卡进程重启。
- regress `10f2.ios`：假的 `swipt`（`tests/setup.sh`：核对脚本经 stdin、网址不进命令行）、假 ssh 的 `swiptmac`（控机：自己的 HOME、自己的 swipt）、`ios_hub.rb`（假的 Device Hub）、`ios_view.rb`（扮 App：看画面、在不该点的时候点一下）。
  `$T/swipt_need_human` 停一次等人，`$T/swipt_hold` 让手机的操作停住（测试要在这时候看画面），`$T/swipt_fail` 是报错；`$T/hub_hold` 让控机的画面一直连不上（`late_run`：等那一问出来了才放开，测画面来得晚），
  等画面的 5 秒用 `CCA_SCREEN_WAIT=1` 调短。
- App：契约测试 `FlowTests` 的 `iosRemoteTests`（事件、谁能操作、画面晚到；拿真的解码器喂坏的一帧，看它自己要一帧完整的）；`flow-ios-verify`、`flow-ios`（画面）、`flow-ios-nopicture`、`flow-ios-failed`、`account-ios` 几个截图场景。
- 真的手机上：要维护者同意（真的账号、真的手机）。
