//! fake-agy 参数…：假的 agy（照 1.5.16 的行为），原来的 fake_agy.py（假 agy 用 exec -a "$CCA_T/fake_agy" 起它，回归按这个名字找进程）。
//! --gemini_dir=目录 换数据目录（写在子命令前面）。acp --login 在 antigravity-cli/log/acp-login-*.log 里说登录存成了文件：设了
//! AGY_CLI_FORCE_FILE_TOKEN_STORAGE（1 或 true）时说“…because AGY_CLI_FORCE_FILE_TOKEN_STORAGE is set”（$CCA_T/agy_noswitch：
//! 模拟不认这个开关的旧版本），不然设了 SSH_CONNECTION 时说“…because SSH session detected”（1.5.5 的做法；$CCA_T/agy_keychain：
//! 模拟 1.5.16 在钥匙串没锁时不再这样）；打印 Google 的登录网址（state 取 $CCA_T/agy_state）和问授权码的那一句（没有换行），从 stdin
//! 读一行：读到头说 login cancelled、退出码 1；授权码（或整个网址里的 code）以 good 开头算成功（不是就报错再问），token 写进
//! antigravity-cli/antigravity-oauth-token（id_token_email 取 CCA_ACCOUNT 里的邮箱，一次性的 $CCA_T/agy_login_as 模拟登错号，
//! $CCA_T/agy_noemail 时不写邮箱，档位取 $CCA_T/agy_tier），说 Logged in as 邮箱.；换 token 时的代理记进 agy.log。
//! 另一种登录 unified（1.5.28 起，照 1.6.0）：登录文件旁边有记号 …-unified-session 时只认 …-unified 那一份，没有时只认原来的；有它时
//! acp --login 不登（unified Google session is active…，那一份坏了时是 couldn't read saved credentials…，退出码 1），登好了把它和记号删掉。
//! 一次性的 $CCA_T/agy_relogin（内容是邮箱，空的用 CCA_ACCOUNT 里的）：这次会话里退出再登录成 unified 的（`relogin`）。
//! 不带 --gemini_dir 的 --version 打印版本：$CCA_T/agy_version 里写的，没有是 1.5.26。--log-file=文件（全局参数，写在子命令前面）换掉
//! 日志的位置。usage --output-format json 照 1.5.26 回额度（一行 JSON，和打印模式的 /usage 一样，额度在 command.data；按 token 里的
//! 邮箱取 $CCA_T/agy_usage/<邮箱>.json，没有就用一份默认的，重置时间按现在算），agy.log 里记 AGY-USAGE（有没有控制终端、自动更新关没关、
//! 工作目录、日志在哪）；出错时只在 stderr 上说一行 Error: …、退出码 1：没有 token 或者 $CCA_T/agy_usage_auth 时说要登录（Please sign in…，
//! 马上退出）；$CCA_T/agy_usage_net 也这样说，另在日志里写一句刷新 token 时网络出错；$CCA_T/agy_usage_error 的内容当原因。
//! $CCA_T/agy_version 比 1.5.22 旧时像没有这个子命令的版本（unexpected argument）；$CCA_T/agy_usage_url 像要人登录的旧做法（stderr 上
//! 打出登录网址、等 60 秒）；$CCA_T/agy_usage_hang 一直不回。
//! --prompt-interactive=题目是模型检测（cca agy fingerprint）的一道题：交给 fp.rs 的 `agy`（照 $CCA_T/fp_map 写对话记录、等 Ctrl+C）。
//! $CCA_T/agy_acp 在时 acp 真的说 ACP（并行评审的那一头，reviewer.rs），不当作一次会话；$CCA_T/ios_helper 在时是在 iPhone 上接着做登录的那一头（ios.rs）。
//! 其余（包括 cca 带着 --gemini_dir 传进来的 --version）当作一次会话：装机标识不是正好 36 个字符就重新生成（像真的），写共享的会话、历史、技能，
//! 设置用临时文件 + 改名保存；交互的会话（不是 --version、打印模式、子命令）像 agy 画状态栏（`statusline`：--settings 或者 settings.json
//! 里的 statusLine.command 用 sh -c 跑，stdin 是状态栏的 JSON，plan_tier 取 $CCA_T/agy_plan_tier；状态取 $CCA_T/agy_states，一行画一次；
//! 画完以后 $CCA_T/hold_after 在时会话一直开着），退出码 3

use super::codex::{regex, tag_of, PY_WS};
use super::*;
use kit::json::{Obj, Style};
use kit::list;
use std::io::BufRead;
use std::os::unix::fs::OpenOptionsExt;

/// 标记文件：不在是 None；在的话是去掉首尾空白的内容，空的算 Some("")（原来的 True）
fn mark(t: &str, name: &str) -> R<Option<String>> {
    let p = join(&[t, name]);
    if !exists(&p) {
        return Ok(None);
    }
    Ok(Some(py::strip(&read_text(&p)?).to_string()))
}

/// 现在用的登录文件（不一定在），是不是 unified 的
fn token_path(cli: &str) -> (String, bool) {
    let p = join(&[cli, "antigravity-oauth-token"]);
    if exists(&format!("{p}-unified-session")) {
        (format!("{p}-unified"), true)
    } else {
        (p, false)
    }
}

/// 登录的邮箱：CCA_ACCOUNT（别名(邮箱)）里的
fn account_email() -> R<String> {
    let acct = env_or("CCA_ACCOUNT", "");
    let re = regex(&format!("([^(){PY_WS}]+@[^(){PY_WS}]+)"))?;
    Ok(match re.captures(&acct) {
        Some(c) => c[1].trim_end_matches(')').to_string(),
        None => "someone@example.com".to_string(),
    })
}

/// 像 agy 存登录：只有自己能读写（600），临时文件 + 改名
fn write_token(p: &str, text: &str) -> R<()> {
    let tmp = format!("{p}.tmp");
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)
        .map_err(|e| Fail(os_text(&e, Some(&tmp))))?;
    f.write_all(text.as_bytes())?;
    drop(f);
    replace(&tmp, p)
}

/// 在会话里退出（原来的登录文件没了）再登录：unified 的那一份（样子照 1.6.0）和它的记号（空的）
fn relogin(cli: &str, email: &str) -> R<()> {
    let p = join(&[cli, "antigravity-oauth-token"]);
    if exists(&p) {
        remove(&p)?;
    }
    let token = obj! { "access_token" => "ya29.test", "token_type" => "Bearer", "refresh_token" => "1//test", "expiry" => "2026-11-12T12:00:00Z" };
    let j = obj! { "token" => token, "auth_method" => "consumer", "unified" => true, "id_token_email" => email, "tier_display_name" => "g1-ultra-tier" };
    write_token(&format!("{p}-unified"), &dumps(&j))?;
    write_token(&format!("{p}-unified-session"), "")
}

pub fn run(a: &[String]) -> R<i32> {
    let t = cca_t()?;
    let log = |s: &str| append_text(&join(&[&t, "agy.log"]), &format!("{s}\n"));
    let mut args: Vec<String> = a.to_vec();
    let (mut g, mut gd) = (join(&[&home_dir(), ".gemini"]), false);
    let mut log_file: Option<String> = None;
    while args.first().is_some_and(|x| ["--gemini_dir", "--gemini-dir", "--log-file"].iter().any(|f| x.starts_with(f))) {
        let x = args.remove(0);
        let v = match x.split_once('=') {
            Some((_, v)) => v.to_string(),
            None if !args.is_empty() => args.remove(0),
            None => continue,
        };
        if x.starts_with("--log-file") {
            log_file = Some(v);
        } else {
            gd = true;
            g = v;
        }
    }
    let cli = join(&[&g, "antigravity-cli"]);
    makedirs(&join(&[&cli, "log"]))?;
    let version = mark(&t, "agy_version")?.filter(|v| !v.is_empty()).unwrap_or_else(|| "1.5.26".to_string());
    if args.first().map(String::as_str) == Some("--version") && !gd {
        print(&version);
        return Ok(0);
    }
    if args.len() >= 2 && args[0] == "acp" && args[1] == "--login" {
        return login(&t, &g, &cli, &log);
    }
    if args.first().is_some_and(|x| x == "acp") && exists(&join(&[&t, "ios_helper"])) {
        return super::ios::acp(&g);
    }
    if args.first().is_some_and(|x| x == "acp") && exists(&join(&[&t, "agy_acp"])) {
        return super::reviewer::acp();
    }
    if args.first().map(String::as_str) == Some("usage") {
        if older(&version, "1.5.22") {
            // 没有这个子命令的版本：像 1.5.26 不认的词那样说（更早的版本到底怎么做说不准，cca 先问版本、不起它）
            err_out("Error: unexpected argument \"usage\".\nPrompts are read only from -p/--print, -i/--prompt-interactive, or stdin, so this argument would have been ignored.\n");
            return Ok(2);
        }
        return usage(&t, &g, &cli, log_file.as_deref(), &log);
    }
    // 模型检测（cca agy fingerprint）的一道题：交互的会话，题目经 --prompt-interactive= 给（fp.rs）
    if let Some(prompt) = args.iter().find_map(|x| x.strip_prefix("--prompt-interactive=")) {
        return super::fp::agy(&g, &args, prompt);
    }
    // 会话一直开着：回归里 touch $CCA_T/hold，删掉它会话才往下走、退出
    while exists(&join(&[&t, "hold"])) {
        sleep(0.1);
    }
    let acct = env_or("CCA_ACCOUNT", "x");
    let tag = tag_of(&acct);
    let iid = join(&[&cli, "installation_id"]);
    if !exists(&iid) || read_text(&iid)?.chars().count() != 36 {
        write_text(&iid, &uuid4())?;
    }
    let js = join(&[&cli, "jetski_state.pbtxt"]);
    let uuid = if exists(&js) {
        let re = regex(&format!(r#"(?m)^installation_uuid:[{PY_WS}]*"([^"]*)""#))?;
        re.captures(&read_text(&js)?).map(|c| c[1].to_string())
    } else {
        None
    };
    log(&format!("AGY-DEVICE {} {} @ {g}", read_text(&iid)?, uuid.as_deref().unwrap_or("-")))?;
    let conv = join(&[&cli, "conversations"]);
    makedirs(&conv)?;
    write_text(&join(&[&conv, &format!("from-{tag}.pb")]), &format!("conversation {tag}"))?;
    append_text(&join(&[&cli, "history.jsonl"]), &format!("{}\n", dumps(&obj! { "display" => format!("hi from {tag}") })))?;
    // 像 agy 保存设置：在原路径旁边写临时文件再改名（会把链接换成普通文件）
    let sp = join(&[&cli, "settings.json"]);
    let mut cur = load_json_or_empty(&sp)?;
    set_item(&mut cur, "lastWriter", Value::from(tag))?;
    write_text(&format!("{sp}.tmp"), &dumps(&cur))?;
    replace(&format!("{sp}.tmp"), &sp)?;
    let lc = join(&[&cli, "cache", "last_conversations.json"]);
    makedirs(&dirname(&lc))?;
    let mut j = load_json_or_empty(&lc)?;
    set_item(&mut j, &getcwd()?, Value::from(format!("conv-{tag}")))?;
    write_text(&lc, &dumps(&j))?;
    makedirs(&join(&[&g, "config", "skills", &format!("from-{tag}")]))?;
    // 像真的 agy（1.5.x）：config/ 里没有就建一个 0 字节的 mcp_config.json
    let mcp = join(&[&g, "config", "mcp_config.json"]);
    if !lexists(&mcp) {
        write_text(&mcp, "")?;
    }
    if let Some(email) = mark(&t, "agy_relogin")? {
        remove(&join(&[&t, "agy_relogin"]))?;
        relogin(&cli, &if email.is_empty() { account_email()? } else { email })?;
    }
    statusline(&t, &cli, &args, &log)?;
    // 画完状态栏以后会话还开着：回归里 touch $CCA_T/hold_after（查会话开着时记下的），删掉它才往下走、退出
    while exists(&join(&[&t, "hold_after"])) {
        sleep(0.1);
    }
    if let Some(conv) = mark(&t, "agy_cost")?.filter(|c| !c.is_empty()) {
        reply(&t, &cli, &conv, args.first().is_some_and(|a| a == "acp"))?;
    }
    Ok(3)
}

/// 像 agy 画状态栏：交互的会话（不是 --version、打印模式、帮助、子命令）里，--settings（两种写法，最后一个算）里的 statusLine，
/// 没有就用数据目录 settings.json 里的；它的 command（enabled 不是 false）用 sh -c 跑（开头的 ~ 换成 HOME，像 agy），stdin 是
/// 1.5.18 给的那种 JSON（email 取 token 里的 id_token_email；plan_tier 取 $CCA_T/agy_plan_tier，conversation_title 取 $CCA_T/agy_title，
/// 没有这个文件就不给）。状态变了 agy 就画一次：$CCA_T/agy_states 一行画一次（「状态 [ask] [task] [sub] [queued]」：ask 是
/// tool_confirmation_pending 为 true，task 是 task_count 1，sub 是 subagents 里有一个在跑的，queued 是 pending_input_count 1），
/// 没有这个文件画一次 idle；一行里还可以写 conv=会话 id（conversation_id）、usd=这个会话的合计（cost.total_usd：agy 照标价估的，cca 不用）、
/// reply（画以前往这个会话的库里加一次回复，同 `reply`；reply=old 是一小时以前的那一次：续接的会话以前的）、question=问题（画以前往这个
/// 会话的库里加一步等你答的问题：同 `ask_step`；问题里不能有空格）、answered（画以前把等你答的都答了）、ctx=百分比/窗口
/// （context_window 的 used_percentage、context_window_size，current_usage 不是 null；不写时是 1.5.21 刚开始的样子：窗口 1048576、
/// 用了 0、current_usage 是 null）、quota=桶:剩余比例[,桶:剩余比例]（quota 的 remaining_fraction）、model=模型（model 的 id、display_name）。
/// agy.log 里记 AGY-STATUSLINE-CMD 命令（一次），每画一次记 AGY-STATUSLINE rc=退出码 out=输出（换行写成 \n）
fn statusline(t: &str, cli: &str, args: &[String], log: &dyn Fn(&str) -> R<()>) -> R<()> {
    const ONE_SHOT: &[&str] = &["--version", "-p", "--print", "--prompt", "--help", "-h"];
    const SUBCOMMANDS: &[&str] =
        &["acp", "agent", "agents", "changelog", "help", "install", "mcp", "mic-serve", "models", "plugin", "plugins", "update"];
    if args.iter().any(|a| ONE_SHOT.contains(&a.split('=').next().unwrap_or_default()))
        || args.first().is_some_and(|a| SUBCOMMANDS.contains(&a.as_str()))
    {
        return Ok(());
    }
    let mut given = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--settings" {
            given = it.next().cloned();
        } else if let Some(v) = a.strip_prefix("--settings=") {
            given = Some(v.to_string());
        }
    }
    let given = match given {
        Some(s) => json::parse(&s).or_else(|_| fail("agy: --settings 不是 JSON"))?,
        None => Value::Null,
    };
    let saved = load_json_or_empty(&join(&[cli, "settings.json"]))?;
    let line = [&given, &saved].into_iter().find_map(|s| s.as_obj().and_then(|o| o.get("statusLine")).filter(|l| !l.is_null()));
    let Some(line) = line.and_then(Value::as_obj) else { return Ok(()) };
    if line.get("enabled").and_then(Value::as_bool) == Some(false) {
        return Ok(());
    }
    let Some(cmd) = line.get("command").and_then(Value::as_str).filter(|c| !c.trim().is_empty()) else { return Ok(()) };
    let cmd = match cmd.strip_prefix('~') {
        Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("{}{rest}", home_dir()),
        _ => cmd.to_string(),
    };
    let token = load_json_or_empty(&token_path(cli).0)?;
    let (tier, title) = (mark(t, "agy_plan_tier")?, mark(t, "agy_title")?);
    let states = mark(t, "agy_states")?.unwrap_or_else(|| "idle".to_string());
    log(&format!("AGY-STATUSLINE-CMD {cmd}"))?;
    for line in states.lines().filter(|l| !l.trim().is_empty()) {
        let mut words = line.split_whitespace();
        let state = words.next().unwrap_or("idle");
        let flags: Vec<&str> = words.collect();
        let ask = flags.contains(&"ask");
        let mut p = obj! { "cwd" => getcwd()?, "session_id" => "", "version" => "1.5.18", "product" => "antigravity", "agent_state" => state, "tool_confirmation_pending" => ask, "terminal_width" => 100 };
        let fresh = r#"{"total_input_tokens": 0, "total_output_tokens": 0, "context_window_size": 1048576, "used_percentage": 0, "remaining_percentage": 100, "current_usage": null}"#;
        set_item(&mut p, "context_window", json::parse(fresh).or_else(|_| fail("agy: context_window"))?)?;
        if flags.contains(&"task") {
            set_item(&mut p, "task_count", Value::from(1))?;
        }
        if flags.contains(&"queued") {
            set_item(&mut p, "pending_input_count", Value::from(1))?;
        }
        if flags.contains(&"sub") {
            let sub = json::parse(r#"[{"name": "helper", "role": "research", "status": "running"}]"#)
                .or_else(|_| fail("agy: subagents"))?;
            set_item(&mut p, "subagents", sub)?;
        }
        let mut conv = None;
        for f in &flags {
            if let Some(id) = f.strip_prefix("conv=") {
                set_item(&mut p, "conversation_id", Value::from(id))?;
                conv = Some(id.to_string());
            } else if let Some(u) = f.strip_prefix("usd=") {
                let usd: f64 = u.parse().map_err(|_| Fail(format!("agy: usd={u} 不是数")))?;
                set_item(&mut p, "cost", obj! { "total_usd" => usd })?;
            } else if let Some(c) = f.strip_prefix("ctx=") {
                let bad = || Fail(format!("agy: ctx={c}（写成 百分比/窗口）"));
                let (pct, size) = c.split_once('/').ok_or_else(bad)?;
                let (pct, size): (f64, i64) = (pct.parse().map_err(|_| bad())?, size.parse().map_err(|_| bad())?);
                let used = (pct * size as f64 / 100.0).round() as i64;
                let usage = obj! { "input_tokens" => 2, "output_tokens" => 0, "cache_creation_input_tokens" => 0, "cache_read_input_tokens" => used - 2 };
                let cw = obj! { "total_input_tokens" => used, "total_output_tokens" => 0, "context_window_size" => size, "used_percentage" => pct, "remaining_percentage" => 100.0 - pct, "current_usage" => usage };
                set_item(&mut p, "context_window", cw)?;
            } else if let Some(q) = f.strip_prefix("quota=") {
                let mut quota = obj! {};
                for b in q.split(',') {
                    let bad = || Fail(format!("agy: quota={q}（写成 桶:剩余比例,…）"));
                    let (id, left) = b.split_once(':').ok_or_else(bad)?;
                    let left: f64 = left.parse().map_err(|_| bad())?;
                    let bucket =
                        obj! { "remaining_fraction" => left, "reset_time" => utc_after(72.0), "reset_in_seconds" => 259200 };
                    set_item(&mut quota, id, bucket)?;
                }
                set_item(&mut p, "quota", quota)?;
            } else if let Some(m) = f.strip_prefix("model=") {
                set_item(&mut p, "model", obj! { "id" => m, "display_name" => m })?;
            }
        }
        for f in flags.iter().filter(|f| **f == "reply" || **f == "reply=old") {
            let Some(conv) = &conv else { return fail("agy: reply 要和 conv= 写在同一行") };
            let ago = if *f == "reply=old" { 3600 } else { 0 };
            reply_at(t, cli, conv, false, ago)?;
        }
        for f in flags.iter().filter(|f| f.starts_with("question=") || **f == "answered") {
            let Some(conv) = &conv else { return fail("agy: question=、answered 要和 conv= 写在同一行") };
            ask_step(cli, conv, f.strip_prefix("question="))?;
        }
        if let Some(e) = token.as_obj().and_then(|o| o.get("id_token_email")) {
            set_item(&mut p, "email", e.clone())?;
        }
        if let Some(tier) = &tier {
            set_item(&mut p, "plan_tier", Value::from(tier.as_str()))?;
        }
        if let Some(title) = &title {
            set_item(&mut p, "conversation_title", Value::from(title.as_str()))?;
        }
        let d = run_capture(&["sh".to_string(), "-c".to_string(), cmd.clone()], Some(dumps(&p).as_bytes()), Some((5.0, "5")))?;
        log(&format!("AGY-STATUSLINE rc={} out={}", d.code, d.stdout.replace('\n', "\\n")))?;
    }
    Ok(())
}

/// 像 agy 1.5.30 问你问题（ask_question）：往会话库里加一步（step_type 132 GENERIC、status 9 WAITING，metadata 的 4 是这次工具调用
/// {1 调用编号, 2 工具名, 3 参数的 JSON}：字段号照 cli/src/cmd/cost/agy.rs 的 `waiting_question`）；question 是 None 时把等着的都答了
/// （status 换成 3 DONE）。用系统的 sqlite3
fn ask_step(cli: &str, conv: &str, question: Option<&str>) -> R<()> {
    let db = join(&[cli, "conversations", &format!("{conv}.db")]);
    let sql = match question {
        None => "update steps set status = 3 where status = 9;\n".to_string(),
        Some(q) => {
            let args = format!(r#"{{"questions": [{{"question": {}, "options": ["好", "不好"]}}]}}"#, dumps(&Value::from(q)));
            let (mut at, mut call, mut step) = (Vec::new(), Vec::new(), Vec::new());
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
            pb_int(1, now, &mut at);
            pb_bytes(1, format!("call-{}", std::process::id()).as_bytes(), &mut call);
            pb_bytes(2, b"ask_question", &mut call);
            pb_bytes(3, args.as_bytes(), &mut call);
            pb_bytes(1, &at, &mut step);
            pb_bytes(4, &call, &mut step);
            let hex = step.iter().map(|x| format!("{x:02X}")).collect::<String>();
            format!(
                "create table if not exists steps (idx integer primary key, step_type integer not null default 0, status integer not null default 0, metadata blob);\n\
                 insert into steps (step_type, status, metadata) values (132, 9, X'{hex}');\n"
            )
        }
    };
    let mut child = std::process::Command::new("sqlite3")
        .arg(&db)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()?;
    child.stdin.take().expect("piped").write_all(sql.as_bytes())?;
    if !child.wait()?.success() {
        return fail(format!("sqlite3 写不了 {db}"));
    }
    Ok(())
}

fn pb_vint(mut x: u64, out: &mut Vec<u8>) {
    loop {
        let b = (x & 0x7f) as u8;
        x >>= 7;
        if x == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn pb_int(n: u64, x: u64, out: &mut Vec<u8>) {
    pb_vint(n << 3, out);
    pb_vint(x, out);
}

fn pb_bytes(n: u64, b: &[u8], out: &mut Vec<u8>) {
    pb_vint((n << 3) | 2, out);
    pb_vint(b.len() as u64, out);
    out.extend_from_slice(b);
}

/// 折合金额（$CCA_T/agy_cost 的内容是会话 id）：像 agy 1.5.16，在这次运行的日志（cli-<本地时间>.log；acp 起的是
/// acp-server-<本地时间>-<进程号>.log）里写下用的会话（Created conversation 那一句；$CCA_T/agy_log 是 none 时不写：同一秒起的几个 agy
/// 共用一份日志、互相盖掉了，是 fwd 时只写发消息时说的 Forwarding user message to conversation），往共享的会话库
/// （conversations/<会话 id>.db，SQLite：用系统的 sqlite3 写）里加一次 Gemini 4 Neon 的回复（`reply_into`）。protobuf 的字段号、
/// 日志里的那几句照 cli/src/cmd/cost/agy.rs
pub(super) fn reply(t: &str, cli: &str, conv: &str, acp: bool) -> R<()> {
    reply_at(t, cli, conv, acp, 0)
}

/// `reply`，回复的时间是 ago 秒以前（状态栏的 reply=old：续接的会话这次运行以前的回复）
fn reply_at(t: &str, cli: &str, conv: &str, acp: bool, ago: u64) -> R<()> {
    let name =
        if acp { format!("acp-server-{}-{}.log", local_stamp(), std::process::id()) } else { format!("cli-{}.log", local_stamp()) };
    let said = match mark(t, "agy_log")?.as_deref() {
        None => Some(format!(
            "I1125 10:00:00.000000 1 server.go:1269] Created conversation {conv} (backend=BACKEND_TYPE_UNSPECIFIED)\n"
        )),
        Some("fwd") => {
            Some(format!("I1125 10:00:01.000000 1 conversation_manager.go:1080] Forwarding user message to conversation {conv}\n"))
        }
        Some("none") => None,
        Some(other) => return fail(format!("agy: agy_log={other}（认 none、fwd）")),
    };
    if let Some(line) = said {
        append_text(&join(&[cli, "log", &name]), &line)?;
    }
    reply_into(&join(&[cli, "conversations", &format!("{conv}.db")]), ASKED, ago)
}

/// 选的模型在界面上的名字（会话库里每次请求记着的那一个）：不另说时是它，和服务器报的 gemini-4-neon 对得上
const ASKED: &str = "Gemini Neon (High)";

/// 往会话库 db 里加一次 Gemini 4 Neon 的回复，时间是 ago 秒以前：gen_metadata 一行（模型编号 1532、服务器报的名字 gemini-4-neon、
/// 选的模型在界面上的名字 asked：cca 的「实际模型」拿这两个名字对），steps 两行（用户输入的那一步没有用量；回复的那一步 100 万输入、
/// 10 万输出、2 万缓存读：按 3 / 15 / 0.15 美元每百万折合 4.503 美元）。回复 id 每次不一样（带着纳秒）
fn reply_into(db: &str, asked: &str, ago: u64) -> R<()> {
    let (fint, fbytes) = (pb_int, pb_bytes);
    let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02X}")).collect::<String>();
    let clock = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default();
    let now = clock.as_secs() - ago;
    let rid = format!("rid{}x{}", std::process::id(), clock.as_nanos());
    let mut usage = Vec::new();
    fint(1, 1532, &mut usage);
    fint(2, 1_000_000, &mut usage);
    fint(3, 100_000, &mut usage);
    fint(5, 20_000, &mut usage);
    fint(6, 24, &mut usage);
    fbytes(7, rid.as_bytes(), &mut usage);
    let (mut at, mut user, mut step) = (Vec::new(), Vec::new(), Vec::new());
    fint(1, now, &mut at);
    fbytes(1, &at, &mut user); // 用户输入的那一步：没有用量
    fbytes(1, &at, &mut step);
    fbytes(9, &usage, &mut step);
    fint(11, 1532, &mut step);
    let (mut inner, mut gen) = (Vec::new(), Vec::new());
    fbytes(4, &usage, &mut inner);
    fbytes(19, b"gemini-4-neon", &mut inner);
    fbytes(21, asked.as_bytes(), &mut inner);
    fbytes(1, &inner, &mut gen);
    let sql = format!(
        "create table if not exists steps (idx integer primary key, step_type integer not null default 0, status integer not null default 0, metadata blob);\n\
         create table if not exists gen_metadata (idx integer primary key, data blob, size integer not null default 0);\n\
         insert into gen_metadata (data) values (X'{}');\n\
         insert into steps (step_type, status, metadata) values (14, 3, X'{}');\n\
         insert into steps (step_type, status, metadata) values (15, 3, X'{}');\n",
        hex(&gen),
        hex(&user),
        hex(&step)
    );
    let mut child = std::process::Command::new("sqlite3")
        .arg(db)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()?;
    child.stdin.take().expect("piped").write_all(sql.as_bytes())?;
    if !child.wait()?.success() {
        return fail(format!("sqlite3 写不了 {db}"));
    }
    Ok(())
}

/// agy-reply 会话库目录 会话 id [选的模型 [几秒以前]]：不起 agy，直接往 目录/<会话 id>.db 里加一次回复（`reply_into`，不写日志）。
/// 回归拿它扮认不出账号的请求：Antigravity App 里的（~/.gemini/antigravity/conversations）、没经 cca 起的 agy 的（哪次运行的日志里都
/// 没有这个会话：cca 等 10 分钟（AGY_DEFER）还对不上才当成认不出账号的，所以回复的时间要写成那以前）。选的模型不写是
/// Gemini Neon (High)，几秒以前不写是现在
pub fn reply_cmd(a: &[String]) -> R<i32> {
    let usage = "agy-reply 会话库目录 会话 id [选的模型 [几秒以前]]";
    let [dir, conv, rest @ ..] = a else { return fail(usage) };
    let ago = match rest.get(1).map(|s| s.parse::<u64>()) {
        None => 0,
        Some(Ok(n)) => n,
        Some(Err(_)) => return fail(usage),
    };
    makedirs(dir)?;
    reply_into(&join(&[dir, &format!("{conv}.db")]), rest.first().map_or(ASKED, String::as_str), ago)?;
    Ok(0)
}

fn login(t: &str, g: &str, cli: &str, log: &dyn Fn(&str) -> R<()>) -> R<i32> {
    let name = format!("acp-login-{}-{}.log", local_stamp(), std::process::id());
    let mut text = String::from("I1124 11:01:12.000000 1 main.go:1] agy 1.5.16\n");
    let forced = matches!(py::strip(&env_or("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "")).to_lowercase().as_str(), "1" | "true");
    if forced && mark(t, "agy_noswitch")?.is_none() {
        text.push_str(
            "I1124 11:01:12.000001 1 composite_token_storage.go:207] Using file-based token storage because AGY_CLI_FORCE_FILE_TOKEN_STORAGE is set\n",
        );
    } else if env("SSH_CONNECTION").is_some_and(|s| !s.is_empty()) && mark(t, "agy_keychain")?.is_none() {
        text.push_str(
            "I1124 11:01:12.000001 1 composite_token_storage.go:125] Using file-based token storage because SSH session detected\n",
        );
    }
    write_text(&join(&[cli, "log", &name]), &text)?;
    let (p, unified) = token_path(cli);
    if unified && exists(&p) {
        print_flush(match json::parse(&read_text(&p)?) {
            Ok(_) => "\nunified Google session is active; run 'agy login' to sign in again",
            Err(_) => "\ncouldn't read saved credentials: failed to unmarshal token: unexpected end of JSON input",
        });
        return Ok(1);
    }
    let state = mark(t, "agy_state")?.filter(|s| !s.is_empty()).unwrap_or_else(|| "st-agy".to_string());
    let q = [
        ("access_type", "offline"),
        ("client_id", "000000000000-test.apps.googleusercontent.com"),
        ("code_challenge", "chal-test"),
        ("code_challenge_method", "S256"),
        ("prompt", "consent"),
        ("redirect_uri", "https://antigravity.google/oauth-callback"),
        ("response_type", "code"),
        ("scope", "openid email profile"),
        ("state", state.as_str()),
    ];
    print_flush(&format!(
        "Open this link in a browser to log in with Google:\n\nhttps://accounts.google.com/o/oauth2/auth?{}\n",
        urlencode(&q)
    ));
    // 邮箱助手：Google 在登录页上要了验证码（$CCA_T/mail_send 在时），等 cca 把它放进剪贴板，agy.log 里记 MAIL-CODE copied | timeout
    match mail_code_wait(t)? {
        Some(true) => log("MAIL-CODE copied")?,
        Some(false) => {
            log("MAIL-CODE timeout")?;
            print_flush("Error: verification code never arrived");
            return Ok(1);
        }
        None => {}
    }
    let stdin = io::stdin();
    let mut input = stdin.lock();
    loop {
        write_out("Then paste the authorization code, or the full URL of the page you land on, and press Enter: ");
        flush();
        let mut buf = Vec::new();
        if input.read_until(b'\n', &mut buf)? == 0 {
            print_flush("\nlogin cancelled");
            return Ok(1);
        }
        let line = String::from_utf8_lossy(&buf).into_owned();
        let mut code = py::strip(&line).to_string();
        if code.starts_with("http") {
            let qq = parse_qsl(&urlsplit(&code)?.query);
            if qs_get(&qq, "state") != Some(state.as_str()) {
                print_flush("Error: state mismatch");
                return Ok(1);
            }
            code = qs_get(&qq, "code").unwrap_or_default().to_string();
        }
        log(&format!(
            "AGY-EXCHANGE code={code} https_proxy={} HTTPS_PROXY={}",
            env_or("https_proxy", "unset"),
            env_or("HTTPS_PROXY", "unset")
        ))?;
        if code.starts_with("good") {
            break;
        }
        print_flush("Error: failed to exchange the authorization code: invalid_grant");
    }
    let mut email = account_email()?;
    let alt = join(&[t, "agy_login_as"]);
    if exists(&alt) {
        email = py::strip(&read_text(&alt)?).to_string();
        remove(&alt)?;
    }
    let mut tok = Obj::new();
    tok.insert("access_token", "ya29.test");
    tok.insert("token_type", "Bearer");
    tok.insert("refresh_token", "1//test");
    tok.insert("expiry", "2026-11-12T12:00:00Z");
    if mark(t, "agy_noemail")?.is_none() {
        tok.insert("id_token_email", email.as_str());
    }
    tok.insert("user_tier", mark(t, "agy_tier")?.filter(|s| !s.is_empty()).unwrap_or_else(|| "g1-pro-tier".to_string()));
    let p = join(&[cli, "antigravity-oauth-token"]);
    write_token(&p, &dumps(&Value::Obj(tok)))?;
    for x in [format!("{p}-unified"), format!("{p}-unified-session")] {
        if exists(&x) {
            remove(&x)?;
        }
    }
    log(&format!("AGY-LOGIN {email} @ {g}"))?;
    print_flush(&format!("Logged in as {email}."));
    Ok(0)
}

/// 打印模式的一行回答（`json.dumps(j, separators=(',', ':'))`）
fn answer(status: &str, error: &str, command: Option<Value>, response: &str, cid: &str) {
    let mut j = Obj::new();
    j.insert("conversation_id", cid);
    j.insert("status", status);
    j.insert("response", response);
    j.insert("error", error);
    j.insert("duration_seconds", 0.4);
    j.insert("num_turns", 0);
    j.insert(
        "usage",
        obj! { "input_tokens" => 0, "output_tokens" => 0, "thinking_tokens" => 0, "cache_read_tokens" => 0, "total_tokens" => 0 },
    );
    if let Some(command) = command {
        j.insert("command", command);
    }
    j.insert("finished_reason", if status == "ERROR" { "error" } else { "stop" });
    print_flush(&json::dumps(&Value::Obj(j), &Style { compact: true, ..Style::default() }));
}

/// `time.strftime('%Y-%m-%dT%H:%M:%SZ', time.gmtime(time.time() + hours * 3600))`
fn utc_after(hours: f64) -> String {
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64());
    let d = kit::plist::date_from_unix((now + hours * 3600.0).floor() as i64);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z", d.year, d.month, d.day, d.hour, d.minute, d.second)
}

fn err_out(text: &str) {
    let mut err = io::stderr();
    let _ = err.write_all(text.as_bytes());
    let _ = err.flush();
}

/// 版本号 a 比 b 旧（按数一段一段比；认不出的段当 0）
fn older(a: &str, b: &str) -> bool {
    let parts = |v: &str| v.trim().split('.').map(|p| p.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    parts(a) < parts(b)
}

/// `usage --output-format json`（1.5.22 起的子命令，照 1.5.26）：让 agy 自己查额度，不开会话。日志写进 --log-file 指的文件
/// （没有时是数据目录的 antigravity-cli/log/ 下）；出错时只在 stderr 上说一行 Error: …、退出码 1，stdout 什么都没有
fn usage(t: &str, g: &str, cli: &str, log_file: Option<&str>, log: &dyn Fn(&str) -> R<()>) -> R<i32> {
    // 有没有控制终端：/dev/tty 打不打得开
    let tty = if std::fs::OpenOptions::new().read(true).write(true).open("/dev/tty").is_ok() { "yes" } else { "no" };
    let logp = log_file.map(str::to_string).unwrap_or_else(|| join(&[cli, "log", "cli-usage.log"]));
    log(&format!(
        "AGY-USAGE tty={tty} auto_update={} cwd={} log={logp} @ {g}",
        env_or("AGY_CLI_DISABLE_AUTO_UPDATE", "unset"),
        getcwd()?
    ))?;
    append_text(&logp, "I1208 00:00:00.000000       1 common.go:196] Launching CLI mode\n")?;
    let tokp = token_path(cli).0;
    while mark(t, "agy_usage_hang")?.is_some() {
        sleep(0.1);
    }
    if mark(t, "agy_usage_url")?.is_some() {
        // 要人登录的旧做法（打印模式的 /usage 这样）：打出登录网址、等 60 秒
        err_out("Authentication required. Please visit the URL to log in:\n  https://accounts.google.com/o/oauth2/auth?access_type=offline&state=st-usage\n");
        sleep(60.0);
        err_out("Error: timed out waiting for authentication\n");
        return Ok(1);
    }
    let net = mark(t, "agy_usage_net")?.is_some();
    if !exists(&tokp) || net || mark(t, "agy_usage_auth")?.is_some() {
        if net {
            append_text(
                &logp,
                "W1208 00:00:00.000000     251 browser.go:256] token refresh failed due to network error: Post \"https://oauth2.googleapis.com/token\": proxyconnect tcp: dial tcp 127.0.0.1:9: connect: connection refused\n",
            )?;
        }
        err_out("Error: Please sign in to view account usage. Launch the CLI without arguments to sign in.\n");
        return Ok(1);
    }
    if let Some(bad) = mark(t, "agy_usage_error")? {
        err_out(&format!("Error: {}\n", if bad.is_empty() { "quota backend is unavailable" } else { &bad }));
        return Ok(1);
    }
    let token = load_json(&tokp)?;
    let email = get(&token, "id_token_email")?.map(py_str).unwrap_or_default();
    log(&format!("AGY-USAGE-AS {email} https_proxy={}", env_or("https_proxy", "unset")))?;
    let p = join(&[t, "agy_usage", &format!("{email}.json")]);
    let data = if exists(&p) {
        load_json(&p)?
    } else {
        let bucket = |id: &str, name: &str, window: &str, left: f64, hours: f64| {
            obj! { "id" => id, "name" => name, "window" => window, "remaining_fraction" => left, "reset_time" => utc_after(hours) }
        };
        obj! {
            "description" => "Quota for Antigravity models",
            "groups" => list![
                obj! { "name" => "Gemini Pro", "buckets" => list![
                    bucket("gemini-pro-5h", "Five Hour Limit Remaining", "5h", 0.87, 2.5),
                    bucket("gemini-pro-week", "Weekly Limit Remaining", "weekly", 0.25, 80.0),
                ] },
                obj! { "name" => "Claude", "description" => "Claude and GPT-OSS models", "buckets" => list![
                    bucket("claude-5h", "Five Hour Limit Remaining", "5h", 0.05, 1.2),
                ] },
                obj! { "name" => "Gemini Flash", "buckets" => list![obj! { "id" => "flash", "name" => "Gemini Flash", "disabled" => true }] },
            ],
        }
    };
    answer("SUCCESS", "", Some(obj! { "name" => "usage", "data" => data }), "", &uuid4());
    Ok(0)
}
