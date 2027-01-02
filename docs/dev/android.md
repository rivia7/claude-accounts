# Android App（`android/`）

iPhone App（ios.md）在 Android 上的那一份：和它一样是服务器上的访客（server/README.md「手机（访客）」），接入电脑上开着的远程会话、看配对的电脑放上来的账号。
维护者 2026-12-03 定的：做到和 iPhone App 一样，一个阶段一个阶段做，各自测好、各自提交；做齐以后加进根目录 CLAUDE.md「几端一起做」，以后的新功能四端一起做（2026-12-04 做齐、加进去了：A12 ③）。

## 阶段

| 阶段 | 内容 | 状态 |
|---|---|---|
| A0 | 测试机上的编译环境（Docker）、`android/box.sh`、Gradle 的三个模块（`:kit` 先有 `Bytes.kt`，App 只有一页）、这台 Mac 上的静态检查 `tests/android_kit.rs`、这份文档 | 做完了（2026-12-03）：测试机上编过、单元测试过了、两台模拟器里截图看过 |
| A1 | 协议核心 `:kit`（和 CcaRemoteKit 一个文件对一个文件）、测试用的手机 `:guest`（`ccaguest`）；对着 `kit::spec` 核对，和真的服务器、真的 cca 端到端（在测试机上）；手机的端到端用例从 `tests/ios_kit.rs` 挪进 `kit::phone`，iPhone、Android 共用 | 做完了（2026-12-03）：`ccaguest kit-tests` 和 `ios/Tests/KitTests` 一项对一项，对着 `kit::spec` 都通过 297 项（`KIT_CHECKS`）；`bash android/box.sh e2e` 14 个都过（和 iPhone 共用的 8 个、静态的 6 个）；iPhone 那边照旧 8 个都过 |
| A2 | 服务器直接把通知交给 Android（不经 Google）：`push_set` 的 `env: direct`、取票的 `push_listen`、数据端口的 `listen`、每台手机一个信箱；服务器的级别 3 → 4（`SERVER_NEED` 还是 3）。Team 的服务器重新部署另外问 | 做完了（2026-12-03）：服务器那一半（单元测试、`tests/web_relay.rs` 的 `app_guest_gets_direct_pushes`）；`:kit` 的 `Listen.kt`（JUnit 的 `ListenTest`）、`ccaguest` 的 `push-set direct`、`listen`，`bash android/box.sh e2e` 15 个都过（多了 `direct_pushes_reach_the_phone`）。维护者的两台 Team 服务器 2026-12-06 升到了级别 4（4.0.0） |
| A3 | App 的骨架：存储（Android 的密钥库）、扫码配对、会话列表 | 做完了（2026-12-03）：密钥库在 API 37、API 26 的模拟器里自检过；`bash android/box.sh test` 单元测试 32 个（`:kit` 12、App 20）、截图 17 张，演示的会话在两台模拟器里拖过（`drag_check`）；`bash android/box.sh e2e` 16 个都过（多了 `in_the_emulator`：模拟器里真的 App 经链接打开、配对、列会话、重开、取消配对）。和 iPhone 不一样的、往后放的见「App」 |
| A4 | 终端：WebView 里的 xterm.js 只管画，输入、按键条、缩放是原生的。第一个能用的版本 | 做完了（2026-12-03）：`bash android/box.sh test` 单元测试 56 个（`:kit` 12、App 44）、截图 21 张（多了终端：整页、全屏、只看；api26 那张是画不了终端的那一句说明）；`bash android/box.sh e2e` 17 个都过（多了 `same_xterm`；`in_the_emulator` 多了接入 box 上的会话：照手机排、敲字、按键条和「快捷键」菜单、实体键盘的键、鼠标上报时的滚轮、返回就断开）。截图里看出来、一起修了的：xterm.js 不画光标（页面不拿焦点）、一行里有中文标点时后面的字往右错开（网页端同一个毛病，`server/web/app.css` 一起改了，部署 Team 的服务器以后才到用户那里）。和 iPhone 不一样的、往后放的见「终端」 |
| A5 | 签名、发布（GitHub Release 上的 `cca-android.apk`）、有新版本时提示 | 做完了（2026-12-03）：签名的钥匙（RSA 4096，到 2126 年）只在维护者的 Mac 上，证书的摘要钉在 `box.sh` 的 `CERT_SHA256`；`bash android/box.sh release` 编、跑单元测试、在不联网的临时容器里签、另开一个验（签名、证书、对齐、包名和版本号、最低 API 26、不是调试版、要的权限正好是两张表里的），在 api37 里装上开过（2.6 MB）；release.sh 每次公开版在后台跑它、附上（开头先查 `ANDROID_APP`、钥匙、测试机）；R8 发布版、调试版都开着。电脑上的 cca 经状态里的 `android` 说 App 最近一次改动的那一版，App 比它旧时会话列表上面提示、设置的「关于」里能下载：`bash android/box.sh test` 单元测试 61 个（`:kit` 12、App 49：多了 `AppVersionTest`、`AppModelTest` 的新版本提示）、截图 23 张（多了这两处）；`bash android/box.sh e2e` 18 个都过（多了静态的 `released`；`in_the_emulator` 修了一处时序：会话回的那一行夹在按键的回显中间，`tests/ios_kit.rs` 同样改了）。Google 的开发者验证先不做 |
| A6 | 账号的几页：总览、用量统计、折合金额、共享与同步 | 做完了（2026-12-03）：底下五个标签（总览、用量统计、折合金额、远程会话、共享与同步），账号页、会话用量从里面推进去，样子、口径、说法照 iPhone（「账号的几页」）。`bash android/box.sh test` 单元测试 76 个（`:kit` 12、App 64：多了 `AccountPagesTest`、`CostChartTest`）、截图 50 张（多了账号的几页：两台模拟器各五张，api37 另有往下滚的、别的筛选和别的账号的 14 张、深色的 3 张）；`bash android/box.sh e2e` 18 个都过。截图里看出来、一起修了的：用量统计、折合金额、共享与同步多了 iPhone 上没有的演示模式提示条（去掉了）；折合金额页账号下面各台设备那一行，名字被挤成「st…」（名字和中间的空白平分剩下的宽）。审查里看出来、一起修了的：工位显示器里滚动的代码按 Float 算，一分多钟才动一下（照 iPhone 改用 Double）；动起来时整个工位每一帧都重组；转场时又点一下同一个账号会推进去两份；读屏少了柱状图、按套餐筛选的名字。账号页上的操作（A7）、总览上说通知的那一句（A8）、新手的提示卡（A11）往后放 |
| A7 | 远程启动、远程管理 | 做完了（2026-12-03）：新建会话（挑模板、账号，开场白；在 App 这里等回话，起来了打开新会话的终端）、会话列表上结束会话（长按不动松手的菜单、左滑露出的「结束」）、远程管理（电脑名字右边的「⋯」，账号页的改别名、恢复默认别名、刷新用量、重置额度、时区跟出口，折合金额的「刷新」，调整账号的顺序），样子、口径、说法照 iPhone（「远程启动、远程管理」）。`bash android/box.sh test` 单元测试 90 个（`:kit` 12、App 78：多了 `LaunchManageTest`）、截图 66 张（多了 api37 上远程启动、远程管理的 16 张）；`bash android/box.sh e2e` 18 个都过。审查里看出来、一起修了的：长按不动松手的「不动」按挪过的路程算，按久了指尖抖一抖菜单就不弹（改成离按下的地方最远多远）；左滑缩回去的动画没停又拖，和手指抢；改别名的对话框可能在输入框装上以前要焦点；「刷新用量」「重置额度…」的读屏说明可能被盖掉、时区跟出口的开关没说点了做什么；拖动排序、带图标的提示、「结束这个会话？」各写了两份（合成 `DragOrder`、`IconNote`、`EndSessionDialog`）。iPad 的那几样菜单（A9）、main 上 3.9.5 的贴图片、给会话起别名、模板另设模型（合进 main 以后）往后放 |
| A8 | 推送的客户端：前台服务一直连着每台配对的 Team 服务器 | 做完了（2026-12-03）：会话里的通知弹成系统的通知（接着的会话推来的、会话里的程序写的 OSC 777 / 9、直推收到的，同一条只弹一次），点了回到那个会话、额度的打开那个账号；直推的登记照 iPhone 的规矩，前台服务连着每台服务器、闹钟叫醒说 PING、断了越等越久地重连，开机、更新以后接着连；终端在后台待 30 秒就断开、回到前台重新接上；设置里「通知」那一节、总览最下面那一句（「推送」）。`bash android/box.sh test` 单元测试 106 个（`:kit` 12、App 94：多了 `PushTest` 16 个，钟和定时器拨着走）、截图 68 张（多了设置里「通知」那一节、拉下来的通知栏）；`bash android/box.sh e2e` 19 个都过（多了静态的 `same_sounds`；`in_the_emulator` 多了直推：后台、深度待机时弹通知，点它回到会话，两条路来的只弹一次，更新以后接着收，取消配对后前台服务停了）。端到端里看出来、一起修了的：点通知带的 `account` 撞上调试版 TestDriver 认的键，点了以后它停了在跑的那一项（点通知带的键都加上包名）；模拟器默认没开深度待机（`force-idle` 只说没开）。审查里看出来、一起修了的：设置里「推送」那一行要等连完服务器才跟着通知的开关变（读到就先说）；重连、闹钟叫醒的测试用了真的时间、等回音的那一条测不出来（换成拨着走的钟，补上退避、待机时补连、旧连接再来的事件、取消配对、演示模式）；换了声音没有东西逼着换渠道的编号（编号带上采样的指纹，`same_sounds` 查）。Team 的服务器还没升到级别 4，真机没试过（「推送」的「没验证的」） |
| A9 | 平板的排法、键盘快捷键 | 做完了（2026-12-04）：宽的时候（平板、宽 720dp 以上）五个标签换成左边一竖排，「远程会话」分两栏：左边会话列表、右边一格一个终端（照 iPad 的 `TerminalDeck` 摆，最多一个、两个、四个），全屏时几格铺满；接着键盘时的快捷键照 iPad 的 `.commands`，⌘ 换成 Ctrl+Alt（Android 把带 Meta 的组合键留给系统，App 收不到）（「平板、键盘快捷键」）。`bash android/box.sh test` 单元测试 116 个（`:kit` 12、App 104：多了 `DeckTest` 8 个、`KeyCommandTest` 2 个）、截图 76 张（多了平板模拟器上的 8 张：横着竖着的分栏、全屏、账号页，按一遍快捷键对着 App 说的看）；`bash android/box.sh e2e` 19 个都过。审查里看出来、一起修了的：平板全屏时状态栏、导航栏的图标还照浅色主题；盖着新建会话、配对、调整顺序那一整页时实体键盘打的字还进下面的终端（`TermView.covered`）；换到只看的那一格时软键盘还弹着；手机上整页的终端盖着设置时「全屏显示」的快捷键用不了。真的平板、接实体键盘的真机没试过；帮助的那三项跟新手引导（A11），main 上的贴图片、起别名、iPad 分栏两格对调（合进 main 以后）往后放 |
| A10 | 小组件 | 做完了（2026-12-04）：桌面上的「账号额度」小组件，照 iPhone 的（「小组件」）：看哪个工具的账号加的时候选（Android 12 起可以不选、以后长按再改）；窄的头几个账号各两行，宽的一个账号一行，高的一个账号两行、右边两条用量上下排，最多 6 个，放不下的写「另有 N 个账号」；点一行打开那个账号的那一页，点别处打开总览。画的是 App 取到用量时照 iPhone 的口径算好、用同一把钥匙封着存的那一份，到时间线上的下一个时候（额度恢复、用量重置、「几分钟前更新」换字）闹钟叫它重画。`bash android/box.sh test` 单元测试 125 个（`:kit` 12、App 113：多了 `GlanceTest` 9 个）、截图 80 张（多了照小组件的尺寸画的 4 张：api37 的两页和深色的一页、api26 的一页；第一页最底下、截图外另画着最满的一个）；`bash android/box.sh e2e` 19 个都过（`in_the_emulator` 多了小组件：App 写的那一份另开读得出来，像在桌面上加的那样放一个、桌面上画出 alice 那一行，点它打开 App 里 alice 的那一页，取消配对后说没配对）；`bash android/box.sh release` 验过（新的依赖没多要权限，签好的 3.9 MB）。截图、审查里看出来、一起修了的：App 一开就崩（Glance 带进来的 WorkManager、Room 自带的 R8 规则在完整模式下留不住反射要用的构造函数，`proguard-rules.pro` 补了两句；box.sh 等不到 App 说话时打出崩溃的日志）；Android 12 以前右边的百分比、那句话比同一行的字高一点；账号多了 Glance 的视图超了上限就整个画不出来（最多 6 个，空白不用 `Spacer`，圆点、小条是着色的图）；Android 12 以前换了深浅色要等下次重画（App 在跑时马上重画）；密钥库一时出错时一直画成没配对；量的和画的尺寸各写一份（合成 `SmallSize`、`LineSize`、`TallSize`）。App 关着时不在后台取用量、没有锁屏上的那一种、Android 15 以前加的时候没有画好的预览（「和 iPhone 不一样的」「没验证的」） |
| A11 | 新手引导、演示模式、「更新了什么」 | 做完了（2026-12-04）：新手教程（五张，字照 iPhone）、「更新了什么」（照 Mac 按版本号认先后，最前面一条就是 `ANDROID_APP`：`tests/android_kit.rs` 的 `released` 查，发布的 skill 第 2 步写上了）、各页顶上的提示卡片、设置里的「帮助」，平板上 Ctrl+Alt+Shift+/ 打开新手教程（「新手引导」）；演示模式 iPhone 和引导一起补的那几样前几个阶段已经照着做了。`bash android/box.sh test` 单元测试 136 个（`:kit` 12、App 124：多了 `GuideTest` 10 个、`AccountPagesTest` 1 个）、截图 89 张（多了 9 张：新手教程的第一张、最后一张、更新说明，不带提示卡片的总览和账号页，深色的教程，api26 的教程和更新说明，平板上用快捷键打开的教程）；`bash android/box.sh e2e` 19 个都过。审查里看出来、一起修了的：引导弹着时按返回可能先退了下面那一页（平板全屏的终端、从设置回来以后推进去的账号页：引导一直登记着返回键，排到了后来重新登记的后面；改成弹出来时才登记，`keys_check` 在全屏的终端上打开引导、按返回看）；点「知道了」时提示卡片在原地淡出、下面的一下子跳上来叠在一起（照 iPhone 淡出、收起，下面的跟着挪）；自己弹的条件只写在界面里、没测（挪进 `AppState.guideReady`，`GuideTest` 一样一样盖上去看）；远程会话那张最后一条的小图是键盘（照 iPhone 的 hand.pinch 画了一个）；测试里同一个假的后端写了三份（合成 `Listed`）。顺手修了小组件的 `GlanceTest` 偶尔不过（演示的数据照查的那一刻算，两次查之间「1 小时 5 分」可能变成「1 小时 4 分」，App 照理该再写一次：照第二次查到的比） |
| A12 | 切到后台再回来这些；和 iPhone 逐项对照，然后加进「几端一起做」 | 分八次提交。①做完了（2026-12-04）：被系统关掉以后再打开，接回正看着的那个终端（`viewedTerminalMark` 记进这一页的状态，头一次 `onResume` 时 `restore`）；用户先点了通知、小组件、链接的，或者等列表的那几秒里自己打开了别的，照用户点的（`asked`、`untouched`；iPhone 同一次改成一样的，跟下一个 TestFlight）；粘贴（长按终端弹的那一小条、终端的菜单、实体键盘的 Ctrl+Alt+V）；回滚 4000 → 500 行（照 SwiftTerm、Mac）；读屏的提示（结束会话、终端选项）；终端菜单里「快捷键」那一层不带标题；配对页和 iPhone 不一样的几处写进文档。`bash android/box.sh test` 单元测试 138 个（App 126：多了接回终端的两个）、截图 89 张；`bash android/box.sh e2e` 19 个都过（`in_the_emulator` 多了切到后台再回来：10 秒、40 秒、换语言重建这一页、被关掉以后接回再粘贴、先点小组件的不接回，60 → 132 秒）；`ios/test.sh` 过了，`CCA_IOS_SIM=1` 的 `ios_kit` 10 个都过（`back_from_the_background` 多了先点链接的那一步）。审查和 e2e 里看出来、一起修了的：e2e 里总览的链接没指名（清单对外只接配对链接，系统找不到这一页）、换成和系统一样的语言不重建、按住 Ctrl+Alt+V 连着贴、剪贴板里只有空白时贴不出去（iPhone 照原样贴）。②做完了（2026-12-04）：合进 main（3.9.12），补上 3.9.5 以后手机上的那几样：贴图片（剪贴板里的、从别的 App 拖进来的）、给会话起别名（「重命名…」）、模板另设的模型、思考强度、快速模式，会话用量按时间 / 按金额，平板上两格对调，Team 不再提供的账号（留着、收起来），电脑「⋯」里状态栏那一项的新说法，折合金额算上「不在列表里的账号」和「无法识别账号」（照 3.9.12），键送不到程序时 Ctrl+C 关掉终端；终端、会话列表、平板的成对修改拆进 `.claude/rules/android-terminal.md`。`bash android/box.sh test` 单元测试 154 个（`:kit` 12、App 142）、截图 93 张（多了「不在列表里的账号」、按金额排的会话用量、Team 不再提供的账号的账号页和从折合金额点进来的那一张）；`bash android/box.sh e2e` 20 个都过（对照的 317 项两边一样）；回归 1347 个都过。审查里看出来、一起修了的：账号页带着 Team 不再提供的那一块时，从折合金额点进来少滚一项（`AccountDetail.costIndex`）；按键条、「快捷键」菜单按的 Ctrl+C 没走键送不到时关掉终端的那一步（`press` 也经 `typedKeys`）；平板上按住 Ctrl+C 关掉一格以后，连发的落进下一格（`downKey`）；会话用量的「按时间」「按金额」和说明挤在一项里（照 iPhone 另起一项）；合计的几份挪进 `CostTotal.parts`，补了测试（分开列的几行加起来是合计、去重、图的纵轴、留着 / 收起来、拖到哪一格、贴图片的结果和 Ctrl+C 交到 AppModel）。③做完了（2026-12-04）：和 iPhone 逐项对照（两个只读的子代理分页对，再一样一样核对：上面「和 iPhone 的对照」），对不上的两处改了：平板上的版心（放内容的有 640 宽、总览一行四张卡片：改成和 iPhone 一样 640 含两边的页边，一行三张，`PageColumn`），开着 App 时开关省电模式、系统设置里的动画，总览的画不跟着（`rememberMotion` 听着它们）；加进根目录 CLAUDE.md「几端一起做」（macos、ios、android 的 CLAUDE.md 跟着说，README 的 Android 那一条照现在能做的写）。`bash android/box.sh test` 单元测试 154 个、截图 93 张（平板上的总览一行三张）；`bash android/box.sh e2e` 20 个都过。④做完了（2026-12-05）：过渡动画（原来「还没补的」那两项；照 iPhone、iPad 的 `.snappy(duration: 0.25)`，`ui/Motion.kt`）：手机上整页的终端、平板的分栏进出全屏，平板上收起和打开会话列表、几格变了（多了、少了、对调、格数改了）。栏、框跟着动画走，终端只照最后的大小排一次（分栏里每一格是 `PaneColumn`）；让开的系统栏照它们在的时候算，系统不让收起的（分屏、自由窗口里的状态栏和导航栏，键盘出来时的导航栏）全屏时照样让开。`box.sh` 加了 `motion_check`（开着动画按两下 Ctrl+Alt+Enter：每按一下终端改几次大小、动画开始过没有、挪完了没有、框是不是最后的大小；api37 的整页终端、平板的两格）和 api26 全屏的终端那张（没有挖孔：两个小按钮在细的那一条里），api37 全屏的那张先按一下 Shift（按键条在导航栏上面）。`bash android/box.sh test` 单元测试 154 个、截图 94 张；`bash android/box.sh e2e` 20 个都过。截图、审查里看出来、一起修了的：平板进全屏以后几格的框停在原来的大小（挪的动画开始以后没重新量框：动画改成状态，`motion_check` 加了「挪完了是最后的大小」）；断了时那一句在动画里折行变了，终端跟着变高（照最后的宽度算）；没有挖孔的屏幕上退出全屏时两个小按钮一下子没了（改成盖在上面淡出）；全屏时不再让开系统栏以后，分屏里、键盘出来时收不起来的栏会盖住终端（照样让开；分屏没在模拟器里试）；平板的截图里任务栏的三个键压在分栏上（模拟器刚开机时桌面还当自己露在外面，不是 App 的：截图前等它换过来，`taskbar_settled`）。⑤做完了（2026-12-05）：合进 main（3.9.21），补上 3.9.13 以后手机上的那几样（照 iPhone）：折合金额只算经 cca 登录的账号、「无法识别账号」单独列着不算进合计，一台电脑经几个 Team 配对时它自己的那几样只算一份（`HostCost.perMachine`）；账号页的「模型检测」（3.9.17～3.9.20：上次的结论和回答像要的模型的比例、阈值，在哪台设备上检测的、几点以后能再检测，能远程管理时请电脑检测、排队、等着结论）和电脑「⋯」里各种工具的「模型检测的阈值」（3.9.20）；Team 不再分配的账号能直接删除（3.9.18：「保留」「删除…」，删除前在手机上问）；协议核心补上 `Scroll.kt`（iPhone 3.9.15、3.9.21 手指拖动终端时跟手的那一半），对照的多了 118 项（`KIT_CHECKS` 317 → 435，两边一样；滚动的在 `KitTests3.kt`，含隔着网络拖的模拟 `drag`）。App 那一半（跟着手指走的画面、节奏、惯性）在 ⑥。`bash android/box.sh test` 单元测试 162 个（`:kit` 12、App 150）、截图 98 张（多了账号页滚到「模型检测」的两张：能请电脑检测的、只能看的，「⋯」里「模型检测的阈值」的两层）；`bash android/box.sh e2e` 20 个都过；`ios_kit` 9 个都过；回归 1399 个都过。合 3.9.19、3.9.21 时各开两个只读的子代理，分别对照 App 那一层、协议核心和测试用的手机：只看出阈值那一层每种工具下面 iPhone 显示选中的那一项「60%（默认）」，这边照改了。截图、测试里看出来、一起修了的：演示的「工作」能检测模型以后，账号页提示那一句的旧断言跟着改；合并时两边各自加的规则合在一起超了大小上限（`phone-accounts.md`、`team.md`：去掉重复的指向、压了一句；`fingerprint.md` 里 Android 的那几处换成一句指向 `android.md`、`android-app.md`）。⑥做完了（2026-12-06）：App 那一半，会话里的程序自己翻页时手指拖着跟手（iPhone 3.9.15、3.9.21 的「拖动」，一句对一句：「终端」的「拖动」）：`ui/TermRoll.kt`（每一帧照 Choreographer，节奏、认画面、拼、惯性、停稳）、`ui/ScrollVeil.kt` 和 `term.js` 里盖着的那一层（拷 xterm.js 画好的行拼一条，挪着时对齐到屏幕像素、停在整行上时照摞起来的位置摆；每次拖动带着第几次，页面钉住上一次拼进来的那一帧，还没盖上时钉住 App 认过的上一帧；一帧里说的几句攒成一条）；滚轮几格一次写出去；xterm.js 自己的回滚照旧一行一行地翻（「还没补的」）。`bash android/box.sh test` 单元测试 173 个（`:kit` 12、App 161：多了 `TermRollTest` 11 个）、截图 98 张；`bash android/box.sh e2e` 20 个都过（`in_the_emulator` 多了 `swipes`：照 iPhone 的三种拖动，模拟器里滚轮的那次那头翻了 32 行、盖着的那一层摆了 74 次，隔 80 毫秒的 38 行、手指带着走的 72 帧里 0 帧没跟上，方向键的甩到顶 9 行、甩回 -9 行；截图 `e2e-swipe-1`、`-2`）。测试里看出来、一起修了的：`LaunchManageTest` 的模型检测偶尔不过（弹出「正在检测」那一句时还没记下请的时候：先记再弹）。两个只读的子代理审查（对照 iPhone 的逻辑；测试、文档和约定）里看出来、一起修了的：一帧里说给页面的几句分几条发，页面也许先照旧的位置画一帧（攒成一条 `z`）；拼出来的那一条少了 xterm.js 给行容器设的字距（最右边的字差半个像素）；按下时的那一帧晚到、被后面的顶掉时认的少算（留最早的那一帧，交来以前不发）；头一次盖上要拷的那一帧页面也许已经扔了（还没盖上时说留着它：`f`）；`TestDriver` 的等待照钟算、截图存不下不让 App 崩；`TermRollTest` 补上方向键、整屏换了、按下时的那一帧、一帧一条、App 卡住的几种。这一份照的是 3.9.21，main 上 3.9.22 的 184239fb（拖着时画面不再自己往回退）在 ⑦ 补上。⑦做完了（2026-12-06）：合进 main（3.9.22），照 184239fb 补上拖着时画面不再自己往回退：`:kit` 的 `WheelPacer.ahead`（头一次盖上时那头翻过了手指，手指和 `seen` 从那头翻到的地方算起，松手以后不挪）、`ScrollFollow` 的 `reached`（在路上的几下晚到、不指望了时画面走过去的那一截留着，拼出来的赶上来了、手指退回那一条里才不留）；`TermRoll` 的头一次盖上、`testSwipe` 每一帧加上这一帧拖的、`Roll.metrics` 的 `back`；对照多了 39 项（`KitTests3` 的 `drag` 加了时不时晚到一阵的、头一次才盖上的几种，`KIT_CHECKS` 435 → 474）。冲突只有 `cca` 的 `VERSION` 一处。`bash android/box.sh test` 单元测试 174 个（`:kit` 12、App 162：`TermRollTest` 12 个，`settled` 都查画面不往回退，多了头一次盖上时那头多翻的）、截图 98 张；`bash android/box.sh e2e` 20 个都过（`swipes` 四次拖动画面往回退的都是 0 行：滚轮 32 行，隔 80 毫秒的 39 行、71 帧里 0 帧没跟上，方向键 ±9；方向键甩到顶的那次空着的最多 21 行，以前 10–14 行：不指望了以后走过去的那一截不退回，iPhone 是同一套，松手照旧停在顶上）；`ios_kit` 9 个都过（对照的项数 474）、回归 1399 个都过；只读的子代理逐句对照 iPhone，没看出不一样的。⑧做完了（2026-12-06）：主屏上翻 xterm.js 自己的回滚也跟着手指走（照 Mac 触控板滑本地的回滚：「终端」的「拖动」）：`ui/LocalFill.kt`（Mac 的 `LocalFill`，多一个往前多要的 `ahead`：页面过两三帧才交来），`TermRoll` 的 `local`、`fill`（让页面翻到哪一行画一帧：`j`，一次只等一帧）、拉过头照真的头尾、滑过了头很快停下再弹回、到此为止时页面翻到停的那一行、画好那一帧再撤掉盖着的（`e`）；`term.js` 在开始时在回滚里放一个记号（挤掉最早的几行也认得出开始时的那一行；清屏、擦行、滚动区域里插行删行碰不到它，记号没了说 `X`）；停在最新那一屏的页面滚到最下面（`b`）；打了字、粘贴的到此为止、不翻。`bash android/box.sh test` 单元测试 191 个（`:kit` 12、App 179：多了 `LocalFillTest` 2 个、`LocalRollTest` 15 个）、截图 98 张；`bash android/box.sh e2e` 20 个都过（`swipes` 多了 Mac `ScrollCheck` 的 native 那两次：`flood` 两万行，往回拖 30 行带惯性翻了 45 行，屏幕最上面那一行从第 19978 行到了第 19933 行，让页面翻过去画了 4 次、露出空着的行 1 帧、画面往回退 0 行；甩回最下面拉过头 1.42 行、停在最下面；截图 `e2e-native-1`、`-2`）；回归 1399 个都过。两个只读的子代理审查（对照 Mac 的逻辑；测试、文档和约定）里看出来、一起修了的：记号原来放在光标那一行，会话清屏、擦行、在滚动区域里插行（Codex 不用备用屏时）会让它没了或者挪开（拖到一半撤掉、拼错行：改放在回滚里）；停在最新那一屏时照上一帧的那一行翻，这两三帧里又来了输出的话页面离底差几行、往后的输出也不跟着走（改成滚到最下面）；`LocalRollTest` 补上清屏、滚动区域、拖回最新那一屏时来了输出、停下以后马上又拖、晚到的帧、要再说一次的几种（换回原来的写法，前三种都不过） |
| A13 | 4.0.2 的普通屏幕、局域网直连（和命令行、Mac App、iPhone 同一次：remote.md「普通屏幕」「局域网直连」） | 做完了（2026-12-06）：`:kit` 补上 `Lan.kt`（iPhone 的 `Lan.swift`）、`Link` 的 `Route`（经中转 / 直接连）、`Frame.sized`、`Frame.past`、`pastPart`、`Attachment.onPast` / `direct`、`SessionInfo.lan`，`RemoteClient` 列会话时记下地址、接入先直接连，`HostStatus.inlineOn` / `lanOn`、`ManageOp.Inline` / `Lan`；`ccaguest` 的 `attach --lan`（说 `direct`）、`manage … inline|lan`、`statusJSON` 的 `inline`、`lan`，对照多了 12 项（`KIT_CHECKS` 474 → 486，两边一样）。App：回滚 500 → 5000 行，回放的几段先照那一段的大小排（`TermView` 跟页面说 `P`），终端的菜单里说「局域网直连」或「经服务器中转」，电脑的「⋯」里两个开关，演示的照着改；Android 17 的本地网络权限 `ACCESS_LOCAL_NETWORK`（`LocalNetwork`：有能直接连的会话时问一次，没同意时不直接连）。`bash android/box.sh test` 单元测试 193 个（`:kit` 12、App 181：`TerminalSessionTest` 多了回放的几段照先后带着大小交给画面、只在接着时才算局域网直连的两个）、截图 98 张（电脑的「⋯」里多了两个开关；菜单里带小字的一项上下各留 6dp，小字折了行的一项一项分得开）；`bash android/box.sh e2e` 的 `android_kit` 通过 21 个（对照两边都是 487 项、`lan_direct_from_the_phone`、远程管理开关普通屏幕和局域网直连、模拟器里的真 App 接入时宿主按段回放），新的 `term_page` 在测试机上跳过（没有 Chrome），在这台 Mac 上的真 Chrome 里过了：`term.js` 收到 `P` 马上改大小的话，回放的几段都照最后的大小解析，所以改大小排进 xterm.js 的写队列 |
| A14 | 分屏里打开会话不自己弹键盘（和 iPad 同一次：「终端」的「什么时候接键盘」） | 做完了（2026-12-06）：用户在折叠屏上分屏时，打开远程会话软键盘和按键条一下子占掉窗口的一大半。分屏、自由窗口里（`isInMultiWindowMode`）没接实体键盘时，打开会话、平板分栏里换到一格、盖着的那一页拿掉以后 App 不自己弹软键盘，只拿焦点，点了终端才弹；软键盘已经在别的终端上弹着的（分栏里换一格）照样接过来，刚点了的那一格不收回去，盖上以前用户弹着的拿掉以后照样弹回来（`TermView.takeKeyboard`、`TermInput.popsKeyboard`；三处看接没接实体键盘的合成 `Configuration.hardKeys`）；整个屏幕时照旧。iPad 的分屏、侧拉、台前调度同一次改的（`TerminalSurface.autoFocus`）。`bash android/box.sh test` 单元测试 194 个（`:kit` 12、App 182：`TermInputTest` 多了分屏里弹不弹的一个）、截图 98 张（测试机的模拟器接着实体键盘、截图时不在分屏里：打开会话照旧接键盘，按键条在下面）；`bash android/box.sh e2e` 的 `android_kit` 通过 21 个（`term_page` 在测试机上照旧跳过）；`ios/test.sh` 过了（截图里 iPhone 整页的终端照旧一打开就弹键盘）；回归 1414 个都过。分屏那一路没在模拟器里试（Android 的模拟器接着实体键盘、截图的流程不进分屏，iPad 的分屏也没在模拟器里摆），要在真的折叠屏、iPad 上看 |
| A15 | 平板、展开的折叠屏上打开会话也不自己弹键盘（A14 的后续，和 iPad 同一次：「终端」的「什么时候接键盘」） | 做完了（2026-12-06）：4.0.3 发出去以后，用户在展开的折叠屏上整个屏幕用（App 自己的左右分栏：左边会话列表、右边终端），打开会话照旧弹键盘，连会话列表一起盖住下半个屏幕：A14 只看了系统的分屏、自由窗口。改成 App 自己接键盘时只有手机整个屏幕显示才弹；平板、展开的折叠屏（`isTablet`：最窄的一边有 600dp，竖着拿、照手机排的整页终端也算）和分屏、自由窗口里一样只拿焦点，点了终端才弹（`TermInput.popsKeyboard` 多看一样 `tablet`）。iPad 上整个屏幕的分栏同一次改的：`TerminalSurface.autoFocus` 只看是不是 iPad（原来比窗口和屏幕大小的那一步用不着了）。`bash android/box.sh test` 单元测试 194 个（`TermInputTest` 分屏里弹不弹的那一个换成 `appTakesKeyboard`：手机、平板、分屏，接着实体键盘、键盘已经弹着的几种都算一遍）、截图 98 张（模拟器接着实体键盘：打开会话照旧接键盘）；`bash android/box.sh e2e` 的 `android_kit` 通过 21 个（`term_page` 照旧跳过）；`ios/test.sh --build` 过了。没接实体键盘的这一路照旧没在模拟器里试，要在真的折叠屏、iPad 上看 |
| A16 | 一直显示按键条（和 iPhone / iPad 同一次：「终端」的 `ui/KeyBar.kt`，ios.md「按键」） | 做完了（2026-12-07）：用户在展开的折叠屏上看 Antigravity 的 /btw（要按 ↑ ↓ 翻），A15 起打开会话不弹键盘，按键条又跟着键盘才出来，得先点终端把键盘弹出来。改成能打字、没关掉的会话按键条一直在终端下面（平板分栏里在几格下面；键盘弹出来时在键盘上面），没弹软键盘、没接实体键盘时中间那一截最前面多一个回车；终端菜单里的「一直显示按键条」打勾，默认开着（`AppState.keysPinned`，设置里的键 `keysPinned`），关掉以后和以前一样。什么时候有、带不带回车在 `TermInput.keyBar`。`bash android/box.sh test` 单元测试 197 个（`TermInputTest` 多了 `keyBarShown`、`AppModelTest` 多了 `keysPinnedIsKept`）、截图 100 张（多了 `api37-terminal-keys`、`tablet-deck-keys`：收起键盘以后按键条还在终端下面、几格下面，多一个回车；模拟器接着实体键盘，别的几张照旧没有回车）；`bash android/box.sh e2e` 的 `android_kit` 通过 21 个（`in_the_emulator` 按键那一步最后点按键条上的回车把那一行交出去；`term_page` 在测试机上照旧跳过）。iPhone / iPad 那一半：`bash ios/test.sh` 过了、截图看过（`terminal-keys`、`ipad-deck-keys`，关着的样子带 `-keysPinned NO` 看过），模拟器里端到端过了（`in_the_simulator`：接着键盘时没有回车、收起键盘以后点它把那一行交出去；`back_from_the_background`）；回归 1421 个都过。没接实体键盘的这一路（软键盘弹出来、收起来时按键条跟着让）没在模拟器里试（Android 的模拟器接着实体键盘），菜单里点那个开关没有自动的测试（记不记得住有 `keysPinnedIsKept`，出不出来的规矩有 `keyBarShown`），要在真的折叠屏、iPad 上看 |
| A17 | 会话共享：看别人共享来的会话、把电脑上的会话共享给别人（和命令行、Mac App、iPhone 同一次：remote.md「会话共享」，ios.md「会话共享」） | 做完了（2026-12-30，随 4.2.5 发布）：单元测试 264 个；`e2e` 27 条都过（两边互相共享、真的 App 打开链接接进去看、对方停了以后说一声），截图看过。真手机没试过。`:kit`：新的 `Share.kt`（iPhone 的 `Share.swift`）、`PairInvite.share`、`Peer.share`、`RemoteClient.shares` / `sharing`、`SessionInfo.canShare` / `shared`；`ccaguest` 的 `share`，对照多了 23 项（`KIT_CHECKS` 626 → 649，两边一样）。App：「共享会话」那一页、「共享给你的」一组、打开共享链接（清单里多接 `cca-remote://share?…`），二维码用本来就有的 ZXing core 算，共享链接掺的 X25519 用本来就有的 BouncyCastle（`Crypto.kt` 的 `LinkKey`），没加依赖，也没多要权限 |
| A18 | 续接以前的会话：在「会话与评审」里用原来的账号接着它，原来的账号用不了时先选一个（和命令行、Mac App、iPhone 同一次：ios.md、launch.md 的「在手机上续接会话」） | 做完了（2026-12-31，随 4.2.6 发布）：单元测试 270 个（`LaunchManageTest` 多了 5 个，`AccountPagesTest` 多了 1 个）；`e2e` 28 条都过（多了和 iPhone 共用的 `a_phone_resumes_a_session`）；演示模式里几种情形各走了一遍（用原来的账号、换一个、要先选一个的、还开着的、没记下文件夹的、换成 Team 不再分配的），「续接」「换个账号续接」也真的点过，截图 137 张看过。真手机没试过。`:kit`：会话用量、评审导图每一行的 `HostResume`，`HostStatus.canResume` / `resumeLaunch`、`LauncherInfo.canResume`、`RemoteClient.resume`；`ccaguest` 的 `resume`，对照多了 5 项（`KIT_CHECKS` 649 → 654，两边一样）。App：展开的会话下面的「续接」「换个账号续接」、评审导图卡片上的「续接」、设置里怎么让电脑允许的那一句（A20 起没有了：不用另外打开）。没加依赖，也没多要权限 |
| A19 | 屏幕上自己滚的一块（/btw 的面板、评审的窗口、Codex 翻着看的几屏）直接拖着翻（和 iPhone、Mac App 同一次：ios.md「滚动」的「屏幕上自己滚的一块」，这边的做法在「终端」的「拖动」） | 做完了（2026-12-31，随 4.2.7 发布）：单元测试 278 个；`e2e` 的 `android_kit` 过了 29 个（`term_page` 照例跳过），真的 App 里 /btw 的面板、评审的窗口各拖 12 行带惯性，App 认出来的和程序翻的行数一样，截图看过（`e2e-swipe-btw`、`e2e-swipe-pane`）。真手机没试过。`:kit` 的 `Scroll.kt` 照 Swift 的加了 `ScreenPanel`（对照多了 65 项，`KIT_CHECKS` 654 → 719，两边一样），`TermRoll`、`TermView`、`ScrollVeil`、`term.js` 跟着改，新的 `PanelRollTest`，端到端多拖两种窗口。页面在真的 Chrome 里试过（`node tests/android_term.mjs`） |
| A20 | 启动时从授权目录里选项目、续接会话不用另外打开（和命令行、Mac App、iPhone 同一次：launch.md「在哪个文件夹里启动」「在手机上续接会话」） | 做完了（2026-12-31，随 4.2.8 发布）：单元测试 285 个（`LaunchManageTest` 多了 4 个）；`e2e` 的 `android_kit` 过了 30 个（`term_page` 照例跳过；多了 `a_launch_in_the_emulator`：真的 App 对着真的启动器选一个项目、在那里启动；和 iPhone 共用的 `a_phone_launches_a_session` 多了问有哪些项目、在选的那个里启动，`a_phone_resumes_a_session` 改成不用打开什么就能续接），截图 155 张，改到的几页看过（多了 `launch-project`、`launch-projects`、`launch-projects-find`，2 倍字号的 `bigtext-launch-projects`）。真手机没试过。`:kit`：新的 `Projects.kt`（iPhone 的 `Projects.swift`）、`LaunchTemplate.pick`、LAUNCH 的 `d`、`RemoteClient.projects`；`ccaguest` 的 `projects`、`launch … --dir`，对照多了 15 项（`KIT_CHECKS` 719 → 734，两边一样）。App：新建会话那一页的「在哪个项目里启动」和里面的「选择项目」（下面「远程启动、远程管理」），去掉了设置里怎么让电脑允许续接的那一句、「可以续接会话」。没加依赖，也没多要权限 |
| A21 | 定时任务（和命令行、Mac App、iPhone 同一次：schedule.md、ios.md「定时任务」） | 做完了（2027-01-02，随测试版 4.2.9-beta.1 发布）：单元测试 293 个（`ScheduleTest` 8 个）；`e2e` 的 `android_kit` 过了 32 个（`term_page` 照例跳过；多了 `a_schedule_in_the_emulator`：真的 App 对着真的启动器、真的 cca 把一个任务加上、跑、合并、改、不要了、删掉，还有和 iPhone 共用的 `a_phone_plans_tasks`），截图 169 张，定时任务的 14 张看过（api37 九张、2 倍字号三张、平板两张），横过来选时间、弹着键盘时也另外看过。真手机没试过。`:kit`：新的 `Schedule.kt`（iPhone 的 `Schedule.swift`）、`ManageOp.Schedule`、`RemoteClient.schedule`、`HostStatus.hasSchedule`；`ccaguest` 的 `schedule`，对照多了 18 项（`KIT_CHECKS` 734 → 752，两边一样）。App：「远程会话」页顶上的切换、列表、加和改的那一页、一次运行的详情（下面「远程启动、远程管理」）。没加依赖，也没多要权限 |

定下来的（维护者 2026-12-03，别重新讨论）：
- 范围：做到和 iPhone App 一样（不只是远程会话），分阶段
- 推送：不用 Google 的 FCM，也不接各家手机厂商的推送。App 在前台服务里一直连着配对的 Team 服务器，服务器把封好的通知直接交给它（国内的手机大多没有 Google 服务，推送网关也在国内）。要改服务器、升服务器的级别；重新部署每次先问
- 分发：签好名的 `cca-android.apk` 放在 cca 的 GitHub Release 上（名字固定，配对页、README 给同一个链接）；签名的钥匙只在维护者的 Mac 上，不进仓库，另外备份（丢了的话用户要卸载重装）
- 发布（A5 时定的）：每次公开版都附上安装包（测试版也附，私有版不带），release.sh 在测试机上编、签，测试机连不上、钥匙不对就不发；
  只在 App 改了时提示新版本（`ANDROID_APP`，「新版本的提示」）；Google 的开发者验证先不做，到时候再定（包名、钥匙都不用变）
- 维护者有 Android 手机；装到真机上每次先问
- 编译环境在测试机的 Docker 里（维护者提的），这台 Mac 上什么都不装

Claude 提的、维护者没反对的：Kotlin + Jetpack Compose；minSdk 26（Android 8.0）；包名 `com.cca.remote`（和 iPhone 的一样）；界面只有中文；
终端用网页端那一份 xterm.js 5.5.0，在关得很严的 WebView 里只管画；协议核心是第五份独立实现（纯 Kotlin，不碰 `android.*`）。

## 和 iPhone 的对照

原则在 `android/CLAUDE.md`「和 iPhone 对齐」：iPhone 有的，Android 能做的都做，样子、口径、说法照 iPhone 的（iPhone 照 Mac App：它和 Mac 差在哪见 ios.md「和 Mac App 的对照」，那里差的这边一样差，只有手机有的这边一样有）。
2026-12-04 照两边的代码逐项核对过一遍（HEAD f63dd366，cca 3.9.12，两边的代码都在这个提交里）：每一页的每一节、每一行、按钮、菜单、确认、提示条、空的和出错时的样子、角标、提示卡片、
通知、小组件、设置、手势、快捷键、读屏的说法，对的是什么时候出现、写的什么、点了做什么。一样的不列，下面只记不一样的，细节在下面各节（「App」「账号的几页」「远程启动、远程管理」「终端」
「平板、键盘快捷键」「推送」「小组件」「新手引导」「新版本的提示」）。补上一项、发现新的差别就改这一节；新功能不往这里放，和 iPhone 同一次做好（根目录 CLAUDE.md「几端一起做」）。

| | iPhone、iPad | Android 手机、平板 |
|---|---|---|
| 数据 | 配对的电脑放上来的账号状态和会话的说明（协议核心 CcaRemoteKit） | 同一份（`:kit`，和 CcaRemoteKit 一个文件对一个文件） |
| 页、操作 | 总览（点进去是账号页）、用量统计、折合金额（会话与评审）、远程会话、共享与同步；设置、配对、新手教程和提示卡片。接入（操作 / 只看）、贴图片、给会话起别名、远程启动、续接以前的会话、定时任务、结束会话、把会话共享给别人、看别人共享来的（只能看）、远程管理 | 同左 |
| 通知 | Apple 的推送服务转来，通知扩展解开 | App 在前台服务里连着 Team 的服务器收（直推），自己解开 |
| 小组件 | 主屏幕的小、中、大，锁屏上的长条 | 桌面上的「账号额度」，大小照桌面给的 |
| 大屏、键盘 | iPad：侧栏、分栏（1、2、4 格），⌘ 的快捷键 | 平板：左边一竖排、分栏（1、2、4 格），Ctrl+Alt 的快捷键 |
| 更新 | TestFlight | GitHub Release 上的安装包，App 里提示新版本 |

### 不一样的（系统的规矩、做法定的）
- 通知（「推送」）：不经推送服务，前台服务在通知栏里常驻一条「正在接收通知」；设置里「推送」那一行连服务器时说「正在连接」（iPhone 是等推送令牌的「正在打开」），没有「获取 Apple 推送令牌失败」，
  通知被关掉了有一行直接打开系统设置里 cca 的通知；同一个 App 的几条由系统收成一组（iPhone 按会话叠：`threadIdentifier`）；两声提示音是两个渠道（「做完了」「在等你」），渠道建好以后声音只能在系统设置里改。
  解不开的（这台手机上已经没有那个配对、被改过的）不弹、回执掉（iPhone 的通知扩展收到的推送一定要弹，弹的是推送里写的那句「远程会话里有新的通知」）。
  问能不能发通知：iPhone 配好第一台电脑时问，还没定的话第一条通知要弹时再问；这边有配对时问一次（配好以后、打开 App 时：早就配过对、更新上来的也问到），Android 13 起才要问，拒绝两次以后系统不再弹
- 小组件（「小组件」）：只放桌面（手机的锁屏上放不了 App 的小组件）；大小照桌面给的排，放几个账号照放得下的算，最多 6 个（iPhone 的小、中、大是 2、4、6 个）
- 终端（「终端」）：画面是 WebView 里的 xterm.js（iPhone 是 SwiftTerm），输入法、实体键盘的死键和 AltGr 由 App 自己接；没有能用的 WebView（80 以前）时终端那一块是一句说明。
  「选择文字」是一页能选的屏幕上的字和「全部复制」（手势都归 App，WebView 里选不了字）；菜单里多「粘贴」；长按弹的是系统的浮动工具条；「一直显示按键条」关着时按键条在软键盘出来、接着实体键盘时才有（iPhone 的贴在键盘上）；
  正在拼的字浮在终端上面；全屏时导航栏也收起来（从边上划一下暂时出来），返回键先退出全屏；按住 Ctrl+C 关掉一格以后，连发的不落进下一格（`downKey`；iPhone 是 `ctrlCCloses`，效果一样）；
  平板分栏换布局的动画里拿掉的一格一下子没了（iPad 淡出）；拖动时盖着的那一层拼的是页面拷下来的 xterm.js 画好的行（iPhone 拼 SwiftTerm 画好的位图），按下以后头一帧晚一帧到（页面先重画一遍再拷，交来以前不发滚轮、方向键；按着的是不是屏幕上自己滚的一块也照这一帧认，iPhone 按下时当场就认）；主屏上翻回滚也是拼着跟手（iPhone 是 UIScrollView 自己的回滚，这边照 Mac 的 `LocalFill`；页面过两三帧才交来，往手指走的方向多要手指 0.1 秒走的几行，头一帧盖上、赶上手指的那几帧也许露出一两行终端的底色）；
  滑着时按一下只是停住，不弹键盘、不开网址
- 后台（「终端」）：离开不到 30 秒回来连接一直接着，待满 30 秒断开（iPhone 是系统挂起 App 时断；这边前台服务让进程一直活着，不断开的话看不见的终端一直收着输出）；
  被系统关掉以后接回的终端记在 `onSaveInstanceState`（iPhone 的 `@SceneStorage`），从「最近任务」里划掉时前台服务开着的话进程还在、终端还在；点通知带一个只有 App 知道的记号（`noteSecret`：`MainActivity` 对外开放）
- 会话列表、调整顺序（「App」「远程启动、远程管理」）：长按松手才弹菜单（按住拖是调整先后），左滑露出的「结束」是自己画的；排序拖每一行右边的把手（iPhone 是列表的编辑模式），读屏用「上移」「下移」。
  多账号协作（2026-12-09，ios.md「多账号协作」）一样分组、一样的说法：一次协作在拖动里是一项（`AppModel.sessionBlocks`，队员画在领队那一项里、没有把手），队员左边那条线
  自己画（`drawRule`），状态标签读屏时连着该做什么一起念（iPhone 是那一行的提示）；2026-12-09 在测试机上编过、测过（`box.sh test`：单元测试 198 个、拖动调整先后两台都过；`e2e`：android_kit 21 个过），
  会话列表里协作那一块另外截图看过（标准截图滚不到 MacBook Air 那一组：照 iPad 的样子，深色也对）。2026-12-10 演示的协作挪到「工作室的 Mac mini」
  （这台让手机远程管理，领队那一行看得了看板），标准截图（`sessions`、`dark-sessions`、`sorting`、平板的 `sessions`）里就有那一块；`drag_check` 跟着改
  （第一台电脑是三个会话、后面一次协作的三行，api37 另拖一次领队那一行），看板、判别器另截 `swarm-board`、`swarm-route`；那天在测试机上：`box.sh test`
  单元测试 198 个、截图 102 张、拖动调整先后两台都过，`e2e` android_kit 21 个过（跳过的一个是 `term_page`）
- 会话共享（ios.md「会话共享」）：「共享会话」是盖在上面的一整页（iPhone 是弹出的一页）；二维码由 ZXing 算好、自己画（iPhone 是系统的 CoreImage），一样白底黑点、容错选中等；
  复制的链接标成敏感的，系统的剪贴板小窗里不显示内容（Android 13 起），到时候不会自己拿掉（iPhone 定得了；链接 10 分钟没人打开就作废）；「共享给你的」那几行左滑露出的「不再显示」是自己画的，长按弹的菜单同「会话列表」
- 定时任务（ios.md「定时任务」）：加和改是盖在上面的一整页（iPhone 是弹出的一页），改过字以后按返回键先问一句要不要丢掉（iPhone 那一页这时往下拉关不掉，只有「取消」关得掉）；几点是点了那一行弹出来的系统的钟（iPhone 是行里的时间选择器）；
  一行左右滑露出来的「现在运行」「删除」是自己画的，同会话列表
- 配对（「App」）：扫码前问相机的权限，不给时是「允许使用相机」，拒绝两次以后换成「在系统设置里打开」，从系统设置回来重新看一眼；相机打不开时说用下面的「粘贴」；扫码是 CameraX + ZXing（反色的码也认）；
  「粘贴」是普通的按钮（iPhone 是系统的 `PasteButton`；Android 12 起系统提示「已粘贴」），剪贴板里没有字时说一句；正在配时返回键不管用（iPhone 是不能往下划掉）
- 平板、键盘（「平板、键盘快捷键」）：iPad 的 ⌘ 换成 Ctrl+Alt（Android 把带 Meta 的组合键留给系统），粘贴是 Ctrl+Alt+V（iPad 的 ⌘V），系统的快捷键列表（Meta+/）里列着这几项；
  五个标签在左边一竖排，全屏的说明是「会话列表、旁边那一排都收起来」（iPad 是「上面那一排」），全屏时状态栏也收（iPad 不收）；会话列表那一栏的收起、显示是自己画的按钮（整页宽的 32%，320～400dp）；
  两格对调是自己做的拖动（iPad 是系统的拖放）；「外观」不列，更新说明、重新显示提示卡片不带快捷键（在设置的「帮助」里：Android 没有菜单栏）；设置是推进去的一页（iPad 是再盖一层）
- 远程管理（「远程启动、远程管理」）：「⋯」里自动审查按哪个模型折算，iPhone 是子菜单，这边点了以后菜单换成「返回」和那几个模型；灰着的那几项读屏说为什么（iPhone 是提示）
- 局域网直连（「终端」）：Android 17 起连局域网里的地址要「附近的设备」那一组里的本地网络权限，App 在有能直接连的会话时问一次（iPhone 是系统在头一次直接连时自己问「本地网络」）；
  没同意时不先试、直接经服务器（Android 上没同意的连接等满了才放弃，iPhone 马上失败）。只认 Wi-Fi、有线、开热点、USB 共享的网卡（iPhone 只认 `en`、`bridge`、`lo`）
- 新手引导（「新手引导」）：「更新了什么」照 Mac 按版本号认先后（iPhone 照编号 `n`），卡片上那行小字是「4.0.0 更新了什么」；教程里说 iPad 的两处改说平板；没有「有引导以前就配对过的算看过教程」；
  手机上从下面滑上来盖住整个屏幕，平板上是中间一张卡片
- 底下那一排标签的字跟着系统的字号放大（放得下为止：「账号的几页」）；iPhone 的标签栏是系统的，字不跟着放大
- 页面的样子：页边 16（iPhone 的滚动页是 20：常见的 Android 手机最窄 360dp，放内容的 328 和最窄的 iPhone 的 335 差不多），版心和 iPhone 一样最宽 640、含两边的页边（`Marks.kt` 的 `PageColumn`）；
  拉下来刷新、开关、对话框是 Material 的样子；手机的名称默认「我的 Android 手机」（平板「我的 Android 平板」，不用系统里的设备名）；时间不准那一句说去「系统设置的『日期和时间』」打开自动设置
  （各家的设置不一样）；失败多两句：密钥库用不了、存不下；「共享与同步」的角标读屏说「N 台电脑的 Team 要处理」（iPhone 的角标是系统念的数）；开源许可那一页列的是这边用的
  （Bouncy Castle、xterm.js、ZXing、AndroidX、Kotlin；iPhone 是 SwiftTerm），换了依赖跟着改
- iPhone 照 Liquid Glass 补的几样（2026-12-08，ios.md「App」的「样子的规矩」），这边照 Material 的不跟：
  底下那一排往下滚时不缩小（iPhone 的 `tabBarMinimizeBehavior`；Material 的底栏、平板左边那一竖排一直在）；
  配对、设置、新建会话不从点的那个按钮放大出来（iPhone 的 zoom 过渡），照这边自己的进出；
  弹出那几页、盖在上面的一页里照旧是「取消」「完成」「关闭」几个字（iPhone 换成了系统的 ✕、✓，读屏念的字一样），所以「调整顺序」下面那句说明照旧写「点「完成」后」
  （iPhone 是「点右上角的 ✓ 后」，`ManageViews` 两边只差这一处）

### 只有 Android 有的
- App 有新版本的提示条、设置「关于」里的「下载新版本」（自己发安装包：「新版本的提示」）
- 设置里「允许在后台保持连接」（通知开着、连着服务器、省电优化管着 cca 时才有，点了系统问一句：「推送」）
- 读屏时图上的柱子能点选（「查看这一项」「取消选中」）：这边的图是画出来的，一根柱子另放一个透明的格子给读屏；iPhone 的柱子是 SwiftUI 的元素，读屏照样一根一根念

### 两份对不上的
2026-12-04 核对出、同一次改了的：版心（平板上放内容的有 640 宽，总览一行四张卡片：改成和 iPhone 一样 640 含两边的页边，一行三张）；开着 App 时开关省电模式、系统设置里的动画，
总览的画要等这一页重来才跟着（`rememberMotion` 改成听着它们，iPhone 的环境值马上就变）。

有意不一样的：会话列表正在查时又要查，iPhone 直接回，这边等正在查的那一次查完（`AppModel.fetch`：下拉刷新转圈转到真的查完）。新发现的写在这里。

### 还没补的
现在没有。进出全屏、平板分栏里几格挪位置的过渡动画 2026-12-05 补上了（「终端」「平板、键盘快捷键」）；会话里的程序自己翻页时手指拖着跟手（iPhone 3.9.15、3.9.21、3.9.22）2026-12-06 补上了，
主屏上翻 xterm.js 自己的回滚也跟手（iPhone 是 UIScrollView 自己的回滚；照 Mac 的 `LocalFill` 拼一条盖着挪：DOM 的画法只能整行翻）同一天补上了（都在「终端」的「拖动」）。

### 做不了、不做的
- iPhone 做不了、不做的这边一样（ios.md「做不了、不做的」：当宿主、在手机上运行三种工具，要电脑上的浏览器、终端、钥匙串或 Swipt 控机连接的登录与 iOS 登录配置，明文定下来不给的，显示、输入配对码，换私有版，「会话与评审」里的「复制会话 ID」「在访达中显示」、从评审导图跳到那个会话的用量）
- 经推送服务（FCM）推：不用 Google Play 服务（上面「定下来的」）；收通知靠前台服务，各家手机厂商自己的后台管理可能停掉它（「推送」的「没验证的」）
- 锁屏上的小组件：手机的锁屏上放不了 App 的小组件

## 依赖

维护者同意的名单（2026-12-03）。都写在 `android/gradle/libs.versions.toml`，只写已经用到的；名单以外的先问：
- AndroidX：core、activity-compose、lifecycle、navigation-compose、Compose（BOM）、webkit、glance（小组件，带着 WorkManager）、CameraX（扫码的取景）
- BouncyCastle（`bcprov-jdk18on`，MIT）：Ed25519、X25519（Android 13 以前系统里没有）
- ZXing core（Apache-2.0）：认二维码（不用 Google 的 ML Kit）
- kotlinx-coroutines（Apache-2.0）
- JUnit 4：只在测试机上跑的单元测试

CameraX 的 `camera-view`（取景框 `PreviewView`）带进来 appcompat 1.1.0（连着 fragment 那几个）、`camera-video` 和它要的 media3、guava，`camera-camera2` 带着 dagger：都是 CameraX 自己的依赖。
CameraX 的 Compose 取景（`camera-compose`）一样要整个 guava（JRE 的那一份），自己画取景框又要自己处理各种机器的旋转、裁切，所以用 `camera-view`；发布版经 R8 去掉用不到的。
Glance（`glance-appwidget` 1.2.0）带进来 WorkManager 2.7.1（Glance 照它排小组件的重画；带着 Room、androidx.startup，App 起来时它自己初始化）、DataStore（每个小组件存的那一份）、`core-remoteviews`：
都是 Glance 自己的依赖，要的权限 App 本来就要了（「存的东西、权限」）。Room、WorkManager 这两个旧版自带的 R8 规则没留反射要用的构造函数（R8 的完整模式不再顺带留下），
`proguard-rules.pro` 里补了两句，不然 App 一开就崩。

Gradle 的依赖校验开着：`android/gradle/verification-metadata.xml` 记着用到的每个文件的 SHA-256，对不上就不编。换了版本跑 `bash android/box.sh deps` 重新生成，看一眼 git diff 里新加的是不是该加的；
`tests/android_kit.rs` 的 `verified` 查 `libs.versions.toml` 里的都在里面。只从 Google（只问它自己的那几个组）和 Maven Central 拿。

## 环境

这台 Mac 上不装 JDK、Android SDK、Gradle（也不用 Gradle 的 wrapper）：都在一台 Linux 测试机的 Docker 里，`android/box.sh` 从 Mac 上经 ssh 指挥它。
测试机要能用 docker、有 KVM（`/dev/kvm`：模拟器要），连得上 Google、Maven Central、Docker Hub。

测试机的地址、钥匙不进仓库（仓库是公开的）：`CCA_ANDROID_BOX=root@192.0.2.10`（连哪台）、`CCA_ANDROID_SSH_KEY=~/.ssh/某把钥匙`（可以不设，照 ssh 自己的配置）。
放在环境变量里，或者主检出根目录的 `.env`（`.gitignore` 里有它）：box.sh 只认这两行、只取值，不当脚本执行。

命令（`bash android/box.sh 命令`，用法也写在脚本开头）：
- `test`：build，再 shots，测试机那头一次做完：锁从头拿到尾，截好的在同一次连接里传回来。分几次连的话，编完还没截时别的检出编一次，截的就是它的 APK；截完还没拿回来时别的检出开始截，拿回来的是它的半份
- `build [任务…]`：把 `android/` 和 `cca`（App 的版本号取它的 `VERSION`）打包送过去、编；默认 `:kit:test :app:testDebugUnitTest :guest:installDist :app:assembleDebug`（`TASKS`，`deps` 也照它），说单元测试过了几个。没编过时打出 Kotlin 的报错和日志的最后几十行
- `shots [api37|api26|tablet…]`：开模拟器、装上调试版，先让 App 把密钥库自己试一遍（不过就停），再截图，拿回 `android/build/shots/`（下面「测试」）。状态栏是演示模式（9:41、信号电量满），动画关掉，相机的权限先给了。不同步源码、不编：测试机上的调试版 APK 要是照这份检出现在的源码编的，不是就停下、说先 `build`（别的检出编过，或者这份改了还没编；上一次截的不动）。`build` 编出 APK 时把源码的摘要（`android/` 里的每个文件，`box.sh` 自己不算：只改截图的步骤不用重编；`cca` 的 `VERSION`）和 APK 的 SHA-256 记在测试机的 `apk.from`，`shots` 拿送过去的源码（只解到 `in/`）和现在的 APK 对；不记这个的旧 box.sh、`gradle`、`deps` 编出别的 APK，也对不上
- `e2e`：端到端（下面「测试」）：这台 Mac 上交叉编好辅助程序、测试程序，连同源码送过去，那头编 guest、调试版的 APK，开 api37 的模拟器，在和它共用网络的临时容器里跑 suite 的 `android_kit`，结果、日志、截图在同一次连接里传回 `android/build/e2e/`（没过的也传）
- `release [--check]`：发布用的安装包：编、单元测试、签（钥匙从这台 Mac 经 ssh 送进不联网的临时容器的内存盘）、验、在模拟器里开一次，测试机那头一次做完（锁从头拿到尾：编完到签，中间别的检出换不掉没签名的那一份），签好的在同一次连接里传回 `android/build/release/cca-android.apk`（下面「签名和发布」）；release.sh 在后台跑它
- `gradle 参数…`：跑一次 gradle（看依赖树、单跑一个任务）
- `deps`：重新生成依赖的校验和，在同一次连接里传回仓库
- `image`：照 Dockerfile 建镜像（名字是 Dockerfile 的 SHA-256 前 12 位：改了它就是新镜像，以前的删掉）。头一次十分钟上下，日志在测试机的 `logs/`
- `status`、`clean`：测试机上属于这里的东西、全删掉

测试机上只动这几样（不装宿主的包、不改 crontab、不 `docker image prune`），一次只跑一个 box.sh（`flock`；别的正在用时说一句、等它用完，最多一个钟头：`LOCK_WAIT`，用得最久的一次是 `test`：从编到截图一直拿着，二十五分钟上下）：

| 东西 | 是什么 |
|---|---|
| `/srv/cca-android/` | `up/`（Mac 那头不拿锁就送上来的：各份检出自己的脚本 `box-摘要.sh`、`release` 的源码；放了一天以上的删掉）、`in/`（这次送来的源码）、`src/`（编的地方：照 `in/` 同步，编出来的留着下次用）、`out/`（拿回 Mac 的）、`logs/`、`apk.from`（调试版的 APK 是照哪一份源码编的） |
| 镜像 `cca-android:<摘要>` | `android/docker/Dockerfile`：JDK 21、Android SDK、模拟器和两个系统镜像、Gradle，8 GB 多 |
| 卷 `cca-android-gradle` | Gradle 的缓存（下载的依赖、编译的缓存） |
| 卷 `cca-android-avd` | 模拟器的设备 api37、api26、tablet；调试版签名的钥匙（`ANDROID_USER_HOME`：每次编都用这一把，`adb install -r` 才装得上） |
| 容器 `cca-android-emu` | 截图、端到端时开的模拟器，用完就关 |

要拿回 Mac 的（截图、端到端的结果、签好的安装包、生成的校验和）都在拿着锁的那一次连接里传回来（测试机那头写到 stdout），不另连一次去拿：那时锁已经放了，等在后面的别的检出一开始就把它们清掉、换掉。
脚本送上去时名字带着它的摘要（`up/box-摘要.sh`，送全了、摘要对得上才换上去）：几份检出各跑各的那一半。共用一个名字的话，这边送上去、还没跑，别的检出送的就把它换了。
`src/` 是几份检出共用的，照 `in/` 同步时比的是内容（`rsync --checksum`），不是大小和时间：同一个文件在两份检出里大小一样、改的时间落在同一秒（一个命令一起检出、一起改的）时，照大小和时间比就当它没变，编的是上一份检出的那一个，退出码照样是 0。换了内容的文件时间是同步的那一刻（`--no-times`），不跟着送来的走：Gradle 记着每个文件的摘要，大小和时间都没变就不重算。同步完再对一遍（`in/` 里的每个文件 `src/` 里都是一样的内容），不一样就停，不拿别的源码编。

编的时候每次一个临时容器（`--rm`，最多 32 个核、32 GB），不留 Gradle 的守护进程，热的时候编一次二十几秒。

### 版本

| 什么 | 版本 | 在哪 |
|---|---|---|
| JDK | Temurin 21（Ubuntu 24.04），按摘要钉住 | Dockerfile 的 `FROM` |
| Android 命令行工具 | 22.0（`commandlinetools-linux-15859902`） | Dockerfile，SHA-256 |
| Gradle | 9.9.3 | Dockerfile，SHA-256 |
| SDK | platform 37.2、build-tools 36.0.0 | Dockerfile |
| 模拟器、platform-tools、系统镜像 | 建镜像时最新的（sdkmanager 不让挑版本，装了什么记在镜像里的 `/opt/android-sdk/installed.txt`）；系统镜像 Android 17（API 37）、Android 8.0（API 26），AOSP 的、不带 Google 服务 | Dockerfile |
| Android 的 Gradle 插件、Kotlin | 9.5.3、2.5.0 | `gradle/libs.versions.toml` |
| Compose BOM、activity | 2026.12.00、1.13.0 | 同上 |
| navigation-compose、lifecycle、kotlinx-coroutines | 2.10.2、2.11.0、1.9.0（lifecycle、协程写的是别的依赖本来就要的那一版） | 同上 |
| CameraX、ZXing core | 1.7.0、3.5.4 | 同上 |
| BouncyCastle、JUnit | 1.87、4.13.2 | 同上 |

换版本：改 Dockerfile 或 `libs.versions.toml`，跑 `bash android/box.sh deps`（依赖）和 `bash android/box.sh test`，改这张表。

### 坑（2026-12-03 搭环境时碰到的）
- 命令行工具 23.0 起 `sdkmanager` 换成了「Android CLI」：运行时从 Google 下载它自己的程序（不钉版本），默认把用到的命令报给 Google。所以钉在 22.0（还是 Java 写的那一个）；模拟器带 `-no-metrics -crash-report-mode never`
- Compose BOM 2026.12.00 要 compileSdk 37.1 以上：`compileSdk { version = release(37) { minorApiLevel = 2 } }`。Android 的 Gradle 插件 9.5 默认用 build-tools 36.0.0，缺了会在临时容器里自己下（下了也留不下）：`gradle.properties` 里 `android.builder.sdkDownload=false`，要的都装在镜像里
- 模拟器只照 `ANDROID_AVD_HOME`、`ANDROID_EMULATOR_HOME` 找设备（不看 `ANDROID_USER_HOME`）。硬删开着模拟器的容器会在设备目录里留下 `*.lock`，下次一开就退出：开之前删锁、`-read-only`（每次都是刚装好的样子），关的时候 `adb emu kill`
- 冷启动：API 37 二十几秒，API 26 十秒上下
- 模拟器偶尔开到一半就僵住（到 2026-12-31 碰到过三次）：容器在、adb 连得上，问它什么都没有回音，等多久都不会好。以前要白等一刻钟才说没开好、整次都停；
  现在 `box.sh` 的 `emu_up` 一次最多等 `EMU_WAIT`（120 秒），没开好、自己退出了的都关掉重开，最多开三次
- API 26 的 AOSP 镜像带的 WebView 是 58；xterm.js 5.5.0 用了 `?.`、`??`，要 Chromium 80 以上：终端只在 API 37 上测，App 运行时查 WebView 的版本（太旧时只是终端用不了，别的照用；真的手机上 WebView 随应用商店更新）
- targetSdk 35 起系统强制内容画到状态栏、导航栏底下（edge-to-edge）：每一页自己让开（`safeDrawingPadding`）

## 结构

```
android/
  box.sh                     测试机上编、测（上面「环境」）
  docker/Dockerfile          编译环境
  settings.gradle.kts        三个模块；从哪些仓库拿
  gradle/libs.versions.toml  依赖的版本；verification-metadata.xml：它们的 SHA-256
  kit/                       协议核心：纯 JVM 的 Kotlin，不碰 android.*
  guest/                     测试用的手机那一头 ccaguest
  app/                       界面（Jetpack Compose）
```

- `:kit` 是配对、握手、记录、帧的第五份实现（辅助程序、`tests/kit/spec.rs`、`server/web/core.js`、`ios/CcaRemoteKit`）：格式改了五处一起改（`.claude/rules/remote.md`）。
  一个 Swift 文件对一个 Kotlin 文件、名字一样（`Bytes.swift` ↔ `Bytes.kt`），行为照 Swift 的（像 `unb64` 不收没补齐的，Java 自己的解码收）；和 iPhone 的成对修改见 `.claude/rules/android.md`。
  Swift 的对照测试（`ios/Tests/KitTests`）一项对一项搬成 `ccaguest kit-tests`（`guest/` 的 `KitTests.kt`、`KitTests2.kt`、`KitTests3.kt`），`kit::phone` 的 `against_the_spec` 拿 `kit::spec` 出的数据跑它；
  `:kit` 自己的 JUnit（`kit/src/test`）只测 Kotlin 这边才有的（像 Base64、十六进制的严格解码，`Listen.kt` 对着假的服务器）
- Android 才有、没有对应的 Swift 文件的：`Listen.kt`（直推：连着 Team 的服务器收通知，push.md「直推」；iPhone 的通知经推送服务）；Swift 有、这边多一项的：
  `Status.kt` 的 `HostStatus.androidApp`（电脑上的 cca 说的 Android 的 App 最近一次改动的那一版，「新版本的提示」；iPhone 经 TestFlight 更新，不看它）
- 移植的约定（Swift 改了照着改）：
  - Swift 的 public、internal 都是 public（guest 在另一个模块）；`init?(json:)` → 伴生对象的 `fromJson`，别的可失败的 init → `of(…)`；带原始值的 enum → `enum class X(val raw: String)` 加 `of(raw)`；
    带关联值的 → sealed class；只当命名空间的 enum → object；返回元组的 → 字段同名的小 data class（`AccountStatus.SlotReset`）
  - JSON 的值（`Json.kt`）：对象 `Map<String, Any?>`、数组 `List<Any?>`，整数是 `Long`、别的数是 `Double`，JSON 的 null 和没有一样是 null；Swift 的 `as? Int` 是 `jsonInt`（只认整数）。
    cca 给的数（美分、次数、token、百分比）用 `Long`，窗口大小、端口、个数的上限用 `Int`
  - 字数按 Unicode 码位（`scalarCount`、`prefixScalars`）；空白照 Unicode 的 White_Space（`isWhite`、`trimNL`）：Java 的 `isWhitespace`、`trim()` 和 Swift 的不一样（U+001C–001F、U+0085、不换行空格）；
    数字、十六进制只认 ASCII 的（`hexValue`，`Cost.kt` 里照 Swift 的 `Int(String)` 写的那个）：Java 的 `Character.digit`、Kotlin 的 `toIntOrNull` 还认全角的、别的文字里的数字
  - 线程：联网都是阻塞的，调用方放到 `kitIO` 上；`SerialQueue` 对 Swift 的串行队列，`mainExecutor` 是 Swift 的主线程（App 换成界面的线程，guest 是自己的一条），
    `monotonicClock` 是单调时钟（App 换成 `SystemClock.elapsedRealtime`）；时间、日历用 `java.time`（Swift 的 `calendar` 参数换成 `zone: ZoneId`）；
    Swift 的任务取消（`await` 抛 CancellationError）在这里是线程的中断：`Client.kt` 的 `pair` 每次联网回来看一眼（`stopIfInterrupted`），App 用 `runInterruptible` 跑它（`AppModelTest`、`:kit` 的 `PairCancelTest`）；
    收尾的 `pair_close` / `pair_drop` 发之前先清掉中断（Android 的 HTTP 看见中断就不收发了）
  - 平台的存储（钥匙串那几样）不搬：`RemoteStore` 由 App 实现（A3），guest 存在目录里（文件名和 `ios/tools/ccaguest` 的一样）
- `:guest` 是 `ccaguest`：命令、参数、输出、退出码和 `ios/tools/ccaguest` 一样（另有 `kit-tests`，直推的 `push-set direct`、`listen`），`tests/android_kit.rs` 的端到端用例（经 `kit::phone`，和 iPhone 共用）拿它当手机。
  JVM 上的命令行程序（`installDist` 出的启动脚本）：每条命令起一个 JVM（半秒上下），stdout、stderr 一律按 UTF-8 写；命令行参数 JVM 照 locale 解，所以跑的时候要 UTF-8 的 `LANG`
- 包名、App 的编号都是 `com.cca.remote`；桌面上的名字是 cca（和 iPhone 的一样）

### App
`:app`（`app/src/main/kotlin/com/cca/remote/`）照 iPhone App（`ios/App`）的分法，样子、口径、说法照它（成对修改见 `.claude/rules/android-app.md`，终端、会话列表、平板的见 `android-terminal.md`）：
- `model/`：`AppModel.kt`（整个 App 一份，放在 `CcaApp` 里，进程活着就在：状态是一个 `StateFlow<AppState>`，界面只读它、只调它的方法；配对的几步、15 秒查一次、会话的先后都在这里）、
  `Backend.kt`（真的经 `:kit` 的 `RemoteClient`，演示的不联网）、`Demo.kt`（演示的数据，和 iPhone 的 `Demo.swift` 一样）、`Store.kt` 和 `Keystore.kt`（下面「存的东西、权限」）、`Terminal.kt`（接着的终端，下面「终端」）、
  `Guide.kt` 和 `WhatsNew.kt`（新手引导，下面「新手引导」）、`Share.kt`（「共享会话」那一页的数据，下面「远程启动、远程管理」的「会话共享」）
- `ui/`：一页一个文件（`Welcome.kt` ↔ `RootView.swift` 的 `WelcomeView`、`Sessions.kt`、`Pair.kt`、`Settings.kt`，账号的几页见下面「账号的几页」，终端那几个见下面「终端」）；`Root.kt`（Navigation Compose：
  底下五个标签的那一页 → 设置 → 开源许可，配对是盖在上面的一层，跟着 `AppState.pairing` 走；终端在手机上也是盖在上面的一层，跟着 `AppState.terminal` 从右边滑进来，平板分栏时在「远程会话」右边：「平板、键盘快捷键」）；
  `Texts.kt`（界面上的字，照 `Texts.swift`）；`Design.kt`（颜色、字号、几样小部件：照 iPhone 的样子，不用 Material 默认的）；`Glyphs.kt`（自己画的十几个图标，不带 Material Icons 那个大包）；
  `Scanner.kt`（CameraX 取景）、`Qr.kt`（ZXing 认，正的、反色的都认；`QrCode` 算给对方扫的那一张：共享的链接）；`Guide.kt`（新手教程、更新说明的卡片，各页顶上的提示卡片：下面「新手引导」）；
  `Motion.kt`（进出全屏、平板分栏换布局的过渡动画：下面「终端」「平板、键盘快捷键」）
- 系统的字号（最大 2 倍，`sp` 跟着放大）：里面有字的按钮、胶囊、徽章只写最低多高（`heightIn(min = …)`，字的上下留几 dp），不写死 `height`：字比它高时下沿被切掉，折下去的第二行整个看不见
  （2026-12-31 以前 2 倍时「全部」「退出演示」「交给 ChatGPT」缺下沿，徽章「Ultra」只剩上半截，「全部备份」少一个字，看板的「收起」1.3 倍就缺）。Material 的按钮矮于 48dp 的套一层 `Snug`（`Design.kt`），不然上下多占出来；
  统计页表头那一行照 `chartTextScale` 放大（日期隔多远也照它）；定死多高的给字的放大封顶（分段按钮 1.2 倍、终端的按键条 1.5 倍）；铺满一行、几段平分的分段按钮（总览上选工具、设置里的外观）最长的那个一段里放不下时
  几段一起收到放得下（`SegmentsFit`）。平常的字号下都和写死时一样大。iPhone 一样：`.frame(minHeight:)`、`@ScaledMetric`
- 并排的几样，字大了放不下时改成上下排，不把名字、金额挤成「工…」「$11,…」（2026-12-31 以前 2 倍时用量统计、折合金额两页这样）；平常的字号下一律照旧并排。`RoomFor`（`Page.kt`）照这一块多宽、字大几倍定（不看写了什么，
  所以一页一起换）：用量统计、折合金额的表头和各行（`StatsRoom`：名字折行、几个数写在名字下面的 `StatsFigures`、小图占满一行，表头只剩日期），按模型的几行（名字自己一行，金额和细条在下面）。折合金额的合计一种一种试：
  表格、缓存命中率写到下面一行的、字紧一点的、一项一行（`FigureList`，再窄就名字和数都靠左）。账号页的额度一块占一行（`TileRows`），「用量」右边什么时候查的、名字下面的电脑和 Team 放不下时换到下一行。柱子下面的日期跟着隔远（`weekLabelStride`、`dayLabelStride`），挨着两头的往里挪，会碰到一起的不写（`datePlaces`）。
  别的各页（会话列表、总览、账号风控、SafeGuard、墓碑、共享与同步、浏览器、设置、新建会话、会话与评审、看板和判别器、共享会话、教程）一样：一行里的名字、说明平常最多一两行，字大了多给几行（`oneLine`、`twoLines`、`lines`）；
  名字后面的标签放不下就换到下一行（`TagLine`），右边的按钮、数、「已接入」写到下面（`SideOrBelow`）；几行要一起换的照 `RoomFor`；墓碑「分组对比」的卡片放不下两张时一张占一行；教程底下的两个按钮、终端上面和下面那两排，字一行、按钮一行。
  `RoomFor`、`FirstThatFitsLazily` 里面是量的时候才组合的，不能放进 `IntrinsicSize`、`FirstThatFits`（一量就崩）；`FirstThatFits` 几种都组合一份，里面开着的菜单会弹出两个，这时用 `BelowIfTight`（`SideOrBelow` 就是它）。
  外面先问它多高、再照着排的（总览一行几张卡片一样高的 `IntrinsicSize.Min`，平板分栏换布局时的 `PaneColumn`），里面自己写的排法要另外答多高，答的和排出来的一样（`BelowIfTightPolicy`、`StripRowsPolicy`；`RowHeightTest` 一个宽度一个宽度地比）：系统默认的答法拿最宽的去试，`BelowIfTight` 总答成上下排的高；
  `FlowRow` 照每样最窄能有多窄答，折成两行也只答一行的高，`TagLine` 用的就是它，所以卡片里名字和套餐那一行用 `BelowIfTight`。
  `FlowRow` 里的 `weight` 也照最窄多宽换行，所以换行的那几样里名字不带 `weight`（`TagLine` 给的 `name`）；从中间省略（`MiddleEllipsis`）只在一行时有，字大了改成末尾省略（`middleCut`）。
  iPhone 一样，做法是 `ViewThatFits`；两边的数一样，成对修改在 `.claude/rules/big-text.md`
- App 有新版本时会话列表上面提示、设置的「关于」里能下载（`AppVersion.kt`、`AppModel.kt` 的 `appUpdateOf`；iPhone 经 TestFlight 更新，没有这一样）：下面「新版本的提示」
- `src/debug` 的 `TestDriver.kt`（iPhone 的 `TestDriver.swift`）：只在调试版里，`am start` 带的参数（`--es pair 链接`、`--ez demo true`、`--es screen 哪一页`……，说明在文件开头）让 App 自己走一遍、不点界面
  （账号的几页：`--es screen accounts|account|account-cost|account-fp|account-actual|stats|cost|cost-sessions|cost-sessions-usd|review-map|review-guide|sharing`，筛选照默认的、或者 `--es tool|plan|team|layout|days|scope` 给的，`--ei account N` 是照配对的先后第几个账号，摆好了、真的画到屏幕上了说 `screen ready`
  （Android 10 起听系统说「这一帧交出去了」：模拟器没有显卡，夜景那样的一页头一次要现编几十个着色器，两三秒才出来，界面线程早就闲着了）；
  远程启动、远程管理：`--es screen launch|launch-project|launch-projects|reorder|browser-pick|browsers|risk|safeguard|cemetery|manage-ask|alias-teams|alias-ask|list-manage|toast`，和 iPhone 的 `-screen` 同名（`cemetery` 可以再给 `--es axis source`、`--es group max`、`--es scroll compare|tombs|end`，同 iPhone 的 `-axis`、`-group`、`-scroll`）；`--es launch 模板编号`（再给 `--es line`、`--es launch-account`、`--es dir`）照「新建会话」那样起一个、接着接入，
  说 `launch size 列 行`、`launch ok 会话编号` / `launch fail 原因码 那句话`（模板没写文件夹的先说 `launch projects 几个`），和 iPhone 的 `-test-launch` 一样；`--es resume 会话的编号`（再给 `--es launch-account`：换成这一个）照「续接」那样接着以前的一个，说 `resume ok 会话编号` / `resume fail 原因码 那句话`，和 iPhone 的 `-test-resume` 一样；`--es schedule 模板编号`（再给 `--es line 让它做什么`、`--es then 改成什么`，里面的 `\n` 是换行）把一个定时任务走一遍，每做成一样说一句 `schedule …`，和 iPhone 的 `-test-schedule` 一样；会话共享：`--es screen share|share-control|share-link|shared-only|shared-ask`，和 iPhone 的 `-screen` 同名；平板的分栏：`--es screen deck|deck-full`（和 iPhone 的同名：接入两个会话、再全屏），
  `--ez watch true` 一直说在哪一页、全不全屏、正在用哪一格（`watch 页 full|- 会话编号|none`），按了快捷键说 `key 名字`；小组件：`--es screen widgets|widgets-more`（照小组件的尺寸画的几个，
  `src/debug` 的 `widget/WidgetGallery.kt`，和 iPhone 的 `GlanceGallery` 同名的两页），`--ez glance true` 说 App 写给小组件的那一份（`glance 几个账号 工具:名字:标签=百分比,…`，和 iPhone 的 `-test-glance` 一样），
  `--ez widget true` 请桌面放一个，`--ez where true` 说 App 在哪一页；新手引导：`--es screen tutorial|whatsnew`（`--ei step 第几步`）、`--es tips off` 关掉提示卡片，和 iPhone 的
  `-screen tutorial|whatsnew`、`-step`、`-tips off` 一样；带参数打开的都不自己弹新手教程、「更新了什么」；切到后台再回来：`--ez restore true` 等被系统关掉以后接回的终端
  （`restored 会话编号`）、`--ez opened true` 说打开以后 10 秒里有没有终端（`opened 会话编号` / `opened none`），和 iPhone 的 `-test-restore`、`-test-open` 一样，
  `--ez states true` 接着以后连接的状态一变就说、`Attachment.spy` 的 `link …` 也说；`--es paste 文字` 像长按的那一小条那样粘贴一整行），
  说的话打到 logcat（标签 `cca-test`，先说 `run 记号`：读的只认那一句往后的，不靠 `logcat -c`，它时不时清不掉）；`src/release` 的那一份什么都不做

和 iPhone 不一样的、往后放的：
- 账号的几页、远程启动和远程管理、终端、推送、新手引导和 iPhone 不一样的在下面「账号的几页」「远程启动、远程管理」「终端」「推送」「新手引导」
- 排序：iPhone 是列表的编辑模式，Android 拖每一行右边的把手；两边都是不点「排序」也能长按一行拖。读屏：Android 用这一行的「上移」「下移」，
  「排序」按钮说双击以后做什么（「调整会话的先后」「结束排序」；iPhone 的提示是「拖动会话右边的把手调整先后」）。拖的时候列表刷新了不打断，
  放手时对上现在的列表（没了的去掉、新来的照它现在的位置插回去：`AppModel.kt` 的 `settled`）；拉下来刷新、开关、对话框是 Material 的样子
- 手机的名称默认「我的 Android 手机」（平板「我的 Android 平板」），不用系统里的设备名（常带着人名）；失败多了两句：密钥库用不了（`keystore`）、存不下（`store`）
- 配对那一页：iPhone 的「粘贴」是系统的 `PasteButton`（不弹提示），这边是一个按钮，点了才读剪贴板（Android 12 起系统提示「已粘贴」），没有字时说「剪贴板里没有文字」；
  扫码前问相机的权限，不给时那一块是「允许使用相机」（拒绝两次以后系统不再问，换成「在系统设置里打开」，从系统设置回来重新看一眼；相机打不开时说用下面的「粘贴」），iPhone 的相机说明是它自己的那一句；正在配时返回键不管用
  （`PairScreen` 的 `BackHandler`；「取消」照样点得了，中断配对）

### 账号的几页
A6：照 iPhone 的 `TabView`，底下五个标签：总览、用量统计、折合金额、远程会话、共享与同步。选着哪个记在设置里（`AppState.tab`，没选过是总览，和 Mac App 一样是首页）；
标签的字跟着系统的字号放大，最大到最长的「共享与同步」在一格里放得下，五个一样大（`Root.kt` 的 `TabLabelSize`）；平板左边那一竖排跟着字变宽，不缩；
总览、用量统计、折合金额各自推进去的页（账号页、会话与评审：`PageRoute`）记在 `AppState.paths`，返回键退一页，再点一次选着的标签回到最上面一层；每一页滚到哪儿各自记着
（`rememberSaveableStateHolder`），退出去的那一页再推进来从头开始。「共享与同步」的角标是几台电脑的 Team 要处理（`teamsNeedingAttention`）。
- 文件和 iPhone 的对照：`model/Accounts.kt` ↔ `Model/Accounts.swift`（`AccountMood` 一个账号现在怎么样、`AccountShelf` 总览的筛选）；`model/Pages.kt` ↔ `Model/Pages.swift`
  （用量统计、折合金额页列哪些账号、怎么分组，`CostScope`）；`model/DemoAccounts.kt` ↔ `Demo.swift` 的 `DemoAccounts`；`ui/Overview.kt` ↔ `Views/AccountsView.swift`（卡片、紧凑；
  卡片上的画 `DeskArt.kt` ↔ `Views/DeskArt.swift`、`DeskPainter.swift`）；`ui/AccountDetail.kt` ↔ `Views/AccountDetailView.swift`（头、那一句建议 `Advice`、用量、每周用量、折合金额、网络出口、会话），
  其中的折合金额 `ui/CostSection.kt` ↔ `Views/CostSection.swift`；`ui/UsageStats.kt` ↔ `Views/UsageStatsView.swift`；`ui/CostStats.kt` ↔ `Views/CostStatsView.swift`；
  `ui/CostSessions.kt` ↔ `Views/CostSessions.swift`；`ui/ReviewMap.kt` ↔ `Views/ReviewMap.swift`，`ui/ReviewTexts.kt` ↔ `ReviewTexts.swift`（评审的说法，一字不差）；`ui/Sharing.kt` ↔ `Views/SharingView.swift`；`ui/Risk.kt` ↔ `Views/RiskView.swift`，`ui/Safeguard.kt` ↔ `Views/SafeguardView.swift`，`ui/Cemetery.kt` ↔ `Views/CemeteryView.swift`（最上面的夜景 `CemeteryScene.kt`、`CemeteryArt.kt`、`CemeteryCard.kt` ↔ `Views/` 的同名三份，iPhone 和 Mac App 用同一份：risk.md「那张夜景」）；夜景、总览的画里一直在动的照 `ui/Stage.kt` 走 ↔ `Views/LayerStage.swift`（各是各的走法：下面「一直在动的画」）；`ui/Charts.kt` ↔ `Views/Charts.swift`（`CostChart` 的纵轴、横轴、表头的日期，
  和 Mac App 的 `CostChart` 同一套）；`ui/UsageViews.kt` ↔ `Views/UsageViews.swift`；`ui/CostTexts.kt` ↔ `CostTexts.swift`，`ui/AccountTexts.kt` 是 `Texts.swift` 里账号的那一半（`Texts` 的同名扩展函数）
- 这边自己的：`ui/Page.kt`（标签页 `TabPage`：大标题，往下滚收进顶上一栏；推进去的页 `PushedPage`；`FirstThatFits` 是 SwiftUI 的 `ViewThatFits`，`FirstThatFitsLazily` 只组合试到的；`InfoLabel`）、`ui/Marks.kt`（各标签页左上角的小标记；版心 `PageColumn`：和 iPhone 的 `pageColumn` 一样最宽 640、含两边的页边）。
  SwiftUI 的 `Grid`（折合金额的合计、会话用量展开以后的几行）在这边是 `FigureGrid`：每栏照最宽的那一格，按第一行字的基线对齐，最后一栏拿剩下的宽。演示模式的提示条和 iPhone 一样只在总览、远程会话上
- 一直在动的画（夜景、总览的插画）和滚动：iPhone 上怎么挪交给系统的渲染进程，App 每一帧什么都不做；这边没有给 App 用的这一套，有一处动了 Compose 就把整个窗口重画一遍，这一页上画的东西越多越贵。所以：
  - 照一个钟走（`ui/Stage.kt` 的 `Beat`）：一秒 12 次，动得慢的 6 次，流星走的那一会儿 24 次，几处都踩在同一格上、同一帧里一起画；上面盖着一整页（`AppState.covered`）、系统不让动时停下（`rememberMotion`）；
  - 不动的留成一张图（`keptLayer`，离屏的一层），别处在动、页面在滚时只贴它：顶上一栏、底下和旁边那一排、一页里的每一项（`pageItem`）。里面有一直在动的那一项写 `moving = true`：不整项留，里面不动的几块各留各的；
  - 图只有那一块自己那么大，画到外面去的会被切掉：点一下的波纹、阴影、往外挪的字要算进那一项里（总览「⋯」下面那 10dp 就是）。留着的图占显存（量的时候多 10～18 MB），不在屏幕上的过一会儿系统自己收走；
  - 会动的先画成一张小图（`Sprite`），每一帧只挪、转、放大缩小，不重画渐变和路径。
  - 量过（2026-12-27，测试机的模拟器，关掉调试的包）：停着不碰时界面和渲染两个线程一秒用多少，总览 56 → 24 毫秒，墓碑 66 → 38 毫秒；滚动时一秒画几帧，总览 26 → 36，墓碑 31 → 37。模拟器的 GPU 是 CPU 算的，渲染线程的时间大头是在等它：比这两个数要扣掉等的那一段，真机还没量过
- 各页顶上的提示卡片是 A11 做的，见下面「新手引导」；小组件是 A10 做的，见下面「小组件」；平板上的样子见下面「平板、键盘快捷键」；账号页上的操作是 A7 做的，见下面「远程启动、远程管理」；总览最下面说通知的那一句是 A8 补的
- A12 补的（main 上 3.9.5～3.9.12 的，照 iPhone）：会话用量那一页右上角选「按时间」「按金额」（`CostSessionOrder`，记在设置里，默认按时间；有电脑放上来按金额挑的那一份才给选，
  都是以前的 cca 时不给、照时间排，有的电脑没放上来时下面说一句 `costSessionsPartial`）；折合金额的合计、各组算上「不在列表里的账号」（删掉的、Team 不再分配而移出的，
  经 Team 同步过的含别的设备上的：各台电脑放上来的 `removed`，`Pages.removedShares` 去掉重复的，`costRemoved` 每种工具一行，列在各组最后；3.9.13 起不经 cca 登录的不算）和「无法识别账号」（列在最下面，写「未计入合计」：3.9.12 算进合计，3.9.13 起不算）；算进合计的几份、分开列的几行是 `CostTotal.parts`
- A12 ⑤ 补的（main 上 3.9.13～3.9.21 的，照 iPhone）：一台电脑经几个 Team 和这台手机配对时放上来几份，它自己的那几样（不在列表里的账号、无法识别账号、会话用量里认不出账号的会话、以前的 cca 给的近 30 天认不出账号的金额）
  只算一份（`:kit` 的 `HostCost.perMachine`，App 里经 `Pages.perMachine`）；账号页「网络出口」下面一节「模型检测」（`AccountDetail.kt` 的 `FingerprintSection`）：上次检测的每个模型一行（结论的颜色 `Palette.fingerprint`，
  只看结论，仅供参考的只在说明里注明（4.0.0 及以前画成橙色）；3.9.20 起结论带回答像要的模型的比例：「正常 92%」「疑似降智 22%」，不正常的下面说阈值、另有多少像别的，最下面说百分比是什么：`Texts.fingerprintLabel`、`fingerprintScale`）、
  什么时候在哪台设备上检测的、几点以后能再检测，还没检测过的说每天自动检测两次、阈值多少；正在检测（`fpb`，或者这台手机请了还没有结论：`AppState.fingerprintAsked`）时写「正在检测…」，
  那台电脑上排着队的（一次只检测一个账号：`fpb` 的 `queued`）写「排队等待检测（一次只检测一个账号）…」、按钮是「排队中…」；
  能请电脑检测时标题旁边是「检测模型」（下面「远程启动、远程管理」）。TestDriver 的 `account-fp` 一打开就滚到这一节（`fingerprintIndex`，和 iPhone 的 `-screen account-fp` 一样）
- 实际模型（2026-12-28，和命令行、Mac App、iPhone 同一次：cost.md「实际模型」）：`:kit` 的 `ActualModels.kt`（宿主的 `act`：`AccountStatus.actualModels` 是那个 Gemini 账号的，`HostStatus.actualModels` 是那台电脑上无法识别账号的）；
  账号页「时区跟出口」上面一节「实际模型」（`ui/ActualModelsSection.kt`，照 iPhone 的同名一节：那一句、一种一行（结论的标签，颜色 `Palette.actual`：一致绿、变体橙、不一致红；实际模型、几次，下面一行小字是选的模型、来源、哪几天）、
  没列出的还有几种，下面是那台电脑上「无法识别账号」的那一份，最后说比的是什么、名称一致不代表没有「降智」）；Gemini 的官方账号，它自己有记录、或者那台电脑上有无法识别账号的时才有（`AccountDetail.actualShows`）；
  字在 `ui/ActualTexts.kt`（和 iPhone、Mac App 一字不差）。TestDriver 的 `account-actual` 一打开就滚到这一节（`actualIndex`，和 iPhone 的 `-screen account-actual` 一样）。
  `bash android/box.sh test` 过了（2026-12-29）：单元测试 253 个（多了 `ActualModelsTest` 的 4 个）、截图 131 张（多了 `api37-account-actual`，和 iPhone 的同一张对着看过）；
  `bash android/box.sh e2e` 的 `android_kit` 通过 23 个（对照两边都是 610 项：多了实际模型的 2 项；跳过的一个是 `term_page`）
- 入口（2026-12-30，和命令行、Mac App、iPhone 同一次：team.md「入口」）：`:kit` 的 `Route.kt`（iPhone 的 `Route.swift`：服务器有几个地址时的先后和记性，记在 `RemoteStore` 的 `net <地址>`）、`PairInvite` 的 `a`、
  `HostTeam.entries` / `via`，`Requester.post`、`Link` 和直推的 `Listener` 照先后换地址，`RemoteClient.paths`；`ccaguest` 的 `paths`、`statusJSON` 的 `entries` / `via`。界面：「共享与同步」里每台电脑在 Team 里
  多一行入口（`ui/Sharing.kt`，`Texts.teamEntries`），设置里配对的电脑下面在经入口连着时说一句（`Texts.peerEntry`；`Backend.paths`、`AppModel.paths` 在 IO 线程上读）；演示的两台电脑带着一个入口
  （一台直接连、一台经它）；`AccountPagesTest` 多了 `teamEntriesSayWhichWay`。2026-12-30 在测试机上 `test`（单元测试 254 个；`api37-sharing.png`、`api26-sharing.png` 里有入口那一行）、
  `e2e`（android_kit 24 个：多了 `a_phone_behind_an_entry`，对照两边都是 626 项；`term_page` 照例跳过）都过了。设置里那一句要真的经入口连着才有，演示的数据里没有，截图里看不到

### 远程启动、远程管理
A7：照 iPhone 的 `Views/LaunchSheet.swift`、`Views/ManageViews.swift` 和账号页上的那几个按钮做，样子、口径、说法照它（iPhone 照 Mac App）。请电脑做的都经那台电脑的启动器
（launch.md）：`:kit` 的 `RemoteClient.launch` / `manage`，`Backend` 多了 `launch`、`manage`；演示的照 `Demo.kt` 的 `DemoLaunch` 回话（工作室的 Mac mini 让这台手机远程启动、
远程管理，重置额度、一起恢复默认别名先问一句；MacBook Air 的启动器不在线）。
- 新建会话：会话列表里每台电脑那一组最下面的「新建会话」、账号页「会话」下面的按钮（只列用得了这个账号的模板：`AppState.launchTemplates`）打开 `ui/LaunchSheet.kt`
  （盖在上面的一整页：模板、选项目、挑账号、开场白、「启动」）。选项目（模板没写文件夹的，4.2.8 起，和 iPhone 同一次：launch.md「在哪个文件夹里启动」、ios.md「新建会话（远程启动）」）：「在哪个项目里启动」一节，
  点进去是同一个文件里的 `ProjectPage`（盖住整页，返回键回到新建会话；`FilterField` 找、下拉重新读），`AppModel.fetchProjects`、`:kit` 的 `Projects.kt`、`RemoteClient.projects`。在 App 这里等回话（`AppModel.startLaunch` / `launch`）：那一页关了也照样等，没起成的原因那一页开着就写在那一页上、
  关了就弹出来说；起来了关掉那一页，打开新会话的终端（`fresh`）。新会话照多大起：`model/Launch.kt` 的 `TerminalGrid`（iPhone 的同名：这台手机上次在会话里打字时的大小，
  设置里的键都是 `terminalGrid`；还没打过字的照屏幕算，`Root.kt` 的 `GridGuess` 照窗口和终端的字号算好告诉它，高只算一半。顶上那一栏 iPhone 减 44、这边减 64）。
  那台电脑上选好了由谁评审的工具，账号那一节下面多一个「并行评审」的开关（4.1.28 起，照 iPhone，launch.md「起会话时打开并行评审」；用设置里的 `SwitchRow`），每次打开这一页都是关着的
- 续接以前的会话（2026-12-31，和 iPhone 同一次做的，ios.md「在手机上续接会话」）：「用量」展开的会话下面的两个按钮、评审导图卡片上的「续接」（`ui/CostSessions.kt` 的 `SessionResumeRow`、`ResumeMenu`，菜单里面都是 `ResumeItems`；`ui/ReviewMap.kt`），
  `AppModel.startResume` / `resume`（能操作那台电脑就能，4.2.8 起没有开关；要请电脑做的是 `model/Launch.kt` 的 `LaunchWhat`：照模板的、续接的，风控问过再起照它再请一次），`:kit` 的 `RemoteClient.resume`、`LaunchAsk.resumePayload`。和 iPhone 不一样的只有菜单：
  iPhone 是一层套一层的子菜单，这边点「换个账号续接」「带并行评审续接」换一页（同「更换」评审的那个菜单）。「用量」里的菜单照那一排按钮的左边摆：
  照第二个按钮摆的话往右放不下，会被 Material 推到贴着屏幕的边。会话那几行各包在 `key(x.id)` 里：刷新时换了先后，开着的菜单跟着它那个会话走
- 定时任务（2027-01-01，和 iPhone 同一次写的，ios.md「定时任务」；schedule.md）：「远程会话」页顶上的切换（`RemoteModePicker`，`AppState.remoteMode`）和列表（`ui/ScheduleViews.kt` 的 `scheduleSections`）、加和改的 `ScheduleTaskScreen`（填着的在 `AppState.scheduleDraft`）、一次运行的 `ScheduleRunScreen`；
  字在 `ui/ScheduleTexts.kt`，`model/Schedule.kt` 是 `ScheduleShelf`、`ScheduleDraft`（不变的一份，改一样换一份），`AppModel` 的「定时任务」一节和 iPhone 同名，演示的在 `model/DemoSchedule.kt`；选项目是新建会话的那一页 `ProjectPage`
- 结束会话：会话列表里长按一行、不动就松手弹出的菜单（接入、只看，不操作、结束会话…；读屏是这一行的自定义操作）和往左滑露出的「结束」，问过一句才结束（`AppModel.end`：
  开着它能操作的终端时用那个终端结束，不然在后台照新会话的大小接上它、结束、断开，20 秒还没结束成说一声）；在结束的那一行右边转圈、写「正在结束…」
- 远程管理（`ui/ManageViews.kt`）：会话列表、总览里每台电脑名字右边的「⋯」（`MachineMenu`：刷新用量、统计折合金额、调整账号的顺序…、恢复默认别名…、打开 / 关闭远程会话、
  终端里启动的会话也用普通屏幕 / 照工具自己的设置、打开 / 关闭局域网直连（这两样 4.0.2 起：账号的状态里有 `inline`、`lan` 的电脑）、打开 / 关掉状态栏里的本次金额、自动审查按哪个模型折算、
  判别器…（2026-12-10：多账号协作的偏好表，`ui/SwarmViews.kt` 的 `SwarmRouteSheet`））；多账号协作的领队那一行长按的菜单里、右滑都有「看板」（`SwarmBoardSheet`，盖在上面的一整页，
  返回键和「关闭」一样；ios.md「多账号协作」，`:kit` 的 `Board.kt`）；账号页的头（改别名、恢复默认别名）、用量（刷新用量、重置额度…）、折合金额（刷新）、「时区跟出口」的开关（和出口对不上时下面写着哪里对不上）；
  折合金额页的「刷新」（请每台能管理的电脑）；关着远程会话的电脑在会话列表里多一行「打开远程会话」。「调整顺序」是盖在上面的一整页（`ReorderScreen`：拖右边的把手，和会话列表一样经 `Design.kt` 的 `DragOrder`；
  读屏用「上移」「下移」）。一台电脑一次只请一样（`AppState.managingOps`）：等着的那个按钮转圈，别的灰着、读屏说为什么（`manageBlocked`）；电脑上的 cca 要先问的（重置额度、
  一起恢复默认别名要改的那张单子）照它问的原样问（`ManageAskDialog`），一起恢复默认别名时有账号在几个 Team 里都有别名的先问用哪个 Team 的（`AliasTeamsDialog`）；
  做完了底下说一句，过几秒多查两次列表。设置里「已配对的电脑」下面说怎么让手机管理电脑（`Texts.manageHint`）
- A12 补的（照 iPhone）：模板另设了模型、思考强度、快速模式的，新建会话那一页模板那一行下面写着（`Texts.templateKnobs`）；电脑的「⋯」里本次金额那一项改叫「在状态栏里显示本次金额、上下文和额度」
  （下面一行「之后启动的会话；自己设置过状态栏的工具不加」）；电脑上的 cca 有 Team 不再分配、还没定怎么处理的账号时，那个账号的账号页头下面多一块
  （`AccountDetail.kt` 的 `DroppedSection`：哪个 Team 不再分配，「保留」「删除…」（3.9.18 起，`dropped.del`；删除前照电脑上的 cca 问的那一句在手机上问，同意项 `dropped_delete`），以前的 cca 是「保留」「移出账号列表」；
  醒目的（`prominent`）放在后面：能删除时是「保留」（「删除…」只是红字、在前面），还不能删除时是「移出账号列表」（2026-12-08 起，和 iPhone 一样）；
  那台电脑让这台手机远程管理时才有，请电脑做的是 `ManageOp.TeamDropped`（`DroppedChoice`）；从折合金额点进来时滚到第几项也数上它：`AccountDetail.costIndex`）
- A12 ⑤ 补的（照 iPhone 3.9.17、3.9.19、3.9.20）：账号页「模型检测」的「检测模型」（`ManageOp.Fingerprint`，账号能检测时才有：`fp_can`）。电脑过 15 秒回 `pending` 以后记下请求的时间（`AppState.fingerprintAsks`），
  显示正在检测，直到账号的状态里来了更新的结论（最多 30 分钟，`FINGERPRINT_ASK_FOR`；请了 5 分钟电脑那边既没在检测、也没有新的结论，当这次没检测：`FINGERPRINT_START_IN`），隔 15、40、120、240、420 秒各查一次；
  刚检测过、别处正在检测照电脑上的 cca 说的那一句说（`fp_recent`、`fp_busy`；4.0.25 起还有只在管理员设备上检测、连不上 Team 的服务器的 `fp_admin`、`fp_offline`），别的没检测成前面加「这次没有检测：」；演示的照 `Demo.kt` 回话（和真的一样一台电脑一次只检测一个账号，后请的排队：一个 20 秒、隔 5 秒开始下一个，`DemoTweaks.apply`）
- 电脑「⋯」里的「模型检测的阈值」（照 iPhone 3.9.20；`ManageOp.FpThreshold`，宿主给了 `fp_threshold` 才有）：点开是这台手机看得到账号的那几种工具（`MachineMenu.thresholdTools`），
  再点开是能选的百分比（`HostFpThreshold.options`，默认的注明），选了请电脑改，cca 说的那一句照说（改好了、改回默认了、本来就是）；改了以后已有的结论照新的阈值说（电脑上的 cca 重判，
  演示的 `DemoTweaks.rejudge`）。iPhone 是子菜单里每种工具一个 Picker，这边和「Codex 自动审查的等效模型」一样在同一个菜单里换一层（`fpPage`）
- 电脑「⋯」里的「会话限制」（照 iPhone 4.0.22；`ManageOp.SessionLimit`，宿主给了 `session_limits` 才有）：点开是「Claude」「ChatGPT、Gemini」两组（`HostSessionLimits.groups`；4.1.18 及以前的 cca 只有一组，没有组名），每一项下面一行是现在的，
  再点开是能选的几档（`Item.options`，默认的注明，0 是不限），选了请电脑改（`cca session-limits 项 数`），cca 说的那一句照说（改好了、改回默认了、本来就是）；
  iPhone 是子菜单里每一项一个 Picker，这边同样在同一个菜单里换一层（`limitPage`）；演示的照 `DemoTweaks.limitsDoc` 给、照改
- 电脑「⋯」里的「并行评审」（照 iPhone，新加的，review.md；`ManageOp.Reviewer`，宿主给了 `reviewer`、有账号可选或者开着才有：`MachineMenu.offersReviewer`）：点开是一句说明、「关闭」、
  这台手机看得到的 ChatGPT 和 Gemini 账号（`MachineMenu.reviewerAccounts`，没登录的注明），现在请的看不到、不在列表中时照样写出来打着勾；选了请电脑换（`cca reviewer`），cca 说的那一句照说。
  宿主给了 `choices` 的（4.1.0 以后的 cca），账号下面另有「模型」「思考强度」「快速模式」三行（下面写着现在的），各再点开一层选（`ManageOp.ReviewerKnob`，默认的注明，现在用的不在里面时照样写出来：`ReviewerOptions`）。
  iPhone 是子菜单里的 Picker，这边同样换一层（`ui/ReviewMap.kt` 的 `ReviewerMenu`、`ReviewerPage`，截图 `machine-reviewer`、`machine-reviewer-model`；评审导图顶上的「更换」是同一个菜单，截图 `review-map-change`）；演示的照 `DemoTweaks.reviewerDoc` 给、照改。2026-12-19 在测试机上（那时只能换账号）：`box.sh test` 单元测试 218 个都过
  （`LaunchManageTest` 多了 `reviewerChanges`）、拖动调整先后两台都过，`e2e` android_kit 21 个过（跳过的一个是 `term_page`）
  2026-12-21 起（三种工具互相评审，宿主给了 `reviewers` 的）最上面一层是「Claude Code 的会话」「Codex 的会话」「Antigravity 的会话」各一行、写着现在请谁（关着的写「不评审」，和点进去那一项、Mac 一样；菜单停在哪一层是 `ui/ReviewMap.kt` 的 `ReviewerAt(tool, page)`，
  `tool` 是 null 时是这一层，截图 `machine-reviewer`）；点一行才是上面说的那一层：说明、「不评审」、另两种工具的账号（`HostReviewer.tools(reviewing)`）、模型这几样（截图 `machine-reviewer-claude`、`machine-reviewer-model`），
  `ManageOp.Reviewer`、`ReviewerKnob` 带着 `tool`（Claude Code 的不写 `t`）；旧的 cca（没有 `reviewers`）照旧只有一层。4.1.28 起选好了不等于打开：
  那一句说启动时打开了的会话才评审（`HostStatus.reviewPerSession`；旧版的 cca 照旧说新启动的会话才有）。2026-12-22 在测试机上 `test`（单元测试 229 个）、`e2e`（android_kit 23 个，`term_page` 照例跳过）都过了；4.1.28 的在 2026-12-28 发布以后跑的，也都过了（单元测试 243 个，android_kit 23 个）。
  4.1.32 以后的版本，做很久的一轮中途也评（review.md「一轮做到一半时」）：这边只改了字，和 iPhone 一样——菜单里那一句、新建会话那一页开关下面的一句、「并行评审怎么用」的第 3 条、按了「交给 …」以后说的那一句（它还在做就接着带去）；
  评审有意见的通知是会话的通知，App 不用改（push.md「评审有意见的通知」）。2026-12-28 `test` 过了（单元测试 249 个），改了字的几张截图看过；没动协议、接入、终端，没跑 `e2e`。
  「并行评审怎么用」第 6 条「要换一个账号来评审」（review.md「在会话里换账号」）也只改了字：2026-12-31 `test` 过了（单元测试 278 个），截图 `review-guide` 看过
- 代理中转（照 iPhone，新加的，relay.md）：「共享与同步」页这个 Team 里的每台电脑下面一节（`ui/RelaySection.kt` 的 `RelaySection`，`Sharing.kt` 的 `MachineInTeam` 放它，
  这个 Team 里头一台有它的电脑上面说一句是做什么的；数据是 `:kit` 的 `HostRelay`），样子、说法照 iPhone 的 `RelaySection`：路由器、内置代理各一块，用哪个中转（能管理的电脑是
  `ChoiceMenu` 的选单，换的时候转圈，别的操作灰着）、「测延迟」（结果记在 `AppState.relayTested`，`AppModel.relayDelays` 按「；」拆成几行，换了中转、改了优选 IP 去掉）、
  走 Cloudflare 的中转一行优选 IP，右边「⋯」（`DropdownMenu`：测速、自己填…、不用优选 IP；自己填是 `RelayIPsDialog`，有不像 IP 的不发、底下说一句、填的字留着）。
  名字和选单放不下一行时选单换到下一行（`SideOrBelow`：只组合一次，不像 `FirstThatFits` 那样几种都组合一遍）。请电脑做的是 `ManageOp.RelayUse`、`RelaySpeed`、`RelayIPs`、
  `RelayTest`（测速、测延迟等 90 秒），路由器那一份要重载的电脑回「已记下……」、那一块写上有修改还没写到路由器上（`waiting`），`relay_gone` 刷新；
  节点现在经别的 Team 的中转连时那一行（`relayAway`）和「优先用这个 Team 的中转」（`ManageOp.RelayPrefer`）也一样；演示的照 `DemoTweaks.relayDoc` 给、`Demo.kt` 的 `relay` 回话（和 iPhone 一样）。截图里还没有这一节
- 账号页「浏览器」一节（照 iPhone 4.1.0，browser.md；`AccountDetail.kt` 的 `BrowserSection`，账号的状态里有 `browser` 的账号：那台电脑让这台手机远程管理、
  账号能备份时才给）：一行是什么样的电脑（和 Team 定的不一样时右边「改用 Team 的…」）、一行上次备份，标题右边「更多」（`BrowserMenu`：在电脑上备份、恢复到哪一份——在同一个菜单里换一层——、立即同步、机型和系统、换回电脑自己原来的配置、自动更新内核的开关）；
  还没准备好时一行说差哪一步、去电脑上做。请电脑做的是 `ManageOp.BrowserBackup`、`BrowserRestore`、`BrowserConfig`、`BrowserPick`、`BrowserKernel`，恢复、换配置、指定机型照电脑上的 cca 问的那几句问（`ManageAskDialog`，「恢复」「更换」，不是红的），
  同意了带着同意再请一次；安装、启用、升级和续费，导出、导入手机上没有（ios.md「做不了、不做的」）。演示的照 `Demo.kt` 回话（工作室的 Mac mini 上的几个官方账号：「工作」和 Team 一致、「个人」不一样、「备用」还没启用；和真的 cca 说的一样）。
  「机型和系统…」是一整页（`BrowserPickScreen`，`ui/ManageViews.kt` ↔ iPhone 的 `BrowserPickSheet`）：机型、系统两行，点一行换到选那一样的一层，返回键先回两行那一层；能选的、换了机型系统怎么跟着变和 iPhone 一样（`HostMacs`）。
  自动同步（4.1.1 起，browser.md「自动同步」；`AccountBrowser.Sync`）：上次备份那一行下面一句、「更多」里的开关（`ManageOp.BrowserSync`）和「立即同步」（4.1.12 起，`BrowserSyncNow` 带着账号，电脑放上来 `browser_now_one` 时）；「所有账号的浏览器」（`ui/Browsers.kt` ↔ iPhone 的 `BrowsersView.swift`，`PageRoute.Browsers`）从「共享与同步」页那台电脑下面的那一行（`ui/Sharing.kt` 的 `MachineBrowsers`）、账号页的「更多」进：
  「全部备份」「全部同步」（`ManageOp.BrowserBackupAll`、不带账号的 `BrowserSyncNow`，等 90 秒；电脑放上来 `browser_now` 时，`Actions`，「全部同步」的图标是新画的 `Glyph.CloudSync`；4.1.1 的电脑是一个「全部备份并同步」）、自动同步的总开关、按工具一个账号一行（小字照 iPhone 的 `browsersNote`：Team 换了新的一版、还没换上的先说一句；行上的开关和「机型和系统…」，别的是同一个 `BrowserMenu`）
- Team 的身份牌（照 iPhone，browser.md「套餐」的「身份牌」）：「共享与同步」里 Team 的卡片顶上一排（`TeamIdentity`：牌子、名字、「Pro · 你创建的」、服务器；`TeamGroup.plan`，几台电脑都在时照管理员的那台的），下面一行 `Texts.teamBrowser`；
  各页电脑的标题行（`MachineTitle` 的 `tier`）、账号页名字下面是 `TeamTag`，总览按 Team 筛着时按钮前面是它的牌子（`FilterMenu` 的 `seal`）。颜色只在牌子上，那一排的底和字都是中性的。画法在 `ui/Marks.kt`（`TierStyle`、`TierSeal`），哪一档照 `AppState.teamTier`
- 会话共享（照 iPhone，新加的，remote.md「会话共享」、ios.md「会话共享」）：会话那一行长按的菜单（读屏是这一行的自定义操作）、终端的菜单里的「共享…」（`AppState.canOpenShare`：电脑说能共享、那台电脑让这台手机远程管理）打开 `ui/ShareViews.kt` 的 `ShareScreen`。
  数据是 `model/Share.kt` 的 `SharePage`：iPhone 的是会变的对象，这边不变、改的时候 copy，`key` 认是哪一次打开的（关了又开的，晚到的回话不写进新的那一页，结果在底下的提示里说）；请电脑做的四样经 `Backend.sharing`（`:kit` 的 `RemoteClient.sharing`），
  电脑要先问的用 `ShareAskDialog` 照原样问。别人共享来的是 `SharedRow`（会话列表最后一组「共享给你的」），打开链接走配对那一页（`Pair.kt`）；没配对过电脑、只有它们时只有「远程会话」那一页（`Root.kt` 的 `Home`，`AppState.sharedOnly`）。演示的照 `Demo.kt` 的 `DemoShares` 回话。
  别人共享来的会话写来的通知不弹（`Terminal.kt` 的 `noted`，`PushTest` 的 `sharedSessionsNeverNotify`），只看的会话动不了剪贴板（`TermView.clip`）。
  文件：`model/Share.kt` ↔ `Model/Share.swift`，`ui/ShareViews.kt` ↔ `Views/ShareViews.swift`，`ui/ShareTexts.kt` ↔ `ShareTexts.swift`（一字不差）
- 文件和 iPhone 的对照：`ui/LaunchSheet.kt` ↔ `Views/LaunchSheet.swift`，`ui/ManageViews.kt` ↔ `Views/ManageViews.swift`，`ui/LaunchTexts.kt` 是 `Texts.swift` 里远程启动、
  远程管理的那一半，`model/Launch.kt` ↔ `Model/AppModel.swift` 里同名的几样（`LaunchTarget`、`ManageAsk`、`AliasResetAsk`、`ReorderTarget`、`BrowserPickTarget`、`TerminalGrid`）和 `LaunchSheet` 的 `same` / `opening`
- 和 iPhone 不一样的：iPhone 长按是系统的菜单、左滑是列表自带的；这边长按松手时才弹菜单（按住拖是调整先后），左滑是 `SessionRow` 自己画的（露出的那一格 88dp 宽，点这一行收回去）；
  账号页上的会话和 iPhone 一样不滑。平板分栏里显示着的那一行的菜单见下面「平板、键盘快捷键」

### 终端
照 iPhone 的终端页（`Views/TerminalScreen.swift`、`Terminal/`）做：画面是 WebView 里的 xterm.js，输入、按键条、手势、缩放是原生的。
- `model/Terminal.kt`：`TerminalSession`（iPhone 的同名类：连接的状态 `TermUi`、会话的内容简介 `TermUi.topic`（宿主说的 `TOPIC` 为准，照 iPhone）、字节进出；头一次 `sized` 是接入，之后是改大小；`adopt`、`end`、`fill`、
  `nudge` / `asleep`、`reconnect`；`close` 以后再排版也不再接上：`dropped`），经 `TerminalLink` 接 `:kit` 的 `Attachment`（演示的、单元测试的换成假的：`DemoLink`、`FakeLink`）。
  `AppModel` 的 `attach`（同一个会话同一种接法用原来的；换一种接法、原来的断了时换掉）、`leaveTerminal`（返回就断开，和 iPhone 一样）、`closeTerminal`、
  `detach`（断开以后头一次查列表等一秒：`DETACH_SETTLE_MS`）、全屏（`setTerminalFullScreen`，只在看着终端时算）、`syncFill`；看着终端时不再 15 秒查一次列表
- 并行评审等着定的意见（2026-12-21，Codex、Antigravity 的会话，照 iPhone 的 `ReviewStrip`）：`ui/TerminalScreen.kt` 的 `ReviewStrip` 在终端上面（平板分栏里每一格也有：`ui/TerminalDeck.kt`），
  一行「评审有 n 条意见等着定交不交给 …」、头一条意见、「交给 …」「不交」（宽的一排、窄的两排；只看的只有那一行）；按了是 `TerminalSession.decideReview`（定的是显示着的那几条，一次一个），
  宿主回了说一句（`Texts.reviewDecided`）、`REVIEW_SAID_MS` 以后收起。它是自己写的 `Layout`（`StripRowsPolicy`，intrinsics 都写了）：分栏的 `PaneColumn` 要量 intrinsics，
  `SubcomposeLayout`、`BoxWithConstraints` 放在那里会崩
- `ui/TermView.kt`：一个 WebView，开 App 自己的页面 `assets/term/`（`index.html`、`term.js`；`xterm.js`、`xterm.css` 是网页端 `server/web` 的那一份，`tests/android_kit.rs` 的 `same_xterm` 查）。
  页面由 App 经 `shouldInterceptRequest` 给（`https://appassets.androidplatform.net/term/…`，只有这四个文件，别的 404；不用 androidx.webkit），内容安全策略不让连任何地方，
  点了链接也不在 WebView 里开。和页面经 WebMessagePort 一来一回，一条消息头一个字说是哪一种（说明在 TermView.kt 开头）。WebView 不拿焦点、不弹它自己的输入法：
  - 输入：`onCreateInputConnection` 接输入法（照 Termux：编辑框里只放正在拼的字，提交了整段发出去；正在拼的字浮在终端上面）；输入法提交的多行的字、粘贴的照括号粘贴（xterm.js 的 `paste`）
  - 什么时候接键盘：能打字的会话一打开就接、点了终端接，只看的只拿焦点。App 自己接键盘时（打开会话、平板分栏里换到一格、盖着的那一页拿掉以后：`TermView.takeKeyboard`、
    `TermInput.popsKeyboard`）只有手机整个屏幕显示时弹软键盘（iPhone 也这样）；平板、展开的折叠屏上（`isTablet`：分栏里软键盘连左边的会话列表一起盖住下半个屏幕，竖着拿、照手机排的整页终端也算）
    和分屏、自由窗口里（`isInMultiWindowMode`：软键盘和按键条要占掉窗口的一大半）没接实体键盘时只拿焦点，点了终端才弹；软键盘已经在别的终端上弹着的（分栏里换一格）照样接过来，
    盖上以前用户弹着的拿掉以后照样弹回来。iPad 一样（ios.md 的 `TerminalSurface`）
  - 实体键盘（`TermInput.kt`）：`:kit` 的 `KeyEncoder` 编，kit 没有的 F1～F12、Insert、Delete、PageUp、PageDown 照 SwiftTerm 的 `KittyKeyboardEncoder`（带修饰键的、
    kitty 键盘协议的写法都照它）。和 iPhone 一样：⇧⏎ 在传统的写法里是换行，Meta 加 . 是 Esc（Android 把带 Meta 的组合键留给系统，多半到不了 App：「平板、键盘快捷键」）；和 Ctrl（会话要消除歧义时还有 Alt）一起按的报不带 Shift 的字、Shift 另算
    （Ctrl+Shift+A 是 CSI 97;6u）；PageUp、PageDown 不带修饰键、程序没开 DECCKM 时翻这台手机上的回滚（备用屏上没有回滚，发给程序）。系统的输入框会做、终端要自己做的：
    右边的 Alt 在有 AltGr 的键盘布局里打字（德文键盘的 AltGr+Q 是 @；取不到字的、美式键盘的才算 Alt），死键（´ ^ ¨）记着、和下一个字合成（`DeadKeys`，合不成的先打出这个符号）
  - kitty 键盘协议：xterm.js 不认，`term.js` 照 SwiftTerm 记着标志（主屏、备用屏各一份、各一个栈，最多 16 层）、回答查询，App 照标志编键；
    DECSET 1007（备用屏上滚轮换方向键）照 SwiftTerm 默认开着
  - 手指（`TermGeometry.kt`：iPhone 的 `TerminalBox`）：照会话的大小排，宽了缩小到放得下，双指捏着放大（最大到原样）、双指拖着看；一个手指上下拖：会话开了鼠标上报时
    发滚轮（SGR 64 / 65，按手指下面那一格报位置；不算打字，会话不跟着手机改大小），备用屏没开鼠标上报时发方向键（DECCKM 开着时是 SS3），这两种跟着手指走（下面「拖动」）；
    手指按着的是屏幕上自己滚的一块（普通屏幕上的 /btw、评审的窗口……）时替手指发它认的键（下面「拖动」）；
    只看的、没接着的、别的是 xterm.js 自己的回滚，也跟着手指走（下面「拖动」；页面还没量好一格多大时一行一行地翻，松手照惯性再滑一段，每毫秒剩 0.996）；点一下：点在网址上（http、https，折过来的行接起来找）开浏览器，
    不然弹键盘；长按弹出下面那一小条
  - 拖动（`ui/TermRoll.kt`、`ui/ScrollVeil.kt`、`ui/LocalFill.kt`，A12 ⑥、⑦、⑧；iPhone 3.9.15、3.9.21、3.9.22 的「拖动」，ios.md「滚动」，一句对一句，自己的回滚照 Mac；成对修改在 `.claude/rules/scroll.md`）：会话里的程序自己翻页时，
    手指拖到哪由 `:kit` 的 `WheelPacer` 定什么时候发几格（滚轮一次最多 3 格、落后多了 8 格，方向键 6 / 12，几格一次写出去；程序照着翻过以后照手指速度和来回提前多要）。
    页面（`term.js`）每画好一帧把屏幕上的每一行拷一份、连同每一行的字交过来，`ScreenWatch` 认出整块挪了几行，那一帧里挪动的那几行拼进盖在上面的一层（`ScrollTape` 的拼法，
    拷的是 xterm.js 画好的行：字体、颜色一样；页面只留最近几帧，还没盖上时留着认过的上一帧），`ScrollFollow` 定这一层每一帧摆在哪（Choreographer，照屏幕的刷新率）。不挪的几行（顶上那一问、输入框）露着底下的终端；
    挪着时对齐到屏幕像素、交给合成器，停在整行上时照 xterm.js 摞的位置摆（行高是小数：量摞起来的），撤掉时看不出换过。手指按着、惯性带着时画面不自己往回退（在路上的几下
    不指望了时走过去的那一截留着：`ScrollFollow` 的 `reached`）。松手照惯性滑（每毫秒剩 0.998，终端原样大小时每秒不到 150 点的不滑），停在手指（惯性）停下的那一行，
    那头翻过了的退回来；滑着时按下停住，没拖就松开停在最近的一行。认出过的那一块记着，下一次一按下就盖上；没认出过的头一次认出来才盖上，那头翻过了手指（多要的、
    加速多翻的）手指从那儿算起（`WheelPacer.ahead`），不弹回手指那儿；整屏换了就不盖、照旧发；程序不翻了（关了鼠标上报、离开了备用屏）、终端换了大小就到此为止。
    xterm.js 自己的回滚（会话不收滚轮、方向键：Claude Code 平常的样子、Antigravity，只看的、没接着的也是）照 Mac 触控板滑本地的回滚那一路（remote.md「Mac 上用触控板滚动」）：
    一拖整屏盖上（页面交来的头一帧：画面先摆在它翻到的地方，再用弹簧赶上手指），画面照手指摆，拉过头照真的头尾（最新那一屏、最早那一屏）；盖着的那一条还缺哪一边由
    `ui/LocalFill.kt`（Mac 的 `LocalFill`）定，让页面翻到那一行画一帧（`j`）拷下来拼进去（交来时带着这一帧翻到第几行、能翻到哪，不带字）。页面过两三帧才交来（Mac 当场画）：
    一次只等一帧（最多 0.5 秒），往手指走的方向多要手指 0.1 秒走的几行（最多到画出来的那一帧还连着看得见的那几行），盖上以前不让页面翻；还没拼上的几行露出终端的底色，到了补上。
    滑过了头很快停下（每毫秒剩 0.97）再弹回那一头。到此为止时页面翻到停的那一行（`e`），画好那一帧再撤掉盖着的，看不出换过；停在最新那一屏的滚到最下面（`b`：
    这两三帧里又来了的输出也翻到，往后的输出接着跟着走）；往整行上靠时按下也到此为止（点的网址照停的那一行找）；打了字、粘贴的不翻（页面自己滚到最下面）。
    行号从开始那一刻屏幕最上面那一行算：页面在回滚里放一个记号（`registerMarker`：开始时屏幕最上面那一行在回滚里就放在它上，在最下面时放在回滚的最后一行；
    清屏、擦行、滚动区域里插行删行只动屏幕上的那几行，碰不到它），缓冲区满了挤掉最早的几行时它跟着挪，跟着挤掉的行没了（清了回滚）就到此为止（`X`）。
    屏幕上自己滚的一块（2026-12-31，和 iPhone、Mac 同一次；哪几种、怎么认、发什么在 ios.md「滚动」）：认它的是 `:kit` 的 `ScreenPanel`，要屏幕上的字，而屏幕在页面里。所以普通屏幕上一按下 App 先说「还没定」（`r 第几次 2`），
    页面交来的头一帧（按下时的样子）带着字，App 照它定（`TermRoll.decide`）：是这样一块就说 `i`，往后和程序自己翻页的一样；不是的照自己的回滚来（`j`），往后的不带字。定下来以前什么都不发、页面也不翻。
    停靠在右边的窗口：页面找那条从第 0 行起连着的竖线（`dock`，照格子数：汉字占两格），头一行的几个数里说在第几列、几行，每一行的字在它前面隔一个制表符；盖的那一层只盖它那几列（`g` 的 `c`）。
    会话是哪个工具照 `SessionInfo.tool`，发不了键的（只看的、没接着的）不认。键由 `ScreenPanel.bytes` 编（方向键算打字，会话照手机排）
    帧率和 iPhone 一样跟着主线程（`:kit` 的 `FramePacer`，ios.md「滚动」的「帧率跟着主线程」；每一次拖动的几个数 `FramePacer.Drag` 在 `TermRoll` 的 `Roll` 里，平板分栏里两格同时拖时各数各的）：
    降下来时隔几帧走一帧（`TermRoll.vsync` 照 `FramePacer.stride`，不低于每秒 58 帧：120、144、165 Hz 隔一帧，180 Hz 三帧走一帧，不到 116 Hz 的不降；一帧多长照 Choreographer 最近几次实际叫的间隔，不照屏幕报的刷新率：省电、系统限了帧率时 120 Hz 的屏只给 60 次），
    「显示拖动统计」「拖动帧率」在终端的菜单里（`model/DragPace.kt`，`AppModel` 的 `dragStats`、`dragRate`，设置里的键同名）
  - 长按（`TermView.pressBar`）：在按的地方弹出系统的浮动工具条（和输入框里长按一样；iPhone 是 SwiftTerm 长按弹的那一条）：「粘贴」（能打字、剪贴板里有字时：
    只看剪贴板的说明，点了才读内容）、「选择文字」；再按终端、盖上一整页、终端没了就收起来。粘贴也在右上角的菜单里，实体键盘是 Ctrl+Alt+V（iPad 的 ⌘V；Ctrl+V
    照常发给程序，Claude Code 拿它贴图片），Meta+/ 的快捷键列表里另有「终端」一组列着它
  - 回滚 5000 行（`term.js` 的 `scrollback`，和 iPhone 一样；Mac App 10000 行，4.0.2 以前照 SwiftTerm 的默认是 500）：4.0.2 起远程启动的会话（和电脑上 `cca remote inline on` 以后
    在终端里启动的）三种工具都不进全屏（remote.md「普通屏幕」），输出都留在回滚里，拖的是上面「拖动」里 xterm.js 自己的回滚。接入时的回放按写的时候会话多大一段一段来
    （`:kit` 的 `Frame.past`、`Attachment.onPast` → `TerminalSession` 的 `sink` 带着大小，没接上画面时照先后攒着 → `TermView` 先跟页面说 `P 列 行`：`term.js` 只改 xterm.js 的行列再画，
    改大小排进 xterm.js 的写队列（空的 write 的回调：它的 write 过一会儿才解析），这时来的 `s` 也排进去），最后一段是会话现在的大小，照现在的宽度重新折行；
    画面接上以前攒着的交完以后 `TermView` 再说一次现在的大小（iPhone 接上以后照 `hostSize` 排的那一下）
  - 同步输出（DEC 2026，remote.md「同步输出」；2026-12-09）：xterm.js 5.5 不认，一帧分几条到了页面就分几次画、画出半帧。`ui/SyncFrames.kt`（iPhone、Mac 的
    `SyncFrames.swift` 的这一份）攒齐一帧、拿掉两个标记再一条交给页面；开始了一直没结束的过 1 秒照原样交，回放换段（`P 列 行`）前先交
  - 大小：HELLO 说自己能缩放，宿主说会话多大（`SIZE` → `hostSize`）终端就排成那么大；报给会话的是这块地方照平常的字号放得下几列几行（等宽字，手机 12px、平板 14px）
  - 局域网直连（4.0.2 起，remote.md「局域网直连」）：`:kit` 的 `Lan.kt`（iPhone 的 `Lan.swift`）：说明里的地址、这台手机的网卡（`NetworkInterface`，只认 `wlan`、`eth`、`ap`、`swlan`、
    `rndis`、`lo`：Wi-Fi、有线、开热点、USB 共享，不认蜂窝、VPN）、同一个网段、直接连（一处地址 2.5 秒）；`RemoteClient.link` 先试它（列会话时记下的地址，还没列到的会话先只列那一台电脑：`learn`；
    没成的这台电脑一分钟里不再试），
    没成再经服务器。接着时终端的菜单里写着「局域网直连」或「经服务器中转」（不能点，`TermUi.direct`）。Android 17 起（targetSdk 37）连局域网里的地址要「附近的设备」那一组里的
    `ACCESS_LOCAL_NETWORK`，没同意的连接等满了才放弃：没同意时不先试（`RemoteClient.lanAllowed`、`lanWanted` 是 Android 才有的），有能直接连的会话时问一次
    （`LocalNetwork`，`MainActivity` 问；问过记在设置的 `localNetworkAsked`，不再问，用户可以在系统设置里打开）
  - 剪贴板（OSC 52）：只在 App 在前台、终端接着键盘（点了「收起键盘」就不算，iPhone 是终端不再是第一响应者）时写（最多 1 MiB、要是 UTF-8），不给读；不响铃
  - 光标：xterm.js 头一次拿到焦点（或者进出备用屏）以前不画光标，页面又从不拿焦点：`term.js` 一打开就算它可以画了
  - 不挤全角标点（`index.html` 的 `text-spacing-trim: space-all`）：Chrome 123 起默认把挨着的全角标点挤成半个字宽，xterm.js 一连量 32 个同样的字算字宽，量到的标点
    只有半个字宽，画的时候照它补的字距就多了，一行里有中文的冒号、逗号、句号就往右错开、撑出屏幕（2026-12-03 截图里看到的；网页端也是，`server/web/app.css` 一起改了，
    `tests/web_page.mjs` 在真的 Chrome 里量着）
  - WebView 不发统计（清单里的 `MetricsOptOut`）、不开安全浏览（不经 Google；页面只有 App 自己的四个文件）。转屏、接上键盘、深浅色变了 Activity 不重建（`configChanges`）：终端、连接照旧
  - 要 Android System WebView 80 以上（xterm.js 5.5 要的）：没有、太旧时终端那一块是一句说明（`Texts.webViewMissing` / `webViewOld`）。api26 的模拟器（AOSP 的系统镜像）
    系统里没有登记能用的 WebView（`dumpsys webviewupdate`：`Current WebView package is null`，带着的 58 版没登记），截的是那一句；真的 Android 8 手机的 WebView 经应用商店更新
- `ui/KeyBar.kt`：按键条，页面里终端下面的一排（iPhone 的 `Terminal/KeyBar.swift`，同样的键、同样的先后：左边 Esc、Ctrl（粘的），中间左右划得动的 ⇧Tab、换行、Tab、`/ @ ! ? ~ | -`，
  右边「快捷键」（⌘）和方向键：按下就算、按住 0.45 秒以后每 0.075 秒连发；点了有按键声、轻震一下）。什么时候有照 `TermInput.keyBar`（A16，iPhone 的 `PinnedKeys`，ios.md「按键」）：
  「一直显示按键条」开着时（终端菜单里打勾的一项，默认开着，记在这台手机上：`AppState.keysPinned`，设置里的键 `keysPinned`）能打字、没关掉的会话一直有（正在接、断着等重连时也在：
  不然每次重连终端都要改两次大小），键盘弹出来时在键盘上面；没弹软键盘、没接实体键盘时中间那一截最前面多一个回车（`KeyBarKeys.enter`：选好了、打好了不弹键盘也发得出去）。
  关着时和以前一样：软键盘出来或者接着实体键盘时才有（iPhone 的那一排贴在键盘上）
- `ui/TerminalScreen.kt`：终端页（iPhone 的 `TerminalScreen`）：标题前面是连接的状态点，下面写哪台电脑、哪个 Team、文件夹、会话的内容简介（太长时省略中间）；右上角收起键盘、结束会话
  （远程启动的、能操作时；先问一句）、菜单（快捷键、一直显示按键条、全屏显示、选择文字、粘贴、改成只看 / 可以操作（重新接入）、断开；「快捷键」和 iPhone 一样是子菜单（这边是同一个菜单里换一层，`MenuPage`：
  打开时总在最上面那一层，返回键先回到最上面那一层、再按一次才关掉，`box.sh` 的 `menu_check` 试），没有按键条那份最上面的标题）；断了、结束了时上面一句和「重新接入」（全屏时另有「关闭」）。读屏照 iPhone 的提示：「结束会话」说关掉电脑上的这个会话，菜单说里面有哪几项（`onClick` 的 label）。
  全屏显示时状态栏、导航栏收起来（从边上划一下暂时出来），两个小按钮（收起键盘、退出全屏）放在挖孔、刘海旁边空着的那一截里（有 32dp 以上时），没有时（分屏、自由窗口里状态栏收不起来时也是）放在终端上面细的一条里。
  返回：全屏时先退出全屏，再返回是离开终端（断开）。整页是盖在会话列表上面的一层（`Root.kt`）：点在没有控件的地方不漏到下面那一页，下面那几页读屏不念、
  键盘的焦点进不去（配对那一页盖着时也是）；只看的终端也拿焦点（不接键盘）
- 进出全屏的过渡动画（`ui/Motion.kt`，照 iPhone 的 `.animation(.snappy(duration: 0.25), value: full)`：`snappy` 是同样的弹簧，阻尼比 1 − 0.15、劲度 (2π / 0.25)²）：
  顶上那一栏滑上去、淡掉（`SlideAway`，退出时滑下来），终端那一块一下子换成最后的大小、从原来的地方挪过去（`glide`），两个小按钮淡入淡出（没有挖孔的屏幕上盖在终端上面空出来的细的那一条里，不占地方）。
  终端（WebView 里的 xterm.js）不跟着动画一帧一帧改大小、重排：进出一次只改一次大小、报给会话一次；
  让开的系统栏照它们在的时候算（`termInsets`：`systemBarsIgnoringVisibility`，全屏时只让开挖孔、键盘），状态栏、导航栏收起、出来的那一段动画终端不跟着变；
  系统不让收起的全屏时也照样让开：分屏、自由窗口里状态栏、导航栏一直在（不理收起的要求，`isInMultiWindowMode`），键盘出来时导航栏跟着出来
  （接着实体键盘时键盘不占地方，导航栏照样在：模拟器里就是这样）。
  系统设置里把动画关了（「移除动画」、动画时长 0）时一下子换过去
- 给会话起别名（A12，照 iPhone 3.9.5）：会话列表里长按一行的菜单、读屏的自定义操作里的「重命名…」（接得上、会话说改得了名的：`SessionInfo.canRename`；正在改的那个不给），
  对话框和 iPhone 的字一样（`Sessions.kt` 的 `SessionRenameDialog`：空着保存、「去掉别名」都是去掉）。`AppModel.rename` 在后台请宿主改（同一个会话一次一个：`renamingSessions`），
  改好了底下说一句、再查一次列表；起了别名的会话在列表、终端的标题、平板每一格的标题栏写别名，列表里后面灰着写程序和账号（`Texts.sessionName`、`sessionAside`）
- 贴图片（A12，照 iPhone 3.9.5；会话说它收图片的：`SessionInfo.canImage`）：粘贴（长按的那一小条、终端的菜单、Ctrl+Alt+V）时剪贴板里只有图片就贴图片、有字照旧贴字
  （`TermView.paste`；亮不亮「粘贴」只看剪贴板的说明）；也能从别的 App 拖一张图片进终端（分屏、平板上：`dispatchDragEvent`，放下时向系统要读它的权限，读完放开）。
  在后台线程读，最多读到比上限（10 MB）多一个字节，超了的不转、交给 `:kit` 说太大；PNG、JPEG、GIF、WebP 原样送，别的（HEIC 这类）解开再转成 PNG（`imageBytes`，
  iPhone 的 `clipboardImage` 一样），解不开的原样交出去、`:kit` 说只能贴那几种（iPhone 是不贴）；贴没贴上底下说（`AppModel.pasted`、`Texts.pasteFailure`）
- Ctrl+C（A12，照 iPhone 3.9.9，docs/dev/remote.md「Ctrl+C 退出」）：键送不到程序时（只看的终端、还没接上、断了、结束了：`TerminalSession.keysReach`）按 Ctrl+C
  关掉这个终端（`onCtrlC` → `closeTerminal`）：实体键盘、软键盘打的、按键条和「快捷键」菜单按的都算，kitty 键盘协议的写法也认（`KeyEncoder.isCtrlC`；只看的终端不收键，
  实体键盘的 Ctrl+C 另看 `TermInput.ctrlC`）；送得到的照常送给程序。按住 Ctrl+C 关掉了平板上的一格、焦点换到另一格时，后面连发的不算是在那一格按的
  （`TermView.onKeyDown` 记着在这一格按下、还没松开的键：`downKey`），不然那一格的程序会收到一串 Ctrl+C（Claude Code 按两下就退出）

和 iPhone 不一样的、往后放的：
- 「选择文字」（菜单里、长按的那一小条里）：手势都归 App，xterm.js 在 WebView 里选不了字，换成一页能选的屏幕上的字（折过来的行接回去）和「全部复制」；菜单里多了「粘贴」
  （iPhone 只在长按的那一条里：读屏时长按不方便）；按键条只在软键盘出来、接着实体键盘时有；正在拼的字浮在终端上面
- 切到后台再回来（iPhone 的 `wentBackground` / `becameActive`、`@SceneStorage("viewedTerminal")`）：离开不到 30 秒回来连接一直接着（不重新接）；待满 30 秒断开，
  回来照这块屏幕重新接上（下面「推送」）。被系统关掉（进程没了，「最近任务」里还在）以后再打开：`MainActivity.onSaveInstanceState` 记着的「配对 会话 只看」
  （`AppModel.viewedTerminalMark`：没在看终端、演示模式里是空的）在打开以后头一次到前台（`onResume`，点通知、小组件的 `onNewIntent` 在它以前到）交给
  `AppModel.restore`：和点了通知的 `reopen` 一样经 `bring` 等列表查到它再接（最多五轮），一个进程里只接一次。用户这期间自己打开了别的（点了通知、小组件、配对链接，
  接上了别的终端：`asked`、开着的终端）就不接、接的路上也停下，记着的晚到了也不换掉用户点的（iPhone 同一次改的）。换语言这些重建这一页时进程还在：终端一直接着，
  新的一页照宿主重放的画。和 iPhone 不一样的：从「最近任务」里划掉、强行停止的系统不留记着的（iPhone 划掉的也不留），但推送的前台服务开着时划掉的进程还在，
  开着的终端留在 App 里（30 秒后断开），再打开 App 还在那个终端
- 会话里的通知（`NOTIFY` 帧、会话里的程序自己写的 OSC 777 / 9）和在后台待久了断开再接上见下面「推送」
- 平板的分栏、键盘快捷键见下面「平板、键盘快捷键」

### 平板、键盘快捷键
A9：照 iPad（ios.md「App」的 `TerminalDeck.swift`、`CcaApp.swift` 的 `.commands`），成对修改见 `.claude/rules/android-terminal.md`。
- 宽的时候（`Design.kt` 的 `Configuration.isWide`：平板（最短的一边 600dp 以上）、现在的宽 720dp 以上；iPad 是 `horizontalSizeClass` 为 regular，分屏分窄了照手机的样子）：底下的五个标签换成左边一竖排
  （`Root.kt` 的 `TabRail`，Material 的 `NavigationRail`）。`MainActivity` 开的时候、转屏、改窗口大小时（`onConfigurationChanged`，不重建）告诉 `AppModel.setWide`
- 「远程会话」分两栏（`ui/TerminalDeck.kt` ↔ `Views/TerminalDeck.swift`）：`SessionsSplit` 左边是会话列表（整页宽的 32%，320～400dp；左上角的按钮收起来、再打开），右边 `TerminalDeck` 一格一个终端，`DeckLayout` 照 iPad 摆
  （一个整块，两个左右并排、竖着窄长时上下，三个左一右二、竖着时上二下一，四个二乘二；格子之间、四周 8dp）；顶上一栏右边选最多几格（一个、两个、四个，记在设置里 `deckCells`，默认两个）和「全屏显示」。
  每一格（`TerminalPane`）上面一行是状态点、名字、在哪台电脑，右边结束会话（能操作、说明里说结束得了时）和菜单（和整页的终端同一个 `TerminalMenu`）；正在用的那一格四周一圈强调色、标题栏亮一点，
  点它的标题栏或者里面就在它里面打字（只有它一出来就接键盘：`TermSurface` 的 `autofocus`，分屏里见「终端」；哪一格拿到焦点经 `TermView.onFocus` 告诉 `AppModel.focus`；换到只看的那一格时软键盘收起来）；
  按键条在几格下面，跟着正在用的那一格。盖着配对、新建会话、调整顺序那一整页时（`AppState.overlaid`）终端不收按键、输入法的字（实体键盘打的不进被盖住的会话），键盘收起来，
  拿掉以后原来接着键盘的那一格接回去（`TermView.covered`；手机上整页的终端也是）
- 接着的就是显示着的那几格（`AppState.terminals`，正在用的是 `terminal`；`AppModel` 的 `present`、`show`、`focus`、`cycleTerminals`、`detach` 照 iPad 的同名几个，`setDeckCells` 是 iPad 的 `fitDeck`）：
  点一个会话接入，没满接在后面，满了换掉正在用的那一格；显示着它的、同一种接法换过去，换一种接法原地换上；显示着的那一行写「已接入」，长按的菜单是「切换到它的终端」「改成只看 / 可以操作（重新接入）」「断开」；
  断开正在用的那一格换成剩下的头一格；格数改少了留下前面的和正在用的那一格；换到别的标签页都断开（iPad 一样），从别的页接入的（账号页上的会话、点了通知）回到「远程会话」放进右边。
  变宽时开着的终端放进分栏（换到「远程会话」）；变窄时在「远程会话」页的只留正在用的那一格、别的断开。分栏时没有「返回」离开终端；列表一直在旁边，看着终端也照样 15 秒查一次
- 全屏（顶上一栏的「全屏显示」、每一格的菜单、Ctrl+Alt+Enter）：会话列表、左边那一竖排、顶上一栏收起来，几格照样摆、铺满、四周是终端的黑底（平时也是，照 iPad：顶上一栏和状态栏照常是这一页的底色，下面几格之间、
  四周都是黑底，左右、下面让出的导航栏、挖孔、键盘那一截也是：这几边的窗口边距在黑底里面让，顶上一栏另外让左右的，2026-12-16；
  三键导航时常驻的任务栏是启动器画的，自己有不透明的底色，盖着下面那一截：模拟器里那一条照样是浅色，黑底到它的上沿为止）；右上角那一格（`DeckLayout.topTrailing`）的标题栏最右边是「退出全屏」，
  返回键也退出全屏；每一格叫会话照自己的大小排（`syncFill`）；状态栏、导航栏的图标是浅色的（黑底）
- 过渡动画（照 iPad 的 `.animation(.snappy(duration: 0.25), value: …)`：几格的编号、全屏变了时；`ui/Motion.kt`）：进出全屏、收起和打开会话列表、几格变了（多了、少了、对调、
  格数改了）时，会话列表、左边那一竖排（`Root.kt` 的 `TabRail`）滑出去、滑进来，顶上一栏滑上去、淡掉，几格连框带标题栏从原来的地方、原来的大小挪过去（`glide`），
  底色从页面的颜色变成终端的黑底；每一格的终端照最后的大小排一次（`PaneColumn`：从左上角摆，框还小的时候剪掉），不跟着框一帧一帧变。新放进来的一格淡入，
  拿掉的一格一下子没了（iPad 淡出）；键盘弹出、转屏、改窗口大小一下子换过去。让开的系统栏照它们在的时候算（「终端」的过渡动画），退出全屏时不跟着系统栏的动画变
- 接着键盘时的快捷键（`model/KeyCommand.kt` ↔ iPad 的 `.commands`，名字、什么时候灰着照它）：iPad 的 ⌘ 在这边是 Ctrl+Alt。Android 把带 Meta（Mac 键盘的 ⌘、PC 键盘的 Windows 键）的组合键
  留给系统，普通的 App 收不到（`PhoneWindowManager` 的「Reserve all the META modifier combos」，要系统才有的权限才放行；模拟器里按过，一个都没到）；Ctrl 加一个键在终端里另有用处
  （Ctrl+R 是 shell 往回搜），Ctrl+Alt 和 Android 上的终端 Termux 一样。Ctrl+Alt+, 设置…、Ctrl+Alt+R 刷新、Ctrl+Alt+Shift+] / Ctrl+Alt+Shift+[ 下一个 / 上一个远程会话（分栏里两格以上时）、
  Ctrl+Alt+Enter 全屏显示远程会话 / 退出全屏显示、Ctrl+Alt+1～5 五个标签页（在设置里时先回到底下那几页）、Ctrl+Alt+Shift+/ 新手教程（iPad「帮助」菜单的 ⇧⌘/）。
  `MainActivity.dispatchKeyEvent` 在终端以前先看，用得了的吞掉（按住的重复、松开的也吞），别的照旧给终端；系统列快捷键的那一页（Meta+/）里有这几项（`onProvideKeyboardShortcuts`）
- 两格对调（A12，照 iPad 3.9.6）：按住一格的标题栏拖到另一格上松手，两格换位置（`TerminalDeck.kt` 的 `DeckDrag`：按住不动一会儿才算拖、轻震一下；拖着时跟着手指一张写着会话名字的小卡片，
  手指下面那一格四周一圈强调色，`DeckLayout.at` 找是哪一格；iPad 是系统的拖放 `DeckDrop`）；每一格的菜单里也有「往前挪一格」「往后挪一格」（读屏、键盘也用得了）。
  `AppModel.swapTerminals`、`stepTerminal` 只换位置：不重新接，正在用的还是那一格
- 和 iPad 不一样的：快捷键是 Ctrl+Alt 加一个键（上面）；五个标签在左边一竖排（iPad 是顶上那一排、能放进侧栏）；全屏时状态栏、导航栏也收起来（和手机的全屏一样，从边上划一下暂时出来；iPad 不收是因为收了顶上让出的反而更高）；
  盖在上面的页（配对、新建会话、调整顺序，手机上还有整页的终端）开着时「设置…」用不了（iPad 的设置是再盖一层）；没有「外观」（Android 列的只有带键的，在设置里改）；
  iPad「帮助」菜单的三项只有新手教程带快捷键，更新说明、重新显示提示卡片在设置的「帮助」里（Android 没有菜单栏）；设置是推进导航的一页（手机上也是；iPad 是再盖一层），在设置里时分栏的几格照样接着，
  回来时重新画（宿主重放屏幕；捏合的大小、滚到的地方从头来）

### 推送
A8：iPhone 经 Apple 的推送服务和通知扩展收；这边不用推送服务（「定下来的」），App 在前台服务里自己连着每台配对的 Team 服务器收（直推，push.md「直推」），
解开、弹出来都在 App 自己的进程里。字、限流、去重、点了去哪儿、设置里的开关照 iPhone（iPhone 照 Mac App 的 `RemoteNotifier`），成对修改见 `.claude/rules/android-app.md`。
- `model/Notifier.kt`（iPhone 的 `Notifier.swift`）：两条路来的都弹成系统的通知——接着的会话推来的（`NOTIFY` 帧：`TerminalLink.onNote`；会话里的程序自己写的
  OSC 777 `notify;标题;正文` 和 OSC 9（数字开头的不算：那是进度一类的）：`term.js` 交给 App，`TermView` 的消息 `n`）和直推收到的（`pushed`；额度的通知只经这条路来）。
  字是 `:kit` 的 `NoteCard`（来自哪台电脑写在副标题的开头，App 自己写的）；一个终端 3 秒最多一条（`GAP`）；同一条（宿主给的编号）两条路都来了只弹先到的那一份（编号记 10 分钟）；
  App 在前台、正开着这个终端时也弹（和 iPhone 一样：手机放在一边等它做完时正要它响）
- `SystemNotes.kt`：系统的通知。两个渠道「做完了」「在等你」（重要性高：响、弹横幅），响 App 带着的两声（`res/raw/note_done.wav`、`note_ask.wav`：和 iPhone 的
  `ios/Sounds/done.caf`、`ask.caf` 同样的采样，`tests/android_kit.rs` 的 `same_sounds` 查；照标题挑，`NoteSound`）；前台服务常驻的那一条在「后台连接」（重要性低、不响、不上角标）。
  渠道的声音建好以后 App 改不了（用户能在系统设置里改）：渠道的编号（`DONE`、`ASK`）带着采样的指纹（`note_done_` 加上采样的 SHA-256 的前 8 个字，`same_sounds` 查、说该是什么），
  换了声音编号跟着换，系统才用新的；`channels` 删掉别的编号的渠道（换下来的旧渠道）。重新转那两声：`afconvert -f WAVE -d LEI16 ios/Sounds/done.caf …/note_done.wav`
  （它多写一块补齐用的 `FLLR`，无所谓：`same_sounds` 只比格式和采样）。系统的通知照宿主给的编号认（tag），同一条只留一个。
  点了打开 App（`MainActivity`，action `com.cca.remote.NOTE`）：会话里的接入那个会话（`AppModel.reopen`：还开着就回到它，不然查列表找到它再接，最多等 5 秒；只看的照样只看），
  额度的打开那个账号的那一页。`MainActivity` 对外开放，点击里带一个只有 App 知道的记号（`noteSecret`：头一次起来时随机生成、存在设置里），别的 App 冒充不了
- `model/Pusher.kt`（iPhone 的 `Pusher.swift`，登记的规矩一样）：在每台服务器上登记直推（`push_set` 的 `env: direct`，不带令牌；系统设置里通知被关掉了就拿掉登记）；
  「已关闭的会话也推送」关着时只推 App 里开着的终端（`sids`）；「额度、SafeGuard 通知」（`usage`）；记着每台服务器上登记的（设置里的 `push <url>`，键和样子同 iPhone 的 Memo），
  一样的不再发、一周再登记一次；旧的服务器（还不能直推的：`no_push`、`bad`、回了却没说 direct；不认 `sids` 的；推不了额度的）在设置里说，一天以后再问。
  登记了、有可推的就连着（`:kit` 的 `Listener`，一台服务器一条）：收到一条先拿唤醒锁（10 秒），解开、弹出来、回执（解不开的不弹、也回执：iPhone 的通知扩展一定要弹，弹推送里那句「远程会话里有新的通知」；弹过的也回执）；
  断了越等越久地重连（1、2、4……最多 300 秒，连上了从头算）；票据不对、服务器说没有直推的登记（`ticket`、`no_direct`）重新登记再连；服务器不认这台手机了（`denied`）等下次对登记再试。
  App 到前台、配对变了、开关改了、开着的终端变了时对一遍登记
- `PushService.kt`：前台服务（类型 `remoteMessaging`：Android 14 起前台服务要说是哪一类），有要连着的服务器才开，通知栏里常驻一条「正在接收通知」（正在连、连着哪几台）。
  它让进程在后台一直活着（前台服务的进程在 Doze 里也连得上网）；手机睡着时 `:kit` 的定时器不走，用闹钟（`setAndAllowWhileIdle`，隔服务器说的 PING 间隔，240 秒）叫醒手机：
  连着的说一声 PING，到点该重连的重连，醒着（唤醒锁）等回音最多 25 秒（`TICK_HOLD`）。Doze 里系统给这种闹钟限次（隔几分钟到十几分钟），服务器 900 秒没听到才断开，
  断了的下一次叫醒时重连、信箱里的接着发。网络换了、断了又回来（默认网络的回调）马上说一声 PING、等着重连的马上连。
  开机、App 更新以后（`PushReceiver`：`BOOT_COMPLETED`、`MY_PACKAGE_REPLACED`，这两个广播允许在后台开前台服务）上次连着的接着开；被用户「强行停止」以后系统不再叫醒它，下次打开 App 再开
- 终端在后台待了 30 秒就断开（`AppModel` 的 `PARK_AFTER_MS`、`TerminalSession.park`）：iPhone 上这时系统挂起 App、收走连接；这边前台服务让进程一直活着，不断开的话
  看不见的终端一直收着输出、费流量。断开以后这个会话还算开着（「已关闭的会话也推送」关着时也推它），通知经直推来；回到前台照这块屏幕重新接上（宿主重放）
- 问能不能发通知（Android 13 起要问）：有配对过的电脑、不是演示模式时问一次（配好以后、打开 App 时；iPhone 配好时问，还没定的话第一条通知要弹时再问）；不给也能用，只是不弹。设置里「通知」那一节（`ui/Settings.kt`，
  字在 `ui/PushTexts.kt`：iPhone `SettingsView.swift` 的 `pushState`、`pushFooter`）：「推送」（已开启、正在连接、尚未授权、已关闭、演示模式不可用）、两个开关、说明和 iPhone 一样；
  通知被关掉了多一行「在系统设置里打开通知」。总览最下面那一句照 iPhone 多了额度通知的那半句
- 和 iPhone 不一样的：说明里写的是 App 在后台连着服务器收（通知栏里常驻一条，前台服务一定要有）；「推送」那一行连服务器时说「正在连接」（iPhone 是等推送令牌的
  「正在打开」）；通知被关掉了有一行按钮直接打开系统设置里 cca 的通知（iPhone 说去「设置」的哪一处）；Android 才有的「允许在后台保持连接」（通知开着、连着服务器、
  省电优化管着 cca 时才有：点了系统问一句让 cca 不受省电优化限制）；iPhone 的通知按会话叠在一起（`threadIdentifier`），这边同一个 App 的几条由系统收成一组；App 自己解开（iPhone 是通知扩展，只拿得到通知密钥）；没有推送令牌，服务器多知道的是这台手机什么时候连着、
  从哪个 IP 连（push.md「直推」）
- 没验证的：只在 api37 的模拟器里跑过（e2e：后台、Doze、更新以后都收得到）。真机上各家手机厂商自己的后台管理（自启动、省电的名单）可能停掉前台服务，要用户在系统设置里允许；
  Android 8～13 前台服务的类型、通知的权限照版本分开处理了，没在那几版上跑过；Android 17 起连局域网里的地址要 `ACCESS_LOCAL_NETWORK`：4.0.2 起清单里有了，有能局域网直连的会话时问一次（「终端」）；Team 的服务器在局域网里、没问过（没有能直接连的会话）或者没同意时照旧连不上（没为它另外问）；
  维护者的两台 Team 服务器 2026-12-06 升到了级别 4（4.0.0），真机上还没经它们收过；还没升的服务器，设置里说「还不支持推送」

### 小组件
A10：照 iPhone 的「账号额度」（ios.md「小组件」）：主屏幕上一个工具（加的时候选，默认 Claude）的账号各一行，一眼看到每个账号在用、空闲、额度用完还是有问题，5 小时和本周用了多少。
用 Glance（Jetpack 的小组件库：照 Compose 的写法排，交给系统画成 RemoteViews）。成对修改见 `.claude/rules/android-app.md`。
- 数据（`model/Glance.kt` ↔ `ios/Glance/GlanceSnapshot.swift`、`GlanceSample.swift` 和 `App/Model/Glance+App.swift`）：小组件不联网、拿不到配对的密钥，只画 App 写好的那一份 `GlanceSnapshot`。
  `AppModel.updateGlance` 的规矩和 iPhone 一样：每次取到各台电脑放上来的账号状态就照总览的口径算一份（记号照 `AccountMood`，那句话是 `Texts.mood`，几条用量是 `MiniUsage.rows`；只要官方账号，
  几台电脑上的同一个账号只留一份，和总览留的是同一份：`Pages.overview`），和上次写的一样、上次写的不到 5 分钟时不写，一台电脑都没问到时不写（留着上次的和它的时间），没有配对的电脑了就删掉，演示模式不碰。
  额度用完的另带恢复以后的样子（`later`），到时候小组件自己换
- 存在哪：`noBackupFilesDir/glance.bin`，用封配对密钥的那一把钥匙（密钥库的 `cca.remote.store`，不要求解着锁）封着，附带的数据是 `glance`；开不了的、别的版本写的当没有（小组件照没配对过画）。
  里面只有要显示的字和数，和 iPhone 的一样（iPhone 存在和通知扩展共用的钥匙串分组里）
- 重画（`widget/GlanceFeed.kt`，`CcaApp.glance`）：进程里一份，App 写了新的就让所有小组件整个重来（`updateAll`）；另外在时间线上的下一个时候（`GlanceTimeline.next`，照 iPhone 的时间线：
  「几分钟前更新」该换字、用量到了重置时间、额度用完的到了恢复的时候；几个小组件可能各看一个工具，算所有工具的，一天以后每天一次）定一个闹钟（`Ticks`：RTC，不叫醒手机，手机醒着时才到；
  不要精确闹钟的权限：系统给不精确的闹钟最多晚等待的四分之三，近的照它，远的给 10 分钟的窗口，所以换字最多晚 10 分钟）；没有小组件时不定。
  App 关着时没有新的用量，小组件上的是 App 上次取到的（写着几分钟前更新）：和 iPhone 一样，后台定期取没做，要维护者定
- 画法（`widget/GlanceViews.kt` ↔ `GlanceViews.swift`）：照桌面给的大小排（`SizeMode.Exact`）。窄的（宽不到 250dp，像 2×2）头上是工具的叫法和「N 个」，一个账号两行（头像、名字、记号；那句话或者两个百分比），
  底下是几分钟前更新，整块点了打开总览（和 iPhone 的小号一样）；宽的一个账号一行（右边是那句话或者两个百分比，够宽时带小条），高的（280dp 以上）一个账号两行、右边两条用量。
  最多 6 个账号（和 iPhone 大的一样），放不下的写「另有 N 个账号」，没配对过、这个工具没有账号的各有一句。系统的字号调大以后字最多跟到 1.5 倍（高的 1.8 倍）；先让右边的——用量不画小条，那句话写短的（「额度用完」）、再不行折成两行——名字写全，
  高度不够就少放账号（`Look` 先把每一行多高量好：量的和画的要是同一种排法）；系统的字号在 App 的进程在时改了，马上重画（`CcaApp.onConfigurationChanged`）。颜色、记号、说法照总览的卡片。深浅色：Android 12 起两套颜色都交给桌面，照桌面的换；
  更早的 Glance 画的时候照当时的定下，App 的进程在时换了深浅色马上重画（`CcaApp.onConfigurationChanged`），不在时等下一次重画（时间线上的下一个时候、App 取到新的）。
  Glance 的字只能给 sp、没有最小宽度、说不了谁先缩：右边那一块多宽、名字放不放得下先用 `Paint` 量（`Look`）；图标是 `Glyphs.kt` 画成的白色位图，着色是 SRC_ATOP，所以半透明的颜色先和底色混好；
  Android 12 起底和圆角照系统的（`system_app_widget_background_radius`），更早的是 App 自己的圆角。尺寸（头像、字号、空白）每种行一组常量，排和量都照它们；
  定宽的字（右边那句话、百分比）放进宽、高（这一行字的高）都定好、靠右上下居中的 `Box`：Android 12 以前 Glance 给只定了宽的外面套一层量尺寸的
  （`complex_fixed_wrap`：一个空的 `TextView` 照系统默认的字号撑着），里面的贴着上边，和同一行别的字对不齐。
  Glance 一个小组件最多 500 个视图（`glance_view_id_*`），Android 12 以前定了尺寸的一个占三个，带底图的、能点的另包一层：空白用 padding 不用 `Spacer`，
  圆点、头像的底、小条是着色的 `Image` 不是底图；最满的（6 个高的账号）Android 12 以前约 300 个，12 起约 190 个
- 点它：账号那一行打开 App 里这个账号的那一页（`cca-remote://account?p=配对&a=账号`），别的地方打开总览、换到这个工具（`cca-remote://overview?t=工具`）：`GlanceLink`，和 iPhone 的链接一样，
  `AppModel.open` 认（`openAccount`、`openOverview`），配对的链接照旧
- 加小组件（`widget/AccountsWidget.kt`、`res/xml/accounts_widget.xml`）：桌面的小组件列表里 cca 的「账号额度」，默认 4×2，最小 2×2，横竖都能拉；不靠系统定时更新（`updatePeriodMillis` 是 0）。
  看哪个工具在 `widget/WidgetSetup.kt` 里选（iPhone 的「工具」那一项设置）：Android 12 起可以先不选（默认 Claude），长按小组件再改；更早的加的时候先问。记在 Glance 给每个小组件存的那一份里（`AccountsWidget.TOOL`）。
  加小组件时的预览：Android 15 起是 App 交的画好的（`GlanceSample`，每一版交一次，系统限了次数时下次启动再交），更早的只有名字、说明和图标
- 和 iPhone 不一样的：没有锁屏上的那一种（iPhone 锁屏上的长条），只放主屏幕；大小不是固定的几种，照桌面给的排，放几个账号照放得下的算，最多 6 个（iPhone 的小、中、大是 2、4、6 个）；
  Android 12 以前换了深浅色，App 不在跑时要等下一次重画才换（上面「画法」）
- 没验证的：真机的桌面（各家给的大小、圆角、深浅色不一样）、Android 12 以前真的桌面上的样子（api26 只截了照尺寸画的那一页）、Android 15 以前加小组件时的样子；到点换字只在单元测试里测了

### 新手引导
A11：照 iPhone 的 `Views/Guide.swift`、`Model/WhatsNew.swift`（iPhone 照 Mac App 的 `Guide.swift`、CcaKit 的 `WhatsNew`）：新手教程、「更新了什么」、各页顶上的提示卡片、设置里的「帮助」。
- 新手教程（`ui/Guide.kt` 的 `TutorialCard`）：iPhone 的五张（配对、总览、用量统计和折合金额、远程会话、通知和设置），字照抄，只改了说 iPad 的两处（「底下五页（平板上在左边）」「平板上右边能同时显示几个终端」）；
  上面的小图（`CardArtView`）用 App 里真的部件画，要点前面的小图标照 iPhone 用的 SF Symbols 画（`Glyphs.kt`），总览那张是演示模式里的三个账号（在用、额度用完、未登录或登录失效：`GuideArt.officePicks`）。左右划、点按钮、点下面的点翻（`CardSheet`：`HorizontalPager`；
  `PageDots` 超过 12 页写「3 / 37」）；「跳过」「开始使用」、返回、平板上点卡片外面都算看过（`Guide.finishTutorial`）；字放大了放不下时最后一张不要「上一步」
- 「更新了什么」（`model/WhatsNew.kt`）：照 Mac 按版本号认先后（iPhone 照编号 `n`：它的版本号一直是 1.0；这边的 `versionName` 是 cca 的 `VERSION`，下面「版本号」）。一条的 `version` 写 cca 的 `ANDROID_APP`：
  发布时 App 改过、`ANDROID_APP` 改成了这一版，就在最前面加一条（维护者 2026-12-04 定的）；卡片上那行小字是「4.0.0 更新了什么」（Mac 的写法，iPhone 写日期）。`tests/android_kit.rs` 的 `released`
  查最前面那一条就是 `ANDROID_APP`，没加的话回归不过、发不了。打开时给哪几条（`WhatsNew.onLaunch`，和 Mac 的一个规矩，`GuideTest` 用 Mac 的那张表）：比上次看到的新就记下现在这一版；
  教程还没看过的不给（教程里都讲了）；上次看到哪一版不知道时只给这一版的；看过的给比它新、不比现在新的几条。第一条「Android 版的第一版」是 4.0.0：第一次正式发 Android 版的那一版（开发时先写着当时的 `ANDROID_APP` 3.9.4，发布时改的）。
  测试版的安装包（versionName 是 3.9.7-beta.1，`ANDROID_APP` 写 3.9.7）装上时这一条比自己新，不给、更新说明里也没有，正式版装上才有
- 没有 iPhone 那条「有引导以前就配对过的算看过教程」：Android 版一开始就有引导
- 什么时候自己弹（`AppState.guideReady`；`ui/Root.kt` 等一会儿再 `Guide.startIfNeeded`）：有配对、在底下那几页（不在设置、开源许可）、没在配对、没开新建会话、调整顺序、电脑上的 cca 问的那几句、没在看终端（点了通知进来的先看会话），
  再等 0.7 秒（让刚关的那一页收起来）；打开 App 以后（进出演示也算一次）只看一次。调试版的 TestDriver 带参数打开的不自己弹（`Guide.automatic`）。从设置里打开的盖在设置上面
- 样子：手机上盖住整个屏幕、从下面滑上来（`GuideOverlay`）；平板上（`isTablet`）是中间一张卡片（最大 540 × 720dp，离边上至少 24dp），外面一层半透明的、点了收起（iPad 弹出的那种）。
  弹着时和配对、新建会话那几页一样盖在上面（`AppState.guideOpen` 算进 `overlaid`）：下面那几页读屏不念、摸不到，终端不收按键，「设置…」「新手教程」的快捷键用不了；返回键收起（弹出来时才登记返回键：后登记的先收到，排在底下那几页、平板全屏的终端前面）
- 提示卡片（`ui/Guide.kt` 的 `TipCard`、`tipItem`）：总览（卡片、紧凑两种样子各一句）、账号页（`AccountDetail.tip`：那台电脑让这台手机远程管理时说能请电脑做的那几样）、用量统计、折合金额、
  会话与评审（两半各一张：`cost-sessions`、`review-map`）顶上的「这一页怎么看」，字照 iPhone；点「知道了」淡出、收起，下面的跟着挪上来（iPhone 的 `withAnimation`），以后不再出现；那一项一直在列表里（关掉了是空的），后面的是第几项不跟着变（`AccountDetail.costIndex`）；编号（`model/Guide.kt` 的 `Tip`）和 iPhone、Mac 的一样
- 记在设置里：`guide.tutorialDone`、`guide.dismissedTips`、`guide.whatsNewSeen`（和 iPhone、Mac 同名）；演示模式只记在内存里，每次进演示都像刚装好（会弹教程），退出演示照真的那一份
- 设置里的「帮助」：新手教程、更新说明（全部的，新的在前）、重新显示提示卡片（底下说一句「各页的提示卡片已重新显示」）
- iPhone 和引导一起补的另外几样，这边前几个阶段就照着做了：演示模式时各页的标题下面写着「演示模式」（`Design.kt` 的页头；终端页的写在第二行最前面），浮出的提示
  （`ToastHost`，有几行画几行；停多久和 iPhone 一样照字数，`Toast.stayMs`；同时让读屏播报），账号页「每周用量」右边留出「折合金额」的刻度宽（`LocalWeeklyGutter`）。用量统计、折合金额最下面那句说明 iPhone 挪进了卡片，这边本来就没搬那两句

### 版本号
`versionName` 就是 `cca` 的 `VERSION`（App 的编译脚本读仓库根 `cca` 里的那一行）。`versionCode` 照它算：主 × 10⁸ + 次 × 10⁶ + 修订 × 10⁴ + 测试版的号（正式版是 999）× 10 + 私有版的编号，
先后和 `ver_gt` 一样（测试版排在同一版的正式版前面，私有版 X.Y.Z.1 排在 X.Y.Z 后面）。次、修订号到 99，测试版的号到 998，私有版的编号到 9：超出了编译就报错（到时候换算法，只能往大里换：Android 不让 versionCode 往回走）。
每次发布的安装包都带着那一版的号（App 没改也一样）；提示有没有新版本看的是 `ANDROID_APP`（「新版本的提示」）。

### 存的东西、权限
- 不备份、换机不迁移：`allowBackup="false"`；Android 12 起这一句只关了云备份，换机时设备之间的迁移另由 `data_extraction_rules.xml` 一个不留。配对的密钥在 Android 的密钥库里，本来也带不到别的机器上
- 不走明文的 HTTP（`usesCleartextTraffic="false"`）
- 配对表（`peers.json`）、封好的密钥（`secrets.json`：这台手机在每台服务器上的身份、每个配对的密钥，各自 AES-256-GCM 封过，附带的数据是这一项的键，对调、改过的开不了）在 App 的 `noBackupFilesDir/remote/`，
  写的时候先写临时文件、落盘再换名。封的钥匙在 Android 的密钥库里（`cca.remote.store`）：取不出来，不要求屏幕解着锁（锁着屏时直推收到的通知要拿配对的密钥解开），卸载时系统一起删。开不了的当没有：身份重新生成、那台电脑说缺少配对的密钥
- 设置（深浅色、手机的名称、会话的先后、推送的开关和每台服务器上登记的、点通知用的记号 `noteSecret`、交过加小组件时的预览的那一版、问过本地网络的权限没有 `localNetworkAsked`、「并行评审怎么用」点开着没有 `reviewGuide`）在 SharedPreferences 的 `cca` 里
- 小组件的那一份在 `noBackupFilesDir/glance.bin`（同一把钥匙封着，「小组件」）；Glance 给每个小组件存的（看哪个工具）在 `files/datastore/`，它排重画用的 WorkManager 的数据库在 `noBackupFilesDir`：
  都在上面不备份、不迁移的规则里
- 要的权限、对外开放的界面写在 `tests/android_kit.rs` 的 `PERMISSIONS`、`EXPORTED`，说清楚为什么（装的时候、系统设置里用户看得到）：联网；相机（扫码，只在配对那一页、要扫的时候才问，拒绝两次以后系统不再弹，App 让去系统设置里开；没有相机、不给都能「粘贴」）；
  直推的那几样（「推送」）：发通知（Android 13 起要问）、前台服务和它的类型 remoteMessaging、开机以后接着连、唤醒锁、问一句不受省电优化限制（点了才问）、网络的状态（网络换了马上看一眼；CameraX 也带它），
  局域网直连的本地网络（Android 17 起，有能直接连的会话时问一次，「终端」）；除了发通知、本地网络都是普通权限，装的时候不问。依赖的清单带进来的写在 `LIBRARY_PERMISSIONS`：AndroidX core 给 App 自己定的签名级权限；签好的安装包要的正好是这两张表里的（`box.sh` 的 `APK_PERMISSIONS`，`release` 核对）。
  对外开放的是 `MainActivity`，也接配对、共享会话的链接（`cca-remote://pair?…`、`cca-remote://share?…`，`singleTask`）：先问一句再配、再打开（和 iPhone 一样），转屏、换深色重建时不再处理同一个链接；
  还有加小组件时选工具的 `WidgetSetup`（桌面是别的 App，要打得开它；带的小组件编号不是这个 App 的就直接关掉）。小组件的接收器不对外开放（系统的小组件服务照样发得进来）。
  依赖带进来的对外开放的（WorkManager 的 `SystemJobService`、`DiagnosticsReceiver`，Glance 的 `GlanceRemoteViewsService`，profileinstaller 的接收器）都要只有系统才有的权限，别的 App 用不了

### 图标
自适应图标（Android 8.0 起都是）：底是白、往下一点点灰（`ic_launcher_background.xml`，和 `macos/tools/make-icon` 画的一样）；前景是照 `server/web/logo.svg` 原样抄的字形，缩到 0.42 放在中间
（看得见的那块里字形的宽占一半多，和 iPhone、网页端的图标一样）；Android 13 起的主题图标用同一个字形的单色那一份。`tests/android_kit.rs` 的 `same_logo` 查它们和 logo.svg 一样。

## 测试
- 这台 Mac，回归每次都跑：`cd cli && cargo test --profile kit -p cca-tests --test suite -- android_kit`。只读文件，不用 Java、不连测试机：版本钉死、依赖的校验和、没有钥匙和真实的地址、App 的清单、图标、终端用的 xterm.js 和网页端的是同一份、
  发布用的（`released`：R8 开着、不改名字，证书的摘要和这里写的一样，`ANDROID_APP` 是不比 `VERSION` 新的正式版、「更新了什么」最前面那一条就是它，下载的固定链接各处一样），
  `kit::phone` 里共用的用例 `tests/ios_kit.rs`、`tests/android_kit.rs` 都登记了（`shared_cases`）；终端那一页在真的浏览器里（`term_page`：无界面的 Chrome，
  `tests/android_term.mjs` 照 `TermView` 的消息一下子交过去，回放的几段照各自的大小解析、之后说的大小排在它们后面；再照 `TermRoll` 拖动时的几种消息来：还没定的、定了是屏幕上自己滚的一块、是自己的回滚的各交来什么，
  停靠着的窗口的竖线和两边的字，只盖几列的那一层和底下的对齐；没有 Node 22 以上、没有 Chrome 时跳过，测试机上也是跳过的）
- 测试机：`bash android/box.sh test`，编、单元测试（JUnit：`:kit` 的，其中 `PairCancelTest` 对着本机的假服务器（HTTPS，证书是 keytool 现做的）在等电脑回话时中断配对：不存配对、发 `pair_close`；
  App 的 `StoreTest` 换一把普通的 AES 钥匙测封、开、对调、改过、换了钥匙，`TextsTest` 界面上的字，`QrTest` 照相机交来的样子拼一帧认二维码、自己画的那一张（共享的链接）扫得回来，
  `ShareTest` 会话共享（那一页的规矩：最多挑 8 台、设备没要到、晚到的回话不改掉后来的；几句说法；演示的电脑当成真的走一遍：共享给一台、让它操作先问、给外面的链接先问、停止，打开别人的链接先问、只能看、不登记推送、不再显示，没配对过电脑只有共享来的会话时有哪几页），
  `AccountPagesTest` 账号的几页的口径和说法（拿演示的两台电脑：账号的先后、用量统计不列第三方 API、折合金额页只列有记录的第三方 API 账号（在官方账号后面、算进合计）、那一句建议、没有会话时那一句、合计是分开列的几行加起来（算上不在列表里的账号，无法识别账号列着、不算；所有设备、只看一台的都是）、不在列表里的账号去重（并成一项的电脑、两台电脑都放了同一个账号）和图的纵轴、合计下面的说明、一台电脑经几个 Team 配对时那几样只算一份、Team 不再分配时滚到折合金额是第几项、滚到模型检测和实际模型是第几项、请了检测模型以后什么时候不再说正在检测、演示的模型检测、总览里上次模型检测的结论（`overviewShowsTheLastModelCheck`：一个系列一句、读屏的整句最后是它、没比出来的不放、登录有问题时不放、提示卡片多的那一句）、几台电脑上的同一个账号总览只列一次（`overviewListsEachAccountOnce`：留哪一份（别的都一样时留能请电脑检测模型的）、没有 `aid` 的照列、别的电脑下面那一句）、别的设备查到、经 Team 同步来的额度（`usageFromAnotherDevice`：几句说法、没登录的账号还没有额度时那一句；`statsPreferTheLoggedInCopy`：用量统计先留登录着的那一份）、
  会话用量展开的几行、按时间 / 按金额排、评审导图（列哪几个会话、几台电脑放在一起的先后、账号和会话的说法、什么时候有入口、顶上列哪几台电脑）、各台电脑上传的那一行、共享与同步按 Team 分、总览一行几张卡片、工位显示器里滚动的代码每一帧都走），`CostChartTest` 图的纵轴、横轴、表头的日期（和 Mac App 的 `CostTests` 同几项），`CemeteryTest` Claude 墓碑那张夜景的排法（和 Mac App 的 `CemeteryTests` 同几条，星星、草用的骰子和 iPhone 掷出一样的数，会动的几处踩着同一个点），`SafeguardTest` 触发 SafeGuard 的次数和提醒（过了今天、这一周、这个月的当成 0 次，正建议停着的不标「建议先用」，几句说法和 Mac App 的 `SafeguardTests` 一样，提醒的开关），`ActualModelsTest` 实际模型（几句说法和 iPhone、Mac App 一字不差，哪几天的写法，那一节什么时候出现，演示数据读得出来），
  `LaunchManageTest` 远程启动、远程管理（开场白：换行、制表符换成空格，按码位数；新会话照多大起：上次打字时的、照屏幕估的、超出范围的收回来；新建会话那一页的几句话、列哪几个模板和账号、挑账号时每个账号下面那一句、起会话时打开并行评审（`launchWithReview`：什么时候有这个开关、那一句、带没带给电脑、没选好时说什么，风控问过再起也带着）、选项目（`launchInAChosenProject`、`projectsThatCannotBeRead`、`aProjectThatIsGone`、`projectTexts`：先问那台电脑有哪些、最近用过的在前、带没带给电脑，没读到时说什么、能再读，选的没有了重新读一遍、去掉它，风控问过再起也带着）；
  `ScheduleTest` 定时任务（一台电脑一组、经几个 Team 配对的合成一组，时间的写法，加和改只发不一样的，几句说法和 iPhone 一字不差，演示的电脑当成真的走一遍：加、改、开关、删、现在就跑、看全文、合并、不要了先问）；
  续接以前的会话（`resumingAPastSession`、`resumingNeedsAnotherAccountOrFails`、`resumingWithADroppedAccount`、`riskBeforeResuming`、`resumeTexts`：能不能续接、用原来的账号、换一个、带并行评审，Team 不再分配、还没定的账号不列也不让用，没续接成的说法和哪几个顺手刷新，起来了打开它的终端）；
  电脑的「⋯」里放哪几项、用量那一节的按钮跟着正在做的那一样转圈；提示的说法；AppModel 里照新会话的大小带着开场白请电脑起、起来了打开它的终端，没起成时那一页开着写在那一页上、关了弹出来，
  重置额度先问，一起恢复默认别名问两次，调整顺序记下，Team 不再分配的账号保留、删除（先问，不同意不删）、移出账号列表、定过了再请，检测模型（请了以后说正在检测、别处正在检测、刚检测过、第三方 API 账号不能检测），备份、恢复浏览器资料（备份好了说多大、新的一份排在最前，恢复照电脑问的那几句先问、不是红的，还没打开过的、没有那一份的），换浏览器的配置（改用 Team 的、换回自己的都先问，没有能换的），给它指定机型和系统（`browserPicksAMac`：先问换成什么样的、哪几台跟着换，装不上的），开关自动更新内核（`browserKernelFollowsOrStays`），开关自动同步、一键备份和全部同步（`browsersSyncAndBackUpTogether`：一个账号的、一起的，等回话时显示要改成的样子，存不了云端的，关着自动同步的不动，立即同步一个账号的）、「所有账号的浏览器」那一页（`browsersPage`：列哪些、说几个关着、推进哪一栏、只能看的电脑没有）、「账号风控」那一页看哪一样（`riskPageModes`：默认风险检测，切换了记着，电脑只放上来一样时就是它；总览里去那一页的那一行说什么），Claude 墓碑里标套餐、来源、选属于哪个 Team（`cemeteryGroupsAndMarks`：排着队一个一个请，标好以前先照选的显示，两种分法的几组跟着变），代理中转（`relayTexts` 那几句；`relayChangesAndTests`：演示的电脑上换成网络直连、测延迟的两行、路由器那一份改优选 IP、改成优先用这个 Team 的只记下、Team 不再有的中转），在后台结束会话），
  `AppModelTest` 取消配对时那条线程被中断、拖完的先后（对上刷新过的列表、记进设置、演示的不记）、接入（同一种接法用原来的、换一种接法换掉、返回就断开，取消配对时断开那台电脑的终端）、给会话起别名（清理过的、做完了那一句、再查的列表里是新的别名、去掉别名、只看的不请）、终端交给 AppModel 的两样（贴图片的结果：贴上了不说、没贴上说为什么；键送不到时的 Ctrl+C 关掉它）、会话用量的排法、「会话与评审」上次看的是哪一半记进设置、「一直显示按键条」默认开着、关了记进设置、
  新版本的提示（配对的电脑说了更新的就提示，「以后再说」记进设置、重开还记得，更新的再提示，和自己一样的不提示，演示的不提示也不记）、
  底下几页的路径（推进去、返回、回到最上面，各页各记各的，同一页不推两份）、
  被系统关掉以后接回（记的是什么、没在看终端和演示模式里是空的，只接一次、照原来的接法，记的不全不接；等列表时用户点了小组件、通知、列表里的会话，照用户点的、
  记着的晚到了也不换，先点了通知再到前台的不接）；
  `AppVersionTest`（版本的先后：和 `ver_key`、Swift 的 `AppVersion` 同一组例子，认不出的；配对的几台电脑说的里挑哪一版：只认比自己新的正式公开版）；
  小组件的 `GlanceTest`（照总览的口径算、额度用完的带着恢复以后的样子，JSON 来回、别的版本和坏了的当没有，封着存、换了钥匙和改过的开不了、删掉，「几分钟前更新」换字的地方正好是时间线、
  额度恢复和用量重置的时候也重画，链接；AppModel 写了什么、一样的 5 分钟内不再写、取消配对时重写和删掉，演示模式和一台都没问到时不写，点了小组件打开哪一页）；
  终端的：`TerminalSessionTest`（头一次排好版才接入、之后是改大小，输出等终端排好再给，断了又接上时先复位终端、旧连接说的不算，断开了的不再接，只看的什么都不发，
  结束会话、全屏，内容简介（宿主说的为准）、列表上新的说明，回到前台重新接的几秒不说断了，贴图片：没接上、送出去、贴上了、太大、认不出、不收图片的、只看的，键送得到程序的时候，回放的几段带着大小照先后交给画面，接着时才说局域网直连）、`TermGeometryTest`（宽了缩小、高了滚动、捏合时手指下面的字不动、点到哪一格、放得下几列几行）、
  `TermRollTest`（拖动：假的程序、假的页面一帧一帧地走：盖上、跟着手指、停在整行上，那头翻到的和认的一样，隔着网络的也是，手指带着走时画面不往回退，
  头一次盖上时那头翻过了手指就从那儿算起；第二次一按下就盖上，滑着时按下停住，
  方向键的一次几下，按下时的那一帧交来以前不发、滚轮报在手指那儿，整屏换了就撤掉、不再盖，程序不翻了、终端换了大小到此为止，上一次拖动拷的帧晚到了不认，
  一帧里说给页面的攒成一条，拼的时候要拷的那几帧页面都还留着（还没盖上时 App 卡住、页面照样画了好多帧也是）；说给页面拼哪几截的格式；掉帧多了降到 60（100 Hz 的屏不跳帧）、平板分栏里两格同时拖各数各的、拖动统计）、
  `PanelRollTest`（屏幕上自己滚的一块：假的程序画着 /btw、评审的窗口、停靠在右边的窗口：发的是哪一种键、一次几下、隔多久，停在停得住的那一行，第二次一按下就盖上，按在窗口外面、翻上去了、发不了键的是回滚，
  停靠着的只盖它那几列、滑出去了的滚轮报在它里面，拖着时那一块关了、打了字就不再发，也不改去翻回滚，拖到一半会话照手机改排的画好了接着拖那一块，页面还没交来头一帧手指就松开了的）、`SyncFramesTest`（同步输出攒齐一帧：和 Mac 的 `SyncFramesTests` 一项对一项）、
  `LocalFillTest`（翻 xterm.js 自己的回滚时让页面翻到哪一行画：前一半和 Mac 的 `TrackpadTests` 一项对一项，再加往前多要的几行）、`LocalRollTest`（翻 xterm.js 自己的回滚：
  假的页面照 `term.js` 和 xterm.js 的样子一帧一帧地走，页面过几帧才交来；拖着、甩、停在整行上，撤掉时页面正翻在那一行，拼进来的每一截都是该在那儿的那几行，一次只等一帧，
  手指带着走时画面不往回退、露出空着的行的不过几帧；来回拖、回滚是空的、到顶到底拉过头、甩到顶弹回来、翻着时来了新的输出（挤掉最早的、最新那一屏多了几行）、
  会话清屏重画、在滚动区域里卷（像 Codex 把历史写在框上面）、拖回最新那一屏时又来了输出（滚到最下面、接着跟着走）、打了字、记号没了、往整行上靠时按下、
  停下以后马上又拖、上一次拖动的帧晚到、页面慢的、慢到要再说一次的）、
  `TermInputTest`（软键盘、实体键盘发的字节：功能键、带修饰键的字、死键；只看的终端上的 Ctrl+C、剪贴板里只有图片；分屏里弹不弹软键盘；按键条什么时候有、带不带回车）、`DemoLinkTest`（演示的终端：放的输出、回显、按键不显示、结束、只看的、不在线的、贴图片）；
  推送的 `PushTest`（`Notifier`：副标题、一个终端 3 秒一条、两条路来的同一条只弹一次、额度的点了打开账号；`Pusher` 对着假的服务器和系统：头一次登记、连上、开前台服务，
  一样的不再登记、一周再登记，只推开着的会话、一个都没开着又不要额度的通知时断开、停前台服务，不认 `sids` 的旧服务器一天以后再问，还不能直推的一天里不再问、没问到时照上次的连着，
  通知被关掉了拿掉登记，票据不对、没有直推的登记时重新登记再连，不认这台手机了不等着重连，收到的解开（刚配的再读一次通知密钥）、弹出来、回执（弹过的、解不开的也回执），
  配对变了重新登记、取消了的不再连着、都取消了停前台服务，跟着 App 的状态（演示模式里的不算）；钟和定时器拨着走（`VirtualTime`）：闹钟叫醒时说 PING、听到回音才放开唤醒锁、
  没回音最多醒 25 秒，断了等 1、2、4……300 秒再连、连上了从头算，睡着时定时器不走、闹钟叫醒时到点的马上连，网络换了马上说一声、等着重连的马上连，
  停了的、换下来的那一条再来的事件不算数；终端在后台断开、回到前台照原来的大小重新接上；设置里那几句）），平板的 `DeckTest`（几格怎么放、换、断开、两格对调，换页、变宽变窄、全屏，记着几格，`DeckLayout` 的位置和 iPad 一样、拖到了哪一格）、`RowHeightTest`（终端上面那两行先问的高和排出来的一样高，动画完了终端才不会跳）、`KeyCommandTest`（哪个键是哪一项、什么时候用得了），
  新手引导的 `GuideTest`（「更新了什么」给哪几条：Mac 的那张表；更新说明、教程的字都在、没有比喻，教程五步；头一次弹教程、只弹一次，升级了给新的，「跳过」、TestDriver 打开的不弹，
  设置里再打开，提示卡片关掉了记着、重新显示，演示模式另一份只在内存里，总览那张小图的三个账号，弹着时盖着下面那几页、快捷键用不了，
  什么时候能自己弹（`AppState.guideReady`：配对、新建会话、问着的那几句、看着终端……一样一样盖上去看）），
  再开 api37、api26 两台模拟器：先让 App 把真的密钥库试一遍（TestDriver 的 `--es selftest store`：封了能开、换了实例还能开、对调的开不了、重开以后身份不变，不过就停），再截演示的数据的每一页
  （欢迎页、会话列表、排序、配对的几步、设置、开源许可、终端（演示的会话：整页、全屏、只看）、账号的几页（总览、账号页、用量统计、折合金额、共享与同步：顶上带着提示卡片）、新手教程的第一张、更新说明；api37 另有深色的七张（多了新手教程）、App 开着时把系统字号调到 2 倍的总览（`bigtext`：看底下那一排，五个标签的字一样大、没有少字）和 2 倍时的另外几页（`bigtext-…`：按钮、徽章、表头、终端的字没有被切掉，用量统计、折合金额、账号页（另有往下一屏的 `bigtext-account-usage`）的名字、金额、额度没有挤成「…」，图下面的日期不碰到一起，会话列表、账号风控、墓碑已封号的几行、新建会话、「选择项目」、小组件的名字、路径、徽章写全了，开关、按钮换到了下面）、
  新手教程的最后一张、不带提示卡片的总览和账号页（照坐标点、照位置滚的那几张都带 `--es tips off`，和 iPhone 的 `ios/test.sh` 一样不带提示卡片）、
  收起键盘以后的终端（`--es screen terminal-keys`：「一直显示按键条」开着，按键条还在终端下面，多一个回车）、
  并行评审有意见等着定的 Codex 会话（`--es screen terminal-review`：演示的 `DemoReview`，终端上面那一排「交给 ChatGPT」「不交」）、
  终端的菜单（`menu_check`，在收起键盘的那一页：键盘出来着时返回键先收起键盘；点开「⋯」、换到「快捷键」那一层各截一张，返回键先回到最上面那一层、再按一次关掉，
  终端那一页还在；菜单不抢焦点，是另一个窗口，
  uiautomator 要 `dump --windows`（Android 13 起）才看得到；iPhone 的是系统的菜单、没有返回键，`ios/test.sh` 不截）、
  系统画的启动器图标、有新版本时的两张（会话列表上面的提示、设置的「关于」，TestDriver 的 `--es update 版本`）、设置里「通知」那一节、拉下来的通知栏（演示的一条，
  TestDriver 的 `--ez sample-note true`）、账号的几页的别的样子（账号页、折合金额页往下滚的几张，
  滚到「折合金额」的账号页，Claude 那一组最后的「不在列表里的账号」，「会话与评审」展开一个、按金额排的、点开「换个账号续接」的（`cost-sessions-resume`：截完选「API」，没打开终端就停），它的评审导图（`review-map`、往下滚的 `review-map-more`、点开「更换」的 `review-map-change`、点开「并行评审怎么用」的 `review-guide`），按天、只看一台设备，紧凑的总览、ChatGPT 的、Gemini 的，出口有问题、路由器选错了节点的账号页），
  照小组件的尺寸画的小组件（`--es screen widgets|widgets-more`：Claude 的小、中、大和 ChatGPT 的小；ChatGPT、Gemini 的中，没配对过的，最矮的；深色的一张；
  `widgets` 那一页最底下、截图里看不到的地方另画一个最满的，视图超了 Glance 的上限就摆不好），
  远程启动、远程管理、账号风控的 47 张（新建会话那一页、挑了模板以后的、选了项目的（`launch-project`）、选项目的那一页（`launch-projects`）、在里面按名字找的（`launch-projects-find`：点一个选上再回来）、再往下打开了「并行评审」的，定时任务的九张（`schedule`、往下滚到运行和推荐的 `schedule-runs`、滑开一行的 `schedule-swipe`、改一个的 `schedule-task`、往下滚到什么时候的 `schedule-when`、点开钟的 `schedule-clock`、再把手机横过来的 `schedule-clock-wide`（放不下表盘，是两个输入框）、照推荐的加的 `schedule-new`、一次运行的 `schedule-run`；2 倍字号另有 `bigtext-schedule`、`bigtext-schedule-run`、`bigtext-schedule-task`，平板横着的 `schedule`、`schedule-task`），电脑的「⋯」菜单和里面「并行评审」的两层（账号、模型）、「模型检测的阈值」的两层，换了评审账号以后的那一句提示（最长的一句，看它显示得全不全、过 8 秒还在不在：`reviewer-toast`），账号页上改别名的菜单和对话框、能管理时的账号页、Team 不再分配的账号的账号页（还有从折合金额点进来、滚到「折合金额」的），滚到「模型检测」的账号页（能请电脑检测的、只能看的）、滚到「实际模型」的 Gemini 账号页（`account-actual`），再往下「浏览器」点开的「更多」、给它选机型和系统的那一页、所有账号的浏览器，账号风控（风险检测、SafeGuard、从总览上的那一行点进去再点「Claude 墓碑」切过去的），Claude 墓碑（分组对比按套餐、按来源，只看 Max 的，已封号的几行、点「标记来源」的菜单，夜景上点了一块碑的，滚到最后的、补标记时问的那一句），重置额度、一起恢复默认别名先问的、选 Team 的，
  调整顺序、拖了一行以后的，关了远程会话以后的列表、没结束成的提示，长按一行的菜单、左滑露出的「结束」、点了以后问的那一句：TestDriver 的
  `--es screen launch|launch-project|launch-projects|reorder|browser-pick|browsers|risk|safeguard|cemetery|manage-ask|alias-teams|alias-ask|list-manage|toast`，别的是 box.sh 经 uiautomator 找到那一处点、拖），
  api26 十四张：它的终端那两张（整页、全屏）是画不了终端的那一句说明，见「终端」，全屏那张看没有挖孔时两个小按钮放在细的那一条里；小组件那张是 Android 12 以前的画法），
  api37 另有会话共享的五张（`--es screen share|share-control|share-link|shared-only|shared-ask`，和 iPhone 的同名：挑了 Team 里的一台、让它操作前问的那一句、开好了给外面的链接、没配对过电脑只有共享来的、点了链接先问的那一句），
  最后拖几下演示的会话（`drag_check`：uiautomator 找到那几行，`input swipe` 拖排序时的把手、连着三次；api37 再拖一次多账号协作的领队那一行（三行一起挪；api26 的屏幕矮，那一行在标签栏下面），再不点「排序」长按一行拖，
  `input motionevent` 要 Android 11 起；每次拖完 App 说出先后（TestDriver 的 `--ez order true`），不对就停）；再开平板（`tablet`：Pixel Tablet 的屏幕、Android 17；
  截图前先等任务栏换成在 App 里的样子（`taskbar_settled`：模拟器刚开机的十来秒里，桌面开着 App 也还当自己露在外面，任务栏的三个键往上挪 91 像素去对齐程序坞，
  给 App 让的地方还是任务栏的 112 像素，截出来压在分栏的下沿上，哪个 App 都一样）：
  横着的会话列表、分栏两格、全屏、换到能打字的那一格收起键盘的（`deck-keys`：按键条在几格下面，多一个回车）、总览、账号页、Claude 墓碑，竖着的分栏（上下两格）、总览，按一遍快捷键（`keys_check`：`input keycombination` 按 Ctrl+Alt 加一个键，App 说按了哪一项（`key 名字`），
  之后在哪一页、全不全屏、正在用哪一格（`--ez watch true`）一样一样对；Ctrl+Alt+Shift+/ 的新手教程先盖在全屏的终端上，按返回要先收起它、全屏不变，最后再打开一次截一张；
  用不了的那一项 App 不该说），再开着动画进出一次全屏（`motion_check`：系统的动画时长放回 1 倍，按两下 Ctrl+Alt+Enter，每按一下动画开始过、挪完了（TestDriver
  `--ez sizes true` 的 `glide`、`glide end`），框挪完了是最后的大小（没有 `glide stuck`），每一格的终端只改一次大小（`view`），api37 的整页终端也这样看一遍）。回归不跑它（要测试机）：动了 `android/`，提交前跑一遍、看截图
- 端到端：`bash android/box.sh e2e`（几分钟）。这台 Mac 上照测试机的芯片交叉编好辅助程序、`cca-test`、`suite`（musl，和 `tests/linux.sh` 一样的编法），连同源码送过去；
  那头编 `ccaguest`（`:guest:installDist`），在临时容器里跑 `suite --module android_kit`：`kit::phone` 里和 iPhone 共用的 17 个（对照 `kit::spec`，两份通过的项数都要正好是 `KIT_CHECKS`；配对、列会话、接入、敲键、只看、
  配对码不对和用过的（`wrong_pin_and_used_code`）、结束会话、改名和贴图片、评审找到的在手机上定（`a_phone_decides_review_findings`）、局域网直连、远程启动、续接以前的会话（`a_phone_resumes_a_session`）、远程管理（含普通屏幕、局域网直连的开关）、
  远程管理里 Team 的几样（`a_phone_manages_team_things`）、定时任务（`a_phone_plans_tasks`）、推送、账号的状态（Android 的另查新版本的那一项 `android`）、服务器有入口时手机经它连（`a_phone_behind_an_entry`）、会话共享的两头（`a_phone_opens_a_shared_session`、`a_phone_shares_a_session`）），Android 才有的直推 `direct_pushes_reach_the_phone`（写在 `tests/android_kit.rs` 里，用 `kit::phone` 的 `Guest`）；
  真的 cca（送去的辅助程序）、真的服务器（`kit::relay`），手机那一头是 `ccaguest`（`CCA_ANDROID_GUEST` 指给它；没有时这 18 个跳过，所以这台 Mac 上的回归里它们是跳过的）。
  再加模拟器里真的 App：`in_the_emulator`、`a_shared_session_in_the_emulator`、`a_launch_in_the_emulator`、`a_schedule_in_the_emulator`（`CCA_ANDROID_APK` 指着调试版，没有时跳过）。suite 的容器和模拟器的容器共用网络（`--network container:`），`adb` 连得上它；App 经 `adb reverse` 连 suite 在 127.0.0.1 上起的服务器。
  每次先卸载再装；配对链接像别的 App 那样打开（系统照清单交给 App，停在「先问一句」，问的是链接里写的那台电脑；共享会话的链接也这样打开一次），再经 TestDriver 配对、
  列会话（电脑上记着的是 App 的默认名字；box 把会话的说明封给新配的手机要一会儿，重开 App 查到为止，最多 30 秒），
  小组件（`widget`：box 放上来 alice 的用量，App 写给小组件的那一份另开一份读得出来（`--ez glance true`）；`--ez widget true` 请桌面放一个，点桌面问的那一句的「添加」，
  回到桌面画出 alice 那一行，点它打开 App 里 alice 的那一页（`--ez where true`）），
  接入 box 上的会话（照手机排：列数是手机的，App 的终端也照它排；敲的字到了会话；按键条、「快捷键」菜单的传统写法和 kitty 键盘协议，最后点按键条上的回车把那一行交出去；会话开了鼠标上报时手指往下拖三行是
  三格往上的滚轮，会话的大小不跟着手机变；实体键盘的键（`adb shell input` 按的 F5、Ctrl+Shift+A：照 kitty 的写法，单按的修饰键不发什么）；截一张；
  手指拖着、会话里的程序自己翻页（`swipes`，照 iPhone 的那一段：假客户端的 `scroll` 收滚轮的、画面晚 80 毫秒传回来的、像 less 那样收方向键的，TestDriver 的 `--ez swipe true`
  当成手指在当中拖、松手带着速度：App 认的翻了几行和那头翻到的一样，盖着的那一层用上了，隔着网络时跟得上手指、停在惯性停下的那一行，两次拖动手指带着走时画面都不往回退（`back` 不到 0.25 行），甩到顶停在那头翻到的地方；
  再让假客户端 `flood` 两万行，拖 xterm.js 自己的回滚（照 Mac `ScrollCheck` 的 native）：往回拖 30 行带惯性，屏幕最上面那一行正好往回翻了那么多行，要的那几行是让页面翻过去画的，
  盖着的那一层用上了、画面不往回退，再甩回最下面、拉过头，停在最下面；这以前先拖普通屏幕上自己滚的两种窗口（`scroll 80 btw`、`scroll 80 pane lag=80`，和 iPhone 的一样查）；
  截图 `e2e-swipe-1`（松手的那一刻）、`-2`（停稳以后），那两种窗口的 `e2e-swipe-btw`、`-pane`，自己的回滚的 `e2e-native-1`、`-2`，App 说的在 `e2e-swipe.txt`）；返回就断开：服务器数的接入里没了这台手机，会话在 box 上照常运行），
  直推（`direct_push`：装好先给上通知的权限；登记、连上、前台服务和常驻的那一条，回到桌面时 box 上的会话说的一条弹成系统的通知（`dumpsys notification` 里的字），
  拉下通知栏点它（uiautomator 找到那一条）接入说话的那个会话，接着这个会话时说的两条路来、只弹一次，拔了电、关了屏、进了深度待机（模拟器默认没开：先 `deviceidle enable deep`，
  再 `force-idle deep`，核对 `get deep` 是 IDLE）照样马上弹，
  `adb install -r` 更新以后前台服务自己接着开、接着收），
  切到后台再回来（`back_from_the_background`，照 iPhone 的同名用例，在直推开了前台服务以后：进程在后台一直活着；box 上 `cca remote list --json` 的 `viewers` 说宿主数着几处接入：回到桌面 10 秒回来没断过
  （App 说的连接状态、`link drop` 都没有），40 秒时 20 秒还数着、30 秒上下没了，回来又数着；换 App 的语言（`cmd locale set-app-locales`，换成和系统不一样的
  才重建：事件日志里 MainActivity 又 onCreate 了）、换回来时一直数着；回到桌面、像系统那样关掉进程（调试版 `run-as` 发 SIGKILL）再打开接回原来那个终端；又关掉、
  先点小组件的链接（像小组件那样指名交给 MainActivity：清单对外只接配对链接）再打开照点的不接回；
  每次回来敲的字、接回以后粘贴的那一行都到了；截一张 `e2e-back`），关掉重开配对还在，密钥库自检，取消配对后服务器上没了、前台服务停了、桌面上的小组件说没配对；
  截图：列着真会话的那一页、桌面上的小组件（配对着的、取消配对以后的）、终端、设置里「通知」那一节、拉下来的通知栏（和 shots 一样先关掉动画、状态栏用演示模式）。`a_shared_session_in_the_emulator` 照 iPhone 的 `a_shared_session_in_the_simulator`（ios.md「测试」）：没配对过电脑的 App 打开别人共享会话的链接，接进去只能看，那头停止共享就断开（截图 `e2e-shared`、`e2e-shared-over`）。`a_launch_in_the_emulator` 照 iPhone 的 `a_launch_in_the_simulator`：没写文件夹的模板，App 问有哪些项目、选一个、启动，新会话开在那里（截图 `e2e-launch`）。`a_schedule_in_the_emulator` 照 iPhone 的 `a_schedule_in_the_simulator`：在 App 里照会话模板加一个定时任务、现在就跑、合并，改了再跑一次、不要了，删掉（截图 `e2e-schedule`）。结果、日志、截图拿回 `android/build/e2e/`（`results.tsv`、`logs/`、`out.log`、`shots/`）。动了 `android/kit`、`android/guest`、`tests/kit/phone.rs`、协议的格式，或者 App 的配对、存储、终端、TestDriver，提交前跑
- 发布版：`bash android/box.sh release`（下面「签名和发布」：单元测试、签名和包的核对、在刚开的 api37 里开一次，截欢迎页和配对链接那一句），要这台 Mac 上的签名钥匙；release.sh 每次公开版都跑。
  调试版也开着 R8，压掉了还要用的东西 `test`、`e2e` 已经看得出大半；动了编译脚本、R8 的规则、依赖，提交前再跑一遍它

## 签名和发布
- 钥匙：RSA 4096，PKCS#8 的私钥 `~/.ssh/cca_android_release.pk8`、自签的证书 `~/.ssh/cca_android_release.x509.pem`（`CN=cca Android`，到 2126 年），只在维护者的 Mac 上（权限 600），不进仓库、不落测试机的盘；
  `.env` 的 `CCA_ANDROID_SIGN_KEY` 能换路径（不带 `.pk8` 的前半）。证书的 SHA-256（DER 的）是 `dde4470b93913a3c2c79ddbe949e251d56a44adb0a4c6d1c4d66959f391461d9`，`box.sh` 的 `CERT_SHA256` 钉着它：
  这台 Mac 上的钥匙、签好的安装包都对着它查。Android 只认同一把钥匙签的更新：钥匙丢了、换了，装过的手机要先卸载（配对跟着没了）才装得上新的。所以两个文件另有离线的备份，别重新生成
- `bash android/box.sh release`：测试机那头一次做完，锁从头拿到尾（编完到签，中间别的检出换不掉没签名的那一份）。源码先送上去（`up/`），编 `:kit:test :app:testDebugUnitTest :app:assembleRelease`（不签名的发布版：编译脚本里不写签名的配置）；这一次连接的 stdin 只有钥匙，送进一个不联网（`--network none`）、
  用完就删的容器，只解进它的内存盘（`--tmpfs`），`zipalign -P 16` 对齐、`apksigner` 签 v2、v3（最低支持 Android 8.0，不要 v1；v4 是另一个文件，不要）；再开一个不联网、没有钥匙的容器验：
  `apksigner verify`（v2、v3 都过，一个签名者，证书是钉住的那一张）、`zipalign -c`、`aapt2 dump badging`（包名，`versionName` 是 `VERSION`，最低 API 26，不是调试版，要的权限正好是 `APK_PERMISSIONS`）；
  最后在刚开的 api37 里装上开一次（欢迎页；经链接打开配对的那一句：App 认链接、不联网），进程在、没崩（logcat 的 crash），各截一张。签好的、它的 SHA-256（`cca-android.apk.sha256`：拿回来以后对一遍）、验的记录（`verify.txt`）、截图在同一次连接里传回 `android/build/release/`。
  `--check` 只查钥匙在、是钉住的那一张、私钥和证书是一对，测试机连得上
- R8：发布版、调试版都压（`isMinifyEnabled`、`isShrinkResources`），不改名字（`proguard-rules.pro` 的 `-dontobfuscate`：出错时的调用栈看得懂；仓库是公开的，改名也藏不住什么）。
  调试版也压，截图、端到端在模拟器里开的就是压过的代码：压掉了还要用的东西（只有发布版才有的毛病）在那里就看得出来。App 和 `:kit` 里没有反射，依赖的库自己带着要留的规则
- 发布（docs/dev/release.md）：公开版每次都附上 `cca-android.apk`（测试版也附），release.sh 开头查 `ANDROID_APP`（下面）、`release --check`，编完辅助程序就在后台跑 `release`，回归完了等它；私有版不带。
  下载的固定链接 `https://github.com/rivia7/claude-accounts/releases/latest/download/cca-android.apk` 指向最新的正式版：README、`cca remote pair --web` 给的、App 里「下载」打开的（`AppModel.APK_URL`）都是它
- 装：手机的浏览器下载、点开装，头一次系统会问要不要允许这个浏览器安装应用。要 Android 8.0 以上；终端要能用的 WebView（见「终端」）。更新就是装新的，配对、设置都留着
- Google 的开发者验证（带 Google 服务的手机上，没验证过的开发者的 App 装不了：2026-09-30 起在巴西、印尼、新加坡、泰国，2027 年起各国，另有给懂行的人的绕过步骤）：先不做，到时候再定（维护者 2026-12-03）。
  到时候包名、钥匙都不用变：登记时拿这把钥匙签的安装包认领包名

### 新版本的提示
- `cca` 的 `ANDROID_APP` 是 App 最近一次改动的那一版（正式版的号）。改了 `android/` 里进安装包的东西（除了 `guest`、单元测试、调试版才有的 `app/src/debug`、`box.sh`、`docker`、说明），就把它改成要发的那个正式版（发测试版时也写正式版的号）；
  release.sh 查（`apk_paths`）：上一个正式版以后改过，它就得是这次要发的正式版；没改过的，不能比这次的新。改了它的那次在 `model/WhatsNew.kt` 最前面加一条「更新了什么」
  （`version` 写同一个号，`tests/android_kit.rs` 的 `released` 查：上面「新手引导」）
- 电脑上的 cca 把它放进给手机的状态（`status.rs` 的 `android_of` → `host_of` 的 `android`），只给正式的公开版、不比这台电脑上的 cca 新的：先改好的号在那一版发布以前（测试版、私有版上）不说，
  私有版的发布不带安装包，测试版带着、要自己去那一版的 Release 里下载。iPhone 不经这里更新：Swift 的 `HostStatus` 没有这一项，`:kit` 的 `HostStatus.androidApp` 是 Android 才有的
- App 拿配对的各台电脑说的里最新的、比自己新的正式公开版（`AppModel.kt` 的 `appUpdateOf`，先后照 `AppVersion.kt`：和 `ver_gt` 一样），会话列表上面一条「App 有新版本 X」：「下载」打开固定链接，
  「以后再说」记下这个版本（演示模式不记），有更新的再提示；设置的「关于」里一直有「下载新版本 X」。只发了 cca、App 没改的版本不提示（cca 一天能发好几版）
