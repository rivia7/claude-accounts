//! 续接以前的会话（`cca resume`；App「会话与评审」里的「续接」、手机上的都是它，docs/dev/accounts.md「续接以前的会话」）：照发布的会话
//! 用量（cost/session-usage.json）、并行评审的记录（review/log.rs：折合金额关着时也有）和定时任务的记录（remote/schedule/again.rs）认出近 30 天的一个
//! 会话是哪种工具的、原来在哪个文件夹、用的是哪个账号，给出在那里用那个账号接着它的参数。
//!
//! - 用哪个账号：最后用它的那个。不在账号表里了（`gone`）、Team 不再分配还没定删除还是保留（`dropped`）、认不出是谁的（`unknown`）要先选一个
//! - 别的账号接着：Claude Code 的复制一份去掉原来账号的记号（启动时 `py claude-resume`，resume.rs），Codex 的 `fork`，agy 的对话各账号共用、
//!   接着同一个
//! - 不能续接的：评审自己的对话、会话记录已经没了的（`cost_sessions[].resume` 是 null）；还开着的（两边会往同一份记录里写）

use super::codex_resume::{ago, lines, path_tail};
use super::cost::{agy as agy_db, cost_on, sessions_view, Published, SessOrder};
use super::fingerprint::sample::claude_slug;
use super::remote::ScheduledRuns;
use super::review::{self, logs, Links, Logged};
use super::session::cli_open_all;
use super::settings::home_tilde;
use super::{arity, codex_resume, fail_event, Cmd};
use crate::core::base::{sh, sh_array};
use crate::core::ctx::{ctx, team_dropped_open};
use crate::core::model::{acct_id, adir, cfg_load, name_of};
use crate::core::tool::{agy, claude, codex, t, tools, Kind, Tool, Using};
use crate::dict;
use crate::py::obj::{Dict, V};
use crate::py::time::time;
use crate::py::url::unquote;
use crate::py::{die, fs, json, path, text, R};
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read};

pub const CMDS: &[Cmd] =
    &[Cmd::all("past-find", cmd_past_find), Cmd::all("past-list", cmd_past_list), Cmd::all("past-args", cmd_past_args)];

/// `cca resume` 不写会话时列最近的几个（三种工具一起）
const LIST: usize = 50;
/// 照会话 id 的开头找，最少写几个字
const PREFIX_MIN: usize = 4;
/// Claude Code 会话记录开头读这么长找它在哪个文件夹起的（每一行都带着当时的 cwd；头几行可能是粘贴进来的一大段）
const HEAD_MAX: u64 = 4 << 20;

/// 一个会话最后是哪个账号在用：账号表里的键（不在账号表里了是 None），怎么叫（邮箱，评审的记录里是那时的名字；第三方 API 账号没有邮箱）
pub type Last = (Option<String>, Option<String>);

/// 说一个会话怎么续接要看的：Team 不再分配、还没定删除还是保留的账号，现在开着的会话，各个会话最后是谁在用
pub struct Desk {
    /// (工具名, 账号目录名)
    dropped: HashSet<(&'static str, String)>,
    /// `工具:会话 id`
    open: HashSet<String>,
    /// 会话记录已经没了的（同上；`Published::gone`）
    gone: HashSet<String>,
    /// 同上。用量里的（`Published::last`）先算：Antigravity 换了账号接着的还是同一个会话，评审的记录（`review::last`）里写的是评审那时的账号；
    /// 用量里没有、认不出是谁的照评审的记录
    last: HashMap<String, Last>,
}

impl Desk {
    pub fn new(c: &Dict, open: HashSet<String>, published: &Published, logged: &[Logged]) -> Desk {
        let mut last = review::last(logged);
        last.extend(published.last());
        Desk { dropped: dropped(c), open, gone: published.gone(), last }
    }

    /// 现在的（各张账号表要先读好：`ctx`、`gui_snapshot`）；logged 是评审的记录（`logs`）
    pub fn now(logged: &[Logged]) -> R<Desk> {
        Ok(Desk::new(&cfg_load()?, cli_open_all(), &Published::load(), logged))
    }

    /// 定时任务跑过的也算上：用量、评审的记录里都没有的照它记的
    pub fn with(mut self, ran: &ScheduledRuns) -> Desk {
        for (id, last) in ran.last() {
            self.last.entry(id).or_insert(last);
        }
        self
    }

    pub fn gone(&self, tool: &Tool, id: &str) -> bool {
        self.gone.contains(&format!("{}:{id}", tool.name))
    }

    /// PROTOCOL 2.2 的 `cost_sessions[].resume`、`reviews[].resume`（同一个会话在两处说的一样）：account 是用哪个账号续接（账号表里的键），
    /// null 是要先选一个，why 说为什么，was 是原来的账号怎么叫；running 是现在开着
    pub fn resume(&self, tool: &'static Tool, id: &str) -> Dict {
        let key = format!("{}:{id}", tool.name);
        let last = self.last.get(&key);
        let (account, was) = last.map(|(a, w)| (a.as_deref(), w.as_deref())).unwrap_or_default();
        let why = match account {
            Some(key) if self.dropped.contains(&(tool.name, acct_id(key, tool))) => Some("dropped"),
            Some(_) => None,
            None if last.is_some() => Some("gone"),
            None => Some("unknown"),
        };
        let some = |x: Option<&str>| x.map_or(V::None, V::from);
        dict! {
            "account" => some(account.filter(|_| why.is_none())), "why" => some(why), "was" => some(was.filter(|_| why.is_some())),
            "running" => self.open.contains(&key),
        }
    }
}

#[cfg(test)]
impl Desk {
    pub fn test(last: &[(&str, Last)]) -> Desk {
        let last = last.iter().map(|(id, l)| (id.to_string(), l.clone())).collect();
        Desk { dropped: HashSet::new(), open: HashSet::new(), gone: HashSet::new(), last }
    }
}

/// Team 不再分配、还没定删除还是保留的账号：(工具名, 账号目录名)。续接时不接着用它，也不拿它当能选的账号：先定了保留再说。c 是 config.json
/// （对过账的：`ctx`）
pub fn dropped(c: &Dict) -> HashSet<(&'static str, String)> {
    let of = |t: &'static Tool| team_dropped_open(&t.state(c, false)).keys().into_iter().map(|id| (t.name, id.to_string()));
    tools().iter().flat_map(of).collect()
}

/// 找到的一个会话
#[derive(Clone, Debug, PartialEq)]
pub struct Past {
    pub tool: Kind,
    pub id: String,
    /// 内容简介（没有是空的）
    pub topic: String,
    /// 在哪个文件夹打开；空的是不知道（Antigravity 的有的没记）
    pub dir: String,
    /// 用哪个账号（账号表里的键）；空的是要先选一个，为什么见 why、原来的账号怎么叫见 was
    pub account: String,
    pub why: String,
    pub was: String,
}

/// 续接不了
#[derive(Clone, Debug, PartialEq)]
pub enum Miss {
    /// 没有这个会话、记录已经没了
    NoRecord(String),
    /// 还开着
    Running,
    /// 原来的文件夹不在了；空的是没记下在哪（只有手机上不行：终端里就在当前文件夹打开）
    NoDir(String),
}

impl Miss {
    /// 失败的原因码（PROTOCOL 4.1 的 fail、LAUNCHED 的 code）
    pub fn code(&self) -> &'static str {
        match self {
            Miss::NoRecord(_) => "no_record",
            Miss::Running => "running",
            Miss::NoDir(_) => "no_dir",
        }
    }

    pub fn text(&self) -> String {
        match self {
            Miss::NoRecord(why) => why.clone(),
            Miss::Running => "这个会话还开着：先关掉那一边的，再续接".into(),
            Miss::NoDir(dir) if dir.is_empty() => "没有记下这个会话原来在哪个文件夹：只能在电脑的终端里续接（cca resume）".into(),
            Miss::NoDir(dir) => format!("这个会话原来的文件夹不在了：{}", home_tilde(dir)),
        }
    }
}

/// 近 30 天的会话（`cost_sessions[]` 那样的一项；只在评审、定时任务的记录里有的少几项），最后使用的在前：只要 only 这种工具的（None：都要）。
/// 各张账号表要先读好（`ctx`）
pub fn sessions(only: Option<&Tool>) -> R<Vec<Dict>> {
    let names: Vec<&str> = tools().iter().filter(|t| only.is_none_or(|o| o.kind == t.kind)).map(|t| t.name).collect();
    let (logged, ran) = (logs(), ScheduledRuns::load());
    let desk = Desk::now(&logged)?.with(&ran);
    let rows = sessions_view(&names, usize::MAX, time(), SessOrder::Recent, &Links::new(&logged), &desk);
    let mut rows: Vec<Dict> = rows.iter().filter_map(|r| r.as_dict()).collect();
    let key = |r: &Dict| (r.str("tool"), r.str("id"));
    let mut known: HashSet<_> = rows.iter().map(key).collect();
    let more = review::sessions(&logged, &desk).into_iter().chain(ran.sessions(&desk));
    let more = more.filter(|r| r.str("tool").is_some_and(|t| names.contains(&&*t)));
    rows.extend(more.filter(|r| known.insert(key(r))));
    let last = |r: &Dict| r.get("last_epoch").and_then(|z| z.as_num()).unwrap_or(0.0);
    rows.sort_by(|a, b| last(b).total_cmp(&last(a)));
    Ok(rows)
}

/// 照会话 id 找：一样的，没有时是只有一个以它开头的
fn pick<'a>(rows: &'a [Dict], id: &str) -> Result<&'a Dict, Miss> {
    let is = |r: &&Dict, f: fn(&str, &str) -> bool| r.str("id").is_some_and(|x| f(&x, id));
    if let Some(r) = rows.iter().find(|r| is(r, |x, id| x == id)) {
        return Ok(r);
    }
    let some: Vec<&Dict> = rows.iter().filter(|r| text::len(id) >= PREFIX_MIN && is(r, |x, id| x.starts_with(id))).collect();
    match some[..] {
        [r] => Ok(r),
        [] => Err(Miss::NoRecord(format!("没有找到会话 {id}（只认得近 30 天的）"))),
        _ => Err(Miss::NoRecord(format!("有 {} 个会话的 id 以 {id} 开头：多写几个字", some.len()))),
    }
}

/// 一行（`sessions` 的）：在哪个文件夹、用哪个账号接着它
pub fn look(r: &Dict) -> Result<Past, Miss> {
    let get = |d: &Dict, k: &str| d.str(k).map(|s| s.to_string()).unwrap_or_default();
    let gone = || Miss::NoRecord("这个会话的记录已经没了，不能续接".into());
    let id = get(r, "id");
    let tool = tools().iter().find(|t| *t.name == get(r, "tool")).ok_or_else(gone)?;
    if r.dict("review_of").is_some() {
        return Err(Miss::NoRecord("这是并行评审自己的对话，不能续接".into()));
    }
    let how = r.dict("resume").ok_or_else(|| if archived(tool, &id) { packed_away(&id) } else { gone() })?;
    if how.truthy("running") {
        return Err(Miss::Running);
    }
    let cwd = get(r, "cwd");
    let dir = match tool.kind {
        Kind::Claude => claude_dir(&id, &cwd).ok_or_else(gone)?,
        Kind::Codex if rollout(&id).is_none() => return Err(if archived(tool, &id) { packed_away(&id) } else { gone() }),
        Kind::Codex => cwd,
        Kind::Agy if !agy_db::conv_db(&agy_db::conv_dir(), &id).is_some_and(|db| path::isfile(&db)) => return Err(gone()),
        Kind::Agy => agy_dir(&id),
    };
    if !dir.is_empty() && !path::isdir(&dir) && !super::remote::scheduled_back(tool, &id, &dir) {
        return Err(Miss::NoDir(dir));
    }
    let (account, why, was) = (get(&how, "account"), get(&how, "why"), get(&how, "was"));
    Ok(Past { tool: tool.kind, topic: get(r, "topic"), id, dir, account, why, was })
}

fn packed_away(id: &str) -> Miss {
    Miss::NoRecord(format!("这个会话在 Codex 里归档了：先运行 codex unarchive {id}"))
}

/// 在账号 key 名下接着它：给工具的参数，和要说的一句（没有是空的；Claude Code 跨账号的由 `py claude-resume` 改参数、说）。Codex 的账号还没
/// 登录时看不出会话是不是别人的，先当成它自己的：`run_account` 登录以后照这里再定一遍（`PAST_RESUME`）
pub fn args(tool: &'static Tool, id: &str, key: &str) -> (Vec<String>, String) {
    let _using = Using::tool(tool);
    let (verb, note) = match tool.kind {
        Kind::Claude => ("--resume", String::new()),
        Kind::Agy => ("--conversation", String::new()),
        Kind::Codex if rollout(id).is_some_and(|p| codex_resume::foreign(&p, key)) => {
            ("fork", format!("跨账号续接：分叉一份到 {}，原来的不动", name_of(key)))
        }
        Kind::Codex => ("resume", String::new()),
    };
    (vec![verb.to_string(), id.to_string()], note)
}

// --- 原来在哪个文件夹 ------------------------------------------------------------------------------------------------------

/// Claude Code 的会话在哪个文件夹起的：`--resume` 只在当前文件夹的项目目录（`projects/<文件夹换过字的名字>/`）里找会话记录，所以要是名字
/// 对得上的那个——用量里记的 cwd 是第一条回复时的，对不上时照会话记录开头几行的。都对不上（路径太长，名字截短了）照用量里的。
/// 没有会话记录是 None；同一个会话有几份时照最后动过的那份
fn claude_dir(id: &str, cwd: &str) -> Option<String> {
    let root = path::join(&claude().master, "projects");
    let at = |p: &str| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let (project, record) = fs::listdir_sorted(&root)
        .ok()?
        .into_iter()
        .map(|d| (path::join_all(&[&root, &d, &format!("{id}.jsonl")]), d))
        .filter_map(|(p, d)| Some((at(&p)?, d, p)))
        .max()
        .map(|(_, d, p)| (d, p))?;
    let fits = |dir: &str| !dir.is_empty() && (claude_slug(dir) == project || claude_slug(&path::realpath(dir)) == project);
    if fits(cwd) {
        return Some(cwd.to_string());
    }
    let file = BufReader::new(std::fs::File::open(&record).ok()?.take(HEAD_MAX));
    let from_record = file
        .split(b'\n')
        .map_while(|l| l.ok())
        .filter_map(|l| json::loads_file_bytes(&l).ok()?.as_dict()?.str("cwd").map(|c| c.to_string()))
        .find(|c| fits(c));
    Some(from_record.unwrap_or_else(|| cwd.to_string()))
}

/// Codex 的会话记录（`sessions/年/月/日/rollout-<时间>-<会话 id>.jsonl`，压缩过的多一个 .zst）：日期从后往前找
fn rollout(id: &str) -> Option<String> {
    fn find(dir: &str, id: &str, depth: usize) -> Option<String> {
        fs::listdir_sorted(dir).ok()?.into_iter().rev().find_map(|n| {
            let p = path::join(dir, &n);
            let stem = n.strip_suffix(".zst").unwrap_or(&n).strip_suffix(".jsonl");
            match stem {
                Some(stem) => stem.strip_suffix(id).is_some_and(|head| head.ends_with('-')).then_some(p),
                None if depth < 4 => find(&p, id, depth + 1),
                None => None,
            }
        })
    }
    find(&path::join(&codex().master, "sessions"), id, 0)
}

/// Codex 的会话是不是归档了
fn archived(tool: &Tool, id: &str) -> bool {
    let dir = path::join(&tool.master, "archived_sessions");
    let named =
        |n: &String| n.strip_suffix(".zst").unwrap_or(n).strip_suffix(&format!("{id}.jsonl")).is_some_and(|h| h.ends_with('-'));
    tool.kind == Kind::Codex && fs::listdir_sorted(&dir).is_ok_and(|names| names.iter().any(named))
}

/// Antigravity 的会话在哪个文件夹：各账号（和共享目录）的 `conversation_summaries.db` 记着（`workspace_uris`，几个时是头一个）；没记是空的
fn agy_dir(id: &str) -> String {
    let tool = agy();
    let _using = Using::tool(tool);
    let keys = tool.tab().map(|t| t.keys()).unwrap_or_default();
    let homes = keys.iter().map(|k| path::join(&adir(k), tool.sub)).chain([tool.master.clone()]);
    homes
        .map(|home| path::join_all(&[&home, "antigravity-cli", "conversation_summaries.db"]))
        .filter(|db| path::isfile(db))
        .find_map(|db| agy_db::workspace(&db, id).and_then(|uris| folder(&uris)))
        .unwrap_or_default()
}

/// `["file:///work/app"]` → /work/app
fn folder(uris: &str) -> Option<String> {
    let first = json::loads(uris).ok()?.as_list()?.items().into_iter().next()?;
    let dir = unquote(first.as_str()?.strip_prefix("file://")?);
    dir.starts_with('/').then_some(dir)
}

// --- 子命令 ----------------------------------------------------------------------------------------------------------------

fn fail<T>(miss: &Miss) -> R<T> {
    fail_event(miss.code(), &miss.text());
    die(miss.text())
}

/// `past-find 会话id [工具]`：给 bash `eval` 的赋值。PAST_KEY 空着是要先选一个账号，PAST_WHY 说为什么（一句话）；PAST_DIR 空着是不知道
/// 原来在哪个文件夹。续接不了的说为什么、退出码 1
pub fn cmd_past_find(args: &[String]) -> R<()> {
    arity("cmd_past_find", args, 1, 2)?;
    ctx()?;
    let only = args.get(1).and_then(|n| tools().iter().find(|t| t.name == n));
    let rows = sessions(only)?;
    let p = match pick(&rows, &args[0]).and_then(look) {
        Ok(p) => p,
        Err(Miss::NoRecord(why)) if !cost_on() => {
            return fail(&Miss::NoRecord(format!("{why}。折合金额关着，只认得关掉以前统计过的、并行评审评过的和定时任务的")))
        }
        Err(miss) => return fail(&miss),
    };
    let tool = tools().iter().find(|t| t.kind == p.tool).expect("三种工具里的");
    sh(&[
        ("PAST_TOOL", tool.name),
        ("PAST_ID", &p.id),
        ("PAST_TOPIC", &p.topic),
        ("PAST_DIR", &p.dir),
        ("PAST_KEY", &p.account),
        ("PAST_WHY", &if p.account.is_empty() { why_text(&p.why, &p.was) } else { String::new() }),
    ]);
    Ok(())
}

/// 为什么要先选一个账号
pub fn why_text(why: &str, was: &str) -> String {
    let who = if was.is_empty() { "原来的账号".to_string() } else { format!("原来的账号 {was} ") };
    match why {
        "dropped" => format!("{who}Team 不再分配了"),
        "gone" => format!("{who}不在账号列表里了"),
        _ => "认不出原来用的是哪个账号".into(),
    }
}

/// `past-args 账号键 会话id`（当前工具是它的工具）：PAST_ARGS 是给工具的参数，PAST_NOTE 是要说的一句
pub fn cmd_past_args(argv: &[String]) -> R<()> {
    arity("cmd_past_args", argv, 2, 2)?;
    ctx()?;
    let (args, note) = args(t(), &argv[1], &argv[0]);
    sh_array("PAST_ARGS", &args);
    sh(&[("PAST_NOTE", &note)]);
    Ok(())
}

/// `past-list 宽度 [工具]`：最近能续接的会话，一行一个「会话 id<TAB>给人看的一行」（choose_opt 的一项）
pub fn cmd_past_list(args: &[String]) -> R<()> {
    arity("cmd_past_list", args, 1, 2)?;
    ctx()?;
    let only = args.get(1).and_then(|n| tools().iter().find(|t| t.name == n));
    let cols = args[0].parse::<usize>().unwrap_or(80).max(40);
    let can = |r: &Dict| r.dict("resume").is_some_and(|how| !how.truthy("running"));
    let rows: Vec<Dict> = sessions(only)?.into_iter().filter(can).take(LIST).collect();
    for (r, line) in rows.iter().zip(list_lines(&rows, only.is_none(), cols, time())) {
        crate::out!("{}\t{}", r.str("id").unwrap_or_default(), line);
    }
    Ok(())
}

/// 列表的各行：多久以前、哪个程序的（product）、哪个账号的、在哪个文件夹、内容
fn list_lines(rows: &[Dict], product: bool, cols: usize, now: f64) -> Vec<String> {
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            let how = r.dict("resume").unwrap_or_default();
            let who = match (how.str("account"), how.str("was")) {
                (Some(key), _) => name_of(&key),
                (None, was) => was.map(|w| w.to_string()).unwrap_or_default(),
            };
            let program = tools().iter().find(|t| r.str("tool").as_deref() == Some(t.name)).map_or("", |t| t.product);
            vec![
                ago(now - r.get("last_epoch").and_then(|z| z.as_num()).unwrap_or(now)),
                if product { program.to_string() } else { String::new() },
                text::fit(&who, (cols / 5).clamp(8, 24), false),
                path_tail(home_tilde(&r.str("cwd").unwrap_or_default()), (cols / 4).clamp(8, 30)),
            ]
        })
        .collect();
    let topics: Vec<String> = rows.iter().map(|r| r.str("topic").map(|t| t.to_string()).unwrap_or_default()).collect();
    lines(&cells, &topics.iter().map(String::as_str).collect::<Vec<_>>(), cols)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(tool: &str, id: &str, resume: V) -> Dict {
        dict! { "tool" => tool, "id" => id, "topic" => "修登录", "cwd" => "/work", "last_epoch" => 100, "resume" => resume }
    }

    fn how(account: V, why: V, was: V, running: bool) -> V {
        V::Dict(dict! { "account" => account, "why" => why, "was" => was, "running" => running })
    }

    /// 用最后用它的账号；不在账号表里了、Team 不再分配了、认不出的要先选一个
    #[test]
    fn whose_account() {
        let used = |key: &str, was: &str| {
            let some = |s: &str| (!s.is_empty()).then(|| s.to_string());
            (some(key), some(was))
        };
        let desk = Desk {
            dropped: HashSet::from([("claude", acct_id("bob(bob@example.com)", claude()))]),
            open: HashSet::from(["claude:s1".to_string()]),
            gone: HashSet::from(["codex:s1".to_string()]),
            last: HashMap::from([
                ("claude:s1".to_string(), used("alice(alice@example.com)", "alice@example.com")),
                ("claude:s2".to_string(), used("bob(bob@example.com)", "bob@example.com")),
                ("claude:s3".to_string(), used("", "carol@example.com")),
                ("claude:s4".to_string(), used("", "")),
                ("codex:s2".to_string(), used("bob(bob@example.com)", "bob@example.com")),
            ]),
        };
        let of = |tool, id: &str| json::dumps(&V::Dict(desk.resume(tool, id)), json::LINE);
        assert_eq!(of(claude(), "s1"), r#"{"account": "alice(alice@example.com)", "why": null, "was": null, "running": true}"#);
        assert!(desk.gone(codex(), "s1") && !desk.gone(claude(), "s1"));
        assert_eq!(of(claude(), "s2"), r#"{"account": null, "why": "dropped", "was": "bob@example.com", "running": false}"#);
        assert_eq!(of(claude(), "s3"), r#"{"account": null, "why": "gone", "was": "carol@example.com", "running": false}"#);
        assert_eq!(of(claude(), "s4"), r#"{"account": null, "why": "gone", "was": null, "running": false}"#);
        assert_eq!(of(claude(), "s5"), r#"{"account": null, "why": "unknown", "was": null, "running": false}"#);
        // 别的工具里同一个邮箱的账号、同一个 id 的会话各算各的
        assert_eq!(of(codex(), "s2"), r#"{"account": "bob(bob@example.com)", "why": null, "was": null, "running": false}"#);
        assert_eq!(of(codex(), "s1"), r#"{"account": null, "why": "unknown", "was": null, "running": false}"#);
    }

    /// 会话 id 写全、只写开头都找得到；开头有几个一样的、太短的不猜
    #[test]
    fn by_id_or_its_start() {
        let rows = [row("claude", "0a0a-1", V::None), row("codex", "0a0a-12", V::None), row("agy", "bbbb-1", V::None)];
        let id = |q: &str| pick(&rows, q).map(|r| r.str("id").unwrap().to_string());
        assert_eq!(id("0a0a-1").as_deref(), Ok("0a0a-1"), "写全了的先算，哪怕它也是别的开头");
        assert_eq!(id("bbbb").as_deref(), Ok("bbbb-1"));
        assert!(matches!(id("0a0a"), Err(Miss::NoRecord(why)) if why.contains("2 个")));
        assert!(matches!(id("bbb"), Err(Miss::NoRecord(_))), "太短");
        assert!(matches!(id("cccc"), Err(Miss::NoRecord(why)) if why.contains("cccc")));
    }

    /// 不能续接的说清楚为什么
    #[test]
    fn what_cannot_be_resumed() {
        assert!(matches!(look(&row("claude", "no-such-session", V::None)), Err(Miss::NoRecord(_))));
        let open = row("claude", "s1", how(V::None, V::None, V::None, true));
        assert_eq!(look(&open), Err(Miss::Running));
        let review = row("codex", "s1", V::None);
        review.set("review_of", dict! { "session" => "s0" });
        assert!(matches!(look(&review), Err(Miss::NoRecord(why)) if why.contains("并行评审")));
        assert_eq!((Miss::Running.code(), Miss::NoDir("/x".into()).code()), ("running", "no_dir"));
    }

    #[test]
    fn folders_of_antigravity() {
        assert_eq!(folder(r#"["file:///work/my%20app"]"#).as_deref(), Some("/work/my app"));
        assert_eq!(folder(r#"["file:///a","file:///b"]"#).as_deref(), Some("/a"));
        for bad in ["", "[]", "null", r#"["https://example.com/a"]"#, r#"["file://host/a"]"#, "[1]"] {
            assert_eq!(folder(bad), None, "{bad}");
        }
    }

    #[test]
    fn the_list() {
        let rows = [
            row("claude", "s1", how(V::from("alice(alice@example.com)"), V::None, V::None, false)),
            row("agy", "s2", how(V::None, V::from("gone"), V::from("carol@example.com"), false)),
        ];
        rows[1].set("cwd", V::None);
        assert_eq!(
            list_lines(&rows, true, 90, 3700.0),
            ["1 小时前  Claude Code  alice              /work  修登录", "1 小时前  Antigravity  carol@example.com         修登录"]
        );
        assert!(list_lines(&rows, false, 40, 3700.0).iter().all(|l| crate::py::uni::width(l) <= 40));
    }

    #[test]
    fn why_an_account_is_asked() {
        assert_eq!(why_text("gone", "a@example.com"), "原来的账号 a@example.com 不在账号列表里了");
        assert_eq!(why_text("gone", ""), "原来的账号不在账号列表里了");
        assert_eq!(why_text("dropped", "a@example.com"), "原来的账号 a@example.com Team 不再分配了");
        assert_eq!(why_text("unknown", ""), "认不出原来用的是哪个账号");
    }
}
