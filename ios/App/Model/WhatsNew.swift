import Foundation

/// iPhone 上 cca App 的「更新了什么」（Mac App 的 WhatsNew，CcaKit）：一次更新一条，最新的在前；更新后第一次打开时给没看过的
/// （Guide.startIfNeeded），设置里的「更新说明」能再看。App 的版本号一直是 1.0（构建号是上传的时间，ios/testflight.sh），所以按 n 认先后：
/// 新写的一条 n 比前一条大 1，date 写传到 TestFlight 的那一天（docs/dev/ios.md「新手引导」）
struct ReleaseNote: Equatable, Identifiable {
    struct Point: Equatable {
        let symbol: String
        let text: String
    }

    let n: Int
    /// 哪天的更新（「11 月 28 日」）：卡片上那一行小字
    let date: String
    let title: String
    let points: [Point]
    /// 小图（TutorialCard.Art 的名字；认不出就画 Logo）
    var art = "logo"

    var id: Int { n }
}

enum WhatsNew {
    static let all: [ReleaseNote] = [
        ReleaseNote(n: 83, date: "1 月 2 日", title: "去掉了多账号协作", points: [
            .init(symbol: "person.badge.minus", text: "会话列表里不再有「协作」那一组、它的看板和判别器。设了协作的模板还能用，照普通会话启动。"),
            .init(symbol: "terminal", text: "还没更新的电脑上正开着的协作，领队和队员照普通会话列出来，照样能接入。"),
            .init(symbol: "clock", text: "上次加的「定时任务」不用装测试版了：电脑上的 cca 更新到 4.2.9 就能用。"),
        ], art: "sessions"),
        ReleaseNote(n: 82, date: "1 月 2 日", title: "定时任务：到点自动开会话", points: [
            .init(symbol: "clock", text: "「远程会话」页顶上多了「定时任务」：写好一句话、选好时间，到点那台电脑自己开一个会话去做。推荐的任务有 17 个，选一个改改就能用。"),
            .init(symbol: "person.2", text: "账号可以自动挑：先用额度快重置的、订阅快到期的，再用剩得最多的，基础套餐不用。每次都会用掉账号的额度。"),
            .init(symbol: "arrow.triangle.branch", text: "项目在 git 仓库里的，改动放在单独的分支里。在手机上看它说了什么，决定合并还是不要，也能接进那个会话接着说。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 要更新到 4.2.9，允许这台手机远程管理；新建、修改、运行还要允许远程启动。Team 的服务器不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 81, date: "1 月 1 日", title: "新建会话时再选项目，字号调大也写得全", points: [
            .init(symbol: "folder", text: "模板不用写文件夹了：启动时从那台电脑的授权目录里挑一个项目，最近用过的在前，也能按名字找。"),
            .init(symbol: "terminal", text: "续接以前的会话，电脑上不用先打开开关了：能操作那台电脑的手机都行。"),
            .init(symbol: "textformat.size", text: "系统的字号调大以后，各页和小组件里的名字、目录、简介放不下就换行，或者写到下面，不再缩成「…」。配对、打开共享链接的那几步也能滚了。"),
            .init(symbol: "desktopcomputer", text: "前两样要电脑上的 cca 更新到 4.2.8；选项目还要先在电脑的 cca App 里添加授权目录。Team 的服务器不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 80, date: "12 月 31 日", title: "/btw、评审的窗口能用手指拖了，评审的账号在会话里就能换", points: [
            .init(symbol: "hand.draw", text: "远程会话里，/btw 的面板、评审的窗口能用手指拖着翻了，不用再一下一下按方向键。Codex 的记录、/diff，Antigravity 展开的 /btw 也一样。"),
            .init(symbol: "person.2", text: "评审的账号在会话里就能换：Claude Code 输入 /reviewer --account，用方向键选；Codex、Antigravity 一句话开头写 +换评审。那台电脑上同一种工具的会话都跟着换。"),
            .init(symbol: "desktopcomputer", text: "/btw 现在就能拖。换账号、拖评审的窗口，要电脑上的 cca 更新到 4.2.7，再新启动会话。Team 的服务器不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 79, date: "12 月 31 日", title: "续接以前的会话：用原来的账号接着做", points: [
            .init(symbol: "terminal", text: "「会话与评审」里以前的会话，在手机上也能接着做：展开一个，点「续接」，那台电脑就在原来的文件夹里、用原来的账号打开它，手机接入它的终端。"),
            .init(symbol: "person.2", text: "原来的账号用不了的，先选一个；用得了的也能换一个，或者带上并行评审。评审导图的卡片上也有「续接」。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 更新到 4.2.6，再给这台手机打开「允许续接会话」（做法写在设置里）。Team 的服务器不用更新。"),
            .init(symbol: "info.circle", text: "还开着的会话不能续接：在「远程会话」里接入它，或者先在电脑上关掉。"),
        ], art: "sessions"),
        ReleaseNote(n: 78, date: "12 月 31 日", title: "把一个远程会话共享给别人，Team 外面的人只能看", points: [
            .init(symbol: "person.2", text: "会话的菜单里多了「共享…」：给 Team 里的设备，只能看或者能操作；给 Team 外面的人一个链接、二维码，只能看。那台电脑要允许这台手机远程管理。"),
            .init(symbol: "qrcode.viewfinder", text: "别人共享给你的会话：在配对那一页扫对方的二维码，或者粘贴链接，不用加入 Team。打开后在「共享给你的」一组里。"),
            .init(symbol: "lock.shield", text: "链接 10 分钟内有效，只能一台设备打开；对方看不到别的会话。随时能停止共享；到时间、会话结束都会自己停。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 要更新到 4.2.5，之后新启动的会话才能共享；Team 的服务器也要更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 77, date: "12 月 30 日", title: "Team 的入口：连不上服务器的设备，换一条路照样同步", points: [
            .init(symbol: "point.3.connected.trianglepath.dotted", text: "Team 的服务器可以有入口了：另一台机器上只转发连接的小程序。手机连不上服务器、连得上入口时，经它照样看账号、接远程会话。"),
            .init(symbol: "lock.shield", text: "入口看不到内容，加密的另一头还是服务器。它的地址由配对的二维码和配对的电脑带给手机，不用自己填；有几个时手机自己挑连得上的。"),
            .init(symbol: "person.3", text: "「共享与同步」里每台电脑多一行：这个 Team 有几个入口，那台电脑现在是直接连接服务器，还是经哪个入口连接。手机自己经入口连着时，设置里那台电脑下面也写着。"),
            .init(symbol: "desktopcomputer", text: "添加入口要在电脑上做（创建这个 Team 的那台）。电脑上的 cca 要更新到 4.2.4，Team 的服务器也要更新才认得入口；没有入口的 Team 和以前一样。"),
        ], art: "office"),
        ReleaseNote(n: 76, date: "12 月 29 日", title: "看 Gemini 账号实际回答的是不是你选的模型", points: [
            .init(symbol: "tablecells", text: "Gemini 账号的账号页多了「实际模型」：Antigravity 的每次请求（命令行和 App 里的都算），你选的模型和服务器报的、实际回答的模型是否一致，列出近 30 天各有几次。"),
            .init(symbol: "equal.circle", text: "结论有一致、变体、不一致三种：变体是名称比选的模型多出几段的版本，多半是灰度、试验中的。只比对模型名：名称一致不代表没有「降智」，那个用「模型检测」查。"),
            .init(symbol: "person.crop.circle.badge.questionmark", text: "Antigravity App 里的请求、不经 cca 直接运行 agy 的请求，认不出是哪个账号的，单独列在「无法识别账号」里。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 更新到 4.2.1 才有这一节，看的是那台电脑上的记录。更新以后，那台电脑的折合金额会从头重算一遍，Gemini 的变体照原来的模型估算（金额前面写「≈」）。Team 的服务器不用更新。"),
        ], art: "stats"),
        ReleaseNote(n: 75, date: "12 月 29 日", title: "并行评审做到一半也评，菜单里的小字看得到了", points: [
            .init(symbol: "text.bubble", text: "打开了并行评审的会话，一轮做很久时不用等到最后：大约每隔 15 到 45 分钟，改过东西就评一次；查了 10 分钟以上才动手改的，刚动手时先评它打算怎么做。"),
            .init(symbol: "bell", text: "评审有意见时，这台手机会收到通知。点开那个会话，在终端上面选「交给 …」或者「不交」。"),
            .init(symbol: "list.bullet", text: "菜单里有些说明以前没显示，现在都有了，像评审的对话会发给谁、用谁的额度。长提示也显示完整，停得更久。"),
            .init(symbol: "desktopcomputer", text: "中途评审和它的通知要电脑上的 cca 更新到 4.2.0，之后新启动的会话才有。Team 的服务器不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 74, date: "12 月 28 日", title: "Team 的设备共用查到的额度，没登录的账号也看得到", points: [
            .init(symbol: "arrow.triangle.2.circlepath.icloud", text: "Team 里哪台电脑查到了 Claude、ChatGPT、Gemini 账号的额度，就自动同步给其他电脑。没登录这个账号的电脑上，也看得到用了多少、什么时候重置。"),
            .init(symbol: "clock", text: "账号页写着多久以前、在哪台电脑上查的。没登录的账号点「刷新用量」（要允许这台手机远程管理），是从 Team 拿最近查到的那一份。"),
            .init(symbol: "desktopcomputer", text: "几台电脑上的 cca 都要更新到 4.1.32。只同步 Team 给的账号，自己加的账号和第三方 API 账号不同步。Team 的服务器不用更新。"),
        ], art: "stats"),
        ReleaseNote(n: 73, date: "12 月 28 日", title: "看每个 Claude 账号触发过几次 SafeGuard", points: [
            .init(symbol: "hand.raised", text: "Claude 觉得内容有风险时会拦下回复，这就是触发了 SafeGuard。「账号风控」里新加了「SafeGuard」，看每个 Claude 账号今天、本周、本月和历史各触发过几次。"),
            .init(symbol: "hourglass", text: "触发得越频繁，建议停得越久：第一次 15 分钟，每多一次翻一倍，最多 24 小时。会推送通知，不想收就在设置里关掉「额度、SafeGuard 通知」。只是提醒，不会拦住你。"),
            .init(symbol: "checkmark.circle", text: "刚接上会话的那一下，敲的键、贴的图、点的「结束会话」不再丢。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 更新到 4.1.31，才看得到次数、收得到通知。Team 的服务器不用更新。"),
        ], art: "stats"),
        ReleaseNote(n: 72, date: "12 月 28 日", title: "新建会话时，可以打开并行评审", points: [
            .init(symbol: "text.bubble", text: "「新建会话」里多了「并行评审」：打开后，这个会话每做完一轮，就请电脑上选好的评审账号看一遍。默认关着，只对这一次启动的会话生效。"),
            .init(symbol: "checkmark.circle", text: "选好评审账号，不再让所有新会话都评审，启动时打开了的才评。以前选好的账号和模型都还在，正在评审的会话照旧。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 更新到 4.1.28，并且选好了评审账号，才有这个开关。Team 的服务器不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 71, date: "12 月 27 日", title: "「Claude 墓碑」和总览更流畅", points: [
            .init(symbol: "speedometer", text: "「Claude 墓碑」打开更快，它和总览滚动更顺，停着不动时也更省 CPU。样子没变。"),
            .init(symbol: "tag", text: "给账号标的套餐、来源，现在只传给账号所属的 Team；设备多的 Team，别的设备的记录也能收全了。"),
            .init(symbol: "hand.raised", text: "Team 不再分配、你保留下来的账号，封号记录和来源不再传给那个 Team。"),
            .init(symbol: "desktopcomputer", text: "更流畅只要更新手机的 App；后面两样是电脑上改的，要电脑上的 cca 更新到 4.1.26。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 70, date: "12 月 26 日", title: "总览里直接看账号风控", points: [
            .init(symbol: "shield.lefthalf.filled", text: "总览里每台电脑的名字下面多了一行「账号风控」，点进去看风险评分和「Claude 墓碑」。原来藏在「⋯」里。"),
            .init(symbol: "hand.raised", text: "启动前检查风险改成默认关闭：从手机上启动会话，不再因为共用出口这些先问你。Claude 账号照样评分，已封号的仍然启动不了。要它先问，在「账号风控」里打开。"),
            .init(symbol: "person.2", text: "电脑上删掉的 Claude 账号，认不出来自哪个 Team 的，能选「属于哪个 Team」，选好就把封号记录和标记同步给那个 Team 的设备。"),
            .init(symbol: "desktopcomputer", text: "默认关闭、选 Team 要电脑上的 cca 更新到 4.1.25，改设置还要允许这台手机远程管理。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 69, date: "12 月 26 日", title: "「Claude 墓碑」换成了一张夜景，还能标记套餐和来源", points: [
            .init(symbol: "moon.stars", text: "「账号风控」里「Claude 墓碑」的最上面换成了一张夜景：坡沿是存活率，有账号被封就低一级；一块碑是一个被封的账号，花得越多碑越大；一盏灯是一个在用的账号。点一下看是哪个账号。"),
            .init(symbol: "tag", text: "每个账号下面有两个小标签，点一下就能标记套餐（Pro、Max、Ultra）和来源（自养、外采），标错了能改、能清掉。在用的账号，套餐照官方的写，看不出来的才要标。"),
            .init(symbol: "square.grid.2x2", text: "新加「分组对比」：按套餐、按来源分开看存活率、被封前用了多久、平均每个花了多少。点一组，整页只看它。"),
            .init(symbol: "desktopcomputer", text: "标记和分组对比要电脑上的 cca 更新到 4.1.24，标记还要允许这台手机远程管理。Team 的服务器不用更新。"),
        ], art: "stats"),
        ReleaseNote(n: 68, date: "12 月 26 日", title: "「Claude 墓碑」和「所有账号的浏览器」换了地方", points: [
            .init(symbol: "shield.lefthalf.filled", text: "「Claude 墓碑」并进了「账号风控」：在总览页点电脑名字右边的「⋯」，打开「账号风控」，在上面切换「风险检测」和「Claude 墓碑」，上次看的哪一个会记住。"),
            .init(symbol: "globe", text: "「所有账号的浏览器」从总览页的「⋯」移到了「共享与同步」页，在那台电脑下面。账号页「浏览器」一节的「更多」里照样能打开。"),
            .init(symbol: "desktopcomputer", text: "只是换了地方，内容和操作都和以前一样。电脑上的 cca、Team 的服务器都不用为它更新。"),
        ], art: "office"),
        ReleaseNote(n: 67, date: "12 月 25 日", title: "在手机上看 Claude 账号一般能用多久，哪些被封了", points: [
            .init(symbol: "waveform.path.ecg", text: "电脑名字右边的「⋯」里新加「Claude 墓碑」：用满 48 小时、7 天、14 天、30 天还没被封的 Claude 账号各占多少，哪些被封了，被封前用了多久、花了多少。"),
            .init(symbol: "checkmark.seal", text: "封没封以你标记的为准：账号被封了，在它的页面上点「标记为已封号…」，这里就会算上，标错了能撤销。以前标记过的也都在。"),
            .init(symbol: "archivebox", text: "移出或删除的账号单独列出来，不算封号。其中有被封了的，点那一行的「标记为已封号…」补上：只算进这一页的统计，不影响现在在用的账号。"),
            .init(symbol: "desktopcomputer", text: "这些要电脑上的 cca 更新到 4.1.22，标记和撤销还要允许这台手机远程管理。Team 的服务器不用更新。"),
        ], art: "stats"),
        ReleaseNote(n: 66, date: "12 月 25 日", title: "账号风控默认只检测 Claude 账号，说法也好懂了", points: [
            .init(symbol: "shield.lefthalf.filled", text: "ChatGPT、Gemini 账号默认不再检测：不评分，远程启动前也不检查。Claude 账号照旧。已封号的账号和它用过的出口，三种账号都照样不能用。"),
            .init(symbol: "switch.2", text: "想检测的，在电脑名字右边的「⋯」→「账号风控」里打开那一组的「检测」。原来的「风控拦截策略」现在叫「账号风控设置」。"),
            .init(symbol: "text.bubble", text: "「账号风控」里的文字重写了一遍：出了什么事、为什么要紧、建议怎么做，都用大白话说，建议里也不再写命令。"),
            .init(symbol: "desktopcomputer", text: "这些要电脑上的 cca 更新到 4.1.21，开关「检测」还要允许这台手机远程管理。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 65, date: "12 月 25 日", title: "在手机上看账号风控，Claude 的会话限制分开设", points: [
            .init(symbol: "shield.lefthalf.filled", text: "电脑名字右边的「⋯」里新加「账号风控」：每个官方账号的风险分和原因，同一种工具里哪些账号关联太深。账号页也有「账号风控」一节。风险高的，总览和小组件上会标出来。"),
            .init(symbol: "hand.raised", text: "远程启动时，碰上两个账号共用节点、别的电脑正在用同一个账号这些情况，手机上先问你要不要照样启动。不想被问，在「⋯」的「账号风控设置」里关掉。"),
            .init(symbol: "hourglass", text: "「⋯」里的「会话限制」分成两组，Claude 的一组，ChatGPT、Gemini 的一组，各改各的。Claude 的默认更严：一个账号同时最多 5 个会话，以前是 10 个。"),
            .init(symbol: "desktopcomputer", text: "这些要电脑上的 cca 更新到 4.1.19，改设置、确认封号还要允许这台手机远程管理。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 64, date: "12 月 24 日", title: "用真实硬件的浏览器，只写「真实硬件」", points: [
            .init(symbol: "laptopcomputer", text: "账号页、「所有账号的浏览器」页：用电脑自己的真实硬件的账号，只写「真实硬件」，不再写那台电脑的芯片和系统，下面一句说明网站看到的就是这台电脑。指定了机型的照旧写机型、芯片和系统。"),
            .init(symbol: "icloud.and.arrow.down", text: "电脑上还没登录过的账号，浏览器一开始就用云端的资料，云端没有备份的才从头登录。别的电脑存的新一份有时换不上，也修好了。"),
            .init(symbol: "brain.head.profile", text: "模型检测：Team 的账号在一台电脑上检测完，别的电脑几分钟里就看得到结论，手机上每台电脑写的也跟着换。"),
            .init(symbol: "desktopcomputer", text: "后面两样要电脑上的 cca 更新到 4.1.17。手机的 App 这一版只改了说法，电脑不更新也能用。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 63, date: "12 月 24 日", title: "在手机上只同步一个账号的浏览器", points: [
            .init(symbol: "arrow.triangle.2.circlepath.icloud", text: "账号页「浏览器」的「更多」里新加「立即同步」：请电脑现在就把这一个账号的浏览器和云端同步一遍。「所有账号的浏览器」页里，每个账号的「更多」里也有。"),
            .init(symbol: "externaldrive.badge.plus", text: "「更多」里的「备份」改叫「在电脑上备份」：这一份只存在电脑上，云端没有。"),
            .init(symbol: "desktopcomputer", text: "「立即同步」要电脑上的 cca 更新到 4.1.12，还要允许这台手机远程管理。从这一版起，Team 改过哪些账号用独立浏览器以后，电脑也照样能存到云端、从云端取回。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 62, date: "12 月 22 日", title: "在手机上定评审的意见交不交，浏览器默认过验证", points: [
            .init(symbol: "hand.tap", text: "接着 Codex、Antigravity 的会话时，评审有意见等着定的，终端上面一排「交给 …」「不交」（Claude Code 的会话照旧按 1、2）。三种工具的会话，终端的「⋯」里都有「评审从头开始」。"),
            .init(symbol: "checkmark.circle", text: "电脑名字右边「⋯」的「并行评审」里，Claude Code、Codex、Antigravity 的会话各选一个评审；「会话与评审」的评审导图顶上写着并行评审怎么用。"),
            .init(symbol: "laptopcomputer", text: "账号页「浏览器」的「机型和系统…」第一项是「真实硬件（过验证）」，现在默认就是它：网站看到的是那台电脑真实的硬件和系统，和它上面的 Chrome 一样。"),
            .init(symbol: "desktopcomputer", text: "这些要电脑上的 cca 更新到 4.1.6：已经在用的账号，浏览器下次在电脑上打开时也换成真实硬件，网站可能要重新验证登录。Team 的服务器不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 61, date: "12 月 22 日", title: "「所有账号的浏览器」页写出还没换上的新一版", points: [
            .init(symbol: "list.bullet.rectangle", text: "「所有账号的浏览器」页里，Team 换了新的一版、电脑上还没换上的账号，那一行先写一句「换了新的一版（…），下次打开时换上」，和账号页的一样。"),
            .init(symbol: "laptopcomputer", text: "经远程管理改了「机型和系统…」以后，电脑上这个账号的浏览器没开着的当场换上，页上马上就是新的那一台；开着的、别的电脑下次打开时换上。"),
            .init(symbol: "desktopcomputer", text: "这些要电脑上的 cca 更新到 4.1.5。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 60, date: "12 月 21 日", title: "「会话与评审」看评审导图，浏览器能全部同步", points: [
            .init(symbol: "checkmark.circle", text: "折合金额页的「会话用量」改成「会话与评审」：每个会话写着内容简介，「评审导图」看各台电脑上最近哪个会话请谁评过、结果怎样。电脑名字右边「⋯」的「并行评审」里还能换评审用的模型和思考强度。"),
            .init(symbol: "icloud", text: "「所有账号的浏览器」页顶上分成「全部备份」「全部同步」：Team 给的账号只由建 Team 的那台电脑在云端另存备份，别的电脑只同步。「机型和系统…」默认用最新的 macOS。"),
            .init(symbol: "desktopcomputer", text: "这些要电脑上的 cca 更新到 4.1.2。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 59, date: "12 月 21 日", title: "一页看电脑上所有账号的浏览器", points: [
            .init(symbol: "list.bullet.rectangle", text: "电脑名字右边的「⋯」、账号页「浏览器」一节的「更多」里新加「所有账号的浏览器」：每个账号的浏览器是什么样的电脑、上次备份，行上直接改机型和系统、开关自动同步，「全部备份并同步」一次备份所有账号。改的、备份的要电脑允许这台手机远程管理。"),
            .init(symbol: "icloud", text: "账号页「浏览器」一节写着网站看到的电脑是哪一版 macOS；有云端备份的，上次备份下面写着自动同步开着没有、上次为什么没存上。"),
            .init(symbol: "desktopcomputer", text: "这些要电脑上的 cca 更新到 4.1.1：从这一版起，有云端备份的账号，浏览器用完自动存到云端，另一台 Mac 打开前先换上最新的一份，两台同时用过的以管理员的设备为准。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 58, date: "12 月 20 日", title: "时区、语言和出口对不上时，账号页会写出来", points: [
            .init(symbol: "clock.badge.exclamationmark", text: "账号页的「时区跟出口」下面，写着电脑上这个账号的浏览器、App 和出口所在地哪里对不上：时区还是语言。打开开关，之后打开的就用出口所在地的时区。要电脑允许这台手机远程管理。"),
            .init(symbol: "person.3", text: "「共享与同步」页里，Team 的样子和别的卡片一样了：浏览器服务是哪一档看名字前面的牌子，颜色只留在牌子上。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 更新到 4.1.0，才写得出哪里对不上：从这一版起，电脑上打开账号的浏览器、App 以前先比对，对不上的先问。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 57, date: "12 月 20 日", title: "给账号的浏览器指定机型和系统", points: [
            .init(symbol: "laptopcomputer", text: "账号页「浏览器」的「更多」里新加两样：「机型和系统…」指定网站看到的是哪一款 Mac、哪一版 macOS；「自动更新内核」关掉以后，这个账号停在现在这一版。都要电脑允许这台手机远程管理。"),
            .init(symbol: "person.3", text: "每个 Team 有一块牌子，看颜色就知道浏览器服务是哪一档：Free 灰、Pro 蓝、Max 紫、Ultra 彩色。账号页、远程会话、远程启动里都有；「共享与同步」页里还写着这个 Team 是你创建的，还是你是管理员、成员。"),
            .init(symbol: "globe", text: "「浏览器」那一节写着这个账号用哪个浏览器：启用了独立浏览器的，写网站看到的是什么样的电脑；没启用的写「Google Chrome」，就是电脑上的那一个，个数不限。"),
            .init(symbol: "desktopcomputer", text: "除了牌子，这些都要电脑上的 cca 更新到 4.1.0-beta.6。从这一版起，没启用独立浏览器的账号改用 Google Chrome，登录状态自动搬过去；云端备份要付费的套餐才有。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 56, date: "12 月 19 日", title: "浏览器服务到期以后怎样，写得更清楚", points: [
            .init(symbol: "person.3", text: "「共享与同步」页里 Team 的「浏览器服务」那一行：到期以后还有别的套餐接着用的，写着之后接着用哪一档；已经到期的，写着启用过的账号照常能用，再启用账号、存到云端按免费版算。"),
            .init(symbol: "desktopcomputer", text: "这些要电脑上的 cca 更新到 4.1.0-beta.5：从这一版起，浏览器服务的套餐只看给几个账号用，设备不限，免费版不用注册，续费、升档不丢剩下的天数；并行评审也看得更全，上一轮指出的问题下一轮再核对。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 55, date: "12 月 19 日", title: "在手机上换评审的账号，浏览器一节更简单", points: [
            .init(symbol: "checkmark.circle", text: "电脑名字右边的「⋯」里新加「并行评审」：电脑上的 Claude Code 每做完一轮，请选定的 ChatGPT 或 Gemini 账号把这一轮看一遍，有问题的显示在会话里。在这里换账号、关掉；每一轮的对话会发给那个账号的服务商，用它的额度。"),
            .init(symbol: "laptopcomputer", text: "账号页的「浏览器」只留两行：网站看到的是什么样的电脑、上次备份；备份、恢复都在「更多」里。和 Team 给这个账号定的配置不一样时会写出来，点一下就能换。「共享与同步」页里 Team 名字旁边写着浏览器服务是哪一档。"),
            .init(symbol: "desktopcomputer", text: "这些要电脑上的 cca 更新到 4.1.0-beta.4；在手机上换的，还要电脑给这台手机打开「允许远程管理」。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 54, date: "12 月 18 日", title: "浏览器配额满了在手机上也会说明原因", points: [
            .init(symbol: "lock.shield", text: "请电脑启动依赖账号专属浏览器的操作时，若这个账号未加入当前 Team 的独立浏览器 Profile 槽位或已超出免费配额，手机上会直接写出原因和调整办法。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 更新到 4.1.0 测试版后，账号专属浏览器默认改用 CCA-Chromium 内核、按账号固定硬件指纹，加入并激活 Team 后支持免口令导出导入与零知识云端同步。Team 的同步服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 53, date: "12 月 18 日", title: "选优先用哪个 Team 的中转", points: [
            .init(symbol: "arrow.triangle.swap", text: "一个节点只能经一个 Team 的中转连。电脑上账号的节点在几个 Team 里都要经中转连时，「共享与同步」页的「代理中转」里写明哪几个节点现在经别的 Team 的中转连；电脑允许远程管理时，点「优先用这个 Team 的中转」就能换过来。"),
            .init(symbol: "desktopcomputer", text: "这要电脑上的 cca 更新到 4.0.35：从这一版起，在电脑的终端里启动账号前会先问一次优先用哪个 Team 的；几台设备共用一个路由器时，也不再互相改掉对方的中转。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 52, date: "12 月 18 日", title: "在手机上换代理中转", points: [
            .init(symbol: "point.3.connected.trianglepath.dotted", text: "「共享与同步」页里每台电脑下面新加「代理中转」：电脑连不上账号的节点时，先连到 Team 定的中转再连过去。电脑允许远程管理时，可以在这里换中转、测延迟；走 Cloudflare 的还能请电脑测速、挑出优选 IP。"),
            .init(symbol: "desktopcomputer", text: "这要电脑上的 cca 更新到 4.0.34：从这一版起 Team 的管理员能定代理中转（Team 的节点、Cloudflare 加优选 IP、网络直连），Mac 上在「节点分流」页选。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 51, date: "12 月 18 日", title: "出口检测没成时写出原因", points: [
            .init(symbol: "network", text: "账号页的出口检测没成时，写出电脑上查到的原因，比如节点的服务器没有回应、路由器的端口连不上；提示里也带着这一句。"),
            .init(symbol: "desktopcomputer", text: "这要电脑上的 cca 更新到 4.0.33：从这一版起出口检测没成先再试一次；Mac 上同时开着两份 cca App 时，内置代理只由一份运行，不再互相停掉。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 50, date: "12 月 16 日", title: "在手机上备份、恢复电脑上的浏览器资料", points: [
            .init(symbol: "externaldrive", text: "账号页新加「浏览器资料」一节：电脑上这个账号的 Chrome 用的那一份资料和它的几份备份。电脑允许远程管理时，可以在这里请电脑备份一份，或者换成其中一份，换之前电脑上先自动备份现在的。"),
            .init(symbol: "desktopcomputer", text: "这些要电脑上的 cca 更新到 4.0.27：每个账号的 Chrome 从这一版起一直用同一份资料，换一台 Mac 时能加密导出、导入；折合金额也补上了 GPT-6.3 Astra 的标价。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 49, date: "12 月 16 日", title: "iPad 上分栏的终端四周也是黑底", points: [
            .init(symbol: "rectangle.split.2x1", text: "iPad 上分栏显示几个终端时，平时也是终端的黑底：几格之间、四周不再露出浅色的边，往下铺到屏幕边，和全屏时一样；导航栏照旧。"),
            .init(symbol: "desktopcomputer", text: "这是 App 自己的改动，电脑上的 cca、Team 的服务器都不用更新。电脑上的 cca 更新到 4.0.26 以后，Mac 上「远程会话」页的终端也贴着窗口边，不再留白边。"),
        ], art: "sessions"),
        ReleaseNote(n: 48, date: "12 月 13 日", title: "模型检测只在管理员设备上做", points: [
            .init(symbol: "brain.head.profile", text: "配对的电脑是 Team 的成员设备时，Team 给的账号不在那台电脑上检测，账号页的「模型检测」写着只在管理员设备上检测、结论经 Team 同步过来；排着队时写着在等哪一台设备。"),
            .init(symbol: "dollarsign.circle", text: "折合金额页里，几台电脑上名字一样的第三方 API 账号合成一行；经 Team 同步过来、配对的电脑上没有的，列在「不在列表里的账号」里。"),
            .init(symbol: "desktopcomputer", text: "这些要电脑上的 cca 更新到 4.0.25：从这一版起，同一个 Team 里一次只有一台设备检测，第三方 API 账号的折合金额经那台电脑加入的第一个 Team 同步。Team 的服务器不用更新。"),
        ], art: "stats"),
        ReleaseNote(n: 47, date: "12 月 13 日", title: "几台电脑上传的同一个账号只显示一次", points: [
            .init(symbol: "square.grid.2x2", text: "总览里，几台配对的电脑都上传了同一个账号时只显示一份：优先留两小时内更新过、正在用、登录着的那台电脑的；其他电脑下面写着另有几个账号在其他电脑下显示。小组件也一样。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 更新到 4.0.23 以后，Antigravity 向你提问时也会推「Antigravity 在问你」，写着问的是什么；Gemini 账号能在电脑上打开 Gemini 的 App 窗口。Team 的服务器不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 46, date: "12 月 11 日", title: "在手机上改电脑的会话限制", points: [
            .init(symbol: "hourglass", text: "电脑名字右边的「⋯」里新加「会话限制」：单账号同时运行的会话、同一账号两次启动的间隔、单账号和所有官方账号一段时间里最多启动几个，都能在手机上改，0 是不限。"),
            .init(symbol: "desktopcomputer", text: "这要电脑上的 cca 是 4.0.22，并且给这台手机打开了「允许远程管理」。电脑上的 cca 能按账号打开 Antigravity App 了，手机上 Gemini 账号写的「桌面 App」也改叫 Antigravity App；Team 的服务器不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 45, date: "12 月 11 日", title: "远程启动遇到账号会话满额时直接说清", points: [
            .init(symbol: "terminal", text: "在手机上新建会话时，选的 Claude、ChatGPT、Gemini 官方账号要是在电脑上已经开了 10 个会话，会直接提示已达上限，让你先结束几个或换一个账号再试。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 更新到 4.0.21 后对官方账号限制同时打开的会话数和连着新开的快慢（第三方 API 账号不限）；Team 的服务器不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 44, date: "12 月 10 日", title: "远程会话的终端拖起来更顺", points: [
            .init(symbol: "hand.draw", text: "手指拖动终端时先照屏幕最高的帧率走；一秒里漏了几帧，就自动降到稳定的每秒 60 帧，过一阵再试着升上去。iPad 分栏里两格同时拖，各算各的。"),
            .init(symbol: "gauge.with.dots.needle.50percent", text: "终端的菜单里新加「显示拖动统计」，默认关：写着上一次拖动平均每秒几帧、卡了几次，还能把「拖动帧率」固定成 60 或屏幕最高。"),
            .init(symbol: "desktopcomputer", text: "打的字不再在连接里攒一会儿才发。电脑上的 cca 更新到 4.0.20 以后，Claude Code 的会话每一帧都攒齐了再画，不再露出画了一半的屏幕。"),
        ], art: "sessions"),
        ReleaseNote(n: 43, date: "12 月 10 日", title: "看得到电脑上的多账号协作", points: [
            .init(symbol: "person.3", text: "电脑上用 cca swarm 开的协作，在会话列表里排成一组：领队在前，队员跟在后面，写着各自这一轮在干活、做完了还是在等你。调整会话的先后时，一次协作整组一起挪。"),
            .init(symbol: "list.bullet.rectangle", text: "领队那一行长按或者右滑有「看板」：派的活、每个队员的结果、判别器的建议都在上面，只能看。电脑的菜单里有「判别器」，能改哪类活先交给哪个模型。"),
            .init(symbol: "desktopcomputer", text: "远程启动的模板也能带上协作。这些要电脑上的 cca 是 4.0.19；看板和判别器还要那台电脑给这台手机打开「允许远程管理」。"),
        ], art: "sessions"),
        ReleaseNote(n: 42, date: "12 月 9 日", title: "远程会话的终端重画得更少", points: [
            .init(symbol: "keyboard", text: "终端的光标一动，不再让整页重新排版；Codex、Antigravity 的会话不再每一帧都把整个终端重画一遍。和 Mac 上的 App 一起改的。"),
            .init(symbol: "desktopcomputer", text: "这是手机上 App 自己的改动，电脑上的 cca 不用更新，接着哪一版的会话都一样。"),
        ], art: "sessions"),
        ReleaseNote(n: 41, date: "12 月 8 日", title: "终端上面写着会话在做什么", points: [
            .init(symbol: "text.alignleft", text: "接着的会话，终端上面那一行写着会话在做什么，就是会话的标题。以前只有 Claude Code 的会话有，现在 Codex、Antigravity 的也有，和会话列表里写的一样。"),
            .init(symbol: "desktopcomputer", text: "标题一变，上面那一行马上跟着换，这要电脑上的 cca 也是 4.0.15；还是旧版时照会话列表里的写。Claude Code 自己设的终端标题不再照搬，前面的星号也没了。"),
        ], art: "sessions"),
        ReleaseNote(n: 40, date: "12 月 8 日", title: "弹出的页面从按钮放大出来", points: [
            .init(symbol: "arrow.up.left.and.arrow.down.right", text: "配对、设置、新建会话从点的那个按钮放大出来，关的时候缩回去；弹出的页面角上换成系统的叉号和勾号，读屏念的和以前一样。"),
            .init(symbol: "rectangle.bottomthird.inset.filled", text: "往下滚时底下的标签栏缩小，往上滚又出来；浮着的提示让开标签栏、键盘和终端下面的按键条。"),
            .init(symbol: "accessibility", text: "开了「增强对比度」时淡的底色和细线深一些，开了「减弱动态效果」时不再有动画。Team 不再分配的账号，醒目的按钮换成「保留」；取消配对时另一个按钮写「保留配对」。电脑上的 cca 不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 39, date: "12 月 8 日", title: "第三方 API 账号也算折合金额", points: [
            .init(symbol: "dollarsign.circle", text: "折合金额页里，每种工具的官方账号后面列出有记录的第三方 API 账号，也算进合计；第三方 API 账号的账号页也多了「折合金额」一节。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 要更新到 4.0.13：从这一版起它才统计第三方 API 账号下的用量，只算那台电脑上的，点「刷新」也只请那台电脑统计。"),
        ], art: "stats"),
        ReleaseNote(n: 38, date: "12 月 7 日", title: "不弹键盘也按得到方向键", points: [
            .init(symbol: "keyboard", text: "远程会话的终端里，按键条现在一直在终端下面：不弹键盘也按得到方向键、Esc、Tab 和回车。看 Antigravity 的 /btw 这类要按 ↑ ↓ 翻的内容，不用先把键盘弹出来、盖住下半个屏幕。"),
            .init(symbol: "rectangle.bottomthird.inset.filled", text: "键盘没弹出来时按键条上多一个回车，选好了、打好了直接发出去。终端的菜单里有「一直显示按键条」，默认开着；关掉以后和以前一样，按键条跟着键盘出来。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 37, date: "12 月 7 日", title: "总览里看得到模型检测的结论", points: [
            .init(symbol: "brain.head.profile", text: "总览里每个账号的用量下面多了上次模型检测的结论：一个系列一句，像「Fable 正常 92%」「Opus 疑似降智 22%」，绿点是正常、红点是疑似降智；紧凑的列表里在状态下面。细节点进账号页看。"),
            .init(symbol: "desktopcomputer", text: "只放比出了结论的系列，没检测过的账号、登录有问题的账号没有这一句；电脑上的 cca 不用更新。"),
        ], art: "office"),
        ReleaseNote(n: 36, date: "12 月 6 日", title: "iPad 上打开远程会话也不再先弹键盘", points: [
            .init(symbol: "keyboard.chevron.compact.down", text: "iPad 上整个屏幕显示时（左边会话列表、右边终端）打开远程会话也不再自己弹出键盘、盖住下半个屏幕，点一下终端再弹；连着实体键盘时照旧直接打字。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 35, date: "12 月 6 日", title: "新建的远程会话也能直接连", points: [
            .init(symbol: "wifi", text: "在手机上新建的会话（远程启动），手机和电脑在同一个网络里时也直接连接，不经服务器中转；以前要等列表刷新、重新点进去才直接连。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 是 4.0.2 以上就行。"),
        ], art: "sessions"),
        ReleaseNote(n: 34, date: "12 月 6 日", title: "iPad 分屏时打开远程会话不再先弹键盘", points: [
            .init(symbol: "keyboard.chevron.compact.down", text: "iPad 分屏、侧拉、在台前调度里开小窗时，打开远程会话不再自己弹出键盘、占掉大半个窗口，点一下终端再弹；整个屏幕显示时照旧一打开就弹，连着实体键盘时照旧直接打字。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 33, date: "12 月 6 日", title: "翻看远程会话更跟手，同一网络里直接连", points: [
            .init(symbol: "hand.draw", text: "远程启动的 Claude Code、Codex 会话改用普通屏幕：上下滑动在手机上直接翻，不用等服务器来回；能往回翻的行数从 500 加到 5000 行，接入时之前的输出照当时的宽度显示。"),
            .init(symbol: "wifi", text: "手机和电脑在同一个网络里时直接连接，不经服务器中转（第一次会问能否连接本地网络上的设备），终端的菜单里写着「局域网直连」或「经服务器中转」；电脑名字右边的「⋯」里可以改这两项。要电脑上的 cca 更新到 4.0.2。"),
        ], art: "sessions"),
        ReleaseNote(n: 32, date: "12 月 6 日", title: "模型检测跳过套餐里没有的模型", points: [
            .init(symbol: "brain.head.profile", text: "账号的套餐里没有的模型不再检测（像 Claude 的 Pro 用 Fable 要另外付费），写着「账号用不了这个模型」和原因；有效的回答不到三份时也写出比例，颜色照结论：正常是绿色、疑似降智是红色。"),
            .init(symbol: "desktopcomputer", text: "回复是空的不再算有效的回答；要电脑上的 cca 更新到 4.0.1。"),
        ], art: "office"),
        ReleaseNote(n: 31, date: "12 月 6 日", title: "重新打开时不再被换回上次的终端", points: [
            .init(symbol: "hand.tap", text: "App 在后台被系统关掉以后再打开，会接回上次正看着的终端；如果你先点了通知、小组件或者一个会话，就打开你点的那个，不再过一会儿被换成上次的终端。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 30, date: "12 月 6 日", title: "滑动远程终端时画面不再自己往回退", points: [
            .init(symbol: "hand.draw", text: "在 Claude Code、Codex 的远程会话里上下滑动终端，手指还按着时画面不再自己往最新的内容那边退几行：网络慢一下、程序画得慢时，已经滑到的地方先停着，内容到了再补上。"),
            .init(symbol: "keyboard", text: "每个会话头一次滑、键盘弹出或收起以后头一次滑时也一样，不再先往回跳一两行。电脑上的 cca 不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 29, date: "12 月 5 日", title: "滑动远程终端不再中途顿一下", points: [
            .init(symbol: "hand.draw", text: "在 Claude Code、Codex 的远程会话里上下滑动终端，画面不再滑到一半顿一下：照手指的速度和网络的快慢提前多翻几行，还没传过来的几行先空着，到了就补上。"),
            .init(symbol: "scope", text: "松手后停在手指停下的那一行：网络卡一下、少翻了一格时会自己纠正。电脑上的 cca 不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 28, date: "12 月 5 日", title: "模型检测显示比例，阈值可以自己调", points: [
            .init(symbol: "percent", text: "模型检测改说「疑似降智」：结论后面写着回答像要的模型的比例，不到阈值就算疑似降智；阈值在电脑名字右边的「⋯」里按 Claude、ChatGPT、Gemini 分别改，默认 60%。"),
            .init(symbol: "desktopcomputer", text: "要电脑上的 cca 更新到 3.9.20，改阈值还要那台电脑允许远程管理；电脑上一次只检测一个账号，几个账号排队一个一个测。"),
        ], art: "office"),
        ReleaseNote(n: 27, date: "12 月 5 日", title: "模型检测每天自动做两次，检测完不留对话", points: [
            .init(symbol: "clock.arrow.circlepath", text: "模型检测每天 6 点、18 点以后由电脑各自动做一次；同一个账号 2 小时内只能检测一次，账号页写着上次在哪台电脑上检测、几点以后可以再测。"),
            .init(symbol: "desktopcomputer", text: "检测时问的题问完就删掉，不再出现在会话用量里；要电脑上的 cca 更新到 3.9.19。"),
        ], art: "office"),
        ReleaseNote(n: 26, date: "12 月 5 日", title: "Team 不再分配的账号可以直接删除", points: [
            .init(symbol: "trash", text: "Team 不再分配电脑上原本就有的账号时，账号页名字下面那一块改成「保留」和「删除…」：删除和电脑上的 cca rm 一样，会退出登录、删掉登录凭证和浏览器资料，删除前在手机上确认。"),
            .init(symbol: "desktopcomputer", text: "要电脑上的 cca 更新到 3.9.18，还要那台电脑允许远程管理；没更新的电脑上仍是「移出账号列表」。"),
        ], art: "office"),
        ReleaseNote(n: 25, date: "12 月 5 日", title: "账号页能查模型有没有「降智」", points: [
            .init(symbol: "brain.head.profile", text: "账号页多了「模型检测」：给旗舰、次旗舰模型（Claude 的 Fable、Opus，ChatGPT 的 Astra、Sol，Gemini 的 Carbon、Neon）各出三道题，看回复像不像那个模型，有没有被悄悄换成更弱的。"),
            .init(symbol: "desktopcomputer", text: "点「检测模型」由电脑去做，一个账号要几分钟、会用掉一点额度；要电脑上的 cca 更新到 3.9.17，还要那台电脑允许远程管理。"),
        ], art: "office"),
        ReleaseNote(n: 24, date: "12 月 5 日", title: "滑动远程终端更跟手", points: [
            .init(symbol: "hand.draw", text: "上下滑动远程会话的终端，画面跟着手指走，高刷屏上每秒 120 帧；松手后带惯性滑一段再停下，滑到头会拉过头再弹回。"),
            .init(symbol: "terminal", text: "Claude Code 的全屏界面不再一下跳好几行、要等一下才动，less、man 这类自己翻页的程序也一样。电脑上的 cca 不用更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 23, date: "12 月 4 日", title: "折合金额的合计不再重复算，只算经 cca 登录的账号", points: [
            .init(symbol: "dollarsign.circle", text: "电脑经几个 Team 和这台手机配对时，它的「不在列表里的账号」「无法识别账号」和会话用量里认不出账号的会话只算一份，合计不再偏多。"),
            .init(symbol: "questionmark.circle", text: "「无法识别账号」照旧单独列在最下面，写「未计入合计」，不再算进合计。"),
            .init(symbol: "desktopcomputer", text: "「不在列表里的账号」只算经 cca 登录的（删掉的、收起来的），直接在 Claude Code、Codex、Antigravity 里登录的不算：要电脑上的 cca 更新到 3.9.13，没更新的电脑照以前的算。"),
        ], art: "stats"),
        ReleaseNote(n: 22, date: "12 月 4 日", title: "删掉的账号在别的设备上的用量也算进合计", points: [
            .init(symbol: "dollarsign.circle", text: "折合金额页「不在列表里的账号」也算上它们在 Team 里别的设备上的用量（以前经 Team 同步过、后来电脑上删掉或收起来的账号），同一个账号在同一台设备上的只算一次；选一台设备时那台用过的也列出来。"),
            .init(symbol: "desktopcomputer", text: "要电脑上的 cca 更新到 3.9.11，没更新的电脑照以前的算。"),
        ], art: "stats"),
        ReleaseNote(n: 21, date: "12 月 4 日", title: "远程会话的终端按 Ctrl+C 就能关掉", points: [
            .init(symbol: "keyboard", text: "只看的、正在接、断开了、结束了的终端，用外接键盘或者键盘上面那一排的 Ctrl 按 Ctrl+C 就关掉它（iPad 分栏里拿掉那一格），会话在电脑上照常运行。"),
            .init(symbol: "terminal", text: "能操作、接着的终端照旧把 Ctrl+C 送给 Claude Code、Codex、Antigravity。"),
        ], art: "sessions"),
        ReleaseNote(n: 20, date: "12 月 4 日", title: "删掉的账号、无法识别账号的用量也算进折合金额的合计", points: [
            .init(symbol: "dollarsign.circle", text: "折合金额页的合计也算上电脑上不在账号列表里的账号（删掉的、收起来的、不经 cca 登录的）和无法识别账号的用量：前者列在各组最后一行「不在列表里的账号」，后者单独列在最下面。"),
            .init(symbol: "desktopcomputer", text: "要电脑上的 cca 更新到 3.9.8，没更新的电脑照以前的算。"),
        ], art: "stats"),
        ReleaseNote(n: 19, date: "12 月 4 日", title: "电脑上自己设置过的状态栏照你的", points: [
            .init(symbol: "ellipsis.circle", text: "那台电脑名字右边的「⋯」里，「在状态栏里显示本次金额、上下文和额度」管电脑上 cca 启动的会话；你在电脑上自己设置过状态栏的工具不加，照你的。"),
            .init(symbol: "desktopcomputer", text: "要电脑上的 cca 更新到 3.9.7，之后启动的会话才照这个。"),
        ]),
        ReleaseNote(n: 18, date: "12 月 3 日", title: "Team 不再给的账号能在手机上收起或留着，iPad 分栏能对调两格", points: [
            .init(symbol: "person.crop.circle.badge.questionmark", text: "Team 不再给电脑上原本就有的账号时，账号页名字下面多一块：点「收起来」或「留着」，由电脑去做；收起来的登录还留着，Team 再给时不用重新登录。"),
            .init(symbol: "list.number", text: "Team 给的账号照 Team 的列表排在一起，默认的别名照排第几编号，加、去掉账号后跟着重新编号；总览、账号页照电脑上的先后。"),
            .init(symbol: "rectangle.split.2x1", text: "iPad 分栏里按住一格的标题拖到另一格上，两格对调；每一格的菜单里也能往前、往后挪一格。"),
            .init(symbol: "desktopcomputer", text: "前两样要电脑上的 cca 更新到 3.9.6，收起来、留着还要那台电脑允许远程管理。"),
        ], art: "office"),
        ReleaseNote(n: 17, date: "12 月 3 日", title: "远程会话能贴图片、起别名，会话用量能按金额排", points: [
            .init(symbol: "photo.on.rectangle", text: "接着远程会话时能贴图片：剪贴板里是图片时点「粘贴」，或者把图片拖进终端；Claude Code、Codex、Antigravity 都收得到。"),
            .init(symbol: "pencil", text: "长按会话选「重命名…」给它起个别名：电脑、Mac App、手机上都显示这个名字，会话结束后就没了。"),
            .init(symbol: "arrow.up.arrow.down", text: "「会话用量」页能选「按时间」「按金额」，按金额是近 14 天花得最多的会话在前。"),
            .init(symbol: "desktopcomputer", text: "这几样都要电脑上的 cca 更新到 3.9.5；贴图片、起别名只对更新后新开的会话有效。"),
        ], art: "sessions"),
        ReleaseNote(n: 16, date: "12 月 3 日", title: "远程会话写出每个会话在做什么", points: [
            .init(symbol: "text.bubble", text: "远程会话列表里，名字下面写着这个会话在做什么：Claude Code、Codex、Antigravity 给会话起的标题，/rename 改的也算。"),
            .init(symbol: "desktopcomputer", text: "要电脑上的 cca 更新到 3.9.4，只对更新后新开的会话有效；标题变了，手机上最多晚十来秒更新。"),
        ], art: "sessions"),
        ReleaseNote(n: 15, date: "12 月 2 日", title: "全屏看会话铺满屏幕，账号的时区跟出口", points: [
            .init(symbol: "arrow.up.left.and.arrow.down.right", text: "全屏看远程会话时，会话照手机、iPad 的整个屏幕排，铺得满；iPad 分栏里每一格照自己的大小。"),
            .init(symbol: "clock", text: "电脑允许远程管理时，账号页「网络出口」下面多了「时区跟出口」：开着时电脑打开这个账号的浏览器和 App 用出口所在地的时区。"),
            .init(symbol: "desktopcomputer", text: "这两样都要电脑上的 cca 更新到 3.9.3；全屏铺满只对更新后新开的会话有效，这时电脑上启动会话的终端会画乱，在那边打一个键就恢复。"),
        ], art: "sessions"),
        ReleaseNote(n: 14, date: "12 月 2 日", title: "折合金额按模型写出 token", points: [
            .init(symbol: "number", text: "折合金额页最下面「按模型」的每一行也写出输入、输出的 token（几个账号加起来的），和那一行的金额是同一段时间：按天看近 30 天，按周看近 12 周。"),
            .init(symbol: "desktopcomputer", text: "电脑上的 cca 更新到 3.9.2 后，在设备菜单里只看一台设备时，按模型的每一行也写 token。"),
            .init(symbol: "dollarsign.circle", text: "电脑上的 cca 更新到 3.9.2 后，正在用的 Antigravity 账号后面也写着这次花了多少。"),
        ], art: "stats"),
        ReleaseNote(n: 13, date: "12 月 2 日", title: "程序叫回 Antigravity，更多会话认得出账号", points: [
            .init(symbol: "textformat", text: "说电脑上终端里的程序时写回 Claude Code、Codex、Antigravity：会话用量按这三个分开列，远程会话页的说明也这样写；账号、额度照旧叫 Claude、ChatGPT、Gemini。"),
            .init(symbol: "bell", text: "电脑上的 cca 更新到 3.9.1 后，Antigravity 会话的通知写「Antigravity 做完了」「Antigravity 在等你」。"),
            .init(symbol: "dollarsign.circle", text: "电脑上的 cca 更新到 3.9.1 后，一起开的几个 Antigravity 会话也认得出账号，以前算进「无法识别账号」的大多回到各账号上。"),
            .init(symbol: "play.rectangle", text: "电脑上的 cca 更新到 3.9.1 后，远程启动的模板不再分 Team：经哪个 Team 配对的手机都看得到。"),
        ], art: "sessions"),
        ReleaseNote(n: 12, date: "12 月 2 日", title: "Antigravity 改叫 Gemini", points: [
            .init(symbol: "textformat", text: "三种工具叫 Claude、ChatGPT、Gemini：总览、账号页、用量统计、折合金额、会话用量和小组件里都换成了新名字。"),
            .init(symbol: "bell", text: "额度用完、恢复的通知副标题也照这个叫法写，像「工作 · Claude」。"),
            .init(symbol: "arrow.down.circle", text: "只是换了叫法，会话和账号都照旧；电脑上的 cca 更新到 3.9.0 后，Gemini 会话的「做完了」「在等你」也这样叫。"),
        ]),
        ReleaseNote(n: 11, date: "12 月 2 日", title: "终端能全屏显示，会话用量单独一页", points: [
            .init(symbol: "arrow.up.left.and.arrow.down.right", text: "终端页右上角菜单里的「全屏显示」（接着键盘时按 ⌘⏎）：导航栏、状态栏收起来，终端铺满屏幕，屏幕边上留着「收起键盘」「退出全屏」两个小按钮。"),
            .init(symbol: "rectangle.split.2x1", text: "iPad 分栏里点右上角的按钮，几格终端一起铺满，右上角那一格的标题栏里点「退出全屏」；返回、换页、断开最后一个终端时也退出全屏。"),
            .init(symbol: "list.bullet.rectangle", text: "折合金额页上「最近的会话」换成了「会话用量」一行，点进去单独一页：各台电脑的会话按 Claude、ChatGPT、Antigravity 分开列。"),
            .init(symbol: "arrow.down.circle", text: "电脑上的 cca 更新到 3.8.14 后，每种工具各列得出最近 20 个会话（以前几种工具一共 20 个）。"),
        ], art: "sessions"),
        ReleaseNote(n: 10, date: "12 月 1 日", title: "看得出电脑上的 cca 是不是私有版", points: [
            .init(symbol: "lock.shield", text: "电脑上的 cca 换成私有版后（版本号多一段，像 3.8.13.1），设置里那台电脑的版本后面写着「私有版」；有新的私有版时，账号页里提示「cca 有新的私有版」。"),
            .init(symbol: "key", text: "私有版收不到更新时（电脑上存着的 GitHub 令牌过期了、被撤销了，或者还没有令牌），账号页里多一条橙色的提示：在电脑上的 cca App 的设置里重新输入令牌，或者换回公开版。"),
            .init(symbol: "desktopcomputer", text: "只有换成私有版的电脑（cca 3.8.13 起能换）才这样标，用公开版的电脑和以前一样。"),
        ]),
        ReleaseNote(n: 9, date: "12 月 1 日", title: "看得到这次花了多少和最近的会话", points: [
            .init(symbol: "dollarsign.circle", text: "电脑上正在用的账号，后面写着这次花了多少（比如「终端里 2 个会话，已 12 分钟，本次 $3.42」）；远程会话列表里每个会话也写着。"),
            .init(symbol: "list.bullet.rectangle", text: "折合金额页最下面多了「最近的会话」：近 14 天各台电脑上每个会话折合多少、用了哪些模型，点开看细节。"),
            .init(symbol: "number", text: "账号页的「折合金额」写出本周至今用了多少 token（输入、输出、缓存读、缓存写），按模型的每一行也有。"),
            .init(symbol: "ellipsis.circle", text: "那台电脑名字右边的「⋯」里，能打开或关掉状态栏里的本次金额，还能换 Codex 自动审查按哪个模型估算（默认 GPT-6 Luna）。"),
            .init(symbol: "arrow.down.circle", text: "电脑上的 cca 要更新到 3.8.12 才有这些，更新后折合金额补上了漏掉的用量，总金额会比以前大一些；「⋯」里的两项还要那台电脑允许远程管理。"),
        ], art: "stats"),
        ReleaseNote(n: 8, date: "11 月 30 日", title: "账号的别名能改回 Team 给的", points: [
            .init(symbol: "arrow.uturn.backward", text: "账号页名字右边的笔里多了「恢复默认别名」：在电脑上改过别名的 Team 账号，能改回 Team 给的；几个 Team 都给了别名时选用哪个，以后跟着它改。"),
            .init(symbol: "ellipsis.circle", text: "那台电脑名字右边的「⋯」里有「恢复默认别名…」，这台手机看得到的账号一起改回：先问优先用哪个 Team 的，再照电脑列出的要改的那几个问一次，点了「改回」才改。"),
            .init(symbol: "arrow.down.circle", text: "电脑上的 cca 要更新到 3.8.6，并为这台手机打开「允许远程管理」才有这些。"),
        ], art: "office"),
        ReleaseNote(n: 7, date: "11 月 29 日", title: "离开终端就自动断开", points: [
            .init(symbol: "arrow.uturn.backward", text: "从终端返回列表时自动断开，会话仍在电脑上运行，再点它就能接回；会话列表顶上不再列「已打开的终端」，底下的「远程会话」也不再标着接着几个。"),
            .init(symbol: "rectangle.split.2x1", text: "iPad 上右边显示的几个终端就是接着的那几个：换掉或断开一格、换到别的页时都会断开。"),
            .init(symbol: "moon.zzz", text: "切到别的 App、锁屏不算离开：回来时还是那个终端，照样接着。"),
        ], art: "sessions"),
        ReleaseNote(n: 6, date: "11 月 29 日", title: "终端里的快捷键一点就按，总览能换成紧凑的样子", points: [
            .init(symbol: "keyboard", text: "终端页键盘上面那一排重新排过：左边 Esc、Ctrl，右边方向键（按住连发），中间左右划得动：⇧Tab、换行、Tab 和几个要切到符号键盘才有的字。"),
            .init(symbol: "command", text: "点那一排的 ⌘，列出这个会话的工具（Claude Code、Codex、Antigravity）常用的快捷键，点一下就按；终端页右上角的菜单里也有，不弹键盘也能按。"),
            .init(symbol: "return", text: "「换行」只换行、不发出去；接上键盘时 ⇧⏎ 也是换行，⌘. 当 Esc 用（iPad 的妙控键盘没有 Esc 键）。"),
            .init(symbol: "list.bullet.rectangle", text: "总览右上角的菜单里能换成紧凑的样子：每个账号一行，头像、状态和用量都在，和 Mac 上的一样。"),
            .init(symbol: "arrow.triangle.2.circlepath", text: "切到别的 App、再切回 cca 时，接着的会话不再断开重新接（电脑上的 cca 也要更新到 3.8.1）；被系统关掉以后再打开，接回原来看着的终端。"),
            .init(symbol: "checkmark.circle", text: "筛选的菜单不再是蓝的，底下的「总览」不再显示红色的数字；电脑上的 cca 更新到 3.8.1 后，不再误说它没装 Claude App。"),
        ], art: "sessions"),
        ReleaseNote(n: 5, date: "11 月 29 日", title: "远程管理电脑、iPad 分栏、主屏幕小组件", points: [
            .init(symbol: "lock.open", text: "电脑上的 cca App 在「远程会话」里为这台手机打开「允许远程管理」后，手机上就能请那台电脑做下面这几样。"),
            .init(symbol: "ellipsis.circle", text: "总览和远程会话里那台电脑名字右边的「⋯」：刷新用量、统计折合金额、调整账号的顺序、打开或关闭远程会话。"),
            .init(symbol: "pencil", text: "账号页里能改别名、刷新这个账号的用量；ChatGPT 的账号还能重置额度，重置前先问你，和电脑上问的一样。"),
            .init(symbol: "arrow.down.circle", text: "电脑上的 cca 要更新到 3.8.0-beta.7 以后才有；做完了底下会浮出一句，用量和账号过几秒更新。"),
            .init(symbol: "rectangle.split.2x1", text: "iPad 上「远程会话」分成两栏：左边是会话列表，右边同时显示一到四个终端；接上键盘可以用 ⌘R 刷新、⇧⌘] / ⇧⌘[ 换终端、⌘1～⌘5 换页。"),
            .init(symbol: "widget.small", text: "新的小组件「账号额度」：主屏幕和锁屏上一眼看到各个账号在用、空闲还是额度用完，5 小时和本周用了多少；显示的是 App 上次取到的，点一下打开那个账号。"),
        ], art: "office"),
        ReleaseNote(n: 4, date: "11 月 28 日", title: "折合金额和 Mac 上的一样全", points: [
            .init(symbol: "desktopcomputer", text: "折合金额页和账号页都能选看哪台设备：所有设备加起来，或者只看其中一台用掉的。"),
            .init(symbol: "chart.bar.xaxis", text: "用过多台设备的账号，每台设备一行，各有一张小图；合计那一块多了缓存命中率和按模型的金额。"),
            .init(symbol: "list.number", text: "按模型的每一行写出请求数和缓存命中率，点一根柱子能看到那一项的请求数；没有公开价格的模型也列出来。"),
            .init(symbol: "questionmark.circle", text: "认不出是哪个账号的用量单独列在最下面「无法识别账号」，不计入合计。"),
            .init(symbol: "arrow.down.circle", text: "电脑上的 cca 也要更新到 3.8.0-beta.5 以后才有这些；电脑更新以后，还没更新的手机 App 读不到它的账号。"),
        ], art: "stats"),
        ReleaseNote(n: 3, date: "11 月 28 日", title: "Antigravity 也有每周用量", points: [
            .init(symbol: "chart.bar.xaxis", text: "Antigravity 的账号页每组额度一张「每周用量」的图（比如「每周用量 · Gemini 模型」），和 Mac 上的一样。"),
            .init(symbol: "list.bullet.rectangle", text: "「用量统计」里也列 Antigravity 的账号：每组额度一行，名字下面写着是哪一组。"),
            .init(symbol: "arrow.down.circle", text: "电脑上的 cca 也要更新（3.8.0-beta.3 起）：它每次查用量时记下每组这一周用了多少，满一周后才有柱子。"),
        ], art: "stats"),
        ReleaseNote(n: 2, date: "11 月 28 日", title: "账号的问题、电脑上的提示和 Mac 上的一样", points: [
            .init(symbol: "exclamationmark.triangle", text: "总览和账号页照 Mac 说账号的问题和下一步：出口有问题、端口无法连接、节点选错了；还能按 Team 筛。"),
            .init(symbol: "desktopcomputer", text: "电脑上 cca App 页顶的提示手机上也有：cca 有新版本、账号表或共享设置有问题、刷新用量要你同意或者没成功、内置代理停了。"),
            .init(symbol: "pause.circle", text: "电脑睡着了、会话被挂起时说「无响应」，和离线分开（Team 的服务器更新后才有）。"),
            .init(symbol: "book", text: "有了新手教程和各页顶上的「这一页怎么看」，设置里能再看。"),
            .init(symbol: "text.bubble", text: "没能接入、新建或结束会话时，底下浮出一句提示，开着旁白时会读出来。"),
        ], art: "office"),
        ReleaseNote(n: 1, date: "11 月 28 日", title: "照 Mac 上的 App 改：账号页标出状态，能同时接着几个会话", points: [
            .init(symbol: "person.text.rectangle", text: "账号页名字下面标出工具、套餐和登录状态，再下面一句话说下一步怎么做；底下的标签用数字标出要处理的账号、开着的终端。"),
            .init(symbol: "rectangle.stack", text: "能同时接着几个会话（最多 8 个），在会话列表顶上或终端页的菜单里切换；菜单里也能改成只看或可以操作。"),
            .init(symbol: "plus.rectangle.on.rectangle", text: "会话列表里就能结束远程新建的会话；账号页里能直接用这个账号新建会话。"),
        ], art: "sessions"),
    ]

    /// 打开时给哪几条（最新的在前）、记作看过哪一条（和 Mac App 的 WhatsNew.onLaunch 一个规矩）：总是记下最新的那一条；新手教程还没看过的
    /// 不给（教程里都讲了）；一条都没看过的（从有「更新了什么」以前的版本更新上来的）只给最新的那一条；看过的给比它新的
    static func onLaunch(tutorialDone: Bool, lastSeen: Int?, notes: [ReleaseNote] = all) -> (show: [ReleaseNote], seen: Int?) {
        guard let latest = notes.map(\.n).max() else { return ([], nil) }
        let seen = (lastSeen.map { latest > $0 } ?? true) ? latest : nil
        guard tutorialDone else { return ([], seen) }
        let show = notes.filter { n in lastSeen.map { n.n > $0 } ?? (n.n == latest) }
        return (show.sorted { $0.n > $1.n }, seen)
    }

    /// 设置里的「更新说明」：都给（最新的在前）
    static var history: [ReleaseNote] { all.sorted { $0.n > $1.n } }
}
