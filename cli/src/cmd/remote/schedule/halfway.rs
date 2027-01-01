//! 合并写进你的文件夹（branch.rs 的 `bring`）：写不成的先知道，写到一半停下的退回去。
//!
//! git 写到有一个写不进去的（文件夹是只读的、文件锁着、磁盘满了、仓库配的过滤程序没跑成）就停在那里，前面写好的不退：留着的话看上去像是你改的，再合并就说你
//! 改过、还没提交；写了一半的那个更糟，一提交后半截就没了。所以写以前在一边（[`NEST`] 下面，和你的文件夹同一个盘）照样写一份（[`Aside::of`]）：写不成的
//! 这时候就知道了，你的文件夹还没动过。原来的也留一份（硬链接，不占地方），真停在半路上的照它放回去（[`Aside::back`]）。
//!
//! 退的时候只动 git 写的：和一边那份一样的才算，动手前再看一眼。git 写着的这一会儿你改过的不碰，说是哪个。
//!
//! 开始写了就做到底：Ctrl-C、关掉终端都先收着，也到不了 git（`bring`）。断电、被强行结束了的没有人退：开始写以前记一笔（[`Aside::begin`]），下一次
//! 合并、删掉改动以前先照它退回去（[`mend`]）。

use super::branch::{differ, git, git_with, hide, line, lock_of, long_apart, unhide, why, writable, LONG, NEST};
use crate::cmd::settings::home_tilde;
use crate::dict;
use crate::py::fs::{chmod, fsync, load_quiet};
use crate::py::obj::{str_list, Dict, V};
use crate::py::{json, path};
use std::collections::{BTreeMap, HashSet};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::fs::MetadataExt;

/// 开始写以前记的那一笔，在一边的文件夹里。它在，就是写到一半
const BEGUN: &str = "begun";
/// 你让 git 别看哪些文件的两种办法（`git update-index --…`）
const BLIND: [&str; 2] = ["assume-unchanged", "skip-worktree"];

/// 一个地方现在有什么。文件夹：谁能看、能写；文件（链接也算）：是哪一个、多大、什么时候改的，换过、改过都认得出来
#[derive(Clone, Copy, Debug, PartialEq)]
enum Spot {
    Nothing,
    Folder(u32),
    File(u64, u64, (i64, i64)),
}

impl Spot {
    /// 没有动过（文件夹还是文件夹就算）
    fn same(&self, now: &Spot) -> bool {
        self == now || matches!((self, now), (Spot::Folder(_), Spot::Folder(_)))
    }

    /// 记在 [`BEGUN`] 里的样子
    fn nums(&self) -> Vec<V> {
        match *self {
            Spot::Nothing => Vec::new(),
            Spot::Folder(mode) => vec![mode.into()],
            Spot::File(id, size, (sec, nsec)) => [id as i64, size as i64, sec, nsec].map(V::from).to_vec(),
        }
    }

    fn read(nums: &V) -> Option<Spot> {
        let nums: Vec<i64> = nums.as_list()?.items().iter().map(V::as_int).collect::<Option<_>>()?;
        match nums[..] {
            [] => Some(Spot::Nothing),
            [mode] => Some(Spot::Folder(mode as u32)),
            [id, size, sec, nsec] => Some(Spot::File(id as u64, size as u64, (sec, nsec))),
            _ => None,
        }
    }
}

fn spot(at: &str) -> Spot {
    match std::fs::symlink_metadata(at) {
        Ok(m) if m.is_dir() => Spot::Folder(m.mode() & 0o7777),
        Ok(m) => Spot::File(m.ino(), m.len(), (m.mtime(), m.mtime_nsec())),
        Err(_) => Spot::Nothing,
    }
}

pub struct Aside {
    repo: String,
    /// 在一边的文件夹：`new` 里是要写成的，`old` 里是原来的
    dir: String,
    /// 写以前你在哪个提交上、要写成哪个提交里的样子
    head: String,
    made: String,
    /// 合并要写的文件、它们在的文件夹：写以前有什么
    was: BTreeMap<String, Spot>,
    /// 里面你那边没有提交过的（只差大小写的，macOS 上看着也有）
    fresh: HashSet<String>,
    /// 你改过、还没提交的（暂存了的也是）。你删掉了、没暂存的不算：git 照样写一个出来，退的时候要去掉
    yours: HashSet<String>,
    /// 你让 git 别看的（[`BLIND`]，一样一份）
    blind: [HashSet<String>; 2],
}

/// 在一边的文件夹在哪
fn aside_of(repo: &str) -> String {
    path::join_all(&[repo, NEST, ".merge"])
}

impl Aside {
    /// what：要写的是哪两边的差别（给 `git diff` 的）；made：要写成哪个提交里的样子；head：你现在在哪个提交上。没写成的是 Err，你的文件夹没动过
    pub fn of(repo: &str, what: &str, made: &str, head: &str) -> Result<Aside, String> {
        let some = |how: &[&str]| differ(repo, how).ok_or("没能读出要写哪些文件");
        let (files, gone) = (some(&[what])?, some(&["--diff-filter=D", what])?);
        let dir = aside_of(repo);
        // 以前留下的。删不掉的不能接着用：里面的会当成你原来的
        if !wipe(&dir) {
            return Err(format!("删不掉 {}", home_tilde(&dir)));
        }
        let mut out = Aside {
            repo: repo.to_string(),
            dir,
            head: head.to_string(),
            made: made.to_string(),
            was: BTreeMap::new(),
            fresh: some(&["--diff-filter=A", "HEAD", made])?,
            yours: HashSet::new(),
            blind: [HashSet::new(), HashSet::new()],
        };
        if !hide(repo) {
            return Err(format!("写不了仓库里的 {NEST}"));
        }
        out.write(made, &files, &gone)?;
        // 一边写好了再看你那边现在是什么样：要下载大文件的，写那一份可能有几分钟
        let all = files.iter().flat_map(|f| f.match_indices('/').map(|(end, _)| &f[..end]).chain([f.as_str()]));
        out.was = all.map(|p| (p.to_string(), spot(&out.at(p)))).collect();
        let edited = some(&["--ignore-submodules=all"])?;
        out.yours = edited.into_iter().filter(|p| out.was.get(p) != Some(&Spot::Nothing)).collect();
        out.yours.extend(some(&["--cached", "HEAD"])?);
        out.see_blind()?;
        for (p, _) in out.was.iter().filter(|(p, s)| matches!(s, Spot::File(..)) && !out.fresh.contains(*p)) {
            match out.keep(p, &out.at(p), &out.aside("old", p)) {
                Err(e) if e.kind() != ErrorKind::AlreadyExists => return Err(format!("{p}：{e}")),
                _ => {} // 有了的：只差大小写的两个名字，是同一个文件
            }
        }
        Ok(out)
    }

    fn at(&self, p: &str) -> String {
        path::join(&self.repo, p)
    }

    fn aside(&self, which: &str, p: &str) -> String {
        path::join_all(&[&self.dir, which, p])
    }

    /// 在一边写好 made 里的这几个（files，gone 是它里面没有了的）：借一份临时的暂存区，你的不碰。就在你的文件夹里跑，仓库配的过滤程序写的可能是
    /// `./tools/…`；规矩（换行、过滤）也改了的照新的（git 2.41 起；以前的照你现在的）
    fn write(&self, made: &str, files: &HashSet<String>, gone: &HashSet<String>) -> Result<(), String> {
        let (index, new) = (path::join(&self.dir, "index"), path::join(&self.dir, "new"));
        std::fs::create_dir_all(&new).map_err(|e| e.to_string())?;
        let mut env = vec![("GIT_INDEX_FILE", index.as_str())];
        if files.iter().any(|f| path::basename(f) == ".gitattributes") {
            env.push(("GIT_ATTR_SOURCE", made));
        }
        let run = |args: &[&str]| match git_with(&self.repo, args, &env, LONG) {
            Some(r) if r.ok() => Ok(()),
            Some(r) => Err(format!("git：{}", why(&r))),
            None => Err("太久没写完".to_string()),
        };
        run(&["read-tree", "--no-sparse-checkout", made])?;
        let to = format!("--prefix={new}/");
        // 名字不是 UTF-8 的（Linux 上的老文件）这里叫不出来：不留，照样合并
        let some = files.difference(gone).map(String::as_str).filter(|f| !f.contains(char::REPLACEMENT_CHARACTER));
        let some: Vec<&str> = some.collect();
        some.chunks(200).try_for_each(|some| run(&[&["checkout-index", "--quiet", "--force", &to, "--"], some].concat()))
    }

    /// 要写的里面哪些是你让 git 别看的：`ls-files -v` 里字母是小写的、是 S 的
    fn see_blind(&mut self) -> Result<(), String> {
        let said = git(&self.repo, &["ls-files", "-v", "-z"], LONG).filter(|r| r.ok()).ok_or("没能读出你让 git 别看哪些文件")?;
        for (tag, p) in said.out.split('\0').filter_map(|l| l.split_once(' ')) {
            if matches!(self.was.get(p), Some(Spot::File(..))) {
                let is = [tag.chars().all(|c| c.is_ascii_lowercase()), tag.eq_ignore_ascii_case("s")];
                self.blind.iter_mut().zip(is).filter(|(_, is)| *is).for_each(|(some, _)| {
                    some.insert(p.to_string());
                });
            }
        }
        Ok(())
    }

    /// 把 from 在 to 也放一份（p 是哪个文件）。你让 git 别看的，它照文件的时间认你改过没有，多一个、少一个硬链接时间就变了：照抄
    fn keep(&self, p: &str, from: &str, to: &str) -> std::io::Result<()> {
        keep(from, to, !self.unseen(p))
    }

    /// 是不是要写的
    pub fn has(&self, p: &str) -> bool {
        self.was.contains_key(p)
    }

    /// 你让 git 别看它（`git status` 里没有，改过也不说）
    pub fn unseen(&self, p: &str) -> bool {
        self.blind.iter().any(|some| some.contains(p))
    }

    /// 要开始写了：记一笔，到了存储里才算
    pub fn begin(&self) -> std::io::Result<()> {
        let list = |some: &HashSet<String>| V::from(str_list(some));
        let doc = dict! {
            "head" => self.head.as_str(), "made" => self.made.as_str(), "fresh" => list(&self.fresh), "yours" => list(&self.yours),
            "blind" => self.blind.iter().map(list).collect::<Vec<V>>(),
            "was" => Dict::from_pairs(self.was.iter().map(|(p, s)| (p.as_str(), s.nums())))
        };
        let mut f = std::fs::File::create(path::join(&self.dir, BEGUN))?;
        f.write_all(json::dumps(&V::Dict(doc), json::LINE).as_bytes())?;
        fsync(&f)
    }

    /// 照那一笔接着（断电时那一笔都没写完的是 None：还没开始写）
    fn left(repo: &str) -> Option<Aside> {
        let dir = aside_of(repo);
        let doc = load_quiet(&path::join(&dir, BEGUN))?.as_dict()?;
        let set = |v: V| Some(v.as_list()?.strs().iter().map(|s| s.to_string()).collect::<HashSet<String>>());
        let blind: Vec<HashSet<String>> = doc.list("blind")?.items().into_iter().map(set).collect::<Option<_>>()?;
        let was = doc.dict("was")?.items();
        Some(Aside {
            repo: repo.to_string(),
            dir,
            head: doc.str("head")?.to_string(),
            made: doc.str("made")?.to_string(),
            was: was.iter().map(|(p, s)| Some((p.to_string(), Spot::read(s)?))).collect::<Option<_>>()?,
            fresh: set(doc.get("fresh")?)?,
            yours: set(doc.get("yours")?)?,
            blind: blind.try_into().ok()?,
        })
    }

    /// 写了一半的退回去。said：git 停下时说的（被结束掉了的没有）。返回：写过没有，没能退回去的
    pub fn back(&self, said: Option<&str>) -> (bool, Vec<String>) {
        let all = || self.was.iter().filter(|(p, _)| !self.yours.contains(*p));
        // 文件都写好了、最后记成新提交那一步没成的：暂存区也已经是新的了
        let cached = |than: &str| differ(&self.repo, &["--cached", than]);
        let staged = match (cached("HEAD"), cached(&self.made)) {
            (Some(moved), Some(not)) => all().map(|(p, _)| p).filter(|p| moved.contains(*p) && !not.contains(*p)).collect(),
            _ => Vec::new(),
        };
        if staged.is_empty() && all().all(|(p, was)| was.same(&spot(&self.at(p)))) {
            return (false, Vec::new());
        }
        // 倒过来：里面的在前。文件夹空了才去得掉
        for (p, was) in all().rev() {
            let (at, now) = (self.at(p), spot(&self.at(p)));
            let _ = match now {
                _ if was.same(&now) => continue,
                Spot::Folder(_) => std::fs::remove_dir(at),
                Spot::File(..) if self.wrote(p, said) && spot(&at) == now => std::fs::remove_file(at),
                _ => continue,
            };
        }
        let mut left = Vec::new();
        for (p, was) in all() {
            let (at, old, now) = (self.at(p), self.aside("old", p), spot(&self.at(p)));
            let done = match *was {
                _ if was.same(&now) => true,
                Spot::Nothing => false,              // 去不掉，或者你已经改过了
                _ if self.fresh.contains(p) => true, // 只差大小写的那一个另外放回去
                Spot::Folder(mode) => now == Spot::Nothing && std::fs::create_dir(&at).and_then(|()| chmod(&at, mode)).is_ok(),
                Spot::File(..) if now == Spot::Nothing => self.keep(p, &old, &at).is_ok(),
                Spot::File(..) => alike(&old, &at, false), // 你自己已经退回来了的
            };
            if !done {
                left.push(p.clone());
            }
        }
        if !self.index_back(&staged) {
            left.push("暂存区".to_string());
        }
        (true, left)
    }

    /// 暂存区也照原来的。你让 git 别看的，退回来的是另一份，记着的时间对不上了，标记也可能没了：不改过来，你以后换分支时它当你改过
    fn index_back(&self, staged: &[&String]) -> bool {
        let run = |how: &[&str], files: Vec<&str>| {
            files.chunks(200).all(|some| long_apart(&self.repo, &[how, &["--"], some].concat()).is_ok())
        };
        let named: Vec<String> = staged.iter().map(|p| format!(":(top,literal){p}")).collect();
        let reset = run(&["reset", "--quiet", "HEAD"], named.iter().map(String::as_str).collect());
        if self.blind.iter().all(HashSet::is_empty) {
            return reset;
        }
        let mark = |how: &str| {
            let one = |(flag, files): (&&str, &HashSet<String>)| {
                run(&["update-index", &format!("--{how}{flag}")], files.iter().map(String::as_str).collect())
            };
            BLIND.iter().zip(&self.blind).map(one).filter(|ok| !ok).count() == 0
        };
        let off = mark("no-");
        let _ = long_apart(&self.repo, &["update-index", "-q", "--refresh"]); // 你另外改着的，它说一声、算没成
        mark("") && off && reset
    }

    /// 现在这个文件是 git 写的：和在一边写好的一样；git 说没写成的那一个，是它的前半截也算。在的文件夹都要是真的文件夹
    fn wrote(&self, p: &str, said: Option<&str>) -> bool {
        let real = p.match_indices('/').all(|(end, _)| matches!(spot(&self.at(&p[..end])), Spot::Folder(_)));
        real && alike(&self.aside("new", p), &self.at(p), said.is_none_or(|s| s.contains(p)))
    }
}

impl Drop for Aside {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(path::join(&self.dir, BEGUN)); // 先去掉它：剩下的删到一半又断了，不当还没写完
        wipe(&self.dir);
        unhide(&self.repo);
    }
}

/// 上一次合并写到一半就断了的（断电、被强行结束），写了的先退回去。没能都退回去的、还退不了的说一声。你后来又提交过的不动，那一笔不要了
pub fn mend(repo: &str) -> Result<(), String> {
    if repo.is_empty() || !path::exists(&path::join(&aside_of(repo), BEGUN)) {
        return Ok(());
    }
    let cut = format!("上一次合并写到一半断了（断电，或者被强行结束了），{}", home_tilde(repo));
    let (Some(head), Some(lock)) = (line(repo, &["rev-parse", "HEAD"]), lock_of(repo)) else {
        return Err(format!("{cut} 现在又读不了：过一会儿再来"));
    };
    if path::lexists(&lock) {
        return Err(format!("{cut} 里写了的还没退回去：留着 {}。没有 git 在跑的话删掉它，再来一次", home_tilde(&lock)));
    }
    match Aside::left(repo).filter(|was| was.head == head).map(|was| was.back(None).1) {
        Some(left) if !left.is_empty() => Err(format!("{cut} 里 {}，再来一次", stuck(&left, repo))),
        _ => Ok(()),
    }
}

/// 没能退回去的怎么说
pub fn stuck(left: &[String], repo: &str) -> String {
    let more = if left.len() > 1 { format!(" 等 {} 处", left.len()) } else { " ".into() };
    format!("{}{more}没能退回原来的样子：git -C {} status 看一眼", left[0], home_tilde(repo))
}

/// 删干净了（里面有只读的文件夹也删，是别处的链接只去掉链接）
fn wipe(dir: &str) -> bool {
    if path::isdir(dir) && !path::islink(dir) {
        writable(dir);
        let _ = std::fs::remove_dir_all(dir);
    } else {
        let _ = std::fs::remove_file(dir);
    }
    !path::lexists(dir)
}

/// 把 from 在 to 也放一份：硬链接（link）；不要的、连不了的（exFAT、锁着的文件）照抄一份。to 那里已经有东西的不盖
fn keep(from: &str, to: &str, link: bool) -> std::io::Result<()> {
    std::fs::create_dir_all(path::dirname(to))?;
    if link && std::fs::hard_link(from, to).is_ok() {
        return Ok(());
    }
    if let Ok(link) = std::fs::read_link(from) {
        return std::os::unix::fs::symlink(link, to);
    }
    let mut from = std::fs::File::open(from)?;
    let had = from.metadata()?;
    let mut to = std::fs::File::create_new(to)?;
    std::io::copy(&mut from, &mut to)?;
    // 谁能看、什么时候改的也照旧；有的盘记不了，不算没成
    let _ = to.set_permissions(had.permissions());
    let _ = had.modified().and_then(|at| to.set_times(std::fs::FileTimes::new().set_modified(at)));
    fsync(&to) // 断电以后还要照它放回去：不能只到一半
}

/// 两个地方的文件一样（链接看它指到哪）；half：now 只是 whole 的前半截也算
fn alike(whole: &str, now: &str, half: bool) -> bool {
    match (std::fs::read_link(whole), std::fs::read_link(now)) {
        (Ok(a), Ok(b)) => a == b,
        (Err(_), Err(_)) => begins(whole, now, half).unwrap_or(false),
        _ => false,
    }
}

/// 两个文件一样；half：now 只是 whole 的前半截也算
fn begins(whole: &str, now: &str, half: bool) -> std::io::Result<bool> {
    let (mut whole, mut now) = (std::fs::File::open(whole)?, std::fs::File::open(now)?);
    let (size, had) = (whole.metadata()?.len(), now.metadata()?.len());
    if had > size || had < size && !half {
        return Ok(false);
    }
    let (mut a, mut b) = (vec![0u8; 1 << 16], vec![0u8; 1 << 16]);
    loop {
        let n = now.read(&mut b)?;
        if n == 0 {
            return Ok(true);
        }
        whole.read_exact(&mut a[..n])?;
        if a[..n] != b[..n] {
            return Ok(false);
        }
    }
}
