//! Team 的管理员给各个账号定的 CCA-Chromium 配置（Team 的 `config.browser_configs`，docs/dev/browser.md「配置的同步」）：补齐、下发、改。
//! 一份配置是什么样、设备上什么时候换上在 `cmd/browser/config.rs`；加密下发走 Team 的配置本来就有的那条路（`build_doc`，每台设备一份、拿它的密钥
//! 加密），网关和同步服务器都看不到。

use super::commercial::{doc_browser_profiles, match_team_account};
use super::plans::{badge, Paint};
use super::{admin, fail};
use crate::cmd::browser::config::{self as conf, Hardware};
use crate::cmd::browser::record_of;
use crate::core::model::{acct_id, parse_key};
use crate::core::team::{forget_grants, Team};
use crate::core::tool::{tools, Tool};
use crate::out;
use crate::py::base64::{b64decode, b64encode};
use crate::py::fs::load_quiet;
use crate::py::obj::{Dict, V};
use crate::py::time::strftime_local;
use crate::py::uni::width;
use crate::py::{json, path, zlib, R};

/// Team 的 config 和每台设备的配置里的键
pub const KEY: &str = "browser_configs";

/// 一台设备的配置的明文最多多少字节：留出信封、补齐的余量（服务器的上限 doc.rs 的 DOC_MAX 是 base64 以后的 128 KB）
const DOC_PLAIN_MAX: usize = 94 * 1024;
/// 装不下时把浏览器的这几样压在一起带，放在这个键里：JSON、zlib 压过、base64（`fit`、`unpack`）
const PACKED: &str = "browser_packed";
/// 压在一起的是哪几样：都是 4.1.0 才有的，稳定版的 cca 本来就不认，换个样子带不影响它
const PACK_KEYS: [&str; 3] = ["browser_profiles", "browser_keys", KEY];
/// 拆开以后最多多大（一万个账号也到不了）
const UNPACKED_MAX: usize = 8 << 20;

/// 这个账号的那一项（config、设备的配置里是同一个样子）
pub fn get(d: &Dict, tool: &str, email: &str) -> Option<Dict> {
    d.dict(KEY)?.dict(tool)?.dict(email)
}

fn put(config: &Dict, tool: &str, email: &str, entry: Dict) {
    let all = config.dict(KEY).unwrap_or_default();
    let rows = all.dict(tool).unwrap_or_default();
    rows.set(email, entry);
    all.set(tool, rows);
    config.set(KEY, all);
}

/// 只留 Team 里还有的账号的（去掉账号时一起去掉：以后再加回来是新的一份）。移出槽位的留着：再启用时还是原来那一份
pub fn prune(config: &Dict) {
    let Some(all) = config.dict(KEY) else { return };
    let accounts = config.dict("accounts").unwrap_or_default();
    let next = Dict::new();
    for tool in tools().iter() {
        let (Some(rows), Some(have)) = (all.dict(tool.name), accounts.dict(tool.name)) else { continue };
        let kept = Dict::new();
        for (e, v) in rows.items() {
            if have.has(&e) && conf::entry_ok(&v) {
                kept.set(&*e, v);
            }
        }
        if !kept.is_empty() {
            next.set(tool.name, kept);
        }
    }
    if next.is_empty() {
        config.pop(KEY);
    } else {
        config.set(KEY, next);
    }
}

/// 这台设备上这个账号的目录（不在这台设备的账号表里的也给得出：照邮箱算）
pub fn account_dir(tool: &Tool, email: &str) -> String {
    let key = key_of(tool, email).unwrap_or_else(|| email.to_string());
    path::join_all(&[&tool.sroot, "accounts", &acct_id(&key, tool)])
}

/// 这台设备正在用的那一份指纹（浏览器打开过、备份过才有）
fn local_fp(tool: &str, email: &str) -> Option<Dict> {
    let tool = tools().iter().find(|x| x.name == tool)?;
    record_of(&account_dir(tool, email))?.dict("fingerprint")
}

/// 给在槽位里、还没有配置的账号各定一份，返回补了几份：管理员这台 Mac 已经在用的就发它的（管理员自己的不变，别的设备跟着它），没用过的新抽一份。
/// 发布前都调（admin.rs 里和 ensure_device_seats 在一起）：定下来就存进 admin.json，以后不再变
pub fn ensure(t: &Team, a: &Dict) -> usize {
    let config = a.dict("config").unwrap_or_default();
    let mut made = 0;
    for (tool, email) in doc_browser_profiles(&config) {
        if get(&config, tool, &email).is_some_and(|e| conf::entry_ok(&V::Dict(e))) {
            continue;
        }
        let mine = local_fp(tool, &email).and_then(|fp| conf::entry(None, &fp, &t.device));
        let Some(entry) = mine.clone().or_else(|| conf::entry(None, &conf::fresh(None, None).ok()?, &t.device)) else { continue };
        put(&config, tool, &email, entry);
        if let Some(mine) = mine {
            follow(t, tool, &email, &mine);
        }
        made += 1;
    }
    if made > 0 {
        a.set("config", config);
    }
    made
}

/// 定给 Team 的就是这台正在用的那一份：这台也记成跟着 Team 的（记不下来不要紧：样子一样，下次打开时会补上）
fn follow(t: &Team, tool: &str, email: &str, entry: &Dict) {
    if let Some(tool) = tools().iter().find(|x| x.name == tool) {
        let _ = conf::follow(&account_dir(tool, email), &t.id, &t.name, entry);
    }
}

/// 在这台上换了一版：这台跟着 Team、浏览器没开着的当场换上（没换成不要紧：下次打开时照样换上）
fn adopt(t: &Team, tool: &str, email: &str, entry: &Dict) {
    if let Some(tool) = tools().iter().find(|x| x.name == tool) {
        let _ = conf::adopt(&account_dir(tool, email), &t.id, &t.name, entry);
    }
}

/// 有没有还没定配置的槽位（管理员的 App 打开 Team 那一节时补发一次：admin.rs 的 cmd_team_devices）
pub fn missing(config: &Dict) -> bool {
    doc_browser_profiles(config).iter().any(|(x, e)| get(config, x, e).is_none())
}

/// 一台设备的配置里只带它拿到的、在槽位里的账号的
pub fn inject(config: &Dict, profiles: &[(&'static str, String)], granted: &Dict, doc: &Dict) {
    let out = Dict::new();
    for tool in tools().iter() {
        let Some(have) = granted.dict(tool.name) else { continue };
        let rows = Dict::new();
        for (_, e) in profiles.iter().filter(|(x, e)| *x == tool.name && have.has(e)) {
            if let Some(entry) = get(config, tool.name, e).filter(|d| conf::entry_ok(&V::Dict(d.clone()))) {
                rows.set(e.as_str(), entry);
            }
        }
        if !rows.is_empty() {
            out.set(tool.name, rows);
        }
    }
    if !out.is_empty() {
        doc.set(KEY, out);
    }
}

fn text(d: &Dict) -> String {
    json::dumps(&V::Dict(d.clone()), json::Fmt::new().utf8().compact())
}

/// 封起来以前（doc.rs 的 envelope_seal）：装得下的原样；装不下时把浏览器的那几样压在一起带，设备收到后先拆开（`unpack`）。压了还装不下的
/// （几百个账号的浏览器都在一台设备上）从后往前少带几份配置：那几个账号在这台设备上用它自己的，不能因为它整份发不出去
pub fn fit(doc: &Dict) -> Dict {
    let fits = |d: &Dict| text(d).len() <= DOC_PLAIN_MAX;
    let (rest, packed) = (doc.copy(), Dict::new());
    if fits(doc) {
        return rest;
    }
    for k in PACK_KEYS {
        if let Some(v) = rest.pop(k) {
            packed.set(k, v);
        }
    }
    let configs: Vec<(String, String, V)> = packed
        .dict(KEY)
        .iter()
        .flat_map(|all| all.items())
        .filter_map(|(tool, rows)| Some((tool, rows.as_dict()?)))
        .flat_map(|(tool, rows)| rows.items().into_iter().map(move |(e, v)| (tool.to_string(), e.to_string(), v)))
        .collect();
    // 带前 n 份配置的那一份
    let with = |n: usize| {
        let (out, p, some) = (rest.copy(), packed.copy(), Dict::new());
        for (tool, e, v) in configs.iter().take(n) {
            let rows = some.dict(tool).unwrap_or_default();
            rows.set(e.as_str(), v.clone());
            some.set(tool.as_str(), rows);
        }
        p.pop(KEY);
        if !some.is_empty() {
            p.set(KEY, some);
        }
        if !p.is_empty() {
            out.set(PACKED, b64encode(&zlib::compress(text(&p).as_bytes(), 9)));
        }
        out
    };
    let whole = with(configs.len());
    if fits(&whole) {
        return whole;
    }
    let (mut ok, mut over) = (0, configs.len()); // 一份都不带也装不下的照样交出去：封的时候会说太大了
    while ok + 1 < over {
        let mid = (ok + over) / 2;
        if fits(&with(mid)) {
            ok = mid;
        } else {
            over = mid;
        }
    }
    with(ok)
}

/// 设备收到以后（doc.rs 的 envelope_open）：压在一起带的那几样放回原来的键，存下来的、别处读的都是原来的样子。拆不开的（以后换了压法）
/// 就当没带：别的照样用
pub fn unpack(doc: &Dict) {
    let Some(raw) = doc.str(PACKED).and_then(|s| b64decode(&s, true).ok()) else { return };
    let Some((plain, false)) = zlib::decompress_limited(&raw, UNPACKED_MAX) else { return };
    let Some(d) = std::str::from_utf8(&plain).ok().and_then(|s| json::loads(s).ok()).and_then(|v| v.as_dict()) else { return };
    doc.pop(PACKED);
    for k in PACK_KEYS {
        if let Some(v) = d.pop(k).filter(|_| !doc.has(k)) {
            doc.set(k, v);
        }
    }
}

/// 设备上收到的样子对不对（doc.rs 的 doc_problems）
pub fn problems(doc: &Dict) -> Option<String> {
    let v = doc.get(KEY)?;
    let ok = v.as_dict().is_some_and(|m| {
        m.values().iter().all(|rows| {
            rows.as_dict().is_some_and(|rows| {
                rows.len() <= 10_000
                    && rows.items().iter().all(|(e, entry)| super::commercial::email_norm_ok(e) && conf::entry_ok(entry))
            })
        })
    });
    (!ok).then(|| "browser_configs 不对".into())
}

/// 这个账号在这台设备的账号表里的键
fn key_of(tool: &Tool, email: &str) -> Option<String> {
    let table = load_quiet(&tool.table)?.as_dict()?;
    table.keys().into_iter().find(|k| parse_key(k).1.to_lowercase() == email).map(|k| k.to_string())
}

/// `py team-browser-config Team list|set 账号|new 账号 [机型的编号 [系统]]|pick 账号 机型|- 系统|- [--color] | models`（`cca team browser-config`）：
/// - `list`：给人看的几行：一个账号一行，硬件、第几版、谁在什么时候定的
/// - `set`：换成这台 Mac 正在用的；`new`：重新生成一份（可以指定机型、系统）；`pick`：在现在那一份上换机型、系统，种子这些不动
///   （`cca browser config set` 用的）。`new`、`pick` 以后这台跟着 Team、浏览器没开着的当场换上，别的设备下次打开时换上。
///   stdout：Team 的名字、工具、邮箱、第几版、硬件、存上了几台设备的配置（没变的是 -）
/// - `models`：能选的机型，一行一个：编号、名字
pub fn cmd_team_browser_config(args: &[String]) -> R<()> {
    const USE: &str = "用法: cca team browser-config Team [list | set 账号 | new 账号 [机型 [系统]]]";
    let paint = Paint::of(args.iter().any(|a| a == "--color"));
    let args: Vec<&str> = args.iter().map(String::as_str).filter(|a| *a != "--color").collect();
    if args == ["models"] {
        for d in conf::tiers() {
            out!("{}\t{}", d.at("id").py_str(), d.str("label").unwrap_or_default());
        }
        return Ok(());
    }
    let given = |s: &'_ &'_ str| Some(s.to_string()).filter(|s| !matches!(s.as_str(), "" | "-"));
    let (sel, verb, who, tier, os) = match args.as_slice() {
        [s] | [s, "list"] => (*s, "list", "", None, None),
        [s, "set", who] => (*s, "set", *who, None, None),
        [s, "new", who] => (*s, "new", *who, None, None),
        [s, "new", who, tier] => (*s, "new", *who, given(tier), None),
        [s, v @ ("new" | "pick"), who, tier, os] => (*s, *v, *who, given(tier), given(os)),
        _ => return fail("usage", USE),
    };
    let (t, a, _lk) = admin::open_admin_for_team(sel)?;
    let config = a.dict("config").unwrap_or_default();
    let models = conf::models();
    // 用真实硬件的（过验证）每台 Mac 是它自己的：不说这台的
    let line = |entry: &Dict| {
        entry.dict("fp").and_then(|p| conf::unpack(&p)).map_or("-".to_string(), |fp| match Hardware::of(&fp, &models) {
            h if h.host => format!("{}（过验证：每台 Mac 用自己的）", conf::HOST_MODEL),
            h => h.line(),
        })
    };
    if verb == "list" {
        let id = &t.id[..8];
        let rows = doc_browser_profiles(&config);
        out!("「{}」{}：给账号定的浏览器配置", t.name, badge(&super::commercial::plan_id_of(&t, &config), paint));
        if rows.is_empty() {
            out!("  还没有给账号启用独立浏览器：cca team browser-profile {id} add 账号");
            return Ok(());
        }
        let wide = rows.iter().map(|(_, e)| width(e)).max().unwrap_or(0);
        for (tool, email) in &rows {
            let label = tools().iter().find(|x| x.name == *tool).map_or("", |x| x.label);
            let pad = " ".repeat(wide.saturating_sub(width(email)));
            let what = match get(&config, tool, email) {
                Some(e) => {
                    let when = e.get("at").and_then(|n| n.as_int()).map(|n| strftime_local("%m-%d %H:%M", n as f64));
                    let by = e.str("by").filter(|s| !s.is_empty()).map_or(String::new(), |s| format!("「{s}」"));
                    let note =
                        format!("第 {} 版，{}{by}定的", e.at("rev").py_str(), when.map_or(String::new(), |w| format!("{w} ")));
                    format!("{}  {}", line(&e), paint.dim(&note))
                }
                None => paint.dim("还没定：下次发布 Team 的配置时自动定下"),
            };
            out!("  {label:<8} {email}{pad}  {what}");
        }
        out!("拿到账号的每台 Mac 都用同一份：用真实硬件的，网站在每台 Mac 上看到的是那一台自己的硬件；指定了机型的，看到的始终是同一台电脑。");
        out!("  换成这台 Mac 正在用的：cca team browser-config {id} set 账号");
        out!("  重新生成一份：cca team browser-config {id} new 账号");
        return Ok(());
    }
    let (tool, email) = match match_team_account(&config, &t, who) {
        Ok(x) => x,
        Err((c, w)) => return fail(c, &w),
    };
    if !doc_browser_profiles(&config).iter().any(|(x, e)| *x == tool.name && *e == email) {
        return fail(
            "no_slot",
            &format!(
                "{} 账号 {email} 还没有启用独立浏览器：先运行 cca team browser-profile {} add {}:{email}",
                tool.label,
                &t.id[..8],
                tool.name
            ),
        );
    }
    let prev = get(&config, tool.name, &email);
    let got = match verb {
        "set" => match local_fp(tool.name, &email) {
            Some(fp) => Ok(fp),
            None => {
                return fail(
                    "no_local",
                    &format!("这台 Mac 上还没打开过 {email} 的浏览器，没有可以发出去的配置：先打开一次，或者用 new 重新生成"),
                )
            }
        },
        // Team 现在那一份上改；还没定过的在这台正在用的上面改
        "pick" => {
            let base = prev.as_ref().and_then(|p| p.dict("fp")).and_then(|p| conf::unpack(&p));
            match base.or_else(|| local_fp(tool.name, &email)) {
                Some(fp) => conf::pick(&fp, tier.as_deref(), os.as_deref()),
                None => conf::fresh(tier.as_deref(), os.as_deref()),
            }
        }
        _ => conf::fresh(tier.as_deref(), os.as_deref()),
    };
    let fp = match got {
        Ok(fp) => fp,
        Err((_, why)) => return fail("bad_model", &why),
    };
    let Some(next) = conf::entry(prev.as_ref(), &fp, &t.device) else {
        return fail("no_local", "这台 Mac 上这个账号的浏览器配置不完整，没有发出去：用 new 重新生成一份");
    };
    // 和原来的一样：不涨版本，别的设备不用动
    let same = prev.as_ref().and_then(|p| p.dict("fp")).is_some_and(|p| V::Dict(p).py_eq(&next.at("fp")));
    let shown = if same { prev.clone().unwrap_or(next) } else { next };
    let mut stored = 0;
    if !same {
        // 这个账号就是现在这个工具的、在这台上：换得太多次、拿不到新配置的授权的话先说，不发给大家
        if let Some(key) = key_of(tool, &email).filter(|_| tool.name == crate::core::tool::t().name) {
            if let Err((_, why)) = conf::license_first(&key, &fp)? {
                return fail("quota", &why);
            }
        }
        // 这台用的就是改以前那一份的，先记成跟着 Team（不记的话会当成这台自己的、不换）：发布以后浏览器没开着的当场换上，开着的下次打开时换上
        let was = match verb {
            "set" => None,
            "pick" => prev.or_else(|| conf::entry(None, &local_fp(tool.name, &email)?, &t.device)),
            _ => prev,
        };
        if let Some(was) = was {
            follow(&t, tool.name, &email, &was);
        }
        put(&config, tool.name, &email, shown.copy());
        a.set("config", config);
        stored = admin::save_and_publish_if_attached(&t, &a)?;
        forget_grants();
        if verb != "set" {
            adopt(&t, tool.name, &email, &shown);
        }
    }
    if verb == "set" {
        follow(&t, tool.name, &email, &shown);
    }
    out!(
        "{}\n{}\n{email}\n{}\n{}\n{}",
        t.name,
        tool.name,
        shown.at("rev").py_str(),
        line(&shown),
        if same { "-".into() } else { stored.to_string() }
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict;
    use crate::py::obj::str_list;

    fn config(n: usize) -> Dict {
        let accounts = Dict::new();
        let emails: Vec<String> = (0..n).map(|i| format!("user{i:04}@example.com")).collect();
        for e in &emails {
            accounts.set(e.as_str(), "US-A");
        }
        dict! {
            "accounts" => dict! { "claude" => accounts },
            "browser_profiles" => dict! { "claude" => str_list(&emails) },
        }
    }

    fn entry() -> Dict {
        conf::entry(None, &conf::fresh(None, None).expect("抽得出"), "mac").expect("有种子")
    }

    #[test]
    fn only_granted_accounts_go_to_a_device() {
        let c = config(3);
        for i in 0..3 {
            put(&c, "claude", &format!("user{i:04}@example.com"), entry());
        }
        let granted = dict! { "claude" => dict! { "user0001@example.com" => "US-A" } };
        let doc = Dict::new();
        inject(&c, &doc_browser_profiles(&c), &granted, &doc);
        let got = doc.dict(KEY).and_then(|m| m.dict("claude")).expect("有这一项");
        assert_eq!(got.keys().iter().map(|k| k.to_string()).collect::<Vec<_>>(), ["user0001@example.com"]);
        assert!(problems(&doc).is_none());
        let none = Dict::new();
        inject(&c, &doc_browser_profiles(&c), &Dict::new(), &none);
        assert!(!none.has(KEY), "一个账号都没拿到：配置和以前一样");
    }

    #[test]
    fn leaving_the_team_drops_the_config_and_leaving_a_slot_keeps_it() {
        let c = config(2);
        put(&c, "claude", "user0000@example.com", entry());
        put(&c, "claude", "user0001@example.com", entry());
        put(&c, "claude", "gone@example.com", entry());
        c.set("browser_profiles", dict! { "claude" => str_list(["user0000@example.com"]) });
        prune(&c);
        assert!(get(&c, "claude", "user0001@example.com").is_some(), "移出槽位的还留着");
        assert!(get(&c, "claude", "gone@example.com").is_none());
        c.set("accounts", Dict::new());
        prune(&c);
        assert!(!c.has(KEY));
    }

    /// 装得下的原样发；装不下的压在一起；压了还装不下的从后往前少带几份配置，别的都在
    #[test]
    fn a_huge_team_still_fits_in_one_document() {
        let doc_of = |n: usize| {
            let c = config(n);
            for i in 0..n {
                put(&c, "claude", &format!("user{i:04}@example.com"), entry());
            }
            let granted = c.dict("accounts").expect("有");
            let doc = dict! { "accounts" => granted.copy(), "browser_profiles" => c.at("browser_profiles") };
            inject(&c, &doc_browser_profiles(&c), &granted, &doc);
            doc
        };
        let there = |d: &Dict| d.dict(KEY).and_then(|m| m.dict("claude")).map_or(0, |m| m.len());
        let small = doc_of(20);
        assert!(V::Dict(fit(&small)).py_eq(&V::Dict(small)), "装得下的一个字都不变（不用重新发布）");

        let big = doc_of(420);
        let sent = fit(&big);
        assert!(text(&big).len() > DOC_PLAIN_MAX && text(&sent).len() <= DOC_PLAIN_MAX && !sent.has(KEY));
        unpack(&sent);
        assert!(V::Dict(sent).py_eq(&V::Dict(big)), "压在一起带的，收到以后和原来一样");

        let huge = doc_of(2600);
        let sent = fit(&huge);
        assert!(text(&sent).len() <= DOC_PLAIN_MAX);
        unpack(&sent);
        let left = there(&sent);
        assert!(left > 100 && left < 2600, "{left}");
        let first = |d: &Dict| get(d, "claude", "user0000@example.com").map(V::Dict);
        assert!(first(&sent).expect("从后往前少带").py_eq(&first(&huge).expect("有")));
        assert!(["accounts", "browser_profiles"].iter().all(|k| sent.at(k).py_eq(&huge.at(k))), "少带的只有配置");
        assert_eq!(there(&huge), 2600, "原来的那一份没动");
    }

    /// 拆不开的（以后换了压法、坏了）就当没带，别的照样用；已经有的不盖掉
    #[test]
    fn what_cannot_be_unpacked_is_left_alone() {
        for bad in [
            "不是 base64".to_string(),
            b64encode(b"nope"),
            b64encode(&zlib::compress(b"[1]", 9)),
            b64encode(&zlib::compress(b"{", 9)),
        ] {
            let d = dict! { "name" => "组", PACKED => bad.as_str() };
            unpack(&d);
            assert!(d.len() == 2 && d.str(PACKED).as_deref() == Some(bad.as_str()), "{bad}");
        }
        let mixed = text(&dict! {
            KEY => dict! { "claude" => dict! { "a@example.com" => entry() } }, "accounts" => Dict::new(),
            "browser_profiles" => dict! { "claude" => str_list(["a@example.com"]) },
        });
        let d = dict! {
            "accounts" => dict! { "claude" => Dict::new() }, "browser_profiles" => Dict::new(),
            PACKED => b64encode(&zlib::compress(mixed.as_bytes(), 9)),
        };
        unpack(&d);
        assert!(get(&d, "claude", "a@example.com").is_some() && !d.has(PACKED));
        assert!(d.dict("accounts").expect("有").has("claude"), "压在一起的只认浏览器的那几样");
        assert!(d.dict("browser_profiles").expect("有").is_empty(), "已经有的不盖掉");
    }

    #[test]
    fn a_broken_entry_is_reported() {
        let doc = dict! { KEY => dict! { "claude" => dict! { "a@example.com" => dict! { "rev" => 1 } } } };
        assert!(problems(&doc).is_some());
        assert!(problems(&Dict::new()).is_none());
    }
}
