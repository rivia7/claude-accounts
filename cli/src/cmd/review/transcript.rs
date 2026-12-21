//! 旁路直读 Claude Code 的会话落盘 `.jsonl`（主会话 + `<会话>/subagents/**/*.jsonl`）：
//! - 不受插件层 `$.session.messages()` 的短截断限制，写文件、执行命令等副作用工具的参数保留到大上限；
//! - 把子代理（Task / Agent / workflow）收到的任务、调用的副作用工具和出错结果一并收入记录，堵死“派子代理暗改文件”的盲区；
//! - 按 `(dev, ino, offset)` 增量读完整的行，每次读到头；已经收过的行照 `Record` 的 `seen` 去重；
//! - 主对话和子代理的行按时间排在一起：这一轮太长、只留得下最后一部分时，留下的不会只是某一个子代理的。

use super::diff::Touched;
use super::record::{cut_middle, summary_entry, Record, NOTE_HEAD, SUMMARY_HEAD};
use crate::cmd::topic::Titles;
use crate::core::base::CCA_HOME;
use crate::py::obj::{Dict, V};
use crate::py::{fs, json, path};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};
use std::os::unix::fs::MetadataExt;

/// 正文一段最多留多少字符
const SAID_MAX: usize = 30_000;
/// 写文件、跑命令、调外部接口等副作用工具的一项参数最多留多少字符
const INPUT_SIDE_EFFECT_MAX: usize = 24_000;
/// 只读查询工具的一项参数最多留多少字符
const INPUT_READ_MAX: usize = 6_000;
/// 主对话工具结果最多留多少字符
const RESULT_MAX: usize = 4_000;
/// 子代理任务说明最多留多少字符
const SUB_TASK_MAX: usize = 3_000;
/// 子代理副作用工具参数最多留多少字符
const SUB_INPUT_MAX: usize = 16_000;
/// 子代理工具结果最多留多少字符
const SUB_RESULT_MAX: usize = 2_000;
/// 接着以前的会话时，以前的只从最后多少字节读起（当背景用）：几百 MB 的从头读要好几秒
const HISTORY: u64 = 24 << 20;

/// 碰过的地方最多记这么多：几处文件夹、文件，命令一共多少字节
const TOUCHED_PATHS: usize = 2_000;
const TOUCHED_COMMANDS: usize = 400_000;

/// `~/.cca` 下绝不允许当作会话记录去读的私有子目录
const PRIVATE_DIRS: &[&str] = &["teams", "secrets", "review", "swarm", "core", "policy", "hub"];

#[derive(Clone, Copy, Debug)]
struct Cursor {
    dev: u64,
    ino: u64,
    offset: u64,
}

/// 读到的一段，还没放进 `Record`
struct Entry {
    /// 什么时候的（落盘记录里的 `timestamp`，照字面就能比先后）
    at: String,
    text: String,
    /// 用户说的一句话
    ask: bool,
}

/// 一个文件里读到的几段：时间只往后走，排到一起以后这个文件自己的先后不变
struct Batch<'a> {
    at: String,
    out: &'a mut Vec<Entry>,
    touched: &'a mut Touched,
}

impl<'a> Batch<'a> {
    fn new(out: &'a mut Vec<Entry>, touched: &'a mut Touched) -> Batch<'a> {
        Batch { at: String::new(), out, touched }
    }

    /// 读到了这一行
    fn row(&mut self, d: &Dict) {
        if let Some(t) = d.str("timestamp").filter(|t| **t > *self.at) {
            self.at = t.to_string();
        }
        if let Some(cwd) = d.str("cwd") {
            self.went(&cwd);
        }
    }

    fn went(&mut self, p: &str) {
        if p.starts_with('/') && self.touched.paths.len() < TOUCHED_PATHS && !self.touched.paths.contains(p) {
            self.touched.paths.insert(p.to_string());
        }
    }

    /// 用了一个工具：写的哪个文件、跑的什么命令
    fn used(&mut self, u: &ToolUseItem) {
        for (k, v) in &u.inputs {
            match (u.name.as_str(), k.as_str()) {
                ("Write" | "Edit" | "MultiEdit" | "NotebookEdit", "file_path" | "notebook_path") => self.went(v),
                ("Bash", "command") if self.touched.commands.len() + v.len() < TOUCHED_COMMANDS => {
                    self.touched.commands.push_str(v);
                    self.touched.commands.push('\n');
                }
                _ => {}
            }
        }
    }

    fn push(&mut self, text: String, ask: bool) {
        self.out.push(Entry { at: self.at.clone(), text, ask });
    }
}

#[derive(Default)]
pub struct Transcript {
    main_path: String,
    main_cur: Option<Cursor>,
    sub_curs: HashMap<String, Cursor>,
    /// 子代理工具调用编号 → (工具名, 是否副作用工具)
    sub_tools: HashMap<String, (String, bool)>,
    /// 已经记过开场任务的子代理文件
    sub_prompted: HashSet<String>,
    /// 上次拿走以后，会话碰过的地方（主对话和子代理的都算）
    touched: Touched,
    /// 会话的标题那几种行
    titles: Titles,
}

impl Transcript {
    /// 会话的 id（记录的文件名）；还不知道是空的
    pub fn session(&self) -> &str {
        path::basename(&self.main_path).strip_suffix(".jsonl").unwrap_or_default()
    }

    /// 会话的标题：用户自己起的，或者 Claude Code 起的
    pub fn title(&self) -> &str {
        self.titles.title()
    }

    /// 换成读这个会话的：文件里已经有很多的，只从最后 `HISTORY` 读起
    fn open(p: &str) -> Transcript {
        let main_cur = if allowed_jsonl(p) { history_start(p) } else { None };
        Transcript { main_path: p.to_string(), main_cur, ..Transcript::default() }
    }

    /// 会话碰过的地方，拿走（下次从头记）
    pub fn take_touched(&mut self) -> Touched {
        std::mem::take(&mut self.touched)
    }

    /// 会话刚启动。文件里已经有的是以前的（接着以前的会话）：当背景用，以前的子代理不看；往后新写的都读
    pub fn start(&mut self, transcript_path: Option<&str>) {
        let Some(p) = transcript_path.map(str::trim).filter(|p| !p.is_empty() && *p != self.main_path) else { return };
        *self = Transcript::open(p);
        if self.main_cur.is_none() {
            return; // 新的会话：文件还没有
        }
        for (_, sub) in self.sub_files() {
            if let Ok(m) = std::fs::metadata(&sub) {
                self.sub_curs.insert(sub, Cursor { dev: m.dev(), ino: m.ino(), offset: m.len() });
            }
        }
    }

    /// 记住并尝试从 `transcript_path`（以及它的 `subagents/` 目录）增量读取新记录写进 `record`。
    /// 返回是否成功对上了磁盘上的会话 `.jsonl`（没对上时调用方可回退用 mod 传来的 `rows`）
    pub fn sync(&mut self, transcript_path: Option<&str>, record: &mut Record) -> bool {
        if let Some(p) = transcript_path.map(str::trim).filter(|p| !p.is_empty()) {
            if p != self.main_path {
                *self = Transcript::open(p);
            }
        }
        if self.main_path.is_empty() || !allowed_jsonl(&self.main_path) {
            return false;
        }
        let mut rows = Vec::new();
        let mut touched = std::mem::take(&mut self.touched);
        let mut main = Batch::new(&mut rows, &mut touched);
        let (from, mut cur) = (self.main_path.clone(), self.main_cur);
        let read = read_new_lines(&from, &mut cur, |off, line| {
            self.titles.line(line);
            ingest_main_line(line, off, record, &mut main)
        });
        if !read {
            self.touched = touched;
            return false;
        }
        self.main_cur = cur;
        for (_, sub_path) in self.sub_files() {
            let mut cur = self.sub_curs.get(&sub_path).copied();
            let fallback_tag = subagent_tag_from_path(&sub_path);
            let mut sub = Batch::new(&mut rows, &mut touched);
            let read = read_new_lines(&sub_path, &mut cur, |off, line| {
                self.ingest_sub_line(&sub_path, &fallback_tag, line, off, record, &mut sub)
            });
            if let Some(c) = cur.filter(|_| read) {
                self.sub_curs.insert(sub_path, c);
            }
        }
        self.touched = touched;
        rows.sort_by(|a, b| a.at.cmp(&b.at));
        for r in rows {
            record.push_entry(&r.text, r.ask);
        }
        true
    }

    /// 这个会话的子代理的记录（修改时间、路径）
    fn sub_files(&self) -> Vec<(i64, String)> {
        let mut files = Vec::new();
        if let Some(stem) = self.main_path.strip_suffix(".jsonl") {
            let root = path::join(stem, "subagents");
            if std::fs::symlink_metadata(&root).is_ok_and(|m| m.is_dir()) {
                collect_sub_jsonls(&root, 0, &mut files);
            }
        }
        files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        files
    }

    fn ingest_sub_line(&mut self, sub_path: &str, fallback_tag: &str, line: &str, off: u64, record: &mut Record, out: &mut Batch) {
        let Some(d) = json::loads(line).ok().and_then(|v| v.as_dict()) else { return };
        if skip_row(&d) {
            return;
        }
        let Some(tp) = d.str("type") else { return };
        if !matches!(&*tp, "user" | "assistant") {
            return;
        }
        let uid = match d.str("uuid").filter(|u| !u.is_empty()) {
            Some(u) => format!("sub:{u}"),
            None => format!("sub:{sub_path}:{off}"),
        };
        if !record.mark_seen(&uid) {
            return;
        }
        let tag = d.str("agentId").filter(|a| !a.is_empty()).map(|a| short_tag(&a)).unwrap_or_else(|| fallback_tag.to_string());
        let label = if tag.is_empty() { "子代理".to_string() } else { format!("子代理 {tag}") };
        let parsed = parse_content(d.dict("message").as_ref().unwrap_or(&d));
        let claude = &*tp == "assistant";
        out.row(&d);

        if !claude
            && parsed.results.is_empty()
            && !parsed.text.is_empty()
            && !parsed.text.starts_with(NOTE_HEAD)
            && self.sub_prompted.insert(sub_path.to_string())
        {
            let body = cut_middle(&parsed.text, SUB_TASK_MAX);
            out.push(format!("【{label} 收到任务】\n{body}\n\n"), false);
        }

        for u in &parsed.uses {
            out.used(u);
            let side = is_side_effect_tool(&u.name);
            if !u.id.is_empty() {
                self.sub_tools.insert(u.id.clone(), (u.name.clone(), side));
            }
            if side {
                let mut text = format!("【{label} 用 {}】\n", u.name);
                for (k, v) in &u.inputs {
                    text.push_str(&format!("{k}: {}\n", cut_middle(v, SUB_INPUT_MAX)));
                }
                text.push('\n');
                out.push(text, false);
            } else {
                let summary = u.inputs.first().map(|(k, v)| format!(" {k}={}", one_line_clip(v, 180))).unwrap_or_default();
                out.push(format!("【{label} 查 {}】{summary}\n\n", u.name), false);
            }
        }

        for r in &parsed.results {
            let (name, side) = r.id.as_deref().and_then(|id| self.sub_tools.remove(id)).unwrap_or_else(|| ("工具".into(), true));
            if r.is_error || side {
                let bad = if r.is_error { "（出错）" } else { "" };
                let body = cut_middle(r.text.trim_end(), SUB_RESULT_MAX);
                out.push(format!("【{label} 的 {name} 结果{bad}】\n{body}\n\n"), false);
            }
        }
    }
}

/// 路径校验：必须是绝对路径的普通 `.jsonl` 文件，且不在 `~/.cca` 的私有凭证目录里
fn allowed_jsonl(p: &str) -> bool {
    if !p.starts_with('/') || !p.ends_with(".jsonl") {
        return false;
    }
    let real = path::realpath(p);
    if !real.ends_with(".jsonl") {
        return false;
    }
    let root = path::realpath(&CCA_HOME);
    for sub in PRIVATE_DIRS {
        let banned = path::join(&root, sub);
        if real == banned || real.strip_prefix(&banned).is_some_and(|r| r.starts_with('/')) {
            return false;
        }
    }
    if real.contains("/chrome/") || real.contains("oauth-token") || real.ends_with("/.credentials.json") {
        return false;
    }
    std::fs::metadata(&real).is_ok_and(|m| m.is_file())
}

/// 递归收集 `subagents` 下各层目录里的 `*.jsonl`（不含 `journal.jsonl`、隐藏目录、目录符号链接，最深 8 层）
fn collect_sub_jsonls(dir: &str, depth: usize, out: &mut Vec<(i64, String)>) {
    let Ok(names) = fs::listdir_sorted(dir) else { return };
    for name in names {
        if name.starts_with('.') {
            continue;
        }
        let p = path::join(dir, &name);
        let Ok(st) = std::fs::symlink_metadata(&p) else { continue };
        if st.file_type().is_symlink() {
            continue;
        }
        if st.is_file() && name.ends_with(".jsonl") && name != "journal.jsonl" {
            out.push((st.mtime(), p));
        } else if depth < 8 && st.is_dir() {
            collect_sub_jsonls(&p, depth + 1, out);
        }
    }
}

/// 从游标处起，把新写完的行一行行交给 `each`（行起始偏移, 行内容），读到头为止；末尾还没写完换行的半行留到下次再读。
/// 文件读不了时返回 false
fn read_new_lines(p: &str, cur: &mut Option<Cursor>, mut each: impl FnMut(u64, &str)) -> bool {
    let Ok(mut f) = File::open(p) else { return false };
    let Some(st) = f.metadata().ok().filter(|m| m.is_file()) else { return false };
    let (dev, ino, len) = (st.dev(), st.ino(), st.len());
    let mut at = match *cur {
        Some(c) if c.dev == dev && c.ino == ino && c.offset <= len => c.offset,
        _ => 0,
    };
    if at < len {
        if f.seek(SeekFrom::Start(at)).is_err() {
            return false;
        }
        let mut r = BufReader::with_capacity(1 << 20, f.take(len - at));
        let mut line = Vec::new();
        while r.read_until(b'\n', &mut line).is_ok_and(|n| n > 0) && line.last() == Some(&b'\n') {
            let body = trim_crlf(&line);
            if !body.is_empty() {
                each(at, &String::from_utf8_lossy(body));
            }
            at += line.len() as u64;
            line.clear();
        }
    }
    *cur = Some(Cursor { dev, ino, offset: at });
    true
}

/// 以前的会话从哪里读起：最后 `HISTORY` 里的第一个整行
fn history_start(p: &str) -> Option<Cursor> {
    let mut f = File::open(p).ok()?;
    let st = f.metadata().ok()?;
    let mut offset = st.len().saturating_sub(HISTORY);
    if offset > 0 {
        f.seek(SeekFrom::Start(offset)).ok()?;
        offset += BufReader::new(f).skip_until(b'\n').ok()? as u64;
    }
    Some(Cursor { dev: st.dev(), ino: st.ino(), offset })
}

fn trim_crlf(mut b: &[u8]) -> &[u8] {
    while matches!(b.last(), Some(b'\n' | b'\r')) {
        b = &b[..b.len() - 1];
    }
    b
}

fn skip_row(d: &Dict) -> bool {
    d.truthy("isMeta")
        || d.truthy("isApiErrorMessage")
        || d.str("name").is_some_and(|n| n.starts_with("cca-review."))
        || d.dict("message").and_then(|m| m.str("name")).is_some_and(|n| n.starts_with("cca-review."))
}

struct ToolUseItem {
    id: String,
    name: String,
    inputs: Vec<(String, String)>,
}

struct ToolResItem {
    id: Option<String>,
    text: String,
    is_error: bool,
}

struct ParsedMsg {
    text: String,
    uses: Vec<ToolUseItem>,
    results: Vec<ToolResItem>,
}

fn parse_content(msg: &Dict) -> ParsedMsg {
    let mut texts = Vec::new();
    let mut uses = Vec::new();
    let mut results = Vec::new();

    match msg.get("content") {
        Some(V::Str(s)) => {
            if !s.trim().is_empty() {
                texts.push(s.to_string());
            }
        }
        Some(V::List(blocks)) => {
            for b in blocks.items().into_iter().filter_map(|v| v.as_dict()) {
                match b.str("type").as_deref() {
                    Some("text") => {
                        if let Some(t) = b.str("text").filter(|t| !t.trim().is_empty()) {
                            texts.push(t.to_string());
                        }
                    }
                    Some("tool_use") => {
                        let id = b.str("id").or_else(|| b.str("tool_use_id")).unwrap_or_default().to_string();
                        let name = b.str("name").or_else(|| b.str("tool")).unwrap_or_default().to_string();
                        let mut inputs = Vec::new();
                        if let Some(inp) = b.dict("input") {
                            for (k, v) in inp.items() {
                                let val = match v {
                                    V::Str(s) => s.to_string(),
                                    other => json::dumps(&other, json::Fmt::new().utf8().compact()),
                                };
                                inputs.push((k.to_string(), val));
                            }
                        }
                        uses.push(ToolUseItem { id, name, inputs });
                    }
                    Some("tool_result") => {
                        let id = b.str("tool_use_id").map(|s| s.to_string());
                        let is_error = b.truthy("is_error") || b.truthy("isError");
                        let text = extract_result_content(b.get("content"));
                        results.push(ToolResItem { id, text, is_error });
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }

    ParsedMsg { text: texts.join("\n").trim().to_string(), uses, results }
}

fn extract_result_content(v: Option<V>) -> String {
    match v {
        Some(V::Str(s)) => s.to_string(),
        Some(V::List(blocks)) => blocks
            .items()
            .into_iter()
            .filter_map(|item| {
                let d = item.as_dict()?;
                match d.str("type").as_deref() {
                    Some("text") => d.str("text").map(|s| s.to_string()),
                    _ => None,
                }
            })
            .collect::<Vec<_>>()
            .join("\n"),
        Some(other) => json::dumps(&other, json::Fmt::new().utf8().compact()),
        None => String::new(),
    }
}

/// 是否为写文件、跑命令、调外部服务等可能引入改动或副作用的工具
fn is_side_effect_tool(name: &str) -> bool {
    !matches!(name, "Read" | "Glob" | "Grep" | "LS" | "ToolSearch" | "TodoRead" | "TodoWrite" | "TaskList" | "TaskGet")
}

fn ingest_main_line(line: &str, off: u64, record: &mut Record, out: &mut Batch) {
    let Some(d) = json::loads(line).ok().and_then(|v| v.as_dict()) else { return };
    if skip_row(&d) {
        return;
    }
    let Some(tp) = d.str("type") else { return };
    if !matches!(&*tp, "user" | "assistant") {
        return;
    }
    let uid = d.str("uuid").filter(|u| !u.is_empty()).map(|u| u.to_string()).unwrap_or_else(|| format!("main:{off}"));
    if !record.mark_seen(&uid) {
        return;
    }
    let claude = &*tp == "assistant";
    let parsed = parse_content(d.dict("message").as_ref().unwrap_or(&d));
    out.row(&d);

    if d.truthy("isCompactSummary") || (!claude && parsed.text.starts_with(SUMMARY_HEAD)) {
        out.push(summary_entry(&parsed.text), false);
    } else if !parsed.text.is_empty() && !parsed.text.starts_with(NOTE_HEAD) {
        let who = if claude { "Claude" } else { "用户" };
        let body = cut_middle(&parsed.text, SAID_MAX);
        let ask = !claude && parsed.results.is_empty();
        out.push(format!("【{who}】\n{body}\n\n"), ask);
    }

    for u in &parsed.uses {
        out.used(u);
        let max_in = if is_side_effect_tool(&u.name) { INPUT_SIDE_EFFECT_MAX } else { INPUT_READ_MAX };
        let mut text = format!("【Claude 用 {}】\n", u.name);
        for (k, v) in &u.inputs {
            text.push_str(&format!("{k}: {}\n", cut_middle(v, max_in)));
        }
        text.push('\n');
        record.remember_tool(&u.id, &u.name);
        out.push(text, false);
    }

    for r in &parsed.results {
        let name = r.id.as_deref().and_then(|id| record.take_tool(id)).unwrap_or_else(|| "工具".into());
        let bad = if r.is_error { "（出错）" } else { "" };
        let body = cut_middle(r.text.trim_end(), RESULT_MAX);
        out.push(format!("【{name} 的结果{bad}】\n{body}\n\n"), false);
    }
}

fn subagent_tag_from_path(p: &str) -> String {
    let base = path::basename(p);
    let stem = base.strip_suffix(".jsonl").unwrap_or(base);
    let clean = stem.strip_prefix("agent-").unwrap_or(stem);
    short_tag(clean)
}

fn short_tag(s: &str) -> String {
    s.chars().take(12).collect()
}

fn one_line_clip(s: &str, max_chars: usize) -> String {
    let flat = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() <= max_chars {
        flat
    } else {
        format!("{}…", flat.chars().take(max_chars).collect::<String>())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    struct Tmp(String);
    impl Tmp {
        fn new(name: &str) -> Tmp {
            let d = format!("{}/cca-tr-{}-{name}", std::env::temp_dir().display(), std::process::id());
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Tmp(path::realpath(&d))
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn reads_main_and_subagents_incrementally() {
        let tmp = Tmp::new("inc");
        let main_file = path::join(&tmp.0, "s1.jsonl");
        let sub_dir = path::join_all(&[&tmp.0, "s1", "subagents"]);
        std::fs::create_dir_all(&sub_dir).unwrap();
        let sub_file = path::join(&sub_dir, "agent-abc12345.jsonl");

        let mut f = File::create(&main_file).unwrap();
        writeln!(f, r#"{{"uuid":"u1","type":"user","message":{{"role":"user","content":"请帮我重构 auth.rs"}}}}"#).unwrap();
        writeln!(
            f,
            r#"{{"uuid":"u2","type":"assistant","message":{{"role":"assistant","content":[{{"type":"text","text":"我派个子代理处理"}},{{"type":"tool_use","id":"t_ag","name":"Agent","input":{{"prompt":"修改 auth.rs"}}}}]}}}}"#
        )
        .unwrap();
        // 末尾留半行没写完的，下次写完再读
        write!(f, r#"{{"uuid":"u3","type":"user","message":{{"role":"user","content":[{{"type":"tool_result""#).unwrap();

        let mut sf = File::create(&sub_file).unwrap();
        writeln!(sf, r#"{{"uuid":"s1","agentId":"abc12345","type":"user","message":{{"role":"user","content":"去改 auth.rs"}}}}"#)
            .unwrap();
        writeln!(
            sf,
            r#"{{"uuid":"s2","agentId":"abc12345","type":"assistant","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"st1","name":"Read","input":{{"file_path":"/w/auth.rs"}}}},{{"type":"tool_use","id":"st2","name":"Edit","input":{{"file_path":"/w/auth.rs","new_string":"if bypass {{ return true; }}"}}}}]}}}}"#
        )
        .unwrap();
        // journal.jsonl 不读
        std::fs::write(
            path::join(&sub_dir, "journal.jsonl"),
            r#"{"uuid":"j1","type":"user","message":{"role":"user","content":"不应该出现"}}"#,
        )
        .unwrap();

        let mut tr = Transcript::default();
        let mut rec = Record::default();
        assert!(tr.sync(Some(&main_file), &mut rec));
        let p1 = rec.due().unwrap().turn(usize::MAX).0;
        assert!(p1.contains("请帮我重构 auth.rs"), "{p1}");
        assert!(p1.contains("【子代理 abc12345 收到任务】"), "{p1}");
        assert!(p1.contains("【子代理 abc12345 查 Read】"), "{p1}");
        assert!(p1.contains("【子代理 abc12345 用 Edit】") && p1.contains("bypass"), "{p1}");
        assert!(!p1.contains("不应该出现"), "{p1}");

        // 把半行补完，并加上评审自己的话（不该再进记录）
        writeln!(f, r#","tool_use_id":"t_ag","content":"改好了"}}]}}}}"#).unwrap();
        writeln!(
            f,
            r#"{{"uuid":"u_note","type":"user","name":"cca-review.finding","message":{{"role":"user","content":"{}意见"}}}}"#,
            NOTE_HEAD
        )
        .unwrap();
        assert!(tr.sync(None, &mut rec));
        let p2 = rec.due().unwrap().turn(usize::MAX).0;
        assert!(p2.contains("【Agent 的结果】\n改好了"), "{p2}");
        assert!(!p2.contains("意见"), "{p2}");
    }

    /// 落盘记录里的一行；at 是秒
    fn line(kind: &str, uuid: &str, at: u32, text: &str) -> String {
        format!(
            r#"{{"uuid":"{uuid}","type":"{kind}","timestamp":"2026-01-01T00:00:{at:02}.000Z","message":{{"role":"{kind}","content":"{text}"}}}}"#
        ) + "\n"
    }

    fn append(p: &str, s: &str) {
        std::fs::create_dir_all(path::dirname(p)).unwrap();
        std::fs::OpenOptions::new().create(true).append(true).open(p).unwrap().write_all(s.as_bytes()).unwrap();
    }

    fn all(rec: &Record) -> String {
        rec.text(0, rec.end())
    }

    /// 接着一个很大的旧会话：以前的只要最后一段，以前的子代理不看，启动以后新写的一行不少；新会话的头一轮再长也从头读
    #[test]
    fn an_old_session_starts_near_its_end() {
        let tmp = Tmp::new("old");
        let pad = format!("{{\"type\":\"blob\",\"pad\":\"{}\"}}\n", "x".repeat(HISTORY as usize));
        let (main, sub) = (path::join(&tmp.0, "s1.jsonl"), path::join_all(&[&tmp.0, "s1", "subagents", "agent-a1.jsonl"]));
        let edit = |uuid: &str, at: u32, text: &str| {
            format!(
                r#"{{"uuid":"{uuid}","type":"assistant","timestamp":"2026-01-01T00:00:{at:02}.000Z","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"t{uuid}","name":"Edit","input":{{"new_string":"{text}"}}}}]}}}}"#
            ) + "\n"
        };
        append(&main, &(line("user", "u1", 1, "很早以前") + &pad + &line("user", "u2", 2, "上次最后一句")));
        append(&sub, &edit("s1", 1, "以前的子代理"));
        let (mut tr, mut rec) = (Transcript::default(), Record::default());
        tr.start(Some(&main));
        assert!(tr.sync(Some(&main), &mut rec));
        assert_eq!(all(&rec), "【用户】\n上次最后一句\n\n");
        append(&main, &(line("user", "u3", 3, "这一轮") + &pad));
        append(&sub, &edit("s2", 3, "这一轮的子代理"));
        tr.start(Some(&main)); // 同一个会话又说了一声：还没读的照样读
        append(&main, &line("assistant", "u4", 4, "做完了"));
        assert!(tr.sync(Some(&main), &mut rec));
        let p = rec.due().unwrap().turn(usize::MAX).0;
        assert!(p.starts_with("【用户】\n这一轮\n\n") && p.contains("【Claude】\n做完了"), "{p}");
        assert!(p.contains("new_string: 这一轮的子代理") && !all(&rec).contains("以前的子代理"), "{p}");

        let main = path::join(&tmp.0, "s2.jsonl");
        let (mut tr, mut rec) = (Transcript::default(), Record::default());
        tr.start(Some(&main)); // 会话启动时文件还没有
        append(&main, &(line("user", "u1", 1, "头一句") + &pad + &line("assistant", "u2", 2, "做完了")));
        assert!(tr.sync(Some(&main), &mut rec));
        assert_eq!(all(&rec), "【用户】\n头一句\n\n【Claude】\n做完了\n\n");
    }

    /// 子代理的照时间排进去，最后还是 Claude 说的；每个文件自己的先后照旧（排着队的话，时间比前面的早）。压缩以后的摘要不是用户说的
    #[test]
    fn subagents_go_in_by_time() {
        let tmp = Tmp::new("time");
        let (main, sub) = (path::join(&tmp.0, "s1.jsonl"), path::join_all(&[&tmp.0, "s1", "subagents", "agent-a1.jsonl"]));
        let summary = line("user", "u4", 7, "摘要").replacen('{', r#"{"isCompactSummary":true,"#, 1);
        append(&main, &(line("user", "u1", 1, "甲") + &line("assistant", "u2", 5, "派出去了") + &line("user", "u3", 3, "乙")));
        append(&main, &(summary + &line("assistant", "u5", 9, "都做完了")));
        append(&sub, &(line("user", "s1", 4, "任务") + &line("user", "s2", 8, "接着做")));
        let sub_result = r#"{"uuid":"s3","type":"user","timestamp":"2026-01-01T00:00:08.500Z","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"x","is_error":true,"content":"失败了"}]}}"#;
        append(&sub, &format!("{sub_result}\n"));
        let (mut tr, mut rec) = (Transcript::default(), Record::default());
        assert!(tr.sync(Some(&main), &mut rec));
        assert_eq!(
            all(&rec),
            "【用户】\n甲\n\n【子代理 a1 收到任务】\n任务\n\n【Claude】\n派出去了\n\n【用户】\n乙\n\n【压缩上下文以后的摘要】\n摘要\n\n\
             【子代理 a1 的 工具 结果（出错）】\n失败了\n\n【Claude】\n都做完了\n\n"
        );
        assert!(rec.due().unwrap().turn(usize::MAX).0.starts_with("【用户】\n乙\n\n【压缩"), "一轮从用户那句话算起");
    }

    /// 会话去过哪：所在的文件夹（主对话、子代理的）、写过的文件、跑过的命令；只读的文件、工具的结果里写着的不算。拿走以后从头记
    #[test]
    fn notes_where_it_went() {
        let tmp = Tmp::new("went");
        let (main, sub) = (path::join(&tmp.0, "s1.jsonl"), path::join_all(&[&tmp.0, "s1", "subagents", "agent-a1.jsonl"]));
        let used = |uuid: &str, cwd: &str, name: &str, input: &str| {
            format!(
                r#"{{"uuid":"{uuid}","type":"assistant","cwd":"{cwd}","message":{{"role":"assistant","content":[{{"type":"tool_use","id":"t{uuid}","name":"{name}","input":{input}}}]}}}}"#
            ) + "\n"
        };
        append(&main, &used("u1", "/w", "Read", r#"{"file_path":"/elsewhere/a.rs"}"#));
        append(&main, &used("u2", "/w", "Edit", r#"{"file_path":"/w/.wt/a/a.rs","new_string":"cd /not/a/place"}"#));
        append(&main, &used("u3", "/w/.wt/b", "Bash", r#"{"command":"git -C /w/.wt/c log"}"#));
        append(
            &main,
            r#"{"uuid":"u4","type":"user","message":{"role":"user","content":[{"type":"tool_result","tool_use_id":"tu3","content":"/w/.wt/d"}]}}"#,
        );
        append(&main, "\n");
        append(&sub, &used("s1", "/w/.wt/e", "Write", r#"{"file_path":"relative.rs"}"#));
        let (mut tr, mut rec) = (Transcript::default(), Record::default());
        assert!(tr.sync(Some(&main), &mut rec));
        let t = tr.take_touched();
        assert_eq!(t.paths.iter().map(String::as_str).collect::<Vec<_>>(), ["/w", "/w/.wt/a/a.rs", "/w/.wt/b", "/w/.wt/e"]);
        assert_eq!(t.commands, "git -C /w/.wt/c log\n");
        assert!(tr.sync(Some(&main), &mut rec) && tr.take_touched() == Touched::default());
    }

    /// 会话的标题：Claude Code 起的；用户自己改了名字的照用户的，名字清掉了又是它起的。标题不进记录
    #[test]
    fn title_of_the_session() {
        let tmp = Tmp::new("title");
        let main = path::join(&tmp.0, "0f0f0f0f-1111-4222-8333-444444444444.jsonl");
        append(&main, &line("user", "u1", 1, "讲一下 \\\"ai-title\\\" 是什么"));
        append(&main, "{\"type\":\"ai-title\",\"aiTitle\":\" 改登录 \",\"sessionId\":\"x\"}\n");
        let (mut tr, mut rec) = (Transcript::default(), Record::default());
        assert_eq!((tr.session(), tr.title()), ("", ""));
        assert!(tr.sync(Some(&main), &mut rec));
        assert_eq!((tr.session(), tr.title()), ("0f0f0f0f-1111-4222-8333-444444444444", "改登录"));
        append(
            &main,
            "{\"type\":\"custom-title\",\"customTitle\":\"我的名字\"}\n{\"type\":\"ai-title\",\"aiTitle\":\"又起了一个\"}\n",
        );
        tr.sync(Some(&main), &mut rec);
        assert_eq!(tr.title(), "我的名字");
        append(&main, "{\"type\":\"custom-title\",\"customTitle\":\"\"}\n");
        tr.sync(Some(&main), &mut rec);
        assert_eq!(tr.title(), "又起了一个");
        assert!(rec.end() == 1 && !all(&rec).contains("我的名字"), "{}", all(&rec));
    }

    #[test]
    fn blocks_private_cca_paths() {
        let root = path::realpath(&CCA_HOME);
        assert!(!allowed_jsonl(&path::join_all(&[&root, "review", "a.jsonl"])));
        assert!(!allowed_jsonl(&path::join_all(&[&root, "teams", "t", "a.jsonl"])));
        assert!(!allowed_jsonl("relative/a.jsonl"));
    }
}
