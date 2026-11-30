//! Team 给账号的登录密码（`cca team password`，3.8.9 起；docs/dev/team.md「登录密码」）：管理员给 Team 里的 ChatGPT、Antigravity
//! 账号设登录密码（admin.json 的 config.login_passwords：{工具: {邮箱: 密码}}，按工具记：同一个邮箱的 ChatGPT 账号和 Antigravity
//! 账号是两家的账号，密码各是各的），跟着配置加密发给拿到这个账号的设备（build_doc：和节点的密钥一样只在它那一份里）。设备上登录这个
//! 账号时，cca 在它专属的 Chrome 里把密码填进登录页、提交（login/fill.rs：只填在这个工具的登录网站 Tool::pw_host 上、页面上写着这个
//! 账号的邮箱时，一次登录只填一次）。Claude 的登录不用密码（登录邮件里的链接），不给 Claude 账号设。密码不进钥匙串、命令行、环境变量

use super::{admin_of, admin_save, fail, settle};
use crate::core::policy::policy_sources;
use crate::core::team::{grants, Team};
use crate::core::tool::{tools, Tool};
use crate::out;
use crate::py::io::read_stdin;
use crate::py::obj::{str_list, Dict};
use crate::py::R;

/// 登录密码最长多少字节（Google、OpenAI 的密码都远比这短；只是不让奇怪的东西撑大配置）
pub const PW_MAX: usize = 256;

/// 一个账号的登录密码：(工具的名字, 邮箱（小写）, 密码)
pub type LoginPw = (&'static str, String, String);

/// 能当登录密码的：不是空的、不超过 PW_MAX 字节、没有控制字符（换行这些：写进文件、贴进来时多出来的）。首尾的空格照原样算
pub fn pw_ok(s: &str) -> bool {
    !s.is_empty() && s.len() <= PW_MAX && !s.chars().any(char::is_control)
}

/// 这个工具在 TOOLS 里排第几（排序用：claude、codex、agy）
fn tool_pos(name: &str) -> usize {
    tools().iter().position(|t| t.name == name).unwrap_or(usize::MAX)
}

/// 一份 Team 的配置（Team 给这台设备的配置、admin.json 的 config）里的登录密码（login_passwords：{工具: {邮箱: 密码}}）：只要登录用
/// 密码的工具的（Tool::pw_host）、这份配置里还有的账号的（去掉了的账号留下的不算），密码不合格的跳过；照工具、邮箱排好
pub fn doc_login_passwords(d: &Dict) -> Vec<LoginPw> {
    let (Some(m), Some(accts)) = (d.dict("login_passwords"), d.dict("accounts")) else { return Vec::new() };
    let mut out: Vec<LoginPw> = Vec::new();
    for t in tools().iter().filter(|t| !t.pw_host.is_empty()) {
        let (Some(rows), Some(have)) = (m.dict(t.name), accts.dict(t.name)) else { continue };
        let mut got: Vec<LoginPw> = rows
            .items()
            .into_iter()
            .filter(|(e, _)| have.has(e))
            .filter_map(|(e, p)| Some((t.name, e.to_string(), p.as_str().filter(|p| pw_ok(p))?.to_string())))
            .collect();
        got.sort();
        out.extend(got);
    }
    out
}

/// 照工具、邮箱排好
pub fn sort_pws(list: &mut [LoginPw]) {
    list.sort_by(|a, b| (tool_pos(a.0), &a.1).cmp(&(tool_pos(b.0), &b.1)));
}

/// 登录密码写成配置里的样子（{工具: {邮箱: 密码}}）；filter：只要哪些账号的（build_doc：这台设备拿到的）。一个都没有是 None
pub fn pw_dict(list: &[LoginPw], keep: impl Fn(&str, &str) -> bool) -> Option<Dict> {
    let m = Dict::new();
    for t in tools().iter() {
        let rows = Dict::new();
        for (_, e, p) in list.iter().filter(|(x, e, _)| *x == t.name && keep(x, e)) {
            rows.set(e.as_str(), p.as_str());
        }
        if !rows.is_empty() {
            m.set(t.name, rows);
        }
    }
    (!m.is_empty()).then_some(m)
}

/// 整份登录密码写回配置（admin.json 的 config 的 login_passwords）：空的去掉这一项
pub fn put_passwords(config: &Dict, list: &[LoginPw]) {
    match pw_dict(list, |_, _| true) {
        Some(m) => config.set("login_passwords", m),
        None => {
            config.pop("login_passwords");
        }
    }
}

/// 给哪几个账号设了登录密码（team devices --json 的 login_passwords：{工具: [邮箱…]}，不带密码）。登录用密码的工具（Tool::pw_host）
/// 都列上，没设的是 []：App 照它知道哪几种账号能设（不在 Swift 里重算）
pub fn pw_names(config: &Dict) -> Dict {
    let out = Dict::new();
    let list = doc_login_passwords(config);
    for t in tools().iter().filter(|t| !t.pw_host.is_empty()) {
        let es: Vec<&str> = list.iter().filter(|(x, _, _)| *x == t.name).map(|(_, e, _)| e.as_str()).collect();
        out.set(t.name, str_list(es));
    }
    out
}

/// Team 给的账号的登录密码
pub struct TeamPassword {
    /// Team 的名字
    pub team: String,
    pub password: String,
}

/// 这个工具里这个邮箱的账号是 Team 给的、那个 Team 又给了它登录密码（照它给这台设备的配置；同一个账号在两个 Team 里，先加入的算数：
/// policy_sources）。这个工具的登录不用密码、没给、还没同步到配置是 None
pub fn team_password(tool: &Tool, email: &str) -> Option<TeamPassword> {
    if tool.pw_host.is_empty() {
        return None;
    }
    let email = email.trim().to_lowercase();
    let tid = policy_sources(tool).str(&email)?;
    let gs = grants();
    let g = gs.iter().find(|g| *g.id == *tid)?;
    let password = doc_login_passwords(&g.doc).into_iter().find(|(x, e, _)| *x == tool.name && *e == email)?.2;
    Some(TeamPassword { team: g.name.clone(), password })
}

/// 管理员写的账号（工具:邮箱，或者邮箱：这个 Team 里只有一种用密码登录的账号是这个邮箱时）→ (工具, 邮箱)；不对时是 (原因码, 原因)
fn pw_account(config: &Dict, t: &Team, sel: &str) -> Result<(&'static Tool, String), (&'static str, String)> {
    let sel = sel.trim().to_lowercase();
    let accounts = config.dict("accounts").unwrap_or_default();
    let has = |x: &Tool, e: &str| accounts.dict(x.name).is_some_and(|m| m.has(e));
    let none = |e: &str| ("no_account", format!("「{}」里没有账号 {e}（cca team devices {} --json 看有哪些）", t.name, &t.id[..8]));
    let no_pw = |x: &Tool| {
        ("unsupported", format!("{} 账号的登录不用密码（登录邮件里的链接）：登录密码只给 ChatGPT、Antigravity 账号设", x.label))
    };
    if let Some((x, e)) = sel.split_once(':').and_then(|(n, e)| tools().iter().find(|x| x.name == n).map(|x| (x, e.trim()))) {
        if !has(x, e) {
            return Err(none(e));
        }
        if x.pw_host.is_empty() {
            return Err(no_pw(x));
        }
        return Ok((x, e.to_string()));
    }
    let found: Vec<&'static Tool> = tools().iter().filter(|x| !x.pw_host.is_empty() && has(x, &sel)).collect();
    match found.as_slice() {
        [x] => Ok((x, sel)),
        [] => match tools().iter().find(|x| has(x, &sel)) {
            Some(x) => Err(no_pw(x)),
            None => Err(none(&sel)),
        },
        many => {
            let ways: Vec<String> = many.iter().map(|x| format!("{}:{sel}", x.name)).collect();
            let kinds: Vec<&str> = many.iter().map(|x| x.label).collect();
            Err((
                "ambiguous",
                format!("「{}」里 {sel} 有 {} 两种账号，密码各是各的：写成 {}", t.name, kinds.join("、"), ways.join(" 或 ")),
            ))
        }
    }
}

/// py team-password Team [账号 [set | off]]：这个 Team 给的 ChatGPT、Antigravity 账号的登录密码（3.8.9 起，admin.json 的
/// config.login_passwords）。跟着配置发给拿到这个账号的设备（build_doc），设备上登录它时在专属的 Chrome 里自动填（login/fill.rs）。
/// 账号写 工具:邮箱（codex:…、agy:…），或者邮箱（这个 Team 里只有一种用密码登录的账号是这个邮箱时）。
/// 不写账号：stdout 一行一项：Team 的编号、名字，再一个账号一行「工具\t邮箱\t工具的名字」（只列设了的）；写了账号：编号、名字、
/// 「工具\t邮箱\t1 | 0（设了没有）\t工具的名字\t在哪个网站上登录（Tool::pw_host）」。set：stdin 是密码（照原样，只去掉结尾的一个换行；这里不登录核对：自动填进去对方不认时，登录的那台设备上会说），存上、
/// 发布；off：不再给（各台设备上登录时照旧自己输）。这两个的 stdout：名字、工具、邮箱、存上了几台的配置。
/// 原因码：no_team、not_admin、usage、no_account、unsupported（Claude 账号：登录不用密码）、ambiguous（同一个邮箱两种账号都有：写 工具:邮箱）、
/// bad_password（密码的样子不对）、server、publish
pub fn cmd_team_password(args: &[String]) -> R<()> {
    const USE: &str = "用法: cca team password Team [账号 [off]]";
    let (sel, who, set) = match args {
        [s] => (s, None, None),
        [s, w] => (s, Some(w.as_str()), None),
        [s, w, m] if m == "off" => (s, Some(w.as_str()), Some(false)),
        [s, w, m] if m == "set" => (s, Some(w.as_str()), Some(true)),
        _ => return fail("usage", USE),
    };
    // 密码的样子先查（不对就不用读管理员的状态）
    let given = if set == Some(true) {
        let raw = read_stdin();
        let pw = raw.strip_suffix('\n').map(|p| p.strip_suffix('\r').unwrap_or(p)).unwrap_or(&raw);
        if !pw_ok(pw) {
            return fail("bad_password", &format!("登录密码不能是空的、不能有换行这些控制字符，最长 {PW_MAX} 个字节"));
        }
        Some(pw.to_string())
    } else {
        None
    };
    let (t, a, _lk) = admin_of(sel)?;
    let config = a.dict("config").unwrap_or_default();
    let now = doc_login_passwords(&config);
    let Some(who) = who else {
        out!("{}\n{}", t.id, t.name);
        for (x, e, _) in &now {
            let label = tools().iter().find(|t| t.name == *x).map_or("", |t| t.label);
            out!("{x}\t{e}\t{label}");
        }
        return Ok(());
    };
    let (tool, e) = match pw_account(&config, &t, who) {
        Ok(x) => x,
        Err((code, why)) => return fail(code, &why),
    };
    let had = now.iter().any(|(x, y, _)| *x == tool.name && *y == e);
    let Some(set) = set else {
        out!("{}\n{}\n{}\t{e}\t{}\t{}\t{}", t.id, t.name, tool.name, u8::from(had), tool.label, tool.pw_host);
        return Ok(());
    };
    let mut next: Vec<LoginPw> = now.into_iter().filter(|(x, y, _)| !(*x == tool.name && *y == e)).collect();
    if let (true, Some(pw)) = (set, given) {
        next.push((tool.name, e.clone(), pw));
    }
    sort_pws(&mut next);
    put_passwords(&config, &next);
    a.set("config", config);
    admin_save(&t.id, &a)?;
    let stored = if t.attached() { settle(&t, &a, None)? } else { 0 };
    out!("{}\n{}\n{e}\n{stored}", t.name, tool.name);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::py::json;
    use crate::py::obj::V;

    fn d(s: &str) -> Dict {
        json::loads(s).expect("测试数据是 JSON").as_dict().expect("是对象")
    }

    #[test]
    fn password_shape() {
        assert!(pw_ok("hunter2") && pw_ok(" 前后有空格也照原样 ") && pw_ok(&"a".repeat(PW_MAX)));
        assert!(!pw_ok("") && !pw_ok(&"a".repeat(PW_MAX + 1)) && !pw_ok("two\nlines") && !pw_ok("tab\there") && !pw_ok("nul\0"));
    }

    #[test]
    fn login_passwords_only_for_password_tools_and_present_accounts() {
        let c = d(
            r#"{"accounts": {"claude": {"alice@example.com": "US-A"}, "codex": {"alice@example.com": "US-B", "bob@example.com": "US-B"},
            "agy": {"alice@example.com": "US-C"}},
            "login_passwords": {"claude": {"alice@example.com": "nope"}, "codex": {"bob@example.com": "pw-bob", "alice@example.com": "pw-a-openai",
            "gone@example.com": "pw-gone"}, "agy": {"alice@example.com": "pw-a-google", "x@example.com": 1}, "later": {"alice@example.com": "?"}}}"#,
        );
        let got = doc_login_passwords(&c);
        let want: Vec<LoginPw> = vec![
            ("codex", "alice@example.com".into(), "pw-a-openai".into()),
            ("codex", "bob@example.com".into(), "pw-bob".into()),
            ("agy", "alice@example.com".into(), "pw-a-google".into()),
        ];
        assert_eq!(got, want, "Claude 的、去掉了的账号的、不合格的、不认得的工具的都不算");
        // 写回去：空的去掉这一项；名单只有邮箱
        put_passwords(&c, &got[..1]);
        assert_eq!(json::dumps(&c.at("login_passwords"), json::LINE), r#"{"codex": {"alice@example.com": "pw-a-openai"}}"#);
        assert_eq!(
            json::dumps(&V::Dict(pw_names(&c)), json::LINE),
            r#"{"codex": ["alice@example.com"], "agy": []}"#,
            "登录用密码的工具都列上"
        );
        put_passwords(&c, &[]);
        assert!(!c.has("login_passwords"));
        assert_eq!(json::dumps(&V::Dict(pw_names(&c)), json::LINE), r#"{"codex": [], "agy": []}"#);
        // build_doc 只带这台设备拿到的
        let only = pw_dict(&want, |x, e| x == "agy" || e == "bob@example.com").expect("有");
        assert_eq!(
            json::dumps(&V::Dict(only), json::LINE),
            r#"{"codex": {"bob@example.com": "pw-bob"}, "agy": {"alice@example.com": "pw-a-google"}}"#
        );
        assert!(pw_dict(&want, |_, _| false).is_none());
        let mut l = vec![want[2].clone(), want[1].clone(), want[0].clone()];
        sort_pws(&mut l);
        assert_eq!(l, want);
    }
}
