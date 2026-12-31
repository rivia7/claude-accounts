package com.cca.remote.ui

import android.Manifest
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.BackHandler
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.LifecycleResumeEffect
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.nowEpoch
import com.cca.remote.model.AppModel
import com.cca.remote.model.PairPhase
import com.cca.remote.model.Toast

/**
 * 和一台电脑配对（iPhone 的 PairSheet）：扫它显示的二维码（里面有服务器的地址、证书的指纹和配对码，扫了就配好），或者粘贴它给的链接。
 * 经链接打开 App（系统相机扫的、在别处点的）时先问一句再配。正在配的时候返回键不关（和 iPhone 一样：点「取消」才停）。别人共享一个会话的链接
 * （PairInvite.share）也走这几步：打开以后只能看那一个会话
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun PairScreen(model: AppModel, phase: PairPhase, demo: Boolean) {
    BackHandler { if (phase !is PairPhase.Working) model.cancelPairing() }
    // 打开的是别人共享会话的链接，不是和电脑配对
    val sharing = when (phase) {
        PairPhase.Choosing -> false
        is PairPhase.Confirm -> phase.invite.share
        is PairPhase.Working -> phase.invite.share
        is PairPhase.Done -> phase.peer.share != null
        is PairPhase.Failed -> phase.invite?.share == true
    }
    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            CenterAlignedTopAppBar(
                title = { PageTitle(if (sharing) Texts.openShareTitle else "和电脑配对", demo, center = true) },
                navigationIcon = {
                    TextButton(onClick = { model.cancelPairing() }) { Text(if (phase is PairPhase.Done) "完成" else "取消", style = Type.body) }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = MaterialTheme.colorScheme.background),
            )
        },
    ) { pad ->
        Box(Modifier.fillMaxSize().padding(pad), contentAlignment = Alignment.TopCenter) {
            when (phase) {
                PairPhase.Choosing -> Choose(model)
                is PairPhase.Confirm -> Confirm(model, phase.invite)
                is PairPhase.Working -> Working(phase.invite, phase.step)
                is PairPhase.Done -> Done(model, phase.peer)
                is PairPhase.Failed -> Failed(model, phase.message, sharing)
            }
        }
    }
}

/** 扫码（相机）和粘贴 */
@Composable
private fun Choose(model: AppModel) {
    val ctx = LocalContext.current
    val activity = LocalActivity.current
    val hasCamera = remember { ctx.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY) }
    var granted by remember { mutableStateOf(cameraAllowed(ctx)) }
    // 刚打开这一页时问一次（转屏不再问）；系统的对话框开着时取景框那里先空着
    var asked by rememberSaveable { mutableStateOf(false) }
    var asking by remember { mutableStateOf(false) }
    var refusals by remember { mutableIntStateOf(0) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { ok ->
        asking = false
        granted = ok
        if (!ok) refusals++
    }
    LaunchedEffect(Unit) {
        if (hasCamera && !granted && !asked) {
            asked = true
            asking = true
            ask.launch(Manifest.permission.CAMERA)
        }
    }
    // 从系统设置里打开了相机权限再回来
    LifecycleResumeEffect(Unit) {
        granted = cameraAllowed(ctx)
        onPauseOrDispose {}
    }
    Column(
        // 宽屏（平板、横着）时照版心最宽 640dp（四周的空白算在里面）、放在中间：pageColumn 的 wrapContentWidth 先放开 fillMaxSize 定死的宽，widthIn 才管用
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).pageColumn().padding(20.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        val frame = RoundedCornerShape(22.dp)
        when {
            hasCamera && granted -> {
                Scanner(
                    onFound = { model.scanned(it) },
                    modifier = Modifier.fillMaxWidth().aspectRatio(1f).clip(frame).border(0.5.dp, palette.hairline, frame)
                        .semantics { contentDescription = "相机：对准电脑上的二维码" },
                )
                Text("对准电脑上「和手机配对」显示的二维码，识别后会自动开始配对。", style = Type.callout, color = palette.secondary, textAlign = TextAlign.Center)
            }
            hasCamera && asking -> Box(Modifier.fillMaxWidth().aspectRatio(1f).background(palette.tile, frame))
            else -> Tile("无法扫码", Glyph.Camera) {
                Text(
                    if (hasCamera) "无法使用相机：请允许 cca 使用相机，或使用下方的「粘贴」。" else "这台设备无法使用相机扫码，请使用下方的「粘贴」。",
                    style = Type.callout,
                    color = palette.secondary,
                )
                if (hasCamera) {
                    // 拒绝过两次（或者选了不再询问）以后系统不再弹对话框：只能到系统设置里打开
                    val again = refusals < 2 || activity?.shouldShowRequestPermissionRationale(Manifest.permission.CAMERA) == true
                    SmallButton(if (again) "允许使用相机" else "在系统设置里打开", onClick = {
                        if (again) {
                            asking = true
                            ask.launch(Manifest.permission.CAMERA)
                        } else {
                            ctx.startActivity(Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS, Uri.fromParts("package", ctx.packageName, null)))
                        }
                    })
                }
            }
        }
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(
                onClick = {
                    val text = Texts.nonEmpty(clipboardText(ctx))
                    if (text == null) model.showToast("剪贴板里没有文字", Toast.Style.Warning) else model.scanned(text)
                },
                shape = CircleShape,
                contentPadding = PaddingValues(horizontal = 18.dp),
                colors = ButtonDefaults.outlinedButtonColors(contentColor = palette.accent),
            ) {
                GlyphIcon(Glyph.Paste, tint = palette.accent, size = 18.dp)
                Spacer(Modifier.width(6.dp))
                Text("粘贴", style = Type.body)
            }
            Text(
                "无法扫码时，可以在电脑上复制配对链接（终端运行 cca remote pair --web 输出的那一行），粘贴到这里。",
                style = Type.footnote,
                color = palette.secondary,
                textAlign = TextAlign.Center,
            )
        }
        Text(
            "配对后，这台手机可以接入电脑上用 cca 启动的会话（电脑上可以随时改为只看或禁止接入）。内容端到端加密，中转服务器无法查看。",
            style = Type.footnote,
            color = palette.secondary,
            textAlign = TextAlign.Center,
        )
        Text(Texts.sharedScanHint, style = Type.footnote, color = palette.secondary, textAlign = TextAlign.Center)
    }
}

private fun cameraAllowed(ctx: Context) = ctx.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED

/** 页面中间的那一块（确认、正在配、配好了、没配成） */
@Composable
private fun Centered(content: @Composable () -> Unit) {
    Column(
        Modifier.fillMaxSize().verticalScroll(rememberScrollState()).pageColumn().padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(18.dp, Alignment.CenterVertically),
    ) { content() }
}

/** 经链接打开的：和谁配（谁共享的）、经哪台服务器，确认了再配、再打开 */
@Composable
private fun Confirm(model: AppModel, invite: PairInvite) {
    Centered {
        GlyphIcon(if (invite.share) Glyph.Eye else Glyph.Computer, tint = palette.secondary, size = 52.dp)
        Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val ask = if (invite.share) Texts.openShareAsk(invite.machine) else "和「" + (Texts.nonEmpty(invite.machine) ?: "这台电脑") + "」配对？"
            Text(ask, style = Type.title3, color = palette.primary, textAlign = TextAlign.Center)
            val line = listOfNotNull("经 " + invite.server.host + " 中转", invite.team?.let { "Team「$it」" }).joinToString(" · ")
            Text(line, style = Type.callout, color = palette.secondary, textAlign = TextAlign.Center)
            Text(
                if (invite.share) Texts.openShareNote else "请只扫描你自己电脑上显示的二维码。配对后，这台手机可以查看和操作那台电脑上的会话。",
                style = Type.footnote,
                color = palette.secondary,
                textAlign = TextAlign.Center,
            )
        }
        Spacer(Modifier.height(4.dp))
        BigButton(if (invite.share) "打开" else "配对", onClick = { model.pair(invite) })
    }
}

@Composable
private fun Working(invite: PairInvite, step: PairStep) {
    Centered {
        CircularProgressIndicator(Modifier.size(36.dp), color = palette.secondary, strokeWidth = 3.dp)
        val text = when (step) {
            PairStep.Deriving -> if (invite.share) "正在生成密钥…" else "正在生成配对密钥…"
            PairStep.Asking -> "正在连接服务器…"
            PairStep.Confirming -> if (invite.share) "等待对方的电脑确认…" else "等待电脑确认…"
        }
        Text(text, style = Type.headline, color = palette.primary, textAlign = TextAlign.Center)
        Text(
            if (invite.share) Texts.openShareFrom(invite) else "和「" + (Texts.nonEmpty(invite.machine) ?: "电脑") + "」配对，经 " + invite.server.host + " 中转",
            style = Type.callout,
            color = palette.secondary,
            textAlign = TextAlign.Center,
        )
    }
}

@Composable
private fun Done(model: AppModel, peer: Peer) {
    val shared = peer.share != null
    Centered {
        GlyphIcon(Glyph.CheckFill, tint = palette.green, size = 56.dp)
        Text(
            if (shared) Texts.openShareDone(peer) else "已与「" + peer.name + "」配对",
            style = Type.title3,
            color = palette.primary,
            textAlign = TextAlign.Center,
        )
        Text(
            if (shared) Texts.openShareDoneNote(peer, nowEpoch()) else "电脑上用 cca 启动的会话会显示在「远程会话」中。现在可以关闭电脑上的配对窗口了。",
            style = Type.callout,
            color = palette.secondary,
            textAlign = TextAlign.Center,
        )
        BigButton("查看会话", onClick = { if (shared) model.watchShared(peer) else model.cancelPairing() })
    }
}

@Composable
private fun Failed(model: AppModel, message: String, sharing: Boolean) {
    Centered {
        GlyphIcon(Glyph.WarningFill, tint = palette.orange, size = 48.dp)
        Text(if (sharing) Texts.openShareFailed else "配对失败", style = Type.title3, color = palette.primary, textAlign = TextAlign.Center)
        Text(message, style = Type.callout, color = palette.secondary, textAlign = TextAlign.Center)
        BigButton("重新扫码", onClick = { model.startPairing() })
    }
}
