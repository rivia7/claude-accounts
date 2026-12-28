//! 实际模型（PROTOCOL 2.2 的 actual_models，docs/dev/cost.md「实际模型」）：Antigravity 的会话库里，每次请求（gen_metadata 的一行）
//! 既写着要的模型（1.21，界面上显示的名字，像「Gemini Carbon (High)」），也写着服务器自己报的、真正回答的模型（1.19，像
//! gemini-4-carbon-ultra-b）。两个对一下（`verdict`）：一样、是它的变体（名字多出几段：灰度、试验的版本）、不是要的模型。只看服务器
//! 报的名字，不看回答的内容：名字一样不等于没有「降智」，那个用模型检测查（fingerprint/）。做法参考 github.com/Fei2411/TokenView
//! 读 Antigravity 的那一份（它叫模型指纹）；Claude Code、Codex 的会话记录里只有一个模型名，没得对（parity.md）。
//!
//! 跟着折合金额那一遍数（agy.rs 的 `CostScan::agy`）：命令行的（antigravity-cli/conversations）一条回复算进折合金额时，连它的那一次
//! 请求一起记一笔，是哪个账号的也照折合金额认的；Antigravity App 的（antigravity/conversations）只数这个、不算进折合金额，认不出
//! 账号（cca 没记下 App 的哪次运行用过哪个会话）。请求和回复按回复 id 对（agy.rs 的 `Gens`）。
//!
//! 存：scan.json 的 actual `{身份: {小时: {"来源|要的|实际": 次数}}}`（身份是 agy:<邮箱>，认不出账号的是空的；来源 cli、app；要的、实际的
//! 都照会话库里写的，思考的档也留着），和别的小时数据一样留 COST_KEEP；local.json 里是近 ACTUAL_DAYS 天加好的（`recent`）。结论读的时候
//! 现判（`view`）：规则改了不用重算。只在这台设备上，不经 Team 同步。

use super::agy::agy_model;
use super::*;
use std::collections::BTreeMap;
use std::rc::Rc;

/// 看最近多少天的
pub const ACTUAL_DAYS: i64 = 30;
/// 一份视图最多列这么多行（不是照要的模型答的在前），多的只说还有几行
const ROWS_MAX: usize = 12;
/// 认不出是哪个账号的在 actual 里的键
pub const NOBODY: &str = "";
/// 思考的档（界面上的名字括号里的、Claude 的模型名末尾的）：两边都写了、不一样才算不是要的，别的时候当没有
const EFFORTS: &[&str] = &["minimal", "low", "medium", "high", "xhigh", "max"];
/// 厂商的名字：服务器报的名字里多出它不算变体（界面上只写了「Neon」的）
const VENDORS: &[&str] = &["gemini", "claude", "gpt"];
/// 界面上的名字里不是模型名的词（「Orchestrator (Neon)」底下是 Gemini Neon：meter/agy.rs 的 used_of）
const NOT_MODEL: &[&str] = &["orchestrator"];
/// 要的模型：界面上的名字的样子
const ASKED: &str = r"[A-Za-z0-9][A-Za-z0-9 ._+()-]{0,47}";
/// 服务器报的模型名的样子（agy.rs 的 gen_row 给的：小写）
const NAME: &str = r"[a-z0-9][a-z0-9._-]{0,63}";

/// 请求是从哪来的：agy 命令行、Antigravity App
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Source {
    Cli,
    App,
}

impl Source {
    pub fn code(self) -> &'static str {
        match self {
            Source::Cli => "cli",
            Source::App => "app",
        }
    }
}

/// 回答的是不是要的模型（先后就是列出来的先后：不是要的在前）
#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
pub enum Verdict {
    /// 不是要的模型（别的系列、别的版本、别的思考的档）
    Other,
    /// 要的模型的变体：名字多出几段（gemini-4-carbon-ultra-b）
    Variant,
    /// 就是要的模型
    Same,
}

impl Verdict {
    /// PROTOCOL 2.2 的 actual_models.rows[].verdict
    pub fn code(self) -> &'static str {
        match self {
            Verdict::Other => "other",
            Verdict::Variant => "variant",
            Verdict::Same => "same",
        }
    }
}

/// 名字里的词：小写，字母数字以外的都是分隔（「Claude Opus 5.5 (High)」→ claude opus 5 5 high）
fn words(s: &str) -> Vec<String> {
    s.to_lowercase().split(|c: char| !c.is_ascii_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_string).collect()
}

/// 要的是 asked（界面上的名字）、服务器报的是 name：回答的是不是要的模型。只看这两个名字，和以前见过什么没关系：
/// - 要的名字里的词（数字、思考的档、NOT_MODEL 以外的），服务器报的名字里都得有，缺一个就不是要的模型（要 Neon 给了 Carbon）；
/// - 版本号：要的名字里写了的（Claude Opus 5.5、以前的 Gemini 4 Neon）得一样；没写的（现在的 Gemini Neon）不看；
/// - 思考的档：两边都写了的（Claude 的模型名末尾带着）得一样；
/// - 都对得上、服务器报的名字还多出几段（ultra、b、多出来的数字；厂商的名字不算）：变体
pub fn verdict(asked: &str, name: &str) -> Verdict {
    let is_num = |w: &String| w.bytes().all(|c| c.is_ascii_digit());
    let effort = |w: &String| EFFORTS.contains(&w.as_str());
    let (a, b) = (words(asked), words(name));
    let (ea, eb): (Vec<&String>, Vec<&String>) =
        (a.iter().filter(|w| effort(w)).collect(), b.iter().filter(|w| effort(w)).collect());
    if !ea.is_empty() && !eb.is_empty() && ea != eb {
        return Verdict::Other;
    }
    // 服务器报的名字里还没对上的词
    let mut rest: Vec<&String> = b.iter().filter(|w| !effort(w)).collect();
    for w in a.iter().filter(|w| !effort(w) && !is_num(w) && !NOT_MODEL.contains(&w.as_str())) {
        match rest.iter().position(|x| *x == w) {
            Some(i) => {
                rest.remove(i);
            }
            None => return Verdict::Other,
        }
    }
    let mut extra = rest.iter().any(|w| !is_num(w) && !VENDORS.contains(&w.as_str()));
    let an: Vec<&String> = a.iter().filter(|w| is_num(w)).collect();
    if !an.is_empty() {
        let bn: Vec<&String> = rest.iter().copied().filter(|w| is_num(w)).collect();
        if bn.len() < an.len() || bn[..an.len()] != an[..] {
            return Verdict::Other;
        }
        extra |= bn.len() > an.len();
    }
    if extra {
        Verdict::Variant
    } else {
        Verdict::Same
    }
}

/// 要的模型：会话库里记的界面上的名字，原样留着（两头的空白去掉）；样子不对的（空的、太长、有别的符号）是 None
pub fn asked_label(display: &str) -> Option<String> {
    let s = text::strip(display);
    re!(&format!("^{ASKED}$")).matches(s).then(|| s.to_string())
}

/// 小时里的一个键 `来源|要的|实际` → 三段；样子不对是 None
fn key_parts(k: &str) -> Option<(&'static str, &str, &str)> {
    let m = re!(&format!(r"^(cli|app)\|({ASKED})\|({NAME})$")).fullmatch(k)?;
    let src = if m.g(1) == "app" { Source::App.code() } else { Source::Cli.code() };
    Some((src, m.group(2)?, m.group(3)?))
}

/// scan.json 的 actual 里一个身份的那一份（cost_load_scan 核对，不对就从头重算；local.json 里的读的时候也照它核对）
pub(super) fn row_ok(ident: &str, hours: &V) -> bool {
    let count_ok = |n: &V| matches!(n, V::Int(n) if (1..=1_000_000_000_000).contains(n));
    (ident == NOBODY || (ident.starts_with("agy:") && cost_ident_ok(ident)))
        && hours.as_dict().is_some_and(|hs| {
            hs.items().iter().all(|(h, keys)| {
                COST_HOUR_RE.matches(h)
                    && keys.as_dict().is_some_and(|ks| ks.items().iter().all(|(k, n)| key_parts(k).is_some() && count_ok(n)))
            })
        })
}

impl CostScan {
    /// 记一笔：身份 ident（认不出账号的是空的）在 ts 的一次请求，要的是 asked、服务器报的是 name（样子不对的不记）
    pub(super) fn actual(&mut self, ident: &str, src: Source, ts: f64, asked: &str, name: &str) {
        let key = format!("{}|{asked}|{name}", src.code());
        if key_parts(&key).is_none() {
            return;
        }
        let hours = sub_dict(&self.j.dict("actual").expect("scan.json 核对过"), ident);
        let row = sub_dict(&hours, &hour_floor(ts).to_string());
        row.set(key.as_str(), row.get(&key).and_then(|n| n.as_int()).unwrap_or(0) + 1);
    }
}

/// scan.json 里只留 COST_KEEP 的（和别的小时数据一样），空了的身份不要
pub(super) fn prune(j: &Dict, now: f64) {
    let (lo, out) = (now - COST_KEEP, Dict::new());
    for (ident, hours) in j.dict("actual").expect("scan.json 核对过").items() {
        let kept = Dict::new();
        for (h, keys) in hours.as_dict().map(|hs| hs.items()).unwrap_or_default() {
            if hour_of(&h) >= lo {
                kept.set(h, keys);
            }
        }
        if !kept.is_empty() {
            out.set(ident, kept);
        }
    }
    j.set("actual", out);
}

/// 发布到 local.json 的那一份：近 ACTUAL_DAYS 天的，每个身份按「来源|要的|实际」加好 `{身份: {键: [次数, 头一次所在的小时, 最近一次所在的小时]}}`
/// （scan.json 里按小时的一个身份几十 KB，_gui state 每次都读 local.json：只放加好的，一个身份一两 KB）。键排好序：同样的
/// 记录不管先读到哪个会话，发布的内容一样
pub(super) fn recent(j: &Dict, now: f64) -> Dict {
    let (lo, out) = (now - (ACTUAL_DAYS * 86400) as f64, Dict::new());
    for (ident, hours) in j.dict("actual").expect("scan.json 核对过").items() {
        let mut sums: BTreeMap<Rc<str>, (i64, i64, i64)> = BTreeMap::new();
        for (h, keys) in hours.as_dict().map(|hs| hs.items()).unwrap_or_default() {
            let hour = hour_of(&h) as i64;
            if (hour + 3600) as f64 <= lo {
                continue; // 这个小时整个在 30 天以前
            }
            for (k, n) in keys.as_dict().map(|ks| ks.items()).unwrap_or_default() {
                let e = sums.entry(k).or_insert((0, hour, hour));
                *e = (e.0 + n.as_int().unwrap_or(0), e.1.min(hour), e.2.max(hour));
            }
        }
        if !sums.is_empty() {
            let rows = Dict::new();
            for (k, (n, first, last)) in sums {
                rows.set(k, V::List(List::from_vec(vec![V::from(n), V::from(first), V::from(last)])));
            }
            out.set(ident, rows);
        }
    }
    out
}

/// local.json 的 actual 里的一项 → (次数, 头一次所在的小时, 最近一次所在的小时)；样子不对是 None
fn sum_of(v: &V) -> Option<(i64, i64, i64)> {
    let l = v.as_list().filter(|l| l.len() == 3)?;
    let (n, first, last) = (l.at(0).as_int()?, l.at(1).as_int()?, l.at(2).as_int()?);
    let hour_ok = |h: i64| (100_000_000..100_000_000_000).contains(&h);
    ((1..=1_000_000_000_000).contains(&n) && hour_ok(first) && hour_ok(last) && first <= last).then_some((n, first, last))
}

/// 列出来的一行：照着要的模型答的不分要的是哪个写法、哪一档（asked 是 None，实际的去掉思考的档），别的原样
#[derive(PartialEq, Eq, PartialOrd, Ord)]
struct RowKey {
    verdict: Verdict,
    source: &'static str,
    asked: Option<String>,
    name: String,
}

/// 一个身份（认不出账号的是 NOBODY）近 ACTUAL_DAYS 天的，PROTOCOL 2.2 的 actual_models：一共几次请求（requests）、其中几次不是
/// 照着要的模型答的（differs）、一行一种（rows：来源、要的、实际的、结论、次数、头一次和最近一次所在的小时；不是要的在前、最近的
/// 在前，照着要的答的在后、次数多的在前，最多 ROWS_MAX 行，没列的行数是 more）。local 是 local.json 的内容（`recent` 发布的；
/// 好久没统计的，最近一次都在 30 天以前的那几种不算）；没有记录、格式不对是 None
pub fn view(local: &Dict, ident: &str, now: f64) -> V {
    if !(ident == NOBODY || (ident.starts_with("agy:") && cost_ident_ok(ident))) {
        return V::None;
    }
    let Some(sums) = local.dict("actual").and_then(|a| a.dict(ident)) else { return V::None };
    let lo = now - (ACTUAL_DAYS * 86400) as f64;
    let mut rows: BTreeMap<RowKey, (i64, i64, i64)> = BTreeMap::new();
    for (k, v) in sums.items() {
        let (Some((source, asked, name)), Some((n, first, last))) = (key_parts(&k), sum_of(&v)) else { return V::None };
        if (last + 3600) as f64 <= lo {
            continue;
        }
        let verdict = verdict(asked, name);
        let key = match verdict {
            Verdict::Same => RowKey { verdict, source, asked: None, name: agy_model(name) },
            _ => RowKey { verdict, source, asked: Some(asked.to_string()), name: name.to_string() },
        };
        let e = rows.entry(key).or_insert((0, first, last));
        *e = (e.0 + n, e.1.min(first), e.2.max(last));
    }
    if rows.is_empty() {
        return V::None;
    }
    let requests: i64 = rows.values().map(|r| r.0).sum();
    let differs: i64 = rows.iter().filter(|(k, _)| k.verdict != Verdict::Same).map(|(_, r)| r.0).sum();
    let mut rows: Vec<(RowKey, (i64, i64, i64))> = rows.into_iter().collect();
    // 再一样的照名字（BTreeMap 给的先后）
    rows.sort_by(|(a, x), (b, y)| {
        let recent_first = if a.verdict == Verdict::Same { std::cmp::Ordering::Equal } else { y.2.cmp(&x.2) };
        a.verdict.cmp(&b.verdict).then(recent_first).then(y.0.cmp(&x.0))
    });
    let more = rows.len().saturating_sub(ROWS_MAX);
    let list: Vec<V> = rows
        .into_iter()
        .take(ROWS_MAX)
        .map(|(k, (n, first, last))| {
            V::Dict(dict! {
                "source" => k.source, "asked" => k.asked.map_or(V::None, V::from), "actual" => k.name, "verdict" => k.verdict.code(),
                "requests" => n, "first_epoch" => first, "last_epoch" => last,
            })
        })
        .collect();
    V::Dict(dict! { "days" => ACTUAL_DAYS, "requests" => requests, "differs" => differs, "rows" => list, "more" => more as i64 })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verdicts_on_real_names() {
        // 真的会话库里见过的（2026-11 ～ 12，agy 1.5.x ～ 1.6.4）
        for (asked, name, want) in [
            ("Gemini Neon (XHigh)", "gemini-4-neon", Verdict::Same),
            ("Gemini 4 Neon (Medium)", "gemini-4-neon", Verdict::Same),
            ("Gemini Carbon (High)", "gemini-4-carbon", Verdict::Same),
            ("Gemini Carbon (High)", "gemini-4-carbon-ultra-b", Verdict::Variant),
            ("Gemini 4 Carbon (High)", "gemini-4-carbon-ultra-b", Verdict::Variant),
            ("Gemini Helium (XHigh)", "gemini-4-helium", Verdict::Same),
            ("Gemini 4 Hydrogen (Medium)", "gemini-4-hydrogen", Verdict::Same),
            ("Gemini 4 Argon (High)", "gemini-4-argon", Verdict::Same),
            ("Claude Opus 5.5 (High)", "claude-opus-5-5-high", Verdict::Same),
            ("Claude Opus 5.5 (Medium)", "claude-opus-5-5-medium", Verdict::Same),
            ("Claude Sonnet 5.5 (Low)", "claude-sonnet-5-5-low", Verdict::Same),
        ] {
            assert_eq!(verdict(asked, name), want, "{asked} → {name}");
        }
        // 没见过、照规则该是这样的
        for (asked, name, want) in [
            ("Gemini Neon (High)", "gemini-4-carbon", Verdict::Other),      // 别的系列
            ("Gemini Neon (High)", "claude-opus-5-5-high", Verdict::Other), // 别家的
            ("Gemini 4 Neon (High)", "gemini-5-neon", Verdict::Other),      // 写了版本号、不一样
            ("Gemini Neon (High)", "gemini-5-neon", Verdict::Same),         // 没写版本号的不看
            ("Claude Opus 5.5 (High)", "claude-opus-5-6-high", Verdict::Other),
            ("Claude Opus 5.5 (High)", "claude-opus-5-high", Verdict::Other),
            ("Claude Opus 5.5 (High)", "claude-opus-5-5-medium", Verdict::Other), // 思考的档两边都写了、不一样
            ("Claude Opus 5.5 (High)", "claude-opus-5-5", Verdict::Same),         // 只有一边写了的不看
            ("Claude Opus 5.5", "claude-opus-5-5-high", Verdict::Same),
            ("Claude Opus 5.5 (High)", "claude-opus-5-5-1-high", Verdict::Variant), // 多出来的数字
            ("Gemini Neon (High)", "gemini-4-neon-preview", Verdict::Variant),
            ("Gemini Neon (High)", "gemini-4-neon-neon", Verdict::Variant), // 一个词只对一次
            ("Orchestrator (Neon)", "gemini-4-neon", Verdict::Same),        // 界面上的名字里不是模型名的词、没写的厂商
            ("Orchestrator (Neon)", "gemini-4-carbon", Verdict::Other),
            ("Neon", "gemini-4-neon-s", Verdict::Variant),
        ] {
            assert_eq!(verdict(asked, name), want, "{asked} → {name}");
        }
    }

    #[test]
    fn verdicts_follow_the_rules_for_any_names() {
        // 随便造的名字：照着要的名字拼出来的是一致；多一段是变体；换掉一个词不是要的。和先看哪一个、看过什么没关系
        let mut seed = 0x243f_6a88_85a3_08d3u64;
        let mut rnd = move |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) % n as u64) as usize
        };
        let fams = ["neon", "carbon", "helium", "argon", "xenon", "opus", "sonnet", "astra"];
        let extras = ["ultra", "b", "s", "trial", "exp", "r2", "preview"];
        for round in 0..2000 {
            let vendor = VENDORS[rnd(VENDORS.len())];
            let fam = fams[rnd(fams.len())];
            let ver = 1 + rnd(9);
            let effort = EFFORTS[rnd(EFFORTS.len())];
            let cap = |w: &str| format!("{}{}", w[..1].to_uppercase(), &w[1..]);
            let with_ver = rnd(2) == 0;
            let asked = match (with_ver, rnd(2)) {
                (true, 0) => format!("{} {ver} {} ({})", cap(vendor), cap(fam), cap(effort)),
                (true, _) => format!("{} {} {ver} ({})", cap(vendor), cap(fam), cap(effort)),
                (false, 0) => format!("{} {} ({})", cap(vendor), cap(fam), cap(effort)),
                (false, _) => format!("{} {}", cap(vendor), cap(fam)),
            };
            assert_eq!(asked_label(&asked).as_deref(), Some(asked.as_str()), "{round}");
            let name = format!("{vendor}-{ver}-{fam}");
            assert_eq!(verdict(&asked, &name), Verdict::Same, "{round}: {asked} → {name}");
            assert_eq!(verdict(&asked, &format!("{name}-{effort}")), Verdict::Same, "{round}: {asked} → {name}-{effort}");
            let more = format!("{name}-{}", extras[rnd(extras.len())]);
            assert_eq!(verdict(&asked, &more), Verdict::Variant, "{round}: {asked} → {more}");
            let other = fams.iter().find(|f| **f != fam).unwrap();
            let swapped = format!("{vendor}-{ver}-{other}");
            assert_eq!(verdict(&asked, &swapped), Verdict::Other, "{round}: {asked} → {swapped}");
            if with_ver {
                let newer = format!("{vendor}-{}-{fam}", ver + 1);
                assert_eq!(verdict(&asked, &newer), Verdict::Other, "{round}: {asked} → {newer}");
            }
        }
    }

    #[test]
    fn labels_and_keys() {
        assert_eq!(asked_label("  Gemini Carbon (High) ").as_deref(), Some("Gemini Carbon (High)"));
        for bad in ["", "   ", "a|b", "模型", "(High)", &"x".repeat(49)] {
            assert_eq!(asked_label(bad), None, "{bad:?}");
        }
        assert_eq!(
            key_parts("cli|Gemini Carbon (High)|gemini-4-carbon-ultra-b"),
            Some(("cli", "Gemini Carbon (High)", "gemini-4-carbon-ultra-b"))
        );
        assert_eq!(key_parts("app|Neon|gemini-4-neon"), Some(("app", "Neon", "gemini-4-neon")));
        for bad in
            ["web|Neon|gemini-4-neon", "cli|Neon|Gemini-4-Neon", "cli||gemini-4-neon", "cli|Neon|", "cli|Neon|a|b", "cli|Neon"]
        {
            assert_eq!(key_parts(bad), None, "{bad}");
        }
    }

    fn scan(now: f64) -> CostScan {
        CostScan::new(&cost_fresh(), Seen::new(), now)
    }

    #[test]
    fn counts_do_not_depend_on_the_order() {
        // 同样的请求不管先记哪一笔，存下的、看到的都一样（和以前见过什么没关系）
        let now = 1_798_000_000.0;
        let who = "agy:a@example.com";
        let mut all: Vec<(&str, Source, f64, &str, &str)> = Vec::new();
        for i in 0..40 {
            all.push((who, Source::Cli, now - 3600.0 * i as f64, "Gemini Neon (XHigh)", "gemini-4-neon"));
        }
        for i in 0..7 {
            all.push((who, Source::Cli, now - 86400.0 - 600.0 * i as f64, "Gemini Carbon (High)", "gemini-4-carbon-ultra-b"));
        }
        all.push((who, Source::Cli, now - 40.0, "Gemini 4 Neon (Medium)", "gemini-4-neon"));
        all.push((NOBODY, Source::App, now - 50.0, "Gemini 4 Neon (High)", "gemini-4-neon"));
        all.push((NOBODY, Source::Cli, now - 60.0, "Claude Opus 5.5 (High)", "claude-opus-5-5-high"));
        let run = |order: &[usize]| {
            let mut s = scan(now);
            for i in order {
                let (ident, src, ts, asked, name) = all[*i];
                s.actual(ident, src, ts, asked, name);
            }
            let j = s.j.clone();
            assert!(j.dict("actual").unwrap().items().iter().all(|(k, v)| row_ok(k, v)));
            let local = dict! { "actual" => recent(&j, now) };
            (json::dumps(&view(&local, who, now), json::FILE), json::dumps(&view(&local, NOBODY, now), json::FILE))
        };
        let straight: Vec<usize> = (0..all.len()).collect();
        let want = run(&straight);
        let mut seed = 7u64;
        for _ in 0..20 {
            let mut order = straight.clone();
            for i in (1..order.len()).rev() {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
                order.swap(i, ((seed >> 33) % (i as u64 + 1)) as usize);
            }
            assert_eq!(run(&order), want);
        }
        // 这个账号的：48 次请求，7 次是变体（排在前面，带着要的是哪个）；照着要的答的两种写法、两档并成一行
        let v = json::loads(&want.0).unwrap();
        let d = v.as_dict().unwrap();
        assert_eq!(
            (d.at("days").as_int(), d.at("requests").as_int(), d.at("differs").as_int(), d.at("more").as_int()),
            (Some(30), Some(48), Some(7), Some(0))
        );
        let rows: Vec<Dict> = d.list("rows").unwrap().items().iter().filter_map(|r| r.as_dict()).collect();
        let cell = |r: &Dict, k: &str| r.str(k).map(|s| s.to_string());
        assert_eq!(rows.len(), 2);
        assert_eq!(
            (
                cell(&rows[0], "source"),
                cell(&rows[0], "asked"),
                cell(&rows[0], "actual"),
                cell(&rows[0], "verdict"),
                rows[0].at("requests").as_int()
            ),
            (
                Some("cli".into()),
                Some("Gemini Carbon (High)".into()),
                Some("gemini-4-carbon-ultra-b".into()),
                Some("variant".into()),
                Some(7)
            )
        );
        assert_eq!(
            (cell(&rows[1], "asked"), cell(&rows[1], "actual"), cell(&rows[1], "verdict"), rows[1].at("requests").as_int()),
            (None, Some("gemini-4-neon".into()), Some("same".into()), Some(41))
        );
        assert_eq!(rows[1].at("last_epoch").as_int(), Some(hour_floor(now)));
        assert_eq!(rows[1].at("first_epoch").as_int(), Some(hour_floor(now - 3600.0 * 39.0)));
        // 认不出账号的：App 的、命令行的各一行，Claude 的模型名去掉思考的档
        let v = json::loads(&want.1).unwrap();
        let rows: Vec<Dict> = v.as_dict().unwrap().list("rows").unwrap().items().iter().filter_map(|r| r.as_dict()).collect();
        let got: Vec<(Option<String>, Option<String>)> = rows.iter().map(|r| (cell(r, "source"), cell(r, "actual"))).collect();
        assert_eq!(
            got,
            vec![(Some("app".into()), Some("gemini-4-neon".into())), (Some("cli".into()), Some("claude-opus-5-5".into()))]
        );
    }

    #[test]
    fn only_the_last_days_and_the_first_rows() {
        let now = 1_798_000_000.0;
        let mut s = scan(now);
        let old = now - (ACTUAL_DAYS * 86400) as f64 - 7200.0;
        s.actual(NOBODY, Source::Cli, old, "Gemini Neon (High)", "gemini-4-neon");
        let local = dict! { "actual" => recent(&s.j, now) };
        assert!(matches!(view(&local, NOBODY, now), V::None), "只有 30 天以前的：没有");
        for i in 0..ROWS_MAX + 3 {
            s.actual(NOBODY, Source::Cli, now - 60.0 * i as f64, "Gemini Neon (High)", &format!("gemini-4-neon-x{i}"));
        }
        s.actual(NOBODY, Source::Cli, now - 5.0, "Gemini Neon (High)", "gemini-4-neon");
        let local = dict! { "actual" => recent(&s.j, now) };
        let v = view(&local, NOBODY, now);
        let d = v.as_dict().unwrap();
        assert_eq!((d.at("requests").as_int(), d.at("differs").as_int()), (Some(ROWS_MAX as i64 + 4), Some(ROWS_MAX as i64 + 3)));
        assert_eq!((d.list("rows").unwrap().len(), d.at("more").as_int()), (ROWS_MAX, Some(4)));
        // 样子不对的不记；格式不对的整份当没有；留多久照小时数据
        s.actual(NOBODY, Source::Cli, now, "要的", "gemini-4-neon");
        s.actual(NOBODY, Source::Cli, now, "Gemini Neon", "Gemini|Neon");
        assert_eq!(
            view(&dict! { "actual" => recent(&s.j, now) }, NOBODY, now).as_dict().unwrap().at("requests").as_int(),
            Some(ROWS_MAX as i64 + 4)
        );
        for bad in [
            list![0, 1_798_000_000, 1_798_000_000],
            list![1, 1_798_003_600, 1_798_000_000],
            list![1, 1_798_000_000],
            list![1, 2, 3],
        ] {
            let doc = dict! { "actual" => dict! { NOBODY => dict! { "cli|Neon|gemini-4-neon" => bad } } };
            assert!(matches!(view(&doc, NOBODY, now), V::None));
        }
        let doc =
            dict! { "actual" => dict! { NOBODY => dict! { "web|Neon|gemini-4-neon" => list![1, 1_798_000_000, 1_798_000_000] } } };
        assert!(matches!(view(&doc, NOBODY, now), V::None));
        // 好久没统计：最近一次在 30 天以前的不算
        let stale =
            dict! { "actual" => dict! { NOBODY => dict! { "cli|Neon|gemini-4-neon" => list![3, 1_790_000_000, 1_790_003_600] } } };
        assert!(matches!(view(&stale, NOBODY, now), V::None));
        assert!(matches!(view(&Dict::new(), "agy:a@example.com", now), V::None));
        prune(&s.j, now + COST_KEEP + (ACTUAL_DAYS * 86400) as f64);
        assert!(s.j.dict("actual").unwrap().is_empty());
    }
}
