package com.cca.remote

import android.view.KeyEvent
import com.cca.remote.kit.Peer
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.SessionInfo
import com.cca.remote.model.AppState
import com.cca.remote.model.AppTab
import com.cca.remote.model.KeyCommand
import com.cca.remote.model.LaunchTarget
import com.cca.remote.model.TerminalSession
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/** 接着键盘时的快捷键（iPad 的 CcaApp.commands）：哪个键是哪一个，什么时候用得了 */
class KeyCommandTest {
    private val server = ServerRef.of("https://example.com", emptyList()) ?: throw AssertionError("服务器")
    private val peer = Peer("p".repeat(32), "SHA256:x", "工作室的 Mac", 0.0, server, "示例 Team")
    private val scope = CoroutineScope(Dispatchers.Unconfined)

    private fun term(n: Int) =
        TerminalSession(Links(), peer, RemoteSession(n.toString().repeat(32), SessionInfo("m", "claude", "工作", "~/srv/api", 0.0, false), true, 0), false, scope)

    private fun of(code: Int, shift: Boolean = false, ctrl: Boolean = true, alt: Boolean = true, meta: Boolean = false) =
        KeyCommand.of(code, meta, shift, ctrl, alt)

    @Test
    fun keysLikeTheIpadMenu() {
        assertEquals(KeyCommand.Settings, of(KeyEvent.KEYCODE_COMMA))
        assertEquals(KeyCommand.Refresh, of(KeyEvent.KEYCODE_R))
        assertEquals(KeyCommand.NextTerminal, of(KeyEvent.KEYCODE_RIGHT_BRACKET, shift = true))
        assertEquals(KeyCommand.PreviousTerminal, of(KeyEvent.KEYCODE_LEFT_BRACKET, shift = true))
        assertEquals(KeyCommand.FullScreen, of(KeyEvent.KEYCODE_ENTER))
        assertEquals("小键盘的回车也算", KeyCommand.FullScreen, of(KeyEvent.KEYCODE_NUMPAD_ENTER))
        assertEquals("iPad「帮助」菜单的新手教程（⇧⌘/）", KeyCommand.Tutorial, of(KeyEvent.KEYCODE_SLASH, shift = true))
        assertNull(of(KeyEvent.KEYCODE_SLASH))
        assertEquals(
            listOf(AppTab.Overview, AppTab.Stats, AppTab.Cost, AppTab.Sessions, AppTab.Sharing),
            (KeyEvent.KEYCODE_1..KeyEvent.KEYCODE_5).map { of(it)?.tab },
        )
        assertNull("要 Ctrl、Alt 一起", of(KeyEvent.KEYCODE_R, alt = false))
        assertNull(of(KeyEvent.KEYCODE_R, ctrl = false))
        assertNull("多了 Shift 不算", of(KeyEvent.KEYCODE_R, shift = true))
        assertNull("少了 Shift 不算", of(KeyEvent.KEYCODE_RIGHT_BRACKET))
        assertNull("带 Meta 的不算（系统留着自己用，到不了 App）", of(KeyEvent.KEYCODE_R, meta = true))
        assertNull(of(KeyEvent.KEYCODE_6))
        assertEquals("各不相同", KeyCommand.entries.size, KeyCommand.entries.map { it.keyCode to it.shift }.toSet().size)
    }

    @Test
    fun enabledLikeTheIpadMenu() {
        val none = AppState()
        assertTrue("没配对过也能打开设置", KeyCommand.Settings.enabled(none, home = true))
        assertTrue("没配对过也能看新手教程", KeyCommand.Tutorial.enabled(none, home = false))
        assertEquals("新手教程", KeyCommand.Tutorial.title(none))
        assertTrue("新手引导盖着", none.copy(guideOpen = true).covered)
        assertFalse(KeyCommand.Tutorial.enabled(none.copy(guideOpen = true), home = true))
        assertFalse(KeyCommand.Settings.enabled(none.copy(guideOpen = true), home = true))
        assertFalse(KeyCommand.Refresh.enabled(none, home = true))
        assertFalse(KeyCommand.Overview.enabled(none, home = true))
        val paired = AppState(peers = listOf(peer))
        assertTrue(KeyCommand.Refresh.enabled(paired, home = true))
        assertTrue(KeyCommand.Sharing.enabled(paired, home = false))
        assertFalse("没在看终端", KeyCommand.FullScreen.enabled(paired, home = true))
        // 手机上看着终端：全屏用得了，没得换；盖着底下那几页，设置用不了
        val a = term(1)
        val phone = paired.copy(terminals = listOf(a), terminal = a)
        assertTrue(KeyCommand.FullScreen.enabled(phone, home = true))
        assertFalse(KeyCommand.NextTerminal.enabled(phone, home = true))
        assertFalse(KeyCommand.Settings.enabled(phone, home = true))
        assertFalse(KeyCommand.Tutorial.enabled(phone, home = true))
        assertTrue("整页的终端盖在设置那一页上面也看得见", KeyCommand.FullScreen.enabled(phone, home = false))
        assertTrue(phone.covered)
        assertFalse("终端不算盖着终端的那一页", phone.overlaid)
        assertEquals("全屏显示远程会话", KeyCommand.FullScreen.title(phone))
        assertEquals("退出全屏显示", KeyCommand.FullScreen.title(phone.copy(terminalFullScreen = true)))
        // 平板分栏、在「远程会话」：两个能换；不在底下那几页（设置）时不换、不全屏
        val c = term(2)
        val deck = paired.copy(wide = true, tab = AppTab.Sessions, terminals = listOf(a, c), terminal = c)
        assertTrue(KeyCommand.NextTerminal.enabled(deck, home = true))
        assertTrue(KeyCommand.PreviousTerminal.enabled(deck, home = true))
        assertTrue(KeyCommand.FullScreen.enabled(deck, home = true))
        assertTrue("分栏不盖着", KeyCommand.Settings.enabled(deck, home = true))
        assertFalse(KeyCommand.NextTerminal.enabled(deck, home = false))
        assertFalse(KeyCommand.FullScreen.enabled(deck, home = false))
        assertFalse("在别的页：分栏的终端不算看着", KeyCommand.FullScreen.enabled(deck.copy(tab = AppTab.Overview), home = true))
        assertFalse("新建会话那一页盖着", KeyCommand.Settings.enabled(paired.copy(launchFor = LaunchTarget(peer, null)), home = true))
        assertTrue("盖着分栏：终端不收按键", deck.copy(launchFor = LaunchTarget(peer, null)).overlaid)
        assertTrue("新手引导盖着分栏：终端不收按键", deck.copy(guideOpen = true).overlaid)
        assertTrue("分栏里也能打开新手教程", KeyCommand.Tutorial.enabled(deck, home = true))
        assertFalse(deck.overlaid)
        assertEquals("总览", KeyCommand.Overview.title(paired))
    }
}
