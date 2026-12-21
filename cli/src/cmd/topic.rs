//! 会话的内容简介（一句话，认得出是哪个会话）：三种工具各自给会话起的标题、用户改过的名字，都没有时是用户说过的一句话。「会话」页、
//! `cca cost sessions`（cost/sessions.rs）和并行评审的记录（review/log.rs）照它。只读，读不到是空的。远程会话的另经钩子、终端标题来
//! （remote/hook.rs，docs/dev/remote.md「会话的内容简介」），清理成一行、最多几个字是同一个 `topic_text`。

use super::cost;
use super::remote::local::topic_text;
use crate::core::model::adir;
use crate::core::tool::{agy, Using};
use crate::py::obj::Dict;
use crate::py::{fs, json, path};
use std::collections::HashMap;
use std::io::{Read, Seek, SeekFrom};

/// Claude Code 的会话记录只读最后这么多：它隔一阵就把标题那几行在末尾重写一遍（自己的 `--resume` 列表也只读末尾）。2026-12-21 量过
/// 维护者的 Mac：近 30 天 246 个会话里有标题的 225 个都在最后 73 KB 以内，别的都有最后一次说的话
const TAIL: u64 = 128 * 1024;
/// 从会话库里最多取这么多个字（第一次说的话可能很长，清理以后只留 TOPIC_MAX 个）
const TAKE: usize = 400;

/// Claude Code 会话记录里标题的那几种行（开头都是 `{"type":"…"`），后面的算数
#[derive(Clone, Default)]
pub struct Titles {
    /// 用户改的名字（/rename）
    custom: String,
    /// Claude Code 起的
    ai: String,
    /// 用户最后一次说的话
    prompt: String,
}

impl Titles {
    /// 一行：是那几种时记下。用户的名字清掉了（空的）又照 Claude Code 起的
    pub fn line(&mut self, line: &str) {
        let Some(kind) = line.strip_prefix("{\"type\":\"") else { return };
        let (into, key) = match kind {
            k if k.starts_with("custom-title\"") => (&mut self.custom, "customTitle"),
            k if k.starts_with("ai-title\"") => (&mut self.ai, "aiTitle"),
            k if k.starts_with("last-prompt\"") => (&mut self.prompt, "lastPrompt"),
            _ => return,
        };
        if let Some(said) = json::loads(line).ok().and_then(|v| v.as_dict()).and_then(|d| d.str(key)) {
            *into = topic_text(&said);
        }
    }

    /// 标题：用户改的，或者 Claude Code 起的
    pub fn title(&self) -> &str {
        if self.custom.is_empty() {
            &self.ai
        } else {
            &self.custom
        }
    }

    /// 标题，没有时是最后一次说的话
    pub fn topic(&self) -> &str {
        if self.title().is_empty() {
            &self.prompt
        } else {
            self.title()
        }
    }
}

/// Claude Code 的一个会话（会话记录的路径）
pub fn claude(p: &str) -> String {
    let read = || -> std::io::Result<Vec<u8>> {
        let mut f = std::fs::File::open(p)?;
        let from = f.metadata()?.len().saturating_sub(TAIL);
        f.seek(SeekFrom::Start(from))?;
        let mut tail = Vec::new();
        f.take(TAIL).read_to_end(&mut tail)?;
        Ok(tail)
    };
    let mut t = Titles::default();
    for line in read().unwrap_or_default().split(|b| *b == b'\n').filter(|l| l.starts_with(b"{\"type\":\"")) {
        if let Ok(line) = std::str::from_utf8(line) {
            t.line(line);
        }
    }
    t.topic().to_string()
}

/// Codex 的这几个会话：id → 标题（它起的、/rename 改的），没有时是第一次说的话。旧版的会话库没有 `name` 这一列：那一句放在后面，
/// 出错（`-bail` 停在那里）时前面的照样有
pub fn codex(ids: &[&str]) -> HashMap<String, String> {
    let quoted = ids.iter().map(|id| super::codex::sql_quote(id)).collect::<Vec<String>>().join(",");
    let ask =
        |col: &str| format!("SELECT id, hex(substr({col}, 1, {TAKE})) FROM threads WHERE id IN ({quoted}) AND {col} <> '';\n");
    let mut out = HashMap::new();
    if ids.is_empty() {
        return out;
    }
    for line in super::codex::state_query(&(ask("first_user_message") + &ask("name"))).unwrap_or_default().lines() {
        let Some((id, said)) = line.trim_end().split_once('|') else { continue };
        let said =
            topic_text(&crate::py::hash::from_hex(said).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default());
        if !said.is_empty() {
            out.insert(id.to_string(), said);
        }
    }
    out
}

/// Antigravity 的这几个会话：id → 标题（各账号共用的 `annotations/<会话 id>.pbtxt`），没有时照各账号的 `conversation_summaries.db`：
/// 标题，再没有是第一次说的话
pub fn antigravity(ids: &[&str]) -> HashMap<String, String> {
    let tool = agy();
    let notes = path::join_all(&[&tool.master, "antigravity-cli", "annotations"]);
    let mut out: HashMap<String, String> = HashMap::new();
    let mut rest: Vec<&str> = Vec::new();
    for id in ids {
        match super::agy::pbtxt_file_title(&path::join(&notes, &format!("{id}.pbtxt"))).map(|t| topic_text(&t)) {
            Some(t) if !t.is_empty() => {
                out.insert(id.to_string(), t);
            }
            _ => rest.push(id),
        }
    }
    if rest.is_empty() {
        return out;
    }
    let mut said: HashMap<String, String> = HashMap::new();
    let table = fs::load_quiet(&tool.table).and_then(|t| t.as_dict()).unwrap_or_default();
    let _using = Using::tool(tool);
    for key in table.keys() {
        let db = path::join_all(&[&adir(&key), tool.sub, "antigravity-cli", "conversation_summaries.db"]);
        if !path::isfile(&db) {
            continue;
        }
        for (id, title, preview) in cost::agy::summary_rows(&db, &rest) {
            for (into, text) in [(&mut out, title), (&mut said, preview)] {
                let text = topic_text(&text);
                if !text.is_empty() && !text.eq_ignore_ascii_case("(untitled)") {
                    into.entry(id.clone()).or_insert(text);
                }
            }
        }
    }
    for (id, text) in said {
        out.entry(id).or_insert(text);
    }
    out
}

/// Claude Code 的会话记录在哪：会话 id → 路径（`projects/<项目>/<会话 id>.jsonl`；同一个会话有几份时是最后动过的那份）。paths 是读过的文件
pub fn claude_files(root: &str, paths: &Dict) -> HashMap<String, String> {
    let changed = |p: &str| std::fs::metadata(p).and_then(|m| m.modified()).ok();
    let mut out: HashMap<String, String> = HashMap::new();
    for p in paths.keys() {
        let Some((project, name)) = p.strip_prefix(root).and_then(|r| r.strip_prefix('/')).and_then(|r| r.split_once('/')) else {
            continue;
        };
        let Some(id) = name.strip_suffix(".jsonl").filter(|id| !project.is_empty() && !id.contains('/')) else { continue };
        if out.get(id).is_none_or(|had| changed(&p) > changed(had)) {
            out.insert(id.to_string(), p.to_string());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict;

    /// 用户改的名字在前，清掉了又照 Claude Code 起的，都没有时是最后一次说的话；没带那一项的、别的行不动
    #[test]
    fn titles_in_a_transcript() {
        let mut t = Titles::default();
        assert_eq!((t.title(), t.topic()), ("", ""));
        t.line(r#"{"type":"last-prompt","lastPrompt":"先修 \n 登录","sessionId":"s"}"#);
        assert_eq!((t.title(), t.topic()), ("", "先修 登录"));
        t.line(r#"{"type":"ai-title","aiTitle":"修复登录","sessionId":"s"}"#);
        assert_eq!((t.title(), t.topic()), ("修复登录", "修复登录"));
        t.line(r#"{"type":"custom-title","customTitle":"我起的","sessionId":"s"}"#);
        assert_eq!(t.title(), "我起的");
        for other in [
            r#"{"type":"custom-title","sessionId":"s"}"#,
            r#"{"type":"ai-title","aiTitle":3}"#,
            r#"{"type":"user","message":{"content":"{\"type\":\"custom-title\",\"customTitle\":\"假的\"}"}}"#,
            r#" {"type":"custom-title","customTitle":"开头不对"}"#,
            r#"{"type":"custom-title","customTitle":"没写完"#,
        ] {
            t.line(other);
            assert_eq!(t.title(), "我起的", "{other}");
        }
        t.line(r#"{"type":"custom-title","customTitle":""}"#);
        assert_eq!(t.title(), "修复登录");
    }

    /// 只读最后 TAIL 这么多（开头那半行不算），同一种后写的算数；读不到是空的
    #[test]
    fn only_the_end_of_a_transcript() {
        let dir = std::env::temp_dir().join(format!("cca-topic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("s.jsonl").to_string_lossy().into_owned();
        let title = |s: &str| format!("{{\"type\":\"ai-title\",\"aiTitle\":\"{s}\"}}\n");
        let pad = format!("{{\"type\":\"user\",\"x\":\"{}\"}}\n", "长".repeat(TAIL as usize));
        for (text, want) in [
            (title("头一个") + &title("后来的"), "后来的"),
            (title("太早了") + &pad, ""),
            (title("太早了") + &pad + &title("最后的"), "最后的"),
        ] {
            std::fs::write(&p, text).unwrap();
            assert_eq!(claude(&p), want);
        }
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(claude(&p), "");
    }

    /// 会话记录照会话 id 找：只认 `projects/<项目>/<会话 id>.jsonl`（子代理的、别处的不算），有几份时是最后动过的那份
    #[test]
    fn the_newest_copy_of_a_session() {
        let dir = std::env::temp_dir().join(format!("cca-topic-files-{}", std::process::id()));
        let root = dir.to_string_lossy().into_owned();
        let at = |p: &str, secs: u64| {
            let p = dir.join(p);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "x").unwrap();
            let when = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs);
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(when).unwrap();
            p.to_string_lossy().into_owned()
        };
        let (old, new) = (at("-a/s1.jsonl", 100), at("-b/s1.jsonl", 200));
        let sub = at("-a/s1/subagents/agent-1.jsonl", 300);
        for order in [[&old, &new], [&new, &old]] {
            let files = dict! { sub.as_str() => 1, "/elsewhere/-a/s2.jsonl" => 1, order[0].as_str() => 1, order[1].as_str() => 1 };
            assert_eq!(claude_files(&root, &files), HashMap::from([("s1".to_string(), new.clone())]));
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
