//! 会话最后一轮的回复、停在哪了：从三种工具自己的会话记录里读（通知只有一行，只当「这一轮结束了」的信号）。定时任务的宿主用
//! （host/job.rs、host/halt.rs），续接时找会话记录的编号也经它（schedule/again.rs）；并行评审认被打断的用同一个 [`INTERRUPTED`]。模型检测的
//! `*_look`（fingerprint/sample.rs）只读第一轮，这里另写最后一轮的读法；怎么找到记录照它们：
//! - Claude Code：`<配置目录>/projects/<工作目录换成 - 的样子>/<会话编号>.jsonl`（起的时候带着 `--session-id`）
//! - Codex：`<CODEX_HOME>/sessions/年/月/日/rollout-…-<thread-id>.jsonl`（thread-id 是 notify 带来的，宿主记着；没有时照工作目录找）
//! - agy：`<gemini_dir>/antigravity-cli/brain/<conversation_id>/.system_generated/logs/transcript_full.jsonl`（同上；没有时照交进去的话里的记号找）

use crate::cmd::fingerprint::sample::{classify, claude_slug};
use crate::core::model::cdir;
use crate::core::tool::{tools, Using};
use crate::py::fs;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::time::{strftime_local, strftime_utc, time};

/// 最后一轮的回复
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Reply {
    /// 回复的全文（这一轮最后一段话：最后一次用工具以后说的）
    pub text: String,
    /// 这一轮出错了：工具记下的说明
    pub failed: Option<String>,
    /// 出错的是额度用完了（`classify`）
    pub limit: bool,
    /// 这一轮还没完（记录里还在往下写）
    pub open: bool,
    /// 用户打断了这一轮：按了 Esc，在确认框上选了「不许」（这时候 `failed` 里也写着）
    pub cut: bool,
}

impl Reply {
    fn failed(message: String) -> Reply {
        let limit = classify(&message) == "limit";
        Reply { failed: Some(message), limit, ..Reply::default() }
    }

    /// 这一轮断在这里了。by_user：是用户打断的
    fn stop(&mut self, by_user: bool) {
        (self.open, self.cut, self.failed) = (false, by_user, Some("这一轮被打断了".into()));
    }
}

/// Claude Code 里用户打断了这一轮：记成用户说的一句，开头是这个（后面可能接着 `for tool use`；2.1.358 的真记录里数过）。一个字都没回就
/// 打断的没有这一句：那句话退回输入框里
pub const INTERRUPTED: &str = "[Request interrupted by user";

fn lines_of(file: &str) -> Vec<Dict> {
    let Ok(text) = std::fs::read_to_string(file) else { return Vec::new() };
    text.lines().filter_map(|l| json::loads(l).ok()?.as_dict()).collect()
}

fn texts(blocks: &[V]) -> String {
    blocks
        .iter()
        .filter_map(|b| b.as_dict())
        .filter(|b| b.str("type").as_deref() == Some("text"))
        .filter_map(|b| b.str("text"))
        .collect::<Vec<_>>()
        .join("\n")
}

/// Claude Code 的会话记录：最后一次 user（交进来的话、工具的结果）以后 assistant 说的正文；API 出错（额度用完也是）记成
/// `isApiErrorMessage` 的一条（2.1.339 实测：`model` 是 `<synthetic>`）。system 的 `turn_duration` 是这一轮完了
fn claude_last(entries: &[Dict]) -> Option<Reply> {
    let mut r: Option<Reply> = None;
    for d in entries {
        match d.str("type").as_deref() {
            Some("user") if claude_cut(d) => r.get_or_insert_with(Reply::default).stop(true),
            Some("user") if !d.truthy("isMeta") => r = Some(Reply { open: true, ..Reply::default() }),
            Some("assistant") => {
                let blocks = d.dict("message").and_then(|m| m.list("content")).map(|l| l.items()).unwrap_or_default();
                if d.truthy("isApiErrorMessage") {
                    r = Some(Reply::failed(texts(&blocks)));
                    continue;
                }
                let one = r.get_or_insert_with(|| Reply { open: true, ..Reply::default() });
                let said = texts(&blocks);
                if !said.trim().is_empty() {
                    if !one.text.is_empty() {
                        one.text.push_str("\n\n");
                    }
                    one.text.push_str(&said);
                }
            }
            Some("system") if d.str("subtype").as_deref() == Some("turn_duration") => {
                if let Some(one) = r.as_mut() {
                    one.open = false;
                }
            }
            _ => {}
        }
    }
    r
}

/// 一条记录里的各块
fn blocks_of(d: &Dict) -> Vec<Dict> {
    let blocks = d.dict("message").and_then(|m| m.list("content")).map(|l| l.items()).unwrap_or_default();
    blocks.iter().filter_map(|b| b.as_dict()).collect()
}

/// 交进来的话（不是工具的结果）：一轮从这里开始
fn claude_prompt(d: &Dict) -> bool {
    !blocks_of(d).iter().any(|b| b.str("type").as_deref() == Some("tool_result"))
}

/// 用户打断了（[`INTERRUPTED`]）
fn claude_cut(d: &Dict) -> bool {
    blocks_of(d).first().and_then(|b| b.str("text")).is_some_and(|t| t.starts_with(INTERRUPTED))
}

/// Codex 的会话记录（rollout）：最后一个 `task_started` 以后；`task_complete` 是这一轮完了（`last_agent_message`，额度用完时是 null、
/// 带着 `error`：0.174.0 实测），`error`、`turn_aborted` 是出错了
fn codex_last(entries: &[Dict]) -> Option<Reply> {
    let mut r: Option<Reply> = None;
    for d in entries {
        let p = d.dict("payload").unwrap_or_default();
        match (d.str("type").as_deref(), p.str("type").as_deref()) {
            (Some("event_msg"), Some("task_started")) => r = Some(Reply { open: true, ..Reply::default() }),
            (Some("response_item"), Some("message")) if p.str("role").as_deref() == Some("assistant") => {
                let parts = p.list("content").map(|l| l.items()).unwrap_or_default();
                let said: String =
                    parts.iter().filter_map(|b| b.as_dict()?.str("text")).map(|s| s.to_string()).collect::<Vec<_>>().join("");
                let one = r.get_or_insert_with(|| Reply { open: true, ..Reply::default() });
                if !said.trim().is_empty() {
                    one.text = said; // 最后一条为准：前面的是用工具之间说的
                }
            }
            (Some("event_msg"), Some("task_complete")) => {
                let error = p.dict("error").map(|e| e.str("message").map(|m| m.to_string()).unwrap_or_default());
                let limit = p.dict("error").is_some_and(|e| e.str("codex_error_info").as_deref() == Some("usage_limit_exceeded"));
                let last = p.str("last_agent_message").map(|s| s.to_string()).filter(|s| !s.trim().is_empty());
                let one = r.get_or_insert_with(Reply::default);
                one.open = false;
                if let Some(t) = last {
                    one.text = t;
                }
                if let Some(e) = error {
                    one.limit = limit || classify(&e) == "limit";
                    one.failed = Some(if e.is_empty() { "这一轮出错了".into() } else { e });
                }
            }
            (Some("event_msg"), Some("error")) => {
                let mut f = Reply::failed(p.str("message").map(|s| s.to_string()).unwrap_or_default());
                f.text = r.map(|x| x.text).unwrap_or_default();
                r = Some(f);
            }
            (Some("event_msg"), Some("turn_aborted")) => r.get_or_insert_with(Reply::default).stop(codex_cut(&p)),
            _ => {}
        }
    }
    r
}

/// `turn_aborted` 是用户打断的（别的原因：预算用完了、评审完了、换成了另一轮）。没写原因的当是
fn codex_cut(p: &Dict) -> bool {
    p.str("reason").is_none_or(|r| &*r == "interrupted")
}

/// 停着的会话停在哪了，它的通知不会来说的两样（[`halt`]）
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Halt {
    /// 用户打断了它：按了 Esc，在确认框上选了「不许」
    Cut,
    /// 一个工具还没有结果：停在确认框上（用户的设置里关了钩子的 Claude Code 不会来说）
    Asks,
}

/// 认 [`Halt`] 时最多看记录最后的这么多字节
const TAIL_MAX: u64 = 1 << 20;

/// 停着的会话最后停在哪了：Claude Code、Codex 的照会话记录（[`file_of`]）最后那几条看；agy 停下来总有它的状态栏命令来说
pub fn halt(tool: &str, file: &str) -> Option<Halt> {
    match tool {
        "claude" => claude_halt(&tail_of(file)),
        "codex" => codex_halt(&tail_of(file)),
        _ => None,
    }
}

/// 文件最后那一截里完整的几行
fn tail_of(file: &str) -> Vec<Dict> {
    use std::io::{Read, Seek, SeekFrom};
    let read = || -> std::io::Result<(u64, Vec<u8>)> {
        let mut f = std::fs::File::open(file)?;
        let from = f.metadata()?.len().saturating_sub(TAIL_MAX);
        let mut out = Vec::new();
        f.seek(SeekFrom::Start(from))?;
        f.read_to_end(&mut out)?;
        Ok((from, out))
    };
    let Ok((from, bytes)) = read() else { return Vec::new() };
    let text = String::from_utf8_lossy(&bytes);
    // 从中间读起的，头一行多半只有半行
    text.lines().skip(usize::from(from > 0)).filter_map(|l| json::loads(l).ok()?.as_dict()).collect()
}

fn claude_halt(entries: &[Dict]) -> Option<Halt> {
    let (mut open, mut cut): (Vec<String>, bool) = (Vec::new(), false);
    for d in entries.iter().filter(|d| !d.truthy("isMeta") && !d.truthy("isSidechain")) {
        let kind = d.str("type");
        if !matches!(kind.as_deref(), Some("user" | "assistant")) {
            continue;
        }
        cut = claude_cut(d);
        if cut || kind.as_deref() == Some("user") && claude_prompt(d) {
            open.clear();
        }
        for b in blocks_of(d) {
            match b.str("type").as_deref() {
                Some("tool_use") => open.extend(b.str("id").map(|id| id.to_string())),
                Some("tool_result") => open.retain(|id| b.str("tool_use_id").as_deref() != Some(id)),
                _ => {}
            }
        }
    }
    cut.then_some(Halt::Cut).or((!open.is_empty()).then_some(Halt::Asks))
}

fn codex_halt(entries: &[Dict]) -> Option<Halt> {
    let events = entries.iter().rev().filter(|d| d.str("type").as_deref() == Some("event_msg")).filter_map(|d| d.dict("payload"));
    let last = { events }
        .find(|p| matches!(p.str("type").as_deref(), Some("task_started" | "task_complete" | "turn_aborted" | "error")))?;
    (last.str("type").as_deref() == Some("turn_aborted") && codex_cut(&last)).then_some(Halt::Cut)
}

/// agy 的对话记录：最后一个 USER_INPUT 以后的 PLANNER_RESPONSE：`DONE` 的是回复（最后一条有字的为准），`RUNNING` 是还在干，
/// 别的状态是出错了
fn agy_last(entries: &[Dict]) -> Option<Reply> {
    let mut r: Option<Reply> = None;
    for d in entries {
        match d.str("type").as_deref() {
            Some("USER_INPUT") => r = Some(Reply { open: true, ..Reply::default() }),
            Some("PLANNER_RESPONSE") => {
                let one = r.get_or_insert_with(|| Reply { open: true, ..Reply::default() });
                let content = d.str("content").map(|s| s.to_string()).unwrap_or_default();
                match d.str("status").as_deref() {
                    Some("DONE") => {
                        if !content.trim().is_empty() {
                            one.text = content;
                        }
                        one.open = d.list("tool_calls").is_some_and(|l| !l.is_empty());
                        // 用了工具：后面还有
                    }
                    Some("RUNNING") | None => one.open = true,
                    Some(other) => {
                        let mut f = Reply::failed(format!("{other} {content}").trim().to_string());
                        f.text.clone_from(&one.text);
                        *one = f;
                    }
                }
            }
            _ => {}
        }
    }
    r
}

/// 去哪找一个会话的记录
pub struct Where<'a> {
    pub tool: &'a str,
    pub key: &'a str,
    /// 它干活的文件夹
    pub dir: &'a str,
    /// 会话编号（Claude Code 的：起的时候带的 `--session-id`，没带的是钩子带来的）
    pub session: &'a str,
    /// 通知带来的会话编号（Codex 的 thread-id、agy 的 conversation_id；还没有是空的）
    pub reference: &'a str,
    /// 交进去的话里的记号（没有编号时找 Codex、agy 的记录认它）
    pub marker: &'a str,
    /// 会话什么时候起的
    pub since: f64,
}

/// 这个工具的配置目录（`cdir`）
fn conf(tool: &str, key: &str) -> Option<String> {
    let t = tools().iter().find(|t| t.name == tool)?;
    let _u = Using::tool(t);
    Some(cdir(key))
}

fn listdir(d: &str) -> Vec<String> {
    fs::listdir_sorted(d).unwrap_or_default()
}

/// 最后一轮的回复；找不到记录（还没写、工具换了存法）是 None
pub fn read(w: &Where) -> Option<Reply> {
    let entries = lines_of(&file_of(w)?);
    match w.tool {
        "claude" => claude_last(&entries),
        "codex" => codex_last(&entries),
        _ => agy_last(&entries),
    }
}

/// 会话记录是哪一份
pub fn file_of(w: &Where) -> Option<String> {
    let home = conf(w.tool, w.key)?;
    match w.tool {
        "claude" => {
            let projects = path::join(&home, "projects");
            let name = format!("{}.jsonl", w.session);
            let mut guesses = vec![claude_slug(w.dir), claude_slug(&path::realpath(w.dir))];
            guesses.dedup();
            guesses
                .iter()
                .map(|g| path::join_all(&[&projects, g, &name]))
                .find(|p| path::isfile(p))
                .or_else(|| listdir(&projects).iter().map(|d| path::join_all(&[&projects, d, &name])).find(|p| path::isfile(p)))
        }
        "codex" => codex_file(&home, w),
        "agy" => agy_file(&home, w),
        _ => None,
    }
}

/// 会话记录里的编号（Codex 的 thread-id、agy 的 conversation_id）：钩子没带来的照找到的那一份在哪认（续接用）。Claude Code 的是起的时候给的
pub fn session_of(w: &Where) -> Option<String> {
    let home = conf(w.tool, w.key)?;
    match w.tool {
        "codex" => thread_of(&codex_file(&home, w)?),
        // brain/<编号>/.system_generated/logs/transcript_full.jsonl
        "agy" => agy_file(&home, w)?.rsplit('/').nth(3).map(str::to_string),
        _ => None,
    }
}

/// `rollout-2027-01-01T03-10-00-<编号>.jsonl` 里的编号（UUID）
fn thread_of(file: &str) -> Option<String> {
    let stem = file.rsplit('/').next()?.strip_suffix(".jsonl")?;
    let id = stem.get(stem.len().checked_sub(36)?..)?;
    let hex = |s: &str| s.bytes().all(|b| b.is_ascii_hexdigit());
    (id.split('-').map(str::len).eq([8, 4, 4, 4, 12]) && id.split('-').all(hex)).then(|| id.to_string())
}

/// Codex 放这个会话记录的那一份：有 thread-id 时照文件名，没有时照交进去的话里的记号（工作目录也要对）找最新的
fn codex_file(home: &str, w: &Where) -> Option<String> {
    let sessions = path::join(home, "sessions");
    let mut days: Vec<String> = Vec::new();
    let mut t = w.since - 86400.0;
    while t <= time() + 86400.0 {
        for day in [strftime_local("%Y/%m/%d", t), strftime_utc("%Y/%m/%d", t)] {
            let d = path::join(&sessions, &day);
            if !days.contains(&d) {
                days.push(d);
            }
        }
        t += 86400.0;
    }
    let mut found: Vec<String> = Vec::new();
    for d in &days {
        for n in listdir(d) {
            if !n.starts_with("rollout-") || !n.ends_with(".jsonl") {
                continue;
            }
            let p = path::join(d, &n);
            if !w.reference.is_empty() {
                if n.ends_with(&format!("-{}.jsonl", w.reference)) {
                    return Some(p);
                }
                continue;
            }
            found.push(p);
        }
    }
    let here = path::realpath(w.dir);
    found
        .into_iter()
        .filter(|p| {
            let entries = lines_of(p);
            let meta_cwd = entries.first().and_then(|m| m.dict("payload")).and_then(|m| m.str("cwd"));
            meta_cwd.is_some_and(|c| path::realpath(&c) == here) && marked(&entries, w.marker, "codex")
        })
        .max_by(|a, b| mtime(a).total_cmp(&mtime(b)))
}

/// agy 放这个对话记录的那一份：有 conversation_id 时照它，没有时照交进去的话里的记号找（会话起了以后才有的那几个对话里）
fn agy_file(home: &str, w: &Where) -> Option<String> {
    let brain = path::join_all(&[home, "antigravity-cli", "brain"]);
    let log = |c: &str| path::join_all(&[&brain, c, ".system_generated", "logs", "transcript_full.jsonl"]);
    if !w.reference.is_empty() {
        let f = log(w.reference);
        return path::isfile(&f).then_some(f);
    }
    listdir(&brain)
        .iter()
        .map(|c| log(c))
        .filter(|f| mtime(f) >= w.since - 5.0)
        .filter(|f| marked(&lines_of(f), w.marker, "agy"))
        .max_by(|a, b| mtime(a).total_cmp(&mtime(b)))
}

fn mtime(p: &str) -> f64 {
    std::fs::metadata(p).map(|m| crate::py::shutil::st_mtime(&m)).unwrap_or(0.0)
}

/// 记录里交进去的话带着这个记号
fn marked(entries: &[Dict], marker: &str, tool: &str) -> bool {
    if marker.is_empty() {
        return false;
    }
    for d in entries {
        let said = match tool {
            "codex" => {
                let p = d.dict("payload").unwrap_or_default();
                if d.str("type").as_deref() != Some("response_item") || p.str("role").as_deref() != Some("user") {
                    continue;
                }
                let parts = p.list("content").map(|l| l.items()).unwrap_or_default();
                parts.iter().filter_map(|b| b.as_dict()?.str("text")).map(|s| s.to_string()).collect::<Vec<_>>().join("")
            }
            _ => {
                if d.str("type").as_deref() != Some("USER_INPUT") {
                    continue;
                }
                d.str("content").map(|s| s.to_string()).unwrap_or_default()
            }
        };
        if said.contains(marker) {
            return true;
        }
    }
    false
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn rows(lines: &[&str]) -> Vec<Dict> {
        lines.iter().map(|l| json::loads(l).unwrap().as_dict().unwrap()).collect()
    }

    #[test]
    fn thread_ids() {
        let id = "019b7a10-2c3d-7e4f-8a9b-0c1d2e3f4a5b";
        assert_eq!(thread_of(&format!("/x/sessions/2027/01/01/rollout-2027-01-01T03-10-00-{id}.jsonl")), Some(id.into()));
        for bad in ["/x/rollout-1.jsonl", "/x/rollout-2027-01-01T03-10-00-019b7a10-2c3d-7e4f-8a9b-0c1d2e3f4a5g.jsonl", "/x/y"] {
            assert_eq!(thread_of(bad), None, "{bad}");
        }
    }

    #[test]
    fn claude_turns() {
        // 两轮：第二轮用了工具，回复是最后一次工具结果以后说的；思考的那一条没有正文
        let e = rows(&[
            r#"{"type":"user","message":{"role":"user","content":"第一件"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"一做完了"}],"stop_reason":"end_turn"}}"#,
            r#"{"type":"system","subtype":"turn_duration"}"#,
            r#"{"type":"user","message":{"role":"user","content":"第二件"}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"想想"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"我看一下"},{"type":"tool_use","name":"Read"}],"stop_reason":"tool_use"}}"#,
            r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"…"}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"改好了 a.rs"}],"stop_reason":"end_turn"}}"#,
            r#"{"type":"system","subtype":"turn_duration"}"#,
        ]);
        let r = claude_last(&e).unwrap();
        assert_eq!((r.text.as_str(), r.failed, r.open), ("改好了 a.rs", None, false));
        // 额度用完：API 出错的那一条
        let e = rows(&[
            r#"{"type":"user","message":{"role":"user","content":"第三件"}}"#,
            r#"{"type":"assistant","isApiErrorMessage":true,"error":"rate_limit","message":{"model":"<synthetic>","content":[{"type":"text","text":"You've hit your usage limit · resets 3pm"}]}}"#,
        ]);
        let r = claude_last(&e).unwrap();
        assert!(r.limit && r.failed.as_deref().unwrap().contains("usage limit"), "{r:?}");
        // 还在干：没有 turn_duration
        let r = claude_last(&rows(&[r#"{"type":"user","message":{"role":"user","content":"x"}}"#])).unwrap();
        assert!(r.open && r.text.is_empty());
        assert_eq!(claude_last(&[]), None);
    }

    /// 2.1.358 实测：停在确认框上按 Esc、选「No」（工具的结果是被拒绝，接着一条打断），命令跑着、话说到一半时按 Esc
    #[test]
    fn claude_is_cut_short() {
        let ask = r#"{"type":"user","message":{"role":"user","content":"删掉 build"}}"#;
        let call = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"我来删"},{"type":"tool_use","id":"toolu_1","name":"Bash"}],"stop_reason":"tool_use"}}"#;
        let no = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"toolu_1","is_error":true,"content":"The user doesn't want to proceed with this tool use."}]},"toolUseResult":"User rejected tool use","toolDenialKind":"user-rejected"}"#;
        let cut = r#"{"type":"user","message":{"role":"user","content":[{"type":"text","text":"[Request interrupted by user for tool use]"}]}}"#;
        let halts = |all: &[&str]| claude_halt(&rows(all));
        assert_eq!(halts(&[ask]), None);
        assert_eq!(halts(&[ask, call]), Some(Halt::Asks));
        assert_eq!(halts(&[ask, call, no]), None);
        assert_eq!(halts(&[ask, call, no, cut]), Some(Halt::Cut));
        let r = claude_last(&rows(&[ask, call, no, cut])).unwrap();
        assert_eq!((r.cut, r.open, r.failed.as_deref()), (true, false, Some("这一轮被打断了")));
        // 话说到一半：说过的留着
        let half = r#"{"type":"assistant","message":{"content":[{"type":"text","text":"先看看"}]},"isAbortedMidStream":true}"#;
        let r = claude_last(&rows(&[ask, half, &cut.replace(" for tool use", "")])).unwrap();
        assert_eq!((r.cut, r.text.as_str()), (true, "先看看"));
        // 又说了一句、接着做了：不算了。两个工具一起要的，答了一个还差一个
        let more = r#"{"type":"user","message":{"role":"user","content":"那先别删"}}"#;
        assert_eq!(halts(&[ask, call, no, cut, more]), None);
        assert!(!claude_last(&rows(&[ask, call, no, cut, more])).unwrap().cut);
        let two = call.replace("toolu_1", "toolu_2");
        assert_eq!(halts(&[ask, call, &two, no]), Some(Halt::Asks));
        // 子代理自己的、系统记的不看
        let side = r#"{"type":"assistant","isSidechain":true,"message":{"content":[{"type":"tool_use","id":"s1","name":"Read"}]}}"#;
        let meta = r#"{"type":"user","isMeta":true,"message":{"role":"user","content":"…"}}"#;
        assert_eq!(halts(&[ask, call, no, cut, side, meta, r#"{"type":"system","subtype":"x"}"#]), Some(Halt::Cut));
    }

    /// 记录很长时只读最后那一截：头上那半行不要
    #[test]
    fn only_the_end_is_read() {
        let dir = std::env::temp_dir().join(format!("cca-tail-{}-{:?}", std::process::id(), std::thread::current().id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("s.jsonl");
        let long = format!(
            r#"{{"type":"assistant","message":{{"content":[{{"type":"tool_use","id":"old","x":"{}"}}]}}}}"#,
            "长".repeat(400_000)
        );
        let last = r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"new","name":"Bash"}]}}"#;
        std::fs::write(&file, format!("{long}\n{last}\n")).unwrap();
        let got = tail_of(file.to_str().unwrap());
        assert_eq!((got.len(), halt("claude", file.to_str().unwrap())), (1, Some(Halt::Asks)));
        assert_eq!(halt("agy", file.to_str().unwrap()), None);
        assert_eq!(halt("claude", dir.join("没有").to_str().unwrap()), None);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn codex_turns() {
        let e = rows(&[
            r#"{"type":"event_msg","payload":{"type":"task_started"}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"先看看"}]}}"#,
            r#"{"type":"response_item","payload":{"type":"function_call","name":"exec_command"}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"做完了"}]}}"#,
            r#"{"type":"event_msg","payload":{"type":"task_complete","last_agent_message":"做完了：改了 b.rs"}}"#,
        ]);
        let r = codex_last(&e).unwrap();
        assert_eq!((r.text.as_str(), r.open, r.failed.is_none()), ("做完了：改了 b.rs", false, true));
        // 0.174.0 额度用完的样子
        let e = rows(&[
            r#"{"type":"event_msg","payload":{"type":"task_started"}}"#,
            r#"{"type":"event_msg","payload":{"type":"task_complete","last_agent_message":null,"error":{"message":"You've hit your usage limit.","codex_error_info":"usage_limit_exceeded"}}}"#,
        ]);
        let r = codex_last(&e).unwrap();
        assert!(r.limit && !r.open, "{r:?}");
        let r = codex_last(&rows(&[r#"{"type":"event_msg","payload":{"type":"turn_aborted"}}"#])).unwrap();
        assert_eq!((r.failed.as_deref(), r.cut), (Some("这一轮被打断了"), true));
        // 按了 Esc；预算用完了不是用户打断的
        let began = r#"{"type":"event_msg","payload":{"type":"task_started"}}"#;
        let stop = |why: &str| format!(r#"{{"type":"event_msg","payload":{{"type":"turn_aborted","reason":"{why}"}}}}"#);
        let said = r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[]}}"#;
        let (esc, budget) = (stop("interrupted"), stop("budget_limited"));
        assert_eq!(codex_halt(&rows(&[began, &esc, said])), Some(Halt::Cut));
        assert!(!codex_last(&rows(&[began, &budget])).unwrap().cut);
        for other in [&[began][..], &[began, &budget], &[began, &esc, began], &[]] {
            assert_eq!(codex_halt(&rows(other)), None, "{other:?}");
        }
    }

    #[test]
    fn agy_turns() {
        let e = rows(&[
            r#"{"type":"USER_INPUT","content":"查一下昨天的提交\n\n只看 src"}"#,
            r#"{"type":"PLANNER_RESPONSE","status":"DONE","content":"我先看","tool_calls":[{"name":"view_file"}]}"#,
            r#"{"type":"PLANNER_RESPONSE","status":"DONE","content":"改完了"}"#,
        ]);
        let r = agy_last(&e).unwrap();
        assert_eq!((r.text.as_str(), r.open), ("改完了", false));
        assert!(marked(&e, "查一下昨天的提交", "agy"));
        assert!(!marked(&e, "查一下今天的提交", "agy") && !marked(&e, "", "agy"));
        let e = rows(&[
            r#"{"type":"USER_INPUT","content":"x"}"#,
            r#"{"type":"PLANNER_RESPONSE","status":"ERROR","content":"RESOURCE_EXHAUSTED"}"#,
        ]);
        let r = agy_last(&e).unwrap();
        assert!(r.limit && r.failed.is_some(), "{r:?}");
    }
}
