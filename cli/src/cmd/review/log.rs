//! 评审的记录：哪个会话请谁评过、每一次的结果（`~/.cca/review/log/<会话 id>.json`，600；30 天没有新的就删）。会话是三种工具的：Claude Code
//! 的会话 id、Codex 的 thread id、agy 的对话 id（`tool` 记着是哪种，旧的记录没有这一项：都是 Claude Code 的）。`cca reviewer log`、各个 App 的
//! 评审导图（`map`）、会话用量里谁评了谁（`Links`）照它。只有时间、结果、几条，没有对话和意见的内容；内容简介是工具自己给会话起的标题（cmd/topic.rs）。

use super::agent::Actual;
use super::{knobs_line, Picked, AREA};
use crate::cmd::past::{Desk, Last};
use crate::core::model::{acct_id, name_of};
use crate::core::tool::{claude, tools, Tool};
use crate::dict;
use crate::out;
use crate::py::obj::{Dict, List, V};
use crate::py::time::{strftime_local, time};
use crate::py::{exit, fs, json, path, R};
use std::collections::HashMap;

/// 留多久（秒）、最多留几个会话
const KEEP: f64 = 30.0 * 86400.0;
const SESSIONS_MAX: usize = 500;
/// 一个评审的对话里最多留最后几次；一个会话最多留几个评审的对话
const ROUNDS_MAX: usize = 100;
const TALKS_MAX: usize = 20;
/// 给 App 的导图（`_gui state` 每次都带着）：最多几个会话，一个会话最后请的几个评审，各自最后几次
const MAP_SESSIONS: usize = 50;
const MAP_TALKS: usize = 6;
const MAP_ROUNDS: usize = 20;

/// 一次评审的结果
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    /// 没问题
    Clean,
    /// 有确凿的问题
    Found,
    /// 只有待核实的
    Suspect,
    /// 没评成
    Failed,
}

impl Outcome {
    const ALL: [(Outcome, &'static str); 4] =
        [(Outcome::Clean, "ok"), (Outcome::Found, "found"), (Outcome::Suspect, "suspect"), (Outcome::Failed, "failed")];

    pub fn word(self) -> &'static str {
        Outcome::ALL.iter().find(|(o, _)| *o == self).map_or("", |(_, w)| w)
    }

    fn of(w: &str) -> Option<Outcome> {
        Outcome::ALL.iter().find(|(_, x)| *x == w).map(|(o, _)| *o)
    }
}

/// 一次
#[derive(Clone, Debug, PartialEq)]
pub struct Round {
    /// 什么时候评完的、用了多久（秒）
    pub at: f64,
    pub secs: f64,
    pub outcome: Outcome,
    /// 确凿的几条、待核实的几条
    pub confirmed: usize,
    pub suspects: usize,
}

impl Round {
    fn row(&self) -> V {
        crate::list![self.at.round(), self.secs.round(), self.outcome.word(), self.confirmed as i64, self.suspects as i64].into()
    }

    fn of(v: &V) -> Option<Round> {
        let l = v.as_list()?;
        let n = |i: usize| l.get(i).and_then(|v| v.as_num());
        let count = |i: usize| n(i).filter(|n| *n >= 0.0).map_or(0, |n| n as usize);
        Some(Round { at: n(0)?, secs: n(1)?, outcome: Outcome::of(l.get(2)?.as_str()?)?, confirmed: count(3), suspects: count(4) })
    }

    fn view(&self) -> V {
        V::Dict(dict! {
            "at_epoch" => self.at.round(), "secs" => self.secs.round(), "result" => self.outcome.word(),
            "confirmed" => self.confirmed as i64, "suspects" => self.suspects as i64
        })
    }
}

/// 评审的一个对话
#[derive(Clone)]
pub struct By {
    pub tool: &'static Tool,
    /// 账号目录名、那时的名字
    pub id: String,
    pub name: String,
    /// 对话的编号（折合金额里的会话是它）；没开成对话的是空的
    pub thread: String,
    pub model: String,
    pub effort: String,
    pub fast: bool,
    /// 一共评了几次、几次有问题；rounds 只留最后的
    pub count: usize,
    pub found: usize,
    pub rounds: Vec<Round>,
}

impl By {
    fn row(&self) -> Dict {
        dict! {
            "tool" => self.tool.name, "id" => self.id.as_str(), "name" => self.name.as_str(), "thread" => self.thread.as_str(),
            "model" => self.model.as_str(), "effort" => self.effort.as_str(), "fast" => self.fast, "count" => self.count as i64,
            "found" => self.found as i64, "rounds" => List::from_vec(self.rounds.iter().map(Round::row).collect())
        }
    }

    fn of(v: &V) -> Option<By> {
        let d = v.as_dict()?;
        let s = |k: &str| d.str(k).map(|s| s.to_string()).unwrap_or_default();
        let n = |k: &str| d.get(k).and_then(|v| v.as_int()).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
        Some(By {
            tool: tools().iter().find(|t| t.name == s("tool"))?,
            id: s("id"),
            name: s("name"),
            thread: s("thread"),
            model: s("model"),
            effort: s("effort"),
            fast: d.truthy("fast"),
            count: n("count"),
            found: n("found"),
            rounds: d.list("rounds")?.items().iter().filter_map(Round::of).collect(),
        })
    }

    fn view(&self, keys: &Keys, rounds: usize) -> V {
        let skip = self.rounds.len().saturating_sub(rounds);
        V::Dict(dict! {
            "tool" => self.tool.name, "account" => key_in(keys, self.tool, &self.id), "name" => self.name.as_str(),
            "session" => some(&self.thread), "model" => some(&self.model), "effort" => some(&self.effort), "fast" => self.fast,
            "count" => self.count as i64, "found" => self.found as i64,
            "rounds" => List::from_vec(self.rounds[skip..].iter().map(Round::view).collect())
        })
    }
}

/// 各工具账号表里的账号：(工具名, 账号目录名) → 账号表里的键
pub type Keys = HashMap<(&'static str, String), String>;

pub fn account_keys() -> Keys {
    let mut out = HashMap::new();
    for tool in tools() {
        let table = fs::load_quiet(&tool.table).and_then(|t| t.as_dict()).unwrap_or_default();
        tool.set_ids(&table); // 第三方 API 账号的目录按它的 id 起名
        for k in table.keys() {
            out.insert((tool.name, acct_id(&k, tool)), k.to_string());
        }
    }
    out
}

/// 账号表里的键；不在账号表里了是 null
fn key_in(keys: &Keys, tool: &Tool, id: &str) -> V {
    keys.get(&(tool.name, id.to_string())).map_or(V::None, |k| V::from(k.as_str()))
}

/// 空的写成 null
fn some(s: &str) -> V {
    if s.is_empty() {
        V::None
    } else {
        V::from(s)
    }
}

/// 被评审的一个会话
#[derive(Clone)]
pub struct Logged {
    /// 哪种工具的会话、它的 id
    pub tool: &'static Tool,
    pub session: String,
    /// 内容简介；还没有标题是空的
    pub topic: String,
    pub cwd: String,
    /// 会话用的账号（`tool` 的）：账号目录名、那时的名字
    pub account: String,
    pub name: String,
    /// 最后一次评审
    pub at: f64,
    /// 请过的，先请的在前
    pub by: Vec<By>,
}

impl Logged {
    /// 写进文件的
    fn doc(&self) -> Dict {
        dict! {
            "v" => 1, "tool" => self.tool.name, "topic" => self.topic.as_str(), "cwd" => self.cwd.as_str(),
            "account" => self.account.as_str(), "name" => self.name.as_str(), "at" => self.at.round(),
            "by" => List::from_vec(self.by.iter().map(|b| V::Dict(b.row())).collect())
        }
    }

    /// 给界面看的（PROTOCOL 2.2 的 `reviews` 的一项）：只带最后的几个评审、各自最后的几次
    fn view(&self, keys: &Keys, talks: usize, rounds: usize) -> Dict {
        let skip = self.by.len().saturating_sub(talks);
        dict! {
            "session" => self.session.as_str(), "tool" => self.tool.name, "topic" => some(&self.topic), "cwd" => some(&self.cwd),
            "account" => key_in(keys, self.tool, &self.account), "name" => self.name.as_str(), "at_epoch" => self.at.round(),
            "by" => List::from_vec(self.by[skip..].iter().map(|b| b.view(keys, rounds)).collect())
        }
    }

    /// 怎么续接它（`Desk::resume`）；会话记录已经没了是 null
    fn resume(&self, desk: &Desk) -> V {
        if desk.gone(self.tool, &self.session) {
            V::None
        } else {
            V::Dict(desk.resume(self.tool, &self.session))
        }
    }

    fn of(session: &str, d: &Dict) -> Option<Logged> {
        let s = |k: &str| d.str(k).map(|s| s.to_string()).unwrap_or_default();
        Some(Logged {
            tool: tools().iter().find(|t| t.name == s("tool")).unwrap_or(claude()),
            session: session.to_string(),
            topic: s("topic"),
            cwd: s("cwd"),
            account: s("account"),
            name: s("name"),
            at: d.get("at").and_then(|v| v.as_num())?,
            by: d.list("by")?.items().iter().filter_map(By::of).collect(),
        })
    }
}

fn dir() -> String {
    path::join(&AREA.dir(), "log")
}

/// 会话 id 能不能当文件名
fn session_ok(s: &str) -> bool {
    (8..=64).contains(&s.len()) && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
}

fn read(session: &str) -> Option<Logged> {
    Logged::of(session, &fs::load_quiet(&path::join(&dir(), &format!("{session}.json")))?.as_dict()?)
}

/// 被评审的会话：哪种工具的、是谁的、在哪、叫什么
pub struct Session<'a> {
    pub tool: &'static Tool,
    pub id: &'a str,
    pub cwd: &'a str,
    /// 会话的账号在账号表里的键
    pub key: &'a str,
    pub topic: &'a str,
}

/// 评完了一次，记下。没有 ~/.cca/review 了（会话还开着的时候卸载了 cca）就不写：写了它又长出来
pub fn note(s: &Session, who: &Picked, actual: &Actual, round: Round) {
    if !session_ok(s.id) || !path::isdir(&AREA.dir()) {
        return;
    }
    let to = dir();
    if super::super::mods::ensure_private(&to).is_err() {
        return;
    }
    let _lock = locked();
    let d = noted(read(s.id), s, who, actual, round).doc();
    let _ = fs::save_json(&path::join(&to, &format!("{}.json", s.id)), &V::Dict(d), Some(0o600), false);
}

/// 记录的锁（`log/.lock`）：读了改了再写的（同一个会话开在两处，有两个接收进程）、删旧的，一次一个。拿不到是 None
fn locked() -> Option<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    let f = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .mode(0o600)
        .custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC)
        .open(path::join(&dir(), ".lock"))
        .ok()?;
    crate::cmd::presence::flock(&f, libc::LOCK_EX).then_some(f)
}

/// 加上这一次
fn noted(was: Option<Logged>, s: &Session, who: &Picked, actual: &Actual, round: Round) -> Logged {
    let mut all = was.unwrap_or(Logged {
        tool: s.tool,
        session: s.id.to_string(),
        topic: String::new(),
        cwd: String::new(),
        account: String::new(),
        name: String::new(),
        at: 0.0,
        by: Vec::new(),
    });
    if !s.topic.is_empty() {
        all.topic = s.topic.to_string();
    }
    (all.tool, all.cwd, all.account, all.name, all.at) =
        (s.tool, s.cwd.to_string(), acct_id(s.key, s.tool), name_of(s.key), round.at);
    // 同一个对话（没开成对话的：同一个账号）接着记
    let same = |b: &By| b.tool.name == who.tool.name && b.id == who.id && (actual.thread.is_empty() || b.thread == actual.thread);
    let i = match all.by.iter().rposition(same) {
        Some(i) => i,
        None => {
            all.by.push(By {
                tool: who.tool,
                id: who.id.clone(),
                name: String::new(),
                thread: actual.thread.clone(),
                model: String::new(),
                effort: String::new(),
                fast: false,
                count: 0,
                found: 0,
                rounds: Vec::new(),
            });
            all.by.len() - 1
        }
    };
    let b = &mut all.by[i];
    b.name = who.key.as_deref().map(name_of).unwrap_or_default();
    if !actual.model.is_empty() {
        (b.model, b.effort, b.fast) = (actual.model.clone(), actual.effort.clone(), actual.fast);
    }
    b.count += 1;
    b.found += usize::from(round.outcome == Outcome::Found);
    b.rounds.push(round);
    let old = b.rounds.len().saturating_sub(ROUNDS_MAX);
    b.rounds.drain(..old);
    // 对话太多了：先去掉最早的、一次都没评成的（别让没开成的把评过的挤掉），再去掉最早的；刚记的这个留着
    let mut i = i;
    while all.by.len() > TALKS_MAX {
        let failed = |b: &By| b.rounds.iter().all(|r| r.outcome == Outcome::Failed);
        let at = (0..all.by.len()).find(|&j| j != i && failed(&all.by[j])).unwrap_or(usize::from(i == 0));
        all.by.remove(at);
        i -= usize::from(at < i);
    }
    all
}

/// 记着的会话，最后评审的在前
pub fn logs() -> Vec<Logged> {
    logs_in(&fs::listdir_sorted(&dir()).unwrap_or_default())
}

/// 这些文件里记着的
fn logs_in(names: &[String]) -> Vec<Logged> {
    let ids = names.iter().filter_map(|n| n.strip_suffix(".json")).filter(|s| session_ok(s));
    let from = time() - KEEP;
    let mut all: Vec<Logged> = ids.filter_map(read).filter(|l| l.at > from && !l.by.is_empty()).collect();
    all.sort_by(|a, b| b.at.total_cmp(&a.at).then_with(|| a.session.cmp(&b.session)));
    all
}

/// 各个 App 的评审导图：最后评过的那些会话，各自请了谁、最后几次的结果，怎么续接（PROTOCOL 2.2 的 `reviews`）
pub fn map(all: &[Logged], desk: &Desk) -> List {
    rows(all, desk, MAP_SESSIONS, MAP_TALKS, MAP_ROUNDS)
}

/// 最后评过的 sessions 个会话，各自最后请的 talks 个评审、每个最后的 rounds 次，加上怎么续接
fn rows(all: &[Logged], desk: &Desk, sessions: usize, talks: usize, rounds: usize) -> List {
    let keys = if all.is_empty() { Keys::new() } else { account_keys() };
    let one = |l: &Logged| {
        let d = l.view(&keys, talks, rounds);
        d.set("resume", l.resume(desk));
        V::Dict(d)
    };
    List::from_vec(all.iter().take(sessions).map(one).collect())
}

/// 评过的会话最后一次评审时是哪个账号在用（`Desk` 的 last）：`工具:会话 id` → 账号表里的键、那时的名字（记录里没有邮箱）
pub fn last(all: &[Logged]) -> HashMap<String, Last> {
    let keys = if all.is_empty() { Keys::new() } else { account_keys() };
    let one = |l: &Logged| {
        let key = keys.get(&(l.tool.name, l.account.clone())).cloned();
        (format!("{}:{}", l.tool.name, l.session), (key, Some(l.name.clone()).filter(|n| !n.is_empty())))
    };
    all.iter().filter(|l| !l.account.is_empty()).map(one).collect()
}

/// 评过的会话，照会话用量的那几项写（`cca resume` 找会话：折合金额关着、还没统计到的也认得，cmd/past.rs）
pub fn sessions(all: &[Logged], desk: &Desk) -> Vec<Dict> {
    all.iter()
        .map(|l| {
            dict! {
                "tool" => l.tool.name, "id" => l.session.as_str(), "topic" => some(&l.topic), "cwd" => some(&l.cwd),
                "last_epoch" => l.at.round(), "resume" => l.resume(desk)
            }
        })
        .collect()
}

/// 会话用量里的会话和评审的关系：哪个会话评过、结果怎样，哪个会话是评审自己的对话（PROTOCOL 2.2 的 `cost_sessions` 的 `reviewed`、`review_of`）
pub struct Links {
    /// (工具名, 会话 id) → 评过几次、几次有问题、最后一次
    reviewed: HashMap<(&'static str, String), Dict>,
    /// (工具名, 评审的对话编号) → 评的是哪个会话（哪种工具的、标题）、它在哪
    of: HashMap<(&'static str, String), (Dict, String)>,
}

impl Links {
    pub fn new(all: &[Logged]) -> Links {
        let (mut reviewed, mut of) = (HashMap::new(), HashMap::new());
        for l in all {
            let last = l.by.iter().filter_map(|b| b.rounds.last()).max_by(|a, b| a.at.total_cmp(&b.at));
            let sum = |n: fn(&By) -> usize| l.by.iter().map(n).sum::<usize>() as i64;
            let d = dict! {
                "count" => sum(|b| b.count), "found" => sum(|b| b.found), "last" => last.map_or("", |r| r.outcome.word()),
                "at_epoch" => l.at.round()
            };
            reviewed.insert((l.tool.name, l.session.clone()), d);
            for b in l.by.iter().filter(|b| !b.thread.is_empty()) {
                let d = dict! { "session" => l.session.as_str(), "tool" => l.tool.name, "topic" => some(&l.topic) };
                of.insert((b.tool.name, b.thread.clone()), (d, l.cwd.clone()));
            }
        }
        Links { reviewed, of }
    }

    /// 给会话用量的一行加上。是评审自己的对话时，它的标题是给它的规矩的开头、目录是用完就删的副本：标题不要，目录写被评审的会话的
    pub fn mark(&self, tool: &'static str, id: &str, row: &Dict) {
        let at = (tool, id.to_string());
        if let Some(d) = self.reviewed.get(&at) {
            row.set("reviewed", d.clone());
        } else if let Some((d, cwd)) = self.of.get(&at) {
            row.set("review_of", d.clone());
            row.set("topic", V::None);
            row.set("cwd", some(cwd));
        }
    }
}

/// 旧的删掉（接收进程起来时在后台做）：拿着锁（别删了别的会话刚写下的），照一次列出来的删
pub fn prune() {
    let Some(_lock) = locked() else { return };
    let names = fs::listdir_sorted(&dir()).unwrap_or_default();
    let keep: std::collections::HashSet<String> = logs_in(&names).into_iter().take(SESSIONS_MAX).map(|l| l.session).collect();
    for n in &names {
        if n.strip_suffix(".json").is_some_and(|s| session_ok(s) && !keep.contains(s)) {
            let _ = std::fs::remove_file(path::join(&dir(), n));
        }
    }
}

/// `reviewer log [--json]`：评过哪些会话，一个会话下面是请过的评审、各自评的结果
pub fn cmd_log(args: &[String]) -> R<()> {
    let all = logs();
    match args {
        [] => {}
        [a] if a == "--json" => {
            crate::core::ctx::ctx()?; // 各张账号表：续接用哪个账号
            let rows = rows(&all, &Desk::now(&all)?, usize::MAX, usize::MAX, usize::MAX);
            out!("{}", json::dumps(&V::Dict(dict! { "version" => 1, "kind" => "review_log", "sessions" => rows }), json::LINE));
            return Ok(());
        }
        _ => {
            out!("用法：cca reviewer log [--json]");
            return exit(3);
        }
    }
    if all.is_empty() {
        out!("这 30 天没有评审过的会话");
        return Ok(());
    }
    out!("评审过的会话（30 天，最后评的在前）：");
    for l in &all {
        out!("");
        out!("{}", if l.topic.is_empty() { "（没有标题）" } else { &l.topic });
        out!("  {}（{}）  {}", l.tool.product, l.name, crate::cmd::settings::home_tilde(&l.cwd));
        for (i, b) in l.by.iter().enumerate() {
            let (turn, bar) = if i + 1 < l.by.len() { ("├─", "│ ") } else { ("└─", "  ") };
            let knobs = knobs_line(&b.model, &b.effort, b.fast);
            let knobs = if knobs.is_empty() { knobs } else { format!("  {knobs}") };
            out!("  {turn} {}（{}）{knobs}：评了 {} 次，{} 次有问题", b.tool.product, b.name, b.count, b.found);
            for r in b.rounds.iter().rev().take(3) {
                out!("  {bar}   {}  {}", strftime_local("%m-%d %H:%M", r.at), outcome_text(r));
            }
        }
    }
    Ok(())
}

/// `有问题（2 条，另有 1 条待核实）`
fn outcome_text(r: &Round) -> String {
    match r.outcome {
        Outcome::Clean => "没问题".into(),
        Outcome::Failed => "没评成".into(),
        Outcome::Suspect => format!("没有确凿的问题，{} 条待核实", r.suspects),
        Outcome::Found if r.suspects > 0 => format!("有问题（{} 条，另有 {} 条待核实）", r.confirmed, r.suspects),
        Outcome::Found => format!("有问题（{} 条）", r.confirmed),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::review::Knobs;
    use crate::core::tool::{agy, codex};

    fn who(tool: &'static Tool, id: &str) -> Picked {
        Picked {
            tool,
            id: id.into(),
            key: Some(format!("{id}(a@example.com)")),
            api: None,
            own: String::new(),
            knobs: Knobs::default(),
        }
    }

    fn round(at: f64, outcome: Outcome) -> Round {
        Round { at, secs: 61.4, outcome, confirmed: usize::from(outcome == Outcome::Found), suspects: 0 }
    }

    /// 同一个对话接着记，换了对话、账号另起一个；没开成对话的记在这个账号最后的那个里；写下去再读出来一样
    #[test]
    fn rounds_under_their_conversations() {
        let s = Session {
            tool: claude(),
            id: "0f0f0f0f-1111-4222-8333-444444444444",
            cwd: "/w",
            key: "主号(a@example.com)",
            topic: "改登录",
        };
        let on = |thread: &str| Actual { model: "m".into(), effort: "high".into(), fast: true, thread: thread.into() };
        let mut l = None;
        for (at, w, thread, outcome) in [
            (1.0, who(codex(), "a"), "t1", Outcome::Found),
            (2.0, who(codex(), "a"), "t1", Outcome::Clean),
            (3.0, who(codex(), "a"), "", Outcome::Failed),
            (4.0, who(codex(), "a"), "t2", Outcome::Suspect),
            (5.0, who(agy(), "a"), "t9", Outcome::Clean),
        ] {
            let actual = if thread.is_empty() { Actual::default() } else { on(thread) };
            let topic = if at > 3.0 { "" } else { s.topic };
            l = Some(noted(l, &Session { topic, ..s }, &w, &actual, round(at, outcome)));
        }
        let l = l.unwrap();
        assert_eq!((l.topic.as_str(), l.name.as_str(), l.at), ("改登录", "主号", 5.0), "后来没有标题了：留着以前的");
        let by: Vec<_> = l.by.iter().map(|b| (b.tool.name, b.thread.as_str(), b.count, b.found, b.model.as_str())).collect();
        assert_eq!(by, [("codex", "t1", 3, 1, "m"), ("codex", "t2", 1, 0, "m"), ("agy", "t9", 1, 0, "m")]);
        let back = Logged::of(s.id, &l.doc()).unwrap();
        assert_eq!(json::dumps(&V::Dict(back.doc()), json::LINE), json::dumps(&V::Dict(l.doc()), json::LINE));
        assert_eq!(back.by[0].rounds[0], Round { secs: 61.0, ..round(1.0, Outcome::Found) });
    }

    /// 会话用量里的对上：被评审的带着评过几次、最后的结果，评审自己的对话说得出评的是谁、不写它自己的标题；导图只带最后几个评审、几次
    #[test]
    fn links_and_the_map() {
        let s = Session { tool: claude(), id: "0f0f0f0f-1111", cwd: "/w", key: "主号(a@example.com)", topic: "改登录" };
        let on = |thread: &str| Actual { thread: thread.into(), ..Actual::default() };
        let mut l = None;
        for n in 0..MAP_ROUNDS + 2 {
            l = Some(noted(l, &s, &who(codex(), "a"), &on("t1"), round(n as f64, Outcome::Found)));
        }
        for n in 0..MAP_TALKS {
            l = Some(noted(l, &s, &who(agy(), "b"), &on(&format!("g{n}")), round(100.0 + n as f64, Outcome::Clean)));
        }
        let l = l.unwrap();
        let links = Links::new(std::slice::from_ref(&l));
        let row = |tool: &'static str, id: &str| {
            let d = dict! { "topic" => "原来的" };
            links.mark(tool, id, &d);
            json::dumps(&V::Dict(d), json::LINE)
        };
        let n = MAP_ROUNDS + 2;
        let want = format!(
            r#"{{"topic": "原来的", "reviewed": {{"count": {}, "found": {n}, "last": "ok", "at_epoch": 105.0}}}}"#,
            n + MAP_TALKS
        );
        assert_eq!(row("claude", "0f0f0f0f-1111"), want);
        let want =
            r#"{"topic": null, "review_of": {"session": "0f0f0f0f-1111", "tool": "claude", "topic": "改登录"}, "cwd": "/w"}"#;
        assert_eq!(row("codex", "t1"), want);
        for (tool, id) in [("agy", "t1"), ("claude", "t1"), ("codex", "0f0f0f0f-1111")] {
            assert_eq!(row(tool, id), r#"{"topic": "原来的"}"#, "{tool} {id}");
        }
        let keys = Keys::from([(("agy", "b".to_string()), "乙(b@example.com)".to_string())]);
        let v = l.view(&keys, MAP_TALKS, MAP_ROUNDS);
        let by = v.list("by").unwrap();
        assert_eq!((by.len(), v.get("account").unwrap().is_none()), (MAP_TALKS, true), "最先请的那个放不下了；账号删掉了");
        let last = by.items().last().unwrap().as_dict().unwrap();
        assert_eq!(last.str("account").as_deref(), Some("乙(b@example.com)"));
        assert_eq!(l.view(&keys, usize::MAX, MAP_ROUNDS).list("by").unwrap().len(), MAP_TALKS + 1);
        assert_eq!(l.by[0].view(&keys, MAP_ROUNDS).as_dict().unwrap().list("rounds").unwrap().len(), MAP_ROUNDS);
    }

    #[test]
    fn keeps_the_latest_rounds() {
        let s = Session { tool: claude(), id: "0f0f0f0f", cwd: "/w", key: "a(a@example.com)", topic: "" };
        let on = Actual { thread: "t".into(), ..Actual::default() };
        let l = (0..ROUNDS_MAX + 5).fold(None, |l, i| Some(noted(l, &s, &who(codex(), "a"), &on, round(i as f64, Outcome::Found))));
        let b = &l.unwrap().by[0];
        assert_eq!((b.rounds.len(), b.rounds[0].at, b.count, b.found), (ROUNDS_MAX, 5.0, ROUNDS_MAX + 5, ROUNDS_MAX + 5));
        for (ok, s) in [(true, "0f0f0f0f-1111"), (false, "../x12345"), (false, "短的"), (false, "a.json.json")] {
            assert_eq!(session_ok(s), ok, "{s}");
        }
    }

    /// 对话太多了：先去掉一次都没评成的，评过的留着；刚记的留着
    #[test]
    fn failed_talks_go_first() {
        let s = Session {
            tool: claude(),
            id: "0f0f0f0f-1111-4222-8333-444444444444",
            cwd: "/w",
            key: "主号(a@example.com)",
            topic: "",
        };
        let on = |t: String| Actual { model: "m".into(), effort: "high".into(), fast: false, thread: t };
        let mut l = None;
        for n in 0..TALKS_MAX {
            l = Some(noted(l, &s, &who(codex(), "a"), &on(format!("ok{n}")), round(n as f64, Outcome::Clean)));
        }
        for n in 0..5 {
            l = Some(noted(l, &s, &who(codex(), "a"), &on(format!("bad{n}")), round(100.0 + n as f64, Outcome::Failed)));
        }
        let threads: Vec<String> = l.unwrap().by.iter().map(|b| b.thread.clone()).collect();
        let want: Vec<String> = (1..TALKS_MAX).map(|n| format!("ok{n}")).chain(["bad4".to_string()]).collect();
        assert_eq!(threads, want);
    }
}
