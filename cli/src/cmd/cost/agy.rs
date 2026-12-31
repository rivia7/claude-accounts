//! 折合金额里 Antigravity（agy）的那一份。
//!
//! 用量：agy 把每个会话存成共享目录里的一个 SQLite 库（~/.gemini/antigravity-cli/conversations/<会话 id>.db，cca 的各个
//! agy 账号经链接共用这个目录）。steps 表里模型回复的那一步，metadata（protobuf，没有公开的定义：字段号是对着 1.5.16 的数据认的）
//! 带着时间（1：{1 秒, 2 纳秒}）和用量（9：1 模型的编号、2 没命中缓存的输入、3 输出（含思考）、5 缓存读、7 回复 id、9 思考、
//! 10 正文）；gen_metadata 表每次请求一行，有同一份用量和模型名（1.4.1 编号、1.19 名字）：模型编号 → 名字记在 scan.json 的 am。
//! 读库起系统的 sqlite3 命令（macOS 自带；Linux 上没装就不算 agy 的），只读：有 -wal 时 -readonly（读得到还没并回去的），没有时
//! immutable（-readonly 在没有 -shm 时开不了）。库的大小、修改时间（连同 -wal 的）没变就不读；读到哪按 steps 的 idx 记，
//! 回复按会话 id + 回复 id 去重（种类 a）。
//! 一条回复是哪个模型答的：gen_metadata 里它自己那一次请求的那一行（回复 id 一样：1.4.7 和这一步的 9.7；2026-12-28 在 11.6 万次请求上
//! 核对过，服务器报了模型名的每一行都对得上一步）写着服务器报的模型名（1.19）和要的模型在界面上的名字（1.21）；对不上的（千分之一：
//! 那一行还没写下、读不了）才照模型的编号查 am。两个名字一起记进实际模型（actual.rs）。Antigravity App 的会话库
//! （~/.gemini/antigravity/conversations，同样各账号共用）是同一个样子：只数实际模型，不算进折合金额、不认账号。
//!
//! 是哪个账号的：会话库里没有账号的信息。cca agy 启动的每一次运行，agy 退出以后 cca 在账号目录的 agy-sessions.jsonl 记一行
//! {"at": 开始, "end": 结束, "pid": cca 的进程号, "convs": [这次运行用过的会话 id], "v": AGY_RUN_V}（agy-session-end）。会话 id 有
//! 两处来源（`Traces`）：状态栏记下的（交互的会话里 cca 的状态栏命令把 agy 给的 conversation_id 记进 live/cli-<进程号>.json，本次金额
//! 关着时也记，meter/agy.rs）；这个账号自己的日志（账号目录里 gemini/antigravity-cli/log/ 下的 cli-<本地时间>.log、
//! acp-server-<本地时间>-<进程号>.log，各账号不共用；名字里的时间在这次运行里的那几份）里说到会话 id 的那几句（AGY_LOG_SAID）。日志
//! 一秒一份、名字里没有进程号：同一个账号同一秒起的几个 agy 写的是同一份、各写各的位置，互相覆盖（真的见过：夜里一起起的几个），
//! 有的会话 id 只在状态栏记下的里有；打印模式、ACP 没有状态栏，只能靠日志。没记上结束的（cca 被 kill -9、远程会话里关了终端）：
//! 下一次这个账号的 session-open 清掉旧登记时补记（结束取日志、记下的那一份最后的修改时间），统计时还在的登记（还在运行的、没补记的）
//! 照同样的办法现算；以前的 cca 记的（v 比 AGY_RUN_V 小）统计时照现在的规矩再认一遍（`recorded_runs`）。
//! 一条回复的时间落在某个账号的某次运行里（前后各 2 秒余量）、那次运行用过这个会话，就是那个账号的（身份 agy:<邮箱>）；不经 cca
//! 启动的 agy（日志在 ~/.gemini 里）对不上，记成认不出账号。agy 的日志隔一会儿才写盘：对不上的回复在 AGY_DEFER 以内先不算，
//! 下次再看。

use super::actual::{asked_label, verdict, Source, Verdict};
use super::*;
use crate::cmd::meter::live;
use crate::core::base::RO;
use crate::core::model::acct_id;
use crate::core::tool::agy;
use crate::py::fs::listdir_sorted;
use crate::py::proc::{Cmd as Proc, Out};
use std::collections::{HashMap, HashSet};

/// 账号目录里记 agy 运行的文件（agy-session-end、session-open 写，统计时读）
pub const AGY_RUNS: &str = "agy-sessions.jsonl";
/// 记下的一行的版本（v）：比它小的（以前的 cca 记的没有 v）是照以前的规矩认的会话 id，统计时照现在的规矩再认一遍（`recorded_runs`）。
/// 改了认会话 id 的规矩（AGY_LOG_NAME、AGY_LOG_SAID、状态栏记下的那一份）把它加一，同时改 COST_BUILD（以前算过的回复才会按新认出的
/// 重新认账号）：`agy_log_rules_pinned` 和 cost.rs 的 `price_tables_pinned_to_build` 守着
pub(super) const AGY_RUN_V: i64 = 2;
/// agy 的日志：cli-<本地时间>.log（交互的、打印模式的；一秒一份，名字里没有进程号）、acp-server-<本地时间>-<进程号>.log（ACP）；
/// acp-login-…（cca 登录时起的）不算
pub(super) const AGY_LOG_NAME: &str =
    r"^(?:cli|acp-server)-([0-9]{4})([0-9]{2})([0-9]{2})_([0-9]{2})([0-9]{2})([0-9]{2})(?:-[0-9]+)?\.log$";
/// 日志里说到会话 id 的那几句（会话 id 紧跟在后面；agy 1.5.x 的写法）。几个 agy 互相覆盖了同一份日志时，开头那几句（一次运行只说一次）
/// 常被盖掉，后面几句（每发一条消息都说）多半留得下来。不认 found conversation（找会话、列会话时说的，可能是别的账号用的）
pub(super) const AGY_LOG_SAID: &[&str] = &[
    "Created conversation ",                    // 新开一个会话
    "Streaming conversation ",                  // 续接
    "conversation update stream for ",          // 续接
    "Stream goroutine exited for ",             // 一轮做完
    "Sending user message to conversation ",    // 发一条消息
    "Forwarding user message to conversation ", // 发一条消息
    "cascade_id:",                              // 发一条消息的耗时：map[… cascade_id:<id> …]
    "cascade_id=\"",                            // 取消、回退：CancelCascadeInvocation requested: cascade_id="<id>"
];
/// AGY_LOG_SAID 的哪一句后面跟着会话 id
static SAID_RE: LazyLock<Re> = LazyLock::new(|| Re::new(&format!("(?:{})([0-9a-f-]{{36}})", AGY_LOG_SAID.join("|"))));
/// 日志的名字（agy 起来时的本地时间）在运行开始以前这么多秒以内也算这次的
const LOG_SLACK: f64 = 5.0;
/// 对不上账号的回复在这么久以内先不算（agy 的日志隔一会儿才写盘，正在运行的那次可能还没写下会话 id）；新写的一步也是这么久以内
/// 先不跳过（还没写完的可能还会添上用量：meter/agy.rs 也照它）
pub(crate) const AGY_DEFER: f64 = 600.0;
/// 一份日志最多读这么多（只找会话 id）
const AGY_LOG_MAX: u64 = 32 << 20;
/// 一次运行最多记这么多个会话 id
const AGY_CONVS_MAX: usize = 256;
/// 会话 id（会话库的文件名、日志里说的）
static CONV_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$"));

/// Google 的 Gemini API 标价（美元 / 百万 token；Standard 档）：输入、输出（含思考）、缓存读。Gemini 4 只有隐式缓存（不收缓存写、
/// 存储），没有长上下文的分档。ai.google.dev/gemini-api/docs/pricing（现在跳到 aistudio.google.com/docs/pricing），2026-12-22 核对
/// （表里已经没有 Argon：以前的请求照旧按它算）。Helium 官方叫 gemini-helium，服务器在会话库里报的是 gemini-4-helium：两个都认。
/// 官方写着 2027-01-12 起 Gemini 4 的缓存写按输入价的 1.25 倍收：agy 不说缓存写了多少（cost_agy），到时这一部分照输入算、会算少
pub(super) const GEMINI_PRICES: &[(&str, [f64; 3])] = &[
    ("gemini-4-neon", [3.0, 15.0, 0.15]),
    ("gemini-helium", [1.50, 7.50, 0.075]),
    ("gemini-4-helium", [1.50, 7.50, 0.075]),
    ("gemini-4-hydrogen", [1.50, 7.50, 0.075]),
    ("gemini-4-carbon", [2.0, 10.0, 0.10]),
    ("gemini-4-argon", [2.0, 10.0, 0.10]),
];
/// 按请求的时间分段的标价：(模型, 从这时起, 那以后的标价)。Carbon、Argon 2026-12-01 起涨一倍（官方没写时区：按太平洋时间零点）
pub(super) const GEMINI_FROM: &[(&str, f64, [f64; 3])] =
    &[("gemini-4-carbon", 1796112000.0, [4.0, 20.0, 0.20]), ("gemini-4-argon", 1796112000.0, [4.0, 20.0, 0.20])];
/// agy 里的模型名末尾带着思考的档（claude-opus-5-5-high）：算钱、按模型列时去掉
pub(super) const AGY_EFFORT: &str = r"-(?:minimal|low|medium|high|xhigh|max)$";

/// agy 的模型名 → 价格表里的写法（小写；去掉思考的档）
pub fn agy_model(name: &str) -> String {
    let m = cost_model(Some(&V::from(name)));
    if m.starts_with("claude-") || m.starts_with("gemini-") {
        re!(AGY_EFFORT).sub("", &m)
    } else {
        m
    }
}

/// 按价格表里哪个 Gemini 模型的标价算：有它自己的就是它（第二项 false）；变体（名字是表里某个模型的名字后面再接着几段，像
/// gemini-4-carbon-ultra-b：服务器灰度、试验的版本，没有公开价格）按那个模型估算（true；几个都对得上取名字最长的）；都没有是 None。
/// 改了要改 COST_BUILD
pub(super) fn gemini_priced_by(model: &str) -> Option<(&'static str, bool)> {
    if let Some((n, _)) = GEMINI_PRICES.iter().find(|(n, _)| *n == model) {
        return Some((n, false));
    }
    GEMINI_PRICES
        .iter()
        .map(|(n, _)| *n)
        .filter(|n| model.strip_prefix(n).is_some_and(|rest| rest.starts_with('-')))
        .max_by_key(|n| n.len())
        .map(|n| (n, true))
}

/// 一条 agy 回复：(折合多少百万分之一美元：没有公开价格的模型是 None, (输入, 输出, 缓存读, 缓存写))。Gemini 的变体按原来的模型估算
/// （gemini_priced_by）；Claude 的模型按 Anthropic 的标价（agy 不说缓存写了多少：没命中缓存的都按输入算）
pub fn cost_agy(model: &str, ts: f64, inp: i64, out: i64, cr: i64) -> (Option<f64>, [i64; 4]) {
    let tok = [inp, out, cr, 0];
    if let Some((base, _)) = gemini_priced_by(model) {
        let p = GEMINI_PRICES.iter().find(|(n, _)| *n == base).map(|(_, p)| p).expect("gemini_priced_by 给的是表里的");
        let p = GEMINI_FROM.iter().filter(|(n, from, _)| *n == base && ts >= *from).map(|(_, _, p)| p).next_back().unwrap_or(p);
        return (Some(inp as f64 * p[0] + out as f64 * p[1] + cr as f64 * p[2]), tok);
    }
    if model.starts_with("claude-") {
        let u = dict! { "input_tokens" => inp, "output_tokens" => out, "cache_read_input_tokens" => cr };
        return (cost_claude(model, &u).0, tok);
    }
    (None, tok)
}

// --- protobuf（只要这几样：变长整数和带长度的字段）-------------------------------------------------------------------------

enum Pb<'a> {
    Int(u64),
    Bytes(&'a [u8]),
}

/// 一层的字段 [(字段号, 值)]；格式不对是 None
fn pb_fields(b: &[u8]) -> Option<Vec<(u32, Pb<'_>)>> {
    fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
        let mut r = 0u64;
        for shift in (0..64).step_by(7) {
            let x = *b.get(*i)?;
            *i += 1;
            r |= u64::from(x & 0x7f) << shift;
            if x & 0x80 == 0 {
                return Some(r);
            }
        }
        None
    }
    let (mut i, mut out) = (0, Vec::new());
    while i < b.len() {
        let k = varint(b, &mut i)?;
        let field = u32::try_from(k >> 3).ok()?;
        match k & 7 {
            0 => out.push((field, Pb::Int(varint(b, &mut i)?))),
            1 => i = i.checked_add(8)?,
            5 => i = i.checked_add(4)?,
            2 => {
                let n = usize::try_from(varint(b, &mut i)?).ok()?;
                let end = i.checked_add(n).filter(|e| *e <= b.len())?;
                out.push((field, Pb::Bytes(&b[i..end])));
                i = end;
            }
            _ => return None,
        }
        if i > b.len() {
            return None;
        }
    }
    Some(out)
}

fn pb_int(f: &[(u32, Pb)], n: u32) -> Option<u64> {
    f.iter().rev().find_map(|(k, v)| match v {
        Pb::Int(x) if *k == n => Some(*x),
        _ => None,
    })
}

fn pb_bytes<'a>(f: &[(u32, Pb<'a>)], n: u32) -> Option<&'a [u8]> {
    f.iter().rev().find_map(|(k, v)| match v {
        Pb::Bytes(x) if *k == n => Some(*x),
        _ => None,
    })
}

fn pb_str<'a>(f: &[(u32, Pb<'a>)], n: u32) -> Option<&'a str> {
    pb_bytes(f, n).and_then(|b| std::str::from_utf8(b).ok())
}

/// 一次回复（steps 的 metadata）
#[derive(Debug, PartialEq)]
pub struct Reply {
    pub ts: f64,
    pub model_id: u64,
    pub rid: String,
    pub inp: i64,
    pub out: i64,
    pub cr: i64,
}

fn count(x: Option<u64>) -> i64 {
    x.filter(|x| *x < 1_000_000_000_000).map_or(0, |x| x as i64)
}

/// 一步的时间（metadata 的 1：{1 秒, 2 纳秒}）
fn step_ts(top: &[(u32, Pb)]) -> Option<f64> {
    let at = pb_fields(pb_bytes(top, 1)?)?;
    Some(pb_int(&at, 1)? as f64 + pb_int(&at, 2).unwrap_or(0) as f64 / 1e9)
}

/// steps 的一行 metadata → (这一步的时间, 回复)：读不出时间是 None；不是模型回复的那一步（没有用量、回复 id）回复是 None
pub fn step_reply(meta: &[u8]) -> (Option<f64>, Option<Reply>) {
    let Some(top) = pb_fields(meta) else { return (None, None) };
    let ts = step_ts(&top);
    (ts, ts.and_then(|ts| reply_of(&top, ts)))
}

fn reply_of(top: &[(u32, Pb)], ts: f64) -> Option<Reply> {
    let u = pb_fields(pb_bytes(top, 9)?)?;
    let rid = pb_str(&u, 7).filter(|r| (8..=128).contains(&r.len()))?.to_string();
    let out = match count(pb_int(&u, 3)) {
        0 => count(pb_int(&u, 9)) + count(pb_int(&u, 10)),
        n => n,
    };
    Some(Reply { ts, model_id: pb_int(&u, 1)?, rid, inp: count(pb_int(&u, 2)), out, cr: count(pb_int(&u, 5)) })
}

/// gen_metadata 的一行：一次请求
#[derive(Debug, PartialEq, Clone)]
pub struct Gen {
    /// 模型的编号（1.4.1）
    pub model_id: u64,
    /// 回复 id（1.4.7，和 steps 里回复那一步的 9.7 一样）；没成的请求没有
    pub rid: Option<String>,
    /// 服务器报的、真正回答的模型（1.19，小写）；没成的请求没有
    pub name: Option<String>,
    /// 要的模型在界面上的名字（1.21，像「Gemini Carbon (High)」；actual.rs 的 asked_label）
    pub asked: Option<String>,
}

/// gen_metadata 的一行 → 这一次请求；格式不对、没有模型的编号是 None
pub fn gen_row(data: &[u8]) -> Option<Gen> {
    let top = pb_fields(data)?;
    let inner = pb_fields(pb_bytes(&top, 1)?)?;
    let u = pb_fields(pb_bytes(&inner, 4)?)?;
    let name = pb_str(&inner, 19).filter(|n| re!(r"^[A-Za-z0-9][A-Za-z0-9._-]{0,63}$").matches(n)).map(str::to_lowercase);
    let rid = pb_str(&u, 7).filter(|r| (8..=128).contains(&r.len())).map(str::to_string);
    Some(Gen { model_id: pb_int(&u, 1)?, rid, name, asked: pb_str(&inner, 21).and_then(asked_label) })
}

/// 模型的编号 → 名字（scan.json 的 am、状态栏那一份的 m）：只在回复对不上它那一次请求的那一行时用。照着要的模型答的那一行才改它；
/// 变体、别的模型答的只在这个编号还没有名字时记（不然同一个编号一会儿是这个名字、一会儿是那个，看先读到哪一行）
pub(crate) fn learn(models: &Dict, g: &Gen) {
    let Some(name) = g.name.as_deref() else { return };
    let id = g.model_id.to_string();
    let plain = g.asked.as_deref().is_none_or(|a| verdict(a, name) == Verdict::Same);
    if plain || !models.has(&id) {
        models.set(id, name);
    }
}

/// 这一遍从一个会话库读到的请求（gen_metadata 里新的那几行）：回复按回复 id 找它的那一次（`of`），算过了说一声（`settle`），最后问
/// gen_metadata 读到哪（`upto`）。回复那一步先不算的（新写的、还认不出账号的）下次还要读得到它的那一行，所以读到哪不能越过它
pub(crate) struct Gens {
    /// (idx, 这一次请求, 不用再读了)
    rows: Vec<(i64, Gen, bool)>,
    by_rid: HashMap<String, usize>,
    /// 读到的最大的 idx
    top: i64,
}

impl Gens {
    /// g0：上次读到哪
    pub(crate) fn new(g0: i64) -> Gens {
        Gens { rows: Vec::new(), by_rid: HashMap::new(), top: g0 }
    }

    /// gen_metadata 的一行（idx 从小到大）；读得出的还给调用方（记模型的编号 → 名字）
    pub(crate) fn add(&mut self, idx: i64, data: &[u8]) -> Option<&Gen> {
        self.top = self.top.max(idx);
        let g = gen_row(data)?;
        // 没有回复 id 的（没成的请求）没有回复那一步：不用等
        let done = g.rid.is_none();
        if let Some(rid) = &g.rid {
            self.by_rid.insert(rid.clone(), self.rows.len());
        }
        self.rows.push((idx, g, done));
        self.rows.last().map(|r| &r.1)
    }

    /// 回复 rid 的那一次请求（这一遍没读到是 None）
    pub(crate) fn of(&self, rid: &str) -> Option<&Gen> {
        self.by_rid.get(rid).map(|i| &self.rows[*i].1)
    }

    /// 回复 rid 算过了（或者不用算）：它的那一行不用再读
    pub(crate) fn settle(&mut self, rid: &str) {
        if let Some(i) = self.by_rid.get(rid) {
            self.rows[*i].2 = true;
        }
    }

    /// gen_metadata 读到哪。wait：还有先不算的回复，或者库刚改过（回复那一步可能还没写下）——停在第一行还没算的前面；不然读到头
    /// （剩下没对上的是没有回复那一步的请求：中断了的）
    pub(crate) fn upto(&self, wait: bool) -> i64 {
        let first_open = self.rows.iter().filter(|r| !r.2).map(|r| r.0 - 1).min();
        first_open.filter(|_| wait).unwrap_or(self.top)
    }
}

// --- agy 的运行（账号目录的 agy-sessions.jsonl 和日志）----------------------------------------------------------------------

/// 账号的 agy 日志目录
fn log_dir(dir: &str) -> String {
    path::join_all(&[dir, agy().sub, "antigravity-cli", "log"])
}

/// 日志的名字（AGY_LOG_NAME）→ 名字里的本地时间（agy 起来的时候）；不是 agy 的日志是 None
fn log_time(name: &str) -> Option<f64> {
    let m = re!(AGY_LOG_NAME).match_(name)?;
    let n = |i: usize| m.g(i).parse::<i32>().ok();
    Some(mktime(n(1)?, n(2)?, n(3)?, n(4)?, n(5)?, n(6)?, -1))
}

/// 一段日志里说到的会话 id（AGY_LOG_SAID 的那几句后面的；样子不对的不要：被别的 agy 盖掉了半截的），按先后、不重复，最多 AGY_CONVS_MAX 个
fn said(body: &str) -> Vec<String> {
    let mut out = Vec::new();
    add_convs(&mut out, SAID_RE.finditer(body).iter().map(|m| m.g(1).to_string()));
    out
}

/// 会话 id 并进 convs：样子不对的、已经有的不要，最多 AGY_CONVS_MAX 个
fn add_convs(convs: &mut Vec<String>, more: impl IntoIterator<Item = String>) {
    for c in more {
        if convs.len() >= AGY_CONVS_MAX {
            return;
        }
        if CONV_RE.matches(&c) && !convs.contains(&c) {
            convs.push(c);
        }
    }
}

/// 一份日志：(修改时间, 说到的会话 id)；打不开、不是普通文件是 None，读不了的当没说到
fn read_log(p: &str) -> Option<(f64, Vec<String>)> {
    let f = std::fs::File::open(p).ok()?;
    let st = f.metadata().ok().filter(|st| st.is_file())?;
    let mut raw = Vec::new();
    let convs = match f.take(AGY_LOG_MAX).read_to_end(&mut raw) {
        Ok(_) => said(&String::from_utf8_lossy(&raw)),
        Err(_) => Vec::new(),
    };
    Some((shutil::st_mtime(&st), convs))
}

/// 一个 agy 账号留下的、说得出一次运行用过哪些会话的痕迹（见开头）：状态栏记下的（账号目录 live/cli-<进程号>.json 的 s 的键）和日志。
/// 一次统计里每份日志只读一次（补以前的记录时，几百次运行的时间段互相重叠）
pub(super) struct Traces {
    dir: String,
    /// 账号目录名（`acct_id`）：状态栏记下的那一份照它核对
    id: String,
    logs: String,
    /// 日志：(名字里的时间, 名字)，第一次用到时列出来
    names: Option<Vec<(f64, String)>>,
    /// 读过的日志：名字 → `read_log`
    read: HashMap<String, Option<(f64, Vec<String>)>>,
}

impl Traces {
    /// dir：账号目录；id：账号目录名
    pub(super) fn new(dir: &str, id: &str) -> Traces {
        Traces { dir: dir.to_string(), id: id.to_string(), logs: log_dir(dir), names: None, read: HashMap::new() }
    }

    /// [since, until] 里起来的那次运行用过的会话 id 和最后的动静：pid 给了时（cca 的进程号）先放状态栏记下的那一份里的（以前的运行
    /// 不给：进程号可能已经换了别的会话用），再并上名字里的时间在这段时间里（前后放宽 LOG_SLACK）的日志里说到的，最多 AGY_CONVS_MAX 个；
    /// 最后的动静是那几份日志、记下的那一份最后的修改时间（都没有是 None）
    pub(super) fn convs(&mut self, pid: Option<i64>, since: f64, until: f64) -> (Vec<String>, Option<f64>) {
        let (mut convs, mut last) = (Vec::new(), None::<f64>);
        let mut seen = |mt: f64| last = Some(last.map_or(mt, |l| l.max(mt)));
        if let Some(pid) = pid {
            if let Some(doc) = live::load(&self.dir, &self.id, pid) {
                add_convs(&mut convs, doc.dict("s").map(|s| s.keys()).unwrap_or_default().iter().map(|k| k.to_string()));
                if let Ok(st) = std::fs::metadata(live::path_of(&self.dir, pid)) {
                    seen(shutil::st_mtime(&st));
                }
            }
        }
        let logs = &self.logs;
        let names = self.names.get_or_insert_with(|| {
            listdir_sorted(logs).unwrap_or_default().into_iter().filter_map(|n| Some((log_time(&n)?, n))).collect()
        });
        for (at, name) in names.iter() {
            if *at < since - LOG_SLACK || *at > until + LOG_SLACK {
                continue;
            }
            let got = self.read.entry(name.clone()).or_insert_with(|| read_log(&path::join(logs, name)));
            if let Some((mt, ids)) = got {
                seen(*mt);
                add_convs(&mut convs, ids.iter().cloned());
            }
        }
        (convs, last)
    }
}

/// 记下的一次运行（agy-sessions.jsonl 的一行）
struct Rec {
    pid: i64,
    at: f64,
    end: f64,
    convs: Vec<String>,
    v: i64,
}

/// 在账号目录 dir 的 agy-sessions.jsonl 后面记一行（加锁追加，太大了先截短：和 sessions.jsonl 一样）
fn append_run(dir: &str, r: &Rec) {
    let convs: Vec<V> = r.convs.iter().map(|c| V::from(c.as_str())).collect();
    let rec = dict! { "at" => r.at, "end" => r.end, "pid" => r.pid, "convs" => convs, "v" => r.v };
    let line = json::dumps(&V::Dict(rec), json::Fmt::new().compact());
    let _ = sessions_append(&path::join(dir, AGY_RUNS), format!("{line}\n").as_bytes());
}

/// 记一次运行（agy 退出以后；没记上的由下一次 session-open 补）：账号 key 的这次运行（cca 的进程号 pid，从 since 到 end；end 是 None：
/// 没记上结束的，取最后的动静）用过的会话 id 照 `Traces` 取
pub fn record_run(key: &str, pid: i64, since: f64, end: Option<f64>) {
    let dir = adir(key);
    let until = end.unwrap_or_else(time);
    let (convs, last) = Traces::new(&dir, &acct_id(key, agy())).convs(Some(pid), since, until);
    // 没记上结束的：结束取最后的动静（一点都没有：这次没真正运行起来，没有要记的）
    let Some(end) = end.or(last) else { return };
    append_run(&dir, &Rec { pid, at: since, end: end.max(since), convs, v: AGY_RUN_V });
}

/// cca agy-session-end 账号 cca的进程号：run_account 在 agy 退出以后、删掉登记以前调（CCA_TOOL=agy）。登记（cli-<进程号>.json）
/// 不在、不对就不记。出什么错都不说
pub fn cmd_agy_session_end(args: &[String]) -> R<()> {
    arity("cmd_agy_session_end", args, 2, 2)?;
    if crate::core::tool::t().kind != Kind::Agy {
        return Ok(());
    }
    let Some(pid) = text::to_int(&args[1]) else { return Ok(()) };
    let key = args[0].as_str();
    let since = super::super::session::cli_marks(key)
        .into_iter()
        .find(|m| m.at("pid").as_int() == Some(pid))
        .and_then(|m| m.at("since").as_num());
    if let Some(since) = since {
        record_run(key, pid, since, Some(time()));
    }
    Ok(())
}

/// 账号目录 dir 里记下的运行。同一次运行（进程号、开始的那一秒一样）记了几行的合成一行：会话 id 取并集，结束、v 取最大的。v 比
/// AGY_RUN_V 小的（以前的 cca 照那时的规矩记的）照现在的规矩把那段时间的日志再认一遍（tr；不读状态栏记下的：进程号可能已经换了别的
/// 会话用），并进去；write 时再追加一行带 v 的（下次合成以后就不用再认了；日志被 agy 清掉了的也追加，不再白读）。旧的那几行不动：
/// 改写到一半断了会丢记录。统计（后台、cca cost sync）才调这里，_gui state 不调；只读的（CCA_RO）不写
fn recorded_runs(dir: &str, tr: &mut Traces, write: bool) -> Vec<Rec> {
    let mut recs: Vec<Rec> = Vec::new();
    let mut at_of: HashMap<(i64, i64), usize> = HashMap::new();
    for d in jsonl_locked(&path::join(dir, AGY_RUNS)) {
        let num = |k: &str| d.get(k).and_then(|x| x.as_num()).filter(|x| x.is_finite());
        let (Some(at), Some(end)) = (num("at"), num("end")) else { continue };
        let pid = d.get("pid").and_then(|p| p.as_int()).unwrap_or(0);
        let v = d.get("v").and_then(|v| v.as_int()).unwrap_or(1);
        let convs = d.list("convs").map(|l| l.items().iter().filter_map(|c| c.as_str().map(str::to_string)).collect::<Vec<_>>());
        let i = *at_of.entry((pid, at.floor() as i64)).or_insert_with(|| {
            recs.push(Rec { pid, at, end, convs: Vec::new(), v });
            recs.len() - 1
        });
        let r = &mut recs[i];
        r.end = r.end.max(end);
        r.v = r.v.max(v);
        add_convs(&mut r.convs, convs.unwrap_or_default());
    }
    for r in recs.iter_mut().filter(|r| r.v < AGY_RUN_V) {
        add_convs(&mut r.convs, tr.convs(None, r.at, r.end).0);
        r.v = AGY_RUN_V;
        if write {
            append_run(dir, r);
        }
    }
    recs
}

/// 一次运行：[开始, 结束] 里、用过这些会话的回复是 ident 的
struct Run {
    ident: String,
    at: f64,
    end: f64,
    convs: HashSet<String>,
}

/// 账号表里各 agy 账号的运行（记下的，和还在的登记现算的）；账号认不出邮箱的不要
fn agy_runs(now: f64) -> Vec<Run> {
    let tool = agy();
    let table = if path::exists(&tool.table) { load_quiet(&tool.table).and_then(|t| t.as_dict()) } else { None };
    let _using = Using::tool(tool);
    let mut runs = Vec::new();
    for (k, _) in table.map(|t| t.items()).unwrap_or_default() {
        let email = parse_key(&k).1.to_lowercase();
        if email.is_empty() {
            continue;
        }
        let ident = format!("agy:{email}");
        let run = |at: f64, end: f64, convs: Vec<String>| Run { ident: ident.clone(), at, end, convs: convs.into_iter().collect() };
        let dir = adir(&k);
        let mut tr = Traces::new(&dir, &acct_id(&k, tool));
        runs.extend(recorded_runs(&dir, &mut tr, !*RO).into_iter().map(|r| run(r.at, r.end, r.convs)));
        // 还在的登记：在运行的（结束算现在）、cca 没来得及记的（结束取最后的动静）
        let marks = super::super::session::cli_marks(&k);
        let pids: Vec<i64> = marks.iter().filter_map(|m| m.at("pid").as_int()).collect();
        let starts = proc_starts(&pids);
        for m in marks {
            let (Some(pid), Some(started), Some(since)) = (m.at("pid").as_int(), m.at("started").as_int(), m.at("since").as_num())
            else {
                continue;
            };
            let (convs, last) = tr.convs(Some(pid), since, now);
            let end = if cli_alive(pid, started, &starts) { Some(now) } else { last };
            if let Some(end) = end {
                runs.push(run(since, end, convs));
            }
        }
    }
    runs
}

/// 会话 conv 在 ts 的回复是谁的：用过它、时间对得上的运行里最晚开始的那次
fn run_who<'a>(runs: &'a [Run], conv: &str, ts: f64) -> Option<&'a str> {
    runs.iter()
        .filter(|r| r.at - MARK_SLACK <= ts && ts <= r.end + MARK_SLACK && r.convs.contains(conv))
        .max_by(|a, b| a.at.partial_cmp(&b.at).unwrap_or(std::cmp::Ordering::Equal))
        .map(|r| r.ident.as_str())
}

// --- 读会话库 --------------------------------------------------------------------------------------------------------------

/// 共享的会话库（命令行的）：[(路径, 会话 id)]
pub(super) fn agy_files() -> Vec<(String, String)> {
    conv_files(&conv_dir())
}

/// 目录 dir 里的会话库：[(路径, 会话 id)]
fn conv_files(dir: &str) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = visible(dir)
        .into_iter()
        .filter_map(|n| {
            let id = n.strip_suffix(".db")?;
            CONV_RE.matches(id).then(|| (path::join(dir, &n), id.to_string()))
        })
        .collect();
    out.sort();
    out
}

/// 会话库都在这个目录里（共享的 ~/.gemini/antigravity-cli/conversations：cca 的各个 agy 账号经链接共用）
pub(crate) fn conv_dir() -> String {
    path::join_all(&[&agy().master, "antigravity-cli", "conversations"])
}

/// Antigravity App（cca agy app，docs/dev/desktop.md）的会话库都在这个目录里（共享的 ~/.gemini/antigravity/conversations：各账号的
/// App 经链接共用，不经 cca 打开的 App 用的也是它）
pub(super) fn app_conv_dir() -> String {
    path::join_all(&[&agy().master, "antigravity", "conversations"])
}

/// 目录 dir 里会话 conv 的库（<会话 id>.db）；会话 id 样子不对的是 None
pub(crate) fn conv_db(dir: &str, conv: &str) -> Option<String> {
    CONV_RE.matches(conv).then(|| path::join(dir, &format!("{conv}.db")))
}

/// 库和它的 -wal 的大小、修改时间（没变就不读）
pub(crate) fn stamp(p: &str) -> Option<String> {
    let st = std::fs::metadata(p).ok()?;
    let wal = std::fs::metadata(format!("{p}-wal")).ok();
    Some(format!(
        "{}:{}:{}:{}:{}",
        st.size(),
        st.mtime(),
        st.mtime_nsec(),
        wal.as_ref().map_or(0, |w| w.size()),
        wal.as_ref().map_or(0, |w| w.mtime_nsec() + w.mtime() * 1_000_000_000)
    ))
}

/// URI 里的路径：% ? # 要转义
fn uri_path(p: &str) -> String {
    p.replace('%', "%25").replace('?', "%3f").replace('#', "%23")
}

/// 只读地问一个会话库：有 -wal（可能有还没并回去的）时 -readonly，开不了（没有 -shm）或者没有 -wal 时 immutable。起不来、出错是 None
fn query(db: &str, script: &str) -> Option<String> {
    query_for(db, script, 30.0)
}

fn query_for(db: &str, script: &str, secs: f64) -> Option<String> {
    let run = |target: &str| -> Option<String> {
        let done = Proc::new(["sqlite3", "-readonly", "-batch", "-bail", target])
            .input(script.as_bytes())
            .stdout(Out::Capture)
            .stderr(Out::Null)
            .timeout(secs)
            .run()
            .ok()?;
        (done.rc == 0).then(|| done.out())
    };
    let wal = std::fs::metadata(format!("{db}-wal")).is_ok_and(|m| m.len() > 0);
    if wal {
        if let Some(out) = run(db) {
            return Some(out);
        }
    }
    run(&format!("file:{}?immutable=1", uri_path(db)))
}

/// 账号目录的摘要库（`conversation_summaries.db`）里某个会话的 `(title, preview)`；没有这一行、没装 sqlite3 或读不了是 None
pub(crate) fn summary_row(db: &str, conv: &str) -> Option<(String, String)> {
    summary_rows(db, &[conv]).pop().map(|(_, title, preview)| (title, preview))
}

/// 同 `summary_row`，一次问几个会话：`(会话 id, title, preview)`（只取前面几百个字），没有的不列
pub(crate) fn summary_rows(db: &str, convs: &[&str]) -> Vec<(String, String, String)> {
    let ok = |c: &&&str| (1..=128).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    let ids: Vec<String> = convs.iter().filter(ok).map(|c| format!("'{c}'")).collect();
    if ids.is_empty() || !have_sqlite3() {
        return Vec::new();
    }
    let col = |name: &str| format!("hex(substr(coalesce({name}, ''), 1, 1000))");
    let script = format!(
        ".timeout 1000\n.mode list\nselect conversation_id, {}, {} from conversation_summaries where conversation_id in ({});\n",
        col("title"),
        col("preview"),
        ids.join(",")
    );
    let text = |h: &str| String::from_utf8(unhex(h)?).ok();
    let row = |line: &str| {
        let mut parts = line.splitn(3, '|');
        Some((parts.next()?.to_string(), text(parts.next()?)?, text(parts.next()?)?))
    };
    query_for(db, &script, 2.0).unwrap_or_default().lines().filter_map(row).collect()
}

/// 摘要库里某个会话的 `workspace_uris`（在哪几个文件夹里，JSON 的列表）；没有这一行、旧版的库没有这一列、没装 sqlite3 是 None
pub(crate) fn workspace(db: &str, conv: &str) -> Option<String> {
    if !CONV_RE.matches(conv) || !have_sqlite3() {
        return None;
    }
    let ask = format!(
        ".timeout 1000\n.mode list\nselect hex(workspace_uris) from conversation_summaries where conversation_id = '{conv}';\n"
    );
    String::from_utf8(unhex(query_for(db, &ask, 2.0)?.trim())?).ok().filter(|uris| !uris.is_empty())
}

/// steps 里状态是「等着你」的那一步（CORTEX_STEP_STATUS_WAITING：agy 1.5.30 的枚举，问题、确认框弹在终端里等你的时候）
const STEP_WAITING: i64 = 9;
/// 等你答的问题只在最后这么几步里找：早就撂下的（agy 退出了还没答的）不算
const ASK_STEPS: usize = 4;

/// 会话库里等你答的问题：agy 问你的时候（ask_question 工具，问题和选项弹在终端里）这一步的 status 是 WAITING，metadata 的 4 是这次
/// 工具调用（{1 调用编号, 2 工具名, 3 参数的 JSON}：对着 1.5.30 的数据认的）。最后几步里有的话是它的参数（JSON 的
/// `{"questions": [{"question", "options"…}…]}`），没有是 Some(None)；读不了（库开不了、被占着）是 None
pub(crate) fn waiting_question(db: &str) -> Option<Option<String>> {
    let script =
        format!(".timeout 1000\n.mode list\nselect status, hex(metadata) from steps order by idx desc limit {ASK_STEPS};\n");
    let out = query_for(db, &script, 2.0)?;
    Some(out.lines().find_map(|line| {
        let (status, h) = line.split_once('|')?;
        if text::to_int(status)? != STEP_WAITING {
            return None;
        }
        let meta = unhex(h)?;
        let top = pb_fields(&meta)?;
        let call = pb_fields(pb_bytes(&top, 4)?)?;
        (pb_str(&call, 2)? == "ask_question").then(|| pb_str(&call, 3).unwrap_or_default().to_string())
    }))
}

/// 系统的 sqlite3 在不在（PATH 上有可执行的那一个）：没有时读不了会话库（Linux 上可能没装），状态栏里的本次金额不知道
pub(crate) fn have_sqlite3() -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::env::var_os("PATH").is_some_and(|p| {
        std::env::split_paths(&p)
            .any(|d| std::fs::metadata(d.join("sqlite3")).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0))
    })
}

/// 会话库里新写的几行（只读，`query`）：gen_metadata 里 idx 大于 g0 的（每次请求一行，带模型名：`gen_row`）、steps 里 idx 大于 s0 的
/// （每一步的 metadata：`step_reply`），各按 idx 排好。返回 (读到多少字节, [(是 gen_metadata 的那一行, idx, 内容)])；读不了是 None
pub(crate) fn new_rows(db: &str, g0: i64, s0: i64) -> Option<(usize, Vec<(bool, i64, Vec<u8>)>)> {
    let script = format!(
        ".mode list\nselect 'g', idx, hex(data) from gen_metadata where idx > {g0} order by idx;\n\
         select 's', idx, hex(metadata) from steps where idx > {s0} order by idx;\n"
    );
    let out = query(db, &script)?;
    let rows = out
        .lines()
        .filter_map(|line| {
            let mut parts = line.splitn(3, '|');
            let (kind, idx, h) = (parts.next()?, parts.next().and_then(text::to_int)?, parts.next()?);
            Some((kind == "g", idx, unhex(h)?))
        })
        .collect();
    Some((out.len(), rows))
}

fn unhex(h: &str) -> Option<Vec<u8>> {
    if !h.len().is_multiple_of(2) {
        return None;
    }
    (0..h.len()).step_by(2).map(|i| u8::from_str_radix(h.get(i..i + 2)?, 16).ok()).collect()
}

impl CostScan {
    /// 读共享的会话库里新增的回复，并进 j；live 记下读过的路径（scan.json 的 files 里不在的清掉）。命令行的算折合金额、记实际模型
    /// （actual.rs）；Antigravity App 的只记实际模型
    pub(super) fn agy(&mut self, live: &mut HashSet<String>, checkpoint: &mut dyn FnMut(&Seen) -> R<()>) -> R<()> {
        let mut runs: Option<Vec<Run>> = None;
        self.agy_dir(Source::Cli, agy_files(), &mut runs, live, checkpoint)?;
        self.agy_dir(Source::App, conv_files(&app_conv_dir()), &mut runs, live, checkpoint)
    }

    /// 一个目录里的会话库（files）。src 是 App 的：不算折合金额、不记每个会话的用量、不认账号（去重另算一种：i）
    fn agy_dir(
        &mut self,
        src: Source,
        files: Vec<(String, String)>,
        runs: &mut Option<Vec<Run>>,
        live: &mut HashSet<String>,
        checkpoint: &mut dyn FnMut(&Seen) -> R<()>,
    ) -> R<()> {
        if files.is_empty() {
            return Ok(());
        }
        let cli = src == Source::Cli;
        let models = self.j.dict("am").expect("scan.json 核对过");
        // 模型检测的对话（fingerprint/clean.rs：找到时就记下，问完删掉）不算
        let purged = crate::cmd::fingerprint::clean::purged();
        for (p, conv) in files {
            if purged.contains(&format!("agy:{conv}")) {
                continue;
            }
            live.insert(p.clone());
            let Some(now_stamp) = stamp(&p) else { continue };
            let Ok(st) = std::fs::metadata(&p) else { continue };
            let mtime = shutil::st_mtime(&st);
            if cli {
                match self.oldest.iter_mut().find(|(t, _)| *t == "agy") {
                    Some((_, m)) => *m = m.min(mtime),
                    None => self.oldest.push(("agy", mtime)),
                }
            }
            let all = self.j.dict("files").expect("scan.json 核对过");
            let same_file = |c: &Dict| {
                c.get("ino").is_some_and(|v| v.py_eq(&V::Int(st.ino() as i64)))
                    && c.get("dev").is_some_and(|v| v.py_eq(&V::Int(st.dev() as i64)))
            };
            let cur = match all.dict(&p).filter(|c| same_file(c) && c.get("s").is_some_and(|s| s.is_int())) {
                Some(c) => c,
                None => dict! { "ino" => st.ino() as i64, "dev" => st.dev() as i64, "s" => -1, "g" => -1 },
            };
            all.set(p.as_str(), &cur);
            if cur.get("st").is_some_and(|s| s.as_str() == Some(now_stamp.as_str())) {
                continue;
            }
            let (s0, g0) = (cur.at("s").as_int().unwrap_or(-1), cur.at("g").as_int().unwrap_or(-1));
            let Some((bytes, rows)) = new_rows(&p, g0, s0) else {
                cur.set("st", now_stamp); // 读不了（不是 agy 的库、没装 sqlite3）：库变了再试
                continue;
            };
            self.files += 1;
            self.bytes += bytes as i64;
            if cli {
                // 每个会话的用量：一个库是一个会话（不知道工作目录）
                self.sess_open("agy", Some(&conv));
            }
            // hold：第一个还拿不准的那一步（新写的、还认不出账号或模型的）：后面的照样算（同一个回复去重），进度只推到它前面
            let (mut s, mut hold) = (s0, None::<i64>);
            let mut gens = Gens::new(g0);
            for (gen, idx, data) in rows {
                if gen {
                    if let Some(g) = gens.add(idx, &data) {
                        learn(&models, g);
                    }
                    continue;
                }
                let (ts, r) = step_reply(&data);
                let Some(r) = r else {
                    // 不是模型回复的那一步（或者还没写完的；读不出时间的按库的修改时间）：新的先不跳过
                    if self.now - ts.unwrap_or(mtime) < AGY_DEFER {
                        hold.get_or_insert(idx);
                    } else {
                        s = s.max(idx);
                    }
                    continue;
                };
                // 这条回复自己那一次请求里写的：服务器报的模型名、要的模型；对不上请求的那一行时照模型的编号查
                let asked = gens.of(&r.rid).and_then(|g| Some((g.asked.clone()?, g.name.clone()?)));
                let name = gens
                    .of(&r.rid)
                    .and_then(|g| g.name.clone())
                    .or_else(|| models.str(&r.model_id.to_string()).map(|m| m.to_string()));
                let who = if cli {
                    let runs = runs.get_or_insert_with(|| agy_runs(self.now));
                    run_who(runs, &conv, r.ts).map(|w| w.to_string())
                } else {
                    None
                };
                if ((cli && who.is_none()) || name.is_none()) && self.now - r.ts < AGY_DEFER {
                    hold.get_or_insert(idx); // 日志、模型名可能还没写下：下次再看
                    continue;
                }
                let key = (if cli { b'a' } else { b'i' }, sha1_head(format!("{conv}\0{}", r.rid).as_bytes()));
                let counted = if cli {
                    let model = name.as_deref().map(agy_model).unwrap_or_default();
                    let (micro, tok) = cost_agy(&model, r.ts, r.inp, r.out, r.cr);
                    let who = who.as_deref().map(|w| V::from(text::partition(w, ":").2)).unwrap_or(V::None);
                    self.add("agy", &who, Some(r.ts), key, micro, tok, &model)
                } else {
                    self.fresh(r.ts, key).is_some()
                };
                if let Some((asked, name)) = asked.filter(|_| counted) {
                    self.actual(who.as_deref().unwrap_or(super::actual::NOBODY), src, r.ts, &asked, &name);
                }
                gens.settle(&r.rid);
                s = s.max(idx);
            }
            if let Some(h) = hold {
                s = s.min(h - 1);
            }
            cur.set("s", s);
            // 先不算的回复、刚改过的库里还没写下回复那一步的请求：它们的那一行下次还要读得到
            cur.set("g", gens.upto(hold.is_some() || self.now - mtime < AGY_DEFER));
            if hold.is_none() {
                cur.set("st", now_stamp);
            } else {
                cur.pop("st");
            }
            checkpoint(&self.seen)?;
        }
        Ok(())
    }
}

/// 测试用：照 agy 1.5.x 的样子写 protobuf、会话库（字段号同上面读的；假 agy 的 `reply` 是同一个样子），meter/agy.rs 的测试也用
#[cfg(test)]
pub(crate) mod fake {
    pub fn vint(mut x: u64, out: &mut Vec<u8>) {
        loop {
            let b = (x & 0x7f) as u8;
            x >>= 7;
            if x == 0 {
                out.push(b);
                return;
            }
            out.push(b | 0x80);
        }
    }
    pub fn fint(n: u32, x: u64, out: &mut Vec<u8>) {
        vint(u64::from(n) << 3, out);
        vint(x, out);
    }
    pub fn fbytes(n: u32, b: &[u8], out: &mut Vec<u8>) {
        vint((u64::from(n) << 3) | 2, out);
        vint(b.len() as u64, out);
        out.extend_from_slice(b);
    }

    /// 一次模型回复（rid 要 8 到 128 个字：`reply_of` 认的样子）
    pub struct Reply<'a> {
        pub model: u64,
        pub name: &'a str,
        /// 要的模型在界面上的名字（gen_metadata 的 1.21）；空的不写（照以前的样子）
        pub asked: &'a str,
        pub ts: u64,
        pub inp: u64,
        pub out: u64,
        pub cr: u64,
        pub rid: &'a str,
    }

    /// 往会话库 db（没有就建上）里加几次回复：每次先是用户输入的那一步（只有时间），再是 gen_metadata 一行（模型编号、名字）和
    /// 回复的那一步（时间、用量）。用系统的 sqlite3
    pub fn add(db: &str, replies: &[Reply]) {
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02X}")).collect::<String>();
        let mut sql = String::from(
            "create table if not exists steps (idx integer primary key, step_type integer not null default 0, status integer not null default 0, metadata blob);\n\
             create table if not exists gen_metadata (idx integer primary key, data blob, size integer not null default 0);\n",
        );
        for r in replies {
            let mut usage = Vec::new();
            fint(1, r.model, &mut usage);
            fint(2, r.inp, &mut usage);
            fint(3, r.out, &mut usage);
            fint(5, r.cr, &mut usage);
            fbytes(7, r.rid.as_bytes(), &mut usage);
            let (mut at, mut user, mut step) = (Vec::new(), Vec::new(), Vec::new());
            fint(1, r.ts, &mut at);
            fbytes(1, &at, &mut user);
            fbytes(1, &at, &mut step);
            fbytes(9, &usage, &mut step);
            let (mut inner, mut gen) = (Vec::new(), Vec::new());
            fbytes(4, &usage, &mut inner);
            fbytes(19, r.name.as_bytes(), &mut inner);
            if !r.asked.is_empty() {
                fbytes(21, r.asked.as_bytes(), &mut inner);
            }
            fbytes(1, &inner, &mut gen);
            sql += &format!(
                "insert into steps (step_type, status, metadata) values (14, 3, X'{}');\n\
                 insert into gen_metadata (data) values (X'{}');\n\
                 insert into steps (step_type, status, metadata) values (15, 3, X'{}');\n",
                hex(&user),
                hex(&gen),
                hex(&step)
            );
        }
        sql_run(db, &sql);
    }

    /// 往会话库 db 里加一步等你答的问题（agy 1.5.30 的 ask_question：status 9，metadata 的 4 是 {1 调用编号, 2 工具名, 3 参数的 JSON}）；
    /// tool 换成别的工具名、status 换成别的状态可以造不算的那几种
    pub fn ask(db: &str, tool: &str, args: &str, status: u64) {
        let hex = |b: &[u8]| b.iter().map(|x| format!("{x:02X}")).collect::<String>();
        let (mut at, mut call, mut step) = (Vec::new(), Vec::new(), Vec::new());
        fint(1, 1_797_000_000, &mut at);
        fbytes(1, b"8f0e58f1-9f8c-4efe-bc01-dc8e2c4e8e9e", &mut call);
        fbytes(2, tool.as_bytes(), &mut call);
        fbytes(3, args.as_bytes(), &mut call);
        fbytes(1, &at, &mut step);
        fint(3, 2, &mut step);
        fbytes(4, &call, &mut step);
        sql_run(
            db,
            &format!(
                "create table if not exists steps (idx integer primary key, step_type integer not null default 0, status integer not null default 0, metadata blob);\n\
                 insert into steps (step_type, status, metadata) values (132, {status}, X'{}');\n",
                hex(&step)
            ),
        );
    }

    /// 等你答的都答了（status 换成 3：DONE）
    pub fn answer(db: &str) {
        sql_run(db, "update steps set status = 3 where status = 9;\n");
    }

    fn sql_run(db: &str, sql: &str) {
        use std::io::Write;
        let mut child = std::process::Command::new("sqlite3")
            .arg(db)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::null())
            .spawn()
            .expect("sqlite3");
        child.stdin.take().unwrap().write_all(sql.as_bytes()).unwrap();
        assert!(child.wait().unwrap().success(), "sqlite3 写不了 {db}");
    }
}

#[cfg(test)]
mod tests {
    use super::fake::{fbytes, fint};
    use super::*;

    pub fn usage(model: u64, rid: &str) -> Vec<u8> {
        let mut u = Vec::new();
        fint(1, model, &mut u);
        fint(2, 12080, &mut u);
        fint(3, 220, &mut u);
        fint(5, 11025, &mut u);
        fint(6, 24, &mut u);
        fbytes(7, rid.as_bytes(), &mut u);
        fint(9, 112, &mut u);
        fint(10, 108, &mut u);
        u
    }

    #[test]
    fn decodes_steps_and_gens() {
        let mut at = Vec::new();
        fint(1, 1795529662, &mut at);
        fint(2, 500_000_000, &mut at);
        let mut meta = Vec::new();
        fbytes(1, &at, &mut meta);
        fint(3, 2, &mut meta);
        fbytes(9, &usage(1526, "vpsFa5PHLISRur8P"), &mut meta);
        fint(11, 1526, &mut meta);
        let (ts, r) = step_reply(&meta);
        assert_eq!(ts, Some(1795529662.5));
        let r = r.unwrap();
        assert_eq!(r, Reply { ts: 1795529662.5, model_id: 1526, rid: "vpsFa5PHLISRur8P".into(), inp: 12080, out: 220, cr: 11025 });
        // 别的步：没有用量
        let mut other = Vec::new();
        fbytes(1, &at, &mut other);
        assert_eq!(step_reply(&other), (Some(1795529662.5), None));
        assert_eq!(step_reply(b"\xff\xff"), (None, None));

        let mut inner = Vec::new();
        fbytes(4, &usage(1526, "vpsFa5PHLISRur8P"), &mut inner);
        fbytes(19, b"gemini-4-hydrogen", &mut inner);
        fbytes(21, "Gemini 4 Hydrogen (Medium)".as_bytes(), &mut inner);
        let mut gen = Vec::new();
        fbytes(1, &inner, &mut gen);
        let want = Gen {
            model_id: 1526,
            rid: Some("vpsFa5PHLISRur8P".into()),
            name: Some("gemini-4-hydrogen".into()),
            asked: Some("Gemini 4 Hydrogen (Medium)".into()),
        };
        assert_eq!(gen_row(&gen), Some(want));
        // 没成的请求：有用量那一段（模型的编号）和要的模型，没有回复 id、服务器报的模型名
        let (mut failed, mut u) = (Vec::new(), Vec::new());
        fint(1, 1427, &mut u);
        let mut inner = Vec::new();
        fbytes(4, &u, &mut inner);
        fbytes(21, b"Gemini Carbon (High)", &mut inner);
        fbytes(1, &inner, &mut failed);
        assert_eq!(
            gen_row(&failed),
            Some(Gen { model_id: 1427, rid: None, name: None, asked: Some("Gemini Carbon (High)".into()) })
        );
        assert_eq!(gen_row(b"\xff\xff"), None);
    }

    /// gen_metadata 的一行：模型的编号、回复 id（空的不写）、服务器报的模型名（空的不写）、要的模型
    fn gen_data(model: u64, rid: &str, name: &str, asked: &str) -> Vec<u8> {
        let (mut u, mut inner, mut gen) = (Vec::new(), Vec::new(), Vec::new());
        fint(1, model, &mut u);
        if !rid.is_empty() {
            fbytes(7, rid.as_bytes(), &mut u);
        }
        fbytes(4, &u, &mut inner);
        if !name.is_empty() {
            fbytes(19, name.as_bytes(), &mut inner);
        }
        fbytes(21, asked.as_bytes(), &mut inner);
        fbytes(1, &inner, &mut gen);
        gen
    }

    #[test]
    fn replies_find_their_own_request() {
        // 同一个编号（1427）先后两个名字：回复照它自己那一次请求的，不看先读到哪一行
        let mut gens = Gens::new(4);
        let models = Dict::new();
        for (idx, rid, name) in [
            (5, "rid-00001", "gemini-4-carbon"),
            (6, "rid-00002", "gemini-4-carbon-ultra-b"),
            (7, "", ""),
            (8, "rid-00004", "gemini-4-carbon"),
        ] {
            if let Some(g) = gens.add(idx, &gen_data(1427, rid, name, "Gemini Carbon (High)")) {
                learn(&models, g);
            }
        }
        assert_eq!(gens.add(9, b"\xff\xff"), None); // 读不出的那一行跳过去
        assert_eq!(gens.of("rid-00002").and_then(|g| g.name.as_deref()), Some("gemini-4-carbon-ultra-b"));
        assert_eq!(gens.of("rid-00004").and_then(|g| g.name.as_deref()), Some("gemini-4-carbon"));
        assert_eq!(gens.of("rid-00009"), None);
        // 编号 → 名字：变体不改它（照着要的模型答的那一行才改），所以和先后没关系
        assert_eq!(models.str("1427").as_deref(), Some("gemini-4-carbon"));
        let late = Dict::new();
        for name in ["gemini-4-carbon-ultra-b", "gemini-4-carbon", "gemini-4-carbon-ultra-b"] {
            learn(&late, &gen_row(&gen_data(1427, "rid-00001", name, "Gemini Carbon (High)")).unwrap());
        }
        assert_eq!(late.str("1427").as_deref(), Some("gemini-4-carbon"));
        // 只见过变体的编号：先记着（总比没有名字好）
        let only = Dict::new();
        learn(&only, &gen_row(&gen_data(1427, "rid-00001", "gemini-4-carbon-ultra-b", "Gemini Carbon (High)")).unwrap());
        assert_eq!(only.str("1427").as_deref(), Some("gemini-4-carbon-ultra-b"));
        // 读到哪：都算过了读到头；有先不算的回复时停在它那一行前面（没有回复 id 的那一行不用等）；不等的时候读到头
        assert_eq!((gens.upto(true), gens.upto(false)), (4, 9));
        gens.settle("rid-00001");
        assert_eq!(gens.upto(true), 5);
        gens.settle("rid-00002");
        assert_eq!(gens.upto(true), 7);
        gens.settle("rid-00004");
        assert_eq!((gens.upto(true), gens.upto(false)), (9, 9));
        assert_eq!((Gens::new(12).upto(true), Gens::new(12).upto(false)), (12, 12));
    }

    #[test]
    fn prices() {
        assert_eq!(agy_model("claude-opus-5-5-high"), "claude-opus-5-5");
        assert_eq!(agy_model("Gemini-4-Neon"), "gemini-4-neon");
        // 1M 输入 + 1M 输出 + 1M 缓存读
        let m = 1_000_000;
        let usd = |model: &str, ts: f64| (cost_agy(model, ts, m, m, m).0.unwrap() / 1e3).round() / 1000.0;
        assert_eq!(usd("gemini-4-neon", 0.0), 18.15);
        assert_eq!(usd("gemini-4-hydrogen", 0.0), 9.075);
        assert_eq!(usd(&agy_model("gemini-helium-xhigh"), 0.0), 9.075); // 名字里没有版本号的
        assert_eq!(usd("gemini-4-helium", 0.0), 9.075); // 服务器在会话库里报的名字
        assert_eq!((usd("gemini-4-carbon", 1796111999.0), usd("gemini-4-carbon", 1796112000.0)), (12.1, 24.2));
        assert_eq!((usd("gemini-4-argon", 1796111999.0), usd("gemini-4-argon", 1796112000.0)), (12.1, 24.2));
        // Claude 的模型按 Anthropic 的标价：opus 5.5 输入 4、输出 20、缓存读 0.20
        assert_eq!(usd("claude-opus-5-5", 0.0), 24.2);
        assert_eq!(cost_agy("gemini-9-unknown", 0.0, m, m, m), (None, [m, m, m, 0]));
        // 变体（服务器报的名字是表里的模型名后面再接几段）：按那个模型估算，分段的标价也照它
        for (model, want) in [
            ("gemini-4-carbon", Some(("gemini-4-carbon", false))),
            ("gemini-4-carbon-ultra-b", Some(("gemini-4-carbon", true))),
            ("gemini-4-neon-s", Some(("gemini-4-neon", true))),
            ("gemini-4-helium", Some(("gemini-4-helium", false))),
            ("gemini-helium-trial", Some(("gemini-helium", true))),
            ("gemini-4-carbonate", None), // 不是接着 - 的
            ("gemini-4", None),
            ("gemini-9-unknown", None),
            ("claude-opus-5-5", None),
            ("", None),
        ] {
            assert_eq!(gemini_priced_by(model), want, "{model}");
        }
        assert_eq!(
            (usd("gemini-4-carbon-ultra-b", 1796111999.0), usd("gemini-4-carbon-ultra-b", 1796112000.0)),
            (usd("gemini-4-carbon", 1796111999.0), usd("gemini-4-carbon", 1796112000.0))
        );
        assert_eq!(priced_as("gemini-4-carbon-ultra-b"), Some("gemini-4-carbon"));
        assert_eq!(priced_as("gemini-4-carbon"), None, "有自己的标价：不是估算的");
    }

    #[test]
    fn who_is_the_run_that_used_the_conversation() {
        let run = |ident: &str, at: f64, end: f64, c: &[&str]| Run {
            ident: ident.into(),
            at,
            end,
            convs: c.iter().map(|x| x.to_string()).collect(),
        };
        let runs = vec![run("agy:a@example.com", 100.0, 200.0, &["c1"]), run("agy:b@example.com", 150.0, 300.0, &["c2", "c1"])];
        assert_eq!(run_who(&runs, "c1", 120.0), Some("agy:a@example.com"));
        assert_eq!(run_who(&runs, "c1", 160.0), Some("agy:b@example.com")); // 两次都对得上：最晚开始的
        assert_eq!(run_who(&runs, "c2", 120.0), None);
        assert_eq!(run_who(&runs, "c1", 302.0), Some("agy:b@example.com"));
        assert_eq!(run_who(&runs, "c1", 303.0), None);
    }

    #[test]
    fn log_names() {
        let t = log_time("cli-20261124_215602.log").unwrap();
        assert_eq!(t, mktime(2026, 11, 24, 21, 56, 2, -1));
        assert_eq!(log_time("acp-server-20261127_121022-91234.log"), Some(mktime(2026, 11, 27, 12, 10, 22, -1)));
        for bad in ["acp-login-20261112_172531-86873.log", "cli.log", "cli-20261124_215602.log.1", "acp-server-20261127_1210-1.log"]
        {
            assert!(log_time(bad).is_none(), "{bad}");
        }
    }

    /// 会话 id 的样子：第 n 个
    fn conv(n: usize) -> String {
        format!("{n:08x}-0000-4000-8000-000000000000")
    }

    /// 临时的账号目录（日志目录建好）
    fn acct() -> crate::py::shutil::TemporaryDirectory {
        let d = crate::py::shutil::TemporaryDirectory::new("cca-agyruns.", &crate::py::fs::gettempdir()).unwrap();
        std::fs::create_dir_all(log_dir(&d.name)).unwrap();
        d
    }

    /// 在账号目录 dir 里写一份日志，名字里的时间是 at（本地时间），返回路径
    fn log_at(dir: &str, at: f64, text: &str) -> String {
        let p = path::join(&log_dir(dir), &format!("cli-{}.log", strftime_local("%Y%m%d_%H%M%S", at)));
        std::fs::write(&p, text).unwrap();
        p
    }

    /// 状态栏记下的那一份（meter/agy.rs 写的样子；tool 照这个进程现在的工具：live::load 核对它）
    fn live_doc(dir: &str, id: &str, pid: i64, convs: &[&str]) {
        let s = Dict::new();
        for c in convs {
            s.set(*c, dict! { "b" => 0.0, "l" => 0.0 });
        }
        let t = crate::core::tool::t().name;
        live::save(
            dir,
            pid,
            &dict! { "v" => 1, "tool" => t, "id" => id, "pid" => pid, "usd" => 0.0, "s" => s, "k" => 0.0, "q" => true },
        )
        .unwrap();
    }

    fn set_mtime(p: &str, t: f64) {
        let at = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs_f64(t);
        std::fs::File::options().write(true).open(p).unwrap().set_modified(at).unwrap();
    }

    #[test]
    fn conversation_ids_said_in_logs() {
        assert!(
            AGY_LOG_SAID.iter().all(|p| !p.contains(|c: char| r"\.+*?()|[]{}^$".contains(c))),
            "AGY_LOG_SAID 原样拼进正则，不能有正则的符号"
        );
        // 真日志里的样子（1.5.x）
        let text = [
            format!(
                "I1202 01:00:00.000000 1 server.go:1269] Created conversation {} (backend=BACKEND_TYPE_UNSPECIFIED)\n",
                conv(1)
            ),
            format!("I1202 01:00:00.000000 1 conversation_manager.go:1282] Streaming conversation {}\n", conv(2)),
            format!("I1202 01:00:00.000000 1 server.go:1300] Opened conversation update stream for {}\n", conv(3)),
            format!("I1202 01:00:00.000000 1 server.go:1351] Stream goroutine exited for {}\n", conv(4)),
            format!("I1202 01:00:00.000000 1 server.go:1901] Sending user message to conversation {}\n", conv(5)),
            format!("I1202 01:00:00.000000 1 conversation_manager.go:1080] Forwarding user message to conversation {}\n", conv(6)),
            format!(
                "I1202 01:00:00.000000 1 metrics.go:88] map[blocking:false cascade_id:{} cascade_send_latency_ms:0]\n",
                conv(7)
            ),
            format!("I1202 01:00:00.000000 1 rpcs_backend.go:593] CancelCascadeInvocation requested: cascade_id=\"{}\"\n", conv(8)),
            // 说过的不再记
            format!("I1202 01:00:00.000000 1 server.go:1901] Sending user message to conversation {}\n", conv(1)),
            // 找会话、列会话时说的（可能是别的账号的）、被别的 agy 盖掉了半截的、大写的都不认
            format!("I1202 01:00:00.000000 1 server.go:700] GetConversationDetail: found conversation {}\n", conv(9)),
            format!(
                "I1202 01:00:00.000000 1 server.go:1269] Created conversation {}I1202 01:00:01.000000 2 main.go:1] x\n",
                &conv(10)[..30]
            ),
            format!("I1202 01:00:00.000000 1 server.go:1269] Created conversation {}\n", conv(11).to_uppercase()),
        ]
        .concat();
        assert_eq!(said(&text), (1..=8).map(conv).collect::<Vec<_>>());
        let mut v = Vec::new();
        add_convs(&mut v, (0..AGY_CONVS_MAX + 9).map(conv));
        assert_eq!(v.len(), AGY_CONVS_MAX);
    }

    #[test]
    fn traces_put_the_statusline_first_and_add_the_logs() {
        let tmp = acct();
        let d = tmp.name.as_str();
        let since = 1_796_200_000.0;
        let (a, b, c) = (conv(1), conv(2), conv(3));
        live_doc(d, "a1", 42, &[&a, "c-1", &b]);
        set_mtime(&live::path_of(d, 42), since + 500.0);
        let p = log_at(d, since + 1.0, &format!("x] Created conversation {c}\nx] Sending user message to conversation {a}\n"));
        set_mtime(&p, since + 10.0);
        log_at(d, since - 100.0, &format!("x] Created conversation {}\n", conv(4))); // 别的运行的
        let mut tr = Traces::new(d, "a1");
        // 状态栏记下的在前（不像会话 id 的不要），再并上这段时间的日志里的；最后的动静取最晚的
        assert_eq!(tr.convs(Some(42), since, since + 60.0), (vec![a.clone(), b.clone(), c.clone()], Some(since + 500.0)));
        // 以前的运行不读状态栏记下的；不是这个账号目录名的那一份不认
        assert_eq!(tr.convs(None, since, since + 60.0), (vec![c.clone(), a.clone()], Some(since + 10.0)));
        assert_eq!(Traces::new(d, "b2").convs(Some(42), since, since + 60.0).0, vec![c.clone(), a.clone()]);
        // 什么都没有：没有最后的动静（不补记）
        assert_eq!(tr.convs(Some(7), since + 1000.0, since + 1060.0), (Vec::new(), None));
    }

    #[test]
    fn old_records_are_read_again_once() {
        let tmp = acct();
        let d = tmp.name.as_str();
        let runs = path::join(d, AGY_RUNS);
        let t0 = 1_796_200_000.0;
        let (a, b, c) = (conv(1), conv(2), conv(3));
        // 以前的 cca 认不出这一句（同一秒起的几个 agy 互相盖掉了开头那几句）
        log_at(d, t0 + 1.0, &format!("x] Forwarding user message to conversation {a}\n"));
        std::fs::write(
            &runs,
            format!(
                "{{\"at\":{t0},\"end\":{},\"pid\":7,\"convs\":[]}}\n{{\"at\":{},\"end\":{},\"pid\":8,\"convs\":[\"{b}\"],\"v\":2}}\n\
                 not json\n{{\"at\":{},\"end\":{},\"pid\":7,\"convs\":[\"{c}\"]}}\n",
                t0 + 60.0,
                t0 + 100.0,
                t0 + 160.0,
                t0 + 0.4,
                t0 + 70.0
            ),
        )
        .unwrap();
        let got = |write: bool| {
            let recs = recorded_runs(d, &mut Traces::new(d, "a1"), write);
            recs.into_iter().map(|r| (r.pid, r.at, r.end, r.convs, r.v)).collect::<Vec<_>>()
        };
        let want = vec![
            (7, t0, t0 + 70.0, vec![c.clone(), a.clone()], AGY_RUN_V),
            (8, t0 + 100.0, t0 + 160.0, vec![b.clone()], AGY_RUN_V),
        ];
        let lines = || std::fs::read_to_string(&runs).unwrap().lines().map(str::to_string).collect::<Vec<_>>();
        // 只读：照样再认，不写
        assert_eq!(got(false), want);
        assert_eq!(lines().len(), 4);
        // 再认一遍以后追加一行带 v 的，旧的那几行不动；下一次合成以后不用再认、不再追加
        assert_eq!(got(true), want);
        let all = lines();
        assert_eq!(all.len(), 5);
        assert_eq!(
            all[4],
            format!("{{\"at\":{t0:?},\"end\":{:?},\"pid\":7,\"convs\":[\"{c}\",\"{a}\"],\"v\":{AGY_RUN_V}}}", t0 + 70.0)
        );
        assert_eq!(got(true), want);
        assert_eq!(lines(), all);
    }

    #[test]
    fn clobbered_logs_lose_ids_but_never_invent_one() {
        // 同一个账号同一秒起的几个 agy 写同一份日志（名字一样）：各写各的位置（自己的偏移，从头写起），一次写几整行，先后随机。
        // 日志里认出的会话 id 只会少，不会多出谁都没用过的（会话 id 认错了账号）；状态栏记下的一直都在、排在前面
        let mut seed = 0x9e37_79b9_7f4a_7c15u64;
        let mut rnd = move |n: usize| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
            ((seed >> 33) % n as u64) as usize
        };
        let tmp = acct();
        let d = tmp.name.as_str();
        let since = 1_796_200_000.0;
        for round in 0..300usize {
            let writers = 2 + rnd(3);
            let (mut real, mut texts) = (Vec::new(), Vec::new());
            for w in 0..writers {
                let mut lines = vec![format!("I1202 01:00:00.000000 {w} main.go:52] Starting language server\n")];
                for i in 0..1 + rnd(3) {
                    let id = format!("{round:08x}-{w:04x}-4000-8000-{i:012x}");
                    let said = AGY_LOG_SAID[rnd(AGY_LOG_SAID.len())];
                    lines.push(format!("I1202 01:00:0{}.000000 {w} server.go:1269] {said}{id} (x)\n", rnd(10)));
                    lines.push(format!("I1202 01:00:01.000000 {w} client.go:7] ok\n"));
                    real.push(id);
                }
                texts.push(lines);
            }
            let (mut next, mut offset, mut buf) = (vec![0usize; writers], vec![0usize; writers], Vec::<u8>::new());
            while (0..writers).any(|w| next[w] < texts[w].len()) {
                let w = rnd(writers);
                let left = texts[w].len() - next[w];
                if left == 0 {
                    continue;
                }
                let k = 1 + rnd(3).min(left - 1);
                let chunk = texts[w][next[w]..next[w] + k].concat();
                next[w] += k;
                let at = offset[w];
                if buf.len() < at + chunk.len() {
                    buf.resize(at + chunk.len(), 0);
                }
                buf[at..at + chunk.len()].copy_from_slice(chunk.as_bytes());
                offset[w] += chunk.len();
            }
            let p = log_at(d, since, "");
            std::fs::write(&p, &buf).unwrap();
            let shown = format!("{round:08x}-0000-4000-8000-{:012x}", 0);
            live_doc(d, "a1", 42, &[&shown]);
            let (got, _) = Traces::new(d, "a1").convs(Some(42), since, since + 60.0);
            assert_eq!(got.first(), Some(&shown), "{round}");
            assert!(got.iter().all(|c| real.contains(c)), "{round}: {got:?}");
        }
    }

    #[test]
    fn agy_log_rules_pinned() {
        // 认会话 id 的规矩变了：把 AGY_RUN_V 加一（以前记的运行照新的规矩再认一遍），同时改 COST_BUILD（cost.rs 的
        // price_tables_pinned_to_build：以前算过的回复才会按新认出的重新认账号），再把这里的两项换成新的
        let rules = format!("{AGY_LOG_NAME:?}{AGY_LOG_SAID:?}");
        assert_eq!(
            (AGY_RUN_V, &sha256_hex(rules.as_bytes())[..16]),
            (2, "f7815a8a5a0f8cc6"),
            "认会话 id 的规矩变了：AGY_RUN_V 加一、改 COST_BUILD，再把这里的两项换成新的"
        );
    }
}
