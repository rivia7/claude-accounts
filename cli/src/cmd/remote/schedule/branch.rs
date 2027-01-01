//! 定时任务在单独的分支里做（docs/dev/schedule.md「单独的分支」）：每次运行一个自己的 git worktree，放在仓库的 [`NEST`] 下面（git 不看它里面：
//! [`hide`]），分支从仓库现在的提交开。你正在改的、还没提交的都碰不到，也看不到。做完时 cca 把改动提交到这个分支，不推送、不切你的分支。
//! 要不要由你看过再定：合进来（[`merge`]）、不要了（[`discard`]），都是你点了才做。
//!
//! 收拾（[`clear`]）：什么都没改的，会话一结束 worktree 和分支都去掉；改了的分支留着，worktree 留到这个任务下一次开始（[`sweep`]：续接时文件夹
//! 还在）。自己收拾时丢不了东西：有没提交的改动、有哪个分支上都没有的提交（里面别的 worktree 的也算：协作的队员的、工具自己开的）、有人正在里面
//! 开着程序（within.rs）的都留着，分支上有别处没有的提交也留着。被 git 忽略的文件（装的依赖、编译出来的）不算，和文件夹一起没。一个任务攒了
//! [`LEFT_MAX`] 次还没处理的改动，就先不接着跑（run.rs）：没人看的分支越攒越多，后面的改的又是同样的地方。
//!
//! 会话做完以后有人续接着又改了的没有宿主替它提交：续接的会话结束时、合并以前、下一次收拾时收进同一个分支（[`again`]），重新等你处理。
//!
//! 没有人看着，这里跑的 git 不跑仓库的钩子、不起 `core.fsmonitor` 的后台程序、不签名（可能很久，可能停下来要密码）。

use super::halfway::{stuck, Aside};
use super::record::{self, Run};
use super::within;
use crate::cmd::presence::flock;
use crate::cmd::settings::home_tilde;
use crate::cmd::swarm::git::{self as repo_git, Ran};
use crate::py::proc::Cmd;
use crate::py::time::{sleep, strftime_local, strftime_utc};
use crate::py::{path, signal};
use std::collections::{BTreeMap, BTreeSet, HashSet};

/// worktree 放在仓库里的这个目录下
pub const NEST: &str = ".cca-schedule";
/// 分支名的开头
const PREFIX: &str = "cca-schedule";
/// 一条 git 命令最多等多久（秒）；要检出、要看遍整个仓库、要写很多文件的久一点：大仓库检出一份要几分钟
const WAIT: f64 = 60.0;
pub(super) const LONG: f64 = 600.0;
/// 别的 git 正写着时最多试几次（一秒一次）
const LOCKED: usize = 5;
/// 一个任务最多攒几次没处理的改动
pub const LEFT_MAX: usize = 3;
/// 每条 git 命令都带着的。最后两个：你让 `git log` 顺手验签名的，验的话会混在输出里；给 `git diff` 另配了不看子模块的，在这里要看（仓库给
/// 某个子模块单独写的照它的，见 [`pending`]）
const QUIET: [&str; 10] = [
    "-c",
    "core.hooksPath=/dev/null",
    "-c",
    "core.fsmonitor=false",
    "-c",
    "commit.gpgSign=false",
    "-c",
    "log.showSignature=false",
    "-c",
    "diff.ignoreSubmodules=none",
];

/// 给一次运行准备的地方
#[derive(Debug)]
pub struct Place {
    /// 仓库的顶层
    pub repo: String,
    /// 在哪个文件夹里做：任务的文件夹是仓库里的子目录时，是 worktree 里同一个子目录
    pub dir: String,
    pub branch: String,
    /// 从哪个提交、哪个分支开的（仓库不在分支上时是空的）
    pub base: String,
    pub onto: String,
}

/// 收好的改动
#[derive(Debug, Default, PartialEq)]
pub struct Saved {
    /// 分支上最后一个提交（全的编号；没有新的提交是空的）
    pub commit: String,
    /// 和开始时比，改了几个文件
    pub files: i64,
    /// 没提交成的原因（成了是空的）
    pub why: String,
}

/// 在 dir 里跑一条 git。worktree 里的 `.git` 没有了（你收掉了它，里面还开着的程序又往这里写了东西）的话，git 会接着往上找，找到的是你的仓库：
/// 切了那里的分支、把你没提交的都提交了。不让它找过 [`NEST`]、放协作队员的那一层
pub(super) fn git(dir: &str, args: &[&str], wait: f64) -> Option<Ran> {
    let nests = [NEST, repo_git::NEST].into_iter();
    let end = nests.filter_map(|nest| dir.rfind(&format!("/{nest}/")).map(|i| i + 1 + nest.len())).max();
    let top = end.map(|end| ("GIT_CEILING_DIRECTORIES", &dir[..end]));
    git_with(dir, args, top.as_slice(), wait)
}

/// 同上，自己带几个环境变量
pub(super) fn git_with(dir: &str, args: &[&str], more: &[(&str, &str)], wait: f64) -> Option<Ran> {
    repo_git::ran(cmd(dir, args, more, wait))
}

/// 往你的文件夹里写的：和终端隔开，Ctrl-C、关掉终端都到不了它（停在半路上的没有人退）
fn git_apart(repo: &str, args: &[&str]) -> Option<Ran> {
    repo_git::ran(cmd(repo, args, &[], LONG).new_session())
}

/// git 的话都要英文的：照它说的认是怎么回事（[`why`]、[`locked`]）
fn cmd(dir: &str, args: &[&str], more: &[(&str, &str)], wait: f64) -> Cmd {
    repo_git::cmd(dir, &[&QUIET[..], args].concat(), &[&[("LANGUAGE", "en")][..], more].concat(), wait)
}

/// `-z` 的输出：一个个路径
pub(super) fn names(out: &str) -> HashSet<String> {
    out.split('\0').filter(|p| !p.is_empty()).map(str::to_string).collect()
}

/// 成了没有
fn ok(dir: &str, args: &[&str]) -> bool {
    git(dir, args, WAIT).is_some_and(|r| r.ok())
}

/// git 为什么没成：`fatal:`、`error:` 那一句（后面常跟着好几行该怎么办）
pub(super) fn why(r: &Ran) -> String {
    let said = r.err.lines().find_map(|l| l.strip_prefix("fatal: ").or_else(|| l.strip_prefix("error: ")));
    said.map_or_else(|| r.why(), |l| l.trim().to_string())
}

/// 只答「是」「不是」的：退出码 0 是，1 不是。没跑成、跑到一半被结束了的（太久了、电脑睡着了）说不准，是 None：当成「没有」就会把还在的收掉
fn yes(dir: &str, args: &[&str]) -> Option<bool> {
    match git(dir, args, WAIT)?.rc {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    }
}

/// 没成，是因为别的 git 正写着（会话里起的程序、你自己的）
fn locked(r: &Ran) -> bool {
    !r.ok() && r.err.contains(".lock': File exists")
}

/// 要写很多的：没成是 git 说的原因
pub(super) fn long(dir: &str, args: &[&str]) -> Result<(), String> {
    patient(|| git(dir, args, LONG))
}

/// 同上，往你的文件夹里写的（[`git_apart`]）
pub(super) fn long_apart(repo: &str, args: &[&str]) -> Result<(), String> {
    patient(|| git_apart(repo, args))
}

/// 别的 git 正写着的等一等再来
fn patient(run: impl Fn() -> Option<Ran>) -> Result<(), String> {
    for left in (0..LOCKED).rev() {
        let r = run().ok_or("太久没做完")?;
        if r.ok() {
            return Ok(());
        }
        if left == 0 || !locked(&r) {
            return Err(why(&r));
        }
        sleep(1.0);
    }
    Ok(())
}

/// 别的 git 写着这个仓库时占着的那个文件。断电、被强行结束了的会留下它，要自己删
pub(super) fn lock_of(repo: &str) -> Option<String> {
    line(repo, &["rev-parse", "--git-path", "index.lock"]).map(|at| path::join(repo, &at))
}

/// git 说的一行（最后一行；没说、没跑成是 None）
pub(super) fn line(repo: &str, args: &[&str]) -> Option<String> {
    let r = git(repo, args, WAIT).filter(|r| r.ok())?;
    r.out.lines().last().map(|l| l.trim().to_string()).filter(|s| !s.is_empty())
}

/// 这一次运行的 worktree 在哪
pub fn worktree(repo: &str, run: &str) -> String {
    path::join_all(&[repo, NEST, run])
}

/// 有没有这个分支、这个提交；看不了的是 None
fn has(repo: &str, what: &str) -> Option<bool> {
    if what.is_empty() {
        return Some(false);
    }
    yes(repo, &["rev-parse", "--verify", "--quiet", &format!("{what}^{{commit}}")])
}

/// 有这个分支、这个提交。看不了的当没有：只用在当错了也丢不了东西的地方，要收掉什么的问 [`has`]
fn known(repo: &str, what: &str) -> bool {
    has(repo, what) == Some(true)
}

fn head_of(branch: &str) -> String {
    if branch.is_empty() {
        String::new()
    } else {
        format!("refs/heads/{branch}")
    }
}

/// 现在在哪个分支上；不在分支上（变基变到一半、直接切到一个提交上）是 None
fn current(dir: &str) -> Option<String> {
    Some(line(dir, &["symbolic-ref", "-q", "HEAD"])?.strip_prefix("refs/heads/")?.to_string())
}

/// old 在 new 里面；看不了的是 None
fn within_of(repo: &str, old: &str, new: &str) -> Option<bool> {
    yes(repo, &["merge-base", "--is-ancestor", old, new])
}

/// new 上有没有比 old 多的提交；看不了的是 None
fn more(repo: &str, old: &str, new: &str) -> Option<bool> {
    let r = git(repo, &["rev-list", "-n", "1", &format!("{old}..{new}")], WAIT).filter(|r| r.ok())?;
    Some(!r.out.trim().is_empty())
}

/// what 上有没有别的分支、标签都没有的提交（but：不算这个分支自己；not 里的、更早的也不算）。看不了的当有
fn only_here(repo: &str, what: &str, but: &str, not: &[&str]) -> bool {
    let skip = format!("--exclude={but}");
    let mut args = vec!["rev-list", "-n", "1", what, "--not"];
    args.extend(not.iter().filter(|c| !c.is_empty()));
    args.extend([&skip, "--branches", "--tags", "--remotes"].iter().filter(|a| !but.is_empty() || **a != skip));
    git(repo, &args, WAIT).is_none_or(|r| !r.ok() || !r.out.trim().is_empty())
}

/// 仓库现在看得了（移动硬盘没插着、文件夹挪走了的看不了：不能当分支都没有了）
fn there(repo: &str) -> bool {
    path::isdir(repo) && ok(repo, &["rev-parse", "--git-dir"])
}

/// dir 所在的仓库：(顶层, 现在的提交)。dir 要在那个提交里：还没提交过的文件夹，单独的分支里没有它（家目录是个放配置的仓库时，随便哪个文件夹
/// 都「在仓库里」），当它不在仓库里
pub fn repo_of(dir: &str) -> Option<(String, String)> {
    repo_git::repo_of(dir).filter(|_| ok(dir, &["rev-parse", "--verify", "--quiet", "HEAD:./"]))
}

/// 上一次以来的提交：`旧的..新的`（短的编号）和一共几个。now：仓库现在的提交；head：上一次开始时的，没有（头一次、已经被 git 清掉了）的
/// 照 since 那个时候仓库的样子，再没有就从头一个提交算起。照提交算、不照日期：别的分支上早就写好、昨天才合进来的也算新的
pub fn since(repo: &str, now: &str, head: &str, since: f64) -> Option<(String, usize)> {
    let last = Some(head).filter(|h| known(repo, h)).map(str::to_string);
    let before = format!("--before={}", strftime_utc("%Y-%m-%dT%H:%M:%SZ", since));
    let from = last
        .or_else(|| line(repo, &["rev-list", "-1", "--first-parent", &before, now]))
        .or_else(|| line(repo, &["rev-list", "--max-parents=0", now]))?;
    let count = line(repo, &["rev-list", "--count", &format!("{from}..{now}")])?.parse().ok()?;
    let short = |c: &str| line(repo, &["rev-parse", "--short", c]);
    Some((format!("{}..{}", short(&from)?, short(now)?), count))
}

/// 分支名里能用的：小写字母、数字、-
fn slug(s: &str) -> String {
    let s: String = s.to_lowercase().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    s.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-").chars().take(24).collect()
}

/// 分支叫什么：做什么的 + 什么时候开始的；同一分钟里又跑一次（手动跑的）、早就有了的，后面加上运行编号的头几位
fn name_for(repo: &str, what: &str, at: f64, run: &str) -> String {
    let name = format!("{PREFIX}/{}-{}", slug(what), strftime_local("%Y%m%d-%H%M", at));
    if known(repo, &head_of(&name)) {
        format!("{name}-{}", &run[..4.min(run.len())])
    } else {
        name
    }
}

/// 让 git 不看 [`NEST`] 里面：那里放一份什么都不要的 `.gitignore`（连它自己）。不写进仓库的 `info/exclude`：你的 `.gitignore` 先全忽略、再一样样
/// 要回来的（`*`、`!*/`），盖得过它
pub(super) fn hide(repo: &str) -> bool {
    let at = path::join_all(&[repo, NEST, ".gitignore"]);
    let put = || std::fs::create_dir_all(path::dirname(&at)).and_then(|()| std::fs::write(&at, "*\n")).is_ok();
    path::exists(&at) || put() || put() // 文件夹刚建好就被收掉了的再来一次
}

/// [`NEST`] 空了的（只剩 [`hide`] 写的那一份）去掉；别的任务正好在这时候开了一个的去不掉，把那一份还给它
pub(super) fn unhide(repo: &str) {
    let nest = path::join(repo, NEST);
    if crate::py::fs::listdir_sorted(&nest).is_ok_and(|all| all == [".gitignore"]) {
        let _ = std::fs::remove_file(path::join(&nest, ".gitignore"));
        if std::fs::remove_dir(&nest).is_err() {
            hide(repo);
        }
    }
}

/// 开始时仓库是什么样的：`{新提交}` 算到哪、分支从哪里开都照它。挑账号要好一会儿，这中间你又提交了的归下一次
pub struct Stand {
    /// 仓库的顶层
    pub repo: String,
    /// 现在的提交、在哪个分支上（不在分支上是空的）
    pub head: String,
    pub onto: String,
}

/// dir 所在的仓库现在的样子；不在仓库里、还没有提交过的是 None
pub fn stand(dir: &str) -> Option<Stand> {
    let (repo, head) = repo_of(dir)?;
    let onto = current(&repo).unwrap_or_default();
    Some(Stand { repo, head, onto })
}

/// 给一次运行（run）定好地方，还没开（[`make`]）。what：分支名里写的（现成任务的编号，自己写的任务是它的编号），dir：任务的文件夹，at：它的仓库
pub fn plan(run: &str, what: &str, dir: &str, at: Option<&Stand>, now: f64) -> Result<Place, String> {
    let Some(Stand { repo, head, onto }) = at else {
        return Err("这个文件夹不在 git 仓库里，或者还没有提交过：没法在单独的分支里做".into());
    };
    let inside = git(dir, &["rev-parse", "--show-prefix"], WAIT).filter(|r| r.ok()).ok_or("没能读出这个文件夹在仓库的哪里")?.out;
    let inside = inside.trim_end_matches('\n').trim_end_matches('/');
    let wt = worktree(repo, run);
    let dir = if inside.is_empty() { wt } else { path::join(&wt, inside) };
    Ok(Place { repo: repo.clone(), dir, branch: name_for(repo, what, now, run), base: head.clone(), onto: onto.clone() })
}

/// 照定好的开。没开成的自己收掉
pub fn make(p: &Place, run: &str) -> Result<(), String> {
    if !hide(&p.repo) {
        return Err(format!("写不了仓库里的 {NEST}"));
    }
    let no = |e: String| format!("开不了单独的分支：{e}");
    // 分两步：分支早就有了的话停在这里，不会把别人的收掉
    long(&p.repo, &["branch", "--no-track", &p.branch, &p.base]).map_err(no)?;
    let wt = worktree(&p.repo, run);
    let made = long(&p.repo, &["worktree", "add", "--quiet", &wt, &p.branch]).map_err(no);
    let made = made.and_then(|()| path::isdir(&p.dir).then_some(()).ok_or_else(|| "单独的分支里没有这个文件夹".to_string()));
    if made.is_err() {
        undo(p, run);
    } else {
        hide(&p.repo); // 别的任务刚好收掉了最后一个（[`unhide`]），连同这一份
    }
    made
}

/// 刚检出来就有和提交里的不一样的文件（写了要转换换行、却没转换过就提交了的；只差大小写的两个名字，macOS 上只能有一个）：分不清哪些是会话改的，
/// 每次都会带上它们。返回怎么说，没有这样的是 None
pub fn uneven(p: &Place, run: &str) -> Option<String> {
    let odd = pending(&worktree(&p.repo, run), &[])?;
    let which = match odd.as_slice() {
        [] => return None,
        [one] => format!("{one} "),
        [one, ..] => format!("{one} 等 {} 个文件", odd.len()),
    };
    Some(format!("{which}刚检出来就和提交里的不一样（换行没统一，或者有只差大小写的名字），分不清哪些是会话改的"))
}

/// dir 里的这几个文件都被 git 忽略了：在单独的分支里改了带不回来
pub fn ignored(dir: &str, files: &[&str]) -> bool {
    !files.is_empty() && files.iter().all(|f| ok(dir, &["check-ignore", "--quiet", "--", f]))
}

/// 这次运行开的地方不要了（会话没起来）
pub fn undo(p: &Place, run: &str) {
    remove(&p.repo, &worktree(&p.repo, run), &p.base);
    let _ = ok(&p.repo, &["branch", "-D", &p.branch]);
}

/// 两个路径是同一个地方。照文件认，不照字认：macOS 上同一个名字有几种写法（é 是一个字，还是 e 加一撇），git 说的和系统说的不一定一样。文件夹没有了的
/// （你自己删的，git 还记着它）照名字和它上面那一层认
fn same(a: &str, b: &str) -> bool {
    let (up_a, up_b) = (path::dirname(a), path::dirname(b));
    let deeper = up_a.len() < a.len() && up_b.len() < b.len() && path::basename(a) == path::basename(b);
    a == b || path::samefile(a, b) || deeper && same(&up_a, &up_b)
}

/// at 在 top 里面（就是它的不算）
fn under(at: &str, top: &str) -> bool {
    std::path::Path::new(at).ancestors().skip(1).any(|p| same(&p.to_string_lossy(), top))
}

/// wt 里面别的 worktree：(在哪, 分支)。读不了是 None
fn trees(repo: &str, wt: &str) -> Option<Vec<(String, String)>> {
    let r = git(repo, &["worktree", "list", "--porcelain"], WAIT).filter(|r| r.ok())?;
    let mut out: Vec<(String, String)> = Vec::new();
    for l in r.out.lines() {
        if let Some(at) = l.strip_prefix("worktree ") {
            out.push((at.to_string(), String::new()));
        } else if let (Some(b), Some(last)) = (l.strip_prefix("branch refs/heads/"), out.last_mut()) {
            last.1 = b.to_string();
        }
    }
    out.retain(|(at, _)| under(at, wt));
    out.sort_by_key(|(at, _)| std::cmp::Reverse(at.len())); // 套在里面的在前
    Some(out)
}

/// 指到文件夹外面去的链接：多半是把你那边装好的依赖（`node_modules`）链过来用的，提交了换个地方就不对。`.gitignore` 里写的 `node_modules/` 只认
/// 文件夹，不认链接，git 当它是新加的文件
fn outside(wt: &str, file: &str) -> bool {
    let at = path::join(wt, file);
    let to = || path::realpath(&at);
    path::islink(&at) && !(under(&to(), wt) || path::samefile(&to(), wt))
}

/// 还没提交的（路径；里面另外的 git 仓库以 `/` 结尾：git 不看它里面）。里面别的 worktree（inner）不算，它们自己的另外看；新加的、指到外面去的链接
/// 也不算。读不了是 None
fn pending(wt: &str, inner: &[(String, String)]) -> Option<Vec<String>> {
    let status = |how: &[&str]| {
        let args = [&["status", "-z", "--no-renames"], how].concat();
        git(wt, &args, LONG).filter(|r| r.ok()).map(|r| r.out)
    };
    let said = status(&["--porcelain=v1", "--untracked-files=all"])?;
    // 仓库里写了不看的子模块（`ignore = dirty`、`all`）：里面受版本控制的文件改了也要知道。新加的文件照它写的不看（多半是编译出来的），写着 `all`
    // 的换了提交也照它的不算
    let deep = if path::exists(&path::join(wt, ".gitmodules")) {
        status(&["--porcelain=v2", "--untracked-files=no", "--ignore-submodules=untracked"])?
    } else {
        String::new()
    };
    let deep = deep.split('\0').map(|e| e.splitn(9, ' ').collect::<Vec<_>>());
    let deep =
        deep.filter(|e| e.len() == 9 && e[0] == "1" && e[2].starts_with('S') && e[2].get(2..3) == Some("M")).map(|e| (" M", e[8]));
    let tree = |p: &str| p.strip_suffix('/').is_some_and(|p| inner.iter().any(|(at, _)| path::samefile(at, &path::join(wt, p))));
    let mut seen = HashSet::new();
    let left = said.split('\0').filter_map(|e| Some((e.get(..2)?, e.get(3..)?))).chain(deep);
    let left = left.filter(|(how, p)| !p.is_empty() && !tree(p) && !(*how == "??" && outside(wt, p)) && seen.insert(*p));
    Some(left.map(|(_, p)| p.to_string()).collect())
}

/// wt 里检出来了的子模块（一层层往里）；读不了是 None。不用 `git submodule`：仓库里有一个没登记过的（谁把别的仓库直接 `git add` 了），它就什么都不说
fn modules(wt: &str) -> Option<Vec<String>> {
    let mut out = Vec::new();
    if !path::exists(&path::join(wt, ".gitmodules")) {
        return Some(out);
    }
    let said = git(wt, &["ls-files", "--stage", "-z"], WAIT).filter(|x| x.ok())?;
    for (how, file) in said.out.split('\0').filter_map(|l| l.split_once('\t')) {
        if how.starts_with(SUBMODULE) && path::exists(&path::join_all(&[wt, file, ".git"])) {
            out.push(file.to_string());
            out.extend(modules(&path::join(wt, file))?.iter().map(|p| path::join(file, p)));
        }
    }
    Some(out)
}

/// since 以后在子模块里写的、还没推送的（提交的，`git stash` 收起来的也是）：只在 wt 这个文件夹里有。是哪几个子模块；看不了的是 None。照时候认：只检出
/// 一个提交的（`--depth 1`）、只打了标签的，远端的分支上本来就没有，不是在这里写的
fn unpushed(wt: &str, since: f64) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for m in modules(wt)? {
        let new = ["rev-list", "-n", "1", &began(since), "HEAD", "--all", "--not", "--remotes"];
        if !git(&path::join(wt, &m), &new, WAIT).filter(|x| x.ok())?.out.trim().is_empty() {
            out.push(m);
        }
    }
    Some(out)
}

/// 只看那以后的提交（给 `git rev-list`）
fn began(since: f64) -> String {
    format!("--since={}", strftime_utc("%Y-%m-%dT%H:%M:%SZ", since))
}

/// 为什么不能收掉 wt：去掉它会丢东西（它、里面别的 worktree 有没提交的，停在哪个分支上都没有的提交上，里面检出来的子模块有没推送的；看不了的当会丢），
/// 或者有人正在里面开着程序（within.rs）。都不是的是 None。since：从什么时候起写的；not：这几个提交、更早的不算
fn needed(repo: &str, wt: &str, since: f64, not: &[&str]) -> Option<String> {
    let unread = || "没能读出 worktree 里还有什么".to_string();
    let Some(inner) = trees(repo, wt) else { return Some(unread()) };
    let keeps = |at: &str| {
        let (Some(left), Some(deep)) = (pending(at, &inner), unpushed(at, since)) else { return Some(unread()) };
        if !left.is_empty() {
            Some("worktree 里有没提交的改动".to_string())
        } else if only_here(at, "HEAD", "", not) {
            Some("worktree 停在哪个分支上都没有的提交上".to_string())
        } else {
            (!deep.is_empty()).then(|| format!("子模块 {} 里有还没推送的提交", deep.join("、")))
        }
    };
    let mut all = std::iter::once(wt).chain(inner.iter().map(|(at, _)| at.as_str())).filter(|at| path::isdir(at));
    all.find_map(keeps).or_else(|| within::someone(wt).map(|who| format!("里面还开着 {who}")))
}

/// 协作结束以后收掉一个队员的 worktree（swarm.rs 的 `clean`），连同它的分支。还不能收的（[`needed`]）整个留着：Err 是为什么。返回上面有别处没有的
/// 提交、留着的分支：它自己的，和它换过去的那个
pub fn retire(repo: &str, wt: &str, branch: &str, since: f64, base: &str) -> Result<Vec<String>, String> {
    let here = path::isdir(wt);
    if let Some(why) = here.then(|| needed(repo, wt, since, &[base])).flatten() {
        return Err(why);
    }
    let on = if here { current(wt) } else { None };
    if !remove(repo, wt, base) {
        return Err("worktree 没删干净".into());
    }
    let own = |b: &String| has(repo, &head_of(b)) != Some(false) && only_here(repo, &head_of(b), b, &[base]);
    let both = [Some(branch.to_string()), on.filter(|b| b != branch)];
    let left: Vec<String> = both.into_iter().flatten().filter(own).collect();
    if !left.iter().any(|b| b == branch) {
        let _ = ok(repo, &["branch", "-D", branch]);
    }
    Ok(left)
}

/// 里面的文件夹都改成能写的：有只读的（Go 的模块缓存这些），git 删到一半就停下了
pub(super) fn writable(dir: &str) {
    let _ = crate::py::fs::chmod(dir, 0o700);
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) {
            writable(&e.path().to_string_lossy());
        }
    }
}

/// 去掉一个 worktree，连同里面别的。不用 `git worktree prune`：放在没插着的移动硬盘上的，它也当没有了。去干净了是 true
fn remove(repo: &str, wt: &str, base: &str) -> bool {
    let drop = |at: &str| {
        // 两个 --force：检出到一半就断了的是锁着的
        let _ = long(repo, &["worktree", "remove", "--force", "--force", at]);
        if path::exists(at) {
            writable(at);
            let _ = std::fs::remove_dir_all(at);
        }
    };
    for (at, branch) in trees(repo, wt).unwrap_or_default() {
        drop(&at);
        // 协作的队员的：上面没有自己的提交的，分支一起去掉
        if branch.starts_with("swarm/") && !only_here(repo, &head_of(&branch), &branch, &[base]) {
            let _ = ok(repo, &["branch", "-D", &branch]);
        }
    }
    drop(wt);
    unhide(repo);
    !path::exists(wt)
}

/// 用不着了的收掉。会话开起来过的，里面还有东西、有人在里面开着程序、分支上有记录里还没记下的提交（那时候没读出来）的先留着；分支还等着你处理、
/// 上面有别处没有的改动的也留着
fn clear(r: &Run) {
    let (wt, own) = (worktree(&r.repo, &r.id), head_of(&r.branch));
    let (folder, Some(branch)) = (path::exists(&wt), has(&r.repo, &own)) else { return };
    let noted = || stock(r).is_some_and(|(commit, _)| commit == r.commit);
    // 已经说过怎么处理的：那时候的提交不算
    let not = [r.base.as_str(), if r.fate.is_empty() { "" } else { &r.commit }];
    if folder && (r.up > 0.0 || r.began > 0.0) && (needed(&r.repo, &wt, r.at, &not).is_some() || !noted()) {
        return;
    }
    // 文件夹是你自己删的：git 还记着它，分支也算正在用着
    if !(folder || branch) || !remove(&r.repo, &wt, &r.base) || r.waits() || !branch {
        return;
    }
    let told = if r.fate.is_empty() { "" } else { &r.commit };
    let bare = || stock(r).is_some_and(|(_, files)| files == 0);
    if !only_here(&r.repo, &own, &r.branch, &[&r.base, told]) || bare() {
        let _ = ok(&r.repo, &["branch", "-D", &r.branch]);
    }
}

/// 会话里换过分支的先回到它自己的分支（branch）上，文件都不动：它新开了分支、停在哪个提交上的，这一次新加的提交一起带过来，合并时才带得上。停在
/// 别人的提交上的不碰（往你自己的分支上提交就不对了），有人接着用了的（taken）也不碰（是他让换的，下一句还要在那里接着做）：返回它停在哪。base、
/// since：从哪个提交、什么时候开始的。协作的队员的也照它（swarm/mcp.rs 的 `swarm_commit`）
pub fn home(wt: &str, branch: &str, base: &str, since: f64, taken: bool) -> Result<(), String> {
    let at = current(wt);
    if at.as_deref() == Some(branch) {
        return Ok(());
    }
    let (own, kept) = (head_of(branch), has(wt, &head_of(branch)));
    let from = if kept == Some(true) { &own } else { base };
    let made = git(wt, &["log", "--format=%ct", &format!("{from}..HEAD")], WAIT).filter(|x| x.ok());
    let fresh = made.is_some_and(|x| x.out.lines().all(|t| t.trim().parse::<f64>().is_ok_and(|t| t >= since.floor())));
    let back = fresh
        && !taken
        && kept.is_some()
        && within_of(wt, from, "HEAD") == Some(true)
        && ok(wt, &["branch", "--force", "--no-track", branch, "HEAD"])
        && ok(wt, &["symbolic-ref", "HEAD", &own]);
    if back {
        return Ok(());
    }
    Err(at.map_or_else(|| "别的提交上".into(), |b| format!("分支 {b} 上")))
}

/// 从 base 以来加进来、换过的（暂存区里的）：[原来是什么、现在是什么（git 的文件种类）、现在的编号、路径]。读不了是 None
fn entries(wt: &str, base: &str) -> Option<Vec<[String; 4]>> {
    let r = git(wt, &["diff-index", "--cached", "-r", "-z", "--ignore-submodules=none", base], WAIT).filter(|r| r.ok())?;
    let (mut parts, mut out) = (r.out.split('\0'), Vec::new());
    while let (Some(how), Some(file)) = (parts.next(), parts.next()) {
        let mut how = how.trim_start_matches(':').split(' ').map(str::to_string);
        let (was, now, _, id) = (how.next()?, how.next()?, how.next()?, how.next()?);
        out.push([was, now, id, file.to_string()]);
    }
    Some(out)
}

/// git 里一个子模块、一个链接、没有这个文件的种类
const SUBMODULE: &str = "160000";
const SYMLINK: &str = "120000";
const ABSENT: &str = "000000";

/// 这一次加进来、换过的。会话里把你后来的提交合进来了的（解冲突时；还没提交那次合并的也是），你那边本来就有的不算
fn added(r: &Run, wt: &str) -> Option<Vec<[String; 4]>> {
    let mut all = entries(wt, &r.base)?;
    for yours in [head_of(&r.onto).as_str(), "MERGE_HEAD"] {
        if !all.is_empty() && has(wt, yours)? {
            let here: HashSet<String> = all.into_iter().map(|[.., file]| file).collect();
            all = entries(wt, yours)?.into_iter().filter(|[.., file]| here.contains(file)).collect();
        }
    }
    Some(all)
}

/// 这一次加进来的、不该提交的：别的 git 仓库、worktree（它自己 `git add` 的；照规矩加的子模块、`.gitmodules` 里有的不算），指到外面去的链接
/// （[`outside`]）。读不了是 None
fn strays(r: &Run, wt: &str) -> Option<Vec<String>> {
    let (mut repos, mut links) = (Vec::new(), Vec::new());
    for [was, now, _, file] in added(r, wt)? {
        if now == SUBMODULE && was != SUBMODULE {
            repos.push(file);
        } else if now == SYMLINK && was == ABSENT && outside(wt, &file) {
            links.push(file);
        }
    }
    if !repos.is_empty() {
        let real = git(wt, &["config", "--null", "--file", ".gitmodules", "--get-regexp", r"^submodule\..*\.path$"], WAIT)?;
        if real.rc > 1 {
            return None;
        }
        repos.retain(|p| !real.out.split('\0').any(|l| l.split_once('\n').is_some_and(|(_, at)| at == p)));
    }
    links.extend(repos);
    Some(links)
}

/// 这一次换过编号的子模块都推送过了没有：没推送的提交只在这次的文件夹里有，合过去的只是一个编号。没有的说是哪个
fn pushed(r: &Run, wt: &str) -> Result<(), String> {
    if !path::exists(&path::join(wt, ".gitmodules")) {
        return Ok(());
    }
    let here = home_tilde(wt);
    let Some(all) = added(r, wt) else { return Err(format!("没能读出它换过哪些子模块，都还在 {here} 里")) };
    for [_, now, id, file] in all {
        let at = path::join(wt, &file);
        if now != SUBMODULE || !path::exists(&path::join(&at, ".git")) {
            continue; // 没检出来过的，里面不会有它自己的提交
        }
        // 看不了的当没推送
        let new = git(&at, &["rev-list", "-n", "1", &began(r.at), &id, "--not", "--remotes"], WAIT);
        if new.is_none_or(|x| !x.ok() || !x.out.trim().is_empty()) {
            return Err(format!("子模块 {file} 里有还没推送的提交，只在 {here} 里有：先在那里推上去，再合并"));
        }
    }
    Ok(())
}

/// 合并到一半，还没提交。冲突都照这一次自己的解了的，文件和上一个提交一样，也要提交：不然每次合并都还是那几处冲突
fn merging(wt: &str) -> bool {
    known(wt, "MERGE_HEAD")
}

/// 改动都提交了。里面另外的 git 仓库（克隆来看的）、别的 worktree 不提交，它自己加进来了的也拿出去（文件不动）：提交进去的只是一个编号，合并以后什么
/// 都没有。指到外面去的链接也拿出去
fn commit(r: &Run, wt: &str, message: &str) -> Result<(), String> {
    // 只点 git 说新加的：被忽略的（协作的队员的文件夹）点了名，git 当是要加它，整条都不做
    let new = pending(wt, &[]).ok_or("没能读出加进来了什么")?;
    let others: Vec<String> =
        new.iter().filter_map(|p| p.strip_suffix('/')).map(|p| format!(":(exclude,top,literal){p}")).collect();
    let add = |how: &[&str]| {
        let rest = ["--", ":/"].into_iter().chain(others.iter().map(String::as_str));
        long(wt, &["add", "--all"].into_iter().chain(how.iter().copied()).chain(rest).collect::<Vec<&str>>())
    };
    // 你只检出一部分的仓库（sparse-checkout）：写在那一部分外面的也要。git 2.34 以前没有这个选项，不带也加得进去
    let part = line(wt, &["config", "--type=bool", "core.sparseCheckout"]).as_deref() == Some("true");
    if !part || add(&["--sparse"]).is_err() {
        add(&[])?;
    }
    let strays = strays(r, wt).ok_or("没能读出加进来了什么")?;
    if !strays.is_empty() {
        let mut out = vec!["update-index", "--force-remove", "--"];
        out.extend(strays.iter().map(String::as_str));
        long(wt, &out)?;
    }
    if !merging(wt) && ok(wt, &["diff", "--cached", "--quiet", "--ignore-submodules=none"]) {
        return Ok(()); // 没有要提交的
    }
    long(wt, &["commit", "--quiet", "--no-verify", "-m", message])
}

/// 合并、拣选到一半，还没解完冲突的文件有几个。两边都改了的文本，冲突的记号都去掉了的当改好了（只是没 `git add`）；二进制的、一边改一边删的、
/// 照你的规矩不按文本合的（lock 文件），git 在文件里留不了记号：没 `git add` 的就是还没定留哪一份。没做完的（done 是 false）说不准，都算；看不了的也算
fn clashes(wt: &str, done: bool) -> usize {
    let Some(said) = git(wt, &["ls-files", "--unmerged", "-z"], WAIT).filter(|r| r.ok()) else { return 1 };
    // 一个文件几份：1 是分开以前的，2、3 是两边的
    let mut files: BTreeMap<&str, Vec<[&str; 3]>> = BTreeMap::new();
    for (how, file) in said.out.split('\0').filter_map(|l| l.split_once('\t')) {
        let mut how = how.split(' ');
        if let (Some(mode), Some(id), Some(stage)) = (how.next(), how.next(), how.next()) {
            files.entry(file).or_default().push([mode, id, stage]);
        }
    }
    files.iter().filter(|(file, parts)| !done || marks_gone(wt, file, parts) != Some(true)).count()
}

/// 有冲突的这个文件，git 在里面留过记号，现在都去掉了。git 留不了记号的、看不了的是 None
fn marks_gone(wt: &str, file: &str, parts: &[[&str; 3]]) -> Option<bool> {
    let side = |n: &str| parts.iter().find(|[mode, _, stage]| *stage == n && mode.starts_with("100")).map(|[_, id, _]| *id);
    let (ours, theirs, size) = (side("2")?, side("3")?, marker(wt, file)?);
    for (a, b) in side("1").map(|base| (base, ours)).into_iter().chain([(ours, theirs)]) {
        let diff = git(wt, &["diff", "--numstat", "--no-ext-diff", "--no-textconv", a, b], WAIT).filter(|r| r.ok())?;
        if diff.out.starts_with('-') {
            return None; // 二进制的
        }
    }
    Some(!marked(wt, file, size))
}

/// 这个文件有冲突时，git 往里面写的记号有几个字长。照你的规矩不按文本合的（lock 文件）、看不了的是 None
fn marker(wt: &str, file: &str) -> Option<usize> {
    let said = git(wt, &["check-attr", "-z", "merge", "conflict-marker-size", "--", file], WAIT).filter(|r| r.ok())?;
    let attrs: Vec<&str> = said.out.split('\0').collect();
    let attr = |name: &str| attrs.chunks(3).find(|a| a.get(1) == Some(&name)).and_then(|a| a.get(2)).copied();
    let text = match attr("merge")? {
        "set" | "text" | "union" => true,
        // 仓库可以另外定没点名的文件都怎么合
        "unspecified" => line(wt, &["config", "merge.default"]).is_none_or(|how| matches!(&*how, "text" | "union")),
        _ => false,
    };
    text.then(|| attr("conflict-marker-size").and_then(|n| n.parse().ok()).filter(|n| *n > 0).unwrap_or(7))
}

/// 文件里还有冲突的记号：一行开头 size 个 `<` 或者 `>`，再一个空格（两边都改过名的，里面那一层多一个）
fn marked(wt: &str, file: &str, size: usize) -> bool {
    let text = std::fs::read(path::join(wt, file)).unwrap_or_default(); // 自己删掉了的：定好了
    text.split(|b| *b == b'\n').any(|l| {
        let run = |c: u8| l.iter().take_while(|b| **b == c).count();
        b"<>".iter().copied().map(run).any(|n| n >= size && l.get(n) == Some(&b' '))
    })
}

/// 领队要的队员的改动（swarm/mcp.rs 的 `swarm_commit`）：提交到队员的分支，再合进这一次的，返回提交号。会话里没有人点确认，让领队自己跑 git 合并多半就停
/// 在那里了（Codex 的沙箱里 `.git` 只读）。领队没办法 `git add`，所以只有改好文件就算解完的冲突才留给它，别的都不合进来。dir：领队的仓库，不是一次运行的
/// worktree 的是 None；at、name：队员的 worktree、名字
pub fn take(dir: &str, at: &str, name: &str, message: &str) -> Option<Result<String, String>> {
    super::run_in(dir).and_then(record::read).map(|r| taken(&r, at, name, message))
}

fn taken(r: &Run, at: &str, name: &str, message: &str) -> Result<String, String> {
    let wt = worktree(&r.repo, &r.id);
    if clashes(at, true) > 0 {
        return Err(format!("没有提交：{name} 那里合并到一半，还有冲突没解完。先让它解完（swarm_send）"));
    }
    commit(r, at, message).map_err(|e| format!("没提交成（git：{e}）"))?;
    let id = line(at, &["rev-parse", "--short", "HEAD"]).ok_or("提交了，但读不到提交号")?;
    let no = |why: String| format!("提交好了（{id}），没有合进你这里：{why}");
    pushed(r, at).map_err(no)?;
    if clashes(&wt, true) > 0 {
        return Err(no("上一次合进来的还有冲突没解完，先改好".into()));
    }
    // 和会话结束时的（[`save`]）一样：自己新开了分支的带回来，停在别人的分支上的不往那里写。做完过一次的是有人接着用着
    let at_home = home(&wt, &r.branch, &r.base, r.at, r.ok);
    at_home.map_err(|on| no(format!("你这里换到了{on}，先切回这一次的分支 {}", r.branch)))?;
    // 领队自己写了的先提交（上一次的冲突改好了的，那一次合并也就做完了）：不然改了同一个文件就合不了
    let own = commit(r, &wt, &format!("定时任务 {}（合并 {name} 的改动以前）", r.name));
    own.map_err(|e| no(format!("你这里的改动没提交成（git：{e}）")))?;
    let say = format!("合并队员 {name} 的改动");
    let how = ["-c", "merge.autoStash=false", "merge", "--quiet", "--no-ff", "--no-gpg-sign", "--no-verify-signatures"];
    let Some(got) = git(&wt, &[&how[..], &["-m", &say, &id]].concat(), LONG) else {
        let _ = ok(&wt, &["merge", "--abort"]);
        return Err(no("太久没合完".into()));
    };
    if got.ok() {
        return Ok(id);
    }
    let both = git(&wt, &["diff", "--name-only", "--diff-filter=U", "-z"], WAIT).map(|x| names(&x.out)).unwrap_or_default();
    let both: BTreeSet<String> = both.into_iter().collect();
    let files = both.iter().map(String::as_str).collect::<Vec<_>>().join("、");
    if !both.is_empty() && both.iter().all(|f| marker(&wt, f).is_some_and(|size| marked(&wt, f, size))) {
        return Err(format!("提交好了（{id}），也合进来了，和你这里的有冲突，写在 {files} 里：改好这几个文件就行，不用跑 git"));
    }
    // 写不进文件里的（二进制、一边删了一边改了）、不按文本合的，要 `git add`、`git rm` 才定得了：退回去
    let _ = ok(&wt, &["merge", "--abort"]);
    Err(no(if files.is_empty() {
        format!("git：{}", why(&got))
    } else {
        format!("和你这里的有冲突（{files}），照 swarm_diff 自己改好")
    }))
}

/// 它的分支上有什么：最后一个提交、改了几个文件。从和你那边分开的地方算起：后来把你那边的合进来过的，你那边改的不算它改的。分支没有了的照记着的；
/// 看不了的是 None
fn stock(r: &Run) -> Option<(String, i64)> {
    let own = head_of(&r.branch);
    if !has(&r.repo, &own)? {
        return Some((r.commit.clone(), r.files));
    }
    if !more(&r.repo, &r.base, &own)? {
        return Some((String::new(), 0));
    }
    let fork = Some(head_of(&r.onto)).filter(|b| !b.is_empty()).and_then(|b| line(&r.repo, &["merge-base", &b, &own]));
    let fork = fork.filter(|m| within_of(&r.repo, &r.base, m) == Some(true)).unwrap_or_else(|| r.base.clone());
    let files = differ(&r.repo, &[&fork, &own])?.len();
    Some((line(&r.repo, &["rev-parse", &own])?, files as i64))
}

/// 两边不一样的文件（how 是给 `git diff` 的：哪两边；没写的是文件夹里和暂存区里比）。读不了是 None
pub(super) fn differ(repo: &str, how: &[&str]) -> Option<HashSet<String>> {
    let all = ["diff", "--name-only", "-z", "--no-ext-diff", "--no-renames", "--ignore-submodules=none"];
    let r = git(repo, &[&all[..], how].concat(), LONG).filter(|r| r.ok())?;
    Some(names(&r.out))
}

/// 把改动提交到分支。gist：最后那条回复的第一句（写进提交说明）；done：做完了没有；taken：做完以后有人接着用了。不是单独的分支里做的、文件夹没有了的
/// 是 None。读不出来的照原来记着的，不当没有改动：文件夹留着（[`clear`]），下一次再收
pub fn save(r: &Run, gist: &str, done: bool, taken: bool) -> Option<Saved> {
    let wt = worktree(&r.repo, &r.id);
    if r.repo.is_empty() || r.branch.is_empty() || !path::isdir(&wt) {
        return None;
    }
    let here = home_tilde(&wt);
    let unread = |why: String| {
        let why = if why.is_empty() { format!("没能读出它改了什么，都还在 {here} 里") } else { why };
        Some(Saved { commit: r.commit.clone(), files: r.files, why })
    };
    let seen = trees(&r.repo, &wt).and_then(|inner| Some((pending(&wt, &inner)?, strays(r, &wt)?, inner)));
    let Some((mut left, strays, inner)) = seen else { return unread(String::new()) };
    let (mut why, home) = (String::new(), home(&wt, &r.branch, &r.base, r.at, taken));
    match &home {
        Err(at) if !left.is_empty() => why = format!("它换到了{at}，改动没有提交，还在 {here} 里"),
        Err(at) if more(&wt, &head_of(&r.branch), "HEAD") != Some(false) => {
            why = format!("它换到了{at}，那里的提交没有接在这一次的分支后面：要的话自己合");
        }
        Err(_) => {}
        Ok(()) if left.is_empty() && strays.is_empty() && !merging(&wt) => {}
        Ok(()) if clashes(&wt, done) > 0 => why = format!("合并到一半，还有冲突没解完：没有提交，还在 {here} 里"),
        Ok(()) => {
            let what = match (gist.is_empty(), done) {
                (false, true) => format!("：{gist}"),
                (_, false) => "（没做完）".to_string(),
                _ => String::new(),
            };
            let at = strftime_local("%Y-%m-%d %H:%M", r.at);
            let message = format!("定时任务 {}{what}\n\ncca schedule，{at} 开始，运行 {}", r.name, r.id);
            if let Err(e) = commit(r, &wt, &message) {
                why = format!("改动没提交成，还在 {here} 里（git：{e}）");
            } else {
                let Some(now) = pending(&wt, &inner) else { return unread(String::new()) };
                left = now;
                if let Some(p) = left.first() {
                    let p = p.trim_end_matches('/');
                    why = format!(
                        "{p}{} 没有提交，还在 {here} 里",
                        if left.len() > 1 { format!(" 等 {} 处", left.len()) } else { String::new() }
                    );
                }
            }
        }
    }
    if why.is_empty() && home.is_ok() {
        why = pushed(r, &wt).err().unwrap_or_default();
    }
    if why.is_empty() {
        why = match unpushed(&wt, r.at) {
            Some(all) if all.is_empty() => String::new(),
            Some(all) => format!("子模块 {} 里有还没推送的提交，只在 {here} 里有", all.join("、")),
            None => format!("没能读出子模块里有没有还没推送的提交，都还在 {here} 里"),
        };
    }
    let others = apart(&wt, &inner, "没合进来，在");
    if !others.is_empty() {
        why = [why, others].into_iter().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("。");
    }
    let Some((commit, files)) = stock(r) else { return unread(why) };
    Some(Saved { commit, files: files.max(left.len() as i64), why })
}

/// 别的 worktree（inner：协作的队员的、工具自己开的；(在哪, 分支)）做出来、wt 现在的提交里没有的，在哪里；没有是空的。它们自己的文件夹、分支都留着
/// （[`needed`]、[`remove`]），不说的话没有人知道。how：「谁的改动」和「哪里」中间的话
pub fn apart(wt: &str, inner: &[(String, String)], how: &str) -> String {
    let mut out = Vec::new();
    for (at, branch) in inner {
        let who = branch.strip_prefix("swarm/").and_then(|b| b.split_once('/'));
        let who = who.map_or_else(|| format!("另开的 {}", path::basename(at)), |(_, name)| format!("队员 {name}"));
        if path::isdir(at) && pending(at, inner).is_none_or(|p| !p.is_empty()) {
            out.push(format!("{who} 的改动{how} {} 里（没提交）", home_tilde(at)));
            continue;
        }
        let tip = if branch.is_empty() { line(at, &["rev-parse", "HEAD"]) } else { Some(head_of(branch)) };
        let Some(tip) = tip.filter(|tip| has(wt, tip) != Some(false)) else { continue };
        // 照改了什么比，不照编号：一个个挑过来的已经在这边了。它自己合并过的，`git cherry` 不说合并的那个提交里改了什么：只照真的合一次的认
        let none = |args: &[&str], is: fn(&str) -> bool| git(wt, args, WAIT).is_some_and(|x| x.ok() && !x.out.lines().any(is));
        let picked = none(&["rev-list", "--merges", "-n", "1", &format!("HEAD..{tip}")], |_| true)
            && none(&["cherry", "HEAD", &tip], |l| l.starts_with('+'));
        if !picked && !spent(wt, &tip, "HEAD") {
            let on = if branch.is_empty() { format!(" {} 里", home_tilde(at)) } else { format!("分支 {branch} 上") };
            out.push(format!("{who} 的改动{how}{on}"));
        }
    }
    let more = if out.len() > 3 { format!("，还有 {} 处", out.len() - 3) } else { String::new() };
    out.truncate(3);
    format!("{}{more}", out.join("；"))
}

/// tip 改的已经都在 into 里了：真的合一次（只在 git 的对象库里），什么都不会变。压成一个提交合过去的，提交对不上，照它认。有冲突的、看不了的、git 不会这么
/// 合的（2.38 以前）当还没有
fn spent(repo: &str, tip: &str, into: &str) -> bool {
    let made = line(repo, &["merge-tree", "--write-tree", "--no-messages", into, tip]);
    made.is_some() && made == line(repo, &["rev-parse", &format!("{into}^{{tree}}")])
}

/// 会话结束以后替它收，返回现在的样子：宿主没写完记录就没了的（断过电、被强行结束），r 是 `record::load` 当它中途断了的样子；续接着又改了的，续接的
/// 会话没有宿主替它收。没提交的都提交到它的分支、记进记录，有新的就重新等你处理。会话还开着的不动；有没有人还在里面由调用的看
pub fn again(r: &Run) -> Run {
    let mut now = r.clone();
    if r.live() {
        return now;
    }
    let cut = record::read(&r.id).is_some_and(|x| x.over.is_none());
    let came = r.up > 0.0 || r.began > 0.0;
    let saved = if came { save(r, "", !cut || r.ok || r.state == "done", !cut) } else { None };
    let take = |x: &mut Run| {
        let was = x.clone();
        if x.over.is_none() {
            (x.state, x.over, x.code, x.text) = (r.state, r.over, r.code.clone(), r.text.clone());
        }
        if let Some(s) = &saved {
            x.gained(s);
        }
        *x != was
    };
    take(&mut now);
    record::change(&r.id, take);
    now
}

/// 会话结束了：什么都没改的 worktree、分支都去掉，记录里也不写分支了
pub fn close(run: &str) {
    let Some(r) = record::read(run).filter(|r| !r.repo.is_empty() && !r.branch.is_empty() && !r.waits()) else { return };
    clear(&r);
    if has(&r.repo, &head_of(&r.branch)) == Some(false) {
        record::change(run, |x| {
            x.branch.clear();
            true
        });
    }
}

/// 收拾一个任务以前几次的（下一次开始时、删任务时）：还没收好的先收（[`again`]；有人正在里面开着的先不动，下一次再来），你自己处理过的认出来，
/// 用不着的去掉
pub fn sweep(task: &str) {
    let over = |id: &str| record::read(id).filter(|r| r.over.is_some());
    for r in record::load(Some(task)).iter().filter(|r| !r.live() && !r.repo.is_empty() && there(&r.repo)) {
        if within::someone(&worktree(&r.repo, &r.id)).is_none() {
            again(r);
        }
        if let Some(r) = over(&r.id) {
            settle(&r);
        }
        if let Some(r) = over(&r.id) {
            clear(&r);
        }
    }
    // 它当领队的协作：队员的文件夹就在这一次的里面，收掉了的，那次协作的记录也不用留；直接在你的文件夹里做的没有这一层
    let gone = |r: &Run| r.repo.is_empty() || there(&r.repo) && !path::exists(&worktree(&r.repo, &r.id));
    for r in record::load(Some(task)).iter().filter(|r| !r.live() && !r.swarm.is_empty() && gone(r)) {
        crate::cmd::swarm::tidy(&r.swarm);
    }
}

/// 你自己用 git 处理过它的改动了没有：合进了开始时的那个分支（那个分支没有了的，仓库现在的分支）是 `merged`，分支没有了是 `gone`，记进记录里，
/// 用不着的收掉。返回现在是怎么处理的（没处理、看不了的是空的）
pub fn settle(r: &Run) -> String {
    if !r.waits() || !there(&r.repo) {
        return r.fate.clone();
    }
    let Some(fate) = handled(r) else { return String::new() };
    record::decide(r, fate);
    clear(&Run { fate: fate.into(), ..r.clone() });
    fate.into()
}

fn handled(r: &Run) -> Option<&'static str> {
    let own = head_of(&r.branch);
    let kept = has(&r.repo, &own)?;
    if kept && !more(&r.repo, &r.base, &own)? {
        return None; // 改动还没提交成
    }
    let onto = head_of(&r.onto);
    let onto = if has(&r.repo, &onto)? { Some(onto) } else { current(&r.repo).filter(|b| *b != r.branch).map(|b| head_of(&b)) };
    let tip = if kept { &own } else { &r.commit };
    let merged = match onto {
        Some(b) if has(&r.repo, tip)? => within_of(&r.repo, tip, &b)? || spent(&r.repo, tip, &b),
        _ => false,
    };
    match (merged, kept) {
        (true, _) => Some("merged"),
        (false, false) => Some("gone"),
        (false, true) => None,
    }
}

/// 这个任务以前几次留下的、你还没处理的改动（新的在前；先 [`sweep`]）
pub fn left(task: &str) -> Vec<Run> {
    record::load(Some(task)).into_iter().filter(|r| !r.live() && r.waits()).collect()
}

/// 这个任务以前几次的文件夹，还没收掉的（先 [`sweep`]：留着的是里面还有东西的）
pub fn folders(task: &str) -> Vec<String> {
    let all = record::load(Some(task)).into_iter().filter(|r| !r.repo.is_empty());
    all.map(|r| worktree(&r.repo, &r.id)).filter(|wt| path::isdir(wt)).collect()
}

/// 你要处理它的改动了：还没收好的先收（[`again`]）。文件夹里有没提交的、还有人在里面开着程序的先不收：可能正做到一半。会话还开着的归它的宿主
pub fn gather(r: &Run) -> Result<Run, String> {
    if r.live() || r.repo.is_empty() {
        return Ok(r.clone());
    }
    let wt = worktree(&r.repo, &r.id);
    let loose = || trees(&r.repo, &wt).and_then(|inner| pending(&wt, &inner)).is_none_or(|p| !p.is_empty());
    if let Some(who) = within::someone(&wt).filter(|_| loose()) {
        return Err(format!("它的文件夹里有没提交的改动，还开着 {who}：先退出它"));
    }
    Ok(again(r))
}

/// 合进来会换掉的：它的分支新写的、仓库里同一个地方已经有了的东西，又没有提交过（多半是被 git 忽略的：装好的依赖、你自己的配置）。`git merge` 当
/// 被忽略的都不要紧，直接换掉，哪里都没有副本。看不了的是 None
fn buried(repo: &str, own: &str) -> Option<Vec<String>> {
    // 你那边没有提交过的、它那边分开以后写过的：合的时候要写进你的文件夹
    let (absent, wrote) = (differ(repo, &["--diff-filter=A", "HEAD", own])?, differ(repo, &[&format!("HEAD...{own}")])?);
    let mut spots = BTreeSet::new();
    for file in absent.intersection(&wrote) {
        // 从上往下看：头一个不是文件夹的挡在那里；整条路都是文件夹的，是同名的文件夹
        for (end, _) in file.match_indices('/').chain([(file.len(), "")]) {
            match std::fs::symlink_metadata(path::join(repo, &file[..end])) {
                Ok(m) if m.is_dir() && end < file.len() => {}
                Ok(_) => {
                    spots.insert(format!(":(top,literal,icase){}", &file[..end]));
                    break;
                }
                Err(_) => break,
            }
        }
    }
    // 里面提交过的不要紧（它把文件夹换成了文件）：只要没提交过的
    let (spots, mut out) = (spots.iter().map(String::as_str).collect::<Vec<&str>>(), Vec::new());
    for some in spots.chunks(200) {
        let all = ["ls-files", "--others", "--directory", "--no-empty-directory", "-z", "--"];
        let r = git(repo, &[&all[..], some].concat(), LONG).filter(|r| r.ok())?;
        out.extend(r.out.split('\0').filter(|p| !p.is_empty()).map(|p| p.trim_end_matches('/').to_string()));
    }
    Some(out)
}

/// 一个仓库一次只合、只删一份改动（App 和命令行、两台手机一起点的）：等前一个做完最多这么久（秒）
const ALONE: usize = 30;

/// 拿到了才能动手，丢掉就放开。别的还在做的是 Err；锁不了的盘（有的网络盘）照做
pub fn alone(repo: &str) -> Result<Option<std::fs::File>, String> {
    let Ok(top) = std::fs::File::open(repo) else { return Ok(None) };
    for _ in 0..ALONE {
        if flock(&top, libc::LOCK_EX | libc::LOCK_NB) {
            return Ok(Some(top));
        }
        if std::io::Error::last_os_error().kind() != std::io::ErrorKind::WouldBlock {
            return Ok(None);
        }
        sleep(1.0);
    }
    Err(format!("{} 里正在合并、删掉别的改动：等它做完再来", home_tilde(repo)))
}

/// 合进仓库现在的分支（要是开始时的那一个；那个分支已经没有了的，就是现在这个），成了把 worktree 和分支收掉。返回合进了哪个分支；没合成的仓库
/// 还是原来的样子，说为什么。只在本机合并，不推送。先拿到 [`alone`]
pub fn merge(r: &Run) -> Result<String, String> {
    let (at, wt, own) = (home_tilde(&r.repo), worktree(&r.repo, &r.id), head_of(&r.branch));
    let unread = || format!("没能读出 {at} 现在的样子，先不合并：过一会儿再试");
    if has(&r.repo, "MERGE_HEAD").ok_or_else(unread)? {
        return Err(format!("{at} 里有一次还没完成的合并：先处理好它"));
    }
    let Some(now) = current(&r.repo) else {
        return Err(format!("{at} 现在不在哪个分支上（变基变到一半？）：先处理好它"));
    };
    if now == r.branch {
        return Err(format!("{at} 现在就在这一次的分支上：切到要合进去的那个分支再合并"));
    }
    if now != r.onto && has(&r.repo, &head_of(&r.onto)).ok_or_else(unread)? {
        return Err(format!("{at} 现在在分支 {now} 上，这一次是从 {} 开的：切回去再合并", r.onto));
    }
    // 已经不是 worktree 了的（你收掉了它）不看：里面有什么都不动
    if path::exists(&path::join(&wt, ".git")) {
        let here = home_tilde(&wt);
        match trees(&r.repo, &wt).and_then(|inner| pending(&wt, &inner)) {
            None => return Err(format!("没能读出它的文件夹里还有没有没提交的改动，先不合并：{here}")),
            Some(p) if p.is_empty() => pushed(r, &wt).map_err(|why| format!("还不能合并：{why}"))?,
            Some(_) if r.loose.is_empty() => return Err(format!("它的文件夹里还有没提交的改动：先处理好它们（{here}）")),
            Some(_) => return Err(format!("还不能合并：{}", r.loose)),
        }
    }
    if !has(&r.repo, &own).ok_or_else(unread)? {
        return Err(format!("分支 {} 没有了", r.branch));
    }
    if !within_of(&r.repo, &r.base, "HEAD").ok_or_else(unread)? {
        let from = &r.base[..r.base.len().min(9)];
        return Err(format!(
            "{now} 改写过（变基、改了提交），这一次是从改写以前的开的：直接合并会把旧的提交也带回来。要的话自己挑过来：git -C {at} cherry-pick {from}..{}",
            r.branch
        ));
    }
    let yours = buried(&r.repo, &own).ok_or_else(unread)?;
    if let Some(one) = yours.first() {
        let more = if yours.len() > 1 { format!(" 等 {} 处", yours.len()) } else { String::new() };
        return Err(format!(
            "没有合并：{at} 里已经有 {one}{more}，没有提交过（多半是让 git 忽略的），这一次也写了同名的，合并会换掉你的、找不回来。先挪开你的，再合并一次"
        ));
    }
    let at = |what: &str| line(&r.repo, &["rev-parse", what]).ok_or_else(unread);
    let head = at("HEAD")?;
    let made = aside(r, &now, &head, &at(&own)?)?;
    bring(r, &now, &head, made.as_deref())?;
    clear(&Run { fate: "merged".into(), ..r.clone() });
    Ok(now)
}

fn clash(now: &str) -> String {
    format!("和 {now} 上现在的代码有冲突，没有合并：打开那一次的会话，让它把 {now} 合进来、解掉冲突，再合并一次；或者自己合")
}

/// 先把你那边的（head）和它的分支（tip）在一边合好（只在 git 的对象库里，你的文件夹一下都不碰），返回合好的那个提交；能直接往前走的就是它的分支现在的
/// 提交。有冲突的是 Err；git 不会这么合的（2.38 以前）是 None
fn aside(r: &Run, now: &str, head: &str, tip: &str) -> Result<Option<String>, String> {
    for (old, new) in [(head, tip), (tip, head)] {
        if within_of(&r.repo, old, new) == Some(true) {
            return Ok(Some(new.to_string()));
        }
    }
    let tree = git(&r.repo, &["merge-tree", "--write-tree", "--no-messages", head, tip], LONG).ok_or("太久没合完，没有合并")?;
    match tree.rc {
        0 => {}
        1 => return Err(clash(now)),
        _ => return Ok(None),
    }
    let message = format!("Merge branch '{}' into {now}", r.branch);
    let args = ["commit-tree", tree.out.trim(), "-p", head, "-p", tip, "-m", &message];
    let done = git(&r.repo, &args, WAIT).ok_or("太久没合完，没有合并")?;
    if done.ok() {
        Ok(Some(done.out.trim().to_string()))
    } else {
        Err(format!("没有合并：{}", why(&done)))
    }
}

/// 让你的分支（now，现在在 head 上）往前走到合好的那个提交（made）：你正在改的文件它也改了的，git 说一声就停下，什么都没动过。没有 made 的照平常的合：
/// 合不成时 git 会先把你没提交的都收起来、退回去、再放回来，你让它别看的改动（`update-index --assume-unchanged`）这样就没了。这中间要它停下的
/// （Ctrl-C、关掉终端）先收着：还没往你那边写的收拾好就停，开始写了的做到底
fn bring(r: &Run, now: &str, head: &str, made: Option<&str>) -> Result<(), String> {
    let at = home_tilde(&r.repo);
    // 你给这个分支另外配了怎么合的（只压成一份、先不提交、先把没提交的收起来）在这里不照它：要真的合进去，你正在改的不碰
    let config = format!("branch.{now}.mergeOptions=");
    let (ff, what) = made.map_or(("--ff", r.branch.as_str()), |id| ("--ff-only", id));
    let how = ["--quiet", ff, "--no-overwrite-ignore", "--commit", "--no-squash", "--no-verify-signatures"];
    let how = [&how[..], &["--no-gpg-sign", "--no-edit", what]].concat();
    let args = [&["-c", "merge.autoStash=false", "-c", &config, "merge"], &how[..]].concat();
    let own = head_of(&r.branch);
    let (wrote, tip) = made.map_or_else(|| (format!("HEAD...{own}"), own.as_str()), |id| (format!("HEAD..{id}"), id));
    signal::hold();
    let was = Aside::of(&r.repo, &wrote, tip, head);
    if signal::held() {
        return Err("没有合并，什么都没动：你让它停下了".into());
    }
    let was =
        was.map_err(|why| format!("没有合并，你的文件都没动：先在一边照样写了一份，没写成（{why}）。先处理好它，再合并一次"))?;
    // 写那一份可能要好一会儿（大文件要下载）：这中间你又提交了、切了分支的，不照刚才合好的走
    if current(&r.repo).as_deref() != Some(now) || line(&r.repo, &["rev-parse", "HEAD"]).as_deref() != Some(head) {
        return Err(format!("没有合并，什么都没动：{at} 刚刚有了新的提交，或者切了分支。再合并一次"));
    }
    was.begin().map_err(|e| format!("没有合并，什么都没动：{e}"))?;
    // 别的 git 正写着（编辑器隔一会儿就看一次）的等一等再来。占着的是分支的，文件已经写好了：再来一次就接着做完
    let (mut done, mut begun) = (None, false);
    for left in (0..LOCKED).rev() {
        done = git_apart(&r.repo, &args);
        let busy = |what: &str| done.as_ref().is_some_and(|x| locked(x) && x.err.contains(what));
        begun |= !busy("index.lock");
        if left == 0 || !busy(".lock") {
            break;
        }
        sleep(1.0);
    }
    if !begun {
        let lock = home_tilde(&lock_of(&r.repo).unwrap_or_default());
        return Err(format!(
            "没有合并，什么都没动：别的 git 一直在 {at} 里写着。等它做完，再合并一次（没有 git 在跑的，是以前断了留下的：删掉 {lock}）"
        ));
    }
    if !done.as_ref().is_some_and(|x| x.ok()) {
        if made.is_none() && has(&r.repo, "MERGE_HEAD") != Some(false) {
            if let Err(e) = long_apart(&r.repo, &["merge", "--abort"]) {
                return Err(format!("和 {now} 合到一半，没能退回去（git：{e}）：自己退回去 git -C {at} merge --abort"));
            }
            return Err(clash(now));
        }
        // 你正在改的文件它也改了：git 一行说一个，一个字都没写
        let said = done.as_ref().map_or("", |x| &x.err).lines().filter_map(|l| l.strip_prefix('\t'));
        let yours: Vec<&str> = said.map(str::trim).filter(|p| was.has(p)).collect();
        if let Some(one) = yours.first() {
            let more = if yours.len() > 1 { format!(" 等 {} 个文件", yours.len()) } else { " ".into() };
            let unseen = if was.unseen(one) { "（你让 git 别看它，git status 里没有）" } else { "" };
            return Err(format!("没有合并：{at} 里的 {one}{more}你改过、还没提交{unseen}，它也改了。先提交你的，再合并一次"));
        }
        let left = was.back(done.as_ref().map(|x| x.err.as_str()));
        let why = done.map_or_else(|| "太久没写完".to_string(), |x| format!("git：{}", why(&x)));
        return Err(match left {
            (false, _) => format!("没有合并：{why}"),
            (true, left) if left.is_empty() => {
                format!("没有合并：写到一半停下了（{why}），写了的都退回去了。先处理好它，再合并一次")
            }
            (true, left) => format!("没有合并：写到一半停下了（{why}），{}", stuck(&left, &r.repo)),
        });
    }
    if within_of(&r.repo, &own, "HEAD") == Some(true) {
        return Ok(());
    }
    Err(format!("git 说合好了，{now} 上却没有它的提交：看一眼 {at}，它的分支 {} 还在", r.branch))
}

/// 看它改了什么：从哪里和它的分支比（开始时的那个分支；没有了的是开始时的提交）
pub fn from(r: &Run) -> String {
    if known(&r.repo, &head_of(&r.onto)) {
        r.onto.clone()
    } else {
        r.base[..r.base.len().min(9)].to_string()
    }
}

/// 不要这一次的改动了：worktree 和分支都去掉，没提交的也不要了。有人正在里面开着程序的先不去
pub fn discard(r: &Run) -> Result<(), String> {
    let wt = worktree(&r.repo, &r.id);
    if let Some(who) = within::someone(&wt) {
        return Err(format!("它的文件夹里还开着 {who}：先退出它"));
    }
    if !remove(&r.repo, &wt, &r.base) {
        return Err(format!("它的文件夹没删干净：{}", home_tilde(&wt)));
    }
    let own = head_of(&r.branch);
    if ok(&r.repo, &["branch", "-D", &r.branch]) || has(&r.repo, &own) == Some(false) {
        return Ok(());
    }
    Err(format!("分支删不掉（是不是正在用着它？）：git -C {} branch -D {}", home_tilde(&r.repo), r.branch))
}

/// 续接以前：收拾掉的 worktree 在原来的地方再开一次，在它的分支上接着做。分支没有了的（合进去了、不要了、没有改动）、在别处用着的，从它最后那个
/// 提交、开始时的提交另开一个，记进记录里：不停在哪个分支上都没有的提交上，接着做的才找得到。不是单独的分支里做的、还在的不用动
pub fn restore(r: &Run) -> bool {
    if r.repo.is_empty() || path::isdir(&r.dir) {
        return true;
    }
    let wt = worktree(&r.repo, &r.id);
    if path::isdir(&wt) || !hide(&r.repo) {
        return false; // 文件夹在，里面要的那一个没有了
    }
    // 自己删掉了文件夹的：git 还记着它，同一个地方开不了
    let _ = ok(&r.repo, &["worktree", "remove", "--force", "--force", &wt]);
    let own = head_of(&r.branch);
    let add = |b: &str| long(&r.repo, &["worktree", "add", "--quiet", &wt, b]).is_ok();
    if !(known(&r.repo, &own) && add(&r.branch)) {
        let Some(tip) = [&own, &r.commit, &r.base].into_iter().find(|c| known(&r.repo, c)) else { return false };
        let name =
            if r.branch.is_empty() || known(&r.repo, &own) { name_for(&r.repo, &r.task, r.at, &r.id) } else { r.branch.clone() };
        if !ok(&r.repo, &["branch", "--no-track", &name, tip]) {
            return false;
        }
        if !add(&name) {
            let _ = ok(&r.repo, &["branch", "-D", &name]);
            return false;
        }
        record::change(&r.id, |x| {
            x.branch = name;
            true
        });
    }
    path::isdir(&r.dir)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::super::halfway::mend;
    use super::super::task;
    use super::super::within::tests::Seat;
    use super::*;
    use crate::py::shutil::TemporaryDirectory;
    use std::os::unix::fs::MetadataExt;

    fn sh(dir: &str, args: &[&str]) -> String {
        let r = git(dir, args, 30.0).unwrap();
        assert!(r.ok(), "git {args:?}: {}", r.why());
        r.out.trim().to_string()
    }

    fn put(dir: &str, file: &str, text: &str) {
        std::fs::write(path::join(dir, file), text).unwrap();
    }

    fn init(dir: &str) {
        std::fs::create_dir_all(dir).unwrap();
        sh(dir, &["init", "--quiet", "-b", "main"]);
        sh(dir, &["config", "user.email", "t@example.com"]);
        sh(dir, &["config", "user.name", "t"]);
    }

    fn repo() -> (TemporaryDirectory, String) {
        let tmp = TemporaryDirectory::new("cca-schedule.", &crate::py::fs::gettempdir()).unwrap();
        let repo = path::join(&path::realpath(&tmp.name), "repo");
        init(&repo);
        std::fs::create_dir_all(path::join(&repo, "web/src")).unwrap();
        put(&repo, "a.txt", "one\n");
        put(&repo, "web/src/b.txt", "b\n");
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "init"]);
        (tmp, repo)
    }

    /// 照仓库现在的样子定好地方
    fn plan(run: &str, what: &str, dir: &str, now: f64) -> Result<Place, String> {
        super::plan(run, what, dir, stand(dir).as_ref(), now)
    }

    /// 开好地方、会话开起来过的一次运行
    fn begun(run: &str, dir: &str) -> Run {
        let p = plan(run, run, dir, 1005.0).unwrap();
        make(&p, run).unwrap();
        let mut r = Run::new(&task::tests::task(&[180]), Some(1000.0), 1005.0);
        (r.id, r.repo, r.dir, r.branch, r.base, r.onto) = (run.into(), p.repo, p.dir, p.branch, p.base, p.onto);
        (r.state, r.up, r.began, r.over) = ("done", 1006.0, 1007.0, Some(1100.0));
        r
    }

    /// 收好改动，记下来（单元测试里没有记录的文件）
    fn kept(mut r: Run) -> Run {
        let s = save(&r, "", true, false).unwrap();
        assert_eq!(s.why, "");
        (r.commit, r.files) = (s.commit, s.files);
        r
    }

    fn here(r: &Run) -> (bool, bool) {
        (path::exists(&worktree(&r.repo, &r.id)), known(&r.repo, &head_of(&r.branch)))
    }

    #[test]
    fn names() {
        assert_eq!(slug("simplify"), "simplify");
        assert_eq!(slug("Prompt audit!  v2"), "prompt-audit-v2");
        assert_eq!(slug("整理代码"), "");
        assert_eq!(slug(&"a".repeat(80)).len(), 24);
    }

    #[test]
    fn another_git_is_writing() {
        let (_tmp, repo) = repo();
        let r = begun("0123456789abcdef", &repo);
        put(&r.dir, "new.txt", "x\n");
        let busy = |lock: String| {
            put("", &lock, "");
            std::thread::spawn(move || {
                sleep(1.2);
                std::fs::remove_file(lock).unwrap();
            })
        };
        let free = busy(path::join(&r.dir, &sh(&r.dir, &["rev-parse", "--git-path", "index.lock"])));
        let r = kept(r);
        free.join().unwrap();
        assert_eq!(r.files, 1);
        // 你那边的编辑器正看着仓库的时候合并：等一等
        let free = busy(path::join(&repo, ".git/index.lock"));
        assert_eq!(merge(&r), Ok("main".into()));
        free.join().unwrap();
        let err = "fatal: Unable to create 'x/index.lock': File exists.\n\nAnother git process seems to be running\nremove the file manually to continue.\n";
        assert_eq!(why(&Ran { rc: 128, out: String::new(), err: err.into() }), "Unable to create 'x/index.lock': File exists.");
    }

    #[test]
    fn a_run_in_its_own_branch() {
        let (_tmp, repo) = repo();
        // 仓库里还没提交的改动：碰不到、也带不过去
        put(&repo, "a.txt", "mine\n");
        let mut r = Run::new(&task::tests::task(&[180]), Some(1000.0), 1005.0);
        let p = plan(&r.id, "simplify", &path::join(&repo, "web/src"), 1005.0).unwrap();
        // 仓库的钩子一个都不跑
        for hook in ["post-checkout", "pre-commit", "commit-msg", "post-commit", "post-merge"] {
            let file = path::join_all(&[&repo, ".git/hooks", hook]);
            std::fs::write(&file, format!("#!/bin/sh\necho {hook} >> \"$(git rev-parse --git-common-dir)/ran\"\nexit 1\n"))
                .unwrap();
            crate::py::fs::chmod(&file, 0o755).unwrap();
        }
        make(&p, &r.id).unwrap();
        assert!(
            p.branch.starts_with("cca-schedule/simplify-1970") && p.dir.ends_with(&format!("{NEST}/{}/web/src", r.id)),
            "{p:?}"
        );
        assert_eq!(std::fs::read_to_string(path::join(&p.dir, "../../a.txt")).unwrap(), "one\n");
        assert_eq!(sh(&repo, &["status", "--porcelain"]), "M a.txt", "worktree 不出现在仓库的 status 里");
        (r.repo, r.dir, r.branch, r.base) = (p.repo.clone(), p.dir.clone(), p.branch.clone(), p.base.clone());
        (r.onto, r.files) = (p.onto.clone(), 2);
        assert_eq!(r.onto, "main");
        // 什么都没改
        assert_eq!(save(&r, "", true, false), Some(Saved::default()));
        // 改一个、加一个：提交到分支
        put(&p.dir, "b.txt", "b2\n");
        put(&p.dir, "c.txt", "c\n");
        let s = save(&r, "合并了两处重复的代码", true, false).unwrap();
        assert_eq!((s.files, s.why.as_str()), (2, ""), "{s:?}");
        assert!(!s.commit.is_empty());
        let said = sh(&repo, &["log", "-1", "--format=%s", &p.branch]);
        assert_eq!(said, format!("定时任务 {}：合并了两处重复的代码", r.name));
        assert_eq!(sh(&repo, &["rev-parse", "--abbrev-ref", "HEAD"]), "main", "不切你的分支");
        // 同一分钟再开一次：分支名不撞
        let again = plan("ffff000011112222", "simplify", &repo, 1005.0).unwrap();
        assert!(again.branch.ends_with("-ffff"), "{again:?}");
        make(&again, "ffff000011112222").unwrap();
        undo(&again, "ffff000011112222");
        assert!(!known(&repo, &head_of(&again.branch)) && !path::exists(&again.dir));
        // 收拾掉以后续接：在原来的地方照分支再开
        assert!(remove(&repo, &worktree(&repo, &r.id), &r.base));
        assert!(!path::isdir(&r.dir));
        assert!(restore(&r));
        assert_eq!(std::fs::read_to_string(path::join(&r.dir, "c.txt")).unwrap(), "c\n");
        // 合进来：切到别的分支上、你正在改同一个文件的不合，仓库还是原来的样子
        r.commit = s.commit.clone();
        sh(&repo, &["switch", "--quiet", "-c", "other"]);
        assert!(merge(&r).unwrap_err().contains("现在在分支 other 上，这一次是从 main 开的"));
        sh(&repo, &["switch", "--quiet", "main"]);
        put(&repo, "web/src/b.txt", "我的\n");
        assert!(merge(&r).unwrap_err().contains("先提交你的"));
        sh(&repo, &["commit", "--quiet", "-am", "我改的"]);
        let was = sh(&repo, &["rev-parse", "HEAD"]);
        assert!(merge(&r).unwrap_err().contains("和 main 上现在的代码有冲突"));
        assert_eq!((sh(&repo, &["rev-parse", "HEAD"]), sh(&repo, &["status", "--porcelain"])), (was, String::new()));
        // 撞上的那一处退回去：合得进来，worktree 和分支收掉；续接时照合进来的那个提交再开，还在分支上
        sh(&repo, &["checkout", "--quiet", &r.base, "--", "web/src/b.txt"]);
        sh(&repo, &["commit", "--quiet", "-m", "退回去"]);
        assert_eq!(merge(&r), Ok("main".into()));
        assert_eq!(std::fs::read_to_string(path::join(&repo, "web/src/c.txt")).unwrap(), "c\n");
        assert_eq!((here(&r), path::exists(&path::join(&repo, NEST))), ((false, false), false), "空的文件夹也不留");
        assert!(merge(&r).unwrap_err().contains("没有了"));
        assert!(restore(&r));
        assert_eq!(std::fs::read_to_string(path::join(&r.dir, "b.txt")).unwrap(), "b2\n");
        assert_eq!(current(&r.dir).as_deref(), Some(r.branch.as_str()));
        // 不要了：分支早就没有了也算成
        assert_eq!((discard(&r), here(&r)), (Ok(()), (false, false)));
        assert_eq!(discard(&r), Ok(()));
        assert!(!path::exists(&path::join(&repo, ".git/ran")), "跑了仓库的钩子");
    }

    #[test]
    fn what_you_did_with_git() {
        let (_tmp, repo) = repo();
        let made = |run: &str, file: &str| {
            let r = begun(run, &repo);
            put(&r.dir, file, "x\n");
            kept(r)
        };
        let (one, two) = (made("aaaa000011112222", "1.txt"), made("bbbb000011112222", "2.txt"));
        assert_eq!((settle(&one).as_str(), here(&one)), ("", (true, true)), "还没处理");
        // 切过去看一眼：不算合进去了
        remove(&repo, &worktree(&repo, &one.id), &one.base);
        sh(&repo, &["switch", "--quiet", &one.branch]);
        assert_eq!((settle(&one).as_str(), here(&one).1), ("", true));
        assert!(discard(&one).unwrap_err().contains("是不是正在用着它"));
        sh(&repo, &["switch", "--quiet", "main"]);
        // 自己合进去了、分支还在：认出来，分支和 worktree 收掉；再问一次（分支没有了）也还是合进去了
        sh(&repo, &["merge", "--quiet", "--no-edit", &one.branch]);
        assert_eq!((settle(&one).as_str(), here(&one)), ("merged", (false, false)));
        assert_eq!(settle(&one), "merged");
        // 自己删掉了分支；仓库挪走了（移动硬盘没插着）的不算
        assert_eq!(settle(&Run { repo: format!("{repo}-away"), ..two.clone() }), "");
        assert!(remove(&repo, &two.dir, &two.base));
        sh(&repo, &["branch", "-D", &two.branch]);
        assert_eq!(settle(&two), "gone");
        // 早就说过怎么处理的、没有改动的：不看
        assert_eq!(settle(&Run { fate: "dropped".into(), ..two.clone() }), "dropped");
        assert_eq!(settle(&Run { files: 0, ..two }), "");
        // 改动没提交成的：还在等你，不算合进去了
        let three = Run { files: 1, ..begun("cccc000011112222", &repo) };
        assert_eq!((settle(&three).as_str(), here(&three)), ("", (true, true)));
    }

    #[test]
    fn rewritten_since() {
        let (_tmp, repo) = repo();
        put(&repo, "a.txt", "写错了的\n");
        sh(&repo, &["commit", "--quiet", "-am", "要改掉的提交"]);
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "n.txt", "x\n");
        let r = kept(r);
        // 开始以后改写了那个提交：直接合会把它带回来
        put(&repo, "a.txt", "改好的\n");
        sh(&repo, &["commit", "--quiet", "--amend", "-am", "改好了"]);
        let why = merge(&r).unwrap_err();
        assert!(why.contains("main 改写过") && why.ends_with(&format!("{}..{}", &r.base[..9], r.branch)), "{why}");
        assert_eq!(sh(&repo, &["log", "--format=%s", "-1"]), "改好了");
        sh(&repo, &["cherry-pick", &format!("{}..{}", r.base, r.branch)]);
        assert!(path::exists(&path::join(&repo, "n.txt")));
    }

    /// 自己收拾时丢不了东西
    #[test]
    fn nothing_is_lost() {
        let (_tmp, repo) = repo();
        let keeps = |r: &Run, why: &str| {
            clear(r);
            assert_eq!(here(r), (true, true), "{why}");
        };
        // 没提交的改动、里面另外克隆的仓库
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "new.txt", "x\n");
        keeps(&r, "没提交的");
        std::fs::remove_file(path::join(&r.dir, "new.txt")).unwrap();
        let clone = path::join(&r.dir, "sp ace/dep");
        init(&clone);
        put(&clone, "d.txt", "d\n");
        sh(&clone, &["add", "-A"]);
        sh(&clone, &["commit", "--quiet", "-m", "d"]);
        keeps(&r, "里面的仓库");
        put(&r.dir, "new.txt", "x\n");
        let s = save(&r, "", true, false).unwrap();
        assert!(s.why.starts_with("sp ace/dep 没有提交，还在 ") && s.files == 1, "{s:?}");
        assert_eq!(sh(&repo, &["show", "--name-only", "--format=", &r.branch]), "new.txt", "只提交了别的");
        let r = Run { commit: s.commit, files: s.files, ..r };
        assert!(merge(&r).unwrap_err().contains("还有没提交的改动"));
        // 有人在里面开着程序：自己收拾的、点了不要了的都先留着
        std::fs::remove_dir_all(path::join(&r.dir, "sp ace")).unwrap();
        let seat = Seat::in_dir(&r.dir);
        keeps(&r, "有人在里面");
        assert!(discard(&r).unwrap_err().contains("还开着 sleep（"));
        drop(seat);
        // 还没处理的：文件夹去掉，分支留着；文件夹是自己删掉的也一样
        clear(&r);
        assert_eq!(here(&r), (false, true));
        assert!(restore(&r));
        std::fs::remove_dir_all(&r.dir).unwrap();
        clear(&r);
        assert_eq!(here(&r), (false, true));
        // 里面有只读的文件夹（Go 的模块缓存这些）：一样去得干净
        assert!(restore(&r));
        std::fs::create_dir_all(path::join(&r.dir, "mod/x")).unwrap();
        put(&r.dir, "mod/x/f", "");
        ["mod/x", "mod"].iter().for_each(|d| crate::py::fs::chmod(&path::join(&r.dir, d), 0o555).unwrap());
        assert_eq!((discard(&r), here(&r)), (Ok(()), (false, false)));
        // 停在哪个分支上都没有的提交上：留着；有分支记着它了就能去掉
        let r = begun("bbbb000011112222", &repo);
        sh(&r.dir, &["switch", "--quiet", "--detach"]);
        sh(&r.dir, &["commit", "--quiet", "--allow-empty", "-m", "没有分支"]);
        keeps(&r, "哪个分支上都没有的提交");
        sh(&r.dir, &["branch", "mine"]);
        clear(&r);
        assert_eq!((here(&r), known(&repo, "refs/heads/mine")), ((false, false), true));
        // 会话没开起来过的：检出到一半断了也直接去掉
        let r = Run { up: 0.0, began: 0.0, ..begun("cccc000011112222", &repo) };
        put(&r.dir, "a.txt", "检出到一半\n");
        sh(&repo, &["worktree", "lock", &r.dir]);
        clear(&r);
        assert_eq!(here(&r), (false, false));
    }

    /// 里面还有别的 worktree：协作的队员的、工具自己开的
    #[test]
    fn worktrees_inside() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        let (one, two) = (path::join(&r.dir, ".cca-swarm/w1"), path::join(&r.dir, ".claude/worktrees/x"));
        assert!(repo_git::add_worktree(&r.dir, &one, "swarm/a/w1", "HEAD").is_ok());
        sh(&r.dir, &["worktree", "add", "--quiet", "-b", "worktree-x", &two, "HEAD"]);
        // 它们自己的改动不算这一次的，也不提交进来：没合进来的说在哪里；去掉文件夹会丢的，就留着
        let said = |r: &Run| {
            let s = save(r, "", true, false).unwrap();
            assert_eq!((s.commit.as_str(), s.files), ("", 0), "{s:?}");
            s.why
        };
        assert_eq!(said(&r), "");
        put(&one, "1.txt", "x\n");
        assert_eq!(said(&r), format!("队员 w1 的改动没合进来，在 {} 里（没提交）", home_tilde(&one)));
        clear(&r);
        assert_eq!(here(&r), (true, true));
        sh(&one, &["add", "-A"]);
        sh(&one, &["commit", "--quiet", "-m", "队员的"]);
        assert_eq!(said(&r), "队员 w1 的改动没合进来，在分支 swarm/a/w1 上");
        put(&two, "2.txt", "x\n");
        let both = said(&r);
        let parts: Vec<&str> = both.split('；').collect();
        assert!(parts.len() == 2 && parts.contains(&"队员 w1 的改动没合进来，在分支 swarm/a/w1 上"), "{both}");
        assert!(parts.iter().any(|p| p.starts_with("另开的 x 的改动没合进来，在 ")), "{both}");
        std::fs::remove_file(path::join(&two, "2.txt")).unwrap();
        clear(&r);
        assert_eq!((here(&r), path::exists(&one)), ((false, false), false));
        let (kept, free) = (known(&repo, "refs/heads/swarm/a/w1"), known(&repo, "refs/heads/worktree-x"));
        assert!(kept && free, "有提交的、不是 cca 开的分支留着");
        assert_eq!(sh(&repo, &["worktree", "list"]).lines().count(), 1);
        // 队员什么都没做的：分支一起去掉
        let r = begun("bbbb000011112222", &repo);
        assert!(repo_git::add_worktree(&r.dir, &path::join(&r.dir, ".cca-swarm/w2"), "swarm/b/w2", "HEAD").is_ok());
        clear(&r);
        assert!(!known(&repo, "refs/heads/swarm/b/w2"));
        // 领队合进来了的、照着挑过来的：不用说
        for how in [["merge", "--quiet", "--no-edit"], ["cherry-pick", "--no-edit", "--allow-empty"]] {
            let r = begun(&how[0].chars().cycle().filter(|c| c.is_ascii_hexdigit()).take(16).collect::<String>(), &repo);
            let (at, branch) = (path::join(&r.dir, ".cca-swarm/w"), format!("swarm/{}/w", how[0]));
            assert!(repo_git::add_worktree(&r.dir, &at, &branch, "HEAD").is_ok());
            put(&at, "1.txt", how[0]);
            sh(&at, &["add", "-A"]);
            sh(&at, &["commit", "--quiet", "-m", "队员的"]);
            put(&r.dir, "own.txt", "x\n");
            assert!(save(&r, "", true, false).unwrap().why.starts_with("队员 w 的改动没合进来"));
            sh(&r.dir, &[&how[..], &[&branch]].concat());
            assert_eq!(save(&r, "", true, false).map(|s| (s.why, s.files)), Some((String::new(), 2)), "{how:?}");
        }
        // 这一次自己也改了东西的：里面开的 worktree 不跟着提交成一个编号，它自己 `git add`、提交进来了的拿出去；照规矩加的子模块留着
        let r = begun("cccc000011112222", &repo);
        sh(&r.dir, &["worktree", "add", "--quiet", "--detach", &path::join(&r.dir, "old/tree"), "HEAD"]);
        // 被忽略的那个（协作的队员的文件夹写进了 info/exclude）：在也不碍着别的提交
        assert!(repo_git::add_worktree(&r.dir, &path::join(&r.dir, ".cca-swarm/w3"), "swarm/c/w3", "HEAD").is_ok());
        put(&r.dir, "1.txt", "x\n");
        let all = |r: &Run| sh(&repo, &["diff", "--name-only", &r.base, &r.branch]).replace('\n', " ");
        assert_eq!((save(&r, "", true, false).unwrap().why, all(&r)), (String::new(), "1.txt".into()));
        sh(&r.dir, &["add", "-A"]);
        sh(&r.dir, &["commit", "--quiet", "-m", "它自己提交的"]);
        assert_eq!(all(&r), "1.txt old/tree");
        let s = save(&r, "", true, false).unwrap();
        assert_eq!((s.why.as_str(), s.files, all(&r)), ("", 1, "1.txt".into()));
        sh(&r.dir, &["-c", "protocol.file.allow=always", "submodule", "--quiet", "add", &repo, "libs/dep"]);
        let s = save(&r, "", true, false).unwrap();
        assert_eq!((s.why.as_str(), all(&r)), ("", ".gitmodules 1.txt libs/dep".into()));
    }

    /// 在 dir 里开协作的一个队员，返回它的 worktree
    fn member(dir: &str, name: &str) -> String {
        let at = path::join_all(&[dir, repo_git::NEST, name]);
        assert!(repo_git::add_worktree(dir, &at, &format!("swarm/a/{name}"), "HEAD").is_ok());
        at
    }

    /// 领队要的队员的改动：提交好、合进这一次的分支；有冲突的写在文件里，改好就行，写不进去的退回去
    #[test]
    fn a_lead_takes_what_its_workers_did() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        let text = |f: &str| std::fs::read_to_string(path::join(&r.dir, f)).unwrap();
        let [one, two, three] = ["w1", "w2", "w3"].map(|name| member(&r.dir, name));
        assert_eq!(take(&repo, &one, "w1", "一"), None, "不在一次运行的 worktree 里：只提交到它的分支");
        // 领队自己也改着别的；它自己提交过的也合进来
        put(&r.dir, "own.txt", "领队的\n");
        put(&one, "1.txt", "队员一\n");
        sh(&one, &["add", "-A"]);
        sh(&one, &["commit", "--quiet", "-m", "它自己提交的"]);
        put(&one, "a.txt", "队员一\n");
        assert_eq!(taken(&r, &one, "w1", "一"), Ok(sh(&one, &["rev-parse", "--short", "HEAD"])));
        assert_eq!((text("1.txt"), text("a.txt"), text("own.txt")), ("队员一\n".into(), "队员一\n".into(), "领队的\n".into()));
        assert_eq!(pending(&r.dir, &[]), Some(Vec::new()));
        // 改了同一行的：两边的都写在文件里，没改好以前别的先不合
        put(&two, "a.txt", "队员二\n");
        let why = taken(&r, &two, "w2", "二").unwrap_err();
        assert!(why.contains("也合进来了，和你这里的有冲突，写在 a.txt 里") && text("a.txt").contains("<<<<<<< "), "{why}");
        put(&three, "3.txt", "队员三\n");
        std::fs::remove_file(path::join(&three, "a.txt")).unwrap();
        assert!(taken(&r, &three, "w3", "三").unwrap_err().contains("还有冲突没解完"));
        put(&r.dir, "a.txt", "两边的\n");
        // 一边删了一边改了：文件里写不了，退回去，一样都不留；改好了的那一次这时候也做完了
        let why = taken(&r, &three, "w3", "三").unwrap_err();
        assert!(why.ends_with("没有合进你这里：和你这里的有冲突（a.txt），照 swarm_diff 自己改好"), "{why}");
        assert_eq!((merging(&r.dir), text("a.txt"), path::exists(&path::join(&r.dir, "3.txt"))), (false, "两边的\n".into(), false));
        let s = save(&r, "", true, false).unwrap();
        assert_eq!((s.why.as_str(), s.files), ("队员 w3 的改动没合进来，在分支 swarm/a/w3 上", 3));
        assert!(merge(&Run { commit: s.commit, files: s.files, ..r.clone() }).is_ok());
        assert_eq!(std::fs::read_to_string(path::join(&repo, "a.txt")).unwrap(), "两边的\n");
    }

    /// 队员自己合并过的：只写在合并那个提交里的也说；合进来的都是领队这边的，不说
    #[test]
    fn merges_a_worker_made() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        let all = ["w1", "w2"].map(|name| member(&r.dir, name));
        put(&r.dir, "own.txt", "领队的\n");
        sh(&r.dir, &["add", "own.txt"]);
        sh(&r.dir, &["commit", "--quiet", "-m", "领队的"]);
        for at in &all {
            sh(at, &["merge", "--quiet", "--no-ff", "--no-commit", &r.branch]);
        }
        put(&all[0], "more.txt", "顺手改的\n");
        sh(&all[0], &["add", "more.txt"]);
        for at in &all {
            sh(at, &["commit", "--quiet", "-m", "合进来"]);
        }
        let said = apart(&r.dir, &trees(&repo, &r.dir).unwrap(), "没合进来，在");
        assert_eq!(said, "队员 w1 的改动没合进来，在分支 swarm/a/w1 上");
    }

    /// 合不进来的说清楚，领队这边一个字都没动：队员那里合并到一半，照你的规矩合的文件有冲突
    #[test]
    fn what_a_lead_cannot_take() {
        let (_tmp, repo) = repo();
        put(&repo, ".gitattributes", "*.lock merge=mine\n");
        put(&repo, "x.lock", "0\n");
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "规矩"]);
        sh(&repo, &["config", "merge.mine.driver", "git merge-file %A %O %B"]);
        let r = begun("aaaa000011112222", &repo);
        let [one, two, three] = ["w1", "w2", "w3"].map(|name| member(&r.dir, name));
        let text = |f: &str| std::fs::read_to_string(path::join(&r.dir, f)).unwrap();
        // 队员自己把 main 合进来、没解完：带着记号的文件不提交
        put(&one, "a.txt", "队员一\n");
        sh(&one, &["commit", "--quiet", "-am", "队员的"]);
        put(&repo, "a.txt", "main 上的\n");
        sh(&repo, &["commit", "--quiet", "-am", "main"]);
        assert!(!ok(&one, &["merge", "--quiet", "main"]));
        let (tip, was) = (sh(&one, &["rev-parse", "HEAD"]), text("a.txt"));
        assert!(taken(&r, &one, "w1", "一").unwrap_err().starts_with("没有提交：w1 那里合并到一半，还有冲突没解完"));
        assert_eq!((sh(&one, &["rev-parse", "HEAD"]), merging(&one), text("a.txt")), (tip, true, was));
        put(&one, "a.txt", "两边的\n");
        assert!(taken(&r, &one, "w1", "一").is_ok());
        assert_eq!(text("a.txt"), "两边的\n");
        // 不按文本合的：改好了文件也看不出来，领队又 `git add` 不了。不留一半，后面的才合得进来
        put(&r.dir, "x.lock", "领队\n");
        put(&two, "x.lock", "队员二\n");
        let why = taken(&r, &two, "w2", "二").unwrap_err();
        assert!(why.ends_with("没有合进你这里：和你这里的有冲突（x.lock），照 swarm_diff 自己改好"), "{why}");
        assert_eq!((merging(&r.dir), text("x.lock").as_str()), (false, "领队\n"));
        put(&three, "3.txt", "队员三\n");
        assert!(taken(&r, &three, "w3", "三").is_ok());
        assert_eq!(text("3.txt"), "队员三\n");
        // 没点名的文件仓库也可以另外定怎么合
        assert_eq!((marker(&r.dir, "a.txt"), marker(&r.dir, "x.lock")), (Some(7), None));
        sh(&repo, &["config", "merge.default", "binary"]);
        assert_eq!(marker(&r.dir, "a.txt"), None);
        // 记号长一点的（里面那一层）也认，短的、后面没有空格的不算
        for (line, is) in
            [("<<<<<<< a", true), (">>>>>>>> b", true), ("<<<<<< a", false), ("<<<<<<<a", false), (" <<<<<<< a", false)]
        {
            put(&r.dir, "m.txt", &format!("x\n{line}\n"));
            assert_eq!(marked(&r.dir, "m.txt", 7), is, "{line}");
        }
    }

    /// 领队换了分支以后要队员的改动：自己新开的带回来，停在你的分支上的不往那里写；做完以后有人接着用的不动它
    #[test]
    fn taking_from_another_branch() {
        let (_tmp, repo) = repo();
        sh(&repo, &["switch", "--quiet", "-c", "mine"]);
        sh(&repo, &["commit", "--quiet", "--allow-empty", "-m", "我的"]);
        sh(&repo, &["switch", "--quiet", "main"]);
        let now = crate::py::time::time();
        let r = Run { at: now + 60.0, ..begun("aaaa000011112222", &repo) };
        let one = member(&r.dir, "w1");
        put(&one, "1.txt", "队员一\n");
        sh(&r.dir, &["switch", "--quiet", "mine"]);
        put(&r.dir, "own.txt", "领队的\n");
        let why = taken(&r, &one, "w1", "一").unwrap_err();
        let id = sh(&one, &["rev-parse", "--short", "HEAD"]);
        let want = format!("提交好了（{id}），没有合进你这里：你这里换到了分支 mine 上，先切回这一次的分支 {}", r.branch);
        assert_eq!(why, want);
        assert_eq!(sh(&repo, &["log", "-1", "--format=%s", "mine"]), "我的");
        assert_eq!(pending(&r.dir, &[]), Some(vec!["own.txt".to_string()]));
        // 自己新开的：提交过的一起带回来
        sh(&r.dir, &["switch", "--quiet", &r.branch]);
        sh(&r.dir, &["switch", "--quiet", "-c", "fix/x"]);
        sh(&r.dir, &["add", "-A"]);
        sh(&r.dir, &["commit", "--quiet", "-m", "领队提交的"]);
        let r = Run { at: now - 5.0, ok: true, ..r };
        assert!(taken(&r, &one, "w1", "一").unwrap_err().contains("你这里换到了分支 fix/x 上"), "有人接着用着");
        assert!(taken(&Run { ok: false, ..r.clone() }, &one, "w1", "一").is_ok());
        assert_eq!(current(&r.dir), Some(r.branch.clone()));
        assert_eq!(differ(&repo, &["main", &r.branch]).map(|all| all.len()), Some(2));
    }

    /// 协作完了收掉队员的：会丢东西的、有人在里面的整个留着，说为什么；收掉的说哪个分支上还有提交
    #[test]
    fn putting_a_member_away() {
        let (_tmp, repo) = with_submodule("none");
        let (base, since) = (sh(&repo, &["rev-parse", "HEAD"]), crate::py::time::time() - 5.0);
        let at = |name: &str| path::join_all(&[&repo, repo_git::NEST, name]);
        let put_away = |name: &str| retire(&repo, &at(name), &format!("swarm/a/{name}"), since, &base);
        let there = |name: &str| (path::exists(&at(name)), known(&repo, &head_of(&format!("swarm/a/{name}"))));
        let save = |dir: &str| {
            sh(dir, &["add", "-A"]);
            sh(dir, &["-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "--quiet", "-m", "x"]);
        };
        let none = || Ok(Vec::new());
        // 什么都没做的：整个没了。再收一次也行
        member(&repo, "w1");
        assert_eq!((put_away("w1"), there("w1"), put_away("w1")), (none(), (false, false), none()));
        // 没提交的留着；提交了的收掉 worktree，分支留着；合过去了的，分支也收掉
        let two = member(&repo, "w2");
        put(&two, "2.txt", "x\n");
        assert_eq!((put_away("w2"), there("w2")), (Err("worktree 里有没提交的改动".into()), (true, true)));
        save(&two);
        assert_eq!((put_away("w2"), there("w2")), (Ok(vec!["swarm/a/w2".into()]), (false, true)));
        sh(&repo, &["merge", "--quiet", "--no-edit", "swarm/a/w2"]);
        assert_eq!((put_away("w2"), there("w2")), (none(), (false, false)));
        // 停在一个提交上又提交了的，哪个分支上都没有；换到别的分支上的，说那个分支
        let three = member(&repo, "w3");
        sh(&three, &["switch", "--quiet", "--detach"]);
        put(&three, "3.txt", "x\n");
        save(&three);
        assert_eq!((put_away("w3"), there("w3")), (Err("worktree 停在哪个分支上都没有的提交上".into()), (true, true)));
        sh(&three, &["switch", "--quiet", "-c", "better"]);
        assert_eq!((put_away("w3"), there("w3")), (Ok(vec!["better".into()]), (false, false)));
        // 有人在里面开着
        let four = member(&repo, "w4");
        let seat = Seat::in_dir(&four);
        assert!(put_away("w4").unwrap_err().starts_with("里面还开着 sleep（"));
        drop(seat);
        // 子模块里提交了、没推送；里面自己又开了 worktree 的，那里的也看
        submodule(&four, &["update", "--init", "libs/dep"]);
        put(&path::join(&four, "libs/dep"), "l.txt", "改了\n");
        save(&path::join(&four, "libs/dep"));
        save(&four);
        assert_eq!(put_away("w4"), Err("子模块 libs/dep 里有还没推送的提交".into()));
        let five = member(&repo, "w5");
        sh(&five, &["worktree", "add", "--quiet", "-b", "inner", "deep/tree"]);
        put(&path::join(&five, "deep/tree"), "5.txt", "x\n");
        assert!(put_away("w5").is_err() && there("w5") == (true, true));
        // 它的 .git 没有了、又写了东西进去的：往上找到的是你的仓库，不当那里什么都没有
        let six = member(&repo, "w6");
        std::fs::remove_file(path::join(&six, ".git")).unwrap();
        put(&six, "6.txt", "x\n");
        assert_eq!((put_away("w6"), path::exists(&path::join(&six, "6.txt"))), (Err("没能读出 worktree 里还有什么".into()), true));
    }

    /// 你自己删掉了这一次的文件夹（连同上面那一层）：里面队员的，git 还记着，也去掉；有提交的分支留着
    #[test]
    fn folders_deleted_by_hand() {
        for all in [false, true] {
            let (_tmp, repo) = repo();
            let r = begun("aaaa000011112222", &repo);
            member(&r.dir, "w1");
            let two = member(&r.dir, "w2");
            put(&two, "2.txt", "x\n");
            sh(&two, &["add", "-A"]);
            sh(&two, &["commit", "--quiet", "-m", "队员的"]);
            let wt = worktree(&repo, &r.id);
            std::fs::remove_dir_all(if all { path::dirname(&wt) } else { wt }).unwrap();
            clear(&r);
            assert_eq!(sh(&repo, &["worktree", "list", "--porcelain"]).matches("worktree ").count(), 1);
            assert_eq!(sh(&repo, &["branch", "--format=%(refname:short)"]), "main\nswarm/a/w2");
        }
    }

    /// 压成一个提交合过去的：提交对不上，改的已经都在那边了。没带全的不算
    #[test]
    fn squashed() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        let one = member(&r.dir, "w1");
        for n in ["1", "2"] {
            put(&one, "1.txt", n);
            put(&one, &format!("{n}.more"), n);
            sh(&one, &["add", "-A"]);
            sh(&one, &["commit", "--quiet", "-m", n]);
        }
        sh(&r.dir, &["merge", "--quiet", "--squash", "swarm/a/w1"]);
        std::fs::remove_file(path::join(&r.dir, "2.more")).unwrap();
        assert!(save(&r, "", true, false).unwrap().why.contains("队员 w1 的改动没合进来，在分支 swarm/a/w1 上"));
        put(&r.dir, "2.more", "2");
        let r = kept(r);
        assert_eq!((r.loose.as_str(), r.files), ("", 3));
        // 你也可以这样合过去（在网页上合的 PR 多半是）：认出来，之后你又改了别的也认得
        put(&repo, "own.txt", "x\n");
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "我的"]);
        assert_eq!((settle(&r).as_str(), here(&r)), ("", (true, true)));
        sh(&repo, &["merge", "--quiet", "--squash", &r.branch]);
        sh(&repo, &["commit", "--quiet", "-m", "压成一个"]);
        sh(&repo, &["rm", "--quiet", "own.txt"]);
        sh(&repo, &["commit", "--quiet", "-m", "又改了"]);
        assert_eq!((settle(&r).as_str(), here(&r)), ("merged", (false, false)));
    }

    /// 说过怎么处理以后，同一个会话里接着又改了的：重新等你定，收拾时不当处理过的删掉
    #[test]
    fn going_on_after_you_merged() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "1.txt", "x\n");
        let mut r = kept(r);
        sh(&repo, &["merge", "--quiet", "--no-edit", &r.branch]);
        let seat = Seat::in_dir(&r.dir);
        r.fate = settle(&r);
        assert_eq!((r.fate.as_str(), here(&r)), ("merged", (true, true)), "会话还开着：文件夹、分支都留着");
        // 接着聊、没有再改的：还是合并了，改了几个文件照原来记的
        r.gained(&save(&r, "", true, true).unwrap());
        assert_eq!((r.fate.as_str(), r.files), ("merged", 1));
        put(&r.dir, "2.txt", "x\n");
        put(&r.dir, "3.txt", "x\n");
        r.gained(&save(&r, "", true, true).unwrap());
        assert_eq!((r.waits(), r.files), (true, 2), "只算后来改的");
        drop(seat);
        clear(&r);
        assert_eq!(here(&r), (false, true));
        assert_eq!((merge(&r), here(&r).1, path::exists(&path::join(&repo, "3.txt"))), (Ok("main".into()), false, true));
    }

    /// 文件夹还在、已经不是 worktree 了（你收掉了它，里面还开着的程序又往这里写了东西）：碰不到你的仓库
    #[test]
    fn not_a_worktree_any_more() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "1.txt", "x\n");
        let r = kept(r);
        sh(&repo, &["merge", "--quiet", "--no-edit", &r.branch]);
        sh(&repo, &["worktree", "remove", &r.dir]);
        std::fs::create_dir_all(&r.dir).unwrap();
        put(&r.dir, "late.txt", "x\n");
        put(&repo, "a.txt", "mine\n");
        let yours = || (current(&repo), sh(&repo, &["rev-parse", "HEAD"]), sh(&repo, &["status", "--porcelain"]));
        let was = yours();
        let s = save(&r, "", true, false).unwrap();
        assert!(s.why.starts_with("没能读出它改了什么，都还在 ") && (&s.commit, s.files) == (&r.commit, 1), "{s:?}");
        clear(&Run { fate: "merged".into(), ..r.clone() });
        assert_eq!((yours(), was.0.as_deref()), (was.clone(), Some("main")));
        assert!(path::exists(&path::join(&r.dir, "late.txt")), "后来写进去的留着");
    }

    /// 合并到一半、冲突没解完的不提交：提交了看上去就像解好了
    #[test]
    fn half_merged() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "a.txt", "它的\n");
        let r = kept(r);
        put(&repo, "a.txt", "我的\n");
        put(&repo, "m.txt", "x\n");
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "我改的"]);
        assert!(!ok(&r.dir, &["merge", "--quiet", "--no-edit", "main"]));
        let why = |done: bool| save(&r, "", done, false).unwrap().why;
        assert!([false, true].into_iter().all(|d| why(d).starts_with("合并到一半，还有冲突没解完")));
        assert_eq!(sh(&repo, &["rev-parse", &r.branch]), r.commit);
        // 改好了、没 `git add` 的照常提交，把合并做完；这一轮没做完的说不准，还是不提交
        put(&r.dir, "a.txt", "两边的\n");
        assert!(!why(false).is_empty());
        let s = save(&r, "", true, false).unwrap();
        assert_eq!((s.why.as_str(), s.files), ("", 1), "你那边改的不算它改的");
        assert_eq!(sh(&r.dir, &["rev-list", "--parents", "-n", "1", "HEAD"]).split(' ').count(), 3);
        assert_eq!(merge(&r), Ok("main".into()));
        assert_eq!(std::fs::read_to_string(path::join(&repo, "a.txt")).unwrap(), "两边的\n");
    }

    /// git 在文件里留不了记号的冲突：没 `git add` 的就是还没定留哪一份，不替它定
    #[test]
    fn conflicts_without_marks() {
        let (_tmp, repo) = repo();
        put(&repo, ".gitattributes", "*.lock -merge\n*.big conflict-marker-size=20\n");
        let text = |who: &str, file: &str| if file == "bin" { format!("{who}\0\n") } else { format!("{who}\n") };
        let all = ["bin", "deps.lock", "gone.txt", "size.big"];
        let each = |dir: &str, who: &str| all.iter().for_each(|f| put(dir, f, &text(who, f)));
        each(&repo, "原来的");
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "几种文件"]);
        let r = begun("aaaa000011112222", &repo);
        each(&r.dir, "它的");
        let r = kept(r);
        each(&repo, "我的");
        sh(&repo, &["rm", "--quiet", "-f", "gone.txt"]);
        sh(&repo, &["commit", "--quiet", "-am", "我改的"]);
        assert!(!ok(&r.dir, &["merge", "--quiet", "--no-edit", "main"]));
        let why = || save(&r, "", true, false).unwrap().why;
        let left = || clashes(&r.dir, true);
        assert_eq!((left(), clashes(&r.dir, false)), (4, 4));
        // 只有照行合的那个看得出改好了没有；少去掉一边的记号也还没好
        let marked = std::fs::read_to_string(path::join(&r.dir, "size.big")).unwrap();
        assert!(marked.starts_with(&"<".repeat(20)), "{marked}");
        put(&r.dir, "size.big", &format!("两边的\n{}", marked.lines().last().unwrap()));
        assert_eq!(left(), 4);
        put(&r.dir, "size.big", "两边的\n");
        put(&r.dir, "deps.lock", "它改过的\n");
        assert_eq!((left(), why().starts_with("合并到一半，还有冲突没解完")), (3, true));
        assert_eq!(sh(&repo, &["rev-parse", &r.branch]), r.commit, "没有替它提交");
        // 一个个定了：剩下的都 `git add` 过，就把合并做完
        sh(&r.dir, &["add", "bin", "deps.lock"]);
        assert_eq!(left(), 1);
        sh(&r.dir, &["rm", "--quiet", "gone.txt"]);
        assert_eq!((left(), why().as_str()), (0, ""));
        let r = gather(&r).unwrap();
        assert_eq!(merge(&r), Ok("main".into()));
        assert_eq!(std::fs::read_to_string(path::join(&repo, "size.big")).unwrap(), "两边的\n");
        assert!(!path::exists(&path::join(&repo, "gone.txt")));
    }

    /// 你那边让 git 忽略的文件：合并碰不到，要换掉它们的不合
    #[test]
    fn your_ignored_files_stay() {
        let (_tmp, repo) = repo();
        put(&repo, ".gitignore", "node_modules/\nnotes.md\ncache\nlocal.txt\n");
        std::fs::create_dir(path::join(&repo, "d")).unwrap();
        ["d/t.txt", "conf.txt", "old.txt"].iter().for_each(|f| put(&repo, f, "原来的\n"));
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "几个文件"]);
        std::fs::create_dir_all(path::join(&repo, "node_modules/dep")).unwrap();
        let yours = ["node_modules/dep/i.js", "notes.md", "cache", "d/local.txt"];
        yours.iter().for_each(|f| put(&repo, f, "我的\n"));
        // 把你装好的依赖链过来用的：不算它改的，也不提交；它自己提交了的拿出去。链到里面的照常提交
        let r = begun("aaaa000011112222", &repo);
        let link = |to: &str, at: &str| std::os::unix::fs::symlink(to, path::join(&r.dir, at)).unwrap();
        link(&path::join(&repo, "node_modules"), "node_modules");
        assert_eq!(save(&r, "", true, false), Some(Saved::default()));
        link("../../../node_modules", "web/node_modules");
        put(&r.dir, "a.txt", "two\n");
        link("a.txt", "b.txt");
        sh(&r.dir, &["add", "-A"]);
        sh(&r.dir, &["commit", "--quiet", "-m", "它自己提交的"]);
        let r = kept(r);
        assert_eq!(sh(&repo, &["diff", "--name-only", &r.base, &r.branch]), "a.txt\nb.txt");
        assert_eq!((r.files, merge(&r), here(&r)), (2, Ok("main".into()), (false, false)));
        // 你那边后来加的链接、仓库：它把你的合进来解冲突时不拿出去（合过去就是删掉你的），合并还没提交的也一样
        for (run, whole) in [("1111000011112222", true), ("2222000011112222", false)] {
            let r = begun(run, &repo);
            put(&r.dir, "a.txt", run);
            let r = kept(r);
            let (far, lib) = (format!("far{}", &run[..1]), format!("lib{}", &run[..1]));
            std::os::unix::fs::symlink("../elsewhere", path::join(&repo, &far)).unwrap();
            init(&path::join(&repo, &lib));
            sh(&path::join(&repo, &lib), &["commit", "--quiet", "--allow-empty", "-m", "另一个仓库"]);
            sh(&repo, &["add", &far, &lib]);
            sh(&repo, &["commit", "--quiet", "-m", "我加的"]);
            let how = if whole { ["merge", "--quiet", "--no-edit", "main"] } else { ["merge", "--quiet", "--no-commit", "main"] };
            sh(&r.dir, &how);
            put(&r.dir, "c.txt", run);
            let r = kept(r);
            assert_eq!(sh(&repo, &["diff", "--name-only", "main", &r.branch]), "a.txt\nc.txt");
            assert_eq!((r.files, merge(&r)), (2, Ok("main".into())));
            assert!(std::fs::symlink_metadata(path::join(&repo, &far)).is_ok() && path::exists(&path::join(&repo, &lib)));
        }
        // 它也写了同名的、写在你的文件下面、把里面有你的东西的文件夹换成了文件
        let how = |run: &str, change: &dyn Fn(&str)| {
            let r = begun(run, &repo);
            change(&r.dir);
            sh(&r.dir, &["add", "--all", "--force"]);
            let (r, was) = (kept(r), sh(&repo, &["rev-parse", "HEAD"]));
            let why = merge(&r).unwrap_err();
            assert_eq!(
                (sh(&repo, &["rev-parse", "HEAD"]), sh(&repo, &["status", "--porcelain"]), here(&r).1),
                (was, String::new(), true)
            );
            why
        };
        let why = how("bbbb000011112222", &|dir| put(dir, "notes.md", "它的\n"));
        assert!(why.contains(" 里已经有 notes.md，没有提交过") && why.contains("先挪开你的"), "{why}");
        let why = how("cccc000011112222", &|dir| {
            std::fs::create_dir(path::join(dir, "cache")).unwrap();
            put(dir, "cache/1.txt", "它的\n");
            put(dir, "NOTES.md", "它的\n");
        });
        // macOS 上只差大小写的是同一个文件
        let same = path::exists(&path::join(&repo, "NOTES.md"));
        assert!(why.contains(if same { " 等 2 处，没有提交过" } else { " 里已经有 cache，没有提交过" }), "{why}");
        let why = how("dddd000011112222", &|dir| {
            std::fs::remove_dir_all(path::join(dir, "d")).unwrap();
            put(dir, "d", "它的\n");
        });
        assert!(why.contains(" 里已经有 d/local.txt，没有提交过"), "{why}");
        // 你那边后来不再提交、自己留着的：它没碰的照样合，它改过的不合
        let (calm, wrote) = (begun("eeee000011112222", &repo), begun("ffff000011112222", &repo));
        put(&calm.dir, "1.txt", "x\n");
        put(&wrote.dir, "conf.txt", "它的\n");
        let (calm, wrote) = (kept(calm), kept(wrote));
        sh(&repo, &["rm", "--quiet", "--cached", "conf.txt"]);
        put(&repo, ".gitignore", "node_modules/\nnotes.md\ncache\nlocal.txt\nconf.txt\n");
        sh(&repo, &["commit", "--quiet", "-am", "自己留着"]);
        put(&repo, "conf.txt", "我的\n");
        assert_eq!(merge(&calm), Ok("main".into()));
        assert!(merge(&wrote).unwrap_err().contains(" 里已经有 conf.txt，没有提交过"));
        for f in yours.iter().chain(&["conf.txt"]) {
            assert_eq!(std::fs::read_to_string(path::join(&repo, f)).unwrap(), "我的\n", "{f}");
        }
    }

    fn submodule(dir: &str, args: &[&str]) {
        sh(dir, &[&["-c", "protocol.file.allow=always", "submodule", "--quiet"], args].concat());
    }

    /// 带一个子模块 libs/dep 的仓库，`.gitmodules` 里写着不看它的什么
    fn with_submodule(ignore: &str) -> (TemporaryDirectory, String) {
        let (tmp, repo) = repo();
        let lib = path::join(&path::realpath(&tmp.name), "lib");
        init(&lib);
        put(&lib, "l.txt", "l\n");
        sh(&lib, &["add", "-A"]);
        sh(&lib, &["commit", "--quiet", "-m", "l"]);
        submodule(&repo, &["add", &lib, "libs/dep"]);
        sh(&repo, &["config", "--file", ".gitmodules", "submodule.libs/dep.ignore", ignore]);
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "子模块"]);
        (tmp, repo)
    }

    /// 同 [`begun`]，子模块检出来了。返回它在哪
    fn with_dep(run: &str, repo: &str) -> (Run, String) {
        let r = begun(run, repo);
        submodule(&r.dir, &["update", "--init", "libs/dep"]);
        let dep = path::join(&r.dir, "libs/dep");
        sh(&dep, &["config", "user.email", "t@example.com"]);
        sh(&dep, &["config", "user.name", "t"]);
        (r, dep)
    }

    /// 子模块里的改动：仓库里写了不看的也知道；没推送的提交合过去只是一个编号
    #[test]
    fn changes_in_a_submodule() {
        let (_tmp, repo) = with_submodule("dirty");
        let (r, dep) = with_dep("aaaa000011112222", &repo);
        // 编译出来的（里面新加的文件）照仓库写的不看
        put(&dep, "built.o", "x\n");
        assert_eq!(save(&r, "", true, false), Some(Saved::default()));
        // 改了里面的文件、没有提交
        put(&dep, "l.txt", "它改的\n");
        let s = save(&r, "", true, false).unwrap();
        assert!(s.why.starts_with("libs/dep 没有提交，还在 ") && s.files == 1, "{s:?}");
        clear(&r);
        assert_eq!(here(&r), (true, true));
        // 提交了、没推送的：先不合，文件夹也留着；推上去了就照常
        sh(&dep, &["commit", "--quiet", "-am", "它提交的"]);
        let s = save(&r, "", true, false).unwrap();
        assert!(s.why.starts_with("子模块 libs/dep 里有还没推送的提交，只在 ") && s.files == 1, "{s:?}");
        let r = Run { commit: s.commit, files: s.files, loose: s.why, ..r };
        assert!(merge(&r).unwrap_err().starts_with("还不能合并：子模块 libs/dep 里有还没推送的提交"));
        clear(&r);
        assert_eq!(here(&r), (true, true));
        sh(&dep, &["push", "--quiet", "origin", "HEAD:refs/heads/it"]);
        let r = Run { loose: String::new(), ..kept(r) };
        assert_eq!((merge(&r), here(&r)), (Ok("main".into()), (false, false)));
        submodule(&repo, &["update"]);
        assert_eq!(std::fs::read_to_string(path::join(&repo, "libs/dep/l.txt")).unwrap(), "它改的\n");
    }

    /// 子模块里写了、这一次的分支没指着的（别的分支上的，`git stash` 收起来的）：说一声，不碍着合并，文件夹留着
    #[test]
    fn work_left_in_a_submodule() {
        let (_tmp, repo) = with_submodule("all");
        // 谁把别的仓库直接 `git add` 了：没登记过的子模块，`git submodule` 见了它就不往下说
        init(&path::join(&repo, "vendor"));
        sh(&path::join(&repo, "vendor"), &["commit", "--quiet", "--allow-empty", "-m", "另一个仓库"]);
        sh(&repo, &["add", "vendor"]);
        sh(&repo, &["commit", "--quiet", "-m", "没登记的"]);
        let (r, dep) = with_dep("aaaa000011112222", &repo);
        assert_eq!(unpushed(&r.dir, r.at), Some(Vec::new()));
        sh(&dep, &["switch", "--quiet", "-c", "try"]);
        put(&dep, "l.txt", "试试\n");
        sh(&dep, &["commit", "--quiet", "-am", "试试"]);
        sh(&dep, &["switch", "--quiet", "--detach", "origin/main"]);
        put(&r.dir, "1.txt", "x\n");
        let s = save(&r, "", true, false).unwrap();
        assert!(s.why.starts_with("子模块 libs/dep 里有还没推送的提交，只在 ") && s.why.ends_with(" 里有"), "{s:?}");
        // 开始以前就有的不是它写的：只检出一个提交的、只打了标签的，远端的分支上也没有
        assert_eq!(unpushed(&r.dir, 3e9), Some(Vec::new()));
        sh(&dep, &["branch", "-D", "try"]);
        assert_eq!(unpushed(&r.dir, r.at), Some(Vec::new()));
        put(&dep, "l.txt", "收起来\n");
        sh(&dep, &["stash", "--quiet"]);
        let r = Run { commit: s.commit, files: s.files, loose: s.why, ..r };
        assert_eq!((merge(&r), here(&r)), (Ok("main".into()), (true, true)));
        sh(&dep, &["stash", "drop", "--quiet"]);
        clear(&Run { fate: "merged".into(), ..r.clone() });
        assert_eq!(here(&r), (false, false));
        // 子模块里还有子模块的：一层层往里看
        let (r, dep) = with_dep("bbbb000011112222", &repo);
        submodule(&dep, &["add", &sh(&dep, &["remote", "get-url", "origin"]), "more"]);
        let more = path::join(&dep, "more");
        sh(&more, &["-c", "user.name=t", "-c", "user.email=t@example.com", "commit", "--quiet", "--allow-empty", "-m", "里面的"]);
        assert_eq!(unpushed(&r.dir, r.at), Some(vec!["libs/dep/more".to_string()]));
    }

    /// 只换了子模块的提交：写着整个不看的，它自己提交了就算改了；你给 `git diff` 另配了不看子模块的照样收
    #[test]
    fn only_a_submodule_moved() {
        let (_tmp, repo) = with_submodule("all");
        let moved = |run: &str| {
            let (r, dep) = with_dep(run, &repo);
            put(&dep, "l.txt", run);
            sh(&dep, &["commit", "--quiet", "-am", run]);
            sh(&dep, &["push", "--quiet", "origin", &format!("HEAD:refs/heads/{run}")]);
            r
        };
        let r = moved("aaaa000011112222");
        assert_eq!(save(&r, "", true, false), Some(Saved::default()), "写着整个不看：没提交的不替它提交");
        sh(&r.dir, &["add", "--force", "libs/dep"]);
        sh(&r.dir, &["commit", "--quiet", "-m", "换了子模块"]);
        let r = kept(r);
        clear(&r);
        assert_eq!((r.files, here(&r)), (1, (false, true)));
        sh(&repo, &["config", "--file", ".gitmodules", "--unset", "submodule.libs/dep.ignore"]);
        sh(&repo, &["commit", "--quiet", "-am", "照常看"]);
        sh(&repo, &["config", "diff.ignoreSubmodules", "all"]);
        let r = kept(moved("bbbb000011112222"));
        assert_eq!((r.files, sh(&repo, &["ls-tree", "--name-only", "-r", &r.branch, "libs"])), (1, "libs/dep".into()));
        assert_eq!((merge(&r), here(&r)), (Ok("main".into()), (false, false)));
    }

    /// git 答不上来的不当「没有」：什么都不收掉，也不说合过了、没改动
    #[test]
    fn git_that_cannot_answer() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "1.txt", "x\n");
        let done = kept(r.clone());
        // 提交在，它的文件清单读不出来（正好这时候被打断的也一样）
        let tree = sh(&repo, &["rev-parse", &format!("{}^{{tree}}", done.commit)]);
        let file = path::join_all(&[&repo, ".git/objects", &tree[..2], &tree[2..]]);
        let away = format!("{file}.away");
        std::fs::rename(&file, &away).unwrap();
        assert_eq!(stock(&r), None);
        let s = save(&r, "", true, false).unwrap();
        assert!(s.why.starts_with("没能读出它改了什么，都还在 ") && (s.commit.as_str(), s.files) == ("", 0), "{s:?}");
        clear(&r);
        assert_eq!(here(&r), (true, true));
        std::fs::rename(&away, &file).unwrap();
        // 读得出来了：文件夹干净、分支上有提交，记录里却还没有：还是先留着，收进记录了才收文件夹
        clear(&r);
        assert_eq!(here(&r), (true, true));
        assert_eq!(kept(r), done);
        // 整个仓库都答不了（配置写坏了）
        let config = path::join(&repo, ".git/config");
        let was = std::fs::read(&config).unwrap();
        std::fs::write(&config, "[坏了\n").unwrap();
        assert_eq!((has(&repo, "HEAD"), more(&repo, "HEAD", "HEAD"), within_of(&repo, "HEAD", "HEAD")), (None, None, None));
        assert_eq!((handled(&done), settle(&done).as_str()), (None, ""));
        assert!(merge(&done).unwrap_err().contains("先不合并：过一会儿再试"));
        clear(&done);
        std::fs::write(&config, was).unwrap();
        assert_eq!(here(&done), (true, true));
        assert_eq!(
            (has(&repo, "HEAD"), has(&repo, "refs/heads/none"), has(&repo, &"0".repeat(40))),
            (Some(true), Some(false), Some(false))
        );
        // 分支没有了、那个提交也早被 git 清掉了：就是没有了，不一直等你处理
        assert!(remove(&repo, &done.dir, &done.base));
        sh(&repo, &["branch", "-D", &done.branch]);
        assert_eq!(settle(&Run { commit: "0".repeat(40), ..done }), "gone");
    }

    /// 会话结束以后续接着又改了的：没有宿主替它提交，合并以前先收进它的分支
    #[test]
    fn changed_after_the_session() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "1.txt", "x\n");
        let r = Run { fate: "merged".into(), ..kept(r) };
        put(&r.dir, "2.txt", "x\n");
        let seat = Seat::in_dir(&r.dir);
        assert!(gather(&r).unwrap_err().contains("还开着 sleep（"));
        drop(seat);
        let open = Run { over: None, ..r.clone() };
        assert_eq!((again(&open).files, gather(&open).unwrap().files), (1, 1), "会话还开着的归它的宿主");
        let r = gather(&r).unwrap();
        assert_eq!((r.files, r.waits(), merge(&r)), (2, true, Ok("main".into())));
        assert!(path::exists(&path::join(&repo, "2.txt")));
    }

    /// 合不成的，你的文件夹一下都没碰过：没提交的、你让 git 别看的都还在，冲突也不写进你的文件里
    #[test]
    fn a_merge_that_fails_touches_nothing() {
        let (_tmp, repo) = repo();
        let keep = |file: &str, text: &str, note: &str| {
            put(&repo, file, text);
            sh(&repo, &["add", "-A"]);
            sh(&repo, &["commit", "--quiet", "-m", note]);
        };
        keep("conf.txt", "原来的\n", "配置");
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "a.txt", "它的\n");
        let r = kept(r);
        // 你那边也有新提交；正在改的那个它也改了，另一个你让 git 别看
        keep("b.txt", "又写了\n", "我的");
        sh(&repo, &["update-index", "--assume-unchanged", "conf.txt"]);
        put(&repo, "conf.txt", "我自己的\n");
        put(&repo, "a.txt", "我正在写的\n");
        let text = |f: &str| std::fs::read_to_string(path::join(&repo, f)).unwrap();
        let now = || {
            let stamp = |f: &str| std::fs::metadata(path::join(&repo, f)).unwrap().modified().unwrap();
            ["a.txt", "b.txt", "conf.txt"].map(|f| (text(f), stamp(f)))
        };
        let was = now();
        let why = merge(&r).unwrap_err();
        assert!(why.starts_with("没有合并：") && why.contains(" 里的 a.txt 你改过、还没提交"), "{why}");
        assert_eq!(now(), was);
        sh(&repo, &["commit", "--quiet", "-am", "我改的"]);
        assert!(merge(&r).unwrap_err().contains("和 main 上现在的代码有冲突"));
        assert_eq!((now(), here(&r)), (was, (true, true)));
        // 撞上的那一处退回去：合得进来，正在改别的不碍事，历史和平常的合并一样
        sh(&repo, &["checkout", "--quiet", &r.base, "--", "a.txt"]);
        sh(&repo, &["commit", "--quiet", "-m", "退回去"]);
        put(&repo, "b.txt", "我正在写的\n");
        let head = sh(&repo, &["rev-parse", "HEAD"]);
        assert_eq!(merge(&r), Ok("main".into()));
        let said = sh(&repo, &["log", "-1", "--format=%P %s"]);
        assert_eq!(said, format!("{head} {} Merge branch '{}' into main", r.commit, r.branch));
        assert_eq!(["a.txt", "b.txt", "conf.txt"].map(text), ["它的\n", "我正在写的\n", "我自己的\n"].map(String::from));
        assert_eq!(sh(&repo, &["status", "--porcelain"]), "M b.txt");
    }

    /// git 2.38 以前不会在一边合：照平常的合，合不成的退回原来的样子
    #[test]
    fn merging_with_an_older_git() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "a.txt", "它的\n");
        let r = kept(r);
        let head = || sh(&repo, &["rev-parse", "HEAD"]);
        put(&repo, "a.txt", "我的\n");
        assert!(bring(&r, "main", &head(), None).unwrap_err().contains(" 里的 a.txt 你改过、还没提交"));
        sh(&repo, &["commit", "--quiet", "-am", "我改的"]);
        let was = head();
        assert_eq!(bring(&r, "main", &was, None), Err(clash("main")));
        assert_eq!((head(), sh(&repo, &["status", "--porcelain"])), (was, String::new()));
        sh(&repo, &["checkout", "--quiet", &r.base, "--", "a.txt"]);
        sh(&repo, &["commit", "--quiet", "-m", "退回去"]);
        let was = head();
        assert_eq!(bring(&r, "main", &was, None), Ok(()));
        assert_eq!(sh(&repo, &["log", "-1", "--format=%P"]), format!("{was} {}", r.commit));
    }

    /// 仓库里配一个过滤程序：写的时候过一遍 smudge，没跑成就写不成
    fn filter(repo: &str, name: &str, smudge: &str) {
        for (k, v) in [("clean", "cat"), ("required", "true"), ("smudge", smudge)] {
            sh(repo, &["config", &format!("filter.{name}.{k}"), v]);
        }
    }

    /// 先在一边写的那一次照写，写进你的文件夹时先跑 then、再停下
    fn second_time(repo: &str, name: &str, then: &str) {
        // 写在文件里：git 停下时会把过滤程序那一行也说出来，里面有哪个文件的名字就分不清是不是说它了
        let (flag, script) = (format!("{repo}-{name}"), format!("{repo}-{name}.sh"));
        let _ = std::fs::remove_file(&flag);
        put("", &script, &format!("if [ -e '{flag}' ]; then {then}\nexit 1; fi\ntouch '{flag}'; cat\n"));
        filter(repo, name, &format!("sh '{script}'"));
    }

    /// 仓库里现在有什么（[`NEST`] 里面的不算；文件夹是谁能看）、在哪个提交上和让 git 别看的那几个、git 说改了什么
    fn whole(repo: &str) -> (Vec<(String, String)>, String, String) {
        let (mut all, mut dirs) = (Vec::new(), vec![repo.to_string()]);
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(&d).unwrap().map(Result::unwrap) {
                let at = e.path().to_string_lossy().into_owned();
                if e.file_type().unwrap().is_file() {
                    all.push((at.clone(), std::fs::read_to_string(&at).unwrap_or_default()));
                } else if ![".git", NEST].contains(&path::basename(&at)) {
                    all.push((at.clone(), format!("{:o}", crate::py::fs::mode_of(&at).unwrap())));
                    dirs.push(at);
                }
            }
        }
        all.sort();
        let hidden = sh(repo, &["ls-files", "-v"]).lines().filter(|l| !l.starts_with("H ")).collect::<Vec<_>>().join(" ");
        (all, format!("{} {hidden}", sh(repo, &["rev-parse", "HEAD"])), sh(repo, &["status", "--porcelain"]))
    }

    /// git 记着的时间就是这几个文件现在的：你让它别看的，对不上它就当你改过
    fn stamped(repo: &str, files: &[&str]) {
        for f in files {
            let m = std::fs::metadata(path::join(repo, f)).unwrap();
            let (now, said) = (format!("ctime: {}:{}\n", m.ctime(), m.ctime_nsec()), sh(repo, &["ls-files", "--debug", "--", f]));
            assert!(said.contains(&now), "{now}{said}");
        }
    }

    /// 合并写到一半，有一个写不进去：前面写好的都退回去，不留成「你改过的」；弄好了以后合得进来
    #[test]
    fn a_merge_that_stops_half_way() {
        let (_tmp, repo) = repo();
        std::fs::create_dir(path::join(&repo, "dir")).unwrap();
        for f in ["+a.txt", "c.txt", "gone.txt", "dir/1.txt", "file", "name.txt", ".gitattributes"] {
            put(&repo, f, "# 原来的\n");
        }
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "几个文件"]);
        // 你让 git 别看的（没改过）也退得回去
        sh(&repo, &["update-index", "--assume-unchanged", "c.txt"]);
        let r = begun("aaaa000011112222", &repo);
        std::fs::create_dir_all(path::join(&r.dir, "a-new/deep")).unwrap();
        for f in ["+a.txt", "a.txt", "b.txt", "c.txt", "a-new/deep/n.txt", "a-new/deep/m.txt", "z.txt"] {
            put(&r.dir, f, "它的\n");
        }
        // 去掉了的，文件换成了文件夹的，反过来的
        for f in ["gone.txt", "file", "dir/1.txt"] {
            std::fs::remove_file(path::join(&r.dir, f)).unwrap();
        }
        std::fs::remove_dir(path::join(&r.dir, "dir")).unwrap();
        std::fs::create_dir(path::join(&r.dir, "file")).unwrap();
        put(&r.dir, "file/1.txt", "它的\n");
        put(&r.dir, "dir", "它的\n");
        // 名字只改了大小写，里面也改了
        sh(&r.dir, &["mv", "--force", "name.txt", "Name.txt"]);
        put(&r.dir, "Name.txt", "它的\n");
        // 仓库配的过滤程序跑不成（没装的 git-lfs 就是这样），写到 z.txt 停下。它的规矩也改了：照它，原来的写不成
        put(&r.dir, ".gitattributes", "*.txt filter=y\nz.txt filter=x\n");
        filter(&repo, "x", "false");
        filter(&repo, "y", "grep 它的");
        let r = kept(r);
        put(&repo, "web/src/b.txt", "我正在写的\n");
        let text = |f: &str| std::fs::read_to_string(path::join(&repo, f)).unwrap();
        let (now, side) = (|| whole(&repo), path::join_all(&[&repo, NEST, ".merge"]));
        let was = now();
        assert_eq!(was.2, "M web/src/b.txt");
        // 一直跑不成的，先在一边写的时候就知道了：你的文件一个都没碰
        let stamp = || std::fs::metadata(path::join(&repo, "a.txt")).unwrap().modified().unwrap();
        let (then, why) = (stamp(), merge(&r).unwrap_err());
        let want = "没有合并，你的文件都没动：先在一边照样写了一份，没写成（git：external filter 'false' failed";
        assert!(why.starts_with(want), "{why}");
        assert_eq!((now(), stamp(), path::exists(&side)), (was.clone(), then, false));
        // 写进你的文件夹时才跑不成的，z.txt 还写了一半（磁盘满了就是这样）
        second_time(&repo, "x", "printf 它 > z.txt");
        let why = merge(&r).unwrap_err();
        assert!(why.starts_with("没有合并：写到一半停下了（git：") && why.contains("，写了的都退回去了。"), "{why}");
        assert_eq!((now(), stamp(), path::exists(&side)), (was.clone(), then, false));
        // 它写着的时候（在下载大文件）你改了刚写好的：不碰，说是哪几个。只删掉了后半截的也是你改的
        second_time(&repo, "x", "printf '我又写的\\n' | tee a.txt b.txt > file/1.txt; printf 它 > c.txt");
        let why = merge(&r).unwrap_err();
        assert!(why.contains("），a.txt 等 5 处没能退回原来的样子：git -C "), "{why}");
        for f in ["a.txt", "b.txt", "file/1.txt"] {
            assert_eq!(text(f), "我又写的\n", "{f}");
        }
        assert_eq!(text("c.txt"), "它");
        put(&repo, "c.txt", "# 原来的\n");
        sh(&repo, &["update-index", "--no-assume-unchanged", "c.txt"]); // 动过了：还让它别看的话，合并时它说你改过
        assert_eq!((text("c.txt"), text("dir/1.txt"), here(&r)), ("# 原来的\n".into(), "# 原来的\n".into(), (true, true)));
        std::fs::remove_dir_all(path::join(&repo, "file")).unwrap();
        std::fs::remove_file(path::join(&repo, "b.txt")).unwrap();
        sh(&repo, &["checkout", "--quiet", "--", "a.txt", "file"]);
        let back = now();
        assert_eq!((back.0, back.2), (was.0, was.2));
        // 弄好了：合得进来
        filter(&repo, "x", "cat");
        assert_eq!(merge(&r), Ok("main".into()));
        assert_eq!(sh(&repo, &["status", "--porcelain"]), "M web/src/b.txt");
        assert_eq!((text("dir"), text("file/1.txt"), text("z.txt")), ("它的\n".into(), "它的\n".into(), "它的\n".into()));
    }

    /// 合并没成，你那边和原来分毫不差：自己删掉了的文件、谁能看那个文件夹、让 git 别看的标记（以后照样换得了分支）
    #[test]
    fn nothing_of_yours_changes() {
        for how in ["refused", "half", "late"] {
            let (_tmp, repo) = repo();
            for d in ["dir", "lost"] {
                std::fs::create_dir(path::join(&repo, d)).unwrap();
            }
            for f in ["dir/1.txt", "gone.txt", "lost/1.txt", "hide.txt", "skip.txt", "z.txt"] {
                put(&repo, f, "原来的\n");
            }
            sh(&repo, &["add", "-A"]);
            sh(&repo, &["commit", "--quiet", "-m", "几个文件"]);
            sh(&repo, &["switch", "--quiet", "-c", "other"]);
            for f in ["hide.txt", "skip.txt"] {
                put(&repo, f, "另一个\n");
            }
            sh(&repo, &["commit", "--quiet", "-am", "另一个"]);
            sh(&repo, &["switch", "--quiet", "main"]);
            let r = begun("aaaa000011112222", &repo);
            for f in ["a.txt", "gone.txt", "lost/1.txt", "hide.txt", "skip.txt", "z.txt"] {
                put(&r.dir, f, "它的\n");
            }
            std::fs::remove_file(path::join(&r.dir, "dir/1.txt")).unwrap();
            put(&r.dir, ".gitattributes", "z.txt filter=x\n");
            filter(&repo, "x", "cat");
            let r = kept(r);
            sh(&repo, &["update-index", "--assume-unchanged", "hide.txt"]);
            sh(&repo, &["update-index", "--skip-worktree", "skip.txt"]);
            crate::py::fs::chmod(&path::join(&repo, "dir"), 0o700).unwrap();
            std::fs::remove_file(path::join(&repo, "gone.txt")).unwrap();
            std::fs::remove_dir_all(path::join(&repo, "lost")).unwrap();
            let lock = path::join_all(&[&repo, ".git", "refs/heads/main.lock"]);
            match how {
                "refused" => put(&repo, "a.txt", "我的\n"),
                "half" => second_time(&repo, "x", "printf 它 > z.txt"),
                _ => put("", &lock, ""), // 文件、暂存区都写好了，最后那一步没成
            }
            let (was, why) = (whole(&repo), merge(&r).unwrap_err());
            let want = if how == "refused" {
                "里的 a.txt 你改过、还没提交，它也改了"
            } else {
                "，写了的都退回去了。"
            };
            assert!(why.contains(want), "{how}: {why}");
            assert_eq!(whole(&repo), was, "{how}");
            assert!(was.1.ends_with(" h hide.txt S skip.txt") && was.2.contains("D gone.txt"), "{was:?}");
            stamped(&repo, &["hide.txt", "skip.txt"]);
            // 换到这两个都不一样的分支上：没改过的，git 不说你改过
            let _ = std::fs::remove_file(&lock);
            filter(&repo, "x", "cat");
            sh(&repo, &["checkout", "--quiet", "--", "a.txt"]);
            sh(&repo, &["switch", "--quiet", "other"]);
            let text = |f: &str| std::fs::read_to_string(path::join(&repo, f)).unwrap();
            assert_eq!([text("hide.txt"), text("skip.txt")], ["另一个\n", "另一个\n"], "{how}");
            // 悄悄改着的不盖掉，说清楚为什么看不到
            sh(&repo, &["switch", "--quiet", "main"]);
            sh(&repo, &["update-index", "--assume-unchanged", "hide.txt"]);
            put(&repo, "hide.txt", "我悄悄改的\n");
            let why = merge(&r).unwrap_err();
            assert!(why.contains("里的 hide.txt 你改过、还没提交（你让 git 别看它，git status 里没有），它也改了"), "{why}");
            assert_eq!(text("hide.txt"), "我悄悄改的\n");
        }
    }

    /// 写到一半 cca 和 git 一起没了（断电、被强行结束）：下一次先退回去。你后来自己改了的不碰，又提交过的都不动
    #[test]
    fn cut_off_half_way() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        for f in ["a.txt", "b.txt", "web/src/b.txt", "z.txt"] {
            put(&r.dir, f, "它的\n");
        }
        put(&r.dir, ".gitattributes", "z.txt filter=x\n");
        filter(&repo, "x", "cat");
        let r = kept(r);
        let (own, head) = (head_of(&r.branch), sh(&repo, &["rev-parse", "HEAD"]));
        let (was, side) = (whole(&repo), path::join_all(&[&repo, NEST, ".merge"]));
        let text = |f: &str| std::fs::read_to_string(path::join(&repo, f)).unwrap();
        let cut = || {
            second_time(&repo, "x", "printf 它 > z.txt");
            let half = Aside::of(&repo, &format!("HEAD..{own}"), &own, &head).unwrap();
            half.begin().unwrap();
            assert!(!git(&repo, &["merge", "--quiet", "--ff-only", &own], LONG).unwrap().ok());
            std::mem::forget(half);
            assert_eq!([text("a.txt"), text("b.txt"), text("z.txt")], ["它的\n", "它的\n", "它"]);
        };
        assert_eq!(mend(&repo), Ok(()), "没有断过的什么都不做");
        cut();
        // 它占着的那个文件也留下了：说不准是不是还有 git 在写，先不动
        let lock = path::join_all(&[&repo, ".git", "index.lock"]);
        put("", &lock, "");
        let why = mend(&repo).unwrap_err();
        assert!(why.starts_with("上一次合并写到一半断了（") && why.contains("/.git/index.lock。没有 git 在跑的话删掉它"), "{why}");
        assert!(text("a.txt") == "它的\n" && path::exists(&side));
        std::fs::remove_file(&lock).unwrap();
        assert_eq!((mend(&repo), whole(&repo), path::exists(&side)), (Ok(()), was.clone(), false));
        // 你自己退回来了一个、又写了一个（暂存了）：你的不碰，别的照样退，只说一次
        cut();
        sh(&repo, &["checkout", "--quiet", "--", "a.txt"]);
        put(&repo, "b.txt", "我的\n");
        sh(&repo, &["add", "b.txt", "web/src/b.txt"]);
        let why = mend(&repo).unwrap_err();
        assert!(why.contains(" 里 b.txt 没能退回原来的样子：git -C "), "{why}");
        assert_eq!((text("b.txt"), whole(&repo).2, mend(&repo)), ("我的\n".into(), "A  b.txt".into(), Ok(())));
        sh(&repo, &["rm", "--quiet", "--force", "b.txt"]);
        assert_eq!(whole(&repo), was);
        // 又提交过了的：照你的
        cut();
        sh(&repo, &["commit", "--quiet", "-am", "我的"]);
        let now = whole(&repo);
        assert_eq!((mend(&repo), whole(&repo), path::exists(&side)), (Ok(()), now, false));
    }

    /// 在一边的那个文件夹早就有了（谁放的都不算）：里面的不当成你原来的；删不掉的先不合并
    #[test]
    fn something_in_the_way() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "a.txt", "它的\n");
        put(&r.dir, "z.txt", "它的\n");
        put(&r.dir, ".gitattributes", "z.txt filter=x\n");
        filter(&repo, "x", "cat");
        let (r, was, nest) = (kept(r), whole(&repo), path::join(&repo, NEST));
        let old = path::join(&nest, ".merge/old");
        std::fs::create_dir_all(&old).unwrap();
        put(&old, "a.txt", "别人放的\n");
        crate::py::fs::chmod(&old, 0o500).unwrap();
        second_time(&repo, "x", "");
        let why = merge(&r).unwrap_err();
        assert!(why.contains("，写了的都退回去了。"), "{why}");
        assert_eq!(whole(&repo), was);
        // 是一个文件；是别处的链接：只去掉链接
        put(&nest, ".merge", "x");
        second_time(&repo, "x", "");
        assert!(merge(&r).unwrap_err().contains("，写了的都退回去了。"));
        let other = format!("{repo}-other");
        std::fs::create_dir(&other).unwrap();
        put(&other, "1.txt", "x");
        crate::py::fs::chmod(&other, 0o500).unwrap();
        std::os::unix::fs::symlink(&other, path::join(&nest, ".merge")).unwrap();
        second_time(&repo, "x", "");
        assert!(merge(&r).unwrap_err().contains("，写了的都退回去了。"));
        assert_eq!((crate::py::fs::mode_of(&other).unwrap(), path::exists(&path::join(&other, "1.txt"))), (0o500, true));
        crate::py::fs::chmod(&other, 0o700).unwrap();
        std::fs::create_dir(path::join(&nest, ".merge")).unwrap();
        crate::py::fs::chmod(&nest, 0o500).unwrap();
        let why = merge(&r).unwrap_err();
        crate::py::fs::chmod(&nest, 0o700).unwrap();
        // SAFETY: 只是问自己是谁（root 什么都删得掉）
        if unsafe { libc::geteuid() } != 0 {
            assert!(why.contains("没写成（删不掉 ") && why.contains("/.cca-schedule/.merge）"), "{why}");
        }
        filter(&repo, "x", "cat");
        assert_eq!(merge(&r), Ok("main".into()));
    }

    /// 别的 git 正占着：你的暂存区的，什么都没动，这中间别人写的也不碰；分支的，文件已经写好了，等不到它放开就退回去，等到了就接着做完
    #[test]
    fn merging_while_another_git_writes() {
        let (_tmp, repo) = repo();
        let r = begun("aaaa000011112222", &repo);
        for f in ["a.txt", "n1.txt", "web/src/b.txt"] {
            put(&r.dir, f, "它的\n");
        }
        let (r, was) = (kept(r), whole(&repo));
        let after = |secs: f64, what: Box<dyn FnOnce() + Send>| {
            std::thread::spawn(move || {
                sleep(secs);
                what();
            })
        };
        // 它写的正好和这一次的一样（多半就是另一边在合同一次）
        let lock = |file: &str| path::join_all(&[&repo, ".git", file]);
        put("", &lock("index.lock"), "");
        let n1 = path::join(&repo, "n1.txt");
        let (at, other) = (
            n1.clone(),
            after(
                1.5,
                Box::new({
                    let n1 = n1.clone();
                    move || put("", &n1, "它的\n")
                }),
            ),
        );
        let why = merge(&r).unwrap_err();
        other.join().unwrap();
        assert!(why.starts_with("没有合并，什么都没动：别的 git 一直在 "), "{why}");
        assert_eq!(std::fs::read_to_string(&at).unwrap(), "它的\n");
        for f in [&at, &lock("index.lock")] {
            std::fs::remove_file(f).unwrap();
        }
        assert_eq!(whole(&repo), was);
        let held = lock("refs/heads/main.lock");
        put("", &held, "");
        let why = merge(&r).unwrap_err();
        assert!(why.starts_with("没有合并：写到一半停下了（git：") && why.contains("，写了的都退回去了。"), "{why}");
        assert_eq!((whole(&repo), here(&r)), (was, (true, true)));
        let other = after(1.5, Box::new(move || std::fs::remove_file(&held).unwrap()));
        assert_eq!(merge(&r), Ok("main".into()));
        other.join().unwrap();
        assert_eq!((sh(&repo, &["status", "--porcelain"]), path::exists(&n1)), (String::new(), true));
    }

    /// 在一边写的时候你又提交了：不照刚才合好的走，再来一次就好
    #[test]
    fn you_commit_while_it_merges() {
        let (_tmp, repo) = repo();
        put(&repo, ".gitattributes", "*.big filter=x\n");
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "规矩"]);
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "1.big", "它的\n");
        put(&r.dir, "a.txt", "它的\n");
        let r = kept(r);
        filter(&repo, "x", "env -u GIT_INDEX_FILE git commit --quiet --allow-empty -m 我的; cat");
        let why = merge(&r).unwrap_err();
        assert!(why.starts_with("没有合并，什么都没动：") && why.contains(" 刚刚有了新的提交，或者切了分支。"), "{why}");
        assert_eq!((sh(&repo, &["log", "-1", "--format=%s"]), whole(&repo).2), ("我的".into(), String::new()));
        filter(&repo, "x", "cat");
        assert_eq!(merge(&r), Ok("main".into()));
    }

    /// 先在一边写的那一份和 git 真写的一样：过滤程序写的是仓库里的位置、规矩是这一次才改的、只检出一部分的
    #[test]
    fn written_aside_the_same() {
        let (_tmp, repo) = repo();
        std::fs::create_dir(path::join(&repo, "tools")).unwrap();
        put(&repo, "tools/up.sh", "#!/bin/sh\ntr a-z A-Z\n");
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["update-index", "--chmod=+x", "tools/up.sh"]);
        sh(&repo, &["commit", "--quiet", "-m", "工具"]);
        sh(&repo, &["checkout", "--quiet", "--", "tools"]);
        std::fs::remove_file(path::join(&repo, "tools/up.sh")).unwrap();
        sh(&repo, &["checkout", "--quiet", "--", "tools"]);
        filter(&repo, "up", "./tools/up.sh");
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, ".gitattributes", "*.up filter=up\n*.txt text eol=crlf\n");
        put(&r.dir, "1.up", "word\n");
        put(&r.dir, "2.txt", "x\n");
        std::os::unix::fs::symlink("2.txt", path::join(&r.dir, "link")).unwrap();
        let r = kept(r);
        let own = head_of(&r.branch);
        sh(&repo, &["sparse-checkout", "set", "tools"]);
        {
            let side = Aside::of(&repo, &format!("HEAD..{own}"), &own, "").unwrap();
            let new = |f: &str| std::fs::read_to_string(path::join_all(&[&repo, NEST, ".merge/new", f])).unwrap();
            assert!(side.has("1.up") && !side.has("a.txt"));
            assert_eq!([new("1.up"), new("2.txt"), new("link")], ["WORD\n", "x\r\n", "x\r\n"]);
        }
        assert!(!path::exists(&path::join_all(&[&repo, NEST, ".merge"])) && here(&r).0);
        sh(&repo, &["sparse-checkout", "disable"]);
        assert_eq!(merge(&r), Ok("main".into()));
        let text = |f: &str| std::fs::read_to_string(path::join(&repo, f)).unwrap();
        assert_eq!([text("1.up"), text("2.txt"), text("link")], ["WORD\n", "x\r\n", "x\r\n"]);
        assert!(!path::exists(&path::join(&repo, NEST)), "收完了什么都不留");
    }

    /// 一个仓库一次只处理一份改动：后一个等前一个做完
    #[test]
    fn one_at_a_time() {
        let (_tmp, repo) = repo();
        let first = alone(&repo).unwrap().unwrap();
        let (at, since) = (repo.clone(), std::time::Instant::now());
        let second = std::thread::spawn(move || alone(&at).unwrap().is_some());
        sleep(0.5);
        drop(first);
        assert!(second.join().unwrap() && since.elapsed().as_secs_f64() >= 0.5);
        assert!(alone(&path::join(&repo, "没有")).unwrap().is_none(), "锁不了的照做");
    }

    /// 和你的有冲突，续接的会话合进来、全照它自己的解了：文件和上一个提交一样，合并也要做完，不然每次都还是那几处冲突
    #[test]
    fn a_conflict_solved_its_own_way() {
        for (run, added) in [("aaaa000011112222", false), ("bbbb000011112222", true)] {
            let (_tmp, repo) = repo();
            let r = begun(run, &repo);
            put(&r.dir, "a.txt", "它的\n");
            let r = kept(r);
            put(&repo, "a.txt", "我的\n");
            sh(&repo, &["commit", "--quiet", "-am", "我改的"]);
            assert_eq!(merge(&r), Err(clash("main")));
            assert!(!ok(&r.dir, &["merge", "--quiet", "main"]));
            put(&r.dir, "a.txt", "它的\n");
            if added {
                sh(&r.dir, &["add", "a.txt"]);
                assert_eq!(pending(&r.dir, &[]), Some(Vec::new()), "看不出还有要提交的");
            }
            let r = kept(r);
            assert_eq!((merging(&r.dir), r.files, merge(&r)), (false, 1, Ok("main".into())));
            assert_eq!(std::fs::read_to_string(path::join(&repo, "a.txt")).unwrap(), "它的\n");
        }
    }

    /// 你只检出一部分的仓库（sparse-checkout）：它写在那一部分外面的也提交
    #[test]
    fn only_a_part_is_checked_out() {
        let (_tmp, repo) = repo();
        for d in ["lib", "docs"] {
            std::fs::create_dir(path::join(&repo, d)).unwrap();
            put(&repo, &format!("{d}/1.txt"), "x\n");
        }
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "几个文件夹"]);
        sh(&repo, &["sparse-checkout", "set", "web"]);
        let r = begun("aaaa000011112222", &repo);
        assert!(!path::exists(&path::join(&r.dir, "lib")), "新开的也只有那一部分");
        std::fs::create_dir(path::join(&r.dir, "lib")).unwrap();
        for f in ["lib/1.txt", "lib/new.txt", "web/new.txt"] {
            put(&r.dir, f, "它的\n");
        }
        let r = kept(r);
        assert_eq!(sh(&repo, &["diff", "--name-only", &r.base, &r.branch]), "lib/1.txt\nlib/new.txt\nweb/new.txt");
        assert_eq!(merge(&r), Ok("main".into()));
        assert_eq!(sh(&repo, &["status", "--porcelain"]), "");
    }

    /// 你的 `.gitignore` 先全忽略、再一样样要回来：git 照样不看 [`NEST`] 里面；收完了什么都不留
    #[test]
    fn git_does_not_look_inside() {
        let (_tmp, repo) = repo();
        put(&repo, ".gitignore", "*\n!*/\n!*.txt\n!.gitignore\n");
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "只要这几种"]);
        let (one, two) = (begun("aaaa000011112222", &repo), begun("bbbb000011112222", &repo));
        sh(&repo, &["add", "-A"]);
        assert_eq!(sh(&repo, &["status", "--porcelain"]), "");
        clear(&one);
        assert_eq!((here(&one).0, here(&two).0, sh(&repo, &["status", "--porcelain"])), (false, true, String::new()));
        clear(&two);
        assert!(!path::exists(&path::join(&repo, NEST)));
    }

    /// 仓库在一个「é」写成 e 加一撇的文件夹里：git 说里面别的 worktree 时写的是一个字，照样认得出，没提交的不跟着去掉
    #[cfg(target_os = "macos")]
    #[test]
    fn letters_written_two_ways() {
        let tmp = TemporaryDirectory::new("cca-schedule.", &crate::py::fs::gettempdir()).unwrap();
        let repo = path::join(&path::realpath(&tmp.name), "cafe\u{301}");
        init(&repo);
        put(&repo, "a.txt", "x\n");
        sh(&repo, &["add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "init"]);
        let r = begun("aaaa000011112222", &repo);
        let top = sh(&r.dir, &["rev-parse", "--show-toplevel"]);
        let one = path::join(&top, ".cca-swarm/w1");
        assert!(repo_git::add_worktree(&top, &one, "swarm/a/w1", "HEAD").is_ok());
        put(&one, "1.txt", "x\n");
        let said = sh(&repo, &["-c", "core.quotePath=false", "worktree", "list"]);
        assert!(said.contains("caf\u{e9}/") && said.contains("cafe\u{301}"), "两种写法都有：{said}");
        assert!(save(&r, "", true, false).unwrap().why.starts_with("队员 w1 的改动没合进来，在 "));
        clear(&r);
        assert!(path::exists(&path::join(&one, "1.txt")));
    }

    /// 合进哪个分支
    #[test]
    fn where_it_merges() {
        let (_tmp, repo) = repo();
        sh(&repo, &["switch", "--quiet", "-c", "feature/x"]);
        let r = begun("aaaa000011112222", &repo);
        put(&r.dir, "1.txt", "x\n");
        let r = kept(r);
        assert_eq!((r.onto.as_str(), from(&r).as_str()), ("feature/x", "feature/x"));
        sh(&repo, &["switch", "--quiet", "main"]);
        assert!(merge(&r).unwrap_err().contains("切回去再合并"));
        // 开始时的那个分支合完删掉了：就是现在这个。停在它自己的分支上的没有地方合
        sh(&repo, &["branch", "-D", "feature/x"]);
        assert_eq!(from(&r), r.base[..9]);
        assert!(remove(&repo, &r.dir, &r.base));
        sh(&repo, &["switch", "--quiet", &r.branch]);
        assert!(merge(&r).unwrap_err().contains("现在就在这一次的分支上"));
        sh(&repo, &["switch", "--quiet", "main"]);
        // 你给 main 配了只压成一份、先不提交，只合签过名的：照样真的合进去，再收掉它的分支
        sh(&repo, &["config", "branch.main.mergeOptions", "--squash --no-commit --autostash"]);
        sh(&repo, &["config", "merge.verifySignatures", "true"]);
        put(&repo, "1.txt", "我正在写的\n");
        assert!(merge(&r).unwrap_err().contains("已经有 1.txt，没有提交过"));
        std::fs::remove_file(path::join(&repo, "1.txt")).unwrap();
        assert_eq!((merge(&r), here(&r)), (Ok("main".into()), (false, false)));
        // 正在改的它也改了：不替你收起来再合（`--autostash` 会把冲突留在你的文件里）
        let r = begun("bbbb000011112222", &repo);
        put(&r.dir, "a.txt", "它的\n");
        let r = kept(r);
        put(&repo, "a.txt", "我正在写的\n");
        assert!(merge(&r).unwrap_err().contains("先提交你的"));
        assert_eq!(std::fs::read_to_string(path::join(&repo, "a.txt")).unwrap(), "我正在写的\n");
        assert_eq!(sh(&repo, &["stash", "list"]), "");
        sh(&repo, &["checkout", "--quiet", "--", "a.txt"]);
        assert_eq!(merge(&r), Ok("main".into()));
        assert_eq!((sh(&repo, &["status", "--porcelain"]), sh(&repo, &["ls-files", "1.txt"])), (String::new(), "1.txt".into()));
    }

    /// 会话里自己换了分支
    #[test]
    fn it_switched_branches() {
        let (_tmp, repo) = repo();
        // 你让 git log 顺手验签名的：验的那几行不混进来
        let gpg = format!("{repo}-gpg");
        let made = "-----BEGIN PGP SIGNATURE-----\\n\\nx\\n-----END PGP SIGNATURE-----\\n";
        put("", &gpg, &format!("#!/bin/sh\ncat > /dev/null\ncase \"$*\" in *--verify*) echo '[GNUPG:] GOODSIG 1 t'; echo 验过了 >&2 ;; *) echo '[GNUPG:] SIG_CREATED ' >&2; printf -- '{made}' ;; esac\n"));
        crate::py::fs::chmod(&gpg, 0o755).unwrap();
        sh(&repo, &["config", "gpg.program", &gpg]);
        sh(&repo, &["config", "log.showSignature", "true"]);
        // 新开了一个、提交了一次、又改了没提交：都带回来
        let r = Run { at: crate::py::time::time() - 5.0, ..begun("aaaa000011112222", &repo) };
        sh(&r.dir, &["switch", "--quiet", "-c", "fix/x"]);
        put(&r.dir, "1.txt", "x\n");
        sh(&r.dir, &["add", "-A"]);
        sh(&r.dir, &["commit", "--quiet", "-S", "-m", "它自己提交的"]);
        assert!(sh(&r.dir, &["-c", "log.showSignature=true", "log", "-1", "--format=%ct"]).contains("验过了"));
        put(&r.dir, "2.txt", "x\n");
        let s = save(&r, "", true, false).unwrap();
        assert_eq!((s.files, s.why.as_str(), current(&r.dir).as_deref()), (2, "", Some(r.branch.as_str())));
        assert_eq!(sh(&repo, &["log", "--format=%s", &format!("main..{}", r.branch)]).lines().last(), Some("它自己提交的"));
        // 没提交就停在一个提交上、改了分支的名字：一样
        for (run, how) in
            [("bbbb000011112222", &["switch", "--quiet", "--detach"][..]), ("cccc000011112222", &["branch", "-m", "better"])]
        {
            let r = Run { at: crate::py::time::time() - 5.0, ..begun(run, &repo) };
            sh(&r.dir, how);
            put(&r.dir, "3.txt", "x\n");
            let s = save(&r, "", true, false).unwrap();
            assert_eq!((s.files, s.why.as_str(), current(&r.dir)), (1, "", Some(r.branch)), "{how:?}");
        }
        // 换到了你自己的分支上：不往那里提交，说清楚在哪
        sh(&repo, &["switch", "--quiet", "-c", "mine"]);
        sh(&repo, &["-c", "user.name=t", "commit", "--quiet", "--allow-empty", "--date=2020-01-01T00:00:00Z", "-m", "我的"]);
        sh(&repo, &["switch", "--quiet", "main"]);
        let r = Run { at: crate::py::time::time() + 60.0, ..begun("dddd000011112222", &repo) };
        sh(&r.dir, &["switch", "--quiet", "mine"]);
        let s = save(&r, "", true, false).unwrap();
        assert!(s.why.contains("它换到了分支 mine 上，那里的提交") && s.files == 0, "{s:?}");
        put(&r.dir, "4.txt", "x\n");
        let s = save(&r, "", true, false).unwrap();
        assert!(s.why.starts_with("它换到了分支 mine 上，改动没有提交，还在 ") && s.files == 1, "{s:?}");
        assert_eq!(sh(&repo, &["log", "-1", "--format=%s", "mine"]), "我的");
        // 做完以后有人接着用、让它换过去的：不动，他下一句还要在那里接着做
        let r = Run { at: crate::py::time::time() - 5.0, ..begun("eeee000011112222", &repo) };
        sh(&r.dir, &["switch", "--quiet", "-c", "fix/y"]);
        put(&r.dir, "5.txt", "x\n");
        let s = save(&r, "", true, true).unwrap();
        assert!(s.why.starts_with("它换到了分支 fix/y 上，改动没有提交") && current(&r.dir).as_deref() == Some("fix/y"), "{s:?}");
    }

    #[test]
    fn resuming_later() {
        let (_tmp, repo) = repo();
        // 没有改动的、分支已经收掉了：从开始时的提交另开一个分支
        let r = begun("aaaa000011112222", &repo);
        clear(&r);
        assert_eq!(here(&r), (false, false));
        let bare = Run { branch: String::new(), ..r.clone() };
        assert!(restore(&bare));
        let on = current(&r.dir).unwrap();
        assert!(on.starts_with(&format!("cca-schedule/{}-1970", r.task)), "{on}");
        // 接着做的提交在那个分支上：收拾文件夹时分支留着
        sh(&r.dir, &["commit", "--quiet", "--allow-empty", "-m", "接着做的"]);
        put(&r.dir, "1.txt", "x\n");
        sh(&r.dir, &["add", "-A"]);
        sh(&r.dir, &["commit", "--quiet", "-m", "接着做的"]);
        let after = Run { branch: on.clone(), ..r.clone() };
        clear(&after);
        assert_eq!(here(&after), (true, true), "记录里还没记下的提交：等收进记录了再说");
        let after = kept(after);
        clear(&after);
        assert_eq!(here(&after), (false, true));
        // 你切过去看着它的分支：另开一个名字的
        sh(&repo, &["switch", "--quiet", &on]);
        assert!(restore(&after));
        let now = current(&r.dir).unwrap();
        assert!(now.ends_with("-aaaa") && path::exists(&path::join(&r.dir, "1.txt")), "{now}");
        // 文件夹还在，里面那个子目录没有了；仓库没有了
        assert!(!restore(&Run { dir: path::join(&r.dir, "web/gone"), ..r.clone() }));
        assert!(!restore(&Run { repo: format!("{repo}-away"), dir: format!("{repo}-away/x"), ..r }));
    }

    #[test]
    fn commits_since_the_last_run() {
        let (_tmp, repo) = repo();
        let head = |r: &str| sh(&repo, &["rev-parse", r]);
        let (first, now) = (head("HEAD"), crate::py::time::time());
        // 头一次：那个时候仓库还没有提交，从头一个提交算起；没有新提交
        assert_eq!(since(&repo, &first, "", now - 86400.0).unwrap().1, 0);
        // 早就写好、刚合进来的也算：照提交，不照日期
        sh(&repo, &["switch", "--quiet", "-c", "work"]);
        let old = ["-c", "user.name=t", "commit", "--quiet", "--allow-empty", "--date=2020-01-01T00:00:00Z", "-m", "早写好的"];
        sh(&repo, &old);
        sh(&repo, &["switch", "--quiet", "main"]);
        sh(&repo, &["merge", "--quiet", "--no-ff", "--no-edit", "work"]);
        let (range, n) = since(&repo, &head("HEAD"), &first, now).unwrap();
        assert_eq!(n, 2);
        assert_eq!(
            range,
            format!("{}..{}", sh(&repo, &["rev-parse", "--short", &first]), sh(&repo, &["rev-parse", "--short", "HEAD"]))
        );
        // 上一次的提交已经找不到了：照那个时候仓库的样子
        assert_eq!(since(&repo, &head("HEAD"), &"0".repeat(40), now + 60.0).unwrap().1, 0);
        assert_eq!(since(&repo, &head("HEAD"), &head("HEAD"), 0.0).unwrap().1, 0);
    }

    /// 挑账号的时候你又提交了的：不在这一次的范围里，也不算它看过了，归下一次
    #[test]
    fn commits_while_it_picks_an_account() {
        let (_tmp, repo) = repo();
        let at = stand(&repo).unwrap();
        sh(&repo, &["commit", "--quiet", "--allow-empty", "-m", "挑账号的时候提交的"]);
        sh(&repo, &["switch", "--quiet", "-c", "other"]);
        let p = super::plan("0011223344556677", "x", &path::join(&repo, "web/src"), Some(&at), 1005.0).unwrap();
        assert_eq!((&p.base, p.onto.as_str()), (&at.head, "main"));
        assert!(p.dir.ends_with("/0011223344556677/web/src"));
        assert_eq!(since(&repo, &sh(&repo, &["rev-parse", "HEAD"]), &p.base, 0.0).unwrap().1, 1);
    }

    #[test]
    fn where_it_can_be() {
        let (tmp, repo) = repo();
        let no = |dir: &str| plan("0011223344556677", "x", dir, 0.0).unwrap_err();
        assert!(no(&path::realpath(&tmp.name)).contains("git 仓库"));
        // 仓库里还没提交过的文件夹（家目录是个放配置的仓库时，别的项目都是这样）：单独的分支里没有它
        let fresh = path::join(&repo, "fresh/app");
        std::fs::create_dir_all(&fresh).unwrap();
        assert!(repo_of(&fresh).is_none() && no(&fresh).contains("还没有提交过"));
        assert!(repo_of(&repo).is_some() && repo_of(&path::join(&repo, "web/src")).is_some());
        // 开不成的：自己收掉，别人的分支不碰
        let p = plan("0011223344556677", "x", &repo, 1005.0).unwrap();
        sh(&repo, &["branch", &p.branch]);
        assert!(make(&p, "0011223344556677").is_err() && known(&repo, &head_of(&p.branch)));
        sh(&repo, &["branch", "-D", &p.branch]);
        let wrong = Place { dir: path::join(&p.dir, "no/such"), ..p };
        assert!(make(&wrong, "0011223344556677").unwrap_err().contains("没有这个文件夹"));
        assert!(!known(&repo, &head_of(&wrong.branch)) && !path::exists(&path::join(&repo, NEST)));
    }

    /// 在单独的分支里分不清、带不回来的
    #[test]
    fn what_a_branch_cannot_do() {
        let (_tmp, repo) = repo();
        let run = "0011223344556677";
        let odd = || {
            let p = plan(run, "x", &repo, 1005.0).unwrap();
            make(&p, run).unwrap();
            let why = uneven(&p, run);
            undo(&p, run);
            why
        };
        assert_eq!(odd(), None);
        // 存的是 CRLF，后来才写了要转换
        put(&repo, "crlf.txt", "a\r\nb\r\n");
        sh(&repo, &["-c", "core.autocrlf=false", "add", "-A"]);
        sh(&repo, &["commit", "--quiet", "-m", "crlf"]);
        put(&repo, ".gitattributes", "*.txt text\n");
        sh(&repo, &["add", ".gitattributes"]);
        sh(&repo, &["commit", "--quiet", "-m", "attributes"]);
        assert!(odd().is_some_and(|w| w.starts_with("crlf.txt 刚检出来就和提交里的不一样")));
        // 被 git 忽略的；忽略了、可是已经提交过的不算
        put(&repo, ".gitignore", ".claude/\n");
        let f = [".claude/settings.json"];
        assert!(ignored(&repo, &f) && !ignored(&repo, &["CLAUDE.md"]) && !ignored(&repo, &[]));
        assert!(!ignored(&repo, &["CLAUDE.md", f[0]]), "有一个带得回来");
        std::fs::create_dir(path::join(&repo, ".claude")).unwrap();
        put(&repo, f[0], "{}\n");
        sh(&repo, &["add", "--force", f[0]]);
        assert!(!ignored(&repo, &f));
    }
}
