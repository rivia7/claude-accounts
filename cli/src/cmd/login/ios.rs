//! 通过 Swipt 操控远程 iOS 设备完成 OAuth 登录（Claude Code、Codex、Antigravity 共用）：
//! - 配置存在 config.json 的 `ios` 一节，账号绑定按 `acct_id`（有邮箱时按小写邮箱，三种工具共用同一台 iPhone）；
//! - `@icloud.com` / `@me.com` / `@mac.com` 默认用 Safari，其余邮箱默认用 Chrome（可按账号覆盖）；
//! - 支持直接绑定 Swipt 设备名（本机 `swipt` 或经 `--ssh` 连控机 Mac），也支持配置外部解析器命令（`--resolver`，经 stdin/stdout JSON 解析设备与收尾还原，仓库内零私有清单）；
//! - 给账号的 Team 可以指定它在哪台手机上登录、怎么连那些手机（`cca team ios`，team/admin/ios.rs）：这台机器上自己绑定、自己配的照自己的，不然照 Team 的（`resolve_target`）；
//!   Team 写的设备解析程序，这台机器上同意过才运行（`cca ios import`，ios_import.rs），在手机接着的那台 Mac 上的经 SSH 用它（ios_over_ssh.rs）；
//! - 登录网址、state、Team 登录密码只经 `swipt repl run` 的内存 stdin 管道传入，绝不进命令行参数、环境变量、日志或临时明文参数。

use super::agy::{agy_code_problem, AGY_LOGGED_IN, AGY_LOGIN_URL};
use super::ios_agent::{self, Choice};
use super::ios_find::{locate, same_phone, Ask};
use super::ios_host::{own_problem, team_problem, Host, KEYS, OVER_SSH};
use super::ios_import::{clean_teams, forget_team, held_why, own_host, prep, state_of, teams_view, Prep, State};
use super::ios_over_ssh;
use super::ios_ssh::{key_problem, Link};
use super::{agy_login_target, ascii_only, login_code_re, login_hint_url, login_target, q_get};
use crate::cmd::table::need;
use crate::cmd::team::{team_hosts, team_password, team_phone, TeamPhone};
use crate::cmd::{arg, arity, fail_event, Cmd};
use crate::core::base::{EMAIL_RE, HOST_RE, RO, SSH_USER_RE};
use crate::core::ctx::{cfg_save, ctx};
use crate::core::model::{acct_id, adir, cfg_load, is_api, label_of, name_of, node_of, parse_key, table_load};
use crate::core::tool::{t, Kind, Tool};
use crate::py::fs::{self, load_quiet, save_json};
use crate::py::io;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::proc::{self, Cmd as Proc, Out, ProcError};
use crate::py::text::{self, sh_quote};
use crate::py::time::{strftime_local, time};
use crate::py::url::{parse_qsl, urlsplit};
use crate::py::{die, exit, Fail, R};
use crate::{dict, err, out, re};

/// 手机上跑的脚本：几个阶段都用的（最后一行起它）；登录从头走到尾的；看一眼、做一步的（ios_agent.rs）
const SWIPT_SCRIPT: &str = include_str!("ios_script.js");
const SWIPT_FLOW: &str = include_str!("ios_flow.js");
const SWIPT_STEP: &str = include_str!("ios_step.js");

/// 手机屏幕停在人机验证、两步验证或密码输入页，保持亮屏等用户确认后继续
pub const RC_NEED_HUMAN: i32 = 20;
/// 脚本没走完，看着手机屏幕的模型也许过得去：手机亮着停在那儿，可以请 Gemini 接着做（ios_agent.rs 的 `ios-assist`）
pub const RC_HELPER: i32 = 21;

/// `swipt-server hub` 默认监听端口（与 Swipt `hub.DefaultPort` 一致）
pub const DEFAULT_HUB_PORT: u16 = 8923;

pub const CMDS: &[Cmd] = &[
    Cmd::all("ios-setup", cmd_ios_setup),
    Cmd::all("ios-bind", cmd_ios_bind),
    Cmd::all("ios-auto", cmd_ios_auto),
    Cmd::all("ios-forget", cmd_ios_forget),
    Cmd::all("ios-import", super::ios_import::cmd_ios_import),
    Cmd::all("ios-status", cmd_ios_status),
    Cmd::all("ios-ready", cmd_ios_ready),
    Cmd::all("ios-test", cmd_ios_test),
    Cmd::all("ios-resolve", cmd_ios_resolve),
    Cmd::all("ios-run", cmd_ios_run),
    Cmd::all("ios-helpers", ios_agent::cmd_ios_helpers),
    Cmd::all("ios-assist", ios_agent::cmd_ios_assist),
    Cmd::all("ios-tool", ios_agent::cmd_ios_tool),
    Cmd::all("ios-remote", super::ios_remote::cmd_ios_remote),
    Cmd::all("ios-cleanup", cmd_ios_cleanup),
    Cmd::all("agy-ios-url", cmd_agy_ios_url),
    Cmd::all("agy-ios-check", cmd_agy_ios_check),
    Cmd::all("agy-ios-logged", cmd_agy_ios_logged),
];

/// 把设备显示名转成 Swipt CLI / `swipt-server hub` 共用的路径标识（如 `iPhone SE3-2` → `iPhone-SE3-2`）
pub fn hub_slug(name: &str) -> String {
    let cleaned = name.replace(['\'', '\u{2019}'], "");
    let mut parts = Vec::new();
    let mut cur = String::new();
    for ch in cleaned.chars() {
        if ch.is_ascii_alphanumeric() {
            cur.push(ch);
        } else if !cur.is_empty() {
            parts.push(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        parts.push(cur);
    }
    if parts.is_empty() {
        name.to_string()
    } else {
        parts.join("-")
    }
}

pub fn hub_port_problem(v: &str) -> Result<Option<u16>, String> {
    let s = text::strip(v);
    if s.is_empty() || s.eq_ignore_ascii_case("default") || s == "0" {
        return Ok(None);
    }
    if !re!(r"^[0-9]{1,5}$").matches(s) {
        return Err("Hub 端口是 1–65535 之间的数字（留空用默认 8923）".into());
    }
    let Some(n) = text::to_int(s).filter(|n| (1..=65535).contains(n)) else {
        return Err("Hub 端口是 1–65535 之间的数字（留空用默认 8923）".into());
    };
    Ok(Some(n as u16))
}

/// 按邮箱域名定默认浏览器：Apple 邮箱走 Safari，其余走 Chrome
pub fn default_browser_for(email: &str) -> &'static str {
    let domain = email.rsplit_once('@').map_or("", |(_, d)| d).to_ascii_lowercase();
    if matches!(domain.as_str(), "icloud.com" | "me.com" | "mac.com") {
        "safari"
    } else {
        "chrome"
    }
}

pub fn effective_browser(mode: &str, email: &str) -> &'static str {
    match mode {
        "safari" => "safari",
        "chrome" => "chrome",
        _ => default_browser_for(email),
    }
}

pub fn browser_label(browser: &str) -> &'static str {
    if browser == "safari" {
        "Safari"
    } else {
        "Chrome"
    }
}

/// 表单与命令行共用的字段校验（`py check ios_* 值`）：没问题返回空字符串
pub fn check_field(field: &str, value: &str) -> String {
    match field {
        "ios_device" => device_problem(value),
        "ios_ssh" => ssh_problem(value).err().unwrap_or_default(),
        "ios_path" => path_problem(value, "路径"),
        // Team 的（cca team ios）：在别的机器上用，路径要写全；私钥是这台机器上的文件，内容放进 Team 的配置
        "ios_dir" => team_problem("config_home", value),
        "ios_key" => key_problem(value),
        "ios_program" => team_problem("resolver", value),
        "ios_token_file" => team_problem("hub_token_file", value),
        "ios_hub_port" => hub_port_problem(value).err().unwrap_or_default(),
        "ios_browser" => {
            if matches!(value.to_ascii_lowercase().as_str(), "auto" | "safari" | "chrome") {
                String::new()
            } else {
                "浏览器只能写 auto、safari 或 chrome".into()
            }
        }
        _ => String::new(),
    }
}

pub fn device_problem(v: &str) -> String {
    let s = text::strip(v);
    if s.is_empty() {
        return "设备名不能为空".into();
    }
    if text::len(s) > 128 || !text::isprintable(s) || s.contains('\n') || s.contains('\r') || s.contains('\t') {
        return "设备名不超过 128 个可见字符，不能有换行或控制字符".into();
    }
    if s.starts_with('-') {
        return "设备名不能用 - 开头".into(); // 它是 swipt 命令行上的一个参数，会被当成选项
    }
    if re!(r"://[^/\s]*@").found(s) {
        return "设备标识里不能直接带访问令牌（先在 swipt 里配好设备别名，或用 --swipt-config 指定配置目录）".into();
    }
    String::new()
}

pub fn path_problem(v: &str, what: &str) -> String {
    let s = text::strip(v);
    if s.is_empty() {
        return String::new();
    }
    // |：表单的一项用它分开几栏（bash 的 ask_fields），预填时会断在那里
    if text::len(s) > 512 || !text::isprintable(s) || s.contains(['\n', '\r', '\t', '|']) {
        return format!("{what}格式不对（不能有控制字符、换行或者 |）");
    }
    String::new()
}

/// Team 里写的 Swipt 配置目录：手机接着的那台 Mac 上的完整路径，一台手机一个目录时能写 `*`；空的是不写
pub fn dir_problem(v: &str) -> String {
    let s = text::strip(v);
    let p = path_problem(s, "Swipt 配置目录");
    if !p.is_empty() {
        return p;
    }
    if !(s.is_empty() || s == "~" || s.starts_with('/') || s.starts_with("~/")) {
        return "Swipt 配置目录要写手机接着的那台 Mac 上的完整路径（/… 或者 ~/…）".into();
    }
    String::new()
}

/// 校验并拆开 `[user@]host[:port]` → `Ok((user_at_host, Option<u16>))`
pub fn ssh_problem(v: &str) -> Result<(String, Option<u16>), String> {
    let s = text::strip(v);
    if s.is_empty() {
        return Err("SSH 主机不能为空".into());
    }
    if s.chars().any(char::is_whitespace) || !text::isprintable(s) {
        return Err("SSH 地址写成 [用户@]主机[:端口]，不能有空格".into());
    }
    let (user, host_port) = match s.split_once('@') {
        Some((u, hp)) => {
            if !SSH_USER_RE.matches(u) {
                return Err("SSH 用户名只能有字母、数字、点、下划线和连字符".into());
            }
            (Some(u), hp)
        }
        None => (None, s),
    };
    let (host, port) = match host_port.rsplit_once(':') {
        Some((h, p)) if !h.contains(':') => {
            if !re!(r"^[0-9]{1,5}$").matches(p) {
                return Err("SSH 端口是 1–65535 之间的数字".into());
            }
            let Some(n) = text::to_int(p).filter(|n| (1..=65535).contains(n)) else {
                return Err("SSH 端口是 1–65535 之间的数字".into());
            };
            (h, Some(n as u16))
        }
        _ => (host_port, None),
    };
    let clean_host = host.strip_prefix('[').and_then(|h| h.strip_suffix(']')).unwrap_or(host);
    if clean_host.is_empty() || !HOST_RE.matches(clean_host) {
        return Err("SSH 主机写成 192.0.2.10 或主机名（不带 http:// 和路径）".into());
    }
    let target = match user {
        Some(u) => format!("{u}@{clean_host}"),
        None => clean_host.to_string(),
    };
    Ok((target, port))
}

pub fn ios_section(c: &Dict) -> Dict {
    c.dict("ios").unwrap_or_default()
}

pub fn str_field(d: &Dict, k: &str) -> String {
    d.str(k).map(|s| text::strip(&s).to_string()).filter(|s| !s.is_empty()).unwrap_or_default()
}

fn non_empty_v(s: &str) -> V {
    if s.is_empty() {
        V::None
    } else {
        V::from(s)
    }
}

fn port_field(d: &Dict, k: &str) -> Option<u16> {
    match d.get(k) {
        Some(V::Int(n)) if (1..=65535).contains(&n) => Some(n as u16),
        Some(V::Str(s)) => hub_port_problem(&s).ok().flatten(),
        _ => None,
    }
}

/// 登录时把手机的画面给人看（4.1.11 起，默认开；`cca ios setup --screen off` 关）。停下来要人验证时不管它，照样给看、给操作
pub fn screen_on(c: &Dict) -> bool {
    !matches!(ios_section(c).get("screen"), Some(V::Bool(false)))
}

/// `_gui state` 的 `config.ios_login`
pub fn defaults_view(c: &Dict) -> Dict {
    let sec = ios_section(c);
    let own = own_host(&sec);
    let accts = sec.dict("accounts").map_or(0, |a| a.len());
    let out = dict! {
        "configured" => Host { ssh_key: String::new(), ..own.clone() } != Host::default() || accts > 0,
        "auto" => !matches!(sec.get("auto"), Some(V::Bool(false))),
        "screen" => screen_on(c),
        "helper" => ios_agent::choice_view(&sec),
    };
    own.show(&out);
    out.set("teams", teams_view(&sec));
    out
}

/// 没写 `--ios` 时走不走手机：账号单独说了的照它的，这台机器上说了的（`cca ios auto`）照这台机器的，再照给账号的 Team 的，都没说是走
fn auto_of(sec: &Dict, entry: &Dict, team: Option<&TeamPhone>) -> bool {
    for d in [entry, sec] {
        if let Some(V::Bool(b)) = d.get("auto") {
            return b;
        }
    }
    !team.is_some_and(|x| x.manual)
}

/// `_gui state` 的账号 `ios_login`
pub fn account_view(c: &Dict, key: &str, tool: &Tool) -> Dict {
    let sec = ios_section(c);
    let own = own_host(&sec);
    let aid = acct_id(key, tool);
    let entry = sec.dict("accounts").and_then(|a| a.dict(&aid)).unwrap_or_default();
    let device = str_field(&entry, "device");
    let mode_raw = str_field(&entry, "browser").to_ascii_lowercase();
    let browser_mode = if matches!(mode_raw.as_str(), "safari" | "chrome") { mode_raw.as_str() } else { "auto" };
    let email = parse_key(key).1;
    let browser = effective_browser(browser_mode, &email);
    // 给这个账号的 Team 写的（cca team ios）：手机、怎么连。这台机器上单独绑定了的照绑定的，两边都告诉 App（绑定盖住了 Team 指定的，要看得出来）
    let given = team_phone(tool, &email);
    let named = given.as_ref().filter(|x| !x.device.is_empty());
    let first = prep(&sec, &own, given.as_ref());
    let (ready, source) = if !device.is_empty() {
        (true, "account")
    } else if named.is_some() {
        (first.held != Some(State::Missing), "team")
    } else if !first.resolver.is_empty() || first.held.is_some() {
        (first.held != Some(State::Missing), "resolver")
    } else {
        (false, "none")
    };
    let mut host = own_host(&entry).or(&own);
    let not_bound = matches!(source, "team" | "resolver");
    if let Some(x) = given.as_ref().filter(|_| not_bound) {
        host = host.or(&x.host.at(&host.ssh));
    }
    let used = if source == "team" { named.map(|x| x.device.clone()).unwrap_or_default() } else { device };
    dict! {
        "ready" => ready,
        "source" => source,
        "device" => non_empty_v(&used),
        "browser" => browser,
        "browser_mode" => browser_mode,
        "auto" => auto_of(&sec, &entry, given.as_ref()),
        "ssh" => non_empty_v(&host.ssh),
        "hub_port" => host.hub_port.map_or(V::None, |p| V::Int(i64::from(p))),
        "team" => named.map_or(V::None, |x| V::Dict(dict! { "name" => x.team.as_str(), "device" => x.device.as_str() })),
        "prepares" => not_bound && !first.resolver.is_empty(),
        "held" => first.held.filter(|_| not_bound).map_or(V::None, |s| V::from(s.name())),
    }
}

fn clean_ios_section(sec: &Dict) -> Option<Dict> {
    let out = Dict::new();
    // auto 说过「开」的也留着：Team 说不走手机时，照这台机器上说的
    if let Some(V::Bool(b)) = sec.get("auto") {
        out.set("auto", b);
    }
    if matches!(sec.get("screen"), Some(V::Bool(false))) {
        out.set("screen", false);
    }
    match ios_agent::choice(sec) {
        Choice::Ask => {}
        Choice::Off => out.set("helper", "off"),
        Choice::Account(id) => out.set("helper", id),
    }
    own_host(sec).put(&out);
    if let Some(teams) = clean_teams(sec) {
        out.set("teams", teams);
    }
    if let Some(accts) = sec.dict("accounts") {
        let kept = Dict::new();
        for (aid, entry) in accts.items() {
            let Some(d) = entry.as_dict() else { continue };
            let e = Dict::new();
            let dev = str_field(&d, "device");
            if !dev.is_empty() {
                e.set("device", dev);
            }
            let b = str_field(&d, "browser").to_ascii_lowercase();
            if matches!(b.as_str(), "safari" | "chrome") {
                e.set("browser", b);
            }
            Host { resolver: String::new(), ..own_host(&d) }.put(&e);
            if let Some(V::Bool(b)) = d.get("auto") {
                e.set("auto", b);
            }
            if !e.is_empty() {
                kept.set(aid, e);
            }
        }
        if !kept.is_empty() {
            out.set("accounts", kept);
        }
    }
    (!out.is_empty()).then_some(out)
}

pub fn save_ios_section(c: &Dict, sec: &Dict) -> R<()> {
    match clean_ios_section(sec) {
        Some(cleaned) => c.set("ios", cleaned),
        None => {
            c.pop("ios");
        }
    }
    cfg_save(c)
}

/// 命令行、表单里写的一项「怎么连」（KEYS）：写对了换上，空的是去掉
fn put_host_field(d: &Dict, k: &str, val: &str) -> R<()> {
    let p = if val.is_empty() { String::new() } else { own_problem(k, val) };
    if !p.is_empty() {
        return die(p);
    }
    d.set(k, val);
    Ok(())
}

/// `ios-setup [ssh=…] [ssh_key=…] [config_home=…] [resolver=…] [hub_port=…] [hub_token_file=…] [auto=on|off] [screen=on|off]
/// [helper=ask|off|<Gemini 账号>]`：只改写了的那几项；
/// `ios-setup show`：现在的（表单里预填）：一行一项，照 KEYS 的先后，没写的是空的；最后一行是哪几个 Team 写了这些设置（没有是空的）
pub fn cmd_ios_setup(args: &[String]) -> R<()> {
    let c = cfg_load()?;
    let sec = ios_section(&c);
    if matches!(args, [a] if a == "show") {
        let own = own_host(&sec);
        for k in KEYS {
            out!("{}", own.get(k));
        }
        out!("{}", team_hosts().iter().map(|x| format!("「{}」", x.team)).collect::<String>());
        return Ok(());
    }
    for a in args {
        let (k, sep, v) = text::partition(a, "=");
        if sep.is_empty() {
            return die(format!("ios-setup: 参数格式不对：{a}"));
        }
        let val = text::strip(v);
        match k {
            k if KEYS.contains(&k) => put_host_field(&sec, k, val)?,
            "auto" | "screen" => match val {
                "on" | "true" | "1" => sec.set(k, true),
                "off" | "false" | "0" => sec.set(k, false),
                _ => return die(format!("{k} 只能是 on 或 off")),
            },
            // 脚本没走完时请谁接着做（ios_agent.rs）
            "helper" => sec.set(k, ios_agent::parse_choice(val).map_err(Fail::Die)?),
            _ => return die(format!("ios-setup: 不认识的项：{k}")),
        }
    }
    save_ios_section(&c, &sec)
}

/// `ios-bind <账号键> <设备名> [browser=…] [ssh=…] [ssh_key=…] [config_home=…] [auto=on|off]`
pub fn cmd_ios_bind(args: &[String]) -> R<()> {
    if args.len() < 2 {
        return die("用法: ios-bind <账号> <设备>");
    }
    let (c, table, _) = ctx()?;
    let key = args[0].as_str();
    need(&table, key)?;
    if is_api(&table.at(key)) {
        return die(format!("{} 是第三方 API 账号，不用登录", label_of(key)));
    }
    let dev = text::strip(&args[1]);
    let p = device_problem(dev);
    if !p.is_empty() {
        return die(p);
    }
    let sec = ios_section(&c);
    let aid = acct_id(key, t());
    let accts = sec.dict("accounts").unwrap_or_default();
    let entry = accts.dict(&aid).unwrap_or_default();
    entry.set("device", dev);
    for a in &args[2..] {
        let (k, sep, v) = text::partition(a, "=");
        if sep.is_empty() {
            return die(format!("ios-bind: 参数格式不对：{a}"));
        }
        let val = text::strip(v);
        match k {
            "browser" => {
                let b = val.to_ascii_lowercase();
                if !b.is_empty() && !matches!(b.as_str(), "auto" | "safari" | "chrome") {
                    return die("浏览器只能写 auto、safari 或 chrome");
                }
                if matches!(b.as_str(), "safari" | "chrome") {
                    entry.set("browser", b);
                } else {
                    entry.pop("browser");
                }
            }
            k if k != "resolver" && KEYS.contains(&k) => put_host_field(&entry, k, val)?,
            "auto" => match val {
                "on" | "true" | "1" => entry.set("auto", true),
                "off" | "false" | "0" => entry.set("auto", false),
                "default" | "" => {
                    entry.pop("auto");
                }
                _ => return die("auto 只能是 on 或 off"),
            },
            _ => return die(format!("ios-bind: 不认识的项：{k}")),
        }
    }
    accts.set(aid, entry);
    sec.set("accounts", accts);
    save_ios_section(&c, &sec)
}

/// `ios-auto <on|off> [<账号键>]`
pub fn cmd_ios_auto(args: &[String]) -> R<()> {
    arity("ios-auto", args, 1, 2)?;
    let on = match args[0].as_str() {
        "on" => true,
        "off" => false,
        _ => return die("用法: ios auto <on|off> [--account 账号]"),
    };
    let acct = arg(args, 1, "");
    let (c, table, _) = ctx()?;
    let sec = ios_section(&c);
    if acct.is_empty() {
        sec.set("auto", on);
    } else {
        need(&table, acct)?;
        if is_api(&table.at(acct)) {
            return die(format!("{} 是第三方 API 账号，不用登录", label_of(acct)));
        }
        let aid = acct_id(acct, t());
        let accts = sec.dict("accounts").unwrap_or_default();
        let entry = accts.dict(&aid).unwrap_or_default();
        entry.set("auto", on);
        accts.set(aid, entry);
        sec.set("accounts", accts);
    }
    save_ios_section(&c, &sec)
}

/// `ios-forget [account <账号键> | default | team <Team>]`：default 只去掉「怎么连」那几项，绑定的手机、同意过的 Team 留着；team：不再运行它的设备解析程序
pub fn cmd_ios_forget(args: &[String]) -> R<()> {
    arity("ios-forget", args, 0, 2)?;
    let mode = arg(args, 0, "");
    let c = cfg_load()?;
    let sec = ios_section(&c);
    match mode {
        "" => {
            c.pop("ios");
            cfg_save(&c)
        }
        "default" => {
            let kept = Dict::new();
            for k in ["accounts", "teams"] {
                if let Some(d) = sec.dict(k).filter(|a| !a.is_empty()) {
                    kept.set(k, d);
                }
            }
            save_ios_section(&c, &kept)
        }
        "team" => forget_team(&c, arg(args, 1, "")),
        "account" => {
            let acct = arg(args, 1, "");
            if acct.is_empty() {
                return die("ios-forget: 缺少账号");
            }
            let table = table_load(t())?;
            need(&table, acct)?;
            let aid = acct_id(acct, t());
            if let Some(accts) = sec.dict("accounts") {
                accts.pop(&aid);
                sec.set("accounts", accts);
            }
            save_ios_section(&c, &sec)
        }
        _ => die(format!("ios-forget: 不认识的范围：{mode}")),
    }
}

/// 没写 `--ios` 时，照 Team 指定的手机登录以前先看它在不在：连它接着的那台 Mac 最多等这几秒
const PROBE_WAIT: u32 = 3;

/// `ios-ready <账号键>`：登录时是否默认直接走 iOS 远程设备：退出码 0 走，1 不走，3 本来该走、现在用不了（stdout 是原因）。
/// 手机是 Team 指定的、不经设备解析程序时，先看一眼它接着的 Mac 连得上、登记着它：Team 的配置发给每一台设备，有的在别的地方、有的没有那台 Mac
/// 的密钥，不能让它们就此登录不了（改用平常的方式，说一声）；Team 要先用它的设备解析程序、这台机器上还没同意的也是这样，那个程序在那台 Mac 上的先看
/// 那里有没有它。这台机器上自己绑定的、用这台机器上的解析程序的不看，和以前一样
pub fn cmd_ios_ready(args: &[String]) -> R<()> {
    arity("ios-ready", args, 1, 1)?;
    let (c, table, _) = ctx()?;
    let key = args[0].as_str();
    if !table.has(key) || is_api(&table.at(key)) {
        return exit(1);
    }
    let v = account_view(&c, key, t());
    let held = !v.at("held").is_none();
    if !v.truthy("auto") || !(v.truthy("ready") || held) {
        return exit(1);
    }
    let looked = if v.truthy("prepares") {
        program_there(&c, key)
    } else if held || v.str("source").as_deref() == Some("team") {
        resolve_target(&c, &table, Some(key), "", Resolve::Look(PROBE_WAIT)).map(|_| ())
    } else {
        Ok(())
    };
    match looked {
        Ok(()) => exit(0),
        Err(Fail::Die(why)) => {
            out!("{why}");
            exit(3)
        }
        Err(e) => Err(e),
    }
}

/// 登录这个账号要先经手机接着的那台 Mac 上的设备解析程序的：连得上那台 Mac、那里有它才行。程序在这台机器上的不看
fn program_there(c: &Dict, key: &str) -> R<()> {
    let sec = ios_section(c);
    let (own, team) = (own_host(&sec), team_phone(t(), &parse_key(key).1));
    let first = prep(&sec, &own, team.as_ref());
    if !first.over_ssh {
        return Ok(());
    }
    let entry = sec.dict("accounts").and_then(|a| a.dict(&acct_id(key, t()))).unwrap_or_default();
    let link = link_to_mac(&own_host(&entry).or(&own), team.as_ref());
    link.and_then(|x| ios_over_ssh::ready(&x, &first.resolver, PROBE_WAIT)).or_else(die)
}

/// 怎么连手机接着的那台 Mac：这台机器上自己配的，没配照 Team 说的；都没说是哪台的，ssh 是空的
fn link_to_mac(host: &Host, team: Option<&TeamPhone>) -> Result<Link, String> {
    let ssh = if host.ssh.is_empty() { team.map_or("", |x| x.host.ssh.as_str()) } else { &host.ssh };
    Link::to(ssh, &host.ssh_key, team)
}

/// `ios-status`：显示全局 Swipt 设置与当前工具各官方账号的绑定情况
pub fn cmd_ios_status(args: &[String]) -> R<()> {
    arity("ios-status", args, 0, 0)?;
    let (c, table, _) = ctx()?;
    let def = defaults_view(&c);
    let swipt_local = which_in_path("swipt");
    out!("iOS 远程设备登录（Swipt）：");
    out!(
        "  默认启用：{}",
        if def.truthy("auto") {
            "开启（绑定了设备、Team 指定了设备或配置了解析器的账号登录时走 iOS 设备）"
        } else {
            "关闭（仅带 --ios 时使用）"
        }
    );
    out!(
        "  登录时的手机画面：{}",
        if def.truthy("screen") {
            "开启（App 里直接看，终端里在浏览器打开；cca 操作时只能看）"
        } else {
            "关闭（停下来要人验证时照样给看、给操作）"
        }
    );
    let helper = def.dict("helper").unwrap_or_default();
    let who = match helper.str("mode").as_deref() {
        Some("off") => "不请 Gemini".to_string(),
        Some("account") => format!("请 Gemini 账号 {} 看着屏幕接着做", helper.str("name").unwrap_or_default()),
        _ => "问你要不要请 Gemini 接着做、用哪个账号".to_string(),
    };
    out!("  脚本没走完时：{who}（{} ios setup --helper <Gemini 账号>|ask|off）", t().cmd);
    match def.str("ssh") {
        Some(ssh) => out!("  控机连接：经 SSH {} {}", ssh, def.str("ssh_key").map_or(String::new(), |k| format!("（密钥 {k}）"))),
        None => out!("  控机连接：本机 swipt（{}）", swipt_local.as_deref().unwrap_or("PATH 里未找到 swipt")),
    }
    if let Some(ch) = def.str("config_home") {
        out!("  Swipt 配置目录：{ch}");
    }
    if let Some(res) = def.str("resolver") {
        out!("  设备解析器：{res}");
    }
    if def.get("hub_port").is_some_and(|v| v.truthy()) || def.str("hub_token_file").is_some() {
        let p = def.get("hub_port").and_then(|v| v.as_int()).unwrap_or(DEFAULT_HUB_PORT as i64);
        let tf = def.str("hub_token_file").unwrap_or_else(|| "~/.config/swipt/hub-token".into());
        out!("  Device Hub：端口 {p}（令牌 {tf}）");
    }
    let sec = ios_section(&c);
    for x in team_hosts() {
        let how = match state_of(&sec, &own_host(&sec), &x) {
            State::Used => "登录它给的账号时照它的".to_string(),
            State::Ask => format!("它的设备解析程序还没在这台机器上同意运行：{} ios import", t().cmd),
            State::Missing => "它的设备解析程序不在这台机器上，或者运行不了".to_string(),
            State::Own => format!("这台机器上自己配的优先；改用它的：{} ios import", t().cmd),
        };
        out!("  「{}」的设置：{}——{how}", x.team, x.say("没说手机接在哪台 Mac 上"));
    }
    let mut rows = Vec::new();
    for k in table.keys() {
        if is_api(&table.at(&k)) {
            continue;
        }
        let v = account_view(&c, &k, t());
        let src = v.str("source").unwrap_or_default();
        if &*src == "none" {
            continue;
        }
        let b = browser_label(&v.str("browser").unwrap_or_default());
        let dev = v.str("device").unwrap_or_default();
        let team = v.dict("team").map(|x| (x.str("name").unwrap_or_default(), x.str("device").unwrap_or_default()));
        let where_ = match (&*src, team) {
            ("account", Some((name, d))) if d != dev => format!("绑定设备 {dev}（「{name}」指定的是 {d}）"),
            ("account", _) => format!("绑定设备 {dev}"),
            ("team", Some((name, _))) => {
                let host = v.str("ssh").filter(|_| !v.truthy("prepares")).map_or(String::new(), |s| format!("，接在 {s}"));
                format!("「{name}」指定的 {dev}{host}")
            }
            _ => "由外部解析器按账号匹配".to_string(),
        };
        let where_ = match v.str("held").as_deref() {
            Some("ask") => format!("{where_}（现在用不了：Team 的设备解析程序还没在这台机器上同意运行）"),
            Some(_) => format!("{where_}（现在用不了：Team 的设备解析程序不在这台机器上）"),
            None => where_,
        };
        let auto_note = if v.truthy("auto") { "" } else { "（仅手动 --ios）" };
        rows.push(format!("  - {}：{where_} · {b}{auto_note}", label_of(&k)));
    }
    if rows.is_empty() {
        out!("  {}账号：还没有配置 iOS 设备的账号（用 `{} ios bind <账号> <设备名>` 绑定，或用 `{} ios setup --resolver <程序>` 配置自动解析；Team 给的账号由管理员指定：`cca team ios`）", t().label, t().cmd, t().cmd);
    } else {
        out!("  {}账号：", t().label);
        for r in rows {
            out!("{r}");
        }
    }
    Ok(())
}

fn which_in_path(bin: &str) -> Option<String> {
    let p = proc::getenv("PATH")?;
    for dir in p.split(':').filter(|d| !d.is_empty()) {
        let full = path::join(dir, bin);
        if path::isfile(&full) {
            return Some(full);
        }
    }
    None
}

/// 解析好的单次 iOS 设备连接会话（写进 0700 临时目录下的 0600 `ios.json`）
#[derive(Clone)]
pub struct Target {
    pub device: String,
    pub label: String,
    pub expected_name: String,
    pub browser: String,
    /// 怎么连手机接着的那台 Mac（ssh 是空的：手机就接在这台机器上）
    pub link: Link,
    pub config_home: String,
    pub hub_port: u16,
    pub hub_token_file: String,
    pub hub_device: String,
    /// 设备解析程序，没经它是空的；它在手机接着的那台 Mac 上（经 link 用它）
    pub resolver: String,
    pub over_ssh: bool,
    pub cleanup: bool,
    pub cleanup_state: V,
    pub email: String,
    pub tool_name: String,
    pub unlocked: bool,
    /// 这次登录里请过几回 Gemini 接着做（ios_agent.rs）；脚本停下时说的（`CCA_IOS_RESULT` 那一份），没请它、它也没做成时照它说；
    /// 请了才知道额度用完了的（账号编号 → 什么时候恢复，不知道是 0）
    pub helped: i64,
    pub left: V,
    pub spent: Dict,
}

impl Target {
    pub fn to_dict(&self) -> Dict {
        let d = dict! {
            "device" => self.device.as_str(),
            "label" => self.label.as_str(),
            "expected_name" => self.expected_name.as_str(),
            "browser" => self.browser.as_str(),
            "config_home" => self.config_home.as_str(),
            "hub_port" => if self.hub_port > 0 { V::Int(self.hub_port as i64) } else { V::None },
            "hub_token_file" => self.hub_token_file.as_str(),
            "hub_device" => self.hub_device.as_str(),
            "resolver" => self.resolver.as_str(),
            OVER_SSH => self.over_ssh,
            "cleanup" => self.cleanup,
            "cleanup_state" => self.cleanup_state.clone(),
            "email" => self.email.as_str(),
            "tool" => self.tool_name.as_str(),
            "unlocked" => self.unlocked,
            "helped" => self.helped,
            "left" => self.left.clone(),
            "spent" => self.spent.clone(),
        };
        self.link.put_in(&d);
        d
    }

    pub fn from_dict(d: &Dict) -> Target {
        Target {
            device: str_field(d, "device"),
            label: str_field(d, "label"),
            expected_name: str_field(d, "expected_name"),
            browser: {
                let b = str_field(d, "browser");
                if b == "safari" {
                    "safari".into()
                } else {
                    "chrome".into()
                }
            },
            link: Link::of(d),
            config_home: str_field(d, "config_home"),
            hub_port: port_field(d, "hub_port").unwrap_or(0),
            hub_token_file: str_field(d, "hub_token_file"),
            hub_device: str_field(d, "hub_device"),
            resolver: str_field(d, "resolver"),
            over_ssh: d.truthy(OVER_SSH),
            cleanup: d.truthy("cleanup"),
            cleanup_state: d.get("cleanup_state").unwrap_or(V::None),
            email: str_field(d, "email"),
            tool_name: str_field(d, "tool"),
            unlocked: d.truthy("unlocked"),
            helped: d.get("helped").and_then(|v| v.as_int()).unwrap_or(0),
            left: d.get("left").unwrap_or(V::None),
            spent: d.dict("spent").unwrap_or_default(),
        }
    }

    /// 设备解析程序准备过这台手机的话（它说了 `cleanup`），用完了告诉它还原
    fn restore(&self) {
        if !self.cleanup || self.resolver.is_empty() {
            return;
        }
        let _ = invoke_resolver(
            &self.resolver,
            self.over_ssh.then_some(&self.link),
            &dict! {
                "version" => 1,
                "op" => "cleanup",
                "tool" => self.tool_name.as_str(),
                "email" => self.email.as_str(),
                "device" => self.device.as_str(),
                "cleanup_state" => self.cleanup_state.clone(),
            },
        );
    }
}

/// 解析到哪一步
#[derive(Clone, Copy, PartialEq, Eq)]
enum Resolve {
    /// 登录、测试连接：要经设备解析程序的照样经它
    Full,
    /// 只看手机在哪（连控机最多等几秒）：不经设备解析程序（它要给手机换代理、改定位，几分钟）。手机只有它知道时没有结果
    Look(u32),
}

/// 这次用哪台手机、怎么连。先后：`--ios <设备>` 写的 → 这台机器上单独绑定的 → 给账号的 Team 指定的 → 设备解析程序按账号找。
/// - 写的、绑定的不经解析程序（和以前一样）；Team 指定的经它：配了它，就是要它先给手机对好代理和定位。请求里带着 Team 指定的设备（`device`），它给的
///   不是这一台就停下，不能在别的手机上登录；它没成也停下，不绕过它直接连；
/// - 解析程序用这台机器上配的，没配时用给账号的 Team 写的，这台机器上同意过才运行（ios_import.rs 的 `prep`）：还没同意也停下，不当没有它；Team 写明在手机
///   接着的那台 Mac 上的，经 SSH 去那里用它；
/// - 怎么连：照绑定时单独写的、这台机器上配的（`cca ios setup`），没写的几项照 Team 说的那台 Mac（ios_find.rs 的 `locate`、`Host::at`）。
fn resolve_target(c: &Dict, table: &Dict, key: Option<&str>, device_override: &str, how: Resolve) -> R<Target> {
    let sec = ios_section(c);
    let own = own_host(&sec);

    let (alias, email, node) = match key {
        Some(k) => {
            need(table, k)?;
            let v = table.at(k);
            if is_api(&v) {
                return die(format!("{} 是第三方 API 账号，不用登录", label_of(k)));
            }
            let (a, e) = parse_key(k);
            (a, e, node_of(&v).to_string())
        }
        None => (String::new(), String::new(), String::new()),
    };

    let entry = key.map(|k| acct_id(k, t())).and_then(|aid| sec.dict("accounts").and_then(|a| a.dict(&aid))).unwrap_or_default();
    let mode = str_field(&entry, "browser").to_ascii_lowercase();
    let mut host = own_host(&entry).or(&own);
    let mut hub_device = String::new();
    let mut browser = effective_browser(&mode, &email).to_string();
    let mut expected_name = String::new();
    let mut cleanup = false;
    let mut cleanup_state = V::None;
    let mut prepared_by = Link::default(); // 经它用的设备解析程序

    let explicit_dev = text::strip(device_override);
    let bound_dev = str_field(&entry, "device");
    let named = if explicit_dev.is_empty() { bound_dev } else { explicit_dev.to_string() };
    let team = key.and_then(|_| team_phone(t(), &email));
    let team_name = team.as_ref().map(|x| x.team.clone()).unwrap_or_default();
    let team_dev = team.as_ref().map(|x| x.device.clone()).unwrap_or_default();
    let first = if named.is_empty() { prep(&sec, &own, team.as_ref()) } else { Prep::default() };
    if let (Some(x), Some(held)) = (&team, first.held) {
        return die(held_why(x, held));
    }
    let (resolver, over_ssh) = (first.resolver, first.over_ssh);
    let find = |wanted: &str, look: bool, host: &Host| {
        locate(&Ask {
            wanted,
            look,
            ssh: &host.ssh,
            ssh_key: &host.ssh_key,
            config_home: &host.config_home,
            team: team.as_ref(),
            swipt_here: which_in_path("swipt").is_some(),
            wait: if let Resolve::Look(s) = how { s } else { 10 },
        })
    };

    let (device, label) = if !named.is_empty() || !team_dev.is_empty() && (resolver.is_empty() || how != Resolve::Full) {
        let by_team = named.is_empty();
        let wanted = if by_team { team_dev.as_str() } else { named.as_str() };
        let p = device_problem(wanted);
        if !p.is_empty() {
            return die(p);
        }
        let place = match find(wanted, by_team, &host) {
            Ok(x) => x,
            Err(why) if by_team => return die(format!("「{team_name}」指定在 {wanted} 上登录：{why}")),
            Err(why) => return die(why),
        };
        (host.ssh, host.config_home) = (place.ssh, place.config_home);
        (place.device.clone(), place.device)
    } else if !resolver.is_empty() && how == Resolve::Full {
        let req = dict! {
            "version" => 1,
            "op" => "resolve",
            "tool" => t().name,
            "key" => key.unwrap_or(""),
            "email" => email.as_str(),
            "alias" => alias.as_str(),
            "node" => node.as_str(),
        };
        if !team_dev.is_empty() {
            req.set("device", team_dev.as_str());
        }
        let link = match link_to_mac(&host, team.as_ref()) {
            Ok(x) => x,
            Err(why) => return die(why),
        };
        let mut program = "设备解析程序".to_string();
        if over_ssh {
            // 它就在那台 Mac 上：怎么连不用告诉它，这台机器上给账号起的名字也不带过去
            program = format!("手机接着的 {} 上的{program}", link.ssh);
            req.pop("key");
            req.pop("alias");
            prepared_by = link;
        } else if !link.ssh.is_empty() {
            // 它自己也要连手机接着的那台 Mac：cca 会用的地址、私钥告诉它，主机密钥先记下（它照平常的 known_hosts）
            req.set("ssh", link.ssh);
            if !link.key.is_empty() {
                req.set("ssh_key", path::expanduser(&link.key));
            }
        }
        // 它可能要给手机换代理、改定位，几分钟里没有别的动静：先说一声（App 的流程页显示 stderr 的最后一行）。Team 指定了的不用找，说是哪一台
        let whose = key.map_or_else(String::new, |k| format!("{} 的 ", name_of(k)));
        if team_dev.is_empty() {
            err!("• 正在找 {whose}iOS 设备：由{program}准备代理和定位，可能要几分钟…");
        } else {
            err!("• 正在准备 {whose}iOS 设备 {team_dev}：由{program}对好代理和定位，可能要几分钟…");
        }
        let resp = invoke_resolver(&resolver, over_ssh.then_some(&prepared_by), &req)?;
        if matches!(resp.get("ok"), Some(V::Bool(false))) {
            let msg = one_reason(&str_field(&resp, "error"));
            return die(if msg.is_empty() { "外部设备解析器返回失败".into() } else { msg });
        }
        let mut dev = str_field(&resp, "device");
        let p = device_problem(&dev);
        if !p.is_empty() {
            return die(format!("外部设备解析器返回的设备名无效：{p}"));
        }
        let lbl = {
            let l = str_field(&resp, "label");
            if l.is_empty() {
                dev.clone()
            } else {
                l
            }
        };
        expected_name = str_field(&resp, "expected_name");
        let rb = str_field(&resp, "browser").to_ascii_lowercase();
        if matches!(rb.as_str(), "safari" | "chrome") && !matches!(mode.as_str(), "safari" | "chrome") {
            browser = rb;
        }
        let mut said = own_host(&resp);
        if over_ssh {
            // 手机就接在它那台 Mac 上，怎么连这边知道：它写的是在那里看的
            (said.ssh, said.ssh_key) = (prepared_by.ssh.clone(), String::new());
        } else if !said.ssh.is_empty() {
            if let Err(m) = ssh_problem(&said.ssh) {
                return die(format!("外部设备解析器返回的 SSH 地址无效：{m}"));
            }
        }
        let placed = !said.config_home.is_empty();
        host = said.or(&host);
        cleanup = resp.truthy("cleanup");
        cleanup_state = resp.get("cleanup_state").unwrap_or(V::None);
        // 手机已经照它说的准备好了，却用不了：让它还原，再停下
        let undo = || {
            let d = dict! {
                "device" => str_field(&resp, "device"), "resolver" => resolver.as_str(), OVER_SSH => over_ssh, "email" => email.as_str(),
                "tool" => t().name, "cleanup" => cleanup, "cleanup_state" => cleanup_state.clone(),
            };
            prepared_by.put_in(&d);
            Target::from_dict(&d).restore();
        };
        let r_hdev = str_field(&resp, "hub_device");
        if !team_dev.is_empty() && ![&dev, &lbl, &expected_name, &r_hdev].iter().any(|x| same_phone(x, &team_dev)) {
            undo();
            return die(format!("「{team_name}」指定在 {team_dev} 上登录，设备解析程序给的却是 {lbl}：两边对不上，先改成一样的"));
        }
        // 它没说全的：接在哪台 Mac 上照 Team 的，在那台 Mac 上的它没说配置目录，或者配置目录还是一台手机一个的那种写法——看一眼手机登记在哪
        let unsaid = if over_ssh { !placed } else { host.ssh.is_empty() && team.as_ref().is_some_and(|x| !x.host.ssh.is_empty()) };
        if unsaid || host.config_home.contains('*') {
            match find(&dev, true, &host) {
                Ok(x) => (host.ssh, host.config_home, dev) = (x.ssh, x.config_home, x.device),
                Err(why) => {
                    undo();
                    return die(format!("设备解析程序给的是 {lbl}：{why}"));
                }
            }
        }
        if !r_hdev.is_empty() {
            let p = device_problem(&r_hdev);
            if !p.is_empty() {
                return die(format!("外部设备解析器返回的 hub_device 无效：{p}"));
            }
            hub_device = hub_slug(&r_hdev);
        }
        (dev, lbl)
    } else {
        let who = key.map_or_else(|| "当前命令".into(), name_of);
        return die(format!(
            "{who} 还没有配置对应的 iOS 设备：先运行 `{} ios bind {} <Swipt设备名>`，或带 `--ios <Swipt设备名>`",
            t().cmd,
            key.map_or("<账号>".into(), |k| sh_quote(&name_of(k)))
        ));
    };
    // 手机在哪台 Mac 上定下来了：那台就是 Team 说的时，没自己写的 Device Hub 照 Team 的
    if let Some(x) = &team {
        let theirs = x.host.at(&host.ssh);
        host = host.or(&Host { hub_port: theirs.hub_port, hub_token_file: theirs.hub_token_file, ..Host::default() });
    }

    let mut target = Target {
        device,
        label,
        expected_name,
        browser,
        link: prepared_by,
        config_home: host.config_home,
        hub_port: host.hub_port.unwrap_or(0),
        hub_token_file: host.hub_token_file,
        hub_device,
        resolver,
        over_ssh,
        cleanup,
        cleanup_state,
        email,
        tool_name: t().name.to_string(),
        unlocked: false,
        helped: 0,
        left: V::None,
        spent: Dict::new(),
    };
    match Link::to(&host.ssh, &host.ssh_key, team.as_ref()) {
        Ok(link) => target.link = link,
        Err(why) => {
            target.restore();
            return die(why);
        }
    }
    Ok(target)
}

fn proc_err_text(e: ProcError) -> String {
    match e {
        ProcError::Os(io) => io.to_string(),
        ProcError::Timeout { .. } => "等待超时".into(),
        ProcError::Interrupted => "已中断".into(),
    }
}

/// 外面的程序（设备解析程序、swipt、ssh）说的原因，缩成给人看的一句。Python 的 `subprocess` 把跑的整条命令写在异常里（ssh 的地址、密钥路径、
/// 远端的脚本，几千个字）：只留程序名；别的太长的去掉中间：开头说的是哪一步，结尾是最里面那层的原因
fn one_reason(said: &str) -> String {
    const MAX: usize = 300;
    let flat = said.split_whitespace().collect::<Vec<_>>().join(" ");
    let flat = re!(r"Command '(.*?)' (?:returned non-zero exit status (\d+)|timed out after ([\d.]+) seconds|died with (?:<[^>]*>|unknown signal \d+))\.?").sub_with(&flat, |m| {
        let cmd = m.g(1).trim_start_matches(['[', '\'', '"']);
        let prog = path::basename(cmd.split(['\'', '"', ' ']).next().unwrap_or(""));
        match (m.group(2), m.group(3)) {
            (Some(rc), _) => format!("{prog} 没有成功（退出码 {rc}）"),
            (_, Some(secs)) => format!("{prog} 过了 {secs} 秒还没完成"),
            _ => format!("{prog} 中途被结束了"),
        }
    });
    let chars: Vec<char> = flat.chars().collect();
    if chars.len() <= MAX {
        return flat;
    }
    let head = MAX * 2 / 3;
    let tail = chars.len() - (MAX - head - 1);
    chars[..head].iter().chain(&['…']).chain(&chars[tail..]).collect()
}

/// 设备解析程序一次最多跑多久（秒），找手机和收尾都按它。找手机时它要换代理、改定位，再在手机上测一遍出口；收尾时可能要把地区换回去，
/// 锁屏在最后。这些步骤自己的上限加起来就有七八分钟，而到点是直接杀掉它：手机会停在没锁屏的样子，所以要比它们都宽
const RESOLVER_WAIT: f64 = 600.0;

/// 在手机上登录一次最多走多久（秒），从打开登录页算起；到点停下来问人，按回车接着走。真手机上经邮件登录 Claude 走完要 117 秒，
/// 打开 App 之前的等待还要再加几秒。`CCA_IOS_LOGIN_WAIT` 可以改（5～900）
const LOGIN_WAIT: f64 = 180.0;

/// 叫设备解析程序：over 是手机接着的那台 Mac（它在那里），没有就是在这台机器上
fn invoke_resolver(resolver: &str, over: Option<&Link>, req: &Dict) -> R<Dict> {
    let payload = json::dumps(&V::Dict(req.clone()), json::LINE);
    let ran = if let Some(link) = over {
        ios_over_ssh::run(link, resolver, &payload, RESOLVER_WAIT)
    } else {
        let program = path::expanduser(resolver); // Team 写的是 `~/…`：各台机器的用户名不一样
        let proc = Proc::new([program.as_str()]).input(payload.as_bytes()).stdout(Out::Capture).stderr(Out::Capture);
        proc.timeout(RESOLVER_WAIT).run().map_err(|e| format!("运行设备解析器 {resolver} 失败：{}", proc_err_text(e)))
    };
    let done = match ran {
        Ok(d) => d,
        Err(why) => return die(why),
    };
    if done.rc != 0 {
        // 没说原因就退出的（多半是它自己崩了）：stderr 的最后一行，前面是调用栈
        let said = parse_last_json_dict(&done.out()).map_or_else(String::new, |d| one_reason(&str_field(&d, "error")));
        let why = if said.is_empty() { one_reason(last_line(&done.err())) } else { said };
        return die(format!("设备解析失败：{}", if why.is_empty() { format!("退出码 {}", done.rc) } else { why }));
    }
    let Some(doc) = parse_last_json_dict(&done.out()) else {
        return die(format!("设备解析器 {resolver} 没有输出有效的 JSON 对象"));
    };
    Ok(doc)
}

/// 最后一行有字的
fn last_line(s: &str) -> &str {
    text::strip(s).lines().last().unwrap_or("")
}

fn parse_last_json_dict(raw: &str) -> Option<Dict> {
    let trimmed = text::strip(raw);
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(V::Dict(d)) = json::loads(trimmed) {
        return Some(d);
    }
    for line in trimmed.lines().rev() {
        let l = text::strip(line);
        if l.starts_with('{') {
            if let Ok(V::Dict(d)) = json::loads(l) {
                return Some(d);
            }
        }
    }
    None
}

/// 经 SSH 让控机跑 swipt 的整条命令。sshd 把它交给登录 shell 的 `-c`（macOS 上是 zsh，也可能是 tcsh、fish），所以外面只有一个 `sh -c '…'`，
/// 里面的由 POSIX sh 解释：
/// - 非交互的 SSH 没有 Homebrew 的路径，补在 `PATH` 最后；
/// - 配置目录先 `export` 再运行：写成 `exec 变量=值 命令` 的话，shell 把「变量=值」当成要运行的程序（4.1.9 和以前带配置目录就连不上控机）。
///   `~/…` 说的是控机上的主目录，在那边展开；
/// - 脚本整份读齐了再给 swipt：swipt 启动时碰过 `process.stdin`，Node 就把管道设成非阻塞，`readFileSync(0)` 时后面的还在网络上就报 EAGAIN。
///   只放在 sh 的变量里、用它自带的 `printf` 写进管道：不落盘，不进命令行（`CFG` 里有 Team 给的登录密码）
fn remote_swipt_command(device: &str, config_home: &str) -> String {
    let dir = match config_home.strip_prefix("~/") {
        Some(rest) => format!("\"$HOME\"/{}", sh_quote(rest)),
        None if config_home == "~" => "\"$HOME\"".into(),
        None => sh_quote(config_home),
    };
    let set_dir = if config_home.is_empty() { String::new() } else { format!("XDG_CONFIG_HOME={dir}; export XDG_CONFIG_HOME; ") };
    let script = format!(
        "PATH=\"$PATH:/opt/homebrew/bin:/usr/local/bin\"; export PATH; {set_dir}\
         s=$(cat); printf '%s\\n' \"$s\" | swipt repl run -d {} -",
        sh_quote(device)
    );
    format!("exec sh -c {}", sh_quote(&script))
}

/// 交给 swipt 的整份脚本：照阶段（CFG 的 phase）带上要的那一份。只有注释的行、空行、每行开头的缩进不带：它要一次放得进一个管道（见 `remote_swipt_command`）
fn swipt_script(cfg: &Dict) -> String {
    let part = match cfg.str("phase").as_deref() {
        Some("start" | "collect") => SWIPT_FLOW,
        Some("step") => SWIPT_STEP,
        _ => "",
    };
    let lines = part.lines().chain(SWIPT_SCRIPT.lines()).map(str::trim_start);
    let code = lines.filter(|l| !l.is_empty() && !l.starts_with("//")).collect::<Vec<_>>().join("\n");
    format!("const CFG = {};\n{code}\n", json::dumps(&V::Dict(cfg.clone()), json::LINE))
}

fn run_swipt_repl(target: &Target, cfg_doc: &Dict, timeout_secs: f64) -> R<Dict> {
    let stdin_js = swipt_script(cfg_doc);
    let done = if target.link.ssh.is_empty() {
        let mut env = proc::environ();
        if !target.config_home.is_empty() {
            proc::env_set(&mut env, "XDG_CONFIG_HOME", &path::expanduser(&target.config_home));
        }
        match Proc::new(["swipt", "repl", "run", "-d", target.device.as_str(), "-"])
            .input(stdin_js.as_bytes())
            .stdout(Out::Capture)
            .stderr(Out::Capture)
            .env(env)
            .timeout(timeout_secs)
            .run()
        {
            Ok(d) => d,
            Err(e) => return die(format!("调用本机 swipt 操控 {} 失败：{}", target.label, proc_err_text(e))),
        }
    } else {
        let argv = match target.link.argv(10, remote_swipt_command(&target.device, &target.config_home)) {
            Ok(x) => x,
            Err(m) => return die(m),
        };
        let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        match Proc::new(refs).input(stdin_js.as_bytes()).stdout(Out::Capture).stderr(Out::Capture).timeout(timeout_secs).run() {
            Ok(d) => d,
            Err(e) => {
                return die(format!("经 SSH（{}）调用 swipt 操控 {} 失败：{}", target.link.ssh, target.label, proc_err_text(e)))
            }
        }
    };

    target.link.greet(&done.err());
    let out_str = done.out();
    for line in out_str.lines().rev() {
        if let Some(rest) = text::strip(line).strip_prefix("CCA_IOS_RESULT ") {
            if let Ok(V::Dict(d)) = json::loads(rest) {
                return Ok(d);
            }
        }
    }
    let tail = one_reason(last_line(&done.err()));
    let msg = if done.rc == 255 && !target.link.ssh.is_empty() {
        one_reason(&target.link.why(&done.err())) // ssh 自己没连上（255 是它的）
    } else if !tail.is_empty() {
        tail
    } else if done.rc != 0 {
        format!("swipt 退出码 {}", done.rc)
    } else {
        "swipt 没有返回结果".into()
    };
    die(format!("连接 iOS 设备 {} 失败：{msg}", target.label))
}

/// 没成的原因也记一条 `fail` 事件：App 的提示、失败页照它说，不然只写得出「cca 没有完成（退出码 1）」（bash 那边直接退出，不另外说）
pub fn tell_app(r: R<()>) -> R<()> {
    if let Err(Fail::Die(why)) = &r {
        fail_event("error", why);
    }
    r
}

/// `ios-test [<账号键>] [--device <设备>]`
pub fn cmd_ios_test(args: &[String]) -> R<()> {
    tell_app(ios_test(args))
}

fn ios_test(args: &[String]) -> R<()> {
    let mut acct = "";
    let mut dev = "";
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--device" => {
                if i + 1 >= args.len() {
                    return die("--device 后面要写设备名");
                }
                dev = &args[i + 1];
                i += 2;
            }
            s if s.starts_with("--device=") => {
                dev = &s["--device=".len()..];
                i += 1;
            }
            s if acct.is_empty() => {
                acct = s;
                i += 1;
            }
            other => return die(format!("用法: {} ios test [<账号>] [--device <设备>]（多出 {other}）", t().cmd)),
        }
    }
    let (c, table, _) = ctx()?;
    let target = resolve_target(&c, &table, (!acct.is_empty()).then_some(acct), dev, Resolve::Full)?;
    let cfg = dict! {
        "phase" => "probe",
        "expectedName" => if target.expected_name.is_empty() { V::None } else { V::from(target.expected_name.as_str()) },
    };
    let res = run_swipt_repl(&target, &cfg, 45.0);
    target.restore();
    let doc = res?;
    if doc.str("status").as_deref() != Some("ok") {
        let e = one_reason(&str_field(&doc, "error"));
        return die(format!("检测 iOS 设备 {} 失败：{}", target.label, if e.is_empty() { "未知错误" } else { &e }));
    }
    let name = doc.str("device").unwrap_or_else(|| target.label.clone().into());
    let model = str_field(&doc, "model");
    let os = str_field(&doc, "os");
    let locked = if doc.truthy("locked") { "已锁屏" } else { "已解锁" };
    let sys = match (model.is_empty(), os.is_empty()) {
        (false, false) => format!("{model}，iOS {os}，{locked}"),
        (false, true) => format!("{model}，{locked}"),
        (true, false) => format!("iOS {os}，{locked}"),
        (true, true) => locked.to_string(),
    };
    out!("✓ 已连上 iOS 设备 {}（{}）· 登录默认使用 {}", name, sys, browser_label(&target.browser));
    Ok(())
}

/// `ios-resolve <账号键> <会话文件> [<临时设备覆盖>]`：打印「设备名 · 浏览器」，会话配置写进 0600 文件
pub fn cmd_ios_resolve(args: &[String]) -> R<()> {
    tell_app(ios_resolve(args))
}

fn ios_resolve(args: &[String]) -> R<()> {
    arity("ios-resolve", args, 2, 3)?;
    let (key, session_file, dev_override) = (args[0].as_str(), args[1].as_str(), arg(args, 2, ""));
    let (c, table, _) = ctx()?;
    let target = resolve_target(&c, &table, Some(key), dev_override, Resolve::Full)?;
    save_json(session_file, &V::Dict(target.to_dict()), Some(0o600), true)?;
    out!("{} · {}", target.label, browser_label(&target.browser));
    Ok(())
}

/// 要先经设备解析程序（给手机换代理、改定位，几分钟）、手机是哪台却已经知道的（Team 指定的）：是哪台、怎么连，画面先照它开着，人就能看着它准备。
/// None 是用不着（不经解析程序的马上就找好了）、不知道、现在连不上：等 `ios-resolve` 的（它会说为什么）
pub fn peek(key: &str) -> Option<Target> {
    let (c, table, _) = ctx().ok()?;
    let v = account_view(&c, key, t());
    if v.str("source").as_deref() != Some("team") || !v.truthy("prepares") {
        return None;
    }
    resolve_target(&c, &table, Some(key), "", Resolve::Look(5)).ok()
}

fn validate_oauth_url(key: &str, raw_url: &str) -> R<(String, String)> {
    let hinted = login_hint_url(key, text::strip(raw_url))?;
    if t().kind == Kind::Agy {
        let Some(state) = agy_login_target(&hinted).filter(|s| !s.is_empty()) else {
            return die(format!("拿到的一行不是 {} 的登录网址，已停止", t().label));
        };
        Ok((hinted, state))
    } else {
        let Some((_, _, _, state)) = login_target(&hinted) else {
            return die(format!("拿到的一行不是 {} 的登录网址，已停止", t().label));
        };
        Ok((hinted, state))
    }
}

fn normalize_callback_result(oauth_url: &str, state: &str, raw_code: &str) -> Result<String, String> {
    let trimmed = text::strip(raw_code);
    if t().kind == Kind::Agy {
        let why = agy_code_problem(trimmed, state);
        if !why.is_empty() {
            return Err(why);
        }
        return Ok(trimmed.to_string());
    }
    let Some((_, _, _, expected_state)) = login_target(oauth_url) else {
        return Err("这次的登录网址格式不对".into());
    };
    let (mut code, mut got, mut err_code, mut why) = (None, None, None, None);
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        let q = urlsplit(trimmed).map(|u| parse_qsl(&u.query, true)).unwrap_or_default();
        let get = |k: &str| q_get(&q, k).map(str::to_string);
        (code, got, err_code, why) = (get("code"), get("state"), get("error"), get("error_description"));
    } else if trimmed.contains('#') {
        let (c, _, g) = text::partition(trimmed, "#");
        (code, got) = (Some(c.to_string()), Some(g.to_string()));
    }
    if let Some(ec) = err_code.filter(|e| !e.is_empty()) {
        if got.as_deref() == Some(expected_state.as_str()) {
            let said = why.filter(|w| !w.is_empty()).unwrap_or(ec);
            return Err(format!("登录页说没有登录成功：{}", ascii_only(&said, Some('?'), 200)));
        }
    }
    let (Some(c), Some(g)) = (code, got) else {
        return Err("手机浏览器提取到的回调里没有完整的 code 与 state".into());
    };
    if !login_code_re(&c) || !login_code_re(&g) {
        return Err("手机浏览器提取到的授权码格式不对".into());
    }
    if g != expected_state {
        return Err("手机浏览器返回的 state 与本次登录不符（可能读到了旧页面）".into());
    }
    Ok(format!("{c}#{g}"))
}

/// 一次登录里在手机上跑脚本都要的（登录走到底的、一步一步接着做的都是）
pub struct Login {
    pub target: Target,
    session_file: String,
    url: String,
    state: String,
    password: Option<String>,
    /// 拿到授权码不马上锁屏：正开着手机画面，先把画面结束了，再 `ios-run … lock`（不然录屏的那条通知留到下一次解锁时弹出来，挡着那时的操作）
    keep: bool,
    /// 这一次的登录什么时候作废（没有时限的是无穷大）
    pub ends: f64,
}

impl Login {
    pub fn open(key: &str, url_file: &str, session_file: &str, keep: bool) -> R<Login> {
        let target = session_target(session_file)?;
        let raw_url = fs::read_text(url_file).map_err(|e| Fail_to_die("读不到本次登录网址", e))?;
        let (url, state) = validate_oauth_url(key, &raw_url)?;
        let password = if !target.email.is_empty() && !t().pw_host.is_empty() {
            team_password(t(), &target.email.to_lowercase()).map(|tp| tp.password)
        } else {
            None
        };
        Ok(Login { target, session_file: session_file.into(), url, state, password, keep, ends: ios_agent::ends(url_file) })
    }

    /// 说给别人听的话里不能有的（登录网址、state、密码）换掉
    pub fn hide(&self, said: &str) -> String {
        let secrets = [Some(self.url.as_str()), Some(self.state.as_str()), self.password.as_deref()];
        secrets.into_iter().flatten().filter(|s| !s.is_empty()).fold(said.to_string(), |s, x| s.replace(x, "…"))
    }

    pub fn save(&self) {
        let _ = save_json(&self.session_file, &V::Dict(self.target.to_dict()), Some(0o600), true);
    }

    /// 哪台手机、用哪个浏览器
    pub fn place(&self) -> String {
        format!("{}（{}）", self.target.label, browser_label(&self.target.browser))
    }

    /// 在手机上跑一次脚本，最多等 secs 秒。more：这个阶段（phase）另外要的
    pub fn run(&mut self, phase: &str, more: Dict, secs: f64) -> R<Dict> {
        let cfg = dict! {
            "phase" => phase,
            "tool" => t().name,
            "email" => self.target.email.as_str(),
            "url" => self.url.as_str(),
            "state" => self.state.as_str(),
            "browser" => self.target.browser.as_str(),
            "expectedName" => expected(&self.target),
            "password" => self.password.as_deref().map_or(V::None, V::from),
            "lockOnDone" => !self.keep,
        };
        for (k, v) in more.items() {
            cfg.set(k, v);
        }
        if !self.target.unlocked {
            self.target.unlocked = true;
            self.save();
        }
        run_swipt_repl(&self.target, &cfg, secs)
    }

    /// 脚本说的结果：拿到了授权码的打印它；停下来要人的（手机亮着停在那一页）退出码 20，打印为什么停下，有时限的再打印人最晚几点要做完；别的是没成
    pub fn finish(&mut self, doc: &Dict) -> R<()> {
        match doc.str("status").as_deref() {
            Some("ok") => {
                self.target.unlocked = self.keep;
                self.save();
                match normalize_callback_result(&self.url, &self.state, &str_field(doc, "code")) {
                    Ok(code) => {
                        out!("{code}");
                        Ok(())
                    }
                    Err(why) => die(why),
                }
            }
            Some("need_human") => {
                let why = why_stopped(doc);
                err!("• {}：{why}", self.place());
                out!("{}", why.replace('\n', " "));
                if self.ends.is_finite() {
                    out!("{}", strftime_local("%H:%M", self.ends));
                }
                exit(RC_NEED_HUMAN)
            }
            _ => die(format!("在 {} 上完成登录失败：{}", self.place(), why_stopped(doc))),
        }
    }
}

/// 脚本为什么停下（没走完、停下来要人的）：给人看的一句
pub fn why_stopped(doc: &Dict) -> String {
    let (said, usual) = match doc.str("status").as_deref() {
        Some("need_human") => (str_field(doc, "detail"), "请在手机屏幕上完成验证后继续"),
        _ => (one_reason(&str_field(doc, "error")), "未知错误"),
    };
    if said.is_empty() {
        usual.into()
    } else {
        said
    }
}

fn expected(target: &Target) -> V {
    non_empty_v(&target.expected_name)
}

/// 会话文件里记着的手机
pub fn session_target(session_file: &str) -> R<Target> {
    match load_quiet(session_file) {
        Some(V::Dict(d)) => Ok(Target::from_dict(&d)),
        _ => die("找不到本次 iOS 登录会话状态"),
    }
}

/// `ios-run <账号键> <url_file> <session_file> <start|collect|lock> [keep]`。keep：见 `Login::keep`。脚本没走完、可以请 Gemini 接着做的退出码是
/// RC_HELPER（为什么停下记在会话文件里，没请它的话 `ios-assist … -` 照着说）
pub fn cmd_ios_run(args: &[String]) -> R<()> {
    tell_app(ios_run(args))
}

fn ios_run(args: &[String]) -> R<()> {
    arity("ios-run", args, 4, 5)?;
    let (key, url_file, session_file, phase) = (args[0].as_str(), args[1].as_str(), args[2].as_str(), args[3].as_str());
    if !matches!(phase, "start" | "collect" | "lock") {
        return die(format!("ios-run: 不认识的阶段：{phase}"));
    }
    if phase == "lock" {
        let mut target = session_target(session_file)?;
        let _ = run_swipt_repl(&target, &dict! { "phase" => "lock", "expectedName" => expected(&target) }, 30.0);
        target.unlocked = false;
        let _ = save_json(session_file, &V::Dict(target.to_dict()), Some(0o600), true);
        return Ok(());
    }
    let mut login = Login::open(key, url_file, session_file, arg(args, 4, "") == "keep")?;
    let wait_secs: f64 = proc::getenv("CCA_IOS_LOGIN_WAIT")
        .and_then(|s| text::to_float(&s))
        .filter(|v| *v >= 5.0 && *v <= 900.0)
        .unwrap_or(LOGIN_WAIT);
    let doc = login.run(phase, dict! { "timeoutMs" => (wait_secs * 1000.0) as i64 }, wait_secs + 45.0)?;
    if doc.truthy("stuck") {
        match ios_agent::may_help(key, &login) {
            Ok(()) => {
                err!("• {}：脚本没走完：{}", login.place(), why_stopped(&doc));
                login.target.left = V::Dict(doc);
                login.save();
                return exit(RC_HELPER);
            }
            Err(out) if !out.is_empty() => err!("• 这次请不了 Gemini 接着做：{out}"),
            Err(_) => {}
        }
    }
    login.finish(&doc)
}

#[allow(non_snake_case)]
fn Fail_to_die(prefix: &str, e: crate::py::Fail) -> crate::py::Fail {
    crate::py::Fail::Die(format!("{prefix}：{e}"))
}

/// `ios-cleanup <session_file>`：登录结束（成功、失败或取消）时确保手机锁屏并回调外部解析器的环境还原
pub fn cmd_ios_cleanup(args: &[String]) -> R<()> {
    arity("ios-cleanup", args, 1, 1)?;
    let session_file = args[0].as_str();
    let Some(V::Dict(sd)) = load_quiet(session_file) else {
        return Ok(());
    };
    let target = Target::from_dict(&sd);
    if target.unlocked {
        let _ = run_swipt_repl(&target, &dict! { "phase" => "lock", "expectedName" => expected(&target) }, 30.0);
    }
    target.restore();
    let _ = std::fs::remove_file(session_file);
    Ok(())
}

/// `agy-ios-url <账号键> <log_file> <url_file>`：从 agy 的登录输出里提取 Google OAuth 地址、补齐 login_hint 并写入 0600 文件
pub fn cmd_agy_ios_url(args: &[String]) -> R<()> {
    arity("agy-ios-url", args, 3, 3)?;
    let (key, log_file, url_file) = (args[0].as_str(), args[1].as_str(), args[2].as_str());
    let Ok(log) = fs::read_text(log_file) else {
        return exit(1);
    };
    let Some(m) = AGY_LOGIN_URL.search(&log) else {
        return exit(1);
    };
    let url = login_hint_url(key, m.g(0))?;
    if agy_login_target(&url).is_none() {
        return exit(1);
    }
    fs::put(url_file, url.as_bytes(), 0o600)?;
    Ok(())
}

/// `agy-ios-check <url_file>`：核对 stdin 传入的 Antigravity 授权码或回调网址（0 合格；2 不合格，原因打到 stderr）
pub fn cmd_agy_ios_check(args: &[String]) -> R<()> {
    arity("agy-ios-check", args, 1, 1)?;
    let url = fs::read_text(&args[0]).unwrap_or_default();
    let state = agy_login_target(text::strip(&url)).unwrap_or_default();
    let code = text::strip(&io::read_stdin_text()).to_string();
    let why = agy_code_problem(&code, &state);
    if !why.is_empty() {
        err!("{why}");
        return exit(2);
    }
    Ok(())
}

/// `agy-ios-logged <账号键> <log_file>`：若 agy 输出了 `Logged in as <邮箱>`，和 `cmd_agy_login` 一样记入 `agy-login.json`
pub fn cmd_agy_ios_logged(args: &[String]) -> R<()> {
    arity("agy-ios-logged", args, 2, 2)?;
    let (key, log_file) = (args[0].as_str(), args[1].as_str());
    let Ok(log) = fs::read_text(log_file) else {
        return Ok(());
    };
    for line in log.lines() {
        let trimmed = line.trim_end_matches('\r');
        if let Some(email) = AGY_LOGGED_IN.search(trimmed).map(|m| m.g(1)).filter(|e| EMAIL_RE.matches(e)) {
            if !*RO {
                let j = dict! { "email" => email, "at" => time() as i64 };
                save_json(&path::join(&adir(key), "agy-login.json"), &V::Dict(j), Some(0o600), true)?;
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::tool::{agy, claude, codex, Using};

    #[test]
    fn browser_routing_follows_icloud_and_override_rules() {
        assert_eq!(default_browser_for("alice@icloud.com"), "safari");
        assert_eq!(default_browser_for("ALICE@ME.COM"), "safari");
        assert_eq!(default_browser_for("bob@mac.com"), "safari");
        assert_eq!(default_browser_for("carol@gmail.com"), "chrome");
        assert_eq!(default_browser_for("dave@example.com"), "chrome");
        assert_eq!(default_browser_for(""), "chrome");

        assert_eq!(effective_browser("auto", "alice@icloud.com"), "safari");
        assert_eq!(effective_browser("chrome", "alice@icloud.com"), "chrome");
        assert_eq!(effective_browser("safari", "carol@gmail.com"), "safari");
    }

    #[test]
    fn field_validators_reject_embedded_tokens_and_bad_ssh() {
        assert_eq!(device_problem("iPhone SE3-1"), "");
        assert_eq!(device_problem("192.0.2.10:8080"), "");
        assert!(!device_problem("").is_empty());
        assert!(!device_problem("http://secret-token@192.0.2.10:8080").is_empty());
        assert!(!device_problem("bad\ndevice").is_empty());
        assert!(!device_problem("-o").is_empty(), "它是 swipt 命令行上的一个参数");

        assert_eq!(ssh_problem("ops@192.0.2.10").unwrap(), ("ops@192.0.2.10".into(), None));
        assert_eq!(ssh_problem("ops@mac.example.com:2222").unwrap(), ("ops@mac.example.com".into(), Some(2222)));
        assert_eq!(ssh_problem("192.0.2.10:22").unwrap(), ("192.0.2.10".into(), Some(22)));
        assert!(ssh_problem("http://192.0.2.10").is_err());
        assert!(ssh_problem("ops@192.0.2.10:99999").is_err());
        assert!(ssh_problem("bad user@192.0.2.10").is_err());

        assert_eq!(hub_slug("iPhone SE3-2"), "iPhone-SE3-2");
        assert_eq!(hub_slug("Alice’s iPhone"), "Alices-iPhone");
        assert_eq!(hub_slug("iPhone-SE3-11"), "iPhone-SE3-11");
        assert_eq!(hub_port_problem("").unwrap(), None);
        assert_eq!(hub_port_problem("default").unwrap(), None);
        assert_eq!(hub_port_problem("8923").unwrap(), Some(8923));
        assert!(hub_port_problem("70000").is_err());
        assert!(hub_port_problem("abc").is_err());
    }

    #[test]
    fn account_and_defaults_views_share_bindings_across_tools_by_email() {
        let key = "工作(alice@icloud.com)";
        let aid = acct_id(key, claude());
        assert_eq!(aid, acct_id(key, codex()));
        assert_eq!(aid, acct_id(key, agy()));

        let accts = Dict::new();
        accts.set(aid.as_str(), dict! { "device" => "iPhone-1" });
        let c = dict! {
            "ios" => dict! {
                "ssh" => "ops@192.0.2.10:22",
                "accounts" => accts,
            }
        };
        let def = defaults_view(&c);
        assert!(def.truthy("configured"));
        assert!(def.truthy("auto"));
        assert_eq!(def.str("ssh").as_deref(), Some("ops@192.0.2.10:22"));

        for tool in [claude(), codex(), agy()] {
            let v = account_view(&c, key, tool);
            assert!(v.truthy("ready"));
            assert_eq!(v.str("source").as_deref(), Some("account"));
            assert_eq!(v.str("device").as_deref(), Some("iPhone-1"));
            assert_eq!(v.str("browser").as_deref(), Some("safari"));
            assert_eq!(v.str("browser_mode").as_deref(), Some("auto"));
            assert!(v.truthy("auto") && !v.truthy("prepares") && v.at("held").is_none());
        }
    }

    #[test]
    fn callback_normalization_checks_state_for_all_three_tools() {
        {
            let _u = Using::tool(claude());
            let oauth = "https://claude.ai/oauth/authorize?response_type=code&client_id=c&code_challenge=ch&redirect_uri=http%3A%2F%2Flocalhost%3A54321%2Fcallback&state=st_123";
            assert_eq!(
                normalize_callback_result(oauth, "st_123", "http://localhost:54321/callback?code=good_abc&state=st_123").unwrap(),
                "good_abc#st_123"
            );
            assert_eq!(normalize_callback_result(oauth, "st_123", "good_abc#st_123").unwrap(), "good_abc#st_123");
            assert!(normalize_callback_result(oauth, "st_123", "good_abc#wrong_state").is_err());
        }
        {
            let _u = Using::tool(agy());
            let oauth = "https://accounts.google.com/o/oauth2/v2/auth?response_type=code&client_id=c&code_challenge=ch&redirect_uri=https%3A%2F%2Fantigravity.google%2Foauth-callback&state=ag_456";
            assert_eq!(
                normalize_callback_result(oauth, "ag_456", "https://antigravity.google/oauth-callback?code=good_xyz&state=ag_456")
                    .unwrap(),
                "https://antigravity.google/oauth-callback?code=good_xyz&state=ag_456"
            );
            assert!(normalize_callback_result(
                oauth,
                "ag_456",
                "https://antigravity.google/oauth-callback?code=good_xyz&state=wrong"
            )
            .is_err());
        }
    }

    /// 一台假的控机：`bin/swipt` 是这一段 sh。返回（临时目录，PATH，主目录）
    fn control_mac(swipt: &str) -> (fs::TempDir, String, String) {
        let d = fs::TempDir::new().unwrap();
        let (bin, home) = (path::join(&d.path, "bin"), path::join(&d.path, "home"));
        std::fs::create_dir(&bin).unwrap();
        std::fs::create_dir(&home).unwrap();
        fs::put(&path::join(&bin, "swipt"), format!("#!/bin/sh\n{swipt}\n").as_bytes(), 0o700).unwrap();
        (d, format!("{bin}:/usr/bin:/bin"), home)
    }

    /// 4.1.10 把设备解析程序说的原样给人看：它带出来的整条 ssh 命令有两千多个字，真正的原因在最后
    #[test]
    fn outside_reasons_become_one_sentence() {
        let script = "import os\\nprint(1)\\n".repeat(120);
        let ssh = format!("['/usr/bin/ssh', '-i', '/Users/x/.ssh/example', 'ops@192.0.2.10', \"python3 -c '{script}'\"]");
        let said = |end: &str| one_reason(&format!("SE3-7 准备没有成功：Command '{ssh}' {end}"));
        assert_eq!(said("returned non-zero exit status 1."), "SE3-7 准备没有成功：ssh 没有成功（退出码 1）");
        assert_eq!(said("timed out after 75 seconds"), "SE3-7 准备没有成功：ssh 过了 75 秒还没完成");
        assert_eq!(said("died with <Signals.SIGKILL: 9>."), "SE3-7 准备没有成功：ssh 中途被结束了");
        assert_eq!(
            one_reason("Command 'ssh -p 22 ops@192.0.2.10 true' returned non-zero exit status 255."),
            "ssh 没有成功（退出码 255）"
        );
        // 本来就是一句话的原样
        for s in ["SE3-7 的定位没有对齐", "unlock: the device was not unlocked: context deadline exceeded", ""] {
            assert_eq!(one_reason(s), s);
        }
        assert_eq!(one_reason("  第一行\n\t第二行  \n"), "第一行 第二行");
        let long = one_reason(&format!("地区没有对齐：{}最后的原因", "很长的话".repeat(200)));
        assert_eq!(long.chars().count(), 300);
        assert!(long.starts_with("地区没有对齐：很长") && long.ends_with("最后的原因") && long.contains('…'), "{long}");
        assert_eq!(
            last_line(
                "Traceback (most recent call last):\n  File \"x.py\", line 3\nModuleNotFoundError: No module named 'google'\n\n"
            ),
            "ModuleNotFoundError: No module named 'google'"
        );
        assert_eq!(last_line(" \n"), "");
    }

    /// 控机的 sshd 把命令交给登录 shell 的 `-c`：这台机器上有的每种 shell 都真的跑一遍，设备名、配置目录、脚本要原样到 swipt 手里
    #[test]
    fn remote_command_reaches_swipt_through_every_login_shell() {
        let (_d, path_env, home) = control_mac(r#"printf '%s|' "$#" "$@" "${XDG_CONFIG_HOME-unset}"; exec cat"#);
        let odd = "/Users/ops/a b/c'd\"e $HOME `id` *!";
        let in_home = path::join(&home, ".config/swipt se3");
        let cases = [
            ("iPhone-SE3-1", "", "unset"),
            ("iPhone-SE3-1", "/Users/ops/.config/swipt-se3/cli/UDID", "/Users/ops/.config/swipt-se3/cli/UDID"),
            ("小明's iPhone (2)", odd, odd),
            ("iPhone-SE3-1", "~/.config/swipt se3", in_home.as_str()),
            ("iPhone-SE3-1", "~", home.as_str()),
        ];
        let js = "const CFG = {\"password\": \"p'w$HOME`id`%s%%\\\\n中文\"};\n\n  print(CFG);\n";
        let shells = ["/bin/sh", "/bin/bash", "/bin/zsh", "/bin/dash", "/bin/ksh", "/bin/tcsh"];
        for shell in shells.into_iter().filter(|s| path::isfile(s)) {
            for (device, dir, want) in cases {
                let env = vec![("HOME".to_string(), home.clone()), ("PATH".to_string(), path_env.clone())];
                let cmd = remote_swipt_command(device, dir);
                let done = Proc::new([shell, "-c", cmd.as_str()]).env(env).input(js).capture().run().unwrap();
                assert_eq!((done.rc, done.out()), (0, format!("5|repl|run|-d|{device}|-|{want}|{js}")), "{shell}: {}", done.err());
            }
        }
    }

    /// 脚本隔着网络一段一段到，swipt 的 Node 又把 stdin 设成了非阻塞（假的照着来：有数据了才开始读，读的时候没有就报 EAGAIN）：要等齐了再给它
    #[test]
    fn remote_command_gives_swipt_the_script_only_once_it_is_complete() {
        use std::io::Write;
        if !path::isfile("/usr/bin/perl") {
            return; // 假的 swipt 要用它设 O_NONBLOCK
        }
        let (_d, path_env, home) = control_mac(
            r#"exec perl -MFcntl -e 'fcntl(STDIN, F_SETFL, fcntl(STDIN, F_GETFL, 0) | O_NONBLOCK);
            my $in = ""; vec($in, 0, 1) = 1; select($in, undef, undef, 60); select(undef, undef, undef, 0.6);
            while (1) { defined(my $n = sysread(STDIN, my $b, 65536)) or die "EAGAIN\n"; $n or exit 0; syswrite(STDOUT, $b) }'"#,
        );
        // 写的那一头要能一次放完：macOS、Linux 的管道最多 64 KB，再大就得换个办法（分几次读，中间又会没有数据）
        let scripts = ["probe", "step", "start"].map(|phase| swipt_script(&dict! { "phase" => phase }));
        assert!(scripts.iter().all(|js| js.len() < 60_000), "手机上的脚本太大了，一个管道放不下：{:?}", scripts.map(|js| js.len()));
        let js = swipt_script(&dict! { "phase" => "start" });
        let over_a_slow_network = |cmd: &str, gives_up: bool| {
            let mut c = std::process::Command::new("/bin/sh");
            c.args(["-c", cmd]).env("HOME", &home).env("PATH", &path_env);
            let pipe = std::process::Stdio::piped;
            let mut kid = c.stdin(pipe()).stdout(pipe()).stderr(pipe()).spawn().unwrap();
            let mut to = kid.stdin.take().unwrap();
            to.write_all(&js.as_bytes()[..14_000]).unwrap();
            if gives_up {
                kid.wait().unwrap(); // 余下的还没到，它自己先退出：不靠掐时间，机器再忙也是这样
            } else {
                std::thread::sleep(std::time::Duration::from_millis(300));
            }
            let _ = to.write_all(&js.as_bytes()[14_000..]);
            drop(to);
            let out = kid.wait_with_output().unwrap();
            (String::from_utf8_lossy(&out.stderr).into_owned(), out.stdout == js.as_bytes())
        };
        assert_eq!(over_a_slow_network("exec swipt", true), ("EAGAIN\n".into(), false)); // 直接给它就是这样
        assert_eq!(over_a_slow_network(&remote_swipt_command("iPhone-SE3-1", "/cfg"), false), (String::new(), true));
    }
}
