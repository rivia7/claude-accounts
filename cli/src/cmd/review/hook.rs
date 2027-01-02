//! Codex、agy 的会话怎么接上并行评审（docs/dev/review.md「Codex、agy 的会话」）：这两种工具没有 mod，经钩子——
//! - Codex：`py launch-args` 加的 `-c hooks=`（`codex_hooks_arg`，带着信任记录）里的 UserPromptSubmit（交进一句话时）、PostToolUse（一轮
//!   当中，用完一个工具）、Stop（一轮做完了）
//! - agy：全局的插件 `<数据目录>/config/plugins/cca-review/`（`agy_plugin`：review-open 每次照这一版的辅助程序重新写；`config/plugins` 在
//!   `AGY_SHARED` 里，所有账号、不经 cca 起的 agy 也都加载它）里的 PreInvocation（每次调模型以前；`invocationNum` 是 0 的是一轮的开头：用户说了
//!   一句，或者后台的命令、定时、子代理做完了它自己接着干，是哪一种由 serve.rs 的 `invoked` 照会话的记录认）、Stop（一轮停下）
//!
//! 钩子的命令（`review-hook 工具 事件`）照环境里的 `CCA_REVIEW_SOCK` 找这个会话的接收进程：没有（没开评审的会话、不经 cca 起的 agy）就
//! 什么都不做，连辅助程序都不起。交给接收进程（serve.rs 的 `hook`）的是钩子收到的那份 JSON 里要的几样；回来的是给你看的一段（`show`）和
//! 交给会话的模型的一段（`model`），照工具写成它认的样子：Codex 的 `systemMessage`（终端里显示成「↳ Hook · …」）和 `additionalContext`
//! （UserPromptSubmit、PostToolUse 的进得了模型，后一个就进正在做的这一轮；Stop 的不进）；agy 的 `injectSteps` 里的 `errorMessage`（显示成
//! 「⚠ …」，不进模型）和 `systemMessage`（进模型）

use crate::cmd::accounts::toml_str;
use crate::cmd::mods::http;
use crate::dict;
use crate::py::obj::{Dict, List, V};
use crate::py::proc::getenv;
use crate::py::time::monotonic;
use crate::py::{fs, json, path, R};
use std::io::{Read, Write};

/// Codex 的三个钩子，和信任记录的键里的写法
pub const CODEX_EVENTS: [(&str, &str); 3] =
    [("UserPromptSubmit", "user_prompt_submit"), ("PostToolUse", "post_tool_use"), ("Stop", "stop")];
/// agy 的两个
pub const AGY_EVENTS: [&str; 2] = ["PreInvocation", "Stop"];
/// agy 给它跑的命令的环境里，是哪个对话跑的（1.6.2 实测；它自己的钩子没有这一个，cca 起的 agy 不带继承来的 `ANTIGRAVITY_*`）：钩子里有、又不是
/// 它自己的对话，这个 agy 就是会话里的命令另起的
const AGY_OUTER: &str = "ANTIGRAVITY_ROOT_CONVERSATION_ID";
/// agy 的全局插件叫什么（目录名、hooks.json 里的键）
pub const AGY_PLUGIN: &str = "cca-review";
/// 等接收进程回话最多这么久（秒）：它马上回（一轮做完时等记录写完的那一下在它那边，最多 `serve.rs` 的 `SETTLE`）
const WAIT: f64 = 3.0;
/// 它说还在评审（`wait`）：隔这么久（毫秒）再问
const AGAIN_MS: u64 = 300;
/// 钩子的 stdin 最多读这么多
const INPUT_MAX: u64 = 8 << 20;

/// 钩子的命令：先看环境，没有接收进程的会话到此为止；有的话同 `meter::status_command`（辅助程序在就直接起它，不在了经 `cca _review-hook`）
pub fn command(tool: &str, event: &str) -> String {
    let cmd = crate::cmd::meter::status_command("_review-hook", "review-hook", &[tool.to_string(), event.to_string()]);
    format!("[ -n \"${{CCA_REVIEW_SOCK:-}}\" ] || exit 0; {cmd}")
}

/// 给 Codex 的 `-c hooks={…}`（启动时带了 `--review` 的会话才加，codex.rs 的 `codex_launch_args`）：三个钩子，再带上 cca 算好的信任记录（不然
/// 每次先弹「Hooks need review」；键里的两个 0 是这个事件的第几组、组里的第几个）。经 `-c` 只管这一次，不写进共享的 config.toml；用户自己的钩子
/// 照常跑（键在它自己那一层）
pub fn codex_hooks_arg() -> String {
    let (mut events, mut state) = (Vec::new(), Vec::new());
    for (event, label) in CODEX_EVENTS {
        let cmd = command("codex", event);
        let (key, hash) = (format!("/<session-flags>/config.toml:{label}:0:0"), codex_trust_hash(label, &cmd));
        events.push(format!("{event}=[{{hooks=[{{type=\"command\",command={}}}]}}]", toml_str(&cmd)));
        state.push(format!("{}={{trusted_hash={}}}", toml_str(&key), toml_str(&hash)));
    }
    format!("hooks={{{},state={{{}}}}}", events.join(","), state.join(","))
}

/// Codex 的信任记录（`hooks.state` 里的 `trusted_hash`）：`sha256:` 加上这个钩子（键排好、没有空格；`matcher`、`statusMessage` 这些
/// 没设时不出现，`timeout` 默认 600）的 sha256。和 Codex 0.175.0 自己写下的对过（docs/dev/review.md「Codex、agy 的会话」，单元测试钉着）
fn codex_trust_hash(label: &str, command: &str) -> String {
    let hook = dict! { "async" => false, "command" => command, "timeout" => 600, "type" => "command" };
    let doc = dict! { "event_name" => label, "hooks" => crate::list![hook] };
    let text = json::dumps(&V::Dict(doc), json::Fmt::new().utf8().compact().sort_keys());
    format!("sha256:{}", crate::py::hash::sha256_hex(text))
}

/// agy 的全局插件：`plugin.json`、`hooks.json`（两个事件回调 `review-hook agy 事件`）。内容没变的不重写（agy 照修改时间重新加载）。
/// agy 头一次看到它时自己在共享的 `config/config.json` 里记上 `plugins.cca-review.enabled`（1.6.1 实测，不问）
pub fn agy_plugin() -> Result<(), String> {
    let dir = agy_plugin_dir();
    let hooks = Dict::new();
    for event in AGY_EVENTS {
        hooks.set(event, crate::list![dict! { "type" => "command", "command" => command("agy", event) }]);
    }
    let files = [("plugin.json", dict! { "name" => AGY_PLUGIN }), ("hooks.json", dict! { AGY_PLUGIN => hooks })];
    fs::makedirs(&dir).map_err(|e| format!("建不了 {dir}：{e}"))?;
    for (name, doc) in files {
        let p = path::join(&dir, name);
        let text = json::dumps(&V::Dict(doc), json::FILE);
        if std::fs::read(&p).ok().as_deref() == Some(text.as_bytes()) {
            continue;
        }
        fs::put(&p, text.as_bytes(), 0o644).map_err(|e| format!("写不了 {p}：{e}"))?;
    }
    Ok(())
}

/// 全局插件放在哪（卸载时删掉：bash 的 `cmd_uninstall`）
pub fn agy_plugin_dir() -> String {
    path::join_all(&[&crate::core::tool::agy().master, "config", "plugins", AGY_PLUGIN])
}

/// `review-forget`（`cca uninstall`、`cca restore` 的第 3 步，同 `cost-hook off`）：去掉 agy 的全局插件和 agy 自己在共享的 `config/config.json`
/// 里记下的 `plugins.cca-review`（cca 不在了它们什么也不做，也去掉）。stdout 一行：changed | same；改不了的说原因、退出码 4（bash 说一声，
/// 接着还原别的）。设置文件不是 JSON、`plugins` 不是对象的不碰
pub fn cmd_review_forget(args: &[String]) -> R<()> {
    crate::cmd::arity("cmd_review_forget", args, 0, 0)?;
    let _lock = crate::core::base::Lock::acquire()?;
    match forget_agy(&crate::core::tool::agy().master) {
        Ok(changed) => crate::out!("{}", if changed { "changed" } else { "same" }),
        Err(why) => {
            crate::out!("{why}");
            return crate::py::exit(4);
        }
    }
    Ok(())
}

/// master：agy 的数据目录（共享的那一份，`Tool.master`）。Ok(改了没有)
fn forget_agy(master: &str) -> Result<bool, String> {
    use crate::cmd::settings::home_tilde;
    use crate::py::fail::os_error_text;
    let dir = path::join_all(&[master, "config", "plugins", AGY_PLUGIN]);
    let mut changed = false;
    if let Ok(m) = std::fs::symlink_metadata(&dir) {
        // 是链接的只删链接
        let gone = if m.is_dir() { std::fs::remove_dir_all(&dir) } else { std::fs::remove_file(&dir) };
        gone.map_err(|e| format!("删不掉 {}：{}", home_tilde(&dir), os_error_text(&e)))?;
        changed = true;
    }
    let file = path::join_all(&[master, "config", "config.json"]);
    let Ok(raw) = std::fs::read(&file) else { return Ok(changed) };
    let Some(data) = std::str::from_utf8(&raw).ok().and_then(|t| json::loads(t).ok()).and_then(|v| v.as_dict()) else {
        return Ok(changed);
    };
    let Some(V::Dict(plugins)) = data.get("plugins") else { return Ok(changed) };
    if plugins.pop(AGY_PLUGIN).is_none() {
        return Ok(changed);
    }
    if plugins.is_empty() {
        data.pop("plugins");
    }
    fs::save_json(&file, &V::Dict(data), None, true)
        .map_err(|e| format!("{} 改不了（{e}），里面 agy 记下的 plugins.{AGY_PLUGIN} 没去掉", home_tilde(&file)))?;
    Ok(true)
}

/// `review-hook 工具 事件`（Codex、agy 的钩子起它）：stdin 是工具给的 JSON，stdout 是交给工具的。总是成功，出错什么都不说：钩子出错会
/// 挡住工具
pub fn cmd_review_hook(args: &[String]) -> R<()> {
    let mut input = Vec::new();
    let _ = std::io::stdin().take(INPUT_MAX).read_to_end(&mut input);
    let [tool, event] = args else { return Ok(()) };
    let Some(sock) = getenv("CCA_REVIEW_SOCK").filter(|s| s.starts_with('/')) else { return Ok(()) };
    let d = json::loads(String::from_utf8_lossy(&input).trim()).ok().and_then(|v| v.as_dict()).unwrap_or_default();
    let outer = getenv(AGY_OUTER).unwrap_or_default();
    let Some(ask) = ask_of(tool, event, &d, &outer) else { return Ok(()) };
    // 写了 `+评审`、还在评审：它回 `wait`，过一会儿再问，最多等 `GATE` 秒（最后一次带 `last`，它就不再让等了）
    let until = monotonic() + super::serve::GATE;
    let reply = loop {
        if monotonic() >= until {
            ask.set("last", true);
        }
        let body = json::dumps(&V::Dict(ask.clone()), json::LINE);
        let Some(reply) = http::post(&sock, "/ev", body.as_bytes(), WAIT) else { return Ok(()) };
        let reply = json::loads(&String::from_utf8_lossy(&reply)).ok().and_then(|v| v.as_dict()).unwrap_or_default();
        if reply.truthy("wait") && !ask.truthy("last") {
            std::thread::sleep(std::time::Duration::from_millis(AGAIN_MS));
            continue;
        }
        break reply;
    };
    if let Some(out) = answer(tool, event, &reply) {
        let mut o = std::io::stdout();
        let _ = o.write_all(json::dumps(&V::Dict(out), json::LINE).as_bytes()).and_then(|()| o.flush());
    }
    Ok(())
}

/// 交给接收进程的（`op: hook`）：`event` 是 `prompt`（一轮的开头：带着用户说的 `prompt`；agy 自己接着干的，带着的是用户上一句）、`call`
/// （这一轮当中：agy 又要调模型了，Codex 用完了一个工具）、`stop`（一轮停下：`done` 是不是好好做完的，`shows` 这一下给不给得了你看）；都带着
/// 会话记录在哪（`transcript`）、这一轮用的模型（`model`）。agy 的子代理的（`rootConversationId` 是派它的那个对话）、会话里的命令另起的 agy 的（它继承着
/// `CCA_REVIEW_SOCK`；outer 是 `AGY_OUTER` 的值）是 None：不是用户的会话
fn ask_of(tool: &str, event: &str, d: &Dict, outer: &str) -> Option<Dict> {
    let s = |k: &str| d.str(k).map(|s| s.to_string()).unwrap_or_default();
    let mine = |conv: &str| conv.is_empty() || conv == s("conversationId");
    if tool == "agy" && !(mine(&s("rootConversationId")) && mine(outer)) {
        return None;
    }
    let (ev, prompt, transcript, model) = match (tool, event) {
        ("codex", "UserPromptSubmit") => ("prompt", s("prompt"), s("transcript_path"), s("model")),
        ("codex", "PostToolUse") => ("call", String::new(), s("transcript_path"), s("model")),
        ("codex", "Stop") => ("stop", String::new(), s("transcript_path"), s("model")),
        ("agy", "PreInvocation") => {
            let first = d.get("invocationNum").and_then(|v| v.as_int()) == Some(0);
            let prompt = if first { s("lastUserInput") } else { String::new() };
            (if first { "prompt" } else { "call" }, prompt, s("transcriptPath"), s("modelName"))
        }
        ("agy", "Stop") => ("stop", String::new(), s("transcriptPath"), s("modelName")),
        _ => return None,
    };
    let q = dict! { "v" => 1, "op" => "hook", "tool" => tool, "event" => ev, "transcript" => transcript, "model" => model };
    match ev {
        "prompt" => q.set("prompt", prompt),
        "stop" => {
            // agy 照停下的原因：NO_TOOL_CALL 是做完了；被打断（USER_CANCELED）、出错的这一轮先不评，接着下一轮一起评
            q.set("done", tool != "agy" || matches!(&*s("terminationReason"), "" | "NO_TOOL_CALL"));
            // Codex 的 Stop 显示得了 systemMessage；agy 的 Stop 什么都不显示
            q.set("shows", tool == "codex");
        }
        _ => {}
    }
    Some(q)
}

/// 照工具写成它认的；没什么要说的是 None（Codex、agy 的 Stop：什么都不输出）
fn answer(tool: &str, event: &str, r: &Dict) -> Option<Dict> {
    let said = |k: &str| r.str(k).map(|s| s.to_string()).filter(|s| !s.trim().is_empty());
    let (show, model) = (said("show"), said("model"));
    match (tool, event) {
        ("agy", "PreInvocation") => {
            if show.is_none() && model.is_none() {
                return None;
            }
            let steps = List::new();
            if let Some(m) = model {
                steps.push(dict! { "systemMessage" => dict! { "systemMessage" => m } });
            }
            if let Some(s) = show {
                steps.push(dict! { "errorMessage" => dict! { "userMessage" => s } });
            }
            Some(dict! { "injectSteps" => steps, "terminationBehavior" => "" })
        }
        ("codex", "UserPromptSubmit" | "PostToolUse" | "Stop") => {
            if show.is_none() && model.is_none() {
                return None;
            }
            let d = Dict::new();
            if let Some(s) = show {
                d.set("systemMessage", s);
            }
            if let Some(m) = model.filter(|_| event != "Stop") {
                d.set("hookSpecificOutput", dict! { "hookEventName" => event, "additionalContext" => m });
            }
            Some(d)
        }
        _ => None,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn tempfile_dir(prefix: &str) -> String {
        let d = std::env::temp_dir().join(format!("{prefix}{}-{}", std::process::id(), crate::py::time::monotonic().to_bits()));
        std::fs::create_dir_all(&d).unwrap();
        d.to_string_lossy().into_owned()
    }

    /// 卸载时去掉 agy 的全局插件和 agy 记下的那一项：别的照旧；没有的、不是 JSON 的不碰；插件目录是链接的只删链接
    #[test]
    fn forget_removes_the_agy_plugin() {
        let d = tempfile_dir("cca-forget-");
        let master = d.as_str();
        let plugin = path::join_all(&[master, "config", "plugins", AGY_PLUGIN]);
        fs::makedirs(&plugin).unwrap();
        fs::put(&path::join(&plugin, "plugin.json"), b"{}", 0o644).unwrap();
        let keep = path::join_all(&[master, "config", "plugins", "theirs"]);
        fs::makedirs(&keep).unwrap();
        let cfg = path::join_all(&[master, "config", "config.json"]);
        fs::put(&cfg, br#"{"plugins": {"cca-review": {"enabled": true}, "theirs": {"enabled": false}}, "x": 1}"#, 0o600).unwrap();
        assert_eq!(forget_agy(master), Ok(true));
        assert!(!path::lexists(&plugin) && path::isdir(&keep));
        let left = json::loads(&String::from_utf8(std::fs::read(&cfg).unwrap()).unwrap()).unwrap();
        assert_eq!(json::dumps(&left, json::LINE), r#"{"plugins": {"theirs": {"enabled": false}}, "x": 1}"#);
        assert_eq!(fs::mode_of(&cfg).unwrap() & 0o777, 0o600, "权限照旧");
        assert_eq!(forget_agy(master), Ok(false), "没有了：什么都不改");
        // 只有这一项：plugins 一起去掉
        fs::put(&cfg, br#"{"plugins": {"cca-review": {"enabled": true}}}"#, 0o600).unwrap();
        assert_eq!(forget_agy(master), Ok(true));
        assert_eq!(String::from_utf8(std::fs::read(&cfg).unwrap()).unwrap().trim(), "{}");
        // 不是 JSON 的不碰
        fs::put(&cfg, b"{oops", 0o600).unwrap();
        assert_eq!(forget_agy(master), Ok(false));
        assert_eq!(std::fs::read(&cfg).unwrap(), b"{oops");
        // 插件目录是链接：只删链接，链到的留着
        let elsewhere = path::join(master, "elsewhere");
        fs::makedirs(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, &plugin).unwrap();
        assert_eq!(forget_agy(master), Ok(true));
        assert!(!path::lexists(&plugin) && path::isdir(&elsewhere));
        let _ = std::fs::remove_dir_all(master);
    }

    fn d(s: &str) -> Dict {
        json::loads(s).unwrap().as_dict().unwrap()
    }

    /// 两种工具的钩子给的（照 Codex 0.179、agy 1.6.1 实测的样子）认成同一种说法
    #[test]
    fn what_the_hooks_say() {
        let line = |q: Option<Dict>| q.map(|q| json::dumps(&V::Dict(q), json::LINE)).unwrap_or_default();
        let codex = d(
            r#"{"session_id":"s","transcript_path":"/c/rollout-x.jsonl","cwd":"/w","hook_event_name":"UserPromptSubmit","model":"gpt-6.3-astra","prompt":"+评审 接着改"}"#,
        );
        assert_eq!(
            line(ask_of("codex", "UserPromptSubmit", &codex, "")),
            r#"{"v": 1, "op": "hook", "tool": "codex", "event": "prompt", "transcript": "/c/rollout-x.jsonl", "model": "gpt-6.3-astra", "prompt": "+评审 接着改"}"#
        );
        let stop = line(ask_of("codex", "Stop", &d(r#"{"transcript_path":"/c/r.jsonl","last_assistant_message":"好了"}"#), ""));
        assert!(
            stop.ends_with(r#""event": "stop", "transcript": "/c/r.jsonl", "model": "", "done": true, "shows": true}"#),
            "{stop}"
        );
        let used = d(r#"{"transcript_path":"/c/r.jsonl","model":"gpt-6.3-astra","tool_name":"Bash","tool_response":"x"}"#);
        assert_eq!(
            line(ask_of("codex", "PostToolUse", &used, "")),
            r#"{"v": 1, "op": "hook", "tool": "codex", "event": "call", "transcript": "/c/r.jsonl", "model": "gpt-6.3-astra"}"#
        );
        let agy = |n: i64, input: &str| {
            d(&format!(
                r#"{{"conversationId":"c","transcriptPath":"/g/brain/c/.system_generated/logs/transcript_full.jsonl","invocationNum":{n},"lastUserInput":"{input}","modelName":"gemini-4-carbon"}}"#
            ))
        };
        let first = line(ask_of("agy", "PreInvocation", &agy(0, "+评审 再看看"), ""));
        assert!(first.contains(r#""event": "prompt""#) && first.ends_with(r#""prompt": "+评审 再看看"}"#), "{first}");
        let later = line(ask_of("agy", "PreInvocation", &agy(3, "+评审 再看看"), ""));
        assert!(later.contains(r#""event": "call""#) && !later.contains("prompt"), "{later}");
        for (reason, done) in [("NO_TOOL_CALL", true), ("USER_CANCELED", false), ("ERROR", false)] {
            let q = ask_of("agy", "Stop", &d(&format!(r#"{{"terminationReason":"{reason}","transcriptPath":"/t"}}"#)), "").unwrap();
            assert_eq!(
                (q.get("done").and_then(|v| v.as_bool()), q.get("shows").and_then(|v| v.as_bool())),
                (Some(done), Some(false))
            );
        }
        assert!(ask_of("claude", "Stop", &codex, "").is_none() && ask_of("agy", "SessionStart", &codex, "").is_none());
        // agy 的子代理、会话里的命令另起的 agy 也起钩子：不报；自己就是头的（用户开的对话、`/btw` 的）照报
        for (root, outer, told) in
            [("c", "", true), ("", "", true), ("c", "c", true), ("p", "", false), ("c", "p", false), ("", "p", false)]
        {
            let q = agy(0, "改");
            q.set("rootConversationId", root);
            let asked = AGY_EVENTS.map(|e| ask_of("agy", e, &q, outer).is_some());
            assert_eq!(asked, [told; 2], "{root} {outer}");
        }
        assert!(ask_of("codex", "Stop", &codex, "p").is_some(), "agy 的会话里起的 Codex：照它自己的会话");
    }

    /// 回来的照工具写：Codex 的 systemMessage、additionalContext（Stop 的没有），agy 的 errorMessage、systemMessage
    #[test]
    fn what_goes_back() {
        let line = |o: Option<Dict>| o.map(|o| json::dumps(&V::Dict(o), json::LINE));
        let both = d(r#"{"busy": false, "show": "评审说有问题", "model": "意见"}"#);
        assert_eq!(
            line(answer("codex", "UserPromptSubmit", &both)).unwrap(),
            r#"{"systemMessage": "评审说有问题", "hookSpecificOutput": {"hookEventName": "UserPromptSubmit", "additionalContext": "意见"}}"#
        );
        assert_eq!(
            line(answer("codex", "PostToolUse", &both)).unwrap(),
            r#"{"systemMessage": "评审说有问题", "hookSpecificOutput": {"hookEventName": "PostToolUse", "additionalContext": "意见"}}"#
        );
        assert_eq!(line(answer("codex", "Stop", &both)).unwrap(), r#"{"systemMessage": "评审说有问题"}"#);
        assert_eq!(
            line(answer("agy", "PreInvocation", &both)).unwrap(),
            r#"{"injectSteps": [{"systemMessage": {"systemMessage": "意见"}}, {"errorMessage": {"userMessage": "评审说有问题"}}], "terminationBehavior": ""}"#
        );
        let none = d(r#"{"busy": true, "show": " ", "model": ""}"#);
        for (tool, event) in CODEX_EVENTS.iter().map(|(e, _)| ("codex", *e)).chain(AGY_EVENTS.map(|e| ("agy", e))) {
            assert_eq!(line(answer(tool, event, &none)), None, "{tool} {event}");
        }
        assert_eq!(line(answer("agy", "Stop", &both)), None);
    }

    /// 命令先看环境；全局插件的两个文件
    #[test]
    fn the_command_and_the_plugin() {
        let cmd = command("agy", "PreInvocation");
        assert!(cmd.starts_with("[ -n \"${CCA_REVIEW_SOCK:-}\" ] || exit 0; "), "{cmd}");
        assert!(cmd.contains("review-hook 'agy' 'PreInvocation'") || cmd.contains("review-hook agy PreInvocation"), "{cmd}");
        assert!(cmd.contains("_review-hook"), "{cmd}");
    }

    /// 交给 Codex 的三个钩子：命令、键、信任记录对得上
    #[test]
    fn codex_hooks_carry_their_trust() {
        let arg = codex_hooks_arg();
        assert!(arg.starts_with("hooks={UserPromptSubmit=[{hooks=[{type=\"command\",command=\"") && arg.ends_with("}}}"), "{arg}");
        for (event, label) in [("UserPromptSubmit", "user_prompt_submit"), ("PostToolUse", "post_tool_use"), ("Stop", "stop")] {
            let cmd = command("codex", event);
            assert!(arg.contains(&format!("{event}=[{{hooks=[{{type=\"command\",command={}}}]}}],", toml_str(&cmd))), "{arg}");
            let key =
                format!("\"/<session-flags>/config.toml:{label}:0:0\"={{trusted_hash=\"{}\"}}", codex_trust_hash(label, &cmd));
            assert!(arg.contains(&key), "{arg}");
        }
    }

    #[test]
    fn codex_trust_hashes_match_codex() {
        // 2026-12-10 离线试时 Codex 0.175.0 自己写下的三个 trusted_hash（在「Hooks need review」上选「Trust all and continue」）。那时候给它的
        // 是多账号协作（2027-01 去掉了）的三个钩子，路径是随便定的：算法和命令写什么没有关系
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
}
