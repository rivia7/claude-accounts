//! fake-agent：多账号协作的测试（tests/swarm.rs）里，队员的会话宿主起的那个「cca [codex|agy] @账号 -- 参数…」。领队的 MCP 服务
//! 照 `SELF_PATH [工具] @账号 -- 参数` 起队员（swarm/mcp.rs 的 `swarm_start`），测试让它的 CCA_SELF 指着这个假程序的脚本：它顶替
//! cca 和工具两样，会「干活」——照这次的话里的指令改文件、写下工具自己的会话记录，再照那种工具的路子说这一轮怎么样了：
//! - Claude Code：会话记录写在 `$CCA_HOME/accounts/<账号>/claude/projects/<工作目录>/<--session-id>.jsonl`，再像 Claude Code 的钩子
//!   那样起 `$CCA_HELPER remote-hook`（stdin 是钩子的输入：Stop、StopFailure，确认框是 Notification 的 permission_prompt）
//! - Codex：会话记录写在 `$CCA_HOME/codex/accounts/<账号>/codex/sessions/年/月/日/rollout-…-<thread>.jsonl`；在终端里报状态（OSC 7501：
//!   working，做完了 done、出错了 error、等确认 blocked），像 0.174.0
//! - Antigravity：对话记录写在 `$CCA_HOME/agy/accounts/<账号>/gemini/antigravity-cli/brain/<conversation>/…/transcript_full.jsonl`；
//!   像 agy 画状态栏那样起 `$CCA_HELPER agy-statusline 账号 会话标记`（stdin 是状态栏的 JSON：working，做完了 idle、出错了 error、
//!   等确认 tool_confirmation_pending），带着 `CCA_AGY_NOTE_WAIT=0`（排上的通知当场推）
//!
//! 用法：cca-test fake-agent 脚本的路径 [codex|agy] [swarm] @账号 [--allow … --max N --id 编号] -- 参数…（脚本两行，exec 过来：像
//! kit::term::write_client 那样）
//!
//! 一启动在 `$HOME/agent.log` 里记一行 JSON（tool、key、args、cwd、env：整个环境），在终端里说 `<agent 工具 账号>`、开括号粘贴
//! （`SAY` 照它把话包起来），然后把开场白（Claude Code、Codex 是 `--` 后面那一个，Antigravity 是 `--prompt-interactive=` 的值）当头
//! 一轮。之后读终端：一行（括号粘贴里的几行算一句）是一轮。话里的指令一行一个，别的行不管：
//!
//!   @write 相对路径 内容   在工作目录里写这个文件（内容后面加一个换行）
//!   @reply 文字           这一轮最后的回复（没写是「做完了」）
//!   @limit               这一轮额度用完了（API 报 429 那样）
//!   @ask [quiet]         这一轮停在确认框上；quiet：没有钩子来说（用户的设置里关了钩子的 Claude Code）
//!   @no                  （停在确认框上时在终端里打的，单独一行）在确认框上选了「不许」：像下面 @esc 那样停下来
//!   @flag [类别]          这一轮被 Claude 的 safeguards 拦下（只有 Claude Code；类别没写是 cyber）：会话记录照 2.1.341 写，重试一次
//!                        还拦、换成 Opus 4.8 做完；和 @ask 一起是停在「换模型还是改了重试」上（Notification 的 permission_prompt）
//!   @hang                这一轮一直不完
//!   @esc [early]         这一轮做到一半被按 Esc 打断了：停下来，什么都不说（Claude Code 的 Stop 钩子、Codex 的 done 都没有），只在会话记录
//!                        里记一条（照 2.1.358、0.174.0 的）；early：一个字都还没回就按的，Claude Code 连记录里都没有
//!   @dialog 文字          （只认开场白里的）先停在启动时问的一样上：终端标题、状态都还没有，打了回车才开始头一轮
//!   @sleep 秒            做完以前等这么久
//!   @until 名字          做完以前等 `$HOME/名字` 这个文件出现（用例说什么时候接着做，最多 2 分钟）
//!   @exit N              马上退出，退出码 N（这一轮还没开始）
//!   @quit N              这一轮做到一半（开始了、@sleep 过了）自己退出，退出码 N
//!   @post 给谁 文字       经这个队员自己的 MCP 服务（cca 交给工具的那一份：Claude Code 的 --mcp-config=、Codex 的
//!                        -c mcp_servers.cca_swarm.args=、agy 是 worktree 里插件的 mcp_config.json）在看板上贴一句；给谁是 lead、
//!                        队员的名字，* 是大家。在终端里说 `<post #编号>` 或者 `<post refused 那句话>`
//!   @board               经同一个 MCP 服务看看板（swarm_board）：说 `<board 最新的编号>`，再一行一条 `<| 那一行>`
//!   @start 工具 账号 话   当领队的（`cca [codex] swarm @账号 --id 编号 …`：一启动像 bash 的 `cmd_swarm` 那样开好协作）派一个队员，话里的
//!                        几行用「；」隔开。在终端里说 `<start 名字>` 或者 `<start refused 那句话>`
//!   @take 队员            当领队的：等那个队员停下来，要它的改动（swarm_commit）。说 `<take 提交号>` 或者 `<take refused 那句话>`
//!   @schedule 参数…       在会话里跑 `$CCA_HELPER remote-schedule 参数…`（空格隔开；@template 是 remote-template）：退出码和它说的在
//!                        `$HOME/schedule.log` 里记一行 JSON
//!
//! 没有人看着的会话（环境里有 `CCA_SCHEDULED`：定时任务的，tests/schedule.rs；`CCA_SWARM_WORKER`：协作的队员）另照真的那样在终端里说在不在干活：
//! Claude Code 在终端标题前面（◐ 在干活；✳ 停着，停在确认框上也是；Stop 钩子跑着时还是 ◐），Antigravity 报 OSC 7501（真的要
//! `AGY_CLI_OSC7501=on`，bash 的 `agy_env` 给）。定时任务的一启动先照 `$HOME/agent-fails`（一行一个账号的键）看这个账号起不起得来：在里面的
//! 说一句就退出（退出码 1；后面带着 `|原因码` 的，像 cca 那样另记一条 fail 事件）
//!
//! 每一轮开头在终端里说 `<turn N>`，完了说 `<done N>`、`<limit N>`、`<ask N>` 或者 `<hang N>`（每句以 \r\n 结尾）。读到头退出码 9。

use kit::json::{Obj, Value};
use kit::{list, obj};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

pub const CMDS: &[(&str, crate::Run)] = &[("fake-agent", run)];

struct Agent {
    tool: String,
    key: String,
    cwd: PathBuf,
    /// Claude Code 的 --session-id；Codex 的 thread；agy 的 conversation_id
    session: String,
    /// agy 的会话标记（16 个十六进制字符：一次启动一个）
    mark: String,
    turns: u32,
    /// 起它的参数（找协作的 MCP 服务）
    args: Vec<String>,
    /// 当领队的：领队的 MCP 服务的命令
    lead: Option<String>,
}

/// 没有人看着的会话：cca 看它在终端里说的
fn unattended() -> bool {
    ["CCA_SCHEDULED", "CCA_SWARM_WORKER"].iter().any(|k| !env(k).is_empty())
}

fn say(text: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(format!("{text}\r\n").as_bytes());
    let _ = out.flush();
}

fn raw(bytes: &str) {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(bytes.as_bytes());
    let _ = out.flush();
}

fn now() -> f64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

/// UTC 的年、月、日（从 1970-01-01 起的天数换算：Howard Hinnant 的 civil_from_days）
fn ymd(secs: f64) -> (i64, u32, u32) {
    let z = (secs / 86400.0).floor() as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

fn append(path: &Path, line: &Value) {
    if let Some(d) = path.parent() {
        let _ = std::fs::create_dir_all(d);
    }
    let mut f =
        std::fs::OpenOptions::new().create(true).append(true).open(path).unwrap_or_else(|e| panic!("写 {}：{e}", path.display()));
    let _ = writeln!(f, "{}", line.compact());
}

fn env(name: &str) -> String {
    std::env::var(name).unwrap_or_default()
}

/// 这个账号在 cca 里的目录（工具的那一份：`$CCA_HOME[/codex|/agy]/accounts/<账号>/<claude|codex|gemini>`）
fn conf_dir(tool: &str, key: &str) -> PathBuf {
    let home = PathBuf::from(env("CCA_HOME"));
    let ident = kit::sandbox::ident(kit::sandbox::email_of(key));
    match tool {
        "codex" => home.join("codex").join("accounts").join(ident).join("codex"),
        "agy" => home.join("agy").join("accounts").join(ident).join("gemini"),
        _ => home.join("accounts").join(ident).join("claude"),
    }
}

/// 起辅助程序的一条命令（钩子、状态栏的命令那样：输入从 stdin 给，输出不要），等它结束
fn helper(args: &[&str], input: &Value, extra: &[(&str, &str)]) {
    let h = env("CCA_HELPER");
    if h.is_empty() {
        say("<no helper>");
        return;
    }
    let mut cmd = std::process::Command::new(h);
    cmd.args(args).envs(extra.iter().copied()).stdin(std::process::Stdio::piped());
    cmd.stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    let Ok(mut child) = cmd.spawn() else {
        say("<helper failed>");
        return;
    };
    if let Some(mut i) = child.stdin.take() {
        let _ = i.write_all(input.compact().as_bytes());
    }
    let _ = child.wait();
}

impl Agent {
    /// 这个队员的 MCP 服务的命令（`/bin/sh -c` 的那一句）：Claude Code 在 --mcp-config= 的 JSON 里，Codex 在
    /// `-c mcp_servers.cca_swarm.args=[…]`（值是 JSON 的写法），agy 在 worktree 里插件的 mcp_config.json
    fn mcp_command(&self) -> Option<String> {
        if self.lead.is_some() {
            return self.lead.clone();
        }
        let from_doc =
            |doc: &Value| doc.get("mcpServers")?.get("cca_swarm")?.get("args")?.list().get(1).map(|c| c.str().to_string());
        match self.tool.as_str() {
            "codex" => {
                let v = self.args.iter().find_map(|a| a.strip_prefix("mcp_servers.cca_swarm.args="))?;
                kit::json::parse(v).ok()?.list().get(1).map(|c| c.str().to_string())
            }
            "agy" => {
                let p = self.cwd.join(".agents/plugins/cca-swarm/mcp_config.json");
                from_doc(&kit::json::parse(&std::fs::read_to_string(p).ok()?).ok()?)
            }
            _ => {
                let v = self.args.iter().find_map(|a| a.strip_prefix("--mcp-config="))?;
                from_doc(&kit::json::parse(v).ok()?)
            }
        }
    }

    /// 起一次 MCP 服务、握手、调一个工具：成了是结果里的那段 JSON，出错（isError、起不来）是那句话
    fn mcp(&self, name: &str, arguments: Value) -> Result<Value, String> {
        let cmd = self.mcp_command().ok_or("找不到协作的 MCP 服务")?;
        let mut child = std::process::Command::new("/bin/sh")
            .arg("-c")
            .arg(&cmd)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::null())
            .spawn()
            .map_err(|e| format!("起不来：{e}"))?;
        let mut input = child.stdin.take().ok_or("没有 stdin")?;
        let hello =
            obj! { "protocolVersion" => "2025-06-18", "capabilities" => obj! {}, "clientInfo" => obj! { "name" => "fake-agent" } };
        let lines = [
            obj! { "jsonrpc" => "2.0", "id" => 1, "method" => "initialize", "params" => hello },
            obj! { "jsonrpc" => "2.0", "method" => "notifications/initialized" },
            obj! { "jsonrpc" => "2.0", "id" => 2, "method" => "tools/call", "params" => obj! { "name" => name, "arguments" => arguments } },
        ];
        for l in &lines {
            let _ = writeln!(input, "{}", l.compact());
        }
        let _ = input.flush();
        let out = child.stdout.take().ok_or("没有 stdout")?;
        let mut got = Err("没回".to_string());
        for line in std::io::BufReader::new(out).lines() {
            let Ok(line) = line else { break };
            let Ok(v) = kit::json::parse(&line) else { continue };
            if v.get("id").map(Value::i64) != Some(2) {
                continue;
            }
            let r = &v["result"];
            let text = r["content"].list().first().map(|c| c["text"].str().to_string()).unwrap_or_default();
            got = if r.get("isError").and_then(Value::as_bool) == Some(true) {
                Err(text)
            } else {
                kit::json::parse(&text).map_err(|e| format!("结果不是 JSON：{e}"))
            };
            break;
        }
        drop(input);
        let _ = child.kill();
        let _ = child.wait();
        got
    }

    fn transcript(&self) -> PathBuf {
        let conf = conf_dir(&self.tool, &self.key);
        match self.tool.as_str() {
            "codex" => {
                let (y, m, d) = ymd(now());
                let day = conf.join("sessions").join(format!("{y:04}")).join(format!("{m:02}")).join(format!("{d:02}"));
                day.join(format!("rollout-{y:04}-{m:02}-{d:02}T00-00-00-{}.jsonl", self.session))
            }
            "agy" => conf
                .join("antigravity-cli")
                .join("brain")
                .join(&self.session)
                .join(".system_generated")
                .join("logs")
                .join("transcript_full.jsonl"),
            _ => {
                let slug: String =
                    self.cwd.to_string_lossy().chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
                conf.join("projects").join(slug).join(format!("{}.jsonl", self.session))
            }
        }
    }

    /// Claude Code 的终端标题：前面的记号说在不在干活
    fn mark(&self, mark: &str) {
        if self.tool == "claude" && unattended() {
            raw(&format!("\x1b]0;{mark} 手上的活\x07"));
        }
    }

    fn agy_status(&self, state: &str, ask: bool) {
        if unattended() {
            let word = match state {
                _ if ask => "blocked:kind=question",
                "working" => "working",
                _ => "done",
            };
            raw(&format!("\x1b]7501;app=antigravity:state={word}\x07"));
        }
        let ident = kit::sandbox::ident(kit::sandbox::email_of(&self.key));
        let mut d = Obj::new();
        d.insert("agent_state", state);
        d.insert("conversation_id", self.session.as_str());
        d.insert("cwd", self.cwd.to_string_lossy().into_owned());
        if ask {
            d.insert("tool_confirmation_pending", true);
        }
        helper(&["agy-statusline", &ident, &self.mark], &Value::Obj(d), &[("CCA_TOOL", "agy"), ("CCA_AGY_NOTE_WAIT", "0")]);
    }

    /// 用户打断了这一轮。asked：停在确认框上时（选了「不许」）
    fn cut(&self, asked: bool) {
        let log = self.transcript();
        let user = |block: Value| obj! { "type" => "user", "message" => obj! { "role" => "user", "content" => list![block] } };
        match self.tool.as_str() {
            "codex" => {
                let stop = obj! { "type" => "turn_aborted", "reason" => "interrupted" };
                append(&log, &obj! { "type" => "event_msg", "payload" => stop });
                raw("\x1b]7501;state=idle:app=codex\x1b\\");
            }
            "agy" => self.agy_status("idle", false),
            _ => {
                let mut text = "[Request interrupted by user]";
                if asked {
                    text = "[Request interrupted by user for tool use]";
                    let said = "The user doesn't want to proceed with this tool use.";
                    append(
                        &log,
                        &user(
                            obj! { "type" => "tool_result", "tool_use_id" => self.call(), "is_error" => true, "content" => said },
                        ),
                    );
                } else {
                    let said = list![obj! { "type" => "text", "text" => "做到一半" }];
                    append(
                        &log,
                        &obj! { "type" => "assistant", "message" => obj! { "role" => "assistant", "content" => said }, "isAbortedMidStream" => true },
                    );
                }
                append(&log, &user(obj! { "type" => "text", "text" => text }));
                self.mark("\u{2733}");
            }
        }
    }

    /// 这一轮停在确认框上的那个工具的编号（Claude Code）
    fn call(&self) -> String {
        format!("toolu_fake_{}", self.turns)
    }

    /// 一轮：照话里的指令做，写会话记录，照这种工具的路子说这一轮怎么样了
    fn turn(&mut self, text: &str) {
        self.turns += 1;
        let n = self.turns;
        let (mut reply, mut limit, mut ask, mut hang, mut sleep) = ("做完了".to_string(), false, false, false, 0.0);
        let (mut esc, mut early, mut silent) = (false, false, false);
        let mut until: Option<PathBuf> = None;
        let mut flag: Option<String> = None;
        let mut quit: Option<i32> = None;
        for line in text.lines().map(str::trim) {
            let (word, rest) = line.split_once(' ').map_or((line, ""), |(w, r)| (w, r.trim()));
            match word {
                "@write" => {
                    let (rel, body) = rest.split_once(' ').unwrap_or((rest, ""));
                    let p = self.cwd.join(rel);
                    if let Some(d) = p.parent() {
                        let _ = std::fs::create_dir_all(d);
                    }
                    let _ = std::fs::write(&p, format!("{body}\n"));
                }
                "@reply" => reply = rest.to_string(),
                "@limit" => limit = true,
                "@ask" => (ask, silent) = (true, rest == "quiet"),
                "@flag" => flag = Some(if rest.is_empty() { "cyber" } else { rest }.to_string()),
                "@hang" => hang = true,
                "@esc" => (esc, early) = (true, rest == "early"),
                "@sleep" => sleep = rest.parse::<f64>().unwrap_or(0.0),
                "@until" => until = Some(PathBuf::from(env("HOME")).join(rest)),
                "@post" => {
                    let (to, body) = rest.split_once(' ').unwrap_or((rest, ""));
                    let mut a = Obj::new();
                    a.insert("text", body);
                    if to != "*" {
                        a.insert("to", to);
                    }
                    match self.mcp("swarm_post", Value::Obj(a)) {
                        Ok(v) => say(&format!("<post #{}>", v["board"].i64())),
                        Err(e) => say(&format!("<post refused {e}>")),
                    }
                }
                "@board" => match self.mcp("swarm_board", obj! {}) {
                    Ok(v) => {
                        say(&format!("<board {}>", v["latest"].i64()));
                        for l in v["lines"].list() {
                            say(&format!("<| {}>", l.str()));
                        }
                    }
                    Err(e) => say(&format!("<board refused {e}>")),
                },
                "@start" => {
                    let mut of = rest.splitn(3, ' ').map(str::to_string);
                    let (tool, account, task) = (of.next(), of.next(), of.next().unwrap_or_default().replace('；', "\n"));
                    match self.mcp("swarm_start", obj! { "tool" => tool, "account" => account, "task" => task }) {
                        Ok(v) => say(&format!("<start {}>", v["name"].str())),
                        Err(e) => say(&format!("<start refused {e}>")),
                    }
                }
                "@take" => {
                    let take = || self.mcp("swarm_commit", obj! { "worker" => rest, "message" => "领队要的" });
                    let mut got = take();
                    while got.as_ref().is_err_and(|e| e.contains("还在干活")) {
                        std::thread::sleep(Duration::from_millis(200));
                        got = take();
                    }
                    match got {
                        Ok(v) => say(&format!("<take {}>", v["commit"].str())),
                        Err(e) => say(&format!("<take refused {e}>")),
                    }
                }
                "@schedule" | "@template" => {
                    let mut cmd = std::process::Command::new(env("CCA_HELPER"));
                    cmd.arg(word.replace('@', "remote-")).args(rest.split_whitespace()).stdin(std::process::Stdio::null());
                    let (code, said) = match cmd.output() {
                        Ok(o) => {
                            let all = [o.stdout, o.stderr].concat();
                            (o.status.code().unwrap_or(-1), String::from_utf8_lossy(&all).into_owned())
                        }
                        Err(e) => (-1, e.to_string()),
                    };
                    append(&PathBuf::from(env("HOME")).join("schedule.log"), &obj! { "code" => code, "said" => said });
                }
                "@quit" => quit = Some(rest.parse().unwrap_or(0)),
                "@exit" => {
                    say(&format!("<exit {rest}>"));
                    std::process::exit(rest.parse().unwrap_or(0));
                }
                _ => {}
            }
        }
        say(&format!("<turn {n}>"));
        self.mark("\u{25d0}");
        let log = self.transcript();
        match self.tool.as_str() {
            "codex" => {
                raw("\x1b]7501;state=working:app=codex\x1b\\");
                if !log.exists() {
                    let meta = obj! { "id" => self.session.as_str(), "cwd" => self.cwd.to_string_lossy().into_owned() };
                    append(&log, &obj! { "type" => "session_meta", "payload" => meta });
                }
                append(&log, &obj! { "type" => "event_msg", "payload" => obj! { "type" => "task_started" } });
                let said = list![obj! { "type" => "input_text", "text" => text }];
                append(
                    &log,
                    &obj! { "type" => "response_item", "payload" => obj! { "type" => "message", "role" => "user", "content" => said } },
                );
            }
            "agy" => {
                append(&log, &obj! { "type" => "USER_INPUT", "content" => text });
                self.agy_status("working", false);
            }
            _ => append(&log, &obj! { "type" => "user", "message" => obj! { "role" => "user", "content" => text } }),
        }
        if sleep > 0.0 {
            std::thread::sleep(Duration::from_secs_f64(sleep));
        }
        if let Some(gate) = until {
            let end = Instant::now() + Duration::from_secs(120);
            while !gate.exists() && Instant::now() < end {
                std::thread::sleep(Duration::from_millis(50));
            }
        }
        if let Some(code) = quit {
            say(&format!("<quit {n}>"));
            std::process::exit(code);
        }
        if hang {
            say(&format!("<hang {n}>"));
            return;
        }
        if esc {
            if early && self.tool == "claude" {
                self.mark("\u{2733}");
            } else {
                self.cut(false);
            }
            say(&format!("<esc {n}>"));
            return;
        }
        let cwd = self.cwd.to_string_lossy().into_owned();
        match self.tool.as_str() {
            "codex" => {
                if ask {
                    raw("\x1b]7501;state=blocked:app=codex:kind=permission\x1b\\");
                } else if limit {
                    let error = obj! { "message" => "You've hit your usage limit.", "codex_error_info" => "usage_limit_exceeded" };
                    append(
                        &log,
                        &obj! { "type" => "event_msg", "payload" => obj! { "type" => "task_complete", "last_agent_message" => Value::Null, "error" => error } },
                    );
                    raw("\x1b]7501;state=error:app=codex\x1b\\\x1b]7501;state=idle:app=codex\x1b\\");
                } else {
                    let said = list![obj! { "type" => "output_text", "text" => reply.as_str() }];
                    append(
                        &log,
                        &obj! { "type" => "response_item", "payload" => obj! { "type" => "message", "role" => "assistant", "content" => said } },
                    );
                    append(
                        &log,
                        &obj! { "type" => "event_msg", "payload" => obj! { "type" => "task_complete", "last_agent_message" => reply.as_str() } },
                    );
                    raw("\x1b]7501;state=done:app=codex\x1b\\\x1b]7501;state=idle:app=codex\x1b\\");
                }
            }
            "agy" => {
                if ask {
                    self.agy_status("working", true);
                } else if limit {
                    append(
                        &log,
                        &obj! { "type" => "PLANNER_RESPONSE", "status" => "ERROR", "content" => "RESOURCE_EXHAUSTED: quota exceeded" },
                    );
                    self.agy_status("error", false);
                } else {
                    append(&log, &obj! { "type" => "PLANNER_RESPONSE", "status" => "DONE", "content" => reply.as_str() });
                    self.agy_status("idle", false);
                }
            }
            _ => {
                // 被 safeguards 拦下：照原来的模型重试一次（这两条），再拦下就换模型（下面 Stop 那一路），或者停下等人选（@ask）
                let refused = format!("msg_fake_{n}");
                if flag.is_some() {
                    let note = "Fable 5.2's safeguards stopped the response above · continuing once with that noted";
                    append(
                        &log,
                        &obj! { "type" => "system", "subtype" => "informational", "content" => note, "isMeta" => false, "level" => "notice" },
                    );
                    let said = "Your response above was stopped by a safety classifier — this is not a tool or API error.";
                    append(
                        &log,
                        &obj! { "type" => "user", "message" => obj! { "role" => "user", "content" => said }, "isMeta" => true,
                        "turnCompanion" => true, "isVirtual" => true, "ownNote" => true, "refusedMessageId" => refused.as_str(), "refusalRetry" => true },
                    );
                }
                let hook = if ask && flag.is_some() {
                    obj! { "hook_event_name" => "Notification", "session_id" => self.session.as_str(), "cwd" => cwd.as_str(),
                    "notification_type" => "permission_prompt", "message" => "Session paused" }
                } else if ask {
                    obj! { "hook_event_name" => "Notification", "session_id" => self.session.as_str(), "cwd" => cwd.as_str(),
                    "notification_type" => "permission_prompt", "message" => "Claude needs your permission to use Bash" }
                } else if limit {
                    let msg = "You've hit your usage limit · resets 3pm";
                    let said = list![obj! { "type" => "text", "text" => msg }];
                    append(
                        &log,
                        &obj! { "type" => "assistant", "isApiErrorMessage" => true, "error" => "rate_limit",
                        "message" => obj! { "model" => "<synthetic>", "content" => said } },
                    );
                    obj! { "hook_event_name" => "StopFailure", "session_id" => self.session.as_str(), "cwd" => cwd.as_str(),
                    "error" => "rate_limit", "last_assistant_message" => msg }
                } else {
                    let mut model = "claude-fable-5-2";
                    if let Some(category) = &flag {
                        model = "claude-opus-4-8";
                        append(
                            &log,
                            &obj! { "type" => "system", "subtype" => "model_refusal_fallback", "level" => "warning", "trigger" => "refusal",
                            "direction" => "retry", "scope" => "session", "originalModel" => "claude-fable-5-2", "fallbackModel" => model,
                            "apiRefusalCategory" => category.as_str(), "retractedMessageUuids" => list![], "isMeta" => false,
                            "content" => format!("Fable 5.2's safeguards flagged this message. Switched to Opus 4.8.\n\nDetails: `[{category}]`") },
                        );
                    }
                    let said = list![obj! { "type" => "text", "text" => reply.as_str() }];
                    append(
                        &log,
                        &obj! { "type" => "assistant", "message" => obj! { "role" => "assistant", "model" => model, "content" => said } },
                    );
                    append(&log, &obj! { "type" => "system", "subtype" => "turn_duration" });
                    obj! { "hook_event_name" => "Stop", "session_id" => self.session.as_str(), "cwd" => cwd.as_str(),
                    "last_assistant_message" => reply.as_str() }
                };
                if ask {
                    if flag.is_none() {
                        let input = obj! { "command" => "rm -rf build" };
                        let call = list![obj! { "type" => "tool_use", "id" => self.call(), "name" => "Bash", "input" => input }];
                        append(
                            &log,
                            &obj! { "type" => "assistant", "message" => obj! { "role" => "assistant", "content" => call } },
                        );
                    }
                    self.mark("\u{2733}");
                }
                if !silent {
                    helper(&["remote-hook"], &hook, &[]);
                }
                self.mark("\u{2733}");
            }
        }
        let what = if ask {
            "ask"
        } else if limit {
            "limit"
        } else {
            "done"
        };
        say(&format!("<{what} {n}>"));
    }
}

/// 像 bash 的 `cmd_swarm` 那样开一次协作，领队是这个进程：给出领队的 MCP 服务的命令。opts 是 `--allow … --max N --id 编号`
fn open_swarm(cca: &str, tool: &str, key: &str, cwd: &Path, opts: &[String]) -> Option<String> {
    let of = |name: &str| opts.iter().position(|o| o == name).and_then(|i| opts.get(i + 1)).cloned().unwrap_or_default();
    let (helper, id, pid) = (env("CCA_HELPER"), of("--id"), std::process::id().to_string());
    let mut cmd = std::process::Command::new(&helper);
    cmd.args(["swarm-new", "--id", &id, key, &pid]).arg(cwd).args([of("--max"), of("--allow")]);
    let out = cmd.env("CCA_TOOL", tool).env("CCA_SELF", cca).output().ok()?;
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    let seal = said.lines().find_map(|l| l.strip_prefix("SWARM_SEAL="))?.trim_matches('\'');
    Some(format!("CCA_TOOL={tool} CCA_SELF='{cca}' '{helper}' swarm-mcp {id} {seal}; exit $?"))
}

/// 括号粘贴的开头、结尾
const PASTE_ON: &str = "\x1b[200~";
const PASTE_OFF: &str = "\x1b[201~";

fn run(a: &[String]) -> i32 {
    let mut args: Vec<String> = a.iter().skip(1).cloned().collect();
    let tool = match args.first().map(String::as_str) {
        Some("codex" | "agy") => args.remove(0),
        _ => "claude".to_string(),
    };
    let lead = args.first().map(String::as_str) == Some("swarm");
    if lead {
        args.remove(0);
    }
    let Some(key) = args.first().and_then(|k| k.strip_prefix('@')).map(str::to_string) else {
        eprintln!("fake-agent：要 @账号");
        return 2;
    };
    args.remove(0);
    let swarm: Vec<String> = args.drain(..if lead { args.iter().position(|x| x == "--").unwrap_or(0) } else { 0 }).collect();
    if args.first().map(String::as_str) == Some("--") {
        args.remove(0);
    }
    let opening = match tool.as_str() {
        "agy" => args.iter().find_map(|x| x.strip_prefix("--prompt-interactive=")).unwrap_or_default().to_string(),
        _ => args.iter().position(|x| x == "--").and_then(|i| args.get(i + 1)).cloned().unwrap_or_default(),
    };
    let session = match tool.as_str() {
        "claude" => args.iter().position(|x| x == "--session-id").and_then(|i| args.get(i + 1)).cloned().unwrap_or_default(),
        _ => kit::crypto::uuid4(),
    };
    let cwd = std::env::current_dir().unwrap_or_default();
    let mut e = Obj::new();
    for (k, v) in std::env::vars() {
        e.insert(k, v);
    }
    let line = obj! { "tool" => tool.as_str(), "key" => key.as_str(), "args" => Value::List(args.iter().map(|x| Value::from(x.as_str())).collect()),
    "cwd" => cwd.to_string_lossy().into_owned(), "env" => Value::Obj(e) };
    append(&PathBuf::from(env("HOME")).join("agent.log"), &line);
    let fails = std::fs::read_to_string(PathBuf::from(env("HOME")).join("agent-fails")).unwrap_or_default();
    let fail = fails.lines().map(|l| l.split_once('|').unwrap_or((l, ""))).find(|(k, _)| *k == key);
    if let Some((_, code)) = fail.filter(|_| !env("CCA_SCHEDULED").is_empty()) {
        if code.is_empty() {
            say("出口检测没过：连不上");
        } else {
            let text = "出口被封过号的账号用过";
            append(&PathBuf::from(env("CCA_EVENTS")), &obj! { "v" => 1, "ev" => "fail", "code" => code, "message" => text });
            say(text);
        }
        return 1;
    }
    let lead = lead.then(|| open_swarm(&a[0], &tool, &key, &cwd, &swarm)).flatten();
    let mut agent = Agent { tool, key, cwd, session, mark: kit::crypto::token_hex(8), turns: 0, args, lead };
    say(&format!("<agent {} {}>", agent.tool, agent.key));
    raw("\x1b[?2004h");
    let stdin = std::io::stdin();
    if let Some(what) = opening.lines().find_map(|l| l.trim().strip_prefix("@dialog ")) {
        if !env("CCA_SCHEDULED").is_empty() {
            let (pid, sid) = (std::process::id().to_string(), env("CCA_REMOTE_HOSTED"));
            helper(&["session-open", &agent.key, &pid, "--sid", &sid], &Value::Null, &[("CCA_TOOL", &agent.tool)]);
            // cca 起工具以前记的那一笔
        }
        say(what);
        let _ = stdin.lock().read_line(&mut String::new());
    }
    agent.turn(&opening);
    let mut pasted: Option<String> = None;
    loop {
        let mut buf = String::new();
        match stdin.lock().read_line(&mut buf) {
            Ok(0) | Err(_) => {
                say("<eof>");
                return 9;
            }
            Ok(_) => {}
        }
        let line = buf.trim_end_matches(['\r', '\n']);
        let text = match pasted.take() {
            Some(mut sofar) => {
                sofar.push('\n');
                sofar.push_str(line);
                sofar
            }
            None => line.to_string(),
        };
        if text.contains(PASTE_ON) && !text.contains(PASTE_OFF) {
            pasted = Some(text);
            continue;
        }
        let text = text.replace(PASTE_ON, "").replace(PASTE_OFF, "");
        match text.trim() {
            "" => {}
            "@no" => {
                agent.cut(true);
                say(&format!("<no {}>", agent.turns));
            }
            _ => agent.turn(&text),
        }
    }
}
