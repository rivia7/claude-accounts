package com.cca.remote.model

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/**
 * 提示卡片（ui/Guide.kt 的 TipCard）是哪一页的那一张。key 记在设置里（关掉了哪几张），不能改：改了，点过「知道了」的又会出来；
 * 和 iPhone、Mac App 的同一页同一个值
 */
enum class Tip(val key: String) {
    Office("office-page"),
    Account("account-page"),
    UsageStats("usage-stats-page"),
    CostStats("cost-stats-page"),
    CostSessions("cost-sessions-page"),

    /** 「会话与评审」页的「评审导图」 */
    ReviewMap("review-map"),
}

/**
 * 给新手的引导（iPhone 的 Guide，ios/App/Views/Guide.swift）：第一次进来（配对好、进了演示）时的新手教程（ui/Guide.kt 的 TutorialCard，
 * 设置里的「新手教程」能再看），升级后第一次打开时的「更新了什么」（WhatsNew，设置里的「更新说明」能再看），各页顶上的提示卡片点没点「知道了」。
 * 记在设置里（guide.tutorialDone、guide.dismissedTips、guide.whatsNewSeen：和 iPhone、Mac App 同名）；演示模式只记在内存里（像刚装好：
 * 教程没看过、提示卡片都在），退出演示时丢掉。Android 版一开始就有引导：没有 iPhone 那条「有引导以前就配对过的不给教程」。
 * 弹着、收起时告诉 shown（AppModel：AppState.guideOpen）。都在主线程上调
 */
class Guide(
    private val prefs: Prefs,
    private val appVersion: String,
    private val notes: List<ReleaseNote> = WhatsNew.all,
    private val shown: (Boolean) -> Unit = {},
) {
    /** 弹着的引导：新手教程，或者这几条更新说明（最新的在前） */
    sealed interface Sheet {
        data object Tutorial : Sheet

        data class Notes(val notes: List<ReleaseNote>) : Sheet
    }

    /** sheet：弹着的（没弹是 null）；step：在第几张（从 0 起）；tutorialDone：教程看过、跳过过；dismissedTips：关掉了哪几张提示卡片（Tip.key） */
    data class State(val sheet: Sheet? = null, val step: Int = 0, val tutorialDone: Boolean = false, val dismissedTips: Set<String> = emptySet()) {
        fun shows(tip: Tip): Boolean = tip.key !in dismissedTips
    }

    private val mutable = MutableStateFlow(State())
    val state: StateFlow<State> = mutable.asStateFlow()

    /** 看过哪一版的「更新了什么」（WhatsNew.onLaunch 记下的那一版） */
    private var whatsNewSeen: String? = null

    /** 演示模式：只记在内存里 */
    private var memory = false

    /** 这一次（打开 App、进出演示以后）已经看过要不要自己弹了 */
    private var started = false

    /** 自己弹（新手教程、更新了什么）：调试版的 TestDriver（截图、模拟器里的端到端）不弹 */
    var automatic = true

    init {
        load(demo = false)
    }

    /** 进、出演示模式（AppModel.switchBackend）：换一份记法，收起弹着的，底下那几页出来时再看要不要弹 */
    fun reset(demo: Boolean) {
        started = false
        load(demo)
    }

    private fun load(demo: Boolean) {
        memory = demo
        whatsNewSeen = if (demo) null else prefs.get(SEEN)
        val tips = if (demo) emptySet() else prefs.get(TIPS)?.split(',')?.filter { it.isNotEmpty() }?.toSet() ?: emptySet()
        put(State(tutorialDone = !demo && prefs.get(DONE) == "1", dismissedTips = tips))
    }

    private fun put(s: State) {
        val was = mutable.value.sheet != null
        mutable.value = s
        if (was != (s.sheet != null)) shown(s.sheet != null)
    }

    private fun save(key: String, value: String?) {
        if (!memory) prefs.set(key, value)
    }

    /**
     * 底下那几页出来了、上面没有别的（ui/Root.kt）：第一次是新手教程（看过、跳过过的不再自己弹）；升级了是没看过的那几条更新说明
     * （WhatsNew.onLaunch：给了就记作看过）。打开 App 以后（进出演示也算一次）只看一次
     */
    fun startIfNeeded() {
        val s = mutable.value
        if (!automatic || started || s.sheet != null) return
        started = true
        val r = WhatsNew.onLaunch(s.tutorialDone, whatsNewSeen, appVersion, notes)
        r.seen?.let {
            whatsNewSeen = it
            save(SEEN, it)
        }
        if (!s.tutorialDone) openTutorial() else showNotes(r.show)
    }

    fun openTutorial(at: Int = 0) = put(mutable.value.copy(sheet = Sheet.Tutorial, step = at))

    /** 看完或跳过（返回、点外面也算）：记下来，以后不再自己弹 */
    fun finishTutorial() {
        save(DONE, "1")
        val s = mutable.value
        put(s.copy(tutorialDone = true, sheet = if (s.sheet == Sheet.Tutorial) null else s.sheet))
    }

    /** 设置里的「更新说明」：都能翻（最新的在前） */
    fun openWhatsNew() = showNotes(WhatsNew.history(appVersion, notes))

    fun showNotes(list: List<ReleaseNote>) {
        if (list.isNotEmpty()) put(mutable.value.copy(sheet = Sheet.Notes(list), step = 0))
    }

    /** 翻到了第几张（ui/Guide.kt：左右划、点按钮、点下面的点） */
    fun setStep(k: Int) {
        if (mutable.value.step != k) mutable.value = mutable.value.copy(step = k)
    }

    /** 收起来了（按钮、返回、点外面）：教程记作看过；更新说明收起 */
    fun dismissSheet() {
        if (mutable.value.sheet == Sheet.Tutorial) finishTutorial() else put(mutable.value.copy(sheet = null))
    }

    fun dismiss(tip: Tip) {
        val tips = mutable.value.dismissedTips + tip.key
        save(TIPS, tips.sorted().joinToString(","))
        put(mutable.value.copy(dismissedTips = tips))
    }

    /** 设置里的「重新显示提示卡片」 */
    fun resetTips() {
        save(TIPS, null)
        put(mutable.value.copy(dismissedTips = emptySet()))
    }

    companion object {
        const val DONE = "guide.tutorialDone"

        /** 关掉了哪几张提示卡片（Tip.key，逗号隔开、排好） */
        const val TIPS = "guide.dismissedTips"

        /** 看过哪一版的「更新了什么」（App 的版本号） */
        const val SEEN = "guide.whatsNewSeen"
    }
}
