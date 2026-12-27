// 新建会话（远程启动，docs/dev/android.md「新建会话（远程启动）」，iPhone 的 LaunchSheet.swift）：那台电脑上写好的模板（工具、文件夹、参数）挑一个，
// 再挑用哪个账号起（3.7.10 起的 cca 不把账号写在模板里，说明里列着能挑的账号；旧版的 cca 的模板自己定了账号，不用挑），那台电脑上选好了由谁评审的
// 能打开「并行评审」（4.1.28 起，只对这次起的会话生效、不记；没选好的、旧版的 cca 没有这个开关），能带开场白的可以写一句，点「启动」：那台电脑起一个新的会话，起来了这一页关掉、打开它的终端。等回话的是 AppModel（startLaunch）：这一页关了也照样等，起来了照样打开
// 终端，没起成弹出来说（和 Mac App 一样）。模板在那台电脑上加、改（cca remote template），这里只能挑。账号页里点的（LaunchTarget.account：
// 那个账号的编号）只列用得了这个账号的模板，先选上这个账号；只有一个模板时先选上它
package com.cca.remote.ui

import androidx.activity.compose.BackHandler
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CenterAlignedTopAppBar
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TextField
import androidx.compose.material3.TextFieldDefaults
import androidx.compose.material3.TopAppBarDefaults
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import com.cca.remote.kit.AccountStatus
import com.cca.remote.kit.LaunchAccount
import com.cca.remote.kit.LaunchAsk
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.model.AccountMood
import com.cca.remote.model.AppModel
import com.cca.remote.model.AppState
import com.cca.remote.model.LaunchTarget
import com.cca.remote.model.lineLength
import com.cca.remote.model.openingLine
import com.cca.remote.model.sameAccount

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun LaunchSheet(model: AppModel, state: AppState, target: LaunchTarget) {
    val peer = target.peer
    val now by rememberNow(state.fetchedAt)
    val launcher = state.launcher(peer)
    val accounts = state.status(peer)?.accounts.orEmpty()
    // 账号页里点的那个账号（那台电脑放上来的账号里有它时）
    val preferred = target.account?.let { id -> accounts.firstOrNull { it.id == id } }
    val templates = if (preferred != null) state.launchTemplates(peer, preferred) else launcher?.info?.templates.orEmpty()
    // 选着的模板、账号的编号（列表刷新以后摘要可能变了：启动时照编号拿现在的那一份）
    var picked by rememberSaveable(target) { mutableStateOf<String?>(null) }
    var chosen by rememberSaveable(target) { mutableStateOf<String?>(null) }
    // 打开并行评审（reviewer 不是 null 时才有这个开关）
    var review by rememberSaveable(target) { mutableStateOf(false) }
    var line by rememberSaveable(target) { mutableStateOf("") }
    var appeared by rememberSaveable(target) { mutableStateOf(false) }
    val template = templates.firstOrNull { it.id == picked }
    // 那台电脑的 cca 让起的时候挑账号（说明里有 accounts，3.7.10 起）
    val picksAccounts = launcher?.info?.accounts != null
    // 选着的模板能挑的账号（它那个工具的）；null：还没选模板，或者那台电脑的 cca 是旧版的（用模板自己定的账号）
    val choices = template?.let { launcher?.info?.accountsFor(it) }
    val account = choices?.firstOrNull { it.id == chosen }
    // 选着的模板起的会话能打开并行评审时，由哪种工具的账号评审
    val reviewer = template?.let { launcher?.info?.reviewerFor(it) }
    // 正在等那台电脑回话（这一页关了也照样等）
    val working = peer.pid in state.launching
    val failure = state.launchFailure[peer.pid]

    // 挑的账号不在现在能挑的里面了（换了别的工具的模板、刷新以后没了）：不选了。还没挑的：账号页里点的那个账号能挑就选上它，能挑的只有一个时替人选上
    fun settle() {
        val list = templates.firstOrNull { it.id == picked }?.let { launcher?.info?.accountsFor(it) }.orEmpty()
        if (chosen != null && list.none { it.id == chosen }) chosen = null
        if (chosen == null && preferred != null) list.firstOrNull { sameAccount(it, preferred) }?.let { chosen = it.id }
        if (chosen == null && list.size == 1) chosen = list[0].id
    }

    // 选一个模板（挑的账号跟着看还能不能用，见 settle）
    fun pick(id: String?) {
        picked = id
        model.clearLaunchFailure(peer)
        settle()
    }

    val close = { model.openLaunch(null) }
    val ids = templates.map { it.id }
    LaunchedEffect(ids) {
        if (!appeared) {
            // 只有一个模板时替人选上（和 Mac App 一样：好几个时不替人挑）
            appeared = true
            if (picked == null && ids.size == 1) pick(ids[0])
        }
        // 刷新以后选着的那个没了：不替人选别的
        if (picked != null && picked !in ids) picked = null
        settle()
    }
    LaunchedEffect(launcher?.info?.accounts?.map { it.id }) { settle() }

    // 能启动：选了模板（要挑账号的也挑了）、启动器在线、开场白（写了的话）发得出去、没在等
    val ready = when {
        working || template == null || launcher?.usable != true -> false
        choices != null && account == null -> false
        else -> !template.line || (openingLine(line)?.let { LaunchAsk.lineOK(it) } ?: true)
    }
    val start = {
        val t = template
        if (ready && t != null) model.startLaunch(t, peer, account, if (t.line) openingLine(line) else null, review = review && reviewer != null)
    }
    BackHandler { close() }
    Scaffold(
        modifier = Modifier.imePadding(),
        containerColor = palette.grouped,
        topBar = {
            CenterAlignedTopAppBar(
                title = { PageTitle("新建会话", state.demo, center = true) },
                navigationIcon = {
                    TextButton(
                        onClick = close,
                        modifier = Modifier.semantics {
                            if (working) {
                                onClick(label = "会话会继续启动：启动后打开它的终端，启动失败会弹出提示") {
                                    close()
                                    true
                                }
                            }
                        },
                    ) { Text(if (working) "关闭" else "取消", style = Type.body) }
                },
                colors = TopAppBarDefaults.topAppBarColors(containerColor = palette.grouped),
            )
        },
        bottomBar = {
            Column(
                Modifier.fillMaxWidth().background(palette.grouped).navigationBarsPadding().padding(horizontal = 20.dp, vertical = 10.dp),
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                BigButton(if (working) "正在启动…" else "启动", onClick = start, modifier = Modifier.widthIn(max = 600.dp), enabled = ready, busy = working)
                Text(
                    LaunchSheet.barNote(peer.name, working, account, choices, template != null, templates.isNotEmpty()),
                    style = Type.footnote,
                    color = palette.secondary,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.widthIn(max = 600.dp),
                )
            }
        },
    ) { pad ->
        Box(Modifier.fillMaxSize().padding(pad), contentAlignment = Alignment.TopCenter) {
            Column(Modifier.widthIn(max = PageColumn.width).fillMaxWidth().verticalScroll(rememberScrollState()).padding(horizontal = PageColumn.margin).padding(bottom = 20.dp)) {
                if (launcher != null && !launcher.usable) {
                    Spacer(Modifier.height(14.dp))
                    Group {
                        IconNote(Glyph.MoonZzz, "电脑暂时收不到启动请求（可能已休眠、断网，或远程启动的后台进程没有运行），现在无法启动。")
                    }
                }
                // 模板：上面是哪台电脑、怎么挑，下面是没列出来的
                Column(Modifier.padding(start = 16.dp, end = 16.dp, top = 22.dp, bottom = 7.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                    MachineTitle(peer, state.teamTier(peer.team, peer))
                    if (launcher != null) {
                        Text(
                            if (picksAccounts) "选择电脑上的一个模板和一个账号：文件夹、参数都按模板设置（在电脑上修改），启动后会打开它的终端。"
                            else "选择电脑上的一个模板：账号、文件夹、参数都按模板设置（在电脑上修改），启动后会打开它的终端。",
                            style = Type.footnote,
                            color = palette.secondary,
                        )
                    }
                }
                Group {
                    when {
                        launcher == null -> SheetText("电脑不允许这台手机远程启动会话。")
                        templates.isEmpty() -> SheetText(
                            if (preferred != null && launcher.info.templates.isNotEmpty()) {
                                "电脑上没有能用这个账号的模板。请在 Mac 上打开 cca App 的「远程会话」，在「远程启动」中点「新建模板…」（或在终端运行 cca remote template add）。"
                            } else {
                                "电脑上还没有模板。请在 Mac 上打开 cca App 的「远程会话」，在「远程启动」中点「新建模板…」（或在终端运行 cca remote template add），模板就会显示在这里。"
                            },
                        )
                        else -> templates.forEachIndexed { i, t ->
                            if (i > 0) RowDivider(start = 58.dp)
                            TemplateRow(
                                t,
                                account = if (picksAccounts) null else LaunchSheet.templateAccount(t, accounts),
                                withAccount = !picksAccounts,
                                picked = t.id == picked,
                                enabled = !working,
                            ) { pick(t.id) }
                        }
                    }
                }
                launcher?.info?.more?.let { more -> if (more > 0) GroupFooter("电脑上还有 " + more + " 个模板没列出来（说明里放不下）") }
                if (template != null && choices != null) {
                    GroupHeader("用哪个账号")
                    Group {
                        if (choices.isEmpty()) {
                            SheetText(Texts.launchNoAccount(template.tool))
                        } else {
                            choices.forEachIndexed { i, a ->
                                if (i > 0) RowDivider(start = 58.dp)
                                PickRow(a, LaunchSheet.statusOf(a, accounts), picked = a.id == chosen, now = now, enabled = !working) {
                                    chosen = a.id
                                    model.clearLaunchFailure(peer)
                                }
                            }
                        }
                    }
                }
                if (template != null && reviewer != null) {
                    Spacer(Modifier.height(22.dp))
                    Group {
                        SwitchRow(Texts.reviewLaunch, review, enabled = !working) {
                            review = it
                            model.clearLaunchFailure(peer)
                        }
                    }
                    GroupFooter(Texts.reviewLaunchNote(reviewer, lead = template.swarm != null))
                }
                if (template != null) {
                    if (template.line) {
                        GroupHeader("开场白（选填）")
                        Group {
                            TextField(
                                value = line,
                                onValueChange = { line = it },
                                enabled = !working,
                                modifier = Modifier.fillMaxWidth(),
                                textStyle = Type.body,
                                placeholder = { Text("会话启动后发送的第一句话") },
                                minLines = 1,
                                maxLines = 5,
                                colors = TextFieldDefaults.colors(
                                    focusedContainerColor = Color.Transparent,
                                    unfocusedContainerColor = Color.Transparent,
                                    disabledContainerColor = Color.Transparent,
                                    focusedIndicatorColor = Color.Transparent,
                                    unfocusedIndicatorColor = Color.Transparent,
                                    disabledIndicatorColor = Color.Transparent,
                                ),
                            )
                        }
                        GroupFooter(LaunchSheet.lineNote(line, template.tool))
                    } else {
                        Spacer(Modifier.height(16.dp))
                        GroupFooter("这个模板不能带开场白（参数里已经有一句话了）。")
                    }
                }
                failure?.let { f ->
                    Spacer(Modifier.height(22.dp))
                    Group { IconNote(Glyph.Warning, f, palette.orange) }
                }
            }
        }
    }
}

/** 这一页的几条规矩（单元测试照它们查） */
object LaunchSheet {
    /** 「启动」下面那一句：正在等、挑了账号、还要挑账号、还要挑模板，或者一般的说法 */
    fun barNote(machine: String, working: Boolean, account: LaunchAccount?, choices: List<LaunchAccount>?, picked: Boolean, any: Boolean): String =
        when {
            working -> "正在「" + machine + "」上启动会话（最多等 20 秒）。关闭这一页也会继续，启动后会打开它的终端"
            account != null -> "用「" + (Texts.nonEmpty(account.name) ?: "账号") + "」在「" + machine + "」上启动新会话，启动后会打开它的终端"
            choices?.isNotEmpty() == true -> "选择用哪个账号启动"
            !picked && any -> "选择一个模板"
            else -> "在「" + machine + "」上启动新会话，启动后会打开它的终端"
        }

    /** 开场白下面那一句：写了多长（超了说超了）、发给谁 */
    fun lineNote(line: String, tool: String): String {
        val n = openingLine(line)?.let { lineLength(it) } ?: 0
        if (n > LaunchAsk.lineMax) return "太长了：" + n + " 个字（最多 " + LaunchAsk.lineMax + " 个）"
        return "会话启动后作为第一句话发给 " + (Texts.cliProduct(tool) ?: "它") + "。最多 " + LaunchAsk.lineMax + " 个字，换行会替换为空格"
    }

    /** 旧版的 cca：那台电脑放上来的账号里，模板定的那个（头像用） */
    fun templateAccount(t: LaunchTemplate, accounts: List<AccountStatus>): AccountStatus? =
        if (t.aid.isEmpty()) null else accounts.firstOrNull { it.aid == t.aid }

    /** 那台电脑放上来的账号里，能挑的这一个（头像、现在怎么样）：编号是同一个（都按这个配对算），对不上的再照账号摘要找 */
    fun statusOf(a: LaunchAccount, accounts: List<AccountStatus>): AccountStatus? =
        accounts.firstOrNull { it.id == a.id } ?: if (a.aid.isEmpty()) null else accounts.firstOrNull { it.aid == a.aid }
}

/** 一组里的一句灰字（没有模板、不让启动、没有能挑的账号） */
@Composable
private fun SheetText(text: String) {
    Text(text, style = Type.callout, color = palette.secondary, modifier = Modifier.fillMaxWidth().padding(16.dp))
}

/**
 * 一个模板：账号的头像（模板自己定了账号、那台电脑放上来的账号里有它时）、名字、哪个工具（模板自己定了账号的还写上哪个账号）、文件夹、参数；
 * 点一下选它
 */
@Composable
private fun TemplateRow(t: LaunchTemplate, account: AccountStatus?, withAccount: Boolean, picked: Boolean, enabled: Boolean, pick: () -> Unit) {
    val tool = Texts.templateTool(t, withAccount)
    Row(
        Modifier.fillMaxWidth()
            .selectable(selected = picked, enabled = enabled, role = Role.RadioButton, onClick = pick)
            .alpha(if (enabled) 1f else 0.5f)
            .padding(horizontal = 16.dp, vertical = 11.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (account != null) AccountAvatar(account, 30.dp) else GrayMark(Glyph.Terminal)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Text(Texts.nonEmpty(t.name) ?: tool, style = Type.body.copy(fontWeight = FontWeight.Medium), color = palette.primary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Text(tool, style = Type.caption, color = palette.secondary, maxLines = 1, overflow = TextOverflow.Ellipsis)
            Texts.nonEmpty(t.dir)?.let { Text(it, style = Type.caption, color = palette.secondary, maxLines = 1, overflow = TextOverflow.MiddleEllipsis) }
            Texts.nonEmpty(t.args)?.let {
                Text(it, style = Type.caption2.copy(fontFamily = FontFamily.Monospace), color = palette.secondary, maxLines = 2, overflow = TextOverflow.Ellipsis)
            }
            // 另外设的模型、思考强度、快速模式
            Texts.nonEmpty(Texts.templateKnobs(t))?.let { Text(it, style = Type.caption, color = palette.secondary, maxLines = 1, overflow = TextOverflow.Ellipsis) }
            // 带着「协作」的：起的会话当领队，队员用那台电脑上圈的账号（这里挑不了，领队自己点名）
            t.swarm?.let { sw ->
                Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(4.dp)) {
                    GlyphIcon(Glyph.People, tint = palette.secondary, size = 12.dp)
                    Text(Texts.templateSwarm(sw), style = Type.caption, color = palette.secondary, maxLines = 3, overflow = TextOverflow.Ellipsis)
                }
            }
        }
        Check(picked, Modifier.align(Alignment.CenterVertically))
    }
}

/** 能挑的一个账号：头像、名字（那台电脑上的叫法）和套餐、现在怎么样（那台电脑放上来的账号里有它时：额度用完了、建议先用……）；点一下选它 */
@Composable
private fun PickRow(a: LaunchAccount, status: AccountStatus?, picked: Boolean, now: Double, enabled: Boolean, pick: () -> Unit) {
    Row(
        Modifier.fillMaxWidth()
            .selectable(selected = picked, enabled = enabled, role = Role.RadioButton, onClick = pick)
            .alpha(if (enabled) 1f else 0.5f)
            .padding(horizontal = 16.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        if (status != null) AccountAvatar(status, 30.dp) else GrayMark(Glyph.PersonFill)
        Column(Modifier.weight(1f), verticalArrangement = Arrangement.spacedBy(3.dp)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    Texts.nonEmpty(a.name) ?: "账号",
                    style = Type.body.copy(fontWeight = FontWeight.Medium),
                    color = palette.primary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (status != null && status.plan.isNotEmpty()) PlanBadge(status.plan, status.tier)
            }
            status?.let { MoodLine(AccountMood(it, now), if (it.isAPI) "第三方 API" else null, now) }
        }
        Check(picked)
    }
}

/** 选着的那一行右边的勾（没选着的占着位置不画） */
@Composable
private fun Check(on: Boolean, modifier: Modifier = Modifier) {
    GlyphIcon(Glyph.Check, tint = palette.accent, size = 17.dp, modifier = modifier.alpha(if (on) 1f else 0f))
}

/** 没有头像时的灰圆（模板、不在「账号」页里的账号） */
@Composable
private fun GrayMark(glyph: Glyph) {
    Box(Modifier.size(30.dp).background(SystemGray.copy(alpha = 0.6f), CircleShape), contentAlignment = Alignment.Center) {
        GlyphIcon(glyph, tint = Color.White, size = 15.dp)
    }
}

/** 账号现在怎么样那一句（iPhone 的 MoodLine）：灰字，快用完了、建议先用接在后面；prefix（第三方 API）在前面，中间一个更淡的点 */
@Composable
internal fun MoodLine(m: AccountMood, prefix: String?, now: Double) {
    val p = palette
    val text = buildAnnotatedString {
        if (prefix != null) {
            withStyle(SpanStyle(color = p.secondary)) { append(prefix) }
            withStyle(SpanStyle(color = p.tertiary)) { append(" · ") }
        }
        withStyle(SpanStyle(color = p.secondary)) { append(moodLineText(m, now)) }
    }
    Text(text, style = Type.caption, maxLines = 2, overflow = TextOverflow.Ellipsis)
}

internal fun moodLineText(m: AccountMood, now: Double): String {
    var s = Texts.mood(m, now)
    if (m.nearLimit) s += " · 即将用完"
    if (m.useFirst != null) s += " · 建议先用"
    return s
}
