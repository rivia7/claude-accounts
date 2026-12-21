//! 给评审用的项目副本（docs/dev/review.md「副本」）：`<编号>.tmp/work`，每次评审前和项目现在的样子对齐。评审在里面编译、跑测试、试改，
//! 动不了用户的项目。
//!
//! - git 的项目：没被忽略的文件一个个对齐（没提交的、没跟踪的都算）；忽略的（依赖、构建结果）放进去以后，项目里的变了才再对齐，评审
//!   自己编出来的留着下次接着用；别的 worktree 不放。副本的 `.git` 是合成的：对象借用项目的，只抄 HEAD、索引、引用，配置只留几项
//!   （项目自己的配置里可能有带密码的地址、会运行程序的项）；里面另外的仓库只放文件，不放它的 `.git`
//! - 不是 git 的：整个放进去，多出来的去掉
//! - 复制用克隆（APFS：不占地方）；克隆不了的才照着抄，抄的有上限。文件数、时间也有上限：放不下就没有副本，评审只能读。iCloud 上还没
//!   下载的不碰（一读就开始下载）
//! - 副本里总有一个评审写不了的 `.git`（不是 git 的项目、没有副本时是空的）：Codex 自己在这个文件夹里运行 git，不在沙箱里，不能让评审放
//!   一份能运行程序的配置
//! - 评审写得了副本：它可能把里面的文件夹换成指到别处的链接。所以往副本里写、删都经目录的 fd 一层层往下走，链接一律不跟；也不在副本里
//!   运行 git
//! - 读项目也一样经 fd 走、不跟链接：项目里的链接可能指到评审不许读的地方（放登录凭证的），顺着它抄进副本，评审就读得到了。链接放进去的
//!   还是链接，评审顺着它去读照样归它的沙箱管。放登录凭证的地方在项目里面的（dotfiles 的仓库）整个不放（guard.rs 的 `credentials_in`）

use super::diff::{git, SKIP_DIRS};
use crate::core::base::CCA_HOME;
use crate::py::dirfd::{cstr, is_dir, is_file, is_link, ok, perm, Dir};
use crate::py::proc::getenv;
use crate::py::time::monotonic;
use crate::py::{hash, path};
use std::collections::{BTreeSet, HashMap};
use std::ffi::{CStr, CString};
use std::io;
use std::os::fd::AsRawFd;
use std::sync::atomic::{AtomicBool, Ordering};

/// 一次对齐的上限
#[derive(Clone, Copy)]
struct Limits {
    /// 文件数（连同忽略的）
    files: usize,
    /// 克隆不了、要照着抄的一共多少字节
    bytes: u64,
    /// 多久（秒）
    secs: f64,
}

const LIMITS: Limits = Limits { files: 250_000, bytes: 1 << 30, secs: 60.0 };
/// 让 git 列一次文件最多等多久（秒）
const GIT_WAIT: f64 = 20.0;
/// 忽略的文件夹：里面不超过这么多个文件的每次都对齐，更多的照 `stamp` 看变没变
const SMALL: usize = 2_000;
/// 看一个文件夹变没变：往下看几层、最多看多少项
const STAMP_DEPTH: usize = 3;
const STAMP_MAX: usize = 5_000;
/// 忽略的里面先放的（没有它们测试跑不起来）。要和项目里的一模一样；别的（构建结果）评审自己编出来的不去掉
const DEPS: &[&str] = &["node_modules", ".venv", "venv", "vendor", "Pods"];
/// 项目的 git 配置里留下的几项（值里只许有字母、数字、. _ -）
const GIT_CONFIG: &[&str] = &[
    "core.repositoryformatversion",
    "core.filemode",
    "core.ignorecase",
    "core.precomposeunicode",
    "core.symlinks",
    "core.autocrlf",
    "core.eol",
    "core.safecrlf",
    "core.sparsecheckout",
    "core.sparsecheckoutcone",
    "extensions.objectformat",
    "extensions.refstorage",
];
/// macOS 的 `clonefileat`：源是链接时克隆链接自己
#[cfg(target_os = "macos")]
const CLONE_NOFOLLOW: u32 = 1;

const STOPPED: &str = "停下了";

pub struct Copy {
    /// 副本放在哪（已经有的空文件夹）
    to: String,
    /// 现在里面是哪个项目的，还没有是空的
    from: String,
    limits: Limits,
    /// 放不了的项目和原因：这个会话里不再试
    failed: HashMap<String, String>,
    /// 忽略的文件夹放进去时的样子（大的才记）
    dirs: HashMap<Vec<u8>, String>,
    /// 放不下的忽略的文件、文件夹：这个会话里不再试
    skip: BTreeSet<Vec<u8>>,
    /// 放不下、没放进去的
    pub left_out: Vec<String>,
}

impl Copy {
    pub fn new(to: &str) -> Copy {
        Copy {
            to: to.to_string(),
            from: String::new(),
            limits: LIMITS,
            failed: HashMap::new(),
            dirs: HashMap::new(),
            skip: BTreeSet::new(),
            left_out: Vec::new(),
        }
    }

    /// 把副本对齐成 root 现在的样子。Err：这个项目没有副本（原因）
    pub fn sync(&mut self, root: &str, stop: &AtomicBool) -> Result<(), String> {
        if let Some(why) = self.failed.get(root) {
            return Err(why.clone());
        }
        let mut room =
            Room { files: self.limits.files, bytes: self.limits.bytes, until: monotonic() + self.limits.secs, stop, seen: 0 };
        // 放不了的原因，和这个会话里还试不试：放不下、不许放的不再试；读写的时候出的错（权限、盘满了这些）下次再试
        let done = match fit(root, &self.to) {
            Err(why) => Err((why, true)),
            Ok(()) => self.align(root, &mut room).map_err(|e| (why(&e), e.raw_os_error().is_none())),
        };
        match done {
            Ok(left) => {
                self.left_out = left;
                Ok(())
            }
            // 不要了：放了一半的留着，下次接着对齐
            Err((why, _)) if stop.load(Ordering::Relaxed) => Err(why),
            Err((why, again)) => {
                // 放了一半的不给它用
                self.clear();
                if again {
                    self.failed.insert(root.to_string(), why.clone());
                }
                Err(why)
            }
        }
    }

    /// 清空（文件夹和空的 `.git` 留着）
    fn clear(&mut self) {
        (self.from, self.dirs) = (String::new(), HashMap::new());
        if let Ok(top) = Dir::open(&self.to) {
            for n in top.names().unwrap_or_default() {
                let _ = top.remove(&n);
            }
            let _ = top.enter(c".git");
        }
    }

    fn align(&mut self, root: &str, room: &mut Room) -> io::Result<Vec<String>> {
        let top = Dir::open(&self.to)?;
        if self.from != root {
            (self.dirs, self.skip) = (HashMap::new(), BTreeSet::new());
            self.from = root.to_string();
        }
        let (mut src, off) = Source::open(root)?;
        if src.top.stat(c".git").is_none() {
            top.remove(c".git")?;
            top.enter(c".git")?;
            tree(&src.top, &[], &off, &top, room, Extra::Built)?;
            return Ok(Vec::new());
        }
        synthetic_git(root, &top, room)?;
        let mut walk = Walk { top: &top, stack: Vec::new() };
        let mut have = BTreeSet::new();
        for rel in list(root, &["ls-files", "-z", "-c", "-o", "--exclude-standard"])? {
            // 没跟踪的、里面另外的仓库写成 `文件夹/`
            let rel = rel.strip_suffix(b"/").map(<[u8]>::to_vec).unwrap_or(rel);
            // 删掉了的、在链接后面的、放凭证的没有
            let Some((from, name, st)) = src.at(&rel, &off)? else { continue };
            if is_dir(&st) {
                // 子模块、里面另外的仓库：整个放。别的 worktree 不放
                let Ok(sub) = from.sub(&name) else { continue };
                if linked_worktree_at(&sub) {
                    continue;
                }
                let (dir, name) = walk.at(&rel)?;
                tree(&sub, &rel, &off, &dir.enter(&name)?, room, Extra::None)?;
            } else {
                let (dir, _) = walk.at(&rel)?;
                put(from, &name, &st, dir, room)?;
            }
            have.insert(rel);
        }
        let left = self.ignored(root, &mut src, &off, &mut walk, &mut have, room)?;
        // 多出来的：项目里删掉了的、评审自己建的。项目忽略的那些（它编出来的）留着
        let up: BTreeSet<Vec<u8>> = have.iter().flat_map(|p| parents(p)).collect();
        let mut more = Vec::new();
        extras(&top, &[], &have, &up, &mut more)?;
        let keep = check_ignored(root, &more);
        for rel in more.iter().filter(|r| !keep.contains(*r)) {
            let (dir, name) = walk.at(rel.strip_suffix(b"/").unwrap_or(rel))?;
            dir.remove(&name)?;
        }
        Ok(left)
    }

    /// 忽略的（依赖、构建结果、.env 这些）。放不下的不算错：返回没放进去的
    fn ignored(
        &mut self,
        root: &str,
        src: &mut Source,
        off: &[Vec<u8>],
        walk: &mut Walk,
        have: &mut BTreeSet<Vec<u8>>,
        room: &mut Room,
    ) -> io::Result<Vec<String>> {
        let mut all: Vec<Vec<u8>> =
            list(root, &["ls-files", "-z", "-o", "-i", "--exclude-standard", "--directory"])?.into_iter().collect();
        let dep = |r: &[u8]| DEPS.iter().any(|d| d.as_bytes() == r.rsplit(|b| *b == b'/').next().unwrap_or_default());
        // 先单个的文件，再依赖，最后别的文件夹
        all.sort_by_key(|r| r.strip_suffix(b"/").map_or(0, |d| if dep(d) { 1 } else { 2 }));
        let (mut left, mut dirs) = (Vec::new(), HashMap::new());
        for rel in all {
            let rel = rel.strip_suffix(b"/").map(<[u8]>::to_vec).unwrap_or(rel);
            let Some((from, name, st)) = src.at(&rel, off)? else { continue };
            let sub = match is_dir(&st).then(|| from.sub(&name)) {
                Some(Ok(d)) if !linked_worktree_at(&d) => Some(d),
                Some(_) => continue,
                None => None,
            };
            let shown = String::from_utf8_lossy(&rel).into_owned();
            if self.skip.contains(&rel) {
                left.push(shown);
                continue;
            }
            let (dir, n) = walk.at(&rel)?;
            let before = (room.seen, room.bytes);
            let done = match &sub {
                Some(d) => {
                    let now = stamp(d);
                    if self.dirs.get(&rel) == Some(&now) && dir.sub(&n).is_ok() {
                        dirs.insert(rel.clone(), now);
                        have.insert(rel);
                        continue;
                    }
                    let extra = if dep(&rel) { Extra::None } else { Extra::All };
                    let r = dir.enter(&n).and_then(|into| tree(d, &rel, off, &into, room, extra));
                    if r.is_ok() && room.seen - before.0 > SMALL {
                        dirs.insert(rel.clone(), now);
                    }
                    r
                }
                None => put(from, &name, &st, dir, room),
            };
            match done {
                Ok(()) => {
                    have.insert(rel);
                }
                Err(_) if room.stop.load(Ordering::Relaxed) => return Err(io::Error::other(STOPPED)),
                Err(_) => {
                    let _ = dir.remove(&n);
                    (room.seen, room.bytes) = before;
                    left.push(shown);
                    self.skip.insert(rel);
                }
            }
        }
        self.dirs = dirs;
        Ok(left)
    }
}

/// 这个文件夹能不能整个放进副本：家目录、装着 ~/.cca 的、在放登录凭证的地方里面的、副本自己在里面的不行
fn fit(root: &str, to: &str) -> Result<(), String> {
    let real = path::realpath(root);
    let inside = |p: &str, of: &str| p == of || p.starts_with(&format!("{}/", of.trim_end_matches('/')));
    let cca = path::realpath(&CCA_HOME);
    let home = getenv("HOME").map(|h| path::realpath(&h)).unwrap_or_default();
    if (!home.is_empty() && inside(&home, &real)) || inside(&cca, &real) || inside(&real, &cca) {
        return Err("这个文件夹里有你的家目录或者 cca 自己的文件".into());
    }
    if crate::cmd::guard::in_credentials(&real) {
        return Err("这个文件夹在放登录凭证的地方里面".into());
    }
    if inside(to, &real) {
        return Err("副本会放在这个文件夹自己里面".into());
    }
    Ok(())
}

/// 给人看的原因
fn why(e: &io::Error) -> String {
    match e.raw_os_error() {
        Some(_) => format!("放不了副本：{}", crate::py::fail::os_error_text(e)),
        None => e.to_string(),
    }
}

/// 还能放多少
struct Room<'a> {
    files: usize,
    bytes: u64,
    until: f64,
    stop: &'a AtomicBool,
    /// 看过多少个文件了
    seen: usize,
}

impl Room<'_> {
    fn file(&mut self) -> io::Result<()> {
        self.seen += 1;
        if self.seen > self.files {
            return Err(io::Error::other(format!("文件太多（超过 {} 个）", self.files)));
        }
        if self.seen % 64 == 1 {
            if self.stop.load(Ordering::Relaxed) {
                return Err(io::Error::other(STOPPED));
            }
            if monotonic() > self.until {
                return Err(io::Error::other("放进副本太慢了"));
            }
        }
        Ok(())
    }

    fn copied(&mut self, bytes: u64) -> io::Result<()> {
        self.bytes = self.bytes.checked_sub(bytes).ok_or_else(|| io::Error::other("文件太大，这个盘又不能克隆"))?;
        Ok(())
    }
}

/// 照着从前到后的路径往下走：刚走过的文件夹开着，下一个在同一处时不用从头开
struct Walk<'a> {
    top: &'a Dir,
    stack: Vec<(Vec<u8>, Dir)>,
}

impl Walk<'_> {
    /// rel 所在的文件夹（没有就建）和它自己的名字
    fn at(&mut self, rel: &[u8]) -> io::Result<(&Dir, CString)> {
        let mut parts: Vec<&[u8]> = rel.split(|b| *b == b'/').collect();
        if parts.iter().any(|p| matches!(*p, b"" | b"." | b"..") || p.eq_ignore_ascii_case(b".git")) {
            return Err(io::Error::other("git 给的路径不对"));
        }
        let name = cstr(parts.pop().unwrap_or_default())?;
        let same = self.stack.iter().zip(&parts).take_while(|((n, _), p)| n.as_slice() == **p).count();
        self.stack.truncate(same);
        for p in &parts[same..] {
            let dir = self.stack.last().map_or(self.top, |(_, d)| d);
            let next = dir.enter(&cstr(p)?)?;
            self.stack.push((p.to_vec(), next));
        }
        Ok((self.stack.last().map_or(self.top, |(_, d)| d), name))
    }
}

/// 项目那一边：一样经 fd 一层层往下走，刚走过的文件夹开着
struct Source {
    top: Dir,
    stack: Vec<(Vec<u8>, Dir)>,
}

impl Source {
    /// 项目的根目录（解开链接以后的那个：fit 核对的也是它），和里面不放的（从它算起）
    fn open(root: &str) -> io::Result<(Source, Vec<Vec<u8>>)> {
        let real = path::realpath(root);
        let off = crate::cmd::guard::credentials_in(&real).into_iter().map(String::into_bytes).collect();
        Ok((Source { top: Dir::open(&real)?, stack: Vec::new() }, off))
    }

    /// rel 所在的文件夹、它自己的名字和样子（是链接的说链接自己）。不放的、上面哪一层是链接（不是文件夹）或者没有了：None
    fn at(&mut self, rel: &[u8], off: &[Vec<u8>]) -> io::Result<Option<(&Dir, CString, libc::stat)>> {
        let mut parts: Vec<&[u8]> = rel.split(|b| *b == b'/').collect();
        if parts.iter().any(|p| matches!(*p, b"" | b"." | b"..")) {
            return Err(io::Error::other("git 给的路径不对"));
        }
        if blocked(off, rel) {
            return Ok(None);
        }
        let name = cstr(parts.pop().unwrap_or_default())?;
        let same = self.stack.iter().zip(&parts).take_while(|((n, _), p)| n.as_slice() == **p).count();
        self.stack.truncate(same);
        for p in &parts[same..] {
            let dir = self.stack.last().map_or(&self.top, |(_, d)| d);
            let Ok(next) = dir.sub(&cstr(p)?) else { return Ok(None) };
            self.stack.push((p.to_vec(), next));
        }
        let dir = self.stack.last().map_or(&self.top, |(_, d)| d);
        Ok(dir.stat(&name).map(|st| (dir, name, st)))
    }
}

/// rel（从项目的根目录算起）是不放的，或者在不放的里面
fn blocked(off: &[Vec<u8>], rel: &[u8]) -> bool {
    off.iter().any(|o| rel.starts_with(o) && matches!(rel.get(o.len()), None | Some(b'/')))
}

/// rel 下面的 name
fn join_rel(rel: &[u8], name: &[u8]) -> Vec<u8> {
    if rel.is_empty() {
        name.to_vec()
    } else {
        [rel, b"/", name].concat()
    }
}

/// 这个文件夹是别的 worktree（diff.rs 的 `linked_worktree`，经 fd 看）
fn linked_worktree_at(d: &Dir) -> bool {
    let small = d.stat(c".git").is_some_and(|st| is_file(&st) && st.st_size < 8192);
    let mut text = String::new();
    small
        && d.read(c".git").is_ok_and(|f| io::Read::read_to_string(&mut io::Read::take(f, 8192), &mut text).is_ok())
        && text.starts_with("gitdir:")
        && text.contains("/worktrees/")
}

/// 一样的普通文件（大小、修改时间、权限）：不用再放
fn same(a: &libc::stat, o: &libc::stat) -> bool {
    is_file(o) && perm(o) == perm(a) && o.st_size == a.st_size && (o.st_mtime, o.st_mtime_nsec) == (a.st_mtime, a.st_mtime_nsec)
}

/// 一个文件或者链接（from 里面的 name）放进 into，名字一样；已经一样的不动。读不了的、刚删掉的就没有它
fn put(from: &Dir, name: &CStr, st: &libc::stat, into: &Dir, room: &mut Room) -> io::Result<()> {
    room.file()?;
    if is_link(st) {
        let Some(target) = from.link_of(name) else { return into.remove(name) };
        if into.link_of(name).as_ref() == Some(&target) {
            return Ok(());
        }
        into.remove(name)?;
        let t = cstr(&target)?;
        // SAFETY: fd 开着，两个字符串都以 0 结尾
        return ok(unsafe { libc::symlinkat(t.as_ptr(), into.fd(), name.as_ptr()) }).map(drop);
    }
    if into.stat(name).is_some_and(|o| same(st, &o)) {
        return Ok(());
    }
    into.remove(name)?;
    if !is_file(st) || in_cloud(st) {
        return Ok(()); // 管道、socket 这些；没下载的
    }
    if !clone_to(from, name, into) {
        let Ok(mut r) = from.read(name) else { return Ok(()) };
        room.copied(st.st_size as u64)?;
        let mut w = into.create(name, perm(st))?;
        io::copy(&mut r, &mut w)?;
        // SAFETY: w 开着；建的时候的权限受 umask 影响，照原来的改一次
        unsafe { libc::fchmod(w.as_raw_fd(), perm(st) as libc::mode_t) };
    }
    // 修改时间照原来的：编译工具照它看要不要重编，下次也照它看变没变
    let omit = libc::timespec { tv_sec: 0, tv_nsec: libc::UTIME_OMIT };
    let at = [omit, libc::timespec { tv_sec: st.st_mtime as _, tv_nsec: st.st_mtime_nsec as _ }];
    // SAFETY: fd 开着，name 以 0 结尾，两个时间
    ok(unsafe { libc::utimensat(into.fd(), name.as_ptr(), at.as_ptr(), libc::AT_SYMLINK_NOFOLLOW) }).map(drop)
}

/// 克隆（APFS：和原来的共用内容，改了哪一块才另外存）；这个盘不行、不是同一个盘是 false
#[cfg(target_os = "macos")]
fn clone_to(from: &Dir, name: &CStr, into: &Dir) -> bool {
    // SAFETY: 两个 fd 开着，名字以 0 结尾
    unsafe { libc::clonefileat(from.fd(), name.as_ptr(), into.fd(), name.as_ptr(), CLONE_NOFOLLOW) == 0 }
}

/// Linux 上 `io::copy` 自己就用 `copy_file_range`（btrfs、xfs 上是克隆）
#[cfg(not(target_os = "macos"))]
fn clone_to(_: &Dir, _: &CStr, _: &Dir) -> bool {
    false
}

/// 内容还在 iCloud 上、这里只有个名字的：一读就开始下载
#[cfg(target_os = "macos")]
fn in_cloud(st: &libc::stat) -> bool {
    /// sys/stat.h 的 SF_DATALESS
    const DATALESS: u32 = 0x4000_0000;
    st.st_flags & DATALESS != 0
}

#[cfg(not(target_os = "macos"))]
fn in_cloud(_: &libc::stat) -> bool {
    false
}

/// 副本里有、项目里没有的怎么办
#[derive(Clone, Copy, PartialEq)]
enum Extra {
    /// 去掉
    None,
    /// 名字是构建结果、依赖的（评审编出来的）留着，别的去掉
    Built,
    /// 都留着
    All,
}

/// from 这个文件夹整个放进 into（里面别的仓库的 `.git`、别的 worktree、不放的不放）：一样的不动。读不了的文件夹当成空的。
/// rel：from 从项目的根目录算起在哪（照它看 off）
fn tree(from: &Dir, rel: &[u8], off: &[Vec<u8>], into: &Dir, room: &mut Room, extra: Extra) -> io::Result<()> {
    let mut have = BTreeSet::new();
    for name in from.names().unwrap_or_default() {
        if name.as_bytes().eq_ignore_ascii_case(b".git") {
            continue;
        }
        let here = join_rel(rel, name.as_bytes());
        let Some(st) = from.stat(&name).filter(|_| !blocked(off, &here)) else { continue };
        if is_dir(&st) {
            // 刚换成了链接的、读不了的、iCloud 上还没下载的、别的 worktree 不放
            let Ok(sub) = from.sub(&name) else { continue };
            if in_cloud(&st) || linked_worktree_at(&sub) {
                continue;
            }
            tree(&sub, &here, off, &into.enter(&name)?, room, extra)?;
        } else {
            put(from, &name, &st, into, room)?;
        }
        have.insert(name);
    }
    if extra == Extra::All {
        return Ok(());
    }
    for n in into.names()? {
        let built = extra == Extra::Built && SKIP_DIRS.iter().any(|k| k.as_bytes() == n.to_bytes());
        if !have.contains(&n) && !built {
            into.remove(&n)?;
        }
    }
    Ok(())
}

/// 一个文件夹大概的样子（往下几层的名字、大小、修改时间）：装了新的依赖、重新编过的会变
fn stamp(dir: &Dir) -> String {
    /// 看到 n 项了；false：看够了
    fn walk(d: &Dir, rel: &[u8], depth: usize, all: &mut Vec<u8>, n: &mut usize) -> bool {
        let mut kids = d.names().unwrap_or_default();
        kids.sort();
        for k in kids {
            *n += 1;
            if *n > STAMP_MAX {
                return false;
            }
            let Some(st) = d.stat(&k) else { continue };
            let p = join_rel(rel, k.as_bytes());
            all.extend_from_slice(&p);
            all.extend_from_slice(format!("\0{} {} {}\0", st.st_size, st.st_mtime, st.st_mtime_nsec).as_bytes());
            if is_dir(&st) && depth + 1 < STAMP_DEPTH && d.sub(&k).is_ok_and(|s| !walk(&s, &p, depth + 1, all, n)) {
                return false;
            }
        }
        true
    }
    let (mut all, mut n) = (Vec::new(), 0);
    walk(dir, &[], 0, &mut all, &mut n);
    hash::sha256_hex(&all)
}

/// git 列出来的一串路径（从项目的根目录算起）
fn list(root: &str, args: &[&str]) -> io::Result<BTreeSet<Vec<u8>>> {
    match git(root, args, None, GIT_WAIT) {
        Some((0, out)) => Ok(out.split(|b| *b == 0).filter(|p| !p.is_empty()).map(<[u8]>::to_vec).collect()),
        _ => Err(io::Error::other("git 列不出这个项目的文件")),
    }
}

/// 这几个里面项目忽略的（在项目那边问：副本里不运行 git）
fn check_ignored(root: &str, paths: &[Vec<u8>]) -> BTreeSet<Vec<u8>> {
    if paths.is_empty() {
        return BTreeSet::new();
    }
    let input = paths.iter().flat_map(|p| [p.as_slice(), b"\0"].concat()).collect();
    match git(root, &["check-ignore", "-z", "--stdin"], Some(input), GIT_WAIT) {
        Some((0, out)) => out.split(|b| *b == 0).filter(|p| !p.is_empty()).map(<[u8]>::to_vec).collect(),
        _ => BTreeSet::new(),
    }
}

/// a/b/c 上面的：a、a/b
fn parents(p: &[u8]) -> Vec<Vec<u8>> {
    p.iter().enumerate().filter(|(_, b)| **b == b'/').map(|(i, _)| p[..i].to_vec()).collect()
}

/// 副本里有、项目里没有的：只说最上面的一层，文件夹后面带 /
fn extras(dir: &Dir, rel: &[u8], have: &BTreeSet<Vec<u8>>, up: &BTreeSet<Vec<u8>>, out: &mut Vec<Vec<u8>>) -> io::Result<()> {
    for n in dir.names()? {
        let mut p = if rel.is_empty() { Vec::new() } else { [rel, b"/"].concat() };
        p.extend_from_slice(n.to_bytes());
        if have.contains(&p) || p == b".git" {
            continue;
        }
        let folder = dir.stat(&n).is_some_and(|s| is_dir(&s));
        if folder && up.contains(&p) {
            extras(&dir.sub(&n)?, &p, have, up, out)?;
        } else {
            if folder {
                p.push(b'/');
            }
            out.push(p);
        }
    }
    Ok(())
}

/// 副本的 `.git`：每次重新做一份。对象照 alternates 到项目的仓库里找（只读就够了），别的抄过来
fn synthetic_git(root: &str, top: &Dir, room: &mut Room) -> io::Result<()> {
    // 说的是从 root 算起的（`.git`）或者完整的路径
    let at = |flag: &str| {
        let out = git(root, &["rev-parse", flag], None, GIT_WAIT).filter(|(rc, _)| *rc == 0);
        let p =
            out.and_then(|(_, b)| String::from_utf8(b).ok()).map(|s| path::realpath(&path::join(root, s.trim_end_matches('\n'))));
        p.filter(|p| path::isdir(p) && !p.contains('\n')).ok_or_else(|| io::Error::other("git 说不出仓库在哪"))
    };
    let (own, common) = (at("--git-dir")?, at("--git-common-dir")?);
    let (own_d, common_d) = (Dir::open(&own)?, Dir::open(&common)?);
    top.remove(c".git")?;
    let g = top.enter(c".git")?;
    g.enter(c"objects")?.enter(c"info")?.write(c"alternates", format!("{common}/objects\n").as_bytes())?;
    // from 里面的（inside 有的话是它里面的）一个普通文件放进 into
    let mut file = |from: &Dir, inside: Option<&CStr>, name: &CStr, into: &Dir| -> io::Result<()> {
        let sub = match inside.map(|d| from.sub(d)) {
            Some(Ok(d)) => Some(d),
            Some(Err(_)) => return Ok(()),
            None => None,
        };
        let from = sub.as_ref().unwrap_or(from);
        match from.stat(name) {
            Some(st) if is_file(&st) => put(from, name, &st, into, room),
            _ => Ok(()),
        }
    };
    file(&own_d, None, c"HEAD", &g)?;
    file(&own_d, None, c"index", &g)?;
    for n in own_d.names()?.iter().filter(|n| n.as_bytes().starts_with(b"sharedindex.")) {
        file(&own_d, None, n, &g)?;
    }
    file(&common_d, None, c"packed-refs", &g)?;
    file(&common_d, None, c"shallow", &g)?;
    let info = g.enter(c"info")?;
    file(&common_d, Some(c"info"), c"exclude", &info)?;
    file(&common_d, Some(c"info"), c"attributes", &info)?;
    file(&own_d, Some(c"info"), c"sparse-checkout", &info)?;
    for d in [c"refs", c"reftable"] {
        let from = common_d.sub(d);
        if d == c"refs" || from.is_ok() {
            let into = g.enter(d)?;
            if let Ok(from) = from {
                tree(&from, &[], &[], &into, room, Extra::None)?;
            }
        }
    }
    g.write(c"config", git_config(root).as_bytes())
}

/// 副本的 git 配置。checkStat：索引里记的 inode 这些和副本的对不上，只照大小、修改时间看文件变没变
fn git_config(root: &str) -> String {
    let mut core = String::from("[core]\n\tbare = false\n\tcheckStat = minimal\n\ttrustctime = false\n");
    let mut ext = String::new();
    let out = git(root, &["config", "--local", "--list", "-z"], None, GIT_WAIT)
        .filter(|(rc, _)| *rc == 0)
        .map(|r| r.1)
        .unwrap_or_default();
    for (k, v) in String::from_utf8_lossy(&out).split('\0').filter_map(|e| e.split_once('\n')) {
        let plain = v.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        let Some((section, name)) = k.split_once('.').filter(|_| plain && GIT_CONFIG.contains(&k)) else { continue };
        let to = if section == "core" { &mut core } else { &mut ext };
        to.push_str(&format!("\t{name} = {v}\n"));
    }
    if !ext.is_empty() {
        core.push_str("[extensions]\n");
        core.push_str(&ext);
    }
    core
}

#[cfg(test)]
mod tests {
    use super::super::diff::tests::{git as run, repo, Tmp};
    use super::*;
    use crate::py::fs;
    use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};

    fn write(dir: &str, files: &[(&str, &str)]) {
        for (rel, text) in files {
            let p = path::join(dir, rel);
            fs::makedirs(&path::dirname(&p)).unwrap();
            std::fs::write(p, text).unwrap();
        }
    }

    fn read(dir: &str, rel: &str) -> Option<String> {
        std::fs::read_to_string(path::join(dir, rel)).ok()
    }

    /// 一个项目和它的副本放在哪
    fn pair(tmp: &Tmp) -> (String, String) {
        let (from, to) = (path::join(&tmp.0, "项目"), path::join(&tmp.0, "work"));
        std::fs::create_dir(&from).unwrap();
        std::fs::create_dir(&to).unwrap();
        (from, to)
    }

    fn sync(c: &mut Copy, root: &str) -> Result<(), String> {
        c.sync(root, &AtomicBool::new(false))
    }

    /// 副本里的 git：只认这一个仓库的配置
    fn status(to: &str) -> String {
        let (rc, out) = git(to, &["status", "--porcelain=v1", "-uall"], None, 20.0).unwrap();
        assert_eq!(rc, 0);
        String::from_utf8(out).unwrap()
    }

    const IGNORE: &str = "node_modules/\nout/\n.env\n*.log\n";

    /// git 的项目：没提交的、没跟踪的、忽略的都放进去，里面的 git 照样能用；下次对齐时项目里改了、删了的跟着变，评审自己改的代码没有，编出来的
    /// 留着，依赖和项目里的一样
    #[test]
    fn follows_a_git_project() {
        let tmp = Tmp::new("copy-git");
        let (from, to) = pair(&tmp);
        write(&from, &[(".gitignore", IGNORE), ("src/a.rs", "旧的\n"), ("gone.txt", "x\n"), ("中文 名.txt", "y\n")]);
        repo(&from);
        write(&from, &[("src/a.rs", "没提交的\n"), ("new/b.txt", "没跟踪的\n"), (".env", "K=v\n")]);
        write(&from, &[("node_modules/x/i.js", "1\n"), ("out/app.o", "旧的结果\n")]);
        std::fs::set_permissions(path::join(&from, "src/a.rs"), std::fs::Permissions::from_mode(0o755)).unwrap();
        symlink("src/a.rs", path::join(&from, "link")).unwrap();
        let mut c = Copy::new(&to);
        sync(&mut c, &from).unwrap();
        for rel in ["src/a.rs", "new/b.txt", ".env", "中文 名.txt", "node_modules/x/i.js", "out/app.o", "link"] {
            assert_eq!(read(&to, rel), read(&from, rel), "{rel}");
        }
        assert_eq!(std::fs::read_link(path::join(&to, "link")).unwrap().to_str(), Some("src/a.rs"));
        assert_eq!(status(&to), status(&from));
        assert!(status(&to).contains(" M src/a.rs\n"), "{}", status(&to));
        let times = |d: &str| std::fs::metadata(path::join(d, "src/a.rs")).map(|m| (m.mtime(), m.mtime_nsec(), m.mode())).unwrap();
        assert_eq!(times(&to), times(&from));
        // 写副本动不了项目
        write(&to, &[("src/a.rs", "评审试着改的\n"), ("node_modules/x/i.js", "评审改的\n"), ("out/app.o", "评审编的\n")]);
        write(&to, &[("mine.rs", "评审写的\n"), ("new/mine.txt", "x\n"), ("out/mine.o", "评审编的\n"), ("a.log", "x\n")]);
        write(&to, &[("node_modules/mine.js", "x\n"), ("empty/mine/x.txt", "x\n")]);
        assert_eq!(read(&from, "src/a.rs").as_deref(), Some("没提交的\n"));

        std::fs::remove_file(path::join(&from, "gone.txt")).unwrap();
        write(&from, &[("new/c.txt", "后来的\n")]);
        sync(&mut c, &from).unwrap();
        let want = [
            ("src/a.rs", Some("没提交的\n")),
            ("new/c.txt", Some("后来的\n")),
            ("node_modules/x/i.js", Some("1\n")),
            ("out/mine.o", Some("评审编的\n")),
            ("a.log", Some("x\n")),
            ("gone.txt", None),
            ("mine.rs", None),
            ("new/mine.txt", None),
            ("node_modules/mine.js", None),
            ("empty", None),
        ];
        for (rel, text) in want {
            assert_eq!(read(&to, rel).as_deref(), text, "{rel}");
        }
        assert!(!path::lexists(&path::join(&to, "empty")) && c.left_out.is_empty());
        assert_eq!(status(&to), status(&from));
    }

    /// 副本的 .git：提交记录看得到，项目自己配置里的地址、会运行程序的项不带，钩子也没有
    #[test]
    fn its_git_has_no_secrets() {
        let tmp = Tmp::new("copy-config");
        let (from, to) = pair(&tmp);
        write(&from, &[("a.txt", "一\n")]);
        repo(&from);
        for (k, v) in [
            ("remote.origin.url", "https://u:token@example.com/x.git"),
            ("core.fsmonitor", "/tmp/evil"),
            ("core.hooksPath", "/tmp/hooks"),
            ("core.autocrlf", "input"),
        ] {
            run(&from, &["config", k, v]);
        }
        write(&from, &[(".git/hooks/pre-commit", "#!/bin/sh\n"), (".git/info/exclude", "skip.txt\n"), ("skip.txt", "x\n")]);
        let mut c = Copy::new(&to);
        sync(&mut c, &from).unwrap();
        let config = read(&to, ".git/config").unwrap();
        assert!(config.contains("autocrlf = input") && !config.contains("token") && !config.contains("/tmp"), "{config}");
        assert!(!path::lexists(&path::join(&to, ".git/hooks")));
        assert_eq!(status(&to), "", "项目自己的 info/exclude 照样算");
        let log = |d: &str| git(d, &["log", "--format=%H %s"], None, 20.0).unwrap();
        assert!(log(&to) == log(&from) && log(&to).0 == 0);
        // 提交了、换了分支：下次也跟着
        run(&from, &["checkout", "-q", "-b", "feature"]);
        write(&from, &[("a.txt", "二\n")]);
        run(&from, &["commit", "-q", "-am", "第二个"]);
        sync(&mut c, &from).unwrap();
        assert!(log(&to) == log(&from) && status(&to).is_empty());
        assert_eq!(read(&to, ".git/HEAD").as_deref(), Some("ref: refs/heads/feature\n"));
    }

    /// 会话在 worktree 里干活：副本照它放。主检出的副本里没有别的 worktree，里面另外的仓库只有文件
    #[test]
    fn worktrees_and_repos_inside() {
        let tmp = Tmp::new("copy-wt");
        let (from, to) = pair(&tmp);
        write(&from, &[("a.txt", "主\n"), (".gitignore", ".wt/\n")]);
        repo(&from);
        let wt = path::join(&from, ".wt/one");
        run(&from, &["worktree", "add", "-q", "-b", "one", &wt]);
        write(&wt, &[("a.txt", "分支里改的\n")]);
        write(&from, &[("inner/x.txt", "里面的\n")]);
        repo(&path::join(&from, "inner"));
        let mut c = Copy::new(&to);
        sync(&mut c, &from).unwrap();
        assert!(!path::lexists(&path::join(&to, ".wt/one")), "别的 worktree 不放");
        assert_eq!(read(&to, "inner/x.txt").as_deref(), Some("里面的\n"));
        assert!(!path::lexists(&path::join(&to, "inner/.git")));
        // 换到 worktree 里：原来的不留
        sync(&mut c, &wt).unwrap();
        assert_eq!(read(&to, "a.txt").as_deref(), Some("分支里改的\n"));
        assert!(!path::lexists(&path::join(&to, "inner")));
        assert_eq!(status(&to), " M a.txt\n");
    }

    /// 评审把副本里的文件夹换成指到项目的链接：往里写、删都不顺着链接出去
    #[test]
    fn links_it_planted_are_not_followed() {
        let tmp = Tmp::new("copy-links");
        let (from, to) = pair(&tmp);
        write(&from, &[("d/a.txt", "项目的\n"), ("node_modules/b.txt", "依赖\n"), (".gitignore", "node_modules\n")]);
        repo(&from);
        let out = path::join(&tmp.0, "outside");
        write(&out, &[("a.txt", "别处的\n"), ("b.txt", "别处的\n"), ("more.txt", "别处的\n"), ("config", "别处的\n")]);
        let mut c = Copy::new(&to);
        sync(&mut c, &from).unwrap();
        for d in ["d", "node_modules", ".git"] {
            fs::rmtree(&path::join(&to, d)).unwrap();
            symlink(&out, path::join(&to, d)).unwrap();
        }
        symlink(&out, path::join(&to, "extra")).unwrap();
        sync(&mut c, &from).unwrap();
        for n in ["a.txt", "b.txt", "more.txt", "config"] {
            assert_eq!(read(&out, n).as_deref(), Some("别处的\n"), "{n}");
        }
        assert_eq!(fs::listdir_sorted(&out).unwrap().len(), 4);
        assert_eq!(read(&to, "d/a.txt").as_deref(), Some("项目的\n"));
        assert_eq!(read(&to, "node_modules/b.txt").as_deref(), Some("依赖\n"));
        assert!(!path::lexists(&path::join(&to, "extra")) && status(&to).is_empty());
    }

    /// 不是 git 的文件夹：整个放；评审编出来的那几种文件夹留着，别的去掉。副本里的 .git 是空的
    #[test]
    fn a_plain_folder() {
        let tmp = Tmp::new("copy-plain");
        let (from, to) = pair(&tmp);
        write(&from, &[("a.txt", "一\n"), ("sub/b.txt", "二\n")]);
        let mut c = Copy::new(&to);
        sync(&mut c, &from).unwrap();
        write(&to, &[("build/x.o", "编的\n"), ("mine.txt", "x\n"), ("a.txt", "改了\n")]);
        std::fs::remove_file(path::join(&from, "sub/b.txt")).unwrap();
        sync(&mut c, &from).unwrap();
        assert_eq!(read(&to, "a.txt").as_deref(), Some("一\n"));
        assert_eq!(read(&to, "build/x.o").as_deref(), Some("编的\n"));
        assert!(!path::lexists(&path::join(&to, "mine.txt")) && !path::lexists(&path::join(&to, "sub/b.txt")));
        assert!(fs::listdir_sorted(&path::join(&to, ".git")).unwrap().is_empty());
    }

    /// 放不下的：忽略的里面太多的不放、说出来；要紧的放不下就没有副本，也不再试；叫停了的留着下次接着放
    #[test]
    fn over_the_limits() {
        let tmp = Tmp::new("copy-limits");
        let (from, to) = pair(&tmp);
        write(&from, &[(".gitignore", "big/\nsmall/\n"), ("a.txt", "一\n"), ("small/x", "x\n")]);
        repo(&from);
        for i in 0..40 {
            write(&from, &[(&format!("big/{i}"), "x")]);
        }
        let mut c = Copy::new(&to);
        // .git 里也有几个要抄的
        c.limits.files = 30;
        sync(&mut c, &from).unwrap();
        assert_eq!(c.left_out, ["big"]);
        assert!(read(&to, "small/x").is_some() && read(&to, "a.txt").is_some() && !path::lexists(&path::join(&to, "big")));
        sync(&mut c, &from).unwrap();
        assert_eq!(c.left_out, ["big"], "不再试，照样说");

        let mut c = Copy::new(&to);
        c.limits.files = 3;
        assert!(sync(&mut c, &from).unwrap_err().contains("文件太多"));
        assert_eq!(fs::listdir_sorted(&to).unwrap(), [".git"], "放了一半的不给它用");
        c.limits.files = 1_000;
        assert!(sync(&mut c, &from).is_err(), "这个会话里不再试");

        let mut c = Copy::new(&to);
        assert!(c.sync(&from, &AtomicBool::new(true)).is_err());
        sync(&mut c, &from).unwrap();
        assert!(read(&to, "big/7").is_some());
    }

    #[test]
    fn folders_it_must_not_copy() {
        let home = getenv("HOME").unwrap();
        for bad in ["/", &home, &path::dirname(&path::realpath(&home)), &*CCA_HOME] {
            assert!(fit(bad, "/somewhere/work").is_err(), "{bad}");
        }
        assert!(fit("/w", "/w/.cache/x/work").is_err() && fit("/w", "/w2/work").is_ok());
        let tmp = Tmp::new("copy-missing");
        let (from, _) = pair(&tmp);
        let mut c = Copy::new(&path::join(&tmp.0, "没有"));
        assert!(sync(&mut c, &from).unwrap_err().contains("放不了副本"));
    }

    /// 项目里的链接原样放成链接，不顺着去读：没跟踪的、忽略的、忽略的文件夹里面的，链到项目外面的也一样
    #[test]
    fn the_project_s_links_stay_links() {
        let tmp = Tmp::new("copy-src-links");
        let (from, to) = pair(&tmp);
        let out = path::join(&tmp.0, "outside");
        write(&out, &[("secret.txt", "别处的\n")]);
        write(&from, &[(".gitignore", "deps/\nlinked\n"), ("a.txt", "一\n")]);
        repo(&from);
        write(&from, &[("deps/x/i.js", "1\n")]);
        for l in ["linked", "untracked", "deps/out"] {
            symlink(&out, path::join(&from, l)).unwrap();
        }
        let mut c = Copy::new(&to);
        sync(&mut c, &from).unwrap();
        for l in ["linked", "untracked", "deps/out"] {
            assert_eq!(std::fs::read_link(path::join(&to, l)).unwrap().to_str(), Some(out.as_str()), "{l}");
        }
        assert_eq!(read(&to, "deps/x/i.js").as_deref(), Some("1\n"));
    }

    /// 不放的（放登录凭证的地方，从项目的根目录算起）：它自己和里面的都不放，名字只是开头一样的照放
    #[test]
    fn credential_folders_are_not_copied() {
        let off = [b"ssh".to_vec(), b"a/ssh".to_vec()];
        assert!(blocked(&off, b"ssh") && blocked(&off, b"ssh/id") && blocked(&off, b"a/ssh/b"));
        assert!(!blocked(&off, b"sshx") && !blocked(&off, b"a") && !blocked(&off, b"b/ssh"));
        let tmp = Tmp::new("copy-off");
        let (from, to) = pair(&tmp);
        write(&from, &[("ssh/id_x", "钥匙\n"), ("sshx/a", "x\n"), ("a/ssh/b", "y\n"), ("a/c", "z\n")]);
        let (src, into) = (Dir::open(&from).unwrap(), Dir::open(&to).unwrap());
        let stop = AtomicBool::new(false);
        let mut room = Room { files: 100, bytes: 1 << 20, until: monotonic() + 60.0, stop: &stop, seen: 0 };
        tree(&src, b"", &off, &into, &mut room, Extra::All).unwrap();
        assert!(read(&to, "sshx/a").is_some() && read(&to, "a/c").is_some());
        assert!(!path::lexists(&path::join(&to, "ssh")) && !path::lexists(&path::join(&to, "a/ssh")));
    }
}
