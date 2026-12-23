//! 一个账号用哪个浏览器、换成独立浏览器还差哪一步（docs/dev/browser.md「用哪个浏览器」「安装引导」）。
//!
//! 启用了独立浏览器的账号用 CCA-Chromium，别的用本机的 Google Chrome，和以前一样，个数不限（[`browser_of`]）。换成独立浏览器有两步：
//! 1. 下载：CCA-Chromium 装好没有（一台 Mac 装一次，几个账号共用）。它经一个激活过的 Team 下载；
//! 2. 启用：占一个名额。账号的 Team 还没激活、账号不在 Team 里时，先给它开免费版：不用注册，也不问什么（`BS_ENROLL`）。
//!
//! 终端里的 `cca browser setup`、打开浏览器之前的检查、App 的账号页、手机上看到的都照这里算出来的一份，界面不重算。

use super::kernel::{detect_active_browser, detect_system_chrome, ActiveBrowser};
use super::{config, hold, record_of};
use crate::cmd::team::commercial::{
    all_team_browser_views, find_in, gives_kernel, resolve_in, slot_in, Block, TeamBrowserView, FREE_MAX_TEAMS,
    FREE_SWAP_COOLDOWN_SECS,
};
use crate::cmd::team::plans::{badge, label_of, next_of, paid_labels, plan_of, Paint, FREE};
use crate::core::model::{adir, is_api, parse_key};
use crate::core::team::{teams, Role, Team};
use crate::core::tool::{t, Tool};
use crate::py::obj::{Dict, V};
use crate::py::text::sh_quote;
use crate::py::time::time;
use crate::py::R;
use crate::{dict, list, out};

/// 现在在哪一步
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Kernel,
    Slot,
    Ready,
}

impl Step {
    pub fn id(self) -> &'static str {
        match self {
            Step::Kernel => "kernel",
            Step::Slot => "slot",
            Step::Ready => "ready",
        }
    }
}

/// 下一步做什么（界面照它给按钮，终端照它往下走）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    /// 下载、安装内核（`enroll` 时先开免费版）
    Install,
    /// 给这个账号启用独立浏览器（有空位）
    Enable,
    /// 它的 Team 还没激活、它不在 Team 里：开免费版，顺带给它启用
    Enroll,
    /// 满了、到期了：换下一个不用的账号，或者升级、续上套餐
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
            Action::Install => "install",
            Action::Enable => "enable",
            Action::Enroll => "enroll",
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
    /// 启用了独立浏览器的用的
    pub browser: Option<ActiveBrowser>,
    /// 没启用的用的：本机的 Google Chrome
    pub chrome: Option<ActiveBrowser>,
}

impl Env {
    pub fn load() -> Env {
        Env {
            views: all_team_browser_views(),
            teams: teams(),
            models: config::models(),
            browser: detect_active_browser(),
            chrome: detect_system_chrome(),
        }
    }

    /// 现在拿哪个浏览器打开这个账号：同 [`browser_of`]；没装、启用了这会儿还用不了的是 None
    pub fn opens(&self, tool: &Tool, email: &str) -> Option<&ActiveBrowser> {
        match slot_in(&self.views, tool, email) {
            Ok(Some(_)) => self.browser.as_ref(),
            Ok(None) => self.chrome.as_ref(),
            Err(_) => None,
        }
    }

    /// 这个账号用不用独立浏览器
    pub fn dedicated(&self, tool: &Tool, email: &str) -> bool {
        matches!(slot_in(&self.views, tool, email), Ok(Some(_)))
    }
}

/// 用哪个浏览器：启用了独立浏览器的（dedicated）用 CCA-Chromium（关了自动更新的停在它那一版：hold.rs），别的用本机的 Google Chrome
pub fn browser_of(key: &str, dedicated: bool) -> Option<ActiveBrowser> {
    if !dedicated {
        return detect_system_chrome();
    }
    hold::pinned(record_of(&adir(key)).as_ref()).or_else(detect_active_browser)
}

/// 没有能用的浏览器时说的一句
pub const MISSING: &str =
    "这台 Mac 上没有装 Google Chrome，没有打开：系统默认的浏览器用不了这个账号的资料和出口。装上它，或者运行 cca browser setup 换成独立浏览器";

/// 这台设备管不管得了这个 Team
pub fn admin_of(t: &Team) -> bool {
    t.role == Role::Admin || t.coadmin()
}

/// 一个 Team 现在的套餐和名额（激活过的；没激活的是 None）
#[derive(Clone, Debug)]
pub struct Plan {
    pub id: String,
    pub used: i64,
    pub max: i64,
    /// 付费的到期了：启用过的照常能用，再启用的按免费版的个数算
    pub expired: bool,
}

fn plan_in(v: &TeamBrowserView) -> Option<Plan> {
    let g = v.grant.as_ref()?;
    Some(Plan {
        id: g.plan.clone(),
        used: v.enabled_profiles().len() as i64,
        max: g.effective_max_profiles() as i64,
        expired: g.is_expired_at(time() as i64),
    })
}

#[derive(Clone)]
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
    /// 先给 `team`（空的是新建「个人组」）开免费版：这台 Mac 上还没有激活过的 Team，或者这个账号的还没激活
    pub enroll: bool,
    /// 开之前先把这台 Mac 上自己的账号放进 `team`：它是以前建的「个人组」，这个账号是后来加的
    pub put: bool,
    /// 两步各自好了没有
    pub kernel: bool,
    pub slot: bool,
}

/// 内核大概多大（给人看的：下载前还不知道准数）
const KERNEL_SIZE: &str = "约 150 MB";

/// 换成独立浏览器还差哪一步（账号现在打不打得开是 `Env::opens`）。tool 是空的：没挑账号，只看下载那一步
pub fn of(env: &Env, tool: Option<&Tool>, email: &str) -> Setup {
    let own = tool.and_then(|t| find_in(&env.views, t, email));
    // 启用那一步还差什么：占着名额的、没挑账号的没有
    let slot = match tool.map(|t| resolve_in(&env.views, t, email)) {
        None | Some(Ok(Some(_))) => None,
        Some(Ok(None)) => Some(enroll_why(env, own)),
        Some(Err((block, why))) => own.map(|v| slot_why(block, why, v, admin_of(&v.team), plan_in(v).as_ref())),
    };
    let mut s = Setup {
        step: Step::Ready,
        action: Action::None,
        team: None,
        admin: false,
        plan: None,
        why: String::new(),
        enroll: false,
        put: false,
        kernel: env.browser.is_some(),
        slot: slot.is_none(),
    };
    let about = |s: &mut Setup, v: &TeamBrowserView| {
        s.team = Some((v.team.id.clone(), v.team.name.clone()));
        s.admin = admin_of(&v.team);
        s.plan = plan_in(v);
    };
    if let Some(v) = own {
        about(&mut s, v);
    }
    let fresh = matches!(slot, Some((Action::Enroll, _)));
    // 要请管理员做的：先别让人下载 150 MB
    let waits = matches!(slot, Some((Action::Ask, _)));
    if !s.kernel && !waits {
        s.step = Step::Kernel;
        s.action = Action::Install;
        // 经账号自己的 Team 下载，不行的话经别的激活过的
        match own.into_iter().chain(&env.views).find(|v| gives_kernel(v)).filter(|_| !fresh) {
            Some(v) => {
                about(&mut s, v);
                s.why = format!("从「{}」的通道下载，{KERNEL_SIZE}，只装一次，几个账号共用", v.team.name);
            }
            None => {
                s.enroll = true;
                s.why = format!("{KERNEL_SIZE}，只装一次，几个账号共用。免费版就能用，不用注册");
            }
        }
    } else if let Some((action, why)) = slot {
        (s.step, s.action, s.why, s.enroll) = (Step::Slot, action, why, fresh);
    }
    if s.enroll {
        let (team, put) = if fresh {
            home_of(env, own)
        } else {
            // 只是要一条下载的通道：账号自己的（这台管得了的话）→ 管得了的第一个；一个都管不了的新建「个人组」
            (own.map(|v| &v.team).into_iter().chain(&env.teams).find(|t| admin_of(t)), false)
        };
        s.team = team.map(|t| (t.id.clone(), t.name.clone()));
        s.admin = team.is_some();
        (s.plan, s.put) = (None, put);
    }
    s
}

/// 免费版开在哪个 Team：（Team，要不要先把账号放进去）。账号有 Team 的就是它；没有的放进只在这台 Mac 上的那个（接着服务器的不放：会分给别的
/// 设备），一个都没有是 None，新建「个人组」
fn home_of<'a>(env: &'a Env, own: Option<&'a TeamBrowserView>) -> (Option<&'a Team>, bool) {
    match own {
        Some(v) => (Some(&v.team), false),
        None => {
            let local = env.teams.iter().find(|t| t.role == Role::Admin && !t.attached());
            (local, local.is_some())
        }
    }
}

/// 账号的 Team 还没激活，或者它不在 Team 里
fn enroll_why(env: &Env, own: Option<&TeamBrowserView>) -> (Action, String) {
    let free = format!("免费版不用注册，最多 {} 个账号用独立浏览器", FREE.profiles);
    let why = match (own, home_of(env, own).0) {
        (Some(v), _) if !admin_of(&v.team) => {
            let why = format!("「{}」还没激活浏览器服务：请它的管理员激活、给这个账号启用，这边会自动拿到", v.team.name);
            return (Action::Ask, why);
        }
        (Some(v), _) => format!("「{}」还没激活浏览器服务，现在给它开：{free}", v.team.name),
        (None, Some(t)) => format!("这个账号还不在 Team 里：放进「{}」（只在这台 Mac 上），给它启用", t.name),
        (None, None) => format!("先在这台 Mac 上建一个「个人组」：{free}"),
    };
    (Action::Enroll, why)
}

/// 账号的 Team 激活了、这个账号还用不了独立浏览器
fn slot_why(block: Block, why: String, v: &TeamBrowserView, admin: bool, plan: Option<&Plan>) -> (Action, String) {
    let name = &v.team.name;
    let label = plan.map_or(FREE.label.to_string(), |p| label_of(&p.id));
    let (used, max) = plan.map_or((v.enabled_profiles().len() as i64, FREE.profiles), |p| (p.used, p.max));
    let late = plan.is_some_and(|p| p.expired);
    let ask = |what: &str| (Action::Ask, format!("{what}：请「{name}」的管理员弄好，这边会自动拿到"));
    match (block, admin) {
        (Block::Slot, true) if late && used < FREE.profiles => (
            Action::Enable,
            format!(
                "「{name}」的 {label} 套餐到期了，现在按免费版算，还有 {} 个名额（已用 {used}/{}）",
                FREE.profiles - used,
                FREE.profiles
            ),
        ),
        (Block::Slot | Block::Full, true) if late => (
            Action::Upgrade,
            format!("「{name}」的 {label} 套餐到期了：启用过的照常能用，再启用要续上（免费版只有 {} 个）", FREE.profiles),
        ),
        (Block::Slot, true) => {
            (Action::Enable, format!("「{name}」的 {label} 套餐还有 {} 个名额（已用 {used}/{max}）", (max - used).max(0)))
        }
        (Block::Full, true) => {
            let id = plan.map_or(FREE.id, |p| p.id.as_str());
            let up = next_of(id, max).map(|p| format!("升到 {} 有 {} 个", p.label, p.profiles));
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
        (Block::NoKey, _) => (Action::Sync, "这台 Mac 还没有拿到它的配置：同步一次 Team 就好".into()),
        (Block::Slot, false) => ask("还没有给这个账号启用独立浏览器"),
        (Block::Full, false) => ask(&format!("「{name}」的名额满了，没有轮到这个账号")),
        (Block::FreeTeams | Block::Roster, false) => ask(&why_head(&why)),
    }
}

/// 打得开的账号的 `browser.setup`：都好了
pub fn ready_doc(s: &Setup) -> V {
    Setup { step: Step::Ready, action: Action::None, why: String::new(), kernel: true, slot: true, ..s.clone() }.doc()
}

/// 一句话里冒号前面的那一半
fn why_head(why: &str) -> String {
    why.split('：').next().unwrap_or(why).to_string()
}

impl Setup {
    pub fn ready(&self) -> bool {
        self.step == Step::Ready
    }

    /// `_gui state` 账号的 `browser.setup`（还打不开时）、`browser.offer`（用着本机的 Chrome，能换成独立浏览器）（PROTOCOL 2.2）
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
            "steps" => list![step("kernel", self.kernel), step("slot", self.slot)],
        })
    }

    /// 都好了时的一行：用的哪个浏览器、占着哪个 Team 的名额、它是哪一档
    pub fn summary(&self, env: &Env, paint: Paint) -> String {
        let kernel = env.browser.as_ref().map_or(String::new(), |b| format!("{} {}", b.kind.label(), b.version));
        let team = self
            .team
            .as_ref()
            .zip(self.plan.as_ref())
            .map(|((_, name), p)| format!("「{name}」{}，独立浏览器 {}/{}", badge(&p.id, paint), p.used, p.max));
        [Some(kernel), team].into_iter().flatten().filter(|s| !s.is_empty()).collect::<Vec<_>>().join("；")
    }

    /// 终端里的两行：好了的打勾，正在做的标出来
    pub fn lines(&self, env: &Env, paint: Paint) -> Vec<String> {
        let kernel = env.browser.as_ref().map(|b| format!("{} {}", b.kind.label(), b.version));
        let text = |step: Step, later: &str| if step == self.step { self.why.clone() } else { later.to_string() };
        let rows = [
            (Step::Kernel, self.kernel, "下载浏览器", kernel.unwrap_or_else(|| text(Step::Kernel, "启用了再下载"))),
            (Step::Slot, self.slot, "启用账号", if self.slot { String::new() } else { text(Step::Slot, "接着给它启用") }),
        ];
        rows.into_iter()
            .map(|(step, done, name, text)| {
                let now = step == self.step;
                // 内核还没有时，「启用账号」说不上做好了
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
/// - 不带 show：给 bash eval 的几个变量（`BS_WHO`：工具:邮箱，没挑账号的是空的、`BS_OPENS`：现在能拿哪个浏览器打开它（`cca-chromium`、`system-chrome`，
///   打不开是空的）、`BS_READY`：1 是换成独立浏览器的两步都好了、`BS_STEP`、`BS_ACTION`、`BS_TID`、`BS_TEAM`、`BS_ADMIN`、
///   `BS_ENROLL`：1 是要先给 `BS_TID`（空的是新建「个人组」）开免费版、`BS_PUT`：1 是开之前先把自己的账号放进它、`BS_PLAN`、`BS_BADGE`、`BS_USED`、
///   `BS_MAX`、`BS_EXPIRED`：1 是到期了、`BS_NEXT`：往上一档的名字、`BS_PAID`：有激活码的是哪几档、`BS_WHY`）
/// - show：给人看的两行
///
/// 账号写 - 是只看下载那一步（还没挑账号）；第三方 API 账号没有专属的浏览器，也只看那一步
pub fn cmd_browser_setup(args: &[String]) -> R<()> {
    let paint = Paint::of(args.iter().any(|a| a == "--color"));
    let show = args.iter().any(|a| a == "show");
    let key = args.iter().find(|a| !matches!(a.as_str(), "--color" | "show")).map_or("-", String::as_str);
    let env = Env::load();
    let fresh = key == "-";
    let (tool, email) = if fresh {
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
    let have = plan.as_ref().map_or(FREE.profiles, |p| p.max);
    let next = next_of(if id.is_empty() { FREE.id } else { id }, have).map_or("", |p| p.label);
    let flag = |b: bool| if b { "1" } else { "" };
    let who = tool.map_or(String::new(), |x| format!("{}:{}", x.name, email.trim().to_lowercase()));
    // 没写账号的是还没加到这台 Mac 上的（服务器那边要登录的）：加上以后没有名额，用本机的 Google Chrome
    let opens = if fresh { env.chrome.as_ref() } else { tool.and_then(|t| env.opens(t, &email)) }.map_or("", |b| b.kind.id());
    for (k, v) in [
        ("BS_WHO", who),
        ("BS_OPENS", opens.to_string()),
        ("BS_READY", flag(s.ready()).to_string()),
        ("BS_STEP", s.step.id().to_string()),
        ("BS_ACTION", s.action.id().unwrap_or("").to_string()),
        ("BS_TID", tid),
        ("BS_TEAM", team),
        ("BS_ADMIN", flag(s.admin).to_string()),
        ("BS_ENROLL", flag(s.enroll).to_string()),
        ("BS_PUT", flag(s.put).to_string()),
        ("BS_PLAN", id.to_string()),
        ("BS_BADGE", if id.is_empty() { String::new() } else { badge(id, paint) }),
        ("BS_USED", plan.as_ref().map_or(String::new(), |p| p.used.to_string())),
        ("BS_MAX", plan.as_ref().map_or(String::new(), |p| p.max.to_string())),
        ("BS_EXPIRED", flag(plan.as_ref().is_some_and(|p| p.expired)).to_string()),
        ("BS_NEXT", next.to_string()),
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
    use crate::cmd::team::commercial::{load_ed25519_keypair, profile_pid, MemberSeat, PlanGrant, ProfileRoster};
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
            PlanGrant::sign(&kp, TID, ROOT, plan, p.quota(), now - 200_000, now + left).expect("签得出来")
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
            seq: 1,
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
        Env { views, teams, models: Dict::new(), browser, chrome: Some(chrome()) }
    }

    fn chrome() -> ActiveBrowser {
        ActiveBrowser {
            kind: KernelKind::SystemChrome,
            app_path: "/x/Google Chrome.app".into(),
            binary_path: "/x/Google Chrome.app/Contents/MacOS/Google Chrome".into(),
            exec_name: "Google Chrome".into(),
            version: "143.0.7499.41".into(),
            chromium_version: "143.0.7499.41".into(),
        }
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
    /// 哪个 Team 里都没有的账号
    const CAROL: &str = "carol@example.com";

    #[test]
    fn only_the_accounts_with_a_slot_use_our_browser() {
        let opens = |e: &Env, email: &str| e.opens(claude(), email).map(|b| b.kind);
        let e = env(vec![view(Role::Admin, Some(("free", 86400)), &[BOB])], true);
        assert_eq!(opens(&e, BOB), Some(KernelKind::CcaChromium));
        // 没有名额的、不在 Team 里的、它的 Team 没激活的：本机的 Google Chrome，装没装 CCA-Chromium 都一样
        assert_eq!((opens(&e, ALICE), opens(&e, CAROL)), (Some(KernelKind::SystemChrome), Some(KernelKind::SystemChrome)));
        assert_eq!(opens(&env(vec![view(Role::Member, None, &[])], true), ALICE), Some(KernelKind::SystemChrome));
        assert_eq!(opens(&env(Vec::new(), false), ALICE), Some(KernelKind::SystemChrome));
        // 各用各的：有名额的没装 CCA-Chromium、没有名额的没装 Chrome，都打不开，不拿另一个凑合
        assert_eq!(opens(&env(vec![view(Role::Admin, Some(("free", 86400)), &[BOB])], false), BOB), None);
        let mut bare = env(vec![view(Role::Admin, Some(("free", 86400)), &[BOB])], true);
        bare.chrome = None;
        assert_eq!((opens(&bare, ALICE), opens(&bare, BOB)), (None, Some(KernelKind::CcaChromium)));
        // 启用了、名册或者配置还没拿全：也不拿 Chrome 打开它的资料
        let mut v = view(Role::Admin, Some(("pro", 86400)), &[ALICE]);
        v.roster = None;
        assert_eq!(opens(&env(vec![v], true), ALICE), None);
    }

    #[test]
    fn someone_with_nothing_is_walked_through_both_steps() {
        // 一个 Team 都没有：先开一个「个人组」，不问什么
        let s = of(&env(Vec::new(), false), Some(claude()), ALICE);
        assert_eq!((s.step, s.action, s.enroll, s.team.is_none()), (Step::Kernel, Action::Install, true, true));
        assert!(s.why.contains("150 MB") && s.why.contains("不用注册"), "{}", s.why);
        let s = of(&env(Vec::new(), true), Some(claude()), ALICE);
        assert_eq!((s.step, s.action, s.enroll, s.put, s.team.is_none()), (Step::Slot, Action::Enroll, true, false, true));
        assert!(s.why.contains("个人组") && s.why.contains("不用注册"), "{}", s.why);
        // 有自己管的 Team、还没激活：给它开
        let s = of(&env(vec![view(Role::Admin, None, &[])], false), Some(claude()), ALICE);
        assert_eq!((s.step, s.action, s.enroll, s.put, s.admin), (Step::Kernel, Action::Install, true, false, true));
        assert_eq!(s.team.map(|(_, n)| n).as_deref(), Some("示例组"));
        assert_eq!(step(&env(vec![view(Role::Admin, None, &[])], true), ALICE), (Step::Slot, Action::Enroll));
        // 账号不在 Team 里：有只在这台 Mac 上的就放进去；接着服务器的会分给别的设备，不放，新建一个
        let s = of(&env(vec![view(Role::Admin, None, &[])], true), Some(claude()), CAROL);
        assert_eq!((s.action, s.enroll, s.put, s.admin), (Action::Enroll, true, true, true));
        assert!(s.why.contains("放进「示例组」"), "{}", s.why);
        let mut far = view(Role::Admin, Some(("pro", 86400)), &[BOB]);
        far.team.url = "https://team.example.com:18443".into();
        let s = of(&env(vec![far], true), Some(claude()), CAROL);
        assert_eq!((s.action, s.enroll, s.put, s.team.is_none()), (Action::Enroll, true, false, true));
        // 激活了：下载，再给账号启用，都好了就不说了
        let free = || view(Role::Admin, Some(("free", 86400)), &[BOB]);
        let s = of(&env(vec![free()], false), Some(claude()), ALICE);
        assert_eq!((s.step, s.action, s.enroll), (Step::Kernel, Action::Install, false));
        assert!(s.why.contains("示例组"), "{}", s.why);
        assert_eq!(step(&env(vec![free()], true), ALICE), (Step::Slot, Action::Enable));
        assert_eq!(step(&env(vec![free()], true), BOB), (Step::Ready, Action::None));
    }

    #[test]
    fn members_are_not_told_to_download_for_nothing() {
        // 只是成员，账号的 Team 还没激活、没轮到这个账号：要请管理员，装没装都先说这个，不让人白下载
        for grant in [None, Some(("pro", 86400))] {
            for kernel in [false, true] {
                let s = of(&env(vec![view(Role::Member, grant, &[BOB])], kernel), Some(claude()), ALICE);
                assert_eq!((s.step, s.action, s.enroll, s.admin), (Step::Slot, Action::Ask, false, false), "{grant:?} {kernel}");
                assert!(s.why.contains("示例组") && s.why.contains("管理员"), "{}", s.why);
            }
        }
        // 启用了、这台的凭证发下来了：经它下载
        let s = of(&env(vec![view(Role::Member, Some(("pro", 86400)), &[ALICE])], false), Some(claude()), ALICE);
        assert_eq!((s.step, s.action, s.enroll, s.team.is_some()), (Step::Kernel, Action::Install, false, true));
        // 没挑账号，只看下载那一步：成员的 Team 没激活，自己新建一个来下载
        let s = of(&env(vec![view(Role::Member, None, &[])], false), None, "");
        assert_eq!((s.step, s.action, s.enroll, s.team.is_none()), (Step::Kernel, Action::Install, true, true));
    }

    #[test]
    fn a_full_plan_says_what_the_next_one_gives() {
        let on = ["b1@example.com", "b2@example.com", "b3@example.com"];
        let s = of(&env(vec![view(Role::Admin, Some(("free", 86400)), &on)], true), Some(claude()), ALICE);
        assert_eq!((s.step, s.action), (Step::Slot, Action::Upgrade));
        assert!(s.why.contains("3/3") && s.why.contains("Pro") && s.why.contains("20"), "{}", s.why);
        assert!(s.why.contains("72 小时") && !s.why.contains("换下"), "免费版当场换不了：{}", s.why);
        // 付费的满了：当场换得了
        let pro = plan_of("pro").expect("表里有").profiles;
        let many: Vec<String> = (0..pro).map(|i| format!("p{i}@example.com")).collect();
        let on: Vec<&str> = many.iter().map(String::as_str).collect();
        let s = of(&env(vec![view(Role::Admin, Some(("pro", 86400)), &on)], true), Some(claude()), ALICE);
        assert_eq!((s.step, s.action), (Step::Slot, Action::Upgrade));
        assert!(s.why.contains("换下一个") && s.why.contains("Max") && !s.why.contains("72"), "{}", s.why);
    }

    #[test]
    fn an_expired_plan_keeps_what_was_on() {
        let late = |on: &[&str]| view(Role::Admin, Some(("pro", -86400)), on);
        // 启用过的照常打得开，也照常下载得了
        assert_eq!(step(&env(vec![late(&[ALICE])], true), ALICE), (Step::Ready, Action::None));
        let s = of(&env(vec![late(&[ALICE])], false), Some(claude()), ALICE);
        assert_eq!((s.step, s.action, s.enroll), (Step::Kernel, Action::Install, false));
        // 再启用的按免费版的 3 个算：有空位就启用，没有就要续上
        let s = of(&env(vec![late(&[BOB])], true), Some(claude()), ALICE);
        assert_eq!((s.step, s.action), (Step::Slot, Action::Enable));
        assert!(s.why.contains("到期了") && s.why.contains("1/3"), "{}", s.why);
        let s = of(&env(vec![late(&[BOB, "b2@example.com", "b3@example.com"])], true), Some(claude()), ALICE);
        assert_eq!((s.step, s.action), (Step::Slot, Action::Upgrade));
        assert!(s.why.contains("续上") && s.plan.is_some_and(|p| p.expired), "{}", s.why);
        // 免费版没有到期这回事
        let free = view(Role::Admin, Some(("free", -86400)), &[BOB]);
        assert_eq!(step(&env(vec![free], true), ALICE), (Step::Slot, Action::Enable));
    }

    #[test]
    fn a_missing_roster_is_synced_again() {
        let mut v = view(Role::Admin, Some(("pro", 86400)), &[ALICE]);
        v.roster = None;
        assert_eq!(step(&env(vec![v], true), ALICE), (Step::Slot, Action::Roster));
    }

    #[test]
    fn the_lines_show_where_we_are() {
        let e = env(vec![view(Role::Admin, Some(("max", 86400)), &[BOB])], false);
        let s = of(&e, Some(claude()), ALICE);
        let l = s.lines(&e, Paint::Plain);
        assert_eq!(l.len(), 2);
        assert!(l[0].contains("› 下载浏览器") && l[0].contains("150 MB") && l[0].contains("示例组"), "{l:?}");
        assert!(l[1].contains("· 启用账号"), "没轮到的不打勾：{l:?}");
        let V::Dict(d) = s.doc() else { panic!("是对象") };
        assert_eq!((d.str("step").as_deref(), d.str("action").as_deref()), (Some("kernel"), Some("install")));
        let done: Vec<bool> =
            d.list("steps").expect("两步").items().iter().map(|x| x.as_dict().is_some_and(|x| x.truthy("done"))).collect();
        assert_eq!(done, [false, false]);
        let e = env(vec![view(Role::Admin, Some(("max", 86400)), &[BOB])], true);
        let l = of(&e, Some(claude()), ALICE).lines(&e, Paint::Plain);
        assert!(l[0].contains("✓ 下载浏览器") && l[1].contains("› 启用账号") && l[1].contains("1/60"), "{l:?}");
    }
}
