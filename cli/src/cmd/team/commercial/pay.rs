//! 在线付款，cca 这一头（docs/dev/browser.md「在线付款」；网关那一头在 `server/commercial/pay.rs`）：问授权网关卖哪几种、开一个付款页、等它付好、
//! 换上新的套餐。付款页是 Stripe 的，在系统默认的浏览器里打开：卡号这些只填在那一页上，cca 和网关都看不到。
//!
//! 开过的付款页记在 Team 的目录里（`order.json`），付好了、过期了就去掉。没等到付好就关了终端、退出了 App 的，后台那一趟（`refresh_due`）
//! 接着问，付好了当场换上。只有网关说了「过期了」「退回去了」「没有这一笔」才算完，别的都当还没问到：说成没付，会有人再付一次。

use super::{
    admin, apply_activated_grant, commercial_curl, commercial_post, days, gateway_fault, is_admin, now, past_misdirected,
    plan_label, plan_ok, service_of, signer_key, strftime_local, take_plan, team_request, with_grant, Extra, PlanGrant,
    TeamBrowserView, MISDIRECTED_WAITS,
};
use crate::cmd::team::plans::{badge, money, Paint};
use crate::cmd::team::{fail, find_team, team_lock};
use crate::core::team::Team;
use crate::core::tool::tools;
use crate::py::fs::{load_quiet, save_json};
use crate::py::obj::{Dict, List, V};
use crate::py::time::{monotonic, sleep};
use crate::py::{signal, R};
use crate::{dict, out};

/// 没成的原因码和给人看的话
type Why = (&'static str, String);

/// 等着付的几笔，在 Team 的目录里
const ORDERS: &str = "order.json";
/// 最多记几笔：换着看价格开过几页的，付的可能是前面那一页
const KEEP: usize = 8;
/// 付款页过期以后还记多久：页上办完了、钱要过几天才到的付款方式，等它
const GRACE: i64 = 14 * 86400;
/// 等到付款页过期以后再多久，网关也该说得出结果了
const SETTLED: i64 = 120;

/// 等了 waited 秒，隔多久再问：刚开始勤一点，越等越慢。一个小时里一共不到两百次（网关限着：`server/commercial/pay.rs` 的 `LOOKS_BURST`）
fn pause(waited: f64) -> f64 {
    match waited {
        w if w < 120.0 => 3.0,
        w if w < 600.0 => 10.0,
        _ => 30.0,
    }
}

/// 卖的一种：哪一档、几个独立浏览器、几天、多少钱（最小的单位）
struct Offer {
    plan: String,
    profiles: i64,
    days: i64,
    price: i64,
}

impl Offer {
    /// 「Pro 30 天」
    fn name(&self) -> String {
        let term = if self.days == 365 { "一年".to_string() } else { format!("{} 天", self.days) };
        format!("{} {term}", plan_label(&self.plan))
    }
}

/// 一笔等着付的：付款页的编号、开到什么时候
#[derive(Clone)]
struct Order {
    id: String,
    until: i64,
}

/// 授权网关说的一笔现在怎样
enum Told {
    /// 付好了：和兑换激活码回的一样（凭证、名册、天数怎么算的）
    Paid(Dict),
    /// 付款页还开着，没付
    Open,
    /// 页上办完了，钱还没到
    Waiting,
    /// 不会再付好了：过期了、钱退回去了、没有这一笔
    Gone(Why),
}

/// `py team-pay`：在线付款
/// - `offers <Team> <usd|cny>`：能买哪几种。第一行是现在怎样（给人看的），后面一行一种 `档位:天数\t名字\t注记`，最后两行的值是另一种钱
///   （`usd|cny`）、`code`（有激活码）。网关没开通在线付款时一行都没有
/// - `start <Team> <档位:天数> <usd|cny>`：开一个付款页。编号、网址、「Pro 一年，$75」各一行
/// - `wait <Team> <编号> [--want 工具:邮箱] [--color]`：等到付好、换上；stdout 和 `team-activate` 的九行一样
pub fn cmd_team_pay(args: &[String]) -> R<()> {
    const USE: &str = "用法: cca team upgrade [Team] [--currency usd|cny] [--code]";
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let (Some(verb), Some(sel)) = (args.first(), args.get(1)) else { return fail("usage", USE) };
    let t = match find_team(Some(sel)) {
        Ok(t) => t,
        Err(why) => return fail("no_team", &why),
    };
    if !is_admin(&t) {
        return fail("not_admin", &format!("升级、续费要「{}」的管理员在管理员的电脑上做", t.name));
    }
    let Some(view) = super::load_team_browser_view(&t) else {
        return fail("no_team", &format!("「{}」的配置还没同步下来：先运行 cca team sync", t.name));
    };
    let (ep, pins) = match service_of(&view) {
        Ok(x) => x,
        Err((c, w)) => return fail(c, &w),
    };
    match (*verb, args.get(2..).unwrap_or_default()) {
        ("offers", [currency @ ("usd" | "cny")]) => {
            let have = view.grant.as_ref();
            match offers(&ep, &pins, currency)? {
                Err((c, w)) => fail(c, &w),
                Ok(sold) if sold.is_empty() => Ok(()),
                Ok(sold) => {
                    out!("{}", standing(&view, now()));
                    for (value, name, note) in rows(&sold, have, currency, now()) {
                        out!("{value}\t{name}\t{note}");
                    }
                    match *currency {
                        "usd" => out!("cny\t换成人民币付款\t能用微信支付"),
                        _ => out!("usd\t换成美元付款\t"),
                    }
                    out!("code\t我有激活码\t");
                    Ok(())
                }
            }
        }
        ("start", [what, currency @ ("usd" | "cny")]) => match start(&view, &ep, &pins, what, currency)? {
            Ok(lines) => {
                out!("{}", lines.join("\n"));
                Ok(())
            }
            Err((c, w)) => fail(c, &w),
        },
        ("wait", [id, more @ ..]) => {
            let mut want = Vec::new();
            let mut paint = Paint::Plain;
            let mut it = more.iter();
            while let Some(a) = it.next() {
                match *a {
                    "--color" => paint = Paint::of(true),
                    "--want" => {
                        let who = it.next().and_then(|s| s.split_once(':'));
                        let Some((x, e)) = who else { return fail("usage", USE) };
                        want.extend(tools().iter().find(|t| t.name == x).map(|x| (x.name, e.trim().to_lowercase())));
                    }
                    _ => return fail("usage", USE),
                }
            }
            let reply = match wait(&t, &ep, &pins, id)? {
                Ok(j) => j,
                Err((c, w)) => return fail(c, &w),
            };
            {
                let (t, a, _lk) = admin::open_admin_for_team(&t.id)?;
                let accounts = a.dict("config").and_then(|c| c.dict("accounts")).unwrap_or_default();
                want.retain(|(x, e)| accounts.dict(x).is_some_and(|m| m.has(e)));
                apply_activated_grant(&t, &a, &ep, &pins, &reply, false, &Extra { want: &want, paint })?;
            }
            drop_orders(&t, &[id.to_string()])
        }
        _ => fail("usage", USE),
    }
}

/// 网关卖哪几种，照这种钱标价。没开通在线付款的、还没更新的网关是空的
fn offers(ep: &str, pins: &[String], currency: &str) -> R<Result<Vec<Offer>, Why>> {
    let (code, j) = past_misdirected(&MISDIRECTED_WAITS, || commercial_curl(ep, pins, "v1/billing/offers", &[], None, 15))?;
    if code == 404 {
        return Ok(Ok(Vec::new()));
    }
    if code != 200 {
        return Ok(Err(gateway_fault(code, &j)));
    }
    let one = |v: V| {
        let d = v.as_dict()?;
        let n = |k: &str| d.get(k).and_then(|x| x.as_int()).filter(|n| *n > 0);
        let plan = d.str("plan").filter(|p| plan_ok(p))?.to_string();
        Some(Offer { plan, profiles: n("profiles")?, days: n("days")?, price: n(currency)? })
    };
    Ok(Ok(j.list("offers").map(|l| l.items()).unwrap_or_default().into_iter().filter_map(one).collect()))
}

/// 现在怎样、买了以后天数怎么算、怎么收钱：给人看的一段
fn standing(v: &TeamBrowserView, now: i64) -> String {
    let (mut what, mut keep) = ("还没有激活浏览器服务".to_string(), String::new());
    if let Some(g) = v.grant.as_ref() {
        let late = if g.is_expired_at(now) { "（到期了）" } else { "" };
        let (used, max) = (v.enabled_profiles().len(), g.effective_max_profiles());
        what = format!("现在是 {}{late}，独立浏览器 {used}/{max}", badge(&g.plan, Paint::Plain));
        if g.is_paid() && late.is_empty() {
            keep = format!("换成更大的马上生效，{} 剩的 {} 天留着，用完接着用。", plan_label(&g.plan), days(g.exp - now));
        }
    }
    format!("「{}」{what}。{keep}一次付清，到期不会自动扣款。", v.team.name)
}

/// 给人选的几行（值、名字、注记）。正在用付费的：先是续现在这一档的，再是更大的；更小的不列（现在的用完以前用不上）。别的从小到大都列
fn rows(sold: &[Offer], have: Option<&PlanGrant>, currency: &str, now: i64) -> Vec<(String, String, String)> {
    let cur = have.filter(|g| g.is_paid() && !g.is_expired_at(now));
    let renew = sold.iter().filter(|o| cur.is_some_and(|g| o.plan == g.plan));
    let other = sold.iter().filter(|o| cur.is_none_or(|g| o.plan != g.plan && o.profiles > g.max_profiles));
    let one = |o: &Offer| {
        let what = format!("{}  {}", o.name(), money(currency, o.price));
        let gives = format!("{} 个独立浏览器", o.profiles);
        let (name, note) = match cur {
            None if o.days == 365 => (what, format!("{gives}，合每月 {}", money(currency, o.price / 12))),
            None => (what, gives),
            Some(g) if o.plan == g.plan && o.profiles == g.max_profiles => {
                let until = strftime_local("%Y-%m-%d", (g.exp.saturating_add(o.days.saturating_mul(86400))) as f64);
                (format!("续 {what}"), format!("接着往后加，用到 {until}"))
            }
            Some(g) if o.plan == g.plan => (format!("续 {what}"), format!("{gives}，排在现在的后面")),
            Some(_) => (format!("换成 {what}"), gives),
        };
        (format!("{}:{}", o.plan, o.days), name, note)
    };
    renew.chain(other).map(one).collect()
}

/// 开一个付款页、记下来。给编号、网址、买的是什么
fn start(v: &TeamBrowserView, ep: &str, pins: &[String], what: &str, currency: &str) -> R<Result<[String; 3], Why>> {
    let t = &v.team;
    let pick = what.split_once(':').and_then(|(p, d)| Some((p, d.parse::<i64>().ok()?)));
    let sold = match offers(ep, pins, currency)? {
        Ok(x) => x,
        Err(e) => return Ok(Err(e)),
    };
    let Some(offer) = pick.and_then(|(plan, n)| sold.iter().find(|o| o.plan == plan && o.days == n)) else {
        return Ok(Err(("bad_offer", "授权网关现在不卖这一种：再选一次".into())));
    };
    let req = with_grant(team_request(t), v.doc.dict("browser_service").as_ref());
    req.set("plan", offer.plan.as_str());
    req.set("days", offer.days);
    req.set("currency", currency);
    let (code, j) = commercial_post(ep, pins, "v1/billing/checkout", Some(&signer_key(t)), &req, 45)?;
    if code != 200 {
        return Ok(Err(gateway_fault(code, &j)));
    }
    let id =
        j.str("order").filter(|s| !s.is_empty() && s.len() <= 200 && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_'));
    let url = j.str("url").filter(|u| u.starts_with("https://") && !u.contains(|c: char| c.is_control() || c.is_whitespace()));
    let (Some(id), Some(url)) = (id, url) else {
        return Ok(Err(("server", "授权网关的回答不完整：过会儿再试".into())));
    };
    // 付款页上的价钱照网关刚说的：和选的时候看到的是同一次问到的
    let until = j.get("until").and_then(|x| x.as_int()).unwrap_or(0).clamp(now(), now() + 86400);
    let _lk = team_lock(&t.id)?;
    let mut all = orders(t);
    all.push(Order { id: id.to_string(), until });
    save_orders(t, &all)?;
    Ok(Ok([id.to_string(), url.to_string(), format!("{}，{}", offer.name(), money(currency, offer.price))]))
}

/// 问授权网关一笔现在怎样
fn ask(t: &Team, ep: &str, pins: &[String], id: &str) -> R<Result<Told, Why>> {
    let req = team_request(t);
    req.set("order", id);
    let (code, j) = commercial_post(ep, pins, "v1/billing/order", Some(&signer_key(t)), &req, 45)?;
    let state = j.str("state").map(|s| s.to_string()).unwrap_or_default();
    Ok(match (code, state.as_str()) {
        (200, "paid") => Ok(Told::Paid(j)),
        (200, "closed") => Ok(Told::Gone(("pay_closed", "付款页过期了，没有付款，也没有扣钱：想买的话再来一次".into()))),
        (200, "refunded") => Ok(Told::Gone(("pay_refunded", "这一笔的钱已经退回去了".into()))),
        (200, "waiting") => Ok(Told::Waiting),
        (200, _) => Ok(Told::Open),
        // 别的 404 是网关前面的代理、正在换的网关回的：不能当成没有这一笔
        (404, _) if j.str("error").as_deref() == Some("no_order") => Ok(Told::Gone(gateway_fault(code, &j))),
        _ => Err(gateway_fault(code, &j)),
    })
}

/// 等这一笔付好。问不到（断网、网关忙）的接着等；付款页早就过期了、还没有结果的不等了：这一笔还记着，以后在后台接着问
fn wait(t: &Team, ep: &str, pins: &[String], id: &str) -> R<Result<Dict, Why>> {
    let until = orders(t).iter().find(|o| o.id == id).map_or(now() + 3600, |o| o.until);
    let from = monotonic();
    loop {
        let late = match ask(t, ep, pins, id)? {
            Ok(Told::Paid(j)) => return Ok(Ok(j)),
            Ok(Told::Gone(why)) => {
                drop_orders(t, &[id.to_string()])?;
                return Ok(Err(why));
            }
            Ok(Told::Open) => "没等到付款的结果".to_string(),
            Ok(Told::Waiting) => "付款办好了，钱还没到账".to_string(),
            Err(("unreachable" | "busy" | "server" | "not_found", why)) => format!("没等到付款的结果（{why}）"),
            Err(why) => return Ok(Err(why)),
        };
        if now() > until + SETTLED {
            return Ok(Err(("pay_pending", format!("{late}。付过了的话别再付一次：到账以后，运行 cca 时会自动换上"))));
        }
        sleep(pause(monotonic() - from));
        signal::check()?;
    }
}

/// 后台那一趟、`team-activate refresh Team`：记着的几笔都问一遍，付好了的换上（换了是 true），不会再付好的忘掉
pub(super) fn settle(v: &TeamBrowserView) -> R<bool> {
    let t = &v.team;
    let all = orders(t);
    if all.is_empty() || !is_admin(t) {
        return Ok(false);
    }
    let Ok((ep, pins)) = service_of(v) else { return Ok(false) };
    let (mut paid, mut gone) = (Vec::new(), Vec::new());
    let mut last = None;
    for o in all {
        match ask(t, &ep, &pins, &o.id)? {
            // 每一笔回的都是全算进去以后的样子：照最后问的那一笔换就行
            Ok(Told::Paid(j)) => {
                paid.push(o.id);
                last = Some(j);
            }
            Ok(Told::Gone(_)) => gone.push(o.id),
            _ if now() > o.until + GRACE => gone.push(o.id),
            _ => {}
        }
        signal::check()?;
    }
    let mut changed = false;
    if let Some(j) = last {
        if let Ok(x) = take_plan(v, &ep, &pins, &j)? {
            changed = x;
            gone.append(&mut paid);
        }
    }
    drop_orders(t, &gone)?;
    Ok(changed)
}

fn orders(t: &Team) -> Vec<Order> {
    let doc = load_quiet(&t.path(ORDERS)).and_then(|v| v.as_dict());
    let rows = doc.and_then(|d| d.list("orders")).map(|l| l.items()).unwrap_or_default();
    let one = |v: V| {
        let d = v.as_dict()?;
        Some(Order { id: d.str("id").filter(|s| !s.is_empty())?.to_string(), until: d.get("until")?.as_int()? })
    };
    rows.into_iter().filter_map(one).collect()
}

/// 存下来（拿着 Team 的锁时调）：只留最近的几笔，一笔都没有就不留这个文件
fn save_orders(t: &Team, all: &[Order]) -> R<()> {
    let file = t.path(ORDERS);
    if all.is_empty() {
        return match std::fs::remove_file(&file) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e.into()),
            _ => Ok(()),
        };
    }
    let row = |o: &Order| V::Dict(dict! { "id" => o.id.as_str(), "until" => o.until });
    let rows: Vec<V> = all.iter().skip(all.len().saturating_sub(KEEP)).map(row).collect();
    save_json(&file, &V::Dict(dict! { "v" => 1, "orders" => V::List(List::from_vec(rows)) }), Some(0o600), true)
}

/// 这几笔不用再问了
fn drop_orders(t: &Team, ids: &[String]) -> R<()> {
    if ids.is_empty() {
        return Ok(());
    }
    let _lk = team_lock(&t.id)?;
    let left: Vec<Order> = orders(t).into_iter().filter(|o| !ids.contains(&o.id)).collect();
    save_orders(t, &left)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DAY: i64 = 86400;
    const NOW: i64 = 1_800_000_000;

    fn sold() -> Vec<Offer> {
        let one = |plan: &str, profiles, days, price| Offer { plan: plan.into(), profiles, days, price };
        vec![one("pro", 20, 30, 900), one("pro", 20, 365, 7500), one("max", 60, 30, 1900), one("ultra", 200, 365, 40900)]
    }

    fn grant(plan: &str, profiles: i64, left: i64) -> PlanGrant {
        PlanGrant {
            v: 1,
            tid: String::new(),
            root: String::new(),
            plan: plan.into(),
            max_profiles: profiles,
            max_seats: 1,
            vault_versions: 1,
            vault_max_bytes: 1,
            iat: 0,
            exp: NOW + left,
            sig: String::new(),
        }
    }

    fn names(have: Option<&PlanGrant>) -> Vec<(String, String)> {
        rows(&sold(), have, "usd", NOW).into_iter().map(|(v, n, _)| (v, n)).collect()
    }

    /// 免费的、到期了的从小到大都列；正在用付费的先续、再往大的换，更小的不列
    #[test]
    fn what_is_listed_follows_the_plan_in_use() {
        let all = names(None);
        assert_eq!(all[0], ("pro:30".into(), "Pro 30 天  $9".into()));
        assert_eq!(all.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["pro:30", "pro:365", "max:30", "ultra:365"]);
        assert_eq!(names(Some(&grant("free", 3, 999 * DAY))), all);
        assert_eq!(names(Some(&grant("max", 60, -1))), all, "到期了的从今天起算");
        let max = rows(&sold(), Some(&grant("max", 60, 12 * DAY)), "usd", NOW);
        assert_eq!(max.iter().map(|x| x.0.as_str()).collect::<Vec<_>>(), ["max:30", "ultra:365"]);
        assert!(
            max[0].1.starts_with("续 Max 30 天") && max[0].2.contains(&strftime_local("%Y-%m-%d", (NOW + 42 * DAY) as f64)),
            "{max:?}"
        );
        assert_eq!((max[1].1.as_str(), max[1].2.as_str()), ("换成 Ultra 一年  $409", "200 个独立浏览器"));
        // 直接签的 Ultra 比表里的多：买的那一份排在后面，不说成接着往后加
        let own = rows(&sold(), Some(&grant("ultra", 2000, 999 * DAY)), "usd", NOW);
        assert_eq!(own.len(), 1);
        assert!(own[0].2.contains("排在现在的后面"), "{own:?}");
    }

    #[test]
    fn a_year_also_says_what_a_month_costs() {
        let year = &rows(&sold(), None, "usd", NOW)[1];
        assert_eq!((year.1.as_str(), year.2.as_str()), ("Pro 一年  $75", "20 个独立浏览器，合每月 $6.25"));
    }
}
