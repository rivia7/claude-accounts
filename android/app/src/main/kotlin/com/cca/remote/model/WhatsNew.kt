package com.cca.remote.model

import com.cca.remote.ui.Glyph

// Android 上 cca App 的「更新了什么」（Mac App 的 WhatsNew，CcaKit；iPhone 的照编号 n 认先后，这边和 Mac 一样照版本号）：App 改了的那一版一条，
// 最新的在前；升级后第一次打开时给没看过的（Guide.startIfNeeded），设置里的「更新说明」能再看。
// version 写 cca 的 ANDROID_APP（App 改了的那一版，正式版的号）：发布时 App 改过、ANDROID_APP 改成了这一版，就在最前面加一条；
// tests/android_kit.rs 查最前面那一条就是 ANDROID_APP，没写回归不过、发不了（docs/dev/android.md「新手引导」）。
// 写的时候顺便看看新手教程（ui/Guide.kt 的 TutorialCard）要不要跟着改。界面上的文字照实说，不用办公室、员工这类比喻

/** 卡片上的小图（新手教程的一步、更新说明的一张；ui/Guide.kt 的 CardArtView 照它画，iPhone 的 TutorialCard.Art） */
enum class CardArt { Pair, Office, Stats, Sessions, Notify, Logo }

/** 卡片上带图标的一条要点 */
data class CardPoint(val glyph: Glyph, val text: String)

/** 一个版本的更新说明：标题和几条带图标的要点，卡片上那幅小图 */
data class ReleaseNote(val version: String, val title: String, val points: List<CardPoint>, val art: CardArt = CardArt.Logo)

object WhatsNew {
    /** 最新的在前 */
    val all: List<ReleaseNote> = listOf(
        ReleaseNote(
            version = "4.2.9",
            title = "定时任务：到点自动开会话",
            points = listOf(
                CardPoint(Glyph.Clock, "「远程会话」页顶上多了「定时任务」：写好一句话、选好时间，到点那台电脑自己开一个会话去做。推荐的任务有 17 个，选一个改改就能用。"),
                CardPoint(Glyph.People, "账号可以自动挑：先用额度快重置的、订阅快到期的，再用剩得最多的，基础套餐不用。每次都会用掉账号的额度。"),
                CardPoint(Glyph.Branch, "项目在 git 仓库里的，改动放在单独的分支里。在手机上看它说了什么，决定合并还是不要，也能接进那个会话接着说。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 要更新到 4.2.9，允许这台手机远程管理；新建、修改、运行还要允许远程启动。Team 的服务器不用更新。"),
                CardPoint(Glyph.PersonMinus, "多账号协作去掉了：会话列表里不再有「协作」那一组，设了协作的模板照普通会话启动。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.2.8",
            title = "新建会话时再选项目，字号调大也写得全",
            points = listOf(
                CardPoint(Glyph.Folder, "模板不用写文件夹了：启动时从那台电脑的授权目录里挑一个项目，最近用过的在前，也能按名字找。"),
                CardPoint(Glyph.Terminal, "续接以前的会话，电脑上不用先打开开关了：能操作那台电脑的手机都行。"),
                CardPoint(Glyph.TextLeft, "系统的字号调大以后，各页和小组件里的名字、目录、简介放不下就换行，或者写到下面，不再缩成「…」。"),
                CardPoint(Glyph.Computer, "前两样要电脑上的 cca 更新到 4.2.8；选项目还要先在电脑的 cca App 里添加授权目录。Team 的服务器不用更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.2.7",
            title = "/btw、评审的窗口能用手指拖了，评审的账号在会话里就能换",
            points = listOf(
                CardPoint(Glyph.HandTap, "远程会话里，/btw 的面板、评审的窗口能用手指拖着翻了，不用再一下一下按方向键。Codex 的记录、/diff，Antigravity 展开的 /btw 也一样。"),
                CardPoint(Glyph.People, "评审的账号在会话里就能换：Claude Code 输入 /reviewer --account，用方向键选；Codex、Antigravity 一句话开头写 +换评审。那台电脑上同一种工具的会话都跟着换。"),
                CardPoint(Glyph.Computer, "/btw 现在就能拖。换账号、拖评审的窗口，要电脑上的 cca 更新到 4.2.7，再新启动会话。Team 的服务器不用更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.2.6",
            title = "续接以前的会话：用原来的账号接着做",
            points = listOf(
                CardPoint(Glyph.Terminal, "「会话与评审」里以前的会话，在手机上也能接着做：展开一个，点「续接」，那台电脑就在原来的文件夹里、用原来的账号打开它，手机接入它的终端。"),
                CardPoint(Glyph.People, "原来的账号用不了的，先选一个；用得了的也能换一个，或者带上并行评审。评审导图的卡片上也有「续接」。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 更新到 4.2.6，再给这台手机打开「允许续接会话」（做法写在设置里）。Team 的服务器不用更新。"),
                CardPoint(Glyph.Info, "还开着的会话不能续接：在「远程会话」里接入它，或者先在电脑上关掉。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.2.5",
            title = "把一个远程会话共享给别人，Team 外面的人只能看",
            points = listOf(
                CardPoint(Glyph.People, "会话的菜单里多了「共享…」：给 Team 里的设备，只能看或者能操作；给 Team 外面的人一个链接、二维码，只能看。那台电脑要允许这台手机远程管理。"),
                CardPoint(Glyph.Qr, "别人共享给你的会话：在配对那一页扫对方的二维码，或者粘贴链接，不用加入 Team。打开后在「共享给你的」一组里。"),
                CardPoint(Glyph.LockShield, "链接 10 分钟内有效，只能一台设备打开；对方看不到别的会话。随时能停止共享；到时间、会话结束都会自己停。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 要更新到 4.2.5，之后新启动的会话才能共享；Team 的服务器也要更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.2.4",
            title = "Team 的入口：连不上服务器的设备，换一条路照样同步",
            points = listOf(
                CardPoint(Glyph.Server, "Team 的服务器可以有入口了：另一台机器上只转发连接的小程序。手机连不上服务器、连得上入口时，经它照样看账号、接远程会话。"),
                CardPoint(Glyph.LockShield, "入口看不到内容，加密的另一头还是服务器。它的地址由配对的二维码和配对的电脑带给手机，不用自己填；有几个时手机自己挑连得上的。"),
                CardPoint(Glyph.People, "「共享与同步」里每台电脑多一行：这个 Team 有几个入口，那台电脑现在是直接连接服务器，还是经哪个入口连接。手机自己经入口连着时，设置里那台电脑下面也写着。"),
                CardPoint(Glyph.Computer, "添加入口要在电脑上做（创建这个 Team 的那台）。电脑上的 cca 要更新到 4.2.4，Team 的服务器也要更新才认得入口；没有入口的 Team 和以前一样。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.2.1",
            title = "看 Gemini 账号实际回答的是不是你选的模型",
            points = listOf(
                CardPoint(Glyph.Table, "Gemini 账号的账号页多了「实际模型」：Antigravity 的每次请求（命令行和 App 里的都算），你选的模型和服务器报的、实际回答的模型是否一致，列出近 30 天各有几次。"),
                CardPoint(Glyph.Equal, "结论有一致、变体、不一致三种：变体是名称比选的模型多出几段的版本，多半是灰度、试验中的。只比对模型名：名称一致不代表没有「降智」，那个用「模型检测」查。"),
                CardPoint(Glyph.PersonQuestion, "Antigravity App 里的请求、不经 cca 直接运行 agy 的请求，认不出是哪个账号的，单独列在「无法识别账号」里。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 更新到 4.2.1 才有这一节，看的是那台电脑上的记录。更新以后，那台电脑的折合金额会从头重算一遍，Gemini 的变体照原来的模型估算（金额前面写「≈」）。Team 的服务器不用更新。"),
            ),
            art = CardArt.Stats,
        ),
        ReleaseNote(
            version = "4.2.0",
            title = "并行评审做到一半也评，长提示显示完整",
            points = listOf(
                CardPoint(Glyph.Bubble, "打开了并行评审的会话，一轮做很久时不用等到最后：大约每隔 15 到 45 分钟，改过东西就评一次；查了 10 分钟以上才动手改的，刚动手时先评它打算怎么做。"),
                CardPoint(Glyph.Bell, "评审有意见时，这台手机会收到通知。点开那个会话，在终端上面选「交给 …」或者「不交」。"),
                CardPoint(Glyph.CheckCircle, "底下浮出的长提示显示完整了，按字数停 5 到 15 秒，点一下马上收起。"),
                CardPoint(Glyph.Computer, "中途评审和它的通知要电脑上的 cca 更新到 4.2.0，之后新启动的会话才有。Team 的服务器不用更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.1.32",
            title = "Team 的设备共用查到的额度，没登录的账号也看得到",
            points = listOf(
                CardPoint(Glyph.CloudSync, "Team 里哪台电脑查到了 Claude、ChatGPT、Gemini 账号的额度，就自动同步给其他电脑。没登录这个账号的电脑上，也看得到用了多少、什么时候重置。"),
                CardPoint(Glyph.Clock, "账号页写着多久以前、在哪台电脑上查的。没登录的账号点「刷新用量」（要允许这台手机远程管理），是从 Team 拿最近查到的那一份。"),
                CardPoint(Glyph.Computer, "几台电脑上的 cca 都要更新到 4.1.32。只同步 Team 给的账号，自己加的账号和第三方 API 账号不同步。Team 的服务器不用更新。"),
            ),
            art = CardArt.Stats,
        ),
        ReleaseNote(
            version = "4.1.31",
            title = "看每个 Claude 账号触发过几次 SafeGuard",
            points = listOf(
                CardPoint(Glyph.Hand, "Claude 觉得内容有风险时会拦下回复，这就是触发了 SafeGuard。「账号风控」里新加了「SafeGuard」，看每个 Claude 账号今天、本周、本月和历史各触发过几次。"),
                CardPoint(Glyph.Hourglass, "触发得越频繁，建议停得越久：第一次 15 分钟，每多一次翻一倍，最多 24 小时。会推送通知，不想收就在设置里关掉「额度、SafeGuard 通知」。只是提醒，不会拦住你。"),
                CardPoint(Glyph.CheckCircle, "刚接上会话的那一下，敲的键、贴的图、点的「结束会话」不再丢。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 更新到 4.1.31，才看得到次数、收得到通知。Team 的服务器不用更新。"),
            ),
            art = CardArt.Stats,
        ),
        ReleaseNote(
            version = "4.1.28",
            title = "新建会话时，可以打开并行评审",
            points = listOf(
                CardPoint(Glyph.Bubble, "「新建会话」里多了「并行评审」：打开后，这个会话每做完一轮，就请电脑上选好的评审账号看一遍。默认关着，只对这一次启动的会话生效。"),
                CardPoint(Glyph.CheckCircle, "选好评审账号，不再让所有新会话都评审，启动时打开了的才评。以前选好的账号和模型都还在，正在评审的会话照旧。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 更新到 4.1.28，并且选好了评审账号，才有这个开关。Team 的服务器不用更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.1.26",
            title = "「Claude 墓碑」和总览更流畅",
            points = listOf(
                CardPoint(Glyph.Gauge, "「Claude 墓碑」、总览和别的几页滚动更顺，停着不动时也更省 CPU；打开终端、配对这些整页时，盖在下面的动画会停下来。样子没变。"),
                CardPoint(Glyph.People, "给账号标的套餐、来源，现在只传给账号所属的 Team；设备多的 Team，别的设备的记录也能收全了。"),
                CardPoint(Glyph.Hand, "Team 不再分配、你保留下来的账号，封号记录和来源不再传给那个 Team。"),
                CardPoint(Glyph.Computer, "更流畅只要更新手机的 App；后面两样是电脑上改的，要电脑上的 cca 更新到 4.1.26。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.25",
            title = "总览里直接看账号风控",
            points = listOf(
                CardPoint(Glyph.LockShield, "总览里每台电脑的名字下面多了一行「账号风控」，点进去看风险评分和「Claude 墓碑」。原来藏在「⋯」里。"),
                CardPoint(Glyph.Hand, "启动前检查风险改成默认关闭：从手机上启动会话，不再因为共用出口这些先问你。Claude 账号照样评分，已封号的仍然启动不了。要它先问，在「账号风控」里打开。"),
                CardPoint(Glyph.People, "电脑上删掉的 Claude 账号，认不出来自哪个 Team 的，能选「属于哪个 Team」，选好就把封号记录和标记同步给那个 Team 的设备。"),
                CardPoint(Glyph.Computer, "默认关闭、选 Team 要电脑上的 cca 更新到 4.1.25，改设置还要允许这台手机远程管理。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.24",
            title = "「Claude 墓碑」换成了一张夜景，还能标记套餐和来源",
            points = listOf(
                CardPoint(Glyph.Sparkles, "「账号风控」里「Claude 墓碑」的最上面换成了一张夜景：坡沿是存活率，有账号被封就低一级；一块碑是一个被封的账号，花得越多碑越大；一盏灯是一个在用的账号。点一下看是哪个账号。"),
                CardPoint(Glyph.Pencil, "每个账号下面有两个小标签，点一下就能标记套餐（Pro、Max、Ultra）和来源（自养、外采），标错了能改、能清掉。在用的账号，套餐照官方的写，看不出来的才要标。"),
                CardPoint(Glyph.Grid, "新加「分组对比」：按套餐、按来源分开看存活率、被封前用了多久、平均每个花了多少。点一组，整页只看它。"),
                CardPoint(Glyph.Computer, "标记和分组对比要电脑上的 cca 更新到 4.1.24，标记还要允许这台手机远程管理。Team 的服务器不用更新。"),
            ),
            art = CardArt.Stats,
        ),
        ReleaseNote(
            version = "4.1.23",
            title = "「Claude 墓碑」和「所有账号的浏览器」换了地方",
            points = listOf(
                CardPoint(Glyph.LockShield, "「Claude 墓碑」并进了「账号风控」：在总览页点电脑名字右边的「⋯」，打开「账号风控」，在上面切换「风险检测」和「Claude 墓碑」，上次看的哪一个会记住。"),
                CardPoint(Glyph.Globe, "「所有账号的浏览器」从总览页的「⋯」移到了「共享与同步」页，在那台电脑下面。账号页「浏览器」一节的「更多」里照样能打开。"),
                CardPoint(Glyph.Computer, "只是换了地方，内容和操作都和以前一样。电脑上的 cca、Team 的服务器都不用为它更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.22",
            title = "在手机上看 Claude 账号一般能用多久，哪些被封了",
            points = listOf(
                CardPoint(Glyph.ChartBar, "电脑名字右边的「⋯」里新加「Claude 墓碑」：用满 48 小时、7 天、14 天、30 天还没被封的 Claude 账号各占多少，哪些被封了，被封前用了多久、花了多少。"),
                CardPoint(Glyph.CheckCircle, "封没封以你标记的为准：账号被封了，在它的页面上点「标记为已封号…」，这里就会算上，标错了能撤销。以前标记过的也都在。"),
                CardPoint(Glyph.Archive, "移出或删除的账号单独列出来，不算封号。其中有被封了的，点那一行的「标记为已封号…」补上：只算进这一页的统计，不影响现在在用的账号。"),
                CardPoint(Glyph.Computer, "这些要电脑上的 cca 更新到 4.1.22，标记和撤销还要允许这台手机远程管理。Team 的服务器不用更新。"),
            ),
            art = CardArt.Stats,
        ),
        ReleaseNote(
            version = "4.1.21",
            title = "账号风控默认只检测 Claude 账号，说法也好懂了",
            points = listOf(
                CardPoint(Glyph.LockShield, "ChatGPT、Gemini 账号默认不再检测：不评分，远程启动前也不检查。Claude 账号照旧。已封号的账号和它用过的出口，三种账号都照样不能用。"),
                CardPoint(Glyph.Sliders, "想检测的，在电脑名字右边的「⋯」→「账号风控」里打开那一组的「检测」。原来的「风控拦截策略」现在叫「账号风控设置」。"),
                CardPoint(Glyph.Bubble, "「账号风控」里的文字重写了一遍：出了什么事、为什么要紧、建议怎么做，都用大白话说，建议里也不再写命令。"),
                CardPoint(Glyph.Computer, "这些要电脑上的 cca 更新到 4.1.21，开关「检测」还要允许这台手机远程管理。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.19",
            title = "在手机上看账号风控，Claude 的会话限制分开设",
            points = listOf(
                CardPoint(Glyph.LockShield, "电脑名字右边的「⋯」里新加「账号风控」：每个官方账号的风险分和原因，同一种工具里哪些账号关联太深。账号页也有「账号风控」一节。风险高的，总览和小组件上会标出来。"),
                CardPoint(Glyph.HandTap, "远程启动时，碰上两个账号共用节点、别的电脑正在用同一个账号这些情况，手机上先问你要不要照样启动。不想被问，在「⋯」的「账号风控设置」里关掉。"),
                CardPoint(Glyph.Hourglass, "「⋯」里的「会话限制」分成两组，Claude 的一组，ChatGPT、Gemini 的一组，各改各的。Claude 的默认更严：一个账号同时最多 5 个会话，以前是 10 个。"),
                CardPoint(Glyph.Computer, "这些要电脑上的 cca 更新到 4.1.19，改设置、确认封号还要允许这台手机远程管理。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.17",
            title = "用真实硬件的浏览器，只写「真实硬件」",
            points = listOf(
                CardPoint(Glyph.Globe, "账号页、「所有账号的浏览器」页、选机型的第一项：用电脑自己的真实硬件的，名字只写「真实硬件」，后面不再带括号。好在哪写在选机型时的说明里：和那台电脑上的 Chrome 一样，最少被要求做人机验证。"),
                CardPoint(Glyph.CloudSync, "电脑上还没登录过的账号，浏览器一开始就用云端的资料，云端没有备份的才从头登录。别的电脑存的新一份有时换不上，也修好了。这两样要电脑上的 cca 更新到 4.1.17。"),
                CardPoint(Glyph.Computer, "手机的 App 这一版只改了说法，电脑上的 cca 不更新也能用。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.16",
            title = "用真实硬件的浏览器，只写「真实硬件（过验证）」",
            points = listOf(
                CardPoint(Glyph.Globe, "账号页「浏览器」一节、「所有账号的浏览器」那一页：用电脑自己的真实硬件的账号，只写「真实硬件（过验证）」，不再写那台电脑的芯片和系统。指定了机型的照旧写机型、芯片和系统。"),
                CardPoint(Glyph.Brain, "模型检测：Team 的账号在一台电脑上检测完，别的电脑几分钟里就看得到结论，手机上每台电脑写的也跟着换。这要那几台电脑上的 cca 都更新到 4.1.16。"),
                CardPoint(Glyph.Computer, "手机的 App 这一版只改了说法，电脑上的 cca 不更新也能用。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.14",
            title = "写明浏览器用的是电脑自己的真实硬件",
            points = listOf(
                CardPoint(Glyph.Globe, "账号页「浏览器」一节：用真实硬件的账号，和 Team 定的一致、不一致，或者还没打开过，都写明「过验证」、用的是电脑自己的真实硬件。以前只说和 Team 定的一不一致。"),
                CardPoint(Glyph.CloudSync, "独立浏览器的登录有时存不上云端、要重新登录，是电脑上的 cca 的问题，4.1.14 修好了。电脑更新以后点「立即同步」，没存上的就能存上去。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 要更新到 4.1.14。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.12",
            title = "在手机上只同步一个账号的浏览器",
            points = listOf(
                CardPoint(Glyph.CloudSync, "账号页「浏览器」的「更多」里新加「立即同步」：请电脑现在就把这一个账号的浏览器和云端同步一遍。「所有账号的浏览器」页里，每个账号的「更多」里也有。"),
                CardPoint(Glyph.Server, "「更多」里的「备份」改叫「在电脑上备份」：这一份只存在电脑上，云端没有。"),
                CardPoint(Glyph.Computer, "「立即同步」要电脑上的 cca 更新到 4.1.12，还要允许这台手机远程管理。从这一版起，Team 改过哪些账号用独立浏览器以后，电脑也照样能存到云端、从云端取回。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.8",
            title = "并行评审的默认模型换了",
            points = listOf(
                CardPoint(Glyph.CheckCircle, "并行评审里没有自己选过模型的：Gemini 账号默认换成 Gemini 4 Neon（xhigh），Claude 账号的思考强度默认改成 xhigh。在电脑名字右边「⋯」的「并行评审」里能换。"),
                CardPoint(Glyph.Computer, "这要电脑上的 cca 更新到 4.1.8。手机的 App 只跟着改了演示模式里的默认模型，别的和上一版一样。Team 的服务器不用更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.1.6",
            title = "在手机上定评审的意见交不交，浏览器默认过验证",
            points = listOf(
                CardPoint(Glyph.HandTap, "接着 Codex、Antigravity 的会话时，评审有意见等着定的，终端上面一排「交给 …」「不交」（Claude Code 的会话照旧按 1、2）。三种工具的会话，终端的「⋯」里都有「评审从头开始」。"),
                CardPoint(Glyph.CheckCircle, "电脑名字右边「⋯」的「并行评审」里，Claude Code、Codex、Antigravity 的会话各选一个评审；「会话与评审」的评审导图顶上写着并行评审怎么用。"),
                CardPoint(Glyph.Globe, "账号页「浏览器」的「机型和系统…」第一项是「真实硬件（过验证）」，现在默认就是它：网站看到的是那台电脑真实的硬件和系统，和它上面的 Chrome 一样。"),
                CardPoint(Glyph.Computer, "这些要电脑上的 cca 更新到 4.1.6：已经在用的账号，浏览器下次在电脑上打开时也换成真实硬件，网站可能要重新验证登录。Team 的服务器不用更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.1.5",
            title = "「所有账号的浏览器」页写出还没换上的新一版",
            points = listOf(
                CardPoint(Glyph.Board, "「所有账号的浏览器」页里，Team 换了新的一版、电脑上还没换上的账号，那一行先写一句「换了新的一版（…），下次打开时换上」，和账号页的一样。"),
                CardPoint(Glyph.Globe, "经远程管理改了「机型和系统…」以后，电脑上这个账号的浏览器没开着的当场换上，页上马上就是新的那一台；开着的、别的电脑下次打开时换上。"),
                CardPoint(Glyph.Computer, "这些要电脑上的 cca 更新到 4.1.5。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.3",
            title = "浏览器能选的 Mac 换成跑分前 50 款",
            points = listOf(
                CardPoint(Glyph.Globe, "账号页「浏览器」一节「更多」里的「机型和系统…」和「所有账号的浏览器」页，能选的机型换成 Geekbench 单核排行前 50 的 Mac，写着 GPU 的核数；macOS 只给最近 3 年里用的人多的版本。以前定下的机型不在里面的，下次在电脑上打开时换成最接近的一款，网站可能要重新验证登录。"),
                CardPoint(Glyph.Computer, "这些要电脑上的 cca 更新到 4.1.3，用同一个账号的几台电脑都要更新。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.2",
            title = "「会话与评审」看评审导图，浏览器能全部同步",
            points = listOf(
                CardPoint(Glyph.CheckCircle, "折合金额页的「会话用量」改成「会话与评审」：每个会话写着内容简介，「评审导图」看各台电脑上最近哪个会话请谁评过、结果怎样。电脑名字右边「⋯」的「并行评审」里还能换评审用的模型和思考强度。"),
                CardPoint(Glyph.Cloud, "「所有账号的浏览器」页顶上分成「全部备份」「全部同步」：Team 给的账号只由建 Team 的那台电脑在云端另存备份，别的电脑只同步。「机型和系统…」默认用最新的 macOS。"),
                CardPoint(Glyph.Computer, "这些要电脑上的 cca 更新到 4.1.2。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.1",
            title = "一页看电脑上所有账号的浏览器",
            points = listOf(
                CardPoint(Glyph.Board, "电脑名字右边的「⋯」、账号页「浏览器」一节的「更多」里新加「所有账号的浏览器」：每个账号的浏览器是什么样的电脑、上次备份，行上直接改机型和系统、开关自动同步，「全部备份并同步」一次备份所有账号。改的、备份的要电脑允许这台手机远程管理。"),
                CardPoint(Glyph.Cloud, "账号页「浏览器」一节写着网站看到的电脑是哪一版 macOS；有云端备份的，上次备份下面写着自动同步开着没有、上次为什么没存上。"),
                CardPoint(Glyph.Computer, "这些要电脑上的 cca 更新到 4.1.1：从这一版起，有云端备份的账号，浏览器用完自动存到云端，另一台 Mac 打开前先换上最新的一份，两台同时用过的以管理员的设备为准。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.1.0",
            title = "在手机上换评审的账号，指定浏览器的机型和系统",
            points = listOf(
                CardPoint(Glyph.CheckCircle, "电脑名字右边的「⋯」里新加「并行评审」：电脑上的 Claude Code 每做完一轮，请选定的 ChatGPT 或 Gemini 账号把这一轮看一遍，有问题的显示在会话里。在这里换账号、关掉；每一轮的对话会发给那个账号的服务商，用它的额度。"),
                CardPoint(Glyph.Globe, "账号页的「浏览器」只留两行：用的是哪个浏览器、上次备份；别的都在「更多」里：备份、恢复，给这个账号指定机型和 macOS 版本，开关自动更新内核。启用了独立浏览器的，写网站看到的是什么样的电脑，和 Team 给它定的配置不一样时会写出来，点一下就能换；没启用的写「Google Chrome」，就是电脑上的那一个，个数不限。"),
                CardPoint(Glyph.ClockAlert, "账号页的「时区跟出口」下面，写着电脑上这个账号的浏览器、App 和出口所在地哪里对不上：时区还是语言。打开开关，之后打开的就用出口所在地的时区。"),
                CardPoint(Glyph.People, "每个 Team 有一块牌子，看颜色就知道浏览器服务是哪一档：Free 灰、Pro 蓝、Max 紫、Ultra 彩色。账号页、远程会话、远程启动里都有；「共享与同步」页里还写着这个 Team 是你创建的，还是你是管理员、成员，给几个账号用了、什么时候到期。"),
                CardPoint(Glyph.Computer, "这些要电脑上的 cca 更新到 4.1.0：从这一版起，能在电脑上给账号启用独立浏览器（CCA-Chromium），免费版不用注册，能给 3 个账号用；云端备份付费的套餐才有；打开账号的浏览器、App 以前先比对时区、语言和出口，对不上的先问。在手机上换的，还要电脑给这台手机打开「允许远程管理」。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.0.35",
            title = "选优先用哪个 Team 的中转",
            points = listOf(
                CardPoint(Glyph.Swap, "一个节点只能经一个 Team 的中转连。电脑上账号的节点在几个 Team 里都要经中转连时，「共享与同步」页的「代理中转」里写明哪几个节点现在经别的 Team 的中转连；电脑允许远程管理时，点「优先用这个 Team 的中转」就能换过来。"),
                CardPoint(Glyph.Computer, "这要电脑上的 cca 更新到 4.0.35：从这一版起，在电脑的终端里启动账号前会先问一次优先用哪个 Team 的；几台设备共用一个路由器时，也不再互相改掉对方的中转。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.0.34",
            title = "在手机上换代理中转",
            points = listOf(
                CardPoint(Glyph.Server, "「共享与同步」页里每台电脑下面新加「代理中转」：电脑连不上账号的节点时，先连到 Team 定的中转再连过去。电脑允许远程管理时，可以在这里换中转、测延迟；走 Cloudflare 的还能请电脑测速、挑出优选 IP。"),
                CardPoint(Glyph.Computer, "这要电脑上的 cca 更新到 4.0.34：从这一版起 Team 的管理员能定代理中转（Team 的节点、Cloudflare 加优选 IP、网络直连），Mac 上在「节点分流」页选。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.0.33",
            title = "出口检测没成时写出原因",
            points = listOf(
                CardPoint(Glyph.Wifi, "账号页的出口检测没成时，写出电脑上查到的原因，比如节点的服务器没有回应、路由器的端口连不上；提示里也带着这一句。"),
                CardPoint(Glyph.Computer, "这要电脑上的 cca 更新到 4.0.33：从这一版起出口检测没成先再试一次；Mac 上同时开着两份 cca App 时，内置代理只由一份运行，不再互相停掉。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.0.27",
            title = "在手机上备份、恢复电脑上的浏览器资料",
            points = listOf(
                CardPoint(Glyph.Server, "账号页新加「浏览器资料」一节：电脑上这个账号的 Chrome 用的那一份资料和它的几份备份。电脑允许远程管理时，可以在这里请电脑备份一份，或者换成其中一份，换之前电脑上先自动备份现在的。"),
                CardPoint(Glyph.Computer, "这些要电脑上的 cca 更新到 4.0.27：每个账号的 Chrome 从这一版起一直用同一份资料，换一台 Mac 时能加密导出、导入；折合金额也补上了 GPT-6.3 Astra 的标价。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.0.26",
            title = "平板上分栏的终端四周也是黑底",
            points = listOf(
                CardPoint(Glyph.Split, "Android 平板、展开的折叠屏上分栏显示几个终端时，平时也是终端的黑底：几格之间、四周不再露出浅色的边，和全屏时一样；顶上一栏照旧。"),
                CardPoint(Glyph.Computer, "这是 App 自己的改动，电脑上的 cca、Team 的服务器都不用更新。电脑上的 cca 更新到 4.0.26 以后，Mac 上「远程会话」页的终端也贴着窗口边，不再留白边。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.0.25",
            title = "模型检测只在管理员设备上做",
            points = listOf(
                CardPoint(Glyph.Brain, "配对的电脑是 Team 的成员设备时，Team 给的账号不在那台电脑上检测，账号页的「模型检测」写着只在管理员设备上检测、结论经 Team 同步过来；排着队时写着在等哪一台设备。"),
                CardPoint(Glyph.Dollar, "折合金额页里，几台电脑上名字一样的第三方 API 账号合成一行；经 Team 同步过来、配对的电脑上没有的，列在「不在列表里的账号」里。"),
                CardPoint(Glyph.Computer, "这些要电脑上的 cca 更新到 4.0.25：从这一版起，同一个 Team 里一次只有一台设备检测，第三方 API 账号的折合金额经那台电脑加入的第一个 Team 同步。Team 的服务器不用更新。"),
            ),
            art = CardArt.Stats,
        ),
        ReleaseNote(
            version = "4.0.23",
            title = "几台电脑上传的同一个账号只显示一次",
            points = listOf(
                CardPoint(Glyph.Grid, "总览里，几台配对的电脑都上传了同一个账号时只显示一份：优先留两小时内更新过、正在用、登录着的那台电脑的；其他电脑下面写着另有几个账号在其他电脑下显示。小组件也一样。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 更新到 4.0.23 以后，Antigravity 向你提问时也会推「Antigravity 在问你」，写着问的是什么；Gemini 账号能在电脑上打开 Gemini 的 App 窗口。Team 的服务器不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.0.22",
            title = "在手机上改电脑的会话限制",
            points = listOf(
                CardPoint(Glyph.Hourglass, "电脑名字右边的「⋯」里新加「会话限制」：单账号同时运行的会话、同一账号两次启动的间隔、单账号和所有官方账号一段时间里最多启动几个，都能在手机上改，0 是不限。"),
                CardPoint(Glyph.Computer, "这要电脑上的 cca 是 4.0.22，并且给这台手机打开了「允许远程管理」。电脑上的 cca 能按账号打开 Antigravity App 了，手机上 Gemini 账号写的「桌面 App」也改叫 Antigravity App；Team 的服务器不用更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.0.21",
            title = "远程启动遇到账号会话满额时直接说清",
            points = listOf(
                CardPoint(Glyph.Terminal, "在手机上新建会话时，选的 Claude、ChatGPT、Gemini 官方账号要是在电脑上已经开了 10 个会话，会直接提示已达上限，让你先结束几个或换一个账号再试。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 更新到 4.0.21 后对官方账号限制同时打开的会话数和连着新开的快慢（第三方 API 账号不限）；Team 的服务器不用更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.0.20",
            title = "远程会话的终端拖起来更顺",
            points = listOf(
                CardPoint(Glyph.HandTap, "手指拖动终端时先照屏幕最高的帧率走；一秒里漏了几帧，就自动降到稳定的每秒 60 帧，过一阵再试着升上去。平板分栏里两格同时拖，各算各的。"),
                CardPoint(Glyph.Gauge, "终端的菜单里新加「显示拖动统计」，默认关：写着上一次拖动平均每秒几帧、卡了几次，还能把「拖动帧率」固定成 60 或屏幕最高。"),
                CardPoint(Glyph.Terminal, "终端攒齐一帧再画，不再露出画了一半的屏幕：Codex、Antigravity 的会话现在就这样，电脑上的 cca 更新到 4.0.20 以后 Claude Code 的会话也一样。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.0.19",
            title = "看得到电脑上的多账号协作",
            points = listOf(
                CardPoint(Glyph.People, "电脑上用 cca swarm 开的协作，在会话列表里排成一组：领队在前，队员跟在后面，写着各自这一轮在干活、做完了还是在等你。调整会话的先后时，一次协作整组一起挪。"),
                CardPoint(Glyph.Board, "领队那一行长按或者右滑有「看板」：派的活、每个队员的结果、判别器的建议都在上面，只能看。电脑的菜单里有「判别器」，能改哪类活先交给哪个模型。"),
                CardPoint(Glyph.Computer, "远程启动的模板也能带上协作。这些要电脑上的 cca 是 4.0.19；看板和判别器还要那台电脑给这台手机打开「允许远程管理」。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.0.15",
            title = "终端上面写着会话在做什么",
            points = listOf(
                CardPoint(Glyph.TextLeft, "接着的会话，终端上面那一行写着会话在做什么，就是会话的标题。以前只有 Claude Code 的会话有，现在 Codex、Antigravity 的也有，和会话列表里写的一样。"),
                CardPoint(Glyph.Computer, "标题一变，上面那一行马上跟着换，这要电脑上的 cca 也是 4.0.15；还是旧版时照会话列表里的写。Claude Code 自己设的终端标题不再照搬，前面的星号也没了。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.0.14",
            title = "醒目的按钮换成「保留」",
            points = listOf(
                CardPoint(Glyph.PersonMinus, "账号页「Team 不再分配这个账号」那一块：能删除时醒目的按钮是「保留」，「删除…」是红字、点了先问；还不能删除时醒目的是「移出账号列表」。"),
                CardPoint(Glyph.Computer, "取消配对时，另一个按钮写「保留配对」，不再是只差一个字的「不取消」。电脑上的 cca 不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.0.13",
            title = "第三方 API 账号也算折合金额",
            points = listOf(
                CardPoint(Glyph.Dollar, "折合金额页里，每种工具的官方账号后面列出有记录的第三方 API 账号，也算进合计；第三方 API 账号的账号页也多了「折合金额」一节。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 要更新到 4.0.13：从这一版起它才统计第三方 API 账号下的用量，只算那台电脑上的，点「刷新」也只请那台电脑统计。"),
            ),
            art = CardArt.Stats,
        ),
        ReleaseNote(
            version = "4.0.9",
            title = "不弹键盘也按得到方向键",
            points = listOf(
                CardPoint(Glyph.Keyboard, "远程会话的终端里，按键条现在一直在终端下面：不弹键盘也按得到方向键、Esc、Tab 和回车。看 Antigravity 的 /btw 这类要按 ↑ ↓ 翻的内容，不用先把键盘弹出来、盖住下半个屏幕。"),
                CardPoint(Glyph.BarBottom, "键盘没弹出来时按键条上多一个回车，选好了、打好了直接发出去。终端的菜单里有「一直显示按键条」，默认开着；关掉以后和以前一样，按键条跟着键盘出来。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 不用更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.0.8",
            title = "总览里看得到模型检测的结论",
            points = listOf(
                CardPoint(Glyph.Brain, "总览里每个账号的用量下面多了上次模型检测的结论：一个系列一句，像「Fable 正常 92%」「Opus 疑似降智 22%」，绿点是正常、红点是疑似降智；紧凑的列表里在状态下面。细节点进账号页看。"),
                CardPoint(Glyph.Computer, "只放比出了结论的系列，没检测过的账号、登录有问题的账号没有这一句；电脑上的 cca 不用更新。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.0.5",
            title = "平板、折叠屏上打开远程会话不再先弹键盘",
            points = listOf(
                CardPoint(Glyph.KeyboardDown, "平板、展开的折叠屏上（整个屏幕显示时也是，横着竖着都一样）打开远程会话不再自己弹出键盘、盖住下半个屏幕，点一下终端再弹；手机上照旧一打开就弹，连着实体键盘时照旧直接打字。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 不用更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.0.4",
            title = "新建的远程会话也能直接连",
            points = listOf(
                CardPoint(Glyph.Wifi, "在手机上新建的会话（远程启动），手机和电脑在同一个网络里时也直接连接，不经服务器中转；以前要等列表刷新、重新点进去才直接连。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 是 4.0.2 以上就行。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.0.3",
            title = "分屏时打开远程会话不再先弹键盘",
            points = listOf(
                CardPoint(Glyph.KeyboardDown, "分屏、开小窗时（像折叠屏上左右分屏）打开远程会话，不再自己弹出键盘、占掉大半个窗口，点一下终端再弹；整个屏幕显示时照旧一打开就弹，连着实体键盘时照旧直接打字。"),
                CardPoint(Glyph.Computer, "电脑上的 cca 不用更新。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.0.2",
            title = "翻看远程会话更跟手，同一网络里直接连",
            points = listOf(
                CardPoint(Glyph.TextLeft, "远程启动的 Claude Code、Codex 会话改用普通屏幕：上下滑动在手机上直接翻，不用等服务器来回；能往回翻的行数从 500 加到 5000 行，接入时之前的输出照当时的宽度显示。"),
                CardPoint(Glyph.Wifi, "手机和电脑在同一个网络里时直接连接，不经服务器中转（Android 17 起第一次会问能否连接本地网络上的设备），终端的菜单里写着「局域网直连」或「经服务器中转」；电脑名字右边的「⋯」里可以改这两项。要电脑上的 cca 更新到 4.0.2。"),
            ),
            art = CardArt.Sessions,
        ),
        ReleaseNote(
            version = "4.0.1",
            title = "模型检测跳过套餐里没有的模型",
            points = listOf(
                CardPoint(Glyph.Brain, "账号的套餐里没有的模型不再检测（像 Claude 的 Pro 用 Fable 要另外付费），写着「账号用不了这个模型」和原因；有效的回答不到三份时也写出比例，颜色照结论：正常是绿色、疑似降智是红色。"),
                CardPoint(Glyph.Computer, "回复是空的不再算有效的回答；要电脑上的 cca 更新到 4.0.1。"),
            ),
            art = CardArt.Office,
        ),
        ReleaseNote(
            version = "4.0.0",
            title = "Android 版的第一版",
            points = listOf(
                CardPoint(Glyph.Grid, "和 iPhone 版一样的五页：总览、用量统计、折合金额、远程会话、共享与同步；和电脑上的 cca 配对一次（扫电脑上的二维码）就能看。"),
                CardPoint(Glyph.Terminal, "在手机上接着用电脑上的 Claude Code、Codex、Antigravity：点一个会话接入，可以操作，也可以只看；平板上右边能同时显示几个终端。"),
                CardPoint(Glyph.Bell, "会话做完了、在等你时会通知你，账号的额度用完、恢复时也会通知；经 Team 的服务器直接推送，不用 Google 的推送服务（Team 的服务器要更新到 4.0.0）。"),
                CardPoint(Glyph.Window, "桌面上可以放「账号额度」小组件，不打开 App 也能看各个账号的额度。"),
            ),
        ),
    )

    /** 打开 App 时给哪几条（show，最新的在前）、要记下看到了哪一版（seen；null 是不改） */
    data class Launch(val show: List<ReleaseNote>, val seen: String?)

    /**
     * 打开 App 时（Guide.startIfNeeded；和 Mac App 的 WhatsNew.onLaunch 一个规矩）：比上次看到的那一版新就记下现在这一版；新手教程还没看过的
     * 不给（教程里都讲了）；给比上次看到的新、不比现在新的那几条，不知道上次看到哪一版（没记下、认不出）只给现在这一版的；没升级、降级了不给也不改。
     * current 是 App 的版本号（versionName：cca 的 VERSION，App 没改的版本也带着新的号），各条的是 App 改了的那一版：照先后比，不要正好相等
     */
    fun onLaunch(tutorialDone: Boolean, lastSeen: String?, current: String, notes: List<ReleaseNote> = all): Launch {
        val cur = AppVersion.of(current) ?: return Launch(emptyList(), null)
        val floor = lastSeen?.let { AppVersion.of(it) }
        val seen = if (floor == null || cur > floor) current else null
        if (!tutorialDone) return Launch(emptyList(), seen)
        val show = notes.filter { n ->
            val v = AppVersion.of(n.version)
            v != null && v <= cur && (if (floor != null) v > floor else v == cur)
        }
        return Launch(show, seen)
    }

    /** 设置里的「更新说明」：不比现在新的都给（最新的在前） */
    fun history(current: String, notes: List<ReleaseNote> = all): List<ReleaseNote> {
        val cur = AppVersion.of(current) ?: return notes
        return notes.filter { n -> AppVersion.of(n.version)?.let { it <= cur } ?: false }
    }
}
