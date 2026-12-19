//! 在线付款：Stripe 的付款页（docs/dev/browser.md「在线付款」）。
//!
//! 一笔付没付、钱退没退，只有一个办法知道：拿付款页的编号（`cs_…`）去问 Stripe。cca 等着付款时它问一次网关、网关就去问一次
//! （[`Server::handle_order`]）；没人等着的由后台那一趟补上（[`Server::pay_rounds`]）：列出最近付过的，账本里没有的记上，退了的作废。
//! 不用 Stripe 的回调：少一个谁都能发的接口、少保管一把密钥、少一样要在它的网页上配的；网关停过、账本从备份恢复过，后台那一趟一样补得回来。
//!
//! Stripe 限着读的次数，Team 的密钥又是谁都能现造的：只替这里开过的付款页去问（编号后面有一截记号，[`Server::order_of`]），账本里已经记着的不问，
//! 单独去问的一共有个数（[`Reads`]）。问不动了也不耽误付了钱的，后台那一趟最多晚十分钟记上。
//!
//! 付款的人是谁、用的什么卡只在 Stripe 那头。交给它的只有 Team 的编号（根公钥的摘要）、买的哪一档、几天：账本全丢了，照它们也重建得出来。

use super::ledger::Purchase;
use super::{net_of, Codes, CommercialState, Server};
use crate::cmd::hub::hex32;
use crate::cmd::team::plans::{paid_plan, plan_of, Plan};
use crate::py::hash::{compare_digest, sha256_hex};
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::rand::token_hex;
use crate::py::time::{self, monotonic};
use crate::py::url::quote;
use crate::server::acme::{fetch, roots};
use crate::server::http::{self, Request};
use crate::server::push::take;
use rustls::ClientConfig;
use std::sync::{Arc, PoisonError};
use std::thread;
use std::time::Duration;

pub const STRIPE: &str = "https://api.stripe.com";
/// 写明用哪一版接口：回答的样子照这一版，账号里的默认版本以后变了也不受影响
const API_VERSION: &str = "2026-12-16.endive";
/// 连接、每一次读写最多等多久：要在给 cca 的那个连接断开以前（`CONN_DEADLINE`）问得完三遍
const TIMEOUT: Duration = Duration::from_secs(12);
/// 一个回答最多多少字节：一页一百笔，每一笔连着付款、扣款两层
const BODY_MAX: usize = 8 << 20;
/// 付款页开多久（Stripe 收 30 分钟到 24 小时）
pub const PAGE_TTL: i64 = 3600;
/// 记在每一笔上的记号：同一个 Stripe 账号也可以卖别的，没有它的不是这里开的
const MARK: (&str, &str) = ("cca", "browser");
/// 后台那一趟：有人开了付款页以后的 BUSY 秒里，隔 EVERY 秒看一遍最近 RECENT 秒开的；别的时候一天一次，从头看（WATCH：比卖得最长的一年多一点）
pub const EVERY: u64 = 600;
const BUSY: i64 = 2 * 3600;
const RECENT: i64 = 2 * 86400;
const WATCH: i64 = 400 * 86400;
/// 一个 Team、一个网络一下子最多开几个付款页，过多少秒又能多开一个
const PAGES_BURST: f64 = 10.0;
const PAGES_GAP: f64 = 120.0;
const NET_PAGES_BURST: f64 = 20.0;
const NET_PAGES_GAP: f64 = 60.0;
/// 一个网络一下子最多问几次付好了没有，过多少秒又能多问一次。一个人从开页等到过期，cca 一共问不到两百次（cmd/team/commercial/pay.rs 的 `pause`）
const LOOKS_BURST: f64 = 200.0;
const LOOKS_GAP: f64 = 60.0;

/// 还能单独去问 Stripe 几次。它限着读的次数：每月一万次起，卖得多了照每笔五百次算。不管多少人在等、有没有人捣乱，单独问的不多过这里的数：攒得下
/// [`Reads::MOST`] 次，十分钟回一次，卖出一笔多给两百次。加上后台那一趟，一个月里也过不了一万
pub struct Reads {
    left: f64,
    at: f64,
}

impl Default for Reads {
    fn default() -> Self {
        Reads { left: Reads::MOST, at: monotonic() }
    }
}

impl Reads {
    const MOST: f64 = 1000.0;
    const GAP: f64 = 600.0;
    const SOLD: f64 = 200.0;

    fn take(&mut self, now: f64) -> bool {
        self.left = (self.left + (now - self.at).max(0.0) / Reads::GAP).min(Reads::MOST);
        self.at = now;
        let ok = self.left >= 1.0;
        if ok {
            self.left -= 1.0;
        }
        ok
    }

    fn sold(&mut self) {
        self.left = (self.left + Reads::SOLD).min(Reads::MOST);
    }
}

/// 卖的一种：哪一档、几天、多少钱（最小的单位：美分、分）。价格只写在这里，cca 和网页上看到的都是网关给的
pub struct Offer {
    pub plan: &'static str,
    pub days: i64,
    usd: i64,
    cny: i64,
}

pub const OFFERS: [Offer; 6] = [
    Offer { plan: "pro", days: 30, usd: 900, cny: 6500 },
    Offer { plan: "pro", days: 365, usd: 7500, cny: 53900 },
    Offer { plan: "max", days: 30, usd: 1900, cny: 13900 },
    Offer { plan: "max", days: 365, usd: 15900, cny: 114_900 },
    Offer { plan: "ultra", days: 30, usd: 4900, cny: 34900 },
    Offer { plan: "ultra", days: 365, usd: 40900, cny: 294_900 },
];

impl Offer {
    /// 两种钱都收：香港的 Stripe 账号收美元时能用银行卡、支付宝，微信支付只收人民币、港币
    pub fn amount(&self, currency: &str) -> Option<i64> {
        match currency {
            "usd" => Some(self.usd),
            "cny" => Some(self.cny),
            _ => None,
        }
    }
}

/// 没问成
#[derive(Debug)]
enum Trouble {
    /// 没有这一笔
    Missing,
    /// 连不上
    Down(String),
    /// 它不答应，或者回答看不懂
    Said(String),
}

impl Trouble {
    fn text(&self) -> &str {
        match self {
            Trouble::Missing => "没有这一笔",
            Trouble::Down(why) | Trouble::Said(why) => why,
        }
    }
}

/// 一笔现在怎样
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    /// 付款页开着，还没付
    Open,
    /// 付款页上办完了，钱还没到（有的付款方式要等）
    Waiting,
    Paid,
    /// 付过，钱又退回去了
    Back,
    /// 付款页过期了，没有付
    Closed,
}

/// Stripe 那头的一笔
#[derive(Debug)]
struct Seen {
    id: String,
    team: String,
    plan: &'static Plan,
    days: i64,
    at: i64,
    state: State,
}

/// 后台这一趟要看多久以前开的：一天一次从头看，刚有人开过付款页就看最近的；不用看是 None。whole、last_page：上一次从头看、有人开付款页是什么时候
fn look_back(whole: i64, last_page: i64, now_s: i64) -> Option<i64> {
    if now_s.saturating_sub(whole) >= 86400 {
        return Some(WATCH);
    }
    (now_s.saturating_sub(last_page) <= BUSY).then_some(RECENT)
}

/// 连 Stripe 用的
pub struct Stripe {
    base: String,
    key: String,
    tls: Arc<ClientConfig>,
}

impl Stripe {
    /// key：密钥文件里的那一行。test：只收测试用的密钥（测试卡谁都能用，不能拿来卖）；不写时只收正式的
    pub fn open(base: &str, key: &str, ca: Option<&str>, test: bool) -> Result<Stripe, String> {
        let key = key.trim();
        let kinds = if test { ["rk_test_", "sk_test_"] } else { ["rk_live_", "sk_live_"] };
        let rest = kinds.iter().find_map(|k| key.strip_prefix(k)).unwrap_or("");
        if rest.is_empty() || key.len() > 255 || !rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
            return Err(if test {
                "写了 --stripe-test，密钥要是测试用的（rk_test_ 或 sk_test_ 开头）".into()
            } else {
                "密钥要是正式的（rk_live_ 或 sk_live_ 开头）；测试用的要写 --stripe-test".into()
            });
        }
        if !base.starts_with("https://") {
            return Err(format!("地址要是 https:// 开头的：{base}"));
        }
        let trusted = roots::trust(ca).map_err(|why| format!("根证书用不了（{why:?}）"))?;
        let tls = crate::py::tls::client_config(trusted).map_err(|why| format!("TLS 用不了（{why:?}）"))?;
        Ok(Stripe { base: base.trim_end_matches('/').to_string(), key: key.to_string(), tls })
    }

    /// 发一个请求。once：这一次自己的随机数，同一个再送一遍不会做两次
    fn ask(&self, method: &str, path: &str, params: &[(&str, String)], once: Option<&str>) -> Result<Dict, Trouble> {
        let pairs: Vec<String> = params.iter().map(|(k, v)| format!("{}={}", quote(k, ""), quote(v, ""))).collect();
        let text = pairs.join("&");
        let auth = format!("Bearer {}", self.key);
        let mut headers = vec![("Authorization", auth.as_str()), ("Stripe-Version", API_VERSION)];
        let (url, body) = if method == "GET" {
            (format!("{}{path}{}{text}", self.base, if text.is_empty() { "" } else { "?" }), None)
        } else {
            headers.push(("Content-Type", "application/x-www-form-urlencoded"));
            (format!("{}{path}", self.base), Some(text.as_bytes()))
        };
        if let Some(key) = once {
            headers.push(("Idempotency-Key", key));
        }
        let got = fetch::send(method, &url, &headers, body, &self.tls, TIMEOUT, BODY_MAX).map_err(Trouble::Down)?;
        let doc = std::str::from_utf8(&got.body).ok().and_then(|s| json::loads(s).ok()).and_then(|v| v.as_dict());
        match (got.status, doc) {
            (200, Some(d)) => Ok(d),
            (200, None) => Err(Trouble::Said("回答看不懂".into())),
            (404, _) => Err(Trouble::Missing),
            (n, d) => {
                let why = d.and_then(|d| d.dict("error")).and_then(|e| e.str("message")).unwrap_or_default();
                Err(Trouble::Said(format!("HTTP {n}：{why}")))
            }
        }
    }

    /// 开一个付款页，给（编号，网址）。付完、不付了回到 site 的两个页面
    fn create(&self, team: &str, offer: &Offer, currency: &str, site: &str, now_s: i64) -> Result<(String, String), Trouble> {
        let (Some(plan), Some(amount)) = (plan_of(offer.plan), offer.amount(currency)) else {
            return Err(Trouble::Said(format!("没有这一种：{} {}", offer.plan, currency)));
        };
        let term = if offer.days == 365 { "一年".to_string() } else { format!("{} 天", offer.days) };
        let form = vec![
            ("mode", "payment".to_string()),
            ("client_reference_id", team.to_string()),
            ("success_url", format!("{site}/paid")),
            ("cancel_url", format!("{site}/unpaid")),
            ("expires_at", now_s.saturating_add(PAGE_TTL).to_string()),
            // 页上只用 cca 里说好的那种钱，不照付款的人在哪再换算
            ("adaptive_pricing[enabled]", "false".to_string()),
            ("line_items[0][quantity]", "1".to_string()),
            ("line_items[0][price_data][currency]", currency.to_string()),
            ("line_items[0][price_data][unit_amount]", amount.to_string()),
            ("line_items[0][price_data][product_data][name]", format!("cca {}（{term}）", plan.label)),
            (
                "line_items[0][price_data][product_data][description]",
                format!("{} 个独立浏览器，设备不限。一次付清，到期不会自动扣款", plan.profiles),
            ),
            ("metadata[cca]", MARK.1.to_string()),
            ("metadata[team]", team.to_string()),
            ("metadata[plan]", plan.id.to_string()),
            ("metadata[days]", offer.days.to_string()),
        ];
        let post = |form: &[(&str, String)]| {
            // 网络抖了再送一遍：随机数一样，只开得了一个
            let once = token_hex(16);
            match self.ask("POST", "/v1/checkout/sessions", form, Some(&once)) {
                Err(Trouble::Down(_)) => self.ask("POST", "/v1/checkout/sessions", form, Some(&once)),
                other => other,
            }
        };
        // 微信支付要说清楚是在网页上付。账号没开通微信时带着它可能不收：去掉再来一次
        let wechat = ("payment_method_options[wechat_pay][client]", "web".to_string());
        let got = match currency {
            "cny" => match post(&[form.as_slice(), &[wechat]].concat()) {
                Err(Trouble::Said(_)) => post(&form),
                other => other,
            },
            _ => post(&form),
        }?;
        match (got.str("id").filter(|s| order_ok(s)), got.str("url").filter(|u| u.starts_with("https://"))) {
            (Some(id), Some(url)) => Ok((id.to_string(), url.to_string())),
            _ => Err(Trouble::Said("开了付款页，回答里没有编号或者网址".into())),
        }
    }

    /// 问一笔现在怎样；不是这里开的是 None
    fn look(&self, id: &str) -> Result<Option<Seen>, Trouble> {
        let expand = [("expand[]", "payment_intent.latest_charge".to_string())];
        let got = self.ask("GET", &format!("/v1/checkout/sessions/{}", quote(id, "")), &expand, None)?;
        self.read(&got)
    }

    /// since 以后办完的，一页一页列完，先开的在前。列到一半没问成的：已经看到的照给，后面带上为什么
    fn since(&self, since: i64) -> (Vec<Seen>, Option<Trouble>) {
        let mut out = Vec::new();
        let mut after = String::new();
        let mut why = None;
        loop {
            let mut params = vec![
                ("status", "complete".to_string()),
                ("created[gte]", since.to_string()),
                ("limit", "100".to_string()),
                ("expand[]", "data.payment_intent.latest_charge".to_string()),
            ];
            if !after.is_empty() {
                params.push(("starting_after", after.clone()));
            }
            let got = match self.ask("GET", "/v1/checkout/sessions", &params, None) {
                Ok(d) => d,
                Err(e) => {
                    why = Some(e);
                    break;
                }
            };
            let rows: Vec<Dict> = got.list("data").unwrap_or_default().items().iter().filter_map(V::as_dict).collect();
            for row in &rows {
                match self.read(row) {
                    Ok(seen) => out.extend(seen),
                    Err(e) => why = Some(e),
                }
            }
            let last = rows.last().and_then(|r| r.str("id")).map(|s| s.to_string()).unwrap_or_default();
            if !got.truthy("has_more") || last.is_empty() || last == after {
                break;
            }
            after = last;
        }
        out.sort_by_key(|s| s.at);
        (out, why)
    }

    fn read(&self, s: &Dict) -> Result<Option<Seen>, Trouble> {
        let Some(meta) = s.dict("metadata").filter(|m| m.str(MARK.0).as_deref() == Some(MARK.1)) else { return Ok(None) };
        let id = s.str("id").filter(|s| order_ok(s));
        let team = meta.str("team").filter(|t| hex32(t));
        let plan = meta.str("plan").and_then(|p| paid_plan(&p));
        let days = meta.str("days").and_then(|d| d.parse::<i64>().ok()).filter(|d| (1..=3660).contains(d));
        let (Some(id), Some(team), Some(plan), Some(days)) = (id, team, plan, days) else { return Ok(None) };
        let state = match s.str("status").as_deref() {
            Some("open") => State::Open,
            Some("expired") => State::Closed,
            Some("complete") if s.str("payment_status").as_deref() != Some("paid") => State::Waiting,
            Some("complete") if self.went_back(s)? => State::Back,
            Some("complete") => State::Paid,
            _ => return Err(Trouble::Said("回答里没有这一笔现在怎样".into())),
        };
        let at = s.get("created").and_then(|x| x.as_int()).unwrap_or(0);
        Ok(Some(Seen { id: id.to_string(), team: team.to_string(), plan, days, at, state }))
    }

    /// 付过的钱是不是又退回去了：全退了，或者付款的人向银行申诉、钱被拿回去了（打赢了的、只是来问一声的不算）。只退一部分的不算
    fn went_back(&self, s: &Dict) -> Result<bool, Trouble> {
        let Some(pi) = s.dict("payment_intent") else { return Ok(false) };
        let Some(charge) = pi.dict("latest_charge") else { return Ok(false) };
        if charge.truthy("refunded") {
            return Ok(true);
        }
        let Some(id) = pi.str("id").filter(|_| charge.truthy("disputed")) else { return Ok(false) };
        let got = self.ask("GET", "/v1/disputes", &[("payment_intent", id.to_string()), ("limit", "1".to_string())], None)?;
        let first = got.list("data").and_then(|l| l.get(0)).and_then(|d| d.as_dict());
        let status = first.and_then(|d| d.str("status")).unwrap_or_default();
        Ok(!(matches!(&*status, "" | "won" | "prevented") || status.starts_with("warning_")))
    }
}

/// 付款页的编号的样子（直接拼进网址）。给 cca 的后面还要接一截记号，一共不过 200 个字
fn order_ok(id: &str) -> bool {
    id.starts_with("cs_") && id.len() <= 160 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

impl Server {
    /// 给 cca 的编号：付款页的编号后面接一截只有这里算得出来的记号，拿来问的时候先核对。没有它的话，拿乱编的编号来问就能把能问 Stripe 的次数用光
    fn order_of(&self, tid: &str, id: &str) -> String {
        let mark = sha256_hex(self.signing_kp.sign(format!("cca-order-v1\0{tid}\0{id}").as_bytes()).as_ref());
        format!("{id}_{}", mark.get(..32).unwrap_or_default())
    }

    /// 这个 Team 在这里开过的付款页，它在 Stripe 那头的编号。记号对不上的是 None
    fn opened_here(&self, tid: &str, order: &str) -> Option<String> {
        let (id, _) = order.rsplit_once('_').filter(|(id, _)| order_ok(id))?;
        compare_digest(order.as_bytes(), self.order_of(tid, id).as_bytes()).then(|| id.to_string())
    }

    /// 照 Stripe 说的记进账本，变了是 true。刚付的从现在算起；后来才补上的（网关停过、账本从备份恢复的）从付的那一天算起
    fn note(&self, st: &mut CommercialState, codes: &Codes, seen: &Seen, now_s: i64) -> bool {
        if !matches!(seen.state, State::Paid | State::Back) {
            return false;
        }
        let new = Purchase {
            code: seen.id.clone(),
            plan: seen.plan.id.to_string(),
            quota: seen.plan.quota(),
            at: if now_s.saturating_sub(seen.at) > RECENT { seen.at } else { now_s },
            secs: seen.days.saturating_mul(86400),
            void: seen.state == State::Back,
        };
        let changed = st.ledger.settle(&seen.team, new, &|c| codes.revoked(c));
        if changed && seen.state == State::Paid {
            st.reads.sold();
        }
        changed
    }

    /// 后台一直转的：有人开过付款页以后的两个小时里，隔 every 秒对一遍最近付的；每天一次、刚起来时，从头对一遍（退款、拒付多半是过些天的事）
    pub fn pay_rounds(&self, pay: &Stripe, every: u64) {
        let state = || self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let mut whole = i64::MIN;
        // 这一次起来以前开的页，可能这会儿才付
        let started = time::time().trunc() as i64;
        loop {
            let now_s = time::time().trunc() as i64;
            let last_page = state().last_page.max(started);
            if let Some(back) = look_back(whole, last_page, now_s) {
                match self.pay_round(pay, now_s.saturating_sub(back), now_s) {
                    Ok(()) if back == WATCH => whole = now_s,
                    Ok(()) => {}
                    Err(why) => crate::err!("cca-commercial: 和 Stripe 没对成（{why}），过会儿再对"),
                }
            }
            thread::sleep(Duration::from_secs(every));
        }
    }

    fn pay_round(&self, pay: &Stripe, since: i64, now_s: i64) -> Result<(), String> {
        let (rows, why) = pay.since(since);
        let codes = self.codes();
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        let mut changed = false;
        for seen in &rows {
            changed |= self.note(&mut st, &codes, seen, now_s);
        }
        if changed && st.ledger.save(&self.state_file).is_err() {
            return Err("账本没存上".into());
        }
        why.map_or(Ok(()), |e| Err(e.text().to_string()))
    }

    /// `GET /v1/billing/offers`：在线付款卖哪几种、多少钱。没有开通的是空的
    pub fn handle_offers(&self, v09: bool, now_f: f64) -> Vec<u8> {
        let rows = OFFERS.iter().filter(|_| self.stripe.is_some()).filter_map(|o| {
            let plan = plan_of(o.plan)?;
            Some(V::Dict(crate::dict! {
                "plan" => plan.id, "label" => plan.label, "profiles" => plan.profiles, "days" => o.days, "usd" => o.usd, "cny" => o.cny,
            }))
        });
        http::json_reply(200, &V::Dict(crate::dict! { "v" => 1, "offers" => V::List(List::from_vec(rows.collect())) }), v09, now_f)
    }

    /// `POST /v1/billing/checkout`：给这个 Team 开一个付款页（`plan`、`days`、`currency`），一个小时里有效
    pub fn handle_checkout(
        &self,
        req: &Request,
        body_bytes: &[u8],
        body: &Dict,
        ip: &str,
        v09: bool,
        now_f: f64,
        now_s: i64,
    ) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let Some(pay) = &self.stripe else {
            return err_out(403, "pay_off", "这个授权网关没有开通在线付款");
        };
        let (tid, _) = match self.signed_team(req, "/v1/billing/checkout", body_bytes, body, now_s) {
            Ok(x) => x,
            Err((c, e, m)) => return err_out(c, e, m),
        };
        let (plan, days) = (body.str("plan").unwrap_or_default(), body.get("days").and_then(|x| x.as_int()));
        let currency = body.str("currency").unwrap_or_default();
        let offer = OFFERS.iter().find(|o| o.plan == &*plan && Some(o.days) == days);
        let Some((offer, amount)) = offer.and_then(|o| Some((o, o.amount(&currency)?))) else {
            return err_out(400, "bad_offer", "没有这一种套餐：先更新 cca，再来一次");
        };
        {
            let (codes, net, mono) = (self.codes(), net_of(ip), monotonic());
            let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            if !take(&mut st.pages, &tid, mono, PAGES_BURST, PAGES_GAP)
                || !take(&mut st.net_pages, &net, mono, NET_PAGES_BURST, NET_PAGES_GAP)
            {
                return err_out(429, "busy", "开的付款页太多了：过几分钟再来");
            }
            // 没登记过的 Team 先登记，和开免费版算在一起：密钥谁都能现造，一个网络一天只认这么几个新的
            let fresh = !st.ledger.knows(&tid) && self.grant_in(body, &tid).is_none();
            if fresh {
                if !st.take_free(net, self.free_per_ip, now_s) {
                    return err_out(429, "free_limit", "这个网络今天新来的 Team 太多了：明天再来，或者换一个网络");
                }
                st.ledger.roster_mut(&tid).rev = 1;
            }
            // 手里还有没用完的付费凭证、账本却没有记着的：先补记，这一笔接着往后算
            let held = self.remember_held(&mut st, &codes, body, &tid, now_s);
            if (fresh || held) && st.ledger.save(&self.state_file).is_err() {
                return err_out(500, "disk", "账本没存上");
            }
            st.last_page = now_s;
        }
        match pay.create(&tid, offer, &currency, &self.public_url, now_s) {
            Ok((id, url)) => json_out(
                200,
                crate::dict! {
                    "v" => 1, "order" => self.order_of(&tid, &id), "url" => url, "amount" => amount, "currency" => &*currency,
                    "until" => now_s.saturating_add(PAGE_TTL),
                },
            ),
            Err(why) => {
                crate::err!("cca-commercial: Stripe 的付款页没开成（{}）", why.text());
                err_out(502, "pay_down", "付款页没开成：过会儿再试")
            }
        }
    }

    /// `POST /v1/billing/order`：这个 Team 的一笔（`order`）付了没有。`state` 是 open、waiting、closed、refunded，或者 paid——这时带着新的凭证、名册和
    /// 天数是怎么算的（和兑换激活码回的一样）
    pub fn handle_order(
        &self,
        req: &Request,
        body_bytes: &[u8],
        body: &Dict,
        ip: &str,
        v09: bool,
        now_f: f64,
        now_s: i64,
    ) -> Vec<u8> {
        let json_out = |code: u16, d: Dict| http::json_reply(code, &V::Dict(d), v09, now_f);
        let err_out = |code: u16, err: &str, msg: &str| json_out(code, crate::dict! { "v" => 1, "error" => err, "message" => msg });
        let Some(pay) = &self.stripe else {
            return err_out(403, "pay_off", "这个授权网关没有开通在线付款");
        };
        let (tid, root) = match self.signed_team(req, "/v1/billing/order", body_bytes, body, now_s) {
            Ok(x) => x,
            Err((c, e, m)) => return err_out(c, e, m),
        };
        let missing = || err_out(404, "no_order", "没有这一笔付款");
        let Some(id) = body.str("order").and_then(|o| self.opened_here(&tid, &o)) else { return missing() };
        // 账本里记着的（后台那一趟先看到的、付好了又来问的）：照它答，不用去问
        let known = {
            let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            let (known, mono) = (st.ledger.settled(&tid, &id), monotonic());
            if known.is_none() && !(take(&mut st.looks, &net_of(ip), mono, LOOKS_BURST, LOOKS_GAP) && st.reads.take(mono)) {
                return err_out(429, "busy", "现在问的人太多了：过会儿再问。付好了的话，最多十分钟就记上了");
            }
            known
        };
        let seen = match known.map_or_else(|| pay.look(&id), |_| Ok(None)) {
            Ok(Some(seen)) if seen.team == tid => Some(seen),
            Ok(None) if known.is_some() => None,
            Ok(_) | Err(Trouble::Missing) => return missing(),
            Err(why) => {
                crate::err!("cca-commercial: 问 Stripe 没问成（{}）", why.text());
                return err_out(502, "pay_down", "现在问不到付款的结果：过会儿再试");
            }
        };
        let now_is = match (&seen, known) {
            (Some(seen), _) => seen.state,
            (None, Some(false)) => State::Back,
            (None, _) => State::Paid,
        };
        let state = match now_is {
            State::Open => "open",
            State::Waiting => "waiting",
            State::Closed => "closed",
            State::Back => "refunded",
            State::Paid => "paid",
        };
        let codes = self.codes();
        let mut st = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if seen.is_some_and(|s| self.note(&mut st, &codes, &s, now_s)) && st.ledger.save(&self.state_file).is_err() {
            return err_out(500, "disk", "账本没存上");
        }
        if now_is != State::Paid {
            return json_out(200, crate::dict! { "v" => 1, "state" => state });
        }
        let at = self.standing_of(&st, &codes, &tid, None, now_s);
        let how = st.ledger.how(&tid, &id, &|c| codes.revoked(c)).map_or("", |k| k.id());
        let Some(reply) = self.issue(&mut st, &tid, &root, &at, now_s) else {
            return err_out(500, "sign", "签发凭证失败");
        };
        reply.set("state", state);
        reply.set("kind", how);
        json_out(200, reply)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use super::*;

    const TEAM: &str = "45391bb0e9129a8a817e3e03219a08a8";

    fn stripe() -> Stripe {
        let tls = crate::py::tls::client_config(rustls::RootCertStore::empty()).unwrap();
        Stripe { base: "https://127.0.0.1:1".into(), key: "rk_test_1".into(), tls }
    }

    /// 一笔的回答：status、payment_status，和 metadata、扣款里要换掉的
    fn page(status: &str, paid: &str, meta: &str, charge: &str) -> Dict {
        let raw = format!(
            r#"{{"id": "cs_test_a1", "created": 7, "status": "{status}", "payment_status": "{paid}", "metadata": {meta},
                "payment_intent": {{"id": "pi_1", "latest_charge": {charge}}}}}"#
        );
        json::loads(&raw).unwrap().as_dict().unwrap()
    }

    /// 收错了种类的密钥：正式的网关拿着测试用的密钥，谁都能用测试卡「付款」
    #[test]
    fn test_keys_are_for_testing_only() {
        let open = |key: &str, test: bool| Stripe::open("https://api.example.com", key, None, test).map(|s| s.key);
        for (key, test) in [("rk_test_a1", false), ("sk_test_a1", false), ("rk_live_a1", true), ("sk_live_a1", true)] {
            assert!(open(key, test).is_err(), "{key}");
        }
        for bad in ["", "rk_live_", "rk_live_a b", "rk_live_a\nb", "pk_live_a1", "whsec_a1"] {
            assert!(open(bad, false).is_err(), "{bad:?}");
        }
        assert!(Stripe::open("http://api.example.com", "rk_live_a1", None, false).is_err());
        assert_eq!(open("  rk_live_a1\n", false).unwrap(), "rk_live_a1");
    }

    /// 单独去问 Stripe 的一共有个数：用光了要等，卖出一笔多给一些
    #[test]
    fn asking_stripe_has_a_budget() {
        let mut r = Reads { left: 2.0, at: 100.0 };
        assert_eq!([r.take(100.0), r.take(100.0), r.take(100.0)], [true, true, false]);
        assert!(!r.take(100.0 + Reads::GAP / 2.0) && r.take(100.0 + Reads::GAP * 1.1));
        r.sold();
        assert!(r.left > Reads::SOLD - 1.0 && r.left <= Reads::SOLD + 1.0);
        for _ in 0..20 {
            r.sold();
        }
        assert_eq!(r.left, Reads::MOST, "攒不过这个数");
        // 最坏的一个月（一直有人开付款页，单独问的也用光了）也不到一万次：后台那一趟、每天从头对的都在里面
        let month = 30.0 * 86400.0;
        assert!(Reads::MOST + month / Reads::GAP + month / EVERY as f64 + 30.0 * 10.0 < 10_000.0);
    }

    #[test]
    fn the_background_looks_often_only_after_a_page_was_opened() {
        let now = 1_800_000_000;
        assert_eq!(look_back(i64::MIN, 0, now), Some(WATCH), "刚起来");
        assert_eq!(look_back(now - 60, now - PAGE_TTL - 60, now), Some(RECENT), "那一页最后一刻付的也看得到");
        assert_eq!(look_back(now - 60, now - BUSY - 1, now), None);
        assert_eq!(look_back(now - 86400, now - 60, now), Some(WATCH));
    }

    /// 每一种回答当成什么。看不懂的是没问成，不猜：猜成没付会白付钱，猜成付了会白给
    #[test]
    fn what_a_page_says() {
        let pay = stripe();
        let mine = format!(r#"{{"cca": "browser", "team": "{TEAM}", "plan": "max", "days": "30"}}"#);
        let state = |status: &str, paid: &str, charge: &str| pay.read(&page(status, paid, &mine, charge)).map(|s| s.unwrap().state);
        let fine = r#"{"refunded": false, "amount_refunded": 100, "disputed": false}"#;
        for (status, paid, charge, want) in [
            ("open", "unpaid", "null", State::Open),
            ("expired", "unpaid", "null", State::Closed),
            ("complete", "unpaid", "null", State::Waiting),
            ("complete", "paid", fine, State::Paid),
            ("complete", "paid", r#"{"refunded": true, "disputed": false}"#, State::Back),
        ] {
            assert_eq!(state(status, paid, charge).unwrap(), want, "{status} {paid} {charge}");
        }
        assert!(matches!(state("later", "paid", fine), Err(Trouble::Said(_))));
        let seen = pay.read(&page("complete", "paid", &mine, fine)).unwrap().unwrap();
        assert_eq!((seen.id.as_str(), seen.team.as_str(), seen.plan.id, seen.days, seen.at), ("cs_test_a1", TEAM, "max", 30, 7));
    }

    /// 同一个 Stripe 账号卖的别的东西、记号写坏了的：都不是这里的，不记进账本
    #[test]
    fn what_was_not_sold_here_is_left_alone() {
        let ours = |cca: &str, team: &str, plan: &str, days: &str| {
            format!(r#"{{"cca": "{cca}", "team": "{team}", "plan": "{plan}", "days": "{days}"}}"#)
        };
        for meta in [
            "{}".to_string(),
            ours("shop", TEAM, "pro", "30"),
            ours("browser", "x", "pro", "30"),
            ours("browser", TEAM, "free", "30"),
            ours("browser", TEAM, "gold", "30"),
            ours("browser", TEAM, "pro", "0"),
            ours("browser", TEAM, "pro", "999999"),
        ] {
            assert!(stripe().read(&page("complete", "paid", &meta, "null")).unwrap().is_none(), "{meta}");
        }
    }

    /// 价钱少写、多写一位：一年的比买十二次便宜，也不会便宜到一半以下；大的一档比小的贵
    #[test]
    fn the_prices_make_sense() {
        for currency in ["usd", "cny"] {
            let of =
                |plan: &str, days: i64| OFFERS.iter().find(|o| o.plan == plan && o.days == days).unwrap().amount(currency).unwrap();
            let mut below = 0;
            for plan in crate::cmd::team::plans::PLANS.iter().filter(|p| p.listed && p.paid()) {
                let (month, year) = (of(plan.id, 30), of(plan.id, 365));
                assert!(year < month * 12 && year > month * 6, "{} {currency}", plan.id);
                assert!(month > below, "{} {currency}", plan.id);
                below = month;
            }
        }
        assert!(OFFERS.iter().all(|o| paid_plan(o.plan).is_some() && o.amount("eur").is_none()));
    }
}
