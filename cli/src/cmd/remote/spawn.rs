//! 起一个无头的会话（会话宿主 `remote-host --headless` 里跑 `cca [工具] @账号 -- 参数…`）：远程启动（launch.rs 的 `spawn_session`）和
//! 多账号协作的队员（swarm/mcp.rs 的 `swarm_start`）都经这里。队员另带 `--detach --swarm`：宿主自己再分出去一次，起它的 MCP 服务那里
//! 只剩一个马上退出的子进程，会话不挂在领队下面（领队的 MCP 服务照进程的先后认领队，队员冒充不了）。带着协作的模板起的领队跑的是
//! `cca [工具] swarm @账号 --allow … --max N --id 编号 -- 参数…`，宿主带 `--swarm 编号:lead`（不分出去）

use super::launch::KEEP_ENV;
use super::local::{self, Asked, SwarmTag};
use super::pty::Size;
use super::relay;
use crate::core::base::SELF_PATH;
use crate::py::proc::{self, In, Out};
use crate::py::rand::token_hex;
use crate::py::time::{monotonic, sleep};

/// 起了以后最多等这么久（秒）它的 socket 起来
const SPAWN_WAIT: f64 = 4.0;

/// 起一个无头的会话要的
pub struct Spec<'a> {
    /// 会话编号（32 个十六进制字符：`new_sid`）
    pub sid: String,
    pub tool: &'a str,
    /// 账号表的键
    pub key: &'a str,
    /// 会话的名字（账号的叫法：别名，没有别名是邮箱）
    pub name: &'a str,
    /// 在哪个文件夹里起
    pub dir: &'a str,
    /// `cca [工具] @账号 --` 后面的参数
    pub args: Vec<String>,
    pub size: Size,
    /// 环境（`keep_env` 那样只留白名单里的；另外加 TERM、CCA_REMOTE、CCA_REMOTE_HOSTED 和 extra）
    pub env: Vec<(String, String)>,
    pub extra: Vec<(String, String)>,
    /// 多账号协作里的：队员（swarm/mcp.rs 的 `swarm_start`），或者带着协作的模板起的领队（launch.rs 的 `spawn_session`）
    pub swarm: Option<SwarmTag>,
    /// `cca [工具] @账号`（领队是 `cca [工具] swarm @账号`）后面、`--` 前面给 cca 的：领队的 `--allow`、`--max`、`--id`，打开并行评审的
    /// `--review`
    pub opts: Vec<String>,
    /// 续接以前的会话（会话 id）：起的是 `cca resume 会话id @账号`，文件夹、给工具的参数由它定（args 不看）
    pub past: Option<String>,
    /// 定时任务的会话（schedule/run.rs）
    pub job: Option<Job>,
}

/// 定时任务的会话：宿主照它记这一次运行做得怎么样（host/job.rs）
pub struct Job {
    /// 运行的编号（schedule/record.rs）
    pub run: String,
    /// 会话一开始的别名（任务的名字）
    pub name: String,
}

/// 新的会话编号
pub fn new_sid() -> String {
    token_hex(16)
}

/// 起的会话带不带这个环境变量（launch.rs 的 `KEEP_ENV`）
pub fn kept(name: &str) -> bool {
    KEEP_ENV.contains(&name)
}

/// 这个进程的环境里白名单（launch.rs 的 `KEEP_ENV`）里的那几个
pub fn keep_env() -> Vec<(String, String)> {
    proc::environ().into_iter().filter(|(k, _)| kept(k)).collect()
}

/// 起会话、等它的 socket 起来。返回会话编号；没起来是 None（起了却 SPAWN_WAIT 秒还没起来的结束掉）
pub fn spawn_headless(s: Spec) -> Option<String> {
    let exe = std::env::current_exe().ok()?.to_string_lossy().into_owned();
    let sid = s.sid;
    let mut argv: Vec<String> = vec![exe, "remote-host".into(), "--headless".into(), "--sid".into(), sid.clone()];
    argv.extend(["--size".into(), format!("{}x{}", s.size.cols, s.size.rows)]);
    if let Some(j) = s.job {
        argv.extend(["--job".into(), j.run, "--name".into(), j.name]);
    }
    let detach = s.swarm.as_ref().is_some_and(|t| t.worker);
    if let Some(t) = &s.swarm {
        if detach {
            argv.push("--detach".into());
        }
        argv.extend(["--swarm".into(), t.arg()]);
    }
    argv.extend([s.tool.to_string(), s.key.to_string(), s.name.to_string(), "--".into(), SELF_PATH.to_string()]);
    if let Some(id) = &s.past {
        argv.extend(["resume".into(), id.clone()]);
    } else if s.tool != "claude" {
        argv.push(s.tool.to_string());
    }
    if s.swarm.is_some() && !detach {
        argv.push("swarm".into());
    }
    argv.push(format!("@{}", s.key));
    argv.extend(s.opts);
    if s.past.is_none() {
        argv.push("--".into());
        argv.extend(s.args);
    }
    let mut env = s.env;
    env.push(("TERM".into(), "xterm-256color".into()));
    env.push(("CCA_REMOTE".into(), "1".into()));
    env.push(("CCA_REMOTE_HOSTED".into(), sid.clone()));
    env.extend(s.extra);
    let cmd = proc::Cmd::new(&argv).env(env).cwd(s.dir).stdin(In::Null).stdout(Out::Null).stderr(Out::Null);
    let mut child = cmd.new_session().spawn().ok()?;
    let (dir, sock) = (local::dir(), format!("{}.sock", local::short(&sid)));
    let end = monotonic() + SPAWN_WAIT;
    let mut parted = false;
    while monotonic() < end {
        match child.try_wait() {
            Ok(None) => {}
            // 队员：分出去以后这一个马上退出（退出码 0），接着等分出去的那个的 socket
            Ok(Some(st)) if detach && st.success() => parted = true,
            _ if parted => {}
            _ => return None, // 退出了：没起来
        }
        if let Asked::Alive(st) = local::ask_status(&dir, &sock) {
            if st.meta.sid == sid {
                return Some(sid); // 起来了：不等它（启动器起的这个子进程交给 init；队员的早就分出去了）
            }
        }
        sleep(0.05);
    }
    if parted {
        // 分出去的那个找不到了（多半已经退出）：万一它这时才起来，叫它结束
        let _ = local::tell(&dir, &sock, local::END, b"", None, 0.0);
    } else {
        let _ = child.kill();
        let _ = child.wait();
    }
    None
}

/// 这台机器上再起一个这个账号的会话，它走的那台中转服务器（配对过别的机器才有）给这台设备的名额还够不够（launch.rs 的 `sessions_max`）
pub fn session_room(tool: &str, key: &str) -> bool {
    let Some(hub) = relay::session_hub(tool, key) else { return true };
    let here = local::sessions(false).iter().filter(|s| relay::session_hub(&s.meta.tool, &s.meta.key) == Some(hub)).count();
    here < super::launch::sessions_max(hub)
}
