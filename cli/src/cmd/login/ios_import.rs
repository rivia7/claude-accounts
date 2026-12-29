//! Team 写的 iOS 登录设置（`cca team ios`：控机、密钥路径、配置目录、设备解析程序、Device Hub）在这台设备上怎么用，docs/dev/team.md「iOS 登录」。
//!
//! 登录 Team 给的账号时直接照它现在的配置，这台机器上不用填，管理员改了下次同步就是新的；这台机器上自己配的（`cca ios setup`、绑定时单独写的）
//! 盖过它。只有设备解析程序不能就这么用：它是在这台机器上运行的一个程序，Team 只说它在哪，这台机器上的人同意了（`cca ios import`）才运行。同意的
//! 是哪个 Team 的哪个路径，记在 config.json 的 `ios.teams`：{Team 的编号: {"resolver": 路径}}；换了路径的要再同意一次。Team 写明在手机接着的那台 Mac
//! 上的（TeamPhone 的 over_ssh）不在这台机器上运行，不用同意，也不看这台机器上有没有它。

use super::ios::{account_view, ios_section, save_ios_section, str_field, tell_app};
use super::ios_host::{runnable, Host, KEYS, OVER_SSH};
use super::ios_ssh::Key;
use crate::cmd::team::{find_team, team_hosts, team_phone, TeamPhone};
use crate::cmd::{arg, arity};
use crate::core::model::{cfg_load, parse_key};
use crate::core::tool::t;
use crate::py::hash::sha256_hex;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::{die, R};
use crate::{dict, out};

/// 这台机器上自己配的那几项（`cca ios setup` 存的时候查过了，这里不再查）
pub fn own_host(sec: &Dict) -> Host {
    Host::of(sec, |_, _| String::new())
}

/// 这台机器上同意过运行这个 Team 的哪个设备解析程序，没有是空的
fn agreed(sec: &Dict, tid: &str) -> String {
    sec.dict("teams").and_then(|m| m.dict(tid)).map_or(String::new(), |d| str_field(&d, "resolver"))
}

/// Team 写的设置在这台机器上用得怎么样（给 App 的、`ios-import` 的都是这几个字）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// 照它的用着
    Used,
    /// 它的设备解析程序还没在这台机器上同意过（或者换了路径）
    Ask,
    /// 它的设备解析程序不在这台机器上（或者运行不了）
    Missing,
    /// 这台机器上自己配的和它不一样，用的是自己的
    Own,
}

impl State {
    pub fn name(self) -> &'static str {
        match self {
            State::Used => "used",
            State::Ask => "ask",
            State::Missing => "missing",
            State::Own => "own",
        }
    }
}

/// 只看设备解析程序：Team 没写、不在这台机器上运行、同意过这个路径的是 Used
fn resolver_state(sec: &Dict, team: &TeamPhone) -> State {
    let r = &team.host.resolver;
    if r.is_empty() || team.over_ssh {
        State::Used
    } else if !runnable(r) {
        State::Missing
    } else if agreed(sec, &team.id) == *r {
        State::Used
    } else {
        State::Ask
    }
}

/// 这台机器上自己配的、和 Team 写的不一样的几项：它们盖过了 Team 的。私钥在哪是每台机器自己的事，不算；Team 直接给了一把、这台机器上自己用的
/// 是另一把时算（管理员换了钥匙，自己的那把就登录不了了）。Team 的设备解析程序在那台 Mac 上的，自己配的是这台机器上的：路径一样也是两份
fn overrides(own: &Host, team: &TeamPhone) -> Host {
    let (a, mut b) = (own.clone().portable(), team.host.clone().portable());
    if team.over_ssh {
        b.resolver = String::new();
    }
    let mut out = Host::default();
    for k in KEYS.iter().filter(|k| **k != "ssh_key") {
        if a.get(k) != b.get(k) {
            out.set(k, &own.get(k));
        }
    }
    let mine = &own.ssh_key;
    if let Some(key) = team.creds.key.as_ref().filter(|_| !mine.is_empty() && path::isfile(&path::expanduser(mine))) {
        if Key::read(mine).as_ref() != Ok(key) {
            out.ssh_key = mine.clone();
        }
    }
    out
}

pub fn state_of(sec: &Dict, own: &Host, team: &TeamPhone) -> State {
    if !overrides(own, team).is_empty() {
        State::Own
    } else if !own.resolver.is_empty() {
        State::Used // 自己配的就是它：不用另外同意
    } else {
        resolver_state(sec, team)
    }
}

/// 登录前给手机做准备的设备解析程序
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prep {
    /// 用哪个（自己配的，没配时是 Team 的），没有是空的
    pub resolver: String,
    /// 它在手机接着的那台 Mac 上，经 SSH 用它（Team 写明的）；不然就在这台机器上
    pub over_ssh: bool,
    /// Team 要求先用它的、这台机器上还不能用：Ask 或者 Missing
    pub held: Option<State>,
}

/// 这台机器上自己配了设备解析程序就用自己的；不然是给账号的 Team 写的：在手机接着的那台 Mac 上的直接用，在这台机器上的同意过才用。同意过、后来不见了的
/// 照样交出去：运行时会说它不在，不能当没有它——它是来给手机对好代理和定位的
pub fn prep(sec: &Dict, own: &Host, team: Option<&TeamPhone>) -> Prep {
    if !own.resolver.is_empty() {
        return Prep { resolver: own.resolver.clone(), ..Prep::default() };
    }
    let Some(team) = team.filter(|x| !x.host.resolver.is_empty()) else { return Prep::default() };
    if team.over_ssh || agreed(sec, &team.id) == team.host.resolver {
        return Prep { resolver: team.host.resolver.clone(), over_ssh: team.over_ssh, held: None };
    }
    Prep { held: Some(resolver_state(sec, team)), ..Prep::default() }
}

/// 为什么现在不能用它的手机登录
pub fn held_why(team: &TeamPhone, held: State) -> String {
    let (name, r) = (&team.team, &team.host.resolver);
    if held == State::Missing {
        format!("「{name}」要先用设备解析程序给手机准备代理和定位，这台机器上没有它（或者运行不了）：{r}。装好以后运行 {} ios import；路径不一样的用 {} ios setup --resolver 写这台机器上的", t().cmd, t().cmd)
    } else {
        format!("「{name}」要先用设备解析程序给手机准备代理和定位，这台机器上还没同意运行它（{r}）：先运行 {} ios import", t().cmd)
    }
}

/// `_gui state` 的 `config.ios_login.teams`：哪几个 Team 写了怎么连手机，在这台机器上用得怎么样
pub fn teams_view(sec: &Dict) -> List {
    let (own, out) = (own_host(sec), List::new());
    for team in team_hosts() {
        let d = dict! { "id" => team.id.as_str(), "name" => team.team.as_str() };
        team.host.show(&d);
        team.creds.show(&d);
        d.set(OVER_SSH, team.over_ssh);
        d.set("auto", !team.manual);
        d.set("state", state_of(sec, &own, &team).name());
        out.push(d);
    }
    out
}

/// 导入会换掉这台机器上自己配的哪几项。私钥：Team 没给，也没写、写的那把这台机器上没有时留着自己的
fn dropped(own: &Host, team: &TeamPhone) -> Host {
    let mut out = own.clone();
    let path = &team.host.ssh_key;
    if team.creds.key.is_none() && (path.is_empty() || !path::isfile(&path::expanduser(path))) {
        out.ssh_key = String::new();
    }
    out
}

/// 问同意时的范围：Team 现在写的、会换掉的自己的那几项，哪边变了都要再问
fn digest(team: &TeamPhone, own: &Host) -> String {
    let (a, b) = (Dict::new(), Dict::new());
    team.host.put(&a);
    if team.over_ssh {
        a.set(OVER_SSH, true);
    }
    own.put(&b);
    sha256_hex(json::dumps(&V::Dict(dict! { "team" => a, "own" => b }), json::Fmt::new().utf8().compact()))[..16].to_string()
}

/// ios-import [Team]：各个 Team 写的 iOS 登录设置（写了 Team 的只看它），一个八行：编号、名字、用得怎么样（State 的名字）、设备解析程序用不用得了
/// （ok | ask | missing；没写、在手机接着的那台 Mac 上的也是 ok）、它的路径（没写是空的）、现在写的是什么（给人看的）、会换掉的自己的几项（给人看的，没有是
/// 空的）、范围。没有哪个写了时什么都不打。
/// ios-import held 账号键：登录这个账号以前要先经哪个 Team 的设备解析程序、这台机器上还没同意运行它（同意了就能用）：它的编号，没有是空的。
/// ios-import apply 编号 范围：同意了：记下它的设备解析程序，去掉这台机器上自己配的那几项。stdout 一行：现在写的是什么（给人看的）
pub fn cmd_ios_import(args: &[String]) -> R<()> {
    tell_app(ios_import(args))
}

fn ios_import(args: &[String]) -> R<()> {
    let c = cfg_load()?;
    let sec = ios_section(&c);
    let own = own_host(&sec);
    if arg(args, 0, "") == "held" {
        arity("ios-import held", args, 2, 2)?;
        let held = account_view(&c, &args[1], t()).str("held").as_deref() == Some(State::Ask.name());
        out!("{}", team_phone(t(), &parse_key(&args[1]).1).filter(|_| held).map_or(String::new(), |x| x.id));
        return Ok(());
    }
    if arg(args, 0, "") != "apply" {
        arity("ios-import", args, 0, 1)?;
        let only = match arg(args, 0, "") {
            "" => String::new(),
            sel => match find_team(Some(sel)) {
                Ok(x) => x.id,
                Err(why) => return die(why),
            },
        };
        for team in team_hosts().iter().filter(|x| only.is_empty() || x.id == only) {
            let gone = if overrides(&own, team).is_empty() { Host::default() } else { dropped(&own, team) };
            let resolver = match resolver_state(&sec, team) {
                State::Used => "ok",
                other => other.name(),
            };
            let said = if gone.is_empty() { String::new() } else { gone.say("手机接在这台机器上") };
            out!(
                "{}\n{}\n{}\n{resolver}\n{}\n{}\n{said}\n{}",
                team.id,
                team.team,
                state_of(&sec, &own, team).name(),
                team.host.resolver,
                team.say("没说手机接在哪台 Mac 上"),
                digest(team, &gone)
            );
        }
        return Ok(());
    }
    arity("ios-import apply", args, 3, 3)?;
    let Some(team) = team_hosts().into_iter().find(|x| x.id == args[1]) else {
        return die("这个 Team 没有写 iOS 登录的设置（刚去掉了？）");
    };
    let gone = if overrides(&own, &team).is_empty() { Host::default() } else { dropped(&own, &team) };
    if digest(&team, &gone) != args[2] {
        return die(format!("「{}」的 iOS 登录设置刚变了：再运行一次 {} ios import", team.team, t().cmd));
    }
    for k in KEYS.iter().filter(|k| !gone.get(k).is_empty()) {
        sec.pop(k);
    }
    if !team.over_ssh && !team.host.resolver.is_empty() && runnable(&team.host.resolver) {
        let teams = sec.dict("teams").unwrap_or_default();
        teams.set(team.id.as_str(), dict! { "resolver" => team.host.resolver.as_str() });
        sec.set("teams", teams);
    }
    save_ios_section(&c, &sec)?;
    out!("{}", team.say("没说手机接在哪台 Mac 上"));
    Ok(())
}

/// ios-forget team Team：不再运行它的设备解析程序（以后要用得再同意一次）。退出了的 Team 写编号也找得到。stdout 是它的名字
pub fn forget_team(c: &Dict, sel: &str) -> R<()> {
    let sec = ios_section(c);
    let teams = sec.dict("teams").unwrap_or_default();
    let (id, name) = match find_team(Some(sel)) {
        Ok(x) => (x.id, x.name),
        Err(_) if teams.has(sel) => (sel.to_string(), sel.to_string()),
        Err(why) => return die(why),
    };
    if teams.pop(&id).is_none() {
        return die(format!("这台机器上没有同意过运行「{name}」的设备解析程序"));
    }
    sec.set("teams", teams);
    save_ios_section(c, &sec)?;
    out!("{name}");
    Ok(())
}

/// 退出了这个 Team：同意过的也不算了，以后再加入、又要用它的设备解析程序时重新问
pub fn left_team(tid: &str) -> R<()> {
    let c = cfg_load()?;
    let sec = ios_section(&c);
    let Some(teams) = sec.dict("teams").filter(|m| m.has(tid)) else { return Ok(()) };
    teams.pop(tid);
    sec.set("teams", teams);
    save_ios_section(&c, &sec)
}

/// 存的时候只留样子对的
pub fn clean_teams(sec: &Dict) -> Option<Dict> {
    let kept = Dict::new();
    for (id, v) in sec.dict("teams")?.items() {
        let r = v.as_dict().map(|d| str_field(&d, "resolver")).unwrap_or_default();
        if !r.is_empty() {
            kept.set(id, dict! { "resolver" => r });
        }
    }
    (!kept.is_empty()).then_some(kept)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::login::ios_ssh::{tests::keygen, Creds};
    use crate::py::fs::TempDir;

    const TID: &str = "0123456789abcdef0123456789abcdef";

    fn team(resolver: &str) -> TeamPhone {
        let host = Host {
            ssh: "ops@192.0.2.10".into(),
            ssh_key: "~/.ssh/phones".into(),
            config_home: "~/.config/swipt/cli/*".into(),
            resolver: resolver.into(),
            ..Host::default()
        };
        TeamPhone { id: TID.into(), team: "测试组".into(), host, ..TeamPhone::default() }
    }

    fn yes(resolver: &str) -> Dict {
        let teams = Dict::new();
        teams.set(TID, dict! { "resolver" => resolver });
        dict! { "teams" => teams }
    }

    /// Team 写的设备解析程序：同意过这个路径才运行，换了路径要再问；自己配的不用问
    #[test]
    fn a_team_program_runs_only_after_someone_here_agreed() {
        let (none, own) = (Dict::new(), Host::default());
        let x = team("/bin/cat");
        let held = |s: State| Prep { held: Some(s), ..Prep::default() };
        let runs = |r: &str| Prep { resolver: r.into(), ..Prep::default() };
        assert_eq!((prep(&none, &own, Some(&x)), state_of(&none, &own, &x)), (held(State::Ask), State::Ask));
        assert_eq!((prep(&yes("/bin/cat"), &own, Some(&x)), state_of(&yes("/bin/cat"), &own, &x)), (runs("/bin/cat"), State::Used));
        assert_eq!(prep(&yes("/bin/echo"), &own, Some(&x)), held(State::Ask), "换了路径");
        assert_eq!(
            prep(&dict! { "teams" => dict! { "别的 Team" => dict! { "resolver" => "/bin/cat" } } }, &own, Some(&x)),
            held(State::Ask)
        );
        // 这台机器上没有它：没同意过的不走手机；同意过、后来不见了的不能当没有它（运行时会说）
        let gone = team("/nope/find-phone");
        assert_eq!((prep(&none, &own, Some(&gone)), state_of(&none, &own, &gone)), (held(State::Missing), State::Missing));
        let agreed = yes("/nope/find-phone");
        assert_eq!((prep(&agreed, &own, Some(&gone)), state_of(&agreed, &own, &gone)), (runs("/nope/find-phone"), State::Missing));
        // Team 没写它、账号不是 Team 给的
        assert_eq!((prep(&none, &own, Some(&team(""))), state_of(&none, &own, &team(""))), (Prep::default(), State::Used));
        assert_eq!(prep(&none, &own, None), Prep::default());
        // 自己配了的用自己的，和 Team 的一样时不算两份
        let mine = Host { resolver: "/bin/cat".into(), ..Host::default() };
        assert_eq!((prep(&none, &mine, Some(&x)), state_of(&none, &mine, &x)), (runs("/bin/cat"), State::Used));
        assert_eq!((prep(&none, &mine, Some(&gone)), state_of(&none, &mine, &gone)), (runs("/bin/cat"), State::Own));
        assert!(held_why(&x, State::Ask).contains("ios import") && held_why(&gone, State::Missing).contains("/nope/find-phone"));
    }

    /// 在手机接着的那台 Mac 上的：不在这台机器上运行，不用同意、也不用这里有它；自己配的照旧用自己的，路径一样也是另一份
    #[test]
    fn a_program_on_the_phones_mac_needs_nothing_here() {
        let (none, own) = (Dict::new(), Host::default());
        let x = TeamPhone { over_ssh: true, ..team("/nope/find-phone") };
        let there = Prep { resolver: "/nope/find-phone".into(), over_ssh: true, held: None };
        assert_eq!((prep(&none, &own, Some(&x)), state_of(&none, &own, &x)), (there.clone(), State::Used));
        assert_eq!(prep(&yes("/nope/find-phone"), &own, Some(&x)), there, "以前同意过在这台机器上运行它，也去那台 Mac 上用");
        for r in ["/bin/cat", "/nope/find-phone"] {
            let mine = Host { resolver: r.into(), ..Host::default() };
            let here = Prep { resolver: r.into(), ..Prep::default() };
            assert_eq!((prep(&none, &mine, Some(&x)), state_of(&none, &mine, &x)), (here, State::Own), "{r}");
            assert_eq!(overrides(&mine, &x), mine);
        }
        assert_eq!(overrides(&own, &x), Host::default());
        // 从各台机器上的改成那台 Mac 上的，问同意的范围跟着变；没改的和以前一样
        let before = team("/nope/find-phone");
        assert_ne!(digest(&x, &own), digest(&before, &own));
        assert_eq!(digest(&before, &own), "d33259d65d763cd5");
    }

    /// 自己配的盖过了 Team 的才要「换成它的」；私钥在哪是每台机器自己的事
    #[test]
    fn own_settings_are_replaced_only_where_they_differ() {
        let x = team("");
        let same = Host { ssh: "ops@192.0.2.10".into(), ssh_key: "~/.ssh/mine".into(), ..Host::default() };
        assert_eq!(state_of(&Dict::new(), &same, &x), State::Used);
        let home = path::expanduser("~");
        let full = Host { ssh: String::new(), config_home: format!("{home}/x"), ..Host::default() };
        let short = TeamPhone { host: Host { config_home: "~/x".into(), ..Host::default() }, ..x.clone() };
        assert_eq!(state_of(&Dict::new(), &full, &short), State::Used, "同一个目录的两种写法");
        let other = Host { ssh: "ops@192.0.2.99".into(), ..same.clone() };
        assert_eq!(state_of(&Dict::new(), &other, &x), State::Own);
        assert_eq!(overrides(&other, &x), Host { ssh: "ops@192.0.2.99".into(), ..Host::default() });
        // Team 的那把私钥这台机器上没有：自己的留着。有它、Team 直接给了私钥的：换成 Team 的
        assert_eq!(dropped(&other, &x).ssh_key, "");
        let here = TeamPhone { host: Host { ssh_key: "/etc/hosts".into(), ..x.host.clone() }, ..x.clone() };
        assert_eq!(dropped(&other, &here), other);
        let d = TempDir::new().unwrap();
        let [mine, another] = ["k", "k2"].map(|n| keygen(&d.path, n, &["-t", "ed25519", "-N", ""]));
        let given = TeamPhone { creds: Creds { key: Key::read(&mine).ok(), known: None }, ..short };
        assert_eq!(dropped(&other, &given), other);
        // 自己用的就是 Team 给的那一把、自己写的那把已经不在了：不算和 Team 的不一样；是另一把的算
        let with = |k: &str| Host { ssh_key: k.into(), config_home: "~/x".into(), ..Host::default() };
        for (k, want) in [(&*mine, State::Used), ("/nope/k", State::Used), (&*another, State::Own)] {
            assert_eq!(state_of(&Dict::new(), &with(k), &given), want, "{k}");
        }
        assert_eq!(overrides(&with(&another), &given), Host { ssh_key: another, ..Host::default() });
        assert_ne!(digest(&x, &other), digest(&x, &same));
        assert_ne!(digest(&x, &other), digest(&here, &other));
    }

    #[test]
    fn only_well_formed_agreements_are_kept() {
        let sec = yes("/bin/cat");
        let teams = sec.dict("teams").unwrap();
        teams.set("a", 1);
        teams.set("b", dict! { "resolver" => " " });
        assert_eq!(clean_teams(&sec).map(|d| d.keys().len()), Some(1));
        assert!(clean_teams(&Dict::new()).is_none() && clean_teams(&dict! { "teams" => Dict::new() }).is_none());
    }
}
