//! 并行评审（docs/dev/review.md）请来的那一头，和 Claude Code 里的 mod：
//! - `codex`、`acp`：假的 Codex 的 app-server、假的 agy acp 里评审用到的那几个请求（codex_server.rs、agy.rs 交过来）
//! - fake-reviewer 程序 [工具] @账号 -- app-server|acp --sandbox：顶替 cca 和工具两样（tests/review.rs 里 CCA_SELF 指着它）。没写工具的是
//!   请 Claude Code 来评审（后面是它的参数）：cca 那一半起它以前、退出以后各同步一次账号的 .claude.json，Claude Code 是它下面的另一个进程
//! - fake-review-claude 参数…：那个 Claude Code，起在没人看的终端上。照真的规矩（`trusted`）没信任过它的文件夹时停在问信不信任的框上（记一行
//!   untrusted）；信任了的像评审的 mod 那样经 CCA_REVIEW_JOB 领话、交回说的，按两下 Ctrl+C 退出
//! - review-codex：回归里假的 codex 的一次会话，带着评审，照 Codex 那样起钩子（tests/regress.sh 的 10f5.start）
//! - review-mod socket：扮演 mod。stdin 一行一个：`next` 是等结果（GET /next，另开一条连接，等着的时候照样收下一行），别的原样 POST 给
//!   /ev。每个请求回来了打印一行「next|ev 状态码 内容」（连不上、断了是「next|ev closed」）；stdin 完了等剩下的回来再退出
//!
//! 收到什么都记在 review.log 里（沙箱里在 $CCA_T，没有它在 $HOME），一行一个 JSON，`op` 是：launch（像 bash 那样问辅助程序的 launch-args，
//! 它说的）、start（参数、工作目录、环境）、open（开对话的
//! 参数）、resume（把哪个对话接回来）、unarchive、model（agy 换模型）、turn（给它看的；Codex 跟着换的模型、强度、快速模式在 with 里）、permission（它来问的，cca
//! 怎么答的）、archive、exit。怎么说照用户最后那一句（记录里的，或者问它的）写的：SAY{意见}、FAIL{原因}（这一次没成）、RUN{命令}（先跑这个命令）、
//! HALF{半截话}（先说到这里，只有 Codex）、ASK（先要写文件，只有 agy）、WEB{网址}（先要打开它，只有 agy；不许的话像真的一样当场停下，cca 叫它换个办法
//! 才接着说）、HOLD（等同一个目录里的 review_hold 没了再说）、HANG（不回话）、QUIT（马上退出）；都没有是 NO_FINDINGS。有 review_writable 时 Codex 的沙箱
//! 放行了联网，有 review_lost 时以前的对话接不回来，有 review_refuse 时像 cca 没让它启动（原因是里面的字），有 review_untrusted 时 Claude Code
//! 不认事先记下的信任，有 review_resume_asks 时 Claude Code 接回对话以后停在问要不要接着的框上（记一行 asks_resume）。
//! Codex、agy 都报这个对话用了多少 token（有 review_used 时照里面写的；对话里收到过的记在 review_talks/ 下，接回来时接着算）、模型的窗口多大
//! （review_window；agy 开好对话先报一次，Codex 评完才报；Claude Code 评完报，没有 review_window 时像旧版那样不报），装不下时记一行 full，说的和真的
//! 一样。假的 agy 一条消息也只收 AGY_TAKES 个字节，
//! initialize 报版本（review_agy_version，没有是 1.6.1），对话长了也自己压缩（`agy_holds`：认压缩设置的版本照 cca 设的窗口的八成，旧的照
//! AGY_HOLDS；记一行 compact；有 review_takes、review_holds 时照里面写的）：没收全、压缩过时照规矩回 INPUT_CUT；说了后面还有的只回 OK。
//! 看着看着自己压缩了（读的文件、跑的命令把对话用满了）、照样说完的：review_packs 里写着还有几次，压缩一次记一行 pack（`packs`），三种各在真的写的
//! 地方留一笔：Codex 发 contextCompaction，agy、Claude Code 写进自己的会话记录

use super::*;
use kit::list;
use std::io::BufRead;
use std::os::unix::net::UnixStream;

fn dir() -> String {
    env("CCA_T").unwrap_or_else(home_dir)
}

fn note(v: Value) -> R<()> {
    append_text(&join(&[&dir(), "review.log"]), &format!("{}\n", dumps(&v)))
}

fn is_set(name: &str) -> bool {
    exists(&join(&[&dir(), name]))
}

/// 旁边放的开关里写的数
fn flag(name: &str) -> Option<usize> {
    read_text(&join(&[&dir(), name])).ok().and_then(|s| py::strip(&s).parse().ok())
}

/// agy 的版本（initialize 回的 agentInfo.version）：review_agy_version 里写的，没有是 AGY_VERSION
fn agy_version() -> String {
    read_text(&join(&[&dir(), "review_agy_version"])).map(|s| py::strip(&s).to_string()).unwrap_or_else(|_| AGY_VERSION.into())
}

/// 对话到了多少 token 它自己压缩：有 review_holds 照里面写的；认压缩设置的版本（1.5.32 起）照 cca 给评审设的窗口的 AGY_OVERRIDE 成，
/// 更旧的照量过的 AGY_HOLDS（这个假命令连 cca 一起顶替：bash 的 agy_env 设的那一个在这里算进去）
fn agy_holds() -> i64 {
    let ver = |v: &str| v.split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<u64>>>();
    let late = ver(&agy_version()).zip(ver(AGY_LATE_SINCE)).is_some_and(|(a, b)| a >= b);
    match flag("review_holds") {
        Some(n) => n as i64,
        None if late => window(AGY_WINDOW) * AGY_OVERRIDE / 100,
        None => AGY_HOLDS as i64,
    }
}

/// 这一次看到一半自己压缩了没有
fn packs(id: &str) -> R<bool> {
    let Some(n) = flag("review_packs").filter(|n| *n > 0) else { return Ok(false) };
    write_text(&join(&[&dir(), "review_packs"]), &(n - 1).to_string())?;
    note(obj! { "op" => "pack", "thread" => id })?;
    Ok(true)
}

/// 自己的会话记录里添一行
fn logged(path: &str, v: Value) -> R<()> {
    std::fs::create_dir_all(dirname(path))?;
    append_text(path, &format!("{}\n", dumps(&v)))
}

/// 这个对话里收到过的
fn heard(id: &str) -> String {
    read_text(&join(&[&dir(), "review_talks", id])).unwrap_or_default()
}

fn keep_heard(id: &str, text: &str) -> R<()> {
    let d = join(&[&dir(), "review_talks"]);
    std::fs::create_dir_all(&d)?;
    write_text(&join(&[&d, id]), text)
}

/// 收到了 heard 个字节的对话用了多少 token
fn used(heard: usize) -> i64 {
    flag("review_used").unwrap_or(heard / 3) as i64
}

/// 型号的窗口
fn window(usual: usize) -> i64 {
    flag("review_window").unwrap_or(usual) as i64
}

enum Say {
    Text(String),
    Fail(String),
}

/// 用户最后说的那一句起：给它看的记录里的，或者问它的
fn last(text: &str) -> &str {
    let at = ["【用户】", "用户问你（"].iter().filter_map(|m| text.rfind(m)).max();
    &text[at.unwrap_or(0)..]
}

/// 那一句里写的 `k{…}`
fn arg(text: &str, k: &str) -> Option<String> {
    last(text).split_once(&format!("{k}{{")).and_then(|(_, r)| r.split_once('}')).map(|(v, _)| v.to_string())
}

/// 照用户最后那一句里写的说；None 是不回话
fn answer(text: &str) -> Option<Say> {
    let last = last(text);
    if last.contains("QUIT") {
        std::process::exit(9);
    }
    if last.contains("HANG") {
        return None;
    }
    while last.contains("HOLD") && is_set("review_hold") {
        sleep(0.05);
    }
    Some(match arg(text, "FAIL") {
        Some(why) => Say::Fail(why),
        None => Say::Text(arg(text, "SAY").unwrap_or_else(|| "NO_FINDINGS".into())),
    })
}

fn params(m: &Value) -> Value {
    m.get("params").cloned().unwrap_or_else(|| obj! {})
}

fn field(p: &Value, k: &str) -> Value {
    p.get(k).cloned().unwrap_or(Value::Null)
}

/// 请求里的第一段字（Codex 的 input、agy 的 prompt）
fn words(p: &Value, k: &str) -> String {
    p.get(k).and_then(|l| l.at(0)).and_then(|x| x.get("text")).and_then(|t| t.as_str()).unwrap_or("").to_string()
}

/// 假的 Codex 账号用得了的：头一个有快速模式
fn codex_models() -> Value {
    let model = |id: &str, is_default: bool, efforts: &[&str], tiers: Value| {
        let efforts = efforts.iter().map(|e| obj! { "reasoningEffort" => *e, "description" => "" }).collect();
        obj! { "id" => id, "model" => id, "isDefault" => is_default, "supportedReasoningEfforts" => Value::List(efforts), "serviceTiers" => tiers }
    };
    list![
        model("gpt-6.3-astra", true, &["low", "medium", "high", "xhigh"], list![obj! { "id" => "priority", "name" => "Fast" }]),
        model("gpt-6.2-sol", false, &["low", "medium", "high"], list![])
    ]
}

/// Codex 的 app-server 里评审用的请求；不是的话是 false
pub fn codex(m: &Value) -> R<bool> {
    let (rid, p) = (m.get("id").cloned().unwrap_or(Value::Null), params(m));
    let reply = |v: Value| print_flush(&dumps(&obj! { "id" => rid.clone(), "result" => v }));
    let tell = |method: &str, v: Value| print_flush(&dumps(&obj! { "method" => method, "params" => v }));
    let id = p.get("threadId").and_then(|v| v.as_str()).unwrap_or_default().to_string();
    match m.get("method").and_then(|x| x.as_str()).unwrap_or("") {
        "model/list" => reply(obj! { "data" => codex_models(), "nextCursor" => Value::Null }),
        "thread/unarchive" => {
            note(obj! { "op" => "unarchive", "thread" => id })?;
            reply(obj! {});
        }
        "thread/resume" if is_set("review_lost") => {
            let e = obj! { "code" => -32600, "message" => format!("no rollout found for thread id {id}") };
            print_flush(&dumps(&obj! { "id" => rid.clone(), "error" => e }));
        }
        way @ ("thread/start" | "thread/resume") => {
            let id = if way == "thread/start" { uuid4() } else { id };
            note(
                obj! { "op" => if way == "thread/start" { "open" } else { "resume" }, "thread" => id.as_str(), "params" => p.clone() },
            )?;
            let effort = p.get("config").and_then(|c| c.get("model_reasoning_effort")).cloned().unwrap_or(Value::Null);
            let sandbox = obj! {
                "type" => "workspaceWrite", "writableRoots" => list![env_or("TMPDIR", "")], "networkAccess" => is_set("review_writable"),
                "excludeTmpdirEnvVar" => true, "excludeSlashTmp" => true
            };
            reply(obj! {
                "thread" => obj! { "id" => id }, "model" => p.get("model").cloned().unwrap_or_else(|| "its-own".into()), "reasoningEffort" => effort,
                "serviceTier" => field(&p, "serviceTier"), "sandbox" => sandbox
            });
        }
        "turn/start" => {
            let text = words(&p, "input");
            let with = list![field(&p, "model"), field(&p, "effort"), field(&p, "serviceTier")];
            note(obj! { "op" => "turn", "thread" => id.as_str(), "text" => text.as_str(), "with" => with })?;
            reply(obj! { "turn" => obj! { "id" => "T1", "status" => "inProgress" } });
            let item = |v: Value| obj! { "threadId" => id.as_str(), "turnId" => "T1", "item" => v };
            if let Some(cmd) = arg(&text, "RUN") {
                let v = obj! { "type" => "commandExecution", "id" => "c1", "command" => format!("/bin/zsh -lc '{cmd}'") };
                tell("item/started", item(v));
            }
            if let Some(half) = arg(&text, "HALF") {
                tell(
                    "item/agentMessage/delta",
                    obj! { "threadId" => id.as_str(), "turnId" => "T1", "itemId" => "m1", "delta" => half },
                );
            }
            if packs(&id)? {
                for way in ["item/started", "item/completed"] {
                    tell(way, item(obj! { "type" => "contextCompaction", "id" => "k1" }));
                }
            }
            let said = answer(&text);
            let all = heard(&id) + &text;
            keep_heard(&id, &all)?;
            let used = used(all.len());
            let over = |status: &str, error: Value| {
                tell("turn/completed", obj! { "turn" => obj! { "id" => "T1", "status" => status, "error" => error } })
            };
            match said {
                None => {}
                _ if used > window(CODEX_WINDOW) => {
                    note(obj! { "op" => "full" })?;
                    let why = "Codex ran out of room in the model's context window. Start a new thread or clear earlier history before retrying.";
                    over("failed", obj! { "message" => why, "codexErrorInfo" => "contextWindowExceeded" });
                }
                Some(Say::Fail(why)) => over("failed", obj! { "message" => why }),
                Some(Say::Text(s)) => {
                    for text in ["我先看看。".to_string(), s] {
                        tell("item/completed", item(obj! { "type" => "agentMessage", "text" => text }));
                    }
                    let usage = obj! { "last" => obj! { "totalTokens" => used }, "modelContextWindow" => window(CODEX_WINDOW) };
                    tell("thread/tokenUsage/updated", obj! { "tokenUsage" => usage });
                    over("completed", Value::Null);
                }
            }
        }
        "thread/archive" => {
            note(obj! { "op" => "archive", "thread" => id })?;
            reply(obj! {});
        }
        _ => return Ok(false),
    }
    Ok(true)
}

/// 真的 agy 一条消息只收这么多字节（连它自己包在外面的），多出来的从后面截掉，换成一句；不带压缩的设置时对话到了这么多 token 就自己压缩，
/// 每条只记得开头（1.6.1，docs/dev/review.md「测试」）
const AGY_TAKES: usize = 192_000;
const AGY_HOLDS: usize = 256_000;
/// 平时报的版本；acp 从 AGY_LATE_SINCE 起认 AGY_CLI_AUTO_COMPACT_OVERRIDE，cca 给评审的设成窗口的 AGY_OVERRIDE 成
const AGY_VERSION: &str = "1.6.1";
const AGY_LATE_SINCE: &str = "1.5.32";
const AGY_OVERRIDE: i64 = 80;
/// 平时报的窗口；agy 的里面有它回答用的
const AGY_WINDOW: usize = 1_048_576;
const AGY_REPLY: i64 = 65_536;
const CODEX_WINDOW: usize = 258_400;
/// 假的 agy 账号用得了的；头一个是它自己默认的
const AGY_MODELS: &[&str] =
    &["gemini-4-neon-medium", "gemini-4-neon-high", "gemini-4-neon-xhigh", "gemini-4-carbon-low", "gemini-4-carbon-high"];

/// agy 收到的：太长的后面没有了
fn taken(text: &str) -> String {
    let most = flag("review_takes").unwrap_or(AGY_TAKES);
    let (head, foot) = ("<USER_REQUEST>\n", "\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\n现在几点\n</ADDITIONAL_METADATA>");
    let total = head.len() + text.len() + foot.len();
    if total <= most {
        return text.into();
    }
    let mut end = (most - head.len()).min(text.len());
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n<truncated {} bytes>", &text[..end], total - head.len() - end)
}

/// 它来问的：写文件、打开网址
fn asked(text: &str) -> Option<Value> {
    let last = last(text);
    if last.contains("刚才那一步不许做") {
        return None;
    }
    if let Some(url) = arg(text, "WEB") {
        return Some(
            obj! { "name" => "read_url_content", "kind" => "fetch", "title" => format!("Read {url}"), "rawInput" => obj! { "Url" => url } },
        );
    }
    let input = obj! { "TargetFile" => "b.txt" };
    last.contains("ASK")
        .then(|| obj! { "name" => "write_to_file", "kind" => "edit", "title" => "Write b.txt", "rawInput" => input })
}

/// agy 的数据目录（launch-args 说的 --gemini_dir）放在这个环境变量里
const GEMINI_DIR: &str = "FAKE_GEMINI_DIR";

/// agy acp：读到头为止
pub fn acp() -> R<i32> {
    let send = |v: Value| print_flush(&dumps(&v));
    let mut lines = io::stdin().lock().lines();
    while let Some(Ok(line)) = lines.next() {
        let Ok(m) = json::parse(&line) else { continue };
        let (rid, p) = (m.get("id").cloned().unwrap_or(Value::Null), params(&m));
        let reply = |v: Value| send(obj! { "jsonrpc" => "2.0", "id" => rid.clone(), "result" => v });
        let refuse = |code: i64, why: String| {
            send(obj! { "jsonrpc" => "2.0", "id" => rid.clone(), "error" => obj! { "code" => code, "message" => why } })
        };
        let session = p.get("sessionId").and_then(|v| v.as_str()).unwrap_or_default().to_string();
        let update = |v: Value| {
            let p = obj! { "sessionId" => session.as_str(), "update" => v };
            send(obj! { "jsonrpc" => "2.0", "method" => "session/update", "params" => p });
        };
        let chunk = |text: &str| {
            update(obj! { "sessionUpdate" => "agent_message_chunk", "content" => obj! { "type" => "text", "text" => text } });
        };
        match m.get("method").and_then(|x| x.as_str()).unwrap_or("") {
            "initialize" => {
                let info = obj! { "name" => "Antigravity ACP Server", "version" => agy_version() };
                reply(obj! { "protocolVersion" => 1, "agentCapabilities" => obj! {}, "agentInfo" => info })
            }
            "session/resume" if is_set("review_lost") => refuse(-32002, format!("session not found: {session}")),
            way @ ("session/new" | "session/resume") => {
                let id = if way == "session/new" { uuid4() } else { session.clone() };
                note(
                    obj! { "op" => if way == "session/new" { "open" } else { "resume" }, "thread" => id.as_str(), "params" => p.clone() },
                )?;
                let have = AGY_MODELS.iter().map(|id| obj! { "modelId" => *id, "name" => *id }).collect();
                let models = obj! { "availableModels" => Value::List(have), "currentModelId" => AGY_MODELS[0] };
                reply(obj! { "sessionId" => id, "models" => models });
                update(obj! { "sessionUpdate" => "usage_update", "used" => 0, "size" => window(AGY_WINDOW) });
            }
            "session/set_model" => {
                let id = p.get("modelId").and_then(|v| v.as_str()).unwrap_or_default();
                if !AGY_MODELS.contains(&id) {
                    refuse(-32602, format!("unknown model: {id}"));
                    continue;
                }
                note(obj! { "op" => "model", "thread" => session.as_str(), "id" => id })?;
                reply(obj! {});
            }
            "session/prompt" => {
                let text = taken(&words(&p, "prompt"));
                note(obj! { "op" => "turn", "thread" => session.as_str(), "text" => text.as_str() })?;
                let room = agy_holds().min(window(AGY_WINDOW) - AGY_REPLY);
                if used(text.len()) > room {
                    // 这一条自己就放不下
                    note(obj! { "op" => "full" })?;
                    chunk("\n⚠ agent executor error: generating and executing: serializing trajectory: no messages fit within the context token budget\n");
                    reply(obj! { "stopReason" => "end_turn" });
                    continue;
                }
                let mut heard = format!("{}{text}\n", heard(&session));
                if used(heard.len()) > room {
                    note(obj! { "op" => "compact" })?;
                    let head: String = text.chars().take(300).collect();
                    let left = text.len() - head.len();
                    heard = format!("<CONTEXT_SUMMARY>\n{head}\n<truncated {left} bytes>\n</CONTEXT_SUMMARY>\n");
                }
                keep_heard(&session, &heard)?;
                update(obj! { "sessionUpdate" => "usage_update", "used" => used(heard.len()), "size" => window(AGY_WINDOW) });
                let is_cut = heard.lines().any(|l| l.starts_with("<truncated ") && l.ends_with(" bytes>"));
                if is_cut || heard.lines().last().is_some_and(|l| l.contains("后面还有")) {
                    chunk(if is_cut { "INPUT_CUT" } else { "OK" });
                    reply(obj! { "stopReason" => "end_turn" });
                    continue;
                }
                if let Some(call) = asked(&heard) {
                    let options = list![
                        obj! { "optionId" => "yes", "name" => "Allow", "kind" => "allow_once" },
                        obj! { "optionId" => "no", "name" => "Deny", "kind" => "reject_once" }
                    ];
                    let p = obj! { "sessionId" => session.as_str(), "toolCall" => call, "options" => options };
                    send(obj! { "jsonrpc" => "2.0", "id" => "ask-1", "method" => "session/request_permission", "params" => p });
                    let Some(Ok(a)) = lines.next() else { break };
                    let a = json::parse(&a).unwrap_or(Value::Null);
                    let a = a.path(&["result", "outcome"]).clone();
                    note(obj! { "op" => "permission", "answer" => a.clone() })?;
                    if a.get("optionId").and_then(|v| v.as_str()) != Some("yes") {
                        reply(obj! { "stopReason" => "end_turn" });
                        continue;
                    }
                }
                if packs(&session)? {
                    let log = "antigravity-cli/brain/{}/.system_generated/logs/transcript_full.jsonl".replace("{}", &session);
                    let step = obj! { "step_index" => 3, "source" => "SYSTEM", "type" => "CHECKPOINT", "status" => "DONE", "content" => "# Resuming from a compaction" };
                    logged(&join(&[&env_or(GEMINI_DIR, ""), &log]), step)?;
                }
                let title = arg(&heard, "RUN").unwrap_or_else(|| "Read".into());
                chunk("我先看看。");
                update(obj! { "sessionUpdate" => "tool_call", "toolCallId" => "1", "title" => title });
                match answer(&heard) {
                    None => {}
                    // 请求没成时 agy 这么说，照样算做完了
                    Some(Say::Fail(why)) => {
                        chunk(&format!("\n⚠ {why}\n"));
                        reply(obj! { "stopReason" => "end_turn" });
                    }
                    Some(Say::Text(s)) => {
                        let half = s.char_indices().nth(s.chars().count() / 2).map_or(0, |(i, _)| i);
                        chunk(&s[..half]);
                        chunk(&s[half..]);
                        reply(obj! { "stopReason" => "end_turn" });
                    }
                }
            }
            _ if !rid.is_null() => refuse(-32601, "Method not found".into()),
            _ => {}
        }
    }
    Ok(0)
}

/// 请的是哪种工具、哪个账号。a 是 `[程序, 工具, @账号, --, …]`，请 Claude 的没有工具那一项
fn picked(a: &[String]) -> Option<(&str, &str)> {
    match a.get(1)?.strip_prefix('@') {
        Some(key) => Some(("claude", key)),
        None => Some((a.get(1)?, a.get(2)?.strip_prefix('@')?)),
    }
}

/// cca 会给它的 TMPDIR：和 bash 一样问辅助程序（`launch-args` 的 `LAUNCH_TMPDIR`，bash 到最后才换上）；没给的（这里没有真的 Codex，
/// 它不认这一版能限制住）照副本旁边的 `t`（Codex 的工作目录是副本）
fn launch_tmpdir(a: &[String]) -> Option<String> {
    asked_tmpdir(a).or_else(|| {
        let cwd = getcwd().ok()?;
        cwd.ends_with("/work").then(|| join(&[&cwd[..cwd.len() - 5], "t"]))
    })
}

fn asked_tmpdir(a: &[String]) -> Option<String> {
    let (tool, key) = picked(a)?;
    let rest: Vec<&String> = a.iter().skip_while(|x| *x != "--").collect();
    let mut c = std::process::Command::new(env("CCA_HELPER")?);
    c.arg("launch-args").arg(key).args(rest).env("CCA_TOOL", tool).stdin(std::process::Stdio::null());
    if tool == "claude" {
        c.env("CCA_BIN", join(&[&dirname(&a[0]), tool])); // 核对它加载得了评审的 mod
    }
    let out = c.output().ok()?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    let said = format!("{text}{}", String::from_utf8_lossy(&out.stderr));
    if let Some(home) = said.split("--gemini_dir=").nth(1).and_then(|s| s.split(['\'', ')', '\n']).next()) {
        std::env::set_var(GEMINI_DIR, home);
    }
    let _ = note(obj! { "op" => "launch", "code" => out.status.code().unwrap_or(-1), "out" => said });
    let v = text.lines().find_map(|l| l.strip_prefix("LAUNCH_TMPDIR="))?;
    let v = v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')).map_or(v.to_string(), |v| v.replace("'\"'\"'", "'"));
    (!v.is_empty()).then_some(v)
}

/// Claude 账号的配置目录（bash 给它的 CLAUDE_CONFIG_DIR）
fn claude_dir(key: &str) -> String {
    let email = key.split_once('(').map_or(key, |(_, r)| r.trim_end_matches(')'));
    join(&[&env_or("CCA_HOME", ""), "accounts", &kit::sandbox::ident(email), "claude"])
}

/// 像 bash 那样（prepare_account；工具退出以后也有一次）链好共享的、同步账号的 .claude.json
fn synced(key: &str) -> R<()> {
    for sub in ["link", "sync"] {
        let mut c = std::process::Command::new(env_or("CCA_HELPER", ""));
        c.args([sub, key]).env("CCA_TOOL", "claude").stdin(std::process::Stdio::null());
        let out = c.output()?;
        if !out.status.success() {
            return fail(format!("{sub}：{}", String::from_utf8_lossy(&out.stderr)));
        }
    }
    Ok(())
}

pub fn run(a: &[String]) -> R<i32> {
    let claude = picked(a).filter(|(tool, _)| *tool == "claude").map(|(_, key)| key.to_string());
    if let Some(key) = &claude {
        synced(key)?;
    }
    if let Some(tmp) = launch_tmpdir(a) {
        std::env::set_var("TMPDIR", tmp);
    }
    let mut vars = json::Obj::new();
    for (k, v) in std::env::vars() {
        vars.insert(k, v);
    }
    let args: Vec<Value> = a.iter().skip(1).map(Value::from).collect();
    note(obj! { "op" => "start", "pid" => std::process::id(), "args" => Value::List(args), "cwd" => getcwd()?, "env" => vars })?;
    let refuse = join(&[&dir(), "review_refuse"]);
    if exists(&refuse) {
        let fail = obj! { "ev" => "fail", "message" => py::strip(&read_text(&refuse)?) };
        append_text(&env_or("CCA_EVENTS", ""), &format!("{}\n", dumps(&fail)))?;
        eprintln!("没让它启动");
        return Ok(1);
    }
    if let Some(key) = &claude {
        // 评审那头只认自己起的那个 cca 下面的进程：另起一个
        let mut c = std::process::Command::new(std::env::current_exe()?);
        c.arg("fake-review-claude").args(a.iter().skip(3)).env("CLAUDE_CONFIG_DIR", claude_dir(key));
        c.status()?;
        synced(key)?;
    } else if a.iter().any(|x| x == "acp") {
        acp()?;
    } else {
        for line in io::stdin().lock().lines() {
            let Ok(m) = json::parse(&line?) else { continue };
            let rid = m.get("id").cloned().unwrap_or(Value::Null);
            if m.get("method").and_then(|x| x.as_str()) == Some("initialize") {
                print_flush(&dumps(&obj! { "id" => rid, "result" => obj! { "userAgent" => "x" } }));
            } else if !codex(&m)? && !rid.is_null() {
                let e = obj! { "code" => -32601, "message" => "Method not found" };
                print_flush(&dumps(&obj! { "id" => rid, "error" => e }));
            }
        }
    }
    note(obj! { "op" => "exit" })?;
    Ok(0)
}

/// 真的 Claude Code 认不认事先记下的信任（2.1.353～2.1.355，docs/dev/review.md「测试」）：照它的文件夹自己那一条；里面没有 .git 时也照上面
/// 哪一层的，有 .git 的（项目的副本里总有）不照
fn trusted(projects: &Value, cwd: &str) -> bool {
    let on = |p: &str| projects.path(&[p, "hasTrustDialogAccepted"]).as_bool() == Some(true);
    let up = |p: &String| (p != "/").then(|| dirname(p));
    on(cwd) || !exists(&join(&[cwd, ".git"])) && std::iter::successors(up(&cwd.to_string()), up).any(|p| on(&p))
}

/// 读到按够了 n 下 Ctrl+C、或者终端关了才回（终端先设成原始模式：Ctrl+C 不变成信号）
fn until_ctrl_c(n: usize) {
    let (mut buf, mut left) = ([0u8; 64], n);
    while left > 0 {
        match io::stdin().read(&mut buf) {
            Ok(got) if got > 0 => left = left.saturating_sub(buf[..got].iter().filter(|b| **b == 3).count()),
            _ => return,
        }
    }
}

/// 评审的 mod（cli/src/cmd/review/reviewer/）那样：一句一句领（长轮询），说完了交回去，到叫它停为止
fn take_jobs(session: &str) -> R<()> {
    let sock = env_or("CCA_REVIEW_JOB", "");
    let post = |path: &str, v: Value| ask(&sock, "POST", path, &dumps(&v));
    let log = join(&[&env_or("CLAUDE_CONFIG_DIR", ""), "projects/-review", &format!("{session}.jsonl")]);
    loop {
        let got = post("/job", obj! { "session" => session, "transcript" => log.as_str(), "busy" => false });
        let Some(job) = got.strip_prefix("200 ").and_then(|s| json::parse(s).ok()) else {
            sleep(0.1);
            continue;
        };
        if job.path(&["stop"]).as_bool() == Some(true) {
            return Ok(());
        }
        let text = job["text"].as_str().unwrap_or_default().to_string();
        note(obj! { "op" => "turn", "thread" => session, "text" => text.as_str() })?;
        let done = |reason: &str, text: String, error: String| {
            let (usage, window) = (obj! { "model" => "claude-opus-5-6" }, flag("review_window").map(|n| n as i64));
            post(
                "/done",
                obj! {
                    "n" => job["n"].clone(), "reason" => reason, "text" => text, "error" => error, "usage" => usage,
                    "window" => window.map_or(Value::Null, Value::from)
                },
            )
        };
        if text.lines().last().is_some_and(|l| l.contains("后面还有")) {
            done("answer", "OK".into(), String::new());
            continue;
        }
        if packs(session)? {
            logged(&log, obj! { "type" => "system", "subtype" => "compact_boundary", "content" => "Conversation compacted" })?;
        }
        match answer(&text) {
            None => continue,
            Some(Say::Fail(why)) => done("error", String::new(), why),
            Some(Say::Text(s)) => done("answer", s, String::new()),
        };
    }
}

pub fn review_claude(a: &[String]) -> R<i32> {
    // SAFETY: termios 是纯数据，全 0 合法；tcgetattr / tcsetattr 只读写它和 fd 0 的终端设置
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(0, &mut t) == 0 {
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(0, libc::TCSANOW, &t);
        }
    }
    let (cwd, conf) = (getcwd()?, join(&[&env_or("CLAUDE_CONFIG_DIR", ""), ".claude.json"]));
    let mut j = load_json_or_empty(&conf)?;
    let projects = setdefault_obj(&mut j, "projects")?;
    if is_set("review_untrusted") || !trusted(projects, &cwd) {
        note(obj! { "op" => "untrusted", "cwd" => cwd.as_str() })?;
        print_flush(&format!(
            "\x1b[2J\x1b[H {cwd}\r\n\r\n Trust this folder?\r\n\r\n \u{276f} 1. Yes, I trust this folder\r\n   2. No, exit"
        ));
        until_ctrl_c(1);
        return Ok(1);
    }
    // 真的在它的文件夹那一条里另外记自己的东西
    let mine = setdefault_obj(projects, &cwd)?;
    set_item(mine, "allowedTools", list![])?;
    set_item(mine, "lastVersionBase", Value::from("2.1.355"))?;
    write_text(&conf, &dumps_indent2(&j))?;
    let resumed = a.iter().position(|x| x == "--resume").and_then(|i| a.get(i + 1)).cloned();
    let session = resumed.clone().unwrap_or_else(uuid4);
    if resumed.is_some() && is_set("review_resume_asks") {
        note(obj! { "op" => "asks_resume", "thread" => session.as_str() })?;
        // mod 已经领到了话，框还开着：这一句一直没说完
        let hello = obj! { "session" => session.as_str(), "transcript" => "", "busy" => false };
        ask(&env_or("CCA_REVIEW_JOB", ""), "POST", "/job", &dumps(&hello));
        print_flush("\x1b[2J\x1b[H Resume this conversation?\r\n\r\n \u{276f} 1. Resume\r\n   2. Start a new conversation");
        until_ctrl_c(1);
        return Ok(1);
    }
    note(obj! { "op" => if resumed.is_some() { "resume" } else { "open" }, "thread" => session.as_str() })?;
    std::thread::spawn(move || {
        if let Err(e) = take_jobs(&session) {
            let _ = note(obj! { "op" => "broken", "why" => e.0 });
        }
    });
    until_ctrl_c(2);
    Ok(0)
}

/// 一个请求一条连接：「状态码 内容」；连不上、断了是 closed
fn ask(sock: &str, method: &str, path: &str, body: &str) -> String {
    let go = || -> io::Result<String> {
        let mut s = UnixStream::connect(sock)?;
        let head = format!("{method} {path} HTTP/1.1\r\nhost: localhost\r\ncontent-length: {}\r\n\r\n", body.len());
        s.write_all(format!("{head}{body}").as_bytes())?;
        let (mut got, mut buf) = (Vec::new(), [0u8; 4096]);
        loop {
            if let Some(at) = got.windows(4).position(|w| w == b"\r\n\r\n") {
                let head = String::from_utf8_lossy(&got[..at]).to_lowercase();
                let n = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok());
                let end = at + 4 + n.unwrap_or(0);
                if got.len() >= end {
                    return Ok(format!("{} {}", head.split(' ').nth(1).unwrap_or("?"), String::from_utf8_lossy(&got[at + 4..end])));
                }
            }
            match s.read(&mut buf)? {
                0 => return Err(io::ErrorKind::UnexpectedEof.into()),
                n => got.extend_from_slice(&buf[..n]),
            }
        }
    };
    go().unwrap_or_else(|_| "closed".into())
}

/// 一次带着评审的 Codex 的会话（回归的假 codex 交过来的）：照 Codex 那样写 rollout、起那两个钩子（交进一句话时、一轮做完时），用户说的是
/// $CCA_T/review_codex 里的一句话。评完了、没评成，在 codex.log 里记一行「REVIEWED 会话的说明」（JSON：state、why、last、found……）
pub fn review_codex(_: &[String]) -> R<i32> {
    let (sock, cwd) = (env_or("CCA_REVIEW_SOCK", ""), getcwd()?);
    let id = std::path::Path::new(&sock).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let (meta, sid) = (join(&[&home_dir(), ".cca/review", &format!("{id}.json")]), uuid4());
    let name = format!("rollout-2026-12-27T10-00-00-{sid}.jsonl");
    let log = join(&[&env_or("CODEX_HOME", ""), "sessions/2026/12/27", &name]);
    std::fs::create_dir_all(dirname(&log))?;
    let row = |n: i64, ty: &str, v: Value| {
        let line = obj! { "timestamp" => format!("2026-12-27T10:00:{n:02}.000Z"), "type" => ty, "payload" => v };
        append_text(&log, &format!("{}\n", dumps(&line)))
    };
    let said = |role: &str, kind: &str, text: &str| {
        obj! { "type" => "message", "role" => role, "content" => list![obj! { "type" => kind, "text" => text }] }
    };
    let hook = |event: &str, more: (&str, Value)| {
        let v = obj! {
            "v" => 1, "op" => "hook", "tool" => "codex", "event" => event, "transcript" => log.as_str(), "model" => "gpt-6.3-astra",
            "done" => true, "shows" => true, more.0 => more.1
        };
        ask(&sock, "POST", "/ev", &dumps(&v))
    };
    let text = py::strip(&read_text(&join(&[&dir(), "review_codex"]))?).to_string();
    row(0, "session_meta", obj! { "id" => sid.as_str(), "cwd" => cwd.as_str(), "cli_version" => "0.179.0" })?;
    hook("prompt", ("prompt", Value::from(text.as_str())));
    row(1, "turn_context", obj! { "cwd" => cwd.as_str(), "model" => "gpt-6.3-astra" })?;
    row(2, "response_item", said("user", "input_text", &text))?;
    row(3, "response_item", said("assistant", "output_text", "做完了"))?;
    hook("stop", ("prompt", Value::Null));
    let until = std::time::Instant::now() + Duration::from_secs(60);
    let mut m = Value::Null;
    while std::time::Instant::now() < until {
        m = load_json_or_empty(&meta)?;
        if m["rounds"].as_i64().unwrap_or(0) > 0 || m["state"].as_str() == Some("failed") {
            break;
        }
        sleep(0.05);
    }
    append_text(&join(&[&dir(), "codex.log"]), &format!("REVIEWED {}\n", dumps(&m)))?;
    Ok(3)
}

pub fn review_mod(a: &[String]) -> R<i32> {
    let Some(sock) = a.first().cloned() else { return fail("用法：cca-test review-mod socket") };
    let mut waits = Vec::new();
    for line in io::stdin().lock().lines() {
        let line = line?;
        if line == "next" {
            let sock = sock.clone();
            waits.push(std::thread::spawn(move || print_flush(&format!("next {}", ask(&sock, "GET", "/next", "")))));
        } else if !line.is_empty() {
            print_flush(&format!("ev {}", ask(&sock, "POST", "/ev", &line)));
        }
    }
    for w in waits {
        let _ = w.join();
    }
    Ok(0)
}
