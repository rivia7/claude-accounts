//! cca 启动的会话现在花了多少（docs/dev/cost.md「状态栏里的本次金额」）：
//! - `claude-status`（`cca _claude-status 账号目录名 cca 的进程号`）：cca 启动的 Claude Code 会话里状态栏的命令，经 --settings 交给
//!   Claude Code（accounts.rs 的 `run_args` 用 `claude::status_line`）；见 claude.rs
//! - agy 的状态栏命令（agy.rs 的 `cmd_agy_statusline`）带着 `--pid` 时同样记下、显示本次金额（这里的 agy.rs：cca 照 agy 的会话库算），连同
//!   上下文、5 小时和每周的额度（状态栏 JSON 里的）；再带 `--quiet` 时只记用过的会话，给折合金额认账号；
//!   Codex 的照会话记录算（codex.rs：每一轮做完时 Codex 起的 notify 里算），底栏：认得自定义底栏的 Codex（0.172 起）由 cca 画
//!   （codex_line.rs：只有本次金额、上下文、额度那一段），更早的只加 Codex 自带的上下文、额度那几项
//! - 账号的模型检测（fingerprint/）照现在的阈值说是疑似降智时，cca 的那一段最前面加一句提醒（「Opus 疑似降智」，红的：`suspect_of`、
//!   cost/fmt.rs 的 `with_note`；Codex 的底栏见 codex_line.rs），不然和以前一样
//! - 用户自己配了状态栏的不加 cca 的那一段（2026-12-03 起；以前 cca 的那一段在前、用户的接在后面）：Claude Code 不加 statusLine
//!   （claude.rs 的 `user_line`），agy 的状态栏命令（还兼做通知、记下套餐）原样运行用户的（`run_through`），Codex 的底栏不动
//!   （codex.rs 的 `footer_of`）；agy、Codex 的本次照样记下
//! - 每次会话现在花了多少记在账号目录下的 `live/cli-<cca 的进程号>.json`（live.rs）：_gui state 账号的 cli、手机上的账号状态照它说「本次 $x」
//! - `session-end-line 账号 cca 的进程号`：会话结束后终端里说一句这次花了多少（run_account；end.rs）
//! - `cost-line-set on|off|status`（bash 的 `cca cost line`）：开关，config.json 的 `cost_line`（关是写 false，开是去掉这一项）
//!
//! 第三方 API 账号不带：花的是那家服务商的钱，Claude Code 照官方的价格算的数对不上。

pub mod agy;
pub mod claude;
pub mod codex;
pub mod codex_line;
mod end;
pub mod live;

use super::cost::cost_off_in;
use super::cost::fmt;
use super::{arity, Cmd};
use crate::core::base::{Lock, CFG, SELF_PATH};
use crate::core::ctx::cfg_save;
use crate::core::model::cfg_load;
use crate::core::tool::{t, Tool};
use crate::out;
use crate::py::fs::load_quiet;
use crate::py::obj::{Dict, V};
use crate::py::proc::{environ, getenv, Cmd as Proc};
use crate::py::text::sh_quote;
use crate::py::{die, exit, R};

/// 这个模块的子命令
pub const CMDS: &[Cmd] = &[
    Cmd::all("claude-status", claude::cmd_claude_status),
    Cmd::all("codex-statusline", codex_line::cmd_codex_statusline),
    Cmd::all("session-end-line", end::cmd_session_end_line),
    Cmd::all("cost-line-set", cmd_cost_line_set),
];

/// config.json 里这个开关开着（cost_line 不是 false）：_gui state 的 config.cost_line、手机上那台电脑的一栏照它说。折合金额关掉了
/// （cost 是 false）时开着也不显示（`line_on`）
pub fn line_switch(c: &Dict) -> bool {
    !matches!(c.get("cost_line"), Some(V::Bool(false)))
}

/// 这次启动的会话记不记、显示不显示本次金额（`meter_mode`）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Meter {
    /// 不记：折合金额关着；回归、suite 里的 CCA_COST=off（这一次不统计）
    Off,
    /// 只记、不显示（只有 agy 用：状态栏的命令带 `--pid 进程号 --quiet`）：照样记下这次运行用过哪些会话，折合金额靠它认出账号
    /// （cost/agy.rs 的 `Traces`），金额哪里都不说。折合金额开着、本次金额关着（开关关着，或者这一次 CCA_COST_LINE=off）时
    Record,
    /// 记下并显示本次金额：折合金额开着、开关开着，这一次也没有 CCA_COST_LINE=off（回归、suite 里用它固定启动参数的样子）
    Show,
}

/// 这次启动的会话的 `Meter`：照 config.json（`mode_of`）和这一次的 CCA_COST_LINE、CCA_COST
pub fn meter_mode() -> Meter {
    let c = load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default();
    let off = |k: &str| getenv(k).as_deref() == Some("off");
    mode_of(&c, off("CCA_COST_LINE"), off("CCA_COST"))
}

/// `meter_mode`：c 是 config.json，line_off、cost_off 是这一次带着 CCA_COST_LINE=off、CCA_COST=off
fn mode_of(c: &Dict, line_off: bool, cost_off: bool) -> Meter {
    if cost_off_in(c) {
        Meter::Off
    } else if !line_off && line_switch(c) {
        Meter::Show
    } else if cost_off {
        Meter::Off
    } else {
        Meter::Record
    }
}

/// 这次启动的会话带不带本次金额（Claude Code 的状态栏，Codex 的 notify 和底栏；agy 的直接看 `meter_mode`：还有只记会话的 Record）：`meter_mode` 是 Show
pub fn line_on() -> bool {
    meter_mode() == Meter::Show
}

/// bash 给的 CCA_PID（run_account 的进程号：会话的登记 `cli-<进程号>.json`、状态栏记下的 `live/cli-<进程号>.json` 用的都是它）
pub fn run_pid() -> Option<i64> {
    getenv("CCA_PID").and_then(|p| p.parse::<i64>().ok()).filter(|p| *p > 1)
}

/// 状态栏里 cca 那一段前面的模型检测提醒（cost/fmt.rs 的 `suspect_note`）：账号目录 dir（tool 的）里存着的上次检测照现在的阈值说是
/// 疑似降智时有（fingerprint/report.rs 的 `suspected`），不然是 None（状态栏和以前一样）
pub fn suspect_of(tool: &Tool, dir: &str) -> Option<String> {
    fmt::suspect_note(&crate::cmd::fingerprint::report::suspected(tool, dir))
}

/// 状态栏里的提醒上不上色：设了 NO_COLOR（不空）时不上（同 cca 自己在终端里说的）
pub fn color_ok() -> bool {
    getenv("NO_COLOR").is_none_or(|v| v.is_empty())
}

/// 用户的状态栏命令不带的（起辅助程序时加的）
const ENV_DROP: [&str; 2] = ["CCA_TOOL", "CCA_SELF"];

/// 状态栏的命令（Claude Code 用 bash、agy 用 sh -c 起它，之后每次刷新状态栏都起一次）：辅助程序还在就直接起它，不经 bash 读 cca
/// 开头的几百行（一次省二十多毫秒；agy 最多 300 毫秒起一次）；不在了（换了版本、系统清了缓存目录）退回 `<cca> 分支 参数…`（bash
/// 开头交给那时的辅助程序：开着的会话里写着这条命令，那个分支一直要认）。sub 是辅助程序的子命令，branch 是 bash 开头的分支
pub fn status_command(branch: &str, sub: &str, args: &[String]) -> String {
    let me = sh_quote(&SELF_PATH);
    let rest: String = args.iter().map(|a| format!(" {}", sh_quote(a))).collect();
    let back = format!("{me} {branch}{rest}");
    let Some(h) = std::env::current_exe().ok().and_then(|p| p.to_str().map(str::to_string)) else { return back };
    let h = sh_quote(&h);
    format!("[ -x {h} ] && exec env CCA_TOOL={} CCA_SELF={me} {h} {sub}{rest}; exec {back}", t().name)
}

/// 原样运行用户自己的状态栏命令（用户配了自己的状态栏：cca 的那一段不加。Claude Code 是在用户配好以前、或者由旧版 cca 启动的会话，
/// agy 是一直这样：cca 的状态栏命令还兼做通知、记下套餐，只能由它接着起用户的）：同一份 JSON（input；手动运行时没有，stdin 照旧）、
/// shell 照工具（Claude Code 用 bash、agy 用 sh）、在会话的文件夹里、带着会话的环境（去掉 cca 加的那两个）；输出直接给工具，退出码照它
/// （被信号杀掉的是 128 + 信号，起不来是 127）：和工具自己起它一样
pub fn run_through(shell: &str, cmd: &str, input: Option<Vec<u8>>) -> R<()> {
    let env: Vec<(String, String)> = environ().into_iter().filter(|(k, _)| !ENV_DROP.contains(&k.as_str())).collect();
    let p = Proc::new([shell, "-c", cmd]).env(env);
    let p = match input {
        Some(b) => p.input(b),
        None => p,
    };
    match p.run() {
        Ok(d) if d.rc == 0 => Ok(()),
        Ok(d) => exit(if d.rc < 0 { 128 - d.rc } else { d.rc }),
        Err(_) => exit(127),
    }
}

/// 开关现在的样子：on、off，或者 cost_off（开关开着，可折合金额关掉了：照样不显示）
fn line_state(c: &Dict) -> &'static str {
    if !line_switch(c) {
        "off"
    } else if cost_off_in(c) {
        "cost_off"
    } else {
        "on"
    }
}

/// `cost-line-set on|off`：改 config.json（拿着锁读了再写整份），之后启动的会话才照它（开着的会话的状态栏不变）；手机上那台电脑的
/// 一栏跟着变。`cost-line-set status` 只看。都打印改完以后的样子（`line_state`）
fn cmd_cost_line_set(args: &[String]) -> R<()> {
    arity("cmd_cost_line_set", args, 1, 1)?;
    if args[0] == "status" {
        out!("{}", line_state(&load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default()));
        return Ok(());
    }
    let _lock = Lock::acquire()?;
    let c = cfg_load()?;
    match args[0].as_str() {
        "on" => {
            c.pop("cost_line");
        }
        "off" => c.set("cost_line", false),
        _ => return die("用法：cost-line-set on|off|status"),
    }
    cfg_save(&c)?;
    super::remote::status_kick(); // 手机上那台电脑一栏照新的开关说（remote/status.rs 的 host_of）
    out!("{}", line_state(&c));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict;
    use crate::py::proc::Out;

    #[test]
    fn modes() {
        let on = Dict::new();
        let line_off = dict! { "cost_line" => false };
        let cost_off = dict! { "cost" => false };
        // (config.json, 这一次 CCA_COST_LINE=off, 这一次 CCA_COST=off) → 怎么记
        let cases = [
            (&on, false, false, Meter::Show),
            (&on, false, true, Meter::Show), // 回归里 run CCA_COST_LINE= …：照旧显示
            (&on, true, false, Meter::Record),
            (&on, true, true, Meter::Off), // 回归、suite 的默认：启动参数和以前一样
            (&line_off, false, false, Meter::Record),
            (&line_off, false, true, Meter::Off),
            (&cost_off, false, false, Meter::Off),
            (&cost_off, true, false, Meter::Off),
        ];
        for (c, l, k, want) in cases {
            assert_eq!(mode_of(c, l, k), want, "{} {l} {k}", V::Dict(c.copy()).py_repr());
        }
    }

    #[test]
    fn status_command_runs_the_helper_and_falls_back_to_cca() {
        let c = status_command("_agy-statusline", "agy-statusline", &["alice-1".into(), "--then".into(), "~/sl.sh 'a'".into()]);
        let h = sh_quote(std::env::current_exe().unwrap().to_str().unwrap());
        let me = sh_quote(&SELF_PATH);
        let rest = " alice-1 --then '~/sl.sh '\"'\"'a'\"'\"''";
        assert_eq!(
            c,
            format!(
                "[ -x {h} ] && exec env CCA_TOOL={} CCA_SELF={me} {h} agy-statusline{rest}; exec {me} _agy-statusline{rest}",
                t().name
            )
        );
        // sh 照样拆得开（exec 换成 echo 看它起什么）：辅助程序在时起它，不在时只起 cca 的那个分支，参数一样
        let echo = |c: &str| {
            let out = Proc::new(["sh", "-c", &c.replace("exec ", "echo ")]).stdout(Out::Capture).stderr(Out::Null).run().unwrap();
            out.out().lines().map(str::to_string).collect::<Vec<_>>()
        };
        let exe = std::env::current_exe().unwrap().to_str().unwrap().to_string();
        let args = "alice-1 --then ~/sl.sh 'a'";
        let fallback = format!("{} _agy-statusline {args}", *SELF_PATH);
        assert_eq!(
            echo(&c),
            [format!("env CCA_TOOL={} CCA_SELF={} {exe} agy-statusline {args}", t().name, *SELF_PATH), fallback.clone()]
        );
        assert_eq!(echo(&c.replace(&h, "/nonexistent/cca-core")), [fallback]);
    }
}
