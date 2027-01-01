//! 协作用的 git：仓库在哪、给队员开 worktree、看改动、替队员提交。都在工具的沙箱外跑（bash 起的辅助程序、领队的 MCP 服务）：
//! Codex 的沙箱里 `.git` 是只读的，队员自己提交不了，领队看过改动以后经 `swarm_commit` 替它提交到它的分支

use crate::py::path;
use crate::py::proc::{self, In};
use std::io::Write;

/// 一条 git 命令最多等多久（秒）；提交可能跑用户的钩子，久一点
const GIT_WAIT: f64 = 30.0;
const COMMIT_WAIT: f64 = 120.0;
/// 检出、去掉一整份最多等多久（秒）：大的仓库要几分钟
const TREE_WAIT: f64 = 600.0;
/// worktree 放在仓库里的这个目录下（写进 `.git/info/exclude`，不碰受版本控制的文件）
pub const NEST: &str = ".cca-swarm";

/// 跑完的一条 git 命令
pub struct Ran {
    pub rc: i32,
    pub out: String,
    pub err: String,
}

impl Ran {
    pub fn ok(&self) -> bool {
        self.rc == 0
    }

    /// 出错时给人看的那一句（git 说的最后一行）
    pub fn why(&self) -> String {
        let said = if self.err.trim().is_empty() { &self.out } else { &self.err };
        said.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("git 出错了").to_string()
    }
}

/// git 的环境：这个进程的，去掉会把 git 指到别的仓库、别的索引的那几个；不问密码、读状态时不抢锁
fn env() -> Vec<(String, String)> {
    const DROP: [&str; 7] = [
        "GIT_DIR",
        "GIT_WORK_TREE",
        "GIT_INDEX_FILE",
        "GIT_COMMON_DIR",
        "GIT_OBJECT_DIRECTORY",
        "GIT_ALTERNATE_OBJECT_DIRECTORIES",
        "GIT_PREFIX",
    ];
    let mut env: Vec<(String, String)> = proc::environ().into_iter().filter(|(k, _)| !DROP.contains(&k.as_str())).collect();
    env.push(("GIT_TERMINAL_PROMPT".into(), "0".into()));
    env.push(("GIT_OPTIONAL_LOCKS".into(), "0".into()));
    env
}

/// 在 dir 里跑 `git 参数…`；起不来、超时是 None
pub fn git(dir: &str, args: &[&str], wait: f64) -> Option<Ran> {
    git_with(dir, args, &[], wait)
}

/// 同上，另带几个环境变量
pub fn git_with(dir: &str, args: &[&str], more: &[(&str, &str)], wait: f64) -> Option<Ran> {
    ran(cmd(dir, args, more, wait))
}

/// 同上，还没跑（[`ran`]）
pub fn cmd(dir: &str, args: &[&str], more: &[(&str, &str)], wait: f64) -> proc::Cmd {
    let mut argv = vec!["git", "-C", dir];
    argv.extend_from_slice(args);
    let mut env = env();
    env.extend(more.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    proc::Cmd::new(argv).env(env).stdin(In::Null).capture().timeout(wait).gently(5.0)
}

pub fn ran(cmd: proc::Cmd) -> Option<Ran> {
    let d = cmd.run().ok()?;
    Some(Ran {
        rc: d.rc,
        out: String::from_utf8_lossy(&d.stdout).into_owned(),
        err: String::from_utf8_lossy(&d.stderr).into_owned(),
    })
}

fn line(dir: &str, args: &[&str]) -> Option<String> {
    git(dir, args, GIT_WAIT).filter(Ran::ok).map(|r| r.out.trim().to_string()).filter(|s| !s.is_empty())
}

/// dir 所在的 git 仓库：(顶层, 现在的提交)。不在仓库里、还没有提交（没有可以开分支的地方）是 None
pub fn repo_of(dir: &str) -> Option<(String, String)> {
    let top = line(dir, &["rev-parse", "--show-toplevel"])?;
    let head = line(dir, &["rev-parse", "--verify", "--quiet", "HEAD^{commit}"])?;
    Some((top, head))
}

/// `.cca-swarm/` 写进仓库的 `info/exclude`（几个 worktree 共用的那一份），已经有了就不写
pub fn exclude(top: &str) -> bool {
    exclude_line(top, &format!("/{NEST}/"), "cca swarm 给队员开的 worktree")
}

/// agy 队员的看板插件（worktree 里的 `.agents/plugins/cca-swarm/`，inject.rs 的 `agy_plugin`）：不算队员的改动、提交不进去
pub fn exclude_plugin(top: &str) -> bool {
    exclude_line(top, &format!("/{}/", super::inject::AGY_PLUGIN_DIR), "cca swarm 给 agy 队员的看板插件")
}

/// 仓库的 `info/exclude` 里加一行 want（上面写着 why），已经有了就不写；用户自己写的原样留着（接在后面写，不是 UTF-8 的也一样），读不了的不写
fn exclude_line(top: &str, want: &str, why: &str) -> bool {
    // 主检出里是相对 top 的（`.git`）。不用 `--path-format=absolute`：git 2.31 以前不认，照样当成功，把这几个字也写出来
    let Some(common) = line(top, &["rev-parse", "--git-common-dir"]) else { return false };
    let file = path::join_all(&[top, &common, "info", "exclude"]);
    let had = match std::fs::read(&file) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
        Err(_) => return false,
    };
    if had.split(|b| *b == b'\n').any(|l| l.trim_ascii() == want.as_bytes()) {
        return true;
    }
    let _ = std::fs::create_dir_all(path::dirname(&file));
    let sep = if had.is_empty() || had.ends_with(b"\n") { "" } else { "\n" };
    let put = std::fs::OpenOptions::new().append(true).create(true).open(&file);
    put.and_then(|mut f| f.write_all(format!("{sep}# {why}\n{want}\n").as_bytes())).is_ok()
}

/// 给队员开一个 worktree：新分支 branch，从 base 开。没开成的自己收掉（检出到一半就到时间了、磁盘满了），不然下一次说已经有这个分支了
pub fn add_worktree(top: &str, wt: &str, branch: &str, base: &str) -> Result<(), String> {
    if !exclude(top) {
        return Err("写不了仓库的 info/exclude".into());
    }
    let run = |args: &[&str]| match git(top, args, TREE_WAIT) {
        Some(r) if r.ok() => Ok(()),
        Some(r) => Err(r.why()),
        None => Err(format!("git {} 太久没做完", args[0])),
    };
    // 分两步：分支早就有了的话停在这里，不会把别人的收掉
    run(&["branch", "--no-track", branch, base])?;
    run(&["worktree", "add", "--quiet", wt, branch]).inspect_err(|_| {
        remove_worktree(top, wt, branch);
    })
}

/// 去掉 worktree 和它的分支（刚开的、没起来的队员）。做过活的由 remote/schedule/branch.rs 的 `retire` 收。不用 `git worktree prune`：你放在没插着的
/// 移动硬盘上的，它也当没有了
pub fn remove_worktree(top: &str, wt: &str, branch: &str) -> bool {
    // 两个 --force：检出到一半就断了的是锁着的
    let gone = git(top, &["worktree", "remove", "--force", "--force", wt], TREE_WAIT).is_some_and(|r| r.ok()) || !path::exists(wt);
    gone && git(top, &["branch", "-D", branch], GIT_WAIT).is_some_and(|r| r.ok())
}

/// 还没提交的改动（`git status --porcelain` 的行：改了的、新加的、删了的文件）；读不了是 None
pub fn pending(wt: &str) -> Option<Vec<String>> {
    let r = git(wt, &["status", "--porcelain=v1", "--untracked-files=all"], GIT_WAIT).filter(Ran::ok)?;
    Some(r.out.lines().filter(|l| !l.trim().is_empty()).map(str::to_string).collect())
}

/// 分支上比 base 多出来的提交（一行一个：短的提交号 标题）
pub fn commits(wt: &str, base: &str) -> Vec<String> {
    let range = format!("{base}..HEAD");
    git(wt, &["log", "--oneline", "--no-decorate", "--no-show-signature", &range], GIT_WAIT)
        .filter(Ran::ok)
        .map(|r| r.out.lines().map(str::to_string).collect())
        .unwrap_or_default()
}

/// 队员的改动（和 base 比：提交了的、没提交的都算；新加的、还没进 git 的文件也列出内容）。给领队看的纯文本
pub fn diff(wt: &str, base: &str) -> Result<String, String> {
    let mut out = String::new();
    let logs = commits(wt, base);
    if !logs.is_empty() {
        out.push_str("# 分支上的提交\n");
        for l in &logs {
            out.push_str(&format!("{l}\n"));
        }
        out.push('\n');
    }
    let Some(status) = pending(wt) else { return Err("读不了这个 worktree 的 git status".into()) };
    if !status.is_empty() {
        out.push_str("# 还没提交的\n");
        for l in &status {
            out.push_str(&format!("{l}\n"));
        }
        out.push('\n');
    }
    match git(wt, &["diff", "--no-color", "--no-ext-diff", base], GIT_WAIT) {
        Some(r) if r.ok() => out.push_str(&r.out),
        Some(r) => return Err(r.why()),
        None => return Err("git diff 没跑完".into()),
    }
    // 还没进 git 的新文件：git diff 不列，照「从无到有」各列一份
    let fresh =
        git(wt, &["ls-files", "--others", "--exclude-standard", "-z"], GIT_WAIT).filter(Ran::ok).map(|r| r.out).unwrap_or_default();
    for f in fresh.split('\0').filter(|f| !f.is_empty()) {
        if let Some(r) = git(wt, &["diff", "--no-color", "--no-ext-diff", "--no-index", "--", "/dev/null", f], GIT_WAIT) {
            out.push_str(&r.out); // 有不同时退出码是 1
        }
    }
    Ok(out)
}

/// 替队员提交：全部改动（`add -A`）提交到它的分支，交出短的提交号。没有改动、提交不了是 Err（git 说的原因）
pub fn commit(wt: &str, message: &str) -> Result<String, String> {
    match pending(wt) {
        None => return Err("读不了这个 worktree 的 git status".into()),
        Some(s) if s.is_empty() => return Err("没有要提交的改动".into()),
        Some(_) => {}
    }
    match git(wt, &["add", "-A"], GIT_WAIT) {
        Some(r) if r.ok() => {}
        Some(r) => return Err(r.why()),
        None => return Err("git add 没跑完".into()),
    }
    match git(wt, &["commit", "--quiet", "-m", message], COMMIT_WAIT) {
        Some(r) if r.ok() => {}
        Some(r) => return Err(r.why()),
        None => return Err("git commit 没跑完（提交前的钩子太久？）".into()),
    }
    line(wt, &["rev-parse", "--short", "HEAD"]).ok_or_else(|| "提交了，但读不到提交号".into())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn run(dir: &str, args: &[&str]) {
        let r = git(dir, args, 30.0).unwrap();
        assert!(r.ok(), "git {args:?}: {}", r.why());
    }

    #[test]
    fn worktree_diff_commit() {
        let dir = crate::py::shutil::TemporaryDirectory::new("cca-swarm-git.", &crate::py::fs::gettempdir()).unwrap();
        let tmp = path::realpath(&dir.name);
        let repo = path::join(&tmp, "repo");
        std::fs::create_dir_all(&repo).unwrap();
        run(&repo, &["init", "--quiet", "-b", "main"]);
        run(&repo, &["config", "user.email", "t@example.com"]);
        run(&repo, &["config", "user.name", "t"]);
        std::fs::write(path::join(&repo, "a.txt"), "one\n").unwrap();
        run(&repo, &["add", "-A"]);
        run(&repo, &["commit", "--quiet", "-m", "init"]);
        let (top, head) = repo_of(&repo).unwrap();
        assert_eq!(path::realpath(&top), path::realpath(&repo));
        // 用户自己写的忽略规则（不是 UTF-8、最后没有换行）原样留着
        let yours = b"*.log\n\xff\xfe.txt";
        std::fs::write(path::join_all(&[&repo, ".git", "info", "exclude"]), yours).unwrap();
        // 开 worktree：exclude 只写一次，主仓库的 status 里看不到它
        let wt = path::join_all(&[&repo, NEST, "01234567-w1"]);
        add_worktree(&top, &wt, "swarm/01234567/w1", &head).unwrap();
        assert!(exclude(&top));
        let ex = std::fs::read(path::join_all(&[&repo, ".git", "info", "exclude"])).unwrap();
        assert!(ex.starts_with(yours) && ex[yours.len()] == b'\n');
        let ex = String::from_utf8_lossy(&ex).into_owned();
        assert_eq!(ex.matches("/.cca-swarm/").count(), 1, "{ex}");
        assert_eq!(pending(&repo).unwrap(), Vec::<String>::new());
        // 改一个、加一个：diff 里都有
        std::fs::write(path::join(&wt, "a.txt"), "two\n").unwrap();
        std::fs::write(path::join(&wt, "b.txt"), "new\n").unwrap();
        let d = diff(&wt, &head).unwrap();
        assert!(d.contains("-one") && d.contains("+two") && d.contains("+new"), "{d}");
        // 在 worktree 里写的也是同一份
        assert!(exclude_line(&wt, "/only-here/", "测试"));
        let ex = String::from_utf8_lossy(&std::fs::read(path::join_all(&[&repo, ".git", "info", "exclude"])).unwrap()).into_owned();
        assert!(ex.ends_with("# 测试\n/only-here/\n") && !path::exists(&path::join(&wt, "--path-format=absolute")), "{ex}");
        // 提交到它的分支；再提交一次没有改动
        let id = commit(&wt, "w1 的改动").unwrap();
        assert!(!id.is_empty());
        assert_eq!(commits(&wt, &head).len(), 1);
        assert_eq!(commit(&wt, "again").unwrap_err(), "没有要提交的改动");
        // 同名的分支再开一次：git 说的原因；原来那个分支、它的 worktree 不碰
        let again = add_worktree(&top, &path::join_all(&[&repo, NEST, "x"]), "swarm/01234567/w1", &head).unwrap_err();
        assert!(again.contains("already exists") && path::exists(&wt), "{again}");
        assert!(line(&repo, &["branch", "--list", "swarm/01234567/w1"]).is_some());
        // 检出到一半没成：自己收掉，原因没了照样用这个名字再开
        std::fs::write(path::join(&repo, ".gitattributes"), "*.txt filter=broken\n").unwrap();
        run(&repo, &["add", "-A"]);
        run(&repo, &["commit", "--quiet", "-m", "filter"]);
        run(&repo, &["config", "filter.broken.smudge", "false"]);
        run(&repo, &["config", "filter.broken.required", "true"]);
        let two = path::join_all(&[&repo, NEST, "01234567-w2"]);
        assert!(add_worktree(&top, &two, "swarm/01234567/w2", "main").is_err());
        assert!(!path::exists(&two) && line(&repo, &["branch", "--list", "swarm/01234567/w2"]).is_none());
        assert_eq!(line(&repo, &["worktree", "list"]).unwrap().lines().count(), 2);
        run(&repo, &["config", "filter.broken.smudge", "cat"]);
        add_worktree(&top, &two, "swarm/01234567/w2", "main").unwrap();
        assert!(remove_worktree(&top, &two, "swarm/01234567/w2"));
        // 清掉：worktree、分支都没了
        assert!(remove_worktree(&top, &wt, "swarm/01234567/w1"));
        assert!(!path::exists(&wt));
        assert!(line(&repo, &["branch", "--list", "swarm/01234567/w1"]).is_none());
    }
}
