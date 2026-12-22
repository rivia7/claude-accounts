//! 旁路直读会话落盘的记录：Claude Code 的 `.jsonl`（主会话 + `<会话>/subagents/**/*.jsonl`），Codex 的 rollout（`sessions/…/rollout-*.jsonl`），
//! agy 的 `brain/<对话>/.system_generated/logs/transcript_full.jsonl`（`Format`）：
//! - 不受插件层 `$.session.messages()` 的短截断限制，写文件、执行命令等副作用工具的参数保留到大上限；
//! - 把子代理（Task / Agent / workflow）收到的任务、调用的副作用工具和出错结果一并收入记录，堵死“派子代理暗改文件”的盲区；
//! - 按 `(dev, ino, offset)` 增量读完整的行，每次读到头；已经收过的行照 `Record` 的 `seen` 去重；
//! - 主对话和子代理的行按时间排在一起：这一轮太长、只留得下最后一部分时，留下的不会只是某一个子代理的。
//!
//! Codex、agy 的钩子说不清的两件事也照记录认：用户这一次说没说话（agy：`typed`）、钩子说的另一份记录是用户换过去的对话还是旁支（`moved_to`）。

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
/// agy：头一次看用户打了什么，只看最后这么多字节（要的是最后那一句）
const TYPED_BACK: u64 = 4 << 20;
/// Codex 的 rollout 头一行（`session_meta`，带着系统提示）最多读这么多
const META_MAX: u64 = 4 << 20;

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

impl Cursor {
    /// 还是这个文件，没有变短：接着往下读得了
    fn fits(&self, p: &str) -> bool {
        std::fs::metadata(p).is_ok_and(|m| m.dev() == self.dev && m.ino() == self.ino && self.offset <= m.len())
    }
}

/// agy 的会话里用户打的一句（`Transcript::typed`）
#[derive(Clone, Debug, PartialEq)]
pub struct Typed {
    /// 原话：开头的记号（`+评审`）还在
    pub text: String,
    /// 这一句以后 Gemini 已经说过话了：插进正在做的一轮里的，下一次调模型以前才看得到，那时已经答过一次
    pub answered: bool,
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

    /// 读到了这一行（Claude Code、Codex 的时间是 `timestamp`，agy 的是 `created_at`）
    fn row(&mut self, d: &Dict) {
        if let Some(t) = d.str("timestamp").or_else(|| d.str("created_at")).filter(|t| **t > *self.at) {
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
    /// 三种工具写文件、跑命令的那几个：Claude Code 的 Write、Edit、Bash，Codex 的 apply_patch（补丁里写着改哪些文件）、exec_command、
    /// shell，agy 的 write_to_file、replace_file_content、run_command
    fn used(&mut self, u: &ToolUseItem) {
        for (k, v) in &u.inputs {
            match (u.name.as_str(), k.as_str()) {
                ("Write" | "Edit" | "MultiEdit" | "NotebookEdit", "file_path" | "notebook_path") => self.went(v),
                ("write_to_file" | "replace_file_content" | "multi_replace_file_content", "TargetFile") => self.went(v),
                ("exec_command" | "shell" | "local_shell" | "run_command", "workdir" | "working_directory" | "Cwd") => self.went(v),
                ("apply_patch", "input" | "patch") => {
                    for l in v.lines() {
                        let heads = ["*** Add File: ", "*** Update File: ", "*** Delete File: ", "*** Move to: "];
                        if let Some(p) = heads.iter().find_map(|h| l.strip_prefix(h)) {
                            self.went(p.trim());
                        }
                    }
                }
                ("Bash", "command")
                | ("exec_command", "cmd")
                | ("shell" | "local_shell" | "exec_command", "command")
                | ("run_command", "CommandLine")
                    if self.touched.commands.len() + v.len() < TOUCHED_COMMANDS =>
                {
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

/// 哪种工具的会话记录
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Format {
    #[default]
    Claude,
    Codex,
    Agy,
}

impl Format {
    pub fn of(kind: crate::core::tool::Kind) -> Format {
        use crate::core::tool::Kind;
        match kind {
            Kind::Claude => Format::Claude,
            Kind::Codex => Format::Codex,
            Kind::Agy => Format::Agy,
        }
    }

    /// 记录里会话的模型叫什么（`【ChatGPT 用 exec_command】`）
    pub fn model(self) -> &'static str {
        match self {
            Format::Claude => "Claude",
            Format::Codex => "ChatGPT",
            Format::Agy => "Gemini",
        }
    }
}

#[derive(Default)]
pub struct Transcript {
    format: Format,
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
    /// 会话这一轮用的模型（记录里最后写的）：评审和它是同一家的时候说一句
    model: String,
    /// agy：调了还没看到结果的工具（结果那一步只写在后面，没有名字）
    calls: std::collections::VecDeque<String>,
    /// agy：用户打的字看到哪了（和 `main_cur` 各读各的：一轮还在做的时候只看这个，正文等它停下再收进 `Record`，不然正在做的一轮会拆开评）、
    /// 看到了还没用掉的几句、最后一句是什么时候打的（一句都没认出来过是 None）
    typed_cur: Option<Cursor>,
    typed_new: Vec<Typed>,
    typed_at: Option<String>,
}

impl Transcript {
    /// 读这种工具的记录
    pub fn new(format: Format) -> Transcript {
        Transcript { format, ..Transcript::default() }
    }

    pub fn format(&self) -> Format {
        self.format
    }

    /// 会话的 id：Claude Code 是记录的文件名，Codex 是 rollout 文件名最后的 thread id，agy 是对话的目录名；还不知道是空的
    pub fn session(&self) -> &str {
        let stem = path::basename(&self.main_path).strip_suffix(".jsonl").unwrap_or_default();
        match self.format {
            Format::Claude => stem,
            Format::Codex => stem.get(stem.len().saturating_sub(36)..).filter(|s| s.len() == 36).unwrap_or(stem),
            // brain/<对话>/.system_generated/logs/transcript_full.jsonl
            Format::Agy => {
                self.main_path.split_once("/.system_generated/").and_then(|(conv, _)| conv.rsplit('/').next()).unwrap_or_default()
            }
        }
    }

    /// 会话最近用的模型（记录里写的）；还不知道是空的
    pub fn model(&self) -> &str {
        &self.model
    }

    /// 记录在哪
    pub fn path(&self) -> &str {
        &self.main_path
    }

    /// 会话的标题：用户自己起的，或者 Claude Code 起的
    pub fn title(&self) -> &str {
        self.titles.title()
    }

    /// 换成读这个会话的：文件里已经有很多的，只从最后 `HISTORY` 读起
    fn open(&self, p: &str) -> Transcript {
        let main_cur = if allowed_jsonl(p) { history_start(p, HISTORY) } else { None };
        Transcript { format: self.format, main_path: p.to_string(), main_cur, ..Transcript::default() }
    }

    /// 会话碰过的地方，拿走（下次从头记）
    pub fn take_touched(&mut self) -> Touched {
        std::mem::take(&mut self.touched)
    }

    /// agy：用户新打的几句（上次 `typed_done` 以后写进记录的），照先后。钩子分不清用户说了一句和 agy 自己接着干（后台的命令、定时、子代理做完了：
    /// `invocationNum` 一样从 0 数，`lastUserInput` 还是用户上一句），记录分得清：用户说的先写成一步 `USER_INPUT` 才起钩子（1.6.2 实测）。
    /// 头一次看的（刚跟上这个对话、文件换了一份）只认最后那一句，Gemini 答过的不算：那是以前的。
    /// None：看不出来（不是 agy 的、文件读不了、一句用户打的都没认出来过），照钩子说的
    pub fn typed(&mut self) -> Option<&[Typed]> {
        if self.format != Format::Agy || !allowed_jsonl(&self.main_path) {
            return None;
        }
        let fresh = !self.typed_cur.is_some_and(|c| c.fits(&self.main_path));
        if fresh {
            self.typed_new.clear();
            self.typed_cur = history_start(&self.main_path, TYPED_BACK);
        }
        let (new, last) = (&mut self.typed_new, &mut self.typed_at);
        let mut each = |line: &str| {
            if let Some(at) = agy_typed(line, new) {
                *last = Some(at);
            }
        };
        if !read_new_lines(&self.main_path, &mut self.typed_cur, |_, line| each(line)) {
            return None;
        }
        if fresh {
            let last = self.typed_new.pop().filter(|t| !t.answered);
            self.typed_new = last.into_iter().collect();
        }
        self.typed_at.is_some().then_some(&*self.typed_new)
    }

    /// `typed` 说的几句照着办过了：下次只说以后新打的
    pub fn typed_done(&mut self) {
        self.typed_new.clear();
    }

    /// 跟着一个对话的时候，钩子说的是另一份记录 p：用户换到那个对话去了（true），还是旁支、别的对话自己在干活（false：接着跟现在这个）。
    /// - Codex：旁支的 rollout 自己写着（`codex_aside`）
    /// - agy：钩子里没有一项分得开（1.6.2 实测），看用户最后一句是在哪边说的：`/new` 以后，原来那个对话的后台命令做完了，它自己接着干，钩子
    ///   照来。`/btw` 的也是用户刚说的，不过它没有「在界面里打开过」的记号（`agy_opened`）
    pub fn moved_to(&mut self, p: &str) -> bool {
        match self.format {
            Format::Claude => true,
            Format::Codex => !codex_aside(p),
            Format::Agy => {
                let _ = self.typed(); // 现在这个对话里最后一句是什么时候说的，先看到最新的
                let mut there = self.open(p);
                let new = there.typed().map(|t| !t.is_empty());
                let said_there = match (new, &self.typed_at, &there.typed_at) {
                    // 现在这个认得出、那里认不出：没有用户说的话（子代理的）。两边都认不出（agy 换了写法）：照钩子说的换过去
                    (None, here, _) => here.is_none(),
                    (Some(_), Some(here), Some(there)) if !here.is_empty() && !there.is_empty() && here != there => there > here,
                    // 没写时间的：刚说了一句、还没答的才算
                    (Some(new), ..) => new,
                };
                said_there && (agy_opened(p) || !agy_opened(&self.main_path))
            }
        }
    }

    /// 会话刚启动。文件里已经有的是以前的（接着以前的会话）：当背景用，以前的子代理不看；往后新写的都读
    pub fn start(&mut self, transcript_path: Option<&str>) {
        let Some(p) = transcript_path.map(str::trim).filter(|p| !p.is_empty() && *p != self.main_path) else { return };
        *self = self.open(p);
        if self.main_cur.is_none() || self.format != Format::Claude {
            return; // 新的会话：文件还没有；Codex、agy 没有另写的子代理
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
                *self = self.open(p);
            }
        }
        if self.main_path.is_empty() || !allowed_jsonl(&self.main_path) {
            return false;
        }
        let mut rows = Vec::new();
        let mut touched = std::mem::take(&mut self.touched);
        let mut main = Batch::new(&mut rows, &mut touched);
        let (from, mut cur) = (self.main_path.clone(), self.main_cur);
        let format = self.format;
        let (titles, model, calls) = (&mut self.titles, &mut self.model, &mut self.calls);
        let read = read_new_lines(&from, &mut cur, |off, line| match format {
            Format::Claude => {
                titles.line(line);
                ingest_main_line(line, off, record, &mut main, model)
            }
            Format::Codex => ingest_codex_line(&from, line, off, record, &mut main, model),
            Format::Agy => ingest_agy_line(&from, line, off, record, &mut main, model, calls),
        });
        if !read {
            self.touched = touched;
            return false;
        }
        self.main_cur = cur;
        let subs = if format == Format::Claude { self.sub_files() } else { Vec::new() };
        for (_, sub_path) in subs {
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

/// 以前的会话从哪里读起：最后 back 个字节里的第一个整行
fn history_start(p: &str, back: u64) -> Option<Cursor> {
    let mut f = File::open(p).ok()?;
    let st = f.metadata().ok()?;
    let mut offset = st.len().saturating_sub(back);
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
/// 三种工具只读的那几个照名字认：Claude Code 的、Codex 的（`view_image`、`update_plan`、查网页的）、agy 的（看文件、列目录、找）
fn is_side_effect_tool(name: &str) -> bool {
    !matches!(
        name,
        "Read"
            | "Glob"
            | "Grep"
            | "LS"
            | "ToolSearch"
            | "TodoRead"
            | "TodoWrite"
            | "TaskList"
            | "TaskGet"
            | "view_image"
            | "update_plan"
            | "web_search"
            | "web_search_call"
            | "list_mcp_resources"
            | "read_mcp_resource"
            | "view_file"
            | "view_file_outline"
            | "view_code_item"
            | "list_dir"
            | "grep_search"
            | "find_by_name"
            | "codebase_search"
            | "search_web"
    )
}

fn ingest_main_line(line: &str, off: u64, record: &mut Record, out: &mut Batch, model: &mut String) {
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
    let message = d.dict("message");
    if let Some(m) = message.as_ref().and_then(|m| m.str("model")).filter(|m| claude && !m.is_empty() && !m.starts_with('<')) {
        *model = m.to_string();
    }
    let parsed = parse_content(message.as_ref().unwrap_or(&d));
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

/// 用户这一句的开头写着 cca 的记号（review.rs 的 `MARK`、`ANEW_MARK`）：记录里不留它，是给 cca 的
fn unmark(said: &str) -> &str {
    super::unmarked(said)
}

/// 用了一个工具：记下名字（结果那一行照编号对上）、碰过的地方，写成一段
fn used_tool(model: &str, u: &ToolUseItem, record: &mut Record, out: &mut Batch) {
    out.used(u);
    let max_in = if is_side_effect_tool(&u.name) { INPUT_SIDE_EFFECT_MAX } else { INPUT_READ_MAX };
    let mut text = format!("【{model} 用 {}】\n", u.name);
    for (k, v) in &u.inputs {
        text.push_str(&format!("{k}: {}\n", cut_middle(v, max_in)));
    }
    text.push('\n');
    record.remember_tool(&u.id, &u.name);
    out.push(text, false);
}

fn tool_result(name: &str, text: &str, bad: bool, out: &mut Batch) {
    let bad = if bad { "（出错）" } else { "" };
    let body = cut_middle(text.trim_end(), RESULT_MAX);
    out.push(format!("【{name} 的结果{bad}】\n{body}\n\n"), false);
}

/// 一个参数的值写成字：字符串原样，别的写成 JSON
fn arg_text(v: V) -> String {
    match v {
        V::Str(s) => s.to_string(),
        other => json::dumps(&other, json::Fmt::new().utf8().compact()),
    }
}

/// 参数（对象）的每一项；不是对象的整个算一项
fn args_of(v: Option<V>, name: &str) -> Vec<(String, String)> {
    match v {
        Some(V::Dict(d)) => d.items().into_iter().map(|(k, v)| (k.to_string(), arg_text(v))).collect(),
        Some(V::None) | None => Vec::new(),
        Some(other) => vec![(name.to_string(), arg_text(other))],
    }
}

/// Codex 的工具结果：字符串，或者 `{content, success}`、内容块的列表
fn codex_output(v: Option<V>) -> (String, bool) {
    match v {
        Some(V::Str(s)) => match json::loads(&s).ok().and_then(|v| v.as_dict()) {
            // 0.1xx 的 exec_command 把 {"output": …, "metadata": {"exit_code": …}} 写成一个字符串
            Some(d) if d.has("output") => {
                let code = d.dict("metadata").and_then(|m| m.get("exit_code")).and_then(|c| c.as_int());
                (d.str("output").map(|s| s.to_string()).unwrap_or_default(), code.is_some_and(|c| c != 0))
            }
            _ => (s.to_string(), false),
        },
        Some(V::Dict(d)) => {
            let bad = d.get("success").and_then(|v| v.as_bool()) == Some(false);
            (extract_result_content(d.get("content").or_else(|| d.get("output"))), bad)
        }
        other => (extract_result_content(other), false),
    }
}

/// Codex 的这份 rollout 是不是一个对话的旁支：头一行（`session_meta`）写着它是哪来的——`/review` 另起的评审线程 `source` 是
/// `{"subagent": "review"}`，`/side`、`/btw` 的 `thread_source` 是 `tui_side_chat`（0.179 实测）。`codex resume` 分叉出来的、`/new` 的都不是
fn codex_aside(p: &str) -> bool {
    let Ok(f) = File::open(p) else { return false };
    let mut head = Vec::new();
    let _ = BufReader::new(f.take(META_MAX)).read_until(b'\n', &mut head);
    let meta = json::loads(&String::from_utf8_lossy(&head)).ok().and_then(|v| v.as_dict()).and_then(|d| d.dict("payload"));
    meta.is_some_and(|m| {
        m.dict("source").is_some_and(|s| s.has("subagent")) || m.str("thread_source").as_deref() == Some("tui_side_chat")
    })
}

/// agy 的这份记录（`<agy 的目录>/brain/<对话>/.system_generated/…`）的对话在界面里打开过没有：打开过的（`/new`、`/fork`、`/resume` 的也是）在调模型
/// 以前就有 `<agy 的目录>/presence/<对话>.lock`，`/btw` 的旁支、子代理的没有（1.6.2 实测；agy 退出了也不删）
fn agy_opened(p: &str) -> bool {
    let conv = p.split_once("/.system_generated/").map_or("", |(c, _)| c);
    let home = path::dirname(&path::dirname(conv));
    !conv.is_empty() && path::lexists(&path::join_all(&[&home, "presence", &format!("{}.lock", path::basename(conv))]))
}

/// agy 的 `USER_INPUT` 一步里用户打的：`<USER_REQUEST>` 里的，没有这个标签的是整段
fn agy_said(content: &str) -> &str {
    let inner = content.split_once("<USER_REQUEST>").and_then(|(_, r)| r.split_once("</USER_REQUEST>")).map(|(s, _)| s);
    inner.unwrap_or(content).trim()
}

/// agy 的记录一行：用户打的一句记下来（返回什么时候打的，没写是空的；前一句没等到回话的是取消了又说的，不算了），Gemini 说了话就把前面的都
/// 记成答过了。别的行不解析（一步可以很长）
fn agy_typed(line: &str, typed: &mut Vec<Typed>) -> Option<String> {
    let waiting = typed.last().is_some_and(|t| !t.answered);
    if !line.contains("USER_INPUT") && !(waiting && line.contains("PLANNER_RESPONSE")) {
        return None;
    }
    let d = json::loads(line).ok().and_then(|v| v.as_dict())?;
    match d.str("type").as_deref() {
        Some("USER_INPUT") => {
            let content = d.str("content").map(|s| s.to_string()).unwrap_or_default();
            typed.retain(|t| t.answered);
            typed.push(Typed { text: agy_said(&content).to_string(), answered: false });
            return Some(d.str("created_at").map(|s| s.to_string()).unwrap_or_default());
        }
        Some("PLANNER_RESPONSE") => typed.iter_mut().for_each(|t| t.answered = true),
        _ => {}
    }
    None
}

/// Codex 的 rollout 一行（0.179 实测：`{"timestamp", "ordinal", "type", "payload"}`）：
/// - `response_item` 的 `message`：role 是 user 的是用户说的（`content_item_kinds` 里有 `user.` 开头的；旧版没有这一项，整段包在
///   `<environment_context>` 这样的标签里的不算），assistant 的是 ChatGPT 说的，developer 的（系统提示、钩子交的 additionalContext：评审的
///   意见也在这里）不要
/// - `function_call`（`arguments` 是 JSON）、`custom_tool_call`（`input` 原样）、`local_shell_call`、`web_search_call`：用了工具；
///   `function_call_output`、`custom_tool_call_output`：结果，照 `call_id` 对上名字
/// - `compacted`：压缩上下文以后的摘要；`turn_context`、`token_usage_record` 的 `model`：这一轮用的模型
///
/// 编号用文件和 `ordinal`（没有的用行在哪）：换了一份 rollout 的不会撞上
fn ingest_codex_line(file: &str, line: &str, off: u64, record: &mut Record, out: &mut Batch, model: &mut String) {
    let Some(d) = json::loads(line).ok().and_then(|v| v.as_dict()) else { return };
    let p = d.dict("payload").unwrap_or_default();
    let (ty, pty) = (d.str("type").unwrap_or_default(), p.str("type").unwrap_or_default());
    if matches!(&*ty, "turn_context" | "token_usage_record") {
        if let Some(m) = p.str("model").filter(|m| !m.is_empty()) {
            *model = m.to_string();
        }
        return;
    }
    if !matches!(&*ty, "response_item" | "compacted") {
        return;
    }
    let uid = match d.get("ordinal").and_then(|v| v.as_int()) {
        Some(n) => format!("codex:{file}#{n}"),
        None => format!("codex:{file}@{off}"),
    };
    if !record.mark_seen(&uid) {
        return;
    }
    out.row(&d);
    let me = Format::Codex.model();
    if &*ty == "compacted" {
        if let Some(m) = p.str("message").filter(|m| !m.trim().is_empty()) {
            out.push(summary_entry(&m), false);
        }
        return;
    }
    match &*pty {
        "message" => {
            let role = p.str("role").unwrap_or_default();
            let blocks = p.list("content").map(|l| l.items()).unwrap_or_default();
            let mut said: Vec<String> = Vec::new();
            for b in blocks.iter().filter_map(|b| b.as_dict()) {
                match b.str("type").as_deref() {
                    Some("input_text" | "output_text" | "text") => said.extend(b.str("text").map(|t| t.to_string())),
                    Some("input_image") => said.push("（贴了一张图）".into()),
                    _ => {}
                }
            }
            let said = said.join("\n");
            match &*role {
                "assistant" if !said.trim().is_empty() => {
                    out.push(format!("【{me}】\n{}\n\n", cut_middle(said.trim(), SAID_MAX)), false);
                }
                "user" => {
                    let kinds = p.dict("internal_chat_message_metadata_passthrough").and_then(|m| m.list("content_item_kinds"));
                    let typed = match kinds {
                        Some(k) => k.items().iter().any(|k| k.as_str().is_some_and(|k| k.starts_with("user."))),
                        None => !said.trim_start().starts_with('<'),
                    };
                    let said = unmark(&said);
                    if typed && !said.is_empty() && !said.starts_with(NOTE_HEAD) {
                        out.push(format!("【用户】\n{}\n\n", cut_middle(said, SAID_MAX)), true);
                    }
                }
                _ => {}
            }
        }
        "function_call" | "custom_tool_call" | "local_shell_call" | "web_search_call" => {
            let id = p.str("call_id").or_else(|| p.str("id")).unwrap_or_default().to_string();
            let (name, inputs) = match &*pty {
                "function_call" => {
                    let raw = p.str("arguments").unwrap_or_default();
                    let parsed = json::loads(&raw).ok();
                    let inputs = match parsed {
                        Some(V::Dict(_)) => args_of(parsed, "arguments"),
                        _ => vec![("arguments".to_string(), raw.to_string())],
                    };
                    (p.str("name").unwrap_or_default().to_string(), inputs)
                }
                "custom_tool_call" => (
                    p.str("name").unwrap_or_default().to_string(),
                    vec![("input".to_string(), p.str("input").unwrap_or_default().to_string())],
                ),
                "local_shell_call" => {
                    let a = p.dict("action").unwrap_or_default();
                    let cmd = a
                        .list("command")
                        .map(|l| l.items().iter().filter_map(|x| x.as_str().map(str::to_string)).collect::<Vec<_>>().join(" "))
                        .unwrap_or_default();
                    let mut inputs = vec![("command".to_string(), cmd)];
                    inputs.extend(a.str("working_directory").map(|w| ("working_directory".to_string(), w.to_string())));
                    ("local_shell".to_string(), inputs)
                }
                _ => ("web_search".to_string(), args_of(p.get("action"), "action")),
            };
            used_tool(me, &ToolUseItem { id, name, inputs }, record, out);
        }
        "function_call_output" | "custom_tool_call_output" => {
            let name = p.str("call_id").and_then(|id| record.take_tool(&id)).unwrap_or_else(|| "工具".into());
            let (text, bad) = codex_output(p.get("output"));
            tool_result(&name, &text, bad, out);
        }
        _ => {}
    }
}

/// agy 的 transcript_full.jsonl，一步一行（1.6.1 实测）：`USER_INPUT`（用户说的在 `<USER_REQUEST>` 里）、`PLANNER_RESPONSE`（`content` 是
/// Gemini 说的，`tool_calls` 是用的工具，`model`）、工具的结果（`GENERIC` 这样的一步，接着前面调的先后：结果里没有名字，`exit_code`）、
/// `CHECKPOINT`（压缩以后的摘要）；`SYSTEM_MESSAGE`（钩子交的：评审的意见也是）、`ERROR_MESSAGE`（钩子给你看的）不要。还在跑的一步
/// （`RUNNING`）不收，等它写完的那一行。编号用对话、`step_index` 和写它的时间：`/rewind` 以后从退回去的那一步重新数，接在文件后面写，同一个
/// `step_index` 就是另外一步了（1.6.2 实测）
fn ingest_agy_line(
    file: &str,
    line: &str,
    off: u64,
    record: &mut Record,
    out: &mut Batch,
    model: &mut String,
    calls: &mut std::collections::VecDeque<String>,
) {
    let Some(d) = json::loads(line).ok().and_then(|v| v.as_dict()) else { return };
    if d.str("status").as_deref() == Some("RUNNING") {
        return;
    }
    let uid = match d.get("step_index").and_then(|v| v.as_int()) {
        Some(n) => format!("agy:{file}#{n}@{}", d.str("created_at").unwrap_or_default()),
        None => format!("agy:{file}@{off}"),
    };
    if !record.mark_seen(&uid) {
        return;
    }
    out.row(&d);
    let me = Format::Agy.model();
    let content = d.str("content").map(|s| s.to_string()).unwrap_or_default();
    match d.str("type").as_deref() {
        Some("USER_INPUT") => {
            let said = unmark(agy_said(&content));
            if !said.is_empty() {
                out.push(format!("【用户】\n{}\n\n", cut_middle(said, SAID_MAX)), true);
            }
        }
        Some("PLANNER_RESPONSE") => {
            if let Some(m) = d.str("model").filter(|m| !m.is_empty()) {
                *model = m.to_string();
            }
            if !content.trim().is_empty() {
                out.push(format!("【{me}】\n{}\n\n", cut_middle(content.trim(), SAID_MAX)), false);
            }
            let list = d.list("tool_calls").map(|l| l.items()).unwrap_or_default();
            for c in list.iter().filter_map(|c| c.as_dict()) {
                let name = c.str("name").unwrap_or_default().to_string();
                calls.push_back(name.clone());
                used_tool(me, &ToolUseItem { id: String::new(), name, inputs: args_of(c.get("args"), "args") }, record, out);
            }
        }
        Some("SYSTEM_MESSAGE" | "ERROR_MESSAGE" | "USER_SETTINGS_CHANGE") => {}
        Some("CHECKPOINT") if !content.trim().is_empty() => out.push(summary_entry(&content), false),
        Some(_) if !calls.is_empty() => {
            let name = calls.pop_front().unwrap_or_default();
            let code = d.get("exit_code").and_then(|c| c.as_int());
            let bad = code.is_some_and(|c| c != 0) || d.str("status").is_some_and(|s| s.contains("ERROR"));
            tool_result(&name, &content, bad, out);
        }
        _ => {}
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

    /// agy 的记录一步（1.6.2 的样子）；at 是秒
    fn step(n: u32, at: u32, ty: &str, text: &str) -> String {
        let content = match ty {
            "USER_INPUT" => {
                format!("<USER_REQUEST>\\n{text}\\n</USER_REQUEST>\\n<ADDITIONAL_METADATA>\\n现在几点\\n</ADDITIONAL_METADATA>")
            }
            _ => text.to_string(),
        };
        format!(
            r#"{{"step_index":{n},"source":"x","type":"{ty}","status":"DONE","created_at":"2026-01-01T00:00:{at:02}Z","content":"{content}"}}"#
        ) + "\n"
    }

    fn typed(tr: &mut Transcript) -> Option<Vec<(String, bool)>> {
        tr.typed().map(|t| t.iter().map(|t| (t.text.clone(), t.answered)).collect())
    }

    /// agy 的会话里用户新打了什么照记录认：自己接着干的时候一句也没有；同样的话又说一遍也是新的；办过才算用掉；插进一轮里的知道那一轮已经答过话；
    /// 取消了又说的只算后一句；头一次看的只认最后那句没答过的。认不出来的（没有用户说的话、文件没了、不是 agy 的）说不知道
    #[test]
    fn what_the_user_typed_in_agy() {
        let tmp = Tmp::new("typed");
        let main = path::join(&tmp.0, "t.jsonl");
        let open = || Transcript { main_path: main.clone(), ..Transcript::new(Format::Agy) };
        let one = |text: &str, answered: bool| Some(vec![(text.to_string(), answered)]);
        let mut tr = open();
        assert_eq!(typed(&mut tr), None, "还没有这个文件");
        append(&main, &(step(0, 1, "SYSTEM_MESSAGE", "派来的活，里面写着 USER_INPUT") + &step(1, 2, "PLANNER_RESPONSE", "好")));
        assert_eq!(typed(&mut tr), None, "没有一句是用户说的");
        append(
            &main,
            &(step(2, 3, "USER_INPUT", "头一句") + &step(3, 4, "PLANNER_RESPONSE", "好") + &step(4, 5, "USER_INPUT", "+评审 改")),
        );
        assert_eq!(typed(&mut open()), one("+评审 改", false), "刚跟上的：以前答过的不算");
        // 一直跟着的：插话那时已经答过话
        assert_eq!(typed(&mut tr), Some(vec![("头一句".into(), true), ("+评审 改".into(), false)]));
        assert_eq!(typed(&mut tr).unwrap().len(), 2, "没说办过：下次还在");
        tr.typed_done();
        assert_eq!(typed(&mut tr), Some(vec![]));
        // 做完了，后台的命令叫醒它：没有新打的
        append(&main, &(step(5, 6, "PLANNER_RESPONSE", "改好了") + &step(6, 7, "SYSTEM_MESSAGE", "后台的命令做完了")));
        assert_eq!(typed(&mut tr), Some(vec![]));
        assert_eq!(typed(&mut open()), Some(vec![]), "最后一句答过了：刚跟上的也不算新的");
        // 同样的话又说一遍；写了一半的行等它写完
        let again = step(7, 8, "USER_INPUT", "+评审 改");
        append(&main, &again[..40]);
        assert_eq!(typed(&mut tr), Some(vec![]));
        append(&main, &again[40..]);
        assert_eq!(typed(&mut tr), one("+评审 改", false));
        // 没等到回话就取消、又说了一句：只算后一句
        append(&main, &step(8, 20, "USER_INPUT", "先别改"));
        assert_eq!(typed(&mut tr), one("先别改", false));
        tr.typed_done();
        // 退回去（/rewind）接着说：步号从头数，还是接在后面写
        append(&main, &(step(9, 21, "PLANNER_RESPONSE", "好") + &step(2, 30, "USER_INPUT", "头一句")));
        assert_eq!(typed(&mut tr), one("头一句", false));
        // 文件换了一份：当成刚跟上的
        std::fs::rename(&main, path::join(&tmp.0, "old.jsonl")).unwrap();
        append(
            &main,
            &(step(0, 31, "USER_INPUT", "甲")
                + &step(1, 32, "PLANNER_RESPONSE", "好")
                + &step(2, 33, "USER_INPUT", "/Users 没有标签的也认")),
        );
        assert_eq!(typed(&mut tr), one("/Users 没有标签的也认", false));
        // 别的工具的
        assert_eq!(typed(&mut Transcript { main_path: main.clone(), ..Transcript::new(Format::Codex) }), None);
        assert_eq!(agy_said("  没有标签 "), "没有标签");
    }

    /// 很长的旧对话：头一次只看最后一段
    #[test]
    fn only_the_end_is_read_for_what_was_typed() {
        let tmp = Tmp::new("typedback");
        let main = path::join(&tmp.0, "t.jsonl");
        let pad = step(1, 2, "GENERIC", &"x".repeat(TYPED_BACK as usize));
        let mut tr = Transcript { main_path: main.clone(), ..Transcript::new(Format::Agy) };
        append(&main, &(step(0, 1, "USER_INPUT", "很早以前") + &pad));
        assert_eq!(typed(&mut tr), None, "最后一段里没有用户说的话");
        append(&main, &(step(2, 3, "USER_INPUT", "这一句")));
        assert_eq!(typed(&mut tr), Some(vec![("这一句".into(), false)]));
    }

    /// 钩子说的是另一份记录：用户最后一句是在那里说的、那个对话在界面里打开过的才算换了对话。旧对话自己接着干、/btw、子代理的都不算；换过去的那一次
    /// 钩子没送到，后面的照样认得出。没有「打开过」的记号、认不出用户的话（agy 换了写法）时照钩子说的
    #[test]
    fn which_agy_conversation_the_user_moved_to() {
        let tmp = Tmp::new("moved");
        let file =
            |conv: &str| path::join_all(&[&tmp.0, "agy", "brain", conv, ".system_generated", "logs", "transcript_full.jsonl"]);
        let opened = |conv: &str| append(&path::join_all(&[&tmp.0, "agy", "presence", &format!("{conv}.lock")]), "");
        let follow = |p: &str| Transcript { main_path: p.to_string(), ..Transcript::new(Format::Agy) };
        let (a, b, side, sub) = (file("a"), file("b"), file("side"), file("sub"));
        append(&a, &(step(0, 1, "USER_INPUT", "头一句") + &step(1, 2, "PLANNER_RESPONSE", "好")));
        append(&b, &step(0, 10, "USER_INPUT", "新的对话"));
        append(&side, &step(0, 20, "USER_INPUT", "顺便问一句"));
        append(&sub, &(step(0, 21, "SYSTEM_MESSAGE", "派来的活") + &step(1, 22, "PLANNER_RESPONSE", "好")));
        // 一个「打开过」的记号都没有：照用户最后在哪里说的话
        let mut tr = follow(&a);
        assert!(tr.moved_to(&b) && tr.moved_to(&side) && !tr.moved_to(&sub) && !tr.moved_to(&file("gone")));
        opened("a");
        opened("b");
        assert!(tr.moved_to(&b) && !tr.moved_to(&side), "/new 的换过去，/btw 的不换");
        // 在那里说的那一句的钩子没送到：答过了也认得出
        append(&b, &step(1, 11, "PLANNER_RESPONSE", "好"));
        assert!(tr.moved_to(&b));
        // 原来那个的后台命令做完了，它自己接着干（离开以前还有一句没等到回话就取消了的）：不换回去。/resume 回来说了一句才换
        let mut tr = follow(&b);
        append(&a, &(step(2, 3, "USER_INPUT", "取消了的") + &step(3, 30, "SYSTEM_MESSAGE", "后台的命令做完了")));
        assert!(!tr.moved_to(&a));
        append(&a, &step(4, 40, "USER_INPUT", "回来了"));
        assert!(tr.moved_to(&a));
        // 现在这个里又说了一句（钩子也没送到）：在这里
        append(&b, &step(2, 50, "USER_INPUT", "还在这里"));
        assert!(!tr.moved_to(&a) && follow(&a).moved_to(&b));
        // 没写时间的：刚说了一句、还没答的才算
        let untimed = |conv: &str, last: &str| {
            let text = step(0, 0, "USER_INPUT", "改") + &if last.is_empty() { String::new() } else { step(1, 0, last, "好") };
            append(&file(conv), &text.replace(r#""created_at":"2026-01-01T00:00:00Z","#, ""));
            opened(conv);
            file(conv)
        };
        assert!(tr.moved_to(&untimed("c", "")) && !tr.moved_to(&untimed("d", "PLANNER_RESPONSE")));
        // 两边都认不出用户说的话：照钩子说的
        append(&file("x"), &step(0, 1, "SAID", "改"));
        assert!(follow(&file("x")).moved_to(&sub) && !follow(&a).moved_to(&file("x")));
        // Claude Code 的会话照它的 mod 说的
        assert!(Transcript::default().moved_to(&a));
    }

    /// Codex 的旁支（/review 另起的线程、/side 和 /btw）照 rollout 的头一行认；别的都是换了对话
    #[test]
    fn which_codex_thread_the_user_moved_to() {
        let tmp = Tmp::new("aside");
        let rollout = |name: &str, meta: &str| {
            let p = path::join(&tmp.0, name);
            append(
                &p,
                &format!("{{\"timestamp\":\"t\",\"ordinal\":0,\"type\":\"session_meta\",\"payload\":{{\"id\":\"x\",{meta}}}}}\n"),
            );
            append(&p, "{\"timestamp\":\"t\",\"ordinal\":1,\"type\":\"response_item\",\"payload\":{\"thread_source\":\"tui_side_chat\"}}\n");
            p
        };
        let mut tr = Transcript {
            main_path: rollout("a.jsonl", r#""source":"cli","thread_source":"user""#),
            ..Transcript::new(Format::Codex)
        };
        assert!(tr.moved_to(&rollout("new.jsonl", r#""source":"cli","thread_source":"user""#)));
        assert!(tr.moved_to(&rollout("fork.jsonl", r#""source":"cli","thread_source":"user","forked_from_id":"a""#)));
        assert!(!tr.moved_to(&rollout("review.jsonl", r#""source":{"subagent":"review"},"thread_source":"subagent""#)));
        assert!(!tr.moved_to(&rollout("side.jsonl", r#""source":"cli","thread_source":"tui_side_chat","forked_from_id":"a""#)));
        // 读不了、旧版没写的：照钩子说的
        assert!(tr.moved_to(&path::join(&tmp.0, "gone.jsonl")) && tr.moved_to(&rollout("old.jsonl", r#""source":"cli""#)));
    }

    /// agy 退回去（/rewind）以后步号从头数：那是另外几步，照样进记录；同一步写了两次的只收一次
    #[test]
    fn steps_after_a_rewind_are_new_ones() {
        let tmp = Tmp::new("rewind");
        let main = path::join(&tmp.0, "t.jsonl");
        let first = step(0, 1, "USER_INPUT", "头一句") + &step(1, 2, "PLANNER_RESPONSE", "好");
        append(&main, &(first.clone() + &first));
        let (mut tr, mut rec) = (Transcript::new(Format::Agy), Record::default());
        assert!(tr.sync(Some(&main), &mut rec));
        assert_eq!(all(&rec), "【用户】\n头一句\n\n【Gemini】\n好\n\n");
        append(&main, &(step(0, 9, "USER_INPUT", "换个说法") + &step(1, 10, "PLANNER_RESPONSE", "重新做了")));
        assert!(tr.sync(None, &mut rec));
        assert!(all(&rec).ends_with("【用户】\n换个说法\n\n【Gemini】\n重新做了\n\n"), "{}", all(&rec));
    }

    #[test]
    fn blocks_private_cca_paths() {
        let root = path::realpath(&CCA_HOME);
        assert!(!allowed_jsonl(&path::join_all(&[&root, "review", "a.jsonl"])));
        assert!(!allowed_jsonl(&path::join_all(&[&root, "teams", "t", "a.jsonl"])));
        assert!(!allowed_jsonl("relative/a.jsonl"));
    }
}
