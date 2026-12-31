package com.cca.remote.ui

import android.view.HapticFeedbackConstants
import android.view.SoundEffectConstants
import android.view.View
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.interaction.collectIsPressedAsState
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalView
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.Density
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.window.PopupProperties
import com.cca.remote.kit.Shortcuts
import com.cca.remote.kit.TermKey
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch

/** 按键条上的一个键：读屏念的（name，没有另给的是键上的字）、键上的字或者图标、按的是什么（null 是 Ctrl）；quiet 是功能键（深一点） */
class BarKey(val name: String, val label: String?, val glyph: Glyph?, val key: TermKey?, val quiet: Boolean)

/** 按键条上的键：和 iPhone 的 KeyBar 一样的几个、一样的先后 */
object KeyBarKeys {
    val esc = BarKey("Esc", "Esc", null, TermKey.esc, quiet = true)
    val ctrl = BarKey("Ctrl", "Ctrl", null, null, quiet = true)

    /** 中间左右划得动的那一截：⇧Tab（三个工具都是切换模式）、换行（Ctrl+J：换行不发出去）、Tab、要切到符号键盘才有的几个字 */
    val middle: List<BarKey> = listOf(
        BarKey("Shift Tab", "⇧Tab", null, TermKey.shiftTab, quiet = true),
        BarKey("换行", "换行", null, TermKey.newline, quiet = true),
        BarKey("Tab", "Tab", null, TermKey.tab, quiet = true),
    ) + "/@!?~|-".map { BarKey(it.toString(), it.toString(), null, TermKey(TermKey.Base.Char(it.code)), quiet = false) }

    /**
     * 回车（发出去；「换行」是 Ctrl+J，不发出去）：按键条在、键盘不在时才有（「一直显示按键条」开着、软键盘没出来、也没接着实体键盘：
     * TermInput.keyBar），排在中间那一截最前面。键盘在时用键盘上的
     */
    val enter = BarKey("回车", null, Glyph.Return, TermKey(TermKey.Base.Enter), quiet = true)

    /** 右边钉着的方向键：按下就算，按住连发 */
    val arrows: List<BarKey> = listOf(
        BarKey("左", null, Glyph.ArrowLeft, TermKey(TermKey.Base.Left), quiet = true),
        BarKey("下", null, Glyph.ArrowDown, TermKey(TermKey.Base.Down), quiet = true),
        BarKey("上", null, Glyph.ArrowUp, TermKey(TermKey.Base.Up), quiet = true),
        BarKey("右", null, Glyph.ArrowRight, TermKey(TermKey.Base.Right), quiet = true),
    )
}

/** 按了按键条上的这个键（手指点的、TestDriver 点的都走这里）：Ctrl 是亮、灭，别的照会话里的程序现在要的写法发出去 */
fun TermView.tap(k: BarKey) {
    val key = k.key
    if (key == null) ctrl = !ctrl else press(key)
}

/** 按键条的底色（终端下面、键盘上面那一条：终端那一页总是深色；iPhone 放在页面里的那一条是同一个颜色） */
private val BAR = Color(0xFF26262A)

/**
 * 终端下面的那一排键（iPhone 的 KeyBar）：手机键盘上没有、三个工具常用的键。左边钉着 Esc、Ctrl，右边钉着「快捷键」（这个会话的
 * 工具常用的快捷键：kit 的 Shortcuts）和方向键；中间这一截左右划得动。Ctrl 是粘的：点一下亮起来，下一个在键盘上打的字带上 Ctrl，
 * 用掉就灭；这一排别的键不带它。中间那一截手指在键上划是滚动，抬起来才算按；方向键按下就算、按住 0.45 秒以后连发。
 * 按了什么交给 TermView（tap、press）：照会话里的程序现在要的写法（kitty 键盘协议开没开）编成字节发出去。
 *
 * 出不出来见 TermInput.keyBar：「一直显示按键条」开着时（默认，终端的菜单里关得掉）软键盘收起来以后也在终端下面，不弹键盘也按得到
 * 方向键、Esc、Tab（Antigravity 的 /btw、要选一项的那几问都是照方向键翻）；这时没有键盘上的回车，中间那一截最前面多一个回车（enter）
 */
@Composable
fun KeyBar(view: TermView, tool: String, tablet: Boolean, enter: Boolean = false) {
    val host = LocalView.current
    val space = Arrangement.spacedBy(if (tablet) 8.dp else 4.dp)

    fun hit(k: BarKey) {
        click(host)
        view.tap(k)
    }
    Row(
        Modifier.fillMaxWidth().height(if (tablet) 54.dp else 44.dp).background(BAR).padding(horizontal = if (tablet) 8.dp else 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(horizontalArrangement = space, verticalAlignment = Alignment.CenterVertically) {
            Key(KeyBarKeys.esc, tablet) { hit(KeyBarKeys.esc) }
            Key(KeyBarKeys.ctrl, tablet, lit = view.ctrl, hint = "下一个在键盘上打的字带上 Ctrl") { hit(KeyBarKeys.ctrl) }
        }
        Spacer(Modifier.width(if (tablet) 10.dp else 6.dp))
        Row(
            Modifier.weight(1f).horizontalScroll(rememberScrollState()),
            horizontalArrangement = space,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (enter) Key(KeyBarKeys.enter, tablet) { hit(KeyBarKeys.enter) }
            for (k in KeyBarKeys.middle) Key(k, tablet) { hit(k) }
        }
        Spacer(Modifier.width(if (tablet) 10.dp else 6.dp))
        Row(horizontalArrangement = space, verticalAlignment = Alignment.CenterVertically) {
            ShortcutKey(tool, tablet) {
                click(host)
                view.press(it)
            }
            for (k in KeyBarKeys.arrows) Key(k, tablet, onRepeat = { view.tap(k) }) { hit(k) }
        }
    }
}

/** 键盘的按键声、震动（照系统的设置；连发的那几下不响） */
private fun click(v: View) {
    v.playSoundEffect(SoundEffectConstants.CLICK)
    v.performHapticFeedback(HapticFeedbackConstants.KEYBOARD_TAP)
}

/**
 * 一个键：功能键（quiet）深一点、字浅一点（和系统键盘一样）；Ctrl 亮着是白底黑字。onRepeat：方向键（按下就算，按住 0.45 秒以后每 0.075 秒
 * 连发一次，和 iPhone 一样）；别的键抬起来才算（手指划过中间那一截是滚动）
 */
@Composable
private fun Key(k: BarKey, tablet: Boolean, lit: Boolean = false, hint: String? = null, onRepeat: (() -> Unit)? = null, onPress: () -> Unit) {
    val interaction = remember { MutableInteractionSource() }
    val tapped by interaction.collectIsPressedAsState()
    var held by remember { mutableStateOf(false) }
    val scope = rememberCoroutineScope()
    val tap by rememberUpdatedState(onPress)
    val again by rememberUpdatedState(onRepeat)
    val fg = if (lit) Color.Black else Color.White
    val bg = if (lit) Color.White else Color.White.copy(alpha = if (tapped || held) 0.45f else if (k.quiet) 0.14f else 0.26f)
    // 手机上窄一点：右边钉着的五个图标键不挤掉中间那一截
    val pad = if (tablet) 12.dp else if (k.label == null) 4.dp else 6.dp
    val input = if (onRepeat != null) {
        Modifier
            .pointerInput(Unit) {
                awaitEachGesture {
                    awaitFirstDown().consume()
                    held = true
                    tap()
                    val repeat = scope.launch {
                        delay(450)
                        while (true) {
                            again?.invoke()
                            delay(75)
                        }
                    }
                    waitForUpOrCancellation()
                    repeat.cancel()
                    held = false
                }
            }
            .semantics {
                role = Role.Button
                onClick {
                    tap()
                    true
                }
            }
    } else {
        Modifier.clickable(interaction, indication = null, onClickLabel = hint, role = Role.Button, onClick = onPress)
    }
    Box(
        Modifier
            .height(if (tablet) 40.dp else 34.dp)
            .widthIn(min = if (tablet) 44.dp else 28.dp)
            .clip(RoundedCornerShape(6.dp))
            .background(bg)
            .then(input)
            .semantics {
                contentDescription = k.name
                if (k === KeyBarKeys.ctrl) selected = lit
            }
            .padding(horizontal = pad),
        contentAlignment = Alignment.Center,
    ) {
        if (k.glyph != null) {
            GlyphIcon(k.glyph, tint = fg, size = if (tablet) 18.dp else 16.dp)
        } else {
            // 键和系统键盘一样就这么高（iPhone 的字也不跟着系统放大）：最多放大到 1.5 倍，再大「换行」的下沿就切掉了
            val now = LocalDensity.current
            CompositionLocalProvider(LocalDensity provides Density(now.density, minOf(now.fontScale, 1.5f))) {
                Text(k.label ?: "", color = fg, fontSize = if (tablet) 17.sp else 15.sp, maxLines = 1)
            }
        }
    }
}

/** 「快捷键」那个键：点了弹出这个会话的工具常用的快捷键（键盘不收起来） */
@Composable
private fun ShortcutKey(tool: String, tablet: Boolean, press: (TermKey) -> Unit) {
    var open by remember { mutableStateOf(false) }
    Box {
        Key(SHORTCUTS, tablet, hint = "这个会话的工具常用的快捷键") { open = true }
        ShortcutMenu(open, tool, onDismiss = { open = false }) {
            open = false
            press(it)
        }
    }
}

private val SHORTCUTS = BarKey("快捷键", null, Glyph.Command, null, quiet = true)

/**
 * 「快捷键」菜单（按键条上的、终端菜单里的）：这个会话的工具常用的（Shortcuts），一项一行，下面一行小字是键（和工具自己的提示里的写法一样）。
 * 弹出来不抢焦点：键盘不收起来（iPhone 上也这样）；返回键先关它
 */
@Composable
fun ShortcutMenu(open: Boolean, tool: String, onDismiss: () -> Unit, onPick: (TermKey) -> Unit) {
    BackHandler(open) { onDismiss() }
    DropdownMenu(open, onDismissRequest = onDismiss, properties = PopupProperties(focusable = false)) {
        ShortcutItems(tool, onPick = onPick)
    }
}

/**
 * 快捷键菜单里的那几项（DropdownMenu 里面）：标题（titled：按键条上的那一份有，终端菜单里的「快捷键」是子菜单、没有，和 iPhone 一样）、
 * 各组（有标题的写标题）、一项一行
 */
@Composable
fun ShortcutItems(tool: String, titled: Boolean = true, onPick: (TermKey) -> Unit) {
    if (titled) {
        Text(
            Texts.cliProduct(tool)?.let { it + " 的快捷键" } ?: "快捷键",
            style = Type.footnote,
            color = palette.secondary,
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 8.dp),
        )
    }
    Shortcuts.groups(tool).forEachIndexed { i, g ->
        if (i > 0) HorizontalDivider(Modifier.padding(vertical = 4.dp), color = palette.hairline)
        g.title?.let { Text(it, style = Type.caption, color = palette.secondary, modifier = Modifier.padding(start = 16.dp, end = 16.dp, top = 4.dp)) }
        for (s in g.items) {
            DropdownMenuItem(
                text = {
                    Column {
                        Text(s.title, style = Type.callout)
                        Text(s.key.label, style = Type.caption, color = palette.secondary)
                    }
                },
                onClick = { onPick(s.key) },
            )
        }
    }
}
