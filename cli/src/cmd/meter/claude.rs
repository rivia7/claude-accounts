//! `claude-status`：cca 启动的 Claude Code 会话里状态栏的命令。cca 经 --settings 交给 Claude Code（`status_line`，accounts.rs 的
//! `run_args`；只给官方账号），命令是 `<cca> _claude-status 账号目录名 cca 的进程号`：辅助程序在时直接起它（meter.rs 的
//! `status_command`），不在了才经 bash 开头的那个分支。
//! Claude Code（2.1.332，读过它的代码）在回复以后、换了模型 / 权限模式 / 窗口大小 / 文件夹时（攒 300 毫秒）、到了额度重置的时候、
//! 设了 refreshInterval 时每隔几秒，用 bash 起它（和钩子一样：在会话的文件夹里、带着会话的环境；新的一次开始时不要上一次没跑完的），
//! 状态栏的 JSON 从 stdin 进；退出码是 0 才显示它的输出（每行去掉两头的空白，空行不要）。它做两件事：
//! - 记下这次会话花了多少（live.rs 的 `live/cli-<进程号>.json`：第一次见到这个会话 id、重新算起、本次的分数变了才写）；本次变了时
//!   叫手机那边更新（最多每分钟一次，被挡住的那一次排到时候补上）
//! - 输出 cca 的那一段（cost/fmt.rs 的 `segment`：本次金额、上下文用了多少、5 小时 / 每周的额度）。用户自己配了状态栏的（`user_line`：--settings 里的
//!   这一份顶掉了它）用同一份 JSON、同样用 bash 接着运行它，它的第一行接在 cca 的那一段后面（`│` 隔开），别的行照旧；它的退出码不是
//!   0 时照 Claude Code 的规矩不显示它的输出，只有 cca 的那一段
//!
//! 出什么错都不说话、退出 0：状态栏上少一段比显示一堆错好

use super::live;
use crate::cmd::arity;
use crate::cmd::cost::fmt::{self, Ctx, Tokens};
use crate::core::model::acct_id;
use crate::core::tool::t;
use crate::py::fs::load_quiet;
use crate::py::obj::{Dict, V};
use crate::py::time::time;
use crate::py::{json, path, R};
use crate::{dict, out_raw, re};
use std::io::{Read, Seek, SeekFrom};

/// 状态栏的 JSON 最多读这么多（agy 的那一份也是）
const INPUT_MAX: u64 = 256 << 10;
/// 用户自己的状态栏命令最多等这么久（秒）：Claude Code 自己不限，可新的一次开始时就不要这一次了，这里只是别让卡住的一直挂着
const USER_WAIT: f64 = 10.0;
/// 会话记录最后这么多字节里找 cost-state（Claude Code 退出时写在最后一行，一行一两 KB）
const TAIL: u64 = 256 << 10;
/// 用户的 statusLine 里照抄的几项（Claude Code 2.1.332 认的：留白、每隔几秒再刷新、藏起 vim 模式的提示）
const COPIED: [&str; 3] = ["padding", "refreshInterval", "hideVimModeIndicator"];

/// 经 --settings 交给 Claude Code 的 statusLine（accounts.rs 的 `run_args`，只给官方账号）：状态栏开着（`line_on`）、bash 给了 CCA_PID
/// （`run_pid`）才有。--settings 里的 statusLine 顶掉用户自己的那一份，所以
/// 它的命令由 `claude-status` 接着运行（`user_line`），留白这些照抄启动的这个文件夹里看得到的那一份
pub fn status_line(key: &str) -> Option<Dict> {
    if !super::line_on() {
        return None;
    }
    let pid = super::run_pid()?;
    let command = super::status_command("_claude-status", "claude-status", &[acct_id(key, t()), pid.to_string()]);
    let line = dict! { "type" => "command", "command" => command };
    let here = std::env::current_dir().ok().and_then(|d| d.to_str().map(str::to_string)).unwrap_or_default();
    if let Some(u) = user_line(&t().master, &here) {
        for k in COPIED {
            if let Some(v) = u.get(k).filter(|v| v.as_num().is_some() || v.is_bool()) {
                line.set(k, v);
            }
        }
    }
    Some(line)
}

/// 用户自己的状态栏：Claude Code 照项目的 .claude/settings.local.json、.claude/settings.json、用户的 settings.json（config_dir 下：
/// 共享的 ~/.claude，账号的配置目录里的 settings.json 链到它）的先后只认一个。type 是 command（没写也算）、命令不空、不是 cca 自己的
/// （`_claude-status`；3.7.6 的 `_claude-statusline` 也带着这几个字）才算；都没有是 None
pub fn user_line(config_dir: &str, project: &str) -> Option<Dict> {
    let mut files = Vec::new();
    if !project.is_empty() {
        files.push(path::join_all(&[project, ".claude", "settings.local.json"]));
        files.push(path::join_all(&[project, ".claude", "settings.json"]));
    }
    files.push(path::join(config_dir, "settings.json"));
    files.iter().find_map(|f| {
        let line = load_quiet(f)?.as_dict()?.dict("statusLine")?;
        let cmd = line.str("command")?;
        let command = line.get("type").is_none_or(|x| x.is_none() || x.as_str() == Some("command"));
        (command && !cmd.trim().is_empty() && !cmd.contains("_claude-status")).then_some(line)
    })
}

/// 一份状态栏的 JSON 里 cca 要的
#[derive(Default)]
struct Seen {
    /// 会话 id（样子不对的当没有）
    sid: String,
    /// cost.total_cost_usd：这个会话到现在的合计（续接的会话带着以前的）
    total: Option<f64>,
    transcript: String,
    /// 项目的文件夹（找项目里的 settings）：workspace.project_dir，没有时是 cwd
    project: String,
    /// 现在的上下文（`ctx_of`）
    ctx: Option<Ctx>,
    /// rate_limits 的 5 小时、每周用了百分之几
    five: Option<f64>,
    week: Option<f64>,
}

impl Seen {
    fn of(d: &Dict) -> Seen {
        let s = |k: &str| d.str(k).map(|v| v.to_string()).unwrap_or_default();
        let used = |w: &str| d.dict("rate_limits").and_then(|r| r.dict(w)).and_then(|x| live::num(&x, "used_percentage"));
        let sid = s("session_id");
        let project = d.dict("workspace").and_then(|w| w.str("project_dir")).map(|p| p.to_string()).filter(|p| !p.is_empty());
        Seen {
            sid: if re!(r"[A-Za-z0-9-]{1,64}").fullmatch(&sid).is_some() { sid } else { String::new() },
            total: d.dict("cost").and_then(|c| live::num(&c, "total_cost_usd")).filter(|x| *x >= 0.0),
            transcript: s("transcript_path"),
            project: project.unwrap_or_else(|| s("cwd")),
            ctx: ctx_of(d),
            five: used("five_hour"),
            week: used("seven_day"),
        }
    }
}

/// 状态栏 JSON 的 context_window 里现在的上下文：current_usage（最近一次请求的用量）的输入、缓存写、缓存读加起来（2.1.334 的
/// total_input_tokens、used_percentage 也是这么算的；早先的版本里 total_input_tokens 是整个会话累计的，所以不读它），上限是
/// context_window_size（这个模型的上下文窗口，1M 的模型是 1000000）。还没回复过（current_usage 是 null，/clear 以后也是）、
/// 样子不对时是 None（不写这一项）
fn ctx_of(d: &Dict) -> Option<Ctx> {
    let c = d.dict("context_window")?;
    let u = c.dict("current_usage")?;
    let n = |k: &str| live::num(&u, k).filter(|x| *x >= 0.0);
    let used = n("input_tokens")? + n("cache_creation_input_tokens").unwrap_or(0.0) + n("cache_read_input_tokens").unwrap_or(0.0);
    let window = live::num(&c, "context_window_size").filter(|x| *x >= 1.0)?;
    Some(Ctx { used: used as i64, window: window as i64 })
}

/// `cca _claude-status 账号目录名 cca 的进程号`（bash 开头交给它；见模块的说明）
pub fn cmd_claude_status(args: &[String]) -> R<()> {
    arity("cmd_claude_status", args, 2, 2)?;
    // SAFETY: 只是问 fd 0 是不是终端（手动运行时不等输入）
    let tty = unsafe { libc::isatty(0) } == 1;
    let mut raw = Vec::new();
    if !tty {
        let _ = std::io::stdin().lock().take(INPUT_MAX + 1).read_to_end(&mut raw);
    }
    let d = if raw.len() as u64 > INPUT_MAX { None } else { json::loads_file_bytes(&raw).ok().and_then(|v| v.as_dict()) };
    let seen = d.as_ref().map(Seen::of).unwrap_or_default();
    let pid = args[1].parse::<i64>().ok().filter(|p| *p > 1);
    let usd = match (t().account_dir(&args[0]), pid) {
        (Some(dir), Some(pid)) => meter(&dir, &args[0], pid, &seen, time()),
        _ => None,
    };
    let ours = fmt::segment(usd, seen.ctx, seen.five, seen.week);
    let theirs = user_line(&t().master, &seen.project)
        .and_then(|l| l.str("command"))
        .and_then(|cmd| super::run_user("bash", &cmd, (!tty).then_some(raw.as_slice()), USER_WAIT));
    let text = super::join(&ours, theirs.as_deref().unwrap_or(""));
    if !text.is_empty() {
        out_raw!("{text}\n");
    }
    Ok(())
}

/// 记下这一次看到的（live.rs 的 `record`：并进记着的那一份，该写才写），返回本次合计。JSON 里没有合计或者会话 id、这个进程号的会话
/// 没登记时是 None（不知道从哪算起，不显示金额）
fn meter(dir: &str, id: &str, pid: i64, seen: &Seen, now: f64) -> Option<f64> {
    let total = seen.total?;
    live::record(dir, id, pid, &seen.sid, total, || first_sight(&seen.transcript), now)
}

/// 第一次见到一个会话时记下的：会话记录在哪（tr）、这时多大（z），和里面最后一条 cost-state（c0：续接的会话里是上次退出时写的那一条，
/// 会话结束时拿这次写的那一条减去它，算出这次的 token 数；会话记录不空却没找到时是 null）
fn first_sight(tr: &str) -> Dict {
    let e = Dict::new();
    if tr.is_empty() {
        return e;
    }
    let size = std::fs::metadata(tr).map(|m| m.len()).unwrap_or(0);
    e.set("tr", tr);
    e.set("z", size as i64);
    if size > 0 {
        e.set("c0", last_cost_state(tr, 0).map_or(V::None, |c| V::Dict(c.to_dict())));
    }
    e
}

/// 会话记录里的一条 cost-state（Claude Code 每次退出时写在最后的这个会话的合计；续接的会话接着以前的算）
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CostState {
    pub usd: f64,
    pub tokens: Tokens,
}

impl CostState {
    /// 会话记录里的一行：totalCostUSD，modelUsage 里各个模型的 token 数加起来
    fn of(d: &Dict) -> Option<CostState> {
        if d.str("type").as_deref() != Some("cost-state") {
            return None;
        }
        let usd = live::num(d, "totalCostUSD").filter(|u| *u >= 0.0)?;
        let mut tokens = Tokens::default();
        for (_, m) in d.dict("modelUsage")?.items() {
            let Some(m) = m.as_dict() else { continue };
            let n = |k: &str| live::num(&m, k).unwrap_or(0.0).max(0.0) as i64;
            tokens = tokens.plus(&Tokens {
                input: n("inputTokens"),
                output: n("outputTokens"),
                cache_read: n("cacheReadInputTokens"),
                cache_write: n("cacheCreationInputTokens"),
            });
        }
        Some(CostState { usd, tokens })
    }

    /// 记进 live.rs 那一份里的样子（c0）
    fn to_dict(self) -> Dict {
        let t = self.tokens;
        dict! { "usd" => self.usd, "in" => t.input, "out" => t.output, "cr" => t.cache_read, "cw" => t.cache_write }
    }

    /// to_dict 的反过来；样子不对是 None
    pub fn from_dict(d: &Dict) -> Option<CostState> {
        let n = |k: &str| live::num(d, k).filter(|x| *x >= 0.0);
        Some(CostState {
            usd: n("usd")?,
            tokens: Tokens {
                input: n("in")? as i64,
                output: n("out")? as i64,
                cache_read: n("cr")? as i64,
                cache_write: n("cw")? as i64,
            },
        })
    }
}

/// 会话记录里从 from（字节，一行的开头）往后、最多最后 TAIL 字节里最后一条 cost-state；没有、读不了是 None
pub fn last_cost_state(tr: &str, from: u64) -> Option<CostState> {
    let mut f = std::fs::File::open(tr).ok()?;
    let size = f.metadata().ok()?.len();
    let start = from.max(size.saturating_sub(TAIL));
    if start >= size {
        return None;
    }
    f.seek(SeekFrom::Start(start)).ok()?;
    let mut buf = Vec::new();
    f.take(size - start).read_to_end(&mut buf).ok()?;
    // 从一行的中间开始读的：第一行不完整，不要
    let body = if start > from { buf.splitn(2, |b| *b == b'\n').nth(1)? } else { &buf[..] };
    body.split(|b| *b == b'\n').rev().find_map(|line| {
        if !line.windows(12).any(|w| w == b"\"cost-state\"") {
            return None;
        }
        CostState::of(&json::loads_file_bytes(line).ok()?.as_dict()?)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_input() {
        let d = json::loads(r#"{"session_id":"3d1b-9f","transcript_path":"/p/3d1b-9f.jsonl","cwd":"/w","workspace":{"project_dir":"/proj"},"cost":{"total_cost_usd":0.25},"rate_limits":{"five_hour":{"used_percentage":31.6,"resets_at":1},"seven_day":{"used_percentage":40}}}"#)
            .unwrap()
            .as_dict()
            .unwrap();
        let s = Seen::of(&d);
        assert_eq!((s.sid.as_str(), s.total, s.project.as_str()), ("3d1b-9f", Some(0.25), "/proj"));
        assert_eq!((s.five, s.week, s.ctx), (Some(31.6), Some(40.0), None));
        let bad = json::loads(r#"{"session_id":"../x","cost":{"total_cost_usd":-1},"cwd":"/w"}"#).unwrap().as_dict().unwrap();
        let s = Seen::of(&bad);
        assert_eq!((s.sid.as_str(), s.total, s.project.as_str(), s.five), ("", None, "/w", None));
    }

    /// 上下文照 current_usage 加起来（不读 total_input_tokens：早先的版本里它是累计的），上限照 context_window_size；还没回复过、
    /// 样子不对时没有
    #[test]
    fn reads_the_context() {
        let ctx = |cw: &str| {
            Seen::of(&json::loads(&format!(r#"{{"session_id":"s","context_window":{cw}}}"#)).unwrap().as_dict().unwrap()).ctx
        };
        // Claude Code 2.1.334 回复过以后的样子（total_input_tokens 故意写得不一样：不读它）
        assert_eq!(
            ctx(
                r#"{"total_input_tokens":9,"total_output_tokens":120,"context_window_size":1000000,"current_usage":{"input_tokens":6,"output_tokens":120,"cache_creation_input_tokens":2450,"cache_read_input_tokens":310000},"used_percentage":31,"remaining_percentage":69}"#
            ),
            Some(Ctx { used: 312_456, window: 1_000_000 })
        );
        assert_eq!(
            ctx(r#"{"context_window_size":200000,"current_usage":{"input_tokens":15234}}"#),
            Some(Ctx { used: 15_234, window: 200_000 })
        );
        // 还没回复过（/clear 以后也是）：current_usage 是 null
        assert_eq!(
            ctx(r#"{"total_input_tokens":0,"context_window_size":1000000,"current_usage":null,"used_percentage":null}"#),
            None
        );
        // 样子不对：没有上限、上限是 0、输入是负的、不是数
        assert_eq!(ctx(r#"{"current_usage":{"input_tokens":5}}"#), None);
        assert_eq!(ctx(r#"{"context_window_size":0,"current_usage":{"input_tokens":5}}"#), None);
        assert_eq!(ctx(r#"{"context_window_size":200000,"current_usage":{"input_tokens":-5}}"#), None);
        assert_eq!(ctx(r#"{"context_window_size":"1M","current_usage":{"input_tokens":5}}"#), None);
        assert_eq!(ctx(r#"null"#), None);
    }

    #[test]
    fn finds_the_last_cost_state() {
        let dir = std::env::temp_dir().join(format!("cca-meter-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let tr = dir.join("s.jsonl");
        let cs = |usd: f64, n: i64| {
            format!(
                r#"{{"type":"cost-state","sessionId":"s","totalCostUSD":{usd},"modelUsage":{{"a":{{"inputTokens":{n},"outputTokens":2,"cacheReadInputTokens":3,"cacheCreationInputTokens":4}},"b":{{"inputTokens":1,"outputTokens":1}}}}}}"#
            )
        };
        let first = format!("{{\"type\":\"user\"}}\n{}\n", cs(1.5, 10));
        std::fs::write(&tr, &first).unwrap();
        let tr_s = tr.to_str().unwrap();
        let c0 = last_cost_state(tr_s, 0).unwrap();
        assert_eq!(c0, CostState { usd: 1.5, tokens: Tokens { input: 11, output: 3, cache_read: 3, cache_write: 4 } });
        assert_eq!(CostState::from_dict(&c0.to_dict()), Some(c0));
        // 这次运行写的那一条在 first 的长度以后
        assert_eq!(last_cost_state(tr_s, first.len() as u64), None);
        std::fs::write(&tr, format!("{first}{{\"type\":\"assistant\"}}\n{}\n", cs(2.0, 30))).unwrap();
        assert_eq!(last_cost_state(tr_s, first.len() as u64).map(|c| c.usd), Some(2.0));
        let seen = first_sight(tr_s);
        assert_eq!(seen.get("z").and_then(|z| z.as_int()), Some(std::fs::metadata(&tr).unwrap().len() as i64));
        assert!(first_sight(dir.join("none.jsonl").to_str().unwrap()).get("c0").is_none());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn users_own_line() {
        let dir = std::env::temp_dir().join(format!("cca-userline-{}", std::process::id()));
        let (cfg, proj) = (dir.join("cfg"), dir.join("proj"));
        std::fs::create_dir_all(proj.join(".claude")).unwrap();
        std::fs::create_dir_all(&cfg).unwrap();
        let (c, p) = (cfg.to_str().unwrap(), proj.to_str().unwrap());
        assert!(user_line(c, p).is_none());
        std::fs::write(cfg.join("settings.json"), r#"{"statusLine":{"type":"command","command":"echo user","padding":1}}"#)
            .unwrap();
        assert_eq!(user_line(c, p).and_then(|l| l.str("command")).as_deref(), Some("echo user"));
        std::fs::write(proj.join(".claude/settings.json"), r#"{"statusLine":{"type":"command","command":"echo project"}}"#)
            .unwrap();
        assert_eq!(user_line(c, p).and_then(|l| l.str("command")).as_deref(), Some("echo project"));
        // cca 自己的不算（不会自己调自己）；命令是空的也不算
        std::fs::write(
            proj.join(".claude/settings.local.json"),
            r#"{"statusLine":{"type":"command","command":"/x/cca _claude-status a 1"}}"#,
        )
        .unwrap();
        assert_eq!(user_line(c, p).and_then(|l| l.str("command")).as_deref(), Some("echo project"));
        std::fs::write(proj.join(".claude/settings.local.json"), r#"{"statusLine":{"type":"command","command":"echo local"}}"#)
            .unwrap();
        assert_eq!(user_line(c, p).and_then(|l| l.str("command")).as_deref(), Some("echo local"));
        assert_eq!(user_line(c, "").and_then(|l| l.str("command")).as_deref(), Some("echo user"));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
