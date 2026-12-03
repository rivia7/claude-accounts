package com.cca.remote.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.calculateEndPadding
import androidx.compose.foundation.layout.calculateStartPadding
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.platform.LocalLayoutDirection
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.cca.remote.BuildConfig
import com.cca.remote.R
import com.cca.remote.kit.Peer
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AppModel
import com.cca.remote.model.Appearance

/**
 * 设置（iPhone 的 SettingsView）：外观、这台手机叫什么、配对过的电脑（取消配对）、演示模式、关于。通知（A8）、帮助（A11）以后加
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Settings(model: AppModel, back: () -> Unit, openLicenses: () -> Unit) {
    val state by model.state.collectAsState()
    val download = rememberDownload(model)
    var unpairing by remember { mutableStateOf<Peer?>(null) }
    val focus = LocalFocusManager.current
    // 离开这一页时名字是空的：换成默认的
    DisposableEffect(Unit) { onDispose { model.finishDeviceName() } }
    val first = state.peers.firstOrNull()
    val fingerprint by produceState<String?>(null, first?.server, state.demo) { value = first?.let { model.fingerprint(it.server) } }
    Scaffold(
        containerColor = palette.grouped,
        topBar = {
            TopAppBar(
                title = { PageTitle("设置", state.demo) },
                navigationIcon = { BackButton(back) },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.grouped, scrolledContainerColor = palette.grouped),
            )
        },
    ) { pad ->
        val dir = LocalLayoutDirection.current
        LazyColumn(
            Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                start = pad.calculateStartPadding(dir) + 16.dp,
                end = pad.calculateEndPadding(dir) + 16.dp,
                top = pad.calculateTopPadding(),
                bottom = pad.calculateBottomPadding() + 28.dp,
            ),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            item(key = "appearance") {
                Column(Modifier.widthIn(max = 640.dp)) {
                    GroupHeader("外观")
                    Group {
                        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth().padding(12.dp)) {
                            Appearance.entries.forEachIndexed { i, a ->
                                SegmentedButton(
                                    selected = state.appearance == a,
                                    onClick = { model.setAppearance(a) },
                                    shape = SegmentedButtonDefaults.itemShape(i, Appearance.entries.size),
                                    icon = {},
                                ) { Text(a.title) }
                            }
                        }
                    }
                }
            }
            item(key = "name") {
                Column(Modifier.widthIn(max = 640.dp)) {
                    GroupHeader("这台手机的名称")
                    Group {
                        TextField(
                            value = state.deviceName,
                            onValueChange = { model.setDeviceName(it) },
                            modifier = Modifier.fillMaxWidth(),
                            singleLine = true,
                            textStyle = Type.body,
                            placeholder = { Text("名称") },
                            keyboardOptions = KeyboardOptions(imeAction = ImeAction.Done),
                            keyboardActions = KeyboardActions(onDone = {
                                model.finishDeviceName()
                                focus.clearFocus()
                            }),
                            colors = TextFieldDefaults.colors(
                                focusedContainerColor = Color.Transparent,
                                unfocusedContainerColor = Color.Transparent,
                                focusedIndicatorColor = Color.Transparent,
                                unfocusedIndicatorColor = Color.Transparent,
                            ),
                        )
                    }
                    GroupFooter("配对时发送给电脑，显示在电脑的「已配对的机器」中。修改后只影响之后的配对。")
                }
            }
            item(key = "peers") {
                Column(Modifier.widthIn(max = 640.dp)) {
                    GroupHeader("已配对的电脑")
                    Group {
                        if (state.peers.isEmpty()) {
                            Text("暂无已配对的电脑", style = Type.body, color = palette.secondary, modifier = Modifier.padding(16.dp))
                            RowDivider()
                        }
                        for (p in state.peers) {
                            PeerRow(p, Texts.peerHost(state.listing(p)?.status)) { unpairing = p }
                            RowDivider(start = 48.dp)
                        }
                        ActionRow("和另一台电脑配对", onClick = {
                            back()
                            model.startPairing()
                        }, glyph = Glyph.Qr)
                    }
                    fingerprint?.let { GroupFooter("这台手机的指纹：" + it.take(19) + "…（可在电脑上运行 cca remote peers 核对）") }
                    // 怎么让手机管理电脑（远程管理）
                    if (state.peers.isNotEmpty()) GroupFooter(Texts.manageHint)
                }
            }
            item(key = "demo") {
                Column(Modifier.widthIn(max = 640.dp)) {
                    Spacer(Modifier.height(22.dp))
                    Group {
                        if (state.demo) {
                            ActionRow("退出演示", onClick = { model.leaveDemo() })
                        } else {
                            ActionRow("查看演示", onClick = {
                                model.enterDemo()
                                back()
                            })
                        }
                    }
                    GroupFooter("演示模式中的电脑和会话都是模拟的，不会联网，也不影响这台手机上真实的配对。")
                }
            }
            item(key = "about") {
                Column(Modifier.widthIn(max = 640.dp)) {
                    GroupHeader("关于")
                    Group {
                        Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 13.dp)) {
                            Text("版本", style = Type.body, color = palette.primary, modifier = Modifier.weight(1f))
                            Text(BuildConfig.VERSION_NAME, style = Type.body, color = palette.secondary)
                        }
                        state.appUpdate?.let { v ->
                            RowDivider()
                            ActionRow(Texts.appDownload(v), onClick = download, glyph = Glyph.Download)
                        }
                        RowDivider()
                        ActionRow("开源许可", onClick = openLicenses, color = palette.primary) {
                            GlyphIcon(Glyph.Chevron, tint = palette.tertiary, size = 14.dp)
                        }
                    }
                }
            }
        }
    }
    unpairing?.let { p ->
        AlertDialog(
            onDismissRequest = { unpairing = null },
            title = { Text("取消和「" + p.name + "」的配对？") },
            text = { Text("取消后，这台手机将无法再接入那台电脑上的会话，正在接入的会断开；之后需要重新配对。") },
            confirmButton = {
                TextButton(onClick = {
                    model.unpair(p)
                    unpairing = null
                }) { Text("取消配对", color = palette.red) }
            },
            dismissButton = { TextButton(onClick = { unpairing = null }) { Text("不取消") } },
        )
    }
}

/** 配对过的一台电脑：名字、什么时候配的、经哪台服务器，那台电脑上 cca 的版本和这台手机能做什么；右边「取消配对」 */
@Composable
private fun PeerRow(p: Peer, host: String?, onUnpair: () -> Unit) {
    Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 10.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        GlyphIcon(Glyph.Computer, tint = palette.secondary, size = 22.dp)
        Column(Modifier.weight(1f).padding(start = 10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(p.name, style = Type.body, color = palette.primary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(
                Texts.peerDetail(p, nowEpoch()) + " · 经 " + p.server.host,
                style = Type.caption,
                color = palette.secondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            // 那台电脑上 cca 的版本（有新版本时写上）、让不让这台手机操作（旧版的 cca 不放，这一行就没有）
            host?.let { Text(it, style = Type.caption, color = palette.secondary, maxLines = 2) }
        }
        TextButton(onClick = onUnpair) { Text("取消配对", style = Type.callout, color = palette.red) }
    }
}

@Composable
fun BackButton(back: () -> Unit) {
    IconButton(onClick = back, modifier = Modifier.semantics { contentDescription = "返回" }) { GlyphIcon(Glyph.Back) }
}

/** 第三方的许可证原文（随 App 带着：res/raw） */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Licenses(back: () -> Unit) {
    val ctx = LocalContext.current
    val texts = remember {
        fun raw(id: Int) = ctx.resources.openRawResource(id).bufferedReader().use { it.readText() }
        Triple(raw(R.raw.bouncycastle), raw(R.raw.apache_2_0), raw(R.raw.xterm))
    }
    Scaffold(
        containerColor = palette.grouped,
        topBar = {
            TopAppBar(
                title = { Text("开源许可") },
                navigationIcon = { BackButton(back) },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.grouped, scrolledContainerColor = palette.grouped),
            )
        },
    ) { pad ->
        SelectionContainer {
            Column(
                Modifier.fillMaxSize().padding(pad).verticalScroll(rememberScrollState()).padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                License("Bouncy Castle", "Ed25519、X25519 的计算使用 Bouncy Castle（MIT 许可证）。", texts.first)
                License("xterm.js", "终端的画面使用 xterm.js（MIT 许可证），在 App 自带的网页里画，不连网。", texts.third)
                License(
                    "ZXing、AndroidX、Kotlin",
                    "识别二维码使用 ZXing；界面和相机使用 AndroidX（Jetpack Compose、Navigation、CameraX、Lifecycle）；程序使用 Kotlin 和 kotlinx.coroutines。它们都使用 Apache 许可证 2.0。",
                    texts.second,
                )
            }
        }
    }
}

@Composable
private fun License(name: String, what: String, text: String) {
    Text(name, style = Type.headline, color = palette.primary, modifier = Modifier.padding(top = 8.dp))
    Text(what, style = Type.callout, color = palette.secondary)
    Text(text, style = Type.caption.copy(fontFamily = FontFamily.Monospace), color = palette.primary)
}
