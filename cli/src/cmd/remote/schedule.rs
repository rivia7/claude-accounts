//! 定时任务（docs/dev/schedule.md）：到点自动用一个账号开一个会话，把写好的一句话交给它做。会话照模板（template.rs）起，账号自动挑快要作废的、
//! 剩得多的额度，基础套餐不用（pick.rs）。
//!
//! - [`when`]：星期几 × 几点几分，下一次、最近一次是什么时候
//! - [`task`]：任务存在哪（`~/.cca/remote/schedule/tasks.json`）
//! - [`record`]：每一次运行的记录（`runs/<编号>.json`）
//! - [`pick`]：用哪个账号
//! - [`preset`]：现成的几样任务
//! - [`clock`]：到点了（后台的启动器每圈看一眼）；[`run`]：起一次
//! - [`branch`]：在单独的分支里做（[`halfway`]：合并写到一半的退回去）；[`within`]：收拾以前看还有没有人在里面
//! - [`again`]：跑过的会话怎么续接（cmd/past.rs 用）
//! - [`phone`]：手机上看得到什么、能做哪几样（远程管理，ops.rs）
//! - [`cli`]：`remote-schedule …`（`cca schedule` 用的）；会话起来以后的事在宿主（host/job.rs）

pub mod again;
pub mod branch;
pub mod cli;
pub mod clock;
mod halfway;
pub mod phone;
pub mod pick;
pub mod preset;
pub mod record;
pub mod run;
pub mod task;
pub mod when;
pub mod within;

use crate::py::obj::Dict;
use crate::py::path;

/// 会话里的程序都带着的环境变量（bash 的 `child_env`；起队员的 swarm.rs）：是哪一次运行。带着它的安排不了以后的事（cli.rs 的 `inside`）
pub const INSIDE: &str = "CCA_IN_SCHEDULE";

/// 起会话时带的环境变量：哪一次运行（`编号`，会用 StopFailure 的 Claude Code 是 `编号:sf`，和多账号协作的队员一样）。bash 看到它就不问话，钩子、
/// 状态栏照它知道没人看着
pub const SCHEDULED: &str = "CCA_SCHEDULED";

/// 这个进程在定时任务的会话里：哪一次运行
pub fn current() -> Option<String> {
    let v = crate::py::proc::getenv(SCHEDULED)?;
    let id = v.split(':').next().unwrap_or_default();
    record::id_ok(id).then(|| id.to_string())
}

/// 工具要起来了（`session-open`：cca 自己的检查都过了）：记下来，宿主从这时候起看它开始做了没有
pub fn up(sid: &str) {
    if let Some(run) = current() {
        record::up(&run, sid);
    }
}

/// dir 在哪一次运行的 worktree（branch.rs）里
fn run_in(dir: &str) -> Option<&str> {
    let (_, rest) = dir.rsplit_once(&format!("/{}/", branch::NEST))?;
    rest.split('/').next().filter(|id| record::id_ok(id))
}

/// 一次运行的 worktree（或者它里面的文件夹），已经收拾掉了、那一次的记录也没有了：不会再用它，`.claude.json` 里记着的信任跟着去掉
/// （link/shared.rs 的 `drop_gone`）。记录还在的留着：续接时在原来的地方再开一次，不用再问信不信任
pub fn gone(dir: &str) -> bool {
    run_in(dir).is_some_and(|id| !record::kept(id)) && !path::lexists(dir)
}

/// dir 在一次运行的 worktree 里，那个 worktree 已经收拾掉了。仓库自己也不在的（在没插着的盘上）不算
pub fn swept(dir: &str) -> bool {
    let repo = dir.rsplit_once(&format!("/{}/", branch::NEST)).map(|(repo, _)| repo);
    run_in(dir).is_some() && !path::lexists(dir) && repo.is_some_and(path::isdir)
}

fn text(d: &Dict, k: &str) -> String {
    d.str(k).map(|s| s.to_string()).unwrap_or_default()
}

fn num(d: &Dict, k: &str) -> f64 {
    d.get(k).and_then(|v| v.as_num()).filter(|n| n.is_finite()).unwrap_or(0.0)
}

fn flag(d: &Dict, k: &str) -> bool {
    d.get(k).and_then(|v| v.as_bool()).unwrap_or(false)
}
