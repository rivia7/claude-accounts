//! 换浏览器时把登录状态搬过去（docs/dev/browser.md「用哪个浏览器」）：账号启用、移出独立浏览器，资料目录还是同一个，可 Cookie 各用各的钥匙加密——
//! Google Chrome 用钥匙串里它自己的那把，CCA-Chromium 用 cca 的主密钥——谁也读不懂对方存的。
//!
//! CCA-Chromium 没拿到 cca 给的密钥时，用的也是钥匙串里它自己的一把（[`ask_own`]）：4.1.13 及以前打开时把密钥文件删得太早，常常是这样。没换浏览器，
//! 打开以前一样搬一遍，换回 cca 的。
//!
//! 两种浏览器一打开就把读不懂的 Cookie 从库里删光（2026-12-20 拿真的试的），所以先搬好再打开：新的库在临时目录里做好、重新读一遍核对过，备份完
//! 现在的，最后一步改名换上。断在哪里都还有完整的一份，再打开一次会接着搬。没搬成的第一次先不打开、说清楚为什么；再来一次还不行才照样打开
//! （要重新登录，原来的在备份里）。

use super::cookies::spot;
use super::kernel::{self, ActiveBrowser, KernelKind};
use super::{
    cdp, cookies, copy_cookie_db_to_work, last_kernel, last_kernel_version, make_backup, read_cookies, tidy, Work, KERNEL_STATE,
};
use crate::core::base::CCA_HOME;
use crate::core::model::{adir, name_of};
use crate::core::tool::t;
use crate::py::fail::{die, Fail, R};
use crate::py::fs::{load_quiet, makedirs_mode, save_json};
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::text::sh_quote;
use crate::py::time::time;
use crate::{dict, err};
use std::collections::HashSet;

/// 没搬成、先没打开的记号：在资料目录的 [`KERNEL_STATE`] 里记着要换成哪一种。真的打开时那个文件整份重写，记号跟着没了
const WAITING: &str = "not_carried";

/// 搬好了的
struct Carried {
    /// 几条
    n: usize,
    /// 新的浏览器不收的几条
    odd: usize,
    /// 没换浏览器：是 CCA-Chromium 用它自己的密钥存的，换成了 cca 的
    own: bool,
}

/// 没有要搬的是 None
type Moved = Option<Carried>;

/// 打开以前：这份资料上次是另一种浏览器用的，就把登录状态搬过来。Err 是没搬成、先别打开，带着给人看的原因。拿着 Lock 调，账号的浏览器没开着
pub fn carry(key: &str, live: &str, to: &ActiveBrowser) -> R<Result<(), String>> {
    let (who, now) = (name_of(key), to.kind.label());
    let (from, got) = if to.kind == KernelKind::CcaChromium {
        match cookies::active_os_crypt_password() {
            Ok(pw) => (KernelKind::SystemChrome.label(), enter(key, live, &pw)),
            Err(e) => return Ok(Err(e.to_string())), // 钥匙串锁着：CCA-Chromium 反正打不开，不算搬没搬成
        }
    } else {
        (KernelKind::CcaChromium.label(), leave(key, live, to))
    };
    let why = match got {
        Ok(None) => return Ok(Ok(())),
        Ok(Some(Carried { n, odd, own })) => {
            let odd = if odd > 0 { format!("，另外 {odd} 条它不收") } else { String::new() };
            if own {
                err!("{who} 的登录状态接回来了（{n} 条 Cookie{odd}）：上次是浏览器用它自己的密钥存的，换成了 cca 的");
            } else {
                err!("{who} 换成 {now} 打开：登录状态搬过来了（{n} 条 Cookie{odd}）");
            }
            return Ok(Ok(()));
        }
        Err(e @ Fail::Exit(_)) => return Err(e),
        Err(e) => e.to_string().replace(['\t', '\n'], " "),
    };
    let what = if last_kernel(live) == to.kind.id() {
        format!("{who} 的登录状态读不出来：{why}") // 没换浏览器，是钥匙换了
    } else {
        format!("{who} 这次要换成 {now} 打开，{from} 里的登录状态没搬过来：{why}")
    };
    if !waiting(live, to.kind) {
        set_waiting(live, Some(to.kind))?;
        return Ok(Err(format!(
            "{what}。先没有打开（打开的话原来的登录就没了）。再打开一次会重新搬；还是不行就照样打开，那时候要重新登录，原来的会自动备份"
        )));
    }
    set_waiting(live, None)?; // 备份里不带记号：恢复了它再打开，是重新来过
    match make_backup(key, Some("migrate"), None) {
        Ok(saved) => {
            let back = saved.map_or_else(String::new, |(b, _)| format!("{} browser restore {} {}", t().cmd, sh_quote(&who), b.id));
            err!("{what}。照样打开了，要重新登录一次；原来的备份好了，想再搬一次先换回它：{back}");
            Ok(Ok(()))
        }
        Err(e @ Fail::Exit(_)) => Err(e),
        Err(e) => Ok(Err(format!("{what}。原来的也没备份成（{e}），先没有打开"))),
    }
}

/// 不是用 cca 的密钥存的搬进 CCA-Chromium：请存它的那个浏览器自己读出来（Google Chrome，或者没拿到 cca 给的密钥的 CCA-Chromium），离线写进新的库
fn enter(key: &str, live: &str, pw: &str) -> R<Moved> {
    let Some(jar) = jar_of(live)? else { return Ok(None) };
    // 没加密的、用以前那把固定口令加密的就地换成 cca 的钥匙；剩下读不懂的是浏览器用它自己的钥匙存的
    if cookies::rekey_cookies_db_with_pw(live, pw)?.opaque == 0 {
        return Ok(None);
    }
    let (mine, others) = cookies::extract_cookies_with_pw(live, Some(pw))?;
    if others == 0 {
        return Ok(None); // 读不懂的只剩到期了的、没有到期日的：哪个浏览器打开都会丢掉它们
    }
    // 上次就是 CCA-Chromium 打开的还有读不懂的：先当它那次没拿到 cca 给的密钥。它自己也读不出来的，多半是 cca 的密钥换过了（钥匙串重建过、
    // 资料是从别的 Mac 拷来的）
    let ours = last_kernel(live) == KernelKind::CcaChromium.id();
    let unreadable = |why: &str| die(if ours { "钥匙串里 cca 的那把密钥换过了" } else { why });
    let work = work_for(key)?;
    let mut theirs = if ours { ask_own(live, &work, &jar)? } else { Vec::new() };
    let own = !theirs.is_empty();
    if !own {
        let Some(chrome) = kernel::detect_system_chrome() else {
            return unreadable("这台 Mac 上没有装 Google Chrome，它存的只有它自己读得出来");
        };
        theirs = ask(&chrome, &work, &jar)?;
    }
    if theirs.is_empty() {
        return unreadable("Google Chrome 自己也读不出来（它的密钥不在这台 Mac 的钥匙串里了，或者没让它用）");
    }
    let all = both(mine.into_iter().filter(lasting).collect(), theirs);
    let udd = work.at("new");
    let (n, odd) = bake_offline(&udd, &all, pw)?;
    place(key, &udd, &jar)?;
    Ok(Some(Carried { n, odd, own }))
}

/// CCA-Chromium 里的搬回本机的 Google Chrome：离线读出来，交给无界面的 Chrome 重新写一遍
fn leave(key: &str, live: &str, chrome: &ActiveBrowser) -> R<Moved> {
    if last_kernel(live) != KernelKind::CcaChromium.id() {
        return Ok(None);
    }
    let Some(jar) = jar_of(live)? else { return Ok(None) };
    let (mut all, others) = cookies::extract_cookies(live)?;
    if others == 0 && !all.iter().any(lasting) {
        return Ok(None);
    }
    let work = work_for(key)?;
    if others > 0 {
        let mut theirs = ask(chrome, &work, &jar)?;
        if !theirs.is_empty() && lost(&all, &theirs) == 0 {
            return Ok(None); // 上次搬好了、没来得及记下就断了：库里已经是 Chrome 自己的
        }
        if theirs.is_empty() {
            theirs = ask_own(live, &work, &jar)?; // 那次没拿到 cca 给的密钥
        }
        all = both(all, theirs);
        if all.is_empty() {
            return die("钥匙串里 cca 的那把密钥没有了，原来的读不出来");
        }
    }
    if !all.iter().any(lasting) {
        return Ok(None);
    }
    let udd = work.at("new");
    makedirs_mode(&udd, 0o700)?;
    let (n, odd) = bake(&chrome.binary_path, &work, &udd, &all)?;
    if n == 0 {
        return die("Google Chrome 一条都没收下");
    }
    place(key, &udd, &jar)?;
    Ok(Some(Carried { n, odd, own: false }))
}

/// 离线把 Cookie 写进 udd 的 `Default/Cookies`（CCA-Chromium 用的，拿 pw 加密），再读一遍核对。返回（写进去几条，不合规矩没收的几条）；
/// 少了哪一条、哪一条读不出来都算没写成，是 `Fail::Die(为什么)`，这里不往 stdout 说
pub(super) fn bake_offline(udd: &str, jar: &[Dict], pw: &str) -> R<(usize, usize)> {
    let (n, odd) = cookies::inject_cookies_with_pw(udd, jar, pw)?;
    let gone = lost(jar, &cookies::extract_cookies_with_pw(udd, Some(pw))?.0);
    if gone > odd {
        return die(format!("写进去 {n} 条 Cookie，核对时少了 {} 条", gone - odd));
    }
    Ok((n, odd))
}

/// 用本机的 Chrome 把 Cookie 写进 udd 的 `Default/Cookies`（它用自己的钥匙串加密），再起一遍读回来核对。返回（写进去几条，它不收的几条）：
/// 没有到期日的也交给它，可它重开一次就丢掉，所以不算数。没写成是 `Fail::Die(为什么)`，这里不往 stdout 说
pub(super) fn bake(chrome: &str, work: &Work, udd: &str, jar: &[Dict]) -> R<(usize, usize)> {
    let log = work.at("chrome.log");
    let mut c = cdp::Chrome::launch(chrome, udd, &log)?;
    let batch = |some: &[Dict]| dict! { "cookies" => V::List(List::from_vec(some.iter().cloned().map(V::Dict).collect())) };
    if !jar.is_empty() && c.ask("Storage.setCookies", batch(jar))?.is_err() {
        // 有一条不收，它整批都不收：一条一条来
        for one in jar {
            let _ = c.ask("Storage.setCookies", batch(std::slice::from_ref(one)))?;
        }
    }
    let held = c.call("Storage.getCookies", Dict::new())?.list("cookies").unwrap_or_default();
    let held: Vec<Dict> = held.items().into_iter().filter_map(|x| cdp::cookie_param(&x.as_dict()?)).filter(lasting).collect();
    c.close()?;
    let refused = lost(jar, &held);
    if !held.is_empty() {
        let file = path::join_all(&[udd, "Default", "Cookies"]);
        if !path::isfile(&file) {
            return die("Chrome 没把 Cookie 写进磁盘");
        }
        let check = work.at("check");
        makedirs_mode(&path::join(&check, "Default"), 0o700)?;
        std::fs::copy(&file, path::join_all(&[&check, "Default", "Cookies"]))?;
        let gone = lost(&held, &read_cookies(chrome, &check, &log)?.1);
        if gone > 0 {
            let (n, set) = (held.len() - gone, held.len());
            return die(format!("写进去 {set} 条 Cookie，核对时 Chrome 只读回 {n} 条"));
        }
    }
    Ok((held.len(), refused))
}

/// 换上新的库：现在的先自动备份一份，再改名盖过去
fn place(key: &str, udd: &str, jar: &str) -> R<()> {
    let new = path::join_all(&[udd, "Default", "Cookies"]);
    std::fs::File::open(&new)?.sync_all()?;
    make_backup(key, Some("migrate"), None)?;
    for suf in ["-journal", "-wal", "-shm"] {
        let _ = std::fs::remove_file(format!("{jar}{suf}"));
    }
    std::fs::rename(&new, jar)?;
    Ok(())
}

/// 请这个浏览器读一份库的拷贝（它一打开就删掉读不懂的，绝不拿真的给它）：读得出来的都是它用自己的密钥存的
fn ask(browser: &ActiveBrowser, work: &Work, jar: &str) -> R<Vec<Dict>> {
    let udd = work.at(&format!("read-{}", browser.kind.id()));
    copy_cookie_db_to_work(jar, &udd)?;
    let got = read_cookies(&browser.binary_path, &udd, &work.at("chrome.log"))?.1;
    Ok(got.iter().filter_map(cdp::cookie_param).filter(lasting).collect())
}

/// 请 CCA-Chromium 自己读：没拿到 cca 给的密钥的那次，它用的是钥匙串里自己的一把（这样读的时候也不给它）。用上次打开 live 的那一版——钥匙串认的是
/// 那个程序，换一版的要先问人；那一版不在了用现在装着的。读不出来的、没装着它的是空的
pub(super) fn ask_own(live: &str, work: &Work, jar: &str) -> R<Vec<Dict>> {
    let now = || kernel::detect_active_browser().filter(|b| b.kind == KernelKind::CcaChromium);
    match kernel::installed_at(&CCA_HOME, &last_kernel_version(live)).or_else(now) {
        Some(own) => ask(&own, work, jar),
        None => Ok(Vec::new()),
    }
}

fn jar_of(live: &str) -> R<Option<String>> {
    Ok(cookies::resolve_cookies_db_path(live, false)?.filter(|f| cookies::is_sqlite_file(f)))
}

fn work_for(key: &str) -> R<Work> {
    let acc = adir(key);
    tidy(&acc)?;
    Work::new(&acc)
}

/// 有到期日的：没有的浏览器重开一次就丢掉
fn lasting(c: &Dict) -> bool {
    c.get("expires").and_then(|e| e.as_num()).is_some_and(|e| e > 0.0)
}

/// 两边读出来的合在一起，同一处的照前一份
pub(super) fn both(mut a: Vec<Dict>, b: Vec<Dict>) -> Vec<Dict> {
    let have: HashSet<_> = a.iter().map(spot).collect();
    a.extend(b.into_iter().filter(|c| !have.contains(&spot(c))));
    a
}

/// 该有、却没有的几条：照放在哪和值比。没有到期日的、这会儿已经到期的不算，浏览器自己会丢掉它们
fn lost(want: &[Dict], have: &[Dict]) -> usize {
    let one = |c: &Dict| (spot(c), c.get("value").map_or_else(String::new, |v| v.py_str()));
    let have: HashSet<_> = have.iter().map(one).collect();
    let now = time();
    let due = |c: &&Dict| c.get("expires").and_then(|e| e.as_num()).is_some_and(|e| e > now);
    want.iter().filter(due).filter(|c| !have.contains(&one(c))).count()
}

fn state_of(live: &str) -> (String, Dict) {
    let file = path::join(live, KERNEL_STATE);
    let d = load_quiet(&file).and_then(|v| v.as_dict()).unwrap_or_default();
    (file, d)
}

fn waiting(live: &str, to: KernelKind) -> bool {
    state_of(live).1.str(WAITING).as_deref() == Some(to.id())
}

fn set_waiting(live: &str, to: Option<KernelKind>) -> R<()> {
    let (file, d) = state_of(live);
    match to {
        Some(k) => d.set(WAITING, k.id()),
        None => {
            d.pop(WAITING);
        }
    }
    save_json(&file, &V::Dict(d), Some(0o600), false)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn c(name: &str, value: &str, expires: f64) -> Dict {
        dict! { "name" => name, "value" => value, "domain" => ".example.com", "path" => "/", "expires" => expires }
    }

    #[test]
    fn what_counts_as_lost() {
        let (now, part) = (time(), dict! { "topLevelSite" => "https://top.example.com", "hasCrossSiteAncestor" => true });
        let split = c("a", "1", now + 60.0);
        split.set("partitionKey", part);
        let want = [c("a", "1", now + 60.0), c("b", "2", now + 60.0), c("old", "3", now - 1.0), c("session", "4", -1.0), split];
        assert_eq!(lost(&want, &want), 0);
        assert_eq!(lost(&want, &want[..1]), 2, "到期了的、没有到期日的不算；同名不同分区的是两条");
        assert_eq!(lost(&want[..1], &[c("a", "changed", now + 60.0)]), 1, "值变了也是丢了");
        assert_eq!(lost(&want[..1], &[c("a", "1", now + 9.0)]), 0, "浏览器把到期日改短了的还是它");
        let bare = dict! { "name" => "a", "value" => "1", "domain" => ".example.com", "expires" => now + 60.0 };
        assert_eq!(lost(&[bare], &want), 0, "没写路径的是 /");
        // 以前的 Chrome 给的分区只是上层的网站
        let old = c("a", "1", now + 60.0);
        old.set("partitionKey", "https://top.example.com/");
        assert_eq!(lost(std::slice::from_ref(&old), &want), 1, "上层网站一样，中间隔着别的网站的是另一条");
        want[4].set("partitionKey", dict! { "topLevelSite" => "https://top.example.com", "hasCrossSiteAncestor" => false });
        assert_eq!(lost(&[old], &want), 0);
    }

    /// 数目照 2026-12-24 报上来的那一次（63 条，核对时读回 60 条）：3 条是网站换过的，旧的也在
    #[cfg(target_os = "macos")]
    #[test]
    fn a_backup_with_old_duplicates_goes_in() {
        use crate::py::shutil::TemporaryDirectory;
        let tmp = TemporaryDirectory::new("cca-bake-", &crate::py::fs::gettempdir()).unwrap();
        let pw = cookies::derive_os_crypt_password("k");
        let day = time() + 86400.0;
        let mut jar: Vec<Dict> = (0..60).map(|i| c(&format!("c{i}"), "v", day)).collect();
        jar.extend((0..3).map(|i| c(&format!("c{i}"), "renewed", day)));
        let udd = path::join(&tmp.name, "a");
        assert_eq!(bake_offline(&udd, &cookies::newest(jar), &pw).unwrap(), (60, 0));
        let (got, _) = cookies::extract_cookies_with_pw(&udd, Some(&pw)).unwrap();
        assert_eq!(got.iter().filter(|c| c.at("value").py_str() == "renewed").count(), 3, "留的是网站换过的那几条");

        // 分区写成一个网站的（以前的 Chrome 导出的）：写进去、读回来对得上
        let split = c("split", "1", day);
        split.set("partitionKey", "https://top.example.com");
        let split = [split, c("split", "2", day)];
        assert_eq!(bake_offline(&path::join(&tmp.name, "c"), &split, &pw).unwrap(), (2, 0));

        // 不合规矩的只数，不算少了；真少了的才停下
        let odd = c("odd", "v", day);
        odd.set("sameSite", "None");
        assert_eq!(bake_offline(&path::join(&tmp.name, "b"), &[c("a", "1", day), odd], &pw).unwrap(), (1, 1));
        let _ = tmp.cleanup();
    }

    #[test]
    fn both_keeps_the_first_at_the_same_spot() {
        let got = both(vec![c("a", "mine", 9.0)], vec![c("a", "theirs", 9.0), c("b", "2", 9.0)]);
        let values: Vec<String> = got.iter().map(|c| c.at("value").py_str()).collect();
        assert_eq!(values, ["mine", "2"]);
    }
}
