//! 账号专属浏览器（Chrome）的资料：固定的资料、本机的备份和恢复、换一台 Mac 的导出和导入（docs/dev/browser.md）。
//!
//! 资料目录照旧是账号目录下的 `chrome`（`session.rs` 的 `profile_path`：按邮箱，改别名不变，不和别的账号、别的工具共用）。旁边：
//! - `browser.json`：这份资料的记录。编号第一次打开时定下，恢复、导入到别的 Mac 都跟着走；什么时候在哪台设备上建的、从哪导入的
//! - `browser-backups/<时间>/`：本机的备份。资料目录去掉缓存以后的一份拷贝（APFS 上是克隆，几乎不占地方）和 `backup.json`。
//!   Cookie 照旧是这台 Mac 的钥匙串里 Chrome 的密钥加密的，和资料目录本身一样：只在这台 Mac 上恢复得了。留最近的 `KEEP` 份
//!
//! 导出的文件是另一种（`pack.rs`）：Cookie 经无界面的 Chrome（`cdp.rs`）读成明文，和 Local Storage、书签一起用口令加密；导入时经
//! 那一台的 Chrome 写回去。都只在这个账号的 Chrome 关着的时候做（开着时磁盘上的不完整，换资料目录会被它写坏）：bash 拿着启动锁
//! 用 `chrome_pid` 确认过，这里再看一眼 `SingletonLock`。
//!
//! 没做成时 stdout 是一行 `原因码\t原因`、退出码 1（bash 的 `browser_fail` 把原因码当 `FAIL_CODE`）。

pub mod cdp;
pub mod pack;

use super::{arity, Cmd};
use crate::core::base::Lock;
use crate::core::model::{acct_id, adir, parse_key};
use crate::core::tool::{t, Tool};
use crate::py::fail::{exit, R};
use crate::py::fs::{self, load_quiet, makedirs_mode, save_json};
use crate::py::obj::{Dict, List, V};
use crate::py::time::{strftime_local, time};
use crate::py::{base64, json, path, rand};
use crate::{dict, out};
use std::io::{self, Read};

pub const CMDS: &[Cmd] = &[Cmd::all("browser-data", cmd_browser_data)];

/// 资料的记录（账号目录里）
const RECORD: &str = "browser.json";
/// 本机的备份（账号目录里）：`CCA_DIR_PRIVATE` 挡着三种工具读写，`cca restore` 的备份不带它
pub const BACKUPS: &str = "browser-backups";
/// 每个账号留几份备份（手动的、恢复和导入前自动的一起算；刚要恢复的那一份不删）
pub const KEEP: usize = 5;
/// 口令至少几个字符（bash 那边先查一遍，说得更早）
pub const PASS_MIN: usize = 8;
/// 导出的文件最大多大（读的时候也照它）
const FILE_MAX: u64 = 512 << 20;
/// 导出时 Local Storage 一共最多多大
const FILES_MAX: u64 = 256 << 20;

/// 没做成：stdout 一行 `原因码\t原因`，退出码 1
fn refuse<T>(code: &str, msg: impl AsRef<str>) -> R<T> {
    out!("{code}\t{}", msg.as_ref().replace(['\t', '\n'], " "));
    exit(1)
}

fn id_ok(s: &str) -> bool {
    s.len() == 16 && s.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
}

/// 备份的编号是它的时间：`20261216-101500`，同一秒里第二份是 `20261216-101500-2`（远程管理的 browser_restore、账号的状态里的
/// browser.backups 也照它认：remote/ops.rs、remote/status.rs）
pub(crate) fn stamp_ok(s: &str) -> bool {
    let (head, n) = match s.get(15..) {
        Some("") => (s, ""),
        Some(rest) if rest.starts_with('-') && rest.len() > 1 => (&s[..15], &rest[1..]),
        _ => return false,
    };
    let b = head.as_bytes();
    b.len() == 15
        && b[8] == b'-'
        && b.iter().enumerate().all(|(i, c)| i == 8 || c.is_ascii_digit())
        && n.bytes().all(|c| c.is_ascii_digit())
        && n.len() <= 3
}

/// 给人看的大小
pub fn size_text(n: u64) -> String {
    let n = n as f64;
    if n >= 1e9 {
        format!("{:.1} GB", n / 1e9)
    } else if n >= 1e6 {
        format!("{:.1} MB", n / 1e6)
    } else if n >= 1e3 {
        format!("{:.0} KB", n / 1e3)
    } else {
        format!("{n:.0} B")
    }
}

fn when(ts: f64) -> String {
    strftime_local("%Y-%m-%d %H:%M", ts)
}

/// 某个工具的账号目录（_gui state 一次看几种工具，不能用 `adir`）
fn dir_of(tool: &Tool, key: &str) -> String {
    path::join_all(&[&tool.sroot, "accounts", &acct_id(key, tool)])
}

// ---- 资料的记录 ----

/// 这份资料的记录：没有、读不出来、编号不像话都是 None
pub fn record_of(dir: &str) -> Option<Dict> {
    load_quiet(&path::join(dir, RECORD))?.as_dict().filter(|d| d.str("id").is_some_and(|i| id_ok(&i)))
}

/// 没有记录就建一份（第一次打开这个账号的 Chrome、第一次备份或导出时）：编号是新的随机数，记下是哪台设备、什么时候
pub fn ensure_record(key: &str) -> R<Dict> {
    let dir = adir(key);
    if let Some(d) = record_of(&dir) {
        return Ok(d);
    }
    let d = dict! {
        "v" => 1, "id" => rand::token_hex(8), "created" => time().floor(),
        "device" => super::remote::machine_name(), "from" => V::None,
    };
    save_json(&path::join(&dir, RECORD), &V::Dict(d.clone()), Some(0o600), false)?;
    Ok(d)
}

// ---- 备份 ----

pub struct Backup {
    pub id: String,
    pub at: f64,
    pub size: u64,
    pub files: u64,
    /// 为什么自动备份的：`restore`（恢复前）、`import`（导入前）；手动的是 None
    pub auto: Option<String>,
}

fn backups_dir(acc: &str) -> String {
    path::join(acc, BACKUPS)
}

/// 这个账号的备份，最新的在前；不完整的（没有 backup.json、编号不对）不算
pub fn backups(acc: &str) -> Vec<Backup> {
    let root = backups_dir(acc);
    let mut out: Vec<Backup> = fs::listdir_sorted(&root)
        .unwrap_or_default()
        .into_iter()
        .filter(|n| stamp_ok(n) && !path::islink(&path::join(&root, n)))
        .filter_map(|n| {
            let d = load_quiet(&path::join_all(&[&root, &n, "backup.json"]))?.as_dict()?;
            Some(Backup {
                at: d.get("at").and_then(|x| x.as_num())?,
                size: d.get("size").and_then(|x| x.as_int()).unwrap_or(0).max(0) as u64,
                files: d.get("files").and_then(|x| x.as_int()).unwrap_or(0).max(0) as u64,
                auto: d.str("auto").map(|s| s.to_string()),
                id: n,
            })
        })
        .collect();
    // 照备份的时间（不是编号的字：本地时间在夏令时结束时会往回走，-10 也排在 -9 前面），同一刻的照这一秒里的第几份
    out.sort_by(|a, b| b.at.total_cmp(&a.at).then_with(|| stamp_seq(&b.id).cmp(&stamp_seq(&a.id))));
    out
}

/// 备份时跳过的目录（任何一层）：缓存、崩溃报告、能再下载的组件。名字以 cache 结尾的（Cache、Code Cache、GPUCache、
/// GrShaderCache、component_crx_cache……）也跳过
const SKIP_DIRS: &[&str] = &[
    "CacheStorage",
    "Crashpad",
    "Safe Browsing",
    "blob_storage",
    "optimization_guide_model_store",
    "OptimizationHints",
    "screen_ai",
    "WidevineCdm",
    "OnDeviceHeadSuggestModel",
    "Download Service",
];

fn skip_dir(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with("cache") || SKIP_DIRS.contains(&name)
}

/// 顶层跳过的文件：正在用的标记（`Singleton*`，本来就是链接）、指标
fn skip_top_file(name: &str) -> bool {
    name.starts_with("Singleton")
        || name.starts_with("BrowserMetrics")
        || name.starts_with("CrashpadMetrics")
        || name == "RunningChromeVersion"
}

/// 把资料目录拷一份（APFS 上 `std::fs::copy` 是克隆）：跳过缓存、链接（从不跟着链接走）、不是普通文件的。返回 (字节数, 文件数)
fn clone_tree(src: &str, dst: &str, top: bool) -> R<(u64, u64)> {
    let (mut size, mut files) = (0u64, 0u64);
    for name in fs::listdir_sorted(src)? {
        let (s, d) = (path::join(src, &name), path::join(dst, &name));
        let Ok(m) = std::fs::symlink_metadata(&s) else { continue }; // 刚好没了
        let ft = m.file_type();
        if ft.is_dir() {
            if skip_dir(&name) {
                continue;
            }
            makedirs_mode(&d, 0o700)?;
            let (a, b) = clone_tree(&s, &d, false)?;
            size += a;
            files += b;
        } else if ft.is_file() {
            if top && skip_top_file(&name) {
                continue;
            }
            std::fs::copy(&s, &d)?;
            size += m.len();
            files += 1;
        }
    }
    Ok((size, files))
}

/// 资料目录里有没有东西可备份：Chrome 至少起过一次（`Local State`）或者有 Cookie
fn has_content(live: &str) -> bool {
    path::isfile(&path::join(live, "Local State")) || path::isfile(&path::join_all(&[live, "Default", "Cookies"]))
}

/// 编号是这一秒里的第几份（没有后缀的是第 1 份）
fn stamp_seq(id: &str) -> u32 {
    id.get(16..).and_then(|n| n.parse().ok()).unwrap_or(1)
}

/// 新的编号：这一秒的时间；这一秒里已经有了就接着往后编（-2、-3……，比这一秒里还在的都大）。清掉了的编号不再用：不然新的一份
/// 顶着旧的名字，看着像是早先的那一份
fn fresh_stamp(root: &str) -> String {
    let base = strftime_local("%Y%m%d-%H%M%S", time());
    let names = fs::listdir_sorted(root).unwrap_or_default();
    match names.iter().filter(|n| stamp_ok(n) && n.starts_with(&base)).map(|n| stamp_seq(n)).max() {
        Some(last) => format!("{base}-{}", last + 1),
        None => base,
    }
}

/// 做中转的临时目录（`browser-backups/.work-<进程号>-<第几个>`）：里面会有 Cookie，所以放在备份目录里（`CCA_DIR_PRIVATE` 挡着
/// 三种工具读写），离开作用域时删掉。换下来的资料目录另放（`.old-<进程号>`，`swap_in`），不归它删
struct Work(String);

static WORKS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

impl Work {
    fn new(acc: &str) -> R<Work> {
        let root = backups_dir(acc);
        makedirs_mode(&root, 0o700)?;
        fs::chmod(&root, 0o700)?;
        let n = WORKS.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let w = path::join(&root, &format!(".work-{}-{n}", std::process::id()));
        if path::lexists(&w) {
            fs::rmtree(&w)?;
        }
        makedirs_mode(&w, 0o700)?;
        Ok(Work(w))
    }

    fn at(&self, rel: &str) -> String {
        path::join(&self.0, rel)
    }
}

impl Drop for Work {
    fn drop(&mut self) {
        let _ = fs::rmtree(&self.0);
    }
}

/// 进程还在不在（没权限问它也算在）
fn alive(pid: i32) -> bool {
    // SAFETY: 信号 0 只是问一下
    pid > 0 && (unsafe { libc::kill(pid, 0) } == 0 || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}

/// 中途被打断（已经结束的进程）留下的：资料目录没了、换下来的那一份（`.old-<进程号>`）还在就换回去，别的删掉
fn tidy(acc: &str) -> R<()> {
    let live = path::join(acc, "chrome");
    let root = backups_dir(acc);
    let mut names = fs::listdir_sorted(&root).unwrap_or_default();
    names.reverse(); // 号大的（后来的）先
    for n in names {
        let (old, rest) = match (n.strip_prefix(".old-"), n.strip_prefix(".work-")) {
            (Some(r), _) => (true, r),
            (_, Some(r)) => (false, r),
            _ => continue,
        };
        let Some(pid) = rest.split('-').next().and_then(|p| p.parse::<i32>().ok()) else { continue };
        if alive(pid) {
            continue;
        }
        let p = path::join(&root, &n);
        if old && !path::lexists(&live) {
            std::fs::rename(&p, &live)?;
        } else {
            fs::rmtree(&p)?;
        }
    }
    Ok(())
}

/// 这台机器的主机名（Chrome 写进 `SingletonLock` 的那个，不截短）
fn host_name() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: buf 够长，最后一个字节留着是 0
    unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len() - 1) };
    let end = buf.iter().position(|b| *b == 0).unwrap_or(0);
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

/// 这份资料是不是正被一个 Chrome 用着：`SingletonLock` 指向这台机器上一个还在的、命令行里是这个资料目录的进程
fn in_use(live: &str) -> bool {
    let Ok(target) = std::fs::read_link(path::join(live, "SingletonLock")) else { return false };
    let target = target.to_string_lossy().into_owned();
    let Some((host, pid)) = target.rsplit_once('-') else { return true };
    let Ok(pid) = pid.parse::<i32>() else { return true };
    if host != host_name() || !alive(pid) {
        return false; // 别的机器上拷过来的、早就退出了的
    }
    let rows = super::session::ps_rows(&["-ww", "-o", "pid=,command=", "-p", &pid.to_string()], 5.0, None);
    match rows.into_iter().find(|(p, _)| *p == pid as i64) {
        Some((_, cmd)) => cmd.contains(live) || cmd.contains(&path::realpath(live)),
        None => true, // 问不出来：当它在用
    }
}

fn need_closed(live: &str) -> R<()> {
    if in_use(live) {
        return refuse("browser_open", format!("{} 的 Chrome 还开着：先退出它（在那个窗口里按 ⌘Q）再来", name_now()));
    }
    Ok(())
}

/// 给人看的账号名（别名，没有别名是邮箱）：refuse 里用，调用方已经核对过账号
fn name_now() -> String {
    NAME.with(|n| n.borrow().clone())
}

thread_local! {
    static NAME: std::cell::RefCell<String> = const { std::cell::RefCell::new(String::new()) };
}

/// 备份一份：资料目录里没东西时是 None。keep：清理旧的时不删的那一份（刚要恢复的）
fn make_backup(key: &str, auto: Option<&str>, keep: Option<&str>) -> R<Option<(Backup, usize)>> {
    let acc = adir(key);
    let live = path::join(&acc, "chrome");
    if !has_content(&live) {
        return Ok(None);
    }
    let work = Work::new(&acc)?;
    let prof = work.at("profile");
    makedirs_mode(&prof, 0o700)?;
    let (size, files) = clone_tree(&live, &prof, true)?;
    let rec = ensure_record(key)?;
    let root = backups_dir(&acc);
    let id = fresh_stamp(&root);
    let at = time();
    let meta = dict! {
        "v" => 1, "id" => &*id, "at" => at, "size" => size as i64, "files" => files as i64,
        "auto" => auto.map_or(V::None, V::from), "device" => super::remote::machine_name(), "profile" => rec.at("id"),
    };
    save_json(&work.at("backup.json"), &V::Dict(meta), Some(0o600), false)?;
    std::fs::rename(&work.0, path::join(&root, &id))?;
    let mut pruned = 0;
    for b in backups(&acc).iter().skip(KEEP) {
        if Some(b.id.as_str()) != keep {
            fs::rmtree(&path::join(&root, &b.id))?;
            pruned += 1;
        }
    }
    Ok(Some((Backup { id, at, size, files, auto: auto.map(String::from) }, pruned)))
}

/// 照编号挑一份备份：`latest`（或者不写）是最新的，1、2……是第几新的，别的是备份的编号
fn pick(acc: &str, which: &str) -> Option<Backup> {
    let mut list = backups(acc);
    let i = match which {
        "" | "latest" => 0,
        n if n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()) => n.parse::<usize>().ok()?.checked_sub(1)?,
        id => list.iter().position(|b| b.id == id)?,
    };
    (i < list.len()).then(|| list.swap_remove(i))
}

/// 换上新的资料目录（new 和它在同一个文件系统上：都在账号目录里）：原来的先挪到 `browser-backups/.old-<进程号>`（出错时挪回去；
/// 进程中途没了，下次 `tidy` 挪回去），换好了再删掉
fn swap_in(acc: &str, new: &str) -> R<()> {
    let live = path::join(acc, "chrome");
    let old = path::join(&backups_dir(acc), &format!(".old-{}", std::process::id()));
    if path::lexists(&old) {
        fs::rmtree(&old)?;
    }
    if path::lexists(&live) {
        std::fs::rename(&live, &old)?;
    }
    if let Err(e) = std::fs::rename(new, &live) {
        if path::lexists(&old) && !path::lexists(&live) {
            let _ = std::fs::rename(&old, &live);
        }
        return Err(e.into());
    }
    fs::chmod(&live, 0o700)?;
    if path::lexists(&old) {
        fs::rmtree(&old)?;
    }
    Ok(())
}

/// 恢复、导入以后：各份资料标成上次是正常退出的（不弹「Chrome 未正确关闭，要恢复页面吗」），再照常写账号专属的偏好
fn after_swap(key: &str) -> R<()> {
    let live = path::join(&adir(key), "chrome");
    for name in fs::listdir_sorted(&live)? {
        let p = path::join_all(&[&live, &name, "Preferences"]);
        if !path::isfile(&p) || path::islink(&p) {
            continue;
        }
        let Some(data) = load_quiet(&p).and_then(|v| v.as_dict()) else { continue };
        let prof = match data.get("profile").and_then(|v| v.as_dict()) {
            Some(d) => d,
            None => {
                let d = Dict::new();
                data.set("profile", d.clone());
                d
            }
        };
        prof.set("exit_type", "Normal");
        prof.set("exited_cleanly", true);
        save_json(&p, &V::Dict(data), Some(0o600), false)?;
    }
    super::session::browser_profile(key, true)
}

/// 新建的资料（第一次打开时没有 Preferences、导入时建的）先写进去的偏好：关掉 Chrome 自己的登录和同步（网页上登录照旧；
/// 不然账号的浏览历史、密码会同步进某个 Google 账号，几个账号经它连在一起），不显示欢迎页。已有的资料不改（可能已经登录了
/// Chrome：改了会被登出）。`allowed_on_next_startup` 也要写：Chrome 起来时拿它盖掉 `allowed`（2026-12-16 实测）
pub fn fresh_prefs(data: &Dict) {
    let sub = |k: &str| match data.get(k).and_then(|v| v.as_dict()) {
        Some(d) => d,
        None => {
            let d = Dict::new();
            data.set(k, d.clone());
            d
        }
    };
    let signin = sub("signin");
    signin.set("allowed", false);
    signin.set("allowed_on_next_startup", false);
    sub("browser").set("has_seen_welcome_page", true);
}

// ---- 导出、导入 ----

/// 导出带上的文件：书签、Local Storage（`Default/Local Storage/leveldb` 里除了锁和日志的）。历史、缓存、保存的密码、扩展不带
fn export_files(live: &str) -> R<Vec<(String, Vec<u8>)>> {
    let mut out = Vec::new();
    let mut total = 0u64;
    let mut take = |rel: String, p: &str| -> R<()> {
        let m = std::fs::symlink_metadata(p)?;
        if !m.file_type().is_file() {
            return Ok(());
        }
        total += m.len();
        if total > FILES_MAX {
            return refuse(
                "browser_big",
                format!("这个账号浏览器里的 Local Storage 太大了（超过 {}），没导出", size_text(FILES_MAX)),
            );
        }
        out.push((rel, std::fs::read(p)?));
        Ok(())
    };
    let bm = path::join_all(&[live, "Default", "Bookmarks"]);
    if path::lexists(&bm) {
        take("Default/Bookmarks".into(), &bm)?;
    }
    let ls = path::join_all(&[live, "Default", "Local Storage", "leveldb"]);
    if path::isdir(&ls) && !path::islink(&ls) {
        for n in fs::listdir_sorted(&ls)? {
            if leveldb_name_ok(&n) {
                take(format!("Default/Local Storage/leveldb/{n}"), &path::join(&ls, &n))?;
            }
        }
    }
    Ok(out)
}

/// Local Storage 的文件名：数据、清单、CURRENT 这些；锁（LOCK）和日志（LOG、LOG.old）不要
fn leveldb_name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && !matches!(n, "LOCK" | "LOG" | "LOG.old")
        && !n.starts_with('.')
}

/// 导入时认的文件路径（别的一概不写：文件是别人给的）
fn import_path_ok(rel: &str) -> bool {
    rel == "Default/Bookmarks" || rel.strip_prefix("Default/Local Storage/leveldb/").is_some_and(leveldb_name_ok)
}

/// Chrome 的主程序：/Applications 或者 ~/Applications 里的 Google Chrome。测试里（HOME 不是这个用户的）认 `CCA_CHROME_APP`，
/// 给了就只用它，不往下找真的
fn chrome_binary() -> R<String> {
    let given = std::env::var("CCA_CHROME_APP").ok().filter(|a| !a.is_empty() && super::dock::home_swapped());
    let apps = match given {
        Some(a) => vec![a],
        None => vec!["/Applications/Google Chrome.app".to_string(), path::expanduser("~/Applications/Google Chrome.app")],
    };
    for app in apps {
        if path::isdir(&app) {
            if let Some((_, bin)) = super::session::app_binary(&app)? {
                return Ok(bin);
            }
        }
    }
    refuse("no_chrome", "没装 Google Chrome：导出、导入要经它读写 Cookie")
}

/// 口令（stdin 上的全部；末尾的换行不算）
fn read_pass() -> R<Vec<u8>> {
    let mut buf = Vec::new();
    io::stdin().take(4096).read_to_end(&mut buf)?;
    while buf.last().is_some_and(|b| *b == b'\n' || *b == b'\r') {
        buf.pop();
    }
    Ok(buf)
}

/// 起无界面的 Chrome 读 udd 里的 Cookie：(Chrome 的版本, Cookie)
fn read_cookies(chrome: &str, udd: &str, log: &str) -> R<(String, Vec<Dict>)> {
    let mut c = cdp::Chrome::launch(chrome, udd, log)?;
    let version = c.call("Browser.getVersion", Dict::new())?.str("product").map(|s| s.to_string()).unwrap_or_default();
    let got = c.call("Storage.getCookies", Dict::new())?.list("cookies").unwrap_or_default();
    c.close()?;
    Ok((version, got.items().into_iter().filter_map(|x| x.as_dict()).collect()))
}

/// 导出：这个账号的 Cookie（明文）、书签、Local Storage，用口令封进 file（只给自己读写）
fn export(key: &str, file: &str, force: bool, pass: &[u8]) -> R<(usize, usize, u64)> {
    if String::from_utf8_lossy(pass).chars().count() < PASS_MIN {
        return refuse("browser_short", format!("口令至少 {PASS_MIN} 个字符"));
    }
    let acc = adir(key);
    let live = path::join(&acc, "chrome");
    let jar = path::join_all(&[&live, "Default", "Cookies"]);
    if !path::isfile(&jar) || path::islink(&jar) {
        return refuse("browser_empty", format!("{} 的浏览器里还没有登录状态（没有 Cookie），没什么可导出的", name_now()));
    }
    need_closed(&live)?;
    let file = path::abspath(file);
    if path::isdir(&file) {
        return refuse("browser_exists", format!("{file} 是个文件夹：写上文件名"));
    }
    if path::lexists(&file) && !force {
        return refuse("browser_exists", format!("{file} 已经有了：换个名字，或者加 --force 覆盖"));
    }
    let chrome = chrome_binary()?;
    let rec = ensure_record(key)?;
    let work = Work::new(&acc)?;
    let udd = work.at("udd");
    makedirs_mode(&path::join(&udd, "Default"), 0o700)?;
    std::fs::copy(&jar, path::join_all(&[&udd, "Default", "Cookies"]))?;
    let journal = format!("{jar}-journal");
    if std::fs::metadata(&journal).is_ok_and(|m| m.is_file() && m.len() > 0) {
        std::fs::copy(&journal, path::join_all(&[&udd, "Default", "Cookies-journal"]))?;
        // 上次没关好：和数据库一起才完整
    }
    let (version, got) = read_cookies(&chrome, &udd, &work.at("chrome.log"))?;
    let cookies: Vec<V> = got.iter().filter_map(cdp::cookie_param).map(V::Dict).collect();
    if cookies.is_empty() {
        // 钥匙串打不开时 Chrome 解不开原来的 Cookie，读出来是空的：别导出一份空的让人以为带走了登录
        return refuse(
            "browser_empty",
            format!("Chrome 没读出 {} 的 Cookie（还没登录过，或者这台 Mac 的钥匙串打不开）", name_now()),
        );
    }
    let files = export_files(&live)?;
    let (alias, email) = parse_key(key);
    let n_cookies = cookies.len();
    let n_files = files.len();
    let payload = dict! {
        "v" => 1, "tool" => t().name, "email" => &*email, "alias" => &*alias,
        "profile" => dict! { "id" => rec.at("id"), "created" => rec.at("created"), "device" => rec.at("device") },
        "made" => time(), "device" => super::remote::machine_name(), "chrome" => &*version,
        "cookies" => V::List(List::from_vec(cookies)),
        "files" => V::List(List::from_vec(
            files.into_iter().map(|(p, b)| V::Dict(dict! { "path" => &*p, "data" => base64::b64encode(&b) })).collect(),
        )),
    };
    let sealed = pack::seal(pass, json::dumps(&V::Dict(payload), json::LINE).as_bytes())?;
    let tmp = format!("{file}.cca-{}.tmp", std::process::id());
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        f.write_all(&sealed)?;
        fs::fsync(&f)?;
    }
    if let Err(e) = std::fs::rename(&tmp, &file) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok((n_cookies, n_files, sealed.len() as u64))
}

/// 读导出的文件：打不开就说为什么、停下
fn read_payload(file: &str, pass: &[u8]) -> R<Dict> {
    let m = match std::fs::metadata(file) {
        Ok(m) if m.is_file() => m,
        _ => return refuse("browser_foreign", format!("没有这个文件：{file}")),
    };
    if m.len() > FILE_MAX {
        return refuse("browser_foreign", format!("{file} 太大了，不是 cca 导出的浏览器资料"));
    }
    let data = std::fs::read(file)?;
    let raw = match pack::open(pass, &data)? {
        Ok(raw) => raw,
        Err(pack::Bad::NotOurs) => return refuse("browser_foreign", format!("{file} 不是 cca 导出的浏览器资料")),
        Err(pack::Bad::Newer) => return refuse("browser_newer", "这份是更新的 cca 导出的：先更新这台的 cca（cca update）"),
        Err(pack::Bad::Pass) => return refuse("browser_pass", "口令不对（或者文件不完整、被改过）"),
    };
    let ok = json::loads(&String::from_utf8_lossy(&raw)).ok().and_then(|v| v.as_dict()).filter(|d| {
        d.get("v").and_then(|v| v.as_int()) == Some(1)
            && d.str("tool").is_some()
            && d.str("email").is_some()
            && d.list("cookies").is_some()
            && d.list("files").is_some()
    });
    match ok {
        Some(d) => Ok(d),
        None => refuse("browser_newer", "这份文件的内容这一版 cca 认不出：先更新这台的 cca（cca update）"),
    }
}

/// 导入：在临时的资料目录里经无界面的 Chrome 写好 Cookie（用这台 Mac 的密钥加密），再起一次核对读得回来，放进书签、
/// Local Storage，现在的资料先自动备份一份，换上。返回 (写进去的 Cookie 数, 过期没写的, 没收下的, 自动备份)
fn import(key: &str, d: &Dict) -> R<(usize, usize, usize, Option<Backup>)> {
    let acc = adir(key);
    let live = path::join(&acc, "chrome");
    need_closed(&live)?;
    let chrome = chrome_binary()?;
    let now = time();
    let mut params = Vec::new();
    let mut expired = 0;
    for c in d.list("cookies").unwrap_or_default().items() {
        let Some(p) = c.as_dict().and_then(|c| cdp::cookie_param(&c)) else { continue };
        if p.get("expires").and_then(|e| e.as_num()).is_some_and(|e| e <= now) {
            expired += 1;
            continue;
        }
        params.push(p);
    }
    let mut files = Vec::new();
    for f in d.list("files").unwrap_or_default().items() {
        let Some(f) = f.as_dict() else { continue };
        let (Some(rel), Some(data)) = (f.str("path"), f.str("data")) else { continue };
        if !import_path_ok(&rel) {
            continue; // 不认识的路径一概不写
        }
        let Ok(bytes) = base64::b64decode(&data, true) else { return refuse("browser_foreign", "文件里的数据坏了") };
        files.push((rel.to_string(), bytes));
    }
    let work = Work::new(&acc)?;
    // 1. 临时的资料目录里写 Cookie
    let udd = work.at("udd");
    makedirs_mode(&udd, 0o700)?;
    let mut c = cdp::Chrome::launch(&chrome, &udd, &work.at("chrome.log"))?;
    let mut refused = 0;
    if !params.is_empty() {
        let all = dict! { "cookies" => V::List(List::from_vec(params.iter().cloned().map(V::Dict).collect())) };
        if c.call("Storage.setCookies", all).is_err() {
            // 有一条它不收（整批都不收）：一条一条来，数一数哪些没收下
            for p in &params {
                if c.call("Storage.setCookies", dict! { "cookies" => V::List(crate::list![p.clone()]) }).is_err() {
                    refused += 1;
                }
            }
        }
    }
    let set = c.call("Storage.getCookies", Dict::new())?.list("cookies").map_or(0, |l| l.len());
    c.close()?;
    let jar = path::join_all(&[&udd, "Default", "Cookies"]);
    if set > 0 && !path::isfile(&jar) {
        return refuse("browser_chrome", "Chrome 没把 Cookie 写进磁盘");
    }
    // 2. 核对：拷一份，再起一次读回来（Chrome 退出时才写完：读得回来才算）
    if set > 0 {
        let check = work.at("check");
        makedirs_mode(&path::join(&check, "Default"), 0o700)?;
        std::fs::copy(&jar, path::join_all(&[&check, "Default", "Cookies"]))?;
        let (_, back) = read_cookies(&chrome, &check, &work.at("chrome.log"))?;
        if back.len() < set {
            return refuse(
                "browser_chrome",
                format!("核对时 Chrome 只读回 {} 条 Cookie（写进去的是 {set} 条）：没换上", back.len()),
            );
        }
    }
    // 3. 新的资料目录：Cookie、书签、Local Storage，别的等 Chrome 第一次起来时自己建
    let new = work.at("new");
    makedirs_mode(&path::join(&new, "Default"), 0o700)?;
    fs::chmod(&new, 0o700)?;
    if set > 0 {
        std::fs::rename(&jar, path::join_all(&[&new, "Default", "Cookies"]))?;
        let journal = format!("{jar}-journal");
        if std::fs::metadata(&journal).is_ok_and(|m| m.len() > 0) {
            std::fs::rename(&journal, path::join_all(&[&new, "Default", "Cookies-journal"]))?;
        }
    }
    for (rel, bytes) in &files {
        let p = path::join(&new, rel);
        makedirs_mode(&path::dirname(&p), 0o700)?;
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&p)?.write_all(bytes)?;
    }
    // 4. 现在的先备份一份，换上
    let _lock = Lock::acquire()?;
    let auto = make_backup(key, Some("import"), None)?.map(|(b, _)| b);
    swap_in(&acc, &new)?;
    after_swap(key)?;
    // 5. 记录：编号跟着这份资料走，记下从哪来的
    let rec = ensure_record(key)?;
    if let Some(p) = d.dict("profile") {
        if let Some(id) = p.str("id").filter(|i| id_ok(i)) {
            rec.set("id", &*id);
            for k in ["created", "device"] {
                if let Some(v) = p.get(k).filter(|v| v.isinstance_num() || v.is_str()) {
                    rec.set(k, v);
                }
            }
        }
    }
    rec.set(
        "from",
        dict! { "device" => d.get("device").unwrap_or(V::None), "made" => d.get("made").unwrap_or(V::None), "at" => now.floor() },
    );
    save_json(&path::join(&acc, RECORD), &V::Dict(rec), Some(0o600), false)?;
    Ok((set, expired, refused, auto))
}

// ---- 给人看、给界面的 ----

fn auto_text(a: Option<&str>) -> &'static str {
    match a {
        Some("restore") => "恢复前自动备份",
        Some("import") => "导入前自动备份",
        Some(_) => "自动备份",
        None => "手动备份",
    }
}

/// `cca [codex|agy] browser [账号]`：这份资料的记录和备份
fn status(key: &str) -> R<()> {
    let acc = adir(key);
    let live = path::join(&acc, "chrome");
    let tool = t();
    out!("{} 账号「{}」的浏览器资料", tool.label, name_now());
    match record_of(&acc) {
        Some(r) => {
            let made = r.get("created").and_then(|x| x.as_num()).map(when).unwrap_or_default();
            out!(
                "  资料编号  {}（{} 在 {} 上建的）",
                r.at("id").py_str(),
                made,
                r.get("device").map_or(String::new(), |d| d.py_str())
            );
            if let Some(f) = r.dict("from") {
                let made = f.get("made").and_then(|x| x.as_num()).map(when).unwrap_or_default();
                let at = f.get("at").and_then(|x| x.as_num()).map(when).unwrap_or_default();
                out!(
                    "  导入自    {} 在 {} 上导出的那一份（{} 导入）",
                    made,
                    f.get("device").map_or(String::new(), |d| d.py_str()),
                    at
                );
            }
        }
        None if has_content(&live) => out!("  资料编号  还没定（下次打开这个账号的 Chrome、备份或导出时定下）"),
        None => out!("  还没用过：第一次打开这个账号的浏览器（{} web）时建", tool.cmd),
    }
    let list = backups(&acc);
    if list.is_empty() {
        out!("  备份      还没有（{} browser backup {}）", tool.cmd, crate::py::text::sh_quote(&name_now()));
    } else {
        out!("  备份（最多留 {KEEP} 份）");
        for (i, b) in list.iter().enumerate() {
            out!("    {}  {}  {:>8}  {}", i + 1, when(b.at), size_text(b.size), auto_text(b.auto.as_deref()));
        }
    }
    Ok(())
}

/// `_gui state` 账号的 `browser`（PROTOCOL 2.2）：只读，不建记录
pub fn state_view(tool: &Tool, key: &str) -> V {
    let acc = dir_of(tool, key);
    let rec = record_of(&acc);
    let num = |d: &Dict, k: &str| d.get(k).and_then(|x| x.as_num()).map_or(V::None, |x| V::Int(x.floor() as i64));
    let from = rec.as_ref().and_then(|r| r.dict("from")).map_or(V::None, |f| {
        V::Dict(dict! { "device" => f.get("device").filter(|d| d.is_str()).unwrap_or(V::None), "made_epoch" => num(&f, "made"), "at_epoch" => num(&f, "at") })
    });
    let list: Vec<V> = backups(&acc)
        .into_iter()
        .map(|b| {
            V::Dict(dict! {
                "id" => &*b.id, "at_epoch" => b.at.floor() as i64, "size" => b.size as i64, "files" => b.files as i64,
                "auto" => b.auto.as_deref().map_or(V::None, V::from),
            })
        })
        .collect();
    V::Dict(dict! {
        "id" => rec.as_ref().map_or(V::None, |r| r.at("id")),
        "created_epoch" => rec.as_ref().map_or(V::None, |r| num(r, "created")),
        "device" => rec.as_ref().and_then(|r| r.get("device")).filter(|d| d.is_str()).unwrap_or(V::None),
        "from" => from,
        "used" => has_content(&path::join(&acc, "chrome")),
        "keep" => KEEP as i64,
        "backups" => V::List(List::from_vec(list)),
    })
}

/// py browser-data status|backup|pick|restore|export|peek|import …（bash 的 cmd_browser_data）：
/// - `status 账号`：给人看的几行
/// - `backup 账号`：编号、大小、文件数、清掉了几份旧的
/// - `pick 账号 [latest|第几新|编号]`：编号、时间、大小、为什么（恢复前给人确认）
/// - `restore 账号 [latest|第几新|编号]`：编号、时间、自动备份的编号（没有是空行）
/// - `export 账号 文件 [--force]`（口令在 stdin）：文件、Cookie 数、文件数、大小
/// - `peek 文件`（口令在 stdin）：工具、邮箱、别名、导出的时间、哪台设备、Cookie 数
/// - `import 账号 文件`（口令在 stdin）：写进去的 Cookie 数、过期的、没收下的、自动备份的编号（没有是空行）
pub fn cmd_browser_data(args: &[String]) -> R<()> {
    arity("cmd_browser_data", args, 2, 4)?;
    let op = args[0].as_str();
    if op == "peek" {
        let pass = read_pass()?;
        let d = read_payload(&args[1], &pass)?;
        let made = d.get("made").and_then(|x| x.as_num()).map(when).unwrap_or_default();
        let s = |k: &str| d.get(k).map_or(String::new(), |v| v.py_str()).replace(['\t', '\n', '\r'], " ");
        out!(
            "{}\n{}\n{}\n{made}\n{}\n{}",
            s("tool"),
            s("email"),
            s("alias"),
            s("device"),
            d.list("cookies").map_or(0, |l| l.len())
        );
        return Ok(());
    }
    let key = args[1].as_str();
    let (alias, email) = parse_key(key);
    NAME.with(|n| *n.borrow_mut() = if alias.is_empty() { email.clone() } else { alias.clone() });
    let acc = adir(key);
    {
        let _lock = Lock::acquire()?;
        let (_, table, _) = crate::core::ctx::ctx()?;
        super::table::need(&table, key)?;
        if crate::core::model::is_api(&table.at(key)) {
            return refuse("api_account", format!("{} 是第三方 API 账号：没有账号专属的浏览器", name_now()));
        }
        tidy(&acc)?;
    }
    let live = path::join(&acc, "chrome");
    match op {
        "status" => status(key),
        "backup" => {
            need_closed(&live)?;
            let _lock = Lock::acquire()?;
            match make_backup(key, None, None)? {
                Some((b, pruned)) => {
                    out!("{}\n{}\n{}\n{pruned}", b.id, size_text(b.size), b.files);
                    Ok(())
                }
                None => refuse("browser_empty", format!("{} 的浏览器还没用过，没什么可备份的", name_now())),
            }
        }
        "pick" | "restore" => {
            let which = super::arg(args, 2, "latest");
            let Some(b) = pick(&acc, which) else {
                return refuse("browser_none", format!("{} 没有这份备份（{which}）", name_now()));
            };
            if op == "pick" {
                out!("{}\n{}\n{}\n{}", b.id, when(b.at), size_text(b.size), auto_text(b.auto.as_deref()));
                return Ok(());
            }
            need_closed(&live)?;
            let _lock = Lock::acquire()?;
            let auto = make_backup(key, Some("restore"), Some(&b.id))?;
            let work = Work::new(&acc)?;
            let new = work.at("new");
            makedirs_mode(&new, 0o700)?;
            clone_tree(&path::join_all(&[&backups_dir(&acc), &b.id, "profile"]), &new, true)?;
            swap_in(&acc, &new)?;
            after_swap(key)?;
            out!("{}\n{}\n{}", b.id, when(b.at), auto.map_or(String::new(), |(a, _)| a.id));
            Ok(())
        }
        "export" => {
            let file = super::arg(args, 2, "");
            let force = match super::arg(args, 3, "") {
                "" => false,
                "--force" => true,
                x => return refuse("browser_usage", format!("不认识的参数：{x}")),
            };
            if file.is_empty() {
                return refuse("browser_usage", "要写上导出到哪个文件");
            }
            let pass = read_pass()?;
            let (cookies, files, size) = export(key, file, force, &pass)?;
            out!("{}\n{cookies}\n{files}\n{}", path::abspath(file), size_text(size));
            Ok(())
        }
        "import" => {
            let file = super::arg(args, 2, "");
            let pass = read_pass()?;
            let d = read_payload(file, &pass)?;
            let tool = d.str("tool").unwrap_or_default();
            if &*tool != t().name {
                return refuse("browser_mismatch", format!("这份是别的工具的账号的（{tool}），不是 {} 账号的", t().label));
            }
            let theirs = d.str("email").unwrap_or_default().to_lowercase();
            if email.is_empty() || theirs != email.to_lowercase() {
                return refuse("browser_mismatch", format!("这份是 {theirs} 的浏览器资料，不是 {} 的", name_now()));
            }
            let (set, expired, refused, auto) = import(key, &d)?;
            out!("{set}\n{expired}\n{refused}\n{}", auto.map_or(String::new(), |a| a.id));
            Ok(())
        }
        _ => refuse("browser_usage", format!("不认识的操作：{op}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stamps() {
        assert!(stamp_ok("20261216-101500") && stamp_ok("20261216-101500-2") && stamp_ok("20261216-101500-12"));
        for bad in
            ["20261216101500", "20261216-10150", "2026121a-101500", "20261216-101500-", "20261216-101500-x", ".work-12", "../x"]
        {
            assert!(!stamp_ok(bad), "{bad}");
        }
        assert_eq!((stamp_seq("20261216-101500"), stamp_seq("20261216-101500-2"), stamp_seq("20261216-101500-12")), (1, 2, 12));
    }

    #[test]
    fn caches_are_left_out_but_logins_are_not() {
        for d in [
            "Cache",
            "Code Cache",
            "GPUCache",
            "GrShaderCache",
            "DawnWebGPUCache",
            "component_crx_cache",
            "CacheStorage",
            "Crashpad",
        ] {
            assert!(skip_dir(d), "{d}");
        }
        for d in ["Default", "Local Storage", "IndexedDB", "Session Storage", "Service Worker", "Network", "databases"] {
            assert!(!skip_dir(d), "{d}");
        }
        assert!(skip_top_file("SingletonLock") && skip_top_file("BrowserMetrics-spare.pma") && !skip_top_file("Local State"));
    }

    #[test]
    fn imports_write_only_known_paths() {
        assert!(import_path_ok("Default/Bookmarks"));
        assert!(import_path_ok("Default/Local Storage/leveldb/000003.log"));
        assert!(import_path_ok("Default/Local Storage/leveldb/MANIFEST-000001"));
        for bad in [
            "Default/Local Storage/leveldb/../../../.ssh/authorized_keys",
            "Default/Local Storage/leveldb/LOCK",
            "Default/Local Storage/leveldb/",
            "Default/Cookies",
            "Default/Preferences",
            "../x",
            "/etc/passwd",
            "Default/Local Storage/leveldb/a/b",
        ] {
            assert!(!import_path_ok(bad), "{bad}");
        }
    }

    #[test]
    fn sizes() {
        assert_eq!(size_text(512), "512 B");
        assert_eq!(size_text(12_345), "12 KB");
        assert_eq!(size_text(12_345_678), "12.3 MB");
        assert_eq!(size_text(2_500_000_000), "2.5 GB");
    }
}
