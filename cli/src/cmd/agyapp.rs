//! Antigravity App 按账号打开（`cca agy app`；docs/dev/desktop.md「Antigravity App」）：辅助程序的两条子命令。
//!
//! Antigravity App（Google 的 agent 桌面版，Electron，bundle id com.google.antigravity）的登录、会话、设置都在 `$HOME/.gemini`
//! 下：Electron 那一侧照 `os.homedir()`，它起的后台服务（language_server）照 `HOME`，没有只换掉 `.gemini` 的参数、环境变量
//! （2.39.0 实测）。cca 给每个账号一个自己的 HOME（账号目录的 `app-home`）：
//! - `agy-app-home`（打开以前，在 `Lock` 里）：`.gemini` 指向账号的数据目录（`cdir`，和 `cca agy @账号` 同一份），主目录里
//!   别的都链过去（`build`）；shell 的三个配置文件套一层（`wrapper`：设回账号的出口，去掉 `cca agy` 也不带进去的继承变量）；
//!   账号现在的登录文件拷成 App 认的那一份（`APP_TOKEN`）
//! - `agy-app-watch`（App 起来以后在后台，App 退出就退出）：App 照 `$SHELL -ilc` 读一遍环境、盖在自己的上面交给后台服务，
//!   shell 的配置文件里设的代理会顶掉 cca 给的。后台服务的环境不是账号的出口、HOME，或者带着会顶替登录的变量（`swaps`）就关掉
//!   整个 App（`ls_problem`）；App 里
//!   代理另起的浏览器没走账号的出口就关掉那个浏览器（`browser_problem`；App 自带的浏览器在 App 里，照 `--proxy-server` 走账号的出口）

use super::presence::BG_ENV_DROP;
use super::{arity, Cmd};
use crate::core::base::{Lock, CCA_HOME, HOME};
use crate::core::model::{adir, cdir};
use crate::core::tool::{agy, agy_token, AGY_UNIFIED, AGY_UNIFIED_FLAG};
use crate::py::fs::{self, listdir_sorted, load_quiet, put, save_json};
use crate::py::obj::V;
use crate::py::path;
use crate::py::proc::{environ, Cmd as Proc, In, Out};
use crate::py::shutil as pylib;
use crate::py::time::{sleep, strftime_local, time};
use crate::py::{die, exit, R};
use crate::{dict, out, re};
use std::collections::HashMap;
use std::io::{Read, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

/// 这个模块的子命令
pub const CMDS: &[Cmd] = &[Cmd::all("agy-app-home", cmd_agy_app_home), Cmd::all("agy-app-watch", cmd_agy_app_watch)];

/// 账号目录里给 App 的 HOME
pub const APP_HOME: &str = "app-home";
/// App 的后台服务认的登录文件：设了 AGY_CLI_FORCE_FILE_TOKEN_STORAGE 时读 `$HOME/.gemini/` 下的这一份（2.39.0 实测）；旁边也有 unified 的
/// 那一份和它的记号，规矩和 agy 的一样（`agy_token`，2.40.0 实测）。cca 从账号现在的登录拷过来（`copy_token`），600；在 CCA_DIR_PRIVATE
/// 里，`cca restore` 的备份不带
pub const APP_TOKEN: &str = "jetski-standalone-oauth-token";
/// App 里的后台服务
const LS_REL: &str = "Contents/Resources/bin/language_server";
/// 后台服务的程序名（`pbi_comm`）
const LS_NAME: &str = "language_server";
/// 后台服务的程序文件里得有的：认存成文件的开关、认这个登录文件。没有就当这一版不认 cca 给的登录（打开的话各账号共用钥匙串里的那一份）
const LS_NEEDS: [&str; 2] = ["AGY_CLI_FORCE_FILE_TOKEN_STORAGE", APP_TOKEN];
/// 再有这一段（AGY_UNIFIED_FLAG）才认 unified 的登录：不认的版本看不到那一份，会让人在 App 里登录
const LS_UNIFIED: &str = AGY_UNIFIED_FLAG;
/// 查过的后台服务（路径、大小、修改时间和结果）记在 agy 的目录（~/.cca/agy）下的这一份：换了版本再查（两百来 MB，要零点几秒）。
/// 结果是 ok（LS_NEEDS）和 unified（LS_UNIFIED）；以前的 cca 记下的没有 unified，再查一遍
const APP_PROBE: &str = "app-probe.json";
/// cca 套的 shell 配置文件：zsh 的 -c 只读 .zshenv、登录 shell 最后读 .zlogin；bash 的登录 shell 只读 .bash_profile（没有时
/// .bash_login、.profile）
const WRAPPED: [&str; 3] = [".zshenv", ".zlogin", ".bash_profile"];
/// 工具在 App 的 HOME 里用改名的办法写了主目录下的文件（换掉了 cca 的链接）时，那一份挪到这里（不删），再链回去
const REPLACED: &str = ".cca-replaced";
/// App 第一次打开（它的资料目录里还没记过）时看到 `.gemini/antigravity` 在、这一个不在，就当你以前用过 Antigravity IDE：弹
/// 「安装 Antigravity IDE」的向导（把 antigravity 拷成这一个和 antigravity-backup），后台服务等它点完才起（2.39.0 的
/// shouldShowIdeInstallWizard）。账号数据目录里的 antigravity 是 cca 建的（共享的会话和记忆），不是用过 IDE：先放一个空的这个
const IDE_MARK: &str = "antigravity-ide";
/// App 读环境的那一句里的记号（`$SHELL -ilc 'echo -n _AGY_SHELL_ENV_DELIMITER_; /usr/bin/env; …'`，2.39.0 的 loginShellEnv.js）
const ENV_MARK: &str = "_AGY_SHELL_ENV_DELIMITER_";
/// 后台盯着时多久看一遍 App 下面的进程
const TICK: f64 = 0.1;
/// 隔几遍把所有进程里的后台服务也看一遍（App 下面以外的：万一哪一版让它脱离 App 自己跑）
const WIDE_EVERY: u32 = 20;
/// 关掉 App 时等它自己退出多久，过了连同它下面的都杀掉
const SHUT_WAIT: f64 = 5.0;
/// 同一个账号换了一个 App 时等上一个看守进程让出来多久（它每 TICK 秒看一遍 App 还在不在）
const LOCK_WAIT: f64 = 5.0;
/// 关掉浏览器的通知最多多久弹一次（日志里每次都记）
const NOTE_GAP: f64 = 60.0;
/// 代理的四个变量（Go 的程序先看大写的）
const PROXY_VARS: [&str; 4] = ["HTTPS_PROXY", "https_proxy", "HTTP_PROXY", "http_proxy"];

// --- 账号用的 HOME -------------------------------------------------------------------------------------------------

/// 照着什么建 App 的 HOME
pub struct Farm<'a> {
    /// 真的主目录
    pub real: &'a str,
    /// 账号目录里的 app-home
    pub home: &'a str,
    /// 账号的数据目录（.gemini 指向它）
    pub gemini: &'a str,
    /// cca 的目录（真实路径）
    pub root: &'a str,
    pub proxy: &'a str,
    pub no_proxy: &'a str,
    /// 继承来的变量里不带给 App 的（bash 的 AGY_INHERITED_RE，和 `cca agy` 一样）和其中留下的（INHERITED_KEEP）
    pub drop: &'a str,
    pub keep: &'a str,
}

/// 主目录里不链进 App 的 HOME 的：.gemini 换成账号的；.cca 和装着 cca 的目录的不链（cca 的目录里就有这个 HOME，链上就绕成圈；
/// App 的环境里另给 CCA_HOME）；废纸篓；cca 套的那三个和挪开的
fn skipped(name: &str, real: &str, root: &str) -> bool {
    if matches!(name, ".gemini" | ".cca" | ".Trash" | REPLACED) || WRAPPED.contains(&name) {
        return true;
    }
    let r = path::realpath(&path::join(real, name));
    r == root || root.starts_with(&format!("{}/", r.trim_end_matches('/')))
}

/// shell 里的单引号字符串
fn sq(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// 套在用户自己的配置文件外面的那一层：照常读用户自己的，再把出口（四个代理、两个例外）、存成文件的登录开关设回这个账号的，
/// 去掉 ALL_PROXY。HOME：App 读环境的那一次（命令里有 ENV_MARK）留在这里，后台服务照它找 .gemini；别的 shell（App 里的终端、
/// 代理跑的命令）换回真的主目录，免得在这里改主目录下的文件。.zlogin 只有 HOME 还在这里的读得到（换回去的读真的那一份）
fn wrapper(name: &str, f: &Farm) -> String {
    let src = |n: &str| sq(&path::join(f.real, n));
    let user = match name {
        ".bash_profile" => format!(
            "if [ -f {a} ]; then . {a}; elif [ -f {b} ]; then . {b}; elif [ -f {c} ]; then . {c}; fi",
            a = src(".bash_profile"),
            b = src(".bash_login"),
            c = src(".profile")
        ),
        _ => format!("[ ! -f {p} ] || . {p}", p = src(name)),
    };
    let home = if name == ".zlogin" {
        format!("export HOME={}", sq(f.home))
    } else {
        let var = if name == ".bash_profile" { "BASH_EXECUTION_STRING" } else { "ZSH_EXECUTION_STRING" };
        format!("case \"${{{var}:-}}\" in *{ENV_MARK}*) export HOME={} ;; *) export HOME={} ;; esac", sq(f.home), sq(f.real))
    };
    let (p, n) = (sq(f.proxy), sq(f.no_proxy));
    format!(
        "# cca 写的（Antigravity App 用的 HOME，每次打开时重写）：照常读你自己的 {name}，再设回这个账号的出口\n{user}\n{drop}\
         export HTTPS_PROXY={p} https_proxy={p} HTTP_PROXY={p} http_proxy={p} NO_PROXY={n} no_proxy={n} AGY_CLI_FORCE_FILE_TOKEN_STORAGE=1\n\
         unset ALL_PROXY all_proxy\n{home}\n",
        drop = unset_inherited(f)
    )
}

/// 去掉继承来的、`cca agy` 也不带进去的变量（f.drop 里、f.keep 以外的：会顶替登录、换项目、改地址）。App 读环境时给 shell 的
/// 记号（ANTIGRAVITY_RESOLVING_ENVIRONMENT）留着：用户自己的配置文件可能照它少做点事
fn unset_inherited(f: &Farm) -> String {
    if f.drop.is_empty() {
        return String::new();
    }
    let keep =
        [f.keep, "^ANTIGRAVITY_RESOLVING_ENVIRONMENT$"].iter().filter(|s| !s.is_empty()).copied().collect::<Vec<_>>().join("|");
    format!(
        "for _cca_v in $(/usr/bin/env | /usr/bin/sed -n {} | /usr/bin/grep -E {} | /usr/bin/grep -vE {}); do unset \"$_cca_v\"; done; unset _cca_v\n",
        sq(r"s/^\([A-Za-z_][A-Za-z0-9_]*\)=.*/\1/p"),
        sq(f.drop),
        sq(&keep)
    )
}

/// p 是指向 to 的链接（不是就换成）
fn link_to(p: &str, to: &str) -> R<()> {
    if path::islink(p) {
        if pylib::readlink(p)? == to {
            return Ok(());
        }
        std::fs::remove_file(p)?;
    }
    pylib::symlink(to, p)?;
    Ok(())
}

/// 把 App 的 HOME 里的这一项挪进 REPLACED（名字后面加上时刻），不删
fn aside(home: &str, name: &str) -> R<()> {
    let dir = path::join(home, REPLACED);
    fs::makedirs_mode(&dir, 0o700)?;
    let stamp = strftime_local("%Y%m%d-%H%M%S", time());
    let mut to = path::join(&dir, &format!("{name}.{stamp}"));
    let mut i = 1;
    while path::lexists(&to) {
        i += 1;
        to = path::join(&dir, &format!("{name}.{stamp}-{i}"));
    }
    std::fs::rename(path::join(home, name), &to)?;
    Ok(())
}

/// 建好（或者照现在的主目录改好）App 的 HOME：.gemini 指向账号的数据目录；主目录里别的每一项都链过去（换掉了链接的先挪开）；
/// 链到主目录里已经没有了的、现在不链的去掉（App 和工具自己在这里建的留着）；最后写 shell 的那三个。账号的数据目录里放好空的
/// antigravity-ide（IDE_MARK；已经有的不动）
pub fn build(f: &Farm) -> R<()> {
    let home = f.home;
    if path::islink(home) || (path::lexists(home) && !path::isdir(home)) {
        return die(format!("Antigravity App 用的 HOME 不是 cca 建的目录：{home}"));
    }
    fs::makedirs_mode(home, 0o700)?;
    fs::chmod(home, 0o700)?;
    let g = path::join(home, ".gemini");
    if path::lexists(&g) && !path::islink(&g) {
        return die(format!("{g} 不是 cca 建的链接"));
    }
    link_to(&g, f.gemini)?;
    let ide = path::join(f.gemini, IDE_MARK);
    if !path::lexists(&ide) {
        fs::makedirs_mode(&ide, 0o700)?;
    }
    let names = listdir_sorted(f.real)?;
    for name in &names {
        if skipped(name, f.real, f.root) {
            continue;
        }
        let dst = path::join(home, name);
        if path::lexists(&dst) && !path::islink(&dst) {
            aside(home, name)?;
        }
        link_to(&dst, &path::join(f.real, name))?;
    }
    for name in listdir_sorted(home)? {
        let p = path::join(home, &name);
        if name == ".gemini" || !path::islink(&p) {
            continue;
        }
        let gone = !names.contains(&name) || skipped(&name, f.real, f.root);
        if gone && pylib::readlink(&p)? == path::join(f.real, &name) {
            std::fs::remove_file(&p)?;
        }
    }
    for name in WRAPPED {
        let p = path::join(home, name);
        if path::islink(&p) {
            std::fs::remove_file(&p)?;
        } else if path::lexists(&p) && !path::isfile(&p) {
            aside(home, name)?;
        }
        put(&p, wrapper(name, f).as_bytes(), 0o600)?;
    }
    Ok(())
}

/// 把账号现在的登录拷给 App：原来的那一种拷成 APP_TOKEN；unified 的照 App 自己的摆法，拷成旁边 unified 的那一份、放上记号。另一种的去掉：
/// App 在里面登录、刷新 unified 的登录时自己也会写 unified 的那一份和记号，留着记号的话它不看 APP_TOKEN，用的就不是账号现在的登录。
/// 没登录（没有那一份）时 App 的都去掉，返回 false
pub fn copy_token(gemini: &str) -> R<bool> {
    let (src, unified) = agy_token(gemini);
    let data = match std::fs::read(&src) {
        Ok(d) => d,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(e) => return Err(e.into()),
    };
    let app = path::join(gemini, APP_TOKEN);
    let (app_unified, flag) = (format!("{app}{AGY_UNIFIED}"), format!("{app}{AGY_UNIFIED_FLAG}"));
    let stale: &[&String] = if data.is_empty() {
        &[&flag, &app_unified, &app]
    } else if unified {
        put_private(&app_unified, &data)?;
        put_private(&flag, b"")?;
        &[&app]
    } else {
        put_private(&app, &data)?;
        &[&flag, &app_unified]
    };
    for p in stale {
        if path::lexists(p) {
            std::fs::remove_file(p)?;
        }
    }
    Ok(!data.is_empty())
}

/// 写成只有自己能读写的文件（600，临时文件 + 改名；是链接的换成文件），内容、权限一样时不动
fn put_private(dst: &str, data: &[u8]) -> R<()> {
    if !path::islink(dst) && std::fs::read(dst).is_ok_and(|old| old == data) && fs::mode_of(dst).is_ok_and(|m| m & 0o777 == 0o600) {
        return Ok(());
    }
    let tmp = format!("{dst}.cca-{}.tmp", std::process::id());
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    if let Err(e) = f.write_all(data) {
        drop(f);
        let _ = std::fs::remove_file(&tmp);
        return Err(e.into());
    }
    drop(f);
    std::fs::rename(&tmp, dst)?;
    Ok(())
}

/// 文件里这几段字各有没有（一块一块地读，下一块前面留着上一块末尾最长那一段的长度；都找到了就不往下读）
fn has_each(p: &str, needles: &[&str]) -> std::io::Result<Vec<bool>> {
    let pat = needles.iter().map(|n| regex::escape(n)).collect::<Vec<_>>().join("|");
    let re = regex::bytes::Regex::new(&pat).expect("转义过的字面的字");
    let keep = needles.iter().map(|n| n.len()).max().unwrap_or(0);
    let mut found = vec![false; needles.len()];
    let mut file = std::fs::File::open(p)?;
    let mut buf = vec![0u8; 4 << 20];
    let mut have = 0;
    loop {
        let n = file.read(&mut buf[have..])?;
        if n == 0 {
            break;
        }
        have += n;
        for m in re.find_iter(&buf[..have]) {
            if let Some(i) = needles.iter().position(|x| x.as_bytes() == m.as_bytes()) {
                found[i] = true;
            }
        }
        if found.iter().all(|x| *x) {
            break;
        }
        let k = keep.min(have);
        buf.copy_within(have - k..have, 0);
        have = k;
    }
    Ok(found)
}

/// 这一版 App 的后台服务认哪几种登录
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Knows {
    /// 认 cca 给的登录文件（程序文件里 LS_NEEDS 都在）
    ok: bool,
    /// 认 unified 的登录（另有 LS_UNIFIED）
    unified: bool,
}

/// 查这一版 App 的后台服务（程序文件里有哪几段字）。按路径、大小、修改时间把结果记进 cache，换了版本再查
fn ls_knows(app: &str, cache: &str) -> R<Knows> {
    let ls = path::join(app, LS_REL);
    let Ok(st) = std::fs::metadata(&ls) else { return Ok(Knows::default()) };
    let stamp = format!("{ls}|{}|{}.{:09}", st.len(), st.mtime(), st.mtime_nsec());
    if let Some(d) = load_quiet(cache).and_then(|v| v.as_dict()) {
        if d.get("stamp").is_some_and(|s| s.as_str() == Some(stamp.as_str())) {
            let saved = |k: &str| d.get(k).and_then(|v| v.as_bool());
            if let (Some(ok), Some(unified)) = (saved("ok"), saved("unified")) {
                return Ok(Knows { ok, unified });
            }
        }
    }
    let has = has_each(&ls, &[LS_NEEDS[0], LS_NEEDS[1], LS_UNIFIED])?;
    let got = Knows { ok: has[0] && has[1], unified: has[2] };
    if let Some(dir) = std::path::Path::new(cache).parent() {
        std::fs::create_dir_all(dir)?;
    }
    save_json(cache, &V::Dict(dict! { "stamp" => stamp, "ok" => got.ok, "unified" => got.unified }), Some(0o600), false)?;
    Ok(got)
}

/// 真的主目录：HOME 是 cca 给 App 的那一个（在 App 的后台服务起的命令里运行 cca）时照用户数据库里的
fn real_home(root: &str) -> String {
    let h = path::realpath(&HOME);
    if h == root || h.starts_with(&format!("{root}/")) {
        return path::home_from_passwd().unwrap_or_else(|| HOME.to_string());
    }
    HOME.to_string()
}

/// bash 传进来的 AGY_INHERITED_RE、INHERITED_KEEP（不带给 App 的继承变量、其中留下的）
fn env_lists(drop: &str, keep: &str) -> R<(regex::Regex, regex::Regex)> {
    match (regex::Regex::new(drop), regex::Regex::new(keep)) {
        (Ok(d), Ok(k)) if !drop.is_empty() && !keep.is_empty() => Ok((d, k)),
        _ => die("不带给 App 的环境变量的名单不对"),
    }
}

/// `agy-app-home 键 App 代理 NO_PROXY 去掉的 留下的`：打开 Antigravity App 以前准备好这个账号用的 HOME，stdout 一行它的路径。
/// 去掉的、留下的：bash 的 AGY_INHERITED_RE、INHERITED_KEEP（shell 的配置文件那一层照它们去掉继承来的变量）。
/// 退出码 3：这一版 App 的后台服务不认 cca 给的登录文件；4：账号还没登录（没有登录文件）；5：账号现在的登录是 unified 的，这一版
/// App 还不认
pub fn cmd_agy_app_home(args: &[String]) -> R<()> {
    arity("cmd_agy_app_home", args, 6, 6)?;
    let (key, app, proxy, no_proxy) = (args[0].as_str(), args[1].as_str(), args[2].as_str(), args[3].as_str());
    let (drop, keep) = (args[4].as_str(), args[5].as_str());
    if proxy.is_empty() {
        return die("没有这个账号的出口");
    }
    env_lists(drop, keep)?;
    let knows = ls_knows(app, &path::join(&agy().sroot, APP_PROBE))?;
    if !knows.ok {
        return exit(3);
    }
    let root = path::realpath(&CCA_HOME);
    let (home, gemini) = (path::join(&adir(key), APP_HOME), cdir(key));
    let _lock = Lock::acquire()?;
    if agy_token(&gemini).1 && !knows.unified {
        return exit(5);
    }
    if !copy_token(&gemini)? {
        return exit(4);
    }
    build(&Farm { real: &real_home(&root), home: &home, gemini: &gemini, root: &root, proxy, no_proxy, drop, keep })?;
    out!("{home}");
    Ok(())
}

// --- 后台盯着 ------------------------------------------------------------------------------------------------------

/// 盯着的这一个 App
pub struct Watch {
    pub app: i32,
    /// App 的 HOME：后台服务的 HOME 要是它
    pub home: String,
    pub proxy: String,
    pub no_proxy: String,
    /// cca 给 App 的 --proxy-bypass-list
    pub bypass: String,
    /// 继承来的变量里不带给 App 的（AGY_INHERITED_RE）和其中留下的（INHERITED_KEEP）：查 `swaps` 用。None：不查
    pub drop: Option<regex::Regex>,
    pub keep: Option<regex::Regex>,
}

/// 一个进程这一次是谁：启动的时刻（秒、微秒）和程序名（`pbi_comm`，exec 换了程序就变）
#[derive(Clone, PartialEq, Debug)]
pub struct Stamp {
    start: (u64, u64),
    comm: String,
}

/// 一个进程的程序路径、参数、环境（KERN_PROCARGS2；签名带 restrict 的程序（Chrome）读不到环境，是空的）
#[derive(Debug, Default)]
pub struct Args {
    pub exec: String,
    pub argv: Vec<String>,
    pub env: Vec<(String, String)>,
}

/// KERN_PROCARGS2 的内容：开头 4 个字节是参数个数，接着程序路径（0 结尾，后面补 0 对齐），参数、环境一个个 0 结尾，环境到空的为止
#[cfg(any(target_os = "macos", test))]
fn parse_procargs(buf: &[u8]) -> Option<Args> {
    let argc = i32::from_ne_bytes(buf.get(..4)?.try_into().ok()?);
    if argc < 0 {
        return None;
    }
    let mut parts = buf[4..].split(|b| *b == 0);
    let exec = String::from_utf8_lossy(parts.next()?).into_owned();
    let mut rest = parts.skip_while(|p| p.is_empty());
    let mut argv = Vec::new();
    for _ in 0..argc {
        argv.push(String::from_utf8_lossy(rest.next()?).into_owned());
    }
    let mut env = Vec::new();
    for p in rest {
        if p.is_empty() {
            break;
        }
        let s = String::from_utf8_lossy(p);
        if let Some((k, v)) = s.split_once('=') {
            env.push((k.to_string(), v.to_string()));
        }
    }
    Some(Args { exec, argv, env })
}

#[cfg(target_os = "macos")]
mod procs {
    use super::{parse_procargs, Args, Stamp};

    pub fn stamp(pid: i32) -> Option<Stamp> {
        if pid <= 0 {
            return None;
        }
        // SAFETY: info 是够大的一块；proc_pidinfo 只往里写 size 个字节
        let mut info: libc::proc_bsdinfo = unsafe { std::mem::zeroed() };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
        let got =
            unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&mut info as *mut libc::proc_bsdinfo).cast(), size) };
        if got != size {
            return None;
        }
        let comm: Vec<u8> = info.pbi_comm.iter().take_while(|c| **c != 0).map(|c| *c as u8).collect();
        Some(Stamp { start: (info.pbi_start_tvsec, info.pbi_start_tvusec), comm: String::from_utf8_lossy(&comm).into_owned() })
    }

    /// proc_listchildpids / proc_listallpids：返回的是几个进程号
    fn list(f: impl Fn(*mut libc::c_void, i32) -> i32) -> Vec<i32> {
        let mut cap = 512usize;
        loop {
            let mut buf = vec![0 as libc::pid_t; cap];
            let n = f(buf.as_mut_ptr().cast(), (cap * std::mem::size_of::<libc::pid_t>()) as i32);
            if n <= 0 {
                return Vec::new();
            }
            let n = n as usize;
            if n < cap || cap >= 1 << 20 {
                buf.truncate(n.min(cap));
                buf.retain(|p| *p > 0);
                return buf;
            }
            cap *= 8;
        }
    }

    pub fn children(pid: i32) -> Vec<i32> {
        // SAFETY: buf 有 size 个字节，proc_listchildpids 只往里写这么多
        list(|buf, size| unsafe { libc::proc_listchildpids(pid, buf, size) })
    }

    pub fn all() -> Vec<i32> {
        // SAFETY: 同上
        list(|buf, size| unsafe { libc::proc_listallpids(buf, size) })
    }

    pub fn args(pid: i32) -> Option<Args> {
        let mut mib = [libc::CTL_KERN, libc::KERN_ARGMAX];
        let mut argmax: libc::c_int = 0;
        let mut size = std::mem::size_of::<libc::c_int>();
        // SAFETY: mib 两项；argmax 是 size 个字节
        let rc = unsafe {
            libc::sysctl(mib.as_mut_ptr(), 2, (&mut argmax as *mut libc::c_int).cast(), &mut size, std::ptr::null_mut(), 0)
        };
        if rc != 0 || argmax <= 0 {
            return None;
        }
        let mut buf = vec![0u8; argmax as usize];
        let mut mib = [libc::CTL_KERN, libc::KERN_PROCARGS2, pid];
        let mut size = buf.len();
        // SAFETY: mib 三项；buf 是 size 个字节，sysctl 只往里写这么多、把写了多少放回 size
        let rc = unsafe { libc::sysctl(mib.as_mut_ptr(), 3, buf.as_mut_ptr().cast(), &mut size, std::ptr::null_mut(), 0) };
        if rc != 0 {
            return None;
        }
        buf.truncate(size);
        parse_procargs(&buf)
    }

    pub fn kill(pid: i32, sig: i32) {
        if pid > 1 {
            // SAFETY: 只是发信号
            unsafe { libc::kill(pid, sig) };
        }
    }
}

/// 不是 macOS：没有 Antigravity App，什么进程都看不到
#[cfg(not(target_os = "macos"))]
mod procs {
    use super::{Args, Stamp};
    pub fn stamp(_: i32) -> Option<Stamp> {
        None
    }
    pub fn children(_: i32) -> Vec<i32> {
        Vec::new()
    }
    pub fn all() -> Vec<i32> {
        Vec::new()
    }
    pub fn args(_: i32) -> Option<Args> {
        None
    }
    pub fn kill(_: i32, _: i32) {}
}

/// 这个进程下面的（子孙，不含它自己）
fn tree(root: i32) -> Vec<i32> {
    let mut out = Vec::new();
    let mut todo = vec![root];
    while let Some(p) = todo.pop() {
        for c in procs::children(p) {
            if c != root && !out.contains(&c) && out.len() < 4096 {
                out.push(c);
                todo.push(c);
            }
        }
    }
    out
}

/// 程序路径、argv[0] 里的一个是 s 这样的
fn named(a: &Args, s: impl Fn(&str) -> bool) -> bool {
    s(&a.exec) || a.argv.first().is_some_and(|x| s(x))
}

/// Antigravity App 的主进程
fn is_app(a: &Args) -> bool {
    named(a, |p| p.ends_with("/Contents/MacOS/Antigravity"))
}

/// App 的后台服务
fn is_ls(a: &Args) -> bool {
    named(a, |p| p == LS_NAME || p.ends_with(&format!("/{LS_NAME}")))
}

/// Chromium 一家的浏览器的主进程（带 --type= 的是它自己起的子进程）
fn is_browser(a: &Args) -> bool {
    let chromium = |p: &str| {
        re!(r"(?:^|/)Contents/MacOS/(?:Google Chrome(?: Beta| Dev| Canary| for Testing)?|Chromium|Microsoft Edge(?: Beta| Dev| Canary)?|Brave Browser(?: Beta| Nightly)?)$")
            .found(p)
            || path::basename(p) == "chrome-headless-shell"
    };
    named(a, chromium) && !a.argv.iter().any(|x| x.starts_with("--type="))
}

/// 后台服务的环境哪里不对（None 是对的）：四个代理是账号的出口、两个例外是 cca 的、ALL_PROXY 没有（或者也是账号的出口）、
/// HOME 是 cca 给的、登录存成文件的开关开着、没有会顶替登录的继承变量（`swaps`）。同名的变量有好几个时每一个都要对；读不到环境
/// （没有 HOME）也算不对
pub fn ls_problem(env: &[(String, String)], w: &Watch) -> Option<String> {
    let all = |k: &str| env.iter().filter(|(n, _)| n == k).map(|(_, v)| v.as_str()).collect::<Vec<_>>();
    let homes = all("HOME");
    if homes.is_empty() {
        return Some("读不到它的环境变量".into());
    }
    for k in PROXY_VARS {
        let v = all(k);
        if v.is_empty() {
            return Some(format!("没有设 {k}"));
        }
        if let Some(bad) = v.iter().find(|x| **x != w.proxy) {
            return Some(format!("{k} 是 {bad}，不是这个账号的出口 {}", w.proxy));
        }
    }
    for k in ["NO_PROXY", "no_proxy"] {
        let v = all(k);
        if v.is_empty() || v.iter().any(|x| *x != w.no_proxy) {
            return Some(format!("{k} 不是 cca 设的那一份（{}）", v.first().copied().unwrap_or("没有设")));
        }
    }
    for k in ["ALL_PROXY", "all_proxy"] {
        if let Some(bad) = all(k).iter().find(|x| **x != w.proxy) {
            return Some(format!("{k} 是 {bad}"));
        }
    }
    if let Some(bad) = homes.iter().find(|h| **h != w.home && path::realpath(h) != path::realpath(&w.home)) {
        return Some(format!("HOME 是 {bad}，不是 cca 给这个账号的"));
    }
    let flag = all("AGY_CLI_FORCE_FILE_TOKEN_STORAGE");
    if flag.is_empty() || flag.iter().any(|v| !matches!(*v, "1" | "true")) {
        return Some("登录没有存成文件（AGY_CLI_FORCE_FILE_TOKEN_STORAGE 不是 1），会用钥匙串里的那一份".into());
    }
    if let Some((k, _)) = env.iter().find(|(k, _)| swaps(k, w)) {
        return Some(format!("带着 {k}（会顶替这个账号的登录，或者把请求记到别的项目上、发到别的地址）"));
    }
    None
}

/// 后台服务的环境里不许有的：`cca agy` 也不带进去的继承变量（w.drop 里、w.keep 以外的）里会顶替登录、换项目、改服务地址的。
/// shell 的配置文件里设的已经由 cca 套的那一层去掉，还在就是绕过了那一层（ZDOTDIR、fish、launchctl setenv）。App 自己给后台服务的
/// AGY_*、ANTIGRAVITY_*（2.39.0 实测：AGY_REQUIRE_AUTHENTICATED_UI_BOOTSTRAP、ANTIGRAVITY_SERVER_CSRF_TOKEN）不在这几个里
fn swaps(k: &str, w: &Watch) -> bool {
    re!(r"^(GEMINI_API_KEY|GOOGLE_.+|CLOUD_CODE_URL)$").found(k)
        && w.drop.as_ref().is_some_and(|d| d.is_match(k))
        && !w.keep.as_ref().is_some_and(|r| r.is_match(k))
}

/// 代理另起的浏览器哪里不对（None 是对的）：要带着账号的出口（--proxy-server 只这一个），不许改走别的（pac、自动检测、不用代理），
/// 例外只能是 cca 给 App 的那一份
pub fn browser_problem(argv: &[String], w: &Watch) -> Option<String> {
    let flag = |name: &str| argv.iter().filter(|a| *a == name || a.starts_with(&format!("{name}="))).cloned().collect::<Vec<_>>();
    let server = flag("--proxy-server");
    if server.len() != 1 || server[0] != format!("--proxy-server={}", w.proxy) {
        return Some(if server.is_empty() {
            "没带代理（--proxy-server）".into()
        } else {
            format!("代理不是这个账号的出口（{}）", server.join(" "))
        });
    }
    for name in ["--proxy-pac-url", "--proxy-auto-detect", "--no-proxy-server"] {
        if !flag(name).is_empty() {
            return Some(format!("带着 {name}"));
        }
    }
    let bypass = flag("--proxy-bypass-list");
    if bypass.len() > 1 || bypass.first().is_some_and(|b| *b != format!("--proxy-bypass-list={}", w.bypass)) {
        return Some(format!("例外不是 cca 的那一份（{}）", bypass.join(" ")));
    }
    None
}

/// 这个进程还是 st 那一个时（进程号没被重用）杀掉它和它下面的（先记下下面的再杀：杀了以后它们就不在它下面了）
fn kill_tree(pid: i32, st: &Stamp) {
    let below = tree(pid);
    if procs::stamp(pid).as_ref() != Some(st) {
        return;
    }
    procs::kill(pid, libc::SIGKILL);
    for p in below {
        procs::kill(p, libc::SIGKILL);
    }
}

/// 关掉整个 App：先杀掉后台服务（它拿着账号的登录在联网），再请 App 自己退出（SIGTERM），SHUT_WAIT 秒还没退的连同它下面的都杀掉
fn shut(w: &Watch, app: &Stamp) {
    let kill_ls = || {
        for p in tree(w.app) {
            if procs::stamp(p).is_some_and(|s| s.comm == LS_NAME) {
                procs::kill(p, libc::SIGKILL);
            }
        }
    };
    let alive = || procs::stamp(w.app).as_ref() == Some(app);
    kill_ls();
    if !alive() {
        return;
    }
    procs::kill(w.app, libc::SIGTERM);
    let until = time() + SHUT_WAIT;
    while time() < until {
        sleep(TICK);
        if !alive() {
            return;
        }
        kill_ls();
    }
    let below = tree(w.app);
    if alive() {
        procs::kill(w.app, libc::SIGKILL);
    }
    for p in below {
        procs::kill(p, libc::SIGKILL);
    }
}

/// 盯着 App，直到它退出（None）或者 cca 关掉了它（Some(为什么)）。每 tick 秒看一遍它下面的进程：新起的、exec 换了程序的才读参数
/// 和环境；隔 WIDE_EVERY 遍再看一遍所有进程里 HOME 是这个 App 的后台服务。浏览器不对时关掉那个浏览器（连同它下面的）、照常盯着，
/// 每关掉一个 said 一次
pub fn watch(w: &Watch, tick: f64, said: &mut dyn FnMut(&str)) -> Option<String> {
    let app = procs::stamp(w.app)?;
    let mut seen: HashMap<i32, Stamp> = HashMap::new();
    let mut round = 0u32;
    loop {
        if procs::stamp(w.app).as_ref() != Some(&app) {
            return None;
        }
        let mut pids = tree(w.app);
        let below = pids.len();
        if round.is_multiple_of(WIDE_EVERY) {
            for p in procs::all() {
                if !pids.contains(&p) && p != w.app && procs::stamp(p).is_some_and(|s| s.comm == LS_NAME) {
                    pids.push(p);
                }
            }
        }
        round = round.wrapping_add(1);
        for (i, pid) in pids.iter().copied().enumerate() {
            let Some(st) = procs::stamp(pid) else { continue };
            if seen.get(&pid) == Some(&st) {
                continue;
            }
            let mut a = procs::args(pid);
            if a.is_none() && st.comm == LS_NAME && i < below {
                // 读不到参数：刚 exec、刚退出的再看几次；还在、还是读不到的后台服务当它不对（不知道它走哪个出口）
                for gap in [0.02, 0.05, 0.1] {
                    sleep(gap);
                    if procs::stamp(pid).as_ref() != Some(&st) {
                        break;
                    }
                    a = procs::args(pid);
                    if a.is_some() {
                        break;
                    }
                }
                if a.is_none() && procs::stamp(pid).as_ref() == Some(&st) {
                    procs::kill(pid, libc::SIGKILL);
                    shut(w, &app);
                    return Some(format!("读不到它的后台服务（进程 {pid}）的参数和环境，没法核对出口"));
                }
            }
            let Some(a) = a else { continue };
            seen.insert(pid, st.clone());
            if is_ls(&a) {
                // App 下面以外的只管 HOME 是这个 App 的
                let ours = a.env.iter().any(|(k, v)| k == "HOME" && (*v == w.home || path::realpath(v) == path::realpath(&w.home)));
                if i >= below && !ours {
                    continue;
                }
                if let Some(why) = ls_problem(&a.env, w) {
                    procs::kill(pid, libc::SIGKILL);
                    shut(w, &app);
                    return Some(format!("它的后台服务（进程 {pid}）没走这个账号的出口：{why}"));
                }
            } else if i < below && is_browser(&a) {
                if let Some(why) = browser_problem(&a.argv, w) {
                    kill_tree(pid, &st);
                    said(&format!("关掉了 App 里另开的浏览器（进程 {pid}，{}）：{why}", path::basename(&a.exec)));
                }
            }
        }
        seen.retain(|p, _| pids.contains(p));
        sleep(tick);
    }
}

/// 记一行进账号目录的 app-watch.log（600，大了先挪成 .1）
fn note(ad: &str, s: &str) {
    let p = path::join(ad, "app-watch.log");
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 256 * 1024) {
        let _ = std::fs::rename(&p, format!("{p}.1"));
    }
    let line = format!("{} {s}\n", strftime_local("%Y-%m-%d %H:%M:%S", time()));
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).mode(0o600).open(&p) {
        let _ = f.write_all(line.as_bytes());
    }
}

/// 一个账号只有一个看守进程：拿 app-watch.lock 的锁，里面写着盯的是哪个 App（进程号、启动时刻）。别的进程拿着、盯的就是这一个时
/// 返回 None（不用再盯）；盯的是别的（上一个 App 刚退出）时等它让出来，wait 秒还不让是 Err
fn watch_lock(ad: &str, me: &str, wait: f64) -> Result<Option<std::fs::File>, ()> {
    use std::os::fd::AsRawFd;
    let p = path::join(ad, "app-watch.lock");
    let Ok(mut f) = std::fs::OpenOptions::new().read(true).write(true).create(true).truncate(false).mode(0o600).open(&p) else {
        return Err(());
    };
    let until = time() + wait;
    loop {
        // SAFETY: f 开着，fd 有效
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            let _ = f.set_len(0);
            let _ = f.write_all(me.as_bytes());
            return Ok(Some(f));
        }
        if std::fs::read_to_string(&p).is_ok_and(|s| s == me) {
            return Ok(None);
        }
        if time() > until {
            return Err(());
        }
        sleep(TICK);
    }
}

/// 这个进程是不是用 desk 这个资料目录的 Antigravity App 主进程
fn ours(pid: i32, desk: &str) -> bool {
    let dirs = [desk.to_string(), path::realpath(desk)];
    procs::args(pid).is_some_and(|a| {
        is_app(&a)
            && a.argv
                .iter()
                .any(|x| x.strip_prefix("--user-data-dir=").is_some_and(|d| dirs.iter().any(|w| d.trim_end_matches('/') == w)))
    })
}

/// 这个账号的 App 主进程：给的进程号是就用它；不是（bash 找到的是 App 的子进程、进程号绕回来了）就在所有进程里找
fn find_app(hint: i32, desk: &str) -> Option<i32> {
    if ours(hint, desk) {
        return Some(hint);
    }
    procs::all().into_iter().find(|p| *p != hint && ours(*p, desk))
}

/// 在后台盯着 key 的这个 App（`agy-app-watch run`；start 认出来的主进程）
fn watch_run(w: &Watch, key: &str, name: &str) -> R<()> {
    let (app, ad) = (w.app, adir(key));
    let log = |s: &str| note(&ad, s);
    let popup = |body: &str| super::remote::popup_show("Antigravity App", name, body);
    let (Some(st), true) = (procs::stamp(app), ours(app, &path::join(&ad, "desktop"))) else {
        log(&format!("App（进程 {app}）已经不在了"));
        return Ok(());
    };
    let me = format!("{app} {}.{:06}", st.start.0, st.start.1);
    let _lock = match watch_lock(&ad, &me, LOCK_WAIT) {
        Ok(Some(f)) => f,
        Ok(None) => return Ok(()),
        Err(()) => {
            log(&format!("另一个看守进程一直没让出来，关掉 App（进程 {app}）"));
            shut(w, &st);
            popup("已关掉：cca 没能在后台核对它走的是不是这个账号的出口，请再打开一次");
            return Ok(());
        }
    };
    log(&format!("开始盯着 App（进程 {app}），出口 {}", w.proxy));
    let mut last = 0.0;
    let mut said = |s: &str| {
        log(s);
        if time() - last > NOTE_GAP {
            last = time();
            popup(&format!("{s}。它没走这个账号的出口；要用浏览器请用 App 自带的那个"));
        }
    };
    match watch(w, TICK, &mut said) {
        None => log(&format!("App（进程 {app}）退出了")),
        Some(why) => {
            log(&format!("关掉了 App（进程 {app}）：{why}"));
            popup(&format!("已关掉：{why}。详见 {}", path::join(&ad, "app-watch.log")));
        }
    }
    Ok(())
}

/// `agy-app-watch start|run App 的进程号 键 名字 代理 NO_PROXY 例外 去掉的 留下的`（最后两个：bash 的 AGY_INHERITED_RE、
/// INHERITED_KEEP）：start 认出这个账号的 App 主进程（认不出、App 却还在时
/// 退出码 1：bash 关掉刚打开的 App），在后台（自己一个会话，不接终端）起 run 就回来；run 一直盯到 App 退出
/// （docs/dev/desktop.md「Antigravity App」）。同一个账号只有一个在盯（账号目录的 app-watch.lock）
pub fn cmd_agy_app_watch(args: &[String]) -> R<()> {
    arity("cmd_agy_app_watch", args, 9, 9)?;
    let Ok(app) = args[1].parse::<i32>() else { return die(format!("进程号不对：{}", args[1])) };
    let (drop, keep) = env_lists(&args[7], &args[8])?;
    match args[0].as_str() {
        "start" => {
            let ad = adir(&args[2]);
            let Some(app) = find_app(app, &path::join(&ad, "desktop")) else {
                if procs::stamp(app).is_none() {
                    note(&ad, &format!("App（进程 {app}）已经不在了"));
                    return Ok(());
                }
                return die("认不出这个账号的 Antigravity App 的主进程，没法在后台核对它走的出口");
            };
            let mut env: Vec<(String, String)> =
                environ().into_iter().filter(|(k, _)| !BG_ENV_DROP.contains(&k.as_str())).collect();
            env.push(("CCA_TOOL".into(), "agy".into()));
            let me = std::env::current_exe()?.to_string_lossy().into_owned();
            let head = [me, "agy-app-watch".into(), "run".into(), app.to_string()];
            let argv: Vec<String> = head.into_iter().chain(args[2..].iter().cloned()).collect();
            let child = match Proc::new(argv).stdin(In::Null).stdout(Out::Null).stderr(Out::Null).env(env).new_session().spawn() {
                Ok(c) => c,
                Err(e) => return die(format!("没能在后台起看守进程：{e:?}")),
            };
            crate::py::proc::forget(child);
            Ok(())
        }
        "run" => {
            let w = Watch {
                app,
                home: path::join(&adir(&args[2]), APP_HOME),
                proxy: args[4].clone(),
                no_proxy: args[5].clone(),
                bypass: args[6].clone(),
                drop: Some(drop),
                keep: Some(keep),
            };
            watch_run(&w, &args[2], &args[3])
        }
        _ => die("用法：agy-app-watch start|run App的进程号 键 名字 代理 NO_PROXY 例外 去掉的 留下的"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::tool::AGY_TOKEN;

    struct Tmp(String);
    impl Tmp {
        fn new(name: &str) -> Tmp {
            let d = format!("{}/cca-agyapp-{}-{name}", std::env::temp_dir().display(), std::process::id());
            let _ = std::fs::remove_dir_all(&d);
            std::fs::create_dir_all(&d).unwrap();
            Tmp(path::realpath(&d))
        }
        fn p(&self, rel: &str) -> String {
            path::join(&self.0, rel)
        }
        fn mk(&self, rel: &str) -> String {
            let d = self.p(rel);
            std::fs::create_dir_all(&d).unwrap();
            d
        }
        fn put(&self, rel: &str, s: &str) -> String {
            let p = self.p(rel);
            std::fs::create_dir_all(std::path::Path::new(&p).parent().unwrap()).unwrap();
            std::fs::write(&p, s).unwrap();
            p
        }
    }
    impl Drop for Tmp {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    const PX: &str = "http://127.0.0.1:7902";
    const NP: &str = "localhost,127.0.0.1,::1";

    /// cca 里 bash 的一行 `名字='…'`：cca 把 AGY_INHERITED_RE、INHERITED_KEEP 传给这两条子命令，这里照真的那两份测
    fn bash_re(name: &str) -> String {
        let src = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../cca")).unwrap();
        let head = format!("{name}='");
        let line = src.lines().find(|l| l.starts_with(&head)).unwrap_or_else(|| panic!("cca 里没有 {name}"));
        line[head.len()..].strip_suffix('\'').unwrap().to_string()
    }

    fn watch_of(app: i32, home: &str) -> Watch {
        let re = |n: &str| Some(regex::Regex::new(&bash_re(n)).unwrap());
        Watch {
            app,
            home: home.into(),
            proxy: PX.into(),
            no_proxy: NP.into(),
            bypass: "<local>".into(),
            drop: re("AGY_INHERITED_RE"),
            keep: re("INHERITED_KEEP"),
        }
    }

    fn good_env(home: &str) -> Vec<(String, String)> {
        let mut e: Vec<(String, String)> = PROXY_VARS.iter().map(|k| (k.to_string(), PX.to_string())).collect();
        for (k, v) in [("NO_PROXY", NP), ("no_proxy", NP), ("HOME", home), ("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")] {
            e.push((k.into(), v.into()));
        }
        e
    }

    #[test]
    fn procargs_layout() {
        let mut b = 2i32.to_ne_bytes().to_vec();
        b.extend_from_slice(b"/bin/x\0\0\0\0x\0-a b\0HOME=/h\0A=b=c\0NOEQ\0\0junk\0");
        let a = parse_procargs(&b).unwrap();
        assert_eq!(a.exec, "/bin/x");
        assert_eq!(a.argv, ["x", "-a b"]);
        assert_eq!(a.env, [("HOME".to_string(), "/h".to_string()), ("A".to_string(), "b=c".to_string())]);
        // 参数不够、个数是负的、太短：认不出
        let mut short = 3i32.to_ne_bytes().to_vec();
        short.extend_from_slice(b"/bin/x\0x\0");
        assert!(parse_procargs(&short).is_none());
        assert!(parse_procargs(&(-1i32).to_ne_bytes()).is_none());
        assert!(parse_procargs(b"\x01\0").is_none());
    }

    #[test]
    fn backend_env_must_be_the_accounts_exit() {
        let w = watch_of(0, "/f/app-home");
        let ok = good_env("/f/app-home");
        assert_eq!(ls_problem(&ok, &w), None);
        let with = |k: &str, v: &str| {
            let mut e = ok.clone();
            e.push((k.into(), v.into()));
            e
        };
        let without = |k: &str| ok.iter().filter(|(n, _)| n != k).cloned().collect::<Vec<_>>();
        assert_eq!(ls_problem(&with("ALL_PROXY", PX), &w), None, "ALL_PROXY 也是账号的出口可以");
        let t: Vec<(String, String)> = ok
            .iter()
            .map(|(k, v)| (k.clone(), if k == "AGY_CLI_FORCE_FILE_TOKEN_STORAGE" { "true".into() } else { v.clone() }))
            .collect();
        assert_eq!(ls_problem(&t, &w), None);
        for k in PROXY_VARS.iter().chain(&["NO_PROXY", "no_proxy", "AGY_CLI_FORCE_FILE_TOKEN_STORAGE"]) {
            assert!(ls_problem(&without(k), &w).is_some(), "{k}");
        }
        assert!(ls_problem(&without("HOME"), &w).unwrap().contains("读不到"));
        // 同名的有好几个时每一个都要对（shell 的配置文件里又设了一遍）
        for (k, v) in [
            ("https_proxy", "http://127.0.0.1:1"),
            ("HTTP_PROXY", ""),
            ("no_proxy", "*"),
            ("ALL_PROXY", "socks5://127.0.0.1:1080"),
            ("all_proxy", "x"),
            ("HOME", "/Users/x"),
            ("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "0"),
        ] {
            assert!(ls_problem(&with(k, v), &w).is_some(), "{k}={v}");
        }
        // 继承来的、cca agy 也不带进去的里会顶替登录、换项目、改地址的：关掉。App 自己给后台服务的（2.39.0 实测前两个）、
        // App 读环境时的记号、界面开关和根证书、名单以外的 GEMINI_* / GOOGLE_* 不管
        for k in [
            "GEMINI_API_KEY",
            "GOOGLE_API_KEY",
            "GOOGLE_APPLICATION_CREDENTIALS",
            "GOOGLE_CLOUD_PROJECT",
            "GOOGLE_GENAI_USE_VERTEXAI",
            "CLOUD_CODE_URL",
        ] {
            assert!(ls_problem(&with(k, "x"), &w).is_some_and(|s| s.contains(k)), "{k}");
        }
        for k in [
            "AGY_REQUIRE_AUTHENTICATED_UI_BOOTSTRAP",
            "ANTIGRAVITY_SERVER_CSRF_TOKEN",
            "ANTIGRAVITY_RESOLVING_ENVIRONMENT",
            "AGY_CA_CERT",
            "AGY_CLI_THEME",
            "GEMINI_CLI_IDE_SERVER_PORT",
            "GOOGLE_CHROME_BIN",
        ] {
            assert_eq!(ls_problem(&with(k, "x"), &w), None, "{k}");
        }
    }

    #[test]
    fn browser_must_use_the_accounts_exit() {
        let w = watch_of(0, "/f");
        let a = |xs: &[&str]| xs.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let px = format!("--proxy-server={PX}");
        assert_eq!(browser_problem(&a(&["chrome", &px]), &w), None);
        assert_eq!(browser_problem(&a(&["chrome", &px, "--proxy-bypass-list=<local>"]), &w), None);
        for bad in [
            a(&["chrome"]),
            a(&["chrome", "--proxy-server=http://127.0.0.1:1"]),
            a(&["chrome", &px, &px]),
            a(&["chrome", &px, "--proxy-pac-url=http://x/p.pac"]),
            a(&["chrome", &px, "--proxy-auto-detect"]),
            a(&["chrome", &px, "--no-proxy-server"]),
            a(&["chrome", &px, "--proxy-bypass-list=*"]),
        ] {
            assert!(browser_problem(&bad, &w).is_some(), "{bad:?}");
        }
    }

    #[test]
    fn which_processes_are_which() {
        let a = |exec: &str, argv: &[&str]| Args {
            exec: exec.into(),
            argv: argv.iter().map(|s| s.to_string()).collect(),
            env: Vec::new(),
        };
        let chrome = "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome";
        assert!(is_browser(&a(chrome, &[chrome])));
        assert!(is_browser(&a("/bin/bash", &[chrome, "-c"])), "argv[0] 也认");
        assert!(is_browser(&a("/x/chrome-headless-shell", &["chrome-headless-shell"])));
        assert!(is_browser(&a("/Applications/Chromium.app/Contents/MacOS/Chromium", &[])));
        assert!(!is_browser(&a(chrome, &[chrome, "--type=renderer"])), "浏览器自己的子进程");
        let helper =
            "/Applications/Google Chrome.app/Contents/Frameworks/x/Google Chrome Helper.app/Contents/MacOS/Google Chrome Helper";
        assert!(!is_browser(&a(helper, &[])));
        let app = "/Applications/Antigravity.app/Contents/MacOS/Antigravity";
        assert!(!is_browser(&a(app, &[])) && is_app(&a(app, &[])));
        let app_helper =
            "/Applications/Antigravity.app/Contents/Frameworks/Antigravity Helper.app/Contents/MacOS/Antigravity Helper";
        assert!(!is_app(&a(app_helper, &[])));
        assert!(is_ls(&a("/Applications/Antigravity.app/Contents/Resources/bin/language_server", &[])));
        assert!(is_ls(&a("/x/y", &["language_server"])));
        assert!(!is_ls(&a("/x/language_server_helper", &[])));
    }

    #[test]
    fn finds_the_strings_across_chunks() {
        let t = Tmp::new("scan");
        let mut data = vec![b'x'; 9 << 20];
        let first = LS_NEEDS[0].as_bytes();
        let at = (4 << 20) - 7;
        data[at..at + first.len()].copy_from_slice(first);
        let last = LS_NEEDS[1].as_bytes();
        let end = data.len() - last.len();
        data[end..].copy_from_slice(last);
        let p = t.p("ls");
        std::fs::write(&p, &data).unwrap();
        assert_eq!(has_each(&p, &LS_NEEDS).unwrap(), [true, true]);
        data[end..].fill(b'x');
        std::fs::write(&p, &data).unwrap();
        assert_eq!(has_each(&p, &LS_NEEDS).unwrap(), [true, false]);
    }

    #[test]
    fn probe_is_kept_until_the_backend_changes() {
        let t = Tmp::new("probe");
        let app = t.mk("A.app");
        let ls = t.put(&format!("A.app/{LS_REL}"), &format!("..{}..{}..", LS_NEEDS[0], LS_NEEDS[1]));
        let cache = t.p("agy/app-probe.json");
        let knows = |ok, unified| Knows { ok, unified };
        assert_eq!(ls_knows(&app, &cache).unwrap(), knows(true, false));
        assert_eq!(fs::mode_of(&cache).unwrap() & 0o777, 0o600);
        // 程序文件没变（路径、大小、修改时间）：照记下的，不再读一遍
        let stamp = load_quiet(&cache)
            .and_then(|v| v.as_dict())
            .and_then(|d| d.get("stamp"))
            .and_then(|s| s.as_str().map(String::from))
            .unwrap();
        save_json(&cache, &V::Dict(dict! { "stamp" => &stamp, "ok" => false, "unified" => true }), Some(0o600), false).unwrap();
        assert_eq!(ls_knows(&app, &cache).unwrap(), knows(false, true));
        // 以前的 cca 记下的没说认不认 unified 的登录：再查一遍
        save_json(&cache, &V::Dict(dict! { "stamp" => stamp, "ok" => false }), Some(0o600), false).unwrap();
        assert_eq!(ls_knows(&app, &cache).unwrap(), knows(true, false));
        // 换了版本：重查
        std::fs::write(&ls, format!("{}{}..{}{LS_UNIFIED}", LS_NEEDS[1], LS_NEEDS[0], LS_NEEDS[1])).unwrap();
        assert_eq!(ls_knows(&app, &cache).unwrap(), knows(true, true));
        std::fs::write(&ls, "nothing").unwrap();
        assert_eq!(ls_knows(&app, &cache).unwrap(), knows(false, false));
        std::fs::remove_file(&ls).unwrap();
        assert_eq!(ls_knows(&app, &cache).unwrap(), knows(false, false));
    }

    #[test]
    fn token_copy_is_private_and_follows_the_login() {
        let t = Tmp::new("token");
        let g = t.mk("gemini");
        let dst = t.p(&format!("gemini/{APP_TOKEN}"));
        assert!(!copy_token(&g).unwrap());
        let src = t.put(&format!("gemini/{AGY_TOKEN}"), "{\"a\": 1}");
        assert!(copy_token(&g).unwrap());
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), "{\"a\": 1}");
        assert_eq!(fs::mode_of(&dst).unwrap() & 0o777, 0o600);
        let ino = std::fs::metadata(&dst).unwrap().ino();
        assert!(copy_token(&g).unwrap());
        assert_eq!(std::fs::metadata(&dst).unwrap().ino(), ino, "一样的不重写");
        // 权限不对的重写成 600
        fs::chmod(&dst, 0o644).unwrap();
        assert!(copy_token(&g).unwrap());
        assert_eq!(fs::mode_of(&dst).unwrap() & 0o777, 0o600);
        // 是链接的换成文件，链到的那一份不动
        let other = t.put("other", "keep");
        std::fs::remove_file(&dst).unwrap();
        pylib::symlink(&other, &dst).unwrap();
        assert!(copy_token(&g).unwrap());
        assert!(!path::islink(&dst));
        assert_eq!(std::fs::read_to_string(&other).unwrap(), "keep");
        // 退出登录了：App 的那一份也去掉
        std::fs::remove_file(&src).unwrap();
        assert!(!copy_token(&g).unwrap());
        assert!(!path::lexists(&dst));
        assert_eq!(listdir_sorted(&g).unwrap(), ["antigravity-cli"], "没有留下临时文件");
    }

    /// 账号换了一种登录（会话里重新登录成 unified 的、又用 cca agy login 登回原来的）：App 的那几个文件跟着换，不留另一种的
    #[test]
    fn token_copy_keeps_the_kind_of_login() {
        let t = Tmp::new("kinds");
        let g = t.mk("gemini");
        let agy = |tail: &str| format!("gemini/{AGY_TOKEN}{tail}");
        let app = |tail: &str| format!("gemini/{APP_TOKEN}{tail}");
        let in_app = || ["", AGY_UNIFIED, AGY_UNIFIED_FLAG].map(|x| std::fs::read_to_string(t.p(&app(x))).ok());
        let some = |s: &str| Some(s.to_string());
        t.put(&agy(""), "old");
        assert!(copy_token(&g).unwrap());
        assert_eq!(in_app(), [some("old"), None, None]);
        // 会话里重新登录过：原来的那一份还在也不用
        t.put(&agy(AGY_UNIFIED), "new");
        t.put(&agy(AGY_UNIFIED_FLAG), "");
        assert!(copy_token(&g).unwrap());
        assert_eq!(in_app(), [None, some("new"), some("")]);
        for x in [AGY_UNIFIED, AGY_UNIFIED_FLAG] {
            assert_eq!(fs::mode_of(&t.p(&app(x))).unwrap() & 0o777, 0o600, "{x}");
        }
        // 没有记号：unified 的是剩下的，用原来的那一份；App 那边的记号、unified 的（它自己也会写）去掉，不然它不看原来的那一份
        std::fs::remove_file(t.p(&agy(AGY_UNIFIED_FLAG))).unwrap();
        assert!(copy_token(&g).unwrap());
        assert_eq!(in_app(), [some("old"), None, None]);
        // 只有记号：agy 当没登录，App 的也都去掉
        t.put(&agy(AGY_UNIFIED_FLAG), "");
        t.put(&app(AGY_UNIFIED), "apps own");
        t.put(&app(AGY_UNIFIED_FLAG), "");
        std::fs::remove_file(t.p(&agy(AGY_UNIFIED))).unwrap();
        assert!(!copy_token(&g).unwrap());
        assert_eq!(in_app(), [None, None, None]);
        assert_eq!(listdir_sorted(&g).unwrap(), ["antigravity-cli"], "没有留下临时文件");
    }

    #[test]
    fn farm_links_the_home_and_wraps_the_shells() {
        let t = Tmp::new("farm");
        let real = t.mk("home");
        for d in ["Documents", "Library", ".gemini", ".Trash"] {
            t.mk(&format!("home/{d}"));
        }
        t.put("home/.zshrc", "# user\n");
        t.put("home/.zshenv", "# user env\n");
        // cca 的目录在 work 里：work 不链（链上就绕成圈）
        let root = t.mk("home/work/cca");
        let ad = t.mk("home/work/cca/agy/accounts/a");
        let gemini = t.mk("home/work/cca/agy/accounts/a/gemini");
        let home = path::join(&ad, APP_HOME);
        let (drop, keep) = (bash_re("AGY_INHERITED_RE"), bash_re("INHERITED_KEEP"));
        let f = Farm { real: &real, home: &home, gemini: &gemini, root: &root, proxy: PX, no_proxy: NP, drop: &drop, keep: &keep };
        build(&f).unwrap();
        let at = |n: &str| path::join(&home, n);
        let link = |n: &str| pylib::readlink(&at(n)).ok();
        assert_eq!(link(".gemini"), Some(gemini.clone()));
        assert_eq!(link("Documents"), Some(path::join(&real, "Documents")));
        assert_eq!(link(".zshrc"), Some(path::join(&real, ".zshrc")));
        for n in [".Trash", "work", ".cca"] {
            assert!(!path::lexists(&at(n)), "{n}");
        }
        let zshenv = std::fs::read_to_string(at(".zshenv")).unwrap();
        assert!(zshenv.contains(&format!(". '{real}/.zshenv'")) && zshenv.contains(&format!("HTTPS_PROXY='{PX}'")), "{zshenv}");
        assert_eq!(fs::mode_of(&home).unwrap() & 0o777, 0o700);
        assert_eq!(fs::mode_of(&at(".zlogin")).unwrap() & 0o777, 0o600);
        let zlogin = std::fs::read_to_string(at(".zlogin")).unwrap();
        assert!(zlogin.contains(&sq(&drop)) && zlogin.contains("unset \"$_cca_v\""), "去掉继承来的变量：{zlogin}");
        // 数据目录里放好空的 antigravity-ide（不然 App 当你用过 Antigravity IDE，弹安装的向导）；已经有的不动
        let ide = path::join(&gemini, IDE_MARK);
        assert!(path::isdir(&ide) && listdir_sorted(&ide).unwrap().is_empty());
        assert_eq!(fs::mode_of(&ide).unwrap() & 0o777, 0o700);
        std::fs::write(path::join(&ide, "x"), "app").unwrap();
        // 工具用改名的办法写了 .zshrc（换掉了链接）：挪开、链回去
        std::fs::remove_file(at(".zshrc")).unwrap();
        std::fs::write(at(".zshrc"), "mine").unwrap();
        // 主目录里没有了的去掉；App 自己建的留着；套的那一层是链接时不顺着它写
        std::fs::remove_dir(path::join(&real, "Documents")).unwrap();
        std::fs::write(at(".app-own"), "x").unwrap();
        let outside = t.put("outside", "keep");
        std::fs::remove_file(at(".zlogin")).unwrap();
        pylib::symlink(&outside, &at(".zlogin")).unwrap();
        build(&f).unwrap();
        assert_eq!(link(".zshrc"), Some(path::join(&real, ".zshrc")));
        let aside = listdir_sorted(&at(REPLACED)).unwrap();
        assert_eq!(aside.len(), 1, "{aside:?}");
        assert!(aside[0].starts_with(".zshrc."), "{aside:?}");
        assert_eq!(std::fs::read_to_string(path::join(&at(REPLACED), &aside[0])).unwrap(), "mine");
        assert!(!path::lexists(&at("Documents")));
        assert!(path::isfile(&at(".app-own")));
        assert!(path::isfile(&path::join(&ide, "x")), "已经有的 antigravity-ide 不动");
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), "keep");
        assert!(!path::islink(&at(".zlogin")));
        // 不是 cca 建的：.gemini 是目录、HOME 是链接
        std::fs::remove_file(at(".gemini")).unwrap();
        std::fs::create_dir(at(".gemini")).unwrap();
        assert!(build(&f).is_err());
        let moved = t.p("moved");
        std::fs::rename(&home, &moved).unwrap();
        pylib::symlink(&moved, &home).unwrap();
        assert!(build(&f).is_err());
    }

    /// 用真的 zsh、bash 走一遍 App 读环境的那一句：用户自己的配置文件里设的代理都盖回这个账号的、HOME 留在 App 的；
    /// 别的 shell（App 里的终端、代理跑的命令）拿到真的主目录
    #[test]
    fn shells_end_with_the_accounts_exit() {
        let t = Tmp::new("shells");
        let real = t.mk("home");
        t.put("home/.zshenv", "export HTTPS_PROXY=http://127.0.0.1:1 ALL_PROXY=socks5://127.0.0.1:2 FROM_ZSHENV=1 GEMINI_API_KEY=k AGY_CLI_THEME=dark\n");
        t.put("home/.zshrc", "export http_proxy=http://127.0.0.1:3 NO_PROXY='*' GOOGLE_CLOUD_PROJECT=p\n");
        t.put("home/.zlogin", "export https_proxy=http://127.0.0.1:4 FROM_ZLOGIN=1 CLOUD_CODE_URL=http://127.0.0.1:9\n");
        t.put(
            "home/.bash_profile",
            "export HTTPS_PROXY=http://127.0.0.1:5 all_proxy=x FROM_BASH=1 GEMINI_API_KEY=k GOOGLE_CLOUD_PROJECT=p AGY_CLI_THEME=dark\n",
        );
        let root = t.mk("cca");
        let gemini = t.mk("cca/a/gemini");
        let home = t.p("cca/a/app-home");
        let (drop, keep) = (bash_re("AGY_INHERITED_RE"), bash_re("INHERITED_KEEP"));
        build(&Farm { real: &real, home: &home, gemini: &gemini, root: &root, proxy: PX, no_proxy: NP, drop: &drop, keep: &keep })
            .unwrap();
        let read = format!("echo -n {ENV_MARK}; /usr/bin/env; echo -n {ENV_MARK}");
        let run = |sh: &str, args: &[&str]| {
            let out = std::process::Command::new(sh)
                .args(args)
                .env_clear()
                .envs([
                    ("HOME", home.as_str()),
                    ("PATH", "/usr/bin:/bin"),
                    ("SHELL", sh),
                    ("TERM", "dumb"),
                    ("ANTIGRAVITY_RESOLVING_ENVIRONMENT", "1"),
                ])
                .stdin(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .output()
                .unwrap();
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        let mut ran = 0;
        for sh in ["/bin/zsh", "/bin/bash"] {
            if !path::isfile(sh) {
                continue;
            }
            ran += 1;
            let got = run(sh, &["-ilc", &read]);
            let env: Vec<(String, String)> = got
                .split(ENV_MARK)
                .nth(1)
                .unwrap_or("")
                .lines()
                .filter_map(|l| l.split_once('='))
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect();
            assert_eq!(ls_problem(&env, &watch_of(0, &home)), None, "{sh}: {got}");
            let val = |k: &str| env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
            for k in ["GEMINI_API_KEY", "GOOGLE_CLOUD_PROJECT", "CLOUD_CODE_URL"] {
                assert_eq!(val(k), None, "{sh}：继承来的 {k} 去掉了：{got}");
            }
            assert_eq!(val("AGY_CLI_THEME"), Some("dark"), "{sh}：界面开关留着：{got}");
            assert_eq!(val("ANTIGRAVITY_RESOLVING_ENVIRONMENT"), Some("1"), "{sh}：App 读环境的记号留着：{got}");
            let has = |k: &str| env.iter().any(|(n, v)| n == k && v == "1");
            if sh.ends_with("zsh") {
                assert!(has("FROM_ZSHENV") && has("FROM_ZLOGIN"), "用户自己的照常读：{got}");
            } else {
                assert!(has("FROM_BASH"), "用户自己的照常读：{got}");
            }
            let plain = run(sh, &["-ilc", "echo \"H=$HOME\""]);
            assert!(plain.contains(&format!("H={real}\n")), "{sh}: {plain}");
        }
        if path::isfile("/bin/zsh") {
            assert!(run("/bin/zsh", &["-c", "echo \"H=$HOME\""]).contains(&format!("H={real}\n")));
        }
        assert!(ran > 0 || !cfg!(target_os = "macos"));
    }

    #[test]
    fn one_watcher_per_account() {
        let t = Tmp::new("lock");
        let ad = t.mk("a");
        let first = watch_lock(&ad, "100 1.000001", 0.3).unwrap().unwrap();
        assert!(watch_lock(&ad, "100 1.000001", 0.3).unwrap().is_none(), "盯的是同一个 App：不用再盯");
        assert!(watch_lock(&ad, "200 2.000002", 0.3).is_err(), "上一个一直不让");
        drop(first);
        // 等得久一点：同时跑的别的测试分出的子进程（fork 了还没 exec）会带着这把锁的那一份，它走了才放开
        assert!(watch_lock(&ad, "200 2.000002", 10.0).unwrap().is_some());
    }

    /// 真的进程：假的 App 是个 shell，下面起假的后台服务（测试程序硬链接成 language_server，程序名就是它；拷一份 /bin/sleep 会被系统杀掉）、
    /// 假的浏览器
    #[cfg(target_os = "macos")]
    mod live {
        use super::*;
        use std::process::{Command, Stdio};

        /// 起一个进程，另一个线程等着它（退出了马上收走，不留僵尸）
        fn spawn(cmd: &mut Command) -> (i32, std::thread::JoinHandle<()>) {
            let mut c = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
            let pid = c.id() as i32;
            (
                pid,
                std::thread::spawn(move || {
                    let _ = c.wait();
                }),
            )
        }

        fn wait_for(f: impl Fn() -> bool) -> bool {
            for _ in 0..100 {
                if f() {
                    return true;
                }
                sleep(0.05);
            }
            false
        }

        /// 假的后台服务：这个测试程序本身换个名字（硬链接，程序名就是 language_server；拷 /bin/sleep 的话系统不让运行），
        /// 只跑下面的 sleeper
        fn fake_ls(t: &Tmp) -> String {
            let p = t.p("bin/language_server");
            t.mk("bin");
            let me = std::env::current_exe().unwrap();
            if std::fs::hard_link(&me, &p).is_err() {
                std::fs::copy(&me, &p).unwrap();
            }
            format!("'{p}' --exact cmd::agyapp::tests::live::sleeper --ignored --test-threads=1 -q")
        }

        /// 假的后台服务跑的：设了 CCA_AGYAPP_SLEEP 时睡着，平常什么都不做
        #[test]
        #[ignore]
        fn sleeper() {
            if std::env::var_os("CCA_AGYAPP_SLEEP").is_some() {
                sleep(30.0);
            }
        }

        #[test]
        fn tree_walks_children_and_grandchildren() {
            let (pid, h) = spawn(Command::new("/bin/sh").args(["-c", "/bin/sleep 30 & (/bin/sleep 30 & wait) & wait"]));
            assert!(wait_for(|| tree(pid).len() >= 3), "{:?}", tree(pid));
            assert_eq!(procs::children(pid).len(), 2);
            let all = procs::all();
            assert!(tree(pid).iter().all(|p| all.contains(p) && procs::stamp(*p).is_some()));
            for p in tree(pid).iter().rev() {
                procs::kill(*p, libc::SIGKILL);
            }
            procs::kill(pid, libc::SIGKILL);
            h.join().unwrap();
        }

        #[test]
        fn a_wrong_backend_closes_the_app_and_a_right_one_stays() {
            let t = Tmp::new("live-ls");
            let ls = fake_ls(&t);
            let home = t.mk("app-home");
            let script = format!("{ls} & wait");
            // 对的：一直盯到 App 自己退出，后台服务不动
            let gate = ("CCA_AGYAPP_SLEEP".to_string(), "1".to_string());
            let (app, h) =
                spawn(Command::new("/bin/sh").args(["-c", &script]).env_clear().envs(good_env(&home)).envs([gate.clone()]));
            assert!(wait_for(|| tree(app).len() == 1));
            let ls_pid = tree(app)[0];
            assert!(wait_for(|| procs::stamp(ls_pid).is_some_and(|s| s.comm == LS_NAME)));
            let quit = std::thread::spawn(move || {
                sleep(0.6);
                procs::kill(app, libc::SIGTERM);
            });
            let mut said: Vec<String> = Vec::new();
            assert_eq!(watch(&watch_of(app, &home), 0.05, &mut |s: &str| said.push(s.into())), None);
            quit.join().unwrap();
            h.join().unwrap();
            assert!(said.is_empty(), "{said:?}");
            assert!(procs::stamp(ls_pid).is_some(), "对的后台服务没动");
            procs::kill(ls_pid, libc::SIGKILL);
            // 不对的（shell 的配置文件把代理换了）：杀掉它、关掉 App
            let mut bad = good_env(&home);
            bad.push(("HTTPS_PROXY".into(), "http://127.0.0.1:1".into()));
            let (app, h) = spawn(Command::new("/bin/sh").args(["-c", &script]).env_clear().envs(bad).envs([gate]));
            assert!(wait_for(|| tree(app).len() == 1));
            let ls_pid = tree(app)[0];
            assert!(wait_for(|| procs::stamp(ls_pid).is_some_and(|s| s.comm == LS_NAME)));
            let why = watch(&watch_of(app, &home), 0.05, &mut |_: &str| ()).unwrap();
            assert!(why.contains("HTTPS_PROXY") && why.contains("127.0.0.1:1"), "{why}");
            h.join().unwrap();
            assert!(wait_for(|| procs::stamp(ls_pid).is_none()), "后台服务被杀掉了");
        }

        #[test]
        fn a_browser_without_the_exit_is_closed_and_watching_goes_on() {
            let t = Tmp::new("live-chrome");
            let chrome = t.p("Google Chrome.app/Contents/MacOS/Google Chrome");
            let script = t.put(
                "app.sh",
                &format!(
                    "( exec -a \"$CHROME\" /bin/bash -c 'sleep 30; :' --proxy-server=http://127.0.0.1:1 ) &\n\
                     ( exec -a \"$CHROME\" /bin/bash -c 'sleep 30; :' --proxy-server={PX} ) &\nwait\n"
                ),
            );
            let (app, h) = spawn(Command::new("/bin/bash").arg(&script).env("CHROME", &chrome));
            let browsers = || {
                tree(app)
                    .into_iter()
                    .filter_map(|p| procs::args(p).filter(is_browser).map(|a| (p, a.argv.join(" "))))
                    .collect::<Vec<_>>()
            };
            assert!(wait_for(|| browsers().len() == 2 && tree(app).len() == 4), "{:?}", browsers());
            let found = browsers();
            let bad = found.iter().find(|(_, a)| a.contains("127.0.0.1:1")).unwrap().0;
            let good = found.iter().find(|(_, a)| a.contains(PX)).unwrap().0;
            let bad_kids = tree(bad);
            let quit = std::thread::spawn(move || {
                sleep(1.0);
                procs::kill(app, libc::SIGTERM);
            });
            let mut said: Vec<String> = Vec::new();
            assert_eq!(watch(&watch_of(app, &t.0), 0.05, &mut |s: &str| said.push(s.into())), None, "浏览器不对只关浏览器");
            quit.join().unwrap();
            h.join().unwrap();
            assert_eq!(said.len(), 1, "{said:?}");
            assert!(said[0].contains("127.0.0.1:1"), "{said:?}");
            assert!(wait_for(|| procs::stamp(bad).is_none() && bad_kids.iter().all(|p| procs::stamp(*p).is_none())));
            assert!(procs::stamp(good).is_some(), "带着账号出口的没动");
            for p in tree(good) {
                procs::kill(p, libc::SIGKILL);
            }
            procs::kill(good, libc::SIGKILL);
        }
    }
}
