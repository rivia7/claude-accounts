//! 假的 Stripe，给授权网关的在线付款（tests/browser_pay.rs）。只认它用到的那几个接口，照 2026-12-19 读到的官方文档核对每个请求：
//!
//! - 密钥在 `Authorization: Bearer` 里；`Stripe-Version` 写明了；建付款页的带 `Idempotency-Key`（最长 255）
//! - 建付款页（`POST /v1/checkout/sessions`，表单编码）：只收文档里有的参数；`expires_at` 在 30 分钟到 24 小时之间；`client_reference_id` 最长
//!   200；金额是正整数、美元不少于 50 美分；`metadata` 的名字最长 40、值最长 500
//! - 看一笔（`GET /v1/checkout/sessions/编号`）、列出来（`status`、`created[gte]`、`limit` 1 到 100、`starting_after`）、争议（`GET /v1/disputes`）：
//!   `payment_intent`、`latest_charge` 平时只是编号，写了 `expand[]` 才展开
//!
//! 不对的算网关写错了，记进 [`FakeStripe::complaints`]（好好的一次运行，这里应该是空的）。付款的人做的事由用例来做：
//! [`FakeStripe::pay`]、[`FakeStripe::refund`]、[`FakeStripe::dispute`]……

use crate::httpd::{self, Request, Response};
use crate::json::{self, Style, Value};
use crate::tlsd::Acceptor;
use crate::{crypto, obj, pki};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// 测试用的密钥（真的样子，值是编的）
pub const KEY: &str = "rk_test_CcaFakeStripeKey0123456789";

/// 建付款页收的参数（`metadata[…]` 另算）
const CREATE: [&str; 13] = [
    "mode",
    "client_reference_id",
    "success_url",
    "cancel_url",
    "expires_at",
    "adaptive_pricing[enabled]",
    "line_items[0][quantity]",
    "line_items[0][price_data][currency]",
    "line_items[0][price_data][unit_amount]",
    "line_items[0][price_data][product_data][name]",
    "line_items[0][price_data][product_data][description]",
    "payment_method_options[wechat_pay][client]",
    "locale",
];

/// 网关给 cca 的编号（付款页的编号后面接 `_` 和 32 个 hex 的记号）里，Stripe 这头的那一段。本来就是这头的原样给
pub fn session(order: &str) -> &str {
    match order.rsplit_once('_') {
        Some((id, mark)) if id.starts_with("cs_") && mark.len() == 32 && mark.bytes().all(|b| b.is_ascii_hexdigit()) => id,
        _ => order,
    }
}

/// 一个付款页
#[derive(Clone, Debug)]
pub struct Page {
    pub id: String,
    pub form: BTreeMap<String, String>,
    pub created: i64,
    /// open、complete、expired
    pub status: &'static str,
    pub paid: bool,
    /// 退了多少（和金额一样是全退了）
    pub refunded: i64,
    /// 争议现在怎样（没有是 None）
    pub dispute: Option<&'static str>,
    /// 网关单独来看过几次
    pub looks: u32,
}

impl Page {
    pub fn amount(&self) -> i64 {
        self.form["line_items[0][price_data][unit_amount]"].parse().expect("金额")
    }

    fn doc(&self, expand: &[String], at: &str) -> Value {
        let has = |what: &str| expand.iter().any(|e| e == &format!("{at}{what}"));
        let n = self.id.trim_start_matches("cs_test_");
        let charge = obj! {
            "id" => format!("ch_{n}"), "object" => "charge", "amount" => self.amount(), "amount_refunded" => self.refunded,
            "refunded" => self.refunded > 0 && self.refunded == self.amount(), "disputed" => self.dispute.is_some(), "paid" => true,
        };
        let deep = has("payment_intent.latest_charge");
        let intent = match (self.status, deep || has("payment_intent")) {
            // 付款页开着时还没有这一笔付款
            ("open", _) | ("expired", _) => Value::Null,
            (_, false) => Value::from(format!("pi_{n}")),
            (_, true) => obj! {
                "id" => format!("pi_{n}"), "object" => "payment_intent", "status" => if self.paid { "succeeded" } else { "processing" },
                "latest_charge" => if deep { charge } else { Value::from(format!("ch_{n}")) },
            },
        };
        let meta = self.form.iter().filter_map(|(k, v)| Some((k.strip_prefix("metadata[")?.strip_suffix(']')?, v.as_str())));
        let mut metadata = obj! {};
        for (k, v) in meta {
            metadata.as_obj_mut().expect("metadata").insert(k, v);
        }
        obj! {
            "id" => self.id.as_str(), "object" => "checkout.session", "created" => self.created, "livemode" => false, "mode" => "payment",
            "status" => self.status, "payment_status" => if self.paid { "paid" } else { "unpaid" }, "payment_intent" => intent,
            "client_reference_id" => self.form.get("client_reference_id").map(String::as_str), "metadata" => metadata,
            "amount_total" => self.amount(), "currency" => self.form["line_items[0][price_data][currency]"].as_str(),
            "url" => if self.status == "open" { Value::from(format!("https://checkout.stripe.com/c/pay/{}", self.id)) } else { Value::Null },
        }
    }
}

#[derive(Default)]
pub struct State {
    pub pages: Vec<Page>,
    pub log: Vec<String>,
    pub complaints: Vec<String>,
    /// 同一个 Idempotency-Key 开过的
    once: BTreeMap<String, String>,
    /// 账号没开通微信支付：带着它的参数就不收
    pub no_wechat: bool,
    /// 接下来这么多个请求：事情做了，回答却断在半路
    pub cut: u32,
    /// 接下来这么多个请求回 503
    pub down: u32,
    /// 一页最多给几笔（网关要多少都只给这么多：看它翻不翻页）
    pub page_max: usize,
    /// 开着的付款页被看过这么多次以后自己付好（None：等用例来付）
    pub pay_after: Option<u32>,
    made: u64,
}

pub struct FakeStripe {
    state: Arc<Mutex<State>>,
    _srv: httpd::Server,
    /// `https://127.0.0.1:端口`
    pub url: String,
    /// 签它的证书的证书机构
    pub ca: PathBuf,
}

impl FakeStripe {
    /// 在 127.0.0.1 的空闲端口上起（HTTPS：dir 下现造测试的证书机构和证书）
    pub fn start(dir: &Path) -> FakeStripe {
        pki::make_ca_cert(dir);
        let acceptor = Acceptor::from_pem_files(&dir.join("cert.pem"), &dir.join("key.pem"))
            .unwrap_or_else(|e| panic!("假的 Stripe 的证书用不了：{e}"));
        let state = Arc::new(Mutex::new(State { page_max: 100, ..State::default() }));
        let shared = state.clone();
        let srv = httpd::Server::bind(("127.0.0.1", 0))
            .and_then(|s| s.tls(acceptor).start(move |req| handle(&shared, req)))
            .unwrap_or_else(|e| panic!("假的 Stripe 起不来：{e}"));
        let url = format!("https://127.0.0.1:{}", srv.port());
        FakeStripe { state, _srv: srv, url, ca: dir.join("ca.pem") }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn complaints(&self) -> Vec<String> {
        self.state().complaints.clone()
    }

    /// 做过的请求：`方法 路径`（不带查询参数）
    pub fn log(&self) -> Vec<String> {
        self.state().log.clone()
    }

    /// id：付款页的编号，网关给 cca 的那一种也行（下面的都一样）
    pub fn page(&self, id: &str) -> Page {
        self.state().pages.iter().find(|p| p.id == session(id)).cloned().unwrap_or_else(|| panic!("没有开过 {id}"))
    }

    pub fn change(&self, id: &str, f: impl FnOnce(&mut Page)) {
        f(self.state().pages.iter_mut().find(|p| p.id == session(id)).unwrap_or_else(|| panic!("没有开过 {id}")));
    }

    /// 付款的人在页上付好了
    pub fn pay(&self, id: &str) {
        self.change(id, |p| (p.status, p.paid) = ("complete", true));
    }

    /// 办完了，钱还要等（有的付款方式是这样）
    pub fn pay_later(&self, id: &str) {
        self.change(id, |p| p.status = "complete");
    }

    /// 页面过期了
    pub fn expire(&self, id: &str) {
        self.change(id, |p| p.status = "expired");
    }

    /// 退这么多（None 是全退）
    pub fn refund(&self, id: &str, cents: Option<i64>) {
        self.change(id, |p| p.refunded = cents.unwrap_or_else(|| p.amount()));
    }

    /// 付款的人向银行申诉了，现在到了哪一步（文档里 Dispute 的 `status`）
    pub fn dispute(&self, id: &str, status: &'static str) {
        self.change(id, |p| p.dispute = Some(status));
    }

    /// 当作是这么多秒以前开的
    pub fn age(&self, id: &str, secs: i64) {
        self.change(id, |p| p.created -= secs);
    }
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn reply(status: u16, v: &Value) -> Response {
    Response::new(status).header("Content-Type", "application/json").body(json::dumps(v, &Style::pretty()))
}

fn error(status: u16, kind: &str, message: &str) -> Response {
    reply(
        status,
        &obj! { "error" => obj! { "type" => kind, "message" => message, "request_log_url" => "https://dashboard.stripe.com/" } },
    )
}

/// 表单编码的一串（查询参数也是）：名字、值都解开，`+` 是空格
fn form(text: &str) -> Vec<(String, String)> {
    let open = |s: &str| String::from_utf8(httpd::percent_decode(s.replace('+', " ").as_bytes())).unwrap_or_default();
    text.split('&')
        .filter(|p| !p.is_empty())
        .map(|p| p.split_once('=').unwrap_or((p, "")))
        .map(|(k, v)| (open(k), open(v)))
        .collect()
}

fn handle(st: &Mutex<State>, req: &Request) -> Response {
    let mut s = st.lock().unwrap_or_else(PoisonError::into_inner);
    let (path, query) = req.path.split_once('?').unwrap_or((&req.path, ""));
    s.log.push(format!("{} {path}", req.method));
    if s.down > 0 {
        s.down -= 1;
        return error(503, "api_error", "try again later");
    }
    if req.header("Authorization") != Some(&format!("Bearer {KEY}")) {
        s.complaints.push(format!("{} {path}：密钥不对", req.method));
        return error(401, "invalid_request_error", "Invalid API Key provided");
    }
    let got = check(&mut s, req, path, &form(query)).unwrap_or_else(|why| {
        s.complaints.push(format!("{} {path}：{why}", req.method));
        error(400, "invalid_request_error", &why)
    });
    if s.cut > 0 {
        s.cut -= 1;
        // 说好的比给的长：对方读到一半就断了
        let n = got.body.len();
        return Response::new(got.status)
            .header("Content-Type", "application/json")
            .header("Content-Length", (n + 10).to_string())
            .body(got.body)
            .close();
    }
    got
}

fn check(s: &mut State, req: &Request, path: &str, query: &[(String, String)]) -> Result<Response, String> {
    let version = req.header("Stripe-Version").unwrap_or_default();
    let date = version.split('.').next().unwrap_or_default();
    if date.len() != 10 || !version.contains('.') {
        return Err(format!("没写明用哪一版接口：{version}"));
    }
    let one = |k: &str| query.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str());
    let allow = |names: &[&str]| match query.iter().find(|(k, _)| !names.contains(&k.as_str())) {
        Some((k, _)) => Err(format!("Received unknown parameter: {k}")),
        None => Ok(()),
    };
    let expand: Vec<String> = query.iter().filter(|(k, _)| k == "expand[]").map(|(_, v)| v.clone()).collect();
    match (req.method.as_str(), path) {
        ("POST", "/v1/checkout/sessions") => create(s, req),
        ("GET", "/v1/checkout/sessions") => {
            allow(&["status", "created[gte]", "limit", "starting_after", "expand[]"])?;
            let limit: usize = one("limit").unwrap_or("10").parse().map_err(|_| "limit 不是数")?;
            if !(1..=100).contains(&limit) {
                return Err("limit 要在 1 到 100 之间".into());
            }
            let since: i64 = one("created[gte]").unwrap_or("0").parse().map_err(|_| "created[gte] 不是数")?;
            let mut rows: Vec<&Page> =
                s.pages.iter().filter(|p| p.created >= since && one("status").is_none_or(|w| w == p.status)).collect();
            rows.sort_by_key(|p| std::cmp::Reverse((p.created, p.id.clone())));
            let from = match one("starting_after") {
                None => 0,
                Some(id) => 1 + rows.iter().position(|p| p.id == id).ok_or_else(|| format!("No such checkout.session: {id}"))?,
            };
            let size = limit.min(s.page_max);
            let data: Vec<Value> = rows.iter().skip(from).take(size).map(|p| p.doc(&expand, "data.")).collect();
            let more = rows.len() > from + size;
            Ok(reply(200, &obj! { "object" => "list", "url" => path, "has_more" => more, "data" => Value::List(data) }))
        }
        ("GET", "/v1/disputes") => {
            allow(&["payment_intent", "limit"])?;
            let pi = one("payment_intent").ok_or("没说是哪一笔的争议")?;
            let data =
                s.pages.iter().filter(|p| format!("pi_{}", p.id.trim_start_matches("cs_test_")) == pi).filter_map(|p| p.dispute);
            let data = data
                .map(|status| obj! { "id" => "dp_1", "object" => "dispute", "payment_intent" => pi, "status" => status })
                .collect();
            Ok(reply(200, &obj! { "object" => "list", "url" => path, "has_more" => false, "data" => Value::List(data) }))
        }
        ("GET", _) => {
            allow(&["expand[]"])?;
            let id = path.strip_prefix("/v1/checkout/sessions/").ok_or("没有这个接口")?;
            let pay_after = s.pay_after;
            match s.pages.iter_mut().find(|p| p.id == id) {
                Some(p) => {
                    if p.status == "open" && pay_after.is_some_and(|n| p.looks >= n) {
                        (p.status, p.paid) = ("complete", true);
                    }
                    p.looks += 1;
                    Ok(reply(200, &p.doc(&expand, "")))
                }
                None => Ok(error(404, "invalid_request_error", &format!("No such checkout.session: {id}"))),
            }
        }
        _ => Err("没有这个接口".into()),
    }
}

fn create(s: &mut State, req: &Request) -> Result<Response, String> {
    if req.header("Content-Type") != Some("application/x-www-form-urlencoded") {
        return Err("正文不是表单编码".into());
    }
    let once = req.header("Idempotency-Key").filter(|k| (16..=255).contains(&k.len())).ok_or("没带 Idempotency-Key")?.to_string();
    let rows = form(&String::from_utf8_lossy(&req.body));
    let f: BTreeMap<String, String> = rows.iter().cloned().collect();
    if f.len() != rows.len() {
        return Err("同一个参数写了两次".into());
    }
    if let Some(id) = s.once.get(&once) {
        let page = s.pages.iter().find(|p| &p.id == id).expect("开过的");
        if page.form != f {
            return Err("Keys for idempotent requests can only be used with the same parameters they were first used with.".into());
        }
        return Ok(reply(200, &page.doc(&[], "")));
    }
    for (k, v) in &f {
        match k.strip_prefix("metadata[").and_then(|k| k.strip_suffix(']')) {
            Some(name) if !name.is_empty() && name.len() <= 40 && v.len() <= 500 => {}
            Some(_) => return Err(format!("metadata 写得不对：{k}")),
            None if CREATE.contains(&k.as_str()) => {}
            None => return Err(format!("Received unknown parameter: {k}")),
        }
    }
    let get =
        |k: &str| f.get(k).map(String::as_str).filter(|v| !v.is_empty()).ok_or_else(|| format!("Missing required param: {k}"));
    let int = |k: &str| get(k)?.parse::<i64>().map_err(|_| format!("Invalid integer: {k}"));
    if get("mode")? != "payment" || get("client_reference_id")?.len() > 200 || int("line_items[0][quantity]")? != 1 {
        return Err("mode、client_reference_id、quantity 不对".into());
    }
    for k in ["success_url", "cancel_url"] {
        if !get(k)?.starts_with("https://") {
            return Err(format!("{k} 要是 https 的"));
        }
    }
    let left = int("expires_at")? - now();
    if !(30 * 60..=24 * 3600).contains(&left) {
        return Err(format!("expires_at 要在 30 分钟到 24 小时以后：{left} 秒"));
    }
    let (currency, amount) = (get("line_items[0][price_data][currency]")?, int("line_items[0][price_data][unit_amount]")?);
    if !["usd", "cny", "hkd"].contains(&currency) || amount < 50 {
        return Err(format!("{amount} {currency} 不行"));
    }
    get("line_items[0][price_data][product_data][name]")?;
    if let Some(client) = f.get("payment_method_options[wechat_pay][client]") {
        if s.no_wechat {
            return Ok(error(
                400,
                "invalid_request_error",
                "The payment method type wechat_pay is not activated for your account.",
            ));
        }
        if client != "web" || currency == "usd" {
            return Err(format!("wechat_pay：{client} {currency} 不行"));
        }
    }
    s.made += 1;
    let id = format!("cs_test_{:04}{}", s.made, crypto::token_hex(12));
    s.once.insert(once, id.clone());
    let page = Page { id, form: f, created: now(), status: "open", paid: false, refunded: 0, dispute: None, looks: 0 };
    let doc = page.doc(&[], "");
    s.pages.push(page);
    Ok(reply(200, &doc))
}
