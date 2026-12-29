//! Team 给账号指定的 iPhone、怎么连它们（`cca team ios`；docs/dev/team.md「iOS 登录」）：管理员说这个 Team 里的哪个账号在哪台 iPhone 上
//! 登录（Swipt 里的设备名）、那些手机怎么连（和 `cca ios setup` 的几项一样），各台设备登录这个账号时就知道用哪台、怎么连，不用一台台去
//! `cca ios setup`、`cca ios bind`。
//!
//! admin.json 的 `config.ios_login`：{"devices": {邮箱: 设备名}, "ssh"?: 手机接着的那台 Mac（[用户@]主机[:端口]）, "config_home"?: 它上面的
//! Swipt 配置目录（能写 `*`：一台手机一个目录时）——这几项 4.1.11 起；4.1.13 起还有 "resolver"?: 设备解析程序在各台设备上的哪里, "hub_port"?、
//! "hub_token_file"?: 那台 Mac 上的 Device Hub, "auto"?: false（没写 --ios 时不走手机）；4.1.19 起还有 "private_key"?: 连那台 Mac 的 SSH 私钥本身,
//! "known_hosts"?: 那台 Mac 的主机密钥（`Creds`，login/ios_ssh.rs。以前是 "ssh_key"?: 私钥在各台设备上的哪里，由各台设备自己备着；照样认）；version 10
//! 起还有 "resolver_over_ssh"?: true（设备解析程序就在那台 Mac 上，"resolver" 是那里的路径，各台设备经 SSH 用它）}。设备名
//! 按邮箱记：同一个邮箱的三种账号共用一台，和 `cca ios bind` 一样。跟着配置发给拿到这个 Team 的账号的设备（build_doc：设备名只带它拿到的账号的）。
//!
//! 私钥是凭证，和节点的密钥、登录密码一样只在各台设备自己那一份里、经它的密钥加密。Swipt 的令牌不放进来，留在那台 Mac 上（Device Hub 的令牌管得着
//! 每一台手机）。设备解析程序要在成员的机器上运行，Team 说了不算：那台机器上的人同意过（`cca ios import`）才用；写明在那台 Mac 上的不在成员的机器上
//! 运行，不用同意，也不用各台设备都装一份。设备上怎么用见 login/ios.rs 的 `resolve_target`

use super::{admin_of, admin_save, fail, mail_account, settle};
use crate::cmd::login::ios::device_problem;
use crate::cmd::login::ios_host::{own_problem, same_mac, team_problem, Host, KEYS, OVER_SSH};
use crate::cmd::login::ios_ssh::{known_key, Creds, Key};
use crate::cmd::mail::doc_has_account;
use crate::core::model::cfg_load;
use crate::core::policy::policy_sources;
use crate::core::team::grants;
use crate::core::tool::{tools, Tool};
use crate::out;
use crate::py::obj::{Dict, V};
use crate::py::{exit, text, R};

/// 配置里的设备名、地址、路径最长多少字节（只是不让奇怪的东西撑大配置：每一项的规矩另外查）
pub const IOS_LEN: usize = 2048;
/// 一份 Team 的配置里的 iOS 登录
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TeamIos {
    /// 怎么连那些手机，没写的是空的
    pub host: Host,
    /// 连那台 Mac 的 SSH 私钥、它的主机密钥，没有的是 None（有私钥时 host 的 ssh_key 是空的，没写地址时没有主机密钥）
    pub creds: Creds,
    /// 设备解析程序在手机接着的那台 Mac 上，经 SSH 用它（配置里的 "resolver_over_ssh": true）：地址、程序都写了才有它
    pub over_ssh: bool,
    /// 没写 --ios 的登录不走手机（配置里的 "auto": false）：各台设备上自己开了的照自己的
    pub manual: bool,
    /// 账号 → Swipt 里的设备名，照邮箱排好
    pub devices: Vec<(String, String)>,
}

impl TeamIos {
    pub fn is_empty(&self) -> bool {
        self.devices.is_empty() && !self.has_host()
    }

    /// 写了怎么连那些手机（除了设备名，有一项就算）
    pub fn has_host(&self) -> bool {
        self.manual || !self.host.is_empty() || !self.creds.is_empty()
    }

    /// 用了 4.1.13 才有的几项：导出的文件要写成新的 version（config.rs）
    pub fn beyond_ssh(&self) -> bool {
        let old = Host { ssh: self.host.ssh.clone(), config_home: self.host.config_home.clone(), ..Host::default() };
        self.manual || self.host != old
    }

    pub fn device(&self, email: &str) -> Option<&str> {
        self.devices.iter().find(|(e, _)| e == email).map(|(_, d)| d.as_str())
    }

    /// 怎么连，给人看的：没写地址的是各台设备自己配的
    pub fn say_host(&self) -> String {
        let how = self.host.say_with(&self.creds, self.over_ssh, "各台设备自己配");
        if self.manual {
            format!("{how}；没写 --ios 时不走手机")
        } else {
            how
        }
    }

    /// 怎么连的几项写进 d（没写的不写）；私钥、主机密钥另外写：配置里和导出的文件里写法不一样
    pub fn put_host(&self, d: &Dict) {
        self.host.put(d);
        if self.over_ssh {
            d.set(OVER_SSH, true);
        }
        if self.manual {
            d.set("auto", false);
        }
    }

    /// 说了设备解析程序在手机接着的那台 Mac 上，却没说是哪台、哪个程序
    pub fn over_ssh_problem(&self) -> Option<&'static str> {
        let missing = self.over_ssh && (self.host.ssh.is_empty() || self.host.resolver.is_empty());
        missing
            .then_some("设备解析程序在手机接着的那台 Mac 上的，要写上那台 Mac 的 SSH 地址（--ssh）和它在那里的路径（--resolver）")
    }

    /// 换一把私钥（None 是去掉）：私钥本身和各台设备上的路径只写一样
    pub fn set_key(&mut self, key: Option<Key>) {
        self.host.ssh_key = String::new();
        self.creds.key = key;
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
        self.creds.put(&out);
        out
    }
}

/// 一份 Team 的配置（Team 给这台设备的配置、admin.json 的 config）里的 iOS 登录：不合格的跳过，只要这份配置里还有的账号的
/// （去掉了的账号留下的不算）
pub fn doc_ios(d: &Dict) -> TeamIos {
    let Some(m) = d.dict("ios_login") else { return TeamIos::default() };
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
    let (mut host, mut creds) = (Host::of(&m, team_problem), Creds::of(&m));
    if creds.key.is_some() {
        host.ssh_key = String::new();
    }
    if host.ssh.is_empty() {
        creds.known = None; // 不知道是哪台 Mac 的
    }
    // 没说是哪台 Mac、哪个程序的不算：照各台设备上的那一种，要那里的人同意才运行
    let over_ssh = matches!(m.get(OVER_SSH), Some(V::Bool(true))) && !host.ssh.is_empty() && !host.resolver.is_empty();
    TeamIos { host, creds, over_ssh, manual: matches!(m.get("auto"), Some(V::Bool(false))), devices }
}

/// 整份写回配置（admin.json 的 config 的 ios_login）：空的去掉这一项
pub fn put_ios(config: &Dict, ios: &TeamIos) {
    if ios.is_empty() {
        config.pop("ios_login");
    } else {
        config.set("ios_login", ios.to_dict(|_| true));
    }
}

/// team devices --json 的 ios_login：{"devices": {邮箱: 设备名}, Host 的几项（没写的是 null）, "key_fingerprint"、"host_fingerprint": 私钥、主机密钥的
/// 指纹（没有的是 null）, "resolver_over_ssh": 设备解析程序是不是在那台 Mac 上, "auto": 没写 --ios 时走不走手机}
pub fn ios_view(config: &Dict) -> Dict {
    let ios = doc_ios(config);
    let out = Dict::new();
    let m = Dict::new();
    for (e, d) in &ios.devices {
        m.set(e.as_str(), d.as_str());
    }
    out.set("devices", m);
    ios.host.show(&out);
    ios.creds.show(&out);
    out.set(OVER_SSH, ios.over_ssh);
    out.set("auto", !ios.manual);
    out
}

/// 给这个账号的 Team 说的手机、怎么连
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TeamPhone {
    /// Team 的编号、名字
    pub id: String,
    pub team: String,
    /// 给这个账号指定的设备名（没给它指定是空的）
    pub device: String,
    pub host: Host,
    pub creds: Creds,
    /// 设备解析程序在手机接着的那台 Mac 上，经 SSH 用它
    pub over_ssh: bool,
    /// 没写 --ios 时不走手机
    pub manual: bool,
}

impl TeamPhone {
    /// 它说的就是 ssh 那台 Mac（它没说是哪台的都算）
    pub fn is_at(&self, ssh: &str) -> bool {
        self.host.ssh.is_empty() || same_mac(ssh, &self.host.ssh)
    }

    /// 怎么连，给人看的一句；没写地址的开头是 none
    pub fn say(&self, none: &str) -> String {
        self.host.say_with(&self.creds, self.over_ssh, none)
    }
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
        id: g.id.clone(),
        team: g.name.clone(),
        device: ios.device(&email).unwrap_or("").to_string(),
        host: ios.host,
        creds: ios.creds,
        over_ssh: ios.over_ssh,
        manual: ios.manual,
    })
}

/// 这台设备的哪几个 Team 说了怎么连手机（照加入的先后）；device 都是空的
pub fn team_hosts() -> Vec<TeamPhone> {
    grants()
        .iter()
        .map(|g| (g, doc_ios(&g.doc)))
        .filter(|(_, ios)| ios.has_host())
        .map(|(g, ios)| TeamPhone {
            id: g.id.clone(),
            team: g.name.clone(),
            device: String::new(),
            host: ios.host,
            creds: ios.creds,
            over_ssh: ios.over_ssh,
            manual: ios.manual,
        })
        .collect()
}

/// py team-ios Team [账号 [set 设备名 | off] | host 项=值… [ok=指纹] | here [ok=指纹]]：这个 Team 里的账号在哪台 iPhone 上登录、那些手机怎么连
/// （admin.json 的 config.ios_login）。账号写邮箱或者 工具:邮箱（按邮箱记，同一个邮箱的几种账号共用一台）。
/// 不写账号：stdout 一行一项：Team 的编号、名字、怎么连（给人看的）、Host 的几项（照 KEYS 的先后，没写的是空的；ssh_key 那一行：配置里带着私钥的是它的
/// 指纹 SHA256:…，写着各台设备上的路径的是路径）、没写 --ios 时走不走手机（on | off）、设备解析程序是不是在手机接着的那台 Mac 上（on | off），再一个账号一行
/// 「邮箱\t哪几种账号\t设备名」（只列指定了的）；
/// 写了账号：同样的几行，再是它那一行（没指定时设备名是空的：放在最后，bash 的 read 会把中间空着的一格并掉）。
/// set、off 的 stdout：名字、邮箱、存上了几台的配置。
/// host：只改写了的那几项（ssh=…、ssh_key=这台机器上的私钥文件、config_home=…、resolver=…、hub_port=…、hub_token_file=…、auto=on|off，空的是
/// 去掉；resolver_over_ssh=on|off：设备解析程序在手机接着的那台 Mac 上，要写着 ssh 和 resolver，去掉 resolver 时跟着去掉）；
/// here：整份换成这台机器上自己配的（`cca ios setup` 的那几项，主目录下的路径写成 ~/…）。私钥放进配置的是内容，不是路径；那台 Mac 的主机密钥
/// 照这台机器的 known_hosts 写（`repin`）。这两种的 stdout：名字、现在怎么连（给人看的）、存上了几台的配置、配置里有地址却没有它的主机密钥时是
/// unpinned（没有这种事是空的）。换上了一把新的私钥、ok 说的又不是它：什么都不存，退出码 3，stdout 两行：它的指纹、它能登录的那台 Mac（拿到的人
/// 都能登录那里：bash 问过同意，带着 ok 再来一次）。
/// 原因码：no_team、not_admin、usage、no_account、ios_device（设备名不对）、ios_host（地址、路径不对，私钥用不了，here 时这台机器上没配）、server、publish
pub fn cmd_team_ios(args: &[String]) -> R<()> {
    const USE: &str = "用法: cca team ios Team [账号 [设备名 | off]] | Team --from-here | Team [--ssh [用户@]主机[:端口]] [--ssh-key 私钥文件] [--swipt-config 目录] [--resolver 程序] [--resolver-over-ssh on|off] [--hub-port 端口] [--hub-token-file 路径] [--auto on|off]";
    enum Job<'a> {
        List,
        Show(&'a str),
        Set(&'a str, Option<&'a str>),
        Host(Vec<(&'a str, &'a str)>),
        Here,
    }
    let [sel, rest @ ..] = args else { return fail("usage", USE) };
    let (rest, ok) = match rest {
        [head @ .., last] if last.starts_with("ok=") => (head, &last["ok=".len()..]),
        _ => (rest, ""),
    };
    let job = match rest {
        [] => Job::List,
        [h] if h == "here" => Job::Here,
        [h, kv @ ..] if h == "host" && !kv.is_empty() => {
            let mut got = Vec::new();
            for a in kv {
                let (k, v) = a.split_once('=').map_or(("", ""), |(k, v)| (k, text::strip(v)));
                let why = match k {
                    "auto" | OVER_SSH if matches!(v, "on" | "off") => String::new(),
                    "ssh_key" => String::new(), // 下面读它的时候说
                    k if KEYS.contains(&k) && v.is_empty() => String::new(),
                    k if KEYS.contains(&k) => team_problem(k, v),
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
    let (was, hosts) = (ios.clone(), matches!(job, Job::Host(_) | Job::Here));
    let show = |ios: &TeamIos| {
        out!("{}\n{}\n{}", t.id, t.name, ios.say_host());
        for k in KEYS {
            match &ios.creds.key {
                Some(key) if k == "ssh_key" => out!("{}", key.fp),
                _ => out!("{}", ios.host.get(k)),
            }
        }
        let on = |yes: bool| if yes { "on" } else { "off" };
        out!("{}\n{}", on(!ios.manual), on(ios.over_ssh));
    };
    let said = match job {
        Job::List => {
            show(&ios);
            for (e, d) in &ios.devices {
                out!("{e}\t{}\t{d}", kinds_of(&config, e));
            }
            return Ok(());
        }
        Job::Show(w) => {
            let e = match mail_account(&config, &t, w) {
                Ok(e) => e,
                Err((code, why)) => return fail(code, &why),
            };
            show(&ios);
            out!("{e}\t{}\t{}", kinds_of(&config, &e), ios.device(&e).unwrap_or(""));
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
            for (k, v) in &kv {
                match *k {
                    "auto" => ios.manual = *v == "off",
                    OVER_SSH => ios.over_ssh = *v == "on",
                    "ssh_key" if v.is_empty() => ios.set_key(None),
                    "ssh_key" => match Key::read(v) {
                        Ok(key) => ios.set_key(Some(key)),
                        Err(why) => return fail("ios_host", &why),
                    },
                    k => ios.host.set(k, v),
                }
            }
            let wrote = |k: &str| kv.iter().any(|(x, _)| *x == k);
            if ios.host.resolver.is_empty() && !kv.contains(&(OVER_SSH, "on")) {
                ios.over_ssh = false; // 程序去掉了，在哪运行也就不用说了
            }
            if let Some(why) = ios.over_ssh_problem() {
                return fail("ios_host", why);
            }
            repin(&mut ios, &was.host.ssh, wrote("ssh"), wrote("ssh_key"));
            ios.say_host()
        }
        Job::Here => {
            let own = cfg_load()?.dict("ios").unwrap_or_default();
            let mut host = Host::of(&own, own_problem);
            let file = std::mem::take(&mut host.ssh_key);
            let mut host = host.portable();
            if host.is_empty() {
                return fail("ios_host", "这台机器上还没有自己的 iOS 登录设置：先 cca ios setup，或者直接在这里写");
            }
            if let Some(why) = KEYS.iter().map(|k| team_problem(k, &host.get(k))).find(|w| !w.is_empty()) {
                return fail("ios_host", &format!("这台机器上的设置不能给别的设备用：{why}"));
            }
            // 私钥：这台机器上写了哪一把就放进去哪一把；没写的（照 ssh 自己的），还是那台 Mac 时原来的留着
            if !file.is_empty() && !host.ssh.is_empty() {
                match Key::read(&file) {
                    Ok(key) => ios.set_key(Some(key)),
                    Err(why) => return fail("ios_host", &why),
                }
            } else if same_mac(&host.ssh, &was.host.ssh) {
                host.ssh_key = was.host.ssh_key.clone();
            } else {
                ios.set_key(None);
            }
            ios.host = host;
            ios.over_ssh = false; // 这台机器上配的程序就在这台机器上
            ios.manual = matches!(own.get("auto"), Some(V::Bool(false)));
            repin(&mut ios, &was.host.ssh, true, true);
            ios.say_host()
        }
    };
    let fp = |x: &TeamIos| x.creds.key.as_ref().map(|k| k.fp.clone());
    if let Some(new) = fp(&ios).filter(|f| fp(&was).as_ref() != Some(f) && f != ok) {
        out!("{new}\n{}", ios.host.ssh);
        return exit(3);
    }
    put_ios(&config, &ios);
    a.set("config", config);
    admin_save(&t.id, &a)?;
    let stored = if t.attached() { settle(&t, &a, None)? } else { 0 };
    out!("{}\n{said}\n{stored}", t.name);
    if hosts {
        out!("{}", if ios.creds.known.is_none() && !ios.host.ssh.is_empty() { "unpinned" } else { "" });
    }
    Ok(())
}

/// 那台 Mac 的主机密钥：照这台机器记着的写（管理员连过它，known_hosts 里有）。写了地址（again，和原来一样的也算）的重新找，换了一台又没找到的去掉；
/// 只换了私钥（fill）的，没有才找
fn repin(ios: &mut TeamIos, was: &str, again: bool, fill: bool) {
    let known = &mut ios.creds.known;
    if ios.host.ssh.is_empty() || !same_mac(&ios.host.ssh, was) {
        *known = None;
    }
    if !ios.host.ssh.is_empty() && (again || fill && known.is_none()) {
        *known = known_key(&ios.host.ssh).or(known.take());
    }
}

/// 这个邮箱在这份配置里是哪几种账号（「Claude、ChatGPT」）
fn kinds_of(config: &Dict, email: &str) -> String {
    let accounts = config.dict("accounts").unwrap_or_default();
    tools().iter().filter(|t| accounts.dict(t.name).is_some_and(|m| m.has(email))).map(|t| t.label).collect::<Vec<_>>().join("、")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::login::ios_ssh::{tests::keygen, HostKey};
    use crate::py::fs::{read_text, TempDir};
    use crate::py::json;

    fn d(s: &str) -> Dict {
        json::loads(s).expect("测试数据是 JSON").as_dict().expect("是对象")
    }

    fn js(d: Dict) -> String {
        json::dumps(&V::Dict(d), json::LINE)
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
            host: Host { ssh: "ops@192.0.2.10:22".into(), config_home: "~/.config/swipt x/*".into(), ..Host::default() },
            devices: vec![dev("alice@example.com", "iPhone SE3-1"), dev("bob@example.com", "iPhone-SE3-2")],
            ..TeamIos::default()
        };
        assert_eq!(got, want, "去掉了的账号的不算，首尾的空格去掉");
        assert_eq!((got.device("bob@example.com"), got.device("gone@example.com")), (Some("iPhone-SE3-2"), None));
        assert!(!got.beyond_ssh(), "只写了地址、配置目录：和 4.1.11 的一样");
        // 不合格的一项项跳过：带令牌的地址、不像 SSH 地址的、不是完整路径的、拿 shell 当设备解析程序的
        let bad = d(
            r#"{"accounts": {"agy": {"alice@example.com": "US-A", "bob@example.com": "US-A"}}, "ios_login": {"ssh": "http://192.0.2.10",
            "config_home": "swipt", "ssh_key": "id_ed25519", "resolver": "/bin/sh", "hub_port": 0, "hub_token_file": 1, "auto": "off",
            "devices": {"alice@example.com": "http://tok@192.0.2.10:8080", "bob@example.com": 1}}}"#,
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
        assert_eq!(
            js(ios_view(&bad)),
            r#"{"devices": {}, "ssh": null, "ssh_key": null, "config_home": null, "resolver": null, "hub_port": null, "hub_token_file": null, "key_fingerprint": null, "host_fingerprint": null, "resolver_over_ssh": false, "auto": true}"#
        );
        assert_eq!(kinds_of(&c, "alice@example.com"), "Claude、ChatGPT");
        assert_eq!(got.say_host(), "ops@192.0.2.10:22（Swipt 配置目录 ~/.config/swipt x/*）");
        assert_eq!(TeamIos::default().say_host(), "各台设备自己配");
    }

    #[test]
    fn everything_cca_ios_setup_has() {
        // 4.1.13 起：和 `cca ios setup` 的几项一样，都是地址、路径；auto 只写 false
        let c = d(
            r#"{"accounts": {"claude": {"alice@example.com": "US-A"}}, "ios_login": {"ssh": "ops@192.0.2.10", "ssh_key": "~/.ssh/phones",
            "config_home": "~/.config/swipt/cli/*", "resolver": "~/bin/find-phone", "hub_port": 9000, "hub_token_file": "~/hub", "auto": false}}"#,
        );
        let got = doc_ios(&c);
        assert!(got.manual && got.beyond_ssh() && got.has_host() && got.devices.is_empty());
        let raw = js(c.dict("ios_login").expect("有"));
        put_ios(&c, &got);
        assert_eq!(js(c.dict("ios_login").expect("有")), raw, "写回去一样");
        assert_eq!(js(got.to_dict(|_| false)), raw, "一台手机都没指定的设备也拿得到怎么连：由设备解析程序找手机");
        assert_eq!(
            got.say_host(),
            "ops@192.0.2.10（Swipt 配置目录 ~/.config/swipt/cli/*、SSH 私钥 ~/.ssh/phones、设备解析程序 ~/bin/find-phone、Device Hub 端口 9000、Device Hub 令牌文件 ~/hub）；没写 --ios 时不走手机"
        );
        let only = TeamIos { manual: true, ..TeamIos::default() };
        assert!(only.has_host() && !only.is_empty() && only.beyond_ssh());
        assert_eq!(js(only.to_dict(|_| true)), r#"{"auto": false}"#);
        assert_eq!(only.say_host(), "各台设备自己配；没写 --ios 时不走手机");
    }

    #[test]
    fn the_program_may_be_on_the_phones_mac() {
        let c = |ios: &str| d(&format!(r#"{{"accounts": {{"claude": {{"alice@example.com": "US-A"}}}}, "ios_login": {ios}}}"#));
        let all = r#"{"ssh": "ops@192.0.2.10", "resolver": "~/bin/find-phone", "resolver_over_ssh": true}"#;
        let got = doc_ios(&c(all));
        assert!(got.over_ssh && got.beyond_ssh() && got.over_ssh_problem().is_none());
        assert_eq!(js(got.to_dict(|_| true)), all, "写回去一样");
        assert_eq!(got.say_host(), "ops@192.0.2.10（那台 Mac 上的设备解析程序 ~/bin/find-phone）");
        assert!(
            js(ios_view(&c(all))).contains(r#""resolver": "~/bin/find-phone""#)
                && js(ios_view(&c(all))).contains(r#""resolver_over_ssh": true"#)
        );
        // 说不清是哪台 Mac、哪个程序的，写的不是 true 的：照各台设备上的那一种（要那里的人同意），不能反过来
        for ios in [
            r#"{"resolver": "~/bin/find-phone", "resolver_over_ssh": true}"#,
            r#"{"ssh": "http://192.0.2.10", "resolver": "~/bin/find-phone", "resolver_over_ssh": true}"#,
            r#"{"ssh": "ops@192.0.2.10", "resolver_over_ssh": true}"#,
            r#"{"ssh": "ops@192.0.2.10", "resolver": "/bin/sh", "resolver_over_ssh": true}"#,
            r#"{"ssh": "ops@192.0.2.10", "resolver": "~/bin/find-phone", "resolver_over_ssh": 1}"#,
            r#"{"ssh": "ops@192.0.2.10", "resolver": "~/bin/find-phone", "resolver_over_ssh": "on"}"#,
        ] {
            assert!(!doc_ios(&c(ios)).over_ssh, "{ios}");
        }
        assert!(TeamIos { host: Host::default(), ..got }.over_ssh_problem().is_some());
    }

    #[test]
    fn the_key_itself_travels_with_the_settings() {
        // 4.1.19 起：私钥本身、那台 Mac 的主机密钥；以前写的路径让给它，没说是哪台 Mac 的主机密钥不算
        let dir = TempDir::new().expect("有临时目录");
        let key = Key::read(&keygen(&dir.path, "phones", &["-t", "ed25519", "-N", ""])).expect("刚生成的");
        let public = read_text(&format!("{}.pub", keygen(&dir.path, "host", &["-t", "ed25519", "-N", ""]))).expect("刚生成的");
        let known = HostKey::parse(&public).expect("是公钥");
        let ios = |ssh: &str, path: &str| {
            let c = d(r#"{"accounts": {"claude": {"alice@example.com": "US-A"}}}"#);
            let m = d(&format!(r#"{{"ssh": "{ssh}", "ssh_key": "{path}"}}"#));
            Creds { key: Some(key.clone()), known: Some(known.clone()) }.put(&m);
            c.set("ios_login", m);
            c
        };
        let c = ios("ops@192.0.2.10", "~/.ssh/phones");
        let got = doc_ios(&c);
        assert_eq!((got.host.ssh_key.as_str(), got.creds.key.as_ref()), ("", Some(&key)));
        assert!(got.has_host() && !got.is_empty());
        put_ios(&c, &got);
        let saved = c.dict("ios_login").expect("有");
        assert_eq!((saved.str("private_key").as_deref(), saved.has("ssh_key")), (Some(key.text()), false));
        assert_eq!(doc_ios(&c), got, "写出去、读回来是一样的");
        assert_eq!(got.say_host(), format!("ops@192.0.2.10（SSH 私钥 {}、主机密钥 {}）", key.fp, known.fp()));
        let shown = js(ios_view(&c));
        assert!(shown.contains(&key.fp) && shown.contains(&known.fp()) && !shown.contains("PRIVATE KEY"), "{shown}");
        assert_eq!(doc_ios(&ios("", "")).creds, Creds { key: Some(key.clone()), known: None });
        // 换成没有私钥：路径、内容都去掉；主机密钥跟着地址走
        let mut x = got.clone();
        x.set_key(None);
        assert_eq!(x.creds, Creds { key: None, known: Some(known.clone()) });
        repin(&mut x, "ops@192.0.2.10:22", false, false);
        assert_eq!(x.creds.known.as_ref(), Some(&known), "还是那台");
        repin(&mut x, "ops@192.0.2.99", false, false);
        assert_eq!(x.creds.known, None, "换了一台");
    }
}
