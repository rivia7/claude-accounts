//! 旁路直读 Claude Code 的会话落盘 `.jsonl`（主会话 + `<会话>/subagents/**/*.jsonl`）：
//! - 不受插件层 `$.session.messages()` 的短截断限制，写文件、执行命令等副作用工具的参数保留到大上限；
//! - 把子代理（Task / Agent / workflow）收到的任务、调用的副作用工具和出错结果一并收入记录，堵死“派子代理暗改文件”的盲区；
//! - 按 `(dev, ino, offset)` 增量读完整的行，已经收过的行照 `Record` 的 `seen` 去重。

use super::record::{cut_middle, Record, NOTE_HEAD};
use crate::core::base::CCA_HOME;
use crate::py::obj::{Dict, V};
use crate::py::{fs, json, path};
use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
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
/// 单次从一个 `.jsonl` 最多读多少字节（防止异常超大文件卡住接收进程）
const READ_CAP: usize = 24 << 20;

/// `~/.cca` 下绝不允许当作会话记录去读的私有子目录
const PRIVATE_DIRS: &[&str] = &["teams", "secrets", "review", "swarm", "core", "policy", "hub"];

#[derive(Clone, Copy, Debug)]
struct Cursor {
    dev: u64,
    ino: u64,
    offset: u64,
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
}

impl Transcript {
    /// 记住并尝试从 `transcript_path`（以及它的 `subagents/` 目录）增量读取新记录写进 `record`。
    /// 返回是否成功对上了磁盘上的会话 `.jsonl`（没对上时调用方可回退用 mod 传来的 `rows`）
    pub fn sync(&mut self, transcript_path: Option<&str>, record: &mut Record) -> bool {
        if let Some(p) = transcript_path.map(str::trim).filter(|p| !p.is_empty()) {
            if p != self.main_path {
                self.main_path = p.to_string();
                self.main_cur = None;
                self.sub_curs.clear();
                self.sub_tools.clear();
                self.sub_prompted.clear();
            }
        }
        if self.main_path.is_empty() || !allowed_jsonl(&self.main_path) {
            return false;
        }
        let Some(lines) = read_new_lines(&self.main_path, &mut self.main_cur) else {
            return false;
        };
        for (off, line) in &lines {
            ingest_main_line(line, *off, record);
        }
        self.sync_subagents(record);
        true
    }

    fn sync_subagents(&mut self, record: &mut Record) {
        let Some(stem) = self.main_path.strip_suffix(".jsonl") else { return };
        let sub_root = path::join(stem, "subagents");
        if !std::fs::symlink_metadata(&sub_root).is_ok_and(|m| m.is_dir()) {
            return;
        }
        let mut files = Vec::new();
        collect_sub_jsonls(&sub_root, 0, &mut files);
        files.sort_by(|a, b| a.0.cmp(&b.0).then_with(|| a.1.cmp(&b.1)));
        for (_, sub_path) in files {
            let mut cur = self.sub_curs.get(&sub_path).copied();
            if let Some(lines) = read_new_lines(&sub_path, &mut cur) {
                if let Some(c) = cur {
                    self.sub_curs.insert(sub_path.clone(), c);
                }
                let fallback_tag = subagent_tag_from_path(&sub_path);
                for (off, line) in &lines {
                    self.ingest_sub_line(&sub_path, &fallback_tag, line, *off, record);
                }
            }
        }
    }

    fn ingest_sub_line(&mut self, sub_path: &str, fallback_tag: &str, line: &str, off: u64, record: &mut Record) {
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

        if !claude
            && parsed.results.is_empty()
            && !parsed.text.is_empty()
            && !parsed.text.starts_with(NOTE_HEAD)
            && self.sub_prompted.insert(sub_path.to_string())
        {
            let body = cut_middle(&parsed.text, SUB_TASK_MAX);
            record.push_entry(&format!("【{label} 收到任务】\n{body}\n\n"), false);
        }

        for u in &parsed.uses {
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
                record.push_entry(&text, false);
            } else {
                let summary = u.inputs.first().map(|(k, v)| format!(" {k}={}", one_line_clip(v, 180))).unwrap_or_default();
                record.push_entry(&format!("【{label} 查 {}】{summary}\n\n", u.name), false);
            }
        }

        for r in &parsed.results {
            let (name, side) = r.id.as_deref().and_then(|id| self.sub_tools.remove(id)).unwrap_or_else(|| ("工具".into(), true));
            if r.is_error || side {
                let bad = if r.is_error { "（出错）" } else { "" };
                let body = cut_middle(r.text.trim_end(), SUB_RESULT_MAX);
                record.push_entry(&format!("【{label} 的 {name} 结果{bad}】\n{body}\n\n"), false);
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

/// 从 `path` 按游标增量读新写完的行 `[(行起始偏移, 行内容)]`；末尾还没写完换行的半行留到下次再读
fn read_new_lines(p: &str, cur: &mut Option<Cursor>) -> Option<Vec<(u64, String)>> {
    let st = std::fs::metadata(p).ok()?;
    if !st.is_file() {
        return None;
    }
    let (dev, ino, len) = (st.dev(), st.ino(), st.len());
    let start = match *cur {
        Some(c) if c.dev == dev && c.ino == ino && c.offset <= len => c.offset,
        _ => 0,
    };
    if start == len {
        *cur = Some(Cursor { dev, ino, offset: len });
        return Some(Vec::new());
    }
    let mut f = File::open(p).ok()?;
    f.seek(SeekFrom::Start(start)).ok()?;
    let to_read = (len - start).min(READ_CAP as u64) as usize;
    let mut buf = Vec::with_capacity(to_read.min(64 * 1024));
    f.take(to_read as u64).read_to_end(&mut buf).ok()?;
    let Some(last_nl) = buf.iter().rposition(|&b| b == b'\n') else {
        *cur = Some(Cursor { dev, ino, offset: start });
        return Some(Vec::new());
    };
    let consumed = &buf[..=last_nl];
    *cur = Some(Cursor { dev, ino, offset: start + consumed.len() as u64 });

    let mut out = Vec::new();
    let mut pos = 0usize;
    for slice in consumed.split_inclusive(|&b| b == b'\n') {
        let off = start + pos as u64;
        pos += slice.len();
        let trimmed = trim_crlf(slice);
        if !trimmed.is_empty() {
            out.push((off, String::from_utf8_lossy(trimmed).into_owned()));
        }
    }
    Some(out)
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

fn ingest_main_line(line: &str, off: u64, record: &mut Record) {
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

    if !parsed.text.is_empty() && !parsed.text.starts_with(NOTE_HEAD) {
        let who = if claude { "Claude" } else { "用户" };
        let body = cut_middle(&parsed.text, SAID_MAX);
        let ask = !claude && parsed.results.is_empty();
        record.push_entry(&format!("【{who}】\n{body}\n\n"), ask);
    }

    for u in &parsed.uses {
        let max_in = if is_side_effect_tool(&u.name) { INPUT_SIDE_EFFECT_MAX } else { INPUT_READ_MAX };
        let mut text = format!("【Claude 用 {}】\n", u.name);
        for (k, v) in &u.inputs {
            text.push_str(&format!("{k}: {}\n", cut_middle(v, max_in)));
        }
        text.push('\n');
        record.remember_tool(&u.id, &u.name);
        record.push_entry(&text, false);
    }

    for r in &parsed.results {
        let name = r.id.as_deref().and_then(|id| record.take_tool(id)).unwrap_or_else(|| "工具".into());
        let bad = if r.is_error { "（出错）" } else { "" };
        let body = cut_middle(r.text.trim_end(), RESULT_MAX);
        record.push_entry(&format!("【{name} 的结果{bad}】\n{body}\n\n"), false);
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
        let p1 = rec.due().unwrap();
        assert!(p1.next.contains("请帮我重构 auth.rs"), "{}", p1.next);
        assert!(p1.next.contains("【子代理 abc12345 收到任务】"), "{}", p1.next);
        assert!(p1.next.contains("【子代理 abc12345 查 Read】"), "{}", p1.next);
        assert!(p1.next.contains("【子代理 abc12345 用 Edit】") && p1.next.contains("bypass"), "{}", p1.next);
        assert!(!p1.next.contains("不应该出现"), "{}", p1.next);

        // 把半行补完，并加上评审自己的话（不该再进记录）
        writeln!(f, r#","tool_use_id":"t_ag","content":"改好了"}}]}}}}"#).unwrap();
        writeln!(
            f,
            r#"{{"uuid":"u_note","type":"user","name":"cca-review.finding","message":{{"role":"user","content":"{}意见"}}}}"#,
            NOTE_HEAD
        )
        .unwrap();
        assert!(tr.sync(None, &mut rec));
        let p2 = rec.due().unwrap();
        assert!(p2.next.contains("【Agent 的结果】\n改好了"), "{}", p2.next);
        assert!(!p2.next.contains("意见"), "{}", p2.next);
    }

    #[test]
    fn blocks_private_cca_paths() {
        let root = path::realpath(&CCA_HOME);
        assert!(!allowed_jsonl(&path::join_all(&[&root, "review", "a.jsonl"])));
        assert!(!allowed_jsonl(&path::join_all(&[&root, "teams", "t", "a.jsonl"])));
        assert!(!allowed_jsonl("relative/a.jsonl"));
    }
}
