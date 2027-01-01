//! 会话宿主（`remote-host`）：客户端（claude / codex / agy）不直接接在用户的终端上，而是跑在这个进程开的 pty 里。
//!
//! cca 里它顶替的是客户端的位置（`run_account` 的前台子进程）：环境、参数、当前目录原样交给客户端，等客户端退出、把它的
//! 退出码当成自己的退出码，所以 cca 后面的收尾什么都不用改。多出来的是：
//! - 启动它的那个终端没了（关了窗口、SSH 断了）会话照样运行；
//! - 别的接入方经 `~/.cca/remote/` 里的 socket 接进来看和操作（`cca remote attach`），后接入的先收到一段回放；
//! - 几个接入方的窗口大小不一样时，按都画得下的大小算；画得了大会话的（iOS 上的 App：缩小了画）只在最后打字的是它时算进来
//!   （它一接上就算它打了字）。
//!
//! 终端的内容只在内存里（回放留最近的 256 KB），不写文件、不进日志；这个进程自己什么都不往终端上说。
//!
//! 这个进程不碰网络。配对过别的机器时（有配对表），它让一个转接进程（`remote-link`，link.rs）跑着：那个进程连服务器、
//! 把远处的接入方像这台机器上的接入方一样接到 socket 上，会话里推的通知也经它推给配对的手机；它退出了过一会儿再起，会话本身
//! 不受影响。

use super::attach::mid_char;
use super::link::{self, Respawn};
use super::local::{self, Decoder, Meta, Note, NoteBudget, Status, SwarmTag, Turn};
use super::peers;
use super::pty::{self, Raw, Size};
use super::sig;
use super::vt::{osc_note_text, osc_state, osc_title, replay_bytes, typing, Class, Modes, Part, Ring, Route, Scanner, Seg};
use super::{hook, popup, share};
use crate::py::fs;
use crate::py::rand::token_hex;
use crate::py::time::{monotonic, time};
use crate::py::{die, exit, R};
use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, OwnedFd, RawFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};
use std::time::Duration;

mod codex_wait;
mod ear;
mod halt;
mod job;
use crate::cmd::swarm::reply::Halt;
use codex_wait::{Wait, CODEX_NOTE_WAIT};
use ear::{sign_of, Ear, Sign};
use halt::{Look, Pause, ON_ASK, ON_START};

/// 回放留多少
const RING_CAP: usize = 256 * 1024;
/// 一次从 pty 读多少
const READ_BUF: usize = 32 * 1024;
/// 启动它的终端还没写出去的超过这么多：没有别的接入方时先不读客户端的输出（和直接运行时一样：终端慢，客户端等着）
const LOCAL_HIGH: usize = 256 * 1024;
/// 有别的接入方时不能让它拖住大家：攒到这么多就把它待写的丢掉，等它写得动了从头回放。要比一次回放（RING_CAP 再加
/// 一点）大得多，不然刚回放进去的又被丢掉，永远追不上
const LOCAL_DROP: usize = 2 * 1024 * 1024;
/// 一个接入方还没写出去的超过这么多：断开它（它再接入时重新回放），不让一个慢的拖住别人
const VIEWER_HIGH: usize = 2 * 1024 * 1024;
/// 还没写进 pty 的输入最多攒这么多
const INPUT_HIGH: usize = 1024 * 1024;
/// socket 上同时最多几处：经转接进程来的（配对过的、会话共享给的各有名额）都占满了，也还留着几处给这台机器上的终端、界面 App 和来问状态的
const MAX_VIEWERS: usize = super::link::MAX_KIDS + super::link::LENT_EACH * super::share::PER_SESSION + 4;
/// 会话里的钩子推通知：一下子最多几条，之后每几秒一条（Claude Code 一轮做完、等你回答时各推一条，用不了更多）
pub const NOTE_BURST: f64 = 5.0;
pub const NOTE_GAP: f64 = 3.0;
/// 一模一样的一条（标题、副标题、正文都一样）这么久（秒）以内又来了不再推：cca 自己带的钩子（hook.rs）和用户自己照着同样的写法
/// 写的钩子（调 `cca remote notify`）会为同一件事各推一条
const NOTE_SAME: f64 = 10.0;
/// 这台 Mac 上弹通知的 osascript 这么久（秒）还没完就结束掉它
const POPUP_MAX: f64 = 10.0;
/// Codex 一轮做完了：notify 和这一轮的最后一帧（报 done，批准计划的那一句也在这一帧里）差不多同时，谁先到说不准（2026-12-01
/// 在真的 0.172.0 上量的：notify 起来比这一帧早几毫秒）。notify 推来的「做完了」最多等这么久（秒）再定（`done_tick`）：
/// 比 notify_host 等回话的 1 秒短
const DONE_SETTLE: f64 = 0.5;

/// 最近一次输入是谁的（终端的回答也算输入：查询只发给它，免得每个接入方的终端都答一遍）
#[derive(Clone, Copy, PartialEq)]
enum Who {
    Local,
    Viewer(u64),
}

/// 启动它的那个终端
struct Local {
    /// 另开的一份（不阻塞）；终端没了以后是 None
    tty: Option<OwnedFd>,
    raw: Option<Raw>,
    out: VecDeque<u8>,
    size: Size,
    /// 待写的丢过：等能写了从头回放
    resync: bool,
    route: Route,
}

/// 经 socket 接进来的
struct Viewer {
    id: u64,
    stream: UnixStream,
    dec: Decoder,
    out: VecDeque<u8>,
    /// 说过 HELLO 以后才有（之前只能问状态）
    size: Option<Size>,
    read_only: bool,
    /// 不算进窗口大小（`FLAG_PASSIVE`）
    passive: bool,
    /// 画得了和自己的窗口不一样大的会话（`FLAG_ZOOM`）：最后打字的是它时才算进窗口大小（接上时算它打了字）；会话的大小告诉它（`SIZE`）
    zoom: bool,
    /// 要照它排（RESIZE 里的 `FILL`：全屏显示着）：最后打字的是它时，会话照它的窗口排（`fit`）
    fill: bool,
    /// 回放按写的时候的大小一段一段给（`FLAG_SIZED`：`PAST`）
    sized: bool,
    /// 只要画面（`FLAG_SCREEN`）
    screen: bool,
    dead: bool,
    route: Route,
    /// 正在收的一张图片（`IMAGE`）
    image: local::ImageIn,
    /// 经转接进程接进来的：是哪个配对、共享（`WHO`）
    who: Option<String>,
}

/// 转接进程（`remote-link`）
#[derive(Default)]
struct LinkProc {
    /// 它的标准输入是一根管道（写的那头不阻塞）：宿主往里写推出去的通知（`NOTIFY` 帧，它封给配对的手机、经服务器推过去）；
    /// 这个进程不在了它读到头，自己退出
    child: Option<Child>,
    /// 还没写进那根管道的（写不动时攒着，到 `LINK_HIGH` 为止）
    out: VecDeque<u8>,
    /// 什么时候再看一眼（隔 2 秒）、它退出了过多久再起
    retry: Respawn,
    /// 这台机器用不了中转（它自己说的）：不再试，除非又共享了（共享的时候问过服务器，用得了）——记着那时候共享的表的样子
    off: Option<peers::Stamp>,
}

fn spawn_link(sid: &str) -> Option<Child> {
    let mut c = Command::new(std::env::current_exe().ok()?);
    c.args(["remote-link", sid]).stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null());
    // SAFETY: fork 之后、exec 之前只调 setsid：自己一个会话，启动的终端关了（SIGHUP）、^Z 把这一组停下都轮不到它
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    let child = c.spawn().ok()?;
    if let Some(stdin) = child.stdin.as_ref() {
        pty::set_nonblock(stdin.as_raw_fd()); // 只是写的这一头：它读的那一头照旧
    }
    Some(child)
}

/// 给转接进程的通知还没写出去的到了这么多，新的不再给它（它卡住了：退出以后宿主再起一个）
const LINK_HIGH: usize = 64 * 1024;

/// 一段输出不给谁（`Host::osc_note`）：viewers：接入方（它们收到推出去的那一条通知）；tty：启动它的终端（这台 Mac 上弹过了）
#[derive(Clone, Copy, Default)]
struct Hide {
    viewers: bool,
    tty: bool,
}

/// 压着的一条 Codex 在等你的通知（codex_wait.rs）：推出去的那一条，和 Codex 写的那条序列（到点了不弹的话给启动它的终端）
struct CodexNote {
    note: Note,
    seq: Vec<u8>,
}

/// 无头的会话（`--headless`：远程启动的，launch.rs）：没有启动它的终端，等着手机接进来
struct Headless {
    /// 客户端退出时还没人接入过：留这么久（秒）等人接上来看它最后说了什么（CCA_HEADLESS_LINGER）
    linger: f64,
    /// 一直没人接入：这么久（秒）以后结束会话（CCA_HEADLESS_IDLE）
    idle: f64,
}

/// 协作的队员：SAY 的那一次括号粘贴以后隔这么久（秒）再按回车（2026-12-09 在三种工具上试过：隔 0～50 毫秒都只交一次，留宽一点）
const SAY_CR_GAP: f64 = 0.15;
/// 协作的队员：隔这么久（秒）看一眼领队还在不在（CCA_SWARM_CHECK）
const LEAD_CHECK: f64 = 30.0;
/// 协作的队员：程序退出以后最多留这么久（秒），等领队来看它最后的屏幕（CCA_SWARM_LINGER）；领队走了、有人结束它就不再等
const SWARM_LINGER: f64 = 3600.0;
/// 协作的队员这一轮出错停下以后，最多这么久（秒）里每秒看一眼会话记录，认是不是额度用完（工具可能晚一点才写完那一条）
const LIMIT_LOOK: f64 = 20.0;
/// 协作的队员这一轮做完了：最多这么久（秒）里每秒看一眼会话记录，读到它的回复就往看板上贴（读不到也贴，只说做完了）
const RESULT_LOOK: f64 = 20.0;
/// Codex 的队员、定时任务：起来以后这么久（秒）里认「Hooks need review」（只在启动时弹；Codex 开始干活以后就不认了）
const REVIEW_LOOK: f64 = 120.0;
/// 认「Hooks need review」时最多攒多少字节
const REVIEW_KEEP: usize = 2048;

/// 多账号协作的队员（`--swarm 编号:worker:名字`，swarm/mcp.rs 的 `swarm_start` 起的；docs/dev/swarm.md）：不靠有人接入续命，
/// 跟着领队走（领队的 cca 不在了就结束），记着这一轮怎么样了（`Turn`），收领队打进来的话（`SAY`）
struct Worker {
    tag: SwarmTag,
    turn: Turn,
    /// 程序报的、它的钩子说的（ear.rs）；停着、没说是怎么停的照会话记录看（halt.rs）
    ear: Ear,
    look: Look,
    /// 醒着的时间走了多久（秒）；上一次看钟的时候（monotonic）
    clock: f64,
    last: f64,
    /// 交进去的那句话开始做了；它交进去、程序上一次停下来、屏幕上一次动，各是什么时候（`clock`）
    began: bool,
    given: f64,
    rest: f64,
    moved: f64,
    /// 一直没开始做的、停着却没说做完的，最多这么久
    stuck_max: f64,
    quiet_max: f64,
    /// 下一次看领队还在不在
    check_at: f64,
    check_every: f64,
    /// 程序退出以后最多留多久
    linger: f64,
    /// 不用再留了：领队不在了，或者程序退出以后有人要结束它（`END`）
    gone: bool,
    /// SAY 打进去的那一句：到这个时候再按回车
    cr_at: Option<f64>,
    /// 出错停下的那一轮（`turn.seq`）已经认过是不是额度用完了；下一次看会话记录的时候
    looked: i64,
    look_at: f64,
    /// 看板：贴过 `result` 的那一轮（`turn.seq`）；这一轮干活以后贴过「在等用户确认」了；这一轮从什么时候开始干（判别器的历史记用时）
    posted: i64,
    asked: bool,
    work_at: f64,
}

/// 认「Hooks need review」（`Host::review_scan`）：到这个时候（monotonic）以前认，认的时候攒着的字（去掉了序列和空白）
struct HooksAsk {
    until: f64,
    text: String,
}

/// 并行评审（Codex、Antigravity 的会话：docs/dev/review.md「远程会话里的按钮」）：隔这么久（秒）看一眼接收进程的说明，没找到它的隔这么久再找；
/// 按钮交给它最多等这么久、最多同时交几个
const REVIEWING_LOOK: f64 = 1.0;
const REVIEWING_FIND: f64 = 5.0;
const REVIEWING_WAIT: f64 = 3.0;
const REVIEWING_ASKS: usize = 8;

/// 这个会话的并行评审：接收进程记下的等着定交不交的意见（它的说明文件里的 `review`，review.rs 的 `waiting_of`），变了告诉接着的各处和转接进程
/// （`REVIEW`）；远程会话里的按钮（`REVIEW_SET`）在另一个线程里交给它，回话到了交给按的那一处（`REVIEWED`）
#[derive(Default)]
struct Reviewing {
    /// 接收进程的 socket、说明文件（review.rs 的 `session_of`）
    at: Option<(String, String)>,
    stamp: Option<(std::time::SystemTime, u64)>,
    now: Option<local::Review>,
    look_at: f64,
    find_at: f64,
    /// 交给接收进程、还没回话的按钮：(按的那一处的编号, 回话)
    asks: Vec<(u64, std::sync::mpsc::Receiver<u8>)>,
    /// 推过通知的是哪个接收进程（说明文件）的第几次评审
    told: Option<(String, i64)>,
}

/// 环境变量里的秒数（测试里调短）；没有、不是正数用 default
fn env_secs(name: &str, default: f64) -> f64 {
    std::env::var(name).ok().and_then(|v| v.parse::<f64>().ok()).filter(|v| v.is_finite() && *v > 0.0).unwrap_or(default)
}

struct Host {
    meta: Meta,
    dir: String,
    master: OwnedFd,
    child: libc::pid_t,
    listener: UnixListener,
    sig: RawFd,
    local: Local,
    viewers: Vec<Viewer>,
    next_id: u64,
    /// 还没写进 pty 的输入
    input: VecDeque<u8>,
    scan: Scanner,
    modes: Modes,
    ring: Ring,
    ring_route: Route,
    /// pty 现在的大小
    size: Size,
    primary: Who,
    /// 最后打字的（鼠标上报、焦点进出、终端对查询的回答不算：`vt::typing`；能缩放的接入方一接上、要照它排的一说要就算它，只看的除外）。
    /// 能缩放的接入方只在是它时算进窗口大小，要照它排的只在是它时照它排
    lead: Who,
    /// 为了让客户端重画把行数减了一：到这个时候改回来
    restore_at: Option<f64>,
    /// 客户端退出了：(退出码, 什么时候)
    ended: Option<(i32, f64)>,
    /// 有人要结束这个会话，已经发过 SIGHUP：到这个时候还没退出就强行结束
    kill_at: Option<f64>,
    master_eof: bool,
    last_output: f64,
    touched: f64,
    link: LinkProc,
    /// 会话里的钩子推通知（`NOTIFY_REQ`）的限流
    notes: NoteBudget,
    /// 上一条推出去的通知和什么时候（NOTE_SAME）
    last_note: Option<(Note, f64)>,
    /// 这台 Mac 上弹通知的 osascript（popup.rs）和什么时候起的：主循环里收尸，POPUP_MAX 秒还没完的结束掉
    popups: Vec<(Child, f64)>,
    /// Codex 会话里压着的在等你的通知：看 Codex 报的状态，停下来等你一会儿了才推（codex_wait.rs）
    codex: Wait<CodexNote>,
    /// notify 推来的「做完了」，等这一轮的最后一帧再定推不推（`done_tick`）：(推它的那个连接、这一条、最晚什么时候定)
    done_reqs: Vec<(UnixStream, Note, f64)>,
    /// 到点了、不弹，要给启动它的终端的那条序列：等会话的输出不在一条序列、一个字的半中间时插进去
    codex_seq: Vec<u8>,
    /// 客户端最近写的最后几个字节（`mid_char`：是不是停在一个字的半截）
    tail: VecDeque<u8>,
    /// 无头的会话（启动器起的）才有
    headless: Option<Headless>,
    /// 有人接入过（说过 HELLO）
    ever_attached: bool,
    born: f64,
    /// 内容简介（会话的标题：Claude Code 的宿主自己从终端标题里看，Codex、Antigravity 的是会话里的程序说的 `TOPIC_REQ`）。
    /// 只在内存里：状态（STATUS）里有，变了告诉转接进程（`set_topic`）
    topic: String,
    /// 用户给会话起的别名（`RENAME`）：也只在内存里，状态里有，变了告诉转接进程（`set_alias`）
    alias: String,
    /// 贴进来过几张图片（文件名里的序号）
    pastes: u32,
    /// 多账号协作的队员才有
    worker: Option<Worker>,
    /// 定时任务的会话才有（host/job.rs）
    job: Option<job::Job>,
    /// 定时任务里开的协作的队员：做完了、出错了、在等你都不自己说，领队的宿主看着，真要你来了才叫（host/job.rs 的 `crew_asks`）
    crew: bool,
    /// Codex 的队员、定时任务：起来时认「Hooks need review」
    hooks_ask: Option<HooksAsk>,
    /// 并行评审等着定的意见（Codex、Antigravity 的会话才看）
    review: Reviewing,
}

fn push(q: &mut VecDeque<u8>, data: &[u8]) {
    q.extend(data.iter().copied());
}

/// `Scanner::feed` 交出来的各段（接在一起存着，记着每段到哪为止）一段段取出来
fn pieces<'a>(full: &'a [u8], segs: &'a [(Seg, usize)]) -> impl Iterator<Item = (Seg, &'a [u8])> {
    let mut from = 0;
    segs.iter().map(move |(seg, to)| {
        let bytes = &full[from..*to];
        from = *to;
        (*seg, bytes)
    })
}

/// 把待写的尽量写出去；对面没了是 Err
fn flush(fd: RawFd, q: &mut VecDeque<u8>) -> io::Result<()> {
    while !q.is_empty() {
        let n = pty::write_some(fd, q.as_slices().0)?;
        if n == 0 {
            break;
        }
        q.drain(..n);
    }
    Ok(())
}

impl Host {
    /// 开 pty、开 socket、起客户端。Err：宿主起不来（客户端还没起），调用方照原样直接运行客户端。
    /// headless：无头的（启动器起的）：没有终端，会话的编号、窗口大小是启动器给的。swarm：多账号协作里的（队员一定是无头的）。
    /// job：定时任务的，是哪一次运行（也一定是无头的）
    fn start(
        tool: &str,
        key: &str,
        name: &str,
        argv: &[String],
        headless: Option<(String, Size)>,
        swarm: Option<SwarmTag>,
        job: Option<&str>,
    ) -> io::Result<Host> {
        let (sid, size, termios, tty) = match &headless {
            Some((sid, size)) => (sid.clone(), *size, None, None),
            None => {
                if !pty::isatty(0) || !pty::isatty(1) {
                    return Err(io::Error::other("标准输入、输出不是终端"));
                }
                let size = pty::get_size(0).unwrap_or(Size { cols: 80, rows: 24 });
                (token_hex(16), size, Some(pty::get_termios(0)?), Some(pty::reopen_tty(0)?))
            }
        };
        let (master, slave) = pty::open(termios.as_ref(), size)?;
        let dir = local::ensure_dir()?;
        let meta = Meta {
            sid,
            // SAFETY: getpid 没有参数、不会失败
            pid: unsafe { libc::getpid() } as i64,
            tool: tool.to_string(),
            key: key.to_string(),
            name: name.to_string(),
            cwd: std::env::current_dir().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default(),
            since: time(),
            headless: headless.is_some(),
            swarm: swarm.clone(),
        };
        let listener = local::listen(&dir, &format!("{}.sock", local::short(&meta.sid)))?;
        // 先装好信号再起客户端：它一起来就退出的话，SIGCHLD 也不会漏
        let started = sig::install().and_then(|wake| Ok((wake, pty::spawn(argv, slave)?.id() as libc::pid_t)));
        let (wake, child) = match started {
            Ok(x) => x,
            Err(e) => {
                meta.remove(&dir);
                return Err(e);
            }
        };
        let raw = tty.as_ref().and_then(|t| Raw::enter(t.as_raw_fd()).ok());
        let _ = meta.save(&dir);
        let now = monotonic();
        let lead = swarm.as_ref().filter(|s| !s.worker).map(|s| s.id.as_str());
        let crew = swarm.as_ref().is_some_and(|s| s.worker) && crate::py::proc::getenv(super::schedule::INSIDE).is_some();
        let job = job.and_then(|run| job::Job::new(run, now, lead));
        let unattended = tool == "codex" && (job.is_some() || swarm.as_ref().is_some_and(|s| s.worker));
        Ok(Host {
            meta,
            dir,
            master,
            child,
            listener,
            sig: wake,
            local: Local { tty, raw, out: VecDeque::new(), size, resync: false, route: Route::default() },
            viewers: Vec::new(),
            next_id: 1,
            input: VecDeque::new(),
            scan: Scanner::default(),
            modes: Modes::default(),
            ring: Ring::new(RING_CAP),
            ring_route: Route::default(),
            size,
            primary: Who::Local,
            lead: Who::Local,
            restore_at: None,
            ended: None,
            kill_at: None,
            master_eof: false,
            last_output: now,
            touched: now,
            link: LinkProc::default(),
            notes: NoteBudget::new(NOTE_BURST, NOTE_GAP),
            last_note: None,
            popups: Vec::new(),
            codex: Wait::new(env_secs("CCA_CODEX_NOTE_WAIT", CODEX_NOTE_WAIT)),
            done_reqs: Vec::new(),
            codex_seq: Vec::new(),
            tail: VecDeque::new(),
            headless: headless
                .map(|_| Headless { linger: env_secs("CCA_HEADLESS_LINGER", 600.0), idle: env_secs("CCA_HEADLESS_IDLE", 900.0) }),
            ever_attached: false,
            born: now,
            topic: String::new(),
            alias: String::new(),
            pastes: 0,
            review: Reviewing::default(),
            // 队员起来时就带着领队派的活（开场白）：一开始就是在干活
            worker: swarm.filter(|s| s.worker).map(|tag| {
                let check_every = env_secs("CCA_SWARM_CHECK", LEAD_CHECK);
                let over = crate::cmd::swarm::over(&tag.id); // 起它的时候协作刚好结束了：马上看一眼，跟着结束
                Worker {
                    tag,
                    turn: Turn::new("working"),
                    ear: Ear::default(),
                    look: Look::default(),
                    clock: 0.0,
                    last: now,
                    began: false,
                    given: 0.0,
                    rest: 0.0,
                    moved: 0.0,
                    stuck_max: env_secs("CCA_SWARM_STUCK", job::STUCK),
                    quiet_max: env_secs("CCA_SWARM_QUIET", job::QUIET),
                    check_at: if over { now } else { now + check_every },
                    check_every,
                    linger: env_secs("CCA_SWARM_LINGER", SWARM_LINGER),
                    gone: false,
                    cr_at: None,
                    looked: -1,
                    look_at: 0.0,
                    posted: 0,
                    asked: false,
                    work_at: time(),
                }
            }),
            hooks_ask: unattended.then(|| HooksAsk { until: now + REVIEW_LOOK, text: String::new() }),
            job,
            crew,
        })
    }

    /// 无头的会话，客户端退出时还没人接入过：留着（最多 linger 秒）等人接上来看它最后说了什么。协作的队员：领队还在、没人要结束它就
    /// 留着（最多 `SWARM_LINGER` 秒），领队看得到它最后的屏幕（`swarm_peek`）
    fn lingering(&self, now: f64, at: f64) -> bool {
        if let Some(w) = &self.worker {
            return !w.gone && now - at < w.linger;
        }
        if self.job.is_some() {
            return false; // 屏幕上最后说的记进运行的记录里
        }
        self.headless.as_ref().is_some_and(|h| !self.ever_attached && now - at < h.linger)
    }

    /// 协作的队员这一轮变成 state（别的情况什么都不做）：状态变了序号加一、告诉转接进程（`TURN`）；why、reference 有就换上
    fn set_turn(&mut self, state: &'static str, why: &str, reference: &str) {
        let Some(w) = self.worker.as_mut() else { return };
        let t = &mut w.turn;
        if t.state == "ended" {
            return; // 程序退出了：不再变
        }
        let changed = t.state != state;
        if changed {
            let answered = t.state == "ask"; // 你答了它接着干：还是这一轮
            t.state = state;
            t.seq += 1;
            t.at = time();
            t.why.clear();
            t.limit = false;
            if state == "working" && !answered {
                (w.asked, w.work_at) = (false, t.at);
            }
        }
        if !why.is_empty() {
            t.why = super::far::clean(why, Note::BODY_MAX);
        }
        if !reference.is_empty() {
            t.reference = super::far::clean(reference, 128);
        }
        if changed {
            self.tell_turn();
        }
    }

    /// 队员这一轮变了：告诉转接进程（它重新封一遍会话的说明）
    fn tell_turn(&mut self) {
        if let Some(json) = self.worker.as_ref().map(|w| w.turn.to_json()) {
            self.tell_link(local::TURN, json.as_bytes());
        }
    }

    /// 队员的程序自己报的（在干活、停着……）：照它定这一轮
    fn worker_sign(&mut self, s: Sign) {
        let Some(w) = self.worker.as_mut() else { return };
        let (new, now) = w.ear.sign(s);
        match s {
            Sign::Busy => (w.began, self.hooks_ask) = (true, None), // 开始做了：已经过了启动时问钩子的那一步
            Sign::Idle if new => w.rest = w.clock,
            _ => {}
        }
        if let Some((state, why)) = now {
            self.set_turn(state, &why, "");
        }
    }

    /// 队员的钩子说的：这一轮怎么样了（`note_kind`）、会话记录的编号。报自己状态的 Codex 照它报的，这里只拿编号
    fn worker_told(&mut self, kind: Option<&'static str>, why: &str, reference: &str) {
        let reports = self.meta.tool == "codex" && self.codex.reports();
        let Some(w) = self.worker.as_mut() else { return };
        w.began |= kind.is_some();
        let (state, now) = (w.turn.state, kind.filter(|_| !reports).and_then(|k| w.ear.told(k, why.to_string())));
        self.set_turn(state, "", reference);
        if let Some((state, why)) = now {
            self.set_turn(state, &why, "");
        }
    }

    /// 队员停着，它的钩子却没来说（不管的话领队一直等它）：交进去的话一直没开始做，是停在启动时问的哪一样上了，叫用户来看；做到一半的照会话
    /// 记录看是不是用户打断了它、停在确认框上了（halt.rs），看不出来的停了很久以后当它做完了
    fn worker_still(&mut self, now: f64) {
        let Some(w) = self.worker.as_mut() else { return };
        (w.clock, w.last) = (w.clock + (now - w.last).clamp(0.0, job::STEP_MAX), now);
        let (state, idle, still) = (w.turn.state, w.clock - w.rest, w.clock - w.moved);
        let p = Pause {
            tool: &self.meta.tool,
            ear: &w.ear,
            state,
            began: w.began,
            idle,
            still,
            quiet: w.quiet_max,
            reference: &w.turn.reference,
        };
        let find = || crate::cmd::swarm::worker_file(&w.tag.id, &w.tag.name, &w.turn.reference);
        match w.look.halt(now, &p, find) {
            Some(Halt::Cut) => self.set_turn("done", "", ""),
            Some(Halt::Asks) => self.worker_stuck(ON_ASK),
            None if state != "working" => {}
            None if !w.began && w.clock - w.given >= w.stuck_max && still >= w.stuck_max / 2.0 => self.worker_stuck(ON_START),
            None if w.began && w.ear.idle() && idle >= w.quiet_max => self.set_turn("done", "", ""),
            None => {}
        }
    }

    /// 队员停在没有钩子会来说的东西上面：算在等用户，自己推一条（定时任务领队的队员由领队的宿主说）
    fn worker_stuck(&mut self, what: &str) {
        let why = halt::in_line(&halt::said(what, &self.last_lines()));
        self.set_turn("ask", &why, "");
        let product = crate::core::tool::tools().iter().find(|t| t.name == self.meta.tool).map_or("", |t| t.product);
        let n = Note::new(format!("{product} 在等你"), hook::place(&self.meta.name, &self.meta.cwd), hook::gist(&why));
        self.tell(&n);
    }

    /// 领队打进来的一句话（`SAY`）：队员闲着才打进去（`local::SAY` 的规矩），回 `SAID` 的那个字节。控制字符（ESC 这些）都去掉：
    /// 话里带着 `ESC [201~` 的话就从括号粘贴里出去了
    fn say(&mut self, payload: &[u8]) -> u8 {
        let paste = self.modes.dec_on(2004);
        let ended = self.ended.is_some();
        let Some(w) = self.worker.as_ref() else { return local::SAY_NOT };
        if ended || w.turn.state == "ended" {
            return local::SAY_ENDED;
        }
        match w.turn.state {
            "working" => return local::SAY_BUSY,
            "ask" => return local::SAY_ASK,
            _ => {}
        }
        let Ok(text) = std::str::from_utf8(payload) else { return local::SAY_BIG };
        if payload.len() > local::SAY_MAX {
            return local::SAY_BIG;
        }
        let body = match say_body(text, paste) {
            Ok(body) => body,
            Err(code) => return code,
        };
        if self.input.len() + body.len() + 1 > INPUT_HIGH {
            return local::SAY_BIG;
        }
        push(&mut self.input, body.as_bytes());
        if let Some(w) = self.worker.as_mut() {
            w.cr_at = Some(monotonic() + SAY_CR_GAP);
            (w.began, w.given) = (false, w.clock);
        }
        self.set_turn("working", "", "");
        local::SAY_OK
    }

    /// 协作的队员：到点按回车（SAY 的那一句）；隔一阵看一眼领队，不在了就结束这个会话（程序退出以后还留着的话也不再留）
    fn worker_tick(&mut self, now: f64) {
        let Some(w) = self.worker.as_mut() else { return };
        if w.cr_at.is_some_and(|t| now >= t) {
            w.cr_at = None;
            if self.input.len() < INPUT_HIGH {
                push(&mut self.input, b"\r");
            }
        }
        self.worker_still(now);
        let Some(w) = self.worker.as_mut() else { return };
        // 这一轮出错停下了：看会话记录是不是额度用完（和领队读回复的同一套）。记录还没写好的过一会儿再看，最多看 LIMIT_LOOK 秒
        let mut limited = false;
        if w.turn.state == "failed" && w.looked != w.turn.seq && now >= w.look_at {
            w.look_at = now + 1.0;
            match crate::cmd::swarm::limit_of(&w.tag.id, &w.tag.name, &w.turn.reference) {
                Some(limit) => {
                    (w.turn.limit, w.looked, limited) = (limit, w.turn.seq, limit);
                }
                None if time() - w.turn.at > LIMIT_LOOK => w.looked = w.turn.seq,
                None => {}
            }
        }
        if limited {
            self.tell_turn();
        }
        self.board_tick();
        let Some(w) = self.worker.as_mut() else { return };
        if now < w.check_at {
            return;
        }
        w.check_at = now + w.check_every;
        if crate::cmd::swarm::lead_gone(&w.tag.id) {
            w.gone = true;
            self.end();
        }
    }

    /// 协作的队员这一轮停下了（做完了、出错了、在等用户确认、程序退出了）：往看板上贴一条 `result`（swarm/result.rs）。出错的等认过
    /// 是不是额度用完；在等用户确认的每一轮干活只贴一次；领队不在了、有人结束它的不贴。在另一个线程里读回复、看改了哪些文件，不卡住转发
    fn board_tick(&mut self) {
        let Some(w) = self.worker.as_mut() else { return };
        let t = &w.turn;
        if w.posted == t.seq || !matches!(t.state, "done" | "failed" | "ask" | "ended") {
            return;
        }
        if t.state == "failed" && w.looked != t.seq {
            return; // 还在认是不是额度用完
        }
        w.posted = t.seq;
        if (t.state == "ask" && w.asked) || (t.state == "ended" && w.gone) {
            return;
        }
        if t.state == "ask" {
            w.asked = true;
        }
        let (id, name) = (w.tag.id.clone(), w.tag.name.clone());
        let (state, why, reference, limit) = (t.state, t.why.clone(), t.reference.clone(), t.limit);
        let secs = t.at - w.work_at;
        let _ = std::thread::Builder::new().name("swarm-result".into()).spawn(move || {
            let until = monotonic() + RESULT_LOOK;
            let s = crate::cmd::swarm::Stopped { state, why: &why, reference: &reference, limit, secs };
            while !crate::cmd::swarm::post_result(&id, &name, &s, monotonic() >= until) {
                std::thread::sleep(std::time::Duration::from_secs(1));
            }
        });
    }

    /// Codex 的队员、定时任务起来时停在「Hooks need review」上（Codex 改了信任记录的算法，或者仓库自己带着没信任过的钩子）：替它选
    /// 「Continue without trusting」（按 3：没信任过的钩子都不运行，安全的那一边），队员的在看板上告诉领队一声（docs/dev/swarm.md 决定 1）。
    /// 只在起来以后 `REVIEW_LOOK` 秒里、Codex 报这一轮的状态以前认，认到一次就不再认
    fn review_scan(&mut self, seg: Seg, bytes: &[u8]) {
        let Some(w) = self.hooks_ask.as_mut() else { return };
        if monotonic() > w.until {
            self.hooks_ask = None;
            return;
        }
        if seg.class != Class::Text {
            return;
        }
        // 画面是一格一格改的：字中间夹着挪光标的序列、空格可能根本不写，去掉空白再认
        w.text.extend(String::from_utf8_lossy(bytes).chars().filter(|c| !c.is_whitespace() && !c.is_control()));
        let over = w.text.len().saturating_sub(REVIEW_KEEP);
        if over > 0 {
            let cut = (over..=w.text.len()).find(|i| w.text.is_char_boundary(*i)).unwrap_or(over);
            w.text.drain(..cut);
        }
        if !(w.text.contains("Hooksneedreview") && w.text.contains("Continuewithouttrusting")) {
            return;
        }
        self.hooks_ask = None;
        if self.input.len() < INPUT_HIGH {
            push(&mut self.input, b"3");
        }
        if let Some(w) = &self.worker {
            crate::cmd::swarm::untrusted(&w.tag.id, &w.tag.name);
        }
    }

    fn status(&self) -> Status {
        Status {
            meta: self.meta.clone(),
            size: self.size,
            viewers: self.viewers.iter().filter(|v| v.size.is_some() && !v.dead).count() as i64,
            local: self.local.tty.is_some(),
            busy: false,
            topic: self.topic.clone(),
            alias: self.alias.clone(),
            rename: true,
            image: local::takes_images(&self.meta.tool),
            turn: self.worker.as_ref().map(|w| w.turn.clone()),
            review: self.review.now.clone(),
            share: true,
            who: self.viewers.iter().filter(|v| v.size.is_some() && !v.dead).filter_map(|v| v.who.clone()).collect(),
        }
    }

    /// 并行评审（三种工具的会话；Claude Code 的没有等着定的意见，只说谁在评，给「评审从头开始」）：按钮的回话交给按的那一处；到点看一眼
    /// 接收进程的说明（找到它以前隔 REVIEWING_FIND 秒找一次），谁在评、等着定的意见变了告诉各处（`set_review`）
    fn review_tick(&mut self, now: f64) {
        let mut answered = Vec::new();
        self.review.asks.retain(|(id, rx)| match rx.try_recv() {
            Ok(code) => {
                answered.push((*id, code));
                false
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => true,
            Err(_) => {
                answered.push((*id, local::REVIEW_OFF));
                false
            }
        });
        for (id, code) in &answered {
            if let Some(v) = self.viewers.iter_mut().find(|v| v.id == *id && !v.dead) {
                push(&mut v.out, &local::frame(local::REVIEWED, &[*code]));
            }
        }
        if !answered.is_empty() {
            self.review.look_at = now; // 定了：马上看一眼（各处的按钮跟着收起来）
        }
        if now < self.review.look_at {
            return;
        }
        self.review.look_at = now + REVIEWING_LOOK;
        if self.review.at.is_none() {
            if now < self.review.find_at {
                return;
            }
            self.review.find_at = now + REVIEWING_FIND;
            // 启动这个会话的 cca：终端里起的是宿主的父进程，远程启动的（无头的）是宿主起的那一个
            // SAFETY: getppid 没有参数、不会失败
            let launchers = [i64::from(unsafe { libc::getppid() }), i64::from(self.child)];
            let tool = crate::core::tool::tools().iter().find(|t| t.name == self.meta.tool);
            self.review.at = tool.and_then(|t| crate::cmd::review::session_of(&launchers, t));
            self.review.stamp = None;
        }
        let Some((_, meta)) = self.review.at.clone() else { return };
        let st = std::fs::metadata(&meta).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
        if st.is_none() {
            // 接收进程不在了（会话关了评审、换了一个）：等着的都不算了，过一会儿再找
            self.review.at = None;
            self.set_review(None);
            return;
        }
        if st == self.review.stamp {
            return;
        }
        // 读不出来（正在换）的下一次再看
        let Some(m) = fs::load_quiet(&meta).and_then(|v| v.as_dict()) else { return };
        self.review.stamp = st;
        self.set_review(crate::cmd::review::waiting_of(&m));
        self.review_note(meta, &m);
    }

    /// 评审新评出了意见：推一条通知（`emit_note`：配对的手机、接着的别的机器），一次评审一条。这台机器上不弹：会话里、状态栏上都写着
    fn review_note(&mut self, meta: String, m: &crate::py::obj::Dict) {
        let Some((no, title, body)) = crate::cmd::review::note_of(m) else { return };
        let this = Some((meta, no));
        if self.review.told == this {
            return;
        }
        self.review.told = this;
        let n = Note::new(title, hook::place(&self.meta.name, &self.meta.cwd), body);
        if let Some(n) = Note::parse(&n.to_json()) {
            self.emit_note(n);
        }
    }

    /// 等着定的意见变了：记下，告诉转接进程（它重新封一遍会话的说明）和说过 HELLO 的各处（空的是没有了）
    fn set_review(&mut self, r: Option<local::Review>) {
        if r == self.review.now {
            return;
        }
        self.review.now = r;
        let body = self.review.now.as_ref().map(|r| r.to_json()).unwrap_or_default();
        self.tell_link(local::REVIEW, &body);
        let f = local::frame(local::REVIEW, &body);
        for v in self.viewers.iter_mut().filter(|v| v.size.is_some() && !v.dead) {
            push(&mut v.out, &f);
        }
    }

    /// 第 i 个接入方按了「交给 …」「不交」「评审从头开始」（`REVIEW_SET`）：在另一个线程里交给接收进程（serve.rs 的 `button`），回话到了
    /// `review_tick` 交给它；这个会话没开评审、说的看不懂的马上回 `REVIEW_OFF`
    fn review_set(&mut self, i: usize, payload: &[u8]) {
        let id = self.viewers[i].id;
        let set = local::ReviewSet::from_json(payload);
        let sock = self.review.at.as_ref().map(|(s, _)| s.clone());
        let (Some(set), Some(sock)) = (set, sock) else {
            push(&mut self.viewers[i].out, &local::frame(local::REVIEWED, &[local::REVIEW_OFF]));
            return;
        };
        if self.review.asks.len() >= REVIEWING_ASKS {
            push(&mut self.viewers[i].out, &local::frame(local::REVIEWED, &[local::REVIEW_OFF]));
            return;
        }
        let ids = crate::py::obj::List::new();
        for n in &set.ids {
            ids.push(*n);
        }
        // 「评审从头开始」只说 anew（接收进程照它认，send、ids 不算数）
        let d = if set.anew {
            crate::dict! { "v" => 1, "op" => "button", "anew" => true }
        } else {
            crate::dict! { "v" => 1, "op" => "button", "send" => set.send, "ids" => ids }
        };
        let body = crate::py::json::dumps(&crate::py::obj::V::Dict(d), crate::py::json::LINE);
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let got = crate::cmd::mods::http::post(&sock, "/ev", body.as_bytes(), REVIEWING_WAIT);
            let done = got
                .and_then(|b| crate::py::json::loads(&String::from_utf8_lossy(&b)).ok())
                .and_then(|v| v.as_dict())
                .and_then(|d| d.get("done").and_then(|n| n.as_int()));
            let _ = tx.send(match done {
                Some(n) if n > 0 => local::REVIEW_OK,
                Some(0) => local::REVIEW_STALE,
                _ => local::REVIEW_OFF,
            });
        });
        self.review.asks.push((id, rx));
    }

    /// 内容简介变了：记下，告诉转接进程（`TOPIC`：它重新封一遍会话的说明）。它这会儿不在的不用说：起来时从状态里拿
    fn set_topic(&mut self, topic: String) {
        if topic == self.topic {
            return;
        }
        self.topic = topic;
        self.tell_link(local::TOPIC, self.topic.clone().as_bytes());
        // 接着的各处（说过 HELLO 的）也说一声：别的机器上的经转接那头转过去，手机终端上面那一行跟着换
        let f = local::frame(local::TOPIC, self.topic.as_bytes());
        for v in self.viewers.iter_mut().filter(|v| v.size.is_some() && !v.dead) {
            push(&mut v.out, &f);
        }
    }

    /// 别名变了：记下，告诉转接进程（`ALIAS`，和内容简介一样）
    fn set_alias(&mut self, alias: String) {
        if alias == self.alias {
            return;
        }
        self.alias = alias;
        self.tell_link(local::ALIAS, self.alias.clone().as_bytes());
    }

    fn tell_link(&mut self, kind: u8, payload: &[u8]) {
        let f = local::frame(kind, payload);
        let l = &mut self.link;
        if l.child.is_some() && l.out.len() + f.len() <= LINK_HIGH {
            push(&mut l.out, &f);
        }
    }

    /// 第 i 个接入方贴来的一张图片收齐了：存成文件（`local::save_paste`），把路径打进会话——程序开着括号粘贴（2004）时带上两头的标记，
    /// Claude Code、Codex、Antigravity 就当是贴了一张图（和在这台机器上把图片拖进终端一样）。路径里有空格、引号这类字符时照 shell 的写法
    /// 加上单引号（三种工具拆粘贴进来的路径都认）。回 `PASTED` 的那个字节
    fn paste_image(&mut self, i: usize, data: &[u8]) -> u8 {
        let Some(ext) = local::image_kind(data) else { return local::PASTE_KIND };
        if !local::takes_images(&self.meta.tool) {
            return local::PASTE_TOOL;
        }
        self.pastes += 1;
        let Ok(file) = local::save_paste(&self.meta.sid, self.pastes, ext, data) else { return local::PASTE_SAVE };
        let file = crate::py::text::sh_quote(&file);
        let text = if self.modes.dec_on(2004) { format!("\x1b[200~{file}\x1b[201~") } else { file };
        if self.input.len() + text.len() > INPUT_HIGH {
            return local::PASTE_SAVE;
        }
        push(&mut self.input, text.as_bytes());
        let who = Who::Viewer(self.viewers[i].id);
        self.primary = who;
        self.typed(who);
        local::PASTE_OK
    }

    /// 主的那个接入方（查询、写剪贴板、认不出来的序列只发给它，收到的和直接运行时逐字节一样）：最近有输入的那个；
    /// 它不在了就是启动的终端，再不然是最先接入的能操作的。只有只看的接着时没有主的（没人能答）
    fn primary(&self) -> Option<Who> {
        let alive = |w: Who| match w {
            Who::Local => self.local.tty.is_some(),
            Who::Viewer(id) => self.viewers.iter().any(|v| v.id == id && v.size.is_some() && !v.dead && !v.read_only),
        };
        if alive(self.primary) {
            return Some(self.primary);
        }
        if alive(Who::Local) {
            return Some(Who::Local);
        }
        self.viewers.iter().find(|v| v.size.is_some() && !v.dead && !v.read_only).map(|v| Who::Viewer(v.id))
    }

    /// 客户端的一块输出：认出序列，记进回放，分给各个接入方（谁收哪些段见 vt.rs 的 `Class`、`Route`）
    fn on_output(&mut self, data: &[u8]) {
        let mut full = Vec::with_capacity(data.len());
        let mut segs: Vec<(Seg, usize)> = Vec::new(); // (这一段，它在 full 里到哪为止)
        self.scan.feed(data, &mut |seg, bytes| {
            full.extend_from_slice(bytes);
            segs.push((seg, full.len()));
        });
        for &b in &data[data.len().saturating_sub(4)..] {
            if self.tail.len() == 4 {
                self.tail.pop_front();
            }
            self.tail.push_back(b);
        }
        let pieces = || pieces(&full, &segs);
        // 每一段（接入方不给，启动它的终端不给）：Codex 会话里的通知序列换成推出去的通知（`osc_note`）
        let hide: Vec<Hide> = pieces().map(|(seg, bytes)| self.osc_note(seg, bytes)).collect();
        // Codex 的队员、定时任务：起来时有没有停在「Hooks need review」上
        if self.hooks_ask.is_some() {
            for (seg, bytes) in pieces() {
                self.review_scan(seg, bytes);
            }
        }
        // 定时任务、协作的队员：会话里的程序报的（在干活、停着……）
        for (seg, bytes) in pieces() {
            if self.job.is_some() {
                self.job_output(seg, bytes);
            } else if let Some(w) = self.worker.as_mut() {
                w.moved = w.clock;
                if let Some(s) = sign_of(&self.meta.tool, seg, bytes) {
                    self.worker_sign(s);
                }
            }
        }
        // Claude Code 会话：终端标题里是会话的标题（hook.rs 的 `claude_topic`），记成内容简介
        if self.meta.tool == "claude" {
            for (seg, bytes) in pieces() {
                if let Some(title) = (seg.class == Class::Effect && seg.part == Part::Whole).then(|| osc_title(bytes)).flatten() {
                    self.set_topic(hook::claude_topic(&title));
                }
            }
        }
        let mut out = Vec::new();
        for (seg, bytes) in pieces() {
            if seg.class == Class::Seq && seg.part == Part::Whole {
                self.modes.observe(bytes);
            }
            out.clear();
            self.ring_route.take(seg.class.replayed() && seg.part == Part::Whole, seg, &replay_bytes(seg, bytes), &mut out);
            self.ring.push(self.size, &out);
        }
        let primary = self.primary();
        if self.local.tty.is_some() && !self.local.resync {
            out.clear();
            for ((seg, bytes), h) in pieces().zip(&hide) {
                self.local.route.take((primary == Some(Who::Local) || seg.class.for_all()) && !h.tty, seg, bytes, &mut out);
            }
            push(&mut self.local.out, &out);
        }
        for v in self.viewers.iter_mut().filter(|v| v.size.is_some() && !v.dead) {
            out.clear();
            let whole = primary == Some(Who::Viewer(v.id)) && !v.screen;
            for ((seg, bytes), h) in pieces().zip(&hide) {
                let some = if v.screen { seg.class.replayed() } else { seg.class.for_all() };
                v.route.take((whole || some) && !h.viewers, seg, bytes, &mut out);
            }
            if !out.is_empty() {
                push(&mut v.out, &local::frame(local::OUTPUT, &out));
            }
        }
        self.last_output = monotonic();
    }

    /// Codex 会话的一段输出要是一条通知序列（它的 tui.notifications 写的 OSC 9：codex_launch_args 只开了在等你的那几种）：
    /// 换成一条推出去的通知（`tell`）。Codex 报过自己的状态（OSC 7501：记下来，原样给）的话先压着，停下来等你一会儿了才推
    /// （codex_wait.rs、`codex_tick`）；没报过的当场推。返回这一段不给谁（`Hide`）：接入方不给，它们收到推出去的那一条，不然要弹
    /// 两次。启动它的终端：压着的先不给，到点了不弹再插进去；当场推的、不推的（一轮做完了的那一句：notify 弹过了）照 `tell`、
    /// 照这台 Mac 上弹不弹。别的工具的会话、别的序列原样
    fn osc_note(&mut self, seg: Seg, bytes: &[u8]) -> Hide {
        if self.meta.tool != "codex" || seg.class != Class::Effect || seg.part != Part::Whole {
            return Hide::default();
        }
        if let Some(state) = osc_state(bytes) {
            self.codex.state(state, monotonic());
            return Hide::default();
        }
        let Some(text) = osc_note_text(bytes) else { return Hide::default() };
        let known = hook::codex_osc_note(&text, &self.meta.cwd).and_then(|(n, until)| Some((Note::parse(&n.to_json())?, until)));
        let Some((note, until)) = known else {
            return Hide { viewers: true, tty: popup::on() };
        };
        let mut seq = bytes.to_vec();
        if seg.open {
            seq.extend_from_slice(b"\x1b\\"); // 它的结束符在下一段里
        }
        match self.codex.note(CodexNote { note, seq }, until, monotonic()) {
            Some(now) => Hide { viewers: true, tty: !self.tell(&now.note) },
            None => Hide { viewers: true, tty: true },
        }
    }

    /// 推一条 Codex 在等你的通知（`emit_note`），这台 Mac 上弹一个（popup.rs，开着时）。返回启动它的终端要不要 Codex 写的那条
    /// 序列：不弹（popup 关着、osascript 起不来）时要，它认得这种序列的话自己提醒；弹了的、刚推过一模一样的、一下子太多的不要，
    /// 不然它再弹一次
    fn tell(&mut self, n: &Note) -> bool {
        if self.crew {
            return false;
        }
        let pop = popup::on();
        let mut n = n.clone();
        self.job_label(&mut n);
        if !self.emit_note(n.clone()) || !pop {
            return !pop;
        }
        !self.pop(&n)
    }

    /// 在这台 Mac 上弹一个；没弹成（osascript 起不来）是 false
    fn pop(&mut self, n: &Note) -> bool {
        let child = popup::show(n);
        let shown = child.is_some();
        self.popups.extend(child.map(|c| (c, monotonic())));
        shown
    }

    /// 压着的 Codex 通知到点了：推出去（`tell`）；不弹的那条序列给启动它的终端，等会话的输出不在一条序列、一个字的半中间时
    /// 插进去（不然会把会话的那一条打断）。客户端退出了：压着的不要了
    fn codex_tick(&mut self, now: f64) {
        if self.ended.is_some() {
            self.codex.clear();
        } else if let Some(w) = self.codex.due(now) {
            if self.tell(&w.note) {
                self.codex_seq.extend(w.seq);
            }
        }
        if !self.codex_seq.is_empty() && self.scan.idle() && !mid_char(&self.tail) {
            if self.local.tty.is_some() && !self.local.resync {
                push(&mut self.local.out, &self.codex_seq);
            }
            self.codex_seq.clear();
        }
    }

    /// notify 推来的「做完了」（`done_reqs`）定下来：这一轮停在等你决定上（还压着批准计划、问你的：codex_wait.rs 的
    /// `absorbs_done`）的咽下，回 `NOTIFIED`（钩子也不弹），到点推压着的那一条，一件事一条；等满 `DONE_SETTLE` 还不是的（多半是
    /// 没压着什么的一轮）照推，什么都不回（钩子自己弹）。定了就关连接
    fn done_tick(&mut self, now: f64) {
        if self.done_reqs.is_empty() {
            return;
        }
        let absorb = self.codex.absorbs_done();
        for (mut stream, n, until) in std::mem::take(&mut self.done_reqs) {
            if absorb {
                let _ = stream.write_all(&local::frame(local::NOTIFIED, b""));
            } else if now >= until || self.ended.is_some() {
                self.emit_note(n);
            } else {
                self.done_reqs.push((stream, n, until));
            }
        }
    }

    /// 推一条通知：交给已经接上的各处（说过 HELLO 的），别的机器上的那边弹出来；转接进程也给一份（封给配对的手机，经服务器
    /// 推过去：锁着屏、App 没开着也收得到）。宿主给每一条一个编号：手机经推送、经接着的会话各收到一份时认得出是同一条。
    /// 刚推过一模一样的（NOTE_SAME）、一下子太多的（`notes`）不推。推了是 true
    fn emit_note(&mut self, mut n: Note) -> bool {
        let now = monotonic();
        let again = self.last_note.as_ref().is_some_and(|(last, at)| last.same_text(&n) && now - at < NOTE_SAME);
        if again || !self.notes.take() {
            return false;
        }
        n.id = token_hex(Note::ID_LEN / 2);
        let f = local::frame(local::NOTIFY, &n.to_json());
        self.last_note = Some((n, now));
        for v in self.viewers.iter_mut().filter(|v| v.size.is_some() && !v.dead) {
            push(&mut v.out, &f);
        }
        let l = &mut self.link;
        if l.child.is_some() && l.out.len() + f.len() <= LINK_HIGH {
            push(&mut l.out, &f);
        }
        true
    }

    /// 弹通知的 osascript：完了的收尸，太久还没完的结束掉
    fn popup_tick(&mut self, now: f64) {
        self.popups.retain_mut(|(child, at)| match child.try_wait() {
            Ok(None) if now - *at < POPUP_MAX => true,
            Ok(None) => {
                let _ = child.kill();
                let _ = child.wait();
                false
            }
            _ => false,
        });
    }

    /// 接入时（或者待写的丢过以后）补上的那一段：终端的模式、最近的输出，最后是键盘协议的标志
    fn replay(&self) -> Vec<u8> {
        let mut out = self.modes.restore();
        out.extend(self.ring.replay());
        out.extend(self.modes.restore_keys());
        out
    }

    /// 同样的回放，给说过 `FLAG_SIZED` 的接入方：按写的时候会话多大一段一段的 `PAST` 帧。模式在头一段的最前面；键盘协议的标志在
    /// 最后一段，它总是会话现在的大小（最近的输出不是照现在的大小写的，就另加一段）
    fn replay_past(&self) -> Vec<u8> {
        let mut segs = self.ring.segments();
        let modes = self.modes.restore();
        match segs.first_mut() {
            Some((_, first)) => {
                first.splice(0..0, modes);
            }
            None => segs.push((self.size, modes)),
        }
        let keys = self.modes.restore_keys();
        match segs.last_mut() {
            Some((at, last)) if *at == self.size => last.extend(keys),
            _ => segs.push((self.size, keys)),
        }
        let mut out = Vec::new();
        for (at, bytes) in segs {
            let mut p = local::size_bytes(at).to_vec();
            p.extend(bytes);
            out.extend(local::frame(local::PAST, &p));
        }
        out
    }

    /// 让客户端重画一遍：pty 的行数减一、过一会儿改回来（客户端收到两次窗口大小变了）
    fn repaint(&mut self) {
        if self.size.rows > 2 && self.ended.is_none() {
            pty::set_size(self.master.as_raw_fd(), Size { cols: self.size.cols, rows: self.size.rows - 1 });
            self.restore_at = Some(monotonic() + 0.08);
        }
    }

    /// 按现在的接入方重新定 pty 的大小（`fit`），变了告诉能缩放的那几处。true：变了（客户端会自己重画）
    fn apply_size(&mut self) -> bool {
        let changed = self.fit();
        if changed {
            self.tell_size();
        }
        changed
    }

    /// 定 pty 的大小。普通的终端（启动它的那个、`cca remote attach`、Mac App 里的终端）画不了比自己大的会话：都算进来，列、行
    /// 各取最小。能缩放的（`FLAG_ZOOM`：iOS 上的 App）只在最后打字的是它时算——谁最后打字就照谁的排；它一接上就算它打了字（手机上
    /// 打开会话就照手机排），之后回到电脑上打一个键就照电脑排，手机上只是看着、滚着看不抢回来。
    /// 全屏显示着的（RESIZE 里的 `FILL`）是最后打字的那一处时只照它排：全屏铺得满，比它小的终端（多半是启动它的那个）这一阵画乱了，
    /// 那边打一个键（又照各处都画得下的排、客户端重画）、这边退出全屏、App 换到后面去都恢复。一个算得上的都没有就不动。true：变了
    fn fit(&mut self) -> bool {
        let lead = self.lead;
        let filled = self.viewers.iter().find(|v| v.fill && !v.dead && lead == Who::Viewer(v.id)).and_then(|v| v.size);
        let mut want: Option<Size> = match filled {
            Some(s) => Some(s),
            None => self.local.tty.is_some().then_some(self.local.size),
        };
        if filled.is_none() {
            for v in self.viewers.iter().filter(|v| !v.dead && !v.passive && (!v.zoom || lead == Who::Viewer(v.id))) {
                if let Some(s) = v.size {
                    want = Some(want.map_or(s, |w| w.min(s)));
                }
            }
        }
        let Some(want) = want.filter(|w| w.valid()) else { return false };
        if want == self.size && self.restore_at.is_none() {
            return false;
        }
        let changed = want != self.size;
        self.size = want;
        self.restore_at = None;
        pty::set_size(self.master.as_raw_fd(), want);
        changed
    }

    /// 告诉能缩放的接入方会话现在的大小
    fn tell_size(&mut self) {
        let f = local::frame(local::SIZE, &local::size_bytes(self.size));
        for v in self.viewers.iter_mut().filter(|v| v.zoom && v.size.is_some() && !v.dead) {
            push(&mut v.out, &f);
        }
    }

    /// 有人打了字：会话照它排（它是能缩放的接入方时才有变化）；压着的 Codex 通知从这时起重新算（人就在跟前）
    fn typed(&mut self, who: Who) {
        self.codex.typed(monotonic());
        if let Some(j) = self.job.as_mut() {
            j.typed();
        }
        if self.lead != who {
            self.lead = who;
            self.apply_size();
        }
    }

    /// 启动它的终端没了：会话照样运行
    fn local_gone(&mut self) {
        if self.local.tty.is_none() {
            return;
        }
        self.local.raw = None; // 还原终端的设置（终端已经没了时改不了，无妨）
        self.local.tty = None;
        self.local.out.clear();
        self.apply_size();
    }

    fn signals(&mut self) {
        let got = sig::take(self.sig);
        let has = |s: libc::c_int| got.has(s);
        if has(libc::SIGHUP) {
            self.local_gone();
        }
        if has(libc::SIGWINCH) {
            if let Some(s) = self.local.tty.as_ref().and_then(|t| pty::get_size(t.as_raw_fd())) {
                self.local.size = s;
                self.apply_size();
            }
        }
        if has(libc::SIGCONT) {
            // 被停过又继续了：终端的设置可能被 shell 改回去了
            if let Some(raw) = self.local.raw.as_mut() {
                raw.resume();
            }
            self.repaint();
        }
        for s in [libc::SIGTERM, libc::SIGINT, libc::SIGQUIT] {
            if has(s) {
                self.forward(s);
            }
        }
    }

    /// 别人发给宿主的信号转给客户端（pty 上的前台进程组；问不到就只给客户端自己）
    fn forward(&self, sig: libc::c_int) {
        // SAFETY: 只是问 pty 的前台进程组、发信号；对方已经没了时出错，不管
        unsafe {
            let pg = libc::tcgetpgrp(self.master.as_raw_fd());
            if pg > 1 {
                libc::killpg(pg, sig);
            } else {
                libc::kill(self.child, sig);
            }
        }
    }

    /// 给客户端那个会话发一个信号：pty 上的前台进程组，加上带头的那个进程（客户端自己；它不在前台进程组里时——
    /// 它起了个前台的子进程——单独给它）
    fn signal_session(&self, sig: libc::c_int) {
        // SAFETY: 只是问进程组、发信号；对方已经没了时出错，不管
        unsafe {
            let pg = libc::tcgetpgrp(self.master.as_raw_fd());
            if pg > 1 {
                libc::killpg(pg, sig);
            }
            if pg <= 1 || libc::getpgid(self.child) != pg {
                libc::kill(self.child, sig);
            }
        }
    }

    /// 有人要结束这个会话（`cca remote end`，或者别的机器上、手机上能操作的那一头）：照终端被关掉那样给里面的程序发 SIGHUP（停着的让它接着跑，
    /// 不然收不到），`END_GRACE` 秒以后还没退出就强行结束（`run` 里看 `kill_at`）。之后和客户端自己退出一样收场
    fn end(&mut self) {
        if self.ended.is_some() || self.kill_at.is_some() {
            return;
        }
        if let Some(j) = self.job.as_mut() {
            j.part(); // 先叫队员收场：里面的程序一退出，bash 也会叫它们结束，那时候就问不到它们在做什么了
        }
        self.signal_session(libc::SIGHUP);
        self.signal_session(libc::SIGCONT);
        self.kill_at = Some(monotonic() + local::END_GRACE);
    }

    /// 客户端退出了没有、是不是把自己停了
    fn reap(&mut self) {
        if self.ended.is_some() {
            return;
        }
        let mut status = 0;
        // SAFETY: status 是有效的；child 是自己起的子进程
        let r = unsafe { libc::waitpid(self.child, &mut status, libc::WNOHANG | libc::WUNTRACED) };
        if r == self.child {
            if libc::WIFSTOPPED(status) {
                self.suspended();
            } else {
                let code = if libc::WIFSIGNALED(status) { 128 + libc::WTERMSIG(status) } else { libc::WEXITSTATUS(status) };
                self.ended = Some((code, monotonic()));
            }
        } else if r < 0 && io::Error::last_os_error().raw_os_error() == Some(libc::ECHILD) {
            self.ended = Some((1, monotonic())); // 问不到了：当它已经退出
        }
        if let Some((code, _)) = self.ended {
            if let Some(w) = self.worker.as_mut().filter(|w| w.turn.state != "ended") {
                w.turn.code = Some(i64::from(code));
            }
            self.set_turn("ended", "", "");
        }
    }

    /// 客户端把自己停了（^Z）。启动它的终端还在：还原终端、连同 cca 一起停下，shell 把这个任务算作挂起；
    /// `fg` 回来以后让客户端接着跑。终端不在了没人能 `fg`：马上让它接着跑
    fn suspended(&mut self) {
        if self.local.tty.is_some() {
            if let Some(raw) = self.local.raw.as_mut() {
                raw.pause();
            }
            // SAFETY: 给自己这一组（cca 和这个进程）发 SIGTSTP；继续以后从这里接着走
            unsafe { libc::kill(0, libc::SIGTSTP) };
            if let Some(raw) = self.local.raw.as_mut() {
                raw.resume();
            }
        }
        // SAFETY: child 是自己起的子进程
        unsafe { libc::kill(self.child, libc::SIGCONT) };
        self.repaint();
    }

    fn accept(&mut self) {
        loop {
            match self.listener.accept() {
                Ok((stream, _)) => {
                    if !local::peer_is_me(&stream) || self.viewers.len() >= MAX_VIEWERS || stream.set_nonblocking(true).is_err() {
                        continue; // 丢掉这个连接
                    }
                    let id = self.next_id;
                    self.next_id += 1;
                    self.viewers.push(Viewer {
                        id,
                        stream,
                        dec: Decoder::default(),
                        out: VecDeque::new(),
                        size: None,
                        read_only: false,
                        passive: false,
                        zoom: false,
                        fill: false,
                        sized: false,
                        screen: false,
                        dead: false,
                        route: Route::default(),
                        image: local::ImageIn::default(),
                        who: None,
                    });
                }
                Err(_) => return,
            }
        }
    }

    /// 一个接入方发来的东西
    fn viewer_input(&mut self, i: usize) {
        let mut buf = [0u8; 8192];
        loop {
            match self.viewers[i].stream.read(&mut buf) {
                Ok(0) => {
                    self.viewers[i].dead = true;
                    break;
                }
                Ok(n) => self.viewers[i].dec.push(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => {
                    self.viewers[i].dead = true;
                    break;
                }
            }
        }
        loop {
            let (kind, payload) = match self.viewers[i].dec.next() {
                Ok(Some(f)) => f,
                Ok(None) => break,
                Err(()) => {
                    self.viewers[i].dead = true;
                    break;
                }
            };
            match kind {
                // 只认头一个 HELLO：之后再说一遍也改不了“只看”（转接那头替别的机器把着这一条，这里再守一道）
                local::HELLO if self.viewers[i].size.is_none() => {
                    let size = local::size_at(&payload, 2);
                    if payload.first() != Some(&local::PROTO) || size.is_none() {
                        self.viewers[i].dead = true;
                        break;
                    }
                    self.viewers[i].size = size;
                    self.ever_attached = true;
                    self.viewers[i].read_only = payload[1] & local::FLAG_READ_ONLY != 0;
                    self.viewers[i].passive = payload[1] & local::FLAG_PASSIVE != 0;
                    self.viewers[i].zoom = payload[1] & local::FLAG_ZOOM != 0;
                    self.viewers[i].sized = payload[1] & local::FLAG_SIZED != 0;
                    self.viewers[i].screen = payload[1] & local::FLAG_SCREEN != 0;
                    // 能缩放的（iOS 上的 App）一接上就照它排，和它打了字一样；之后照旧谁最后打字照谁（2026-11-27 用户定的）。
                    // 只看的不算：它打不了字，照它排的话别处平白变窄、又抢不回来以外的人都得先打一个键
                    let v = &self.viewers[i];
                    if v.zoom && !v.read_only && !v.passive {
                        self.lead = Who::Viewer(v.id);
                    }
                    let changed = self.fit();
                    let welcome = local::frame(local::WELCOME, self.status().to_json().as_bytes());
                    let replay =
                        if self.viewers[i].sized { self.replay_past() } else { local::frame(local::OUTPUT, &self.replay()) };
                    push(&mut self.viewers[i].out, &welcome);
                    // 现在的内容简介（空的也说：接入方照它，不再用会话的说明里可能旧了的那一份）。欢迎帧转接那头不转，这一帧转
                    push(&mut self.viewers[i].out, &local::frame(local::TOPIC, self.topic.as_bytes()));
                    // 开着并行评审：谁在评、等着定的意见也先说（远程会话里给按钮、「评审从头开始」）
                    if let Some(r) = &self.review.now {
                        push(&mut self.viewers[i].out, &local::frame(local::REVIEW, &r.to_json()));
                    }
                    // 能缩放的先知道会话多大，再收回放（照这个大小画的；说过 `FLAG_SIZED` 的收一段一段的 `PAST`，各照写的时候的大小，最后一段
                    // 是现在的大小）；大小变了的话别的能缩放的也要知道
                    if changed {
                        self.tell_size();
                    } else if self.viewers[i].zoom {
                        let f = local::frame(local::SIZE, &local::size_bytes(self.size));
                        push(&mut self.viewers[i].out, &f);
                    }
                    push(&mut self.viewers[i].out, &replay);
                    if !changed {
                        self.repaint();
                    }
                }
                local::INPUT if self.viewers[i].size.is_some() && !self.viewers[i].read_only => {
                    if self.input.len() + payload.len() <= INPUT_HIGH {
                        push(&mut self.input, &payload);
                    }
                    let who = Who::Viewer(self.viewers[i].id);
                    self.primary = who;
                    if typing(&payload) {
                        self.typed(who);
                    }
                }
                local::RESIZE if self.viewers[i].size.is_some() => {
                    if let Some(s) = local::size_at(&payload, 0) {
                        // 全屏显示（`FILL`）：一说要就照它排，和它打了字一样；只看的、不算进窗口大小的说了不算
                        let v = &mut self.viewers[i];
                        let fill = local::fill_at(&payload) && !v.read_only && !v.passive;
                        let (began, id) = (fill && !v.fill, v.id);
                        v.size = Some(s);
                        v.fill = fill;
                        if began {
                            self.lead = Who::Viewer(id);
                        }
                        self.apply_size();
                    }
                }
                local::DETACH => {
                    self.viewers[i].dead = true;
                    break;
                }
                // 转接进程说它替谁接进来的（配对的、共享的编号）
                local::WHO => {
                    self.viewers[i].who = String::from_utf8(payload).ok().filter(|s| peers::hex32(s));
                }
                local::STATUS_REQ => {
                    let st = local::frame(local::STATUS, self.status().to_json().as_bytes());
                    push(&mut self.viewers[i].out, &st);
                }
                // 这条 socket 上都是这台机器上的同一个用户；别的机器经转接进程来，它只替能操作的、说过 HELLO 的配对转（link.rs 的 `bridge`）。
                // 只看的说了不算（转接那头给别的机器上只让看的加了只看的标志）。协作的队员程序已经退出、还留着的：不再留
                local::END if !self.viewers[i].read_only => {
                    if let Some(w) = self.worker.as_mut() {
                        w.gone = true;
                    }
                    self.end();
                }
                // 领队往队员里打一句话（这台机器上的 socket 才收得到：转接那头不转）：回打进去了没有
                local::SAY => {
                    let code = self.say(&payload);
                    push(&mut self.viewers[i].out, &local::frame(local::SAID, &[code]));
                }
                // 领队看队员的屏幕（不算接入，不改窗口大小）
                local::PEEK if self.meta.swarm.is_some() => {
                    let replay = local::frame(local::OUTPUT, &self.replay());
                    push(&mut self.viewers[i].out, &replay);
                }
                // 会话里的钩子推一条通知（`cca remote notify`、cca 自己带的钩子、Codex 的 notify、agy 的状态栏命令）：推给接着
                // 这个会话的各处（`emit_note`）。启动它的终端不给、宿主也不弹：这台机器上的钩子自己会弹（hook.rs 的 `deliver`）。
                // 报自己状态的 Codex 的 notify 推来的「做完了」先不推，等这一轮的最后一帧再定（`done_tick`：停在等你决定上的咽下、
                // 回 `NOTIFIED`，钩子也不弹）。连接留一份：它说完就关了写的那头，这边马上当它断开了
                // 会话里的程序说这个会话在做什么（Codex 的 notify、Antigravity 的状态栏命令：manage.rs 的 `topic_host`）：记成内容简介。
                // 不回话；连接说完就关了写的那头，这边马上当它断开了
                local::TOPIC_REQ => {
                    if let Ok(s) = std::str::from_utf8(&payload) {
                        self.set_topic(local::topic_text(s));
                    }
                }
                // 给会话起别名（`cca remote rename`、界面 App、别的机器上能操作的配对：转接那头只替它们转）：不用先说 HELLO，只看的说了
                // 不算。回现在的别名
                local::RENAME if !self.viewers[i].read_only => {
                    if let Ok(s) = std::str::from_utf8(&payload) {
                        self.set_alias(local::alias_text(s));
                    }
                    let f = local::frame(local::RENAMED, self.alias.as_bytes());
                    push(&mut self.viewers[i].out, &f);
                }
                // 并行评审的按钮（Mac App、手机、`cca remote review`；别的机器上的转接那头只替能操作的转）：不用先说 HELLO，只看的说了不算。
                // 交给评审的接收进程，回 REVIEWED
                local::REVIEW_SET if !self.viewers[i].read_only => self.review_set(i, &payload),
                // 贴一张图片：说过 HELLO、能操作的才收；收齐了贴进会话（`paste_image`），回 PASTED
                local::IMAGE if self.viewers[i].size.is_some() && !self.viewers[i].read_only => {
                    let code = match self.viewers[i].image.feed(&payload) {
                        Ok(None) => None,
                        Ok(Some(img)) => Some(self.paste_image(i, &img)),
                        Err(code) => Some(code),
                    };
                    if let Some(code) = code {
                        let f = local::frame(local::PASTED, &[code]);
                        push(&mut self.viewers[i].out, &f);
                    }
                }
                local::NOTIFY_REQ => {
                    if let Some(n) = Note::parse(&payload) {
                        // 定时任务：一轮做完了、出错了的等收好结果另推一条（host/job.rs），钩子不弹
                        if self.job_note(&payload, &n) {
                            // 当场写：它说完就关了写的那一头（`notify_host`），多半一起读到了头，排着等一会儿再写的就没了
                            let _ = self.viewers[i].stream.write_all(&local::frame(local::NOTIFIED, b""));
                            continue;
                        }
                        // 协作的队员：通知说的是这一轮怎么样了
                        if self.worker.is_some() {
                            let (said, reference) = note_kind(&payload);
                            self.worker_told(said, &n.body, &reference);
                            if self.crew && said.is_some() {
                                let _ = self.viewers[i].stream.write_all(&local::frame(local::NOTIFIED, b""));
                                continue;
                            }
                        }
                        let wait = n.title.ends_with("做完了") && self.codex.reports();
                        match wait.then(|| self.viewers[i].stream.try_clone().ok()).flatten() {
                            Some(stream) => self.done_reqs.push((stream, n, monotonic() + DONE_SETTLE)),
                            None => {
                                self.emit_note(n);
                            }
                        }
                    }
                }
                _ => {} // 不认识的帧（以后加的）：不理
            }
        }
    }

    /// 配对过别的机器（有配对表）、共享了这个会话就让转接进程跑着；它退出了过一会儿再起（一次比一次久，最多一分钟）
    fn link_tick(&mut self, now: f64) {
        let l = &mut self.link;
        if now < l.retry.next {
            return;
        }
        l.retry.next = now + 2.0;
        if l.off.is_some_and(|then| then == share::stamp()) {
            return;
        }
        l.off = None;
        if let Some(child) = l.child.as_mut() {
            match child.try_wait() {
                Ok(None) => return,
                Ok(Some(st)) if st.code() == Some(link::EXIT_OFF) => l.off = Some(share::stamp()),
                _ => l.retry.failed(now),
            }
            l.child = None;
            l.out.clear(); // 是给那根管道的（可能写了半帧）：下一个转接进程从头来
            return;
        }
        if peers::stamp().is_some() || share::any_for(&self.meta.sid) {
            l.child = spawn_link(&self.meta.sid);
            l.retry.started(now);
            if l.child.is_none() {
                // 没起来（辅助程序的文件刚被新版本换掉之类）：和它自己退出一样，过一会儿再试
                l.retry.failed(now);
            }
        }
    }

    /// 给转接进程的通知写进它的标准输入：写不动的留到下一轮（最多等 1 秒，主循环至少这么久醒一次）；它不在了的不要了
    fn link_flush(&mut self) {
        let l = &mut self.link;
        if l.out.is_empty() {
            return;
        }
        match l.child.as_ref().and_then(|c| c.stdin.as_ref()) {
            Some(stdin) if flush(stdin.as_raw_fd(), &mut l.out).is_ok() => {}
            _ => l.out.clear(),
        }
    }

    /// 主循环：到客户端退出、它的输出读完为止。返回客户端的退出码
    fn run(&mut self) -> i32 {
        let mut buf = vec![0u8; READ_BUF];
        loop {
            self.reap();
            let now = monotonic();
            self.popup_tick(now);
            self.codex_tick(now);
            self.done_tick(now);
            self.worker_tick(now);
            self.job_tick(now);
            self.review_tick(now);
            if self.ended.is_none() && self.kill_at.is_some_and(|t| now >= t) {
                self.kill_at = Some(now + local::END_GRACE); // 万一这一下没结束掉（换了前台进程组），过一阵再来一次
                self.signal_session(libc::SIGKILL);
            }
            self.link_tick(now);
            self.link_flush();
            if self.restore_at.is_some_and(|t| now >= t) {
                self.restore_at = None;
                pty::set_size(self.master.as_raw_fd(), self.size);
            }
            if let Some((code, at)) = self.ended {
                // 客户端退出以后把它最后的输出读完：pty 关了，或者 0.2 秒没有新的（它起的后台进程可能还开着 pty），最多等 2 秒。
                // 无头的会话还没人接入过：再留一阵（lingering），有人接上来、收到回放以后再收场
                let drained = self.master_eof || now - self.last_output.max(at) > 0.2 || now - at > 2.0;
                if drained && !self.lingering(now, at) {
                    return code;
                }
            } else if self.worker.is_none()
                && self.job.is_none()
                && self.headless.as_ref().is_some_and(|h| !self.ever_attached && now - self.born > h.idle)
            {
                // 无头的会话一直没人接入：照 cca remote end 那样结束。是自己结束的：客户端退出以后不再留着等人来看
                self.headless = None;
                self.end();
            }
            let attached = self.viewers.iter().any(|v| v.size.is_some() && !v.dead);
            // 启动的终端太慢：有别的接入方时不等它（待写的丢掉，等它能写了重新回放）；没有时让客户端等着
            if self.local.out.len() > LOCAL_DROP && attached {
                self.local.out.clear();
                self.local.resync = true;
            }
            if self.local.resync && self.local.out.is_empty() && self.local.tty.is_some() {
                self.local.resync = false;
                self.local.route = Route::default(); // 从头来：正在半路的长序列它没收到开头，后面的也不收
                push(&mut self.local.out, b"\x1bc");
                let replay = self.replay();
                push(&mut self.local.out, &replay);
                self.repaint();
            }
            // 有别的接入方时照读（它们不该等这个终端；它攒得太多了上面会丢掉重来）。客户端退出以后也不再讲究：把 pty 里
            // 剩下的都读出来（就那么多了），收场时再慢慢写给终端，一个字节都不丢
            let read_master = !self.master_eof
                && (attached || self.ended.is_some() || self.local.out.len() <= LOCAL_HIGH || self.local.tty.is_none());

            let mut fds: Vec<libc::pollfd> = Vec::with_capacity(4 + self.viewers.len());
            let pfd = |fd: RawFd, read: bool, write: bool| libc::pollfd {
                fd,
                events: if read { libc::POLLIN } else { 0 } | if write { libc::POLLOUT } else { 0 },
                revents: 0,
            };
            fds.push(pfd(self.sig, true, false));
            // pty 已经没人开着了（客户端关了它却还没退出），或者这一轮既不读也不写它：这一项的 fd 给 -1，poll 不看它
            // （挂断是不问也报的：不这样的话每次都马上回来，空转）
            let idle = !read_master && self.input.is_empty();
            let master = if self.master_eof || idle { -1 } else { self.master.as_raw_fd() };
            fds.push(pfd(master, read_master, !self.input.is_empty()));
            fds.push(pfd(self.listener.as_raw_fd(), true, false));
            // 终端没了以后这一项的 fd 也是 -1
            fds.push(pfd(self.local.tty.as_ref().map_or(-1, |t| t.as_raw_fd()), true, !self.local.out.is_empty()));
            for v in &self.viewers {
                fds.push(pfd(v.stream.as_raw_fd(), true, !v.out.is_empty()));
            }
            // 到点了要醒：改回行数、推压着的 Codex 通知、定 notify 推来的「做完了」、协作的队员按回车
            let settle = self.done_reqs.iter().map(|r| r.2).reduce(f64::min);
            let cr = self.worker.as_ref().and_then(|w| w.cr_at);
            // 按钮交给了评审、等着回话：常看一眼
            let asked = (!self.review.asks.is_empty()).then_some(now + 0.05);
            // 定时任务在收结果：同样
            let reading = self.job.as_ref().is_some_and(|j| j.waiting()).then_some(now + 0.1);
            let wake = [self.restore_at, self.codex.deadline(), settle, cr, asked, reading].into_iter().flatten().reduce(f64::min);
            let timeout = match (self.ended, wake) {
                (Some((_, at)), _) if self.lingering(now, at) => 1000,
                (Some(_), _) => 50,
                (None, Some(t)) => ((t - now) * 1000.0).ceil().clamp(1.0, 1000.0) as i32,
                (None, None) => 1000,
            };
            // SAFETY: fds 是有效的数组；被信号打断（EINTR）就是要它马上回来
            let n = unsafe { libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, timeout) };
            if n <= 0 {
                if sig::pending() {
                    self.signals(); // 被信号打断的、管道满了没叫醒的
                }
                continue;
            }
            let hit = |i: usize, mask: libc::c_short| fds[i].revents & mask != 0;
            const BAD: libc::c_short = libc::POLLERR | libc::POLLHUP | libc::POLLNVAL;
            if hit(0, libc::POLLIN) {
                self.signals();
            }
            // 客户端的输出
            if hit(1, libc::POLLIN | BAD) && read_master {
                match pty::read_some(self.master.as_raw_fd(), &mut buf) {
                    Some(Ok(0)) | Some(Err(_)) => self.master_eof = true, // 没人开着 pty 了
                    Some(Ok(n)) => {
                        self.on_output(&buf[..n]);
                        self.touch();
                    }
                    None => {}
                }
            }
            if hit(1, libc::POLLOUT) && flush(self.master.as_raw_fd(), &mut self.input).is_err() {
                self.input.clear();
            }
            if hit(2, libc::POLLIN) {
                self.accept();
            }
            // 启动它的终端
            if let Some(tty) = self.local.tty.as_ref().map(|t| t.as_raw_fd()) {
                if hit(3, libc::POLLIN | BAD) {
                    match pty::read_some(tty, &mut buf[..4096]) {
                        Some(Ok(0)) | Some(Err(_)) => self.local_gone(),
                        Some(Ok(n)) => {
                            if self.input.len() + n <= INPUT_HIGH {
                                push(&mut self.input, &buf[..n]);
                            }
                            self.primary = Who::Local;
                            if typing(&buf[..n]) {
                                self.typed(Who::Local);
                            }
                            self.touch();
                        }
                        None => {}
                    }
                }
                if self.local.tty.is_some() && hit(3, libc::POLLOUT) && flush(tty, &mut self.local.out).is_err() {
                    self.local_gone();
                }
            }
            // 各个接入方（这一轮 poll 之后才接进来的下一轮再看）
            for i in 0..fds.len() - 4 {
                if hit(4 + i, libc::POLLIN | BAD) {
                    self.viewer_input(i);
                }
            }
            for (i, v) in self.viewers.iter_mut().enumerate() {
                let writable = fds.get(4 + i).is_some_and(|f| f.revents & libc::POLLOUT != 0);
                if !v.dead && (writable || !v.out.is_empty()) && flush(v.stream.as_raw_fd(), &mut v.out).is_err() {
                    v.dead = true;
                }
                if v.out.len() > VIEWER_HIGH {
                    v.dead = true;
                }
            }
            if self.viewers.iter().any(|v| v.dead) {
                self.viewers.retain(|v| !v.dead);
                self.apply_size();
            }
            // 输入马上试着写进去（多半一次就写完，不用再等一轮）
            if !self.input.is_empty() && !self.master_eof && flush(self.master.as_raw_fd(), &mut self.input).is_err() {
                self.input.clear();
            }
        }
    }

    /// 有动静时碰一下说明文件的修改时间（设备统计算闲置用），最多 5 秒一次
    fn touch(&mut self) {
        let now = monotonic();
        if now - self.touched >= 5.0 {
            self.touched = now;
            let _ = fs::utime_now(&self.meta.file(&self.dir, "json"));
        }
    }

    /// 收场：告诉各个接入方会话结束了、把还没写出去的写完（各等最多 1 秒）、还原终端、删掉 socket 和说明
    fn finish(mut self, code: i32) {
        self.job_over(code); // 定时任务：先把这一次运行的记录写完。会话先没了、记录还没写完的，看的人当它中途断了（record.rs 的 `load`）
        self.meta.remove(&self.dir); // 接着就删：收场的这一会儿不再有人接进来
        if self.pastes > 0 {
            local::drop_pastes(&self.meta.sid); // 贴进来的图片：会话结束了就用不着了
        }
        self.link_flush(); // 最后那一条通知（多半是「做完了」）也交给它；管道里已经有的关了以后它照样读得到
        drop(self.link.child.take()); // 管道关了：转接进程推完、告诉服务器会话结束了，把最后的输出转完自己退出（不等它）
                                      // 启动它的终端：只要还写得动就写完（直接运行时客户端也是等终端收完才退出的）；2 秒一个字节都写不进去才算了
        if let Some(tty) = self.local.tty.as_ref().map(|t| t.as_raw_fd()) {
            let mut moved = monotonic();
            while !self.local.out.is_empty() && monotonic() - moved < 2.0 {
                let mut p = libc::pollfd { fd: tty, events: libc::POLLOUT, revents: 0 };
                // SAFETY: p 是有效的一项
                unsafe { libc::poll(&mut p, 1, 100) };
                let before = self.local.out.len();
                if flush(tty, &mut self.local.out).is_err() {
                    break;
                }
                if self.local.out.len() < before {
                    moved = monotonic();
                }
            }
        }
        self.local.raw = None; // 终端先还给用户，再去告诉别的接入方（它们慢的话不耽误这边）
        let bye = local::frame(local::EXIT, &code.to_be_bytes());
        let deadline = monotonic() + 2.0; // 所有接入方合起来最多等这么久
        for v in self.viewers.iter_mut().filter(|v| !v.dead) {
            if v.size.is_some() {
                push(&mut v.out, &bye);
            }
            let left = (deadline - monotonic()).max(0.05);
            let _ = v.stream.set_nonblocking(false);
            let _ = v.stream.set_write_timeout(Some(Duration::from_secs_f64(left)));
            let (a, b) = v.out.as_slices();
            let _ = v.stream.write_all(a).and_then(|()| v.stream.write_all(b));
        }
    }
}

/// 会话里推来的一条通知（`NOTIFY_REQ` 的 JSON）带着的这一轮怎么样了（`kind`：done、ask、failed，cca 自己的钩子、Codex 的 notify、
/// agy 的状态栏命令加的，`manage.rs` 的 `notify_host_as`）和会话记录的编号（`ref`）。没带 kind 的（`cca remote notify`、用户自己的
/// 脚本推的）不算：不改这一轮
fn note_kind(payload: &[u8]) -> (Option<&'static str>, String) {
    let d = std::str::from_utf8(payload).ok().and_then(|s| crate::py::json::loads(s).ok()).and_then(|v| v.as_dict());
    let kind = d.as_ref().and_then(|d| d.str("kind")).and_then(|k| ["done", "ask", "failed"].into_iter().find(|x| *x == &*k));
    let reference = d.as_ref().and_then(|d| d.str("ref")).map(|r| r.to_string()).unwrap_or_default();
    (kind, reference)
}

/// `列x行`（启动器给的窗口大小）
fn parse_size(s: &str) -> Option<Size> {
    let (c, r) = s.split_once('x')?;
    let size = Size { cols: c.parse().ok()?, rows: r.parse().ok()? };
    size.valid().then_some(size)
}

/// `remote-host [--headless --sid 会话编号 --size 列x行 [--detach] [--job 运行编号] [--name 别名]] [--swarm 协作] 工具 账号 名字 -- 客户端 参数…`：
/// 在宿主里运行客户端，
/// 退出码是客户端的。宿主起不来（不在终端里、开不了 pty、建不了会话目录）时照原样直接运行客户端：开关开着也不能让会话启动不了。
/// `--headless`：启动器起的（launch.rs），没有终端；起不来就退出（启动器告诉手机没起来）。`--detach`：自己再分出去一次、这一个马上
/// 退出（多账号协作起的队员：它不该挂在起它的那个进程下面，swarm/mcp.rs）。`--swarm`：多账号协作里的（`SwarmTag::parse`：
/// `编号:lead` 是领队的会话，`编号:worker:名字` 是队员，队员要是无头的）。`--job`：定时任务的哪一次运行（host/job.rs）；`--name`：
/// 会话一开始的别名（任务的名字）
pub fn cmd_remote_host(args: &[String]) -> R<()> {
    const USAGE: &str =
        "用法：remote-host [--headless --sid 会话编号 --size 列x行 [--detach] [--job 运行编号] [--name 别名]] [--swarm 协作] 工具 账号 名字 -- 客户端 参数…";
    let (mut headless, mut sid, mut size, mut detach, mut swarm) = (false, None, None, false, None);
    let (mut job, mut alias): (Option<String>, Option<String>) = (None, None);
    let mut args = args;
    loop {
        match args {
            [o, rest @ ..] if o == "--headless" => (headless, args) = (true, rest),
            [o, rest @ ..] if o == "--detach" => (detach, args) = (true, rest),
            [o, v, rest @ ..] if o == "--sid" => (sid, args) = (Some(v.clone()).filter(|s| peers::hex32(s)), rest),
            [o, v, rest @ ..] if o == "--size" => (size, args) = (parse_size(v), rest),
            [o, v, rest @ ..] if o == "--job" && super::schedule::record::id_ok(v) => (job, args) = (Some(v.clone()), rest),
            [o, v, rest @ ..] if o == "--name" => (alias, args) = (Some(local::alias_text(v)), rest),
            [o, v, rest @ ..] if o == "--swarm" => match SwarmTag::parse(v) {
                Some(t) => (swarm, args) = (Some(t), rest),
                None => return die(USAGE),
            },
            _ => break,
        }
    }
    let headless = match (headless, sid, size) {
        (true, Some(sid), Some(size)) => Some((sid, size)),
        (false, None, None)
            if !detach && job.is_none() && alias.is_none() && !swarm.as_ref().is_some_and(|s: &SwarmTag| s.worker) =>
        {
            None
        }
        _ => return die(USAGE),
    };
    let sep = args.iter().position(|a| a == "--");
    let (Some(3), true) = (sep, args.len() >= 5) else {
        return die(USAGE);
    };
    if detach {
        // SAFETY: 这时还只有这一个线程；分出去的那个自己一个会话接着往下走，这一个马上退出（起它的进程收得到退出码，会话不挂在它下面）
        match unsafe { libc::fork() } {
            -1 => return exit(1),
            0 => unsafe {
                libc::setsid();
            },
            _ => return exit(0),
        }
    }
    let argv = &args[4..];
    let no_tty = headless.is_some();
    match Host::start(&args[0], &args[1], &args[2], argv, headless, swarm, job.as_deref()) {
        Ok(mut host) => {
            host.alias = alias.unwrap_or_default();
            let code = host.run();
            host.finish(code);
            exit(code)
        }
        Err(_) if no_tty => exit(1),
        Err(_) => {
            let e = std::process::Command::new(&argv[0]).args(&argv[1..]).exec();
            crate::err!("cca: 运行 {} 失败：{}", argv[0], e);
            exit(if e.kind() == io::ErrorKind::NotFound { 127 } else { 126 })
        }
    }
}

/// SAY 的那一句打进会话的样子（`Host::say`）：控制字符去掉（制表符换成空格，换行留着），两头的空白去掉；空的是 `SAY_BIG`，
/// 以 `/`、`!` 开头的是 `SAY_CMD`。开着括号粘贴（paste）时整句一次粘贴进去，换行留着；没开的话换行会被当成回车一句句交出去，换成空格
fn say_body(text: &str, paste: bool) -> Result<String, u8> {
    let text: String = text.chars().map(|c| if c == '\t' { ' ' } else { c }).filter(|c| *c == '\n' || !c.is_control()).collect();
    let text = text.trim();
    if text.is_empty() {
        return Err(local::SAY_BIG);
    }
    if text.starts_with(['/', '!']) {
        return Err(local::SAY_CMD);
    }
    Ok(if paste { format!("\x1b[200~{text}\x1b[201~") } else { text.replace('\n', " ") })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_say_types() {
        // 开着括号粘贴：整句一次粘贴，换行留着；没开：换行换成空格（不然一行一句交出去）
        assert_eq!(say_body("改一下\n登录页", true).unwrap(), "\x1b[200~改一下\n登录页\x1b[201~");
        assert_eq!(say_body("改一下\n登录页", false).unwrap(), "改一下 登录页");
        // 控制字符去掉（话里的 ESC [201~ 出不了粘贴），制表符换成空格，两头的空白去掉
        assert_eq!(say_body(" a\tb\x1b[201~c \r", true).unwrap(), "\x1b[200~a b[201~c\x1b[201~");
        // 空的、会话里的命令、直接跑的 shell 命令不打
        assert_eq!(say_body(" \n\x07 ", false), Err(local::SAY_BIG));
        assert_eq!(say_body("/clear", false), Err(local::SAY_CMD));
        assert_eq!(say_body("  !rm -rf x", true), Err(local::SAY_CMD));
    }
}
