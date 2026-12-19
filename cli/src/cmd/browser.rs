//! 账号专属浏览器（默认 `CCA-Chromium`，Intel Mac 未装时回退 `Google Chrome`）的资料：固定的资料与硬件指纹身份、本机的备份和恢复、
//! 换一台 Mac 的离线重加密导出和导入（docs/dev/browser.md）。
//!
//! 资料目录照旧是账号目录下的 `chrome`（`session.rs` 的 `profile_path`：按邮箱，改别名不变，不和别的账号、别的工具共用）。旁边：
//! - `browser.json`：这份资料的记录。编号与 `fingerprint`（种子 + Apple Silicon 硬件档位）第一次定下，恢复、导入到别的 Mac 都跟着走
//! - `browser-backups/<时间>/`：本机的备份。资料目录去掉缓存以后的一份拷贝（APFS 上是克隆，几乎不占地方）和 `backup.json`。
//!   留最近的 `KEEP` 份
//!
//! `CCA-Chromium` 下 Cookie 由钥匙串托管的 256-bit 主密钥（`cookies.rs`）加密成 `v11`/`v10` SQLite 行：跨 Mac 导出与导入全程纯离线
//! 重加密（零 CDP 进程），一并带上书签、Local Storage、IndexedDB、Session Storage 与固定指纹；旧版 Google Chrome 资料首次切换时自动经
//! 本机无界面 Chrome 无损迁入（留一份 `migrate` 自动备份）；Intel Mac 回退本机 Chrome 时照旧走无界面 `cdp.rs`。
//!
//! 没做成时 stdout 是一行 `原因码\t原因`、退出码 1（bash 的 `browser_fail` 把原因码当 `FAIL_CODE`）。

pub mod cdp;
pub mod config;
pub mod cookies;
pub mod identity;
pub mod kernel;
pub mod license;
pub mod pack;
pub mod setup;

use super::team::commercial::resolve_in;
use super::team::plans::Paint;
use super::{arity, Cmd};
use crate::core::base::{Lock, RO};
use crate::core::model::{acct_id, adir, parse_key};
use crate::core::tool::{t, Tool};
use crate::py::fail::{die, exit, Fail, R};
use crate::py::fs::{self, load_quiet, makedirs_mode, save_json};
use crate::py::obj::{Dict, List, V};
use crate::py::time::{strftime_local, time};
use crate::py::{base64, json, path, rand};
use crate::{dict, err, out};
use std::io::{self, Read};

pub const CMDS: &[Cmd] = &[
    Cmd::all("browser-data", cmd_browser_data),
    Cmd::all("browser-kernel", kernel::cmd_browser_kernel),
    Cmd::all("browser-setup", setup::cmd_browser_setup),
];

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

/// 没有记录就建一份（第一次打开这个账号的浏览器、第一次备份或导出时）：编号与固定 Apple Silicon 硬件指纹一次定下；
/// 旧版本建的 `browser.json` 还没有 `fingerprint` 或仍是旧版默认噪声策略时顺手补齐升级（`CCA_RO` 只读模式下不写文件）
pub fn ensure_record(key: &str) -> R<Dict> {
    let dir = adir(key);
    if let Some(d) = record_of(&dir) {
        if !*RO {
            let upgraded = match d.dict("fingerprint") {
                Some(fp) => match identity::valid_fingerprint(&fp) {
                    Some(norm) if !V::Dict(norm.clone()).py_eq(&V::Dict(fp)) => Some(norm),
                    Some(_) => None,
                    None => Some(identity::sample_apple_silicon_fingerprint()),
                },
                None => Some(identity::sample_apple_silicon_fingerprint()),
            };
            if let Some(new_fp) = upgraded {
                d.set("fingerprint", new_fp);
                save_json(&path::join(&dir, RECORD), &V::Dict(d.clone()), Some(0o600), false)?;
            }
        }
        return Ok(d);
    }
    let d = dict! {
        "v" => 1,
        "id" => rand::token_hex(8),
        "created" => time().floor(),
        "device" => super::remote::machine_name(),
        "from" => V::None,
        "fingerprint" => identity::sample_apple_silicon_fingerprint(),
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

/// 顶层跳过的文件：正在用的标记（`Singleton*`，本来就是链接）、冷启动瞬态身份文件、指标
fn skip_top_file(name: &str) -> bool {
    name.starts_with("Singleton")
        || name.starts_with("BrowserMetrics")
        || name.starts_with("CrashpadMetrics")
        || (name.starts_with(".oscrypt-") && name.ends_with(".key"))
        || name == "RunningChromeVersion"
        || name == "cca-identity.json"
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

/// 资料目录里有没有东西可备份：浏览器至少起过一次（`Local State`）或者有 Cookie
fn has_content(live: &str) -> bool {
    path::isfile(&path::join(live, "Local State"))
        || path::isfile(&path::join_all(&[live, "Default", "Cookies"]))
        || path::isfile(&path::join_all(&[live, "Default", "Network", "Cookies"]))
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

/// 中途被打断（已经结束的进程）留下的：资料目录没了、换下来的那一份（`.old-<进程号>`）还在就换回去，别的连过期 `.oscrypt-*.key` 一起删掉
fn tidy(acc: &str) -> R<()> {
    let live = path::join(acc, "chrome");
    let root = backups_dir(acc);
    let now = time();
    let mut names = fs::listdir_sorted(&root).unwrap_or_default();
    names.reverse(); // 号大的（后来的）先
    for n in names {
        if n.starts_with(".oscrypt-") && n.ends_with(".key") {
            let p = path::join(&root, &n);
            if std::fs::symlink_metadata(&p).is_ok_and(|st| {
                use std::os::unix::fs::MetadataExt;
                now - (st.mtime() as f64) > 120.0
            }) {
                let _ = std::fs::remove_file(&p);
            }
            continue;
        }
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
    let browser = sub("browser");
    browser.set("has_seen_welcome_page", true);
    browser.set("check_default_browser", false);
    data.set("credentials_enable_service", false);
    sub("profile").set("password_manager_enabled", false);
    sub("translate").set("enabled", false);
}

// ---- 导出、导入与旧 Chrome Cookie 自动迁移 ----

/// 导出带上的文件：书签、Local Storage、Session Storage、IndexedDB（跳过锁和日志）。浏览历史、二进制缓存、保存的密码不带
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
            return refuse("browser_big", format!("这个账号浏览器里的站点存储太大了（超过 {}），没导出", size_text(FILES_MAX)));
        }
        out.push((rel, std::fs::read(p)?));
        Ok(())
    };
    let bm = path::join_all(&[live, "Default", "Bookmarks"]);
    if path::lexists(&bm) {
        take("Default/Bookmarks".into(), &bm)?;
    }
    for (dir_rel, disk_dir) in [
        ("Default/Local Storage/leveldb", path::join_all(&[live, "Default", "Local Storage", "leveldb"])),
        ("Default/Session Storage", path::join_all(&[live, "Default", "Session Storage"])),
    ] {
        if path::isdir(&disk_dir) && !path::islink(&disk_dir) {
            for n in fs::listdir_sorted(&disk_dir)? {
                if leveldb_name_ok(&n) {
                    take(format!("{dir_rel}/{n}"), &path::join(&disk_dir, &n))?;
                }
            }
        }
    }
    let idb_root = path::join_all(&[live, "Default", "IndexedDB"]);
    if path::isdir(&idb_root) && !path::islink(&idb_root) {
        for origin_dir in fs::listdir_sorted(&idb_root)? {
            if !idb_dir_ok(&origin_dir) {
                continue;
            }
            let origin_path = path::join(&idb_root, &origin_dir);
            if !path::isdir(&origin_path) || path::islink(&origin_path) {
                continue;
            }
            for child in fs::listdir_sorted(&origin_path)? {
                let child_path = path::join(&origin_path, &child);
                let Ok(m) = std::fs::symlink_metadata(&child_path) else { continue };
                if m.file_type().is_file() && leveldb_name_ok(&child) {
                    take(format!("Default/IndexedDB/{origin_dir}/{child}"), &child_path)?;
                } else if m.file_type().is_dir() && origin_dir.ends_with(".indexeddb.blob") && leveldb_name_ok(&child) {
                    for blob in fs::listdir_sorted(&child_path)? {
                        if leveldb_name_ok(&blob) {
                            take(format!("Default/IndexedDB/{origin_dir}/{child}/{blob}"), &path::join(&child_path, &blob))?;
                        }
                    }
                }
            }
        }
    }
    Ok(out)
}

/// LevelDB / 存储文件名：数据、清单、CURRENT 这些；锁（LOCK）和日志（LOG、LOG.old）不要
fn leveldb_name_ok(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 64
        && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && !matches!(n, "LOCK" | "LOG" | "LOG.old")
        && !n.starts_with('.')
}

/// IndexedDB 站点子目录名（如 `https_claude.ai_0.indexeddb.leveldb`、`https_chatgpt.com_0.indexeddb.blob`）
fn idb_dir_ok(n: &str) -> bool {
    !n.is_empty()
        && n.len() <= 180
        && !n.starts_with('.')
        && !n.contains("..")
        && (n.ends_with(".indexeddb.leveldb") || n.ends_with(".indexeddb.blob"))
        && n.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-@".contains(&b))
}

/// 导入时认的文件路径（别的一概不写：文件是别人给的）
fn import_path_ok(rel: &str) -> bool {
    if rel == "Default/Bookmarks"
        || rel.strip_prefix("Default/Local Storage/leveldb/").is_some_and(leveldb_name_ok)
        || rel.strip_prefix("Default/Session Storage/").is_some_and(leveldb_name_ok)
    {
        return true;
    }
    if let Some(rest) = rel.strip_prefix("Default/IndexedDB/") {
        let segs: Vec<&str> = rest.split('/').collect();
        return match segs.as_slice() {
            [dir, file] => idb_dir_ok(dir) && leveldb_name_ok(file),
            [dir, sub, file] => {
                dir.ends_with(".indexeddb.blob") && idb_dir_ok(dir) && leveldb_name_ok(sub) && leveldb_name_ok(file)
            }
            _ => false,
        };
    }
    false
}

fn copy_cookie_db_to_work(jar: &str, udd: &str) -> R<()> {
    makedirs_mode(&path::join(udd, "Default"), 0o700)?;
    let dst = path::join_all(&[udd, "Default", "Cookies"]);
    std::fs::copy(jar, &dst)?;
    for suf in ["-journal", "-wal"] {
        let aux = format!("{jar}{suf}");
        if std::fs::metadata(&aux).is_ok_and(|m| m.is_file() && m.len() > 0) {
            std::fs::copy(&aux, format!("{dst}{suf}"))?;
        }
    }
    Ok(())
}

/// 用本机的 Chrome 把 Cookie 写进 udd 的 `Default/Cookies`（它用自己的钥匙串加密），再起一遍读回来核对。返回（写进去几条，它不收的几条）；
/// 没写成是 `Fail::Die(为什么)`，这里不往 stdout 说
fn bake_cookies(chrome: &str, work: &Work, udd: &str, jar: &[Dict]) -> R<(usize, usize)> {
    let log = work.at("chrome.log");
    let mut refused = 0;
    let mut c = cdp::Chrome::launch(chrome, udd, &log)?;
    if !jar.is_empty() {
        let all = dict! { "cookies" => V::List(List::from_vec(jar.iter().cloned().map(V::Dict).collect())) };
        if c.call("Storage.setCookies", all).is_err() {
            for p in jar {
                if c.call("Storage.setCookies", dict! { "cookies" => V::List(crate::list![p.clone()]) }).is_err() {
                    refused += 1;
                }
            }
        }
    }
    let set = c.call("Storage.getCookies", Dict::new())?.list("cookies").map_or(0, |l| l.len());
    c.close()?;
    if set > 0 {
        let file = path::join_all(&[udd, "Default", "Cookies"]);
        if !path::isfile(&file) {
            return die("Chrome 没把 Cookie 写进磁盘");
        }
        let check = work.at("check");
        makedirs_mode(&path::join(&check, "Default"), 0o700)?;
        std::fs::copy(&file, path::join_all(&[&check, "Default", "Cookies"]))?;
        let (_, back) = read_cookies(chrome, &check, &log)?;
        if back.len() < set {
            return die(format!("核对时 Chrome 只读回 {} 条 Cookie（写进去的是 {set} 条）：没换上", back.len()));
        }
    }
    Ok((set, refused))
}

/// 从独立浏览器换回本机的 Google Chrome（名额给了别的账号、退出了那个 Team）以后第一次打开：Cookie 是用 cca 的主密钥加密的，Chrome 读不了，
/// 离线读出来、交给它重新写一遍，登录状态就还在。换之前自动备份一份；搬不成的照样打开，说一声要重新登录
pub fn leave_dedicated(key: &str, live: &str, chrome: &kernel::ActiveBrowser) -> R<()> {
    if last_kernel(live) != kernel::KernelKind::CcaChromium.id() {
        return Ok(());
    }
    let Some(file) = cookies::resolve_cookies_db_path(live, false)?.filter(|f| cookies::is_sqlite_file(f)) else {
        return Ok(());
    };
    let now = time();
    let jar: Vec<Dict> = cookies::extract_cookies(live)?
        .0
        .iter()
        .filter_map(cdp::cookie_param)
        .filter(|p| p.get("expires").and_then(|e| e.as_num()).is_none_or(|e| e > now))
        .collect();
    make_backup(key, Some("migrate"), None)?;
    let work = Work::new(&adir(key))?;
    let udd = work.at("udd");
    makedirs_mode(&udd, 0o700)?;
    let set = match bake_cookies(&chrome.binary_path, &work, &udd, &jar) {
        Ok((set, _)) => set,
        Err(Fail::Die(_)) => 0,
        Err(e) => return Err(e),
    };
    for suf in ["", "-journal", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{file}{suf}"));
    }
    if set > 0 {
        std::fs::rename(path::join_all(&[&udd, "Default", "Cookies"]), &file)?;
    }
    let label = chrome.kind.label();
    if set > 0 || jar.is_empty() {
        err!("{} 没有用独立浏览器：换回 {label} 打开，登录状态搬过来了（{set} 条 Cookie）", name_now());
    } else {
        err!("{} 没有用独立浏览器：换回 {label} 打开，登录状态没搬过来，要重新登录一次", name_now());
    }
    Ok(())
}

fn is_fake_chrome_jar(jar: &str) -> bool {
    let Ok(mut f) = std::fs::File::open(jar) else { return false };
    let mut head = [0u8; 32];
    let Ok(n) = f.read(&mut head) else { return false };
    std::str::from_utf8(&head[..n]).is_ok_and(|s| s.trim_start().starts_with("{\"fake_chrome_cookies\""))
}

/// 首次从旧版系统 Google Chrome 切换到 `CCA-Chromium` 时：
/// 1) 原地把 `"peanuts"` 或明文 Cookie 升级成当前钥匙串 `v11` 密文；
/// 2) 若发现由外部 Google Chrome 钥匙串加密的行（`opaque > 0`），且本机装有 `Google Chrome.app`，先自动留一份 `migrate` 备份，
///    再经临时无界面 Chrome 管道读出明文并离线重加密写回 `Default/Cookies`（零数据丢失，迁移失败不毁原文件）
pub fn migrate_legacy_chrome_cookies(key: &str, live: &str) -> R<()> {
    let Some(jar) = cookies::resolve_cookies_db_path(live, false)? else {
        return Ok(());
    };
    let fake_jar = !cookies::is_sqlite_file(&jar) && is_fake_chrome_jar(&jar);
    if cookies::is_sqlite_file(&jar) {
        let st = cookies::rekey_cookies_db(live, false)?;
        if st.opaque == 0 {
            return Ok(());
        }
    } else if !fake_jar {
        return Ok(());
    }

    let Some(sys_chrome) = kernel::detect_system_chrome() else {
        return Ok(());
    };
    let acc = adir(key);
    let _ = make_backup(key, Some("migrate"), None);
    let work = Work::new(&acc)?;
    let udd = work.at("migrate-udd");
    copy_cookie_db_to_work(&jar, &udd)?;
    let Ok((_, got)) = read_cookies(&sys_chrome.binary_path, &udd, &work.at("migrate.log")) else {
        return Ok(());
    };
    let normalized: Vec<Dict> = got.iter().filter_map(cdp::cookie_param).collect();
    if normalized.is_empty() {
        return Ok(());
    }
    if fake_jar {
        let _ = std::fs::remove_file(&jar);
    } else {
        let _ = cookies::rekey_cookies_db(live, true);
    }
    let _ = cookies::inject_cookies(live, &normalized);
    Ok(())
}

/// 这个账号启用了独立浏览器没有、现在用哪个浏览器打开（setup.rs 的 `browser_of`）。启用了、这会儿还用不了的说清楚、停下
fn browser_now(email: &str) -> R<(bool, Option<kernel::ActiveBrowser>)> {
    match super::team::commercial::resolve_account_browser(t(), email) {
        Ok(a) => Ok((a.is_some(), setup::browser_of(a.is_some()))),
        Err((code, why)) => refuse(code, why),
    }
}

/// 这个账号现在拿 Google Chrome 打开（没启用独立浏览器）：没有固定的硬件配置
fn chrome_now(email: &str) -> bool {
    setup::Env::load().opens(t(), email).is_some_and(|b| b.kind == kernel::KernelKind::SystemChrome)
}

/// 这份资料上次是哪个浏览器打开的（`kernel::KernelKind::id`）；没打开过的、以前的 cca 打开的（那时候不记）是空的
pub fn last_kernel(live: &str) -> String {
    let state = load_quiet(&path::join(live, "cca-kernel-state.json")).and_then(|v| v.as_dict());
    state.and_then(|d| d.str("kernel_id")).map(|s| s.to_string()).unwrap_or_default()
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

/// 收集这个账号要导出/同步到云端的浏览器资料明文载荷：离线明文 Cookie（含 CHIPS）、书签、Local Storage、IndexedDB、
/// Session Storage 与固定硬件指纹。调用前先核对浏览器已关闭
fn collect_export_payload(key: &str) -> R<(Dict, usize, usize)> {
    let acc = adir(key);
    let live = path::join(&acc, "chrome");
    let Some(jar) = cookies::resolve_cookies_db_path(&live, false)? else {
        return refuse("browser_empty", format!("{} 的浏览器里还没有登录状态（没有 Cookie），没什么可导出的", name_now()));
    };
    need_closed(&live)?;

    let (_, active) = browser_now(&parse_key(key).1)?;
    // 独立浏览器存的离线读得出来（钥匙串里是 cca 自己的主密钥），Google Chrome 存的要请它自己读
    let (offline, opaque) = if cookies::is_sqlite_file(&jar) { cookies::extract_cookies(&live)? } else { (Vec::new(), 1) };
    let (version, got) = if !offline.is_empty() || opaque == 0 {
        (active.map_or_else(|| "CCA-Chromium".to_string(), |b| format!("{}/{}", b.kind.label(), b.version)), offline)
    } else if let Some(sys) = kernel::detect_system_chrome() {
        let work = Work::new(&acc)?;
        let udd = work.at("udd");
        copy_cookie_db_to_work(&jar, &udd)?;
        read_cookies(&sys.binary_path, &udd, &work.at("chrome.log"))?
    } else if last_kernel(&live) != kernel::KernelKind::CcaChromium.id() {
        return refuse("no_chrome", "登录状态是 Google Chrome 存的，要装着它才读得出来：装上再来一次");
    } else {
        (String::new(), Vec::new())
    };
    let cookies: Vec<V> = got.iter().filter_map(cdp::cookie_param).map(V::Dict).collect();

    if cookies.is_empty() {
        return refuse("browser_empty", format!("没读出 {} 的 Cookie（还没登录过，或者这台 Mac 的钥匙串打不开）", name_now()));
    }
    let rec = ensure_record(key)?;
    let files = export_files(&live)?;
    let (alias, email) = parse_key(key);
    let n_cookies = cookies.len();
    let n_files = files.len();
    let prof_meta = dict! { "id" => rec.at("id"), "created" => rec.at("created"), "device" => rec.at("device") };
    if let Some(fp) = rec.dict("fingerprint") {
        prof_meta.set("fingerprint", fp);
    }
    let payload = dict! {
        "v" => 1, "tool" => t().name, "email" => &*email, "alias" => &*alias,
        "profile" => prof_meta,
        "made" => time(), "device" => super::remote::machine_name(), "chrome" => &*version,
        "cookies" => V::List(List::from_vec(cookies)),
        "files" => V::List(List::from_vec(
            files.into_iter().map(|(p, b)| V::Dict(dict! { "path" => &*p, "data" => base64::b64encode(&b) })).collect(),
        )),
    };
    Ok((payload, n_cookies, n_files))
}

fn check_export_target(file: &str, force: bool) -> R<String> {
    let file = path::abspath(file);
    if path::isdir(&file) {
        return refuse("browser_exists", format!("{file} 是个文件夹：写上文件名"));
    }
    if path::lexists(&file) && !force {
        return refuse("browser_exists", format!("{file} 已经有了：换个名字，或者加 --force 覆盖"));
    }
    Ok(file)
}

fn write_sealed_file(file: &str, sealed: &[u8]) -> R<()> {
    let tmp = format!("{file}.cca-{}.tmp", std::process::id());
    {
        use std::io::Write;
        use std::os::unix::fs::OpenOptionsExt;
        let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
        f.write_all(sealed)?;
        fs::fsync(&f)?;
    }
    if let Err(e) = std::fs::rename(&tmp, file) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    Ok(())
}

/// 导出（口令模式）：用口令封进 file（`0600`）
fn export(key: &str, file: &str, force: bool, pass: &[u8]) -> R<(usize, usize, u64)> {
    if String::from_utf8_lossy(pass).chars().count() < PASS_MIN {
        return refuse("browser_short", format!("口令至少 {PASS_MIN} 个字符"));
    }
    let file = check_export_target(file, force)?;
    let (payload, n_cookies, n_files) = collect_export_payload(key)?;
    let sealed = pack::seal(pass, json::dumps(&V::Dict(payload), json::LINE).as_bytes())?;
    write_sealed_file(&file, &sealed)?;
    Ok((n_cookies, n_files, sealed.len() as u64))
}

/// 导出（Team 免口令模式）：直接用 Team 配置按账号下发的 256-bit `browser_keys` 封装 `.ccab`（`0600`）
fn export_team(key: &str, file: &str, force: bool) -> R<(usize, usize, u64, String)> {
    let (_, email) = parse_key(key);
    let access = match super::team::commercial::resolve_account_browser(t(), &email) {
        Ok(Some(a)) => a,
        Ok(None) => return refuse("browser_no_team", "这个账号不在启用了独立浏览器服务的 Team 中，请使用口令导出"),
        Err((code, why)) => return refuse(code, why),
    };
    let Some(k_bytes) = crate::py::hash::from_hex(&access.key_hex).filter(|b| b.len() == 32) else {
        return refuse("browser_team_key", "这台设备拿到的密钥不对：先运行 cca team sync 同步一次");
    };
    let mut k32 = [0u8; 32];
    k32.copy_from_slice(&k_bytes);
    let file = check_export_target(file, force)?;
    let (payload, n_cookies, n_files) = collect_export_payload(key)?;
    let sealed =
        pack::seal_team(&access.tid, &access.pid, access.key_epoch, &k32, json::dumps(&V::Dict(payload), json::LINE).as_bytes())?;
    write_sealed_file(&file, &sealed)?;
    Ok((n_cookies, n_files, sealed.len() as u64, access.team_name))
}

fn lookup_team_key32(tid: &str, pid: &str, epoch: i64) -> Option<[u8; 32]> {
    let (k_hex, _, _) = super::team::commercial::find_team_key_for_pack(tid, pid, epoch)?;
    let raw = crate::py::hash::from_hex(&k_hex).filter(|b| b.len() == 32)?;
    let mut out = [0u8; 32];
    out.copy_from_slice(&raw);
    Some(out)
}

fn open_payload_bytes(data: &[u8], pass: &[u8], label: &str) -> R<Dict> {
    let raw = match pack::open_with(pass, data, lookup_team_key32)? {
        Ok(raw) => raw,
        Err(pack::Bad::NotOurs) => return refuse("browser_foreign", format!("{label} 不是 cca 导出的浏览器资料")),
        Err(pack::Bad::Newer) => return refuse("browser_newer", "这份是更新的 cca 导出的：先更新这台的 cca（cca update）"),
        Err(pack::Bad::Pass) => return refuse("browser_pass", "口令不对（或者密文不完整、被改过）"),
        Err(pack::Bad::NoTeamKey) => {
            return refuse(
                "browser_team_key",
                "这份资料是用 Team 的密钥加密的，这台设备打不开：先运行 cca team sync 同步一次；还是不行，就请管理员把这个账号分给这台设备",
            )
        }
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
    open_payload_bytes(&data, pass, file)
}

/// 导入：
/// - 启用了独立浏览器的：在临时目录纯离线把 Cookie 用这台 Mac 钥匙串主密钥加密写进 SQLite `Default/Cookies`（`v11`），离线读回核对；
/// - 用本机 Google Chrome 的：经无界面 Chrome 写进去，再起一遍核对；
///
/// 然后放进书签、Local Storage、IndexedDB、Session Storage，恢复固定的资料编号与硬件指纹身份，现在的资料先自动备份一份再换上。
/// 返回 `(写进去的 Cookie 数, 过期没写的, 没收下的, 自动备份)`
fn import(key: &str, d: &Dict) -> R<(usize, usize, usize, Option<Backup>)> {
    import_with_auto(key, d, "import")
}

fn import_with_auto(key: &str, d: &Dict, auto_tag: &'static str) -> R<(usize, usize, usize, Option<Backup>)> {
    let (dedicated, active) = browser_now(&parse_key(key).1)?;
    let acc = adir(key);
    let live = path::join(&acc, "chrome");
    need_closed(&live)?;

    // 用独立浏览器的离线写，装没装都行；用 Google Chrome 的（Intel 的 Mac 上启用了独立浏览器的也是）要它自己写
    let chrome = match &active {
        Some(b) if b.kind == kernel::KernelKind::SystemChrome => Some(b.binary_path.clone()),
        None if !dedicated || kernel::host_arch() == "x86_64" => {
            return refuse(
                "no_chrome",
                "这台 Mac 上没有装 Google Chrome，导不进去：装上它，或者运行 cca browser setup 换成独立浏览器",
            )
        }
        _ => None,
    };

    let now = time();
    let mut raw_candidates = Vec::new();
    let mut expired = 0;
    let mut refused = 0;
    for c in d.list("cookies").unwrap_or_default().items() {
        let Some(cd) = c.as_dict() else {
            refused += 1;
            continue;
        };
        let Some(p) = cdp::cookie_param(&cd) else {
            refused += 1;
            continue;
        };
        if p.get("expires").and_then(|e| e.as_num()).is_some_and(|e| e <= now) {
            expired += 1;
            continue;
        }
        raw_candidates.push(p);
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
    let udd = work.at("udd");
    makedirs_mode(&udd, 0o700)?;
    let set: usize;

    if let Some(chrome) = &chrome {
        let (written, not_taken) = match bake_cookies(chrome, &work, &udd, &raw_candidates) {
            Err(Fail::Die(why)) => return refuse("browser_chrome", why),
            got => got?,
        };
        set = written;
        refused += not_taken;
    } else {
        // 默认 CCA-Chromium：纯离线 SQLite + 钥匙串主密钥加密写入并离线读回核验（零 CDP 进程）
        let (written, inj_refused) = cookies::inject_cookies(&udd, &raw_candidates)?;
        refused += inj_refused;
        set = written;
        let jar = path::join_all(&[&udd, "Default", "Cookies"]);
        if set > 0 {
            if !path::isfile(&jar) {
                return refuse("browser_chrome", "未能将 Cookie 数据库写入磁盘");
            }
            let (back, opaque) = cookies::extract_cookies(&udd)?;
            if opaque > 0 || back.len() < set {
                return refuse(
                    "browser_chrome",
                    format!("离线核对时只读回 {} 条 Cookie（写进去的是 {set} 条）：没换上", back.len()),
                );
            }
        }
    }

    // 3. 新的资料目录：Cookie、书签、Local Storage、IndexedDB、Session Storage
    let jar = path::join_all(&[&udd, "Default", "Cookies"]);
    let new = work.at("new");
    makedirs_mode(&path::join(&new, "Default"), 0o700)?;
    fs::chmod(&new, 0o700)?;
    if set > 0 {
        std::fs::rename(&jar, path::join_all(&[&new, "Default", "Cookies"]))?;
        for suf in ["-journal", "-wal"] {
            let aux = format!("{jar}{suf}");
            if std::fs::metadata(&aux).is_ok_and(|m| m.len() > 0) {
                std::fs::rename(&aux, format!("{}{suf}", path::join_all(&[&new, "Default", "Cookies"])))?;
            }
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
    let auto = make_backup(key, Some(auto_tag), None)?.map(|(b, _)| b);
    swap_in(&acc, &new)?;
    after_swap(key)?;
    if let Some(b) = &active {
        let _ = identity::reconcile_profile_dir_on_kernel_change(&live, b.kind.id(), &b.version, &b.chromium_version);
    }
    // 5. 记录：编号与固定的硬件指纹跟着这份资料走，记下从哪来的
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
        if let Some(fp) = p.dict("fingerprint").and_then(|fp| identity::valid_fingerprint(&fp)) {
            if let Some(b) = &active {
                identity::reconcile_fingerprint_for_kernel_version(&fp, &b.chromium_version);
            }
            rec.set("fingerprint", fp);
            config::after_import(key, &rec); // 指纹跟着这份资料走：和 Team 定的是不是同一份重新定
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
        Some("pull") => "从云端恢复前自动备份",
        Some("migrate") => "换浏览器前自动备份",
        Some(_) => "自动备份",
        None => "手动备份",
    }
}

fn require_cloud_access(email: &str) -> R<(super::team::commercial::AccountBrowserAccess, Dict)> {
    let access = match resolve_in(&super::team::commercial::all_team_browser_views(), t(), email) {
        Ok(Some(a)) => a,
        Ok(None) => {
            return refuse(
                "browser_no_cloud",
                format!("{} 还用不了云端：云端备份只给启用了独立浏览器的账号（cca browser setup）", name_now()),
            )
        }
        Err((_, why)) => return refuse("browser_quota", why),
    };
    if access.endpoint.is_empty() {
        return refuse("browser_no_cloud", format!("「{}」是离线激活的，没有云端：联网再激活一次就有", access.team_name));
    }
    let (Some(grant), Some(roster), Some(seat)) = (&access.grant, &access.roster, &access.seat) else {
        return refuse(
            "browser_no_cloud",
            format!("这台设备在「{}」里的凭证不完整：先运行 cca team sync 同步一次", access.team_name),
        );
    };
    let meta = dict! {
        "tid" => access.tid.as_str(),
        "pid" => access.pid.as_str(),
        "grant" => grant.to_dict(),
        "roster" => roster.to_dict(),
        "seat" => seat.to_dict(),
    };
    if let Some(adm) = load_quiet(&crate::core::team::team_path(&access.tid, "admins.json")).and_then(|v| v.as_dict()) {
        meta.set("admins", adm);
    }
    Ok((access, meta))
}

fn record_cloud_sync(key: &str, rev: &str, cookies_n: usize, bytes_n: u64, dir: &str) -> R<()> {
    let rec = ensure_record(key)?;
    rec.set(
        "cloud",
        dict! {
            "at" => time().floor(),
            "rev" => rev,
            "cookies" => cookies_n as i64,
            "size" => bytes_n as i64,
            "dir" => dir,
        },
    );
    save_json(&path::join(&adir(key), RECORD), &V::Dict(rec), Some(0o600), false)
}

fn cloud_push(key: &str, email: &str) -> R<()> {
    let (access, meta) = require_cloud_access(email)?;
    let Some(k_bytes) = crate::py::hash::from_hex(&access.key_hex).filter(|b| b.len() == 32) else {
        return refuse("browser_team_key", "这台设备拿到的密钥不对：先运行 cca team sync 同步一次");
    };
    let mut k32 = [0u8; 32];
    k32.copy_from_slice(&k_bytes);
    let (payload, n_cookies, n_files) = collect_export_payload(key)?;
    let sealed =
        pack::seal_team(&access.tid, &access.pid, access.key_epoch, &k32, json::dumps(&V::Dict(payload), json::LINE).as_bytes())?;
    if let Some(g) = &access.grant {
        if (sealed.len() as i64) > g.vault_max_bytes {
            return refuse(
                "browser_big",
                format!(
                    "这份资料加密以后有 {}，比套餐里云端一份的上限（{}）大：删掉一些站点数据，或者升级套餐",
                    size_text(sealed.len() as u64),
                    size_text(g.vault_max_bytes as u64)
                ),
            );
        }
    }
    let rel = format!("v1/vault/{}/{}/put", access.tid, access.pid);
    let (code, body) = super::team::commercial::commercial_raw(
        "POST",
        &access.endpoint,
        &access.pins,
        &rel,
        &access.id_key_path,
        &meta,
        Some(&sealed),
        45,
    )?;
    let reply = std::str::from_utf8(&body).ok().and_then(|s| json::loads(s).ok()).and_then(|v| v.as_dict()).unwrap_or_default();
    if code != 200 {
        let msg = reply.str("message").map(|s| s.to_string()).unwrap_or_else(|| format!("云端同步失败（HTTP {code}）"));
        let err_code = match code {
            402 => "browser_quota",
            413 => "browser_big",
            _ => "browser_cloud",
        };
        return refuse(err_code, msg);
    }
    let rev = reply.str("version").map(|s| s.to_string()).unwrap_or_else(|| "latest".into());
    record_cloud_sync(key, &rev, n_cookies, sealed.len() as u64, "push")?;
    out!("{}\n{rev}\n{n_cookies}\n{n_files}\n{}", access.team_name, size_text(sealed.len() as u64));
    Ok(())
}

fn cloud_pull(key: &str, email: &str, version_sel: &str) -> R<()> {
    let (access, meta) = require_cloud_access(email)?;
    let live = path::join(&adir(key), "chrome");
    need_closed(&live)?;
    if !version_sel.is_empty() && version_sel != "latest" {
        meta.set("version", version_sel);
    }
    let rel = format!("v1/vault/{}/{}/get", access.tid, access.pid);
    let (code, body) = super::team::commercial::commercial_raw(
        "POST",
        &access.endpoint,
        &access.pins,
        &rel,
        &access.id_key_path,
        &meta,
        Some(&[]),
        45,
    )?;
    if code != 200 {
        let reply = std::str::from_utf8(&body).ok().and_then(|s| json::loads(s).ok()).and_then(|v| v.as_dict()).unwrap_or_default();
        let msg = reply.str("message").map(|s| s.to_string()).unwrap_or_else(|| {
            if code == 404 {
                format!(
                    "{} 在 Team「{}」云端还没有上传过浏览器备份（先在已登录的设备上运行 cca browser push）",
                    name_now(),
                    access.team_name
                )
            } else {
                format!("云端拉取失败（HTTP {code}）")
            }
        });
        let err_code = match code {
            404 => "browser_none",
            402 => "browser_quota",
            _ => "browser_cloud",
        };
        return refuse(err_code, msg);
    }
    let d = open_payload_bytes(&body, b"", "云端加密备份")?;
    let tool = d.str("tool").unwrap_or_default();
    if &*tool != t().name {
        return refuse("browser_mismatch", format!("云端的这一份是 {tool} 账号的，不是 {} 账号的", t().label));
    }
    let theirs = d.str("email").unwrap_or_default().to_lowercase();
    if email.is_empty() || theirs != email.to_lowercase() {
        return refuse("browser_mismatch", format!("云端的这一份是 {theirs} 的，不是 {} 的", name_now()));
    }
    let from_dev = d.str("device").map(|s| s.to_string()).unwrap_or_default();
    let made = d.get("made").and_then(|x| x.as_num()).map(when).unwrap_or_default();
    let (set, expired, refused, auto) = import_with_auto(key, &d, "pull")?;
    record_cloud_sync(key, if version_sel.is_empty() { "latest" } else { version_sel }, set, body.len() as u64, "pull")?;
    out!("{}\n{from_dev}\n{made}\n{set}\n{expired}\n{refused}\n{}", access.team_name, auto.map_or(String::new(), |a| a.id));
    Ok(())
}

fn cloud_versions(email: &str) -> R<()> {
    let (access, meta) = require_cloud_access(email)?;
    let rel = format!("v1/vault/{}/{}/versions", access.tid, access.pid);
    let (code, j) =
        super::team::commercial::commercial_post(&access.endpoint, &access.pins, &rel, Some(&access.id_key_path), &meta, 20)?;
    if code != 200 {
        let msg = j.str("message").map(|s| s.to_string()).unwrap_or_else(|| format!("查询云端备份版本失败（HTTP {code}）"));
        return refuse(if code == 402 { "browser_quota" } else { "browser_cloud" }, msg);
    }
    out!("{}\n{}", access.team_name, access.pid);
    for item in j.list("versions").unwrap_or_default().items() {
        let Some(v) = item.as_dict() else { continue };
        let vid = v.str("version").map(|s| s.to_string()).unwrap_or_default();
        let at = v.get("at").and_then(|x| x.as_num()).map(when).unwrap_or_default();
        let size = size_text(v.get("size").and_then(|x| x.as_int()).unwrap_or(0).max(0) as u64);
        let dev = v.str("dev").map(|s| s.to_string()).unwrap_or_else(|| "-".into());
        out!("{vid}\t{at}\t{size}\t{dev}");
    }
    Ok(())
}

/// `cca [codex|agy] browser [账号]`：能不能用（还差哪一步）、这份资料的记录、硬件配置和备份
fn status(key: &str, paint: Paint) -> R<()> {
    let acc = adir(key);
    let live = path::join(&acc, "chrome");
    let tool = t();
    let env = setup::Env::load();
    let (_, email) = parse_key(key);
    let ready = setup::of(&env, Some(tool), &email);
    let opens = env.opens(tool, &email);
    let chrome = opens.is_some_and(|b| b.kind == kernel::KernelKind::SystemChrome);
    let rec = record_of(&acc);
    let shown = crate::py::text::sh_quote(&name_now());
    // 用本机的 Google Chrome 的没有固定的配置
    let cfg = if chrome {
        Vec::new()
    } else {
        config::lines(&acc, rec.as_ref(), config::team_config(&env.views, tool, &email).as_ref(), &name_now(), tool.cmd, false)
    };
    out!("{} 账号「{}」的浏览器资料", tool.label, name_now());
    match &rec {
        Some(r) => {
            let made = r.get("created").and_then(|x| x.as_num()).map(when).unwrap_or_default();
            out!(
                "  资料编号  {}（{} 在 {} 上建的）",
                r.at("id").py_str(),
                made,
                r.get("device").map_or(String::new(), |d| d.py_str())
            );
            for l in &cfg {
                out!("{l}");
            }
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
            if let Some(c) = r.dict("cloud") {
                let at = c.get("at").and_then(|x| x.as_num()).map(when).unwrap_or_default();
                let dir = if c.str("dir").as_deref() == Some("pull") { "拉取" } else { "上传" };
                let rev = c.str("rev").map(|s| s.to_string()).unwrap_or_else(|| "latest".into());
                out!("  云端同步  {at} 最近一次{dir}（版本 {rev}）");
            }
        }
        None => {
            if has_content(&live) {
                out!("  资料编号  还没定（下次打开这个账号的浏览器、备份或导出时定下）");
            } else {
                out!("  还没用过：第一次打开这个账号的浏览器（{} web {shown}）时建", tool.cmd);
            }
            for l in &cfg {
                out!("{l}");
            }
        }
    }
    match opens {
        Some(b) if chrome => {
            let how = if ready.ready() {
                String::new()
            } else {
                format!("（换成独立浏览器：{} browser setup {shown}）", tool.cmd)
            };
            out!("  浏览器    {} {}{how}", b.kind.label(), b.version);
        }
        Some(_) => out!("  浏览器    {}", ready.summary(&env, paint)),
        None => {}
    }
    let list = backups(&acc);
    if list.is_empty() {
        out!("  备份      还没有（{} browser backup {shown}）", tool.cmd);
    } else {
        out!("  备份（最多留 {KEEP} 份）");
        for (i, b) in list.iter().enumerate() {
            out!("    {}  {}  {:>8}  {}", i + 1, when(b.at), size_text(b.size), auto_text(b.auto.as_deref()));
        }
    }
    if opens.is_none() {
        out!("还不能打开，差下面标着 › 的那一步（一步步来：{} browser setup {shown}）", tool.cmd);
        for l in ready.lines(&env, paint) {
            out!("{l}");
        }
    }
    Ok(())
}

/// `_gui state` 账号的 `browser`（PROTOCOL 2.2）：只读，不建记录。env 是几个账号共用的一份（Team、内核、机型的名字）
pub fn state_view(tool: &Tool, key: &str, env: &setup::Env) -> V {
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
    let cloud_epoch = rec
        .as_ref()
        .and_then(|r| r.dict("cloud"))
        .and_then(|c| c.get("at"))
        .and_then(|x| x.as_num())
        .map_or(V::None, |x| V::Int(x.floor() as i64));
    let (_, email) = parse_key(key);
    let team_profile = resolve_in(&env.views, tool, &email).is_ok_and(|a| a.is_some());
    let opens = env.opens(tool, &email);
    let switch = setup::of(env, Some(tool), &email);
    // 用本机的 Google Chrome 的：没有机型、配置，别的都好了；能换成独立浏览器的说怎么换（Intel 的没有对应的安装包）
    let chrome = opens.is_some_and(|b| b.kind == kernel::KernelKind::SystemChrome);
    let offer = chrome && !switch.ready() && kernel::host_arch() != "x86_64";
    let team = config::team_config(&env.views, tool, &email).filter(|_| !chrome);
    V::Dict(dict! {
        "kind" => opens.map_or(V::None, |b| V::from(b.kind.id())),
        "id" => rec.as_ref().map_or(V::None, |r| r.at("id")),
        "chip" => rec.as_ref().filter(|_| !chrome).and_then(identity::chip_of).map_or(V::None, V::from),
        "created_epoch" => rec.as_ref().map_or(V::None, |r| num(r, "created")),
        "device" => rec.as_ref().and_then(|r| r.get("device")).filter(|d| d.is_str()).unwrap_or(V::None),
        "from" => from,
        "cloud_synced_epoch" => cloud_epoch,
        "team_profile" => team_profile,
        // 还打不开时差哪一步（装内核、给账号启用……）；打得开的是 ready
        "setup" => if opens.is_some() { setup::ready_doc(&switch) } else { switch.doc() },
        // 用着本机的 Google Chrome、能换成独立浏览器：同 setup 的样子
        "offer" => if offer { switch.doc() } else { V::None },
        // 这个账号的浏览器是什么样子的电脑、和 Team 定的对得怎样（用本机的 Chrome 的没有）
        "config" => if chrome { V::None } else { config::state_view(&acc, rec.as_ref(), team.as_ref(), &env.models) },
        "used" => has_content(&path::join(&acc, "chrome")),
        "keep" => KEEP as i64,
        "backups" => V::List(List::from_vec(list)),
    })
}

/// py browser-data status|backup|pick|restore|export|peek|import …（bash 的 cmd_browser_data）：
/// - `status 账号 [--color]`：给人看的几行
/// - `config 账号 [peek|team|own]`：浏览器的硬件配置——给人看的几行、给 bash 拼问题的一行、改用 Team 的或者这台自己的
/// - `backup 账号`：编号、大小、文件数、清掉了几份旧的
/// - `pick 账号 [latest|第几新|编号]`：编号、时间、大小、为什么（恢复前给人确认）
/// - `restore 账号 [latest|第几新|编号]`：编号、时间、自动备份的编号（没有是空行）
/// - `export 账号 文件 [--force]`（口令在 stdin）：文件、Cookie 数、文件数、大小
/// - `peek 文件`（口令在 stdin）：工具、邮箱、别名、导出的时间、哪台设备、Cookie 数
/// - `import 账号 文件`（口令在 stdin）：写进去的 Cookie 数、过期的、没收下的、自动备份的编号（没有是空行）
pub fn cmd_browser_data(args: &[String]) -> R<()> {
    arity("cmd_browser_data", args, 2, 4)?;
    let op = args[0].as_str();
    if op == "kind" {
        let file = &args[1];
        let m = match std::fs::metadata(file) {
            Ok(m) if m.is_file() => m,
            _ => return refuse("browser_foreign", format!("没有这个文件：{file}")),
        };
        if m.len() > FILE_MAX {
            return refuse("browser_foreign", format!("{file} 太大了，不是 cca 导出的浏览器资料"));
        }
        let data = std::fs::read(file)?;
        match pack::peek_kdf(&data) {
            Ok(pack::PackKdf::Pass) => out!("pass"),
            Ok(pack::PackKdf::Team { .. }) => out!("team"),
            Err(pack::Bad::Newer) => return refuse("browser_newer", "这份是更新的 cca 导出的：先更新这台的 cca（cca update）"),
            Err(_) => return refuse("browser_foreign", format!("{file} 不是 cca 导出的浏览器资料")),
        }
        return Ok(());
    }
    if op == "peek" {
        let file = &args[1];
        let m = match std::fs::metadata(file) {
            Ok(m) if m.is_file() => m,
            _ => return refuse("browser_foreign", format!("没有这个文件：{file}")),
        };
        if m.len() > FILE_MAX {
            return refuse("browser_foreign", format!("{file} 太大了，不是 cca 导出的浏览器资料"));
        }
        let data = std::fs::read(file)?;
        let pass = match pack::peek_kdf(&data) {
            Ok(pack::PackKdf::Team { .. }) => Vec::new(),
            _ => read_pass()?,
        };
        let d = open_payload_bytes(&data, &pass, file)?;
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
        "status" => status(key, Paint::of(super::arg(args, 2, "") == "--color")),
        "config" => match super::arg(args, 2, "") {
            // 没启用独立浏览器，用的是这台 Mac 上的 Google Chrome：没有固定的配置，没什么可换的
            x if chrome_now(&email) => {
                let shown = crate::py::text::sh_quote(&name_now());
                let how = format!("要固定的硬件配置，先给它启用独立浏览器：{} browser setup {shown}", t().cmd);
                if !x.is_empty() {
                    return refuse(
                        "browser_config_none",
                        format!("{} 用的是 Google Chrome，没有固定的硬件配置。{how}", name_now()),
                    );
                }
                out!("{} 账号「{}」的浏览器配置", t().label, name_now());
                out!("  用的是这台 Mac 上的 Google Chrome，没有固定的硬件配置");
                out!("  {how}");
                Ok(())
            }
            "peek" => config::peek(key),
            "team" | "own" => {
                let _lock = Lock::acquire()?;
                config::switch(key, args[2].as_str())
            }
            "" => {
                let rec = record_of(&acc);
                let views = super::team::commercial::all_team_browser_views();
                let team = config::team_config(&views, t(), &email);
                out!("{} 账号「{}」的浏览器配置", t().label, name_now());
                for l in config::lines(&acc, rec.as_ref(), team.as_ref(), &name_now(), t().cmd, true) {
                    out!("{l}");
                }
                Ok(())
            }
            x => refuse("browser_usage", format!("只有 team（用 Team 定的）和 own（用这台自己的），不认识 {x}")),
        },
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
        "mode" => match super::team::commercial::resolve_account_browser(t(), &email) {
            Ok(Some(a)) => {
                out!("team\t{}", a.team_name);
                Ok(())
            }
            Ok(None) => {
                out!("pass");
                Ok(())
            }
            Err((code, why)) => refuse(code, why),
        },
        "team-export" => {
            let file = super::arg(args, 2, "");
            let force = match super::arg(args, 3, "") {
                "" => false,
                "--force" => true,
                x => return refuse("browser_usage", format!("不认识的参数：{x}")),
            };
            if file.is_empty() {
                return refuse("browser_usage", "要写上导出到哪个文件");
            }
            let (cookies, files, size, team_name) = export_team(key, file, force)?;
            out!("{}\n{cookies}\n{files}\n{}\n{team_name}", path::abspath(file), size_text(size));
            Ok(())
        }
        "push" => cloud_push(key, &email),
        "pull" => cloud_pull(key, &email, super::arg(args, 2, "latest")),
        "cloud" => cloud_versions(&email),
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
            let data_head = std::fs::read(file).ok();
            let pass = match data_head.as_deref().map(pack::peek_kdf) {
                Some(Ok(pack::PackKdf::Team { .. })) => Vec::new(),
                _ => read_pass()?,
            };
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
        assert!(import_path_ok("Default/Session Storage/000003.log"));
        assert!(import_path_ok("Default/IndexedDB/https_claude.ai_0.indexeddb.leveldb/000003.log"));
        assert!(import_path_ok("Default/IndexedDB/https_claude.ai_0.indexeddb.blob/1/02"));
        for bad in [
            "Default/Local Storage/leveldb/../../../.ssh/authorized_keys",
            "Default/Local Storage/leveldb/LOCK",
            "Default/Local Storage/leveldb/",
            "Default/IndexedDB/https_claude.ai_0.indexeddb.leveldb/LOCK",
            "Default/IndexedDB/../evil.indexeddb.leveldb/000003.log",
            "Default/IndexedDB/arbitrary_dir/000003.log",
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
