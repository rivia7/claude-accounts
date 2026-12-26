//! 浏览器服务的套餐档位：一张表，`cca`（显示、激活、升级的提示）和授权网关（签发时的默认配额）同用（docs/dev/browser.md「套餐」）。
//!
//! 各档设备都不限，功能只差一样：云端备份是付费的才有（留几份、一份多大跟着档位走），别的都一样（CCA-Chromium、按账号固定的配置和它的同步、
//! 这台 Mac 上的备份）。卖的是独立浏览器的个数。一个 Team 手里的配额以网关签的 `PlanGrant` 为准（这张表改了不影响已经买了的）；这里只给叫法、档位、先后和签发时的默认值。
//!
//! 客户端只看 `plan` 的样子对不对（`plan_ok`）：不认得的照它自己的名字显示、不画徽记，以后加的档位在旧的 cca 上不会被当成没激活
//! （4.1.0-beta.3 及以前只认 free、pro、business，不认得的当没激活）。网关签发时只认表里的。

use super::commercial::{
    all_team_browser_views, ABS_VAULT_MAX_BYTES, DEFAULT_VAULT_MAX_BYTES, FREE_MAX_PROFILES, FREE_MAX_TEAMS,
    FREE_SWAP_COOLDOWN_SECS,
};
use super::fail;
use crate::py::obj::{Dict, List, V};
use crate::py::proc::getenv;
use crate::py::uni::width;
use crate::py::{json, R};
use crate::{dict, out};

/// 一档套餐
#[derive(Debug, PartialEq, Eq)]
pub struct Plan {
    /// 写进 `PlanGrant.plan` 的
    pub id: &'static str,
    /// 给人看的叫法（各端一样，不翻译）
    pub label: &'static str,
    /// 档位：徽记和颜色照它。和账号自己的套餐（`plan_tier`）同一套取值，各端画法一样
    pub tier: &'static str,
    /// 最多几个独立浏览器（账号）
    pub profiles: i64,
    /// 云端给每个账号留几份备份；0 是这一档没有云端备份
    pub versions: i64,
    /// 云端一份备份最大多少字节
    pub vault_bytes: i64,
    /// 列不列进对照表：Business 是 4.1.0-beta.3 及以前的叫法，照旧认，不再列
    pub listed: bool,
}

/// 凭证、给界面的表里还带着的「最多几台成员设备」：哪一档都不限，写字段能写的最大值（旧的 cca 和 App 还读它）
pub const SEATS: i64 = 10_000;

/// 免费版：不用注册、不会到期，没有云端备份
pub const FREE: Plan = Plan {
    id: "free",
    label: "Free",
    tier: "entry",
    profiles: FREE_MAX_PROFILES as i64,
    versions: 0,
    vault_bytes: 0,
    listed: true,
};

/// 从低到高（升级的提示照这个先后）
pub const PLANS: &[Plan] = &[
    FREE,
    Plan {
        id: "pro",
        label: "Pro",
        tier: "standard",
        profiles: 20,
        versions: 10,
        vault_bytes: DEFAULT_VAULT_MAX_BYTES * 2,
        listed: true,
    },
    Plan {
        id: "max",
        label: "Max",
        tier: "advanced",
        profiles: 60,
        versions: 20,
        vault_bytes: DEFAULT_VAULT_MAX_BYTES * 4,
        listed: true,
    },
    Plan {
        id: "business",
        label: "Business",
        tier: "advanced",
        profiles: 200,
        versions: 25,
        vault_bytes: DEFAULT_VAULT_MAX_BYTES * 4,
        listed: false,
    },
    Plan {
        id: "ultra",
        label: "Ultra",
        tier: "premium",
        profiles: 200,
        versions: 20,
        vault_bytes: DEFAULT_VAULT_MAX_BYTES * 4,
        listed: true,
    },
];

/// 一份凭证里的配额。先后按浏览器的个数，一样多的再看云端留几份、一份多大
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct Quota {
    pub profiles: i64,
    pub versions: i64,
    pub vault_bytes: i64,
}

impl Quota {
    /// 收进凭证写得下的范围（`PlanGrant::from_dict` 查的就是这几个）。凭证里写不了 0：有没有云端看档位（`cloud_of`），不看这两个数
    pub fn clamped(self) -> Quota {
        Quota {
            profiles: self.profiles.clamp(1, 10_000),
            versions: self.versions.clamp(1, 100),
            vault_bytes: self.vault_bytes.clamp(1024, ABS_VAULT_MAX_BYTES),
        }
    }
}

impl Plan {
    pub fn quota(&self) -> Quota {
        Quota { profiles: self.profiles, versions: self.versions, vault_bytes: self.vault_bytes }
    }

    /// 维护者直签（`--owner`）的配额：同一档的，浏览器十倍、云端两倍（不超过凭证本身的上限）
    pub fn owner_quota(&self) -> Quota {
        let q = self.quota();
        Quota {
            profiles: q.profiles.saturating_mul(10),
            versions: q.versions.saturating_mul(2),
            vault_bytes: q.vault_bytes.saturating_mul(2),
        }
        .clamped()
    }

    pub fn paid(&self) -> bool {
        self.id != "free"
    }

    /// 有没有云端备份
    pub fn cloud(&self) -> bool {
        self.versions > 0
    }
}

/// 这一档有没有云端备份：不认得的（以后加的）都是付费的，算有
pub fn cloud_of(id: &str) -> bool {
    plan_of(id).map_or(id != FREE.id, Plan::cloud)
}

/// 套餐的样子对不对：小写字母开头，后面是小写字母、数字、`_`、`-`，最长 16 个字
/// （它直接拼进凭证的签名原文：不能有分隔用的 NUL，也不给界面带进奇怪的字）
pub fn plan_ok(plan: &str) -> bool {
    plan.len() <= 16
        && plan.bytes().next().is_some_and(|b| b.is_ascii_lowercase())
        && plan.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// 表里的这一档；不认得的是 None
pub fn plan_of(id: &str) -> Option<&'static Plan> {
    PLANS.iter().find(|p| p.id == id)
}

/// 网关能签发的付费档位（激活码、维护者直签）
pub fn paid_plan(id: &str) -> Option<&'static Plan> {
    plan_of(id).filter(|p| p.paid())
}

/// 网关能签发的付费档位的名字，给人看的（`pro、max、ultra`）
pub fn paid_ids() -> String {
    PLANS.iter().filter(|p| p.paid() && p.listed).map(|p| p.id).collect::<Vec<_>>().join("、")
}

/// 付费档位的叫法，给人看的（`Pro、Max、Ultra`）
pub fn paid_labels() -> String {
    PLANS.iter().filter(|p| p.paid() && p.listed).map(|p| p.label).collect::<Vec<_>>().join("、")
}

/// 给人看的叫法：不认得的是它的名字、首字母大写
pub fn label_of(id: &str) -> String {
    if let Some(p) = plan_of(id) {
        return p.label.to_string();
    }
    let mut cs = id.chars();
    cs.next().map_or(String::new(), |c| c.to_ascii_uppercase().to_string() + cs.as_str())
}

/// 档位：不认得的是空的（界面不画徽记）
pub fn tier_of(id: &str) -> &'static str {
    plan_of(id).map_or("", |p| p.tier)
}

/// 价钱：`$9`、`¥44.91`（cents 是最小的单位；整数的不写小数）
pub fn money(currency: &str, cents: i64) -> String {
    let sign = if currency == "cny" { "¥" } else { "$" };
    match (cents / 100, cents % 100) {
        (whole, 0) => format!("{sign}{whole}"),
        (whole, rest) => format!("{sign}{whole}.{rest:02}"),
    }
}

/// 往上一档（还列着的），而且名额比现在的（have）多：直接签的、以前签的能比表里的多，别叫人换成更少的。最高的、不认得的、没有更多的是 None
pub fn next_of(id: &str, have: i64) -> Option<&'static Plan> {
    let at = PLANS.iter().position(|p| p.id == id)?;
    PLANS.iter().skip(at + 1).find(|p| p.listed && p.profiles > have)
}

fn plan_dict(p: &Plan) -> Dict {
    dict! {
        "id" => p.id, "label" => p.label, "tier" => p.tier, "paid" => p.paid(),
        "profiles" => p.profiles, "seats" => SEATS, "vault_versions" => p.versions, "vault_max_bytes" => p.vault_bytes,
        "teams" => if p.paid() { V::None } else { V::Int(FREE_MAX_TEAMS as i64) },
        "swap_hours" => if p.paid() { V::Int(0) } else { V::Int(FREE_SWAP_COOLDOWN_SECS / 3600) },
    }
}

/// 给界面的对照表（`_gui state` 的 `config.browser_plans`、`cca team plans --json`）：还列着的几档，从低到高
pub fn plans_doc() -> V {
    V::List(List::from_vec(PLANS.iter().filter(|p| p.listed).map(|p| V::Dict(plan_dict(p))).collect()))
}

/// 给界面的往上一档：`{id, label, tier}`；没有是 null
pub fn next_doc(id: &str, have: i64) -> V {
    next_of(id, have).map_or(V::None, |p| V::Dict(dict! { "id" => p.id, "label" => p.label, "tier" => p.tier }))
}

// ---- 终端里怎么画 ----

/// 终端能用几种颜色
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paint {
    /// 不上色（不是终端、设了 NO_COLOR）：只出记号和字
    Plain,
    /// 16 色
    Basic,
    /// 256 色
    Rich,
}

impl Paint {
    /// color：要不要上色（bash 看过输出是不是终端、有没有 NO_COLOR 才带 `--color`）
    pub fn of(color: bool) -> Paint {
        if !color {
            return Paint::Plain;
        }
        let env = |k: &str| getenv(k).unwrap_or_default();
        if env("TERM").contains("256color") || matches!(env("COLORTERM").as_str(), "truecolor" | "24bit") {
            Paint::Rich
        } else {
            Paint::Basic
        }
    }

    pub fn dim(self, s: &str) -> String {
        if self == Paint::Plain {
            s.to_string()
        } else {
            format!("\x1b[2m{s}\x1b[0m")
        }
    }

    pub fn ok(self, s: &str) -> String {
        if self == Paint::Plain {
            s.to_string()
        } else {
            format!("\x1b[32m{s}\x1b[0m")
        }
    }

    pub fn warn(self, s: &str) -> String {
        if self == Paint::Plain {
            s.to_string()
        } else {
            format!("\x1b[33m{s}\x1b[0m")
        }
    }

    pub fn bold(self, s: &str) -> String {
        if self == Paint::Plain {
            s.to_string()
        } else {
            format!("\x1b[1m{s}\x1b[0m")
        }
    }
}

/// 档位的记号：一档比一档足，和 Mac、手机上画的一样（圈、圆、菱形、四角星）
fn mark_of(tier: &str) -> &'static str {
    match tier {
        "entry" => "○",
        "standard" => "●",
        "advanced" => "◆",
        "premium" => "✦",
        _ => "",
    }
}

/// 最高一档的字从左到右换颜色：Logo 的渐变（蓝 → 紫 → 玫红 → 琥珀）在 256 色里最近的几种
const SPECTRUM: [u8; 7] = [33, 63, 99, 134, 170, 204, 214];

/// 终端里的套餐徽标：`◆ Max`。颜色只表达档位：灰、蓝、紫、渐变
pub fn badge(id: &str, paint: Paint) -> String {
    tier_badge(&label_of(id), tier_of(id), paint)
}

/// 同上，给出叫法和档位（entry | standard | advanced | premium）：账号的套餐也用同一套记号
pub fn tier_badge(label: &str, tier: &str, paint: Paint) -> String {
    let mark = mark_of(tier);
    let text = if mark.is_empty() { label.to_string() } else { format!("{mark} {label}") };
    let code = match (paint, tier) {
        (Paint::Plain, _) | (_, "") => return text,
        (Paint::Rich, "premium") => {
            let cs: Vec<char> = text.chars().collect();
            let last = cs.len().saturating_sub(1).max(1);
            let mut out = String::from("\x1b[1m");
            for (i, c) in cs.iter().enumerate() {
                let at = i * (SPECTRUM.len() - 1) / last;
                out.push_str(&format!("\x1b[38;5;{}m{c}", SPECTRUM.get(at).copied().unwrap_or(214)));
            }
            out.push_str("\x1b[0m");
            return out;
        }
        (Paint::Rich, "entry") => "38;5;245",
        (Paint::Rich, "standard") => "1;38;5;33",
        (Paint::Rich, _) => "1;38;5;135",
        (Paint::Basic, "entry") => "2",
        (Paint::Basic, "standard") => "1;34",
        (Paint::Basic, "advanced") => "1;35",
        (Paint::Basic, _) => "1;36",
    };
    format!("\x1b[{code}m{text}\x1b[0m")
}

/// 最高一档的牌子的底色，九格（「 ✦ Ultra 」）一格一种：同一条渐变，头尾补齐
const PLATE: [u8; 9] = [27, 33, 63, 99, 134, 170, 204, 209, 214];

/// 一个激活了浏览器服务的 Team：哪一档、到期了没有、叫什么（选账号的菜单、启动时的横幅）
pub struct Mark {
    pub id: String,
    pub late: bool,
    pub name: String,
}

/// Team 的牌子：实心的，白字写在这一档颜色的底上（`cca team`、选账号的菜单、启动时；App、手机上的也是实心的）。最低一档没有底，
/// 最高一档的底从左到右换颜色；到期了的（late）照最低一档画，字还是那一档的。和 `badge` 分开：那个是一句话里提到哪一档，
/// 这个说的是这个 Team 是谁。不上色时两个一样，只出记号和字
pub fn plate(id: &str, late: bool, paint: Paint) -> String {
    let (tier, text) = (if late { "entry" } else { tier_of(id) }, badge(id, Paint::Plain));
    let code = match (paint, tier) {
        (Paint::Plain, _) => return text,
        (Paint::Rich, "premium") => {
            let cs: Vec<char> = format!(" {text} ").chars().collect();
            let last = cs.len().saturating_sub(1).max(1);
            let mut out = String::new();
            for (i, c) in cs.iter().enumerate() {
                let at = i * (PLATE.len() - 1) / last;
                out.push_str(&format!("\x1b[1;38;5;231;48;5;{}m{c}", PLATE.get(at).copied().unwrap_or(214)));
            }
            out.push_str("\x1b[0m");
            return out;
        }
        (Paint::Rich, "entry") => "38;5;245",
        (Paint::Rich, "standard") => "1;38;5;231;48;5;33",
        (Paint::Rich, "advanced") => "1;38;5;231;48;5;99",
        (Paint::Basic, "entry") => "2",
        (Paint::Basic, "standard") => "1;37;44",
        (Paint::Basic, "advanced") => "1;37;45",
        (Paint::Basic, "premium") => "1;37;46",
        // 认不出的档位：反白
        _ => "1;7",
    };
    format!("\x1b[{code}m {text} \x1b[0m")
}

/// `plate` 占几格（颜色的控制序列不占）
fn plate_width(id: &str, paint: Paint) -> usize {
    width(&badge(id, Paint::Plain)) + if paint == Paint::Plain { 0 } else { 2 }
}

/// 卡片第 at 行（一共 of 行）左边的那一道竖条，连着后面的一格；最高一档从上到下换颜色，没激活、到期了的是灰的。不上色时是两格空
fn edge(id: &str, late: bool, paint: Paint, at: usize, of: usize) -> String {
    let code = match (paint, if late { "entry" } else { tier_of(id) }) {
        (Paint::Plain, _) => return "  ".into(),
        (Paint::Rich, "premium") => {
            let k = at * (SPECTRUM.len() - 1) / of.saturating_sub(1).max(1);
            format!("38;5;{}", SPECTRUM.get(k).copied().unwrap_or(214))
        }
        (Paint::Rich, "standard") => "38;5;33".into(),
        (Paint::Rich, "advanced") => "38;5;99".into(),
        (Paint::Basic, "standard") => "34".into(),
        (Paint::Basic, "advanced") => "35".into(),
        (Paint::Basic, "premium") => "36".into(),
        _ => "2".into(),
    };
    format!("\x1b[{code}m┃\x1b[0m ")
}

/// 终端里一个 Team 的卡片：第一行是牌子（没激活的没有，id 是空的）和名字，下面一行说一件事，左边一道这一档颜色的竖条。
/// to：牌子那一栏补到几格宽（几个 Team 列在一起时名字对齐），一个的写 0
pub fn card(id: &str, late: bool, name: &str, rows: &[String], to: usize, paint: Paint) -> Vec<String> {
    let mark = if id.is_empty() { String::new() } else { pad(&plate(id, late, paint), plate_width(id, paint), to) + "  " };
    let mut out = vec![mark + name];
    out.extend(rows.iter().enumerate().map(|(i, r)| edge(id, late, paint, i, rows.len()) + r));
    out
}

/// 几个 Team 的牌子里最宽的占几格（`card` 的 to）
pub fn widest<'a>(ids: impl Iterator<Item = &'a str>, paint: Paint) -> usize {
    ids.filter(|id| !id.is_empty()).map(|id| plate_width(id, paint)).max().unwrap_or(0)
}

/// 选账号的菜单标题下面的那一行：这台设备的 Team 各是哪一档。一行放不下的不写，说还有几个
pub fn marks_line(teams: &[Mark], cols: usize, paint: Paint) -> String {
    const GAP: &str = "   ";
    let (mut out, mut at) = (String::new(), 0);
    for (i, t) in teams.iter().enumerate() {
        let more = if i + 1 < teams.len() { width(&format!("{GAP}还有 {} 个", teams.len() - i - 1)) } else { 0 };
        let w = plate_width(&t.id, paint) + 1 + width(&t.name) + if i > 0 { GAP.len() } else { 0 };
        if i > 0 && at + w + more > cols {
            out.push_str(&paint.dim(&format!("{GAP}还有 {} 个", teams.len() - i)));
            break;
        }
        if i > 0 {
            out.push_str(GAP);
        }
        out.push_str(&format!("{} {}", plate(&t.id, t.late, paint), t.name));
        at += w;
    }
    out
}

/// 字节数：整数的 MB
pub fn mb_text(n: i64) -> String {
    format!("{} MB", n / (1024 * 1024))
}

/// 用了几个：`███░░░░░░░ 3/10`（满了是黄的）
pub fn bar(used: i64, max: i64, paint: Paint) -> String {
    const CELLS: i64 = 12;
    let max = max.max(1);
    let full = if used <= 0 { 0 } else { (used.min(max) * CELLS / max).clamp(1, CELLS) };
    let cells = "█".repeat(full as usize) + &"░".repeat((CELLS - full) as usize);
    let cells = match paint {
        Paint::Plain => cells,
        _ if used >= max => format!("\x1b[33m{cells}\x1b[0m"),
        _ => cells,
    };
    format!("{cells} {used}/{max}")
}

/// 右边补空格到几格宽（颜色的控制序列不占格，另给出真正的宽度）
fn pad(shown: &str, cells: usize, to: usize) -> String {
    format!("{shown}{}", " ".repeat(to.saturating_sub(cells)))
}

/// 对照表：一档一列，`mine` 是手里有的档位（标出「现在」）
pub fn table(mine: &[String], paint: Paint) -> Vec<String> {
    const HEAD: usize = 18;
    const COL: usize = 14;
    let shown: Vec<&Plan> = PLANS.iter().filter(|p| p.listed || mine.iter().any(|m| m == p.id)).collect();
    let mut out = Vec::new();
    let mut head = " ".repeat(HEAD);
    for p in &shown {
        head.push_str(&pad(&plate(p.id, false, paint), plate_width(p.id, paint), COL));
    }
    out.push(head.trim_end().to_string());
    let mut row = |name: &str, cell: &dyn Fn(&Plan) -> String| {
        let mut l = format!("  {}", pad(name, width(name), HEAD - 2));
        for p in &shown {
            let c = cell(p);
            l.push_str(&pad(&c, width(&c), COL));
        }
        out.push(l.trim_end().to_string());
    };
    row("独立浏览器", &|p| format!("{} 个", p.profiles));
    row("云端备份", &|p| if p.cloud() { format!("各留 {} 份", p.versions) } else { "没有".into() });
    row("单份备份最大", &|p| if p.cloud() { mb_text(p.vault_bytes) } else { "-".into() });
    row("能激活的 Team", &|p| if p.paid() { "不限".into() } else { format!("{FREE_MAX_TEAMS} 个") });
    row("换账号", &|p| if p.paid() { "随时".into() } else { format!("隔 {} 小时", FREE_SWAP_COOLDOWN_SECS / 3600) });
    if !mine.is_empty() {
        let mut l = " ".repeat(HEAD);
        for p in &shown {
            let c = if mine.iter().any(|m| m == p.id) { "▲ 现在" } else { "" };
            l.push_str(&pad(c, width(c), COL));
        }
        out.push(paint.dim(l.trim_end()));
    }
    out
}

/// `py team-plans [table|json|badge 档位] [--color]`（`cca team plans`）：套餐对照表；徽标给 bash 拼进别的话里
pub fn cmd_team_plans(args: &[String]) -> R<()> {
    const USE: &str = "用法: cca team plans [--json]";
    let color = args.iter().any(|a| a == "--color");
    let rest: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--color").collect();
    let paint = Paint::of(color);
    match rest.as_slice() {
        [] | ["table"] => {
            let views = all_team_browser_views();
            let mut mine: Vec<String> = Vec::new();
            for v in &views {
                if let Some(g) = &v.grant {
                    if !mine.contains(&g.plan) {
                        mine.push(g.plan.clone());
                    }
                }
            }
            for l in table(&mine, paint) {
                out!("{l}");
            }
            out!("  设备都不限；云端备份付费的才有，别的功能都一样");
            for v in &views {
                if let Some(g) = &v.grant {
                    let (used, max) = (v.enabled_profiles().len(), g.effective_max_profiles());
                    out!("  「{}」现在是 {}（浏览器 {used}/{max}）", v.team.name, badge(&g.plan, paint));
                }
            }
            Ok(())
        }
        ["json"] => {
            out!(
                "{}",
                json::dumps(
                    &V::Dict(dict! { "version" => 1, "kind" => "browser_plans", "plans" => plans_doc() }),
                    json::Fmt::new().utf8().indent(2)
                )
            );
            Ok(())
        }
        ["badge", id] => {
            out!("{}", badge(id, paint));
            Ok(())
        }
        _ => fail("usage", USE),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn higher_plans_never_give_less() {
        let listed: Vec<&Plan> = PLANS.iter().filter(|p| p.listed).collect();
        for w in listed.windows(2) {
            let (a, b) = (w[0].quota(), w[1].quota());
            assert!(a.profiles < b.profiles, "{} → {}：往上一档浏览器要更多", w[0].id, w[1].id);
            assert!(a.versions <= b.versions && a.vault_bytes <= b.vault_bytes, "{} → {}", w[0].id, w[1].id);
        }
        let profiles: Vec<i64> = listed.iter().map(|p| p.profiles).collect();
        assert_eq!(profiles, [3, 20, 60, 200]);
        let tiers: Vec<&str> = PLANS.iter().filter(|p| p.listed).map(|p| p.tier).collect();
        assert_eq!(tiers, ["entry", "standard", "advanced", "premium"], "列着的四档各有各的徽记");
        for p in PLANS {
            assert!(plan_ok(p.id));
            assert_eq!(p.cloud(), p.paid(), "{}：云端备份付费的才有", p.id);
            assert!(!p.paid() || p.quota() == p.quota().clamped(), "{} 的配额要装得进凭证", p.id);
            assert_eq!(p.owner_quota(), p.owner_quota().clamped());
        }
        assert_eq!((FREE.versions, FREE.vault_bytes), (0, 0));
        assert_eq!(FREE.quota().clamped(), Quota { profiles: 3, versions: 1, vault_bytes: 1024 }, "凭证里写不了 0");
        assert!(!cloud_of("free") && cloud_of("pro") && cloud_of("titan"));
        const MIB: i64 = 1024 * 1024;
        assert_eq!(plan_of("pro").map(Plan::owner_quota), Some(Quota { profiles: 200, versions: 20, vault_bytes: 20 * MIB }));
    }

    #[test]
    fn unknown_plans_still_count_as_plans() {
        assert!(plan_ok("team-plus") && plan_ok("max2"));
        for bad in ["", "Max", "2max", "pro\0x", "a b", "专业版", "abcdefghijklmnopq"] {
            assert!(!plan_ok(bad), "{bad:?}");
        }
        assert_eq!((label_of("max"), label_of("titan"), label_of("")), ("Max".into(), "Titan".into(), String::new()));
        assert_eq!((tier_of("ultra"), tier_of("titan")), ("premium", ""));
        assert_eq!(badge("titan", Paint::Rich), "Titan", "认不出的不画徽记、不上色");
    }

    #[test]
    fn upgrades_go_one_step_up() {
        let next = |p: &str| next_of(p, plan_of(p).map_or(0, |p| p.profiles)).map(|p| p.id);
        assert_eq!((next("free"), next("pro"), next("max"), next("ultra")), (Some("pro"), Some("max"), Some("ultra"), None));
        assert_eq!((next("business"), next("titan")), (None, None), "以前的 Business 和 Ultra 一样多");
        // 手里的和表里的不一样：只说比手里多的
        let from = |id: &str, have: i64| next_of(id, have).map(|p| p.id);
        assert_eq!(from("business", 77), Some("ultra"));
        assert_eq!([50, 60, 200, 500].map(|n| from("pro", n)), [Some("max"), Some("ultra"), None, None]);
        assert!(paid_plan("free").is_none() && paid_plan("max").is_some() && paid_plan("titan").is_none());
    }

    #[test]
    fn badges_tell_the_plans_apart_without_colour() {
        let plain: Vec<String> = PLANS.iter().filter(|p| p.listed).map(|p| badge(p.id, Paint::Plain)).collect();
        assert_eq!(plain, ["○ Free", "● Pro", "◆ Max", "✦ Ultra"]);
        for p in [Paint::Basic, Paint::Rich] {
            let seen: std::collections::BTreeSet<String> = PLANS
                .iter()
                .filter(|x| x.listed)
                .map(|x| badge(x.id, p).split('m').next().unwrap_or_default().to_string() + x.tier)
                .collect();
            assert_eq!(seen.len(), 4);
            for x in PLANS {
                let b = badge(x.id, p);
                assert!(b.starts_with("\x1b[") && b.ends_with("\x1b[0m"), "{b:?}");
            }
        }
        // 渐变：去掉控制序列还是原来的字
        let rich = badge("ultra", Paint::Rich);
        let bare = crate::re!(r"\x1b\[[0-9;]*m").sub("", &rich);
        assert_eq!(bare, "✦ Ultra");
    }

    /// 去掉颜色的控制序列
    fn bare(s: &str) -> String {
        crate::re!(r"\x1b\[[0-9;]*m").sub("", s).to_string()
    }

    #[test]
    fn plates_are_solid_and_say_the_same_words() {
        for p in PLANS.iter().map(|p| p.id).chain(["titan"]) {
            assert_eq!(plate(p, false, Paint::Plain), badge(p, Paint::Plain), "不上色时只出记号和字");
            for (late, paint) in [(false, Paint::Basic), (false, Paint::Rich), (true, Paint::Basic), (true, Paint::Rich)] {
                let s = plate(p, late, paint);
                assert_eq!(bare(&s).trim(), badge(p, Paint::Plain));
                assert_eq!(width(&bare(&s)), plate_width(p, paint), "对齐要的宽度和画出来的一样：{s:?}");
                assert!(s.ends_with("\x1b[0m"), "颜色不漏到后面：{s:?}");
            }
        }
        // 付费的三档有底色，免费版没有；到期了的也没有
        let filled = |id: &str, late: bool| plate(id, late, Paint::Rich).contains("48;5;");
        assert_eq!(["free", "pro", "max", "ultra"].map(|p| filled(p, false)), [false, true, true, true]);
        assert!(["free", "pro", "max", "ultra"].iter().all(|p| !filled(p, true)));
    }

    #[test]
    fn cards_line_up_with_and_without_colour() {
        let rows = ["独立浏览器 1/200 个账号".to_string(), "配置已同步".to_string(), "别的".to_string()];
        let to = widest(["ultra", "", "free"].into_iter(), Paint::Plain);
        assert_eq!(to, width("✦ Ultra"));
        let plain = card("free", false, "个人组", &rows[..1], to, Paint::Plain);
        assert_eq!(plain, ["○ Free   个人组", "  独立浏览器 1/200 个账号"]);
        assert_eq!(card("", false, "没激活的组", &rows[1..2], to, Paint::Plain)[0], "没激活的组", "没激活的没有牌子");
        for paint in [Paint::Basic, Paint::Rich] {
            let c = card("ultra", false, "书房组", &rows, 0, paint);
            assert_eq!(c[1..].iter().map(|l| bare(l)).collect::<Vec<_>>(), rows.clone().map(|r| format!("┃ {r}")));
            assert!(c.iter().skip(1).all(|l| l.starts_with("\x1b[")), "{c:?}");
        }
        let edges: std::collections::BTreeSet<String> = card("ultra", false, "", &rows, 0, Paint::Rich)[1..]
            .iter()
            .map(|l| l.split('m').next().unwrap_or_default().to_string())
            .collect();
        assert_eq!(edges.len(), 3, "最高一档从上到下换颜色");
        let grey = |id: &str, late: bool| card(id, late, "", &rows[..1], 0, Paint::Rich)[1].starts_with("\x1b[2m");
        assert!(
            grey("ultra", true) && grey("free", false) && grey("", false) && !grey("pro", false),
            "到期了的、免费版、没激活的是灰的"
        );
    }

    #[test]
    fn the_menu_line_never_wraps() {
        let t = |id: &str, name: &str| Mark { id: id.into(), late: false, name: name.into() };
        let teams = [t("ultra", "书房组"), t("max", "设计组"), t("pro", "客户组")];
        assert_eq!(marks_line(&[], 80, Paint::Plain), "");
        assert_eq!(marks_line(&teams, 80, Paint::Plain), "✦ Ultra 书房组   ◆ Max 设计组   ● Pro 客户组");
        assert_eq!(marks_line(&teams, 40, Paint::Plain), "✦ Ultra 书房组   还有 2 个");
        for cols in 30..90 {
            for paint in [Paint::Plain, Paint::Rich] {
                assert!(width(&bare(&marks_line(&teams, cols, paint))) <= cols, "{cols} 列放得下");
            }
        }
    }

    #[test]
    fn the_table_lines_up() {
        let t = table(&["max".into()], Paint::Plain);
        assert_eq!(t[0].split_whitespace().collect::<Vec<_>>(), ["○", "Free", "●", "Pro", "◆", "Max", "✦", "Ultra"]);
        let col = |l: &str, what: &str| width(&l[..l.find(what).unwrap_or_else(|| panic!("{l} 里没有 {what}"))]);
        assert_eq!(col(&t[0], "◆"), col(&t[1], "60 个"));
        assert_eq!(
            t[2].split_whitespace().collect::<Vec<_>>(),
            ["云端备份", "没有", "各留", "10", "份", "各留", "20", "份", "各留", "20", "份"]
        );
        assert_eq!(col(&t[0], "◆"), col(t.last().expect("有几行"), "▲"));
        assert!(t.iter().all(|l| width(l) <= 80), "80 列的终端放得下");
        assert_eq!(table(&[], Paint::Plain).len() + 1, t.len(), "还没激活的不标「现在」");
        assert!(table(&["business".into()], Paint::Plain)[0].contains("◆ Business"), "手里是旧的叫法时也列它");
    }

    #[test]
    fn usage_bars() {
        assert_eq!(bar(0, 3, Paint::Plain), "░░░░░░░░░░░░ 0/3");
        assert_eq!(bar(1, 1000, Paint::Plain), "█░░░░░░░░░░░ 1/1000", "用了就看得到一格");
        assert_eq!(bar(3, 3, Paint::Plain), "████████████ 3/3");
        assert!(bar(3, 3, Paint::Basic).starts_with("\x1b[33m"));
    }
}
