//! 给 Claude Code 的会话带上 cca 的 mod（`--plugin-dir`，docs/dev/review.md「mod 和接收进程」）要用到的那几样，不管 mod 干什么：
//! 每个会话一份 mod、核对这一版 Claude Code 加载得了它、这台机器上收它发来的东西的接收进程放在哪、收场以后怎么收拾。
//!
//! 一种 mod 一个 `Area`，文件都在 `~/.cca/<名字>/`（700）：每个会话的 `<编号>.sock`（600）、`<编号>.json`（说明，600）、`<编号>.mod/`
//! （这个会话的 mod：各用各的一份，Claude Code 往加载的目录里写类型文件、改了会重新加载，共用一份的话新开的会话会让开着的会话
//! 重新加载），会话结束时接收进程删掉它们；`checked.json`：核对过的结果。socket 的完整路径放不下（`SOCK_MAX`，~/.cca 在很深的目录里，
//! 比如测试的沙箱）时放进 `sock_dir` 说的那个短的目录，说明里记着它在哪。

pub mod http;

use crate::core::base::CCA_HOME;
use crate::py::fail::os_error_text;
use crate::py::obj::{Dict, V};
use crate::py::proc::{self, In, Out};
use crate::py::time::monotonic;
use crate::py::{fs, hash, path, rand};
use std::io;
use std::os::unix::fs::MetadataExt;

/// socket 的完整路径最长这么多字节：mod 经 Claude Code 的 fetch（socketPath）连它，只能用完整路径（macOS 的上限是 104）
const SOCK_MAX: usize = 100;

/// 等接收进程听着最多等这么久（秒）
const READY_WAIT: f64 = 3.0;

/// `claude plugin validate` 最多等这么久（秒）
const CHECK_WAIT: f64 = 30.0;

/// 记着的核对结果最多这么多条（几个 Claude Code 换着用）
const CHECKED_MAX: usize = 16;

/// 一种 mod
pub struct Area {
    /// `~/.cca` 下的目录名
    pub name: &'static str,
    /// 打包在辅助程序里的 mod：(目录里的路径, 内容)
    pub files: &'static [(&'static str, &'static str)],
    /// 它挂的钩子：`claude plugin validate` 认出来的要一个不少
    pub hooks: &'static [&'static str],
}

/// 一个会话的那一份：编号、mod 的目录、socket
#[derive(Debug)]
pub struct Opened {
    pub id: String,
    pub dir: String,
    pub sock: String,
}

impl Area {
    pub fn dir(&self) -> String {
        path::join(&CCA_HOME, self.name)
    }

    /// 建好目录：700、是自己的、不是链接（里面的 socket 读得到会话的内容）
    pub fn ensure_dir(&self) -> io::Result<String> {
        let d = self.dir();
        ensure_private(&d)?;
        Ok(d)
    }

    /// socket 放在哪个目录。平时是 ~/.cca 里的那一个；完整路径放不下时放进只有自己能进的一个短的地方：macOS 是系统给这个用户的临时目录，
    /// Linux 是 XDG_RUNTIME_DIR，下面的 `cca-<名字>-<~/.cca 的摘要>`（两份 ~/.cca——比如测试的沙箱——不会用到同一个）。都没有就还是
    /// 原来的（`open` 说路径太长）
    fn sock_dir(&self) -> String {
        let d = self.dir();
        if path::join(&d, &sock_name("00000000")).len() < SOCK_MAX {
            return d;
        }
        match short_base() {
            Some(base) => path::join(&base, &self.runtime_tag()),
            None => d,
        }
    }

    fn runtime_tag(&self) -> String {
        format!("cca-{}-{}", path::basename(self.name), &hash::sha256_hex(CCA_HOME.as_bytes())[..8])
    }

    /// `~/.cca` 之外、只有当前用户能进（0700）的临时根目录（给评审沙箱放可写的目录用，避免落在 `CCA_DIR_PRIVATE` 里）
    pub fn tmp_root_dir(&self) -> String {
        match tmp_base() {
            Some(base) => path::join(&base, &self.runtime_tag()),
            // SAFETY: geteuid 没有参数、不会失败
            None => format!("/tmp/{}-u{}", self.runtime_tag(), unsafe { libc::geteuid() }),
        }
    }

    /// 为会话 `id` 准备一个全新的独立 0700 临时目录（返回消除了符号链接的真实路径，供 Codex Seatbelt / bubblewrap 沙箱挂载可写 `TMPDIR`）
    pub fn prepare_tmp(&self, id: &str) -> io::Result<String> {
        if !id_ok(id) {
            return Err(io::Error::other("会话编号不对"));
        }
        let root = self.tmp_root_dir();
        ensure_private(&root)?;
        let real_root = path::realpath(&root);
        ensure_private(&real_root)?;
        let tmp = path::join(&real_root, &format!("{id}.tmp"));
        if path::lexists(&tmp) {
            drop_tmp(&tmp);
            if path::lexists(&tmp) {
                return Err(io::Error::other("删不掉上次留下的临时目录"));
            }
        }
        ensure_private(&tmp)?;
        Ok(path::realpath(&tmp))
    }

    /// 会话 `id` 已经准备好的独立临时目录（核对过归属、权限且不是符号链接；评审的准备好以后改成 0500，review.rs 的 `Desk::prepare`）
    pub fn existing_tmp(&self, id: &str) -> Option<String> {
        if !id_ok(id) {
            return None;
        }
        let root = self.tmp_root_dir();
        if !path::isdir(&root) {
            return None;
        }
        let tmp = path::join(&path::realpath(&root), &format!("{id}.tmp"));
        let m = std::fs::symlink_metadata(&tmp).ok()?;
        // SAFETY: geteuid 没有参数、不会失败
        if m.file_type().is_symlink()
            || !m.is_dir()
            || m.uid() != unsafe { libc::geteuid() }
            || !matches!(m.mode() & 0o777, 0o700 | 0o500)
        {
            return None;
        }
        Some(tmp)
    }

    fn drop_tmp_root(&self) {
        let tr = self.tmp_root_dir();
        if tr != self.dir() {
            let _ = std::fs::remove_dir(&tr);
            let real = path::realpath(&tr);
            if real != tr && real != self.dir() {
                let _ = std::fs::remove_dir(&real);
            }
        }
    }

    pub fn sock_path(&self, id: &str) -> String {
        path::join(&self.sock_dir(), &sock_name(id))
    }

    /// 同一个会话另一个 socket（`<编号>.<ext>`，和 `sock_path` 在同一个目录：评审的 Claude Code 来领话的那个）
    pub fn side_sock(&self, id: &str, ext: &str) -> String {
        path::join(&self.sock_dir(), &format!("{id}.{ext}"))
    }

    pub fn meta_path(&self, id: &str) -> String {
        path::join(&self.dir(), &format!("{id}.json"))
    }

    fn mod_path(&self, id: &str) -> String {
        path::join(&self.dir(), &format!("{id}.mod"))
    }

    /// socket 放在短的目录里时，那个目录空了就删掉（还有别的会话的 socket 时删不掉，不算错）
    fn drop_sock_dir(&self) {
        let sd = self.sock_dir();
        if sd != self.dir() {
            let _ = std::fs::remove_dir(&sd);
        }
    }

    /// 接收进程开 socket。放在短的目录里时，那个目录可能刚被收场的别的会话删掉（空了就删）：再建一次
    pub fn listen(&self, id: &str) -> io::Result<std::os::unix::net::UnixListener> {
        use crate::cmd::remote::local::listen;
        let sd = self.sock_dir();
        listen(&sd, &sock_name(id)).or_else(|_| ensure_private(&sd).and_then(|()| listen(&sd, &sock_name(id))))
    }

    /// 删掉一个会话留下的（socket、mod、临时目录、接收进程写的别的 `<编号>.…`）。说明最后删：它不在了就是都收拾完了
    pub fn remove(&self, id: &str) {
        self.remove_tmp(id);
        self.remove_files(id);
    }

    /// 只删它的临时目录
    pub fn remove_tmp(&self, id: &str) {
        drop_tmp(&path::join(&self.tmp_root_dir(), &format!("{id}.tmp")));
        self.drop_tmp_root();
    }

    /// 同上，留着临时目录（里面可能是一整份项目，删起来慢：`sweep_tmp` 删）
    fn remove_files(&self, id: &str) {
        let _ = std::fs::remove_file(self.sock_path(id));
        let _ = std::fs::remove_file(self.side_sock(id, "job"));
        let (d, meta) = (self.dir(), self.meta_path(id));
        for n in fs::listdir_sorted(&d).unwrap_or_default() {
            let p = path::join(&d, &n);
            if id_of(&n) == Some(id) && p != meta {
                let _ = if path::isdir(&p) && !path::islink(&p) { fs::rmtree(&p) } else { std::fs::remove_file(&p) };
            }
        }
        self.drop_sock_dir();
        let _ = std::fs::remove_file(meta);
    }

    /// 准备好一个会话的 mod，核对 claude 这个程序加载得了它。Err 是给人看的原因（一点东西都不留下）
    pub fn open(&self, claude: &str) -> Result<Opened, String> {
        let o = self.reserve()?;
        let ready =
            self.unpack(&o.dir).map_err(|e| format!("放不了 mod：{}", os_error_text(&e))).and_then(|()| self.check(claude, &o.dir));
        if let Err(why) = ready {
            self.remove(&o.id);
            return Err(why);
        }
        Ok(o)
    }

    /// 只要接收进程、不带 mod 的会话（Codex、agy 的：它们经钩子找接收进程）：编号、socket 订好，`dir` 是空的
    pub fn open_bare(&self) -> Result<Opened, String> {
        let o = self.reserve()?;
        Ok(Opened { dir: String::new(), ..o })
    }

    /// 订一个编号：目录建好、收拾了不在了的，socket 的路径放得下。`dir` 是这个会话的 mod 该放在哪（还没放）
    fn reserve(&self) -> Result<Opened, String> {
        let d = self.ensure_dir().map_err(|e| format!("用不了 {}：{}", self.dir(), os_error_text(&e)))?;
        self.sweep();
        let sd = self.sock_dir();
        if sd != d {
            ensure_private(&sd).map_err(|e| format!("用不了 {sd}：{}", os_error_text(&e)))?;
        }
        let taken = |id: &str| [self.meta_path(id), self.mod_path(id), self.sock_path(id)].iter().any(|p| path::lexists(p));
        let mut id = rand::token_hex(4);
        while taken(&id) {
            id = rand::token_hex(4);
        }
        let sock = self.sock_path(&id);
        if sock.len() >= SOCK_MAX {
            self.drop_sock_dir();
            return Err(format!("socket 的路径太长（{} 个字节，最多 {}）：{sock}", sock.len(), SOCK_MAX - 1));
        }
        let dir = self.mod_path(&id);
        Ok(Opened { id, dir, sock })
    }

    /// 起接收进程（辅助程序自己的子命令：argv 不带程序名），等它写好说明（听着了）。没起来时把 id 的东西收拾掉，Err 是原因
    pub fn start(&self, id: &str, argv: &[&str]) -> Result<(), String> {
        let r = self.spawn(id, argv);
        if r.is_err() {
            self.remove(id);
        }
        r
    }

    fn spawn(&self, id: &str, argv: &[&str]) -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| format!("找不到辅助程序：{}", os_error_text(&e)))?;
        let mut full = vec![exe.to_string_lossy().into_owned()];
        full.extend(argv.iter().map(|a| a.to_string()));
        let cmd = proc::Cmd::new(full).stdin(In::Null).stdout(Out::Null).stderr(Out::Null).new_session();
        let mut child = cmd.spawn().map_err(|_| "起不了接收进程".to_string())?;
        let (until, meta) = (monotonic() + READY_WAIT, self.meta_path(id));
        loop {
            if path::exists(&meta) {
                proc::forget(child);
                return Ok(());
            }
            if let Ok(Some(_)) = child.try_wait() {
                return Err("接收进程没起来（socket 建不了？）".to_string());
            }
            if monotonic() > until {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!("接收进程 {READY_WAIT:.0} 秒没有准备好"));
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }

    /// 把这一种 mod 放进 dir（不是 `open` 订的那一份：评审的 Claude Code 用的 `<编号>.rmod`），核对 claude 加载得了它。Err 是原因
    pub fn place(&self, dir: &str, claude: &str) -> Result<(), String> {
        self.unpack(dir).map_err(|e| format!("放不了 mod：{}", os_error_text(&e)))?;
        self.check(claude, dir)
    }

    /// 把 mod 放进 m（新建的，700；文件 600）
    fn unpack(&self, m: &str) -> io::Result<()> {
        let _ = fs::rmtree(m);
        fs::makedirs_mode(m, 0o700)?;
        for (rel, text) in self.files {
            let p = path::join(m, rel);
            fs::makedirs_mode(&path::dirname(&p), 0o700)?;
            fs::put(&p, text.as_bytes(), 0o600)?;
        }
        Ok(())
    }

    /// 这一份 mod 的指纹（核对的结果按它记）
    fn mod_hash(&self) -> String {
        let mut all = Vec::new();
        for (name, text) in self.files {
            all.extend_from_slice(name.as_bytes());
            all.push(0);
            all.extend_from_slice(text.as_bytes());
            all.push(0);
        }
        hash::sha256_hex(&all)[..16].to_string()
    }

    /// 核对这一版 Claude Code 加载得了 m 里的 mod；Err 是原因。结果按 Claude Code 的程序文件（解开链接以后的路径、大小、修改时间）和
    /// mod 的指纹记下（Claude Code 更新了、mod 改了才再核对一次）。核对时用一个临时的家目录和配置目录（validate 会往配置目录里写），只带
    /// PATH 这几个变量（账号的、继承来的凭证都不带），不联网。超时、起不来的不记
    fn check(&self, claude: &str, m: &str) -> Result<(), String> {
        let real = path::realpath(claude);
        let st = std::fs::metadata(&real).map_err(|e| format!("找不到 Claude Code（{claude}）：{}", os_error_text(&e)))?;
        let key = format!("{real}|{}|{}|{}", st.len(), st.mtime(), self.mod_hash());
        let d = self.dir();
        let file = path::join(&d, "checked.json");
        let known = fs::load_quiet(&file).and_then(|v| v.as_dict()).unwrap_or_default();
        if let Some(why) = known.str(&key) {
            return if why.is_empty() { Ok(()) } else { Err(why.to_string()) };
        }
        let home = path::join(&d, &format!(".check-{}", std::process::id()));
        let _ = fs::rmtree(&home);
        fs::makedirs_mode(&home, 0o700).map_err(|e| format!("建不了临时目录：{}", os_error_text(&e)))?;
        let mut env: Vec<(String, String)> = vec![
            ("HOME".into(), home.clone()),
            ("CLAUDE_CONFIG_DIR".into(), path::join(&home, ".claude")),
            ("DISABLE_AUTOUPDATER".into(), "1".into()),
            ("CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC".into(), "1".into()),
        ];
        for k in ["PATH", "LANG", "LC_ALL", "TMPDIR", "USER", "LOGNAME"] {
            if let Some(v) = proc::getenv(k) {
                env.push((k.into(), v));
            }
        }
        let r = proc::Cmd::new([claude, "plugin", "validate", m])
            .env(env)
            .stdin(In::Null)
            .capture()
            .stderr(Out::ToStdout)
            .timeout(CHECK_WAIT)
            .run();
        let _ = fs::rmtree(&home);
        let done = match r {
            Ok(done) => done,
            Err(proc::ProcError::Timeout { .. }) => {
                return Err(format!(
                    "核对 Claude Code 能不能加载 mod 超时了（claude plugin validate 过了 {CHECK_WAIT:.0} 秒没有结果）"
                ))
            }
            Err(_) => return Err("没能运行 claude plugin validate".to_string()),
        };
        let why = verdict(done.rc, &done.out(), self.hooks);
        // 记下（新的在后，最多 CHECKED_MAX 条）
        let keep = Dict::new();
        let items = known.items();
        for (k, v) in items.iter().skip((items.len() + 1).saturating_sub(CHECKED_MAX)) {
            keep.set(k.clone(), v.clone());
        }
        keep.set(key, why.as_str());
        let _ = fs::save_json(&file, &V::Dict(keep), Some(0o600), false);
        if why.is_empty() {
            Ok(())
        } else {
            Err(why)
        }
    }

    /// 收拾不在了的：接收进程不在了的会话留下的文件（被强行结束时它来不及删）、没有说明的（起接收进程之前就出了错；刚建的不动，
    /// 可能是别的会话正在准备）。会话启动的路上跑，临时目录不在这里删
    pub fn sweep(&self) {
        let d = self.dir();
        let Ok(names) = fs::listdir_sorted(&d) else { return };
        for n in &names {
            if let Some(id) = id_of(n) {
                let meta = self.meta_path(id);
                let gone =
                    if path::lexists(&meta) { !meta_at(&meta).is_some_and(|m| running(&m)) } else { older(&path::join(&d, n), 60) };
                if gone {
                    self.remove_files(id);
                }
            } else if let Some(pid) = n.strip_prefix(".check-") {
                if !pid.parse::<i32>().is_ok_and(alive) {
                    let _ = fs::rmtree(&path::join(&d, n));
                }
            }
        }
        // 放在短的目录里的 socket：说明没了的
        let sd = self.sock_dir();
        if sd != d {
            for n in fs::listdir_sorted(&sd).unwrap_or_default() {
                let Some(id) = n.strip_suffix(".sock").filter(|id| id_ok(id)) else { continue };
                let p = path::join(&sd, &n);
                if !path::lexists(&self.meta_path(id)) && older(&p, 60) {
                    let _ = std::fs::remove_file(&p);
                }
            }
            self.drop_sock_dir();
        }
    }

    /// 收拾不在了的会话留下的临时目录（接收进程在后台做：里面可能是一整份项目）
    pub fn sweep_tmp(&self) {
        let tr = self.tmp_root_dir();
        for n in fs::listdir_sorted(&tr).unwrap_or_default() {
            let Some(id) = n.strip_suffix(".tmp").filter(|id| id_ok(id)) else { continue };
            let (p, meta) = (path::join(&tr, &n), self.meta_path(id));
            let gone = if path::lexists(&meta) { !meta_at(&meta).is_some_and(|m| running(&m)) } else { older(&p, 60) };
            if gone {
                drop_tmp(&p);
            }
        }
        self.drop_tmp_root();
    }

    /// 一个会话的说明（接收进程写的）；没有是 None
    pub fn meta(&self, id: &str) -> Option<Dict> {
        id_ok(id).then(|| meta_at(&self.meta_path(id))).flatten()
    }

    /// 现在开着的会话的说明（接收进程还在的），先开始的在前
    pub fn live(&self) -> Vec<Dict> {
        let d = self.dir();
        let Ok(names) = fs::listdir_sorted(&d) else { return Vec::new() };
        let mut out: Vec<Dict> = names
            .iter()
            .filter(|n| n.strip_suffix(".json").is_some_and(id_ok))
            .filter_map(|n| meta_at(&path::join(&d, n)).filter(|m| m.str("id").is_some_and(|id| n.starts_with(&*id))))
            .filter(running)
            .collect();
        let since = |m: &Dict| m.get("since").and_then(|v| v.as_num()).unwrap_or(0.0);
        out.sort_by(|a, b| since(a).total_cmp(&since(b)));
        out
    }
}

/// 会话的编号：8 位十六进制
pub fn id_ok(id: &str) -> bool {
    id.len() == 8 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// `<编号>.…` 是哪个会话的
fn id_of(name: &str) -> Option<&str> {
    name.split_once('.').map(|(id, _)| id).filter(|id| id_ok(id))
}

fn sock_name(id: &str) -> String {
    format!("{id}.sock")
}

fn meta_at(p: &str) -> Option<Dict> {
    fs::load_quiet(p).and_then(|v| v.as_dict())
}

/// 说明里的接收进程还在
fn running(m: &Dict) -> bool {
    m.get("pid").and_then(|v| v.as_int()).and_then(|p| i32::try_from(p).ok()).is_some_and(alive)
}

/// p 最后改动是 secs 秒以前
fn older(p: &str, secs: u64) -> bool {
    let at = std::fs::symlink_metadata(p).and_then(|m| m.modified()).ok();
    at.and_then(|t| std::time::SystemTime::now().duration_since(t).ok()).is_some_and(|a| a.as_secs() > secs)
}

/// 进程还在
pub fn alive(pid: i32) -> bool {
    // SAFETY: 只是问一下这个进程在不在
    pid > 1 && unsafe { libc::kill(pid, 0) } == 0
}

/// d 建好：700、是自己的、不是链接
pub fn ensure_private(d: &str) -> io::Result<()> {
    fs::makedirs_mode(d, 0o700)?;
    let m = std::fs::symlink_metadata(d)?;
    // SAFETY: geteuid 没有参数、不会失败
    if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } {
        return Err(io::Error::other(format!("{d} 不是自己的目录")));
    }
    if m.mode() & 0o777 != 0o700 {
        fs::chmod(d, 0o700)?;
    }
    Ok(())
}

/// 删掉一个临时目录：经目录的 fd 一层层往下删（评审写得了里面：换进去的链接只删它自己，不跟），只读的、打不开的文件夹先放开（有的依赖
/// 这样放，评审的那一份它自己是 0500）
fn drop_tmp(p: &str) {
    let up = crate::py::dirfd::Dir::open(&path::dirname(p));
    if let (Ok(up), Ok(name)) = (up, crate::py::dirfd::cstr(path::basename(p).as_bytes())) {
        let _ = up.remove(&name);
    }
}

/// 临时根目录放在哪：macOS 是 `short_base`；Linux 是 ~/.cache（`XDG_RUNTIME_DIR` 是内存盘，放不下一份项目）
#[cfg(target_os = "macos")]
fn tmp_base() -> Option<String> {
    short_base()
}

#[cfg(not(target_os = "macos"))]
fn tmp_base() -> Option<String> {
    let full = |k: &str| proc::getenv(k).filter(|s| s.starts_with('/'));
    full("XDG_CACHE_HOME").or_else(|| full("HOME").map(|h| path::join(&h, ".cache")))
}

/// macOS：系统给这个用户的临时目录（confstr：不看 TMPDIR，cca 起的各个进程都一样）
#[cfg(target_os = "macos")]
fn short_base() -> Option<String> {
    let mut buf = vec![0u8; 1024];
    // SAFETY: buf 可写、长度照实给；confstr 写进去的是以 NUL 结尾的字符串，返回要的长度（连 NUL）
    let n = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, buf.as_mut_ptr().cast(), buf.len()) };
    if n == 0 || n > buf.len() {
        return None;
    }
    buf.truncate(n - 1);
    String::from_utf8(buf).ok().filter(|s| s.starts_with('/'))
}

/// Linux：XDG_RUNTIME_DIR（登录会话给的，只有自己能进）
#[cfg(not(target_os = "macos"))]
fn short_base() -> Option<String> {
    proc::getenv("XDG_RUNTIME_DIR").filter(|s| s.starts_with('/'))
}

/// `claude plugin validate` 的结果：空的是加载得了，不然是原因。它把认出来的钩子写成一行（长了折成几行，接着的行以逗号连着）：
/// `❯ ./register.tsx hooks: session.start, turn.complete`
fn verdict(rc: i32, text: &str, need: &[&str]) -> String {
    let mut raw = String::new();
    let mut more = false;
    for l in text.lines() {
        if more {
            let t = l.trim();
            if t.is_empty() || t.starts_with('•') || t.starts_with('❯') {
                break;
            }
            raw.push(' ');
            raw.push_str(t);
        } else if let Some((_, h)) = l.split_once("register.").and_then(|(_, rest)| rest.split_once(" hooks:")) {
            raw.push_str(h.trim());
        } else {
            continue;
        }
        more = raw.ends_with(',');
        if !more {
            break;
        }
    }
    let hooks: Vec<&str> = raw.split(',').map(str::trim).filter(|s| !s.is_empty()).collect();
    // 带条件的写成 ui.render{…}：只看事件名
    let has = |h: &str| hooks.iter().any(|x| x.split(['{', '(', ' ']).next() == Some(h));
    let missing: Vec<&str> = need.iter().copied().filter(|h| !has(h)).collect();
    match (rc, missing.is_empty()) {
        (0, true) => String::new(),
        (0, false) if hooks.is_empty() => {
            "这一版 Claude Code 不支持 mod（claude plugin validate 没有认出 cca 的 mod 挂的钩子）".to_string()
        }
        (0, false) => format!("这一版 Claude Code 不认 cca 的 mod 要挂的这几个钩子：{}", missing.join("、")),
        _ => format!("这一版 Claude Code 加载不了 cca 的 mod（claude plugin validate 退出码 {rc}）"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict;

    /// claude plugin validate 说的：退出码、认出来的钩子（折成几行的、带条件的）
    #[test]
    fn what_validate_said() {
        let need = &["session.start", "turn.complete", "ui.render"];
        let ok = "Validating hooks: /x/hooks.json\n\n  ❯ ./register.tsx hooks: session.start, turn.complete,\n      \
                  ui.render{component=AbovePrompt} (default matcher key: plugin)\n  ❯ ./register.tsx calls: $.http.fetch\n";
        assert_eq!(verdict(0, ok, need), "");
        assert!(verdict(1, ok, need).contains("退出码 1"));
        assert!(verdict(0, "✔ Validation passed\n", need).contains("不支持 mod"));
        assert!(verdict(0, "  ❯ ./register.tsx hooks: session.start\n", need).ends_with("：turn.complete、ui.render"));
    }

    /// 放在临时目录里（名字写成完整路径：测试的 ~/.cca 不存在，也写不了）
    fn area() -> (fs::TempDir, Area) {
        let t = fs::TempDir::new().unwrap();
        let name: &'static str = Box::leak(path::join(&t.path, "mods").into_boxed_str());
        let a = Area { name, files: &[("a/b.json", "{}"), ("c.tsx", "x")], hooks: &["turn.complete"] };
        assert_eq!(a.ensure_dir().unwrap(), name);
        (t, a)
    }

    fn names(a: &Area) -> Vec<String> {
        fs::listdir_sorted(&a.dir()).unwrap()
    }

    /// 不在了的接收进程留下的都删掉（链接只删链接）；还在的、刚建的不动
    #[test]
    fn leftovers_are_swept() {
        let (_t, a) = area();
        let d = a.dir();
        let keep = path::join(&d, "keep");
        fs::makedirs(&keep).unwrap();
        fs::put(&path::join(&keep, "f"), b"1", 0o600).unwrap();
        let make = |id: &str, pid: Option<i64>| {
            for dir in ["mod", "agy"] {
                fs::makedirs_mode(&path::join(&d, &format!("{id}.{dir}")), 0o700).unwrap();
            }
            std::os::unix::fs::symlink(&keep, path::join_all(&[&d, &format!("{id}.agy"), "link"])).unwrap();
            fs::put(&path::join(&d, &format!("{id}.err")), b"x", 0o600).unwrap();
            if let Some(pid) = pid {
                let m = dict! { "id" => id, "pid" => pid, "since" => 1.0 };
                fs::save_json(&a.meta_path(id), &V::Dict(m), Some(0o600), false).unwrap();
            }
        };
        make("aaaaaaaa", Some(std::process::id() as i64));
        make("bbbbbbbb", Some(i32::MAX as i64));
        make("cccccccc", None);
        make("dddddddd", None);
        let old = std::time::SystemTime::now() - std::time::Duration::from_secs(120);
        for ext in ["agy", "err", "mod"] {
            std::fs::File::open(path::join(&d, &format!("dddddddd.{ext}"))).unwrap().set_modified(old).unwrap();
        }
        fs::makedirs(&path::join(&d, &format!(".check-{}", i32::MAX))).unwrap();
        fs::put(&path::join(&d, "checked.json"), b"{}", 0o600).unwrap();
        a.sweep();
        let want =
            ["aaaaaaaa.agy", "aaaaaaaa.err", "aaaaaaaa.json", "aaaaaaaa.mod", "cccccccc.agy", "cccccccc.err", "cccccccc.mod"];
        assert_eq!(names(&a), want.iter().copied().chain(["checked.json", "keep"]).collect::<Vec<_>>());
        assert!(path::isfile(&path::join(&keep, "f")));
        assert_eq!(a.live().iter().map(|m| m.str("id").unwrap().to_string()).collect::<Vec<_>>(), ["aaaaaaaa"]);
        assert!(a.meta("bbbbbbbb").is_none() && a.meta("../x").is_none() && a.meta("aaaaaaaa").is_some());
    }

    /// 准备一份：放好 mod、核对一次记下来；核对不过的说清楚、什么都不留下，Claude Code 换了（文件变了）再核对
    #[test]
    fn opened_and_checked_once() {
        let (t, a) = area();
        let (claude, log) = (path::join(&t.path, "claude"), path::join(&t.path, "log"));
        let script = |hooks: &str| format!("#!/bin/sh\necho \"$*|$HOME\" >> {log}\necho '  ❯ ./register.tsx hooks: {hooks}'\n");
        fs::put(&claude, script("turn.complete").as_bytes(), 0o755).unwrap();
        let o = a.open(&claude).unwrap();
        assert!(id_ok(&o.id) && o.dir == a.mod_path(&o.id) && o.sock == a.sock_path(&o.id));
        assert_eq!(std::fs::read_to_string(path::join(&o.dir, "a/b.json")).unwrap(), "{}");
        assert_eq!(
            (fs::mode_of(&o.dir).unwrap() & 0o777, fs::mode_of(&path::join(&o.dir, "c.tsx")).unwrap() & 0o777),
            (0o700, 0o600)
        );
        a.open(&claude).unwrap();
        let said = std::fs::read_to_string(&log).unwrap();
        assert_eq!(said.lines().count(), 1, "同一个程序只核对一次：{said}");
        assert!(said.starts_with(&format!("plugin validate {}|{}", o.dir, a.dir())), "家目录是临时的：{said}");
        for n in names(&a).into_iter().filter(|n| n.ends_with(".mod")) {
            let _ = fs::rmtree(&path::join(&a.dir(), &n));
        }
        fs::put(&claude, script("session.start, x").as_bytes(), 0o755).unwrap();
        for _ in 0..2 {
            assert!(a.open(&claude).unwrap_err().ends_with("：turn.complete"));
        }
        assert_eq!(std::fs::read_to_string(&log).unwrap().lines().count(), 2, "没过的也记下");
        assert_eq!(names(&a), ["checked.json"]);
        assert!(a.open("/no/such/claude").unwrap_err().starts_with("找不到 Claude Code"));
    }
}
