package com.cca.remote.ui

import android.content.ActivityNotFoundException
import android.content.Intent
import android.net.Uri
import androidx.activity.compose.ManagedActivityResultLauncher
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.ActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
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
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.cca.remote.BuildConfig
import com.cca.remote.R
import com.cca.remote.kit.Peer
import com.cca.remote.kit.ServerPaths
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AppModel
import com.cca.remote.model.Appearance
import com.cca.remote.model.Pusher
import com.cca.remote.model.Toast

/**
 * 设置（iPhone 的 SettingsView）：外观、这台手机叫什么、配对过的电脑（取消配对）、通知（推送）、演示模式、帮助（新手教程、更新说明、
 * 重新显示提示卡片：ui/Guide.kt）、关于
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Settings(model: AppModel, pusher: Pusher, back: () -> Unit, openLicenses: () -> Unit) {
    val state by model.state.collectAsState()
    val push by pusher.state.collectAsState()
    // 从系统设置（通知、省电优化那一句）回来：重新看一眼、对一遍登记
    val system = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { pusher.sync() }
    val pkg = LocalContext.current.packageName
    val download = rememberDownload(model)
    var unpairing by remember { mutableStateOf<Peer?>(null) }
    val focus = LocalFocusManager.current
    // 离开这一页时名字是空的：换成默认的
    DisposableEffect(Unit) { onDispose { model.finishDeviceName() } }
    val first = state.peers.firstOrNull()
    val fingerprint by produceState<String?>(null, first?.server, state.demo) { value = first?.let { model.fingerprint(it.server) } }
    // 这台手机到各台服务器现在怎么走：有入口、经其中一个连着的，在那台电脑那一行下面说一句
    val paths by produceState<Map<String, ServerPaths>>(emptyMap(), state.peers, state.demo) { value = model.paths(state.peers.map { it.server }) }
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
                start = pad.calculateStartPadding(dir) + PageColumn.margin,
                end = pad.calculateEndPadding(dir) + PageColumn.margin,
                top = pad.calculateTopPadding(),
                bottom = pad.calculateBottomPadding() + 28.dp,
            ),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            item(key = "appearance") {
                Column(Modifier.widthIn(max = PageColumn.inner)) {
                    GroupHeader("外观")
                    Group {
                        Box(Modifier.padding(12.dp)) {
                            SegmentsFit(Appearance.entries.map { it.title }, MaterialTheme.typography.labelLarge) { style ->
                                SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
                                    Appearance.entries.forEachIndexed { i, a ->
                                        SegmentedButton(
                                            selected = state.appearance == a,
                                            onClick = { model.setAppearance(a) },
                                            shape = SegmentedButtonDefaults.itemShape(i, Appearance.entries.size),
                                            icon = {},
                                        ) { Text(a.title, style = style, maxLines = 1, softWrap = false) }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            item(key = "name") {
                Column(Modifier.widthIn(max = PageColumn.inner)) {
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
                Column(Modifier.widthIn(max = PageColumn.inner)) {
                    GroupHeader("已配对的电脑")
                    Group {
                        if (state.peers.isEmpty()) {
                            Text("暂无已配对的电脑", style = Type.body, color = palette.secondary, modifier = Modifier.padding(16.dp))
                            RowDivider()
                        }
                        for (p in state.peers) {
                            PeerRow(p, Texts.peerHost(state.listing(p)?.status), Texts.peerEntry(paths[p.server.url])) { unpairing = p }
                            RowDivider(start = 48.dp)
                        }
                        ActionRow("和另一台电脑配对", onClick = {
                            back()
                            model.startPairing()
                        }, glyph = Glyph.Qr)
                    }
                    fingerprint?.let { GroupFooter("这台手机的指纹：" + it.take(19) + "…（可在电脑上运行 cca remote peers 核对）") }
                    // 怎么让手机管理电脑（远程管理）
                    if (state.peers.isNotEmpty()) {
                        GroupFooter(Texts.manageHint)
                        GroupFooter(Texts.resumeHint)
                    }
                }
            }
            item(key = "push") {
                Column(Modifier.widthIn(max = PageColumn.inner)) {
                    GroupHeader("通知")
                    Group {
                        ValueRow("推送", Texts.pushState(push, state.demo))
                        if (!state.demo) {
                            RowDivider()
                            SwitchRow("已关闭的会话也推送", push.closedToo) { pusher.setClosedToo(it) }
                            RowDivider()
                            SwitchRow("额度、SafeGuard 通知", push.usageNotes) { pusher.setUsageNotes(it) }
                            if (push.allowed == false) {
                                RowDivider()
                                ActionRow("在系统设置里打开通知", onClick = {
                                    open(
                                        system,
                                        Intent(android.provider.Settings.ACTION_APP_NOTIFICATION_SETTINGS)
                                            .putExtra(android.provider.Settings.EXTRA_APP_PACKAGE, pkg),
                                    )
                                })
                            }
                            if (Texts.batteryAsk(push)) {
                                RowDivider()
                                ActionRow("允许在后台保持连接", onClick = {
                                    // 系统问一句（让 cca 不受省电优化限制）；没有这一句的系统打开省电优化的列表
                                    val ask = Intent(android.provider.Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS, Uri.parse("package:" + pkg))
                                    if (!open(system, ask)) open(system, Intent(android.provider.Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS))
                                })
                            }
                        }
                    }
                    GroupFooter(Texts.pushFooter(push, state.demo))
                }
            }
            item(key = "demo") {
                Column(Modifier.widthIn(max = PageColumn.inner)) {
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
            item(key = "help") {
                Column(Modifier.widthIn(max = PageColumn.inner)) {
                    GroupHeader("帮助")
                    Group {
                        ActionRow("新手教程", onClick = { model.guide.openTutorial() }, glyph = Glyph.Book)
                        RowDivider(start = 48.dp)
                        ActionRow("更新说明", onClick = { model.guide.openWhatsNew() }, glyph = Glyph.Sparkles)
                        RowDivider(start = 48.dp)
                        ActionRow("重新显示提示卡片", onClick = {
                            model.guide.resetTips()
                            model.showToast("各页的提示卡片已重新显示", Toast.Style.Success)
                        }, glyph = Glyph.Lightbulb)
                    }
                    GroupFooter("提示卡片在总览、账号页、用量统计、折合金额的顶上，点「知道了」后不再显示。")
                }
            }
            item(key = "about") {
                Column(Modifier.widthIn(max = PageColumn.inner)) {
                    GroupHeader("关于")
                    Group {
                        ValueRow("版本", BuildConfig.VERSION_NAME)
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
            dismissButton = { TextButton(onClick = { unpairing = null }) { Text("保留配对") } },
        )
    }
}

/** 设置里左边一个名字、右边它的值（iPhone 的 LabeledContent） */
@Composable
private fun ValueRow(label: String, value: String) {
    SideOrBelow(Modifier.padding(horizontal = 16.dp, vertical = 13.dp), below = 2.dp, left = { Text(label, style = Type.body, color = palette.primary) }) {
        Text(value, style = Type.body, color = palette.secondary)
    }
}

/** 一组里的一个开关（iPhone 的 Toggle；「新建会话」的「并行评审」也用它）：整行点得了，读屏说开、关 */
@Composable
internal fun SwitchRow(text: String, on: Boolean, enabled: Boolean = true, onChange: (Boolean) -> Unit) {
    Row(
        Modifier.fillMaxWidth().toggleable(value = on, enabled = enabled, role = Role.Switch, onValueChange = onChange).padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, style = Type.body, color = palette.primary, modifier = Modifier.weight(1f))
        Switch(
            checked = on, onCheckedChange = null, enabled = enabled,
            colors = SwitchDefaults.colors(checkedTrackColor = palette.green, checkedBorderColor = palette.green),
        )
    }
}

/** 打开系统设置的一页（回来时 launcher 的回调对一遍登记）；这台系统上没有那一页回 false */
private fun open(launcher: ManagedActivityResultLauncher<Intent, ActivityResult>, intent: Intent): Boolean =
    try {
        launcher.launch(intent)
        true
    } catch (e: ActivityNotFoundException) {
        false
    }

/**
 * 配对过的一台电脑：名字、什么时候配的、经哪台服务器（entry：这台手机现在经它的哪个入口连），那台电脑上 cca 的版本和这台手机能做什么；右边是
 * 「取消配对」（字调大以后放到下面）
 */
@Composable
private fun PeerRow(p: Peer, host: String?, entry: String?, onUnpair: () -> Unit) {
    val unpair: @Composable () -> Unit = { TextButton(onClick = onUnpair) { Text("取消配对", style = Type.callout, color = palette.red) } }
    RoomFor(76.dp, 190.dp) { tall ->
        Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 10.dp, bottom = 10.dp), verticalAlignment = Alignment.CenterVertically) {
            GlyphIcon(Glyph.Computer, tint = palette.secondary, size = 22.dp)
            Column(Modifier.weight(1f)) {
                Column(Modifier.padding(start = 10.dp), verticalArrangement = Arrangement.spacedBy(2.dp)) {
                    Text(p.name, style = Type.body, color = palette.primary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)
                    Text(
                        Texts.peerDetail(p, nowEpoch()) + " · 经 " + p.server.host,
                        style = Type.caption,
                        color = palette.secondary,
                        maxLines = oneLine(4),
                        overflow = TextOverflow.Ellipsis,
                    )
                    // 服务器有入口、这台手机现在经其中一个连它时说一句（直接连着的不说）
                    entry?.let { Text(it, style = Type.caption, color = palette.secondary, maxLines = twoLines(), overflow = TextOverflow.Ellipsis) }
                    // 那台电脑上 cca 的版本（有新版本时写上）、让不让这台手机操作（旧版的 cca 不放，这一行就没有）
                    host?.let { Text(it, style = Type.caption, color = palette.secondary, maxLines = twoLines(), overflow = TextOverflow.Ellipsis) }
                }
                if (tall) unpair()
            }
            if (!tall) unpair()
        }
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
