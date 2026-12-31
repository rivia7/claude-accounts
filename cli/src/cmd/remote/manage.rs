//! 开关和列表：`remote-set on|off`（config.json 的 `remote`）、`remote-list`（这台机器上在宿主里运行的会话，
//! 和配对过的机器上可以接入的会话）。

use super::local::{self, Note, Status};
use super::{far, launch, peers, relay, share};
use crate::cmd::arity;
use crate::cmd::settings::home_tilde;
use crate::core::base::{Lock, RO};
use crate::core::ctx::cfg_save;
use crate::core::model::cfg_load;
use crate::dict;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::time::{strftime_local, time};
use crate::py::{die, exit, R};
use std::io::{self, Read, Write};
use std::time::Duration;

/// config.json 的 `remote` 是 true：之后启动的会话放进宿主里运行（`py env` 的 CFG_REMOTE 告诉 bash）
pub fn remote_on(c: &Dict) -> bool {
    c.get("remote").is_some_and(|v| v.as_bool() == Some(true))
}

/// config.json 的 `remote_inline` 是 true：在终端里启动的会话也用普通屏幕（`inline_screen`）
pub fn inline_on(c: &Dict) -> bool {
    c.get("remote_inline").is_some_and(|v| v.as_bool() == Some(true))
}

/// config.json 的 `remote_lan` 不是 false（默认开）：会话在局域网里开一个端口，同一个网络里配对过的设备直接连过来，不经服务器中转
/// （link.rs）。关掉就不开端口
pub fn lan_on(c: &Dict) -> bool {
    !matches!(c.get("remote_lan"), Some(V::Bool(false)))
}

/// 这次启动的会话用不用普通屏幕（不进备用屏幕：Claude Code 的 `tui`、Codex 的 --no-alt-screen、agy 的 altScreenMode），输出留在
/// 终端自己的滚动历史里：手机上滑动时在手机自己的滚动历史里走，不用等那头一屏屏翻。远程启动的会话（launch.rs 的 `spawn_session` 带着
/// CCA_REMOTE_HOSTED，bash 的 remote_prepare 用完就去掉）一直用；在终端里开的照 config.json 的 `remote_inline`（2026-12-06 用户定的）
pub fn inline_screen() -> bool {
    crate::py::proc::getenv("CCA_REMOTE_HOSTED").is_some_and(|v| !v.is_empty())
        || crate::py::fs::load_quiet(&crate::core::base::CFG).and_then(|c| c.as_dict()).is_some_and(|c| inline_on(&c))
}

/// 这次启动的会话会放进宿主里运行（bash `remote_prepare` 的头一个条件）：`CCA_REMOTE` 不空时照它（1 是，别的不是），
/// 空着照 config.json 的开关。cca 自己带的钩子（hook.rs）照它加不加；在不在终端里这里看不到，不在的话钩子什么都不做
pub fn hooks_on() -> bool {
    match crate::py::proc::getenv("CCA_REMOTE").filter(|v| !v.is_empty()) {
        Some(v) => v == "1",
        None => crate::py::fs::load_quiet(&crate::core::base::CFG).and_then(|c| c.as_dict()).is_some_and(|c| remote_on(&c)),
    }
}

/// `remote-set on|off`：远程会话的开关（config.json 的 `remote`）；`remote-set inline on|off`：在终端里启动的会话也用普通屏幕
/// （`remote_inline`）；`remote-set lan on|off`：局域网里直接连（`remote_lan`，默认开）。和默认一样的那一种把这一项删掉（不留一个
/// 默认值），另一种写进去。读了再写整份 config.json：拿着锁。`remote-set inline|lan status` 只看，打印 on 或 off
pub fn cmd_remote_set(args: &[String]) -> R<()> {
    arity("cmd_remote_set", args, 1, 2)?;
    let usage = "用法：remote-set [inline|lan] on|off";
    let (key, default, word) = match args {
        [w] => ("remote", false, w.as_str()),
        [k, w] if k == "inline" => ("remote_inline", false, w.as_str()),
        [k, w] if k == "lan" => ("remote_lan", true, w.as_str()),
        _ => return die(usage),
    };
    if word == "status" && key != "remote" {
        let c = crate::py::fs::load_quiet(&crate::core::base::CFG).and_then(|c| c.as_dict()).unwrap_or_default();
        let on = if key == "remote_lan" { lan_on(&c) } else { inline_on(&c) };
        crate::out!("{}", if on { "on" } else { "off" });
        return Ok(());
    }
    let on = match word {
        "on" => true,
        "off" => false,
        _ => return die(usage),
    };
    let _lock = Lock::acquire()?;
    let c = cfg_load()?;
    if on == default {
        c.pop(key);
    } else {
        c.set(key, on);
    }
    cfg_save(&c)?;
    super::status::status_kick(); // 手机上那台电脑一栏照新的开关说（remote/status.rs 的 host_of）
    Ok(())
}

/// 列表里的一行：编号的前 8 位、用户起的别名（有才写）、工具、账号、文件夹、几点开始的、现在谁接着、这次花了多少（`hosted_usd`，有才写）；
/// 会话走哪个 Team 的服务器中转时带上它的名字；并行评审有等着定的意见时说一句（`review_tail`）；最后是会话的内容简介（`topic_tail`，有才写）
pub fn row(s: &Status) -> String {
    let team = relay::session_hub(&s.meta.tool, &s.meta.key).map(|k| format!("  「{}」", relay::team_name(k))).unwrap_or_default();
    let cwd = home_tilde(&s.meta.cwd);
    let who = match (s.local, s.viewers) {
        _ if s.busy => "没有回应（可能被挂起了、正忙）".to_string(),
        (true, 0) => "启动它的终端开着".to_string(),
        (true, n) => format!("启动它的终端开着，另有 {n} 处接入"),
        (false, 0) => "没有终端接着".to_string(),
        (false, n) => format!("{n} 处接入"),
    };
    let usd = hosted_usd(s).map(|u| format!("  本次 {}", crate::cmd::cost::fmt::money(u))).unwrap_or_default();
    format!(
        "{}  {}{}  {}  {}  {} 开始  {}{}{}{}{}",
        &s.meta.sid[..8],
        far::alias_head(&s.alias),
        s.meta.tool,
        s.meta.name,
        cwd,
        strftime_local("%m-%d %H:%M", s.meta.since),
        who,
        usd,
        team,
        far::review_tail(s.review.as_ref()),
        topic_tail(&s.topic)
    )
}

/// 这台机器上一个远程会话里的那次运行这次花了多少（状态栏、Codex 的 notify 记下的，记着它在哪个会话里：session.rs 的
/// `cli_marks_usd` 的 hs）；状态栏关着、还没记下、第三方 API 账号的是 None
fn hosted_usd(s: &Status) -> Option<f64> {
    let tool = crate::core::tool::tools().iter().find(|t| t.name == s.meta.tool)?;
    let _u = crate::core::tool::Using::tool(tool);
    crate::cmd::session::cli_marks_usd(&s.meta.key)
        .into_iter()
        .find(|m| m.str("hs").as_deref() == Some(s.meta.sid.as_str()))
        .and_then(|m| m.get("usd")?.as_num())
}

/// `remote-end [--show] [会话编号的前几位]`：结束一个会话，等于关掉它的终端——里面的程序收到 SIGHUP，
/// `END_GRACE` 秒还不退出就被强行结束（宿主做的；这里只是告诉它，等它收场）。这台机器上的经宿主的 socket（只有一个会话时不用写编号）；
/// 这台机器上没有对得上的，再看配对过的机器上的（要写编号；这台机器能操作它、那边的宿主说结束得了：attach.rs 的 `end_far`）。
/// `--show`：只找出是哪一个，打印“编号<TAB>列表里的那一行”（bash 拿去问用户要不要结束）。
/// 退出码照 `remote-attach` 的：64 用法不对或者前缀对上了好几个，65 没有这个会话，66 经服务器没接上，67 结束不了（只让看、
/// 那边的 cca 旧）；1 说了以后它没结束
pub fn cmd_remote_end(args: &[String]) -> R<()> {
    let (mut show, mut prefix) = (false, None);
    for a in args {
        match a.as_str() {
            "--show" if !show => show = true,
            p if prefix.is_none() && !p.is_empty() && p.bytes().all(|b| b.is_ascii_hexdigit()) => {
                prefix = Some(p.to_ascii_lowercase())
            }
            _ => {
                crate::err!("用法：cca remote end [会话编号的前几位]");
                return exit(64);
            }
        }
    }
    let all = local::sessions(!*RO);
    let hit: Vec<&Status> = all.iter().filter(|s| prefix.as_deref().is_none_or(|p| s.meta.sid.starts_with(p))).collect();
    let one = match (hit.as_slice(), &prefix) {
        ([one], _) => *one,
        ([], None) => {
            crate::err!("这台机器上现在没有在会话宿主里运行的会话（别的机器上的会话要写编号：cca remote end 编号）");
            return exit(65);
        }
        // 这台机器上没有：看配对过的机器上的
        ([], Some(p)) => return super::attach::end_far(p, show),
        (many, _) => {
            crate::err!("有 {} 个会话，说一下结束哪个：cca remote end 编号", many.len());
            for s in many {
                crate::err!("  {}", row(s));
            }
            return exit(64);
        }
    };
    if show {
        crate::out!("{}\t{}{}", one.meta.sid, row(one), swarm_tail(one.meta.swarm.as_ref()));
        return Ok(());
    }
    let (dir, sock) = (local::dir(), format!("{}.sock", local::short(&one.meta.sid)));
    let gone = || local::ask_status(&dir, &sock) == local::Asked::Gone;
    let Ok(mut s) = local::connect(&dir, &sock) else {
        return if gone() { Ok(()) } else { die("连不上这个会话的宿主") }; // 刚好自己结束了也算结束了
    };
    // 说完等宿主收场：它退出时这条连接就关了。里面的程序不理 SIGHUP 的话宿主过 END_GRACE 秒强行结束它，再留几秒收场
    let wait = Duration::from_secs_f64(local::END_GRACE + 5.0);
    let told = s.set_write_timeout(Some(Duration::from_secs(2))).and_then(|()| s.write_all(&local::frame(local::END, b"")));
    if told.is_ok() && s.set_read_timeout(Some(Duration::from_millis(200))).is_ok() {
        let (start, mut buf) = (std::time::Instant::now(), [0u8; 4096]);
        while start.elapsed() < wait {
            match s.read(&mut buf) {
                Ok(0) => break, // 连接关了：宿主收场了，也可能是它没收这条连接（接着的已经够多了）
                Ok(_) => {}
                Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => {}
                Err(_) => break, // 连接被重置
            }
        }
    }
    // 连接关了不等于会话结束了：看宿主的 socket 还有没有人听（它收场时先删 socket，再关各条连接）
    let checked = std::time::Instant::now();
    loop {
        if gone() {
            return Ok(());
        }
        if checked.elapsed() >= Duration::from_secs(2) {
            break;
        }
        crate::py::time::sleep(0.1);
    }
    die("这个会话还没结束：宿主没有回应（被挂起了、机器正忙、接着的太多），或者里面的程序结束不掉（cca remote list --local 看它还在不在）")
}

/// 一个进程的父进程（macOS：proc_pidinfo；Linux：/proc/进程号/stat 的第 4 栏）；问不到是 None
fn parent_of(pid: i64) -> Option<i64> {
    #[cfg(target_os = "macos")]
    {
        // SAFETY: info 是够大的一块；proc_pidinfo 只往里写 size 个字节
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
        let got = unsafe {
            libc::proc_pidinfo(pid as i32, libc::PROC_PIDTBSDINFO, 0, (&mut info as *mut libc::proc_bsdinfo).cast(), size)
        };
        (got == size).then_some(i64::from(info.pbi_ppid))
    }
    #[cfg(not(target_os = "macos"))]
    {
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        // 第 2 栏是括号里的命令名（里面可能有空格、括号）：从最后一个右括号往后数
        stat.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()
    }
}

/// `remote-notify [--title 标题] [--subtitle 副标题] [--] 正文…`：从会话里（Claude Code 的钩子）推一条通知给接着这个会话的
/// 别的机器——那边的终端、cca App 弹出来。这个进程往上找到它所在的会话宿主（会话说明里的进程号），在它的 socket 上说一声；
/// 不在哪个会话宿主里（远程会话没开、不是经 cca 启动的）退出码 65，什么都不说（钩子每次都调它，不该在终端上留话）。
/// 推不推得到看那边：只有接着的别的机器收得到，没人接着就没有；这台机器上的不给（钩子自己会弹）
pub fn cmd_remote_notify(args: &[String]) -> R<()> {
    let (mut title, mut subtitle, mut body) = (String::new(), String::new(), Vec::new());
    let mut it = args.iter();
    let mut rest = false;
    while let Some(a) = it.next() {
        match a.as_str() {
            "--title" if !rest => title = it.next().cloned().unwrap_or_default(),
            "--subtitle" if !rest => subtitle = it.next().cloned().unwrap_or_default(),
            "--" if !rest => rest = true,
            _ => body.push(a.clone()),
        }
    }
    let note = Note::new(title, subtitle, body.join(" "));
    let Some(note) = Note::parse(&note.to_json()) else {
        crate::err!("用法：cca remote notify [--title 标题] [--subtitle 副标题] 正文");
        return exit(64);
    };
    let Some(sid) = host_of_me() else { return exit(65) };
    match notify_host(&sid, &note) {
        Ok(_) => Ok(()),
        Err(code) => exit(code),
    }
}

/// 这个进程往上的各层父进程（最近的在前）：最多 64 层，到 1 号进程、问不到为止
pub fn ancestors() -> Vec<i64> {
    ancestors_of(i64::from(std::process::id()))
}

/// pid 这个进程往上的各层父进程（同上；并行评审照它认连上来的是不是自己起的那个工具：review/serve.rs、review/claude.rs）
pub fn ancestors_of(pid: i64) -> Vec<i64> {
    let mut up = Vec::new();
    let mut pid = pid;
    for _ in 0..64 {
        match parent_of(pid) {
            Some(p) if p > 1 => pid = p,
            _ => break,
        }
        up.push(pid);
    }
    up
}

/// 这个进程在哪个会话宿主里：往上一层层找父进程，是哪个会话的宿主（会话说明里的进程号）就是哪个会话的编号；
/// 不在哪个会话宿主里（远程会话没开、不是经 cca 启动的）是 None。套在那个会话里另起的一次 cca（会话里的脚本起的、`CCA_REMOTE=0`：
/// 自己没放进宿主）下面的进程也不算在这个宿主里（`host_in`）：它的通知、内容简介、花了多少都不是外面那个会话的
pub fn host_of_me() -> Option<String> {
    let hosts: std::collections::HashMap<i64, String> =
        local::sessions(false).into_iter().map(|s| (s.meta.pid, s.meta.sid)).collect();
    let host = host_in(&ancestors(), |p| hosts.contains_key(&p), crate::cmd::session::cli_run_live_among)?;
    hosts.get(&host).cloned()
}

/// up（往上的各层父进程，最近的在前）里最近的那个宿主。宿主直接起的那个进程就是这个会话的（它起的工具；远程启动的会话是无头的
/// 宿主起的 cca，cca 再起工具）；再往下的进程里有登记了命令行会话的 cca（`runs`）的，这个进程在套着另起的那一次里：不算
fn host_in(up: &[i64], is_host: impl Fn(i64) -> bool, runs: impl Fn(&[i64]) -> bool) -> Option<i64> {
    let at = up.iter().position(|p| is_host(*p))?;
    let nested = at > 0 && runs(&up[..at - 1]);
    (!nested).then_some(up[at])
}

/// 在会话宿主的 socket 上说一声：推一条通知（`NOTIFY_REQ`）。宿主把它咽下了（回了 `NOTIFIED`：Codex 一轮做完了、停在等你决定上，
/// 到点它推压着的那一条）是 Ok(true)，推了的（旧版的宿主什么都不回）是 Ok(false)。连不上（宿主刚走）是 Err(65)，写不出去是 Err(1)。
/// Codex 的「做完了」宿主要等这一轮的最后一帧，最多压着连接 `DONE_SETTLE`（host.rs）：比这里等回话的 1 秒短
pub fn notify_host(sid: &str, note: &Note) -> Result<bool, i32> {
    let Ok(mut s) = local::connect(&local::dir(), &format!("{}.sock", local::short(sid))) else { return Err(65) };
    let _ = s.set_write_timeout(Some(Duration::from_secs(1)));
    if s.write_all(&local::frame(local::NOTIFY_REQ, &note.req_json())).is_err() {
        return Err(1);
    }
    // 等宿主读完再关（它读到这一帧、再读到头）：不然连接一关，没读的就丢了。它要回的话在关以前
    let _ = s.shutdown(std::net::Shutdown::Write);
    let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
    let mut got = Vec::new();
    let _ = (&mut s).take(64).read_to_end(&mut got);
    Ok(got.first() == Some(&local::NOTIFIED))
}

/// 在会话宿主的 socket 上说这个会话在做什么（`TOPIC_REQ`：内容简介，Codex 的 notify、Antigravity 的状态栏命令说的；空的是没有了）。
/// 宿主不回话，等它读完再关（同 `notify_host`）。连不上（宿主刚走）是 Err(65)，写不出去是 Err(1)
pub fn topic_host(sid: &str, topic: &str) -> Result<(), i32> {
    let Ok(mut s) = local::connect(&local::dir(), &format!("{}.sock", local::short(sid))) else { return Err(65) };
    let _ = s.set_write_timeout(Some(Duration::from_secs(1)));
    if s.write_all(&local::frame(local::TOPIC_REQ, local::topic_text(topic).as_bytes())).is_err() {
        return Err(1);
    }
    let _ = s.shutdown(std::net::Shutdown::Write);
    let _ = s.set_read_timeout(Some(Duration::from_secs(1)));
    let _ = (&mut s).take(64).read_to_end(&mut Vec::new());
    Ok(())
}

/// 列表里一行的最后：会话的内容简介（有才有）
/// `remote-end --show` 那一行后面（bash 拿去问要不要结束）：多账号协作的领队、队员。结束领队就是结束整个协作——它的 `run_account`
/// 收尾时 `py swarm-end` 结束全部队员（被强行结束的话，队员的宿主看到领队的 cca 不在了也自己结束，docs/dev/swarm.md）
pub(super) fn swarm_tail(tag: Option<&local::SwarmTag>) -> String {
    match tag {
        Some(t) if t.worker => format!("  多账号协作的队员 {}：它的 worktree、分支和对话都留着", t.name),
        Some(_) => "  多账号协作的领队：结束它，队员会一起结束（它们的 worktree、分支和对话都留着）".to_string(),
        None => String::new(),
    }
}

pub(super) fn topic_tail(topic: &str) -> String {
    if topic.is_empty() {
        String::new()
    } else {
        format!("  \u{201c}{topic}\u{201d}")
    }
}

/// 没问到服务器的原因归成这几种（给界面 App：PROTOCOL 9.1 的 `errors[].code`）
fn relay_code(f: &relay::Fault) -> &'static str {
    match (f.code, f.error.as_str()) {
        (404, "not_found") => "relay_old",
        (0, _) => "relay_unreachable",
        (403, _) => "relay_denied",
        _ => "relay_error",
    }
}

/// `remote-list --json` 的那一份（PROTOCOL 9.1）：开关、中转用不用得了、这台机器上和配对过的机器上的会话、配对过的机器。
/// 没问到服务器不算失败：原因在 `errors` 里，这台机器上的照给
fn list_doc(near: bool, distant: bool) -> R<Dict> {
    let sessions = List::new();
    let all = peers::load();
    // 配对记在哪台服务器上就问哪台；哪一台没问到，只是它上面的那几个配对这次不知道。共享给这台机器的会话也从这里来
    let seen = if distant { Some(far::fetch_all(&all, true, 8)?) } else { None };
    let live = if near { local::sessions(!*RO) } else { Vec::new() };
    share::tidy(near.then_some(live.as_slice()), seen.as_ref())?;
    if near {
        let given = share::load().given;
        for s in &live {
            // team：这个会话走哪个 Team 的服务器中转（账号是哪个 Team 给的；别的走这台机器的家），没有中转时是 null
            let team = relay::session_hub(&s.meta.tool, &s.meta.key).map_or(V::None, |k| V::from(k.team()));
            let entry = dict! {
                "id" => s.meta.sid.as_str(), "short" => &s.meta.sid[..8], "where" => "local", "peer" => V::None, "machine" => V::None,
                "tool" => s.meta.tool.as_str(), "name" => s.meta.name.as_str(), "cwd" => home_tilde(&s.meta.cwd),
                "since_epoch" => s.meta.since, "viewers" => s.viewers, "local_terminal" => s.local,
                "state" => if s.busy { "busy" } else { "ok" }, "access" => "control", "team" => team
            };
            // usd：这次花了多少（`hosted_usd`；有才写，旧版 cca 没有）
            if let Some(u) = hosted_usd(s) {
                entry.set("usd", crate::cmd::meter::live::round6(u));
            }
            // topic：会话的内容简介（会话的标题；不知道、宿主是旧版的是 null）
            entry.set("topic", topic_v(&s.topic));
            // alias：用户给会话起的别名（没起、宿主是旧版的是 null）；can_rename、can_image：宿主认改名、收图片（旧版的宿主不认）
            entry.set("alias", topic_v(&s.alias));
            entry.set("can_rename", s.rename);
            entry.set("can_image", s.image);
            // can_end：结束得了（`cca remote end`）：这台机器上的总是；别的机器上的看那边的宿主说没说（`far_entry`）
            entry.set("can_end", true);
            // swarm：在哪一次多账号协作里、是领队还是哪个队员；turn：协作的队员这一轮怎么样了（不是队员、旧版的宿主是 null）
            entry.set("swarm", swarm_v(s.meta.swarm.as_ref()));
            entry.set("turn", s.turn.as_ref().map_or(V::None, |t| V::Dict(t.doc())));
            // review：并行评审（谁在评，Codex、Antigravity 的会话还有等着定交不交的意见；没开、宿主是旧版的是 null）：`cca remote review` 定交不交、
            // 让它从头开始
            entry.set("review", review_v(s.review.as_ref()));
            // can_share：共享得了（`cca remote share`：宿主是这一版的、走得了中转）；shares：现在共享给了谁（PROTOCOL 9.7）
            entry.set("can_share", s.share && relay::session_hub(&s.meta.tool, &s.meta.key).is_some());
            let shares = List::new();
            given.iter().filter(|g| g.sid == s.meta.sid).for_each(|g| shares.push(g.row(&s.who)));
            entry.set("shares", shares);
            entry.set("shared", V::None);
            sessions.push(entry);
        }
    }
    let errors = List::new();
    let launchers = List::new();
    if let Some(got) = &seen {
        for f in &got.sessions {
            sessions.push(far_entry(f, &all));
        }
        for l in &got.launchers {
            launchers.push(launcher_entry(l, &all));
        }
        for (_, why, asked) in &got.errors {
            errors.push(dict! { "code" => asked.as_ref().map_or("relay_off", relay_code), "message" => why.as_str() });
        }
    }
    let paired = List::new();
    for p in &all {
        let state = match &seen {
            Some(s) if !s.asked.contains(&p.pid) => "unknown",
            Some(s) if s.known.contains(&p.pid) => "ok",
            Some(_) => "gone",
            None => "unknown",
        };
        // team：这个配对记在哪个 Team 的服务器上（经它看得到的是这个 Team 的账号的会话）。3.6.0 起总是 Team 的编号
        // （维护者那一台上的旧配对读配对表时就不算了）
        paired.push(dict! {
            "id" => p.pid.as_str(), "short" => &p.pid[..8], "name" => p.name.as_str(), "incoming" => p.incoming.word(),
            "shown" => p.shown, "paired_epoch" => p.at, "state" => state, "web" => p.web,
            "team" => p.hub.team(), "launch" => p.launch, "manage" => p.manage, "resume" => p.resumes()
        });
    }
    // 用得了哪几台中转服务器（配对时要选在哪一台上）：各个 Team 的。一台都用不了时 message 是原因（不在哪个 Team 里，或者
    // 加入的第一个 Team 的服务器为什么用不了）
    let hubs = List::new();
    for s in relay::servers()? {
        hubs.push(dict! { "team" => s.kind.team(), "name" => relay::label(s.kind) });
    }
    let relay = if !hubs.is_empty() {
        dict! { "available" => true, "message" => V::None, "hubs" => hubs }
    } else {
        dict! { "available" => false, "message" => relay::no_home_why(), "hubs" => hubs }
    };
    // inline、lan：在终端里启动的会话也用普通屏幕、局域网里直接连这两个开关（4.0.2 起；旧版 cca 没有，App 不显示）
    let c = cfg_load()?;
    Ok(dict! {
        "version" => 1, "kind" => "remote", "generated_epoch" => time(), "enabled" => remote_on(&c), "relay" => relay,
        "sessions" => sessions, "peers" => paired, "errors" => errors, "launcher" => launch::summary(), "peer_launchers" => launchers,
        "inline" => inline_on(&c), "lan" => lan_on(&c)
    })
}

/// 别的机器上的会话、启动器的 `state`（PROTOCOL 9.1）：不在线是 offline；连着服务器、宿主却有一阵没说话了是 busy（服务器给的，
/// 和这台机器上没回应的会话一样）
fn far_state(online: bool, busy: bool) -> &'static str {
    match (online, busy) {
        (false, _) => "offline",
        (true, true) => "busy",
        (true, false) => "ok",
    }
}

/// 别的机器上的一个会话在给界面 App 的文档里的样子（PROTOCOL 9.1 的 `sessions[]`；`remote launch --json` 的 `session` 也是它）
pub(super) fn far_entry(f: &far::Far, all: &[peers::Peer]) -> Dict {
    // 别的机器上的会话是经哪个配对看到的，就是哪个 Team 的服务器上的；Team 里的设备共享的是那个 Team 的，打开链接来的不是这台机器的哪个 Team 的
    let team = match &f.loan {
        None => all.iter().find(|p| p.pid == f.pid).map_or(V::None, |p| V::from(p.hub.team())),
        Some(l) => l.from.as_ref().map_or(V::None, |l| V::from(l.hub.team())),
    };
    // shared：共享给这台机器的（谁共享的、怎么来的、到什么时候：null 是到会话结束）；配对过的机器上的是 null。别的机器上的会话在这里共享不了
    // （can_share）：只有它自己那台共享得出去
    let shared = f.loan.as_ref().map_or(V::None, |l| {
        V::Dict(dict! {
            "id" => f.pid.as_str(), "kind" => if l.from.is_some() { "team" } else { "link" },
            "until_epoch" => l.until.map_or(V::None, V::from)
        })
    });
    dict! {
        "id" => f.sid.as_str(), "short" => &f.sid[..8], "where" => "peer", "peer" => f.pid.as_str(),
        "machine" => f.peer.as_str(), "tool" => f.tool.as_str(), "name" => f.name.as_str(), "host_name" => f.host_name.as_str(),
        "cwd" => f.cwd.as_str(),
        "since_epoch" => if f.since > 0.0 { V::from(f.since) } else { V::None }, "viewers" => f.viewers,
        "local_terminal" => V::None,
        "state" => far_state(f.online, f.busy), "access" => if f.view_only { "view" } else { "control" },
        "team" => team, "topic" => topic_v(&f.topic), "alias" => topic_v(&f.alias), "can_rename" => f.rename,
        "can_image" => f.image, "can_end" => f.end, "swarm" => swarm_v(f.swarm.as_ref()),
        "turn" => f.turn.as_ref().map_or(V::None, |t| V::Dict(t.doc())), "review" => review_v(f.review.as_ref()),
        "can_share" => false, "shares" => List::new(), "shared" => shared
    }
}

/// 并行评审（PROTOCOL 9.1 的 `review`）：交给谁、等着定交不交的一共几条（0 是没有等着的）、前几条（编号、头一行）、谁在评；没开评审是 null
fn review_v(r: Option<&local::Review>) -> V {
    r.map_or(V::None, |r| V::Dict(r.to_dict()))
}

/// 会话在哪一次多账号协作里（PROTOCOL 9.1 的 `swarm`）：编号、领队还是队员、队员的名字（领队的是 null）；不在协作里是 null
fn swarm_v(tag: Option<&local::SwarmTag>) -> V {
    match tag {
        Some(s) => V::Dict(dict! {
            "id" => s.id.as_str(), "role" => if s.worker { "worker" } else { "lead" },
            "name" => if s.worker { V::from(s.name.as_str()) } else { V::None }
        }),
        None => V::None,
    }
}

/// 内容简介、别名在给界面 App 的文档里：没有是 null
fn topic_v(topic: &str) -> V {
    if topic.is_empty() {
        V::None
    } else {
        V::from(topic)
    }
}

/// 别的机器上允许这台机器远程启动的启动器（PROTOCOL 9.1 的 `peer_launchers[]`）：它的模板，`cca remote launch` 用
fn launcher_entry(l: &far::FarLauncher, all: &[peers::Peer]) -> Dict {
    let team = all.iter().find(|p| p.pid == l.pid).map_or(V::None, |p| V::from(p.hub.team()));
    let templates = List::new();
    for t in &l.templates {
        templates.push(dict! {
            "id" => t.id.as_str(), "digest" => t.digest.as_str(), "name" => t.name.as_str(), "tool" => t.tool.as_str(),
            "account" => t.account.as_str(), "host_account" => t.host_account.as_str(), "dir" => t.dir.as_str(),
            // pick：在哪个文件夹启动要挑（4.2.8 起：cca remote projects 问有哪些，起的时候 --dir 说一个），dir 只是给人看的一句话
            "pick" => t.pick, "args" => t.args.as_str(), "line" => t.line,
            // 那台机器上另外设的模型、思考强度、快速模式（3.9.5 起）：没设的、旧版的 cca 写的是 null
            "model" => Some(&*t.model).filter(|m| !m.is_empty()).map_or(V::None, V::from),
            "effort" => Some(&*t.effort).filter(|e| !e.is_empty()).map_or(V::None, V::from),
            "fast" => t.fast.map_or(V::None, V::from),
            // 带着协作的：`{"max":N,"accounts":[{"tool","name"}…]}`，起的会话当领队；没有是 null
            "swarm" => t.swarm.as_ref().map_or(V::None, |sw| {
                let who = List::new();
                for (tool, name) in &sw.accounts {
                    who.push(dict! { "tool" => tool.as_str(), "name" => name.as_str() });
                }
                V::Dict(dict! { "max" => sw.max, "accounts" => V::List(who) })
            })
        });
    }
    // accounts：起会话时能挑的账号（3.7.10 起）；那台机器上的 cca 是旧版（模板用它自己的账号）时是 null
    let accounts = l.accounts.as_ref().map_or(V::None, |list| {
        let rows = List::new();
        for a in list {
            rows.push(dict! {
                "id" => a.id.as_str(), "tool" => a.tool.as_str(), "name" => a.name.as_str(), "host_name" => a.host_name.as_str()
            });
        }
        V::List(rows)
    });
    // reviews：起会话时能打开并行评审的工具，和评审的是哪种工具（4.1.28 起；没选由谁评审的不在里面）；那台机器上的 cca 是旧版时是 null
    let reviews = l.reviews.as_ref().map_or(V::None, |list| {
        let d = Dict::new();
        for (tool, by) in list {
            d.set(tool.as_str(), by.as_str());
        }
        V::Dict(d)
    });
    dict! {
        "id" => l.sid.as_str(), "peer" => l.pid.as_str(), "machine" => l.peer.as_str(),
        "state" => far_state(l.online, l.busy), "team" => team, "more" => l.more, "templates" => templates,
        "accounts" => accounts, "reviews" => reviews
    }
}

/// `remote-list [--local|--far] [--json]`：一行一个会话；一个都没有时什么都不打印。先是这台机器上的（顺手清掉宿主已经不在了的
/// 会话留下的文件，只读时不清），再是配对过的机器上的、共享给这台机器的（要问服务器；不在哪个 Team 里、也没打开过链接就不问，
/// 没问到的原因写到 stderr）。
/// `--local` 只要这台机器上的（不联网），`--far` 只要别的机器上的。`--json`：给界面 App 的一份文档（`list_doc`）
pub fn cmd_remote_list(args: &[String]) -> R<()> {
    let (mut near, mut distant, mut as_json) = (true, true, false);
    for a in args {
        match a.as_str() {
            "--local" if near && distant => distant = false,
            "--far" if near && distant => near = false,
            "--json" if !as_json => as_json = true,
            _ => return die("用法：remote-list [--local|--far] [--json]"),
        }
    }
    if as_json {
        crate::out!("{}", json::dumps(&V::Dict(list_doc(near, distant)?), json::LINE));
        return Ok(());
    }
    if near {
        let live = local::sessions(!*RO);
        share::tidy(Some(&live), None)?;
        let given = share::load().given;
        for s in &live {
            crate::out!("{}{}", row(s), share::tail(&given, &s.meta.sid));
        }
    }
    if !distant {
        return Ok(());
    }
    let all = peers::load();
    let seen = far::fetch_all(&all, true, 8)?;
    share::tidy(None, Some(&seen))?;
    for f in &seen.sessions {
        let hub = match &f.loan {
            None => all.iter().find(|p| p.pid == f.pid).map(|p| p.hub),
            Some(l) => l.from.as_ref().map(|l| l.hub),
        };
        let team = hub.map(|h| format!("  「{}」", relay::team_name(h))).unwrap_or_default();
        crate::out!("{}{team}{}", far::row(f), topic_tail(&f.topic));
    }
    for (_, why, asked) in &seen.errors {
        crate::err!("别的机器上的会话{}：{why}", if asked.is_some() { "没查到" } else { "没查" });
    }
    // 别的机器允许这台机器远程启动的：说一句（一行一个会话的 stdout 不动）
    if !seen.launchers.is_empty() {
        let names: Vec<String> = seen.launchers.iter().map(|l| format!("「{}」", l.peer)).collect();
        crate::err!("{}上能用模板新建会话：cca remote launch 看有哪些模板", names.join("、"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_runs_are_not_in_the_outer_host() {
        // 进程号：宿主 50、60；登记了命令行会话的 cca 20、40；别的是工具、脚本、shell
        let host = |up: &[i64]| host_in(up, |p| p == 50 || p == 60, |below| below.iter().any(|p| *p == 20 || *p == 40));
        assert_eq!(host(&[]), None);
        assert_eq!(host(&[10, 11, 12]), None, "上面没有宿主");
        assert_eq!(host(&[50, 12]), Some(50), "宿主直接起的");
        assert_eq!(host(&[10, 50, 40, 12]), Some(50), "放进宿主的会话：工具起的钩子（起宿主的那个 cca 在宿主上面，不看）");
        assert_eq!(host(&[11, 10, 50, 40]), Some(50), "钩子隔着一层 sh");
        assert_eq!(host(&[10, 40, 50, 1]), Some(50), "远程启动的会话：无头的宿主起 cca，cca 起工具");
        assert_eq!(host(&[10, 20, 30, 31, 50, 40]), None, "会话里的脚本另起了一次 cca（没放进宿主）：它的工具不算外面那个宿主的");
        assert_eq!(host(&[10, 20, 30, 40, 50]), None, "套在远程启动的会话里另起的也一样");
        assert_eq!(host(&[10, 60, 20, 30, 31, 50, 40]), Some(60), "另起的那一次自己放进了宿主：是它自己的宿主");
    }
}
