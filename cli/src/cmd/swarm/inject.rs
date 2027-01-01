//! 看板接进三种工具（docs/dev/swarm.md「怎么到每个会话」）：钩子的命令（`swarm-hook`）、Claude Code 经 `--settings` 的 hooks、
//! Codex 的 `-c hooks={…}` 和算好的信任记录、agy 队员 worktree 里的工作区插件（hooks.json、mcp_config.json）。
//!
//! 是哪次协作的哪个成员从环境里看：领队是 bash `cmd_swarm` 设的 `CCA_SWARM_LEAD`（编号），队员是 `swarm_start` 起它时设的
//! `CCA_SWARM_WORKER`（`编号:名字[:sf]`）。两个都只在 cca 起工具以前用（`py env`、`py launch-args`），bash 不往会话里传

use super::board::LEAD;
use crate::cmd::accounts::toml_str;
use crate::cmd::remote::SwarmTag;
use crate::core::base::{CCA_HOME, SELF_PATH};
use crate::dict;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::proc::getenv;
use crate::py::text::sh_quote;

/// 三种工具的钩子事件。Claude Code、Codex 一样：SessionStart（新开、续接、/clear、压缩以后：给快照）、UserPromptSubmit（交进一句话时）、
/// PostToolUse（每次调用工具以后）；agy 是 SessionStart（第一句话时）、PreInvocation（每次调模型以前）
pub const EVENTS: [&str; 3] = ["SessionStart", "UserPromptSubmit", "PostToolUse"];
pub const AGY_EVENTS: [&str; 2] = ["SessionStart", "PreInvocation"];
/// Codex 信任记录的键里事件的写法（`/<session-flags>/config.toml:<事件>:0:0`）
const CODEX_LABELS: [&str; 3] = ["session_start", "user_prompt_submit", "post_tool_use"];
/// Claude Code 的钩子最多跑多久（秒）：几毫秒的事
const CLAUDE_TIMEOUT: i64 = 10;
/// agy 的工作区插件：放在队员 worktree 的这里（写进仓库的 info/exclude）
pub const AGY_PLUGIN_DIR: &str = ".agents/plugins/cca-swarm";
/// 插件里 MCP 服务的名字：agy 叫它「插件名_服务名」（放行规则 `mcp(<它>/*)`、调用时的 ServerName）
pub const AGY_SERVER: &str = "cca-swarm_cca_swarm";

/// 这次启动的会话是哪次协作的哪个成员：(编号, `lead` 或队员的名字)。不在协作里、写得不对是 None
pub fn member() -> Option<(String, String)> {
    if let Some(id) = getenv("CCA_SWARM_LEAD").filter(|i| SwarmTag::id_ok(i)) {
        return Some((id, LEAD.to_string()));
    }
    let w = getenv("CCA_SWARM_WORKER")?;
    let mut it = w.split(':');
    let (id, name) = (it.next()?, it.next()?);
    (SwarmTag::id_ok(id) && SwarmTag::name_ok(name) && name != LEAD).then(|| (id.to_string(), name.to_string()))
}

/// 这次启动的会话是协作的队员：没有人看着
pub fn is_worker() -> bool {
    member().is_some_and(|(_, who)| who != LEAD)
}

/// 钩子的命令：辅助程序还在就直接起它（`swarm-hook 编号 成员 工具 事件`），不在了（换了版本、系统清了缓存目录）退回
/// `<cca> _swarm-hook …`（bash 开头交给那时的辅助程序）。CCA_HOME 写在命令里（Codex 给钩子、MCP 服务的环境可能不全）
pub fn hook_command(id: &str, member: &str, tool: &str, event: &str) -> String {
    let args: Vec<String> = [id, member, tool, event].iter().map(|a| sh_quote(a)).collect();
    let args = args.join(" ");
    let home = sh_quote(&CCA_HOME);
    let me = sh_quote(&SELF_PATH);
    let back = format!("exec env CCA_HOME={home} {me} _swarm-hook {args}");
    match std::env::current_exe().ok().and_then(|p| p.to_str().map(str::to_string)) {
        Some(h) => {
            let h = sh_quote(&h);
            format!("[ -x {h} ] && exec env CCA_HOME={home} CCA_TOOL={tool} CCA_SELF={me} {h} swarm-hook {args}; {back}")
        }
        None => back,
    }
}

/// 协作的 MCP 服务的命令（`swarm-mcp 编号 封记 [--worker 名字]`，经 `sh -c` 起）：CCA_HOME 写在前面（同 `hook_command`）
pub fn mcp_command(id: &str, seal: &str, worker: Option<&str>) -> String {
    let mut args = vec![id.to_string(), seal.to_string()];
    if let Some(w) = worker {
        args.extend(["--worker".to_string(), w.to_string()]);
    }
    let cmd = crate::cmd::meter::status_command("_swarm-mcp", "swarm-mcp", &args);
    format!("export CCA_HOME={}; {cmd}", sh_quote(&CCA_HOME))
}

/// Claude Code 的 hooks 里加上看板的三个（`accounts.rs` 的 `claude_hooks`：和别的钩子并在一起，同一个事件的接在后面）
pub fn claude_hooks(hooks: &Dict, id: &str, member: &str) {
    for event in EVENTS {
        let hook =
            dict! { "type" => "command", "command" => hook_command(id, member, "claude", event), "timeout" => CLAUDE_TIMEOUT };
        let group = V::Dict(dict! { "hooks" => crate::list![hook] });
        match hooks.get(event) {
            Some(V::List(l)) => l.push(group),
            _ => hooks.set(event, crate::list![group]),
        }
    }
}

/// Codex 的信任记录（`hooks.state` 里的 `trusted_hash`）：`sha256:` 加上这个钩子（键排好、没有空格；`matcher`、`statusMessage` 这些
/// 没设时不出现，`timeout` 默认 600）的 sha256。和 Codex 0.175.0 算的对过（docs/dev/swarm.md「离线实测」，单元测试钉着）
pub fn codex_trust_hash(label: &str, command: &str) -> String {
    let hook = dict! { "async" => false, "command" => command, "timeout" => 600, "type" => "command" };
    let doc = dict! { "event_name" => label, "hooks" => crate::list![hook] };
    let text = json::dumps(&V::Dict(doc), json::Fmt::new().utf8().compact().sort_keys());
    format!("sha256:{}", crate::py::hash::sha256_hex(text))
}

/// 交给 Codex 的一个钩子：(事件, 信任记录的键里事件的写法, 命令)
pub type CodexHook = (&'static str, &'static str, String);

/// 看板的三个钩子
pub fn codex_hooks(id: &str, member: &str) -> Vec<CodexHook> {
    EVENTS.iter().zip(CODEX_LABELS).map(|(event, label)| (*event, label, hook_command(id, member, "codex", event))).collect()
}

/// Codex 的 `-c hooks={…}`：给的几个钩子（看板的、并行评审的：review/hook.rs），同一个事件的各是一组、照给的先后，再带上 cca 算好的
/// 信任记录（不然每次先弹「Hooks need review」；键里的组号照先后数：`…:<事件>:<组号>:0`，每组的 hash 各算各的，0.179 实测）。经 `-c`
/// 只管这一次，不写进共享的 config.toml；用户自己的钩子照常跑（键在它自己那一层）。没有钩子是 None
pub fn codex_hooks_arg(hooks: &[CodexHook]) -> Option<String> {
    let mut events: Vec<(&str, Vec<String>)> = Vec::new();
    let mut state: Vec<String> = Vec::new();
    for (event, label, cmd) in hooks {
        let at = match events.iter().position(|(e, _)| e == event) {
            Some(i) => i,
            None => {
                events.push((event, Vec::new()));
                events.len() - 1
            }
        };
        let groups = &mut events[at].1;
        let key = format!("/<session-flags>/config.toml:{label}:{}:0", groups.len());
        groups.push(format!("{{hooks=[{{type=\"command\",command={}}}]}}", toml_str(cmd)));
        state.push(format!("{}={{trusted_hash={}}}", toml_str(&key), toml_str(&codex_trust_hash(label, cmd))));
    }
    if events.is_empty() {
        return None;
    }
    state.sort();
    let parts: Vec<String> = events.iter().map(|(e, g)| format!("{e}=[{}]", g.join(","))).collect();
    Some(format!("hooks={{{},state={{{}}}}}", parts.join(","), state.join(",")))
}

/// agy 队员的工作区插件：`<worktree>/.agents/plugins/cca-swarm/` 的 plugin.json、hooks.json（SessionStart、PreInvocation 回调
/// `swarm-hook`）、mcp_config.json（队员的 MCP 服务）。agy 认 worktree 里的、不问，不记进共享的 config.json（docs/dev/swarm.md
/// 「离线实测」）；目录写进仓库的 info/exclude（`git.rs`），`git status`、`swarm_diff`、`swarm_commit` 都看不到它
pub fn agy_plugin(worktree: &str, id: &str, member: &str, seal: &str) -> Result<(), String> {
    let dir = path::join(worktree, AGY_PLUGIN_DIR);
    crate::py::fs::makedirs(&dir).map_err(|e| format!("写不了 {dir}：{e}"))?;
    let hooks = Dict::new();
    for event in AGY_EVENTS {
        let h = dict! { "type" => "command", "command" => hook_command(id, member, "agy", event) };
        hooks.set(event, crate::list![h]);
    }
    let server = dict! { "command" => "/bin/sh", "args" => crate::list!["-c", mcp_command(id, seal, Some(member))] };
    let files = [
        ("plugin.json", dict! { "name" => "cca-swarm" }),
        ("hooks.json", dict! { "cca-swarm" => hooks }),
        ("mcp_config.json", dict! { "mcpServers" => dict! { super::mcp::SERVER => server } }),
    ];
    for (name, doc) in files {
        let p = path::join(&dir, name);
        crate::py::fs::put(&p, json::dumps(&V::Dict(doc), json::FILE).as_bytes(), 0o644).map_err(|e| format!("写不了 {p}：{e}"))?;
    }
    Ok(())
}

/// agy 队员合并进 `--settings` 的 `permissions.allow` 的那一条：调插件里协作的 MCP 服务不问（accept-edits 下 MCP 工具也要确认）
pub fn agy_allow() -> String {
    format!("mcp({AGY_SERVER}/*)")
}

/// `permissions` 里的 allow 加上 `agy_allow`（已经有了不重复）
pub fn agy_permissions(perms: &Dict) {
    let allow = match perms.get("allow") {
        Some(V::List(l)) => List::from_vec(l.items()),
        _ => List::new(),
    };
    let rule = V::str(agy_allow());
    if !allow.contains(&rule) {
        allow.push(rule);
    }
    perms.set("allow", allow);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn codex_trust_hashes_match_codex() {
        // 2026-12-10 离线复查时 Codex 0.175.0 自己写下的三个 trusted_hash：经 -c 给它和 cca 一样写法的三个钩子（路径是随便定的），
        // 在「Hooks need review」上选「Trust all and continue」
        let cmd = |e: &str| {
            let (h, me, cca) = ("/opt/cca/cca-core", "/home/me/.cca", "/home/me/.local/bin/cca");
            format!(
                "[ -x {h} ] && exec env CCA_HOME={me} CCA_TOOL=codex CCA_SELF={cca} {h} swarm-hook 0123456789abcdef lead codex {e}; \
                 exec env CCA_HOME={me} {cca} _swarm-hook 0123456789abcdef lead codex {e}"
            )
        };
        assert_eq!(
            codex_trust_hash("session_start", &cmd("SessionStart")),
            "sha256:a7f4ed17b2f9c0999ecc75c4f6c0ec7b151730370b83f13b64546abe22a8a34c"
        );
        assert_eq!(
            codex_trust_hash("user_prompt_submit", &cmd("UserPromptSubmit")),
            "sha256:b1943a2dc0b9437507669481284e28235c5c54991821afaaa11c80891f0f1b88"
        );
        assert_eq!(
            codex_trust_hash("post_tool_use", &cmd("PostToolUse")),
            "sha256:05cdeffba5e73908e66a5058b0401b2bd821f00ded7a950710fde695434457e5"
        );
    }

    #[test]
    fn codex_hooks_carry_their_trust() {
        let arg = codex_hooks_arg(&codex_hooks("0123456789abcdef", "w2")).unwrap();
        assert!(arg.starts_with("hooks={SessionStart=[{hooks=[{type=\"command\",command=\""), "{arg}");
        for (event, label) in EVENTS.iter().zip(CODEX_LABELS) {
            let cmd = hook_command("0123456789abcdef", "w2", "codex", event);
            assert!(cmd.contains(&format!("swarm-hook 0123456789abcdef w2 codex {event}")), "{cmd}");
            assert!(arg.contains(&toml_str(&cmd)), "{arg}");
            let key =
                format!("\"/<session-flags>/config.toml:{label}:0:0\"={{trusted_hash=\"{}\"}}", codex_trust_hash(label, &cmd));
            assert!(arg.contains(&key), "{arg}");
        }
        assert!(arg.ends_with("}}}"), "{arg}");
        assert_eq!(codex_hooks_arg(&[]), None);
        // 同一个事件的第二组（并行评审的）：组号 1，hash 照它自己的命令算
        let mut more = codex_hooks("0123456789abcdef", "w2");
        more.push(("UserPromptSubmit", "user_prompt_submit", "echo review".to_string()));
        more.push(("Stop", "stop", "echo stop".to_string()));
        let arg = codex_hooks_arg(&more).unwrap();
        let ups = format!("UserPromptSubmit=[{{hooks=[{{type=\"command\",command={}}}]}},{{hooks=[{{type=\"command\",command=\"echo review\"}}]}}]", toml_str(&more[1].2));
        assert!(arg.contains(&ups), "{arg}");
        assert!(arg.contains(",Stop=[{hooks=[{type=\"command\",command=\"echo stop\"}]}]"), "{arg}");
        for (label, n, cmd) in [("user_prompt_submit", 1, "echo review"), ("stop", 0, "echo stop")] {
            let key =
                format!("\"/<session-flags>/config.toml:{label}:{n}:0\"={{trusted_hash=\"{}\"}}", codex_trust_hash(label, cmd));
            assert!(arg.contains(&key), "{arg}");
        }
    }

    #[test]
    fn claude_hooks_join_the_others() {
        let hooks = dict! { "SessionStart" => crate::list![dict! { "hooks" => crate::list![] }] };
        claude_hooks(&hooks, "0123456789abcdef", LEAD);
        assert_eq!(hooks.list("SessionStart").unwrap().len(), 2, "接在已有的后面");
        for event in EVENTS {
            let groups = hooks.list(event).unwrap();
            let last = groups.at(-1).as_dict().unwrap();
            let cmd = last.list("hooks").unwrap().at(0).as_dict().unwrap().str("command").unwrap().to_string();
            assert!(cmd.contains(&format!("swarm-hook 0123456789abcdef lead claude {event}")), "{cmd}");
            assert!(cmd.contains("CCA_HOME="), "{cmd}");
        }
    }

    #[test]
    fn agy_plugin_files() {
        let tmp = crate::py::shutil::TemporaryDirectory::new("cca-inject.", &crate::py::fs::gettempdir()).unwrap();
        agy_plugin(&tmp.name, "0123456789abcdef", "w3", "feedfacefeedface").unwrap();
        let dir = path::join(&tmp.name, AGY_PLUGIN_DIR);
        let load = |n: &str| json::loads(&std::fs::read_to_string(path::join(&dir, n)).unwrap()).unwrap().as_dict().unwrap();
        assert_eq!(load("plugin.json").str("name").as_deref(), Some("cca-swarm"));
        let hooks = load("hooks.json").dict("cca-swarm").unwrap();
        assert_eq!(hooks.keys().iter().map(|k| k.to_string()).collect::<Vec<_>>(), AGY_EVENTS);
        let cmd = hooks.list("PreInvocation").unwrap().at(0).as_dict().unwrap().str("command").unwrap().to_string();
        assert!(cmd.contains("swarm-hook 0123456789abcdef w3 agy PreInvocation"), "{cmd}");
        let server = load("mcp_config.json").dict("mcpServers").unwrap().dict("cca_swarm").unwrap();
        let sh = server.list("args").unwrap().at(1).as_str().unwrap().to_string();
        assert!(
            sh.contains("swarm-mcp 0123456789abcdef feedfacefeedface --worker w3") && sh.starts_with("export CCA_HOME="),
            "{sh}"
        );
        // 放行规则：已有的留着，不重复
        let perms = dict! { "allow" => crate::list!["command(ls)"] };
        agy_permissions(&perms);
        agy_permissions(&perms);
        assert_eq!(
            perms.list("allow").unwrap().strs().iter().map(|s| s.to_string()).collect::<Vec<_>>(),
            ["command(ls)", "mcp(cca-swarm_cca_swarm/*)"]
        );
    }
}
