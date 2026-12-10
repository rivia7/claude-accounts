//! 判别器（docs/dev/swarm.md「判别器」）：一件活交给哪个工具、哪个模型合适，单说一句适不适合 Claude Code（改代码、跑命令的活
//! Claude Code 合适；纯文字的 LLM 任务 Gemini 4 Carbon 可能更合适；可能被 Claude 的 safeguards 拦下的活别交给 Claude）。cca 本地算，
//! 几毫秒，不另外调模型：
//! 1. 归类：领队给 `kind`（它本来就是模型，给自己的活归类最准），没给的按关键词粗分（`guess`）
//! 2. 偏好表：每一类按先后列模型（`DEFAULT` 是 2026-12-10 维护者定的两条，用户的 `~/.cca/swarm-route.json` 盖过它）
//! 3. 只在圈定的账号里挑：没登录的、套餐里没有那个模型的排掉；额度不多的、上次检测疑似降智的、已经有队员在用的、要另外付费的
//!    往后排；本机以前同一类的活怎么样（`~/.cca/swarm/route-history.jsonl`）写进理由
//! 4. Claude 的 safeguards（`Guard`）：领队说这件活可能被拦（`safeguard`），或者这次协作里 Claude 的队员同一类的活被拦过（宿主照会话
//!    记录认出来记下的 `flagged`），Claude 的模型（Claude Code 的，Antigravity 里的 Claude）都排掉；别的类被拦过的往后排。拦下以后
//!    Claude Code 那个会话往后都换成后备模型（2.1.341 实测：Fable 5.2 → Opus 4.8），或者停下等人选
//! 5. 返回排好的候选：工具、模型、账号、理由。只给建议：账号还是领队点名（第 1 条）
//!
//! 换判别器：config.json 的 `swarm_judge` 指一个命令，stdin 给 JSON，stdout 回排好的候选；10 秒没回、出错就用内置的

use super::board::one_line;
use super::quota;
use super::state::{self, Swarm};
use crate::cmd::fingerprint::plans::{self, Access};
use crate::cmd::fingerprint::report;
use crate::cmd::fingerprint::verdict::targets;
use crate::core::base::{CCA_HOME, CFG};
use crate::core::model::{acct_id, adir};
use crate::core::tool::{tools, Kind, Tool, Using};
use crate::dict;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::time::time;

/// 几类活：(名字, 给人看的说法)
pub const KINDS: [(&str, &str); 6] = [
    ("code", "改代码、跑测试"),
    ("review", "只读代码（审查、找问题）"),
    ("text", "纯文字（写、改、翻译、总结、抽取）"),
    ("research", "要联网查"),
    ("vision", "看图、读 PDF"),
    ("reason", "推理、算法"),
];
/// 默认的偏好表：维护者 2026-12-10 定的，只写两条（code 先 Claude Code 的 Fable、Opus，text 先 Gemini 4 Carbon），别的类不排先后
const DEFAULT: [(&str, &[&str]); 2] = [("code", &["claude:fable", "claude:opus"]), ("text", &["agy:gemini-4-carbon"])];
/// 默认的那一份是哪天定的（给人看）
pub const DEFAULT_SINCE: &str = "2026-12-10";
/// 偏好表之外的那一条（`cca swarm route --show` 列在表后面；三个 App 的 `swarmRouteAbout` 说的是同一件事）
const SAFEGUARD_RULE: &str =
    "可能被 Claude 的 safeguards 拦下的活（领队说的，或者这次协作里同一类的活被拦过）：不推荐 Claude 的模型";
/// 额度用到这么多（百分之几）算不多了
const LOW_QUOTA: i64 = 90;
/// 外部判别器最多等多久（秒）
const JUDGE_WAIT: f64 = 10.0;
/// 本机的历史最多留多大（字节；多了只留后一半）
const HISTORY_MAX: u64 = 1 << 20;

fn table_file() -> String {
    path::join(&CCA_HOME, "swarm-route.json")
}

fn history_file() -> String {
    path::join(&state::root(), "route-history.jsonl")
}

pub fn kind_ok(k: &str) -> bool {
    KINDS.iter().any(|(n, _)| *n == k)
}

pub fn kind_text(k: &str) -> &'static str {
    KINDS.iter().find(|(n, _)| *n == k).map_or("", |(_, t)| t)
}

/// 一类的短说法（括号前面的那一截：「纯文字（写、改……）」是「纯文字」）：看板上那一行用
fn kind_short(k: &str) -> &'static str {
    let t = kind_text(k);
    t.split('（').next().unwrap_or(t)
}

/// 模型给人看的名字：fable → Fable，gemini-4-carbon → Gemini 4 Carbon，gpt-6.2-sol → GPT-6.2 Sol，claude-opus-5-5 → Claude Opus 5.5；
/// 空的（照那个工具自己的默认）是「默认模型」
pub fn model_label(m: &str) -> String {
    if m.is_empty() {
        return "默认模型".into();
    }
    let mut out: Vec<String> = Vec::new();
    for part in m.split('-') {
        let num = !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit() || b == b'.');
        match out.last_mut() {
            Some(last) if num && last.chars().last().is_some_and(|c| c.is_ascii_digit()) => {
                last.push('.');
                last.push_str(part);
            }
            Some(last) if num && last == "GPT" => {
                last.push('-');
                last.push_str(part);
            }
            _ if part.eq_ignore_ascii_case("gpt") => out.push("GPT".into()),
            _ => {
                let mut c = part.chars();
                out.push(c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default());
            }
        }
    }
    out.join(" ")
}

/// 偏好表里的一项：哪种工具的哪个模型
#[derive(Clone)]
pub struct Pref {
    pub tool: &'static Tool,
    pub model: String,
}

impl PartialEq for Pref {
    fn eq(&self, o: &Pref) -> bool {
        self.tool.name == o.tool.name && self.model == o.model
    }
}

impl std::fmt::Debug for Pref {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.spec())
    }
}

impl Pref {
    /// `工具:模型`，或者只写模型（照三种工具的模型表认，只认得一种时）
    pub fn parse(s: &str) -> Result<Pref, String> {
        let s = s.trim();
        if let Some((t, m)) = s.split_once(':') {
            let tool = quota::tool_named(t.trim()).ok_or_else(|| format!("没有 {t} 这种工具：claude、codex、agy"))?;
            let m = m.trim();
            if !crate::cmd::remote::template::model_ok(m) || m.is_empty() {
                return Err(format!("模型的名字用不了：{m}"));
            }
            return Ok(Pref { tool, model: m.to_string() });
        }
        let hits: Vec<&'static Tool> = tools().iter().filter(|t| t.models.contains(&s)).collect();
        match hits.as_slice() {
            [t] => Ok(Pref { tool: t, model: s.to_string() }),
            [] => Err(format!("认不出 {s} 这个模型：写成「工具:模型」，像 agy:gemini-4-carbon")),
            _ => Err(format!("{s} 几种工具都有：写成「工具:模型」")),
        }
    }

    pub fn spec(&self) -> String {
        format!("{}:{}", self.tool.name, self.model)
    }

    /// 「Antigravity · Gemini 4 Carbon」
    pub fn label(&self) -> String {
        format!("{} · {}", self.tool.product, model_label(&self.model))
    }
}

/// 偏好表：每一类排好的模型（没写的类是空的：不排先后）；custom：用的是用户自己的那一份
pub struct Table {
    pub kinds: Vec<(&'static str, Vec<Pref>)>,
    pub custom: bool,
}

fn default_table() -> Vec<(&'static str, Vec<Pref>)> {
    KINDS
        .iter()
        .map(|(k, _)| {
            let prefs = DEFAULT.iter().find(|(d, _)| d == k).map(|(_, l)| l.iter().filter_map(|s| Pref::parse(s).ok()).collect());
            (*k, prefs.unwrap_or_default())
        })
        .collect()
}

/// 现在的偏好表：用户的 `~/.cca/swarm-route.json`（`{"v":1,"kinds":{"code":["claude:fable",…],…}}`，写了的类盖过默认的；认不出的项跳过）
pub fn table() -> Table {
    let mut kinds = default_table();
    let Some(user) = crate::py::fs::load_quiet(&table_file()).and_then(|v| v.as_dict()).and_then(|d| d.dict("kinds")) else {
        return Table { kinds, custom: false };
    };
    for (k, prefs) in kinds.iter_mut() {
        if let Some(l) = user.list(k) {
            *prefs = l.items().iter().filter_map(|x| x.as_str().and_then(|s| Pref::parse(s).ok())).collect();
        }
    }
    Table { kinds, custom: true }
}

impl Table {
    pub fn prefs(&self, kind: &str) -> &[Pref] {
        self.kinds.iter().find(|(k, _)| *k == kind).map_or(&[], |(_, p)| p.as_slice())
    }

    /// 给界面 App、手机的（PROTOCOL 9.6 的 `swarm route --show --json`、手机的 MANAGE `swarm_route`）
    pub fn doc(&self) -> Dict {
        let kinds = List::new();
        for (k, prefs) in &self.kinds {
            let models = List::new();
            for p in prefs {
                models.push(dict! { "tool" => p.tool.name, "model" => p.model.as_str(), "label" => p.label() });
            }
            kinds.push(dict! { "kind" => *k, "text" => kind_text(k), "models" => models });
        }
        let choices = List::new();
        for t in tools() {
            for m in t.models {
                let p = Pref { tool: t, model: m.to_string() };
                choices.push(dict! { "tool" => t.name, "model" => *m, "label" => p.label() });
            }
        }
        dict! {
            "version" => 1, "kind" => "swarm_route", "custom" => self.custom, "default_since" => DEFAULT_SINCE,
            "kinds" => kinds, "choices" => choices, "judge" => judge_cmd().is_some(),
        }
    }
}

/// 改一类的先后（空的是不排先后）：写进用户的那一份（别的类照现在的）
pub fn set_kind(kind: &str, models: &[String]) -> Result<(), String> {
    if !kind_ok(kind) {
        return Err(format!("没有 {kind} 这一类：{}", KINDS.map(|(k, _)| k).join("、")));
    }
    let mut prefs: Vec<Pref> = Vec::new();
    for m in models.iter().flat_map(|m| m.split(',')).map(str::trim).filter(|m| !m.is_empty()) {
        let p = Pref::parse(m)?;
        if !prefs.contains(&p) {
            prefs.push(p);
        }
    }
    let t = table();
    let kinds = Dict::new();
    for (k, ps) in &t.kinds {
        let list = List::new();
        for p in if *k == kind { &prefs } else { ps } {
            list.push(p.spec());
        }
        kinds.set(*k, list);
    }
    let doc = dict! { "v" => 1, "kinds" => kinds, "at" => time() };
    crate::py::fs::save_json(&table_file(), &V::Dict(doc), Some(0o600), false).map_err(|e| format!("{e:?}"))
}

/// 回到 cca 默认的那一份
pub fn reset() -> Result<(), String> {
    match std::fs::remove_file(table_file()) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("删不了 {}：{e}", table_file())),
    }
}

// --- 归类 ----------------------------------------------------------------------------------------------------------------

/// 没给类的按关键词粗分（先看最特别的：看图、联网、只读、纯文字、推理；都不像的当改代码）
pub fn guess(task: &str) -> &'static str {
    let t = task.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if any(&["截图", "图片", "照片", "这张图", "看图", "pdf", "screenshot", "image", "photo", "diagram"]) {
        return "vision";
    }
    if any(&["联网", "上网", "搜索", "查一下最新", "调研", "网上", "search the web", "research", "look up", "browse"])
    {
        return "research";
    }
    let edits = any(&["修", "改代码", "实现", "重构", "加上", "测试", "编译", "fix", "implement", "refactor", "build", "test"]);
    if !edits && any(&["审查", "评审", "review", "找问题", "找 bug", "读一遍代码", "看看代码", "audit"]) {
        return "review";
    }
    if !edits
        && any(&[
            "翻译",
            "总结",
            "摘要",
            "改写",
            "润色",
            "文案",
            "文章",
            "邮件",
            "出题",
            "抽取",
            "提取",
            "写一篇",
            "说明文",
            "translate",
            "summar",
            "rewrite",
            "proofread",
            "essay",
            "email",
            "draft",
            "extract",
        ])
    {
        return "text";
    }
    if !edits && any(&["证明", "推导", "算法", "复杂度", "数学", "prove", "algorithm", "complexity", "math"]) {
        return "reason";
    }
    "code"
}

// --- 候选 ----------------------------------------------------------------------------------------------------------------

/// 领队问的：活、类、几个特征
#[derive(Clone, Debug, Default)]
pub struct Ask {
    pub task: String,
    pub kind: Option<String>,
    /// 改不改文件、跑不跑命令（领队说的；不知道是 None）。适不适合 Claude Code 只看跑不跑命令（和类是不是 code）：协作里队员的活
    /// 几乎都要写文件，写个 README 也算改文件（2026-12-10 真账号试用）
    pub edits: Option<bool>,
    pub runs: Option<bool>,
    /// 大概要读多少（领队的话，原样写进理由）
    pub reads: String,
    /// 领队说这件活可能被 Claude 的 safeguards 拦下（网络安全、和生物研究沾边的活常被拦）
    pub safeguard: Option<bool>,
}

/// 这件活可能被 Claude 的 safeguards 拦下：Claude 的模型都排掉。by 是谁说的（lead：领队；swarm：这次协作里同一类的活被拦过），
/// why 是给人看的一句（「领队说这件活可能被 Claude 的 safeguards 拦下」「这次协作里 w1 这一类的活被 Claude 的 safeguards 拦过（网络安全）」）
#[derive(Clone, Debug, PartialEq)]
pub struct Guard {
    pub by: &'static str,
    pub why: String,
}

/// safeguards 拦下的类别（API 的 `stop_details.category`，Claude Code 记在 `apiRefusalCategory`）给人看的说法；认不出的原样
pub fn category_text(c: &str) -> String {
    match c {
        "cyber" => "网络安全".into(),
        "bio" => "生物".into(),
        other => other.to_string(),
    }
}

/// 是不是 Claude 的模型：Claude Code 的（不管哪个模型），Antigravity 里的 Claude（模型名 claude- 开头）；Codex、Antigravity 的默认模型
/// 不是
pub fn is_claude(tool: &Tool, model: &str) -> bool {
    tool.kind == Kind::Claude || model.to_ascii_lowercase().starts_with("claude")
}

/// 这件活要不要躲开 Claude：领队说了的照它说的（说不沾边的就不躲：同一类的活不一定都沾边）；没说的看这次协作里同一类的活有没有
/// 被拦过（最近的那一次）。不照关键词猜：误判会把普通的安全修复也从 Claude 那里挪走
fn guard_of(kind: &str, ask: &Ask, flagged: &[Flagged]) -> Option<Guard> {
    match ask.safeguard {
        Some(true) => Some(Guard { by: "lead", why: "领队说这件活可能被 Claude 的 safeguards 拦下".into() }),
        Some(false) => None,
        None => flagged.iter().rev().find(|f| f.kind == kind).map(|f| Guard { by: "swarm", why: f.said(true) }),
    }
}

/// 这次协作里被 Claude 的 safeguards 拦下的一轮（宿主贴结果时照队员的会话记录认出来记下的，`record_flag`）
#[derive(Clone, Debug, PartialEq)]
pub struct Flagged {
    pub kind: String,
    pub worker: String,
    /// API 给的类别（cyber、bio……；没给是空的）
    pub category: String,
}

impl Flagged {
    /// 「这次协作里 w1 这一类的活被 Claude 的 safeguards 拦过（网络安全）」；别的类的说「w1 的 code 类活」
    fn said(&self, same_kind: bool) -> String {
        let whose = if same_kind {
            format!("{} 这一类的活", self.worker)
        } else {
            format!("{} 的 {} 类活", self.worker, self.kind)
        };
        let cat = if self.category.is_empty() { String::new() } else { format!("（{}）", category_text(&self.category)) };
        format!("这次协作里 {whose}被 Claude 的 safeguards 拦过{cat}")
    }
}

/// 这次协作里被拦过的，照记下的先后
fn flagged_in(swarm: &str) -> Vec<Flagged> {
    let Ok(text) = std::fs::read_to_string(history_file()) else { return Vec::new() };
    text.lines()
        .filter_map(|l| json::loads(l).ok()?.as_dict())
        .filter(|d| d.str("state").as_deref() == Some("flagged") && d.str("swarm").as_deref() == Some(swarm))
        .map(|d| {
            let s = |k: &str| d.str(k).map(|x| x.to_string()).unwrap_or_default();
            Flagged { kind: s("kind"), worker: s("worker"), category: s("category") }
        })
        .collect()
}

/// 一个候选：哪个账号用哪个模型
#[derive(Clone)]
pub struct Cand {
    pub tool: &'static Tool,
    pub key: String,
    pub model: String,
    /// 在偏好表里排第几（不在表里是 None）
    pub pref: Option<usize>,
    /// 往后排的原因（额度不多、疑似降智、有队员在用、要另外付费）
    pub worse: Vec<String>,
    pub reasons: Vec<String>,
}

impl Cand {
    fn label(&self) -> String {
        Pref { tool: self.tool, model: self.model.clone() }.label()
    }

    fn doc(&self) -> Dict {
        let reasons = List::new();
        for r in self.reasons.iter().chain(&self.worse) {
            reasons.push(r.as_str());
        }
        dict! {
            "tool" => self.tool.name, "model" => self.model.as_str(), "label" => self.label(), "account" => quota::shown(&self.key),
            "preferred" => self.pref.is_some(), "deprioritized" => !self.worse.is_empty(), "reasons" => reasons,
        }
    }
}

/// 判下来的
#[derive(Clone)]
pub struct Verdict {
    pub kind: String,
    /// lead（领队给的）、guess（照关键词猜的）、judge（外部判别器改的）
    pub kind_by: &'static str,
    pub cands: Vec<Cand>,
    /// 排掉的：(工具, 账号, 原因)
    pub excluded: Vec<(&'static Tool, String, String)>,
    /// 适不适合 Claude Code：yes、no、either，和一句话
    pub fit: (&'static str, String),
    /// 可能被 Claude 的 safeguards 拦下（Claude 的都排掉了）
    pub guard: Option<Guard>,
    /// builtin、external
    pub judge: &'static str,
    pub note: String,
}

/// 一个账号缓存的用量里用得最多的那一档（百分之几）和说法；模型是 agy 的哪一组的照组名挑（Gemini、Claude）
fn quota_of(row: &Dict, tool: &Tool, model: &str) -> Option<(i64, String)> {
    let u = row.dict("usage")?;
    let used = |d: &Dict| -> Option<i64> {
        if d.truthy("reset") {
            return Some(0);
        }
        d.get("utilization").and_then(|x| x.as_num()).filter(|p| p.is_finite()).map(|p| (p + 0.5).floor().clamp(0.0, 100.0) as i64)
    };
    let mut worst: Option<(i64, String)> = None;
    let mut see = |p: i64, name: String| {
        if worst.as_ref().is_none_or(|(w, _)| p > *w) {
            worst = Some((p, name));
        }
    };
    for (k, name) in [("five_hour", "5h"), ("seven_day", "周")] {
        if let Some(p) = u.dict(k).as_ref().and_then(used) {
            see(p, name.to_string());
        }
    }
    if tool.kind == Kind::Agy {
        let family = if model.starts_with("claude") { "claude" } else { "gemini" };
        for g in u.list("quota_groups").map(|l| l.items()).unwrap_or_default().iter().filter_map(|g| g.as_dict()) {
            let name = g.str("name").map(|n| n.to_string()).unwrap_or_default();
            if !model.is_empty() && !name.to_lowercase().contains(family) {
                continue;
            }
            let most = g.list("buckets").and_then(|b| {
                b.items().iter().filter_map(|x| x.as_dict()).filter(|x| !x.truthy("disabled")).filter_map(|x| used(&x)).max()
            });
            if let Some(p) = most {
                see(p, name);
            }
        }
    }
    worst
}

/// 这个模型是这种工具检测的第几个系列（targets：0 是旗舰，1 是次旗舰）；不是要检测的那两个是 None
fn series_of(tool: &Tool, model: &str) -> Option<(usize, &'static str)> {
    let m = model.to_ascii_lowercase();
    targets(tool.kind).iter().position(|t| m.contains(t.series)).map(|i| (i, targets(tool.kind)[i].label))
}

/// 本机以前同一类的活（route-history.jsonl）
#[derive(Default)]
struct Past {
    done: i64,
    failed: i64,
    commits: i64,
    /// 被 Claude 的 safeguards 拦下（宿主照会话记录认出来记的 `flagged`）
    flagged: i64,
    /// 平均干了多久（秒；没记时间的不算）
    secs: f64,
}

fn past(kind: &str, tool: &str, model: &str) -> Option<Past> {
    let text = std::fs::read_to_string(history_file()).ok()?;
    let mut p = Past::default();
    let (mut total, mut timed) = (0.0, 0);
    for d in text.lines().filter_map(|l| json::loads(l).ok()?.as_dict()) {
        let s = |k: &str| d.str(k).map(|x| x.to_string()).unwrap_or_default();
        if s("kind") != kind || s("tool") != tool || s("model") != model {
            continue;
        }
        if d.truthy("commit") {
            p.commits += 1;
            continue;
        }
        match s("state").as_str() {
            "done" => p.done += 1,
            "failed" | "ended" => p.failed += 1,
            "flagged" => {
                p.flagged += 1;
                continue;
            }
            _ => continue,
        }
        if let Some(x) = d.get("secs").and_then(|v| v.as_num()).filter(|x| x.is_finite() && *x > 0.0) {
            total += x;
            timed += 1;
        }
    }
    if timed > 0 {
        p.secs = total / f64::from(timed);
    }
    (p.done + p.failed + p.commits + p.flagged > 0).then_some(p)
}

fn minutes(secs: f64) -> String {
    if secs < 90.0 {
        format!("{} 秒", secs.round() as i64)
    } else {
        format!("{} 分钟", (secs / 60.0).round() as i64)
    }
}

/// 圈定的账号（不在协作里时：三种工具账号表里的全部）：(工具, 键)
fn accounts_of(sw: Option<&Swarm>) -> Vec<(&'static Tool, String)> {
    match sw {
        Some(sw) => sw
            .allow
            .iter()
            .filter_map(|a| {
                let tool = quota::tool_named(&a.tool)?;
                Some((tool, quota::key_of(tool, &a.id)?))
            })
            .collect(),
        None => tools().iter().flat_map(|t| quota::keys(t).into_iter().map(move |k| (t, k))).collect(),
    }
}

/// 有队员在用的账号：(工具, 账号的编号) → 队员的名字
fn busy_of(sw: Option<&Swarm>) -> Vec<(String, String, String)> {
    let Some(sw) = sw else { return Vec::new() };
    sw.live()
        .filter(|w| super::mcp::holds_now(w))
        .filter_map(|w| Some((w.tool.clone(), acct_id(&w.key, quota::tool_named(&w.tool)?), w.name.clone())))
        .collect()
}

/// 判一次：内置的判别器；config.json 设了外部判别器时再照它排（它改了归类就照新的类重新判一次再排）
pub fn judge(sw: Option<&Swarm>, ask: &Ask) -> Verdict {
    let mut v = builtin(sw, ask);
    if let Some(cmd) = judge_cmd() {
        external(&cmd, ask, &mut v, |k| builtin(sw, &Ask { kind: Some(k.to_string()), ..ask.clone() }));
    }
    v
}

/// 内置的判别器
fn builtin(sw: Option<&Swarm>, ask: &Ask) -> Verdict {
    let (kind, kind_by) = match ask.kind.as_deref().filter(|k| kind_ok(k)) {
        Some(k) => (KINDS.iter().find(|(n, _)| *n == k).map_or("code", |(n, _)| *n), "lead"),
        None => (guess(&ask.task), "guess"),
    };
    let t = table();
    let prefs = t.prefs(kind).to_vec();
    let busy = busy_of(sw);
    // Claude 的 safeguards：领队说的，或者这次协作里同一类的活被拦过，Claude 的都排掉；没排掉时这次协作里被拦过的（别的类的，
    // 或者领队说这件不沾边）让 Claude 的往后排
    let flagged = sw.map(|s| flagged_in(&s.id)).unwrap_or_default();
    let guard = guard_of(kind, ask, &flagged);
    let warned = if guard.is_some() { None } else { flagged.last().map(|f| f.said(f.kind == kind)) };
    let mut cands: Vec<Cand> = Vec::new();
    let mut excluded: Vec<(&'static Tool, String, String)> = Vec::new();
    for (tool, key) in accounts_of(sw) {
        let row = quota::row(tool, &key).unwrap_or_default();
        match row.str("login").as_deref() {
            Some("logged_in" | "api") => {}
            Some("email_mismatch") => {
                excluded.push((tool, key, "登录的不是这个邮箱".into()));
                continue;
            }
            _ => {
                excluded.push((tool, key, "没登录".into()));
                continue;
            }
        }
        // 这个账号要看的模型：偏好表里这种工具的；表里没有这种工具的，照它自己的默认
        let mine: Vec<(Option<usize>, String)> =
            prefs.iter().enumerate().filter(|(_, p)| p.tool.name == tool.name).map(|(i, p)| (Some(i), p.model.clone())).collect();
        let mut models = if mine.is_empty() { vec![(None, String::new())] } else { mine };
        if guard.is_some() {
            models.retain(|(_, m)| !is_claude(tool, m));
            if models.is_empty() {
                if tool.kind == Kind::Claude {
                    excluded.push((tool, key, "可能被 Claude 的 safeguards 拦下".into()));
                    continue;
                }
                // 偏好表里这种工具只列了 Claude 的模型（Antigravity 里的 Claude）：照它自己的默认
                models.push((None, String::new()));
            }
        }
        let plan = {
            let _u = Using::tool(tool);
            if row.truthy("api") {
                None
            } else {
                plans::of(tool, &key)
            }
        };
        let suspected = {
            let _u = Using::tool(tool);
            report::suspected(tool, &adir(&key))
        };
        let quota = quota_of(&row, tool, "");
        for (pref, model) in models {
            let mut c = Cand { tool, key: key.clone(), model: model.clone(), pref, worse: Vec::new(), reasons: Vec::new() };
            match pref {
                Some(i) => c.reasons.push(format!("偏好表 {kind} 第 {} 位", i + 1)),
                None if prefs.is_empty() => c.reasons.push(format!("{kind} 这一类不排先后")),
                None => c.reasons.push(format!("偏好表 {kind} 里没有 {}", tool.product)),
            }
            if let (Some(p), Some((i, label))) = (&plan, series_of(tool, &model)) {
                match plans::access(tool.kind, p, i) {
                    Access::No => {
                        excluded.push((tool, key.clone(), format!("{} 套餐没有 {}", p.label, model_label(&model))));
                        continue;
                    }
                    Access::Credits => c.worse.push(format!("{} 套餐用 {label} 要另外付费", p.label)),
                    Access::Included => {}
                }
            }
            match quota_of(&row, tool, &model).or_else(|| quota.clone()) {
                Some((p, name)) if p >= 100 => c.worse.push(format!("额度用完了（{name} {p}%）")),
                Some((p, name)) if p >= LOW_QUOTA => c.worse.push(format!("额度不多（{name} {p}%）")),
                Some((p, name)) => c.reasons.push(format!("额度 {name} {p}%")),
                None => {}
            }
            if let Some((_, label)) = series_of(tool, &model) {
                if suspected.iter().any(|s| s == label) {
                    c.worse.push(format!("上次检测 {label} 疑似降智"));
                }
            } else if model.is_empty() && !suspected.is_empty() {
                c.worse.push(format!("上次检测 {} 疑似降智", suspected.join("、")));
            }
            if let Some((_, _, w)) = busy.iter().find(|(bt, id, _)| bt == tool.name && *id == acct_id(&key, tool)) {
                c.worse.push(format!("已经有队员 {w} 在用（一个账号同时只开一个队员）"));
            }
            if let Some(w) = warned.as_ref().filter(|_| is_claude(tool, &model)) {
                c.worse.push(w.clone());
            }
            if let Some(p) = past(kind, tool.name, &model) {
                let mut s = format!("本机以前 {kind} 类：做完 {} 次", p.done);
                if p.failed > 0 {
                    s.push_str(&format!("、没做完 {} 次", p.failed));
                }
                if p.commits > 0 {
                    s.push_str(&format!("、提交过 {} 次", p.commits));
                }
                if p.flagged > 0 {
                    s.push_str(&format!("、被 Claude 的 safeguards 拦过 {} 次", p.flagged));
                }
                if p.secs > 0.0 {
                    s.push_str(&format!("，平均 {}", minutes(p.secs)));
                }
                c.reasons.push(s);
            }
            if !ask.reads.trim().is_empty() {
                c.reasons.push(format!("要读的：{}", one_line(&ask.reads, 60).0));
            }
            cands.push(c);
        }
    }
    // 先后：不用往后排的在前；同一档里偏好表的先、照表里的先后；再照账号表
    cands.sort_by_key(|c| (!c.worse.is_empty(), c.pref.is_none(), c.pref.unwrap_or(usize::MAX)));
    let fit = fit_of(kind, ask, &prefs, &cands, guard.as_ref());
    Verdict { kind: kind.to_string(), kind_by, cands, excluded, fit, guard, judge: "builtin", note: String::new() }
}

/// 适不适合 Claude Code。可能被 Claude 的 safeguards 拦下的别交给 Claude（Claude 的都排掉了）；别的只看类是不是改代码、跑不跑命令：
/// 改不改文件不算（协作里队员的活几乎都要写文件，写个 README 也算，2026-12-10 真账号试用）
fn fit_of(kind: &str, ask: &Ask, prefs: &[Pref], cands: &[Cand], guard: Option<&Guard>) -> (&'static str, String) {
    if let Some(g) = guard {
        let to = match cands.first() {
            Some(c) => format!("可以交给 {}", c.label()),
            None => "圈定的账号里没有别的能用".into(),
        };
        let why = &g.why;
        return ("no", format!("别交给 Claude：{why}（拦下以后 Claude Code 那个会话往后都换成后备模型，或者停下等人选），{to}"));
    }
    let harness = kind == "code" || ask.runs == Some(true);
    let top = prefs.first();
    let have = |p: &Pref| cands.iter().any(|c| c.tool.name == p.tool.name && c.model == p.model);
    match top {
        Some(p) if p.tool.kind != Kind::Claude && !harness && have(p) => {
            ("no", format!("不一定要 Claude Code：{}的活，{} 可能更合适", kind_text(kind), p.label()))
        }
        Some(p) if p.tool.kind != Kind::Claude && !harness => {
            ("either", format!("{} 可能更合适，可圈定的账号里没有它：Claude Code 也做得了", p.label()))
        }
        _ if harness => ("yes", "适合 Claude Code：改代码、跑命令的活".into()),
        Some(p) if p.tool.kind == Kind::Claude => ("yes", format!("适合 Claude Code：偏好表 {kind} 先 {}", p.label())),
        _ => ("either", format!("Claude Code 做得了，{kind} 这一类不排先后：看额度和本机的历史")),
    }
}

/// config.json 的 `swarm_judge`（外部判别器的命令）
fn judge_cmd() -> Option<String> {
    crate::py::fs::load_quiet(&CFG)
        .and_then(|c| c.as_dict())
        .and_then(|c| c.str("swarm_judge").map(|s| s.trim().to_string()))
        .filter(|s| !s.is_empty())
}

/// 外部判别器：stdin 给活、类、候选和各自的状态（账号只给名字），stdout 回 `{"candidates":[{"tool","model","account","reasons"}],
/// "kind"?,"note"?}`。它改了归类（kind）时先照新的类重新判一次（rebuild：候选的模型、排掉的、适不适合 Claude Code 都照新的类），
/// 再照它的先后排：只认候选里有的（排掉的回不来；模型对不上时认同一个账号的），它没提的接在后面；10 秒没回、出错、回的不对就用内置的。
/// 不给它任何密钥：环境里去掉凭证类的变量
fn external(cmd: &str, ask: &Ask, v: &mut Verdict, rebuild: impl Fn(&str) -> Verdict) {
    let cands = List::new();
    for c in &v.cands {
        cands.push(c.doc());
    }
    let input = dict! {
        "v" => 1, "task" => ask.task.as_str(), "kind" => v.kind.as_str(), "kind_by" => v.kind_by,
        "edits" => ask.edits.map_or(V::None, V::Bool), "runs" => ask.runs.map_or(V::None, V::Bool), "reads" => ask.reads.as_str(),
        "safeguard" => ask.safeguard.map_or(V::None, V::Bool), "avoid_claude" => v.guard.is_some(),
        "candidates" => cands,
    };
    let env: Vec<(String, String)> =
        crate::py::proc::environ().into_iter().filter(|(k, _)| !crate::core::base::SETTINGS_BAD.matches(k)).collect();
    let done = crate::py::proc::Cmd::new(["/bin/sh", "-c", cmd])
        .env(env)
        .input(json::dumps(&V::Dict(input), json::LINE).into_bytes())
        .capture()
        .timeout(JUDGE_WAIT)
        .run();
    let fail = |v: &mut Verdict, why: &str| v.note = format!("外部判别器没用上（{why}），用的是内置的");
    let out = match done {
        Ok(d) if d.rc == 0 => d.stdout,
        Ok(d) if d.rc < 0 => return fail(v, "超时了"),
        Ok(d) => return fail(v, &format!("退出码 {}", d.rc)),
        Err(_) => return fail(v, "起不来"),
    };
    let Some(doc) = json::loads(String::from_utf8_lossy(&out).trim()).ok().and_then(|x| x.as_dict()) else {
        return fail(v, "输出不是 JSON");
    };
    let Some(list) = doc.list("candidates") else { return fail(v, "输出里没有 candidates") };
    let kind = doc.str("kind").filter(|k| kind_ok(k) && **k != *v.kind).map(|k| k.to_string());
    let mut base = match &kind {
        Some(k) => rebuild(k),
        None => v.clone(),
    };
    let mut order: Vec<Cand> = Vec::new();
    let mut rest = std::mem::take(&mut base.cands);
    for x in list.items().iter().filter_map(|x| x.as_dict()) {
        let s = |k: &str| x.str(k).map(|y| y.to_string()).unwrap_or_default();
        let mine = |c: &Cand| c.tool.name == s("tool") && quota::shown(&c.key) == s("account");
        let Some(i) = rest.iter().position(|c| mine(c) && c.model == s("model")).or_else(|| rest.iter().position(mine)) else {
            continue;
        };
        let mut c = rest.remove(i);
        let said: Vec<String> = x
            .list("reasons")
            .map(|l| l.items())
            .unwrap_or_default()
            .iter()
            .filter_map(|r| r.as_str().map(|r| one_line(r, 120).0))
            .filter(|r| !r.is_empty())
            .take(3)
            .collect();
        c.reasons.splice(0..0, said);
        order.push(c);
    }
    if order.is_empty() && !rest.is_empty() {
        return fail(v, "它回的候选都不在这里");
    }
    order.extend(rest);
    base.cands = order;
    base.judge = "external";
    if kind.is_some() {
        base.kind_by = "judge";
    }
    if let Some(n) = doc.str("note") {
        base.note = one_line(&n, 200).0;
    }
    *v = base;
}

impl Verdict {
    /// 给领队、界面的（`swarm_route`、`swarm_start` 的 `route`、`cca swarm route --json`）
    pub fn doc(&self, max: usize) -> Dict {
        let cands = List::new();
        for c in self.cands.iter().take(max) {
            cands.push(c.doc());
        }
        let excluded = List::new();
        for (t, k, why) in &self.excluded {
            excluded.push(dict! { "tool" => t.name, "account" => quota::shown(k), "why" => why.as_str() });
        }
        let d = dict! {
            "kind" => self.kind.as_str(), "kind_text" => kind_text(&self.kind), "kind_by" => self.kind_by,
            "claude_code" => self.fit.0, "fit" => self.fit.1.as_str(), "candidates" => cands, "excluded" => excluded,
            "judge" => self.judge, "advice_only" => true,
        };
        if !self.note.is_empty() {
            d.set("note", self.note.as_str());
        }
        if let Some(g) = &self.guard {
            d.set("safeguard", dict! { "by" => g.by, "why" => g.why.as_str() });
        }
        d
    }

    /// 看板上的那一条：每个成员的上下文里都有，要短——类、建议的前两个（程序名和模型名，不写账号）、适不适合 Claude Code 的结论；
    /// 为什么只写在领队拿到的结论里（doc、text）。「api 的活归为「改代码、跑测试」（code）：建议 Claude Code · Fable，其次 Codex · GPT-6.2 Sol；适合 Claude Code」
    pub fn board_line(&self, worker: &str) -> String {
        let mut seen: Vec<String> = Vec::new();
        for c in &self.cands {
            let l = c.label();
            if !seen.contains(&l) {
                seen.push(l);
            }
        }
        let top = seen.iter().take(2).cloned().collect::<Vec<_>>().join("，其次 ");
        let pick = if top.is_empty() { "圈定的账号里没有能用的".to_string() } else { format!("建议 {top}") };
        let whose = if worker.is_empty() { String::new() } else { format!("{worker} 的活") };
        let fit = match self.fit.0 {
            _ if self.guard.is_some() => "别交给 Claude（可能被 Claude 的 safeguards 拦下）",
            "yes" => "适合 Claude Code",
            "no" => "不一定要 Claude Code",
            _ => "Claude Code 也做得了",
        };
        format!("{whose}归为「{}」（{}）：{pick}；{fit}", kind_short(&self.kind), self.kind)
    }

    /// 领队挑的 (工具, 模型) 是不是排在最前面的
    pub fn followed(&self, tool: &str, model: &str) -> bool {
        self.cands.first().is_none_or(|c| c.tool.name == tool && (c.model.is_empty() || c.model == model))
    }

    /// 给人看的几行（`cca swarm route`）
    pub fn text(&self) -> Vec<String> {
        let by = match self.kind_by {
            "lead" => "",
            "judge" => " · 外部判别器改的",
            _ => " · 照关键词猜的",
        };
        let mut out = vec![format!("归为「{}」（{}）{by}", kind_text(&self.kind), self.kind), self.fit.1.clone()];
        for (i, c) in self.cands.iter().enumerate() {
            let reasons: Vec<&str> = c.reasons.iter().chain(&c.worse).map(String::as_str).collect();
            out.push(format!("  {}. {}  账号 {}  {}", i + 1, c.label(), quota::shown(&c.key), reasons.join("；")));
        }
        for (t, k, why) in &self.excluded {
            out.push(format!("  不能用：{} 账号 {}（{why}）", t.product, quota::shown(k)));
        }
        if self.cands.is_empty() {
            out.push("  没有能用的账号".into());
        }
        if !self.note.is_empty() {
            out.push(self.note.clone());
        }
        out
    }
}

// --- 本机的历史 ----------------------------------------------------------------------------------------------------------

/// 记一条：队员这一轮停下了（state：done、failed、ended），或者领队替它提交了（commit）。只在本机，多了只留后一半
pub fn record(kind: &str, tool: &str, model: &str, state: &str, secs: f64, commit: bool) {
    if !kind_ok(kind) {
        return;
    }
    let d = dict! { "at" => time(), "kind" => kind, "tool" => tool, "model" => model };
    if commit {
        d.set("commit", true);
    } else {
        d.set("state", state);
        if secs.is_finite() && secs > 0.0 {
            d.set("secs", (secs * 10.0).round() / 10.0);
        }
    }
    append_history(d);
}

/// 记一条：这次协作（swarm）的队员（worker）这一轮被 Claude 的 safeguards 拦下了（category：API 给的类别，没给是空的；refused：
/// 被拦下的那条回复的编号，同一次拦下贴两回结果的只记一次）。这次协作里以后同一类的活判别器就不推荐 Claude 了（`flagged_in`），
/// 以后的协作写进理由（`past`）
pub fn record_flag(swarm: &str, worker: &str, kind: &str, tool: &str, model: &str, category: &str, refused: &str) {
    if !kind_ok(kind) {
        return;
    }
    if !refused.is_empty() && std::fs::read_to_string(history_file()).is_ok_and(|t| flag_seen(&t, swarm, refused)) {
        return;
    }
    let d = dict! {
        "at" => time(), "kind" => kind, "tool" => tool, "model" => model, "state" => "flagged", "swarm" => swarm,
        "worker" => worker, "category" => category, "refused" => refused,
    };
    append_history(d);
}

/// 历史里记过这一次拦下了（同一次协作里同一条被拦下的回复）
fn flag_seen(history: &str, swarm: &str, refused: &str) -> bool {
    history.lines().filter_map(|l| json::loads(l).ok()?.as_dict()).any(|d| {
        d.str("state").as_deref() == Some("flagged")
            && d.str("swarm").as_deref() == Some(swarm)
            && d.str("refused").as_deref() == Some(refused)
    })
}

fn append_history(d: Dict) {
    if state::ensure_root().is_err() {
        return;
    }
    let file = history_file();
    if std::fs::metadata(&file).is_ok_and(|m| m.len() > HISTORY_MAX) {
        if let Ok(text) = std::fs::read_to_string(&file) {
            let lines: Vec<&str> = text.lines().collect();
            let keep = lines[lines.len() / 2..].join("\n") + "\n";
            let _ = crate::py::fs::put(&file, keep.as_bytes(), 0o600);
        }
    }
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    if let Ok(mut f) = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(&file) {
        let _ = f.write_all(format!("{}\n", json::dumps(&V::Dict(d), json::LINE)).as_bytes());
    }
}

// --- 命令 ----------------------------------------------------------------------------------------------------------------

/// `swarm-route [--json] [--kind 类] [--safeguard] [--swarm 编号] 活…`（bash 的 `cca swarm route`）：判一次（只读，不贴看板；
/// `--safeguard`：这件活可能被 Claude 的 safeguards 拦下）；`--swarm` 只看那次
/// 协作圈定的账号，不给是三种工具账号表里的全部。`swarm-route --show [--json]`、`--set 类 模型,…`、`--reset`：偏好表
pub fn cmd_swarm_route(args: &[String]) -> crate::py::R<()> {
    let mut as_json = false;
    let mut kind: Option<String> = None;
    let mut safeguard: Option<bool> = None;
    let mut sw: Option<Swarm> = None;
    let mut rest: Vec<String> = Vec::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" => as_json = true,
            "--kind" => kind = it.next().cloned(),
            "--safeguard" => safeguard = Some(true),
            "--swarm" => {
                let q = it.next().cloned().unwrap_or_default();
                sw = Some(super::swarm_named(&q)?);
            }
            "--show" => {
                let t = table();
                if as_json || it.as_slice().iter().any(|x| x == "--json") {
                    crate::out!("{}", json::dumps(&V::Dict(t.doc()), json::LINE));
                } else {
                    for l in table_text(&t) {
                        crate::out!("{l}");
                    }
                }
                return Ok(());
            }
            "--set" => {
                let k = it.next().cloned().unwrap_or_default();
                let models: Vec<String> = it.cloned().collect();
                set_kind(&k, &models).or_else(crate::py::die)?;
                let t = table();
                let now = t.prefs(&k);
                let list = if now.is_empty() {
                    "不排先后".to_string()
                } else {
                    format!("先 {}", now.iter().map(Pref::label).collect::<Vec<_>>().join("、"))
                };
                // 手机上改完说的一样（两个手机 App 的 Texts.swarmRouteSaved）
                crate::out!("判别器的偏好表：「{}」（{k}）{list}", kind_text(&k));
                return Ok(());
            }
            "--reset" => {
                reset().or_else(crate::py::die)?;
                crate::out!("判别器的偏好表回到 cca 默认的了（{DEFAULT_SINCE} 定的）");
                return Ok(());
            }
            _ => rest.push(a.clone()),
        }
    }
    if let Some(k) = kind.as_deref().filter(|k| !kind_ok(k)) {
        return crate::py::die(format!("没有 {k} 这一类：{}", KINDS.map(|(k, _)| k).join("、")));
    }
    let task = rest.join(" ");
    if task.trim().is_empty() && kind.is_none() {
        return crate::py::die("要说是什么活（或者用 --kind 给类）");
    }
    let v = judge(sw.as_ref(), &Ask { task, kind, safeguard, ..Ask::default() });
    if as_json {
        crate::out!("{}", json::dumps(&V::Dict(v.doc(usize::MAX)), json::LINE));
    } else {
        for l in v.text() {
            crate::out!("{l}");
        }
    }
    Ok(())
}

/// 偏好表给人看的样子
fn table_text(t: &Table) -> Vec<String> {
    let whose = if t.custom { "你改过的".to_string() } else { format!("cca 默认的，{DEFAULT_SINCE} 定的") };
    let mut out = vec![format!("判别器的偏好表（{whose}）：")];
    for (k, prefs) in &t.kinds {
        let list = if prefs.is_empty() {
            "不排先后".to_string()
        } else {
            prefs.iter().map(Pref::label).collect::<Vec<_>>().join("、")
        };
        out.push(format!("  {k:<9}{}：{list}", kind_text(k)));
    }
    out.push(SAFEGUARD_RULE.into());
    out.push(match judge_cmd() {
        Some(c) => format!("外部判别器：{c}"),
        None => "外部判别器：没设（config.json 的 swarm_judge）".into(),
    });
    out
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn model_names() {
        let names: Vec<String> = ["fable", "gemini-4-carbon", "gpt-6.2-sol", "gpt-6-luna", "claude-opus-5-5", ""]
            .iter()
            .map(|m| model_label(m))
            .collect();
        assert_eq!(names, ["Fable", "Gemini 4 Carbon", "GPT-6.2 Sol", "GPT-6 Luna", "Claude Opus 5.5", "默认模型"]);
        assert_eq!(Pref::parse("gemini-4-carbon").unwrap().spec(), "agy:gemini-4-carbon");
        assert_eq!(Pref::parse("opus").unwrap().label(), "Claude Code · Opus");
        assert_eq!(Pref::parse("codex:gpt-6.2-sol").unwrap().label(), "Codex · GPT-6.2 Sol");
        assert!(Pref::parse("nobody").is_err());
        assert!(Pref::parse("vim:x").is_err());
    }

    #[test]
    fn the_default_table() {
        let t = default_table();
        let specs = |k: &str| t.iter().find(|(n, _)| *n == k).unwrap().1.iter().map(Pref::spec).collect::<Vec<_>>();
        assert_eq!(specs("code"), ["claude:fable", "claude:opus"]);
        assert_eq!(specs("text"), ["agy:gemini-4-carbon"]);
        for k in ["review", "research", "vision", "reason"] {
            assert!(specs(k).is_empty(), "{k} 不排先后");
        }
    }

    #[test]
    fn guesses() {
        assert_eq!(guess("把 README 翻译成英文"), "text");
        assert_eq!(guess("总结一下这几篇文章"), "text");
        assert_eq!(guess("修好 parse() 的 bug，加上测试"), "code");
        assert_eq!(guess("review src/parse.rs，找问题"), "review");
        assert_eq!(guess("看看这张截图哪里不对"), "vision");
        assert_eq!(guess("上网查一下 tokio 最新版本的变化"), "research");
        assert_eq!(guess("证明这个算法的复杂度"), "reason");
        assert_eq!(guess("随便做点什么"), "code");
    }

    #[test]
    fn fit_lines() {
        let carbon = Pref::parse("agy:gemini-4-carbon").unwrap();
        let fable = Pref::parse("fable").unwrap();
        let cand = |p: &Pref| Cand {
            tool: p.tool,
            key: "a(a@example.com)".into(),
            model: p.model.clone(),
            pref: Some(0),
            worse: Vec::new(),
            reasons: Vec::new(),
        };
        let ask = Ask::default();
        assert_eq!(fit_of("text", &ask, std::slice::from_ref(&carbon), &[cand(&carbon)], None).0, "no");
        assert_eq!(fit_of("text", &ask, std::slice::from_ref(&carbon), &[], None).0, "either");
        // 改不改文件不算（写个 README 也算改文件），跑命令的算
        let edits = Ask { edits: Some(true), ..Ask::default() };
        assert_eq!(fit_of("text", &edits, std::slice::from_ref(&carbon), &[cand(&carbon)], None).0, "no", "要改文件的");
        let runs = Ask { runs: Some(true), ..Ask::default() };
        let (fit, said) = fit_of("text", &runs, std::slice::from_ref(&carbon), &[cand(&carbon)], None);
        assert_eq!((fit, said.as_str()), ("yes", "适合 Claude Code：改代码、跑命令的活"));
        assert_eq!(fit_of("code", &ask, std::slice::from_ref(&fable), &[], None).0, "yes");
        assert_eq!(fit_of("review", &ask, &[], &[], None).0, "either");
        // 可能被 Claude 的 safeguards 拦下：改代码的也别交给 Claude，说交给谁
        let guard = Guard { by: "lead", why: "领队说这件活可能被 Claude 的 safeguards 拦下".into() };
        let codex = Pref::parse("codex:gpt-6.2-sol").unwrap();
        let (fit, said) = fit_of("code", &ask, std::slice::from_ref(&fable), &[cand(&codex)], Some(&guard));
        assert_eq!(fit, "no");
        assert!(said.starts_with("别交给 Claude：领队说这件活可能被 Claude 的 safeguards 拦下（"), "{said}");
        assert!(said.ends_with("），可以交给 Codex · GPT-6.2 Sol"), "{said}");
        assert!(fit_of("code", &ask, &[], &[], Some(&guard)).1.ends_with("），圈定的账号里没有别的能用"));
        // 看板上那一行：短说法、类、前两个建议、一句结论（不重复说法、不写为什么、不写账号）
        let v = |kind: &str, fit: &'static str, cands: Vec<Cand>| Verdict {
            kind: kind.into(),
            kind_by: "lead",
            cands,
            excluded: Vec::new(),
            fit: (fit, "长的那句".into()),
            guard: None,
            judge: "builtin",
            note: String::new(),
        };
        let line = v("text", "no", vec![cand(&carbon), cand(&fable), cand(&carbon)]).board_line("docs");
        assert_eq!(
            line,
            "docs 的活归为「纯文字」（text）：建议 Antigravity · Gemini 4 Carbon，其次 Claude Code · Fable；不一定要 Claude Code"
        );
        assert_eq!(
            v("code", "yes", vec![cand(&fable)]).board_line(""),
            "归为「改代码、跑测试」（code）：建议 Claude Code · Fable；适合 Claude Code"
        );
        assert_eq!(
            v("reason", "either", vec![]).board_line("w1"),
            "w1 的活归为「推理、算法」（reason）：圈定的账号里没有能用的；Claude Code 也做得了"
        );
        let guarded = Verdict { guard: Some(guard), ..v("code", "no", vec![cand(&codex)]) };
        assert_eq!(
            guarded.board_line("w2"),
            "w2 的活归为「改代码、跑测试」（code）：建议 Codex · GPT-6.2 Sol；别交给 Claude（可能被 Claude 的 safeguards 拦下）"
        );
        assert_eq!(guarded.doc(5).dict("safeguard").and_then(|g| g.str("by")).as_deref(), Some("lead"));
        assert!(v("code", "yes", vec![]).doc(5).get("safeguard").is_none(), "没有时不带");
    }

    #[test]
    fn safeguard_guard() {
        let f = |kind: &str, worker: &str, category: &str| Flagged {
            kind: kind.into(),
            worker: worker.into(),
            category: category.into(),
        };
        let flagged = [f("code", "w1", "cyber"), f("text", "w2", ""), f("code", "w3", "bio")];
        let ask = |s: Option<bool>| Ask { safeguard: s, ..Ask::default() };
        // 领队说了的照它说的：说沾边的排掉 Claude，说不沾边的不排（同一类被拦过也不排）
        assert_eq!(guard_of("review", &ask(Some(true)), &[]).map(|g| g.by), Some("lead"));
        assert_eq!(guard_of("code", &ask(Some(false)), &flagged), None);
        // 没说的看这次协作里同一类的活被拦过没有：最近的那一次
        let g = guard_of("code", &ask(None), &flagged).unwrap();
        assert_eq!((g.by, g.why.as_str()), ("swarm", "这次协作里 w3 这一类的活被 Claude 的 safeguards 拦过（生物）"));
        assert_eq!(guard_of("text", &ask(None), &flagged).unwrap().why, "这次协作里 w2 这一类的活被 Claude 的 safeguards 拦过");
        assert_eq!(guard_of("review", &ask(None), &flagged), None);
        assert_eq!(f("code", "w1", "cyber").said(false), "这次协作里 w1 的 code 类活被 Claude 的 safeguards 拦过（网络安全）");
        assert_eq!(category_text("frontier_llm"), "frontier_llm");
        // 同一次拦下（停下等人选贴一回、选完做完又贴一回）只记一次：认协作和被拦下的那条回复
        let history = r#"{"kind":"code","state":"done","swarm":"s1","refused":"m1"}
{"kind":"code","state":"flagged","swarm":"s1","worker":"w1","refused":"m1"}"#;
        assert!(flag_seen(history, "s1", "m1"));
        assert!(!flag_seen(history, "s1", "m2") && !flag_seen(history, "s2", "m1"));
        // Claude 的模型：Claude Code 的都算（不管哪个模型），Antigravity 里的 Claude 也算，Codex、Antigravity 的默认模型不算
        let tool = |n: &str| quota::tool_named(n).unwrap();
        assert!(is_claude(tool("claude"), "") && is_claude(tool("claude"), "opus"));
        assert!(is_claude(tool("agy"), "claude-opus-5-5") && is_claude(tool("agy"), "Claude-Fable-5-2"));
        assert!(!is_claude(tool("agy"), "") && !is_claude(tool("agy"), "gemini-4-carbon") && !is_claude(tool("codex"), ""));
    }
}
