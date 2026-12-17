//! 官方版本列表：ChatGPT 的 Sparkle appcast（XML）、Claude 的 Squirrel 更新源（JSON）、Gemini 的 Omaha（JSON），和取它们的
//! `cu_metadata`。

use super::pyv::*;
use super::{
    cu, cu_download, cu_host, cu_post, cu_url, cu_url_v, cu_version_str, info_get, is, load_info, CU_CODEX, CU_FEED, CU_GEMINI,
    CU_MAX_PACKAGE, CU_NO_CHANNEL, CU_NS, CU_OMAHA, CU_RESTRICTED, CU_THROTTLED, CU_WITHHELD,
};
use crate::cmd::codex::json_loads_bytes;
use crate::dict;
use crate::py::base64::b64decode;
use crate::py::obj::{Dict, List, V};
use crate::py::plist::P;
use crate::py::rand::uuid4;
use crate::py::{json, path, text, xml, R};

/// 更新源的回答
#[derive(Debug)]
pub enum Answer {
    /// 有这一版：版本、构建号、系统要求、架构、下载地址、大小，和签名或校验值
    Release(Dict),
    /// 没有新版本
    Current,
    /// 这次没拿到，不算出错：那一行的 `status` 和 `message`，下一轮照常再查。有新版本、Omaha 给后台的检查限流（`noupdate` 带着
    /// `info`，比如 `bandwidth limit`）是 `available`、`CU_THROTTLED`；别的是 `unsupported`：用户在等时它也不给（`CU_WITHHELD`）、
    /// 这个地区不提供（`CU_RESTRICTED`）、读不到 App 的更新渠道（`CU_NO_CHANNEL`：不带渠道问，Omaha 把请求分进「No Update」
    /// 那一组，旧版本也说没有更新）
    Later(&'static str, &'static str),
}

/// 字节串里有没有这个词（不分 ASCII 的大小写）：`needle in data.upper()`
fn contains_upper(data: &[u8], needle: &[u8]) -> bool {
    data.windows(needle.len()).any(|w| w.eq_ignore_ascii_case(needle))
}

/// ChatGPT 的更新源（Sparkle 的 appcast）：适合这台 Mac 的完整安装包里构建号最大的那个，增量包不用
pub fn cu_parse_feed(data: &[u8], arch: &str, system: &str) -> R<Dict> {
    if data.len() > 2 * 1024 * 1024 || contains_upper(data, b"<!DOCTYPE") || contains_upper(data, b"<!ENTITY") {
        return cu_error("blocked", "官方版本列表格式不安全");
    }
    let Ok(tree) = xml::fromstring(data) else {
        return cu_error("error", "无法读取官方版本列表");
    };
    let root = tree.root();
    if root.tag() != "rss" {
        return cu_error("blocked", "官方版本列表格式无法识别");
    }
    let ns = |name: &str| format!("{CU_NS}{name}");
    let mut candidates: Vec<Dict> = Vec::new();
    for item in root.findall("channel").into_iter().flat_map(|channel| channel.findall("item")) {
        // item.findtext(…) or ''
        let field = |name: &str| item.findtext(&ns(name)).unwrap_or("").to_string();
        let (version, build, minimum, hardware) =
            (field("shortVersionString"), field("version"), field("minimumSystemVersion"), field("hardwareRequirements"));
        if hardware != arch || item.find(&ns("channel")).is_some() {
            continue;
        }
        if !digits_1_12(&build) || !dotted(&version, 1, 5) {
            continue;
        }
        if minimum.is_empty() || cu_version_str(&minimum)? > cu_version_str(system)? {
            continue;
        }
        let enclosures = item.findall("enclosure");
        if enclosures.len() != 1 {
            continue;
        }
        let enclosure = enclosures[0];
        if enclosure.get(&ns("deltaFrom")).is_some() {
            continue;
        }
        let url = cu_url(enclosure.get("url").unwrap_or(""), true)?;
        if !url.ends_with(&format!("/ChatGPT-darwin-{arch}-{version}.zip")) {
            return cu_error("blocked", "官方包地址和版本元数据不一致");
        }
        // int(enclosure.get('length', ''))：认不出、不在 (0, CU_MAX_PACKAGE] 里、签名解出来不是 64 个字节，都是「缺少有效长度或签名」
        let signature = enclosure.get(&ns("edSignature")).unwrap_or("");
        let length = PyInt::parse(enclosure.get("length").unwrap_or(""))
            .ok()
            .and_then(|n| n.to_i64())
            .filter(|n| 0 < *n && *n as u64 <= CU_MAX_PACKAGE);
        let (Some(length), Ok(64)) = (length, b64decode(signature, true).map(|raw| raw.len())) else {
            return cu_error("blocked", "官方包缺少有效长度或签名");
        };
        candidates.push(dict! {
            "version" => version, "build" => build, "minimum_system" => minimum, "arch" => arch, "url" => url, "length" => length, "signature" => signature,
        });
    }
    // max(candidates, key=lambda x: int(x['build']))：一样大的留前面那个
    let key = |c: &Dict| PyInt::parse(&c.at("build").py_str()).expect("构建号核对过是数字");
    let mut best: Option<Dict> = None;
    for c in candidates {
        if best.as_ref().is_none_or(|b| key(&c) > key(b)) {
            best = Some(c);
        }
    }
    match best {
        Some(best) => Ok(best),
        None => cu_error("unsupported", "官方列表没有适合此 Mac 的完整安装包"),
    }
}

/// Claude 的更新源（Squirrel 的 json 格式）：currentRelease 那一版的完整 zip，增量包不用
pub fn cu_parse_squirrel(data: &[u8], arch: &str) -> R<Dict> {
    if data.len() > 2 * 1024 * 1024 {
        return cu_error("blocked", "官方版本列表格式不安全");
    }
    let Some(doc) = json_loads_bytes(data) else {
        return cu_error("error", "无法读取官方版本列表");
    };
    let doc = doc.as_dict();
    let version = doc.as_ref().and_then(|d| d.get("currentRelease"));
    let releases = doc.as_ref().and_then(|d| d.get("releases"));
    let (Some(V::Str(version)), Some(V::List(releases))) = (&version, &releases) else {
        return cu_error("blocked", "官方版本列表格式无法识别");
    };
    if !dotted(version, 1, 5) {
        return cu_error("blocked", "官方版本列表格式无法识别");
    }
    let version_v = V::Str(version.clone());
    // rows = [r.get('updateTo') for r in releases if isinstance(r, dict) and r.get('version') == version]
    let rows: Vec<Option<V>> = releases
        .items()
        .iter()
        .filter_map(|r| r.as_dict())
        .filter(|r| r.get("version").is_some_and(|v| v.eq_py(&version_v)))
        .map(|r| r.get("updateTo"))
        .collect();
    let row = match rows.as_slice() {
        [Some(V::Dict(row))] if row.get("version").is_some_and(|v| v.eq_py(&version_v)) => row.clone(),
        _ => return cu_error("blocked", "官方版本列表格式无法识别"),
    };
    let (url, digest, size) = (row.get("url").unwrap_or_else(|| V::from("")), row.get("sha256"), row.get("size"));
    let url = cu_url_v(&url, true)?;
    if !url.contains(&format!("/releases/darwin/{arch}/{version}/")) {
        return cu_error("blocked", "官方包地址和版本元数据不一致");
    }
    // type(size) is int：布尔值不算
    let digest_ok =
        matches!(&digest, Some(V::Str(d)) if d.len() == 64 && d.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b)));
    let size_ok = matches!(&size, Some(V::Int(n)) if 0 < *n && *n as u64 <= CU_MAX_PACKAGE);
    if !digest_ok || !size_ok {
        return cu_error("blocked", "官方包缺少有效长度或校验值");
    }
    Ok(
        dict! { "version" => version_v.clone(), "build" => version_v, "minimum_system" => "", "arch" => arch, "url" => url, "length" => size, "sha256" => digest },
    )
}

/// Gemini 查更新的请求（Omaha 3.1）：只说是哪个 App、现在的版本和更新渠道（Info.plist 的 KSChannelID）、这台 Mac 的系统和架构。
/// 不带 Omaha 里标识这台设备、这个用户的字段（userid、cohort、安装日期、ping 这些）；只要完整的 CRX3（acceptformat），增量包不要。
/// 读不到像样的更新渠道时是 None：不带渠道问，Omaha 把请求分进「No Update」那一组，旧版本也说没有更新（2026-12-02 实测），
/// 照它说就成了「已是最新」，所以不问。asked：用户点了「立即检查」、正在等，照实说（`installsource`）；后台的检查不说，Omaha 会限流
/// （2026-12-17 实测，香港直连：后台的 21 次里 20 次是 `bandwidth limit`，用户在等的 20 次都给新版本）
pub fn cu_omaha_request(target: &Dict, arch: &str, system: &str, asked: bool) -> R<Option<String>> {
    let info = load_info(&path::join_all(&[&target.at("path").py_str(), "Contents", "Info.plist"]))?;
    let channel = match info_get(&info, "KSChannelID").and_then(P::as_str) {
        Some(c) if (1..=64).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b)) => c,
        _ => return Ok(None),
    };
    let app = dict! { "appid" => CU_GEMINI.bundle, "version" => target.at("version"), "ap" => channel };
    if asked {
        app.set("installsource", "ondemand");
    }
    app.set("updatecheck", Dict::new());
    let native = if arch == "x64" { "x86_64" } else { arch };
    let request = dict! {
        "protocol" => "3.1", "ismachine" => false, "acceptformat" => "crx3",
        "os" => dict! { "platform" => "Mac", "version" => system, "arch" => native },
        "arch" => arch, "app" => List::from_vec(vec![V::Dict(app)]),
    };
    Ok(Some(json::dumps(&V::Dict(dict! { "request" => request }), json::Fmt::new().compact())))
}

/// Gemini 的更新源（Omaha 3.1 的 JSON 回应，前面有一行防 JSON 劫持的 `)]}'`）：updatecheck 是 ok 时取 manifest 里唯一的那个
/// 完整安装包（CRX3）；noupdate 是没有新版本，带着 info 的是有新版本、这次不给（限流）。App 是 restricted 的是这个地区不提供
pub fn cu_parse_omaha(data: &[u8], arch: &str, asked: bool) -> R<Answer> {
    if data.len() > 2 * 1024 * 1024 {
        return cu_error("blocked", "官方版本列表格式不安全");
    }
    let body = data.strip_prefix(b")]}'".as_slice()).unwrap_or(data);
    let Some(doc) = json_loads_bytes(body) else {
        return cu_error("error", "无法读取官方版本列表");
    };
    let unknown = || cu_error("blocked", "官方版本列表格式无法识别");
    let dict_at = |d: &Dict, k: &str| match d.get(k) {
        Some(V::Dict(x)) => Some(x),
        _ => None,
    };
    let text_at = |d: &Dict, k: &str| match d.get(k) {
        Some(V::Str(s)) => Some(s.to_string()),
        _ => None,
    };
    let apps = match doc.as_dict().as_ref().and_then(|d| dict_at(d, "response")).and_then(|r| r.get("app")) {
        Some(V::List(apps)) => apps,
        _ => return unknown(),
    };
    let mine: Vec<Dict> = apps
        .items()
        .iter()
        .filter_map(|a| a.as_dict())
        .filter(|a| text_at(a, "appid").is_some_and(|id| id.eq_ignore_ascii_case(CU_GEMINI.bundle)))
        .collect();
    let [app] = mine.as_slice() else { return unknown() };
    match text_at(app, "status").as_deref() {
        Some("ok") => {}
        Some("restricted") => return Ok(Answer::Later("unsupported", CU_RESTRICTED)),
        Some(_) => return cu_error("error", "官方更新服务没有给出 Gemini 的更新信息，稍后会重新检查"),
        None => return unknown(),
    }
    let Some(check) = dict_at(app, "updatecheck") else { return unknown() };
    match text_at(&check, "status").as_deref() {
        Some("ok") => {}
        Some("noupdate") => {
            let held = matches!(check.get("info"), Some(V::Str(info)) if !info.is_empty());
            return Ok(match (held, asked) {
                (false, _) => Answer::Current,
                (true, false) => Answer::Later("available", CU_THROTTLED),
                (true, true) => Answer::Later("unsupported", CU_WITHHELD),
            });
        }
        Some("error-osnotsupported") => return cu_error("unsupported", "官方列表没有适合此 Mac 的完整安装包"),
        Some(_) => return cu_error("error", "官方更新服务返回了错误，稍后会重新检查"),
        None => return unknown(),
    }
    let manifest = dict_at(&check, "manifest");
    let version = manifest.as_ref().and_then(|m| text_at(m, "version")).filter(|v| dotted(v, 1, 5));
    let packages = match manifest.as_ref().and_then(|m| dict_at(m, "packages")).and_then(|p| p.get("package")) {
        Some(V::List(p)) => p.items(),
        _ => Vec::new(),
    };
    let (Some(version), [V::Dict(package)]) = (version, packages.as_slice()) else { return unknown() };
    let (name, digest, size) = (text_at(package, "name").unwrap_or_default(), package.get("hash_sha256"), package.get("size"));
    // type(size) is int：布尔值不算
    let digest_ok = matches!(&digest, Some(V::Str(d)) if hex64(d));
    let size_ok = matches!(&size, Some(V::Int(n)) if 0 < *n && *n as u64 <= CU_MAX_PACKAGE);
    if !digest_ok || !size_ok {
        return cu_error("blocked", "官方包缺少有效长度或校验值");
    }
    // 同一份包 Omaha 给好几个地址（http 的、别的域名的）：只用合规矩的 https 那个
    let codebases = match dict_at(&check, "urls").and_then(|u| u.get("url")) {
        Some(V::List(urls)) => urls.items(),
        _ => Vec::new(),
    };
    let url = codebases
        .iter()
        .filter_map(|u| u.as_dict())
        .filter_map(|u| text_at(&u, "codebase"))
        .filter(|base| base.ends_with('/') && !name.is_empty() && !name.contains('/'))
        .find_map(|base| cu_url(&format!("{base}{name}"), true).ok());
    let Some(url) = url else {
        return cu_error("blocked", "更新地址不符合官方来源规则");
    };
    if !url.ends_with(&format!("_{version}/{name}")) {
        return cu_error("blocked", "官方包地址和版本元数据不一致");
    }
    Ok(Answer::Release(dict! {
        "version" => version.as_str(), "build" => version.as_str(), "minimum_system" => "", "arch" => arch, "url" => url,
        "length" => size, "sha256" => digest,
    }))
}

/// 官方最新版本的元数据。asked：用户点了「立即检查」、正在等（只有 Gemini 的更新源分这个）
pub fn cu_metadata(target: &Dict, folder: &str, asked: bool) -> R<Answer> {
    let (arch, system) = cu_host()?;
    let feed = path::join(folder, "feed");
    if is(cu(), &CU_CODEX) {
        cu_download(CU_FEED, &feed, folder, false, None, &[])?;
        return Ok(Answer::Release(cu_parse_feed(&std::fs::read(&feed)?, &arch, &system)?));
    }
    if is(cu(), &CU_GEMINI) {
        let Some(body) = cu_omaha_request(target, &arch, &system, asked)? else {
            return Ok(Answer::Later("unsupported", CU_NO_CHANNEL));
        };
        let request = path::join(folder, "request.json");
        std::fs::write(&request, body)?;
        cu_post(CU_OMAHA, &request, &feed, folder)?;
        return cu_parse_omaha(&std::fs::read(&feed)?, &arch, asked);
    }
    // device_id 是必填的：每次现生成一个，不用也不存任何账号实例的标识（Claude 的 ant-did 在各账号的资料目录里）
    for a in [arch.as_str(), "universal"] {
        let query = format!("device_id={}&version={}&os_version={}", uuid4(), target.at("version").py_str(), system);
        let code = cu_download(
            &format!("https://api.anthropic.com/api/desktop/darwin/{a}/squirrel/update?{query}"),
            &feed,
            folder,
            false,
            None,
            &["204", "404"],
        )?;
        match code.as_deref() {
            Some("204") => return Ok(Answer::Current),
            None => return Ok(Answer::Release(cu_parse_squirrel(&std::fs::read(&feed)?, a)?)),
            Some(_) => {}
        }
    }
    cu_error("unsupported", "官方列表没有适合此 Mac 的完整安装包")
}

/// 官方的最新版本：纯文本（Claude Code 的发布通道）或 JSON（npm、Homebrew 的 version，GitHub 的 tag_name）
pub fn cu_cli_latest(data: &[u8]) -> R<String> {
    let decoded = String::from_utf8_lossy(data);
    let mut text = text::strip(&decoded).to_string();
    if text.starts_with('{') {
        let Ok(j) = crate::py::json::loads(&text) else {
            return cu_error("error", "官方版本信息无法识别");
        };
        // str(j.get('version') or j.get('tag_name') or '')
        text = match j.as_dict() {
            Some(j) => j
                .get("version")
                .filter(|v| v.truthy())
                .or_else(|| j.get("tag_name").filter(|v| v.truthy()))
                .map_or(String::new(), |v| v.py_str()),
            None => String::new(),
        };
    }
    // (?:rust-v|v)?(\d+\.\d+\.\d+)
    let number = text.strip_prefix("rust-v").or_else(|| text.strip_prefix('v')).unwrap_or(&text);
    for candidate in [number, text.as_str()] {
        if dotted(candidate, 2, 2) {
            return Ok(candidate.to_string());
        }
    }
    cu_error("error", "官方版本信息无法识别")
}
