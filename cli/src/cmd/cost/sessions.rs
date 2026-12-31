//! 每个会话的用量（docs/dev/cost.md「每个会话的用量」）：这台设备上每个会话各花了多少、在哪个目录、用的哪个账号（App、手机上叫「会话用量」）。
//!
//! 统计时算进来的每条回复（CostScan::add，只有这一个入口：去重、只算 35 天以内这些规则和小时数据一样）也记进它所在的会话：
//! scan.json 的 si 里一个会话一行，键是 `工具:会话 id`——
//! - Claude：主会话记录的文件名（子代理、workflow 的代理的回复记在它们所在的会话下面）
//! - Codex：会话记录里第一个 session_meta 的 session_id：子代理（自动审查、派出去的代理，两层的也是）的记录里是最上面那个主对话的，
//!   算进主对话；没有这一项的取 id（续接、分叉出来的记录里复制来的历史去重掉了，不算进新的会话）
//! - Antigravity：会话库的 id
//!
//! 一行里：a、z（算进来的第一条、最后一条回复的时间，秒）、c（工作目录：Claude 是第一条算进来的回复里的 cwd，Codex 是
//! session_meta 的 cwd；Antigravity 的会话库里没有）、m（按模型的 7 个计数，同 hm）、w（按身份的 7 个计数，认不出是谁的身份是空的）、
//! l（用过它的账号不止一个时，最后用它的那个身份。4.2.6 起才记：为它从头重算一遍不值得，以前的行没有它，当金额最多的那个）。
//! 只留最后一条回复在 SESS_KEEP_FOR（90 天）以内的，最多 SESS_KEEP 行（cost_prune）；会话记录删掉了的照旧留着（用量还在小时数据里）。
//!
//! 每一遍读完发布 cost/session-usage.json（SESS_FILE）：近 SESS_DAYS 的，每种工具留最后使用的 SESS_PUBLISH 个和金额最多的
//! SESS_PUBLISH 个（按金额看的也要照近 SESS_DAYS 的全部挑，不只是最近的那些），按最后一条回复从新到旧；补缺口
//! 补上的（ss 的 g，cost/gap.rs）加进那个会话，g 另记补了多少；n 是会话的内容简介（cmd/topic.rs：发布时各工具自己那里现查，不进
//! scan.json；查不到了照上次的）；x 是会话记录已经没了（续接不了，cmd/past.rs）；带上用到的身份 → 邮箱。只在这台设备上：不进经 Team 同步的
//! local.json，cca restore 的备份也不带（统计一遍就又有了）。_gui state 的 cost_sessions、cost_sessions_by_usd（App 的「会话用量」
//! 按时间、按金额）、cca cost sessions（--sort）、手机的「会话用量」都照它（sessions_view，SessOrder）。个数都是每种工具各算各的
//! （per_tool_cap）：App、手机按工具分组，按总数截的话用得多的工具把别的挤掉

use super::*;
use crate::cmd::past::{Desk, Last};
use crate::cmd::review::Links;
use crate::cmd::topic;
use crate::core::tool::tools;
use std::collections::{BTreeMap, HashMap, HashSet};

/// 发布的文件（cost/ 里）
pub const SESS_FILE: &str = "session-usage.json";
/// 发布近多少天的（_gui state、cca cost sessions 也只列这么多天的）
pub const SESS_DAYS: f64 = 30.0 * 86400.0;
/// _gui state 的 cost_sessions、cost_sessions_by_usd 每种工具最多几个（App 的「会话用量」按工具分组。以前按总数截：2026-12-01
/// 维护者的 Mac 上前 100 个里 Antigravity 占了 79 个、只到 1.85 天以前，Claude、Codex 那两组几乎是空的）
pub const SESS_STATE: usize = 100;
/// scan.json 里只留最后一条回复在这么久以内的会话（列出来的只有近 SESS_DAYS 的；以后看会话的内容也只看得到 Claude Code 还没删的，
/// 它默认删掉 30 天以前的会话记录）
const SESS_KEEP_FOR: f64 = 90.0 * 86400.0;
/// 最多留几个（最后一条回复新的留着）
const SESS_KEEP: usize = 5000;
/// 发布时每种工具留最后使用的、金额最多的各几个（两份并在一起：一种工具最多两倍；近 SESS_DAYS 没这么多会话时就是全部）。
/// cca cost sessions 的 --limit 最多也是它
pub const SESS_PUBLISH: usize = 500;
/// 工作目录最多多少个字符（再长的不记）
const CWD_MAX: usize = 1024;
/// 一个会话列出几个模型（金额多的在前）
const SESS_MODELS: usize = 3;

/// 会话怎么挑、怎么排：最后一条回复新的在前（默认：_gui state 的 cost_sessions），或者金额多的在前（cost_sessions_by_usd、
/// cca cost sessions --sort usd：金额一样时最后一条回复新的在前）。两种都是每种工具各挑前几个
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SessOrder {
    Recent,
    Usd,
}

impl SessOrder {
    /// cca cost sessions 的 --sort：time | usd
    pub fn parse(s: &str) -> Option<SessOrder> {
        match s {
            "time" => Some(SessOrder::Recent),
            "usd" => Some(SessOrder::Usd),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            SessOrder::Recent => "time",
            SessOrder::Usd => "usd",
        }
    }
}

/// 挑会话时看的：工具、最后一条回复的时间、金额（百万分之一美元，补上的也算）、`工具:会话 id`（时间也一样时照它，先后才固定）
struct SortKey {
    tool: String,
    z: i64,
    usd: i128,
    key: String,
}

/// 照 order 排好、每种工具各留前 limit 个：留下的下标，照排好的先后
fn pick(keys: &[SortKey], limit: usize, order: SessOrder) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..keys.len()).collect();
    idx.sort_by(|&a, &b| {
        let (x, y) = (&keys[a], &keys[b]);
        let recent = y.z.cmp(&x.z).then_with(|| x.key.cmp(&y.key));
        match order {
            SessOrder::Recent => recent,
            SessOrder::Usd => y.usd.cmp(&x.usd).then(recent),
        }
    });
    let mut keep = per_tool_cap(limit);
    idx.retain(|&i| keep(&keys[i].tool));
    idx
}

/// 发布哪几个（下标，照最后使用的先后）：每种工具最后使用的 limit 个和金额最多的 limit 个（App、命令行按金额看的也是近 SESS_DAYS
/// 全部里金额最多的，不只是最后使用的那些）
fn published(keys: &[SortKey], limit: usize) -> Vec<usize> {
    let mut keep = vec![false; keys.len()];
    for order in [SessOrder::Recent, SessOrder::Usd] {
        for i in pick(keys, limit, order) {
            keep[i] = true;
        }
    }
    pick(keys, usize::MAX, SessOrder::Recent).into_iter().filter(|&i| keep[i]).collect()
}

/// 按模型的 7 个计数加起来的金额（百万分之一美元）
fn usd_of(m: &BTreeMap<String, [i64; 7]>) -> i128 {
    m.values().map(|c| i128::from(c[0])).sum()
}

/// 会话 id：1～128 个字母、数字、`.`、`_`、`-`，头一个是字母或数字（Claude、Codex 的是 UUID，Antigravity 的照 CONV_RE）
fn sid_ok(s: &str) -> bool {
    (1..=128).contains(&s.len())
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
}

/// si 的键：`工具:会话 id`
fn key_ok(k: &str) -> bool {
    let (tool, sep, sid) = text::partition(k, ":");
    !sep.is_empty() && matches!(tool, "claude" | "codex" | "agy") && sid_ok(sid)
}

/// scan.json 的 si 里一行的样子（cost_load_scan 核对，不对就从头重算）
pub(super) fn row_ok(k: &str, r: &V) -> bool {
    let Some(r) = r.as_dict() else { return false };
    let t = |k: &str| r.get(k).and_then(|x| x.as_int()).filter(|x| (0..=i64::from(u32::MAX)).contains(x));
    let table = |k: &str, name_ok: &dyn Fn(&str) -> bool| {
        r.get(k).and_then(|x| x.as_dict()).is_some_and(|d| d.items().iter().all(|(n, c)| name_ok(n) && counts_ok(c)))
    };
    key_ok(k)
        && matches!((t("a"), t("z")), (Some(a), Some(z)) if a <= z)
        && r.get("c").is_none_or(|c| c.as_str().is_some_and(|c| text::len(c) <= CWD_MAX))
        && table("m", &model_name_ok)
        && table("w", &|w| w.is_empty() || cost_ident_ok(w))
        && r.get("l").is_none_or(|l| l.as_str().is_some_and(cost_ident_ok))
}

impl CostScan {
    /// 接下来读到的回复是哪个会话的（每个文件开始时；Codex 的读到 session_meta 以后）。会话 id 不像样的不记
    pub(super) fn sess_open(&mut self, tool: &str, sid: Option<&str>) {
        self.sess = sid.filter(|s| sid_ok(s)).map(|s| format!("{tool}:{s}"));
    }

    /// add() 算进来的一条回复记进它所在的会话：ts 是回复的时间，ident 是身份（认不出是谁的是空的），c 是加进小时数据的 7 个计数
    pub(super) fn sess_count(&self, ts: f64, ident: &str, model: &str, c: &[i64; 7]) {
        let Some(k) = &self.sess else { return };
        let row = sub_dict(&self.j.dict("si").expect("scan.json 核对过"), k);
        let t = ts.floor() as i64;
        let (a, z) = (row.get("a").and_then(|x| x.as_int()), row.get("z").and_then(|x| x.as_int()));
        row.set("a", a.map_or(t, |a| a.min(t)));
        row.set("z", z.map_or(t, |z| z.max(t)));
        for (table, name) in [("m", model), ("w", ident)] {
            let r = sub_dict(&row, table).setdefault(name, list![0, 0, 0, 0, 0, 0, 0]).as_list().expect("scan.json 核对过");
            for (i, n) in c.iter().enumerate() {
                r.set(i, r.at(i as isize).as_int().unwrap_or(0) + n);
            }
        }
        // 用过它的不止一个账号：最后用它的是哪个（时间早的后读到时，最后的还是另外那个）
        let other = sub_dict(&row, "w").keys().into_iter().find(|w| !w.is_empty() && **w != *ident);
        if let Some(other) = other.filter(|_| !ident.is_empty()) {
            if z.is_none_or(|z| t >= z) {
                row.set("l", ident);
            } else if !row.has("l") {
                row.set("l", &*other);
            }
        }
    }

    /// 刚算进来的那条回复所在的会话还没有工作目录时记下（Claude：回复里的 cwd；Codex：session_meta 的 cwd）
    pub(super) fn sess_cwd(&self, cwd: Option<V>) {
        let (Some(k), Some(cwd)) = (&self.sess, cwd) else { return };
        let Some(cwd) = cwd.as_str().filter(|c| !c.is_empty() && text::len(c) <= CWD_MAX).map(|c| c.to_string()) else { return };
        if let Some(row) = self.j.dict("si").and_then(|si| si.dict(k)) {
            if !row.has("c") {
                row.set("c", cwd);
            }
        }
    }
}

/// 只留最后一条回复在 SESS_KEEP_FOR 以内的会话，最多 SESS_KEEP 个（新的留着）
pub(super) fn prune(j: &Dict, now: f64) {
    let lo = now - SESS_KEEP_FOR;
    let si = j.dict("si").expect("scan.json 核对过");
    // 模型检测的会话（fingerprint/clean.rs）：删掉了的、工作目录是检测的（3.9.17 统计到的）不列
    let purged = crate::cmd::fingerprint::clean::purged();
    for (k, r) in si.items() {
        let cwd = r.as_dict().and_then(|r| r.str("c"));
        if purged.contains(&*k) || cwd.is_some_and(|c| crate::cmd::fingerprint::clean::is_work(&c)) {
            si.pop(&k);
        }
    }
    let mut rows: Vec<(i64, std::rc::Rc<str>)> =
        si.items().into_iter().map(|(k, r)| (r.as_dict().and_then(|r| r.get("z")?.as_int()).unwrap_or(0), k)).collect();
    rows.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    for (n, (z, k)) in rows.iter().enumerate() {
        if (*z as f64) < lo || n >= SESS_KEEP {
            si.pop(k);
        }
    }
}

/// 一个会话按模型、按身份的 7 个计数，加上补缺口补上的（补的不加请求数）；补了多少（百万分之一美元）
type Merged = (BTreeMap<String, [i64; 7]>, BTreeMap<String, [i64; 7]>, i64);

/// si 的一行加上 ss 里这个会话补上的（ss 的 g：小时 → 身份 → 模型 → 金额、输入、输出、缓存读、缓存写）
fn merged(r: &Dict, gap_row: Option<Dict>) -> Merged {
    let (mut m, mut w) = (gap::by_model::<7>(r.dict("m")), gap::by_model::<7>(r.dict("w")));
    let mut gap = 0;
    for ((_, ident, model), x) in gap::filled_of(gap_row.and_then(|g| g.dict("g"))) {
        let add = [x[0], 0, x[1], x[2], x[3], x[4], 0];
        for into in [m.entry(model.clone()).or_insert([0; 7]), w.entry(ident.clone()).or_insert([0; 7])] {
            for (a, b) in into.iter_mut().zip(add) {
                *a += b;
            }
        }
        gap += x[0];
    }
    (m, w, gap)
}

/// 每种工具各留前 limit 个：照排好的先后一个个问，这个工具还没满就留下
fn per_tool_cap(limit: usize) -> impl FnMut(&str) -> bool {
    let mut seen: HashMap<String, usize> = HashMap::new();
    move |tool: &str| {
        let n = seen.entry(tool.to_string()).or_default();
        *n += 1;
        *n <= limit
    }
}

/// 这几个会话（si 的键）的内容简介：键 → 一句话。会话记录删掉了、这一次没查到的照上次发布的（was）
fn topics(keys: &[&str], files: &Dict, was: &Dict) -> HashMap<String, String> {
    let mut ids: HashMap<&str, Vec<&str>> = HashMap::new();
    for k in keys {
        let (tool, _, sid) = text::partition(k, ":");
        ids.entry(tool).or_default().push(sid);
    }
    let of = |tool: &str| ids.get(tool).cloned().unwrap_or_default();
    let mut out: HashMap<String, String> = HashMap::new();
    for r in was.list("rows").map(|l| l.items()).unwrap_or_default().iter().filter_map(|r| r.as_dict()) {
        if let (Some(t), Some(id), Some(n)) = (r.str("t"), r.str("id"), r.str("n")) {
            out.insert(format!("{t}:{id}"), n.to_string());
        }
    }
    let records = topic::claude_files(&path::join(&claude().master, "projects"), files);
    let claudes = of("claude").into_iter().filter_map(|id| Some((id.to_string(), topic::claude(records.get(id)?))));
    let found = claudes.filter(|(_, n)| !n.is_empty()).map(|(id, n)| (format!("claude:{id}"), n));
    out.extend(found);
    out.extend(topic::codex(&of("codex")).into_iter().map(|(id, n)| (format!("codex:{id}"), n)));
    out.extend(topic::antigravity(&of("agy")).into_iter().map(|(id, n)| (format!("agy:{id}"), n)));
    out
}

/// 统计时读的一个文件是哪个会话的记录（si 的键）：Claude 的 `projects/<项目>/<会话 id>.jsonl`，Codex 的 `sessions/…/rollout-<时间>-<会话 id>.jsonl`
/// （压缩过的多一个 .zst；归档了的不算：Codex 要先 unarchive 才打得开），agy 的 `<会话 id>.db`。子代理的不是哪个会话的记录
fn record_of(p: &str) -> Option<String> {
    let (dir, name) = (path::dirname(p), path::basename(p));
    if let Some(sid) = name.strip_suffix(".db") {
        return (dir == agy::conv_dir()).then(|| format!("agy:{sid}"));
    }
    let name = name.strip_suffix(".zst").unwrap_or(name).strip_suffix(".jsonl")?;
    if dir.starts_with(&path::join(&codex().master, "sessions")) {
        let rest = name.strip_prefix("rollout-")?;
        // 时间是 2026-12-31T10-20-30，后面一个 -
        let sid = if rest.as_bytes().get(10) == Some(&b'T') { rest.get(20..)? } else { rest };
        return Some(format!("codex:{sid}"));
    }
    (path::dirname(&dir) == path::join(&claude().master, "projects")).then(|| format!("claude:{name}"))
}

/// 发布 cost/session-usage.json（见上）：内容变了才写
pub(super) fn publish(j: &Dict, now: f64) -> R<()> {
    let lo = now - SESS_DAYS;
    let (si, ss, who) = (j.dict("si"), j.dict("ss").unwrap_or_default(), j.dict("who").unwrap_or_default());
    // 近 SESS_DAYS 的会话，加上补缺口补上的
    let rows: Vec<(std::rc::Rc<str>, Dict, Merged)> = si
        .map(|si| si.items())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|(k, r)| {
            let r = r.as_dict()?;
            let z = r.get("z")?.as_int()?;
            (z as f64 >= lo).then(|| {
                let m = merged(&r, ss.dict(&k));
                (k, r, m)
            })
        })
        .collect();
    let keys: Vec<SortKey> = rows
        .iter()
        .map(|(k, r, m)| SortKey {
            tool: text::partition(k, ":").0.to_string(),
            z: r.get("z").and_then(|z| z.as_int()).unwrap_or(0),
            usd: usd_of(&m.0),
            key: k.to_string(),
        })
        .collect();
    let (list, names) = (List::new(), Dict::new());
    let was = cost_json(SESS_FILE);
    let picked = published(&keys, SESS_PUBLISH);
    let files = j.dict("files").unwrap_or_default();
    let about = topics(&picked.iter().map(|&i| &*rows[i].0).collect::<Vec<&str>>(), &files, &was);
    let recorded: HashSet<String> = files.keys().iter().filter_map(|p| record_of(p)).collect();
    for i in picked {
        let (k, r, (m, w, gap)) = &rows[i];
        let (tool, _, sid) = text::partition(k, ":");
        for ident in w.keys().filter(|i| !i.is_empty()) {
            if let Some(email) = who.get(ident.as_str()) {
                names.set(ident.as_str(), email);
            }
        }
        let row = dict! { "t" => tool, "id" => sid, "a" => r.get("a"), "z" => r.get("z"), "m" => gap::model_dict(m), "w" => gap::model_dict(w) };
        if let Some(c) = r.get("c") {
            row.set("c", c);
        }
        if *gap != 0 {
            row.set("g", *gap);
        }
        if let Some(n) = about.get(&**k) {
            row.set("n", n.as_str());
        }
        if let Some(l) = r.get("l") {
            row.set("l", l);
        }
        if !recorded.contains(&**k) {
            row.set("x", true);
        }
        list.push(row);
    }
    let doc = dict! { "v" => 1, "build" => COST_BUILD, "who" => names, "rows" => list };
    if !V::Dict(was).py_eq(&V::Dict(doc.clone())) {
        cost_save(SESS_FILE, &V::Dict(doc))?;
    }
    Ok(())
}

/// 各工具账号表里的账号：(工具名, 邮箱小写) → 账号表里的键；第三方 API 账号的是 (工具名, api.<账号目录名>)（它的身份里写着的，API_WHO）
type AccountKeys = HashMap<(&'static str, String), String>;

fn account_keys() -> AccountKeys {
    let mut out = HashMap::new();
    for tool in tools() {
        let table = if path::exists(&tool.table) { load_quiet(&tool.table).and_then(|t| t.as_dict()) } else { None };
        if let Some(t) = &table {
            tool.set_ids(t); // 第三方 API 账号的目录按它的 id 起名
        }
        for (k, v) in table.map(|t| t.items()).unwrap_or_default() {
            let who = if is_api(&v) { format!("{API_WHO}{}", acct_id(&k, tool)) } else { parse_key(&k).1.to_lowercase() };
            out.insert((tool.name, who), k.to_string());
        }
    }
    out
}

/// 一个身份是账号表里的哪个（键），和它的邮箱。第三方 API 账号：身份里写着是哪个（api.<账号目录名>），没有邮箱
fn account_of<'a>(tool: &Tool, ident: &str, who: &Dict, keys: &'a AccountKeys) -> (Option<&'a String>, Option<String>) {
    let api = api_ident(ident).map(str::to_string);
    let email = if ident.is_empty() || api.is_some() { None } else { who.str(ident).map(|e| e.to_lowercase()) };
    (api.or_else(|| email.clone()).and_then(|e| keys.get(&(tool.name, e))), email)
}

/// 金额多的在前（一样多时请求多的在前，再照名字）
fn by_usd(m: &BTreeMap<String, [i64; 7]>) -> Vec<(&String, &[i64; 7])> {
    let mut v: Vec<(&String, &[i64; 7])> = m.iter().collect();
    v.sort_by(|a, b| b.1[0].cmp(&a.1[0]).then(b.1[1].cmp(&a.1[1])).then(a.0.cmp(b.0)));
    v
}

/// 发布的一行 → PROTOCOL 2.2 的 cost_sessions[] 的一项，和挑、排它用的几样；不像样的是 None。links：和并行评审的关系（review/log.rs）；
/// desk：续接它要看的（cmd/past.rs）
fn row_view(r: &Dict, who: &Dict, keys: &AccountKeys, links: &Links, desk: &Desk) -> Option<(Dict, SortKey)> {
    let tool = tools().iter().find(|t| r.str("t").as_deref() == Some(t.name))?;
    let id = r.str("id").filter(|s| sid_ok(s))?;
    let (a, z) = (r.get("a")?.as_int()?, r.get("z")?.as_int()?);
    let (m, w) = (gap::by_model::<7>(r.dict("m")), gap::by_model::<7>(r.dict("w")));
    let mut total: Counts = [0; 7];
    for c in m.values() {
        for (t, x) in total.iter_mut().zip(c) {
            *t += i128::from(*x);
        }
    }
    let accounts: Vec<V> = by_usd(&w)
        .into_iter()
        .map(|(ident, c)| {
            let (account, email) = account_of(tool, ident, who, keys);
            V::Dict(dict! {
                "account" => account.map_or(V::None, |k| V::from(k.as_str())), "email" => email.map_or(V::None, V::from),
                "usd" => usd(i128::from(c[0])), "requests" => c[1],
            })
        })
        .collect();
    let models: Vec<V> = by_usd(&m)
        .into_iter()
        .take(SESS_MODELS)
        .map(|(name, c)| {
            let d =
                dict! { "model" => name.as_str(), "usd" => usd(i128::from(c[0])), "requests" => c[1], "unpriced_requests" => c[6] };
            if let Some(base) = priced_as(name) {
                d.set("priced_as", base);
            }
            V::Dict(d)
        })
        .collect();
    let tokens = dict! {
        "input" => count_v(total[2]), "output" => count_v(total[3]), "cache_read" => count_v(total[4]), "cache_write" => count_v(total[5]),
    };
    let view = dict! {
        "tool" => tool.name, "id" => &*id, "topic" => r.get("n").filter(|n| n.is_str()).unwrap_or(V::None),
        "cwd" => r.get("c").filter(|c| c.is_str()).unwrap_or(V::None),
        "first_epoch" => a, "last_epoch" => z, "usd" => usd(total[0]), "gap_usd" => usd(i128::from(r.get("g").and_then(|g| g.as_int()).unwrap_or(0))),
        "requests" => count_v(total[1]), "unpriced_requests" => count_v(total[6]), "tokens" => tokens, "cache_hit" => cache_hit(&total),
        "accounts" => accounts, "models" => models,
    };
    links.mark(tool.name, &id, &view);
    // 续接：评审自己的对话、记录已经没了的不能
    let resume = (!r.truthy("x") && !view.has("review_of")).then(|| desk.resume(tool, &id));
    view.set("resume", resume.map_or(V::None, V::Dict));
    Some((view, SortKey { tool: tool.name.to_string(), z, usd: total[0], key: format!("{}:{id}", tool.name) }))
}

/// PROTOCOL 2.2 的 cost_sessions（order 是 Recent：最后一条回复新的在前）、cost_sessions_by_usd（Usd：金额多的在前）：这台设备近
/// SESS_DAYS 天的会话（cost/session-usage.json），照 order 挑、排，每种工具最多 limit 个；只要 tools 里这几个工具的。账号照各工具的
/// 账号表认：身份 → 邮箱 → 账号表里的键（不在账号表里的 account 是 null，认不出是谁的 email 也是 null）。还没统计过是空的
pub fn sessions_view(tool_names: &[&str], limit: usize, now: f64, order: SessOrder, links: &Links, desk: &Desk) -> Vec<V> {
    sessions_views(&Published::load(), tool_names, limit, now, &[order], links, desk).pop().unwrap_or_default()
}

/// 发布的那一份（cost/session-usage.json）：`_gui state` 几处都要，读一遍
pub struct Published(Dict);

impl Published {
    pub fn load() -> Published {
        Published(cost_json(SESS_FILE))
    }

    fn rows(&self) -> Vec<Dict> {
        self.0.list("rows").map(|l| l.items()).unwrap_or_default().iter().filter_map(|r| r.as_dict()).collect()
    }

    /// 各个会话最后是哪个账号在用：`工具:会话 id` → 账号表里的键（不在账号表里了是 None）、邮箱。几个账号用过的 publish 记着是谁（`l`；4.2.6 以前的
    /// 行没记，当金额最多的那个）；认不出是谁的不在里面
    pub fn last(&self) -> HashMap<String, Last> {
        let (who, keys) = (self.0.dict("who").unwrap_or_default(), account_keys());
        let one = |r: &Dict| {
            let tool = tools().iter().find(|t| r.str("t").as_deref() == Some(t.name))?;
            let most = || by_usd(&gap::by_model::<7>(r.dict("w"))).into_iter().map(|(i, _)| i.clone()).find(|i| !i.is_empty());
            let ident = r.str("l").map(|l| l.to_string()).or_else(most)?;
            let (key, email) = account_of(tool, &ident, &who, &keys);
            Some((format!("{}:{}", tool.name, r.str("id")?), (key.cloned(), email)))
        };
        self.rows().iter().filter_map(one).collect()
    }

    /// 各个会话在哪个文件夹开的、最后用的时候（没记文件夹的不在里面）：远程启动时能选的项目照它把最近用过的排在前面（remote/dirs.rs）
    pub fn folders(&self) -> Vec<(String, f64)> {
        let one = |r: &Dict| Some((r.str("c").filter(|c| !c.is_empty())?.to_string(), r.get("z")?.as_num()?));
        self.rows().iter().filter_map(one).collect()
    }

    /// 会话记录已经没了的（publish 记的 `x`）：`工具:会话 id`
    pub fn gone(&self) -> HashSet<String> {
        let key = |r: &Dict| Some(format!("{}:{}", r.str("t")?, r.str("id")?));
        self.rows().iter().filter(|r| r.truthy("x")).filter_map(key).collect()
    }
}

/// 同 sessions_view，照几种 orders 各挑一份（_gui state 两份都要）。同一个会话在几份里是同一项
pub fn sessions_views(
    published: &Published,
    tool_names: &[&str],
    limit: usize,
    now: f64,
    orders: &[SessOrder],
    links: &Links,
    desk: &Desk,
) -> Vec<Vec<V>> {
    let who = published.0.dict("who").unwrap_or_default();
    let keys = account_keys();
    let lo = now - SESS_DAYS;
    let (views, sort): (Vec<Dict>, Vec<SortKey>) = published
        .rows()
        .into_iter()
        .filter(|r| {
            r.str("t").is_some_and(|t| tool_names.contains(&&*t)) && r.get("z").and_then(|z| z.as_num()).is_some_and(|z| z >= lo)
        })
        .filter_map(|r| row_view(&r, &who, &keys, links, desk))
        .unzip();
    orders.iter().map(|&o| pick(&sort, limit, o).into_iter().map(|i| V::Dict(views[i].clone())).collect()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(text: &str) -> Dict {
        json::loads(text).unwrap().as_dict().unwrap()
    }

    #[test]
    fn ids_and_rows() {
        assert!(
            sid_ok("0d3f6a52-7a3e-4b8e-9d0c-1f2e3d4c5b6a")
                && sid_ok("th-1")
                && !sid_ok("")
                && !sid_ok("a b")
                && !sid_ok("../x")
                && !sid_ok("..")
        );
        assert!(key_ok("claude:s1") && key_ok("agy:c-1") && !key_ok("kimi:s1") && !key_ok("claude") && !key_ok("claude:"));
        let ok = d(r#"{"a": 10, "z": 20, "c": "/work", "m": {"m1": [1, 2, 3, 4, 5, 6, 0]}, "w": {"": [1, 2, 3, 4, 5, 6, 0]}}"#);
        assert!(row_ok("claude:s1", &V::Dict(ok.copy())));
        assert!(!row_ok("claude:a b", &V::Dict(ok.copy())), "键不对");
        let later = ok.copy();
        later.set("a", 30);
        assert!(!row_ok("claude:s1", &V::Dict(later)), "a 晚于 z");
        let bad_who = ok.copy();
        bad_who.set("w", d(r#"{"nobody": [1, 2, 3, 4, 5, 6, 0]}"#));
        assert!(!row_ok("claude:s1", &V::Dict(bad_who)), "身份的写法不对");
        let no_cwd = ok.copy();
        no_cwd.pop("c");
        assert!(row_ok("claude:s1", &V::Dict(no_cwd)), "没有工作目录（Antigravity）");
    }

    /// 每种工具各算各的：用得多的工具不把别的挤掉
    #[test]
    fn capped_per_tool() {
        let mut keep = per_tool_cap(2);
        let got: Vec<bool> = ["agy", "agy", "agy", "claude", "agy", "codex", "claude", "claude"].iter().map(|t| keep(t)).collect();
        assert_eq!(got, [true, true, false, true, false, true, true, false]);
    }

    fn sk(tool: &str, id: &str, z: i64, usd: i128) -> SortKey {
        SortKey { tool: tool.into(), z, usd, key: format!("{tool}:{id}") }
    }

    /// 两种排法：最后使用的在前（时间一样照会话 id）；金额多的在前（金额一样时最后使用的在前）。都是每种工具各留前几个
    #[test]
    fn picked_by_time_or_usd() {
        let keys = [
            sk("claude", "a", 50, 10),
            sk("claude", "b", 40, 900),
            sk("agy", "c", 45, 5),
            sk("claude", "d", 50, 10),
            sk("claude", "e", 10, 900),
            sk("claude", "f", 30, 0),
        ];
        let ids = |v: Vec<usize>| v.into_iter().map(|i| keys[i].key.clone()).collect::<Vec<String>>();
        assert_eq!(ids(pick(&keys, 9, SessOrder::Recent)), ["claude:a", "claude:d", "agy:c", "claude:b", "claude:f", "claude:e"]);
        assert_eq!(ids(pick(&keys, 9, SessOrder::Usd)), ["claude:b", "claude:e", "claude:a", "claude:d", "agy:c", "claude:f"]);
        assert_eq!(ids(pick(&keys, 2, SessOrder::Usd)), ["claude:b", "claude:e", "agy:c"], "每种工具各 2 个");
        assert_eq!(
            (SessOrder::parse("usd"), SessOrder::parse("time"), SessOrder::parse("cost")),
            (Some(SessOrder::Usd), Some(SessOrder::Recent), None)
        );
        assert_eq!((SessOrder::Usd.name(), SessOrder::Recent.name()), ("usd", "time"));
    }

    /// 发布的：每种工具最后使用的几个和金额最多的几个并在一起（按金额看的要从全部里挑），照最后使用的先后；两份重的只写一次
    #[test]
    fn published_keeps_recent_and_costly() {
        let keys = [
            sk("claude", "old-big", 10, 5000),
            sk("claude", "new-1", 90, 1),
            sk("claude", "new-2", 80, 2),
            sk("claude", "mid", 50, 3),
            sk("claude", "new-3", 85, 4000),
            sk("agy", "x", 20, 7),
        ];
        let ids: Vec<&str> = published(&keys, 2).into_iter().map(|i| keys[i].key.as_str()).collect();
        assert_eq!(ids, ["claude:new-1", "claude:new-3", "agy:x", "claude:old-big"], "mid、new-2 两样都排不上");
        assert_eq!(published(&keys, 9).len(), keys.len(), "没那么多时就是全部");
    }

    /// 补上的加进按模型、按身份的计数（不加请求数），另记补了多少
    #[test]
    fn gap_is_merged() {
        let r =
            d(r#"{"a": 10, "z": 20, "m": {"m1": [100, 2, 10, 20, 30, 40, 0]}, "w": {"claude:u1": [100, 2, 10, 20, 30, 40, 0]}}"#);
        let g = d(r#"{"g": {"3600": {"claude:u1": {"m1": [50, 1, 2, 3, 4], "m2": [7, 0, 0, 0, 0]}}}}"#);
        let (m, w, gap) = merged(&r, Some(g));
        assert_eq!(m["m1"], [150, 2, 11, 22, 33, 44, 0]);
        assert_eq!(m["m2"], [7, 0, 0, 0, 0, 0, 0]);
        assert_eq!(w["claude:u1"], [157, 2, 11, 22, 33, 44, 0]);
        assert_eq!(gap, 57);
        let (m, _, gap) = merged(&r, None);
        assert_eq!((m["m1"], gap), ([100, 2, 10, 20, 30, 40, 0], 0));
    }
}
