package com.cca.remote.model

import android.view.KeyEvent

/**
 * 接着键盘时的快捷键（iPad 的 CcaApp.commands，和 Mac App 菜单里的同一套）：iPad 的 ⌘ 在这边是 Ctrl+Alt。Android 把带 Meta（Apple 键盘的 ⌘、
 * PC 键盘的 Win 键）的组合键留给系统，普通的 App 收不到（PhoneWindowManager 的「Reserve all the META modifier combos」，要系统才有的权限才放行；
 * 模拟器里按过）；Ctrl 加一个键在终端里另有用处（Ctrl+R 是 shell 往回搜），Ctrl+Alt 和 Android 上的终端 Termux 一样。MainActivity.dispatchKeyEvent
 * 在终端之前先看，用不了的（灰的）照常往下交给终端；Meta+/ 弹出的系统快捷键列表里也列着（onProvideKeyboardShortcuts）。
 * iPad「帮助」菜单里有快捷键的只有新手教程（⇧⌘/）；更新说明、重新显示提示卡片在设置的「帮助」里（Android 没有菜单栏）
 */
enum class KeyCommand(val keyCode: Int, val shift: Boolean = false, val tab: AppTab? = null) {
    Settings(KeyEvent.KEYCODE_COMMA),
    Refresh(KeyEvent.KEYCODE_R),
    NextTerminal(KeyEvent.KEYCODE_RIGHT_BRACKET, shift = true),
    PreviousTerminal(KeyEvent.KEYCODE_LEFT_BRACKET, shift = true),
    FullScreen(KeyEvent.KEYCODE_ENTER),
    Overview(KeyEvent.KEYCODE_1, tab = AppTab.Overview),
    Stats(KeyEvent.KEYCODE_2, tab = AppTab.Stats),
    Cost(KeyEvent.KEYCODE_3, tab = AppTab.Cost),
    Sessions(KeyEvent.KEYCODE_4, tab = AppTab.Sessions),
    Sharing(KeyEvent.KEYCODE_5, tab = AppTab.Sharing),
    Tutorial(KeyEvent.KEYCODE_SLASH, shift = true);

    /** 菜单、快捷键列表里的说法（和 iPad 的菜单一样；全屏那一项照现在全屏没有） */
    fun title(s: AppState): String = when (this) {
        Settings -> "设置…"
        Refresh -> "刷新"
        NextTerminal -> "下一个远程会话"
        PreviousTerminal -> "上一个远程会话"
        FullScreen -> if (s.terminalFullScreenShown) "退出全屏显示" else "全屏显示远程会话"
        Tutorial -> "新手教程"
        else -> tab?.title ?: name
    }

    /**
     * 现在能不能用（iPad 菜单里灰的那几项）。home：在底下那几页（不在设置、开源许可那一页；平板分栏在底下那几页里，手机上整页的终端
     * 盖在最上面、在设置那一页上面也看得见）。设置、新手教程在盖着手机上的终端、配对、新建会话、调整顺序、新手引导那一整页时用不了（iPhone 的
     * 设置是弹在最上面的一页，Android 的设置推在底下那几页的导航里，会被盖住；新手引导和那几页一样盖在上面，一次只盖一层）
     */
    fun enabled(s: AppState, home: Boolean): Boolean = when (this) {
        Settings, Tutorial -> !s.covered
        Refresh -> s.peers.isNotEmpty()
        NextTerminal, PreviousTerminal -> home && s.canCycleTerminals
        FullScreen -> (home || !s.wide) && s.viewingTerminal
        else -> s.peers.isNotEmpty()
    }

    companion object {
        /** 这一下按的是哪一个：Ctrl+Alt 加上这个键（有的要 Shift），不带 Meta；小键盘的回车也算回车 */
        fun of(keyCode: Int, meta: Boolean, shift: Boolean, ctrl: Boolean, alt: Boolean): KeyCommand? {
            if (!ctrl || !alt || meta) return null
            val code = if (keyCode == KeyEvent.KEYCODE_NUMPAD_ENTER) KeyEvent.KEYCODE_ENTER else keyCode
            return entries.firstOrNull { it.keyCode == code && it.shift == shift }
        }
    }
}
