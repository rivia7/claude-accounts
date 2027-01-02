//! 定时任务的会话（`--job 运行编号`：schedule/run.rs 起的，docs/dev/schedule.md「会话里」）。没有人看着，宿主替人看着：起来了没有、在做、
//! 做完了、出错了、停下来等人；记进这一次运行的记录（schedule/record.rs），做完时把最后那条回复、单独的分支里的改动收好，再推一条通知。
//!
//! 照什么认（[`Track`]，只照听到的算，不碰文件）：程序自己报的、它的钩子说的（ear.rs）；起来了没有另外还看 bash 要起工具时记进记录里的（session.rs 的
//! `session_open` → `record::up`）。
//!
//! 几个时限都照醒着的时间算（`Track::pass`）：macOS 的单调时钟睡着时也在走，电脑合上一夜不能当成会话跑了一夜。

use super::super::far::{clean, clean_text, short_name};
use super::super::hook;
use super::super::local::Note;
use super::super::reply::{self, Halt, Reply, Where};
use super::super::schedule::branch;
use super::super::schedule::record::{self, Run};
use super::super::vt::{osc_note_text, screen_tail, Class, Part, Seg};
use super::ear::{sign_of, Ear, Sign};
use super::halt::{self, Look, Pause, ON_ASK, ON_START};
use super::{env_secs, note_kind, Host};
use crate::core::tool::tools;
use crate::py::time::{monotonic, time};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, TryRecvError};
use std::time::Duration;

/// 从起会话到工具起来（检查出口、登录、泄露）最多等这么久（秒，下面的都是）
const START_MAX: f64 = 300.0;
/// 工具起来以后这么久还没开始做，屏幕也有一半的时间没动过了：停在问信任、问更新、装东西这些上面了，叫人来看。屏幕还在动的是在做，只是它不报
/// （0.172.0 以前的 Codex）
const STUCK: f64 = 120.0;
/// 停下来这么久，既没说做完也没在等人（Claude Code 起的后台服务一直开着时就是这样）：当它做完了
const QUIET: f64 = 1800.0;
/// 起来了、没有人来过，这么久了还在做：结束它。停下来又自己接着做的（后台的命令跑完了、它自己定了时）一起算，不然能一直这么做下去；
/// 有人来过的从他走了重新算。做完以后有人接着用了的不管
const WORK_MAX: f64 = 2.0 * 3600.0;
/// 在等人，这么久没人来：结束它
const ASK_MAX: f64 = 12.0 * 3600.0;
/// 做完了（没做成）、没人接着，再留这么久才关（有人接着用了的不自动关）
const AFTER: f64 = 600.0;
/// 做完以后最多等这么久，等工具把最后那条回复写进会话记录
const LOOK: f64 = 20.0;
/// Codex、agy 会话记录的编号是它们的通知带来的，比它们自己报的「做完了」晚一点：最多等这么久
const REF_WAIT: f64 = 5.0;
/// 会话结束时最多等收结果的这么久
const LAST_LOOK: f64 = 90.0;
/// 两次看钟隔得比这久的是电脑睡过去了：只算这么多
const STEP_MAX: f64 = 5.0;
/// 说「停在这一屏上」时给看的几行
const TAIL: usize = 6;

/// 各个时限（测试里用环境变量调短）
struct Limits {
    start: f64,
    stuck: f64,
    quiet: f64,
    work: f64,
    ask: f64,
    after: f64,
}

impl Limits {
    fn get() -> Limits {
        Limits {
            start: env_secs("CCA_JOB_START", START_MAX),
            stuck: env_secs("CCA_JOB_STUCK", STUCK),
            quiet: env_secs("CCA_JOB_QUIET", QUIET),
            work: env_secs("CCA_JOB_WORK", WORK_MAX),
            ask: env_secs("CCA_JOB_ASK", ASK_MAX),
            after: env_secs("CCA_JOB_AFTER", AFTER),
        }
    }
}

/// 到点了的事
#[derive(Clone, Copy, Debug, PartialEq)]
enum Due {
    Nothing,
    /// 一直没起来
    NotUp,
    /// 起来了、一直没开始做
    Stuck,
    /// 停了很久，没说做完
    Quiet,
    /// 做了太久
    Long,
    /// 等了太久没人来
    Unanswered,
    /// 做完了、没人接着
    Close,
}

/// 这次运行到哪一步了
struct Track {
    /// `record::STATES` 之一（没有 skipped）
    state: &'static str,
    /// 变一次加一：写记录时后来的为准
    seq: i64,
    /// 在等你的那一句、出错的说明
    why: String,
    /// 会话记录的编号（钩子带来的）
    reference: String,
    /// 程序报的、它的钩子说的
    ear: Ear,
    /// 开始做了；屏幕上一次动是什么时候（`clock`）
    began: bool,
    moved: f64,
    /// 做完以后有人接着用了（打了字）
    taken: bool,
    /// 醒着的时间走了多久；上一次看钟的时候（monotonic）
    clock: f64,
    last: f64,
    /// 现在这个状态、程序上一次停下来、最近一次有人在，各是什么时候（`clock`）
    since: f64,
    rest: f64,
    seen: f64,
    /// 起来以后、没有人在的时间一共多久（停下来等人的不算；有人来过就从头算）
    lone: f64,
}

impl Track {
    fn new(now: f64) -> Track {
        Track {
            state: "starting",
            seq: 0,
            why: String::new(),
            reference: String::new(),
            ear: Ear::default(),
            began: false,
            moved: 0.0,
            taken: false,
            clock: 0.0,
            last: now,
            since: 0.0,
            rest: 0.0,
            seen: 0.0,
            lone: 0.0,
        }
    }

    fn set(&mut self, state: &'static str, why: String) {
        if self.state != state {
            (self.state, self.seq, self.since, self.why) = (state, self.seq + 1, self.clock, why);
        } else if self.why.is_empty() && !why.is_empty() {
            (self.why, self.seq) = (why, self.seq + 1); // 先报停下来等你，那一句随后才到
        }
    }

    /// 工具起来了
    fn up(&mut self) {
        if self.state == "starting" {
            self.set("working", String::new());
        }
    }

    fn begin(&mut self) {
        if !self.began {
            (self.began, self.seq) = (true, self.seq + 1);
        }
    }

    /// 程序报的
    fn sign(&mut self, s: Sign) {
        self.up();
        let (new, now) = self.ear.sign(s);
        match s {
            Sign::Busy if new => self.begin(),
            Sign::Idle if new => self.rest = self.clock,
            _ => {}
        }
        if let Some((state, why)) = now {
            self.set(state, why);
        }
    }

    /// 钩子说的：done、ask、failed
    fn told(&mut self, kind: &'static str, why: String) {
        self.up();
        self.begin();
        if let Some((state, why)) = self.ear.told(kind, why) {
            self.set(state, why);
        }
    }

    /// 有人打了字：答一句的不算接着用
    fn typed(&mut self) {
        (self.seen, self.lone) = (self.clock, 0.0);
        self.taken |= matches!(self.state, "done" | "failed");
    }

    /// 过了一会儿（now：monotonic；attached：有人接着）：有没有到点的
    fn pass(&mut self, now: f64, attached: bool, l: &Limits) -> Due {
        let step = (now - self.last).clamp(0.0, STEP_MAX);
        self.clock += step;
        self.last = now;
        if attached {
            (self.seen, self.lone) = (self.clock, 0.0);
        } else if !matches!(self.state, "starting" | "ask") {
            self.lone += step;
        }
        let here = self.clock - self.since;
        let alone = self.clock - self.since.max(self.seen);
        match self.state {
            "starting" if here >= l.start => Due::NotUp,
            "working" if !self.began && here >= l.stuck && self.clock - self.moved >= l.stuck / 2.0 => Due::Stuck,
            "working" if self.ear.idle() && self.began && self.clock - self.rest >= l.quiet => Due::Quiet,
            "working" if !self.taken && self.lone >= l.work => Due::Long,
            "ask" if alone >= l.ask => Due::Unanswered,
            "done" | "failed" if !self.taken && alone >= l.after => Due::Close,
            _ => Due::Nothing,
        }
    }

    /// 还在干活
    fn works(&self) -> bool {
        matches!(self.state, "starting" | "working")
    }
}

/// 干活时不让这台 Mac 自己睡着（合上盖子照样睡）：开着 `caffeinate -i`，-w：宿主没了它自己退出
#[derive(Default)]
struct Awake {
    on: bool,
    child: Option<Child>,
}

impl Awake {
    fn set(&mut self, on: bool) {
        if !cfg!(target_os = "macos") || on == self.on {
            return;
        }
        self.on = on;
        if let Some(mut c) = self.child.take() {
            let _ = c.kill();
            let _ = c.wait();
        }
        if on {
            let mut c = Command::new("caffeinate");
            c.args(["-i", "-w", &std::process::id().to_string()]);
            self.child = c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok();
        }
    }
}

impl Drop for Awake {
    fn drop(&mut self) {
        self.set(false);
    }
}

/// 一轮停下以后收好的（`collect`）
struct Told {
    failed: bool,
    /// 没有要告诉你的：不弹
    quiet: bool,
    /// 通知的正文
    body: String,
}

/// 回复只有「没有发现」这一句（schedule/run.rs 的 `RULES` 叫它这么说）
fn nothing(said: &str) -> bool {
    said.trim_matches(|c: char| !c.is_alphanumeric()) == "没有发现"
}

pub(super) struct Job {
    run: String,
    /// 停着、没有通知说是怎么停的：照会话记录看（halt.rs）
    look: Look,
    /// 任务的名字、用的账号：通知的副标题「定时任务 整理代码 · work」
    name: String,
    account: String,
    track: Track,
    limits: Limits,
    /// 写进记录的是第几次变化
    saved: i64,
    /// 下一次看记录里起来了没有的时候
    look_at: f64,
    /// 正在收结果的那个线程
    reading: Option<Receiver<Told>>,
    /// 自己结束它的原因（原因码、一句话）
    ending: Option<(&'static str, String)>,
    awake: Awake,
}

impl Job {
    /// 记录里没有这一次的是 None（当普通的无头会话）
    pub(super) fn new(run: &str, now: f64) -> Option<Job> {
        let r = record::read(run)?;
        Some(Job {
            run: run.to_string(),
            look: Look::default(),
            name: r.name,
            account: short_name(&r.account).to_string(),
            track: Track::new(now),
            limits: Limits::get(),
            saved: 0,
            look_at: now,
            reading: None,
            ending: None,
            awake: Awake::default(),
        })
    }

    pub(super) fn typed(&mut self) {
        self.track.typed();
    }

    /// 有结果在收：常看一眼
    pub(super) fn waiting(&self) -> bool {
        self.reading.is_some()
    }
}

/// 一轮停下了
struct Stop {
    seq: i64,
    failed: bool,
    /// 出错的说明（通知里的）
    why: String,
    reference: String,
    /// 做完以后有人接着用了
    taken: bool,
}

/// Codex、agy 的编号没来：照工作目录、交进去的话的头一行找它的会话记录，找到了照那一份认出编号
fn marker(r: &Run) -> String {
    r.prompt.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().take(60).collect()
}

/// 去哪找它的会话记录。reference：它的通知带来的编号
fn place<'a>(r: &'a Run, reference: &'a str, marker: &'a str) -> Where<'a> {
    let session = if reference.is_empty() { r.session.as_str() } else { reference };
    Where { tool: &r.tool, key: &r.key, dir: &r.dir, session, reference, marker, since: r.at }
}

/// 它最后那条回复，和会话记录的编号（续接要它）。会话记录晚一点才写完的最多等 wait 秒
fn last_said(r: &Run, reference: &str, wait: f64) -> (Reply, String) {
    let marker = marker(r);
    let at = place(r, reference, &marker);
    let session = at.session;
    let known = !session.is_empty() || r.tool != "claude";
    let end = monotonic() + wait;
    let mut said = known.then(|| reply::read(&at)).flatten();
    while known && said.as_ref().is_none_or(|x| x.open) && monotonic() < end {
        std::thread::sleep(Duration::from_millis(500));
        said = reply::read(&at);
    }
    let session = if session.is_empty() { reply::session_of(&at).unwrap_or_default() } else { session.to_string() };
    (said.unwrap_or_default(), session)
}

/// 读最后那条回复，改动提交到单独的分支，写进记录。记录里已经是另一个会话的（这一个没起来，换了一个账号再起的）不碰：那一个的改动、结果归它的
/// 宿主。做完过一次、有人接着用的，记着的还是没人时做出来的那一份（做完了、它说的），只加上新的改动
fn collect(run: &str, sid: &str, s: &Stop) -> Told {
    let Some(r) = record::read(run).filter(|r| r.sid == sid) else {
        return Told { failed: s.failed, quiet: true, body: String::new() };
    };
    let (said, session) = last_said(&r, &s.reference, LOOK);
    let failed = s.failed || said.failed.is_some();
    let gist = hook::gist(&said.text);
    let saved = branch::save(&r, &gist, !failed, s.taken);
    let (code, text) = match (failed, said.limit) {
        (false, _) => ("", String::new()),
        (true, true) => ("quota", "做到一半额度用完了".to_string()),
        (true, false) => {
            let why = [hook::gist(said.failed.as_deref().unwrap_or("")), s.why.clone()].into_iter().find(|w| !w.is_empty());
            ("failed", why.unwrap_or_else(|| "这一轮出错了".into()))
        }
    };
    // 不用告诉你的：什么都没发现、也没有改动；你自己打断的（你就在跟前）。改动没收好的都要说
    let empty = !failed && nothing(&said.text) && saved.as_ref().is_none_or(|x| x.files == 0);
    let quiet = (empty || said.cut) && saved.as_ref().is_none_or(|x| x.why.is_empty());
    let mut body = if failed { text.clone() } else { gist };
    if body.is_empty() {
        body = "这一次做完了".into();
    }
    if let Some(x) = &saved {
        body.push_str(&match (x.files, x.why.is_empty()) {
            (0, true) => String::new(),
            (0, false) => "（改动没收好，看这一次的记录）".into(),
            (n, true) => format!("（改了 {n} 个文件）"),
            (n, false) => format!("（改了 {n} 个文件，没收好，看这一次的记录）"),
        });
    }
    record::change(run, |x| {
        // 收的时候又有人接着用了：做到哪一步了照后来的，没人时做出来的这一份照样记下
        let later = x.seq > s.seq;
        if x.sid != sid || later && (s.taken || failed) {
            return false;
        }
        let again = s.taken && x.ok;
        if !later {
            (x.seq, x.state) = (s.seq, if failed && !again { "failed" } else { "done" });
            (x.code, x.text) = if again { Default::default() } else { (code.into(), text) };
            x.who.clear();
        }
        x.ok |= !failed;
        // 做得太快（或者程序不报在不在干活）：还没来得及先记「起来了」「开始做了」
        let now = time();
        for t in [&mut x.up, &mut x.began] {
            if *t == 0.0 {
                *t = now;
            }
        }
        if !again || x.said.is_empty() {
            x.said = clean_text(said.text.trim(), record::SAID_MAX);
        }
        x.session = session;
        if let Some(b) = saved {
            x.gained(&b);
        }
        true
    });
    Told { failed, quiet, body }
}

impl Host {
    /// 会话的一段输出：程序报的状态、Codex 在等你的那一句
    pub(super) fn job_output(&mut self, seg: Seg, bytes: &[u8]) {
        let Some(j) = self.job.as_mut() else { return };
        j.track.moved = j.track.clock;
        if let Some(s) = sign_of(&self.meta.tool, seg, bytes) {
            j.track.sign(s);
            if s == Sign::Busy {
                self.hooks_ask = None; // 开始做了：已经过了启动时问钩子的那一步
            }
        } else if self.meta.tool == "codex" && seg.class == Class::Effect && seg.part == Part::Whole {
            let ask = osc_note_text(bytes).and_then(|t| hook::codex_osc_note(&t, &self.meta.cwd));
            if let Some((n, hook::Until::Blocked)) = ask {
                j.track.told("ask", n.body);
            }
        }
    }

    /// 会话里推来的一条带着这一轮怎么样了的通知（`NOTIFY_REQ`）：记下来，在等你的换个副标题推出去。true：归宿主管（回 `NOTIFIED`，
    /// 钩子不弹）。没带的（用户自己的脚本推的）照旧
    pub(super) fn job_note(&mut self, payload: &[u8], n: &Note) -> bool {
        let reports = self.meta.tool == "codex" && self.codex.reports();
        let Some(j) = self.job.as_mut() else { return false };
        let (Some(kind), reference) = note_kind(payload) else { return false };
        if !reference.is_empty() {
            j.track.reference = clean(&reference, 128);
        }
        if !reports {
            j.track.told(kind, n.body.clone());
            if kind == "ask" {
                self.tell(n);
            }
        }
        true
    }

    /// 通知的副标题写上是哪个定时任务
    pub(super) fn job_label(&self, n: &mut Note) {
        if let Some(j) = &self.job {
            n.subtitle = clean(&format!("定时任务 {} · {}", j.name, j.account), Note::TITLE_MAX);
        }
    }

    /// 屏幕上最后几行（停在什么上面了、cca 说了什么）
    fn last_lines(&self) -> String {
        clean_lines(&screen_tail(&self.replay(), TAIL))
    }

    /// 停着，没有通知说是怎么停的：你打断了它的当它停在那里；停在确认框上却没来说的（你的设置里关了钩子）当它在等你
    fn job_halt(&mut self, now: f64) {
        let Some(j) = self.job.as_mut() else { return };
        let (run, t) = (&j.run, &j.track);
        let p = Pause {
            tool: &self.meta.tool,
            ear: &t.ear,
            state: t.state,
            began: t.began,
            idle: t.clock - t.rest,
            still: t.clock - t.moved,
            quiet: j.limits.quiet,
            reference: &t.reference,
        };
        let find = || record::read(run).and_then(|r| reply::file_of(&place(&r, &t.reference, &marker(&r))));
        match j.look.halt(now, &p, find) {
            Some(Halt::Cut) => j.track.told("done", String::new()),
            Some(Halt::Asks) => self.job_stuck(ON_ASK),
            None => {}
        }
    }

    pub(super) fn job_tick(&mut self, now: f64) {
        let attached = self.viewers.iter().any(|v| v.size.is_some() && !v.dead);
        let running = self.ended.is_none() && self.kill_at.is_none();
        let Some(j) = self.job.as_mut() else { return };
        if j.track.state == "starting" && now >= j.look_at {
            j.look_at = now + 1.0;
            if record::read(&j.run).is_some_and(|r| r.up > 0.0 && r.sid == self.meta.sid) {
                j.track.up();
            }
        }
        let due = j.track.pass(now, attached, &j.limits);
        if running {
            self.job_halt(now);
            match due {
                Due::Nothing => {}
                Due::Stuck => self.job_stuck(ON_START),
                Due::Quiet => self.job_set("done"),
                Due::Close => self.end(),
                Due::NotUp => self.job_end("start", format!("一直没启动好，停在：\n{}", self.last_lines())),
                Due::Long => self.job_end("long", "做了两个小时还没完，停下了".into()),
                Due::Unanswered => self.job_end("unanswered", "在等你，一直没人来，会话先关了".into()),
            }
        }
        self.job_save(false);
        self.job_result(false);
        if let Some(j) = self.job.as_mut() {
            // 还在收结果的也先别睡：提交到一半睡着了，醒来 git 多半已经到时间了
            j.awake.set(j.reading.is_some() || running && j.track.works());
        }
    }

    fn job_set(&mut self, state: &'static str) {
        if let Some(j) = self.job.as_mut() {
            j.track.set(state, String::new());
        }
    }

    /// 停在没有钩子会来说的东西上面：记成在等你，自己推一条
    fn job_stuck(&mut self, what: &str) {
        let why = halt::said(what, &self.last_lines());
        let n = Note::new("定时任务在等你", "", hook::gist(&halt::in_line(&why)));
        if let Some(j) = self.job.as_mut() {
            j.track.set("ask", why);
        }
        self.tell(&n);
    }

    /// 自己结束它：原因留着写进记录
    fn job_end(&mut self, code: &'static str, text: String) {
        if let Some(j) = self.job.as_mut() {
            j.ending = Some((code, text));
        }
        self.end();
    }

    /// 变了就写进记录；做完了、没做成的另起一个线程收结果，收好了一起写。last：会话结束了，不再等编号
    fn job_save(&mut self, last: bool) {
        let sid = self.meta.sid.clone();
        let Some(j) = self.job.as_mut() else { return };
        let t = &j.track;
        if j.saved == t.seq {
            return;
        }
        if matches!(t.state, "done" | "failed") {
            // 上一轮的还没收完：一个一个来（都要往同一个分支上提交）
            let early = self.meta.tool != "claude" && t.reference.is_empty() && t.clock - t.since < REF_WAIT;
            if j.reading.is_some() || early && !last {
                return;
            }
            let (failed, why, reference) = (t.state == "failed", t.why.clone(), t.reference.clone());
            let stop = Stop { seq: t.seq, failed, why, reference, taken: t.taken };
            let ((tx, rx), run) = (channel(), j.run.clone());
            let go = move || {
                let _ = tx.send(collect(&run, &sid, &stop));
            };
            if std::thread::Builder::new().name("job-result".into()).spawn(go).is_ok() {
                (j.saved, j.reading) = (t.seq, Some(rx)); // 起不了线程的下一圈再来
            }
            return;
        }
        j.saved = t.seq;
        record::change(&j.run, |r| {
            if r.sid != sid || r.seq > t.seq {
                return false;
            }
            (r.seq, r.state, r.text) = (t.seq, t.state, t.why.clone());
            r.code.clear();
            r.who.clear();
            if r.up == 0.0 {
                r.up = time();
            }
            if t.began && r.began == 0.0 {
                r.began = time();
            }
            if !t.reference.is_empty() {
                r.session.clone_from(&t.reference);
            }
            true
        });
    }

    /// 收好的结果：推一条通知。last：会话结束了，等它收完；等不到（改动很多，git 卡住了）是 false
    fn job_result(&mut self, last: bool) -> bool {
        let Some(j) = self.job.as_mut() else { return true };
        let Some(rx) = j.reading.take() else { return true };
        let got = if last {
            rx.recv_timeout(Duration::from_secs_f64(LAST_LOOK)).map_err(|e| e == RecvTimeoutError::Timeout)
        } else {
            rx.try_recv().map_err(|e| e == TryRecvError::Empty)
        };
        let late = matches!(got, Err(true));
        let t = match got {
            Ok(t) if !t.quiet => t,
            Err(true) if last => {
                Told { failed: j.track.state == "failed", quiet: false, body: "会话结束了，改动还没收好".into() }
            }
            _ => {
                if late {
                    j.reading = Some(rx);
                }
                return true;
            }
        };
        let product = tools().iter().find(|x| x.name == self.meta.tool).map_or("", |x| x.product);
        let title = format!("{product} {}", if t.failed { "出错了" } else { "做完了" });
        self.tell(&Note::new(title, "", t.body));
        !late
    }

    /// 会话结束了：记录写完，分支里没改动的收掉。没起来的写清楚屏幕上最后说了什么、状态留在「在启动」：起它的进程（run.rs）照它换下一个
    /// 账号，或者说没开始；它已经不看着了的就是没做完，说一声。做完过一次、有人接着用到一半才结束的，还是做完了
    pub(super) fn job_over(&mut self, code: i32) {
        if self.job.is_none() {
            return;
        }
        let mut got = self.job_result(true); // 上一轮的
        if got {
            self.job_save(true);
            got = self.job_result(true);
        }
        let (sid, by_hand) = (self.meta.sid.clone(), self.kill_at.is_some());
        let Some(j) = self.job.as_mut() else { return };
        let (run, state, taken) = (j.run.clone(), j.track.state, j.track.taken);
        if !got {
            // 做得怎么样先记下；不写会话什么时候没的：下一次收拾时（branch.rs 的 sweep）照中途断了的接着收
            record::change(&run, |r| {
                let put = r.sid == sid && matches!(state, "done" | "failed") && r.seq <= j.track.seq && r.state != state;
                if put {
                    (r.state, r.ok) = (state, r.ok || state == "done");
                }
                put
            });
            self.job = None;
            return;
        }
        // 正要结束它时刚好做完了的：照做完的算
        let ending = j.ending.take().filter(|_| !matches!(state, "done" | "failed"));
        let own = ending.is_some();
        let early = !j.track.began && matches!(state, "starting" | "working") && (own || !by_hand);
        // 记录里已经是另一个会话的了（起它的进程等不及、换了一个账号再起的）：不碰
        let Some(r) = record::read(&run).filter(|r| r.sid == sid) else {
            self.job = None;
            return;
        };
        let watched = early && record::starting(&r.task);
        let (why, text) = match (ending, state) {
            (Some((c, t)), _) => (c.to_string(), t),
            (None, "done" | "failed") => (String::new(), String::new()),
            (None, "ask") => ("unanswered".into(), "在等你，会话先结束了".to_string()),
            (None, _) if early => {
                let (at, said) =
                    crate::cmd::kid::fail_event(&record::files_of(&run)).unwrap_or_else(|| (String::new(), self.last_lines()));
                // 账号风控拦下的留着它的原因码：话里会说到别的账号，手机上照码换一句说（phone.rs 的 `said`）
                let why = if at.starts_with("risk_") { at } else { "start".into() };
                (why, if said.is_empty() { format!("没启动起来（退出码 {code}）") } else { said })
            }
            (None, _) if by_hand => ("ended".into(), "还没做完，会话就被结束了".to_string()),
            (None, _) => ("exited".into(), format!("还没做完，它自己退出了（退出码 {code}）")),
        };
        // 做到一半就结束了的：改动也留到分支里
        let saved = (!why.is_empty() && !early).then(|| branch::save(&r, "", r.ok, taken)).flatten();
        let lost = !watched && !r.ok && (own || early || why == "exited");
        let note = lost.then(|| Note::new("定时任务没做完", "", hook::gist(&text.replace('\n', " "))));
        record::change(&run, |r| {
            if r.sid != sid {
                return false;
            }
            r.over = Some(time());
            if !why.is_empty() {
                r.who.clear();
            }
            if r.ok && !why.is_empty() {
                (r.state, r.code, r.text) = ("done", String::new(), String::new());
            } else if !why.is_empty() {
                (r.state, r.code, r.text) = (if watched { "starting" } else { "failed" }, why, text);
            }
            if let Some(b) = saved {
                r.gained(&b);
            }
            true
        });
        let _ = std::fs::remove_file(format!("{}.ev", record::files_of(&run)));
        if !watched {
            branch::close(&run);
        }
        if let Some(n) = note {
            self.tell(&n);
        }
        self.job = None;
    }
}

/// 屏幕上的几行：每行去掉控制字符和看不见的排版字符，框线这些没有字的行不要
fn clean_lines(s: &str) -> String {
    s.lines().map(|l| clean(l, 200)).filter(|l| l.chars().any(char::is_alphanumeric)).collect::<Vec<_>>().join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    const L: Limits = Limits { start: 300.0, stuck: 120.0, quiet: 1800.0, work: 7200.0, ask: 43200.0, after: 600.0 };

    /// 走 secs 秒（一秒一步），头一个到点的
    fn run(t: &mut Track, secs: usize, attached: bool) -> Due {
        for _ in 0..secs {
            let due = t.pass(t.last + 1.0, attached, &L);
            if due != Due::Nothing {
                return due;
            }
        }
        Due::Nothing
    }

    #[test]
    fn a_claude_run() {
        let mut t = Track::new(100.0);
        assert_eq!(run(&mut t, 299, false), Due::Nothing);
        t.sign(Sign::Idle); // 标题出来了：起来了
        assert_eq!((t.state, t.seq, t.began), ("working", 1, false));
        t.sign(Sign::Busy);
        assert_eq!((t.state, t.seq, t.began), ("working", 2, true));
        // Stop 钩子说做完了，标题还在转（别的 Stop 钩子没跑完）：停下来才算
        t.told("done", "改好了".into());
        t.sign(Sign::Busy);
        assert_eq!(t.state, "working");
        t.sign(Sign::Idle);
        assert_eq!((t.state, t.why.as_str(), t.seq), ("done", "改好了", 3));
        // 又接着干活（有人说了一句）、要确认、答了
        t.sign(Sign::Busy);
        assert_eq!((t.state, t.why.as_str()), ("working", ""));
        t.sign(Sign::Idle);
        t.told("ask", "运行：rm -rf build".into());
        assert_eq!((t.state, t.why.as_str()), ("ask", "运行：rm -rf build"));
        t.sign(Sign::Busy);
        assert_eq!(t.state, "working");
        // 终端不在前面：标题停在一个记号上不再换，还是在干活，多久都不算停了
        t.sign(Sign::Busy);
        t.told("done", "又改好了".into());
        assert_eq!((run(&mut t, 3600, false), t.state), (Due::Nothing, "working"));
        t.sign(Sign::Idle);
        assert_eq!((t.state, t.why.as_str()), ("done", "又改好了"));
        // 停着的记号换了不认识的样子：照钩子说的；在不在干活不知道，不算停了很久
        let mut t = Track::new(0.0);
        t.sign(Sign::Busy);
        t.sign(Sign::Other);
        assert_eq!((run(&mut t, 7199, false), t.state), (Due::Nothing, "working"));
        t.told("done", "好了".into());
        assert_eq!((t.state, t.why.as_str()), ("done", "好了"));
    }

    #[test]
    fn a_stop_that_goes_on() {
        // Stop 钩子让它接着做：头一次的「做完了」不算
        let mut t = Track::new(0.0);
        t.sign(Sign::Busy);
        t.told("done", "一".into());
        t.told("done", "二".into());
        t.sign(Sign::Idle);
        assert_eq!((t.state, t.why.as_str(), t.seq), ("done", "二", 3));
        // 没有记号的（终端标题关了）：当场算
        let mut t = Track::new(0.0);
        t.told("done", "好了".into());
        assert_eq!((t.state, t.began), ("done", true));
    }

    #[test]
    fn a_codex_run() {
        let mut t = Track::new(0.0);
        t.sign(Sign::Idle);
        t.sign(Sign::Busy);
        // 要确认的那一句和 blocked 在同一帧里，哪个在前都行
        t.told("ask", "运行：cargo test".into());
        assert_eq!(t.state, "working", "一边等你答一边还在干别的");
        t.sign(Sign::Asks);
        assert_eq!((t.state, t.why.as_str()), ("ask", "运行：cargo test"));
        t.sign(Sign::Busy);
        t.sign(Sign::Asks);
        let seq = t.seq;
        t.told("ask", "改文件：a.rs".into());
        assert_eq!((t.state, t.why.as_str(), t.seq), ("ask", "改文件：a.rs", seq + 1));
        t.sign(Sign::Busy);
        t.sign(Sign::Done);
        assert_eq!(t.state, "done");
        t.sign(Sign::Idle);
        assert_eq!(t.state, "done", "做完了接着报 idle：不变");
        // 有人按 Esc 不答了：这一轮停在这里
        t.sign(Sign::Busy);
        t.sign(Sign::Asks);
        t.sign(Sign::Idle);
        assert_eq!(t.state, "done");
    }

    #[test]
    fn what_is_due() {
        let mut t = Track::new(0.0);
        assert_eq!(run(&mut t, 400, false), Due::NotUp);
        // 起来了、一直没开始，屏幕也停住了
        let mut t = Track::new(0.0);
        t.up();
        assert_eq!(run(&mut t, 119, false), Due::Nothing);
        t.moved = t.clock;
        assert_eq!(run(&mut t, 59, false), Due::Nothing);
        assert_eq!(run(&mut t, 2, false), Due::Stuck);
        // 屏幕还在动的是在做，只是它不报（0.172.0 以前的 Codex）：照做了多久算
        let mut t = Track::new(0.0);
        t.up();
        let due =
            (0..8000).map(|_| (std::mem::replace(&mut t.moved, t.clock), run(&mut t, 1, false)).1).find(|d| *d != Due::Nothing);
        assert_eq!((due, t.clock), (Some(Due::Long), 7200.0));
        // 停下来很久，没说做完（后台开着东西）；一直在干活的不算
        let mut t = Track::new(0.0);
        t.sign(Sign::Busy);
        assert_eq!(run(&mut t, 5000, false), Due::Nothing);
        t.sign(Sign::Idle);
        assert_eq!(run(&mut t, 1799, false), Due::Nothing);
        assert_eq!(run(&mut t, 2, false), Due::Quiet);
        // 没人的时候做了太久；有人来过的从他走了算起，做完以后有人接着用的不管
        t.sign(Sign::Busy);
        assert_eq!(run(&mut t, 7201, true), Due::Nothing, "有人在看着");
        assert_eq!(run(&mut t, 7199, false), Due::Nothing);
        assert_eq!(run(&mut t, 2, false), Due::Long);
        t.taken = true;
        assert_eq!(run(&mut t, 20000, false), Due::Nothing);
        // 停下来又自己接着做的（定了时、等后台的命令）一起算：不然一直关不掉
        let mut t = Track::new(0.0);
        let rounds = (0..100).take_while(|_| {
            t.sign(Sign::Busy);
            let long = run(&mut t, 120, false) == Due::Long;
            t.told("done", "这一轮好了".into());
            t.sign(Sign::Idle);
            !long && run(&mut t, 180, false) == Due::Nothing
        });
        assert_eq!(rounds.count(), 24);
        // 停下来等人的那段不算
        let mut t = Track::new(0.0);
        t.sign(Sign::Busy);
        assert_eq!(run(&mut t, 3600, false), Due::Nothing);
        t.sign(Sign::Idle);
        t.told("ask", "要不要继续".into());
        assert_eq!(run(&mut t, 7200, false), Due::Nothing);
        t.sign(Sign::Busy);
        assert_eq!(run(&mut t, 3599, false), Due::Nothing);
        assert_eq!(run(&mut t, 2, false), Due::Long);
    }

    #[test]
    fn when_it_closes() {
        let mut t = Track::new(0.0);
        t.sign(Sign::Busy);
        t.typed();
        t.sign(Sign::Done);
        assert_eq!(run(&mut t, 500, false), Due::Nothing);
        assert_eq!(run(&mut t, 3000, true), Due::Nothing, "有人接着看：不关");
        assert_eq!(run(&mut t, 599, false), Due::Nothing);
        assert_eq!(run(&mut t, 2, false), Due::Close, "从它断开算起；干活时打的字（答一句）不算接着用");
        t.typed();
        assert_eq!(run(&mut t, 90000, false), Due::Nothing, "做完以后有人接着用了：不自动关");
        t.taken = false;
        t.set("ask", "x".into());
        assert_eq!(run(&mut t, 43199, false), Due::Nothing);
        assert_eq!(run(&mut t, 2, false), Due::Unanswered);
    }

    #[test]
    fn sleeping_does_not_count() {
        let mut t = Track::new(0.0);
        t.sign(Sign::Busy);
        // 合上盖子一夜：钟跳了八个小时，只算一步
        assert_eq!(t.pass(8.0 * 3600.0, false, &L), Due::Nothing);
        assert_eq!(t.clock, STEP_MAX);
        // 钟往回走：不倒扣
        t.pass(10.0, false, &L);
        assert_eq!(t.clock, STEP_MAX);
    }

    #[test]
    fn nothing_to_say() {
        assert!(["没有发现", "没有发现。", "**没有发现**\n", "「没有发现」"].into_iter().all(nothing));
        assert!(!["没有发现严重的问题", "没有发现\n\n查了 3 个提交", "", "改好了"].into_iter().any(nothing));
    }

    #[test]
    fn screens() {
        assert_eq!(clean_lines("╭────╮\n│ 没登录 │\n\n\u{202e}x"), "│ 没登录 │\nx");
    }
}
