//! Codex 和 agy 的登录身份、codex 的探测和 app-server（`agy_claims` 到 `codex_fix_rollouts`）：reset-consume、login-flow。
//!
//! 这一块都移植了：登录身份（`agy_claims`、`codex_claims`）、ChatGPT 套餐的叫法和档位、`codex_probe`、app-server 的
//! JSON-RPC（`Rpc`：查用量、重置额度、登录）、`codex_fix_rollouts`。Claude 查用量也是“起一个子进程、一行一行读它的回答”，
//! 用的是这里的 `Piped`。

use super::accounts::toml_str;
use super::keyshare::is_num;
use super::login::fill::Filler;
use super::settings::{read_toml_config, ConfigReadError, CODEX_VALUES};
use super::usage::{capitalize, div_small, float_arg, hashable, py_max, type_error};
use super::{arg, arity, Cmd};
use crate::core::base::{str_or_empty, CCA_HOME, EMAIL_RE, SELF_PATH};
use crate::core::model::{acct_id, adir, cdir, is_api};
use crate::core::tool::{agy_token, codex, CODEX_CLIENT, CODEX_FLAGS};
use crate::py::base64::urlsafe_b64decode;
use crate::py::fs::{self, load_quiet, save_json};
use crate::py::json;
use crate::py::num::floordiv;
use crate::py::obj::{str_list, Dict, V};
use crate::py::path;
use crate::py::proc::{self, env_or_empty, Cmd as Proc, In, Out, ProcError};
use crate::py::rand::uuid4;
use crate::py::text;
use crate::py::time::{monotonic, sleep, time};
use crate::py::{die, exit, Fail, R};
use crate::{dict, err, out, re};
use std::os::unix::fs::MetadataExt;
use std::rc::Rc;

/// 这个模块移植好的子命令
pub const CMDS: &[Cmd] = &[Cmd::all("reset-consume", cmd_reset_consume), Cmd::all("login-flow", cmd_login_flow)];

// --- Codex：登录身份、app-server（登录、查用量）、会话库里的路径 ----------------------------------------------

/// agy 账号登录的身份：`agy_login_of` 认出的邮箱，和套餐——1.5 的 token 里没有 user_tier 了，先用 cca 的状态栏命令上次记下的
/// （`agy_plan_seen`：叫法，邮箱要对得上），没有再用 token 里写着的。没登录、读不了都返回 {}；登录了是 {'email', 'tier'}
pub fn agy_claims(key: &str) -> Dict {
    let Some((email, plan)) = agy_login_of(&cdir(key), &adir(key)) else { return Dict::new() };
    let tier = match super::agy::agy_plan_seen(key, &email) {
        seen if !seen.is_empty() => V::from(seen),
        _ => plan.map_or_else(|| V::from(""), V::Str),
    };
    dict! { "email" => &email, "tier" => tier }
}

/// 数据目录（gemini）里 agy 现在用的登录（`agy_token`，JSON）是谁的：id_token_email，和里面写着的套餐（user_tier；unified 的是登录时写的
/// tier_display_name，刷新以后写回的就没有了）。只读这几项，不碰 access / refresh token，也不保存、不转发。文件在、读不出邮箱时（格式和
/// 1.5.5 的不一样了）用 cca 登录时记在账号目录（dir）里的（agy 登录成功时自己说的 Logged in as，见 agy-login）；unified 的登录不是经
/// cca 登的，记下的可能是以前的另一个账号，这时当作没登录
fn agy_login_of(gemini: &str, dir: &str) -> Option<(Rc<str>, Option<Rc<str>>)> {
    let (token, unified) = agy_token(gemini);
    if let Some(V::Dict(j)) = load_quiet(&token) {
        if let Some(email) = j.str("id_token_email").filter(|e| !e.is_empty()) {
            return Some((email, j.str("user_tier").or_else(|| j.str("tier_display_name"))));
        }
    }
    if unified || !path::isfile(&token) {
        return None;
    }
    let email = load_quiet(&path::join(dir, "agy-login.json"))?.as_dict()?.str("email")?;
    EMAIL_RE.matches(&email).then_some((email, None))
}

/// Codex 账号登录的身份：auth.json 里 id_token 的声明，只取邮箱、套餐、工作空间和用户 id（不验签名；不碰 access / refresh
/// token，也不保存、不转发）。没登录、用 API key 登录、读不了都返回 {}；登录了是 {'email', 'plan', 'account', 'user'}。
/// path_：别处的 auth.json（折合金额认 ~/.codex 里直接登录的），给了它就不看 key
pub fn codex_claims(key: &str, path_: Option<&str>) -> Dict {
    let auth_json = match path_.filter(|p| !p.is_empty()) {
        Some(p) => p.to_string(),
        None => path::join(&cdir(key), "auth.json"),
    };
    claims_from(load_quiet(&auth_json))
}

/// auth.json（j 是它的内容）里 id_token 的声明，全部；没登录、看不懂是 None
fn payload_of(j: Option<V>) -> Option<Dict> {
    let tok = j?.as_dict()?.dict("tokens")?.str("id_token").filter(|tok| tok.matches('.').count() == 2)?;
    let p = tok.split('.').nth(1).unwrap_or("");
    let padded = format!("{}{}", p, "=".repeat((4 - text::len(p) % 4) % 4));
    let payload = String::from_utf8(urlsafe_b64decode(&padded).ok()?).ok()?;
    json::loads(&payload).ok()?.as_dict()
}

/// ChatGPT 的订阅这一期到什么时候（id_token 的 chatgpt_subscription_active_until：登录、刷新 token 那时的，自动续费的到期以后往后挪）。
/// 定时任务挑账号时先用快到期的（remote/schedule/pick.rs）；没写、看不懂是 None
pub fn subscription_until(key: &str) -> Option<f64> {
    until_from(load_quiet(&path::join(&cdir(key), "auth.json")))
}

fn until_from(j: Option<V>) -> Option<f64> {
    let auth = payload_of(j)?.dict("https://api.openai.com/auth")?;
    super::usage::parse_ts(&auth.get("chatgpt_subscription_active_until")?).ok()?
}

/// codex_claims 读进来以后的那一步：j 是 auth.json 的内容
fn claims_from(j: Option<V>) -> Dict {
    let Some(d) = payload_of(j) else { return Dict::new() };
    let prof = d.dict("https://api.openai.com/profile").unwrap_or_default();
    let auth = d.dict("https://api.openai.com/auth").unwrap_or_default();
    let email = d.get("email").filter(|e| e.truthy()).or_else(|| prof.get("email"));
    dict! {
        "email" => email.and_then(|e| e.rc_str()).map_or_else(|| V::from(""), V::Str),
        "plan" => str_or_empty(&auth.get("chatgpt_plan_type")),
        "account" => str_or_empty(&auth.get("chatgpt_account_id")),
        "user" => str_or_empty(&auth.get("chatgpt_user_id").filter(|u| u.truthy()).or_else(|| auth.get("user_id"))),
    }
}

/// ChatGPT 套餐的叫法，和 codex 的 /status 一样（codex-rs/tui/src/subscription.rs 里 SubscriptionDisplay::Status
/// 那一列；OpenAI 加了新套餐照着补）。用量查询的 planType 和 id_token 的 chatgpt_plan_type 都是这些值，hc、education
/// 是 id_token 里的别名。第三项是档位（_gui state 的 plan_tier；原来的 CODEX_TIERS，键和叫法一一对应）
const CODEX_PLANS: &[(&str, &str, &str)] = &[
    ("free", "Free", "entry"),
    ("go", "Go", "entry"),
    ("plus", "Plus", "standard"),
    ("pro", "Pro 200", "advanced"),
    ("prolite", "Pro 100", "advanced"),
    ("promax", "Pro 500", "premium"),
    ("team", "Business", "standard"),
    ("self_serve_business_usage_based", "Business", "standard"),
    ("self_serve_business_prolite", "Business Premium", "advanced"),
    ("business", "Enterprise", "standard"),
    ("enterprise", "Enterprise", "standard"),
    ("hc", "Enterprise", "standard"),
    ("ent26", "Enterprise", "standard"),
    ("enterprise_cbp_usage_based", "Enterprise", "standard"),
    ("enterprise_cbp_automation", "Enterprise (Automation)", "standard"),
    ("edu", "Edu", "standard"),
    ("education", "Edu", "standard"),
    ("edu_plus", "Edu Plus", "standard"),
    ("edu_pro", "Edu Pro", "standard"),
    ("sci", "Academic Researchers", "standard"),
    ("sci_plus", "Academic Researchers Plus", "standard"),
];

/// `str(plan or '').strip().lower()`
fn codex_plan_key(plan: &V) -> String {
    text::strip(&str_or_empty(&Some(plan.clone()))).to_lowercase()
}

/// ChatGPT 的套餐：Plus、Pro 100 / 200 / 500、Business、Enterprise…；表里没有的新套餐只把首字母大写
pub fn codex_plan_label(plan: &V) -> String {
    let p = codex_plan_key(plan);
    let name = CODEX_PLANS.iter().find(|(k, _, _)| *k == p).map_or_else(|| capitalize(&p), |(_, name, _)| name.to_string());
    if name.is_empty() {
        "—".into()
    } else {
        name
    }
}

/// ChatGPT 套餐的档位，按原始值查；表里没有的是 ''（不猜）
pub fn codex_plan_tier(plan: &V) -> &'static str {
    let p = codex_plan_key(plan);
    CODEX_PLANS.iter().find(|(k, _, _)| *k == p).map_or("", |(_, _, tier)| tier)
}

/// 这个版本的 codex 认得哪些 cca 要用的参数：不认识的 --disable 开关、参数 codex 会直接报错退出，开关不存在了也就不会
/// 改走系统代理。按 codex 程序文件缓存（换了版本才重新问，问一次要一秒多）。问不出来时照样全加上（宁可启动失败）。
/// notify：认不认 cca 给交互的会话加的通知的那几个 -c（`codex_launch_args`；不认的值 codex 也是直接报错退出）——这一项和上面
/// 反过来，问不出来时是 false、不加：加不加通知不能让会话起不来。perm：认不认 cca 定义的权限配置（凭证防护，guard.rs 的
/// `codex_probe_args`），同样问不出来时是 false、不加。line：认不认 cca 的自定义底栏（`codex_provider`），同样问不出来时是 false。
/// inline：认不认 --no-alt-screen（普通屏幕，`codex_launch_args`；0.173 起有），同样问不出来时是 false、不加。
/// hooks：认不认多账号协作看板的 `-c hooks={…}`（带着信任记录，swarm/inject.rs 的 `codex_hooks_arg`；`CODEX_HOOKS_SINCE` 起才问），同样问不出来时是 false。
/// 返回 `{'sig', 'flags', 'no_daemon', 'version', 'notify', 'perm', 'line', 'inline', 'hooks'}`（问不出来时没有 sig、notify、perm、line、inline、hooks）
pub fn codex_probe(bin_: &str) -> Dict {
    let full = dict! { "flags" => str_list(CODEX_FLAGS), "no_daemon" => true, "version" => "" };
    if bin_.is_empty() {
        return full;
    }
    let real = path::realpath(bin_);
    let Ok(st) = std::fs::metadata(&real) else {
        return full;
    };
    // int(st.st_mtime)：st_mtime 是小数（纳秒差一点满一秒时进位成下一秒），再往 0 取整
    let mtime = crate::py::shutil::stat_time(st.mtime(), st.mtime_nsec()) as i64;
    let mut sig = format!("{}|{}|{}", real, st.size(), mtime);
    if real.ends_with(".js") {
        // npm 装的：启动脚本的大小、时间不随版本变，版本号在包里的 package.json
        let pj = load_quiet(&path::join(&path::dirname(&path::dirname(&real)), "package.json"));
        let version = match pj.as_ref().and_then(|j| j.as_dict()) {
            Some(d) => d.get("version").unwrap_or(V::None).py_str(),
            None => String::new(),
        };
        sig.push('|');
        sig.push_str(&version);
    }
    let master = &codex().master;
    let cache = path::join(&codex().sroot, "probe.json");
    if let Some(V::Dict(j)) = load_quiet(&cache) {
        let same = j.get("sig").is_some_and(|s| s.as_str() == Some(sig.as_str()));
        if same && j.list("flags").is_some() && ["notify", "perm", "line", "inline", "hooks"].iter().all(|k| j.get(k).is_some()) {
            return j;
        }
    }
    let mut env: Vec<(String, String)> =
        proc::environ().into_iter().filter(|(k, _)| !re!(r"^(CODEX_|OPENAI_|CCA_(EVENTS|GRANT|RO)$)").matches(k)).collect();
    proc::env_set(&mut env, "CODEX_HOME", master);
    let _ = fs::makedirs(master);
    let run = |args: &[&str]| -> (i32, String) {
        let argv: Vec<&str> = std::iter::once(bin_).chain(args.iter().copied()).collect();
        match Proc::new(argv)
            .stdin(In::Null)
            .stdout(Out::Capture)
            .stderr(Out::Null)
            .env(env.clone())
            .cwd(master.clone())
            .timeout(30.0)
            .run()
        {
            Ok(d) => (d.rc, d.out()),
            Err(_) => (1, String::new()),
        }
    };
    // 通知的那几个 -c 和 features list 一起问：认的话问一次就够，不认（报错退出）再不带它们问一次
    let mut with: Vec<&str> = Vec::new();
    for c in std::iter::once(CODEX_NOTIFY_PROBE).chain(CODEX_NOTIFY_TUI) {
        with.extend(["-c", c]);
    }
    with.extend(["features", "list"]);
    let (rc, out) = run(&with);
    let notify = rc == 0 && !text::strip(&out).is_empty();
    let (rc, out) = if notify { (rc, out) } else { run(&["features", "list"]) };
    if rc != 0 || text::strip(&out).is_empty() {
        return full;
    }
    let known: Vec<&str> =
        text::splitlines(&out).into_iter().filter(|l| !text::strip(l).is_empty()).map(|l| text::split_ws(l)[0]).collect();
    let mut flags = Vec::new();
    for f in CODEX_FLAGS.iter().skip(1).step_by(2) {
        if known.contains(f) {
            flags.push("--disable");
            flags.push(f);
        }
    }
    // 权限配置：cca 那样定义、选中的一份要认（features list 读配置时就查），选一份没定义的要报错（不认 default_permissions 的
    // 旧版本照样能跑，就是没有这一项）
    let probe = |defined: bool| {
        let mut argv = super::guard::codex_probe_args(defined);
        argv.extend(["features".to_string(), "list".to_string()]);
        run(&argv.iter().map(String::as_str).collect::<Vec<_>>())
    };
    let (rc, out) = probe(true);
    let perm = rc == 0 && !text::strip(&out).is_empty() && probe(false).0 != 0;
    let (rc, help) = run(&["--help"]);
    let ver_out = run(&["--version"]).1;
    let ver = text::split_ws(text::strip(&ver_out));
    // 自定义底栏：CODEX_PROVIDER_SINCE 起才问（更早的没有这个功能，省一次）；认 codex_provider 加的那几个 -c（不认的配置项 codex 报错
    // 退出），features list 里有这个实验功能
    let since = |v: &str, min: &str| {
        let key = crate::cmd::gui::ver_key;
        matches!((key(v), key(min)), (Some(a), Some(b)) if a >= b)
    };
    let version = ver.last().copied().unwrap_or("");
    // 看板的钩子：认那个 -c（不认的配置项 codex 报错退出），探测时的钩子不会跑（features list）
    let hooks = since(version, CODEX_HOOKS_SINCE) && {
        let arg = crate::cmd::swarm::inject::codex_hooks_arg(&crate::cmd::swarm::inject::codex_hooks(&"0".repeat(16), "w1"));
        let arg = arg.unwrap_or_default();
        let (rc, out) = run(&["-c", &arg, "features", "list"]);
        rc == 0 && !text::strip(&out).is_empty()
    };
    let line = since(version, CODEX_PROVIDER_SINCE) && {
        let mut with: Vec<String> = Vec::new();
        for c in codex_provider("true") {
            with.extend(["-c".to_string(), c]);
        }
        with.extend(["features".to_string(), "list".to_string()]);
        let (rc, out) = run(&with.iter().map(String::as_str).collect::<Vec<_>>());
        rc == 0 && text::splitlines(&out).iter().any(|l| text::split_ws(l).first() == Some(&CODEX_PROVIDER_FEATURE))
    };
    let j = dict! {
        "sig" => sig,
        "flags" => str_list(flags),
        "no_daemon" => rc != 0 || help.contains("--no-daemon"),
        "version" => ver.last().copied().unwrap_or(""),
        "notify" => notify,
        "perm" => perm,
        "line" => line,
        "inline" => rc == 0 && help.contains("--no-alt-screen"),
        "hooks" => hooks,
    };
    let _ = save_json(&cache, &V::Dict(j.clone()), Some(0o600), true); // 存不了（OSError）就算了
    j
}

// --- 交互的会话做完了、在等你时推通知（codex_launch_args）-----------------------------------------------------------

/// 放进会话宿主时加的：Codex 在等你的那几种（要你确认、计划等你批准、问你）往终端里写 OSC 9，不管终端在不在前台；宿主
/// 认出来推出去（remote/host.rs 的 `osc_note`）。一轮做完了的不要：notify 已经推了
const CODEX_NOTIFY_TUI: [&str; 3] = [
    r#"tui.notifications=["approval-requested", "plan-mode-prompt", "async-question"]"#,
    r#"tui.notification_method="osc9""#,
    r#"tui.notification_condition="always""#,
];
/// 探测时的 notify（`codex_probe`：只看认不认，不会起它）
const CODEX_NOTIFY_PROBE: &str = r#"notify=["true"]"#;

/// codex 的子命令（0.172.0 的 `codex --help`）里不进交互界面的：带着它们启动时不加通知。resume、fork、agents 进交互界面，加
const CODEX_BATCH: &[&str] = &[
    "exec",
    "e",
    "review",
    "login",
    "logout",
    "mcp",
    "mcp-server",
    "plugin",
    "app-server",
    "remote-control",
    "app",
    "completion",
    "update",
    "doctor",
    "sandbox",
    "debug",
    "apply",
    "a",
    "queue",
    "archive",
    "delete",
    "migrate-rollouts",
    "migrate-nfs-db",
    "unarchive",
    "cloud",
    "exec-server",
    "features",
    "help",
];

/// 这一次是 codex 交互的会话：用户参数里头一个不是选项的不是 CODEX_BATCH 里的子命令（没有也算：直接进交互界面，带着开场白
/// 也是；`--` 后面的都是开场白），前面也没有 --version、--help。带值的选项（settings.rs 的 CODEX_VALUES）跳过它的值
pub(crate) fn codex_interactive(args: &[String]) -> bool {
    let mut i = 0;
    while let Some(a) = args.get(i) {
        match a.as_str() {
            "--version" | "-V" | "--help" | "-h" => return false,
            "--" => return true,
            f if CODEX_VALUES.contains(&f) => i += 2,
            f if f.starts_with('-') && f.len() > 1 => i += 1,
            p => return !CODEX_BATCH.contains(&p),
        }
    }
    true
}

/// 这一次是不是 Codex 干活的会话（凭证防护只加给它们，guard.rs）：交互的会话是 Some(true)，exec（e）、review 是 Some(false)，
/// 别的子命令、--version、--help 是 None
pub(crate) fn codex_agent(args: &[String]) -> Option<bool> {
    if codex_interactive(args) {
        return Some(true);
    }
    let mut i = 0;
    while let Some(a) = args.get(i) {
        match a.as_str() {
            "--version" | "-V" | "--help" | "-h" | "--" => return None,
            f if CODEX_VALUES.contains(&f) => i += 2,
            f if f.starts_with('-') && f.len() > 1 => i += 1,
            p => return matches!(p, "exec" | "e" | "review").then_some(false),
        }
    }
    None
}

/// 账号的 config.toml（一般是链到共享的那一份）里用户自己的 notify：没有是 Ok(None)，不空的字符串数组是 Ok(Some)，别的（不是
/// 字符串数组、空的、文件读不了、TOML 写错了）是 Err
fn user_notify(key: &str) -> Result<Option<Vec<String>>, ()> {
    let d = read_toml_config(&path::join(&cdir(key), "config.toml")).map_err(|_| ())?;
    match d.get("notify") {
        None => Ok(None),
        Some(V::List(l)) => {
            let argv: Option<Vec<String>> = l.items().iter().map(|v| v.as_str().map(str::to_string)).collect();
            argv.filter(|a| !a.is_empty()).map(Some).ok_or(())
        }
        Some(_) => Err(()),
    }
}

/// 只这一次加在用户参数前面的（`py launch-args`；用户自己的 -c 排在后面，同名的照用户的）：交互的会话一轮做完了、在等你时
/// 推一条通知（remote/hook.rs），状态栏开着时算本次金额（meter/codex.rs）——
/// - `-c notify=[cca, _remote-hook, --codex]`：一轮做完了 Codex 起它（JSON 加在最后）。在会话宿主里时推给接着它的各处，这台 Mac 上
///   弹一个（popup.rs，开着时）；状态栏开着的官方账号再带上 `--run 账号目录名 进程号`（`CCA_PID`），接着算这次运行花了多少；第三方 API
///   账号（折合金额开着时）带上 `--mark 账号目录名 进程号`，记下这个对话在它下面运行过（折合金额照它认账号）。都用不上时
///   （不放进宿主、这台机器上不弹、状态栏关着、不用记）不加。账号的 config.toml 里有用户自己的 notify（字符串数组）时经 `--then` 接着起它；有但
///   不是字符串数组、config.toml 读不了时 notify 不加（不顶掉用户的）
/// - 放进宿主时再加 CODEX_NOTIFY_TUI：Codex 照它往终端里写 OSC 9，宿主认出来推出去。不放进宿主时不加：用户自己的终端提醒照旧
/// - 状态栏开着的官方账号、用户没配过底栏（`footer_of`：配了的不动，照用户的）时再加 `codex_status_line`：底栏带上 Codex 自带的上下文用了
///   多少、5 小时、每周额度（金额 Codex 的底栏显示不了）；认得自定义底栏的版本（`codex_probe` 的 line）再加 `codex_provider`：整条底栏由
///   cca 画（meter/codex_line.rs），带上金额（底栏选的是存进了 config.toml 的 cca 的那一个时也加，不然 Codex 找不到它）
/// - 这次用普通屏幕（inline：`py env` 的 ACC_INLINE）时加 --no-alt-screen：不进备用屏幕，输出留在终端自己的滚动历史里（手机上
///   滑动在手机自己的滚动历史里走）。认它的版本才加（`codex_probe` 的 inline），用户自己写了的不重复
///
/// 这个版本的 codex 不认那几个 -c（`codex_probe` 的 notify）时不加 notify，不是交互的会话时什么都不加
pub fn codex_launch_args(key: &str, user: &[String], hosted: bool, inline: bool, review: bool) -> Vec<String> {
    if !codex_interactive(user) {
        return Vec::new();
    }
    // 多账号协作的领队、队员：看板的三个钩子（带着信任记录，不弹「Hooks need review」）；打开并行评审的会话（review）：评审的两个
    // （review/hook.rs；接收进程没起来也不要紧：没有 `CCA_REVIEW_SOCK`，钩子什么都不做）。认钩子的版本才加（`codex_probe` 的 hooks）
    let board = crate::cmd::swarm::inject::member();
    let official = codex_official(key);
    let run = crate::cmd::meter::run_pid().filter(|_| crate::cmd::meter::line_on() && official);
    // 第三方 API 账号：折合金额开着时（本次金额不显示）带 `--mark 账号目录名 进程号`，每一轮做完了记下这个对话在它下面运行过
    // （cost.rs 的 codex_mark）：会话记录里只写着接口名 cca，认不出是哪个第三方 API 账号的
    let mark =
        crate::cmd::meter::run_pid().filter(|_| !official && crate::cmd::meter::meter_mode() != crate::cmd::meter::Meter::Off);
    let notify = hosted || super::remote::popup_on() || run.is_some() || mark.is_some();
    if !(notify || inline || board.is_some() || review) {
        return Vec::new();
    }
    let probe = codex_probe(&env_or_empty("CCA_BIN"));
    let mut out = Vec::new();
    if probe.truthy("hooks") {
        let mut hooks = board.as_ref().map(|(id, me)| crate::cmd::swarm::inject::codex_hooks(id, me)).unwrap_or_default();
        if review {
            hooks.extend(super::review::hook::codex_hooks());
        }
        if let Some(arg) = crate::cmd::swarm::inject::codex_hooks_arg(&hooks) {
            out.extend(["-c".to_string(), arg]);
        }
    }
    if inline && probe.truthy("inline") && !user.iter().any(|a| a == "--no-alt-screen") {
        out.push("--no-alt-screen".to_string());
    }
    if !notify {
        return out;
    }
    if probe.get("notify").is_some_and(|v| v.truthy()) {
        if let Ok(mine) = user_notify(key) {
            let mut cmd: Vec<String> = vec![SELF_PATH.to_string(), "_remote-hook".into(), "--codex".into()];
            if let Some(pid) = run {
                cmd.extend(["--run".to_string(), acct_id(key, codex()), pid.to_string()]);
            } else if let Some(pid) = mark {
                cmd.extend(["--mark".to_string(), acct_id(key, codex()), pid.to_string()]);
            }
            if let Some(mine) = mine {
                cmd.push("--then".into());
                cmd.push(format!("[{}]", mine.iter().map(|a| json::dump_str(a, false)).collect::<Vec<_>>().join(", ")));
            }
            let toml: Vec<String> = cmd.iter().map(|a| toml_str(a)).collect();
            out.extend(["-c".to_string(), format!("notify=[{}]", toml.join(", "))]);
            if hosted {
                for c in CODEX_NOTIFY_TUI {
                    out.extend(["-c".to_string(), c.to_string()]);
                }
            }
        }
    }
    if let Some(pid) = run {
        // 底栏：用户自己配了的不动（`footer_of`；本次照样经上面的 notify 记下）
        let footer = footer_of(read_toml_config(&path::join(&cdir(key), "config.toml")).ok().as_ref());
        if matches!(footer, Footer::Unset | Footer::Cca { items: false }) {
            if let Some(line) = codex_status_line(&probe.str("version").unwrap_or_default()) {
                out.extend(["-c".to_string(), line]);
            }
        }
        if probe.truthy("line") && footer != Footer::Mine {
            let mut cmd = String::new();
            if let Some(home) = proc::getenv("CCA_HOME").filter(|h| !h.is_empty()) {
                // Codex 只给 MCP 服务带几个环境变量（HOME、PATH……）：换了 cca 目录时照样找到账号
                cmd.push_str(&format!("export CCA_HOME={}; ", text::sh_quote(&home)));
            }
            cmd.push_str(&crate::cmd::meter::status_command(
                "_codex-statusline",
                "codex-statusline",
                &[acct_id(key, codex()), pid.to_string()],
            ));
            for c in codex_provider(&cmd) {
                out.extend(["-c".to_string(), c]);
            }
        }
    }
    out
}

/// 自定义底栏（Codex 0.172 的实验功能）的开关名，`codex features list` 里认它
const CODEX_PROVIDER_FEATURE: &str = "tui_extensions_statusline";
/// 有自定义底栏的最早的版本（更早的不去问）
const CODEX_PROVIDER_SINCE: &str = "0.172.0";
/// 看板的 `-c hooks`（带 `state` 信任记录的写法）离线实测过的最早的版本（docs/dev/swarm.md「离线实测」：0.175.0），更早的不问、不加
const CODEX_HOOKS_SINCE: &str = "0.175.0";
/// cca 的底栏注册成的 MCP 服务名
const CODEX_PROVIDER_SERVER: &str = "cca_status";

/// 打开 cca 的自定义底栏的几个 -c（meter/codex_line.rs）：打开实验功能；注册 MCP 服务（sh -c 起 cmd：`status_command`，辅助程序在就
/// 直接起它），它的工具对模型三种方式（直接给、延后给、code mode 里）都去掉——模型看不到它，Codex 的底栏照样找得到；选它当底栏。
/// 底栏读不到时 Codex 退回自带的那几项（`codex_status_line` 照旧加）
fn codex_provider(cmd: &str) -> Vec<String> {
    let s = CODEX_PROVIDER_SERVER;
    vec![
        format!("features.{CODEX_PROVIDER_FEATURE}=true"),
        format!("mcp_servers.{s}.command=\"/bin/sh\""),
        format!("mcp_servers.{s}.args=[\"-c\", {}]", toml_str(cmd)),
        format!(r#"mcp_servers.{s}.omit_tools_from=["code_mode", "deferred", "direct"]"#),
        format!(r#"tui.status_line_provider={{server="{s}", tool="{}"}}"#, crate::cmd::meter::codex_line::TOOL),
    ]
}

/// 用户的 config.toml 里的底栏（`footer_of`）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Footer {
    /// 没配过：cca 的几项（`codex_status_line`）和自定义底栏（`codex_provider`）都加
    Unset,
    /// 选的底栏是 cca 的（会话里用 /statusline 改了再保存时 Codex 把 cca 给的这一项也存进 config.toml）：照它加上 cca 的服务（不加的话
    /// Codex 找不到它、底栏写「Status line unavailable」）；items 是用户也存了几项（tui.status_line），那时 cca 的几项不加
    Cca { items: bool },
    /// 用户自己配了：选了几项（tui.status_line，不管写成什么样）、选了别的底栏（tui.status_line_provider，"default" 也算：选的是
    /// Codex 自带的），或者 config.toml 读不了（不知道配了什么）。cca 的都不加，照用户的（2026-12-03 起；以前 cca 的几项加在前面）
    Mine,
}

/// 账号的 config.toml（一般链到共享的那一份；cfg 是读出来的，读不了是 None）里的底栏
fn footer_of(cfg: Option<&Dict>) -> Footer {
    let Some(cfg) = cfg else { return Footer::Mine };
    let Some(tui) = cfg.dict("tui") else { return Footer::Unset };
    let items = tui.get("status_line").is_some();
    match tui.get("status_line_provider") {
        None if items => Footer::Mine,
        None => Footer::Unset,
        Some(V::Dict(p)) if p.str("server").as_deref() == Some(CODEX_PROVIDER_SERVER) => Footer::Cca { items },
        Some(_) => Footer::Mine,
    }
}

/// 官方账号（第三方 API 账号花的是那家服务商的钱，不算本次金额）
fn codex_official(key: &str) -> bool {
    let table = load_quiet(&codex().table).and_then(|v| v.as_dict()).unwrap_or_default();
    !is_api(&table.at(key))
}

/// 底栏加上的 Codex 自带的几项（0.163.0 起都有）：上下文用了百分之几（「Context 31% used」）、上下文窗口多大（「258K window」）——
/// 底栏有了这些项以后 Codex 不再在右边写「N% context left」，不加就看不到上下文了——和 5 小时、每周的额度还剩多少。顺序照 Claude Code
/// 状态栏里 cca 的那一段：这个会话的在前，账号的额度在后
const CODEX_LINE_ITEMS: [&str; 4] = ["context-used", "context-window-size", "five-hour-limit", "weekly-limit"];
/// 用户没配 tui.status_line 时 Codex 显示的（0.172.0 的 DEFAULT_STATUS_LINE_ITEMS）
const CODEX_LINE_DEFAULT: [&str; 3] = ["model-with-reasoning", "current-dir", "thread-name"];
/// 认得 CODEX_LINE_ITEMS 的最早的版本
const CODEX_LINE_SINCE: &str = "0.163.0";

/// `-c tui.status_line=[…]`：CODEX_LINE_ITEMS，接着 Codex 默认的那三项（CODEX_LINE_DEFAULT）。只在用户没选过几项时加（`footer_of`）。
/// -c 只管这一次：会话里用 /statusline 改了再保存的话，这几项也跟着存进 config.toml（之后就算用户自己选的）。版本认不出、早于
/// CODEX_LINE_SINCE 时是 None
fn codex_status_line(version: &str) -> Option<String> {
    if crate::cmd::gui::ver_key(version)? < crate::cmd::gui::ver_key(CODEX_LINE_SINCE)? {
        return None;
    }
    let items: Vec<String> = CODEX_LINE_ITEMS.iter().chain(CODEX_LINE_DEFAULT.iter()).map(|i| toml_str(i)).collect();
    Some(format!("tui.status_line=[{}]", items.join(", ")))
}

// --- 起一个子进程、一行一行读它的回答（Claude 的 get_usage、codex 的 app-server 都是这样）--------------------------

/// `tempfile.TemporaryFile()`：临时目录里一个马上删掉名字的文件，只有这个进程和它起的子进程拿着
pub(super) fn temp_file() -> std::io::Result<std::fs::File> {
    use std::os::unix::fs::OpenOptionsExt;
    const NAMES: &[u8] = b"abcdefghijklmnopqrstuvwxyz0123456789_";
    let base = fs::gettempdir();
    for _ in 0..100 {
        let name: String = crate::py::rand::urandom(8).iter().map(|b| NAMES[*b as usize % NAMES.len()] as char).collect();
        let p = path::join(&base, &format!("tmp{name}"));
        match std::fs::OpenOptions::new().read(true).write(true).create_new(true).mode(0o600).open(&p) {
            Ok(f) => {
                let _ = std::fs::remove_file(&p);
                return Ok(f);
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(std::io::Error::new(std::io::ErrorKind::AlreadyExists, "No usable temporary file name found"))
}

/// 程序名是空的时候 Python 报的 errno：它把 PATH 里每个目录拼上空的名字去 exec（目录不能执行，EACCES），报第一个不是
/// “没有这个文件 / 不是目录”的错，都是就报最后一个；Rust 的 execvp 遇到空名字直接是 ENOENT
fn empty_program_errno(cwd: &str) -> i32 {
    let dirs = proc::getenv("PATH").unwrap_or_else(|| "/bin:/usr/bin".into());
    let mut last = libc::ENOENT;
    for dir in dirs.split(':') {
        let at = path::join(cwd, dir); // 子进程先换了目录才 exec：相对的目录从 cwd 算起
        last = if dir.is_empty() {
            libc::ENOENT
        } else if path::isdir(&at) {
            return libc::EACCES;
        } else if path::exists(&at) {
            libc::ENOTDIR
        } else {
            libc::ENOENT
        };
    }
    last
}

/// 起子进程不成（OSError）时 `str(e)` 的样子，带着文件名：Python 的子进程先 chdir 再 exec，chdir 不成报的是 cwd，
/// exec 不成报的是程序（照给的写法，不是找到的路径）
fn popen_error(e: &std::io::Error, program: &str, cwd: &str) -> Fail {
    if e.raw_os_error().is_none() {
        return Fail::Value("embedded null byte".into()); // 参数里有 0 字节：原来是 ValueError，不是 OSError
    }
    let enterable = std::ffi::CString::new(cwd).is_ok_and(|c| {
        // SAFETY: c 是以 0 结尾的路径
        path::isdir(cwd) && unsafe { libc::access(c.as_ptr(), libc::X_OK) == 0 }
    });
    if !enterable {
        return Fail::Other("OSError", vec![fs::open_error_text(e, cwd)]);
    }
    if program.is_empty() {
        return Fail::Other(
            "OSError",
            vec![fs::open_error_text(&std::io::Error::from_raw_os_error(empty_program_errno(cwd)), program)],
        );
    }
    Fail::Other("OSError", vec![fs::open_error_text(e, program)])
}

/// 队列里取到的：一行（带着结尾的换行）、读到头了（子进程关了 stdout）、到时间了还没有
pub(super) enum Got {
    Line(Vec<u8>),
    Eof,
    Empty,
}

/// `subprocess.Popen(argv, stdin=PIPE, stdout=PIPE, stderr=临时文件, cwd=…)`，加上一条把它的 stdout 一行一行送进队列的线程
/// （原来的 pump）。`py::proc::Cmd` 接不了“stderr 进文件”，所以这里自己起；子进程照样不带 3 号以上的文件描述符
pub(super) struct Piped {
    child: std::process::Child,
    stdin: Option<std::process::ChildStdin>,
    err: std::fs::File,
    lines: std::sync::mpsc::Receiver<Option<Vec<u8>>>,
    rc: Option<i32>,
}

/// 等的时间比这长（Python 的锁按微秒记，最多 LLONG_MAX / 1000 微秒），Python 直接报 OverflowError
const TIMEOUT_MAX: f64 = 9223372036.854775;

impl Piped {
    /// 起不来是 `Fail::Other("OSError", [str(e)])`（说明里带着文件名）
    pub(super) fn spawn<S: AsRef<str>>(argv: &[S], cwd: &str, err: std::fs::File) -> R<Piped> {
        use std::process::{Command, Stdio};
        let program = argv[0].as_ref();
        let mut c = Command::new(program);
        c.args(argv[1..].iter().map(|a| a.as_ref()));
        c.current_dir(cwd);
        c.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::from(err.try_clone()?));
        // 和 py::proc::Cmd 一样（Python 的 close_fds=True）：bash 那边开着的 3 号（提问的终端）、9 号（启动锁）不留给子进程。
        // 在这边标、不在子进程里标：见 cloexec_inherited（多线程的进程 fork 时子进程可能被杀）
        proc::cloexec_inherited();
        let mut child = c.spawn().map_err(|e| popen_error(&e, program, cwd))?;
        let stdin = child.stdin.take();
        let stdout = child.stdout.take().expect("stdout 接的是管道");
        let (tx, lines) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            use std::io::BufRead;
            let mut reader = std::io::BufReader::new(stdout);
            loop {
                let mut line = Vec::new();
                match reader.read_until(b'\n', &mut line) {
                    Ok(0) => break,
                    Ok(_) => {
                        if tx.send(Some(line)).is_err() {
                            return;
                        }
                    }
                    // 读不了：原来是这条线程里没人接的异常，队列里等不到“读到头了”
                    Err(e) => {
                        err!("cca-core: 读子进程的输出出错：{e}");
                        return;
                    }
                }
            }
            let _ = tx.send(None);
        });
        Ok(Piped { child, stdin, err, lines, rc: None })
    }

    /// `p.stdin.write(data); p.stdin.flush()`：写不进去（那头不读了）、已经关了都是 false
    pub(super) fn write(&mut self, data: &[u8]) -> bool {
        use std::io::Write;
        match self.stdin.as_mut() {
            Some(stdin) => stdin.write_all(data).and_then(|_| stdin.flush()).is_ok(),
            None => false,
        }
    }

    /// `q.get(timeout=max(end - time.time(), 0.01))`。interruptible：等的时候留意 Ctrl-C / SIGTERM（login-flow），
    /// 来了是 `Fail::Other("KeyboardInterrupt", …)`
    pub(super) fn get(&mut self, end: f64, interruptible: bool) -> R<Got> {
        use std::sync::mpsc::{RecvTimeoutError, TryRecvError};
        let timeout = py_max(end - time(), 0.01);
        if interruptible && interrupt::take() {
            return Err(Fail::Other("KeyboardInterrupt", Vec::new()));
        }
        // 队列里已经有的直接拿（Python 的 Queue.get 也是没有才等，这时等多久写得对不对它都不看）
        match self.lines.try_recv() {
            Ok(Some(line)) => return Ok(Got::Line(line)),
            Ok(None) => return Ok(Got::Eof),
            Err(TryRecvError::Empty | TryRecvError::Disconnected) => {}
        }
        if timeout > TIMEOUT_MAX {
            return Err(Fail::Other("OverflowError", vec!["timeout value is too large".into()]));
        }
        // 超时写成 NaN：Python 里“还剩多久”永远比不出到没到，于是一直等下去（空转着等），不出错也不超时
        let deadline = if timeout.is_nan() { f64::INFINITY } else { monotonic() + timeout };
        loop {
            if interruptible && interrupt::take() {
                return Err(Fail::Other("KeyboardInterrupt", Vec::new()));
            }
            let left = deadline - monotonic();
            if left <= 0.0 {
                return Ok(Got::Empty);
            }
            let step = left.min(if interruptible { 0.02 } else { 3600.0 });
            match self.lines.recv_timeout(std::time::Duration::from_secs_f64(step)) {
                Ok(Some(line)) => return Ok(Got::Line(line)),
                Ok(None) => return Ok(Got::Eof),
                Err(RecvTimeoutError::Timeout) => {}
                // 读的线程已经结束了（读到头的那一条早就取走了）：队列从此一直是空的，照样等到时间
                Err(RecvTimeoutError::Disconnected) => sleep(step),
            }
        }
    }

    /// `p.stdin.close()`
    pub(super) fn close_stdin(&mut self) {
        self.stdin = None;
    }

    /// `p.kill()`
    pub(super) fn kill(&mut self) {
        let _ = self.child.kill();
    }

    /// `p.wait(timeout=secs)`：到时间还没退出是 false（原来的 TimeoutExpired）
    pub(super) fn wait(&mut self, secs: f64) -> bool {
        use std::os::unix::process::ExitStatusExt;
        let deadline = monotonic() + secs;
        // 和 Python 一样：一开始 0.5 毫秒看一次，每次加倍，最多 50 毫秒
        let mut delay = 0.0005;
        loop {
            match self.child.try_wait() {
                Ok(Some(status)) => {
                    self.rc = Some(status.code().unwrap_or_else(|| -status.signal().unwrap_or(0)));
                    return true;
                }
                Ok(None) => {}
                Err(_) => return true,
            }
            let left = deadline - monotonic();
            if left <= 0.0 {
                return false;
            }
            delay = f64::min(delay * 2.0, 0.05).min(left);
            sleep(delay);
        }
    }

    /// `p.returncode`：还没等到它退出是 None；被信号杀掉的是负的信号号
    pub(super) fn returncode(&self) -> Option<i32> {
        self.rc
    }

    /// `err.seek(0); err.read()[-800:].decode('utf-8', 'replace')`：子进程在 stderr 上说的最后 800 个字节
    pub(super) fn err_tail(&mut self) -> String {
        use std::io::{Read, Seek, SeekFrom};
        let mut said = Vec::new();
        if self.err.seek(SeekFrom::Start(0)).is_ok() {
            let _ = self.err.read_to_end(&mut said);
        }
        String::from_utf8_lossy(&said[said.len().saturating_sub(800)..]).into_owned()
    }
}

/// Ctrl-C 和 SIGTERM（login-flow 用）。原来 Python 收到 SIGINT 抛 KeyboardInterrupt（进来时 SIGINT 被忽略着就不接：
/// 在后台跑的时候是这样），login-flow 另把 SIGTERM 也接成 KeyboardInterrupt。这里的处理函数只记一笔，等的地方
/// （读队列、等 _browser）隔一小会儿看一眼
mod interrupt {
    use std::sync::atomic::{AtomicBool, Ordering};

    static PENDING: AtomicBool = AtomicBool::new(false);

    extern "C" fn note(_sig: libc::c_int) {
        PENDING.store(true, Ordering::SeqCst);
    }

    /// `signal.signal(signal.SIGTERM, stop)`，连同 Python 启动时对 SIGINT 做的那一步
    pub fn install() {
        // SAFETY: sigaction 的参数都是这里的局部变量；处理函数只写一个原子变量
        unsafe {
            let mut old: libc::sigaction = std::mem::zeroed();
            let int_is_default =
                libc::sigaction(libc::SIGINT, std::ptr::null(), &mut old) == 0 && old.sa_sigaction == libc::SIG_DFL;
            let mut sa: libc::sigaction = std::mem::zeroed();
            sa.sa_sigaction = note as extern "C" fn(libc::c_int) as libc::sighandler_t;
            libc::sigemptyset(&mut sa.sa_mask);
            if int_is_default {
                libc::sigaction(libc::SIGINT, &sa, std::ptr::null_mut());
            }
            libc::sigaction(libc::SIGTERM, &sa, std::ptr::null_mut());
        }
    }

    /// 有没有还没处理的信号（看了就算处理了）
    pub fn take() -> bool {
        PENDING.swap(false, Ordering::SeqCst)
    }
}

/// `json.loads(字节)`：先照 json.detect_encoding 认编码（UTF-8、带 BOM 的 UTF-8、UTF-16、UTF-32），再解析。
/// 哪一步不行都是 None（原来的 ValueError）
pub(super) fn json_loads_bytes(b: &[u8]) -> Option<V> {
    let utf16 = |b: &[u8], big: bool| -> Option<String> {
        if !b.len().is_multiple_of(2) {
            return None;
        }
        let units = b.chunks(2).map(|c| if big { u16::from_be_bytes([c[0], c[1]]) } else { u16::from_le_bytes([c[0], c[1]]) });
        char::decode_utf16(units).collect::<Result<String, _>>().ok()
    };
    let utf32 = |b: &[u8], big: bool| -> Option<String> {
        if !b.len().is_multiple_of(4) {
            return None;
        }
        b.chunks(4)
            .map(|c| {
                char::from_u32(if big {
                    u32::from_be_bytes([c[0], c[1], c[2], c[3]])
                } else {
                    u32::from_le_bytes([c[0], c[1], c[2], c[3]])
                })
            })
            .collect()
    };
    let utf8 = |b: &[u8]| std::str::from_utf8(b).ok().map(str::to_string);
    let text = if b.starts_with(&[0, 0, 0xfe, 0xff]) {
        utf32(&b[4..], true)
    } else if b.starts_with(&[0xff, 0xfe, 0, 0]) {
        utf32(&b[4..], false)
    } else if b.starts_with(&[0xfe, 0xff]) {
        utf16(&b[2..], true)
    } else if b.starts_with(&[0xff, 0xfe]) {
        utf16(&b[2..], false)
    } else if b.starts_with(&[0xef, 0xbb, 0xbf]) {
        utf8(&b[3..])
    } else if b.len() >= 4 && b[0] == 0 {
        // 00 00 -- -- 是 utf-32-be，00 XX -- -- 是 utf-16-be
        if b[1] != 0 {
            utf16(b, true)
        } else {
            utf32(b, true)
        }
    } else if b.len() >= 4 && b[1] == 0 {
        // XX 00 00 00 是 utf-32-le，XX 00 00 XX、XX 00 XX -- 是 utf-16-le
        if b[2] != 0 || b[3] != 0 {
            utf16(b, false)
        } else {
            utf32(b, false)
        }
    } else if b.len() == 2 && b[0] == 0 {
        utf16(b, true)
    } else if b.len() == 2 && b[1] == 0 {
        utf16(b, false)
    } else {
        utf8(b)
    }?;
    json::loads(&text).ok()
}

/// codex app-server：stdio 上一行一个 JSON 的 JSON-RPC（不带 jsonrpc 字段）。在 bash 设好的账号环境里启动
/// （CODEX_HOME、出口都在环境变量里），加上 cca 的参数（不许改走系统代理）。报的客户端名和 codex login 一样
pub struct Rpc {
    p: Piped,
    n: i64,
    /// 收到的通知（有 method、没有 id）
    notes: Vec<Dict>,
    probe: Dict,
    /// 等回答的时候留意 Ctrl-C / SIGTERM（login-flow）
    interruptible: bool,
}

impl Rpc {
    /// 起不来（OSError）是 `Fail::Os` 或 `Fail::Other("OSError", [说明])`
    pub fn new(bin_: &str) -> R<Rpc> {
        let err = temp_file()?;
        let probe = codex_probe(bin_);
        // 原来的 codex_probe 要重新探测时先 os.makedirs(~/.codex)，建不了（比如那里是个文件）是 OSError，从这里传出去。
        // 这边的 codex_probe 不报这个错：建不了的话探测也跑不起来，拿回来的是不带 sig 的那一份（全加上的）。
        // 拿到这一份、又不是因为没给程序 / 程序不在，就照原来的再建一次，把错报出来（已经有了就什么都不做）
        if !probe.has("sig") && !bin_.is_empty() && std::fs::metadata(path::realpath(bin_)).is_ok() {
            let master = &codex().master;
            fs::makedirs(master).map_err(|e| Fail::Other("OSError", vec![fs::open_error_text(&e, master)]))?;
        }
        let home = env_or_empty("CODEX_HOME");
        let mut argv = vec![bin_.to_string()];
        match probe.at("flags") {
            V::List(flags) => {
                for f in flags.items() {
                    match f.as_str() {
                        Some(f) => argv.push(f.to_string()),
                        None => return Err(type_error(format!("expected str, bytes or os.PathLike object, not {}", f.py_repr()))),
                    }
                }
            }
            other => return Err(type_error(format!("can only concatenate list (not {}) to list", other.py_repr()))),
        }
        argv.push("app-server".to_string());
        let cwd = if path::isdir(&home) { path::dirname(&home) } else { CCA_HOME.clone() };
        Ok(Rpc { p: Piped::spawn(&argv, &cwd, err)?, n: 0, notes: Vec::new(), probe, interruptible: false })
    }

    pub fn send(&mut self, msg: &V) -> bool {
        self.p.write(format!("{}\n", json::dumps(msg, json::Fmt::new())).as_bytes())
    }

    /// 读下一条消息，通知（有 method、没有 id）另外存进 notes；到时候了返回 None，app-server 退出了是
    /// `Fail::Other("EOFError", …)`
    pub fn next(&mut self, end: f64) -> R<Option<Dict>> {
        match self.p.get(end, self.interruptible)? {
            Got::Empty => Ok(None),
            Got::Eof => Err(Fail::Other("EOFError", Vec::new())),
            Got::Line(line) => {
                let Some(V::Dict(m)) = json_loads_bytes(&line) else { return Ok(Some(Dict::new())) };
                if m.has("method") && !m.has("id") {
                    self.notes.push(m.clone());
                }
                Ok(Some(m))
            }
        }
    }

    /// 发一个请求等回应：返回 (结果, 错误)；错误是 timeout（到时候了）、exit（没回应就退出了）或它的说明，没有错是算假的值
    pub fn call(&mut self, method: &str, params: Option<V>, end: f64) -> R<(V, V)> {
        self.n += 1;
        let msg = dict! { "id" => self.n, "method" => method };
        if let Some(params) = params {
            msg.set("params", params);
        }
        if !self.send(&V::Dict(msg)) {
            return Ok((V::None, V::from("exit")));
        }
        loop {
            let m = match self.next(end) {
                Ok(Some(m)) => m,
                Ok(None) => return Ok((V::None, V::from("timeout"))),
                Err(e) if e.is("EOFError") => return Ok((V::None, V::from("exit"))),
                Err(e) => return Err(e),
            };
            if m.get("id").is_some_and(|id| id.py_eq(&V::Int(self.n))) && (m.has("result") || m.has("error")) {
                let e = m.get("error").unwrap_or(V::None);
                let err = match &e {
                    V::Dict(d) => {
                        d.get("message").filter(|x| x.truthy()).unwrap_or_else(|| V::from(json::dumps(&e, json::Fmt::new())))
                    }
                    _ if e.truthy() => V::from(e.py_str()),
                    _ => e.clone(),
                };
                return Ok((m.get("result").unwrap_or(V::None), err));
            }
        }
    }

    /// 等一条通知（先看已经收到的）：返回它的 params；到时候了返回 None，app-server 退出了是 EOFError
    pub fn wait(&mut self, method: &str, end: f64, matches: &dyn Fn(&V) -> R<bool>) -> R<Option<V>> {
        loop {
            for i in 0..self.notes.len() {
                let m = &self.notes[i];
                let params = m.get("params").filter(|p| p.truthy()).unwrap_or_else(|| V::Dict(Dict::new()));
                if m.get("method").is_some_and(|x| x.as_str() == Some(method)) && matches(&params)? {
                    self.notes.remove(i);
                    return Ok(Some(params));
                }
            }
            if self.next(end)?.is_none() {
                return Ok(None);
            }
        }
    }

    /// call 的错误 → (原因, 说明)：unsupported（这个版本的 codex 没有这个接口）、auth（登录凭证失效了：token 刷新不了或者
    /// 被服务器拒绝，比如改过密码、在别处退出过，要重新登录）、timeout 或 error
    pub fn failure(&mut self, err: &V) -> (&'static str, String) {
        let ours = matches!(err.as_str(), Some("timeout" | "exit"));
        let msg = if ours { self.tail() } else { str_or_empty(&Some(err.clone())) };
        let said = format!("{} {}", err.py_str(), msg);
        let short = text::head(&msg, 300).to_string();
        if re!(r"(?i)method not found|unknown (method|variant|request)|unrecognized subcommand|unexpected argument").found(&said) {
            return ("unsupported", short);
        }
        if re!(r"(?i)access token could not be refreshed|\b401 unauthorized\b").found(&said) {
            return ("auth", short);
        }
        (if err.as_str() == Some("timeout") { "timeout" } else { "error" }, short)
    }

    /// initialize + initialized；返回错误（没有就是算假的值）
    pub fn start(&mut self, end: f64) -> R<V> {
        let version = self.probe.get("version").filter(|v| v.truthy()).unwrap_or_else(|| V::from("0.0.0"));
        let info = dict! { "clientInfo" => dict! { "name" => CODEX_CLIENT, "title" => V::None, "version" => version } };
        let (_, err) = self.call("initialize", Some(V::Dict(info)), end)?;
        if !err.truthy() {
            self.send(&V::Dict(dict! { "method" => "initialized" }));
        }
        Ok(err)
    }

    /// app-server 在 stderr 上说的最后一段，空白都并成一个空格
    pub fn tail(&mut self) -> String {
        text::split_ws(&self.p.err_tail()).join(" ")
    }

    pub fn close(&mut self, kill: bool) {
        if kill {
            self.p.kill();
        }
        self.p.close_stdin();
        if !self.p.wait(5.0) {
            self.p.kill();
        }
    }
}

/// 一组额度（primary 一般是 5 小时，secondary 是每周）→ 和 Claude 一样的窗口 {five_hour, seven_day}：按窗口长度认
pub fn codex_windows(snap: &Dict) -> Dict {
    let out = Dict::new();
    for (i, w) in [snap.get("primary"), snap.get("secondary")].into_iter().enumerate() {
        let Some(V::Dict(w)) = w else { continue };
        let Some(p) = w.get("usedPercent").filter(is_num) else { continue };
        let k = match w.get("windowDurationMins").filter(|mins| mins.isinstance_num()) {
            Some(mins) => {
                if mins.as_pynum().is_some_and(|mins| mins <= 24.0 * 60.0) {
                    "five_hour"
                } else {
                    "seven_day"
                }
            }
            None => ["five_hour", "seven_day"][i],
        };
        out.setdefault(k, dict! { "utilization" => p, "resets_at" => w.get("resetsAt").unwrap_or(V::None) });
    }
    out
}

/// account/rateLimits/read 的回应 → 和 Claude 的查询一样的 {rate_limits_available, rate_limits, subscription_type}
pub fn codex_usage(res: &V) -> Dict {
    let res = res.as_dict().unwrap_or_default();
    let main = res.dict("rateLimits").unwrap_or_default();
    let rl = codex_windows(&main);
    let extra = res.dict("rateLimitsByLimitId").unwrap_or_default();
    let main_id = main.get("limitId");
    let mut ms: Vec<V> = Vec::new();
    // 别的额度（某些模型单独计的）：只列每周的
    for (lid, snap) in extra.items() {
        let Some(snap) = snap.as_dict() else { continue };
        if main_id.as_ref().is_some_and(|id| id.as_str() == Some(&*lid)) {
            continue;
        }
        if let Some(V::Dict(w)) = codex_windows(&snap).get("seven_day") {
            let m = w.copy();
            m.set("display_name", snap.get("limitName").filter(|n| n.truthy()).unwrap_or_else(|| V::Str(lid.clone())));
            ms.push(V::Dict(m));
        }
    }
    if !ms.is_empty() {
        rl.set("model_scoped", ms);
    }
    if let Some(credits) = main.dict("credits") {
        rl.set("credits", credits);
    }
    // 还能重置几次额度（codex 里 /usage 的 Redeem reset）和明细
    if let Some(credits) = res.dict("rateLimitResetCredits") {
        rl.set("reset_credits", credits);
    }
    if main.truthy("planType") {
        rl.set("plan", main.at("planType")); // 存进缓存：查不到时显示上次查到的套餐（登录凭证里记的可能是旧的）
    }
    dict! {
        "rate_limits_available" => rl.has("five_hour") || rl.has("seven_day"), "rate_limits" => &rl,
        "subscription_type" => main.get("planType").unwrap_or(V::None),
    }
}

/// 起子进程不成那一类错（原来的 `except OSError`）
fn is_os_error(e: &Fail) -> bool {
    e.is_os() || e.is("OSError")
}

/// 在账号的环境里启动 codex app-server、initialize，run(r, 截止时间) 做这次要做的事，返回 (结果, 错误)；
/// stdout 打印一行 JSON：结果，或者出错时的 {ok: false, why: unsupported|timeout|error, msg}
fn codex_rpc_once(bin_: &str, timeout: &str, run: impl FnOnce(&mut Rpc, f64) -> R<(V, V)>) -> R<()> {
    let end = time() + float_arg(timeout)?;
    let mut r = match Rpc::new(bin_) {
        Ok(r) => r,
        Err(e) if is_os_error(&e) => {
            out!("{}", json::dumps(&V::Dict(dict! { "ok" => false, "why" => "error", "msg" => e.to_string() }), json::LINE));
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    let mut out = V::None;
    let mut err = r.start(end)?;
    if !err.truthy() {
        (out, err) = run(&mut r, end)?;
    }
    if err.truthy() {
        let (why, msg) = r.failure(&err);
        out = V::Dict(dict! { "ok" => false, "why" => why, "msg" => msg });
    }
    r.close(err.truthy());
    out!("{}", json::dumps(&out, json::LINE));
    Ok(())
}

/// account/rateLimits/read 取用量（和 codex 里 /status 显示的一样）。只查用量，不发模型请求、不耗额度；token 由 codex 自己
/// 读取和刷新。打印的格式和 Claude 的查询一样：{ok: true, usage: {rate_limits_available, rate_limits, subscription_type}}
pub fn codex_usage_query(bin_: &str, timeout: &str) -> R<()> {
    codex_rpc_once(bin_, timeout, |r, end| {
        let (res, err) = r.call("account/rateLimits/read", None, end)?;
        Ok((V::Dict(dict! { "ok" => true, "usage" => codex_usage(&res) }), err))
    })
}

/// codex 回的重置结果 → cca 的写法（macos/PROTOCOL.md 4.5：reset 重置了、already_redeemed 这一次早就重置过了、nothing_to_reset
/// 用量还不需要重置（不扣次数）、no_credit 没有能用的重置机会了）
fn reset_outcome(outcome: &str) -> Option<&'static str> {
    Some(match outcome {
        "reset" => "reset",
        "alreadyRedeemed" => "already_redeemed",
        "nothingToReset" => "nothing_to_reset",
        "noCredit" => "no_credit",
        _ => return None,
    })
}

/// 用掉一次重置机会（Codex 账号；和查用量一样经账号的出口）：account/rateLimitResetCredit/consume，creditId 是要用的那一次
/// （空着由 OpenAI 挑），idempotencyKey 每次新生成；重置了就再读一次用量。打印 {ok: true, outcome, usage: 查用量的格式或 null}
pub fn cmd_reset_consume(args: &[String]) -> R<()> {
    arity("cmd_reset_consume", args, 1, 3)?;
    let (bin_, credit, timeout) = (args[0].as_str(), arg(args, 1, ""), arg(args, 2, "25"));
    codex_rpc_once(bin_, timeout, |r, end| {
        let params = dict! { "idempotencyKey" => uuid4() };
        if !credit.is_empty() {
            params.set("creditId", credit);
        }
        let (res, err) = r.call("account/rateLimitResetCredit/consume", Some(V::Dict(params)), end)?;
        if err.truthy() {
            return Ok((V::None, err));
        }
        let said = res.as_dict().and_then(|res| res.get("outcome")).unwrap_or(V::None);
        hashable(&said)?;
        let Some(outcome) = said.as_str().and_then(reset_outcome) else {
            let msg = format!("codex 回的结果看不懂：{}", text::head(&json::dumps(&res, json::LINE), 200));
            return Ok((V::Dict(dict! { "ok" => false, "why" => "error", "msg" => msg }), V::None));
        };
        let out = dict! { "ok" => true, "outcome" => outcome, "usage" => V::None };
        // 重置了：再读一次用量（读不到不算失败，下次查用量时就有了）
        if matches!(outcome, "reset" | "already_redeemed") {
            let (u, e2) = r.call("account/rateLimits/read", None, py_max(end, time() + 15.0))?;
            if !e2.truthy() {
                out.set("usage", codex_usage(&u));
            }
        }
        Ok((V::Dict(out), V::None))
    })
}

/// `subprocess.run([SELF_PATH, '_browser', 网址], stdin=subprocess.DEVNULL)`。等它的时候来了 Ctrl-C / SIGTERM，照 Python
/// 的做法：再等它 0.25 秒（Ctrl-C 时它自己也收到了），还没退出就杀掉，然后是 KeyboardInterrupt
fn run_browser(url: &str) -> R<()> {
    let mut child = match Proc::new([SELF_PATH.as_str(), "_browser", url]).stdin(In::Null).spawn() {
        Ok(child) => child,
        Err(ProcError::Os(e)) if e.raw_os_error().is_none() => return Err(Fail::Value("embedded null byte".into())),
        Err(ProcError::Os(e)) => return Err(Fail::Other("OSError", vec![fs::open_error_text(&e, &SELF_PATH)])),
        Err(ProcError::Timeout { .. } | ProcError::Interrupted) => unreachable!("spawn 不等它：没有超时，也不会被信号打断"),
    };
    let mut delay = 0.0005;
    loop {
        if !matches!(child.try_wait(), Ok(None)) {
            return Ok(());
        }
        if interrupt::take() {
            let until = monotonic() + 0.25;
            while monotonic() < until && matches!(child.try_wait(), Ok(None)) {
                sleep(0.005);
            }
            let _ = child.kill();
            let _ = child.wait();
            return Err(Fail::Other("KeyboardInterrupt", Vec::new()));
        }
        delay = f64::min(delay * 2.0, 0.02);
        sleep(delay);
    }
}

/// login-flow 里 try 的那一段；r、login、ok 放在外面，收尾（原来的 except / finally）要看它们
fn login_steps(bin_: &str, limit: f64, end: f64, slot: &mut Option<Rpc>, login: &mut V, ok: &mut bool) -> R<()> {
    let mut started = Rpc::new(bin_)?;
    started.interruptible = true;
    let r = slot.insert(started);
    let mut err = r.start(time() + 30.0)?;
    let mut res = V::None;
    if !err.truthy() {
        (res, err) = r.call("account/login/start", Some(V::Dict(dict! { "type" => "chatgpt" })), time() + 30.0)?;
    }
    let url = res.as_dict().and_then(|res| res.get("authUrl")).filter(|url| url.truthy());
    let (Some(res), Some(url), false) = (res.as_dict(), url, err.truthy()) else {
        let (why, msg) = if err.truthy() { r.failure(&err) } else { ("unsupported", String::new()) };
        if why == "unsupported" {
            return exit(3);
        }
        return die(if msg.is_empty() { "登录没能开始".to_string() } else { msg });
    };
    *login = res.get("loginId").unwrap_or(V::None);
    let Some(url) = url.as_str() else {
        return Err(type_error(format!("expected str, bytes or os.PathLike object, not {}", url.py_repr())));
    };
    run_browser(url)?;
    // Team 给了这个账号登录密码：在它专属的 Chrome 里自动填（login/fill.rs）；登录完、出错、取消时（离开这里）就不盯了
    let _fill = proc::getenv("CCA_ACCOUNT").filter(|k| !k.is_empty()).and_then(|k| Filler::start(&k, None));
    let wanted = login.clone();
    let p = r.wait("account/login/completed", end, &|x: &V| {
        if !wanted.truthy() {
            return Ok(true);
        }
        let Some(x) = x.as_dict() else {
            return Err(Fail::Other("AttributeError", vec![format!("登录完成的通知里 params 不是对象：{}", x.py_repr())]));
        };
        Ok(x.get("loginId").is_none_or(|id| id.is_none() || id.py_eq(&wanted)))
    })?;
    let Some(p) = p else {
        return die(format!("等了 {} 分钟还没登录完", whole_minutes(limit)?));
    };
    let Some(p) = p.as_dict() else {
        return Err(Fail::Other("AttributeError", vec![format!("登录完成的通知里 params 不是对象：{}", p.py_repr())]));
    };
    *ok = p.truthy("success");
    if !*ok {
        let why = p.get("error").filter(|e| e.truthy()).map_or_else(|| "登录没有成功".to_string(), |e| e.py_str());
        // app-server 自己的时限（LOGIN_CHATGPT_TIMEOUT，10 分钟）比这里的短
        return die(if why == "Login timed out" {
            "Codex 等了 10 分钟还没登录完，这一次作废了：重新登录一次".into()
        } else {
            why
        });
    }
    Ok(())
}

/// `'%d' % (int(x) // 60)`，x 是登录最多等多少秒：等了几分钟（NaN、无穷大是没人接的异常；负数照整除往小里取）。
/// 大到放不进 i64 的照十进制算——Python 的整数没有上限
fn whole_minutes(x: f64) -> R<String> {
    if x.is_nan() {
        return Err(Fail::Value("cannot convert float NaN to integer".into()));
    }
    if x.is_infinite() {
        return Err(Fail::Other("OverflowError", vec!["cannot convert float infinity to integer".into()]));
    }
    let n = x.trunc();
    if n.abs() < 9.0e18 {
        return Ok(floordiv(n as i64, 60).to_string());
    }
    let (q, r) = div_small(&format!("{:.0}", n.abs()), 60);
    if n > 0.0 {
        return Ok(q);
    }
    // 负数：有余数时商再往小里走一格（绝对值加一，从个位起进位）
    let mut digits = q.into_bytes();
    if r != 0 {
        let mut i = digits.len();
        loop {
            if i == 0 {
                digits.insert(0, b'1');
                break;
            }
            i -= 1;
            if digits[i] != b'9' {
                digits[i] += 1;
                break;
            }
            digits[i] = b'0';
        }
    }
    Ok(format!("-{}", String::from_utf8_lossy(&digits)))
}

/// Codex 账号登录（在 bash 设好的账号环境里前台运行，Ctrl-C 会取消登录）：经 app-server 的 account/login/start 拿到
/// 登录网址，回调 cca _browser 在这个账号专属的 Chrome 里打开（走账号的出口；回调地址是本机 127.0.0.1:1455，Chrome
/// 不经代理），登录完成后 codex 自己把凭证写进这个账号的 auth.json。退出码：0 登录了；3 这个版本的 codex 不支持
/// （bash 改用 codex login）；1 没登录成，原因打到 stderr
pub fn cmd_login_flow(args: &[String]) -> R<()> {
    arity("cmd_login_flow", args, 1, 2)?;
    let (bin_, timeout) = (args[0].as_str(), arg(args, 1, "900"));
    let limit = float_arg(timeout)?;
    let end = time() + limit;
    // 服务器上登录时它在后台跑，cca 取消登录用 SIGTERM：和 Ctrl-C 一样告诉 app-server 取消
    interrupt::install();
    let (mut r, mut login, mut ok) = (None, V::None, false);
    let done = match login_steps(bin_, limit, end, &mut r, &mut login, &mut ok) {
        Err(e) if e.is("EOFError") => {
            let said = r.as_mut().map_or_else(String::new, |r| r.tail());
            die(if said.is_empty() { "codex app-server 退出了".to_string() } else { said })
        }
        Err(e) if e.is("KeyboardInterrupt") => {
            if let Some(r) = r.as_mut().filter(|_| login.truthy()) {
                r.send(&V::Dict(
                    dict! { "id" => 0, "method" => "account/login/cancel", "params" => dict! { "loginId" => &login } },
                ));
            }
            die("已取消登录")
        }
        Err(e) if is_os_error(&e) => die(e.to_string()),
        other => other,
    };
    // die 的那一句原来是当场说的，在收尾之前：这里也先说出来，再收尾，最后只带着退出码走
    let done = match done {
        Err(Fail::Die(msg)) => {
            err!("{msg}");
            Err(Fail::Exit(1))
        }
        other => other,
    };
    if let Some(r) = r.as_mut() {
        r.close(!ok); // 登录成功时让它自己正常退出（凭证这时一定已经写完）
    }
    done
}

/// `sqlite3` 的 `.mode quote` 输出 → 各行各列的字面量原文（字符串带着引号，里面的 `''` 没还原）。
/// 一行一条记录、逗号隔开；字符串里可以有逗号和换行。写得不对（引号没配对）是 None
fn sql_rows(out: &str) -> Option<Vec<Vec<String>>> {
    let (mut rows, mut row, mut field, mut quoted) = (Vec::new(), Vec::new(), String::new(), false);
    let mut chars = out.chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            field.push(c);
            if c == '\'' {
                if chars.peek() == Some(&'\'') {
                    field.push(chars.next()?);
                } else {
                    quoted = false;
                }
            }
            continue;
        }
        match c {
            '\'' => {
                quoted = true;
                field.push(c);
            }
            ',' => row.push(std::mem::take(&mut field)),
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            '\r' => {}
            c => field.push(c),
        }
    }
    if quoted {
        return None;
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    Some(rows)
}

/// SQL 的字符串字面量 `'…'` → 文字；不是字符串（数字、NULL、X'…'）是 None
fn sql_text(literal: &str) -> Option<String> {
    Some(literal.strip_prefix('\'')?.strip_suffix('\'')?.replace("''", "'"))
}

/// 文字 → SQL 的字符串字面量
pub(crate) fn sql_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// 给 sqlite3 一段命令（从 stdin），拿它的 stdout；起不来、出错（库被占着、不是数据库、没有这张表……）是 None
fn sqlite3(db: &str, script: &str) -> Option<String> {
    let done = Proc::new(["sqlite3", "-batch", "-bail", db])
        .input(script.as_bytes())
        .stdout(Out::Capture)
        .stderr(Out::Null)
        .timeout(30.0)
        .run()
        .ok()?;
    (done.rc == 0).then(|| done.out())
}

/// `glob.glob(glob.escape(p) + '*')` 有没有结果：p 所在的目录里有名字以 p 的最后一段开头的东西（不带点开头的那一段不算隐藏文件）
fn any_with_prefix(p: &str) -> bool {
    let (dir, base) = (path::dirname(p), path::basename(p));
    let Ok(names) = fs::listdir_sorted(if dir.is_empty() { "." } else { &dir }) else { return false };
    names.iter().any(|n| n.starts_with(base) && (base.starts_with('.') || !n.starts_with('.')))
}

/// 经账号目录的会话路径 → ~/.codex 下的同一个文件：`^账号目录的上一层/[^/]+/子目录/(sessions|archived_sessions)/` 换成
/// `~/.codex/那一段/`；对不上原样返回
fn rollout_in_master(old: &str, pre: &str, sub: &str, master: &str) -> String {
    let moved = || {
        let (account, rest) = old.strip_prefix(pre)?.split_once('/')?;
        let rest = rest.strip_prefix(sub)?.strip_prefix('/')?;
        if account.is_empty() {
            return None;
        }
        ["sessions", "archived_sessions"]
            .iter()
            .find_map(|kind| Some(format!("{}/{}", path::join(master, kind), rest.strip_prefix(kind)?.strip_prefix('/')?)))
    };
    moved().unwrap_or_else(|| old.to_string())
}

/// 只读地问会话库（state_N.sqlite，有几个版本时看最新的）几句，拿它打印的。库在 CODEX_SQLITE_HOME（cca 启动的 Codex 都指向 ~/.codex：bash 的
/// `codex_env`；notify 是 Codex 起的，环境一样），没有时 ~/.codex。哪一句出错（旧版的库没有那一列、那张表……）就停在那里（-bail），前面的照样给；
/// 被占着超过 1 秒也算出错。没有库、没装 sqlite3 是 None。要问的经 stdin 给它
pub(crate) fn state_query(ask: &str) -> Option<String> {
    let home = Some(env_or_empty("CODEX_SQLITE_HOME")).filter(|h| !h.is_empty()).unwrap_or_else(|| codex().master.clone());
    let version = |n: &str| n.strip_prefix("state_")?.strip_suffix(".sqlite")?.parse::<u32>().ok();
    let names = fs::listdir_sorted(&home).ok()?;
    let (_, newest) = names.iter().filter_map(|n| Some((version(n)?, n))).max_by_key(|(v, _)| *v)?;
    let done = Proc::new(["sqlite3", "-batch", "-bail", "-readonly", path::join(&home, newest).as_str()])
        .input(format!(".timeout 1000\n{ask}").as_bytes())
        .stdout(Out::Capture)
        .stderr(Out::Null)
        .timeout(5.0)
        .run()
        .ok()?;
    Some(done.out())
}

/// 会话库（state_N.sqlite 的 threads 表）里这个会话的 source（`cli`、`vscode`、`{"subagent": …}`……）和名字（`name`：0.167 起 Codex
/// 给每个会话起的标题，/rename 改的也是它；还没起、旧版的库没有这一列时是空的）：remote-hook 推「Codex 做完了」以前看这一轮是不是
/// Codex 另起的会话做完的（hook.rs 的 `side_turn`），会话的内容简介是它的名字（`codex_topic`）。没有这一行、库读不了（`state_query`）都是 None
pub fn thread_row(thread: &str) -> Option<(String, String)> {
    // 名字另查一句、查它的十六进制（里面有换行也只占一行）：旧版的库没有这一列时只是这一句出错，前面的 source 照样有
    let id = sql_quote(thread);
    let out =
        state_query(&format!("SELECT source FROM threads WHERE id = {id};\nSELECT hex(name) FROM threads WHERE id = {id};\n"))?;
    let mut lines = out.lines();
    let source = lines.next()?.trim_end_matches('\r');
    if source.is_empty() {
        return None;
    }
    let name = lines.next().and_then(|h| crate::py::hash::from_hex(h.trim())).map(|b| String::from_utf8_lossy(&b).into_owned());
    Some((source.to_string(), name.unwrap_or_default()))
}

/// Codex 的会话库（state_N.sqlite 的 threads 表）记着每个会话文件的路径，经由开它的那个账号目录（sessions 是指向
/// ~/.codex/sessions 的链接）。账号删掉后这些路径就断了，会话会从 codex resume 的全部会话里消失（文件还在）。
/// 这里把它们改写成 ~/.codex 下的同一个文件：只改 rollout_path 这一列，只改确实有对应文件的。库被别的 codex 占着时
/// 跳过，下次再改。
///
/// 原来用 Python 自带的 sqlite3 库；这里起系统的 `sqlite3` 命令（macOS 自带；Linux 上没装这个命令就跳过，见 FINDINGS）。
/// 路径都从 stdin 交给它，不进命令行
pub fn codex_fix_rollouts() -> R<()> {
    let tool = codex();
    let home = match read_toml_config(&path::join(&tool.master, "config.toml")).map(|cfg| cfg.get("sqlite_home")) {
        Ok(None) => String::new(),
        Ok(Some(V::Str(home))) => home.to_string(),
        // sqlite_home 不是字符串（invalid_sqlite_home）和配置读不了、解析不了一样对待
        Ok(Some(_)) => {
            err!("cca: ~/.codex/config.toml 无效或不可读，已跳过会话路径修复；启动前配置校验将拒绝此配置");
            return Ok(());
        }
        Err(e) if e.is(ConfigReadError::CLASS) => {
            err!("cca: ~/.codex/config.toml 无效或不可读，已跳过会话路径修复；启动前配置校验将拒绝此配置");
            return Ok(());
        }
        Err(e) => return Err(e),
    };
    let home = Some(path::expanduser(&home)).filter(|h| !h.is_empty()).unwrap_or_else(|| tool.master.clone());
    let pre = format!("{}/", path::join(&tool.sroot, "accounts"));
    let Ok(names) = fs::listdir_sorted(&home) else { return Ok(()) };
    for name in names.iter().filter(|n| n.starts_with("state_") && n.ends_with(".sqlite") && n.len() >= "state_.sqlite".len()) {
        let db = path::join(&home, name);
        // 一次问出要看的行；没有 threads 表、没有 rollout_path 这一列、库被占着超过 2 秒都是出错：跳过这个库
        let query = format!(
            ".timeout 2000\n.mode quote\nSELECT id, rollout_path FROM threads WHERE substr(rollout_path, 1, {}) = {};\n",
            text::len(&pre),
            sql_quote(&pre)
        );
        let Some(rows) = sqlite3(&db, &query).and_then(|out| sql_rows(&out)) else { continue };
        let mut script = String::from(".timeout 2000\nBEGIN;\n");
        let mut fixes = 0;
        for row in rows.iter().filter(|r| r.len() == 2) {
            let Some(old) = sql_text(&row[1]) else { continue };
            let new = rollout_in_master(&old, &pre, tool.sub, &tool.master);
            if new != old && !new.contains('\0') && any_with_prefix(&new) {
                script.push_str(&format!(
                    "UPDATE threads SET rollout_path = {} WHERE id = {} AND rollout_path = {};\n",
                    sql_quote(&new),
                    row[0],
                    row[1]
                ));
                fixes += 1;
            }
        }
        if fixes > 0 {
            script.push_str("COMMIT;\n");
            sqlite3(&db, &script); // 没改成（库正被占着）就算了，下次再改
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::usage::vectors::{check, rows};
    use super::*;
    use crate::core::tool::{AGY_TOKEN, AGY_UNIFIED, AGY_UNIFIED_FLAG};

    /// 订阅这一期到什么时候（id_token 的声明）：没写、看不懂的当不知道
    #[test]
    fn when_the_subscription_ends() {
        let of = |auth: &str| {
            let claims = format!(r#"{{"https://api.openai.com/auth": {auth}}}"#);
            let token = format!("e30.{}.x", crate::py::base64::urlsafe_b64encode(claims.as_bytes()).trim_end_matches('='));
            until_from(json::loads(&format!(r#"{{"tokens": {{"id_token": "{token}"}}}}"#)).ok())
        };
        assert_eq!(of(r#"{"chatgpt_subscription_active_until": "2027-01-08T08:00:00+08:00"}"#), Some(1_799_366_400.0));
        for bad in [
            r#"{"chatgpt_plan_type": "pro"}"#,
            r#"{"chatgpt_subscription_active_until": null}"#,
            r#"{"chatgpt_subscription_active_until": "2027-13-08T00:00:00Z"}"#,
            "null",
        ] {
            assert_eq!(of(bad), None, "{bad}");
        }
        assert_eq!((until_from(None), until_from(Some(V::from("x")))), (None, None));
    }

    /// agy 账号登录的是谁：照 agy 自己认登录文件的规矩（`agy_token`，agy 1.6.0 实测）
    #[test]
    fn agy_login_is_the_one_agy_uses() {
        let dir = format!("{}/cca-agy-login-{}", std::env::temp_dir().display(), std::process::id());
        let gemini = path::join(&dir, "gemini");
        let token = path::join(&gemini, AGY_TOKEN);
        let old = Some(r#"{"id_token_email": "a@example.com", "user_tier": "g1-pro-tier"}"#);
        let new = Some(r#"{"unified": true, "id_token_email": "b@example.com", "tier_display_name": "g1-ultra-tier"}"#);
        let a = Some(("a@example.com", Some("g1-pro-tier")));
        let b = Some(("b@example.com", Some("g1-ultra-tier")));
        let c = Some(("c@example.com", None));
        let noted = Some(r#"{"email": "c@example.com", "at": 1}"#);
        let flag = Some("");
        // 原来的登录文件、unified 的、它的记号、cca 登录时记下的 → 登录的是谁、文件里写着的套餐
        for (what, files, want) in [
            ("cca agy login 登的", [old, None, None, None], a),
            ("会话里重新登录过", [None, new, flag, None], b),
            ("会话里重新登录过，原来的那一份还在", [old, new, flag, None], b),
            ("没有记号：unified 的是剩下的", [old, new, None, None], a),
            ("没有记号，只剩 unified 的", [None, new, None, None], None),
            ("只有记号：agy 不退回原来的那一份", [old, None, flag, None], None),
            ("没登录", [None, None, None, noted], None),
            ("读不出邮箱：用 cca 登录时记下的", [Some("{}"), None, None, noted], c),
            ("读不出邮箱，也没记下", [Some("{}"), None, None, None], None),
            ("unified 的读不出邮箱：不拿记下的顶，它可能是以前的另一个账号", [old, Some("{}"), flag, noted], None),
            ("unified 的坏了", [old, Some("{"), flag, noted], None),
        ] {
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(path::join(&gemini, "antigravity-cli")).unwrap();
            let at = [
                token.clone(),
                format!("{token}{AGY_UNIFIED}"),
                format!("{token}{AGY_UNIFIED_FLAG}"),
                path::join(&dir, "agy-login.json"),
            ];
            for (p, text) in at.iter().zip(files) {
                if let Some(text) = text {
                    std::fs::write(p, text).unwrap();
                }
            }
            let got = agy_login_of(&gemini, &dir);
            assert_eq!(got.as_ref().map(|(e, plan)| (&**e, plan.as_deref())), want, "{what}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 底栏：用户没配过时 cca 的几项在前、Codex 默认的三项接在后面；用户配了什么都不加（照用户的）；底栏选的是 cca 的（存进了
    /// config.toml）时照它加上 cca 的服务
    #[test]
    fn footer_is_left_alone_once_the_user_set_one() {
        assert_eq!(
            codex_status_line("0.172.0").as_deref(),
            Some(
                r#"tui.status_line=["context-used", "context-window-size", "five-hour-limit", "weekly-limit", "model-with-reasoning", "current-dir", "thread-name"]"#
            )
        );
        assert_eq!(codex_status_line("0.162.0"), None);
        assert_eq!(codex_status_line(""), None);
        assert_eq!(footer_of(None), Footer::Mine, "config.toml 读不了");
        let cca = r#"status_line_provider = { server = "cca_status", tool = "statusline" }"#;
        for (toml, want) in [
            (String::new(), Footer::Unset),
            ("model = \"gpt-6\"\n[tui]\nscreen_reader_detection_done = true\n".to_string(), Footer::Unset),
            ("[tui]\nstatus_line = [\"git-branch\"]\n".to_string(), Footer::Mine),
            ("[tui]\nstatus_line = []\n".to_string(), Footer::Mine),
            ("[tui]\nstatus_line = \"git-branch\"\n".to_string(), Footer::Mine),
            ("[tui]\nstatus_line_provider = \"default\"\n".to_string(), Footer::Mine),
            ("[tui]\nstatus_line_provider = { server = \"mine\", tool = \"x\" }\n".to_string(), Footer::Mine),
            (format!("[tui]\n{cca}\n"), Footer::Cca { items: false }),
            (format!("[tui]\nstatus_line = [\"model\"]\n{cca}\n"), Footer::Cca { items: true }),
        ] {
            assert_eq!(footer_of(Some(&crate::py::toml::loads(&toml).unwrap())), want, "{toml}");
        }
    }

    #[test]
    fn interactive_codex() {
        let s = |a: &[&str]| codex_interactive(&a.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert!(s(&[]));
        assert!(s(&["--model", "gpt-6", "修一下 exec 的 bug"]), "开场白");
        assert!(s(&["resume", "--last"]) && s(&["fork"]) && s(&["agents"]), "进交互界面的子命令");
        assert!(s(&["-c", "exec=1"]) && s(&["--config=x=1", "-p", "exec"]), "带值的选项跳过它的值");
        assert!(s(&["--", "exec"]), "-- 后面是开场白");
        for no in [
            &["exec", "hi"][..],
            &["e"],
            &["-m", "x", "review"],
            &["--add-dir", "/x", "exec", "hi"],
            &["mcp", "list"],
            &["features", "list"],
            &["--version"],
            &["-h"],
        ] {
            assert!(!s(no), "{no:?}");
        }
    }

    #[test]
    fn plans_match_python() {
        // 表里的每一种套餐，加上表里没有的、不是文字的
        let all = rows("codex_plans");
        for (plan, _, _) in CODEX_PLANS {
            assert!(all.iter().any(|r| r[0].as_str() == Some(plan)), "{plan} 不在对照数据里");
        }
        for r in all {
            assert_eq!(codex_plan_label(&r[0]), r[1].py_str(), "codex_plan_label({})", r[0].py_repr());
            assert_eq!(codex_plan_tier(&r[0]), r[2].py_str(), "codex_plan_tier({})", r[0].py_repr());
        }
    }

    #[test]
    fn claims_match_python() {
        for r in rows("codex_claims") {
            check(Ok(claims_from(Some(r[0].clone()))), &r[1], &format!("codex_claims：{}", r[0].py_repr()));
        }
        assert!(claims_from(None).is_empty());
    }

    #[test]
    fn json_from_bytes_matches_python() {
        for r in rows("json_bytes") {
            let bytes: Vec<u8> = r[0].as_list().unwrap().items().iter().map(|b| b.as_int().unwrap() as u8).collect();
            let got = json_loads_bytes(&bytes).map(|v| json::dumps(&v, json::LINE));
            assert_eq!(got.as_deref(), r[1].as_str(), "json.loads({bytes:?})");
        }
    }

    #[test]
    fn rate_limits_to_windows() {
        let w = |text: &str| json::dumps(&V::Dict(codex_windows(&json::loads(text).unwrap().as_dict().unwrap())), json::Fmt::new());
        assert_eq!(
            w(
                r#"{"primary": {"usedPercent": 13, "windowDurationMins": 300, "resetsAt": 5}, "secondary": {"usedPercent": 41.5, "windowDurationMins": 10080}}"#
            ),
            r#"{"five_hour": {"utilization": 13, "resets_at": 5}, "seven_day": {"utilization": 41.5, "resets_at": null}}"#
        );
        // 没写窗口多长的按位置认；都是短的只留第一个
        assert_eq!(
            w(r#"{"primary": {"usedPercent": 1}, "secondary": {"usedPercent": 2}}"#),
            r#"{"five_hour": {"utilization": 1, "resets_at": null}, "seven_day": {"utilization": 2, "resets_at": null}}"#
        );
        assert_eq!(
            w(
                r#"{"primary": {"usedPercent": 1, "windowDurationMins": 1440}, "secondary": {"usedPercent": 2, "windowDurationMins": true}}"#
            ),
            r#"{"five_hour": {"utilization": 1, "resets_at": null}}"#
        );
        assert_eq!(
            w(r#"{"primary": {"usedPercent": true}, "secondary": {"usedPercent": 2, "windowDurationMins": NaN}}"#),
            r#"{"seven_day": {"utilization": 2, "resets_at": null}}"#
        );
        assert_eq!(reset_outcome("alreadyRedeemed"), Some("already_redeemed"));
        assert_eq!(reset_outcome("already_redeemed"), None);
    }

    #[test]
    fn login_timeout_minutes_match_python() {
        for r in rows("whole_minutes") {
            check(whole_minutes(super::super::usage::vectors::number(&r[0])), &r[1], &format!("int({}) // 60", r[0].py_str()));
        }
    }
}

#[cfg(test)]
mod rollout_tests {
    use super::*;

    #[test]
    fn quote_mode_rows() {
        let rows = sql_rows("'a','/x/it''s, here\nsecond line'\n42,NULL\nX'00ff','plain'\n").unwrap();
        assert_eq!(rows, vec![vec!["'a'", "'/x/it''s, here\nsecond line'"], vec!["42", "NULL"], vec!["X'00ff'", "'plain'"]]);
        assert_eq!(sql_text(&rows[0][1]).unwrap(), "/x/it's, here\nsecond line");
        assert_eq!(sql_text("42"), None);
        assert_eq!(sql_quote("it's"), "'it''s'");
        assert!(sql_rows("'never closed").is_none());
        assert!(sql_rows("").unwrap().is_empty());
        assert_eq!(sql_rows("'last row without newline',1").unwrap().len(), 1);
    }

    #[test]
    fn rollout_paths_move_to_master() {
        let (pre, master) = ("/h/.cca/codex/accounts/", "/h/.codex");
        let fix = |old: &str| rollout_in_master(old, pre, "codex", master);
        assert_eq!(
            fix("/h/.cca/codex/accounts/erin-1a2b3c/codex/sessions/2026/11/03/rollout-x.jsonl"),
            "/h/.codex/sessions/2026/11/03/rollout-x.jsonl"
        );
        assert_eq!(fix("/h/.cca/codex/accounts/a/codex/archived_sessions/r.jsonl"), "/h/.codex/archived_sessions/r.jsonl");
        assert_eq!(fix("/h/.cca/codex/accounts/a/codex/sessions/"), "/h/.codex/sessions/");
        for same in [
            "/h/.cca/codex/accounts/a/codex/worktrees/x",
            "/h/.cca/codex/accounts/a/codex/sessions",
            "/h/.cca/codex/accounts//codex/sessions/x",
            "/h/.cca/codex/accounts/a/b/codex/sessions/x",
            "/h/.cca/codex/accounts/a/codexx/sessions/x",
            "/h/.cca/codex/accounts/a/codex/sessionsx/x",
            "/elsewhere/sessions/x",
            "",
        ] {
            assert_eq!(fix(same), same);
        }
    }
}
