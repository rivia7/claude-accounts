//! 脱敏摘要与工作区/仓库规范化：
//! - 落盘与跨设备同步时，具体出口 IP、网段（IPv4 `/24`、IPv6 `/48`）、Git 仓库标识与邮箱均存 16 位小写 hex 的 HMAC-SHA256 摘要；
//! - 本机轨迹用 `~/.cca/risk/salt`（32 位 hex，0600；`CCA_RO=1` 且文件不存在时退回内存派生，绝不写盘）；
//! - Team 跨设备同步用那个 Team 的 `salt`，确保同一 Team 内多台设备对同一公网出口 IP、同一网段、同一远程 Git 仓库算出相同的摘要；
//! - 零子进程解析 Git 仓库：直接沿父目录查找 `.git`（支持 `cca swarm` 的 git worktree 文件指针与 `commondir`），读取 `.git/config`
//!   中的 `remote "origin"`（或首个 remote）URL 并规范化为 `host/owner/repo`；非 Git 目录退回 `realpath`。

use crate::cmd::leak::ip_prefix;
use crate::core::base::{CCA_HOME, HOME, MASTER_JSON, RO};
use crate::core::tool::tools;
use crate::py::fs::{self, load_quiet, read_text};
use crate::py::hash::{from_hex, hmac_sha256, sha256, to_hex};
use crate::py::path;
use crate::py::rand::token_hex;
use crate::py::shutil::write_text;
use crate::py::text;
use std::collections::{HashMap, HashSet};
use std::os::unix::fs::DirBuilderExt;

pub const SALT_FILE: &str = "salt";

pub fn risk_dir() -> String {
    path::join(&CCA_HOME, "risk")
}

pub fn ensure_risk_dir() -> std::io::Result<()> {
    let dir = risk_dir();
    if !path::isdir(&dir) {
        match std::fs::DirBuilder::new().mode(0o700).create(&dir) {
            Err(e) if e.kind() != std::io::ErrorKind::AlreadyExists => return Err(e),
            _ => {}
        }
    }
    Ok(())
}

/// 取得本机风控盐（16 字节的 32 位 hex）。只读模式或单元测试未建目录时不写盘，用固定进程/目录派生盐兜底
pub fn local_salt() -> String {
    let p = path::join(&risk_dir(), SALT_FILE);
    if let Ok(raw) = read_text(&p) {
        let s = text::strip(&raw).to_lowercase();
        if s.len() >= 32 && s.len().is_multiple_of(2) && s.bytes().all(|b| b.is_ascii_hexdigit()) {
            return s;
        }
    }
    if *RO || cfg!(test) || !path::isdir(&CCA_HOME) {
        return to_hex(&sha256(format!("cca-risk-ephemeral\0{}", *CCA_HOME).as_bytes()))[..32].to_string();
    }
    let fresh = token_hex(16);
    if ensure_risk_dir().is_ok() {
        let tmp = format!("{}.cca-{}.tmp", p, std::process::id());
        if write_text(&tmp, &format!("{fresh}\n")).is_ok() {
            let _ = fs::chmod(&tmp, 0o600);
            let _ = std::fs::rename(&tmp, &p);
        }
    }
    fresh
}

/// `HMAC-SHA256(salt_hex, domain \0 value)` 的前 16 个十六进制字符（64-bit 碰撞空间，足够百级账号与千级轨迹精确比对）
pub fn hmac16(salt_hex: &str, domain: &str, value: &str) -> Option<String> {
    let v = value.trim();
    if v.is_empty() {
        return None;
    }
    let compact: String = salt_hex.chars().filter(|c| !c.is_ascii_whitespace()).collect();
    let key = from_hex(&compact)?;
    let msg = format!("cca-risk-d1\0{domain}\0{v}");
    Some(to_hex(&hmac_sha256(&key, msg.as_bytes()))[..16].to_string())
}

/// 公网出口 IP 的 `(精确摘要, 网段摘要)`
pub fn ip_digests(salt_hex: &str, ip: &str) -> Option<(String, String)> {
    let clean = ip.trim().to_lowercase();
    if clean.is_empty() {
        return None;
    }
    let prefix = ip_prefix(&clean).to_lowercase();
    Some((hmac16(salt_hex, "ip", &clean)?, hmac16(salt_hex, "net", &prefix)?))
}

/// 账号身份摘要（跨设备墓碑与邻居传染用：不落明文邮箱）
pub fn account_digest(salt_hex: &str, tool: &str, email_or_id: &str) -> Option<String> {
    let norm = format!("{}:{}", tool.trim().to_lowercase(), email_or_id.trim().to_lowercase());
    hmac16(salt_hex, "acct", &norm)
}

/// 规范化 Git 远程 URL（去掉协议、凭证、端口与末尾 `.git`，统一成小写 `host/path`）：
/// 例如 `git@github.com:Owner/Repo.git` 和 `https://token@github.com/Owner/Repo` 都变成 `github.com/owner/repo`
pub fn normalize_git_url(raw: &str) -> Option<String> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let rest = if let Some(after_scheme) = s.split_once("://").map(|(_, r)| r) {
        let after_auth = after_scheme.rsplit_once('@').map_or(after_scheme, |(_, r)| r);
        let (host_port, path_part) = after_auth.split_once('/')?;
        let host = host_port.split(':').next().unwrap_or(host_port);
        format!("{host}/{path_part}")
    } else if let Some((left, right)) = s.split_once(':') {
        if left.contains('/') || left.contains('\\') || right.is_empty() {
            return None;
        }
        let host = left.rsplit_once('@').map_or(left, |(_, h)| h);
        format!("{host}/{}", right.trim_start_matches('/'))
    } else {
        return None;
    };
    let mut clean = rest.trim_end_matches('/').to_lowercase();
    if let Some(stripped) = clean.strip_suffix(".git") {
        clean = stripped.trim_end_matches('/').to_string();
    }
    (!clean.is_empty() && clean.contains('/')).then_some(clean)
}

/// 从 `.git/config` 文本里提取优先 `origin`（否则第一个 remote）的 `url`
fn parse_git_config_remote(cfg_text: &str) -> Option<String> {
    let mut section = String::new();
    let mut origin_url: Option<String> = None;
    let mut first_url: Option<String> = None;
    for raw_line in cfg_text.lines() {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(sec) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            section = sec.trim().to_string();
            continue;
        }
        if section.starts_with("remote ") {
            if let Some((k, v)) = line.split_once('=') {
                if k.trim().eq_ignore_ascii_case("url") {
                    let val = v.trim().trim_matches('"').trim().to_string();
                    if !val.is_empty() {
                        if section.contains("\"origin\"") {
                            origin_url = Some(val);
                            break;
                        } else if first_url.is_none() {
                            first_url = Some(val);
                        }
                    }
                }
            }
        }
    }
    origin_url.or(first_url)
}

/// 解析目录对应的 `(规范仓库标识, 人类可读的本地目录简称)`，绝不起 `git` 子进程：
/// - 在 Git 仓库或 worktree（如 `cca swarm` 的 `.cca-swarm/<id>-<worker>`）里：顺着 `.git` 和 `commondir` 找到主仓库根与 remote URL；
/// - 普通目录：用 `realpath` 当规范标识。
pub fn resolve_workspace(dir: &str) -> Option<(String, String)> {
    resolve_with(dir, &|_| true)
}

/// 同 [`resolve_workspace`]；要读的文件有一个 `may_open` 说不能打开的，就认不出是哪个仓库（`None`）
fn resolve_with(dir: &str, may_open: &dyn Fn(&str) -> bool) -> Option<(String, String)> {
    if dir.trim().is_empty() {
        return None;
    }
    // 外层的 None 是不能打开，里层的是没读到
    let read = |p: &str| may_open(p).then(|| read_text(p).ok());
    let real = path::realpath(dir);
    let mut cur = real.clone();
    loop {
        let dot_git = path::join(&cur, ".git");
        if path::isdir(&dot_git) {
            let label = path::basename(&cur);
            let cfg_path = path::join(&dot_git, "config");
            let id = read(&cfg_path)?
                .and_then(|t| parse_git_config_remote(&t))
                .and_then(|u| normalize_git_url(&u))
                .unwrap_or_else(|| format!("dir:{cur}"));
            return Some((id, if label.is_empty() { cur } else { label.to_string() }));
        }
        if path::isfile(&dot_git) {
            if let Some(raw) = read(&dot_git)? {
                if let Some(gd) = raw.lines().find_map(|l| l.trim().strip_prefix("gitdir:")) {
                    let gitdir = {
                        let g = gd.trim();
                        if g.starts_with('/') {
                            g.to_string()
                        } else {
                            path::realpath(&path::join(&cur, g))
                        }
                    };
                    let common = read(&path::join(&gitdir, "commondir"))?
                        .map(|c| {
                            let c = c.trim();
                            if c.starts_with('/') {
                                c.to_string()
                            } else {
                                path::realpath(&path::join(&gitdir, c))
                            }
                        })
                        .unwrap_or_else(|| gitdir.clone());
                    let repo_root = if path::basename(&common) == ".git" { path::dirname(&common) } else { cur.clone() };
                    let label = path::basename(&repo_root);
                    let cfg_path = path::join(&common, "config");
                    let id = read(&cfg_path)?
                        .and_then(|t| parse_git_config_remote(&t))
                        .and_then(|u| normalize_git_url(&u))
                        .unwrap_or_else(|| format!("dir:{repo_root}"));
                    return Some((id, if label.is_empty() { repo_root } else { label.to_string() }));
                }
            }
        }
        let parent = path::dirname(&cur);
        if parent.is_empty() || parent == cur {
            break;
        }
        cur = parent;
    }
    let label = path::basename(&real);
    Some((format!("dir:{real}"), if label.is_empty() { real } else { label.to_string() }))
}

pub fn workspace_digest(salt_hex: &str, dir: &str) -> Option<(String, String)> {
    let (canon, label) = resolve_workspace(dir)?;
    Some((hmac16(salt_hex, "repo", &canon)?, label))
}

/// macOS 上一打开里面的文件就会先弹「想访问…」的地方：`home` 里的桌面、文稿、下载、`Library`（iCloud 云盘和别的云盘、别的 App 的
/// 数据在里面），还有外接的、网络上的盘。`p` 是绝对路径
fn asks_first(p: &str, home: &str) -> bool {
    let (p, home) = (p.to_lowercase(), home.to_lowercase());
    let within = |dir: &str| p.strip_prefix(dir).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    cfg!(target_os = "macos")
        && (within("/volumes") || ["desktop", "documents", "downloads", "library"].iter().any(|d| within(&path::join(&home, d))))
}

/// 本机用过的项目目录：`cwd`、主目录、`~/.claude.json` 和各账号 `.claude.json` 的 `projects`（可能有重的）
fn known_dirs() -> Vec<String> {
    let mut dirs = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.to_string_lossy().into_owned());
    }
    dirs.push(HOME.to_string());
    let mut add = |file: &str| {
        if let Some(projects) = load_quiet(file).and_then(|v| v.as_dict()).and_then(|d| d.dict("projects")) {
            dirs.extend(projects.keys().iter().map(|k| k.to_string()));
        }
    };
    add(&MASTER_JSON);
    for tool in tools() {
        for k in tool.tab().unwrap_or_default().keys() {
            add(&path::join(&crate::core::model::cdir(&k), ".claude.json"));
        }
    }
    dirs
}

/// 选过「这个项目以后不再问」的那几个仓库（`want`：它们的摘要）叫什么，`摘要 -> 目录简称`。磁盘上不存任何路径明文，名字在内存里从用过的项目
/// 目录里找，找齐了就停；一个都没有时哪个目录都不看。App 和手机的状态（`gui-state`）走这里，所以绕开 [`asks_first`] 的地方
/// （那里的仓库没有名字，界面显示编号）：对话框没人点，状态就一直等着（4.1.19 把每个项目的 `.git/config` 都读了一遍，就这样卡住）
pub fn repo_labels(salt_hex: &str, want: &HashSet<String>) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if want.is_empty() {
        return map;
    }
    let home = path::realpath(&HOME);
    let may_open = |p: &str| !asks_first(p, &home) && !asks_first(&path::realpath(p), &home);
    let mut seen = HashSet::new();
    for dir in known_dirs() {
        if map.len() == want.len() {
            break;
        }
        if !seen.insert(dir.clone()) || !may_open(&dir) || !path::isdir(&dir) {
            continue;
        }
        if let Some((canon, label)) = resolve_with(&dir, &may_open) {
            if let Some(h) = hmac16(salt_hex, "repo", &canon).filter(|h| want.contains(h)) {
                map.entry(h).or_insert(label);
            }
        }
    }
    map
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn git_url_normalization_matches_ssh_and_https() {
        assert_eq!(
            normalize_git_url("git@github.com:Rivia7/Claude-Accounts.git"),
            Some("github.com/rivia7/claude-accounts".into())
        );
        assert_eq!(
            normalize_git_url("https://tok:sec@github.com/Rivia7/Claude-Accounts/"),
            Some("github.com/rivia7/claude-accounts".into())
        );
        assert_eq!(
            normalize_git_url("ssh://git@gitlab.example.com:2222/team/sub/proj.git"),
            Some("gitlab.example.com/team/sub/proj".into())
        );
    }

    #[test]
    fn digests_are_deterministic_and_fixed_width() {
        let salt = "0123456789abcdef0123456789abcdef";
        let (ip1, net1) = ip_digests(salt, "198.51.100.12").unwrap();
        let (ip2, net2) = ip_digests(salt, "198.51.100.99").unwrap();
        assert_eq!(ip1.len(), 16);
        assert_ne!(ip1, ip2);
        assert_eq!(net1, net2, "同一 /24 网段摘要相同");
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn places_that_ask_first() {
        let home = "/Users/a";
        for p in [
            "/Users/a/Desktop",
            "/Users/a/Desktop/x/.git/config",
            "/Users/a/desktop/x",
            "/Users/a/Documents/x",
            "/Users/a/Downloads/x",
            "/Users/a/Library/Mobile Documents/com~apple~CloudDocs/x",
            "/Users/a/Library/CloudStorage/x",
            "/Volumes/usb/x",
        ] {
            assert!(asks_first(p, home), "{p}");
        }
        for p in ["/Users/a", "/Users/a/Projects/x", "/Users/a/Desktop2/x", "/Users/a/code/Desktop/x", "/opt/x", "/Volumes2/x"] {
            assert!(!asks_first(p, home), "{p}");
        }
    }
}
