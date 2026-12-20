//! `CCA-Chromium` 内核管理：
//! - 统一经已激活的 Team 商业授权网关（`POST /v1/kernel/resolve`）获取 Cloudflare R2 5 分钟有效 SigV4 预签名 HTTPS 直链，
//!   下载 `.dmg`、核验 SHA-256 与代码签名后只读挂载提取到 `~/.cca/kernels/cca-chromium/versions/<ver>/CCA Chromium.app`。
//! - 多版本并存与原子热升级：`current.json`（及兼容的 `version.json`）记录当前版本与 `previous_version`，已打开的账号浏览器窗口
//!   继续运行旧目录不受打断，新打开的用新版本；支持 `cca browser kernel rollback` 一键原子回滚，自动清理无进程占用的旧版本目录。
//! - Apple Silicon（`arm64`）默认只用 `CCA-Chromium`（未装时提示一键安装，绝不退回系统默认浏览器）；Intel（`x86_64`）Mac 未装
//!   `CCA-Chromium` 时回退 `/Applications/Google Chrome.app`。

use super::identity;
use crate::cmd::dock::home_swapped;
use crate::cmd::presence::PRESENCE_PIN_RE;
use crate::cmd::team::plans::{badge, Paint};
use crate::cmd::{arg, arity, session};
use crate::core::base::CCA_HOME;
use crate::py::fail::{die, exit, Fail, R};
use crate::py::fs::{self, load_quiet, makedirs_mode, save_json};
use crate::py::hash::{compare_digest, Sha256Stream};
use crate::py::obj::{Dict, V};
use crate::py::plist::{self, P};
use crate::py::proc::{getenv, Cmd as Proc, In, Out};
use crate::py::shutil::TemporaryDirectory;
use crate::py::time::{monotonic, time};
use crate::py::url::urlsplit;
use crate::py::{json, path, signal, text};
use crate::{dict, err, err_raw, out, re};
use std::collections::HashSet;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

pub const CCA_CHROMIUM_BUNDLE_ID: &str = "io.ungoogled-software.ungoogled-chromium";
const MAX_DMG_BYTES: i64 = 2 * 1024 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KernelKind {
    CcaChromium,
    SystemChrome,
}

impl KernelKind {
    pub fn id(self) -> &'static str {
        match self {
            KernelKind::CcaChromium => "cca-chromium",
            KernelKind::SystemChrome => "system-chrome",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            KernelKind::CcaChromium => "CCA-Chromium",
            KernelKind::SystemChrome => "Google Chrome",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ActiveBrowser {
    pub kind: KernelKind,
    pub app_path: String,
    pub binary_path: String,
    pub exec_name: String,
    pub version: String,
    pub chromium_version: String,
}

#[derive(Debug, Clone)]
pub struct InstalledKernel {
    pub app_path: String,
    pub binary_path: String,
    pub exec_name: String,
    pub version: String,
    pub chromium_version: String,
    pub source: String,
    pub rollback_target: String,
}

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub channel: String,
    pub version: String,
    pub chromium_version: String,
    pub url: String,
    pub sha256: String,
    pub size: Option<i64>,
    pub catalog_url: String,
    pub pins: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum SuffixTok {
    Str(String),
    Num(u64),
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub struct VerKey {
    core: Vec<u64>,
    rank: u8,
    suffix: Vec<SuffixTok>,
}

/// 版本号排序键（与 `cca-browser` `kernels.parse_version_key` 完全一致）：
/// `159.0.8154.108-cca.2` > `159.0.8154.108-cca.1` > `159.0.8154.108` > `159.0.8154.108-beta.1`
pub fn parse_version_key(ver: &str) -> VerKey {
    let s = ver.trim().trim_start_matches(['v', 'V']);
    if s.is_empty() {
        return VerKey { core: Vec::new(), rank: 0, suffix: Vec::new() };
    }
    let (core_part, suffix_part) = match s.split_once('-') {
        Some((c, suf)) => (c, Some(suf)),
        None => (s, None),
    };
    let core: Vec<u64> = re!(r"\d+").findall(core_part).into_iter().filter_map(|t| t.parse::<u64>().ok()).collect();
    let Some(suf) = suffix_part else {
        return VerKey { core, rank: 1, suffix: Vec::new() };
    };
    let is_post = suf.to_ascii_lowercase().starts_with("cca");
    let mut suffix = Vec::new();
    for tok in suf.split(['.', '_', '-', '+']) {
        if tok.is_empty() {
            continue;
        }
        if tok.bytes().all(|b| b.is_ascii_digit()) {
            if let Ok(n) = tok.parse::<u64>() {
                suffix.push(SuffixTok::Num(n));
                continue;
            }
        }
        suffix.push(SuffixTok::Str(tok.to_ascii_lowercase()));
    }
    VerKey { core, rank: if is_post { 2 } else { 0 }, suffix }
}

pub fn extract_chromium_version(tag_or_ver: &str) -> String {
    re!(r"(\d+\.\d+\.\d+\.\d+)").search(tag_or_ver).map_or_else(String::new, |m| m.g(1).to_string())
}

pub fn hex64(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// 当前主机架构（`arm64` 或 `x86_64`）；测试沙箱里可通过 `CCA_BROWSER_ARCH` 模拟 Intel 回退
pub fn host_arch() -> &'static str {
    if home_swapped() {
        if let Some(a) = getenv("CCA_BROWSER_ARCH") {
            match a.as_str() {
                "arm64" => return "arm64",
                "x86_64" | "x64" => return "x86_64",
                _ => {}
            }
        }
    }
    if cfg!(target_arch = "aarch64") {
        "arm64"
    } else {
        "x86_64"
    }
}

pub fn kernel_dir_at(cca_home: &str) -> String {
    path::join_all(&[cca_home, "kernels", "cca-chromium"])
}

/// 解析 `.app` 应用包：返回 `(bundle_id, exec_name, binary_path, short_version)`
pub fn resolve_app_bundle(app_path: &str) -> Option<(String, String, String, String)> {
    if app_path.is_empty() || !path::isdir(app_path) || path::islink(app_path) {
        return None;
    }
    let (info_path, binary_path) = session::app_binary(app_path).ok()??;
    if !path::isfile(&binary_path) {
        return None;
    }
    let raw = std::fs::read(&info_path).ok()?;
    let info = plist::loads(&raw).ok()?;
    let text_of = |k: &str| info.get(k).and_then(P::as_str).map(|s| s.trim().to_string()).unwrap_or_default();
    let bundle_id = text_of("CFBundleIdentifier");
    let exec_name = text_of("CFBundleExecutable");
    let short_ver = text_of("CFBundleShortVersionString");
    if bundle_id.is_empty() || exec_name.is_empty() {
        return None;
    }
    Some((bundle_id, exec_name, binary_path, short_ver))
}

/// 这个内核要第几版的授权（Info.plist 的 `CCALicense`，license.rs）。0 是以前不验的
pub fn license_level(app_path: &str) -> i64 {
    let Ok(Some((info_path, _))) = session::app_binary(app_path) else { return 0 };
    let Some(info) = std::fs::read(&info_path).ok().and_then(|raw| plist::loads(&raw).ok()) else { return 0 };
    match info.get(super::license::PLIST_KEY) {
        Some(P::Int(n)) => i64::try_from(*n).unwrap_or(0).max(0),
        _ => 0,
    }
}

pub(crate) fn read_pointer(kdir: &str) -> Dict {
    for fname in ["current.json", "version.json"] {
        let fp = path::join(kdir, fname);
        if let Some(d) = load_quiet(&fp).and_then(|v| v.as_dict()) {
            return d;
        }
    }
    Dict::new()
}

pub(crate) fn write_pointer(kdir: &str, payload: &Dict) -> R<()> {
    makedirs_mode(kdir, 0o700)?;
    for fname in ["current.json", "version.json"] {
        save_json(&path::join(kdir, fname), &V::Dict(payload.clone()), Some(0o600), true)?;
    }
    Ok(())
}

pub(crate) fn find_app_in_dir(dir: &str) -> Option<String> {
    if !path::isdir(dir) || path::islink(dir) {
        return None;
    }
    for pref in ["CCA Chromium.app", "Chromium.app"] {
        let cand = path::join(dir, pref);
        if resolve_app_bundle(&cand).is_some() {
            return Some(cand);
        }
    }
    for name in fs::listdir_sorted(dir).unwrap_or_default() {
        if name.ends_with(".app") {
            let cand = path::join(dir, &name);
            if resolve_app_bundle(&cand).is_some() {
                return Some(cand);
            }
        }
    }
    None
}

fn list_installed_versions(kdir: &str) -> Vec<String> {
    let vroot = path::join(kdir, "versions");
    let mut found: Vec<String> = fs::listdir_sorted(&vroot)
        .unwrap_or_default()
        .into_iter()
        .filter(|n| !n.starts_with('.'))
        .filter(|n| find_app_in_dir(&path::join(&vroot, n)).is_some())
        .collect();
    found.sort_by_key(|a| std::cmp::Reverse(parse_version_key(a)));
    found
}

/// 检查这个目录是否正在被运行中的浏览器进程占用（占用的旧版本目录在热升级 GC 时绝不删除）
pub(crate) fn directory_in_use(target_dir: &str) -> bool {
    let real = path::realpath(target_dir);
    if real.is_empty() {
        return false;
    }
    let rows = session::ps_rows(&["-axww", "-o", "pid=,command="], 5.0, None);
    rows.into_iter().any(|(_, cmd)| cmd.contains(target_dir) || cmd.contains(&real))
}

/// 清掉没人用的旧版本：keep 里的、开着的、有账号停着的（关了自动更新：hold.rs）留着
pub(crate) fn gc_unused_versions(kdir: &str, keep: &HashSet<String>) {
    let vroot = path::join(kdir, "versions");
    let Ok(names) = fs::listdir_sorted(&vroot) else { return };
    let held = super::hold::versions_at(&path::dirname(&path::dirname(kdir)));
    let now = time();
    for name in names {
        let p = path::join(&vroot, &name);
        let Ok(st) = std::fs::symlink_metadata(&p) else { continue };
        if !st.file_type().is_dir() {
            continue;
        }
        if name.starts_with(".staging_") {
            if now - (st.mtime() as f64) > 900.0 {
                let _ = fs::rmtree(&p);
            }
            continue;
        }
        if name.starts_with('.') || keep.contains(&name) || held.contains(&name) {
            continue;
        }
        if !directory_in_use(&p) {
            let _ = fs::rmtree(&p);
        }
    }
}

/// 检测已安装的 `CCA-Chromium` 内核（先看 `<cca_home>/kernels/cca-chromium`，沙箱测试里支持 `CCA_CHROMIUM_APP` / `CCA_CHROME_APP`）
pub fn detect_cca_chromium_at(cca_home: &str) -> Option<InstalledKernel> {
    let kdir = kernel_dir_at(cca_home);
    let pointer = read_pointer(&kdir);
    let installed_versions = list_installed_versions(&kdir);
    let meta_ver = pointer.str("version").map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).unwrap_or_default();
    let prev_ver = pointer.str("previous_version").map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).unwrap_or_default();

    let mut candidates: Vec<(String, &'static str, String)> = Vec::new();
    if let Some(rel) = pointer.str("bundle_rel_path").map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && !s.contains("..")) {
        candidates.push((path::join(&kdir, &rel), "installed", meta_ver.clone()));
    }
    for v in &installed_versions {
        if let Some(app) = find_app_in_dir(&path::join_all(&[&kdir, "versions", v])) {
            candidates.push((app, "installed", v.clone()));
        }
    }
    if let Some(app) = find_app_in_dir(&kdir) {
        candidates.push((app, "installed", meta_ver.clone()));
    }

    if candidates.is_empty() && home_swapped() {
        if let Some(ov) = getenv("CCA_CHROMIUM_APP") {
            if !ov.is_empty() {
                candidates.push((ov, "env", String::new()));
            }
        } else if let Some(ov) = getenv("CCA_CHROME_APP").filter(|s| !s.is_empty()) {
            if let Some((bid, _, _, _)) = resolve_app_bundle(&ov) {
                if bid == CCA_CHROMIUM_BUNDLE_ID {
                    candidates.push((ov, "env", String::new()));
                }
            }
        }
    }

    for (cand, source, cand_ver) in candidates {
        let Some((bid, exec_name, binary_path, plist_ver)) = resolve_app_bundle(&cand) else { continue };
        if bid != CCA_CHROMIUM_BUNDLE_ID {
            continue;
        }
        let active_ver = if !cand_ver.is_empty() {
            cand_ver
        } else if !meta_ver.is_empty() {
            meta_ver.clone()
        } else {
            plist_ver.clone()
        };
        let cr_ver = {
            let from_tag = extract_chromium_version(&active_ver);
            if !from_tag.is_empty() {
                from_tag
            } else if let Some(pcr) = pointer.str("chromium_version").filter(|s| !s.trim().is_empty()) {
                pcr.trim().to_string()
            } else {
                plist_ver
            }
        };
        let rollback_target = if !prev_ver.is_empty() && prev_ver != active_ver && installed_versions.contains(&prev_ver) {
            prev_ver
        } else {
            installed_versions.iter().find(|v| **v != active_ver).cloned().unwrap_or_default()
        };
        return Some(InstalledKernel {
            app_path: path::realpath(&cand),
            binary_path,
            exec_name,
            version: active_ver,
            chromium_version: cr_ver,
            source: source.to_string(),
            rollback_target,
        });
    }
    None
}

/// 装着的某一版（账号停在这一版上：hold.rs；开着的实例是这一版）
pub fn installed_at(cca_home: &str, version: &str) -> Option<ActiveBrowser> {
    if version.is_empty() || version.starts_with('.') || version.contains('/') {
        return None;
    }
    let app = find_app_in_dir(&path::join_all(&[&kernel_dir_at(cca_home), "versions", version]))?;
    let (bid, exec_name, binary_path, plist_ver) = resolve_app_bundle(&app)?;
    let cr_ver = Some(extract_chromium_version(version)).filter(|s| !s.is_empty()).unwrap_or(plist_ver);
    (bid == CCA_CHROMIUM_BUNDLE_ID).then(|| ActiveBrowser {
        kind: KernelKind::CcaChromium,
        app_path: path::realpath(&app),
        binary_path,
        exec_name,
        version: version.to_string(),
        chromium_version: cr_ver,
    })
}

/// 这个进程是装着的哪一版 CCA-Chromium（照它的命令行）；不是的是 None
fn running_app(cca_home: &str, command: &str) -> Option<String> {
    list_installed_versions(&kernel_dir_at(cca_home)).iter().filter_map(|v| installed_at(cca_home, v)).map(|b| b.app_path).find(
        |app| {
            let binary = resolve_app_bundle(app).map(|(_, _, binary, _)| binary);
            binary.is_some_and(|b| command.starts_with(&format!("{b} ")))
        },
    )
}

pub fn detect_cca_chromium() -> Option<InstalledKernel> {
    detect_cca_chromium_at(&CCA_HOME)
}

/// 检测本机已安装的 `Google Chrome.app`（用于旧资料首次切换无损迁移 Cookie，以及 Intel `x86_64` Mac 回退）。
/// 沙箱测试（`home_swapped()`）里只看 `CCA_SYSTEM_CHROME_APP` 或 `CCA_CHROME_APP`，绝不碰宿主机真正的 `/Applications/Google Chrome.app`
pub fn detect_system_chrome() -> Option<ActiveBrowser> {
    let candidates: Vec<String> = if home_swapped() {
        if let Some(p) = getenv("CCA_SYSTEM_CHROME_APP") {
            if p.is_empty() {
                Vec::new()
            } else {
                vec![p]
            }
        } else if let Some(p) = getenv("CCA_CHROME_APP") {
            if p.is_empty() {
                Vec::new()
            } else {
                vec![p]
            }
        } else {
            Vec::new()
        }
    } else {
        vec!["/Applications/Google Chrome.app".to_string(), path::expanduser("~/Applications/Google Chrome.app").to_string()]
    };
    for app in &candidates {
        let Some((bid, exec_name, binary_path, short_ver)) = resolve_app_bundle(app) else { continue };
        if bid == CCA_CHROMIUM_BUNDLE_ID {
            continue;
        }
        let cr_ver = {
            let ex = extract_chromium_version(&short_ver);
            if ex.is_empty() {
                short_ver.clone()
            } else {
                ex
            }
        };
        return Some(ActiveBrowser {
            kind: KernelKind::SystemChrome,
            app_path: path::realpath(app),
            binary_path,
            exec_name,
            version: short_ver,
            chromium_version: cr_ver,
        });
    }
    None
}

/// 启用了独立浏览器的账号用哪个（没启用的用本机的 Google Chrome：setup.rs 的 `browser_of`）：
/// - 装了 `CCA-Chromium` 就用它；
/// - 没装时：Apple 芯片的 Mac 是 `None`（安装引导会装上）；Intel 的没有对应的安装包，用本机的 `Google Chrome.app`。
pub fn detect_active_browser_at(cca_home: &str) -> Option<ActiveBrowser> {
    if let Some(k) = detect_cca_chromium_at(cca_home) {
        return Some(ActiveBrowser {
            kind: KernelKind::CcaChromium,
            app_path: k.app_path,
            binary_path: k.binary_path,
            exec_name: k.exec_name,
            version: k.version,
            chromium_version: k.chromium_version,
        });
    }
    if host_arch() == "x86_64" {
        return detect_system_chrome();
    }
    None
}

pub fn detect_active_browser() -> Option<ActiveBrowser> {
    detect_active_browser_at(&CCA_HOME)
}

// ---- Cloudflare R2 预签名拉取与 DMG 验证安装 ----

/// 允许的商业预签名下载 HTTPS URL（无内嵌账号密码、无控制字符）
pub fn presigned_https_url_ok(url: &str) -> bool {
    if url.is_empty() || url.chars().any(|c| c <= ' ' || c == '\x7f' || c == '\\') {
        return false;
    }
    let Ok(p) = urlsplit(url) else { return false };
    p.scheme == "https"
        && matches!(p.port(), Ok(None | Some(1..=65535)))
        && p.username().is_none_or(|u| u.is_empty())
        && p.password().is_none_or(|u| u.is_empty())
        && p.fragment.is_empty()
        && p.hostname().is_some_and(|h| !h.is_empty())
}

fn same_https_authority(a: &str, b: &str) -> bool {
    let (Ok(pa), Ok(pb)) = (urlsplit(a), urlsplit(b)) else { return false };
    if pa.scheme != "https" || pb.scheme != "https" {
        return false;
    }
    let port_a = pa.port().ok().flatten().unwrap_or(443);
    let port_b = pb.port().ok().flatten().unwrap_or(443);
    pa.hostname().is_some() && pa.hostname() == pb.hostname() && port_a == port_b
}

/// 下载预签名的 HTTPS 文件的 curl 参数：绝不附带任何令牌头、不跟到别的协议去；支持 SPKI 公钥指纹钉住
fn presigned_curl(url: &str, pins: &[String], out_file: &str, limits: &[&str]) -> Vec<String> {
    let pinned = !pins.is_empty();
    let mut args: Vec<String> = ["curl", "-q", "-sS"].map(String::from).to_vec();
    if pinned {
        args.push("-k".into());
    }
    args.extend(
        [
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--proxy",
            "",
            "--noproxy",
            "*",
            "--no-netrc",
            "-L",
            "--max-redirs",
            "3",
            "--connect-timeout",
            "15",
        ]
        .map(String::from),
    );
    args.extend(limits.iter().map(|s| s.to_string()));
    if pinned {
        args.extend(["--pinnedpubkey".into(), pins.join(";")]);
    }
    args.extend(["-o".into(), out_file.to_string(), "-w".into(), "%{http_code}".into(), url.to_string()]);
    args
}

/// 下载商业网关签发的 Cloudflare R2 5 分钟有效预签名 HTTPS 文件，返回 HTTP 状态码（没下成是 0）
pub fn curl_download_presigned(url: &str, pins: &[String], out_file: &str) -> R<i64> {
    if !presigned_https_url_ok(url) {
        return die(format!("商业预签名下载地址不符合 HTTPS 安全规则：{url}"));
    }
    let args = presigned_curl(url, pins, out_file, &["-m", "600"]);
    let sent = Proc::new(args).stdin(In::Null).stdout(Out::Capture).stderr(Out::Null).timeout(615.0).run();
    signal::check()?;
    let Ok(r) = sent else { return Ok(0) };
    if r.rc != 0 {
        return Ok(0);
    }
    Ok(std::str::from_utf8(&r.stdout).ok().and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(0))
}

/// 下载的进度（stderr）：终端里原地刷新一行；不是终端的隔一会儿说一行（App 的提问会话显示最新的一行）
struct Progress {
    what: String,
    total: i64,
    tty: bool,
    /// 隔多久说一次；后台的不说（无穷大）
    every: f64,
    began: f64,
    /// 这一次从哪儿开始下的（接着上次的下）：算速度用
    first: i64,
    said: f64,
}

impl Progress {
    fn new(what: &str, total: Option<i64>) -> Progress {
        let tty = crate::cmd::remote::pty::isatty(2);
        let app = getenv("CCA_EVENTS").is_some_and(|s| !s.is_empty());
        let every = match (tty, app) {
            (true, _) => 0.2,
            (false, true) => 1.5,
            (false, false) => 10.0,
        };
        let (total, began) = (total.unwrap_or(0), monotonic());
        Progress { what: what.into(), total, tty, every, began, first: 0, said: f64::NEG_INFINITY }
    }

    /// 后台下载的：什么都不说
    fn quiet() -> Progress {
        Progress { every: f64::INFINITY, said: 0.0, tty: false, ..Progress::new("", None) }
    }

    fn says(&self) -> bool {
        self.every.is_finite()
    }

    fn text(&self, done: i64, now: f64) -> String {
        let mb = |n: i64| n / 1_000_000;
        let speed = (done - self.first).max(0) as f64 / (now - self.began).max(0.001);
        if self.total <= 0 {
            return format!("正在下载 {}：{} MB", self.what, mb(done));
        }
        let pct = (done.clamp(0, self.total) as f64 * 100.0 / self.total as f64).floor() as i64;
        let left = if now - self.began < 1.0 || speed < 1.0 {
            String::new()
        } else {
            format!("，{}", left_text((self.total - done).max(0) as f64 / speed))
        };
        if self.tty {
            let full = (pct / 5) as usize;
            let cells = "█".repeat(full) + &"░".repeat(20 - full);
            format!("  {cells} {pct}%  {} / {} MB{left}", mb(done), mb(self.total))
        } else {
            format!("正在下载 {}：{pct}%（{} / {} MB{left}）", self.what, mb(done), mb(self.total))
        }
    }

    fn tick(&mut self, done: i64) {
        let now = monotonic();
        if now - self.said < self.every {
            return;
        }
        self.said = now;
        let text = self.text(done, now);
        if self.tty {
            err_raw!("\r{text}\x1b[K");
            crate::py::io::flush_err();
        } else {
            err!("{text}");
        }
    }

    /// 擦掉终端里的那一行：接着说结果
    fn clear(&self) {
        if self.tty && self.said.is_finite() {
            err_raw!("\r\x1b[K");
            crate::py::io::flush_err();
        }
    }
}

fn left_text(secs: f64) -> String {
    match secs {
        s if s < 60.0 => format!("还要约 {} 秒", (s.ceil() as i64).max(1)),
        s if s < 5400.0 => format!("还要约 {} 分钟", (s / 60.0).ceil() as i64),
        _ => "还要一个多小时".into(),
    }
}

fn len_of(file: &str) -> i64 {
    std::fs::metadata(file).map_or(0, |m| m.len() as i64)
}

/// 边下边说进度地下一个大文件，接着 out_file 里已经有的往下下，最多 most 秒。返回 curl 的退出码和 HTTP 状态码。
/// 一分钟里几乎没动静（每秒不到 1 KB）就算断了，不傻等到总时限
fn download_with_progress(url: &str, pins: &[String], out_file: &str, progress: &mut Progress, most: i64) -> R<(i32, i64)> {
    if !presigned_https_url_ok(url) {
        return die(format!("商业预签名下载地址不符合 HTTPS 安全规则：{url}"));
    }
    let have = len_of(out_file);
    let most = most.to_string();
    let mut limits = vec!["--speed-limit", "1024", "--speed-time", "60", "-m", most.as_str()];
    if have > 0 {
        limits.extend(["-C", "-"]);
    }
    let args = presigned_curl(url, pins, out_file, &limits);
    progress.began = monotonic();
    progress.first = have;
    let Ok(mut child) = Proc::new(args).stdin(In::Null).stdout(Out::Capture).stderr(Out::Null).spawn() else { return Ok((-1, 0)) };
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) if !signal::pending() => {}
            _ => {
                let _ = child.kill();
                let _ = child.wait();
                progress.clear();
                signal::check()?;
                return Ok((-1, 0));
            }
        }
        progress.tick(len_of(out_file));
        std::thread::sleep(std::time::Duration::from_millis(100));
    };
    progress.clear();
    let mut said = String::new();
    if let Some(mut o) = child.stdout.take() {
        let _ = o.read_to_string(&mut said);
    }
    Ok((status.code().unwrap_or(-1), said.trim().parse().unwrap_or(0)))
}

fn sha256_file(file_path: &str) -> R<String> {
    let meta = std::fs::symlink_metadata(file_path)?;
    if !meta.is_file() {
        return die("安装包不是普通文件");
    }
    let mut f = std::fs::File::open(file_path)?;
    let mut h = Sha256Stream::new();
    let mut buf = vec![0u8; 1024 * 1024];
    loop {
        let n = match f.read(&mut buf) {
            Ok(0) => break,
            Ok(n) => n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e.into()),
        };
        h.update(&buf[..n]);
        signal::check()?;
    }
    Ok(h.hexdigest())
}

/// 经一个激活过的 Team 的授权网关（`POST /v1/kernel/resolve`）拿最新的 `CCA-Chromium` 在哪：下载地址 5 分钟有效
fn fetch_latest_from_team_service(view: &crate::cmd::team::commercial::TeamBrowserView) -> R<ReleaseInfo> {
    let (Some(grant), Some(seat)) = (&view.grant, &view.seat) else {
        return die(format!("「{}」的激活不完整：再激活一次（cca browser setup）", view.team.name));
    };
    let (endpoint, pins) = match crate::cmd::team::commercial::service_of(view) {
        Ok(x) => x,
        Err((_, why)) => return die(why),
    };
    let req = dict! {
        "tid" => view.team.id.as_str(),
        "arch" => host_arch(),
        "license" => super::license::LEVEL,
        "grant" => grant.to_dict(),
        "seat" => seat.to_dict(),
    };
    if let Some(adm) = load_quiet(&view.team.path("admins.json")).and_then(|v| v.as_dict()) {
        req.set("admins", adm);
    }
    let id_key = view.team.path("id_ed25519");
    let (code, j) = crate::cmd::team::commercial::commercial_post(&endpoint, &pins, "v1/kernel/resolve", Some(&id_key), &req, 20)?;
    if code != 200 {
        let msg =
            j.str("message").map(|s| s.to_string()).unwrap_or_else(|| format!("授权网关没有给下载地址（HTTP {code}）：过会儿再试"));
        return die(msg);
    }
    let version = j.str("version").map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).unwrap_or_default();
    let url = j.str("url").map(|s| s.trim().to_string()).unwrap_or_default();
    let sha256 = j.str("sha256").map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    if version.is_empty() || !presigned_https_url_ok(&url) || !hex64(&sha256) {
        return die("授权网关给的下载信息不完整：过会儿再试");
    }
    let cr_ver = j
        .str("chromium_version")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| extract_chromium_version(&version));
    let size = j.get("size").and_then(|x| x.as_int()).filter(|&n| n > 0 && n <= MAX_DMG_BYTES);
    let catalog_url = j.str("catalog_url").map(|s| s.trim().to_string()).filter(|s| presigned_https_url_ok(s)).unwrap_or_default();
    let explicit_pins: Vec<String> = j
        .list("url_pins")
        .map(|l| {
            l.items()
                .into_iter()
                .filter_map(|x| x.as_str().map(String::from))
                .filter(|p| PRESENCE_PIN_RE.fullmatch(p).is_some())
                .take(4)
                .collect()
        })
        .unwrap_or_default();
    let url_pins = if !explicit_pins.is_empty() {
        explicit_pins
    } else if same_https_authority(&url, &endpoint) {
        pins
    } else {
        Vec::new()
    };
    Ok(ReleaseInfo {
        channel: format!("r2:{}", &view.team.id[..8]),
        version,
        chromium_version: cr_ver,
        url,
        sha256,
        size,
        catalog_url,
        pins: url_pins,
    })
}

/// 没做成：stdout 一行 `原因码\t原因`、退出码 1（和 browser.rs 的 refuse 一样，bash 的 browser_fail 把它当 FAIL_CODE）
fn refuse<T>(code: &str, why: &str) -> R<T> {
    out!("{code}\t{}", clean_field(why));
    exit(1)
}

/// 没有能下载内核的 Team
const SERVICE_OFF: &str = "这台 Mac 上还没有激活过浏览器服务的 Team：运行 cca browser setup，它会开一个免费的再下载";

/// 查最新的 `CCA-Chromium`
pub fn fetch_latest_release() -> R<ReleaseInfo> {
    let Some(view) = crate::cmd::team::commercial::active_kernel_service_team() else {
        return die(SERVICE_OFF);
    };
    fetch_latest_from_team_service(&view)
}

/// `cca browser kernel` 用的：没查到时带上原因码
fn latest_or_refuse() -> R<ReleaseInfo> {
    if crate::cmd::team::commercial::active_kernel_service_team().is_none() {
        return refuse("browser_service_off", SERVICE_OFF);
    }
    match fetch_latest_release() {
        Err(Fail::Die(why)) => refuse("browser_download", &why),
        x => x,
    }
}

fn sys_tool(name: &str) -> &str {
    if home_swapped() {
        return name;
    }
    match name {
        "hdiutil" => "/usr/bin/hdiutil",
        "ditto" => "/usr/bin/ditto",
        "xattr" => "/usr/bin/xattr",
        "codesign" => "/usr/bin/codesign",
        "lipo" => "/usr/bin/lipo",
        _ => name,
    }
}

fn run_tool(args: &[&str], timeout: f64) -> R<(i32, String)> {
    let mut argv = Vec::with_capacity(args.len());
    argv.push(sys_tool(args[0]).to_string());
    argv.extend(args[1..].iter().map(|s| s.to_string()));
    let done = match Proc::new(argv).stdin(In::Null).capture().timeout(timeout).run() {
        Ok(d) => d,
        Err(_) => return die(format!("运行系统工具 {} 失败或超时", args[0])),
    };
    let mut combined = String::from_utf8_lossy(&done.stdout).into_owned();
    if !done.stderr.is_empty() {
        if !combined.is_empty() && !combined.ends_with('\n') {
            combined.push('\n');
        }
        combined.push_str(&String::from_utf8_lossy(&done.stderr));
    }
    Ok((done.rc, combined))
}

/// 核验提取出的 `CCA Chromium.app`：包结构、无符号链接逃逸、`CFBundleIdentifier`、可执行架构与 `codesign --verify --deep --strict`
pub fn verify_cca_chromium_bundle(app_path: &str) -> R<(String, String)> {
    let Some((bid, exec_name, binary_path, plist_ver)) = resolve_app_bundle(app_path) else {
        return die("提取的 CCA Chromium.app 缺少有效的 Info.plist 或可执行文件");
    };
    if bid != CCA_CHROMIUM_BUNDLE_ID {
        return die(format!("CCA Chromium.app 的产品标识不符：{bid}"));
    }
    let real_app = path::realpath(app_path);
    let expected_bin = path::join_all(&[&real_app, "Contents", "MacOS", &exec_name]);
    if path::realpath(&binary_path) != expected_bin {
        return die("CCA Chromium.app 关键可执行文件不能是外部链接");
    }
    let (rc, sig_out) = run_tool(&["codesign", "--verify", "--deep", "--strict", app_path], 120.0)?;
    if rc != 0 {
        return die(format!("CCA Chromium.app 代码签名完整性核验未通过：{}", text::strip(&sig_out)));
    }
    let (rc_lipo, archs) = run_tool(&["lipo", "-archs", &binary_path], 30.0)?;
    let want_arch = host_arch();
    if rc_lipo != 0 || !text::split_ws(&archs).contains(&want_arch) {
        return die(format!("CCA Chromium.app 不支持当前处理器架构（需要 {want_arch}，实际 {}）", text::strip(&archs)));
    }
    Ok((exec_name, plist_ver))
}

struct KernelInstallLock(std::fs::File);

impl KernelInstallLock {
    fn acquire(kdir: &str) -> R<Self> {
        Self::acquire_as(kdir, ".install.lock", "另一项 CCA-Chromium 内核安装或升级正在进行")
    }

    fn acquire_as(kdir: &str, name: &str, busy: &str) -> R<Self> {
        match Self::try_as(kdir, name)? {
            Some(lock) => Ok(lock),
            None => refuse("browser_kernel_busy", busy),
        }
    }

    /// 别人拿着的是 None
    fn try_as(kdir: &str, name: &str) -> R<Option<Self>> {
        makedirs_mode(kdir, 0o700)?;
        let lp = path::join(kdir, name);
        let f =
            std::fs::OpenOptions::new().read(true).write(true).create(true).custom_flags(libc::O_NOFOLLOW).mode(0o600).open(&lp)?;
        // SAFETY: f 活着，fd 有效
        Ok((unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0).then_some(Self(f)))
    }
}

impl Drop for KernelInstallLock {
    fn drop(&mut self) {
        // SAFETY: self.0 活着，fd 有效
        unsafe { libc::flock(self.0.as_raw_fd(), libc::LOCK_UN) };
    }
}

struct MountedDmg {
    mountpoint: String,
    active: bool,
}

impl MountedDmg {
    fn attach(dmg_path: &str, mountpoint: &str) -> R<Self> {
        makedirs_mode(mountpoint, 0o700)?;
        let (rc, out) = run_tool(&["hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", mountpoint, dmg_path], 120.0)?;
        if rc != 0 {
            return die(format!("挂载 CCA-Chromium DMG 失败：{}", text::strip(&out)));
        }
        Ok(Self { mountpoint: mountpoint.to_string(), active: true })
    }

    fn detach(&mut self) {
        if self.active {
            let _ = run_tool(&["hdiutil", "detach", &self.mountpoint, "-force"], 60.0);
            self.active = false;
        }
    }
}

impl Drop for MountedDmg {
    fn drop(&mut self) {
        self.detach();
    }
}

/// 将已核验过 SHA-256 的本地 `.dmg` 原子提取到 `<cca_home>/kernels/cca-chromium/versions/<ver>/CCA Chromium.app`，
/// 切换 `current.json` 并保留 `previous_version`
pub fn install_verified_dmg_at(
    cca_home: &str,
    dmg_path: &str,
    expected_sha256: &str,
    version: &str,
    chromium_version: &str,
    source: &str,
) -> R<(String, String, String)> {
    let expected = expected_sha256.trim().to_ascii_lowercase();
    if !hex64(&expected) {
        return die("缺少有效的 DMG SHA-256 校验值，拒绝安装");
    }
    let actual = sha256_file(dmg_path)?;
    if !compare_digest(actual.as_bytes(), expected.as_bytes()) {
        return die(format!("CCA-Chromium DMG SHA-256 校验不一致（期望 {}…，实际 {}…）", &expected[..12], &actual[..12]));
    }

    let kdir = kernel_dir_at(cca_home);
    let _lock = KernelInstallLock::acquire(&kdir)?;
    let vroot = path::join(&kdir, "versions");
    makedirs_mode(&vroot, 0o700)?;

    let old_pointer = read_pointer(&kdir);
    let old_ver = old_pointer.str("version").map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).unwrap_or_default();

    let tmp_mnt_parent = TemporaryDirectory::new("cca-cr-mnt-", &crate::py::fs::gettempdir())?;
    let mnt_dir = path::join(&tmp_mnt_parent.name, "mnt");
    let staging_dir = path::join(&vroot, &format!(".staging_{}_{}", std::process::id(), (time() * 1000.0) as i64));
    let staging_app = path::join(&staging_dir, "CCA Chromium.app");

    let res = (|| -> R<(String, String, String)> {
        let mut mnt = MountedDmg::attach(dmg_path, &mnt_dir)?;
        let Some(src_app) = find_app_in_dir(&mnt_dir) else {
            return die("DMG 镜像内未找到有效的 CCA Chromium.app");
        };
        makedirs_mode(&staging_dir, 0o700)?;
        let (rc_ditto, ditto_out) = run_tool(&["ditto", &src_app, &staging_app], 300.0)?;
        mnt.detach();
        if rc_ditto != 0 {
            return die(format!("复制 CCA Chromium.app 失败：{}", text::strip(&ditto_out)));
        }
        let _ = run_tool(&["xattr", "-cr", &staging_app], 60.0);
        let (_, plist_ver) = verify_cca_chromium_bundle(&staging_app)?;

        let norm_ver = {
            let v = version.trim().trim_start_matches(['v', 'V']);
            if !v.is_empty() {
                v.to_string()
            } else if !plist_ver.is_empty() {
                format!("{plist_ver}-cca.1")
            } else {
                "installed".to_string()
            }
        };
        let cr_ver = {
            let ex = extract_chromium_version(&norm_ver);
            if !ex.is_empty() {
                ex
            } else if !chromium_version.trim().is_empty() {
                chromium_version.trim().to_string()
            } else {
                plist_ver
            }
        };

        let mut final_ver = norm_ver.clone();
        let mut dest_dir = path::join(&vroot, &final_ver);
        if path::lexists(&dest_dir) {
            if directory_in_use(&dest_dir) {
                final_ver = format!("{norm_ver}.{}", time() as i64);
                dest_dir = path::join(&vroot, &final_ver);
            } else {
                fs::rmtree(&dest_dir)?;
            }
        }
        std::fs::rename(&staging_dir, &dest_dir)?;

        let prev_ver = if !old_ver.is_empty() && old_ver != final_ver {
            old_ver
        } else {
            old_pointer.str("previous_version").map(|s| s.to_string()).unwrap_or_default()
        };
        let new_pointer = dict! {
            "version" => final_ver.as_str(),
            "chromium_version" => cr_ver.as_str(),
            "bundle_rel_path" => format!("versions/{final_ver}/CCA Chromium.app"),
            "previous_version" => prev_ver.as_str(),
            "installed_at" => time(),
            "source" => source,
            "sha256" => actual.as_str(),
        };
        write_pointer(&kdir, &new_pointer)?;

        let mut keep = HashSet::new();
        keep.insert(final_ver.clone());
        if !prev_ver.is_empty() {
            keep.insert(prev_ver.clone());
        }
        gc_unused_versions(&kdir, &keep);
        Ok((final_ver, prev_ver, path::join(&dest_dir, "CCA Chromium.app")))
    })();

    if path::lexists(&staging_dir) {
        let _ = fs::rmtree(&staging_dir);
    }
    let _ = tmp_mnt_parent.cleanup();
    res
}

/// 下载并保存随附的热更新 `fingerprint_catalog.json`（可选：失败不阻断内核安装）
pub fn try_save_remote_catalog_with_pins(cca_home: &str, catalog_url: &str, pins: &[String]) {
    if catalog_url.is_empty() || !presigned_https_url_ok(catalog_url) {
        return;
    }
    let Ok(tmp_dir) = TemporaryDirectory::new("cca-cr-cat-", &crate::py::fs::gettempdir()) else { return };
    let dst = path::join(&tmp_dir.name, "fingerprint_catalog.json");
    if curl_download_presigned(catalog_url, pins, &dst).is_ok_and(|c| c == 200) {
        if let Ok(raw) = std::fs::read(&dst) {
            if let Some(d) = json::loads(&String::from_utf8_lossy(&raw)).ok().and_then(|v| v.as_dict()) {
                if d.list("hardware_tiers").is_some() || d.dict("os_versions").is_some() || d.dict("browser_versions").is_some() {
                    let kdir = kernel_dir_at(cca_home);
                    let _ = makedirs_mode(&kdir, 0o700);
                    let _ = save_json(&path::join(&kdir, "fingerprint_catalog.json"), &V::Dict(d), Some(0o600), false);
                }
            }
        }
    }
    let _ = tmp_dir.cleanup();
}

/// 在线下载最新 `CCA-Chromium` DMG 并原子安装/热升级
pub fn download_and_install_latest(force: bool) -> R<(bool, String, String, String)> {
    let mut rel = latest_or_refuse()?;
    let kdir = kernel_dir_at(&CCA_HOME);
    if !force {
        if let Some(cur) = detect_cca_chromium() {
            if cur.source == "installed" && parse_version_key(&cur.version) >= parse_version_key(&rel.version) {
                return Ok((false, cur.version, cur.rollback_target, cur.app_path));
            }
        }
    }
    let _one = KernelInstallLock::acquire_as(&kdir, ".download.lock", "另一个 cca 正在下载 CCA-Chromium：等它装好")?;
    let dmg_file = download_dmg(&kdir, &mut rel)?;
    err!("下载好了，正在校验、安装…");
    let done = install_verified_dmg_at(&CCA_HOME, &dmg_file, &rel.sha256, &rel.version, &rel.chromium_version, &rel.channel);
    let _ = std::fs::remove_file(&dmg_file); // 装上了就用不着了；没过校验的也不留（下次从头下）
    let (final_ver, prev_ver, app_path) = match done {
        Err(Fail::Die(why)) => return refuse("browser_kernel_bad", &why),
        x => x?,
    };
    try_save_remote_catalog_with_pins(&CCA_HOME, &rel.catalog_url, &rel.pins);
    Ok((true, final_ver, prev_ver, app_path))
}

/// 没下完的安装包放在 `<内核目录>/.download/<SHA-256 前 16 位>.dmg`：名字带着校验值，断了、按了 Ctrl-C 以后下次接着下的一定是
/// 同一份；别的版本没下完的清掉
fn part_file(kdir: &str, sha256: &str) -> R<String> {
    let dir = path::join(kdir, ".download");
    makedirs_mode(&dir, 0o700)?;
    let name = format!("{}.dmg", &sha256[..16]);
    for n in fs::listdir_sorted(&dir).unwrap_or_default() {
        if n.ends_with(".dmg") && n != name {
            let _ = std::fs::remove_file(path::join(&dir, &n));
        }
    }
    Ok(path::join(&dir, &name))
}

/// 下载安装包：断了接着下，最多接三次（预签名地址只管 5 分钟，每次重新要一个）。返回下好的文件
fn download_dmg(kdir: &str, rel: &mut ReleaseInfo) -> R<String> {
    let progress = Progress::new(&format!("CCA-Chromium {}", rel.chromium_version), rel.size);
    match download_parts(kdir, rel, progress, 3 * 7200)? {
        Ok(file) => Ok(file),
        Err(why) => refuse(
            "browser_download",
            &format!("没下载成 CCA-Chromium（{why}）。下好的那部分留着，网络好了再运行一次 cca browser setup 接着下"),
        ),
    }
}

/// 后台的自动更新下载安装包（clients/kernel.rs）：什么都不打印、不退出，和前台的共用没下完的那一份，最多 most 秒。返回下好的文件、它是哪一版
/// （下的时候又出了新版的话不是 rel 那一版）；没下成的是原因，下好的那部分留着、下次接着下
pub fn download_in_background(cca_home: &str, mut rel: ReleaseInfo, most: i64) -> R<Result<(String, ReleaseInfo), String>> {
    let kdir = kernel_dir_at(cca_home);
    let Some(_one) = KernelInstallLock::try_as(&kdir, ".download.lock")? else {
        return Ok(Err("另一个 cca 正在下载".into()));
    };
    Ok(download_parts(&kdir, &mut rel, Progress::quiet(), most)?.map(|file| (file, rel)))
}

fn download_parts(kdir: &str, rel: &mut ReleaseInfo, mut progress: Progress, most: i64) -> R<Result<String, String>> {
    let (until, mut why) = (monotonic() + most as f64, String::new());
    for turn in 0..3 {
        if turn > 0 {
            if progress.says() {
                err!("下载断了（{why}），接着下…");
            }
            signal::sleep(if home_swapped() { 0.1 } else { 2.0 })?;
            let again = match fetch_latest_release() {
                Err(Fail::Die(why)) => return Ok(Err(why)),
                x => x?,
            };
            if again.sha256 != rel.sha256 && progress.says() {
                progress = Progress::new(&format!("CCA-Chromium {}", again.chromium_version), again.size);
            }
            *rel = again;
        }
        let file = part_file(kdir, &rel.sha256)?;
        if rel.size.is_some_and(|n| len_of(&file) == n) {
            return Ok(Ok(file)); // 上次下完了、还没来得及装
        }
        let left = ((until - monotonic()) as i64).min(7200);
        if left < 5 {
            return Ok(Err("这次的时间用完了".into()));
        }
        let (rc, code) = download_with_progress(&rel.url, &rel.pins, &file, &mut progress, left)?;
        match (rc, code) {
            (0, 200 | 206) if rel.size.is_none_or(|n| len_of(&file) == n) => return Ok(Ok(file)),
            (0, 416) if rel.size.is_none() && len_of(&file) > 0 => return Ok(Ok(file)), // 已经下完了（网关没说多大，看不出来）
            // 下来的是报错的那一页、大小不对、服务器不给接着下：这一份不能要，从头来
            (0, _) | (33, 200..=299) | (36, _) => {
                why = if matches!(code, 200..=299) { "大小不对".into() } else { format!("HTTP {code}") };
                let _ = std::fs::remove_file(&file);
            }
            (33, _) => why = format!("HTTP {code}"),
            (28, _) => why = "太久没有动静".into(),
            _ => why = "网络断了".into(),
        }
    }
    Ok(Err(why))
}

/// 退回过的那一版：`rollback` 以后、又装上更新的以前。自动更新不再装它和比它旧的（手动的照装）
pub fn rolled_back_from(cca_home: &str) -> Option<String> {
    let pointer = read_pointer(&kernel_dir_at(cca_home));
    pointer.str("previous_version").filter(|_| pointer.str("source").as_deref() == Some("rollback")).map(|s| s.to_string())
}

/// 原子回滚到保留的上一版（或指定版本）`CCA-Chromium`
pub fn rollback_at(cca_home: &str, target_version: &str) -> R<(String, String, String)> {
    let kdir = kernel_dir_at(cca_home);
    let _lock = KernelInstallLock::acquire(&kdir)?;
    let pointer = read_pointer(&kdir);
    let installed_versions = list_installed_versions(&kdir);
    let cur_ver = pointer.str("version").map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).unwrap_or_default();

    let requested = target_version.trim().trim_start_matches(['v', 'V']);
    let mut chosen = if !requested.is_empty() {
        requested.to_string()
    } else {
        pointer.str("previous_version").map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).unwrap_or_default()
    };
    if chosen.is_empty() || chosen == cur_ver || !installed_versions.contains(&chosen) {
        if !requested.is_empty() {
            return die(format!("本地没有保留版本 {requested}（已保留版本：{}）", installed_versions.join(", ")));
        }
        chosen = installed_versions.iter().find(|v| **v != cur_ver).cloned().unwrap_or_default();
    }
    if chosen.is_empty() {
        return die("本地没有可回滚的历史 CCA-Chromium 版本");
    }
    let vdir = path::join_all(&[&kdir, "versions", &chosen]);
    let Some(app_path) = find_app_in_dir(&vdir) else {
        return die(format!("历史版本目录损坏，未找到应用包：{vdir}"));
    };
    let (_, plist_ver) = verify_cca_chromium_bundle(&app_path)?;
    let app_name = path::basename(&app_path);
    let cr_ver = {
        let ex = extract_chromium_version(&chosen);
        if !ex.is_empty() {
            ex
        } else {
            plist_ver
        }
    };
    let new_pointer = dict! {
        "version" => chosen.as_str(),
        "chromium_version" => cr_ver.as_str(),
        "bundle_rel_path" => format!("versions/{chosen}/{app_name}"),
        "previous_version" => cur_ver.as_str(),
        "installed_at" => time(),
        "source" => "rollback",
    };
    write_pointer(&kdir, &new_pointer)?;
    Ok((chosen, cur_ver, app_path))
}

// ---- CLI 子命令：`py browser-kernel path|running|auto|held|status|check|install|update|rollback` ----

fn clean_field(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn cmd_status(paint: Paint) -> R<()> {
    let cat = identity::load_effective_catalog();
    let cat_ver = cat.str("catalog_version").map(|s| s.to_string()).unwrap_or_else(|| "builtin".into());
    let cat_hot = path::isfile(&identity::catalog_override_path());

    out!("浏览器内核状态");
    match detect_cca_chromium() {
        Some(k) => {
            out!("  当前内核    CCA-Chromium {}（基于 Chromium {}）", k.version, k.chromium_version);
            out!("  程序位置    {}", k.app_path);
            if !k.rollback_target.is_empty() && k.source == "installed" {
                out!("  可回滚版本  {}（cca browser kernel rollback）", k.rollback_target);
            } else {
                out!("  可回滚版本  无");
            }
        }
        None => match detect_active_browser() {
            Some(b) => {
                out!(
                    "  当前内核    本机 {} {}（Intel Mac 回退；安装 CCA-Chromium：cca browser kernel install）",
                    b.kind.label(),
                    b.version
                );
                out!("  程序位置    {}", b.app_path);
            }
            None => {
                out!("  当前内核    还没装 CCA-Chromium（一步步装好：cca browser setup）");
            }
        },
    }
    if detect_cca_chromium().is_some() {
        if crate::cmd::clients::cu_mode() == "off" {
            out!("  自动更新    关着：客户端更新的自动检查关掉了，内核也不查（打开：cca clients mode auto；现在更新：cca browser kernel update）");
        } else {
            out!("  自动更新    有新版在后台装好，开着的窗口不受影响，下次打开时换上（一个账号要停在现在这一版：cca browser kernel auto off 账号）");
        }
        for (label, name, ver) in super::hold::list() {
            out!("              {label} 账号「{name}」关了，停在 {ver}");
        }
    }
    match crate::cmd::team::commercial::active_kernel_service_team() {
        Some(v) => {
            let plan = v.grant.as_ref().map_or(String::new(), |g| format!(" {}", badge(&g.plan, paint)));
            out!("  下载通道    「{}」{plan}", v.team.name);
        }
        None => out!("  下载通道    还没有（cca browser setup 会开一个免费的，不用注册）"),
    }
    out!("  指纹目录    {cat_ver}（{}）", if cat_hot { "含热更新目录" } else { "内置基线" });
    Ok(())
}

pub fn cmd_browser_kernel(args: &[String]) -> R<()> {
    arity("cmd_browser_kernel", args, 1, 3)?;
    match args[0].as_str() {
        // auto 账号的键 [on|off]：这个账号跟不跟着自动更新（hold.rs）
        "auto" => {
            arity("cmd_browser_kernel", args, 2, 3)?;
            super::hold::cmd(&args[1], arg(args, 2, ""))
        }
        // held：关了自动更新、停在某一版的账号，一行一个：工具的叫法、名字、哪一版
        "held" => {
            for (label, name, ver) in super::hold::list() {
                out!("{label}\t{}\t{}", clean_field(&name), clean_field(&ver));
            }
            Ok(())
        }
        // running 进程号 APP：这个账号开着的浏览器是哪个程序。APP 是现在该用的；内核在后台更新过了、这个窗口还是以前那一版的话给那一版的
        "running" => {
            arity("cmd_browser_kernel", args, 3, 3)?;
            let pid = &args[1];
            let ours = resolve_app_bundle(&args[2]).is_some_and(|(bid, _, _, _)| bid == CCA_CHROMIUM_BUNDLE_ID);
            let rows = if ours { session::ps_rows(&["-ww", "-o", "pid=,command=", "-p", pid], 5.0, None) } else { Vec::new() };
            let app = rows.iter().find(|(p, _)| p.to_string() == *pid).and_then(|(_, command)| running_app(&CCA_HOME, command));
            out!("{}", app.as_deref().unwrap_or(&args[2]));
            Ok(())
        }
        "path" => {
            // path [账号的键]：这个账号用哪个浏览器；不写账号是这台 Mac 上有没有能用的
            arity("cmd_browser_kernel", args, 1, 2)?;
            let got = match args.get(1) {
                Some(key) => {
                    let (_, email) = crate::core::model::parse_key(key);
                    match crate::cmd::team::commercial::resolve_account_browser(crate::core::tool::t(), &email) {
                        Ok(a) => super::setup::browser_of(key, a.is_some()),
                        Err(_) => super::setup::browser_of(key, true),
                    }
                }
                None => detect_active_browser().or_else(detect_system_chrome),
            };
            match got {
                Some(b) => {
                    out!(
                        "{}\t{}\t{}\t{}\t{}",
                        b.kind.id(),
                        clean_field(&b.app_path),
                        clean_field(&b.exec_name),
                        clean_field(&b.version),
                        clean_field(&b.chromium_version),
                    );
                    Ok(())
                }
                None => exit(1),
            }
        }
        "status" => cmd_status(Paint::of(arg(args, 1, "") == "--color")),
        "check" => {
            arity("cmd_browser_kernel", args, 1, 1)?;
            let rel = latest_or_refuse()?;
            match detect_cca_chromium() {
                Some(cur) => {
                    let st = if parse_version_key(&rel.version) > parse_version_key(&cur.version) { "update" } else { "current" };
                    out!("{st}\t{}\t{}\t{}", clean_field(&cur.version), clean_field(&rel.version), clean_field(&rel.channel));
                }
                None => {
                    out!("missing\t\t{}\t{}", clean_field(&rel.version), clean_field(&rel.channel));
                }
            }
            Ok(())
        }
        "install" | "update" => {
            let force = match arg(args, 1, "") {
                "" => false,
                "--force" => true,
                other => return Err(Fail::Die(format!("不认识的参数：{other}"))),
            };
            let (changed, ver, prev, app) = download_and_install_latest(force)?;
            // 上一版可能没有（第一次装）：放在最后，bash 的 read 会把中间空的一栏并掉
            out!(
                "{}\t{}\t{}\t{}",
                if changed { "installed" } else { "current" },
                clean_field(&ver),
                clean_field(&app),
                clean_field(&prev),
            );
            Ok(())
        }
        "rollback" => {
            arity("cmd_browser_kernel", args, 1, 2)?;
            let (chosen, prev, app) = rollback_at(&CCA_HOME, arg(args, 1, ""))?;
            out!("{}\t{}\t{}", clean_field(&chosen), clean_field(&app), clean_field(&prev));
            Ok(())
        }
        other => die(format!(
            "用法: browser-kernel path [账号] | auto 账号 [on|off] | status | check | install [--force] | update | rollback [版本]（不认识 {other}）"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn version_ordering_matches_cca_browser() {
        let k = parse_version_key;
        assert!(k("159.0.8154.108-cca.2") > k("159.0.8154.108-cca.1"));
        assert!(k("159.0.8154.108-cca.1") > k("159.0.8154.108"));
        assert!(k("159.0.8154.108") > k("159.0.8154.108-beta.2"));
        assert!(k("v159.0.8154.108-cca.10") > k("159.0.8154.108-cca.2"));
        assert!(k("160.0.8200.1-cca.1") > k("159.0.8154.108-cca.9"));
        assert_eq!(extract_chromium_version("v159.0.8154.108-cca.2"), "159.0.8154.108");
    }

    #[test]
    fn presigned_r2_url_and_authority_rules() {
        assert!(presigned_https_url_ok(
            "https://acct123.r2.cloudflarestorage.com/cca-prod/kernels/CCA-Chromium-159.0.8154.108-cca.2-arm64.dmg?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Expires=300&X-Amz-Signature=abcd"
        ));
        assert!(presigned_https_url_ok("https://127.0.0.1:18470/v1/kernel/blob/abc"));
        assert!(!presigned_https_url_ok("http://acct123.r2.cloudflarestorage.com/cca-prod/a.dmg"));
        assert!(!presigned_https_url_ok("https://user:pass@acct123.r2.cloudflarestorage.com/cca-prod/a.dmg"));
        assert!(!presigned_https_url_ok("https://acct123.r2.cloudflarestorage.com/cca-prod/a.dmg#frag"));

        assert!(same_https_authority("https://127.0.0.1:18470/v1/kernel/blob/t", "https://127.0.0.1:18470"));
        assert!(!same_https_authority(
            "https://acct123.r2.cloudflarestorage.com/cca-prod/a.dmg?X-Amz-Signature=1",
            "https://127.0.0.1:18470"
        ));
    }
}
