package com.cca.remote.ui

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.dp
import com.cca.remote.model.AppModel

/** 还没配对过（iPhone 的 WelcomeView）：Logo、一句话说这是做什么的、扫码配对；也可以先看看演示 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun Welcome(model: AppModel, demo: Boolean, openSettings: () -> Unit) {
    Scaffold(
        containerColor = MaterialTheme.colorScheme.background,
        topBar = {
            TopAppBar(
                title = {},
                actions = {
                    IconButton(onClick = openSettings, modifier = Modifier.semantics { contentDescription = "设置" }) { GlyphIcon(Glyph.Gear) }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = Color.Transparent),
            )
        },
    ) { pad ->
        Box(Modifier.fillMaxSize().padding(pad).verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
            Column(
                Modifier.widthIn(max = PageColumn.width).fillMaxWidth().padding(start = 20.dp, end = 20.dp, bottom = 30.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(28.dp),
            ) {
                Spacer(Modifier.height(12.dp))
                BrandMark(76.dp)
                Column(horizontalAlignment = Alignment.CenterHorizontally, verticalArrangement = Arrangement.spacedBy(10.dp)) {
                    Text("在手机上继续使用电脑上的会话", style = Type.title2, color = palette.primary, textAlign = TextAlign.Center)
                    Text(
                        "在这里查看和操作电脑上用 cca 启动的会话（Claude Code、Codex、Antigravity）。内容端到端加密，中转服务器无法查看。",
                        style = Type.callout,
                        color = palette.secondary,
                        textAlign = TextAlign.Center,
                    )
                }
                Tile("先和电脑配对", Glyph.Qr) {
                    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                        Step(1, "在 Mac 上打开 cca App 的「远程会话」，点「和手机配对…」（或在终端运行 cca remote pair --web）")
                        Step(2, "点下方的「扫码配对」，扫描电脑上的二维码")
                        Step(3, "电脑上的会话就会显示在这里")
                    }
                    BigButton("扫码配对", onClick = { model.startPairing() }, modifier = Modifier.padding(top = 4.dp), glyph = Glyph.Qr)
                }
                Text(Texts.sharedScanHint, style = Type.footnote, color = palette.secondary, textAlign = TextAlign.Center)
                if (demo) {
                    Text("演示模式", style = Type.footnote, color = palette.secondary)
                } else {
                    TextButton(onClick = { model.enterDemo() }) { Text("没有电脑？先看看演示", style = Type.callout) }
                }
            }
        }
    }
}

@Composable
private fun Step(n: Int, text: String) {
    Row {
        Text(n.toString(), style = Type.callout.copy(fontWeight = FontWeight.SemiBold, fontFeatureSettings = Type.digits), color = palette.secondary, modifier = Modifier.width(16.dp))
        Spacer(Modifier.width(10.dp))
        Text(text, style = Type.callout, color = palette.primary)
    }
}
