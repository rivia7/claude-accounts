//! 远程会话（docs/dev/remote.md）。这一块不是从原来的 Python 移植的，是在辅助程序里新写的，子命令都叫 `remote-…`。
//!
//! - `remote/host.rs`：会话宿主（remote-host）：客户端跑在它开的 pty 里，启动它的终端没了会话照样运行，别的终端能接进来
//! - `remote/attach.rs`：接入端（remote-attach）：把一个终端接到宿主上，贴图片也经它；给会话起别名（remote-rename）、定并行评审的意见交不交（remote-review）；
//!   `remote/keys.rs`：从按键里认出“断开”、界面 App 说的话
//! - `remote/manage.rs`：开关、列表、结束一个会话（remote-set、remote-list、remote-end）、推通知（remote-notify）
//! - `remote/template.rs`：远程启动用的模板（remote-template）；`remote/dirs.rs`：起会话时能挑项目的授权目录（remote-dirs）；
//!   `remote/launch.rs`：远程启动的后台进程、起会话（remote-launcher）；`remote/start.rs`：用配对过的另一台机器上的模板在那台机器上起会话、
//!   接进去（remote-launch），看那台机器上能挑哪些项目（remote-projects）；`remote/ops.rs`：手机上的远程管理（启动器替它在这台机器上运行
//!   cca 的命令：remote-manage-run）
//! - `remote/schedule.rs`：定时任务（remote-schedule）：到点了用一个账号照模板起会话；会话做得怎么样由它的宿主记（`remote/host/job.rs`）
//! - `remote/share.rs`：会话共享（remote-share-…）：把一个会话给 Team 里的设备看、操作，给 Team 外面的人只看；`remote/member.rs`：Team 里的
//!   设备接进共享的会话时，握手前先互相证明的那一段
//! - `remote/hook.rs`：cca 自己带给 Claude Code 的钩子（remote-hook：做完了、在等你），Codex、Antigravity 的这两种也从这里推
//! - `remote/popup.rs`：这台 Mac 上弹的通知（Codex、Antigravity 的会话）
//! - `remote/status.rs`：给配对的手机放账号的状态、推额度用完 / 恢复的通知（remote-status）
//! - `remote/local.rs`：这台机器上的会话目录、socket、帧的格式
//! - `remote/vt.rs`：终端输出的识别（查询、模式、回放）
//! - `remote/pty.rs`：伪终端和终端模式；`remote/sig.rs`：等信号
//!
//! 终端的内容可能有密钥和源码：只在内存里转，不写文件、不进日志、不进任何进程的命令行和环境变量。

mod attach;
mod crypto;
mod dirs;
mod far;
mod hook;
mod host;
mod keys;
mod lan;
mod launch;
mod link;
/// 会话目录、宿主的帧、会话的说明：多账号协作（cmd/swarm）也经它找队员、往队员里打字
pub(crate) mod local;
mod manage;
mod member;
mod ops;
mod pair;
mod peers;
mod popup;
/// 伪终端：模型检测的采样（fingerprint/sample.rs）也在上面起工具的交互会话
pub(crate) mod pty;
mod relay;
/// 定时任务：到点用一个账号起一个会话（无头的宿主里），把写好的话交给它
mod schedule;
mod share;
mod sig;
/// 起无头的会话：远程启动、多账号协作的队员
pub(crate) mod spawn;
mod start;
mod status;
pub(crate) mod template;
/// 终端输出的识别：模型检测的采样也用它认出查询来替终端答
pub(crate) mod vt;

pub use far::clean;
pub use hook::{
    agy_note, deliver as notify_deliver, deliver_to as notify_deliver_to, hooks as notify_hooks, question_body, AgyEvent,
};
pub use local::{activity as hosted_activity, SwarmTag};
pub use manage::{ancestors, ancestors_of, hooks_on as notify_hooks_on, host_of_me, inline_screen, remote_on, topic_host};
pub use peers::machine_name;
pub use popup::on as popup_on;

/// 邮箱助手把验证码放进剪贴板时弹的那一条（popup.rs；字里没有验证码本身），等它弹完（最多 3 秒）
pub fn popup_show(title: &str, subtitle: &str, body: &str) {
    let n = local::Note::new(title, subtitle, body);
    popup::show_wait(&n, 3.0);
}
pub use pty::restore_on_panic;
pub use relay::session_hub;
pub use schedule::again::{back as scheduled_back, Ran as ScheduledRuns};
pub use schedule::branch::{apart as scheduled_apart, home as scheduled_home, retire as scheduled_retire, take as scheduled_take};
pub use schedule::INSIDE as SCHEDULE_INSIDE;
pub use schedule::{current as scheduled_run, gone as scheduled_gone, swept as scheduled_swept, up as scheduled_up};
pub use status::{status_kick, status_kick_after};

use super::Cmd;

pub const CMDS: &[Cmd] = &[
    Cmd::all("remote-host", host::cmd_remote_host),
    Cmd::all("remote-attach", attach::cmd_remote_attach),
    Cmd::all("remote-rename", attach::cmd_remote_rename),
    Cmd::all("remote-review", attach::cmd_remote_review),
    Cmd::all("remote-list", manage::cmd_remote_list),
    Cmd::all("remote-set", manage::cmd_remote_set),
    Cmd::all("remote-end", manage::cmd_remote_end),
    Cmd::all("remote-notify", manage::cmd_remote_notify),
    Cmd::all("remote-hook", hook::cmd_remote_hook),
    Cmd::all("remote-link", link::cmd_remote_link),
    Cmd::all("remote-pair-show", pair::cmd_remote_pair_show),
    Cmd::all("remote-pair-join", pair::cmd_remote_pair_join),
    Cmd::all("remote-peers", pair::cmd_remote_peers),
    Cmd::all("remote-allow", pair::cmd_remote_allow),
    Cmd::all("remote-unpair", pair::cmd_remote_unpair),
    Cmd::all("remote-forget", pair::cmd_remote_forget),
    Cmd::all("remote-share-list", share::cmd_remote_share_list),
    Cmd::all("remote-share-find", share::cmd_remote_share_find),
    Cmd::all("remote-share-put", share::cmd_remote_share_put),
    Cmd::all("remote-share-link", share::cmd_remote_share_link),
    Cmd::all("remote-share-wait", share::cmd_remote_share_wait),
    Cmd::all("remote-share-drop", share::cmd_remote_share_drop),
    Cmd::all("remote-hubs", pair::cmd_remote_hubs),
    Cmd::all("remote-status", status::cmd_remote_status),
    Cmd::all("remote-usage-poll", status::cmd_remote_usage_poll),
    Cmd::all("remote-template", template::cmd_remote_template),
    Cmd::all("remote-dirs", dirs::cmd_remote_dirs),
    Cmd::all("remote-launcher", launch::cmd_remote_launcher),
    Cmd::all("remote-schedule", schedule::cli::cmd_remote_schedule),
    Cmd::all("remote-launch", start::cmd_remote_launch),
    Cmd::all("remote-projects", start::cmd_remote_projects),
    Cmd::all("remote-manage-run", ops::cmd_remote_manage_run),
];
