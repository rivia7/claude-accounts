//! 远程启动（docs/dev/launch.md）：允许远程启动的配对（配对表里的 `launch`：iPhone 上的 cca App，配对过的另一台电脑——那边是
//! start.rs 的 `cca remote launch`、Mac 上的 cca App）挑一个模板（template.rs），这台机器起一个新的会话（无头的宿主：host.rs 的
//! `--headless`），它接着接进去，和接入别的会话一样。下面说的“手机”都是这样的一台（3.7.6 只有手机）。
//!
//! - 后台进程（`remote-launcher serve`：macOS 上 LaunchAgent、Linux 上 crontab 起的；`launcher.lock` 保证只有一个）：有要它接着的
//!   配对时（`served_peers`），给它们配对的每台 Team 服务器起一个转接进程；一个都没有了就退出。cca 换了版本（`CCA_SELF` 变了）就重新执行自己
//! - 转接进程（`remote-link --launcher Team编号 会话编号`）：在那台服务器上登记成一个“会话”（编号固定，记在 `launcher.json`：重启以后
//!   顶掉原来那一条），把模板的说明（`template::launch_doc`）封给每个允许的手机（ANNOUNCE；密钥和会话的说明不一样，旧的 App 解不开、
//!   当它不存在）。手机接进来（JOIN）分出一个子进程：握手、等它说起哪个（LAUNCH）、现读配对表和模板再查一遍、起会话、回话
//!   （LAUNCHED），在 `launch.log` 记一行（不记开场白）
//! - 模板没写文件夹的（平常都不写）在哪里起，是手机挑的：它先问这台机器能挑哪些项目（LAUNCH 的 `dirs`，不算起会话），再说挑了哪个（`d`）。
//!   只能在主人授权的目录里（dirs.rs），列给它的和起的时候各查一遍
//! - 续接以前的会话（能操作这台机器的手机都能：peers.rs 的 `resumes`；docs/dev/launch.md「在手机上续接会话」）：手机说的是会话的编号（LAUNCH 的 `s`，
//!   「账号的状态」里给它的），用哪个账号、在哪个文件夹、什么参数都是这里照 cmd/past.rs 定的，后面和照模板起的一样
//! - 起的会话：`remote-host --headless --sid 编号 --size 列x行 工具 账号键 名字 -- cca [codex|agy] @账号键 -- [模型这些] 模板的参数… [开场白]`
//!   （模型、思考强度、快速模式：模板另外设的，template.rs 的 `knob_args`；开场白：claude、codex 是 `-- 开场白`，agy 是
//!   `--prompt-interactive=开场白`，template.rs 的 `line_args`），
//!   账号是手机挑的（LAUNCH 的 `a`：说明里列给它的账号的编号），环境只给 `KEEP_ENV` 这几个，当前目录是模板写的文件夹、手机挑的项目，自己一个
//!   会话（setsid）。bash 看到 `CCA_REMOTE_HOSTED` 不再套一层宿主
//!
//! 线上的格式见 server/README.md「启动器」：服务器看启动器就是一个会话（占这台设备的一个名额）。

use super::far::clean;
use super::link::{self, Allowed, Join, Link, Respawn};
use super::local::{self, Decoder};
use super::peers::{self, Peer};
use super::pty::{self, Size};
use super::relay::{self, ctl_frame, Tunnel};
use super::schedule::clock::{self, Ticker};
use super::spawn::{keep_env, new_sid, spawn_headless, Job, Spec};
use super::status::session_tag;
use super::template::{self, LaunchDoc, Pick, Template, TplSwarm};
use super::{crypto, dirs, ops, schedule, sig};
use crate::cmd::arity;
use crate::cmd::fingerprint;
use crate::cmd::hub::{HubKind, TeamTag};
use crate::cmd::past::{self, Miss};
use crate::cmd::presence::{flock, records_kick};
use crate::cmd::risk::preflight::{evaluate_preflight, PreflightDecision, PreflightInput};
use crate::cmd::risk::settings::RiskSettings;
use crate::cmd::session::proc_starts;
use crate::cmd::settings::home_tilde;
use crate::core::base::{CFG, SELF_PATH};
use crate::core::ctx::ctx;
use crate::core::model::acct_id;
use crate::core::team::forget_grants;
use crate::core::tool::{tools, Tool};
use crate::dict;
use crate::py::fs;
use crate::py::hash::sha256_hex;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::plist::{self, P};
use crate::py::proc::getenv;
use crate::py::rand::token_hex;
use crate::py::time::{monotonic, sleep, strftime_local, time};
use crate::py::{die, exit, R};
use std::collections::{HashMap, VecDeque};
use std::io::Write;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

const USAGE: &str = "用法：remote-launcher [status] | serve [--if-down] | stop | plist cca的路径 | wanted [launch|manage] | log";
/// LaunchAgent 的名字（bash 的 remote_launcher_install 也用它）
const LABEL: &str = "local.cca.remote-launcher";
/// 一台服务器上最多给几台手机放说明：一台一份、最长 4 KB 多，控制连接上一帧最多 32 KB
const PEERS_MAX: usize = 6;
/// 手机接进来以后最多等这么久说要起哪个
const ASK_WAIT: f64 = 20.0;
/// LAUNCH 的内容最长多少
const ASK_MAX: usize = 4096;
/// 开场白最多几个字
const LINE_MAX: usize = 500;
/// 一分钟里最多起成几个会话
const LAUNCHES_PER_MIN: usize = 4;
/// 同一台手机两次接进来至少隔这么久（秒；CCA_JOIN_GAP 只给测试用：`join_gap`）
pub(super) const JOIN_GAP: f64 = 3.0;
/// 这台机器走这台服务器的会话已经这么多：不再起。3.7.10 起的服务器（级别 3）给一台设备 101 个名额：100 个会话，加上启动器自己的一个
const SESSIONS_MAX: usize = 100;
/// 旧的服务器（级别 3 以前、还不知道级别的）给一台设备 8 个：启动器自己占一个
const SESSIONS_MAX_OLD: usize = 7;
/// 服务器到这个级别（`GET /v1/version` 的 level，同步 Team 的配置时问的）才给 SESSIONS_MAX 个
const SESSIONS_LEVEL: i64 = 3;
/// 子进程起成了一个会话时的退出码（转接进程照它数一分钟起了几个）
const EXIT_LAUNCHED: i32 = 10;
/// 后台进程隔多久看一眼配对表变了没有（转接进程照 link.rs 的 PEERS_EVERY 看配对表，跟着看模板）
const CHECK_EVERY: f64 = 3.0;
/// 隔多久重新算一遍给手机的说明（账号的别名、文件夹变了也要跟着变）
const DOC_EVERY: f64 = 60.0;
/// 后台进程隔多久看一眼 cca 换没换版本
const SELF_EVERY: f64 = 30.0;
/// 用不了的服务器（转接进程退出码 3）隔多久再试（配对表变了马上试）
const OFF_RETRY: f64 = 600.0;
/// launch.log 到这么大就换成 launch.log.1
const LOG_MAX: u64 = 64 * 1024;
/// 起的会话只带这些环境变量（再加 TERM、CCA_REMOTE、CCA_REMOTE_HOSTED）：后台进程的环境是 launchd / cron 给的，别的不该带进会话。
/// CCA_KEYSTORE（密钥存成文件，只给测试）要和启动器自己一样：会话的转接进程照它找配对的密钥；CCA_REMOTE_LAN（只给测试）同理：
/// 局域网直连照它开端口（lan.rs），不带的话测试里起的会话在这台机器真的网卡上开
pub(super) const KEEP_ENV: &[&str] = &[
    "HOME",
    "USER",
    "LOGNAME",
    "PATH",
    "LANG",
    "LC_ALL",
    "LC_CTYPE",
    "TMPDIR",
    "SHELL",
    "SSH_AUTH_SOCK",
    "__CF_USER_TEXT_ENCODING",
    "COLORTERM",
    "TERM_PROGRAM",
    "TERM_PROGRAM_VERSION",
    "CCA_HOME",
    "CCA_HELPER",
    "CCA_KEYSTORE",
    "CCA_REMOTE_LAN",
    "TZ",
    "CCA_HEADLESS_LINGER",
    "CCA_HEADLESS_IDLE",
    "CCA_RISK",
];

fn file(name: &str) -> String {
    path::join(&local::dir(), name)
}

/// 允许远程启动的手机、电脑（看和操作都让的才开得了：peers.rs 读的时候核对过，这里再守一道）；hub：只要在这台服务器上配的
pub fn launch_peers(hub: Option<HubKind>) -> Vec<Peer> {
    peers::load().into_iter().filter(|p| p.launches() && hub.is_none_or(|h| p.hub == h)).collect()
}

/// 允许远程管理的手机（ops.rs：看和操作都让的手机才开得了，同上）
pub fn manage_peers(hub: Option<HubKind>) -> Vec<Peer> {
    peers::load().into_iter().filter(|p| p.manages() && hub.is_none_or(|h| p.hub == h)).collect()
}

/// 能续接会话的手机（能操作这台机器的都能，没有开关）
pub fn resume_peers(hub: Option<HubKind>) -> Vec<Peer> {
    peers::load().into_iter().filter(|p| p.resumes() && hub.is_none_or(|h| p.hub == h)).collect()
}

/// 启动器要接着的：允许了远程启动、远程管理的，和能续接会话的手机。一台服务器上只放得下 PEERS_MAX 台的说明：在这台机器上另外打开过
/// 哪一样的在前，只是能续接的手机排在后面（新配的在前），再多也挤不掉它们
fn served_peers(hub: Option<HubKind>) -> Vec<Peer> {
    in_turn(peers::load().into_iter().filter(|p| hub.is_none_or(|h| p.hub == h)).collect())
}

fn in_turn(all: Vec<Peer>) -> Vec<Peer> {
    let (mut first, rest): (Vec<Peer>, Vec<Peer>) = all.into_iter().partition(|p| p.launches() || p.manages());
    first.extend(rest.into_iter().rev().filter(Peer::resumes));
    first
}

/// `remote-launcher wanted …`：有的话退出码 0，没有 1
fn wanted(v: &[Peer]) -> R<()> {
    if v.is_empty() {
        exit(1)
    } else {
        Ok(())
    }
}

/// 后台进程在不在跑：它一直拿着 launcher.lock 的锁。只读着打开、试一下（不建文件：CCA_RO 下也能问）
pub fn running() -> bool {
    std::fs::File::open(file("launcher.lock")).is_ok_and(|f| !flock(&f, libc::LOCK_SH | libc::LOCK_NB))
}

/// 给 JSON 输出的（`remote-template list --json`、`remote-list --json` 的 launcher）：后台进程在不在跑、几个模板、几台手机
pub fn summary() -> Dict {
    dict! { "running" => running(), "templates" => template::load().len(), "peers" => launch_peers(None).len() }
}

/// `remote-launcher …`
pub fn cmd_remote_launcher(args: &[String]) -> R<()> {
    match args {
        [] => status(),
        [a] if a == "status" => status(),
        [a] if a == "serve" => serve(false),
        [a, f] if a == "serve" && f == "--if-down" => serve(true),
        [a] if a == "stop" => stop_running(),
        [a, cca] if a == "plist" => {
            crate::out!("{}", plist_text(cca)?);
            Ok(())
        }
        // 有没有启动器要接着的配对、开着的定时任务：bash 的 remote_launcher_sync 照它装上 / 卸掉后台进程；launch、manage：只看这一样
        // （给人看的说明）
        [a] if a == "wanted" => {
            if clock::wanted() {
                Ok(())
            } else {
                wanted(&served_peers(None))
            }
        }
        [a, w] if a == "wanted" && w == "launch" => wanted(&launch_peers(None)),
        [a, w] if a == "wanted" && w == "manage" => wanted(&manage_peers(None)),
        [a] if a == "log" => print_log(),
        _ => die(USAGE),
    }
}

// ---------------------------------------------------------------------------
// 后台进程
// ---------------------------------------------------------------------------

/// 后台进程给一台服务器起的转接进程
struct HubLink {
    hub: HubKind,
    sid: String,
    child: Option<Child>,
    retry: Respawn,
}

impl HubLink {
    /// 起转接进程（它的标准输入是一根管道：后台进程不在了它读到头，告诉服务器、自己退出）；起不来当它马上退出了
    fn spawn(&mut self, now: f64) {
        self.retry.started(now);
        let child = std::env::current_exe().ok().and_then(|exe| {
            let mut c = Command::new(exe);
            c.args(["remote-link", "--launcher", &self.hub.team(), &self.sid]);
            c.stdin(Stdio::piped()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
        });
        match child {
            Some(c) => self.child = Some(c),
            None => self.retry.failed(now),
        }
    }

    /// 退出了没有：这台服务器用不了（退出码 3）过一阵再试，别的按退避再起
    fn reap(&mut self, now: f64) {
        let Some(c) = self.child.as_mut() else { return };
        match c.try_wait() {
            Ok(None) => {}
            Ok(Some(st)) if st.code() == Some(link::EXIT_OFF) => {
                self.child = None;
                self.retry.next = now + OFF_RETRY;
            }
            _ => {
                self.child = None;
                self.retry.failed(now);
            }
        }
    }

    /// 不要它了：关掉它的标准输入（它告诉服务器、自己退出），交给调用方收尸
    fn retire(&mut self) -> Option<Child> {
        let mut c = self.child.take()?;
        drop(c.stdin.take());
        Some(c)
    }
}

/// launcher.json：后台进程的进程号（`pid`）、开始的时间（`started`），各台服务器上的编号（`sids`：Team 编号 → 会话编号，重启以后
/// 还用这个，服务器顶掉原来那一条）。没有、看不懂是空的（缺了哪一项也不崩：读的时候都用 `get`）
fn state() -> Dict {
    fs::load_quiet(&file("launcher.json")).and_then(|v| v.as_dict()).unwrap_or_default()
}

fn state_int(d: &Dict, k: &str) -> i64 {
    d.get(k).and_then(|v| v.as_int()).unwrap_or(0)
}

fn save_state(pid: i64, started: i64, sids: &Dict) {
    let doc = dict! { "pid" => pid, "started" => started, "sids" => sids };
    let _ = fs::save_json(&file("launcher.json"), &V::Dict(doc), Some(0o600), true);
}

/// `remote-launcher serve [--if-down]`：常驻。已经有一个在跑（--if-down：cron 隔一阵叫一次，不说话）、没有要它接着的配对、也没有开着的定时任务时
/// 马上退出（退出码 0：launchd 不再起它）
fn serve(if_down: bool) -> R<()> {
    let dir = local::ensure_dir()?;
    let lock = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(path::join(&dir, "launcher.lock"))?;
    // 别的进程可能只是在看它在不在跑（running：一下就放开）：多试几次，别撞上它就以为已经有一个了
    let mut got = false;
    for _ in 0..10 {
        if flock(&lock, libc::LOCK_EX | libc::LOCK_NB) {
            got = true;
            break;
        }
        sleep(0.1);
    }
    if !got {
        if !if_down {
            crate::err!("cca: 远程启动的后台进程已经在运行了（cca remote launcher 看状态）");
        }
        return Ok(());
    }
    if served_peers(None).is_empty() && !clock::wanted() {
        return Ok(());
    }
    // SAFETY: getpid 没有参数、不会失败
    let me = i64::from(unsafe { libc::getpid() });
    let started = proc_starts(&[me]).get(&me).copied().unwrap_or(0);
    let sids = state().dict("sids").unwrap_or_default();
    save_state(me, started, &sids);
    let wake = sig::install()?;
    let self_was = peers::stamp_of(&SELF_PATH);
    let mut links: Vec<HubLink> = Vec::new();
    let mut retired: Vec<Child> = Vec::new();
    // macOS 上替手机先打开一下授权目录的（dirs.rs 的 `peek`；要问用户的那一下会一直等着，另起一个进程，收场时也不等它）
    let (mut peeks, mut peeked): (Vec<Child>, peers::Stamp) = (Vec::new(), None);
    let (mut checked, mut stamp, mut self_checked, mut fp_due) = (f64::NEG_INFINITY, None, monotonic(), monotonic());
    // 到点的定时任务；没有配对、也没有开着的任务了（正在起的那一个起完再退出）
    let (mut ticker, mut idle) = (Ticker::default(), false);
    // cca 换了版本、辅助程序的文件没了：收场以后经 cca 重新执行自己（进程号不变，launchd 照旧管着）
    let mut again = false;
    loop {
        let now = monotonic();
        for gone in [&mut retired, &mut peeks] {
            gone.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
        }
        for l in links.iter_mut() {
            l.reap(now);
        }
        if now - checked >= CHECK_EVERY {
            checked = now;
            let d = dirs::stamp();
            if cfg!(target_os = "macos") && d.is_some() && d != peeked {
                peeked = d;
                let peek = |exe| {
                    let mut c = Command::new(exe);
                    c.args(["remote-dirs", "peek"]).stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
                };
                peeks.extend(std::env::current_exe().and_then(peek));
            }
            let s = (peers::stamp(), schedule::task::stamp());
            if stamp != Some(s) {
                stamp = Some(s);
                let mut want: Vec<HubKind> = Vec::new();
                for p in served_peers(None) {
                    if !want.contains(&p.hub) {
                        want.push(p.hub);
                    }
                }
                idle = want.is_empty() && !clock::wanted();
                for l in links.iter_mut().filter(|l| !want.contains(&l.hub)) {
                    retired.extend(l.retire());
                }
                links.retain(|l| want.contains(&l.hub));
                for h in want {
                    match links.iter_mut().find(|l| l.hub == h) {
                        Some(l) => l.retry.next = l.retry.next.min(now), // 配对表变了：用不了的那台也马上再试
                        None => {
                            let sid =
                                sids.str(&h.team()).filter(|s| peers::hex32(s)).map_or_else(|| token_hex(16), |s| s.to_string());
                            sids.set(h.team(), sid.as_str());
                            links.push(HubLink { hub: h, sid, child: None, retry: Respawn::default() });
                        }
                    }
                }
                save_state(me, started, &sids);
            }
            if std::env::current_exe().map_or(true, |p| !p.exists()) {
                again = true;
                break;
            }
            for l in links.iter_mut().filter(|l| l.child.is_none() && now >= l.retry.next) {
                l.spawn(now);
            }
        }
        if idle && !ticker.busy() {
            break;
        }
        ticker.tick();
        if now - self_checked >= SELF_EVERY && !ticker.busy() {
            self_checked = now;
            let s = peers::stamp_of(&SELF_PATH);
            if s.is_some() && s != self_was {
                again = true;
                break;
            }
        }
        if now >= fp_due {
            fp_due = now + fingerprint::sync::every_idle();
            forget_grants(); // 这个进程一直开着：各个 Team 的配置重读（起来以后才同步下来的、换了的、被移除的）
            records_kick(true); // 没开着 App、没有会话的电脑上，手机看到的也跟着别的设备查到的、检测的、标记的换（在后台）
        }
        let mut fds = [libc::pollfd { fd: wake, events: libc::POLLIN, revents: 0 }];
        // SAFETY: fds 是有效的数组；被信号打断就是要它马上回来
        unsafe { libc::poll(fds.as_mut_ptr(), 1, 1000) };
        if fds[0].revents != 0 || sig::pending() {
            let got = sig::take(wake);
            if [libc::SIGTERM, libc::SIGINT, libc::SIGHUP, libc::SIGQUIT].into_iter().any(|s| got.has(s)) {
                break;
            }
        }
    }
    // 收场：转接进程的标准输入关了，它们告诉服务器、自己退出；等一会儿
    for l in links.iter_mut() {
        retired.extend(l.retire());
    }
    let end = monotonic() + 3.0;
    while !retired.is_empty() && monotonic() < end {
        sleep(0.05);
        retired.retain_mut(|c| matches!(c.try_wait(), Ok(None)));
    }
    for c in retired.iter_mut() {
        let _ = c.kill();
        let _ = c.wait();
    }
    if again {
        drop(lock);
        let e = Command::new(&*SELF_PATH).args(["remote", "launcher", "serve"]).exec();
        return die(format!("重新运行 {} 失败：{e}", *SELF_PATH));
    }
    Ok(())
}

/// `remote-launcher stop`：结束在跑的后台进程（卸掉 crontab 的那两行以后，bash 用它）。没在跑不算错
fn stop_running() -> R<()> {
    if !running() {
        return Ok(());
    }
    let st = state();
    let (pid, started) = (state_int(&st, "pid"), state_int(&st, "started"));
    // 进程号可能已经给了别的进程：开始的时间也要对得上
    if pid > 1 && started != 0 && proc_starts(&[pid]).get(&pid) == Some(&started) {
        // SAFETY: 给记着的那个进程（核对过是它）发 SIGTERM
        unsafe { libc::kill(pid as libc::pid_t, libc::SIGTERM) };
        let end = monotonic() + 5.0;
        while running() && monotonic() < end {
            sleep(0.1);
        }
    }
    Ok(())
}

/// macOS 的 LaunchAgent（~/Library/LaunchAgents/local.cca.remote-launcher.plist）：登录以后起后台进程；它出错退出了过 30 秒再起，
/// 正常退出（没有要它接着的配对了）不再起；它起的会话不跟着它结束（AbandonProcessGroup）。PATH、LANG 用装的时候这个 shell 的
/// （launchd 给的 PATH 里没有 ~/.local/bin、Homebrew：找不到 claude）；CCA_HOME 换过的也带上
fn plist_text(cca: &str) -> R<String> {
    let mut env = P::dict(Vec::<(String, P)>::new());
    for k in ["PATH", "LANG", "CCA_HOME"] {
        if let Some(v) = std::env::var(k).ok().filter(|v| !v.is_empty()) {
            env.set(k, P::Str(v));
        }
    }
    let argv = [cca, "remote", "launcher", "serve"].into_iter().map(|s| P::Str(s.to_string())).collect();
    let doc = P::dict([
        ("Label", P::Str(LABEL.into())),
        ("ProgramArguments", P::Array(argv)),
        ("RunAtLoad", P::Bool(true)),
        ("KeepAlive", P::dict([("SuccessfulExit", P::Bool(false))])),
        ("ThrottleInterval", P::Int(30)),
        ("AbandonProcessGroup", P::Bool(true)),
        ("EnvironmentVariables", env),
    ]);
    Ok(String::from_utf8_lossy(&plist::dumps_xml(&doc)?).trim_end().to_string())
}

/// `remote-launcher status`：给人看的
fn status() -> R<()> {
    let phones = launch_peers(None);
    if phones.is_empty() {
        crate::out!("远程启动没开：没有允许远程启动的配对（cca remote allow 名字 launch on：手机、配对过的电脑都行）");
    } else {
        let names: Vec<String> = phones.iter().map(|p| clean(&p.name, 40)).collect();
        crate::out!("远程启动开着：{} 台配对的设备能用模板新建会话（{}）", phones.len(), names.join("、"));
    }
    let managers = manage_peers(None);
    if !managers.is_empty() {
        let names: Vec<String> = managers.iter().map(|p| clean(&p.name, 40)).collect();
        crate::out!(
            "远程管理开着：{} 台手机能让这台电脑马上查用量、统计折合金额、开关远程会话和状态栏里的本次金额、改别名、排序、重置额度、换代理中转、看定时任务（{}）",
            managers.len(),
            names.join("、")
        );
    }
    let resumers = resume_peers(None);
    if !resumers.is_empty() {
        let names: Vec<String> = resumers.iter().map(|p| clean(&p.name, 40)).collect();
        crate::out!("续接会话：{} 台能操作这台电脑的手机可以续接以前的会话（{}）", resumers.len(), names.join("、"));
    }
    let tasks = schedule::task::load().iter().filter(|t| t.on).count();
    if tasks > 0 {
        crate::out!("定时任务：开着 {tasks} 个，到点由后台进程开始（cca schedule 看）");
    }
    if running() {
        let pid = state_int(&state(), "pid");
        crate::out!("后台进程：在运行（进程号 {pid}）");
    } else if !phones.is_empty() || !managers.is_empty() || !resumers.is_empty() || tasks > 0 {
        crate::out!("后台进程：没在运行（cca remote launcher serve 起它；装上了的话登录以后自己起来）");
    }
    crate::out!("模板：{} 个（cca remote template 看）", template::load().len());
    crate::out!("授权目录：{} 个（启动时能选里面的项目：cca remote dirs 看）", dirs::load().len());
    let last = std::fs::read_to_string(file("launch.log")).ok().and_then(|t| t.lines().last().map(str::to_string));
    if let Some(last) = last {
        crate::out!("最近一次：{last}");
    }
    Ok(())
}

/// `remote-launcher log`：哪台手机什么时候用哪个模板起了会话、续接了哪个会话（launch.log.1 在前）
fn print_log() -> R<()> {
    let mut any = false;
    for f in [format!("{}.1", file("launch.log")), file("launch.log")] {
        if let Some(text) = std::fs::read_to_string(&f).ok().filter(|t| !t.trim().is_empty()) {
            crate::out!("{}", text.trim_end());
            any = true;
        }
    }
    if !any {
        crate::out!("还没有配对的设备远程启动过会话");
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 转接进程（一台服务器一个）
// ---------------------------------------------------------------------------

/// 这台服务器上启动器要接着的，各带配对的密钥；读不出密钥的另外交出来
fn allowed_now(hub: HubKind) -> (Vec<Allowed>, Vec<Peer>) {
    link::with_secrets(served_peers(Some(hub)), PEERS_MAX)
}

/// 各台手机能做哪几样（远程启动、远程管理、续接会话）：变了要重新说一遍说明（`Link::refresh` 只看配对和看 / 操作变没变）
fn served_shape(allowed: &[Allowed]) -> Vec<(String, [bool; 3])> {
    allowed.iter().map(|a| (a.peer.pid.clone(), [a.peer.launches(), a.peer.manages(), a.peer.resumes()])).collect()
}

/// ANNOUNCE：同一份说明给每台手机各封一份（账号的编号按各自的配对算：`LaunchDoc::for_peer`；只让远程管理的手机那一份不带模板、账号；
/// 还没算出说明时是空的）
fn announce(sid: &str, allowed: &[Allowed], doc: Option<&LaunchDoc>) -> Vec<u8> {
    let blobs = Dict::new();
    for a in allowed {
        let plain = doc.map_or_else(Dict::new, |d| d.for_peer(&a.secret, a.peer.launches(), a.peer.manages(), a.peer.resumes()));
        if let Ok(b) = crypto::launch_seal(&a.secret, &a.peer.pid, sid, &plain) {
            blobs.set(a.peer.pid.as_str(), b);
        }
    }
    ctl_frame(relay::F_ANNOUNCE, json::dumps(&V::Dict(blobs), json::Fmt::new().utf8().compact()).as_bytes())
}

/// 同一台手机两次接进来至少隔多久：JOIN_GAP，CCA_JOIN_GAP（秒）只能改短。一个用例里同一台手机要接进来几十次，照真的 3 秒等要好几分钟；
/// 隔不够要回 `rate` 的那个用例不带它
fn join_gap(set: Option<String>) -> f64 {
    set.and_then(|s| s.trim().parse::<f64>().ok()).filter(|g| (0.0..JOIN_GAP).contains(g)).unwrap_or(JOIN_GAP)
}

/// 限流：最近一分钟里起成了会话的时候、每台手机上一次接进来的时候（分出子进程的上限在 link.rs 的 `Link::join`）
struct Gate {
    /// 同一台手机两次接进来至少隔多久（`join_gap`）
    gap: f64,
    launched: VecDeque<f64>,
    joined: HashMap<String, f64>,
}

impl Gate {
    fn new(gap: f64) -> Gate {
        Gate { gap, launched: VecDeque::new(), joined: HashMap::new() }
    }

    /// 一台手机接进来（分得出子进程的都接）：交出这一次是不是太勤了——同一台手机两次接进来隔得不够 JOIN_GAP 秒（soon），一分钟里
    /// 起成的会话已经有 LAUNCHES_PER_MIN 个（full：只管起会话，远程管理不算）——是的话接上以后回它 `rate`（不理它的话，手机等到服务器
    /// 说这边没来，说的原因就错了）。隔得够的记下这一次的时候
    fn admit(&mut self, pid: &str) -> Busy {
        let now = monotonic();
        while self.launched.front().is_some_and(|t| now - t > 60.0) {
            self.launched.pop_front();
        }
        let soon = self.joined.get(pid).is_some_and(|t| now - t < self.gap);
        if !soon {
            self.joined.insert(pid.to_string(), now);
        }
        Busy { soon, full: self.launched.len() >= LAUNCHES_PER_MIN }
    }
}

/// `Gate::admit` 的结果
#[derive(Clone, Copy, Debug, PartialEq)]
struct Busy {
    soon: bool,
    full: bool,
}

/// `remote-link --launcher Team编号 会话编号`（后台进程起的；link.rs 的 cmd_remote_link 转过来）
pub fn cmd_launcher_link(args: &[String]) -> R<()> {
    arity("remote-link --launcher", args, 2, 2)?;
    let (Some(tag), true) = (TeamTag::new(&args[0]), peers::hex32(&args[1])) else {
        return die("用法：remote-link --launcher Team编号 会话编号");
    };
    let hub = HubKind::Team(tag);
    let Ok(srv) = relay::server_of(hub)? else { return exit(link::EXIT_OFF) };
    let sid = args[1].as_str();
    let mut link = Link::new(srv, sid)?;
    // 两次接进来隔得短了，分子进程的上限（link.rs 的 FORKS_PER_10S）跟着照比例放宽
    let mut gate = Gate::new(join_gap(getenv("CCA_JOIN_GAP")));
    link.forks_secs *= gate.gap / JOIN_GAP;
    let mut unread: Vec<String> = Vec::new(); // 记过「读不出密钥」的手机：读出来以前不再记
    let (mut tstamp, mut built) = (None, f64::NEG_INFINITY);
    let (mut doc, mut doc_text): (Option<LaunchDoc>, String) = (None, String::new());
    let mut shape = served_shape(&link.allowed);
    let mut buf = [0u8; 256];
    loop {
        let now = monotonic();
        for code in link.reap() {
            if code == EXIT_LAUNCHED {
                gate.launched.push_back(now);
            }
        }
        // 配对表变了：不该再接着的子进程结束掉；手机变了要换一条控制连接（新的票据上是新的那几台）
        if link.refresh(now, |_| allowed_now(hub)) {
            // 读不出配对密钥的手机（link.rs 隔一阵再读）：它上面没有「新建会话」，在 launch.log 里说一句（cca remote launcher 看得到）
            for p in link.missing.iter().filter(|p| !unread.contains(&p.pid)) {
                log_line(&p.name, "读不出这个配对的密钥（钥匙串），过一会儿再试：读出来以前它上面没有「新建会话」");
            }
            unread = link.missing.iter().map(|p| p.pid.clone()).collect();
            // 模板、账号表、各个 Team 的配置变了（隔一阵也重新算一遍）：说明不一样了就在原来的控制连接上再说一遍（服务器整份换掉）；
            // 手机能做的变了（开关了远程启动、远程管理）也是
            let t = template::stamp();
            let mut again = false;
            if tstamp.as_ref() != Some(&t) || now - built >= DOC_EVERY {
                (tstamp, built) = (Some(t), now);
                forget_grants(); // 这个进程一直开着：各个 Team 的配置（账号归谁、走哪台服务器）每次算说明前重读
                let fresh = LaunchDoc::build(hub);
                let text = fresh.text();
                if text != doc_text {
                    (doc, doc_text) = (Some(fresh), text);
                    again = true;
                }
            }
            let now_shape = served_shape(&link.allowed);
            if now_shape != shape {
                shape = now_shape;
                again = true;
            }
            if again {
                if let Some(c) = link.ctl.as_mut() {
                    c.out.extend(announce(sid, &link.allowed, doc.as_ref()));
                }
            }
        }
        if !link.connect_if_due(now, |allowed| announce(sid, allowed, doc.as_ref()))? {
            return exit(link::EXIT_OFF);
        }
        let Some(woke) = link.wait() else { break };
        // 标准输入读到头：后台进程不在了（或者不要这台服务器了）
        if woke.stdin {
            match pty::read_some(0, &mut buf) {
                Some(Ok(n)) if n > 0 => {}
                None => {}
                _ => break,
            }
        }
        for p in &woke.joins {
            link.join(p, |a| gate.admit(&a.peer.pid), |j, busy| kid_serve(j, hub, busy));
        }
    }
    link.finish();
    Ok(())
}

/// 子进程里：一台手机接进来要起会话（LAUNCH）、问能挑哪些项目（也是 LAUNCH）、要这台电脑做一样事（MANAGE：ops.rs）。握手、等它说要什么、查、
/// 做、回话、记一笔（问项目的不记）。
/// 退出码：起成了会话是 EXIT_LAUNCHED
fn kid_serve(j: &Join, hub: HubKind, busy: Busy) -> i32 {
    let Ok(mut tun) = j.tunnel() else { return 1 };
    let Some((kind, raw)) = wait_ask(&mut tun, j.parent) else { return 1 };
    if kind == local::MANAGE {
        let reply = ops::serve(&mut tun, j.parent, hub, j.a, busy.soon, &raw);
        tun.send(&local::frame(local::MANAGED, json::dumps(&V::Dict(reply), json::Fmt::new().utf8().compact()).as_bytes()));
        tun.drain(2.0);
        tun.close();
        return 0;
    }
    if wants_projects(&raw) {
        let reply = projects_for(hub, j.a, busy.soon);
        tun.send(&local::frame(local::LAUNCHED, json::dumps(&V::Dict(reply), json::Fmt::new().utf8().compact()).as_bytes()));
        tun.drain(2.0);
        tun.close();
        return 0;
    }
    let mut what = String::new();
    let outcome = match Ask::parse(&raw) {
        Some(ask) => {
            what = ask.what.name();
            launch_checked(hub, j.a, &ask, busy.soon || busy.full, &mut what)
        }
        None => LaunchOut::Code("bad"),
    };
    let (reply, log_res) = match &outcome {
        LaunchOut::Sid(sid) => (dict! { "v" => 1, "ok" => true, "sid" => sid.as_str() }, Ok(sid.clone())),
        LaunchOut::Code(code) => (dict! { "v" => 1, "ok" => false, "code" => *code, "text" => fail_text(code) }, Err(*code)),
        LaunchOut::Said(code, text) => (dict! { "v" => 1, "ok" => false, "code" => *code, "text" => text.as_str() }, Err(*code)),
        LaunchOut::RiskBlock(msg) => {
            (dict! { "v" => 1, "ok" => false, "code" => "risk_blocked", "text" => msg.as_str() }, Err("risk_blocked"))
        }
        LaunchOut::RiskAsk { scope, default_pick, title, text, how, choices } => {
            let cs = crate::py::obj::List::new();
            for (g, lbl) in choices {
                cs.push(dict! { "grant" => g.as_str(), "label" => lbl.as_str() });
            }
            let summary = if how.is_empty() { format!("{title}：{text}") } else { format!("{title}：{text}。{how}") };
            (
                dict! {
                    "v" => 1,
                    "ok" => false,
                    "code" => "risk_confirm",
                    "text" => summary,
                    "risk" => dict! {
                        "scope" => scope.as_str(),
                        "default" => *default_pick,
                        "title" => title.as_str(),
                        "text" => text.as_str(),
                        "how" => how.as_str(),
                        "choices" => cs,
                    },
                },
                Err("risk_confirm"),
            )
        }
    };
    log(&j.a.peer.name, &what, &log_res);
    tun.send(&local::frame(local::LAUNCHED, json::dumps(&V::Dict(reply), json::Fmt::new().utf8().compact()).as_bytes()));
    tun.drain(2.0);
    tun.close();
    if log_res.is_ok() {
        EXIT_LAUNCHED
    } else {
        0
    }
}

/// 是不是在问能挑哪些项目（`{"v":1,"dirs":true}`）：起没写文件夹的模板以前问的
fn wants_projects(p: &[u8]) -> bool {
    let doc = || json::loads(std::str::from_utf8(p).ok().filter(|_| p.len() <= ASK_MAX)?).ok()?.as_dict();
    doc().is_some_and(|d| d.get("v").and_then(|v| v.as_int()) == Some(1) && d.get("dirs").and_then(|v| v.as_bool()) == Some(true))
}

/// 回它授权目录里有哪些项目（dirs.rs 的 `projects`）：能远程启动的才说；接进来得太勤的回 `rate`，一个授权目录都没有是 `no_roots`
fn projects_for(hub: HubKind, a: &Allowed, soon: bool) -> Dict {
    let no = |code: &str| dict! { "v" => 1, "ok" => false, "code" => code, "text" => fail_text(code) };
    if !launch_peers(Some(hub)).iter().any(|p| p.pid == a.peer.pid) {
        return no("denied");
    }
    if soon {
        return no("rate");
    }
    let p = dirs::projects();
    if p.roots.is_empty() {
        return no("no_roots");
    }
    p.doc()
}

enum LaunchOut {
    Sid(String),
    Code(&'static str),
    /// 同上，另有一句说得更具体的
    Said(&'static str, String),
    RiskBlock(String),
    RiskAsk {
        scope: String,
        default_pick: &'static str,
        title: String,
        text: String,
        how: String,
        choices: Vec<(String, String)>,
    },
}

/// 要起的会话：照模板的，或者接着以前的一个（定时任务的也用它：schedule/run.rs）
pub(super) struct Plan {
    pub pick: Pick,
    pub dir: String,
    /// 给工具的参数。续接的只给风控看：起的时候由 `cca resume` 定（Codex 的账号还没登录时，这里看不出那个会话是不是别人的）
    pub args: Vec<String>,
    pub swarm: Option<TplSwarm>,
    /// 接着的是哪个会话（会话 id）
    pub past: Option<String>,
}

/// 起的时候另外说的
pub(super) struct Start {
    pub size: Size,
    /// 打开并行评审
    pub review: bool,
    /// 风控改过的参数
    pub args: Option<Vec<String>>,
    /// 启动前的检查里同意过的（照 preflight 认的写法；手机带来的原文不往会话里传，里面可能夹着别的同意项）
    pub grants: Vec<String>,
    /// 定时任务的（`Spec::job`），和它另外要的环境变量
    pub job: Option<Job>,
    pub extra: Vec<(String, String)>,
}

/// 起不了：原因码，和说得更具体的一句（没有的照 `fail_text`）
type No = (&'static str, Option<String>);

/// 在哪个文件夹起：模板写了的就是它（另外又说一个的是看不懂的请求），没写的是手机、电脑从授权目录里挑的那个（现在还能不能挑再查一遍）
fn place(t: &Template, said: Option<&str>) -> Result<String, No> {
    match (t.picks_dir(), said) {
        (true, None) => Err(("need_dir", None)),
        (true, Some(d)) => dirs::check(d).map_err(|c| (c, (c == "no_dir").then(|| PICKED_GONE.to_string()))),
        (false, None) if path::isdir(&t.dir) => Ok(t.dir.clone()),
        (false, None) => Err(("no_dir", None)),
        (false, Some(_)) => Err(("bad", None)),
    }
}

/// 照模板起（name：launch.log 里写的模板名，文件夹是挑的再写上它）
fn of_template(hub: HubKind, p: &[u8], ask: &Ask, id: &str, digest: &str, name: &mut String) -> Result<Plan, No> {
    let Some(t) = template::load().into_iter().find(|t| t.id == id) else {
        return Err(("no_template", None));
    };
    name.clone_from(&t.name);
    if t.digest() != digest {
        return Err(("changed", None));
    }
    let pick = pick_account(&template::picks(t.tool()), hub, p, ask.account.as_deref()).map_err(|c| (c, None))?;
    let dir = place(&t, ask.dir.as_deref())?;
    if t.picks_dir() {
        name.push_str(&format!("（{}）", home_tilde(&dir)));
    }
    if !template::args_problems(t.tool(), &t.args, &dir).is_ok_and(|p| p.is_empty()) {
        return Err(("bad_args", None));
    }
    if ask.line.is_some() && !t.line_ok() {
        return Err(("bad", None));
    }
    let mut args = t.knob_args(pick.api);
    args.extend(t.args.iter().cloned());
    if let Some(l) = &ask.line {
        args.extend(t.line_args(l));
    }
    Ok(Plan { pick, args, dir, swarm: t.swarm, past: None })
}

/// 接着以前的一个会话（tag：它按这个配对算的编号）：照 `cca resume` 的办法定账号、文件夹和参数（cmd/past.rs）。没说用哪个账号的用它原来的，
/// 原来的用不了的（不在账号表里了、Team 不再分配、认不出是谁的）要手机挑一个
fn of_session(hub: HubKind, p: &[u8], ask: &Ask, tag: &str) -> Result<Plan, No> {
    let miss = |m: Miss| (m.code(), Some(m.text()));
    let broken = |e: crate::py::Fail| {
        e.swallowed();
        ("spawn", None)
    };
    let (cfg, _, _) = ctx().map_err(broken)?; // 各张账号表、对账：Team 刚收走的账号不当还在
    let rows = past::sessions(None).map_err(broken)?;
    let is = |r: &&Dict| {
        let (tool, id) = (r.str("tool").unwrap_or_default(), r.str("id").unwrap_or_default());
        session_tag(p, &tool, &id) == tag
    };
    let old = past::look(rows.iter().find(is).ok_or(("no_record", None))?).map_err(miss)?;
    if old.dir.is_empty() {
        return Err(miss(Miss::NoDir(String::new())));
    }
    let tool: &'static Tool = tools().iter().find(|t| t.kind == old.tool).expect("三种工具里的");
    let picks = template::picks(tool);
    let own = || picks.iter().find(|x| x.key == old.account).map(|x| x.tag(p));
    let account = ask.account.clone().or_else(own).ok_or(("need_account", None))?;
    let pick = pick_account(&picks, hub, p, Some(&account)).map_err(|c| (c, None))?;
    if past::dropped(&cfg).contains(&(tool.name, acct_id(&pick.key, tool))) {
        return Err(("dropped", None)); // 手机上不列它（账号的状态里的 dropped）：列出来以后 Team 才不再分配的
    }
    let (args, _) = past::args(tool, &old.id, &pick.key);
    Ok(Plan { pick, args, dir: old.dir, swarm: None, past: Some(old.id) })
}

/// 照手机说的起会话：每一样都现读、现查（配对表、模板或者以前的会话、账号表、文件夹、参数、这台服务器上的会话数、启动前风控硬冲突）。
fn launch_checked(hub: HubKind, a: &Allowed, ask: &Ask, limited: bool, what: &mut String) -> LaunchOut {
    forget_grants();
    let allowed = |ps: Vec<Peer>| ps.iter().any(|p| p.pid == a.peer.pid);
    match &ask.what {
        What::Template { .. } if !allowed(launch_peers(Some(hub))) => return LaunchOut::Code("denied"),
        What::Session(_) if !allowed(resume_peers(Some(hub))) => return LaunchOut::Said("denied", RESUME_DENIED.into()),
        _ => {}
    }
    if limited {
        return LaunchOut::Code("rate");
    }
    let plan = match &ask.what {
        What::Template { id, digest } => of_template(hub, &a.secret, ask, id, digest, what),
        What::Session(tag) => of_session(hub, &a.secret, ask, tag),
    };
    let plan = match plan {
        Ok(p) => p,
        Err((code, None)) => return LaunchOut::Code(code),
        Err((code, Some(text))) => return LaunchOut::Said(code, text),
    };
    if ask.review {
        let cfg = fs::load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default();
        if crate::cmd::review::reviewer_for(&cfg, plan.pick.tool).is_none() {
            return LaunchOut::Code("no_reviewer");
        }
    }
    let here = local::sessions(false).iter().filter(|s| relay::session_hub(&s.meta.tool, &s.meta.key) == Some(hub)).count();
    if here >= sessions_max(hub) {
        return LaunchOut::Code("busy");
    }
    // 启动前风控预检（官方账号）：命中高危硬冲突时先返回给手机/远端原生弹窗确认
    let mut overridden_args: Option<Vec<String>> = None;
    let mut risk_grants: Vec<String> = Vec::new(); // 同意过的，照 preflight 认的写法
    if let Some(look) = RiskLook::of(&plan) {
        // 几样冲突一样一样地问，手机每次只带回最后选的那一项（`g`）：前面同意过的（prior）写在后一样的授权前面，一起带回来
        let said: Vec<&str> = ask.grant.as_deref().unwrap_or_default().split(',').collect();
        let mut prior = String::new();
        loop {
            match look.decide(&risk_grants) {
                PreflightDecision::Allow { rewritten_args, .. } => {
                    overridden_args = rewritten_args;
                    break;
                }
                PreflightDecision::HardBlock { title, text, how, .. } => {
                    let msg = ops::tidy(&format!("{title}：{text}。{how}"), 240);
                    return LaunchOut::RiskBlock(msg);
                }
                PreflightDecision::Ask { scope, default_pick, title, text, how, choices, .. } => {
                    let grant = |value: &str, scope: &str| {
                        if value == default_pick {
                            format!("risk_conflict:{scope}")
                        } else {
                            format!("risk_conflict.{value}:{scope}")
                        }
                    };
                    let short = wire_scope(&scope);
                    if let Some(c) = choices.iter().find(|c| said.contains(&grant(c.value, &short).as_str())) {
                        let full = grant(c.value, &scope);
                        if !risk_grants.contains(&full) {
                            prior.push_str(&format!("{},", grant(c.value, &short)));
                            risk_grants.push(full);
                            continue;
                        }
                    }
                    let cs =
                        choices.iter().map(|c| (format!("{prior}{}", grant(c.value, &short)), ops::tidy(&c.label, 48))).collect();
                    return LaunchOut::RiskAsk {
                        scope: short,
                        default_pick,
                        title: ops::tidy(&title, 48),
                        text: ops::tidy(&text, 200),
                        how: ops::tidy(&how, 160),
                        choices: cs,
                    };
                }
            }
        }
    }
    let how =
        Start { size: ask.size, review: ask.review, args: overridden_args, grants: risk_grants, job: None, extra: Vec::new() };
    match spawn_session(&plan, new_sid(), how) {
        Ok(sid) => LaunchOut::Sid(sid),
        Err(c) => LaunchOut::Code(c),
    }
}

/// 启动前风控预检要的几样：官方账号的才有（整个关了风控的也没有）。别的设备在不在用只问一次
pub(super) struct RiskLook<'a> {
    plan: &'a Plan,
    val: V,
    online: Option<Dict>,
}

impl RiskLook<'_> {
    pub(super) fn of(plan: &Plan) -> Option<RiskLook<'_>> {
        let (pick, tool) = (&plan.pick, plan.pick.tool);
        let risk = RiskSettings::current();
        if pick.api || risk.env_off {
            return None;
        }
        let val = fs::load_quiet(&tool.table).and_then(|v| v.as_dict()).and_then(|d| d.get(&pick.key)).unwrap_or(V::from(""));
        // 没开启动前检查的不问别的设备在不在用，只看确认过封禁的那一半
        let online = risk.asks(tool).then(|| crate::cmd::risk::sync::fetch_online_view(tool, &pick.key, &val, 3));
        Some(RiskLook { plan, val, online })
    }

    /// 能不能起。grants：同意过的
    pub(super) fn decide(&self, grants: &[String]) -> PreflightDecision {
        let tool = self.plan.pick.tool;
        let dec = evaluate_preflight(&PreflightInput {
            tool,
            mode: if self.plan.swarm.is_some() { "swarm" } else { "cli" },
            key: &self.plan.pick.key,
            val: &self.val,
            fresh_ip: None,
            fresh_cc: None,
            online_view: self.online.as_ref(),
            cwd: &self.plan.dir,
            user_args: &self.plan.args,
            grants: &grants.join(","),
            cmds: false,
        });
        if let PreflightDecision::Allow { mute_repo_to_save: Some(rh), .. } = &dec {
            let _ = crate::cmd::risk::store::add_muted_repo(tool.name, rh);
        }
        dec
    }
}

/// 冲突的范围在线上的写法：摘要的前 8 个十六进制字符。手机带回来的授权只收 160 个字符以内的（`grant_ok`、手机上的 `LaunchAsk.grantOK`），
/// 几样连着问时前面同意过的也在里面，照原样写（账号的目录名、项目的摘要）三样就放不下了
fn wire_scope(scope: &str) -> String {
    sha256_hex(scope)[..8].to_string()
}

/// 用哪个账号起（picks：模板的工具的账号）：手机说了的（a：说明里那个账号的编号，按这个配对算的）要还在、会话还走这台服务器；
/// 没说的（旧版的 App、cca 不认说明里的 accounts）只有一个账号走这台服务器时就用它，几个的话要它挑（`need_account`）
fn pick_account(picks: &[Pick], hub: HubKind, p: &[u8], a: Option<&str>) -> Result<Pick, &'static str> {
    let Some(a) = a else {
        let here: Vec<&Pick> = picks.iter().filter(|x| x.hub == Some(hub)).collect();
        return match here.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err("no_account"),
            _ => Err("need_account"),
        };
    };
    let Some(x) = picks.iter().find(|x| x.tag(p) == a) else { return Err("no_account") };
    if x.hub != Some(hub) {
        return Err("other_hub");
    }
    Ok(x.clone())
}

/// 这台机器走 hub 的会话最多几个：服务器给一台设备的名额减去启动器自己的一个，看服务器的级别（同步 Team 的配置时记下的）
pub(super) fn sessions_max(hub: HubKind) -> usize {
    if crate::cmd::team::server_level(&hub.team()).is_some_and(|l| l >= SESSIONS_LEVEL) {
        SESSIONS_MAX
    } else {
        SESSIONS_MAX_OLD
    }
}

/// 等手机说要什么（LAUNCH、MANAGE 帧，交出是哪一种和内容；别的帧不理：启动器不是会话），最多 ASK_WAIT 秒；断了、分出它的进程
/// 不在了是 None
fn wait_ask(tun: &mut Tunnel, parent: libc::pid_t) -> Option<(u8, Vec<u8>)> {
    let end = monotonic() + ASK_WAIT;
    let mut dec = Decoder::default();
    loop {
        loop {
            match dec.next() {
                Ok(Some((kind @ (local::LAUNCH | local::MANAGE), p))) => return Some((kind, p)),
                Ok(Some(_)) => {}
                Ok(None) => break,
                Err(()) => return None,
            }
        }
        let left = end - monotonic();
        // SAFETY: getppid 没有参数、不会失败
        if left <= 0.0 || unsafe { libc::getppid() } != parent || !tun.tick() || tun.flush().is_err() {
            return None;
        }
        let mut p = libc::pollfd { fd: tun.fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: p 是有效的一项
        unsafe { libc::poll(&mut p, 1, (left * 1000.0).clamp(1.0, 1000.0) as i32) };
        if p.revents != 0 {
            match tun.recv() {
                Ok(Some(data)) => dec.push(&data),
                _ => return None,
            }
        }
    }
}

/// 手机要起的是什么
#[derive(Debug, PartialEq)]
enum What {
    /// 照模板：模板的编号、手机列出来那时候它的摘要
    Template { id: String, digest: String },
    /// 接着以前的一个会话：它按配对算的编号（status.rs 的 `session_tag`）
    Session(String),
}

impl What {
    /// launch.log 里怎么写（模板找到了换成它的名字）
    fn name(&self) -> String {
        match self {
            What::Template { id, .. } => id.clone(),
            What::Session(_) => "续接以前的会话".into(),
        }
    }
}

/// 手机要起的（LAUNCH 的内容：`{"v":1,"t":模板编号,"h":摘要,"c":列,"r":行,"l":开场白,"a":账号的编号,"d":文件夹,"rv":true,"g":风控放行授权}`；
/// l、a、d、rv、g 可以不带）。续接以前的会话时 t、h 换成 `"s":会话的编号`，没有 l、d
#[derive(Debug, PartialEq)]
struct Ask {
    what: What,
    size: Size,
    line: Option<String>,
    /// 用哪个账号（说明里 accounts 的那个编号，16 个小写的十六进制字符；续接时是「账号的状态」里的，一样算）；旧版的 App、cca 不带
    account: Option<String>,
    /// 在哪个文件夹（模板没写的才说：列给它的那个写法，`~/…` 或者绝对路径）
    dir: Option<String>,
    /// 这个会话打开并行评审（说明的 `rv` 里有这个工具的才说）
    review: bool,
    /// 用户在手机/远端弹窗确认后的风控一次性授权（`risk_conflict…`，几样的用 `,` 隔开）：RiskAsk 给它的那一项，原样带回来
    grant: Option<String>,
}

/// 风控一次性授权的样子：`risk_conflict` 开头、1～160 个看得见的 ASCII 字符（server/README.md「启动器」；手机上的 `LaunchAsk.grantOK` 同）
pub(super) fn grant_ok(s: &str) -> bool {
    (1..=160).contains(&s.len()) && s.starts_with("risk_conflict") && s.bytes().all(|b| (0x21..=0x7e).contains(&b))
}

impl Ask {
    fn parse(p: &[u8]) -> Option<Ask> {
        if p.len() > ASK_MAX {
            return None;
        }
        let d = json::loads(std::str::from_utf8(p).ok()?).ok()?.as_dict()?;
        // 缺了哪一项都是看不懂（回 `bad`）：用 `get`（`at` 取不存在的键会崩，手机那头就收不到回话了）
        let int = |k: &str| d.get(k).and_then(|v| v.as_int());
        if int("v") != Some(1) {
            return None;
        }
        let what = match d.get("s") {
            None | Some(V::None) => What::Template {
                id: d.str("t").filter(|t| peers::lower_hex(t, 8))?.to_string(),
                digest: d.str("h").filter(|h| peers::lower_hex(h, 16))?.to_string(),
            },
            // 两样只能说一样；续接不带开场白、在原来的文件夹里
            Some(_) if ["t", "h", "l", "d"].iter().any(|k| d.get(k).is_some_and(|v| !v.is_none())) => return None,
            Some(v) => What::Session(v.as_str().filter(|s| peers::lower_hex(s, 16))?.to_string()),
        };
        let cols = u16::try_from(int("c")?).ok().filter(|c| (20..=500).contains(c))?;
        let rows = u16::try_from(int("r")?).ok().filter(|r| (5..=300).contains(r))?;
        let line = match d.get("l") {
            None | Some(V::None) => None,
            Some(v) => {
                let s = v.as_str()?;
                if s.chars().count() > LINE_MAX || s.chars().any(char::is_control) || s.trim().is_empty() {
                    return None;
                }
                Some(s.to_string())
            }
        };
        let account = match d.get("a") {
            None | Some(V::None) => None,
            Some(v) => Some(v.as_str().filter(|a| peers::lower_hex(a, 16))?.to_string()),
        };
        let dir = match d.get("d") {
            None | Some(V::None) => None,
            Some(v) => {
                let s = v.as_str()?;
                if s.is_empty() || s.len() > dirs::PATH_MAX || clean(s, usize::MAX) != *s {
                    return None;
                }
                Some(s.to_string())
            }
        };
        let review = match d.get("rv") {
            None | Some(V::None) => false,
            Some(v) => v.as_bool()?,
        };
        let grant = match d.get("g") {
            None | Some(V::None) => None,
            Some(v) => Some(v.as_str().filter(|s| grant_ok(s))?.to_string()),
        };
        Some(Ask { what, size: Size { cols, rows }, line, account, dir, review, grant })
    }
}

/// 起会话（sid：给它的编号，`new_sid`）
pub(super) fn spawn_session(plan: &Plan, sid: String, how: Start) -> Result<String, &'static str> {
    let (key, name, tool) = (plan.pick.key.as_str(), plan.pick.name.as_str(), plan.pick.tool);
    // 风控改过参数的（复制好了一份、改成开新对话）照改过的起，不再是接着原来的那个
    let past = plan.past.clone().filter(|_| how.args.is_none());
    let args = how.args.unwrap_or_else(|| plan.args.clone());
    let (mut swarm, mut opts, mut extra) = (None, Vec::new(), how.extra);
    let mut grants: Vec<String> = Vec::new();
    if let Some(sw) = &plan.swarm {
        let Ok(Some((allow, grant))) = crate::cmd::swarm::template_lead(tool, key, &sw.allow, sw.max) else {
            return Err("swarm");
        };
        let id = crate::cmd::swarm::new_id();
        opts = vec!["--allow".into(), allow, "--max".into(), sw.max.to_string(), "--id".into(), id.clone()];
        swarm = Some(local::SwarmTag { id, worker: false, name: String::new() });
        grants.push(grant);
    }
    if how.review {
        opts.push("--review".into());
    }
    grants.extend(how.grants);
    if !grants.is_empty() {
        extra.push(("CCA_GRANT".to_string(), grants.join(",")));
    }
    if let Err((block, _)) = crate::cmd::session::limit::reserve_headless(tool, key, &sid) {
        return Err(match block {
            crate::cmd::session::limit::SessionBlock::AccountFull { .. } => "account_busy",
            crate::cmd::session::limit::SessionBlock::RateLimited { .. } => "rate",
        });
    }
    let up = spawn_headless(Spec {
        sid: sid.clone(),
        tool: tool.name,
        key,
        name,
        dir: &plan.dir,
        args,
        size: how.size,
        env: keep_env(),
        extra,
        swarm,
        opts,
        past,
        job: how.job,
    });
    if up.is_some() {
        crate::cmd::session::limit::confirm_headless(&sid);
    } else {
        crate::cmd::session::limit::cancel_headless(&sid);
    }
    up.ok_or("spawn")
}

/// 续接不了：这台手机现在操作不了那台电脑（`denied` 平常说的是远程启动的开关）
const RESUME_DENIED: &str = "这台手机现在不能操作那台电脑，也就不能续接会话（在那台电脑上运行 cca remote allow 它的名字 control）";

/// 挑的那个文件夹没了（`no_dir` 平常说的是模板写的）
const PICKED_GONE: &str = "选的文件夹在那台机器上没有了：刷新一下再选";

/// 给手机、电脑看的原因（LAUNCHED 的 text；新的 cca、App 照 code 自己说，这句给不认识这个 code 的）
fn fail_text(code: &str) -> &'static str {
    match code {
        "denied" => "这台设备现在不能远程启动会话（在那台机器上运行 cca remote allow 它的名字 launch on）",
        "no_template" => "那台机器上没有这个模板了：刷新一下",
        "changed" => "模板在那台机器上改过了：刷新一下再选",
        "no_account" => "选的账号在那台机器的账号表里没有了：刷新一下再选",
        "need_account" => "要选一个账号才能起：把 App（或者这台设备上的 cca）更新到最新版",
        "dropped" => "Team 不再分配选的这个账号了：先在那台机器上定下删除还是保留（cca team dropped），或者换一个账号",
        "no_dir" => "模板的文件夹在那台机器上没有了",
        "need_dir" => "要选一个项目才能起：把 App（或者这台设备上的 cca）更新到最新版",
        "bad_dir" => "选的文件夹不在那台机器的授权目录里：刷新一下再选",
        "no_roots" => "那台机器上还没有授权目录：先在那台机器上加一个（cca remote dirs add 文件夹）",
        "bad_args" => "模板的参数在那台机器上用不了（启动前的检查过不了）",
        "other_hub" => "选的账号现在走别的 Team 的服务器：到那个 Team 里起",
        "account_busy" => "选的账号在那台机器上开着的会话已经到上限：先结束几个，或者换一个账号",
        "busy" => "那台机器上开着的会话太多了：先结束几个",
        "rate" => "起得太勤了：过一会儿再试",
        "spawn" => "会话没起来（在那台机器上运行 cca remote launcher log 看看）",
        "swarm" => "模板圈给队员的账号在那台机器上都没有了，或者只剩你选的这一个：换一个账号当领队，或者在那台机器上改模板",
        "no_record" => "那台机器上没有这个会话的记录了：刷新一下",
        "no_reviewer" => "那台机器上还没选由谁评审，或者选的账号不在了：在那台机器上重新选，或者关掉「并行评审」再起",
        "risk_blocked" => "没有启动：这个账号或它的出口涉及封号（在那台机器上换个节点，或者撤销封号标记）",
        "risk_confirm" => "启动前发现风险，要确认后才能启动",
        _ => "请求看不懂：更新一下 App",
    }
}

/// launch.log 记一行：什么时候、哪台手机、哪个模板（文件夹是挑的，连同它；续接的只说是续接，不说是哪个会话）、起没起成（不记开场白、参数）
fn log(peer: &str, what: &str, result: &Result<String, &'static str>) {
    let tail = match result {
        Ok(sid) => format!("起了会话 {}", local::short(sid)),
        Err(code) => format!("没起（{code}）"),
    };
    log_line(peer, &format!("{}  {tail}", clean(what, 240)));
}

/// launch.log 记一行 `时间  手机  text`。到 LOG_MAX 换一个文件（launch.log.1）
pub(super) fn log_line(peer: &str, text: &str) {
    let f = file("launch.log");
    if std::fs::metadata(&f).is_ok_and(|m| m.len() > LOG_MAX) {
        let _ = std::fs::rename(&f, format!("{f}.1"));
    }
    let when = strftime_local("%Y-%m-%d %H:%M:%S", time());
    let line = format!("{when}  {}  {text}\n", clean(peer, 40));
    if let Ok(mut fh) = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(&f) {
        let _ = fh.write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ask(j: &str) -> Option<Ask> {
        Ask::parse(j.as_bytes())
    }

    #[test]
    fn asks() {
        let ok = ask(r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24}"#).unwrap();
        assert_eq!(ok.what, What::Template { id: "0123abcd".into(), digest: "0123456789abcdef".into() });
        assert_eq!((ok.size, ok.line), (Size { cols: 80, rows: 24 }, None));
        let old = ask(r#"{"v":1,"s":"00112233aabbccdd","c":80,"r":24,"a":"0011223344556677"}"#).unwrap();
        assert_eq!((old.what, old.account.as_deref()), (What::Session("00112233aabbccdd".into()), Some("0011223344556677")));
        let line = ask(r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":20,"r":300,"l":"看看 README"}"#).unwrap();
        assert_eq!(line.line.as_deref(), Some("看看 README"));
        assert!(ask(r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"l":null}"#).unwrap().line.is_none());
        assert_eq!(ok.account, None, "旧版的 App、cca 不说用哪个账号");
        let who = ask(r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"a":"00112233aabbccdd"}"#).unwrap();
        assert_eq!(who.account.as_deref(), Some("00112233aabbccdd"));
        assert!(ask(r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"a":null}"#).unwrap().account.is_none());
        let dir = |d: &str| ask(&format!(r#"{{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"d":{d}}}"#));
        assert_eq!((ok.dir, dir("null").unwrap().dir), (None, None), "模板写了文件夹的不说");
        assert_eq!(dir(r#""~/项目/a b""#).unwrap().dir.as_deref(), Some("~/项目/a b"));
        let long = format!(r#""/{}""#, "x".repeat(dirs::PATH_MAX));
        for bad in ["7", r#""""#, "\"~/a\u{202e}b\"", r#""~/a\nb""#, long.as_str()] {
            assert!(dir(bad).is_none(), "{bad}");
        }
        assert!(!ok.review, "不说就是不开并行评审");
        for (rv, want) in [("true", true), ("false", false), ("null", false)] {
            let j = format!(r#"{{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"rv":{rv}}}"#);
            assert_eq!(ask(&j).unwrap().review, want, "{rv}");
        }
        for bad in [
            r#"{"v":2,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24}"#,
            r#"{"v":1,"t":"0123ABCD","h":"0123456789abcdef","c":80,"r":24}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcde","c":80,"r":24}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":19,"r":24}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":301}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"l":"  "}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"l":"a\u001b[2J"}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"l":7}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"a":"00112233AABBCCDD"}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"a":"00112233aabbcc"}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"a":7}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"a":"工作"}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"rv":1}"#,
            // 续接：编号的样子不对；又说模板又说会话；带着开场白
            r#"{"v":1,"s":"00112233AABBCCDD","c":80,"r":24}"#,
            r#"{"v":1,"s":7,"c":80,"r":24}"#,
            r#"{"v":1,"s":"00112233aabbccdd","t":"0123abcd","h":"0123456789abcdef","c":80,"r":24}"#,
            r#"{"v":1,"s":"00112233aabbccdd","c":80,"r":24,"l":"看看 README"}"#,
            r#"{"v":1,"s":"00112233aabbccdd","c":80,"r":24,"d":"~/项目"}"#,
            "[]",
            // 缺了哪一项都是看不懂（不能崩：崩了手机那头收不到回话）
            r#"{"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24}"#,
            r#"{"v":1,"h":"0123456789abcdef","c":80,"r":24}"#,
            r#"{"v":1,"t":"0123abcd","c":80,"r":24}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","r":24}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80}"#,
            r#"{"v":"1","t":"0123abcd","h":"0123456789abcdef","c":80,"r":24}"#,
            r#"{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":"80","r":24}"#,
            "{}",
        ] {
            assert!(ask(bad).is_none(), "{bad}");
        }
        let long = format!(r#"{{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"l":"{}"}}"#, "字".repeat(LINE_MAX + 1));
        assert!(ask(&long).is_none());
        let pad = format!(r#"{{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24{}}}"#, " ".repeat(ASK_MAX));
        assert!(ask(&pad).is_none(), "太长");
    }

    #[test]
    fn asking_for_the_projects() {
        assert!(wants_projects(br#"{"v":1,"dirs":true}"#));
        for no in
            ["{}", "[]", "x", r#"{"v":2,"dirs":true}"#, r#"{"v":1,"dirs":1}"#, r#"{"dirs":true}"#, r#"{"v":1,"t":"0123abcd"}"#]
        {
            assert!(!wants_projects(no.as_bytes()), "{no}");
        }
        assert!(ask(r#"{"v":1,"dirs":true}"#).is_none(), "不是要起会话");
    }

    /// 在哪个文件夹起：模板写了的只能是它，没写的要说一个
    #[test]
    fn where_to_start() {
        let t = |dir: &str| Template {
            id: "0123abcd".into(),
            name: "x".into(),
            tool: "claude".into(),
            dir: dir.into(),
            args: Vec::new(),
            at: 1.0,
            model: None,
            effort: None,
            fast: None,
            swarm: None,
        };
        let code = |r: Result<String, No>| r.map_err(|(c, _)| c);
        assert_eq!(code(place(&t("/"), None)), Ok("/".to_string()));
        assert_eq!(code(place(&t("/没有这个"), None)), Err("no_dir"));
        assert_eq!(code(place(&t("/"), Some("/"))), Err("bad"));
        assert_eq!(code(place(&t(""), None)), Err("need_dir"));
        assert_eq!(code(place(&t(""), Some("/usr"))), Err("bad_dir"), "没授权的");
    }

    /// 一样一样问的风险授权：前面同意过的写在后一样的前面，六样全碰上了手机也带得回来（160 个字符以内的才收）
    #[test]
    fn risk_grants_fit_the_phones() {
        let ways = ["risk_conflict", "risk_conflict", "risk_conflict", "risk_conflict", "risk_conflict.mute", "risk_conflict.once"];
        let scopes = ["exit:alice-example-com-1a2b3c:0011223344556677", "xdev", "travel", "deadrepo", "handoff", "pollute"];
        let all: Vec<String> = ways.iter().zip(scopes).map(|(w, s)| format!("{w}:{}", wire_scope(s))).collect();
        let g = all.join(",");
        let j = format!(r#"{{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"g":"{g}"}}"#);
        assert_eq!(ask(&j).expect("收").grant, Some(g));
        for bad in ["", "risk_conflict:美国", "risk_conflict:a b", "router_reload:OpenClash", &"risk_conflict:".repeat(12)] {
            let j = format!(r#"{{"v":1,"t":"0123abcd","h":"0123456789abcdef","c":80,"r":24,"g":"{bad}"}}"#);
            assert!(!grant_ok(bad) && ask(&j).is_none(), "{bad}");
        }
    }

    /// 一台服务器上放得下说明的只有几台：另外打开过远程启动、远程管理的在前，只是能续接的手机排在后面（新配的在前）；只看的、电脑没有打开过的不接
    #[test]
    fn who_the_launcher_serves_first() {
        let hub = HubKind::Team(TeamTag::new(&"a1".repeat(16)).unwrap());
        let peer = |name: &str, web: bool, incoming: peers::Incoming, launch: bool, manage: bool| Peer {
            pid: sha256_hex(name)[..32].to_string(),
            fp: "SHA256:x".into(),
            name: name.into(),
            incoming,
            shown: true,
            at: 1.0,
            web,
            hub,
            launch,
            manage,
        };
        use peers::Incoming::{Control, View};
        let all = vec![
            peer("旧手机", true, Control, false, false),
            peer("能启动的手机", true, Control, true, false),
            peer("只看的手机", true, View, false, false),
            peer("能启动的电脑", false, Control, true, false),
            peer("没打开过的电脑", false, Control, false, false),
            peer("能管理的手机", true, Control, false, true),
            peer("新手机", true, Control, false, false),
        ];
        let names: Vec<String> = in_turn(all).into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["能启动的手机", "能启动的电脑", "能管理的手机", "新手机", "旧手机"]);
    }

    #[test]
    fn rapid_joins_get_rate() {
        let mut g = Gate::new(JOIN_GAP);
        let calm = Busy { soon: false, full: false };
        assert_eq!(g.admit("p1"), calm, "头一次");
        assert_eq!(g.admit("p1"), Busy { soon: true, full: false }, "同一台 3 秒内又来：接上以后回 rate");
        assert_eq!(g.admit("p2"), calm, "别的手机不受影响");
        // 隔得不够的那一次不算：从上一次接上的时候算
        g.joined.insert("p1".into(), monotonic() - JOIN_GAP - 0.1);
        assert_eq!(g.admit("p1"), calm, "隔够了");
        for _ in 0..LAUNCHES_PER_MIN {
            g.launched.push_back(monotonic());
        }
        assert_eq!(g.admit("p3"), Busy { soon: false, full: true }, "一分钟里起成的已经够多了：只管起会话（远程管理照样做）");
        g.launched.iter_mut().for_each(|t| *t -= 61.0);
        assert!(g.admit("p4") == calm && g.launched.is_empty(), "一分钟以前的不算");
    }

    #[test]
    fn tests_may_only_shorten_the_join_gap() {
        let gap = |s: &str| join_gap(Some(s.to_string()));
        assert_eq!((join_gap(None), gap("0.2"), gap("0")), (JOIN_GAP, 0.2, 0.0));
        for bad in ["", "x", "-1", "3", "60", "nan", "inf"] {
            assert_eq!(gap(bad), JOIN_GAP, "{bad}");
        }
        let mut g = Gate::new(0.0);
        assert!(!g.admit("p1").soon && !g.admit("p1").soon, "改成 0：多勤都接");
    }

    #[test]
    fn every_code_has_words() {
        for code in [
            "denied",
            "no_template",
            "changed",
            "no_account",
            "need_account",
            "dropped",
            "no_dir",
            "need_dir",
            "bad_dir",
            "no_roots",
            "bad_args",
            "other_hub",
            "account_busy",
            "busy",
            "rate",
            "spawn",
            "swarm",
            "no_record",
            "no_reviewer",
        ] {
            assert_ne!(fail_text(code), fail_text("bad"), "{code}");
        }
    }

    #[test]
    fn which_account() {
        let claude = crate::core::tool::tools().iter().find(|t| t.name == "claude").unwrap();
        let hub = |b: &str| HubKind::Team(TeamTag::new(&b.repeat(16)).unwrap());
        let (h1, h2) = (hub("a1"), hub("b2"));
        let pick = |key: &str, hub: Option<HubKind>| Pick { tool: claude, key: key.into(), name: key.into(), hub, api: false };
        let all = [pick("alice@example.com", Some(h1)), pick("bob@example.com", Some(h2)), pick("carol@example.com", None)];
        let p = [7u8; 32];
        let tag = |i: usize| all[i].tag(&p);
        let key = |r: Result<Pick, &'static str>| r.map(|x| x.key);
        assert_eq!(key(pick_account(&all, h1, &p, Some(&tag(0)))), Ok("alice@example.com".to_string()));
        assert_eq!(key(pick_account(&all, h1, &p, Some(&tag(1)))), Err("other_hub"), "走别的 Team 的服务器");
        assert_eq!(key(pick_account(&all, h1, &p, Some(&tag(2)))), Err("other_hub"), "不经中转");
        assert_eq!(key(pick_account(&all, h1, &p, Some(&"0".repeat(16)))), Err("no_account"));
        assert_eq!(key(pick_account(&all, h1, &[8u8; 32], Some(&tag(0)))), Err("no_account"), "别的配对算的编号不认");
        // 没说用哪个（旧版的 App、cca）：走这台服务器的只有一个就用它，几个要挑，一个都没有是 no_account
        assert_eq!(key(pick_account(&all, h1, &p, None)), Ok("alice@example.com".to_string()));
        let two = [pick("alice@example.com", Some(h1)), pick("dan@example.com", Some(h1))];
        assert_eq!(key(pick_account(&two, h1, &p, None)), Err("need_account"));
        assert_eq!(key(pick_account(&two, h2, &p, None)), Err("no_account"));
        assert_eq!(key(pick_account(&two, h1, &p, Some(&two[1].tag(&p)))), Ok("dan@example.com".to_string()));
    }

    #[test]
    fn the_agent_plist() {
        let text = plist_text("/Users/a b/.cca/bin/cca").unwrap();
        let p = plist::loads(text.as_bytes()).unwrap();
        assert_eq!(p.get("Label").and_then(P::as_str), Some(LABEL));
        let argv: Vec<&str> = match p.get("ProgramArguments") {
            Some(P::Array(a)) => a.iter().filter_map(P::as_str).collect(),
            _ => Vec::new(),
        };
        assert_eq!(argv, ["/Users/a b/.cca/bin/cca", "remote", "launcher", "serve"]);
        assert_eq!(p.get("KeepAlive").and_then(|k| k.get("SuccessfulExit")), Some(&P::Bool(false)));
        assert_eq!(p.get("AbandonProcessGroup"), Some(&P::Bool(true)));
    }
}
