//! 怎么连登录用的 iPhone：控机、密钥、配置目录、设备解析程序、Device Hub 这几项。这台机器上自己配的（`cca ios setup`，config.json 的 `ios`）和
//! Team 给的（`cca team ios`，配置的 `ios_login`，team/admin/ios.rs）键一样、意思一样，都读成一个 `Host`。
//!
//! 这六项里只有地址、端口和路径，没有密钥、令牌本身：Device Hub 的令牌留在控机上；Team 的配置能另外带着 SSH 私钥（4.1.19 起，`Creds`，ios_ssh.rs），
//! 没带的各台机器用自己的。

use super::ios::{dir_problem, hub_port_problem, path_problem, ssh_problem};
use super::ios_ssh::{Creds, HostKey};
use crate::py::obj::{Dict, V};
use crate::py::{path, text};
use crate::re;

/// 几项的键（config.json、Team 的配置、导出的文件、py 的参数都写它），照表单的先后
pub const KEYS: [&str; 6] = ["ssh", "ssh_key", "config_home", "resolver", "hub_port", "hub_token_file"];

/// 只有 Team 能写的一项（true / false，`TeamIos::over_ssh`）：resolver 是手机接着的那台 Mac 上的路径，各台机器经 SSH 用它。单独一项，不写进 resolver 里：
/// 不认得它的旧版本照旧当成各台机器上的程序，那里的人同意过才运行；也不算进 KEYS：它说的是 Team 的那个 resolver，不能和自己配的混着用
pub const OVER_SSH: &str = "resolver_over_ssh";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Host {
    /// 手机接着的那台 Mac（控机）：[用户@]主机[:端口]。空的：自己配的是就接在这台机器上，Team 的是没说
    pub ssh: String,
    /// 连它用哪把私钥：运行 cca 的机器上的路径，空的是系统默认的（Team 直接给私钥的不写它）
    pub ssh_key: String,
    /// 控机上的 Swipt 配置目录（一台手机一个目录时能写 `*`），空的是默认的
    pub config_home: String,
    /// 设备解析程序：运行 cca 的机器上的路径（Team 写了 OVER_SSH 的是控机上的）
    pub resolver: String,
    /// 控机上的 Device Hub：端口、令牌文件（空的都是默认的）
    pub hub_port: Option<u16>,
    pub hub_token_file: String,
}

impl Host {
    /// 从一份设置里读；problem 说这一项哪里不对的当没写
    pub fn of(d: &Dict, problem: fn(&str, &str) -> String) -> Host {
        let mut h = Host::default();
        for k in KEYS {
            let v = match d.get(k) {
                Some(V::Str(s)) => text::strip(&s).to_string(),
                Some(V::Int(n)) if k == "hub_port" => n.to_string(),
                _ => continue,
            };
            if !v.is_empty() && problem(k, &v).is_empty() {
                h.set(k, &v);
            }
        }
        h
    }

    pub fn is_empty(&self) -> bool {
        *self == Host::default()
    }

    /// 这一项写成一行字，没写是空的
    pub fn get(&self, key: &str) -> String {
        match key {
            "ssh" => self.ssh.clone(),
            "ssh_key" => self.ssh_key.clone(),
            "config_home" => self.config_home.clone(),
            "resolver" => self.resolver.clone(),
            "hub_port" => self.hub_port.map_or(String::new(), |p| p.to_string()),
            "hub_token_file" => self.hub_token_file.clone(),
            _ => String::new(),
        }
    }

    /// 换一项（查过的：own_problem、team_problem）；空的是去掉
    pub fn set(&mut self, key: &str, v: &str) {
        let v = text::strip(v).to_string();
        match key {
            "ssh" => self.ssh = v,
            "ssh_key" => self.ssh_key = v,
            "config_home" => self.config_home = v,
            "resolver" => self.resolver = v,
            "hub_port" => self.hub_port = hub_port_problem(&v).ok().flatten(),
            "hub_token_file" => self.hub_token_file = v,
            _ => {}
        }
    }

    fn value(&self, key: &str) -> Option<V> {
        match key {
            "hub_port" => self.hub_port.map(|p| V::Int(i64::from(p))),
            _ => Some(self.get(key)).filter(|v| !v.is_empty()).map(V::from),
        }
    }

    /// 没写的几项照 base 的
    pub fn or(&self, base: &Host) -> Host {
        let mut out = self.clone();
        for k in KEYS {
            if out.get(k).is_empty() {
                out.set(k, &base.get(k));
            }
        }
        out
    }

    /// 这一份（Team 写的）里，手机接在 ssh 那台 Mac 上时用得上的：ssh 空的是没自己配、就在这台机器上。自己配的是另一台 Mac 时，那台怎么连、它上面
    /// 的目录和 Device Hub 都不是它说的那样
    pub fn at(&self, ssh: &str) -> Host {
        if ssh.is_empty() || self.ssh.is_empty() || same_mac(ssh, &self.ssh) {
            self.clone()
        } else {
            Host { resolver: self.resolver.clone(), ..Host::default() }
        }
    }

    /// 写进 d：没写的不写
    pub fn put(&self, d: &Dict) {
        for k in KEYS {
            if let Some(v) = self.value(k) {
                d.set(k, v);
            }
        }
    }

    /// 写进给 App 的 d：没写的是 null
    pub fn show(&self, d: &Dict) {
        for k in KEYS {
            d.set(k, self.value(k).unwrap_or(V::None));
        }
    }

    /// 给人看的一句：「ops@192.0.2.10（Swipt 配置目录 …、SSH 私钥 …）」；没写地址的开头是 none
    pub fn say(&self, none: &str) -> String {
        self.say_with(&Creds::default(), false, none)
    }

    /// 同上，连同 Team 直接给的私钥、主机密钥（只说指纹）；over_ssh：设备解析程序在控机上
    pub fn say_with(&self, creds: &Creds, over_ssh: bool, none: &str) -> String {
        let more: Vec<String> = [
            ("Swipt 配置目录", self.config_home.clone()),
            ("SSH 私钥", creds.key.as_ref().map_or_else(|| self.ssh_key.clone(), |k| k.fp.clone())),
            ("主机密钥", creds.known.as_ref().map_or_else(String::new, HostKey::fp)),
            (if over_ssh { "那台 Mac 上的设备解析程序" } else { "设备解析程序" }, self.resolver.clone()),
            ("Device Hub 端口", self.get("hub_port")),
            ("Device Hub 令牌文件", self.hub_token_file.clone()),
        ]
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(label, v)| format!("{label} {v}"))
        .collect();
        let at = if self.ssh.is_empty() { none } else { &self.ssh };
        if more.is_empty() {
            at.to_string()
        } else {
            format!("{at}（{}）", more.join("、"))
        }
    }

    /// 给别的机器用时：这台机器主目录下的路径写成 `~/…`（各台机器的用户名不一样）。控机上的两项，手机就接在这台机器上时才是这里的路径
    pub fn portable(mut self) -> Host {
        let home = path::expanduser("~");
        let short = |p: &str| match p.strip_prefix(&home) {
            Some(rest) if rest.is_empty() || rest.starts_with('/') => format!("~{rest}"),
            _ => p.to_string(),
        };
        self.ssh_key = short(&self.ssh_key);
        self.resolver = short(&self.resolver);
        if self.ssh.is_empty() {
            self.config_home = short(&self.config_home);
            self.hub_token_file = short(&self.hub_token_file);
        }
        self
    }
}

/// 两个地址说的是不是同一台 Mac：没写端口就是 22，主机名不分大小写
pub fn same_mac(a: &str, b: &str) -> bool {
    let full = |s: &str| {
        let (at, port) = ssh_problem(s).ok()?;
        let (user, host) = at.rsplit_once('@').map_or((None, at.as_str()), |(u, h)| (Some(u), h));
        Some((user.map(str::to_string), host.to_ascii_lowercase(), port.unwrap_or(22)))
    };
    a == b || full(a).is_some_and(|x| full(b) == Some(x))
}

/// 这台机器上自己配的：只查样子（以前存下的相对路径照旧认）
pub fn own_problem(key: &str, v: &str) -> String {
    match key {
        "ssh" => ssh_problem(v).err().unwrap_or_default(),
        "ssh_key" => path_problem(v, "SSH 密钥路径"),
        "config_home" => path_problem(v, "Swipt 配置目录"),
        "resolver" => path_problem(v, "设备解析程序路径"),
        "hub_port" => hub_port_problem(v).err().unwrap_or_default(),
        "hub_token_file" => path_problem(v, "Hub 令牌文件路径"),
        _ => format!("不认识的项：{key}"),
    }
}

/// Team 的配置里写的：在别的机器上用，路径都要写全；写的是路径，不是密钥、令牌本身（贴错了的不照抄出来）
pub fn team_problem(key: &str, v: &str) -> String {
    let full = |what: &str, wher: &str| {
        let p = path_problem(v, what);
        if !p.is_empty() {
            return p;
        }
        if v.is_empty() || v.starts_with('/') || v.starts_with("~/") && v.len() > 2 {
            return String::new();
        }
        format!("{what}要写{wher}上的完整路径（/… 或者 ~/…），不是它的内容")
    };
    match key {
        "ssh" | "hub_port" => own_problem(key, v),
        "config_home" => dir_problem(v),
        "ssh_key" => full("SSH 私钥", "各台设备"),
        "hub_token_file" => full("Device Hub 令牌文件", "手机接着的那台 Mac "),
        // 在哪台机器上的另有一项说（OVER_SSH），这里不知道是哪种
        "resolver" => {
            let p = full("设备解析程序", "它所在的那台机器");
            if !p.is_empty() || v.is_empty() {
                return p;
            }
            // 它从 stdin 收到的有管理员写的字（别名、设备名）：交给 shell、脚本解释器就成了让 Team 在成员的机器上运行命令。成员同意以前看得到路径，
            // 最明显的在这里就不收
            let system =
                ["/bin/", "/sbin/", "/usr/bin/", "/usr/sbin/", "/usr/libexec/", "/System/"].iter().any(|d| v.starts_with(d));
            let shell = re!(r"^(?:[a-z]{0,2}sh|fish|tcsh|env|awk|gawk|osascript|(?:python|perl|ruby|node|php|lua|tclsh)[0-9.]*)$")
                .matches(path::basename(v));
            if system || shell || v.split('/').any(|s| s == "..") {
                return "设备解析程序要写它自己的路径（不能是系统自带的程序、shell、脚本解释器，也不能带 ..）".into();
            }
            String::new()
        }
        _ => format!("不认识的项：{key}"),
    }
}

/// 这台机器上运行得了它（是文件、有执行权限）
pub fn runnable(p: &str) -> bool {
    let full = path::expanduser(p);
    let Ok(c) = std::ffi::CString::new(full.as_str()) else { return false };
    // SAFETY: c 是以 0 结尾的路径，access 只是问一下
    path::isfile(&full) && unsafe { libc::access(c.as_ptr(), libc::X_OK) } == 0
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict;

    #[test]
    fn the_same_fields_for_this_machine_and_a_team() {
        let d = dict! {
            "ssh" => " ops@192.0.2.10:22 ", "ssh_key" => "~/.ssh/phones", "config_home" => "~/.config/swipt x/*",
            "resolver" => "~/bin/find-phone", "hub_port" => 9000, "hub_token_file" => "~/hub-token", "later" => 1,
        };
        let h = Host::of(&d, team_problem);
        let out = Dict::new();
        h.put(&out);
        for k in KEYS {
            assert_eq!(out.get(k).map(|v| v.py_str()), d.get(k).map(|v| text::strip(&v.py_str()).to_string()), "{k}");
        }
        assert_eq!(Host::of(&out, own_problem), h, "写出去、读回来是一样的");
        assert_eq!(
            h.say("没说"),
            "ops@192.0.2.10:22（Swipt 配置目录 ~/.config/swipt x/*、SSH 私钥 ~/.ssh/phones、设备解析程序 ~/bin/find-phone、Device Hub 端口 9000、Device Hub 令牌文件 ~/hub-token）"
        );
        assert_eq!(Host::default().say("没说"), "没说");
        // 端口写成字也认；空的是去掉
        let mut one = Host::of(&dict! { "hub_port" => "9000" }, own_problem);
        assert_eq!((one.hub_port, one.is_empty()), (Some(9000), false));
        one.set("hub_port", "");
        assert!(one.is_empty());
        let shown = Dict::new();
        one.show(&shown);
        assert!(KEYS.iter().all(|k| shown.get(k).is_some_and(|v| v.is_none())), "给 App 的：没写的是 null");
    }

    #[test]
    fn a_team_fills_in_only_what_fits_the_mac_in_use() {
        let team = Host {
            ssh: "ops@192.0.2.10".into(),
            ssh_key: "~/.ssh/phones".into(),
            config_home: "/c/*".into(),
            hub_port: Some(9000),
            ..Host::default()
        };
        assert_eq!(Host::default().or(&team), team);
        let mine = Host { ssh_key: "~/.ssh/mine".into(), hub_port: Some(1), ..Host::default() };
        assert_eq!(mine.or(&team.at(&mine.ssh)), Host { ssh_key: "~/.ssh/mine".into(), hub_port: Some(1), ..team.clone() });
        let same = Host { ssh: "ops@192.0.2.10".into(), ..Host::default() };
        assert_eq!(same.or(&team.at(&same.ssh)), team);
        let other = Host { ssh: "ops@192.0.2.99".into(), ..Host::default() };
        assert_eq!(other.or(&team.at(&other.ssh)), other, "另一台 Mac：Team 说的那台的钥匙、目录都不用");
        let any = Host { ssh: String::new(), ..team.clone() };
        assert_eq!(other.or(&any.at(&other.ssh)), Host { ssh: other.ssh.clone(), ..any }, "Team 没说是哪台：哪台都照它的");
        assert_eq!(team.at("ops@192.0.2.10:22"), team, "写没写 22 是一台");
        assert!(same_mac("ops@Mac.example.com", "ops@mac.example.com:22") && same_mac("没法认", "没法认"));
        for other in ["ops@192.0.2.10:2222", "me@192.0.2.10", "192.0.2.10", "ops@192.0.2.1", "", "没法认"] {
            assert!(!same_mac("ops@192.0.2.10", other), "{other}");
        }
    }

    #[test]
    fn a_team_writes_whole_paths_and_no_shell() {
        for (k, ok) in [
            ("ssh", "ops@192.0.2.10"),
            ("ssh_key", "/k y/id"),
            ("ssh_key", ""),
            ("config_home", "~"),
            ("resolver", "~/Projects/x/find phone.py"),
            ("resolver", "/usr/local/bin/find-phone"),
            ("resolver", "/opt/tools/shell-phones"),
            ("hub_port", "9000"),
            ("hub_token_file", "/etc/hub-token"),
        ] {
            assert_eq!(team_problem(k, ok), "", "{k} {ok}");
        }
        let token = "swipt_hub_0123456789";
        for (k, bad) in [
            ("ssh", "http://192.0.2.10"),
            ("ssh_key", "id_ed25519"),
            ("ssh_key", "-----BEGIN OPENSSH PRIVATE KEY-----\nabc"),
            ("ssh_key", "~/"),
            ("config_home", "swipt"),
            ("hub_port", "0x1"),
            ("hub_token_file", token),
            ("resolver", "find-phone"),
            ("resolver", "/bin/sh"),
            ("resolver", "/usr/bin/env"),
            ("resolver", "/opt/homebrew/bin/bash"),
            ("resolver", "/usr/local/bin/python3.13"),
            ("resolver", "~/bin/zsh"),
            ("resolver", "~/../../bin/x"),
            ("later", "x"),
        ] {
            let why = team_problem(k, bad);
            assert!(!why.is_empty(), "{k} {bad}");
            assert!(!why.contains(token) && !why.contains("abc"), "贴错了的不照抄：{why}");
        }
        assert_eq!(own_problem("ssh_key", "id_ed25519"), "", "自己配的照旧认相对路径");
    }

    #[test]
    fn paths_under_home_travel_to_other_machines() {
        let home = path::expanduser("~");
        let h = Host {
            ssh: "ops@192.0.2.10".into(),
            ssh_key: format!("{home}/.ssh/phones"),
            config_home: format!("{home}/.config/x"),
            resolver: format!("{home}/bin/find"),
            hub_token_file: format!("{home}/hub"),
            ..Host::default()
        };
        let p = h.clone().portable();
        assert_eq!((p.ssh_key.as_str(), p.resolver.as_str()), ("~/.ssh/phones", "~/bin/find"));
        assert_eq!((&p.config_home, &p.hub_token_file), (&h.config_home, &h.hub_token_file), "控机上的路径：不是这台机器的主目录");
        let here = Host { ssh: String::new(), ..h }.portable();
        assert_eq!((here.config_home.as_str(), here.hub_token_file.as_str()), ("~/.config/x", "~/hub"), "手机就接在这台机器上");
        assert_eq!(Host { ssh_key: format!("{home}x/k"), ..Host::default() }.portable().ssh_key, format!("{home}x/k"));
    }

    #[test]
    fn runnable_means_a_file_that_can_be_run() {
        assert!(runnable("/bin/sh") && !runnable("/bin") && !runnable("/etc/hosts") && !runnable("/nope/x") && !runnable(""));
    }
}
