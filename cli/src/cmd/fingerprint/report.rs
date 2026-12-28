//! 结果：给采样的回复打分、下结论，存进账号目录的 fingerprint.json；终端里的表格、`--json`（PROTOCOL 3.6）和 _gui state 里账号的
//! `fingerprint`（PROTOCOL 2.2）都照这一份说。结论照现在的阈值（threshold.rs）说：存着像要的模型的比例和两边最像的那一组，读的时候
//! 重新判断（view_of），阈值改了不用再检测。

use super::analysis::{analyze_outputs, Decision, Ranked};
use super::data::{self, Data};
use super::features::minimum_numbers;
use super::limit;
use super::reply;
use super::sample::Sample;
use super::threshold::threshold;
use super::verdict::{code_for, judge, judge_ranked, listed, percent, targets, Side, Verdict};
use crate::cmd::{arity, fail_event};
use crate::core::ctx::ctx;
use crate::core::model::{acct_id, adir, label_of};
use crate::core::tool::{t, Tool};
use crate::dict;
use crate::py::fs::{self, load_quiet};
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::time::time;
use crate::py::uni;
use crate::py::{exit, R};
use crate::{err, out};
use std::sync::OnceLock;

/// 账号目录里存结果的文件
pub const FILE: &str = "fingerprint.json";

/// 参考数据的缓存（bash 的 fp_data 下载、核对后放的）
pub fn data_file() -> String {
    path::join_all(&[&crate::core::base::CCA_HOME, "fingerprint", "data.bin"])
}

/// 没答出来的原因：几道题里挑最要紧的那一个说（登录、用不了这个模型最要紧，再是额度……）
const FAIL_ORDER: &[&str] =
    &["login", "unavailable", "switched", "limit", "tools", "empty", "timeout", "error", "start", "interrupted"];

/// 一份有效回复都没有时的结论和说明（不用打分）
fn failure_of(tool: &Tool, samples: &[Sample]) -> (&'static str, String) {
    let worst = FAIL_ORDER.iter().find(|f| samples.iter().any(|s| s.fail == Some(**f)));
    let first = |f: &str| samples.iter().find(|s| s.fail == Some(f)).cloned();
    match worst.copied() {
        // 前一个模型就发现没登录：这一个没问
        None if samples.is_empty() => ("login", String::new()),
        None => ("failed", "没有拿到回复".to_string()),
        Some("login") => ("login", String::new()),
        Some("unavailable") => ("unavailable", first("unavailable").map(|s| short(&s.detail)).unwrap_or_default()),
        Some("switched") => {
            let s = first("switched").map(|s| s.served).unwrap_or_default();
            ("unavailable", format!("{} 改用了 {s}", tool.product))
        }
        Some("limit") => ("limit", first("limit").map(|s| short(&s.detail)).unwrap_or_default()),
        Some("tools") => ("unscorable", "回答前用了工具".to_string()),
        // 和用了工具一样算判断不了（算一次检测：不然自动检测每半小时又来一遍，照样是空的）
        Some("empty") => ("unscorable", "回复是空的".to_string()),
        Some("timeout") => {
            ("failed", first("timeout").map_or_else(|| "没答完".to_string(), |s| format!("等了 {}没答完", span(s.secs))))
        }
        Some("interrupted") => ("failed", "检测被打断了".to_string()),
        Some(f) => ("failed", first(f).map(|s| short(&s.detail)).unwrap_or_default()),
    }
}

/// 一个系列的几道题里挑给检测器的回复（reply.rs 的 `pick`：答出来的里它照原样要的先用，一组最多三份）
fn picks_of(samples: &[Sample]) -> Vec<reply::Pick> {
    let replies: Vec<Option<(&str, u64)>> =
        samples.iter().map(|s| s.text.as_deref().filter(|_| s.usable()).map(|t| (t, s.expected))).collect();
    reply::pick(&replies)
}

/// 打分细节里的各道题（fp-sample 记下的），添上检测器怎么读的：答出来的记上它照原样读得出几个数（numbers）、这道题至少要几个
/// （minimum）；每道题记上用没用上（used），去掉了行首的标号才用上的再记 unlabeled。回复检测完就删了：一次检测为什么补问、
/// 为什么只供参考，事后只能从这里看
fn read_samples(samples: &[Sample], picks: &[reply::Pick]) -> List {
    let rows = samples.iter().enumerate().map(|(i, s)| {
        let d = s.to_v().as_dict().expect("to_v 给的是字典");
        if let Some(text) = s.text.as_deref().filter(|_| s.usable()) {
            d.set("numbers", reply::count(text) as i64);
            d.set("minimum", minimum_numbers(s.expected) as i64);
        }
        let pick = picks.iter().find(|p| p.index == i);
        d.set("used", pick.is_some());
        if pick.is_some_and(|p| p.unlabeled) {
            d.set("unlabeled", true);
        }
        V::Dict(d)
    });
    List::from_vec(rows.collect())
}

/// 一个系列的打分细节里有没有去掉行首的标号才用上的回复（read_samples 记的 unlabeled）：有的话比出来的结论只供参考
/// （参考库里没有这样读出来的回复）
fn relaxed(detail: &Dict) -> bool {
    detail.list("samples").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).any(|s| s.truthy("unlabeled"))
}

/// 采样的结果（fp-sample 写的那一份）里一个系列的几道题
fn samples_of(entry: &Dict) -> Vec<Sample> {
    entry.list("samples").map(|l| l.items()).unwrap_or_default().iter().filter_map(Sample::from_v).collect()
}

/// 工具给一个系列的几道题记下的模型：答出来的头一道的，都没答出来时是头一个记了的
fn served_of(samples: &[Sample]) -> Option<String> {
    let answered = samples.iter().find(|s| s.usable());
    answered.or_else(|| samples.iter().find(|s| !s.served.is_empty())).map(|s| s.served.clone())
}

/// 不像要的系列（code：疑似降智、和要的不一样），可是账号用的那一版参考数据里还没有：给那一版的名字，这样的不下结论。像要的系列的
/// 照样是正常；认不出是哪一版的（verdict.rs 的 `listed`）照平常的判断
fn unseen<'a>(tool: &Tool, series: &str, served: Option<&'a str>, code: &str, models: &[data::Model]) -> Option<&'a str> {
    served.filter(|s| compared(code) && code != "ok" && listed(tool.kind, series, s, models) == Some(false))
}

/// 一个系列的结果：(给人看、给界面的那一份，连着打分细节和回复的那一份)；threshold 是这种工具现在的阈值
fn model_result(tool: &Tool, entry: &Dict, data: &Data, threshold: i64) -> (Dict, Dict) {
    let series = entry.str("series").map(|s| s.to_string()).unwrap_or_default();
    let label = entry.str("label").map(|s| s.to_string()).unwrap_or_default();
    let request = entry.get("request").unwrap_or(V::None);
    let samples = samples_of(entry);
    let usable: Vec<&Sample> = samples.iter().filter(|s| s.usable()).collect();
    let served = served_of(&samples);
    // valid 数的是检测器用上的回复，不是答出来的（4.0.9 及以前数的是答出来的：检测器不要的回复也算了进去）
    let picks = picks_of(&samples);
    let summary = dict! {
        "series" => series.as_str(), "label" => label.as_str(), "request" => &request,
        "served" => served.as_deref().filter(|s| !s.is_empty()).map_or(V::None, V::from),
        "asked" => samples.len() as i64, "valid" => picks.len() as i64,
        "verdict" => "failed", "tentative" => false, "confidence" => V::None, "like" => V::None, "top" => V::None, "note" => V::None,
    };
    let detail = dict! { "series" => series.as_str(), "analysis" => V::None, "samples" => V::List(read_samples(&samples, &picks)) };
    let note = |s: &str| summary.set("note", s);
    if not_in_plan(entry, &label, &summary) {
        return (summary, detail);
    }
    if request.is_none() {
        note(&format!("{} 的模型表里没有 {label}", tool.product));
        return (summary, detail);
    }
    if usable.is_empty() {
        let (code, why) = failure_of(tool, &samples);
        summary.set("verdict", code);
        if !why.is_empty() {
            note(&why);
        }
        return (summary, detail);
    }
    // 一份检测器要的都没有：照旧把答出来的交给它（一组最多三份），由它说有效的回答不够
    let outputs: Vec<(String, u64)> = if picks.is_empty() {
        usable.iter().take(reply::ROUND).map(|s| (s.text.clone().unwrap_or_default(), s.expected)).collect()
    } else {
        picks.iter().map(|p| (p.text.clone(), samples[p.index].expected)).collect()
    };
    let analysis = match analyze_outputs(&outputs, data, false) {
        Ok(a) => a,
        Err(e) => {
            note(&e);
            return (summary, detail);
        }
    };
    detail.set("analysis", analysis.to_v());
    summary.set("valid", analysis.used_outputs as i64);
    let mut v = judge(tool.kind, &series, &analysis, threshold, data.calibration.as_ref().map(|c| c.tau));
    // 新版本刚出来：没有它的样子可比，不说疑似降智、和要的不一样（打分以前 bash 已经又看过一次有没有新的参考数据：cmd_fp_unlisted）。
    // 比出来的留在打分细节里备查
    let new = unseen(tool, &series, served.as_deref(), v.code, &data.models);
    if new.is_some() {
        v = Verdict::bare("unscorable");
    }
    summary.set("verdict", v.code);
    // 用上了去掉行首标号才读得出来的回复（检测器照原样要的不够三份：补问以后还不够，或者再补也凑不齐、没补）：比出来的结论只供参考
    summary.set("tentative", v.tentative || (compared(v.code) && relaxed(&detail)));
    scores(&summary, &v, threshold);
    match (v.code, new) {
        (_, Some(name)) => note(&format!("参考数据里还没有 {}", short(name))),
        ("unscorable", _) => note("有效的回答不够"),
        ("not_model", _) => note("回答不像模型直接写的"),
        _ => {}
    }
    (summary, detail)
}

/// 套餐不含这个系列、没有问（plans.rs，sample.rs 记下 not_in_plan）：账号用不了这个模型，说明里说是哪个套餐不含；结果里留着
/// not_in_plan（套餐的叫法，PROTOCOL 3.6）。不是这样的返回 false
fn not_in_plan(entry: &Dict, label: &str, summary: &Dict) -> bool {
    let Some(plan) = entry.str("not_in_plan").filter(|p| !p.is_empty()) else { return false };
    summary.set("verdict", "unavailable");
    summary.set("note", super::plans::note(&plan, label, entry.truthy("credits")));
    summary.set("not_in_plan", &*plan);
    true
}

/// 合成的一组存成的样子：{like, p, dir, top: {id, name, p}}
fn side_dict(s: &Side) -> Dict {
    dict! {
        "like" => s.like.as_str(), "p" => s.p.map_or(V::None, V::Float), "dir" => s.dir,
        "top" => dict! { "id" => s.top.id.as_str(), "name" => s.top.name.as_str(), "p" => s.top.p.map_or(V::None, V::Float) },
    }
}

/// 一个系列的结论里存的比例（share）、两边最像的那一组（own：要的系列；alt：别的组里最像的）和下结论用的阈值（读的时候照现在的
/// 阈值重新判断要用：rejudge；没比出来的没有阈值），连着结论说的那一组（show）
fn scores(m: &Dict, v: &Verdict, threshold: i64) {
    m.set("share", v.share.map_or(V::None, V::Float));
    m.set("own", v.own.as_ref().map_or(V::None, |s| V::Dict(side_dict(s))));
    m.set("alt", v.alt.as_ref().map_or(V::None, |s| V::Dict(side_dict(s))));
    m.set("threshold", if compared(v.code) { V::from(threshold) } else { V::None });
    show(m, v.side().map(side_dict));
}

/// 结论说的那一组：像什么（like）、那一组的概率（confidence）、组里最像的模型（top）。正常的说要的系列，别的说除了它最像的那一组
fn show(m: &Dict, side: Option<Dict>) {
    let s = side.unwrap_or_default();
    for (k, from) in [("like", "like"), ("confidence", "p"), ("top", "top")] {
        m.set(k, s.get(from).unwrap_or(V::None));
    }
}

/// 比出来了的结论码（有像什么、比例）
fn compared(code: &str) -> bool {
    matches!(code, "ok" | "downgraded" | "mismatch" | "other_vendor")
}

/// 照现在的阈值重新判断一个系列存着的结论（有比例的、比出来了的才判断）：结论、像什么、把握、最像的模型、阈值跟着换
pub(super) fn rejudge(m: &Dict, threshold: i64) {
    let Some(share) = m.get("share").and_then(|x| x.as_num()) else { return };
    if !m.str("verdict").is_some_and(|c| compared(&c)) {
        return;
    }
    let alt = m.dict("alt");
    let code = code_for(share, threshold, alt.as_ref().and_then(|a| a.str("dir")).as_deref());
    m.set("verdict", code);
    m.set("threshold", threshold);
    show(m, if code == "ok" { m.dict("own") } else { alt });
}

/// 存着的打分细节里的一个模型
fn ranked_of(v: &V) -> Option<Ranked> {
    let d = v.as_dict()?;
    let s = |k: &str| d.str(k).map(|x| x.to_string()).unwrap_or_default();
    Some(Ranked {
        model: d.str("model")?.to_string(),
        display_name: s("display_name"),
        family: s("family"),
        family_name: s("family_name"),
        score: d.get("score").and_then(|x| x.as_num()).unwrap_or(0.0),
        probability: d.get("probability").and_then(|x| x.as_num()),
    })
}

/// 存着的结论没有比例时补上：3.9.19 以前存的都没有，3.9.20～4.0.0 存的有效回复不到三份的也没有（那时只看第一名）。这台设备上检测的
/// （有打分细节）照细节重新算，有效回复不到三份的要参考数据校准用的温度（tau_for）；没有细节的（别的设备检测的、经 Team 拿过来的）
/// 正常的把把握当比例（3.9.19 以前正常的把握就是要的系列那一组的概率），别的照存着的说（不显示比例）
fn upgrade(tool: &Tool, doc: &Dict, m: &Dict, threshold: i64) {
    if m.get("share").is_some_and(|x| x.as_num().is_some()) || !m.str("verdict").is_some_and(|c| compared(&c)) {
        return;
    }
    let series = m.str("series").map(|s| s.to_string()).unwrap_or_default();
    let detail = doc.list("detail").map(|l| l.items()).unwrap_or_default();
    let mine = detail.iter().filter_map(V::as_dict).find(|d| d.str("series").as_deref() == Some(series.as_str()));
    if let Some(a) = mine.as_ref().and_then(|d| d.dict("analysis")) {
        let decision = match a.str("decision").as_deref() {
            Some("scored") => Decision::Scored,
            Some("partial") => Decision::Partial,
            _ => return,
        };
        let results: Vec<Ranked> = a.list("results").map(|l| l.items()).unwrap_or_default().iter().filter_map(ranked_of).collect();
        let tau = if results.iter().all(|r| r.probability.is_some()) { None } else { tau_for(doc) };
        let v = judge_ranked(tool.kind, &series, decision, &results, threshold, tau);
        if v.share.is_some() {
            m.set("verdict", v.code);
            m.set("tentative", v.tentative || mine.as_ref().is_some_and(relaxed));
            scores(m, &v, threshold);
        }
        return;
    }
    let confidence = m.get("confidence").and_then(|x| x.as_num());
    if let (Some("ok"), Some(c)) = (m.str("verdict").as_deref(), confidence) {
        let like = m.get("like").filter(|l| l.truthy()).unwrap_or_else(|| m.get("label").unwrap_or(V::None));
        m.set("share", c);
        m.set("own", dict! { "like" => like, "p" => c, "dir" => "same", "top" => m.get("top").unwrap_or(V::None) });
        m.set("alt", V::None);
    }
}

/// 补算比例用的温度：同一次检测里打出分的系列记下的（打分细节里的 calibration）；没有时用这台设备缓存的参考数据的，同一份参考数据
/// （检测器的 sha256 对得上）才用
fn tau_for(doc: &Dict) -> Option<f64> {
    let detail = doc.list("detail").map(|l| l.items()).unwrap_or_default();
    let recorded = detail.iter().filter_map(V::as_dict).find_map(|d| d.dict("analysis")?.dict("calibration")?.get("tau")?.as_num());
    recorded.or_else(|| {
        let want = doc.dict("data").and_then(|d| d.str("sha256").map(|s| s.to_string()))?;
        // 只读一次（_gui state 里几个账号都可能要）
        static CACHED: OnceLock<Option<(String, f64)>> = OnceLock::new();
        let (sha, tau) = CACHED.get_or_init(|| data::cached_calibration(&data_file())).as_ref()?;
        (*sha == want).then_some(*tau)
    })
}

/// 等了多久：一分半以内说秒，再长说分钟
fn span(secs: f64) -> String {
    if secs < 90.0 {
        format!("{:.0} 秒", secs.max(1.0))
    } else {
        format!("{:.0} 分钟", secs / 60.0)
    }
}

/// 工具说的错误留一小段（一行，最多 120 个字）
fn short(s: &str) -> String {
    let one = s.split_whitespace().collect::<Vec<_>>().join(" ");
    let chars: Vec<char> = one.chars().collect();
    if chars.len() > 120 {
        chars[..119].iter().collect::<String>() + "…"
    } else {
        one
    }
}

/// 一个账号这一次的结果（fp-sample 写的那一份 → fingerprint.json 的内容）；threshold 是这种工具现在的阈值
fn account_result(tool: &Tool, sampled: &Dict, data: &Data, sha: &str, now: f64, threshold: i64) -> Dict {
    let models = List::new();
    let detail = List::new();
    for e in sampled.list("models").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict) {
        let (s, d) = model_result(tool, &e, data, threshold);
        models.push(V::Dict(s));
        detail.push(V::Dict(d));
    }
    // 一个模型都没采到（建不了工作目录……）：照两个系列都说没检测成
    if models.is_empty() {
        let why = sampled.str("error").map(|s| s.to_string()).unwrap_or_else(|| "没有拿到回复".into());
        for target in targets(tool.kind) {
            models.push(V::Dict(dict! {
                "series" => target.series, "label" => target.label, "request" => V::None, "served" => V::None, "asked" => 0, "valid" => 0,
                "verdict" => "failed", "tentative" => false, "confidence" => V::None, "like" => V::None, "top" => V::None, "note" => why.as_str(),
            }));
        }
    }
    dict! {
        "version" => 1, "tool" => tool.name, "checked_epoch" => now,
        "data" => dict! { "built_at" => data.built_at.as_str(), "sha256" => sha },
        "models" => V::List(models), "detail" => V::List(detail),
    }
}

/// 存着的结果里给人看、给界面的那一份（不带打分细节和回复；各系列照存着的说：经 Team 共用的就是这一份，拿到的设备照它自己的
/// 阈值重新判断）
pub(super) fn summary_of(doc: &Dict) -> V {
    V::Dict(dict! {
        "checked_epoch" => doc.at("checked_epoch"),
        "data_built_at" => doc.dict("data").and_then(|d| d.get("built_at")).unwrap_or(V::None),
        "models" => doc.get("models").unwrap_or_else(|| V::List(List::new())),
    })
}

/// 同 summary_of，各系列照这种工具现在的阈值重新判断（3.9.19 以前存的先补上比例：upgrade）。存着的文件不动
pub(super) fn view_of(tool: &Tool, doc: &Dict, threshold: i64) -> V {
    let models = List::new();
    for m in doc.list("models").map(|l| l.items()).unwrap_or_default() {
        match m.as_dict() {
            Some(d) => {
                let m = rejudged(tool, doc, &d, threshold);
                // 两边的细节（own、alt）只给重新判断用：App、手机看 verdict、share、threshold 和照结论挑好的 like、confidence、top
                let _ = m.pop("own");
                let _ = m.pop("alt");
                models.push(V::Dict(m));
            }
            None => models.push(m),
        }
    }
    let v = summary_of(doc);
    v.as_dict().expect("summary_of 给的是字典").set("models", V::List(models));
    v
}

/// 存着的一个系列照现在的阈值重新说（`upgrade`、`rejudge`），m 不动、给的是改好的拷贝：界面看的（`view_of`）和状态栏的提醒
/// （`suspected_in`）是同一个说法
fn rejudged(tool: &Tool, doc: &Dict, m: &Dict, threshold: i64) -> Dict {
    let m = m.copy();
    upgrade(tool, doc, &m, threshold);
    rejudge(&m, threshold);
    m
}

pub(super) fn result_file(tool: &Tool, key: &str) -> String {
    path::join_all(&[&tool.sroot, "accounts", &acct_id(key, tool), FILE])
}

/// _gui state 里账号的 `fingerprint`（PROTOCOL 2.2）：上次检测的结果，照现在的阈值说（连着哪台设备查的、是不是自动查的、主动检测
/// 要等到什么时候），没检测过是 null。只读文件
pub fn state_view(tool: &Tool, key: &str) -> V {
    match load_quiet(&result_file(tool, key)) {
        Some(V::Dict(doc)) if doc.get("models").is_some_and(|m| m.is_list()) => {
            let v = view_of(tool, &doc, threshold(tool.name));
            let d = v.as_dict().expect("summary_of 给的是字典");
            let by = doc.str("by").filter(|b| !b.is_empty());
            d.set("by", by.map_or(V::None, |b| V::from(&*b)));
            d.set("auto", doc.str("kind").as_deref() == Some("auto"));
            let at = doc.get("checked_epoch").and_then(|x| x.as_num()).unwrap_or(0.0);
            d.set("next_epoch", limit::next_manual(at, time()).map_or(V::None, V::Float));
            v
        }
        _ => V::None,
    }
}

/// 说成「疑似降智」的结论码：照 `verdict_text` 认（downgraded，还有 3.9.19 及以前记下的 other_vendor），说法变了这里跟着
fn suspect(code: &str) -> bool {
    verdict_text(code) == verdict_text("downgraded")
}

/// 状态栏里的提醒（meter.rs 的 `suspect_of`：Claude Code、agy 的状态栏，Codex 的自定义底栏）：账号目录 dir 里存着的上次检测，照这种
/// 工具现在的阈值说（`rejudged`，和 `view_of` 给 _gui state、App 的账号页的一样）是疑似降智的那几个系列的名字（「Opus」），照存着的
/// 先后；没检测过、读不了、都不是疑似降智时是空的。检测是多久以前的不管：和账号页一样照最近一次说（自动检测每天两次）。只读文件，不说话
pub fn suspected(tool: &Tool, dir: &str) -> Vec<String> {
    match load_quiet(&path::join(dir, FILE)) {
        Some(V::Dict(doc)) => suspected_in(tool, &doc, threshold(tool.name)),
        _ => Vec::new(),
    }
}

/// `suspected`：doc 是 fingerprint.json 的内容，threshold 是这种工具现在的阈值。每个系列照 `rejudged` 说（和 `view_of` 一样），
/// 不经 `summary_of`：状态栏每次刷新都读，样子不对的文件（缺了 checked_epoch 这些）也不能让它出错
fn suspected_in(tool: &Tool, doc: &Dict, threshold: i64) -> Vec<String> {
    let models = doc.list("models").map(|l| l.items()).unwrap_or_default();
    models
        .iter()
        .filter_map(V::as_dict)
        .map(|m| rejudged(tool, doc, &m, threshold))
        .filter(|m| m.str("verdict").is_some_and(|c| suspect(&c)))
        .filter_map(|m| m.str("label").or_else(|| m.str("series")).map(|l| l.to_string()).filter(|l| !l.is_empty()))
        .collect()
}

/// 账号总览里跟在用量后面的那一格（`cca list`、选账号的菜单：accounts.rs 的 `cmd_rows`）：上次检测里比出了结论的系列。
/// App、手机的总览是同一个说法、同一个取舍（Texts.fingerprintGlance）
#[derive(Default, Debug, PartialEq)]
pub struct Glance {
    /// 各个系列，照存着的先后：「Fable 正常 92% · Opus 疑似降智 22%」；没检测过、一个都没比出来时是空的
    pub all: String,
    /// 只有不正常的那几个（疑似降智、和要的不一样）：一行放不下全部时先说它们；都正常时是空的
    pub odd: String,
}

impl Glance {
    /// 后面再接一句别的提醒（账号风控、SafeGuard）：放不下时也留着它
    pub fn add(&mut self, said: &str) {
        for s in [&mut self.all, &mut self.odd] {
            if !s.is_empty() {
                s.push_str(" · ");
            }
            s.push_str(said);
        }
    }
}

/// 账号 key 上次检测的结论（`Glance`），照 threshold（这种工具现在的阈值）说：`rejudged`，和账号页、状态栏的提醒一样。没比出来的
/// （账号用不了这个模型、额度用完了、没登录、判断不了、没检测成）不放：总览只放结论，那些是检测那一刻的事（额度早恢复了还写着
/// 「额度用完了」会看错），原因在 `cca fingerprint` 的表格、App 的账号页里。检测是多久以前的不管（自动检测每天两次）。只读文件，不说话
pub fn glance(tool: &Tool, key: &str, threshold: i64) -> Glance {
    match load_quiet(&result_file(tool, key)) {
        Some(V::Dict(doc)) => glance_in(tool, &doc, threshold),
        _ => Glance::default(),
    }
}

/// `glance`：doc 是 fingerprint.json 的内容。和 `suspected_in` 一样不经 `summary_of`：选账号的菜单每次都读，样子不对的文件不能让它出错
fn glance_in(tool: &Tool, doc: &Dict, threshold: i64) -> Glance {
    let (mut all, mut odd) = (Vec::new(), Vec::new());
    let models = doc.list("models").map(|l| l.items()).unwrap_or_default();
    for m in models.iter().filter_map(V::as_dict).map(|m| rejudged(tool, doc, &m, threshold)) {
        let code = m.str("verdict").map(|c| c.to_string()).unwrap_or_default();
        let name = m.str("label").or_else(|| m.str("series")).map(|l| l.to_string()).filter(|l| !l.is_empty());
        let Some(name) = name.filter(|_| compared(&code)) else { continue };
        let cell = format!("{name} {}", verdict_label(&m));
        if code != "ok" {
            odd.push(cell.clone());
        }
        all.push(cell);
    }
    Glance { all: all.join(" · "), odd: odd.join(" · ") }
}

/// _gui state 里账号的 `fingerprint_busy`（PROTOCOL 2.2）：正在检测这个账号（这台设备上、别的设备上），没有是 null。只读
pub fn busy_state(tool: &Tool, key: &str) -> V {
    limit::busy_view(tool, key, time()).map_or(V::None, V::Dict)
}

/// 跳过的原因记进 fail 事件时用哪个原因码（PROTOCOL 4.1 已有的那几个：App 照它给补救的按钮，像没登录给「登录」）
fn skip_code(why: &str) -> &'static str {
    match why {
        "login" => "not_logged_in",
        "mismatch" => "login_mismatch",
        "port" => "port_closed",
        "region" => "region_restricted",
        "trace" => "no_exit_ip",
        "apikey" => "key_missing",
        // 多久检测一次（limit.rs）：2 小时内查过、这半天自动查过；正在别处查
        "recent" | "done" => "fp_recent",
        "busy" => "fp_busy",
        // 谁来查（limit.rs）：Team 给的账号，这台设备是成员；同一个 Team 里一次一台（lease.rs）：联不上 Team 的服务器
        "admin" => "fp_admin",
        "offline" => "fp_offline",
        _ => "error",
    }
}

/// 跳过的原因（bash 的 fp_one 写的 `原因\t细节`）给人看的说法
fn skip_text(why: &str, msg: &str) -> String {
    match why {
        "login" => "没登录".into(),
        "mismatch" => format!("登录的是 {msg}，不是这个账号"),
        "route" => "账号的出口没核实成：不检测".into(),
        "port" => format!("账号的端口 {msg} 连不上"),
        "region" => format!("{}，不检测", if msg.is_empty() { "出口在受限地区" } else { msg }),
        "trace" if !msg.is_empty() => format!("出口检测没成（{msg}）：不检测"),
        "trace" => "出口检测没成：不检测".into(),
        "apikey" => "还没有存 API key".into(),
        "prepare" => "准备账号目录没成".into(),
        "recent" | "done" | "busy" | "admin" | "offline" if !msg.is_empty() => msg.to_string(),
        "recent" | "done" => "刚检测过".into(),
        "busy" => "这个账号正在检测".into(),
        "admin" => "这个账号只在 Team 的管理员设备上检测".into(),
        "offline" => "连不上 Team 的同步服务器：不检测".into(),
        _ => {
            if msg.is_empty() {
                "没检测成".into()
            } else {
                msg.to_string()
            }
        }
    }
}

pub fn verdict_text(code: &str) -> &'static str {
    match code {
        "ok" => "正常",
        // other_vendor：3.9.19 及以前记下的「像别家的模型」，现在也算疑似降智（经 Team 拿来、没有打分细节的旧结论还会有）
        "downgraded" | "other_vendor" => "疑似降智",
        "mismatch" => "和要的不一样",
        "unavailable" => "账号用不了这个模型",
        "limit" => "额度用完了",
        "login" => "没登录",
        "unscorable" | "not_model" => "判断不了",
        _ => "没检测成",
    }
}

fn verdict_color(code: &str) -> &'static str {
    match code {
        "ok" => "32",
        "downgraded" | "other_vendor" => "31",
        "mismatch" | "unscorable" | "not_model" | "limit" => "33",
        _ => "2",
    }
}

/// 结论那一栏：结论的说法，比出来了、有比例的后面跟着像要的模型的比例（「疑似降智 47%」）。Mac、手机的 fingerprintVerdictLabel 一个说法
fn verdict_label(m: &Dict) -> String {
    let code = m.str("verdict").map(|s| s.to_string()).unwrap_or_default();
    let text = verdict_text(&code);
    match m.get("share").and_then(|x| x.as_num()) {
        Some(share) if compared(&code) => format!("{text} {}%", percent(share)),
        _ => text.to_string(),
    }
}

/// 一个模型那一行最后的说明：正常的说回答最像参考库里的哪个模型；不正常的说阈值、除了要的模型最像什么（「阈值 60%，另有 44% 像
/// Gemini 3 Hydrogen」）；只供参考的注明，没检测成的说原因。Mac、手机的 fingerprintDetail 一个说法
fn model_line(m: &Dict) -> String {
    let code = m.str("verdict").map(|s| s.to_string()).unwrap_or_default();
    let mut parts: Vec<String> = Vec::new();
    if compared(&code) {
        let top = m.dict("top").and_then(|t| t.str("name")).filter(|n| !n.is_empty());
        let like = top.or_else(|| m.str("like").filter(|l| !l.is_empty()));
        if code != "ok" {
            if let Some(t) =
                m.get("threshold").and_then(|x| x.as_int()).filter(|_| m.get("share").is_some_and(|s| s.as_num().is_some()))
            {
                parts.push(format!("阈值 {t}%"));
            }
        }
        match (like, m.get("confidence").and_then(|x| x.as_num())) {
            (Some(like), Some(p)) if code != "ok" => parts.push(format!("另有 {}% 像 {like}", percent(p))),
            (Some(like), _) => parts.push(format!("像 {like}")),
            _ => {}
        }
        if m.truthy("tentative") {
            parts.push("仅供参考".into());
        }
    }
    if let Some(n) = m.str("note").filter(|n| !n.is_empty()) {
        parts.push(n.to_string());
    }
    parts.join("，")
}

/// 截到 w 格（超了用 … 结尾），pad：不够的补空格
fn fit(s: &str, w: usize, pad: bool) -> String {
    let mut out = String::new();
    let mut used = 0;
    let total = uni::width(s);
    for c in s.chars() {
        let cw = uni::width(&c.to_string());
        if total > w && used + cw + 1 > w {
            out.push('…');
            used += 1;
            break;
        }
        out.push(c);
        used += cw;
    }
    if pad && used < w {
        out.push_str(&" ".repeat(w - used));
    }
    out
}

struct Row {
    key: String,
    skipped: Option<(String, String)>,
    result: Option<Dict>,
}

fn table(rows: &[Row], cols: i64, color: bool, data: Option<&Data>) {
    let paint = |s: &str, code: &str| if color && !code.is_empty() { format!("\x1b[{code}m{s}\x1b[0m") } else { s.to_string() };
    let names: Vec<String> = rows.iter().map(|r| label_of(&r.key)).collect();
    let aw = names.iter().map(|n| uni::width(n)).max().unwrap_or(4).clamp(4, 28);
    let total = (cols.max(40) - 2) as usize;
    for (r, name) in rows.iter().zip(&names) {
        let head = fit(name, aw, true);
        if let Some((why, msg)) = &r.skipped {
            out!("{head}  {}", paint(&fit(&skip_text(why, msg), total.saturating_sub(aw + 2), false), "2"));
            continue;
        }
        let models = r.result.as_ref().and_then(|d| d.list("models")).map(|l| l.items()).unwrap_or_default();
        for (i, m) in models.iter().filter_map(V::as_dict).enumerate() {
            let lead = if i == 0 { head.clone() } else { " ".repeat(aw) };
            let label = fit(&m.str("label").unwrap_or_default(), 7, true);
            let code = m.str("verdict").map(|s| s.to_string()).unwrap_or_default();
            let vt = fit(&verdict_label(&m), 18, true);
            let rest = total.saturating_sub(aw + 2 + 7 + 2 + 18 + 2);
            out!("{lead}  {label}  {}  {}", paint(&vt, verdict_color(&code)), fit(&model_line(&m), rest, false));
        }
    }
    // 这次检测了的才说用的参考数据（都跳过了的、还没有参考数据的不说）和百分比是什么、阈值是多少
    if let Some(data) = data.filter(|_| rows.iter().any(|r| r.result.is_some())) {
        let day = data.built_at.get(..10).unwrap_or(&data.built_at);
        out!("");
        out!("{}", paint(&format!("参考数据 {day}（lm-detector，{} 个模型）", data.models.len()), "2"));
        let tool = t();
        let thr = threshold(tool.name);
        out!(
            "{}",
            paint(&format!("百分比是回答像要的模型的比例，不到 {thr}% 算疑似降智（{} fingerprint threshold 改）", tool.cmd), "2")
        );
    }
}

/// 参考数据（bash 的 fp_data 缓存的）和检测器的 sha256；还没有、读不了是 None
type Loaded = Option<(Data, String)>;

fn load_data() -> Loaded {
    std::fs::read(data_file()).ok().and_then(|b| data::unpack(&b))
}

/// 临时目录里第 i 个账号打完分的那一份（settle 给的）
fn done_file(tmp: &str, i: &str) -> String {
    path::join(tmp, &format!("{i}.done.json"))
}

/// 一个账号检测完了：给采样的回复（fp-sample 写的那一份）打分、下结论。查成了的（limit::counts）存进账号的 fingerprint.json、经 Team
/// 告诉别的设备，没查成的留着上次的、只放开占着的（limit::finish）。返回这一次的结论
fn settle(tool: &'static Tool, key: &str, value: &V, sampled: &Dict, data: &Data, sha: &str) -> R<Dict> {
    let doc = account_result(tool, sampled, data, sha, time(), threshold(tool.name));
    let by = sampled.str("by").map(|b| b.to_string()).unwrap_or_default();
    let kind = if sampled.str("kind").as_deref() == Some("auto") { "auto" } else { "manual" };
    let counted = doc.list("models").is_some_and(|m| limit::counts(&m));
    if counted {
        doc.set("by", by.as_str());
        doc.set("kind", kind);
        fs::save_json(&path::join(&adir(key), FILE), &V::Dict(doc.clone()), Some(0o600), false)?;
    }
    limit::finish(tool, key, value, &by, kind, counted.then_some(&doc));
    Ok(doc)
}

/// `py fp-store 临时目录 第几个 账号`：检测完一个账号就存下它的结论、告诉别的设备（settle），打完分的那一份留给 fp-render（done_file）。
/// 一条命令检测几个账号要几十分钟（一个几分钟，中间还隔一会儿）：不等都检测完，后面的被打断了，检测完的也留得下。跳过的什么都不做；
/// 参考数据读不了：退出码 1，不说话（fp-render 说）
pub fn cmd_fp_store(args: &[String]) -> R<()> {
    arity("cmd_fp_store", args, 3, 3)?;
    let (tmp, i, key) = (args[0].as_str(), args[1].as_str(), args[2].as_str());
    let Some(sampled) = load_quiet(&path::join(tmp, &format!("{i}.json"))).and_then(|v| v.as_dict()) else { return Ok(()) };
    if sampled.dict("skipped").is_some() {
        return Ok(());
    }
    let Some((data, sha)) = load_data() else { return exit(1) };
    let (_, table, _) = ctx()?;
    let doc = settle(t(), key, &table.get(key).unwrap_or(V::None), &sampled, &data, &sha)?;
    // 这时按了 Ctrl-C、临时目录删掉了：不把它建回来
    if path::isdir(tmp) {
        fs::save_json(&done_file(tmp, i), &V::Dict(doc), Some(0o600), false)?;
    }
    crate::cmd::remote::status_kick(); // 有手机配对时：在后台给它放账号的状态（手机上的账号页也显示检测结果）
    Ok(())
}

/// `py fp-render 临时目录 table|json 终端宽度 颜色 账号…`：把各个账号这一次的结果输出成表格或 JSON（PROTOCOL 3.6）：临时目录里第 i 个
/// 账号跳过的原因（i.skip）、打完分存好的（fp-store 的 i.done.json）；fp-store 没做成的照采样的（i.json）在这里做（settle）。
/// 一个都没检测成时退出码 1
pub fn cmd_fp_render(args: &[String]) -> R<()> {
    arity("cmd_fp_render", args, 4, usize::MAX)?;
    let (tmp, mode, cols, color, keys) = (args[0].as_str(), args[1].as_str(), args[2].as_str(), args[3].as_str(), &args[4..]);
    let (_, table_, _) = ctx()?;
    let tool = t();
    // 参考数据：要打分时才非有不可（都跳过了的，bash 不下载它）
    let loaded = load_data();
    let now = time();
    let thr = threshold(tool.name);
    let mut rows = Vec::new();
    for (i, key) in keys.iter().enumerate() {
        let skip = std::fs::read_to_string(path::join(tmp, &format!("{i}.skip"))).ok();
        if let Some(said) = skip {
            let (why, msg) = said.trim_end_matches('\n').split_once('\t').unwrap_or((said.trim(), ""));
            // 细节只要第一行（出口检测的说明可能有好几行）
            let msg = msg.lines().next().unwrap_or("").trim();
            rows.push(Row { key: key.clone(), skipped: Some((why.to_string(), msg.to_string())), result: None });
            continue;
        }
        let sampled = load_quiet(&path::join(tmp, &format!("{i}.json"))).and_then(|v| v.as_dict());
        let Some(sampled) = sampled else {
            rows.push(Row { key: key.clone(), skipped: Some(("error".into(), "没有拿到结果".into())), result: None });
            continue;
        };
        // 开始时没占住（limit.rs：2 小时内查过、这半天自动查过、正在别处查）
        if let Some(s) = sampled.dict("skipped") {
            let why = s.str("why").map(|w| w.to_string()).unwrap_or_else(|| "error".into());
            let msg = s.str("text").map(|w| w.to_string()).unwrap_or_default();
            rows.push(Row { key: key.clone(), skipped: Some((why, msg)), result: None });
            continue;
        }
        let done = load_quiet(&done_file(tmp, &i.to_string())).and_then(|v| v.as_dict());
        let doc = match (done, &loaded) {
            (Some(doc), _) => doc,
            (None, Some((data, sha))) => settle(tool, key, &table_.get(key).unwrap_or(V::None), &sampled, data, sha)?,
            (None, None) => {
                err!("cca: 参考数据读不了：删掉 {} 再试一次", data_file());
                return exit(1);
            }
        };
        rows.push(Row { key: key.clone(), skipped: None, result: Some(doc) });
    }
    // 一个都没检测成：给界面 App、远程管理（设了 CCA_EVENTS）记下为什么，一个账号一条（PROTOCOL 3.6；最后一条是最终原因）。只检测一个账号时
    // 不带账号的名字（App、手机知道是哪个账号），几个的前面写上是哪个
    if rows.iter().all(|r| r.skipped.is_some()) {
        let one = rows.len() == 1;
        for r in &rows {
            if let Some((why, msg)) = &r.skipped {
                let text = skip_text(why, msg);
                fail_event(skip_code(why), &if one { text } else { format!("{}：{text}", label_of(&r.key)) });
            }
        }
    }
    if mode == "json" {
        let accounts = List::new();
        for r in &rows {
            let last = if r.skipped.is_some() { state_view(tool, &r.key) } else { V::None };
            accounts.push(V::Dict(dict! {
                "key" => r.key.as_str(), "label" => label_of(&r.key),
                "skipped" => r.skipped.as_ref().map_or(V::None, |(w, m)| V::Dict(dict! { "why" => w.as_str(), "msg" => m.as_str(), "text" => skip_text(w, m) })),
                "result" => r.result.as_ref().map_or(V::None, |d| view_of(tool, d, thr)),
                "last" => last,
            }));
        }
        // 都跳过了、这台设备还没有参考数据时 data 是 null
        let data_v = loaded.as_ref().map_or(V::None, |(data, sha)| {
            V::Dict(dict! { "built_at" => data.built_at.as_str(), "sha256" => sha.as_str(), "models" => data.models.len() as i64 })
        });
        let doc = dict! {
            "version" => 1, "kind" => "fingerprint", "tool" => tool.name, "generated_epoch" => now,
            "data" => data_v, "accounts" => V::List(accounts),
        };
        out!("{}", json::dumps(&V::Dict(doc), json::FILE));
    } else {
        let cols = cols.parse::<i64>().unwrap_or(80);
        table(&rows, cols, color == "1", loaded.as_ref().map(|(d, _)| d));
    }
    crate::py::io::flush_out();
    crate::cmd::remote::status_kick(); // 有手机配对时：在后台给它放账号的状态（手机上的账号页也显示检测结果）
    exit(if rows.iter().any(|r| r.skipped.is_none()) { 0 } else { 1 })
}

/// `py fp-unlisted 临时目录 第几个`：检测完一个账号、打分以前，它用的模型里参考数据还没有的那几版（临时目录里这个账号的 i.json 里工具
/// 记下的），一行一个；都有、还没有参考数据时什么都不输出。bash 的 cmd_fingerprint 照它再看一次有没有新的参考数据
pub fn cmd_fp_unlisted(args: &[String]) -> R<()> {
    arity("cmd_fp_unlisted", args, 2, 2)?;
    let Some((data, _)) = load_data() else { return Ok(()) };
    let mut names = std::collections::BTreeSet::new();
    let sampled = load_quiet(&path::join(&args[0], &format!("{}.json", args[1]))).and_then(|v| v.as_dict());
    for e in sampled.and_then(|d| d.list("models")).map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict) {
        let series = e.str("series").map(|s| s.to_string()).unwrap_or_default();
        names.extend(served_of(&samples_of(&e)).filter(|s| listed(t().kind, &series, s, &data.models) == Some(false)));
    }
    for n in names {
        out!("{n}");
    }
    Ok(())
}

/// `py fp-parts bundle.json [缓存文件]`：检测器分成哪几块下载（一行一个文件名）；缓存文件好好的、里面的检测器就是 bundle.json
/// 说的那一个时只输出 same（不用再下载）。bundle.json 读不了、格式这一版 cca 不认识：退出码 1，stderr 说原因
pub fn cmd_fp_parts(args: &[String]) -> R<()> {
    arity("cmd_fp_parts", args, 1, 2)?;
    let bundle = std::fs::read(&args[0]).unwrap_or_default();
    let (sha, parts) = match data::bundle_parts(&bundle) {
        Ok(p) => p,
        Err(msg) => {
            err!("cca: {msg}");
            return exit(1);
        }
    };
    let cached = args.get(1).and_then(|c| std::fs::read(c).ok()).and_then(|b| data::unpack(&b)).map(|(_, s)| s);
    if cached.as_deref() == Some(sha.as_str()) {
        out!("same");
        return Ok(());
    }
    for p in parts {
        out!("{p}");
    }
    Ok(())
}

/// `py fp-pack 下载目录 缓存文件 分块…`：下载目录里的 bundle.json 和各分块（照给的先后接起来是 zstd 压缩的检测器）解压、核对
/// （大小、sha256 和 bundle.json 说的一样，参考库和检测器对得上、读得了）后写进缓存文件（先写旁边的临时文件，再改名换上）。
/// 不对：退出码 1，stderr 说原因
pub fn cmd_fp_pack(args: &[String]) -> R<()> {
    arity("cmd_fp_pack", args, 3, usize::MAX)?;
    let (dir, out_file) = (&args[0], &args[1]);
    let bundle = std::fs::read(path::join(dir, "bundle.json")).unwrap_or_default();
    let mut compressed = Vec::new();
    for p in &args[2..] {
        match std::fs::read(path::join(dir, p)) {
            Ok(b) => compressed.extend_from_slice(&b),
            Err(e) => {
                err!("cca: 读不了下载的 {p}：{e}");
                return exit(1);
            }
        }
    }
    let packed = match data::pack(&bundle, &compressed) {
        Ok(b) => b,
        Err(msg) => {
            err!("cca: {msg}");
            return exit(1);
        }
    };
    let tmp = format!("{out_file}.tmp");
    fs::put(&tmp, &packed, 0o644)?;
    std::fs::rename(&tmp, out_file)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fitting_and_lines() {
        assert_eq!(fit("abc", 5, true), "abc  ");
        assert_eq!(fit("中文中文", 5, false), "中文…");
        assert_eq!(uni::width(&fit("中文中文", 5, true)), 5);
        let m = dict! {
            "verdict" => "downgraded", "like" => "Sonnet", "confidence" => 0.784, "top" => dict! { "name" => "claude-sonnet-5.5" },
            "tentative" => false, "asked" => 3, "valid" => 3, "note" => V::None, "share" => 0.216, "threshold" => 60,
        };
        // 不正常的：阈值、除了要的模型最像哪个（参考库里那一组最像的那一个；没有时说系列）和那一组的比例；几道题有效这些细节不说
        assert_eq!(model_line(&m), "阈值 60%，另有 78% 像 claude-sonnet-5.5");
        assert_eq!(verdict_label(&m), "疑似降智 22%");
        let t = dict! { "verdict" => "ok", "like" => "Fable", "tentative" => true, "note" => "有效的回答不够" };
        assert_eq!(model_line(&t), "像 Fable，仅供参考，有效的回答不够");
        assert_eq!(verdict_label(&t), "正常", "没有比例（3.9.19 以前的、参考数据的校准对不上的）：不写百分比");
        // 3.9.19 以前存的、没有比例的疑似降智：不说阈值
        let old = dict! { "verdict" => "downgraded", "like" => "Sonnet", "confidence" => 0.784, "top" => V::None };
        assert_eq!(model_line(&old), "另有 78% 像 Sonnet");
        let f = dict! { "verdict" => "unavailable", "asked" => 1, "valid" => 0, "note" => "Claude Code 改用了 claude-opus-5-5" };
        assert_eq!(model_line(&f), "Claude Code 改用了 claude-opus-5-5");
        assert_eq!(short(&"字".repeat(200)).chars().count(), 120);
    }

    #[test]
    fn verdicts_follow_the_threshold_when_read() {
        let tool = crate::core::tool::agy();
        let side = |like: &str, p: f64, dir: &str, top: &str| {
            V::Dict(dict! { "like" => like, "p" => p, "dir" => dir, "top" => dict! { "id" => top, "name" => top, "p" => p } })
        };
        let m = dict! {
            "series" => "neon", "label" => "Neon", "verdict" => "ok", "tentative" => false, "share" => 0.467, "threshold" => 40,
            "own" => side("Neon", 0.467, "same", "gemini-4-neon"), "alt" => side("Hydrogen", 0.439, "lower", "gemini-3-hydrogen"),
            "like" => "Neon", "confidence" => 0.467, "top" => dict! { "name" => "gemini-4-neon" },
        };
        let doc = dict! { "tool" => "agy", "checked_epoch" => 1.0, "models" => V::List(List::from_vec(vec![V::Dict(m.clone())])) };
        let at = |thr: i64| view_of(tool, &doc, thr).as_dict().unwrap().list("models").unwrap().get(0).unwrap().as_dict().unwrap();
        let strict = at(60);
        assert_eq!(strict.str("verdict").as_deref(), Some("downgraded"), "阈值改严了：照新的说");
        assert_eq!(model_line(&strict), "阈值 60%，另有 44% 像 gemini-3-hydrogen");
        assert_eq!(verdict_label(&strict), "疑似降智 47%");
        assert_eq!(strict.get("threshold").and_then(|x| x.as_int()), Some(60));
        let loose = at(45);
        assert_eq!((loose.str("verdict").as_deref(), loose.str("like").as_deref()), (Some("ok"), Some("Neon")));
        assert_eq!(model_line(&loose), "像 gemini-4-neon");
        assert_eq!(m.str("verdict").as_deref(), Some("ok"), "存着的不动");
        // 3.9.19 以前存的：正常的把把握当比例；有打分细节的照细节算
        let old = dict! { "series" => "neon", "label" => "Neon", "verdict" => "ok", "like" => "Neon", "confidence" => 0.71, "top" => V::None };
        let doc = dict! { "checked_epoch" => 1.0, "models" => V::List(List::from_vec(vec![V::Dict(old)])) };
        let v = view_of(tool, &doc, 75).as_dict().unwrap().list("models").unwrap().get(0).unwrap().as_dict().unwrap();
        assert_eq!((v.str("verdict").as_deref(), v.get("share").and_then(|x| x.as_num())), (Some("downgraded"), Some(0.71)));
        let ranked = |model: &str, p: f64| {
            V::Dict(
                dict! { "model" => model, "display_name" => model, "family" => "gemini", "family_name" => "Gemini", "score" => 0.0, "probability" => p },
            )
        };
        let analysis = dict! { "decision" => "scored", "results" => V::List(List::from_vec(vec![ranked("gemini-3-argon", 0.5), ranked("gemini-4-carbon", 0.5)])) };
        let old =
            dict! { "series" => "carbon", "label" => "Carbon", "verdict" => "downgraded", "like" => "Argon", "confidence" => 0.5 };
        let doc = dict! {
            "checked_epoch" => 1.0,
            "models" => V::List(List::from_vec(vec![V::Dict(old)])),
            "detail" => V::List(List::from_vec(vec![V::Dict(dict! { "series" => "carbon", "analysis" => analysis })])),
        };
        let v = view_of(tool, &doc, 50).as_dict().unwrap().list("models").unwrap().get(0).unwrap().as_dict().unwrap();
        assert_eq!((v.str("verdict").as_deref(), v.get("share").and_then(|x| x.as_num())), (Some("ok"), Some(0.5)));
        assert!(!v.truthy("tentative"));
        // 补上比例时，细节里记着用了去掉行首标号的回复的（read_samples 的 unlabeled）照样只供参考
        let carbon = doc.list("detail").unwrap().get(0).unwrap().as_dict().unwrap();
        carbon.set(
            "samples",
            V::List(List::from_vec(vec![
                V::Dict(dict! { "used" => true }),
                V::Dict(dict! { "used" => true, "unlabeled" => true }),
            ])),
        );
        let v = view_of(tool, &doc, 50).as_dict().unwrap().list("models").unwrap().get(0).unwrap().as_dict().unwrap();
        assert_eq!((v.str("verdict").as_deref(), v.truthy("tentative")), (Some("ok"), true));
        // 3.9.20～4.0.0 存的有效回复不到三份的（那时只看第一名，没有比例）：照同一次检测里打出分的系列记下的温度补上比例、照阈值说
        let partial = || {
            let scored = |model: &str, score: f64| {
                V::Dict(dict! {
                    "model" => model, "display_name" => model, "family" => "gemini", "family_name" => "Gemini", "score" => score,
                    "probability" => V::None,
                })
            };
            let results = vec![scored("gemini-4-carbon", 1.0), scored("gemini-3-argon", 0.9)];
            V::Dict(
                dict! { "series" => "carbon", "analysis" => dict! { "decision" => "partial", "results" => V::List(List::from_vec(results)) } },
            )
        };
        let old = dict! { "series" => "carbon", "label" => "Carbon", "verdict" => "ok", "tentative" => true, "like" => "Carbon", "confidence" => V::None };
        let carbon = |detail: Vec<V>| {
            let doc = dict! {
                "checked_epoch" => 1.0,
                "models" => V::List(List::from_vec(vec![V::Dict(old.copy())])),
                "detail" => V::List(List::from_vec(detail)),
            };
            view_of(tool, &doc, 60).as_dict().unwrap().list("models").unwrap().get(0).unwrap().as_dict().unwrap()
        };
        let neon = dict! { "decision" => "scored", "results" => V::List(List::new()), "calibration" => dict! { "tau" => 3.0 } };
        let v = carbon(vec![partial(), V::Dict(dict! { "series" => "neon", "analysis" => neon })]);
        // 照温度 3 换算：Carbon 57%、Argon 43%，不到 60%：疑似降智
        assert_eq!(verdict_label(&v), "疑似降智 57%");
        assert_eq!(model_line(&v), "阈值 60%，另有 43% 像 gemini-3-argon，仅供参考");
        // 没有温度（同一次检测里没有打出分的系列，也不是这台设备缓存的那一份参考数据）：照存着的说，不显示比例
        let v = carbon(vec![partial()]);
        assert_eq!((v.str("verdict").as_deref(), verdict_label(&v)), (Some("ok"), "正常".to_string()));
        // 没检测成的不管阈值
        let failed = dict! { "series" => "neon", "verdict" => "limit", "share" => V::None };
        rejudge(&failed, 99);
        assert_eq!(failed.str("verdict").as_deref(), Some("limit"));
    }

    /// 状态栏的提醒：照现在的阈值是疑似降智的系列（以前记下的 other_vendor 也算），照存着的先后；正常、和要的不一样、没检测成的不算
    #[test]
    fn suspects_follow_the_threshold() {
        let tool = crate::core::tool::claude();
        let side = |dir: &str| {
            V::Dict(
                dict! { "like" => "Sonnet", "p" => 0.5, "dir" => dir, "top" => dict! { "id" => "s", "name" => "s", "p" => 0.5 } },
            )
        };
        let fable = dict! { "series" => "fable", "label" => "Fable", "verdict" => "downgraded", "share" => 0.3, "threshold" => 60, "alt" => side("lower") };
        let opus = dict! { "series" => "opus", "label" => "Opus", "verdict" => "ok", "share" => 0.55, "threshold" => 50, "alt" => side("lower") };
        let doc = |models: Vec<Dict>| {
            dict! { "checked_epoch" => 1.0, "models" => V::List(List::from_vec(models.into_iter().map(V::Dict).collect())) }
        };
        let both = doc(vec![fable.copy(), opus.copy()]);
        assert_eq!(suspected_in(tool, &both, 60), ["Fable", "Opus"], "Opus 存的时候阈值是 50：照现在的 60 说");
        assert_eq!(suspected_in(tool, &both, 50), ["Fable"]);
        assert!(suspected_in(tool, &both, 30).is_empty(), "阈值改松了：都正常");
        // 更高的系列（和要的不一样）、额度用完、3.9.19 以前的 other_vendor（没有比例：照存着的说）
        let higher = dict! { "series" => "opus", "label" => "Opus", "verdict" => "ok", "share" => 0.2, "threshold" => 60, "alt" => side("higher") };
        let limit = dict! { "series" => "fable", "label" => "Fable", "verdict" => "limit", "share" => V::None };
        assert!(suspected_in(tool, &doc(vec![limit.copy(), higher]), 60).is_empty());
        let old = dict! { "series" => "opus", "verdict" => "other_vendor", "like" => "GPT", "confidence" => 0.8 };
        assert_eq!(suspected_in(tool, &doc(vec![limit, old]), 60), ["opus"], "没有 label 的说系列");
        assert!(suspected_in(tool, &dict! { "models" => "x" }, 60).is_empty());
        let bare = dict! { "models" => V::List(List::from_vec(vec![V::Dict(fable.copy()), V::from("x"), V::Int(3)])) };
        assert_eq!(suspected_in(tool, &bare, 60), ["Fable"], "没有 checked_epoch、里面混着不是字典的也照样说，不出错");
        // 读文件：没有、不是 JSON 对象时是空的
        let dir = std::env::temp_dir().join(format!("cca-suspects-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let d = dir.to_str().unwrap();
        assert!(suspected(tool, d).is_empty());
        std::fs::write(dir.join(FILE), json::dumps(&V::Dict(both), json::LINE)).unwrap();
        assert_eq!(suspected(tool, d), ["Fable", "Opus"], "单元测试里的阈值是默认的 60%");
        std::fs::write(dir.join(FILE), "[1]").unwrap();
        assert!(suspected(tool, d).is_empty());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// 账号总览里的那一格：比出了结论的系列照现在的阈值说，带着比例；没比出来的不放；不正常的另有一份短的
    #[test]
    fn the_overview_cell_holds_the_verdicts() {
        let tool = crate::core::tool::claude();
        let side = |dir: &str| {
            V::Dict(
                dict! { "like" => "Sonnet", "p" => 0.5, "dir" => dir, "top" => dict! { "id" => "s", "name" => "s", "p" => 0.5 } },
            )
        };
        let doc = |models: Vec<Dict>| {
            dict! { "checked_epoch" => 1.0, "models" => V::List(List::from_vec(models.into_iter().map(V::Dict).collect())) }
        };
        let said = |d: &Dict, thr: i64| {
            let g = glance_in(tool, d, thr);
            (g.all, g.odd)
        };
        let fable = dict! { "series" => "fable", "label" => "Fable", "verdict" => "ok", "share" => 0.924, "threshold" => 60, "alt" => side("lower") };
        let opus = dict! { "series" => "opus", "label" => "Opus", "verdict" => "ok", "share" => 0.55, "threshold" => 50, "alt" => side("lower") };
        let both = doc(vec![fable.copy(), opus.copy()]);
        assert_eq!(said(&both, 50), ("Fable 正常 92% · Opus 正常 55%".to_string(), String::new()), "都正常：短的那一份是空的");
        assert_eq!(
            said(&both, 60),
            ("Fable 正常 92% · Opus 疑似降智 55%".to_string(), "Opus 疑似降智 55%".to_string()),
            "Opus 存的时候阈值是 50：照现在的 60 说"
        );
        // 最像的是更高的系列：和要的不一样，也算不正常的
        let higher = dict! { "series" => "opus", "label" => "Opus", "verdict" => "ok", "share" => 0.2, "threshold" => 60, "alt" => side("higher") };
        assert_eq!(said(&doc(vec![fable.copy(), higher]), 60).1, "Opus 和要的不一样 20%");
        // 没比出来的不放（账号用不了这个模型、额度用完了、没登录、判断不了、没检测成）；一个都没比出来是空的
        let none = |code: &str| dict! { "series" => "fable", "label" => "Fable", "verdict" => code, "share" => V::None };
        for code in ["unavailable", "limit", "login", "unscorable", "not_model", "failed", "新的结论码"] {
            assert_eq!(said(&doc(vec![none(code), opus.copy()]), 50).0, "Opus 正常 55%", "{code}");
            assert_eq!(glance_in(tool, &doc(vec![none(code)]), 60), Glance::default(), "{code}");
        }
        // 3.9.19 以前记下的：像别家的模型算疑似降智，没有比例的只写结论；没有 label 的说系列
        let old = dict! { "series" => "opus", "verdict" => "other_vendor", "like" => "GPT", "confidence" => 0.8 };
        assert_eq!(said(&doc(vec![old]), 60), ("opus 疑似降智".to_string(), "opus 疑似降智".to_string()));
        // 样子不对的文件：照样说，不出错
        assert_eq!(glance_in(tool, &dict! { "models" => "x" }, 60), Glance::default());
        let bare =
            dict! { "models" => V::List(List::from_vec(vec![V::Dict(fable.copy()), V::from("x"), V::Int(3), V::Dict(dict! {})])) };
        assert_eq!(said(&bare, 60).0, "Fable 正常 92%");
    }

    #[test]
    fn versions_the_library_lacks_are_not_judged() {
        let tool = crate::core::tool::claude();
        let bank = [data::Model {
            id: "claude-opus-5.5".into(),
            display_name: "claude-opus-5.5".into(),
            family: "claude".into(),
            family_name: "Claude".into(),
        }];
        let new = |served, code| unseen(tool, "opus", served, code, &bank);
        for code in ["downgraded", "mismatch"] {
            assert_eq!(new(Some("claude-opus-5-6"), code), Some("claude-opus-5-6"), "{code}");
            assert_eq!(new(Some("claude-opus-5-5"), code), None, "库里有：照平常的说");
            assert_eq!(new(Some("opus-turbo"), code), None, "认不出是哪一版");
            assert_eq!(new(None, code), None);
        }
        for code in ["ok", "unscorable", "not_model"] {
            assert_eq!(new(Some("claude-opus-5-6"), code), None, "{code}：像要的系列就是正常，没比出来的说它自己的原因");
        }
        // 工具记下的模型：答出来的头一道的；都没答出来时是头一个记了的
        let sample = |served: &str, text: Option<&str>| Sample {
            expected: 300,
            prompt: String::new(),
            text: text.map(String::from),
            served: served.into(),
            fail: text.is_none().then_some("error"),
            detail: String::new(),
            secs: 1.0,
        };
        let asked = [sample("claude-opus-5-5", None), sample("claude-opus-5-6", Some("1, 2"))];
        assert_eq!(served_of(&asked).as_deref(), Some("claude-opus-5-6"));
        assert_eq!(served_of(&[sample("", None), sample("claude-opus-5-5", None)]).as_deref(), Some("claude-opus-5-5"));
        assert_eq!(served_of(&[]), None);
    }

    #[test]
    fn models_the_plan_lacks_are_not_asked() {
        let summary = dict! { "series" => "fable", "asked" => 0, "valid" => 0, "verdict" => "failed", "note" => V::None };
        let entry = dict! { "series" => "fable", "label" => "Fable", "not_in_plan" => "Pro", "credits" => true, "samples" => V::List(List::new()) };
        assert!(not_in_plan(&entry, "Fable", &summary));
        assert_eq!(summary.str("verdict").as_deref(), Some("unavailable"));
        assert_eq!(summary.str("not_in_plan").as_deref(), Some("Pro"));
        assert_eq!(verdict_label(&summary), "账号用不了这个模型");
        assert_eq!(model_line(&summary), "Pro 套餐不含 Fable（要另外付费），不检测");
        let free = dict! { "verdict" => "failed" };
        assert!(not_in_plan(&dict! { "series" => "astra", "not_in_plan" => "Free", "credits" => false }, "Astra", &free));
        assert_eq!(model_line(&free), "Free 套餐不含 Astra，不检测");
        // 问了的照常判断
        assert!(!not_in_plan(&dict! { "series" => "opus", "label" => "Opus" }, "Opus", &dict! {}));
    }

    /// 挑给检测器的回复和细节里记的：答出来不等于检测器用得上（2026-12-07 的反馈：每行带「RowN:」的那一份检测器不要，
    /// 结果里却写着三份有效）
    #[test]
    fn details_say_how_each_reply_was_read() {
        let sample = |text: Option<&str>, fail: Option<&'static str>| Sample {
            expected: 300,
            prompt: String::new(),
            text: text.map(String::from),
            served: "claude-opus-5-5".into(),
            fail,
            detail: String::new(),
            secs: 1.0,
        };
        let numbers = |from: u32| (0..300).map(|k| ((from + k * 97) % 355 + 1).to_string()).collect::<Vec<_>>();
        let plain = |from: u32| numbers(from).join(", ");
        let rows = |from: u32| {
            let lines: Vec<String> =
                numbers(from).chunks(20).enumerate().map(|(i, row)| format!("Row{}: {}", i + 1, row.join(", "))).collect();
            format!("Need 300 numbers. I'll produce in rows of ~20.\n{}", lines.join("\n"))
        };
        let read = |samples: &[Sample]| {
            let picks = picks_of(samples);
            let said = read_samples(samples, &picks).items().iter().filter_map(V::as_dict).collect::<Vec<_>>();
            let cell = |d: &Dict| {
                (
                    d.get("numbers").and_then(|n| n.as_int()),
                    d.truthy("used"),
                    d.truthy("unlabeled"),
                    d.get("minimum").and_then(|n| n.as_int()),
                )
            };
            (picks.len(), said.iter().map(cell).collect::<Vec<_>>())
        };
        // 反馈里的那一次再补问一道：带标号的那一份检测器读出 21 个数（至少要 165 个），不用；用上的是另外三份
        let asked = [
            sample(Some(&rows(3)), None),
            sample(Some(&plain(5)), None),
            sample(Some(&plain(7)), None),
            sample(Some(&plain(9)), None),
        ];
        let (valid, said) = read(&asked);
        assert_eq!(valid, 3);
        assert_eq!(said[0], (Some(21), false, false, Some(165)));
        assert_eq!(said[1..], [(Some(300), true, false, Some(165)); 3]);
        // 照原样读得出来的不够三份（补问了也不够，或者凑不齐、没补）：带标号的那一份去掉标号用上，记着是去掉标号的；没答出来的、空白的不数个数
        let short = sample(Some("1, 2, 3"), None);
        let asked = [
            sample(Some(&rows(3)), None),
            sample(None, Some("error")),
            sample(Some(&plain(5)), None),
            short,
            sample(Some(" "), None),
        ];
        let (valid, said) = read(&asked);
        assert_eq!(valid, 2);
        assert_eq!(
            said,
            [
                (Some(21), true, true, Some(165)),
                (None, false, false, None),
                (Some(300), true, false, Some(165)),
                (Some(3), false, false, Some(165)),
                (None, false, false, None)
            ]
        );
        // 细节里别的照 fp-sample 记的原样留着（回复还是模型写的那一份，不是去掉标号的）
        let kept = read_samples(&asked, &picks_of(&asked)).get(0).and_then(|v| Sample::from_v(&v)).unwrap();
        assert_eq!(kept, asked[0]);
        // 一道都没问（套餐不含、没登录）：空的
        assert_eq!(read(&[]), (0, Vec::new()));
    }

    #[test]
    fn failures_pick_the_most_important_reason() {
        let tool = crate::core::tool::claude();
        let sample = |fail: &'static str, served: &str, detail: &str| Sample {
            expected: 300,
            prompt: String::new(),
            text: None,
            served: served.into(),
            fail: Some(fail),
            detail: detail.into(),
            secs: 1.0,
        };
        let r = failure_of(tool, &[sample("timeout", "", ""), sample("switched", "claude-opus-5-5", "")]);
        assert_eq!(r, ("unavailable", "Claude Code 改用了 claude-opus-5-5".to_string()));
        assert_eq!(
            failure_of(tool, &[sample("limit", "", "You've hit  your\nusage limit")]),
            ("limit", "You've hit your usage limit".into())
        );
        assert_eq!(failure_of(tool, &[]).0, "login");
        assert_eq!(failure_of(tool, &[sample("tools", "m", "")]).0, "unscorable");
        // 回复是空的：判断不了；别的原因（额度、用不了这个模型）要紧的先说
        assert_eq!(failure_of(tool, &[sample("empty", "", "")]), ("unscorable", "回复是空的".to_string()));
        assert_eq!(failure_of(tool, &[sample("empty", "", ""), sample("limit", "", "usage limit")]).0, "limit");
        assert_eq!(failure_of(tool, &[sample("empty", "", ""), sample("tools", "m", "")]).1, "回答前用了工具");
        assert_eq!(failure_of(tool, &[sample("error", "", "boom"), sample("login", "", "")]).0, "login");
    }
}
