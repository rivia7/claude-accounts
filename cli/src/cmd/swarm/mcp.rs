//! 领队的 MCP 服务：`cca-core swarm-mcp 编号 封记`（cca 起领队时注入：Claude Code 的 `--mcp-config`、Codex 的 `-c mcp_servers.cca_swarm`，
//! `lead_args`）。stdin、stdout 是 MCP（一行一个 JSON-RPC 消息）。单线程：`swarm_wait` 停着等的时候照样回别的请求，领队按 Esc 发来的
//! 取消（`notifications/cancelled`）也收得到；stdin 关了就退出（Claude Code 的 `/mcp` 重连会再起一个：协作不跟着它结束）。
//!
//! 只认这次协作的领队：祖先进程里要有起领队的那个 cca（记录里的进程号、启动时间），记录要和参数里的封记对得上（`Swarm::seal`：
//! 用户圈定的账号、上限，模型改不了自己的启动参数）；不然每个工具都回为什么用不了。队员是分出去的（remote/spawn.rs），冒充不了。

use super::git;
use super::quota;
use super::reply::{self, Reply, Where};
use super::state::{self, Swarm, WorkerRec};
use crate::cmd::accounts::toml_str;
use crate::cmd::remote::local::{self, Asked, SwarmTag};
use crate::cmd::remote::pty::Size;
use crate::cmd::remote::spawn::{self, Spec};
use crate::cmd::remote::vt::{Class, Scanner, Seg};
use crate::cmd::remote::{ancestors, template};
use crate::cmd::session::proc_starts;
use crate::core::base::CCA_HOME;
use crate::core::model::acct_id;
use crate::core::tool::Tool;
use crate::dict;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::rand::uuid4;
use crate::py::time::{monotonic, time};
use crate::py::R;
use std::collections::HashMap;
use std::io::Write;

/// 注册成的 MCP 服务名（Claude Code 里工具叫 `mcp__cca_swarm__swarm_start` 这样）
pub const SERVER: &str = "cca_swarm";
/// 一行最长多少（多的丢掉）
const LINE_MAX: usize = 1 << 20;
/// 派的活最长多少（字节）
const TASK_MAX: usize = 32 << 10;
/// swarm_wait 默认、最多等多久（秒）。Claude Code 的调用超过 120 秒转成后台任务、做完时叫醒模型；Codex 照 `tool_timeout_sec`
const WAIT_DEFAULT: f64 = 900.0;
const WAIT_MAX: f64 = 3600.0;
/// Codex 等一次调用最多多久（秒）：比 swarm_wait 最长的长一点
const CODEX_TOOL_TIMEOUT: u32 = 3700;
/// 回复、改动分段读：默认、最多一次多少字
const READ_DEFAULT: usize = 12000;
const READ_MAX: usize = 50000;
/// 状态里带着回复的开头多少字
const HEAD: usize = 600;
/// swarm_peek 默认、最多几行
const PEEK_DEFAULT: usize = 40;
const PEEK_MAX: usize = 200;
/// 队员的会话起来时的窗口大小（有人接进去就照接的人的）
const WORKER_SIZE: Size = Size { cols: 120, rows: 40 };
/// Claude Code 认 StopFailure 的最早的版本（docs/dev/swarm.md「实测」：2.1.72 没有、2.1.100 有）
const STOP_FAILURE_SINCE: &str = "2.1.100";

/// 注入领队的参数（accounts.rs 的 `cmd_launch_args --swarm 编号:封记`）：Claude Code 是 `--mcp-config=`（要写成 `=`）加免确认的
/// `--allowedTools`，Codex 是几个 `-c`（它给服务的环境只有 HOME、PATH、TERM：CCA_HOME 要经 env 给；工具默认每次都要批准，
/// `default_tools_approval_mode` 改成不问；`tool_timeout_sec` 放宽到比 swarm_wait 长）。agy 不能当领队（`--settings` 不收
/// mcpServers：docs/dev/swarm.md「实测」），是空的
pub fn lead_args(tool: &str, id: &str, seal: &str) -> Vec<String> {
    let cmd = crate::cmd::meter::status_command("_swarm-mcp", "swarm-mcp", &[id.to_string(), seal.to_string()]);
    let home = CCA_HOME.to_string();
    match tool {
        "claude" => {
            let server = dict! {
                "type" => "stdio", "command" => "/bin/sh", "args" => crate::list!["-c", cmd.as_str()],
                "env" => dict! { "CCA_HOME" => home.as_str() }, "alwaysLoad" => true
            };
            let cfg = dict! { "mcpServers" => dict! { SERVER => server } };
            vec![format!("--mcp-config={}", json::dumps(&V::Dict(cfg), json::LINE)), format!("--allowedTools=mcp__{SERVER}__*")]
        }
        "codex" => {
            let s = format!("mcp_servers.{SERVER}");
            [
                format!("{s}.command=\"/bin/sh\""),
                format!("{s}.args=[\"-c\", {}]", toml_str(&cmd)),
                format!("{s}.env={{CCA_HOME={}}}", toml_str(&home)),
                format!("{s}.tool_timeout_sec={CODEX_TOOL_TIMEOUT}"),
                format!("{s}.default_tools_approval_mode=\"approve\""),
            ]
            .into_iter()
            .flat_map(|c| ["-c".to_string(), c])
            .collect()
        }
        _ => Vec::new(),
    }
}

// --- 工具的说明 ----------------------------------------------------------------------------------------------------------

const INSTRUCTIONS: &str = "你是 cca 多账号协作（cca swarm）的领队。用户圈定了几个账号（可以有 Claude、ChatGPT、Gemini 的），你可以用它们各开一个队员\
并行干活：先 swarm_accounts 看有哪些账号、剩多少额度，再 swarm_start 派活（每个队员在自己的 git worktree、自己的分支里，互不干扰），然后\
swarm_wait 等结果、swarm_read 读回复、swarm_diff 看改动、swarm_commit 提交到队员的分支，最后你在主仓库里自己合并。队员要用户确认时会停下\
（状态 ask）：告诉用户去 Mac 或手机的「远程会话」里接进那个队员点确认，你不能替用户确认。额度用完的队员会停下（状态 failed、limit 为 true）：\
不要自己换号接着干，告诉用户，或者换一个圈定的账号重新开一个队员。";

fn prop(kind: &str, desc: &str) -> V {
    V::Dict(dict! { "type" => kind, "description" => desc })
}

fn tool_doc(name: &str, desc: &str, props: &[(&str, V)], required: &[&str]) -> V {
    let p = Dict::new();
    for (k, v) in props {
        p.set(*k, v.clone());
    }
    let req = List::new();
    for r in required {
        req.push(*r);
    }
    V::Dict(
        dict! { "name" => name, "description" => desc, "inputSchema" => dict! { "type" => "object", "properties" => p, "required" => req } },
    )
}

fn tools_doc() -> List {
    let worker = || prop("string", "队员的名字（swarm_start 返回的 name）");
    let workers = V::Dict(
        dict! { "type" => "array", "items" => dict! { "type" => "string" }, "description" => "只等这几个队员（不给就是全部）" },
    );
    let l = List::new();
    l.push(tool_doc(
        "swarm_accounts",
        "列出这次协作圈定的账号：哪种工具、账号名、套餐、登录了没有、本地记下的剩余额度（不联网，可能是一会儿以前的）、有没有队员在用。开队员前先看它挑账号。",
        &[],
        &[],
    ));
    l.push(tool_doc(
        "swarm_start",
        "开一个队员：用圈定的一个账号起一个完整的会话（它自己的登录、出口、额度），在自己的 git worktree（新分支 swarm/<编号>/<名字>）里干 task 说的活，马上返回。队员只放行改自己 worktree 里的文件，跑命令要用户确认；它不提交，做完后由你看改动、替它提交。之后用 swarm_wait 等它。",
        &[
            ("tool", prop("string", "哪种工具：claude（Claude Code）、codex（Codex）、agy（Antigravity）")),
            ("account", prop("string", "用哪个账号：swarm_accounts 列的 account")),
            ("task", prop("string", "派给它的活：写清楚目标、范围、做完的标准；它看不到你们的对话")),
            ("name", prop("string", "队员的名字（小写字母、数字、-，最多 24 个字；不给就是 w1、w2……）")),
            ("base", prop("string", "从哪个提交、分支开它的分支（不给就是开协作时的提交；可以是别的队员的分支）")),
            ("model", prop("string", "模型（不给照那个工具自己的默认）")),
            ("effort", prop("string", "思考强度（照那个工具认的档）")),
        ],
        &["tool", "account", "task"],
    ));
    l.push(tool_doc(
        "swarm_send",
        "队员闲着（这一轮做完了、出错了）时，往它的会话里再说一句话，它接着干。在干活、在等用户确认、已经结束的不收；以 / 或 ! 开头的不收。",
        &[("worker", worker()), ("text", prop("string", "要说的话"))],
        &["worker", "text"],
    ));
    l.push(tool_doc(
        "swarm_wait",
        "等队员：有队员做完了（done）、在等用户确认（ask）、出错了（failed，额度用完时 limit 为 true）或者结束了（ended、gone）就返回，带着它最后一轮回复的开头；报过的不再报。没有在干活的队员时马上返回。",
        &[("workers", workers), ("timeout_s", prop("number", "最多等多少秒（默认 900，最多 3600）"))],
        &[],
    ));
    l.push(tool_doc(
        "swarm_read",
        "读队员最后一轮回复的全文（分段读：offset 是从第几个字开始，max 是最多读几个字）。",
        &[
            ("worker", worker()),
            ("offset", prop("integer", "从第几个字开始（默认 0）")),
            ("max", prop("integer", "最多几个字（默认 12000）")),
        ],
        &["worker"],
    ));
    l.push(tool_doc(
        "swarm_status",
        "每个队员现在怎么样：状态、账号、分支、worktree、还没提交的改动有几个文件、回复的开头。",
        &[],
        &[],
    ));
    l.push(tool_doc(
        "swarm_peek",
        "看队员屏幕上最后几行字（卡在确认框、没起来、出错时看）。",
        &[("worker", worker()), ("lines", prop("integer", "几行（默认 40，最多 200）"))],
        &["worker"],
    ));
    l.push(tool_doc(
        "swarm_diff",
        "看队员的改动：它分支上的提交、还没提交的文件和完整的 diff（和它的分支开出来的那个提交比；分段读同 swarm_read）。",
        &[("worker", worker()), ("offset", prop("integer", "从第几个字开始")), ("max", prop("integer", "最多几个字"))],
        &["worker"],
    ));
    l.push(tool_doc(
        "swarm_commit",
        "替队员把它 worktree 里的全部改动提交到它的分支（队员自己不提交）。之后由你在主仓库里合并它的分支。",
        &[("worker", worker()), ("message", prop("string", "提交说明"))],
        &["worker", "message"],
    ));
    l.push(tool_doc(
        "swarm_stop",
        "结束一个队员：它的会话退出，worktree 和分支留着，名额空出来。",
        &[("worker", worker())],
        &["worker"],
    ));
    l
}

// --- 队员现在怎么样 ------------------------------------------------------------------------------------------------------

/// 一个队员的这一轮（宿主的 `Turn`；问不到宿主时另说）
#[derive(Clone, Debug, Default)]
struct View {
    /// starting、working、done、ask、failed、ended；gone（宿主没了）、stopped（领队结束了它）、unknown（宿主没答）
    state: &'static str,
    seq: i64,
    why: String,
    code: Option<i64>,
    reference: String,
}

fn sock_of(w: &WorkerRec) -> String {
    format!("{}.sock", local::short(&w.sid))
}

fn view(w: &WorkerRec) -> View {
    if w.stopped {
        return View { state: "stopped", ..View::default() };
    }
    match local::ask_status(&local::dir(), &sock_of(w)) {
        Asked::Alive(st) if st.meta.sid == w.sid => match st.turn {
            Some(t) => View { state: t.state, seq: t.seq, why: t.why, code: t.code, reference: t.reference },
            None => View { state: "working", ..View::default() },
        },
        Asked::Alive(_) | Asked::Gone => View { state: "gone", ..View::default() },
        Asked::Busy => View { state: "unknown", ..View::default() },
    }
}

/// 还占着名额的（在干活、等确认、闲着；退出了、被结束了的不算）
fn holds(state: &str) -> bool {
    !matches!(state, "ended" | "gone" | "stopped")
}

/// 停下来了、该告诉领队的
fn stopped(state: &str) -> bool {
    matches!(state, "done" | "ask" | "failed" | "ended" | "gone")
}

/// 开头 n 个字
fn head(s: &str, n: usize) -> String {
    let mut out: String = s.chars().take(n).collect();
    if s.chars().count() > n {
        out.push('…');
    }
    out
}

/// 从第 offset 个字起最多 max 个字
fn part(s: &str, offset: usize, max: usize) -> Dict {
    let total = s.chars().count();
    let text: String = s.chars().skip(offset).take(max).collect();
    let next = offset + text.chars().count();
    let d = dict! { "total_chars" => total as i64, "offset" => offset as i64, "text" => text };
    if next < total {
        d.set("next_offset", next as i64);
    }
    d
}

/// 屏幕上最后几行字：回放里的字，换行、回车、把光标挪到别的行的序列都算换一行，别的序列算一个空格；空白压成一个，空行不要
fn screen_tail(bytes: &[u8], lines: usize) -> String {
    let mut text = String::new();
    let mut sc = Scanner::default();
    sc.feed(bytes, &mut |seg: Seg, b: &[u8]| match seg.class {
        Class::Text => {
            for ch in String::from_utf8_lossy(b).chars() {
                match ch {
                    '\r' | '\n' => text.push('\n'),
                    c if c.is_control() => {}
                    c => text.push(c),
                }
            }
        }
        Class::Seq => {
            let row = b.starts_with(b"\x1b[") && matches!(b.last(), Some(b'H' | b'f' | b'd' | b'A' | b'B' | b'E' | b'F'));
            text.push(if row { '\n' } else { ' ' });
        }
        _ => {}
    });
    let rows: Vec<String> =
        text.lines().map(|l| l.split_whitespace().collect::<Vec<_>>().join(" ")).filter(|l| !l.is_empty()).collect();
    rows[rows.len().saturating_sub(lines)..].join("\n")
}

/// `x.y.z` 的版本（`--version` 的输出里头一个这样的词）
fn version_word(text: &str) -> Option<String> {
    text.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_ascii_digit()))
        .find(|w| {
            let parts: Vec<&str> = w.split('.').collect();
            parts.len() == 3 && parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()))
        })
        .map(str::to_string)
}

/// 起队员用的 claude 认不认 StopFailure：照 bash 的 `find_bins` 找 claude（PATH 里的，没有时 ~/.local/bin/claude），问它的版本
fn claude_knows_stop_failure(env: &[(String, String)]) -> bool {
    let get = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone()).unwrap_or_default();
    let mut bins: Vec<String> = get("PATH").split(':').filter(|d| !d.is_empty()).map(|d| path::join(d, "claude")).collect();
    bins.push(path::join_all(&[&get("HOME"), ".local", "bin", "claude"]));
    let executable = |p: &str| {
        let Ok(c) = std::ffi::CString::new(p) else { return false };
        // SAFETY: c 是以 0 结尾的路径，access 只是问一下
        std::fs::metadata(p).is_ok_and(|m| m.is_file()) && unsafe { libc::access(c.as_ptr(), libc::X_OK) } == 0
    };
    let Some(bin) = bins.into_iter().find(|b| executable(b)) else { return false };
    let done = crate::py::proc::Cmd::new([bin.as_str(), "--version"])
        .env(env.to_vec())
        .stdin(crate::py::proc::In::Null)
        .capture()
        .timeout(20.0)
        .run();
    let Some(v) = done.ok().filter(|d| d.rc == 0).and_then(|d| version_word(&String::from_utf8_lossy(&d.stdout))) else {
        return false;
    };
    matches!((crate::cmd::gui::ver_key(&v), crate::cmd::gui::ver_key(STOP_FAILURE_SINCE)), (Some(a), Some(b)) if a >= b)
}

/// 交给队员的开场白：说清它是谁、在哪干、别提交、做完怎么说，后面是领队派的活。头一行的记号（`marker`）找它的会话记录时认
fn opening(sw: &Swarm, w: &WorkerRec, task: &str) -> String {
    let mut s = format!("（{}）\n你是多账号协作里的队员「{}」，下面是领队派给你的活。\n", marker(sw, w), w.name);
    if w.branch.is_empty() {
        s.push_str(&format!("- 在当前文件夹 {} 里干活：别的队员可能也在这里改，只动派给你的那一部分\n", w.dir));
    } else {
        s.push_str(&format!("- 只改当前文件夹 {} 里的文件（git worktree，分支 {}），别的地方别动\n", w.dir, w.branch));
    }
    s.push_str("- 不要提交、不要推送：领队看过改动以后替你提交\n");
    s.push_str("- 做完时，最后一条回复写清楚做了什么、改了哪些文件、还有什么没做完；要问领队的也写在那里\n\n");
    s.push_str(task);
    s
}

fn marker(sw: &Swarm, w: &WorkerRec) -> String {
    reply::marker(&sw.id, &w.name)
}

/// 队员的参数（`cca [工具] @账号 --` 后面的）：第 7 条（只放行改文件，命令等用户）照各工具的写法（docs/dev/swarm.md「放行程度」）；
/// 模型、思考强度照远程启动的模板（template.rs 的 `knob_args`）。工作目录都预先信任过（无头的队员没人点「信任这个文件夹」）：
/// Claude Code 的记在账号的 .claude.json（link 的 `trusted_dirs`）、agy 的经 --settings 的 trustedWorkspaces，Codex 的在这里经 -c
fn worker_args(tool: &str, w: &WorkerRec, opening: &str, model: Option<&str>, effort: Option<&str>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    match tool {
        "claude" => {
            out.extend(["--session-id".into(), w.session.clone(), "--permission-mode".into(), "default".into()]);
            // 括号会把规则截断：这样的路径不放行（每次改文件都问，不会放宽）
            if !w.dir.contains(['(', ')']) {
                out.push(format!("--allowedTools=Edit(/{}/**)", w.dir));
            }
        }
        "agy" => out.extend(["--mode".into(), "accept-edits".into()]),
        // 没信任过的仓库里 Codex 先问「Trust this folder?」（在 worktree 里问的是整个仓库），队员就停在那儿（2026-12-09 真账号试用）；
        // 经 -c 只管这一次，不写进共享的 config.toml
        "codex" => out.extend(["-c".into(), crate::cmd::guard::trust_arg(&path::realpath(&w.dir))]),
        _ => {}
    }
    if let Some(m) = model {
        out.extend([if tool == "codex" { "-m" } else { "--model" }.into(), m.to_string()]);
    }
    if let Some(e) = effort {
        match tool {
            "codex" => out.extend(["-c".into(), format!("model_reasoning_effort=\"{e}\"")]),
            _ => out.extend(["--effort".into(), e.to_string()]),
        }
    }
    match tool {
        "agy" => out.push(format!("--prompt-interactive={opening}")),
        _ => out.extend(["--".into(), opening.to_string()]),
    }
    out
}

// --- 服务 ----------------------------------------------------------------------------------------------------------------

/// 一个还在等的 swarm_wait
struct Waiting {
    id: V,
    names: Vec<String>,
    until: f64,
}

struct Server {
    id: String,
    seal: String,
    /// 不是这次协作的领队时：每个工具都回这一句
    refuse: Option<String>,
    /// 报给领队过的各队员的这一轮（`Turn.seq`；状态也记着：没有序号的 gone 这些只报一次）
    seen: HashMap<String, (i64, &'static str)>,
    waits: Vec<Waiting>,
    /// Claude Code 认不认 StopFailure（第一次起 Claude Code 的队员时问一次）
    stop_failure: Option<bool>,
}

type Done = Result<V, String>;

impl Server {
    fn load(&self) -> Result<Swarm, String> {
        let sw = state::load(&self.id).ok_or("这次协作的记录没有了（被清掉了）")?;
        if sw.seal() != self.seal {
            return Err("这次协作的记录和开协作时用户同意的对不上（圈的账号、上限被改过）：用不了".into());
        }
        Ok(sw)
    }

    fn worker<'a>(&self, sw: &'a Swarm, a: &Dict) -> Result<&'a WorkerRec, String> {
        let name = a.str("worker").map(|s| s.trim().to_string()).unwrap_or_default();
        if name.is_empty() {
            return Err("要说是哪个队员（worker）".into());
        }
        sw.worker(&name).ok_or_else(|| format!("没有叫 {name} 的队员（swarm_status 看有哪些）"))
    }

    fn reply_of(&self, sw: &Swarm, w: &WorkerRec, v: &View) -> Option<Reply> {
        reply::read(&Where {
            tool: &w.tool,
            key: &w.key,
            dir: &w.dir,
            session: &w.session,
            reference: &v.reference,
            marker: &marker(sw, w),
            since: w.since,
        })
    }

    fn worker_doc(&self, sw: &Swarm, w: &WorkerRec, v: &View, more: bool) -> Dict {
        let d = dict! {
            "name" => w.name.as_str(), "tool" => w.tool.as_str(), "account" => quota::shown(&w.key), "state" => v.state,
        };
        if !v.why.is_empty() {
            d.set("note", v.why.as_str());
        }
        if let Some(c) = v.code {
            d.set("exit_code", c);
        }
        match v.state {
            "ask" => d.set("hint", "在等用户确认：请用户在 Mac 或手机的「远程会话」里接进这个队员去点；你不能替用户确认"),
            "gone" => d.set("hint", "会话已经不在了（程序退出了，或者被结束了）"),
            "unknown" => d.set("hint", "问不到它的会话（可能正忙）：过一会儿再看"),
            _ => {}
        }
        if more && matches!(v.state, "done" | "failed" | "ended" | "gone" | "ask") {
            if let Some(r) = self.reply_of(sw, w, v) {
                d.set("reply_head", head(&r.text, HEAD));
                d.set("reply_chars", r.text.chars().count() as i64);
                if let Some(f) = &r.failed {
                    d.set("error", head(f, 400));
                }
                if r.limit {
                    d.set("limit", true);
                    d.set("hint", "额度用完了：别自己换号接着干，告诉用户，或者换一个圈定的账号重新开一个队员");
                }
            }
        }
        if more {
            d.set("branch", w.branch.as_str());
            d.set("dir", w.dir.as_str());
        }
        d
    }

    // --- 各个工具 ---

    fn accounts(&self) -> Done {
        let sw = self.load()?;
        let live: Vec<(&WorkerRec, View)> = sw.live().map(|w| (w, view(w))).filter(|(_, v)| holds(v.state)).collect();
        let out = List::new();
        for a in &sw.allow {
            let Some(tool) = quota::tool_named(&a.tool) else { continue };
            let Some(key) = quota::key_of(tool, &a.id) else {
                out.push(
                    dict! { "tool" => a.tool.as_str(), "account" => quota::shown(&a.key), "problem" => "账号表里已经没有它了" },
                );
                continue;
            };
            let row =
                quota::row(tool, &key).unwrap_or_else(|_| dict! { "tool" => a.tool.as_str(), "account" => quota::shown(&key) });
            let busy = live.iter().find(|(w, _)| w.tool == a.tool && acct_id(&w.key, tool) == a.id).map(|(w, _)| w.name.clone());
            row.set("worker", busy.map_or(V::None, V::from));
            out.push(row);
        }
        Ok(V::Dict(dict! {
            "accounts" => out, "max_workers" => sw.max as i64, "workers_now" => live.len() as i64,
            "repo" => if sw.repo.is_empty() { V::None } else { V::from(sw.repo.as_str()) },
        }))
    }

    fn start(&mut self, a: &Dict) -> Done {
        let text = |k: &str| a.str(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let tool_name = text("tool").ok_or("要说用哪种工具（tool：claude、codex、agy）")?;
        let tool: &Tool = quota::tool_named(&tool_name).ok_or_else(|| format!("没有 {tool_name} 这种工具：claude、codex、agy"))?;
        let account = text("account").ok_or("要说用哪个账号（account：swarm_accounts 列的名字）")?;
        let task = text("task").ok_or("要说派给它的活（task）")?;
        if task.len() > TASK_MAX {
            return Err(format!("派的活太长了（最多 {} KB）：长的写进仓库里的文件，让它去读", TASK_MAX >> 10));
        }
        let model = text("model");
        if let Some(m) = model.as_deref().filter(|m| !template::model_ok(m)) {
            return Err(format!("模型的名字用不了：{m}"));
        }
        let effort = text("effort");
        if let Some(e) = effort.as_deref().filter(|e| !tool.efforts.contains(e)) {
            return Err(format!("{} 没有 {e} 这一档思考强度：{}", tool.product, tool.efforts.join("、")));
        }
        let sw = self.load()?;
        if sw.ended {
            return Err("这次协作已经结束了".into());
        }
        // 名单：圈定的这个工具的账号里，名字（键、别名、邮箱）对得上的
        let wanted = account.to_lowercase();
        let hit = sw
            .allow
            .iter()
            .filter(|x| x.tool == tool.name)
            .find(|x| {
                let key = quota::key_of(tool, &x.id).unwrap_or_else(|| x.key.clone());
                let (al, em) = crate::core::model::parse_key(&key);
                [key, al, em, x.id.clone()].iter().any(|n| !n.is_empty() && n.to_lowercase() == wanted)
            })
            .ok_or_else(|| format!("{account} 不在这次协作圈定的 {} 账号里（swarm_accounts 看能用哪些）", tool.label))?;
        let key = quota::key_of(tool, &hit.id).ok_or("这个账号已经不在账号表里了")?;
        if sw.lead.tool == tool.name && acct_id(&sw.lead.key, tool) == hit.id {
            return Err("领队自己的账号不能当队员".into());
        }
        let row = quota::row(tool, &key).map_err(|_| "读不了这个账号的状态".to_string())?;
        match row.str("login").as_deref() {
            Some("logged_in" | "api") => {}
            Some("email_mismatch") => return Err("这个账号的登录对不上（登录的是别的邮箱）：先在终端里重新登录它".into()),
            _ => return Err("这个账号还没登录：先在终端里登录它（cca 的 login）".into()),
        }
        let live: Vec<(&WorkerRec, View)> = sw.live().map(|w| (w, view(w))).filter(|(_, v)| holds(v.state)).collect();
        if let Some((w, _)) = live.iter().find(|(w, _)| w.tool == tool.name && acct_id(&w.key, tool) == hit.id) {
            return Err(format!("这个账号已经有一个队员在用了（{}）：一个账号同时只开一个队员", w.name));
        }
        if live.len() >= sw.max {
            return Err(format!("已经有 {} 个队员了（这次协作的上限）：先 swarm_stop 结束一个", sw.max));
        }
        if !spawn::session_room(tool.name, &key) {
            return Err("这台机器上走那台中转服务器的会话太多了：先结束几个".into());
        }
        let name = match text("name") {
            Some(n) if !SwarmTag::name_ok(&n) => return Err("名字只能用小写字母、数字和 -（不以 - 开头），最多 24 个字".into()),
            Some(n) if sw.workers.iter().any(|w| w.name == n) => {
                return Err(format!("已经有叫 {n} 的队员了（名字是分支名的一部分，不能重）"))
            }
            Some(n) => n,
            None => (1..).map(|i| format!("w{i}")).find(|n| !sw.workers.iter().any(|w| &w.name == n)).unwrap_or_default(),
        };
        let id8 = &sw.id[..8];
        let (dir, branch) = if sw.repo.is_empty() {
            (sw.dir.clone(), String::new())
        } else {
            let wt = path::join_all(&[&sw.repo, git::NEST, &format!("{id8}-{name}")]);
            let branch = format!("swarm/{id8}/{name}");
            let base = text("base").unwrap_or_else(|| sw.base.clone());
            git::add_worktree(&sw.repo, &wt, &branch, &base).map_err(|e| format!("开不了 worktree：{e}"))?;
            (wt, branch)
        };
        let rec = WorkerRec {
            name: name.clone(),
            tool: tool.name.to_string(),
            key: key.clone(),
            sid: spawn::new_sid(),
            dir: dir.clone(),
            branch: branch.clone(),
            session: if tool.name == "claude" { uuid4() } else { String::new() },
            since: time(),
            stopped: false,
        };
        let undo = |why: String| -> Done {
            if !branch.is_empty() {
                git::remove_worktree(&sw.repo, &dir, &branch);
            }
            Err(why)
        };
        // 记下（拿着锁再查一遍名字、上限：别的 MCP 服务可能同时在开）
        let added = state::locked(&self.id, |s| {
            if s.workers.iter().any(|w| w.name == rec.name) {
                return false;
            }
            s.workers.push(rec.clone());
            true
        });
        if added != Some(true) {
            return undo("记不下这个队员（同名的刚被开了？）".into());
        }
        if tool.name == "claude" && self.stop_failure.is_none() {
            self.stop_failure = Some(claude_knows_stop_failure(&sw.env));
        }
        let sf = tool.name == "claude" && self.stop_failure == Some(true);
        let open = opening(&sw, &rec, &task);
        let mut env = sw.env.clone();
        env.retain(|(k, _)| k != "CCA_SWARM_WORKER");
        let extra = vec![("CCA_SWARM_WORKER".to_string(), format!("{}:{}{}", sw.id, name, if sf { ":sf" } else { "" }))];
        let up = spawn::spawn_headless(Spec {
            sid: rec.sid.clone(),
            tool: tool.name,
            key: &key,
            name: &quota::shown(&key),
            dir: &dir,
            args: worker_args(tool.name, &rec, &open, model.as_deref(), effort.as_deref()),
            size: WORKER_SIZE,
            env,
            extra,
            swarm: Some(SwarmTag { id: sw.id.clone(), worker: true, name: name.clone() }),
            lead: Vec::new(),
        });
        if up.is_none() {
            state::locked(&self.id, |s| {
                if let Some(w) = s.workers.iter_mut().find(|w| w.name == name) {
                    w.stopped = true;
                }
            });
            return undo("队员的会话没起来（cca remote list --local 看看；这个账号在终端里能不能正常启动）".into());
        }
        Ok(V::Dict(dict! {
            "name" => name.as_str(), "tool" => tool.name, "account" => quota::shown(&key), "state" => "working",
            "branch" => branch.as_str(), "dir" => dir.as_str(),
        }))
    }

    fn send(&self, a: &Dict) -> Done {
        let sw = self.load()?;
        if sw.ended {
            return Err("这次协作已经结束了".into());
        }
        let w = self.worker(&sw, a)?;
        if w.stopped {
            return Err(format!("{} 已经被结束了", w.name));
        }
        let text = a.str("text").map(|s| s.to_string()).unwrap_or_default();
        let said = local::tell(&local::dir(), &sock_of(w), local::SAY, text.as_bytes(), Some(local::SAID), 3.0);
        match said.as_deref().and_then(|b| b.first().copied()) {
            Some(local::SAY_OK) => Ok(V::Dict(dict! { "name" => w.name.as_str(), "state" => "working" })),
            Some(local::SAY_BUSY) => Err(format!("{} 还在干活：等它停下（swarm_wait）再说", w.name)),
            Some(local::SAY_ASK) => Err(format!("{} 在等用户确认：请用户在「远程会话」里接进去点", w.name)),
            Some(local::SAY_ENDED) => Err(format!("{} 的程序已经退出了", w.name)),
            Some(local::SAY_CMD) => Err("以 / 或 ! 开头的不打进去（会话里的命令、直接跑的命令要用户自己来）".into()),
            Some(local::SAY_BIG) => Err(format!("话是空的，或者太长了（最多 {} KB）", local::SAY_MAX >> 10)),
            Some(_) => Err(format!("{} 不是协作的队员", w.name)),
            None => Err(format!("{} 的会话没答（不在了，或者正忙）", w.name)),
        }
    }

    /// swarm_wait 现在能不能答：有该告诉领队的就答（报过的记下）；requested 里都停着、又都报过了也马上答；不然 None（接着等）
    fn wait_answer(&mut self, names: &[String], timed_out: bool) -> Option<Done> {
        let sw = match self.load() {
            Ok(s) => s,
            Err(e) => return Some(Err(e)),
        };
        let pick: Vec<&WorkerRec> =
            sw.workers.iter().filter(|w| if names.is_empty() { !w.stopped } else { names.contains(&w.name) }).collect();
        if let Some(n) = names.iter().find(|n| !sw.workers.iter().any(|w| &&w.name == n)) {
            return Some(Err(format!("没有叫 {n} 的队员")));
        }
        let views: Vec<(&WorkerRec, View)> = pick.into_iter().map(|w| (w, view(w))).collect();
        let fresh: Vec<&(&WorkerRec, View)> = views
            .iter()
            .filter(|(w, v)| {
                stopped(v.state) && self.seen.get(&w.name).is_none_or(|(seq, st)| *seq < v.seq || (v.seq == 0 && *st != v.state))
            })
            .collect();
        let busy = views.iter().any(|(_, v)| matches!(v.state, "starting" | "working" | "ask" | "unknown"));
        if fresh.is_empty() && busy && !timed_out {
            return None;
        }
        let out = List::new();
        for (w, v) in &fresh {
            out.push(self.worker_doc(&sw, w, v, true));
            self.seen.insert(w.name.clone(), (v.seq, v.state));
        }
        let others = List::new();
        for (w, v) in views.iter().filter(|(w, _)| !fresh.iter().any(|(f, _)| f.name == w.name)) {
            others.push(dict! { "name" => w.name.as_str(), "state" => v.state });
        }
        let note = match (fresh.is_empty(), busy) {
            (false, _) => "这几个队员停下来了",
            (true, true) => "到时间了，还没有队员停下来",
            (true, false) if views.is_empty() => "还没有队员（swarm_start 开一个）",
            (true, false) => "没有在干活的队员",
        };
        Some(Ok(V::Dict(dict! { "note" => note, "workers" => out, "others" => others })))
    }

    fn read(&self, a: &Dict) -> Done {
        let sw = self.load()?;
        let w = self.worker(&sw, a)?;
        let v = view(w);
        let r = self.reply_of(&sw, w, &v).ok_or("还找不到它的会话记录（刚起来、还没说话？）")?;
        let offset = a.get("offset").and_then(|x| x.as_int()).unwrap_or(0).max(0) as usize;
        let max = a.get("max").and_then(|x| x.as_int()).map_or(READ_DEFAULT, |m| (m.max(1) as usize).min(READ_MAX));
        let d = part(&r.text, offset, max);
        d.set("name", w.name.as_str());
        d.set("state", v.state);
        d.set("turn_open", r.open);
        if let Some(f) = r.failed {
            d.set("error", f);
        }
        if r.limit {
            d.set("limit", true);
        }
        Ok(V::Dict(d))
    }

    fn status(&self) -> Done {
        let sw = self.load()?;
        let out = List::new();
        for w in &sw.workers {
            let v = view(w);
            let d = self.worker_doc(&sw, w, &v, true);
            if !w.branch.is_empty() && path::isdir(&w.dir) {
                d.set("uncommitted_files", git::pending(&w.dir).map_or(V::None, |p| V::Int(p.len() as i64)));
                d.set("commits", git::commits(&w.dir, &sw.base).len() as i64);
            }
            out.push(d);
        }
        Ok(V::Dict(dict! { "workers" => out, "max_workers" => sw.max as i64, "ended" => sw.ended }))
    }

    fn peek(&self, a: &Dict) -> Done {
        let sw = self.load()?;
        let w = self.worker(&sw, a)?;
        let lines = a.get("lines").and_then(|x| x.as_int()).map_or(PEEK_DEFAULT, |n| (n.max(1) as usize).min(PEEK_MAX));
        let got = local::tell(&local::dir(), &sock_of(w), local::PEEK, b"", Some(local::OUTPUT), 3.0)
            .ok_or_else(|| format!("{} 的会话没答（不在了，或者正忙）", w.name))?;
        Ok(V::Dict(dict! { "name" => w.name.as_str(), "state" => view(w).state, "screen" => screen_tail(&got, lines) }))
    }

    fn diff(&self, a: &Dict) -> Done {
        let sw = self.load()?;
        let w = self.worker(&sw, a)?;
        if w.branch.is_empty() {
            return Err("这次协作不在 git 仓库里：队员和你用同一个文件夹，没有各自的改动可比".into());
        }
        let text = git::diff(&w.dir, &sw.base)?;
        if text.trim().is_empty() {
            return Ok(V::Dict(dict! { "name" => w.name.as_str(), "text" => "没有改动" }));
        }
        let offset = a.get("offset").and_then(|x| x.as_int()).unwrap_or(0).max(0) as usize;
        let max = a.get("max").and_then(|x| x.as_int()).map_or(READ_DEFAULT, |m| (m.max(1) as usize).min(READ_MAX));
        let d = part(&text, offset, max);
        d.set("name", w.name.as_str());
        d.set("branch", w.branch.as_str());
        Ok(V::Dict(d))
    }

    fn commit(&self, a: &Dict) -> Done {
        let sw = self.load()?;
        let w = self.worker(&sw, a)?;
        if w.branch.is_empty() {
            return Err("这次协作不在 git 仓库里：没有队员的分支".into());
        }
        let message = a.str("message").map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).ok_or("要写提交说明（message）")?;
        let v = view(w);
        if matches!(v.state, "starting" | "working") {
            return Err(format!("{} 还在干活：等它停下（swarm_wait）再提交", w.name));
        }
        let id = git::commit(&w.dir, &message)?;
        Ok(V::Dict(dict! { "name" => w.name.as_str(), "branch" => w.branch.as_str(), "commit" => id }))
    }

    fn stop(&self, a: &Dict) -> Done {
        let sw = self.load()?;
        let w = self.worker(&sw, a)?;
        let _ = local::tell(&local::dir(), &sock_of(w), local::END, b"", None, 0.0);
        let name = w.name.clone();
        state::locked(&self.id, |s| {
            if let Some(x) = s.workers.iter_mut().rev().find(|x| x.name == name) {
                x.stopped = true;
            }
        });
        Ok(V::Dict(dict! { "name" => name, "state" => "stopped", "branch" => w.branch.as_str(), "dir" => w.dir.as_str() }))
    }

    // --- JSON-RPC ---

    /// 一行请求；要回的回一行（`swarm_wait` 还要等的先记下，不回）
    fn handle(&mut self, line: &[u8]) -> Option<String> {
        let text = String::from_utf8_lossy(line);
        if text.trim().is_empty() {
            return None;
        }
        let Some(req) = json::loads(text.trim()).ok().and_then(|v| v.as_dict()) else {
            return Some(rpc_error(V::None, -32700, "Parse error"));
        };
        let method = req.str("method").map(|m| m.to_string()).unwrap_or_default();
        let params = req.dict("params").unwrap_or_default();
        let Some(id) = req.get("id") else {
            if method == "notifications/cancelled" {
                let rid = params.get("requestId").unwrap_or(V::None);
                self.waits.retain(|w| !w.id.py_eq(&rid));
            }
            return None;
        };
        let result: V = match method.as_str() {
            "initialize" => V::Dict(dict! {
                "protocolVersion" => params.str("protocolVersion").map_or_else(|| "2025-06-18".to_string(), |v| v.to_string()),
                "capabilities" => dict! { "tools" => Dict::new() },
                "serverInfo" => dict! { "name" => "cca-swarm", "version" => env!("CARGO_PKG_VERSION") },
                "instructions" => INSTRUCTIONS,
            }),
            "ping" => V::Dict(Dict::new()),
            "tools/list" => V::Dict(dict! { "tools" => tools_doc() }),
            "tools/call" => return self.call(id, &params),
            _ => return Some(rpc_error(id, -32601, "Method not found")),
        };
        Some(rpc_result(id, result))
    }

    fn call(&mut self, id: V, params: &Dict) -> Option<String> {
        let name = params.str("name").map(|n| n.to_string()).unwrap_or_default();
        let a = params.dict("arguments").unwrap_or_default();
        if let Some(why) = &self.refuse {
            return Some(rpc_result(id, tool_result(Err(why.clone()))));
        }
        let done = match name.as_str() {
            "swarm_accounts" => self.accounts(),
            "swarm_start" => self.start(&a),
            "swarm_send" => self.send(&a),
            "swarm_wait" => {
                let names: Vec<String> = a
                    .list("workers")
                    .map(|l| {
                        l.items()
                            .iter()
                            .filter_map(|x| x.as_str().map(|s| s.trim().to_string()))
                            .filter(|s| !s.is_empty())
                            .collect()
                    })
                    .unwrap_or_default();
                let secs = a
                    .get("timeout_s")
                    .and_then(|x| x.as_num())
                    .filter(|s| s.is_finite() && *s >= 0.0)
                    .unwrap_or(WAIT_DEFAULT)
                    .min(WAIT_MAX);
                match self.wait_answer(&names, false) {
                    Some(d) => d,
                    None => {
                        self.waits.push(Waiting { id, names, until: monotonic() + secs });
                        return None;
                    }
                }
            }
            "swarm_read" => self.read(&a),
            "swarm_status" => self.status(),
            "swarm_peek" => self.peek(&a),
            "swarm_diff" => self.diff(&a),
            "swarm_commit" => self.commit(&a),
            "swarm_stop" => self.stop(&a),
            _ => Err(format!("没有 {name} 这个工具")),
        };
        Some(rpc_result(id, tool_result(done)))
    }

    /// 还在等的 swarm_wait：能答的答了
    fn tick(&mut self, out: &mut impl Write) -> bool {
        let now = monotonic();
        let waits = std::mem::take(&mut self.waits);
        for w in waits {
            match self.wait_answer(&w.names, now >= w.until) {
                Some(done) => {
                    if writeln!(out, "{}", rpc_result(w.id, tool_result(done))).and_then(|_| out.flush()).is_err() {
                        return false;
                    }
                }
                None => self.waits.push(w),
            }
        }
        true
    }
}

fn rpc_result(id: V, result: V) -> String {
    json::dumps(&V::Dict(dict! { "jsonrpc" => "2.0", "id" => id, "result" => result }), json::LINE)
}

fn rpc_error(id: V, code: i64, message: &str) -> String {
    json::dumps(
        &V::Dict(dict! { "jsonrpc" => "2.0", "id" => id, "error" => dict! { "code" => code, "message" => message } }),
        json::LINE,
    )
}

/// 工具的结果：JSON 写成一段字；出错的是一句话、标着 isError
fn tool_result(done: Done) -> V {
    let (text, err) = match done {
        Ok(v) => (json::dumps(&v, json::LINE), false),
        Err(e) => (e, true),
    };
    let r = dict! { "content" => crate::list![dict! { "type" => "text", "text" => text }] };
    if err {
        r.set("isError", true);
    }
    V::Dict(r)
}

/// 祖先进程里有没有起领队的那个 cca（进程号对、启动时间也对）
fn under_lead(sw: &Swarm) -> bool {
    if !ancestors().contains(&sw.lead.pid) {
        return false;
    }
    proc_starts(&[sw.lead.pid]).get(&sw.lead.pid).is_none_or(|s| (s - sw.lead.start).abs() <= 1)
}

/// `swarm-mcp 编号 封记`
pub fn cmd_swarm_mcp(args: &[String]) -> R<()> {
    crate::cmd::arity("cmd_swarm_mcp", args, 2, 2)?;
    let (id, seal) = (args[0].clone(), args[1].clone());
    let mut s = Server { id, seal, refuse: None, seen: HashMap::new(), waits: Vec::new(), stop_failure: None };
    s.refuse = match s.load() {
        Err(e) => Some(e),
        Ok(sw) if !under_lead(&sw) => Some("不是这次协作的领队：只有开协作的那个会话用得了这些工具".into()),
        Ok(_) => None,
    };
    let mut out = std::io::stdout();
    let mut buf: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 65536];
    loop {
        if !s.waits.is_empty() && !s.tick(&mut out) {
            return Ok(());
        }
        let timeout = if s.waits.is_empty() { -1 } else { 1000 };
        let mut pfd = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 };
        // SAFETY: pfd 是一个有效的 pollfd
        let n = unsafe { libc::poll(&mut pfd, 1, timeout) };
        if n < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Ok(());
        }
        if n == 0 {
            continue;
        }
        // SAFETY: chunk 是有效的缓冲区，长度照实给
        let k = unsafe { libc::read(0, chunk.as_mut_ptr().cast(), chunk.len()) };
        if k == 0 {
            return Ok(()); // stdin 关了：领队的工具不要这个服务了
        }
        if k < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            return Ok(());
        }
        buf.extend_from_slice(&chunk[..k as usize]);
        while let Some(at) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=at).collect();
            if let Some(reply) = s.handle(&line) {
                if writeln!(out, "{reply}").and_then(|_| out.flush()).is_err() {
                    return Ok(());
                }
            }
        }
        if buf.len() > LINE_MAX {
            buf.clear();
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn lead_injection() {
        // Claude Code：一个 --mcp-config=（JSON 里有 alwaysLoad、CCA_HOME）、免确认的 --allowedTools
        let c = lead_args("claude", "0123456789abcdef", "feedfacefeedface");
        assert_eq!(c.len(), 2);
        let cfg = json::loads(c[0].strip_prefix("--mcp-config=").unwrap()).unwrap().as_dict().unwrap();
        let server = cfg.dict("mcpServers").unwrap().dict(SERVER).unwrap();
        assert_eq!(server.get("alwaysLoad").and_then(|v| v.as_bool()), Some(true));
        assert!(server.dict("env").unwrap().str("CCA_HOME").is_some());
        let sh = server.list("args").unwrap().items()[1].as_str().unwrap().to_string();
        assert!(sh.contains("swarm-mcp 0123456789abcdef feedfacefeedface"), "{sh}");
        assert_eq!(c[1], "--allowedTools=mcp__cca_swarm__*");
        // Codex：成对的 -c
        let x = lead_args("codex", "0123456789abcdef", "feedfacefeedface");
        assert_eq!(x.len(), 10);
        assert!(x.chunks(2).all(|p| p[0] == "-c" && p[1].starts_with("mcp_servers.cca_swarm.")), "{x:?}");
        assert!(x.contains(&"mcp_servers.cca_swarm.default_tools_approval_mode=\"approve\"".to_string()));
        // agy：当不了领队
        assert!(lead_args("agy", "0123456789abcdef", "feedfacefeedface").is_empty());
    }

    #[test]
    fn worker_arguments() {
        let w = WorkerRec {
            name: "w1".into(),
            tool: "claude".into(),
            key: "乙(b@example.com)".into(),
            sid: "0".repeat(32),
            dir: "/repo/.cca-swarm/01234567-w1".into(),
            branch: "swarm/01234567/w1".into(),
            session: "11111111-2222-4333-8444-555555555555".into(),
            since: 0.0,
            stopped: false,
        };
        let c = worker_args("claude", &w, "干活", Some("opus"), Some("high"));
        assert_eq!(
            c,
            [
                "--session-id",
                "11111111-2222-4333-8444-555555555555",
                "--permission-mode",
                "default",
                "--allowedTools=Edit(//repo/.cca-swarm/01234567-w1/**)",
                "--model",
                "opus",
                "--effort",
                "high",
                "--",
                "干活"
            ]
        );
        assert_eq!(
            worker_args("codex", &w, "干活", Some("gpt-5.5"), Some("high")),
            [
                "-c",
                "projects={\"/repo/.cca-swarm/01234567-w1\"={trust_level=\"trusted\"}}",
                "-m",
                "gpt-5.5",
                "-c",
                "model_reasoning_effort=\"high\"",
                "--",
                "干活"
            ]
        );
        assert_eq!(worker_args("agy", &w, "干活", None, None), ["--mode", "accept-edits", "--prompt-interactive=干活"]);
        // 路径里有括号：不放行改文件（每次都问）
        let odd = WorkerRec { dir: "/a (b)/w1".into(), ..w };
        assert!(!worker_args("claude", &odd, "x", None, None).iter().any(|a| a.starts_with("--allowedTools")));
    }

    #[test]
    fn screen_and_parts() {
        let s = screen_tail(
            b"\x1b[2J\x1b[1;1Hfirst   line\x1b[2;1Hsecond\r\n\x1b[31mDo you want to proceed?\x1b[0m\r\n  1. Yes\r\n",
            3,
        );
        assert_eq!(s, "second\nDo you want to proceed?\n1. Yes");
        let d = part("一二三四五", 1, 2);
        assert_eq!((d.str("text").as_deref(), d.get("next_offset").and_then(|v| v.as_int())), (Some("二三"), Some(3)));
        assert!(part("一二", 0, 5).get("next_offset").is_none());
        assert_eq!(head("一二三", 2), "一二…");
        assert_eq!(version_word("2.1.339 (Claude Code)").as_deref(), Some("2.1.339"));
        assert_eq!(version_word("claude v2.1.100\n").as_deref(), Some("2.1.100"));
        assert_eq!(version_word("nothing"), None);
    }
}
