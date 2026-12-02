//! `codex-statusline 账号目录名 cca 的进程号`：cca 启动的 Codex 会话的底栏（docs/dev/cost.md「状态栏里的本次金额」）。Codex 0.172 的
//! 实验功能「自定义状态栏」把整条底栏交给一个 MCP 服务画：codex.rs 的 `codex_launch_args` 经 -c 打开它（`CODEX_PROVIDER`），注册
//! 这个子命令当服务（`mcp_servers.cca_status`，`omit_tools_from` 三种都去掉：模型看不到它），选它当底栏。
//!
//! 走的是一行一条的 JSON-RPC（MCP 的 stdio）：`tools/list` 报一个带 statusline 入口的工具，Codex 每秒 `resources/read` 那个 URI 一次，
//! 带着显示的那个对话的快照（`_meta` 的 `com.openai/codex-statusline-state`：对话 id、上下文、5 小时 / 每周的额度……），回一棵 UI 树。一次读要在 1 秒内回，出错、超时 Codex 就不再读（退回它自己的底栏：cca 照旧带着 `tui.status_line`）。
//!
//! 只写 cca 的那一段（`fmt::segment_with`，和 Claude Code 状态栏里的一样：「本次 $0.42 · 上下文 81K/475K 15% · 5h 32% · 周 41%」；
//! 用户在 /statusline 选的几项不写，维护者要的）。本次金额照
//! meter/codex.rs 的 `tally` 算（读会话记录，和 notify 的同一份），放在另一个线程里：第一次读一个很长的续接会话也不会让读超时。

use super::codex::tally;
use crate::cmd::arity;
use crate::cmd::cost::fmt::{self, Ctx};
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::R;
use crate::{dict, list};
use std::io::{BufRead, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// 底栏那个资源的 URI、工具名（`tui.status_line_provider` 的 tool）
pub const URI: &str = "ui://cca/footer";
pub const TOOL: &str = "statusline";
/// 本次金额最多隔这么久算一次
const TALLY_EVERY: Duration = Duration::from_millis(1000);
/// 快照的一行最多这么长（Codex 的 UI 树上限 64 KiB，快照小得多）
const LINE_MAX: usize = 1 << 20;

/// 算本次金额的线程和读的那边共用的：要算的对话、算到的金额
#[derive(Default)]
struct Shared {
    thread: Option<String>,
    usd: Option<f64>,
}

/// `cca-core codex-statusline 账号目录名 进程号`（Codex 起它，stdin、stdout 是 MCP）
pub fn cmd_codex_statusline(args: &[String]) -> R<()> {
    arity("cmd_codex_statusline", args, 2, 2)?;
    let shared = Arc::new(Mutex::new(Shared::default()));
    if let Some(pid) = args[1].parse::<i64>().ok().filter(|p| *p > 1) {
        let (id, sh) = (args[0].clone(), shared.clone());
        std::thread::spawn(move || loop {
            let thread = sh.lock().ok().and_then(|s| s.thread.clone());
            if let Some(t) = thread {
                let usd = tally(&id, pid, &t, false);
                if let Ok(mut s) = sh.lock() {
                    s.usd = usd;
                }
            }
            std::thread::sleep(TALLY_EVERY);
        });
    }
    let stdin = std::io::stdin();
    let mut out = std::io::stdout();
    let mut buf = Vec::new();
    loop {
        buf.clear();
        match stdin.lock().take_line(&mut buf) {
            Ok(0) | Err(_) => return Ok(()),
            Ok(_) => {}
        }
        let Some(reply) = answer(&buf, &shared) else { continue };
        if writeln!(out, "{reply}").and_then(|_| out.flush()).is_err() {
            return Ok(());
        }
    }
}

/// 读一行（最多 LINE_MAX，多的丢掉）
trait TakeLine {
    fn take_line(&mut self, buf: &mut Vec<u8>) -> std::io::Result<usize>;
}

impl<B: BufRead> TakeLine for B {
    fn take_line(&mut self, buf: &mut Vec<u8>) -> std::io::Result<usize> {
        let n = self.read_until(b'\n', buf)?;
        buf.truncate(LINE_MAX);
        Ok(n)
    }
}

/// 一条请求的回答（一行 JSON）；通知（没有 id 的）、空行是 None
fn answer(line: &[u8], shared: &Mutex<Shared>) -> Option<String> {
    let text = String::from_utf8_lossy(line);
    if text.trim().is_empty() {
        return None;
    }
    let reply = dict! { "jsonrpc" => "2.0", "id" => V::None };
    let req = match json::loads(text.trim()).ok().and_then(|v| v.as_dict()) {
        Some(r) => r,
        None => {
            reply.set("error", dict! { "code" => -32700_i64, "message" => "Parse error" });
            return Some(json::dumps(&V::Dict(reply), json::LINE));
        }
    };
    let id = req.get("id")?;
    reply.set("id", id);
    let method = req.str("method").unwrap_or_default();
    let params = req.dict("params").unwrap_or_default();
    match respond(&method, &params, shared) {
        Some(r) => reply.set("result", r),
        None => reply.set("error", dict! { "code" => -32601_i64, "message" => "Method not found" }),
    }
    Some(json::dumps(&V::Dict(reply), json::LINE))
}

/// 工具（带 statusline 入口；标题是 /statusline 里选的时候看到的名字）
fn tool() -> Dict {
    let entry = dict! { "type" => "statusline", "resourceUri" => URI };
    dict! {
        "name" => TOOL,
        "title" => "cca",
        "description" => "cca: this run's spend, context and usage limits in the Codex footer.",
        "inputSchema" => dict! { "type" => "object", "properties" => Dict::new() },
        "_meta" => dict! { "openai/ui" => dict! { "entrypoints" => list![entry] } },
    }
}

fn respond(method: &str, params: &Dict, shared: &Mutex<Shared>) -> Option<V> {
    let r: Dict = match method {
        "initialize" => dict! {
            "protocolVersion" => params.str("protocolVersion").map_or_else(|| "2025-06-18".to_string(), |v| v.to_string()),
            "capabilities" => dict! { "tools" => Dict::new(), "resources" => Dict::new() },
            "serverInfo" => dict! { "name" => "cca", "version" => env!("CARGO_PKG_VERSION") },
        },
        "ping" => Dict::new(),
        "tools/list" => dict! { "tools" => list![tool()] },
        "tools/call" => {
            dict! { "content" => list![dict! { "type" => "text", "text" => "cca draws the Codex footer; nothing to do." }] }
        }
        "resources/list" => {
            dict! { "resources" => list![dict! { "name" => "footer", "uri" => URI, "mimeType" => "application/json" }] }
        }
        "resources/templates/list" => dict! { "resourceTemplates" => List::new() },
        "resources/read" => {
            let state = params.dict("_meta").and_then(|m| m.dict("com.openai/codex-statusline-state")).unwrap_or_default();
            let usd = {
                let mut s = shared.lock().ok()?;
                let thread = state.dict("thread").and_then(|t| t.str("id")).map(|t| t.to_string()).filter(|t| !t.is_empty());
                if thread.is_some() && thread != s.thread {
                    s.thread = thread;
                }
                s.usd
            };
            let tree = render(&state, usd);
            dict! { "contents" => list![dict! { "uri" => URI, "mimeType" => "application/json", "text" => json::dumps(&tree, json::LINE) }] }
        }
        _ => return None,
    };
    Some(V::Dict(r))
}

/// 底栏只写 cca 那一段（`fmt::segment_with`，和 Claude Code 状态栏里的一样）：用户在 /statusline 选的几项不写（维护者要的：只留这一段）；
/// 什么都没有时是 null（Codex 清空底栏）
pub fn render(state: &Dict, usd: Option<f64>) -> V {
    let ctx = state.dict("thread").and_then(|t| t.dict("usage")).and_then(|u| u.dict("context"));
    let num = |k: &str| ctx.as_ref().and_then(|d| super::live::num(d, k)).filter(|x| *x >= 0.0);
    let ctx_text = match (num("used_tokens"), num("context_window_size").filter(|w| *w >= 1.0)) {
        (Some(used), Some(window)) if used > 0.0 => {
            let c = Ctx { used: used as i64, window: window as i64 };
            Some(match num("used_percentage") {
                Some(p) => fmt::context_at(&c, p),
                None => fmt::context(&c),
            })
        }
        _ => None,
    };
    let (five, week) = limits(state);
    let ours = fmt::segment_with(usd, ctx_text, five, week);
    if ours.is_empty() {
        return V::None;
    }
    V::Dict(dict! { "type" => "text", "props" => dict! { "color" => "status-usage" }, "children" => list![ours] })
}

/// 5 小时、每周的额度用了百分之几（account.rate_limits：Codex 的那一份，limit_id 是 codex 的，没有就第一份；按窗口长短认哪个是
/// 5 小时、哪个是每周，不知道窗口时 primary 是 5 小时、secondary 是每周）。没有 ChatGPT 的额度（API key 登录的、还没取到）时没有
pub fn limits(state: &Dict) -> (Option<f64>, Option<f64>) {
    let all = state.dict("account").and_then(|a| a.list("rate_limits")).map(|l| l.items()).unwrap_or_default();
    let all: Vec<Dict> = all.iter().filter_map(|v| v.as_dict()).collect();
    let Some(l) = all.iter().find(|l| l.str("limit_id").as_deref() == Some("codex")).or(all.first()) else { return (None, None) };
    let (mut five, mut week) = (None, None);
    for (k, fallback_week) in [("primary_limit", false), ("secondary_limit", true)] {
        let Some(w) = l.dict(k) else { continue };
        let Some(used) = super::live::num(&w, "used_percent") else { continue };
        let is_week = match super::live::num(&w, "window_minutes") {
            Some(m) => m > 24.0 * 60.0,
            None => fallback_week,
        };
        let slot = if is_week { &mut week } else { &mut five };
        if slot.is_none() {
            *slot = Some(used);
        }
    }
    (five, week)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn state(j: &str) -> Dict {
        json::loads(j).unwrap().as_dict().unwrap()
    }

    fn text(v: &V) -> String {
        v.as_dict().unwrap().list("children").unwrap().at(0).as_str().unwrap().to_string()
    }

    #[test]
    fn footer() {
        // 0.172.0 真给的快照（离线跑的：没有 ChatGPT 的额度）：用户选的几项不写
        let s = state(
            r#"{"account":{"rate_limits":[]},"app":{"cli_version":"0.172.0","display_mode":"standard"},
            "config":{"statusline_items":["model-with-reasoning","current-dir","thread-name"]},
            "thread":{"id":"t1","name":"hello","agent":{"state":"ready"},"model":{"display_name":"GPT-6.2-Sol","id":"gpt-6.2-sol","provider":"fake"},
            "workspace":{"cwd":"/Users/me/proj"},"usage":{"context":{"context_window_size":475000,"used_tokens":81000,"used_percentage":15}}}}"#,
        );
        assert_eq!(text(&render(&s, Some(0.42))), "本次 $0.42 · 上下文 81K/475K 15%");
        // 还没回复过（used_tokens 是 0）不写上下文；还没算出金额、什么都没有时清空底栏
        let s2 = state(r#"{"thread":{"id":"t","usage":{"context":{"context_window_size":475000,"used_tokens":0}}}}"#);
        assert_eq!(text(&render(&s2, Some(0.0))), "本次 $0");
        assert!(matches!(render(&s2, None), V::None));
        assert!(matches!(render(&state("{}"), None), V::None));
    }

    #[test]
    fn rate_limits() {
        let s = state(
            r#"{"account":{"rate_limits":[{"limit_id":"other","primary_limit":{"used_percent":90,"window_minutes":300}},
            {"limit_id":"codex","primary_limit":{"used_percent":31.6,"window_minutes":300},"secondary_limit":{"used_percent":41,"window_minutes":10080}}]}}"#,
        );
        assert_eq!(limits(&s), (Some(31.6), Some(41.0)));
        assert_eq!(text(&render(&s, Some(1.0))), "本次 $1.00 · 5h 32% · 周 41%");
        // 只有每周的（窗口说了算）、不知道窗口时照 primary / secondary
        let s =
            state(r#"{"account":{"rate_limits":[{"limit_id":"x","primary_limit":{"used_percent":7,"window_minutes":10080}}]}}"#);
        assert_eq!(limits(&s), (None, Some(7.0)));
        let s = state(
            r#"{"account":{"rate_limits":[{"limit_id":"x","primary_limit":{"used_percent":1},"secondary_limit":{"used_percent":2}}]}}"#,
        );
        assert_eq!(limits(&s), (Some(1.0), Some(2.0)));
    }

    #[test]
    fn protocol() {
        let sh = Mutex::new(Shared::default());
        assert!(answer(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#, &sh).is_none());
        let r =
            json::loads(&answer(br#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#, &sh).unwrap()).unwrap().as_dict().unwrap();
        let t = r.dict("result").unwrap().list("tools").unwrap().at(0).as_dict().unwrap();
        assert_eq!(t.str("name").as_deref(), Some(TOOL));
        let e = json::loads(&answer(br#"{"jsonrpc":"2.0","id":2,"method":"nope"}"#, &sh).unwrap()).unwrap().as_dict().unwrap();
        assert_eq!(e.dict("error").unwrap().at("code").as_int(), Some(-32601));
        let read = br#"{"jsonrpc":"2.0","id":3,"method":"resources/read","params":{"uri":"ui://cca/footer","_meta":{"com.openai/codex-statusline-state":{"thread":{"id":"th-9","usage":{"context":{"context_window_size":400000,"used_tokens":100000,"used_percentage":22}}}}}}}"#;
        let r = json::loads(&answer(read, &sh).unwrap()).unwrap().as_dict().unwrap();
        let c = r.dict("result").unwrap().list("contents").unwrap().at(0).as_dict().unwrap();
        assert_eq!(c.str("uri").as_deref(), Some(URI));
        assert!(c.str("text").unwrap().contains("上下文 100K/400K 22%"));
        assert_eq!(sh.lock().unwrap().thread.as_deref(), Some("th-9"));
    }
}
