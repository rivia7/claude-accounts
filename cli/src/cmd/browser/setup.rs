//! 安装引导（docs/dev/browser.md「安装引导」）：一个账号的专属浏览器还差哪一步、下一步做什么。
//!
//! 三步：
//! 1. 浏览器服务：内核从一个激活了的 Team 的通道下载（免费版就行）。内核已经装好了就不用管它；
//! 2. 内核：CCA-Chromium 装好没有（一台 Mac 装一次，几个账号共用；Intel Mac 没装时用本机的 Google Chrome）；
//! 3. 启用：账号的 Team 激活以后，只有启用了的账号才开得了独立浏览器。
//!
//! 终端里的 `cca browser setup`、打开浏览器之前的检查、App 的账号页、手机上看到的都照这里算出来的一份，界面不重算。

use super::config;
use super::kernel::{detect_active_browser, ActiveBrowser};
use crate::cmd::team::commercial::{
    all_team_browser_views, find_in, gives_kernel, resolve_in, Block, TeamBrowserView, FREE_MAX_TEAMS, FREE_SWAP_COOLDOWN_SECS,
};
use crate::cmd::team::plans::{badge, free_text, label_of, next_of, paid_labels, plan_of, Paint, FREE};
use crate::core::model::{is_api, parse_key};
use crate::core::team::{teams, Role, Team};
use crate::core::tool::{t, Tool};
use crate::py::obj::{Dict, V};
use crate::py::text::sh_quote;
use crate::py::time::{strftime_local, time};
use crate::py::R;
use crate::{dict, list, out};

/// 没有 Team 时自动建的那一个的名字（只在这台 Mac 上，不用服务器）
pub const PERSONAL: &str = "个人组";

/// 现在在哪一步
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Service,
    Kernel,
    Slot,
    Ready,
}

impl Step {
    pub fn id(self) -> &'static str {
        match self {
            Step::Service => "service",
            Step::Kernel => "kernel",
            Step::Slot => "slot",
            Step::Ready => "ready",
        }
    }
}

/// 下一步做什么（界面照它给按钮，终端照它往下走）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// 激活浏览器服务（邮箱验证开免费版，或者输激活码）
    Activate,
    /// 激活过、到期了（或者凭证不全）：再激活一次
    Renew,
    /// 下载、安装内核
    Install,
    /// 给这个账号启用独立浏览器（有空位）
    Enable,
    /// 满了：换下一个不用的账号，或者升级套餐
    Upgrade,
    /// 启用过、还没签进名册：和网关再对一遍
    Roster,
    /// 这台设备还没拿到它的：同步一次 Team 的配置
    Sync,
    /// 这台设备是成员，要请管理员做
    Ask,
    /// 都好了
    None,
}

impl Action {
    pub fn id(self) -> Option<&'static str> {
        Some(match self {
            Action::Activate => "activate",
            Action::Renew => "renew",
            Action::Install => "install",
            Action::Enable => "enable",
            Action::Upgrade => "upgrade",
            Action::Roster => "roster",
            Action::Sync => "sync",
            Action::Ask => "ask",
            Action::None => return None,
        })
    }
}

/// 一次算好、几个账号共用的（`_gui state` 里一个个账号都要看）
pub struct Env {
    pub views: Vec<TeamBrowserView>,
    pub teams: Vec<Team>,
    pub models: Dict,
    pub browser: Option<ActiveBrowser>,
}

impl Env {
    pub fn load() -> Env {
        Env { views: all_team_browser_views(), teams: teams(), models: config::models(), browser: detect_active_browser() }
    }
}

/// 这台设备管不管得了这个 Team
fn admin_of(t: &Team) -> bool {
    t.role == Role::Admin || t.coadmin()
}

/// 一个 Team 现在的套餐和名额（激活过的；没激活的是 None）
#[derive(Clone, Debug)]
pub struct Plan {
    pub id: String,
    pub used: i64,
    pub max: i64,
}

fn plan_in(v: &TeamBrowserView) -> Option<Plan> {
    let g = v.grant.as_ref()?;
    Some(Plan { id: g.plan.clone(), used: v.enabled_profiles().len() as i64, max: g.effective_max_profiles() as i64 })
}

pub struct Setup {
    pub step: Step,
    pub action: Action,
    /// 说的是哪个 Team：（编号，名字）；还没有、要新建一个的是 None
    pub team: Option<(String, String)>,
    /// 这台设备管得了它
    pub admin: bool,
    pub plan: Option<Plan>,
    /// 一句话：现在怎样、接下来做什么
    pub why: String,
    /// 三步各自好了没有
    pub service: bool,
    pub kernel: bool,
    pub slot: bool,
}

/// 内核大概多大（给人看的：下载前还不知道准数）
const KERNEL_SIZE: &str = "约 150 MB";

pub fn of(env: &Env, tool: Option<&Tool>, email: &str) -> Setup {
    let own = tool.and_then(|t| find_in(&env.views, t, email));
    let from = env.views.iter().find(|v| gives_kernel(v));
    let blocked = tool.and_then(|t| resolve_in(&env.views, t, email).err());
    let kernel = env.browser.is_some();
    let mut s = Setup {
        step: Step::Ready,
        action: Action::None,
        team: None,
        admin: false,
        plan: None,
        why: String::new(),
        service: kernel || from.is_some(),
        kernel,
        slot: blocked.is_none(),
    };
    let about = |s: &mut Setup, v: &TeamBrowserView| {
        s.team = Some((v.team.id.clone(), v.team.name.clone()));
        s.admin = admin_of(&v.team);
        s.plan = plan_in(v);
    };
    if !s.service {
        s.step = Step::Service;
        // 激活哪个 Team：账号自己的（这台管得了的话）→ 激活过的 → 管得了的第一个
        let mine = |v: &&TeamBrowserView| admin_of(&v.team);
        let pick = own
            .filter(|v| admin_of(&v.team))
            .or_else(|| env.views.iter().filter(mine).find(|v| v.is_activated()))
            .or_else(|| env.views.iter().find(mine));
        if let Some(v) = pick {
            about(&mut s, v);
            (s.action, s.why) = activate_why(v);
        } else if let Some(t) = env.teams.iter().find(|t| admin_of(t)) {
            // 管着、还没同步过配置的
            s.team = Some((t.id.clone(), t.name.clone()));
            s.admin = true;
            s.action = Action::Activate;
            s.why = format!("「{}」还没有激活浏览器服务：免费版用邮箱验证一下就能用", t.name);
        } else {
            s.action = Action::Activate;
            s.why = alone_why(env, own);
        }
        return s;
    }
    if !kernel {
        s.step = Step::Kernel;
        s.action = Action::Install;
        if let Some(v) = from {
            about(&mut s, v);
            s.why = format!("从「{}」的通道下载，{KERNEL_SIZE}，只装一次，几个账号共用", v.team.name);
        }
        return s;
    }
    if let (Some((block, why)), Some(v)) = (blocked, own) {
        s.step = Step::Slot;
        about(&mut s, v);
        (s.action, s.why) = slot_why(block, why, v, s.admin, s.plan.as_ref());
        return s;
    }
    if let Some(v) = own {
        about(&mut s, v);
    }
    s
}

/// 管得了的 Team 还不能拿来下载内核：没激活过，到期了，还是凭证不全
fn activate_why(v: &TeamBrowserView) -> (Action, String) {
    let name = &v.team.name;
    let Some(g) = &v.grant else {
        return (Action::Activate, format!("「{name}」还没有激活浏览器服务：免费版用邮箱验证一下就能用"));
    };
    let label = label_of(&g.plan);
    if (g.exp as f64) < time() {
        let day = strftime_local("%Y-%m-%d", g.exp as f64);
        return (
            Action::Renew,
            if g.is_paid() {
                format!("「{name}」的 {label} 套餐 {day} 到期了：输新的激活码续上，或者用邮箱换成免费版")
            } else {
                format!("「{name}」的免费版 {day} 到期了：再验证一次邮箱就续上")
            },
        );
    }
    (Action::Renew, format!("「{name}」的激活里没有能下载内核的通道（离线激活的是这样）：再激活一次"))
}

/// 这台设备一个 Team 都管不了：自己开一个「个人组」，是成员的话也可以请管理员激活
fn alone_why(env: &Env, own: Option<&TeamBrowserView>) -> String {
    let theirs = own.or_else(|| env.views.first());
    let name = theirs.map(|v| v.team.name.as_str()).or_else(|| env.teams.first().map(|t| t.name.as_str()));
    let Some(name) = name else {
        return format!("免费版用邮箱验证一下就能用：cca 会建一个只在这台 Mac 上的「{PERSONAL}」，不用服务器");
    };
    let state = match theirs.and_then(|v| v.grant.as_ref().map(|g| (v, g))) {
        None => format!("「{name}」还没有激活浏览器服务"),
        Some((_, g)) if (g.exp as f64) < time() => format!("「{name}」的浏览器服务到期了"),
        Some((v, _)) if v.seat.is_none() => format!("「{name}」激活了，这台 Mac 的席位还没发下来（它的管理员打开一次 cca 就有）"),
        Some(_) => format!("「{name}」的激活里没有能下载内核的通道"),
    };
    format!("{state}。可以请它的管理员弄好；不想等的话，自己用邮箱开一个免费的「{PERSONAL}」，只在这台 Mac 上")
}

/// 账号的 Team 激活了、这个账号还用不了独立浏览器
fn slot_why(block: Block, why: String, v: &TeamBrowserView, admin: bool, plan: Option<&Plan>) -> (Action, String) {
    let name = &v.team.name;
    let label = plan.map_or(FREE.label.to_string(), |p| label_of(&p.id));
    let (used, max) = plan.map_or((v.enabled_profiles().len() as i64, FREE.profiles), |p| (p.used, p.max));
    let ask = |what: &str| (Action::Ask, format!("{what}：请「{name}」的管理员弄好，这边会自动拿到"));
    match (block, admin) {
        (Block::Slot, true) => {
            (Action::Enable, format!("「{name}」的 {label} 套餐还有 {} 个名额（已用 {used}/{max}）", (max - used).max(0)))
        }
        (Block::Full, true) => {
            let id = plan.map_or(FREE.id, |p| p.id.as_str());
            let up = next_of(id).map(|p| format!("升到 {} 有 {} 个", p.label, p.profiles));
            // 免费版满了当场换不了：网关把移出的名额留 72 小时（FREE_SWAP_COOLDOWN_SECS），过了才给别的账号
            let how = if plan_of(id).is_some_and(|p| p.paid()) {
                format!("换下一个不用的账号{}", up.map_or(String::new(), |s| format!("，或者{s}")))
            } else {
                let hours = FREE_SWAP_COOLDOWN_SECS / 3600;
                format!("{}移出一个不用的账号，{hours} 小时后名额空出来", up.map_or(String::new(), |s| format!("{s}；或者")))
            };
            (Action::Upgrade, format!("「{name}」的 {label} 套餐满了（{used}/{max}）：{how}"))
        }
        (Block::FreeTeams, true) => {
            (Action::Upgrade, format!("免费版最多在 {FREE_MAX_TEAMS} 个 Team 里用，「{name}」是多出来的那个：给它换成付费的套餐"))
        }
        (Block::Roster, true) => (Action::Roster, "启用过了，名单还没有和网关对上：再对一遍就好".into()),
        (Block::NoRoster, true) => (Action::Renew, format!("「{name}」的激活不完整：再激活一次")),
        (Block::NoKey, _) => (Action::Sync, "这台 Mac 还没有拿到它的配置：同步一次 Team 就好".into()),
        (Block::Slot, false) => ask("还没有给这个账号启用独立浏览器"),
        (Block::Full, false) => ask(&format!("「{name}」的名额满了，没有轮到这个账号")),
        (Block::FreeTeams | Block::Roster | Block::NoRoster, false) => ask(&why_head(&why)),
    }
}

/// 一句话里冒号前面的那一半
fn why_head(why: &str) -> String {
    why.split('：').next().unwrap_or(why).to_string()
}

impl Setup {
    pub fn ready(&self) -> bool {
        self.step == Step::Ready
    }

    /// `_gui state` 账号的 `browser.setup`（PROTOCOL 2.2）
    pub fn doc(&self) -> V {
        let text = |s: &str| if s.is_empty() { V::None } else { V::from(s) };
        let step = |id: &str, done: bool| dict! { "id" => id, "done" => done };
        V::Dict(dict! {
            "ready" => self.ready(),
            "step" => self.step.id(),
            "action" => self.action.id().map_or(V::None, V::from),
            "team" => self.team.as_ref().map_or(V::None, |(id, _)| V::from(id.as_str())),
            "team_name" => self.team.as_ref().map_or(V::None, |(_, n)| V::from(n.as_str())),
            "admin" => self.admin,
            "why" => text(&self.why),
            "steps" => list![step("service", self.service), step("kernel", self.kernel), step("slot", self.slot)],
        })
    }

    /// 都好了时的一行：用的哪个内核、经哪个 Team、它是哪一档
    pub fn summary(&self, env: &Env, paint: Paint) -> String {
        let kernel = env.browser.as_ref().map_or(String::new(), |b| format!("{} {}", b.kind.label(), b.version));
        let team = self
            .team
            .as_ref()
            .zip(self.plan.as_ref())
            .map(|((_, name), p)| format!("「{name}」{}，独立浏览器 {}/{}", badge(&p.id, paint), p.used, p.max));
        [Some(kernel), team].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("；")
    }

    /// 终端里的三行：好了的打勾，正在做的标出来
    pub fn lines(&self, env: &Env, paint: Paint) -> Vec<String> {
        let plan = self.plan.as_ref().map(|p| format!("{}，独立浏览器 {}/{}", badge(&p.id, paint), p.used, p.max));
        let from = self.team.as_ref().map_or(String::new(), |(_, n)| format!("「{n}」"));
        let kernel = env.browser.as_ref().map(|b| format!("{} {}", b.kind.label(), b.version));
        let rows = [
            (
                Step::Service,
                self.service,
                "浏览器服务",
                match (&plan, self.step) {
                    (Some(p), s) if s != Step::Service => format!("{from}{p}"),
                    (_, Step::Service) => self.why.clone(),
                    _ => "内核装好了，用不着".into(),
                },
            ),
            (
                Step::Kernel,
                self.kernel,
                "安装内核",
                match (&kernel, self.step) {
                    (Some(k), _) => k.clone(),
                    (None, Step::Kernel) => self.why.clone(),
                    (None, _) => format!("CCA-Chromium，{KERNEL_SIZE}，只装一次"),
                },
            ),
            (
                Step::Slot,
                self.slot,
                "启用账号",
                match self.step {
                    Step::Slot => self.why.clone(),
                    _ if self.slot => String::new(),
                    _ => "接着给它启用".into(),
                },
            ),
        ];
        rows.into_iter()
            .map(|(step, done, name, text)| {
                let now = step == self.step;
                // 内核、服务都还没有时，「启用账号」说不上做好了
                let done = done && (step != Step::Slot || self.kernel);
                let mark = match (done, now) {
                    (true, _) => paint.ok("✓"),
                    (false, true) => paint.bold("›"),
                    (false, false) => paint.dim("·"),
                };
                let head = format!("{name}{}", " ".repeat(12usize.saturating_sub(crate::py::uni::width(name))));
                let (head, text) = match (done, now) {
                    (false, true) => (paint.bold(&head), text),
                    (false, false) => (paint.dim(&head), paint.dim(&text)),
                    _ => (head, text),
                };
                format!("  {mark} {head}{text}").trim_end().to_string()
            })
            .collect()
    }
}

/// `py browser-setup 账号的键|- [show] [--color]`：
/// - 不带 show：给 bash eval 的几个变量（`BS_WHO`：工具:邮箱，没挑账号的是空的、`BS_READY` 是 1 或者空的、`BS_STEP`、`BS_ACTION`、`BS_TID`、`BS_TEAM`、`BS_ADMIN`、`BS_PLAN`、`BS_BADGE`、
///   `BS_USED`、`BS_MAX`、`BS_NEXT`：往上一档的名字、`BS_FREE`：免费版给多少、`BS_PAID`：有激活码的是哪几档、`BS_WHY`）
/// - show：给人看的三行
///
/// 账号写 - 是只看前两步（还没挑账号）；第三方 API 账号没有专属的浏览器，也只看前两步
pub fn cmd_browser_setup(args: &[String]) -> R<()> {
    let paint = Paint::of(args.iter().any(|a| a == "--color"));
    let show = args.iter().any(|a| a == "show");
    let key = args.iter().find(|a| !matches!(a.as_str(), "--color" | "show")).map_or("-", String::as_str);
    let env = Env::load();
    let (tool, email) = if key == "-" {
        (None, String::new())
    } else {
        let (_, table, _) = crate::core::ctx::ctx()?;
        crate::cmd::table::need(&table, key)?;
        let api = is_api(&table.at(key));
        ((!api).then(t), parse_key(key).1)
    };
    let s = of(&env, tool, &email);
    if show {
        for l in s.lines(&env, paint) {
            out!("{l}");
        }
        return Ok(());
    }
    let (tid, team) = s.team.clone().unwrap_or_default();
    let plan = s.plan.clone();
    let id = plan.as_ref().map_or("", |p| p.id.as_str());
    let next = next_of(if id.is_empty() { FREE.id } else { id }).map_or("", |p| p.label);
    let flag = |b: bool| if b { "1" } else { "" };
    let who = tool.map_or(String::new(), |x| format!("{}:{}", x.name, email.trim().to_lowercase()));
    for (k, v) in [
        ("BS_WHO", who),
        ("BS_READY", flag(s.ready()).to_string()),
        ("BS_STEP", s.step.id().to_string()),
        ("BS_ACTION", s.action.id().unwrap_or("").to_string()),
        ("BS_TID", tid),
        ("BS_TEAM", team),
        ("BS_ADMIN", flag(s.admin).to_string()),
        ("BS_PLAN", id.to_string()),
        ("BS_BADGE", if id.is_empty() { String::new() } else { badge(id, paint) }),
        ("BS_USED", plan.as_ref().map_or(String::new(), |p| p.used.to_string())),
        ("BS_MAX", plan.as_ref().map_or(String::new(), |p| p.max.to_string())),
        ("BS_NEXT", next.to_string()),
        ("BS_FREE", free_text()),
        ("BS_PAID", paid_labels()),
        ("BS_WHY", s.why.clone()),
    ] {
        out!("{k}={}", sh_quote(&v));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::browser::kernel::KernelKind;
    use crate::cmd::team::commercial::{
        load_ed25519_keypair, profile_pid, MemberSeat, PlanGrant, ProfileRoster, DEFAULT_VAULT_MAX_BYTES,
    };
    use crate::core::tool::tools;

    const SEED: &str = "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20";
    const ROOT: &str = "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIPUL7hSEVHXfYDWvDx/ozOeLVzcLMWYwN8Ru2CqCdG8d";
    const TID: &str = "45391bb0e9129a8a817e3e03219a08a8";
    const SALT: &str = "aabbccddeeff00112233445566778899";

    fn team(role: Role) -> Team {
        Team {
            id: TID.into(),
            name: "示例组".into(),
            url: String::new(),
            pins: Vec::new(),
            root: ROOT.into(),
            role,
            dev: "0123456789abcdef".into(),
            device: "mac".into(),
            raw: Dict::new(),
        }
    }

    /// 一个 Team：grant 是（档位，多少秒以后到期），on 是启用了独立浏览器的账号；alice 总在它的账号里
    fn view(role: Role, grant: Option<(&str, i64)>, on: &[&str]) -> TeamBrowserView {
        let (kp, _) = load_ed25519_keypair(SEED).expect("测试用的种子");
        let now = time() as i64;
        let grant = grant.map(|(plan, left)| {
            let p = crate::cmd::team::plans::plan_of(plan).expect("认得的档位");
            PlanGrant::sign(&kp, TID, ROOT, plan, p.profiles, p.seats, p.versions, DEFAULT_VAULT_MAX_BYTES, now - 10, now + left)
                .expect("签得出来")
        });
        let pids: Vec<String> = on.iter().map(|e| profile_pid(SALT, "claude", e).expect("算得出来")).collect();
        let keys = Dict::new();
        let accounts = dict! { "alice@example.com" => "US-A", "bob@example.com" => "US-B" };
        for e in on {
            keys.set(*e, dict! { "epoch" => 1, "key" => "ab".repeat(32) });
            accounts.set(*e, "US-A");
        }
        let doc = dict! {
            "accounts" => dict! { "claude" => accounts },
            "browser_profiles" => dict! { "claude" => crate::py::obj::str_list(on) },
            "browser_keys" => dict! { "claude" => keys },
        };
        TeamBrowserView {
            team: team(role),
            salt: SALT.into(),
            doc,
            roster: grant.as_ref().and_then(|_| ProfileRoster::sign(&kp, TID, 1, &pids, now)),
            seat: grant.as_ref().map(|_| MemberSeat {
                v: 1,
                tid: TID.into(),
                dev: "0123456789abcdef".into(),
                pub_key: ROOT.into(),
                epoch: 0,
                by: None,
                sig: "x".into(),
            }),
            endpoint: if grant.is_some() { "https://cca.example.com".into() } else { String::new() },
            pins: Vec::new(),
            grant,
        }
    }

    fn env(views: Vec<TeamBrowserView>, kernel: bool) -> Env {
        let teams = views.iter().map(|v| v.team.clone()).collect();
        let browser = kernel.then(|| ActiveBrowser {
            kind: KernelKind::CcaChromium,
            app_path: "/x/CCA Chromium.app".into(),
            binary_path: "/x/CCA Chromium.app/Contents/MacOS/CCA Chromium".into(),
            exec_name: "CCA Chromium".into(),
            version: "159.0.8154.108-cca.1".into(),
            chromium_version: "159.0.8154.108".into(),
        });
        Env { views, teams, models: Dict::new(), browser }
    }

    fn claude() -> &'static Tool {
        tools().iter().find(|t| t.name == "claude").expect("第一种工具")
    }

    fn step(e: &Env, email: &str) -> (Step, Action) {
        let s = of(e, Some(claude()), email);
        (s.step, s.action)
    }

    const ALICE: &str = "alice@example.com";
    const BOB: &str = "bob@example.com";

    #[test]
    fn someone_with_nothing_is_walked_through_every_step() {
        // 一个 Team 都没有：自己开一个个人组
        let s = of(&env(Vec::new(), false), Some(claude()), ALICE);
        assert_eq!((s.step, s.action, s.team.is_none()), (Step::Service, Action::Activate, true));
        assert!(s.why.contains(PERSONAL), "{}", s.why);
        // 有自己管的 Team、还没激活
        let s = of(&env(vec![view(Role::Admin, None, &[])], false), Some(claude()), ALICE);
        assert_eq!((s.step, s.action, s.admin), (Step::Service, Action::Activate, true));
        assert_eq!(s.team.map(|(_, n)| n).as_deref(), Some("示例组"));
        // 激活了：装内核，再给账号启用，都好了就不说了
        let free = || view(Role::Admin, Some(("free", 86400)), &[BOB]);
        assert_eq!(step(&env(vec![free()], false), ALICE), (Step::Kernel, Action::Install));
        assert_eq!(step(&env(vec![free()], true), ALICE), (Step::Slot, Action::Enable));
        assert_eq!(step(&env(vec![free()], true), BOB), (Step::Ready, Action::None));
    }

    #[test]
    fn members_are_told_who_to_ask_and_can_still_start_on_their_own() {
        // 只是成员、它的 Team 还没激活：可以请管理员，也可以自己开一个（team 是空的：新建）
        let s = of(&env(vec![view(Role::Member, None, &[])], false), Some(claude()), ALICE);
        assert_eq!((s.step, s.action, s.team.is_none(), s.admin), (Step::Service, Action::Activate, true, false));
        assert!(s.why.contains("示例组") && s.why.contains("管理员") && s.why.contains(PERSONAL), "{}", s.why);
        // 激活了、没轮到这个账号
        let e = env(vec![view(Role::Member, Some(("pro", 86400)), &[BOB])], true);
        let s = of(&e, Some(claude()), ALICE);
        assert_eq!((s.step, s.action), (Step::Slot, Action::Ask));
        assert!(s.why.contains("示例组"), "{}", s.why);
    }

    #[test]
    fn a_full_plan_says_what_the_next_one_gives() {
        let on = ["b1@example.com", "b2@example.com", "b3@example.com"];
        let s = of(&env(vec![view(Role::Admin, Some(("free", 86400)), &on)], true), Some(claude()), ALICE);
        assert_eq!((s.step, s.action), (Step::Slot, Action::Upgrade));
        assert!(s.why.contains("3/3") && s.why.contains("Pro") && s.why.contains("50"), "{}", s.why);
        assert!(s.why.contains("72 小时") && !s.why.contains("换下"), "免费版当场换不了：{}", s.why);
        // 付费的满了：当场换得了
        let many: Vec<String> = (0..50).map(|i| format!("p{i}@example.com")).collect();
        let on: Vec<&str> = many.iter().map(String::as_str).collect();
        let s = of(&env(vec![view(Role::Admin, Some(("pro", 86400)), &on)], true), Some(claude()), ALICE);
        assert_eq!((s.step, s.action), (Step::Slot, Action::Upgrade));
        assert!(s.why.contains("换下一个") && s.why.contains("Max") && !s.why.contains("72"), "{}", s.why);
    }

    #[test]
    fn an_expired_plan_only_matters_for_downloading() {
        let late = || view(Role::Admin, Some(("free", -86400)), &[ALICE]);
        let s = of(&env(vec![late()], false), Some(claude()), ALICE);
        assert_eq!((s.step, s.action), (Step::Service, Action::Renew));
        assert!(s.why.contains("再验证一次邮箱"), "{}", s.why);
        assert_eq!(step(&env(vec![late()], true), ALICE), (Step::Ready, Action::None), "装好了的照常打得开");
        // 凭证里没有网关地址（离线激活的）：下载不了
        let mut offline = view(Role::Admin, Some(("pro", 86400)), &[ALICE]);
        offline.endpoint = String::new();
        assert_eq!(step(&env(vec![offline], false), ALICE), (Step::Service, Action::Renew));
    }

    #[test]
    fn the_three_lines_show_where_we_are() {
        let e = env(vec![view(Role::Admin, Some(("max", 86400)), &[BOB])], false);
        let s = of(&e, Some(claude()), ALICE);
        let l = s.lines(&e, Paint::Plain);
        assert!(l[0].contains('✓') && l[0].contains("◆ Max，独立浏览器 1/200"), "{l:?}");
        assert!(l[1].contains("› 安装内核") && l[1].contains("150 MB"), "{l:?}");
        assert!(l[2].contains("· 启用账号"), "没轮到的不打勾：{l:?}");
        let V::Dict(d) = s.doc() else { panic!("是对象") };
        assert_eq!((d.str("step").as_deref(), d.str("action").as_deref()), (Some("kernel"), Some("install")));
        let done: Vec<bool> =
            d.list("steps").expect("三步").items().iter().map(|x| x.as_dict().is_some_and(|x| x.truthy("done"))).collect();
        assert_eq!(done, [true, false, false]);
    }
}
