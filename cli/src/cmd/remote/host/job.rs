//! 定时任务的会话（`--job 运行编号`：schedule/run.rs 起的，docs/dev/schedule.md「会话里」）。没有人看着，宿主替人看着：起来了没有、在做、
//! 做完了、出错了、停下来等人；记进这一次运行的记录（schedule/record.rs），做完时把最后那条回复、单独的分支里的改动收好，再推一条通知。
//!
//! 照什么认（[`Track`]，只照听到的算，不碰文件）：程序自己报的、它的钩子说的（ear.rs）；起来了没有另外还看 bash 要起工具时记进记录里的（session.rs 的
//! `session_open` → `record::up`）。
//!
//! 模板带着协作的，这个会话是领队：它自己停下了不算完，队员可能还在干活，也可能停下来等人确认。领队停着时隔一会儿问一圈队员（[`Job::ask_crew`]），
//! 合起来才是这一次到哪一步了（[`Track::weigh`]）。队员自己不推通知：停下来的多半领队就处理了，没人管的才由这里叫你（[`Host::crew_asks`]）。领队的会话
//! 要结束了，队员也一起收场，等它们走了才收改动（[`Job::part`]）：还在写的话，收的时候说的就不对了。
//!
//! 几个时限都照醒着的时间算（`Track::pass`）：macOS 的单调时钟睡着时也在走，电脑合上一夜不能当成会话跑了一夜。

use super::super::far::{clean, clean_text, short_name};
use super::super::hook;
use super::super::local::Note;
use super::super::manage::notify_host;
use super::super::popup;
use super::super::schedule::branch::{self, Saved};
use super::super::schedule::record::{self, Run};
use super::super::vt::{osc_note_text, screen_tail, Class, Part, Seg};
use super::ear::{sign_of, Ear, Sign};
use super::halt::{self, Look, Pause, ON_ASK, ON_START};
use super::{env_secs, note_kind, Host, LEAD_CHECK};
use crate::cmd::swarm::reply::{self, Halt, Reply, Where};
use crate::cmd::swarm::{self, Crew, Waiting};
use crate::core::tool::tools;
use crate::py::time::{monotonic, time};
use std::collections::HashSet;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, TryRecvError};
use std::thread::JoinHandle;
use std::time::Duration;

/// 从起会话到工具起来（检查出口、登录、泄露）最多等这么久（秒，下面的都是）
const START_MAX: f64 = 300.0;
/// 工具起来以后这么久还没开始做，屏幕也有一半的时间没动过了：停在问信任、问更新、装东西这些上面了，叫人来看。屏幕还在动的是在做，只是它不报
/// （0.172.0 以前的 Codex）
pub(super) const STUCK: f64 = 120.0;
/// 停下来这么久，既没说做完也没在等人（Claude Code 起的后台服务一直开着时就是这样）：当它做完了
pub(super) const QUIET: f64 = 1800.0;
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
pub(super) const STEP_MAX: f64 = 5.0;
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
    /// 领队要结束了：先再问一圈队员（[`Track::sure`]）
    Check,
}

/// 这次运行到哪一步了
struct Track {
    /// `record::STATES` 之一（没有 skipped）：程序自己的；领队的连队员一起算（[`Track::weigh`]）
    state: &'static str,
    /// 变一次加一：写记录时后来的为准
    seq: i64,
    /// 在等你的那一句、出错的说明；说的是哪个队员的账号（`工具:键`，没说是空的）
    why: String,
    who: String,
    /// 程序自己到哪一步了、那一句
    own: (&'static str, String),
    /// 听到它变了几次：以前问的队员怎么样都过时了
    heard: i64,
    /// 领队的队员：上一次问到的，和什么时候问的（[`Track::now`]）。不是领队的是 None
    crew: Option<(Crew, Asked)>,
    /// 到了要结束它的时候，和从什么时候起（`clock`）问到的队员才算数
    due: Option<(Due, f64)>,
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
    /// 现在这个状态、程序上一次停下来、连队员也停下来、最近一次有人在，各是什么时候（`clock`）
    since: f64,
    rest: f64,
    quiet: f64,
    seen: f64,
    /// 起来以后、没有人在的时间一共多久（停下来等人的不算；有人来过就从头算）
    lone: f64,
}

/// 问队员的时候：`Track::heard` 是几、`clock` 走到哪
#[derive(Clone, Copy)]
struct Asked {
    heard: i64,
    clock: f64,
}

impl Track {
    fn new(now: f64, lead: bool) -> Track {
        Track {
            state: "starting",
            seq: 0,
            why: String::new(),
            who: String::new(),
            own: ("starting", String::new()),
            heard: 0,
            crew: lead.then(|| (Crew::default(), Asked { heard: -1, clock: 0.0 })),
            due: None,
            reference: String::new(),
            ear: Ear::default(),
            began: false,
            moved: 0.0,
            taken: false,
            clock: 0.0,
            last: now,
            since: 0.0,
            rest: 0.0,
            quiet: 0.0,
            seen: 0.0,
            lone: 0.0,
        }
    }

    /// 程序自己到了哪一步
    fn set(&mut self, state: &'static str, why: String) {
        if self.own.0 != state {
            (self.own, self.heard) = ((state, why), self.heard + 1);
        } else if self.own.1.is_empty() {
            self.own.1 = why; // 先报停下来等你，那一句随后才到
        }
        self.weigh();
    }

    /// 程序自己停下了：做完了、出错了，或者只是停着（Claude Code 有东西在后台跑着时不说做完）
    fn halted(&self) -> bool {
        matches!(self.own.0, "done" | "failed") || self.own.0 == "working" && self.began && self.ear.idle()
    }

    /// 现在问队员的话，是什么时候问的
    fn now(&self) -> Asked {
        Asked { heard: self.heard, clock: self.clock }
    }

    /// 领队停下来了，队员怎么样还没问到
    fn stale(&self) -> bool {
        self.halted() && self.crew.as_ref().is_some_and(|(_, at)| at.heard < self.heard)
    }

    /// 停着的领队，队员还在干活
    fn busy(&self) -> bool {
        self.halted() && self.crew.as_ref().is_some_and(|(c, _)| c.busy)
    }

    /// 这一次算到哪一步了：照程序自己的。领队停下来以后还看队员：有停下来等人的就是在等你（领队出错了的不算：答了也没人接着做），还有在干活的就是
    /// 还在做；还没问到的先照原来的
    fn weigh(&mut self) {
        if self.stale() {
            return;
        }
        let crew = self.crew.as_ref().map(|(c, _)| c).filter(|_| self.halted());
        let (state, why, who) = match crew {
            Some(c) if !c.asks.is_empty() && self.own.0 != "failed" => ("ask", asks_text(&c.asks), c.asks[0].who.clone()),
            Some(c) if c.busy => ("working", String::new(), String::new()),
            _ => (self.own.0, self.own.1.clone(), String::new()),
        };
        if self.state != state {
            (self.state, self.seq, self.since) = (state, self.seq + 1, self.clock);
            (self.why, self.who) = (why, who);
        } else if !why.is_empty() && self.why != why {
            (self.why, self.who, self.seq) = (why, who, self.seq + 1);
        }
    }

    /// 问到队员怎么样了。at：什么时候问的
    fn crew(&mut self, c: Crew, at: Asked) {
        if c.busy {
            self.quiet = self.clock;
        }
        if c.seen {
            (self.seen, self.lone) = (self.clock, 0.0);
        }
        self.crew = Some((c, at));
        self.weigh();
    }

    /// 工具起来了
    fn up(&mut self) {
        if self.own.0 == "starting" {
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
            Sign::Idle if new => (self.rest, self.quiet, self.heard) = (self.clock, self.clock, self.heard + 1),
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
        let busy = self.busy();
        // 在等你；有队员在等你、别的还在干活的不算
        let waits = self.state == "ask" && !busy;
        if attached {
            (self.seen, self.lone) = (self.clock, 0.0);
        } else if self.state != "starting" && !waits {
            self.lone += step;
        }
        let here = self.clock - self.since;
        let alone = self.clock - self.since.max(self.seen);
        let due = match self.state {
            "starting" if here >= l.start => Due::NotUp,
            "working" if !self.began && here >= l.stuck && self.clock - self.moved >= l.stuck / 2.0 => Due::Stuck,
            "working" if self.ear.idle() && self.began && !busy && self.clock - self.quiet >= l.quiet => Due::Quiet,
            "working" | "ask" if !waits && !self.taken && self.lone >= l.work => Due::Long,
            "ask" if waits && alone >= l.ask => Due::Unanswered,
            "done" | "failed" if !self.taken && alone >= l.after => Due::Close,
            _ => Due::Nothing,
        };
        self.sure(due)
    }

    /// 还在干活：它自己，或者它的队员
    fn works(&self) -> bool {
        matches!(self.state, "starting" | "working") || self.busy()
    }

    /// 领队停着、到了要结束它的时候：上一次问队员是一会儿以前了，你可能刚让哪个接着做。再问一圈，问到的还是这样才算
    fn sure(&mut self, due: Due) -> Due {
        let asked = self.crew.as_ref().filter(|_| self.halted()).map(|(_, at)| at.clock);
        let Some(asked) = asked.filter(|_| matches!(due, Due::Long | Due::Unanswered | Due::Close)) else {
            self.due = None;
            return due;
        };
        let from = self.due.filter(|(was, _)| *was == due).map(|(_, from)| from);
        self.due = Some((due, from.unwrap_or(self.clock)));
        if from.is_some_and(|from| asked >= from) {
            due
        } else {
            Due::Check
        }
    }
}

/// 队员停下来等人的那一句：在它自己的会话里才答得了
fn asks_text(all: &[Waiting]) -> String {
    let Some((first, more)) = all.split_first() else { return String::new() };
    let why = if first.why.is_empty() { String::new() } else { format!("：{}", first.why) };
    let more = more.iter().map(|w| w.name.as_str()).collect::<Vec<_>>().join("、");
    let more = if more.is_empty() { more } else { format!("；队员 {more} 也在等你") };
    format!("接进队员 {} 的会话去答{why}{more}", first.name)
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
    /// 它当领队的那次协作（编号）
    lead: Option<String>,
    /// 下一次问队员的时候；正在问的：(回话, 什么时候问的)
    crew_at: f64,
    asking: Option<(Receiver<Crew>, Asked)>,
    /// 叫过你去看的队员：(会话, 它的第几次变化)
    told: HashSet<(String, i64)>,
    /// 会话要结束了：正在叫队员收场的那个线程（[`Job::part`]）
    parting: Option<JoinHandle<Crew>>,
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
    /// 记录里没有这一次的是 None（当普通的无头会话）。lead：它当领队的那次协作
    pub(super) fn new(run: &str, now: f64, lead: Option<&str>) -> Option<Job> {
        let r = record::read(run)?;
        if let Some(id) = lead {
            swarm::tidy(&r.swarm); // 前一个账号没起来、换了这一个的：那一次协作什么都没做过
            record::change(run, |r| {
                r.swarm = id.to_string();
                true
            });
        }
        Some(Job {
            run: run.to_string(),
            look: Look::default(),
            name: r.name,
            account: short_name(&r.account).to_string(),
            lead: lead.map(str::to_string),
            crew_at: now,
            asking: None,
            told: HashSet::new(),
            parting: None,
            track: Track::new(now, lead.is_some()),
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

    /// 有结果在收、在问队员：常看一眼
    pub(super) fn waiting(&self) -> bool {
        self.reading.is_some() || self.asking.is_some()
    }

    /// 领队停着的时候隔一会儿问一圈队员，做完以后也问：你接进哪个队员那里让它接着做的，就还没完。在另一个线程里问：没答的一个要等半秒
    fn ask_crew(&mut self, now: f64) {
        let Some(id) = self.lead.clone() else { return };
        if let Some((rx, at)) = self.asking.take() {
            match rx.try_recv() {
                Ok(c) => self.track.crew(c, at),
                Err(TryRecvError::Empty) => self.asking = Some((rx, at)),
                Err(TryRecvError::Disconnected) => {}
            }
        }
        let due = self.track.halted() && (self.track.stale() || now >= self.crew_at);
        if self.asking.is_some() || !due {
            return;
        }
        let (tx, rx) = channel();
        let go = move || {
            let _ = tx.send(swarm::crew(&id));
        };
        if std::thread::Builder::new().name("job-crew".into()).spawn(go).is_ok() {
            self.asking = Some((rx, self.track.now()));
            self.crew_at = now + env_secs("CCA_SWARM_CHECK", LEAD_CHECK);
        }
    }

    /// 要结束它了，它是领队：先问清楚队员怎么样，叫它们也收场、等它们走（swarm.rs 的 `part`）。在另一个线程里，会话结束时等它（[`Host::job_over`]）
    pub(super) fn part(&mut self) {
        let Some(id) = self.lead.clone() else { return };
        self.parting = std::thread::Builder::new().name("job-part".into()).spawn(move || swarm::part(&id)).ok();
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

/// 收好改动（branch.rs 的 `save`）。领队直接在你的文件夹里做的没有单独的分支要收，说清楚队员各自的分支上还有什么
fn keep(r: &Run, gist: &str, done: bool, taken: bool) -> Option<Saved> {
    branch::save(r, gist, done, taken)
        .or_else(|| (r.repo.is_empty() && !r.swarm.is_empty()).then(|| Saved { why: swarm::left(&r.swarm), ..Saved::default() }))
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
    let saved = keep(&r, &gist, !failed, s.taken);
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
        let loose = match (x.why.is_empty(), r.repo.is_empty()) {
            (true, _) => "",
            (false, false) => "没收好，看这一次的记录",
            (false, true) => "在队员的分支上，看这一次的记录", // 直接在你的文件夹里做的领队：本来就这样（`keep`）
        };
        match x.files {
            0 if loose.is_empty() => {}
            0 => body.push_str(&format!("（改动{loose}）")),
            n if loose.is_empty() => body.push_str(&format!("（改了 {n} 个文件）")),
            n => body.push_str(&format!("（改了 {n} 个文件，{loose}）")),
        }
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

    /// 有队员停下来等人，领队也停着，没人管了：叫你，一个队员停下来一次叫一次。从那个队员的宿主推（手机上点开就是它的会话），这台 Mac 上弹的自己弹
    fn crew_asks(&mut self) {
        let Some(j) = self.job.as_mut().filter(|j| j.track.state == "ask" && !j.track.who.is_empty()) else { return };
        let asks = j.track.crew.iter().flat_map(|(c, _)| &c.asks);
        let new: Vec<Waiting> = asks.filter(|w| j.told.insert((w.sid.clone(), w.seq))).cloned().collect();
        let task = j.name.clone();
        for w in new {
            let tool = w.who.split(':').next().unwrap_or("");
            let product = tools().iter().find(|t| t.name == tool).map_or("", |t| t.product);
            let why = if w.why.is_empty() { "要你确认一个操作" } else { &w.why };
            let n = Note::new(format!("{product} 在等你"), format!("定时任务 {task} · 队员 {}", w.name), why);
            if popup::on() {
                self.pop(&n);
            }
            let _ = std::thread::Builder::new().name("job-note".into()).spawn(move || notify_host(&w.sid, &n));
        }
    }

    /// 屏幕上最后几行（停在什么上面了、cca 说了什么）
    pub(super) fn last_lines(&self) -> String {
        clean_lines(&screen_tail(&self.replay(), TAIL))
    }

    /// 停着，没有通知说是怎么停的：你打断了它的当它停在那里；停在确认框上却没来说的（你的设置里关了钩子）当它在等你
    fn job_halt(&mut self, now: f64) {
        let Some(j) = self.job.as_mut() else { return };
        let (run, t) = (&j.run, &j.track);
        let p = Pause {
            tool: &self.meta.tool,
            ear: &t.ear,
            state: t.own.0,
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
        j.ask_crew(now);
        let due = j.track.pass(now, attached, &j.limits);
        if running {
            self.job_halt(now);
        }
        let Some(j) = self.job.as_mut() else { return };
        if running {
            match due {
                Due::Nothing => {}
                Due::Check => j.crew_at = now,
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
        if running {
            self.crew_asks();
        }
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
            (r.seq, r.state, r.text, r.who) = (t.seq, t.state, t.why.clone(), t.who.clone());
            r.code.clear();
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
        let Some(j) = self.job.as_mut() else { return };
        if let Some(id) = j.lead.clone() {
            let parted = j.parting.take().and_then(|t| t.join().ok());
            // 程序自己退出的：bash 可能已经叫队员收场了，这时候问到的说不准，以前问到过的照以前的
            let known = parted.is_none() && !j.track.stale();
            let c = parted.unwrap_or_else(|| swarm::part(&id));
            if !known {
                j.track.crew(c, j.track.now());
            }
        }
        let mut got = self.job_result(true); // 上一轮的
        if got {
            self.job_save(true);
            got = self.job_result(true);
        }
        let (sid, by_hand) = (self.meta.sid.clone(), self.kill_at.is_some());
        let Some(j) = self.job.as_mut() else { return };
        let (run, state, taken) = (j.run.clone(), j.track.state, j.track.taken);
        let (own_done, reference) = (j.track.own.0 == "done", j.track.reference.clone());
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
        // 做到一半就结束了的：改动也留到分支里；领队自己那一份做完了、队员还在做的，它最后说的也记下
        let saved = (!why.is_empty() && !early).then(|| keep(&r, "", r.ok, taken)).flatten();
        let said = (own_done && !why.is_empty() && !r.ok).then(|| last_said(&r, &reference, 0.0));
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
            if let Some((said, session)) = said.filter(|(said, _)| !said.text.trim().is_empty()) {
                (r.said, r.session) = (clean_text(said.text.trim(), record::SAID_MAX), session);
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
        let mut t = Track::new(100.0, false);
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
        let mut t = Track::new(0.0, false);
        t.sign(Sign::Busy);
        t.sign(Sign::Other);
        assert_eq!((run(&mut t, 7199, false), t.state), (Due::Nothing, "working"));
        t.told("done", "好了".into());
        assert_eq!((t.state, t.why.as_str()), ("done", "好了"));
    }

    #[test]
    fn a_stop_that_goes_on() {
        // Stop 钩子让它接着做：头一次的「做完了」不算
        let mut t = Track::new(0.0, false);
        t.sign(Sign::Busy);
        t.told("done", "一".into());
        t.told("done", "二".into());
        t.sign(Sign::Idle);
        assert_eq!((t.state, t.why.as_str(), t.seq), ("done", "二", 3));
        // 没有记号的（终端标题关了）：当场算
        let mut t = Track::new(0.0, false);
        t.told("done", "好了".into());
        assert_eq!((t.state, t.began), ("done", true));
    }

    #[test]
    fn a_codex_run() {
        let mut t = Track::new(0.0, false);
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
        let mut t = Track::new(0.0, false);
        assert_eq!(run(&mut t, 400, false), Due::NotUp);
        // 起来了、一直没开始，屏幕也停住了
        let mut t = Track::new(0.0, false);
        t.up();
        assert_eq!(run(&mut t, 119, false), Due::Nothing);
        t.moved = t.clock;
        assert_eq!(run(&mut t, 59, false), Due::Nothing);
        assert_eq!(run(&mut t, 2, false), Due::Stuck);
        // 屏幕还在动的是在做，只是它不报（0.172.0 以前的 Codex）：照做了多久算
        let mut t = Track::new(0.0, false);
        t.up();
        let due =
            (0..8000).map(|_| (std::mem::replace(&mut t.moved, t.clock), run(&mut t, 1, false)).1).find(|d| *d != Due::Nothing);
        assert_eq!((due, t.clock), (Some(Due::Long), 7200.0));
        // 停下来很久，没说做完（后台开着东西）；一直在干活的不算
        let mut t = Track::new(0.0, false);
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
        let mut t = Track::new(0.0, false);
        let rounds = (0..100).take_while(|_| {
            t.sign(Sign::Busy);
            let long = run(&mut t, 120, false) == Due::Long;
            t.told("done", "这一轮好了".into());
            t.sign(Sign::Idle);
            !long && run(&mut t, 180, false) == Due::Nothing
        });
        assert_eq!(rounds.count(), 24);
        // 停下来等人的那段不算
        let mut t = Track::new(0.0, false);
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
        let mut t = Track::new(0.0, false);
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

    /// 停下来了的领队（说的是「派出去了」）
    fn lead(kind: &'static str) -> Track {
        let mut t = Track::new(0.0, true);
        t.sign(Sign::Busy);
        t.told(kind, "派出去了".into());
        t.sign(Sign::Idle);
        t
    }

    /// 现在问到队员是这样
    fn asked(t: &mut Track, c: &Crew) {
        t.crew(c.clone(), t.now());
    }

    fn busy() -> Crew {
        Crew { busy: true, ..Crew::default() }
    }

    fn waiting(name: &str, why: &str) -> Waiting {
        Waiting { name: name.into(), who: "codex:乙(b@example.com)".into(), sid: name.into(), seq: 1, why: why.into() }
    }

    /// w1 停下来等你，别的都停着
    fn waits(why: &str) -> Crew {
        Crew { asks: vec![waiting("w1", why)], ..Crew::default() }
    }

    #[test]
    fn a_lead_waits_for_its_workers() {
        let mut t = lead("done");
        assert_eq!((t.state, t.stale()), ("working", true), "队员怎么样还没问到：先不说做完了");
        // 有停下来等人的就是在等你，哪怕别的还在干活；一样的不再记一次
        asked(&mut t, &Crew { busy: true, ..waits("运行：cargo test") });
        assert_eq!((t.state, t.why.as_str()), ("ask", "接进队员 w1 的会话去答：运行：cargo test"));
        assert_eq!((t.who.as_str(), t.stale()), ("codex:乙(b@example.com)", false));
        let seq = t.seq;
        asked(&mut t, &waits("运行：cargo test"));
        assert_eq!(t.seq, seq);
        asked(&mut t, &waits("改文件：a.rs"));
        assert_eq!((t.why.as_str(), t.seq), ("接进队员 w1 的会话去答：改文件：a.rs", seq + 1));
        // 答了、还在干活，都停下了
        asked(&mut t, &busy());
        assert_eq!((t.state, t.why.as_str(), t.who.as_str()), ("working", "", ""));
        asked(&mut t, &Crew::default());
        assert_eq!((t.state, t.why.as_str(), t.seq), ("done", "派出去了", seq + 3));
        // 做完以后你接进哪个队员那里看着：不关；让它接着做了，就还没完
        assert_eq!(run(&mut t, 590, false), Due::Nothing);
        asked(&mut t, &Crew { seen: true, ..Crew::default() });
        assert_eq!(run(&mut t, 590, false), Due::Nothing);
        asked(&mut t, &busy());
        assert_eq!((t.state, run(&mut t, 1000, false)), ("working", Due::Nothing));
        asked(&mut t, &Crew::default());
        assert_eq!((t.state, run(&mut t, 599, false)), ("done", Due::Nothing));
        // 问出去以后它又做了一轮：回来的是那以前的，不算
        let mut t = lead("done");
        let then = t.now();
        t.sign(Sign::Busy);
        t.told("done", "又一轮".into());
        t.sign(Sign::Idle);
        t.crew(Crew::default(), then);
        assert_eq!((t.state, t.stale()), ("working", true));
        asked(&mut t, &Crew::default());
        assert_eq!((t.state, t.why.as_str()), ("done", "又一轮"));
    }

    #[test]
    fn a_lead_asks_again_before_it_ends() {
        let mut t = lead("done");
        asked(&mut t, &Crew::default());
        assert_eq!(run(&mut t, 599, false), Due::Nothing);
        let before = t.now();
        assert_eq!(run(&mut t, 2, false), Due::Check, "上一次问是十分钟以前的事了");
        assert_eq!(run(&mut t, 1, false), Due::Check, "还没问到");
        t.crew(Crew::default(), before);
        assert_eq!(run(&mut t, 1, false), Due::Check, "到点以前问出去的");
        // 你刚让哪个队员接着做：不结束它，又停下了从头算
        asked(&mut t, &busy());
        assert_eq!((t.state, run(&mut t, 500, false)), ("working", Due::Nothing));
        asked(&mut t, &Crew::default());
        assert_eq!((t.state, run(&mut t, 599, false)), ("done", Due::Nothing));
        assert_eq!(run(&mut t, 2, false), Due::Check);
        asked(&mut t, &Crew::default());
        assert_eq!(run(&mut t, 1, false), Due::Close);
    }

    #[test]
    fn several_workers_wait() {
        assert_eq!(asks_text(&[waiting("w1", "运行：cargo test")]), "接进队员 w1 的会话去答：运行：cargo test");
        let all = [waiting("w1", ""), waiting("w2", "x"), waiting("w3", "")];
        assert_eq!(asks_text(&all), "接进队员 w1 的会话去答；队员 w2、w3 也在等你");
        // 有的在等你、有的还在干活：还是在做，照做了多久算
        let some = Crew { busy: true, ..waits("x") };
        let mut t = lead("done");
        asked(&mut t, &some);
        assert_eq!((t.state, t.works(), run(&mut t, 7199, false)), ("ask", true, Due::Nothing));
        assert_eq!(run(&mut t, 2, false), Due::Check);
        asked(&mut t, &some);
        assert_eq!(run(&mut t, 1, false), Due::Long);
        // 都停着、只等你的那段不算做了多久；没人来就结束
        let mut t = lead("done");
        asked(&mut t, &waits("x"));
        assert_eq!((t.works(), run(&mut t, 43199, false)), (false, Due::Nothing));
        assert_eq!(run(&mut t, 2, false), Due::Check);
        asked(&mut t, &waits("x"));
        assert_eq!(run(&mut t, 1, false), Due::Unanswered);
    }

    #[test]
    fn a_lead_that_is_not_done() {
        // 自己在干活的、自己停在确认上的：照它自己的，队员的事它会去管
        let mut t = lead("done");
        t.sign(Sign::Busy);
        asked(&mut t, &waits("x"));
        assert_eq!(t.state, "working");
        t.told("ask", "运行：rm -rf build".into());
        t.sign(Sign::Idle);
        asked(&mut t, &busy());
        assert_eq!((t.state, t.why.as_str()), ("ask", "运行：rm -rf build"));
        // 出错了的：队员等着你答的没有人接着做，不算在等你；还在干活的等它做完
        let mut t = lead("failed");
        asked(&mut t, &Crew { busy: true, ..waits("x") });
        assert_eq!(t.state, "working");
        asked(&mut t, &waits("x"));
        assert_eq!((t.state, t.why.as_str()), ("failed", "派出去了"));
        // 停着、没说做完（等队员的那一句放到后台去了）：队员还在干活的不算停了很久，都停下以后再过这么久才当它做完了
        let mut t = Track::new(0.0, true);
        t.sign(Sign::Busy);
        t.sign(Sign::Idle);
        for _ in 0..3 {
            asked(&mut t, &busy());
            assert_eq!(run(&mut t, 1799, false), Due::Nothing);
        }
        assert_eq!(run(&mut t, 100, false), Due::Nothing, "还在干活：多久都不算停了很久");
        asked(&mut t, &busy());
        asked(&mut t, &Crew::default());
        assert_eq!(run(&mut t, 1600, false), Due::Nothing);
        assert_eq!(run(&mut t, 150, false), Due::Check);
        asked(&mut t, &Crew::default());
        assert_eq!(run(&mut t, 1, false), Due::Long, "没有人在的时候做了多久，连队员的一起算");
        t.typed();
        assert_eq!(run(&mut t, 100, false), Due::Quiet);
    }

    #[test]
    fn sleeping_does_not_count() {
        let mut t = Track::new(0.0, false);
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
