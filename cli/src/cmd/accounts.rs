//! env、rows / node-rows / node-default、check、add / add-api / rename / reorder / rm、set-last、edit-form / edit-apply、prompt-emit、
//! nodes-allowed / set-nodes / nodes-preselect / nodes-lost / select-lines、sync-state、slot-rows、accounts-json、file-replace（PY_SRC 的 `cmd_env` 到 `cmd_rm`、
//! `cmd_nodes_allowed` 到 `cmd_set_nodes`、`cmd_slot_rows`）。
//! （select-lines、slot-rows、file-replace 登记在 corenet 里，accounts-json 在 table 里。）

use super::codex::codex_probe;
use super::fingerprint::report::{glance, Glance};
use super::fingerprint::threshold::threshold_in;
use super::table::{account_named, need};
use super::team::plans::{plate, Paint};
use super::{arg, arity, Cmd};
use crate::core::base::*;
use crate::core::ctx::{cfg_save, ctx, policy_skip_add, table_problems};
use crate::core::model::*;
use crate::core::policy::{alias_locks, alias_problem, by_whom, policy_map, policy_raw};
use crate::core::tool::{t, tools, Kind, Tool, CLAUDE_SHARED, CODEX_PROVIDER};
use crate::py::fs::{load_quiet, save_json};
use crate::py::hash::sha1_hex;
use crate::py::io;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::proc::env_or_empty;
use crate::py::text::{self, sh_quote};
use crate::py::uni;
use crate::py::{die, exit, Fail, R};
use crate::{dict, err, out, re};
use std::collections::HashMap;
use std::rc::Rc;

/// 这个模块移植好的子命令
pub const CMDS: &[Cmd] = &[
    Cmd::all("env", cmd_env),
    Cmd::all("launch-args", cmd_launch_args),
    Cmd::all("claude-resume", super::resume::cmd_claude_resume),
    Cmd::all("codex-resume", super::codex_resume::cmd_codex_resume),
    Cmd::all("prompt-emit", cmd_prompt_emit),
    Cmd::all("check", cmd_check),
    Cmd::all("add", cmd_add),
    Cmd::all("add-api", cmd_add_api),
    Cmd::all("rename", cmd_rename),
    Cmd::all("reorder", cmd_reorder),
    Cmd::all("rm", cmd_rm),
    Cmd::all("rows", cmd_rows),
    Cmd::all("set-last", cmd_set_last),
    Cmd::all("node-rows", cmd_node_rows),
    Cmd::all("node-default", cmd_node_default),
    Cmd::all("nodes-allowed", cmd_nodes_allowed),
    Cmd::all("nodes-preselect", cmd_nodes_preselect),
    Cmd::all("nodes-lost", cmd_nodes_lost),
    Cmd::all("set-nodes", cmd_set_nodes),
    Cmd::all("edit-form", cmd_edit_form),
    Cmd::all("edit-apply", cmd_edit_apply),
    Cmd::all("sync-state", cmd_sync_state),
    Cmd::all("node-assign", cmd_node_assign),
];

/// `py launch-args 账号 -- 用户参数…`：只这一次启动加在用户参数前面的（bash 的 run_account 记进 LAUNCH_ARGS，放在 ACC_ARGS 后面）。
/// 和 `py env` 的 ACC_ARGS 分开：它要看用户参数，而切节点时 pick_route 会重新 eval `py env`。agy 干活的会话（交互的、打印模式）
/// 的 --settings 里挡住 ~/.cca 里的登录凭证，交互的会话再带上 cca 的状态栏命令（记下套餐，做完了、在等你时推通知：`agy_launch_args`）；
/// Codex 干活的会话（交互的、exec、review）带上挡住登录凭证的权限配置（guard.rs 的 `codex_guard_args`），交互的会话再带上推通知的
/// notify（`codex_launch_args`）。凭证挡不住时（用户自己指定了沙箱……）LAUNCH_NOTE 是原因，bash 启动前说一句；挡住了、用不着的是空的。
/// `--hosted`（`py launch-args 账号 --hosted -- …`）：这次在会话宿主里（bash 的 HOSTED），Codex 另让它把在等你写成终端的通知序列。
/// `--inline`：这次用普通屏幕（`py env` 的 ACC_INLINE，remote/manage.rs 的 `inline_screen`）：Codex 加 --no-alt-screen，agy 的
/// 渲染模式是整个全屏的这一次改回默认的（Claude Code 的在 `py env` 的 ACC_ARGS 里：`run_args`）。
/// `--review`：这个会话打开并行评审（bash 的 REVIEW_ON：启动时带了 `--review`）：Codex 带上评审的钩子（review/hook.rs）
pub fn cmd_launch_args(args: &[String]) -> R<()> {
    let (mut hosted, mut inline, mut review, mut swarm) = (false, false, false, None);
    let mut at = 1;
    loop {
        match args.get(at).map(String::as_str) {
            Some("--hosted") => hosted = true,
            Some("--inline") => inline = true,
            Some("--review") => review = true,
            Some("--swarm") => {
                at += 1;
                swarm = args.get(at).and_then(|s| s.split_once(':')).map(|(id, seal)| (id.to_string(), seal.to_string()));
                if swarm.is_none() {
                    return Err(Fail::Die("TypeError: cmd_launch_args 的 --swarm 要写成 编号:封记".into()));
                }
            }
            Some("--") => break,
            _ => return Err(Fail::Die(format!("TypeError: cmd_launch_args 的参数不对（给了 {} 个）", args.len()))),
        }
        at += 1;
    }
    let user = &args[at + 1..];
    // cca 自己起来替它干活的：并行评审的那个进程（review.rs：只写得了副本，和它的 TMPDIR，LAUNCH_TMPDIR）、在 iPhone 上接着做登录的（login/
    // ios_agent.rs：只用得了手机的那几个工具）。限制加不上时 LAUNCH_NOTE 是原因，bash 不启动它
    let limits = if super::review::is_reviewer() {
        Some(super::review::launch_args(t(), &args[0]))
    } else if super::login::ios_agent::is_helper() {
        Some(super::login::ios_agent::launch_args(t(), &args[0]).map(|a| (a, String::new())))
    } else {
        None
    };
    if let Some(got) = limits {
        let ((out, tmp), note) = match got {
            Ok(got) => (got, String::new()),
            Err(why) => ((Vec::new(), String::new()), why),
        };
        sh_array("LAUNCH_ARGS", &out);
        sh(&[("LAUNCH_NOTE", &note), ("LAUNCH_TMPDIR", &tmp)]);
        return Ok(());
    }
    let (mut out, note) = match t().kind {
        Kind::Agy => super::agy::agy_launch_args(&args[0], user, inline),
        Kind::Codex => {
            let (mut out, note) = super::guard::codex_guard_args(&args[0], user);
            out.extend(super::codex::codex_launch_args(&args[0], user, hosted, inline, review));
            (out, note)
        }
        Kind::Claude => (Vec::new(), None),
    };
    // `--swarm 编号:封记`：多账号协作的领队（bash 的 `cmd_swarm`），注入协作的 MCP 服务（swarm/mcp.rs 的 `lead_args`）
    if let Some((id, seal)) = &swarm {
        out.extend(super::swarm::lead_args(t().name, id, seal));
    }
    sh_array("LAUNCH_ARGS", &out);
    sh(&[("LAUNCH_NOTE", note.as_deref().unwrap_or(""))]);
    Ok(())
}

/// 每个账号都输出全部变量（不适用的为空）：bash 里循环 eval 时不会留着上一个账号的值。
/// ACC_HOME 是交给工具的配置目录（CLAUDE_CONFIG_DIR / CODEX_HOME），ACC_ARGS 是启动时加在用户参数前面的，
/// ACC_FLAGS 是 cca 运行这个工具时都要加的
pub fn cmd_env(args: &[String]) -> R<()> {
    arity("cmd_env", args, 1, 1)?;
    let (c, table, _) = ctx()?;
    let mut key = args[0].clone();
    if !table.has(&key) {
        // 会话开着时改了别名：按邮箱找回同一个账号
        let id = acct_id(&key, t());
        if let Some(k) = table.keys().into_iter().find(|k| acct_id(k, t()) == id) {
            key = k.to_string();
        }
    }
    need(&table, &key)?;
    let v = table.at(&key);
    let api = v.as_dict();
    let host = c
        .get("proxy_host")
        .filter(|h| h.truthy())
        .unwrap_or_else(|| c.dict("router").and_then(|r| r.get("host")).unwrap_or_else(|| "".into()));
    // 直连的第三方 API 账号没有端口
    let port = t().state(&c, false).at("ports").as_dict().and_then(|p| p.get(&key)).filter(|p| p.truthy());
    let port_num = port.as_ref().map(|p| p.as_int().unwrap_or_else(|| panic!("TypeError: 端口不是整数（{}）", p.py_repr())));
    let (a, e) = parse_key(&key);
    let id = acct_id(&key, t());
    let dir = adir(&key);
    let no_proxy = c.at("no_proxy");
    let empty = || V::from("");
    sh_vals(&[
        ("ACC_KEY", V::from(&key)),
        ("ACC_ID", V::from(&id)),
        ("ACC_ALIAS", V::from(&a)),
        ("ACC_EMAIL", V::from(&e)),
        ("ACC_NAME", V::from(if a.is_empty() { &e } else { &a })),
        ("ACC_LABEL", V::from(label_of(&key))),
        ("ACC_KIND", V::from(if api.is_some() { "api" } else { "oauth" })),
        ("ACC_NODE", V::from(node_of(&v)).or("直连")),
        ("ACC_PORT", port.clone().unwrap_or_else(empty)),
        // 路由器端口池里这个账号的名字（route_router 回读校验槽位用）
        ("ACC_POOLNAME", V::from(format!("{}{}", t().pool_prefix, id))),
        ("ACC_SLOT", port_num.map_or_else(empty, |p| V::Int(p - FIRST_PORT + 1))),
        (
            "ACC_PROXY",
            match port_num {
                Some(p) if host.truthy() => V::from(format!("http://{}:{}", host.py_str(), p)),
                _ => empty(),
            },
        ),
        ("ACC_BASE_URL", api.as_ref().map_or_else(empty, |d| V::from(api_url(d)))),
        ("ACC_MODEL", api.as_ref().and_then(|d| d.get("model")).filter(|m| m.truthy()).unwrap_or_else(empty)),
        ("ACC_DIR", V::from(&dir)),
        ("ACC_HOME", V::from(cdir(&key))),
        ("ACC_MASTER", V::from(&t().master)),
        ("ACC_CHROME_DIR", V::from(path::join(&dir, "chrome"))),
        ("ACC_DESKTOP_DIR", V::from(path::join(&dir, "desktop"))),
        // 账号的 Chrome、桌面 App 的时区跟不跟出口（session.rs 的 exit_tz_on；默认跟）：1 或者空的
        ("ACC_TZ", V::from(if super::session::exit_tz_on(&c, &key) { "1" } else { "" })),
        // 交给 Claude Code 的记忆目录（claude_env 设成 CLAUDE_CODE_REMOTE_MEMORY_DIR）；别的工具、算不出时是空的
        ("ACC_MEMORY_DIR", V::from(if t().kind == Kind::Claude { memory_dir(&cdir(&key), &t().master) } else { String::new() })),
        ("CCA_NO_PROXY", no_proxy.clone()),
        (
            "CCA_PROXY_BYPASS",
            V::from(bypass_list(
                no_proxy.as_str().unwrap_or_else(|| panic!("AttributeError: no_proxy 不是字符串（{}）", no_proxy.py_repr())),
            )),
        ),
        ("CCA_MIN_TRUST", c.at("min_trust")),
        // 远程会话的开关（cca remote on）：开着时 run_account 把客户端放进会话宿主里运行
        ("CFG_REMOTE", V::from(if super::remote::remote_on(&c) { "1" } else { "" })),
        // 这次用普通屏幕（remote/manage.rs 的 inline_screen：远程启动的会话、cca remote inline on）：run_account 照它给 py launch-args
        // 加 --inline（Codex、agy）；Claude Code 的在下面的 ACC_ARGS 里
        ("ACC_INLINE", V::from(if super::remote::inline_screen() { "1" } else { "" })),
    ]);
    sh_array("ACC_ARGS", &t().run_args(&key, &v));
    sh_array("ACC_FLAGS", &t().flags());
    Ok(())
}

/// 第三方 API 账号交给 Claude Code 的环境：接口地址、关掉发往 Anthropic 的遥测和更新检查、模型；
/// 表里 env 写的变量最后覆盖（地址和凭证除外，校验时已经拒绝）
pub fn api_env(v: &Dict) -> Dict {
    let env = dict! { "ANTHROPIC_BASE_URL" => api_url(v), "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC" => "1" };
    if let Some(m) = v.get("model").filter(model_ok) {
        for n in
            ["ANTHROPIC_MODEL", "ANTHROPIC_DEFAULT_OPUS_MODEL", "ANTHROPIC_DEFAULT_SONNET_MODEL", "ANTHROPIC_DEFAULT_HAIKU_MODEL"]
        {
            env.set(n, &m);
        }
    }
    if let Some(x) = v.dict("env") {
        for (k, val) in x.items() {
            if ENV_NAME_RE.matches(&k) && !ENV_RESERVED.matches(&k) {
                env.set(k, val.py_str());
            }
        }
    }
    env
}

/// 第三方 API 账号的 claude --settings：key 由 apiKeyHelper 现取（回调 cca _api-key，不进环境变量），
/// 地址、模型写在 env 里。--settings 的优先级高于共享的 settings.json 和进程环境，谁也盖不掉它们。另带着 claude_hooks
pub fn api_settings(key: &str, v: &Dict) -> String {
    json::dumps(&V::Dict(api_settings_dict(key, v)), json::LINE)
}

/// `api_settings` 的那一份，还没写成 JSON（`run_args` 还要往里加）
fn api_settings_dict(key: &str, v: &Dict) -> Dict {
    let settings = api_base_settings(key, v);
    if let Some(h) = claude_hooks(key) {
        settings.set("hooks", h);
    }
    settings
}

/// 经 --settings 交给 Claude Code 的 hooks：SessionStart（会话开始、续接、/clear、压缩以后）回调 cca _session-start 账号目录名，
/// 把会话 id 记进这个账号目录的 sessions.jsonl（cost.rs 的 cmd_session_start）。折合金额靠它认出没有 session-owner 的会话
/// 是哪个账号的（Claude Code 2.1.316 及以前不写 session-owner），第三方 API 账号的会话靠它不算进来。
/// 和用户自己的 settings.json 里的 hook 一起跑（--settings 不顶掉它们，实测 2.1.328），/hooks 里看得到这一条；
/// 用户自己再写 --settings 时 Claude Code 只认后写的那个，这一条就没了（那些会话照旧按 session-owner 认）。折合金额关掉了不加
pub fn session_hook(key: &str) -> Option<Dict> {
    if !super::cost::cost_on() {
        return None;
    }
    let command = format!("{} _session-start {}", sh_quote(&SELF_PATH), sh_quote(&acct_id(key, t())));
    let hook = dict! { "type" => "command", "command" => command, "timeout" => 10 };
    Some(dict! { "SessionStart" => crate::list![dict! { "hooks" => crate::list![hook] }] })
}

/// 第三方 API 账号的地址、模型和 apiKeyHelper（不带钩子：并行评审的 Claude Code 只要这几样，review/claude.rs）
pub(crate) fn api_base_settings(key: &str, v: &Dict) -> Dict {
    let helper = format!("{} _api-key {}", sh_quote(&SELF_PATH), sh_quote(&acct_id(key, t())));
    dict! { "apiKeyHelper" => helper, "env" => api_env(v) }
}

/// 经 --settings 交给 Claude Code 的全部 hooks：session_hook，再加 cca 自己带的「做完了 / 在等你」（remote/hook.rs：Stop、
/// PermissionRequest、Notification，回调 cca _remote-hook）——远程会话开着时（推给接着这个会话的各处），或者这台 Mac 上弹通知时
/// （popup.rs 的 `on`：macOS 上 config.json 的 popup 不是 false），定时任务的会话总是带（宿主照它们记做得怎么样）；多账号协作的领队、队员再加看板的三个（swarm/inject.rs，接在同一个
/// 事件已有的后面）。都没有是 None
pub fn claude_hooks(key: &str) -> Option<Dict> {
    let hooks = session_hook(key).unwrap_or_default();
    if super::remote::notify_hooks_on() || super::remote::popup_on() || super::remote::scheduled_run().is_some() {
        for (event, groups) in super::remote::notify_hooks().items() {
            hooks.set(event, groups);
        }
    }
    if let Some((id, me)) = super::swarm::inject::member() {
        super::swarm::inject::claude_hooks(&hooks, &id, &me);
    }
    (!hooks.is_empty()).then_some(hooks)
}

/// ~/.cca 里绝不给 Claude 读写的（在不在工作目录里都挡，用户同意了、bypassPermissions 时也一样）：登录凭证和浏览器资料（以前拉维护者
/// 映射的 deploy key 的私钥、维护者的参考节点（policy/id_ed25519、policy/nodes.json：3.6.0 升级时删掉，没删成的设备上可能还有）、
/// 内置代理里的节点密钥、去掉了的自己的同步服务器留下的加入信息、这台设备在它上面的私钥和部署到托管平台时
/// 还没用上的口令（hub/hub.json、hub/id_ed25519、hub-hosted.json：3.5.3 以前加入过的设备上可能还有，升级时删掉）、Team 的整个目录（根密钥、管理员的主密钥、这台设备的密钥和拿到的配置：里面有节点凭证）、Codex 的登录 token、各账号的
/// Chrome 和桌面 App 资料目录里的 cookie，包括这个账号自己的；没有钥匙串的系统上 Claude Code 的登录凭证、cca 存的 API key；多账号协作的记录：
/// 起队员用的环境在里面，模型改了它就能让队员带着别的环境起来，封条 `seal` 只管圈定的账号和上限——领队的 MCP 服务不归这些规则管，照样读写；
/// 会话共享的记录：模型改了它就能让只能看的变成能操作的；定时任务：到点自己发给模型的话在里面）。
/// ~/.cca 里新加了凭证类的文件要补进来
pub const CCA_DIR_PRIVATE: &[&str] = &[
    "policy/id_ed25519",
    "policy/nodes.json",
    "hub/hub.json",
    "hub/id_ed25519",
    "hub-hosted.json",
    "teams/**",
    "codex/accounts/*/codex/auth.json",
    "accounts/*/chrome/**",
    "accounts/*/desktop/**",
    "codex/accounts/*/chrome/**",
    "codex/accounts/*/desktop/**",
    "core/nodes.json",
    "core/custom-nodes.json",
    "core/config.yaml",
    "accounts/*/claude/.credentials.json",
    "secrets/**",
    "swarm/**",
    // 账号风控的本机轨迹、墓碑与同步缓存（risk/）：挡住三种 AI 工具自读多账号关联信息
    "risk/**",
    // 并行评审（review.rs）：收会话内容的 socket，给评审用的 Antigravity 数据目录（里面链着账号的登录）
    "review/**",
    // 在 iPhone 上登录、脚本没走完时请 Gemini 接着做（login/ios_agent.rs）：点手机用的 socket，给它的 Antigravity 数据目录（同上）
    "ios/**",
    // 会话共享（remote/share.rs）：哪个会话共享给了谁、能不能操作，打开别人的共享链接用的密钥
    "remote/share/**",
    // 定时任务（remote/schedule/）：到点自己发给模型的那段话在里面，模型改了它就能给自己留一句以后没人看着时再执行的话
    "remote/schedule/**",
    // agy 的登录和拷给 Antigravity App 的那一份；unified 的另是一份（tool.rs 的 `agy_token`）
    "agy/accounts/*/gemini/antigravity-cli/antigravity-oauth-token",
    "agy/accounts/*/gemini/antigravity-cli/antigravity-oauth-token-unified",
    "agy/accounts/*/gemini/jetski-standalone-oauth-token",
    "agy/accounts/*/gemini/jetski-standalone-oauth-token-unified",
    "agy/accounts/*/desktop/**",
    // Antigravity App 用的主目录：里面的 .gemini 链到账号的数据目录（登录 token 在那里），挡住绕这条路去读的
    "agy/accounts/*/app-home/**",
    "agy/accounts/*/chrome/**",
    // 账号浏览器资料的本机备份（browser.rs）：资料目录的拷贝，Cookie 在里面；恢复、导入时中转用的临时目录也在这里面
    "accounts/*/browser-backups/**",
    "codex/accounts/*/browser-backups/**",
    "agy/accounts/*/browser-backups/**",
];

/// Claude Code 默认只对这个账号自己的目录（adir：~/.cca/accounts/<账号目录名>）放开权限：加成工作目录（--add-dir），
/// 它的用量、出口检测、Claude Code 自己的配置读起来不用确认，改动照权限模式走。账号目录里共享的目录是链到 ~/.claude 的符号链接，
/// Claude Code 判断权限时先解析链接，所以它们的真实路径也加上（shared_real_dirs）。整个 ~/.cca 不加：账号表、config.json、Team 的配置、
/// 别的账号的目录都不在工作目录里，读之前照权限模式确认。登录凭证和浏览器资料用 --disallowedTools 挡住整个 ~/.cca 的
/// （CCA_DIR_PRIVATE，包括这个账号自己的 Chrome、桌面 App 资料目录；规则里 // 开头是绝对路径，Read 规则也管 cat、head
/// 这类命令）。两个参数都写成 --x=值：它们能跟好几个值，分开写会把后面用户写的提示词也吞进去。
/// 路径里有空格、逗号、括号、引号时规则写不准，就整个不加。config.json 的 claude_add_dir 设成 false 不加
pub fn cca_dir_args(key: &str) -> Vec<String> {
    let dirs = add_dirs(key);
    if dirs.is_empty() {
        return Vec::new();
    }
    let root = path::realpath(&CCA_HOME);
    let mut rules = Vec::new();
    for p in CCA_DIR_PRIVATE {
        for tool in ["Read", "Edit"] {
            rules.push(format!("{tool}(/{root}/{p})"));
        }
    }
    let mut out: Vec<String> = dirs.iter().map(|d| format!("--add-dir={d}")).collect();
    out.push(format!("--disallowedTools={}", rules.join(",")));
    out
}

/// cca_dir_args 交给 Claude Code 的工作目录（--add-dir）：账号目录、共享目录的真实路径（shared_real_dirs）。claude_add_dir 设成
/// false、~/.cca 的真实路径里有规则写不准的字符时是空的。claude_sync 照这一份在 projects 里记上信任过，两边总是同一份
pub fn add_dirs(key: &str) -> Vec<String> {
    let off = load_quiet(&CFG)
        .and_then(|c| c.as_dict())
        .and_then(|c| c.get("claude_add_dir"))
        .is_some_and(|x| x.as_bool() == Some(false));
    let root = path::realpath(&CCA_HOME);
    if off || re!(r"[\s,()\x22\x27\\]").found(&root) {
        return Vec::new();
    }
    let mut out = vec![adir(key)];
    out.extend(shared_real_dirs(&cdir(key), &path::realpath(&HOME), &root));
    out
}

/// 账号的配置目录（cd）里共享的目录（CLAUDE_SHARED 里链到 ~/.claude 的：会话记录和记忆、skills、plans……）的真实路径，照
/// CLAUDE_SHARED 的顺序、去重。只加账号目录的话，Claude Code 解析链接以后这些都在工作目录外面：读记忆、会话记录、skills 要确认，
/// Bash 里的 cat、ls、grep 被挡。ide 不加（锁文件里是 IDE 插件的认证 token）；不是链接的（就在账号目录里）、指向的不是目录的、
/// 路径里有规则写不准的字符的、是家目录或 ~/.cca（或它们的上层）的、在 ~/.cca 里面的也不加。home、root：家目录、~/.cca 的真实路径
fn shared_real_dirs(cd: &str, home: &str, root: &str) -> Vec<String> {
    let within = |p: &str, dir: &str| p == dir || p.starts_with(&format!("{}/", dir.trim_end_matches('/')));
    let mut out: Vec<String> = Vec::new();
    for n in CLAUDE_SHARED.iter().filter(|n| **n != "ide") {
        let link = path::join(cd, n);
        if !path::islink(&link) {
            continue;
        }
        let real = path::realpath(&link);
        if path::isdir(&real)
            && !re!(r"[\s,()\x22\x27\\]").found(&real)
            && !within(home, &real)
            && !within(root, &real)
            && !within(&real, root)
            && !out.contains(&real)
        {
            out.push(real);
        }
    }
    out
}

/// 交给 Claude Code 的 CLAUDE_CODE_REMOTE_MEMORY_DIR（claude_env 里设）：账号的 projects 链到主目录 ~/.claude 的 projects 时是主目录的
/// 真实路径，别的是空的（不设）。不设时 Claude Code 把自己的记忆目录算成 CLAUDE_CONFIG_DIR 下的 projects/<项目>/memory，判断权限时
/// 却先解析链接，对不上：读写自己的记忆都要确认（在 .claude 下面，算敏感路径）。设成主目录的真实路径以后和不用 cca 时一样。
/// 它只换记忆的上一层（projects/<项目>/memory、用户级的 agent-memory，项目的目录名照旧），这两样本来就经链接放在主目录里，位置不变
fn memory_dir(cd: &str, master: &str) -> String {
    let projects = path::join(cd, "projects");
    let real_master = path::realpath(master);
    if path::islink(&projects) && path::realpath(&projects) == path::join(&real_master, "projects") {
        real_master
    } else {
        String::new()
    }
}

/// TOML 的基本字符串（JSON 的字符串写法正好是它的子集）
pub fn toml_str(s: &str) -> String {
    json::dump_str(s, false)
}

/// 第三方 API 账号交给 codex 的 -c：只给这次启动用的模型服务（OpenAI Responses 接口）。key 由 auth.command 回调
/// cca _api-key codex 账号目录名 现取，不进环境变量和命令行；-c 的优先级高于共享的 config.toml
pub fn codex_api_args(key: &str, v: &Dict) -> Vec<String> {
    let id = acct_id(key, t());
    let args: Vec<String> = ["_api-key", "codex", id.as_str()].iter().map(|x| toml_str(x)).collect();
    let auth = format!("{{command = {}, args = [{}]}}", toml_str(&SELF_PATH), args.join(", "));
    let prov = format!(
        "{{name = {}, base_url = {}, wire_api = {}, auth = {}}}",
        toml_str(&name_of(key)),
        toml_str(&api_url(v)),
        toml_str("responses"),
        auth
    );
    let mut out = vec![
        "-c".to_string(),
        format!("model_provider={}", toml_str(CODEX_PROVIDER)),
        "-c".to_string(),
        format!("model_providers.{CODEX_PROVIDER}={prov}"),
    ];
    if let Some(m) = v.get("model").filter(model_ok) {
        out.push("-c".to_string());
        out.push(format!("model={}", toml_str(&m.py_str())));
    }
    out
}

/// 提问会话（PROTOCOL 4.6）：把一页提问写进事件文件，打印序号。描述从 stdin 读（k=v，一行一条；field= 开始一个字段）。
/// 序号 = 文件里已有的 ask 事件数 + 1：提问常在子 shell 里，变量带不出来
pub fn cmd_prompt_emit(args: &[String]) -> R<()> {
    arity("cmd_prompt_emit", args, 0, 0)?;
    let Some(events) = crate::py::proc::getenv("CCA_EVENTS").filter(|s| !s.is_empty()) else {
        return die("cca(py): 没有事件文件");
    };
    let fields = List::new();
    let page = dict! { "v" => 1, "ev" => "ask", "seq" => 0, "q" => "", "title" => "", "message" => "", "fields" => &fields };
    let mut cur: Option<Dict> = None;
    let input = io::read_stdin_text();
    for line in input.split_inclusive('\n') {
        let line = line.strip_suffix('\n').unwrap_or(line);
        let Some((k, v)) = line.split_once('=') else { continue };
        if matches!(k, "q" | "title" | "message" | "submit") {
            page.set(k, v);
            continue;
        }
        if k == "field" {
            let f = dict! { "id" => v, "kind" => "text", "label" => "", "default" => "", "value" => "", "error" => "", "hint" => "", "optional" => false };
            fields.push(&f);
            cur = Some(f);
            continue;
        }
        let Some(cur) = &cur else { continue };
        match k {
            "prompt" => {
                if !cur.truthy("label") {
                    cur.set("label", prompt_label(v));
                }
            }
            "optional" => cur.set(k, v == "1"),
            "opt" => {
                let mut parts = v.split('\t').chain(["", ""]);
                let (value, label, note) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""), parts.next().unwrap_or(""));
                let opts = match cur.list("options") {
                    Some(l) => l,
                    None => {
                        let l = List::new();
                        cur.set("options", &l);
                        l
                    }
                };
                opts.push(dict! { "value" => value, "label" => label, "note" => note });
            }
            "min" => {
                let n = text::to_int(v).ok_or_else(|| {
                    Fail::Value(format!("invalid literal for int() with base 10: {}", crate::py::obj::repr_str(v)))
                })?;
                cur.set(k, n);
            }
            // 多行文字（kind 是 code 的字段）：一行一条
            "code" => {
                let old = cur.at("value").py_str();
                cur.set("value", if old.is_empty() { v.to_string() } else { format!("{old}\n{v}") });
            }
            // 空的 label 不盖掉已有的（prompt 那一行可能已经给过名字）
            "kind" | "label" | "default" | "value" | "error" | "hint" | "detail" | "severity" | "skip" | "section" | "style"
                if !v.is_empty() || k != "label" =>
            {
                cur.set(k, v)
            }
            _ => {}
        }
    }
    let seen = std::fs::read(&events)?;
    let asks = seen.split_inclusive(|b| *b == b'\n').filter(|row| row.windows(10).any(|w| w == b"\"ev\":\"ask\"")).count();
    page.set("seq", asks + 1);
    let mut line = json::dumps(&V::Dict(page), json::Fmt::new().utf8().compact());
    line.push('\n');
    use std::io::Write;
    std::fs::OpenOptions::new().append(true).create(true).open(&events)?.write_all(line.as_bytes())?;
    out!("{}", asks + 1);
    Ok(())
}

/// 没有专门写名字时，用终端的提示语当名字（去掉前后的空白、冒号和方括号里的默认值）
pub fn prompt_label(p: &str) -> String {
    let s = re!(r"\s*\[[^\]]*\]\s*[：:]?\s*$").sub("", text::strip(p));
    text::rstrip_chars(&s, "：: ").to_string()
}

/// 这不像邮箱、或者这个邮箱已经在账号表里了；没问题返回空字符串
pub fn email_problem(table: &Dict, email: &str) -> String {
    if !EMAIL_RE.matches(email) {
        return "这不像邮箱地址（例如 name@example.com）".into();
    }
    for k in table.keys() {
        if parse_key(&k).1.to_lowercase() == email.to_lowercase() {
            return format!("这个邮箱已经添加过了：{}", label_of(&k));
        }
    }
    String::new()
}

/// 新增账号时逐项校验：合格时打印规范化后的值（邮箱转小写），不合格时打印原因并返回 1
pub fn cmd_check(args: &[String]) -> R<()> {
    arity("cmd_check", args, 2, 2)?;
    let field = args[0].as_str();
    let mut value = text::strip(&args[1]).to_string();
    match field {
        "email" | "gmail" | "ios_browser" => value = value.to_lowercase(),
        "url" => value = value.trim_end_matches('/').to_string(),
        _ => {}
    }
    let problem = |ok: bool, msg: &str| if ok { String::new() } else { msg.to_string() };
    let p = if value.is_empty() {
        String::new()
    } else {
        match field {
            // Gmail 地址（小写；也是钥匙串的账户名，交给 security -i）
            "gmail" => problem(
                re!(r"^[a-z0-9._%+-]+@[a-z0-9-]+(\.[a-z0-9-]+)+$").matches(&value),
                "这不像邮箱地址（只认字母、数字和 . _ % + - 组成的地址）",
            ),
            "url" => url_problem(&value, t()),
            "model" => problem(MODEL_RE.matches(&value), MODEL_MSG),
            "host" => problem(HOST_RE.matches(&value), "地址写成 192.168.1.2 或者主机名（不带 http://、端口和空格）"),
            "sshuser" => problem(SSH_USER_RE.matches(&value), "用户名只能有字母、数字、点、下划线和连字符"),
            "teamname" => problem(crate::cmd::team::doc::team_name_ok(&value), "Team 的名字要 1～64 个字符，不能有控制字符"),
            "port" => {
                let ok = re!(r"^[0-9]{1,5}$").matches(&value) && text::to_int(&value).is_some_and(|n| (1..=65535).contains(&n));
                problem(ok, "端口是 1–65535 之间的数字")
            }
            "controller" => {
                problem(CONTROLLER_RE.matches(&value), "写成 127.0.0.1:9090、http://地址:端口，Unix socket 写 unix:/路径")
            }
            "ios_device" | "ios_ssh" | "ios_path" | "ios_dir" | "ios_key" | "ios_program" | "ios_token_file" | "ios_browser"
            | "ios_hub_port" => super::login::ios::check_field(field, &value),
            "email" => email_problem(&table_load(t())?, &value),
            _ => alias_problem(&table_load(t())?, &value),
        }
    };
    out!("{}", if p.is_empty() { &value } else { &p });
    exit(if p.is_empty() { 0 } else { 1 })
}

/// 新增账号，打印账号表里的键：有别名是「别名(邮箱)」，没有就是邮箱。Team 的配置里有这个邮箱时，节点用配置里的
pub fn cmd_add(args: &[String]) -> R<()> {
    arity("cmd_add", args, 3, 3)?;
    let (c, table, _) = ctx()?;
    let (email, alias) = (text::strip(&args[0]).to_lowercase(), text::strip(&args[1]).to_string());
    let mut p = email_problem(&table, &email);
    if p.is_empty() && !alias.is_empty() {
        p = alias_problem(&table, &alias);
    }
    if !p.is_empty() {
        return die(p);
    }
    let want = policy_map(t(), None).get(&email).filter(|n| n.truthy()).map(|n| n.py_str());
    let node = want.clone().unwrap_or_else(|| args[2].clone());
    let nodes = c.at("nodes");
    if nodes.truthy() && !nodes.as_list().is_some_and(|l| l.has_str(&node)) {
        let why = if want.is_some() {
            format!("（{}要求这个账号走它：运行 cca router setup 重新选可选节点）", by_whom(t(), &email))
        } else {
            String::new()
        };
        return die(format!("节点「{node}」不在可选列表{why}"));
    }
    let key = if alias.is_empty() { email.clone() } else { format!("{alias}({email})") };
    table.set(key.as_str(), &node);
    save_json(&t().table, &V::Dict(table.clone()), Some(0o600), true)?;
    let st = t().state(&c, false);
    if let Some(V::List(skip)) = st.get("policy_skip") {
        // 删掉过的 Team 给的账号又加回来了：以后照常跟着 Team 的配置
        if skip.has_str(&email) {
            let rest: Vec<V> = skip.items().into_iter().filter(|e| e.as_str() != Some(email.as_str())).collect();
            if rest.is_empty() {
                st.pop("policy_skip");
            } else {
                st.set("policy_skip", rest);
            }
            cfg_save(&c)?;
        }
    }
    ctx()?;
    out!("{key}");
    Ok(())
}

/// 新增第三方 API 账号，打印账号表里的键（就是别名）。id 取别名（和别的账号目录撞了就加数字），改别名时它不变
pub fn cmd_add_api(args: &[String]) -> R<()> {
    arity("cmd_add_api", args, 2, 4)?;
    let (c, table, _) = ctx()?;
    let alias = text::strip(&args[0]).to_string();
    let e = dict! { "base_url" => text::strip(&args[1]).trim_end_matches('/') };
    let model = text::strip(arg(args, 2, ""));
    if !model.is_empty() {
        e.set("model", model);
    }
    e.set("node", arg(args, 3, ""));
    let mut p = if alias.is_empty() { "需要一个别名".to_string() } else { alias_problem(&table, &alias) };
    if p.is_empty() {
        p = api_problems(&c, &alias, &e, t()).join("；");
    }
    if !p.is_empty() {
        return die(p);
    }
    let taken: Vec<String> = table.keys().iter().map(|k| acct_id(k, t())).collect();
    let (mut id, mut n) = (alias.clone(), 2);
    while taken.contains(&ident(&id)) {
        id = format!("{alias}-{n}");
        n += 1;
    }
    e.set("id", id);
    table.set(alias.as_str(), e);
    save_json(&t().table, &V::Dict(table.clone()), Some(0o600), true)?;
    ctx()?;
    out!("{alias}");
    Ok(())
}

/// 改别名（cca rename，图形界面的“改别名…”也用它）：只换账号表里的键，值和顺序都不变。官方账号按邮箱认、
/// 第三方 API 账号按 id 认，账号目录、端口、“上次使用”、路由器的摘要都跟着走（acct_id 不变）。新别名写 - 去掉别名、只留邮箱。
/// 成功时打印新的键；不行时把原因打到 stdout、退出码 3（bash 把它报成 alias_invalid）。管理员锁定了别名的 Team 给的账号（alias_locks）
/// 不让改：原因打到 stdout、退出码 4（alias_locked）
pub fn cmd_rename(args: &[String]) -> R<()> {
    arity("cmd_rename", args, 2, 2)?;
    let (c, table, _) = ctx()?;
    let key = args[0].as_str();
    need(&table, key)?;
    let mut alias = text::strip(&args[1]).to_string();
    if alias == "-" {
        alias.clear();
    }
    let email = parse_key(key).1;
    let api = is_api(&table.at(key));
    let locks = alias_locks(t(), &table, &t().state(&c, false));
    if let Some(team) = locks.get(&email.to_lowercase()).filter(|_| !api && !email.is_empty()) {
        out!("{key} 的别名是 Team「{team}」给的，管理员锁定了别名：这台设备上改不了（要改请 Team 的管理员改）");
        return exit(4);
    }
    let bad = |msg: String| -> R<()> {
        out!("{msg}");
        exit(3)
    };
    if !api && email.is_empty() {
        // 只写了别名的官方账号：按别名认，换了别名就换了账号目录
        return bad(format!(
            "{} 的键里没有邮箱：改名会换掉它的账号目录（登录、浏览器资料都在里面）。先用 {} edit 补上邮箱，写成「别名(邮箱)」",
            key,
            t().cmd
        ));
    }
    let new = if alias.is_empty() {
        if api {
            return bad("第三方 API 账号必须有别名".to_string());
        }
        email
    } else {
        let others = Dict::from_pairs(table.items().into_iter().filter(|(k, _)| &**k != key));
        let p = alias_problem(&others, &alias);
        if !p.is_empty() {
            return bad(p);
        }
        if api {
            alias
        } else {
            format!("{alias}({email})")
        }
    };
    if new != key {
        let renamed =
            Dict::from_pairs(table.items().into_iter().map(|(k, v)| (if &*k == key { new.clone() } else { k.to_string() }, v)));
        save_json(&t().table, &V::Dict(renamed.clone()), Some(0o600), true)?;
        t().set_ids(&renamed); // 第三方 API 账号：新键 → id，对账时端口、“上次使用”按 id 跟着走
        ctx()?;
    }
    out!("{new}");
    Ok(())
}

/// cca reorder：按这个顺序排账号表（没写到的账号接在后面，先后不变）。图形界面调整账号顺序时用它。
/// 只改账号表里的先后；第一次调整之前先记下原来的顺序（base_order），端口池、摘要、颜色都不跟着变
pub fn cmd_reorder(args: &[String]) -> R<()> {
    let _lock = Lock::acquire()?;
    let (c, table, _) = ctx()?;
    let mut order: Vec<String> = Vec::new();
    for n in args {
        let k = account_named(&table, n)?;
        if !order.contains(&k) {
            order.push(k);
        }
    }
    for k in table.keys() {
        if !order.iter().any(|o| **o == *k) {
            order.push(k.to_string());
        }
    }
    if !order.iter().map(String::as_str).eq(table.keys().iter().map(|k| &**k)) {
        let base: Vec<String> = base_order(&c, &table, t()).iter().map(|k| acct_id(k, t())).collect();
        t().state(&c, false).set("order_base", crate::py::obj::str_list(base));
        cfg_save(&c)?;
        let sorted = Dict::from_pairs(order.iter().map(|k| (k.as_str(), table.at(k))));
        save_json(&t().table, &V::Dict(sorted), Some(0o600), true)?;
    }
    Ok(())
}

pub fn cmd_rm(args: &[String]) -> R<()> {
    arity("cmd_rm", args, 1, 1)?;
    let table = table_load(t())?;
    let key = args[0].as_str();
    need(&table, key)?;
    let e = if is_api(&table.at(key)) { String::new() } else { parse_key(key).1.to_lowercase() };
    if !e.is_empty() && policy_raw(t()).has(&e) {
        // Team 给的账号：记下来，不然下一条命令又照 Team 的配置把它加回来
        policy_skip_add(t(), std::slice::from_ref(&e))?;
        err!("• {} 在{}里：这台机器上不会再自动加回来（要加回来：{} add）", label_of(key), by_whom(t(), &e), t().cmd);
    }
    table.pop(key);
    save_json(&t().table, &V::Dict(table.clone()), Some(0o600), true)?;
    ctx()?;
    Ok(())
}

/// 账号表 t 里用这个节点的账号。选节点只看当前工具的：每个账号最好用不同的出口，是免得同一家服务商把几个账号
/// 关联起来，Claude 账号和 Codex 账号是两家的，共用一个出口不要紧
pub fn node_users(table: &Dict, n: &str) -> Vec<String> {
    table.items().iter().filter(|(_, v)| &*node_of(v) == n).map(|(k, _)| name_of(k)).collect()
}

/// `max(int(cols) if str(cols).isdigit() else 80, 40) - 6`：菜单一行最多多宽
fn menu_width(cols: &str) -> usize {
    let n = if text::isdigit(cols) { text::to_int(cols).unwrap_or(80) } else { 80 };
    (n.max(40) - 6) as usize
}

/// 菜单、`cca list` 里一个账号的那一行
struct MenuRow {
    key: Rc<str>,
    alias: String,
    /// 邮箱；第三方 API 账号是接口的域名
    email: String,
    state: String,
    node: String,
    /// 最近一次的用量（usage_cell），没有是空的
    used: String,
    /// 上次模型检测的结论，没有是空的
    checked: Glance,
}

/// 有检测结论的行，用量那一格最多补到多宽（各行的结论上下对齐）：再长的用量（「5h 已重置 · 周 41%（3 小时前）」）不截，结论跟在后面
const USED_PAD: usize = 32;

/// 菜单里每个账号一行：别名、邮箱（第三方 API 账号写接口的域名）、状态、出口节点，官方账号再附上最近一次的
/// 用量（只读缓存，不联网）；按显示宽度对齐（没有别名的账号别名列留空）。用量后面是上次模型检测的结论（`Glance`：
/// 「Fable 正常 92% · Opus 疑似降智 22%」，只读账号目录里存的那一份）：登录着的官方账号、第三方 API 账号才有，一行放得下才放（窄的终端里
/// 不挤掉原有的内容），放不下全部时只说不正常的那几个；不正常的总要说（再放不下就和别的行一样截断）。一个账号都没有结论时和以前一样
pub fn cmd_rows(args: &[String]) -> R<()> {
    arity("cmd_rows", args, 0, 1)?;
    let (c, table, _) = ctx()?;
    if table.is_empty() {
        return Ok(());
    }
    let width = menu_width(arg(args, 0, "80"));
    let now = crate::py::time::time();
    let threshold = threshold_in(&c, t().name);
    let risk_off = super::risk::settings::RiskSettings::current_with_cfg(&c).env_off;
    let risk_glances: HashMap<String, String> = if risk_off {
        HashMap::new()
    } else {
        super::risk::model::watched_report(t(), &c, now)
            .accounts
            .into_iter()
            .map(|ev| {
                let g = super::risk::model::overview_glance_for(&ev);
                (ev.key, g)
            })
            .filter(|(_, g)| !g.is_empty())
            .collect()
    };
    // 触发过 SafeGuard、正建议停一停的（risk/safeguard.rs；只有 Claude 的账号，第三方 API 账号也算）
    let guards = (t().kind == Kind::Claude && !risk_off).then(|| super::risk::safeguard::Guards::load(now));
    let slow_down = |k: &str, v: &V| guards.as_ref().and_then(|g| g.glance(t(), k, v));
    let synced = super::usage::sync::Synced::load();
    let mut rows: Vec<MenuRow> = Vec::new();
    for (k, v) in table.items() {
        let (alias, email) = parse_key(&k);
        if is_api(&v) {
            let node = node_of(&v);
            let node = if node.is_empty() { "直连".to_string() } else { node.to_string() };
            let email = api_host(&v.as_dict().expect("is_api 说它是字典"));
            let mut checked = glance(t(), &k, threshold);
            if let Some(said) = slow_down(&k, &v) {
                checked.add(&said);
            }
            rows.push(MenuRow { key: k, alias, email, state: "API".into(), node, used: String::new(), checked });
        } else {
            let st = super::gui::short_state(&k)?;
            let on = st == "已登录";
            // 没登录的：Team 里别的设备查到、同步来的
            let used = super::usage::usage_cell(&k, on, &synced, now)?;
            // 没登录、登错了号的只说登录的事：以前的结论不是现在这个登录的
            let mut checked = if on { glance(t(), &k, threshold) } else { Glance::default() };
            if on {
                for said in risk_glances.get(k.as_ref()).cloned().into_iter().chain(slow_down(&k, &v)) {
                    checked.add(&said);
                }
            }
            rows.push(MenuRow { key: k, alias, email, state: st.to_string(), node: node_of(&v).to_string(), used, checked });
        }
    }
    let last = t().state(&c, false).get("last");
    for line in menu_lines(&rows, last.as_ref().and_then(|l| l.as_str()), width) {
        out!("{line}");
    }
    super::presence::records_kick(false); // 额度、模型检测的结果、账号风控的记录和别的设备对一遍（后台）：下次看到的是新的
    Ok(())
}

/// `cmd_rows` 排好的各行：last 是上次使用的账号的键（那一行最后注明），width 是一行最多多宽（超了截断）
fn menu_lines(rows: &[MenuRow], last: Option<&str>, width: usize) -> Vec<String> {
    let widest = |col: fn(&MenuRow) -> &String| rows.iter().map(|r| uni::width(col(r))).max().unwrap_or(0);
    let (aw, ew, nw) = (widest(|r| &r.alias).min(16), widest(|r| &r.email).min(32), widest(|r| &r.node));
    let uw = widest(|r| &r.used).min(USED_PAD);
    let mut out = Vec::new();
    for r in rows {
        let mut cells = Vec::new();
        if aw != 0 {
            cells.push(text::fit(&r.alias, aw, true));
        }
        if ew != 0 {
            cells.push(text::fit(&r.email, ew, true));
        }
        cells.push(text::fit(&r.state, 8, true));
        cells.push(text::fit(&r.node, nw, true));
        let tail = if last == Some(&*r.key) { "   · 上次使用" } else { "" };
        // 带着结论的一行：用量那一格补齐（没有用量的空着，一行都没有用量时不留这一格），结论，最后是「上次使用」
        let with = |said: &str| -> String {
            let mut cells = cells.clone();
            if uw != 0 {
                cells.push(format!("{}{}", r.used, " ".repeat(uw.saturating_sub(uni::width(&r.used)))));
            }
            cells.push(said.to_string());
            cells.join("   ") + tail
        };
        let said = [&r.checked.all, &r.checked.odd].into_iter().filter(|s| !s.is_empty());
        let fits = said.map(|s| with(s)).find(|line| uni::width(line) <= width);
        let line = match fits {
            Some(line) => line,
            None if !r.checked.odd.is_empty() => with(&r.checked.odd),
            None => {
                if !r.used.is_empty() {
                    cells.push(r.used.clone());
                }
                text::rstrip(&cells.join("   ")).to_string() + tail
            }
        };
        out.push(text::fit(&line, width, false));
    }
    out
}

/// `py set-last 账号 [--color]`：记下这次启动的账号（菜单里默认选它）。顺便打印启动横幅里的两行，启动时本来就要起这个辅助程序，不为它们再起一个：
/// 第一行是套餐那一句，Claude Code 记的套餐过时了才有（login_plan_note）；第二行是它的 Team 是哪一档（牌子和名字，激活了浏览器服务才有）。没有的是空行。多账号协作的队员（MCP 服务起的，带着 CCA_SWARM_WORKER）不记：账号是领队点的，
/// 不是用户这次挑的（2026-12-09 真账号试用时队员换掉了 Codex 上次用的账号）；定时任务自动挑的（CCA_SCHEDULED）、并行评审的那个进程（CCA_REVIEWER）、在 iPhone 上接着做登录的（CCA_IOS_HELPER）也不记
pub fn cmd_set_last(args: &[String]) -> R<()> {
    arity("cmd_set_last", args, 1, 2)?;
    let key = &args[0];
    let worker = crate::py::proc::getenv("CCA_SWARM_WORKER").is_some_and(|w| !w.is_empty());
    if !worker && super::remote::scheduled_run().is_none() && !super::review::is_reviewer() && !super::login::ios_agent::is_helper()
    {
        let c = cfg_load()?;
        t().state(&c, true).set("last", key.as_str());
        cfg_save(&c)?;
    }
    let old = t().outdated_login_plan(key)?;
    let note = if old.is_empty() { String::new() } else { super::usage::login_plan_note(key, &old, &t().plan(key, &V::None)?) };
    let paint = Paint::of(arg(args, 1, "") == "--color");
    let mark = super::team::commercial::account_mark(t(), &parse_key(key).1);
    out!("{note}");
    out!("{}", mark.map_or(String::new(), |m| format!("{} {}", plate(&m.id, m.late, paint), m.name)));
    Ok(())
}

/// 选节点菜单：每个可选节点一行，注明已被当前工具的哪些账号使用、路由器上是否存在
pub fn cmd_node_rows(args: &[String]) -> R<()> {
    arity("cmd_node_rows", args, 0, 2)?;
    let (c, table, _) = ctx()?;
    let onrouter = arg(args, 0, "");
    let have: Option<Vec<&str>> = if onrouter.is_empty() { None } else { Some(onrouter.split('\n').collect()) };
    let width = menu_width(arg(args, 1, "80"));
    let nodes: Vec<String> = c.at("nodes").as_list().map(|l| l.items().iter().map(|n| n.py_str()).collect()).unwrap_or_default();
    let nw = nodes.iter().map(|n| uni::width(n)).chain([8]).max().unwrap_or(8);
    for n in &nodes {
        let mut notes = Vec::new();
        let users = node_users(&table, n);
        if !users.is_empty() {
            notes.push(format!("已被 {} 使用", users.join("、")));
        }
        if have.as_ref().is_some_and(|h| !h.contains(&n.as_str())) {
            notes.push("路由器上没有这个节点".to_string());
        }
        let line = text::fit(&format!("{}   {}", text::fit(n, nw, true), notes.join("；")), width, false);
        out!("{}", text::rstrip(&line));
    }
    Ok(())
}

/// 默认选中第一个还没被当前工具的账号用的节点（别的工具的账号不算，见 node_users）
pub fn cmd_node_default(args: &[String]) -> R<()> {
    arity("cmd_node_default", args, 0, 0)?;
    let (c, table, _) = ctx()?;
    let used: Vec<Rc<str>> = table.values().iter().map(node_of).collect();
    let nodes = c.at("nodes").as_list().map(|l| l.items()).unwrap_or_default();
    let first = nodes.iter().position(|n| !used.iter().any(|u| n.as_str() == Some(&**u))).unwrap_or(0);
    out!("{first}");
    Ok(())
}

pub fn cmd_nodes_allowed(args: &[String]) -> R<()> {
    arity("cmd_nodes_allowed", args, 0, 0)?;
    let (c, table, _) = ctx()?;
    for n in c.at("nodes").as_list().map(|l| l.items()).unwrap_or_default() {
        let n = n.py_str();
        out!("{}\t{}", n, node_users(&table, &n).join("、"));
    }
    Ok(())
}

/// 路由器上的这些节点里，预先选好的编号（从 1 起，空格隔开）：现在的可选节点，加上 Team 的配置里这台机器的账号要用的
/// （加入了 Team 再配置路由器时不用自己找；这台机器删掉过的账号不算）
pub fn cmd_nodes_preselect(args: &[String]) -> R<()> {
    let c = ctx()?.0;
    let mut want: Vec<String> = c.at("nodes").as_list().map(|l| l.items().iter().map(|n| n.py_str()).collect()).unwrap_or_default();
    for tool in tools() {
        let skip: Vec<Rc<str>> = match tool.state(&c, false).get("policy_skip") {
            Some(V::List(l)) => l.strs(),
            _ => Vec::new(),
        };
        for (e, n) in policy_map(tool, Some(&c)).items() {
            if !skip.contains(&e) {
                want.push(n.py_str());
            }
        }
    }
    let picked: Vec<String> = args.iter().enumerate().filter(|(_, n)| want.contains(n)).map(|(i, _)| (i + 1).to_string()).collect();
    out!("{}", picked.join(" "));
    Ok(())
}

/// 这次选的节点里少了哪些还有账号在用的（各工具的都看）：「节点（账号、账号）」
pub fn cmd_nodes_lost(args: &[String]) -> R<()> {
    let c = ctx()?.0;
    let mut who: Vec<(Rc<str>, Vec<String>)> = Vec::new();
    for (tool, k, v, _) in pool(&c) {
        let node = node_of(&v);
        match who.iter_mut().find(|(n, _)| *n == node) {
            Some((_, names)) => names.push(shown(tool, &k)),
            None => who.push((node, vec![shown(tool, &k)])),
        }
    }
    let mut lost = Vec::new();
    for n in c.at("nodes").as_list().map(|l| l.items()).unwrap_or_default() {
        let n = n.py_str();
        if let Some((_, names)) = who.iter().find(|(x, _)| **x == *n) {
            if !args.contains(&n) {
                lost.push(format!("{}（{}）", n, names.join("、")));
            }
        }
    }
    out!("{}", lost.join("；"));
    Ok(())
}

pub fn cmd_set_nodes(args: &[String]) -> R<()> {
    let mut nodes: Vec<&str> = Vec::new(); // dict.fromkeys(nodes)：去重，保持先后
    for n in args {
        if !n.is_empty() && !nodes.contains(&n.as_str()) {
            nodes.push(n);
        }
    }
    if nodes.is_empty() {
        return die("至少选一个节点");
    }
    let c = cfg_load()?;
    c.set("nodes", crate::py::obj::str_list(nodes));
    cfg_save(&c)
}

/// 这个值在的时候 stderr 接到 /dev/null（`os.dup2(null, 2)`）：里面说的话（包括 die 的那一句、panic 的那一句）都不出声；
/// 没了的时候接回去
struct QuietStderr {
    saved: i32,
    null: i32,
}

impl QuietStderr {
    fn new() -> R<QuietStderr> {
        io::flush_err();
        // SAFETY: 都是对这个进程自己的描述符做 dup / open / dup2，路径是以 0 结尾的常量
        unsafe {
            let saved = libc::dup(2);
            let null = libc::open(c"/dev/null".as_ptr(), libc::O_WRONLY | libc::O_CLOEXEC);
            if saved < 0 || null < 0 || libc::dup2(null, 2) < 0 {
                return Err(std::io::Error::last_os_error().into());
            }
            Ok(QuietStderr { saved, null })
        }
    }
}

impl Drop for QuietStderr {
    fn drop(&mut self) {
        io::flush_err();
        // SAFETY: saved、null 是 new 里开的，还开着
        unsafe {
            libc::dup2(self.saved, 2);
            libc::close(self.saved);
            libc::close(self.null);
        }
    }
}

/// sync_if_changed 开头要的一次给（几乎每条命令都走这里，原来要起四次 python：validate、secrets-forget、digest、
/// get synced）。账号表有错就返回 1，错误写 stderr；quiet 时校验这一步的 stderr 全不要（和 py validate 2>/dev/null 一样）。
/// 没错就清掉已经不在账号表里的 key（secrets-forget），再打印「账号表 + 路由器端代码（stdin）的摘要<TAB>上次同步的摘要<TAB>1 | 0」，最后
/// 一栏是路由器上的代理中转要不要先问一句（几个 Team 都要经中转连的节点，还没选过优先用谁的：bash 的 relay_ask）
pub fn cmd_sync_state(args: &[String]) -> R<()> {
    arity("cmd_sync_state", args, 0, 1)?;
    let quiet = !arg(args, 0, "").is_empty();
    let checked = {
        let _silence = if quiet { Some(QuietStderr::new()?) } else { None };
        ctx().map(|(_, _, errs)| {
            for e in &errs {
                err!("! {e}");
            }
            errs
        })
    };
    let errs = match checked {
        Ok(errs) => errs,
        // quiet：die 的那一句已经写进了 /dev/null；出了意外也只返回 1（同样不说），交给不带 quiet 的那次说清楚
        Err(e) if quiet && !matches!(e, Fail::Exit(_)) => return exit(1),
        Err(e) => return Err(e),
    };
    if !errs.is_empty() {
        return exit(1);
    }
    super::secrets::cmd_secrets_forget(&[])?;
    let c = ctx()?.0;
    let synced = c.get("synced").filter(|s| s.truthy()).map_or(String::new(), |s| s.py_str());
    let ask = super::relay::relay_open(&c, crate::core::relay::Place::Router);
    out!("{}\t{}\t{}", crate::core::sync::sync_digest(&c, &io::read_stdin_text()), synced, ask as u8);
    Ok(())
}

// --- 提问会话里的账号表表单（cca [codex] edit，PROTOCOL 4.6）：节点、接口地址、模型、环境变量。App 不碰账号表，也看不到 key ---

/// 账号表的键和先后的摘要：表单按编号对应账号，表在中途变了（Team 的配置更新、别处改了别名）就重新出表单
pub fn edit_sum(table: &Dict) -> String {
    let keys = V::List(List::from_vec(table.keys().into_iter().map(V::Str).collect()));
    text::head(&sha1_hex(json::dumps(&keys, json::LINE)), 12).to_string()
}

/// 环境变量在表单里的写法：A=1 B='带空格的值'
pub fn env_text(env: Option<&V>) -> String {
    match env {
        Some(V::Dict(d)) => d.items().iter().map(|(k, v)| format!("{}={}", k, sh_quote(&v.py_str()))).collect::<Vec<_>>().join(" "),
        _ => String::new(),
    }
}

/// 表单里的环境变量 → (字典, 问题)
pub fn env_parse(s: &str) -> (Dict, String) {
    let Ok(words) = text::sh_split(s) else {
        return (Dict::new(), "引号没有配对".to_string());
    };
    let out = Dict::new();
    for w in &words {
        let (k, sep, v) = text::partition(w, "=");
        if sep.is_empty() {
            return (Dict::new(), format!("写成 名字=值，多个用空格隔开（「{}」里没有 =）", text::head(k, 40)));
        }
        out.set(k, v);
    }
    (out, String::new())
}

/// 表单改不了的问题（键写错了、有不认识的字段、key 或 id 不对）：把表单能改的项换成合格的值，再校验一遍
fn edit_unfixable(c: &Dict, table: &Dict, pm: &Dict) -> Vec<String> {
    let probe = Dict::new();
    for (k, v) in table.items() {
        match v.as_dict().filter(|_| is_api(&v)) {
            Some(d) => {
                let p = Dict::from_pairs(d.items().into_iter().filter(|(f, _)| !matches!(&**f, "model" | "node" | "env")));
                p.set("base_url", "https://api.example.com");
                probe.set(k, p);
            }
            None => probe.set(k, "x"),
        }
    }
    let c = c.copy();
    c.set("nodes", crate::list!["x"]);
    table_problems(&c, &probe, t(), pm)
}

/// stdin 里「字段<TAB>值」的各行（没有 TAB 的行不算；同一个字段后写的算数）
fn read_fields() -> Vec<(String, String)> {
    let input = io::read_stdin_text();
    input
        .split('\n')
        .map(|line| text::partition(line, "\t"))
        .filter(|(_, sep, _)| !sep.is_empty())
        .map(|(k, _, v)| (k.to_string(), v.to_string()))
        .collect()
}

/// 表单的一个字段（给 prompt-emit 的 k=v 各行；空着的不写，field 和 value 总是写）
#[derive(Default)]
struct Field<'a> {
    id: &'a str,
    kind: &'a str,
    label: &'a str,
    value: &'a str,
    section: &'a str,
    hint: &'a str,
    optional: bool,
    style: &'a str,
    error: String,
}

/// 表单的一页：打印 edit_sum，后面是这一页的描述（k=v，一行一条，给 prompt-emit）。stdin：上次填的（字段<TAB>值）和问题（!字段<TAB>原因，
/// 字段空着是整页的）。退出码 3：表单改不了（stdout 是原因，去终端）；4：还没有账号；5：还没有可选节点（stdout 是原因）
pub fn cmd_edit_form(args: &[String]) -> R<()> {
    arity("cmd_edit_form", args, 0, 0)?;
    let tool = t();
    if !path::exists(&tool.table) || !load_quiet(&tool.table).is_some_and(|j| j.is_dict()) {
        if path::exists(&tool.table) {
            out!("{} 不是正确的 JSON", tool.table);
            return exit(3);
        }
        out!("还没有账号");
        return exit(4);
    }
    let (c, table, _) = ctx()?;
    let (mut prev, mut ferr): (HashMap<String, String>, HashMap<String, String>) = Default::default();
    for (k, v) in read_fields() {
        let which = if k.starts_with('!') { &mut ferr } else { &mut prev };
        which.insert(k.trim_start_matches('!').to_string(), v);
    }
    if table.is_empty() {
        out!("还没有账号");
        return exit(4);
    }
    let pm = policy_map(tool, Some(&c));
    let bad = edit_unfixable(&c, &table, &pm);
    if !bad.is_empty() {
        out!("{}", text::head(&bad.join("；"), 500));
        return exit(3);
    }
    let nodes = c.at("nodes").as_list().map(|l| l.items()).unwrap_or_default();
    let in_nodes = |s: &str| nodes.iter().any(|n| n.as_str() == Some(s));
    if nodes.is_empty() && table.values().iter().any(|v| !is_api(v)) {
        out!("还没有可选节点：先配置路由器");
        return exit(5);
    }
    let mut used: Vec<(Rc<str>, Vec<Rc<str>>)> = Vec::new(); // 节点 → 用它的账号
    for (k, v) in table.items() {
        let n = node_of(&v);
        if n.is_empty() {
            continue;
        }
        match used.iter_mut().find(|(x, _)| *x == n) {
            Some((_, keys)) => keys.push(k),
            None => used.push((n, vec![k])),
        }
    }
    let apis = table.values().iter().any(is_api);
    let message = ferr.get("").filter(|m| !m.is_empty()).map_or("改完点“保存”，cca 会检查，需要的话同步到路由器。", |m| m.as_str());
    let mut out: Vec<String> = vec![edit_sum(&table), "q=edit.form".into(), "submit=保存".into(), format!("message={message}")];
    let put = |out: &mut Vec<String>, f: Field| {
        let error = if f.error.is_empty() { ferr.get(f.id).cloned().unwrap_or_default() } else { f.error };
        let rows = [
            ("field", f.id),
            ("kind", f.kind),
            ("label", f.label),
            ("value", f.value),
            ("section", f.section),
            ("hint", f.hint),
            ("style", f.style),
            ("error", &error),
        ];
        out.extend(rows.iter().filter(|(k, v)| !v.is_empty() || matches!(*k, "field" | "value")).map(|(k, v)| format!("{k}={v}")));
        if f.optional {
            out.push("optional=1".into());
        }
    };
    let node_opts = |out: &mut Vec<String>, k: &str| {
        for n in &nodes {
            let users = used.iter().find(|(x, _)| n.as_str() == Some(&**x)).map(|(_, keys)| keys.as_slice()).unwrap_or_default();
            let who: Vec<String> = users.iter().filter(|x| &***x != k).map(|x| name_of(x)).collect();
            let note = if who.is_empty() { String::new() } else { format!("已被 {} 使用", who.join("、")) };
            out.push(format!("opt={0}\t{0}\t{1}", n.py_str(), note));
        }
    };
    let has_env = tool.api_fields.contains(&"env");
    for (i, (k, v)) in table.items().into_iter().enumerate() {
        let nid = format!("n{i}");
        let Some(d) = v.as_dict().filter(|_| is_api(&v)) else {
            let section = if apis { "官方账号" } else { "" };
            let email = parse_key(&k).1;
            let want = if email.is_empty() { None } else { pm.get(&email.to_lowercase()).filter(|w| w.truthy()) };
            let label = label_of(&k);
            if let Some(want) = want {
                let want = want.py_str();
                let error = if in_nodes(&want) {
                    String::new()
                } else {
                    format!("{}要求它走「{want}」，这个节点不在可选列表：先在“配置路由器”里选上它", by_whom(tool, &email))
                };
                let (hint, style) = ("Team 的配置固定了这个账号的节点", "menu");
                put(
                    &mut out,
                    Field {
                        id: &nid,
                        kind: "choice",
                        label: &label,
                        value: &want,
                        section,
                        hint,
                        style,
                        error,
                        ..Default::default()
                    },
                );
                out.push(format!("opt={want}\t{want}\t"));
                continue;
            }
            let cur = prev.get(&nid).cloned().unwrap_or_else(|| v.as_str().unwrap_or("").to_string());
            let ok = in_nodes(&cur);
            let error = if ok { String::new() } else { format!("节点「{cur}」不在可选列表，换一个") };
            put(
                &mut out,
                Field {
                    id: &nid,
                    kind: "choice",
                    label: &label,
                    value: if ok { &cur } else { "" },
                    section,
                    style: "menu",
                    error,
                    ..Default::default()
                },
            );
            node_opts(&mut out, &k);
            continue;
        };
        let section = &format!("第三方 API：{}", name_of(&k));
        let fid = format!("u{i}");
        let url = prev.get(&fid).cloned().unwrap_or_else(|| api_url(&d));
        put(
            &mut out,
            Field {
                id: &fid,
                kind: "text",
                label: "接口地址",
                value: &url,
                section,
                hint: "换了服务商（域名变了）要重新输入 key",
                ..Default::default()
            },
        );
        let fid = format!("m{i}");
        let model =
            prev.get(&fid).cloned().unwrap_or_else(|| d.get("model").filter(|m| m.truthy()).map_or(String::new(), |m| m.py_str()));
        let hint = if has_env {
            "填了会同时用作 opus / sonnet / haiku"
        } else {
            "服务商不认 codex 默认的模型名时请填上"
        };
        put(
            &mut out,
            Field {
                id: &fid,
                kind: "text",
                label: "模型（可选）",
                value: &model,
                section,
                hint,
                optional: true,
                ..Default::default()
            },
        );
        if !nodes.is_empty() {
            let cur = prev.get(&nid).cloned().unwrap_or_else(|| node_of(&v).to_string());
            let ok = in_nodes(&cur);
            let error =
                if cur.is_empty() || ok { String::new() } else { format!("节点「{cur}」不在可选列表，换一个") };
            put(
                &mut out,
                Field {
                    id: &nid,
                    kind: "choice",
                    label: "出口",
                    value: if ok { &cur } else { "" },
                    section,
                    optional: true,
                    style: "menu",
                    error,
                    ..Default::default()
                },
            );
            node_opts(&mut out, &k);
            out.push("skip=直连（不经代理）".into());
        }
        if has_env {
            let fid = format!("e{i}");
            let env = prev.get(&fid).cloned().unwrap_or_else(|| env_text(d.get("env").as_ref()));
            let hint = "写成 名字=值，多个用空格隔开；密钥不要写在这里";
            put(
                &mut out,
                Field {
                    id: &fid,
                    kind: "text",
                    label: "环境变量（可选）",
                    value: &env,
                    section,
                    hint,
                    optional: true,
                    ..Default::default()
                },
            );
        }
    }
    out!("{}", out.iter().map(|x| x.replace('\n', " ")).collect::<Vec<_>>().join("\n"));
    Ok(())
}

/// 表单的答案（stdin：字段<TAB>值）：合格就写进账号表，打印 changed / same；不合格退出 3，stdout 一行一个问题（!字段<TAB>原因）
pub fn cmd_edit_apply(args: &[String]) -> R<()> {
    arity("cmd_edit_apply", args, 1, 1)?;
    let tool = t();
    let (c, table, _) = ctx()?;
    if edit_sum(&table) != args[0] {
        out!("!\t账号表刚刚变了（Team 的配置更新了，或者在别处改过）：下面是最新的内容，再确认一次");
        return exit(3);
    }
    let ans: HashMap<String, String> = read_fields().into_iter().collect();
    let answer = |id: &str| ans.get(id).map_or("", |s| s.as_str());
    let pm = policy_map(tool, Some(&c));
    let nodes = c.at("nodes").as_list().map(|l| l.items()).unwrap_or_default();
    let in_nodes = |s: &str| nodes.iter().any(|n| n.as_str() == Some(s));
    let has_env = tool.api_fields.contains(&"env");
    let new = Dict::new();
    let mut bad: Vec<(String, String)> = Vec::new();
    for (i, (k, v)) in table.items().into_iter().enumerate() {
        let nid = format!("n{i}");
        let n = ans.get(&nid);
        let Some(d) = v.as_dict().filter(|_| is_api(&v)) else {
            let email = parse_key(&k).1;
            match n {
                // Team 的配置固定的不看答案
                Some(n) if email.is_empty() || !pm.has(&email.to_lowercase()) => {
                    if in_nodes(n) {
                        new.set(k, n.as_str());
                    } else {
                        bad.push((nid, "这个节点不在可选列表".into()));
                        new.set(k, v);
                    }
                }
                _ => new.set(k, v),
            }
            continue;
        };
        let w = d.copy();
        let uid = format!("u{i}");
        let url = text::strip(answer(&uid)).trim_end_matches('/');
        let p = url_problem(url, tool);
        if !p.is_empty() {
            bad.push((uid, p));
        } else {
            let moved = w.copy();
            moved.set("base_url", url);
            if api_host(&moved) != api_host(&d) {
                w.pop("key"); // 换了服务商：账号表里写的是旧服务商的 key，不能发给新的（和钥匙串按域名存一样），保存后问新的
            }
            w.set("base_url", url);
        }
        let mid = format!("m{i}");
        let m = text::strip(answer(&mid));
        if m.is_empty() {
            w.pop("model");
        } else if model_ok(&V::from(m)) {
            w.set("model", m);
        } else {
            bad.push((mid, MODEL_MSG.into()));
        }
        if let Some(n) = n {
            let n = text::strip(n);
            if !n.is_empty() && !in_nodes(n) {
                bad.push((nid, "这个节点不在可选列表".into()));
            } else if !n.is_empty() || w.truthy("node") {
                w.set("node", n);
            }
        }
        let eid = format!("e{i}");
        if let Some(raw) = ans.get(&eid).filter(|_| has_env) {
            let (env, mut p) = env_parse(raw);
            if p.is_empty() {
                p = api_problems(&c, &k, &dict! { "base_url" => "https://api.example.com", "env" => &env }, tool).join("；");
            }
            if !p.is_empty() {
                bad.push((eid, p));
            } else if env_text(Some(&V::Dict(env.clone()))) != env_text(d.get("env").as_ref()) {
                if env.is_empty() {
                    w.pop("env");
                } else {
                    w.set("env", env);
                }
            }
        }
        new.set(k, w);
    }
    if !bad.is_empty() {
        for (f, why) in &bad {
            out!("!{f}\t{why}");
        }
        return exit(3);
    }
    if V::Dict(new.clone()).py_eq(&V::Dict(table)) {
        out!("same");
        return Ok(());
    }
    save_json(&tool.table, &V::Dict(new), Some(0o600), true)?;
    ctx()?; // 重新对账（直连改走节点时分配端口）
    out!("changed");
    Ok(())
}

/// 账号能不能自己换出口（cca [codex|agy] node use）：Team 的配置固定了节点的官方账号不能
pub fn node_free(key: &str, v: &V, pm: &Dict) -> bool {
    let email = parse_key(key).1;
    is_api(v) || email.is_empty() || !pm.has(&email.to_lowercase())
}

/// cca [codex|agy] node use 账号 的一头一尾：只给账号（key 是 bash 经 resolve 找好的）时只查能不能换（Team 的配置固定了节点的
/// 退出码 3，stdout 是原因）；再给节点时把这个账号改走它（第三方 API 账号改 node），打印 changed / same。节点要在可选节点里
pub fn cmd_node_assign(args: &[String]) -> R<()> {
    arity("cmd_node_assign", args, 1, 2)?;
    let tool = t();
    let (c, table, _) = ctx()?;
    let key = args[0].as_str();
    let Some(v) = table.get(key) else {
        return die(format!("没找到账号：{key}"));
    };
    if !node_free(key, &v, &policy_map(tool, Some(&c))) {
        out!("{}固定了 {} 的出口节点，不能换成自定义代理", by_whom(tool, &parse_key(key).1), name_of(key));
        return exit(3);
    }
    let Some(node) = args.get(1) else {
        return Ok(());
    };
    if !c.at("nodes").as_list().is_some_and(|l| l.items().iter().any(|n| n.as_str() == Some(node))) {
        return die(format!("节点「{node}」不在可选列表"));
    }
    let new = Dict::new();
    for (k, w) in table.items() {
        if &*k != key {
            new.set(k, w);
        } else if let Some(d) = w.as_dict().filter(|_| is_api(&w)) {
            let d = d.copy();
            d.set("node", node.as_str());
            new.set(k, d);
        } else {
            new.set(k, node.as_str());
        }
    }
    if V::Dict(new.clone()).py_eq(&V::Dict(table)) {
        out!("same");
        return Ok(());
    }
    save_json(&tool.table, &V::Dict(new), Some(0o600), true)?;
    ctx()?; // 重新对账（直连改走节点时分配端口）
    out!("changed");
    Ok(())
}

/// NO_PROXY 写法 → Chromium --proxy-bypass-list 写法（和 Claude App 自己的转换一致）
pub fn bypass_list(no_proxy: &str) -> String {
    let mut out = Vec::new();
    for e in no_proxy.split(',').map(text::strip) {
        if !e.is_empty() {
            out.push(if e.contains(':') {
                format!("[{e}]")
            } else if e.starts_with('.') {
                format!("*{e}")
            } else {
                e.to_string()
            });
        }
    }
    out.join(";")
}

impl Tool {
    /// `T.flags()`：cca 运行这个工具时都要加的参数
    pub fn flags(&self) -> Vec<String> {
        match self.kind {
            Kind::Codex => probe_flags(&codex_probe(&env_or_empty("CCA_BIN"))),
            Kind::Claude | Kind::Agy => Vec::new(),
        }
    }

    /// `T.run_args(key, v)`：启动账号时加在用户参数前面的
    pub fn run_args(&self, key: &str, v: &V) -> Vec<String> {
        match self.kind {
            // 这个账号自己的目录加成工作目录（cca_dir_args）；再加 --settings：hooks（claude_hooks：记下会话是哪个账号的，
            // 远程会话开着时还有「做完了 / 在等你」），官方账号的还有 cca 的状态栏（meter/claude.rs 的 status_line：本次金额、
            // 5 小时 / 每周的额度），第三方 API 账号的还有地址、模型和 apiKeyHelper；这次用普通屏幕时（remote/manage.rs 的
            // inline_screen）再加 tui：default 是不进全屏的那一种（盖过共享 settings.json 里的 "tui": "fullscreen"，实测 2.1.337）
            // 并行评审的那个 Claude Code（review.rs 的 is_reviewer）：这些都不加，它的限制、第三方 API 账号的地址和 key 在 launch_args 里
            Kind::Claude if super::review::is_reviewer() => Vec::new(),
            Kind::Claude => {
                let mut out = cca_dir_args(key);
                let s = match v.as_dict() {
                    Some(d) => api_settings_dict(key, &d),
                    None => {
                        let s = Dict::new();
                        if let Some(h) = claude_hooks(key) {
                            s.set("hooks", h);
                        }
                        if let Some(line) = super::meter::claude::status_line(key) {
                            s.set("statusLine", line);
                        }
                        s
                    }
                };
                if super::remote::inline_screen() {
                    s.set("tui", "default");
                }
                // 没有人看着的会话（定时任务的、协作的队员），宿主照终端标题前面的记号认它在不在干活（host/ear.rs）：用户自己的设置里把标题关了
                // 的，这一次打开。定时任务的，它自己的定时（`/loop`、CronCreate）关掉：几点做什么只由 cca 的任务定，没人看着时不让它一直开着、
                // 自己排活。都实测过 2.1.358
                let scheduled = super::remote::scheduled_run().is_some();
                if scheduled || super::swarm::inject::is_worker() {
                    let env = s.dict("env").unwrap_or_default();
                    env.set("CLAUDE_CODE_DISABLE_TERMINAL_TITLE", "");
                    if scheduled {
                        env.set("CLAUDE_CODE_DISABLE_CRON", "1");
                    }
                    s.set("env", env);
                }
                if !s.is_empty() {
                    out.push("--settings".to_string());
                    out.push(json::dumps(&V::Dict(s), json::LINE));
                }
                out
            }
            // --no-daemon：不挂到常驻的后台进程上（它的代理定死在它启动那一刻）；第三方 API 账号再加模型服务的 -c
            Kind::Codex => {
                let x = codex_probe(&env_or_empty("CCA_BIN"));
                let mut out = if x.at("no_daemon").truthy() { vec!["--no-daemon".to_string()] } else { Vec::new() };
                out.extend(probe_flags(&x));
                if let Some(d) = v.as_dict() {
                    out.extend(codex_api_args(key, &d));
                }
                out
            }
            // 数据目录换成账号目录：--gemini_dir 要写在子命令前面，所以放在用户参数前面
            Kind::Agy => vec![format!("--gemini_dir={}", cdir(key))],
        }
    }
}

/// `codex_probe(…)['flags']` 里的每一项（照 `str()`）
fn probe_flags(x: &Dict) -> Vec<String> {
    match x.at("flags") {
        V::List(l) => l.items().iter().map(|f| f.py_str()).collect(),
        other => panic!("TypeError: codex 探测结果里的 flags 不是列表（{}）", other.py_repr()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;

    /// 菜单、`cca list` 的一行：用量后面是上次模型检测的结论，放得下才放；一个账号都没有结论时和以前一个字节都不差
    #[test]
    fn menu_rows_carry_the_last_model_check() {
        let row = |alias: &str, email: &str, state: &str, used: &str, all: &str, odd: &str| MenuRow {
            key: Rc::from(format!("{alias}({email})")),
            alias: alias.into(),
            email: email.into(),
            state: state.into(),
            node: "US-A".into(),
            used: used.into(),
            checked: Glance { all: all.into(), odd: odd.into() },
        };
        let plain = [
            row("工作", "alice@example.com", "已登录", "5h 13% · 周 41%", "", ""),
            row("", "bob@example.com", "未登录", "", "", ""),
        ];
        // 没有结论：原来的样子（没有用量的行尾不留空格，「上次使用」跟在最后）
        assert_eq!(
            menu_lines(&plain, Some("(bob@example.com)"), 154),
            [
                "工作   alice@example.com   已登录     US-A   5h 13% · 周 41%",
                "       bob@example.com     未登录     US-A   · 上次使用"
            ]
        );
        let rows = [
            row(
                "工作",
                "alice@example.com",
                "已登录",
                "5h 13% · 周 41%",
                "Fable 正常 92% · Opus 疑似降智 22%",
                "Opus 疑似降智 22%",
            ),
            row("副号", "bob@example.com", "已登录", "5h 已重置 · 周 9%", "Fable 正常 88% · Opus 正常 97%", ""),
            row("", "carol@example.com", "未登录", "", "", ""),
            row("kimi", "api.example.com", "API", "", "Fable 正常 100%", ""),
        ];
        // 宽的终端：结论跟在用量后面，用量那一格补到一样宽（各行的结论上下对齐，没有用量的那一格空着），「上次使用」在最后
        let wide = menu_lines(&rows, Some("工作(alice@example.com)"), 154);
        assert_eq!(
            wide,
            [
                "工作   alice@example.com   已登录     US-A   5h 13% · 周 41%     Fable 正常 92% · Opus 疑似降智 22%   · 上次使用",
                "副号   bob@example.com     已登录     US-A   5h 已重置 · 周 9%   Fable 正常 88% · Opus 正常 97%",
                "       carol@example.com   未登录     US-A",
                "kimi   api.example.com     API        US-A                       Fable 正常 100%",
            ]
        );
        // 放不下全部：只说不正常的；别的行各看各的（这一行还放得下全部）
        let narrow = menu_lines(&rows, Some("工作(alice@example.com)"), 96);
        assert_eq!(narrow[0], "工作   alice@example.com   已登录     US-A   5h 13% · 周 41%     Opus 疑似降智 22%   · 上次使用");
        assert_eq!(narrow[1..], wide[1..]);
        // 更窄：都正常的那一行不说（原有的内容不挤掉）；不正常的照样说，放不下的截断（和别的行一样）
        let tight = menu_lines(&rows, Some("工作(alice@example.com)"), 90);
        assert_eq!(tight[1], "副号   bob@example.com     已登录     US-A   5h 已重置 · 周 9%");
        assert_eq!(tight[0], "工作   alice@example.com   已登录     US-A   5h 13% · 周 41%     Opus 疑似降智 22%   · 上…");
        assert_eq!(tight[2..], wide[2..]);
        assert!(menu_lines(&rows, None, 44).iter().all(|l| uni::width(l) <= 44));
        // 一行都没有用量（都是第三方 API 账号）：不留用量那一格
        assert_eq!(menu_lines(&rows[3..], None, 154), ["kimi   api.example.com   API        US-A   Fable 正常 100%"]);
        // 很长的用量不截：补齐只到 USED_PAD，结论跟在后面
        let long = "Gemini 3 Carbon Pro 98%（3 小时前）";
        assert!(uni::width(long) > USED_PAD);
        let lines = menu_lines(&[row("a", "a@example.com", "已登录", long, "Carbon 正常 90%", "")], None, 154);
        assert_eq!(lines, [format!("a   a@example.com   已登录     US-A   {long}   Carbon 正常 90%")]);
    }

    #[test]
    fn shared_dirs_and_memory_dir_follow_links_into_master() {
        // 账号目录里链到主目录的共享目录加它们的真实路径（照 CLAUDE_SHARED 的顺序、去重；~/.claude 本身也是链接）。ide、不是链接的、
        // 指向文件的、链断了的、链到家目录、~/.cca 里面的、路径里有规则写不准的字符的都不加
        let b = std::fs::canonicalize(std::env::temp_dir()).unwrap().join(format!("cca-shared-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&b);
        let b = b.to_str().unwrap().to_string();
        let (home, root) = (format!("{b}/home"), format!("{b}/home/.cca"));
        let (master, real) = (format!("{home}/.claude"), format!("{b}/dotfiles/claude"));
        let cd = format!("{root}/accounts/a/claude");
        let mkdir = |p: &str| std::fs::create_dir_all(p).unwrap();
        let link = |to: &str, name: &str| symlink(to, format!("{cd}/{name}")).unwrap();
        mkdir(&cd);
        mkdir(&real);
        symlink(&real, &master).unwrap();
        for n in ["projects", "skills", "ide", "plans", "memory"] {
            mkdir(&format!("{real}/{n}"));
            link(&format!("{master}/{n}"), n);
        }
        link(&format!("{master}/memory"), "memories");
        std::fs::write(format!("{real}/settings.json"), "{}").unwrap();
        link(&format!("{master}/settings.json"), "settings.json");
        mkdir(&format!("{cd}/commands"));
        mkdir(&format!("{root}/accounts/b/claude/agents"));
        link(&format!("{root}/accounts/b/claude/agents"), "agents");
        link(&home, "hooks");
        link("/", "prompts");
        mkdir(&format!("{b}/with space/rules"));
        link(&format!("{b}/with space/rules"), "rules");
        link(&format!("{b}/nope"), "todos");
        let want: Vec<String> = ["projects", "skills", "plans", "memory"].iter().map(|n| format!("{real}/{n}")).collect();
        assert_eq!(shared_real_dirs(&cd, &home, &root), want);
        // 记忆目录：projects 链到主目录的 projects 时是主目录的真实路径；不是链接、链到别处时是空的
        assert_eq!(memory_dir(&cd, &master), real);
        let cd2 = format!("{root}/accounts/c/claude");
        mkdir(&format!("{cd2}/projects"));
        assert_eq!(memory_dir(&cd2, &master), "");
        let cd3 = format!("{root}/accounts/d/claude");
        mkdir(&cd3);
        mkdir(&format!("{b}/elsewhere/projects"));
        symlink(format!("{b}/elsewhere/projects"), format!("{cd3}/projects")).unwrap();
        assert_eq!(memory_dir(&cd3, &master), "");
        assert_eq!(shared_real_dirs(&cd3, &home, &root), vec![format!("{b}/elsewhere/projects")]);
        std::fs::remove_dir_all(&b).unwrap();
    }

    #[test]
    fn node_free_only_blocks_accounts_the_mapping_pins() {
        // cca node use、can.custom_proxy：Team 的配置固定了节点的官方账号不能换（邮箱不分大小写）；配置里没有的、键里没有邮箱的、
        // 第三方 API 账号（Team 的配置只管官方账号）都能换
        let pm = json::loads(r#"{"alice@example.com": "US-A"}"#).unwrap().as_dict().unwrap();
        let official = V::from("US-B");
        let api = json::loads(r#"{"base_url": "https://api.example.com", "node": "US-A"}"#).unwrap();
        assert!(!node_free("alice@example.com", &official, &pm));
        assert!(!node_free("工作(Alice@Example.com)", &official, &pm));
        assert!(node_free("bob@example.com", &official, &pm));
        assert!(node_free("工作", &official, &pm));
        assert!(node_free("接口(alice@example.com)", &api, &pm));
    }

    #[test]
    fn api_env_never_carries_reserved_names() {
        // tests/isolation_settings.rs 的 claude_configuration_cannot_replace_credential_sources：换掉账号目录、登录凭证来源的
        // 变量就算写进了第三方 API 账号的 env（校验账号表时会拒绝），也不交给 Claude Code。期望值是原来的 api_env 给的
        let env_of = |account: &str| json::dumps(&V::Dict(api_env(&json::loads(account).unwrap().as_dict().unwrap())), json::LINE);
        let bare = r#"{"ANTHROPIC_BASE_URL": "https://example.invalid", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"}"#;
        let reserved = [
            "CLAUDE_CONFIG_DIR",
            "CLAUDE_SECURESTORAGE_CONFIG_DIR",
            "CLAUDE_CODE_OAUTH_TOKEN_FILE_DESCRIPTOR",
            "CLAUDE_CODE_API_KEY_FILE_DESCRIPTOR",
            "CLAUDE_CODE_GATEWAY_TOKEN_FILE_DESCRIPTOR",
            "CLAUDE_CODE_WEBSOCKET_AUTH_FILE_DESCRIPTOR",
        ];
        for name in reserved {
            let account = format!(r#"{{"base_url": "https://example.invalid", "env": {{"{name}": "private-fixture-value"}}}}"#);
            assert_eq!(env_of(&account), bare, "{name}");
        }
        // 和别的变量混在一起：保留的名字（不分大小写，cca 自己的、BROWSER 也是）去掉，别的照带，值都写成文字
        let mixed: Vec<String> = reserved.iter().map(|name| format!(r#""{name}": "private-fixture-value""#)).collect();
        let account = format!(
            r#"{{"base_url": "https://example.invalid", "env": {{{}, "EDITOR": "vi", "API_TIMEOUT_MS": 600000, "cca_x": "1", "browser": "none"}}}}"#,
            mixed.join(", ")
        );
        assert_eq!(
            env_of(&account),
            r#"{"ANTHROPIC_BASE_URL": "https://example.invalid", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "EDITOR": "vi", "API_TIMEOUT_MS": "600000"}"#
        );
        // 模型照 model 字段，env 里写的最后覆盖；不像变量名的不带
        assert_eq!(
            env_of(
                r#"{"base_url": "https://example.invalid/v1/", "model": "m-1", "env": {"ANTHROPIC_MODEL": "other", "1BAD": "x", "A B": "y", "OK_1": 1.5, "T": true, "N": null}}"#
            ),
            concat!(
                r#"{"ANTHROPIC_BASE_URL": "https://example.invalid/v1", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "ANTHROPIC_MODEL": "other", "#,
                r#""ANTHROPIC_DEFAULT_OPUS_MODEL": "m-1", "ANTHROPIC_DEFAULT_SONNET_MODEL": "m-1", "ANTHROPIC_DEFAULT_HAIKU_MODEL": "m-1", "#,
                r#""OK_1": "1.5", "T": "True", "N": "None"}"#
            )
        );
        assert_eq!(env_of(r#"{"base_url": "https://example.invalid", "env": ["x"]}"#), bare);
        assert_eq!(env_of(r#"{"base_url": "https://example.invalid", "model": "has space"}"#), bare);
    }
}
