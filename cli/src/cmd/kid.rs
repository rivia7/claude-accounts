//! cca 自己另起一个工具替它干活时（并行评审的评审：review/agent.rs；在 iPhone 上登录、脚本没走完时接着做的 Gemini：login/ios_agent.rs）
//! 都要的那几样：在后台起 `cca [工具] @账号 -- …`、它为什么退出了、结束它，agy 只给这一次用的数据目录。给它什么限制归各自的 `launch_args`。

use super::mods::{ensure_private, Area};
use super::remote::spawn::keep_env;
use crate::core::base::SELF_PATH;
use crate::core::model::acct_id;
use crate::core::tool::{agy, Kind, Tool};
use crate::py::fail::os_error_text;
use crate::py::obj::{Dict, V};
use crate::py::time::monotonic;
use crate::py::{fs, json, path, proc};
use crate::re;
use std::io::BufRead;
use std::os::unix::process::CommandExt;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::Duration;

/// 起 `cca [工具] @账号 -- 参数…`（登录、出口、会话的名额和平时一样），stdin、stdout 接着管道，它的事件写进 `<files>.ev`、stderr 写进
/// `<files>.err`（`why_over` 读）。
///
/// 环境只给白名单里的：会话里的凭证、模型这些不带给它，SSH_AUTH_SOCK 也不带（它用不着登录别的机器）；extra 是另外加的。TMPDIR 照旧：起它的
/// 这一路（cca、辅助程序、探测）不用它写得了的那一份，bash 到最后才换上（py launch-args 的 LAUNCH_TMPDIR）。Linux 上评审干活的文件夹在
/// XDG_CACHE_HOME 里（mods.rs 的 tmp_base），py launch-args 照它找
pub fn start(
    tool: &Tool,
    key: &str,
    args: &[&str],
    cwd: &str,
    files: &str,
    extra: &[(&str, &str)],
) -> Result<(Child, ChildStdin, ChildStdout), String> {
    let err = format!("{files}.err");
    let stderr = std::fs::OpenOptions::new().append(true).open(&err);
    let stderr = stderr.map_err(|e| format!("写不了 {err}：{}", os_error_text(&e)))?;
    let mut c = Command::new(SELF_PATH.as_str());
    if tool.kind != Kind::Claude {
        c.arg(tool.name);
    }
    c.args([&format!("@{key}"), "--"]).args(args);
    let env = keep_env().into_iter().filter(|(k, _)| k != "SSH_AUTH_SOCK");
    c.env_clear().envs(env).env("CCA_EVENTS", format!("{files}.ev")).envs(extra.iter().copied());
    if let Some(x) = proc::getenv("XDG_CACHE_HOME") {
        c.env("XDG_CACHE_HOME", x);
    }
    c.current_dir(cwd).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::from(stderr));
    // SAFETY: 子进程里只调 setsid（自己一个进程组：结束时连它起的一起结束，终端里按的 Ctrl+C 也到不了它）和 setpriority（它编译、
    // 跑测试时让着你正在用的）
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            libc::setpriority(libc::PRIO_PROCESS, 0, 10);
            Ok(())
        });
    }
    proc::cloexec_inherited();
    let mut child = c.spawn().map_err(|e| format!("起不来：{}", os_error_text(&e)))?;
    let stdin = child.stdin.take().expect("stdin 接的是管道");
    let stdout = child.stdout.take().expect("stdout 接的是管道");
    Ok((child, stdin, stdout))
}

/// 新的 `<files>.ev`、`<files>.err`（600，空的）
pub fn fresh_files(files: &str) -> Result<(), String> {
    for ext in ["ev", "err"] {
        let f = format!("{files}.{ext}");
        let _ = std::fs::remove_file(&f);
        fs::put(&f, b"", 0o600).map_err(|e| format!("写不了 {f}：{}", os_error_text(&e)))?;
    }
    Ok(())
}

/// 另起一条线程一行一行地读：每一行交给 each，读到头是 None；each 说不要了（false）就停
pub fn read_lines(from: impl std::io::Read + Send + 'static, mut each: impl FnMut(Option<Vec<u8>>) -> bool + Send + 'static) {
    std::thread::spawn(move || {
        crate::py::signal::leave_to_main();
        let mut r = std::io::BufReader::new(from);
        loop {
            let mut line = Vec::new();
            let got = r.read_until(b'\n', &mut line).is_ok_and(|n| n > 0);
            if !each(got.then_some(line)) || !got {
                return;
            }
        }
    });
}

/// 它退出了：cca 说的原因（`fail` 事件里的）
pub fn failed_with(files: &str) -> Option<String> {
    fail_event(files).map(|(_, text)| text)
}

/// 最后一条 `fail` 事件：原因码、说明
pub fn fail_event(files: &str) -> Option<(String, String)> {
    let events = std::fs::read(format!("{files}.ev")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    let fail = events.lines().rev().filter_map(|l| json::loads(l).ok().and_then(|v| v.as_dict()));
    let fail = fail.filter(|d| d.str("ev").as_deref() == Some("fail")).find_map(|d| Some((d.str("code"), d.str("message")?)));
    fail.filter(|(_, m)| !m.is_empty()).map(|(c, m)| (c.map(|c| c.to_string()).unwrap_or_default(), m.to_string()))
}

/// 它退出了：为什么（cca 说的，没有就是它自己最后说的一句）
pub fn why_over(files: &str) -> String {
    let err = || std::fs::read(format!("{files}.err")).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    failed_with(files).unwrap_or_else(|| last_words(&err()))
}

/// 它退出以前 stderr 里最后的一句：不要 cca 启动时的横幅（前面空两格的）、bash 说的「… line N: … Killed」
fn last_words(err: &str) -> String {
    let plain = re!(r"\x1b\[[0-9;]*[A-Za-z]").sub("", err);
    let bash = format!("{}: line ", SELF_PATH.as_str());
    let last = plain.lines().rev().find(|l| !l.trim().is_empty() && !l.starts_with("  ") && !l.starts_with(&bash));
    match last {
        Some(l) => format!("它退出了：{}", l.trim().chars().take(300).collect::<String>()),
        None => "它退出了".into(),
    }
}

/// 等它退出，最多 secs 秒：退出了没有
fn exits(child: &mut Child, secs: f64) -> bool {
    let until = monotonic() + secs;
    loop {
        match child.try_wait() {
            Ok(None) if monotonic() < until => std::thread::sleep(Duration::from_millis(50)),
            Ok(None) => return false,
            _ => return true,
        }
    }
}

/// 等它自己退出（stdin 已经关了、叫它退了），最多 grace 秒；不退的连同它起的一起结束
pub fn end(child: &mut Child, grace: f64) {
    for (sig, secs) in [(0, grace), (libc::SIGTERM, 5.0), (libc::SIGKILL, 5.0)] {
        if sig != 0 {
            // SAFETY: 它是自己起的进程组（setsid），还没收尸，编号不会给别人
            unsafe { libc::kill(-(child.id() as i32), sig) };
        }
        if exits(child, secs) {
            return;
        }
    }
}

/// 它那一头断了：等它退出（cca 把原因写完了才退），再说为什么
pub fn gone(child: &mut Child, files: &str) -> String {
    exits(child, 5.0);
    why_over(files)
}

/// 给人看的一行：去掉控制字符，最多 80 个字
pub fn one_line(s: &str) -> String {
    let s: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    match s.char_indices().nth(80) {
        Some((at, _)) => format!("{}…", &s[..at]),
        None => s,
    }
}

/// 出错的一句话：太长的截掉
pub fn brief(m: &str) -> String {
    let m = m.split_whitespace().collect::<Vec<_>>().join(" ");
    if m.is_empty() {
        return "没说原因".into();
    }
    m.chars().take(300).collect()
}

/// 用户自己的 agy 设置（各账号共用的那一份）
pub fn agy_settings() -> Dict {
    let mine = fs::load_quiet(&path::join_all(&[&agy().master, "antigravity-cli", "settings.json"]));
    mine.and_then(|v| v.as_dict()).unwrap_or_default()
}

/// agy 的 acp 不认 --settings，权限只能写在数据目录的 settings.json 里，所以给它另一个数据目录（`~/.cca/<area>/<编号>.agy`，用完一起删，它存的
/// 图片也在里面）：登录、会话记录、日志链到账号自己的（折合金额照旧认得出是哪个账号的），设置是给的这一份。每次启动都重新放一份。返回它在哪
pub fn agy_dir(area: &Area, key: &str, id: &str, settings: &Dict) -> std::io::Result<String> {
    let tool = agy();
    let from = path::join_all(&[&tool.sroot, "accounts", &acct_id(key, tool), "gemini"]);
    let to = path::join(&area.ensure_dir()?, &format!("{id}.agy"));
    if path::lexists(&to) {
        fs::rmtree(&to)?;
    }
    ensure_private(&to)?;
    // 登录的几份：有的才链（unified 的、App 的只在登录过以后才有）
    let tokens: Vec<String> = ["", "antigravity-cli"]
        .iter()
        .flat_map(|d| fs::listdir_sorted(&path::join(&from, d)).unwrap_or_default().into_iter().map(|n| path::join(d, &n)))
        .filter(|p| path::basename(p).contains("oauth-token"))
        .collect();
    // 账号目录里还没有的先建好：不然它在这里建自己的一份，折合金额就看不到了
    for n in ["conversations", "log"] {
        fs::makedirs_mode(&path::join_all(&[&from, "antigravity-cli", n]), 0o700)?;
    }
    let rest = ["installation_id", "conversations", "log", "cache/onboarding.json"].map(|n| path::join("antigravity-cli", n));
    for rel in tokens.iter().chain(&rest) {
        let (src, dst) = (path::join(&from, rel), path::join(&to, rel));
        fs::makedirs_mode(&path::dirname(&dst), 0o700)?;
        if path::exists(&src) {
            std::os::unix::fs::symlink(&src, &dst)?;
        }
    }
    let file = path::join_all(&[&to, "antigravity-cli", "settings.json"]);
    fs::save_json(&file, &V::Dict(settings.copy()), Some(0o600), false).map_err(|e| std::io::Error::other(e.to_string()))?;
    Ok(to)
}

/// 它的对话标成归档的（agy 认 annotations 里的 `<对话>.pbtxt`）：不出现在 agy 的 /resume 列表里，会话库留着（折合金额要读）
pub fn agy_archive(key: &str, conv: &str) {
    if !super::fingerprint::clean::uuid_like(conv) {
        return;
    }
    let tool = agy();
    let notes = path::join_all(&[&tool.sroot, "accounts", &acct_id(key, tool), "gemini", "antigravity-cli", "annotations"]);
    let file = path::join(&notes, &format!("{conv}.pbtxt"));
    if fs::makedirs(&notes).is_ok() && !path::lexists(&file) {
        let _ = fs::put(&file, b"archived:true\n", 0o600);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn why_it_left() {
        let banner = "\n  \x1b[1ma\x1b[0m   第三方 API\n  出口  直连\n\n";
        assert_eq!(last_words(banner), "它退出了");
        let killed = format!("{banner}{}: line 7227: 123 Killed: 9   env x\n", SELF_PATH.as_str());
        assert_eq!(last_words(&killed), "它退出了");
        assert_eq!(
            last_words(&format!("{banner}\x1b[31mError:\x1b[0m 认证失败\n{}: line 9: x\n", SELF_PATH.as_str())),
            "它退出了：Error: 认证失败"
        );
    }
}
