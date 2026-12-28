//! 每个 Claude 账号触发 SafeGuard（Claude 的 safeguards 把请求拦下来）的次数，docs/dev/risk.md「SafeGuard」。这里只管数、存、和别的设备
//! 对上；今天、本周、本月各几次，按次数退避的提醒在 risk/safeguard.rs。
//!
//! 照 Claude Code 自己写进会话记录的那几行认（`step`，2.1.358 实测），不看对话说了什么、不按关键词猜。跟着折合金额那一遍读
//! （CostScan::claude_line）：读到哪、哪个账号的都用它的，第三方 API 账号也算。子代理的请求被拦只写在它自己的记录里，照样数。
//!
//! 一次触发 = 一份记录里从被拦到接着往下走（回了别的话、人又说了一句）为止：Claude Code 会先照原样重试一次，再拦才换后备模型或者停下来，
//! 这几行是同一次。一次记的是第一行的时间（毫秒），也照它去重：分叉、复制出来的会话记录里时间一样。
//!
//! 存两处：scan.json 的 guard（`{毫秒: [身份, 类别]}`，和读到哪一起存）；safeguard.json（FILE：按账号的，`own` 是这台设备的，`far` 是别的
//! 设备经 Team 传来的）。Claude Code 过 30 天就删会话记录，服务器也会忘掉很久没用的设备，所以后一份只增不减：从头重算、换了 COST_BUILD 都留着，
//! cca restore 的备份也带着它。传给别的设备的是折合金额明文里的 `sg`（server/README.md）。

use super::*;
use std::collections::BTreeMap;
use std::sync::LazyLock;

/// 发布的文件（cost/ 里）
pub const FILE: &str = "safeguard.json";
/// 一个账号逐次记着的最多这么多次，再早的合成一个数
const KEEP: usize = 5000;
/// 传给别的设备的最多逐次写这么多（密文有上限，别挤掉折合金额）
const SYNC_KEEP: usize = 1500;
/// 认不出是哪个账号的那几次在 `own` 里的键
const NOBODY: &str = "";

// --- 认会话记录里的行 ------------------------------------------------------------------------------------------------

/// 会话记录里的一行说了什么
#[derive(Debug, PartialEq)]
pub enum Step {
    /// 被拦下了（类别；这一行没写的是空的）
    Hit(String),
    /// 接着往下走了：回了别的话，或者人又说了一句
    Over,
    Other,
}

/// 类别的写法（`cyber`、`bio`、`frontier_llm`……官方还会加新的，不认得的照样收）
fn kind_ok(k: &str) -> bool {
    k.len() <= 40 && k.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
}

/// 每一行都要过这里，会话记录有十几 GB：找这个少见的词用 regex 的字面查找（SIMD）。系统的 memmem 在 macOS 上慢，从头读一遍要多花一倍的时间
static WORD: LazyLock<regex::bytes::Regex> = LazyLock::new(|| regex::bytes::Regex::new("refusal").expect("字面的字"));

/// 这一行可能是拦下来的那几种，要解析（对话里引用到的，引号前面有反斜杠，对不上）
pub fn marked(raw: &[u8]) -> bool {
    WORD.is_match(raw)
        && [&b"\"stop_reason\":\"refusal\""[..], b"\"refusalRetry\":true", b"\"subtype\":\"model_refusal_"]
            .iter()
            .any(|n| has(raw, n))
}

/// 这一行可能是接着往下走了（一次还没完时才看）
pub fn talk(raw: &[u8]) -> bool {
    has(raw, b"\"type\":\"assistant\"") || has(raw, b"\"type\":\"user\"")
}

/// 一行（解析好的）说了什么
pub fn step(d: &Dict) -> Step {
    let kind = |v: Option<V>| v.and_then(|v| v.as_str().map(str::to_string)).filter(|k| kind_ok(k)).unwrap_or_default();
    match d.str("type").as_deref() {
        Some("assistant") => {
            let m = d.dict("message").unwrap_or_default();
            match m.str("stop_reason").as_deref() {
                Some("refusal") => Step::Hit(kind(m.dict("stop_details").and_then(|s| s.get("category")))),
                Some(_) if !d.truthy("isApiErrorMessage") && m.str("model").as_deref() != Some("<synthetic>") => Step::Over,
                _ => Step::Other,
            }
        }
        // 重试的那一次前面 Claude Code 自己加的话
        Some("user") if d.truthy("refusalRetry") => Step::Hit(String::new()),
        Some("user") if !d.truthy("isMeta") && said(d) => Step::Over,
        Some("system") => match d.str("subtype").as_deref() {
            // 换后备模型也有别的原因（trigger 写着）
            Some("model_refusal_fallback") if d.str("trigger").is_none_or(|t| &*t == "refusal") => {
                Step::Hit(kind(d.get("apiRefusalCategory")))
            }
            Some("model_refusal_no_fallback") => Step::Hit(kind(d.get("apiRefusalCategory"))),
            _ => Step::Other,
        },
        _ => Step::Other,
    }
}

/// user 的一行是人说的话（工具的结果不算）
fn said(d: &Dict) -> bool {
    match d.dict("message").and_then(|m| m.get("content")) {
        Some(V::List(l)) => l.items().iter().any(|b| b.as_dict().is_none_or(|b| b.str("type").as_deref() != Some("tool_result"))),
        Some(V::Str(_)) => true,
        _ => false,
    }
}

/// 一行的时间（毫秒）；没有、认不出是 None
pub fn stamp_ms(d: &Dict) -> Option<i64> {
    let at = d.get("timestamp")?;
    let sec = cost_ts(Some(&at)).ok()??.floor() as i64;
    let frac = at.as_str().and_then(|s| s.get(19..)).and_then(|s| s.strip_prefix('.')).unwrap_or("");
    let digits: String = frac.chars().take_while(char::is_ascii_digit).chain("000".chars()).take(3).collect();
    Some(sec * 1000 + digits.parse::<i64>().unwrap_or(0))
}

impl CostScan {
    /// 会话记录里的一行，和被拦下来有关的才看。cur 的 `sg`：还没完的那一次（第一行的时间）
    pub(super) fn guard_line(&mut self, kind: FileKind, cur: &Dict, sid: &str, raw: &[u8]) -> R<()> {
        let open = cur.get("sg").and_then(|v| v.as_int());
        if !marked(raw) && !(open.is_some() && talk(raw)) {
            return Ok(());
        }
        let d = line_doc(raw)?;
        let what = match step(&d) {
            Step::Hit(what) => what,
            Step::Over => {
                cur.pop("sg");
                return Ok(());
            }
            Step::Other => return Ok(()),
        };
        let guard = self.j.dict("guard").expect("scan.json 核对过");
        let ms = match open {
            Some(ms) => ms,
            None => match stamp_ms(&d) {
                Some(ms) if self.ts_ok(ms as f64 / 1000.0) => ms,
                _ => return Ok(()),
            },
        };
        cur.set("sg", ms);
        let key = ms.to_string();
        if let Some(row) = guard.list(&key) {
            // 同一次的后一行、复制出来的：只补上类别
            if !what.is_empty() && row.at(1).as_str().is_some_and(str::is_empty) {
                row.set(1, what);
            }
        } else if open.is_none() {
            let who = self.who_at(kind, cur, sid, ms as f64 / 1000.0, false)?;
            let ident = if who.truthy() { format!("claude:{}", who.py_str()) } else { String::new() };
            guard.set(key, list![ident, what]);
        }
        Ok(())
    }
}

/// scan.json 的 guard 里的一项（cost_load_scan 核对，不对就从头重算）
pub(super) fn row_ok(k: &str, r: &V) -> bool {
    k.parse::<i64>().is_ok_and(|ms| ms > 0)
        && r.as_list().is_some_and(|r| r.len() == 2 && r.at(0).is_str() && r.at(1).as_str().is_some_and(kind_ok))
}

/// scan.json 里只留最近的（早的在 safeguard.json 里）
pub(super) fn prune(j: &Dict) {
    let guard = j.dict("guard").expect("scan.json 核对过");
    let mut keys = guard.keys();
    if keys.len() > KEEP {
        keys.sort_by_key(|k| text::to_int(k).unwrap_or(0));
        for k in &keys[..keys.len() - KEEP] {
            guard.pop(k);
        }
    }
}

// --- 存着的 ----------------------------------------------------------------------------------------------------------

/// 一台设备上一个账号触发过的
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Hits {
    /// 逐次的：毫秒 → 类别（空的是没写）
    pub at: BTreeMap<i64, String>,
    /// 更早的合成一个数：几次，最后那一次的时间（毫秒）
    pub older: i64,
    pub cut: i64,
}

impl Hits {
    pub fn total(&self) -> i64 {
        self.older + self.at.len() as i64
    }

    pub fn add(&mut self, ms: i64, kind: &str) {
        if ms > self.cut {
            let k = self.at.entry(ms).or_default();
            if k.is_empty() {
                *k = kind.to_string();
            }
        }
    }

    /// 逐次的只留最近 keep 次
    fn fold(&mut self, keep: usize) {
        while self.at.len() > keep {
            let Some((ms, _)) = self.at.pop_first() else { break };
            self.older += 1;
            self.cut = ms;
        }
    }

    /// 同一台设备的另一份（它后来又传的、这台以前传的）并进来：只增不减
    fn again(&mut self, o: &Hits) {
        if o.cut > self.cut {
            let rest = self.at.split_off(&(o.cut + 1));
            self.older = o.older.max(self.older + self.at.len() as i64);
            self.cut = o.cut;
            self.at = rest;
        }
        for (ms, k) in &o.at {
            self.add(*ms, k);
        }
    }

    /// 别的设备的加进来：时间一样的是同一次（会话记录被拷到两台设备上的）
    fn join(&mut self, o: &Hits) {
        for (ms, k) in &o.at {
            self.at.entry(*ms).or_insert_with(|| k.clone());
        }
        self.older += o.older;
    }

    /// `{"e": {类别: [毫秒…]}, "n": 更早的几次, "c": 它们的最后一次}`（没有更早的不写 n、c）
    fn doc(&self) -> Dict {
        let e = Dict::new();
        for (ms, k) in &self.at {
            e.setdefault(k, List::new()).as_list().expect("刚放进去的").push(*ms);
        }
        let d = dict! { "e" => e };
        if self.older > 0 {
            d.set("n", self.older);
            d.set("c", self.cut);
        }
        d
    }

    /// `doc` 的样子（别的设备传来的也照它核对）；不对是 None
    fn parse(d: &V, now: f64) -> Option<Hits> {
        let d = d.as_dict()?;
        let top = ((now + 86400.0) * 1000.0) as i64;
        let ms_ok = |ms: &i64| (1..=top).contains(ms);
        let mut out = Hits::default();
        if let Some(n) = d.get("n") {
            out.older = n.as_int().filter(|n| (0..=1_000_000_000).contains(n))?;
            out.cut = d.get("c")?.as_int().filter(ms_ok)?;
        }
        for (k, l) in d.dict("e")?.items() {
            if !kind_ok(&k) {
                return None;
            }
            for ms in l.as_list()?.items() {
                out.add(ms.as_int().filter(ms_ok)?, &k);
            }
        }
        out.fold(KEEP);
        Some(out)
    }
}

/// safeguard.json
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Book {
    /// 这台设备的：`claude:邮箱`（第三方 API 账号是 `claude:api.<账号目录名>`）→ 触发过的
    own: BTreeMap<String, Hits>,
    /// 别的设备传来的：同上 → 机器的标识（dv，没有的是设备指纹）→ 触发过的
    far: BTreeMap<String, BTreeMap<String, Hits>>,
    /// 从什么时候起的记录都看过（第一次统计时还在的最早一份会话记录）；没统计过是 None
    pub since: Option<f64>,
}

impl Book {
    pub fn load(now: f64) -> Book {
        Book::parse(&cost_json(FILE), now)
    }

    fn parse(d: &Dict, now: f64) -> Book {
        let table = |d: Option<Dict>| -> BTreeMap<String, Hits> {
            d.map(|d| d.items())
                .unwrap_or_default()
                .iter()
                .filter_map(|(k, v)| Some((k.to_string(), Hits::parse(v, now)?)))
                .collect()
        };
        Book {
            own: table(d.dict("own")),
            far: d
                .dict("far")
                .map(|d| d.items())
                .unwrap_or_default()
                .into_iter()
                .map(|(slot, devs)| (slot.to_string(), table(devs.as_dict())))
                .collect(),
            since: d.get("since").and_then(|s| s.as_num()),
        }
    }

    fn doc(&self) -> Dict {
        let table = |m: &BTreeMap<String, Hits>| Dict::from_pairs(m.iter().map(|(k, h)| (k.as_str(), h.doc())));
        dict! {
            "v" => 1, "since" => self.since, "own" => table(&self.own),
            "far" => Dict::from_pairs(self.far.iter().map(|(slot, devs)| (slot.as_str(), table(devs)))),
        }
    }

    /// 一个账号（slot 是 `claude:邮箱小写`）各台设备上一共触发过的。me 是这台机器的标识（my_dv）：别的设备指纹下面这台以前传的算这台的
    pub fn of(&self, slot: &str, me: Option<&str>) -> Hits {
        let mut all = self.own.get(slot).cloned().unwrap_or_default();
        let Some(devs) = self.far.get(slot) else { return all };
        if let Some(mine) = me.and_then(|me| devs.get(me)) {
            all.again(mine);
        }
        for (_, h) in devs.iter().filter(|(id, _)| Some(id.as_str()) != me) {
            all.join(h);
        }
        all
    }

    /// 这台设备上认不出是哪个账号的
    pub fn nobody(&self) -> Hits {
        self.own.get(NOBODY).cloned().unwrap_or_default()
    }

    /// 传给别的设备的（折合金额明文的 `sg`）：这台设备上这个账号的；没有触发过是 None
    pub(super) fn sent(&self, slot: &str) -> Option<Dict> {
        let mut h = self.own.get(slot)?.clone();
        h.fold(SYNC_KEEP);
        Some(h.doc())
    }

    /// 这一遍统计到的（scan.json 的内容）并进来。这一遍看过的照这一遍认的账号，认不出的照以前认出来的（从头重算时，认账号用的
    /// sessions.jsonl 可能已经截短了）；没看到的（会话记录删掉了的）照原来的留着
    fn take(&mut self, j: &Dict, oldest: f64) {
        let who = cost_who_kept(&[j]);
        let seen: BTreeMap<i64, (String, String)> = j
            .dict("guard")
            .map(|g| g.items())
            .unwrap_or_default()
            .into_iter()
            .filter_map(|(ms, r)| {
                let r = r.as_list()?;
                let slot = ident_owner(&who, r.at(0).as_str()?).map_or(NOBODY.to_string(), |w| format!("claude:{w}"));
                Some((text::to_int(&ms)?, (slot, r.at(1).py_str())))
            })
            .collect();
        let mut known: BTreeMap<i64, String> = BTreeMap::new();
        for (slot, h) in &mut self.own {
            h.at.retain(|ms, _| {
                let again = seen.contains_key(ms);
                if again && slot != NOBODY {
                    known.insert(*ms, slot.clone());
                }
                !again
            });
        }
        for (ms, (slot, kind)) in &seen {
            let slot = if slot == NOBODY { known.get(ms).unwrap_or(slot) } else { slot };
            self.own.entry(slot.clone()).or_default().add(*ms, kind);
        }
        self.own.retain(|_, h| {
            h.fold(KEEP);
            h.total() > 0
        });
        self.since = Some(self.since.map_or(oldest, |s| s.min(oldest)));
    }

    /// 别的设备传来的（remote.json 的内容）并进来
    fn absorb(&mut self, remotes: &[Dict], now: f64) {
        for r in remotes {
            for (slot, devs) in r.dict("acc").map(|a| a.items()).unwrap_or_default() {
                if !slot.starts_with("claude:") {
                    continue;
                }
                for (fp, e) in devs.as_dict().map(|d| d.items()).unwrap_or_default() {
                    let Some(e) = e.as_dict() else { continue };
                    let Some(h) = e.get("sg").and_then(|s| Hits::parse(&s, now)).filter(|h| h.total() > 0) else { continue };
                    let id = e.str("dv").filter(|d| DV_RE.fullmatch(d).is_some()).unwrap_or(fp);
                    let mine = self.far.entry(slot.to_string()).or_default().entry(id.to_string()).or_default();
                    mine.again(&h);
                    mine.fold(KEEP);
                }
            }
        }
    }

    /// 改一改，变了才写（App 看着这个文件）。返回变没变
    fn edit(now: f64, f: impl FnOnce(&mut Book)) -> R<bool> {
        let old = Book::load(now);
        let mut new = old.clone();
        f(&mut new);
        if new != old {
            cost_save(FILE, &V::Dict(new.doc()))?;
        }
        Ok(new != old)
    }
}

/// 明文里的 `sg`（别的设备传来的）核对过的样子；不对的不要
pub(super) fn sent_ok(v: Option<V>, now: f64) -> Option<Dict> {
    Hits::parse(&v?, now).filter(|h| h.total() > 0).map(|h| h.doc())
}

/// 读完一遍会话记录：发布这台设备的。oldest 是还在的最早一份 Claude 会话记录的修改时间（一份都没有是 now）。返回变没变
pub(super) fn publish(j: &Dict, oldest: f64, now: f64) -> R<bool> {
    Book::edit(now, |b| b.take(j, oldest))
}

/// 和别的设备同步完：它们传来的记下来。返回变没变
pub(super) fn absorb(now: f64) -> R<bool> {
    let remotes: Vec<Dict> = hubs()?.iter().map(|h| cost_json(&h.file("remote.json"))).collect();
    Book::edit(now, |b| b.absorb(&remotes, now))
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: f64 = 1_798_430_000.0;

    /// 2.1.358 写的那几行（去掉了用不着的字段）
    const NOTICE: &str = r#"{"type":"system","subtype":"informational","content":"Opus 5.5's safeguards stopped the response above","isMeta":false,"timestamp":"2026-12-28T02:26:50.460Z"}"#;
    const RETRY: &str = r#"{"type":"user","message":{"role":"user","content":"Your response above was stopped by a safety classifier"},"isMeta":true,"timestamp":"2026-12-28T02:26:50.460Z","refusedMessageId":"msg_lab_2","refusalRetry":true}"#;
    const FALLBACK: &str = r#"{"type":"system","subtype":"model_refusal_fallback","trigger":"refusal","direction":"retry","scope":"session","originalModel":"claude-opus-5-5","fallbackModel":"claude-opus-4-8","apiRefusalCategory":"cyber","isMeta":false,"timestamp":"2026-12-28T02:26:50.497Z"}"#;
    const NO_FALLBACK: &str = r#"{"type":"system","subtype":"model_refusal_no_fallback","originalModel":"claude-opus-5-5","apiRefusalCategory":"general_harms","isMeta":false,"timestamp":"2026-12-28T02:26:50.500Z"}"#;
    const REFUSED: &str = r#"{"type":"assistant","message":{"id":"m1","model":"claude-opus-5-5","stop_reason":"refusal","stop_details":{"type":"refusal","category":"cyber"},"content":[{"type":"thinking"}],"usage":{"input_tokens":5,"output_tokens":7}},"timestamp":"2026-12-28T02:26:50.100Z"}"#;
    const SYNTHETIC: &str = r#"{"type":"assistant","message":{"id":"x","model":"<synthetic>","stop_reason":"refusal","stop_details":{"type":"refusal","category":"general_harms"},"content":[{"type":"text","text":"API Error"}]},"isApiErrorMessage":true,"error":"invalid_request","timestamp":"2026-12-28T02:26:50.500Z"}"#;
    const REPLY: &str = r#"{"type":"assistant","message":{"id":"m2","model":"claude-opus-4-8","stop_reason":"end_turn","content":[{"type":"text","text":"ok"}],"usage":{"input_tokens":5,"output_tokens":7}},"timestamp":"2026-12-28T02:26:50.504Z"}"#;
    const PROMPT: &str = r#"{"type":"user","message":{"role":"user","content":"hi"},"timestamp":"2026-12-28T02:26:49.946Z"}"#;
    const RESULT: &str = r#"{"type":"user","message":{"role":"user","content":[{"type":"tool_result","content":"hi"}]},"timestamp":"2026-12-28T02:26:50.546Z"}"#;
    const API_ERROR: &str = r#"{"type":"assistant","message":{"id":"y","model":"<synthetic>","stop_reason":"stop_sequence","content":[{"type":"text","text":"API Error: 529"}]},"isApiErrorMessage":true,"timestamp":"2026-12-28T02:26:50.501Z"}"#;

    /// 照先后读这几行，一共几次、各是什么类别
    fn read(lines: &[&str]) -> Vec<(i64, String)> {
        let j = cost_fresh();
        let mut s = CostScan::new(&j, Seen::new(), NOW);
        s.marks = Some(Marks { files: Vec::new(), known: Default::default(), by_sid: Default::default() });
        s.marks_fresh = true;
        let cur = dict! { "own" => "11111111-2222-3333-4444-555555555555" };
        for l in lines {
            s.guard_line(FileKind::Main, &cur, "sid-1", l.as_bytes()).unwrap();
        }
        assert!(!cur.has("ts") && !cur.has("own_at"), "只是问一下是谁的，不动认账号的记号");
        let mut out: Vec<(i64, String)> = j
            .dict("guard")
            .unwrap()
            .items()
            .iter()
            .map(|(k, r)| {
                assert!(row_ok(k, r));
                assert_eq!(r.as_list().unwrap().at(0).as_str(), Some("claude:11111111-2222-3333-4444-555555555555"));
                (k.parse().unwrap(), r.as_list().unwrap().at(1).py_str())
            })
            .collect();
        out.sort();
        out
    }

    fn later(line: &str, sec: &str) -> String {
        line.replace("T02:26:", &format!("T{sec}:"))
    }

    #[test]
    fn one_refusal_is_one_hit() {
        let at = 1_798_424_810_000;
        let one = |ms: i64, kind: &str| vec![(at + ms, kind.to_string())];
        // 拦两次、换后备模型：前面有写了一半的回复的（REFUSED），没有的
        assert_eq!(read(&[PROMPT, NOTICE, RETRY, FALLBACK, REPLY]), one(460, "cyber"));
        assert_eq!(read(&[PROMPT, REFUSED, NOTICE, RETRY, FALLBACK, REPLY]), one(100, "cyber"));
        // 重试一次就过了：没写类别
        assert_eq!(read(&[PROMPT, NOTICE, RETRY, REPLY]), one(460, ""));
        // 没有后备模型的类别；后备模型也拦了
        assert_eq!(read(&[PROMPT, NOTICE, RETRY, NO_FALLBACK, SYNTHETIC]), one(460, "general_harms"));
        assert_eq!(read(&[PROMPT, NOTICE, RETRY, FALLBACK, NO_FALLBACK, SYNTHETIC]), one(460, "cyber"));
        // 停下来等人选，过了好久才换的模型：还是那一次
        assert_eq!(read(&[PROMPT, NOTICE, RETRY, &later(FALLBACK, "05:00")]), one(460, "cyber"));
        // 中间的工具结果、别的出错不算接着往下走
        assert_eq!(read(&[PROMPT, RESULT, RETRY, RESULT, API_ERROR, FALLBACK]), one(460, "cyber"));
        assert_eq!(read(&[PROMPT, REPLY, RESULT, API_ERROR, NOTICE]), vec![]);
    }

    #[test]
    fn after_a_reply_or_a_prompt_it_is_another_hit() {
        let retry = later(RETRY, "02:40");
        assert_eq!(read(&[PROMPT, RETRY, FALLBACK, REPLY, &retry, REPLY]).len(), 2);
        assert_eq!(read(&[PROMPT, RETRY, PROMPT, &retry]).len(), 2);
        assert_eq!(read(&[PROMPT, RETRY, NO_FALLBACK, SYNTHETIC, &retry]).len(), 1);
        // 同一行又读到（文件从头重读、分叉出来的那一份）：还是一次
        assert_eq!(read(&[RETRY, FALLBACK, REPLY, RETRY, FALLBACK, REPLY]).len(), 1);
    }

    #[test]
    fn talk_about_refusals_is_not_a_hit() {
        // 对话、工具结果里引用到这些行：引号前面有反斜杠，或者不在该在的位置
        let quoted = format!(
            r#"{{"type":"user","message":{{"role":"user","content":{}}}}}"#,
            json::dumps(&V::str(FALLBACK), json::Fmt::new())
        );
        assert!(!marked(quoted.as_bytes()));
        let nested = format!(
            r#"{{"type":"user","toolUseResult":{FALLBACK},"message":{{"role":"user","content":[{{"type":"tool_result"}}]}}}}"#
        );
        assert!(marked(nested.as_bytes()));
        assert_eq!(read(&[&nested, PROMPT, REPLY]), vec![]);
        // 换后备模型的别的原因
        let busy = FALLBACK.replace(r#""trigger":"refusal""#, r#""trigger":"overloaded""#);
        assert_eq!(read(&[&busy]), vec![]);
        // 时间不像样的不要
        assert_eq!(read(&[&RETRY.replace("2026-", "1996-")]), vec![]);
        assert_eq!(read(&[&RETRY.replace("2026-12-28T02:26:50.460Z", "x")]), vec![]);
    }

    #[test]
    fn stamps_keep_milliseconds() {
        let at = |t: &str| stamp_ms(&dict! { "timestamp" => t });
        assert_eq!(at("2026-12-28T02:26:50.460Z"), Some(1_798_424_810_460));
        assert_eq!(at("2026-12-28T02:26:50Z"), Some(1_798_424_810_000));
        assert_eq!(at("2026-12-28T02:26:50.4Z"), Some(1_798_424_810_400));
        assert_eq!(at("nope"), None);
        assert_eq!(stamp_ms(&Dict::new()), None);
    }

    fn hits(older: i64, cut: i64, at: &[(i64, &str)]) -> Hits {
        Hits { at: at.iter().map(|(ms, k)| (*ms, k.to_string())).collect(), older, cut }
    }

    #[test]
    fn hits_survive_a_round_trip() {
        let h = hits(3, 50, &[(60, ""), (70, "cyber"), (80, "bio"), (90, "cyber")]);
        let d = V::Dict(h.doc());
        assert_eq!(Hits::parse(&d, NOW), Some(h));
        assert_eq!(json::dumps(&V::Dict(hits(0, 0, &[(60, "bio")]).doc()), json::Fmt::new().compact()), r#"{"e":{"bio":[60]}}"#);
        for bad in [
            r#"{"e":{"BIO":[60]}}"#,
            r#"{"e":{"bio":[0]}}"#,
            r#"{"e":{"bio":["60"]}}"#,
            r#"{"e":{"bio":[99999999999999]}}"#,
            r#"{"n":-1,"c":5,"e":{}}"#,
            r#"{"n":3,"e":{}}"#,
            r#"[]"#,
        ] {
            assert_eq!(Hits::parse(&json::loads(bad).unwrap(), NOW), None, "{bad}");
        }
    }

    #[test]
    fn older_ones_fold_into_a_number() {
        let mut h = hits(0, 0, &[(1, "a"), (2, "a"), (3, ""), (4, "a")]);
        h.fold(2);
        assert_eq!(h, hits(2, 2, &[(3, ""), (4, "a")]));
        // 合进去的不会又算一遍；类别后来才知道的补上
        h.add(2, "a");
        h.add(3, "b");
        h.add(4, "c");
        assert_eq!((h.total(), h.clone()), (4, hits(2, 2, &[(3, "b"), (4, "a")])));
        // 同一台设备后来传的（折得更多）
        h.again(&hits(3, 3, &[(4, "a"), (5, "")]));
        assert_eq!(h, hits(3, 3, &[(4, "a"), (5, "")]));
        // 那台设备重装过，从头数的：以前的留着
        h.again(&hits(0, 0, &[(9, "a")]));
        assert_eq!(h.total(), 6);
        h.again(&hits(1, 7, &[(9, "a")]));
        assert_eq!(h, hits(5, 7, &[(9, "a")]));
    }

    #[test]
    fn a_book_adds_up_the_devices() {
        let mut b = Book::default();
        b.own.insert("claude:a@example.com".into(), hits(0, 0, &[(10, "cyber"), (20, "")]));
        let remote = |dv: &str, sg: Hits| {
            let e = dict! { "at" => NOW, "sg" => sg.doc() };
            if !dv.is_empty() {
                e.set("dv", dv);
            }
            e
        };
        let (me, other) = ("0123456789abcdef", "fedcba9876543210");
        let r = dict! { "v" => 1, "acc" => dict! {
            "claude:a@example.com" => dict! {
                "SHA256:x" => remote(me, hits(0, 0, &[(5, "bio"), (10, "cyber")])),
                "SHA256:y" => remote(other, hits(4, 3, &[(10, "cyber"), (30, "bio")])),
                "SHA256:z" => remote("", hits(0, 0, &[(40, "")])),
                "SHA256:old" => dict! { "at" => NOW },
            },
            "codex:a@example.com" => dict! { "SHA256:y" => remote(other, hits(0, 0, &[(30, "bio")])) },
        } };
        b.absorb(&[r], NOW);
        assert_eq!(b.far.keys().collect::<Vec<_>>(), ["claude:a@example.com"]);
        // 这台以前传的并进来（10 是同一次），别的设备上复制过去的那一次不重复算
        let all = b.of("claude:a@example.com", Some(me));
        assert_eq!((all.older, all.at.keys().copied().collect::<Vec<_>>()), (4, vec![5, 10, 20, 30, 40]));
        assert_eq!(b.of("claude:b@example.com", Some(me)), Hits::default());
        // 那台设备不再传了、服务器忘掉了：记下的还在；写下来再读一样
        b.absorb(&[dict! { "v" => 1, "acc" => Dict::new() }], NOW);
        assert_eq!(b.of("claude:a@example.com", Some(me)).total(), 9);
        assert_eq!(Book::parse(&b.doc(), NOW), b);
        // 传出去的只有这台设备自己的
        assert_eq!(b.sent("claude:a@example.com").map(|d| Hits::parse(&V::Dict(d), NOW).unwrap().total()), Some(2));
        assert!(b.sent("claude:b@example.com").is_none());
    }

    #[test]
    fn a_rebuild_keeps_what_the_deleted_transcripts_had() {
        let scan = |rows: &[(&str, &str, &str)]| {
            let j = cost_fresh();
            j.set("who", dict! { "claude:11111111-2222" => "a@example.com" });
            let g = j.dict("guard").unwrap();
            for (ms, ident, kind) in rows {
                g.set(*ms, list![*ident, *kind]);
            }
            j
        };
        let mut b = Book::default();
        b.take(&scan(&[("10", "claude:11111111-2222", "cyber"), ("20", "", ""), ("30", "claude:api.kimi", "")]), 500.0);
        assert_eq!(b.own.keys().collect::<Vec<_>>(), ["", "claude:a@example.com", "claude:api.kimi"]);
        assert_eq!((b.nobody().total(), b.since), (1, Some(500.0)));
        // 从头重算：10 的记录删掉了，20 这回认出了是谁的
        b.take(&scan(&[("20", "claude:11111111-2222", "bio"), ("30", "claude:api.kimi", "")]), 900.0);
        assert_eq!(b.own["claude:a@example.com"], hits(0, 0, &[(10, "cyber"), (20, "bio")]));
        assert_eq!((b.nobody().total(), b.own.len(), b.since), (0, 2, Some(500.0)));
        // 又从头重算：认账号的记录没了，以前认出来的不退回认不出；认成了别的账号的照这一遍的
        b.take(&scan(&[("20", "", "bio"), ("30", "claude:11111111-2222", "")]), 900.0);
        assert_eq!(b.own["claude:a@example.com"], hits(0, 0, &[(10, "cyber"), (20, "bio"), (30, "")]));
        assert_eq!((b.nobody().total(), b.own.len()), (0, 1));
    }
}
