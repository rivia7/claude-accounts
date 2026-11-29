//! 核对一封邮件是不是这个账号这一次登录的登录邮件，再从正文里取出登录链接或验证码（`mail_tags` 到 `mail_digest`）。
//!
//! 只信两样：Gmail 收信时写在最上面的那条 Authentication-Results（`mail_ar`），和它验过的那个 DKIM 签名盖住的头
//! （`mail_signed_for`）。签名之外的头谁都能改、能加，所以发件人、收件人、标题必须都在签名里、各只有一个。
//! 这一块是安全上要紧的逻辑：每个条件都照原文，原来 tests/mail_view.py 里对它的检查都搬过来了（对照数据在
//! tests/vectors/mail.json 的 judge 等几节）。

use super::header::{mail_addrs, mail_text, parseaddr};
use super::html;
use super::message::{decode_text, hstr, Message};
use super::{Gives, MailRule, MAIL_ADDR_RE, MAIL_DOMAIN_RE, MAIL_ORDER, MAIL_SIGNED, MAIL_SKEW};
use crate::py::hash::sha256_hex;
use crate::py::url::urlsplit;
use crate::py::R;
use crate::py::{text, uni};
use crate::re;

/// DKIM-Signature 的 tag=value（值去掉空白）：名字小写，同名的只留第一个
pub fn mail_tags(v: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = Vec::new();
    for part in v.split(';') {
        let (k, val) = part.split_once('=').unwrap_or((part, ""));
        let k = text::strip(k).to_lowercase();
        if !k.is_empty() && !out.iter().any(|(x, _)| *x == k) {
            out.push((k, val.chars().filter(|c| !uni::is_space(*c)).collect()));
        }
    }
    out
}

fn tag<'a>(tags: &'a [(String, String)], name: &str) -> Option<&'a str> {
    tags.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
}

/// Authentication-Results 的值按 RFC 8601 切开：(authserv-id, [[(名字, 值), …], …])，每项结果的第一对是 method=result，
/// 后面是 ptype.property=value（名字小写）。注释（可以嵌套、带反斜杠转义）去掉；引号里的整段算值的一部分，里面的分号、等号、
/// 括号都不算（smtp.mailfrom 的本地部分是发件人写的，Gmail 照抄）。ptype.property 的值整个是一段引号里的字符串时取引号里的
/// （`ar_unquote`）：值里有 `/` 这类特殊字符时 Gmail 照 RFC 2045 加引号，签名的头 8 个字符里有 `/` 的邮件（约 12%）写的是
/// header.b="Ab3d+fG/"；authserv-id、名字、method=result 的结果原样（照规矩写的不带引号）。写法不对（引号、括号不配对，
/// 名字=值对不上）是 None：整条不信
pub fn mail_ar_items(v: &str) -> Option<(String, Vec<Vec<(String, String)>>)> {
    let v: Vec<char> = v.chars().collect();
    let mut segs: Vec<Vec<String>> = Vec::new();
    let mut cur: Vec<String> = Vec::new();
    let mut tok = String::new();
    let mut depth = 0i64;
    let mut i = 0;
    while i < v.len() {
        let ch = v[i];
        if depth != 0 {
            // 注释里
            match ch {
                '\\' => i += 1,
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
        } else if ch == '"' {
            let mut j = i + 1;
            while j < v.len() && v[j] != '"' {
                j += if v[j] == '\\' { 2 } else { 1 };
            }
            if j >= v.len() {
                return None;
            }
            tok.extend(&v[i..=j]);
            i = j;
        } else if ch == '(' || ch == ';' || ch == '=' || uni::is_space(ch) {
            if !tok.is_empty() {
                cur.push(std::mem::take(&mut tok));
            }
            match ch {
                '(' => depth = 1,
                '=' => cur.push("=".to_string()),
                ';' => segs.push(std::mem::take(&mut cur)),
                _ => {}
            }
        } else {
            tok.push(ch);
        }
        i += 1;
    }
    if depth != 0 {
        return None;
    }
    if !tok.is_empty() {
        cur.push(tok);
    }
    segs.push(cur);
    if segs[0].is_empty() || segs[0].iter().any(|t| t == "=") {
        return None;
    }
    let mut out = Vec::new();
    for seg in &segs[1..] {
        if seg.is_empty() || (seg.len() == 1 && seg[0] == "none") {
            continue;
        }
        if seg.len() % 3 != 0 || seg.chunks(3).any(|t| t[1] != "=" || t[0] == "=" || t[2] == "=") {
            return None;
        }
        // 名字=值对不对得上，上面看的是原样的记号（引号里的 "=" 不是分隔）；取值时再去掉引号
        out.push(
            seg.chunks(3)
                .enumerate()
                .map(|(n, t)| (t[0].to_lowercase(), if n == 0 { t[2].clone() } else { ar_unquote(&t[2]) }))
                .collect(),
        );
    }
    Some((segs[0][0].to_lowercase(), out))
}

/// 整个是一段引号里的字符串（quoted-string）时取引号里的、去掉反斜杠转义；别的原样（"a b"@x 这样只有本地部分在引号里的地址、
/// 引号外面还接着字的）
fn ar_unquote(t: &str) -> String {
    let c: Vec<char> = t.chars().collect();
    if c.len() < 2 || c[0] != '"' {
        return t.to_string();
    }
    let mut out = String::new();
    let mut j = 1;
    while j < c.len() && c[j] != '"' {
        if c[j] == '\\' && j + 1 < c.len() {
            j += 1;
        }
        out.push(c[j]);
        j += 1;
    }
    if j == c.len() - 1 {
        out
    } else {
        t.to_string()
    }
}

/// 最上面那一条 Authentication-Results 里的 DKIM 结果 [(结果, 域名, header.b)]（Gmail 收信时把它加在最上面，邮件里原有的、
/// 发件人写的都在它下面）：它不是 mx.google.com 写的、写法不对时是 None。域名取 header.d，没有时取 header.i 的 @ 后面；
/// 名字重复、域名或 header.b 的样子不对（header.b 至少 8 个 base64 字符）的那一项记成 ?，不算通过
pub fn mail_ar(msg: &Message) -> Option<Vec<(String, String, String)>> {
    let ars = msg.get_all("Authentication-Results");
    let first = ars.first()?;
    let (authserv, items) = mail_ar_items(&text::split_ws(&hstr(first)).join(" "))?;
    if authserv != "mx.google.com" {
        return None;
    }
    let mut out = Vec::new();
    for pairs in &items {
        if pairs[0].0 != "dkim" {
            continue;
        }
        // dict(pairs[1:])：同名的后面的盖掉前面的
        let mut p: Vec<(&str, &str)> = Vec::new();
        for (k, v) in &pairs[1..] {
            match p.iter_mut().find(|(x, _)| x == k) {
                Some(slot) => slot.1 = v,
                None => p.push((k, v)),
            }
        }
        let get = |name: &str| p.iter().find(|(k, _)| *k == name).map(|(_, v)| *v);
        let from_i = re!(r"^[A-Za-z0-9._+-]*@(.+)$").match_(get("header.i").unwrap_or("")).map(|m| m.g(1).to_string());
        // header.d 写了就照它，写成空的（header.d=""）也是：不改用 header.i
        let d = get("header.d").map(str::to_string).or(from_i).unwrap_or_default().to_lowercase();
        let b = get("header.b").unwrap_or("");
        let ok = p.len() == pairs.len() - 1 && MAIL_DOMAIN_RE.matches(&d) && re!(r"^[A-Za-z0-9+/]{8,}$").matches(b);
        out.push(if ok { (pairs[0].1.to_lowercase(), d, b.to_string()) } else { ("?".to_string(), String::new(), String::new()) });
    }
    Some(out)
}

/// 域名 d 是不是信任的中转 forwarder（按标签认后缀，和 domain_ok 一样）
pub fn mail_fwd_ok(d: &str, forwarder: &str) -> bool {
    let (d, f) = (d.to_lowercase(), forwarder.to_lowercase());
    !f.is_empty() && (d == f || d.ends_with(&format!(".{f}")))
}

/// From 的显示名里的邮箱（信任中转把原始别名放在显示名里，像 "alias@x" <noreply@fwd>，用来认是哪个账号）；没有是空字符串
pub fn mail_from_alias(msg: &Message) -> R<String> {
    let name = text::strip(&parseaddr(&msg.get_str("From"))?.0).to_lowercase();
    Ok(if MAIL_ADDR_RE.matches(&name) { name } else { String::new() })
}

/// Gmail 验过的、dom_ok(域名) 为真的那个 DKIM 签名覆盖了哪些头（小写）；没有是 None。按 header.b（签名的开头几个字符）
/// 认是哪个签名；对上好几个时分不清，不认
pub fn mail_signed_for(msg: &Message, dom_ok: &dyn Fn(&str) -> bool) -> Option<Vec<String>> {
    let sig = mail_sig_for(msg, dom_ok)?;
    let h = tag(&sig, "h").unwrap_or("");
    Some(h.split(':').map(|h| text::strip(h).to_lowercase()).filter(|h| !h.is_empty()).collect())
}

/// `mail_signed_for` 认出的那个签名的各项（tag=value）
fn mail_sig_for(msg: &Message, dom_ok: &dyn Fn(&str) -> bool) -> Option<Vec<(String, String)>> {
    for (res, dom, b) in mail_ar(msg).unwrap_or_default() {
        if res != "pass" || !dom_ok(&dom) {
            continue;
        }
        let sigs: Vec<Vec<(String, String)>> = msg
            .get_all("DKIM-Signature")
            .into_iter()
            .map(|v| mail_tags(&hstr(v)))
            .filter(|tg| {
                let d = tag(tg, "d").unwrap_or("");
                let dl = d.to_lowercase();
                dom_ok(d) && (dom == dl || dom.ends_with(&format!(".{dl}"))) && tag(tg, "b").unwrap_or("").starts_with(b.as_str())
            })
            .collect();
        if sigs.len() == 1 {
            return sigs.into_iter().next();
        }
    }
    None
}

/// 那个签名盖住了整个正文：DKIM 的 l= 只盖住正文的前面几个字节，后面谁都能接着写
fn mail_body_signed(msg: &Message, dom_ok: &dyn Fn(&str) -> bool) -> bool {
    mail_sig_for(msg, dom_ok).is_some_and(|s| tag(&s, "l").is_none())
}

pub fn mail_signed(msg: &Message, rule: &MailRule) -> Option<Vec<String>> {
    mail_signed_for(msg, &|d| rule.domain_ok(d))
}

fn domain_of(addr: &str) -> &str {
    addr.rsplit_once('@').map_or(addr, |x| x.1)
}

/// 这封邮件是不是 acct（小写的邮箱）这一次登录的登录邮件：是返回 None，不是返回原因（MAIL_WHY 的键）。got 是 Gmail 收到它的时间。
/// forwarders：这个账号信任的转发中转（mail::mail_forwarders：Team 给的账号照 Team 的名单，别的照这台设备登记的；默认一个都没有）。
/// From 是 Anthropic 时照严格路走，From 是其中一个中转（或者它下面的）时走 mail_judge_fwd
pub fn mail_judge(
    rule: &MailRule,
    msg: &Message,
    got: f64,
    acct: &str,
    since: f64,
    forwarders: &[String],
) -> R<Option<&'static str>> {
    let _frame = super::py_frame();
    if got < since - MAIL_SKEW {
        return Ok(Some("old"));
    }
    if !rule.subject_ok(&mail_text(msg.get("Subject"))) {
        return Ok(Some("subject"));
    }
    if MAIL_SIGNED.iter().any(|h| msg.get_all(h).len() > 1) {
        return Ok(Some("dup"));
    }
    let frm = mail_addrs(msg, "From")?;
    if frm.len() != 1 {
        return Ok(Some("from"));
    }
    let dom = domain_of(&frm[0]);
    if rule.domain_ok(dom) {
        if !rule.senders.is_empty() && !rule.senders.contains(&frm[0].as_str()) {
            return Ok(Some("from"));
        }
        let Some(signed) = mail_signed(msg, rule) else {
            return Ok(Some("dkim"));
        };
        if !MAIL_SIGNED.iter().all(|h| signed.iter().any(|s| s == h)) {
            return Ok(Some("unsigned"));
        }
        // 认正文里写着账号的规则（body_names）：收件人对不上时留到取了全文再核对（mail_judge_body）
        if acct.is_empty() || (!rule.body_names && !mail_addrs(msg, "To")?.iter().any(|a| a == acct)) {
            return Ok(Some("to"));
        }
        return Ok(None);
    }
    if let Some(f) = forwarders.iter().find(|f| mail_fwd_ok(dom, f)) {
        return mail_judge_fwd(rule, msg, acct, f);
    }
    Ok(Some("from"))
}

/// 信任的中转 forwarder 转发的登录邮件（这台设备给账号登记了「信任转发中转」，或者给它这个账号的 Team 的配置信任它；不安全、
/// 默认不信）：中转没有发件的公司（规则的 domain：Anthropic、OpenAI、Google）的直签了，所以靠
/// 「中转的 DKIM 覆盖 From/To/Subject/Reply-To（中转之后改不了这几项）+ From 显示名是这个账号的别名（路由；正文里认账号的规则
/// 留给 mail_judge_body）+ Reply-To 是单个那家公司的地址（中转标注原件来自它）」。安全边界只到「信任这个中转 + 别名不泄露」：
/// 别名泄露，知道的人可经中转注入登录链接、验证码。
/// 返回 None 放行，否则原因（MAIL_WHY 的键）
pub fn mail_judge_fwd(rule: &MailRule, msg: &Message, acct: &str, forwarder: &str) -> R<Option<&'static str>> {
    let _frame = super::py_frame();
    let signed = mail_signed_for(msg, &|d| mail_fwd_ok(d, forwarder));
    let covered = signed.is_some_and(|s| ["from", "to", "subject", "reply-to"].iter().all(|h| s.iter().any(|x| x == h)));
    if !covered {
        return Ok(Some("dkim"));
    }
    if acct.is_empty() || (!rule.body_names && mail_from_alias(msg)? != acct) {
        return Ok(Some("to"));
    }
    let rt = mail_addrs(msg, "Reply-To")?;
    if rt.len() != 1 || !rule.domain_ok(domain_of(&rt[0])) {
        return Ok(Some("from"));
    }
    Ok(None)
}

/// 取了全文以后（mail_judge 过了之后）：认正文里写着账号的规则（body_names），收件人（信任中转是 From 显示名里的别名）不是这个账号时，
/// 担保这封邮件的那个签名（发件的公司的，或者信任中转的）要盖住整个正文、正文里写着这个账号的邮箱。是这个账号的返回 None，不是 "to"；
/// 别的规则什么都不查（None）
pub fn mail_judge_body(rule: &MailRule, msg: &Message, acct: &str, forwarders: &[String]) -> R<Option<&'static str>> {
    if !rule.body_names {
        return Ok(None);
    }
    let frm = mail_addrs(msg, "From")?;
    let dom = frm.first().map_or("", |f| domain_of(f));
    let (to_me, body_ok) = if rule.domain_ok(dom) {
        (mail_addrs(msg, "To")?.iter().any(|a| a == acct), mail_body_signed(msg, &|d| rule.domain_ok(d)))
    } else if let Some(f) = forwarders.iter().find(|f| mail_fwd_ok(dom, f)) {
        (mail_from_alias(msg)? == acct, mail_body_signed(msg, &|d| mail_fwd_ok(d, f)))
    } else {
        return Ok(Some("from"));
    };
    if !acct.is_empty() && (to_me || (body_ok && mail_names(msg, acct)?)) {
        return Ok(None);
    }
    Ok(Some("to"))
}

/// (过了的那条规则, None)；都没过时 (核对得最远的那条, 原因)
pub fn mail_judge_any(
    rules: &[&'static MailRule],
    msg: &Message,
    got: f64,
    acct: &str,
    since: f64,
    forwarders: &[String],
) -> R<(Option<&'static MailRule>, Option<&'static str>)> {
    let _frame = super::py_frame();
    let order = |why: &str| MAIL_ORDER.iter().position(|w| *w == why).unwrap_or(0);
    let mut best: (Option<&'static MailRule>, &'static str) = (rules.first().copied(), "subject");
    for &r in rules {
        match mail_judge(r, msg, got, acct, since, forwarders)? {
            None => return Ok((Some(r), None)),
            Some(why) => {
                if order(why) > order(best.1) {
                    best = (Some(r), why);
                }
            }
        }
    }
    Ok((best.0, Some(best.1)))
}

/// 正文里的链接（HTML 的 <a href>、纯文本里的网址），按出现的先后；附件里的不算
pub fn mail_links(msg: &Message) -> R<Vec<String>> {
    let mut links: Vec<String> = Vec::new();
    for part in msg.walk() {
        if part.is_multipart() || part.get_content_disposition().as_deref() == Some("attachment") {
            continue;
        }
        let ct = part.get_content_type();
        if ct != "text/html" && ct != "text/plain" {
            continue;
        }
        let raw = part.get_payload_decoded().unwrap_or_default();
        let body = decode_text(part, &raw)?;
        if ct == "text/html" {
            links.extend(html::hrefs(&body));
        } else {
            links.extend(re!(r"https://[^\s<>\x22\x27\\]+").findall(&body).into_iter().map(str::to_string));
        }
    }
    Ok(links.iter().map(|l| text::strip(l).to_string()).collect())
}

/// 交出去的那一样：登录链接（第一个这条规则认的），或者验证码（mail_code）
pub fn mail_extract(rule: &MailRule, msg: &Message) -> R<Option<String>> {
    match rule.gives {
        Gives::Link => Ok(mail_links(msg)?.into_iter().find(|u| rule.link_ok(u))),
        Gives::Code => mail_code(msg),
    }
}

/// 正文的各段文字（附件不算）：纯文本的在前，HTML 的去掉标签（html_text）跟在后面。只用来找验证码和账号的邮箱，不给人看
pub fn mail_texts(msg: &Message) -> R<Vec<String>> {
    let (mut plain, mut html) = (Vec::new(), Vec::new());
    for part in msg.walk() {
        if part.is_multipart() || part.get_content_disposition().as_deref() == Some("attachment") {
            continue;
        }
        let ct = part.get_content_type();
        if ct != "text/html" && ct != "text/plain" {
            continue;
        }
        let raw = part.get_payload_decoded().unwrap_or_default();
        let body = decode_text(part, &raw)?;
        if ct == "text/html" {
            html.push(html_text(&body));
        } else {
            plain.push(body);
        }
    }
    plain.extend(html);
    Ok(plain)
}

/// HTML 去掉标签以后的字：注释、<head>、<style>、<script> 整段去掉（样式里的颜色 #202124 这些不能当成验证码），标签换成空格，
/// 常见的字符引用解开。不求和浏览器显示的一样，只为找验证码和邮箱
pub fn html_text(html: &str) -> String {
    let cs: Vec<char> = html.chars().collect();
    let low: Vec<char> = cs.iter().map(|c| c.to_ascii_lowercase()).collect();
    let at = |i: usize, s: &str| s.chars().enumerate().all(|(k, c)| low.get(i + k) == Some(&c));
    let find = |from: usize, s: &str| (from..low.len()).find(|&i| at(i, s));
    let mut out = String::new();
    let mut i = 0;
    while i < cs.len() {
        if at(i, "<!--") {
            i = find(i + 4, "-->").map_or(cs.len(), |j| j + 3);
            out.push(' ');
            continue;
        }
        if cs[i] == '<' {
            // 整段去掉的几种：<style …>…</style>（标签名后面不能还是字母、数字）
            let whole = ["head", "style", "script"]
                .into_iter()
                .find(|name| at(i + 1, name) && !low.get(i + 1 + name.len()).is_some_and(|c| c.is_ascii_alphanumeric()));
            i = match whole {
                Some(name) => find(i + 1, &format!("</{name}")).map_or(cs.len(), |j| find(j, ">").map_or(cs.len(), |k| k + 1)),
                None => find(i + 1, ">").map_or(cs.len(), |j| j + 1),
            };
            out.push(' ');
            continue;
        }
        if cs[i] == '&' {
            let end = (i + 1..cs.len().min(i + 12)).find(|&j| cs[j] == ';');
            if let Some(j) = end {
                let name: String = cs[i + 1..j].iter().collect();
                let num = |s: &str, radix: u32| u32::from_str_radix(s, radix).ok().and_then(char::from_u32);
                let ch = match name.as_str() {
                    "nbsp" => Some(' '),
                    "amp" => Some('&'),
                    "lt" => Some('<'),
                    "gt" => Some('>'),
                    "quot" => Some('"'),
                    "apos" => Some('\''),
                    n if n.starts_with("#x") || n.starts_with("#X") => num(&n[2..], 16),
                    n if n.starts_with('#') => num(&n[1..], 10),
                    _ => None,
                };
                if let Some(ch) = ch {
                    out.push(ch);
                    i = j + 1;
                    continue;
                }
            }
        }
        out.push(cs[i]);
        i += 1;
    }
    out
}

/// 验证码前面会写的词（不分大小写）
const CODE_WORDS: &[&str] = &["code", "验证码", "驗證碼", "代码", "代碼"];
/// 这个词后面多远以内的数字才算它的验证码（字符）
const CODE_NEAR: usize = 120;

/// 一段字里「code」「验证码」这些词后面不远处第一串单独的 6～8 位数字（ASCII 的）。前后挨着字母、数字，或者挨着
/// # @ . _ - + / = & % $ 的不算：颜色（#202124）、邮箱（user123456@…）、网址、小数里的那种
pub fn code_in(s: &str) -> Option<String> {
    let cs: Vec<char> = s.chars().collect();
    let low: Vec<char> = cs.iter().map(|c| c.to_lowercase().next().unwrap_or(*c)).collect();
    let word_at = |i: usize, w: &str| w.chars().enumerate().all(|(k, c)| low.get(i + k) == Some(&c));
    let glued_before = |c: char| c.is_alphanumeric() || "#@._-+/=&%$".contains(c);
    let glued_after = |c: char, next: Option<&char>| {
        c.is_alphanumeric() || "@_-+/=&%$#".contains(c) || (matches!(c, '.' | ',') && next.is_some_and(|n| n.is_ascii_digit()))
    };
    for i in 0..cs.len() {
        let Some(w) = CODE_WORDS.iter().find(|w| word_at(i, w)) else { continue };
        let from = i + w.chars().count();
        let to = (from + CODE_NEAR).min(cs.len());
        let mut j = from;
        while j < to {
            if !cs[j].is_ascii_digit() || (j > 0 && glued_before(cs[j - 1])) {
                j += 1;
                continue;
            }
            let mut k = j;
            while k < cs.len() && cs[k].is_ascii_digit() {
                k += 1;
            }
            if (6..=8).contains(&(k - j)) && !cs.get(k).is_some_and(|c| glued_after(*c, cs.get(k + 1))) {
                return Some(cs[j..k].iter().collect());
            }
            j = k;
        }
    }
    None
}

/// 给人看的标题（cca mail test、App 的列表）里藏起验证码：一串 6～8 位的 ASCII 数字换成同样多个 •（code_in 能取出来的都在里面；
/// OpenAI 把验证码直接写在标题里：Your ChatGPT code is 123456）
pub fn hide_codes(s: &str) -> String {
    let cs: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < cs.len() {
        let mut k = i;
        while k < cs.len() && cs[k].is_ascii_digit() {
            k += 1;
        }
        if k == i {
            out.push(cs[i]);
            i += 1;
            continue;
        }
        if (6..=8).contains(&(k - i)) {
            out.push_str(&"•".repeat(k - i));
        } else {
            out.extend(&cs[i..k]);
        }
        i = k;
    }
    out
}

/// 验证码：标题里的（Your ChatGPT code is 123456），没有时正文里的（纯文本的先看）。都要跟在「code」「验证码」这些词后面
pub fn mail_code(msg: &Message) -> R<Option<String>> {
    if let Some(c) = code_in(&mail_text(msg.get("Subject"))) {
        return Ok(Some(c));
    }
    Ok(mail_texts(msg)?.iter().find_map(|t| code_in(t)))
}

/// 正文（mail_texts）里写着这个邮箱（小写的，整个出现：前面不挨着能出现在邮箱里的字符，后面不接着域名）
pub fn mail_names(msg: &Message, acct: &str) -> R<bool> {
    let acct = acct.to_lowercase();
    if acct.is_empty() {
        return Ok(false);
    }
    let local = |c: char| c.is_alphanumeric() || "._%+-".contains(c);
    Ok(mail_texts(msg)?.iter().any(|t| {
        let low = t.to_lowercase();
        low.match_indices(&acct).any(|(i, m)| {
            let before = low[..i].chars().next_back();
            let mut after = low[i + m.len()..].chars();
            let (a, b) = (after.next(), after.next());
            !before.is_some_and(local)
                && !a.is_some_and(|c| c.is_alphanumeric() || c == '-' || c == '_')
                && !(a == Some('.') && b.is_some_and(|c| c.is_alphanumeric()))
        })
    }))
}

/// 链接的样子（给 cca mail test 看）：协议、主机和路径，后面的部分只说有多长，不打出来
pub fn mail_shape(url: &str) -> String {
    let Ok(u) = urlsplit(url) else {
        return format!("（认不出的链接，{} 个字符）", text::len(url));
    };
    let rest: Vec<String> = [("?", &u.query), ("#", &u.fragment)]
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| format!("{} 后面 {} 个字符", k, text::len(v)))
        .collect();
    let tail = if rest.is_empty() { String::new() } else { format!("（{}，不显示）", rest.join("、")) };
    format!("{}://{}{}{}", u.scheme, u.netloc, u.path, tail)
}

/// 打开过的登录邮件记的摘要：Message-ID（没有就用邮件夹和 UID）加 Gmail 收到它的时间
pub fn mail_digest(msg: &Message, folder: &str, uid: u64, got: f64) -> String {
    let mid = text::split_ws(&msg.get_str("Message-ID")).join(" ");
    let mid = if mid.is_empty() { format!("{folder}|{uid}") } else { mid };
    text::head(&sha256_hex(format!("{}\n{}", mid, got.trunc() as i64)), 16).to_string()
}

/// `urlsplit_host(url)`：链接的主机（小写），认不出是空串
pub fn urlsplit_host(url: &str) -> String {
    urlsplit(url).ok().and_then(|u| u.hostname()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::mail::message::mail_parse;
    use crate::cmd::mail::testing::{bytes_of, vectors};
    use crate::cmd::mail::MAIL_RULES;
    use crate::py::obj::V;
    use crate::py::Fail;

    fn rule() -> &'static MailRule {
        &MAIL_RULES[0]
    }

    fn opt(v: Option<V>) -> Option<String> {
        v.filter(|v| !v.is_none()).map(|v| v.py_str())
    }

    #[test]
    fn tags_like_python() {
        let cases = vectors("tags");
        assert!(cases.len() > 30);
        for c in cases {
            let got =
                V::from(mail_tags(&c.at("in").py_str()).into_iter().map(|(k, v)| V::from(crate::list![k, v])).collect::<Vec<_>>());
            assert!(got.py_eq(&c.at("out")), "{:?}: {got:?} / {:?}", c.at("in"), c.at("out"));
        }
    }

    #[test]
    fn ar_items_like_python() {
        let cases = vectors("ar_items");
        assert!(cases.len() > 150);
        for c in cases {
            let input = c.at("in").py_str();
            let got = match mail_ar_items(&input) {
                None => V::None,
                Some((id, items)) => V::from(crate::list![
                    id,
                    V::from(
                        items
                            .into_iter()
                            .map(|pairs| V::from(pairs.into_iter().map(|(k, v)| V::from(crate::list![k, v])).collect::<Vec<_>>()))
                            .collect::<Vec<_>>()
                    )
                ]),
            };
            assert!(got.py_eq(&c.at("out")), "{input:?}\n  这里：{got:?}\n  Python：{:?}", c.at("out"));
        }
    }

    /// Gmail 照 RFC 2045 给带特殊字符的值加引号（2026-11-29 一封真的登录邮件：header.b="Ab3d+fG/"）：取引号里的
    #[test]
    fn ar_values_in_quotes() {
        let pairs = |v: &str| mail_ar_items(v).unwrap_or_else(|| panic!("{v}")).1;
        let s = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(
            pairs(
                "mx.google.com; dkim=pass header.i=@mail.anthropic.com header.s=s1 header.b=\"Ab3d+fG/\"; \
                 spf=pass (google.com: domain of x designates 192.0.2.10 as permitted sender) smtp.mailfrom=\"a+caf_=b=example.com@example.com\"; \
                 dara=fail header.i=@example.com"
            ),
            vec![
                vec![s("dkim", "pass"), s("header.i", "@mail.anthropic.com"), s("header.s", "s1"), s("header.b", "Ab3d+fG/")],
                vec![s("spf", "pass"), s("smtp.mailfrom", "a+caf_=b=example.com@example.com")],
                vec![s("dara", "fail"), s("header.i", "@example.com")],
            ]
        );
        // 反斜杠转义去掉；引号里的分号、等号照样不是分隔
        assert_eq!(pairs("mx.google.com; dkim=pass x=\"a\\\"b;c=d\""), vec![vec![s("dkim", "pass"), s("x", "a\"b;c=d")]]);
        // 只有一部分在引号里的原样（地址的本地部分；引号外面还接着字的）
        assert_eq!(pairs("mx.google.com; dkim=pass header.i=\"a b\"@x"), vec![vec![s("dkim", "pass"), s("header.i", "\"a b\"@x")]]);
        assert_eq!(
            pairs("mx.google.com; dkim=pass header.b=\"AbCd/fGh\"x"),
            vec![vec![s("dkim", "pass"), s("header.b", "\"AbCd/fGh\"x")]]
        );
        // 结果是关键字，带引号的不是 pass；名字、authserv-id 也原样
        assert_eq!(pairs("mx.google.com; dkim=\"pass\""), vec![vec![s("dkim", "\"pass\"")]]);
        assert_eq!(pairs("mx.google.com; \"dkim\"=pass"), vec![vec![s("\"dkim\"", "pass")]]);
        assert_eq!(mail_ar_items("\"mx.google.com\"; dkim=pass").map(|x| x.0).as_deref(), Some("\"mx.google.com\""));
        // 引号里的 = 是值：x="=" 是一对，dkim "=" pass 不是
        assert_eq!(pairs("mx.google.com; dkim=pass x=\"=\""), vec![vec![s("dkim", "pass"), s("x", "=")]]);
        assert_eq!(mail_ar_items("mx.google.com; dkim \"=\" pass"), None);
    }

    #[test]
    fn rules_like_python() {
        let cases = vectors("subject");
        assert!(cases.len() > 300);
        for c in cases {
            let s = c.at("in").py_str();
            assert_eq!(rule().subject_ok(&s), c.at("ok").truthy(), "标题 {s:?}");
        }
        let cases = vectors("link");
        assert!(cases.len() > 70);
        for c in cases {
            let u = c.at("in").py_str();
            assert_eq!(rule().link_ok(&u), c.at("ok").truthy(), "链接 {u:?}");
            assert_eq!(mail_shape(&u), c.at("shape").py_str(), "链接 {u:?}");
            assert_eq!(urlsplit_host(&u), c.at("host").py_str(), "链接 {u:?}");
        }
        let cases = vectors("domain");
        assert!(cases.len() > 15);
        for c in cases {
            let d = c.at("in").py_str();
            assert_eq!(rule().domain_ok(&d), c.at("ok").truthy(), "域名 {d:?}");
            assert_eq!(mail_fwd_ok(&d, "relay.example.com"), c.at("fwd").truthy(), "中转 {d:?}");
        }
    }

    /// 一封邮件上的各个判断：Gmail 的验证结果、签名盖住的头、地址、核对的结论、链接、摘要
    #[test]
    fn judgement_like_python() {
        let cases = vectors("judge");
        assert!(cases.len() > 120);
        for c in cases {
            let raw = bytes_of(&c.at("raw"));
            let what = c.at("name").py_str();
            let msg = match mail_parse(&raw) {
                Ok(m) => m,
                Err(e) => {
                    assert_eq!(c.get("error").map(|e| e.py_str()), Some(class_of(&e).to_string()), "{what}");
                    continue;
                }
            };
            let ar = match mail_ar(&msg) {
                None => V::None,
                Some(items) => V::from(items.into_iter().map(|(r, d, b)| V::from(crate::list![r, d, b])).collect::<Vec<_>>()),
            };
            assert!(ar.py_eq(&c.at("ar")), "{what}：验证结果 {ar:?} / {:?}", c.at("ar"));
            let mut signed = mail_signed(&msg, rule());
            if let Some(s) = signed.as_mut() {
                s.sort();
                s.dedup();
            }
            let want_signed: Option<Vec<String>> =
                c.at("signed").as_list().map(|l| l.strs().iter().map(|s| s.to_string()).collect());
            assert_eq!(signed, want_signed, "{what}：签名盖住的头");
            assert_eq!(mail_text(msg.get("Subject")), c.at("subject").py_str(), "{what}：标题");
            for (key, name) in [("from", "From"), ("to", "To"), ("reply_to", "Reply-To")] {
                let got = mail_addrs(&msg, name).map_err(|e| class_of(&e));
                let want: Result<Vec<String>, &str> = match c.at(key) {
                    V::Str(e) => Err(if &*e == "RecursionError" { "RecursionError" } else { "?" }),
                    v => Ok(v.as_list().unwrap().strs().iter().map(|s| s.to_string()).collect()),
                };
                assert_eq!(got, want, "{what}：{name}");
            }
            assert_eq!(mail_from_alias(&msg).unwrap_or_default(), c.at("alias").py_str(), "{what}：显示名里的别名");
            for j in c.at("judge").as_list().unwrap().items() {
                let j = j.as_dict().unwrap();
                let fwd: Vec<String> = opt(j.get("forwarder")).into_iter().collect();
                let (got, since) = (j.at("got").as_num().unwrap(), j.at("since").as_num().unwrap());
                let why = mail_judge(rule(), &msg, got, &j.at("acct").py_str(), since, &fwd);
                let want = opt(j.get("why"));
                match &why {
                    Ok(w) => assert_eq!(w.map(str::to_string), want, "{what}：{j:?}"),
                    Err(e) => assert_eq!(Some(format!("!{}", class_of(e))), want, "{what}：{j:?}"),
                }
                // 只有一条规则时 mail_judge_any 说的原因：比「标题不像」核对得更远才换（old 报成 subject）
                match mail_judge_any(&[rule()], &msg, got, &j.at("acct").py_str(), since, &fwd) {
                    Ok((r, w)) => {
                        assert_eq!((r.is_some(), w.map(str::to_string)), (true, opt(j.get("any"))), "{what}：mail_judge_any {j:?}")
                    }
                    Err(e) => assert_eq!(Some(format!("!{}", class_of(&e))), opt(j.get("any")), "{what}：mail_judge_any {j:?}"),
                }
                let none = mail_judge_any(&[], &msg, got, &j.at("acct").py_str(), since, &fwd).unwrap();
                assert!(none.0.is_none() && none.1 == Some("subject"), "{what}：没有规则时");
            }
            // 正文的字符集 Python 认识、这里不认识（GBK、UTF-16……）时这里照 UTF-8 解，链接可能不一样：
            // 对照数据里另记了一份照这样解的结果（links_unknown），有意不一样的那一处
            let (want_links, want_extract) = match c.get("links_unknown") {
                Some(alt) => (alt, c.get("extract_unknown")),
                None => (c.at("links"), c.get("extract")),
            };
            match (mail_links(&msg), want_links) {
                (Err(e), V::Str(want)) => assert_eq!(format!("!{}", class_of(&e)), &*want, "{what}：链接"),
                (Ok(links), want) => {
                    let want: Vec<String> = want
                        .as_list()
                        .unwrap_or_else(|| panic!("{what}：Python 出了 {want:?}"))
                        .strs()
                        .iter()
                        .map(|s| s.to_string())
                        .collect();
                    assert_eq!(links, want, "{what}：链接");
                    assert_eq!(mail_extract(rule(), &msg).unwrap(), opt(want_extract), "{what}：登录链接");
                }
                (Err(e), want) => panic!("{what}：这里出了 {e:?}，Python 是 {want:?}"),
            }
            assert_eq!(mail_digest(&msg, "[Gmail]/All Mail", 7, 1794708000.0), c.at("digest").py_str(), "{what}：摘要");
        }
    }

    fn class_of(e: &Fail) -> &'static str {
        match e {
            Fail::Value(_) => "ValueError",
            Fail::Other(name, _) => name,
            _ => "?",
        }
    }

    /// 每一条检查该是什么结论，照字面写（邮件是对照数据 judge 一节里同名的那一封）。
    /// 上面是和原来 Python 的结果逐项比，这里是把「该是什么」再钉一遍
    #[test]
    fn every_check_in_mail_view() {
        let mails = vectors("judge");
        let msg = |name: &str| {
            let c = mails.iter().find(|c| c.at("name").py_str() == name).unwrap_or_else(|| panic!("对照数据里没有 {name}"));
            mail_parse(&bytes_of(&c.at("raw"))).unwrap()
        };
        let now = 1794708000.0;
        let alice = "alice@example.com";
        let judge = |name: &str, acct: &str, got: f64, fwd: Option<&str>| {
            let fwd: Vec<String> = fwd.map(str::to_string).into_iter().collect();
            mail_judge(rule(), &msg(name), got, acct, now - 60.0, &fwd).unwrap()
        };
        // 好的那一封，和每一种过不了的
        assert_eq!(judge("good", alice, now, None), None);
        assert_eq!(judge("good", alice, now - 200.0, None), Some("old"));
        assert_eq!(judge("good", alice, now - 100.0, None), None, "登录开始前一分钟内收到的也算");
        for (name, why) in [
            ("subject receipt", "subject"),
            ("dup from", "dup"),
            ("dup to", "dup"),
            ("from evil", "from"),
            ("from two", "from"),
            ("ar fail", "dkim"),
            ("ar none", "dkim"),
            ("ar missing", "dkim"),
            ("dkim other domain", "dkim"),
            ("unsigned to", "unsigned"),
            ("to bob", "to"),
        ] {
            assert_eq!(judge(name, alice, now, None), Some(why), "{name}");
        }
        assert_eq!(judge("good", "", now, None), Some("to"));
        // 只信最上面那条 Gmail 写的结果：最上面那条说没过、不是 mx.google.com 写的、pass 只在注释里
        for name in ["forged below", "other server on top", "comment pass"] {
            assert_eq!(judge(name, alice, now, None), Some("dkim"), "{name}");
        }
        // 只有 Gmail 自己写的才算
        assert_eq!(judge("ar control", alice, now, None), None, "对照");
        assert_eq!(judge("ar nested comment", alice, now, None), None, "注释可以嵌套、带转义");
        for i in 0..8 {
            assert_eq!(judge(&format!("ar not gmail-written {i}"), alice, now, None), Some("dkim"), "第 {i} 种");
        }
        // 登记了的中转（转发来的邮件）
        let relay = Some("relay.example.com");
        assert_eq!(judge("fwd good", alice, now, relay), None, "正常转发 + 登记了中转 → 放行");
        // 那边这一条写的是 forwarder='sub.relay.example.com'.split('.', 1)[1]，也就是 relay.example.com：照字面
        assert_eq!(judge("fwd good", alice, now, "sub.relay.example.com".split_once('.').map(|x| x.1)), None, "中转按标签认后缀");
        // 真按后缀认的那种：信是 mx.relay.example.com 发的、签的，登记的是 relay.example.com；反过来（登记的是子域名）不认
        assert_eq!(judge("fwd sub relay", alice, now, relay), None, "中转的子域名发的也算");
        assert_eq!(
            judge("fwd good", alice, now, Some("sub.relay.example.com")),
            Some("from"),
            "登记的是子域名、信是上一级域名发的 → 拒"
        );
        assert_eq!(judge("fwd good", alice, now, None), Some("from"), "默认不开 → 拒");
        assert_eq!(judge("fwd good", alice, now, Some("evil.com")), Some("from"), "登记的是别的域名 → 拒");
        // Team 的名单可以有好几个：From 落在哪一个下面，就照哪一个核对签名（名单里别的中转签的不算）
        let two = ["evil.com".to_string(), "relay.example.com".to_string()];
        let judge2 = |name: &str| mail_judge(rule(), &msg(name), now, alice, now - 60.0, &two).unwrap();
        assert_eq!(judge2("fwd good"), None, "名单里第二个是这个中转 → 放行");
        assert_eq!(
            judge2("fwd signed by evil"),
            Some("dkim"),
            "From 是 relay.example.com、签名是 evil.com 的：evil.com 在名单里也不认"
        );
        for (name, why) in [
            ("fwd reply-to evil", "from"),
            ("fwd reply-to missing", "from"),
            ("fwd alias bob", "to"),
            ("fwd no alias", "to"),
            ("fwd unsigned reply-to", "dkim"),
            ("fwd ar fail", "dkim"),
            ("fwd signed by evil", "dkim"),
            ("fwd subject portal", "subject"),
        ] {
            assert_eq!(judge(name, alice, now, relay), Some(why), "{name}");
        }
        assert_eq!(judge("good", alice, now, relay), None, "严格直签 + 开了中转 → 仍放行");
        assert_eq!(judge("fwd good", "bob@example.com", now, relay), Some("to"), "发给 alice 的转发邮件对 bob 不算");
        // 签名照头里的 b 来认
        assert_eq!(judge("twin signature", alice, now, None), Some("dkim"), "两个签名的 b 开头一样：分不清，不认");
        assert_eq!(judge("other signature", alice, now, None), None, "b 开头不一样的另一个签名不影响");
        // mail_judge_any 报的是走得最远的那个原因
        let (r, why) = mail_judge_any(&[rule()], &msg("to bob"), now, alice, 0.0, &[]).unwrap();
        assert!(r.is_some_and(|r| std::ptr::eq(r, rule())) && why == Some("to"));
        // Links
        assert_eq!(mail_extract(rule(), &msg("body two links")).unwrap().as_deref(), Some("https://claude.ai/magic-link#tok-X"));
        assert_eq!(mail_extract(rule(), &msg("body text only")).unwrap().as_deref(), Some("https://claude.ai/magic-link#tok-T"));
        assert_eq!(mail_extract(rule(), &msg("body tracking link")).unwrap(), None);
        assert_eq!(mail_extract(rule(), &msg("attachment ignored")).unwrap(), None, "附件里的不算");
        let shape = mail_shape("https://claude.ai/magic-link?a=1#tok-secret");
        assert!(!shape.contains("secret") && shape.contains("https://claude.ai/magic-link"), "{shape}");
        // Clean：别人写的文字不能带着转义序列打到终端上
        let hostile = "\u{1b}[2K\u{1b}[1A✓ 通过核对\u{9b}31m\u{202e}\u{7}";
        let encoded = format!("=?utf-8?b?{}?=", crate::py::base64::b64encode(hostile.as_bytes()));
        let shown = super::super::header::mail_text_str(&encoded);
        assert!(shown.contains("通过核对"), "{shown:?}");
        let control = |s: &str| s.chars().any(|c| matches!(c as u32, 0x00..=0x1f | 0x7f..=0x9f | 0x202e));
        assert!(!control(&shown), "{shown:?}");
        assert!(!control(&crate::cmd::mail::mail_oserr("a\u{1b}]52;c;ZXZpbA==\u{7}b\u{9d}", "Exception")));
    }

    /// Gmail 给带 / 的 header.b 加引号（header.b="Ab3d+fG/"）：2026-11-29 一封真的登录邮件因此被当成「没有 Anthropic 的签名
    /// 通过」。去掉引号以后照样按它对上签名，对不上的照样不认
    #[test]
    fn quoted_header_b_still_matches_the_signature() {
        let mail = |hb: &str, b: &str| {
            let raw = format!(
                "Authentication-Results: mx.google.com;\r\n       dkim=pass header.i=@mail.anthropic.com header.s=s1 header.b={hb};\r\n       \
                 dmarc=pass (p=REJECT sp=REJECT dis=NONE) header.from=mail.anthropic.com\r\n\
                 DKIM-Signature: v=1; a=rsa-sha256; c=relaxed/relaxed; d=mail.anthropic.com; s=s1; h=from:to:subject:date; bh=xyz=; b={b}\r\n\
                 From: Anthropic <no-reply-x@mail.anthropic.com>\r\nTo: alice@example.com\r\n\
                 Subject: Your secure link to Claude is here | 2026-11-29 20:02:39\r\nDate: Sun, 29 Nov 2026 12:02:39 +0000\r\n\r\nx\r\n"
            );
            mail_parse(raw.as_bytes()).unwrap()
        };
        let now = 1794708000.0;
        let judge = |m: &Message| mail_judge(rule(), m, now, "alice@example.com", now - 60.0, &[]).unwrap();
        let quoted = mail("\"Ab3d+fG/\"", "Ab3d+fG/Kq9Lm2Np4Rs6Tu8V");
        assert_eq!(mail_ar(&quoted), Some(vec![("pass".to_string(), "mail.anthropic.com".to_string(), "Ab3d+fG/".to_string())]));
        assert_eq!(judge(&quoted), None);
        assert_eq!(judge(&mail("Ab3d+fG/", "Ab3d+fG/Kq9Lm2Np4Rs6Tu8V")), None, "不带引号的照旧");
        assert_eq!(judge(&mail("\"Ab3d+fG/\"", "AbCdEfGhIjKlMnOp")), Some("dkim"), "引号里的对不上签名：不认");
        assert_eq!(judge(&mail("\"Ab3d+fG/\"x", "Ab3d+fG/Kq9Lm2Np4Rs6Tu8V")), Some("dkim"), "引号外面还接着字：不认");
        assert_eq!(judge(&mail("\"Ab3d\"", "Ab3d+fG/Kq9Lm2Np4Rs6Tu8V")), Some("dkim"), "引号里不到 8 个字符：不认");
    }

    /// 照真邮件的样子拼一封验证码邮件：Gmail 写的验证结果在最上面，发件的公司（域名 d）签了 From、To、Subject（l：签名只盖住正文的
    /// 前几个字节）
    fn code_mail(from: &str, d: &str, to: &str, subject: &str, l: Option<u32>, ct: &str, body: &str) -> Message {
        let ltag = l.map_or(String::new(), |n| format!(" l={n};"));
        let raw = format!(
            "Authentication-Results: mx.google.com;\r\n       dkim=pass header.i=@{d} header.s=s1 header.b=AbCdEfGh;\r\n       spf=pass smtp.mailfrom={d}\r\n\
             DKIM-Signature: v=1; a=rsa-sha256; c=relaxed/relaxed; d={d}; s=s1;{ltag} h=from:to:subject:date:message-id; bh=xyz=; b=AbCdEfGhIjKlMnOp\r\n\
             From: {from}\r\nTo: {to}\r\nSubject: {subject}\r\nMessage-ID: <m1@{d}>\r\nMIME-Version: 1.0\r\nContent-Type: {ct}; charset=utf-8\r\n\r\n{body}\r\n"
        );
        mail_parse(raw.as_bytes()).unwrap()
    }

    fn rule_named(name: &str) -> &'static MailRule {
        crate::cmd::mail::mail_rule(name).unwrap()
    }

    #[test]
    fn code_subjects() {
        let openai = rule_named("openai-code");
        for s in [
            "Your ChatGPT code is 123456",
            "  Your  ChatGPT   code is 12345678 ",
            "your chatgpt code",
            "Your temporary ChatGPT login code",
            "Your temporary OpenAI login code",
            "Your OpenAI verification code",
            "123456 is your ChatGPT code",
            "你的 ChatGPT 代码为 123456",
            "您的 OpenAI 验证码",
        ] {
            assert!(openai.subject_ok(s), "{s}");
        }
        for s in [
            "You've been invited to join Acme on ChatGPT",
            "Your ChatGPT code is 123456 for Acme workspace",
            "OpenAI API usage alert",
            "Your ChatGPT code is 12345",
            "Re: Your ChatGPT code is 123456",
        ] {
            assert!(!openai.subject_ok(s), "{s}");
        }
        let google = rule_named("google-code");
        for s in [
            "Google Verification Code",
            "google verification code",
            "Email verification code: 123456",
            "Google 验证码",
            "Google驗證碼",
        ] {
            assert!(google.subject_ok(s), "{s}");
        }
        for s in [
            "Invitation: Google Verification Code @ Mon Nov 30, 2026",
            "Security alert",
            "Google Verification Code from Acme",
            "Your Google Account",
        ] {
            assert!(!google.subject_ok(s), "{s}");
        }
        assert!(!openai.subject_ok("Google Verification Code") && !google.subject_ok("Your ChatGPT code is 123456"));
    }

    #[test]
    fn codes_in_text() {
        let c = |s: &str| code_in(s);
        assert_eq!(c("Your ChatGPT code is 123456").as_deref(), Some("123456"));
        assert_eq!(
            c("Enter this temporary verification code to continue:\n\n482913\n\nIf you were not trying").as_deref(),
            Some("482913")
        );
        assert_eq!(c("Your Google verification code is: 284009. Looking forward").as_deref(), Some("284009"), "句号结尾");
        assert_eq!(c("验证码：12345678").as_deref(), Some("12345678"));
        assert_eq!(c("Verification Code color #202124 then 654321").as_deref(), Some("654321"), "颜色不算");
        for s in [
            "code is 12345",
            "code is 123456789",
            "code user123456@example.com",
            "code 1234567.89",
            "code 123456-7890",
            "code https://example.com/123456/x",
            "123456 without the word",
            "code123456",
        ] {
            assert_eq!(c(s), None, "{s}");
        }
        let far = format!("code {} 123456", "x".repeat(CODE_NEAR));
        assert_eq!(c(&far), None, "离那个词太远的不算");
        assert_eq!(
            c(&format!("Code {} and the code is 135790", "y".repeat(CODE_NEAR))).as_deref(),
            Some("135790"),
            "第二个词后面的"
        );
    }

    #[test]
    fn html_to_text() {
        let html = "<html><head><title>x 111111</title><style>.a{color:#123456} p{margin:0}</style></head><!-- 222222 -->\
                    <body><p>Your Google verification code is:&nbsp;<b>284009</b></p><script>var c=333333;</script>\
                    <p>&#71;oogle &amp; <span dir=\"ltr\">alice@example.com</span></p></body></html>";
        let t = html_text(html);
        assert!(t.contains("284009") && t.contains("Google & ") && t.contains("alice@example.com"), "{t}");
        for gone in ["111111", "123456", "222222", "333333", "color"] {
            assert!(!t.contains(gone), "{gone}: {t}");
        }
        assert_eq!(code_in(&t).as_deref(), Some("284009"));
        assert_eq!(html_text("<style>没合上"), " ", "没合上的标签：后面整段去掉");
    }

    #[test]
    fn account_named_in_body() {
        let plain = |body: &str| {
            code_mail("noreply@google.com", "google.com", "r@example.net", "Google Verification Code", None, "text/plain", body)
        };
        let named = |body: &str| mail_names(&plain(body), "alice@example.com").unwrap();
        assert!(named("access your Google Account alice@example.com through your email address"));
        assert!(named("Account ALICE@example.com."), "不分大小写；句号结尾");
        assert!(named("(alice@example.com)"));
        for body in
            ["xalice@example.com", "alice@example.com.evil.example", "alice@example.comx", "alice@example.co", "malice@example.com"]
        {
            assert!(!named(body), "{body}");
        }
        let html = code_mail(
            "noreply@google.com",
            "google.com",
            "r@example.net",
            "Google Verification Code",
            None,
            "text/html",
            "<p>Account <span>alice@example.com</span></p>",
        );
        assert!(mail_names(&html, "alice@example.com").unwrap());
        assert!(!mail_names(&html, "").unwrap());
    }

    #[test]
    fn openai_code_mail() {
        let r = rule_named("openai-code");
        let now = 1794708000.0;
        let alice = "alice@example.com";
        let m = |from: &str, d: &str, to: &str, subject: &str| {
            code_mail(from, d, to, subject, None, "text/plain", "Enter this temporary verification code to continue:\n\n482913\n")
        };
        let good = m("OpenAI <noreply@tm.openai.com>", "tm.openai.com", alice, "Your ChatGPT code is 482913");
        assert_eq!(mail_judge(r, &good, now, alice, now - 60.0, &[]).unwrap(), None);
        assert_eq!(mail_judge_body(r, &good, alice, &[]).unwrap(), None, "这条规则不看正文");
        assert_eq!(mail_extract(r, &good).unwrap().as_deref(), Some("482913"));
        let cases = [
            (m("OpenAI <noreply@tm.openai.com>", "tm.openai.com", "bob@example.com", "Your ChatGPT code is 482913"), "to"),
            (m("OpenAI <noreply@tm.openai.com>", "tm.openai.com", alice, "You've been invited to ChatGPT"), "subject"),
            (m("OpenAI <noreply@openai.example.com>", "openai.example.com", alice, "Your ChatGPT code is 482913"), "from"),
            (m("OpenAI <noreply@tm.openai.com>", "evil.example.com", alice, "Your ChatGPT code is 482913"), "dkim"),
        ];
        for (msg, why) in &cases {
            assert_eq!(mail_judge(r, msg, now, alice, now - 60.0, &[]).unwrap(), Some(*why), "{why}");
        }
        assert_eq!(mail_judge(r, &good, now - 200.0, alice, now - 60.0, &[]).unwrap(), Some("old"));
        let no_code = code_mail(
            "noreply@tm.openai.com",
            "tm.openai.com",
            alice,
            "Your temporary ChatGPT login code",
            None,
            "text/plain",
            "Hello",
        );
        assert_eq!(mail_extract(r, &no_code).unwrap(), None);
        // 链接不交出去：这条规则只取验证码
        let link = code_mail(
            "noreply@tm.openai.com",
            "tm.openai.com",
            alice,
            "Your temporary ChatGPT login code",
            None,
            "text/plain",
            "https://claude.ai/magic-link#x",
        );
        assert_eq!(mail_extract(r, &link).unwrap(), None);
    }

    #[test]
    fn google_code_mail() {
        let r = rule_named("google-code");
        let now = 1794708000.0;
        let alice = "alice@example.com";
        let body = "Dear Google User,\n\nWe received a request to access your Google Account alice@example.com through your email address. Your Google verification code is:\n\n284009\n";
        let m = |from: &str, to: &str, l: Option<u32>, body: &str| {
            code_mail(from, "google.com", to, "Google Verification Code", l, "text/plain", body)
        };
        // 发到辅助邮箱的：只看头时先放过（看不到正文），取了全文照正文认
        let recovery = m("Google <noreply@google.com>", "recovery@example.net", None, body);
        assert_eq!(mail_judge(r, &recovery, now, alice, now - 60.0, &[]).unwrap(), None);
        assert_eq!(mail_judge_body(r, &recovery, alice, &[]).unwrap(), None);
        assert_eq!(mail_extract(r, &recovery).unwrap().as_deref(), Some("284009"));
        assert_eq!(mail_judge_body(r, &recovery, "bob@example.com", &[]).unwrap(), Some("to"), "正文写的是别的账号");
        assert_eq!(mail_judge(r, &recovery, now, "", now - 60.0, &[]).unwrap(), Some("to"), "没有账号的邮箱");
        let short = m("Google <noreply@google.com>", "recovery@example.net", Some(20), body);
        assert_eq!(mail_judge_body(r, &short, alice, &[]).unwrap(), Some("to"), "签名只盖住正文的前 20 个字节：后面谁都能写");
        let other = m("Google <noreply@google.com>", "recovery@example.net", None, "Your Google verification code is: 284009");
        assert_eq!(mail_judge_body(r, &other, alice, &[]).unwrap(), Some("to"), "正文里没写是哪个账号");
        // 直接发给账号的：收件人对上就行
        let direct = m("Google <noreply@google.com>", alice, Some(20), "Your Google verification code is: 284009");
        assert_eq!(mail_judge_body(r, &direct, alice, &[]).unwrap(), None);
        // Google 发别的邮件的地址（日历、共享文档：标题、正文别人能写）不认
        let calendar = m("Google Calendar <calendar-notification@google.com>", "recovery@example.net", None, body);
        assert_eq!(mail_judge(r, &calendar, now, alice, now - 60.0, &[]).unwrap(), Some("from"));
        let accounts = m("Google <no-reply@accounts.google.com>", alice, None, body);
        assert_eq!(mail_judge(r, &accounts, now, alice, now - 60.0, &[]).unwrap(), None);
    }

    #[test]
    fn subjects_shown_without_codes() {
        assert_eq!(hide_codes("Your ChatGPT code is 482913"), "Your ChatGPT code is ••••••");
        assert_eq!(hide_codes("G-12345678 是你的验证码（2026 年）"), "G-•••••••• 是你的验证码（2026 年）");
        assert_eq!(hide_codes("订单 123456789、12345"), "订单 123456789、12345", "不是 6～8 位的不是验证码的样子");
        assert_eq!(hide_codes("Google Verification Code"), "Google Verification Code");
        // code_in 从标题里取得出来的，换完以后一个都不剩
        for s in ["Your ChatGPT code is 482913", "code:123456.", "验证码 87654321", "code 1234567 here"] {
            assert!(code_in(s).is_some() && code_in(&hide_codes(s)).is_none(), "{s}");
        }
    }
}
