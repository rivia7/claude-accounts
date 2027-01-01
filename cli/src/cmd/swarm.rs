//! 多账号协作（`cca [codex|agy] swarm`，docs/dev/swarm.md）：一个会话当领队，按用户圈定的账号开几个队员（各自完整的会话：那个账号
//! 自己的配置目录、设备标识、出口、额度），在各自的 git worktree 里并行干活。领队经 cca 注入的 MCP 服务（`swarm-mcp`）派活、等结果、
//! 看改动、替队员提交。
//!
//! - `state.rs`：一次协作的记录（`~/.cca/swarm/<编号>/swarm.json`）；`git.rs`：worktree、改动、提交；`reply.rs`：队员最后一轮的回复；
//!   `quota.rs`：圈定的账号各剩多少额度；`mcp.rs`：领队、队员的 MCP 服务；`board.rs`：共享的看板和钩子；`inject.rs`：看板接进三种
//!   工具（钩子、Codex 的信任记录、agy 的插件）；`route.rs`：判别器（一件活交给哪个工具、哪个模型合适）；`crew.rs`：定时任务的宿主看队员
//! - 队员的会话宿主是 `remote-host --headless --detach --swarm 编号:worker:名字`（remote/host.rs 的 `Worker`）：跟着领队走，记着这一轮
//!   怎么样了

mod board;
mod crew;
/// 队员的 worktree、分支：定时任务在单独的分支里做的也用它
pub(crate) mod git;
pub mod inject;
mod mcp;
pub mod quota;
/// 照会话记录读最后一轮的回复：定时任务的摘要也用它
pub(crate) mod reply;
pub(crate) mod result;
mod route;
mod state;

pub use board::latest as board_latest;
pub use crew::{crew, Crew, Waiting};
pub use mcp::{claude_knows_stop_failure, lead_args};
pub use reply::{limit_of, worker_file};
pub use result::{post_result, untrusted, Stopped};
pub use state::{lead_gone, over};

use super::{arity, Cmd};
use crate::cmd::remote::local::{self, Asked, Status};
use crate::cmd::remote::{scheduled_apart, scheduled_retire, scheduled_run, scheduled_swept, spawn, SCHEDULE_INSIDE};
use crate::cmd::session::proc_starts;
use crate::cmd::table::account_named;
use crate::cmd::usage::sync::Synced;
use crate::core::base::{sh, sh_array};
use crate::core::ctx::ctx;
use crate::core::model::acct_id;
use crate::core::tool::{t, Using};
use crate::dict;
use crate::py::json;
use crate::py::obj::{List, V};
use crate::py::path;
use crate::py::proc;
use crate::py::rand::token_hex;
use crate::py::time::{monotonic, sleep, time};
use crate::py::{die, R};
use state::{Allowed, Lead, Swarm, WorkerRec, SWARM_KEEP};
pub use state::{MAX_DEFAULT, MAX_LIMIT};

pub const CMDS: &[Cmd] = &[
    Cmd::all("swarm-new", cmd_swarm_new),
    Cmd::all("swarm-end", cmd_swarm_end),
    Cmd::all("swarm-list", cmd_swarm_list),
    Cmd::all("swarm-stop", cmd_swarm_stop),
    Cmd::all("swarm-clean", cmd_swarm_clean),
    Cmd::all("swarm-mcp", mcp::cmd_swarm_mcp),
    Cmd::all("swarm-pick", cmd_swarm_pick),
    Cmd::all("swarm-hook", board::cmd_swarm_hook),
    Cmd::all("swarm-route", route::cmd_swarm_route),
    Cmd::all("swarm-board", board::cmd_swarm_board),
];

/// `--allow` 的一项拆成一个个「工具:账号」：只在后面跟着「工具名:」的逗号处拆（别名里可以有逗号：`claude:a,b,codex:c` 是 `claude:a,b`
/// 和 `codex:c`）
fn specs_of(s: &str) -> Vec<&str> {
    let starts = |rest: &str| {
        let rest = rest.trim_start();
        crate::core::tool::tools().iter().any(|t| rest.strip_prefix(t.name).is_some_and(|r| r.starts_with(':')))
    };
    let mut out = Vec::new();
    let mut from = 0;
    for (i, _) in s.match_indices(',') {
        if starts(&s[i + 1..]) {
            out.push(&s[from..i]);
            from = i + 1;
        }
    }
    out.push(&s[from..]);
    out
}

/// 圈定的账号（`工具:账号` 一个个照账号表找：账号的编号（`acct_id`，终端里按编号圈的给的是它），再照 `account_named`：键、序号、别名、
/// 邮箱或唯一前缀）。领队自己的账号、重复的、找不到的都报错退出
fn allowed(specs: &[String], lead: &Lead) -> R<Vec<Allowed>> {
    let mut out: Vec<Allowed> = Vec::new();
    for spec in specs.iter().flat_map(|s| specs_of(s)).map(|s| s.trim().trim_matches(',').trim()).filter(|s| !s.is_empty()) {
        let Some((tool_name, name)) = spec.split_once(':') else {
            return die(format!("圈定的账号要写成「工具:账号」（claude、codex、agy）：{spec}"));
        };
        let Some(tool) = quota::tool_named(tool_name.trim()) else {
            return die(format!("没有 {tool_name} 这种工具：claude、codex、agy"));
        };
        let _u = Using::tool(tool);
        let (_, table, _) = ctx()?;
        let name = name.trim();
        let by_id = table.keys().into_iter().find(|k| acct_id(k, tool) == name);
        let key = match by_id {
            Some(k) => k.to_string(),
            None => account_named(&table, name)?,
        };
        let id = acct_id(&key, tool);
        if tool.name == lead.tool && acct_id(&lead.key, tool) == id {
            return die(format!("领队自己的账号不能当队员：{}", quota::shown(&key)));
        }
        if !out.iter().any(|a| a.tool == tool.name && a.id == id) {
            out.push(Allowed { tool: tool.name.to_string(), key, id });
        }
    }
    if out.is_empty() {
        return die("要圈定至少一个账号给队员用");
    }
    Ok(out)
}

/// 同意的范围（`consent swarm 范围`）：圈定的账号和上限的摘要
fn scope(allow: &[Allowed], max: usize) -> String {
    let mut ids: Vec<String> = allow.iter().map(|a| format!("{}\t{}", a.tool, a.id)).collect();
    ids.sort();
    crate::py::hash::sha256_hex(format!("{max}\n{}", ids.join("\n")))[..16].to_string()
}

/// 模板的「协作」圈的账号（remote/template.rs 的 `--swarm-allow`）：照 `--allow` 的规矩找（[`allowed`]；领队这时还没定：手机起的时候才挑），
/// 存成 `工具:账号的编号`，照这个排好
pub fn template_specs(specs: &[String]) -> R<Vec<String>> {
    let nobody = Lead { tool: String::new(), key: String::new(), pid: 0, start: 0 };
    let mut out: Vec<String> = allowed(specs, &nobody)?.into_iter().map(|a| format!("{}:{}", a.tool, a.id)).collect();
    out.sort();
    out.dedup();
    Ok(out)
}

/// 新的协作编号（16 个十六进制字符，和已有的不重）
pub fn new_id() -> String {
    loop {
        let id = token_hex(8);
        if state::load(&id).is_none() && !path::exists(&state::dir_of(&id)) {
            return id;
        }
    }
}

/// 远程启动的模板带着协作（remote/template.rs 的 `TplSwarm`）：领队是手机挑的账号（lead_tool 的 lead_key），圈定的账号（`工具:编号`）里
/// 去掉它、去掉账号表里已经没有了的。给启动器的：`cca swarm` 的 `--allow`（`工具:编号`，逗号隔开）和同意（`CCA_GRANT` 的 `swarm:范围`，
/// 和 `swarm-new --check` 算的一样：模板是主人在这台机器上存的，就是同意过的）；一个都不剩是 None
pub fn template_lead(
    lead_tool: &'static crate::core::tool::Tool,
    lead_key: &str,
    specs: &[String],
    max: usize,
) -> R<Option<(String, String)>> {
    let lead_id = acct_id(lead_key, lead_tool);
    let mut kept: Vec<String> = Vec::new();
    for s in specs {
        let Some((tool, id)) = s.split_once(':').and_then(|(t, id)| Some((quota::tool_named(t)?, id))) else { continue };
        if (tool.name == lead_tool.name && id == lead_id) || kept.contains(s) {
            continue;
        }
        let _u = Using::tool(tool);
        let (_, table, _) = ctx()?;
        if table.keys().into_iter().any(|k| acct_id(&k, tool) == id) {
            kept.push(s.clone());
        }
    }
    if kept.is_empty() {
        return Ok(None);
    }
    let lead = Lead { tool: lead_tool.name.to_string(), key: lead_key.to_string(), pid: 0, start: 0 };
    let allow = allowed(&kept, &lead)?;
    Ok(Some((kept.join(","), format!("swarm:{}", scope(&allow, max)))))
}

/// `swarm-pick 领队的键`（当前工具是领队的）：给用户圈的账号，三种工具的账号表照顺序一个一行「工具:编号<TAB>工具的叫法<TAB>名字<TAB>
/// 登录、套餐、额度」（`quota::brief`，只读缓存）；领队自己的账号不列
pub fn cmd_swarm_pick(args: &[String]) -> R<()> {
    arity("cmd_swarm_pick", args, 1, 1)?;
    let lead_tool = t();
    let lead_id = acct_id(&args[0], lead_tool);
    let synced = Synced::load();
    for tool in crate::core::tool::tools() {
        for key in quota::keys(tool) {
            let id = acct_id(&key, tool);
            if tool.name == lead_tool.name && id == lead_id {
                continue;
            }
            let brief = quota::row(tool, &key, &synced).map(|r| quota::brief(&r)).unwrap_or_default();
            crate::out!("{}:{}\t{}\t{}\t{}", tool.name, id, tool.label, quota::shown(&key), brief);
        }
    }
    Ok(())
}

/// `swarm-new [--check] 领队的键 领队的进程号 文件夹 上限 工具:账号…`（bash 的 `cmd_swarm`，当前工具是领队的）：照圈定的账号开一次
/// 协作，输出 bash 变量 SWARM_ROWS（给人看的：每个账号一行）、SWARM_SCOPE（同意的范围）、SWARM_REPO（git 仓库的顶层，不在仓库里是
/// 空的）；不带 --check 的再写下记录、输出 SWARM_ID、SWARM_SEAL
pub fn cmd_swarm_new(args: &[String]) -> R<()> {
    let (check, args) = match args.split_first() {
        Some((f, rest)) if f == "--check" => (true, rest),
        _ => (false, args),
    };
    // --id：远程启动的模板带着协作时，启动器先定好编号（会话宿主照它标领队：remote/launch.rs 的 spawn_session）
    let (given, args) = match args {
        [f, id, rest @ ..] if f == "--id" => {
            if !local::SwarmTag::id_ok(id) || state::load(id).is_some() {
                return die("协作的编号不对，或者已经有这个编号的协作了");
            }
            (Some(id.clone()), rest)
        }
        _ => (None, args),
    };
    if args.len() < 5 {
        return die("用法：swarm-new [--check] [--id 编号] 领队的键 领队的进程号 文件夹 上限 工具:账号…");
    }
    let pid = args[1].parse::<i64>().ok().filter(|p| *p > 1);
    let Some(pid) = pid else { return die("领队的进程号不对") };
    let max = match args[3].parse::<usize>() {
        Ok(m) if (1..=MAX_LIMIT).contains(&m) => m,
        _ if args[3].is_empty() => MAX_DEFAULT,
        _ => return die(format!("队员最多几个要在 1 到 {MAX_LIMIT} 之间")),
    };
    let start = proc_starts(&[pid]).get(&pid).copied().unwrap_or(0);
    let lead = Lead { tool: t().name.to_string(), key: args[0].clone(), pid, start };
    let allow = allowed(&args[4..], &lead)?;
    let dir = path::realpath(&args[2]);
    let (repo, base) = git::repo_of(&dir).unwrap_or_default();
    let rows: Vec<String> =
        allow.iter().map(|a| format!("{} {}", quota::tool_named(&a.tool).map_or("", |x| x.label), quota::shown(&a.key))).collect();
    sh_array("SWARM_ROWS", &rows);
    sh(&[("SWARM_SCOPE", &scope(&allow, max)), ("SWARM_REPO", &repo)]);
    if check {
        return Ok(());
    }
    let keep = |k: &str| spawn::kept(k) || SWARM_KEEP.contains(&k);
    let mut env: Vec<(String, String)> = proc::environ().into_iter().filter(|(k, _)| keep(k)).collect();
    // 领队就是定时任务开的：这时还没有 bash 给工具的那个变量
    env.extend(scheduled_run().map(|run| (SCHEDULE_INSIDE.to_string(), run)));
    let sw = Swarm {
        id: given.unwrap_or_else(new_id),
        dir,
        repo,
        base,
        allow,
        max,
        lead,
        env,
        since: time(),
        ended: false,
        workers: Vec::new(),
    };
    state::save(&sw)?;
    sh(&[("SWARM_ID", &sw.id), ("SWARM_SEAL", &sw.seal())]);
    Ok(())
}

/// 叫队员收场以后最多等这么久（秒）：里面的程序不理的，宿主过 `END_GRACE` 秒强行结束它，再留一点收尾
const PART_WAIT: f64 = local::END_GRACE + 3.0;

/// 结束一个队员的会话（不等它收场：[`parted`]）
fn end_worker(w: &WorkerRec) {
    let _ = local::tell(&local::dir(), &mcp::sock_of(w), local::END, b"", None, 0.0);
}

/// 记下协作结束了，结束还没结束的队员（worktree、分支、对话都留着）。返回全部队员；没有这次协作是 None
fn dismiss(id: &str) -> Option<Vec<WorkerRec>> {
    let workers = state::locked(id, |s| {
        s.ended = true;
        s.workers.clone()
    })?;
    workers.iter().filter(|w| !w.stopped).for_each(end_worker);
    Some(workers)
}

/// 等这几个队员的会话都没了，最多 [`PART_WAIT`] 秒
fn parted(workers: &[WorkerRec]) -> bool {
    let end = monotonic() + PART_WAIT;
    while workers.iter().any(running) {
        if monotonic() >= end {
            return false;
        }
        sleep(0.1);
    }
    true
}

/// 领队的会话要结束了（remote/host/job.rs）：叫队员都收场，等它们走了才回来。返回叫它们以前各在做什么
pub fn part(id: &str) -> Crew {
    let were = crew(id);
    parted(&dismiss(id).unwrap_or_default());
    were
}

/// `swarm-end 编号`：领队退出了（bash 的 `run_account` 收尾）。记下协作结束了，结束全部队员（worktree、分支、对话都留着）；
/// 有过队员的话说一句（给 bash 原样打出来）
pub fn cmd_swarm_end(args: &[String]) -> R<()> {
    arity("cmd_swarm_end", args, 1, 1)?;
    let workers = dismiss(&args[0]).unwrap_or_default();
    if workers.is_empty() {
        return Ok(());
    }
    if workers.iter().any(|w| !w.branch.is_empty()) {
        crate::out!(
            "{} 个队员都结束了，worktree 和分支留着：cca swarm list 看，合并完了 cca swarm clean {} 清掉",
            workers.len(),
            &args[0][..8.min(args[0].len())]
        );
    } else {
        crate::out!("{} 个队员都结束了", workers.len());
    }
    Ok(())
}

/// 这台机器上一个会话的样子（找不到是 None）
fn session_of(w: &WorkerRec) -> Option<Status> {
    match local::ask_status(&local::dir(), &mcp::sock_of(w)) {
        Asked::Alive(st) if st.meta.sid == w.sid => Some(*st),
        _ => None,
    }
}

/// 它的会话还在（一时没答的算在）
fn running(w: &WorkerRec) -> bool {
    match local::ask_status(&local::dir(), &mcp::sock_of(w)) {
        Asked::Alive(st) => st.meta.sid == w.sid,
        Asked::Busy => true,
        Asked::Gone => false,
    }
}

fn active(sw: &Swarm) -> bool {
    !sw.ended && state::lead_alive(&sw.lead)
}

/// 队员这一轮怎么样了，给人看的说法（`cca swarm list`）：和 Mac App 的 `Texts.swarmTurn` 一字不差（两个手机的同名几个也一样）；
/// 认不出的当在干活
fn turn_word(state: &str, limit: bool, code: Option<i64>) -> String {
    match state {
        "starting" => "刚起来".into(),
        "done" => "做完了".into(),
        "ask" => "在等你".into(),
        "failed" if limit => "额度用完".into(),
        "failed" => "出错了".into(),
        "ended" => code.map_or_else(|| "已退出".to_string(), |c| format!("已退出（{c}）")),
        "stopped" => "已结束".into(),
        "gone" => "会话没了".into(),
        _ => "在干活".into(),
    }
}

/// 领队、队员是终端里的会话：给人看的写程序名（Claude Code、Codex、Antigravity）；认不出的原样
fn product_of(tool: &str) -> &str {
    quota::tool_named(tool).map_or(tool, |x| x.product)
}

/// `swarm-list [--json]`：这台机器上记着的协作和它们的队员。--json 给 App（PROTOCOL 9.6：状态是 `TURN_STATES` 加 stopped、gone），
/// 不带是给人看的（状态、程序的叫法照 App 的）
pub fn cmd_swarm_list(args: &[String]) -> R<()> {
    arity("cmd_swarm_list", args, 0, 1)?;
    let as_json = args.first().is_some_and(|a| a == "--json");
    let all = state::all();
    let docs = List::new();
    let mut lines: Vec<String> = Vec::new();
    for sw in &all {
        let on = active(sw);
        lines.push(format!(
            "{}  {}  领队 {} · {}  {}",
            sw.id,
            if on { "进行中" } else { "已结束" },
            quota::shown(&sw.lead.key),
            product_of(&sw.lead.tool),
            sw.dir
        ));
        let workers = List::new();
        for w in &sw.workers {
            let st = if w.stopped { None } else { session_of(w) };
            let turn = st.as_ref().and_then(|s| s.turn.clone());
            let state = match (&st, &turn) {
                _ if w.stopped => "stopped",
                (Some(_), Some(t)) => t.state,
                (Some(_), None) => "working",
                (None, _) => "gone",
            };
            let limit = turn.as_ref().is_some_and(|t| t.limit && t.state == "failed");
            let word = turn_word(state, limit, turn.as_ref().and_then(|t| t.code));
            let line = format!("    {}  {} · {}  {word}  {}", w.name, quota::shown(&w.key), product_of(&w.tool), w.branch);
            lines.push(line.trim_end().to_string());
            workers.push(dict! {
                "name" => w.name.as_str(), "tool" => w.tool.as_str(), "account" => quota::shown(&w.key), "state" => state,
                "sid" => w.sid.as_str(), "branch" => w.branch.as_str(), "dir" => w.dir.as_str(), "since_epoch" => w.since,
                "limit" => limit, "model" => w.model.as_str(), "kind" => w.kind.as_str(),
            });
        }
        // 看板最新一条的编号、文件（界面 App 盯着它，变了再要 `swarm board --json`）
        docs.push(dict! {
            "id" => sw.id.as_str(), "dir" => sw.dir.as_str(), "repo" => sw.repo.as_str(), "active" => on, "max" => sw.max as i64,
            "since_epoch" => sw.since, "lead" => dict! { "tool" => sw.lead.tool.as_str(), "account" => quota::shown(&sw.lead.key) },
            "workers" => workers, "board" => board::latest(&sw.id), "board_file" => board::path_of(&sw.id),
        });
    }
    if as_json {
        let doc = dict! { "version" => 1, "kind" => "swarms", "generated_epoch" => time(), "swarms" => docs };
        crate::out!("{}", json::dumps(&V::Dict(doc), json::LINE));
        return Ok(());
    }
    if all.is_empty() {
        crate::out!("这台机器上没有协作");
        return Ok(());
    }
    for line in lines {
        crate::out!("{line}");
    }
    Ok(())
}

// --- 远程管理（remote/ops.rs 的 MANAGE `swarm_board`、`swarm_route`）给手机的 ----------------------------------------------------------

/// 手机一次最多要几条看板
const PHONE_BOARD: usize = 60;

/// 一次协作的领队：(工具, 账号表的键)；没有这次协作是 None（手机看不看得到照领队的账号算）
pub fn lead_of(id: &str) -> Option<(String, String)> {
    if !crate::cmd::remote::SwarmTag::id_ok(id) {
        return None;
    }
    state::load(id).map(|sw| (sw.lead.tool.clone(), sw.lead.key.clone()))
}

/// 手机要的看板：since 以后最新的那些（最多 `PHONE_BOARD` 条），或者一条的全文（entry）；没有这一条是 None
pub fn phone_board(id: &str, since: i64, entry: Option<i64>) -> Option<crate::py::obj::Dict> {
    match entry {
        Some(n) => board::entry_doc(id, n).map(|d| dict! { "entry" => d }),
        None => Some(dict! { "board" => board::board_doc(id, since, PHONE_BOARD) }),
    }
}

/// 判别器的偏好表（给界面 App、手机的那一份）
pub fn route_doc() -> crate::py::obj::Dict {
    route::table().doc()
}

/// 这一类认不认得
pub fn route_kind_ok(k: &str) -> bool {
    route::kind_ok(k)
}

/// 改一类的先后（models 空的是不排先后）、回到 cca 默认的（kind 是 None）
pub fn route_change(kind: Option<&str>, models: &[String]) -> Result<(), String> {
    match kind {
        Some(k) => route::set_kind(k, models),
        None => route::reset(),
    }
}

/// 编号或者它的开头找一次协作；没有、不止一个都报错退出
pub(super) fn swarm_named(q: &str) -> R<Swarm> {
    let hits: Vec<Swarm> = state::all().into_iter().filter(|s| !q.is_empty() && s.id.starts_with(q)).collect();
    match hits.len() {
        1 => Ok(hits.into_iter().next().unwrap_or_else(|| unreachable!())),
        0 => die(format!("没有编号以 {q} 开头的协作（cca swarm list 看有哪些）")),
        _ => die(format!("编号以 {q} 开头的协作不止一个：多写几位")),
    }
}

/// 一次协作给人看的一句：编号、领队、文件夹，还算数的队员
fn swarm_desc(sw: &Swarm) -> String {
    let lead = quota::tool_named(&sw.lead.tool).map_or(sw.lead.tool.as_str(), |x| x.product);
    let names: Vec<&str> = sw.live().map(|w| w.name.as_str()).collect();
    let workers = if names.is_empty() { "没有队员".to_string() } else { format!("队员 {}", names.join("、")) };
    let on = if active(sw) { "进行中" } else { "已结束" };
    format!("协作 {}（{on}；领队 {} · {lead}，{}）：{workers}", &sw.id[..8], quota::shown(&sw.lead.key), sw.dir)
}

/// `swarm-stop [--show] 编号 [队员]`：结束一个队员（名额空出来）；不给队员是结束整个协作：全部队员，在会话宿主里的领队也结束。
/// --show 只找（bash 先问用户）：输出「完整的编号<TAB>给人看的一句」
pub fn cmd_swarm_stop(args: &[String]) -> R<()> {
    let (show, args) = match args.split_first() {
        Some((f, rest)) if f == "--show" => (true, rest),
        _ => (false, args),
    };
    arity("cmd_swarm_stop", args, 1, 2)?;
    let sw = swarm_named(&args[0])?;
    if show {
        let desc = match args.get(1) {
            None => swarm_desc(&sw),
            Some(name) => {
                let Some(w) = sw.worker(name) else { return die(format!("这次协作里没有叫 {name} 的队员")) };
                let tool = quota::tool_named(&w.tool).map_or(w.tool.as_str(), |x| x.product);
                let branch = if w.branch.is_empty() { String::new() } else { format!("，分支 {}", w.branch) };
                format!("协作 {} 的队员 {}（{} · {tool}{branch}）", &sw.id[..8], w.name, quota::shown(&w.key))
            }
        };
        crate::out!("{}\t{}", sw.id, desc);
        return Ok(());
    }
    if let Some(name) = args.get(1) {
        let Some(w) = sw.worker(name) else { return die(format!("这次协作里没有叫 {name} 的队员")) };
        end_worker(w);
        let name = name.clone();
        state::locked(&sw.id, |s| {
            if let Some(x) = s.workers.iter_mut().rev().find(|x| x.name == name) {
                x.stopped = true;
            }
        });
        return Ok(());
    }
    dismiss(&sw.id);
    // 领队在会话宿主里（`--swarm 编号:lead`）：也结束它
    for s in local::sessions(false) {
        if s.meta.swarm.as_ref().is_some_and(|t| t.id == sw.id && !t.worker) {
            let _ = local::tell(&local::dir(), &format!("{}.sock", local::short(&s.meta.sid)), local::END, b"", None, 0.0);
        }
    }
    Ok(())
}

/// `swarm-clean 编号`：清掉结束了的协作留下的（[`clean`]）。还在进行的不清。说清楚了什么、留了什么
pub fn cmd_swarm_clean(args: &[String]) -> R<()> {
    arity("cmd_swarm_clean", args, 1, 1)?;
    let sw = swarm_named(&args[0])?;
    if active(&sw) {
        return die("这次协作还在进行（领队还开着）：先结束它（cca swarm stop）");
    }
    clean(&sw, |said| crate::out!("{said}"));
    Ok(())
}

/// 定时任务开的协作（remote/schedule/branch.rs 的 `sweep`）：那一次收拾掉了，留下的照 `swarm-clean` 清一遍，不用人来一个个清。还开着的不管
pub fn tidy(id: &str) {
    if let Some(sw) = state::load(id).filter(|sw| !active(sw)) {
        clean(&sw, |_| {});
    }
}

/// 领队直接在你的文件夹里做的（定时任务关掉了「单独的分支」）：队员的改动各在哪里；没有的是空的
pub fn left(id: &str) -> String {
    let Some(sw) = state::load(id).filter(|sw| !sw.repo.is_empty()) else { return String::new() };
    let all = sw.workers.iter().filter(|w| !w.branch.is_empty()).map(|w| (w.dir.clone(), w.branch.clone()));
    scheduled_apart(&sw.repo, &all.collect::<Vec<_>>(), "在")
}

/// 清掉一次协作留下的：队员的 worktree 收掉（没提交的、只在那里有的，或者有人在里面开着程序的，整个留着，说为什么），分支上没有别处没有的提交的也
/// 收掉（有的留着：那是队员的活）；都收掉了记录也删掉
fn clean(sw: &Swarm, say: impl Fn(String)) {
    sw.workers.iter().filter(|w| running(w)).for_each(end_worker);
    parted(&sw.workers);
    let all: Vec<&WorkerRec> = sw.workers.iter().filter(|w| !w.branch.is_empty()).collect();
    let gone = !path::isdir(&sw.repo);
    // 在定时任务单独检出来的那一份里的：它收拾掉了，队员的也跟着没了
    if gone && !all.is_empty() && !scheduled_swept(&sw.repo) {
        say(format!("仓库不在了（{}）：队员的 worktree、分支没有动", sw.repo));
    }
    let mut kept = 0;
    for w in all.into_iter().filter(|_| !gone) {
        match scheduled_retire(&sw.repo, &w.dir, &w.branch, w.since, &sw.base) {
            Ok(left) if left.is_empty() => {}
            Ok(left) => say(format!("删了 {} 的 worktree，分支 {} 上有提交，留着", w.name, left.join("、"))),
            Err(why) => {
                say(format!("留着 {}：{why}（{}）", w.name, w.dir));
                kept += 1;
            }
        }
    }
    if kept == 0 {
        let _ = std::fs::remove_dir_all(state::dir_of(&sw.id));
        say(format!("清好了：协作 {} 的记录也删了", sw.id));
    }
}

#[cfg(test)]
mod tests {
    use super::{product_of, specs_of, turn_word};

    #[test]
    fn list_words_follow_the_app() {
        // 和 Mac App 的 Texts.swarmTurn 一样的说法；状态码不给人看
        let words: Vec<String> =
            ["starting", "working", "done", "ask", "stopped", "gone"].iter().map(|s| turn_word(s, false, None)).collect();
        assert_eq!(words, ["刚起来", "在干活", "做完了", "在等你", "已结束", "会话没了"]);
        assert_eq!(turn_word("failed", true, None), "额度用完");
        assert_eq!(turn_word("failed", false, None), "出错了");
        assert_eq!(turn_word("ended", false, Some(3)), "已退出（3）");
        assert_eq!(turn_word("ended", false, None), "已退出");
        assert_eq!(turn_word("later-state", false, None), "在干活", "认不出的当在干活（App 也是）");
        // 会话写程序名
        assert_eq!(["claude", "codex", "agy", "other"].map(product_of), ["Claude Code", "Codex", "Antigravity", "other"]);
    }

    #[test]
    fn allow_lists_split_only_before_a_tool() {
        assert_eq!(specs_of("claude:a,codex:b"), ["claude:a", "codex:b"]);
        assert_eq!(specs_of("claude:a,b, agy:c"), ["claude:a,b", " agy:c"], "别名里的逗号不拆，逗号后面的空格由调用的去掉");
        assert_eq!(specs_of("codex:x,Claude:y"), ["codex:x,Claude:y"], "工具名照 tool_named 认：大小写要对");
        assert_eq!(specs_of("claude:0123456789abcdef"), ["claude:0123456789abcdef"]);
        assert_eq!(specs_of(",claude:a,"), ["", "claude:a,"], "空的那一项、多写的逗号由调用的去掉");
    }
}
