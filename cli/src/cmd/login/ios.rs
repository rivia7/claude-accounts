//! 通过 Swipt 操控远程 iOS 设备完成 OAuth 登录（Claude Code、Codex、Antigravity 共用）：
//! - 配置存在 config.json 的 `ios` 一节，账号绑定按 `acct_id`（有邮箱时按小写邮箱，三种工具共用同一台 iPhone）；
//! - `@icloud.com` / `@me.com` / `@mac.com` 默认用 Safari，其余邮箱默认用 Chrome（可按账号覆盖）；
//! - 支持直接绑定 Swipt 设备名（本机 `swipt` 或经 `--ssh` 连控机 Mac），也支持配置外部解析器命令（`--resolver`，经 stdin/stdout JSON 解析设备与收尾还原，仓库内零私有清单）；
//! - 登录网址、state、Team 登录密码只经 `swipt repl run` 的内存 stdin 管道传入，绝不进命令行参数、环境变量、日志或临时明文参数。

use super::agy::{agy_code_problem, AGY_LOGGED_IN, AGY_LOGIN_URL};
use super::{agy_login_target, ascii_only, login_code_re, login_hint_url, login_target, q_get};
use crate::cmd::table::need;
use crate::cmd::team::team_password;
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
use crate::py::time::time;
use crate::py::url::{parse_qsl, urlsplit};
use crate::py::{die, exit, Fail, R};
use crate::{dict, err, out, re};

const SWIPT_SCRIPT: &str = include_str!("ios_script.js");

/// 手机屏幕停在人机验证、两步验证或密码输入页，保持亮屏等用户确认后继续
pub const RC_NEED_HUMAN: i32 = 20;

pub const CMDS: &[Cmd] = &[
    Cmd::all("ios-setup", cmd_ios_setup),
    Cmd::all("ios-bind", cmd_ios_bind),
    Cmd::all("ios-auto", cmd_ios_auto),
    Cmd::all("ios-forget", cmd_ios_forget),
    Cmd::all("ios-status", cmd_ios_status),
    Cmd::all("ios-ready", cmd_ios_ready),
    Cmd::all("ios-test", cmd_ios_test),
    Cmd::all("ios-resolve", cmd_ios_resolve),
    Cmd::all("ios-run", cmd_ios_run),
    Cmd::all("ios-cleanup", cmd_ios_cleanup),
    Cmd::all("agy-ios-url", cmd_agy_ios_url),
    Cmd::all("agy-ios-check", cmd_agy_ios_check),
    Cmd::all("agy-ios-logged", cmd_agy_ios_logged),
];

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
    if re!(r"://[^/\s]*@").found(s) {
        return "设备标识里不能直接带访问令牌（先在 swipt 里配好设备别名，或用 --swipt-config 指定配置目录）".into();
    }
    String::new()
}

fn path_problem(v: &str, what: &str) -> String {
    let s = text::strip(v);
    if s.is_empty() {
        return String::new();
    }
    if text::len(s) > 512 || !text::isprintable(s) || s.contains('\n') || s.contains('\r') || s.contains('\t') {
        return format!("{what}格式不对（不能有控制字符或换行）");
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

fn ios_section(c: &Dict) -> Dict {
    c.dict("ios").unwrap_or_default()
}

fn str_field(d: &Dict, k: &str) -> String {
    d.str(k).map(|s| text::strip(&s).to_string()).filter(|s| !s.is_empty()).unwrap_or_default()
}

fn non_empty_v(s: &str) -> V {
    if s.is_empty() {
        V::None
    } else {
        V::from(s)
    }
}

/// `_gui state` 的 `config.ios_login`
pub fn defaults_view(c: &Dict) -> Dict {
    let sec = ios_section(c);
    let ssh = str_field(&sec, "ssh");
    let ssh_key = str_field(&sec, "ssh_key");
    let config_home = str_field(&sec, "config_home");
    let resolver = str_field(&sec, "resolver");
    let auto = !matches!(sec.get("auto"), Some(V::Bool(false)));
    let accts = sec.dict("accounts").map_or(0, |a| a.len());
    let configured = !ssh.is_empty() || !config_home.is_empty() || !resolver.is_empty() || accts > 0;
    dict! {
        "configured" => configured,
        "auto" => auto,
        "ssh" => non_empty_v(&ssh),
        "ssh_key" => non_empty_v(&ssh_key),
        "config_home" => non_empty_v(&config_home),
        "resolver" => non_empty_v(&resolver),
    }
}

/// `_gui state` 的账号 `ios_login`
pub fn account_view(c: &Dict, key: &str, tool: &Tool) -> Dict {
    let sec = ios_section(c);
    let default_auto = !matches!(sec.get("auto"), Some(V::Bool(false)));
    let default_ssh = str_field(&sec, "ssh");
    let resolver = str_field(&sec, "resolver");
    let aid = acct_id(key, tool);
    let entry = sec.dict("accounts").and_then(|a| a.dict(&aid)).unwrap_or_default();
    let device = str_field(&entry, "device");
    let mode_raw = str_field(&entry, "browser").to_ascii_lowercase();
    let browser_mode = if matches!(mode_raw.as_str(), "safari" | "chrome") { mode_raw.as_str() } else { "auto" };
    let email = parse_key(key).1;
    let browser = effective_browser(browser_mode, &email);
    let auto = match entry.get("auto") {
        Some(V::Bool(b)) => b,
        _ => default_auto,
    };
    let acct_ssh = str_field(&entry, "ssh");
    let ssh = if !acct_ssh.is_empty() { acct_ssh } else { default_ssh };
    let (ready, source) = if !device.is_empty() {
        (true, "account")
    } else if !resolver.is_empty() {
        (true, "resolver")
    } else {
        (false, "none")
    };
    dict! {
        "ready" => ready,
        "source" => source,
        "device" => non_empty_v(&device),
        "browser" => browser,
        "browser_mode" => browser_mode,
        "auto" => auto,
        "ssh" => non_empty_v(&ssh),
    }
}

/// 账号登录时是否默认直接走 iOS 远程设备（`auto` 开着且绑定了设备或配了解析器）
pub fn is_auto_ready(c: &Dict, key: &str, tool: &Tool) -> bool {
    let v = account_view(c, key, tool);
    v.truthy("ready") && v.truthy("auto")
}

fn clean_ios_section(sec: &Dict) -> Option<Dict> {
    let out = Dict::new();
    if matches!(sec.get("auto"), Some(V::Bool(false))) {
        out.set("auto", false);
    }
    for k in ["ssh", "ssh_key", "config_home", "resolver"] {
        let v = str_field(sec, k);
        if !v.is_empty() {
            out.set(k, v);
        }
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
            for k in ["ssh", "ssh_key", "config_home"] {
                let v = str_field(&d, k);
                if !v.is_empty() {
                    e.set(k, v);
                }
            }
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

fn save_ios_section(c: &Dict, sec: &Dict) -> R<()> {
    match clean_ios_section(sec) {
        Some(cleaned) => c.set("ios", cleaned),
        None => {
            c.pop("ios");
        }
    }
    cfg_save(c)
}

/// `ios-setup [ssh=…] [ssh_key=…] [config_home=…] [resolver=…] [auto=on|off]`
pub fn cmd_ios_setup(args: &[String]) -> R<()> {
    let c = cfg_load()?;
    let sec = ios_section(&c);
    for a in args {
        let (k, sep, v) = text::partition(a, "=");
        if sep.is_empty() {
            return die(format!("ios-setup: 参数格式不对：{a}"));
        }
        let val = text::strip(v);
        match k {
            "ssh" => {
                if !val.is_empty() {
                    if let Err(m) = ssh_problem(val) {
                        return die(m);
                    }
                }
                sec.set("ssh", val);
            }
            "ssh_key" => {
                let p = path_problem(val, "SSH 密钥路径");
                if !p.is_empty() {
                    return die(p);
                }
                sec.set("ssh_key", val);
            }
            "config_home" => {
                let p = path_problem(val, "Swipt 配置目录");
                if !p.is_empty() {
                    return die(p);
                }
                sec.set("config_home", val);
            }
            "resolver" => {
                let p = path_problem(val, "设备解析程序路径");
                if !p.is_empty() {
                    return die(p);
                }
                sec.set("resolver", val);
            }
            "auto" => match val {
                "on" | "true" | "1" => sec.set("auto", true),
                "off" | "false" | "0" => sec.set("auto", false),
                _ => return die("auto 只能是 on 或 off"),
            },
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
            "ssh" => {
                if !val.is_empty() {
                    if let Err(m) = ssh_problem(val) {
                        return die(m);
                    }
                }
                entry.set("ssh", val);
            }
            "ssh_key" => {
                let p = path_problem(val, "SSH 密钥路径");
                if !p.is_empty() {
                    return die(p);
                }
                entry.set("ssh_key", val);
            }
            "config_home" => {
                let p = path_problem(val, "Swipt 配置目录");
                if !p.is_empty() {
                    return die(p);
                }
                entry.set("config_home", val);
            }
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

/// `ios-forget [account <账号键> | default]`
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
            if let Some(accts) = sec.dict("accounts").filter(|a| !a.is_empty()) {
                kept.set("accounts", accts);
            }
            save_ios_section(&c, &kept)
        }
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

/// `ios-ready <账号键>`：登录时是否默认直接走 iOS 远程设备
pub fn cmd_ios_ready(args: &[String]) -> R<()> {
    arity("ios-ready", args, 1, 1)?;
    let (c, table, _) = ctx()?;
    let key = args[0].as_str();
    if !table.has(key) || is_api(&table.at(key)) {
        return exit(1);
    }
    exit(if is_auto_ready(&c, key, t()) { 0 } else { 1 })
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
            "开启（已绑定设备或配置解析器的账号登录时走 iOS 设备）"
        } else {
            "关闭（仅带 --ios 时使用）"
        }
    );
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
        let where_ = if &*src == "account" {
            format!("绑定设备 {}", v.str("device").unwrap_or_default())
        } else {
            "由外部解析器按账号匹配".to_string()
        };
        let auto_note = if v.truthy("auto") { "" } else { "（仅手动 --ios）" };
        rows.push(format!("  - {}：{where_} · {b}{auto_note}", label_of(&k)));
    }
    if rows.is_empty() {
        out!("  {}账号：还没有配置 iOS 设备的账号（用 `{} ios bind <账号> <设备名>` 绑定，或用 `{} ios setup --resolver <程序>` 配置自动解析）", t().label, t().cmd, t().cmd);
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
struct Target {
    device: String,
    label: String,
    expected_name: String,
    browser: String,
    ssh: String,
    ssh_key: String,
    config_home: String,
    resolver: String,
    cleanup: bool,
    cleanup_state: V,
    email: String,
    tool_name: String,
    unlocked: bool,
}

impl Target {
    fn to_dict(&self) -> Dict {
        dict! {
            "device" => self.device.as_str(),
            "label" => self.label.as_str(),
            "expected_name" => self.expected_name.as_str(),
            "browser" => self.browser.as_str(),
            "ssh" => self.ssh.as_str(),
            "ssh_key" => self.ssh_key.as_str(),
            "config_home" => self.config_home.as_str(),
            "resolver" => self.resolver.as_str(),
            "cleanup" => self.cleanup,
            "cleanup_state" => self.cleanup_state.clone(),
            "email" => self.email.as_str(),
            "tool" => self.tool_name.as_str(),
            "unlocked" => self.unlocked,
        }
    }

    fn from_dict(d: &Dict) -> Target {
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
            ssh: str_field(d, "ssh"),
            ssh_key: str_field(d, "ssh_key"),
            config_home: str_field(d, "config_home"),
            resolver: str_field(d, "resolver"),
            cleanup: d.truthy("cleanup"),
            cleanup_state: d.get("cleanup_state").unwrap_or(V::None),
            email: str_field(d, "email"),
            tool_name: str_field(d, "tool"),
            unlocked: d.truthy("unlocked"),
        }
    }
}

fn resolve_target(c: &Dict, table: &Dict, key: Option<&str>, device_override: &str) -> R<Target> {
    let sec = ios_section(c);
    let default_ssh = str_field(&sec, "ssh");
    let default_key = str_field(&sec, "ssh_key");
    let default_cfg = str_field(&sec, "config_home");
    let resolver = str_field(&sec, "resolver");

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

    let acct_ssh = str_field(&entry, "ssh");
    let acct_key = str_field(&entry, "ssh_key");
    let acct_cfg = str_field(&entry, "config_home");
    let mode = str_field(&entry, "browser").to_ascii_lowercase();

    let mut ssh = if !acct_ssh.is_empty() { acct_ssh } else { default_ssh };
    let mut ssh_key = if !acct_key.is_empty() { acct_key } else { default_key };
    let mut config_home = if !acct_cfg.is_empty() { acct_cfg } else { default_cfg };
    let mut browser = effective_browser(&mode, &email).to_string();
    let mut expected_name = String::new();
    let mut cleanup = false;
    let mut cleanup_state = V::None;

    let explicit_dev = text::strip(device_override);
    let bound_dev = str_field(&entry, "device");

    let (device, label) = if !explicit_dev.is_empty() {
        let p = device_problem(explicit_dev);
        if !p.is_empty() {
            return die(p);
        }
        (explicit_dev.to_string(), explicit_dev.to_string())
    } else if !bound_dev.is_empty() {
        let p = device_problem(&bound_dev);
        if !p.is_empty() {
            return die(p);
        }
        (bound_dev.clone(), bound_dev)
    } else if !resolver.is_empty() {
        let req = dict! {
            "version" => 1,
            "op" => "resolve",
            "tool" => t().name,
            "key" => key.unwrap_or(""),
            "email" => email.as_str(),
            "alias" => alias.as_str(),
            "node" => node.as_str(),
        };
        // 它可能要给手机换代理、改定位，几分钟里没有别的动静：先说一声（App 的流程页显示 stderr 的最后一行）
        let whose = key.map_or_else(String::new, |k| format!("{} 的 ", name_of(k)));
        err!("• 正在找 {whose}iOS 设备：由设备解析程序准备代理和定位，可能要几分钟…");
        let resp = invoke_resolver(&resolver, &req)?;
        if matches!(resp.get("ok"), Some(V::Bool(false))) {
            let msg = str_field(&resp, "error");
            return die(if msg.is_empty() { "外部设备解析器返回失败".into() } else { msg });
        }
        let dev = str_field(&resp, "device");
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
        let r_ssh = str_field(&resp, "ssh");
        if !r_ssh.is_empty() {
            if let Err(m) = ssh_problem(&r_ssh) {
                return die(format!("外部设备解析器返回的 SSH 地址无效：{m}"));
            }
            ssh = r_ssh;
        }
        let r_key = str_field(&resp, "ssh_key");
        if !r_key.is_empty() {
            ssh_key = r_key;
        }
        let r_cfg = str_field(&resp, "config_home");
        if !r_cfg.is_empty() {
            config_home = r_cfg;
        }
        cleanup = resp.truthy("cleanup");
        cleanup_state = resp.get("cleanup_state").unwrap_or(V::None);
        (dev, lbl)
    } else {
        let who = key.map_or_else(|| "当前命令".into(), name_of);
        return die(format!(
            "{who} 还没有配置对应的 iOS 设备：先运行 `{} ios bind {} <Swipt设备名>`，或带 `--ios <Swipt设备名>`",
            t().cmd,
            key.map_or("<账号>".into(), |k| sh_quote(&name_of(k)))
        ));
    };

    Ok(Target {
        device,
        label,
        expected_name,
        browser,
        ssh,
        ssh_key,
        config_home,
        resolver,
        cleanup,
        cleanup_state,
        email,
        tool_name: t().name.to_string(),
        unlocked: false,
    })
}

fn proc_err_text(e: ProcError) -> String {
    match e {
        ProcError::Os(io) => io.to_string(),
        ProcError::Timeout { .. } => "等待超时".into(),
        ProcError::Interrupted => "已中断".into(),
    }
}

/// 设备解析程序一次最多跑多久（秒），找手机和收尾都按它。找手机时它要换代理、改定位，再在手机上测一遍出口；收尾时可能要把地区换回去，
/// 锁屏在最后。这些步骤自己的上限加起来就有七八分钟，而到点是直接杀掉它：手机会停在没锁屏的样子，所以要比它们都宽
const RESOLVER_WAIT: f64 = 600.0;

fn invoke_resolver(resolver: &str, req: &Dict) -> R<Dict> {
    let payload = json::dumps(&V::Dict(req.clone()), json::LINE);
    let proc = Proc::new([resolver]).input(payload.as_bytes()).stdout(Out::Capture).stderr(Out::Capture).timeout(RESOLVER_WAIT);
    let done = match proc.run() {
        Ok(d) => d,
        Err(e) => return die(format!("运行设备解析器 {resolver} 失败：{}", proc_err_text(e))),
    };
    let stderr = text::strip(&done.err()).to_string();
    if done.rc != 0 {
        let why = parse_last_json_dict(&done.out())
            .and_then(|d| d.str("error").map(|s| s.to_string()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| if stderr.is_empty() { format!("退出码 {}", done.rc) } else { stderr });
        return die(format!("设备解析失败：{why}"));
    }
    let Some(doc) = parse_last_json_dict(&done.out()) else {
        return die(format!("设备解析器 {resolver} 没有输出有效的 JSON 对象"));
    };
    Ok(doc)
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

fn run_swipt_repl(target: &Target, cfg_doc: &Dict, timeout_secs: f64) -> R<Dict> {
    let stdin_js = format!("const CFG = {};\n{SWIPT_SCRIPT}", json::dumps(&V::Dict(cfg_doc.clone()), json::LINE));
    let done = if target.ssh.is_empty() {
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
        let (user_host, port) = match ssh_problem(&target.ssh) {
            Ok(x) => x,
            Err(m) => return die(m),
        };
        let mut argv: Vec<String> =
            vec!["ssh".into(), "-o".into(), "BatchMode=yes".into(), "-o".into(), "ConnectTimeout=10".into()];
        if let Some(p) = port {
            argv.push("-p".into());
            argv.push(p.to_string());
        }
        if !target.ssh_key.is_empty() {
            argv.push("-i".into());
            argv.push(target.ssh_key.clone());
        }
        argv.push("--".into());
        argv.push(user_host);
        argv.push(remote_swipt_command(&target.device, &target.config_home));
        let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        match Proc::new(refs).input(stdin_js.as_bytes()).stdout(Out::Capture).stderr(Out::Capture).timeout(timeout_secs).run() {
            Ok(d) => d,
            Err(e) => return die(format!("经 SSH（{}）调用 swipt 操控 {} 失败：{}", target.ssh, target.label, proc_err_text(e))),
        }
    };

    let out_str = done.out();
    for line in out_str.lines().rev() {
        if let Some(rest) = text::strip(line).strip_prefix("CCA_IOS_RESULT ") {
            if let Ok(V::Dict(d)) = json::loads(rest) {
                return Ok(d);
            }
        }
    }
    let tail = text::strip(&done.err()).lines().last().unwrap_or("").to_string();
    let msg = if !tail.is_empty() {
        tail
    } else if done.rc != 0 {
        format!("swipt 退出码 {}", done.rc)
    } else {
        "swipt 没有返回结果".into()
    };
    die(format!("连接 iOS 设备 {} 失败：{msg}", target.label))
}

/// 没成的原因也记一条 `fail` 事件：App 的提示、失败页照它说，不然只写得出「cca 没有完成（退出码 1）」（bash 那边直接退出，不另外说）
fn tell_app(r: R<()>) -> R<()> {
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
    let target = resolve_target(&c, &table, (!acct.is_empty()).then_some(acct), dev)?;
    let cfg = dict! {
        "phase" => "probe",
        "expectedName" => if target.expected_name.is_empty() { V::None } else { V::from(target.expected_name.as_str()) },
    };
    let res = run_swipt_repl(&target, &cfg, 45.0);
    if target.cleanup && !target.resolver.is_empty() {
        let _ = invoke_resolver(
            &target.resolver,
            &dict! {
                "version" => 1,
                "op" => "cleanup",
                "tool" => target.tool_name.as_str(),
                "email" => target.email.as_str(),
                "device" => target.device.as_str(),
                "cleanup_state" => target.cleanup_state.clone(),
            },
        );
    }
    let doc = res?;
    if doc.str("status").as_deref() != Some("ok") {
        let e = str_field(&doc, "error");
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
    let target = resolve_target(&c, &table, Some(key), dev_override)?;
    save_json(session_file, &V::Dict(target.to_dict()), Some(0o600), true)?;
    out!("{} · {}", target.label, browser_label(&target.browser));
    Ok(())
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

/// `ios-run <账号键> <url_file> <session_file> <start|collect|lock>`
pub fn cmd_ios_run(args: &[String]) -> R<()> {
    tell_app(ios_run(args))
}

fn ios_run(args: &[String]) -> R<()> {
    arity("ios-run", args, 4, 4)?;
    let (key, url_file, session_file, phase) = (args[0].as_str(), args[1].as_str(), args[2].as_str(), args[3].as_str());
    if !matches!(phase, "start" | "collect" | "lock") {
        return die(format!("ios-run: 不认识的阶段：{phase}"));
    }
    let Some(V::Dict(sd)) = load_quiet(session_file) else {
        return die("找不到本次 iOS 登录会话状态");
    };
    let mut target = Target::from_dict(&sd);

    if phase == "lock" {
        let cfg = dict! {
            "phase" => "lock",
            "expectedName" => if target.expected_name.is_empty() { V::None } else { V::from(target.expected_name.as_str()) },
        };
        let _ = run_swipt_repl(&target, &cfg, 30.0);
        target.unlocked = false;
        let _ = save_json(session_file, &V::Dict(target.to_dict()), Some(0o600), true);
        return Ok(());
    }

    let raw_url = fs::read_text(url_file).map_err(|e| Fail_to_die("读不到本次登录网址", e))?;
    let (url, state) = validate_oauth_url(key, &raw_url)?;

    let wait_secs: f64 =
        proc::getenv("CCA_IOS_LOGIN_WAIT").and_then(|s| text::to_float(&s)).filter(|v| *v >= 5.0 && *v <= 900.0).unwrap_or(120.0);

    let pw = if !target.email.is_empty() && !t().pw_host.is_empty() {
        team_password(t(), &target.email.to_lowercase()).map(|tp| tp.password)
    } else {
        None
    };

    let cfg = dict! {
        "phase" => phase,
        "tool" => t().name,
        "email" => target.email.as_str(),
        "url" => url.as_str(),
        "state" => state.as_str(),
        "browser" => target.browser.as_str(),
        "expectedName" => if target.expected_name.is_empty() { V::None } else { V::from(target.expected_name.as_str()) },
        "password" => pw.as_deref().map_or(V::None, V::from),
        "timeoutMs" => (wait_secs * 1000.0) as i64,
        "lockOnDone" => true,
    };

    target.unlocked = true;
    let _ = save_json(session_file, &V::Dict(target.to_dict()), Some(0o600), true);

    let doc = run_swipt_repl(&target, &cfg, wait_secs + 45.0)?;
    match doc.str("status").as_deref() {
        Some("ok") => {
            target.unlocked = false;
            let _ = save_json(session_file, &V::Dict(target.to_dict()), Some(0o600), true);
            let raw_code = str_field(&doc, "code");
            match normalize_callback_result(&url, &state, &raw_code) {
                Ok(normalized) => {
                    out!("{normalized}");
                    Ok(())
                }
                Err(why) => die(why),
            }
        }
        Some("need_human") => {
            let detail = str_field(&doc, "detail");
            err!(
                "• {}（{}）：{}",
                target.label,
                browser_label(&target.browser),
                if detail.is_empty() { "请在手机屏幕上完成验证后继续" } else { &detail }
            );
            exit(RC_NEED_HUMAN)
        }
        _ => {
            let e = str_field(&doc, "error");
            die(format!(
                "在 {}（{}）上完成登录失败：{}",
                target.label,
                browser_label(&target.browser),
                if e.is_empty() { "未知错误" } else { &e }
            ))
        }
    }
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
        let cfg = dict! {
            "phase" => "lock",
            "expectedName" => if target.expected_name.is_empty() { V::None } else { V::from(target.expected_name.as_str()) },
        };
        let _ = run_swipt_repl(&target, &cfg, 30.0);
    }
    if target.cleanup && !target.resolver.is_empty() {
        let _ = invoke_resolver(
            &target.resolver,
            &dict! {
                "version" => 1,
                "op" => "cleanup",
                "tool" => target.tool_name.as_str(),
                "email" => target.email.as_str(),
                "device" => target.device.as_str(),
                "cleanup_state" => target.cleanup_state,
            },
        );
    }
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

        assert_eq!(ssh_problem("ops@192.0.2.10").unwrap(), ("ops@192.0.2.10".into(), None));
        assert_eq!(ssh_problem("ops@mac.example.com:2222").unwrap(), ("ops@mac.example.com".into(), Some(2222)));
        assert_eq!(ssh_problem("192.0.2.10:22").unwrap(), ("192.0.2.10".into(), Some(22)));
        assert!(ssh_problem("http://192.0.2.10").is_err());
        assert!(ssh_problem("ops@192.0.2.10:99999").is_err());
        assert!(ssh_problem("bad user@192.0.2.10").is_err());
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
            assert!(is_auto_ready(&c, key, tool));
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
        let js = format!("const CFG = {{}};\n{SWIPT_SCRIPT}");
        // 写的那一头要能一次放完：macOS、Linux 的管道最多 64 KB，再大就得换个办法（分几次读，中间又会没有数据）
        assert!(js.len() < 60_000, "ios_script.js 太大了，一个管道放不下：{}", js.len());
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
