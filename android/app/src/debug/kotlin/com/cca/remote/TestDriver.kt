package com.cca.remote

import android.app.Activity
import android.appwidget.AppWidgetManager
import androidx.activity.ComponentActivity
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.os.Build
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.os.SystemClock
import android.util.Log
import android.view.PixelCopy
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.Attachment
import com.cca.remote.kit.HostCemetery
import com.cca.remote.kit.Json
import com.cca.remote.kit.LaunchAccount
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.NoteCard
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.RemoteClient
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.ScheduleFate
import com.cca.remote.kit.ScheduleTask
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.Shortcuts
import com.cca.remote.kit.jsonObject
import com.cca.remote.kit.nowEpoch
import com.cca.remote.kit.random
import com.cca.remote.kit.utf8
import com.cca.remote.model.AccountLayout
import com.cca.remote.model.AccountRef
import com.cca.remote.model.AccountShelf
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.BrowserPickTarget
import com.cca.remote.model.CostScope
import com.cca.remote.model.CostSessionOrder
import com.cca.remote.model.DemoShares
import com.cca.remote.model.FileStore
import com.cca.remote.model.GlanceSnapshot
import com.cca.remote.model.GlanceStore
import com.cca.remote.model.KeyCommand
import com.cca.remote.model.PageRoute
import com.cca.remote.model.KeystoreBox
import com.cca.remote.model.LaunchTarget
import com.cca.remote.model.NoteShown
import com.cca.remote.model.PairPhase
import com.cca.remote.model.PastSession
import com.cca.remote.model.RemoteMode
import com.cca.remote.model.ReorderTarget
import com.cca.remote.model.RiskMode
import com.cca.remote.model.ScheduleDraft
import com.cca.remote.model.ScheduleRunPage
import com.cca.remote.model.SessionsMode
import com.cca.remote.model.TerminalSession
import com.cca.remote.model.Tip
import com.cca.remote.model.Toast
import com.cca.remote.model.hostedAccounts
import com.cca.remote.ui.KeyBarKeys
import com.cca.remote.ui.ScrollTarget
import com.cca.remote.ui.TermView
import com.cca.remote.ui.Texts
import com.cca.remote.ui.copyText
import com.cca.remote.ui.glideSpy
import com.cca.remote.ui.tap
import com.cca.remote.widget.AccountsWidgetReceiver
import com.cca.remote.widget.WidgetGallery
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.MainScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import java.io.File
import java.lang.ref.WeakReference
import java.security.KeyStore
import kotlin.coroutines.resume
import kotlin.math.roundToLong

/**
 * 只在调试版里（发布版的那一份在 src/release，什么都不做）：android/box.sh 截图、tests/android_kit.rs 的 in_the_emulator 用 am start 带的参数
 * 让 App 自己摆好界面、走一遍（不点界面），结果一行一行打到 logcat（标签 cca-test）：
 * - --es run 记号：先说一句 run 记号，读 logcat 的从这一句往后认（不靠清掉 logcat：有的系统上 logcat -c 时不时清不掉）
 * - --ez demo true：进演示模式；--es screen pair|pair-confirm|pair-done|pair-failed|sorting|sessions|settings|licenses：摆出那一页
 *   （sorting 是会话列表在排序，sessions 是不在排序：都换到底下的「远程会话」）；terminal|terminal-full|terminal-view|terminal-keys：（演示模式里）
 *   接入第一台电脑的会话，terminal-full 再全屏显示，terminal-view 接的是只让看的那个，terminal-keys 再收起键盘（按键条留在终端下面、多一个回车），
 *   等演示的输出放完 → terminal ready；deck|deck-full|deck-keys：（平板分栏）最多两格，接入各台电脑能接的头两个会话（后接的那一格是正在用的），
 *   deck-full 再全屏显示，deck-keys 换到能打字的那一格、收起键盘（按键条在几格下面）→ terminal ready（不够宽是 terminal fail narrow）
 * - --es screen accounts|account|account-cost|account-fp|account-actual|stats|cost|cost-sessions|cost-sessions-usd|review-map|sharing（照 iPhone 的 -screen）：换到底下那一页
 *   （accounts 是总览，account 是总览里推进去的一个账号，account-cost 是从折合金额页点进去的那一个，account-fp 是同一页滚到「模型检测」，account-actual 是滚到「实际模型」，
 *   cost-sessions 是折合金额页上点进去的「会话与评审」、展开一个，cost-sessions-usd 是同一页按金额排，review-map 是同一页的评审导图、点开一个评审）
 *   → screen ready（找不到那个账号是 screen fail no_account）。另带 --es tool 工具、--es plan 套餐、--es team outside|team:名字、
 *   --es layout compact：总览看哪个工具的、只看哪种套餐、按 Team 筛、紧凑的样子；--ez days true：折合金额按天看；--es scope d:设备编号：
 *   只看一台设备；--ei account 第几个（从 0 数，各台电脑的账号接着数）：哪个账号。带了 --es screen 时这几样没写的照默认（上次记下的不算）
 * - --es screen widgets|widgets-more（照 iPhone 的 -screen）：照小组件的尺寸画的几个小组件（widget/WidgetGallery，演示模式的账号照写给小组件的
 *   那一套算）→ screen ready
 * - --es screen tutorial|whatsnew（照 iPhone 的 -screen）：总览上面盖着新手教程（--ei step 第几步，从 0 数）、更新说明 → screen ready；
 *   --es tips off：各页顶上的提示卡片都关掉（演示模式里只记在内存里）。带参数打开的 App 都不自己弹新手教程、更新了什么（Guide.automatic）
 * - --es name 名字：这台手机的名称（配对时告诉电脑）
 * - --es update 版本：当成配对的电脑说了 App 有这个新版本（会话列表上面的提示条、设置的「关于」里的那一行；截图用）
 * - --es pair 链接：直接配对（不问那一句）→ pair ok 配对编号 / pair fail App 说的那句话
 * - --ez list true：（配好以后）查到每台电脑的会话 → list 配对编号 几个 会话编号:on|busy|off,… / list 配对编号 gone / list 配对编号 fail 原因；
 *   一台都没查到是 list fail none
 * - --ez glance true：（配好以后）每秒取一次，等写给小组件的那一份里有账号，像小组件那样另开一份读（GlanceStore：从文件读、用密钥库里的钥匙开）
 *   → glance 几个账号 工具:名字:标签=百分比,…（头一个账号；60 秒还没有是 glance none）
 * - --ez widget true：请桌面放一个「账号额度」小组件，和在桌面上加的一样（桌面问一句，tests/android_kit.rs 点「添加」）→ widget asked
 *   （桌面不让 App 请：widget fail unsupported）
 * - --ez where true：（上面的都做完以后）App 现在在哪一页（点了小组件以后看）→ where 底下那一页 account:配对编号/账号编号|root|other 总览看的工具
 * - --ez unpair true：取消和第一台电脑的配对 → unpaired 配对编号
 * - --es selftest store：密钥库、封好的密钥文件自己试一遍（Store.kt）→ selftest store ok / selftest store fail 哪一步
 * - --ez order true：第一台电脑的会话现在的先后（拖动排过的）→ order 会话编号,…（等查到，最多五秒；没查到是 order fail none）。
 *   box.sh 的 drag_check 拖完以后不停掉 App、再开一次带它
 * - --ez phase true：（上面的都做完以后）说配对那一页在哪一步 → phase none|choosing|confirm 机器名|working|done 配对编号|failed 那句话。
 *   经链接打开（am start -a android.intent.action.VIEW -d 链接 --es run 记号 --ez phase true）时看清单里的 intent-filter 把它交给了 App
 * - --ez attach true：（配好以后）等会话列出来，接入第一个在线的 → session 会话编号、state connecting|open|retrying|closed 原因（变一次说一次，
 *   接上或者关了为止）。下面几项接上以后照这个先后做（照 iPhone 的 TestDriver，tests/android_kit.rs 的 in_the_emulator）：
 *   - --es type 文字：敲进去（\r 结尾）→ typed
 *   - --es paste 文字：这一段字加一个换行放进剪贴板（像从别处拷来的一整行），像长按的那一小条里点了「粘贴」那样贴进去 → pasted
 *   - --ez keys true：点按键条的 Esc、Shift Tab、/、上，「快捷键」菜单里的「选模型」（Claude Code 的 Alt+P），再点「换行」→ keys legacy；
 *     然后敲 kitty（\r 结尾：假的客户端照它开 kitty 键盘协议），等终端开了，点 Esc、Shift Tab、换行再敲一个 \r → keys kitty
 *   - --ez wheel true：等会话开了鼠标上报，当成手指往下拖了三行 → wheel（会话那头收到三格往上的滚轮）
 *   - --ez swipe true（照 iPhone 的 -test-swipe）：（滚轮以后）等会话里的程序（假的客户端的 scroll：第 0 行是「scroll ready」）画出来，
 *     当成手指在当中往下拖 12 行（0.4 秒）、松手时每秒还走 40 行（TermView.testSwipe，和手指走的同一路：照节奏发滚轮、拼页面拷下的几帧、
 *     惯性、停稳）；松手的那一刻、停稳以后各截一张（App 缓存目录里的 swipe-1.png、swipe-2.png）→ swiped 那头翻了几行 frames 几帧
 *     rendered 0 veil 盖着的那一层摆了几次 draws 0 blank 0 stretch …（TermRoll.rolled）。再等第 0 行换成下一个（画面晚 80 毫秒传回来的），往下拖 24 行
 *     （0.8 秒）、松手时每秒还走 30 行 → swiped …。再等第 0 行换成只比一屏多 9 行、像 less 那样收方向键的，先打一个空格（会话照手机排），
 *     往下拖 12 行、松手时每秒 60 行（甩到顶）→ swiped …，马上往上拖 20 行、每秒 60 行（甩回最下面）→ swiped …。再等第 0 行换成画在
 *     普通屏幕上的一块：像 Claude Code 的 /btw 那样一下方向键翻 3 行的、像评审的窗口那样一下翻几行写在修饰里的（画面晚 80 毫秒），各先打一个空格、往下拖
 *     12 行（0.5 秒）、松手时每秒 30 行，松手的那一刻各截一张（swipe-btw.png、swipe-pane.png）→ swiped …。再等屏幕上换成假的
 *     客户端 flood 写的两万行（xterm.js 自己的回滚，Mac 的 ScrollCheck 的 native）：往下拖 30 行（0.5 秒）、松手时每秒还走 30 行，
 *     松手的那一刻、停稳以后各截一张（native-1.png、native-2.png）→ swiped 翻了几行 frames … draws 让页面翻过去画了几次 blank … top 现在
 *     屏幕最上面那一行是 flood 的第几行 from 拖以前是第几行；再往上拖回那么多行再多 8 行、每秒 30 行（甩回最下面、拉过头）→ swiped …
 *     （头一个不是滚轮是 swiped fail not-wheel，没等到是 not-ready / not-lagged / not-again / not-sized / not-btw / not-pane / not-flooded，
 *     后面是那时的样子）
 *   - --ez leave true：先自己查一次列表 → attached viewers 几处（服务器数的接入）；再像按了返回那样退出终端页 → left ok（还留着是
 *     left fail 1）；回到列表以后 App 自己再查到的 → left viewers 几处（不是 0 时后面另说返回后几秒查到的、几秒时没了）。
 *     不带 attach、单独带它（不停掉 App 再开一次）时退出的是开着的那个终端
 * - --ez sizes true：终端照多大排了 → shown 列 行；报给会话的这台手机的窗口大小 → natural 列 行；终端那一块改了大小 → view 宽 高（像素）；
 *   换布局时开始挪了（进出全屏的过渡动画，ui/Motion.kt）→ glide，挪完了 → glide end（框没量成最后的大小：glide stuck …；box.sh 的 motion_check 对着它们数）
 * - 远程启动、远程管理（演示模式，照 iPhone 的 -screen）→ screen ready：--es screen launch：头一台有启动器的电脑的「新建会话」；reorder：头一台
 *   能管理的电脑上这个工具（--es tool）的账号的「调整顺序」；browser-pick：头一台能管理的电脑上头一个能指定的账号的「机型和系统」；browsers：它上面所有账号的浏览器那一页；risk、cemetery：「账号风控」页的两样
 *   （cemetery 可以再给 --es axis source 按来源分、--es group max 只看一组、--es scroll compare|tombs|end 滚到哪一节）；launch-project：「新建会话」里选了一个
 *   没写文件夹的模板（多出「在哪个项目里启动」），launch-projects：点进去的「选择项目」；manage-ask：重置额度前电脑上的 cca 问的那几句（在那个 ChatGPT 账号的页上问）；
 *   alias-teams：一起恢复默认别名，先问优先用哪个 Team 给的；alias-ask：选了 Team 以后要改的那张单子；list-manage：请它关掉「远程会话」，
 *   会话列表里那台电脑一组多一行「打开远程会话」；toast：结束会话没成的那一句；swarm-board、swarm-route：多账号协作的看板、判别器的偏好表
 * - 会话共享（演示模式，照 iPhone 的 -screen）→ screen ready：--es screen share：「共享会话」那一页，挑了 Team 里的一台；share-control：再请电脑让它操作，
 *   停在电脑上的 cca 问的那一句；share-link：给 Team 外面的人开好了链接（问的那一句答了同意）；shared-only：没配对过电脑，只有别人共享来的会话；
 *   shared-ask：点了别人给的链接，先问一句
 * - 定时任务（演示模式，照 iPhone 的 -screen）→ screen ready：--es screen schedule：「远程会话」切换到「定时任务」；schedule-task：点开第一个任务；schedule-new：照第一个
 *   推荐的任务加一个；schedule-run：点开第一次改动还没定的运行。别的 --es screen 都先切回「会话」
 * - --es launch 模板编号（可以再给 --es line 开场白、--es launch-account 账号的名字）：配好以后（或者本来就配过）等启动器列出这个模板，照「新建会话」
 *   那样启动 → launch size 列 行（新会话照多大起）、launch ok 新会话的编号 / launch fail 原因码 App 说的那句话；起来了接着像 --ez attach true 那样
 *   （state open …，后面几项照样）。那台电脑的 cca 让挑账号时挑 launch-account 给的那个，没给的话能挑的只有一个时挑它，挑不出来是 launch fail no_pick。
 *   模板没写文件夹的先问那台电脑能选哪些项目 → launch projects 几个（没问到是 launch fail no_projects App 说的那句话），选 --es dir 路径 给的那个，
 *   没给的话只有一个时选它，选不出来是 launch fail no_project
 * - --es resume 会话的编号（HostResume.id；可以再给 --es launch-account 账号的名字；照 iPhone 的 -test-resume）：同上，等「会话与评审」里有这个以前的会话，
 *   照「续接」那样请电脑接着它（给了名字的照「换个账号续接」）→ resume ok 新会话的编号 / resume fail 原因码 App 说的那句话（列表里没有它是 no_past，
 *   没有叫这个名字、能换成的账号是 no_pick）；起来了接着像 --ez attach true 那样
 * - --es schedule 模板编号（--es line 让它做什么、--es then 改成什么，里面的 \n 是换行；照 iPhone 的 -test-schedule）：配好以后（或者本来就配过）换到「定时任务」，
 *   等 App 自己要到那台电脑的 → schedule list 几个任务 几个推荐的；照按钮做的那几样走，每做成一样说一句：照这个模板加一个 → schedule added 名字 会用哪个账号，
 *   现在就跑、收场以后点开详情 → schedule ran 结果 改了几个文件 它说的（停 4 秒，让测试截一张），合并 → schedule merged，改成 then 的那一句 → schedule edited，
 *   再跑一次（又是 ran），不要了 → 电脑上的 cca 先问的 schedule asks 那一句，同意了 → schedule dropped，删掉 → schedule removed；哪一步没成是 schedule fail 哪一步 App 说的那句话
 * - --ez push true（上面的都做完以后）：直推每一步说一句（Pusher、Notifier 的 spy，进程在就一直说）——push 主机 ok[ only| all][ usage| no-usage]、
 *   push 主机 原因码，listen 主机 open 信箱里几条、listen 主机 closed|error 原因、listen 主机 note 编号 shown|seen|sealed，noted 标题 | 副标题 | 正文；
 *   忘掉记着的登记，重新登记、重新连。之后开着的终端（点了通知接上的）连接的状态变一次说一次 → terminal 会话编号 connecting|open|…
 * - --ez sample-note true（截图用）：弹一条和真的一样的通知（演示的电脑和会话）→ note shown
 * - --ez watch true（上面的都做完以后）：换页、全屏、正在用的那一格变一次说一次 → watch 页 full|- 会话编号|none（box.sh 按快捷键对着它看）。
 *   按了快捷键（不管带没带参数）→ key 名字（KeyCommand）
 * - 切到后台再回来（照 iPhone 的 -test-restore、-test-open，tests/android_kit.rs 的 back_from_the_background）：
 *   - --ez restore true：当成在后台被系统关掉以后再打开（box 那头杀掉了进程，「最近任务」里还在），等 App 照记着的接回正看着的终端
 *     （MainActivity.onResume → AppModel.restore）→ restored 会话编号（60 秒还没有是 restore fail none）；之后像 --ez attach true 那样（state open …，
 *     后面几项照样）
 *   - --ez opened true：（经链接打开时：小组件的链接先到）10 秒里有没有终端显示出来 → opened 会话编号 / opened none
 *   - --ez states true（上面的都做完以后，不和 watch 一起用）：开着的那个终端连接的状态变一次说一次，一直跟着到下一次带参数打开 App → state …；
 *     连接的事（Attachment.spy）另说 link drop 原因、link wake 回到前台时多久没听到对面
 */
object TestDriver {
    private const val TAG = "cca-test"
    private val keys = setOf(
        "run", "demo", "screen", "name", "update", "pair", "list", "unpair", "selftest", "order", "phase", "attach", "type", "paste", "keys", "wheel", "swipe", "sizes", "leave",
        "tool", "plan", "team", "layout", "days", "scope", "account", "launch", "line", "launch-account", "dir", "resume", "schedule", "then", "push", "sample-note", "watch",
        "glance", "widget", "where", "step", "tips", "restore", "opened", "states", "axis", "group", "scroll",
    )
    private var activity: WeakReference<ComponentActivity>? = null
    private val scope = MainScope()
    private var job: Job? = null

    fun handle(activity: Activity, intent: Intent, model: AppModel): String? {
        val e = intent.extras ?: return null
        if (e.keySet().none { it in keys }) return null
        model.guide.automatic = false
        e.getString("run")?.let { say("run " + it) }
        this.activity = (activity as? ComponentActivity)?.let { WeakReference(it) }
        TermView.sizeSpy = if (e.getBoolean("sizes")) ({ say(it) }) else null
        glideSpy = TermView.sizeSpy
        e.getString("name")?.let { model.setDeviceName(it) }
        if (e.getBoolean("demo")) model.enterDemo()
        val ctx = activity.applicationContext
        job?.cancel()
        job = scope.launch { run(ctx, e, model) }
        return e.getString("screen")?.takeIf { it == "settings" || it == "licenses" }
    }

    /** 打一行到 logcat（截图那一页 widget/WidgetGallery 也用） */
    internal fun say(line: String) {
        Log.i(TAG, line)
    }

    /** 按了快捷键（MainActivity.command）：box.sh 看系统有没有先截走 */
    fun keyCommand(c: KeyCommand) = say("key " + c.name)

    private suspend fun run(ctx: Context, e: Bundle, model: AppModel) {
        e.getString("selftest")?.let { what ->
            val result = if (what == "store") withContext(Dispatchers.IO) { storeTest(ctx) } else "fail unknown"
            say("selftest " + what + " " + result)
        }
        e.getString("update")?.let { model.showAppUpdate(it) }
        e.getString("screen")?.let { pages(model, e) }
        if (e.getString("tips") == "off") for (t in Tip.entries) model.guide.dismiss(t)
        when (val screen = e.getString("screen")) {
            "pair" -> model.startPairing()
            "pair-confirm" -> model.open(demoLink())
            "pair-done" -> model.state.value.peers.firstOrNull()?.let { model.showPairing(PairPhase.Done(it)) }
            "pair-failed" -> model.showPairing(PairPhase.Failed(null, Texts.pairFailure("no_pairing")))
            "sorting" -> {
                model.setTab(AppTab.Sessions)
                model.setSorting(true)
            }
            "sessions" -> {
                model.setTab(AppTab.Sessions)
                model.setSorting(false)
            }
            "accounts", "account", "account-cost", "account-fp", "account-actual", "stats", "cost", "cost-sessions", "cost-sessions-usd", "review-map", "review-guide",
            "sharing", "manage-ask", "alias-teams", "alias-ask" ->
                accountPage(model, e, screen)
            "terminal", "terminal-full", "terminal-view", "terminal-keys", "terminal-review" -> demoTerminal(model, e.getString("screen") ?: "")
            "deck", "deck-full", "deck-keys" -> demoDeck(model, screen)
            "launch", "launch-project", "launch-projects", "reorder", "browser-pick", "browsers", "risk", "safeguard", "cemetery", "list-manage", "toast", "swarm-board", "swarm-route",
            "share", "share-control", "share-link", "shared-only", "shared-ask",
            "schedule", "schedule-task", "schedule-new", "schedule-run" -> remotePage(model, e, screen)
            "widgets", "widgets-more" -> widgets(model, screen)
            "tutorial", "whatsnew" -> guidePage(model, e, screen)
        }
        e.getString("pair")?.let { link ->
            val inv = PairInvite.parse(link) ?: return say("pair fail link")
            model.pair(inv)
            while (true) {
                delay(100)
                when (val p = model.state.value.pairing) {
                    is PairPhase.Done -> say("pair ok " + p.peer.pid)
                    is PairPhase.Failed -> return say("pair fail " + p.message)
                    else -> continue
                }
                break
            }
            model.cancelPairing()
        }
        if (e.getBoolean("list")) list(model)
        if (e.getBoolean("glance")) glance(ctx, model)
        if (e.getBoolean("widget")) pinWidget(ctx)
        if (e.getBoolean("where")) where(model)
        if (e.getBoolean("unpair")) {
            val p = model.state.value.peers.firstOrNull() ?: return say("unpair fail none")
            model.unpair(p)
            repeat(100) {
                if (model.state.value.peers.none { it.pid == p.pid }) return say("unpaired " + p.pid)
                delay(100)
            }
            say("unpair fail still")
        }
        if (e.getBoolean("order")) order(model)
        if (e.getBoolean("phase")) say("phase " + phase(model.state.value.pairing))
        if (e.getBoolean("opened")) opened(model)
        e.getString("schedule")?.let { return schedule(model, e, it) }
        val launchId = e.getString("launch")
        val pastId = e.getString("resume")
        if (launchId != null) {
            launch(model, e, launchId)?.let { follow(e, model, it) }
        } else if (pastId != null) {
            resumePast(model, e, pastId)?.let { follow(e, model, it) }
        } else if (e.getBoolean("attach")) {
            terminal(e, model)
        } else if (e.getBoolean("restore")) {
            restored(model)?.let { follow(e, model, it) }
        } else if (e.getBoolean("leave")) {
            // 单独带着它：开着的那个终端（前一次打开时接上的；tests/android_kit.rs 截完图再带它开一次，不停掉 App）
            val t = model.state.value.terminal ?: return say("left fail no_terminal")
            leave(model, t)
        }
        if (e.getBoolean("sample-note")) sampleNote(ctx)
        if (e.getBoolean("push")) push(ctx as CcaApp, model)
        if (e.getBoolean("states")) states(model)
        if (e.getBoolean("watch")) watch(model)
    }

    /** --ez restore true（见最上面）：等 App 自己接回正看着的终端（MainActivity.onResume → AppModel.restore） */
    private suspend fun restored(model: AppModel): TerminalSession? {
        repeat(600) {
            model.state.value.terminal?.let {
                say("restored " + it.session.sid)
                return it
            }
            delay(100)
        }
        say("restore fail none")
        return null
    }

    /** --ez opened true（见最上面） */
    private suspend fun opened(model: AppModel) {
        repeat(100) {
            model.state.value.terminal?.let { return say("opened " + it.session.sid) }
            delay(100)
        }
        say("opened none")
    }

    /** --ez states true（见最上面）：在后台时也说（推送的前台服务让进程一直活着）；连接的事另说 link …（Attachment.spy：断开的原因） */
    private suspend fun states(model: AppModel) {
        val t = model.state.value.terminal ?: return say("states fail no_terminal")
        Attachment.spy = { say("link " + it) }
        t.ui.map { word(it.state) }.distinctUntilChanged().collect { say("state " + it) }
    }

    /** --ez watch true（见最上面）：一直跟着，到下一次带参数打开 App */
    private suspend fun watch(model: AppModel) {
        model.state.map { Triple(it.tab, it.terminalFullScreenShown, it.terminal?.session?.sid) }.distinctUntilChanged().collect { (tab, full, sid) ->
            say("watch " + tab.raw + " " + (if (full) "full" else "-") + " " + (sid ?: "none"))
        }
    }

    /** --ez push true（见最上面）：一直跟着，到下一次带参数打开 App */
    private suspend fun push(app: CcaApp, model: AppModel) {
        app.pusher.spy = { say(it) }
        app.notifier.spy = { n -> say("noted " + n.title + " | " + n.subtitle + " | " + n.body) }
        // App 刚起来时正在对的那一次对完了再忘掉（不然它刚记下的又算数了）
        waitFor(10_000) { !app.pusher.busy }
        app.pusher.reset()
        model.state.map { it.terminal }.distinctUntilChanged().collectLatest { t ->
            if (t == null) return@collectLatest
            t.ui.map { word(it.state) }.distinctUntilChanged().collect { say("terminal " + t.session.sid + " " + it) }
        }
    }

    /** --ez sample-note true：截图用的一条通知，经和真的一样的那一头弹（SystemNotes） */
    private fun sampleNote(ctx: Context) {
        val app = ctx as CcaApp
        val card = NoteCard.of("做完了", "改好了登录页的两个 bug，测试都过了。", "工作室的 Mac mini", "Claude Code · 工作") ?: return say("note fail card")
        SystemNotes(ctx) { app.noteSecret }.show(NoteShown("sample", card.title, card.subtitle, card.body, card.sound, "demo", "demo", false))
        say("note shown")
    }

    /**
     * 截图用：总览看哪个工具、只看哪种套餐、按 Team 筛、紧凑的样子，折合金额按周还是按天、看哪台设备，「远程会话」页看会话（没写的照默认：上次截图记下的不算；
     * 只在调试版里，记在这台模拟器的设置里）
     */
    private fun pages(model: AppModel, e: Bundle) {
        model.setAccountTool(e.getString("tool") ?: "claude")
        model.setAccountPlan(e.getString("plan") ?: "")
        model.setAccountTeam(AccountShelf.TeamPick.of(e.getString("team")))
        model.setAccountLayout(AccountLayout.of(e.getString("layout")))
        model.setCostDays(e.getBoolean("days"))
        model.setCostScope(CostScope.of(e.getString("scope")) ?: CostScope.All)
        model.setRemoteMode(RemoteMode.Sessions)
    }

    /** 截图用：换到底下的那一页（账号的几页），推进去一个账号或者「会话与评审」 */
    private suspend fun accountPage(model: AppModel, e: Bundle, screen: String) {
        // 等列表查回来（演示的数据一下就有）
        for (i in 0 until 50) {
            if (model.state.value.fetchedAt != null) break
            delay(100)
        }
        val tab = when (screen) {
            "accounts", "account", "account-fp", "account-actual", "manage-ask", "alias-teams", "alias-ask" -> AppTab.Overview
            "stats" -> AppTab.Stats
            "cost", "cost-sessions", "cost-sessions-usd", "review-map", "review-guide", "account-cost" -> AppTab.Cost
            else -> AppTab.Sharing
        }
        model.setTab(tab)
        model.popToRoot(tab)
        when (screen) {
            "account", "account-cost", "account-fp", "account-actual" -> {
                val s = model.state.value
                val all = s.peers.flatMap { p -> (s.listing(p)?.status?.accounts ?: emptyList()).map { AccountRef(p.pid, it.id) } }
                val ref = all.getOrNull(e.getInt("account", 0)) ?: return say("screen fail no_account")
                model.push(tab, PageRoute.Account(ref, cost = screen == "account-cost", fingerprint = screen == "account-fp", actual = screen == "account-actual"))
            }
            "cost-sessions" -> {
                // 用量，按时间排（截过评审导图、按金额的那几张以后记着的是它们）
                model.setSessionsMode(SessionsMode.Usage)
                model.setCostSessionOrder(CostSessionOrder.Time)
                model.setCostSessionsOpenOne(true)
                model.push(tab, PageRoute.CostSessions)
            }
            "cost-sessions-usd" -> {
                // 同一页按金额排
                model.setSessionsMode(SessionsMode.Usage)
                model.setCostSessionOrder(CostSessionOrder.Usd)
                model.push(tab, PageRoute.CostSessions)
            }
            "review-map", "review-guide" -> {
                // 同一页的评审导图，点开头一个评审；「并行评审怎么用」照没点过的（有评过的会话：收着），review-guide 是点开了的样子
                model.setSessionsMode(SessionsMode.Map)
                model.setReviewGuideOpen(if (screen == "review-guide") true else null)
                model.setCostSessionsOpenOne(true)
                model.push(tab, PageRoute.CostSessions)
            }
            "manage-ask" -> {
                // 重置额度前电脑上的 cca 问的那几句（头一台能管理的电脑上还能重置的 ChatGPT 账号，在它的账号页上问）
                val s = model.state.value
                val p = s.peers.firstOrNull { s.manageable(it) } ?: return say("screen fail no_manage")
                val a = s.status(p)?.accounts?.firstOrNull { it.tool == "codex" && (it.usage?.resetCredits?.availableCount ?: 0L) > 0 }
                    ?: return say("screen fail no_account")
                model.push(tab, PageRoute.Account(AccountRef(p.pid, a.id)))
                model.manage(ManageOp.Reset(a.id, false), p)
                if (!waitFor { model.state.value.manageAsk != null }) return say("screen fail no_ask")
            }
            "alias-teams" -> {
                // 一起恢复默认别名，先问优先用哪个 Team 给的（头一台能管理的电脑上有账号在几个 Team 里都有别名）
                val s = model.state.value
                val p = s.peers.firstOrNull { s.manageable(it) } ?: return say("screen fail no_manage")
                model.resetAllAliases(p)
                if (!waitFor { model.state.value.aliasResetAsk != null }) return say("screen fail no_ask")
            }
            "alias-ask" -> {
                // 选了 Team（几个 Team 里都有别名的那个账号的最后一个 Team）以后，电脑上的 cca 列出的要改的那张单子：照它问，点了「改回」才改
                val s = model.state.value
                val p = s.peers.firstOrNull { s.manageable(it) } ?: return say("screen fail no_manage")
                val t = s.status(p)?.accounts?.firstOrNull { it.teamAliases.size >= 2 }?.teamAliases?.last() ?: return say("screen fail no_team")
                model.manage(ManageOp.TeamAliasAll(t.id, null), p)
                if (!waitFor { model.state.value.manageAsk != null }) return say("screen fail no_ask")
            }
        }
        ready()
    }

    /**
     * 截图用（演示模式）：照小组件的尺寸画的几个小组件（widget/WidgetGallery，iPhone 的 GlanceGallery）：演示的账号照写给小组件的那一套算，
     * 当是 3 分钟前取的（「3 分钟前更新」）
     */
    private suspend fun widgets(model: AppModel, screen: String) {
        if (!waitFor { model.state.value.fetchedAt != null }) return say("screen fail no_list")
        val a = activity?.get() ?: return say("screen fail no_activity")
        val now = nowEpoch()
        a.startActivity(WidgetGallery.intent(a, screen == "widgets-more", GlanceSnapshot.of(model.state.value.hostedAccounts(), now - 180), now))
    }

    /** --ez glance true（见最上面）：接上终端以后 App 不再隔一阵取，自己每秒取一次 */
    private suspend fun glance(ctx: Context, model: AppModel) {
        val store = GlanceStore(ctx.noBackupFilesDir, KeystoreBox())
        repeat(60) {
            model.fetch()
            val s = withContext(Dispatchers.IO) { store.read() }
            val a = s?.accounts?.firstOrNull()
            if (a != null) {
                val meters = a.meters.joinToString(",") { m -> m.label + "=" + (m.percent?.roundToLong()?.toString() ?: "-") }
                return say("glance " + s.accounts.size + " " + a.tool + ":" + a.name + ":" + meters)
            }
            delay(1_000)
        }
        say("glance none")
    }

    /** --ez widget true（见最上面） */
    private fun pinWidget(ctx: Context) {
        val m = ctx.getSystemService(AppWidgetManager::class.java)
        if (m == null || !m.isRequestPinAppWidgetSupported) return say("widget fail unsupported")
        say(if (m.requestPinAppWidget(ComponentName(ctx, AccountsWidgetReceiver::class.java), null, null)) "widget asked" else "widget fail refused")
    }

    /** --ez where true（见最上面） */
    private fun where(model: AppModel) {
        val s = model.state.value
        val top = when (val r = s.path(s.tab).lastOrNull()) {
            null -> "root"
            is PageRoute.Account -> "account:" + r.ref.pid + "/" + r.ref.id
            else -> "other"
        }
        say("where " + s.tab.raw + " " + top + " " + s.accountTool)
    }

    /** 截图用：总览上面盖着新手教程（--ei step 第几步）、更新说明 → screen ready */
    private suspend fun guidePage(model: AppModel, e: Bundle, screen: String) {
        if (!waitFor { model.state.value.fetchedAt != null }) return say("screen fail no_list")
        model.setTab(AppTab.Overview)
        model.popToRoot(AppTab.Overview)
        if (screen == "tutorial") model.guide.openTutorial(e.getInt("step", 0)) else model.guide.openWhatsNew()
        if (model.state.value.guideOpen) ready() else say("screen fail no_guide")
    }

    /**
     * 这一页画到屏幕上了 → screen ready。头一次画的样子要现编着色器：模拟器没有显卡，夜景那样的一页要两三秒，界面线程早就闲着了，
     * 所以听系统说「这一帧交出去了」（Android 10 起）。听两次：滚到哪一节这样的，第一帧排好以后才动
     */
    private suspend fun ready() {
        val v = activity?.get()?.window?.decorView
        if (v != null && Build.VERSION.SDK_INT >= 29) withTimeoutOrNull(12_000) {
            repeat(2) {
                delay(100)
                suspendCancellableCoroutine { c ->
                    v.viewTreeObserver.registerFrameCommitCallback { if (c.isActive) c.resume(Unit) }
                    v.invalidate()
                }
            }
        }
        say("screen ready")
    }

    /** 等到 ok（最多 cap 毫秒，每 100 毫秒看一次） */
    private suspend fun waitFor(cap: Int = 5_000, ok: () -> Boolean): Boolean {
        for (i in 0 until cap / 100) {
            if (ok()) return true
            delay(100)
        }
        return ok()
    }

    /**
     * 截图用（演示模式）：新建会话、调整顺序、给账号的浏览器选机型和系统、所有账号的浏览器、账号风控（风险检测、Claude 墓碑）、关掉远程会话以后的会话列表、结束会话没成的那一句、多账号协作的看板（展开另存了全文的那一条）、
     * 判别器的偏好表（在改「只读代码」那一类）、会话共享的几张、定时任务的几张（见最上面）→ screen ready
     */
    private suspend fun remotePage(model: AppModel, e: Bundle, screen: String) {
        if (!waitFor { model.state.value.fetchedAt != null }) return say("screen fail no_list")
        val s = model.state.value
        when (screen) {
            "launch", "launch-project", "launch-projects" -> {
                // 新建会话：头一台有启动器的电脑。launch-project 是选了一个没写文件夹的模板（多出「在哪个项目里启动」），launch-projects 是点进去的
                // 「选择项目」：等电脑回了能选哪些再截
                model.setTab(AppTab.Sessions)
                val p = s.peers.firstOrNull { s.launcher(it) != null } ?: return say("screen fail no_launcher")
                val t = if (screen == "launch") null else s.launcher(p)?.info?.templates?.firstOrNull { it.pick } ?: return say("screen fail no_template")
                model.openLaunch(LaunchTarget(p, template = t?.id, choosing = screen == "launch-projects"))
                if (t != null && !waitFor { p.pid in model.state.value.projects }) return say("screen fail no_projects")
            }
            "reorder" -> {
                // 调整头一台能管理的电脑上这个工具（--es tool）的账号的顺序
                model.setTab(AppTab.Overview)
                val p = s.peers.firstOrNull { s.manageable(it) } ?: return say("screen fail no_manage")
                model.openReorder(ReorderTarget(p, s.accountTool))
            }
            "browser-pick" -> {
                // 给头一台能管理的电脑上头一个能指定的账号的浏览器选机型和系统
                model.setTab(AppTab.Overview)
                val p = s.peers.firstOrNull { s.manageable(it) } ?: return say("screen fail no_manage")
                val a = s.status(p)?.accounts?.firstOrNull { it.browser?.pick != null } ?: return say("screen fail no_pick")
                model.openBrowserPick(BrowserPickTarget(p, a.id))
            }
            "browsers" -> {
                // 头一台能管理的电脑上所有账号的浏览器（「共享与同步」页上那台电脑的那一行推进来的那一页）
                model.setTab(AppTab.Sharing)
                model.popToRoot(AppTab.Sharing)
                val p = s.peers.firstOrNull { s.canOpenBrowsers(it) } ?: return say("screen fail no_browsers")
                model.openBrowsers(p)
            }
            "risk" -> {
                // 头一台能管理的电脑的「账号风控」（总览那台电脑名字下面那一行推进来的那一页）：默认只有 Claude 开着检测
                model.setTab(AppTab.Overview)
                model.popToRoot(AppTab.Overview)
                val p = s.peers.firstOrNull { s.manageable(it) && s.hasRiskCheck(it) } ?: return say("screen fail no_risk")
                model.openRisk(p, RiskMode.Check)
            }
            "safeguard" -> {
                // 那一页切换到「SafeGuard」：头一台放上来触发次数的电脑的
                model.setTab(AppTab.Overview)
                model.popToRoot(AppTab.Overview)
                val p = s.peers.firstOrNull { s.hasSafeguard(it) } ?: return say("screen fail no_safeguard")
                model.openRisk(p, RiskMode.Safeguard)
            }
            "cemetery" -> {
                // 那一页切换到「Claude 墓碑」：头一台有 Claude 账号的电脑的。按来源分（--es axis source）、只看一组（--es group max）、滚到哪一节
                // （--es scroll compare、tombs、end），和 iPhone 的 -axis、-group、-scroll 一样
                model.setTab(AppTab.Overview)
                model.popToRoot(AppTab.Overview)
                val p = s.peers.firstOrNull { s.hasCemetery(it) } ?: return say("screen fail no_cemetery")
                model.setCemeteryScroll(e.getString("scroll"))
                model.openRisk(p, RiskMode.Cemetery)
                model.setCemeteryAxis(HostCemetery.Axis.entries.firstOrNull { it.raw == e.getString("axis") } ?: HostCemetery.Axis.Plan)
                model.setCemeteryGroup(e.getString("group"))
            }
            "list-manage" -> {
                // 请头一台能管理的电脑关掉「远程会话」：底下说做好了，那台电脑一组里多一行「打开远程会话」
                model.setTab(AppTab.Sessions)
                model.setSorting(false)
                val p = s.peers.firstOrNull { s.manageable(it) } ?: return say("screen fail no_manage")
                model.manage(ManageOp.Remote(false), p)
                if (!waitFor { model.state.value.managingOp(p) == null }) return say("screen fail busy")
                model.fetch()
            }
            "swarm-board" -> {
                // 演示的那次协作（头一台能管理的电脑上的领队）的看板，展开另存了全文的那一条（再进一次启动器：隔 3.2 秒）
                model.setTab(AppTab.Sessions)
                model.setSorting(false)
                val p = s.peers.firstOrNull { s.manageable(it) } ?: return say("screen fail no_manage")
                val x = s.listing(p)?.sessions?.firstOrNull { s.canOpenBoard(it, p) } ?: return say("screen fail no_swarm")
                model.openBoard(x, p)
                if (!waitFor { model.state.value.boardFor?.board != null }) return say("screen fail no_board")
                val page = model.state.value.boardFor ?: return say("screen fail no_board")
                page.board?.entries?.firstOrNull { it.full }?.let { model.toggleBoardEntry(page.key, it) }
                if (!waitFor(10_000) { model.state.value.boardFor?.opened?.isNotEmpty() == true }) return say("screen fail no_full")
            }
            "swarm-route" -> {
                // 判别器的偏好表（头一台能管理的电脑上的），在改「只读代码」那一类、加了一个模型
                model.setTab(AppTab.Sessions)
                val p = s.peers.firstOrNull { s.canOpenRoute(it) } ?: return say("screen fail no_route")
                model.openRoute(p)
                if (!waitFor { model.state.value.routeFor?.route != null }) return say("screen fail no_route")
                val page = model.state.value.routeFor ?: return say("screen fail no_route")
                page.route?.kind("review")?.let { k -> model.updateRoute(page.key) { it.edit(k) } }
                page.route?.choices?.firstOrNull { it.spec == "codex:gpt-6.2-sol" }?.let { c -> model.updateRoute(page.key) { it.add(c) } }
            }
            "share", "share-control", "share-link" -> {
                // 头一台能管理的电脑上头一个能共享的会话（「部署排查」）：等设备要到了挑第一台；share-control 再请电脑让它操作（停在问的那一句），
                // share-link 是开好了链接。每一步都进一次启动器：两次要隔 3.2 秒
                model.setTab(AppTab.Sessions)
                model.setSorting(false)
                val p = s.peers.firstOrNull { s.manageable(it) } ?: return say("screen fail no_manage")
                val x = s.listing(p)?.sessions?.firstOrNull { s.canOpenShare(it, p) } ?: return say("screen fail no_share")
                model.openShare(x, p)
                if (!waitFor(10_000) { model.state.value.shareFor?.members != null }) return say("screen fail no_members")
                val page = model.state.value.shareFor ?: return say("screen fail no_share")
                if (screen == "share-link") {
                    model.updateShare(page.key) { it.copy(outside = true) }
                    model.makeShareLink(page.key)
                    if (!waitFor(10_000) { model.state.value.shareFor?.ask != null }) return say("screen fail no_ask")
                    model.state.value.shareFor?.ask?.let { model.answerShare(page.key, it, yes = true) }
                    if (!waitFor(10_000) { model.state.value.shareFor?.link != null }) return say("screen fail no_link")
                } else {
                    page.members?.firstOrNull()?.let { m -> model.updateShare(page.key) { it.choose(m, true) } }
                    if (screen == "share-control") {
                        model.updateShare(page.key) { it.copy(control = true) }
                        model.share(page.key)
                        if (!waitFor(10_000) { model.state.value.shareFor?.ask != null }) return say("screen fail no_ask")
                    }
                }
            }
            "shared-only" -> {
                // 没配对过电脑的手机，别人共享来一个会话：演示的电脑都取消配对
                for (p in s.peers) model.unpair(p)
                if (!waitFor { model.state.value.sharedOnly }) return say("screen fail still_paired")
                model.dismissToast()
            }
            "shared-ask" -> {
                // 点了别人给的共享链接（系统相机扫的、聊天里点的）：先问一句再打开
                val p = s.shares.firstOrNull() ?: return say("screen fail no_share")
                model.open(DemoShares.url(p))
            }
            "schedule", "schedule-task", "schedule-new", "schedule-run" -> {
                // 定时任务：要到了再截（演示里工作室的 Mac mini 有）；改、加一个等能选哪些项目问到，schedule-run 等全文（再进一次启动器：隔 3.2 秒）
                model.setTab(AppTab.Sessions)
                model.setSorting(false)
                model.setRemoteMode(RemoteMode.Schedule)
                if (!waitFor(10_000) { model.state.value.scheduleShelves.any { it.loaded } }) return say("screen fail no_schedule")
                val shelf = model.state.value.scheduleShelves.first { it.loaded }
                when (screen) {
                    "schedule-task" -> shelf.tasks.firstOrNull()?.let { model.editScheduleTask(it.item, it.peer) } ?: return say("screen fail no_task")
                    "schedule-new" -> shelf.presets.firstOrNull()?.let { model.newScheduleTask(it, shelf.peer) } ?: return say("screen fail no_preset")
                    "schedule-run" -> shelf.runs.firstOrNull { it.item.decide }?.let { model.openScheduleRun(it.item, it.peer) } ?: return say("screen fail no_run")
                }
                val done = { s: AppState -> if (screen == "schedule-run") s.scheduleRunFor?.run?.prompt != null else s.projectsAsking.isEmpty() }
                if (!waitFor(10_000) { done(model.state.value) }) return say("screen fail busy")
            }
            "toast" -> {
                // 结束会话没成的那一句（Mac App 的提示条）
                model.setTab(AppTab.Sessions)
                model.setSorting(false)
                val p = s.peers.firstOrNull() ?: return say("screen fail no_peer")
                val x = s.listing(p)?.sessions?.firstOrNull() ?: return say("screen fail no_session")
                model.showToast("没能结束「" + Texts.sessionName(x) + "」：电脑没有响应，请稍后再试", Toast.Style.Warning)
            }
        }
        ready()
    }

    /**
     * --es launch：等启动器列出这个模板，照「新建会话」那一页那样启动（AppModel.launch），起来了是新会话的终端（见最上面）
     */
    private suspend fun launch(model: AppModel, e: Bundle, id: String): TerminalSession? {
        var found: Pair<Peer, LaunchTemplate>? = null
        for (i in 0 until 60) {
            model.fetch()
            val s = model.state.value
            found = s.peers.firstNotNullOfOrNull { p -> s.launcher(p)?.info?.templates?.firstOrNull { it.id == id }?.let { p to it } }
            if (found != null) break
            delay(500)
        }
        val (peer, template) = found ?: run {
            say("launch fail no_template")
            return null
        }
        var account: LaunchAccount? = null
        val list = model.state.value.launcher(peer)?.info?.accountsFor(template)
        if (list != null) {
            val n = e.getString("launch-account")
            account = if (n != null) list.firstOrNull { it.name == n } else list.singleOrNull()
            if (account == null) {
                say("launch fail no_pick")
                return null
            }
        }
        var dir: String? = null
        if (template.pick) {
            model.fetchProjects(peer)
            val all = model.state.value.projects[peer.pid]?.dirs ?: run {
                say("launch fail no_projects " + (model.state.value.projectsFailure[peer.pid] ?: ""))
                return null
            }
            say("launch projects " + all.size)
            val want = e.getString("dir")
            dir = if (want != null) all.firstOrNull { it == want } else all.singleOrNull()
            if (dir == null) {
                say("launch fail no_project")
                return null
            }
        }
        val (cols, rows) = model.grid.forLaunch
        say("launch size " + cols + " " + rows)
        val why = model.launch(template, peer, account, dir, e.getString("line"))
        if (why != null) {
            say("launch fail " + why.first + " " + why.second)
            return null
        }
        val t = model.state.value.terminal ?: run {
            say("launch fail no_terminal")
            return null
        }
        say("launch ok " + t.session.sid)
        return t
    }

    /** --es resume（见最上面）：等电脑列出这个以前的会话（用量里的、评审导图上的），照「续接」那样请它接着（AppModel.resume），起来了是新会话的终端 */
    private suspend fun resumePast(model: AppModel, e: Bundle, id: String): TerminalSession? {
        var found: PastSession? = null
        for (i in 0 until 60) {
            model.fetch()
            val s = model.state.value
            for (p in s.peers) {
                val h = s.status(p) ?: continue
                val used = h.cost?.sessions?.firstOrNull { it.resume?.id == id }
                val reviewed = h.reviews.firstOrNull { it.resume?.id == id }
                val again = used?.resume ?: reviewed?.resume ?: continue
                found = if (used != null) PastSession(p, used.tool, again, used.topic, used.dir) else reviewed?.let { PastSession(p, it.tool, again, it.topic, it.dir) }
                if (found != null) break
            }
            if (found != null) break
            delay(500)
        }
        val past = found ?: run {
            say("resume fail no_past")
            return null
        }
        var account: AccountStatus? = null
        val n = e.getString("launch-account")
        if (n != null) {
            account = model.state.value.resumeAccounts(past).firstOrNull { it.name == n }
            if (account == null) {
                say("resume fail no_pick")
                return null
            }
        }
        val why = model.resume(past, account)
        if (why != null) {
            say("resume fail " + why.first + " " + why.second)
            return null
        }
        val t = model.state.value.terminal ?: run {
            say("resume fail no_terminal")
            return null
        }
        say("resume ok " + t.session.sid)
        return t
    }

    /** --es schedule（见最上面）：列表、任务、运行记录都等 App 自己去要（不替它刷新），改的都经按钮做的那几样（AppModel 的 saveScheduleTask、schedule……） */
    private suspend fun schedule(model: AppModel, e: Bundle, template: String) {
        val now = { model.state.value }
        fun fail(step: String, why: String? = null) = say("schedule fail " + step + " " + (why ?: now().toast?.text ?: ""))
        fun words(k: String) = (e.getString(k) ?: "").replace("\\n", "\n")
        fun shelf() = now().scheduleShelves.firstOrNull { it.canAdd }
        fun listed() = shelf()?.let { now().launcher(it.peer) }?.info?.templates?.firstOrNull { it.id == template }

        /** 填好开着的那一页、存：存好了它自己关掉，给出列表里新的那一份 */
        suspend fun save(change: (ScheduleDraft) -> ScheduleDraft): ScheduleTask? {
            val key = now().scheduleDraft?.key
            if (key == null) {
                fail("page")
                return null
            }
            model.updateScheduleDraft(key, change)
            val said = now().scheduleDraft?.prompt
            model.saveScheduleTask(key)
            val over = waitFor(60_000) { now().scheduleDraft.let { it == null || it.error != null } }
            val task = shelf()?.tasks?.firstOrNull { it.item.prompt == said }?.item
            val left = now().scheduleDraft
            if (!over || left != null || task == null) {
                fail("save", left?.error ?: left?.lacks)
                return null
            }
            return task
        }

        /** 现在就跑，等它收场，点开详情（全文要到了才有交给它的话） */
        suspend fun run(task: ScheduleTask, p: Peer): ScheduleRunPage? {
            val before = shelf()?.runs?.map { it.item.id }?.toSet() ?: emptySet()
            fun over() = shelf()?.runs?.firstOrNull { it.item.id !in before && !it.item.live }?.item
            model.schedule(ScheduleAsk.Run(task.id), p)
            if (!waitFor(90_000) { over() != null }) {
                fail("run")
                return null
            }
            over()?.let { model.openScheduleRun(it, p) }
            if (!waitFor(30_000) { now().scheduleRunFor?.run?.prompt != null }) {
                fail("log", now().scheduleRunFor?.error)
                return null
            }
            val page = now().scheduleRunFor ?: return null
            say("schedule ran " + page.run.state.raw + " " + page.run.files + " " + page.run.said)
            return page
        }
        model.setTab(AppTab.Sessions)
        model.setRemoteMode(RemoteMode.Schedule)
        if (!waitFor(90_000) { listed() != null }) return fail("list")
        val all = shelf() ?: return fail("list")
        val t = listed() ?: return fail("list")
        val p = all.peer
        say("schedule list " + all.tasks.size + " " + all.presets.size)
        model.newScheduleTask(null, p)
        val task = save { it.choose(t).copy(name = "整理", prompt = words("line")) } ?: return
        say("schedule added " + task.name + " " + (task.pick?.name ?: "-"))
        val one = run(task, p) ?: return
        delay(4_000)
        model.schedule(ScheduleAsk.Merge(one.run.id), p, one.key)
        if (!waitFor(60_000) { now().scheduleRunFor?.run?.fate == ScheduleFate.Merged }) return fail("merge")
        say("schedule merged")
        model.closeScheduleRun()
        model.editScheduleTask(task, p)
        val changed = save { it.copy(prompt = words("then")) } ?: return
        say("schedule edited")
        val two = run(changed, p) ?: return
        model.schedule(ScheduleAsk.Drop(two.run.id, granted = false), p, two.key)
        if (!waitFor(60_000) { now().scheduleRunFor?.ask != null }) return fail("ask")
        say("schedule asks " + now().scheduleRunFor?.ask?.title)
        model.answerScheduleDrop(two.key, true)
        if (!waitFor(60_000) { now().scheduleRunFor?.run?.fate == ScheduleFate.Dropped }) return fail("drop")
        say("schedule dropped")
        model.closeScheduleRun()
        model.schedule(ScheduleAsk.Remove(task.id), p)
        if (!waitFor(60_000) { shelf()?.tasks?.isEmpty() == true }) return fail("remove")
        say("schedule removed")
    }

    /**
     * 截图用（演示模式）：接入第一台电脑的一个会话（terminal-view 是只让看的那个，terminal-review 是并行评审有意见等着定的那个 Codex 会话：
     * 演示的 DemoReview），等演示的输出放完；terminal-keys 再收起键盘
     */
    private suspend fun demoTerminal(model: AppModel, screen: String) {
        val view = screen == "terminal-view"
        val review = screen == "terminal-review"
        var target: Pair<Peer, RemoteSession>? = null
        for (i in 0 until 50) {
            val s = model.state.value
            val p = s.peers.firstOrNull()
            target = p?.let { s.listings[it.pid] }?.sessions?.firstOrNull { it.attachable && it.info.viewOnly == view && (!review || it.info.review != null) }
                ?.let { p to it }
            if (target != null) break
            delay(100)
        }
        val (p, s) = target ?: return say("terminal fail no_session")
        model.attach(s, p, readOnly = false)
        if (screen == "terminal-full") model.setTerminalFullScreen(true)
        // 演示的输出一段一段地放，五秒多放完
        delay(6_500)
        if (screen == "terminal-keys") hideKeys(model)
        say("terminal ready")
    }

    /** 收起键盘（正在用的那个终端）：按键条留在终端下面（「一直显示按键条」），这时多一个回车；等它排好 */
    private suspend fun hideKeys(model: AppModel) {
        (model.state.value.terminal?.surface as? TermView)?.hideKeyboard()
        delay(1_000)
    }

    /**
     * 截图用（演示模式，平板分栏）：最多两格，接入各台电脑能接的会话里头两个（后接的那一格是正在用的），deck-full 再全屏显示，等演示的输出
     * 放完；deck-keys 再换到能打字的那一格、收起键盘
     */
    private suspend fun demoDeck(model: AppModel, screen: String) {
        for (i in 0 until 50) {
            if (model.state.value.fetchedAt != null) break
            delay(100)
        }
        val s = model.state.value
        if (!s.wide) return say("terminal fail narrow")
        // 和 iPhone 的 -screen deck 一样：各台电脑能接的会话里头两个
        val two = s.peers.flatMap { p -> s.listings[p.pid]?.sessions.orEmpty().filter { it.attachable }.map { p to it } }.take(2)
        if (two.size < 2) return say("terminal fail no_session")
        model.setDeckCells(2)
        for ((p, x) in two) model.attach(x, p, readOnly = false)
        // 全屏照人点的那样：两格先显示出来再全屏
        if (screen == "deck-full") {
            delay(1_000)
            model.setTerminalFullScreen(true)
        }
        delay(6_500)
        if (screen == "deck-keys") {
            model.state.value.terminals.firstOrNull { !it.readOnly }?.let { model.focus(it) }
            delay(500)
            hideKeys(model)
        }
        say("terminal ready")
    }

    /** --ez attach true 和接上以后的几项（见最上面） */
    private suspend fun terminal(e: Bundle, model: AppModel) {
        var target: Pair<Peer, RemoteSession>? = null
        for (i in 0 until 60) {
            model.fetch()
            val s = model.state.value
            target = (s.peers + s.shares).firstNotNullOfOrNull { p -> s.listings[p.pid]?.sessions?.firstOrNull { it.attachable }?.let { p to it } }
            if (target != null) break
            delay(500)
        }
        val (peer, session) = target ?: return say("attach fail no_session")
        say("session " + session.sid)
        model.attach(session, peer, readOnly = false)
        val t = model.state.value.terminal ?: return say("attach fail no_terminal")
        follow(e, model, t)
    }

    /** 接上以后（--ez attach true、--es launch）：连接的状态变一次说一次，接上了照最上面的先后做下面几项 */
    private suspend fun follow(e: Bundle, model: AppModel, t: TerminalSession) {
        var last = ""
        for (i in 0 until 300) {
            val now = word(t.state)
            if (now != last) {
                say("state " + now)
                last = now
            }
            if (t.isOpen || t.isClosed) break
            delay(100)
        }
        if (!t.isOpen) return
        e.getString("type")?.let { text ->
            delay(300)
            t.send(utf8(text + "\r"))
            say("typed")
        }
        e.getString("paste")?.let { text ->
            val v = t.surface as? TermView ?: return say("paste fail no_view")
            copyText(v.context, text + "\n")
            // 页面好了才贴得进去
            var pasted = false
            for (i in 0 until 100) {
                if (v.paste()) {
                    pasted = true
                    break
                }
                delay(100)
            }
            say(if (pasted) "pasted" else "paste fail")
            if (!pasted) return
        }
        if (e.getBoolean("keys") && !keys(t)) return
        if (e.getBoolean("wheel")) {
            var rolled = false
            for (i in 0 until 300) {
                if ((t.surface as? TermView)?.fingerDown(3) == true) {
                    rolled = true
                    break
                }
                delay(100)
            }
            say(if (rolled) "wheel" else "wheel fail")
            if (!rolled) return
        }
        if (e.getBoolean("swipe") && !swipe(t)) return
        if (e.getBoolean("leave")) leave(model, t)
    }

    /** --ez swipe true（见最上面） */
    private suspend fun swipe(t: TerminalSession): Boolean {
        val v = t.surface as? TermView
        if (v == null) {
            say("swiped fail no_view")
            return false
        }

        // 屏幕上每一行的字（页面回的：「选择文字」用的那一份，行尾的空白去掉了）
        suspend fun rows(): List<String> =
            withTimeoutOrNull(2_000) { suspendCancellableCoroutine<String> { c -> v.screenText { if (c.isActive) c.resume(it) } } }?.split('\n') ?: emptyList()

        // native：画在普通屏幕上的（不开鼠标上报、不进备用屏幕）
        suspend fun ready(native: Boolean = false): Boolean =
            rows().firstOrNull()?.contains("scroll ready") == true && (v.scrollTarget == ScrollTarget.Native) == native

        // 等到 ok（每 0.1 秒看一次），最多等 seconds 秒（照钟算：页面卡住时一次要等两秒）
        suspend fun until(seconds: Int, ok: suspend () -> Boolean): Boolean {
            val end = SystemClock.uptimeMillis() + seconds * 1000L
            while (SystemClock.uptimeMillis() < end) {
                if (ok()) return true
                delay(100)
            }
            return ok()
        }

        // 测试那头退出、马上再开下一个（第 0 行写着，和这一个不一样）
        suspend fun next(why: String, native: Boolean = false): Boolean {
            val first = rows().firstOrNull()
            if (until(30) { ready(native) && rows().firstOrNull() != first }) return true
            say("swiped fail " + why + " " + v.scrollTarget.name.lowercase() + " [" + (rows().firstOrNull() ?: "") + "]")
            return false
        }
        if (!until(30) { ready() }) {
            say("swiped fail not-ready")
            return false
        }
        delay(300)
        if (v.scrollTarget != ScrollTarget.Wheel) {
            say("swiped fail not-wheel " + v.scrollTarget.name.lowercase())
            return false
        }
        if (!swiped(v, 12.0, 0.4, 40.0, shots = true)) return false
        // 画面晚 80 毫秒传回来的：认出过会挪的那一块，一按下就盖上
        if (!next("not-lagged")) return false
        delay(300)
        if (!swiped(v, 24.0, 0.8, 30.0, shots = false)) return false
        // 再一个短的（中间那一下不一定看得到）
        if (!next("not-again")) return false
        // 方向键算打字（会话照最后打字的那一处排：列数照手机的，测试那头每开一个程序又照它的）：先打一个空格（那个程序不理它），等会话照手机
        // 排好、照新的大小画好（最后有字的那一行是 last）再拖
        suspend fun sized(last: String, native: Boolean = false): Boolean {
            t.send(byteArrayOf(0x20))
            if (!until(30) { v.shownGrid?.first == v.size.first && ready(native) && rows().lastOrNull { it.isNotBlank() }?.contains(last) == true }) {
                val g = v.shownGrid
                say("swiped fail not-sized " + g?.first + "x" + g?.second + " [" + (rows().lastOrNull() ?: "") + "]")
                return false
            }
            delay(300)
            return true
        }
        if (!sized("offset")) return false
        if (!swiped(v, 12.0, 0.3, 60.0, shots = false)) return false
        if (!swiped(v, -20.0, 0.3, -60.0, shots = false)) return false
        // 普通屏幕上自己滚的一块：像 Claude Code 的 /btw（一下方向键 3 行），像评审的窗口（一下几行写在键的修饰里，画面晚 80 毫秒）
        if (!next("not-btw", native = true) || !sized("to scroll", native = true)) return false
        if (!swiped(v, 12.0, 0.5, 30.0, shots = false, name = "swipe-btw")) return false
        if (!next("not-pane", native = true) || !sized("╰", native = true)) return false
        if (!swiped(v, 12.0, 0.5, 30.0, shots = false, name = "swipe-pane")) return false
        // xterm.js 自己的回滚：等屏幕上是 flood 写的那几行（最后一行是 <flooded>）、不收滚轮方向键的普通屏幕
        fun flooded(s: String?): Int? = s?.let { Regex("^line (\\d{6}) of the flood$").find(it) }?.groupValues?.get(1)?.toInt()
        if (!until(60) { v.scrollTarget == ScrollTarget.Native && flooded(rows().firstOrNull()) != null && rows().any { it.contains("<flooded>") } }) {
            say("swiped fail not-flooded " + v.scrollTarget.name.lowercase() + " [" + (rows().firstOrNull() ?: "") + "]")
            return false
        }
        delay(500)
        val from = flooded(rows().firstOrNull()) ?: -1
        val native = swipedLocal(v, 30.0, 0.5, 30.0, "native", from) { flooded(rows().firstOrNull()) } ?: return false
        // 甩回最下面、拉过头：停在最下面（屏幕最上面那一行又是拖以前的那一行）
        return swipedLocal(v, -(native + 8.0), 0.4, -30.0, null, from) { flooded(rows().firstOrNull()) } != null
    }

    /** 拖一下 xterm.js 自己的回滚，停稳了说出来，后面带上现在屏幕最上面那一行（top）、拖以前的（from）；回那一次翻了几行（不成是 null） */
    private suspend fun swipedLocal(v: TermView, rows: Double, seconds: Double, fling: Double, shots: String?, from: Int, top: suspend () -> Int?): Int? {
        val got = CompletableDeferred<String>()
        v.testSwipe(rows, seconds, fling, halfway = { if (shots != null) shot("$shots-1") }, done = { got.complete(it) })
        val s = withTimeoutOrNull(30_000) { got.await() } ?: "no timeout"
        if (s.startsWith("no")) {
            say("swiped fail $s")
            return null
        }
        if (shots != null) shot("$shots-2")
        say("swiped $s top ${top() ?: -1} from $from")
        return s.substringBefore(' ').toIntOrNull()
    }

    /** 拖一下（TermView.testSwipe），停稳了说出来 */
    private suspend fun swiped(v: TermView, rows: Double, seconds: Double, fling: Double, shots: Boolean, name: String? = null): Boolean {
        val got = CompletableDeferred<String>()
        v.testSwipe(rows, seconds, fling, halfway = { (if (shots) "swipe-1" else name)?.let { shot(it) } }, done = { got.complete(it) })
        val s = withTimeoutOrNull(30_000) { got.await() } ?: "no timeout"
        if (shots) shot("swipe-2")
        say(if (s.startsWith("no")) "swiped fail " + s else "swiped " + s)
        return !s.startsWith("no")
    }

    /**
     * 截整个窗口（PixelCopy：WebView 里画的、盖在终端上的那一层都在）存成 App 缓存目录里的 名字.png（tests/android_kit.rs 经 run-as 拿走；
     * iPhone 的 shot）
     */
    private fun shot(name: String) {
        val a = activity?.get() ?: return
        val w = a.window
        val d = w.decorView
        if (d.width <= 0 || d.height <= 0) return
        val bmp = Bitmap.createBitmap(d.width, d.height, Bitmap.Config.ARGB_8888)
        val file = File(a.cacheDir, "$name.png")
        PixelCopy.request(w, bmp, { code ->
            if (code == PixelCopy.SUCCESS) {
                scope.launch(Dispatchers.IO) {
                    // 存不下就少一张图（不让 App 崩）
                    runCatching { file.outputStream().use { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) } }.onFailure { Log.w(TAG, "shot $name: $it") }
                }
            }
        }, Handler(Looper.getMainLooper()))
    }

    private fun word(s: Attachment.State): String =
        when (s) {
            Attachment.State.Connecting -> "connecting"
            Attachment.State.Open -> "open"
            Attachment.State.Retrying -> "retrying"
            is Attachment.State.Closed -> "closed " + s.why
        }

    /** 按键条、「快捷键」菜单：照会话里的程序现在要的写法发（宿主那头的终端把收到的回显出来，测试照它对） */
    private suspend fun keys(t: TerminalSession): Boolean {
        val v = t.surface as? TermView
        if (v == null || !v.tapAll("Esc", "Shift Tab", "/", "上") || !v.shortcut("选模型") || !v.tapAll("换行")) {
            say("keys fail no_key")
            return false
        }
        say("keys legacy")
        t.send(utf8("kitty\r"))
        var on = false
        for (i in 0 until 300) {
            delay(100)
            if (v.kittyFlags != 0) {
                on = true
                break
            }
        }
        if (!on) {
            say("keys fail no_kitty")
            return false
        }
        if (!v.tapAll("Esc", "Shift Tab", "换行")) {
            say("keys fail no_key")
            return false
        }
        // 开了 kitty 键盘协议的换行不是 LF：再按一下按键条上的回车把这一行交出去（不然留在那头的行缓冲里，后面敲的命令就对不上了）。
        // 那个回车出不出来是界面照 TermInput.keyBar 定的（TermInputTest），这里像别的键一样直接按
        if (!v.tapAll("回车")) {
            say("keys fail no_key")
            return false
        }
        say("keys kitty")
        return true
    }

    /** 像手指那样依次点按键条上的这几个键（按读屏念的找，没有另给的是键上的字）；有一个找不到回 false */
    private fun TermView.tapAll(vararg names: String): Boolean {
        val bar = listOf(KeyBarKeys.esc, KeyBarKeys.ctrl, KeyBarKeys.enter) + KeyBarKeys.middle + KeyBarKeys.arrows
        for (n in names) tap(bar.firstOrNull { it.name == n } ?: return false)
        return true
    }

    /** 点「快捷键」菜单里的这一项 */
    private fun TermView.shortcut(title: String): Boolean {
        val s = Shortcuts.groups(session.session.info.tool).flatMap { it.items }.firstOrNull { it.title == title } ?: return false
        press(s.key)
        return true
    }

    /** 像手指往下拖了 rows 行（往回看）：会话开了鼠标上报时是滚轮（回 true），没开时不动（回 false） */
    private fun TermView.fingerDown(rows: Int): Boolean {
        if (scrollTarget != ScrollTarget.Wheel) return false
        scrollLines(-rows, width / 2f, height / 2f)
        return true
    }

    /** --ez leave true：返回会话列表就断开（和 iPhone 一样），服务器上这台手机的那一处接入跟着没了 */
    private suspend fun leave(model: AppModel, t: TerminalSession) {
        val sid = t.session.sid

        fun viewers(): String = model.state.value.listings[t.peer.pid]?.sessions?.firstOrNull { it.sid == sid }?.viewers?.toString() ?: "none"
        // 先查一次（别处正在查的话等它查完）：接着时服务器数的接入
        val before = model.state.value.fetchedAt
        for (i in 0 until 50) {
            model.fetch()
            if (model.state.value.fetchedAt != before) break
            delay(200)
        }
        say("attached viewers " + viewers())
        // 像按了返回：经 Activity 的返回分发（终端那一页的 BackHandler 接着）
        val a = activity?.get() ?: return say("left fail no_activity")
        a.onBackPressedDispatcher.onBackPressed()
        for (i in 0 until 100) {
            if (model.state.value.terminal == null) break
            delay(100)
        }
        if (model.state.value.terminal != null) return say("left fail 1")
        say("left ok")
        val left = nowEpoch()
        var first: Pair<String, Double>? = null
        for (i in 0 until 300) {
            val at = model.state.value.fetchedAt
            if (at != null && at > left) {
                first = viewers() to at - left
                break
            }
            delay(100)
        }
        val f = first ?: return say("left viewers fail")
        if (f.first == "0") return say("left viewers 0")
        // 还算着：接着查，看多久以后才没了（失败时一起说出来：是等得不够，还是别的）
        var gone: Double? = null
        for (i in 0 until 40) {
            delay(250)
            model.fetch()
            if (viewers() == "0") {
                gone = nowEpoch() - left
                break
            }
        }
        say(
            "left viewers " + f.first + "（返回后 " + "%.2f".format(f.second) + " 秒查到；" +
                (gone?.let { "%.2f".format(it) + " 秒时没了" } ?: "10 秒内一直在") + "）",
        )
    }

    private fun phase(p: PairPhase?): String =
        when (p) {
            null -> "none"
            PairPhase.Choosing -> "choosing"
            is PairPhase.Confirm -> "confirm " + p.invite.machine
            is PairPhase.Working -> "working"
            is PairPhase.Done -> "done " + p.peer.pid
            is PairPhase.Failed -> "failed " + p.message
        }

    /** 等每台配对的电脑都查到（最多一分钟），一台一行 */
    private suspend fun list(model: AppModel) {
        repeat(120) {
            model.fetch()
            val s = model.state.value
            if (s.peers.isNotEmpty() && s.peers.all { s.listings.containsKey(it.pid) }) {
                for (p in s.peers) say("list " + p.pid + " " + describe(s.listings.getValue(p.pid)))
                return
            }
            delay(500)
        }
        say("list fail none")
    }

    /** 第一台电脑的会话照现在的先后（拖动排过的） */
    private suspend fun order(model: AppModel) {
        repeat(50) {
            val s = model.state.value
            val l = s.peers.firstOrNull()?.let { s.listings[it.pid] }
            if (l != null) {
                say("order " + s.sessions(l).joinToString(",") { it.sid })
                return
            }
            delay(100)
        }
        say("order fail none")
    }

    private fun describe(l: PeerListing): String {
        l.failure?.let { return "fail " + it.code }
        if (l.gone) return "gone"
        val rows = l.sessions.joinToString(",") { it.sid + ":" + if (it.attachable) "on" else if (it.busy) "busy" else "off" }
        return (l.sessions.size.toString() + " " + rows).trim()
    }

    /** 确认那一页（经链接打开时）截图用的链接：演示的服务器、随便的指纹和配对码 */
    private fun demoLink(): String {
        fun pct(s: String) = s.toByteArray().joinToString("") { b ->
            val c = b.toInt() and 0xff
            if (c in 0x30..0x39 || c in 0x41..0x5a || c in 0x61..0x7a || c == 0x2d || c == 0x2e || c == 0x5f || c == 0x7e) c.toChar().toString() else "%%%02X".format(c)
        }
        val pin = "sha256//" + "A".repeat(43) + "="
        return "cca-remote://pair?v=1&u=" + pct("https://demo.example.com") + "&p=" + pct(pin) + "&c=ABCD-EFGH-JKMN-PQRS&n=" + pct("工作室的 Mac mini") + "&t=" + pct("示例 Team")
    }

    /**
     * 密钥库和封好的密钥文件（Store.kt）在这台机器上真的用得了：封了能开、换了实例（重新从密钥库取钥匙、从文件读）还能开、文件里两项对调了
     * 开不了、上面的 RemoteClient 重开以后还是同一个身份。用一把单独的钥匙、一个临时目录，试完删掉
     */
    private fun storeTest(ctx: Context): String {
        val alias = "cca.remote.selftest"
        val dir = File(ctx.cacheDir, "selftest")
        dir.deleteRecursively()
        try {
            val idKey = "id https://example.com"
            val pKey = "p " + "ab".repeat(16)
            val secret = random(32)
            FileStore(dir, KeystoreBox(alias)).apply {
                setSecret(idKey, secret)
                setSecret(pKey, random(32))
            }
            val again = FileStore(dir, KeystoreBox(alias))
            if (again.secret(idKey)?.contentEquals(secret) != true) return "fail reopen"
            again.setSecret(pKey, null)
            if (FileStore(dir, KeystoreBox(alias)).secret(pKey) != null) return "fail delete"
            FileStore(dir, KeystoreBox(alias)).setSecret(pKey, random(32))
            val f = File(dir, "secrets.json")
            val m = jsonObject(Json.parse(f.readBytes())) ?: return "fail file"
            f.writeBytes(Json.bytes(mapOf(idKey to m[pKey], pKey to m[idKey])))
            val swapped = FileStore(dir, KeystoreBox(alias))
            if (swapped.secret(idKey) != null || swapped.secret(pKey) != null) return "fail swapped"
            val server = ServerRef.of("https://example.com", emptyList()) ?: return "fail server"
            val ids = File(dir, "client")
            val one = RemoteClient(FileStore(ids, KeystoreBox(alias)), "x").fingerprint(server)
            val two = RemoteClient(FileStore(ids, KeystoreBox(alias)), "x").fingerprint(server)
            if (one == null || one != two) return "fail identity"
            return "ok"
        } catch (e: Exception) {
            return "fail " + e.javaClass.simpleName + " " + e.message
        } finally {
            dir.deleteRecursively()
            try {
                KeyStore.getInstance(KeystoreBox.PROVIDER).apply { load(null) }.deleteEntry(alias)
            } catch (e: Exception) {
                say("selftest cleanup " + e.javaClass.simpleName)
            }
        }
    }
}
