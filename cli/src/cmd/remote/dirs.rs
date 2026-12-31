//! 远程启动的授权目录（docs/dev/launch.md「在哪个文件夹里启动」）：模板平常不写文件夹，配对的手机、电脑起会话那时从授权目录里挑一个项目。
//! 授权哪些目录由这台机器的主人定（`cca remote dirs`、Mac 上的 cca App），配对的设备只能在里面挑，加不了、改不了。
//!
//! - 存在 `~/.cca/remote/dirs.json`（600，改之前拿 `Lock`）：`{"v":1,"dirs":["/绝对路径"…]}`
//! - 能挑的（[`check`]）：授权目录本身，和它下面哪一层的文件夹；隐藏的（`.git`、`.claude` 这些）不行，经符号链接跑到外面去的不行
//! - 列给人挑的（[`projects`]）：授权目录本身、它下面一层的文件夹，再往下两层里的 git 仓库（项目分了组放的），近 30 天开过会话的在前。
//!   只在配对的设备问的时候现读：macOS 第一次打开「桌面」「文稿」「下载」、iCloud 云盘、外接的盘里的文件夹会先问用户，没人答就一直等着，
//!   所以每个授权目录各用一个线程，最多等 LIST_WAIT 秒，没读到的只给它本身。别处（给手机的说明、模板的列表）只看它在不在：`stat` 不问
//! - `remote-dirs list`、`add 文件夹`、`rm 文件夹`：bash 的 `cca remote dirs`；`peek`：后台进程起的（launch.rs 的 `serve`），见 [`peek`]

use super::far::clean;
use super::{local, peers};
use crate::cmd::cost::Published;
use crate::cmd::settings::home_tilde;
use crate::core::base::{Lock, HOME};
use crate::dict;
use crate::py::fs;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::time::monotonic;
use crate::py::{die, R};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::mpsc;
use std::time::Duration;

/// 最多授权这么多个
const MAX: usize = 16;
/// 一次最多列这么多个文件夹
const LIST_MAX: usize = 400;
/// 往下看几层：第一层都列，再往下的只列 git 仓库
const DEPTH: usize = 3;
/// 一个授权目录里最多打开这么多个文件夹来看
const VISIT_MAX: usize = 3000;
/// 最多等这么久（秒）：手机、电脑等回话的时间比它长（start.rs 的 ANSWER_WAIT、CcaRemoteKit 的 `RemoteClient.projects`）
const LIST_WAIT: f64 = 8.0;
/// 一个文件夹的路径最多多少字节（LAUNCH 的 `d`）
pub const PATH_MAX: usize = 1024;
/// 不当项目列的（装的依赖、编出来的）
const SKIP: &[&str] = &["node_modules", "__pycache__", "target", "venv"];
/// 不当项目列的：看着是文件夹、其实是一个整体的（macOS 的包）
const PACKAGES: &[&str] = &[".app", ".bundle", ".framework", ".photoslibrary", ".xcodeproj", ".xcworkspace"];
/// 授权的是主目录时：系统的这几个不列；第二组列，不往里看（打开它们 macOS 要先问用户）
const HOME_SYSTEM: &[&str] = &["Applications", "Library", "Movies", "Music", "Pictures", "Public"];
const HOME_ASKS: &[&str] = &["Desktop", "Documents", "Downloads"];

const USAGE: &str = "用法：remote-dirs list | add 文件夹 | rm 文件夹 | peek";

fn file() -> String {
    path::join(&local::dir(), "dirs.json")
}

/// 那个文件现在的样子（变了就是改过）
pub fn stamp() -> peers::Stamp {
    peers::stamp_of(&file())
}

/// 存着的样子对不对：绝对路径、写法是整理过的（没有 `.`、`..`、多余的 `/`），不是根目录，没有看不见的字符
fn root_ok(d: &str) -> bool {
    d.starts_with('/') && d != "/" && d.len() <= PATH_MAX && path::normpath(d) == d && clean(d, usize::MAX) == d
}

/// 授权了的（照加的先后；不在了的也在里面）
pub fn load() -> Vec<String> {
    let list = fs::load_quiet(&file()).and_then(|j| j.as_dict()).and_then(|j| j.list("dirs"));
    let mut out: Vec<String> = Vec::new();
    for v in list.map(|l| l.items()).unwrap_or_default() {
        if let Some(d) = v.as_str().filter(|d| root_ok(d)) {
            if out.len() < MAX && !out.iter().any(|o| *o == *d) {
                out.push(d.to_string());
            }
        }
    }
    out
}

fn save(all: &[String]) -> R<()> {
    local::ensure_dir()?;
    let list: Vec<V> = all.iter().map(|d| V::from(d.as_str())).collect();
    fs::save_json(&file(), &V::Dict(dict! { "v" => 1, "dirs" => list }), Some(0o600), true)?;
    Ok(())
}

/// 现在能挑项目的（文件夹还在的）
pub fn roots() -> Vec<String> {
    load().into_iter().filter(|d| path::isdir(d)).collect()
}

/// 给界面 App 的（`remote-template list --json` 的 `dirs`，PROTOCOL 9.4）
pub fn rows() -> Vec<V> {
    load().iter().map(|d| V::Dict(dict! { "path" => d.as_str(), "exists" => path::isdir(d) })).collect()
}

/// dir 是 root 本身或者在它下面：下面的那一截（自己是空的），没有空的、隐藏的一段（`.`、`..` 也是）；不是的是 None
fn below<'a>(dir: &'a str, root: &str) -> Option<&'a str> {
    let rest = dir.strip_prefix(root)?;
    if rest.is_empty() {
        return Some(rest);
    }
    let rest = rest.strip_prefix('/')?;
    rest.split('/').all(|c| !c.is_empty() && !c.starts_with('.')).then_some(rest)
}

/// 配对的设备挑的文件夹（列给它的那个写法：`~/…`，或者绝对路径）能不能用。Err：`bad_dir`（不在授权目录里）、`no_dir`（没有这个文件夹了）
pub fn check(said: &str) -> Result<String, &'static str> {
    let dir = path::expanduser(said);
    if !root_ok(&dir) {
        return Err("bad_dir");
    }
    let real = path::realpath(&dir);
    // 照写的看一遍，链接都解开了再看一遍
    if !load().iter().any(|r| below(&dir, r).is_some() && below(&real, &path::realpath(r)).is_some()) {
        return Err("bad_dir");
    }
    if path::isdir(&dir) {
        Ok(dir)
    } else {
        Err("no_dir")
    }
}

/// 列给人挑的
#[derive(Debug, Default, PartialEq)]
pub struct Projects {
    /// 授权目录，照加的先后
    pub roots: Vec<String>,
    /// 能挑的文件夹：近 30 天开过会话的在前（最近的在最前面），别的照授权目录的先后、名字排（授权目录本身在它下面那些的前面）
    pub dirs: Vec<String>,
    /// 前面几个是近 30 天开过会话的
    pub recent: usize,
    /// 太多了没列出来的
    pub more: usize,
    /// 有的授权目录没读到（系统在问要不要允许、不让读，或者读得太慢）：只列了它本身
    pub part: bool,
}

impl Projects {
    /// LAUNCHED 里的那几项（server/README.md「启动器」）：路径写成 `~/…`
    pub fn doc(&self) -> Dict {
        let list = |v: &[String]| V::from(v.iter().map(|d| V::from(home_tilde(d))).collect::<Vec<V>>());
        let d = dict! {
            "v" => 1, "ok" => true, "roots" => list(&self.roots), "dirs" => list(&self.dirs), "recent" => self.recent, "more" => self.more
        };
        if self.part {
            d.set("part", true);
        }
        d
    }
}

/// 现在能挑的（一个授权目录都没有是空的）
pub fn projects() -> Projects {
    let roots = roots();
    let found = read_all(&roots, LIST_WAIT);
    sorted(roots, found, &Published::load().folders(), |d| check(d).is_ok(), LIST_MAX)
}

/// 各个授权目录里能挑的（[`inside`]），一个用一个线程，合起来最多等 wait 秒；没读到的是 None。线程里不碰 V、Dict（它们只能在一个线程里用）
fn read_all(roots: &[String], wait: f64) -> Vec<Option<Vec<String>>> {
    let (tx, rx) = mpsc::channel();
    for (i, root) in roots.iter().cloned().enumerate() {
        let tx = tx.clone();
        std::thread::spawn(move || {
            let _ = tx.send((i, inside(&root, &HOME)));
        });
    }
    let end = monotonic() + wait;
    let mut out = vec![None; roots.len()];
    for _ in roots {
        let left = Duration::from_secs_f64((end - monotonic()).max(0.0));
        let Ok((i, dirs)) = rx.recv_timeout(left) else { break };
        out[i] = dirs;
    }
    out
}

/// 一个授权目录下面能挑的（不算它本身）：第一层的文件夹，再往下的只要 git 仓库（仓库里面不再看）。打不开它是 None
fn inside(root: &str, home: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    let mut todo = VecDeque::from([(root.to_string(), 1)]);
    let mut opened = 0;
    while let Some((dir, depth)) = todo.pop_front() {
        opened += 1;
        let Some(subs) = folders(&dir, dir == home) else {
            if depth == 1 {
                return None;
            }
            continue;
        };
        for name in subs {
            let sub = path::join(&dir, &name);
            let repo = path::exists(&path::join(&sub, ".git"));
            let shut = dir == home && HOME_ASKS.contains(&name.as_str());
            if !repo && !shut && depth < DEPTH && opened + todo.len() < VISIT_MAX {
                todo.push_back((sub.clone(), depth + 1));
            }
            if repo || depth == 1 {
                out.push(sub);
            }
        }
    }
    Some(out)
}

/// 一个文件夹下面的文件夹的名字：隐藏的、链接、名字里有看不见的字符的（手机上看到的就不是它了）、不当项目的（SKIP、PACKAGES）不要。
/// 打不开是 None
fn folders(dir: &str, home: bool) -> Option<Vec<String>> {
    let ok = |n: &str| {
        !n.starts_with('.')
            && clean(n, usize::MAX) == n
            && !SKIP.contains(&n)
            && !PACKAGES.iter().any(|p| n.ends_with(p))
            && !(home && HOME_SYSTEM.contains(&n))
            && dir.len() + 1 + n.len() <= PATH_MAX
    };
    let subs = std::fs::read_dir(dir).ok()?.filter_map(|e| {
        let e = e.ok()?;
        e.file_type().ok().filter(|t| t.is_dir())?;
        e.file_name().into_string().ok().filter(|n| ok(n))
    });
    Some(subs.collect())
}

/// 排好、去掉重复的、最多 max 个。found：各个授权目录里读到的；used：近 30 天的会话各在哪个文件夹开的、最后用的时候；ok：能不能挑（[`check`]）。
/// 会话开在没列着的文件夹里、那里也能挑的，把它也列上（大仓库里常用的那个子目录）；不能挑的（隐藏的工作树、已经删了的）算它上面那个项目的
fn sorted(
    roots: Vec<String>,
    found: Vec<Option<Vec<String>>>,
    used: &[(String, f64)],
    ok: impl Fn(&str) -> bool,
    max: usize,
) -> Projects {
    let part = found.iter().any(Option::is_none);
    let mut dirs: Vec<String> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for (root, subs) in roots.iter().zip(found) {
        let mut subs = subs.unwrap_or_default();
        subs.sort_by_cached_key(|d| d.to_lowercase());
        let all = std::iter::once(root.clone()).chain(subs);
        dirs.extend(all.filter(|d| seen.insert(d.clone())));
    }
    let real: Vec<String> = roots.iter().map(|r| path::realpath(r)).collect();
    let mut last: HashMap<String, f64> = HashMap::new();
    for (cwd, at) in used {
        // 会话记的是解开了链接的路径：照授权目录的写法换回来
        let here = |(root, real): (&String, &String)| {
            let rest = [root, real]
                .into_iter()
                .find_map(|r| cwd.strip_prefix(r.as_str()).filter(|x| x.is_empty() || x.starts_with('/')))?;
            Some((root.clone(), format!("{root}{rest}")))
        };
        let Some((_, mut dir)) = roots.iter().zip(&real).filter_map(here).max_by_key(|(root, _)| root.len()) else { continue };
        if !seen.contains(&dir) && ok(&dir) {
            seen.insert(dir.clone());
            dirs.push(dir.clone());
        }
        while !seen.contains(&dir) {
            dir = path::dirname(&dir); // 到授权目录为止：它在 seen 里
        }
        let z = last.entry(dir).or_insert(*at);
        *z = z.max(*at);
    }
    let (mut first, rest): (Vec<String>, Vec<String>) = dirs.into_iter().partition(|d| last.contains_key(d));
    first.sort_by(|a, b| last[b].total_cmp(&last[a]).then_with(|| a.cmp(b)));
    let recent = first.len().min(max);
    first.extend(rest);
    let more = first.len().saturating_sub(max);
    first.truncate(max);
    Projects { roots, dirs: first, recent, more, part }
}

/// 后台进程（launch.rs 的 `serve`）起来时、授权目录改了时在另一个进程里跑一遍：各个授权目录打开一下。macOS 要问用户让不让读的，趁这时人在
/// 电脑前就问——不然头一次问是手机来挑项目的时候，电脑前没有人。问过了的、不用问的一下就完
pub fn peek() {
    for r in roots() {
        let _ = std::fs::read_dir(&r).map(|mut d| d.next().is_some());
    }
}

/// `remote-dirs list | add 文件夹 | rm 文件夹 | peek`
pub fn cmd_remote_dirs(args: &[String]) -> R<()> {
    match args.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
        ["list"] => {
            for d in load() {
                crate::out!("{}{}", home_tilde(&d), if path::isdir(&d) { "" } else { "  （文件夹不在了）" });
            }
            Ok(())
        }
        ["add", dir] => add(dir),
        ["rm", dir] => rm(dir),
        ["peek"] => {
            peek();
            Ok(())
        }
        _ => die(USAGE),
    }
}

/// 命令行里写的：相对当前目录、可以带 ~
fn given(dir: &str) -> R<String> {
    Ok(path::abspath(&path::join(&std::env::current_dir()?.to_string_lossy(), &path::expanduser(dir))))
}

/// `add 文件夹`：要已经在。stdout：加的那个（`~/…`）
fn add(dir: &str) -> R<()> {
    if dir.is_empty() {
        return die(USAGE);
    }
    let dir = given(dir)?;
    if dir == "/" {
        return die("根目录不能当授权目录：写放项目的那个文件夹");
    }
    if !root_ok(&dir) {
        return die("这个文件夹的路径用不了：太长，或者名字里有看不见的字符");
    }
    if !path::isdir(&dir) {
        return die(format!("没有这个文件夹：{dir}"));
    }
    let _lock = Lock::acquire()?;
    let mut all = load();
    if all.contains(&dir) {
        return die(format!("{} 已经是授权目录了", home_tilde(&dir)));
    }
    if all.len() >= MAX {
        return die(format!("授权目录最多 {MAX} 个：先去掉用不着的（cca remote dirs rm 文件夹）"));
    }
    crate::out!("{}", home_tilde(&dir));
    all.push(dir);
    save(&all)
}

/// `rm 文件夹`：stdout 是去掉的那个（`~/…`）
fn rm(dir: &str) -> R<()> {
    let dir = given(dir)?;
    let _lock = Lock::acquire()?;
    let mut all = load();
    let Some(i) = all.iter().position(|d| *d == dir) else {
        return die(format!("授权目录里没有 {}（cca remote dirs 看有哪些）", home_tilde(&dir)));
    };
    crate::out!("{}", home_tilde(&all.remove(i)));
    save(&all)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn only_what_is_below_a_root() {
        assert_eq!(below("/w/a/b", "/w"), Some("a/b"));
        assert_eq!(below("/w", "/w"), Some(""), "授权目录本身");
        for no in ["/www", "/w/.git", "/w/a/.claude/worktrees/x", "/w/../etc", "/w/a//b", "/w/", "/v/w"] {
            assert_eq!(below(no, "/w"), None, "{no}");
        }
        assert_eq!(below("/h/.config/x/a", "/h/.config/x"), Some("a"), "授权的那个自己是隐藏的：主人写明了的");
        for ok in ["/w", "/Users/a b/项目"] {
            assert!(root_ok(ok), "{ok}");
        }
        for no in ["", "/", "w", "~/w", "/w/", "/w/../x", "/w\u{202e}x", "/w\nx", &format!("/{}", "x".repeat(PATH_MAX))] {
            assert!(!root_ok(no), "{no:?}");
        }
    }

    #[test]
    fn what_is_listed_inside() {
        let tmp = fs::TempDir::new().unwrap();
        let root = path::realpath(&tmp.path);
        let mk = |p: &str| fs::makedirs(&path::join(&root, p)).unwrap();
        for p in [
            "one/src",
            "two/.git",
            "two/deep/.git",
            "group/app/.git",
            "group/notes",
            "group/more/lib/.git",
            "group/more/x/y/.git",
            ".hidden/z/.git",
            "node_modules/dep",
            "Foo.xcodeproj",
        ] {
            mk(p);
        }
        std::fs::write(path::join(&root, "file"), "x").unwrap();
        std::os::unix::fs::symlink("/", path::join(&root, "link")).unwrap();
        let rel = |home: &str| {
            let mut v: Vec<String> = inside(&root, home).unwrap().iter().map(|d| d[root.len() + 1..].to_string()).collect();
            v.sort();
            v
        };
        // 第一层都列；再往下只列仓库，仓库里面、第四层起的不看；隐藏的、链接、文件、依赖、macOS 的包不列
        assert_eq!(rel("/nowhere"), ["group", "group/app", "group/more/lib", "one", "two"]);
        // 授权的是主目录：系统的那几个不列，「文稿」这些只列它自己、不往里看
        for p in ["Library/x/.git", "Documents/x/.git"] {
            mk(p);
        }
        assert_eq!(rel(&root), ["Documents", "group", "group/app", "group/more/lib", "one", "two"]);
        assert!(inside(&path::join(&root, "没有"), "/nowhere").is_none(), "打不开");
        let got = read_all(&[root.clone(), path::join(&root, "没有")], 5.0);
        assert!(got[0].is_some() && got[1].is_none());
    }

    #[test]
    fn recent_ones_come_first() {
        let roots = names(&["/w", "/v"]);
        let found = || vec![Some(names(&["/w/b", "/w/A", "/w/g", "/w/g/app"])), None];
        let all = sorted(roots.clone(), found(), &[], |_| false, 10);
        assert_eq!(all.dirs, ["/w", "/w/A", "/w/b", "/w/g", "/w/g/app", "/v"], "授权目录本身在它下面那些的前面");
        assert_eq!((all.recent, all.more, all.part, &all.roots), (0, 0, true, &roots), "/v 没读到：只有它本身");
        // 隐藏的工作树里开的算那个项目的，照最后一次；没列着、能挑的那个子目录也列上；授权目录外面的不算
        let at = |d: &str, z: f64| (d.to_string(), z);
        let used =
            [at("/w/b", 10.0), at("/w/g/app/src", 30.0), at("/w/b/.claude/worktrees/x", 20.0), at("/www/b", 99.0), at("/x", 99.0)];
        let p = sorted(roots.clone(), found(), &used, |d| !d.contains("/."), 10);
        assert_eq!(p.dirs, ["/w/g/app/src", "/w/b", "/w", "/w/A", "/w/g", "/w/g/app", "/v"]);
        assert_eq!((p.recent, p.more), (2, 0));
        let few = sorted(roots, found(), &used, |_| false, 1);
        assert_eq!((few.dirs, few.recent, few.more), (names(&["/w/g/app"]), 1, 5), "不能挑的算它上面那个项目的");
    }

    #[test]
    fn the_reply() {
        let p = Projects { roots: names(&["/w"]), dirs: names(&["/w/b", "/w"]), recent: 1, more: 2, part: true };
        let text = |d: Dict| crate::py::json::dumps(&V::Dict(d), crate::py::json::Fmt::new().utf8().compact());
        assert_eq!(text(p.doc()), r#"{"v":1,"ok":true,"roots":["/w"],"dirs":["/w/b","/w"],"recent":1,"more":2,"part":true}"#);
        assert_eq!(text(Projects::default().doc()), r#"{"v":1,"ok":true,"roots":[],"dirs":[],"recent":0,"more":0}"#);
    }
}
