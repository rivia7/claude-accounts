//! 起一个无头的会话（会话宿主 `remote-host --headless` 里跑 `cca [工具] @账号 -- 参数…`）：远程启动、定时任务都经 launch.rs 的 `spawn_session` 用它

use super::launch::KEEP_ENV;
use super::local::{self, Asked};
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
    /// 打开并行评审：`cca [工具] @账号` 后面、`--` 前面加上 `--review`
    pub review: bool,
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

/// 这个进程的环境里白名单（launch.rs 的 `KEEP_ENV`）里的那几个
pub fn keep_env() -> Vec<(String, String)> {
    proc::environ().into_iter().filter(|(k, _)| KEEP_ENV.contains(&k.as_str())).collect()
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
    argv.extend([s.tool.to_string(), s.key.to_string(), s.name.to_string(), "--".into(), SELF_PATH.to_string()]);
    if let Some(id) = &s.past {
        argv.extend(["resume".into(), id.clone()]);
    } else if s.tool != "claude" {
        argv.push(s.tool.to_string());
    }
    argv.push(format!("@{}", s.key));
    if s.review {
        argv.push("--review".into());
    }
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
    while monotonic() < end {
        if !matches!(child.try_wait(), Ok(None)) {
            return None; // 退出了：没起来
        }
        if let Asked::Alive(st) = local::ask_status(&dir, &sock) {
            if st.meta.sid == sid {
                return Some(sid); // 起来了：不等它（启动器起的这个子进程交给 init）
            }
        }
        sleep(0.05);
    }
    let _ = child.kill();
    let _ = child.wait();
    None
}

/// 这台机器上再起一个这个账号的会话，它走的那台中转服务器（配对过别的机器才有）给这台设备的名额还够不够（launch.rs 的 `sessions_max`）
pub fn session_room(tool: &str, key: &str) -> bool {
    let Some(hub) = relay::session_hub(tool, key) else { return true };
    let here = local::sessions(false).iter().filter(|s| relay::session_hub(&s.meta.tool, &s.meta.key) == Some(hub)).count();
    here < super::launch::sessions_max(hub)
}
