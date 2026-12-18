//! `CCA-Chromium` 内核管理（对齐 `cca-browser` 的 `kernels.py`）：
//! - 默认从 GitHub Releases（`rivia7/cca-chromium`，可由 `CCA_CHROMIUM_REPO` 或 `config.json` 的 `browser_kernel_repo` 覆盖；
//!   存有私有令牌时经 `curl -K -` stdin 传递且仅发给 `api.github.com`）拉取 `.dmg`、校验 `release-manifest.json` / `SHA256SUMS.txt`
//!   的 SHA-256，只读挂载并提取到 `~/.cca/kernels/cca-chromium/versions/<ver>/CCA Chromium.app`。
//! - 多版本并存与原子热升级：`current.json`（及兼容的 `version.json`）记录当前版本与 `previous_version`，已打开的账号浏览器窗口
//!   继续运行旧目录不受打断，新打开的用新版本；支持 `cca browser kernel rollback` 一键原子回滚，自动清理无进程占用的旧版本目录。
//! - Apple Silicon（`arm64`）默认只用 `CCA-Chromium`（未装时提示一键安装，绝不退回系统默认浏览器）；Intel（`x86_64`）Mac 未装
//!   `CCA-Chromium` 时回退 `/Applications/Google Chrome.app`。

use super::identity;
use crate::cmd::dock::home_swapped;
use crate::cmd::edition::token_ok;
use crate::cmd::secrets::ks_read;
use crate::cmd::{arg, arity, session};
use crate::core::base::{Lock, CCA_HOME, CFG, RO};
use crate::core::ctx::cfg_save;
use crate::core::model::cfg_load;
use crate::py::fail::{die, exit, Fail, R};
use crate::py::fs::{self, load_quiet, makedirs_mode, save_json};
use crate::py::hash::{compare_digest, Sha256Stream};
use crate::py::obj::{Dict, V};
use crate::py::plist::{self, P};
use crate::py::proc::{getenv, Cmd as Proc, In, Out};
use crate::py::shutil::TemporaryDirectory;
use crate::py::time::time;
use crate::py::url::urlsplit;
use crate::py::{json, path, signal, text};
use crate::{dict, out, re};
use std::collections::HashSet;
use std::io::Read;
use std::os::fd::AsRawFd;
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

pub const DEFAULT_REPO: &str = "rivia7/cca-chromium";
pub const CCA_CHROMIUM_BUNDLE_ID: &str = "io.ungoogled-software.ungoogled-chromium";
const TOKEN_SVC: &str = "cca-update-token";
const TOKEN_ACCT: &str = "github.com";
const MAX_DMG_BYTES: u64 = 2 * 1024 * 1024 * 1024;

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
    pub repo: String,
}

#[derive(Debug, Clone)]
pub struct ReleaseInfo {
    pub repo: String,
    pub version: String,
    pub chromium_version: String,
    pub url: String,
    pub sha256: String,
    pub size: Option<i64>,
    pub catalog_url: String,
    pub pins: Vec<String>,
    pub is_presigned: bool,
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

pub fn repo_ok(repo: &str) -> bool {
    re!(r"[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}").fullmatch(repo).is_some()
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

/// 读取当前配置的内核发布仓库：(仓库名, 来源: "env" | "config" | "default")
pub fn kernel_repo_with_source_at(cfg_file: &str, env_repo: Option<String>) -> (String, &'static str) {
    if let Some(r) = env_repo.map(|s| s.trim().to_string()).filter(|s| repo_ok(s)) {
        return (r, "env");
    }
    if let Some(r) = load_quiet(cfg_file)
        .and_then(|v| v.as_dict())
        .and_then(|d| d.str("browser_kernel_repo"))
        .map(|s| s.trim().to_string())
        .filter(|s| repo_ok(s))
    {
        return (r, "config");
    }
    (DEFAULT_REPO.to_string(), "default")
}

pub fn kernel_repo() -> String {
    kernel_repo_with_source_at(&CFG, getenv("CCA_CHROMIUM_REPO")).0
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

pub(crate) fn gc_unused_versions(kdir: &str, keep: &HashSet<String>) {
    let vroot = path::join(kdir, "versions");
    let Ok(names) = fs::listdir_sorted(&vroot) else { return };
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
        if name.starts_with('.') || keep.contains(&name) {
            continue;
        }
        if !directory_in_use(&p) {
            let _ = fs::rmtree(&p);
        }
    }
}

/// 检测已安装的 `CCA-Chromium` 内核（先看 `<cca_home>/kernels/cca-chromium`，沙箱测试里支持 `CCA_CHROMIUM_APP` / `CCA_CHROME_APP`）
pub fn detect_cca_chromium_at(cca_home: &str, cfg_file: &str, env_repo: Option<String>) -> Option<InstalledKernel> {
    let kdir = kernel_dir_at(cca_home);
    let pointer = read_pointer(&kdir);
    let installed_versions = list_installed_versions(&kdir);
    let meta_ver = pointer.str("version").map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).unwrap_or_default();
    let prev_ver = pointer.str("previous_version").map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).unwrap_or_default();
    let repo = kernel_repo_with_source_at(cfg_file, env_repo).0;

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
            repo,
        });
    }
    None
}

pub fn detect_cca_chromium() -> Option<InstalledKernel> {
    detect_cca_chromium_at(&CCA_HOME, &CFG, getenv("CCA_CHROMIUM_REPO"))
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

/// 当前生效的账号专属浏览器：
/// - 装了 `CCA-Chromium` 就一律用 `CCA-Chromium`；
/// - 未装时：Apple Silicon（`arm64`）返回 `None`（由交互层提示一键下载安装，绝不退回系统默认浏览器或本机 Chrome）；
///   Intel（`x86_64`）回退本机 `Google Chrome.app`。
pub fn detect_active_browser_at(cca_home: &str, cfg_file: &str, env_repo: Option<String>) -> Option<ActiveBrowser> {
    if let Some(k) = detect_cca_chromium_at(cca_home, cfg_file, env_repo) {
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
    detect_active_browser_at(&CCA_HOME, &CFG, getenv("CCA_CHROMIUM_REPO"))
}

// ---- GitHub Releases 拉取与 DMG 验证安装 ----

/// 允许访问的 GitHub 发布域名（HTTPS、无凭证、端口 443）
pub fn github_release_url_ok(url: &str) -> bool {
    if url.chars().any(|c| c <= ' ' || c == '\x7f' || c == '\\') {
        return false;
    }
    let Ok(p) = urlsplit(url) else { return false };
    if p.scheme != "https"
        || !matches!(p.port(), Ok(None | Some(443)))
        || !p.username().is_none_or(|u| u.is_empty())
        || !p.password().is_none_or(|u| u.is_empty())
        || !p.fragment.is_empty()
    {
        return false;
    }
    let Some(host) = p.hostname() else { return false };
    matches!(
        host.as_str(),
        "api.github.com"
            | "github.com"
            | "objects.githubusercontent.com"
            | "release-assets.githubusercontent.com"
            | "raw.githubusercontent.com"
            | "codeload.github.com"
    )
}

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

/// 下载商业网关签发的 5 分钟有效预签名 HTTPS 文件（绝不附带任何令牌头；支持网关 `pins` 钉住公钥）
pub fn curl_download_presigned(url: &str, pins: &[String], out_file: &str) -> R<i64> {
    if !presigned_https_url_ok(url) {
        return die(format!("商业预签名下载地址不符合 HTTPS 安全规则：{url}"));
    }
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
            "-m",
            "600",
        ]
        .map(String::from),
    );
    if pinned {
        args.extend(["--pinnedpubkey".into(), pins.join(";")]);
    }
    args.extend(["-o".into(), out_file.to_string(), "-w".into(), "%{http_code}".into(), url.to_string()]);
    let sent = Proc::new(args).stdin(In::Null).stdout(Out::Capture).stderr(Out::Null).timeout(615.0).run();
    signal::check()?;
    let Ok(r) = sent else { return Ok(0) };
    if r.rc != 0 {
        return Ok(0);
    }
    Ok(std::str::from_utf8(&r.stdout).ok().and_then(|s| s.trim().parse::<i64>().ok()).unwrap_or(0))
}

pub fn has_private_github_token() -> bool {
    resolve_github_token().is_some()
}

fn resolve_github_token() -> Option<String> {
    if home_swapped() {
        if let Some(t) = getenv("CCA_GITHUB_TOKEN").filter(|t| token_ok(t)) {
            return Some(t);
        }
    }
    if *RO {
        return None;
    }
    let (rc, tok) = ks_read(TOKEN_SVC, TOKEN_ACCT);
    (rc == 0 && token_ok(&tok)).then_some(tok)
}

fn curl_get(url: &str, token: Option<&str>, out_file: Option<&str>, octet_stream: bool) -> R<(i64, Vec<u8>)> {
    if !github_release_url_ok(url) {
        return die(format!("内核更新地址不符合 GitHub HTTPS 安全规则：{url}"));
    }
    let is_api = urlsplit(url).ok().and_then(|p| p.hostname()).as_deref() == Some("api.github.com");
    let use_tok = token.filter(|_| is_api);
    let max_secs = if out_file.is_some() { 600 } else { 30 };
    let accept = if octet_stream { "Accept: application/octet-stream" } else { "Accept: application/vnd.github+json" };

    let mut args: Vec<String> = ["curl", "-q", "-sS"].map(String::from).to_vec();
    if use_tok.is_some() {
        args.extend(["-K".into(), "-".into()]);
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
            "5",
            "--connect-timeout",
            "15",
            "-m",
            &max_secs.to_string(),
            "-H",
            accept,
            "-H",
            "X-GitHub-Api-Version: 2022-11-28",
        ]
        .map(String::from),
    );
    if let Some(f) = out_file {
        args.extend(["-o".into(), f.to_string()]);
    }
    args.extend(["-w".into(), "\n%{http_code}".into(), url.to_string()]);

    let cmd = Proc::new(args).stdout(Out::Capture).stderr(Out::Null).timeout((max_secs + 15) as f64);
    let sent = match use_tok {
        Some(t) => cmd.input(format!("header = \"Authorization: Bearer {t}\"\n").into_bytes()).run(),
        None => cmd.stdin(In::Null).run(),
    };
    signal::check()?;
    let Ok(r) = sent else { return Ok((0, Vec::new())) };
    let raw = r.stdout;
    let (body, code_bytes) = match raw.iter().rposition(|&b| b == b'\n') {
        Some(i) => (raw[..i].to_vec(), &raw[i + 1..]),
        None => (Vec::new(), &raw[..]),
    };
    let code = std::str::from_utf8(code_bytes).ok().and_then(|c| c.trim().parse::<i64>().ok()).unwrap_or(0);
    if r.rc != 0 {
        return Ok((0, Vec::new()));
    }
    // 公开仓库在没有写 http_code 的本地假 curl 分支里（如 github.com/.../releases/download/* 直接拷贝文件）stdout 为空，算 200
    let effective_code = if code == 0 && out_file.is_some_and(path::isfile) { 200 } else { code };
    Ok((effective_code, body))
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

fn asset_download_url(asset: &Dict, has_token: bool) -> String {
    if has_token {
        if let Some(u) = asset.str("url").filter(|s| !s.is_empty()) {
            return u.to_string();
        }
    }
    asset.str("browser_download_url").or_else(|| asset.str("url")).map(|s| s.to_string()).unwrap_or_default()
}

/// 从发布列表 JSON 解析最适合当前架构的最新 `CCA-Chromium` DMG 元数据（`fetch_text` 获取 `release-manifest.json` / `SHA256SUMS.txt`）
pub fn pick_release_from_list(
    repo: &str,
    releases_json: &[u8],
    arch_hint: &str,
    has_token: bool,
    mut fetch_text: impl FnMut(&str) -> R<Option<Vec<u8>>>,
) -> R<Option<ReleaseInfo>> {
    let text_str = String::from_utf8_lossy(releases_json);
    let Some(list) = json::loads(&text_str).ok().and_then(|v| v.as_list()) else {
        return Ok(None);
    };
    let other_arch = if arch_hint == "arm64" { "x86_64" } else { "arm64" };
    let mut best: Option<(VerKey, ReleaseInfo)> = None;

    for item in list.items() {
        let Some(rel) = item.as_dict() else { continue };
        if rel.truthy("draft") || rel.truthy("prerelease") {
            continue;
        }
        let tag = rel.str("tag_name").map(|s| s.trim().to_string()).unwrap_or_default();
        if tag.is_empty() {
            continue;
        }
        let mut norm_ver = tag.trim_start_matches(['v', 'V']).to_string();
        let Some(assets) = rel.list("assets") else { continue };

        let mut dmg_asset: Option<Dict> = None;
        let mut manifest_url = String::new();
        let mut sha_sums_url = String::new();
        let mut catalog_url = String::new();

        for a in assets.items() {
            let Some(asset) = a.as_dict() else { continue };
            let aname = asset.str("name").map(|s| s.to_string()).unwrap_or_default();
            let low = aname.to_ascii_lowercase();
            if low == "release-manifest.json" {
                manifest_url = asset_download_url(&asset, has_token);
            } else if low == "sha256sums.txt" {
                sha_sums_url = asset_download_url(&asset, has_token);
            } else if low == "fingerprint_catalog.json" {
                catalog_url = asset_download_url(&asset, has_token);
            } else if low.ends_with(".dmg") && !low.starts_with("cca-browser") {
                // 若文件名显式标了另一架构（如 x86_64 vs arm64），跳过它
                if low.contains(other_arch) && !low.contains(arch_hint) && !low.contains("universal") {
                    continue;
                }
                let replace = match &dmg_asset {
                    None => true,
                    Some(cur) => {
                        let cur_low = cur.str("name").map(|s| s.to_ascii_lowercase()).unwrap_or_default();
                        (low.contains("cca-chromium") && !cur_low.contains("cca-chromium"))
                            || (low.contains(arch_hint) && !cur_low.contains(arch_hint))
                    }
                };
                if replace {
                    dmg_asset = Some(asset);
                }
            }
        }
        let Some(dmg) = dmg_asset else { continue };
        let dmg_name = dmg.str("name").map(|s| s.to_string()).unwrap_or_else(|| "CCA-Chromium.dmg".into());
        let dmg_url = asset_download_url(&dmg, has_token);
        if dmg_url.is_empty() || !github_release_url_ok(&dmg_url) {
            continue;
        }
        let dmg_size = dmg.get("size").and_then(|v| v.as_int()).filter(|n| *n > 0 && (*n as u64) <= MAX_DMG_BYTES);

        let mut expected_sha = String::new();
        let mut cr_ver = extract_chromium_version(&norm_ver);

        if !manifest_url.is_empty() && github_release_url_ok(&manifest_url) {
            if let Some(raw) = fetch_text(&manifest_url)? {
                if let Some(m) = json::loads(&String::from_utf8_lossy(&raw)).ok().and_then(|v| v.as_dict()) {
                    let m_dmg = m.str("dmg_name").map(|s| s.to_string()).unwrap_or_default();
                    if m_dmg.is_empty() || m_dmg == dmg_name {
                        if let Some(sh) = m.str("sha256").map(|s| s.trim().to_ascii_lowercase()).filter(|s| hex64(s)) {
                            expected_sha = sh;
                        }
                    }
                    if let Some(cv) = m.str("chromium_version").filter(|s| !s.trim().is_empty()) {
                        cr_ver = cv.trim().to_string();
                    }
                    if let Some(mv) = m.str("version").filter(|s| !s.trim().is_empty()) {
                        norm_ver = mv.trim().trim_start_matches(['v', 'V']).to_string();
                    }
                }
            }
        }
        if expected_sha.is_empty() && !sha_sums_url.is_empty() && github_release_url_ok(&sha_sums_url) {
            if let Some(raw) = fetch_text(&sha_sums_url)? {
                for line in String::from_utf8_lossy(&raw).lines() {
                    let parts = text::split_ws(line);
                    if parts.len() >= 2 && parts[parts.len() - 1].trim_start_matches('*') == dmg_name {
                        let cand = parts[0].to_ascii_lowercase();
                        if hex64(&cand) {
                            expected_sha = cand;
                            break;
                        }
                    }
                }
            }
        }
        // GitHub API 的 asset 自带 digest: "sha256:..." 时也可作为兜底校验值
        if expected_sha.is_empty() {
            if let Some(dig) = dmg.str("digest") {
                if let Some(sh) = dig.strip_prefix("sha256:").map(|s| s.trim().to_ascii_lowercase()).filter(|s| hex64(s)) {
                    expected_sha = sh;
                }
            }
        }
        if !hex64(&expected_sha) {
            continue; // 没有可核验的 SHA-256 绝不下载挂载
        }

        let key = parse_version_key(&norm_ver);
        let info = ReleaseInfo {
            repo: repo.to_string(),
            version: norm_ver,
            chromium_version: cr_ver,
            url: dmg_url,
            sha256: expected_sha,
            size: dmg_size,
            catalog_url,
            pins: Vec::new(),
            is_presigned: false,
        };
        if best.as_ref().is_none_or(|(bk, _)| &key > bk) {
            best = Some((key, info));
        }
    }
    Ok(best.map(|(_, info)| info))
}

/// 经已激活的 Team 商业网关（`POST /v1/kernel/resolve`）获取 5 分钟有效预签名 `CCA-Chromium` 发布信息
fn fetch_latest_from_team_service(view: &crate::cmd::team::commercial::TeamBrowserView) -> R<ReleaseInfo> {
    let (Some(grant), Some(seat)) = (&view.grant, &view.seat) else {
        return die("Team 缺少有效的商业配额或设备席位凭证");
    };
    let req = dict! {
        "tid" => view.team.id.as_str(),
        "arch" => host_arch(),
        "grant" => grant.to_dict(),
        "seat" => seat.to_dict(),
    };
    if let Some(adm) = load_quiet(&view.team.path("admins.json")).and_then(|v| v.as_dict()) {
        req.set("admins", adm);
    }
    let id_key = view.team.path("id_ed25519");
    let (code, j) =
        crate::cmd::team::commercial::commercial_post(&view.endpoint, &view.pins, "v1/kernel/resolve", Some(&id_key), &req, 20)?;
    if code != 200 {
        let msg = j.str("message").map(|s| s.to_string()).unwrap_or_else(|| format!("商业网关未能签发内核下载地址（HTTP {code}）"));
        return die(msg);
    }
    let version = j.str("version").map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).unwrap_or_default();
    let url = j.str("url").map(|s| s.trim().to_string()).unwrap_or_default();
    let sha256 = j.str("sha256").map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
    if version.is_empty() || !presigned_https_url_ok(&url) || !hex64(&sha256) {
        return die("商业网关返回的内核版本、预签名地址或 SHA-256 校验值不合法");
    }
    let cr_ver = j
        .str("chromium_version")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| extract_chromium_version(&version));
    let size = j.get("size").and_then(|x| x.as_int()).filter(|&n| n > 0);
    let catalog_url = j.str("catalog_url").map(|s| s.trim().to_string()).filter(|s| presigned_https_url_ok(s)).unwrap_or_default();
    Ok(ReleaseInfo {
        repo: format!("commercial:{}", &view.team.id[..8]),
        version,
        chromium_version: cr_ver,
        url,
        sha256,
        size,
        catalog_url,
        pins: view.pins.clone(),
        is_presigned: true,
    })
}

/// 查询最新的 `CCA-Chromium` 发布版（未显式覆盖仓库且本机有已激活 Team `browser_service` 时优先走商业预签名通道）
pub fn fetch_latest_release(repo_override: Option<&str>) -> R<ReleaseInfo> {
    if repo_override.filter(|s| !s.is_empty()).is_none()
        && kernel_repo_with_source_at(&CFG, getenv("CCA_CHROMIUM_REPO")).1 == "default"
    {
        if let Some(view) = crate::cmd::team::commercial::active_kernel_service_team() {
            return fetch_latest_from_team_service(&view);
        }
    }
    let repo = match repo_override.filter(|s| !s.is_empty()) {
        Some(r) => r.to_string(),
        None => kernel_repo(),
    };
    if !repo_ok(&repo) {
        return die(format!("内核仓库名格式不对（应为 owner/repo）：{repo}"));
    }
    let tok = resolve_github_token();
    let api_url = format!("https://api.github.com/repos/{repo}/releases?per_page=10");
    let (code, body) = curl_get(&api_url, tok.as_deref(), None, false)?;
    if code == 401 || code == 403 {
        return die(format!("访问 GitHub 仓库 {repo} 被拒绝（HTTP {code}，可能触发限流或令牌失效）"));
    }
    if code != 200 {
        return die(format!("无法连接 GitHub 查询 {repo} 的内核发布列表（HTTP {code}）"));
    }
    let picked = pick_release_from_list(&repo, &body, host_arch(), tok.is_some(), |asset_url| {
        let tmp_dir = TemporaryDirectory::new("cca-cr-meta-", &crate::py::fs::gettempdir())?;
        let dst = path::join(&tmp_dir.name, "meta");
        let (c, _) = curl_get(asset_url, tok.as_deref(), Some(&dst), true)?;
        let out = if c == 200 && path::isfile(&dst) { std::fs::read(&dst).ok() } else { None };
        let _ = tmp_dir.cleanup();
        Ok(out)
    })?;
    match picked {
        Some(info) => Ok(info),
        None => die(format!("在 GitHub 仓库 {repo} 中未找到适合 {} 且带 SHA-256 校验值的 CCA-Chromium DMG 发布包", host_arch())),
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
        makedirs_mode(kdir, 0o700)?;
        let lp = path::join(kdir, ".install.lock");
        let f =
            std::fs::OpenOptions::new().read(true).write(true).create(true).custom_flags(libc::O_NOFOLLOW).mode(0o600).open(&lp)?;
        // SAFETY: f 活着，fd 有效
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
            return die("另一项 CCA-Chromium 内核安装或升级正在进行");
        }
        Ok(Self(f))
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
pub fn try_save_remote_catalog_with_pins(cca_home: &str, catalog_url: &str, pins: &[String], is_presigned: bool) {
    if catalog_url.is_empty() {
        return;
    }
    if is_presigned {
        if !presigned_https_url_ok(catalog_url) {
            return;
        }
    } else if !github_release_url_ok(catalog_url) {
        return;
    }
    let Ok(tmp_dir) = TemporaryDirectory::new("cca-cr-cat-", &crate::py::fs::gettempdir()) else { return };
    let dst = path::join(&tmp_dir.name, "fingerprint_catalog.json");
    let ok = if is_presigned {
        curl_download_presigned(catalog_url, pins, &dst).is_ok_and(|c| c == 200)
    } else {
        let tok = resolve_github_token();
        curl_get(catalog_url, tok.as_deref(), Some(&dst), true).is_ok_and(|(c, _)| c == 200)
    };
    if ok {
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
    let rel = fetch_latest_release(None)?;
    if !force {
        if let Some(cur) = detect_cca_chromium() {
            if cur.source == "installed" && parse_version_key(&cur.version) >= parse_version_key(&rel.version) {
                return Ok((false, cur.version, cur.rollback_target, cur.app_path));
            }
        }
    }
    let tmp_dir = TemporaryDirectory::new("cca-cr-dl-", &crate::py::fs::gettempdir())?;
    let dmg_file = path::join(&tmp_dir.name, "cca-chromium.dmg");
    let res = (|| -> R<(bool, String, String, String)> {
        let code = if rel.is_presigned {
            curl_download_presigned(&rel.url, &rel.pins, &dmg_file)?
        } else {
            let tok = resolve_github_token();
            curl_get(&rel.url, tok.as_deref(), Some(&dmg_file), true)?.0
        };
        if code != 200 || !path::isfile(&dmg_file) {
            return die(format!("下载 CCA-Chromium 安装包失败（HTTP {code}）"));
        }
        if let Some(want_len) = rel.size {
            let got_len = std::fs::metadata(&dmg_file)?.len() as i64;
            if got_len != want_len {
                return die(format!("下载的 DMG 大小不符（期望 {want_len} 字节，实际 {got_len} 字节）"));
            }
        }
        let source_tag = if rel.is_presigned { rel.repo.clone() } else { format!("github:{}", rel.repo) };
        let (final_ver, prev_ver, app_path) =
            install_verified_dmg_at(&CCA_HOME, &dmg_file, &rel.sha256, &rel.version, &rel.chromium_version, &source_tag)?;
        try_save_remote_catalog_with_pins(&CCA_HOME, &rel.catalog_url, &rel.pins, rel.is_presigned);
        Ok((true, final_ver, prev_ver, app_path))
    })();
    let _ = tmp_dir.cleanup();
    res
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

// ---- CLI 子命令：`py browser-kernel path|status|check|install|update|rollback|repo` ----

fn clean_field(s: &str) -> String {
    s.replace(['\t', '\n', '\r'], " ")
}

fn cmd_status() -> R<()> {
    let (repo, repo_src) = kernel_repo_with_source_at(&CFG, getenv("CCA_CHROMIUM_REPO"));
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
                out!("  当前内核    未安装 CCA-Chromium（运行 cca browser kernel install 一键下载安装）");
            }
        },
    }
    let src_note = match repo_src {
        "env" => "环境变量 CCA_CHROMIUM_REPO",
        "config" => "config.json 配置",
        _ => "默认公开源",
    };
    out!("  发布仓库    {repo}（{src_note}）");
    out!("  指纹目录    {cat_ver}（{}）", if cat_hot { "含热更新目录" } else { "内置基线" });
    Ok(())
}

pub fn cmd_browser_kernel(args: &[String]) -> R<()> {
    arity("cmd_browser_kernel", args, 1, 3)?;
    match args[0].as_str() {
        "path" => {
            arity("cmd_browser_kernel", args, 1, 1)?;
            match detect_active_browser() {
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
        "status" => {
            arity("cmd_browser_kernel", args, 1, 1)?;
            cmd_status()
        }
        "check" => {
            arity("cmd_browser_kernel", args, 1, 1)?;
            let rel = fetch_latest_release(None)?;
            match detect_cca_chromium() {
                Some(cur) => {
                    let st = if parse_version_key(&rel.version) > parse_version_key(&cur.version) { "update" } else { "current" };
                    out!("{st}\t{}\t{}\t{}", clean_field(&cur.version), clean_field(&rel.version), clean_field(&rel.repo));
                }
                None => {
                    out!("missing\t\t{}\t{}", clean_field(&rel.version), clean_field(&rel.repo));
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
            out!(
                "{}\t{}\t{}\t{}",
                if changed { "installed" } else { "current" },
                clean_field(&ver),
                clean_field(&prev),
                clean_field(&app),
            );
            Ok(())
        }
        "rollback" => {
            arity("cmd_browser_kernel", args, 1, 2)?;
            let (chosen, prev, app) = rollback_at(&CCA_HOME, arg(args, 1, ""))?;
            out!("{}\t{}\t{}", clean_field(&chosen), clean_field(&prev), clean_field(&app));
            Ok(())
        }
        "repo" => {
            arity("cmd_browser_kernel", args, 1, 2)?;
            let want = arg(args, 1, "");
            if want.is_empty() {
                let (repo, src) = kernel_repo_with_source_at(&CFG, getenv("CCA_CHROMIUM_REPO"));
                out!("{repo}\t{src}");
                return Ok(());
            }
            let _lock = Lock::acquire()?;
            let c = cfg_load()?;
            if matches!(want, "-" | "default" | "--reset" | "reset") {
                c.pop("browser_kernel_repo");
                cfg_save(&c)?;
                out!("{DEFAULT_REPO}");
                return Ok(());
            }
            if !repo_ok(want) {
                return die(format!("仓库写成 owner/名字：{want}"));
            }
            c.set("browser_kernel_repo", want);
            cfg_save(&c)?;
            out!("{want}");
            Ok(())
        }
        other => die(format!("用法: browser-kernel path | status | check | install [--force] | update | rollback [版本] | repo [owner/名字|-]（不认识 {other}）")),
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
    fn github_url_whitelist_and_release_picker() {
        assert!(github_release_url_ok("https://api.github.com/repos/rivia7/cca-chromium/releases?per_page=10"));
        assert!(github_release_url_ok(
            "https://github.com/rivia7/cca-chromium/releases/download/v159.0.8154.108-cca.2/CCA-Chromium.dmg"
        ));
        assert!(github_release_url_ok("https://objects.githubusercontent.com/github-production-release-asset/123"));
        assert!(!github_release_url_ok("http://github.com/rivia7/cca-chromium/releases/download/v1/a.dmg"));
        assert!(!github_release_url_ok("https://evil.example.com/CCA-Chromium.dmg"));
        assert!(!github_release_url_ok("https://user:pass@github.com/rivia7/cca-chromium"));

        let sha = "a".repeat(64);
        let rels = r#"[{"tag_name":"v159.0.8154.108-cca.2","draft":false,"prerelease":false,"assets":[
                {"name":"CCA-Chromium-159.0.8154.108-cca.2-macos-arm64.dmg","size":12345,"browser_download_url":"https://github.com/rivia7/cca-chromium/releases/download/v159.0.8154.108-cca.2/CCA-Chromium-159.0.8154.108-cca.2-macos-arm64.dmg"},
                {"name":"release-manifest.json","browser_download_url":"https://github.com/rivia7/cca-chromium/releases/download/v159.0.8154.108-cca.2/release-manifest.json"}
            ]}]"#;
        let manifest = format!(
            r#"{{"version":"159.0.8154.108-cca.2","chromium_version":"159.0.8154.108","dmg_name":"CCA-Chromium-159.0.8154.108-cca.2-macos-arm64.dmg","sha256":"{sha}"}}"#
        );
        let picked = pick_release_from_list("rivia7/cca-chromium", rels.as_bytes(), "arm64", false, |_| {
            Ok(Some(manifest.as_bytes().to_vec()))
        })
        .unwrap()
        .expect("应选出 arm64 DMG");
        assert_eq!(picked.version, "159.0.8154.108-cca.2");
        assert_eq!(picked.chromium_version, "159.0.8154.108");
        assert_eq!(picked.sha256, sha);
        assert_eq!(picked.size, Some(12345));

        // 缺少 SHA-256 的发布包一律拒绝
        let rejected = pick_release_from_list("rivia7/cca-chromium", rels.as_bytes(), "arm64", false, |_| Ok(None)).unwrap();
        assert!(rejected.is_none());
    }
}
