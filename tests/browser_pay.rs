//! 在线付款（docs/dev/browser.md「在线付款」）和授权网关自己的网页（「网页」）：真的授权网关（`cca-core commercial-server`）、假的 Stripe
//! （`kit::stripefake`，照官方文档核对网关的每个请求），辅助程序当黑盒跑。终端和 App 里怎么问、怎么等在回归的 10h。绝不连真的 Stripe。

use crate::browser_data::{lines, raw_commercial_post, refused, Mac, ALICE, BOB};
use crate::browser_plans::{brief, days, helper, join, left, new_team, refresh, serve, sync, Gateway, DAY};
use kit::fleet::now;
use kit::harness::{Ctx, Module};
use kit::json::Value;
use kit::sandbox::{ran, Ran, Sandbox};
use kit::stripefake::{self, FakeStripe};
use kit::{case, fsx, obj};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

pub const MODULE: Module = Module {
    name: "browser_pay",
    src: include_str!("browser_pay.rs"),
    default: true,
    tests: &[
        case!(paying_in_the_browser_adds_the_days),
        case!(nobody_waiting_still_gets_it),
        case!(money_that_goes_back_takes_the_days_back),
        case!(a_lost_ledger_is_rebuilt_from_stripe),
        case!(only_the_team_that_paid_can_claim_it),
        case!(strangers_cannot_open_pages_without_end),
        case!(a_shaky_network_opens_one_page),
        case!(no_answer_is_never_called_unpaid),
        case!(nothing_is_sold_until_it_is_set_up),
        case!(the_gateways_own_pages),
    ],
};

/// 后台那一趟不来掺和
const NEVER: &str = "86400";

/// 一台开通了在线付款的授权网关，和它去问的假 Stripe
struct Shop {
    gw: Gateway,
    stripe: FakeStripe,
}

impl Shop {
    /// every：后台隔几秒和 Stripe 对一遍
    fn open(t: &mut Ctx, every: &str) -> Shop {
        Shop::open_with(t, every, &[])
    }

    fn open_with(t: &mut Ctx, every: &str, more: &[&str]) -> Shop {
        let d = t.tmp("cca-pay-stripe-");
        let stripe = FakeStripe::start(&d);
        let (key, ca) = (key_file(&d, stripefake::KEY), text(&stripe.ca));
        let args = ["--stripe-key-file", &key, "--stripe-test", "--stripe-endpoint", &stripe.url, "--stripe-ca-cert", &ca];
        let args = [&args[..], &["--pay-every", every], more].concat();
        let gw = Gateway::start(t, &obj! { "MAX-10" => days("max", 10) }, &args);
        Shop { gw, stripe }
    }

    /// 一台 Mac 和它上面的一个免费 Team
    fn team(&self, t: &mut Ctx, name: &str) -> (Mac, String) {
        let m = self.gw.mac(t, name);
        let (tid, _) = new_team(&m, "示例组", &[ALICE, BOB]);
        self.gw.free(&m, &tid, None);
        (m, tid)
    }

    /// 开一个付款页，给出编号（网关给 cca 的那一种：后面带着记号）
    fn page(&self, m: &Mac, tid: &str, what: &str, currency: &str) -> String {
        let got = lines(&start(m, tid, what, currency));
        assert_eq!(got.len(), 3, "{got:?}");
        assert_eq!(got[1], format!("https://checkout.stripe.com/c/pay/{}", stripefake::session(&got[0])), "{got:?}");
        got[0].clone()
    }

    /// 开一页、付好、等到换上
    fn buy(&self, m: &Mac, tid: &str, what: &str, currency: &str) -> (String, Vec<String>) {
        let id = self.page(m, tid, what, currency);
        self.stripe.pay(&id);
        let got = lines(&wait(m, tid, &id));
        assert_eq!(got.len(), 9, "{got:?}");
        (id, got)
    }

    /// 等后台那一趟把现在的样子对过、记好：再看见它列两次（列第二次的时候，前一次的已经记好了）
    fn rounds(&self) {
        let lists = || self.stripe.log().iter().filter(|l| *l == "GET /v1/checkout/sessions").count();
        let (from, end) = (lists(), Instant::now() + Duration::from_secs(30));
        while lists() < from + 2 {
            assert!(Instant::now() < end, "后台没有和 Stripe 对账");
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// 网关发给 Stripe 的请求都照文档写的
    #[track_caller]
    fn all_by_the_book(&self) {
        assert_eq!(self.stripe.complaints(), Vec::<String>::new());
    }
}

fn text(p: &Path) -> String {
    p.to_string_lossy().into_owned()
}

fn key_file(d: &Path, key: &str) -> String {
    let file = d.join("stripe.key");
    fsx::write_mode(&file, format!("{key}\n"), 0o600);
    text(&file)
}

fn start(m: &Mac, tid: &str, what: &str, currency: &str) -> Ran {
    helper(m, &["team-pay", "start", tid, what, currency], "")
}

fn wait(m: &Mac, tid: &str, id: &str) -> Ran {
    helper(m, &["team-pay", "wait", tid, id], "")
}

/// 在等结果的付款页记在哪
fn orders(m: &Mac, tid: &str) -> PathBuf {
    m.sb.cca.join("teams").join(tid).join("order.json")
}

/// `GET 路径`：状态码、头（名字都小写）、正文
fn get(gw: &Gateway, path: &str) -> (u16, BTreeMap<String, String>, String) {
    let client = kit::tls::Client::insecure().pin(&[&gw.pin]).expect("证书的指纹");
    let mut s = client.connect("127.0.0.1", gw.port, Duration::from_secs(10)).expect("连授权网关");
    let req = format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:{}\r\nConnection: close\r\n\r\n", gw.port);
    s.write_all(req.as_bytes()).expect("写请求");
    let mut raw = Vec::new();
    s.read_to_end(&mut raw).expect("读回答");
    let raw = String::from_utf8(raw).expect("UTF-8");
    let (head, body) = raw.split_once("\r\n\r\n").expect("HTTP 头");
    let code = head.split_whitespace().nth(1).and_then(|n| n.parse().ok()).expect("状态码");
    let heads = head.lines().skip(1).filter_map(|l| l.split_once(": ")).map(|(k, v)| (k.to_lowercase(), v.to_string()));
    (code, heads.collect(), body.to_string())
}

fn paying_in_the_browser_adds_the_days(t: &mut Ctx) {
    let shop = Shop::open(t, NEVER);
    let (m, tid) = shop.team(t, "pay");
    // 能买的：免费的从小到大都列；最后两行是换一种钱、输激活码
    let values = |l: &[String]| l[1..].iter().map(|x| x.split('\t').next().unwrap_or("").to_string()).collect::<Vec<_>>();
    let list = lines(&helper(&m, &["team-pay", "offers", &tid, "usd"], ""));
    assert_eq!(list[0], "「示例组」现在是 ○ Free，独立浏览器 2/3。一次付清，到期不会自动扣款。");
    assert_eq!(values(&list), ["pro:30", "pro:365", "max:30", "max:365", "ultra:30", "ultra:365", "cny", "code"]);
    assert!(list[1..].iter().all(|l| l.split('\t').count() == 3), "一行三栏：{list:?}");

    // 等着的时候付好：换上，说的和激活码一样是九行；天数和给的名额照买的
    let id = shop.page(&m, &tid, "pro:30", "usd");
    let got = std::thread::scope(|s| {
        let waiting = s.spawn(|| wait(&m, &tid, &id));
        let end = Instant::now() + Duration::from_secs(30);
        while shop.stripe.page(&id).looks == 0 {
            assert!(Instant::now() < end, "没有人来问这一笔");
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(brief(&m, &tid)["plan"].str(), "free", "还没付：什么都没变");
        shop.stripe.pay(&id);
        waiting.join().expect("等着的那一个")
    });
    let got = lines(&got);
    assert_eq!((got[0].as_str(), got[2].as_str(), got[3].as_str(), got[4].as_str()), (tid.as_str(), "pro", "2", "20"), "{got:?}");
    assert!(got[6] == "● Pro" && got[8].starts_with("用到 20"), "{got:?}");
    assert_eq!(left(&m, &tid), ("pro".to_string(), 30, Vec::new()));
    assert!(!orders(&m, &tid).exists(), "换上了就不用再问");
    // 再问一次还是它：天数不会多出来。记在账上的不用再去问 Stripe
    let looks = shop.stripe.page(&id).looks;
    assert_eq!(lines(&wait(&m, &tid, &id))[8], got[8]);
    assert_eq!((left(&m, &tid), shop.stripe.page(&id).looks), (("pro".to_string(), 30, Vec::new()), looks));

    // 交给 Stripe 的：标价和选的时候一样，不带邮箱、Team 的名字
    let page = shop.stripe.page(&id);
    assert_eq!((page.amount(), page.form["line_items[0][price_data][currency]"].as_str()), (900, "usd"));
    assert!(
        list[1].contains("$9") && page.form["line_items[0][price_data][product_data][name]"].contains("Pro"),
        "{list:?} {page:?}"
    );
    let sent = page.form.values().cloned().collect::<Vec<_>>().join("\n");
    assert!(sent.contains(&tid) && !sent.contains('@') && !sent.contains("示例组"), "{sent}");

    // 续一年（人民币：能用微信支付）：接着往后加；再换成更大的：马上换，剩的天数留着
    let (year, got) = shop.buy(&m, &tid, "pro:365", "cny");
    let page = shop.stripe.page(&year);
    assert_eq!((page.amount(), page.form["payment_method_options[wechat_pay][client]"].as_str()), (53900, "web"));
    assert!(got[8].starts_with("天数加上了"), "{got:?}");
    assert_eq!(left(&m, &tid), ("pro".to_string(), 395, Vec::new()));
    let list = lines(&helper(&m, &["team-pay", "offers", &tid, "cny"], ""));
    assert!(list[0].contains("● Pro") && list[0].contains("Pro 剩的 395 天留着"), "{list:?}");
    assert_eq!(values(&list), ["pro:30", "pro:365", "max:30", "max:365", "ultra:30", "ultra:365", "usd", "code"]);
    let (_, got) = shop.buy(&m, &tid, "max:30", "usd");
    assert!(got[8].starts_with("马上换成了 Max"), "{got:?}");
    assert_eq!(left(&m, &tid), ("max".to_string(), 30, vec![("Pro".to_string(), 395)]));
    // 更小的现在用不上：不列。激活码买的和在线买的算在同一本账上
    assert_eq!(values(&lines(&helper(&m, &["team-pay", "offers", &tid, "usd"], "")))[..2], ["max:30", "max:365"]);
    shop.gw.redeem(&m, &tid, "MAX-10");
    assert_eq!(left(&m, &tid), ("max".to_string(), 40, vec![("Pro".to_string(), 395)]));
    shop.all_by_the_book();
}

fn nobody_waiting_still_gets_it(t: &mut Ctx) {
    let shop = Shop::open(t, "1");
    let (m, member) = (shop.gw.mac(t, "late"), shop.gw.mac(t, "member"));
    let team = new_team(&m, "示例组", &[ALICE, BOB]);
    let tid = team.0.clone();
    let _srv = serve(t, &m, &team);
    shop.gw.free(&m, &tid, None);
    join(&m, &member, &tid, &[ALICE]);
    // 换着看价格开了两页：付的是前面那一页，后面那一页过期了。付好的时候这台电脑没有在等
    let (first, second) = (shop.page(&m, &tid, "pro:30", "usd"), shop.page(&m, &tid, "max:30", "usd"));
    assert!(refresh(&m, None).is_empty(), "都还没付");
    assert_eq!(fsx::read_json(orders(&m, &tid))["orders"].list().len(), 2);
    shop.stripe.pay(&first);
    shop.stripe.expire(&second);
    shop.rounds();
    // 后台那一趟问到了：换上、发布给别的设备；两页都不用再问了
    assert_eq!(refresh(&m, None), std::slice::from_ref(&tid));
    assert_eq!(left(&m, &tid), ("pro".to_string(), 30, Vec::new()), "网关自己先记过的不会再算一遍");
    assert!(!orders(&m, &tid).exists());
    sync(&member, &tid);
    assert_eq!(left(&member, &tid).0, "pro");
    assert!(refresh(&m, None).is_empty());
    // 钱要过几天才到的付款方式：等着，到了再换上
    let slow = shop.page(&m, &tid, "pro:30", "usd");
    shop.stripe.pay_later(&slow);
    shop.rounds();
    assert!(refresh(&m, None).is_empty() && orders(&m, &tid).exists());
    shop.stripe.pay(&slow);
    assert_eq!(refresh(&m, None), std::slice::from_ref(&tid));
    assert_eq!(left(&m, &tid), ("pro".to_string(), 60, Vec::new()));
    shop.all_by_the_book();
}

fn money_that_goes_back_takes_the_days_back(t: &mut Ctx) {
    let shop = Shop::open(t, "1");
    let (m, tid) = shop.team(t, "back");
    let (a, b) = (shop.buy(&m, &tid, "pro:30", "usd").0, shop.buy(&m, &tid, "pro:30", "usd").0);
    assert_eq!(left(&m, &tid), ("pro".to_string(), 60, Vec::new()));
    // 只退了一部分：不收回
    shop.stripe.refund(&a, Some(100));
    shop.rounds();
    assert!(refresh(&m, Some(&tid)).is_empty());
    // 全退了：这一笔的天数收回去，别的还在
    shop.stripe.refund(&a, None);
    shop.rounds();
    assert_eq!(refresh(&m, Some(&tid)), std::slice::from_ref(&tid));
    assert_eq!(left(&m, &tid), ("pro".to_string(), 30, Vec::new()));
    assert!(refused(&wait(&m, &tid, &a), "pay_refunded").contains("退回去了"));
    // 付款的人向银行申诉：只是来问一声的不算；钱被拿走了就收回；最后打赢了的又算回来
    for (status, plan, n) in
        [("warning_needs_response", "pro", 30), ("needs_response", "free", 0), ("lost", "free", 0), ("won", "pro", 30)]
    {
        shop.stripe.dispute(&b, status);
        shop.rounds();
        shop.gw.free(&m, &tid, None);
        assert_eq!(left(&m, &tid), (plan.to_string(), n, Vec::new()), "{status}");
    }
    shop.all_by_the_book();
}

fn a_lost_ledger_is_rebuilt_from_stripe(t: &mut Ctx) {
    let mut shop = Shop::open(t, "1");
    let (mut m, tid) = shop.team(t, "lost");
    let (id, _) = shop.buy(&m, &tid, "pro:30", "usd");
    // 还没激活过的 Team 也能直接买
    let pin = shop.gw.pin.clone();
    m.sb.set_env("CCA_COMMERCIAL_PINS", pin);
    let mut all = vec![tid.clone()];
    for name in ["甲", "乙", "丙"] {
        let (x, _) = new_team(&m, name, &[]);
        assert_eq!(shop.buy(&m, &x, "max:30", "usd").1[2], "max");
        all.push(x);
    }
    // 五天以前买的；账本没了（从旧的备份恢复、换了服务器），后台从 Stripe 一页一页补回来，从付的那一天算起
    shop.stripe.age(&id, 5 * DAY);
    shop.stripe.state().page_max = 2;
    shop.gw.restart(|ledger| std::fs::remove_file(ledger).expect("删账本"));
    shop.rounds();
    let has = |gw: &Gateway| {
        let doc = fsx::try_read_text(gw.dir.join("data/commercial-state.json")).unwrap_or_default();
        all.iter().all(|x| doc.contains(x.as_str()))
    };
    let end = Instant::now() + Duration::from_secs(30);
    while !has(&shop.gw) {
        assert!(Instant::now() < end, "没有都补回来");
        std::thread::sleep(Duration::from_millis(50));
    }
    assert_eq!(refresh(&m, Some(&tid)), std::slice::from_ref(&tid));
    assert_eq!(left(&m, &tid), ("pro".to_string(), 25, Vec::new()));
    shop.all_by_the_book();
}

fn only_the_team_that_paid_can_claim_it(t: &mut Ctx) {
    let shop = Shop::open(t, NEVER);
    let (m, tid) = shop.team(t, "mine");
    let (other, theirs) = shop.team(t, "theirs");
    let id = shop.page(&m, &tid, "pro:30", "usd");
    shop.stripe.pay(&id);
    // 别的 Team 拿着编号来：当作没有这一笔
    refused(&wait(&other, &theirs, &id), "pay_missing");
    assert_eq!(brief(&other, &theirs)["plan"].str(), "free");
    let dir = |m: &Mac, tid: &str| m.sb.cca.join("teams").join(tid);
    let root = fsx::read_text(dir(&m, &tid).join("root_ed25519.pub"));
    let root = root.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
    let ask = |key: PathBuf, order: &str| {
        let body = obj! { "tid" => tid.as_str(), "root" => root.as_str(), "order" => order };
        let (code, j) = raw_commercial_post(shop.gw.port, &shop.gw.pin, "/v1/billing/order", &key.join("root_ed25519"), body);
        (code, j.get("error").and_then(Value::as_str).unwrap_or("").to_string())
    };
    assert_eq!(ask(dir(&other, &theirs), &id), (403, "denied".into()), "签名不是这个 Team 的");
    // 不是这里给出去的编号（乱编的、真的却没带记号的、给别的 Team 的、改过一个字的）：说没有，不拿去问 Stripe
    let asked = shop.stripe.log().len();
    let not_mine = shop.page(&other, &theirs, "pro:30", "usd");
    let made_up = format!("cs_test_nothing_{}", "0".repeat(32));
    let last = if id.ends_with('0') { "1" } else { "0" };
    let bent = format!("{}{last}", &id[..id.len() - 1]);
    let bare = stripefake::session(&id);
    for odd in ["", "pi_123", "cs_../../v1/charges", "cs_test_1?expand[]=customer", bare, &not_mine, &made_up, &bent] {
        assert_eq!(ask(dir(&m, &tid), odd), (404, "no_order".into()), "{odd}");
    }
    assert_eq!(shop.stripe.log().len(), asked + 1, "只多了给别的 Team 开的那一页");
    // 是这里开的，Stripe 那头却看不出是卖浏览器服务的、根本没有了：也说没有
    let kept = shop.stripe.page(&id).form;
    shop.stripe.change(&id, |p| p.form.retain(|k, _| !k.starts_with("metadata")));
    assert_eq!(ask(dir(&m, &tid), &id), (404, "no_order".into()));
    shop.stripe.change(&id, |p| p.form = kept);
    let all = std::mem::take(&mut shop.stripe.state().pages);
    assert_eq!(ask(dir(&m, &tid), &id), (404, "no_order".into()));
    shop.stripe.state().pages = all;
    assert_eq!(ask(dir(&m, &tid), &id), (200, String::new()), "编号没错的照样问得到");
    // 卖的就那几种；一个 Team 一下子最多开十页
    refused(&start(&m, &tid, "pro:7", "usd"), "bad_offer");
    let body = obj! { "tid" => tid.as_str(), "root" => root.as_str(), "plan" => "pro", "days" => 30, "currency" => "jpy" };
    let key = dir(&m, &tid).join("root_ed25519");
    let (code, j) = raw_commercial_post(shop.gw.port, &shop.gw.pin, "/v1/billing/checkout", &key, body);
    assert_eq!((code, j["error"].str()), (400, "bad_offer"));
    for _ in 1..10 {
        shop.page(&m, &tid, "pro:30", "usd");
    }
    refused(&start(&m, &tid, "pro:30", "usd"), "busy");
    assert_eq!(fsx::read_json(orders(&m, &tid))["orders"].list().len(), 8, "只记最近的几页");
    shop.all_by_the_book();
}

/// Team 的密钥谁都能现造：没登记过的 Team 来开付款页，和开免费版算在一起，一个网络一天只认这么几个；登记过的、带着这里签的凭证的不算
fn strangers_cannot_open_pages_without_end(t: &mut Ctx) {
    let mut shop = Shop::open_with(t, NEVER, &["--free-per-ip", "2"]);
    let (mut m, tid) = shop.team(t, "known");
    let pin = shop.gw.pin.clone();
    m.sb.set_env("CCA_COMMERCIAL_PINS", pin);
    // 没激活过的也能直接买：登记了，以后再开不另算
    let (straight, _) = new_team(&m, "直接买的", &[]);
    for _ in 0..2 {
        shop.page(&m, &straight, "pro:30", "usd");
    }
    let (late, _) = new_team(&m, "今天第三个", &[]);
    let why = refused(&start(&m, &late, "pro:30", "usd"), "busy");
    assert!(why.contains("明天再来"), "{why}");
    assert!(!orders(&m, &late).exists() && shop.stripe.state().pages.len() == 2);
    shop.page(&m, &tid, "pro:30", "usd");
    // 账本没了（换了服务器）：手里有这里签的凭证的照样开得了
    shop.gw.restart(|ledger| std::fs::remove_file(ledger).expect("删账本"));
    shop.gw.free(&m, &late, None);
    shop.buy(&m, &straight, "pro:30", "usd");
    let (later, _) = new_team(&m, "又一个", &[]);
    refused(&start(&m, &later, "pro:30", "usd"), "busy");
    shop.page(&m, &tid, "max:30", "usd");
    shop.all_by_the_book();
}

fn a_shaky_network_opens_one_page(t: &mut Ctx) {
    let shop = Shop::open(t, NEVER);
    let (m, tid) = shop.team(t, "shaky");
    // 页开好了、回答断在半路：同一个请求再送一遍，还是那一页
    shop.stripe.state().cut = 1;
    let id = shop.page(&m, &tid, "pro:30", "usd");
    assert_eq!(shop.stripe.state().pages.len(), 1);
    // Stripe 一时不行：照实说，什么都没有留下
    let before = fsx::read_text(orders(&m, &tid));
    shop.stripe.state().down = 1;
    assert!(refused(&start(&m, &tid, "pro:30", "usd"), "server").contains("过会儿再试"));
    assert_eq!((shop.stripe.state().pages.len(), fsx::read_text(orders(&m, &tid))), (1, before));
    // 账号没开通微信支付：不带它也开得了
    shop.stripe.state().no_wechat = true;
    let cny = shop.page(&m, &tid, "pro:30", "cny");
    assert!(!shop.stripe.page(&cny).form.contains_key("payment_method_options[wechat_pay][client]"));
    // 等的时候问不到：接着等
    shop.stripe.pay(&id);
    shop.stripe.state().down = 1;
    assert_eq!(lines(&wait(&m, &tid, &id))[2], "pro");
    // 付款页过期了：不等了，说清楚没有扣钱
    shop.stripe.expire(&cny);
    assert!(refused(&wait(&m, &tid, &cny), "pay_closed").contains("没有扣钱"));
    assert!(!orders(&m, &tid).exists());
    shop.all_by_the_book();
}

/// 当作这台记着的付款页早就过期了
fn overdue(m: &Mac, tid: &str) {
    let file = orders(m, tid);
    let mut doc = fsx::read_json(&file);
    let Some(Value::List(rows)) = doc.as_obj_mut().and_then(|d| d.get_mut("orders")) else { panic!("没有记着的付款页") };
    for row in rows {
        row.as_obj_mut().expect("一笔").insert("until", now() as i64 - 600);
    }
    fsx::write_mode(&file, doc.compact(), 0o600);
}

/// 付款页早就过期了、还没有结果：不说成没付（会有人再付一次），这一笔也还记着，后来付好了照样换上
fn no_answer_is_never_called_unpaid(t: &mut Ctx) {
    let shop = Shop::open(t, NEVER);
    let (mut m, tid) = shop.team(t, "silent");
    let id = shop.page(&m, &tid, "pro:30", "usd");
    overdue(&m, &tid);
    let late = |m: &Mac, says: &str| {
        let why = refused(&wait(m, &tid, &id), "pay_pending");
        assert!(why.contains(says) && why.contains("别再付一次") && !why.contains("没有扣钱"), "{why}");
        assert!(orders(m, &tid).exists(), "还记着");
    };
    late(&m, "没等到付款的结果");
    // 连不上网关；网关前面的代理说没有这个接口（网关正在换）：都不是「没有这一笔」
    let url = shop.gw.url();
    m.sb.set_env("CCA_COMMERCIAL_ENDPOINT", "https://127.0.0.1:1");
    late(&m, "连不上授权网关");
    m.sb.set_env("CCA_COMMERCIAL_ENDPOINT", url);
    m.in_front(2, 404);
    late(&m, "没等到付款的结果");
    assert!(refresh(&m, None).is_empty() && orders(&m, &tid).exists(), "后台那一趟也不忘掉它");
    assert_eq!(m.misdirected(), "0");
    // 页上办完了、钱还没到；到了就换上
    shop.stripe.pay_later(&id);
    late(&m, "钱还没到账");
    shop.stripe.pay(&id);
    assert_eq!(refresh(&m, None), std::slice::from_ref(&tid));
    assert_eq!(left(&m, &tid), ("pro".to_string(), 30, Vec::new()));
    shop.all_by_the_book();
}

fn nothing_is_sold_until_it_is_set_up(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! {}, &[]);
    let m = gw.mac(t, "off");
    let (tid, root) = new_team(&m, "示例组", &[ALICE]);
    gw.free(&m, &tid, None);
    let r = helper(&m, &["team-pay", "offers", &tid, "usd"], "");
    assert!(r.code == 0 && r.out.is_empty(), "没有开通：一行都没有，cca 直接问激活码：{r:?}");
    let key = m.sb.cca.join("teams").join(&tid).join("root_ed25519");
    let body = obj! { "tid" => tid.as_str(), "root" => root.as_str(), "plan" => "pro", "days" => 30, "currency" => "usd" };
    let (code, j) = raw_commercial_post(gw.port, &gw.pin, "/v1/billing/checkout", &key, body);
    assert_eq!((code, j["error"].str()), (403, "pay_off"));
    for path in ["/", "/terms", "/paid"] {
        assert_eq!(get(&gw, path).0, 404, "{path}");
    }
    // 测试用的密钥谁都能拿测试卡付：要写明是在试；正式的不能当测试的用；密钥写错了不起来
    let d = t.tmp("cca-pay-keys-");
    kit::pki::make_cert(&d);
    fsx::write_mode(d.join("signing.key"), format!("{}\n", "22".repeat(32)), 0o600);
    std::fs::create_dir(d.join("data")).expect("建 data");
    for (key, test) in [(stripefake::KEY, false), ("rk_live_abc123", true), ("随便写的", false), ("", true)] {
        let mut args: Vec<String> = vec!["commercial-server".into(), "--listen".into(), "127.0.0.1:0".into()];
        for (flag, name) in [("--cert", "cert.pem"), ("--key", "key.pem"), ("--signing-key", "signing.key"), ("--data-dir", "data")]
        {
            args.extend([flag.to_string(), text(&d.join(name))]);
        }
        args.extend(["--stripe-key-file".into(), key_file(&d, key)]);
        args.extend(test.then(|| "--stripe-test".to_string()));
        let r = ran(Sandbox::new(t, "cca-pay-key-").helper(&args).input("").timeout(Duration::from_secs(20)));
        assert!(r.code != 0 && r.err.contains("密钥") && (key.is_empty() || !r.err.contains(key)), "{key}：{r:?}");
    }
}

fn the_gateways_own_pages(t: &mut Ctx) {
    let d = t.tmp("cca-pay-site-");
    let who = obj! { "name" => "示例公司", "name_en" => "Example Ltd", "address" => "香港某处", "email" => "hi@example.com" };
    fsx::write(d.join("site.json"), who.compact());
    let site = text(&d.join("site.json"));
    let stripe = FakeStripe::start(&d);
    let (key, ca) = (key_file(&d, stripefake::KEY), text(&stripe.ca));
    let args = [
        "--site-file",
        &site,
        "--stripe-key-file",
        &key,
        "--stripe-test",
        "--stripe-endpoint",
        &stripe.url,
        "--stripe-ca-cert",
        &ca,
    ];
    let gw = Gateway::start(t, &obj! {}, &args);
    for (path, what) in [
        ("/", "示例公司"),
        ("/en", "Example Ltd"),
        ("/terms", "hi@example.com"),
        ("/en/terms", "Example Ltd"),
        ("/privacy", "示例公司"),
        ("/en/privacy", "Example Ltd"),
        ("/refund", "示例公司"),
        ("/en/refund", "Example Ltd"),
        ("/paid", "付好了"),
        ("/unpaid", "没有付款"),
    ] {
        let (code, heads, body) = get(&gw, path);
        assert!(code == 200 && body.contains(what), "{path}：{code} {body}");
        // 没有脚本、不放 Cookie，也不许从别处拿东西
        assert!(
            heads["content-security-policy"].starts_with("default-src 'none'") && !heads.contains_key("set-cookie"),
            "{heads:?}"
        );
        assert!(heads["content-type"].starts_with("text/html") && !body.contains("<script") && !body.contains("http://"), "{path}");
    }
    assert_eq!(get(&gw, "/v1/billing/offers").1["content-type"].split(';').next(), Some("application/json"));
    assert_eq!(get(&gw, "/nothing").0, 404);
}
