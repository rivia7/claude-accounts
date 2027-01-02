//! 一条 git 命令怎么跑：带什么环境、最多等多久（branch.rs 用，它另加每条都带的那几个参数）。都在工具的沙箱外跑（会话宿主、bash 起的辅助
//! 程序）：Codex 的沙箱里 `.git` 是只读的，会话里的程序自己提交不了

use crate::py::proc::{self, In};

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

/// 在 dir 里跑 `git 参数…`，另带几个环境变量；还没跑（[`ran`]）
pub fn cmd(dir: &str, args: &[&str], more: &[(&str, &str)], wait: f64) -> proc::Cmd {
    let mut argv = vec!["git", "-C", dir];
    argv.extend_from_slice(args);
    let mut env = env();
    env.extend(more.iter().map(|(k, v)| (k.to_string(), v.to_string())));
    proc::Cmd::new(argv).env(env).stdin(In::Null).capture().timeout(wait).gently(5.0)
}

/// 跑它；起不来、超时是 None
pub fn ran(cmd: proc::Cmd) -> Option<Ran> {
    let d = cmd.run().ok()?;
    Some(Ran {
        rc: d.rc,
        out: String::from_utf8_lossy(&d.stdout).into_owned(),
        err: String::from_utf8_lossy(&d.stderr).into_owned(),
    })
}
