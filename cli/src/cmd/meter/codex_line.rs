//! `codex-statusline 账号目录名 cca 的进程号`：cca 启动的 Codex 会话的底栏（docs/dev/cost.md「状态栏里的本次金额」）。Codex 0.172 的
//! 实验功能「自定义状态栏」把整条底栏交给一个 MCP 服务画：codex.rs 的 `codex_launch_args` 经 -c 打开它（`CODEX_PROVIDER`），注册
//! 这个子命令当服务（`mcp_servers.cca_status`，`omit_tools_from` 三种都去掉：模型看不到它），选它当底栏。
//!
//! 走的是一行一条的 JSON-RPC（MCP 的 stdio）：`tools/list` 报一个带 statusline 入口的工具，Codex 每秒 `resources/read` 那个 URI 一次，
//! 带着显示的那个对话的快照（`_meta` 的 `com.openai/codex-statusline-state`：对话 id、上下文、5 小时 / 每周的额度……），回一棵 UI 树。一次读要在 1 秒内回，出错、超时 Codex 就不再读（退回它自己的底栏：cca 照旧带着 `tui.status_line`）。
//!
//! 只写 cca 的那一段（`fmt::segment_with`，和 Claude Code 状态栏里的一样：「本次 $0.42 · 上下文 81K/475K 15% · 5h 32% · 周 41%」；
//! 用户在 /statusline 选的几项不写，维护者要的；账号的模型检测是疑似降智时最前面加一句提醒，开着并行评审的后面接上评审的那一段，`render`）。
//! 本次金额照 meter/codex.rs 的 `tally` 算（读会话记录，和 notify 的同一份），放在另一个线程里：第一次读一个很长的续接会话也不会让读超时。

use super::codex::tally;
use crate::cmd::arity;
use crate::cmd::cost::fmt::{self, Ctx};
use crate::cmd::fingerprint::report;
use crate::core::base::CFG;
use crate::core::tool::codex;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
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

/// 算本次金额的线程和读的那边共用的：要算的对话、算到的金额、模型检测的提醒
#[derive(Default)]
struct Shared {
    thread: Option<String>,
    usd: Option<f64>,
    /// 账号的模型检测是疑似降智时的提醒（meter.rs 的 `suspect_of`）
    note: Option<String>,
    /// 并行评审的那一段和要不要留意（review.rs 的 `session_line`）
    review: Option<(String, bool)>,
}

/// 一个文件的样子（修改时间、大小）：没变就不重读
type Stamp = Option<(std::time::SystemTime, u64)>;

fn stamp(p: &str) -> Stamp {
    std::fs::metadata(p).ok().and_then(|m| Some((m.modified().ok()?, m.len())))
}

/// 模型检测的提醒：账号目录的 fingerprint.json、config.json（阈值）都没变时不重读（底栏每秒读一次，一份检测结果有几十 KB）
#[derive(Default)]
struct Watch {
    seen: Option<(Stamp, Stamp)>,
    note: Option<String>,
}

impl Watch {
    fn note(&mut self, dir: &str) -> Option<String> {
        let now = (stamp(&path::join(dir, report::FILE)), stamp(&CFG));
        if self.seen.as_ref() != Some(&now) {
            self.note = super::suspect_of(codex(), dir);
            self.seen = Some(now);
        }
        self.note.clone()
    }
}

/// `cca-core codex-statusline 账号目录名 进程号`（Codex 起它，stdin、stdout 是 MCP）
pub fn cmd_codex_statusline(args: &[String]) -> R<()> {
    arity("cmd_codex_statusline", args, 2, 2)?;
    let pid = args[1].parse::<i64>().ok().filter(|p| *p > 1);
    let (id, dir) = (args[0].clone(), codex().account_dir(&args[0]));
    // 模型检测的提醒先读一次：第一次画底栏就有；之后算本次的线程每秒看一眼，文件变了才重读
    let mut fp = Watch::default();
    let note = dir.as_deref().and_then(|d| fp.note(d));
    let shared = Arc::new(Mutex::new(Shared { note, ..Shared::default() }));
    let sh = shared.clone();
    std::thread::spawn(move || loop {
        let note = dir.as_deref().and_then(|d| fp.note(d));
        let review = pid.and_then(|p| crate::cmd::review::session_line(codex(), p));
        let thread = sh.lock().ok().and_then(|s| s.thread.clone());
        // 本次金额：进程号对得上这次运行、知道是哪个对话时才算
        let usd = match (pid, thread) {
            (Some(pid), Some(t)) => Some(tally(&id, pid, &t, false)),
            _ => None,
        };
        if let Ok(mut s) = sh.lock() {
            (s.note, s.review) = (note, review);
            if let Some(usd) = usd {
                s.usd = usd;
            }
        }
        std::thread::sleep(TALLY_EVERY);
    });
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
            let (usd, note, review) = {
                let mut s = shared.lock().ok()?;
                let thread = state.dict("thread").and_then(|t| t.str("id")).map(|t| t.to_string()).filter(|t| !t.is_empty());
                if thread.is_some() && thread != s.thread {
                    s.thread = thread;
                }
                (s.usd, s.note.clone(), s.review.clone())
            };
            let tree = render(&state, usd, note.as_deref(), review.as_ref());
            dict! { "contents" => list![dict! { "uri" => URI, "mimeType" => "application/json", "text" => json::dumps(&tree, json::LINE) }] }
        }
        _ => return None,
    };
    Some(V::Dict(r))
}

/// 认得具名颜色（`red` 这些）的最早的版本：0.173.0、0.174.0 的程序里带的协议（`create-statusline` 技能）列着它们；0.172.0 的没核实过
/// （树里有一样它不认的，整个底栏就不画了：协议说先看 app.cli_version 再用新东西）
const NAMED_COLORS_SINCE: &str = "0.173.0";

/// 画底栏的 Codex 认得具名颜色（快照的 app.cli_version 不早于 NAMED_COLORS_SINCE；认不出版本的当不认得）
fn named_colors(state: &Dict) -> bool {
    use crate::cmd::gui::ver_key;
    let v = state.dict("app").and_then(|a| a.str("cli_version")).map(|v| v.to_string()).unwrap_or_default();
    matches!((ver_key(&v), ver_key(NAMED_COLORS_SINCE)), (Some(a), Some(b)) if a >= b)
}

/// 底栏只写 cca 那一段（`fmt::segment_with`，和 Claude Code 状态栏里的一样）：用户在 /statusline 选的几项不写（维护者要的：只留这一段）；
/// 什么都没有时是 null（Codex 清空底栏）。note 是模型检测的提醒（疑似降智时有，`Shared::note`）：放在最前面，认得具名颜色的 Codex 上是
/// 红的（一行里两段，中间隔一格），别的和那一段同一个颜色；review 是并行评审的那一段（`Shared::review`）：接在最后，要留意的在认得具名
/// 颜色的 Codex 上是黄的。都没有时和以前一样
pub fn render(state: &Dict, usd: Option<f64>, note: Option<&str>, review: Option<&(String, bool)>) -> V {
    let base = render_usage(state, usd, note);
    let Some((r, warn)) = review else { return base };
    let named = named_colors(state);
    let color = if *warn && named { "yellow" } else { "status-usage" };
    let text =
        |color: &str, s: String| V::Dict(dict! { "type" => "text", "props" => dict! { "color" => color }, "children" => list![s] });
    match base {
        V::None => text(color, r.clone()),
        V::Dict(d) if named && d.str("type").as_deref() == Some("row") => {
            if let Some(kids) = d.list("children") {
                kids.push(text(color, format!("· {r}")));
            }
            V::Dict(d)
        }
        b if named => V::Dict(dict! {
            "type" => "row", "props" => dict! { "gap" => 1 }, "children" => list![b, text(color, format!("· {r}"))],
        }),
        // 不认得具名颜色的：一段字，接在后面
        V::Dict(d) => {
            let was = d.list("children").and_then(|c| c.items().first().and_then(|s| s.as_str().map(str::to_string)));
            text("status-usage", format!("{} · {r}", was.unwrap_or_default()))
        }
        other => other,
    }
}

/// 不算评审的那一段的
fn render_usage(state: &Dict, usd: Option<f64>, note: Option<&str>) -> V {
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
    let text =
        |color: &str, s: String| V::Dict(dict! { "type" => "text", "props" => dict! { "color" => color }, "children" => list![s] });
    match note {
        None if ours.is_empty() => V::None,
        None => text("status-usage", ours),
        Some(n) if named_colors(state) && ours.is_empty() => text("red", n.to_string()),
        Some(n) if named_colors(state) => V::Dict(dict! {
            "type" => "row", "props" => dict! { "gap" => 1 },
            "children" => list![text("red", n.to_string()), text("status-usage", format!("· {ours}"))],
        }),
        Some(n) => text("status-usage", fmt::with_note(Some(n), &ours, false)),
    }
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
        assert_eq!(text(&render(&s, Some(0.42), None, None)), "本次 $0.42 · 上下文 81K/475K 15%");
        // 还没回复过（used_tokens 是 0）不写上下文；还没算出金额、什么都没有时清空底栏
        let s2 = state(r#"{"thread":{"id":"t","usage":{"context":{"context_window_size":475000,"used_tokens":0}}}}"#);
        assert_eq!(text(&render(&s2, Some(0.0), None, None)), "本次 $0");
        assert!(matches!(render(&s2, None, None, None), V::None));
        assert!(matches!(render(&state("{}"), None, None, None), V::None));
    }

    /// 模型检测是疑似降智：提醒在最前面。认得具名颜色的 Codex（0.173 起）上是红的、和那一段分成一行里的两段；0.172 和认不出的版本上
    /// 和那一段同一个颜色（不用它可能不认的东西）
    #[test]
    fn footer_with_a_suspect_note() {
        let at = |v: &str| {
            state(&format!(
                r#"{{"app":{{"cli_version":"{v}"}},"thread":{{"id":"t","usage":{{"context":{{"context_window_size":400000,"used_tokens":100000,"used_percentage":22}}}}}}}}"#
            ))
        };
        let note = Some("Astra 疑似降智");
        let tree = render(&at("0.174.0"), Some(1.0), note, None);
        let row = tree.as_dict().unwrap();
        assert_eq!(row.str("type").as_deref(), Some("row"));
        assert_eq!(row.dict("props").unwrap().get("gap").and_then(|g| g.as_int()), Some(1));
        let kids = row.list("children").unwrap();
        let color = |v: &V| v.as_dict().unwrap().dict("props").unwrap().str("color").map(|c| c.to_string());
        assert_eq!((color(&kids.at(0)).as_deref(), text(&kids.at(0)).as_str()), (Some("red"), "Astra 疑似降智"));
        assert_eq!(
            (color(&kids.at(1)).as_deref(), text(&kids.at(1)).as_str()),
            (Some("status-usage"), "· 本次 $1.00 · 上下文 100K/400K 22%")
        );
        // 只有提醒（还没有金额、上下文）：一段红的
        let alone = render(&state(r#"{"app":{"cli_version":"0.173.0"}}"#), None, note, None);
        assert_eq!((color(&alone).as_deref(), text(&alone).as_str()), (Some("red"), "Astra 疑似降智"));
        for v in ["0.172.0", "0.172.1", "0.173.0-alpha.2", ""] {
            let t = render(&at(v), Some(1.0), note, None);
            assert_eq!(color(&t).as_deref(), Some("status-usage"), "{v}");
            assert_eq!(text(&t), "Astra 疑似降智 · 本次 $1.00 · 上下文 100K/400K 22%", "{v}");
        }
        assert_eq!(text(&render(&state("{}"), None, note, None)), "Astra 疑似降智");
        // 没有提醒：和以前一样
        assert_eq!(text(&render(&at("0.174.0"), Some(1.0), None, None)), "本次 $1.00 · 上下文 100K/400K 22%");
    }

    /// 开着并行评审：评审的那一段接在最后，要留意的在认得具名颜色的 Codex 上是黄的；不认得的接在同一段字后面
    #[test]
    fn footer_with_the_review() {
        let at = |v: &str| {
            state(&format!(
                r#"{{"app":{{"cli_version":"{v}"}},"thread":{{"id":"t","usage":{{"context":{{"context_window_size":400000,"used_tokens":100000,"used_percentage":22}}}}}}}}"#
            ))
        };
        let color = |v: &V| v.as_dict().unwrap().dict("props").unwrap().str("color").map(|c| c.to_string());
        let warn = ("评审 opus high · a · 上一轮有问题 · 开头写 +评审 交给 ChatGPT".to_string(), true);
        let calm = ("评审 opus high · a · 上一轮没问题".to_string(), false);
        let tree = render(&at("0.174.0"), Some(1.0), None, Some(&warn));
        let kids = tree.as_dict().unwrap().list("children").unwrap();
        assert_eq!(
            (color(&kids.at(0)).as_deref(), text(&kids.at(0)).as_str()),
            (Some("status-usage"), "本次 $1.00 · 上下文 100K/400K 22%")
        );
        assert_eq!((color(&kids.at(1)).as_deref(), text(&kids.at(1))), (Some("yellow"), format!("· {}", warn.0)));
        // 和模型检测的提醒一起：一行里三段
        let three = render(&at("0.174.0"), Some(1.0), Some("Astra 疑似降智"), Some(&calm));
        let kids = three.as_dict().unwrap().list("children").unwrap();
        assert_eq!(kids.len(), 3);
        assert_eq!((color(&kids.at(2)).as_deref(), text(&kids.at(2))), (Some("status-usage"), format!("· {}", calm.0)));
        // 只有评审的那一段
        let alone = render(&state(r#"{"app":{"cli_version":"0.174.0"}}"#), None, None, Some(&warn));
        assert_eq!((color(&alone).as_deref(), text(&alone)), (Some("yellow"), warn.0.clone()));
        // 0.172：一段字，同一个颜色
        let old = render(&at("0.172.0"), Some(1.0), None, Some(&warn));
        assert_eq!(
            (color(&old).as_deref(), text(&old)),
            (Some("status-usage"), format!("本次 $1.00 · 上下文 100K/400K 22% · {}", warn.0))
        );
    }

    /// 底栏里的提醒跟着账号目录的 fingerprint.json：没有时没有，检测完了（文件变了）重读，照现在的阈值说
    #[test]
    fn suspect_note_follows_the_file() {
        let dir = std::env::temp_dir().join(format!("cca-fpwatch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.to_str().unwrap();
        let fp = |verdict: &str, share: &str| {
            format!(
                r#"{{"models": [{{"series": "astra", "label": "Astra", "verdict": "{verdict}", "share": {share}, "alt": {{"like": "Terra", "p": 0.5, "dir": "lower", "top": {{"id": "t", "name": "t", "p": 0.4}}}}}}]}}"#
            )
        };
        let mut w = Watch::default();
        assert_eq!(w.note(d), None);
        std::fs::write(dir.join(report::FILE), fp("downgraded", "0.31")).unwrap();
        assert_eq!(w.note(d).as_deref(), Some("Astra 疑似降智"));
        assert_eq!(w.note(d).as_deref(), Some("Astra 疑似降智"), "没变：照记着的");
        std::fs::write(dir.join(report::FILE), fp("ok", "0.931")).unwrap();
        assert_eq!(w.note(d), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn rate_limits() {
        let s = state(
            r#"{"account":{"rate_limits":[{"limit_id":"other","primary_limit":{"used_percent":90,"window_minutes":300}},
            {"limit_id":"codex","primary_limit":{"used_percent":31.6,"window_minutes":300},"secondary_limit":{"used_percent":41,"window_minutes":10080}}]}}"#,
        );
        assert_eq!(limits(&s), (Some(31.6), Some(41.0)));
        assert_eq!(text(&render(&s, Some(1.0), None, None)), "本次 $1.00 · 5h 32% · 周 41%");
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
