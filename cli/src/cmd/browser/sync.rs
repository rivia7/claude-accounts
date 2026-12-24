//! 用完浏览器自动存到云端、打开以前换上别的设备存的新一份（docs/dev/browser.md「自动同步」）。有云端备份的账号（`browser.cloud` 是 `save`）默认开着，
//! 每个账号在这台 Mac 上各自关得掉（browser.json 的 `sync: {"auto": false}`）。
//!
//! - 退出以后（`store`）：变了就在这台 Mac 上加密好、存上去。bash 的 `_browser-sync` 等浏览器退出了叫它，一直开着的每小时叫一次（关了窗口、程序
//!   还在的也是用完了）；没赶上的（没有网、关机）每小时补一次
//! - 打开以前（`before_open`）：云端有别的设备存的新一份就换上再打开。只换登录状态、站点存储和书签，历史、设置、扩展和硬件配置还是这台的
//! - 这台 Mac 上还没登录过的（`never_in`）一开始就用云端的：后台先取下来（`fetch`），打开、登录以前还没有的当场取；没取到的先停一下
//!   （`Step::without`），云端没有备份的才从头登录
//! - 两台设备都用过、谁都没看见对方的（`ours`）：用的时间重叠的（同时在用）以建 Team 的设备为准，先后用的以后用的为准。这台的没留下时先在本机备份一份。
//!   一直开着的算用到现在，中间存过几次还是那一次打开（`kept`）；别的设备存的几份只看每台最新的那一份
//! - 登录状态不会因为它丢掉（`keeps`）：退出了登录的不自动存，一边登录着、一边没登录的总是登录着的为准
//!
//! 怎么做只看现在的样子——云端有哪几份、这台上次同步到哪一份、资料目录什么时候动过——哪一步断了，下一次照样接得上。

use super::cloud::{self, Put, Vault, Version};
use super::kernel::{self, KernelKind};
use super::{
    adir, backups_dir, caught, collect_from, config, cookies, copy_cookie_db_to_work, dir_of, each_file, ensure_record,
    has_content, hold, in_use, makedirs_mode, name_now, path, put_in, record_of, refuse, save_json, setup, t, when, Fit, Why, Work,
    NAME, RECORD,
};
use crate::cmd::codex::codex_claims;
use crate::cmd::team::commercial::{all_team_browser_views, find_in, owns, resolve_in, AccountBrowserAccess};
use crate::cmd::team::plans::Paint;
use crate::core::base::Lock;
use crate::core::model::{name_of, parse_key};
use crate::core::tool::{tools, Tool};
use crate::py::fail::{Fail, R};
use crate::py::fs::load_quiet;
use crate::py::hash::sha256_hex;
use crate::py::obj::{Dict, V};
use crate::py::proc::getenv;
use crate::py::shutil::getmtime;
use crate::py::signal;
use crate::py::time::{sleep, time};
use crate::{dict, out};

/// 这个账号正在同步时，自己点的存、取回最多等几秒
pub const TURN_WAIT: f64 = 60.0;
/// 打开以前问云端最多等几秒，换上新的一份下载最多等几秒
const ASK_WAIT: i64 = 6;
const GET_WAIT: i64 = 40;
/// 这台 Mac 上还没登录过的（[`never_in`]）多等一会儿：没取到，打开的就是没登录的。等后台取完、问云端、下载各最多几秒，加起来不能太久——App 里打开
/// 网页版 120 秒没完就停了（PROTOCOL 1）
const FIRST_TURN: f64 = 20.0;
const FIRST_ASK: i64 = 15;
const FIRST_GET: i64 = 50;
/// 后台先取的（[`fetch`]）没有人在等
const FETCH_GET: i64 = 300;
/// 没取到、照样往下走的，这几秒里不再试：登录命令起来就要打开它，别又等一遍
const FIRST_AGAIN: f64 = 60.0;
/// 打开以前没问到的，过多久再问：没有网时不用每次打开都等
const ASK_AGAIN: f64 = 300.0;
/// 退出以后没存上的（没有网、电脑睡了），隔多久再试；都没成的留给每小时补的那一次
const RETRY: [f64; 3] = [30.0, 120.0, 600.0];
/// 内容、Team 的配置都没再变时过一天再试的原因：再试也是一样
const STUCK: &[&str] = &["browser_big", "browser_quota", "browser_no_cloud", "browser_team_key", "browser_empty", "no_chrome"];
const STUCK_FOR: f64 = 86400.0;
/// 浏览器开着、云端有别的设备存的新一份（`last.code`）：浏览器没退出就一直这样说
const NEWER: &str = "newer";
/// 打不开的那一份（更新的 cca 存的、没有它的密钥……）：不每次打开都下载一遍（[`unreadable`]）
const UNREADABLE: &[&str] = &["browser_team_key", "browser_newer", "browser_foreign", "browser_mismatch"];

// ---- 记在 browser.json 里的 ----

fn num(d: &Dict, k: &str) -> Option<f64> {
    d.get(k).and_then(|v| v.as_num())
}

fn sync_of(rec: Option<&Dict>) -> Dict {
    rec.and_then(|r| r.dict("sync")).unwrap_or_default()
}

/// 自动同步开着没有：默认开着，只认写明了的关
pub fn on(rec: Option<&Dict>) -> bool {
    sync_of(rec).get("auto").and_then(|v| v.as_bool()) != Some(false)
}

/// 拿着锁改 browser.json 的 `sync`：f 改它，空了就去掉
fn change(key: &str, f: impl FnOnce(&Dict, &Dict)) -> R<()> {
    let _lock = Lock::acquire()?;
    let rec = ensure_record(key)?;
    let s = sync_of(Some(&rec));
    f(&rec, &s);
    if s.is_empty() {
        rec.pop("sync");
    } else {
        rec.set("sync", s);
    }
    save_json(&path::join(&adir(key), RECORD), &V::Dict(rec), Some(0o600), false)
}

/// 上次和云端同步到哪一份（`cloud`）
struct Base {
    rev: String,
    /// 这个时间以后动过的是还没存的
    at: f64,
    /// 那时候的摘要（`sum_of`）；以前的 cca 记的、换的是以前那一份的没有
    sum: String,
    /// 那一份里有登录状态
    login: bool,
}

impl Base {
    /// 没同步过、是另一个 Team 的云端的（账号换过 Team）是 None
    fn of(rec: Option<&Dict>, tid: &str) -> Option<Base> {
        let c = rec?.dict("cloud")?;
        let text = |k: &str| c.str(k).map(|s| s.to_string()).unwrap_or_default();
        if !text("tid").is_empty() && text("tid") != tid {
            return None;
        }
        let login = c.get("login").and_then(|v| v.as_bool()) == Some(true);
        Some(Base { rev: text("rev"), at: num(&c, "at")?, sum: text("sum"), login })
    }
}

/// 同步好了一次
pub struct Done<'a> {
    pub tid: &'a str,
    pub rev: &'a str,
    pub at: f64,
    pub cookies: usize,
    pub size: u64,
    /// 存上去的；false 是取回来的
    pub pushed: bool,
    pub sum: &'a str,
    pub login: bool,
}

/// 记下同步到了哪一份；以前没同步成的不用再说了
pub fn record(key: &str, d: &Done) -> R<()> {
    change(key, |rec, s| {
        rec.set(
            "cloud",
            dict! {
                "at" => d.at, "rev" => d.rev, "cookies" => d.cookies as i64, "size" => d.size as i64,
                "dir" => if d.pushed { "push" } else { "pull" }, "tid" => d.tid, "sum" => d.sum, "login" => d.login,
            },
        );
        for k in ["last", "wait", "bad", "kept", "held", "tried"] {
            s.pop(k);
        }
    })
}

/// 恢复、导入换上的是这台自己定的新内容，文件上却是旧的时间：记下来，下次照样存上去。换过了也就不是开着时存过的那一次打开了（`kept`）
pub fn touched(key: &str) -> R<()> {
    change(key, |_, s| {
        s.set("touched", time());
        s.pop("kept");
    })
}

/// 它的浏览器退出以后要不要存
pub fn watches(key: &str) -> bool {
    on(record_of(&adir(key)).as_ref()) && savable(&parse_key(key).1).is_some()
}

/// 资料最后动过的时间，在这一次打开以前（[`opening`] 用：准备打开的时候 cca 自己就要写偏好，得在那以前看）
pub fn last_change(key: &str) -> f64 {
    let acc = adir(key);
    last_use(&path::join(&acc, "chrome"), record_of(&acc).as_ref())
}

/// 打开浏览器了（拿着 Lock 调，rec 由调用方存）：这是上次同步以后第一次打开就记下时间，返回改了没有。used：[`last_change`]
pub fn opening(key: &str, rec: &Dict, access: Option<&AccountBrowserAccess>, used: f64) -> bool {
    let Some(a) = access.filter(|a| cloud::of(a, true) == "save" && on(Some(rec))) else { return false };
    let s = sync_of(Some(rec));
    let synced = Base::of(Some(rec), &a.tid).map_or(0.0, |b| b.at);
    // 开着的时候存过（`kept`）：那以后又用过、还没存上的（used：这一次打开以前最后动过），还是那一次打开接着算，还开着的也是。存过以后
    // 再没动过的（存完就崩溃了、死机了），那一次已经完了：这是新的一次，不然几个小时以后的这一次也算成那时候开始的，和别的设备这中间
    // 用的一段算成同时
    let goes_on = |o: f64| num(&s, "kept") == Some(o) && (used > synced || in_use(&path::join(&adir(key), "chrome")));
    if num(&s, "opened").is_some_and(|o| o >= synced || goes_on(o)) {
        return false;
    }
    s.set("opened", time());
    s.pop("kept");
    rec.set("sync", s);
    true
}

/// 资料最后动过的时间：浏览器开一次就要重写这几个文件。Cookie 的库还没写回去的日志（没正常退出的）、书签也看：只动了它们的也是用过
fn last_use(live: &str, rec: Option<&Dict>) -> f64 {
    const FILES: [&str; 9] = [
        "Local State",
        "Default/Preferences",
        "Default/Bookmarks",
        "Default/Cookies",
        "Default/Cookies-wal",
        "Default/Cookies-journal",
        "Default/Network/Cookies",
        "Default/Network/Cookies-wal",
        "Default/Network/Cookies-journal",
    ];
    let touched = num(&sync_of(rec), "touched").unwrap_or(0.0);
    FILES.iter().filter_map(|f| getmtime(&path::join(live, f)).ok()).fold(touched, f64::max)
}

/// 上次同步以后用的那一段：第一次打开到最后动过。没记着什么时候打开的（以前的 cca 打开的）只有最后那一刻。open：浏览器开着（现在的时间）：
/// 开着就是在用，用到了现在（开着时写的不一定马上落到文件上）。开着的时候存过的（`kept`）还是那一次打开：中间存过几次都是同一段，
/// 别的设备那时候用过的照样算同时
fn span(live: &str, rec: Option<&Dict>, base: Option<&Base>, open: Option<f64>) -> (f64, f64) {
    let s = sync_of(rec);
    let to = open.map_or_else(|| last_use(live, rec), |now| last_use(live, rec).max(now));
    let kept = num(&s, "kept");
    let opened = num(&s, "opened").filter(|o| *o <= to && (base.is_none_or(|b| *o >= b.at) || kept == Some(*o)));
    (opened.unwrap_or(to), to)
}

/// 存上去的那一份里写的：这台用的那一段
pub fn used_doc(key: &str) -> V {
    let acc = adir(key);
    let rec = record_of(&acc);
    let tid = rec.as_ref().and_then(|r| r.dict("cloud")).and_then(|c| c.str("tid")).map(|s| s.to_string()).unwrap_or_default();
    let (from, to) = span(&path::join(&acc, "chrome"), rec.as_ref(), Base::of(rec.as_ref(), &tid).as_ref(), None);
    V::Dict(dict! { "from" => from, "to" => to })
}

/// 跟着同步的那几样（Cookie 的库、书签、站点存储）现在的摘要：没开过浏览器时一个字节都不变。不解密、不碰钥匙串
pub fn sum_of(dir: &str) -> R<String> {
    let mut lines = String::new();
    let mut add = |name: &str, p: &str| -> R<()> {
        lines.push_str(&format!("{name}\0{}\n", sha256_hex(&std::fs::read(p)?)));
        Ok(())
    };
    if let Some(jar) = cookies::resolve_cookies_db_path(dir, false)? {
        for suf in ["", "-journal", "-wal"] {
            let p = format!("{jar}{suf}");
            if std::fs::metadata(&p).is_ok_and(|m| m.is_file() && m.len() > 0) {
                add(&format!("Cookies{suf}"), &p)?;
            }
        }
    }
    each_file(dir, |rel, p, _| add(&rel, p))?;
    Ok(sha256_hex(lines.as_bytes())[..32].to_string())
}

/// 登录着的记号：这几个网站的这几个 Cookie。网站改了名字就认不出（当作不知道，照常同步）
fn login_cookie(tool: &str, host: &str, name: &str) -> bool {
    let at = |site: &str| host.trim_start_matches('.') == site || host.ends_with(&format!(".{site}"));
    match tool {
        "claude" => at("claude.ai") && name == "sessionKey",
        "codex" => at("chatgpt.com") && name.starts_with("__Secure-next-auth.session-token"),
        "agy" => at("google.com") && matches!(name, "SID" | "__Secure-1PSID" | "__Secure-3PSID"),
        _ => false,
    }
}

/// 导出、云端的这一份里有没有登录状态（过期了的不算）
pub fn logged_in(tool: &str, payload: &Dict) -> bool {
    let now = time();
    payload.list("cookies").unwrap_or_default().items().iter().filter_map(|c| c.as_dict()).any(|c| {
        let text = |k: &str| c.str(k).map(|s| s.to_string()).unwrap_or_default();
        login_cookie(tool, &text("domain"), &text("name")) && num(&c, "expires").is_none_or(|e| e > now)
    })
}

// ---- 一次一个 ----

/// 给 file 上锁，最多等 wait 秒；拿不到是 None。锁跟着返回的文件走
fn flock(file: &str, wait: f64) -> R<Option<std::fs::File>> {
    use std::os::fd::AsRawFd;
    let f = std::fs::OpenOptions::new().append(true).create(true).open(file)?;
    let until = time() + wait;
    loop {
        // SAFETY: f 开着，fd 有效
        if unsafe { libc::flock(f.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } == 0 {
            return Ok(Some(f));
        }
        if time() >= until {
            return Ok(None);
        }
        signal::check()?;
        sleep(0.1);
    }
}

fn try_turn(acc: &str, wait: f64) -> R<Option<std::fs::File>> {
    makedirs_mode(acc, 0o700)?;
    flock(&path::join(acc, "browser-sync.lock"), wait)
}

/// 同一个账号的同步一次只做一个。自己点的存、取回用这个：等不到就说清楚
pub fn turn(acc: &str, wait: f64) -> R<std::fs::File> {
    match try_turn(acc, wait)? {
        Some(f) => Ok(f),
        None => refuse("browser_busy", format!("{} 的浏览器正在和云端同步：过一会儿再试", name_now())),
    }
}

// ---- 谁的为准 ----

/// 一台设备用的一段
#[derive(Clone, Copy, Debug)]
struct Use {
    /// 管理员的设备
    lead: bool,
    from: f64,
    to: f64,
}

/// 两台设备都用过、谁都没看见对方的，留不留这台的：时间重叠的（同时在用）以管理员的设备为准，别的以后用的为准。没见过的每一份都赢过才留
fn ours(mine: Use, theirs: &[Use]) -> bool {
    theirs.iter().all(|v| {
        let together = v.from <= mine.to && mine.from <= v.to;
        if together && v.lead != mine.lead {
            mine.lead
        } else {
            mine.to >= v.to
        }
    })
}

/// 版本的编号里的时间（`秒-八位`）
fn secs(rev: &str) -> Option<i64> {
    rev.split_once('-').and_then(|(s, _)| s.parse().ok())
}

/// 上次同步以后别的设备存的，新的在前。这台自己存的算见过：存上了、没等到回话就断了的也是它。那一份已经不在了的（只留最近的几份）照编号里的时间比
fn unseen<'a>(list: &'a [Version], base: Option<&Base>, me: &str) -> &'a [Version] {
    let Some(b) = base else { return list };
    let since = secs(&b.rev).unwrap_or(b.at as i64);
    let n = list.iter().position(|v| v.id == b.rev || v.dev == me || v.at < since).unwrap_or(list.len());
    &list[..n]
}

/// 后台取好了、放不进去的那一份先留着（打开它的命令正拿着启动锁等着，或者它的浏览器刚打开了）：下一次打开以前接着用它，不用再下载一遍。头一行是
/// 哪一份，后面是云端的密文、原样。放在备份目录里：三种工具读不到，`cca restore` 也不打包
const LEFT: &str = ".cloud";

fn leave(acc: &str, rev: &str, sealed: &[u8]) -> R<()> {
    use std::io::Write;
    use std::os::unix::fs::OpenOptionsExt;
    let root = backups_dir(acc);
    makedirs_mode(&root, 0o700)?;
    let p = path::join(&root, LEFT);
    let mut f = std::fs::OpenOptions::new().write(true).create(true).truncate(true).mode(0o600).open(&p)?;
    if f.write_all(rev.as_bytes()).and_then(|()| f.write_all(b"\n")).and_then(|()| f.write_all(sealed)).is_err() {
        let _ = std::fs::remove_file(&p); // 写了一半的不留
    }
    Ok(())
}

/// 留着的那一份（哪一份、密文），读出来就删掉。拿着 `browser-sync.lock` 调
fn left(acc: &str) -> Option<(String, Vec<u8>)> {
    let p = path::join(&backups_dir(acc), LEFT);
    let all = std::fs::read(&p).ok()?;
    let _ = std::fs::remove_file(&p);
    let end = all.iter().position(|b| *b == b'\n')?;
    Some((String::from_utf8(all[..end].to_vec()).ok()?, all[end + 1..].to_vec()))
}

/// 没见过的那几份里最新的一份：用到才取下来，只取一次（没取下来的也不再等一遍）
struct Head<'a> {
    vault: &'a mut Vault,
    id: &'a str,
    /// 下载最多等几秒
    wait: i64,
    /// 后台取好留下的（[`left`]）：是这一份就不用下载
    left: Option<(String, Vec<u8>)>,
    /// 取下来的密文
    sealed: Vec<u8>,
    got: Option<Result<(Dict, u64), Why>>,
}

impl<'a> Head<'a> {
    fn new(vault: &'a mut Vault, v: &'a Version, wait: i64) -> Head<'a> {
        Head { vault, id: &v.id, wait, left: None, sealed: Vec::new(), got: None }
    }

    fn get(&mut self) -> R<(Dict, u64)> {
        if let Some((_, body)) = self.left.take().filter(|(rev, _)| rev == self.id) {
            if let Ok(d) = caught(|| self.vault.unseal(&body))? {
                self.sealed = body;
                return Ok((d, self.sealed.len() as u64));
            }
        }
        self.sealed = self.vault.fetch(self.id, self.wait)?;
        Ok((self.vault.unseal(&self.sealed)?, self.sealed.len() as u64))
    }

    fn doc(&mut self) -> R<(Dict, u64)> {
        let got = match self.got.take() {
            Some(got) => got,
            None => caught(|| self.get())?,
        };
        let said = match &got {
            Ok((d, size)) => Ok((d.clone(), *size)),
            Err((code, why)) => refuse(code, why),
        };
        self.got = Some(got);
        said
    }
}

/// 没见过的那几份里每台设备最新的一份（新的在前，头一个总在）：同一台后存的是接着前面的（开着时每小时存的、退出时存的），比它就够了。
/// 不知道是哪台存的（以前的网关）每一份都算
fn newest_of_each(fresh: &[Version]) -> Vec<usize> {
    let mut seen: Vec<&str> = Vec::new();
    (0..fresh.len())
        .filter(|&i| {
            let dev = fresh[i].dev.as_str();
            let first = dev.is_empty() || !seen.contains(&dev);
            seen.push(dev);
            first
        })
        .collect()
}

/// 没见过的那几份用的时间（每台设备最新的一份）。最新的一份和这台身份不同时（一边是管理员的设备）取下来，看它用的是哪一段；别的、取不下来的照存的时间算
fn uses(head: &mut Head, mine: Use, fresh: &[Version]) -> R<Vec<Use>> {
    let mut all: Vec<Use> = newest_of_each(fresh)
        .into_iter()
        .map(|i| &fresh[i])
        .map(|v| Use { lead: head.vault.access.leads(&v.dev), from: v.at as f64, to: v.at as f64 })
        .collect();
    if all.first().is_some_and(|v| v.lead != mine.lead) {
        let used = caught(|| head.doc())?.ok().and_then(|(d, _)| d.dict("used"));
        if let Some((from, to)) = used.and_then(|u| Some((num(&u, "from")?, num(&u, "to")?))) {
            (all[0].from, all[0].to) = (from.min(to), to);
        }
    }
    Ok(all)
}

/// 谁的为准（win：这台的）和登录状态一起看，留不留这台的：登录着的不让没登录的换掉，两边一样才照谁的为准。here：这台登录着；
/// signed：那边登录着没有，取下来才知道，用到才问
fn keeps(win: bool, here: bool, signed: impl FnOnce() -> R<bool>) -> R<bool> {
    Ok(if win == here { win } else { !signed()? })
}

/// 别的设备存了新的（fresh，新的在前）、这台上次同步以后也用过：留不留这台的
fn settle(head: &mut Head, mine: Use, here: bool, fresh: &[Version]) -> R<bool> {
    let win = ours(mine, &uses(head, mine, fresh)?);
    keeps(win, here, || Ok(logged_in(t().name, &head.doc()?.0)))
}

/// 存得了云端的账号：它的 Team 给的凭证
fn savable(email: &str) -> Option<AccountBrowserAccess> {
    reachable(email).filter(|a| cloud::of(a, true) == "save")
}

/// 从云端取得回来的账号：套餐到期了、存不上新的也算
fn reachable(email: &str) -> Option<AccountBrowserAccess> {
    resolve_in(&all_team_browser_views(), t(), email).ok().flatten().filter(|a| !cloud::of(a, false).is_empty())
}

/// 这个浏览器里现在登录着没有
fn signed_in(live: &str) -> R<bool> {
    cookies::any_alive(live, |host, name| login_cookie(t().name, host, name))
}

/// 这台 Mac 上还没登录过它：没有资料，或者开过、没有登录状态（看不出来的不算）。上次同步的那一份里有登录状态的也不算：是在这里退出了登录
fn never_in(key: &str, live: &str, base: Option<&Base>) -> bool {
    !has_content(live) || !(base.is_some_and(|b| b.login) || signed_in(live).unwrap_or(true) || codex_in(key, live))
}

/// `cca codex login` 在 auth.openai.com 上就登录完了，不经过 chatgpt.com：浏览器里没有 [`login_cookie`] 认的那一条。Codex 登录着、浏览器里又有
/// 那个网站的 Cookie 的，是在这里登录过
fn codex_in(key: &str, live: &str) -> bool {
    let site = |host: &str, _: &str| host.trim_start_matches('.') == "auth.openai.com";
    t().name == "codex" && !codex_claims(key, None).is_empty() && cookies::any_alive(live, site).unwrap_or(true)
}

// ---- 用完以后：存上去 ----

/// 存没存、为什么没存
enum Stored {
    /// 没有云端备份，或者关了自动同步
    Off,
    /// 浏览器开着、这会儿拷不出完整的一份：退出以后再存
    Open,
    /// 这台上还没用过它
    Unused,
    /// 云端的就是现在这一份
    Same,
    Saved {
        cookies: usize,
        size: u64,
    },
    /// 浏览器开着，云端有别的设备存的新一份：退出以后再看谁的为准
    Newer,
    /// 以别的设备那一份为准：下次打开时换上
    Behind,
    /// 退出了登录：不拿它换掉云端登录着的
    LoggedOut,
    /// 要单独留一份（备份）、这台不是建 Team 的设备：云端的备份由建 Team 的设备存，这台只同步
    Member,
}

/// 存的是哪一种。自动的那一份同一台设备一天（UTC）只留最后一份（网关的 `auto`），单独留着的一份是备份
#[derive(Clone, Copy, PartialEq)]
enum How {
    /// 退出以后、每小时补的：自动的那一份
    After,
    /// 自己点的同步（「立即同步」「全部同步」，4.1.2 起）：也是自动的那一份，等得久一点、浏览器开着也存
    Now,
    /// 自己点的备份（「全部备份」）：单独留一份，只有建 Team 的设备存
    Keep,
}

/// 跟着同步的那几样现在的样子（名字、大小、改过的时间）
fn marks(live: &str) -> R<Vec<(String, u64, f64)>> {
    let mut all = Vec::new();
    if let Some(jar) = cookies::resolve_cookies_db_path(live, false)? {
        for suf in ["", "-journal", "-wal"] {
            let p = format!("{jar}{suf}");
            if let Ok(m) = std::fs::metadata(&p) {
                all.push((p.clone(), m.len(), getmtime(&p)?));
            }
        }
    }
    each_file(live, |rel, p, len| {
        all.push((rel, len, getmtime(p)?));
        Ok(())
    })?;
    Ok(all)
}

/// 跟着同步的那几样拷一份到 dst（APFS 上是克隆，几十毫秒）
fn copy_synced(live: &str, dst: &str) -> R<()> {
    makedirs_mode(&path::join(dst, "Default"), 0o700)?;
    if let Some(jar) = cookies::resolve_cookies_db_path(live, false)? {
        copy_cookie_db_to_work(&jar, dst)?;
    }
    each_file(live, |rel, p, _| {
        let to = path::join(dst, &rel);
        makedirs_mode(&path::dirname(&to), 0o700)?;
        std::fs::copy(p, &to)?;
        Ok(())
    })
}

/// 拷出同一刻的一份，给出它在哪。浏览器开着也拷得出来：拷的前后那些文件一个都没动过才算，动过的重来；老是拷不成的是 None
fn snapshot(live: &str, work: &Work) -> R<Option<String>> {
    for n in 0..5 {
        if n > 0 {
            sleep(0.5);
        }
        let dst = work.at(&format!("snap{n}"));
        let round = || -> R<bool> {
            let before = marks(live)?;
            copy_synced(live, &dst)?;
            Ok(marks(live)? == before)
        };
        match round() {
            Ok(true) => return Ok(Some(dst)),
            Err(e @ Fail::Exit(_)) => return Err(e), // 太大了这些：再拷也是一样
            _ => {}                                  // 拷到一半文件没了、变了
        }
    }
    Ok(None)
}

/// 现在的这一份存上去。by_hand：一键备份时存的，不算自动的（一天里的几份不互相替换）。浏览器开着也存：关了窗口、没退出程序的也是用完了，
/// 只是云端有别的设备存的新一份时先不动，等它退出了再看谁的为准。关了自动同步的不存：它在这台 Mac 上是单独的一份（要存自己点「存到云端」）
fn store(key: &str, email: &str, how: How) -> R<Stored> {
    let by_hand = how != How::After;
    let acc = adir(key);
    let live = path::join(&acc, "chrome");
    if !on(record_of(&acc).as_ref()) {
        return Ok(Stored::Off);
    }
    let Some(access) = savable(email) else { return Ok(Stored::Off) };
    if how == How::Keep && !access.creator {
        return Ok(Stored::Member);
    }
    if !has_content(&live) {
        return Ok(Stored::Unused);
    }
    let _turn = turn(&acc, if by_hand { TURN_WAIT } else { 10.0 })?;
    let rec = record_of(&acc);
    let base = Base::of(rec.as_ref(), &access.tid);
    let (open, at) = (in_use(&live), time());
    let (from, to) = span(&live, rec.as_ref(), base.as_ref(), open.then_some(at));
    if base.as_ref().is_some_and(|b| to <= b.at) {
        // 退出了、那以后没有要存的：开着时存过的那一次打开（`kept`）到这里就完了，崩溃了、被强制退出的也是。下次打开是新的一次
        if !open && num(&sync_of(rec.as_ref()), "kept").is_some() {
            change(key, |_, s| {
                s.pop("kept");
            })?;
        }
        return Ok(Stored::Same);
    }
    let work = Work::new(&acc)?;
    let Some(snap) = snapshot(&live, &work)? else { return Ok(Stored::Open) };
    let sum = sum_of(&snap)?;
    // 还开着的：存过了也还是这一次打开（`span`）
    let goes_on = |s: &Dict| {
        if open {
            s.set("opened", from);
            s.set("kept", from);
        }
    };
    if base.as_ref().is_some_and(|b| b.sum == sum) {
        // 开过、内容没变：云端的还是现在这一份
        change(key, |rec, s| {
            if let Some(c) = rec.dict("cloud") {
                c.set("at", at);
                rec.set("cloud", c);
            }
            s.pop("last");
            s.pop("kept");
            goes_on(s);
        })?;
        return Ok(Stored::Same);
    }
    let (payload, n_cookies, _) = collect_from(key, &snap, by_hand)?;
    let login = logged_in(t().name, &payload);
    if !login && base.as_ref().is_some_and(|b| b.login) {
        return Ok(Stored::LoggedOut);
    }
    payload.set("used", dict! { "from" => from, "to" => to });
    let mut vault = Vault::of(email, access)?;
    let mine = Use { lead: vault.access.leads(vault.me()), from, to };
    for _ in 0..3 {
        let list = vault.versions(20)?;
        let fresh = unseen(&list, base.as_ref(), vault.me());
        if !fresh.is_empty() {
            if open {
                return Ok(Stored::Newer);
            }
            if !settle(&mut Head::new(&mut vault, &fresh[0], GET_WAIT), mine, login, fresh)? {
                return Ok(Stored::Behind);
            }
        }
        if open && !by_hand && list.iter().any(|v| v.auto.is_none()) {
            return Ok(Stored::Open); // 以前的网关每存一次就多一份：开着的时候不一遍遍存，免得把以前的都挤掉
        }
        let head = list.first().map_or("", |v| v.id.as_str());
        if let Some((rev, size)) = vault.put(&payload, Put { expect: Some(head), auto: how != How::Keep })? {
            record(key, &Done { tid: &vault.access.tid, rev: &rev, at, cookies: n_cookies, size, pushed: true, sum: &sum, login })?;
            if open {
                change(key, |_, s| goes_on(s))?;
            } else if in_use(&live) {
                change(key, |_, s| s.set("opened", at))?; // 存的时候又打开了：从这时候算，不等下次打开
            }
            return Ok(Stored::Saved { cookies: n_cookies, size });
        }
    }
    refuse("browser_cloud", "别的设备也在存，这次没存上：过一会儿再试")
}

/// 存一次，没存的记下为什么（界面上说、每小时补的时候看要不要再试）。返回（做成了什么的代号，给人看的：不带账号的名字）
fn store_noted(key: &str, email: &str, how: How) -> R<(String, String)> {
    let done = |code: &str, why: &str| Ok((code.to_string(), why.to_string()));
    let (code, why) = match caught(|| store(key, email, how))? {
        Ok(Stored::Saved { cookies, size }) => {
            return done("saved", &format!("存到云端了（{cookies} 条 Cookie，{}）", super::size_text(size)))
        }
        Ok(Stored::Same) => return done("same", "云端已经是最新的"),
        Ok(Stored::Unused) => return done("unused", "这台 Mac 上还没用过它的浏览器，没有要存的"),
        Ok(Stored::Off) if on(record_of(&adir(key)).as_ref()) => return done("off", "没有云端备份"),
        Ok(Stored::Off) => return done("off", "在这台 Mac 上关了自动同步，没动它"),
        Ok(Stored::Open) => return done("open", "浏览器开着，这会儿拷不出完整的一份：退出以后自动存上去"),
        Ok(Stored::Member) => return done("member", "云端的备份由建 Team 的设备存：这台 Mac 只同步"),
        Ok(Stored::Newer) => (NEWER.to_string(), "云端有别的设备存的新一份：退出它的浏览器、再打开才换上".to_string()),
        Ok(Stored::Behind) => ("behind".into(), "别的设备存的那一份为准：下次打开时换上，这台的先在本机备份一份".into()),
        Ok(Stored::LoggedOut) => ("logged_out".into(), "这个浏览器里退出了登录：没有拿它换掉云端登录着的那一份".into()),
        Err(why) => why,
    };
    let live = path::join(&adir(key), "chrome");
    let seq = find_in(&all_team_browser_views(), t(), email).map_or(0, |v| v.seq);
    change(key, |rec, s| {
        let to = last_use(&live, Some(rec));
        s.set("last", dict! { "code" => code.as_str(), "why" => why.as_str(), "at" => time(), "to" => to, "team" => seq });
        if code == "behind" || code == NEWER {
            s.pop("wait"); // 问到了：下次打开就换，不等那五分钟
        }
    })?;
    Ok((code, why))
}

/// 没网、网关一时不行的：过一会儿再试就行
fn passing(code: &str) -> bool {
    matches!(code, "browser_cloud" | "browser_busy" | "browser_failed")
}

/// 浏览器退出以后在后台存：没存上的隔一会儿再试几次。测试里 `CCA_SYNC_PAUSE` 是隔几秒
fn store_after(key: &str, email: &str) -> R<(String, String)> {
    let pause = getenv("CCA_SYNC_PAUSE").and_then(|s| s.parse::<f64>().ok());
    let mut got = store_noted(key, email, How::After)?;
    for gap in RETRY {
        if !passing(&got.0) {
            break;
        }
        sleep(pause.unwrap_or(gap));
        signal::check()?;
        got = store_noted(key, email, How::After)?;
    }
    Ok(got)
}

/// 上次没存上的（`last`）现在还要不要再试。to：资料最后动过的时间；seq：手里是 Team 的第几版配置——换过了的再试一次，名额、套餐、密钥都在里面
fn again(last: &Dict, to: f64, now: f64, seq: i64) -> bool {
    let code = last.str("code").map(|s| s.to_string()).unwrap_or_default();
    if num(last, "to") != Some(to) {
        return true; // 后来又用过了
    }
    match code.as_str() {
        "behind" | "logged_out" => false,
        c if STUCK.contains(&c) || UNREADABLE.contains(&c) => {
            let same = last.get("team").and_then(|n| n.as_int()) == Some(seq);
            !same || num(last, "at").is_none_or(|at| now - at >= STUCK_FOR || now < at)
        }
        _ => true,
    }
}

/// 用过、还没存上去（不看内容变没变：那要把文件都读一遍）
fn pending(live: &str, rec: Option<&Dict>) -> bool {
    let at = rec.and_then(|r| r.dict("cloud")).and_then(|c| num(&c, "at"));
    has_content(live) && at.is_none_or(|at| last_use(live, rec) > at)
}

/// 没赶上的：三种工具里用过、还没存上去、浏览器已经退出了的账号
fn due() -> Vec<(&'static Tool, String)> {
    let views = all_team_browser_views();
    hold::dedicated()
        .into_iter()
        .filter(|(tool, key, rec)| {
            let live = path::join(&dir_of(tool, key), "chrome");
            if !on(rec.as_ref()) || !pending(&live, rec.as_ref()) {
                return false;
            }
            let Ok(Some(a)) = resolve_in(&views, tool, &parse_key(key).1) else { return false };
            cloud::of(&a, true) == "save"
                && sync_of(rec.as_ref()).dict("last").is_none_or(|l| again(&l, last_use(&live, rec.as_ref()), time(), a.seq))
                && !in_use(&live)
        })
        .map(|(tool, key, _)| (tool, key))
        .collect()
}

// ---- 打开以前：换上新的 ----

/// 说一句：stdout 一行「哪一种\t给人看的」（`cmd_browser_sync` 的 `open`）
fn say(kind: &str, text: &str) {
    out!("{kind}\t{text}");
    crate::py::io::flush_out();
}

/// 换上云端新的一份以后，接着要做什么
#[derive(Clone, Copy, PartialEq)]
enum To {
    /// 打开它
    Open,
    /// 打开它，没取到也不停：正登录着，等不得（bash 的 `BROWSER_ANYWAY`）
    Anyway,
    /// 登录它（打开登录页以前）：这台 Mac 上登录过的不用管，打开时会问
    Login,
    /// 自己点的同步、备份：刚才没问到的也再问
    Sync,
    /// 后台先取下来（[`fetch`]）
    Fetch,
}

impl To {
    /// 接着就要打开它
    fn opens(self) -> bool {
        matches!(self, To::Open | To::Anyway | To::Login)
    }
}

/// 哪个账号走到这一步
#[derive(Clone, Copy)]
struct Step<'a> {
    key: &'a str,
    to: To,
    /// 这台 Mac 上还没登录过它（[`never_in`]）
    new: bool,
}

impl Step<'_> {
    /// 云端的那一份没用上（没问到、没取下来、打不开、没换上），照样往下走，用的还是这台 Mac 上的：每次都说，不然看着像是已经换上了
    fn kept(self, why: &str) -> R<()> {
        let now = if self.new { "这台 Mac 上还没登录过它，打开是没登录的" } else { "先用这台 Mac 上的" };
        say("kept", &format!("{why}：{now}"));
        Ok(())
    }

    /// 同上，先看停不停：这台 Mac 上还没登录过的，打开就是没登录的，再登录一次又和云端的那一份各是各的。先停一下（`stop`，记在 `held`，一天最多一次），
    /// 再来一次还是不行才照样往下走
    fn without(self, why: &str) -> R<()> {
        if self.new && self.to.opens() {
            let now = time();
            let held = num(&sync_of(record_of(&adir(self.key)).as_ref()), "held");
            if self.to != To::Anyway && held.is_none_or(|at| (now - at).abs() >= STUCK_FOR) {
                change(self.key, |_, s| s.set("held", now))?;
                let who = name_now();
                say(
                    "stop",
                    &format!(
                        "{why}。{who} 在这台 Mac 上还没登录过，先没有打开（打开是没登录的）：再试一次会重新取，还是不行就照样打开"
                    ),
                );
                return Ok(());
            }
            change(self.key, |_, s| s.set("wait", now + FIRST_AGAIN))?;
        }
        self.kept(why)
    }
}

fn cca_version() -> String {
    getenv("CCA_VERSION").unwrap_or_default()
}

/// 云端的这一份上次打不开（`bad`），再取一遍也还是一样：为什么。那以后 Team 的配置换过了（里面也许有它的密钥）、cca 更新过了（也许认得它了）的
/// 是 None，再试一次
fn unreadable(s: &Dict, rev: &str, seq: i64) -> Option<String> {
    let b = s.dict("bad")?;
    let same = b.str("rev").as_deref() == Some(rev)
        && b.get("team").and_then(|n| n.as_int()) == Some(seq)
        && b.str("cca").as_deref() == Some(cca_version().as_str());
    same.then(|| b.str("why").map(|w| w.to_string()).unwrap_or_default())
}

/// 这台 Mac 上有没有登录过它（[`never_in`]）；没有云端的当作有
fn new_here(key: &str, email: &str) -> bool {
    let acc = adir(key);
    reachable(email)
        .is_some_and(|a| never_in(key, &path::join(&acc, "chrome"), Base::of(record_of(&acc).as_ref(), &a.tid).as_ref()))
}

/// 云端有别的设备存的新一份就换上（拿着启动锁调，浏览器没开着；`Fetch` 的不拿，自己在换上的那一下拿）。没问到、没换上的不挡着打开，说清楚为什么；
/// 这台 Mac 上还没登录过的先停一次（[`Step::without`]）
fn before_open(key: &str, email: &str, to: To) -> R<()> {
    let acc = adir(key);
    let live = path::join(&acc, "chrome");
    let rec = record_of(&acc);
    if !on(rec.as_ref()) {
        return Ok(());
    }
    let mut step = Step { key, to, new: new_here(key, email) };
    let only_new = matches!(to, To::Login | To::Fetch);
    if only_new && !step.new {
        return Ok(());
    }
    let Some(access) = (if step.new { reachable(email) } else { savable(email) }) else { return Ok(()) };
    if to.opens() {
        let (now, most, why) = if step.new {
            (time(), FIRST_AGAIN, "刚才没取到云端的那一份，过一会儿再取")
        } else {
            (time(), ASK_AGAIN, "刚才没问到云端有没有新的一份，过几分钟再问")
        };
        if num(&sync_of(rec.as_ref()), "wait").is_some_and(|w| w > now && w <= now + most) {
            return step.kept(why);
        }
    }
    let _turn = match try_turn(&acc, 0.0)? {
        Some(f) => f,
        // 正在存这台的（刚退出又打开）：云端没有比它新的
        None if !step.new || to == To::Fetch => return Ok(()),
        None => {
            say("say", "后台正在从云端取它的浏览器资料，等它取完……");
            let Some(f) = try_turn(&acc, FIRST_TURN)? else {
                return step.without("后台正在从云端取它的浏览器资料，还没取完");
            };
            step.new = new_here(key, email); // 也许已经取好了
            if only_new && !step.new {
                return Ok(());
            }
            f
        }
    };
    let left = left(&acc);
    let (rec, had) = (record_of(&acc), has_content(&live));
    let s = sync_of(rec.as_ref());
    let unasked = |why: &str| -> R<()> {
        if step.new {
            return step.without(&format!("没问到云端有没有它的备份（{why}）"));
        }
        change(key, |_, s| s.set("wait", time() + ASK_AGAIN))?;
        step.kept(&format!("没问到云端有没有新的一份（{why}）"))
    };
    let mut vault = match caught(|| Vault::of(email, access))? {
        Ok(v) => v,
        Err((_, why)) => return unasked(&why),
    };
    let list = match caught(|| vault.versions(if step.new { FIRST_ASK } else { ASK_WAIT }))? {
        Ok(l) => l,
        Err((_, why)) => return unasked(&why),
    };
    if s.has("wait") {
        change(key, |_, s| {
            s.pop("wait");
        })?;
    }
    let base = Base::of(rec.as_ref(), &vault.access.tid);
    // 这台上什么都没有的：云端的哪一份都要，这台自己以前存的也是
    let fresh = if had { unseen(&list, base.as_ref(), vault.me()) } else { &list[..] };
    let Some(head) = fresh.first() else {
        if s.has("held") {
            change(key, |_, s| {
                s.pop("held");
            })?;
        }
        return Ok(());
    };
    let missed = |why: &str| step.without(&format!("云端有{}，没换上（{why}）", if step.new { "它的备份" } else { "新的一份" }));
    if let Some(why) = unreadable(&s, &head.id, vault.access.seq) {
        return missed(&why);
    }
    if to == To::Fetch && s.dict("tried").is_some_and(|x| tried(&x, &head.id)) {
        return Ok(());
    }

    // 这台上次同步以后也用过：先看谁的为准
    let (from, until) = span(&live, rec.as_ref(), base.as_ref(), None);
    let same = |b: &Base| until <= b.at || (!b.sum.is_empty() && sum_of(&live).is_ok_and(|s| s == b.sum));
    let changed = had && !base.as_ref().is_some_and(same);
    let here = had && signed_in(&live).unwrap_or(false);
    let mine = Use { lead: vault.access.leads(vault.me()), from, to: until };
    let most = match to {
        To::Fetch => FETCH_GET,
        _ if step.new => FIRST_GET,
        _ => GET_WAIT,
    };
    let mut theirs = Head::new(&mut vault, head, most);
    theirs.left = left;
    let got = caught(|| {
        if changed && settle(&mut theirs, mine, here, fresh)? {
            return Ok(None);
        }
        say(
            "say",
            if had {
                "云端有别的设备存的新一份，正在换上……"
            } else {
                "正在从云端取它的浏览器资料……"
            },
        );
        theirs.doc().map(Some)
    })?;
    // 没取下来、打不开的：为什么
    let lost = theirs.got.take().and_then(Result::err);
    let sealed = std::mem::take(&mut theirs.sealed);
    if let Some((_, why)) = lost.as_ref().filter(|(code, _)| UNREADABLE.contains(&code.as_str())) {
        let (rev, seq, cca) = (head.id.as_str(), vault.access.seq, cca_version());
        change(key, |_, s| s.set("bad", dict! { "rev" => rev, "why" => why.as_str(), "team" => seq, "cca" => cca }))?;
    }
    let (d, size) = match (got, lost) {
        (Ok(Some(x)), _) => x,
        // 这台的为准：退出以后存上去。那一份没取下来看、照存的时间定的，也说一声
        (Ok(None), lost) => {
            return match lost {
                Some((_, why)) => step.kept(&format!("云端有别的设备存的新一份，没取下来（{why}）")),
                None => Ok(()),
            };
        }
        (Err((_, why)), _) => return missed(&why),
    };
    let login = logged_in(t().name, &d);
    if here && !login {
        // 那一份里没有登录状态：换上它就掉登录了。留着这台的，下次存上去就是最新的
        say("say", "云端的那一份里没有登录状态：还用这台 Mac 上的");
        let tid = vault.access.tid.as_str();
        record(key, &Done { tid, rev: &head.id, at: time(), cookies: 0, size, pushed: false, sum: "", login })?;
        return touched(key);
    }
    // 后台取的换上的这一下才拿启动锁：打开它的那条命令拿着锁在等这边，不反过来等它，取好的留给它
    let _launch = match to {
        To::Fetch => match flock(&path::join(&acc, "browser-launch.lock"), 0.0)? {
            Some(f) if !has_content(&live) && !in_use(&live) => Some(f),
            _ => return leave(&acc, &head.id, &sealed),
        },
        _ => None,
    };
    if !had {
        // 这台还没用过：先照 Team 定的硬件配置来，再放进登录状态
        let _lock = Lock::acquire()?;
        config::before_launch(key, false)?;
    }
    let (set, _, _, kept) = match caught(|| put_in(key, &d, Fit::Over(changed.then_some("pull"))))? {
        Ok(x) => x,
        Err((_, why)) => {
            if to == To::Fetch {
                let (rev, cca) = (head.id.as_str(), cca_version());
                change(key, |_, s| s.set("tried", dict! { "rev" => rev, "at" => time(), "cca" => cca }))?;
            }
            return missed(&why);
        }
    };
    let done =
        Done { tid: &vault.access.tid, rev: &head.id, at: time(), cookies: set, size, pushed: false, sum: &sum_of(&live)?, login };
    record(key, &done)?;
    let dev = d.str("device").map(|s| s.to_string()).unwrap_or_default();
    let made = d.get("made").and_then(|x| x.as_num()).map(when).unwrap_or_default();
    let kept = kept.map_or(String::new(), |b| format!("。这台 Mac 上原来的存成了备份 {}", b.id));
    say("new", &format!("{} 的浏览器换上了云端的新一份：{dev} 上 {made} 存的{kept}", name_now()));
    Ok(())
}

/// 后台取下来了、放不进去的这一份（`tried`）：一天里不再每小时下载一遍。cca 更新过了的再试
fn tried(x: &Dict, rev: &str) -> bool {
    let at = num(x, "at").unwrap_or(0.0);
    x.str("rev").as_deref() == Some(rev)
        && x.str("cca").as_deref() == Some(cca_version().as_str())
        && (time() - at).abs() < STUCK_FOR
}

/// 还没在这台 Mac 上用过、云端取得回来的账号：后台先把它们取下来（[`fetch`]）。关了自动同步的不算；Intel 的 Mac 上要请 Google Chrome 写，后台不起它，
/// 打开的时候再取
fn missing() -> Vec<(&'static Tool, String)> {
    if kernel::host_arch() == "x86_64" {
        return Vec::new();
    }
    let views = all_team_browser_views();
    accounts()
        .into_iter()
        .filter(|(tool, key)| {
            let acc = dir_of(tool, key);
            matches!(resolve_in(&views, tool, &parse_key(key).1), Ok(Some(a)) if !cloud::of(&a, false).is_empty())
                && !has_content(&path::join(&acc, "chrome"))
                && on(record_of(&acc).as_ref())
        })
        .collect()
}

/// 后台取一个还没用过的。先问云端有没有：没有的什么都不留下（不建目录、不建记录）。没取成的不说：打开它的时候还要再取，那时候说
fn fetch(key: &str, email: &str) -> R<()> {
    let Some(access) = reachable(email) else { return Ok(()) };
    if has_content(&path::join(&adir(key), "chrome")) || Vault::of(email, access)?.versions(FIRST_ASK)?.is_empty() {
        return Ok(());
    }
    before_open(key, email, To::Fetch)
}

// ---- 给人看、给界面的 ----

/// `cca browser` 里的一行；没有云端备份的没有
pub fn line(acc: &str, rec: Option<&Dict>, access: Option<&AccountBrowserAccess>, cmd: &str, shown: &str) -> Option<String> {
    access.filter(|a| cloud::of(a, true) == "save")?;
    if !on(rec) {
        return Some(format!("关着（打开：{cmd} on {shown}）"));
    }
    let live = path::join(acc, "chrome");
    let why = note(&live, rec).map(|(_, why, _)| format!("。上次没存：{why}")).unwrap_or_default();
    Some(format!("开着：退出浏览器就存到云端，打开前换上别的设备存的新一份{why}（关掉：{cmd} off {shown}）"))
}

/// 上次为什么没存上：存上了、后来又用过的、关了自动同步的不说
fn note(live: &str, rec: Option<&Dict>) -> Option<(String, String, f64)> {
    let l = sync_of(rec).dict("last").filter(|_| on(rec))?;
    let text = |k: &str| l.str(k).map(|s| s.to_string()).unwrap_or_default();
    let code = text("code");
    let fits = pending(live, rec) && (num(&l, "to") == Some(last_use(live, rec)) || (code == NEWER && in_use(live)));
    fits.then(|| (code, text("why"), num(&l, "at").unwrap_or(0.0)))
}

/// 三种工具的官方账号：（工具、账号表的键）。only：只要这几个（`工具:账号表的键`，手机请的只有它看得到的）；空的是都要
fn chosen(only: &[String]) -> Vec<(&'static Tool, String)> {
    accounts()
        .into_iter()
        .filter(|(tool, key)| only.is_empty() || only.iter().any(|o| *o == format!("{}:{key}", tool.name)))
        .collect()
}

fn accounts() -> Vec<(&'static Tool, String)> {
    let keys = |tool: &Tool| load_quiet(&tool.table).and_then(|v| v.as_dict()).map(|d| d.keys()).unwrap_or_default();
    let all = tools().iter().flat_map(|tool| keys(tool).into_iter().map(move |k| (tool, k.to_string())));
    all.filter(|(_, key)| !parse_key(key).1.is_empty()).collect()
}

/// `cca browser list`：这台 Mac 上每个账号的浏览器，网站看到的是什么样的电脑、自动同步、上次备份
fn list(paint: Paint) {
    let env = setup::Env::load();
    let mut last = "";
    for (tool, key) in accounts() {
        if last != tool.name {
            out!("{}{}", if last.is_empty() { "" } else { "\n" }, paint.bold(tool.label));
            last = tool.name;
        }
        let (acc, email) = (dir_of(tool, &key), parse_key(&key).1);
        let rec = record_of(&acc);
        let access = resolve_in(&env.views, tool, &email).ok().flatten();
        let team = config::team_config(&env.views, tool, &email);
        let computer = match env.opens(tool, &email) {
            Some(b) if b.kind == KernelKind::SystemChrome => "Google Chrome：没有固定的电脑，也没有云端备份".to_string(),
            Some(_) => config::computer(&acc, rec.as_ref(), team.as_ref(), &env.models)
                .map_or_else(|| "还没打开过，第一次打开时定下是什么样的电脑".to_string(), |h| h.title()),
            None if env.dedicated(tool, &email) => "独立浏览器还没装好".to_string(),
            None => "还打不开：这台 Mac 上没有装 Google Chrome".to_string(),
        };
        out!("  {}  {computer}", name_of(&key));
        let mut said = Vec::new();
        if access.as_ref().is_some_and(|a| cloud::of(a, true) == "save") {
            said.push(if on(rec.as_ref()) { "自动同步开着" } else { "自动同步关着" }.to_string());
            let at = rec.as_ref().and_then(|r| r.dict("cloud")).and_then(|c| num(&c, "at"));
            said.push(at.map_or("这台 Mac 上还没和云端同步过".to_string(), |at| format!("{} 和云端同步过", when(at))));
            said.extend(note(&path::join(&acc, "chrome"), rec.as_ref()).map(|(_, why, _)| why));
        }
        said.push(match super::backups(&acc).first() {
            Some(b) => format!("这台 Mac 上 {} 备份过", when(b.at)),
            None => "这台 Mac 上没有备份".to_string(),
        });
        out!("    {}", paint.dim(&said.join("；")));
    }
}

/// `_gui state` 账号的 `browser.sync`（PROTOCOL 2.2）
pub fn state_view(acc: &str, rec: Option<&Dict>) -> V {
    let live = path::join(acc, "chrome");
    V::Dict(dict! {
        "auto" => on(rec),
        "pending" => pending(&live, rec),
        "note" => note(&live, rec).map_or(V::None, |(code, why, at)| {
            V::Dict(dict! { "code" => code.as_str(), "why" => why.as_str(), "at_epoch" => at.floor() as i64 })
        }),
    })
}

/// `py browser-sync …`（bash 的 `_browser-sync`、`browser_sync_*`、`browser_backup_*`、`chrome_start`、`_team-sync`）：
/// - `open 账号 [hand|login|anyway]`：打开以前换上云端的新一份（`hand` 是自己点的同步、备份，`login` 是打开登录页以前：只管这台 Mac 上还没登录过的，
///   `anyway` 是登录页、登录邮件里的链接：等不得，怎么都要打开）；要说的话一行一句「哪一种\t给人看的」：`say` 做到哪了，`new` 换上了，`kept` 没问到、
///   没换上（用的还是这台 Mac 上的：打开的结果里、同步的结果里都要说），`stop` 同样没问到、没换上，这台 Mac 上还没登录过它，这一次先别打开
///   （`hand`、`anyway` 的没有）；总是 0
/// - `missing`：还没在这台 Mac 上用过、云端取得回来的账号，一行一个「工具\t账号表的键」；`fetch 账号`：后台把它取下来（不拿着启动锁调），什么都不说
/// - `store 账号 [after|now|hand]`：存上去。`after` 是退出以后在后台存（没存上的隔一会儿再试），`now` 是「立即同步」「全部同步」时的（自动的那一份），
///   `hand` 是「全部备份」时的（单独留一份：不是建 Team 的设备是 `member`，不存）；stdout 一行「做成了什么\t给人看的（不带账号的名字）」：`saved`、
///   `same`、`unused`（这台上还没用过）、`off`、`open`、`member`，没存上的是 `last.code` 的那几种
/// - `wait 账号`：它的浏览器退出以后要不要存（退出码 0 是要）
/// - `due`：没赶上的，一行一个「工具\t账号表的键」；`used [工具:键…]`：用过浏览器的官方账号、`owned [工具:键…]`：其中这台备份的（`owns`：不是 Team 给的、
///   给它的 Team 是这台建的）、`able [工具:键…]`：存得了云端的，同样的样子（写了的话只看这几个）
/// - `list [--color]`：每个账号的浏览器是什么样的电脑、同步和备份，给人看的
/// - `auto 账号 [on|off]`：开关；stdout 是 `on`、`off`，没有云端备份的是 `none`
pub fn cmd_browser_sync(args: &[String]) -> R<()> {
    if args.is_empty() {
        return refuse("browser_usage", "用法：browser-sync open|missing|fetch|store|wait|due|used|owned|able|list|auto …");
    }
    let rows = match args[0].as_str() {
        "due" => Some(due()),
        "missing" => Some(missing()),
        "used" => Some(chosen(&args[1..]).into_iter().filter(|(t, k)| has_content(&path::join(&dir_of(t, k), "chrome"))).collect()),
        "owned" => Some(
            chosen(&args[1..])
                .into_iter()
                .filter(|(t, k)| has_content(&path::join(&dir_of(t, k), "chrome")) && owns(t, &parse_key(k).1))
                .collect(),
        ),
        "able" => {
            let views = all_team_browser_views();
            let able = |(t, k): &(&'static Tool, String)| matches!(resolve_in(&views, t, &parse_key(k).1), Ok(Some(a)) if cloud::of(&a, true) == "save");
            Some(chosen(&args[1..]).into_iter().filter(able).collect())
        }
        _ => None,
    };
    if let Some(rows) = rows {
        for (tool, key) in rows {
            out!("{}\t{key}", tool.name);
        }
        return Ok(());
    }
    if args[0] == "list" {
        list(Paint::of(args.iter().any(|a| a == "--color")));
        return Ok(());
    }
    let key = crate::cmd::arg(args, 1, "");
    let email = parse_key(key).1;
    NAME.with(|n| *n.borrow_mut() = name_of(key));
    match args[0].as_str() {
        "open" => {
            let to = match crate::cmd::arg(args, 2, "") {
                "hand" => To::Sync,
                "login" => To::Login,
                "anyway" => To::Anyway,
                _ => To::Open,
            };
            match caught(|| before_open(key, &email, to))? {
                Ok(()) => Ok(()),
                Err((_, why)) => Step { key, to, new: new_here(key, &email) }.without(&format!("没有和云端同步（{why}）")),
            }
        }
        "fetch" => {
            let _ = caught(|| fetch(key, &email))?;
            Ok(())
        }
        "store" => {
            let (code, why) = match crate::cmd::arg(args, 2, "") {
                "after" => store_after(key, &email)?,
                "hand" => store_noted(key, &email, How::Keep)?,
                "now" => store_noted(key, &email, How::Now)?,
                _ => store_noted(key, &email, How::After)?,
            };
            out!("{code}\t{why}");
            Ok(())
        }
        "wait" if watches(key) => Ok(()),
        "wait" => crate::py::exit(1),
        "auto" => {
            if savable(&email).is_none() {
                out!("none");
                return Ok(());
            }
            match crate::cmd::arg(args, 2, "") {
                "" => {}
                "on" => change(key, |_, s| {
                    s.pop("auto");
                })?,
                "off" => change(key, |_, s| s.set("auto", false))?,
                x => return refuse("browser_usage", format!("只有 on 和 off，不认识 {x}")),
            }
            out!("{}", if on(record_of(&adir(key)).as_ref()) { "on" } else { "off" });
            Ok(())
        }
        x => refuse("browser_usage", format!("不认识的操作：{x}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(lead: bool, from: f64, to: f64) -> Use {
        Use { lead, from, to }
    }

    fn v(id: &str, at: i64, dev: &str) -> Version {
        Version { id: id.into(), at, size: 1, dev: dev.into(), auto: Some(true) }
    }

    fn base(rev: &str, at: f64) -> Base {
        Base { rev: rev.into(), at, sum: String::new(), login: true }
    }

    #[test]
    fn admins_win_only_when_both_were_in_use() {
        let (admin, member) = (true, false);
        assert!(ours(at(member, 9.0, 10.0), &[]), "没有没见过的：存自己的");
        // 同时在用：管理员的设备为准，谁后关的不管
        assert!(ours(at(admin, 9.0, 10.0), &[at(member, 9.5, 11.0)]));
        assert!(!ours(at(member, 9.5, 11.0), &[at(admin, 9.0, 10.0)]));
        // 先后用的：以后用的为准，管理员上星期没存上的不会盖掉成员今天的
        assert!(!ours(at(admin, 1.0, 2.0), &[at(member, 9.0, 10.0)]));
        assert!(ours(at(member, 9.0, 10.0), &[at(admin, 1.0, 2.0)]));
        // 身份一样的：以后用的为准
        assert!(ours(at(member, 9.0, 11.0), &[at(member, 9.5, 10.0)]) && !ours(at(admin, 9.0, 10.0), &[at(admin, 9.5, 11.0)]));
        // 没见过的有好几份：每一份都赢过才留。管理员那一份后面接着成员的，成员这台和管理员的重叠过也让
        assert!(!ours(at(member, 9.0, 12.0), &[at(member, 11.0, 11.5), at(admin, 10.0, 10.0)]));
        assert!(!ours(at(admin, 9.0, 10.0), &[at(admin, 11.0, 12.0), at(member, 9.5, 9.8)]));
        assert!(ours(at(admin, 9.0, 10.0), &[at(member, 9.5, 11.0), at(admin, 7.0, 8.0)]));
    }

    #[test]
    fn what_this_device_has_not_seen() {
        let list = [v("50-aa", 50, "b"), v("40-aa", 40, "c"), v("30-aa", 30, "a"), v("20-aa", 20, "b")];
        let ids = |b: Option<&Base>, me: &str| unseen(&list, b, me).iter().map(|v| v.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(None, "a"), ["50-aa", "40-aa", "30-aa", "20-aa"], "没同步过：都没见过");
        assert_eq!(ids(Some(&base("40-aa", 41.0)), "x"), ["50-aa"]);
        assert_eq!(ids(Some(&base("50-aa", 51.0)), "x"), Vec::<String>::new());
        assert_eq!(ids(Some(&base("20-aa", 21.0)), "a"), ["50-aa", "40-aa"], "自己存上了、没等到回话的算见过");
        assert_eq!(ids(Some(&base("35-gone", 36.0)), "x"), ["50-aa", "40-aa"], "那一份不在了：照编号里的时间比");
        assert_eq!(ids(Some(&base("latest", 45.0)), "x"), ["50-aa"], "以前的 cca 没记编号：照同步的时间比");
        assert!(unseen(&[], Some(&base("50-aa", 51.0)), "x").is_empty());
    }

    #[test]
    fn only_the_session_cookie_counts_as_a_login() {
        assert!(login_cookie("claude", ".claude.ai", "sessionKey") && login_cookie("claude", "claude.ai", "sessionKey"));
        assert!(!login_cookie("claude", "evilclaude.ai", "sessionKey") && !login_cookie("claude", ".claude.ai", "__cf_bm"));
        assert!(login_cookie("codex", "chatgpt.com", "__Secure-next-auth.session-token.0"));
        assert!(login_cookie("agy", ".google.com", "SID") && !login_cookie("codex", ".google.com", "SID"));
        let doc = |expires: f64| {
            let c = dict! { "name" => "sessionKey", "domain" => ".claude.ai", "expires" => expires };
            dict! { "cookies" => V::List(crate::py::obj::List::from_vec(vec![V::Dict(c)])) }
        };
        assert!(logged_in("claude", &doc(time() + 60.0)) && !logged_in("claude", &doc(time() - 60.0)), "过期了的不算");
        assert!(!logged_in("claude", &Dict::new()));
    }

    #[test]
    fn what_is_worth_trying_again() {
        const TEAM: i64 = 7;
        let last = |code: &str, at: f64| dict! { "code" => code, "at" => at, "to" => 100.0, "team" => TEAM };
        let again = |last: &Dict, to: f64, now: f64| again(last, to, now, TEAM);
        for code in ["behind", "logged_out"] {
            assert!(!again(&last(code, 100.0), 100.0, 9e9) && again(&last(code, 100.0), 200.0, 200.0), "{code}：再用过才看");
        }
        assert!(
            !again(&last("browser_big", 1000.0), 100.0, 2000.0) && again(&last("browser_big", 1000.0), 100.0, 1000.0 + STUCK_FOR)
        );
        assert!(again(&last("browser_big", 1000.0), 101.0, 1001.0), "又用过了：也许清掉了一些");
        assert!(again(&last("browser_cloud", 1000.0), 100.0, 1001.0), "没网的下一趟就试");
        // 名额不够、没有密钥这些：Team 的配置换过了就再试，不等一天。以前的 cca 没记那时候是第几版的也是
        let quota = last("browser_quota", 1000.0);
        assert!(!again(&quota, 100.0, 1001.0) && super::again(&quota, 100.0, 1001.0, TEAM + 1));
        quota.pop("team");
        assert!(again(&quota, 100.0, 1001.0));
        assert!(!super::again(&last("behind", 1000.0), 100.0, 1001.0, TEAM + 1), "以别的设备为准的不看配置");
    }

    #[test]
    fn a_copy_that_would_not_open_is_tried_again_when_something_changed() {
        let s = dict! { "bad" => dict! { "rev" => "50-aa", "why" => "没有它的密钥", "team" => 7, "cca" => cca_version() } };
        assert_eq!(unreadable(&s, "50-aa", 7).as_deref(), Some("没有它的密钥"), "还是那一份：不再取一遍，照样说为什么");
        assert_eq!(unreadable(&s, "60-aa", 7), None, "别的设备存了新的");
        assert_eq!(unreadable(&s, "50-aa", 8), None, "Team 的配置换过了");
        s.dict("bad").expect("记着").set("cca", "0.0.1");
        assert_eq!(unreadable(&s, "50-aa", 7), None, "cca 更新过了");
        s.set("bad", "50-aa");
        assert_eq!(unreadable(&s, "50-aa", 7), None, "以前的 cca 记的只有编号");
    }

    #[test]
    fn a_login_outweighs_who_wins() {
        let asked = std::cell::Cell::new(0);
        let keep = |win, here, signed| {
            let said = keeps(win, here, || {
                asked.set(asked.get() + 1);
                Ok(signed)
            });
            matches!(said, Ok(true))
        };
        assert!(keep(true, true, true) && !keep(false, false, false) && asked.get() == 0, "用不着看那一份的就不取");
        assert!(!keep(true, false, true), "这台没登录、那边登录着：后用的也让");
        assert!(keep(false, true, false), "这台登录着、那边没登录：那边后用的也不换");
        assert!(keep(true, false, false) && !keep(false, true, true), "两边一样：照谁的为准");
    }

    /// 一台设备：和程序里一样只看「云端有哪几份、上次同步到哪一份、改没改、登录着没有」
    struct Dev {
        id: &'static str,
        lead: bool,
        data: u32,
        login: bool,
        dirty: bool,
        span: (f64, f64),
        base: Option<Base>,
    }

    /// 云端的一份：版本、内容、登录着没有、用的那一段
    type Stored = (Version, u32, bool, (f64, f64));

    struct World {
        /// 新的在前
        cloud: Vec<Stored>,
        leads: Vec<&'static str>,
        clock: i64,
    }

    impl World {
        fn fresh(&self, d: &Dev) -> usize {
            let list: Vec<Version> = self.cloud.iter().map(|c| c.0.clone()).collect();
            unseen(&list, d.base.as_ref(), d.id).len()
        }

        /// 和 `settle` 一样：每台设备最新的那一份
        fn keeps(&self, d: &Dev, fresh: usize) -> bool {
            let used = |(v, _, _, (from, to)): &Stored| at(self.leads.contains(&v.dev.as_str()), *from, *to);
            let list: Vec<Version> = self.cloud[..fresh].iter().map(|c| c.0.clone()).collect();
            let theirs: Vec<Use> = newest_of_each(&list).into_iter().map(|i| used(&self.cloud[i])).collect();
            matches!(keeps(ours(at(d.lead, d.span.0, d.span.1), &theirs), d.login, || Ok(self.cloud[0].2)), Ok(true))
        }

        fn synced(&self, d: &mut Dev, rev: &str, login: bool) {
            (d.base, d.dirty) = (Some(Base { login, ..base(rev, self.clock as f64) }), false);
        }

        /// 存上去。只留最近的几份：见过的那一份可能已经不在了
        fn put(&mut self, d: &mut Dev) {
            self.clock += 1;
            let id = format!("{}-{:08x}", self.clock, d.data);
            self.cloud.insert(0, (v(&id, self.clock, d.id), d.data, d.login, d.span));
            self.cloud.truncate(4);
            self.synced(d, &id, d.login);
        }

        /// 退出以后：没输的存上去
        fn store(&mut self, d: &mut Dev) {
            if !d.dirty || (!d.login && d.base.as_ref().is_some_and(|b| b.login)) {
                return;
            }
            let fresh = self.fresh(d);
            if fresh == 0 || self.keeps(d, fresh) {
                assert!(d.login || !self.cloud.first().is_some_and(|c| c.2), "没登录的压在了登录着的上面");
                self.put(d);
            }
        }

        /// 打开以前：云端有新的、没输的换上
        fn open(&mut self, d: &mut Dev) {
            self.clock += 1;
            let fresh = self.fresh(d);
            if fresh == 0 || (d.dirty && self.keeps(d, fresh)) {
                return;
            }
            let (rev, data, login, _) = self.cloud[0].clone();
            self.synced(d, &rev.id, login);
            if d.login && !login {
                // 留着这台的，下次存上去
                (d.dirty, d.span) = (true, (self.clock as f64, self.clock as f64));
            } else {
                (d.data, d.login) = (data, login);
            }
        }
    }

    #[test]
    fn every_order_of_use_settles_on_one_copy() {
        use crate::cmd::browser::identity::splitmix64;
        for seed in 0..2000u64 {
            let mut n = 0u64;
            let mut roll = |max: u64| {
                n += 1;
                splitmix64(seed, n) % max
            };
            let mut devs = [("a", true), ("b", false), ("c", roll(2) == 0)].map(|(id, lead)| Dev {
                id,
                lead,
                data: 0,
                login: false,
                dirty: false,
                span: (0.0, 0.0),
                base: None,
            });
            let mut w = World { cloud: Vec::new(), leads: devs.iter().filter(|d| d.lead).map(|d| d.id).collect(), clock: 1000 };
            let mut made = 0u32;
            for _ in 0..40 {
                w.clock += 1 + roll(50) as i64;
                let d = &mut devs[roll(3) as usize];
                let online = roll(4) > 0;
                match roll(7) {
                    // 打开，再用一会儿：有时候登录、退出登录
                    0..=2 => {
                        if online {
                            w.open(d);
                        }
                        let from = w.clock as f64;
                        w.clock += 1 + roll(100) as i64;
                        made += 1;
                        d.span = (if d.dirty { d.span.0 } else { from }, w.clock as f64);
                        (d.data, d.dirty, d.login) = (made, true, d.login != (roll(4) == 0));
                    }
                    // 自己点着存的：不管谁的为准、登录着没有
                    3 if online && d.data > 0 && roll(3) == 0 => w.put(d),
                    _ if online => w.store(d),
                    _ => {}
                }
            }
            // 都连上网、都不再用：每台先存（能存的），再打开看一眼，几轮以后都是同一份
            let any_login = devs.iter().any(|d| d.login);
            for d in (0..4).flat_map(|_| 0..3) {
                w.store(&mut devs[d]);
                w.open(&mut devs[d]);
            }
            let head = w.cloud.first();
            assert!(!any_login || head.is_some_and(|c| c.2), "第 {seed} 种：有登录着的，最后却没有了");
            for d in &devs {
                // 自己退出了登录、别的设备也没有新的：就这么留着
                let left = d.dirty && !d.login && d.base.as_ref().is_some_and(|b| b.login);
                assert!(left || (!d.dirty && head.is_none_or(|c| c.1 == d.data)), "第 {seed} 种：{} 停在 {}", d.id, d.data);
            }
        }
    }
}
