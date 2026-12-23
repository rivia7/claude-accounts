//! 授权网关的账本（`commercial-state.json`）：每个 Team 买过什么、启用过哪些账号（匿名的 pid）。没有邮箱、没有账号名、没有密钥。
//!
//! 「现在按哪一档算」不存，每次由买过的照时间推出来（[`standing`]）：到期、续费、换档、退款都不用改账本，各个接口问的是同一个函数。
//! 规矩（docs/dev/browser.md「套餐」）：
//! - 同一档的往后接着加，天数不丢；
//! - 买了更大的当场换上，原来那一档剩的天数留着，大的用完接着用；买了小的排在后面；
//! - 退了款的激活码（码文件里 `"revoked": true`）、钱退回去了的在线付款（`void`）当没买过。
//!
//! 给哪个账号的哪份浏览器配置签过授权也记着（[`Roster::take_config`]），只有摘要：记过的随时再给，新的有个数。

use super::atomic_write_0600;
use crate::cmd::hub::hex32;
use crate::cmd::team::commercial::DEFAULT_VAULT_MAX_BYTES;
use crate::cmd::team::plans::{cloud_of, label_of, plan_ok, Quota, FREE};
use crate::py::fail::os_error_text;
use crate::py::json;
use crate::py::obj::{str_list, Dict, List, V};
use std::collections::{BTreeMap, HashMap};
use std::io;

/// 一次购买：一个激活码、一次在线付款换来多少秒的哪一档。维护者直签的也是一条
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Purchase {
    /// 激活码，或者付款页的编号（`cs_…`，pay.rs）；维护者直签的是空的
    pub code: String,
    pub plan: String,
    pub quota: Quota,
    /// 什么时候买的
    pub at: i64,
    /// 一共多少秒
    pub secs: i64,
    /// 在线付的，钱又退回去了（退款、拒付）：当没买过。激活码的退款写在名单里，不在这里
    pub void: bool,
}

/// 正在用的一档
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Held {
    pub plan: String,
    pub quota: Quota,
    /// 用到什么时候（后面排着的别的档位不算）
    pub exp: i64,
}

/// 一个 Team 现在按什么算
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    /// 正在用的付费套餐；没有就是免费版
    pub held: Option<Held>,
    /// 它用完以后接着用的：（档位，还有多少秒），从先到后
    pub later: Vec<(String, i64)>,
}

impl Standing {
    /// 现在的配额（没有付费套餐的照免费版）
    pub fn quota(&self) -> Quota {
        self.held.as_ref().map_or(FREE.quota(), |h| h.quota)
    }

    /// 最多几个独立浏览器
    pub fn profiles(&self) -> usize {
        usize::try_from(self.quota().profiles).unwrap_or(1)
    }

    /// 有没有云端备份（付费的才有）
    pub fn cloud(&self) -> bool {
        self.held.as_ref().is_some_and(|h| cloud_of(&h.plan))
    }

    /// 现在这一档给人看的叫法
    pub fn label(&self) -> String {
        label_of(self.held.as_ref().map_or(FREE.id, |h| h.plan.as_str()))
    }
}

/// 照买过的推出现在按哪一档算：从第一次买的那一刻往后走，每一刻用的是手里最大的那一档（浏览器多的算大），别的放着不动
pub fn standing<'a>(bought: impl Iterator<Item = &'a Purchase>, now: i64) -> Standing {
    let mut left: Vec<(&Purchase, i64, i64)> =
        bought.filter(|p| p.secs > 0 && !p.void).map(|p| (p, p.at.min(now), p.secs)).collect();
    // 大的在前；一样大的先买的在前
    left.sort_by(|a, b| b.0.quota.cmp(&a.0.quota).then(a.1.cmp(&b.1)));
    let mut marks: Vec<i64> = left.iter().map(|(_, at, _)| *at).collect();
    marks.push(now);
    marks.sort_unstable();
    for (from, to) in marks.iter().zip(marks.iter().skip(1)) {
        let mut span = to.saturating_sub(*from);
        for (_, at, rest) in &mut left {
            if *at <= *from {
                let used = span.min(*rest);
                *rest = rest.saturating_sub(used);
                span = span.saturating_sub(used);
            }
        }
    }
    let mut rows: Vec<(&Purchase, i64)> = Vec::new();
    for (p, _, rest) in left.into_iter().filter(|(_, _, rest)| *rest > 0) {
        match rows.last_mut() {
            Some((q, secs)) if q.plan == p.plan && q.quota == p.quota => *secs = secs.saturating_add(rest),
            _ => rows.push((p, rest)),
        }
    }
    let mut rows = rows.into_iter();
    Standing {
        held: rows.next().map(|(p, rest)| Held { plan: p.plan.clone(), quota: p.quota, exp: now.saturating_add(rest) }),
        later: rows.map(|(p, rest)| (p.plan.clone(), rest)).collect(),
    }
}

/// 兑换一个激活码、在线付一次，结果是哪一种（客户端照它说一句）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Redeemed {
    /// 本来是免费版
    New,
    /// 同一档：往后加
    More,
    /// 换成更大的
    Up,
    /// 比现在的小：排在后面
    Later,
    /// 这个 Team 早就用过这个码：只重发凭证，不加天数
    Again,
}

impl Redeemed {
    /// 正在用着 before 的时候再买 new
    fn of(before: Option<&Held>, new: &Purchase) -> Redeemed {
        match before {
            None => Redeemed::New,
            Some(h) if h.plan == new.plan && h.quota == new.quota => Redeemed::More,
            Some(h) if new.quota > h.quota => Redeemed::Up,
            Some(_) => Redeemed::Later,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Redeemed::New => "new",
            Redeemed::More => "more",
            Redeemed::Up => "up",
            Redeemed::Later => "later",
            Redeemed::Again => "again",
        }
    }
}

/// 没兑换成
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// 用在别的 Team 上了
    Taken,
    /// 这个 Team 用过，而且用完了
    Spent,
}

/// 签过授权的一份浏览器配置
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Config {
    pub pid: String,
    /// 配置摘要的前 32 个 hex
    pub cfg: String,
    /// 第一次签是什么时候
    pub at: i64,
}

/// 一个名额 30 天里能签几份新的配置。正常用的一个账号一台设备一份，升级 cca 时偶尔再一份；没有这个数的话，占一个名额就能要来无数份授权，
/// 授权又不过期
pub const CONFIGS_PER_SLOT: usize = 5;
/// 一个账号 30 天里能签几份新的：反复换的那一个用不光整个 Team 的
pub const CONFIGS_PER_ACCOUNT: usize = 10;
const CONFIGS_WINDOW: i64 = 30 * 86400;

/// 签不了新的配置：谁的份数用完了
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Full {
    Account,
    Team,
}

/// 一个 Team 启用了独立浏览器的账号
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roster {
    pub rev: i64,
    /// 按启用的先后。套餐到期、换小以后可以比名额多：多出来的在前面的后面，续上就又能用
    pub pids: Vec<String>,
    /// 免费版刚移出的：pid → 名额什么时候空出来
    pub cooling: BTreeMap<String, i64>,
    /// 签过授权的配置，先签的在前
    pub configs: Vec<Config>,
    /// 换下来的名单：（版本，什么时候换下来的），先换的在前（[`Roster::takes`]）
    pub replaced: Vec<(i64, i64)>,
}

/// 换下来的名单最多记多少版：换得再勤，账本也不会一直长。没记着的当成旧得太久了
const REPLACED_KEPT: usize = 200;

impl Roster {
    /// 启用的换成这些：版本加一，原来那一版记下什么时候换下来的。grace：换下来的还认多少秒，过了的不用再记
    pub fn replace(&mut self, pids: Vec<String>, now: i64, grace: i64) {
        self.replaced.retain(|(_, at)| now.saturating_sub(*at) < grace);
        if self.rev > 0 && grace > 0 {
            self.replaced.push((self.rev, now));
        }
        if self.replaced.len() > REPLACED_KEPT {
            self.replaced.remove(0);
        }
        self.rev = self.rev.saturating_add(1).max(1);
        self.pids = pids;
    }

    /// 设备手里的第 rev 版名单认不认。最新的认；换下来不到 grace 秒的也认：设备一个小时才和 Team 同步一次，别的管理员刚启用、移出了哪个账号，
    /// 它手里的就是旧的。再旧的不认：移出 Team 的设备拿不到新的那一份，它的凭证又没有到期的日子，靠这个把它挡在外面
    pub fn takes(&self, rev: i64, now: i64, grace: i64) -> bool {
        rev >= self.rev || self.replaced.iter().any(|(r, at)| *r == rev && now.saturating_sub(*at) < grace)
    }

    /// 这个账号启用着、这份配置能签授权吗。启用着的都行（套餐到期、换小以后排在名额后面的也是：启用过的照常能用）；签过的随时再给，
    /// 新的 30 天里有个数：一个账号 [`CONFIGS_PER_ACCOUNT`] 份，整个 Team 一个名额 [`CONFIGS_PER_SLOT`] 份（启用着的比现在的名额多时照启用着的算，
    /// 每一个都轮得到）。能签的告诉是不是新的：新的记上了，要存账本
    pub fn take_config(&mut self, pid: &str, cfg: &str, slots: usize, now: i64) -> Result<bool, Full> {
        let cfg = cfg.get(..32).unwrap_or(cfg);
        if self.configs.iter().any(|c| c.pid == pid && c.cfg == cfg) {
            return Ok(false);
        }
        let since = now.saturating_sub(CONFIGS_WINDOW);
        // 移出去的账号，过了这段时间就不用记了
        let kept = &self.pids;
        self.configs.retain(|c| c.at > since || kept.contains(&c.pid));
        let recent = self.configs.iter().filter(|c| c.at > since);
        if recent.clone().filter(|c| c.pid == pid).count() >= CONFIGS_PER_ACCOUNT {
            return Err(Full::Account);
        }
        if recent.count() >= slots.max(self.pids.len()).saturating_mul(CONFIGS_PER_SLOT) {
            return Err(Full::Team);
        }
        self.configs.push(Config { pid: pid.to_string(), cfg: cfg.to_string(), at: now });
        Ok(true)
    }

    /// 刚记上的那一份没存进账本：当没签过，下次再来还是新的
    pub fn untake_config(&mut self) {
        self.configs.pop();
    }
}

#[derive(Default)]
pub struct Ledger {
    bought: BTreeMap<String, Vec<Purchase>>,
    rosters: BTreeMap<String, Roster>,
}

impl Ledger {
    /// 见过这个 Team（登记过免费版，或者买过）
    pub fn knows(&self, tid: &str) -> bool {
        self.bought.contains_key(tid) || self.rosters.contains_key(tid)
    }

    /// 这个 Team 买过的；一次都没买过是 None
    pub fn bought(&self, tid: &str) -> Option<&[Purchase]> {
        self.bought.get(tid).map(Vec::as_slice).filter(|l| !l.is_empty())
    }

    pub fn roster(&self, tid: &str) -> Option<&Roster> {
        self.rosters.get(tid)
    }

    pub fn roster_mut(&mut self, tid: &str) -> &mut Roster {
        self.rosters.entry(tid.to_string()).or_default()
    }

    /// 兑换一个激活码。revoked：哪些码退了款
    pub fn redeem(&mut self, tid: &str, new: Purchase, revoked: &dyn Fn(&str) -> bool) -> Result<Redeemed, Refused> {
        let now = new.at;
        let live = |l: &[Purchase]| standing(l.iter().filter(|p| !revoked(&p.code)), now).held;
        let owner = self.bought.iter().find(|(_, l)| l.iter().any(|p| p.code == new.code)).map(|(t, _)| t.as_str());
        let before = live(self.bought(tid).unwrap_or_default());
        match owner {
            Some(t) if t != tid => return Err(Refused::Taken),
            Some(_) if before.is_none() => return Err(Refused::Spent),
            Some(_) => return Ok(Redeemed::Again),
            None => {}
        }
        let kind = Redeemed::of(before.as_ref(), &new);
        self.bought.entry(tid.to_string()).or_default().push(new);
        Ok(kind)
    }

    /// 照付款平台说的记一笔在线付的（new.code 是付款页的编号）：没记过的记上，钱已经退回去的就不用记了；记过的只改作废没作废
    /// （拒付打赢了的又算回来）。账本变了是 true
    pub fn settle(&mut self, tid: &str, new: Purchase, revoked: &dyn Fn(&str) -> bool) -> bool {
        if let Some(p) = self.bought.values_mut().flatten().find(|p| p.code == new.code) {
            return std::mem::replace(&mut p.void, new.void) != new.void;
        }
        !new.void && self.redeem(tid, new, revoked).is_ok()
    }

    /// 这个 Team 在线付的这一笔记着没有：没记着是 None；记着的，是不是还算数（钱退回去了的是 false）
    pub fn settled(&self, tid: &str, code: &str) -> Option<bool> {
        self.bought(tid)?.iter().find(|p| p.code == code).map(|p| !p.void)
    }

    /// 这个 Team 记着的这一笔当时是怎么算的：照记在它前面的推一遍
    pub fn how(&self, tid: &str, code: &str, revoked: &dyn Fn(&str) -> bool) -> Option<Redeemed> {
        let list = self.bought(tid)?;
        let at = list.iter().position(|p| p.code == code)?;
        let (before, new) = (list.get(..at)?, list.get(at)?);
        Some(Redeemed::of(standing(before.iter().filter(|p| !revoked(&p.code)), new.at).held.as_ref(), new))
    }

    /// 账本里没有、手里却有的付费凭证（换过服务器、账本丢了、离线签的）：照它还剩的天数补记一条，再兑换新的就不会把它丢了
    pub fn adopt(&mut self, tid: &str, held: Held, now: i64) {
        let secs = held.exp.saturating_sub(now).max(0);
        let list = self.bought.entry(tid.to_string()).or_default();
        list.push(Purchase { code: String::new(), plan: held.plan, quota: held.quota, at: now, secs, void: false });
    }

    /// 维护者直签：换掉以前直签的（比这次大的留着：不会越签越小）
    pub fn owner_sign(&mut self, tid: &str, new: Purchase) {
        let list = self.bought.entry(tid.to_string()).or_default();
        list.retain(|p| !p.code.is_empty() || p.quota > new.quota);
        list.push(new);
    }

    /// 读账本。没有这个文件是空的；有却读不懂的不当成空的（下次存的时候会把它盖掉）
    pub fn load(file: &str, now: i64) -> Result<Ledger, String> {
        let raw = match std::fs::read_to_string(file) {
            Ok(s) => s,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Ledger::default()),
            Err(e) => return Err(format!("账本 {file} 读不了（{}）", os_error_text(&e))),
        };
        let bad = |what: &str| format!("账本 {file} 看不懂（{what}）：先用备份换上，或者把它改对");
        let d = json::loads(&raw).ok().and_then(|v| v.as_dict()).ok_or_else(|| bad("不是 JSON 对象"))?;
        let mut led = Ledger { rosters: rosters_of(&d), ..Ledger::default() };
        match d.get("v").and_then(|v| v.as_int()) {
            Some(1) => {
                // 4.1.0-beta.4 及以前的：原样留一份，退回旧的程序时用得上
                let keep = format!("{file}.v1");
                if !std::path::Path::new(&keep).exists() {
                    atomic_write_0600(&keep, raw.as_bytes()).map_err(|e| format!("{keep} 写不了（{}）", os_error_text(&e)))?;
                }
                led.bought = from_v1(&d, now);
            }
            Some(2) => {
                for (tid, rows) in d.dict("bought").unwrap_or_default().items() {
                    let list: Option<Vec<Purchase>> =
                        rows.as_list().and_then(|l| l.items().iter().map(|r| r.as_dict().as_ref().and_then(purchase_of)).collect());
                    let list = list.filter(|_| hex32(&tid)).ok_or_else(|| bad(&format!("{tid} 买过的")))?;
                    led.bought.insert(tid.to_string(), list);
                }
            }
            _ => return Err(bad("不认得的版本")),
        }
        Ok(led)
    }

    pub fn save(&self, file: &str) -> io::Result<()> {
        let bought = Dict::new();
        for (tid, list) in &self.bought {
            let rows = list.iter().map(|p| {
                let row = crate::dict! {
                    "code" => p.code.as_str(), "plan" => p.plan.as_str(), "max_profiles" => p.quota.profiles,
                    "vault_versions" => p.quota.versions, "vault_max_bytes" => p.quota.vault_bytes, "at" => p.at, "secs" => p.secs,
                };
                if p.void {
                    row.set("void", true);
                }
                V::Dict(row)
            });
            bought.set(tid.as_str(), V::List(List::from_vec(rows.collect())));
        }
        let rosters = Dict::new();
        for (tid, r) in &self.rosters {
            let cooling = Dict::new();
            for (p, until) in &r.cooling {
                cooling.set(p.as_str(), *until);
            }
            let configs = r.configs.iter().map(|c| V::List(crate::list![c.pid.as_str(), c.cfg.as_str(), c.at]));
            let replaced = r.replaced.iter().map(|(rev, at)| V::List(crate::list![*rev, *at]));
            rosters.set(
                tid.as_str(),
                crate::dict! {
                    "rev" => r.rev, "pids" => str_list(&r.pids), "cooldown_until" => cooling,
                    "configs" => V::List(List::from_vec(configs.collect())),
                    "replaced" => V::List(List::from_vec(replaced.collect())),
                },
            );
        }
        let doc = crate::dict! { "v" => 2, "bought" => bought, "rosters" => rosters };
        atomic_write_0600(file, json::dumps(&V::Dict(doc), json::Fmt::new().utf8().indent(2)).as_bytes())
    }
}

fn purchase_of(d: &Dict) -> Option<Purchase> {
    let int = |k: &str| d.get(k).and_then(|x| x.as_int());
    Some(Purchase {
        code: d.str("code")?.to_string(),
        plan: d.str("plan").filter(|p| plan_ok(p))?.to_string(),
        quota: Quota { profiles: int("max_profiles")?, versions: int("vault_versions")?, vault_bytes: int("vault_max_bytes")? }
            .clamped(),
        at: int("at")?,
        secs: int("secs")?.max(0),
        void: d.truthy("void"),
    })
}

fn config_of(v: &V) -> Option<Config> {
    let row = v.as_list()?.items();
    let text = |i: usize| row.get(i).and_then(|x| x.as_str()).filter(|s| hex32(s)).map(String::from);
    Some(Config { pid: text(0)?, cfg: text(1)?, at: row.get(2)?.as_int()? })
}

fn replaced_of(v: &V) -> Option<(i64, i64)> {
    let row = v.as_list()?.items();
    Some((row.first()?.as_int()?, row.get(1)?.as_int()?))
}

fn rosters_of(d: &Dict) -> BTreeMap<String, Roster> {
    let mut out = BTreeMap::new();
    for (tid, row) in d.dict("rosters").unwrap_or_default().items() {
        let Some(r) = row.as_dict().filter(|_| hex32(&tid)) else { continue };
        let pids = r.list("pids").unwrap_or_default().items();
        let cooling = r.dict("cooldown_until").unwrap_or_default().items();
        out.insert(
            tid.to_string(),
            Roster {
                rev: r.get("rev").and_then(|x| x.as_int()).unwrap_or(1),
                pids: pids.iter().filter_map(|x| x.as_str().filter(|s| hex32(s)).map(String::from)).collect(),
                cooling: cooling.iter().filter(|(p, _)| hex32(p)).filter_map(|(p, t)| Some((p.to_string(), t.as_int()?))).collect(),
                configs: r.list("configs").unwrap_or_default().items().iter().filter_map(config_of).collect(),
                replaced: r.list("replaced").unwrap_or_default().items().iter().filter_map(replaced_of).collect(),
            },
        );
    }
    out
}

/// 以前的账本只记着每个 Team 现在这一档用到什么时候（`paid_teams`）、哪些码用在了哪个 Team（`redeemed_codes`）：剩下的天数当成现在买的一次。
/// 一个 Team 用过几个码时分不清是哪一个的，记在第一个名下，别的只记「用过」
fn from_v1(d: &Dict, now: i64) -> BTreeMap<String, Vec<Purchase>> {
    let mut codes: HashMap<String, Vec<String>> = HashMap::new();
    for (code, tid) in d.dict("redeemed_codes").unwrap_or_default().items() {
        if let Some(t) = tid.as_str().filter(|s| hex32(s)) {
            codes.entry(t.to_string()).or_default().push(code.to_string());
        }
    }
    let mut out = BTreeMap::new();
    for (tid, row) in d.dict("paid_teams").unwrap_or_default().items() {
        let Some(r) = row.as_dict().filter(|_| hex32(&tid)) else { continue };
        let Some(plan) = r.str("plan").filter(|p| plan_ok(p)) else { continue };
        let int = |k: &str, default: i64| r.get(k).and_then(|x| x.as_int()).unwrap_or(default);
        let quota = Quota {
            profiles: int("max_profiles", 50),
            versions: int("vault_versions", 5),
            vault_bytes: int("vault_max_bytes", DEFAULT_VAULT_MAX_BYTES),
        }
        .clamped();
        let exp = int("exp", 0);
        let mut used = codes.remove(&*tid).unwrap_or_default();
        used.sort_unstable();
        if used.is_empty() {
            used.push(String::new());
        }
        let list = used.into_iter().enumerate().map(|(i, code)| Purchase {
            code,
            plan: plan.to_string(),
            quota,
            at: now,
            secs: if i == 0 { exp.saturating_sub(now).max(0) } else { 0 },
            void: false,
        });
        out.insert(tid.to_string(), list.collect());
    }
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::cmd::team::plans::plan_of;

    const DAY: i64 = 86400;
    const YEAR: i64 = 365 * DAY;
    const A: &str = "45391bb0e9129a8a817e3e03219a08a8";
    const B: &str = "00000000000000000000000000000001";

    fn buy(code: &str, plan: &str, at: i64, secs: i64) -> Purchase {
        let quota = plan_of(plan).expect("表里有的档位").quota();
        Purchase { code: code.into(), plan: plan.into(), quota, at, secs, void: false }
    }

    /// （档位，还有几天），后面排着的（档位，几天）
    fn at(list: &[Purchase], now: i64) -> (String, i64, Vec<(String, i64)>) {
        let s = standing(list.iter(), now);
        let (plan, days) = s.held.map_or(("free".into(), 0), |h| (h.plan, (h.exp - now) / DAY));
        (plan, days, s.later.into_iter().map(|(p, n)| (p, n / DAY)).collect())
    }

    fn rows(l: &[(&str, i64)]) -> Vec<(String, i64)> {
        l.iter().map(|(p, n)| (p.to_string(), *n)).collect()
    }

    #[test]
    fn renewing_early_never_loses_days() {
        // 还剩 30 天时续一年：往后加；到期一刻还是刚好用完
        let l = [buy("a", "pro", 0, YEAR), buy("b", "pro", 335 * DAY, YEAR)];
        assert_eq!(at(&l, 335 * DAY), ("pro".into(), 395, vec![]));
        assert_eq!(at(&l, 2 * YEAR - DAY), ("pro".into(), 1, vec![]));
        assert_eq!(at(&l, 2 * YEAR), ("free".into(), 0, vec![]));
        // 断了一段再续：从续的那天起算
        let l = [buy("a", "pro", 0, YEAR), buy("b", "pro", 500 * DAY, YEAR)];
        assert_eq!(at(&l[..1], 400 * DAY), ("free".into(), 0, vec![]));
        assert_eq!(at(&l, 500 * DAY), ("pro".into(), 365, vec![]));
    }

    #[test]
    fn a_bigger_plan_starts_now_and_the_rest_waits() {
        let l = [buy("a", "pro", 0, YEAR), buy("b", "max", 100 * DAY, YEAR)];
        assert_eq!(at(&l, 100 * DAY), ("max".into(), 365, rows(&[("pro", 265)])));
        assert_eq!(at(&l, 300 * DAY), ("max".into(), 165, rows(&[("pro", 265)])), "大的在用，小的放着不动");
        assert_eq!(at(&l, 465 * DAY), ("pro".into(), 265, vec![]), "大的用完接着用小的");
        assert_eq!(at(&l, 730 * DAY), ("free".into(), 0, vec![]));
    }

    #[test]
    fn a_smaller_plan_waits_its_turn() {
        let l = [buy("a", "ultra", 0, YEAR), buy("b", "pro", 10 * DAY, YEAR), buy("c", "max", 20 * DAY, 30 * DAY)];
        assert_eq!(at(&l, 20 * DAY), ("ultra".into(), 345, rows(&[("max", 30), ("pro", 365)])));
        assert_eq!(at(&l, 370 * DAY), ("max".into(), 25, rows(&[("pro", 365)])));
    }

    #[test]
    fn the_total_is_what_was_paid_for() {
        // 随便怎么买：用掉的加上剩下的总等于买的（买到手以后没有断过的话）
        for seed in 0..200i64 {
            let plans = ["pro", "max", "ultra"];
            let mut rnd = seed * 7919 + 17;
            let mut next = |n: i64| {
                rnd = (rnd * 1_103_515_245 + 12_345) & 0x7fff_ffff;
                rnd % n
            };
            let mut l = vec![buy("0", plans[next(3) as usize], 0, 900 * DAY)];
            for i in 1..5 {
                l.push(buy(&i.to_string(), plans[next(3) as usize], next(800) * DAY, (next(300) + 1) * DAY));
            }
            let now = 850 * DAY;
            let s = standing(l.iter(), now);
            let left = s.held.as_ref().map_or(0, |h| h.exp - now) + s.later.iter().map(|(_, n)| n).sum::<i64>();
            assert_eq!(left, l.iter().map(|p| p.secs).sum::<i64>() - now, "第 {seed} 组");
            let best = s.held.expect("还没用完").quota;
            assert!(s.later.iter().all(|(p, _)| plan_of(p).expect("认得").quota() <= best), "用的是最大的那一档");
        }
    }

    #[test]
    fn a_code_works_once_for_one_team() {
        let none = |_: &str| false;
        let mut led = Ledger::default();
        assert_eq!(led.redeem(A, buy("c1", "pro", 0, YEAR), &none), Ok(Redeemed::New));
        assert_eq!(led.redeem(A, buy("c1", "pro", DAY, YEAR), &none), Ok(Redeemed::Again), "同一个码再输一次不加天数");
        assert_eq!(at(led.bought(A).unwrap(), DAY).1, 364);
        assert_eq!(led.redeem(B, buy("c1", "pro", DAY, YEAR), &none), Err(Refused::Taken));
        assert!(!led.knows(B), "没兑换成的不记");
        assert_eq!(led.redeem(A, buy("c2", "pro", DAY, YEAR), &none), Ok(Redeemed::More));
        assert_eq!(led.redeem(A, buy("c3", "max", DAY, YEAR), &none), Ok(Redeemed::Up));
        assert_eq!(led.redeem(A, buy("c4", "pro", DAY, YEAR), &none), Ok(Redeemed::Later));
        let end = 5 * YEAR;
        assert_eq!(led.redeem(A, buy("c1", "pro", end, YEAR), &none), Err(Refused::Spent));
    }

    #[test]
    fn a_refund_takes_the_plan_back() {
        let mut led = Ledger::default();
        let none = |_: &str| false;
        led.redeem(A, buy("c1", "pro", 0, YEAR), &none).unwrap();
        led.redeem(A, buy("c2", "max", 0, YEAR), &none).unwrap();
        let without = |code: &'static str| standing(led.bought(A).unwrap().iter().filter(move |p| p.code != code), 10 * DAY);
        assert_eq!(without("c2").held.map(|h| (h.plan, h.exp)), Some(("pro".into(), YEAR)), "只剩 Pro：从买的那天起算");
        assert_eq!(without("c1").later, vec![]);
    }

    /// 在线付的：没记过的记上，再听说一遍不多加；钱退回去了的作废，拒付打赢了的又算回来；早就退了的不用记
    #[test]
    fn money_comes_and_goes() {
        let none = |_: &str| false;
        let back = |p: Purchase| Purchase { void: true, ..p };
        let mut led = Ledger::default();
        assert!(!led.settle(A, back(buy("cs_0", "pro", 0, YEAR)), &none) && !led.knows(A));
        assert!(led.settle(A, buy("cs_1", "pro", 0, 30 * DAY), &none));
        assert!(!led.settle(A, buy("cs_1", "pro", DAY, 30 * DAY), &none), "没有变就不用存");
        assert_eq!(at(led.bought(A).unwrap(), DAY), ("pro".into(), 29, vec![]));
        assert!(led.settle(A, back(buy("cs_1", "pro", DAY, 30 * DAY)), &none));
        assert_eq!(at(led.bought(A).unwrap(), DAY).0, "free");
        assert!(led.settle(A, buy("cs_1", "pro", 2 * DAY, 30 * DAY), &none));
        assert_eq!(at(led.bought(A).unwrap(), 2 * DAY), ("pro".into(), 28, vec![]), "还是从付的那天算起");
    }

    /// 一笔是怎么算的，过后再问也一样
    #[test]
    fn how_it_counted_is_told_the_same_way_later() {
        let none = |_: &str| false;
        let mut led = Ledger::default();
        for (code, plan) in [("cs_1", "pro"), ("cs_2", "pro"), ("cs_3", "max"), ("cs_4", "pro")] {
            assert!(led.settle(A, buy(code, plan, DAY, 30 * DAY), &none));
        }
        let how = |tid: &str, code: &str| led.how(tid, code, &none).map(Redeemed::id);
        assert_eq!(["cs_1", "cs_2", "cs_3", "cs_4"].map(|c| how(A, c)), [Some("new"), Some("more"), Some("up"), Some("later")]);
        assert_eq!((how(A, "cs_9"), how(B, "cs_1")), (None, None));
    }

    #[test]
    fn signing_again_by_the_maintainer_never_shrinks() {
        let mut led = Ledger::default();
        let sign = |plan: &str, at: i64| Purchase { quota: plan_of(plan).unwrap().owner_quota(), ..buy("", plan, at, 10 * YEAR) };
        let old = Purchase { quota: Quota { profiles: 500, ..plan_of("pro").unwrap().quota() }, ..sign("pro", 0) };
        led.owner_sign(A, old);
        led.owner_sign(A, sign("pro", DAY));
        let held = |led: &Ledger, now: i64| standing(led.bought(A).unwrap().iter(), now).held.unwrap();
        assert_eq!(held(&led, DAY).quota.profiles, 500, "以前签的更大：照旧用它");
        led.owner_sign(A, sign("ultra", 2 * DAY));
        assert_eq!((held(&led, 2 * DAY).quota.profiles, led.bought(A).unwrap().len()), (2000, 1));
    }

    #[test]
    fn the_file_keeps_everything() {
        let tmp = crate::py::fs::TempDir::new().unwrap();
        let file = format!("{}/commercial-state.json", tmp.path);
        assert!(!Ledger::load(&file, 0).unwrap().knows(A), "没有文件是空的");
        let mut led = Ledger::default();
        led.redeem(A, buy("c1", "pro", 5, YEAR), &|_| false).unwrap();
        led.settle(A, buy("cs_1", "max", 6, YEAR), &|_| false);
        led.settle(A, Purchase { void: true, ..buy("cs_1", "max", 6, YEAR) }, &|_| false);
        let cfg = Config { pid: B.into(), cfg: A.into(), at: 7 };
        *led.roster_mut(A) = Roster {
            rev: 3,
            pids: vec![B.into()],
            cooling: BTreeMap::from([(A.to_string(), 99)]),
            configs: vec![cfg],
            replaced: vec![(1, 5), (2, 8)],
        };
        led.save(&file).unwrap();
        let back = Ledger::load(&file, 0).unwrap();
        assert_eq!((&back.bought, &back.rosters), (&led.bought, &led.rosters));
        // 读不懂的不当成空的：不然下次一存就把它盖掉了
        for bad in ["{", "[]", r#"{"v": 3}"#, r#"{"v": 2, "bought": {"x": [{}]}}"#] {
            std::fs::write(&file, bad).unwrap();
            assert!(Ledger::load(&file, 0).is_err(), "{bad}");
        }
    }

    /// 名单换过以后，手里还是旧的那一份的设备过几天才不认
    #[test]
    fn a_replaced_list_is_taken_for_a_while() {
        const WEEK: i64 = 7 * DAY;
        let mut r = Roster::default();
        r.replace(vec![A.into()], 0, WEEK);
        assert_eq!((r.rev, r.replaced.len()), (1, 0), "第一份：没有换下来的");
        r.replace(vec![A.into(), B.into()], DAY, WEEK);
        r.replace(vec![B.into()], 3 * DAY, WEEK);
        assert_eq!((r.rev, r.pids.clone(), r.replaced.clone()), (3, vec![B.to_string()], vec![(1, DAY), (2, 3 * DAY)]));
        let takes = |r: &Roster, now: i64| [1, 2, 3, 4].map(|rev| r.takes(rev, now, WEEK));
        // 从换下来的那时候算起，不管它签了多久；比账本新的（账本是从备份恢复的）照样认
        assert_eq!(takes(&r, 3 * DAY), [true; 4]);
        assert_eq!(takes(&r, 8 * DAY - 1), [true; 4]);
        assert_eq!(takes(&r, 8 * DAY), [false, true, true, true]);
        assert_eq!(takes(&r, 10 * DAY), [false, false, true, true]);
        assert_eq!(takes(&r, 400 * DAY), [false, false, true, true], "最新的一直认");
        assert_eq!([1, 2, 3].map(|rev| r.takes(rev, 3 * DAY, 0)), [false, false, true], "0 是换了就不认");
        // 记着的不会一直长：过了的、太多的去掉早的
        r.replace(vec![], 20 * DAY, WEEK);
        assert_eq!(r.replaced, [(3, 20 * DAY)]);
        for _ in 0..REPLACED_KEPT + 5 {
            r.replace(vec![], 20 * DAY, WEEK);
        }
        assert_eq!(r.replaced.len(), REPLACED_KEPT);
        assert!(!r.takes(3, 20 * DAY, WEEK) && r.takes(r.rev - 1, 20 * DAY, WEEK));
        // 以前的账本没记着什么时候换的：和以前一样，只认最新的
        let old = Roster { rev: 5, ..Roster::default() };
        assert_eq!([4, 5].map(|rev| old.takes(rev, DAY, WEEK)), [false, true]);
    }

    #[test]
    fn a_slot_gives_a_handful_of_configs() {
        let cfg = |i: usize| format!("{i:064x}").chars().rev().collect::<String>();
        let mut r = Roster { pids: vec![A.into()], ..Roster::default() };
        // 一个名额：30 天里 5 份新的；签过的随时再给
        for i in 0..CONFIGS_PER_SLOT {
            assert_eq!(r.take_config(A, &cfg(i), 1, DAY), Ok(true), "{i}");
        }
        assert_eq!(r.take_config(A, &cfg(99), 1, 2 * DAY), Err(Full::Team));
        assert_eq!(r.take_config(A, &cfg(0), 1, 2 * DAY), Ok(false));
        // 名额多了就又有了；可一个账号自己有个上限，用不光别的账号的
        for i in CONFIGS_PER_SLOT..CONFIGS_PER_ACCOUNT {
            assert_eq!(r.take_config(A, &cfg(i), 3, 2 * DAY), Ok(true), "{i}");
        }
        assert_eq!(r.take_config(A, &cfg(99), 3, 2 * DAY), Err(Full::Account));
        r.pids.push(B.into());
        assert_eq!(r.take_config(B, &cfg(0), 3, 2 * DAY), Ok(true), "同一份配置别的账号用是另一份");
        // 没存进账本的撤掉：下次再来还是新的
        r.untake_config();
        assert_eq!(r.take_config(B, &cfg(0), 3, 2 * DAY), Ok(true));
        // 过了 30 天又有；移出去的账号以前签的不再记着，还启用着的一直记着
        r.pids = vec![A.into()];
        assert_eq!(r.take_config(A, &cfg(99), 1, 33 * DAY), Ok(true));
        assert!(r.configs.iter().all(|c| c.pid == A), "{:?}", r.configs);
        assert_eq!(r.take_config(A, &cfg(0), 1, 400 * DAY), Ok(false));
    }

    /// 套餐到期以后名额照免费版的 3 个算：启用着的 40 个，每一个都拿得到自己的第一份
    #[test]
    fn every_enabled_account_gets_a_licence_after_the_plan_ends() {
        let pids: Vec<String> = (0..40).map(|i| format!("{i:032x}")).collect();
        let mut r = Roster { pids: pids.clone(), ..Roster::default() };
        for p in &pids {
            assert_eq!(r.take_config(p, &"c".repeat(64), 3, DAY), Ok(true), "{p}");
        }
    }

    #[test]
    fn the_old_file_is_read_and_kept() {
        let tmp = crate::py::fs::TempDir::new().unwrap();
        let file = format!("{}/commercial-state.json", tmp.path);
        let old = format!(
            r#"{{"v": 1, "owner_free_teams": {{"email:x": ["{B}"]}},
                "paid_teams": {{"{A}": {{"plan": "pro", "max_profiles": 500, "max_seats": 100, "vault_versions": 20, "vault_max_bytes": 20971520, "exp": 1000}}}},
                "redeemed_codes": {{"K2": "{A}", "K1": "{A}"}},
                "rosters": {{"{B}": {{"rev": 4, "pids": ["{A}"], "cooldown_until": {{}}}}}}}}"#
        );
        std::fs::write(&file, &old).unwrap();
        let led = Ledger::load(&file, 400).unwrap();
        assert_eq!(std::fs::read_to_string(format!("{file}.v1")).unwrap(), old, "原样留了一份");
        let s = standing(led.bought(A).unwrap().iter(), 400);
        assert_eq!(s.held.map(|h| (h.plan, h.quota.profiles, h.exp)), Some(("pro".into(), 500, 1000)), "到期的日子、名额不变");
        let codes: Vec<&str> = led.bought(A).unwrap().iter().map(|p| p.code.as_str()).collect();
        assert_eq!(codes, ["K1", "K2"], "用过的码还是用过的");
        assert_eq!(led.roster(B).map(|r| (r.rev, r.pids.len())), Some((4, 1)));
        // 早就到期了的：不算付费，码照样是用过的
        let led = Ledger::load(&file, 2000).unwrap();
        assert!(standing(led.bought(A).unwrap().iter(), 2000).held.is_none() && led.knows(A));
    }
}
