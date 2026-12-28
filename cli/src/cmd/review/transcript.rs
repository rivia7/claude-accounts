//! 旁路直读会话落盘的记录：Claude Code 的 `.jsonl`（主会话 + `<会话>/subagents/**/*.jsonl`），Codex 的 rollout（`sessions/…/rollout-*.jsonl`），
//! agy 的 `brain/<对话>/.system_generated/logs/transcript_full.jsonl`（`Format`）：
//! - 不受插件层 `$.session.messages()` 的短截断限制，写文件、执行命令等副作用工具的参数保留到大上限；
//! - 把子代理（Task / Agent / workflow）收到的任务、调用的副作用工具和出错结果一并收入记录，堵死“派子代理暗改文件”的盲区；
//! - 按 `(dev, ino, offset)` 增量读完整的行，每次读到头；已经收过的行照 `Record` 的 `seen` 去重；
//! - 主对话和子代理的行按时间排在一起：这一轮太长、只留得下最后一部分时，留下的不会只是某一个子代理的；
//! - 模型看得到、可是不在用户那一行也不在工具当场结果里的也收：Claude 干到一半用户插的话、后台的命令和子代理做完了、脚本后来的输出
//!   （`arrived`、`ingest_attachment`、`agy_message`）。
//!
//! Codex、agy 的钩子说不清的两件事也照记录认：用户这一次说没说话（agy：`typed`）、钩子说的另一份记录是用户换过去的对话还是旁支（`moved_to`）。
//!
//! 一轮做到一半时也读（serve.rs 的 `tick`）：读到的时候顺便认出改了东西、测试跑完、提交、被打断（`take_news`，signs.rs）。

use super::diff::Touched;
use super::record::{cut_middle, flat, summary_row, Record, Row, NOTE_HEAD, SUMMARY_HEAD};
use super::signs::{self, Does, Pending};
use super::watch::Sign;
use crate::cmd::topic::Titles;
use crate::core::base::CCA_HOME;
use crate::py::obj::{Dict, V};
use crate::py::{fs, json, path};
use crate::re;
use std::collections::{HashMap, HashSet, VecDeque};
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

/// Claude Code 里用户打断了这一轮：记成用户说的一句，开头是这个（后面可能接着 `for tool use`；2.1.358 的真记录里数过）
const INTERRUPTED: &str = "[Request interrupted by user";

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
    what: Got,
}

enum Got {
    Row(Row),
    Sign(Sign),
}

/// 几个文件里一起读到的
struct Reading<'a> {
    out: Vec<Entry>,
    touched: Touched,
    pending: Pending,
    /// 会话的文件夹（写的是不是项目里的照它认）
    cwd: &'a str,
}

/// 一个文件里读到的几段：时间只往后走，排到一起以后这个文件自己的先后不变
struct Batch<'a, 'b> {
    at: String,
    to: &'a mut Reading<'b>,
}

impl<'a, 'b> Batch<'a, 'b> {
    fn new(to: &'a mut Reading<'b>) -> Batch<'a, 'b> {
        Batch { at: String::new(), to }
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
        self.to.touched.went(p);
    }

    /// 用了一个工具：写的哪个文件、跑的什么命令。返回它干的是什么（改了东西的、把计划交给用户看的，这里已经记下）
    /// 三种工具写文件、跑命令的那几个：Claude Code 的 Write、Edit、Bash，Codex 的 apply_patch（补丁里写着改哪些文件）、exec_command、
    /// shell，和把它们写在一段脚本里的 exec（0.171 起都是它），agy 的 write_file、edit_file（1.5 以前叫 write_to_file、
    /// replace_file_content）、run_command
    fn used(&mut self, u: &ToolUseItem) -> Does {
        let cwd = self.to.cwd;
        let polls = matches!(u.name.as_str(), "wait" | "write_stdin");
        let mut does = Does { plans: u.name == "ExitPlanMode", polls, ..Does::default() };
        for (k, v) in &u.inputs {
            does = does.and(match (u.name.as_str(), k.as_str()) {
                ("Write" | "Edit" | "MultiEdit" | "NotebookEdit", "file_path" | "notebook_path")
                | ("write_file" | "edit_file", "Path")
                | ("write_to_file" | "replace_file_content" | "multi_replace_file_content", "TargetFile") => {
                    self.went(v);
                    Does::write(signs::in_project(v, cwd))
                }
                ("exec_command" | "shell" | "local_shell" | "run_command", "workdir" | "working_directory" | "Cwd") => {
                    self.went(v);
                    continue;
                }
                ("apply_patch", "input" | "patch") => self.patched(v),
                ("exec", "input") => {
                    for dir in re!(r#"\bworkdir["']?\s*:\s*["'`]([^"'`\n]+)"#).findall(v) {
                        self.went(dir);
                    }
                    self.ran(v);
                    self.patched(v).and(signs::script(v, cwd))
                }
                ("Bash", "command")
                | ("exec_command", "cmd")
                | ("shell" | "local_shell" | "exec_command", "command")
                | ("run_command", "CommandLine") => {
                    self.ran(v);
                    signs::command(v, cwd)
                }
                _ => continue,
            });
        }
        for (is, sign) in [(does.writes, Sign::Wrote), (does.plans, Sign::Planned)] {
            if is {
                self.sign(sign);
            }
        }
        does
    }

    /// 一份补丁里写着改哪些文件（写在脚本里的，换行可能是 `\n` 两个字符）
    fn patched(&mut self, patch: &str) -> Does {
        let mut writes = false;
        for p in re!(r"\*\*\* (?:Add File|Update File|Delete File|Move to): ([^\n\\]+)").findall(patch) {
            self.went(p.trim());
            writes |= signs::in_project(p.trim(), self.to.cwd);
        }
        Does::write(writes)
    }

    fn ran(&mut self, command: &str) {
        self.to.touched.ran(command);
    }

    /// 编号是 id 的调用的结果到了：测试跑完了、提交了的记下
    fn done(&mut self, id: Option<&str>, said: &str) {
        if id.is_some_and(|id| self.to.pending.done(id, said)) {
            self.sign(Sign::Ran);
        }
    }

    fn sign(&mut self, sign: Sign) {
        self.to.out.push(Entry { at: self.at.clone(), what: Got::Sign(sign) });
    }

    fn push(&mut self, row: Row) {
        self.to.out.push(Entry { at: self.at.clone(), what: Got::Row(row) });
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

/// agy 调了还没看到结果的工具：结果那一步里没有名字
#[derive(Default)]
struct Calls {
    /// 照先后，结果一步一步写在后面：名字、是不是跑测试、提交的
    next: VecDeque<(String, bool)>,
    /// 放到后台跑的：任务的编号 → 同上
    tasks: HashMap<String, (String, bool)>,
}

#[derive(Default)]
pub struct Transcript {
    format: Format,
    /// 会话的文件夹
    cwd: String,
    main_path: String,
    main_cur: Option<Cursor>,
    sub_curs: HashMap<String, Cursor>,
    /// 子代理工具调用编号 → (工具名, 是否副作用工具)
    sub_tools: HashMap<String, (String, bool)>,
    /// 已经记过开场任务的子代理文件
    sub_prompted: HashSet<String>,
    /// 上次拿走以后，会话碰过的地方（主对话和子代理的都算）
    touched: Touched,
    /// 在跑的测试、提交；上次拿走以后认出来的（`take_news`）
    pending: Pending,
    news: Vec<Sign>,
    /// 会话的标题那几种行
    titles: Titles,
    /// 会话这一轮用的模型（记录里最后写的）：评审和它是同一家的时候说一句
    model: String,
    /// agy：调了还没看到结果的工具
    calls: Calls,
    /// agy：用户打的字看到哪了（和 `main_cur` 各读各的）、看到了还没用掉的几句、最后一句是什么时候打的（一句都没认出来过是 None）
    typed_cur: Option<Cursor>,
    typed_new: Vec<Typed>,
    typed_at: Option<String>,
}

impl Transcript {
    /// 读这种工具的记录；cwd 是会话的文件夹
    pub fn new(format: Format, cwd: &str) -> Transcript {
        Transcript { format, cwd: cwd.to_string(), ..Transcript::default() }
    }

    /// 从头来：还不知道读哪份记录
    pub fn fresh(&self) -> Transcript {
        Transcript::new(self.format, &self.cwd)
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
        Transcript { main_path: p.to_string(), main_cur, ..self.fresh() }
    }

    /// 会话碰过的地方，拿走（下次从头记）
    pub fn take_touched(&mut self) -> Touched {
        std::mem::take(&mut self.touched)
    }

    /// 上次拿走以后读到了什么（watch.rs），照先后；连着一样的只算一次
    pub fn take_news(&mut self) -> Vec<Sign> {
        std::mem::take(&mut self.news)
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
        let cwd = self.cwd.clone();
        let (touched, pending) = (std::mem::take(&mut self.touched), std::mem::take(&mut self.pending));
        let mut got = Reading { out: Vec::new(), touched, pending, cwd: &cwd };
        let mut main = Batch::new(&mut got);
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
            (self.touched, self.pending) = (got.touched, got.pending);
            return false;
        }
        self.main_cur = cur;
        let subs = if format == Format::Claude { self.sub_files() } else { Vec::new() };
        for (_, sub_path) in subs {
            let mut cur = self.sub_curs.get(&sub_path).copied();
            let fallback_tag = subagent_tag_from_path(&sub_path);
            let mut sub = Batch::new(&mut got);
            let read = read_new_lines(&sub_path, &mut cur, |off, line| {
                self.ingest_sub_line(&sub_path, &fallback_tag, line, off, record, &mut sub)
            });
            if let Some(c) = cur.filter(|_| read) {
                self.sub_curs.insert(sub_path, c);
            }
        }
        let Reading { mut out, touched, pending, .. } = got;
        (self.touched, self.pending) = (touched, pending);
        out.sort_by(|a, b| a.at.cmp(&b.at));
        for e in out {
            let sign = match e.what {
                Got::Row(r) => {
                    record.push(r);
                    Sign::Row
                }
                Got::Sign(s) => s,
            };
            if self.news.last() != Some(&sign) {
                self.news.push(sign);
            }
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
            out.push(Row::said(&format!("{label} 收到任务"), &cut_middle(&parsed.text, SUB_TASK_MAX)));
        }

        for u in &parsed.uses {
            let does = out.used(u);
            let side = is_side_effect_tool(&u.name);
            if !u.id.is_empty() {
                self.sub_tools.insert(u.id.clone(), (u.name.clone(), side));
                out.to.pending.called(&u.id, does);
            }
            out.push(if side {
                Row::used(&format!("{label} 用 {}", u.name), &u.inputs, SUB_INPUT_MAX, false)
            } else {
                let what = u.inputs.first().map(|(k, v)| format!(" {k}={}", flat(v, 180))).unwrap_or_default();
                Row::looked(&format!("{label} 查 {}", u.name), &what)
            });
        }

        for r in &parsed.results {
            let (name, side) = r.id.as_deref().and_then(|id| self.sub_tools.remove(id)).unwrap_or_else(|| ("工具".into(), true));
            if (r.is_error || side) && !in_a_script(&d, r) {
                let bad = if r.is_error { "（出错）" } else { "" };
                out.push(Row::got(&format!("{label} 的 {name} 结果{bad}"), &r.text, SUB_RESULT_MAX, r.is_error));
            }
            out.done(r.id.as_deref(), &r.text);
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
                if let Some(s) = item.as_str() {
                    return Some(s.to_string());
                }
                let d = item.as_dict()?;
                match d.str("type").as_deref() {
                    Some("text" | "input_text" | "output_text") => d.str("text").map(|s| s.to_string()),
                    Some("image" | "input_image") => Some("（一张图）".into()),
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
/// 三种工具只读的那几个照名字认：Claude Code 的（`Poll` 是等脚本跑完）、Codex 的（`view_image`、`update_plan`、查网页的，`wait` 是等脚本跑完）、
/// agy 的（`read_file`、`update_steps`、查网页的；1.5 以前的名字也认）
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
            | "Poll"
            | "view_image"
            | "update_plan"
            | "web_search"
            | "web_search_call"
            | "list_mcp_resources"
            | "read_mcp_resource"
            | "wait"
            | "read_file"
            | "update_steps"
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
    let Some(tp) = d.str("type") else { return };
    // 哪来的（`origin.kind`）：`human` 是用户说的，没写的照旧
    let from = d.dict("origin").and_then(|o| o.str("kind")).map(|k| k.to_string()).unwrap_or_default();
    if !matches!(&*tp, "user" | "assistant" | "attachment") || (skip_row(&d) && from != "peer") {
        return;
    }
    let uid = d.str("uuid").filter(|u| !u.is_empty()).map(|u| u.to_string()).unwrap_or_else(|| format!("main:{off}"));
    if !record.mark_seen(&uid) {
        return;
    }
    if &*tp == "attachment" {
        out.row(&d);
        return ingest_attachment(&d.dict("attachment").unwrap_or_default(), out);
    }
    let claude = &*tp == "assistant";
    let message = d.dict("message");
    if let Some(m) = message.as_ref().and_then(|m| m.str("model")).filter(|m| claude && !m.is_empty() && !m.starts_with('<')) {
        *model = m.to_string();
    }
    let parsed = parse_content(message.as_ref().unwrap_or(&d));
    out.row(&d);

    let me = Format::Claude.model();
    if d.truthy("isCompactSummary") || (!claude && parsed.text.starts_with(SUMMARY_HEAD)) {
        out.push(summary_row(&parsed.text));
    } else if matches!(&*from, "task-notification" | "peer") {
        arrived(&from, &parsed.text, out);
    } else if !parsed.text.is_empty() && !parsed.text.starts_with(NOTE_HEAD) {
        let body = cut_middle(&parsed.text, SAID_MAX);
        if !claude && parsed.results.is_empty() {
            out.sign(Sign::Began); // 做到一半时插的话不是这样记的（`ingest_attachment`）
        }
        out.push(match (claude, parsed.results.is_empty()) {
            (true, _) => Row::said(me, &body),
            (false, true) => Row::ask(&body),
            // 跟着工具的结果来的，不是用户说的一句
            (false, false) => Row::said("用户", &body),
        });
    }
    for u in &parsed.uses {
        used_tool(me, u, record, out);
    }
    for r in &parsed.results {
        let name = r.id.as_deref().and_then(|id| record.take_tool(id)).unwrap_or_else(|| "工具".into());
        if !in_a_script(&d, r) {
            tool_result(&name, &r.text, r.is_error, out);
        }
        out.done(r.id.as_deref(), &r.text);
    }
    if !claude && parsed.text.starts_with(INTERRUPTED) {
        out.sign(Sign::Stopped);
    }
}

/// Claude 干着活的时候来的（`attachment`，2.1.358 实测；不另写一行 user）：
/// - `queued_command`：用户插的一句话，后台的命令、子代理做完了，子代理交回来的、别的会话发来的（`origin.kind`）
/// - `poll_events`：脚本（`REPL`）后来的输出。它用 `Poll` 取的在那一次的结果里，这里是空的
fn ingest_attachment(a: &Dict, out: &mut Batch) {
    match a.str("type").as_deref() {
        Some("queued_command") => {
            let text = extract_result_content(a.get("prompt"));
            let from = a.dict("origin").and_then(|o| o.str("kind")).map(|k| k.to_string());
            let from = from.unwrap_or_else(|| a.str("commandMode").unwrap_or_default().to_string());
            match &*from {
                "human" | "prompt" if !a.truthy("isMeta") && !text.trim().is_empty() && !text.starts_with(NOTE_HEAD) => {
                    out.push(Row::added(&cut_middle(text.trim(), SAID_MAX)));
                }
                _ => arrived(&from, &text, out),
            }
        }
        Some("poll_events") => {
            let said = extract_result_content(a.get("envelopes"));
            if !said.trim().is_empty() {
                tool_result("Poll", &said, false, out);
            }
        }
        _ => {}
    }
}

/// 不是用户说的，也不是工具当场的结果；from 是哪来的（Claude Code 的 `origin.kind`）：`task-notification` 是后台的命令、子代理做完了，
/// `peer` 是子代理交回来的、别的会话发来的。别的几种不要
fn arrived(from: &str, text: &str, out: &mut Batch) {
    let text = text.trim();
    if text.is_empty() || text.starts_with(NOTE_HEAD) {
        return;
    }
    if from == "peer" {
        return out.push(Row::said("收到的消息，不是用户说的", &cut_middle(text, SAID_MAX)));
    }
    if from != "task-notification" {
        return;
    }
    let part = |tag: &str| {
        let (_, rest) = text.split_once(&format!("<{tag}>"))?;
        rest.rsplit_once(&format!("</{tag}>")).map(|(s, _)| s.trim()).filter(|s| !s.is_empty())
    };
    // 成没成写在 summary 里（`… completed (exit code 0)`、`… failed with exit code 1`）；别的几项是编号、输出文件在哪
    let said: Vec<&str> = ["summary", "event", "result"].iter().filter_map(|t| part(t)).collect();
    let said = if said.is_empty() { text.to_string() } else { said.join("\n") };
    out.push(Row::said("后台的通知", &cut_middle(&said, RESULT_MAX)));
    // 有 status 的是做完了、停掉了（没有的是盯着的命令又说了一行）
    if part("status").is_some() && out.to.pending.arrived() {
        out.sign(Sign::Ran);
    }
}

/// Claude Code 用脚本（`REPL`）干活时，脚本里跑的一步另写一行（`isVirtual`），成了的结果是空的：给了脚本，在脚本自己的结果里。
/// 不收，不然看着像命令什么都没说（2.1.358 实测）
fn in_a_script(row: &Dict, r: &ToolResItem) -> bool {
    !r.is_error && r.text.trim().is_empty() && row.truthy("isVirtual")
}

/// 用户这一句的开头写着 cca 的记号（review.rs 的 `MARK`、`ANEW_MARK`）：记录里不留它，是给 cca 的
fn unmark(said: &str) -> &str {
    super::unmarked(said)
}

/// 用了一个工具：记下名字（结果那一行照编号对上）、碰过的地方，写成一段。返回它干的是什么
fn used_tool(model: &str, u: &ToolUseItem, record: &mut Record, out: &mut Batch) -> Does {
    let does = out.used(u);
    let side = is_side_effect_tool(&u.name);
    let max_in = if side { INPUT_SIDE_EFFECT_MAX } else { INPUT_READ_MAX };
    record.remember_tool(&u.id, &u.name);
    if !u.id.is_empty() {
        out.to.pending.called(&u.id, does);
    }
    out.push(Row::used(&format!("{model} 用 {}", u.name), &u.inputs, max_in, !side));
    does
}

fn tool_result(name: &str, text: &str, bad: bool, out: &mut Batch) {
    let head = format!("{name} 的结果{}", if bad { "（出错）" } else { "" });
    out.push(Row::got(&head, text, RESULT_MAX, bad));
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

/// Codex 的工具结果：字符串，或者 `{content, success}`、内容块的列表（写成脚本的 `exec` 都是列表：头一块说脚本跑没跑完，后面是它打印的，
/// 命令的退出码在里面的 JSON 里。0.171–0.180 实测）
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
        other => {
            let text = extract_result_content(other);
            let bad =
                text.starts_with("Script failed") || (text.starts_with("Script ") && re!(r#""exit_code":\s*-?[1-9]"#).found(&text));
            (text, bad)
        }
    }
}

/// 一份记录从第 from 个字节起，有没有写着自己压缩过上下文：Claude Code 是 `compact_boundary` 那一行，agy 是 `CHECKPOINT` 那一步（2.1.358、1.6.4
/// 实测，都在压缩的当时写）。评审自己的对话照它认（agent.rs；Codex 的 app-server 另有一条通知）。读不了的当没有
pub fn compacted_since(format: Format, log: &str, from: u64) -> bool {
    let (word, key) = match format {
        Format::Claude => ("compact_boundary", "subtype"),
        Format::Codex => ("compacted", "type"),
        Format::Agy => ("CHECKPOINT", "type"),
    };
    let Ok(mut f) = File::open(log) else { return false };
    if f.seek(SeekFrom::Start(from)).is_err() {
        return false;
    }
    let lines = BufReader::with_capacity(1 << 20, f).split(b'\n').map_while(Result::ok);
    let is = |l: &str| l.contains(word) && json::loads(l).ok().and_then(|v| v.as_dict()?.str(key)).as_deref() == Some(word);
    lines.into_iter().any(|l| is(&String::from_utf8_lossy(&l)))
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
/// - `event_msg`：只看一轮开始了（`task_started`：插进正在做的一轮里的一句没有它）、被打断了（`turn_aborted`：这时不调 `Stop` 钩子），别的不要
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
    if &*ty == "event_msg" {
        out.row(&d);
        return match &*pty {
            "task_started" => out.sign(Sign::Began),
            "turn_aborted" => out.sign(Sign::Stopped),
            _ => {}
        };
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
            out.push(summary_row(&m));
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
                    out.push(Row::said(me, &cut_middle(said.trim(), SAID_MAX)));
                }
                "user" => {
                    let kinds = p.dict("internal_chat_message_metadata_passthrough").and_then(|m| m.list("content_item_kinds"));
                    let typed = match kinds {
                        Some(k) => k.items().iter().any(|k| k.as_str().is_some_and(|k| k.starts_with("user."))),
                        None => !said.trim_start().starts_with('<'),
                    };
                    let said = unmark(&said);
                    if typed && !said.is_empty() && !said.starts_with(NOTE_HEAD) {
                        out.push(Row::ask(&cut_middle(said, SAID_MAX)));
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
            let id = p.str("call_id");
            let name = id.as_ref().and_then(|id| record.take_tool(id)).unwrap_or_else(|| "工具".into());
            let (text, bad) = codex_output(p.get("output"));
            tool_result(&name, &text, bad, out);
            out.done(id.as_deref(), &text);
        }
        _ => {}
    }
}

/// agy 的 transcript_full.jsonl，一步一行（1.6.1 实测）：`USER_INPUT`（用户说的在 `<USER_REQUEST>` 里）、`PLANNER_RESPONSE`（`content` 是
/// Gemini 说的，`tool_calls` 是用的工具，`model`）、工具的结果（`GENERIC` 这样的一步，接着前面调的先后：结果里没有名字，`exit_code`）、
/// `CHECKPOINT`（压缩以后的摘要）、`SYSTEM_MESSAGE`（后来才到的：`agy_message`）；`ERROR_MESSAGE`（钩子给你看的）不要。
///
/// 跑得比 `WaitMsBeforeAsync` 久的命令放到后台去：那一步写成 `RUNNING` 就不再写了，做完了另来一条 `SYSTEM_MESSAGE`（1.5–1.6.4 的真记录里
/// 四分之一的命令是这样，26570 步没有一步写第二行）。别的 `RUNNING` 是还没写完，等写完的那一行。
///
/// 编号用对话、`step_index` 和写它的时间：`/rewind` 以后从退回去的那一步重新数，接在文件后面写，同一个 `step_index` 就是另外一步了
/// （1.6.2 实测）
fn ingest_agy_line(file: &str, line: &str, off: u64, record: &mut Record, out: &mut Batch, model: &mut String, calls: &mut Calls) {
    let Some(d) = json::loads(line).ok().and_then(|v| v.as_dict()) else { return };
    let content = d.str("content").map(|s| s.to_string()).unwrap_or_default();
    let task = re!(r"background task with task id: (\S+)").search(&content).map(|m| m.g(1).to_string());
    let later = task.filter(|_| d.str("status").as_deref() == Some("RUNNING"));
    if d.str("status").as_deref() == Some("RUNNING") && later.is_none() {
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
    if let Some(task) = later {
        let (name, checks) = calls.next.pop_front().unwrap_or_else(|| ("工具".into(), false));
        tool_result(&name, &format!("放到后台跑了（{}）", path::basename(&task)), false, out);
        calls.tasks.insert(task, (name, checks));
        return;
    }
    match d.str("type").as_deref() {
        Some("USER_INPUT") => {
            let said = unmark(agy_said(&content));
            if !said.is_empty() {
                out.push(Row::ask(&cut_middle(said, SAID_MAX)));
            }
        }
        Some("PLANNER_RESPONSE") => {
            if let Some(m) = d.str("model").filter(|m| !m.is_empty()) {
                *model = m.to_string();
            }
            if !content.trim().is_empty() {
                out.push(Row::said(me, &cut_middle(content.trim(), SAID_MAX)));
            }
            let list = d.list("tool_calls").map(|l| l.items()).unwrap_or_default();
            for c in list.iter().filter_map(|c| c.as_dict()) {
                let name = c.str("name").unwrap_or_default().to_string();
                let u = ToolUseItem { id: String::new(), name, inputs: args_of(c.get("args"), "args") };
                let does = used_tool(me, &u, record, out);
                calls.next.push_back((u.name, does.checks));
            }
        }
        Some("SYSTEM_MESSAGE") => agy_message(&content, calls, out),
        Some("ERROR_MESSAGE" | "USER_SETTINGS_CHANGE") => {}
        Some("CHECKPOINT") if !content.trim().is_empty() => out.push(summary_row(&content)),
        Some(_) if !calls.next.is_empty() => {
            let (name, checks) = calls.next.pop_front().unwrap_or_default();
            let code = d.get("exit_code").and_then(|c| c.as_int());
            let bad = code.is_some_and(|c| c != 0) || d.str("status").is_some_and(|s| s.contains("ERROR"));
            tool_result(&name, &content, bad, out);
            if checks {
                out.sign(Sign::Ran);
            }
        }
        _ => {}
    }
}

/// agy 后来才送到的一条（`SYSTEM_MESSAGE` 里的 `[Message] … sender=谁 … content=…`，1.5–1.6.4 实测）：后台的命令做完了、停掉了（带着输出）、
/// 别的 agent 发来的。钩子交的（评审的意见也是）、它自己定的闹钟、提醒它的、说还在跑的不要
fn agy_message(content: &str, calls: &mut Calls, out: &mut Batch) {
    let Some((head, said)) = content.split_once("\n[Message] ").and_then(|(_, m)| m.split_once(" content=")) else { return };
    let said = said.rsplit_once("</SYSTEM_MESSAGE>").map_or(said, |(s, _)| s).trim();
    let sender = head.split(' ').find_map(|w| w.strip_prefix("sender=")).unwrap_or_default();
    if let Some(m) = re!(r#"^Task id "([^"]+)" (finished|was cancell?ed) with result:\s*"#).search(said) {
        let (name, checks) = calls.tasks.remove(m.g(1)).unwrap_or_else(|| ("后台的命令".into(), false));
        // 最后一行是日志在哪
        let text = &said[m.end(0)..];
        let text = text.rsplit_once("\nLog: file://").map_or(text, |(t, _)| t);
        let bad = m.g(2) != "finished" || re!(r"(?m)^Command exited with code -?[1-9]").found(text);
        tool_result(&format!("{name}（{}）", path::basename(m.g(1))), text, bad, out);
        if checks {
            out.sign(Sign::Ran);
        }
    } else if !sender.contains("/task-") && sender != "system" {
        arrived("peer", said, out);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::py::obj::List;
    use crate::{dict, list};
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
        let p1 = rec.due(false).unwrap().turn(usize::MAX).0;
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
        let p2 = rec.due(false).unwrap().turn(usize::MAX).0;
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
        let p = rec.due(false).unwrap().turn(usize::MAX).0;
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
        assert!(rec.due(false).unwrap().turn(usize::MAX).0.starts_with("【用户】\n乙\n\n【压缩"), "一轮从用户那句话算起");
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
        let open = || Transcript { main_path: main.clone(), ..Transcript::new(Format::Agy, "/w") };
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
        assert_eq!(typed(&mut Transcript { main_path: main.clone(), ..Transcript::new(Format::Codex, "/w") }), None);
        assert_eq!(agy_said("  没有标签 "), "没有标签");
    }

    /// 很长的旧对话：头一次只看最后一段
    #[test]
    fn only_the_end_is_read_for_what_was_typed() {
        let tmp = Tmp::new("typedback");
        let main = path::join(&tmp.0, "t.jsonl");
        let pad = step(1, 2, "GENERIC", &"x".repeat(TYPED_BACK as usize));
        let mut tr = Transcript { main_path: main.clone(), ..Transcript::new(Format::Agy, "/w") };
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
        let follow = |p: &str| Transcript { main_path: p.to_string(), ..Transcript::new(Format::Agy, "/w") };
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
            ..Transcript::new(Format::Codex, "/w")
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
        let (mut tr, mut rec) = (Transcript::new(Format::Agy, "/w"), Record::default());
        assert!(tr.sync(Some(&main), &mut rec));
        assert_eq!(all(&rec), "【用户】\n头一句\n\n【Gemini】\n好\n\n");
        append(&main, &(step(0, 9, "USER_INPUT", "换个说法") + &step(1, 10, "PLANNER_RESPONSE", "重新做了")));
        assert!(tr.sync(None, &mut rec));
        assert!(all(&rec).ends_with("【用户】\n换个说法\n\n【Gemini】\n重新做了\n\n"), "{}", all(&rec));
    }

    fn json_line(d: Dict) -> String {
        json::dumps(&V::Dict(d), json::LINE) + "\n"
    }

    /// Claude 看得到、可是不在用户那一行也不在工具当场结果里的：它干到一半用户插的话（一轮还是从开始它的那句话算起）、后台的命令和子代理做完了、
    /// 子代理和别的会话发来的、脚本后来的输出。叫醒它的通知不是用户说的；脚本里跑的一步没有输出的不列，图说一声
    #[test]
    fn what_arrives_while_claude_works() {
        let tmp = Tmp::new("arrives");
        let main = path::join(&tmp.0, "s1.jsonl");
        let mut n = 0;
        let mut add = |d: Dict| {
            n += 1;
            d.set("uuid", format!("u{n}"));
            d.set("timestamp", format!("2026-01-01T00:00:{n:02}.000Z"));
            append(&main, &json_line(d));
        };
        let user = |content: V| dict! { "type" => "user", "message" => dict! { "role" => "user", "content" => content } };
        let from = |kind: &str, d: Dict| {
            d.set("origin", dict! { "kind" => kind });
            d
        };
        let attached = |a: Dict| dict! { "type" => "attachment", "attachment" => a };
        let queued = |kind: &str, mode: &str, prompt: V| {
            attached(from(kind, dict! { "type" => "queued_command", "commandMode" => mode, "prompt" => prompt }))
        };
        let result = |id: &str, content: V| {
            user(V::from(list![dict! { "type" => "tool_result", "tool_use_id" => id, "content" => content }]))
        };
        let done = |summary: &str, more: &str| {
            V::from(format!("<task-notification>\n<task-id>b1</task-id>\n<status>x</status>\n<summary>{summary}</summary>\n{more}\n</task-notification>"))
        };
        add(from("human", user(V::from("早先的"))));
        add(from("human", user(V::from("改登录"))));
        let uses = [("t1", "REPL"), ("t2", "Bash"), ("t3", "Read")]
            .map(|(id, name)| V::from(dict! { "type" => "tool_use", "id" => id, "name" => name, "input" => dict! {} }));
        let uses = List::from_vec(uses.into());
        add(dict! { "type" => "assistant", "message" => dict! { "role" => "assistant", "content" => uses } });
        add(result("t1", V::from("(dispatched #1)")));
        let inside = result("t2", V::from(""));
        inside.set("isVirtual", true);
        add(inside);
        add(result("t3", V::from(list![dict! { "type" => "image", "source" => dict! {} }])));
        add(attached(dict! { "type" => "poll_events", "envelopes" => list!["<event>编译过了</event>"] }));
        add(attached(dict! { "type" => "poll_events", "deliveredVia" => "poll_tool", "envelopes" => list![] }));
        add(queued(
            "human",
            "prompt",
            V::from(list![dict! { "type" => "text", "text" => "也改一下注册" }, dict! { "type" => "image" }]),
        ));
        add(queued("task-notification", "task-notification", done("Background command \"跑测试\" failed with exit code 1", "")));
        add(queued("peer", "prompt", V::from("子代理的报告")));
        add(attached(dict! { "type" => "skill_listing", "content" => "不要" }));
        add(from("task-notification", user(done("Agent \"查一下\" finished", "<result>查到了</result>"))));
        let peer = from("peer", user(V::from("别的会话说的")));
        peer.set("isMeta", true);
        add(peer);
        let (mut tr, mut rec) = (Transcript::default(), Record::default());
        assert!(tr.sync(Some(&main), &mut rec));
        let p = rec.due(false).unwrap();
        assert_eq!(p.back, "【用户】\n早先的\n\n");
        assert_eq!(p.asks.iter().map(|a| a.starts).collect::<Vec<_>>(), [true, false]);
        assert_eq!(
            p.turn(usize::MAX).0,
            "【用户】\n改登录\n\n【Claude 用 REPL】\n\n【Claude 用 Bash】\n\n【Claude 用 Read】\n\n\
             【REPL 的结果】\n(dispatched #1)\n\n【Read 的结果】\n（一张图）\n\n【Poll 的结果】\n<event>编译过了</event>\n\n\
             【用户】\n也改一下注册\n（一张图）\n\n\
             【后台的通知】\nBackground command \"跑测试\" failed with exit code 1\n\n【收到的消息，不是用户说的】\n子代理的报告\n\n\
             【后台的通知】\nAgent \"查一下\" finished\n查到了\n\n【收到的消息，不是用户说的】\n别的会话说的\n\n"
        );
    }

    /// Codex 写成脚本的（`exec`）：结果是几块文字，脚本没跑完、里面有命令没成的算出错，图说一声；脚本里的补丁、文件夹、命令都算去过的地方
    #[test]
    fn codex_scripts_and_what_they_print() {
        let tmp = Tmp::new("codex");
        let main = path::join(&tmp.0, "rollout-a.jsonl");
        let mut n = 0;
        let mut item = |p: Dict| {
            n += 1;
            append(&main, &json_line(dict! { "timestamp" => "t", "ordinal" => n, "type" => "response_item", "payload" => p }));
        };
        let text = |s: &str| V::from(dict! { "type" => "input_text", "text" => s });
        for (id, code, blocks) in [
            (
                "a",
                r#"await tools.exec_command({cmd: "git -C /w/one log", workdir: "/w/two"})"#,
                vec![text("Script completed\nOutput:\n"), text(r#"{"exit_code":0,"output":"\"exit_code\":1 是它打印的"}"#)],
            ),
            (
                "b",
                "await tools.apply_patch(\"*** Begin Patch\\n*** Update File: /w/three/a.rs\\n@@\")",
                vec![text("Script completed\n"), text(r#"[1,{"exit_code":101,"output":"1 failed"}]"#)],
            ),
            ("c", "boom()", vec![text("Script failed\n"), text("ReferenceError")]),
            ("d", "text(1)", vec![text("Script completed\n"), V::from(dict! { "type" => "input_image", "image_url" => "data:" })]),
        ] {
            item(dict! { "type" => "custom_tool_call", "call_id" => id, "name" => "exec", "input" => code });
            item(dict! { "type" => "custom_tool_call_output", "call_id" => id, "output" => List::from_vec(blocks) });
        }
        let (mut tr, mut rec) = (Transcript::new(Format::Codex, "/w"), Record::default());
        assert!(tr.sync(Some(&main), &mut rec));
        let said = all(&rec);
        for want in [
            "【exec 的结果】\nScript completed\nOutput:\n\n{\"exit_code\":0",
            "【exec 的结果（出错）】\nScript completed\n\n[1,{\"exit_code\":101,\"output\":\"1 failed\"}]\n\n",
            "【exec 的结果（出错）】\nScript failed\n\nReferenceError\n\n",
            "【exec 的结果】\nScript completed\n\n（一张图）\n\n",
        ] {
            assert!(said.contains(want), "{want}：{said}");
        }
        let t = tr.take_touched();
        assert_eq!(t.paths.iter().map(String::as_str).collect::<Vec<_>>(), ["/w/three/a.rs", "/w/two"]);
        assert!(t.commands.contains("git -C /w/one log"));
    }

    /// agy 放到后台跑的命令：当场那一步只说放过去了（名字用掉，后面的结果不会对错），输出是后来另到的一条，停掉的、没成的算出错。别的 agent
    /// 发来的收；钩子交的、它自己的闹钟、提醒它的不收。写过的文件算去过
    #[test]
    fn what_arrives_while_agy_works() {
        let tmp = Tmp::new("agylater");
        let main = path::join(&tmp.0, "t.jsonl");
        let mut n = 0;
        let mut add = |ty: &str, status: &str, more: Dict| {
            n += 1;
            let d =
                dict! { "step_index" => n, "type" => ty, "status" => status, "created_at" => format!("2026-01-01T00:00:{n:02}Z") };
            more.items().into_iter().for_each(|(k, v)| d.set(k, v));
            append(&main, &json_line(d));
        };
        let calls = |names: &[(&str, Dict)]| {
            let list = names.iter().map(|(name, args)| V::from(dict! { "name" => *name, "args" => args.clone() })).collect();
            dict! { "tool_calls" => List::from_vec(list) }
        };
        let said = |s: String| dict! { "content" => s };
        let later = |id: u32| {
            said(format!("Created At: x\nTool is running as a background task with task id: c0/task-{id}\nTask Description: x"))
        };
        let message = |sender: &str, text: &str| {
            said(format!(
                "The following is a <SYSTEM_MESSAGE> not actually sent by the user.\n\n<SYSTEM_MESSAGE>\n[Message] timestamp=x sender={sender} priority=HIGH content={text}\n</SYSTEM_MESSAGE>"
            ))
        };
        let run = || dict! { "CommandLine" => "cargo test" };
        add(
            "PLANNER_RESPONSE",
            "DONE",
            calls(&[("run_command", run()), ("run_command", run()), ("write_file", dict! { "Path" => "/w/two/a.rs" })]),
        );
        add("GENERIC", "RUNNING", later(1));
        add("GENERIC", "RUNNING", later(2));
        add("GENERIC", "DONE", said("写好了".into()));
        add("GENERIC", "RUNNING", said("还没写完的".into()));
        let out = "Duration: 9s\nCommand exited with code 101.\n\nCommand output:\n1 failed\r\nLog: file:///w/task-1.log";
        add("SYSTEM_MESSAGE", "DONE", message("c0/task-1", &format!("Task id \"c0/task-1\" finished with result:\n{out}")));
        add("SYSTEM_MESSAGE", "DONE", message("c0/task-2", "Task id \"c0/task-2\" was canceled with result:\nCommand output:\n"));
        add(
            "SYSTEM_MESSAGE",
            "DONE",
            message("c0/task-3", "Task id \"c0/task-3\" finished with result:\nCommand exited with code 0.\n好"),
        );
        add("SYSTEM_MESSAGE", "DONE", message("c1", "另一个 agent 查到的"));
        for (sender, text) in [("c0/task-9", "五分钟后看一眼"), ("system", "[Notice] 停下了"), ("c1", NOTE_HEAD)] {
            add("SYSTEM_MESSAGE", "DONE", message(sender, text));
        }
        add("SYSTEM_MESSAGE", "DONE", said("<SYSTEM_MESSAGE>\nReminder: work efficiently.\n</SYSTEM_MESSAGE>".into()));
        let (mut tr, mut rec) = (Transcript::new(Format::Agy, "/w"), Record::default());
        assert!(tr.sync(Some(&main), &mut rec));
        let (_, rest) = all(&rec).split_once("Path: /w/two/a.rs\n\n").map(|(a, b)| (a.to_string(), b.to_string())).unwrap();
        assert_eq!(
            rest,
            "【run_command 的结果】\n放到后台跑了（task-1）\n\n【run_command 的结果】\n放到后台跑了（task-2）\n\n【write_file 的结果】\n写好了\n\n\
             【run_command（task-1） 的结果（出错）】\nDuration: 9s\nCommand exited with code 101.\n\nCommand output:\n1 failed\n\n\
             【run_command（task-2） 的结果（出错）】\nCommand output:\n\n【后台的命令（task-3） 的结果】\nCommand exited with code 0.\n好\n\n\
             【收到的消息，不是用户说的】\n另一个 agent 查到的\n\n"
        );
        assert_eq!(tr.take_touched().paths.iter().map(String::as_str).collect::<Vec<_>>(), ["/w/two/a.rs"]);
    }

    /// 评审自己压缩过没有：三种各认各的那一行，只看从哪里起写的；话里提到的、文件没了的不算
    #[test]
    fn knows_when_it_was_compacted() {
        let tmp = Tmp::new("compacted");
        let p = path::join(&tmp.0, "t.jsonl");
        append(&p, &json_line(dict! { "type" => "user", "message" => "compact_boundary compacted CHECKPOINT" }));
        let all = [Format::Claude, Format::Codex, Format::Agy];
        assert!(all.iter().all(|f| !compacted_since(*f, &p, 0)));
        let mut at = std::fs::metadata(&p).unwrap().len();
        for (f, row) in [
            (Format::Claude, dict! { "type" => "system", "subtype" => "compact_boundary" }),
            (Format::Codex, dict! { "type" => "compacted", "payload" => dict! {} }),
            (Format::Agy, dict! { "type" => "CHECKPOINT", "content" => "x" }),
        ] {
            append(&p, &json_line(row));
            assert_eq!(all.map(|x| compacted_since(x, &p, at)), all.map(|x| x == f), "{f:?}");
            at = std::fs::metadata(&p).unwrap().len();
        }
        assert!(all.iter().all(|f| compacted_since(*f, &p, 0) && !compacted_since(*f, &p, at)));
        assert!(!compacted_since(Format::Agy, &path::join(&tmp.0, "gone.jsonl"), 0));
    }

    #[test]
    fn blocks_private_cca_paths() {
        let root = path::realpath(&CCA_HOME);
        assert!(!allowed_jsonl(&path::join_all(&[&root, "review", "a.jsonl"])));
        assert!(!allowed_jsonl(&path::join_all(&[&root, "teams", "t", "a.jsonl"])));
        assert!(!allowed_jsonl("relative/a.jsonl"));
    }
}
