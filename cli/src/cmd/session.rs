//! 命令行会话登记、并发与频率限流、进程扫描、资料目录、运行记录（`lstart_epoch` 到 `gui_procs`）：private-profile、
//! browser-profile、runtime-record、session-check、session-open。
//!
//! 这一块的子命令都移植了。

pub mod exit_match;
pub mod limit;

use super::link::private_file;
use super::presence::presence_wake;
use super::table::need;
use super::{arg, arity, Cmd};
use crate::core::base::{Lock, CCA_HOME};
use crate::core::ctx::ctx;
use crate::core::model::*;
use crate::core::tool::{t, tools, Kind};
use crate::py::fs::{self, load_json, load_quiet, save_json};
use crate::py::obj::{repr_str, Dict, List, V};
use crate::py::path;
use crate::py::plist::{self, P};
use crate::py::proc::{env_set, environ, getenv, Cmd as Proc, In, Out};
use crate::py::re::{escape, Re};
use crate::py::text;
use crate::py::time::{strptime_local, time};
use crate::py::{die, Fail, R};
use crate::{dict, err, out, re};
use std::collections::{HashMap, HashSet};
use std::os::unix::fs::MetadataExt;

/// 这个模块移植好的子命令
pub const CMDS: &[Cmd] = &[
    Cmd::all("private-profile", cmd_private_profile),
    Cmd::all("browser-profile", cmd_browser_profile),
    Cmd::all("runtime-record", cmd_runtime_record),
    Cmd::all("exit-tz", cmd_exit_tz),
    Cmd::all("exit-match", exit_match::cmd_exit_match),
    Cmd::all("session-check", cmd_session_check),
    Cmd::all("session-open", cmd_session_open),
    Cmd::all("session-limits", limit::cmd_session_limits),
];

/// 工具的 state（`Tool::state`）里关掉了「时区跟出口」的账号：账号目录名（`acct_id`，改别名不变）的列表。不在里面的都开着（默认开）
const TZ_OFF: &str = "exit_tz_off";

/// config.json 里的这一项（true）：已有的账号已经记进各工具的 exit_tz_off 了（`exit_tz_old_off`，只做一次）
const TZ_OLD_OFF: &str = "exit_tz_old_off";

/// 这个账号的 Chrome、桌面 App 的时区跟不跟出口（默认跟；第三方 API 账号没有账号专属的浏览器和 App，照样记着开关）
pub fn exit_tz_on(c: &Dict, key: &str) -> bool {
    exit_tz_of(t(), c, key)
}

/// `exit_tz_on`，工具由调用方给（_gui state 三种工具一起出）
pub fn exit_tz_of(tool: &crate::core::tool::Tool, c: &Dict, key: &str) -> bool {
    let id = acct_id(key, tool);
    !tool.state(c, false).list(TZ_OFF).is_some_and(|l| l.has_str(&id))
}

/// 时区跟出口只给新加的账号默认开（3.9.12 起，2026-12-04 维护者定的：已有的账号不用跟着出口改时区）。还没做过的 config.json
/// （没有 exit_tz_old_off）把各工具账号表里已有的官方账号记进各自的 exit_tz_off，只做一次：之后加进来的照旧默认开，用户自己
/// 打开的也不会再被关掉。每条命令开头对账时调（ctx.rs 的 reconcile_all，在照 Team 的配置加账号之前：这一次才加进来的算新的）；
/// 只读（CCA_RO）时只改内存里的那一份，界面上看到的和之后真的记下的一样。只在 macOS 上做（Linux 上没有账号专属的浏览器和 App）
pub fn exit_tz_old_off(c: &Dict) {
    if !cfg!(target_os = "macos") || c.has(TZ_OLD_OFF) {
        return;
    }
    for tool in tools() {
        let Some(table) = tool.tab() else { continue };
        let ids: Vec<String> = table.items().into_iter().filter(|(_, v)| !is_api(v)).map(|(k, _)| acct_id(&k, tool)).collect();
        if ids.is_empty() {
            continue;
        }
        let st = tool.state(c, true);
        let off = st.list(TZ_OFF).unwrap_or_default();
        for id in &ids {
            if !off.has_str(id) {
                off.push(id.as_str());
            }
        }
        st.set(TZ_OFF, off);
    }
    c.set(TZ_OLD_OFF, true);
}

/// 出口检测拿到的 ip.net.coffee iprisk（JSON）里的时区：IANA 的名字、这台机器的时区库里有它才算，不然 None
pub fn risk_tz(risk: &str) -> Option<String> {
    let d = crate::py::json::loads(risk).ok()?.as_dict()?;
    let tz = d.str("timezone")?.to_string();
    valid_tz(&tz).then_some(tz)
}

/// IANA 时区名（`Area/Location`，最多三段，`UTC` 这类一段的也行），并且 /usr/share/zoneinfo 里有它（交给 TZ 前先核对，
/// 写错的 TZ 会让 Chrome 悄悄退回 UTC）
pub fn valid_tz(tz: &str) -> bool {
    re!(r"[A-Za-z][A-Za-z0-9_+\-]*(?:/[A-Za-z0-9_+\-]+){0,2}").fullmatch(tz).is_some()
        && !tz.split('/').any(|p| p == "." || p == "..")
        && path::isfile(&path::join("/usr/share/zoneinfo", tz))
}

/// `exit-tz pick <iprisk 的 JSON>`：打印出口的时区，拿不到、不认识时退出码 1、什么都不打。
/// `exit-tz set <账号> on|off`：改开关（拿着锁读了再写整份 config.json；开着是默认，on 从列表里去掉），打印改完的样子（on / off）。
/// `exit-tz status <账号>`：只看
pub fn cmd_exit_tz(args: &[String]) -> R<()> {
    arity("cmd_exit_tz", args, 2, 3)?;
    match (args[0].as_str(), args.len()) {
        ("pick", 2) => match risk_tz(&args[1]) {
            Some(tz) => {
                out!("{tz}");
                Ok(())
            }
            None => crate::py::exit(1),
        },
        ("status", 2) => {
            let (c, table, _) = ctx()?;
            need(&table, &args[1])?;
            out!("{}", if exit_tz_on(&c, &args[1]) { "on" } else { "off" });
            Ok(())
        }
        ("set", 3) if matches!(args[2].as_str(), "on" | "off") => {
            let _lock = Lock::acquire()?;
            let (_, table, _) = ctx()?;
            need(&table, &args[1])?;
            let c = crate::core::model::cfg_load()?;
            let st = t().state(&c, true);
            let id = acct_id(&args[1], t());
            let list = st.list(TZ_OFF).unwrap_or_default();
            let kept: Vec<V> = list.items().into_iter().filter(|v| v.as_str() != Some(id.as_str())).collect();
            let list = List::from_vec(kept);
            if args[2] == "off" {
                list.push(id.as_str());
            }
            if list.is_empty() {
                st.pop(TZ_OFF);
            } else {
                st.set(TZ_OFF, list);
            }
            exit_match::forget(&st, &id); // 改过开关：对不上的重新问
            crate::core::ctx::cfg_save(&c)?;
            super::remote::status_kick(); // 手机上账号那一页照新的开关说（remote/status.rs 的 row_of）
            out!("{}", args[2]);
            Ok(())
        }
        _ => die("用法：exit-tz pick <iprisk> | set <账号> on|off | status <账号>"),
    }
}

/// 进程的环境里的 TZ（`ps -E`：同一个用户的进程才看得到环境，跟在命令行后面）：没有 TZ 是空的；读不到这个进程的环境时是 None。
/// 真的 Chrome 就读不到（2026-12-04 实测 Chrome 159、macOS 27：`ps -E` 只给命令行，一个环境变量都没有；`open --env TZ=…` 照样
/// 交到了它手上，页面里的 `Intl` 就是那个时区），Claude App、ChatGPT App 读得到。command 是同一个进程不带 -E 时的那一行。
/// 只取 TZ，环境里别的不读不记
fn proc_tz(pid: i64, command: &str) -> Option<String> {
    let pid_text = pid.to_string();
    let rows = ps_rows(&["-E", "-ww", "-o", "pid=,command=", "-p", &pid_text], 5.0, None);
    let line = rows.into_iter().find(|(p, _)| *p == pid).map_or(String::new(), |(_, s)| s);
    // 命令行后面什么都没接：读不到（不是没有 TZ：图形界面的程序总有 HOME、PATH 这些）
    if line.is_empty() || line == command {
        return None;
    }
    // 环境接在命令行后面：取最后一个 TZ=（命令行里的网址不带空格，不会冒出「 TZ=」）
    Some(Re::new(r"(?:^|\s)TZ=(\S*)").findall(&line).last().map_or(String::new(), |m| m.to_string()))
}

/// ps 的 lstart（C 语言环境的写法：Sat Nov  7 12:08:55 2026，本地时间）换成时间戳；读不懂返回 0
pub fn lstart_epoch(s: &str) -> i64 {
    strptime_local(&text::split_ws(s).join(" "), "%a %b %d %H:%M:%S %Y").map_or(0, |t| t as i64)
}

/// 跑一次 ps（args 里第一列是 pid），返回 [(pid, 其余)]；ps 跑不了就是 []
pub fn ps_rows(args: &[&str], timeout: f64, env: Option<Vec<(String, String)>>) -> Vec<(i64, String)> {
    let mut cmd = Proc::new(["ps"].iter().chain(args)).stdin(In::Null).stdout(Out::Capture).stderr(Out::Null).timeout(timeout);
    if let Some(env) = env {
        cmd = cmd.env(env);
    }
    let Ok(done) = cmd.run() else { return Vec::new() };
    let mut rows = Vec::new();
    for l in text::splitlines(&done.out()) {
        let (pid, _, rest) = text::partition(text::strip(l), " ");
        if text::isdigit(pid) {
            if let Some(pid) = text::to_int(pid) {
                rows.push((pid, rest.to_string()));
            }
        }
    }
    rows
}

/// 一个进程：父进程、终端、CPU 秒数、启动时间戳、命令行
#[derive(Debug, Clone, PartialEq)]
pub struct ProcInfo {
    pub ppid: i64,
    pub tty: String,
    pub cpu: f64,
    pub start: i64,
    pub cmd: String,
}

/// Linux：从 /proc 读进程 [(pid, …)]（busybox 的 ps 不认 -p、-x、lstart；GNU 的 ps 也不用，两边一个算法）。pids 不给就是全部
/// 进程，已经没有的不在结果里。不是 Linux 时是 None（照常问 ps）。启动时间是开机时刻（/proc/stat 的 btime）加上 stat 里的
/// starttime，和 ps 的 lstart 一样只到秒；终端照 ps 的写法（pts/3、tty1），没有是 ?
pub fn proc_scan(pids: Option<&[i64]>) -> Option<Vec<(i64, ProcInfo)>> {
    if !cfg!(target_os = "linux") {
        return None;
    }
    // SAFETY: sysconf 只读系统的一个常数
    let tck = unsafe { libc::sysconf(libc::_SC_CLK_TCK) };
    proc_scan_at("/proc", pids, if tck > 0 { tck as f64 } else { 100.0 })
}

/// `proc_scan` 的做法；root 是 /proc（测试里是照它的样子摆的目录）
fn proc_scan_at(root: &str, pids: Option<&[i64]>, tck: f64) -> Option<Vec<(i64, ProcInfo)>> {
    let stat = std::fs::read(path::join(root, "stat")).ok()?;
    let boot = match stat.split_inclusive(|b| *b == b'\n').find(|l| l.starts_with(b"btime ")) {
        // int(l.split()[1])：不是数字是 ValueError → None
        Some(l) => Some(text::to_int(text::split_ws(&String::from_utf8_lossy(l)).get(1)?)?),
        None => None,
    };
    let all: Vec<i64>;
    let pids = match pids {
        Some(p) => p,
        None => {
            all = std::fs::read_dir(root)
                .ok()?
                .filter_map(|e| e.ok()?.file_name().into_string().ok())
                .filter(|n| text::isdigit(n))
                .map(|n| text::to_int(&n))
                .collect::<Option<_>>()?;
            &all
        }
    };
    let boot = boot?;
    let mut out: Vec<(i64, ProcInfo)> = Vec::new();
    for pid in pids {
        // 读不到是刚退出
        let (Ok(st), Ok(cmd)) = (std::fs::read(format!("{root}/{pid}/stat")), std::fs::read(format!("{root}/{pid}/cmdline")))
        else {
            continue;
        };
        let st = String::from_utf8_lossy(&st).into_owned();
        let cmd: Vec<u8> = cmd.iter().map(|b| if *b == 0 { b' ' } else { *b }).collect();
        let cmd = text::strip(&String::from_utf8_lossy(&cmd)).to_string();
        // 进程名在括号里，里面可能有空格和括号
        let rest = match st.rfind(')') {
            Some(i) => st.get(i + 2..).unwrap_or(""),
            None => text::skip(&st, 1),
        };
        let f = text::split_ws(rest);
        let int = |i: usize| f.get(i).and_then(|s| text::to_int(s));
        let (Some(ppid), Some(nr), Some(utime), Some(stime), Some(start)) = (int(1), int(4), int(11), int(12), int(19)) else {
            continue;
        };
        let (major, minor) = ((nr >> 8) & 0xfff, (nr & 0xff) | ((nr >> 12) & 0xfff00));
        let tty = if (136..=143).contains(&major) {
            format!("pts/{}", (major - 136) * 256 + minor)
        } else if major == 4 && 0 < minor && minor < 64 {
            format!("tty{minor}")
        } else {
            "?".to_string()
        };
        let info = ProcInfo { ppid, tty, cpu: (utime + stime) as f64 / tck, start: (boot as f64 + start as f64 / tck) as i64, cmd };
        match out.iter_mut().find(|(p, _)| p == pid) {
            Some(slot) => slot.1 = info,
            None => out.push((*pid, info)),
        }
    }
    Some(out)
}

/// {进程号: 启动时间戳}（一次 ps -p；Linux 上读 /proc）；已经没有的进程不在里面。lstart 的写法随 locale 变，固定成 C
pub fn proc_starts(pids: &[i64]) -> HashMap<i64, i64> {
    let mut pids: Vec<i64> = pids.iter().copied().filter(|p| *p > 0).collect();
    pids.sort_unstable();
    pids.dedup();
    if pids.is_empty() {
        return HashMap::new();
    }
    if let Some(lx) = proc_scan(Some(&pids)) {
        return lx.into_iter().map(|(pid, p)| (pid, p.start)).collect();
    }
    let list = pids.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(",");
    ps_lstart(&list).into_iter().map(|(pid, s)| (pid, lstart_epoch(&s))).filter(|(_, t)| *t != 0).collect()
}

/// `ps -o pid=,lstart= -p 进程号,…`，环境里把 LC_ALL、LANG 固定成 C
pub fn ps_lstart(pids: &str) -> Vec<(i64, String)> {
    let mut env = environ();
    env_set(&mut env, "LC_ALL", "C");
    env_set(&mut env, "LANG", "C");
    ps_rows(&["-o", "pid=,lstart=", "-p", pids], 5.0, Some(env))
}

pub fn profile_path(key: &str, kind: &str) -> R<String> {
    if !matches!(kind, "app" | "browser") {
        return die("未知客户端资料类型");
    }
    let account = adir(key);
    let p = path::join(&account, if kind == "app" { "desktop" } else { "chrome" });
    if path::islink(&account) || path::islink(&p) {
        return die(format!("客户端资料目录不能是符号链接：{p}"));
    }
    fs::makedirs_mode(&p, 0o700)?;
    fs::chmod(&p, 0o700)?;
    Ok(path::realpath(&p))
}

pub fn cmd_private_profile(args: &[String]) -> R<()> {
    arity("cmd_private_profile", args, 2, 2)?;
    let _lock = Lock::acquire()?;
    out!("{}", profile_path(&args[0], &args[1])?);
    Ok(())
}

/// Chrome 关闭时写账号专属偏好；运行时只检查，避免和 Chrome 的原子保存竞争
pub fn browser_profile(key: &str, prepare: bool) -> R<()> {
    let root = profile_path(key, "browser")?;
    let mut names = vec!["Default".to_string()];
    for name in fs::listdir_sorted(&root)? {
        if path::isfile(&path::join_all(&[&root, &name, "Preferences"])) && !names.contains(&name) {
            names.push(name);
        }
    }
    names.sort();
    for name in &names {
        let folder = path::join(&root, name);
        let p = path::join(&folder, "Preferences");
        if path::islink(&folder) || !private_file(&p) {
            return die(format!("浏览器偏好不能通过链接共享：{p}"));
        }
        // 还没有偏好文件：新建的资料（第一次打开、导入时建的），先写进去关掉 Chrome 自己的登录这几项（browser.rs 的 fresh_prefs）
        let fresh = !path::lexists(&p);
        let data = load_json(&p)?.unwrap_or_else(|| V::Dict(Dict::new()));
        let Some(data) = data.as_dict().filter(|d| d.get("webrtc").is_none_or(|w| w.is_dict())) else {
            return die(format!("无法读取浏览器 WebRTC 偏好：{p}"));
        };
        let webrtc = data.setdefault("webrtc", Dict::new()).as_dict().expect("上面核对过是字典");
        let wanted = [
            ("ip_handling_policy", V::from("disable_non_proxied_udp")),
            ("ip_handling_url", V::List(List::new())),
            ("local_ips_allowed_urls", V::List(List::new())),
        ];
        if prepare {
            fs::makedirs_mode(&folder, 0o700)?;
            for (k, v) in wanted {
                webrtc.set(k, v);
            }
            if fresh {
                super::browser::fresh_prefs(&data);
            }
            save_json(&p, &V::Dict(data), Some(0o600), false)?;
        } else if wanted.iter().any(|(k, v)| !webrtc.get(k).unwrap_or(V::None).py_eq(v)) {
            return die("浏览器 WebRTC 偏好已变化或有 URL 例外，请退出该账号的 Chrome 后重开");
        }
    }
    if prepare {
        // 这份资料的记录（编号、在哪台设备上建的）：第一次打开时定下（browser.rs）
        super::browser::ensure_record(key)?;
    }
    Ok(())
}

/// 这台 Mac 的时区（/etc/localtime 指着哪个）；读不到、不认识的是空的。测试的沙箱里照 `CCA_LOCALTIME` 指的那个链接，在哪台机器上跑都一样
fn system_local_tz() -> String {
    let link = getenv("CCA_LOCALTIME").filter(|_| super::dock::home_swapped()).unwrap_or_else(|| "/etc/localtime".to_string());
    let Ok(target) = std::fs::read_link(link) else { return String::new() };
    let s = target.to_string_lossy();
    let Some((_, tz)) = s.split_once("/zoneinfo/") else { return String::new() };
    if valid_tz(tz) {
        tz.to_string()
    } else {
        String::new()
    }
}

pub struct BrowserLaunchVars {
    pub identity_file: String,
    pub oscrypt_file: String,
    pub window_size: String,
    pub primary_lang: String,
    pub accept_lang: String,
}

/// `browser.json` 里记着上次去要「换成一台真有的、能选的 Mac」那份授权没要到的时间（`Prepared::Refit`）：这么久以内不再要
const REFIT_FAILED: &str = "refit_failed";
const REFIT_RETRY: f64 = 12.0 * 3600.0;

/// 打开之前的准备做完了，或者还差一份授权
pub enum Prepared {
    /// 用本机的 Google Chrome：没有要另外传给它的
    Chrome,
    Dedicated(BrowserLaunchVars),
    /// 内核要自己验授权，手里没有这份配置的：放开锁向网关要一份，再来一遍
    License(Box<super::browser::license::Want>),
    /// 机型、内存、硬盘要换（identity::settle_hardware：不再给选的机型换成接替它的那一款，内存、硬盘换成这一款卖过的），手里只有原来那一份的
    /// 授权：放开锁去要新的一份，要到了再来一遍时换上，
    /// 没要到的再来一遍时 `refit` 给 false，照原来的打开（原来的授权还能用，不因为这个打不开）
    Refit(Box<super::browser::license::Want>),
}

/// 浏览器冷启动前的准备：写 WebRTC 与首次启动偏好，补齐账号的记录。启用了独立浏览器的用 `CCA-Chromium`：换内核版本时清缓存，写
/// `<chrome>/cca-identity.json`（连同内核自己验的授权，license.rs）和一次性的 OSCrypt 密钥文件；没启用的和以前一样用本机的 Google Chrome。
/// 换了一种浏览器的，登录状态也搬过来（switch.rs）：别的都备齐了才搬，搬完就打开。refit：机型、内存、硬盘要换的，要不要先去要换了以后的授权
pub fn prepare_browser_launch(key: &str, wanted_tz: &str, refit: bool) -> R<Prepared> {
    use super::browser::{identity, kernel, license, setup, switch, sync};
    let (_, email) = parse_key(key);
    let refuse = |code: &str, why: &str| {
        out!("{code}\t{why}");
        crate::py::exit(1)
    };
    let access = match super::team::commercial::resolve_account_browser(t(), &email) {
        Ok(a) => a,
        Err((code, why)) => return refuse(code, &why),
    };
    // 这一次打开以前资料最后动过的时间：下面准备的时候 cca 自己就要写偏好，得在那以前看（sync::opening）
    let used = if access.is_some() { sync::last_change(key) } else { 0.0 };
    // 在 browser_profile 建记录、资料目录之前看：还没打开过的直接用 Team 定的配置，换了谁也看不出来
    let was_used = super::browser::config::used(&adir(key));
    browser_profile(key, true)?;
    let Some(active) = setup::browser_of(key, access.is_some()) else {
        return refuse("no_chrome", setup::MISSING);
    };
    let root = profile_path(key, "browser")?;
    if active.kind != kernel::KernelKind::CcaChromium {
        if let Err(why) = switch::carry(key, &root, &active)? {
            return refuse("browser_chrome", &why);
        }
        let _ =
            identity::reconcile_profile_dir_on_kernel_change(&root, active.kind.id(), &active.version, &active.chromium_version);
        if access.is_some() {
            // Intel 上启用了的：用 Google Chrome，一样同步
            let rec = super::browser::ensure_record(key)?;
            if sync::opening(key, &rec, access.as_ref(), used) {
                save_json(&path::join(&adir(key), "browser.json"), &V::Dict(rec), Some(0o600), false)?;
            }
        }
        return Ok(Prepared::Chrome);
    }

    // Team 给这个账号定了浏览器配置：该换上的换上，说一句（stdout 是给 bash eval 的，说的话走 stderr）
    if let Some(line) = super::browser::config::before_launch(key, was_used)? {
        err!("{line}");
    }
    let rec = super::browser::ensure_record(key)?;
    let mut fp = rec
        .dict("fingerprint")
        .and_then(|d| identity::valid_fingerprint(&d))
        .unwrap_or_else(identity::sample_apple_silicon_fingerprint);
    // 还没写定 macOS 版本的写定它；关了自动更新、停着的那一版内核不在了的，从此停在这一版上
    let mut changed = [
        identity::reconcile_fingerprint_for_kernel_version(&fp, &active.chromium_version),
        identity::settle_os_version(&fp),
        super::browser::hold::settle(&rec, &active),
        sync::opening(key, &rec, access.as_ref(), used),
    ]
    .contains(&true);
    let level = kernel::license_level(&active.app_path);
    // 第 3 版以前的（4.1.5 及以前）改用这台 Mac 的真实硬件（过验证，identity::upgrade_policy），机型不再给选了的（掉出 Geekbench 单核排行
    // 前 50）换成接替它的那一款，内存、硬盘不是这一款 Mac 卖过的（4.1.1 及以前抽的）换成它卖过的：网站看到的跟着变，验授权的内核要另一份授权。
    // 手里只有原来那份的授权时先去要（Refit），没要到的照原来的打开、下次再要；本来就要去要授权的直接要换了以后的
    let fitted = fp.copy();
    let mut ask = None;
    let upgraded = identity::upgrade_policy(&fitted);
    if identity::settle_hardware(&fitted) || upgraded {
        let want_of = |x: &Dict| access.as_ref().and_then(|a| license::Want::of(a, x));
        let held_for = |x: &Dict| want_of(x).is_some_and(|w| w.held(&rec).is_some());
        if level == 0 || held_for(&fitted) || !held_for(&fp) {
            // 网站见过原来那样的（浏览器开过）、看到的变了才说：改用了真实硬件，换了一款 Mac（原来的不在能选的里了），或者只是内存、硬盘
            let model = |x: &Dict| x.str("hardware_tier_id").map(|s| s.to_string());
            let seen = |x: &Dict| ["device_memory", "storage_quota_gb"].map(|k| x.get(k).and_then(|v| v.as_int()));
            if identity::host_of(&fitted).is_some() {
                // 用着真实硬件的：留着的那一款机型换了网站也看不到
                if was_used && !identity::is_host(&fp) {
                    use super::browser::config::{models, Hardware};
                    err!("这个账号的浏览器改用这台 Mac 的真实硬件，原来是 {}", Hardware::as_is(&fp, &models()).line());
                }
            } else if was_used && model(&fp) != model(&fitted) {
                use super::browser::config::{models, Hardware};
                let models = models();
                err!(
                    "这个账号的浏览器换成了 {}：原来的 {} 不在能选的机型里了（Geekbench 单核排行前 50）",
                    Hardware::as_is(&fitted, &models).line(),
                    Hardware::as_is(&fp, &models).line()
                );
            } else if was_used && seen(&fp) != seen(&fitted) {
                let h = super::browser::config::Hardware::of(&fitted, &Dict::new());
                err!(
                    "这个账号的浏览器换成了这一款 Mac 真有的内存、硬盘：内存 {} GB、硬盘 {}",
                    h.memory_gb,
                    super::browser::config::disk_text(h.storage_gb)
                );
            }
            fp = fitted;
            rec.pop(REFIT_FAILED);
            changed = true;
        } else if !refit {
            // 刚才没要到：照原来的打开，记下来，过一阵再要（连不上网关时不让每次打开都白等）
            rec.set(REFIT_FAILED, time());
            changed = true;
        } else if rec.get(REFIT_FAILED).and_then(|v| v.as_num()).is_none_or(|t| (time() - t).abs() > REFIT_RETRY) {
            ask = want_of(&fitted);
        }
    }
    if changed {
        rec.set("fingerprint", fp.clone());
        save_json(&path::join(&adir(key), "browser.json"), &V::Dict(rec.copy()), Some(0o600), false)?;
    }
    if let Some(w) = ask {
        return Ok(Prepared::Refit(Box::new(w)));
    }

    // 内核自己验授权：手里有这份配置的就带上，没有的先去要（以前不验的内核不用）
    let want = access.as_ref().and_then(|a| license::Want::of(a, &fp));
    let held = want.as_ref().and_then(|w| w.held(&rec));
    if level > license::LEVEL {
        return refuse("browser_license", "这一版 CCA-Chromium 要更新的 cca：先更新 cca（cca update）");
    }
    if level > 0 && held.is_none() {
        return match want {
            Some(w) => Ok(Prepared::License(Box::new(w))),
            None => refuse("browser_license", "这台 Mac 上 Team 的配置不完整：先运行 cca team sync 同步一次"),
        };
    }

    if let Err(why) = switch::carry(key, &root, &active)? {
        return refuse("browser_chrome", &why);
    }
    identity::reconcile_profile_dir_on_kernel_change(&root, active.kind.id(), &active.version, &active.chromium_version)?;

    let follow_exit_tz = !wanted_tz.is_empty() && valid_tz(wanted_tz);
    let eff_tz = if follow_exit_tz { wanted_tz.to_string() } else { system_local_tz() };
    let license = want.zip(held).map(|(w, l)| (w.fixed, l.to_dict()));
    let id = identity::write_launch_identity(key, &root, &fp, &active.chromium_version, &eff_tz, follow_exit_tz, license)?;
    let oscrypt = super::browser::cookies::write_ephemeral_oscrypt_file(&adir(key))?;

    Ok(Prepared::Dedicated(BrowserLaunchVars {
        identity_file: id.identity_file,
        oscrypt_file: oscrypt,
        window_size: id.window_size,
        primary_lang: id.primary_lang,
        accept_lang: id.accept_lang,
    }))
}

pub fn cmd_browser_profile(args: &[String]) -> R<()> {
    arity("cmd_browser_profile", args, 2, 3)?;
    match args[0].as_str() {
        "prepare" => {
            let ready = |refit: bool| {
                let _lock = Lock::acquire()?;
                prepare_browser_launch(&args[1], arg(args, 2, ""), refit)
            };
            let mut got = ready(true)?;
            if let Prepared::Refit(want) = got {
                // 内存、硬盘换成这一款卖过的要另一份授权：要联网，不拿着锁等。没要到的（连不上、这个月换得太多了，出了什么错也一样）
                // 照原来的打开：原来那份授权还在，不因为这个打不开
                let ok = matches!(want.get(&args[1]), Ok(Ok(())));
                got = ready(ok)?;
            }
            if let Prepared::License(want) = got {
                // 第一次打开、换过配置的：要联网，不拿着锁等
                if let Err((code, why)) = want.get(&args[1])? {
                    out!("{code}\t{why}");
                    return crate::py::exit(1);
                }
                got = ready(false)?;
            }
            // 退出以后要存到云端的：bash 起一个等着它退出的（browser_sync_watch）
            if matches!(got, Prepared::Chrome | Prepared::Dedicated(_)) && super::browser::sync::watches(&args[1]) {
                out!("B_SYNC=1");
            }
            match got {
                Prepared::Chrome => Ok(()),
                Prepared::License(_) | Prepared::Refit(_) => {
                    out!("browser_license\t刚拿到的浏览器授权对不上现在的配置：再打开一次");
                    crate::py::exit(1)
                }
                Prepared::Dedicated(v) => {
                    for (k, val) in [
                        ("B_KIND", "cca-chromium"),
                        ("B_IDENTITY", v.identity_file.as_str()),
                        ("B_OSCRYPT", v.oscrypt_file.as_str()),
                        ("B_WIN_SIZE", v.window_size.as_str()),
                        ("B_LANG", v.primary_lang.as_str()),
                        ("B_ACCEPT_LANG", v.accept_lang.as_str()),
                    ] {
                        out!("{k}={}", text::sh_quote(val));
                    }
                    Ok(())
                }
            }
        }
        "check" => {
            arity("cmd_browser_profile", args, 2, 2)?;
            let _lock = Lock::acquire()?;
            browser_profile(&args[1], false)
        }
        _ => die("未知浏览器偏好操作"),
    }
}

/// `int(s)`：不是数字是没人接的 ValueError
fn int_arg(s: &str) -> R<i64> {
    text::to_int(s).ok_or_else(|| Fail::Value(format!("invalid literal for int() with base 10: {}", repr_str(s))))
}

/// 客户端程序的 (Info.plist, 主程序)：读不出来、主程序的名字不像话都是 None（原来的 OSError / ValueError / TypeError / AttributeError）
pub(crate) fn app_binary(app: &str) -> R<Option<(String, String)>> {
    let info_path = path::join_all(&[app, "Contents", "Info.plist"]);
    let Ok(raw) = std::fs::read(&info_path) else { return Ok(None) };
    let info = match plist::loads(&raw) {
        Ok(info) => info,
        Err(e) if e.is_value() || e.is("TypeError") || e.is("AttributeError") => return Ok(None),
        Err(e) => return Err(e),
    };
    let executable = match &info {
        P::Dict(_) => match info.get("CFBundleExecutable") {
            Some(P::Str(s)) => s.as_str(),
            _ => return Ok(None),
        },
        _ => return Ok(None),
    };
    if path::basename(executable) != executable || matches!(executable, "" | "." | "..") {
        return Ok(None);
    }
    Ok(Some((info_path, path::join_all(&[app, "Contents", "MacOS", executable]))))
}

/// 记录可核对的启动条件；不读取进程环境、Cookie 或凭证，不声称验证客户端所有请求
#[allow(clippy::too_many_arguments)]
fn runtime_snapshot(
    key: &str,
    kind: &str,
    pid: &str,
    profile: &str,
    app: &str,
    proxy: &str,
    route: &str,
    bypass: &str,
    no_proxy: &str,
) -> R<(Dict, Option<String>)> {
    let (_, table, _) = ctx()?;
    need(&table, key)?;
    let pid = int_arg(pid)?;
    let started = proc_starts(&[pid]).get(&pid).copied().unwrap_or(0);
    if started == 0 || proxy.is_empty() {
        return die("无法核验客户端进程或账号代理");
    }
    let expected = profile_path(key, kind)?;
    if path::realpath(profile) != expected {
        return die("客户端资料目录与账号不符");
    }
    let pid_text = pid.to_string();
    let commands = ps_rows(&["-ww", "-o", "pid=,command=", "-p", &pid_text], 5.0, None);
    let command = commands.into_iter().find(|(p, _)| *p == pid).map_or(String::new(), |(_, s)| s);
    let app_real = path::realpath(app);
    let is_cca_chromium = super::browser::kernel::resolve_app_bundle(&app_real)
        .is_some_and(|(bid, _, _, _)| bid == super::browser::kernel::CCA_CHROMIUM_BUNDLE_ID);
    let mut flags = vec![("user-data-dir", profile), ("proxy-server", proxy)];
    if kind == "app" {
        flags.push(("proxy-bypass-list", bypass));
    } else {
        flags.push(("webrtc-ip-handling-policy", "disable_non_proxied_udp"));
        browser_profile(key, false)?;
    }
    for (flag, value) in flags {
        let mentions = Re::new(&format!(r"(?:^|\s)--{flag}(?:=|\s)")).findall(&command).len();
        let exact = Re::new(&format!(r"(?:^|\s)--{flag}={}(?:\s|$)", escape(value))).found(&command);
        if mentions != 1 || !exact {
            return die(format!("客户端启动参数无法核验：--{flag}；请退出该实例后重新打开"));
        }
    }
    if kind == "browser" && is_cca_chromium {
        let id_raw = path::join(profile, "cca-identity.json");
        let id_real = path::join(&expected, "cca-identity.json");
        let mentions = Re::new(r"(?:^|\s)--cca-identity-file(?:=|\s)").findall(&command).len();
        let exact = Re::new(&format!(r"(?:^|\s)--cca-identity-file={}(?:\s|$)", escape(&id_raw))).found(&command)
            || Re::new(&format!(r"(?:^|\s)--cca-identity-file={}(?:\s|$)", escape(&id_real))).found(&command);
        if mentions != 1 || !exact {
            return die("客户端启动参数无法核验：--cca-identity-file；请退出该实例后重新打开");
        }
    }
    let app = app_real;
    let Some((info_path, binary)) = app_binary(&app)? else { return die("无法核验客户端程序版本") };
    if !command.starts_with(&format!("{binary} ")) {
        return die("客户端进程不属于当前选择的程序，请退出旧实例后重开");
    }
    let (Ok(st), Ok(binary_st)) = (std::fs::metadata(&info_path), std::fs::metadata(&binary)) else {
        return die("无法核验客户端程序版本");
    };
    let mtime_ns = |m: &std::fs::Metadata| m.mtime() * 1_000_000_000 + m.mtime_nsec();
    let version = crate::list![st.size() as i64, mtime_ns(&st), binary_st.size() as i64, mtime_ns(&binary_st)];
    // 时区（记录里的 tz）由调用方放：读不到进程的环境时要看是 write 还是 check
    let snapshot = dict! {
        "v" => 1, "tool" => t().name, "id" => acct_id(key, t()), "kind" => kind, "pid" => pid, "started" => started,
        "profile" => expected, "config" => path::realpath(&cdir(key)), "app" => app, "app_version" => version, "proxy" => proxy,
        "route" => route, "node" => node_of(&table.at(key)), "bypass" => bypass, "no_proxy" => no_proxy, "launch_policy" => 1,
    };
    Ok((snapshot, proc_tz(pid, &command)))
}

/// 记录里除了时区（`tz`）以外的启动条件
fn without_tz(d: &Dict) -> V {
    let d = d.copy();
    d.pop("tz");
    V::Dict(d)
}

/// `runtime-record write|check 账号 app|browser 进程号 资料目录 程序 代理 [路由 例外 NO_PROXY [时区]]`：时区是这次该交给
/// 客户端的 TZ（时区跟出口开着、拿到了出口的时区；不然是空的）。write：读得到进程的环境时那里面必须就是它（不然退出码 1）；
/// 读不到（Chrome）时记下它：这个实例是 cca 刚经 `open -n --env` 起的（起之前核对过没有开着的，拿着启动锁）。3.9.11 以前
/// 读不回来就停，账号的 Chrome 停在 about:blank、登录页和网页版都打不开。
/// check：别的启动条件和记下的一样，只是时区对不上（出口换了地方、开关改了、以前的版本打开的）时退出码 3、什么都不说，
/// 由 cca 提示退出后重开才用新的时区；读不到环境时照记下的比
pub fn cmd_runtime_record(args: &[String]) -> R<()> {
    arity("cmd_runtime_record", args, 7, 11)?;
    let (action, key, kind) = (args[0].as_str(), args[1].as_str(), args[2].as_str());
    if !matches!(action, "write" | "check") || !matches!(kind, "app" | "browser") {
        return die("未知客户端运行记录操作");
    }
    let wanted = arg(args, 10, "");
    if !wanted.is_empty() && !valid_tz(wanted) {
        return die(format!("时区不对：{wanted}"));
    }
    let _lock = Lock::acquire()?;
    let (current, seen) =
        runtime_snapshot(key, kind, &args[3], &args[4], &args[5], &args[6], arg(args, 7, ""), arg(args, 8, ""), arg(args, 9, ""))?;
    let p = path::join(&adir(key), &format!("{kind}-runtime.json"));
    if action == "write" {
        let tz = match seen {
            Some(actual) if !wanted.is_empty() && actual != wanted => {
                return die(format!("没能把时区（{wanted}）交给这次打开的实例；已停止，请退出它后再用 cca 打开"));
            }
            Some(actual) => actual,
            None => wanted.to_string(),
        };
        current.set("tz", tz);
        save_json(&p, &V::Dict(current), Some(0o600), false)?;
        return Ok(());
    }
    let saved = if private_file(&p) { load_quiet(&p).and_then(|s| s.as_dict()) } else { None };
    let Some(saved) = saved.filter(|s| without_tz(s).py_eq(&without_tz(&current))) else {
        return die("客户端的运行记录、账号节点或启动条件已变化；请先退出该实例，再用 cca 重新打开");
    };
    // 该有时区却不是它；或者不该有了（开关关了、拿不到出口的时区），实例还用着 cca 当时给的那个。读不到环境的（Chrome）照记下的算
    let recorded = saved.str("tz").map_or(String::new(), |s| s.to_string());
    let actual = seen.unwrap_or_else(|| recorded.clone());
    let stale = if wanted.is_empty() { !recorded.is_empty() && !actual.is_empty() } else { actual != wanted };
    if stale {
        return crate::py::exit(3);
    }
    Ok(())
}

// 命令行会话的登记（_gui state 的 cli）：run_account 启动 claude / codex / agy 之前在账号目录写 cli-<cca 的进程号>.json，
// 工具一退出就删（bash 的 session_close）。记 cca 的进程号和它的启动时间：进程号会被重用，启动时间对得上才是同一个进程

/// 账号目录里登记的文件名 `cli-<进程号>.json` 里的进程号
pub(super) fn cli_mark_pid(name: &str) -> Option<i64> {
    text::to_int(re!(r"^cli-([0-9]+)\.json$").match_(name)?.g(1))
}

/// 登记（和跟着它的、状态栏记下的花了多少：meter/live.rs）开头那几项对得上：格式 1、这个工具、这个账号目录名、文件名里的进程号
pub fn same_run(j: &Dict, id: &str, pid: i64) -> bool {
    run_mark(j, t().name, id, pid)
}

/// `same_run`，工具（名字）由调用方给
pub(super) fn run_mark(j: &Dict, tool: &str, id: &str, pid: i64) -> bool {
    let eq = |k: &str, want: V| j.get(k).is_some_and(|v| v.py_eq(&want));
    eq("v", V::Int(1)) && eq("tool", V::from(tool)) && eq("id", V::from(id)) && eq("pid", V::Int(pid))
}

/// 一次登记了的命令行会话：cca 的进程号和登记的启动时间（进程号会被重用，两样都对得上才是同一次）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CliRun {
    pub pid: i64,
    pub started: i64,
}

/// 账号目录 d 里这个进程号的登记（工具、账号目录名、进程号对得上，启动时间是整数）；没有、对不上是 None
fn cli_run_at(d: &str, tool: &str, id: &str, pid: i64) -> Option<CliRun> {
    let j = load_quiet(&path::join(d, &format!("cli-{pid}.json")))?.as_dict()?;
    let started = j.get("started").filter(|s| s.is_int())?.as_int()?;
    run_mark(&j, tool, id, pid).then_some(CliRun { pid, started })
}

/// 这几个进程（一个进程往上的各层父进程，最近的在前）里头一个登记了这个账号的命令行会话的：那个进程就在这次会话里（工具是登记的
/// 那个 cca 起的，状态栏的命令、钩子是工具起的）。一个也没有（不是经 run_account 启动的、当时登记不了）是 None
pub fn cli_run_among(d: &str, tool: &str, id: &str, pids: &[i64]) -> Option<CliRun> {
    pids.iter().find_map(|pid| cli_run_at(d, tool, id, *pid))
}

/// 这几个进程里有没有哪次登记了的命令行会话的 cca（三种工具的账号目录都找）：登记的启动时间和进程的对得上才算（进程号会被重用）。
/// 一个进程往上、到会话宿主以前的那几层里有它的话，这个进程在套着另起的那一次会话里（remote 的 `host_of_me`）
pub fn cli_run_live_among(pids: &[i64]) -> bool {
    let roots: Vec<(&str, String)> = tools().iter().map(|tool| (tool.name, path::join(&tool.sroot, "accounts"))).collect();
    cli_run_live_in(&roots, pids)
}

/// `cli_run_live_among`，各工具放账号目录的地方由调用方给（工具的名字、目录）。一份登记都没找到时不问进程
fn cli_run_live_in(roots: &[(&str, String)], pids: &[i64]) -> bool {
    if pids.is_empty() {
        return false;
    }
    let mut found: Vec<CliRun> = Vec::new();
    for (tool, root) in roots {
        for id in fs::listdir_sorted(root).unwrap_or_default() {
            let d = path::join(root, &id);
            found.extend(pids.iter().filter_map(|pid| cli_run_at(&d, tool, &id, *pid)));
        }
    }
    if found.is_empty() {
        return false;
    }
    let starts = proc_starts(&found.iter().map(|r| r.pid).collect::<Vec<_>>());
    found.iter().any(|r| cli_alive(r.pid, r.started, &starts))
}

/// 那次命令行会话结束了没有：登记没了（工具一退出 bash 的 `session_close` 就删）、换成了别的一次的，或者登记还在、进程没了
/// （cca 被 kill -9，来不及删）。问不到进程（ps 跑不了：连这个进程自己都问不到）时看不出来，算没结束
pub fn cli_run_over(d: &str, tool: &str, id: &str, run: CliRun) -> bool {
    if cli_run_at(d, tool, id, run.pid) != Some(run) {
        return true;
    }
    let me = i64::from(std::process::id());
    let starts = proc_starts(&[run.pid, me]);
    starts.contains_key(&me) && !cli_alive(run.pid, run.started, &starts)
}

/// 账号目录里登记的命令行会话（只读）；格式、工具、账号目录名、进程号和文件名对不上的不算
pub fn cli_marks(key: &str) -> Vec<Dict> {
    cli_marks_at(&adir(key), key)
}

/// `cli_marks`，再带上这次会话现在花了多少（`usd`：状态栏的命令、Codex 的 notify 记下的，meter/live.rs；有才带，agy 只记会话的
/// （本次金额关着）不带）、它在哪个远程会话里（`hs`：会话宿主的编号）和里面开着哪个会话（`sid`：`live::current`）：_gui state、
/// `cca remote list` 用（上报进程、折合金额用不着，不读那些文件）
pub fn cli_marks_usd(key: &str) -> Vec<Dict> {
    use crate::cmd::meter::live;
    let (d, aid) = (adir(key), acct_id(key, t()));
    let marks = cli_marks_at(&d, key);
    for m in &marks {
        let pid = m.get("pid").and_then(|p| p.as_int());
        let l = pid.and_then(|pid| live::load(&d, &aid, pid));
        if let Some(sid) = l.as_ref().and_then(live::current) {
            m.set("sid", sid);
        }
        if let Some(l) = l.filter(|l| !l.truthy("q")) {
            m.set("usd", live::usd_of(&l));
            if let Some(h) = l.str("hs").filter(|h| re!(r"[0-9a-f]{32}").fullmatch(h).is_some()) {
                m.set("hs", &*h);
            }
        }
    }
    marks
}

/// `cli_marks`，账号目录由调用方给（就是 `adir(key)`；上报进程手里已经有它，测试里可以换成临时目录）
pub fn cli_marks_at(d: &str, key: &str) -> Vec<Dict> {
    let aid = acct_id(key, t());
    let Ok(names) = fs::listdir_sorted(d) else { return Vec::new() };
    let mut out = Vec::new();
    for n in names {
        let Some(pid) = cli_mark_pid(&n) else { continue };
        let Some(j) = load_quiet(&path::join(d, &n)).and_then(|j| j.as_dict()) else { continue };
        if same_run(&j, &aid, pid)
            && j.get("started").is_some_and(|s| s.is_int())
            && j.get("since").is_some_and(|s| s.isinstance_num())
        {
            out.push(j);
        }
    }
    out
}

/// lstart 只到秒
pub fn cli_alive(pid: i64, started: i64, starts: &HashMap<i64, i64>) -> bool {
    starts.get(&pid).is_some_and(|s| (s - started).abs() <= 1)
}

/// 这几个登记里还在运行的各开着哪个会话，记进 into（`工具:会话 id`）：续接以前看它开没开着（cmd/past.rs）。状态栏关着的 Claude Code
/// 会话没有记下是哪个，认不出来
pub fn cli_open(tool: &str, marks: &[Dict], starts: &HashMap<i64, i64>, into: &mut HashSet<String>) {
    let int = |m: &Dict, k: &str| m.at(k).as_int().unwrap_or(0);
    for m in marks.iter().filter(|m| cli_alive(int(m, "pid"), int(m, "started"), starts)) {
        into.extend(m.str("sid").map(|sid| format!("{tool}:{sid}")));
    }
}

/// 三种工具的账号现在各开着哪些会话（`cli_open`）；各张账号表要先读好（`ctx`）
pub fn cli_open_all() -> HashSet<String> {
    let mut out = HashSet::new();
    for tool in tools() {
        let _using = crate::core::tool::Using::tool(tool);
        let keys = tool.tab().map(|t| t.keys()).unwrap_or_default();
        let marks: Vec<Dict> = keys.iter().flat_map(|k| cli_marks_usd(k)).collect();
        let pids: Vec<i64> = marks.iter().filter_map(|m| m.at("pid").as_int()).collect();
        cli_open(tool.name, &marks, &proc_starts(&pids), &mut out);
    }
    out
}

/// _gui state 里账号的 cli：还在运行的会话有几个、最早那个从什么时候开始；记下了花多少的那几个（官方账号，状态栏开着）再带上它们
/// 这次合计花了多少（usd）、是几个会话的（usd_sessions），其中放在远程会话里的各花了多少（hosted：会话宿主的编号 → 美元，Mac App、
/// 手机的远程会话那一行用）
pub fn cli_view(marks: &[Dict], starts: &HashMap<i64, i64>) -> Dict {
    let int = |m: &Dict, k: &str| m.at(k).as_int().unwrap_or(0);
    let live: Vec<&Dict> = marks.iter().filter(|m| cli_alive(int(m, "pid"), int(m, "started"), starts)).collect();
    // min(…)：一样大时取先出现的
    let since = live.iter().map(|m| m.at("since")).reduce(|best, s| if s.as_num() < best.as_num() { s } else { best });
    let view = dict! { "running" => !live.is_empty(), "sessions" => live.len(), "since_epoch" => since.unwrap_or(V::None) };
    let spent: Vec<f64> = live.iter().filter_map(|m| m.get("usd").and_then(|u| u.as_num())).filter(|u| u.is_finite()).collect();
    if !spent.is_empty() {
        view.set("usd", crate::cmd::meter::live::round6(spent.iter().sum::<f64>()));
        view.set("usd_sessions", spent.len());
    }
    let hosted = Dict::new();
    for m in &live {
        if let (Some(h), Some(u)) = (m.str("hs"), m.get("usd").and_then(|u| u.as_num()).filter(|u| u.is_finite())) {
            hosted.set(&*h, crate::cmd::meter::live::round6(u));
        }
    }
    if !hosted.is_empty() {
        view.set("hosted", hosted);
    }
    view
}

/// `session-check <账号>`：启动前的只读并发与频率快速预检（不等待、不写文件）。
/// 单账号存活会话满了时退出码 2，新建频率窗口需等待超过平滑上限时退出码 3，stdout 为提示文本
pub fn cmd_session_check(args: &[String]) -> R<()> {
    arity("cmd_session_check", args, 1, 1)?;
    if let Err((block, lim)) = limit::precheck_block(t(), &args[0]) {
        out!("{}", block.message(&args[0], &lim));
        return crate::py::exit(block.exit_code());
    }
    Ok(())
}

/// 清理账号目录 `d` 里已退出的旧 `cli-<进程号>.json`（与关联的 `live/cli-<进程号>.json`），并写下本次 `pid` 的登记。
/// 账号目录不在或问不到 `pid` 的启动时间时返回 `Ok(false)`（不留核对不了的登记）
fn write_session_mark(key: &str, pid: i64, d: &str) -> R<bool> {
    let Ok(names) = fs::listdir_sorted(d) else { return Ok(false) };
    // 进程号 → 文件（cli-7.json 和 cli-007.json 是同一个进程号：后一个算数）
    let mut old: Vec<(i64, String)> = Vec::new();
    for n in names {
        if let Some(p) = cli_mark_pid(&n) {
            let file = path::join(d, &n);
            match old.iter_mut().find(|(x, _)| *x == p) {
                Some(slot) => slot.1 = file,
                None => old.push((p, file)),
            }
        }
    }
    let mut pids: Vec<i64> = old.iter().map(|(p, _)| *p).collect();
    pids.push(pid);
    let starts = proc_starts(&pids);
    let Some(started) = starts.get(&pid).copied() else { return Ok(false) };
    let aid = acct_id(key, t());
    let mut kept: Vec<i64> = Vec::new();
    for (p, file) in &old {
        let j = load_quiet(file).and_then(|j| j.as_dict());
        let valid = j.as_ref().is_some_and(|d| run_mark(d, t().name, &aid, *p));
        let mark = j.as_ref().filter(|_| valid).and_then(|j| j.get("started")).filter(|s| s.is_int()).and_then(|s| s.as_int());
        let alive = mark.is_some_and(|s| cli_alive(*p, s, &starts));
        if *p == pid || !alive {
            // agy：cca 没来得及记下的那次运行（被 kill -9、远程会话里关了终端）先补记，折合金额靠它认出账号（cost/agy.rs）
            if t().kind == Kind::Agy && valid && !alive {
                if let Some(since) = j.and_then(|j| j.get("since")).and_then(|s| s.as_num()) {
                    crate::cmd::cost::agy_record_run(key, *p, since, None);
                }
            }
            let _ = std::fs::remove_file(file);
        } else {
            kept.push(*p);
        }
    }
    // 状态栏的命令记的花了多少（live/cli-<进程号>.json）跟着它的登记：登记删了、没有登记的（会话早结束了）、这个进程号的（重用了进程号）
    // 都删掉
    let live_dir = path::join(d, crate::cmd::meter::live::DIR);
    for n in fs::listdir_sorted(&live_dir).unwrap_or_default() {
        if cli_mark_pid(&n).is_some_and(|p| p == pid || !kept.contains(&p)) {
            let _ = std::fs::remove_file(path::join(&live_dir, &n));
        }
    }
    let mark = dict! { "v" => 1, "tool" => t().name, "id" => aid, "pid" => pid, "started" => started, "since" => time() };
    save_json(&path::join(d, &format!("cli-{pid}.json")), &V::Dict(mark), Some(0o600), true)?;
    Ok(true)
}

/// run_account 启动工具之前核对官方账号的并发与频率限制（只差几秒时自动平滑等待；带 `--sid` 时消费无头宿主的预占凭证）并登记
/// `cli-<进程号>.json`：图形界面据此知道这个账号在工作，顺手清掉已退出的旧登记。并发超限退出码 2，频率超限退出码 3
pub fn cmd_session_open(args: &[String]) -> R<()> {
    let (key, pid_arg, sid) = match args {
        [k, p] => (k.as_str(), p.as_str(), None),
        [k, p, flag, s] if flag == "--sid" => (k.as_str(), p.as_str(), Some(s.as_str())),
        _ => {
            arity("cmd_session_open", args, 2, 2)?;
            return die("用法：session-open <账号> <进程号> [--sid <会话编号>]");
        }
    };
    let pid = int_arg(pid_arg)?;
    let d = adir(key);
    let lim = limit::SessionLimits::current(limit::Who::of(t()));
    let wrote = if let Some(lim) = lim.filter(|_| limit::is_limited_account(t(), key)) {
        let aid = acct_id(key, t());
        let mut res: Option<R<bool>> = None;
        let check = limit::acquire_at(
            &CCA_HOME,
            &d,
            t().name,
            &aid,
            &lim,
            limit::AcquireMode::CommitNow { sid, exclude_pid: Some(pid) },
            || {
                res = Some(write_session_mark(key, pid, &d));
            },
        );
        match check {
            Ok(()) => res.unwrap_or(Ok(false))?,
            Err(block) => {
                out!("{}", block.message(key, &lim));
                return crate::py::exit(block.exit_code());
            }
        }
    } else {
        write_session_mark(key, pid, &d)?
    };
    sid.into_iter().for_each(super::remote::scheduled_up);
    if wrote {
        presence_wake(key); // Team 给的账号：报告给那个 Team 的同步服务器（上报进程在后台，不拖慢启动）
    }
    Ok(())
}

/// 在运行的进程 [(pid, 命令行)]：看各账号的桌面 App 开着没有（一次 ps，不用每个账号 pgrep 一次）
pub fn gui_procs() -> Vec<(i64, String)> {
    ps_rows(&["-axww", "-o", "pid=,command="], 10.0, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_tz_comes_only_from_a_known_iana_name() {
        assert_eq!(risk_tz(r#"{"countryCode": "us", "timezone": "America/Los_Angeles"}"#).as_deref(), Some("America/Los_Angeles"));
        assert_eq!(risk_tz(r#"{"timezone": "America/Argentina/Buenos_Aires"}"#).as_deref(), Some("America/Argentina/Buenos_Aires"));
        assert_eq!(risk_tz(r#"{"timezone": "UTC"}"#).as_deref(), Some("UTC"));
        for bad in [
            r#"{"timezone": "../../etc/passwd"}"#,
            r#"{"timezone": "America/../../etc/passwd"}"#,
            r#"{"timezone": "/etc/localtime"}"#,
            r#"{"timezone": "Mars/Olympus_Mons"}"#,
            r#"{"timezone": "Asia/Tokyo extra"}"#,
            r#"{"timezone": ""}"#,
            r#"{"timezone": 8}"#,
            r#"{}"#,
            "[]",
            "",
            "不是 JSON",
        ] {
            assert_eq!(risk_tz(bad), None, "{bad}");
        }
    }

    #[test]
    fn lstart_reads_c_locale_dates() {
        let t = lstart_epoch("Sat Nov  7 12:08:55 2026");
        assert!(t > 1_790_000_000 && t < 1_800_000_000, "{t}");
        assert_eq!(lstart_epoch("  Sat   Nov 7 12:08:55 2026  "), t);
        assert_eq!(lstart_epoch("六 11  7 12:08:55 2026"), 0);
        assert_eq!(lstart_epoch(""), 0);
    }

    #[test]
    fn a_cli_run_is_over_without_its_mark_or_its_process() {
        let root = std::env::temp_dir().join(format!("cca-run-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (d, tool, id) = (root.to_str().unwrap(), "agy", "acct-1");
        let file = |pid: i64| path::join(d, &format!("cli-{pid}.json"));
        let mark = |pid: i64, started: i64| {
            let j = dict! { "v" => 1, "tool" => tool, "id" => id, "pid" => pid, "started" => started, "since" => 1.5 };
            save_json(&file(pid), &V::Dict(j), Some(0o600), true).unwrap();
        };
        // 这个测试进程当 cca；一个已经结束的进程当被 kill -9 的 cca
        let me = i64::from(std::process::id());
        let started = proc_starts(&[me]).get(&me).copied().expect("问得到自己的启动时间");
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let gone = i64::from(child.id());
        child.wait().unwrap();
        let run = CliRun { pid: me, started };
        assert_eq!(cli_run_among(d, tool, id, &[gone, me]), None, "都没登记");
        assert!(cli_run_over(d, tool, id, run), "没有登记：结束了");
        mark(me, started);
        assert_eq!(cli_run_among(d, tool, id, &[gone, me]), Some(run));
        assert_eq!(cli_run_among(d, "codex", id, &[me]), None, "别的工具的");
        assert_eq!(cli_run_among(d, tool, "acct-2", &[me]), None, "别的账号的");
        assert!(!cli_run_over(d, tool, id, run), "登记在、进程在：没结束");
        assert!(cli_run_over(d, tool, id, CliRun { pid: me, started: started + 60 }), "登记换成了别的一次的");
        // 登记还在、进程没了（cca 被 kill -9，来不及删）
        mark(gone, started);
        let dead = CliRun { pid: gone, started };
        assert!(cli_run_over(d, tool, id, dead));
        assert_eq!(cli_run_among(d, tool, id, &[gone, me]), Some(dead), "几层都登记了：最近的那一层");
        assert_eq!(cli_run_among(d, tool, id, &[me, gone]), Some(run));
        // 进程号被别的进程重用了：启动时间对不上
        mark(me, started - 3600);
        assert!(cli_run_over(d, tool, id, CliRun { pid: me, started: started - 3600 }));
        // 写坏了的、启动时间不是整数的不算登记
        std::fs::write(file(me), b"{").unwrap();
        assert_eq!(cli_run_among(d, tool, id, &[me]), None);
        std::fs::write(file(me), format!(r#"{{"v": 1, "tool": "agy", "id": "acct-1", "pid": {me}, "started": "soon"}}"#)).unwrap();
        assert_eq!(cli_run_among(d, tool, id, &[me]), None);
        // 工具一退出登记就删（bash 的 session_close）
        mark(me, started);
        std::fs::remove_file(file(me)).unwrap();
        assert!(cli_run_over(d, tool, id, run));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn a_live_cli_run_is_found_under_any_tool() {
        let root = std::env::temp_dir().join(format!("cca-runs-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let dir = |tool: &str| root.join(tool).join("accounts");
        let roots: Vec<(&str, String)> = ["claude", "codex", "agy"].iter().map(|t| (*t, dir(t).to_str().unwrap().into())).collect();
        let mark = |tool: &str, id: &str, pid: i64, started: i64| {
            let d = dir(tool).join(id);
            std::fs::create_dir_all(&d).unwrap();
            let j = dict! { "v" => 1, "tool" => tool, "id" => id, "pid" => pid, "started" => started, "since" => 1.5 };
            save_json(d.join(format!("cli-{pid}.json")).to_str().unwrap(), &V::Dict(j), Some(0o600), true).unwrap();
        };
        // 这个测试进程当还开着的那次会话的 cca；一个已经结束的进程当被 kill -9 的
        let me = i64::from(std::process::id());
        let started = proc_starts(&[me]).get(&me).copied().expect("问得到自己的启动时间");
        let mut child = std::process::Command::new("true").spawn().unwrap();
        let gone = i64::from(child.id());
        child.wait().unwrap();
        assert!(!cli_run_live_in(&roots, &[me, gone]), "还没有账号目录");
        mark("codex", "acct-1", gone, started);
        assert!(!cli_run_live_in(&roots, &[me, gone]), "登记还在、进程没了的不算");
        mark("claude", "acct-2", me, started + 60);
        assert!(!cli_run_live_in(&roots, &[me, gone]), "启动时间对不上的（进程号被重用了）不算");
        mark("agy", "acct-3", me, started);
        assert!(cli_run_live_in(&roots, &[gone, me]), "哪种工具的账号目录里登记的都算");
        assert!(!cli_run_live_in(&roots, &[gone]), "不在这几个进程里");
        assert!(!cli_run_live_in(&roots, &[]));
        // 登记里的账号目录名和它所在的目录对不上的不算
        std::fs::rename(dir("agy").join("acct-3"), dir("agy").join("acct-4")).unwrap();
        assert!(!cli_run_live_in(&roots, &[me]));
        std::fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn proc_scan_reads_a_proc_tree() {
        let root = std::env::temp_dir().join(format!("cca-proc-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);
        let put = |rel: &str, data: &[u8]| {
            let p = root.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(p, data).unwrap();
        };
        put("stat", b"cpu  1 2 3\nbtime 1700000000\nprocesses 5\n");
        // 进程名里有空格和括号；tty_nr 34819 = pts/3（主设备号 136，次设备号 3）
        put("42/stat", b"42 (my (odd) name) S 7 42 42 34819 42 4194304 0 0 0 0 150 50 0 0 20 0 1 0 12345 100 200\n");
        put("42/cmdline", b"/usr/bin/thing\0--flag\0value\0");
        put("43/stat", b"43 (sh) S 1 43 43 1025 43 0 0 0 0 0 7 3 0 0 20 0 1 0 250 1 1\n");
        put("43/cmdline", b"");
        put("44/stat", b"44 (kthread) S 2 0 0 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 5 0 0\n");
        put("44/cmdline", b"");
        put("45/stat", b"45 (short) S 1\n");
        put("45/cmdline", b"x");
        put("self/stat", b"ignored");
        let root = root.to_str().unwrap();
        let got = proc_scan_at(root, Some(&[42, 43, 44, 45, 99]), 100.0).unwrap();
        assert_eq!(got.len(), 3);
        assert_eq!(
            got[0],
            (42, ProcInfo { ppid: 7, tty: "pts/3".into(), cpu: 2.0, start: 1700000123, cmd: "/usr/bin/thing --flag value".into() })
        );
        assert_eq!(got[1], (43, ProcInfo { ppid: 1, tty: "tty1".into(), cpu: 0.1, start: 1700000002, cmd: String::new() }));
        assert_eq!(got[2].1.tty, "?");
        let mut all: Vec<i64> = proc_scan_at(root, None, 100.0).unwrap().into_iter().map(|(p, _)| p).collect();
        all.sort_unstable();
        assert_eq!(all, [42, 43, 44]);
        std::fs::write(format!("{root}/stat"), b"cpu 1\n").unwrap();
        assert!(proc_scan_at(root, Some(&[42]), 100.0).is_none());
        std::fs::write(format!("{root}/stat"), b"btime soon\n").unwrap();
        assert!(proc_scan_at(root, Some(&[42]), 100.0).is_none());
        std::fs::remove_dir_all(root).unwrap();
        assert!(proc_scan_at(root, Some(&[42]), 100.0).is_none());
    }
}
