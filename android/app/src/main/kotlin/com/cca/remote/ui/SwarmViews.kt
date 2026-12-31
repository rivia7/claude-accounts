// 多账号协作的看板、判别器的偏好表那两页（iPhone 的 Views/SwarmViews.swift：SwarmBoardSheet、SwarmRouteSheet；Mac App 的同名两个）。
// 都是经远程管理向那台电脑要的（AppModel 的 loadBoard、loadRoute……）；看板只能看，偏好表能改。盖在上面的一整页（iPhone 是弹出的一页），
// 返回键和「关闭」一样
package com.cca.remote.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.TextAutoSize
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.IconButton
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.withFrameNanos
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.BoardEntry
import com.cca.remote.kit.SwarmRouteKind
import com.cca.remote.kit.UsageText
import com.cca.remote.model.AccountShelf
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.SwarmBoardPage
import com.cca.remote.model.SwarmRoutePage
import kotlinx.coroutines.launch

/**
 * 「看板」那一页（iPhone 的 SwarmBoardSheet）：领队派的活、队员每一轮的结果、判别器的建议、成员之间说的话，最新的在最下面（打开、有新的时
 * 滚到最下面）；另存了全文的点「全文」再向电脑要。领队的说明里看板的编号变了自己再要一次（AppModel.fetch），也能下拉刷新
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SwarmBoardScreen(model: AppModel, state: AppState, page: SwarmBoardPage) {
    val close = { model.closeBoard() }
    BackHandler { close() }
    val scroll = rememberScrollState()
    val scope = rememberCoroutineScope()
    var refreshing by remember(page.key) { mutableStateOf(false) }
    // 要到了、有新的：滚到最新的那一条（排好了再滚：等一帧）
    LaunchedEffect(page.key, page.board?.latest) {
        if (page.board?.entries.isNullOrEmpty()) return@LaunchedEffect
        withFrameNanos {}
        scroll.animateScrollTo(scroll.maxValue)
    }
    Scaffold(
        containerColor = palette.grouped,
        topBar = {
            CenterAlignedTopAppBar(
                title = { SheetTitle("看板", page.lead + " · " + page.peer.name) },
                navigationIcon = { TextButton(onClick = close) { Text("关闭", style = Type.body) } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.grouped),
            )
        },
    ) { pad ->
        PullToRefreshBox(
            isRefreshing = refreshing,
            onRefresh = {
                scope.launch {
                    refreshing = true
                    try {
                        model.fetchBoard(page.key)
                    } finally {
                        refreshing = false
                    }
                }
            },
            modifier = Modifier.fillMaxSize().padding(pad),
        ) {
            Box(Modifier.fillMaxSize().verticalScroll(scroll), contentAlignment = Alignment.TopCenter) {
                Column(Modifier.widthIn(max = PageColumn.width).fillMaxWidth().padding(horizontal = PageColumn.margin).padding(bottom = 28.dp)) {
                    GroupHeader(Texts.swarmBoardAbout)
                    Group {
                        // 一行一行接着排，两行之间画分隔线（第一行前面不画）
                        val b = page.board
                        val more = b != null && b.more > 0
                        if (b != null && more) Note(Texts.swarmBoardMore(b.more) + "：在电脑的终端里运行 cca swarm board " + page.short + " 看全部")
                        if (b != null && b.entries.isEmpty()) {
                            if (more) RowDivider()
                            Note(Texts.swarmBoardEmpty)
                        }
                        b?.entries?.forEachIndexed { i, e ->
                            if (i > 0 || more) RowDivider()
                            key(e.n) { BoardRow(model, page, e) }
                        }
                        if (b == null && page.error == null) Loading("正在向电脑要看板…")
                        page.error?.let {
                            if (b != null) RowDivider()
                            Warning(it)
                        }
                    }
                }
            }
        }
    }
}

/** 看板上的一条：谁（判别器、领队、队员的名字和程序、模型）、是什么、给谁，几点、编号，那一行；另存了全文的下面是「全文」，展开在那一行下面 */
@Composable
private fun BoardRow(model: AppModel, page: SwarmBoardPage, e: BoardEntry) {
    val full = page.opened[e.n]
    val fetching = e.n in page.fetching
    val rule = palette.hairline
    Column(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
        SideOrBelow(spacing = 6.dp, below = 4.dp, left = { name ->
            Text(
                Texts.swarmBoardWho(e),
                style = Type.subheadline.copy(fontWeight = FontWeight.SemiBold),
                color = palette.primary,
                maxLines = oneLine(),
                overflow = TextOverflow.Ellipsis,
                modifier = name,
            )
            Tag(Texts.swarmBoardKind(e.kind))
            if (e.to.isNotEmpty()) {
                Text(
                    "→ " + Texts.swarmBoardTo(e.to),
                    style = Type.subheadline,
                    color = palette.secondary,
                    maxLines = oneLine(),
                    overflow = TextOverflow.Ellipsis,
                    modifier = name,
                )
            }
        }) {
            Text("#" + e.n + " · " + UsageText.clock(e.at), style = Type.caption.copy(fontFeatureSettings = Type.digits), color = palette.secondary, maxLines = oneLine())
        }
        SelectionContainer { Text(e.text, style = Type.callout, color = palette.primary) }
        if (full != null) {
            SelectionContainer {
                Text(
                    full,
                    style = Type.callout,
                    color = palette.primary,
                    modifier = Modifier.drawBehind { drawRect(rule, size = Size(2.dp.toPx(), size.height)) }.padding(start = 10.dp),
                )
            }
        }
        page.fullErrors[e.n]?.let { Warning(it, small = true) }
        if (e.full) {
            Snug {
                TextButton(
                    onClick = { model.toggleBoardEntry(page.key, e) },
                    enabled = !fetching,
                    modifier = Modifier.heightIn(min = 36.dp).semantics {
                        contentDescription = if (full == null) "全文。看这一条另存的全文（像队员这一轮的整段回复）" else "收起全文"
                    },
                    contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                ) {
                    if (fetching) {
                        Spinner(14.dp)
                        Spacer(Modifier.width(6.dp))
                        Text("正在向电脑要全文…", style = Type.subheadline, color = palette.secondary)
                    } else {
                        if (full == null) {
                            GlyphIcon(Glyph.TextLeft, size = 16.dp)
                        } else {
                            GlyphIcon(Glyph.Chevron, Modifier.rotate(-90f), size = 14.dp)
                        }
                        Spacer(Modifier.width(6.dp))
                        Text(if (full == null) "全文" else "收起", style = Type.subheadline)
                    }
                }
            }
        }
    }
}

/**
 * 「判别器」那一页（iPhone 的 SwarmRouteSheet；那台电脑的「⋯」菜单里的「判别器…」）：领队派活时 cca 照这张表说一件活交给哪个工具、哪个模型
 * 合适（只是建议）。一次改一类：「改…」展开，挪先后、加减模型，「保存」请那台电脑上的 cca 改（cca swarm route --set）；改过的能「回到 cca 默认的」
 */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SwarmRouteScreen(model: AppModel, state: AppState, page: SwarmRoutePage) {
    val close = { model.closeRoute() }
    BackHandler { close() }
    Scaffold(
        containerColor = palette.grouped,
        topBar = {
            CenterAlignedTopAppBar(
                title = { SheetTitle("判别器", page.peer.name) },
                navigationIcon = { TextButton(onClick = close) { Text("关闭", style = Type.body) } },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.grouped),
            )
        },
    ) { pad ->
        Box(Modifier.fillMaxSize().padding(pad).verticalScroll(rememberScrollState()), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = PageColumn.width).fillMaxWidth().padding(horizontal = PageColumn.margin).padding(bottom = 28.dp)) {
                GroupHeader(Texts.swarmRouteAbout)
                val r = page.route
                Group {
                    var first = true
                    if (r != null) {
                        SideOrBelow(Modifier.padding(horizontal = 16.dp, vertical = 12.dp), spacing = 0.dp, below = 2.dp, left = {
                            Text("偏好表", style = Type.body, color = palette.primary)
                        }) { Text(Texts.swarmRouteWhose(r), style = Type.body, color = palette.secondary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis) }
                        first = false
                        if (r.custom) {
                            RowDivider()
                            TextButton(
                                onClick = { model.resetRoute(page.key) },
                                enabled = !page.saving && page.editing == null,
                                modifier = Modifier.padding(horizontal = 4.dp),
                            ) {
                                GlyphIcon(Glyph.Undo, size = 18.dp)
                                Spacer(Modifier.width(8.dp))
                                Text("回到 cca 默认的", style = Type.body)
                            }
                        }
                    } else if (page.error == null) {
                        Loading("正在向电脑要偏好表…")
                        first = false
                    }
                    page.error?.let {
                        if (!first) RowDivider()
                        Warning(it)
                    }
                }
                if (r?.judge == true) GroupFooter(Texts.swarmRouteJudge)
                r?.kinds?.forEach { k ->
                    GroupHeader(k.text)
                    Group { RouteKindRows(model, page, k) }
                }
            }
        }
    }
}

/** 偏好表里的一类：没在改时是先后列的模型和「改…」；在改时是挑好的（编号、往前、往后、去掉），「加一个模型」（按工具分组），取消、保存 */
@Composable
private fun RouteKindRows(model: AppModel, page: SwarmRoutePage, kind: SwarmRouteKind) {
    if (page.editing != kind.kind) {
        Row(Modifier.fillMaxWidth().padding(start = 16.dp, end = 4.dp, top = 4.dp, bottom = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            Text(
                Texts.swarmRouteModels(kind.models),
                style = Type.body,
                color = if (kind.models.isEmpty()) palette.secondary else palette.primary,
                modifier = Modifier.weight(1f).padding(vertical = 8.dp),
            )
            TextButton(onClick = { model.updateRoute(page.key) { it.edit(kind) } }, enabled = page.editing == null && !page.saving) {
                Text("改…", style = Type.body)
            }
        }
        return
    }
    val picked = page.picked
    picked.forEachIndexed { i, c ->
        if (i > 0) RowDivider()
        SideOrBelow(Modifier.padding(start = 16.dp, end = 4.dp), spacing = 0.dp, below = 0.dp, left = { name ->
            Row(name.padding(vertical = if (bigText()) 6.dp else 0.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                Text((i + 1).toString() + ".", style = Type.body.copy(fontFeatureSettings = Type.digits), color = palette.secondary)
                Text(c.label, style = Type.body, color = palette.primary, maxLines = oneLine(), overflow = TextOverflow.Ellipsis)
            }
        }) {
            IconButton(
                onClick = { model.updateRoute(page.key) { it.move(c, -1) } },
                enabled = i > 0,
                modifier = Modifier.semantics { contentDescription = "往前挪" },
            ) { GlyphIcon(Glyph.Chevron, Modifier.rotate(-90f), size = 16.dp) }
            IconButton(
                onClick = { model.updateRoute(page.key) { it.move(c, 1) } },
                enabled = i + 1 < picked.size,
                modifier = Modifier.semantics { contentDescription = "往后挪" },
            ) { GlyphIcon(Glyph.Chevron, Modifier.rotate(90f), size = 16.dp) }
            IconButton(
                onClick = { model.updateRoute(page.key) { it.remove(c) } },
                modifier = Modifier.semantics { contentDescription = "去掉" },
            ) { GlyphIcon(Glyph.XCircle, size = 18.dp) }
        }
    }
    if (picked.isEmpty()) Note(Texts.swarmRouteUnranked)
    RowDivider()
    // 加一个模型：点开按工具分组列出还能加的（iPhone 的 Menu 里每种工具一节）
    var adding by remember(page.key, kind.kind) { mutableStateOf(false) }
    Box {
        TextButton(onClick = { adding = true }, enabled = page.canAdd && !page.saving, modifier = Modifier.padding(horizontal = 4.dp)) {
            GlyphIcon(Glyph.Plus, size = 18.dp)
            Spacer(Modifier.width(8.dp))
            Text("加一个模型", style = Type.body)
        }
        DropdownMenu(adding, onDismissRequest = { adding = false }) {
            for (t in AccountShelf.knownTools) {
                val mine = page.addable.filter { it.tool == t }
                if (mine.isEmpty()) continue
                DropdownMenuItem(
                    text = { Text(Texts.cliProduct(t) ?: t, style = Type.footnote, color = palette.secondary) },
                    onClick = {},
                    enabled = false,
                )
                for (c in mine) {
                    DropdownMenuItem(
                        text = { Text(c.label) },
                        onClick = {
                            adding = false
                            model.updateRoute(page.key) { it.add(c) }
                        },
                    )
                }
            }
        }
    }
    RowDivider()
    Row(Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp), verticalAlignment = Alignment.CenterVertically) {
        SmallButton("取消", onClick = { model.updateRoute(page.key) { it.cancel() } })
        Spacer(Modifier.weight(1f))
        if (page.saving) {
            Spinner(16.dp)
            Spacer(Modifier.width(10.dp))
        }
        SmallButton("保存", onClick = { model.saveRoute(page.key) }, enabled = page.changed && !page.saving, prominent = true)
    }
}

/** 弹出的那一页的标题：大字一行，下面小字一行（iPhone 的 principal 那两行）。它和下面几个「共享会话」那一页（ShareViews.kt）也用 */
@Composable
internal fun SheetTitle(title: String, sub: String) {
    Column(Modifier.semantics(mergeDescendants = true) {}, horizontalAlignment = Alignment.CenterHorizontally) {
        Text(title, style = Type.headline, maxLines = 1)
        // 页头多高是定死的：系统的字号调大以后一行写不下时缩小，最小到平常那么大
        val shrink = if (bigText()) TextAutoSize.StepBased(minFontSize = Type.caption.fontSize / textScale(Type.caption), maxFontSize = Type.caption.fontSize) else null
        Text(sub, style = Type.caption, color = palette.secondary, maxLines = 1, overflow = TextOverflow.Ellipsis, autoSize = shrink)
    }
}

/** 一组里灰着的一句说明 */
@Composable
internal fun Note(text: String) {
    Text(text, style = Type.footnote, color = palette.secondary, modifier = Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp))
}

/** 正在向电脑要的那一行：转圈和一句话 */
@Composable
internal fun Loading(text: String) {
    Row(
        Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        Spinner(16.dp)
        Text(text, style = Type.callout, color = palette.secondary)
    }
}

/** 没要到的原因（iPhone 的 Label 带 exclamationmark.triangle，橙色）；small：一条里全文没要到的那一句 */
@Composable
internal fun Warning(text: String, small: Boolean = false) {
    Row(
        if (small) Modifier.fillMaxWidth() else Modifier.fillMaxWidth().padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.Top,
        horizontalArrangement = Arrangement.spacedBy(6.dp),
    ) {
        GlyphIcon(Glyph.Warning, Modifier.padding(top = 2.dp), tint = palette.orange, size = if (small) 14.dp else 16.dp)
        Text(text, style = if (small) Type.caption else Type.callout, color = palette.orange)
    }
}
