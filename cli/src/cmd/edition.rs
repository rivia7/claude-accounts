//! 私有版（docs/dev/release.md「私有版」）：私有仓库（bash 的 PRIVATE_REPO）的发布要 GitHub 的令牌才拿得到。private-token、private-release。
//!
//! 版本号多一段编号的是私有版（3.8.13.1：公开版 3.8.13 加上不公开的改动；先后见 gui.rs 的 ver_key），从私有仓库更新；公开版从公开仓库更新。
//! 令牌存在钥匙串里（服务名 cca-update-token、账户名 github.com；没有钥匙串的系统存成 ~/.cca/secrets/cca-update-token，见 secrets.rs 的
//! ks_*），访问 GitHub 时经 curl 的 stdin（`-K -` 读的配置里的 header）交给它，不进命令行和环境变量；只发给 api.github.com（下载发布的
//! 文件时 GitHub 跳转到存文件的地方，curl 不把 Authorization 带到别的主机）。
//!
//! ~/.cca/update/private.json 记着令牌的掩码和存进去的时候（不是秘密：_gui state 的 config.private_token 照它说，不读钥匙串）；
//! ~/.cca/update/token_bad 在时是 GitHub 不认这个令牌了（bash 的 update_hook 照它一天提醒一次，手机上那台电脑的 update_token）。
//!
//! 退出码（bash 的 priv_why 照它说原因）：0 成了；1 连不上 GitHub（网络、超时、5xx）；2 私有仓库里没有（这个版本、这个文件、正式版）；
//! 3 还没有令牌；4 读不了 / 存不进钥匙串；5 GitHub 不认这个令牌（401、403，或者看不到这个仓库：404）；6 不像 GitHub 的令牌（只有 set）

use super::gui::{is_private_ver, ver_key};
use super::secrets::{ks_del, ks_read, ks_write};
use super::{arg, arity, Cmd};
use crate::core::base::{CCA_HOME, RO};
use crate::py::fs::{load_quiet, makedirs, save_json};
use crate::py::io;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::proc::{getenv, Cmd as Proc, Out};
use crate::py::time::time;
use crate::py::{exit, signal, Fail, R};
use crate::{dict, out, out_raw, re};

/// 这个模块的子命令
pub const CMDS: &[Cmd] = &[Cmd::all("private-token", cmd_private_token), Cmd::all("private-release", cmd_private_release)];

/// 钥匙串里的服务名、账户名
const TOKEN_SVC: &str = "cca-update-token";
const TOKEN_ACCT: &str = "github.com";

const NET: i32 = 1;
const MISSING: i32 = 2;
const NO_TOKEN: i32 = 3;
const KEYSTORE: i32 = 4;
const REJECTED: i32 = 5;
const BAD_FORMAT: i32 = 6;

/// ~/.cca/update 下的文件
fn upd_file(name: &str) -> String {
    path::join_all(&[&CCA_HOME, "update", name])
}

/// GitHub 的令牌的样子：细粒度的（github_pat_…）、经典的（ghp_…）、gh 命令行登录的（gho_…）这几种前缀，后面只有字母、数字、下划线
/// （写进 curl 的配置不用转义，也带不进换行）
pub fn token_ok(t: &str) -> bool {
    re!(r"(?:github_pat_|gh[opsu]_)[A-Za-z0-9_]{20,250}").fullmatch(t).is_some()
}

/// 令牌的掩码：前缀 + … + 最后 4 个（github_pat_…wxyz）
fn token_hint(t: &str) -> String {
    let prefix = if t.starts_with("github_pat_") { "github_pat_" } else { &t[..4] };
    format!("{prefix}…{}", &t[t.len() - 4..])
}

/// 仓库写成 owner/名字
fn repo_ok(repo: &str) -> bool {
    re!(r"[A-Za-z0-9][A-Za-z0-9-]{0,38}/[A-Za-z0-9_-][A-Za-z0-9_.-]{0,99}").fullmatch(repo).is_some()
}

/// 存着的令牌：(退出码, 令牌)：0 有；NO_TOKEN 没有；KEYSTORE 读不了（钥匙串锁着、超时）
fn stored() -> (i32, String) {
    let (rc, t) = ks_read(TOKEN_SVC, TOKEN_ACCT);
    match rc {
        0 if token_ok(&t) => (0, t),
        0 | 44 => (NO_TOKEN, String::new()),
        _ => (KEYSTORE, String::new()),
    }
}

/// _gui state 的 config.private_token（PROTOCOL 2.2）：存着私有仓库的 GitHub 令牌没有（saved）、它的掩码（hint）、什么时候存的
/// （saved_epoch）、GitHub 不认它了（bad）。只看 private.json 和 token_bad，不读钥匙串
pub fn token_view() -> Dict {
    let d = load_quiet(&upd_file("private.json")).and_then(|v| v.as_dict());
    let hint = d.as_ref().and_then(|d| d.str("hint")).map_or(V::None, |h| V::from(h.as_ref()));
    let at = d.as_ref().and_then(|d| d.get("saved_epoch")).filter(|v| matches!(v, V::Int(_) | V::Float(_))).unwrap_or(V::None);
    dict! { "saved" => d.is_some(), "hint" => hint, "saved_epoch" => at, "bad" => path::exists(&upd_file("token_bad")) }
}

/// GitHub 认不认存着的令牌：不认时留下 token_bad（第一次的时候），认了删掉它和 bash 记着的「提醒过」。只读的时候不写
fn note(rc: i32) {
    if *RO {
        return;
    }
    let bad = upd_file("token_bad");
    match rc {
        0 => {
            for f in [bad, upd_file("token_said")] {
                let _ = std::fs::remove_file(f);
            }
        }
        REJECTED if !path::exists(&bad) => {
            let _ = makedirs(&upd_file("")).and_then(|()| Ok(std::fs::write(&bad, format!("{}\n", time() as i64))?));
        }
        _ => {}
    }
}

/// 状态码 → 退出码：200 是 0；401、403（令牌不对、过期了、权限不够）、404（看不到这个仓库）算 GitHub 不认；连不上、别的算网络
fn verdict(code: i64) -> i32 {
    match code {
        200 => 0,
        401 | 403 | 404 => REJECTED,
        _ => NET,
    }
}

/// 带着令牌 GET api.github.com 上的 api_path：(HTTP 状态码, 内容)，连不上、超时是 (0, 空)；连不上、5xx 时再试两次（中间等
/// CCA_RETRY_WAIT 秒，默认 2，和 bash 的 retry3 一样）。file：内容写进这个文件（下载发布的文件：要的是文件本身，跟着跳转）
fn api_get(token: &str, api_path: &str, file: Option<&str>) -> R<(i64, Vec<u8>)> {
    let wait = getenv("CCA_RETRY_WAIT").and_then(|w| w.parse::<f64>().ok()).unwrap_or(2.0).clamp(0.0, 60.0);
    let mut last = (0, Vec::new());
    for attempt in 0..3 {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_secs_f64(wait));
        }
        last = api_once(token, api_path, file)?;
        if (1..500).contains(&last.0) {
            break;
        }
    }
    Ok(last)
}

fn api_once(token: &str, api_path: &str, file: Option<&str>) -> R<(i64, Vec<u8>)> {
    let (accept, max) = match file {
        Some(_) => ("Accept: application/octet-stream", 300),
        None => ("Accept: application/vnd.github+json", 30),
    };
    let mut args: Vec<String> =
        ["curl", "-q", "-sS", "-K", "-", "--proto", "=https", "--proto-redir", "=https", "-L", "--max-redirs", "5"]
            .map(String::from)
            .to_vec();
    args.extend(
        ["--connect-timeout", "15", "-m", &max.to_string(), "-H", accept, "-H", "X-GitHub-Api-Version: 2022-11-28"]
            .map(String::from),
    );
    if let Some(f) = file {
        args.extend(["-o".to_string(), f.to_string()]);
    }
    args.extend(["-w".to_string(), "\n%{http_code}".to_string(), format!("https://api.github.com/{api_path}")]);
    // 令牌只在 curl 的 stdin 里（-K - 读的配置），命令行、环境变量里都没有
    let cfg = format!("header = \"Authorization: Bearer {token}\"\n");
    let sent = Proc::new(args).stdout(Out::Capture).stderr(Out::Null).input(cfg.into_bytes()).timeout((max + 10) as f64).run();
    signal::check()?;
    let Ok(r) = sent else { return Ok((0, Vec::new())) };
    let raw = r.stdout;
    let cut = raw.iter().rposition(|&b| b == b'\n');
    let (body, code) = match cut {
        Some(i) => (raw[..i].to_vec(), &raw[i + 1..]),
        None => (Vec::new(), &raw[..]),
    };
    let code = std::str::from_utf8(code).ok().and_then(|c| c.trim().parse::<i64>().ok()).unwrap_or(0);
    Ok(if r.rc != 0 { (0, Vec::new()) } else { (code, body) })
}

/// 发布列表（api.github.com 的 JSON）里的发布
fn releases_of(body: &[u8]) -> Vec<Dict> {
    let text = String::from_utf8_lossy(body);
    json::loads(&text)
        .ok()
        .and_then(|v| v.as_list())
        .map(|l| l.items())
        .unwrap_or_default()
        .iter()
        .filter_map(|x| x.as_dict())
        .collect()
}

/// 发布的 tag 去掉开头的 v
fn tag_version(r: &Dict) -> String {
    let tag = r.str("tag_name").map(|t| t.to_string()).unwrap_or_default();
    tag.strip_prefix(['v', 'V']).unwrap_or(&tag).to_string()
}

/// 列表里最新的私有版正式版（不算草稿、测试版、认不出的 tag）
fn latest_of(rels: &[Dict]) -> Option<String> {
    rels.iter()
        .filter(|r| !r.truthy("draft") && !r.truthy("prerelease"))
        .map(tag_version)
        .filter(|v| is_private_ver(v) && !v.contains("-beta."))
        .reduce(|best, v| if ver_key(&v) > ver_key(&best) { v } else { best })
}

/// 发布里这个名字的文件的编号
fn asset_id(rel: &Dict, name: &str) -> Option<i64> {
    rel.list("assets")?
        .items()
        .iter()
        .filter_map(|a| a.as_dict())
        .find(|a| a.str("name").as_deref() == Some(name))?
        .get("id")?
        .as_int()
}

/// cca private-token set 仓库 | forget | status：私有仓库的 GitHub 令牌。set：令牌从 stdin 读，先拿它要一次私有仓库的发布列表，GitHub 认
/// 才存进钥匙串（cca update private 问的那一个）；forget：删掉（cca update public --forget、卸载）；status：存着时打出掩码，没有退出码 3
pub fn cmd_private_token(args: &[String]) -> R<()> {
    arity("cmd_private_token", args, 1, 2)?;
    match args[0].as_str() {
        "set" => {
            let repo = arg(args, 1, "");
            if !repo_ok(repo) {
                return Err(Fail::Die(format!("仓库写成 owner/名字：{repo}")));
            }
            let t = io::read_stdin_text().trim().to_string();
            if !token_ok(&t) {
                return exit(BAD_FORMAT);
            }
            let (code, _) = api_get(&t, &format!("repos/{repo}/releases?per_page=1"), None)?;
            let rc = verdict(code);
            if rc != 0 {
                return exit(rc);
            }
            if !ks_write(TOKEN_SVC, TOKEN_ACCT, &t)? {
                return exit(KEYSTORE);
            }
            let rec = dict! { "v" => 1, "hint" => token_hint(&t), "saved_epoch" => time() };
            makedirs(&upd_file(""))?;
            save_json(&upd_file("private.json"), &V::Dict(rec), Some(0o600), true)?;
            note(0);
            Ok(())
        }
        "forget" => {
            ks_del(TOKEN_SVC, None)?;
            for f in ["private.json", "token_bad", "token_said"] {
                let _ = std::fs::remove_file(upd_file(f));
            }
            Ok(())
        }
        "status" => match token_view().str("hint") {
            Some(h) => {
                out!("{h}");
                Ok(())
            }
            None => exit(NO_TOKEN),
        },
        other => Err(Fail::Die(format!("用法: private-token set 仓库 | forget | status（不认识 {other}）"))),
    }
}

/// cca private-release 仓库 list | latest | get 版本 目录 文件名…：带着存着的令牌访问私有仓库的发布。list：最近的 30 个（JSON 原样，
/// 交给 update-check）；latest：最新的私有版正式版的版本号；get：这个版本的这几个文件下载进目录（cca、cca.sig；界面 App 的
/// cca-app.zip、cca-app.zip.sig），没下载全的删掉。GitHub 认不认这个令牌记下来（note）
pub fn cmd_private_release(args: &[String]) -> R<()> {
    arity("cmd_private_release", args, 2, 16)?;
    let (repo, what) = (args[0].as_str(), args[1].as_str());
    if !repo_ok(repo) {
        return Err(Fail::Die(format!("仓库写成 owner/名字：{repo}")));
    }
    let (rc, token) = stored();
    if rc != 0 {
        return exit(rc);
    }
    match what {
        "list" | "latest" => {
            arity("cmd_private_release", args, 2, 2)?;
            let (code, body) = api_get(&token, &format!("repos/{repo}/releases?per_page=30"), None)?;
            let rc = verdict(code);
            note(rc);
            if rc != 0 {
                return exit(rc);
            }
            if what == "list" {
                out_raw!("{}", String::from_utf8_lossy(&body));
                return Ok(());
            }
            match latest_of(&releases_of(&body)) {
                Some(v) => {
                    out!("{v}");
                    Ok(())
                }
                None => exit(MISSING),
            }
        }
        "get" => {
            let (v, dir, names) = (arg(args, 2, ""), arg(args, 3, ""), args.get(4..).unwrap_or_default());
            let name_ok = |n: &String| re!(r"[A-Za-z0-9][A-Za-z0-9._-]*").fullmatch(n).is_some();
            if names.is_empty() || !names.iter().all(name_ok) || !path::isdir(dir) {
                return Err(Fail::Die("用法: private-release 仓库 get 版本 目录 文件名…".into()));
            }
            if !is_private_ver(v) {
                return exit(MISSING);
            }
            let (code, body) = api_get(&token, &format!("repos/{repo}/releases/tags/v{v}"), None)?;
            if code == 404 {
                // 没有这个版本，还是看不到这个仓库：问一下仓库
                let (code, _) = api_get(&token, &format!("repos/{repo}"), None)?;
                let rc = if code == 200 { MISSING } else { verdict(code) };
                note(if rc == MISSING { 0 } else { rc });
                return exit(rc);
            }
            let rc = verdict(code);
            note(rc);
            if rc != 0 {
                return exit(rc);
            }
            let rel = json::loads(&String::from_utf8_lossy(&body)).ok().and_then(|r| r.as_dict()).unwrap_or_default();
            let Some(ids) = names.iter().map(|n| asset_id(&rel, n)).collect::<Option<Vec<i64>>>() else {
                return exit(MISSING);
            };
            for (n, id) in names.iter().zip(ids) {
                let f = path::join(dir, n);
                let (code, _) = api_get(&token, &format!("repos/{repo}/releases/assets/{id}"), Some(&f))?;
                if code != 200 {
                    for n in names {
                        let _ = std::fs::remove_file(path::join(dir, n));
                    }
                    return exit(if code == 404 { MISSING } else { verdict(code) });
                }
            }
            Ok(())
        }
        other => Err(Fail::Die(format!("用法: private-release 仓库 list | latest | get 版本 目录 文件名…（不认识 {other}）"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_look_like_github_ones() {
        let fine = format!("github_pat_11ABCDEFG0{}", "x".repeat(70));
        assert!(
            token_ok(&fine) && token_ok("ghp_0123456789abcdefghijABCDEFGHIJ012345") && token_ok("gho_0123456789abcdefghij0123")
        );
        // 别的样子不认：前缀不对、太短、带着空格、引号、换行（会混进 curl 的配置）
        for t in [
            "",
            "ghp_short",
            "sk-ant-0123456789abcdefghij0123456789",
            "ghx_0123456789abcdefghij0123",
            "ghp_0123456789abcdefghij 0123",
        ] {
            assert!(!token_ok(t), "{t}");
        }
        assert!(!token_ok("ghp_0123456789abcdefghij0123\"") && !token_ok("ghp_0123456789abcdefghij0123\n"));
        assert_eq!(token_hint(&fine), "github_pat_…xxxx");
        assert_eq!(token_hint("ghp_0123456789abcdefghijABCDEFGHIJ012345"), "ghp_…2345");
    }

    #[test]
    fn latest_is_the_newest_private_stable_release() {
        let rel = |tag: &str, pre: bool, draft: bool| V::Dict(dict! { "tag_name" => tag, "prerelease" => pre, "draft" => draft });
        let list = V::from(vec![
            rel("v3.8.13.1", false, false),
            rel("v3.8.13.2", false, false),
            rel("v3.8.14-beta.1.1", true, false), // 测试版不算
            rel("v3.8.13.3", false, true),        // 草稿不算
            rel("v3.8.14", false, false),         // 公开版的 tag（不该出现在私有仓库的发布里）不算
            rel("坏的", false, false),
        ]);
        let body = json::dumps(&list, json::LINE).into_bytes();
        assert_eq!(latest_of(&releases_of(&body)).as_deref(), Some("3.8.13.2"));
        assert_eq!(latest_of(&releases_of(b"{\"message\":\"Not Found\"}")), None);
    }

    #[test]
    fn assets_are_found_by_name() {
        let a = |name: &str, id: i64| V::Dict(dict! { "name" => name, "id" => id });
        let rel = dict! { "tag_name" => "v3.8.13.1", "assets" => V::from(vec![a("cca", 11), a("cca.sig", 12)]) };
        assert_eq!((asset_id(&rel, "cca"), asset_id(&rel, "cca.sig"), asset_id(&rel, "cca-app.zip")), (Some(11), Some(12), None));
        assert_eq!(tag_version(&rel), "3.8.13.1");
    }

    #[test]
    fn status_codes() {
        assert_eq!([200, 401, 403, 404, 0, 500, 502, 422].map(verdict), [0, REJECTED, REJECTED, REJECTED, NET, NET, NET, NET]);
        assert!(repo_ok("rivia7/cca") && !repo_ok("rivia7") && !repo_ok("a/b/c") && !repo_ok("../x"));
    }
}
