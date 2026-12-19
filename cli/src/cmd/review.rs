//! 并行评审（docs/dev/review.md）：Claude Code 的会话每做完一轮，请选定的 Codex 或 Antigravity 账号在旁边看一遍；有问题的在会话里
//! 显示出来，再随 Claude 的下一次请求带给它（不替用户开新的一轮）。
//!
//! - 选哪个账号（`cca reviewer`，config.json 的 `reviewer`：`工具:账号目录名`，没有是关着）：这个文件
//! - `review-open`（bash 的 `review_prepare`）：交互的 Claude Code 会话启动前准备好它的 mod 和接收进程（mods.rs）
//! - `review-serve`（serve.rs）：接收进程，收 mod 交来的对话（record.rs），请评审的那个进程看（agent.rs）
//! - 评审的那个进程是照平时那样经 cca 启动的 Codex（app-server）、Antigravity（acp）：选节点、核对出口、会话的名额都一样，带着
//!   `CCA_REVIEWER`，`launch_args` 给它加上只许读的限制，加不上就不启动

mod agent;
mod diff;
mod record;
mod serve;
mod transcript;

use super::mods::Area;
use super::{arity, Cmd};
use crate::core::base::{sh, Lock, CFG};
use crate::core::ctx::{cfg_save, ctx};
use crate::core::model::{acct_id, api_host, base_order, cfg_load, name_of};
use crate::core::tool::{tools, Kind, Tool, Using};
use crate::dict;
use crate::out;
use crate::py::obj::{Dict, List, V};
use crate::py::proc::getenv;
use crate::py::{die, exit, fs, json, path, R};

pub const CMDS: &[Cmd] = &[
    Cmd::all("reviewer", cmd_reviewer),
    Cmd::all("review-open", cmd_review_open),
    Cmd::all("review-serve", serve::cmd_review_serve),
];

/// config.json 里的这一项
const CFG_KEY: &str = "reviewer";

/// 这个会话的 mod（plugin/）：挂的钩子和 register.tsx 里的一样
const AREA: Area = Area {
    name: "review",
    files: &[
        (".claude-plugin/plugin.json", include_str!("review/plugin/.claude-plugin/plugin.json")),
        ("hooks/hooks.json", include_str!("review/plugin/hooks/hooks.json")),
        ("hooks/register.tsx", include_str!("review/plugin/hooks/register.tsx")),
    ],
    hooks: &["session.start", "prompt.submit", "session.compact", "turn.complete", "session.end", "ui.render"],
};

// --- 选哪个账号 ----------------------------------------------------------------------------------------------------------

/// 选定的：(工具, 账号目录名)；没选、写得不像样是 None
pub fn picked(c: &Dict) -> Option<(&'static Tool, String)> {
    let s = c.str(CFG_KEY)?;
    let (name, id) = s.split_once(':')?;
    let tool = reviewer_tool(name)?;
    (!id.is_empty()).then(|| (tool, id.to_string()))
}

/// 能当评审的工具（Claude Code 是被评审的）
fn reviewer_tool(name: &str) -> Option<&'static Tool> {
    tools().iter().find(|t| t.name == name && t.kind != Kind::Claude)
}

/// 选定的账号在账号表里的键；不在了是 None
fn key_of(tool: &Tool, id: &str) -> Option<String> {
    let table = fs::load_quiet(&tool.table).and_then(|v| v.as_dict())?;
    table.keys().into_iter().find(|k| acct_id(k, tool) == id).map(|k| k.to_string())
}

/// 给人看的：`ChatGPT · 账号`
fn label(tool: &Tool, key: &str) -> String {
    format!("{} · {}", tool.label, name_of(key))
}

/// 给 App 的（`_gui state` 的 config.reviewer、`cca reviewer --json`）：哪种工具、账号目录名、账号表的键、显示的名字。没选时 tool 是 null，
/// 选的账号不在账号表里了时 key、name 是 null
pub fn doc(c: &Dict) -> Dict {
    let (tool, id) = picked(c).map_or((None, None), |(t, id)| (Some(t), Some(id)));
    let key = tool.zip(id.as_deref()).and_then(|(t, id)| key_of(t, id));
    let name = key.as_deref().map(name_of);
    dict! { "tool" => tool.map(|t| t.name), "id" => id, "key" => key, "name" => name }
}

/// 现在选定的是什么样，一句话
fn describe(c: &Dict) -> String {
    match picked(c) {
        None => "关着".to_string(),
        Some((tool, id)) => match key_of(tool, &id) {
            Some(key) => format!("{}（{}）", tool.label, name_of(&key)),
            None => format!("{} 的那个账号不在账号表里了：重新选一个，或者关掉", tool.label),
        },
    }
}

/// `reviewer [--json]|off|工具[:账号]`（bash 的 `cca reviewer`）。没有参数：现在选的、正在评审的会话、怎么改。工具[:账号]：选它（账号照
/// `account_named` 找：别名、邮箱、编号；不写是这种工具上次用的）。改 config.json，手机上那台电脑的一栏跟着变，打印改完的那一句。
/// 不认得的打印怎么用，退出码 3
fn cmd_reviewer(args: &[String]) -> R<()> {
    arity("reviewer", args, 0, 1)?;
    let Some(want) = args.first().map(|s| s.trim()) else { return show() };
    if want == "--json" {
        let c = fs::load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default();
        let live: Vec<V> = AREA.live().into_iter().map(V::Dict).collect();
        let d = dict! { "version" => 1, "kind" => "reviewer", "reviewer" => doc(&c), "sessions" => List::from_vec(live) };
        out!("{}", json::dumps(&V::Dict(d), json::LINE));
        return Ok(());
    }
    let value = if want == "off" {
        None
    } else {
        let (name, who) = want.split_once(':').unwrap_or((want, ""));
        let Some(tool) = reviewer_tool(name) else {
            out!("用法：cca reviewer codex[:账号] 或 cca reviewer agy[:账号]，关掉：cca reviewer off");
            return exit(3);
        };
        let _u = Using::tool(tool);
        let (c, table, _) = ctx()?;
        if table.is_empty() {
            out!("还没有 {} 账号：先 {} add", tool.label, tool.cmd);
            return exit(3);
        }
        let by_id = table.keys().into_iter().find(|k| acct_id(k, tool) == who).map(|k| k.to_string());
        let key = match by_id {
            Some(k) => k,
            None if !who.is_empty() => super::table::account_named(&table, who)?,
            // 没写：上次用的那个，没有就照账号表头一个
            None => {
                let last = tool.state(&c, false).str("last").filter(|k| table.has(k)).map(|k| k.to_string());
                last.or_else(|| base_order(&c, &table, tool).first().map(|k| k.to_string())).unwrap_or_default()
            }
        };
        Some(format!("{}:{}", tool.name, acct_id(&key, tool)))
    };
    let (was, now) = {
        let _lock = Lock::acquire()?;
        let c = cfg_load()?;
        let was = c.str(CFG_KEY).map(|s| s.to_string());
        match &value {
            Some(v) => c.set(CFG_KEY, v.as_str()),
            None => {
                c.pop(CFG_KEY);
            }
        }
        if was != value {
            cfg_save(&c)?;
        }
        (was, c)
    };
    if was == value {
        out!("本来就是：{}", describe(&now));
        return Ok(());
    }
    crate::cmd::remote::status_kick(); // 手机上那台电脑的一栏跟着变（remote/status.rs）
    match picked(&now) {
        None => out!("并行评审关掉了：开着的会话也不再评审"),
        Some((tool, id)) => out!(
            "以后启动的 Claude Code 会话每做完一轮，请 {}评审：每一轮的对话会发给 {}，用这个账号的额度",
            describe(&now),
            sent_to(tool, &id)
        ),
    }
    Ok(())
}

/// 对话发给谁：官方账号是 OpenAI、Google，第三方 API 账号是它的接口
fn sent_to(tool: &Tool, id: &str) -> String {
    let table = fs::load_quiet(&tool.table).and_then(|v| v.as_dict()).unwrap_or_default();
    let api = key_of(tool, id).and_then(|k| table.get(&k)).and_then(|v| v.as_dict());
    match (api, tool.kind) {
        (Some(d), _) => api_host(&d),
        (None, Kind::Agy) => "Google".into(),
        _ => "OpenAI".into(),
    }
}

fn show() -> R<()> {
    let c = fs::load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default();
    out!("并行评审：{}", describe(&c));
    if picked(&c).is_some() {
        out!("  Claude Code 的会话每做完一轮请它看一遍，有问题的在会话里说出来，再带给 Claude（开着以后启动的会话才有）");
    }
    let live = AREA.live();
    if !live.is_empty() {
        out!("现在开着的会话：");
        for m in &live {
            let n = |k: &str| m.get(k).and_then(|v| v.as_int()).unwrap_or(0);
            let said = match m.str("state").as_deref() {
                Some("busy") => "，正在评审".to_string(),
                Some("failed") => format!("，上一次没成：{}", m.str("why").unwrap_or_default()),
                _ => String::new(),
            };
            let (name, cwd) = (m.str("name").unwrap_or_default(), m.str("cwd").unwrap_or_default());
            out!("  {name}  {cwd}  评了 {} 次，提了 {} 次意见{said}", n("rounds"), n("found"));
        }
    }
    out!("改：cca reviewer codex[:账号] 或 cca reviewer agy[:账号]，关掉：cca reviewer off");
    Ok(())
}

// --- 会话启动时 ----------------------------------------------------------------------------------------------------------

/// `review-open 程序 进程号 账号表的键 账号的名字 -- 用户参数…`：Claude Code 的会话启动前（bash 的 `review_prepare`）。打印三个变量：
/// REVIEW_MOD（`--plugin-dir` 给的目录）、REVIEW_SOCK（交给 mod 的 `CCA_REVIEW_SOCK`）、REVIEW_NOTE（开不了的原因，启动时说一句）。
/// 没选评审的账号、不是交互的会话时都是空的。接收进程看着这个 cca（进程号）和 Claude Code，都不在了就收场
fn cmd_review_open(args: &[String]) -> R<()> {
    if args.len() < 5 || args[4] != "--" {
        return die("TypeError: review-open 的参数不对");
    }
    let (claude, pid, key, name, user) = (&args[0], &args[1], &args[2], &args[3], &args[5..]);
    let (mut dir, mut sock, mut note) = (String::new(), String::new(), String::new());
    if let Some((tool, id)) = picked(&cfg_load()?).filter(|_| crate::cmd::remote::template::claude_interactive(user)) {
        let opened = if key_of(tool, &id).is_none() {
            Err(format!("选的 {} 账号不在账号表里了（cca reviewer 重新选一个）", tool.label))
        } else {
            AREA.open(claude).and_then(|o| AREA.start(&o.id, &["review-serve", &o.id, pid, key, name]).map(|()| o))
        };
        match opened {
            Ok(o) => (dir, sock) = (o.dir, o.sock),
            Err(why) => note = format!("这个会话没有并行评审：{why}"),
        }
    }
    sh(&[("REVIEW_MOD", &dir), ("REVIEW_SOCK", &sock), ("REVIEW_NOTE", &note)]);
    Ok(())
}

// --- 评审的那个进程的限制 ------------------------------------------------------------------------------------------------

/// 这一次启动的是评审的进程（agent.rs 设的 `CCA_REVIEWER`）
pub fn is_reviewer() -> bool {
    getenv("CCA_REVIEWER").is_some_and(|v| !v.is_empty())
}

/// 评审的进程只这一次加在参数前面的（`py launch-args`）：只许读，用不着的都关掉。加不上是 Err（原因）：bash 不启动它
pub fn launch_args(tool: &Tool, key: &str) -> Result<Vec<String>, String> {
    match tool.kind {
        Kind::Codex => codex_args(key),
        Kind::Agy => Ok(vec![format!("--gemini_dir={}", overlay(key, &getenv("CCA_REVIEWER").unwrap_or_default())?)]),
        Kind::Claude => Err("Claude Code 不能当评审".into()),
    }
}

/// Codex 关掉的功能（这一版认的才加）：评审只要能读文件、跑只读的命令
const CODEX_OFF: &[&str] = &[
    "apps",
    "plugins",
    "hooks",
    "multi_agent",
    "computer_use",
    "browser_use",
    "in_app_browser",
    "image_generation",
    "goals",
    "tool_suggest",
];

/// Codex：只读的沙箱（连同 ~/.cca 里的登录凭证都挡住，guard.rs）、关掉会碰到外面的（MCP 服务、插件、钩子、联网搜索），不照文件夹自己的
/// .codex 配置，也不留进输入历史、不弹通知
fn codex_args(key: &str) -> Result<Vec<String>, String> {
    use super::accounts::toml_str;
    let cwd = std::env::current_dir().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let tmp = getenv("CCA_REVIEWER").and_then(|id| AREA.existing_tmp(&id));
    let mut out = super::guard::codex_read_only(key, tmp.as_deref())?;
    let known = super::fingerprint::sample::codex_features(&getenv("CCA_BIN").unwrap_or_default(), &cwd);
    for f in CODEX_OFF.iter().filter(|f| known.iter().any(|k| k == *f)) {
        out.extend(["--disable".to_string(), f.to_string()]);
    }
    let mut config: Vec<String> = [
        "notify=[]",
        "web_search=\"disabled\"",
        "history.persistence=\"none\"",
        "check_for_update_on_startup=false",
        "agents.enabled=false",
    ]
    .map(String::from)
    .to_vec();
    config.push(super::guard::untrusted_arg(&cwd));
    let off: Vec<String> =
        super::guard::codex_mcp_servers(key)?.iter().map(|n| format!("{}={{enabled=false}}", toml_str(n))).collect();
    if !off.is_empty() {
        config.push(format!("mcp_servers={{{}}}", off.join(", ")));
    }
    for c in config {
        out.extend(["-c".to_string(), c]);
    }
    Ok(out)
}

/// Antigravity：acp 不认 --settings，权限只能写在数据目录的 settings.json 里，所以给评审另一个数据目录（`~/.cca/review/<编号>.agy`，会话
/// 结束时一起删）：登录、会话记录、日志链到账号自己的（折合金额照旧认得出是哪个账号的），设置是自己的一份——只放行读这个会话的文件夹，
/// 写文件、跑命令、MCP、打开网页都不许，~/.cca 里的登录凭证不许读（guard.rs）。每次启动都重新放一份
fn overlay(key: &str, id: &str) -> Result<String, String> {
    let tool = crate::core::tool::agy();
    let project = AREA.meta(id).and_then(|m| m.str("cwd")).filter(|d| !d.is_empty()).ok_or("没有这个会话的评审")?;
    let from = path::join_all(&[&tool.sroot, "accounts", &acct_id(key, tool), "gemini"]);
    let bad = |e: std::io::Error| format!("放不了评审用的 Antigravity 设置：{}", crate::py::fail::os_error_text(&e));
    let root = AREA.ensure_dir().map_err(bad)?;
    let to = path::join(&root, &format!("{id}.agy"));
    if path::lexists(&to) {
        fs::rmtree(&to).map_err(bad)?;
    }
    super::mods::ensure_private(&to).map_err(bad)?;
    // 登录的几份：有的才链（unified 的、App 的只在登录过以后才有）
    let tokens: Vec<String> = ["", "antigravity-cli"]
        .iter()
        .flat_map(|d| fs::listdir_sorted(&path::join(&from, d)).unwrap_or_default().into_iter().map(|n| path::join(d, &n)))
        .filter(|p| path::basename(p).contains("oauth-token"))
        .collect();
    // 账号目录里还没有的先建好：不然它在这里建自己的一份，折合金额就看不到了
    for n in ["conversations", "log"] {
        fs::makedirs_mode(&path::join_all(&[&from, "antigravity-cli", n]), 0o700).map_err(bad)?;
    }
    let rest = ["installation_id", "conversations", "log", "cache/onboarding.json"].map(|n| path::join("antigravity-cli", n));
    for rel in tokens.iter().chain(&rest) {
        let (src, dst) = (path::join(&from, rel), path::join(&to, rel));
        fs::makedirs_mode(&path::dirname(&dst), 0o700).map_err(bad)?;
        if path::exists(&src) {
            std::os::unix::fs::symlink(&src, &dst).map_err(bad)?;
        }
    }
    // 用户选的模型照旧
    let mine = fs::load_quiet(&path::join_all(&[&tool.master, "antigravity-cli", "settings.json"]));
    let mine = mine.and_then(|v| v.as_dict()).unwrap_or_default();
    let permissions = super::guard::agy_read_only(mine.get("permissions"))?;
    // 路径里有括号的写不准规则：不放行（它只照交给它的记录看）
    let dirs = [project.to_string(), path::realpath(&project)];
    let read: Vec<V> = dirs.iter().filter(|d| !d.contains(['(', ')'])).map(|d| V::from(format!("read_file({d})"))).collect();
    permissions.set("allow", List::from_vec(read));
    let settings = dict! { "permissions" => permissions };
    if let Some(m) = mine.get("model").filter(|m| m.truthy()) {
        settings.set("model", m);
    }
    fs::save_json(&path::join_all(&[&to, "antigravity-cli", "settings.json"]), &V::Dict(settings), Some(0o600), false)
        .map_err(|e| format!("放不了评审用的 Antigravity 设置：{e}"))?;
    Ok(to)
}

/// 评审的对话标成归档的（agy 认 annotations 里的 `<对话>.pbtxt`）：不出现在 agy 的 /resume 列表里，会话库留着（折合金额要读）
fn agy_archive(key: &str, conv: &str) {
    if !super::fingerprint::clean::uuid_like(conv) {
        return;
    }
    let tool = crate::core::tool::agy();
    let notes = path::join_all(&[&tool.sroot, "accounts", &acct_id(key, tool), "gemini", "antigravity-cli", "annotations"]);
    let file = path::join(&notes, &format!("{conv}.pbtxt"));
    if fs::makedirs(&notes).is_ok() && !path::lexists(&file) {
        let _ = fs::put(&file, b"archived:true\n", 0o600);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn which_account() {
        let c = |v: &str| dict! { "reviewer" => v };
        let of = |v: &str| picked(&c(v)).map(|(t, id)| (t.name, id));
        assert_eq!(of("codex:a-b-c12345"), Some(("codex", "a-b-c12345".to_string())));
        assert_eq!(of("agy:x"), Some(("agy", "x".to_string())));
        for bad in ["claude:x", "codex:", "codex", "", "gemini:x"] {
            assert_eq!(of(bad), None, "{bad}");
        }
        assert!(picked(&Dict::new()).is_none() && picked(&dict! { "reviewer" => 3 }).is_none());
        assert_eq!(describe(&Dict::new()), "关着");
        assert_eq!(
            json::dumps(&V::Dict(doc(&Dict::new())), json::LINE),
            r#"{"tool": null, "id": null, "key": null, "name": null}"#
        );
    }
}
