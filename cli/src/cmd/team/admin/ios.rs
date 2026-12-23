//! Team 给账号指定的 iPhone（`cca team ios`，4.1.11 起；docs/dev/team.md「iOS 登录」）：管理员说这个 Team 里的哪个账号在哪台 iPhone 上
//! 登录（Swipt 里的设备名）、那些手机接在哪台 Mac 上，各台设备登录这个账号时就知道用哪台，不用一台台去 `cca ios setup`、`cca ios bind`。
//!
//! admin.json 的 `config.ios_login`：{"devices": {邮箱: 设备名}, "ssh"?: 手机接着的那台 Mac（[用户@]主机[:端口]）, "config_home"?: 它上面的
//! Swipt 配置目录（能写 `*`：一台手机一个目录时）}。按邮箱记：同一个邮箱的三种账号共用一台，和 `cca ios bind` 一样。跟着配置发给拿到
//! 这个账号的设备（build_doc：只带它拿到的账号的，一个都没有时整项不带）。
//!
//! 不在里面的：SSH 的私钥（各台设备用自己的）、Swipt 的令牌（留在那台 Mac 上：Device Hub 的令牌管得着每一台手机）、设备解析程序的路径
//! （给了就等于让 Team 在成员的机器上运行别的程序）。设备上怎么用见 login/ios.rs 的 `resolve_target`

use super::{admin_of, admin_save, fail, mail_account, settle};
use crate::cmd::login::ios::{device_problem, dir_problem, ssh_problem};
use crate::cmd::mail::doc_has_account;
use crate::core::policy::policy_sources;
use crate::core::team::grants;
use crate::core::tool::{tools, Tool};
use crate::out;
use crate::py::obj::{Dict, V};
use crate::py::{text, R};

/// 配置里的设备名、地址、目录最长多少字节（只是不让奇怪的东西撑大配置：每一项的规矩另外查）
pub const IOS_LEN: usize = 2048;

/// 一份 Team 的配置里的 iOS 登录
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TeamIos {
    /// 手机接着的那台 Mac：[用户@]主机[:端口]，没写是空的
    pub ssh: String,
    /// 那台 Mac 上的 Swipt 配置目录（能写 `*`），没写是空的（那台 Mac 默认的）
    pub config_home: String,
    /// 账号 → Swipt 里的设备名，照邮箱排好
    pub devices: Vec<(String, String)>,
}

impl TeamIos {
    pub fn is_empty(&self) -> bool {
        self.devices.is_empty() && !self.has_host()
    }

    /// 写了手机接在哪台 Mac 上（地址、配置目录有一项）
    pub fn has_host(&self) -> bool {
        !(self.ssh.is_empty() && self.config_home.is_empty())
    }

    pub fn device(&self, email: &str) -> Option<&str> {
        self.devices.iter().find(|(e, _)| e == email).map(|(_, d)| d.as_str())
    }

    /// 手机接在哪，给人看的：没写地址的是各台设备自己配的
    pub fn say_host(&self) -> String {
        let dir =
            if self.config_home.is_empty() { String::new() } else { format!("（Swipt 配置目录 {}）", self.config_home) };
        if self.ssh.is_empty() {
            format!("各台设备自己配{dir}")
        } else {
            format!("{}{dir}", self.ssh)
        }
    }

    /// 地址、配置目录写进 d：没写的不写
    pub fn put_host(&self, d: &Dict) {
        for (k, v) in [("ssh", &self.ssh), ("config_home", &self.config_home)] {
            if !v.is_empty() {
                d.set(k, v.as_str());
            }
        }
    }

    /// 写成配置里的样子；keep：只要哪些账号的（build_doc：这台设备拿到的）
    pub fn to_dict(&self, keep: impl Fn(&str) -> bool) -> Dict {
        let (out, m) = (Dict::new(), Dict::new());
        for (e, d) in self.devices.iter().filter(|(e, _)| keep(e)) {
            m.set(e.as_str(), d.as_str());
        }
        if !m.is_empty() {
            out.set("devices", m);
        }
        self.put_host(&out);
        out
    }
}

/// 一份 Team 的配置（Team 给这台设备的配置、admin.json 的 config）里的 iOS 登录：不合格的跳过，只要这份配置里还有的账号的
/// （去掉了的账号留下的不算）
pub fn doc_ios(d: &Dict) -> TeamIos {
    let Some(m) = d.dict("ios_login") else { return TeamIos::default() };
    let s = |k: &str| m.str(k).map(|v| text::strip(&v).to_string()).unwrap_or_default();
    let mut devices: Vec<(String, String)> = m
        .dict("devices")
        .unwrap_or_default()
        .items()
        .into_iter()
        .filter(|(e, _)| doc_has_account(d, e))
        .filter_map(|(e, v)| Some((e.to_string(), text::strip(v.as_str()?).to_string())))
        .filter(|(_, v)| device_problem(v).is_empty())
        .collect();
    devices.sort();
    TeamIos {
        ssh: Some(s("ssh")).filter(|v| ssh_problem(v).is_ok()).unwrap_or_default(),
        config_home: Some(s("config_home")).filter(|v| dir_problem(v).is_empty()).unwrap_or_default(),
        devices,
    }
}

/// 整份写回配置（admin.json 的 config 的 ios_login）：空的去掉这一项
pub fn put_ios(config: &Dict, ios: &TeamIos) {
    if ios.is_empty() {
        config.pop("ios_login");
    } else {
        config.set("ios_login", ios.to_dict(|_| true));
    }
}

/// team devices --json 的 ios_login：{"devices": {邮箱: 设备名}, "ssh": 地址 | null, "config_home": 目录 | null}
pub fn ios_view(config: &Dict) -> Dict {
    let ios = doc_ios(config);
    let out = Dict::new();
    let m = Dict::new();
    for (e, d) in &ios.devices {
        m.set(e.as_str(), d.as_str());
    }
    out.set("devices", m);
    for (k, v) in [("ssh", &ios.ssh), ("config_home", &ios.config_home)] {
        out.set(k, if v.is_empty() { V::None } else { V::from(v.as_str()) });
    }
    out
}

/// 给这个账号的 Team 说的手机
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TeamPhone {
    /// Team 的名字
    pub team: String,
    /// 给这个账号指定的设备名（没给它指定是空的）
    pub device: String,
    pub ssh: String,
    pub config_home: String,
}

/// 这个工具里这个邮箱的账号是 Team 给的、那个 Team 的配置里又有 iOS 登录（照它给这台设备的配置；同一个账号在两个 Team 里，先加入的
/// 算数：policy_sources）。没有、还没同步到配置是 None
pub fn team_phone(tool: &Tool, email: &str) -> Option<TeamPhone> {
    let email = email.trim().to_lowercase();
    if email.is_empty() {
        return None;
    }
    let gs = grants();
    if !gs.iter().any(|g| g.doc.has("ios_login")) {
        return None; // 没有哪个 Team 用它（多半是这样）：不用算谁给的
    }
    let tid = policy_sources(tool).str(&email)?;
    let g = gs.iter().find(|g| *g.id == *tid)?;
    let ios = doc_ios(&g.doc);
    (!ios.is_empty()).then(|| TeamPhone {
        team: g.name.clone(),
        device: ios.device(&email).unwrap_or("").to_string(),
        ssh: ios.ssh,
        config_home: ios.config_home,
    })
}

/// py team-ios Team [账号 [set 设备名 | off] | host 项=值…]：这个 Team 里的账号在哪台 iPhone 上登录、手机接在哪台 Mac 上（4.1.11 起，
/// admin.json 的 config.ios_login）。账号写邮箱或者 工具:邮箱（按邮箱记，同一个邮箱的几种账号共用一台）。
/// 不写账号：stdout 一行一项：Team 的编号、名字、手机接着的 Mac（没写是空的）、Swipt 配置目录（没写是空的），再一个账号一行「邮箱\t设备名\t
/// 哪几种账号」（只列指定了的）；写了账号：同样的四行，再是它那一行（没指定时设备名是空的）。set、off 的 stdout：名字、邮箱、存上了几台的配置。
/// host：只改写了的那几项（ssh=…、config_home=…，空的是去掉），stdout：名字、手机现在接在哪（给人看的）、存上了几台的配置。
/// 原因码：no_team、not_admin、usage、no_account、ios_device（设备名不对）、ios_host（地址、目录不对）、server、publish
pub fn cmd_team_ios(args: &[String]) -> R<()> {
    const USE: &str = "用法: cca team ios Team [账号 [设备名 | off]] | Team --ssh [用户@]主机[:端口] [--swipt-config 目录]";
    enum Job<'a> {
        List,
        Show(&'a str),
        Set(&'a str, Option<&'a str>),
        Host(Vec<(&'a str, &'a str)>),
    }
    let [sel, rest @ ..] = args else { return fail("usage", USE) };
    let job = match rest {
        [] => Job::List,
        [h, kv @ ..] if h == "host" && !kv.is_empty() => {
            let mut got = Vec::new();
            for a in kv {
                let (k, v) = a.split_once('=').map_or(("", ""), |(k, v)| (k, text::strip(v)));
                let why = match k {
                    "ssh" if v.is_empty() => String::new(),
                    "ssh" => ssh_problem(v).err().unwrap_or_default(),
                    "config_home" => dir_problem(v),
                    _ => return fail("usage", USE),
                };
                if !why.is_empty() {
                    return fail("ios_host", &why);
                }
                got.push((k, v));
            }
            Job::Host(got)
        }
        [w] => Job::Show(w),
        [w, m] if m == "off" => Job::Set(w, None),
        [w, m, d] if m == "set" => {
            let d = text::strip(d);
            let why = device_problem(d);
            if !why.is_empty() {
                return fail("ios_device", &why);
            }
            Job::Set(w, Some(d))
        }
        _ => return fail("usage", USE),
    };
    let (t, a, _lk) = admin_of(sel)?;
    let config = a.dict("config").unwrap_or_default();
    let mut ios = doc_ios(&config);
    let said = match job {
        Job::List => {
            out!("{}\n{}\n{}\n{}", t.id, t.name, ios.ssh, ios.config_home);
            for (e, d) in &ios.devices {
                out!("{e}\t{d}\t{}", kinds_of(&config, e));
            }
            return Ok(());
        }
        Job::Show(w) => {
            let e = match mail_account(&config, &t, w) {
                Ok(e) => e,
                Err((code, why)) => return fail(code, &why),
            };
            let dev = ios.device(&e).unwrap_or("");
            out!("{}\n{}\n{}\n{}\n{e}\t{dev}\t{}", t.id, t.name, ios.ssh, ios.config_home, kinds_of(&config, &e));
            return Ok(());
        }
        Job::Set(w, dev) => {
            let e = match mail_account(&config, &t, w) {
                Ok(e) => e,
                Err((code, why)) => return fail(code, &why),
            };
            ios.devices.retain(|(x, _)| *x != e);
            if let Some(d) = dev {
                ios.devices.push((e.clone(), d.to_string()));
                ios.devices.sort();
            }
            e
        }
        Job::Host(kv) => {
            for (k, v) in kv {
                *(if k == "ssh" { &mut ios.ssh } else { &mut ios.config_home }) = v.to_string();
            }
            ios.say_host()
        }
    };
    put_ios(&config, &ios);
    a.set("config", config);
    admin_save(&t.id, &a)?;
    let stored = if t.attached() { settle(&t, &a, None)? } else { 0 };
    out!("{}\n{said}\n{stored}", t.name);
    Ok(())
}

/// 这个邮箱在这份配置里是哪几种账号（「Claude、ChatGPT」）
fn kinds_of(config: &Dict, email: &str) -> String {
    let accounts = config.dict("accounts").unwrap_or_default();
    tools().iter().filter(|t| accounts.dict(t.name).is_some_and(|m| m.has(email))).map(|t| t.label).collect::<Vec<_>>().join("、")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::py::json;

    fn d(s: &str) -> Dict {
        json::loads(s).expect("测试数据是 JSON").as_dict().expect("是对象")
    }

    fn js(d: Dict) -> String {
        json::dumps(&V::Dict(d), json::LINE)
    }

    #[test]
    fn dir_shape() {
        for ok in ["", "~", "~/.config/swipt/cli/*", "/Users/ops/swipt x/*/cfg"] {
            assert_eq!(dir_problem(ok), "", "{ok}");
        }
        for bad in [".config/swipt", "~ops/swipt", "swipt", "/a\nb"] {
            assert!(!dir_problem(bad).is_empty(), "{bad}");
        }
    }

    #[test]
    fn reads_only_what_is_usable() {
        let c = d(
            r#"{"accounts": {"claude": {"alice@example.com": "US-A"}, "codex": {"alice@example.com": "US-B", "bob@example.com": "US-B"}},
            "ios_login": {"ssh": " ops@192.0.2.10:22 ", "config_home": "~/.config/swipt x/*", "later": 1,
            "devices": {"bob@example.com": "iPhone-SE3-2", "alice@example.com": " iPhone SE3-1 ", "gone@example.com": "iPhone-SE3-9"}}}"#,
        );
        let got = doc_ios(&c);
        let dev = |e: &str, d: &str| (e.to_string(), d.to_string());
        let want = TeamIos {
            ssh: "ops@192.0.2.10:22".into(),
            config_home: "~/.config/swipt x/*".into(),
            devices: vec![dev("alice@example.com", "iPhone SE3-1"), dev("bob@example.com", "iPhone-SE3-2")],
        };
        assert_eq!(got, want, "去掉了的账号的不算，首尾的空格去掉");
        assert_eq!((got.device("bob@example.com"), got.device("gone@example.com")), (Some("iPhone-SE3-2"), None));
        // 不合格的一项项跳过：带令牌的地址、不像 SSH 地址的、不是完整路径的
        let bad = d(
            r#"{"accounts": {"agy": {"alice@example.com": "US-A", "bob@example.com": "US-A"}}, "ios_login": {"ssh": "http://192.0.2.10",
            "config_home": "swipt", "devices": {"alice@example.com": "http://tok@192.0.2.10:8080", "bob@example.com": 1}}}"#,
        );
        assert_eq!(doc_ios(&bad), TeamIos::default());
        assert_eq!(doc_ios(&d(r#"{"accounts": {}, "ios_login": "x"}"#)), TeamIos::default());
        // 写回去：空的去掉这一项；给设备的那一份只带它拿到的账号的
        put_ios(&bad, &TeamIos::default());
        assert!(!bad.has("ios_login"));
        put_ios(&c, &got);
        assert_eq!(
            js(c.dict("ios_login").expect("有")),
            r#"{"devices": {"alice@example.com": "iPhone SE3-1", "bob@example.com": "iPhone-SE3-2"}, "ssh": "ops@192.0.2.10:22", "config_home": "~/.config/swipt x/*"}"#
        );
        assert!(js(got.to_dict(|e| e.starts_with("bob"))).starts_with(r#"{"devices": {"bob@example.com": "iPhone-SE3-2"}, "ssh""#));
        assert!(!got.to_dict(|_| false).has("devices"));
        // 给 App 的：没写的是 null
        assert_eq!(js(ios_view(&bad)), r#"{"devices": {}, "ssh": null, "config_home": null}"#);
        assert_eq!(kinds_of(&c, "alice@example.com"), "Claude、ChatGPT");
        assert_eq!(got.say_host(), "ops@192.0.2.10:22（Swipt 配置目录 ~/.config/swipt x/*）");
        assert_eq!(TeamIos::default().say_host(), "各台设备自己配");
    }
}
