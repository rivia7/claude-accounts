//! Claude Code 当评审（docs/dev/review.md「Claude Code 当评审」）：给 Codex、agy 的会话评审时请的 Claude 账号。和平时用的一样是交互的
//! 会话（不用打印模式：维护者的规矩），起在伪终端里、没人看：终端的查询这里替它答（fingerprint/sample.rs 的 `Term`），屏幕上最后的字
//! 留着，没评成时照它说原因。
//!
//! - 话怎么交给它：评审的 mod（`reviewer/`，叫 `cca-reviewer`）经 `CCA_REVIEW_JOB` 这个 socket 来领（`/job`，长轮询，带着它的会话 id、
//!   记录在哪），领到了当成用户说的话开一轮；这一轮说完了交回回话（`/done`：说的、为什么停下、用量），用工具时说一声（`/doing`）。
//!   socket 只认头一个连上来的、是自己起的那个 cca 下面的进程（`Pin`）
//! - 限制（`launch_args`：评审的那个 cca 里 `py launch-args` 加的，加不上 bash 不起它）：只许 Bash、读文件、搜文件、改副本、查网页
//!   （官方账号还能用网页搜索）；不问（`dontAsk`：没许的一律不许）；用户、项目的设置都不读（`--setting-sources=`：它们的钩子、
//!   MCP 服务不跑），只有这里给的 `--settings`；命令在沙箱里跑：只写得了副本和它的 TMPDIR（副本的 `.git` 写不了），不联网，登录凭证
//!   读不了。命令怎么写都许，只靠沙箱挡，所以每条跑以前先看一眼自己是不是真的在沙箱里（`before_each`）；沙箱起不来的机器（`sandbox_works`）
//!   只许 Claude Code 自己放行的。打开网页只许几个文档网站上不带参数的地址（mod 核对，`WEB_HOSTS`）。规矩经 `--append-system-prompt` 给

use super::{Desk, AREA};
use crate::cmd::fingerprint::sample::{self, Term};
use crate::cmd::mods::{http, Area};
use crate::cmd::remote::pty;
use crate::core::tool::{claude, fast_model};
use crate::dict;
use crate::py::obj::{Dict, List, V};
use crate::py::proc::{self, getenv, In, Out};
use crate::py::text::sh_quote;
use crate::py::{fs, json, path};
use std::collections::VecDeque;
use std::io::{Read, Write};
use std::os::fd::{AsRawFd, OwnedFd};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::Child;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Condvar, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

/// 评审的 mod：挂的钩子和 register.tsx 里的一样
pub(super) const REVIEWER: Area = Area {
    name: "review",
    files: &[
        (".claude-plugin/plugin.json", include_str!("reviewer/.claude-plugin/plugin.json")),
        ("hooks/hooks.json", include_str!("reviewer/hooks/hooks.json")),
        ("hooks/register.tsx", include_str!("reviewer/hooks/register.tsx")),
    ],
    hooks: &["session.start", "tool.call", "turn.complete"],
};

/// 它能用的工具（`--tools`）：官方账号再加网页搜索（Anthropic 那边搜，结果里没有项目的东西）
const TOOLS: &[&str] = &["Bash", "Read", "Glob", "Grep", "Edit", "Write", "WebFetch"];
const SEARCH: &str = "WebSearch";
/// 一个对话长到多少 token 它才自己压缩（`autoCompactWindow`；窗口没这么大的型号照窗口）：Claude Code 2.1.334 起 100 万窗口的型号默认到
/// 40 万就压缩，mod 报上来的窗口也是 40 万——一个对话用到它的七成（agent.rs 的 `TALK`）是 28 万，就换一个新的了
const COMPACT_AT: i64 = 1_000_000;
/// 每条命令以前先跑的几句（[`before_each`]）：放在评审的 mod 的文件夹里，跟着它删；评审读不到、写不了
const BEFORE: &str = "before.sh";
/// 没在沙箱里的命令不跑，对它说的
const UNBOXED: &str =
    "这条命令没跑：它不在沙箱里，评审的命令只许在沙箱里跑。多半是这台机器上公司统一配的设置让这种命令跑在沙箱外面：\
前面加上「cd . && 」再跑一次，还是不行就换个别的命令，或者用 Read、Grep、Glob";
/// `/job` 最多压着多久（秒，比 mod 的 `POLL_MS` 短）
const HOLD: f64 = 300.0;
/// 读一个请求最多等这么久（秒）
const READ_WAIT: f64 = 5.0;
/// 试沙箱起不起得来最多等这么久（秒）
const PROBE_WAIT: f64 = 5.0;

/// 领话的 socket 在哪（`<编号>.job`，和接收进程的 socket 在同一个目录）
pub(super) fn job_path(id: &str) -> String {
    AREA.side_sock(id, "job")
}

/// 评审的那个 Claude Code 的参数（`py launch-args`，CCA_REVIEWER 是这一份的编号）：评审的 mod、只许它做的那几样、沙箱。
/// 第三方 API 账号的地址、模型、apiKeyHelper 并进同一个 `--settings`（再给一个会把前一个整个顶掉；两边都有的 `env` 并成一份）
pub fn launch_args(key: &str, desk: &Desk) -> Result<Vec<String>, String> {
    let id = getenv("CCA_REVIEWER").unwrap_or_default();
    let bin = getenv("CCA_BIN").unwrap_or_default();
    let m = path::join(&AREA.dir(), &format!("{id}.rmod"));
    REVIEWER.place(&m, &bin)?;
    let (before, boxed) = (path::join(&path::realpath(&m), BEFORE), sandbox_works());
    fs::put(&before, before_each(&desk.tmp, &before, boxed).as_bytes(), 0o600)
        .map_err(|e| format!("写不了 {before}：{}", crate::py::fail::os_error_text(&e)))?;
    let table = fs::load_quiet(&claude().table).and_then(|v| v.as_dict()).unwrap_or_default();
    let api = table.get(key).and_then(|v| v.as_dict());
    let s = settings(desk, api.is_some(), &before, boxed)?;
    if let Some(d) = &api {
        let base = crate::cmd::accounts::api_base_settings(key, d);
        let env = base.dict("env").unwrap_or_default();
        env.update(&s.dict("env").unwrap_or_default());
        base.set("env", env);
        s.update(&base);
    }
    let mut tools = TOOLS.to_vec();
    if api.is_none() {
        tools.push(SEARCH);
    }
    Ok(vec![
        format!("--plugin-dir={m}"),
        "--permission-mode=dontAsk".to_string(),
        "--strict-mcp-config".to_string(),
        "--setting-sources=".to_string(),
        format!("--tools={}", tools.join(",")),
        "--settings".to_string(),
        json::dumps(&V::Dict(s), json::LINE),
    ])
}

/// 每条命令以前先跑的几句（`CLAUDE_ENV_FILE`：Claude Code 自己读了，放在这条命令前面，同一个 shell 里跑，沙箱里的也一样）。me 是它自己在哪。
/// - `$TMPDIR` 换成评审自己的那一个：Claude Code 的沙箱里它总是各个会话共用的 `/tmp/claude-<uid>`，不管起的时候给的是什么
/// - boxed（命令的许可放开了，只靠沙箱挡）：这个文件在沙箱里写不了，写得了就是没在沙箱里，这条不跑。公司统一配的设置里 `excludedCommands`
///   的命令就跑在沙箱外面（几处的名单合在一起，这里去不掉；几条连着写的不算它那一种，所以前面加一句就在沙箱里了），沙箱临时起不来的也是。
///   只是打开，什么都不写进去
fn before_each(tmp: &str, me: &str, boxed: bool) -> String {
    let mut out = format!("export TMPDIR={}\n", sh_quote(tmp));
    if boxed {
        let (me, say) = (sh_quote(me), sh_quote(UNBOXED));
        out.push_str(&format!("if {{ true >> {me}; }} 2>/dev/null; then\n  echo {say} >&2\n  exit 126\nfi\n"));
    }
    out
}

/// Claude Code 的沙箱在这台机器上起得来。起不来时它照样跑命令，只是没有沙箱：这时命令的许可不能放开。macOS 自己带着；Linux 上要有
/// bubblewrap 和 socat，还要真起得来（容器里、Ubuntu 上 AppArmor 不许的，装了也不行）：照它的样子起一次
fn sandbox_works() -> bool {
    cfg!(target_os = "macos") || bwrap_works(&proc::environ())
}

fn bwrap_works(env: &[(String, String)]) -> bool {
    let runs = |argv: &[&str]| {
        let c = proc::Cmd::new(argv).env(env.to_vec()).stdin(In::Null).stdout(Out::Null).stderr(Out::Null).timeout(PROBE_WAIT);
        c.run().is_ok_and(|d| d.rc == 0)
    };
    let bwrap = "bwrap --new-session --die-with-parent --unshare-net --unshare-pid --ro-bind / / --dev /dev --proc /proc -- true";
    runs(&["socat", "-V"]) && runs(&bwrap.split(' ').collect::<Vec<_>>())
}

/// 权限和沙箱。写得了的只有副本、它的 TMPDIR；副本的 `.git`、Claude Code 自己的临时目录（`/tmp/claude-<uid>`：沙箱总许写它，挡住整个
/// 它每条命令都报错）里已经有的、别的会话的东西写不了；登录凭证、`~/.cca` 里不给读的读不了。
///
/// boxed（沙箱起得来）：Bash 整个许了，只靠沙箱挡，沙箱起不来就不启动。只靠它在沙箱里自动放行的话，前面带着变量的（`X=1 cargo test`）、
/// 循环、`source` 这些它照样要问，这里没人答，就都不许了（2026-12-22 一个会话的评审里 54 条不许了 11 条）。对话到 [`COMPACT_AT`] 以前不自己
/// 压缩，不趁闲着压缩、不先写好摘要：换新的对话归 agent.rs 管
fn settings(desk: &Desk, api: bool, before: &str, boxed: bool) -> Result<Dict, String> {
    let root = path::realpath(&crate::core::base::CCA_HOME);
    let home = crate::py::proc::env_or_empty("HOME");
    let bad = |p: &str| p.contains(['(', ')', '*', '?', '[', ']', '{', '}', ',', '"', '\\']) || !p.starts_with('/');
    let write = [desk.work.as_str(), desk.tmp.as_str()];
    if let Some(p) = write.iter().find(|p| bad(p)) {
        return Err(format!("评审写的地方的路径里有规则写不准的字符（{p}）"));
    }
    let mut read_off: Vec<String> = crate::cmd::guard::private_paths(&root);
    read_off.extend(crate::cmd::guard::credential_paths(&home));
    if let Some(p) = read_off.iter().find(|p| bad(p)) {
        return Err(format!("放登录凭证的地方的路径里有规则写不准的字符（{p}）"));
    }
    let git = desk.git();
    let mut write_off = vec![git.clone(), before.to_string()];
    write_off.extend(claude_tmp_dirs());
    let allow = List::from_vec(
        ["Read", "Glob", "Grep", "WebFetch"]
            .iter()
            .map(|s| V::from(*s))
            .chain(write.iter().flat_map(|w| ["Edit", "Write"].map(|t| V::from(format!("{t}(/{w}/**)")))))
            .collect(),
    );
    if boxed {
        allow.push("Bash");
    }
    if !api {
        allow.push(SEARCH);
    }
    let deny = List::new();
    for p in &read_off {
        for t in ["Read", "Edit", "Write"] {
            deny.push(format!("{t}(/{p})"));
            deny.push(format!("{t}(/{p}/**)"));
        }
    }
    for t in ["Edit", "Write"] {
        deny.push(format!("{t}(/{git}/**)"));
    }
    deny.push("Agent");
    let strs = |l: &[String]| List::from_vec(l.iter().map(|s| V::from(s.as_str())).collect());
    Ok(dict! {
        "permissions" => dict! { "allow" => allow, "deny" => deny, "defaultMode" => "dontAsk" },
        "env" => dict! { "CLAUDE_ENV_FILE" => before },
        "autoCompactWindow" => COMPACT_AT, "idleCompaction" => false, "precomputeCompactionEnabled" => false,
        "sandbox" => dict! {
            "enabled" => true, "failIfUnavailable" => boxed, "autoAllowBashIfSandboxed" => true, "allowUnsandboxedCommands" => false,
            "network" => dict! { "allowedDomains" => List::new() },
            "filesystem" => dict! {
                "allowWrite" => List::from_vec(write.iter().map(|w| V::from(*w)).collect()),
                "denyWrite" => strs(&write_off), "denyRead" => strs(&read_off)
            }
        }
    })
}

/// Claude Code 自己的临时目录里已经有的（解开链接以后的路径），和它以后会建的几个：别的会话的临时文件、技能在里面
fn claude_tmp_dirs() -> Vec<String> {
    // SAFETY: getuid 总是成功
    let uid = unsafe { libc::getuid() };
    let base = path::realpath(&format!("/tmp/claude-{uid}"));
    let mut out: Vec<String> = ["s", "bundled-skills"].iter().map(|n| path::join(&base, n)).collect();
    for n in fs::listdir_sorted(&base).unwrap_or_default() {
        let p = path::join(&base, &n);
        if !out.contains(&p) {
            out.push(p);
        }
    }
    out
}

/// 模型、思考强度、快速模式（起的时候定，换的时候带着新的接着这个对话重新起：agent.rs 的 `adopt`）。快速模式开着时别名换成有快速模式的
/// 那一代（tool.rs 的 [`fast_model`]，和远程启动的模板一样）；api：第三方 API 账号没有快速模式，别名指的是它自己的模型，不换
pub(super) fn knob_args(want: &super::Knobs, api: bool) -> Vec<String> {
    let mut out = Vec::new();
    if !want.model.is_empty() {
        let model = if want.fast && !api { fast_model(&want.model) } else { want.model.clone() };
        out.extend(["--model".to_string(), model]);
    }
    if !want.effort.is_empty() {
        out.extend(["--effort".to_string(), want.effort.clone()]);
    }
    if !api {
        out.extend(["--fast-mode".to_string(), if want.fast { "on" } else { "off" }.to_string()]);
    }
    out
}

/// 照这个对话的记录（最后一条 assistant 的用量）它现在用了多少 token；读不到是 None
pub(super) fn context_of(transcript: &str) -> Option<usize> {
    let mut f = std::fs::File::open(transcript).ok()?;
    let len = f.metadata().ok()?.len();
    let from = len.saturating_sub(1 << 20);
    use std::io::Seek;
    f.seek(std::io::SeekFrom::Start(from)).ok()?;
    let mut buf = Vec::new();
    f.read_to_end(&mut buf).ok()?;
    let text = String::from_utf8_lossy(&buf);
    for line in text.lines().rev() {
        let Some(d) = json::loads(line).ok().and_then(|v| v.as_dict()) else { continue };
        if d.str("type").as_deref() != Some("assistant") {
            continue;
        }
        let Some(u) = d.dict("message").and_then(|m| m.dict("usage")) else { continue };
        let n = |k: &str| u.get(k).and_then(|v| v.as_int()).and_then(|n| usize::try_from(n).ok()).unwrap_or(0);
        let all = n("input_tokens") + n("cache_creation_input_tokens") + n("cache_read_input_tokens") + n("output_tokens");
        if all > 0 {
            return Some(all);
        }
    }
    None
}

// --- 评审线程这头 ---------------------------------------------------------------------------------------------------------

/// 要交给 mod 的话：排着队，`/job` 来领
#[derive(Default)]
struct Queue {
    jobs: VecDeque<String>,
    stop: bool,
}

/// 只认头一个连上来的、是自己起的那个进程下面的
struct Pin {
    child: i64,
    peer: Mutex<Option<i32>>,
}

impl Pin {
    fn admits(&self, s: &UnixStream) -> bool {
        let Some(pid) = http::peer_pid(s) else { return false };
        let mut peer = self.peer.lock().unwrap_or_else(|e| e.into_inner());
        match *peer {
            Some(p) => p == pid,
            None if crate::cmd::remote::ancestors_of(i64::from(pid)).contains(&self.child) => {
                *peer = Some(pid);
                true
            }
            None => false,
        }
    }
}

/// 起好的那个 Claude Code：伪终端（另一条线程一直读着、答着查询）、领话的 socket（另一条线程接着连接）
pub(super) struct Pty {
    master: Arc<OwnedFd>,
    term: Arc<Mutex<Term>>,
    queue: Arc<(Mutex<Queue>, Condvar)>,
    stop: Arc<AtomicBool>,
    threads: Vec<JoinHandle<()>>,
    sock: String,
}

impl Pty {
    /// 起它：argv 是整条命令（`cca @账号 -- …`），env 是给它的全部环境，cwd 是副本。mod 说的一句一行交给 lines（`{"method": "hello" |
    /// "doing" | "done", "params": …}`）
    pub(super) fn spawn(
        argv: &[String],
        env: &[(String, String)],
        cwd: &str,
        sock: &str,
        lines: Sender<Vec<u8>>,
    ) -> Result<(Child, Pty), String> {
        let os = |e: std::io::Error| crate::py::fail::os_error_text(&e);
        let _ = std::fs::remove_file(sock);
        let listener = UnixListener::bind(sock).map_err(|e| format!("开不了 {sock}：{}", os(e)))?;
        listener.set_nonblocking(true).map_err(os)?;
        let (master, slave) = pty::open(None, sample::SIZE).map_err(|e| format!("开不了伪终端：{}", os(e)))?;
        let mut c = pty::command(argv, slave).map_err(os)?;
        c.env_clear().envs(env.iter().map(|(k, v)| (k, v))).current_dir(cwd);
        // SAFETY: 子进程里只调 setpriority（它编译、跑测试时让着你正在用的）
        unsafe {
            use std::os::unix::process::CommandExt;
            c.pre_exec(|| {
                libc::setpriority(libc::PRIO_PROCESS, 0, 10);
                Ok(())
            });
        }
        let child = c.spawn().map_err(|e| format!("起不来：{}", os(e)))?;
        let p = Pty {
            master: Arc::new(master),
            term: Arc::new(Mutex::new(Term::new(argv))),
            queue: Arc::new((Mutex::new(Queue::default()), Condvar::new())),
            stop: Arc::new(AtomicBool::new(false)),
            threads: Vec::new(),
            sock: sock.to_string(),
        };
        let pin = Arc::new(Pin { child: i64::from(child.id()), peer: Mutex::new(None) });
        let mut p = p;
        p.threads.push(p.reader());
        p.threads.push(p.server(listener, pin, lines));
        Ok((child, p))
    }

    /// 一直读着伪终端（不读的话它写满了会卡住），查询当场答；它关掉了、要停下了就不读了
    fn reader(&self) -> JoinHandle<()> {
        let (master, term, stop) = (self.master.clone(), self.term.clone(), self.stop.clone());
        std::thread::spawn(move || {
            let fd = master.as_raw_fd();
            while !stop.load(Ordering::Relaxed) {
                sample::wait(fd, 100);
                let mut t = term.lock().unwrap_or_else(|e| e.into_inner());
                let open = sample::pump(fd, &mut t);
                sample::flush(fd, &mut t);
                if !open {
                    return;
                }
            }
        })
    }

    /// 接着连上来的：一个连接一条线程，`/job` 压着等话
    fn server(&self, listener: UnixListener, pin: Arc<Pin>, lines: Sender<Vec<u8>>) -> JoinHandle<()> {
        let (queue, stop) = (self.queue.clone(), self.stop.clone());
        std::thread::spawn(move || {
            while !stop.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((s, _)) => {
                        // 有的系统上接上来的照 listener 是不阻塞的：这一个要阻塞着读写
                        let _ = s.set_nonblocking(false);
                        if !pin.admits(&s) {
                            let mut s = s;
                            let _ = s.write_all(&http::refuse("403 Forbidden"));
                            continue;
                        }
                        let (queue, stop, lines) = (queue.clone(), stop.clone(), lines.clone());
                        std::thread::spawn(move || serve_one(s, &queue, &stop, &lines));
                    }
                    Err(_) => std::thread::sleep(Duration::from_millis(50)),
                }
            }
        })
    }

    /// 交给它一句（排进队，mod 下次来领）：编号、要说的，许打开的网站和页数
    pub(super) fn give(&self, n: u64, text: &str, hosts: &[&str], pages: usize) {
        let job = dict! {
            "n" => n as i64, "text" => text,
            "hosts" => List::from_vec(hosts.iter().map(|h| V::from(*h)).collect()), "pages" => pages as i64
        };
        let (q, cv) = &*self.queue;
        q.lock().unwrap_or_else(|e| e.into_inner()).jobs.push_back(json::dumps(&V::Dict(job), json::LINE));
        cv.notify_all();
    }

    /// 屏幕上最后的几行字
    pub(super) fn tail(&self) -> String {
        self.term.lock().unwrap_or_else(|e| e.into_inner()).tail()
    }

    /// 屏幕上有没有这几句里的一句
    pub(super) fn says(&self, any: &[&str]) -> bool {
        self.term.lock().unwrap_or_else(|e| e.into_inner()).says(any)
    }

    /// 那个要另外付费、额度用完了的框里说的
    pub(super) fn switch_reason(&self) -> Option<String> {
        self.term.lock().unwrap_or_else(|e| e.into_inner()).switch_reason()
    }

    /// 按键（退出时的 Ctrl+C）
    pub(super) fn keys(&self, b: &[u8]) {
        let _ = pty::write_some(self.master.as_raw_fd(), b);
    }

    /// 不再交话：压着的 `/job` 回 stop
    pub(super) fn hang_up(&self) {
        let (q, cv) = &*self.queue;
        q.lock().unwrap_or_else(|e| e.into_inner()).stop = true;
        cv.notify_all();
    }
}

impl Drop for Pty {
    fn drop(&mut self) {
        self.hang_up();
        self.stop.store(true, Ordering::Relaxed);
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
        let _ = std::fs::remove_file(&self.sock);
    }
}

/// 一个连接上的一个请求
fn serve_one(mut s: UnixStream, queue: &(Mutex<Queue>, Condvar), stop: &AtomicBool, lines: &Sender<Vec<u8>>) {
    let _ = s.set_read_timeout(Some(Duration::from_secs_f64(READ_WAIT)));
    let until = Instant::now() + Duration::from_secs_f64(READ_WAIT);
    let (mut got, mut buf) = (Vec::new(), [0u8; 65536]);
    let req = loop {
        match http::take_request(&mut got) {
            Ok(Some(r)) => break r,
            Ok(None) if Instant::now() < until => match s.read(&mut buf) {
                Ok(0) | Err(_) => return,
                Ok(n) => got.extend_from_slice(&buf[..n]),
            },
            _ => {
                let _ = s.write_all(&http::refuse("400 Bad Request"));
                return;
            }
        }
    };
    let body = json::loads(&String::from_utf8_lossy(&req.body)).ok().and_then(|v| v.as_dict()).unwrap_or_default();
    let say = |method: &str| {
        let line = json::dumps(&V::Dict(dict! { "method" => method, "params" => body.clone() }), json::LINE);
        let _ = lines.send(line.into_bytes());
    };
    // 一个连接只答一个请求：说明白，mod 那头别留着它发下一个（不然交回回话的那一下可能落在已经关掉的连接上）
    let reply = |s: &mut UnixStream, text: &str| {
        let head = format!(
            "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
            text.len()
        );
        s.write_all(&[head.as_bytes(), text.as_bytes()].concat()).is_ok()
    };
    match (req.method.as_str(), req.target.as_str()) {
        ("POST", "/job") => {
            say("hello");
            let (q, cv) = queue;
            let until = Instant::now() + Duration::from_secs_f64(HOLD);
            let mut g = q.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if g.stop || stop.load(Ordering::Relaxed) {
                    drop(g);
                    reply(&mut s, "{\"stop\": true}");
                    return;
                }
                if let Some(job) = g.jobs.pop_front() {
                    drop(g);
                    // 没交出去（它那头等不及断开了）：放回去，下次来领
                    if !reply(&mut s, &job) {
                        let (q, cv) = queue;
                        q.lock().unwrap_or_else(|e| e.into_inner()).jobs.push_front(job);
                        cv.notify_all();
                    }
                    return;
                }
                let left = until.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    drop(g);
                    reply(&mut s, "{}");
                    return;
                }
                g = cv.wait_timeout(g, left.min(Duration::from_millis(500))).unwrap_or_else(|e| e.into_inner()).0;
            }
        }
        ("POST", "/doing") => {
            say("doing");
            reply(&mut s, "{}");
        }
        ("POST", "/done") => {
            say("done");
            reply(&mut s, "{}");
        }
        _ => {
            let _ = s.write_all(&http::refuse("404 Not Found"));
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::cmd::review::Knobs;

    /// 模型、强度、快速模式的参数；第三方 API 账号不给快速模式
    #[test]
    fn knobs_into_flags() {
        let k = Knobs { model: "opus".into(), effort: "high".into(), fast: true, chosen: false };
        assert_eq!(knob_args(&k, false), ["--model", &fast_model("opus"), "--effort", "high", "--fast-mode", "on"]);
        assert_eq!(knob_args(&k, true), ["--model", "opus", "--effort", "high"]);
        let slow = Knobs { fast: false, ..k };
        assert_eq!(knob_args(&slow, false), ["--model", "opus", "--effort", "high", "--fast-mode", "off"]);
        assert_eq!(knob_args(&Knobs::default(), true), Vec::<String>::new());
        assert_eq!(knob_args(&Knobs::default(), false), ["--fast-mode", "off"]);
    }

    /// 每条命令以前先跑的几句：`$TMPDIR` 是评审自己的；只靠沙箱挡的时候，写得了它自己（没在沙箱里）的那条不跑、说清楚。沙箱里写不了它的
    /// 照样跑。Claude Code 用用户的 shell 跑命令：几种都试
    #[test]
    fn commands_run_only_in_the_sandbox() {
        let d = std::env::temp_dir().join(format!("cca-review-before-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let here = |name: &str| d.join(name).to_string_lossy().into_owned();
        let (tmp, me, off) = (here("it's 临时"), here("it's me.sh"), here("没有/me.sh"));
        std::fs::write(&me, "x").unwrap();
        let shells = ["/bin/sh", "/bin/bash", "/bin/zsh"].into_iter().filter(|s| std::path::Path::new(s).exists());
        for sh in shells {
            let run = |me: &str, boxed: bool| {
                let text = before_each(&tmp, me, boxed) + "printf %s \"$TMPDIR\"";
                let o = std::process::Command::new(sh).args(["-c", &text]).output().unwrap();
                let s = |b: &[u8]| String::from_utf8_lossy(b).into_owned();
                (o.status.code(), s(&o.stdout), s(&o.stderr))
            };
            assert_eq!(run(&me, true), (Some(126), String::new(), format!("{UNBOXED}\n")), "{sh}：没在沙箱里");
            assert_eq!(run(&off, true), (Some(0), tmp.clone(), String::new()), "{sh}：在沙箱里");
            assert_eq!(run(&me, false), (Some(0), tmp.clone(), String::new()), "{sh}：没有沙箱的机器");
        }
        assert_eq!(std::fs::read_to_string(&me).unwrap(), "x", "只是打开，没写进去");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// 用了多少照最后一条 assistant 的用量
    #[test]
    fn context_from_the_record() {
        let d = std::env::temp_dir().join(format!("cca-review-ctx-{}", std::process::id()));
        let f = d.to_string_lossy().into_owned();
        let lines = [
            r#"{"type":"user","message":{"role":"user","content":"x"}}"#,
            r#"{"type":"assistant","message":{"usage":{"input_tokens":10,"cache_read_input_tokens":1000,"cache_creation_input_tokens":5,"output_tokens":7}}}"#,
            r#"{"type":"system","subtype":"turn_duration"}"#,
        ];
        std::fs::write(&f, lines.join("\n")).unwrap();
        assert_eq!(context_of(&f), Some(1022));
        std::fs::write(&f, lines[0]).unwrap();
        assert_eq!(context_of(&f), None);
        let _ = std::fs::remove_file(&f);
        assert_eq!(context_of(&f), None);
    }
}
