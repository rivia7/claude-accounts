//! 每个账号的浏览器跟不跟着自动更新内核（docs/dev/browser.md「内核的自动更新」）。
//!
//! 新的 CCA-Chromium 在后台查到就装好，开着的窗口照旧用原来那一版，账号下次打开时用新的。关了自动更新的账号一直用它停着的那一版：几个版本本来就
//! 并存，清理旧版本时给它留着。记在这台 Mac 上这个账号的 browser.json 里：`kernel: {"auto": false, "version", "at"}`（跟着更新的没有这一项）。
//! 只管这台 Mac：导出的文件、云端的备份、Team 的配置都不带，别的 Mac 上装着的不是同几版。

use super::kernel::{self, parse_version_key, ActiveBrowser};
use super::{dir_of, ensure_record, last_kernel_version, record_of, refuse, RECORD};
use crate::cmd::team::commercial::{all_team_browser_views, resolve_account_browser, slot_in};
use crate::core::base::{Lock, CCA_HOME};
use crate::core::model::{adir, name_of, parse_key};
use crate::core::tool::{t, tools, Tool};
use crate::py::fs::{listdir_sorted, load_quiet, save_json};
use crate::py::obj::{Dict, V};
use crate::py::text::sh_quote;
use crate::py::time::time;
use crate::py::{path, R};
use crate::{dict, out};
use std::collections::HashSet;

/// 关了自动更新的停在哪一版；跟着更新的是 None
pub fn held(rec: Option<&Dict>) -> Option<String> {
    let k = rec?.dict("kernel")?;
    let ver = k.str("version").map(|s| s.trim().to_string()).filter(|s| !s.is_empty())?;
    (k.get("auto").and_then(|v| v.as_bool()) == Some(false)).then_some(ver)
}

/// 停着的那一版（还装着的话）；跟着更新的、那一版不在了的是 None，用现在装着的
pub fn pinned(rec: Option<&Dict>) -> Option<ActiveBrowser> {
    kernel::installed_at(&CCA_HOME, &held(rec)?)
}

fn set(rec: &Dict, version: &str) {
    rec.set("kernel", dict! { "auto" => false, "version" => version, "at" => time().floor() });
}

/// 打开之前：停着的那一版不在了（有人删了它的目录），这次用的是 active：从此停在它上，不跟着接下来的更新。改了返回 true
pub fn settle(rec: &Dict, active: &ActiveBrowser) -> bool {
    let moved = held(Some(rec)).is_some_and(|v| v != active.version);
    if moved {
        set(rec, &active.version);
    }
    moved
}

/// 这台 Mac 上有账号停着的那几版，三种工具都算：清理旧版本时留着
pub fn versions_at(cca_home: &str) -> HashSet<String> {
    let mut out = HashSet::new();
    for tool in tools() {
        // 账号目录：Claude Code 的在 cca 的目录下，Codex、Antigravity 的在它们各自的子目录下
        let root = match tool.name {
            "claude" => path::join(cca_home, "accounts"),
            name => path::join_all(&[cca_home, name, "accounts"]),
        };
        for id in listdir_sorted(&root).unwrap_or_default() {
            out.extend(held(record_of(&path::join(&root, &id)).as_ref()));
        }
    }
    out
}

/// 查到新的内核以后在后台装不装
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Follow {
    /// 有账号跟着更新
    Yes,
    /// 启用了独立浏览器的都关了自动更新：只说有新版
    AllOff,
    /// 还没有账号启用独立浏览器
    Nobody,
}

/// accounts：这台 Mac 上启用了独立浏览器的账号的记录
fn follow_of(accounts: impl IntoIterator<Item = Option<Dict>>) -> Follow {
    let mut out = Follow::Nobody;
    for rec in accounts {
        if held(rec.as_ref()).is_none() {
            return Follow::Yes;
        }
        out = Follow::AllOff;
    }
    out
}

/// 这台 Mac 上启用了独立浏览器的账号：（工具、账号表的键、它的记录）
pub(super) fn dedicated() -> Vec<(&'static Tool, String, Option<Dict>)> {
    let views = all_team_browser_views();
    let mut out = Vec::new();
    for tool in tools().iter().filter(|_| !views.is_empty()) {
        let keys = load_quiet(&tool.table).and_then(|v| v.as_dict()).map(|d| d.keys()).unwrap_or_default();
        for key in keys {
            let email = parse_key(&key).1;
            if !email.is_empty() && matches!(slot_in(&views, tool, &email), Ok(Some(_))) {
                let rec = record_of(&dir_of(tool, &key));
                out.push((tool, key.to_string(), rec));
            }
        }
    }
    out
}

pub fn follow() -> Follow {
    follow_of(dedicated().into_iter().map(|(_, _, rec)| rec))
}

/// 停着的账号，给人看的：（工具的叫法、名字、哪一版）
pub fn list() -> Vec<(&'static str, String, String)> {
    dedicated().into_iter().filter_map(|(tool, key, rec)| Some((tool.label, name_of(&key), held(rec.as_ref())?))).collect()
}

/// 关自动更新时停在哪一版：上次打开它用的那一版（网站和用户熟悉的是它；后台可能刚换上了新的、它还没用过），没打开过的、那一版不在了的是现在这一版
fn stop_at(last: &str, now: &ActiveBrowser) -> String {
    let fits = !last.is_empty()
        && parse_version_key(last) <= parse_version_key(&now.version)
        && kernel::installed_at(&CCA_HOME, last).is_some();
    if fits {
        last.to_string()
    } else {
        now.version.clone()
    }
}

/// `py browser-kernel auto 账号 [on|off]`：这个账号的浏览器跟不跟着自动更新内核；不写 on、off 只看。stdout 一行：`on` 或者 `off`、下次打开用哪一版、
/// 这台 Mac 上现在的是哪一版
pub fn cmd(key: &str, to: &str) -> R<()> {
    let name = name_of(key);
    let setup = format!("{} browser setup {}", t().cmd, sh_quote(&name));
    match resolve_account_browser(t(), &parse_key(key).1) {
        Ok(Some(_)) => {}
        Ok(None) => {
            let why = format!(
                "{name} 用的是 Google Chrome，它由 Google 更新，cca 管不了。要用 CCA-Chromium，先给它启用独立浏览器：{setup}"
            );
            return refuse("browser_config_none", why);
        }
        Err((code, why)) => return refuse(code, why),
    }
    let Some(now) = kernel::detect_active_browser().filter(|b| b.kind == kernel::KernelKind::CcaChromium) else {
        return refuse("no_chrome", format!("这台 Mac 上还没有装 CCA-Chromium：{setup}"));
    };
    if !to.is_empty() {
        let _lock = Lock::acquire()?;
        let rec = ensure_record(key)?;
        match to {
            "on" => {
                rec.pop("kernel");
            }
            "off" if held(Some(&rec)).is_some() => {} // 已经停着：还是原来那一版
            "off" => set(&rec, &stop_at(&last_kernel_version(&path::join(&adir(key), "chrome")), &now)),
            x => return refuse("browser_usage", format!("只有 on（跟着自动更新）和 off（停在现在这一版），不认识 {x}")),
        }
        save_json(&path::join(&adir(key), RECORD), &V::Dict(rec), Some(0o600), false)?;
    }
    let rec = record_of(&adir(key));
    let ver = pinned(rec.as_ref()).map_or_else(|| now.version.clone(), |b| b.version);
    out!("{}\t{ver}\t{}", if held(rec.as_ref()).is_some() { "off" } else { "on" }, now.version);
    Ok(())
}

/// `_gui state` 账号的 `browser.kernel`（PROTOCOL 2.2）：下次打开用哪一版、跟不跟着自动更新、这台上更新的是哪一版（停在旧版的才有）
pub fn state_view(rec: Option<&Dict>, now: &ActiveBrowser) -> V {
    let off = held(rec);
    let ver = pinned(rec).map_or_else(|| now.version.clone(), |b| b.version);
    let newer = ver != now.version && parse_version_key(&now.version) > parse_version_key(&ver);
    V::Dict(dict! {
        "version" => ver.as_str(), "auto" => off.is_none(),
        "newer" => if newer { V::from(now.version.as_str()) } else { V::None },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rec(kernel: V) -> Dict {
        dict! { "id" => "0123456789abcdef", "kernel" => kernel }
    }

    fn active(version: &str) -> ActiveBrowser {
        ActiveBrowser {
            kind: kernel::KernelKind::CcaChromium,
            app_path: String::new(),
            binary_path: String::new(),
            exec_name: String::new(),
            version: version.into(),
            chromium_version: "159.0.8154.108".into(),
        }
    }

    #[test]
    fn only_an_explicit_off_holds_an_account() {
        assert_eq!(held(None), None);
        assert_eq!(held(Some(&Dict::new())), None);
        assert_eq!(held(Some(&rec(V::Dict(dict! { "auto" => true, "version" => "1" })))), None);
        assert_eq!(held(Some(&rec(V::Dict(dict! { "auto" => false })))), None, "没写停在哪一版的照常跟着更新");
        assert_eq!(held(Some(&rec(V::from("off")))), None);
        let off = rec(V::Dict(dict! { "auto" => false, "version" => "159.0.8154.108-cca.2" }));
        assert_eq!(held(Some(&off)).as_deref(), Some("159.0.8154.108-cca.2"));
        // 停着的那一版不在了：这次用现在的，从此停在它上
        assert!(settle(&off, &active("160.0.8200.10-cca.1")));
        assert_eq!(held(Some(&off)).as_deref(), Some("160.0.8200.10-cca.1"));
        assert!(!settle(&off, &active("160.0.8200.10-cca.1")));
        assert!(!settle(&rec(V::None), &active("160.0.8200.10-cca.1")), "跟着更新的不动");
    }

    #[test]
    fn new_kernels_wait_only_when_everyone_is_held() {
        let off = || Some(rec(V::Dict(dict! { "auto" => false, "version" => "1" })));
        assert_eq!(follow_of([]), Follow::Nobody);
        assert_eq!(follow_of([None]), Follow::Yes, "还没打开过的照常跟着");
        assert_eq!(follow_of([off(), off()]), Follow::AllOff);
        assert_eq!(follow_of([off(), Some(rec(V::None))]), Follow::Yes);
    }
}
