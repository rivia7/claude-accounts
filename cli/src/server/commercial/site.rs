//! 授权网关自己给的网页（docs/dev/browser.md「网页」）：套餐和价格、服务条款、隐私政策、退款，中英文各一份，和付完款回来的两页。收款平台开户要看
//! 的就是它们。字和样子在 `server/site/`，编在程序里；公司的名字、地址、邮箱不进仓库，从 `--site-file` 读，没给的话只有付完款的那两页。
//!
//! 一个脚本都没有，不放 Cookie，也不从别的网站拿东西：头里写着都不许。

use super::pay::{Offer, OFFERS};
use crate::cmd::team::plans::{mb_text, money, Plan, PLANS};
use crate::py::json;
use crate::server::http;

const STYLE: &str = include_str!("../../../../server/site/style.css");
const LOGO: &str = include_str!("../../../../server/site/logo.svg");

/// 一页：路径、英文的是不是、标题、正文
type Leaf = (&'static str, bool, &'static str, &'static str);

/// 同一页的中文、英文挨着放（右上角换着看）
const LEAVES: [Leaf; 8] = [
    ("/", false, "cca 浏览器服务", include_str!("../../../../server/site/home.zh.html")),
    ("/en", true, "cca browser service", include_str!("../../../../server/site/home.en.html")),
    ("/terms", false, "服务条款", include_str!("../../../../server/site/terms.zh.html")),
    ("/en/terms", true, "Terms of service", include_str!("../../../../server/site/terms.en.html")),
    ("/privacy", false, "隐私政策", include_str!("../../../../server/site/privacy.zh.html")),
    ("/en/privacy", true, "Privacy policy", include_str!("../../../../server/site/privacy.en.html")),
    ("/refund", false, "退款", include_str!("../../../../server/site/refund.zh.html")),
    ("/en/refund", true, "Refunds", include_str!("../../../../server/site/refund.en.html")),
];

/// 付完、不付了以后 Stripe 把人带回来的两页：不知道看的人用哪种话，两种都写
const BACK: [(&str, &str, &str); 2] = [
    (
        "/paid",
        "付好了",
        "<h1>付好了</h1>\n<p>回到 cca：几秒后会自动换上新的套餐。这个页面可以关掉了。</p>\n\
<div lang=\"en\"><h2>Payment received</h2>\n<p>Go back to cca. Your plan is applied in a few seconds. You can close this page.</p></div>",
    ),
    (
        "/unpaid",
        "没有付款",
        "<h1>没有付款</h1>\n<p>没有扣款。想买的时候，在 cca 里再选一次就行。这个页面可以关掉了。</p>\n\
<div lang=\"en\"><h2>Not paid</h2>\n<p>You have not been charged. Choose a plan in cca again when you are ready. You can close this page.</p></div>",
    ),
];

/// 谁在卖（`--site-file`）：`{"name", "name_en", "address", "address_en", "email"}`。英文的没写就用中文的
#[derive(Debug)]
pub struct Site {
    name: [String; 2],
    address: [String; 2],
    email: String,
}

impl Site {
    pub fn open(file: &str) -> Result<Site, String> {
        let raw = std::fs::read_to_string(file).map_err(|e| format!("{file} 读不了（{}）", crate::py::fail::os_error_text(&e)))?;
        let d = json::loads(&raw).ok().and_then(|v| v.as_dict()).ok_or_else(|| format!("{file} 不是 JSON 对象"))?;
        let text = |k: &str| d.str(k).map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let must = |k: &str| text(k).ok_or_else(|| format!("{file} 里没有 {k}"));
        let both = |k: &str| -> Result<[String; 2], String> {
            let zh = must(k)?;
            Ok([zh.clone(), text(&format!("{k}_en")).unwrap_or(zh)])
        };
        let email = must("email")?;
        if !email.contains('@') || email.contains(['"', '<', '>', ' ']) {
            return Err(format!("{file} 里的 email 不像邮箱：{email}"));
        }
        Ok(Site { name: both("name")?, address: both("address")?, email })
    }

    /// 这个路径的一页；没有是 None
    pub fn page(&self, path: &str) -> Option<String> {
        let path = if path.len() > 1 { path.trim_end_matches('/') } else { path };
        let at = LEAVES.iter().position(|l| l.0 == path)?;
        let &(_, en, title, main) = LEAVES.get(at)?;
        // 另一种话的同一页就在旁边
        let other = LEAVES.get(at ^ 1).map_or("/", |l| l.0);
        let say = |zh: &'static str, en_text: &'static str| if en { en_text } else { zh };
        let home = say("/", "/en");
        let [name, address] = [&self.name, &self.address].map(|x| escape(x.get(usize::from(en)).map_or("", String::as_str)));
        let email = escape(&self.email);
        let links: Vec<String> = LEAVES
            .iter()
            .filter(|l| l.1 == en)
            .map(|l| format!("<a href=\"{}\">{}</a>", l.0, if l.0 == home { say("套餐", "Plans") } else { l.2 }))
            .collect();
        let plans = if main.contains("{{plans}}") { plans(en) } else { String::new() };
        let main = fill(main, &[("plans", &plans), ("name", &name), ("email", &email)]);
        let kind = if path == home { "" } else { " class=\"paper\"" };
        let body = format!(
            "<header><a class=\"home\" href=\"{home}\">{LOGO}{}</a><a class=\"other\" href=\"{other}\" lang=\"{}\">{}</a></header>\n\
<main{kind}>\n{main}</main>\n<footer><nav>{}</nav>\n<p>{name}<br>{address}<br><a href=\"mailto:{email}\">{email}</a></p></footer>",
            say("cca 浏览器服务", "cca browser service"),
            say("en", "zh-CN"),
            say("English", "中文"),
            links.join("\n"),
        );
        let title = if path == home {
            title.to_string()
        } else {
            format!("{title} - {}", say("cca 浏览器服务", "cca browser service"))
        };
        Some(frame(say("zh-CN", "en"), &title, &body))
    }
}

/// 付完款回来的那两页
pub fn back(path: &str) -> Option<String> {
    let (_, title, main) = BACK.iter().find(|b| b.0 == path)?;
    let body = format!("<header><span class=\"home\">{LOGO}cca</span></header>\n<main class=\"note\">\n{main}\n</main>");
    Some(frame("zh-CN", title, &body))
}

fn frame(lang: &str, title: &str, body: &str) -> String {
    format!(
        "<!doctype html>\n<html lang=\"{lang}\">\n<head>\n<meta charset=\"utf-8\">\n\
<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<title>{title}</title>\n<style>\n{STYLE}</style>\n</head>\n\
<body>\n{body}\n</body>\n</html>\n"
    )
}

/// 一页的回复。keep：浏览器可以留几分钟
pub fn reply(html: &str, keep: bool, v09: bool, now: f64) -> Vec<u8> {
    let headers = [
        ("Content-Type", "text/html; charset=utf-8".to_string()),
        ("Content-Length", html.len().to_string()),
        ("Cache-Control", if keep { "public, max-age=300" } else { "no-store" }.to_string()),
        (
            "Content-Security-Policy",
            "default-src 'none'; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none'"
                .to_string(),
        ),
        ("X-Content-Type-Options", "nosniff".to_string()),
        ("Referrer-Policy", "no-referrer".to_string()),
    ]
    .map(|(k, v)| (k.to_string(), v));
    http::raw_reply(200, &headers, html.as_bytes(), v09, now)
}

fn escape(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

/// 把 `{{名字}}` 换成给的字：一遍走完，换进去的字里就算也有 `{{` 也不再换
fn fill(text: &str, with: &[(&str, &str)]) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some((before, after)) = rest.split_once("{{") {
        out.push_str(before);
        let Some((name, tail)) = after.split_once("}}") else {
            rest = after;
            break;
        };
        out.push_str(with.iter().find(|(k, _)| *k == name).map_or("", |(_, v)| v));
        rest = tail;
    }
    out.push_str(rest);
    out
}

/// 四档：名字、几个浏览器、多少钱，旁边照个数一个不差地画出来（一行二十个，所以 Pro、Max、Ultra 是一行、三行、十行）
fn plans(en: bool) -> String {
    PLANS.iter().filter(|p| p.listed).map(|p| plan(p, en)).collect()
}

fn plan(p: &Plan, en: bool) -> String {
    let price = |o: &Offer| {
        let [usd, cny] = ["usd", "cny"].map(|c| o.amount(c).map_or(String::new(), |n| money(c, n)));
        let (first, second) = if en { (usd, cny) } else { (cny, usd) };
        let term = match (o.days, en) {
            (365, false) => "一年".to_string(),
            (365, true) => "a year".to_string(),
            (n, false) => format!("{n} 天"),
            (n, true) => format!("{n} days"),
        };
        let or = if en { "or" } else { "或" };
        format!("<p class=\"price\">{term} <b>{first}</b> <span class=\"small\">{or} {second}</span></p>\n")
    };
    let prices: String = OFFERS.iter().filter(|o| o.plan == p.id).map(price).collect();
    let free = if en {
        "<p class=\"price\"><b>Free</b>, no sign-up</p>\n"
    } else {
        "<p class=\"price\"><b>免费</b>，不用注册</p>\n"
    };
    let many = if en { format!("<b>{}</b> browsers", p.profiles) } else { format!("<b>{}</b> 个浏览器", p.profiles) };
    let (n, mb) = (p.versions, mb_text(p.vault_bytes));
    let cloud = match (p.cloud(), en) {
        (true, true) => format!("{n} cloud backups for each browser, up to {mb} each"),
        (true, false) => format!("每个浏览器留 {n} 份云端备份，每份最多 {mb}"),
        (false, true) => "No cloud backup".to_string(),
        (false, false) => "没有云端备份".to_string(),
    };
    format!(
        "<section class=\"plan {}\">\n<div>\n<h3>{}{}</h3>\n<p class=\"many\">{many}</p>\n{}<p class=\"small\">{cloud}</p>\n</div>\n\
<div class=\"windows\" aria-hidden=\"true\">{}</div>\n</section>\n",
        p.id,
        seal(p.tier),
        p.label,
        if prices.is_empty() { free } else { &prices },
        "<i></i>".repeat(usize::try_from(p.profiles).unwrap_or(0)),
    )
}

/// 身份牌：和三个 App 里的一样（Mac 的 `TierSeal`、`TierMark`）
fn seal(tier: &str) -> String {
    let (fill, mark) = match tier {
        "standard" => ("#3b7bff", "<circle cx=\"18\" cy=\"18\" r=\"8\" fill=\"#fff\"/>"),
        "advanced" => ("#7c5cff", "<rect x=\"11.5\" y=\"11.5\" width=\"13\" height=\"13\" rx=\"2.6\" transform=\"rotate(45 18 18)\" fill=\"#fff\"/>"),
        "premium" => (
            "url(#ultra)",
            "<path d=\"M18 8.5Q19.1 16.9 27.5 18Q19.1 19.1 18 27.5Q16.9 19.1 8.5 18Q16.9 16.9 18 8.5Z\" fill=\"#fff\"/>",
        ),
        _ => {
            return "<svg viewBox=\"0 0 36 36\" aria-hidden=\"true\" fill=\"none\" stroke=\"#8e95a1\"><rect x=\"1\" y=\"1\" width=\"34\" \
height=\"34\" rx=\"10\" stroke-width=\"2\"/><circle cx=\"18\" cy=\"18\" r=\"6\" stroke-width=\"2.6\"/></svg>"
                .to_string()
        }
    };
    let paint = if tier == "premium" {
        "<defs><linearGradient id=\"ultra\" x1=\"0\" y1=\"0\" x2=\"1\" y2=\"1\"><stop offset=\"0\" stop-color=\"#3b7bff\"/><stop \
offset=\".36\" stop-color=\"#7c5cff\"/><stop offset=\".7\" stop-color=\"#ec4c8c\"/><stop offset=\"1\" stop-color=\"#f5a524\"/>\
</linearGradient></defs>"
    } else {
        ""
    };
    format!("<svg viewBox=\"0 0 36 36\" aria-hidden=\"true\">{paint}<rect width=\"36\" height=\"36\" rx=\"10\" fill=\"{fill}\"/>{mark}</svg>")
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use super::*;

    fn site() -> Site {
        Site {
            name: ["示例 <有限> 公司".into(), "Example & Co".into()],
            address: ["香港某处".into(), "Somewhere, Hong Kong".into()],
            email: "hi@example.com".into(),
        }
    }

    #[test]
    fn every_page_names_the_seller_and_links_the_rest() {
        let s = site();
        for &(path, en, title, _) in &LEAVES {
            let html = s.page(path).unwrap();
            assert!(html.contains(title) && !html.contains("{{") && html.contains("mailto:hi@example.com"), "{path}");
            let name = if en { "Example &amp; Co" } else { "示例 &lt;有限&gt; 公司" };
            assert!(html.contains(name) && html.contains(if en { "Somewhere, Hong Kong" } else { "香港某处" }), "{path}");
            // 页上的链接：同一种话的四页、另一种话的同一页，都真的有
            for link in html.split("href=\"/").skip(1).map(|x| x.split('"').next().unwrap()) {
                let to = format!("/{}", link.split('#').next().unwrap());
                assert!(s.page(&to).is_some(), "{path} 里的 {to}");
            }
            assert!(!html.contains("<script") && !html.contains("src="), "{path} 不从别处拿东西");
        }
        assert_eq!(s.page("/en/"), s.page("/en"));
        assert!(s.page("/nothing").is_none());
    }

    /// 画出来的窗口个数就是那一档的个数，卖的每一种都标着价
    #[test]
    fn the_plans_are_drawn_to_the_number() {
        for en in [false, true] {
            let html = plans(en);
            let parts: Vec<&str> = html.split("<section").skip(1).collect();
            let listed: Vec<&Plan> = PLANS.iter().filter(|p| p.listed).collect();
            assert_eq!(parts.len(), listed.len());
            for (part, p) in parts.iter().zip(listed) {
                assert_eq!(part.matches("<i></i>").count() as i64, p.profiles, "{}", p.id);
                assert!(part.contains(&format!("<b>{}</b>", p.profiles)), "{}", p.id);
            }
            for o in &OFFERS {
                for price in ["usd", "cny"].map(|c| money(c, o.amount(c).unwrap())) {
                    assert!(html.contains(&price), "{} {} 天 {price}", o.plan, o.days);
                }
            }
        }
        assert_eq!((money("usd", 900), money("cny", 1250)), ("$9".into(), "¥12.50".into()));
    }

    #[test]
    fn what_is_filled_in_is_not_filled_again() {
        assert_eq!(fill("a {{x}} b {{y}}{{z}}", &[("x", "{{y}}"), ("y", "1")]), "a {{y}} b 1");
        assert_eq!(fill("{{x", &[]), "x");
        assert!(back("/paid").unwrap().contains("付好了") && back("/unpaid").is_some() && back("/").is_none());
    }
}
