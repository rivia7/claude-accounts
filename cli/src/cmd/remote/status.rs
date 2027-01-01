//! 手机上的「总览」「用量统计」「折合金额」「共享与同步」几页和额度的通知（docs/dev/remote.md「手机上的账号」）。这台机器上各个账号的状态
//! （登录、套餐、用量、每周用量、折合金额、在不在用）和这个配对所在的 Team 的状态按配对封好（`crypto::status_seal`，只有那个手机解得开），放到这个配对所在的那台服务器上（`status_put`）；手机查会话
//! 列表时顺带取走（`relay_list` 的 `have` / `status`）。额度用完了马上推一条通知（`push_note`）；恢复的那一条交给服务器（`status_put`
//! 的 `later`），到了重置的时候由它推：这台机器睡着了、手机锁着屏也收得到。
//!
//! - 只给手机（`peer.web`：iOS 上的 cca App、网页端），不给别的电脑；不让接入这台机器的（`Incoming::None`）不给，改成不让以后放一份
//!   空的上去盖掉原来的
//! - 和会话一样分 Team：一个配对只看得到走它那台服务器的账号（`relay::session_hub`）
//! - 不给邮箱：名字是别名（没起别名的是邮箱 @ 前面那一截，`far::short_name`）；认账号用的是按配对算的编号（`crypto::usage_tag`）和
//!   会话说明里的同一个账号摘要（`far::aid_of`：手机照它把会话放到账号下面）
//! - 额度用完的规则和 App 的一样（`exhausted`）
//!
//! `remote-status`（bash 的 `_remote-status`，在后台跑，CCA_RO=1）：查完用量（usage-render）、配好一个手机、改了它能不能接入以后由
//! `status_kick` 起；同时只有一个在跑，跑着的时候又有人叫的话它跑完再来一轮。这台机器记着放过什么（`~/.cca/remote/status.json`：
//! 每个配对放的那一份的摘要和时间、推过的“用完了”），没变的半小时才再放一次。

use super::crypto;
use super::far;
use super::local;
use super::ops;
use super::peers::{self, Incoming, Peer};
use super::relay::{self, Fault, Server};
use crate::cmd::arity;
use crate::cmd::browser::kernel::KernelKind;
use crate::cmd::cost::API_WHO;
use crate::cmd::gui::{gui_snapshot_for_phone, is_private_ver, update_check_file, ver_key};
use crate::cmd::hub::{HubKind, TeamTag};
use crate::cmd::presence::{flock, presence_aid, spawn_background};
use crate::cmd::risk::safeguard::{nth_today, until_text};
use crate::cmd::settings::home_tilde;
use crate::cmd::team::route::ALT_MAX;
use crate::cmd::usage::dicts;
use crate::core::model::parse_key;
use crate::core::relay::{id_of, Place};
use crate::py::fs;
use crate::py::hash::sha256_hex;
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::proc::{getenv, Cmd as Proc, In, Out};
use crate::py::time::{strftime_local, time};
use crate::py::R;
use crate::server::{LATER_MAX, LATER_SPAN, STATUS_BLOB};
use crate::{dict, list, re};
use std::collections::HashMap;

/// 没变的话多久再放一次：服务器只在内存里存着（重启就没了），手机也照放的时间说这是多久以前的
const EVERY: f64 = 1800.0;
/// 服务器不认 status_put（3.7.5 以前的、没开中转的）：多久以后再试
const OLD_AGAIN: f64 = 6.0 * 3600.0;
/// 两次查到的重置时间差不到这么多算同一轮（Codex 的重置时间是照“还有几秒”算的，每次差一两秒；下一轮至少晚 5 小时）
const SAME_ROUND: f64 = 3600.0;
/// 推过的“用完了”过了重置时间多久才忘掉：这期间同一轮的不再推（查到的用量时新时旧，用完没用完会来回变）
const FORGET: f64 = 86400.0;
/// 每个请求最多等几秒
const TIMEOUT: i64 = 10;
/// 判断额度用完的两个窗口，5 小时在前
const SLOTS: [&str; 2] = ["five_hour", "seven_day"];

/// 快照（`_gui state` 的那一份）里的一个账号
struct Acct {
    tool: String,
    /// 工具的叫法（Claude Code、Codex、Antigravity）
    label: String,
    /// 认账号（`acct_id`：按邮箱，换别名不变）：只用来算按配对的编号、第三方 API 账号的账号摘要（aid），不发出去
    ident: String,
    /// 第三方 API 账号（快照里账号的 kind 是 api）
    api: bool,
    /// 账号表的键：算会话说明里的账号摘要，不发出去
    key: String,
    name: String,
    /// 这个账号的会话走哪台服务器（一个配对只看得到走它那台的）
    hub: Option<HubKind>,
    /// 给手机的那一项（按配对的 id、aid、折合金额另加，见 doc_for）
    row: Dict,
    /// 折合金额（cost_of）：全的、设备那几行不带 token 的、再去掉每一项和每个模型的 token 的、再去掉按模型和按设备的（后三份太长时用）；
    /// 还没有记录是 None
    cost: Option<[Dict; 4]>,
    /// 挡住它的额度窗口（exhausted）
    used: Vec<(&'static str, Option<f64>)>,
    /// 触发 SafeGuard 以后要提醒的（slow_down）
    slow: Option<Slow>,
    /// 「恢复默认别名」能改回的 Team 给的别名（快照里账号的 team_aliases，照加入 Team 的先后）：只给能远程管理的手机（doc_for）
    aliases: Vec<TeamAlias>,
    /// 账号的浏览器和桌面 App 用不用出口所在地的时区（快照里账号的 exit_tz）：能切换的（can.exit_tz：macOS 上的官方账号）才有；
    /// 只给能远程管理的手机（doc_for 写成 tz）
    tz: Option<bool>,
    /// 它的浏览器、App 的时区或者语言和出口对不上（快照里账号的 exit_match）：那句话、选过以后不再问没有；同样只给能远程管理的手机
    /// （doc_for 写成 tz_diff：`{t, muted?}`，手机写在「时区跟出口」的开关下面）
    tz_diff: Option<(String, bool)>,
    /// Team 不再分配了、这台电脑本来就有、还没定删除还是保留（快照里账号的 team_dropped：Team 的编号、名字）：给能远程管理的手机
    /// （doc_for 写成 dropped，带着 `"del": true`：这台电脑的 cca 能删（3.9.18 起），手机照它给「删除」，没有的是旧版、只有「移出」；
    /// 远程管理的 team_rm / team_keep / team_park 照它问）；只能续接会话的手机只有编号（续接时不拿它当能选的账号）
    dropped: Option<(String, String)>,
    /// 能检测模型（快照里账号的 can.fingerprint：装了工具）：只给能远程管理的手机（doc_for 写成 fp_can；手机照它给「检测模型」，
    /// 远程管理的 fingerprint）
    fp_can: bool,
    /// Team 给的账号，这台电脑是那个 Team 的成员（快照里账号的 can_why.fingerprint 是 team_admin）：只在管理员设备上检测。给所有手机
    /// （doc_for 写成 "fp_why": "admin"：手机照它说要在哪里检测，4.0.25 起）
    fp_admin: bool,
    /// 第三方 API 账号的账号摘要（api_aids 算的）：照这台电脑的第一个 Team 的盐（它的折合金额经那个 Team 同步）；关了设备统计、
    /// 不在 Team 里时没有（折合金额只有这台电脑的：手机照留，不和别的电脑上名字一样的并成一个）
    api_aid: Option<String>,
    /// 账号浏览器的资料（快照里账号的 browser，browser_of 改写的）：能备份的（can.browser：macOS 上的官方账号）才有；只给能远程管理的手机
    /// （doc_for 写成 browser：手机照它画「浏览器」一节，远程管理的 browser_backup / browser_restore / browser_config 照它请，4.0.27 起）
    browser: Option<Dict>,
}

/// 账号的状态里一个账号最多带几份浏览器资料的备份（cca 每个账号留 5 份，恢复用的那一份不清：多留一点余地）
const BROWSER_BACKUPS: usize = 8;

/// 账号能改回的一个 Team 给的别名（PROTOCOL 2.2 账号的 team_aliases 里的一项）
struct TeamAlias {
    /// Team 的编号：只用来算按配对的编号（team_tag），不发出去
    tid: String,
    name: String,
    alias: String,
    /// 和账号表里现在的别名一样（手机上写「现在用的就是它」）
    same: bool,
    /// 那个 Team 的管理员锁定了别名
    locked: bool,
}

/// 一个账号最多带几个 Team 给的别名
const TEAM_ALIASES_MAX: usize = 8;
/// 一个账号最多带几个远程会话各花了多少（row_of 的 ss）
const SS_MAX: usize = 20;
/// 手机的「会话用量」（这台电脑的折合金额里的 sessions，_gui state 的 cost_sessions）每种工具最多几个、近几天的（手机按工具分组：
/// 按总数截的话用得多的工具把别的挤掉，同 cost/sessions.rs 的 SESS_STATE）
const SESS_PHONE: usize = 20;
const SESS_PHONE_DAYS: f64 = 14.0 * 86400.0;
/// 一个会话带几个模型（cca 的 cost_sessions 给的也是最多 3 个）
const SESS_PHONE_MODELS: usize = 3;
/// 会话的内容简介（会话用量、评审导图里的）最多几个字：两份会话用量里都有，手机上也只显示一两行
const TOPIC_PHONE: usize = 60;
/// 会话用量的一行里第几项是并行评审（Sess 的 row）
const SESS_REVIEW: usize = 13;
/// 手机的评审导图（_gui state 的 reviews）最多几个会话，一个会话最后请的几个评审，各自最后几次（近 SESS_PHONE_DAYS 天的）
const REVIEWS_PHONE: usize = 10;
const REVIEWS_PHONE_TALKS: usize = 3;
const REVIEWS_PHONE_ROUNDS: usize = 8;

impl Acct {
    /// 按配对算的编号：同一个账号在这个配对里一直是它（换别名不变），别的配对、服务器看不出是哪个账号
    fn tag(&self, p: &[u8]) -> String {
        account_tag(p, &self.tool, &self.ident)
    }

    /// 账号摘要（手机照它把几台电脑上的同一个账号认成一个）：官方账号照邮箱（far::aid_of，盐是这个配对的 Team 的，和会话说明里的
    /// 一样）；第三方 API 账号是 api_aid（4.0.25 起，和它的折合金额经 Team 同步时的一样：第一个 Team 一样的几台电脑上名字一样的
    /// 算同一个，手机的折合金额页只列一次。会话说明里没有）
    fn aid(&self, salt: Option<&str>) -> Option<String> {
        if self.api {
            return self.api_aid.clone();
        }
        far::aid_of(salt?, &self.tool, &self.key)
    }

    /// 它的浏览器能指定机型、系统（browser_of 的 pick）
    fn can_pick(&self) -> bool {
        self.browser.as_ref().is_some_and(|b| b.has("pick"))
    }

    /// 有自己的浏览器（browser_of 给了的）
    fn has_browser(&self) -> bool {
        self.browser.is_some()
    }
}

/// 一个账号按配对算的编号（ident：`acct_id`，账号目录名）。远程启动的说明里能挑的账号也用它（template.rs 的 `Pick::tag`）：
/// 手机照它认出是「账号」页里的哪一个
pub(super) fn account_tag(p: &[u8], tool: &str, ident: &str) -> String {
    tag(p, &["acct", tool, ident])
}

/// 以前的一个会话按配对算的编号：手机续接它时说的是这个（LAUNCH 的 `s`），launch.rs 照它找回是哪个
pub(super) fn session_tag(p: &[u8], tool: &str, id: &str) -> String {
    tag(p, &["sess", tool, id])
}

/// 一个 Team 按配对算的编号（tid：Team 的编号）：账号的 team_aliases 里认 Team 用它，远程管理的「恢复默认别名」（ops.rs）照它找回是哪个 Team
pub(super) fn team_tag(p: &[u8], tid: &str) -> String {
    tag(p, &["team", tid])
}

fn tag(p: &[u8], parts: &[&str]) -> String {
    crypto::usage_tag(p, &parts.join("\0"))
}

fn number(d: &Dict, k: &str) -> Option<f64> {
    d.get(k).filter(|v| !v.is_bool()).and_then(|v| v.as_num()).filter(|x| x.is_finite())
}

fn num(d: &Dict, k: &str) -> V {
    number(d, k).map_or(V::None, V::Float)
}

fn flag(d: &Dict, k: &str) -> bool {
    d.get(k).and_then(|v| v.as_bool()) == Some(true)
}

/// 金额（cca 给的美元）写成美分的整数（手机的那一份里金额都这么写：短）；没有是 null
fn cents(d: &Dict, k: &str) -> V {
    number(d, k).map_or(V::None, |x| V::Int((x * 100.0).round() as i64))
}

/// 一项的金额：没有的算 0
fn cents0(d: &Dict, k: &str) -> V {
    match cents(d, k) {
        V::None => V::Int(0),
        v => v,
    }
}

/// 0～1 的比例（缓存命中率）留三位小数；没有是 null
fn ratio(d: &Dict, k: &str) -> V {
    number(d, k).map_or(V::None, |x| V::Float((x * 1000.0).round() / 1000.0))
}

/// 次数、周数（不小于 0 的整数）；没有是 null
fn count(d: &Dict, k: &str) -> V {
    number(d, k).map_or(V::None, |x| V::Int(x.max(0.0).round() as i64))
}

/// 时间（秒，取整）；没有是 null
fn epoch(d: &Dict, k: &str) -> V {
    number(d, k).map_or(V::None, |x| V::Int(x.floor() as i64))
}

fn text(d: &Dict, k: &str, max: usize) -> String {
    far::clean(&d.str(k).map(|s| s.to_string()).unwrap_or_default(), max)
}

/// 过了重置时间（`reset`，或者重置时间不晚于现在）
fn is_reset(w: &Dict, now: f64) -> bool {
    flag(w, "reset") || number(w, "resets_epoch").is_some_and(|at| at <= now)
}

/// Antigravity 的几组额度里这个窗口用得最少的那个（停用的、没有百分比的不算；过了重置时间的算 0；一样多时先重置的那个，不知道什么时候
/// 重置的算最晚）：App 的 `UsageEntry.quotaLeast`
fn least(groups: &List, slot: &str, now: f64) -> Option<Dict> {
    let mut best: Option<(f64, f64, Dict)> = None;
    for g in groups.items() {
        let Some(buckets) = g.as_dict().and_then(|g| g.list("buckets")) else { continue };
        for b in buckets.items() {
            let Some(b) = b.as_dict() else { continue };
            if b.str("slot").as_deref() != Some(slot) || flag(&b, "disabled") {
                continue;
            }
            let Some(p) = number(&b, "utilization") else { continue };
            let used = if is_reset(&b, now) { 0.0 } else { p };
            let at = number(&b, "resets_epoch").unwrap_or(f64::INFINITY);
            if best.as_ref().is_none_or(|(u, t, _)| used < *u || (used == *u && at < *t)) {
                best = Some((used, at, b));
            }
        }
    }
    best.map(|(_, _, b)| b)
}

/// 挡住这个账号的额度窗口：`(窗口, 重置时间)`，5 小时在前。和 App 的 `Diagnosis.quotaPressure` 里用完了的那些是同一个规则
/// （macos/Sources/CcaKit/Model/Diagnosis.swift；iOS 的 App 也照它）：登录着、有用量（`source` 不是 none）、不是登录失效（`error_code`
/// 是 auth）；5 小时、本周两个窗口（Antigravity 是各组里这个窗口用得最少的那个：一组用完了别的组的模型照样能用），四舍五入以后到了
/// 100%、还没到重置时间（数据旧不旧不看：没到重置时间不会降下来）。模型级的窗口不算。a 是快照里的一个账号
pub fn exhausted(a: &Dict, now: f64) -> Vec<(&'static str, Option<f64>)> {
    if a.str("login").as_deref() != Some("logged_in") {
        return Vec::new();
    }
    let Some(u) = a.dict("usage") else { return Vec::new() };
    if u.str("source").as_deref().is_none_or(|s| s == "none") || u.str("error_code").as_deref() == Some("auth") {
        return Vec::new();
    }
    let groups = u.list("quota_groups").filter(|g| !g.is_empty());
    let mut out = Vec::new();
    for slot in SLOTS {
        let w = match &groups {
            Some(g) => least(g, slot, now),
            None => u.dict(slot),
        };
        let Some(w) = w else { continue };
        let Some(p) = number(&w, "utilization") else { continue };
        if !is_reset(&w, now) && p.round() >= 100.0 {
            out.push((slot, number(&w, "resets_epoch")));
        }
    }
    out
}

/// 一个用量窗口：用了百分之几、什么时候重置、过没过重置时间；没有是 null
fn window(w: Option<Dict>) -> V {
    let Some(w) = w else { return V::None };
    V::Dict(
        dict! { "utilization" => num(&w, "utilization"), "resets_epoch" => num(&w, "resets_epoch"), "reset" => flag(&w, "reset") },
    )
}

/// 用量条目（PROTOCOL 3.1）里手机要的：各个窗口用了多少、什么时候重置，什么时候查到的、别的设备查的是哪台（by，有才写）、出没出错（只给
/// 原因码，不给说明：说明里有端口号这些）。不给邮箱
fn usage_of(u: &Dict) -> Dict {
    let code = u.get("error_code").filter(|v| v.is_str()).unwrap_or(V::None);
    let d = dict! {
        "source" => u.str("source").map_or(V::None, V::from), "fetched_epoch" => num(u, "fetched_epoch"), "stale" => flag(u, "stale"),
        "error_code" => code, "five_hour" => window(u.dict("five_hour")), "seven_day" => window(u.dict("seven_day")),
    };
    // 同一个 Team 里别的设备查到、同步来的（usage/sync.rs）：这台电脑上没登录的账号也有
    let by = text(u, "by", 48);
    if !by.is_empty() {
        d.set("by", by);
    }
    let scoped = List::new();
    for m in u.list("model_scoped").map(|l| l.items()).unwrap_or_default() {
        let Some(m) = m.as_dict() else { continue };
        let row = window(Some(m.clone())).as_dict().expect("刚建的");
        row.set("name", far::clean(&m.str("name").map(|s| s.to_string()).unwrap_or_default(), 32));
        for k in ["allowance_percent_of_weekly", "used_percent_of_weekly"] {
            if let Some(x) = number(&m, k) {
                row.set(k, x);
            }
        }
        scoped.push(row);
    }
    d.set("model_scoped", scoped);
    let first = u.dict("use_first").map_or(V::None, |f| {
        V::Dict(dict! { "left_percent" => num(&f, "left_percent"), "from_epoch" => num(&f, "from_epoch"), "until_epoch" => num(&f, "until_epoch") })
    });
    d.set("use_first", first);
    // Codex 还能重置几次额度
    if let Some(r) = u.dict("reset_credits") {
        d.set(
            "reset_credits",
            dict! { "availableCount" => num(&r, "availableCount"), "next_expires_epoch" => num(&r, "next_expires_epoch") },
        );
    }
    // Antigravity 的几组额度
    if let Some(groups) = u.list("quota_groups") {
        let out = List::new();
        for g in groups.items() {
            let Some(g) = g.as_dict() else { continue };
            let buckets = List::new();
            for b in g.list("buckets").map(|l| l.items()).unwrap_or_default() {
                let Some(b) = b.as_dict() else { continue };
                let row = window(Some(b.clone())).as_dict().expect("刚建的");
                let slot = b.str("slot").filter(|s| SLOTS.contains(&&**s));
                row.set("slot", slot.map_or(V::None, V::from));
                row.set("disabled", flag(&b, "disabled"));
                row.set("remaining_amount", b.get("remaining_amount").filter(|v| v.is_int()).unwrap_or(V::None));
                buckets.push(row);
            }
            out.push(
                dict! { "name" => far::clean(&g.str("name").map(|s| s.to_string()).unwrap_or_default(), 64), "buckets" => buckets },
            );
        }
        d.set("quota_groups", out);
    }
    // Claude Code 登录时记下的套餐过时了（升降级以后要重新登录才会更新）：记下的那个（Mac App 的 Diagnosis.outdatedLoginPlan）
    let old = text(u, "outdated_login_plan", 32);
    if !old.is_empty() {
        d.set("outdated_login_plan", old);
    }
    d
}

/// 每周用量（PROTOCOL 2.2 的 `usage_weeks`）里手机的图要的
fn weeks_of(w: &Dict) -> Dict {
    let weeks = List::new();
    for x in w.list("weeks").map(|l| l.items()).unwrap_or_default() {
        let Some(x) = x.as_dict() else { continue };
        weeks.push(dict! {
            "start_epoch" => num(&x, "start_epoch"), "end_epoch" => num(&x, "end_epoch"), "used_percent" => num(&x, "used_percent"),
            "resets" => num(&x, "resets"), "current" => flag(&x, "current"), "partial" => flag(&x, "partial"),
        });
    }
    let summary = w.dict("summary").map_or(V::None, |s| {
        V::Dict(dict! {
            "weeks" => num(&s, "weeks"), "average_percent" => num(&s, "average_percent"), "maxed" => num(&s, "maxed"),
            "under_half" => num(&s, "under_half"),
        })
    });
    dict! { "since_epoch" => num(w, "since_epoch"), "weeks" => weeks, "summary" => summary }
}

/// Antigravity 的每周用量最多给几组（agy 现在给两组）
const GROUP_WEEKS: usize = 4;

/// Antigravity 各组的每周用量（PROTOCOL 2.2 的 `usage_weeks_groups`）：一组一项，认这一组的 id、agy 给的组名（手机照 Mac App 的译法显示），
/// 加上 weeks_of 的几项；不是对象、没有 id 的不要
fn groups_of(l: &List) -> List {
    let out = List::new();
    for g in l.items() {
        let Some(g) = g.as_dict() else { continue };
        let id = far::clean(&g.str("id").map(|s| s.to_string()).unwrap_or_default(), 64);
        if id.is_empty() || out.len() >= GROUP_WEEKS {
            continue;
        }
        let d = dict! { "id" => id, "name" => far::clean(&g.str("name").map(|s| s.to_string()).unwrap_or_default(), 64) };
        d.update(&weeks_of(&g));
        out.push(d);
    }
    out
}

/// 按模型的最多给几个（cca 排好的先后：手机上其余的照合计减出来，算「其他」）、按设备的最多给几台
const COST_MODELS: usize = 12;
const COST_DEVICES: usize = 8;
/// 没有公开价格的模型最多放几个名字；还没算进来的设备最多放几台的名字（手机上「a、b、c 等」只写三个）
const COST_UNPRICED: usize = 6;
const COST_MISSING: usize = 3;

/// 一台设备在手机上的编号（16 个十六进制字符）：cca 给的设备 id（那台设备的公钥的指纹）的摘要。几台电脑、几个 Team 放上来的同一台设备
/// 算出来都一样，手机照它把同一台设备的放到一起（Mac App 的设备菜单照 id）
fn dev_tag(id: &str) -> String {
    sha256_hex(format!("cca-remote/v1/device\0{id}"))[..16].to_string()
}

/// 次数：没有的算 0
fn count0(d: &Dict, k: &str) -> V {
    match count(d, k) {
        V::None => V::Int(0),
        v => v,
    }
}

/// 一列美元（设备的 `weeks_usd`、`days_usd`：和账号的 weeks、days 一一对应）写成美分
fn cents_list(d: &Dict, k: &str) -> Vec<V> {
    let usd = |v: &V| v.as_num().filter(|x| x.is_finite() && !v.is_bool());
    d.list(k)
        .map(|l| l.items())
        .unwrap_or_default()
        .iter()
        .map(|v| V::Int(usd(v).map_or(0, |x| (x * 100.0).round() as i64)))
        .collect()
}

/// 一段（按周的、按天的）读缓存的 token 和输入的 token（没走缓存的输入 + 缓存读 + 缓存写：cca 算缓存命中率的分母，cost.rs 的 cache_hit）：
/// 几个账号的缓存命中率手机照它们先加起来再算（和 cca 一个算法，不是把比率平均）
fn hit_tokens(ts: impl Iterator<Item = Dict>) -> V {
    let (mut read, mut all) = (0i64, 0i64);
    for t in ts {
        let n = |k: &str| number(&t, k).map_or(0, |x| x.max(0.0) as i64);
        read += n("cache_read");
        all += n("input") + n("cache_read") + n("cache_write");
    }
    V::from(vec![V::Int(read), V::Int(all)])
}

/// 一段的 token `[输入, 输出, 缓存读, 缓存写]`（PROTOCOL 2.2 的 `tokens`：输入是没走缓存的那一部分）；cca 没给是 null
fn tokens_of(t: Option<Dict>) -> V {
    t.map_or(V::None, |t| {
        let n = |k: &str| V::Int(number(&t, k).map_or(0, |x| x.max(0.0) as i64));
        V::from(vec![n("input"), n("output"), n("cache_read"), n("cache_write")])
    })
}

/// 按周、按天各项的起止（手机照它们首尾相接往前推）：最后一项结束的时间（`week_end`、`day_end`）、按周各项有几个小时（`week_hours`：换了切法的
/// 那一项不是 168）、开始有记录的时间（`since`：手机照它认哪几项开始时还没有记录，和 cca 的 `partial` 一样）、今天在那台电脑上是哪天
/// （`day_date`，cca 给的本地日期：手机照它往前数，写的是那台电脑上的日子）。没有按周、按天的（还没有记录）是 None
fn spans(c: &Dict, weeks: &[Dict], days: &[Dict]) -> Option<Dict> {
    let week_end = weeks.last().and_then(|w| number(w, "end_epoch"))?;
    let day_end = days.last().and_then(|w| number(w, "end_epoch"))?;
    let hours: Vec<V> = weeks
        .iter()
        .map(|w| {
            let span = number(w, "end_epoch").unwrap_or(0.0) - number(w, "start_epoch").unwrap_or(0.0);
            V::Int((span / 3600.0).round().max(0.0) as i64)
        })
        .collect();
    let d = dict! {
        "since" => epoch(c, "since_epoch"), "week_end" => week_end.floor() as i64, "week_hours" => hours, "day_end" => day_end.floor() as i64,
    };
    let date = days.last().map(|x| text(x, "date", 10)).unwrap_or_default();
    let digits = |b: &[u8]| b.iter().all(u8::is_ascii_digit);
    let b = date.as_bytes();
    if b.len() == 10 && b[4] == b'-' && b[7] == b'-' && digits(&b[..4]) && digits(&b[5..7]) && digits(&b[8..]) {
        d.set("day_date", date);
    }
    Some(d)
}

/// 一方（整个账号、一台设备）的几项：按周、按天各项的金额（美分）、合计（列出的各周、30 天）、平均、平均了几周几天、缓存命中率，
/// 后四样都是按周、按天两个（summary 是 cca 给的；合计照 cca 算好的给：各项四舍五入到分以后再加会差一两分）
fn figures(weeks: Vec<V>, days: Vec<V>, s: &Dict) -> Dict {
    dict! {
        "weeks" => weeks, "days" => days,
        "sum" => vec![cents0(s, "weeks_usd"), cents0(s, "days_usd")],
        "average" => vec![cents(s, "average_usd"), cents(s, "average_day_usd")],
        "average_n" => vec![count(s, "average_weeks"), count(s, "average_days")],
        "cache_hit" => vec![ratio(s, "weeks_cache_hit"), ratio(s, "days_cache_hit")],
    }
}

/// 按模型的一行：`[模型名或 null（没按模型记下的那一部分）, 近 12 周（美分）, 近 30 天, 暂按哪个同系列模型的价格（cca 的价格表里还没有它时）或 null,
/// [请求数], [其中没有公开价格的], [缓存命中率], [[读缓存的, 输入的] token], [[输入, 输出, 缓存读, 缓存写] token]]`，后五样都是按周、按天两个；
/// token 是 cca 给了才有（整个账号的、一台设备的那几行都给；3.9.1 及以前的 cca 只给整个账号的），带几样照 tokens（RowTokens）
fn model_row(m: &Dict, tokens: RowTokens) -> V {
    let name = m.get("model").filter(|v| v.is_str()).map_or(V::None, |_| V::from(text(m, "model", 48)));
    let (w, d) = (m.dict("weeks").unwrap_or_default(), m.dict("days").unwrap_or_default());
    let pair = |f: &dyn Fn(&Dict) -> V| V::from(vec![f(&w), f(&d)]);
    let base = text(m, "priced_as", 48);
    let mut row = vec![
        name,
        cents0(&w, "usd"),
        cents0(&d, "usd"),
        if base.is_empty() { V::None } else { V::from(base) },
        pair(&|x| count0(x, "requests")),
        pair(&|x| count0(x, "unpriced_requests")),
        pair(&|x| ratio(x, "cache_hit")),
    ];
    if tokens != RowTokens::No && (w.dict("tokens").is_some() || d.dict("tokens").is_some()) {
        row.push(pair(&|x| hit_tokens(x.dict("tokens").into_iter())));
        if tokens == RowTokens::All {
            row.push(pair(&|x| tokens_of(x.dict("tokens"))));
        }
    }
    V::from(row)
}

/// 按模型的一行带哪几样 token：都带、只带读缓存的和输入的（短：手机把几个账号的缓存命中率加起来算要它）、不带
#[derive(Clone, Copy, PartialEq)]
enum RowTokens {
    All,
    Hit,
    No,
}

/// 账号的折合金额（PROTOCOL 2.2 的 `cost`）里手机的「折合金额」页要的，写得紧凑（docs/dev/remote.md「手机上的账号」）：金额都是美分的整数；
/// 起止照首尾相接推出来（spans）；合计、平均、缓存命中率（figures）；读缓存的和输入的 token（`hit_tokens`：手机把几个账号的缓存命中率加起来算）；
/// 同步没成时 `sync` 是 cca 给的状态，还没算进来的设备有几台是 `missing`（`missing_names`：前几台的名字）。
/// fit 是 Full 时另带每一项的 token（`tk`：`[[按周的每一项], [按天的每一项]]`，一项是 tokens_of）和按模型的每一行的（model_row，账号的、设备的）：太长时
/// 最先去掉设备那几行的（NoDeviceTokens），再去掉账号的（NoTokens）。Brief（Off 一样）：再不带每一项的请求数（`req`、其中没有公开价格的 `unpriced`）、没有公开价格的模型（`unpriced_models`、近 12 周的请求数 `unpriced_n`）、
/// 按模型的（`models`：前 COST_MODELS 个，model_row）和按设备的（`devices`：用过它的设备，最多 COST_DEVICES 台，`[名字, 这台设备是 1, 近 12 周,
/// 近 30 天, 很久没同步上来是 1, 上次同步的时间, {"k": 设备编号（dev_tag）, 两台以上时还有那台设备的 figures 和它的 models}]`）：太长时先去掉它们。
/// 没有按周、按天的（还没有记录）是 None
fn cost_of(c: &Dict, fit: CostFit) -> Option<Dict> {
    let items =
        |k: &str| -> Vec<Dict> { c.list(k).map(|l| l.items()).unwrap_or_default().iter().filter_map(|x| x.as_dict()).collect() };
    let (weeks, days) = (items("weeks"), items("days"));
    let d = spans(c, &weeks, &days)?;
    let usd = |l: &[Dict]| -> Vec<V> { l.iter().map(|x| cents0(x, "usd")).collect() };
    let s = c.dict("summary").unwrap_or_default();
    d.update(&figures(usd(&weeks), usd(&days), &s));
    let tokens = |l: &[Dict]| hit_tokens(l.iter().filter_map(|x| x.dict("tokens")));
    d.set("hit_tokens", vec![tokens(&weeks), tokens(&days)]);
    if let Some(sync) = c.dict("sync") {
        let state = text(&sync, "state", 24);
        if !state.is_empty() && state != "ok" {
            d.set("sync", state);
        }
        let missing: Vec<Dict> =
            sync.list("missing").map(|l| l.items()).unwrap_or_default().iter().filter_map(|x| x.as_dict()).collect();
        if !missing.is_empty() {
            d.set("missing", missing.len());
            d.set("missing_names", missing.iter().take(COST_MISSING).map(|x| V::from(text(x, "name", 48))).collect::<Vec<V>>());
        }
    }
    if matches!(fit, CostFit::Brief | CostFit::Off) {
        return Some(d);
    }
    let tokens = matches!(fit, CostFit::Full | CostFit::NoDeviceTokens);
    if tokens {
        let each = |l: &[Dict]| -> Vec<V> { l.iter().map(|x| tokens_of(x.dict("tokens"))).collect() };
        d.set("tk", vec![V::from(each(&weeks)), V::from(each(&days))]);
    }
    let per = |l: &[Dict], k: &str| -> Vec<V> { l.iter().map(|x| count0(x, k)).collect() };
    d.set("req", vec![V::from(per(&weeks, "requests")), V::from(per(&days, "requests"))]);
    let unpriced = [per(&weeks, "unpriced_requests"), per(&days, "unpriced_requests")];
    if unpriced.iter().flatten().any(|v| v.as_int().is_some_and(|n| n > 0)) {
        d.set("unpriced", unpriced.into_iter().map(V::from).collect::<Vec<V>>());
    }
    let names: Vec<V> = c
        .list("unpriced_models")
        .map(|l| l.items())
        .unwrap_or_default()
        .iter()
        .filter_map(|v| v.as_str().map(|s| far::clean(s, 48)))
        .filter(|s| !s.is_empty())
        .take(COST_UNPRICED)
        .map(V::from)
        .collect();
    if !names.is_empty() {
        d.set("unpriced_models", names);
        d.set("unpriced_n", count0(&s, "unpriced_requests"));
    }
    let row_tokens = if tokens { RowTokens::All } else { RowTokens::Hit };
    d.set("models", items("models").iter().take(COST_MODELS).map(|m| model_row(m, row_tokens)).collect::<Vec<V>>());
    // 设备那几行：只在全带时带 token（不带时和 3.9.1 及以前的 cca 给的一样长）
    let dev_tokens = if fit == CostFit::Full { RowTokens::All } else { RowTokens::No };
    let used: Vec<Dict> = items("devices").into_iter().filter(|x| flag(x, "used")).collect();
    if !used.is_empty() {
        // 只有一台用过它时那一台就是整个账号：只给编号（手机看那台设备时用整个账号的）
        let detail = used.len() >= 2;
        let rows: Vec<V> = used
            .iter()
            .take(COST_DEVICES)
            .map(|x| {
                let ps = x.dict("summary").unwrap_or_default();
                let more = if detail {
                    let f = figures(cents_list(x, "weeks_usd"), cents_list(x, "days_usd"), &ps);
                    let models: Vec<V> = x
                        .list("models")
                        .map(|l| l.items())
                        .unwrap_or_default()
                        .iter()
                        .filter_map(|m| m.as_dict())
                        .take(COST_MODELS)
                        .map(|m| model_row(&m, dev_tokens))
                        .collect();
                    f.set("models", models);
                    f
                } else {
                    Dict::new()
                };
                if let Some(id) = x.str("id").filter(|s| !s.is_empty()) {
                    more.set("k", dev_tag(&id));
                }
                V::from(vec![
                    V::from(text(x, "name", 48)),
                    V::Int(flag(x, "me") as i64),
                    cents0(&ps, "weeks_usd"),
                    cents0(&ps, "days_usd"),
                    V::Int(flag(x, "stale") as i64),
                    epoch(x, "synced_epoch"),
                    V::Dict(more),
                ])
            })
            .collect();
        d.set("devices", rows);
    }
    Some(d)
}

/// 这台电脑的折合金额里手机要的那几样（PROTOCOL 2.2 的 `cost_total`）：base 照原样放进明文，「无法识别账号」、不在账号表里的账号
/// 照 CostFit 先算好几档（doc_for 照放多少挑一档）。这几样是整台电脑的：经几个 Team 配对的手机每个配对都收到一份，手机照 `me` 认成
/// 一台、只认一份（Pages.machineHosts）
struct CostMeta {
    /// 价格表的日期、上次统计的时间（还在做第一次统计时 `scanning`）、这台设备近 30 天认不出是哪个账号的（美分，`unattributed`：只算
    /// 这台设备自己的，几台电脑的加起来不会重复）、这台电脑在设备列表里的编号（`me`：手机看一台设备时照它认出「无法识别账号」、
    /// 不在账号表里的账号那几行是哪台的，也照它认出别的电脑列着的账号里哪一份是这台同步上去的）
    base: Dict,
    /// 这台电脑自己认不出账号的用量（`orphan`，orphan_of）：Full、NoDeviceTokens、NoTokens、Brief 各一份
    orphan: Option<[Dict; 4]>,
    /// 不在账号表里的账号（`removed`，removed_doc），一种工具一项
    removed: Vec<RemovedCost>,
}

/// 不在账号表里、cca 管过的账号（删掉了的、收起来的）的用量（`cost_total.removed` 的一项）：一种工具的
struct RemovedCost {
    tool: String,
    /// 一共几个账号（这台设备用过的；按账号分开的只有别的设备的那几个不算）
    accounts: usize,
    /// 这台设备的那几份并成一份（removed_of：Full…Brief 各一份）；这台设备一个都没用过时是 None
    whole: Option<[Dict; 4]>,
    /// 按账号分开的（`each`，gui_snapshot_for_phone 才有）
    each: Vec<RemovedEach>,
}

/// 不在账号表里的一个账号（3.9.12 以前的 cca 还给记不出邮箱的那几个身份并成的一个）：这台设备的那一份、别的设备的各一份
struct RemovedEach {
    /// 邮箱（第三方 API 账号是 cca 给的 `who`：api.<账号目录名>，4.0.25 起）：算账号摘要用；记不出邮箱的是 None
    email: Option<String>,
    /// 算账号摘要用的盐：这个账号经哪个 Team 同步过（cca 给的 `hub`）就用那个 Team 的（和列着它的电脑算的一样，不管经哪个配对给手机）；
    /// 没经 Team 同步过、这台电脑已经不在那个 Team 里时是 None（用这个配对的 Team 的）
    salt: Option<String>,
    /// 几个账号
    accounts: usize,
    /// 这台设备的那一份（四档）；只有别的设备用过时是 None
    mine: Option<[Dict; 4]>,
    /// 别的设备的（以前经 Team 同步过的账号才有）：(设备的编号 dev_tag、名字、很久没同步了、那台设备的那一份的四档)
    others: Vec<(String, String, bool, [Dict; 4])>,
}

/// 折合金额那几档在 CostMeta 里先算好的那几份里排第几（Off 不放）
fn level(fit: CostFit) -> usize {
    match fit {
        CostFit::Full => 0,
        CostFit::NoDeviceTokens => 1,
        CostFit::NoTokens => 2,
        CostFit::Brief | CostFit::Off => 3,
    }
}

/// 折合金额关着、没有官方账号（`cost_total` 是 null）时是 None
fn cost_meta(snap: &Dict) -> Option<CostMeta> {
    cost_meta_with(snap, &|tid| TeamTag::new(tid).and_then(|t| far::team_salt(HubKind::Team(t))))
}

/// 同 cost_meta，salt_of 是 Team 的编号 → 那个 Team 的盐（测试换成自己的）
fn cost_meta_with(snap: &Dict, salt_of: &dyn Fn(&str) -> Option<String>) -> Option<CostMeta> {
    let t = snap.dict("cost_total")?;
    let scan = t.dict("scan").unwrap_or_default();
    let d = dict! { "prices_date" => text(&t, "prices_date", 16), "updated" => epoch(&scan, "updated_epoch") };
    if scan.str("state").as_deref() == Some("scanning") {
        d.set("scanning", true);
    }
    if let Some(V::Int(n)) = t.dict("unattributed").map(|u| cents(&u, "days_usd")) {
        if n > 0 {
            d.set("unattributed", n);
        }
    }
    // cost_total.devices 的第一项总是这台设备（PROTOCOL 2.2）
    let me = t.list("devices").map(|l| l.items()).unwrap_or_default().iter().filter_map(|x| x.as_dict()).find(|x| flag(x, "me"));
    if let Some(id) = me.and_then(|x| x.str("id")).filter(|s| !s.is_empty()) {
        d.set("me", dev_tag(&id));
    }
    let orphan = t.dict("unattributed").and_then(|u| u.dict("cost")).and_then(|c| {
        Some([
            orphan_of(&c, CostFit::Full)?,
            orphan_of(&c, CostFit::NoDeviceTokens)?,
            orphan_of(&c, CostFit::NoTokens)?,
            orphan_of(&c, CostFit::Brief)?,
        ])
    });
    let removed = t
        .list("removed")
        .map(|l| l.items())
        .unwrap_or_default()
        .iter()
        .filter_map(|x| x.as_dict())
        .filter_map(|r| removed_cost(&r, salt_of))
        .collect();
    Some(CostMeta { base: d, orphan, removed })
}

/// 这台电脑自己认不出是哪个账号的用量（`cost_total.unattributed.cost` 的 devices 里这台的那一项，PROTOCOL 2.2）：和账号的 cost 一样的样子
/// （spans、figures；按日历周切），加上这台设备在设备列表里的名字（`name`）、读缓存的和输入的 token（`hit_tokens`：这台的按模型的
/// 那几行加起来，手机把它和账号的一起算合计的缓存命中率）；fit 不是 Brief 时另带这台的按模型的（`models`：前 COST_MODELS 个，
/// model_row，token 带几样和账号的一样）。手机的「无法识别账号」那一组一台电脑一行，不算进合计（3.9.13 起；3.9.8～3.9.12 的手机算进了）；别的设备的不放（那是经
/// Team 同步来的，几个 Team 的都在一起：只放这台自己的，这个配对的手机不会看到别的 Team 的设备）。这台没有这种用量时是 None
fn orphan_of(c: &Dict, fit: CostFit) -> Option<Dict> {
    let items =
        |k: &str| -> Vec<Dict> { c.list(k).map(|l| l.items()).unwrap_or_default().iter().filter_map(|x| x.as_dict()).collect() };
    let me = items("devices").into_iter().find(|x| flag(x, "me"))?;
    let d = spans(c, &items("weeks"), &items("days"))?;
    d.update(&figures(cents_list(&me, "weeks_usd"), cents_list(&me, "days_usd"), &me.dict("summary").unwrap_or_default()));
    d.set("name", text(&me, "name", 48));
    let models: Vec<Dict> = me.list("models").map(|l| l.items()).unwrap_or_default().iter().filter_map(|m| m.as_dict()).collect();
    let range = |k: &str| hit_tokens(models.iter().filter_map(|m| m.dict(k)).filter_map(|r| r.dict("tokens")));
    d.set("hit_tokens", vec![range("weeks"), range("days")]);
    if !matches!(fit, CostFit::Brief | CostFit::Off) {
        let row_tokens = if matches!(fit, CostFit::Full | CostFit::NoDeviceTokens) { RowTokens::All } else { RowTokens::Hit };
        d.set("models", models.iter().take(COST_MODELS).map(|m| model_row(m, row_tokens)).collect::<Vec<V>>());
    }
    Some(d)
}

/// `cost_total.removed` 的一项读成 RemovedCost：这台设备的那一份是 `mine`（gui_snapshot_for_phone 给的；没有这一项的是以前的样子，
/// `cost` 就是这台设备的），按账号分开的 `each[].cost` 是这台设备的、`each[].others` 是别的设备的、`each[].hub` 是经哪个 Team 同步过
/// （salt_of 换成那个 Team 的盐）。没有按周、按天的（cost_of 是 None）、认不出的不要；哪一份都没有时是 None
fn removed_cost(r: &Dict, salt_of: &dyn Fn(&str) -> Option<String>) -> Option<RemovedCost> {
    let tool = r.str("tool").map(|t| t.to_string()).filter(|t| !t.is_empty())?;
    let whole = if r.has("mine") { r.dict("mine") } else { r.dict("cost") }.and_then(|c| removed_of(&c));
    let n = |d: &Dict| d.get("accounts").and_then(|v| v.as_int()).filter(|n| *n > 0).map_or(1, |n| n as usize);
    let each: Vec<RemovedEach> = r
        .list("each")
        .map(|l| l.items())
        .unwrap_or_default()
        .iter()
        .filter_map(|p| {
            let p = p.as_dict()?;
            let email = p
                .str("email")
                .or_else(|| p.str("who").filter(|w| w.starts_with(API_WHO)))
                .map(|e| e.to_string())
                .filter(|e| !e.is_empty());
            let others: Vec<(String, String, bool, [Dict; 4])> = p
                .list("others")
                .map(|l| l.items())
                .unwrap_or_default()
                .iter()
                .filter_map(|o| {
                    let o = o.as_dict()?;
                    let id = o.str("id").filter(|s| !s.is_empty())?;
                    Some((dev_tag(&id), text(&o, "name", 48), flag(&o, "stale"), removed_of(&o.dict("cost")?)?))
                })
                .take(COST_DEVICES)
                .collect();
            let mine = p.dict("cost").and_then(|c| removed_of(&c));
            let salt = p.str("hub").and_then(|h| salt_of(&h));
            (mine.is_some() || !others.is_empty()).then(|| RemovedEach { email, salt, accounts: n(&p), mine, others })
        })
        .collect();
    if whole.is_none() && each.is_empty() {
        return None;
    }
    // 这台设备用过的账号（按账号分开的里有它的那一份的；以前的样子没有 each，照 accounts）
    let accounts =
        if each.is_empty() { n(r) } else { each.iter().filter(|p| p.mine.is_some()).map(|p| p.accounts).sum::<usize>().max(1) };
    Some(RemovedCost { tool, accounts, whole, each })
}

/// 不在账号表里的账号的一份写成手机要的（cost_of 的四档）：只有一台设备的，不带按设备的、同步的状态（`devices`、`sync`、`missing`）
fn removed_of(c: &Dict) -> Option<[Dict; 4]> {
    let one = |fit: CostFit| {
        cost_of(c, fit).inspect(|d| {
            for k in ["devices", "sync", "missing", "missing_names"] {
                d.pop(k);
            }
        })
    };
    Some([one(CostFit::Full)?, one(CostFit::NoDeviceTokens)?, one(CostFit::NoTokens)?, one(CostFit::Brief)?])
}

/// 一种工具认得出邮箱的不在账号表里的账号最多按账号分开放几个（再多就并成一项：短，手机也不去重）
const COST_REMOVED: usize = 6;

/// 不在账号表里的账号放进一个配对的那一份（`cost.removed`，3.9.8 起，docs/dev/remote.md「手机上的账号」）：
/// `[{"tool": 工具, "n": 几个账号, "aid": 账号摘要, "cost": cost_of 那样的（没有 devices、sync、missing）, "others": [...]}]`。
/// 有这个 Team 的盐、这种工具认得出邮箱的不超过 COST_REMOVED 个时按账号分开：认得出邮箱的一个一项、带 `aid`（和账号的 aid 一样算：
/// 手机照它去重——别的电脑列着这个账号、那一行的设备里有这台时，这台的这一份已经在那一行里了，不再加；3.9.13 起经 Team 同步过的账号用
/// 那个 Team 的盐算，和列着它的电脑经那个 Team 的配对给的一样，几个配对给的也一样），记不出邮箱的并成一项；`cost` 只是
/// 这台电脑的那一份（这台没用过的没有：以前的手机不认没有 `cost` 的，不会多算），以前经 Team 同步过的账号另带别的设备的 `others`：
/// `[{"k": 设备的编号, "name", "stale": true（很久没同步了才有）, "cost": 那台设备的那一份}]`（手机照账号摘要和设备去重：那台设备也配对着、
/// 别的电脑列着这个账号而那一行里有它、几台电脑都放了它时只算一次；Brief 时不放：账号那几行也没带按设备的，去不了重）。
/// 不然一种工具并成一项（不带 aid、只有这台电脑的）
fn removed_doc(list: &[RemovedCost], salt: Option<&str>, fit: CostFit) -> List {
    let out = List::new();
    let i = level(fit);
    for r in list {
        let known = r.each.iter().filter(|p| p.email.is_some()).count();
        match salt {
            Some(salt) if !r.each.is_empty() && known <= COST_REMOVED => {
                for p in &r.each {
                    let e = dict! { "tool" => r.tool.as_str(), "n" => p.accounts };
                    if let Some(c) = &p.mine {
                        e.set("cost", c[i].clone());
                    }
                    let salt = p.salt.as_deref().unwrap_or(salt);
                    if let Some(aid) = p.email.as_deref().and_then(|x| presence_aid(salt, &r.tool, x).ok()) {
                        e.set("aid", aid);
                        if !matches!(fit, CostFit::Brief | CostFit::Off) && !p.others.is_empty() {
                            let others: Vec<V> = p
                                .others
                                .iter()
                                .map(|(k, name, stale, c)| {
                                    let o = dict! { "k" => k.as_str(), "name" => name.as_str(), "cost" => c[i].clone() };
                                    if *stale {
                                        o.set("stale", true);
                                    }
                                    V::Dict(o)
                                })
                                .collect();
                            e.set("others", others);
                        }
                    }
                    if e.has("cost") || e.has("others") {
                        out.push(e);
                    }
                }
            }
            _ => {
                if let Some(w) = &r.whole {
                    out.push(dict! { "tool" => r.tool.as_str(), "n" => r.accounts, "cost" => w[i].clone() });
                }
            }
        }
    }
    out
}

/// 怎么续接一个会话（_gui state 里会话的 `resume`，PROTOCOL 2.2）：工具、会话 id、用哪个账号（账号表里的键；None：要先选一个）
struct Again {
    tool: String,
    id: String,
    key: Option<String>,
}

impl Again {
    /// 不能续接的（评审自己的对话、记录没了的）是 None
    fn of(r: &Dict, tool: &str, id: &str) -> Option<Again> {
        let how = r.dict("resume")?;
        Some(Again { tool: tool.to_string(), id: r.str(id)?.to_string(), key: how.str("account").map(|k| k.to_string()) })
    }

    /// 给手机的那一项：[会话的编号, 用哪个账号（编号）]；账号这个配对看不到的（别的 Team 的）和没有了的一样，只有前一项：手机上先选一个
    fn row(&self, p: &[u8], accts: &[&Acct]) -> V {
        let own = self.key.as_ref().and_then(|k| accts.iter().find(|a| a.tool == self.tool && a.key == *k));
        let mut row = vec![V::from(session_tag(p, &self.tool, &self.id))];
        row.extend(own.map(|a| V::from(a.tag(p))));
        V::from(row)
    }
}

/// 手机的「会话用量」的一项（_gui state 的 cost_sessions，PROTOCOL 2.2：只在这台电脑上统计，不经 Team 同步，只经配对给手机）
struct Sess {
    tool: String,
    /// 用过的账号（账号表里的键，金额多的在前；不在账号表里的、认不出的不算）
    keys: Vec<String>,
    /// 放进手机那一份的 [工具, 账号编号（按配对算，sessions_doc 填）, 目录（主目录写成 ~）, 第一条回复的时间, 最后一条的, 美分, 请求数,
    /// token [输入, 输出, 缓存读, 缓存写], 金额前面的记号（sess_mark）, 其中补上的美分, 没算钱的请求数, 模型（sess_models）,
    /// 内容简介, 并行评审（sess_review）, 续接（Again，sessions_doc 填）]；后三项没有的是 null，放进去的时候末尾的 null 去掉
    row: Vec<V>,
    again: Option<Again>,
    /// 是评审自己的对话：评的那个会话用的 Claude 账号（账号表里的键）。这个配对看不到这个账号的，不说它评的是什么
    of: Option<String>,
}

/// _gui state 里 list（cost_sessions、cost_sessions_by_usd）近 SESS_PHONE_DAYS 天的会话，照给的先后
fn sessions_in(snap: &Dict, list: &str, now: f64) -> Vec<Dict> {
    let lo = now - SESS_PHONE_DAYS;
    let rows = snap.list(list).map(|l| l.items()).unwrap_or_default();
    rows.iter().filter_map(|r| r.as_dict()).filter(|r| number(r, "last_epoch").is_some_and(|z| z >= lo)).collect()
}

/// 这台电脑近 SESS_PHONE_DAYS 天的会话（cost_sessions 已经是最后一条回复新的在前）；折合金额关着时没有
fn sessions_of(snap: &Dict, now: f64) -> Vec<Sess> {
    let who = reviewed_by(snap);
    sessions_in(snap, "cost_sessions", now).iter().map(|r| sess_of(r, &who)).collect()
}

/// 评审过的会话（_gui state 的 reviews）：会话 id → 它用的 Claude 账号（账号表里的键；不在账号表里了是 None）
type Reviewed = HashMap<String, Option<String>>;

fn reviewed_by(snap: &Dict) -> Reviewed {
    let l = snap.list("reviews").map(|l| l.items()).unwrap_or_default();
    let of = |d: Dict| Some((d.str("session")?.to_string(), d.str("account").map(|k| k.to_string())));
    l.iter().filter_map(|v| v.as_dict().and_then(of)).collect()
}

/// 手机的「会话用量」按金额看的那一份的底子：近 SESS_PHONE_DAYS 天的会话，金额多的在前（一样多时最后使用的在前，再照会话 id）。
/// 从 _gui state 的两份里挑（cost_sessions_by_usd 是近 30 天每种工具金额最多的 100 个，cost_sessions 是最后使用的 100 个）：
/// 只看 14 天、只给这个配对看得到的（sessions_doc）以后，两份并在一起一般够挑出每种工具金额最多的 SESS_PHONE 个；折合金额关着时没有
fn sessions_by_usd_of(snap: &Dict, now: f64) -> Vec<Sess> {
    let key = |r: &Dict| format!("{}:{}", r.str("tool").as_deref().unwrap_or(""), r.str("id").as_deref().unwrap_or(""));
    let mut seen = std::collections::HashSet::new();
    let mut rows: Vec<Dict> = sessions_in(snap, "cost_sessions_by_usd", now)
        .into_iter()
        .chain(sessions_in(snap, "cost_sessions", now))
        .filter(|r| seen.insert(key(r)))
        .collect();
    let n = |r: &Dict, k: &str| number(r, k).unwrap_or(0.0);
    rows.sort_by(|a, b| {
        n(b, "usd")
            .total_cmp(&n(a, "usd"))
            .then(n(b, "last_epoch").total_cmp(&n(a, "last_epoch")))
            .then_with(|| key(a).cmp(&key(b)))
    });
    let who = reviewed_by(snap);
    rows.iter().map(|r| sess_of(r, &who)).collect()
}

/// _gui state 的会话的一项 → 手机那一份的一行（Sess）
fn sess_of(r: &Dict, who: &Reviewed) -> Sess {
    let keys = r
        .list("accounts")
        .map(|l| l.items())
        .unwrap_or_default()
        .iter()
        .filter_map(|a| a.as_dict()?.str("account").map(|k| k.to_string()))
        .collect();
    let dir = r.str("cwd").map_or(V::None, |c| V::from(far::clean(&home_tilde(&c), 256)));
    let (review, of) = sess_review(r, who);
    let row = vec![
        V::from(text(r, "tool", 16)),
        V::None,
        dir,
        epoch(r, "first_epoch"),
        epoch(r, "last_epoch"),
        cents0(r, "usd"),
        count(r, "requests"),
        tokens_of(r.dict("tokens")),
        V::Int(sess_mark(r)),
        cents0(r, "gap_usd"),
        count0(r, "unpriced_requests"),
        sess_models(r),
        topic_phone(r),
        review,
    ];
    let tool = text(r, "tool", 16);
    Sess { again: Again::of(r, &tool, "id"), tool, keys, row, of }
}

/// 内容简介，太长的截短；没有是 ""
fn topic_text(r: &Dict) -> String {
    let t = text(r, "topic", super::local::TOPIC_MAX);
    match t.char_indices().nth(TOPIC_PHONE) {
        None => t,
        Some(_) => t.chars().take(TOPIC_PHONE - 1).chain(['…']).collect(),
    }
}

/// 同上，没有是 null
fn topic_phone(r: &Dict) -> V {
    match topic_text(r) {
        t if t.is_empty() => V::None,
        t => V::from(t),
    }
}

/// 会话和并行评审的关系：评审过的 Claude Code 会话是 [评了几次, 几次有问题, 最后一次的结果（outcome_of）]；评审自己的对话是它评的那个会话的
/// 内容简介（不知道是 ""）和那个会话的账号（Sess 的 of）；别的是 null
fn sess_review(r: &Dict, who: &Reviewed) -> (V, Option<String>) {
    if let Some(d) = r.dict("reviewed") {
        return (V::from(vec![count0(&d, "count"), count0(&d, "found"), outcome_of(&d, "last")]), None);
    }
    let Some(d) = r.dict("review_of") else { return (V::None, None) };
    match d.str("session").and_then(|s| who.get(&*s)) {
        Some(key) => (V::from(topic_text(&d)), key.clone()),
        None => (V::from(""), None), // 不在导图里了：说不准是哪个账号的会话
    }
}

/// 一次评审的结果写成一个字母：o 没问题、f 有问题、s 只有待核实的、x 没评成；不认识的是 ""
fn outcome_of(d: &Dict, k: &str) -> V {
    V::from(match d.str(k).as_deref() {
        Some("ok") => "o",
        Some("found") => "f",
        Some("suspect") => "s",
        Some("failed") => "x",
        _ => "",
    })
}

/// 手机的评审导图的一个会话（_gui state 的 reviews 的一项，PROTOCOL 2.2）
struct Rev {
    /// 哪种工具的会话（旧的记录没写：Claude Code 的）、会话用的账号（账号表里的键）；不在账号表里了是 None
    tool: String,
    key: Option<String>,
    /// [账号编号, 名字, 内容简介, 目录（主目录写成 ~）, 最后一次评审的时间, 评审们, 工具, 续接（Again）]：头两项、后两项 reviews_doc 填，评审们在
    /// by 里；工具只有不是 Claude Code 的会话才写，续接只给能续接的手机（末尾没有的不写）
    row: Vec<V>,
    by: Vec<RevBy>,
    again: Option<Again>,
}

/// 请过的一个评审
struct RevBy {
    tool: String,
    key: Option<String>,
    /// [工具, 账号编号, 名字, 模型, 思考强度, 快速模式 1|0, 评了几次, 几次有问题, [[时间, 结果（outcome_of）, 确凿的几条, 待核实的几条]…]]
    row: Vec<V>,
}

/// 这台电脑近 SESS_PHONE_DAYS 天评审过的会话，最后评的在前
fn reviews_of(snap: &Dict, now: f64) -> Vec<Rev> {
    let lo = now - SESS_PHONE_DAYS;
    let key = |d: &Dict| d.str("account").map(|k| k.to_string());
    let last = |l: Vec<Dict>, n: usize| -> Vec<Dict> { l[l.len().saturating_sub(n)..].to_vec() };
    let round =
        |r: &Dict| V::from(vec![epoch(r, "at_epoch"), outcome_of(r, "result"), count0(r, "confirmed"), count0(r, "suspects")]);
    let by = |b: &Dict| RevBy {
        tool: text(b, "tool", 16),
        key: key(b),
        row: vec![
            V::from(text(b, "tool", 16)),
            V::None,
            V::from(text(b, "name", 64)),
            V::from(text(b, "model", 48)),
            V::from(text(b, "effort", 16)),
            V::Int(i64::from(flag(b, "fast"))),
            count0(b, "count"),
            count0(b, "found"),
            V::from(last(dicts(b, "rounds"), REVIEWS_PHONE_ROUNDS).iter().map(round).collect::<Vec<V>>()),
        ],
    };
    dicts(snap, "reviews")
        .iter()
        .filter(|r| number(r, "at_epoch").is_some_and(|z| z >= lo))
        .map(|r| (r, Some(text(r, "tool", 16)).filter(|t| !t.is_empty()).unwrap_or_else(|| "claude".to_string())))
        .map(|(r, tool)| Rev {
            again: Again::of(r, &tool, "session"),
            tool,
            key: key(r),
            row: vec![
                V::None,
                V::from(text(r, "name", 64)),
                topic_phone(r),
                r.str("cwd").map_or(V::None, |c| V::from(far::clean(&home_tilde(&c), 256))),
                epoch(r, "at_epoch"),
            ],
            by: last(dicts(r, "by"), REVIEWS_PHONE_TALKS).iter().map(by).collect(),
        })
        .collect()
}

/// 这个配对看得到的（手机那一份里的 `reviews`，手机的「评审导图」）：会话用的账号（三种工具的）走这台服务器的，和账号不在账号表里了的。账号在
/// 这一份里的只给编号（名字手机照编号找），不在账号表里了的只给那时的名字，别的 Team 的评审账号两样都是 null
fn reviews_doc(p: &[u8], accts: &[&Acct], all: &[Rev], resume: bool) -> List {
    let who = |tool: &str, key: &Option<String>, row: &mut [V]| -> bool {
        let Some(k) = key else { return true };
        let id = accts.iter().find(|a| a.tool == tool && a.key == *k).map(|a| a.tag(p));
        (row[0], row[1]) = (id.clone().map_or(V::None, V::from), V::None);
        id.is_some()
    };
    let out = List::new();
    for r in all {
        let mut row = r.row.clone();
        if !who(&r.tool, &r.key, &mut row) {
            continue;
        }
        let by = r.by.iter().map(|b| {
            let mut row = b.row.clone();
            who(&b.tool, &b.key, &mut row[1..3]);
            V::from(row)
        });
        row.push(V::from(by.collect::<Vec<V>>()));
        let again = r.again.as_ref().filter(|_| resume).map(|a| a.row(p, accts));
        if r.tool != "claude" {
            row.push(V::from(r.tool.as_str()));
        } else if again.is_some() {
            row.push(V::None);
        }
        row.extend(again);
        out.push(V::from(row));
        if out.len() >= REVIEWS_PHONE {
            break;
        }
    }
    out
}

/// 一个会话的金额前面写什么（Mac App 的 CostSession.allUnpriced、estimated）：2 是请求都用的没有公开价格的模型（写「没有公开价格」），
/// 1 是有按同系列的标价估算的新模型（前面加「≈」），0 是都照标价算的
fn sess_mark(r: &Dict) -> i64 {
    let unpriced = |d: &Dict| {
        let n = |k: &str| number(d, k).unwrap_or(0.0);
        n("usd") == 0.0 && n("requests") > 0.0 && n("unpriced_requests") >= n("requests")
    };
    if unpriced(r) {
        return 2;
    }
    let models = r.list("models").map(|l| l.items()).unwrap_or_default();
    i64::from(models.iter().filter_map(|m| m.as_dict()).any(|m| m.str("priced_as").is_some() && !unpriced(&m)))
}

/// 一个会话金额最多的几个模型（cost_sessions 的 models；Mac App 展开以后的「模型」）：[模型名（会话记录里没写的是 ""）, 美分, 请求数,
/// 没算钱的请求数, 按谁的价格估算（价格表里有的是 null）]
fn sess_models(r: &Dict) -> V {
    let models = r.list("models").map(|l| l.items()).unwrap_or_default();
    let rows: Vec<V> = models
        .iter()
        .filter_map(|m| m.as_dict())
        .take(SESS_PHONE_MODELS)
        .map(|m| {
            let base = text(&m, "priced_as", 48);
            V::from(vec![
                V::from(text(&m, "model", 48)),
                cents0(&m, "usd"),
                count0(&m, "requests"),
                count0(&m, "unpriced_requests"),
                if base.is_empty() { V::None } else { V::from(base) },
            ])
        })
        .collect();
    V::from(rows)
}

/// 这个配对看得到的会话（手机那一份里的 `cost.sessions`、`cost.sessions_by_usd`，手机的「会话用量」按时间、按金额）：用过走这台服务器的
/// 账号（accts）的，账号编号是头一个这样的账号的；没用过账号表里的账号的（认不出是谁的、不经 cca 直接登录的）也给，账号编号是 null
/// （同 orphan：这台电脑自己的）；只用过别的 Team 的账号的不给。每种工具最多 SESS_PHONE 个（照给的先后：sessions_of 的最后一条回复
/// 新的在前，sessions_by_usd_of 的金额多的在前）。resume：这台手机能续接会话（带上 Again）
fn sessions_doc(p: &[u8], accts: &[&Acct], all: &[Sess], resume: bool) -> List {
    let out = List::new();
    let mut per: HashMap<&str, usize> = HashMap::new();
    for s in all {
        let id = s.keys.iter().find_map(|k| accts.iter().find(|a| a.tool == s.tool && a.key == *k)).map(|a| a.tag(p));
        if id.is_none() && !s.keys.is_empty() {
            continue;
        }
        let n = per.entry(s.tool.as_str()).or_default();
        if *n >= SESS_PHONE {
            continue;
        }
        *n += 1;
        let mut row = s.row.clone();
        row[1] = id.map_or(V::None, V::from);
        if s.of.as_ref().is_some_and(|k| !accts.iter().any(|a| a.tool == "claude" && a.key == *k)) {
            row[SESS_REVIEW] = V::from("");
        }
        row.push(s.again.as_ref().filter(|_| resume).map_or(V::None, |a| a.row(p, accts)));
        while row.last().is_some_and(|v| v.is_none()) {
            row.pop();
        }
        out.push(V::from(row));
    }
    out
}

/// 这个配对所在的 Team（PROTOCOL 4.14 的 `config.teams` 里编号对得上的那一项）里手机的「共享与同步」页要的：名字、这台设备的角色
/// （`role`：admin、member；`coadmin`：别的管理员授予的）、同步的状态（`state`；没同步成时 cca 给的原因 `error`；`seq`：配置同步到第几版，
/// 0 是还没同步过）、这台设备在里面叫什么（`device`）、分给它几个账号、服务器的地址（`host`）、什么时候加入的（`joined`），服务器要更新时
/// 为什么（`update`）、激活了浏览器服务时是哪一档、用了几个（`plan`：`{id, label, tier, used, max, exp, expired?}`，4.1.0 起）、
/// 这台服务器的入口（`entries`：`主机:端口`，可以是空的；这个 Team 用不了入口时没有这一项）和这台电脑现在经哪个入口连它（`via`；
/// 直接连的没有）——手机就是经这台服务器接入的：它连不上服务器自己的地址时照这一份经入口走（docs/dev/team.md「入口」）。
/// 只给这一个 Team 的：和账号一样分 Team（别的 Team 经别的服务器）
fn team_of(snap: &Dict, hub: HubKind) -> Option<Dict> {
    let id = hub.team();
    let teams = snap.dict("config")?.list("teams")?;
    let t = teams.items().iter().filter_map(|t| t.as_dict()).find(|t| t.str("id").as_deref() == Some(id.as_str()))?;
    let d = dict! {
        "name" => text(&t, "name", 64), "role" => text(&t, "role", 16), "state" => text(&t, "state", 16), "seq" => count(&t, "seq"),
        "accounts" => count(&t, "accounts"), "device" => text(&t, "device", 64), "host" => text(&t, "host", 128),
    };
    if flag(&t, "coadmin") {
        d.set("coadmin", true);
    }
    let error = text(&t, "error", 160);
    if !error.is_empty() {
        d.set("error", error);
    }
    if let V::Int(j) = epoch(&t, "joined_epoch") {
        d.set("joined", j);
    }
    if let Some(u) = t.dict("server_update") {
        d.set("update", text(&u, "why", 160));
    }
    if let Some(p) = t.dict("browser_plan").filter(|p| flag(p, "activated")) {
        let plan = dict! {
            "id" => text(&p, "plan", 16), "label" => text(&p, "label", 24), "tier" => text(&p, "tier", 16),
            "used" => count(&p, "used_profiles"), "max" => count(&p, "max_profiles"),
        };
        if let V::Int(exp) = epoch(&p, "expires_epoch") {
            plan.set("exp", exp);
        }
        if flag(&p, "expired") {
            plan.set("expired", true);
        }
        // 到期以后接着用的那一档叫什么（换成更大的一档时原来剩下的、先买好的）
        if let Some(next) = p.list("later").and_then(|l| l.items().first().and_then(|x| x.as_dict())) {
            plan.set("then", text(&next, "label", 24));
        }
        d.set("plan", plan);
    }
    if let Some(l) = t.list("entries") {
        let mut entries: Vec<String> = Vec::new();
        for e in l.items().iter().filter_map(|e| e.as_str().map(|e| far::clean(e, ENTRY_TEXT))) {
            if entries.len() < ALT_MAX && !e.is_empty() && !entries.contains(&e) {
                entries.push(e);
            }
        }
        let via = text(&t, "via", ENTRY_TEXT);
        if !via.is_empty() && entries.contains(&via) {
            d.set("via", via);
        }
        d.set("entries", entries.iter().map(|e| V::from(e.as_str())).collect::<Vec<V>>());
    }
    Some(d)
}

/// 给手机的入口的地址（`主机:端口`）最多这么长
const ENTRY_TEXT: usize = 80;

/// 给手机的代理中转里要经它连的节点最多写几个名字（一共几个另给 `count`）
const RELAY_NODES: usize = 3;

/// 这个配对所在的 Team 的代理中转（快照的 `config.relay`，PROTOCOL 2.2；docs/dev/relay.md）：用得着的每一边一项——`w`：router（路由器上的）| local
/// （内置代理的）；`relays`：有哪些中转，各自的代号 `id`（id_of：远程管理用它说是哪个）、名字 `name`，走 Cloudflare 的另有 `cf`、`ips`
/// （几个优选 IP），定过的有 `at`（什么时候）、测速挑的有 `test`；`use`：用的是哪个（代号，`direct` 是网络直连）；`nodes`：要经它连的节点
/// （前几个的名字，一共几个是 `count`）；`wait`：改过、还没同步到路由器上。和别的 Team 共用、现在经别的 Team 的中转连的节点另给：`away`（前几个的名字）、
/// `away_count`、`away_by`（经哪个 Team 的：只给能远程管理的手机，relay_plain）。优选 IP 是服务器的地址，不给。没有 Team 定中转时没有这一项
fn relay_of(snap: &Dict, hub: HubKind) -> Option<List> {
    let (tid, all) = (hub.team(), snap.dict("config")?.dict("relay")?);
    let out = List::new();
    for w in [Place::Router, Place::Local] {
        let teams = all.list(w.key()).map(|l| l.items()).unwrap_or_default();
        let Some(t) = teams.iter().filter_map(|t| t.as_dict()).find(|t| t.str("team").as_deref() == Some(tid.as_str())) else {
            continue;
        };
        let relays = List::new();
        let mut used = None;
        for r in t.list("relays").map(|l| l.items()).unwrap_or_default().iter().filter_map(|r| r.as_dict()) {
            let Some(name) = r.str("name") else { continue };
            let id = id_of(&tid, &name);
            if t.str("use") == Some(name) {
                used = Some(id.clone());
            }
            let d = dict! { "id" => id, "name" => text(&r, "name", 64) };
            if r.str("kind").as_deref() == Some("cf") {
                d.set("cf", true);
                d.set("ips", r.list("ips").map_or(0, |l| l.len()));
                if let V::Int(at) = epoch(&r, "ips_epoch") {
                    d.set("at", at);
                    if r.str("ips_by").as_deref() == Some("test") {
                        d.set("test", true);
                    }
                }
            }
            relays.push(d);
        }
        if relays.is_empty() {
            continue;
        }
        let nodes_of = |k: &str| -> Vec<Dict> {
            t.list(k).map(|l| l.items()).unwrap_or_default().iter().filter_map(|n| n.as_dict()).collect()
        };
        let names = |l: &[Dict]| List::from_vec(l.iter().take(RELAY_NODES).map(|n| V::from(text(n, "name", 64))).collect());
        let (nodes, away) = (nodes_of("nodes"), nodes_of("shared"));
        let d = dict! {
            "w" => w.key(), "use" => used.unwrap_or_else(|| super::ops::RELAY_DIRECT.to_string()), "relays" => relays,
            "nodes" => names(&nodes), "count" => nodes.len(),
        };
        if flag(&t, "pending") {
            d.set("wait", true);
        }
        if let Some(by) = away.first().map(|n| n.str("team")) {
            d.set("away", names(&away));
            d.set("away_count", away.len());
            // 经几个 Team 的：不说是哪个
            let one = by.filter(|by| away.iter().all(|n| n.str("team").as_ref() == Some(by)));
            let team = one.and_then(|by| teams.iter().filter_map(|t| t.as_dict()).find(|t| t.str("team").as_ref() == Some(&by)));
            if let Some(name) = team.map(|t| text(&t, "name", 64)).filter(|n| !n.is_empty()) {
                d.set(RELAY_BY, name);
            }
        }
        out.push(d);
    }
    (!out.is_empty()).then_some(out)
}

/// relay_of 里说共用的节点现在经哪个 Team 的中转连的那一项
const RELAY_BY: &str = "away_by";

/// 代理中转给不能远程管理的手机的：不说是哪个别的 Team（和 team_aliases 一样：它看不到这台电脑还在哪些 Team 里）
fn relay_plain(relays: &List) -> List {
    let items = relays.items().into_iter().map(|x| match x.as_dict().filter(|d| d.get(RELAY_BY).is_some()) {
        Some(d) => {
            let d = d.copy();
            d.pop(RELAY_BY);
            V::Dict(d)
        }
        None => x,
    });
    List::from_vec(items.collect())
}

/// 账号是哪个 Team 给的（PROTOCOL 2.2 账号的 `team`，Team 的编号）：那个 Team 的名字（没记名字时是编号的前 8 位，和配对的链接里一样）；
/// 这台设备已经不在那个 Team 里了是 None（手机按 Team 筛时照「不在 Team 里的」）
fn team_name(snap: &Dict, id: &str) -> Option<String> {
    let teams = snap.dict("config")?.list("teams")?;
    let t = teams.items().iter().filter_map(|t| t.as_dict()).find(|t| t.str("id").as_deref() == Some(id))?;
    let name = text(&t, "name", 64);
    Some(if name.is_empty() { far::clean(&id.chars().take(8).collect::<String>(), 8) } else { name })
}

/// 「远程会话」的几个开关（config.json，manage.rs）：手机上那台电脑一栏照它们说（`host_of`），远程管理能开关
#[derive(Clone, Copy, Debug, PartialEq)]
struct Switches {
    /// 之后在终端里启动的会话放不放进会话宿主（`remote_on`）
    remote: bool,
    /// 在终端里启动的会话也用普通屏幕（`inline_on`）
    inline: bool,
    /// 局域网里直接连（`lan_on`，默认开）
    lan: bool,
}

impl Switches {
    /// config.json 读不了时：都是默认的
    fn of(c: Option<&Dict>) -> Switches {
        let c = c.cloned().unwrap_or_default();
        Switches { remote: super::manage::remote_on(&c), inline: super::manage::inline_on(&c), lan: super::manage::lan_on(&c) }
    }
}

/// 这台电脑的几样（手机上那台电脑的一栏）：cca 的版本（`cca`）、有新版本时是哪个（`update`，update_of）、Android 上的 App 最近一次改动的
/// 那一版（`android`，android_of：App 比它旧时提示有新版本）、「远程会话」的开关（`remote`：之后启动的会话放不放进会话宿主，manage.rs 的
/// `remote_on`；`inline`、`lan`：`Switches`）、能开多账号协作（`swarm`：1）、并行评审在启动会话时打开（`review_launch`：1）、能操作的手机能续接会话（`resume_launch`：1）、有定时任务（`schedule`：1）、Mac App 页顶的
/// 那几条提示（`problems`：账号表校验不过、共享设置里有会盖掉账号代理 / 接口 / 凭证的项、文件读不了，加上 extra：后台查用量要同意、没查成，
/// 内置代理停了）。提示只给原因码、哪个工具和共享设置里的项（来源和配置键，不带值），不给说明：说明里有路径、账号表的键、端口
fn host_of(snap: &Dict, sw: Switches, extra: &[(String, String)], update: Option<&str>, android: Option<&str>) -> Dict {
    let d = Dict::new();
    let v = text(snap, "cca_version", 32);
    let private = is_private_ver(&v);
    if !v.is_empty() {
        d.set("cca", v);
    }
    d.set("remote", sw.remote);
    // 在终端里启动的会话也用普通屏幕、局域网里直接连（manage.rs 的 inline_on、lan_on）：手机上远程管理能开关（4.0.2 起；旧版 cca 没有）
    d.set("inline", sw.inline);
    d.set("lan", sw.lan);
    // 多账号协作（docs/dev/swarm.md）：这台电脑上的 cca 能开协作，手机经远程管理看看板、看和改判别器的偏好表（MANAGE 的 swarm_board、
    // swarm_route；同 hello 的 swarm）。旧版的 cca 不给：手机上不放「判别器…」
    d.set("swarm", 1);
    // 并行评审在启动会话时打开（`--review`，4.1.28 起；同 hello 的 review_launch）：选了评审的账号只是选好。旧版的 cca 不给：选了，以后启动的
    // 会话就都评审，手机照它说
    d.set("review_launch", 1);
    // 能操作这台机器的手机能续接以前的会话（launch.rs，同 hello 的 resume）：旧版的 cca 不给，手机上什么都不说；给了、doc_for 却没写 `resume` 的
    // 是只让这台手机看的（4.2.6、4.2.7 是另外有个开关、没打开），手机照这个说
    d.set("resume_launch", 1);
    // 定时任务（docs/dev/schedule.md）：手机经远程管理看、加、改、现在就跑（MANAGE 的 `schedule_…`；同 hello 的 schedule）。旧版的 cca 不给：手机上
    // 不放「定时任务」
    d.set("schedule", 1);
    // 「状态栏里显示本次金额」的开关（meter.rs；PROTOCOL 2.2 的 config.cost_line）：手机上远程管理能开关它
    if let Some(on) = snap.dict("config").and_then(|c| c.get("cost_line")).and_then(|v| v.as_bool()) {
        d.set("cost_line", on);
    }
    // Codex 的自动审查按哪个模型折算（cost/review.rs；PROTOCOL 2.2 的 config.cost_review）：手机上远程管理能换
    if let Some(r) = snap.dict("config").and_then(|c| c.dict("cost_review")) {
        d.set("cost_review", V::Dict(r));
    }
    // 模型检测的阈值（fingerprint/threshold.rs；PROTOCOL 2.2 的 config.fingerprint_threshold）：手机上远程管理能改
    if let Some(r) = snap.dict("config").and_then(|c| c.dict("fingerprint_threshold")) {
        d.set("fp_threshold", V::Dict(r));
    }
    // 官方账号的会话限制（session/limit.rs；PROTOCOL 2.2 的 config.session_limits）：手机上远程管理能改
    if let Some(r) = snap.dict("config").and_then(|c| c.dict("session_limits")) {
        d.set("session_limits", V::Dict(r));
    }
    // 账号风控的策略设置（risk/settings.rs；PROTOCOL 2.2 的 config.risk）：手机上远程管理能改
    if let Some(r) = snap.dict("config").and_then(|c| c.dict("risk")) {
        d.set("risk_settings", V::Dict(r));
    }
    // 触发 SafeGuard 的次数（快照顶层的 safeguard）：数没数着（`on`）、提不提醒（`warn`）、从什么时候起（`since`）；`ends` 是今天、这一周、
    // 这个月到什么时候（过了的，手机当成 0 次：电脑睡着时放着的还是昨天的）；`none` 是认不出哪个账号的一共几次。旧版的 cca 没有这一项
    if let Some(g) = snap.dict("safeguard") {
        let s = dict! { "on" => flag(&g, "on"), "warn" => flag(&g, "warn") };
        if let V::Int(t) = epoch(&g, "since_epoch") {
            s.set("since", t);
        }
        s.set("ends", ["day_ends_epoch", "week_ends_epoch", "month_ends_epoch"].iter().map(|k| epoch(&g, k)).collect::<Vec<V>>());
        let none = g.dict("unattributed").and_then(|u| number(&u, "total")).map_or(0, |n| n.clamp(0.0, 1e9) as i64);
        if none > 0 {
            s.set("none", none);
        }
        d.set("safeguard", s);
    }
    // 实际模型里无法识别账号的（快照顶层的 actual_models.unattributed：Antigravity App 里的、直接运行 agy 的；同账号那一行的 act）：有才写。
    // 旧版的 cca 没有这一项
    if let Some(act) = snap.dict("actual_models").and_then(|m| m.dict("unattributed")).and_then(|m| act_of(&m)) {
        d.set("act", act);
    }
    if let Some(u) = update {
        d.set("update", u);
    }
    if let Some(a) = android {
        d.set("android", a);
    }
    let problems = List::new();
    let add = |code: String, tool: Option<String>, items: Option<List>| {
        let p = dict! { "code" => code };
        if let Some(t) = tool.filter(|t| !t.is_empty()) {
            p.set("tool", t);
        }
        if let Some(items) = items {
            p.set("items", items);
        }
        let same = |x: &V| x.as_dict().is_some_and(|x| x.str("code") == p.str("code") && x.str("tool") == p.str("tool"));
        if problems.len() < PROBLEMS_MAX && !problems.items().iter().any(same) {
            problems.push(p);
        }
    };
    // 照 Mac App 页顶的先后：账号表校验不过、共享设置有问题（各个工具的），文件读不了，后台查用量的（extra 里先要同意的、再没查成的），
    // 内置代理停了
    let tools: Vec<Dict> = snap.list("tools").map(|l| l.items()).unwrap_or_default().iter().filter_map(|t| t.as_dict()).collect();
    for tool in &tools {
        let id = text(tool, "id", 16);
        for e in tool.list("errors").map(|l| l.items()).unwrap_or_default() {
            let code = e.as_dict().map(|e| text(&e, "code", 32)).unwrap_or_default();
            if !code.is_empty() {
                add(code, Some(id.clone()), None);
            }
        }
    }
    for tool in &tools {
        let id = text(tool, "id", 16);
        let items: Vec<V> = tool
            .list("settings_problems")
            .map(|l| l.items())
            .unwrap_or_default()
            .iter()
            .filter_map(|s| s.as_str().map(|s| far::clean(s, 64)))
            .filter(|s| !s.is_empty())
            .take(PROBLEM_ITEMS)
            .map(V::from)
            .collect();
        if !items.is_empty() {
            add("settings_problems".to_string(), Some(id), Some(List::from_vec(items)));
        }
    }
    for e in snap.list("errors").map(|l| l.items()).unwrap_or_default() {
        let Some(e) = e.as_dict() else { continue };
        let code = text(&e, "code", 32);
        if !code.is_empty() {
            add(code, Some(text(&e, "tool", 16)), None);
        }
    }
    for (code, tool) in extra {
        add(code.clone(), Some(tool.clone()), None);
    }
    // 私有版收不到更新（edition.rs；PROTOCOL 2.2 的 config.private_token，Mac App 页顶的那一条）：GitHub 不认存着的令牌了、令牌没了，
    // 要在电脑上重新输入。换回公开版以后留着的记录不算；旧版 cca 没有这一项，不算
    let flag = |t: &Dict, k: &str| t.get(k).and_then(|b| b.as_bool());
    let token = snap.dict("config").and_then(|c| c.dict("private_token"));
    if private && token.is_some_and(|t| flag(&t, "bad") == Some(true) || flag(&t, "saved") == Some(false)) {
        add("update_token".to_string(), None, None);
    }
    if !problems.is_empty() {
        d.set("problems", problems);
    }
    d
}

/// 页顶的提示最多给几条、共享设置里的项最多列几个
const PROBLEMS_MAX: usize = 8;
const PROBLEM_ITEMS: usize = 6;

// --- 电脑上另外查的：端口池的实况、有没有新版本 ------------------------------------------------------------------------------

/// 端口池的实况（`cca _gui live`：在家经 SSH 问路由器、在外面问内置代理，再挨个连账号的端口）多久查一次：Mac App 的总览看得见时
/// 两分钟一次，这里在后台，放慢些
const LIVE_EVERY: f64 = 600.0;
/// 上次查到了问题（端口连不上、节点选错了、内置代理停了）：两分钟就再查（和 Mac App 的总览看得见时一样快），好了马上不说
const LIVE_RECHECK: f64 = 120.0;
/// 记着的实况过了这么久不再给（这期间没人叫这里放一轮，不知道现在怎样）
const LIVE_STALE: f64 = 1800.0;
/// `_gui live` 最多等几秒（问路由器要 SSH 过去）
const LIVE_WAIT: f64 = 45.0;
/// 新版本要是这么久以内查到的才说（App 一天查一次；记着的太旧就不说了）
const UPDATE_FRESH: f64 = 7.0 * 86400.0;

/// 端口池的实况里给手机的（PROTOCOL 2.3 的 `slots`、`local`）：哪几个账号的端口连不上（closed）、路由器给它选错了节点（drift），和
/// Mac App 的 Diagnosis 一个口径；走内置代理、它却没在运行（core_down：Mac App 页顶的「内置代理停了」）。账号按 `live_tag` 认：
/// 记在 remote/status.json 里的不带邮箱、账号表的键
#[derive(Debug, Default, PartialEq)]
struct Live {
    ports: Vec<(String, String)>,
    core_down: bool,
}

/// 实况里认账号的：工具和账号表的键的 SHA-256 的前 16 个字符
fn live_tag(tool: &str, key: &str) -> String {
    sha256_hex(format!("{tool}\0{key}"))[..16].to_string()
}

/// `_gui live` 的那一份里给手机的
fn live_of(doc: &Dict) -> Live {
    let mut ports = Vec::new();
    for s in doc.list("slots").map(|l| l.items()).unwrap_or_default() {
        let Some(s) = s.as_dict() else { continue };
        let (Some(tool), Some(key), Some(st)) = (s.str("tool"), s.str("key"), s.str("state")) else { continue };
        if matches!(&*st, "closed" | "drift") {
            ports.push((live_tag(&tool, &key), st.to_string()));
        }
    }
    let local = doc.dict("local").unwrap_or_default();
    let stopped = local.get("running").and_then(|v| v.as_bool()) == Some(false);
    Live { ports, core_down: doc.str("route").as_deref() == Some("local") && flag(&local, "configured") && stopped }
}

/// 记着的实况（remote/status.json 的 `live`：`{"at", "ports": {live_tag: closed|drift}, "core_down"}`，没查成的只有 `at`）
fn live_saved(l: &Dict) -> Option<Live> {
    let ports = l.dict("ports")?;
    let ports = ports.items().into_iter().filter_map(|(k, v)| v.as_str().map(|s| (k.to_string(), s.to_string()))).collect();
    Some(Live { ports, core_down: flag(l, "core_down") })
}

/// 放这一轮用的实况：记着的还不到 LIVE_STALE 才用（查是 `live_refresh` 的事，放完这一轮才查）
fn live_now(state: &Dict, now: f64) -> Live {
    state
        .dict("live")
        .filter(|l| number(l, "at").is_some_and(|at| (0.0..LIVE_STALE).contains(&(now - at))))
        .and_then(|l| live_saved(&l))
        .unwrap_or_default()
}

/// 这台电脑上 Mac App 看得到的那几样（端口池的实况、后台查用量的结果）现在算不算数：macOS 上是界面 App 开着（bash 的 `gui_running`：
/// 它不开着时内置代理没人托管、没人在后台查用量，Mac 上也什么都不显示；启动账号时 cca 会把它叫起来）；Linux 上没有界面 App，总是算
fn watched() -> bool {
    if !cfg!(target_os = "macos") {
        return true;
    }
    let app = getenv("CCA_GUI_APP")
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| path::join_all(&[&crate::core::base::HOME, "Applications", "cca.app"]));
    let pat = format!("{app}/Contents/MacOS/cca( |$)");
    let cmd = Proc::new(["pgrep", "-f", pat.as_str()]).stdin(In::Null).stdout(Out::Null).stderr(Out::Null).timeout(5.0);
    cmd.run().is_ok_and(|d| d.rc == 0)
}

/// 问一次端口池的实况（`cca _gui live`，只读）；没有 CCA_SELF（不是 cca 起的）、查不成、超时是 None
fn run_live() -> Option<Dict> {
    let me = getenv("CCA_SELF").filter(|s| !s.is_empty())?;
    let cmd = Proc::new([me.as_str(), "_gui", "live"]).stdin(In::Null).stdout(Out::Capture).stderr(Out::Null).timeout(LIVE_WAIT);
    let done = cmd.run().ok().filter(|d| d.rc == 0)?;
    json::loads(&done.out()).ok()?.as_dict().filter(|d| d.str("kind").as_deref() == Some("live"))
}

/// 端口池的实况到了该查的时候（LIVE_EVERY）查一次，记进 remote/status.json；和记着的不一样时是 true（再放一轮）。只在有手机看得到
/// 这台电脑的账号、`watched` 的时候查；`CCA_STATUS_LIVE=off` 不查（回归：它在后台随时会经 SSH 问路由器）
fn live_refresh(now: f64) -> bool {
    if getenv("CCA_STATUS_LIVE").as_deref() == Some("off") || !peers::load().iter().any(|p| p.web && p.incoming != Incoming::None) {
        return false;
    }
    let state = load_state();
    let old = state.dict("live");
    let had = old.as_ref().and_then(live_saved).unwrap_or_default();
    let every = if had == Live::default() { LIVE_EVERY } else { LIVE_RECHECK };
    if old.as_ref().and_then(|l| number(l, "at")).is_some_and(|at| (0.0..every).contains(&(now - at))) || !watched() {
        return false;
    }
    let got = run_live().map(|d| live_of(&d));
    let rec = dict! { "at" => now };
    if let Some(l) = &got {
        let ports = Dict::new();
        for (tag, st) in &l.ports {
            ports.set(tag.as_str(), st.as_str());
        }
        rec.set("ports", ports);
        rec.set("core_down", l.core_down);
    }
    let changed = had != got.unwrap_or_default();
    state.set("live", rec);
    let saved = local::ensure_dir().is_ok() && fs::save_json(&state_file(), &V::Dict(state), Some(0o600), true).is_ok();
    saved && changed
}

/// 电脑上的 cca 有没有新版本（Mac App 页顶的「cca 有新版本 X」「cca 有新的测试版 X」）：照最近一次 `cca update --check` 记下的那一份
/// （gui.rs 的 `update_check_file`：App 一天查一次，这里不联网）。开发模式（cca 旁边有 .git：用 git 更新）不说，和 App 一样
fn update_of(now: f64) -> Option<String> {
    let me = getenv("CCA_SELF").filter(|s| !s.is_empty())?;
    if path::exists(&path::join(&path::dirname(&me), ".git")) {
        return None;
    }
    let doc = fs::load_quiet(&update_check_file()).and_then(|v| v.as_dict())?;
    update_in(&doc, &getenv("CCA_VERSION")?, now)
}

/// Android 上的 cca App 最近一次改动的那一版（docs/dev/android.md「新版本的提示」）：cca 的 ANDROID_APP（bash 的 `_remote-status` 经
/// CCA_ANDROID_APP 给），手机上的 App 比它旧时提示「App 有新版本」、到 GitHub Release 的固定链接下载
fn android_of() -> Option<String> {
    android_in(&getenv("CCA_ANDROID_APP")?, &getenv("CCA_VERSION")?)
}

/// 只给正式的公开版、不比这台电脑上的 cca 新的：测试版、私有版的发布不带安装包（固定链接指向最新的正式版）；改了 App 时先改好的
/// ANDROID_APP 在那一版发布以前（测试版、私有版上）不说
fn android_in(app: &str, current: &str) -> Option<String> {
    let (a, cur) = (ver_key(app)?, ver_key(current)?);
    (a.3 .0 && a.4 .0 == 0 && a <= cur).then(|| app.to_string())
}

// --- App 后台刷新用量的结果（remote-usage-poll）-----------------------------------------------------------------------------------

/// 记着的：`{"v": 1, "tools": {工具: {"consent": App 的进程号, "failed": App 的进程号}}}`（remote/usage-poll.json）。值是记下它的那个
/// App 的进程号：Mac App 记在内存里，退出了就没了，这里照它（进程不在了就不算）
fn poll_file() -> String {
    path::join(&local::dir(), "usage-poll.json")
}

/// 一次 `cca usage` 结束以后要怎么改记着的
#[derive(Debug, PartialEq)]
enum PollEnd {
    /// 成功：两样都清掉
    Clear,
    /// App 里手动刷新的失败：弹框说过了，清掉「没查成」
    ClearFailed,
    /// 后台刷新要同意（consent）、没查成（failed）：记下
    Set(&'static str),
    /// 不动：取消的（被信号停掉、`cancelled`）、要到终端里做的（`terminal`）、手动刷新时问同意的那一轮（App 接着弹框问）
    Keep,
}

/// 和 Mac App 的 `AppModel.finishUsage`（PROTOCOL 4.3 的重跑流程认的那几样）一个口径。events 是这次的事件文件
fn poll_end(rc: i64, background: bool, events: &str) -> PollEnd {
    if rc == 0 {
        return PollEnd::Clear;
    }
    if rc >= 128 {
        return PollEnd::Keep;
    }
    let evs: Vec<Dict> = events.lines().filter_map(|l| json::loads(l).ok().and_then(|v| v.as_dict())).collect();
    let has = |k: &str| evs.iter().any(|e| e.str("ev").as_deref() == Some(k));
    if has("consent") {
        return if background { PollEnd::Set("consent") } else { PollEnd::Keep };
    }
    let last_fail = evs.iter().rev().find(|e| e.str("ev").as_deref() == Some("fail")).and_then(|e| e.str("code"));
    if has("terminal") || last_fail.as_deref() == Some("cancelled") {
        return PollEnd::Keep;
    }
    if background {
        PollEnd::Set("failed")
    } else {
        PollEnd::ClearFailed
    }
}

/// `remote-usage-poll 退出码 [App 的进程号] [事件文件]`（bash cmd_usage 的 EXIT trap：App 起的 `cca usage` 才调，事件文件是 CCA_EVENTS，
/// 后台刷新时 App 带着自己的进程号 CCA_USAGE_POLL）：记下 App 刷新用量的结果，给手机上那台电脑的一栏（host_of 的 extra：「刷新 X 的
/// 用量需要你的同意」「后台刷新 X 的用量失败」，poll_problems）。工具是 CCA_TOOL。变了就放一轮。出什么错都安静地退出
pub fn cmd_remote_usage_poll(args: &[String]) -> R<()> {
    arity("cmd_remote_usage_poll", args, 1, 3)?;
    if *crate::core::base::RO {
        return Ok(());
    }
    let rc = args[0].trim().parse::<i64>().unwrap_or(1);
    let pid = crate::cmd::arg(args, 1, "").trim().parse::<i64>().ok().filter(|p| *p > 1);
    let events =
        Some(crate::cmd::arg(args, 2, "")).filter(|p| !p.is_empty()).and_then(|p| fs::read_text(p).ok()).unwrap_or_default();
    let end = poll_end(rc, pid.is_some(), &events);
    if end == PollEnd::Keep {
        return Ok(());
    }
    let Ok(d) = local::ensure_dir() else { return Ok(()) };
    let Ok(lock) = std::fs::OpenOptions::new().append(true).create(true).open(path::join(&d, "usage-poll.lock")) else {
        return Ok(());
    };
    if !flock(&lock, libc::LOCK_EX) {
        return Ok(());
    }
    let file = poll_file();
    let doc = fs::load_quiet(&file).and_then(|v| v.as_dict()).filter(|d| d.get("v").and_then(|v| v.as_int()) == Some(1));
    let doc = doc.unwrap_or_else(|| dict! { "v" => 1 });
    let tools = doc.dict("tools").unwrap_or_default();
    let tool = crate::core::tool::t().name.to_string();
    let rec = tools.dict(&tool).unwrap_or_default();
    let before = json::dumps(&V::Dict(rec.clone()), json::LINE);
    match end {
        PollEnd::Clear => {
            rec.pop("consent");
            rec.pop("failed");
        }
        PollEnd::ClearFailed => {
            rec.pop("failed");
        }
        PollEnd::Set(k) => rec.set(k, pid.unwrap_or(0)),
        PollEnd::Keep => {}
    }
    if json::dumps(&V::Dict(rec.clone()), json::LINE) == before {
        return Ok(());
    }
    if rec.is_empty() {
        tools.pop(&tool);
    } else {
        tools.set(tool.as_str(), rec);
    }
    doc.set("tools", tools);
    if fs::save_json(&file, &V::Dict(doc), Some(0o600), true).is_ok() {
        status_kick();
    }
    Ok(())
}

/// 进程还在（App 没退出）
fn alive(pid: i64) -> bool {
    pid > 1 && i32::try_from(pid).is_ok_and(|p| unsafe { libc::kill(p, 0) } == 0)
}

/// 记着的结果里还算数的（记下它的 App 还开着）：照 Mac App 页顶的先后，每个工具一条，要同意的在前（`(原因码, 工具)`）
fn poll_problems() -> Vec<(String, String)> {
    let Some(tools) = fs::load_quiet(&poll_file()).and_then(|v| v.as_dict()).and_then(|d| d.dict("tools")) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for tool in crate::core::tool::TOOLS.iter().map(|t| t.name) {
        let Some(rec) = tools.dict(tool) else { continue };
        let on = |k: &str| rec.get(k).and_then(|v| v.as_int()).is_some_and(alive);
        if on("consent") {
            out.push(("usage_consent".to_string(), tool.to_string()));
        } else if on("failed") {
            out.push(("usage_failed".to_string(), tool.to_string()));
        }
    }
    out
}

/// 记下的那一份里的最新版本：比现在的新、查了不到 UPDATE_FRESH 才算；私有版只说私有版、公开版只说公开版（换了以后 App 还没再查时，
/// 记下的是另一种的）
fn update_in(doc: &Dict, current: &str, now: f64) -> Option<String> {
    let at = number(doc, "generated_epoch")?;
    let latest = text(doc, "latest", 32);
    let newer = matches!((ver_key(&latest), ver_key(current)), (Some(new), Some(cur)) if new > cur)
        && is_private_ver(&latest) == is_private_ver(current);
    ((0.0..UPDATE_FRESH).contains(&(now - at)) && newer).then_some(latest)
}

/// 头像的颜色（启动器的颜色，`#RRGGBB`）
fn color_ok(c: &str) -> bool {
    c.len() == 7 && c.starts_with('#') && c[1..].bytes().all(|b| b.is_ascii_hexdigit())
}

/// 出口检测的结果（PROTOCOL 3.3 的 `health`）里手机要的：`result`、为什么没成（`why`：拿不到出口 IP、接口连不上时 leak/why.rs 的那几句，
/// 里面没有地址）、不可用的地区（`region`）、纯净度（`trust`、`trust_label`）、
/// DNS / WebRTC 的泄露检测（`dns`、`webrtc`）、过时了（`stale`：超过 6 小时）、不是现在的节点测的（`applies` 是 false）、什么时候测的（`at`）、
/// 是启动时测的（`source` 是 launch）。从没测过是空的 `{}`（手机照它说「尚未检测出口」）。不给出口 IP、运营商、节点、说明（`message` 里有 IP）
fn net_of(h: Option<Dict>) -> Dict {
    let d = Dict::new();
    let Some(h) = h else { return d };
    d.set("result", text(&h, "result", 24));
    let why = text(&h, "why", 64);
    if !why.is_empty() {
        d.set("why", why);
    }
    let region = text(&h, "restricted_region", 32);
    if !region.is_empty() {
        d.set("region", region);
    }
    if let V::Int(t) = count(&h, "trust") {
        d.set("trust", t.min(100));
        let label = text(&h, "trust_label", 16);
        if !label.is_empty() {
            d.set("trust_label", label);
        }
    }
    if let Some(l) = h.dict("leak") {
        for k in ["dns", "webrtc"] {
            let s = text(&l, k, 16);
            if !s.is_empty() {
                d.set(k, s);
            }
        }
    }
    if flag(&h, "stale") {
        d.set("stale", true);
    }
    if h.get("applies").and_then(|v| v.as_bool()) == Some(false) {
        d.set("applies", false);
    }
    if let V::Int(t) = epoch(&h, "checked_at") {
        d.set("at", t);
    }
    if h.str("source").as_deref() == Some("launch") {
        d.set("source", "launch");
    }
    d
}

/// 为什么用不了（PROTOCOL 2.2 的 `can_why`）里手机要的：桌面 App（`app`：`app_missing` 是没装）、在终端里打开（`cli`：`tool_missing`
/// 是没装 claude / codex / agy）；都能用时是 None
fn why_of(a: &Dict) -> Option<Dict> {
    let w = a.dict("can_why")?;
    let d = Dict::new();
    for k in ["app", "cli"] {
        let s = text(&w, k, 24);
        if !s.is_empty() {
            d.set(k, s);
        }
    }
    (!d.is_empty()).then_some(d)
}

/// 给手机的一个账号（不带邮箱、键；按配对的 id、aid 另加）。a 是快照里的一个账号
fn row_of(a: &Dict, tool: &str, name: &str) -> Dict {
    let running = |k: &str| a.dict(k).is_some_and(|x| flag(&x, "running"));
    let s = |k: &str| a.str(k).map(|s| s.to_string()).unwrap_or_default();
    let d = dict! {
        "tool" => tool, "name" => name, "kind" => far::clean(&s("kind"), 16), "login" => far::clean(&s("login"), 32),
        "plan" => far::clean(&s("plan"), 32), "tier" => far::clean(&s("plan_tier"), 32), "busy" => running("app") || running("cli"),
        "usage" => a.dict("usage").map_or(V::None, |u| V::Dict(usage_of(&u))),
        "weeks" => a.dict("usage_weeks").map_or(V::None, |w| V::Dict(weeks_of(&w))),
    };
    // Antigravity 的每周用量分组（usage_weeks_groups）：有才写
    if let Some(l) = a.list("usage_weeks_groups") {
        d.set("weeks_groups", groups_of(&l));
    }
    // 在用什么（总览的卡片左上角）：桌面 App 开着、命令行里几个会话、最早那个从什么时候开始的；没在用的不写
    if running("app") {
        d.set("app", true);
    }
    if let Some(cli) = a.dict("cli").filter(|c| flag(c, "running")) {
        let sessions = number(&cli, "sessions").map_or(1, |n| n.max(1.0) as i64);
        d.set("cli", sessions);
        if let V::Int(t) = epoch(&cli, "since_epoch") {
            d.set("since", t);
        }
        // 这几个会话这次合计花了多少（状态栏记下的，meter/live.rs；分）：有才写；不是全部会话的再写是几个（usd_n）
        if let V::Int(usd) = cents(&cli, "usd") {
            if usd >= 0 {
                d.set("usd", usd);
                let n = number(&cli, "usd_sessions").map_or(sessions, |n| n as i64);
                if n > 0 && n < sessions {
                    d.set("usd_n", n);
                }
            }
        }
        // 放在远程会话里运行的那几个各花了多少（分；cli.hosted：会话宿主的编号 → 美元）：手机上远程会话那一行照它说，最多 SS_MAX 个
        if let Some(h) = cli.dict("hosted") {
            let ss = Dict::new();
            for (sid, usd) in h.items() {
                let usd = usd.as_num().filter(|u| u.is_finite() && *u >= 0.0);
                if let Some(u) = usd.filter(|_| ss.len() < SS_MAX && re!(r"[0-9a-f]{32}").fullmatch(&sid).is_some()) {
                    ss.set(sid, (u * 100.0).round() as i64);
                }
            }
            if !ss.is_empty() {
                d.set("ss", ss);
            }
        }
    }
    // 头像（启动器的那一个）：颜色和上面的字
    if let Some(b) = a.dict("badge") {
        if let Some(c) = b.str("color").filter(|c| color_ok(c)) {
            d.set("color", &*c);
        }
        d.set("badge", far::clean(&b.str("label").map(|s| s.to_string()).unwrap_or_default(), 8));
    }
    // 出口检测的结果（总览的「有问题」、账号页那句话：和 Mac App 的 Diagnosis 一个口径）、为什么用不了、第三方 API 的模型
    d.set("net", net_of(a.dict("health")));
    if let Some(why) = why_of(a) {
        d.set("why", why);
    }
    // 这台电脑上没登录它，额度照样看得到：同一个 Team 里别的设备查到的会同步过来（usage/sync.rs）。还没有时手机照它说「别的设备查询后会显示」
    if s("login") != "logged_in" && a.dict("can").is_some_and(|c| flag(&c, "devices")) {
        d.set("usage_sync", true);
    }
    let model = a.dict("api").map(|x| text(&x, "model", 64)).unwrap_or_default();
    if !model.is_empty() {
        d.set("model", model);
    }
    // 上次模型检测的结论（账号页「模型检测」一节、远程管理的 fingerprint 做完以后看的）：检测过才写
    if let Some(fp) = a.dict("fingerprint").and_then(|f| fp_of(&f)) {
        d.set("fp", fp);
    }
    // 正在检测这个账号（快照里的 fingerprint_busy）：哪台设备（here：就是这台电脑）、什么时候开始的；手机照它灰掉「检测模型」
    if let Some(b) = a.dict("fingerprint_busy") {
        let e = dict! { "by" => text(&b, "by", 48) };
        if let V::Int(t) = epoch(&b, "since") {
            e.set("since", t);
        }
        if flag(&b, "here") {
            e.set("here", true);
        }
        // 还在排队（这台电脑上一次只检测一个账号）；排到了这台电脑、在等同一个 Team 里别的设备检测完时等的是哪台（wait_by，4.0.25 起）
        if flag(&b, "queued") {
            e.set("queued", true);
            let w = text(&b, "wait_by", 48);
            if !w.is_empty() {
                e.set("wait_by", w);
            }
        }
        d.set("fpb", e);
    }
    // 触发 SafeGuard 的次数、建议停到什么时候（快照里的 safeguard，risk/safeguard.rs）：触发过的才写
    if let Some(sg) = a.dict("safeguard").and_then(|g| guard_of(&g)) {
        d.set("sg", sg);
    }
    // 实际模型（快照里的 actual_models，cost/actual.rs）：近 30 天有请求的 Gemini 账号才写
    if let Some(act) = a.dict("actual_models").and_then(|m| act_of(&m)) {
        d.set("act", act);
    }
    // 账号风控评分与因子明细（快照里的 risk）：脱敏去掉邮箱、IP、端口后放给手机
    if let Some(rk) = a.dict("risk").and_then(|r| acct_risk_of(&r)) {
        d.set("risk", rk);
    }
    d
}

/// 触发 SafeGuard 的类别最多给几类
const GUARD_KINDS: usize = 6;

/// 一个账号触发 SafeGuard 的次数（快照的 accounts[].safeguard，PROTOCOL 2.2）给手机的那一份：`d`、`w`、`m`、`t` 是今天、本周、本月、一共；`last`
/// 最近一次；`k` 是各类 `[编号, 说法, 几次]`；`until`、`mins` 是建议停到什么时候、停多久（过了的没有），`next` 是再触发一次停多久。没触发过的是 None
fn guard_of(g: &Dict) -> Option<Dict> {
    let n = |d: &Dict, k: &str| number(d, k).map_or(0, |n| n.clamp(0.0, 1e9) as i64);
    if n(g, "total") == 0 {
        return None;
    }
    let out = dict! { "d" => n(g, "today"), "w" => n(g, "week"), "m" => n(g, "month"), "t" => n(g, "total"), "next" => n(g, "next_minutes") };
    if let V::Int(t) = epoch(g, "last_epoch") {
        out.set("last", t);
    }
    let kinds: Vec<V> = g
        .list("kinds")
        .map(|l| l.items())
        .unwrap_or_default()
        .iter()
        .filter_map(V::as_dict)
        .take(GUARD_KINDS)
        .map(|k| V::List(list![text(&k, "code", 40), text(&k, "text", 40), n(&k, "count")]))
        .collect();
    if !kinds.is_empty() {
        out.set("k", kinds);
    }
    if let Some(p) = g.dict("pause") {
        if let V::Int(t) = epoch(&p, "until_epoch") {
            out.set("until", t);
            out.set("mins", n(&p, "minutes"));
        }
    }
    Some(out)
}

/// 实际模型最多给手机几行
const ACT_ROWS: usize = 8;

/// 实际模型（快照的 accounts[].actual_models、顶层 actual_models.unattributed，PROTOCOL 2.2）给手机的那一份：`n` 近 `days` 天一共几次请求、`d` 其中
/// 几次与选的模型不一致；`rows` 一行一种 `[结论, 来源, 选的模型, 实际模型, 几次, 头一次, 最近一次]`（结论 same、variant、other，来源 cli、app；一致的
/// 那几行选的模型是空的；照快照里的先后：不一致的在前；最多 ACT_ROWS 行），`more` 是没给的行数。没有请求的是 None
fn act_of(m: &Dict) -> Option<Dict> {
    let n = |d: &Dict, k: &str| number(d, k).map_or(0, |n| n.clamp(0.0, 1e12) as i64);
    if n(m, "requests") == 0 {
        return None;
    }
    let all: Vec<Dict> = m.list("rows").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).collect();
    let rows: Vec<V> = all
        .iter()
        .take(ACT_ROWS)
        .map(|r| {
            V::List(list![
                text(r, "verdict", 8),
                text(r, "source", 8),
                text(r, "asked", 48),
                text(r, "actual", 64),
                n(r, "requests"),
                epoch(r, "first_epoch"),
                epoch(r, "last_epoch")
            ])
        })
        .collect();
    let out = dict! { "n" => n(m, "requests"), "d" => n(m, "differs"), "days" => n(m, "days"), "rows" => rows };
    let more = n(m, "more") + all.len().saturating_sub(ACT_ROWS) as i64;
    if more > 0 {
        out.set("more", more);
    }
    Some(out)
}

const RISK_FACTORS_MAX: usize = 8;
const RISK_LINKED_MAX: usize = 5;
const RISK_EDGES_MAX: usize = 16;
const RISK_TOMBS_MAX: usize = 16;

fn acct_risk_of(r: &Dict) -> Option<Dict> {
    let level = text(r, "level", 16);
    if !matches!(level.as_str(), "low" | "medium" | "high") {
        return None;
    }
    let score = number(r, "score").map_or(0, |n| n.clamp(0.0, 100.0) as i64);
    let out = dict! { "score" => score, "level" => level };
    if flag(r, "banned") {
        out.set("banned", true);
    }
    if flag(r, "hard_conflict") {
        out.set("hard", true);
    }
    if flag(r, "high_cluster") {
        out.set("cluster", true);
    }
    let ml = number(r, "max_link_pct").map_or(0, |n| n.clamp(0.0, 100.0) as i64);
    if ml > 0 {
        out.set("max_link", ml);
    }
    let gl = ops::tidy(&text(r, "glance", 64), 48);
    if !gl.is_empty() {
        out.set("glance", gl);
    }
    if let Some(sp) = r.dict("suspect") {
        let sd = dict! {
            "code" => text(&sp, "code", 32),
            "detail" => ops::tidy(&text(&sp, "detail", 160), 120),
        };
        if let V::Int(t) = epoch(&sp, "at_epoch") {
            sd.set("at", t);
        }
        out.set("suspect", sd);
    }
    let fs = List::new();
    for f in r.list("factors").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).take(RISK_FACTORS_MAX) {
        let fd = dict! {
            "code" => text(&f, "code", 32),
            "cat" => text(&f, "category", 16),
            "pts" => number(&f, "points").map_or(0, |n| n.clamp(0.0, 100.0) as i64),
            "title" => ops::tidy(&text(&f, "title", 180), 140),
            "advice" => ops::tidy(&text(&f, "advice", 180), 140),
        };
        if flag(&f, "hard") {
            fd.set("hard", true);
        }
        fs.push(fd);
    }
    if !fs.is_empty() {
        out.set("factors", fs);
    }
    let lk = List::new();
    for item in r.list("linked").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).take(RISK_LINKED_MAX) {
        let ld = dict! {
            "name" => ops::tidy(&text(&item, "name", 48), 32),
            "pct" => number(&item, "pct").map_or(0, |n| n.clamp(0.0, 100.0) as i64),
            "summary" => ops::tidy(&text(&item, "summary", 160), 120),
        };
        if flag(&item, "high") {
            ld.set("high", true);
        }
        lk.push(ld);
    }
    if !lk.is_empty() {
        out.set("linked", lk);
    }
    Some(out)
}

fn host_risk_of(p: &[u8], accts: &[&Acct], r: &Dict) -> Option<Dict> {
    let tools_in = r.dict("tools")?;
    let tools_out = Dict::new();
    for tool_name in ["claude", "codex", "agy"] {
        let Some(td) = tools_in.dict(tool_name) else { continue };
        let find_vis = |key: &str| accts.iter().find(|a| *a.tool == *tool_name && a.key == key);
        let edges = List::new();
        for ev in td.list("edges").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).take(RISK_EDGES_MAX) {
            let (ak, bk) = (text(&ev, "a", 128), text(&ev, "b", 128));
            let (Some(aa), Some(ba)) = (find_vis(&ak), find_vis(&bk)) else { continue };
            let rs = List::new();
            for rv in ev.list("reasons").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).take(5) {
                rs.push(dict! {
                    "code" => text(&rv, "code", 32),
                    "pct" => number(&rv, "pct").map_or(0, |n| n.clamp(0.0, 100.0) as i64),
                    "text" => ops::tidy(&text(&rv, "text", 160), 120),
                });
            }
            let ed = dict! {
                "a" => aa.tag(p),
                "b" => ba.tag(p),
                "a_name" => aa.name.as_str(),
                "b_name" => ba.name.as_str(),
                "pct" => number(&ev, "pct").map_or(0, |n| n.clamp(0.0, 100.0) as i64),
                "reasons" => rs,
            };
            if flag(&ev, "high") {
                ed.set("high", true);
            }
            edges.push(ed);
        }
        let clusters = List::new();
        for cv in td.list("clusters").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).take(8) {
            let mut ids = Vec::new();
            let mut names = Vec::new();
            for kv in cv.list("keys").map(|l| l.items()).unwrap_or_default() {
                if let Some(k) = kv.as_str() {
                    if let Some(a) = find_vis(k) {
                        ids.push(V::from(a.tag(p)));
                        names.push(V::from(a.name.as_str()));
                    }
                }
            }
            if ids.len() >= 2 {
                clusters.push(dict! { "ids" => List::from_vec(ids), "names" => List::from_vec(names) });
            }
        }
        let tombs = List::new();
        for tv in td.list("tombstones").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).take(RISK_TOMBS_MAX) {
            let tbd = dict! {
                "id" => text(&tv, "id", 32),
                "hint" => ops::tidy(&text(&tv, "hint", 48), 32),
                "by" => ops::tidy(&text(&tv, "by", 48), 32),
                "exits" => number(&tv, "exits_count").map_or(0, |n| n.max(0.0) as i64),
                "repos" => number(&tv, "repos_count").map_or(0, |n| n.max(0.0) as i64),
            };
            if let V::Int(t) = epoch(&tv, "banned_epoch") {
                tbd.set("banned", t);
            }
            if let V::Int(t) = epoch(&tv, "expires_epoch") {
                tbd.set("expires", t);
            }
            tombs.push(tbd);
        }
        let muted = List::new();
        for mv in td.list("muted_repos").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).take(16) {
            let md = dict! {
                "repo" => text(&mv, "repo", 32),
                "label" => ops::tidy(&text(&mv, "label", 64), 48),
            };
            if let V::Int(t) = epoch(&mv, "at_epoch") {
                md.set("at", t);
            }
            muted.push(md);
        }
        if !edges.is_empty() || !clusters.is_empty() || !tombs.is_empty() || !muted.is_empty() {
            tools_out.set(
                tool_name,
                dict! {
                    "custom" => number(&td, "custom_items").map_or(0, |n| n.max(0.0) as i64),
                    "edges" => edges,
                    "clusters" => clusters,
                    "tombstones" => tombs,
                    "muted" => muted,
                },
            );
        }
    }
    Some(dict! { "tools" => tools_out })
}

/// 手机上的 Claude 墓碑，每个列表最多放几个（再多的手机说一声还有几个没列出来）
const CEMETERY_MAX: usize = 24;
/// 存活率的曲线最多给几级（掉得多的留着）
const CEMETERY_CURVE: usize = 32;

/// 「Claude 墓碑」页上不在用了的账号按配对算的编号（id：PROTOCOL 2.2 的 `cemetery` 里那一项的）。手机上点「标记为已封号…」时 ops.rs 照它找回是哪个
pub(super) fn tomb_tag(p: &[u8], id: &str) -> String {
    tag(p, &["tomb", id])
}

/// 不在账号表里了的账号归哪个配对看，和会话一样分 Team（relay::session_hub）：哪个 Team 给过的（team）归那个 Team 的，这台电脑自己的归家里
/// 那一台的（home：hub 就是 relay::home_hub）
pub(super) fn left_seen(team: Option<&str>, hub: HubKind, home: bool) -> bool {
    team.map_or(home, |t| t == hub.team())
}

/// 快照的 `cemetery`（PROTOCOL 2.2）里一个配对看得到的那些：不在账号表里的账号照 left_seen 分；还在账号表里的由 host_cemetery_of 照这个配对的
/// 账号挑；认不出是哪个账号的封号记录和风控那一页一样，哪个配对都给。各项统计不动：算的是这台电脑的所有账号，和 Mac 上的那一页一样。
/// 是哪个 Team 给的能由人选的（team_markable），记着现在选的是不是这个配对的那个 Team（team_pick）：手机上只能选它，也不说还有别的 Team；
/// 这台电脑没有和它的设备同步（不在 teams 里）的不记，手机上不用选
fn cemetery_for(cm: &Dict, hub: HubKind, home: bool) -> Dict {
    let out = cm.copy();
    let synced = dicts(cm, "teams").iter().any(|t| t.str("id").is_some_and(|id| *id == *hub.team()));
    for k in ["tombs", "retired"] {
        let mine = List::new();
        for x in dicts(cm, k) {
            let known = x.str("key").is_none() && x.str("email").is_some_and(|e| !e.is_empty());
            let team = x.str("team");
            if known && !left_seen(team.as_deref(), hub, home) {
                continue;
            }
            let x = x.copy();
            if synced && flag(&x, "team_markable") {
                x.set("team_pick", if team.is_some() { "this" } else { "unknown" });
            }
            mine.push(x);
        }
        out.set(k, mine);
    }
    out
}

/// Claude 墓碑的各项统计给手机的那一份：全部的和每一组都是这几样（`cemetery` 的顶层、`by_plan`、`by_source` 里的一项，键一样）
fn cemetery_stats(cm: &Dict) -> Dict {
    let n = |k: &str| number(cm, k).map_or(0, |x| x.max(0.0) as i64);
    let int = |k: &str| number(cm, k).map_or(V::None, |x| V::Int(x.max(0.0) as i64));
    dict! {
        "total" => n("total_accounts"),
        "active_n" => n("active_accounts"),
        "banned_n" => n("banned_accounts"),
        "retired_n" => n("retired_accounts"),
        "unknown_n" => n("unknown_accounts"),
        "early_n" => n("early_accounts"),
        "early_pct" => num(cm, "early_pct"),
        "s48h" => num(cm, "survival_48h_pct"),
        "s7d" => num(cm, "survival_7d_pct"),
        "s14d" => num(cm, "survival_14d_pct"),
        "s30d" => num(cm, "survival_30d_pct"),
        "median" => int("median_lifespan_secs"),
        "shortest" => int("shortest_lifespan_secs"),
        "longest" => int("longest_lifespan_secs"),
        "cents" => cents(cm, "banned_usd"),
        "avg_cents" => cents(cm, "banned_average_usd"),
        "reqs" => int("banned_requests"),
        "curve" => curve_of(cm),
    }
}

/// 存活率的曲线：[[用了多久, 从那以后还剩百分之几], …]，手机照它画。级数太多时去掉掉得最少的那几级（到后一级一起掉），最后一级总是留着：
/// 画出来差不多，剩下的每一级都还在原来的地方
fn curve_of(cm: &Dict) -> List {
    let mut curve: Vec<(i64, f64)> = Vec::new();
    for d in cm.list("curve").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict) {
        if let (Some(s), Some(p)) = (number(&d, "secs"), number(&d, "pct")) {
            curve.push((s.max(0.0) as i64, p.clamp(0.0, 100.0)));
        }
    }
    while curve.len() > CEMETERY_CURVE {
        let fall = |i: usize| if i == 0 { 100.0 } else { curve[i - 1].1 } - curve[i].1;
        let least = (0..curve.len() - 1).min_by(|a, b| fall(*a).total_cmp(&fall(*b))).unwrap_or(0);
        curve.remove(least);
    }
    List::from_vec(curve.into_iter().map(|(s, p)| V::List(List::from_vec(vec![V::Int(s), V::Float(p)]))).collect())
}

/// 按套餐、按来源对比的几组（`by_plan`、`by_source`）：说不准的（null）、空的曲线不写
fn cemetery_groups(cm: &Dict, key: &str) -> Vec<V> {
    let one = |g: Dict| {
        let d = dict! { "id" => text(&g, "id", 16), "label" => text(&g, "label", 24) };
        for (k, v) in cemetery_stats(&g).items() {
            if !matches!(v, V::None) && !v.as_list().is_some_and(|l| l.is_empty()) {
                d.set(&*k, v);
            }
        }
        V::Dict(d)
    };
    cm.list(key).map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).take(8).map(one).collect()
}

/// Claude 墓碑（快照的 `cemetery`）给手机的那一份，docs/dev/remote.md「手机上的账号」：没有邮箱、账号表的键；金额是美分；在用的只给从什么时候
/// 开始用的（`born`），用了多久手机照它算——放上来的内容不跟着时间变，没有变化就不用再放。太长时和折合金额一起去掉
fn host_cemetery_of(p: &[u8], accts: &[&Acct], cm: &Dict) -> Option<Dict> {
    let n = |d: &Dict, k: &str| number(d, k).map_or(0, |x| x.max(0.0) as i64);
    let int = |d: &Dict, k: &str| number(d, k).map_or(V::None, |x| V::Int(x.max(0.0) as i64));
    if n(cm, "total_accounts") == 0 {
        return None;
    }
    let find_vis = |key: &str| accts.iter().find(|a| a.tool == "claude" && a.key == key);
    let items = |k: &str| cm.list(k).map(|l| l.items()).unwrap_or_default().into_iter().filter_map(|v| v.as_dict());
    // 三个列表都有的几样
    let one = |v: &Dict, id: String| {
        let d = dict! {
            "id" => id,
            "name" => ops::tidy(far::short_name(&text(v, "name", 64)), 32),
            "plan" => text(v, "plan", 24),
            "plan_tier" => text(v, "plan_tier", 16),
            "plan_group" => text(v, "plan_group", 16),
        };
        // 人标的套餐、来源（没标的不写）
        if flag(v, "plan_marked") {
            d.set("plan_marked", true);
        }
        let source = text(v, "source", 16);
        if !source.is_empty() && source != "unknown" {
            d.set("source", source);
        }
        if let V::Int(t) = epoch(v, "born_epoch") {
            d.set("born", t);
        }
        if flag(v, "under_48h") {
            d.set("early", true);
        }
        if n(v, "requests") > 0 {
            d.set("cents", cents0(v, "usd"));
            d.set("reqs", n(v, "requests"));
        }
        d
    };
    let active = List::new();
    for v in items("active") {
        let Some(a) = find_vis(&text(&v, "key", 160)) else { continue };
        let d = one(&v, a.tag(p));
        d.set("node", ops::tidy(&text(&v, "node", 48), 32));
        active.push(d);
    }
    let gone = |k: &str| {
        let out = List::new();
        for v in items(k) {
            if v.str("key").is_some_and(|key| find_vis(&key).is_none()) {
                continue;
            }
            let d = one(&v, tomb_tag(p, &text(&v, "id", 160)));
            d.set("status", text(&v, "status", 16));
            d.set("reason", ops::tidy(&text(&v, "reason", 120), 96));
            let nodes: Vec<String> = v.list("nodes").map(|l| l.strs()).unwrap_or_default().iter().map(|x| x.to_string()).collect();
            d.set("node", ops::tidy(&far::clean(&nodes.join("、"), 64), 48));
            if let V::Int(s) = int(&v, "lifespan_secs") {
                d.set("life", s);
            }
            if let V::Int(t) = epoch(&v, "end_epoch") {
                d.set("end", t);
            }
            if flag(&v, "protected") {
                d.set("protected", true);
            }
            if let Some(id) = v.str("tombstone_id").filter(|s| !s.is_empty() && s.bytes().all(|b| b.is_ascii_hexdigit())) {
                d.set("tomb_id", far::clean(&id, 32));
            }
            if let Some(pick) = v.str("team_pick") {
                d.set("team", pick);
            }
            out.push(d);
        }
        out
    };
    let (tombs, retired) = (gone("tombs"), gone("retired"));
    let first = |l: List| List::from_vec(l.items().into_iter().take(CEMETERY_MAX).collect());
    let buckets: Vec<V> = items("buckets")
        .take(8)
        .map(|b| {
            V::Dict(dict! {
                "id" => text(&b, "id", 24), "label" => text(&b, "label", 24), "banned" => n(&b, "banned"), "active" => n(&b, "active"),
            })
        })
        .collect();
    let d = cemetery_stats(cm);
    d.update(&dict! {
        "buckets" => buckets,
        "plans" => cemetery_groups(cm, "by_plan"),
        "sources" => cemetery_groups(cm, "by_source"),
        "active" => first(active),
        "tombs" => first(tombs),
        "retired" => first(retired),
    });
    Some(d)
}

/// 一次模型检测最多几个系列（cca 查旗舰、次旗舰两个）
const FP_MODELS: usize = 4;

/// 上次模型检测的结论（快照里账号的 `fingerprint`，PROTOCOL 2.2）里手机要的：什么时候查的（`at`）、参考数据是哪天的（`data`）、每个系列的 `series`、`label`、`verdict`
/// （cca 的结论码，照那台电脑现在的阈值）、`valid` / `asked`（检测器用上了几份回复、问了几道），像什么时另有 `like`、`confidence`（0～1）、`top`（参考库里
/// 那一组最像的那个模型的名字），有比例时另有 `share`（像要的模型的比例，0～1）、`threshold`（下结论用的阈值，百分之几），
/// 只供参考的有 `tentative`，cca 的说明有 `note`（不带邮箱、网址、地址：和远程管理回的话一个规矩）；在哪台设备上检测的 `by`、自动检测的
/// `auto`、主动检测要等到的 `next`（cca 给的 next_epoch：手机照它灰掉「检测模型」，不自己算间隔）。和 Mac App 的「模型检测」一节一个说法
/// （.claude/rules/fingerprint.md 列着要一起改的）；一个系列都没有（坏了的结果）是 None
fn fp_of(f: &Dict) -> Option<Dict> {
    let models = List::new();
    for m in f.list("models").map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).take(FP_MODELS) {
        let verdict = text(&m, "verdict", 24);
        if verdict.is_empty() || !verdict.bytes().all(|b| b.is_ascii_lowercase() || b == b'_') {
            continue;
        }
        let count = |k: &str| number(&m, k).map_or(0, |n| n.clamp(0.0, 99.0) as i64);
        let e = dict! {
            "series" => text(&m, "series", 16), "label" => text(&m, "label", 16), "verdict" => verdict,
            "valid" => count("valid"), "asked" => count("asked"),
        };
        let like = text(&m, "like", 32);
        if !like.is_empty() {
            e.set("like", like);
        }
        if let Some(c) = number(&m, "confidence").filter(|c| (0.0..=1.0).contains(c)) {
            e.set("confidence", (c * 100.0).round() / 100.0);
        }
        // 像要的模型的比例（和 confidence 一样到 0.01：手机照它显示百分之几，和电脑上的一样）、下结论用的阈值（百分之几）
        if let Some(s) = number(&m, "share").filter(|s| (0.0..=1.0).contains(s)) {
            e.set("share", (s * 100.0).round() / 100.0);
        }
        if let Some(t) = number(&m, "threshold").filter(|t| (1.0..=99.0).contains(t)) {
            e.set("threshold", t.round() as i64);
        }
        let top = m.dict("top").map(|t| text(&t, "name", 48)).unwrap_or_default();
        if !top.is_empty() {
            e.set("top", top);
        }
        if flag(&m, "tentative") {
            e.set("tentative", true);
        }
        let note = super::ops::tidy(&m.str("note").map(|s| s.to_string()).unwrap_or_default(), 120);
        if !note.is_empty() {
            e.set("note", note);
        }
        models.push(e);
    }
    if models.is_empty() {
        return None;
    }
    let d = dict! { "models" => models };
    if let V::Int(t) = epoch(f, "checked_epoch") {
        d.set("at", t);
    }
    let by = text(f, "by", 48);
    if !by.is_empty() {
        d.set("by", by);
    }
    if flag(f, "auto") {
        d.set("auto", true);
    }
    if let V::Int(t) = epoch(f, "next_epoch") {
        d.set("next", t);
    }
    // 用的参考数据是哪天的（data_built_at 的日期：「参考数据 2026-11-20（lm-detector）」）
    let day: String = f.str("data_built_at").map(|s| s.chars().take(10).collect()).unwrap_or_default();
    if re!(r"\d{4}-\d{2}-\d{2}").fullmatch(&day).is_some() {
        d.set("data", day);
    }
    Some(d)
}

/// 快照里的账号（三个工具的，照账号表的先后）
fn accounts(snap: &Dict, now: f64) -> Vec<Acct> {
    let mut out = Vec::new();
    for tool in snap.list("tools").map(|l| l.items()).unwrap_or_default() {
        let Some(tool) = tool.as_dict() else { continue };
        let Some(id) = tool.str("id") else { continue };
        let label = tool.str("label").map(|s| s.to_string()).unwrap_or_default();
        for a in tool.list("accounts").map(|l| l.items()).unwrap_or_default() {
            let Some(a) = a.as_dict() else { continue };
            let (Some(key), Some(ident)) = (a.str("key"), a.str("id")) else { continue };
            let name = far::clean(far::short_name(&a.str("name").map(|s| s.to_string()).unwrap_or_default()), 64);
            let row = row_of(&a, &id, &name);
            // 是哪个 Team 给的（手机按 Team 筛）
            if let Some(t) = a.str("team").and_then(|t| team_name(snap, &t)) {
                row.set("team", t);
            }
            let now_alias = parse_key(&key).0;
            let aliases = a
                .list("team_aliases")
                .map(|l| l.items())
                .unwrap_or_default()
                .iter()
                .filter_map(|x| x.as_dict())
                .filter_map(|x| {
                    let (tid, alias) = (x.str("team")?.to_string(), x.str("alias")?.to_string());
                    let name = text(&x, "name", 64);
                    Some(TeamAlias {
                        name: if name.is_empty() { far::clean(&tid.chars().take(8).collect::<String>(), 8) } else { name },
                        same: alias == now_alias,
                        alias: far::clean(&alias, 64),
                        locked: flag(&x, "locked"),
                        tid,
                    })
                })
                .filter(|x| !x.tid.is_empty() && !x.alias.is_empty())
                .take(TEAM_ALIASES_MAX)
                .collect();
            out.push(Acct {
                tool: id.to_string(),
                label: label.clone(),
                ident: ident.to_string(),
                api: a.str("kind").is_some_and(|k| &*k == "api"),
                key: key.to_string(),
                hub: relay::session_hub(&id, &key),
                row,
                cost: a.dict("cost").and_then(|c| {
                    Some([
                        cost_of(&c, CostFit::Full)?,
                        cost_of(&c, CostFit::NoDeviceTokens)?,
                        cost_of(&c, CostFit::NoTokens)?,
                        cost_of(&c, CostFit::Brief)?,
                    ])
                }),
                used: exhausted(&a, now),
                slow: a.dict("safeguard").and_then(|g| slow_down(&g, now)),
                name,
                aliases,
                tz: a.dict("can").filter(|c| flag(c, "exit_tz")).map(|_| flag(&a, "exit_tz")),
                tz_diff: a.dict("exit_match").filter(|m| m.str("result").as_deref() == Some("mismatch")).and_then(|m| {
                    let said = text(&m, "message", 200);
                    (!said.is_empty()).then(|| (said, flag(&m, "muted")))
                }),
                dropped: a.dict("team_dropped").and_then(|d| {
                    let tid = d.str("team").map(|t| t.to_string()).filter(|t| !t.is_empty())?;
                    Some((tid, text(&d, "name", 64)))
                }),
                fp_can: a.dict("can").is_some_and(|c| flag(&c, "fingerprint")),
                fp_admin: a.dict("can_why").is_some_and(|w| w.str("fingerprint").as_deref() == Some("team_admin")),
                api_aid: None,
                browser: browser_of(&a),
            });
        }
    }
    out
}

/// 快照里账号的 browser（PROTOCOL 2.2：账号浏览器的资料）给手机的那一份（docs/dev/remote.md「手机上的账号」）：
/// `{id?, made?, dev?, from?: {dev?, made?, at?}, used?, keep, backups: [{id, at, size, auto?}], need?, hw?, cfg?, rev?, hwt?, own?, chrome?}`，键短、
/// 没有路径和邮箱；`need`：还差哪一步才打得开（service | kernel | slot，都好了不写）、`hw`：是什么样子的电脑（机型 · 芯片 · macOS 的版本；用真实硬件的
/// 只写「真实硬件」）、`cfg`：和 Team 定的对得怎样（synced | first | pending | differs，Team 没定不写）、`rev`：Team 定到第几版、`hwt`：Team 定的是
/// 什么样子（和正在用的不一样时才写）、
/// `own`：这台电脑自己原来的还留着（4.1.0 起；Team 的名字不写：手机只看得到配对所在的那一个）、`real`：`hw` 是这台电脑自己的真实硬件（过验证，4.1.6 起）、`chrome`：没启用独立浏览器，用的是电脑上的
/// Google Chrome（`hw` 写它的名字：不认 `chrome` 的手机照样说得出来）、`pick`：能指定机型和系统，现在的是 `{m?, os?, team?}`（机型的编号、macOS 的
/// 版本；用这台 Mac 的真实硬件的 `m` 是 `host`、`os` 是这台的；`team`：改了全组的设备都换；能选的在外面那一层的 `browser_macs`）、`ker`：浏览器内核 `{v, auto, new?}`（版本、跟不跟着自动更新；停在旧版时
/// 这台电脑上更新的那一版）、`sync`：和云端自动同步 `{on, why?}`（存得了云端的才有；`why`：上次为什么没存上）；
/// 账号不能备份（can.browser 不是 true：第三方 API 账号、Linux 上）、旧版 cca 的快照里没有这一项是 None。编号、备份的编号照 cca 的样子认
/// （不是那个样子的不带：手机拿备份的编号请电脑恢复），备份最新的在前、最多 BROWSER_BACKUPS 份
fn browser_of(a: &Dict) -> Option<Dict> {
    if !a.dict("can").is_some_and(|c| flag(&c, "browser")) {
        return None;
    }
    let b = a.dict("browser")?;
    let out = Dict::new();
    if let Some(id) = b.str("id").filter(|i| peers::lower_hex(i, 16)) {
        out.set("id", &*id);
    }
    if let Some(t) = number(&b, "created_epoch") {
        out.set("made", t.floor() as i64);
    }
    if let Some(t) = number(&b, "cloud_synced_epoch") {
        out.set("cloud", t.floor() as i64);
    }
    let chip = text(&b, "chip", 48);
    if !chip.is_empty() {
        out.set("chip", chip);
    }
    let dev = text(&b, "device", 64);
    if !dev.is_empty() {
        out.set("dev", dev);
    }
    if let Some(f) = b.dict("from") {
        let o = Dict::new();
        let dev = text(&f, "device", 64);
        if !dev.is_empty() {
            o.set("dev", dev);
        }
        for (k, to) in [("made_epoch", "made"), ("at_epoch", "at")] {
            if let Some(t) = number(&f, k) {
                o.set(to, t.floor() as i64);
            }
        }
        out.set("from", o);
    }
    if flag(&b, "used") {
        out.set("used", true);
    }
    // 这台电脑不给它备份、只同步（Team 给的、这台不是建 Team 的那台，4.1.2 起）：手机上没有「全部备份」
    if b.get("owner").and_then(|v| v.as_bool()) == Some(false) {
        out.set("owner", false);
    }
    if let Some(step) = b.dict("setup").filter(|s| !flag(s, "ready")).map(|s| text(&s, "step", 16)).filter(|s| !s.is_empty()) {
        out.set("need", step);
    }
    if text(&b, "kind", 24) == KernelKind::SystemChrome.id() {
        out.set("chrome", true);
        out.set("hw", KernelKind::SystemChrome.label());
    }
    if let Some(c) = b.dict("config") {
        let state = text(&c, "state", 16);
        // 用电脑自己的真实硬件（过验证，4.1.6 起）：不写它的芯片和系统，网站看到的就是那台电脑
        let real = |k: &str| c.dict(k).is_some_and(|h| flag(&h, "host"));
        let hardware = |k: &str| {
            let h = c.dict(k)?;
            let mut parts: Vec<String> = ["model", "chip"].iter().map(|p| text(&h, p, 48)).filter(|s| !s.is_empty()).collect();
            let os = text(&h, "os", 16);
            if !os.is_empty() {
                parts.push(format!("macOS {os}"));
            }
            Some(parts.join(" · ")).filter(|s| !s.is_empty())
        };
        // 还没打开过的：第一次打开时是 Team 定的那个样子
        let shown = if state == "first" { "theirs" } else { "now" };
        if real(shown) {
            out.set("hw", crate::cmd::browser::config::HOST_MODEL);
            out.set("real", true);
        } else if let Some(hw) = hardware(shown) {
            out.set("hw", hw);
        }
        if !state.is_empty() && state != "none" {
            if let Some(rev) = number(&c, "rev") {
                out.set("rev", rev.floor() as i64);
            }
            let theirs = if real("theirs") { Some("每台电脑用自己的真实硬件".to_string()) } else { hardware("theirs") };
            if let Some(hw) = theirs.filter(|_| state != "first") {
                out.set("hwt", hw);
            }
            out.set("cfg", state);
        }
        if flag(&c, "own_kept") {
            out.set("own", true);
        }
        if let Some(p) = c.dict("pick") {
            let e = Dict::new();
            for (k, to) in [("model", "m"), ("os", "os")] {
                let s = text(&p, k, 64);
                if !s.is_empty() {
                    e.set(to, s);
                }
            }
            if flag(&p, "team") {
                e.set("team", true);
            }
            out.set("pick", e);
        }
    }
    if let Some(k) = b.dict("kernel") {
        let e = dict! { "v" => text(&k, "version", 48), "auto" => flag(&k, "auto") };
        let newer = text(&k, "newer", 48);
        if !newer.is_empty() {
            e.set("new", newer);
        }
        out.set("ker", e);
    }
    if let Some(s) = b.dict("sync") {
        let e = dict! { "on" => flag(&s, "auto") };
        let why = s.dict("note").map(|n| super::ops::tidy(&text(&n, "why", 200), 200)).unwrap_or_default();
        if !why.is_empty() {
            e.set("why", why);
        }
        out.set("sync", e);
    }
    out.set("keep", number(&b, "keep").map_or(5, |k| k.clamp(1.0, 99.0) as i64));
    let mut list: Vec<(f64, Dict)> = Vec::new();
    for x in b.list("backups").map(|l| l.items()).unwrap_or_default() {
        let Some(x) = x.as_dict() else { continue };
        let (Some(id), Some(at)) = (x.str("id").filter(|i| crate::cmd::browser::stamp_ok(i)), number(&x, "at_epoch")) else {
            continue;
        };
        let e = dict! { "id" => &*id, "at" => at.floor() as i64, "size" => number(&x, "size").map_or(0, |s| s.max(0.0).round() as i64) };
        // 为什么备份的：cca 的几个词（restore、import……；别的值手机当作自动备份），手动备份的没有
        if let Some(why) =
            x.str("auto").filter(|w| (1..=16).contains(&w.len()) && w.bytes().all(|c| c.is_ascii_lowercase() || c == b'_'))
        {
            e.set("auto", &*why);
        }
        list.push((at, e));
    }
    list.sort_by(|x, y| y.0.total_cmp(&x.0));
    let l = List::new();
    for (_, e) in list.into_iter().take(BROWSER_BACKUPS) {
        l.push(e);
    }
    out.set("backups", l);
    Some(out)
}

/// 第三方 API 账号的账号摘要（Acct::api_aid）：照 api.<账号目录名> 和 home 算。home 是这台电脑的第一个 Team 的盐（hub::hubs() 的第一个：
/// 折合金额经它同步，cost.rs 的 cost_api_items；它们的会话也只经它和手机配对，relay::session_hub）；关了设备统计时没有
fn api_aids(accts: &mut [Acct], home: Option<&str>) {
    for a in accts.iter_mut().filter(|a| a.api) {
        a.api_aid = home.and_then(|s| presence_aid(s, &a.tool, &format!("{API_WHO}{}", a.ident)).ok());
    }
}

/// 放多少（太长时一级一级少放，seal_doc）
#[derive(Clone, Copy, Debug, PartialEq)]
struct Fit {
    /// 带每周用量
    weeks: bool,
    cost: CostFit,
    /// 只放前几个账号
    n: usize,
    /// 带多少会话用量（折合金额里的 sessions、sessions_by_usd）和评审导图（reviews）
    sessions: SessFit,
}

/// 会话用量带多少：两份都带、只带最后使用的那一份（按金额挑的写 false）、不带（sessions 写 false），只留评审导图（它小得多）、导图也不带
/// （reviews 写 false）
#[derive(Clone, Copy, Debug, PartialEq)]
enum SessFit {
    Both,
    Recent,
    Map,
    Off,
}

/// 折合金额带多少：全带、设备那几行不带 token、账号的也不带每一项和每个模型的 token、再不带按模型和按设备的、不带
#[derive(Clone, Copy, Debug, PartialEq)]
enum CostFit {
    Full,
    NoDeviceTokens,
    NoTokens,
    Brief,
    Off,
}

/// 给一个配对的那一份里不是哪个账号的：这个 Team 的盐（算 aid）、机器名、这台电脑的折合金额那几样（cost_meta）、这个配对所在的 Team（team_of）和它的代理中转（relay_of）、
/// 这台电脑的版本和开关、提示（host_of）、这台手机在这台电脑上能做什么（`control` 看和操作、`view` 只看：peers.json 的 `incoming`；
/// manage：允许了远程管理，ops.rs）
struct Ctx<'a> {
    salt: Option<&'a str>,
    machine: &'a str,
    cost: Option<&'a CostMeta>,
    team: Option<&'a Dict>,
    /// 这个 Team 的代理中转（relay_of）
    relay: Option<&'a List>,
    host: Option<&'a Dict>,
    /// 并行评审请哪个账号（快照的 config.reviewer；旧版 cca 没有）：按配对改写成 reviewer_of
    reviewer: Option<&'a Dict>,
    /// 三种工具的会话各请谁（快照的 config.reviewers，新加的；旧版 cca 没有）：一样按配对改写，`{"claude": …, "codex": …, "agy": …}`
    reviewers: Option<&'a Dict>,
    /// 给账号的浏览器指定机型、系统时能选的（config.rs 的 catalog_doc；没有账号能指定时是 None）
    macs: Option<&'a Dict>,
    allow: &'a str,
    manage: bool,
    /// 允许了续接会话（launch.rs）：会话、评审导图的每一行带上怎么续接
    resume: bool,
    /// 这台电脑的会话用量（sessions_of；折合金额关着时是空的）
    sessions: &'a [Sess],
    /// 同上，按金额挑的那一份的底子（sessions_by_usd_of）
    by_usd: &'a [Sess],
    /// 评审过的会话（reviews_of）；和折合金额开没开无关
    reviews: &'a [Rev],
    /// 账号风控与多账号关联图（快照顶层的 risk）
    risk: Option<&'a Dict>,
    /// Claude 墓碑（快照顶层的 cemetery 里这个配对看得到的：cemetery_for）
    cemetery: Option<&'a Dict>,
}

/// 并行评审由哪个账号评审（快照的 config.reviewer，review.rs 的 doc）给手机的那一份：没选是 `{"on": false}`；选了是 `{"on": true, "tool": 工具, "id": 账号的编号,
/// "model", "effort", "fast", "default", "choices"}`（后面几样原样是 PROTOCOL 2.2 的；旧版 cca 没有，手机就不给选模型）。
/// 这个配对看不到的账号（别的 Team 给的）不给编号，写 `"hidden": true`；账号不在账号表里了写 `"gone": true`；这两种不带模型
fn reviewer_of(p: &[u8], accts: &[&Acct], r: &Dict) -> Dict {
    let Some(tool) = r.str("tool") else { return dict! { "on" => false } };
    let ident = r.str("id").unwrap_or_default();
    let d = dict! { "on" => true, "tool" => far::clean(&tool, 16) };
    if r.str("key").is_none() {
        d.set("gone", true);
    } else if let Some(a) = accts.iter().find(|a| *a.tool == *tool && *a.ident == *ident) {
        d.set("id", a.tag(p));
        for k in ["model", "effort", "fast", "default", "choices"] {
            if let Some(v) = r.get(k) {
                d.set(k, v);
            }
        }
    } else {
        d.set("hidden", true);
    }
    d
}

/// 给一个配对的那一份（PROTOCOL 见 docs/dev/remote.md「手机上的账号」）：走这台服务器的账号（`accts`）。`id`：按配对算的账号编号；
/// `aid`：账号摘要（Acct::aid：有这个 Team 的盐时才有）；`cost`：账号的折合金额（cost_of）。外面的 `cost` 是这台电脑的
/// 折合金额那几样（没带账号的折合金额时是 false），`team` 是这个配对所在的 Team。fit：带多少（太长时）
fn doc_for(p: &[u8], accts: &[&Acct], cx: &Ctx, fit: Fit) -> Dict {
    let list = List::new();
    for a in accts.iter().take(fit.n) {
        let row = a.row.copy();
        row.set("id", a.tag(p));
        if let Some(aid) = a.aid(cx.salt) {
            row.set("aid", aid);
        }
        if !fit.weeks {
            row.set("weeks", V::None);
            row.pop("weeks_groups");
            row.pop("ss");
            row.pop("act");
        }
        match (&a.cost, fit.cost) {
            (Some([full, _, _, _]), CostFit::Full) => row.set("cost", full),
            (Some([_, lean, _, _]), CostFit::NoDeviceTokens) => row.set("cost", lean),
            (Some([_, _, plain, _]), CostFit::NoTokens) => row.set("cost", plain),
            (Some([_, _, _, brief]), CostFit::Brief) => row.set("cost", brief),
            _ => {}
        }
        // 「恢复默认别名」能改回哪几个 Team 给的别名（远程管理用：只给能管理的手机，别的手机看不到这个账号在别的 Team 里叫什么）
        if cx.manage && !a.aliases.is_empty() {
            let l = List::new();
            for x in &a.aliases {
                let e = dict! { "id" => team_tag(p, &x.tid), "name" => x.name.as_str(), "alias" => x.alias.as_str() };
                if x.same {
                    e.set("same", true);
                }
                if x.locked {
                    e.set("locked", true);
                }
                l.push(e);
            }
            row.set("team_aliases", l);
        }
        // 时区跟出口开没开（远程管理的 exit_tz 照它切换）：同样只给能管理的手机
        if let Some(on) = a.tz.filter(|_| cx.manage) {
            row.set("tz", on);
            // 打开它的浏览器、App 前会问的那一句（对得上的、说不准的不写）
            if let Some((said, muted)) = &a.tz_diff {
                let e = dict! { "t" => said.as_str() };
                if *muted {
                    e.set("muted", true);
                }
                row.set("tz_diff", e);
            }
        }
        // 账号浏览器的资料（远程管理的 browser_backup / browser_restore 照它请）：同样只给能管理的手机；一个账号几百字节，不在少放的先后里
        if let Some(b) = a.browser.as_ref().filter(|_| cx.manage) {
            row.set("browser", b);
        }
        // 能请这台电脑检测模型（远程管理的 fingerprint）：同样只给能管理的手机；结论（fp）哪台手机都给
        if a.fp_can && cx.manage {
            row.set("fp_can", true);
        }
        // 为什么不能在这台电脑上检测：Team 给的账号只在管理员设备上检测（哪台手机都给：不能远程管理的手机也照它说该在哪里检测）
        if a.fp_admin {
            row.set("fp_why", "admin");
        }
        // Team 不再分配、还没定删除还是保留（远程管理的 team_rm / team_keep 照它问；del：这台电脑能删）：同样只给能管理的手机；
        // Team 用按配对算的编号。能续接会话的手机也要知道是哪几个（续接时不列它们），只给编号：哪个 Team、能不能删用不着
        if let Some((tid, name)) = a.dropped.as_ref().filter(|_| cx.manage || cx.resume) {
            let e = dict! { "id" => team_tag(p, tid) };
            if cx.manage {
                e.set("del", true);
            }
            if cx.manage && !name.is_empty() {
                e.set("name", name.as_str());
            }
            row.set("dropped", e);
        }
        list.push(row);
    }
    let d = dict! { "v" => 1, "machine" => cx.machine, "accounts" => list };
    if !fit.weeks {
        // 太长，没带每周用量：手机照它说一声，不说成还没有记录
        d.set("weeks", false);
    }
    if let Some(m) = cx.cost {
        if fit.cost == CostFit::Off {
            // 太长，没带折合金额：同上
            d.set("cost", false);
        } else {
            let c = m.base.copy();
            if fit.cost == CostFit::Brief {
                c.set("brief", true);
            }
            // 「无法识别账号」（3.9.13 起手机不算进合计，3.9.8～3.9.12 的算进了）、不在账号表里的账号（算进合计）：太长时和账号的一样少放
            // （Brief 时没有按模型的）
            if let Some(o) = &m.orphan {
                c.set("orphan", o[level(fit.cost)].clone());
            }
            let removed = removed_doc(&m.removed, cx.salt, fit.cost);
            if !removed.is_empty() {
                c.set("removed", removed);
            }
            // 会话用量：太长时最先去掉（false：手机照它说一声，不说成没有会话），按金额挑的那一份比最后使用的那一份先去掉
            // （它是 false 时手机按金额看只排得了最后使用的那几个，照它说一声）。两份都是空的时都不写
            let (list, by_usd) = (sessions_doc(p, accts, cx.sessions, cx.resume), sessions_doc(p, accts, cx.by_usd, cx.resume));
            if !list.is_empty() || !by_usd.is_empty() {
                match fit.sessions {
                    SessFit::Both => {
                        c.set("sessions", list);
                        c.set("sessions_by_usd", by_usd);
                    }
                    SessFit::Recent => {
                        c.set("sessions", list);
                        c.set("sessions_by_usd", false);
                    }
                    SessFit::Map | SessFit::Off => c.set("sessions", false),
                }
            }
            d.set("cost", c);
        }
    }
    if let Some(t) = cx.team {
        d.set("team", t);
    }
    if let Some(r) = cx.relay {
        d.set("relay", if cx.manage { r.clone() } else { relay_plain(r) });
    }
    if let Some(h) = cx.host {
        d.update(h);
        if !fit.weeks {
            d.pop("act"); // 实际模型里无法识别账号的：和账号的一起去掉
        }
    }
    if fit.cost != CostFit::Off {
        if let Some(rk) = cx.risk.and_then(|r| host_risk_of(p, accts, r)) {
            d.set("risk", rk);
        }
        if let Some(cm) = cx.cemetery.and_then(|c| host_cemetery_of(p, accts, c)) {
            d.set("cemetery", cm);
        }
    }
    if let Some(r) = cx.reviewer {
        d.set("reviewer", reviewer_of(p, accts, r));
    }
    if let Some(all) = cx.reviewers {
        let each = Dict::new();
        for (tool, r) in all.items() {
            if let Some(r) = r.as_dict() {
                each.set(&*far::clean(&tool, 16), reviewer_of(p, accts, &r));
            }
        }
        d.set("reviewers", each);
    }
    // 评审导图：会话用量都去掉了还放不下才去掉（false：手机照它说一声）；没有评审过的不写
    let reviews = reviews_doc(p, accts, cx.reviews, cx.resume);
    if !reviews.is_empty() {
        d.set("reviews", if fit.sessions == SessFit::Off { V::Bool(false) } else { V::List(reviews) });
    }
    if !cx.allow.is_empty() {
        d.set("allow", cx.allow);
    }
    if cx.resume {
        d.set("resume", true);
    }
    if cx.manage {
        d.set("manage", true);
        // 有账号能指定机型、系统（browser.pick）的才带：50 款，JSON 约六千字节、压过的不到一千，不在少放的先后里
        if let Some(m) = cx.macs.filter(|_| accts.iter().any(|a| a.can_pick())) {
            d.set("browser_macs", m);
        }
        // 能一键备份、一起开关自动同步（ops.rs 的 BrowserBackupAll、BrowserSync，4.1.1 起）：手机照它给「所有账号的浏览器」那一页
        if accts.iter().any(|a| a.has_browser()) {
            d.set("browser_all", true);
            // 「全部同步」和「全部备份」分开（ops.rs 的 BrowserSyncNow，4.1.2 起）：没有它的旧电脑只有「全部备份并同步」
            d.set("browser_now", true);
            // 一个账号的「立即同步」（带着账号的 BrowserSyncNow，4.1.12 起）：以前的电脑不看带没带账号，一律一起同步，没有它的手机不给这一项
            d.set("browser_now_one", true);
        }
    }
    if fit.n < accts.len() {
        d.set("more", accts.len() - fit.n);
    }
    d
}

/// 封好的那一份和它的摘要（不算放的时间：没变就不用再放）。太长（服务器不收）时一级一级少放：先不带设备那几行按模型的 token，
/// 再不带按金额挑的会话（设备的 token 再带上试一次），再不带会话用量（同上），再不带评审导图（同上），再不带折合金额里每一项、每个模型的 token，
/// 再不带按模型、按设备的，再不带每周用量（连同远程会话各花了多少：ss、实际模型：act），再不带折合金额，最后少放账号（放得下的最多几个：压过的长短
/// 跟着账号的个数涨，二分着找）；一个都放不下是 None
fn seal_doc(p: &[u8], pid: &str, accts: &[&Acct], cx: &Ctx, now: f64) -> R<Option<(Dict, String)>> {
    seal_within(p, pid, accts, cx, now, STATUS_BLOB)
}

/// seal_doc，密文最多 limit 个字符（测试用小一点的上限：压过的长短跟着内容走，要很多压不小的数据才到得了 STATUS_BLOB）
fn seal_within(p: &[u8], pid: &str, accts: &[&Acct], cx: &Ctx, now: f64, limit: usize) -> R<Option<(Dict, String)>> {
    let all = accts.len();
    let fit = |weeks, cost, n| Fit { weeks, cost, n, sessions: SessFit::Off };
    let seal = |f: Fit| -> R<Option<(Dict, String)>> {
        let doc = doc_for(p, accts, cx, f);
        let sum = sha256_hex(json::dumps(&V::Dict(doc.copy()), json::Fmt::new().compact()));
        doc.set("at", now.floor() as i64);
        let blob = crypto::status_seal(p, pid, &doc)?;
        Ok(blob.str("c").is_some_and(|c| c.len() <= limit).then_some((blob, sum)))
    };
    for f in [
        Fit { weeks: true, cost: CostFit::Full, n: all, sessions: SessFit::Both },
        Fit { weeks: true, cost: CostFit::NoDeviceTokens, n: all, sessions: SessFit::Both },
        Fit { weeks: true, cost: CostFit::Full, n: all, sessions: SessFit::Recent },
        Fit { weeks: true, cost: CostFit::NoDeviceTokens, n: all, sessions: SessFit::Recent },
        Fit { weeks: true, cost: CostFit::Full, n: all, sessions: SessFit::Map },
        Fit { weeks: true, cost: CostFit::NoDeviceTokens, n: all, sessions: SessFit::Map },
        fit(true, CostFit::Full, all),
        fit(true, CostFit::NoDeviceTokens, all),
        fit(true, CostFit::NoTokens, all),
        fit(true, CostFit::Brief, all),
        fit(false, CostFit::Brief, all),
    ] {
        if let Some(x) = seal(f)? {
            return Ok(Some(x));
        }
    }
    let (mut lo, mut hi, mut best) = (0, all, None);
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        match seal(fit(false, CostFit::Off, mid))? {
            Some(x) => {
                best = Some(x);
                lo = mid + 1;
            }
            None if mid == 0 => break,
            None => hi = mid - 1,
        }
    }
    Ok(best)
}

fn window_text(slot: &str) -> &'static str {
    if slot == "five_hour" {
        "5 小时"
    } else {
        "本周"
    }
}

/// 几点（今天的只写时间）
fn when(t: f64, now: f64) -> String {
    if strftime_local("%Y%m%d", t) == strftime_local("%Y%m%d", now) {
        strftime_local("%H:%M", t)
    } else {
        strftime_local("%m-%d %H:%M", t)
    }
}

/// 一条额度的通知（封给手机的，docs/dev/push.md「额度的通知」）：`kind` 是 usage，`event` 是 used_up（用完了，马上推）或者 back
/// （恢复了，服务器到点推）。手机照 window、resets_epoch 自己写字（它那里的时区，和 App 里一样的说法）；title、subtitle、body 是给认不出
/// 这几项的看的
fn usage_note(
    id: &str,
    a: &Acct,
    atag: &str,
    aid: Option<String>,
    machine: &str,
    slot: &str,
    resets: Option<f64>,
    back: bool,
    now: f64,
) -> Dict {
    let (title, body) = if back {
        ("额度恢复了", format!("{}的额度恢复了，可以接着用了", window_text(slot)))
    } else {
        let at = resets.map(|r| format!("，{} 恢复", when(r, now))).unwrap_or_default();
        ("额度用完了", format!("{}的额度用完了{at}", window_text(slot)))
    };
    let d = dict! {
        "v" => 1, "id" => id, "kind" => "usage", "event" => if back { "back" } else { "used_up" },
        "at" => if back { resets.unwrap_or(now) } else { now }.floor() as i64,
        "account" => atag, "tool" => a.tool.as_str(), "name" => a.name.as_str(), "machine" => machine, "window" => slot,
        "resets_epoch" => resets.map_or(V::None, V::Float),
        "title" => title, "subtitle" => format!("{} · {}", a.name, a.label), "body" => body,
    };
    if let Some(aid) = aid {
        d.set("aid", aid);
    }
    d
}

/// 一个账号触发 SafeGuard 以后要提醒的：哪一次（最近一次该弹通知的那一次的时间，risk/safeguard.rs 的 `Backoff::alert`）、建议停到什么时候
/// （过了的、关着提醒的是 None）、今天第几次
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slow {
    alert: f64,
    until: Option<f64>,
    today: i64,
}

/// 快照里账号的 safeguard；没触发过的是 None
fn slow_down(g: &Dict, now: f64) -> Option<Slow> {
    let until = g.dict("pause").and_then(|p| number(&p, "until_epoch")).filter(|t| *t > now);
    let today = number(g, "today").map_or(0, |n| n.clamp(0.0, 1e9) as i64);
    Some(Slow { alert: number(g, "alert_epoch")?, until, today })
}

/// 触发 SafeGuard 的，这一轮要推的：第几个账号、记在 noted 里的键、建议停到什么时候。推过的接着记在 keep 里：同一次的不再推，建议停的时候过了
/// 也记着（再触发时不一定要弹，那时说的还是这一次）
fn slow_plan(p: &[u8], accts: &[&Acct], noted: &Dict, keep: &Dict) -> Vec<(usize, String, f64)> {
    let mut out = Vec::new();
    for (i, a) in accts.iter().enumerate() {
        let Some(s) = &a.slow else { continue };
        let key = format!("{}/safeguard", a.tag(p));
        match (number(noted, &key).filter(|t| *t >= s.alert - 0.5), s.until) {
            (Some(t), _) => keep.set(key.as_str(), t),
            (None, Some(until)) => out.push((i, key, until)),
            (None, None) => {}
        }
    }
    out
}

/// 触发 SafeGuard 的通知的编号：同一个 Team 里几台电脑说的是同一次时一样（经 Team 对过次数的都会推），手机上只剩一条
fn slow_id(p: &[u8], salt: Option<&str>, aid: Option<&str>, atag: &str, alert: f64) -> String {
    let ms = ((alert * 1000.0).round() as i64).to_string();
    match (salt, aid) {
        (Some(salt), Some(aid)) => tag(salt.as_bytes(), &["safeguard", aid, &ms]),
        _ => tag(p, &["safeguard", atag, &ms]),
    }
}

/// 会话编号的位置上写的：触发 SafeGuard 的通知和会话无关
const NO_SESSION: &str = "00000000000000000000000000000000";

/// 触发 SafeGuard 的通知（封给手机的，docs/dev/push.md「触发 SafeGuard 的通知」）。写成会话里的通知那样（没有 `kind`，`sid` 是空的那一个）、另带
/// `safeguard`：手机照 `safeguard` 自己写字、点了打开那个账号；旧版的 App 不认它，照 title、subtitle、body 显示（写了 `kind` 的它解不开，
/// 只剩固定的那一句）
fn slow_note(id: &str, a: &Acct, atag: &str, aid: Option<String>, machine: &str, today: i64, until: f64, now: f64) -> Dict {
    let about =
        dict! { "account" => atag, "tool" => a.tool.as_str(), "name" => a.name.as_str(), "today" => today, "until_epoch" => until };
    if let Some(aid) = aid {
        about.set("aid", aid);
    }
    dict! {
        "v" => 1, "id" => id, "sid" => NO_SESSION, "at" => now.floor() as i64, "machine" => machine, "safeguard" => about,
        "title" => "触发了 SafeGuard", "subtitle" => format!("{} · {}", a.name, a.label),
        "body" => format!("{}建议停到 {} 再用", nth_today(today), until_text((until * 1000.0) as i64, now)),
    }
}

/// 和哪个会话、哪个账号都无关的一条通知（定时任务没开始：schedule/run.rs）推给能看这台机器的手机。写成触发 SafeGuard 的那样（没有 `kind`、没有会话）：
/// 哪一版的 App 都照 title、subtitle、body 显示，服务器不用更新；手机上归「额度、SafeGuard 通知」那个开关。what 是哪一件事（同一件事的编号一样，
/// 手机上只留一条）；note：给这个配对的怎么写（会话走哪台服务器、配对的密钥：看不到的账号不说是哪个，schedule/phone.rs）。没推成的不再推
pub fn note_phones(what: &str, note: impl Fn(HubKind, &[u8]) -> local::Note) -> R<()> {
    let (machine, now) = (peers::machine_name(), time());
    for peer in peers::load().iter().filter(|p| p.web && p.incoming != Incoming::None) {
        let (Some(p), Ok(srv)) = (peers::secret(&peer.pid), relay::server_of(peer.hub)?) else { continue };
        let (id, n) = (tag(&p, &["schedule", what]), note(peer.hub, &p));
        let doc = dict! {
            "v" => 1, "id" => id.as_str(), "sid" => NO_SESSION, "at" => now.floor() as i64, "machine" => machine.as_str(),
            "title" => n.title.as_str(), "subtitle" => n.subtitle.as_str(), "body" => n.body.as_str(),
        };
        let sealed = crypto::note_seal(&p, &peer.pid, &doc)?;
        let _ = srv.post("push_note", &dict! { "pid" => peer.pid.as_str(), "id" => id, "note" => sealed }, TIMEOUT)?;
    }
    Ok(())
}

/// 新用完的一个额度窗口（这一轮要推的）
struct Fresh {
    acct: usize,
    slot: &'static str,
    resets: Option<f64>,
    /// 记在 noted 里的键（账号编号/窗口）和这一轮的时间（重置时间，不知道是 0）
    key: String,
    anchor: f64,
    id: String,
}

/// 到点再推的一条（额度恢复的那一刻）
struct Back {
    at: f64,
    acct: usize,
    slot: &'static str,
    /// 服务器上这一项的位置（同一个账号的同一个窗口一直是它）、这条通知的编号
    place: String,
    id: String,
}

/// 这一轮给一个配对要做的：推过的里面还要记着的（`keep`）、新用完的（`fresh`，推成了再记上）、到点再推的（`back`，先到点的在前，
/// 最多 LATER_MAX 条）。noted 是上次记下的 `{账号编号/窗口: 这一轮的时间}`
fn plan(p: &[u8], accts: &[&Acct], noted: &Dict, now: f64) -> (Dict, Vec<Fresh>, Vec<Back>) {
    let keep = Dict::new();
    // 推过的：过了重置时间一天才忘掉（这期间同一轮的不再推）；不知道什么时候重置的只在还用完着时记着（下面）
    for (k, v) in noted.items() {
        if v.as_num().is_some_and(|at| at > 0.0 && now - at < FORGET) {
            keep.set(k, v);
        }
    }
    let (mut fresh, mut back) = (Vec::new(), Vec::new());
    for (i, a) in accts.iter().enumerate() {
        let atag = a.tag(p);
        for (slot, resets) in &a.used {
            let key = format!("{atag}/{slot}");
            let r = resets.unwrap_or(0.0);
            let prev = noted.get(&key).and_then(|v| v.as_num());
            let anchor = match prev {
                Some(x) if (x - r).abs() < SAME_ROUND => x,
                _ => r,
            };
            let round = (anchor as i64).to_string();
            if prev == Some(anchor) {
                keep.set(key.as_str(), anchor);
            } else {
                fresh.push(Fresh { acct: i, slot, resets: *resets, id: tag(p, &["used", &atag, slot, &round]), key, anchor });
            }
            // 服务器只收 LATER_SPAN 以内的（本周的最多 7 天以后）
            if let Some(at) = resets.filter(|at| *at > now && *at < now + LATER_SPAN as f64 - 60.0) {
                back.push(Back {
                    at,
                    acct: i,
                    slot,
                    place: tag(p, &["slot", &atag, slot]),
                    id: tag(p, &["back", &atag, slot, &round]),
                });
            }
        }
    }
    back.sort_by(|a, b| a.at.total_cmp(&b.at));
    back.truncate(LATER_MAX);
    (keep, fresh, back)
}

/// 服务器不认这一种请求（3.7.5 以前的，或者没开中转）
fn old_server(f: &Fault) -> bool {
    f.code == 404 && f.error == "not_found"
}

/// 这一轮给一个配对的：放状态（变了，或者上次放的超过 EVERY 了）、推新用完的额度。st 是这台机器记着的这个配对的那一项（改在它上面）
fn publish_peer(srv: &Server, peer: &Peer, p: &[u8], accts: &[&Acct], cx: &Ctx, now: f64, st: &Dict) -> R<()> {
    if number(st, "old").is_some_and(|t| (0.0..OLD_AGAIN).contains(&(now - t))) {
        return Ok(()); // 这台服务器还不认：过一阵再试
    }
    let pid = peer.pid.as_str();
    let (salt, machine) = (cx.salt, cx.machine);
    let aid = |a: &Acct| salt.and_then(|s| far::aid_of(s, &a.tool, &a.key));
    let (keep, fresh, back) = plan(p, accts, &st.dict("noted").unwrap_or_default(), now);
    let Some((blob, sum)) = seal_doc(p, pid, accts, cx, now)? else { return Ok(()) };
    let later = List::new();
    let mut ids = Vec::new();
    for b in &back {
        let a = accts[b.acct];
        let note = crypto::note_seal(p, pid, &usage_note(&b.id, a, &a.tag(p), aid(a), machine, b.slot, Some(b.at), true, now))?;
        later.push(dict! { "slot" => b.place.as_str(), "at" => b.at, "id" => b.id.as_str(), "note" => note });
        ids.push(format!("{}:{}", b.id, b.at as i64));
    }
    let sum = sha256_hex(format!("{sum}|{}", ids.join(",")));
    let put = number(st, "put");
    if st.str("sum").as_deref() != Some(sum.as_str()) || put.is_none_or(|t| !(0.0..EVERY).contains(&(now - t))) {
        match srv.post("status_put", &dict! { "pid" => pid, "blob" => blob, "later" => later }, TIMEOUT)? {
            Ok(_) => {
                st.set("sum", sum);
                st.set("put", now);
                st.pop("old");
            }
            Err(f) if old_server(&f) => {
                st.set("old", now);
                return Ok(());
            }
            Err(_) => return Ok(()), // 下一轮再放（推过的照旧记着）
        }
    }
    for f in fresh {
        let a = accts[f.acct];
        let note = crypto::note_seal(p, pid, &usage_note(&f.id, a, &a.tag(p), aid(a), machine, f.slot, f.resets, false, now))?;
        match srv.post("push_note", &dict! { "pid" => pid, "id" => f.id.as_str(), "note" => note }, TIMEOUT)? {
            // 手机没要额度的通知、服务器没开推送（sent 是 false）也记上：之后打开了，也不补推以前用完的
            Ok(_) => keep.set(f.key.as_str(), f.anchor),
            Err(e) if old_server(&e) => {
                st.set("old", now);
                break;
            }
            Err(_) => {} // 下一轮再推
        }
    }
    // 触发 SafeGuard 的：一样推成了才记上
    for (i, key, until) in slow_plan(p, accts, &st.dict("noted").unwrap_or_default(), &keep) {
        let (a, atag) = (accts[i], accts[i].tag(p));
        let Some(s) = &a.slow else { continue };
        let id = slow_id(p, salt, aid(a).as_deref(), &atag, s.alert);
        let note = crypto::note_seal(p, pid, &slow_note(&id, a, &atag, aid(a), machine, s.today, until, now))?;
        match srv.post("push_note", &dict! { "pid" => pid, "id" => id, "note" => note }, TIMEOUT)? {
            Ok(_) => keep.set(key, s.alert),
            Err(e) if old_server(&e) => {
                st.set("old", now);
                break;
            }
            Err(_) => {} // 下一轮再推
        }
    }
    st.set("noted", keep);
    Ok(())
}

/// 不让接入这台机器了：放一份空的（`off`）盖掉原来的、到点再推的也都拿掉。true：盖掉了（或者服务器上本来就没有）
fn retract(srv: &Server, peer: &Peer, p: &[u8], machine: &str, now: f64) -> R<bool> {
    let doc = dict! { "v" => 1, "machine" => machine, "accounts" => List::new(), "off" => true, "at" => now.floor() as i64 };
    let blob = crypto::status_seal(p, &peer.pid, &doc)?;
    Ok(match srv.post("status_put", &dict! { "pid" => peer.pid.as_str(), "blob" => blob, "later" => List::new() }, TIMEOUT)? {
        Ok(_) => true,
        Err(f) => f.code == 404, // 服务器不认、上面没有这个配对：也就没有要盖掉的
    })
}

fn state_file() -> String {
    path::join(&local::dir(), "status.json")
}

/// 这台机器记着的：`{"v": 1, "pids": {配对编号: {"sum", "put", "old", "noted"}}}`
fn load_state() -> Dict {
    let d = fs::load_quiet(&state_file()).and_then(|v| v.as_dict()).filter(|d| d.get("v").and_then(|v| v.as_int()) == Some(1));
    let d = d.unwrap_or_else(|| dict! { "v" => 1 });
    if d.dict("pids").is_none() {
        d.set("pids", Dict::new());
    }
    d
}

/// 放一轮：每个手机的配对各一份
fn publish(now: f64) -> R<()> {
    let state = load_state();
    let pids = state.dict("pids").expect("load_state 保证了");
    let peers = peers::load();
    // 配对表里没有了的：忘掉（服务器上的，取消配对时 pair_drop 一起删了）
    for k in pids.keys() {
        if !peers.iter().any(|p| p.web && *p.pid == *k) {
            pids.pop(&k);
        }
    }
    let phones: Vec<&Peer> = peers.iter().filter(|p| p.web && (p.incoming != Incoming::None || pids.has(&p.pid))).collect();
    if !phones.is_empty() {
        let machine = peers::machine_name();
        let snap = if phones.iter().any(|p| p.incoming != Incoming::None) { Some(gui_snapshot_for_phone()?) } else { None };
        let mut accts = snap.as_ref().map_or_else(Vec::new, |s| accounts(s, now));
        if accts.iter().any(|a| a.api) {
            api_aids(&mut accts, crate::cmd::hub::hubs()?.first().map(|h| h.salt()).as_deref());
        }
        let cost = snap.as_ref().and_then(cost_meta);
        let sessions = snap.as_ref().filter(|_| cost.is_some()).map_or_else(Vec::new, |s| sessions_of(s, now));
        let by_usd = snap.as_ref().filter(|_| cost.is_some()).map_or_else(Vec::new, |s| sessions_by_usd_of(s, now));
        let reviews = snap.as_ref().map_or_else(Vec::new, |s| reviews_of(s, now));
        let sw = Switches::of(fs::load_quiet(&crate::core::base::CFG).and_then(|c| c.as_dict()).as_ref());
        // Mac App 看得到的那几样：App 开着才给（watched）。端口的问题照记着的实况（查在放完以后，live_refresh）
        let watched = snap.is_some() && watched();
        let live = if watched { live_now(&state, now) } else { Live::default() };
        for a in &accts {
            let tag = live_tag(&a.tool, &a.key);
            if let Some((_, st)) = live.ports.iter().find(|(t, _)| *t == tag) {
                a.row.set("port", st.as_str());
            }
        }
        let mut extra = if watched { poll_problems() } else { Vec::new() };
        if live.core_down {
            extra.push(("core_down".to_string(), String::new()));
        }
        let (update, android) = (update_of(now), android_of());
        let host = snap.as_ref().map(|s| host_of(s, sw, &extra, update.as_deref(), android.as_deref()));
        let reviewer = snap.as_ref().and_then(|s| s.dict("config")).and_then(|c| c.dict("reviewer"));
        let reviewers = snap.as_ref().and_then(|s| s.dict("config")).and_then(|c| c.dict("reviewers"));
        let risk = snap.as_ref().and_then(|s| s.dict("risk"));
        let cemetery = snap.as_ref().and_then(|s| s.dict("cemetery"));
        let macs = accts.iter().any(Acct::can_pick).then(crate::cmd::browser::config::catalog_doc);
        let mut hubs: Vec<HubKind> = Vec::new();
        for p in &phones {
            if !hubs.contains(&p.hub) {
                hubs.push(p.hub);
            }
        }
        for hub in hubs {
            let Ok(srv) = relay::server_of(hub)? else { continue };
            let salt = far::team_salt(hub);
            let team = snap.as_ref().and_then(|s| team_of(s, hub));
            let relay = snap.as_ref().and_then(|s| relay_of(s, hub));
            let mine: Vec<&Acct> = accts.iter().filter(|a| a.hub == Some(hub)).collect();
            let cemetery = cemetery.as_ref().map(|c| cemetery_for(c, hub, relay::home_hub() == Some(hub)));
            for peer in phones.iter().filter(|p| p.hub == hub) {
                let Some(secret) = peers::secret(&peer.pid) else { continue };
                if peer.incoming == Incoming::None {
                    if retract(&srv, peer, &secret, &machine, now)? {
                        pids.pop(&peer.pid);
                    }
                    continue;
                }
                let cx = Ctx {
                    salt: salt.as_deref(),
                    machine: &machine,
                    cost: cost.as_ref(),
                    team: team.as_ref(),
                    relay: relay.as_ref(),
                    host: host.as_ref(),
                    reviewer: reviewer.as_ref(),
                    reviewers: reviewers.as_ref(),
                    macs: macs.as_ref(),
                    allow: peer.incoming.word(),
                    manage: peer.manages(),
                    resume: peer.resumes(),
                    sessions: &sessions,
                    by_usd: &by_usd,
                    reviews: &reviews,
                    risk: risk.as_ref(),
                    cemetery: cemetery.as_ref(),
                };
                let st = pids.dict(&peer.pid).unwrap_or_default();
                publish_peer(&srv, peer, &secret, &mine, &cx, now, &st)?;
                pids.set(peer.pid.as_str(), st);
            }
        }
    }
    if pids.is_empty() && !path::exists(&state_file()) {
        return Ok(());
    }
    local::ensure_dir()?;
    fs::save_json(&state_file(), &V::Dict(state), Some(0o600), true)
}

/// `remote-status [--after 秒]`（bash 的 `_remote-status`，status_kick 在后台起的）：放一轮账号的状态、推新用完的额度。同时只有一个
/// 在跑：跑着的时候又有人叫（`status.again`），它跑完再来一轮。`--after`：先等这么久（`status_kick_after`）。出什么错都安静地
/// 退出（下次再来）
pub fn cmd_remote_status(args: &[String]) -> R<()> {
    arity("cmd_remote_status", args, 0, 2)?;
    if let [flag, secs] = args {
        if flag == "--after" {
            std::thread::sleep(std::time::Duration::from_secs(secs.parse::<u64>().unwrap_or(0).min(3600)));
        }
    }
    let Ok(d) = local::ensure_dir() else { return Ok(()) };
    let again = path::join(&d, "status.again");
    let touch = || std::fs::OpenOptions::new().append(true).create(true).open(&again).map(drop);
    loop {
        if touch().is_err() {
            return Ok(());
        }
        let Ok(lock) = std::fs::OpenOptions::new().append(true).create(true).open(path::join(&d, "status.lock")) else {
            return Ok(());
        };
        if !flock(&lock, libc::LOCK_EX | libc::LOCK_NB) {
            return Ok(()); // 在跑的那个看到 status.again 会再来一轮
        }
        while path::exists(&again) {
            let _ = std::fs::remove_file(&again);
            if let Err(e) = publish(time()) {
                e.swallowed();
            }
            // 端口池的实况该查了：先放上面这一轮（问路由器要几秒），查完和记着的不一样再放一轮
            if live_refresh(time()) {
                let _ = touch();
            }
        }
        drop(lock);
        // 放开锁的这一刻又有人叫、它没拿到锁就走了：接着来
        if !path::exists(&again) {
            return Ok(());
        }
    }
}

/// 有手机配对时在后台放一轮账号的状态（查完用量、配好一个手机、改了它能不能接入以后）。静默
pub fn status_kick() {
    status_kick_after(0.0);
}

/// `status_kick`，等 wait 秒再放（状态栏的命令限着频率叫：被挡住的那一次排到一分钟以后，到时候放的是那时的状态，meter/claude.rs 的
/// `due_kick`）
pub fn status_kick_after(wait: f64) {
    let peers = peers::load();
    if !peers.iter().any(|p| p.web) {
        return;
    }
    let stated = || load_state().dict("pids").is_some_and(|d| !d.is_empty());
    if peers.iter().any(|p| p.web && p.incoming != Incoming::None) || stated() {
        let secs = wait.ceil().clamp(0.0, 3600.0) as u64;
        if secs == 0 {
            spawn_background(&["_remote-status"]);
        } else {
            spawn_background(&["_remote-status", "--after", &secs.to_string()]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const P: [u8; 32] = [7; 32];
    const NOW: f64 = 1_794_000_000.0;

    fn w(util: f64, resets: Option<f64>) -> V {
        V::Dict(
            dict! { "utilization" => util, "resets_epoch" => resets.map_or(V::None, V::Float), "reset" => false, "resets_at" => "x" },
        )
    }

    fn acct(five: V, week: V) -> Dict {
        dict! {
            "key" => "工作(alice@example.com)", "id" => "alice@example.com", "name" => "工作", "kind" => "oauth", "login" => "logged_in",
            "plan" => "Max", "plan_tier" => "20x", "app" => dict! { "running" => false }, "cli" => dict! { "running" => true },
            "badge" => dict! { "label" => "工", "color" => "#30A46C" },
            "usage" => dict! {
                "account" => "alice@example.com", "email" => "alice@example.com", "key" => "工作(alice@example.com)",
                "source" => "cache", "fetched_epoch" => NOW - 60.0, "stale" => false, "error" => "出口端口 7901 不通", "error_code" => V::None,
                "five_hour" => five, "seven_day" => week, "model_scoped" => V::List(List::new()), "use_first" => V::None,
            },
            "usage_weeks" => V::None,
        }
    }

    fn agy(buckets: Vec<V>) -> Dict {
        let a = acct(V::None, V::None);
        let u = a.dict("usage").unwrap();
        u.pop("five_hour");
        u.pop("seven_day");
        u.set(
            "quota_groups",
            V::List(List::from_vec(vec![V::Dict(
                dict! { "name" => "Gemini models", "buckets" => V::List(List::from_vec(buckets)) },
            )])),
        );
        a
    }

    fn bucket(slot: &str, util: f64, resets: f64) -> V {
        V::Dict(
            dict! { "slot" => slot, "disabled" => false, "utilization" => util, "resets_epoch" => resets, "reset" => false, "remaining_amount" => V::None },
        )
    }

    #[test]
    fn what_counts_as_used_up() {
        let r = Some(NOW + 3600.0);
        assert_eq!(exhausted(&acct(w(99.5, r), w(40.0, r)), NOW), vec![("five_hour", r)], "四舍五入到 100% 算用完");
        assert!(exhausted(&acct(w(99.4, r), w(40.0, r)), NOW).is_empty(), "99%：快用完了，没用完");
        assert_eq!(exhausted(&acct(w(100.0, r), w(100.0, None)), NOW), vec![("five_hour", r), ("seven_day", None)], "5 小时在前");
        assert!(exhausted(&acct(w(100.0, Some(NOW - 1.0)), V::None), NOW).is_empty(), "过了重置时间：已经恢复了");
        let a = acct(w(100.0, r), V::None);
        a.dict("usage").unwrap().dict("five_hour").unwrap().set("reset", true);
        assert!(exhausted(&a, NOW).is_empty(), "reset：已经重置过了");
        let a = acct(w(100.0, r), V::None);
        a.dict("usage").unwrap().set("stale", true);
        assert_eq!(exhausted(&a, NOW).len(), 1, "数据旧不旧不看：没到重置时间不会降下来");
        for (k, v) in [("login", V::from("logged_out")), ("login", V::from("email_mismatch")), ("login", V::from("api"))] {
            let a = acct(w(100.0, r), V::None);
            a.set(k, v);
            assert!(exhausted(&a, NOW).is_empty(), "没登录的不说额度");
        }
        let a = acct(w(100.0, r), V::None);
        a.dict("usage").unwrap().set("error_code", "auth");
        assert!(exhausted(&a, NOW).is_empty(), "登录失效：只说登录失效");
        let a = acct(w(100.0, r), V::None);
        a.dict("usage").unwrap().set("source", "none");
        assert!(exhausted(&a, NOW).is_empty());
        let a = acct(V::None, V::None);
        a.dict("usage")
            .unwrap()
            .set("model_scoped", V::List(List::from_vec(vec![V::Dict(dict! { "name" => "Sonnet", "utilization" => 100.0 })])));
        assert!(exhausted(&a, NOW).is_empty(), "模型级的窗口不算");
        let a = acct(w(100.0, r), V::None);
        a.set("usage", V::None);
        assert!(exhausted(&a, NOW).is_empty());
    }

    /// 同一个 Team 里别的设备查到、同步来的额度（usage/sync.rs）：说是哪台查的；这台电脑上没登录也给，自己查的不写 by
    #[test]
    fn usage_asked_elsewhere() {
        let a = acct(w(41.0, None), V::None);
        let by = |a: &Dict| row_of(a, "claude", "工作").dict("usage").unwrap().str("by").map(|s| s.to_string());
        assert_eq!(by(&a), None);
        a.set("login", "logged_out");
        a.dict("usage").unwrap().set("by", format!("mi\x1b[31mni{}", "x".repeat(60)));
        let said = by(&a).expect("写着是哪台设备");
        assert!(said.starts_with("mi") && said.chars().count() <= 48 && !said.chars().any(|c| c.is_control()), "{said:?}");
        assert!(exhausted(&acct(w(100.0, None), V::None), NOW).len() == 1 && exhausted(&a, NOW).is_empty());
        // usage_sync：没登录、经 Team 同步的才写（还没有额度时手机照它说）
        let sync = |a: &Dict| flag(&row_of(a, "claude", "工作"), "usage_sync");
        assert!(!sync(&a), "不经 Team 同步的不写");
        a.set("can", dict! { "devices" => true });
        a.set("usage", V::None);
        assert!(sync(&a));
        a.set("login", "logged_in");
        assert!(!sync(&a), "登录着的自己查");
    }

    #[test]
    fn antigravity_counts_the_least_used_group() {
        let (r1, r2) = (NOW + 600.0, NOW + 1200.0);
        let a = agy(vec![bucket("five_hour", 100.0, r1), bucket("five_hour", 40.0, r1)]);
        assert!(exhausted(&a, NOW).is_empty(), "一组用完了，别的组的模型照样能用");
        let a = agy(vec![bucket("five_hour", 100.0, r2), bucket("five_hour", 100.0, r1), bucket("seven_day", 100.0, r2)]);
        assert_eq!(exhausted(&a, NOW), vec![("five_hour", Some(r1)), ("seven_day", Some(r2))], "都用完了：先重置的那个");
        let a = agy(vec![bucket("five_hour", 100.0, r1), bucket("five_hour", 10.0, NOW - 5.0)]);
        assert!(exhausted(&a, NOW).is_empty(), "过了重置时间的算 0");
        let off = bucket("five_hour", 10.0, r1);
        off.as_dict().unwrap().set("disabled", true);
        let a = agy(vec![bucket("five_hour", 100.0, r1), off]);
        assert_eq!(exhausted(&a, NOW).len(), 1, "停用的不算");
        let a = agy(vec![
            bucket("five_hour", 100.0, r1),
            V::Dict(dict! { "slot" => V::None, "disabled" => false, "utilization" => 5.0 }),
        ]);
        assert_eq!(exhausted(&a, NOW).len(), 1, "认不出窗口的不算");
    }

    #[test]
    fn team_aliases_only_for_managing_phones() {
        // 「恢复默认别名」能改回哪几个 Team 给的别名（快照里账号的 team_aliases）：只给能远程管理的手机；Team 用按配对算的编号（不给 Team
        // 的编号），和账号表里现在的别名一样的写 same、那个 Team 锁定了别名的写 locked；没有编号、没有别名的不要，没写名字的是编号的开头
        let (tid1, tid2, tid3) = ("ab".repeat(16), "cd".repeat(16), "ef".repeat(16));
        let a = acct(V::None, V::None);
        a.set(
            "team_aliases",
            V::List(List::from_vec(vec![
                V::Dict(dict! { "team" => tid1.as_str(), "name" => "测试组", "alias" => "工作" }),
                V::Dict(dict! { "team" => tid2.as_str(), "name" => "设计\u{202e} 组", "alias" => "设计组-1", "locked" => true }),
                V::Dict(dict! { "name" => "没有编号", "alias" => "x" }),
                V::Dict(dict! { "team" => "12".repeat(16), "name" => "没有别名", "alias" => "" }),
                V::Dict(dict! { "team" => tid3.as_str(), "alias" => "第三" }),
            ])),
        );
        let accts = accts_of(&[a, acct(V::None, V::None)]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let rows = |c: &Ctx| doc_for(&P, &refs, c, full(2)).list("accounts").unwrap();
        let view = rows(&cx(None));
        assert!(view.get(0).unwrap().as_dict().unwrap().get("team_aliases").is_none(), "不能远程管理的手机：不给");
        let mut m = cx(None);
        m.manage = true;
        let managed = rows(&m);
        let row = managed.get(0).unwrap().as_dict().unwrap();
        let got = json::dumps(&V::List(row.list("team_aliases").unwrap()), json::Fmt::new().utf8().compact());
        let want = format!(
            r#"[{{"id":"{}","name":"测试组","alias":"工作","same":true}},{{"id":"{}","name":"设计 组","alias":"设计组-1","locked":true}},{{"id":"{}","name":"efefefef","alias":"第三"}}]"#,
            team_tag(&P, &tid1),
            team_tag(&P, &tid2),
            team_tag(&P, &tid3)
        );
        assert_eq!(got, want);
        assert!(
            !got.contains(&tid1) && team_tag(&P, &tid1) != team_tag(&[8; 32], &tid1),
            "按配对算的编号：别的配对、服务器看不出是哪个 Team"
        );
        assert!(managed.get(1).unwrap().as_dict().unwrap().get("team_aliases").is_none(), "没有 Team 给它别名：不写");
    }

    #[test]
    fn dropped_only_for_managing_phones() {
        // Team 不再分配、还没定删除还是保留（快照里账号的 team_dropped）：给能远程管理的手机；Team 用按配对算的编号，名字读不出来时不写，
        // del 说这台电脑能删；没有编号的不算。只能续接会话的手机只有编号
        let tid = "ab".repeat(16);
        let one_of = |e: &str| {
            let a = acct(V::None, V::None);
            a.set("key", e);
            a.set("id", e);
            a
        };
        let named = one_of("a@example.com");
        named.set("team_dropped", dict! { "team" => tid.as_str(), "name" => "测试组" });
        let bare = one_of("b@example.com");
        bare.set("team_dropped", dict! { "team" => tid.as_str() });
        let odd = one_of("c@example.com");
        odd.set("team_dropped", dict! { "team" => "", "name" => "x" });
        let accts = accts_of(&[named, bare, odd]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let rows = |c: &Ctx| doc_for(&P, &refs, c, full(3)).list("accounts").unwrap();
        assert!(rows(&cx(None)).items().iter().all(|r| r.as_dict().unwrap().get("dropped").is_none()), "不能远程管理的手机：不给");
        let mut m = cx(None);
        m.manage = true;
        let managed = rows(&m);
        let at = |i: usize| managed.get(i).unwrap().as_dict().unwrap().dict("dropped");
        let one = |d: Dict| json::dumps(&V::Dict(d), json::Fmt::new().utf8().compact());
        assert_eq!(one(at(0).unwrap()), format!(r#"{{"id":"{}","del":true,"name":"测试组"}}"#, team_tag(&P, &tid)));
        assert_eq!(one(at(1).unwrap()), format!(r#"{{"id":"{}","del":true}}"#, team_tag(&P, &tid)));
        assert!(at(2).is_none(), "没有编号：不写");
        let resuming = rows(&Ctx { resume: true, ..cx(None) });
        let at = |i: usize| resuming.get(i).unwrap().as_dict().unwrap().dict("dropped");
        assert_eq!(one(at(0).unwrap()), format!(r#"{{"id":"{}"}}"#, team_tag(&P, &tid)), "哪个 Team、能不能删：不说");
        assert!(at(1).is_some() && at(2).is_none());
        m.resume = true;
        assert_eq!(
            one(rows(&m).get(0).unwrap().as_dict().unwrap().dict("dropped").unwrap()),
            one(managed.get(0).unwrap().as_dict().unwrap().dict("dropped").unwrap())
        );
    }

    #[test]
    fn fingerprint_results_reach_every_phone() {
        // 上次模型检测的结论（快照里账号的 fingerprint）：哪台手机都给（和出口检测的结果一样是账号的状态）；结论码不像样的那一项不要，
        // 说明里的邮箱只留 @ 前面那一截、网址换成「…」，没检测过的不写；回答像要的模型的比例到 0.01、阈值是整数，不在范围里的不写
        let checked = acct(V::None, V::None);
        checked.set(
            "fingerprint",
            dict! {
                "checked_epoch" => 1_794_000_100.7, "data_built_at" => "2026-11-20T00:00:00Z", "by" => "mini", "auto" => true,
                "next_epoch" => 1_794_007_300.7,
                "models" => V::List(List::from_vec(vec![
                    V::Dict(dict! { "series" => "fable", "label" => "Fable", "verdict" => "ok", "tentative" => false, "confidence" => 0.987,
                        "like" => "Fable", "top" => dict! { "id" => "claude-fable-5-2", "name" => "Claude Fable 5.2", "p" => 0.9 }, "valid" => 3, "asked" => 3, "note" => V::None,
                        "share" => 0.987, "threshold" => 70 }),
                    V::Dict(dict! { "series" => "opus", "label" => "Opus", "verdict" => "limit", "tentative" => false, "confidence" => V::None,
                        "like" => V::None, "top" => V::None, "valid" => 0, "asked" => 1, "note" => "API Error: see https://example.com/limits or ask bob@example.com",
                        "share" => 1.5, "threshold" => 0 }),
                    V::Dict(dict! { "series" => "x", "label" => "X", "verdict" => "Bad Code" }),
                ])),
            },
        );
        let never = acct(V::None, V::None);
        never.set("key", "b@example.com");
        never.set("id", "b@example.com");
        never.set("fingerprint", V::None);
        let accts = accts_of(&[checked, never]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let rows = doc_for(&P, &refs, &cx(None), full(2)).list("accounts").unwrap();
        let fp = rows.get(0).unwrap().as_dict().unwrap().dict("fp").unwrap();
        let one = |d: Dict| json::dumps(&V::Dict(d), json::Fmt::new().utf8().compact());
        assert_eq!(
            one(fp),
            concat!(
                r#"{"models":[{"series":"fable","label":"Fable","verdict":"ok","valid":3,"asked":3,"like":"Fable","confidence":0.99,"share":0.99,"threshold":70,"#,
                r#""top":"Claude Fable 5.2"},"#,
                r#"{"series":"opus","label":"Opus","verdict":"limit","valid":0,"asked":1,"note":"API Error: see … or ask bob"}],"at":1794000100,"#,
                r#""by":"mini","auto":true,"next":1794007300,"data":"2026-11-20"}"#
            )
        );
        assert!(rows.get(1).unwrap().as_dict().unwrap().get("fp").is_none(), "没检测过：不写");
        assert!(rows.get(0).unwrap().as_dict().unwrap().get("fpb").is_none(), "没在检测：不写");
    }

    #[test]
    fn fingerprint_busy_reaches_the_phone() {
        // 正在检测这个账号（快照里的 fingerprint_busy）：哪台设备、什么时候开始的，在这台电脑上的带 here，还在排队的带 queued；
        // 手机照它灰掉「检测模型」
        let busy = acct(V::None, V::None);
        busy.set("fingerprint_busy", dict! { "by" => "air", "since" => 1_794_000_000.5, "here" => false });
        let here = acct(V::None, V::None);
        here.set("key", "b@example.com");
        here.set("id", "b@example.com");
        here.set("fingerprint_busy", dict! { "by" => "mini", "since" => 1_794_000_060.0, "here" => true, "queued" => true });
        let accts = accts_of(&[busy, here]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let rows = doc_for(&P, &refs, &cx(None), full(2)).list("accounts").unwrap();
        let fpb = |i: usize| {
            json::dumps(&V::Dict(rows.get(i).unwrap().as_dict().unwrap().dict("fpb").unwrap()), json::Fmt::new().compact())
        };
        assert_eq!(fpb(0), r#"{"by":"air","since":1794000000}"#);
        assert_eq!(fpb(1), r#"{"by":"mini","since":1794000060,"here":true,"queued":true}"#, "还在排队的带 queued");
        // 排到了这台电脑、在等同一个 Team 里别的设备检测完：带上等的是哪台；没在排队的不带
        let waiting = acct(V::None, V::None);
        waiting.set(
            "fingerprint_busy",
            dict! { "by" => "mini", "since" => 1_794_000_060.0, "here" => true, "queued" => true, "wait_by" => "air" },
        );
        let odd = acct(V::None, V::None);
        odd.set("key", "b@example.com");
        odd.set("id", "b@example.com");
        odd.set("fingerprint_busy", dict! { "by" => "air", "since" => 1_794_000_000.0, "wait_by" => "mini" });
        let accts = accts_of(&[waiting, odd]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let rows = doc_for(&P, &refs, &cx(None), full(2)).list("accounts").unwrap();
        let fpb = |i: usize| {
            json::dumps(&V::Dict(rows.get(i).unwrap().as_dict().unwrap().dict("fpb").unwrap()), json::Fmt::new().compact())
        };
        assert_eq!(fpb(0), r#"{"by":"mini","since":1794000060,"here":true,"queued":true,"wait_by":"air"}"#);
        assert_eq!(fpb(1), r#"{"by":"air","since":1794000000}"#, "没在排队的不带 wait_by");
    }

    #[test]
    fn fingerprint_button_only_for_managing_phones() {
        // 能检测模型（can.fingerprint）：只告诉能远程管理的手机（fp_can，手机照它给「检测模型」）；检测不了的账号不写
        let can = acct(V::None, V::None);
        can.set("can", dict! { "fingerprint" => true });
        let cannot = acct(V::None, V::None);
        cannot.set("key", "b@example.com");
        cannot.set("id", "b@example.com");
        cannot.set("can", dict! { "fingerprint" => false });
        let accts = accts_of(&[can, cannot]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let rows = |c: &Ctx| doc_for(&P, &refs, c, full(2)).list("accounts").unwrap();
        assert!(rows(&cx(None)).items().iter().all(|r| r.as_dict().unwrap().get("fp_can").is_none()), "不能远程管理的手机：不给");
        let mut m = cx(None);
        m.manage = true;
        let managed = rows(&m);
        assert!(matches!(managed.get(0).unwrap().as_dict().unwrap().get("fp_can"), Some(V::Bool(true))));
        assert!(managed.get(1).unwrap().as_dict().unwrap().get("fp_can").is_none(), "检测不了的账号：不写");
    }

    #[test]
    fn admin_only_fingerprints_told_to_every_phone() {
        // Team 给的账号、这台电脑是那个 Team 的成员（can_why.fingerprint 是 team_admin）：哪台手机都给 fp_why: admin（手机照它说只在
        // 管理员设备上检测），能远程管理的手机也不给 fp_can；别的原因、能检测的不写
        let member = acct(V::None, V::None);
        member.set("can", dict! { "fingerprint" => false });
        member.set("can_why", dict! { "fingerprint" => "team_admin" });
        let other = acct(V::None, V::None);
        other.set("key", "b@example.com");
        other.set("id", "b@example.com");
        other.set("can", dict! { "fingerprint" => false });
        other.set("can_why", dict! { "usage" => "not_logged_in" });
        let accts = accts_of(&[member, other]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let rows = |c: &Ctx| doc_for(&P, &refs, c, full(2)).list("accounts").unwrap();
        let mut m = cx(None);
        m.manage = true;
        for c in [cx(None), m] {
            let r = rows(&c);
            let row = |i: usize| r.get(i).unwrap().as_dict().unwrap();
            assert_eq!(row(0).str("fp_why").as_deref(), Some("admin"));
            assert!(row(0).get("fp_can").is_none(), "成员设备上不能请它检测");
            assert!(row(1).get("fp_why").is_none(), "别的原因：不写");
        }
    }

    #[test]
    fn exit_tz_only_for_managing_phones_and_switchable_accounts() {
        // 时区跟出口（快照里账号的 exit_tz）：只给能远程管理的手机，并且只有能切换的账号（can.exit_tz）才写
        let on = acct(V::None, V::None);
        on.set("exit_tz", false);
        on.set("can", dict! { "exit_tz" => true });
        let linux = acct(V::None, V::None);
        linux.set("exit_tz", true);
        linux.set("can", dict! { "exit_tz" => false });
        let accts = accts_of(&[on, linux]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let rows = |c: &Ctx| doc_for(&P, &refs, c, full(2)).list("accounts").unwrap();
        assert!(rows(&cx(None)).get(0).unwrap().as_dict().unwrap().get("tz").is_none(), "不能远程管理的手机：不给");
        let mut m = cx(None);
        m.manage = true;
        let managed = rows(&m);
        assert!(matches!(managed.get(0).unwrap().as_dict().unwrap().get("tz"), Some(V::Bool(false))));
        assert!(managed.get(1).unwrap().as_dict().unwrap().get("tz").is_none(), "切换不了的账号：不写");
    }

    /// 浏览器、App 和出口对不上的那一句（快照里账号的 exit_match）：同样只给能远程管理的手机；对得上、说不准、没测过的不写
    #[test]
    fn what_differs_from_the_exit_goes_to_managing_phones() {
        let of = |m: V| {
            let a = acct(V::None, V::None);
            a.set("exit_tz", false);
            a.set("can", dict! { "exit_tz" => true });
            a.set("exit_match", m);
            let accts = accts_of(&[a]);
            let refs: Vec<&Acct> = accts.iter().collect();
            let mut managing = cx(None);
            managing.manage = true;
            [cx(None), managing].map(|c| {
                let row = doc_for(&P, &refs, &c, full(1)).list("accounts").unwrap().get(0).unwrap().as_dict().unwrap();
                row.dict("tz_diff").map(|d| (d.str("t").unwrap().to_string(), flag(&d, "muted")))
            })
        };
        let state =
            |result: &str, muted: bool, said: &str| V::Dict(dict! { "result" => result, "muted" => muted, "message" => said });
        let said = "时区 Asia/Taipei 和出口 US（America/Los_Angeles）对不上，打开浏览器和 App 前会先问";
        assert_eq!(of(state("mismatch", false, said)), [None, Some((said.to_string(), false))]);
        assert_eq!(of(state("mismatch", true, said)), [None, Some((said.to_string(), true))]);
        for quiet in [state("ok", false, ""), state("unknown", false, "没拿到出口所在地的时区，没法比对时区"), V::None]
        {
            assert_eq!(of(quiet), [None, None]);
        }
    }

    /// 并行评审请哪个账号：哪台手机都给，账号用按配对算的编号；这个配对看不到的账号只说有这回事
    #[test]
    fn reviewer_by_pairing() {
        let a = acct(V::None, V::None);
        let tool = dict! { "id" => "codex", "label" => "ChatGPT", "accounts" => List::from_vec(vec![V::Dict(a.clone())]) };
        let accts = accounts(&dict! { "tools" => List::from_vec(vec![V::Dict(tool)]) }, NOW);
        let refs: Vec<&Acct> = accts.iter().collect();
        let id = a.str("id").unwrap().to_string();
        let doc = |tool: Option<&str>, id: &str, key: Option<&str>| {
            let r = dict! { "tool" => tool, "id" => id, "key" => key, "name" => key, "model" => "m", "fast" => true };
            let got = doc_for(&P, &refs, &Ctx { reviewer: Some(&r), ..cx(None) }, full(1)).dict("reviewer").unwrap();
            json::dumps(&V::Dict(got), json::Fmt::new().utf8().compact())
        };
        assert_eq!(doc(None, "", None), r#"{"on":false}"#);
        let tag = account_tag(&P, "codex", &id);
        let mine = format!(r#"{{"on":true,"tool":"codex","id":"{tag}","model":"m","fast":true}}"#);
        assert_eq!(doc(Some("codex"), &id, Some("x")), mine, "模型原样带着，旧版 cca 没有的不编");
        assert_eq!(doc(Some("agy"), &id, Some("x")), r#"{"on":true,"tool":"agy","hidden":true}"#, "别的 Team 的账号");
        assert_eq!(doc(Some("codex"), &id, None), r#"{"on":true,"tool":"codex","gone":true}"#, "账号表里没有了");
        assert!(doc_for(&P, &refs, &cx(None), full(1)).get("reviewer").is_none(), "旧版 cca 没有这一项");
        // 三种工具的会话各请谁：一样按配对改写
        let codex_key = dict! { "tool" => "codex", "id" => id.as_str(), "key" => "x", "name" => "x" };
        let all = dict! { "claude" => codex_key, "codex" => dict! { "tool" => V::None }, "agy" => dict! { "tool" => "agy", "id" => id.as_str() } };
        let got = doc_for(&P, &refs, &Ctx { reviewers: Some(&all), ..cx(None) }, full(1)).dict("reviewers").unwrap();
        let got = json::dumps(&V::Dict(got), json::Fmt::new().utf8().compact());
        let want = format!(
            r#"{{"claude":{{"on":true,"tool":"codex","id":"{tag}"}},"codex":{{"on":false}},"agy":{{"on":true,"tool":"agy","gone":true}}}}"#
        );
        assert_eq!(got, want);
        assert!(doc_for(&P, &refs, &cx(None), full(1)).get("reviewers").is_none(), "旧版 cca 没有这一项");
    }

    #[test]
    fn browser_only_for_managing_phones_and_able_accounts() {
        // 账号浏览器的资料（快照里账号的 browser）：只给能远程管理的手机，只有能备份的账号（can.browser）才写；键短、没有路径，
        // 编号、备份的编号不是 cca 的样子的不带，备份最新的在前、最多 BROWSER_BACKUPS 份，手动备份的没有 auto
        let backup = |id: &str, at: f64, auto: V| {
            V::Dict(dict! { "id" => id, "at_epoch" => at, "size" => 1014784, "files" => 122, "auto" => auto })
        };
        let mut backups = vec![
            backup("20261216-121459", 1794100499.6, V::None),
            backup("20261217-090000", 1794171600.0, V::from("restore")),
            backup("../20261216-121459", 1794100500.0, V::None),
            backup("20261216-121459-2", 1794100499.9, V::from("Import!")),
        ];
        for i in 0..10 {
            backups.push(backup(&format!("20261201-0000{i:02}"), 1792800000.0 + f64::from(i), V::None));
        }
        let browser = dict! {
            "id" => "9f2c41d07ab35e68", "created_epoch" => 1794041000.7, "device" => "mini", "used" => true, "keep" => 5,
            "from" => dict! { "device" => "mac-air", "made_epoch" => 1793900000.0, "at_epoch" => 1794000000.0 },
            "setup" => dict! { "ready" => true, "step" => "ready", "action" => V::None, "team_name" => "示例 Team", "why" => V::None },
            "config" => dict! {
                "state" => "differs", "team" => "示例 Team", "rev" => 2, "own_kept" => false,
                "now" => dict! { "model" => "MacBook Air", "chip" => "Apple M3", "cores" => 8, "os" => "26.3.0" },
                "theirs" => dict! { "model" => "MacBook Pro 14\"", "chip" => "Apple M3 Pro", "cores" => 12, "os" => "27.0.0" },
                "pick" => dict! { "model" => "apple-m3-air13", "os" => "26.3.0", "team" => false },
            },
            "kernel" => dict! { "version" => "159.0.8154.108-cca.2", "auto" => false, "newer" => "160.0.8200.10-cca.1" },
            "sync" => dict! {
                "auto" => true, "pending" => true,
                "note" => dict! { "code" => "browser_cloud", "why" => "连不上 https://cca.example.com（alice@example.com）", "at_epoch" => 1 },
            },
            "backups" => V::List(List::from_vec(backups)),
        };
        let able = acct(V::None, V::None);
        able.set("can", dict! { "browser" => true });
        able.set("browser", browser.copy());
        let linux = acct(V::None, V::None);
        linux.set("can", dict! { "browser" => false });
        linux.set("browser", V::None);
        let fresh = acct(V::None, V::None);
        fresh.set("can", dict! { "browser" => true });
        fresh.set("browser", dict! {
            "id" => V::None, "created_epoch" => V::None, "device" => V::None, "from" => V::None, "used" => false, "keep" => 5, "backups" => V::List(List::new()),
            "setup" => dict! { "ready" => false, "step" => "slot", "action" => "enable", "team_name" => "示例 Team", "why" => "「示例 Team」还有名额" },
            "config" => dict! {
                "state" => "first", "team" => "示例 Team", "rev" => 1, "now" => V::None, "own_kept" => false,
                "theirs" => dict! { "model" => "Mac mini", "chip" => "Apple M4", "cores" => 10, "host" => true },
                "pick" => dict! { "model" => "apple-m4-mini", "os" => "27.0.0", "team" => true },
            },
            "kernel" => dict! { "version" => "160.0.8200.10-cca.1", "auto" => true, "newer" => V::None },
            "sync" => dict! { "auto" => false, "pending" => false, "note" => V::None },
        });
        // 没启用独立浏览器的：用电脑上的 Google Chrome，没有网站看到的是什么样的电脑；能换成独立浏览器的那几句不给（在电脑上做）
        let chrome = acct(V::None, V::None);
        chrome.set("can", dict! { "browser" => true });
        chrome.set("browser", dict! {
            "kind" => "system-chrome", "id" => "9f2c41d07ab35e68", "used" => true, "keep" => 5, "backups" => V::List(List::new()), "config" => V::None,
            "setup" => dict! { "ready" => true, "step" => "ready", "action" => V::None },
            "offer" => dict! { "ready" => false, "step" => "slot", "action" => "enable", "why" => "「示例 Team」还有名额" },
        });
        let accts = accts_of(&[able, linux, fresh, chrome]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let rows = |c: &Ctx| doc_for(&P, &refs, c, full(4)).list("accounts").unwrap();
        assert!(rows(&cx(None)).items().iter().all(|r| r.as_dict().unwrap().get("browser").is_none()), "不能远程管理的手机：不给");
        let mut m = cx(None);
        m.manage = true;
        let managed = rows(&m);
        let b = managed.get(0).unwrap().as_dict().unwrap().dict("browser").expect("能备份的账号");
        assert_eq!(
            (
                b.str("id").as_deref(),
                b.get("made").and_then(|v| v.as_int()),
                b.str("dev").as_deref(),
                b.get("used").and_then(|v| v.as_bool())
            ),
            (Some("9f2c41d07ab35e68"), Some(1794041000), Some("mini"), Some(true))
        );
        let from = b.dict("from").unwrap();
        assert_eq!(
            (from.str("dev").as_deref(), from.get("made").and_then(|v| v.as_int()), from.get("at").and_then(|v| v.as_int())),
            (Some("mac-air"), Some(1793900000), Some(1794000000))
        );
        let list = b.list("backups").unwrap();
        let ids: Vec<String> = list.items().iter().map(|x| x.as_dict().unwrap().str("id").unwrap().to_string()).collect();
        assert_eq!(ids.len(), BROWSER_BACKUPS, "最多这么多份：{ids:?}");
        assert_eq!(&ids[..3], ["20261217-090000", "20261216-121459-2", "20261216-121459"], "最新的在前，编号不对的不带");
        let first = list.get(0).unwrap().as_dict().unwrap();
        assert_eq!(
            (first.get("at").and_then(|v| v.as_int()), first.get("size").and_then(|v| v.as_int()), first.str("auto").as_deref()),
            (Some(1794171600), Some(1014784), Some("restore"))
        );
        assert!(list.get(1).unwrap().as_dict().unwrap().get("auto").is_none(), "不是 cca 那样的词：不带");
        assert!(list.get(2).unwrap().as_dict().unwrap().get("auto").is_none(), "手动备份：没有 auto");
        let text = managed.get(0).unwrap().as_dict().unwrap().dict("browser").unwrap();
        assert!(
            text.get("files").is_none() && text.get("created_epoch").is_none(),
            "键短：{}",
            json::dumps(&V::Dict(text.copy()), json::Fmt::new())
        );
        // 是什么样子的电脑、和 Team 定的对得怎样；还差哪一步。Team 的名字、那句话（里面有 Team 的名字）不写
        let cfg = |d: &Dict| ["need", "hw", "cfg", "hwt"].map(|k| d.str(k).map(|s| s.to_string()));
        let some = |s: &str| Some(s.to_string());
        assert_eq!(
            cfg(&text),
            [
                None,
                some("MacBook Air · Apple M3 · macOS 26.3.0"),
                some("differs"),
                some("MacBook Pro 14\" · Apple M3 Pro · macOS 27.0.0")
            ],
            "能打开的不写还差哪一步"
        );
        assert_eq!(text.get("rev").and_then(|v| v.as_int()), Some(2));
        assert!(!json::dumps(&V::Dict(text.copy()), json::Fmt::new().utf8()).contains("示例"), "别的 Team 的名字不给");
        assert!(managed.get(1).unwrap().as_dict().unwrap().get("browser").is_none(), "备份不了的账号：不写");
        let empty = managed.get(2).unwrap().as_dict().unwrap().dict("browser").expect("还没打开过的也写（手机上说还没有）");
        assert!(empty.get("id").is_none() && empty.get("used").is_none() && empty.get("from").is_none(), "没有的不写");
        assert_eq!(
            cfg(&empty),
            [some("slot"), some("真实硬件"), some("first"), None],
            "第一次打开时是 Team 定的那个样子；用真实硬件的不写芯片和系统"
        );
        let host = || dict! { "model" => "真实硬件", "chip" => "Apple M4", "cores" => 10, "os" => "26.7.4", "host" => true };
        let both = acct(V::None, V::None);
        both.set("can", dict! { "browser" => true });
        both.set("browser", dict! { "config" => dict! { "state" => "pending", "rev" => 2, "now" => host(), "theirs" => host() } });
        assert_eq!(
            browser_of(&both).map(|b| cfg(&b)),
            Some([None, some("真实硬件"), some("pending"), some("每台电脑用自己的真实硬件")]),
            "Team 定的也是它：每台用自己的，不说这台的"
        );
        assert_eq!((empty.get("keep").and_then(|v| v.as_int()), empty.list("backups").map(|l| l.len())), (Some(5), Some(0)));
        assert!(empty.at("real").truthy() && text.get("real").is_none(), "网站看到的是电脑自己的真实硬件的才写 real");
        assert!(text.get("chrome").is_none() && empty.get("chrome").is_none());
        let plain = managed.get(3).unwrap().as_dict().unwrap().dict("browser").unwrap();
        assert_eq!((plain.at("chrome").as_bool(), cfg(&plain)), (Some(true), [None, some("Google Chrome"), None, None]));
        // 能指定机型和系统的（改了全组都换的写 team）、浏览器内核是哪一版、跟不跟着自动更新
        let json = |d: &Dict, k: &str| d.get(k).map(|v| json::dumps(&v, json::Fmt::new().compact()));
        assert_eq!(json(&text, "pick").as_deref(), Some(r#"{"m":"apple-m3-air13","os":"26.3.0"}"#));
        assert_eq!(json(&empty, "pick").as_deref(), Some(r#"{"m":"apple-m4-mini","os":"27.0.0","team":true}"#));
        assert_eq!(json(&text, "ker").as_deref(), Some(r#"{"v":"159.0.8154.108-cca.2","auto":false,"new":"160.0.8200.10-cca.1"}"#));
        assert_eq!(json(&empty, "ker").as_deref(), Some(r#"{"v":"160.0.8200.10-cca.1","auto":true}"#));
        assert!(!plain.has("pick") && !plain.has("ker"), "Google Chrome 指定不了、由 Google 更新");
        // 自动同步：开着没有、上次为什么没存上（不带邮箱、服务器地址）
        let utf8 = |d: &Dict, k: &str| d.get(k).map(|v| json::dumps(&v, json::Fmt::new().compact().utf8()));
        assert_eq!(utf8(&text, "sync").as_deref(), Some(r#"{"on":true,"why":"连不上 …（alice）"}"#));
        assert_eq!((utf8(&empty, "sync").as_deref(), plain.has("sync")), (Some(r#"{"on":false}"#), false));
        // 能选的机型和系统：整机一份，只给能管理的手机，有账号能指定时才带
        let macs = crate::cmd::browser::config::catalog_doc();
        let seen = |manage: bool, accts: &[&Acct]| {
            doc_for(&P, accts, &Ctx { macs: Some(&macs), manage, ..cx(None) }, full(4)).dict("browser_macs")
        };
        assert!(seen(false, &refs).is_none() && seen(true, &refs[1..2]).is_none() && seen(true, &refs[3..]).is_none());
        let got = seen(true, &refs).expect("有账号能指定");
        let systems = got.list("systems").unwrap().items();
        for m in got.list("models").unwrap().items().iter().map(|m| m.as_dict().unwrap()) {
            let from = m.get("from").and_then(|n| n.as_int()).unwrap();
            assert!((from as usize) < systems.len() && m.str("name").is_some_and(|s| !s.is_empty()), "{}", V::Dict(m).py_repr());
        }
        assert!(!got.has("host"), "读不出这台的硬件：不给选真实硬件");
        let host = crate::cmd::browser::host::tests::with_host(Some(crate::cmd::browser::host::tests::mini()), || {
            crate::cmd::browser::config::catalog_doc().str("host").map(|s| s.to_string())
        });
        assert_eq!(host.as_deref(), Some("Apple M4 Pro · 14 核 · macOS 26.7.4"));
        let text = json::dumps(&V::Dict(got), json::Fmt::new().utf8().compact());
        let packed = crate::py::zlib::compress(text.as_bytes(), 9).len();
        assert!(
            text.len() < 7000 && packed < 1200,
            "整机一份，不在少放的先后里：别长得太多（{} 字节，压过的 {packed}）",
            text.len()
        );
        // 一键备份、一起开关自动同步、现在就同步（一起的、一个账号的）：能管理的手机，有账号带着浏览器的才说
        for flag in ["browser_all", "browser_now", "browser_now_one"] {
            let said = |manage: bool, accts: &[&Acct]| {
                doc_for(&P, accts, &Ctx { manage, ..cx(None) }, full(4)).get(flag).and_then(|v| v.as_bool())
            };
            assert_eq!((said(true, &refs), said(true, &refs[1..2]), said(false, &refs)), (Some(true), None, None), "{flag}");
        }
    }

    fn cx(salt: Option<&str>) -> Ctx<'_> {
        Ctx {
            salt,
            machine: "box",
            cost: None,
            team: None,
            relay: None,
            host: None,
            risk: None,
            cemetery: None,
            reviewer: None,
            reviewers: None,
            macs: None,
            allow: "",
            manage: false,
            resume: false,
            sessions: &[],
            by_usd: &[],
            reviews: &[],
        }
    }

    fn full(n: usize) -> Fit {
        Fit { weeks: true, cost: CostFit::Full, n, sessions: SessFit::Both }
    }

    fn accts_of(list: &[Dict]) -> Vec<Acct> {
        let tool = dict! { "id" => "claude", "label" => "Claude Code", "accounts" => V::List(List::from_vec(list.iter().map(|d| V::Dict(d.clone())).collect())) };
        accounts(&dict! { "tools" => V::List(List::from_vec(vec![V::Dict(tool)])) }, NOW)
    }

    #[test]
    fn group_weeks_for_the_phone() {
        // Antigravity 的每周用量分组（usage_weeks_groups → weeks_groups）：组的 id、名字和 weeks_of 的几项（不带 last_epoch）；
        // 不是对象、没有 id 的不要；没有的账号不写；太长、不带每周用量时一起不带
        let week = V::Dict(dict! {
            "start_epoch" => 1.0, "end_epoch" => 2.0, "used_percent" => 40, "resets" => 0, "last_epoch" => 2.0, "current" => true, "partial" => false,
        });
        let group = |id: &str, name: &str| {
            V::Dict(dict! {
                "id" => id, "name" => name, "since_epoch" => 1.0, "weeks" => V::List(List::from_vec(vec![week.clone()])),
                "summary" => dict! { "weeks" => 0, "average_percent" => V::None, "maxed" => 0, "under_half" => 0 },
            })
        };
        let a = acct(w(10.0, Some(NOW + 60.0)), w(20.0, Some(NOW + 86400.0)));
        a.set(
            "usage_weeks_groups",
            V::List(List::from_vec(vec![
                group("gemini-weekly", "Gemini Models"),
                V::from("bad"),
                group("", "no id"),
                group("3p-weekly", "Claude and GPT models\u{202e}"),
            ])),
        );
        let accts = accts_of(&[a, acct(w(10.0, None), w(20.0, None))]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let doc = doc_for(&P, &refs, &cx(None), full(2));
        let rows = doc.list("accounts").unwrap();
        let row = rows.get(0).unwrap().as_dict().unwrap();
        let g = row.list("weeks_groups").unwrap();
        let ids: Vec<String> = g.items().iter().map(|x| x.as_dict().unwrap().str("id").unwrap().to_string()).collect();
        assert_eq!(ids, ["gemini-weekly", "3p-weekly"]);
        let g0 = g.get(0).unwrap().as_dict().unwrap();
        assert_eq!(g0.str("name").as_deref(), Some("Gemini Models"));
        assert!(g0.get("since_epoch").is_some() && g0.dict("summary").is_some());
        let wk = g0.list("weeks").unwrap().get(0).unwrap().as_dict().unwrap();
        assert!(wk.get("last_epoch").is_none() && wk.get("used_percent").is_some());
        assert!(!g.get(1).unwrap().as_dict().unwrap().str("name").unwrap().contains('\u{202e}'), "名字照别的字段一样清理");
        assert!(rows.get(1).unwrap().as_dict().unwrap().get("weeks_groups").is_none(), "没有的账号不写");
        let lean = doc_for(&P, &refs, &cx(None), Fit { weeks: false, cost: CostFit::Off, n: 2, sessions: SessFit::Off });
        let lrow = lean.list("accounts").unwrap().get(0).unwrap().as_dict().unwrap();
        assert!(lrow.get("weeks_groups").is_none() && lrow.get("weeks").is_some_and(|w| w.is_none()));
        assert!(accts[0].row.list("weeks_groups").is_some(), "少放的是给这一个配对的那一份，不改账号本身");
    }

    #[test]
    fn what_the_phone_gets() {
        let a = acct(w(100.0, Some(NOW + 60.0)), w(41.0, Some(NOW + 86400.0)));
        a.set("usage_weeks", dict! {
            "since_epoch" => 1.0,
            "weeks" => V::List(List::from_vec(vec![V::Dict(dict! { "start_epoch" => 1.0, "end_epoch" => 2.0, "used_percent" => 72, "resets" => 0, "last_epoch" => 3.0, "current" => true, "partial" => false })])),
            "summary" => dict! { "weeks" => 11, "average_percent" => 84, "maxed" => 3, "under_half" => 0 },
        });
        let accts = accts_of(&[a]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let salt = "00".repeat(16);
        let doc = doc_for(&P, &refs, &cx(Some(&salt)), full(refs.len()));
        let text = json::dumps(&V::Dict(doc.clone()), json::Fmt::new().utf8().compact());
        assert!(!text.contains("example.com") && !text.contains("7901"), "不给邮箱、出错的说明：{text}");
        let row = doc.list("accounts").unwrap().get(0).unwrap().as_dict().unwrap();
        assert_eq!(row.str("name").unwrap().to_string(), "工作");
        assert_eq!(row.str("color").unwrap().to_string(), "#30A46C");
        assert_eq!(row.get("busy").unwrap().as_bool(), Some(true));
        assert_eq!(
            (row.get("cli").unwrap().as_int(), row.get("app").is_none()),
            (Some(1), true),
            "命令行里在用；桌面 App 没开着的不写"
        );
        assert_eq!(row.str("id").unwrap().len(), 16);
        assert_eq!(
            row.str("aid").unwrap().to_string(),
            far::aid_of(&salt, "claude", "工作(alice@example.com)").unwrap(),
            "和会话说明里的一样"
        );
        let other = doc_for(&[8; 32], &refs, &cx(None), full(1));
        let orow = other.list("accounts").unwrap().get(0).unwrap().as_dict().unwrap();
        assert_ne!(orow.str("id"), row.str("id"), "按配对算：别的配对看不出是同一个账号");
        assert!(orow.get("aid").is_none(), "没有盐：没有账号摘要");
        let u = row.dict("usage").unwrap();
        assert_eq!(u.dict("five_hour").unwrap().get("utilization").unwrap().as_num(), Some(100.0));
        assert!(u.dict("five_hour").unwrap().get("resets_at").is_none());
        let wk = row.dict("weeks").unwrap();
        assert_eq!(wk.list("weeks").unwrap().len(), 1);
        assert!(wk.list("weeks").unwrap().get(0).unwrap().as_dict().unwrap().get("last_epoch").is_none());
        // 太长时先不带每周用量，再少放账号
        let (blob, _) = seal_doc(&P, &"ab".repeat(16), &refs, &cx(None), NOW).unwrap().unwrap();
        let open = crypto::status_open(&P, &"ab".repeat(16), &V::Dict(blob)).unwrap();
        assert!(open.list("accounts").unwrap().get(0).unwrap().as_dict().unwrap().dict("weeks").is_some());
        assert!(open.get("cost").is_none() && open.get("team").is_none(), "折合金额关着、不在 Team 里：都不写");
        assert_eq!(open.get("at").unwrap().as_int(), Some(NOW as i64));
        let big = acct(V::None, V::None);
        big.set("name", "很".repeat(64));
        let many = noisy(&big, 400);
        let accts = accts_of(&many);
        let refs: Vec<&Acct> = accts.iter().collect();
        let (blob, _) = seal_within(&P, &"ab".repeat(16), &refs, &cx(None), NOW, 4000).unwrap().unwrap();
        assert!(blob.str("c").unwrap().len() <= 4000);
        let open = crypto::status_open(&P, &"ab".repeat(16), &V::Dict(blob)).unwrap();
        let n = open.list("accounts").unwrap().len();
        assert!(n > 0 && n < 400 && open.get("more").unwrap().as_int() == Some(400 - n as i64), "{n}");
    }

    /// 命令行里这几个会话这次合计花了多少（状态栏记下的，meter/live.rs）：手机拿到的是分；不是全部会话的另写是几个（usd_n）；
    /// 没记下的、负的、没在运行的不写
    #[test]
    fn cli_usd_for_the_phone() {
        let row = |sessions: i64, usd: V, n: V| {
            let cli =
                dict! { "running" => true, "sessions" => sessions, "since_epoch" => NOW - 60.0, "usd" => usd, "usd_sessions" => n };
            row_of(&dict! { "cli" => cli }, "claude", "工作")
        };
        let r = row(2, V::Float(3.42), V::Int(2));
        assert_eq!(
            (r.get("cli").unwrap().as_int(), r.get("usd").unwrap().as_int(), r.get("usd_n").is_none()),
            (Some(2), Some(342), true)
        );
        let r = row(3, V::Float(1.25), V::Int(2));
        assert_eq!(
            (r.get("usd").unwrap().as_int(), r.get("usd_n").unwrap().as_int()),
            (Some(125), Some(2)),
            "三个会话里两个记下了"
        );
        let r = row(2, V::Float(0.5), V::None);
        assert!(r.get("usd").is_some() && r.get("usd_n").is_none(), "没说几个的当作全部");
        let r = row(1, V::None, V::None);
        assert!(r.get("usd").is_none() && r.get("usd_n").is_none(), "没记下的不写");
        assert!(row(1, V::Float(-1.0), V::Int(1)).get("usd").is_none(), "负的不要");
        // 放在远程会话里的各花了多少（cli.hosted → ss：分；编号不像、负的不要）
        let (a, b) = ("ab".repeat(16), "cd".repeat(16));
        let hosted = dict! { a.as_str() => 1.254, "../x" => 1.0, b.as_str() => -0.5 };
        let busy = dict! { "cli" => dict! { "running" => true, "sessions" => 2, "usd" => 1.254, "hosted" => hosted } };
        let ss = row_of(&busy, "codex", "工作").dict("ss").unwrap();
        assert_eq!((ss.len(), ss.get(&a).and_then(|c| c.as_int())), (1, Some(125)));
        let idle = dict! { "cli" => dict! { "running" => false, "sessions" => 0, "hosted" => dict! { a.as_str() => 1.0 } } };
        assert!(row_of(&idle, "codex", "工作").get("ss").is_none(), "没在运行的不写");
        let idle = dict! { "cli" => dict! { "running" => false, "sessions" => 0, "usd" => 5.0 } };
        assert!(row_of(&idle, "claude", "工作").get("usd").is_none(), "没在运行的不写");
    }

    /// 账号的折合金额（PROTOCOL 2.2 的样子）：weeks 项按周的（最后一项是这一周，倒数第三项换过切法、只有 3 天；第二项有 2 次没有公开价格的请求）、
    /// 30 天按天的（各项都带 token）、4 个模型（第二个是按同系列估算的）、devices 台用过它的设备（第二台很久没同步上来；各台带着按周、按天的金额和
    /// 按模型的）和一台只为诊断列出来的
    fn cost_fx(weeks: usize, devices: usize) -> Dict {
        let week = 7.0 * 86400.0;
        let lens: Vec<f64> = (0..weeks).map(|i| if i + 3 == weeks { 3.0 * 86400.0 } else { week }).collect();
        let mut t = NOW + 2.0 * 86400.0 - lens.iter().sum::<f64>();
        let tokens = |input: i64, read: i64, write: i64| dict! { "input" => input, "output" => 5, "cache_read" => read, "cache_write" => write };
        let ws: Vec<V> = lens
            .iter()
            .enumerate()
            .map(|(i, len)| {
                let d = dict! {
                    "start_epoch" => t, "end_epoch" => t + len, "current" => i + 1 == weeks, "partial" => i == 0,
                    "usd" => i as f64 * 1.254 + 0.004, "requests" => 3, "unpriced_requests" => if i == 1 { 2 } else { 0 }, "basis" => "quota",
                    "tokens" => tokens(10, 90, 0),
                };
                t += len;
                V::Dict(d)
            })
            .collect();
        let day_end = NOW + 3600.0;
        let ds: Vec<V> = (0..30)
            .map(|i: i64| {
                V::Dict(dict! {
                    "start_epoch" => day_end - (30 - i) as f64 * 86400.0, "end_epoch" => day_end - (29 - i) as f64 * 86400.0,
                    "date" => format!("2026-11-{:02}", i % 28 + 1), "current" => i == 29, "partial" => false,
                    "usd" => if i % 2 == 0 { 0.5 } else { 0.0 }, "requests" => i % 3, "unpriced_requests" => 0, "tokens" => tokens(1, 3, 1),
                })
            })
            .collect();
        let dev = |name: &str, me: bool, used: bool, stale: bool| {
            V::Dict(dict! {
                "id" => name, "name" => name, "me" => me, "used" => used, "stale" => stale, "synced_epoch" => NOW - 7200.0,
                "weeks_usd" => (0..weeks).map(|i| V::Float(i as f64 * 0.5)).collect::<Vec<V>>(),
                "days_usd" => (0..30).map(|i| V::Float(if i == 29 { 0.25 } else { 0.0 })).collect::<Vec<V>>(),
                "summary" => dict! {
                    "weeks_usd" => 12.345, "days_usd" => 1.5, "average_usd" => 1.004, "average_weeks" => 11, "average_day_usd" => 0.05,
                    "average_days" => 29, "weeks_cache_hit" => 0.9, "days_cache_hit" => V::None,
                },
                "models" => vec![V::Dict(dict! {
                    "model" => "claude-opus-5-5",
                    "weeks" => dict! { "usd" => 10.0, "requests" => 2, "unpriced_requests" => 0, "cache_hit" => 0.95, "tokens" => tokens(2, 18, 0) },
                    "days" => dict! { "usd" => 1.0, "requests" => 1, "unpriced_requests" => 0, "cache_hit" => 0.9, "tokens" => tokens(1, 9, 0) },
                })],
            })
        };
        let mut devs = vec![dev("studio", true, true, false)];
        for i in 1..devices {
            devs.push(dev(&format!("box-{i}"), false, true, i == 1));
        }
        devs.push(dev("old", false, false, false));
        let model = |m: V, usd: f64, est: bool| {
            let d = dict! {
                "model" => m,
                "weeks" => dict! { "usd" => usd, "requests" => 1, "unpriced_requests" => 0, "cache_hit" => 0.8, "tokens" => tokens(20, 80, 0) },
                "days" => dict! { "usd" => usd / 2.0, "requests" => 1, "unpriced_requests" => 0, "cache_hit" => 0.5, "tokens" => tokens(5, 5, 0) },
            };
            if est {
                d.set("priced_as", "claude-sonnet-5");
            }
            V::Dict(d)
        };
        dict! {
            "currency" => "USD", "prices_date" => "2026-11-01", "since_epoch" => NOW - 80.0 * 86400.0 + 0.7, "weeks" => ws, "days" => ds,
            "summary" => dict! {
                "weeks_usd" => 99.0, "current_usd" => 9.0, "average_usd" => 7.456, "average_weeks" => 11, "days_usd" => 7.5, "today_usd" => 0.5,
                "average_day_usd" => 0.25, "average_days" => 29, "requests" => 40, "unpriced_requests" => 2, "weeks_cache_hit" => 0.97349,
                "days_cache_hit" => V::None,
            },
            "devices" => devs,
            "models" => vec![model(V::from("claude-opus-5-5"), 50.0, false), model(V::from("claude-sonnet-5-5"), 20.0, true), model(V::None, 5.0, false), model(V::from("x"), 1.0, false)],
            "sync" => dict! { "state" => "error", "message" => "服务器 192.0.2.10 不通", "missing" => vec![V::Dict(dict! { "id" => "m", "name" => "mini" })] },
            "unpriced_models" => vec![V::from("codex-auto-review"), V::from("")],
        }
    }

    fn ints(d: &Dict, k: &str) -> Vec<i64> {
        d.list(k).unwrap().items().iter().map(|v| v.as_int().unwrap()).collect()
    }

    /// 一个值写成紧凑的 JSON（比较一整行时好读）
    fn compact(v: &V) -> String {
        json::dumps(v, json::Fmt::new().utf8().compact())
    }

    #[test]
    fn cost_for_the_phone() {
        let c = cost_of(&cost_fx(13, 3), CostFit::Full).unwrap();
        let weeks = ints(&c, "weeks");
        assert_eq!((weeks.len(), weeks[0], weeks[1], weeks[12]), (13, 0, 126, 1505), "美分：0.004 → 0、1.258 → 126");
        let hours = ints(&c, "week_hours");
        assert_eq!(hours[10], 72, "换了切法的那一项 3 天");
        assert!(hours.iter().enumerate().all(|(i, h)| i == 10 || *h == 168), "{hours:?}");
        assert_eq!(c.get("week_end").unwrap().as_int(), Some((NOW + 2.0 * 86400.0) as i64));
        let days = ints(&c, "days");
        assert_eq!((days.len(), days[0], days[1]), (30, 50, 0));
        assert_eq!(c.get("day_end").unwrap().as_int(), Some((NOW + 3600.0) as i64));
        assert_eq!(c.str("day_date").as_deref(), Some("2026-11-02"), "今天在那台电脑上是哪天");
        assert_eq!(c.get("since").unwrap().as_int(), Some((NOW - 80.0 * 86400.0) as i64));
        assert_eq!(ints(&c, "average"), vec![746, 25]);
        assert_eq!(ints(&c, "average_n"), vec![11, 29]);
        assert_eq!(ints(&c, "sum"), vec![9900, 750], "合计照 cca 给的");
        let hit = c.list("cache_hit").unwrap();
        assert_eq!(hit.get(0).unwrap().as_num(), Some(0.973));
        assert!(matches!(hit.get(1), Some(V::None)), "cca 没给的照样是 null");
        assert_eq!(
            compact(&c.get("hit_tokens").unwrap()),
            "[[1170,1300],[90,150]]",
            "读缓存的、输入的 token：按周的 13 项、按天的 30 天加起来"
        );
        assert_eq!(c.str("sync").as_deref(), Some("error"));
        assert_eq!(c.get("missing").unwrap().as_int(), Some(1));
        assert_eq!(compact(&c.get("missing_names").unwrap()), r#"["mini"]"#);
        // 每一项的请求数、其中没有公开价格的；没有公开价格的模型（空的名字不要）和近 12 周的请求数
        let req = c.list("req").unwrap();
        assert_eq!(compact(&req.get(0).unwrap()), format!("[{}]", vec!["3"; 13].join(",")));
        assert_eq!(
            compact(&req.get(1).unwrap()),
            format!("[{}]", (0..30).map(|i| (i % 3).to_string()).collect::<Vec<_>>().join(","))
        );
        let unpriced = c.list("unpriced").unwrap();
        assert_eq!(compact(&unpriced.get(0).unwrap()), format!("[0,2,{}]", ["0"; 11].join(",")));
        assert_eq!(compact(&c.get("unpriced_models").unwrap()), r#"["codex-auto-review"]"#);
        assert_eq!(c.get("unpriced_n").unwrap().as_int(), Some(2));
        // 每一项的 token（输入、输出、缓存读、缓存写）：按周的 13 项、按天的 30 天，和金额一一对应
        let tk = c.list("tk").unwrap();
        assert_eq!(compact(&tk.get(0).unwrap()), format!("[{}]", vec!["[10,5,90,0]"; 13].join(",")));
        assert_eq!(compact(&tk.get(1).unwrap()), format!("[{}]", vec!["[1,5,3,1]"; 30].join(",")));
        // 按模型的：12 个以内都给，每行带着请求数、没有公开价格的、缓存命中率、token（账号的那几行才有）
        let models = c.list("models").unwrap();
        assert_eq!(models.len(), 4);
        assert_eq!(
            compact(&models.get(0).unwrap()),
            r#"["claude-opus-5-5",5000,2500,null,[1,1],[0,0],[0.8,0.5],[[80,100],[5,10]],[[20,5,80,0],[5,5,5,0]]]"#
        );
        let m1 = models.get(1).unwrap().as_list().unwrap();
        assert_eq!(m1.get(3).unwrap().as_str(), Some("claude-sonnet-5"), "按同系列估算的");
        assert!(matches!(models.get(2).unwrap().as_list().unwrap().get(0), Some(V::None)), "没按模型记下的");
        // 按设备的：用过它的几台，每台带着编号、按周按天的金额、合计、平均、缓存命中率和它的按模型的（带 token，和账号的一样）
        let devices = c.list("devices").unwrap();
        assert_eq!(devices.len(), 3, "只为诊断列出来的不给");
        let d0 = devices.get(0).unwrap().as_list().unwrap();
        let row: Vec<String> = d0.items()[..6].iter().map(|v| v.py_repr()).collect();
        assert_eq!(row, vec!["'studio'", "1", "1235", "150", "0", &format!("{}", (NOW - 7200.0) as i64)]);
        let more = d0.get(6).unwrap().as_dict().unwrap();
        assert_eq!(more.str("k").unwrap().to_string(), dev_tag("studio"));
        assert_eq!(ints(&more, "weeks"), (0..13).map(|i| i * 50).collect::<Vec<i64>>());
        assert_eq!(ints(&more, "days").iter().sum::<i64>(), 25);
        assert_eq!(
            (ints(&more, "sum"), ints(&more, "average"), ints(&more, "average_n")),
            (vec![1235, 150], vec![100, 5], vec![11, 29])
        );
        assert_eq!(compact(&more.get("cache_hit").unwrap()), "[0.9,null]");
        assert_eq!(
            compact(&more.get("models").unwrap()),
            r#"[["claude-opus-5-5",1000,100,null,[2,1],[0,0],[0.95,0.9],[[18,20],[9,10]],[[2,5,18,0],[1,5,9,0]]]]"#
        );
        assert_eq!(devices.get(1).unwrap().as_list().unwrap().get(4).unwrap().as_int(), Some(1), "很久没同步上来");
        assert_ne!(dev_tag("studio"), dev_tag("box-1"));
        assert_eq!(dev_tag("studio").len(), 16);
        let text = compact(&V::Dict(c.clone()));
        assert!(
            !text.contains("192.0.2.10") && !text.contains("\"tokens\"") && !text.contains("cache_read"),
            "不给同步出错的说明；token 是紧凑的 tk、按模型那一行的最后一样，不是 PROTOCOL 2.2 的样子：{text}"
        );
        // 设备那几行不带 token（太长时最先去掉）：设备的按模型的少后两样（和 3.9.1 及以前的 cca 给的一样），账号的照旧带着
        let dev_models = |c: &Dict| -> String {
            let devices = c.list("devices").unwrap();
            compact(&devices.get(0).unwrap().as_list().unwrap().get(6).unwrap().as_dict().unwrap().get("models").unwrap())
        };
        let lean = cost_of(&cost_fx(13, 3), CostFit::NoDeviceTokens).unwrap();
        let bare = r#"[["claude-opus-5-5",1000,100,null,[2,1],[0,0],[0.95,0.9]]]"#;
        assert_eq!(dev_models(&lean), bare);
        let lean_devices = lean.list("devices").unwrap();
        lean.set("devices", c.get("devices").unwrap());
        assert_eq!(compact(&V::Dict(lean)), compact(&V::Dict(c.clone())), "别的一样");
        // 不带 token：没有 tk，账号的按模型的每一行少最后一样，设备的同上；别的一样
        let plain = cost_of(&cost_fx(13, 3), CostFit::NoTokens).unwrap();
        assert!(plain.get("tk").is_none());
        let plain_models = plain.list("models").unwrap();
        assert_eq!(
            compact(&plain_models.get(0).unwrap()),
            r#"["claude-opus-5-5",5000,2500,null,[1,1],[0,0],[0.8,0.5],[[80,100],[5,10]]]"#
        );
        assert_eq!(dev_models(&plain), bare);
        c.pop("tk");
        c.set("models", V::List(plain_models));
        c.set("devices", V::List(lean_devices));
        assert_eq!(compact(&V::Dict(plain)), compact(&V::Dict(c.clone())));
        // brief：再去掉每一项的请求数、没有公开价格的、按模型、按设备的
        let b = cost_of(&cost_fx(13, 3), CostFit::Brief).unwrap();
        for k in ["models", "devices", "req", "unpriced", "unpriced_models", "unpriced_n", "tk"] {
            assert!(b.get(k).is_none(), "{k}");
        }
        assert!(
            b.list("weeks").is_some_and(|w| w.len() == 13) && b.get("hit_tokens").is_some() && b.get("missing_names").is_some()
        );
        // 只有一台设备用过它：只给它的编号（那一台就是整个账号）
        let one = cost_of(&cost_fx(13, 1), CostFit::Full).unwrap();
        let only = one.list("devices").unwrap();
        assert_eq!(only.len(), 1);
        assert_eq!(
            compact(&only.get(0).unwrap().as_list().unwrap().get(6).unwrap()),
            format!(r#"{{"k":"{}"}}"#, dev_tag("studio"))
        );
        // 还没有记录
        assert!(cost_of(&dict! { "weeks" => V::List(List::new()), "days" => V::List(List::new()) }, CostFit::Full).is_none());
        // 同步着的不写 sync；没有没公开价格的请求时不写 unpriced
        let ok = cost_fx(2, 1);
        ok.set("sync", dict! { "state" => "ok", "missing" => V::List(List::new()) });
        for w in ok.list("weeks").unwrap().items() {
            w.as_dict().unwrap().set("unpriced_requests", 0);
        }
        let c = cost_of(&ok, CostFit::Full).unwrap();
        assert!(
            c.get("sync").is_none()
                && c.get("missing").is_none()
                && c.get("missing_names").is_none()
                && c.get("unpriced").is_none()
        );
        assert_eq!(ints(&c, "week_hours"), vec![168, 168]);
        // 日期认不出的不写 day_date
        for d in ok.list("days").unwrap().items() {
            d.as_dict().unwrap().set("date", "11/02");
        }
        assert!(cost_of(&ok, CostFit::Full).unwrap().get("day_date").is_none());
    }

    /// 压不小的一份（测太长时少放：压过的长短跟着内容走）：照 v 的样子逐层复制，数字都换成伪随机的（seed 不一样就不一样）
    fn jitter(v: &V, seed: &mut u64) -> V {
        match v {
            V::Float(_) => V::Float((rand(seed) % 100_000) as f64 / 100.0),
            V::Int(_) => V::Int((rand(seed) % 1000) as i64),
            V::List(l) => V::from(l.items().iter().map(|x| jitter(x, seed)).collect::<Vec<V>>()),
            V::Dict(d) => {
                let out = Dict::new();
                for (k, x) in d.items() {
                    out.set(k, jitter(&x, seed));
                }
                V::Dict(out)
            }
            other => other.clone(),
        }
    }

    /// xorshift64：测试里的伪随机数
    fn rand(seed: &mut u64) -> u64 {
        *seed ^= *seed << 13;
        *seed ^= *seed >> 7;
        *seed ^= *seed << 17;
        *seed
    }

    /// n 个照 a 的样子、数字都不一样的账号
    fn noisy(a: &Dict, n: usize) -> Vec<Dict> {
        (0..n)
            .map(|i| {
                let mut seed = (i as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15);
                jitter(&V::Dict(a.clone()), &mut seed).as_dict().unwrap()
            })
            .collect()
    }

    #[test]
    fn team_and_host_cost_for_the_phone() {
        let tid = "ab".repeat(16);
        let hub = HubKind::Team(crate::cmd::hub::TeamTag::new(&tid).unwrap());
        let team = |id: &str, state: &str| {
            V::Dict(dict! {
                "id" => id, "name" => "示例 Team", "role" => "admin", "coadmin" => true, "url" => "https://hub.example.com:18445",
                "host" => "hub.example.com:18445", "device" => "studio", "state" => state, "error" => V::None, "seq" => 7, "accounts" => 5,
                "joined_epoch" => NOW - 86400.0, "server_level" => 1,
                "server_update" => dict! { "level" => 1, "need" => 2, "why" => "手机上查看账号" },
                "browser_plan" => dict! {
                    "activated" => true, "plan" => "max", "label" => "Max", "tier" => "advanced", "max_profiles" => 200, "used_profiles" => 3,
                    "expires_epoch" => NOW + 86400.0, "expired" => false, "endpoint" => "https://cca.example.com",
                    "later" => crate::list![dict! { "plan" => "pro", "label" => "Pro", "days" => 200 }],
                },
            })
        };
        let snap = dict! {
            "config" => dict! { "teams" => vec![team(&"cd".repeat(16), "error"), team(&tid, "ok")] },
            "cost_total" => dict! {
                "prices_date" => "2026-11-01", "scan" => dict! { "state" => "done", "updated_epoch" => NOW - 60.0 },
                "unattributed" => dict! { "days_usd" => 3.456, "requests" => 9 },
            },
        };
        let t = team_of(&snap, hub).unwrap();
        let text = json::dumps(&V::Dict(t.clone()), json::Fmt::new().utf8().compact());
        assert_eq!(
            text,
            format!(
                r#"{{"name":"示例 Team","role":"admin","state":"ok","seq":7,"accounts":5,"device":"studio","host":"hub.example.com:18445","coadmin":true,"joined":{},"update":"手机上查看账号","plan":{{"id":"max","label":"Max","tier":"advanced","used":3,"max":200,"exp":{},"then":"Pro"}}}}"#,
                (NOW - 86400.0) as i64,
                (NOW + 86400.0) as i64
            ),
            "只给这个配对所在的那一个 Team；不给地址里的协议、编号"
        );
        let other = HubKind::Team(crate::cmd::hub::TeamTag::new(&"ef".repeat(16)).unwrap());
        assert!(team_of(&snap, other).is_none());
        // 入口：这台服务器别的地址（手机连不上服务器自己的地址时经它们走）、这台电脑现在经哪个连；不能有入口的 Team（null）没有这两项
        let entries = |list: V, via: V| {
            let t = team(&tid, "ok").as_dict().unwrap();
            t.set("entries", list);
            t.set("via", via);
            let snap = dict! { "config" => dict! { "teams" => vec![V::Dict(t)] } };
            let got = team_of(&snap, hub).unwrap();
            (got.get("entries").map(|e| e.py_repr()), got.str("via").map(|v| v.to_string()))
        };
        let strs = |l: &[&str]| V::from(l.iter().map(|s| V::from(*s)).collect::<Vec<V>>());
        assert_eq!(entries(V::None, V::None), (None, None));
        assert_eq!(entries(strs(&[]), V::None), (Some("[]".into()), None));
        assert_eq!(
            entries(
                strs(&["entry.example.com:18445", "198.51.100.7:18446", "entry.example.com:18445"]),
                V::from("198.51.100.7:18446")
            ),
            (Some("['entry.example.com:18445', '198.51.100.7:18446']".into()), Some("198.51.100.7:18446".into()))
        );
        let many: Vec<String> = (0..12).map(|i| format!("192.0.2.{i}:18445")).collect();
        let many: Vec<&str> = many.iter().map(|s| s.as_str()).collect();
        let (list, via) = entries(strs(&many), V::from("203.0.113.9:1"));
        assert_eq!(list.unwrap().matches("192.0.2.").count(), ALT_MAX);
        assert_eq!(via, None, "不在名单里的不给");
        let m = cost_meta(&snap).unwrap();
        assert!(m.orphan.is_none() && m.removed.is_empty());
        assert_eq!(
            json::dumps(&V::Dict(m.base), json::Fmt::new().utf8().compact()),
            format!(r#"{{"prices_date":"2026-11-01","updated":{},"unattributed":346}}"#, (NOW - 60.0) as i64)
        );
        assert!(cost_meta(&dict! { "cost_total" => V::None }).is_none(), "折合金额关着");
        // 在文档里：外面的 cost、team，账号的 cost
        let a = acct(w(10.0, Some(NOW + 60.0)), V::None);
        a.set("cost", cost_fx(13, 3));
        a.set("app", dict! { "running" => true, "pid" => 42 });
        a.set("cli", dict! { "running" => true, "sessions" => 2, "since_epoch" => NOW - 600.5 });
        let accts = accts_of(&[a]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let meta = cost_meta(&snap).unwrap();
        let c = Ctx {
            salt: None,
            machine: "box",
            cost: Some(&meta),
            team: Some(&t),
            relay: None,
            host: None,
            risk: None,
            cemetery: None,
            reviewer: None,
            reviewers: None,
            macs: None,
            allow: "",
            manage: false,
            resume: false,
            sessions: &[],
            by_usd: &[],
            reviews: &[],
        };
        let doc = doc_for(&P, &refs, &c, full(1));
        let row = doc.list("accounts").unwrap().get(0).unwrap().as_dict().unwrap();
        assert_eq!(row.dict("cost").unwrap().list("models").unwrap().len(), 4);
        assert_eq!(
            (row.get("app").unwrap().as_bool(), row.get("cli").unwrap().as_int(), row.get("since").unwrap().as_int()),
            (Some(true), Some(2), Some((NOW - 601.0) as i64))
        );
        assert!(row.get("pid").is_none());
        assert_eq!(doc.dict("team").unwrap().str("name").as_deref(), Some("示例 Team"));
        assert!(doc.dict("cost").unwrap().get("brief").is_none());
        let brief = doc_for(&P, &refs, &c, Fit { weeks: true, cost: CostFit::Brief, n: 1, sessions: SessFit::Off });
        assert_eq!(brief.dict("cost").unwrap().get("brief").unwrap().as_bool(), Some(true));
        assert!(brief.list("accounts").unwrap().get(0).unwrap().as_dict().unwrap().dict("cost").unwrap().get("models").is_none());
        let off = doc_for(&P, &refs, &c, Fit { weeks: false, cost: CostFit::Off, n: 1, sessions: SessFit::Off });
        assert_eq!(off.get("cost").unwrap().as_bool(), Some(false));
        assert!(off.list("accounts").unwrap().get(0).unwrap().as_dict().unwrap().get("cost").is_none());
        assert!(off.dict("team").is_some(), "Team 的那一项一直带着");
        // 这台电脑在设备列表里的编号；它自己认不出账号的用量（unattributed.cost 里 me 的那一台，别的设备的不给）
        let total = snap.dict("cost_total").unwrap();
        let device = |id: &str, me: bool| V::Dict(dict! { "id" => id, "name" => "studio", "me" => me });
        total.set("devices", vec![device("SHA256:me", true), device("SHA256:x", false)]);
        total.dict("unattributed").unwrap().set("cost", cost_fx(2, 2));
        let meta = cost_meta(&snap).unwrap();
        assert_eq!(meta.base.str("me").unwrap().to_string(), dev_tag("SHA256:me"));
        let o = &meta.orphan.as_ref().unwrap()[0];
        assert_eq!((o.str("name").as_deref(), o.str("day_date").as_deref()), (Some("studio"), Some("2026-11-02")));
        assert_eq!((ints(o, "weeks"), ints(o, "week_hours"), ints(o, "sum")), (vec![0, 50], vec![168, 168], vec![1235, 150]));
        assert_eq!((ints(o, "days").len(), compact(&o.get("cache_hit").unwrap())), (30, "[0.9,null]".to_string()));
        assert!(o.get("devices").is_none() && o.get("sync").is_none(), "只要那一台的几个数");
        // 读缓存的和输入的 token、按模型的：那一台的按模型的那几行（手机把它和账号的一起算合计的缓存命中率、按模型的）
        assert_eq!(compact(&o.get("hit_tokens").unwrap()), "[[18,20],[9,10]]");
        assert_eq!(compact(&o.list("models").unwrap().get(0).unwrap()).split(',').next(), Some("[\"claude-opus-5-5\""));
        let c = Ctx {
            salt: None,
            machine: "box",
            cost: Some(&meta),
            team: Some(&t),
            relay: None,
            host: None,
            risk: None,
            cemetery: None,
            reviewer: None,
            reviewers: None,
            macs: None,
            allow: "",
            manage: false,
            resume: false,
            sessions: &[],
            by_usd: &[],
            reviews: &[],
        };
        assert!(doc_for(&P, &refs, &c, full(1)).dict("cost").unwrap().dict("orphan").is_some());
        let brief = doc_for(&P, &refs, &c, Fit { weeks: true, cost: CostFit::Brief, n: 1, sessions: SessFit::Off });
        // 太长时（brief）照旧带着（算进合计），和账号的一样不带按模型的
        let bo = brief.dict("cost").unwrap().dict("orphan").unwrap();
        assert!(bo.get("models").is_none() && bo.get("hit_tokens").is_some() && bo.get("sum").is_some());
        assert!(meta.base.get("orphan").is_none() && meta.base.get("brief").is_none(), "不改先算好的那一份");
        // 这台没有认不出账号的用量：cost.devices 里没有它
        let theirs = cost_fx(2, 2);
        let rest: Vec<V> =
            theirs.list("devices").unwrap().items().into_iter().filter(|d| !flag(&d.as_dict().unwrap(), "me")).collect();
        theirs.set("devices", rest);
        total.dict("unattributed").unwrap().set("cost", theirs);
        assert!(cost_meta(&snap).unwrap().orphan.is_none());
    }

    /// 代理中转（config.relay）：只给这个配对所在的 Team 的，每一边一项；说是哪个中转用代号，优选 IP 只给几个
    #[test]
    fn relay_for_the_phone() {
        let (tid, other) = ("4f".repeat(16), "0a".repeat(16));
        let hop = |name: &str, kind: &str| dict! { "name" => name, "kind" => kind };
        let cf = hop("SG-CF", "cf");
        cf.set("ips", vec![V::from("192.0.2.1"), V::from("192.0.2.2")]);
        cf.set("ips_epoch", NOW - 60.0);
        cf.set("ips_by", "test");
        let nodes: Vec<V> = ["US-A", "US-B", "US-C", "US-D"].iter().map(|n| V::Dict(dict! { "name" => *n })).collect();
        let team = |tid: &str, used: &str| {
            dict! { "team" => tid, "name" => "Lab", "use" => used, "relays" => vec![V::Dict(hop("HK-A", "proxy")), V::Dict(cf.copy())], "nodes" => nodes.clone() }
        };
        let mine = team(&tid, "SG-CF");
        mine.set("pending", true);
        let relay = dict! {
            "router" => vec![V::Dict(team(&other, "HK-A")), V::Dict(mine)], "local" => vec![V::Dict(team(&tid, "direct"))],
        };
        let snap = dict! { "config" => dict! { "relay" => relay } };
        let hub = |t: &str| HubKind::Team(TeamTag::new(t).unwrap());
        let got = relay_of(&snap, hub(&tid)).unwrap();
        let (a, b) = (id_of(&tid, "HK-A"), id_of(&tid, "SG-CF"));
        let hops = format!(
            r#"[{{"id":"{a}","name":"HK-A"}},{{"id":"{b}","name":"SG-CF","cf":true,"ips":2,"at":{},"test":true}}],"nodes":["US-A","US-B","US-C"],"count":4"#,
            (NOW - 60.0) as i64
        );
        assert_eq!(
            json::dumps(&V::List(got.clone()), json::Fmt::new().utf8().compact()),
            format!(r#"[{{"w":"router","use":"{b}","relays":{hops},"wait":true}},{{"w":"local","use":"direct","relays":{hops}}}]"#)
        );
        assert!(!json::dumps(&V::List(got.clone()), json::LINE).contains("192.0.2"), "不给 IP");
        assert_eq!(relay_of(&snap, hub(&other)).unwrap().len(), 1, "别的 Team 的配对看到它自己的");
        assert!(relay_of(&snap, hub(&"7c".repeat(16))).is_none());
        assert!(relay_of(&dict! { "config" => Dict::new() }, hub(&tid)).is_none());
        // 哪台手机都给（能不能换看 manage），太长时照样带着
        let c = Ctx { relay: Some(&got), ..cx(None) };
        let least = || Fit { weeks: false, cost: CostFit::Off, n: 0, sessions: SessFit::Off };
        assert_eq!(doc_for(&P, &[], &c, least()).list("relay").unwrap().len(), 2);

        // 几个 Team 都要经中转连的节点，现在经别的 Team 的：前几个的名字、一共几个，是哪个 Team 的只给能管理的手机
        let third = "0b".repeat(16);
        let away = |of: &[(&str, &str)]| {
            let t = team(&tid, "HK-A");
            t.set("nodes", List::new());
            t.set("shared", of.iter().map(|(n, by)| V::Dict(dict! { "name" => *n, "team" => *by })).collect::<Vec<V>>());
            let theirs = team(&other, "HK-A");
            theirs.set("name", "备用组");
            let snap = dict! { "config" => dict! { "relay" => dict! { "router" => vec![V::Dict(theirs), V::Dict(t)] } } };
            relay_of(&snap, hub(&tid)).unwrap()
        };
        let o = other.as_str();
        let list = away(&[("US-A", o), ("US-B", o), ("US-C", o), ("US-D", o)]);
        let said = |manage: bool| {
            let doc = doc_for(&P, &[], &Ctx { relay: Some(&list), manage, ..cx(None) }, least());
            let r = doc.list("relay").unwrap().items()[0].as_dict().unwrap();
            let n = |k: &str| r.get(k).and_then(|v| v.as_int());
            assert_eq!((r.list("nodes").unwrap().len(), n("count")), (0, Some(0)));
            assert_eq!((r.list("away").unwrap().len(), n("away_count")), (3, Some(4)));
            r.str("away_by")
        };
        assert_eq!((said(true).as_deref(), said(false)), (Some("备用组"), None));
        assert_eq!(said(true).as_deref(), Some("备用组"), "不改先算好的那一份");
        let two = away(&[("US-A", o), ("US-B", &third)]);
        assert!(two.items()[0].as_dict().unwrap().get("away_by").is_none(), "经几个 Team 的：不说是哪个");
        assert!(got.items().iter().all(|r| r.as_dict().unwrap().get("away").is_none()), "没有共用的没有这几项");
    }

    fn meta_of(base: Dict) -> CostMeta {
        CostMeta { base, orphan: None, removed: Vec::new() }
    }

    /// 不在账号表里的账号（cost_total.removed）：有这个 Team 的盐时按账号分开，认得出邮箱的带 aid（和账号的 aid 一样算：手机照它去重），
    /// 记不出邮箱的并成一项；没有盐、cca 没给按账号分开的、认得出邮箱的太多时一种工具并成一项。只有这台设备的（不带 devices、sync）；
    /// 太长时和账号的一样少放
    #[test]
    fn removed_for_the_phone() {
        let salt = "ab".repeat(16);
        let part = |email: V, n: i64| V::Dict(dict! { "email" => email, "accounts" => n, "cost" => cost_fx(13, 1) });
        let entry = |each: Option<Vec<V>>| {
            let e =
                dict! { "tool" => "claude", "emails" => vec![V::from("a@example.com")], "accounts" => 3, "cost" => cost_fx(13, 1) };
            if let Some(each) = each {
                e.set("each", each);
            }
            V::Dict(e)
        };
        let meta_with =
            |r: V| cost_meta(&dict! { "cost_total" => dict! { "prices_date" => "2026-11-01", "removed" => vec![r] } }).unwrap();
        let accts = accts_of(&[acct(w(10.0, None), V::None)]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let removed = |meta: &CostMeta, salt: Option<&str>, fit: Fit| -> Vec<Dict> {
            let d = doc_for(&P, &refs, &Ctx { cost: Some(meta), ..cx(salt) }, fit);
            let l = d.dict("cost").unwrap().list("removed").unwrap().items();
            l.into_iter().map(|x| x.as_dict().unwrap()).collect()
        };
        let meta = meta_with(entry(Some(vec![part(V::from("a@example.com"), 1), part(V::None, 2)])));
        let per = removed(&meta, Some(&salt), full(1));
        assert_eq!(per.len(), 2);
        let aid = per[0].str("aid").map(|s| s.to_string());
        assert_eq!(aid, far::aid_of(&salt, "claude", "a(a@example.com)"), "和账号的 aid 一样算");
        assert!(aid.is_some() && per[1].get("aid").is_none());
        assert_eq!(
            (per[0].at("n").as_int(), per[1].at("n").as_int(), per[0].str("tool").as_deref()),
            (Some(1), Some(2), Some("claude"))
        );
        let c0 = per[0].dict("cost").unwrap();
        assert!(["devices", "sync", "missing", "missing_names"].iter().all(|k| c0.get(k).is_none()), "只有这台设备的");
        assert!(c0.get("models").is_some() && c0.get("tk").is_some() && c0.get("hit_tokens").is_some());
        assert!(!compact(&V::Dict(per[0].clone())).contains("example.com"), "明文里没有邮箱");
        // 没有盐：并成一项，不带 aid
        let whole = removed(&meta, None, full(1));
        assert_eq!((whole.len(), whole[0].at("n").as_int(), whole[0].get("aid").is_none()), (1, Some(3), true));
        // 太长：和账号的一样不带每一项的 token、按模型的
        let brief = removed(&meta, Some(&salt), Fit { weeks: true, cost: CostFit::Brief, n: 1, sessions: SessFit::Off });
        assert!(brief.len() == 2 && brief.iter().all(|r| r.dict("cost").unwrap().get("models").is_none()));
        // 认得出邮箱的太多、cca 没给按账号分开的（_gui state 的那一份）：并成一项（几个账号：有按账号分开的时数这台用过的那几个）
        let many: Vec<V> = (0..=COST_REMOVED).map(|i| part(V::from(format!("u{i}@example.com")), 1)).collect();
        for (meta, n) in [(meta_with(entry(Some(many))), COST_REMOVED as i64 + 1), (meta_with(entry(None)), 3)] {
            let one = removed(&meta, Some(&salt), full(1));
            assert_eq!((one.len(), one[0].at("n").as_int(), one[0].get("aid").is_none()), (1, Some(n), true));
        }
        // 折合金额不带时没有；没有用量（cost_of 是 None）的不要
        let off = doc_for(
            &P,
            &refs,
            &Ctx { cost: Some(&meta), ..cx(Some(&salt)) },
            Fit { weeks: false, cost: CostFit::Off, n: 1, sessions: SessFit::Off },
        );
        assert_eq!(off.get("cost").unwrap().as_bool(), Some(false));
        let empty = meta_with(V::Dict(
            dict! { "tool" => "claude", "accounts" => 1, "cost" => dict! { "weeks" => List::new(), "days" => List::new() } },
        ));
        assert!(empty.removed.is_empty());
        let d = doc_for(&P, &refs, &Ctx { cost: Some(&empty), ..cx(Some(&salt)) }, full(1));
        assert!(d.dict("cost").unwrap().get("removed").is_none());
    }

    /// 以前经 Team 同步过的不在账号表里的账号（gui_snapshot_for_phone 的 mine、each[].others）：cost 只放这台电脑的那一份，别的设备的
    /// 放进 others（设备的编号照 dev_tag 算、很久没同步的标着）；只有别的设备用过的那个账号没有 cost（以前的手机不认它，不会多算）；
    /// Brief 时不放 others；没有盐、并成一项时只有这台电脑的（mine），几个账号只算这台用过的
    #[test]
    fn removed_others_for_the_phone() {
        let salt = "ab".repeat(16);
        let other = |id: &str, name: &str, stale: bool| {
            V::Dict(dict! { "id" => id, "name" => name, "stale" => stale, "cost" => cost_fx(13, 1) })
        };
        let part = |email: &str, mine: bool, others: Vec<V>| {
            V::Dict(dict! {
                "email" => email, "accounts" => 1, "cost" => if mine { V::Dict(cost_fx(13, 1)) } else { V::None }, "others" => others,
            })
        };
        let entry = V::Dict(dict! {
            "tool" => "claude", "emails" => vec![V::from("a@example.com"), V::from("b@example.com")], "accounts" => 2,
            "cost" => cost_fx(13, 1), "mine" => cost_fx(13, 1),
            "each" => vec![
                part("a@example.com", true, vec![other("dev-1", "studio", false), other("dev-2", "old-air", true)]),
                part("b@example.com", false, vec![other("dev-1", "studio", false)]),
            ],
        });
        let meta = cost_meta(&dict! { "cost_total" => dict! { "prices_date" => "2026-11-01", "removed" => vec![entry] } }).unwrap();
        let accts = accts_of(&[acct(w(10.0, None), V::None)]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let removed = |salt: Option<&str>, fit: Fit| -> Vec<Dict> {
            let d = doc_for(&P, &refs, &Ctx { cost: Some(&meta), ..cx(salt) }, fit);
            d.dict("cost").unwrap().list("removed").unwrap().items().into_iter().map(|x| x.as_dict().unwrap()).collect()
        };
        let per = removed(Some(&salt), full(1));
        assert_eq!(per.len(), 2);
        assert!(per[0].get("cost").is_some() && per[1].get("cost").is_none(), "只有别的设备用过的那个没有 cost");
        assert!(per.iter().all(|p| p.str("aid").is_some()));
        let others = |p: &Dict| -> Vec<(String, String, bool)> {
            p.list("others")
                .map(|l| l.items())
                .unwrap_or_default()
                .iter()
                .map(|o| {
                    let o = o.as_dict().unwrap();
                    assert!(o.dict("cost").unwrap().get("devices").is_none(), "一台设备的那一份不带按设备的");
                    (o.str("k").unwrap().to_string(), o.str("name").unwrap().to_string(), o.get("stale").is_some())
                })
                .collect()
        };
        assert_eq!(
            others(&per[0]),
            [(dev_tag("dev-1"), "studio".to_string(), false), (dev_tag("dev-2"), "old-air".to_string(), true)]
        );
        assert_eq!(others(&per[1]), [(dev_tag("dev-1"), "studio".to_string(), false)]);
        assert!(!compact(&V::Dict(per[0].clone())).contains("dev-1"), "设备的 id 不放，只放编号");
        // 太长（Brief）：账号那几行没带按设备的，去不了重：不放别的设备的；只剩别的设备的那一个账号整个不放
        let brief = removed(Some(&salt), Fit { weeks: true, cost: CostFit::Brief, n: 1, sessions: SessFit::Off });
        assert!(brief.len() == 1 && brief[0].get("others").is_none() && brief[0].get("cost").is_some());
        // 没有盐：并成一项，只有这台电脑的（mine），几个账号只算这台用过的
        let whole = removed(None, full(1));
        assert_eq!((whole.len(), whole[0].at("n").as_int(), whole[0].get("aid").is_none()), (1, Some(1), true));
        assert!(whole[0].get("others").is_none());
    }

    /// 经 Team 同步过的不在账号表里的账号（each[].hub）：账号摘要用那个 Team 的盐算，不管经哪个配对给手机（几个配对给的一样，和列着它的
    /// 电脑经那个 Team 的配对给的也一样）；没经 Team 同步过的、认不出那个 Team 的（这台电脑不在里面了）照这个配对的盐
    #[test]
    fn removed_aid_by_team() {
        let (home, other) = ("ab".repeat(16), "cd".repeat(16));
        let tid = "0123456789abcdef0123456789abcdef";
        let part = |email: &str, hub: Option<&str>| {
            V::Dict(dict! { "email" => email, "accounts" => 1, "cost" => cost_fx(13, 1), "hub" => hub.map_or(V::None, V::from) })
        };
        let entry = V::Dict(dict! {
            "tool" => "claude", "emails" => vec![V::from("a@example.com"), V::from("b@example.com")], "accounts" => 2,
            "cost" => cost_fx(13, 1), "mine" => cost_fx(13, 1),
            "each" => vec![part("a@example.com", Some(tid)), part("b@example.com", None)],
        });
        let snap = dict! { "cost_total" => dict! { "prices_date" => "2026-11-01", "removed" => vec![entry] } };
        let accts = accts_of(&[acct(w(10.0, None), V::None)]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let aids = |meta: &CostMeta, salt: &str| -> Vec<String> {
            let d = doc_for(&P, &refs, &Ctx { cost: Some(meta), ..cx(Some(salt)) }, full(1));
            let l = d.dict("cost").unwrap().list("removed").unwrap().items();
            l.iter().map(|x| x.as_dict().unwrap().str("aid").unwrap().to_string()).collect()
        };
        let meta = cost_meta_with(&snap, &|t| (t == tid).then(|| home.clone())).unwrap();
        let (via_home, via_other) = (aids(&meta, &home), aids(&meta, &other));
        assert_eq!(via_home[0], via_other[0], "经 Team 同步过的：哪个配对给的都一样");
        assert_eq!(Some(via_home[0].clone()), far::aid_of(&home, "claude", "a(a@example.com)"), "和那个 Team 的配对里列着它的一样");
        assert_eq!(
            Some(via_other[1].clone()),
            far::aid_of(&other, "claude", "b(b@example.com)"),
            "没经 Team 同步过的：这个配对的盐"
        );
        assert_ne!(via_home[1], via_other[1]);
        let lost = cost_meta_with(&snap, &|_| None).unwrap();
        assert_eq!(Some(aids(&lost, &other)[0].clone()), far::aid_of(&other, "claude", "a(a@example.com)"), "认不出那个 Team");
    }

    /// 第三方 API 账号那一行也带账号摘要（4.0.25 起）：照 api.<账号目录名> 和第一个 Team 的盐算，和它的折合金额经 Team 同步时的一样
    /// （第一个 Team 一样的几台电脑上名字一样的，手机认成一个）；官方账号的照旧（配对的盐）。不在账号表里的第三方 API 账号（each 的 who）
    /// 也照它算，带着别的设备的那几份。关了设备统计（没有第一个 Team）时不带：只有这台电脑的，手机不和别的电脑的并
    #[test]
    fn api_rows_carry_the_aid() {
        let (salt, home, tid) = ("ab".repeat(16), "cd".repeat(16), "0123456789abcdef0123456789abcdef");
        let api = acct(V::None, V::None);
        for (k, v) in [("key", "gw"), ("id", "gw-0a1b2c"), ("name", "gw"), ("kind", "api"), ("login", "api")] {
            api.set(k, v);
        }
        api.set("usage", V::None);
        let mut accts = accts_of(&[acct(w(10.0, None), V::None), api]);
        api_aids(&mut accts, Some(&home));
        let refs: Vec<&Acct> = accts.iter().collect();
        let other = V::Dict(dict! { "id" => "1234567890abcdef", "name" => "bob-mini", "stale" => false, "cost" => cost_fx(13, 1) });
        let part = V::Dict(dict! {
            "email" => V::None, "who" => "api.kimi-9f8e7d", "accounts" => 1, "hub" => tid, "cost" => V::None,
            "others" => vec![other],
        });
        let entry = V::Dict(dict! {
            "tool" => "claude", "emails" => V::List(List::new()), "accounts" => 1, "cost" => cost_fx(13, 1), "mine" => V::None,
            "each" => vec![part],
        });
        let snap = dict! { "cost_total" => dict! { "prices_date" => "2026-11-01", "removed" => vec![entry] } };
        let meta = cost_meta_with(&snap, &|t| (t == tid).then(|| home.clone())).unwrap();
        let aids = |refs: &[&Acct], salt: Option<&str>| -> Vec<Option<String>> {
            let d = doc_for(&P, refs, &Ctx { cost: Some(&meta), ..cx(salt) }, full(2));
            d.list("accounts").unwrap().items().iter().map(|r| r.as_dict().unwrap().str("aid").map(|s| s.to_string())).collect()
        };
        assert_eq!(
            aids(&refs, Some(&salt)),
            [far::aid_of(&salt, "claude", "工作(alice@example.com)"), presence_aid(&home, "claude", "api.gw-0a1b2c").ok()],
            "官方账号照旧，第三方 API 账号照 api.<账号目录名>、第一个 Team 的盐"
        );
        assert_eq!(aids(&refs, None)[1], presence_aid(&home, "claude", "api.gw-0a1b2c").ok(), "不看配对的盐");
        let d = doc_for(&P, &refs, &Ctx { cost: Some(&meta), ..cx(Some(&salt)) }, full(2));
        let removed = d.dict("cost").unwrap().list("removed").unwrap().items();
        let r = removed[0].as_dict().unwrap();
        assert_eq!(
            (r.str("aid").map(|s| s.to_string()), r.list("others").map(|o| o.len())),
            (presence_aid(&home, "claude", "api.kimi-9f8e7d").ok(), Some(1)),
            "不在账号表里的第三方 API 账号：照 who、经哪个 Team 同步的算，带着别的设备的"
        );
        drop(refs);
        api_aids(&mut accts, None);
        let refs: Vec<&Acct> = accts.iter().collect();
        assert_eq!(aids(&refs, Some(&salt))[1], None, "关了设备统计：第三方 API 账号那一行不带");
    }

    /// 手机的「会话用量」每种工具各算各的（照给的先后，最后一条回复新的在前）：用得多的工具不把别的挤掉
    #[test]
    fn phone_sessions_capped_per_tool() {
        let accts = accts_of(&[acct(w(10.0, None), w(20.0, None))]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let row = |i: usize, tool: &str| -> V {
            V::Dict(dict! {
                "tool" => tool, "id" => format!("s{i}"), "cwd" => V::None, "first_epoch" => NOW - 600.0 - i as f64,
                "last_epoch" => NOW - 60.0 - i as f64, "usd" => 1.0, "requests" => 1,
                "tokens" => dict! { "input" => 1, "output" => 1, "cache_read" => 0, "cache_write" => 0 },
                "accounts" => V::List(List::new()),
            })
        };
        // 认不出是谁的（没有账号）都给：Antigravity 的多出上限，后面较早的 Claude、Codex 的照样给
        let mut rows: Vec<V> = (0..SESS_PHONE + 5).map(|i| row(i, "agy")).collect();
        rows.push(row(SESS_PHONE + 5, "claude"));
        rows.push(row(SESS_PHONE + 6, "codex"));
        let sess = sessions_of(&dict! { "cost_sessions" => V::List(List::from_vec(rows)) }, NOW);
        let got: Vec<String> =
            sessions_doc(&P, &refs, &sess, false).items().iter().map(|r| json::dumps(r, json::Fmt::new().compact())).collect();
        let agy = got.iter().filter(|r| r.starts_with(r#"["agy","#)).count();
        assert_eq!((got.len(), agy), (SESS_PHONE + 2, SESS_PHONE), "{got:#?}");
        assert!(got[SESS_PHONE].starts_with(r#"["claude","#) && got[SESS_PHONE + 1].starts_with(r#"["codex","#), "{got:#?}");
    }

    #[test]
    fn recent_sessions_for_the_phone() {
        // 会话用量（_gui state 的 cost_sessions → 手机那一份的 cost.sessions）：只要 14 天以内的；用过这个配对的账号的给按配对算的账号编号，
        // 没用过账号表里的账号的（认不出的）也给、编号是 null，只用过别的账号（别的 Team 的、别的工具的）的不给；目录里的主目录写成 ~；
        // 太长时最先去掉（false：手机照它说一声），折合金额关着时没有
        let accts = accts_of(&[acct(w(10.0, None), w(20.0, None))]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let mine = "工作(alice@example.com)";
        let row = |i: usize, tool: &str, account: Option<&str>, cwd: Option<String>, z: f64| -> V {
            let who = dict! { "account" => account.map_or(V::None, V::from), "email" => V::None, "usd" => 1.0, "requests" => 7 };
            V::Dict(dict! {
                "tool" => tool, "id" => format!("s{i}"), "cwd" => cwd.map_or(V::None, V::from), "first_epoch" => z - 600.0, "last_epoch" => z,
                "usd" => 1.0 + i as f64 * 0.37, "requests" => 3 + i * 11,
                "tokens" => dict! { "input" => i * 1013, "output" => i * 7, "cache_read" => i * 90001, "cache_write" => i * 313 },
                "accounts" => V::List(List::from_vec(vec![V::Dict(who)])),
            })
        };
        let home = format!("{}/proj", *crate::core::base::HOME);
        // 带着模型、补上的、没算钱的那一个：估算的新模型、没写模型名的（""）都照原样给，记号是 1
        let models = |l: Vec<V>| V::List(List::from_vec(l));
        let rich = row(0, "claude", Some(mine), Some(home), NOW - 60.0);
        if let V::Dict(d) = &rich {
            d.set("gap_usd", 0.41);
            d.set("unpriced_requests", 2);
            d.set(
                "models",
                models(vec![
                    V::Dict(
                        dict! { "model" => "m-6", "priced_as" => "m-5", "usd" => 0.9, "requests" => 1, "unpriced_requests" => 0 },
                    ),
                    V::Dict(dict! { "model" => "", "usd" => 0.0, "requests" => 2, "unpriced_requests" => 2 }),
                ]),
            );
        }
        let mut rows = vec![
            rich,
            row(1, "claude", Some("other(bob@example.com)"), None, NOW - 120.0),
            row(2, "claude", None, Some("/srv/x".into()), NOW - 180.0),
            row(3, "codex", Some(mine), None, NOW - 240.0),
            row(4, "claude", Some(mine), None, NOW - 15.0 * 86400.0),
        ];
        let sess = sessions_of(&dict! { "cost_sessions" => V::List(List::from_vec(rows.clone())) }, NOW);
        assert_eq!(sess.len(), 4, "14 天以前的不要");
        let id = refs[0].tag(&P);
        let got: Vec<String> =
            sessions_doc(&P, &refs, &sess, false).items().iter().map(|r| json::dumps(r, json::Fmt::new().compact())).collect();
        let (z0, z2) = (NOW as i64 - 60, NOW as i64 - 180);
        assert_eq!(
            got,
            [
                format!(
                    r#"["claude","{id}","~/proj",{},{z0},100,3,[0,0,0,0],1,41,2,[["m-6",90,1,0,"m-5"],["",0,2,2,null]]]"#,
                    z0 - 600
                ),
                format!(r#"["claude",null,"/srv/x",{},{z2},174,25,[2026,14,180002,626],0,0,0,[]]"#, z2 - 600),
            ]
        );
        // 金额前面的记号（Mac App 的 allUnpriced、estimated）：都没有公开价格的 2，有按同系列估算的新模型的 1
        let mark = |usd: f64, req: i64, unp: i64, models: Vec<V>| {
            sess_mark(
                &dict! { "usd" => usd, "requests" => req, "unpriced_requests" => unp, "models" => V::List(List::from_vec(models)) },
            )
        };
        let est =
            V::Dict(dict! { "model" => "m-6", "priced_as" => "m-5", "usd" => 1.0, "requests" => 3, "unpriced_requests" => 0 });
        let unp = V::Dict(dict! { "model" => "m-9", "usd" => 0.0, "requests" => 2, "unpriced_requests" => 2 });
        // 按同系列估算、但请求都没算钱的模型不算估算（Mac App 的 estimated 也不算 allUnpriced 的模型）
        let est_unp =
            V::Dict(dict! { "model" => "m-7", "priced_as" => "m-5", "usd" => 0.0, "requests" => 2, "unpriced_requests" => 2 });
        assert_eq!(
            (
                mark(1.0, 3, 0, vec![]),
                mark(1.0, 5, 2, vec![est.clone(), unp.clone()]),
                mark(0.0, 2, 2, vec![unp]),
                mark(0.5, 3, 2, vec![est_unp, V::Dict(dict! { "model" => "m-5", "usd" => 0.5, "requests" => 1 })])
            ),
            (0, 1, 2, 0)
        );
        // 在那一份里：全带时有，太长时 false，折合金额关着时没有
        let meta = meta_of(dict! { "prices_date" => "2026-11-01", "updated" => NOW as i64 });
        let c = Ctx {
            salt: None,
            machine: "box",
            cost: Some(&meta),
            team: None,
            relay: None,
            host: None,
            risk: None,
            cemetery: None,
            reviewer: None,
            reviewers: None,
            macs: None,
            allow: "",
            manage: false,
            resume: false,
            sessions: &sess,
            by_usd: &[],
            reviews: &[],
        };
        assert_eq!(doc_for(&P, &refs, &c, full(1)).dict("cost").unwrap().list("sessions").unwrap().len(), 2);
        let lean = doc_for(&P, &refs, &c, Fit { sessions: SessFit::Off, ..full(1) });
        assert_eq!(lean.dict("cost").unwrap().get("sessions").unwrap().as_bool(), Some(false));
        assert!(doc_for(&P, &refs, &Ctx { cost: None, ..c }, full(1)).get("cost").is_none());
        // 放不下时最先去掉的是它：上限正好放得下不带它的那一份时，token 这些照旧带着
        rows =
            (5..25).map(|i| row(i, "claude", Some(mine), Some(format!("/srv/project-{i}-{}", i * 7919)), NOW - i as f64)).collect();
        let sess = sessions_of(&dict! { "cost_sessions" => V::List(List::from_vec(rows)) }, NOW);
        let c = Ctx { sessions: &sess, ..c };
        let pid = "ab".repeat(16);
        let sealed = |f: Fit| {
            let doc = doc_for(&P, &refs, &c, f);
            doc.set("at", NOW as i64);
            crypto::status_seal(&P, &pid, &doc).unwrap().str("c").unwrap().len()
        };
        let (with, without) = (sealed(full(1)), sealed(Fit { sessions: SessFit::Off, ..full(1) }));
        assert!(without < with, "{without} {with}");
        let (blob, _) = seal_within(&P, &pid, &refs, &c, NOW, without).unwrap().unwrap();
        let open = crypto::status_open(&P, &pid, &V::Dict(blob)).unwrap();
        let cost = open.dict("cost").unwrap();
        assert_eq!((cost.get("sessions").unwrap().as_bool(), cost.get("brief").is_none()), (Some(false), true), "token 这些还带着");
    }

    /// 会话的内容简介、和并行评审的关系、评审导图：别的 Team 的账号的会话不给，说不准、看不到的不说它评的是什么，别的 Team 的评审只说有这一个
    #[test]
    fn topics_and_reviews_for_the_phone() {
        let accts = accts_of(&[acct(w(10.0, None), w(20.0, None))]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let (id, z) = (refs[0].tag(&P), NOW as i64 - 60);
        let snap = format!(
            r#"{{"cost_sessions": [
                {{"tool": "claude", "id": "s1", "last_epoch": {z}, "accounts": [{{"account": "工作(alice@example.com)"}}], "topic": "{long}",
                  "reviewed": {{"count": 3, "found": 1, "last": "suspect", "at_epoch": {z}}},
                  "resume": {{"account": "工作(alice@example.com)", "why": null, "was": null, "running": false}}}},
                {{"tool": "codex", "id": "c1", "last_epoch": {z}, "topic": null, "review_of": {{"session": "s1", "topic": "修登录"}}}},
                {{"tool": "codex", "id": "c2", "last_epoch": {z}, "topic": null, "review_of": {{"session": "s2", "topic": "别的 Team 的"}}}},
                {{"tool": "codex", "id": "c3", "last_epoch": {z}, "topic": null, "review_of": {{"session": "早就没有了", "topic": "说不准"}}}},
                {{"tool": "claude", "id": "s5", "last_epoch": {z}, "topic": null,
                  "resume": {{"account": null, "why": "gone", "was": "dan@example.com", "running": true}}}},
                {{"tool": "claude", "id": "s6", "last_epoch": {z}, "topic": null, "accounts": [{{"account": "工作(alice@example.com)"}}],
                  "resume": {{"account": "其他(carol@example.com)", "why": null, "was": null, "running": false}}}}],
              "reviews": [
                {{"session": "s1", "topic": "修登录", "cwd": "/srv/x", "account": "工作(alice@example.com)", "name": "工作", "at_epoch": {z},
                  "resume": {{"account": "工作(alice@example.com)", "why": null, "was": null, "running": false}}, "by": [
                    {{"tool": "codex", "account": "乙(b@example.com)", "name": "乙", "session": "c1", "model": "gpt-6.3-astra", "effort": "xhigh", "fast": true,
                      "count": 12, "found": 5, "rounds": [{rounds}]}},
                    {{"tool": "agy", "account": null, "name": "旧的", "session": null, "model": null, "effort": null, "fast": false, "count": 1, "found": 0,
                      "rounds": [{{"at_epoch": {z}, "secs": 3, "result": "failed", "confirmed": 0, "suspects": 0}}]}}]}},
                {{"session": "s2", "topic": "别的 Team 的", "account": "其他(carol@example.com)", "name": "其他", "at_epoch": {z}, "by": []}},
                {{"session": "s3", "topic": null, "cwd": null, "account": null, "name": "删掉了", "at_epoch": {z}, "by": [], "resume": null}},
                {{"session": "g1", "tool": "agy", "topic": null, "cwd": null, "account": null, "name": "agy 的", "at_epoch": {z}, "by": [],
                  "resume": {{"account": null, "why": "gone", "was": "agy 的", "running": false}}}},
                {{"session": "s4", "topic": "太早", "account": null, "name": "x", "at_epoch": {old}, "by": []}}]}}"#,
            long = "长".repeat(TOPIC_PHONE + 5),
            old = z - 15 * 86400,
            rounds = (0..9)
                .map(|n| format!(
                    r#"{{"at_epoch": {}, "secs": 60, "result": "{}", "confirmed": {n}, "suspects": 1}}"#,
                    z + n,
                    if n == 8 { "ok" } else { "found" }
                ))
                .collect::<Vec<_>>()
                .join(", ")
        );
        let snap = json::loads(&snap).unwrap().as_dict().unwrap();
        let (sess, reviews) = (sessions_of(&snap, NOW), reviews_of(&snap, NOW));
        let rows = sessions_doc(&P, &refs, &sess, false).items();
        let tail: Vec<String> = rows
            .iter()
            .map(|r| json::dumps(&V::from(r.as_list().unwrap().items()[12..].to_vec()), json::Fmt::new().utf8().compact()))
            .collect();
        let said = format!(r#"["{}…",[3,1,"s"]]"#, "长".repeat(TOPIC_PHONE - 1));
        assert_eq!(tail, [said.as_str(), r#"[null,"修登录"]"#, r#"[null,""]"#, r#"[null,""]"#, "[]", "[]"]);
        // 允许了续接会话的手机：最后多一项 [会话的编号, 用哪个账号]。原来的账号没有了、这个配对看不到的只有编号（手机上先选一个），不能续接的不写
        let (s1, s5, s6) = (session_tag(&P, "claude", "s1"), session_tag(&P, "claude", "s5"), session_tag(&P, "claude", "s6"));
        assert!(s1 != s5 && s1 != session_tag(&P, "codex", "s1") && s1 != session_tag(&[9u8; 32], "claude", "s1"));
        assert!(super::super::peers::lower_hex(&s1, 16));
        let again = |l: List, at: usize| -> Vec<String> {
            let tail = |r: &V| r.as_list().unwrap().items().into_iter().skip(at).collect::<Vec<V>>();
            l.items().iter().map(|r| json::dumps(&V::from(tail(r)), json::Fmt::new().utf8().compact())).collect()
        };
        assert_eq!(
            again(sessions_doc(&P, &refs, &sess, true), 13),
            [
                format!(r#"[[3,1,"s"],["{s1}","{id}"]]"#),
                r#"["修登录"]"#.to_string(),
                r#"[""]"#.to_string(),
                r#"[""]"#.to_string(),
                format!(r#"[null,["{s5}"]]"#),
                format!(r#"[null,["{s6}"]]"#),
            ]
        );
        assert_eq!(
            again(reviews_doc(&P, &refs, &reviews, true), 6),
            [format!(r#"[null,["{s1}","{id}"]]"#), "[]".to_string(), format!(r#"["agy",["{}"]]"#, session_tag(&P, "agy", "g1"))],
            "Claude Code 的会话工具那一项是 null"
        );
        let got: Vec<String> = reviews_doc(&P, &refs, &reviews, false)
            .items()
            .iter()
            .map(|r| json::dumps(r, json::Fmt::new().utf8().compact()))
            .collect();
        let kept: Vec<String> = (1..9).map(|n| format!(r#"[{},"{}",{n},1]"#, z + n, if n == 8 { "o" } else { "f" })).collect();
        assert_eq!(
            got,
            [
                format!(
                    r#"["{id}",null,"修登录","/srv/x",{z},[["codex",null,null,"gpt-6.3-astra","xhigh",1,12,5,[{}]],["agy",null,"旧的","","",0,1,0,[[{z},"x",0,0]]]]]"#,
                    kept.join(",")
                ),
                format!(r#"[null,"删掉了",null,null,{z},[]]"#),
                format!(r#"[null,"agy 的",null,null,{z},[],"agy"]"#),
            ],
            "一个评审只带最后 {REVIEWS_PHONE_ROUNDS} 次；不是 Claude Code 的会话最后写是哪种工具的"
        );
        // 太长时会话用量先去掉，导图后去掉；没有评审过的不写
        let meta = meta_of(dict! { "prices_date" => "2026-11-01", "updated" => NOW as i64 });
        let c = Ctx { cost: Some(&meta), sessions: &sess, reviews: &reviews, ..cx(None) };
        let has = |f: SessFit| {
            let doc = doc_for(&P, &refs, &c, Fit { sessions: f, ..full(1) });
            let listed = |d: &Dict, k: &str| d.get(k).map(|v| v.as_list().is_some());
            (listed(&doc.dict("cost").unwrap(), "sessions"), listed(&doc, "reviews"))
        };
        for (f, want) in [
            (SessFit::Both, (true, true)),
            (SessFit::Recent, (true, true)),
            (SessFit::Map, (false, true)),
            (SessFit::Off, (false, false)),
        ] {
            assert_eq!(has(f), (Some(want.0), Some(want.1)), "{f:?}");
        }
        let off = doc_for(&P, &refs, &Ctx { cost: None, ..c }, full(1));
        assert!(off.get("cost").is_none() && off.list("reviews").is_some_and(|l| l.len() == 3), "折合金额关着也有导图");
        assert!(doc_for(&P, &refs, &cx(None), full(1)).get("reviews").is_none());
    }

    /// 按金额挑的那一份（cost.sessions_by_usd，手机的「会话用量」按金额看）：_gui state 的两份并在一起、去掉重的，只要 14 天以内的、
    /// 这个配对看得到的，金额多的在前（一样多时最后使用的在前），每种工具最多 SESS_PHONE 个（sessions_doc，同最后使用的那一份）；
    /// 放不下时先去掉它（false），最后使用的那一份还带着
    #[test]
    fn phone_sessions_by_usd() {
        let accts = accts_of(&[acct(w(10.0, None), w(20.0, None))]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let mine = "工作(alice@example.com)";
        let row = |id: &str, tool: &str, account: Option<&str>, usd: f64, z: f64, cwd: Option<String>| -> V {
            let who = dict! { "account" => account.map_or(V::None, V::from), "email" => V::None, "usd" => usd, "requests" => 1 };
            V::Dict(dict! {
                "tool" => tool, "id" => id, "cwd" => cwd.map_or(V::None, V::from), "first_epoch" => z - 60.0, "last_epoch" => z,
                "usd" => usd, "requests" => 1, "tokens" => dict! { "input" => 1, "output" => 1, "cache_read" => 0, "cache_write" => 0 },
                "accounts" => V::List(List::from_vec(vec![V::Dict(who)])),
            })
        };
        let list = |v: Vec<V>| V::List(List::from_vec(v));
        let other = Some("other(bob@example.com)");
        // 两份里重的（r1、r3、r4）只要一个；b3 只在按金额的那一份里（更早、金额多）；old 是 14 天以前的；r3 只用过别的账号（不给），r4 认不出是谁的（给）
        let snap = dict! {
            "cost_sessions" => list(vec![
                row("r5", "claude", None, 2.0, NOW - 30.0, None),
                row("r1", "claude", Some(mine), 2.0, NOW - 60.0, None),
                row("r2", "claude", None, 0.5, NOW - 120.0, None),
                row("r3", "claude", other, 9.0, NOW - 180.0, None),
                row("r4", "codex", None, 1.0, NOW - 240.0, None),
            ]),
            "cost_sessions_by_usd" => list(vec![
                row("old", "claude", Some(mine), 50.0, NOW - 20.0 * 86400.0, None),
                row("r3", "claude", other, 9.0, NOW - 180.0, None),
                row("b3", "claude", None, 5.0, NOW - 10.0 * 86400.0, None),
                row("r1", "claude", Some(mine), 2.0, NOW - 60.0, None),
                row("r4", "codex", None, 1.0, NOW - 240.0, None),
            ]),
        };
        let picked = |l: &List| -> Vec<(i64, i64)> {
            l.items()
                .iter()
                .map(|r| r.as_list().unwrap())
                .map(|r| (r.at(5).as_int().unwrap(), NOW as i64 - r.at(4).as_int().unwrap()))
                .collect()
        };
        let (recent, by_usd) = (sessions_of(&snap, NOW), sessions_by_usd_of(&snap, NOW));
        assert_eq!(
            picked(&sessions_doc(&P, &refs, &by_usd, false)),
            [(500, 10 * 86400), (200, 30), (200, 60), (100, 240), (50, 120)],
            "金额多的在前、一样多时最后使用的在前；14 天以前的、只用过别的账号的不要，重的只一个"
        );
        let meta = meta_of(dict! { "prices_date" => "2026-11-01", "updated" => NOW as i64 });
        let c = Ctx {
            salt: None,
            machine: "box",
            cost: Some(&meta),
            team: None,
            relay: None,
            host: None,
            risk: None,
            cemetery: None,
            reviewer: None,
            reviewers: None,
            macs: None,
            allow: "",
            manage: false,
            resume: false,
            sessions: &recent,
            by_usd: &by_usd,
            reviews: &[],
        };
        let cost = |f: SessFit| doc_for(&P, &refs, &c, Fit { sessions: f, ..full(1) }).dict("cost").unwrap();
        let both = cost(SessFit::Both);
        assert_eq!((both.list("sessions").unwrap().len(), both.list("sessions_by_usd").unwrap().len()), (4, 5));
        let recent_only = cost(SessFit::Recent);
        assert_eq!(
            (recent_only.list("sessions").unwrap().len(), recent_only.get("sessions_by_usd").unwrap().as_bool()),
            (4, Some(false))
        );
        let off = cost(SessFit::Off);
        assert_eq!((off.get("sessions").unwrap().as_bool(), off.get("sessions_by_usd").is_none()), (Some(false), true));
        let none = dict! { "cost_sessions" => list(vec![]), "cost_sessions_by_usd" => list(vec![]) };
        let (r0, u0) = (sessions_of(&none, NOW), sessions_by_usd_of(&none, NOW));
        let empty = doc_for(&P, &refs, &Ctx { sessions: &r0, by_usd: &u0, ..c }, full(1)).dict("cost").unwrap();
        assert!(empty.get("sessions").is_none() && empty.get("sessions_by_usd").is_none(), "都没有时都不写");
        // 放不下时先去掉按金额挑的那一份：上限正好放得下只带最后使用的那一份时，它还带着
        let many: Vec<V> = (5..25)
            .map(|i| {
                row(
                    &format!("u{i}"),
                    "claude",
                    Some(mine),
                    30.0 + i as f64,
                    NOW - 86400.0 - i as f64,
                    Some(format!("/srv/p-{i}-{}", i * 7919)),
                )
            })
            .collect();
        let snap = dict! { "cost_sessions" => snap.get("cost_sessions").unwrap(), "cost_sessions_by_usd" => list(many) };
        let (recent, by_usd) = (sessions_of(&snap, NOW), sessions_by_usd_of(&snap, NOW));
        let c = Ctx { sessions: &recent, by_usd: &by_usd, ..c };
        let pid = "ab".repeat(16);
        let sealed = |f: SessFit| {
            let doc = doc_for(&P, &refs, &c, Fit { sessions: f, ..full(1) });
            doc.set("at", NOW as i64);
            crypto::status_seal(&P, &pid, &doc).unwrap().str("c").unwrap().len()
        };
        let (with, without) = (sealed(SessFit::Both), sealed(SessFit::Recent));
        assert!(without < with, "{without} {with}");
        let (blob, _) = seal_within(&P, &pid, &refs, &c, NOW, without).unwrap().unwrap();
        let open = crypto::status_open(&P, &pid, &V::Dict(blob)).unwrap();
        let cost = open.dict("cost").unwrap();
        assert_eq!(
            (cost.list("sessions").map(|l| l.len()), cost.get("sessions_by_usd").unwrap().as_bool()),
            (Some(4), Some(false))
        );
    }

    #[test]
    fn too_long_drops_in_order() {
        // 账号多到放不下：先去掉折合金额里的 token（设备那几行的、再是账号的），再去掉按模型、按设备的，再去掉每周用量，再去掉折合金额，最后少放账号。压过的长短跟着内容走：
        // 用数字都不一样的账号（noisy）和小一点的上限
        let a = acct(w(10.0, Some(NOW + 60.0)), w(20.0, Some(NOW + 86400.0)));
        a.set("cost", cost_fx(13, 6));
        let weeks: Vec<V> = (0..13)
            .map(|i| {
                V::Dict(dict! {
                    "start_epoch" => NOW - (13 - i) as f64 * 604800.0, "end_epoch" => NOW - (12 - i) as f64 * 604800.0, "used_percent" => 50,
                    "resets" => 0, "current" => i == 12, "partial" => false,
                })
            })
            .collect();
        a.set("usage_weeks", dict! { "since_epoch" => 1.0, "weeks" => weeks, "summary" => dict! { "weeks" => 12, "average_percent" => 50, "maxed" => 0, "under_half" => 0 } });
        let meta = meta_of(dict! { "prices_date" => "2026-11-01", "updated" => NOW as i64 });
        let c = Ctx {
            salt: None,
            machine: "box",
            cost: Some(&meta),
            team: None,
            relay: None,
            host: None,
            risk: None,
            cemetery: None,
            reviewer: None,
            reviewers: None,
            macs: None,
            allow: "",
            manage: false,
            resume: false,
            sessions: &[],
            by_usd: &[],
            reviews: &[],
        };
        let pid = "ab".repeat(16);
        const LIMIT: usize = 8000;
        let fits = |n: usize| -> (Option<bool>, bool, bool, usize, bool) {
            let many = noisy(&a, n);
            let accts = accts_of(&many);
            let refs: Vec<&Acct> = accts.iter().collect();
            let (blob, _) = seal_within(&P, &pid, &refs, &c, NOW, LIMIT).unwrap().unwrap();
            assert!(blob.str("c").unwrap().len() <= LIMIT);
            let open = crypto::status_open(&P, &pid, &V::Dict(blob)).unwrap();
            let cost = open.get("cost").unwrap();
            let brief = cost.as_dict().map(|d| d.truthy("brief"));
            let first = open.list("accounts").unwrap().get(0).unwrap().as_dict().unwrap();
            let tk = first.dict("cost").is_some_and(|c| c.get("tk").is_some());
            (brief, first.dict("weeks").is_some(), first.dict("cost").is_some(), open.list("accounts").unwrap().len(), tk)
        };
        assert_eq!(fits(1), (Some(false), true, true, 1, true), "放得下：全带");
        let mut seen = Vec::new();
        for n in [2, 3, 4, 6, 8, 12, 16, 24, 32, 48, 64, 96, 128, 192, 256, 384] {
            let (brief, weeks, cost, shown, tk) = fits(n);
            seen.push((brief, weeks, cost, shown == n, tk));
            if shown < n {
                break;
            }
        }
        // 每一档都照先后：先去掉 token，brief 之后才去掉每周用量，去掉每周用量之后才去掉折合金额，都去掉了才少放账号
        for (brief, weeks, cost, all, tk) in &seen {
            match brief {
                Some(false) => assert!(*weeks && *cost && *all),
                Some(true) => assert!(*cost && *all && !*tk),
                None => assert!(!*weeks && !*cost),
            }
            if !*all {
                assert!(brief.is_none() && !*weeks && !*cost);
            }
        }
        assert!(seen.iter().any(|s| s.0 == Some(true)), "{seen:?}");
        assert!(seen.iter().any(|s| s.0 == Some(true) && !s.1), "{seen:?}");
        assert!(seen.iter().any(|s| s.0.is_none() && s.3), "{seen:?}");
        assert!(seen.iter().any(|s| !s.3), "{seen:?}");
        // 不带 token 的那一档（只比全带的短一点，按账号的个数扫不一定碰得到）：上限正好放得下它、放不下全带的时，别的都带着
        let many = noisy(&a, 2);
        let accts = accts_of(&many);
        let refs: Vec<&Acct> = accts.iter().collect();
        let sealed = |cost| {
            let doc = doc_for(&P, &refs, &c, Fit { weeks: true, cost, n: 2, sessions: SessFit::Off });
            doc.set("at", NOW as i64);
            crypto::status_seal(&P, &pid, &doc).unwrap().str("c").unwrap().len()
        };
        let (full, plain) = (sealed(CostFit::Full), sealed(CostFit::NoTokens));
        assert!(plain < full, "{plain} {full}");
        let (blob, _) = seal_within(&P, &pid, &refs, &c, NOW, plain).unwrap().unwrap();
        let open = crypto::status_open(&P, &pid, &V::Dict(blob)).unwrap();
        let first = open.list("accounts").unwrap().get(0).unwrap().as_dict().unwrap();
        let cost = first.dict("cost").unwrap();
        assert!(cost.get("tk").is_none() && cost.get("models").is_some() && cost.get("devices").is_some());
        assert!(
            first.dict("weeks").is_some()
                && !open.dict("cost").unwrap().truthy("brief")
                && open.list("accounts").unwrap().len() == 2
        );
    }

    #[test]
    fn detail_fits_once_compressed() {
        // 压过以后：13 个账号都带着按模型的、6 台设备的按设备的、每一项和每个模型的 token，数字都不一样，也放得下（2026-11-28 在一台 Mac 上量过：真实的 13 个账号
        // 带上这些，JSON 四万三千字节，没压的放不下；压过八千三百字节，密文一万一千多个字符）。设备那几行的 token 数字都不一样时放不下，先去掉的是它们
        // （NoDeviceTokens），账号的照旧带着
        let a = acct(w(10.0, Some(NOW + 60.0)), w(20.0, Some(NOW + 86400.0)));
        a.set("cost", cost_fx(13, 6));
        let many = noisy(&a, 13);
        let accts = accts_of(&many);
        let refs: Vec<&Acct> = accts.iter().collect();
        let meta = meta_of(dict! { "prices_date" => "2026-11-01", "updated" => NOW as i64 });
        let c = Ctx {
            salt: None,
            machine: "box",
            cost: Some(&meta),
            team: None,
            relay: None,
            host: None,
            risk: None,
            cemetery: None,
            reviewer: None,
            reviewers: None,
            macs: None,
            allow: "",
            manage: false,
            resume: false,
            sessions: &[],
            by_usd: &[],
            reviews: &[],
        };
        let pid = "ab".repeat(16);
        let (blob, _) = seal_doc(&P, &pid, &refs, &c, NOW).unwrap().unwrap();
        let open = crypto::status_open(&P, &pid, &V::Dict(blob)).unwrap();
        assert!(!open.dict("cost").unwrap().truthy("brief"));
        let accounts = open.list("accounts").unwrap();
        assert_eq!(accounts.len(), 13);
        assert!(accounts.items().iter().all(|r| r
            .as_dict()
            .unwrap()
            .dict("cost")
            .is_some_and(|c| c.list("devices").is_some_and(|d| d.len() == 6) && c.get("tk").is_some())));
    }

    #[test]
    fn rounds_and_later() {
        let r = NOW + 3600.0;
        let accts = accts_of(&[acct(w(100.0, Some(r)), w(100.0, Some(NOW + 9.0 * 86400.0)))]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let (keep, fresh, back) = plan(&P, &refs, &Dict::new(), NOW);
        assert!(keep.is_empty());
        assert_eq!(fresh.iter().map(|f| f.slot).collect::<Vec<_>>(), vec!["five_hour", "seven_day"], "第一次看到：两个都推");
        assert_eq!(back.len(), 1, "8 天以后才重置的不交给服务器（它不收）");
        assert_eq!((back[0].at, back[0].slot), (r, "five_hour"));
        assert!(back[0].id.len() == 16 && back[0].place.len() == 16 && fresh[0].id.len() == 16);
        // 推成了记下；下一次查到的重置时间差一两秒：同一轮，不再推，编号也一样
        let noted = Dict::new();
        for f in &fresh {
            noted.set(f.key.as_str(), f.anchor);
        }
        let accts2 = accts_of(&[acct(w(100.0, Some(r + 2.0)), w(100.0, Some(NOW + 9.0 * 86400.0 + 1.0)))]);
        let refs2: Vec<&Acct> = accts2.iter().collect();
        let (keep2, fresh2, back2) = plan(&P, &refs2, &noted, NOW + 300.0);
        assert!(fresh2.is_empty(), "同一轮");
        assert_eq!(keep2.len(), 2);
        assert_eq!(back2[0].id, back[0].id, "到点再推的那一条也是同一条（服务器照它去重）");
        // 下一轮（晚了 5 小时）：再推
        let accts3 = accts_of(&[acct(w(100.0, Some(r + 5.0 * 3600.0)), V::None)]);
        let refs3: Vec<&Acct> = accts3.iter().collect();
        let (_, fresh3, back3) = plan(&P, &refs3, &noted, NOW + 4.0 * 3600.0);
        assert_eq!(fresh3.len(), 1);
        assert_ne!(fresh3[0].id, fresh[0].id);
        assert_eq!(back3[0].place, back[0].place, "服务器上还是那个位置：换成新的这一条");
        // 不再用完了：推过的记到过了重置时间一天
        let accts4 = accts_of(&[acct(w(10.0, Some(r)), V::None)]);
        let refs4: Vec<&Acct> = accts4.iter().collect();
        assert_eq!(plan(&P, &refs4, &noted, NOW + 600.0).0.len(), 2);
        assert_eq!(plan(&P, &refs4, &noted, r + FORGET + 1.0).0.len(), 1, "5 小时的那一项忘掉了（本周的还没到）");
        // 不知道什么时候重置的：还用完着时记着，不用完了就忘掉
        let accts5 = accts_of(&[acct(w(100.0, None), V::None)]);
        let refs5: Vec<&Acct> = accts5.iter().collect();
        let (_, f5, b5) = plan(&P, &refs5, &Dict::new(), NOW);
        assert!(f5.len() == 1 && b5.is_empty() && f5[0].anchor == 0.0);
        let n5 = dict! { f5[0].key.as_str() => 0.0 };
        assert!(plan(&P, &refs5, &n5, NOW).1.is_empty());
        assert!(plan(&P, &refs4, &n5, NOW).0.is_empty());
    }

    #[test]
    fn notes() {
        let accts = accts_of(&[acct(w(100.0, Some(NOW + 3600.0)), V::None)]);
        let a = &accts[0];
        let n = usage_note(
            "0123456789abcdef",
            a,
            "fedcba9876543210",
            Some("aa".repeat(16)),
            "box",
            "five_hour",
            Some(NOW + 3600.0),
            false,
            NOW,
        );
        assert_eq!((n.str("kind").unwrap().to_string(), n.str("event").unwrap().to_string()), ("usage".into(), "used_up".into()));
        assert!(n.str("body").unwrap().starts_with("5 小时的额度用完了，") && n.str("body").unwrap().ends_with(" 恢复"));
        assert_eq!(n.str("subtitle").unwrap().to_string(), "工作 · Claude Code");
        let b = usage_note("0123456789abcdef", a, "fedcba9876543210", None, "box", "seven_day", Some(NOW + 3600.0), true, NOW);
        assert_eq!(b.str("body").unwrap().to_string(), "本周的额度恢复了，可以接着用了");
        assert_eq!(b.get("at").unwrap().as_int(), Some(NOW as i64 + 3600), "到点推的：时间是恢复的那一刻");
        assert!(b.get("aid").is_none());
        let sealed = crypto::note_seal(&P, &"ab".repeat(16), &n).unwrap();
        assert!(sealed.str("c").unwrap().len() <= crate::server::PUSH_BLOB, "服务器收得下");
        assert!(!json::dumps(&V::Dict(n), json::Fmt::new().utf8().compact()).contains("example.com"));
    }

    /// 快照里账号的 safeguard（PROTOCOL 2.2）
    fn guarded(today: i64, alert: f64, until: Option<f64>) -> Dict {
        let kind = |code: &str, text: &str, n: i64| V::Dict(dict! { "code" => code, "text" => text, "count" => n });
        dict! {
            "today" => today, "week" => 3, "month" => 5, "total" => 12, "last_epoch" => alert + 0.46,
            "kinds" => vec![kind("cyber", "网络安全", 9), kind("", "没写类别", 1)], "level" => 2,
            "pause" => until.map(|t| dict! { "minutes" => 30, "until_epoch" => t }), "next_minutes" => 60, "alert_epoch" => alert,
        }
    }

    fn guarded_snap(rows: Vec<Dict>) -> Dict {
        let rows: Vec<V> = rows.into_iter().map(V::Dict).collect();
        let tool = dict! { "id" => "claude", "label" => "Claude Code", "accounts" => rows };
        dict! {
            "tools" => vec![V::Dict(tool)],
            "safeguard" => dict! {
                "on" => true, "warn" => true, "since_epoch" => NOW - 9e6, "day_ends_epoch" => NOW + 100.0, "week_ends_epoch" => NOW + 200.0,
                "month_ends_epoch" => NOW + 300.5, "unattributed" => dict! { "today" => 0, "week" => 0, "month" => 1, "total" => 2 },
            },
        }
    }

    #[test]
    fn safeguard_for_the_phone() {
        let json_of = |d: &Dict| json::dumps(&V::Dict(d.clone()), json::Fmt::new().utf8().compact());
        let a = acct(V::None, V::None);
        a.set("safeguard", guarded(2, NOW - 60.0, Some(NOW + 1740.5)));
        let quiet = acct(V::None, V::None);
        quiet.set(
            "safeguard",
            dict! { "today" => 0, "week" => 0, "month" => 0, "total" => 0, "kinds" => List::new(), "pause" => V::None },
        );
        let snap = guarded_snap(vec![a, quiet, acct(V::None, V::None)]);
        let accts = accounts(&snap, NOW);
        assert_eq!(
            json_of(&accts[0].row.dict("sg").unwrap()),
            format!(
                r#"{{"d":2,"w":3,"m":5,"t":12,"next":60,"last":{},"k":[["cyber","网络安全",9],["","没写类别",1]],"until":{},"mins":30}}"#,
                NOW as i64 - 60,
                NOW as i64 + 1740
            )
        );
        assert!(accts[1].row.get("sg").is_none() && accts[2].row.get("sg").is_none(), "没触发过的、旧版的不写");
        let host = host_of(&snap, Switches::of(None), &[], None, None);
        let n = NOW as i64;
        assert_eq!(
            json_of(&host.dict("safeguard").unwrap()),
            format!(r#"{{"on":true,"warn":true,"since":{},"ends":[{},{},{}],"none":2}}"#, n - 9_000_000, n + 100, n + 200, n + 300)
        );
        assert!(host_of(&dict! {}, Switches::of(None), &[], None, None).get("safeguard").is_none());
    }

    #[test]
    fn actual_models_for_the_phone() {
        let json_of = |d: &Dict| json::dumps(&V::Dict(d.clone()), json::Fmt::new().utf8().compact());
        let row = |verdict: &str, source: &str, asked: V, actual: &str, n: i64| {
            V::Dict(dict! {
                "source" => source, "asked" => asked, "actual" => actual, "verdict" => verdict, "requests" => n,
                "first_epoch" => NOW as i64 - 7200, "last_epoch" => NOW as i64 - 3600,
            })
        };
        let view = |rows: Vec<V>, more: i64| {
            let n: i64 = rows.iter().filter_map(|r| r.as_dict()).map(|r| r.at("requests").as_int().unwrap()).sum();
            dict! { "days" => 30, "requests" => n, "differs" => 735, "rows" => rows, "more" => more }
        };
        let a = acct(V::None, V::None);
        a.set(
            "actual_models",
            view(
                vec![
                    row("variant", "cli", V::from("Gemini Carbon (High)"), "gemini-4-carbon-ultra-b", 735),
                    row("same", "cli", V::None, "gemini-4-neon", 9000),
                ],
                0,
            ),
        );
        let many = acct(V::None, V::None);
        let rows: Vec<V> =
            (0..ACT_ROWS + 2).map(|i| row("other", "cli", V::from("Gemini Neon (High)"), &format!("gemini-4-x{i}"), 1)).collect();
        many.set("actual_models", view(rows, 3));
        let snap = guarded_snap(vec![a, many, acct(V::None, V::None)]);
        snap.set(
            "actual_models",
            dict! { "days" => 30, "unattributed" => view(vec![row("same", "app", V::None, "gemini-4-neon", 2)], 0) },
        );
        let accts = accounts(&snap, NOW);
        let (t0, t1) = (NOW as i64 - 7200, NOW as i64 - 3600);
        assert_eq!(
            json_of(&accts[0].row.dict("act").unwrap()),
            format!(
                r#"{{"n":9735,"d":735,"days":30,"rows":[["variant","cli","Gemini Carbon (High)","gemini-4-carbon-ultra-b",735,{t0},{t1}],["same","cli","","gemini-4-neon",9000,{t0},{t1}]]}}"#
            )
        );
        let cut = accts[1].row.dict("act").unwrap();
        assert_eq!((cut.list("rows").unwrap().len(), cut.at("more").as_int()), (ACT_ROWS, Some(5)), "多的行只说还有几行");
        assert!(accts[2].row.get("act").is_none(), "没有记录的、旧版的不写");
        let host = host_of(&snap, Switches::of(None), &[], None, None);
        assert_eq!(
            json_of(&host.dict("act").unwrap()),
            format!(r#"{{"n":2,"d":735,"days":30,"rows":[["same","app","","gemini-4-neon",2,{t0},{t1}]]}}"#)
        );
        assert!(host_of(&dict! {}, Switches::of(None), &[], None, None).get("act").is_none());
        // 太长、不带每周用量时一起去掉
        let refs: Vec<&Acct> = accts.iter().collect();
        let c = Ctx { host: Some(&host), ..cx(None) };
        let full = doc_for(&P, &refs, &c, Fit { weeks: true, cost: CostFit::Off, n: 3, sessions: SessFit::Off });
        assert!(full.dict("act").is_some() && full.list("accounts").unwrap().at(0).as_dict().unwrap().dict("act").is_some());
        let lean = doc_for(&P, &refs, &c, Fit { weeks: false, cost: CostFit::Off, n: 3, sessions: SessFit::Off });
        assert!(lean.get("act").is_none() && lean.list("accounts").unwrap().at(0).as_dict().unwrap().get("act").is_none());
    }

    #[test]
    fn safeguard_notes_back_off() {
        let (t0, until) = (NOW - 60.0, NOW + 1740.0);
        let round = |g: Dict, noted: &Dict| {
            let a = acct(V::None, V::None);
            a.set("safeguard", g);
            let accts = accounts(&guarded_snap(vec![a]), NOW);
            let keep = Dict::new();
            let due = slow_plan(&P, &accts.iter().collect::<Vec<_>>(), noted, &keep);
            (keep, due)
        };
        let (keep, due) = round(guarded(2, t0, Some(until)), &Dict::new());
        assert!(keep.is_empty() && due.len() == 1 && due[0].2 == until);
        assert!(round(guarded(2, t0, None), &Dict::new()).1.is_empty(), "关着提醒的不推");
        assert!(round(guarded(2, t0, Some(NOW - 1.0)), &Dict::new()).1.is_empty(), "建议停的时候过了：不补推");
        // 推过的：同一次的不再推，过了建议停的时候也记着，再触发时没到该弹的那一级还是它
        let noted = dict! { due[0].1.as_str() => t0 };
        for g in [guarded(2, t0, Some(until)), guarded(0, t0, None), guarded(3, t0, Some(NOW + 9000.0))] {
            let (keep, due) = round(g, &noted);
            assert!(due.is_empty() && number(&keep, &noted.keys()[0]) == Some(t0));
        }
        assert_eq!(round(guarded(4, NOW - 1.0, Some(until)), &noted).1.len(), 1, "该弹的下一次");

        let accts = accts_of(&[acct(V::None, V::None)]);
        let a = &accts[0];
        let atag = a.tag(&P);
        let n = slow_note("0123456789abcdef", a, &atag, Some("aa".repeat(16)), "box", 2, until, NOW);
        assert!(n.get("kind").is_none() && n.str("sid").as_deref() == Some(NO_SESSION), "旧版的 App 也显示得出来");
        assert_eq!(n.str("subtitle").unwrap().to_string(), "工作 · Claude Code");
        let body = n.str("body").unwrap().to_string();
        assert!(body.starts_with("今天第 2 次，建议停到 ") && body.ends_with(" 再用"), "{body}");
        let about = n.dict("safeguard").unwrap();
        assert_eq!((about.str("account").unwrap().to_string(), about.at("today").as_int()), (atag.clone(), Some(2)));
        let sealed = crypto::note_seal(&P, &"ab".repeat(16), &n).unwrap();
        assert!(sealed.str("c").unwrap().len() <= crate::server::PUSH_BLOB, "服务器收得下");
        assert!(!json::dumps(&V::Dict(n), json::Fmt::new().utf8().compact()).contains("example.com"));
        // 同一个 Team 里几台电脑说的是同一次：编号一样；没有 Team 的盐时按配对算
        let id = |p: &[u8], salt, aid| slow_id(p, salt, aid, &atag, t0);
        assert_eq!(id(&P, Some("s"), Some("a")), id(&[8; 32], Some("s"), Some("a")));
        assert_ne!(id(&P, None, None), id(&[8; 32], None, None));
        assert_ne!(id(&P, None, None), slow_id(&P, None, None, &atag, t0 + 0.001));
    }

    #[test]
    fn health_why_and_team_for_the_phone() {
        // 出口检测（health → net：不给出口 IP、运营商、说明，没成时给原因；从没测过是 {}）、can_why（只给 app、cli）、第三方 API 的模型（不给接口的地址）、
        // 套餐过时、是哪个 Team 给的（不在 config.teams 里的 Team 不写）
        let l = |xs: Vec<V>| V::List(List::from_vec(xs));
        let json_of = |d: &Dict| json::dumps(&V::Dict(d.clone()), json::Fmt::new().utf8().compact());
        let tid = "ab".repeat(16);
        let a = acct(w(10.0, Some(NOW + 60.0)), V::None);
        a.set(
            "health",
            dict! {
                "version" => 1, "checked_at" => NOW - 100.5, "age_seconds" => 100, "stale" => false, "applies" => true, "source" => "check",
                "result" => "restricted", "ip" => "203.0.113.1", "country" => "XX", "org" => "Example Networks", "trust" => 40,
                "restricted_region" => "某地\u{202e}", "message" => "203.0.113.1 · XX · Example Networks",
                "leak" => dict! { "dns" => "leak", "webrtc" => "note", "line" => "DNS 203.0.113.9", "dns_message" => "203.0.113.9" },
            },
        );
        a.set("can_why", dict! { "app" => "app_missing", "web" => "no_chrome" });
        a.set("team", tid.as_str());
        a.dict("usage").unwrap().set("outdated_login_plan", "Pro");
        let api = acct(V::None, V::None);
        api.set("kind", "api");
        api.set("login", "api");
        api.set("usage", V::None);
        api.set("api", dict! { "host" => "api.example.com", "model" => "model-x" });
        api.set(
            "health",
            dict! {
                "result" => "api_unreachable", "why" => "节点的服务器拒绝连接", "message" => "连不上 https://api.example.com：节点的服务器拒绝连接",
                "stale" => true, "applies" => false, "leak" => V::None, "checked_at" => V::None, "source" => "launch", "trust" => V::None,
                "trust_label" => "",
            },
        );
        api.set("team", "ef".repeat(16));
        let fresh = acct(V::None, V::None);
        fresh.set("can_why", Dict::new());
        let tool =
            dict! { "id" => "claude", "label" => "Claude Code", "accounts" => l(vec![V::Dict(a), V::Dict(api), V::Dict(fresh)]) };
        let team = dict! { "id" => tid.as_str(), "name" => "示例 Team", "role" => "member" };
        let snap = dict! { "tools" => l(vec![V::Dict(tool)]), "config" => dict! { "teams" => l(vec![V::Dict(team)]) } };
        let accts = accounts(&snap, NOW);
        let refs: Vec<&Acct> = accts.iter().collect();
        let doc = doc_for(&P, &refs, &cx(None), full(3));
        let text = json_of(&doc);
        for no in ["203.0.113", "Example Networks", "example.com", "no_chrome", "\u{202e}"] {
            assert!(!text.contains(no), "{no}：{text}");
        }
        let rows = doc.list("accounts").unwrap();
        let row = |i: usize| rows.get(i).unwrap().as_dict().unwrap();
        assert_eq!(
            json_of(&row(0).dict("net").unwrap()),
            format!(
                r#"{{"result":"restricted","region":"某地","trust":40,"dns":"leak","webrtc":"note","at":{}}}"#,
                (NOW - 101.0) as i64
            )
        );
        assert_eq!(json_of(&row(0).dict("why").unwrap()), r#"{"app":"app_missing"}"#);
        assert_eq!(row(0).str("team").as_deref(), Some("示例 Team"));
        assert_eq!(row(0).dict("usage").unwrap().str("outdated_login_plan").as_deref(), Some("Pro"));
        assert!(row(0).get("model").is_none());
        assert_eq!(
            json_of(&row(1).dict("net").unwrap()),
            r#"{"result":"api_unreachable","why":"节点的服务器拒绝连接","stale":true,"applies":false,"source":"launch"}"#
        );
        assert_eq!(row(1).str("model").as_deref(), Some("model-x"));
        assert!(row(1).get("team").is_none(), "这台设备已经不在那个 Team 里了");
        assert_eq!(json_of(&row(2).dict("net").unwrap()), "{}", "从没测过");
        assert!(row(2).get("why").is_none() && row(2).dict("usage").unwrap().get("outdated_login_plan").is_none());
        // 这台电脑的几样：版本、开关、页顶的提示（只给原因码、工具、共享设置里的项；同样的只给一次，不给说明）
        let item = |code: &str, msg: &str| V::Dict(dict! { "code" => code, "message" => msg });
        let snap2 = dict! {
            "cca_version" => "3.8.0-beta.2",
            "errors" => l(vec![
                V::Dict(dict! { "code" => "account_unreadable", "tool" => "codex", "message" => "/Users/x/.cca/accounts/alice@example.com" }),
                V::Dict(dict! { "code" => "account_unreadable", "tool" => "codex", "message" => "又一个" }),
                V::Dict(dict! { "code" => "config_unreadable", "tool" => V::None, "message" => "/Users/x/.cca/config.json" }),
            ]),
            "tools" => l(vec![
                V::Dict(dict! {
                    "id" => "claude", "errors" => l(vec![item("table_invalid", "alice@example.com 的节点 US-Z 不存在"), item("table_invalid", "…")]),
                    "settings_problems" => l(vec![V::from("settings.json:ANTHROPIC_BASE_URL"), V::from(""), V::from("settings.local.json:env.HTTPS_PROXY")]),
                }),
                V::Dict(dict! { "id" => "codex", "errors" => l(vec![]), "settings_problems" => l(vec![]) }),
            ]),
        };
        // 照 Mac App 页顶的先后：账号表、共享设置（各个工具的），文件读不了，后台查用量的，内置代理停了；有新版本时带着版本号
        let extra = [("usage_consent".to_string(), "codex".to_string()), ("core_down".to_string(), String::new())];
        let h = host_of(&snap2, Switches { remote: true, inline: true, lan: false }, &extra, Some("3.8.1"), Some("3.7.9"));
        assert_eq!(
            json_of(&h),
            concat!(
                r#"{"cca":"3.8.0-beta.2","remote":true,"inline":true,"lan":false,"swarm":1,"review_launch":1,"resume_launch":1,"schedule":1,"update":"3.8.1","android":"3.7.9","problems":[{"code":"table_invalid","tool":"claude"},"#,
                r#"{"code":"settings_problems","tool":"claude","items":["settings.json:ANTHROPIC_BASE_URL","settings.local.json:env.HTTPS_PROXY"]},"#,
                r#"{"code":"account_unreadable","tool":"codex"},{"code":"config_unreadable"},{"code":"usage_consent","tool":"codex"},"#,
                r#"{"code":"core_down"}]}"#
            )
        );
        assert_eq!(
            json_of(&host_of(&Dict::new(), Switches::of(None), &[], None, None)),
            r#"{"remote":false,"inline":false,"lan":true,"swarm":1,"review_launch":1,"resume_launch":1,"schedule":1}"#,
            "没有版本、提示时只有开关"
        );
        // 私有版的令牌 GitHub 不认了：私有版上才说（换回公开版以后留着的记录不算）
        let tok = |v: &str| {
            let t = dict! { "saved" => true, "hint" => "github_pat_…wxyz", "bad" => true };
            dict! { "cca_version" => v, "config" => V::Dict(dict! { "private_token" => V::Dict(t) }) }
        };
        assert_eq!(
            json_of(&host_of(&tok("3.8.13.1"), Switches::of(None), &[], None, None)),
            r#"{"cca":"3.8.13.1","remote":false,"inline":false,"lan":true,"swarm":1,"review_launch":1,"resume_launch":1,"schedule":1,"problems":[{"code":"update_token"}]}"#
        );
        assert_eq!(
            json_of(&host_of(&tok("3.8.13"), Switches::of(None), &[], None, None)),
            r#"{"cca":"3.8.13","remote":false,"inline":false,"lan":true,"swarm":1,"review_launch":1,"resume_launch":1,"schedule":1}"#
        );
        let gone = dict! { "saved" => false, "bad" => false };
        let gone = dict! { "cca_version" => "3.8.13.1", "config" => V::Dict(dict! { "private_token" => V::Dict(gone) }) };
        assert_eq!(
            json_of(&host_of(&gone, Switches::of(None), &[], None, None)),
            r#"{"cca":"3.8.13.1","remote":false,"inline":false,"lan":true,"swarm":1,"review_launch":1,"resume_launch":1,"schedule":1,"problems":[{"code":"update_token"}]}"#,
            "令牌没了"
        );
        let old = dict! { "cca_version" => "3.8.13.1", "config" => V::Dict(Dict::new()) };
        assert_eq!(
            json_of(&host_of(&old, Switches::of(None), &[], None, None)),
            r#"{"cca":"3.8.13.1","remote":false,"inline":false,"lan":true,"swarm":1,"review_launch":1,"resume_launch":1,"schedule":1}"#,
            "旧版 cca 没有这一项"
        );
        // 设置里手机上远程管理能改的（PROTOCOL 2.2 的 config）：状态栏里的本次金额、模型检测的阈值、会话限制，原样给
        let cfg = dict! {
            "config" => dict! {
                "cost_line" => false,
                "fingerprint_threshold" => dict! { "default" => 60, "tools" => dict! { "claude" => 70 } },
                "session_limits" => dict! { "max" => dict! { "value" => 5, "default" => 10 } },
            }
        };
        assert_eq!(
            json_of(&host_of(&cfg, Switches::of(None), &[], None, None)),
            r#"{"remote":false,"inline":false,"lan":true,"swarm":1,"review_launch":1,"resume_launch":1,"schedule":1,"cost_line":false,"fp_threshold":{"default":60,"tools":{"claude":70}},"session_limits":{"max":{"value":5,"default":10}}}"#
        );
        let c = Ctx {
            salt: None,
            machine: "box",
            cost: None,
            team: None,
            relay: None,
            host: Some(&h),
            risk: None,
            cemetery: None,
            reviewer: None,
            reviewers: None,
            macs: None,
            allow: "view",
            manage: false,
            resume: false,
            sessions: &[],
            by_usd: &[],
            reviews: &[],
        };
        let doc = doc_for(&P, &refs, &c, full(3));
        assert_eq!((doc.str("cca").as_deref(), doc.get("remote").unwrap().as_bool()), (Some("3.8.0-beta.2"), Some(true)));
        assert_eq!((doc.str("allow").as_deref(), doc.list("problems").unwrap().len()), (Some("view"), 6));
        assert_eq!((doc.str("update").as_deref(), doc.str("android").as_deref()), (Some("3.8.1"), Some("3.7.9")));
        let lean = doc_for(&P, &refs, &c, Fit { weeks: false, cost: CostFit::Off, n: 0, sessions: SessFit::Off });
        assert!(lean.list("problems").is_some() && lean.str("allow").is_some() && lean.str("cca").is_some(), "少放账号时照样带着");
        assert!(doc_for(&P, &refs, &cx(None), full(3)).get("allow").is_none(), "不知道（测试里）时不写");
        assert!(doc.get("manage").is_none() && doc.get("resume").is_none(), "没允许远程管理、续接会话时不写");
        let r = Ctx { resume: true, ..cx(None) };
        assert_eq!(doc_for(&P, &refs, &r, full(3)).get("resume").and_then(|v| v.as_bool()), Some(true));
        let m = Ctx { allow: "control", manage: true, ..c };
        assert_eq!(doc_for(&P, &refs, &m, full(3)).get("manage").and_then(|v| v.as_bool()), Some(true));
    }

    #[test]
    fn android_app_only_when_released() {
        // 正式的公开版、不比这台电脑上的 cca 新的才说（docs/dev/android.md「新版本的提示」）
        assert_eq!(android_in("3.9.6", "3.9.6"), Some("3.9.6".to_string()));
        assert_eq!(android_in("3.9.6", "3.9.7-beta.1"), Some("3.9.6".to_string()), "测试版的 cca 说上一个正式版的");
        assert_eq!(android_in("3.9.6", "3.9.6.1"), Some("3.9.6".to_string()), "私有版的 cca 说同号的公开版的");
        assert_eq!(android_in("3.9.7", "3.9.7-beta.1"), None, "先改好的，那一版还没发");
        assert_eq!(android_in("3.9.7", "3.9.6.2"), None);
        assert_eq!((android_in("3.9.7-beta.1", "3.9.7"), android_in("3.9.6.1", "3.9.7")), (None, None), "测试版、私有版不带安装包");
        assert_eq!((android_in("", "3.9.7"), android_in("3.9.6", "坏的")), (None, None));
    }

    #[test]
    fn live_ports_and_core_for_the_phone() {
        // _gui live 的 slots：只要 closed、drift，按工具和账号表的键的摘要认（status.json 里不带邮箱）；内置代理：走它、配置了、没在运行才算停了
        let l = |xs: Vec<V>| V::List(List::from_vec(xs));
        let slot = |tool: &str, key: &str, st: &str| V::Dict(dict! { "tool" => tool, "key" => key, "state" => st, "port" => 7001 });
        let doc = dict! {
            "kind" => "live", "route" => "local",
            "slots" => l(vec![
                slot("claude", "工作(alice@example.com)", "closed"), slot("codex", "bob@example.com", "drift"),
                slot("claude", "carol@example.com", "ok"), V::from("坏的"),
            ]),
            "local" => dict! { "configured" => true, "running" => false },
        };
        let live = live_of(&doc);
        let want = vec![
            (live_tag("claude", "工作(alice@example.com)"), "closed".to_string()),
            (live_tag("codex", "bob@example.com"), "drift".to_string()),
        ];
        assert_eq!((&live.ports, live.core_down), (&want, true));
        assert_ne!(live_tag("claude", "bob@example.com"), live_tag("codex", "bob@example.com"), "两个工具里同一个邮箱是两个账号");
        assert_eq!(live_tag("claude", "bob@example.com").len(), 16);
        for (route, local) in [
            ("router", dict! { "configured" => true, "running" => false }),
            ("local", dict! { "configured" => false, "running" => false }),
            ("local", dict! { "configured" => true, "running" => true }),
            ("local", dict! { "configured" => true, "running" => V::None }),
        ] {
            let d = dict! { "route" => route, "local" => local.clone() };
            assert!(!live_of(&d).core_down, "{route} {}", json::dumps(&V::Dict(local), json::LINE));
        }
        // 记进 status.json 的读回来一样；太旧的、没查成的（只有 at）不用
        let ports = Dict::new();
        for (t, s) in &want {
            ports.set(t.as_str(), s.as_str());
        }
        let rec = dict! { "at" => NOW - 60.0, "ports" => ports, "core_down" => true };
        assert_eq!(live_saved(&rec), Some(Live { ports: want.clone(), core_down: true }));
        let st = dict! { "v" => 1, "live" => rec };
        assert_eq!(live_now(&st, NOW), Live { ports: want, core_down: true });
        assert_eq!(live_now(&st, NOW - 60.0 + LIVE_STALE), Live::default(), "太旧了");
        assert_eq!(live_now(&dict! { "live" => dict! { "at" => NOW } }, NOW), Live::default(), "没查成的只有 at");
    }

    #[test]
    fn cemetery_for_the_phone() {
        // 一个配对只列得出走它那台服务器的账号；统计是整台电脑的；没有邮箱、账号表的键；在用的不带会一直变的「用了多久」
        let (mine, other) = ("ab".repeat(16), "cd".repeat(16));
        let hub = |t: &str| HubKind::Team(crate::cmd::hub::TeamTag::new(t).unwrap());
        let gone = |id: &str, more: &Dict| {
            let d = dict! {
                "id" => id, "key" => V::None, "team" => V::None, "tombstone_id" => V::None, "status" => "removed", "reason" => "已从账号列表删除",
                "name" => id, "email" => format!("{id}@example.com"), "plan" => "Max", "plan_tier" => "advanced", "nodes" => vec![V::from("US-A"), V::from("US-B")],
                "plan_marked" => false, "plan_group" => "max", "source" => "unknown", "team_markable" => false,
                "born_epoch" => 100, "end_epoch" => 200, "lifespan_secs" => 100, "under_48h" => true, "usd" => 12.345, "requests" => 7, "protected" => false,
            };
            d.update(more);
            V::Dict(d)
        };
        let active = |key: &str, age: V| {
            V::Dict(dict! {
                "key" => key, "name" => "工作", "email" => "alice@example.com", "plan" => "Max", "plan_tier" => "advanced", "node" => "US-A",
                "plan_marked" => false, "plan_group" => "max", "source" => "own",
                "born_epoch" => 300, "age_secs" => age, "under_48h" => false, "usd" => 1.0, "requests" => 1,
            })
        };
        let cm = dict! {
            "total_accounts" => 9, "active_accounts" => 2, "banned_accounts" => 4, "retired_accounts" => 3, "unknown_accounts" => 1,
            "early_accounts" => 1, "early_pct" => 33.3, "survival_48h_pct" => 80.0, "survival_7d_pct" => 60.5, "survival_14d_pct" => V::None,
            "survival_30d_pct" => V::None, "median_lifespan_secs" => 100, "shortest_lifespan_secs" => 100, "longest_lifespan_secs" => 100,
            "banned_usd" => 12.345, "banned_average_usd" => V::None, "banned_requests" => 7,
            "curve" => vec![V::Dict(dict! { "secs" => 100, "pct" => 80.0 }), V::Dict(dict! { "secs" => 500, "pct" => 60.5 })],
            "by_plan" => vec![
                V::Dict(dict! {
                    "id" => "max", "label" => "Max", "total_accounts" => 3, "active_accounts" => 0, "banned_accounts" => 3, "retired_accounts" => 0,
                    "unknown_accounts" => 0, "early_accounts" => 1, "early_pct" => 33.3, "survival_48h_pct" => 66.7, "survival_30d_pct" => 0.0,
                    "survival_7d_pct" => V::None, "curve" => vec![V::Dict(dict! { "secs" => 100, "pct" => 0.0 })], "banned_usd" => 3.0,
                }),
                V::Dict(dict! { "id" => "ultra", "label" => "Ultra", "total_accounts" => 0, "curve" => Vec::<V>::new() }),
            ],
            "by_source" => vec![V::Dict(dict! { "id" => "own", "label" => "自养", "total_accounts" => 1, "active_accounts" => 1 })],
            "buckets" => vec![V::Dict(dict! { "id" => "under_48h", "label" => "48 小时内", "banned" => 3, "active" => 0 })],
            "active" => vec![active("工作(alice@example.com)", V::Int(5)), active("别的(bob@example.com)", V::Int(5))],
            "tombs" => vec![
                gone("t-mine", &dict! { "status" => "banned", "team" => mine.as_str(), "tombstone_id" => "deadbeef12345678", "protected" => true, "reason" => "官方说 x@example.com 已停用",
                    "plan_marked" => true, "source" => "bought" }),
                gone("t-other", &dict! { "status" => "banned", "team" => other.as_str() }),
                gone("t-key", &dict! { "status" => "banned", "key" => "别的(bob@example.com)" }),
                gone("t-record", &dict! { "status" => "banned", "email" => "", "name" => "b***@example.com", "lifespan_secs" => V::None, "born_epoch" => V::None, "requests" => 0 }),
            ],
            "retired" => vec![
                gone("r-mine", &dict! { "team" => mine.as_str(), "team_markable" => true }),
                gone("r-other", &dict! { "team" => other.as_str(), "team_markable" => true }),
                gone("r-own", &dict! { "team_markable" => true }),
            ],
            "teams" => vec![V::Dict(dict! { "id" => mine.as_str(), "name" => "甲队" }), V::Dict(dict! { "id" => other.as_str(), "name" => "乙队" })],
        };
        let accts = accts_of(&[acct(V::None, V::None)]);
        let refs: Vec<&Acct> = accts.iter().collect();
        let names = |d: &Dict, k: &str| -> Vec<String> {
            d.list(k).unwrap().items().iter().map(|x| x.as_dict().unwrap().str("name").unwrap().to_string()).collect()
        };
        let doc = |home: bool| host_cemetery_of(&P, &refs, &cemetery_for(&cm, hub(&mine), home)).unwrap();
        let d = doc(true);
        assert_eq!(
            (names(&d, "active"), names(&d, "tombs"), names(&d, "retired")),
            (vec!["工作".to_string()], vec!["t-mine".into(), "b***".into()], vec!["r-mine".into(), "r-own".into()])
        );
        assert_eq!(names(&doc(false), "retired"), ["r-mine"], "这台电脑自己的账号只经家里那一台");
        for (k, n) in
            [("total", 9), ("active_n", 2), ("banned_n", 4), ("retired_n", 3), ("unknown_n", 1), ("cents", 1235), ("reqs", 7)]
        {
            assert_eq!(d.get(k).and_then(|v| v.as_int()), Some(n), "{k}");
        }
        let text = json::dumps(&V::Dict(d.clone()), json::Fmt::new().utf8().compact());
        for no in ["@", "alice", "bob", "t-other", "r-other", &mine, "age", "甲队", "乙队", "markable"] {
            assert!(!text.contains(no), "{no}：{text}");
        }
        let one = |k: &str| json::dumps(&d.list(k).unwrap().items()[0], json::Fmt::new().utf8().compact());
        let tag_a = accts[0].tag(&P);
        assert_eq!(
            one("active"),
            format!(
                r#"{{"id":"{tag_a}","name":"工作","plan":"Max","plan_tier":"advanced","plan_group":"max","source":"own","born":300,"cents":100,"reqs":1,"node":"US-A"}}"#
            )
        );
        let tag_t = tag(&P, &["tomb", "t-mine"]);
        assert_eq!(
            one("tombs"),
            format!(
                r#"{{"id":"{tag_t}","name":"t-mine","plan":"Max","plan_tier":"advanced","plan_group":"max","plan_marked":true,"source":"bought","born":100,"early":true,"cents":1235,"reqs":7,"status":"banned","reason":"官方说 x 已停用","node":"US-A、US-B","life":100,"end":200,"protected":true,"tomb_id":"deadbeef12345678"}}"#
            )
        );
        // 曲线、按套餐和按来源的几组：说不准的不写，0% 要写（和说不准是两回事）；没标过的来源、套餐不写
        let whole = |k: &str| json::dumps(&d.at(k), json::Fmt::new().utf8().compact());
        assert_eq!(whole("curve"), "[[100,80.0],[500,60.5]]");
        assert_eq!(
            whole("plans"),
            concat!(
                r#"[{"id":"max","label":"Max","total":3,"active_n":0,"banned_n":3,"retired_n":0,"unknown_n":0,"early_n":1,"early_pct":33.3,"#,
                r#""s48h":66.7,"s30d":0.0,"cents":300,"curve":[[100,0.0]]},"#,
                r#"{"id":"ultra","label":"Ultra","total":0,"active_n":0,"banned_n":0,"retired_n":0,"unknown_n":0,"early_n":0}]"#
            )
        );
        assert!(whole("sources").starts_with(r#"[{"id":"own","label":"自养","total":1,"active_n":1,"#), "{}", whole("sources"));
        assert!(!one("retired").contains("source") && !one("retired").contains("plan_marked"), "{}", one("retired"));
        // 是哪个 Team 给的能选的：选了这个配对的 Team、还不知道；cca 自己知道的不写
        let picks = |k: &str| -> Vec<Option<String>> {
            d.list(k).unwrap().items().iter().map(|x| x.as_dict().unwrap().str("team").map(|t| t.to_string())).collect()
        };
        assert_eq!((picks("retired"), picks("tombs")), (vec![Some("this".into()), Some("unknown".into())], vec![None, None]));
        assert!(
            cm.list("retired").unwrap().items().iter().all(|x| !x.as_dict().unwrap().has("team_pick")),
            "别的配对也用的那一份不动"
        );
        let apart = cm.copy();
        apart.set("teams", vec![V::Dict(dict! { "id" => other.as_str(), "name" => "乙队" })]);
        let apart = host_cemetery_of(&P, &refs, &cemetery_for(&apart, hub(&mine), true)).unwrap();
        assert!(
            !json::dumps(&apart.at("retired"), json::Fmt::new()).contains(r#""team""#),
            "没有和这个配对的 Team 的设备同步：不用选"
        );
        // 级数太多：去掉掉得最少的，画出来差不到哪儿去，最后一级总在
        let real = |i: i64| if i < 50 { 100.0 - i as f64 * 0.1 } else { 95.0 - (i - 49) as f64 };
        let steps: Vec<V> = (0..100).map(|i| V::Dict(dict! { "secs" => i * 10, "pct" => real(i) })).collect();
        let thin: Vec<(i64, f64)> = curve_of(&dict! { "curve" => steps })
            .items()
            .iter()
            .filter_map(V::as_list)
            .map(|l| (l.get(0).and_then(|x| x.as_int()).unwrap(), l.get(1).and_then(|x| x.as_num()).unwrap()))
            .collect();
        assert_eq!((thin.len(), *thin.last().unwrap()), (CEMETERY_CURVE, (990, real(99))));
        let off = (0..100).map(|i| thin.iter().take_while(|(s, _)| *s <= i * 10).last().map_or(100.0, |(_, p)| *p) - real(i));
        assert!(off.fold(0.0, f64::max) < 2.5, "{thin:?}");
        // 过了一会儿再放：没有变化的话，内容一样（不用再传）
        let later = cm.copy();
        later.set("active", vec![active("工作(alice@example.com)", V::Int(5000)), active("别的(bob@example.com)", V::Int(5000))]);
        let again = host_cemetery_of(&P, &refs, &cemetery_for(&later, hub(&mine), true)).unwrap();
        assert_eq!(text, json::dumps(&V::Dict(again), json::Fmt::new().utf8().compact()));
        assert!(host_cemetery_of(&P, &refs, &dict! { "total_accounts" => 0 }).is_none(), "没有 Claude 账号：不放");
    }

    #[test]
    fn update_from_the_last_check() {
        let doc =
            |latest: &str, at: f64| dict! { "kind" => "update", "latest" => latest, "generated_epoch" => at, "available" => true };
        assert_eq!(update_in(&doc("3.8.1", NOW), "3.8.0", NOW).as_deref(), Some("3.8.1"));
        assert_eq!(
            update_in(&doc("3.8.0-beta.3", NOW), "3.8.0-beta.2", NOW).as_deref(),
            Some("3.8.0-beta.3"),
            "测试版上的更新的测试版"
        );
        assert_eq!(update_in(&doc("3.8.0", NOW), "3.8.0-beta.2", NOW).as_deref(), Some("3.8.0"), "同号的正式版比测试版新");
        assert_eq!(update_in(&doc("3.8.0", NOW), "3.8.0", NOW), None, "已经换成它了（App 还没再查）");
        assert_eq!(update_in(&doc("3.7.13", NOW), "3.8.0-beta.2", NOW), None, "比现在的旧");
        assert_eq!(update_in(&doc("3.8.1", NOW - UPDATE_FRESH), "3.8.0", NOW), None, "查得太久以前了");
        assert_eq!(update_in(&doc("坏的", NOW), "3.8.0", NOW), None);
        assert_eq!(update_in(&doc("3.8.13.2", NOW), "3.8.13.1", NOW).as_deref(), Some("3.8.13.2"), "私有版上的更新的私有版");
        assert_eq!(update_in(&doc("3.8.14", NOW), "3.8.13.1", NOW), None, "私有版上不说公开版（换回去是 cca update public）");
        assert_eq!(update_in(&doc("3.8.13.1", NOW), "3.8.12", NOW), None, "公开版上不说私有版");
        assert_eq!(update_in(&dict! { "latest" => "3.8.1" }, "3.8.0", NOW), None, "没有时间");
    }

    #[test]
    fn usage_poll_like_the_mac_app() {
        // 和 AppModel.finishUsage 一个口径：成功清掉；后台的要同意、没查成记下；手动的失败清掉「没查成」；取消的、要到终端里做的不动
        let consent = r#"{"v":1,"ev":"consent","item":"router_reload","scope":"openclash","grant":"router_reload:openclash"}"#;
        let fail = |code: &str| format!(r#"{{"v":1,"ev":"fail","code":"{code}","message":"x"}}"#);
        assert_eq!(poll_end(0, true, consent), PollEnd::Clear);
        assert_eq!(poll_end(0, false, ""), PollEnd::Clear, "App 里手动刷新成了也清掉");
        assert_eq!(poll_end(1, true, consent), PollEnd::Set("consent"));
        assert_eq!(poll_end(1, false, consent), PollEnd::Keep, "手动的：App 接着弹框问");
        assert_eq!(poll_end(1, true, &fail("port_closed")), PollEnd::Set("failed"));
        assert_eq!(poll_end(1, false, &fail("port_closed")), PollEnd::ClearFailed, "手动的失败弹框说过了");
        assert_eq!(poll_end(1, true, &format!("{}\n{}", fail("port_closed"), fail("cancelled"))), PollEnd::Keep, "取消的");
        assert_eq!(poll_end(1, true, r#"{"v":1,"ev":"terminal","code":"login","argv":[]}"#), PollEnd::Keep, "要到终端里做的");
        assert_eq!(poll_end(130, true, ""), PollEnd::Keep, "被信号停掉的");
        assert_eq!(poll_end(1, true, "不是 JSON\n"), PollEnd::Set("failed"));
        assert!(alive(i64::from(std::process::id())) && !alive(0) && !alive(1));
    }
}
