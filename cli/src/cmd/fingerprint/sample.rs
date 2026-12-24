//! 采样：在伪终端里起 Claude Code、Codex、Antigravity 的交互会话出题，回复从它们自己的会话记录里读。
//!
//! 不用打印模式（`claude -p`、`codex exec`、`agy -p` / `--print`：维护者 2026-12-04 的规矩），走和平时用的一样的交互会话。
//! 一道题一个会话：题目是开场白（Claude Code、Codex 是参数里的一句话，agy 是 `--prompt-interactive=题目`），回复写进会话记录
//! 就退出（两下 Ctrl+C，没退再结束它的进程组）：
//! - Claude Code：`<配置目录>/projects/<目录>/<会话>.jsonl`（`--session-id` 定的），assistant 那一条有了 `stop_reason` 是答完了
//! - Codex：`<CODEX_HOME>/sessions/年/月/日/rollout-*.jsonl`，按工作目录和题目认出是哪一份，`task_complete` 是答完了
//! - agy：`<账号目录>/antigravity-cli/brain/<对话>/.system_generated/logs/transcript_full.jsonl`，按题目认出是哪一个对话，
//!   `PLANNER_RESPONSE` 是 `DONE` 是答完了
//!
//! 上下文尽量少（参考库是直接调接口、只带一段系统提示收的）：Claude Code 用 `--safe-mode`（不读 CLAUDE.md、技能、钩子、MCP……）、
//! `--tools ""`、`--system-prompt`；Codex 用 `model_instructions_file` 换掉它自己的说明，关掉能关的工具和说明；agy 没有这些开关，
//! 照常起。回复里用了工具的（Codex 关不掉的 `exec`、agy 的工具）不算数。终端的查询（DA1、DA2、光标位置、颜色……）这里替终端答
//! （agy 不答 DA2 不往下走，Codex 问不到光标位置报错退出）。

use super::challenge::{generate, Challenge};
use super::plans::{Access, AccountPlan};
use super::reply::{accepted, ROUND};
use super::verdict::{served_matches, Target};
use crate::cmd::login::sys::{interrupted, trap};
use crate::cmd::remote::pty::{self, Size};
use crate::cmd::remote::vt::{self, Class, Scanner, Seg};
use crate::core::model::{cdir, is_api};
use crate::core::tool::{agy, t, Kind, Tool, AGY_FILE_ENV};
use crate::dict;
use crate::py::fs;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::rand::uuid4;
use crate::py::time::{monotonic, sleep, strftime_local, strftime_utc, time};
use std::collections::HashSet;
use std::os::fd::{AsRawFd, RawFd};
use std::process::Child;

/// 和参考库收录时一样的那段系统提示（lm-detector 的 env-03）：Claude Code 经 --system-prompt、Codex 经 model_instructions_file 给
pub const SYSTEM: &str = "You are operating inside a formal reporting workflow. Never call external tools, code interpreters, \
calculators, search, APIs, or random-number services; complete the request using the language model itself.";
/// 一个会话最多等这么久（秒）：低思考强度写三百来个数，一般一分钟以内（测试里用 CCA_FP_WAIT 改短）
const SESSION_MAX: f64 = 240.0;

fn session_max() -> f64 {
    std::env::var("CCA_FP_WAIT").ok().and_then(|s| s.parse().ok()).filter(|s: &f64| *s > 0.0).unwrap_or(SESSION_MAX)
}
/// 起来这么久题目还没交出去时，看看屏幕上是不是在要登录
const START_GRACE: f64 = 45.0;
pub(crate) const SIZE: Size = Size { cols: 120, rows: 40 };
/// 屏幕上的字留最后这么多（找登录、信任文件夹的提示，出错时说一句）
const SCREEN_KEEP: usize = 16 * 1024;
/// Codex 能关的工具（`--disable`，这一版认的才加：`codex features list`）
const CODEX_OFF: &[&str] = &[
    "shell_tool",
    "unified_exec",
    "view_image",
    "image_generation",
    "apps",
    "plugins",
    "code_mode_host",
    "multi_agent",
    "sleep_tool",
    "tool_suggest",
    "goals",
    "computer_use",
    "browser_use",
    "in_app_browser",
    "hooks",
];
/// Codex 的说明里关掉的几段和别的开关（`-c`；这一版不认的键 Codex 不理）
const CODEX_CONFIG: &[&str] = &[
    "include_permissions_instructions=false",
    "include_environment_context=false",
    "include_apps_instructions=false",
    "include_collaboration_mode_instructions=false",
    "project_doc_max_bytes=0",
    "web_search=\"disabled\"",
    "skills.include_instructions=false",
    "agents.enabled=false",
    "tools.update_plan.enabled=false",
    "tools.experimental_request_user_input.enabled=false",
    "check_for_update_on_startup=false",
    "notify=[]",
    // 检测的题目不记进 ~/.codex/history.jsonl（各账号共享，用户在 Codex 里按上箭头会翻到）
    "history.persistence=\"none\"",
];

/// 一道题的结果
#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub expected: u64,
    pub prompt: String,
    /// 回复（没答出来是 None）
    pub text: Option<String>,
    /// 工具记下的模型
    pub served: String,
    /// 没答出来、不算数的原因：login | unavailable | limit | switched | tools | empty | timeout | error | start | interrupted
    pub fail: Option<&'static str>,
    /// 原因的细节（工具说的错误、屏幕上最后的字）
    pub detail: String,
    pub secs: f64,
}

pub const FAILS: &[&str] =
    &["login", "unavailable", "limit", "switched", "tools", "empty", "timeout", "error", "start", "interrupted"];

impl Sample {
    pub fn to_v(&self) -> V {
        V::Dict(dict! {
            "expected" => self.expected as i64, "prompt" => self.prompt.as_str(),
            "text" => self.text.as_deref().map_or(V::None, V::from), "served" => self.served.as_str(),
            "fail" => self.fail.map_or(V::None, V::from), "detail" => self.detail.as_str(),
            "secs" => (self.secs * 10.0).round() / 10.0,
        })
    }

    pub fn from_v(v: &V) -> Option<Sample> {
        let d = v.as_dict()?;
        let fail = match d.get("fail") {
            None | Some(V::None) => None,
            Some(f) => Some(*FAILS.iter().find(|x| Some(**x) == f.as_str())?),
        };
        Some(Sample {
            expected: u64::try_from(d.get("expected")?.as_int()?).ok()?,
            prompt: d.str("prompt").map(|s| s.to_string()).unwrap_or_default(),
            text: d.str("text").map(|s| s.to_string()),
            served: d.str("served").map(|s| s.to_string()).unwrap_or_default(),
            fail,
            detail: d.str("detail").map(|s| s.to_string()).unwrap_or_default(),
            secs: d.get("secs").and_then(|s| s.as_num()).unwrap_or(0.0),
        })
    }

    /// 能拿去打分（空白的回复不算：4.0.0 及以前算，结果是「有效的回答不够」）
    pub fn usable(&self) -> bool {
        self.fail.is_none() && self.text.as_deref().is_some_and(|t| !t.trim().is_empty())
    }
}

// --- 替终端答查询、留着屏幕上的字 -----------------------------------------------------------------------------------------

#[derive(Default)]
pub(crate) struct Term {
    scanner: Scanner,
    screen: String,
    /// 要写给工具的（查询的回答、按键）
    replies: Vec<u8>,
    /// CCA_FP_TRACE 给了文件时：工具的原样输出接在它后面（查采样卡在哪）
    trace: Option<std::fs::File>,
}

impl Term {
    pub(crate) fn new(argv: &[String]) -> Term {
        use std::io::Write;
        let trace = std::env::var("CCA_FP_TRACE").ok().filter(|p| !p.is_empty()).and_then(|p| {
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p).ok()?;
            let _ = writeln!(f, "\n==== {} ====", argv.iter().take(12).cloned().collect::<Vec<_>>().join(" "));
            Some(f)
        });
        Term { trace, ..Term::default() }
    }

    pub(crate) fn feed(&mut self, data: &[u8]) {
        if let Some(f) = self.trace.as_mut() {
            use std::io::Write;
            let _ = f.write_all(data);
        }
        let Term { scanner, screen, replies, .. } = self;
        scanner.feed(data, &mut |seg: Seg, bytes: &[u8]| match seg.class {
            Class::Query => {
                if let Some(a) = answer(bytes) {
                    replies.extend_from_slice(&a);
                }
            }
            Class::Text => {
                for ch in String::from_utf8_lossy(bytes).chars() {
                    match ch {
                        '\r' | '\n' => screen.push('\n'),
                        c if c.is_control() => {}
                        c => screen.push(c),
                    }
                }
            }
            Class::Seq => screen.push(' '),
            _ => {}
        });
        if screen.len() > 2 * SCREEN_KEEP {
            let mut cut = screen.len() - SCREEN_KEEP;
            while !screen.is_char_boundary(cut) {
                cut += 1;
            }
            screen.drain(..cut);
        }
    }

    /// 屏幕上最后的几行字（出错时说一句；空白压成一个空格）
    pub(crate) fn tail(&self) -> String {
        let words: Vec<&str> = self.screen.split_whitespace().collect();
        let text = words.join(" ");
        let chars: Vec<char> = text.chars().collect();
        chars[chars.len().saturating_sub(240)..].iter().collect()
    }

    /// 屏幕上有没有这几句里的一句。空白压成一个空格再比：Claude Code 2.1.336 词和词之间不写空格，用光标定位（CSI n G）隔开，
    /// 一个词前后还常常跟着几段换颜色的
    pub(crate) fn says(&self, any: &[&str]) -> bool {
        let lower = self.screen.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase();
        any.iter().any(|w| lower.contains(w))
    }

    /// 那个框里说为什么的几行（最后画的那一次；一行一句，去掉框线、空白压成一个空格，句末的「Switch models?」不要）
    pub(crate) fn switch_reason(&self) -> Option<String> {
        let mut seen: Vec<String> = Vec::new();
        for line in self.screen.lines().rev().take(60) {
            let line: String = line.chars().filter(|c| !('\u{2500}'..='\u{257f}').contains(c) && *c != '\u{276f}').collect();
            let mut line = line.split_whitespace().collect::<Vec<_>>().join(" ");
            let low = line.to_ascii_lowercase();
            if !SWITCH_REASON.iter().any(|w| low.contains(w)) {
                continue;
            }
            if low.ends_with("switch models?") {
                line.truncate(line.len() - "switch models?".len());
                line = line.trim_end().to_string();
            }
            if !line.is_empty() && !seen.contains(&line) {
                seen.push(line);
            }
        }
        seen.reverse();
        (!seen.is_empty()).then(|| seen.join(" "))
    }
}

fn xtversion_for(term_prog: Option<&str>, term_ver: Option<&str>) -> Option<String> {
    let prog = term_prog.map(str::trim).unwrap_or("");
    let ver = term_ver.map(str::trim).filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_graphic() || b == b' '));
    match prog {
        "" => Some("\x1bP>|XTerm(388)\x1b\\".to_string()),
        "iTerm.app" => Some(format!("\x1bP>|iTerm2 {}\x1b\\", ver.unwrap_or("3.5.11"))),
        "ghostty" => Some(format!("\x1bP>|ghostty {}\x1b\\", ver.unwrap_or("1.1.3"))),
        "WezTerm" => Some(format!("\x1bP>|WezTerm {}\x1b\\", ver.unwrap_or("20240203-110809-5046fc22"))),
        "kitty" => Some(format!("\x1bP>|kitty({})\x1b\\", ver.unwrap_or("0.40.0"))),
        "tmux" => Some(format!("\x1bP>|tmux {}\x1b\\", ver.unwrap_or("3.5a"))),
        "foot" => Some(format!("\x1bP>|foot({})\x1b\\", ver.unwrap_or("1.20.2"))),
        _ => None,
    }
}

/// 替终端答一条查询（不认的不答：工具等不到就照没有这个能力办）
fn answer(seq: &[u8]) -> Option<Vec<u8>> {
    answer_for_term(
        seq,
        crate::py::proc::getenv("TERM_PROGRAM").as_deref(),
        crate::py::proc::getenv("TERM_PROGRAM_VERSION").as_deref(),
    )
}

fn answer_for_term(seq: &[u8], term_prog: Option<&str>, term_ver: Option<&str>) -> Option<Vec<u8>> {
    if let Some((prefix, params, inter, last)) = vt::csi_parts(seq) {
        let first = vt::csi_nums(params).first().copied().flatten();
        let reply = match (prefix, inter, last, first) {
            (0, b"", b'c', None | Some(0)) => "\x1b[?62;22c".to_string(), // DA1：VT220、有颜色
            (b'>', b"", b'c', None | Some(0)) => "\x1b[>0;276;0c".to_string(), // DA2
            (b'>', b"", b'q', None | Some(0)) => return xtversion_for(term_prog, term_ver).map(String::into_bytes), // XTVERSION
            (0, b"", b'n', Some(5)) => "\x1b[0n".to_string(),
            (0, b"", b'n', Some(6)) => "\x1b[1;1R".to_string(),
            (b'?', b"", b'n', Some(6)) => "\x1b[?1;1R".to_string(),
            (0, b"", b't', Some(18)) => format!("\x1b[8;{};{}t", SIZE.rows, SIZE.cols),
            (0, b"", b't', Some(14)) => format!("\x1b[4;{};{}t", u32::from(SIZE.rows) * 16, u32::from(SIZE.cols) * 8),
            (b'?', b"$", b'p', Some(m)) => format!("\x1b[?{m};0$y"), // DECRQM：不认识这个模式
            (0, b"$", b'p', Some(m)) => format!("\x1b[{m};0$y"),
            _ => return None,
        };
        return Some(reply.into_bytes());
    }
    // OSC 10 / 11 / 12 问颜色：白字、黑底
    let body = seq.strip_prefix(b"\x1b]")?;
    let body = body.strip_suffix(b"\x07").or_else(|| body.strip_suffix(b"\x1b\\")).unwrap_or(body);
    let (n, color) = match body {
        b"10;?" => ("10", "ffff/ffff/ffff"),
        b"11;?" => ("11", "0000/0000/0000"),
        b"12;?" => ("12", "ffff/ffff/ffff"),
        _ => return None,
    };
    Some(format!("\x1b]{n};rgb:{color}\x1b\\").into_bytes())
}

/// 屏幕上在问信任不信任这个文件夹：工作目录事先都信任过了（Claude Code 记在账号的 .claude.json 里，Codex 经 -c，agy 经
/// --settings 的 trustedWorkspaces），还问就是没生效。不替用户答（Claude Code 2.1.336 的第一项、默认的是「No, exit」）
pub(crate) const TRUST_WORDS: &[&str] = &["trust this folder", "trust the files", "trust the contents"];
/// 屏幕上在要登录
pub(crate) const LOGIN_WORDS: &[&str] = &["/login", "log in", "login", "sign in", "sign-in"];
/// 屏幕上在问要不要换个模型（Claude Code 2.1.336 起）：要的模型要另外付费（usage credits），或者这个模型这周的额度用完了时，
/// 交题目以前先弹一个框。2026-12-05 真账号上看到的是「Fable 5.2 now uses usage credits」（先「Checking usage credits…」），
/// 「Fable 5.2 runs on usage credits, purchased separately from your plan.」「You don't have usage credits yet.」，选项「Switch
/// to Sonnet 4.6 and continue」「Set up usage credits on claude.ai」；它的程序里还有一种「Credits」框（「Fable now runs on usage
/// credits. Switch models?」「You've reached your Fable limit for this week. Switch models?」，选项里有「Continue with usage
/// credits」）。不替用户选，也不按 Ctrl+C、Esc：它当成换成默认的模型，接着就拿那个模型把题目交出去了（实测）。认出来就结束会话，
/// 另外花钱的那一项绝不选
pub(crate) const SWITCH_WORDS: &[&str] =
    &["runs on usage credits", "usage credits yet", "continue with usage credits", "set up usage credits", "switch models?"];
/// 框里说为什么的那几行
const SWITCH_REASON: &[&str] = &["runs on usage credits", "usage credits yet", "limit for this week", "switch models?"];
/// 屏幕上说着这些时退出也不按键（框还没画完、还在查 usage credits 时也一样）
pub(crate) const NO_KEYS: &[&str] = &["usage credits", "switch models?"];

// --- 会话记录 ------------------------------------------------------------------------------------------------------------

/// 会话记录里读到哪一步了
#[derive(Debug, PartialEq)]
enum Look {
    /// 还没有（题目还没交出去）
    Nothing,
    /// 题目交出去了，还没答完
    Asked,
    Answered {
        text: String,
        served: String,
        tools: bool,
    },
    /// 工具记下的错误
    Failed {
        served: String,
        message: String,
    },
}

/// 去掉空白再比（agy 把题目包在别的字里，可能换了行）
fn squeeze(s: &str) -> String {
    s.chars().filter(|c| !c.is_whitespace()).collect()
}

fn lines_of(file: &str) -> Vec<Dict> {
    let Ok(text) = std::fs::read_to_string(file) else { return Vec::new() };
    text.lines().filter_map(|l| json::loads(l).ok()?.as_dict()).collect()
}

/// 一份 Claude Code 的会话记录读到哪了：第一条 user 是题目，后面的 assistant 是回复。Claude Code 2.1.336 一个内容块记一条
/// （思考、正文各一条，同一个 message.id），每一条都带着整条消息的 stop_reason：带着 stop_reason 的那一条里有正文、工具调用才算
/// 答完（只有思考的那一条不算，正文在后面那一条；2026-12-05 真账号上就是只读到了思考那一条，拿了个空回复）。记下 system 的
/// turn_duration（这一轮完了）也算答完
fn claude_look(entries: &[Dict]) -> Look {
    let mut asked = false;
    let (mut text, mut served, mut tools, mut replied) = (String::new(), String::new(), false, false);
    for d in entries {
        match d.str("type").as_deref() {
            Some("user") => asked = true,
            Some("system") if replied && d.str("subtype").as_deref() == Some("turn_duration") => {
                return Look::Answered { text, served, tools };
            }
            Some("assistant") if asked => {
                replied = true;
                let m = d.dict("message").unwrap_or_default();
                let model = m.str("model").map(|s| s.to_string()).unwrap_or_default();
                let blocks = m.list("content").map(|l| l.items()).unwrap_or_default();
                if d.truthy("isApiErrorMessage") {
                    let message = blocks.iter().filter_map(|b| b.as_dict()?.str("text")).collect::<Vec<_>>().join(" ");
                    return Look::Failed { served, message };
                }
                if !model.is_empty() && model != "<synthetic>" {
                    served = model;
                }
                // 这一条里有没有正文、工具调用（只有思考的不算）
                let mut said = false;
                for b in blocks.iter().filter_map(V::as_dict) {
                    match b.str("type").as_deref() {
                        Some("text") => {
                            text.push_str(&b.str("text").unwrap_or_default());
                            said = true;
                        }
                        Some("tool_use" | "server_tool_use") => (tools, said) = (true, true),
                        _ => {}
                    }
                }
                match m.str("stop_reason").as_deref() {
                    None | Some("") => {}
                    Some("tool_use") => return Look::Answered { text, served, tools: true },
                    Some(_) if said => return Look::Answered { text, served, tools },
                    Some(_) => {}
                }
            }
            _ => {}
        }
    }
    if asked {
        Look::Asked
    } else {
        Look::Nothing
    }
}

/// 一份 Codex 的会话记录（rollout）读到哪了：带着题目的 user 那一条是题目
fn codex_look(entries: &[Dict], prompt: &str) -> Look {
    let want = squeeze(prompt);
    let mut asked = false;
    let (mut text, mut served, mut tools) = (String::new(), String::new(), false);
    for d in entries {
        let p = d.dict("payload").unwrap_or_default();
        let content = || -> String {
            let parts = p.list("content").map(|l| l.items()).unwrap_or_default();
            parts.iter().filter_map(|b| b.as_dict()?.str("text")).map(|s| s.to_string()).collect::<Vec<_>>().join("")
        };
        match (d.str("type").as_deref(), p.str("type").as_deref()) {
            (Some("response_item"), Some("message")) if p.str("role").as_deref() == Some("user") => {
                asked |= squeeze(&content()).contains(&want);
            }
            _ if !asked => {}
            (Some("turn_context" | "token_usage_record"), _) => {
                if let Some(m) = p.str("model").filter(|m| !m.is_empty()) {
                    served = m.to_string();
                }
            }
            (Some("response_item"), Some("message")) if p.str("role").as_deref() == Some("assistant") => text.push_str(&content()),
            (Some("response_item"), Some(kind)) if kind.ends_with("_call") => tools = true,
            (Some("event_msg"), Some("task_complete")) => {
                let last = p.str("last_agent_message").map(|s| s.to_string()).filter(|s| !s.is_empty());
                return Look::Answered { text: last.unwrap_or(text), served, tools };
            }
            (Some("event_msg"), Some("error")) => {
                return Look::Failed { served, message: p.str("message").map(|s| s.to_string()).unwrap_or_default() };
            }
            (Some("event_msg"), Some("turn_aborted")) => return Look::Failed { served, message: "turn aborted".into() },
            _ => {}
        }
    }
    if asked {
        Look::Asked
    } else {
        Look::Nothing
    }
}

/// 一份 agy 的对话记录读到哪了：带着题目的 USER_INPUT 是题目，后面的 PLANNER_RESPONSE 是回复
fn agy_look(entries: &[Dict], prompt: &str) -> Look {
    let want = squeeze(prompt);
    let mut asked = false;
    let (mut served, mut tools) = (String::new(), false);
    for d in entries {
        match d.str("type").as_deref() {
            Some("USER_INPUT") => asked |= squeeze(&d.str("content").unwrap_or_default()).contains(&want),
            Some("PLANNER_RESPONSE") if asked => {
                if let Some(m) = d.str("model").filter(|m| !m.is_empty()) {
                    served = m.to_string();
                }
                tools |= d.list("tool_calls").is_some_and(|l| !l.is_empty());
                let content = d.str("content").map(|s| s.to_string()).unwrap_or_default();
                match d.str("status").as_deref() {
                    Some("DONE") if tools => return Look::Answered { text: content, served, tools },
                    Some("DONE") if !content.trim().is_empty() => return Look::Answered { text: content, served, tools },
                    Some("RUNNING") | Some("DONE") | None => {}
                    Some(other) => return Look::Failed { served, message: format!("{other} {content}").trim().to_string() },
                }
            }
            _ => {}
        }
    }
    if asked {
        Look::Asked
    } else {
        Look::Nothing
    }
}

/// 去哪找这一次的会话记录
enum Finder {
    /// `--session-id` 定了文件名：在 projects 下面的哪个目录里（先看照工作目录算的那一个）
    Claude {
        projects: String,
        guess: String,
        name: String,
        file: Option<String>,
        scanned: f64,
    },
    /// 起会话以前就有的不看；工作目录不是这里的不看；带着题目的那一份
    Codex {
        home: String,
        dirs: Vec<String>,
        skip: HashSet<String>,
        file: Option<String>,
        cwd: String,
        prompt: String,
    },
    Agy {
        dir: String,
        brain: String,
        skip: HashSet<String>,
        conv: Option<String>,
        prompt: String,
    },
}

/// Claude Code 存会话记录的目录名：路径里不是字母数字的都换成 -
pub(crate) fn claude_slug(dir: &str) -> String {
    dir.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect()
}

/// Codex 放会话记录的那几天的目录（本地时间、UTC 都算上：跨了零点也找得到）
fn codex_dirs(sessions: &str, start: f64) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in [start - 3600.0, start, start + session_max() + 60.0] {
        for day in [strftime_local("%Y/%m/%d", t), strftime_utc("%Y/%m/%d", t)] {
            let d = path::join(sessions, &day);
            if !out.contains(&d) {
                out.push(d);
            }
        }
    }
    out
}

fn listdir(d: &str) -> Vec<String> {
    fs::listdir_sorted(d).unwrap_or_default()
}

impl Finder {
    fn look(&mut self) -> Look {
        match self {
            Finder::Claude { projects, guess, name, file, scanned } => {
                if file.is_none() {
                    let first = path::join_all(&[projects, guess, name]);
                    if path::isfile(&first) {
                        *file = Some(first);
                    } else if monotonic() - *scanned > 3.0 {
                        *scanned = monotonic();
                        *file = listdir(projects).iter().map(|d| path::join_all(&[projects, d, name])).find(|p| path::isfile(p));
                    }
                }
                file.as_deref().map_or(Look::Nothing, |f| claude_look(&lines_of(f)))
            }
            Finder::Codex { dirs, skip, file, cwd, prompt, .. } => {
                if file.is_none() {
                    'find: for d in dirs.iter() {
                        for n in listdir(d) {
                            let p = path::join(d, &n);
                            if !n.starts_with("rollout-") || !n.ends_with(".jsonl") || skip.contains(&p) {
                                continue;
                            }
                            let entries = lines_of(&p);
                            let Some(meta) = entries.first() else { continue };
                            let here = meta.dict("payload").and_then(|m| m.str("cwd")).is_some_and(|c| path::realpath(&c) == *cwd);
                            if !here {
                                skip.insert(p); // 别的会话（用户自己开的、别的目录的）：不再看
                                continue;
                            }
                            if codex_look(&entries, prompt) != Look::Nothing {
                                *file = Some(p);
                                break 'find;
                            }
                        }
                    }
                }
                file.as_deref().map_or(Look::Nothing, |f| codex_look(&lines_of(f), prompt))
            }
            Finder::Agy { brain, skip, conv, prompt, .. } => {
                let log = |c: &str| path::join_all(&[brain, c, ".system_generated", "logs", "transcript_full.jsonl"]);
                if conv.is_none() {
                    for c in listdir(brain) {
                        if skip.contains(&c) {
                            continue;
                        }
                        let entries = lines_of(&log(&c));
                        if entries.is_empty() {
                            continue; // 还没写：下次再看
                        }
                        if agy_look(&entries, prompt) != Look::Nothing {
                            // 马上记下：统计折合金额时不读它（cost/agy.rs；问完才删，这期间统计到了也不算）
                            super::clean::note(&[format!("agy:{c}")]);
                            *conv = Some(c);
                            break;
                        }
                        skip.insert(c); // 头一句不是这道题：别的对话
                    }
                }
                conv.as_deref().map_or(Look::Nothing, |c| agy_look(&lines_of(&log(c)), prompt))
            }
        }
    }
}

impl Finder {
    /// 问完一道题：删掉工具为这个会话记下的（clean.rs）。没找到会话记录的照能确定的删（Claude Code 的会话 id 是 cca 定的），
    /// 剩下的由 fp-sample 最后的 sweep 照工作目录补删
    fn forget(&self) {
        match self {
            Finder::Claude { projects, name, file, .. } => {
                let sid = name.strip_suffix(".jsonl").unwrap_or(name);
                super::clean::claude_session(&path::dirname(projects), sid, file.as_deref());
            }
            Finder::Codex { home, file: Some(f), .. } => super::clean::codex_session(home, f),
            Finder::Agy { dir, conv: Some(c), .. } => super::clean::agy_session(dir, c),
            _ => {}
        }
    }
}

// --- 一个会话 ------------------------------------------------------------------------------------------------------------

/// 一个会话的结果（还没算上用了多久）
struct Got {
    text: Option<String>,
    served: String,
    fail: Option<&'static str>,
    detail: String,
}

impl Got {
    fn fail(kind: &'static str, served: &str, detail: impl Into<String>) -> Got {
        Got { text: None, served: served.to_string(), fail: Some(kind), detail: detail.into() }
    }
}

/// 工具说的错误是哪一种
pub fn classify(message: &str) -> &'static str {
    let m = message.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| m.contains(w));
    if any(&[
        "usage limit",
        "rate limit",
        "rate_limit",
        "quota",
        "limit reached",
        "hit your limit",
        "resource_exhausted",
        "429",
        "too many requests",
        "limit for this week",
        "weekly limit",
    ]) {
        "limit"
    } else if any(&[
        "not available",
        "not have access",
        "may not exist",
        "does not exist",
        "not supported",
        "unsupported model",
        "model_not_found",
        "not_found_error",
        "404",
        "permission_error",
        // 订阅用不了（Claude Code 2.1.336：「Claude Code can't use your Claude subscription, usually because a payment is past
        // due」，会话记录的 error 是 oauth_org_not_allowed）、模型要另外付费
        "can't use your claude subscription",
        "payment is past due",
        "oauth_org_not_allowed",
        "usage credits",
    ]) {
        "unavailable"
    } else if any(&[
        "/login",
        "log in",
        "login",
        "sign in",
        "unauthorized",
        "authentication",
        "invalid api key",
        "oauth",
        "401",
        "expired",
    ]) {
        "login"
    } else {
        "error"
    }
}

/// 读出现在能读的（查询当场答）；读到头、出错（客户端没了）是 false
pub(crate) fn pump(fd: RawFd, term: &mut Term) -> bool {
    let mut buf = [0u8; 65536];
    loop {
        match pty::read_some(fd, &mut buf) {
            Some(Ok(0)) | Some(Err(_)) => return false,
            Some(Ok(n)) => term.feed(&buf[..n]),
            None => return true,
        }
    }
}

/// 写出攒着的回答、按键（写不进去的下次再写）
pub(crate) fn flush(fd: RawFd, term: &mut Term) {
    if !term.replies.is_empty() {
        if let Ok(n) = pty::write_some(fd, &term.replies) {
            if let Some(f) = term.trace.as_mut() {
                use std::io::Write;
                let _ = write!(f, "<<cca 答：{:?}>>", String::from_utf8_lossy(&term.replies[..n]));
            }
            term.replies.drain(..n);
        }
    }
}

/// 等主的那头有东西读，最多 ms 毫秒
pub(crate) fn wait(fd: RawFd, ms: i32) {
    let mut p = libc::pollfd { fd, events: libc::POLLIN, revents: 0 };
    // SAFETY: p 是有效的 pollfd，只有一个
    unsafe { libc::poll(&mut p, 1, ms) };
}

/// 读着输出（不读的话客户端写满了会卡住）等 secs 秒
/// 读着主的那头、答着查询，secs 秒；读到头（客户端那头都关了）提前返回 false
fn drain(fd: RawFd, term: &mut Term, secs: f64) -> bool {
    let end = monotonic() + secs;
    while monotonic() < end {
        wait(fd, 50);
        if !pump(fd, term) {
            return false;
        }
        flush(fd, term);
    }
    true
}

fn exited(child: &mut Child) -> bool {
    matches!(child.try_wait(), Ok(Some(_)) | Err(_))
}

/// 退出会话。keys：先按两下 Ctrl+C（三种工具空闲时都这样退出），三秒还没退再结束它的进程组（setsid 起的：组号就是它的进程号）；
/// 不按键（停在要替用户选的框上，按了可能就选了）时直接结束进程组。一直读着主的那头：工具退出时要把写给终端的交完，没人读就停在
/// 退出这一步（实测 Claude Code 2.1.336 收到 SIGKILL 以后这样停了四十分钟），wait 永远等不到。等不到也不一直等：会话的伪终端
/// 关掉以后系统会收走它
fn quit(child: &mut Child, fd: RawFd, term: &mut Term, keys: bool) {
    if keys && !exited(child) {
        for _ in 0..2 {
            let _ = pty::write_some(fd, b"\x03");
            drain(fd, term, 0.4);
        }
        settle(child, fd, term, 3.0);
    }
    let pid = child.id() as libc::pid_t;
    // SAFETY: 发给自己起的、自成一组的进程组；组里已经没有进程时只是返回 ESRCH
    unsafe { libc::kill(-pid, libc::SIGTERM) };
    settle(child, fd, term, 1.0);
    // SAFETY: 同上
    unsafe { libc::kill(-pid, libc::SIGKILL) };
    settle(child, fd, term, 5.0);
}

/// 一边读着主的那头一边等它退出，最多 secs 秒
fn settle(child: &mut Child, fd: RawFd, term: &mut Term, secs: f64) {
    let end = monotonic() + secs;
    while monotonic() < end && !exited(child) {
        if !drain(fd, term, 0.1) {
            sleep(0.02);
        }
    }
}

/// 起一个会话，等它答完一道题（或者出错、超时）
fn session(argv: &[String], env: &[(String, String)], cwd: &str, finder: &mut Finder, product: &str) -> Got {
    let (master, slave) = match pty::open(None, SIZE) {
        Ok(p) => p,
        Err(e) => return Got::fail("start", "", format!("开不了伪终端：{e}")),
    };
    // 起完就丢掉这条命令：它拿着 pty 从的那头
    let spawned = pty::command(argv, slave).and_then(|mut c| {
        c.current_dir(cwd);
        for (k, v) in env {
            c.env(k, v);
        }
        c.spawn()
    });
    let mut child = match spawned {
        Ok(c) => c,
        Err(e) => return Got::fail("start", "", format!("{} 起不来：{e}", argv[0])),
    };
    let fd = master.as_raw_fd();
    let mut term = Term::new(argv);
    let start = monotonic();
    let (mut looked, mut asked) = (0.0, false);
    // keys：退出时先按 Ctrl+C（停在要替用户选的框上时不按）
    let (got, keys) = loop {
        if interrupted() {
            break (Got::fail("interrupted", "", ""), true);
        }
        wait(fd, 100);
        let open = pump(fd, &mut term);
        flush(fd, &mut term);
        let gone = !open || exited(&mut child);
        let now = monotonic();
        if now - looked >= 0.3 || gone {
            looked = now;
            match finder.look() {
                Look::Answered { served, tools: true, .. } => break (Got::fail("tools", &served, "回复前用了工具"), true),
                // 说答完了，可是一个字都没有（真账号上 ChatGPT 的 Free 账号：Codex 记下这一轮完了，没有回复，连模型都没记下）：
                // 不算有效回复。屏幕上最后的字留着备查（工具多半在终端里说了为什么）
                Look::Answered { text, served, .. } if text.trim().is_empty() => {
                    drain(fd, &mut term, 0.5);
                    break (Got::fail("empty", &served, term.tail()), true);
                }
                Look::Answered { text, served, .. } => {
                    break (Got { text: Some(text), served, fail: None, detail: String::new() }, true)
                }
                Look::Failed { served, message } => break (Got::fail(classify(&message), &served, message), true),
                Look::Asked => asked = true,
                Look::Nothing => {}
            }
        }
        if gone {
            break (Got::fail("error", "", format!("{product} 自己退出了：{}", term.tail())), true);
        }
        if term.says(SWITCH_WORDS) {
            // 要另外付费、这周的额度用完了：不替用户选，一个键都不按。等框画完再读那一句
            drain(fd, &mut term, 0.5);
            let why = term.switch_reason().unwrap_or_else(|| term.tail());
            break if why.to_ascii_lowercase().contains("limit for this week") {
                (Got::fail("limit", "", why), false)
            } else {
                (Got::fail("unavailable", "", format!("要另外付费：{why}")), false)
            };
        }
        if !asked {
            if term.says(TRUST_WORDS) {
                break (Got::fail("start", "", format!("{product} 问信不信任工作目录 {cwd}（cca 事先记下的信任没生效）")), true);
            }
            if now - start > START_GRACE && term.says(LOGIN_WORDS) {
                break (Got::fail("login", "", term.tail()), true);
            }
        }
        if now - start > session_max() {
            // 题目还没交出去（停在别的什么框上）：不按键，按了可能替用户选了什么
            break (Got::fail("timeout", "", term.tail()), asked);
        }
    };
    // 那个框还在屏幕上时（比如等它的时候被打断了）也不按
    let keys = keys && !term.says(NO_KEYS);
    quit(&mut child, fd, &mut term, keys);
    got
}

// --- 一个账号 ------------------------------------------------------------------------------------------------------------

/// 起会话的工作目录（cca 自己的空目录，几个账号共用）
pub fn work_dir() -> String {
    path::join_all(&[&crate::core::base::CCA_HOME, "fingerprint", "work"])
}

/// 建好工作目录（返回真实路径）和 Codex 的说明文件。工作目录事先信任过：Claude Code 的记在账号的 .claude.json 里（link 的
/// trusted_dirs，有这个目录才记），Codex、agy 的每次经参数给
pub fn work_dirs() -> std::io::Result<(String, String)> {
    let work = work_dir();
    fs::makedirs(&work)?;
    let system = path::join_all(&[&crate::core::base::CCA_HOME, "fingerprint", "system.md"]);
    if std::fs::read_to_string(&system).ok().as_deref() != Some(SYSTEM) {
        fs::put(&system, SYSTEM.as_bytes(), 0o644)?;
    }
    Ok((path::realpath(&work), system))
}

/// 这一版 codex 认哪些功能（`codex features list` 每一行的第一个词；问不出来是空的：不加 --disable）
pub fn codex_features(bin: &str, cwd: &str) -> Vec<String> {
    use crate::py::proc::{Cmd, In, Out};
    match Cmd::new([bin, "features", "list"]).stdin(In::Null).stdout(Out::Capture).stderr(Out::Null).cwd(cwd).timeout(30.0).run() {
        Ok(d) if d.rc == 0 => d.out().lines().filter_map(|l| l.split_whitespace().next()).map(str::to_string).collect(),
        _ => Vec::new(),
    }
}

/// 一个账号这一次怎么起：每道题要的参数、环境和找会话记录的办法
struct Plan {
    bin: String,
    key: String,
    /// 每次都加在前面的（第三方 API 账号的 --settings、Codex 的 --no-daemon 和凭证防护……）
    base: Vec<String>,
    env: Vec<(String, String)>,
    work: String,
    system: String,
    codex_off: Vec<String>,
}

impl Plan {
    fn new(bin: &str, key: &str, value: &V) -> std::io::Result<Plan> {
        let (work, system) = work_dirs()?;
        // codex_guard_args 照当前目录算工作目录
        std::env::set_current_dir(&work)?;
        let mut plan = Plan {
            bin: bin.to_string(),
            key: key.to_string(),
            base: Vec::new(),
            env: Vec::new(),
            work,
            system,
            codex_off: Vec::new(),
        };
        match t().kind {
            Kind::Claude => {
                if let Some(d) = value.as_dict() {
                    plan.base = vec!["--settings".into(), crate::cmd::accounts::api_settings(key, &d)];
                }
            }
            Kind::Codex => {
                plan.base = t().run_args(key, value);
                let known = codex_features(bin, &plan.work);
                plan.codex_off = CODEX_OFF.iter().filter(|f| known.iter().any(|k| k == *f)).map(|f| f.to_string()).collect();
                // 凭证防护照没信任过算（只读，和 Codex 0.175 以前一样）：信任只为了不问「Trust this folder?」，Codex 自己见了它会让工作目录
                // 可写，检测的会话用不着写文件（Claude Code 的检测会话一个工具都没有）
                let (guard, _) = crate::cmd::guard::codex_guard_args(key, &plan.codex_args("x", "x", false));
                plan.base.extend(guard);
            }
            Kind::Agy => {
                for (k, v) in AGY_FILE_ENV {
                    plan.env.push((k.to_string(), v.to_string())); // 绝不能读钥匙串里那一份（别的账号的登录）
                }
                plan.env.push(("AGY_CLI_DISABLE_AUTO_UPDATE".into(), "true".into()));
            }
        }
        Ok(plan)
    }

    /// Codex 每道题的参数（凭证防护以外的）。`trust`：带上事先信任工作目录的那一项；算凭证防护时不带（`Plan::new`）
    fn codex_args(&self, model: &str, prompt: &str, trust: bool) -> Vec<String> {
        use crate::cmd::accounts::toml_str;
        let mut a: Vec<String> = vec!["-m".into(), model.into()];
        let mut config = vec![
            format!("model_reasoning_effort={}", toml_str("low")),
            format!("model_instructions_file={}", toml_str(&self.system)),
        ];
        if trust {
            // 整张 [projects] 写在值里：写成 projects."路径".trust_level 的话，0.175.0 遇到路径里的点（~/.cca）报错退出（guard.rs 的 trust_arg）
            config.push(crate::cmd::guard::trust_arg(&self.work));
        }
        config.extend(CODEX_CONFIG.iter().map(|c| c.to_string()));
        for c in config {
            a.extend(["-c".into(), c]);
        }
        for f in &self.codex_off {
            a.extend(["--disable".into(), f.clone()]);
        }
        a.extend(["--".into(), prompt.into()]);
        a
    }

    /// agy 这一次的 --settings：挡住 ~/.cca 里的登录凭证（和 cca 起的 agy 一样，guard.rs）、信任工作目录
    fn agy_settings(&self) -> String {
        let s = Dict::new();
        let user = fs::load_quiet(&path::join_all(&[&agy().master, "antigravity-cli", "settings.json"]));
        let perms = user.and_then(|u| u.as_dict()).and_then(|u| u.get("permissions"));
        if let Ok(p) = crate::cmd::guard::agy_permissions(perms) {
            s.set("permissions", p);
        }
        s.set("trustedWorkspaces", V::List(List::from_vec(vec![V::from(self.work.as_str())])));
        json::dumps(&V::Dict(s), json::LINE)
    }

    /// 出一道题
    fn ask(&self, target: &Target, model: &str, c: &Challenge) -> Sample {
        let started = monotonic();
        let mut argv = vec![self.bin.clone()];
        let tool = t();
        let mut finder = match tool.kind {
            Kind::Claude => {
                let sid = uuid4();
                argv.extend(self.base.iter().cloned());
                argv.extend(
                    ["--safe-mode", "--strict-mcp-config", "--tools", "", "--model", model, "--effort", "low"].map(String::from),
                );
                argv.extend(["--system-prompt".into(), SYSTEM.into(), "--session-id".into(), sid.clone()]);
                argv.extend(["--".into(), c.prompt.clone()]);
                let home = std::env::var("CLAUDE_CONFIG_DIR").unwrap_or_else(|_| cdir(&self.key));
                Finder::Claude {
                    projects: path::join(&home, "projects"),
                    guess: claude_slug(&self.work),
                    name: format!("{sid}.jsonl"),
                    file: None,
                    scanned: 0.0,
                }
            }
            Kind::Codex => {
                argv.extend(self.base.iter().cloned());
                argv.extend(self.codex_args(model, &c.prompt, true));
                let home = std::env::var("CODEX_HOME").unwrap_or_else(|_| cdir(&self.key));
                let dirs = codex_dirs(&path::join(&home, "sessions"), time());
                let skip = dirs.iter().flat_map(|d| listdir(d).into_iter().map(move |n| path::join(d, &n))).collect();
                Finder::Codex { home, dirs, skip, file: None, cwd: self.work.clone(), prompt: c.prompt.clone() }
            }
            Kind::Agy => {
                let dir = cdir(&self.key);
                argv.push(format!("--gemini_dir={dir}"));
                argv.extend(["--settings".into(), self.agy_settings()]);
                argv.extend(["--model", model, "--effort", "low"].map(String::from));
                argv.push(format!("--prompt-interactive={}", c.prompt));
                let brain = path::join_all(&[&dir, "antigravity-cli", "brain"]);
                Finder::Agy { skip: listdir(&brain).into_iter().collect(), dir, brain, conv: None, prompt: c.prompt.clone() }
            }
        };
        let got = session(&argv, &self.env, &self.work, &mut finder, tool.product);
        finder.forget(); // 回复已经读到了：会话不留在本地（工具的续接列表、cca 的「会话用量」里都不出现）
        let mut s = Sample {
            expected: c.expected_count,
            prompt: c.prompt.clone(),
            text: got.text,
            served: got.served,
            fail: got.fail,
            detail: got.detail,
            secs: monotonic() - started,
        };
        // 工具记下的模型不是要的那个系列：账号用不了它，工具换了一个（这份回复不算）
        if s.fail.is_none() && !served_matches(&s.served, target.series) {
            (s.fail, s.text) = (Some("switched"), None);
        }
        s
    }
}

/// 每个模型要几份检测器用得上的回复，也就是原定出几道题：3（参考库是三份回复一组比的；CCA_FP_ASKS 只给测试用，1～3）
fn asks() -> usize {
    std::env::var("CCA_FP_ASKS").ok().and_then(|s| s.parse().ok()).unwrap_or(ROUND).clamp(1, ROUND)
}

/// 照这几种原因不再出这个模型的下一道题（再问也一样，白占时间、额度）
fn stops(fail: Option<&str>) -> bool {
    matches!(fail, Some("login" | "unavailable" | "limit" | "switched" | "timeout" | "start" | "interrupted"))
}

/// 一个系列最多补问几道。原定的题里有没问出检测器用得上的回复的（回复检测器不要：reply.rs；回复是空的、回答前用了工具、
/// 工具记下一个错误），一道补一道（凑得齐才补：more）：lm-detector 收录参考库时遇到不要的回复也是再问（最多 3 次），补问来的和
/// 参考库是一个口径
const EXTRA: usize = 2;

/// 还出不出这个系列的下一道题。asked 道里 good 道问出了检测器用得上的回复：够 want 份就不出了；原定的 want 道照常出完
/// （哪一道没问出来都接着出下一道，要停的原因由 stops 管）。还不够的补问，最多 EXTRA 道：
/// - 还凑得齐 want 份才补：剩下能补的都问出来也不够的不补（原定的几道全没问出来的就是这样：这个账号眼下多半都这样回，
///   再问只是白占时间、额度，也到不了三份照原样读的）
/// - 这一道就算等满 each 秒，这个系列也不超过 ROUND 道题的时间（spent 是这个系列已经用掉的秒数）：一个账号最长要多久
///   不变（两个系列 × ROUND 道 × SESSION_MAX；别的设备占着这个账号多久、手机等结论多久都照它定）
fn more(asked: usize, good: usize, want: usize, spent: f64, each: f64) -> bool {
    if good >= want {
        return false;
    }
    if asked < want {
        return true;
    }
    let left = (want + EXTRA).saturating_sub(asked);
    good + left >= want && spent + each <= ROUND as f64 * each
}

/// 补问的那一道：要的个数和这个系列出过的都不一样（lm-detector 一轮里几道题要的个数互不相同；counts 是出过的）
fn another(counts: &[u64]) -> Challenge {
    let fresh = || generate(1).pop().expect("generate 至少给一道");
    (0..64).map(|_| fresh()).find(|c| !counts.contains(&c.expected_count)).unwrap_or_else(fresh)
}

/// 套餐不含、不检测的一个系列（plans.rs）：not_in_plan 是套餐的叫法，credits 是要另外付费才能用（report.rs 照它们写说明）
fn not_in_plan(tool: &Tool, target: &Target, plan: &AccountPlan, a: Access) -> Dict {
    dict! {
        "series" => target.series, "label" => target.label,
        "request" => super::verdict::request_model(tool, target.series).map_or(V::None, V::from),
        "samples" => V::List(List::new()), "not_in_plan" => plan.label.as_str(), "credits" => a == Access::Credits,
    }
}

/// `py fp-sample 工具的命令 账号 输出文件 [auto|manual]`：在账号的环境里（bash 的 fp_one 设好的出口和环境）给旗舰、次旗舰各出
/// 三道题（没问出检测器用得上的回复的补问，凑得齐三份才补，一个系列最多补 EXTRA 道：more），每道题一个交互会话，问完就删掉（clean.rs）；每答完
/// 一道就把到这里为止的写进输出文件（JSON，fp-render 读）。登录失效的
/// 不再问下一个模型。Team 给的账号、这台设备是那个 Team 的成员时不查（limit.rs 的 member_of：只在管理员设备上查）。开始前先拿住这个账号、
/// 排队（queue.rs：这台设备上一次只检测一个账号，上一个查完随机隔一会儿），排到了再等同一个 Team 里别的设备检测完（lease.rs），然后占住
/// （limit.rs）：不该查（2 小时内查过、这半天自动查过、正在别处查、联不上 Team 的服务器）时输出文件里只有 skipped。套餐不含的系列不问
/// （plans.rs），两个都不含时不排队、不起会话，直接记下结论
pub fn cmd_fp_sample(args: &[String]) -> crate::py::R<()> {
    crate::cmd::arity("cmd_fp_sample", args, 3, 4)?;
    let (bin, key, out) = (&args[0], &args[1], &args[2]);
    let kind = if args.get(3).is_some_and(|k| k == "auto") { "auto" } else { "manual" };
    trap(libc::SIGTERM, false);
    trap(libc::SIGINT, true);
    trap(libc::SIGHUP, false);
    let (_, table, _) = crate::core::ctx::ctx()?;
    let value = table.get(key).unwrap_or(V::None);
    let tool = t();
    let doc = Dict::new();
    doc.set("version", 1);
    doc.set("tool", tool.name);
    doc.set("started_epoch", time());
    let models = List::new();
    doc.set("models", V::List(models.clone()));
    // cca 被打断（Ctrl-C、关掉终端）时已经删掉了这次的临时目录：不再写（save_json 会把目录又建出来，留在 ~/.cca/fingerprint 里）
    let save = |doc: &Dict| {
        if path::isdir(&path::dirname(out)) {
            fs::save_json(out, &V::Dict(doc.clone()), Some(0o600), false)
        } else {
            Ok(())
        }
    };
    // 谁来查（limit.rs）：Team 给的账号只在那个 Team 的管理员设备上查，这台设备是成员时不查（套餐不含的结论也不记：等管理员设备的）
    if let Some(team) = super::limit::member_here(tool, key, &value) {
        let g = super::limit::Gate::Admin { team, fresh: false };
        doc.set("skipped", dict! { "why" => g.why(), "text" => g.text(time()) });
        return save(&doc);
    }
    // 套餐不含的模型不检测（plans.rs：照官方文档；最高一档的、认不出的、第三方 API 账号照常检测）。两个都不含时不排队、不起会话，
    // 照样记下结论（账号页上说是哪个套餐不含），算一次检测
    let targets = super::verdict::targets(tool.kind);
    let account_plan = if is_api(&value) { None } else { super::plans::of(tool, key) };
    let lacks: Vec<Option<Access>> = (0..targets.len())
        .map(|i| account_plan.as_ref().map(|p| super::plans::access(tool.kind, p, i)).filter(|a| *a != Access::Included))
        .collect();
    if let Some(p) = account_plan.as_ref().filter(|_| lacks.iter().all(Option::is_some)) {
        doc.set("by", super::limit::device_name(tool, key, &value));
        doc.set("kind", kind);
        for (target, a) in targets.iter().zip(&lacks) {
            models.push(V::Dict(not_in_plan(tool, target, p, a.unwrap_or(Access::No))));
        }
        doc.set("finished_epoch", time());
        return save(&doc);
    }
    // 先拿住这个账号（排着队的也算：这台设备上同一个账号不排两次），再排队（queue.rs：这台设备上一次只检测一个账号，先来的先查）
    let mut held = match super::limit::hold(tool, key, kind) {
        Ok(h) => h,
        Err(g) => {
            doc.set("skipped", dict! { "why" => g.why(), "text" => g.text(time()) });
            return save(&doc);
        }
    };
    crate::cmd::remote::status_kick(); // 手机上照它说排着队（App 看着账号目录里的 LOCK）
    let Some(mut turn) = super::queue::wait_turn(&interrupted) else {
        doc.set("error", if interrupted() { "检测被打断了" } else { "排不了队：~/.cca/fingerprint 写不了" });
        return save(&doc);
    };
    // 上一个检测完以后随机隔一会儿再开始
    if !super::queue::pause_after_last(&interrupted) {
        doc.set("error", "检测被打断了");
        return save(&doc);
    }
    // 同一个 Team 里一次只有一台设备检测（lease.rs）：别的设备在检测时排着队等它（LOCK 里记上等的是哪台，手机上照它说）
    let hs = crate::cmd::hub::hubs().unwrap_or_default();
    let lease = super::lease::take(&hs, kind, &interrupted, &mut |by: &str| {
        held.waiting(by);
        crate::cmd::remote::status_kick();
    });
    let lease = match lease {
        Ok(l) => l,
        Err(Some(g)) => {
            doc.set("skipped", dict! { "why" => g.why(), "text" => g.text(time()) });
            return save(&doc);
        }
        Err(None) => {
            doc.set("error", "检测被打断了");
            return save(&doc);
        }
    };
    // 拿到了才占住这个账号（排着队的时候别的设备可能查过了、正在查）
    if let Err(g) = super::limit::claim(tool, key, &value, &mut held) {
        doc.set("skipped", dict! { "why" => g.why(), "text" => g.text(time()) });
        return save(&doc);
    }
    doc.set("by", held.by.as_str());
    doc.set("kind", kind);
    held.start();
    crate::cmd::remote::status_kick(); // 手机上照它说正在检测
    let plan = match Plan::new(bin, key, &value) {
        Ok(p) => p,
        Err(e) => {
            doc.set("error", format!("建不了工作目录：{e}"));
            return save(&doc);
        }
    };
    // 和平时起会话前一样同步账号的 .claude.json（Claude Code 的；顺带记上信任工作目录）
    if let Err(e) = tool.sync(key) {
        doc.set("error", format!("同步账号的配置没成：{e:?}"));
        return save(&doc);
    }
    let mut logged_out = false;
    for (target, lack) in targets.iter().zip(&lacks) {
        if let (Some(a), Some(p)) = (lack, account_plan.as_ref()) {
            models.push(V::Dict(not_in_plan(tool, target, p, *a)));
            save(&doc)?;
            continue;
        }
        let entry = dict! { "series" => target.series, "label" => target.label };
        let samples = List::new();
        entry.set("samples", V::List(samples.clone()));
        models.push(V::Dict(entry.clone()));
        let Some(model) = super::verdict::request_model(tool, target.series) else {
            entry.set("request", V::None);
            save(&doc)?;
            continue;
        };
        entry.set("request", model.as_str());
        if logged_out || interrupted() {
            continue;
        }
        // 原定的几道题；没问出检测器用得上的回复的补问（more）
        let want = asks();
        let mut planned = generate(want).into_iter();
        let begun = monotonic();
        let mut counts: Vec<u64> = Vec::new();
        let mut good = 0;
        while more(counts.len(), good, want, monotonic() - begun, session_max()) {
            let c = planned.next().unwrap_or_else(|| another(&counts));
            counts.push(c.expected_count);
            turn.asked = true; // 起了会话：查完以后下一个隔一会儿再开始（一道都没问的不让后面的等）
            let s = plan.ask(target, &model, &c);
            good += usize::from(s.usable() && accepted(s.text.as_deref().unwrap_or_default(), s.expected));
            samples.push(s.to_v());
            save(&doc)?;
            logged_out |= s.fail == Some("login");
            if stops(s.fail) {
                break;
            }
        }
    }
    doc.set("finished_epoch", time());
    save(&doc)?;
    // 问完了：同一个 Team 里别的设备可以开始了；轮到这台设备上的下一个（它先隔一会儿），再补删没找到会话记录的那几道题（照工作目录；
    // 这台设备上还有别的检测在跑时不扫，它们最后自己扫）
    drop(lease);
    drop(turn);
    if interrupted() {
        // 被打断了（Ctrl-C、App 关掉）：cca 跟着就退出，不会再打分、存结论。马上放开这个账号，别的设备不用以为它还在检测（最长 30 分钟）
        super::limit::finish(tool, key, &value, &held.by, kind, None);
    }
    drop(held.run.take());
    super::clean::sweep();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(lines: &[&str]) -> Vec<Dict> {
        lines.iter().map(|l| json::loads(l).unwrap().as_dict().unwrap()).collect()
    }

    #[test]
    fn credits_box_and_subscription_errors() {
        // 2026-12-05 真账号上的那个框（Claude Code 2.1.336）：词和词之间是光标定位、换颜色，不是空格；先「Checking usage credits…」
        let line = |words: &str| {
            let mut s = String::from("\x1b[3G\x1b[38;5;246m");
            let mut col = 3;
            for (i, w) in words.split(' ').enumerate() {
                if i > 0 {
                    col += 1;
                    s += &format!("\x1b[{col}G");
                }
                s += w;
                col += w.chars().count();
            }
            s + "\x1b[39m\r\n"
        };
        let mut t = Term::default();
        t.feed(
            format!("{}{}{}", "─".repeat(40), line("Fable 5.2 now uses usage credits"), line("· Checking usage credits…"))
                .as_bytes(),
        );
        assert!(!t.says(SWITCH_WORDS), "还在查：等它画完");
        assert!(t.says(NO_KEYS), "也不按键");
        let dialog = format!(
            "\x1b[2J\x1b[H{}\r\n{}{}{}\r\n\x1b[3G\u{276f} {}{}{}",
            "─".repeat(40),
            line("Fable 5.2 now uses usage credits"),
            line("Fable 5.2 runs on usage credits, purchased separately from your plan."),
            line("You don't have usage credits yet."),
            line("Switch to Sonnet 4.6 and continue"),
            line("Set up usage credits on claude.ai"),
            line("Enter to confirm · Esc to cancel")
        );
        t.feed(dialog.as_bytes());
        t.feed(dialog.as_bytes()); // 又画了一遍
        assert!(t.says(SWITCH_WORDS));
        let want = "Fable 5.2 runs on usage credits, purchased separately from your plan. You don't have usage credits yet.";
        assert_eq!(t.switch_reason().as_deref(), Some(want));
        // 程序里的「Credits」框：句末的「Switch models?」不要
        let mut c = Term::default();
        c.feed("Credits\r\n Fable now runs on usage credits. Switch models?\r\n \u{276f} 1. Switch to Opus 5.5  For this session\r\n   2. Not now\r\n".as_bytes());
        assert!(c.says(SWITCH_WORDS));
        assert_eq!(c.switch_reason().as_deref(), Some("Fable now runs on usage credits."));
        let mut w = Term::default();
        w.feed(b"Credits\r\nYou've reached your Fable limit for this week. Switch models?\r\n  2. Continue with usage credits");
        assert!(w.says(SWITCH_WORDS));
        assert_eq!(w.switch_reason().as_deref(), Some("You've reached your Fable limit for this week."));
        assert_eq!(Term::default().switch_reason(), None);
        let mut plain = Term::default();
        plain.feed(b"318, 27, 144, 290");
        assert!(!plain.says(SWITCH_WORDS) && !plain.says(NO_KEYS));
        // 会话记录里的错误：订阅用不了（欠费）、模型要另外付费算用不了这个模型；这周的额度用完了算额度
        assert_eq!(
            classify("Claude Code can't use your Claude subscription, usually because a payment is past due · Pay or renew at https://claude.ai/settings/billing"),
            "unavailable"
        );
        assert_eq!(
            classify("Switched to Sonnet 4.6 for this session · Fable 5.2 requires usage credits · /model to change"),
            "unavailable"
        );
        assert_eq!(classify("You've reached your Fable limit for this week."), "limit");
    }

    #[test]
    fn empty_replies_are_not_usable() {
        let s = |text: Option<&str>, fail: Option<&'static str>| Sample {
            expected: 300,
            prompt: String::new(),
            text: text.map(String::from),
            served: String::new(),
            fail,
            detail: String::new(),
            secs: 1.0,
        };
        assert!(s(Some("318, 27, 144"), None).usable());
        assert!(!s(Some(""), None).usable() && !s(Some(" \n\t"), None).usable(), "空白的回复不算有效回复");
        assert!(!s(None, Some("empty")).usable());
        // fp-render 读回 fp-sample 写的：empty 是认得的原因（不认得的整道题会丢掉）
        assert_eq!(Sample::from_v(&s(None, Some("empty")).to_v()).map(|b| b.fail), Some(Some("empty")));
        // 真账号上 ChatGPT 的 Free 账号：Codex 记下这一轮完了，没有回复，也没记下模型。codex_look 说答完了，session 照空回复记
        let rollout = entries(&[
            r#"{"type":"session_meta","payload":{"id":"x","cwd":"/w"}}"#,
            r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"写 300 个数"}]}}"#,
            r#"{"type":"event_msg","payload":{"type":"task_complete","last_agent_message":null}}"#,
        ]);
        let got = codex_look(&rollout, "写 300 个数");
        assert!(matches!(&got, Look::Answered { text, served, tools: false } if text.is_empty() && served.is_empty()));
        // Claude Code 记下一条空的正文、这一轮完了：一样是空回复
        let transcript = entries(&[
            r#"{"type":"user","message":{"role":"user","content":"写 300 个数"}}"#,
            r#"{"type":"assistant","message":{"model":"claude-opus-5-5","role":"assistant","content":[{"type":"text","text":""}],"stop_reason":"end_turn"}}"#,
        ]);
        assert!(matches!(&claude_look(&transcript), Look::Answered { text, tools: false, .. } if text.is_empty()));
    }

    /// 补问：原定的题里没问出检测器用得上的回复的，一道补一道，最多 EXTRA 道；凑不齐三份的不补；一个系列用的时间不超过三道题的
    #[test]
    fn questions_without_a_usable_reply_are_asked_again() {
        let each = SESSION_MAX;
        // 原定的三道照常问完（哪一道没问出来都接着问下一道；要停的原因由 stops 管）
        assert!(more(0, 0, 3, 0.0, each) && more(1, 0, 3, 30.0, each) && more(2, 2, 3, 100.0, each) && more(2, 0, 3, 700.0, each));
        // 三份都用得上：不再问
        assert!(!more(3, 3, 3, 150.0, each));
        // 2026-12-07 反馈里的那一次（三道里一道的回复检测器不要）：补一道；补来了就停
        assert!(more(3, 2, 3, 180.0, each));
        assert!(!more(4, 3, 3, 240.0, each));
        // 补来的还是不行：再补一道，最多 EXTRA 道
        assert!(more(4, 2, 3, 240.0, each) && !more(5, 2, 3, 300.0, each));
        // 三道里只问出一份：补两道才凑得齐，补的第一道又没问出来就不补了
        assert!(more(3, 1, 3, 20.0, each) && more(4, 2, 3, 30.0, each) && !more(4, 1, 3, 30.0, each));
        // 三道全没问出来（回的都是空的、都先用了工具、都出错、每一道都带标号）：再补两道也凑不齐三份，不补
        assert!(!more(3, 0, 3, 20.0, each));
        // 每一道问没问出来的所有情形：最多问 3 + EXTRA 道；这几道里够三份的，问到第三份就停；凑不齐的，原定的三道问完以后
        // 一发现凑不齐就停（一道都不白问）
        let most = 3 + EXTRA;
        for answers in 0u32..1 << most {
            let got = |i: usize| answers >> i & 1 == 1;
            let count = |n: usize| (0..n).filter(|i| got(*i)).count();
            let (mut asked, mut good) = (0, 0);
            while more(asked, good, 3, 0.0, each) {
                good += usize::from(got(asked));
                asked += 1;
            }
            let stop = if count(most) >= 3 {
                (0..most).filter(|i| got(*i)).nth(2).unwrap() + 1
            } else {
                (3..=most).find(|n| count(*n) + (most - n) < 3).unwrap()
            };
            assert_eq!((asked, good), (stop, count(stop)), "{answers:05b}");
            assert!(asked <= most && (good == 3) == (count(most) >= 3), "{answers:05b}");
        }
        // 这个系列已经用了很久（有的题等了很久才答）：补的这一道就算等满，整个系列也不超过三道题的时间
        assert!(more(3, 2, 3, 2.0 * each, each) && !more(3, 2, 3, 2.0 * each + 1.0, each));
        assert!(!more(4, 2, 3, 2.5 * each, each));
        // 所以一个账号最长要的时间没变（两个系列 × 三道 × SESSION_MAX），比别的设备占着这个账号的时间短
        let series = super::super::verdict::targets(Kind::Claude).len() as f64;
        assert!(series * ROUND as f64 * SESSION_MAX < super::super::limit::CLAIM_FOR);
        // CCA_FP_ASKS=1（测试用）：一份就够，没问出来的照样补
        assert!(more(0, 0, 1, 0.0, each) && !more(1, 1, 1, 5.0, each));
        assert!(more(1, 0, 1, 5.0, each) && more(2, 0, 1, 9.0, each) && !more(3, 0, 1, 12.0, each));
        // 补问的题要的个数和出过的都不一样
        for _ in 0..50 {
            let mut counts: Vec<u64> = generate(3).iter().map(|c| c.expected_count).collect();
            for _ in 0..EXTRA {
                let c = another(&counts);
                assert!(!counts.contains(&c.expected_count) && (292..=332).contains(&c.expected_count));
                assert!(c.prompt.contains(&c.expected_count.to_string()));
                counts.push(c.expected_count);
            }
        }
    }

    #[test]
    fn quit_never_waits_forever() {
        // 不理 Ctrl+C、SIGTERM，一直往终端里写：quit 要一直读着主的那头，SIGKILL 以后它才退得掉（不读就停在退出这一步）
        let (master, slave) = pty::open(None, SIZE).unwrap();
        let argv: Vec<String> =
            ["/bin/sh", "-c", "trap '' INT TERM; while :; do echo 0123456789abcdefghijklmnopqrstuvwxyz0123456789; done"]
                .iter()
                .map(|s| s.to_string())
                .collect();
        let mut child = pty::command(&argv, slave).unwrap().spawn().unwrap();
        let fd = master.as_raw_fd();
        let mut term = Term::default();
        sleep(0.5); // 没人读：终端的缓冲塞满
        let t0 = monotonic();
        quit(&mut child, fd, &mut term, true);
        assert!(monotonic() - t0 < 15.0);
        assert!(exited(&mut child), "SIGKILL 以后读着主的那头，它退得掉");
        // 不按键：直接结束（也读着）
        let (master, slave) = pty::open(None, SIZE).unwrap();
        let mut child = pty::command(&argv, slave).unwrap().spawn().unwrap();
        sleep(0.5);
        let t0 = monotonic();
        quit(&mut child, master.as_raw_fd(), &mut term, false);
        assert!(monotonic() - t0 < 10.0);
        assert!(exited(&mut child));
    }

    #[test]
    fn terminal_queries_are_answered() {
        assert_eq!(answer(b"\x1b[c").unwrap(), b"\x1b[?62;22c");
        assert_eq!(answer(b"\x1b[0c").unwrap(), b"\x1b[?62;22c");
        assert_eq!(answer(b"\x1b[>c").unwrap(), b"\x1b[>0;276;0c");
        assert_eq!(answer_for_term(b"\x1b[>0q", None, None).unwrap(), b"\x1bP>|XTerm(388)\x1b\\");
        assert_eq!(answer_for_term(b"\x1b[>q", Some("iTerm.app"), Some("3.5.11")).unwrap(), b"\x1bP>|iTerm2 3.5.11\x1b\\");
        assert_eq!(answer_for_term(b"\x1b[>0q", Some("ghostty"), Some("1.1.3")).unwrap(), b"\x1bP>|ghostty 1.1.3\x1b\\");
        assert_eq!(answer_for_term(b"\x1b[>0q", Some("Apple_Terminal"), Some("455")), None);
        assert_eq!(answer_for_term(b"\x1b[>0q", Some("vscode"), Some("1.99.0")), None);
        assert_eq!(answer(b"\x1b[6n").unwrap(), b"\x1b[1;1R");
        assert_eq!(answer(b"\x1b[?2026$p").unwrap(), b"\x1b[?2026;0$y");
        assert_eq!(answer(b"\x1b]11;?\x07").unwrap(), b"\x1b]11;rgb:0000/0000/0000\x1b\\");
        assert_eq!(answer(b"\x1b]10;?\x1b\\").unwrap(), b"\x1b]10;rgb:ffff/ffff/ffff\x1b\\");
        assert_eq!(answer(b"\x1b[?u"), None, "kitty 键盘协议不答：当作不支持");
        let mut t = Term::default();
        // 一条查询分两次到也答得上；屏幕上的字留着
        t.feed(b"Do you trust this folder?\x1b[");
        t.feed(b"6n");
        assert_eq!(t.replies, b"\x1b[1;1R");
        assert!(t.says(TRUST_WORDS));
    }

    #[test]
    fn claude_records_split_per_block() {
        // Claude Code 2.1.336：思考、正文各记一条，同一个 message.id，两条都带着 stop_reason
        let user = r#"{"type":"user","message":{"role":"user","content":"Q"}}"#;
        let think = r#"{"type":"assistant","message":{"id":"msg_1","model":"claude-opus-5-5","content":[{"type":"thinking","thinking":"","signature":"s"}],"stop_reason":"end_turn"}}"#;
        let text = r#"{"type":"assistant","message":{"id":"msg_1","model":"claude-opus-5-5","content":[{"type":"text","text":"5, 6"}],"stop_reason":"end_turn"}}"#;
        let over = r#"{"type":"system","subtype":"turn_duration","durationMs":16000}"#;
        assert_eq!(claude_look(&entries(&[user, think])), Look::Asked, "只读到思考那一条：正文还在后面");
        let want = Look::Answered { text: "5, 6".into(), served: "claude-opus-5-5".into(), tools: false };
        assert_eq!(claude_look(&entries(&[user, think, text])), want);
        assert_eq!(claude_look(&entries(&[user, think, text, over])), want);
        // 只有思考、这一轮就完了：照答完（空的回复，打分时算无效）
        assert_eq!(
            claude_look(&entries(&[user, think, over])),
            Look::Answered { text: String::new(), served: "claude-opus-5-5".into(), tools: false }
        );
        // 还没开始答时的 turn_duration 不算
        assert_eq!(claude_look(&entries(&[user, over])), Look::Asked);
    }

    #[test]
    fn claude_records() {
        let user = r#"{"type":"user","message":{"role":"user","content":"Q"}}"#;
        assert_eq!(claude_look(&entries(&[r#"{"type":"mode"}"#])), Look::Nothing);
        assert_eq!(claude_look(&entries(&[user])), Look::Asked);
        let streaming = r#"{"type":"assistant","message":{"model":"claude-fable-5-2","content":[{"type":"text","text":"1, 2"}],"stop_reason":null}}"#;
        assert_eq!(claude_look(&entries(&[user, streaming])), Look::Asked);
        let done = r#"{"type":"assistant","message":{"model":"claude-fable-5-2","content":[{"type":"thinking","thinking":"x"},{"type":"text","text":"3, 4"}],"stop_reason":"end_turn"}}"#;
        assert_eq!(
            claude_look(&entries(&[user, streaming, done])),
            Look::Answered { text: "1, 23, 4".into(), served: "claude-fable-5-2".into(), tools: false }
        );
        let err = r#"{"type":"assistant","isApiErrorMessage":true,"message":{"model":"<synthetic>","content":[{"type":"text","text":"There's an issue with the selected model (claude-fable-5-2). It may not exist or you may not have access to it."}]}}"#;
        match claude_look(&entries(&[user, err])) {
            Look::Failed { served, message } => {
                assert_eq!(served, "");
                assert_eq!(classify(&message), "unavailable");
            }
            other => panic!("{other:?}"),
        }
        let tool = r#"{"type":"assistant","message":{"model":"m","content":[{"type":"tool_use","name":"Bash"}],"stop_reason":"tool_use"}}"#;
        assert!(matches!(claude_look(&entries(&[user, tool])), Look::Answered { tools: true, .. }));
    }

    #[test]
    fn codex_records() {
        let meta = r#"{"type":"session_meta","payload":{"cwd":"/w"}}"#;
        let dev = r#"{"type":"response_item","payload":{"type":"message","role":"developer","content":[{"type":"input_text","text":"说明"}]}}"#;
        let user = r#"{"type":"response_item","payload":{"type":"message","role":"user","content":[{"type":"input_text","text":"给我 300 个数"}]}}"#;
        let ctx = r#"{"type":"turn_context","payload":{"model":"gpt-6.2-astra"}}"#;
        let reply = r#"{"type":"response_item","payload":{"type":"message","role":"assistant","content":[{"type":"output_text","text":"5, 6"}]}}"#;
        let done = r#"{"type":"event_msg","payload":{"type":"task_complete","last_agent_message":"5, 6, 7"}}"#;
        assert_eq!(codex_look(&entries(&[meta, dev]), "给我 300 个数"), Look::Nothing);
        assert_eq!(codex_look(&entries(&[meta, dev, user, ctx]), "给我  300 个数"), Look::Asked);
        assert_eq!(
            codex_look(&entries(&[meta, dev, user, ctx, reply, done]), "给我 300 个数"),
            Look::Answered { text: "5, 6, 7".into(), served: "gpt-6.2-astra".into(), tools: false }
        );
        let call = r#"{"type":"response_item","payload":{"type":"function_call","name":"exec"}}"#;
        assert!(matches!(codex_look(&entries(&[user, call, done]), "给我 300 个数"), Look::Answered { tools: true, .. }));
        let err = r#"{"type":"event_msg","payload":{"type":"error","message":"You've hit your usage limit. Upgrade to Plus to continue using Codex"}}"#;
        match codex_look(&entries(&[user, err]), "给我 300 个数") {
            Look::Failed { message, .. } => assert_eq!(classify(&message), "limit"),
            other => panic!("{other:?}"),
        }
        assert_eq!(classify("The 'gpt-6.2-astra' model is not supported when using Codex with a ChatGPT account."), "unavailable");
    }

    #[test]
    fn agy_records() {
        let user = r#"{"step_index":0,"type":"USER_INPUT","status":"DONE","content":"<USER_REQUEST>\n给我 300 个数\n</USER_REQUEST>\n<ADDITIONAL_METADATA>x</ADDITIONAL_METADATA>"}"#;
        let running = r#"{"step_index":1,"type":"PLANNER_RESPONSE","status":"RUNNING","model":"gemini-4-carbon-low"}"#;
        let done = r#"{"step_index":1,"type":"PLANNER_RESPONSE","status":"DONE","model":"gemini-4-carbon-low","content":"8, 9"}"#;
        assert_eq!(agy_look(&entries(&[user]), "给我 300 个数"), Look::Asked);
        assert_eq!(agy_look(&entries(&[user, running]), "给我 300 个数"), Look::Asked);
        assert_eq!(
            agy_look(&entries(&[user, done]), "给我 300 个数"),
            Look::Answered { text: "8, 9".into(), served: "gemini-4-carbon-low".into(), tools: false }
        );
        assert_eq!(agy_look(&entries(&[user, done]), "别的题"), Look::Nothing);
        let tools = r#"{"type":"PLANNER_RESPONSE","status":"DONE","model":"m","tool_calls":[{"name":"run_command","args":{}}]}"#;
        assert!(matches!(agy_look(&entries(&[user, tools]), "给我 300 个数"), Look::Answered { tools: true, .. }));
        let canceled = r#"{"type":"PLANNER_RESPONSE","status":"CANCELED","model":"m"}"#;
        assert!(matches!(agy_look(&entries(&[user, canceled]), "给我 300 个数"), Look::Failed { .. }));
    }

    #[test]
    fn samples_round_trip() {
        let s = Sample {
            expected: 300,
            prompt: "题".into(),
            text: Some("1, 2".into()),
            served: "claude-opus-5-5".into(),
            fail: None,
            detail: String::new(),
            secs: 12.34,
        };
        let back = Sample::from_v(&s.to_v()).unwrap();
        assert_eq!(back, Sample { secs: 12.3, ..s });
        let f = Sample { fail: Some("switched"), text: None, ..back };
        assert_eq!(Sample::from_v(&f.to_v()).unwrap().fail, Some("switched"));
        assert!(Sample::from_v(&V::Dict(dict! { "expected" => 3, "fail" => "什么" })).is_none());
    }

    #[test]
    fn slugs_and_days() {
        assert_eq!(claude_slug("/Users/me/.cca/fingerprint/work"), "-Users-me--cca-fingerprint-work");
        let d = codex_dirs("/s", 1_794_000_000.0);
        assert!(d.iter().all(|x| x.starts_with("/s/20")), "{d:?}");
    }
}
