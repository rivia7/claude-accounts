//! TestFlight：iOS App 传上去以后 App Store Connect 里的那几步，经它的 API 做（docs/dev/ios.md「TestFlight」）。维护者发布时在自己的
//! Mac 上运行（.claude/skills/release/SKILL.md）；和 pack 一样不是这台机器上 cca 的一部分：main 一开头就分出去，不认当前是哪种工具、
//! 不读 HOME 下 cca 的文件。
//!
//! ```text
//! cca-core testflight-key --env .env --out 目录
//! cca-core testflight-status --env .env [--bundle 套装ID] [--limit N]
//! cca-core testflight-finish --env .env --build 构建号 [--notes ios/App/Model/WhatsNew.swift] [--bundle 套装ID] [--wait 秒] [--every 秒]
//! ```
//!
//! 测试另有 `--api 网址`（默认 https://api.appstoreconnect.apple.com）、`--ca 文件`（交给 curl 的 --cacert）。
//!
//! - API 密钥（App Store Connect 的「用户和访问 → 集成 → App Store Connect API」里的团队密钥）在主检出的 .env 里（不进 git、权限 600，
//!   别人读得到就不用）：`ASC_KEY_ID`（10 个大写字母、数字）、`ASC_ISSUER_ID`（UUID）、`ASC_KEY_P8`（下载的 AuthKey_<编号>.p8 的
//!   内容：原样几行包在双引号里，或者写成一行、换行写成 \n，或者只写中间那段 base64）。只读这三项（[`dotenv`]），不执行这个文件；
//!   私钥不进命令行、环境变量，不打印
//! - 请求经 curl：Authorization 和要发的内容写在它从 stdin 读的配置里（`-K -`），命令行里没有令牌。令牌是 ES256 的 JWT（头
//!   `{"alg":"ES256","kid":编号,"typ":"JWT"}`、内容 `{"iss":Issuer ID,"iat":…,"exp":…,"aud":"appstoreconnect-v1"}`），苹果要 20 分钟
//!   以内过期：每个请求现签一个（等处理完要等半个小时）
//! - testflight-key：查过以后写进目录（建成 700）：`AuthKey.p8`、`key-id`、`issuer-id`（都是 600）。ios/testflight.sh --asc 目录 把它们交给
//!   xcodebuild（`-authenticationKeyPath` 那三个参数）：签名、上传用 API 密钥，不靠 Xcode 里登录着的账号
//! - testflight-status：只读、只发 GET：App、最近几个构建（处理到哪、内部和外部测试的状态、出口合规、测试内容）、加密说明、测试组
//!   （外部的写出公开链接）
//! - testflight-finish：等这个构建处理完（还没出现、PROCESSING 的接着等；FAILED、INVALID 停下）；「测试内容」（What to Test）写成
//!   iOS App 最新的那条「更新了什么」（[`release_note`]：标题，空一行，一点一行；写在 App 的主语言下；有 App Store Connect 不收的字
//!   （[`asc_rejects`]）、太长的一开始就停）；回答出口合规（[`compliance`]）；
//!   不自动拿新构建的内部测试组把它加进去；内部测试的状态是 READY_FOR_BETA_TESTING / IN_BETA_TESTING 才说可以装了。外部测试组
//!   （公开链接进来的测试者在里面；2026-12-03 维护者要的）：交苹果的 Beta 审核（构建的外部测试的状态是 READY_FOR_BETA_SUBMISSION 时；
//!   先交再加进组），把构建加进去，审核最多等 SETTLE：过了说外部测试组也可以装了，还在审说等审核（退出码还是 0：内部已经能装了，
//!   过一会儿再跑同一条命令看），没过、交不了（外部测试的信息没填）退出码 1。没有外部测试组的不交审核。做过的再跑一遍不重复做
//!
//! 出口合规照维护者定的答（2026-12-03）：「代替在 Apple 操作系统中使用或访问加密，或与这些操作同时使用的标准加密算法」、不在法国
//! 分发（App 自己拿标准算法做了端到端加密）。App Store Connect 把网页上这样答的记成 usesNonExemptEncryption false（只用标准算法、
//! 不在法国的不用交加密的文件），不连加密说明：2026-12-03 实测，网页上答过的 17 个构建都是这样。没答的构建照它答（PATCH 构建的
//! usesNonExemptEncryption）；最近答过的构建答的是 true（以后用了别的加密、改成在法国分发，网页上重新答过）就停下来，不照旧的答；
//! 传上来时就答了的（Info.plist 里的 ITSAppUsesNonExemptEncryption）不动，和定下来的不一样时说一句。不建加密说明，不改别的构建。
//!
//! 退出码：0 成了；1 出错（说清楚是哪一步、苹果回的什么）；2 等到 --wait 还没处理完（过一会儿再跑同一条命令）

use super::Cmd;
use crate::py::base64::{b64decode, b64encode};
use crate::py::fail::os_error_text;
use crate::py::fs::{chmod, makedirs_mode};
use crate::py::json::{self, Fmt};
use crate::py::obj::{Dict, V};
use crate::py::proc::{getenv, Cmd as Proc, Out};
use crate::py::time::time;
use crate::py::url::quote;
use crate::py::{die, exit, io, path, signal, R};
use crate::server::gateway::apns::TOPIC;
use crate::server::jwt;
use crate::{dict, err, list, out, re};
use ring::rand::SystemRandom;
use ring::signature::EcdsaKeyPair;
use std::collections::HashMap;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};

/// 这个模块的子命令
pub const CMDS: &[Cmd] = &[
    Cmd::all("testflight-key", cmd_testflight_key),
    Cmd::all("testflight-status", cmd_testflight_status),
    Cmd::all("testflight-finish", cmd_testflight_finish),
];

/// App Store Connect 的 API
const API: &str = "https://api.appstoreconnect.apple.com";
/// 定下来的出口合规在 App Store Connect 里记成的样子（usesNonExemptEncryption；见开头的说明）
const DECIDED_NONEXEMPT: bool = false;
/// 说给人听的定下来的答法
const DECIDED_TEXT: &str = "「代替在 Apple 操作系统中使用或访问加密，或与这些操作同时使用的标准加密算法」，不在法国分发";
/// 「测试内容」最多多少个字（苹果的上限）
const WHATS_NEW_MAX: usize = 4000;
/// 答完出口合规、加进测试组以后，至少再等多久它变成可以测（秒；--wait 比它短的照 --wait）
const SETTLE: f64 = 180.0;
/// 退出码：等到 --wait 还没处理完
const STILL_PROCESSING: i32 = 2;
/// 一次取几个构建来找答过出口合规的那个
const LOOK_BACK: usize = 50;
/// 构建连带取的几样
const BUILD_INCLUDE: &str = "buildBetaDetail,appEncryptionDeclaration,betaGroups,betaBuildLocalizations,preReleaseVersion";
/// 没有密钥时说去哪建
const KEY_HELP: &str =
    "App Store Connect 的「用户和访问 → 集成 → App Store Connect API」里建团队密钥，写法见 docs/dev/ios.md「TestFlight」";

const USAGE_KEY: &str = "用法：cca-core testflight-key --env .env --out 目录";
const USAGE_STATUS: &str = "用法：cca-core testflight-status --env .env [--bundle 套装ID] [--limit N]";
const USAGE_FINISH: &str = "用法：cca-core testflight-finish --env .env --build 构建号 [--notes ios/App/Model/WhatsNew.swift] [--bundle 套装ID] [--wait 秒] [--every 秒]";

/// 一句进度：写到 stderr，马上看得到
fn say(msg: impl AsRef<str>) {
    err!("{}", msg.as_ref());
    io::flush_err();
}

// ---- 命令行 ----

/// `--名字 值` 一对一对的：names 是这条命令认的（不带 --；测试用的 api、ca 都认）
fn options(args: &[String], names: &[&str], usage: &str) -> R<HashMap<String, String>> {
    let mut out = HashMap::new();
    let mut it = args.iter();
    while let Some(a) = it.next() {
        let name = a.strip_prefix("--").filter(|n| names.contains(n) || ["api", "ca"].contains(n));
        match (name, it.next()) {
            (Some(n), Some(v)) => {
                out.insert(n.to_string(), v.clone());
            }
            _ => return die(format!("{usage}（看不懂 {a}）")),
        }
    }
    if !out.contains_key("env") {
        return die(format!("{usage}（要 --env：API 密钥在哪个 .env 里）"));
    }
    Ok(out)
}

/// 选项里的一个数（秒、个数），没写是 default
fn number(o: &HashMap<String, String>, k: &str, default: f64, usage: &str) -> R<f64> {
    match o.get(k) {
        None => Ok(default),
        Some(v) => match v.parse::<f64>() {
            Ok(x) if x.is_finite() && x >= 0.0 => Ok(x),
            _ => die(format!("{usage}（--{k} 要一个不小于 0 的数）")),
        },
    }
}

// ---- .env 里的 API 密钥 ----

/// .env 的写法（docker compose、python-dotenv 都认的那些里的一小部分）：`键=值` 一行一项，前面可以有 `export `，别的行（注释、空行）
/// 不算；值外面有双引号的认 \n \t \r \" \\ 这几个转义、可以跨几行（到下一个没转义的双引号），单引号的原样、也可以跨行，没有引号的到
/// 行尾（去掉两头的空白和 ` #` 后面的注释）。引号没有配上的那一项值是 None，接着从下一行读（它后面的几项照样认得出）
fn dotenv(text: &str) -> Vec<(String, Option<String>)> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < text.len() {
        let end = text[i..].find('\n').map_or(text.len(), |n| i + n);
        let line = &text[i..end];
        let mut next = end + 1;
        if let Some(eq) = line.find('=') {
            let key = line[..eq].trim();
            let key = key.strip_prefix("export").filter(|k| k.starts_with([' ', '\t'])).map_or(key, str::trim);
            if re!(r"[A-Za-z_][A-Za-z0-9_]*").fullmatch(key).is_some() {
                let raw = text[i + eq + 1..end].trim_start();
                let at = end - raw.len();
                let value = match raw.chars().next() {
                    Some(q @ ('"' | '\'')) => match quoted(text, at + 1, q) {
                        Some((v, stop)) => {
                            next = text[stop..].find('\n').map_or(text.len(), |n| stop + n) + 1;
                            Some(v)
                        }
                        None => None,
                    },
                    _ => {
                        let v = raw.trim_end();
                        Some(v.find(" #").or_else(|| v.find("\t#")).map_or(v, |n| v[..n].trim_end()).to_string())
                    }
                };
                out.push((key.to_string(), value));
            }
        }
        i = next;
    }
    out
}

/// 从 text[start..] 读到没转义的 q：(值, q 后面的位置)；没有配上的 q 是 None。双引号认 \n \t \r \" \\（别的 \x 原样留着），单引号原样
fn quoted(text: &str, start: usize, q: char) -> Option<(String, usize)> {
    let mut out = String::new();
    let mut chars = text[start..].char_indices();
    while let Some((k, c)) = chars.next() {
        if c == q {
            return Some((out, start + k + 1));
        }
        if c == '\\' && q == '"' {
            match chars.next()?.1 {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                e @ ('"' | '\\') => out.push(e),
                e => {
                    out.push('\\');
                    out.push(e);
                }
            }
            continue;
        }
        out.push(c);
    }
    None
}

/// .env 里的 API 密钥
struct Key {
    id: String,
    issuer: String,
    /// .p8 里那段解出来的 DER（PKCS#8 的 P-256 私钥）
    der: Vec<u8>,
}

/// ASC_KEY_P8 的值 → DER：去掉 BEGIN / END 两行、空白和写成 \n 的换行，剩下的是 base64；解出来要是 P-256 的 PKCS#8 私钥。出错的说明里
/// 不带内容
fn p8_of(value: &str) -> Result<Vec<u8>, String> {
    let mut s = value.replace("\\n", "\n");
    for marker in ["-----BEGIN PRIVATE KEY-----", "-----END PRIVATE KEY-----"] {
        s = s.replace(marker, "");
    }
    if s.contains("-----") {
        return Err("ASC_KEY_P8 不是 .p8 的内容（要的是 -----BEGIN PRIVATE KEY----- 开头的那种）".into());
    }
    let body: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    let der = b64decode(&body, true)
        .map_err(|_| "ASC_KEY_P8 解不开：要写下载的 AuthKey_编号.p8 文件的内容（不是它的路径）".to_string())?;
    jwt::p8_der(&der).map_err(|e| format!("ASC_KEY_P8：{e}"))?;
    Ok(der)
}

/// 读 .env 里的三项、查过。.env 别人也读得到的不用（里面有私钥）
fn key_of(env: &str) -> R<Key> {
    let mode = match std::fs::metadata(env) {
        Ok(m) => m.permissions().mode() & 0o777,
        Err(e) => return die(format!("读不了 {env}（{}）", os_error_text(&e))),
    };
    if mode & 0o077 != 0 {
        return die(format!("{env} 别的用户也读得到（权限 {mode:o}）：里面有私钥，先 chmod 600 {env}"));
    }
    let text = std::fs::read_to_string(env).or_else(|e| die(format!("读不了 {env}（{}）", os_error_text(&e))))?;
    let vals = dotenv(&text);
    let get = |k: &str| -> R<String> {
        match vals.iter().rev().find(|(n, _)| n == k) {
            Some((_, Some(v))) if !v.trim().is_empty() => Ok(v.trim().to_string()),
            Some((_, Some(_))) => die(format!("{env} 里的 {k} 是空的")),
            Some((_, None)) => die(format!("{env} 里 {k} 的引号没有配上")),
            None => die(format!("{env} 里没有 {k}（{KEY_HELP}）")),
        }
    };
    let id = get("ASC_KEY_ID")?;
    if re!(r"[A-Z0-9]{10}").fullmatch(&id).is_none() {
        return die("ASC_KEY_ID 不像 API 密钥的编号（10 个大写字母、数字）");
    }
    let issuer = get("ASC_ISSUER_ID")?;
    if re!(r"(?i)[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}").fullmatch(&issuer).is_none() {
        return die("ASC_ISSUER_ID 不像 Issuer ID（UUID：8-4-4-4-12 个十六进制数字）");
    }
    let der = p8_of(&get("ASC_KEY_P8")?).or_else(die)?;
    Ok(Key { id, issuer, der })
}

/// DER 写回 .p8 的样子（一行 64 个字符）
fn pem_of(der: &[u8]) -> String {
    let b64 = b64encode(der);
    let lines: Vec<&str> = b64.as_bytes().chunks(64).filter_map(|c| std::str::from_utf8(c).ok()).collect();
    format!("-----BEGIN PRIVATE KEY-----\n{}\n-----END PRIVATE KEY-----\n", lines.join("\n"))
}

/// 只有自己能读写的文件：建的时候就是 600，先写旁边的临时文件再改名换上
fn write_private(p: &str, data: &[u8]) -> R<()> {
    let tmp = format!("{p}.cca-{}.tmp", std::process::id());
    let _ = std::fs::remove_file(&tmp);
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp)?;
    f.write_all(data)?;
    drop(f);
    std::fs::rename(&tmp, p)?;
    Ok(())
}

/// testflight-key：.env 里的 API 密钥查过以后写进目录（给 ios/testflight.sh --asc），打出目录的绝对路径
pub fn cmd_testflight_key(args: &[String]) -> R<()> {
    let o = options(args, &["env", "out"], USAGE_KEY)?;
    let (Some(env), Some(dir)) = (o.get("env"), o.get("out")) else {
        return die(format!("{USAGE_KEY}（要 --out：写到哪个目录）"));
    };
    let key = key_of(env)?;
    if path::islink(dir) || (path::lexists(dir) && !path::isdir(dir)) {
        return die(format!("{dir} 不是目录（或者是个链接）：换一个"));
    }
    makedirs_mode(dir, 0o700)?;
    chmod(dir, 0o700)?;
    write_private(&path::join(dir, "AuthKey.p8"), pem_of(&key.der).as_bytes())?;
    write_private(&path::join(dir, "key-id"), format!("{}\n", key.id).as_bytes())?;
    write_private(&path::join(dir, "issuer-id"), format!("{}\n", key.issuer).as_bytes())?;
    say(format!("API 密钥（编号 {}）写好了：AuthKey.p8、key-id、issuer-id", key.id));
    out!("{}", path::abspath(dir));
    Ok(())
}

// ---- API ----

/// 连 App Store Connect 的 API 用的
struct Api {
    base: String,
    ca: Option<String>,
    key: EcdsaKeyPair,
    rng: SystemRandom,
    id: String,
    issuer: String,
}

/// 一次请求回的：状态码（连不上是 0）、解出来的 JSON（没有内容、不是 JSON 的是 None）、原文（连不上时是 curl 说的那句）
struct Reply {
    code: i64,
    doc: V,
    raw: String,
}

/// 连不上、限流、苹果那头出错：等一会儿再试的那几种
fn transient(code: i64) -> bool {
    code == 0 || code == 429 || code >= 500
}

/// curl 配置里双引号中的值：\ 和 " 前面加 \（JSON 是一行的，没有换行）
fn curl_quote(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"")
}

/// 查询参数：名字里的 [ ] 这些写成 %XX，值里的逗号留着
fn query(pairs: &[(&str, &str)]) -> String {
    pairs.iter().map(|(k, v)| format!("{}={}", quote(k, ""), quote(v, ","))).collect::<Vec<_>>().join("&")
}

/// JSON:API 的请求体：{"data": …}
fn doc(data: Dict) -> V {
    V::Dict(dict! { "data" => data })
}

impl Api {
    fn new(o: &HashMap<String, String>) -> R<Api> {
        let env = o.get("env").map_or("", String::as_str);
        let key = key_of(env)?;
        let pair = jwt::p8_der(&key.der).or_else(die)?;
        let base = o.get("api").map_or(API, String::as_str).trim_end_matches('/').to_string();
        if !base.starts_with("https://") {
            return die("--api 要 https:// 开头");
        }
        Ok(Api { base, ca: o.get("ca").cloned(), key: pair, rng: SystemRandom::new(), id: key.id, issuer: key.issuer })
    }

    /// 现签一个令牌：往前一分钟签（这台 Mac 的钟快一点也不怕），15 分钟后过期
    fn token(&self) -> R<String> {
        let now = time() as i64;
        let head = dict! { "alg" => "ES256", "kid" => self.id.as_str(), "typ" => "JWT" };
        let claims =
            dict! { "iss" => self.issuer.as_str(), "iat" => now - 60, "exp" => now + 15 * 60, "aud" => "appstoreconnect-v1" };
        jwt::es256(&self.key, &self.rng, &head, &claims).or_else(die)
    }

    /// 发一次：(状态码, 回的内容)；连不上、超时是 (0, curl 说的那句)
    fn once(&self, method: &str, at: &str, body: Option<&V>) -> R<(i64, String)> {
        let mut argv: Vec<String> = [
            "curl",
            "-q",
            "-sS",
            "-g",
            "-K",
            "-",
            "--proto",
            "=https",
            "--connect-timeout",
            "15",
            "-m",
            "60",
            "-X",
            method,
            "-H",
            "Accept: application/json",
        ]
        .map(String::from)
        .to_vec();
        // 令牌、要发的内容只在 curl 的 stdin 里（-K - 读的配置），命令行、环境变量里都没有
        let mut cfg = format!("header = \"Authorization: Bearer {}\"\n", self.token()?);
        if let Some(b) = body {
            argv.extend(["-H", "Content-Type: application/json"].map(String::from));
            cfg.push_str(&format!("data-binary = \"{}\"\n", curl_quote(&json::dumps(b, Fmt::new().compact()))));
        }
        if let Some(ca) = &self.ca {
            argv.extend(["--cacert".to_string(), ca.clone()]);
        }
        argv.extend(["-w".to_string(), "\n%{http_code}".to_string(), format!("{}{at}", self.base)]);
        let sent = Proc::new(argv).stdout(Out::Capture).stderr(Out::Capture).input(cfg.into_bytes()).timeout(80.0).run();
        signal::check()?;
        let Ok(r) = sent else { return Ok((0, "curl 运行不了".to_string())) };
        let text = r.out();
        let (body, code) = text.rsplit_once('\n').unwrap_or(("", text.as_str()));
        let code = code.trim().parse::<i64>().unwrap_or(0);
        if r.rc != 0 || code == 0 {
            let said = r.err().lines().map(str::trim).rfind(|l| !l.is_empty()).unwrap_or_default().to_string();
            return Ok((0, if said.is_empty() { format!("curl 的退出码 {}", r.rc) } else { said }));
        }
        Ok((code, body.to_string()))
    }

    /// 发一个请求；连不上、限流、5xx 的等一会儿（CCA_RETRY_WAIT 秒，默认 2）再试，一共三次
    fn call(&self, method: &str, at: &str, body: Option<&V>) -> R<Reply> {
        let wait = getenv("CCA_RETRY_WAIT").and_then(|w| w.parse::<f64>().ok()).unwrap_or(2.0).clamp(0.0, 60.0);
        let mut last = (0, String::new());
        for attempt in 0..3 {
            if attempt > 0 {
                signal::sleep(wait)?;
            }
            last = self.once(method, at, body)?;
            if !transient(last.0) {
                break;
            }
        }
        let (code, raw) = last;
        let doc = if code == 0 { V::None } else { json::loads(&raw).unwrap_or(V::None) };
        Ok(Reply { code, doc, raw })
    }

    /// GET，要 200
    fn get(&self, at: &str) -> R<V> {
        let r = self.call("GET", at, None)?;
        if r.code != 200 {
            return die(trouble("GET", at, &r));
        }
        Ok(r.doc)
    }

    /// 改东西（POST、PATCH），要 2xx
    fn send(&self, method: &str, at: &str, body: &V) -> R<V> {
        let r = self.call(method, at, Some(body))?;
        if !(200..300).contains(&r.code) {
            return die(trouble(method, at, &r));
        }
        Ok(r.doc)
    }
}

/// 苹果回的错（JSON:API 的 errors）：一项写成「代码 说明」
fn errors_of(doc: &V) -> String {
    let items = doc.as_dict().and_then(|d| d.list("errors")).map(|l| l.items()).unwrap_or_default();
    let parts: Vec<String> = items
        .iter()
        .filter_map(V::as_dict)
        .map(|e| {
            let code = e.str("code").map(|s| s.to_string()).unwrap_or_default();
            let detail = e.str("detail").or_else(|| e.str("title")).map(|s| s.to_string()).unwrap_or_default();
            format!("{code} {detail}").trim().to_string()
        })
        .collect();
    if parts.is_empty() {
        "没说为什么".to_string()
    } else {
        parts.join("；")
    }
}

/// 请求没成时说的那一句
fn trouble(method: &str, at: &str, r: &Reply) -> String {
    let path = at.split('?').next().unwrap_or(at);
    match r.code {
        0 => format!("连不上 App Store Connect（{method} {path}）：{}", r.raw),
        401 => "App Store Connect 不认这把 API 密钥（401）：ASC_KEY_ID、ASC_ISSUER_ID、ASC_KEY_P8 要是同一把、没有撤销，这台 Mac 的时间也要准"
            .to_string(),
        403 => format!("API 密钥的权限不够（403，{method} {path}）：{}", errors_of(&r.doc)),
        c => format!("App Store Connect 回了 {c}（{method} {path}）：{}", errors_of(&r.doc)),
    }
}

// ---- JSON:API 的文档 ----

/// data 里的资源（一个的也当成一个的列表）
fn data_of(d: &V) -> Vec<Dict> {
    match d.as_dict().and_then(|d| d.get("data")) {
        Some(V::List(l)) => l.items().iter().filter_map(V::as_dict).collect(),
        Some(V::Dict(one)) => vec![one],
        _ => Vec::new(),
    }
}

/// included 里的资源
fn included(d: &V) -> Vec<Dict> {
    d.as_dict().and_then(|d| d.list("included")).map(|l| l.items().iter().filter_map(V::as_dict).collect()).unwrap_or_default()
}

fn id_of(r: &Dict) -> String {
    r.str("id").map(|s| s.to_string()).unwrap_or_default()
}

/// 资源的一个属性（没有是 None）
fn attr(r: &Dict, k: &str) -> V {
    r.dict("attributes").and_then(|a| a.get(k)).unwrap_or(V::None)
}

fn attr_str(r: &Dict, k: &str) -> String {
    attr(r, k).as_str().unwrap_or_default().to_string()
}

/// 资源的一个关系连着的编号（一对一的、一对多的都当成列表）
fn rel_ids(r: &Dict, name: &str) -> Vec<String> {
    let data = r.dict("relationships").and_then(|x| x.dict(name)).and_then(|x| x.get("data"));
    match data {
        Some(V::List(l)) => l.items().iter().filter_map(V::as_dict).map(|x| id_of(&x)).collect(),
        Some(V::Dict(x)) => vec![id_of(&x)],
        _ => Vec::new(),
    }
}

/// included 里这一种、这个编号的那个
fn find(inc: &[Dict], typ: &str, id: &str) -> Option<Dict> {
    inc.iter().find(|r| r.str("type").as_deref() == Some(typ) && id_of(r) == id).cloned()
}

/// true / false / 没答
fn yes_no(v: &V) -> &'static str {
    match v.as_bool() {
        Some(true) => "true",
        Some(false) => "false",
        None => "没答",
    }
}

// ---- App、构建 ----

struct App {
    id: String,
    name: String,
    bundle: String,
    /// 主语言（「测试内容」写在它下面）
    locale: String,
}

fn app_of(api: &Api, bundle: &str) -> R<App> {
    let d = api.get(&format!("/v1/apps?{}", query(&[("filter[bundleId]", bundle), ("limit", "200")])))?;
    let apps: Vec<Dict> = data_of(&d).into_iter().filter(|a| attr_str(a, "bundleId") == bundle).collect();
    match apps.as_slice() {
        [a] => {
            Ok(App { id: id_of(a), name: attr_str(a, "name"), bundle: bundle.to_string(), locale: attr_str(a, "primaryLocale") })
        }
        [] => die(format!("App Store Connect 里没有套装 ID 是 {bundle} 的 App（或者这把 API 密钥看不到它）")),
        _ => die(format!("App Store Connect 里套装 ID 是 {bundle} 的 App 有 {} 个", apps.len())),
    }
}

/// 一个构建，连同带过来的几样
struct Build {
    id: String,
    /// 构建号（CFBundleVersion）
    version: String,
    /// 版本号（preReleaseVersion 的 version）
    marketing: String,
    /// processingState：PROCESSING、FAILED、INVALID、VALID
    processing: String,
    /// usesNonExemptEncryption：None 是还没答出口合规
    nonexempt: V,
    uploaded: String,
    expired: bool,
    /// buildBetaDetail 的 internalBuildState（内部测试的状态）
    internal: String,
    /// buildBetaDetail 的 externalBuildState（外部测试的状态：要先交苹果的 Beta 审核）
    external: String,
    /// 连着的加密说明（带过来的那一份；没带过来的只有编号）
    decl: Option<Dict>,
    /// 在哪几个测试组里
    groups: Vec<String>,
    /// 测试内容：(编号, 语言, 内容)
    notes: Vec<(String, String, String)>,
}

/// 构建列表的请求：这个 App 的，新的在前；version 是构建号
fn builds_at(app: &App, version: Option<&str>, limit: usize) -> String {
    let limit = limit.to_string();
    let mut q = vec![("filter[app]", app.id.as_str())];
    if let Some(v) = version {
        q.push(("filter[version]", v));
    }
    q.extend([
        ("sort", "-uploadedDate"),
        ("limit", limit.as_str()),
        ("include", BUILD_INCLUDE),
        ("limit[betaGroups]", "50"),
        ("limit[betaBuildLocalizations]", "50"),
    ]);
    format!("/v1/builds?{}", query(&q))
}

fn builds_of(d: &V) -> Vec<Build> {
    let inc = included(d);
    data_of(d)
        .iter()
        .map(|b| {
            let one = |rel: &str, typ: &str| rel_ids(b, rel).first().and_then(|id| find(&inc, typ, id));
            let detail = one("buildBetaDetail", "buildBetaDetails");
            let pre = one("preReleaseVersion", "preReleaseVersions");
            let decl = rel_ids(b, "appEncryptionDeclaration").first().map(|id| {
                find(&inc, "appEncryptionDeclarations", id)
                    .unwrap_or_else(|| dict! { "type" => "appEncryptionDeclarations", "id" => id.as_str() })
            });
            let notes = rel_ids(b, "betaBuildLocalizations")
                .iter()
                .filter_map(|id| find(&inc, "betaBuildLocalizations", id))
                .map(|l| (id_of(&l), attr_str(&l, "locale"), attr_str(&l, "whatsNew")))
                .collect();
            Build {
                id: id_of(b),
                version: attr_str(b, "version"),
                marketing: pre.map(|p| attr_str(&p, "version")).unwrap_or_default(),
                processing: attr_str(b, "processingState"),
                nonexempt: attr(b, "usesNonExemptEncryption"),
                uploaded: attr_str(b, "uploadedDate"),
                expired: attr(b, "expired").truthy(),
                internal: detail.as_ref().map(|x| attr_str(x, "internalBuildState")).unwrap_or_default(),
                external: detail.as_ref().map(|x| attr_str(x, "externalBuildState")).unwrap_or_default(),
                decl,
                groups: rel_ids(b, "betaGroups"),
                notes,
            }
        })
        .collect()
}

/// 这个构建号的那个构建（还没出现是 None）
fn build_of(api: &Api, app: &App, version: &str) -> R<Option<Build>> {
    Ok(builds_of(&api.get(&builds_at(app, Some(version), 10))?).into_iter().find(|b| b.version == version))
}

/// 等到 deadline 还没好：说一句，退出码 2
fn too_long<T>(started: f64, what: &str) -> R<T> {
    say(format!("等了 {} 分钟，{what}：过一会儿再跑一次同一条命令", ((time() - started) / 60.0).round() as i64));
    exit(STILL_PROCESSING)
}

/// 等这个构建处理完（VALID）：还没出现、PROCESSING 的每 every 秒看一次；FAILED、INVALID 停下（退出码 1）；到 deadline 还没好退出码 2。
/// 看的时候连不上不算错，接着等
fn processed(api: &Api, app: &App, version: &str, started: f64, deadline: f64, every: f64) -> R<Build> {
    let mut last = String::new();
    loop {
        let r = api.call("GET", &builds_at(app, Some(version), 10), None)?;
        let found = match r.code {
            200 => Some(builds_of(&r.doc).into_iter().find(|b| b.version == version)),
            c if transient(c) => None,
            _ => return die(trouble("GET", "/v1/builds", &r)),
        };
        let now = match found {
            None if r.code == 0 => format!("连不上 App Store Connect（{}），接着等", r.raw),
            None => format!("App Store Connect 一时出错（{}），接着等", r.code),
            Some(None) => format!("构建 {version} 还没出现在 App Store Connect 里（传上去以后要几分钟），等着"),
            Some(Some(b)) => match b.processing.as_str() {
                "VALID" => {
                    say(format!("构建 {version}（{}）处理完了", b.marketing));
                    return Ok(b);
                }
                "FAILED" | "INVALID" => {
                    return die(format!(
                        "构建 {version} 没处理成（{}）：原因在 App Store Connect 发的邮件、TestFlight 页面上，改好以后重新传",
                        b.processing
                    ))
                }
                s => format!("构建 {version} 在处理（{s}），等着：一般十几分钟到半小时"),
            },
        };
        if now != last {
            say(&now);
            last = now;
        }
        if time() + every > deadline {
            return too_long(started, "还没处理完");
        }
        signal::sleep(every)?;
    }
}

// ---- 测试内容 ----

/// Swift 源码里读一小段（只认「更新了什么」那种写法）
struct Swift<'a> {
    s: &'a str,
    i: usize,
}

impl Swift<'_> {
    fn rest(&self) -> &str {
        self.s.get(self.i..).unwrap_or_default()
    }

    fn ws(&mut self) {
        let skip = self.rest().len() - self.rest().trim_start().len();
        self.i += skip;
    }

    /// 跳过空白后是 lit 就吃掉它
    fn eat(&mut self, lit: &str) -> bool {
        self.ws();
        let yes = self.rest().starts_with(lit);
        if yes {
            self.i += lit.len();
        }
        yes
    }

    /// 接下来一个一个都得是这几样（跳过中间的空白）
    fn need(&mut self, lits: &[&str]) -> Option<()> {
        lits.iter().all(|l| self.eat(l)).then_some(())
    }

    fn int(&mut self) -> Option<i64> {
        self.ws();
        let digits: String = self.rest().chars().take_while(char::is_ascii_digit).collect();
        self.i += digits.len();
        digits.parse().ok()
    }

    /// 一个单行的字符串字面量：认 \n \t \r \0 \" \' \\ \u{…}；带插值（\(…)）、多行的认不出
    fn string(&mut self) -> Option<String> {
        self.ws();
        let rest = self.rest();
        if !rest.starts_with('"') || rest.starts_with("\"\"\"") {
            return None;
        }
        let mut out = String::new();
        let mut it = rest.char_indices().skip(1);
        while let Some((k, c)) = it.next() {
            match c {
                '"' => {
                    self.i += k + 1;
                    return Some(out);
                }
                '\n' => return None,
                '\\' => match it.next()?.1 {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    '0' => out.push('\0'),
                    e @ ('"' | '\'' | '\\') => out.push(e),
                    'u' => {
                        if it.next()?.1 != '{' {
                            return None;
                        }
                        let hex: String = it.by_ref().map(|(_, h)| h).take_while(|h| *h != '}').collect();
                        out.push(char::from_u32(u32::from_str_radix(&hex, 16).ok()?)?);
                    }
                    _ => return None,
                },
                c => out.push(c),
            }
        }
        None
    }
}

/// iOS App 最新的那条「更新了什么」（ios/App/Model/WhatsNew.swift 里 WhatsNew.all 最前面的那条）：(n, 标题, 各点)。写法照
/// `ReleaseNote(n: 16, date: "…", title: "…", points: [.init(symbol: "…", text: "…"), …], art: "…")`，别的样子是 None
fn release_note(src: &str) -> Option<(i64, String, Vec<String>)> {
    let at = src.find("ReleaseNote(n:")?;
    let mut p = Swift { s: src, i: at + "ReleaseNote(".len() };
    p.need(&["n", ":"])?;
    let n = p.int()?;
    p.need(&[",", "date", ":"])?;
    p.string()?;
    p.need(&[",", "title", ":"])?;
    let title = p.string()?;
    p.need(&[",", "points", ":", "["])?;
    let mut points = Vec::new();
    while !p.eat("]") {
        p.need(&[".init", "(", "symbol", ":"])?;
        p.string()?;
        p.need(&[",", "text", ":"])?;
        points.push(p.string()?);
        p.need(&[")"])?;
        p.eat(",");
    }
    Some((n, title, points))
}

/// 「测试内容」：标题，空一行，一点一行
fn whats_new(title: &str, points: &[String]) -> String {
    let mut t = title.to_string();
    if !points.is_empty() {
        t.push('\n');
        for p in points {
            t.push_str(&format!("\n· {p}"));
        }
    }
    t
}

/// App Store Connect 不收的字：「测试内容」里有 ✓ ✕ 时它回 409 INVALID_TEXT（2026-12-08，「更新了什么」第 40 条），同一类的一起挡：
/// 杂项符号、装饰符号（U+2600–U+27BF，✓ ✕ ★ ⚠ 都在这里），emoji 和别的图形符号（U+1F000–U+1FAFF），让前一个字显示成 emoji 的
/// U+FE0F。以前传成了的用过 ↑ ↓ ⋯ … · 「」，这些它收
fn asc_rejects(c: char) -> bool {
    matches!(c, '\u{2600}'..='\u{27BF}' | '\u{1F000}'..='\u{1FAFF}' | '\u{FE0F}')
}

/// s 里 App Store Connect 不收的字：照出现的先后、一个只说一次，写成「✓（U+2713）」（U+FE0F 这样看不见的也认得出）
fn asc_odd(s: &str) -> Vec<String> {
    let mut odd: Vec<char> = Vec::new();
    for c in s.chars().filter(|&c| asc_rejects(c)) {
        if !odd.contains(&c) {
            odd.push(c);
        }
    }
    odd.iter().map(|&c| format!("{c}（U+{:04X}）", u32::from(c))).collect()
}

/// --notes 那个文件里最新的那条，写成「测试内容」。有 App Store Connect 不收的字、太长的一开始就停（还没发请求，不等处理完）
fn notes_of(p: &str) -> R<String> {
    let src = std::fs::read_to_string(p).or_else(|e| die(format!("读不了 {p}（{}）", os_error_text(&e))))?;
    let Some((n, title, points)) = release_note(&src) else {
        return die(format!(
            "{p} 里读不出最前面那条「更新了什么」（要照 ReleaseNote(n:, date:, title:, points: [.init(symbol:, text:), …]) 写）"
        ));
    };
    let parts = std::iter::once(("标题".to_string(), &title))
        .chain(points.iter().enumerate().map(|(i, t)| (format!("第 {} 点", i + 1), t)));
    let odd: Vec<String> = parts
        .filter_map(|(at, s)| {
            let o = asc_odd(s);
            (!o.is_empty()).then(|| format!("{at}的 {}", o.join("、")))
        })
        .collect();
    if !odd.is_empty() {
        return die(format!(
            "{p} 里最前面那条「更新了什么」（第 {n} 条）有 App Store Connect 不收的字：{}。「测试内容」照它原样写，在那一条里换成字再跑（✓ ✕ 这类符号、emoji 它都不收）",
            odd.join("；")
        ));
    }
    let text = whats_new(&title, &points);
    if text.chars().count() > WHATS_NEW_MAX {
        return die(format!("「测试内容」最多 {WHATS_NEW_MAX} 个字，这一条有 {} 个", text.chars().count()));
    }
    Ok(text)
}

/// 「测试内容」写在 App 的主语言下：一样的不动，有别的改掉，没有就加上
fn what_to_test(api: &Api, app: &App, b: &Build, text: &str) -> R<()> {
    let locale = if app.locale.is_empty() { "en-US" } else { app.locale.as_str() };
    match b.notes.iter().find(|(_, l, _)| l == locale) {
        Some((_, _, now)) if now == text => say("「测试内容」已经是这一条了"),
        Some((id, _, _)) => {
            let data =
                dict! { "type" => "betaBuildLocalizations", "id" => id.as_str(), "attributes" => dict! { "whatsNew" => text } };
            api.send("PATCH", &format!("/v1/betaBuildLocalizations/{id}"), &doc(data))?;
            say(format!("「测试内容」换成了最新的那条「更新了什么」（{locale}）"));
        }
        None => {
            let build = dict! { "data" => dict! { "type" => "builds", "id" => b.id.as_str() } };
            let data = dict! {
                "type" => "betaBuildLocalizations",
                "attributes" => dict! { "whatsNew" => text, "locale" => locale },
                "relationships" => dict! { "build" => build },
            };
            api.send("POST", "/v1/betaBuildLocalizations", &doc(data))?;
            say(format!("「测试内容」写好了：最新的那条「更新了什么」（{locale}）"));
        }
    }
    Ok(())
}

// ---- 出口合规、测试组 ----

/// 出口合规：传上来时就答了的不动（和定下来的不一样时说一句）；没答的照定下来的答，最近在网页上答过的构建答的不一样时停下
/// （见开头的说明）
fn compliance(api: &Api, app: &App, b: &Build) -> R<()> {
    let missing = b.internal == "MISSING_EXPORT_COMPLIANCE";
    match b.nonexempt.as_bool() {
        Some(v) if !missing => {
            say(format!("出口合规已经答过（usesNonExemptEncryption {v}）"));
            if v != DECIDED_NONEXEMPT {
                say(format!(
                    "和定下来的不一样（{DECIDED_TEXT}：usesNonExemptEncryption {DECIDED_NONEXEMPT}）：看看 Info.plist 里的 ITSAppUsesNonExemptEncryption"
                ));
            }
            return Ok(());
        }
        Some(true) => {
            return die(format!(
                "构建 {} 传上来时说用到了要报备的加密（usesNonExemptEncryption true），App Store Connect 还要加密的文件：和定下来的（{DECIDED_TEXT}）不一样，在网页上看一眼这个构建",
                b.version
            ))
        }
        _ => {}
    }
    let recent = builds_of(&api.get(&builds_at(app, None, LOOK_BACK))?);
    if let Some(p) = recent.iter().find(|x| x.id != b.id && !x.nonexempt.is_none()) {
        if p.nonexempt.as_bool() != Some(DECIDED_NONEXEMPT) {
            return die(format!(
                "最近答过出口合规的构建 {}（{} 传的）答的是 usesNonExemptEncryption {}，和定下来的（{DECIDED_TEXT}，记成 {DECIDED_NONEXEMPT}）不一样：先弄清楚这一版该怎么答（docs/dev/ios.md「App」），再在 App Store Connect 的网页上给构建 {} 答",
                p.version,
                p.uploaded,
                yes_no(&p.nonexempt),
                b.version
            ));
        }
    }
    let data = dict! { "type" => "builds", "id" => b.id.as_str(), "attributes" => dict! { "usesNonExemptEncryption" => DECIDED_NONEXEMPT } };
    api.send("PATCH", &format!("/v1/builds/{}", b.id), &doc(data))?;
    say(format!("出口合规答了：{DECIDED_TEXT}（usesNonExemptEncryption {DECIDED_NONEXEMPT}）"));
    Ok(())
}

/// 测试组的请求
fn groups_at(app: &App) -> String {
    format!("/v1/apps/{}/betaGroups?{}", app.id, query(&[("limit", "200")]))
}

/// 把构建加进一个测试组
fn add_to_group(api: &Api, gid: &str, build: &str) -> R<()> {
    let body = V::Dict(dict! { "data" => list![dict! { "type" => "builds", "id" => build }] });
    api.send("POST", &format!("/v1/betaGroups/{gid}/relationships/builds"), &body)?;
    Ok(())
}

/// 不自动拿新构建的内部测试组：把它加进去。给出有这个构建的内部测试组有几个
fn internal_groups(api: &Api, groups: &[Dict], b: &Build) -> R<usize> {
    let internal: Vec<&Dict> = groups.iter().filter(|g| attr(g, "isInternalGroup").truthy()).collect();
    if internal.is_empty() {
        say("没有内部测试组：在 App Store Connect 的 TestFlight 里建一个、把自己加进去才装得了");
    }
    let n = internal.len();
    for g in internal {
        let (gid, name) = (id_of(g), attr_str(g, "name"));
        if attr(g, "hasAccessToAllBuilds").truthy() {
            say(format!("内部测试组「{name}」自动拿到新构建"));
        } else if b.groups.contains(&gid) {
            say(format!("已经在内部测试组「{name}」里"));
        } else {
            add_to_group(api, &gid, &b.id)?;
            say(format!("加进了内部测试组「{name}」"));
        }
    }
    Ok(n)
}

/// 外部测试的审核过了：外部测试组里的测试者装得到
fn approved(state: &str) -> bool {
    matches!(state, "BETA_APPROVED" | "IN_BETA_TESTING" | "READY_FOR_BETA_TESTING")
}

/// 外部测试的审核交了、还没审完
fn in_review(state: &str) -> bool {
    matches!(state, "WAITING_FOR_BETA_REVIEW" | "IN_BETA_REVIEW")
}

/// 外部测试走不下去的状态，说给人听
fn external_trouble(version: &str, state: &str) -> String {
    match state {
        "BETA_REJECTED" => {
            "外部测试的审核没过（BETA_REJECTED）：在 App Store Connect 的网页上看苹果说的原因，改好了传新的构建".into()
        }
        "IN_EXPORT_COMPLIANCE_REVIEW" => {
            "苹果在审这个构建的出口合规（IN_EXPORT_COMPLIANCE_REVIEW）：审完才能交外部测试的审核".into()
        }
        "EXPIRED" => format!("构建 {version} 已经过期了"),
        "" => format!("构建 {version} 没有外部测试的状态：在 App Store Connect 的网页上看一眼"),
        other => format!("构建 {version} 的外部测试的状态是 {other}：在 App Store Connect 的网页上看一眼"),
    }
}

/// 重新查一遍这个构建
fn fresh(api: &Api, app: &App, version: &str) -> R<Build> {
    match build_of(api, app, version)? {
        Some(b) => Ok(b),
        None => die(format!("构建 {version} 不见了")),
    }
}

/// 外部测试组（公开链接进来的测试者在里面）：交苹果的 Beta 审核，把构建加进去，审核最多等到 deadline（见开头的说明）。
/// 给出最后说给人听的那一行；没有外部测试组的是 None
fn external_groups(api: &Api, app: &App, groups: &[Dict], mut b: Build, deadline: f64, every: f64) -> R<Option<String>> {
    let outside: Vec<&Dict> = groups.iter().filter(|g| !attr(g, "isInternalGroup").truthy()).collect();
    if outside.is_empty() {
        say("没有外部测试组：不交外部测试的审核");
        return Ok(None);
    }
    let names: String = outside.iter().map(|g| format!("「{}」", attr_str(g, "name"))).collect();
    // 刚答了出口合规的，外部测试的状态可能还没跟上
    while matches!(b.external.as_str(), "PROCESSING" | "MISSING_EXPORT_COMPLIANCE") {
        if time() + every > deadline {
            return die(format!("构建 {} 的外部测试的状态还是 {}：在 App Store Connect 的网页上看一眼", b.version, b.external));
        }
        signal::sleep(every)?;
        b = fresh(api, app, &b.version)?;
    }
    match b.external.as_str() {
        "READY_FOR_BETA_SUBMISSION" => {
            let build = dict! { "data" => dict! { "type" => "builds", "id" => b.id.as_str() } };
            let data = dict! { "type" => "betaAppReviewSubmissions", "relationships" => dict! { "build" => build } };
            api.send("POST", "/v1/betaAppReviewSubmissions", &doc(data))?;
            say("交了外部测试的审核（Beta App Review）");
        }
        s if in_review(s) => say(format!("外部测试的审核已经交了（{s}）")),
        s if approved(s) => say(format!("外部测试的审核已经过了（{s}）")),
        s => return die(external_trouble(&b.version, s)),
    }
    for g in outside {
        let (gid, name) = (id_of(g), attr_str(g, "name"));
        if b.groups.contains(&gid) {
            say(format!("已经在外部测试组「{name}」里"));
        } else {
            add_to_group(api, &gid, &b.id)?;
            say(format!("加进了外部测试组「{name}」"));
        }
    }
    loop {
        let now = fresh(api, app, &b.version)?;
        match now.external.as_str() {
            s if approved(s) => return Ok(Some(format!("外部测试组{names}也可以装了（外部测试的状态 {s}）"))),
            s if in_review(s) && time() + every > deadline => {
                return Ok(Some(format!(
                    "外部测试组{names}等苹果审核（{s}）：审过了，用公开链接的人才装得到；过一会儿再跑同一条命令看"
                )));
            }
            s if in_review(s) => {}
            s => return die(external_trouble(&now.version, s)),
        }
        signal::sleep(every)?;
    }
}

/// 等内部测试的状态变成可以测：缺出口合规的、还在处理的接着等到 deadline
fn ready(api: &Api, app: &App, version: &str, started: f64, deadline: f64, every: f64) -> R<Build> {
    loop {
        let b = fresh(api, app, version)?;
        let waiting = match b.internal.as_str() {
            "READY_FOR_BETA_TESTING" | "IN_BETA_TESTING" => return Ok(b),
            "MISSING_EXPORT_COMPLIANCE" => {
                "答了出口合规，App Store Connect 还是说缺出口合规（MISSING_EXPORT_COMPLIANCE）：在网页上看一眼这个构建"
            }
            "PROCESSING" | "" => "还在处理",
            "IN_EXPORT_COMPLIANCE_REVIEW" => return die("苹果在审这个构建的出口合规（IN_EXPORT_COMPLIANCE_REVIEW）：审完才能装"),
            "EXPIRED" => return die(format!("构建 {version} 已经过期了")),
            other => return die(format!("构建 {version} 的内部测试的状态是 {other}：在 App Store Connect 的网页上看一眼")),
        };
        if time() + every > deadline {
            return if waiting == "还在处理" { too_long(started, waiting) } else { die(waiting) };
        }
        signal::sleep(every)?;
    }
}

/// testflight-finish：见开头的说明
pub fn cmd_testflight_finish(args: &[String]) -> R<()> {
    let o = options(args, &["env", "build", "notes", "bundle", "wait", "every"], USAGE_FINISH)?;
    let Some(version) = o.get("build").filter(|b| re!(r"[0-9]+(\.[0-9]+){0,2}").fullmatch(b).is_some()) else {
        return die(format!("{USAGE_FINISH}（--build 写 testflight.sh 给的构建号，像 20261202.161643）"));
    };
    let (wait, every) = (number(&o, "wait", 3600.0, USAGE_FINISH)?, number(&o, "every", 30.0, USAGE_FINISH)?);
    let notes = o.get("notes").map(|p| notes_of(p)).transpose()?;
    let api = Api::new(&o)?;
    let app = app_of(&api, o.get("bundle").map_or(TOPIC, String::as_str))?;
    let started = time();
    let b = processed(&api, &app, version, started, started + wait, every)?;
    match &notes {
        Some(text) => what_to_test(&api, &app, &b, text)?,
        None => say("没给 --notes：「测试内容」不动"),
    }
    compliance(&api, &app, &b)?;
    let groups = data_of(&api.get(&groups_at(&app))?);
    let inside = internal_groups(&api, &groups, &b)?;
    let b = ready(&api, &app, version, started, (started + wait).max(time() + SETTLE.min(wait)), every)?;
    if inside == 0 {
        out!(
            "构建 {}（{}）准备好了（内部测试的状态 {}），可是没有内部测试组：在 App Store Connect 的 TestFlight 里建一个、把自己加进去才装得了",
            b.version,
            b.marketing,
            b.internal
        );
    } else {
        out!(
            "可以装了：{} 的构建 {}（{}），内部测试的状态 {}；在 iPhone 的 TestFlight 里更新",
            app.name,
            b.version,
            b.marketing,
            b.internal
        );
    }
    if let Some(line) = external_groups(&api, &app, &groups, b, time() + SETTLE.min(wait), every)? {
        out!("{line}");
    }
    Ok(())
}

/// 「测试内容」的头一行（状态里看一眼是哪一条）：最多 24 个字
fn headline(t: &str) -> String {
    let first = t.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    let mut s: String = first.chars().take(24).collect();
    if first.chars().count() > 24 {
        s.push('…');
    }
    s
}

/// 外部测试组的公开链接：开着的写出链接（限了人数的写上限）
fn public_link(g: &Dict) -> String {
    if !attr(g, "publicLinkEnabled").truthy() {
        return "，公开链接关着".into();
    }
    let most = match attr(g, "publicLinkLimit").as_int() {
        Some(n) if attr(g, "publicLinkLimitEnabled").truthy() => format!("（最多 {n} 人）"),
        _ => String::new(),
    };
    format!("，公开链接 {}{most}", attr_str(g, "publicLink"))
}

/// testflight-status：见开头的说明
pub fn cmd_testflight_status(args: &[String]) -> R<()> {
    let o = options(args, &["env", "bundle", "limit"], USAGE_STATUS)?;
    let limit = number(&o, "limit", 10.0, USAGE_STATUS)?.clamp(1.0, LOOK_BACK as f64) as usize;
    let api = Api::new(&o)?;
    let app = app_of(&api, o.get("bundle").map_or(TOPIC, String::as_str))?;
    out!("App：{}（{}，编号 {}，主语言 {}）", app.name, app.bundle, app.id, app.locale);
    // 测试组先拿（构建那一行写进了哪几个外部测试组）；拿不到的照样列构建，最后说查不了
    let gat = groups_at(&app);
    let gr = api.call("GET", &gat, None)?;
    let groups = if gr.code == 200 { data_of(&gr.doc) } else { Vec::new() };
    let list = builds_of(&api.get(&builds_at(&app, None, limit))?);
    out!("最近的 {} 个构建，新的在前（出口合规那一项是 usesNonExemptEncryption）：", list.len());
    for b in &list {
        let decl = b.decl.as_ref().map(|d| format!("，加密说明 {}", id_of(d))).unwrap_or_default();
        let pick = b.notes.iter().filter(|(_, _, t)| !t.trim().is_empty()).min_by_key(|(_, l, _)| *l != app.locale);
        let notes = pick.map_or("测试内容没有".to_string(), |(_, _, t)| format!("测试内容「{}」", headline(t)));
        let internal = if b.internal.is_empty() { "—" } else { b.internal.as_str() };
        let outside: Vec<String> = groups
            .iter()
            .filter(|g| !attr(g, "isInternalGroup").truthy() && b.groups.contains(&id_of(g)))
            .map(|g| format!("「{}」", attr_str(g, "name")))
            .collect();
        let inside = if outside.is_empty() { String::new() } else { format!("（在{}里）", outside.concat()) };
        let external = if b.external.is_empty() { "—" } else { b.external.as_str() };
        let expired = if b.expired { "，已过期" } else { "" };
        out!(
            "  {}（{}）{}，内部测试 {}，外部测试 {external}{inside}，出口合规 {}{decl}，{notes}，{} 传的{expired}",
            b.version,
            b.marketing,
            b.processing,
            internal,
            yes_no(&b.nonexempt),
            b.uploaded
        );
    }
    // 规范里还有 /v1/apps/{id}/appEncryptionDeclarations，线上已经不认了（2026-12-03：404 PATH_ERROR）
    let at = format!("/v1/appEncryptionDeclarations?{}", query(&[("filter[app]", app.id.as_str()), ("limit", "200")]));
    let r = api.call("GET", &at, None)?;
    let decls = if r.code == 200 { data_of(&r.doc) } else { Vec::new() };
    match r.code {
        200 => out!("加密说明：{}", if decls.is_empty() { "没有" } else { "" }),
        _ => out!("加密说明：查不了（{}）", trouble("GET", &at, &r)),
    }
    for d in &decls {
        let flag = |k: &str| match attr(d, k).as_bool() {
            Some(true) => "是",
            Some(false) => "否",
            None => "—",
        };
        out!(
            "  {} {}：专有算法 {}，标准算法 {}，在法国 {}，豁免 {}，代码 {}，{} 建的",
            id_of(d),
            attr_str(d, "appEncryptionDeclarationState"),
            flag("containsProprietaryCryptography"),
            flag("containsThirdPartyCryptography"),
            flag("availableOnFrenchStore"),
            flag("exempt"),
            attr_str(d, "codeValue"),
            attr_str(d, "createdDate")
        );
    }
    match gr.code {
        200 => out!("测试组：{}", if groups.is_empty() { "没有" } else { "" }),
        _ => out!("测试组：查不了（{}）", trouble("GET", &gat, &gr)),
    }
    for g in &groups {
        let (kind, more) = match attr(g, "isInternalGroup").truthy() {
            true if attr(g, "hasAccessToAllBuilds").truthy() => ("内部", "，自动拿到新构建".to_string()),
            true => ("内部", String::new()),
            false => ("外部", public_link(g)),
        };
        out!("  {kind}「{}」{more}", attr_str(g, "name"));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ring::signature::{KeyPair, UnparsedPublicKey, ECDSA_P256_SHA256_FIXED};

    fn p8() -> (Vec<u8>, String) {
        let rng = SystemRandom::new();
        let der = EcdsaKeyPair::generate_pkcs8(&ring::signature::ECDSA_P256_SHA256_FIXED_SIGNING, &rng).unwrap().as_ref().to_vec();
        let pem = pem_of(&der);
        (der, pem)
    }

    /// .env 的几种写法：双引号跨行、写成一行的 \n、单引号、export、注释、后面的盖掉前面的；引号没配上的那一项是 None
    #[test]
    fn dotenv_forms() {
        let text = "# 注释\nTEST_MAC_PASSWORD=pa ss=word\nexport A=1 # 说明\nB=\"x\\ny\\\"z\"\nC='一\n二'\n\nD=\"多\n行\"  \nA=2\nexporter=3\n#E=4\n";
        let got = dotenv(text);
        let pick = |k: &str| got.iter().rev().find(|(n, _)| n == k).and_then(|(_, v)| v.clone());
        assert_eq!(pick("TEST_MAC_PASSWORD").as_deref(), Some("pa ss=word"));
        assert_eq!(pick("A").as_deref(), Some("2"));
        assert_eq!(pick("B").as_deref(), Some("x\ny\"z"));
        assert_eq!(pick("C").as_deref(), Some("一\n二"));
        assert_eq!(pick("D").as_deref(), Some("多\n行"));
        assert_eq!(pick("exporter").as_deref(), Some("3"));
        assert_eq!(pick("E"), None);
        let open = dotenv("X=1\nY=\"没配上\nZ=2\n");
        let some = |k: &str, v: Option<&str>| (k.to_string(), v.map(String::from));
        assert_eq!(open, vec![some("X", Some("1")), some("Y", None), some("Z", Some("2"))]);
    }

    /// ASC_KEY_P8 的三种写法都解得出同一把私钥；不是 .p8 的内容、路径、别的私钥说清楚，说明里不带内容
    #[test]
    fn p8_forms() {
        let (der, pem) = p8();
        let body: String = pem.lines().filter(|l| !l.starts_with("-----")).collect();
        for v in [pem.clone(), pem.replace('\n', "\\n"), body.clone(), format!("  {pem}  ")] {
            assert_eq!(p8_of(&v).unwrap(), der);
        }
        let e = p8_of("/Users/someone/Downloads/AuthKey_ABCDEFGHIJ.p8").unwrap_err();
        assert!(e.contains("不是它的路径"), "{e}");
        let e = p8_of(&pem.replace("PRIVATE KEY", "EC PRIVATE KEY")).unwrap_err();
        assert!(e.contains("不是 .p8 的内容"), "{e}");
        let ed = ring::signature::Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let e = p8_of(&pem_of(ed.as_ref())).unwrap_err();
        assert!(e.starts_with("ASC_KEY_P8：私钥用不了") && !e.contains(&body[..20]), "{e}");
    }

    /// 令牌：头、内容照苹果的文档，20 分钟以内过期，拿公钥验得过
    #[test]
    fn tokens_for_app_store_connect() {
        let (der, _) = p8();
        let key = jwt::p8_der(&der).unwrap();
        let public = key.public_key().as_ref().to_vec();
        let api = Api {
            base: API.into(),
            ca: None,
            key,
            rng: SystemRandom::new(),
            id: "ABCDE12345".into(),
            issuer: "69a6de70-0000-47e3-e053-5b8c7c11a4d1".into(),
        };
        let t = api.token().unwrap();
        let part = |i: usize| {
            let p = t.split('.').nth(i).unwrap();
            crate::py::base64::urlsafe_b64decode(&format!("{p}{}", "=".repeat((4 - p.len() % 4) % 4))).unwrap()
        };
        assert_eq!(part(0), br#"{"alg":"ES256","kid":"ABCDE12345","typ":"JWT"}"#);
        let claims = json::loads(&String::from_utf8(part(1)).unwrap()).unwrap().as_dict().unwrap();
        let (iat, exp) = (claims.get("iat").unwrap().as_int().unwrap(), claims.get("exp").unwrap().as_int().unwrap());
        let now = time() as i64;
        assert!(iat <= now && iat >= now - 120 && exp > now && exp - now <= 20 * 60, "{iat} {exp} {now}");
        assert_eq!(claims.str("iss").as_deref(), Some("69a6de70-0000-47e3-e053-5b8c7c11a4d1"));
        assert_eq!(claims.str("aud").as_deref(), Some("appstoreconnect-v1"));
        let (input, _) = t.rsplit_once('.').unwrap();
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &public).verify(input.as_bytes(), &part(2)).unwrap();
    }

    /// 「更新了什么」：最前面那条的标题和各点（转义照 Swift）；仓库里的那份读得出来、App Store Connect 收得下
    #[test]
    fn release_notes() {
        let src = r#"enum WhatsNew {
    static let all: [ReleaseNote] = [
        ReleaseNote(n: 17, date: "12 月 4 日", title: "标题里有 \"引号\" 和 \u{1F600}", points: [
            .init(symbol: "a.b", text: "第一点（带括号）, 还有逗号"),
            .init(symbol: "c", text: "第二点"),
        ], art: "sessions"),
        ReleaseNote(n: 16, date: "12 月 3 日", title: "旧的", points: [], art: "logo"),
    ]
}"#;
        let (n, title, points) = release_note(src).unwrap();
        assert_eq!((n, title.as_str()), (17, "标题里有 \"引号\" 和 😀"));
        assert_eq!(points, ["第一点（带括号）, 还有逗号", "第二点"]);
        assert_eq!(whats_new(&title, &points), "标题里有 \"引号\" 和 😀\n\n· 第一点（带括号）, 还有逗号\n· 第二点");
        assert_eq!(whats_new("只有标题", &[]), "只有标题");
        for bad in ["", "ReleaseNote(n: x", r#"ReleaseNote(n: 1, date: "d", title: "插值 \(x)", points: [])"#] {
            assert!(release_note(bad).is_none(), "{bad}");
        }
        let real = concat!(env!("CARGO_MANIFEST_DIR"), "/../ios/App/Model/WhatsNew.swift");
        let (n, title, points) = release_note(&std::fs::read_to_string(real).unwrap()).unwrap();
        assert!(n >= 16 && !title.is_empty() && !points.is_empty(), "{n} {title}");
        // 最前面那条原样写进「测试内容」：有它不收的字、太长的在这里就不过（写好更新说明跑测试时就发现，不等传完）
        notes_of(real).unwrap_or_else(|e| panic!("{e}"));
    }

    /// App Store Connect 不收的字：✓ ✕ 那一类的符号和 emoji；以前传成了的那几个符号、中文的标点照收。说的时候按出现的先后、不重复
    #[test]
    fn asc_characters() {
        for c in ['✓', '✕', '✔', '✗', '☑', '★', '⚠', '❌', '➜', '😀', '🚀', '🀄', '🪄', '\u{FE0F}'] {
            assert!(asc_rejects(c), "{c}");
        }
        for c in ['↑', '↓', '⋯', '…', '·', '「', '」', '，', '。', '、', '；', '（', '）', 'a', '字', ' '] {
            assert!(!asc_rejects(c), "{c}");
        }
        assert_eq!(asc_odd("换成系统的 ✕ 和 ✓，还是 ✕"), ["✕（U+2715）", "✓（U+2713）"]);
        assert_eq!(asc_odd("↑\u{FE0F} 和 😀"), ["\u{FE0F}（U+FE0F）", "😀（U+1F600）"]);
        assert!(asc_odd("按 ↑ ↓ 翻、「⋯」里的…·").is_empty());
    }

    /// 状态里「测试内容」的头一行：跳过开头的空行，最多 24 个字
    #[test]
    fn headlines() {
        assert_eq!(headline("\n  标题  \n\n· 一点"), "标题");
        assert_eq!(headline(&"字".repeat(24)), "字".repeat(24));
        assert_eq!(headline(&"字".repeat(25)), format!("{}…", "字".repeat(24)));
        assert_eq!(headline(""), "");
    }

    /// curl 配置里的值、查询参数的写法
    #[test]
    fn quoting() {
        assert_eq!(curl_quote(r#"{"a":"x\"y\\n"}"#), r#"{\"a\":\"x\\\"y\\\\n\"}"#);
        assert_eq!(
            query(&[("filter[app]", "123"), ("include", "a,b"), ("x", "中 文")]),
            "filter%5Bapp%5D=123&include=a,b&x=%E4%B8%AD%20%E6%96%87"
        );
    }

    /// JSON:API 的文档：构建连同带过来的几样
    #[test]
    fn builds_with_included() {
        let text = r#"{"data":[{"type":"builds","id":"b2","attributes":{"version":"2","processingState":"VALID","usesNonExemptEncryption":null,"expired":false,"uploadedDate":"2026-12-03T01:00:00-08:00"},
            "relationships":{"buildBetaDetail":{"data":{"type":"buildBetaDetails","id":"b2"}},"preReleaseVersion":{"data":{"type":"preReleaseVersions","id":"p"}},
            "appEncryptionDeclaration":{"data":null},"betaGroups":{"data":[]},"betaBuildLocalizations":{"data":[{"type":"betaBuildLocalizations","id":"l1"}]}}},
          {"type":"builds","id":"b1","attributes":{"version":"1","processingState":"VALID","usesNonExemptEncryption":true,"expired":true},
            "relationships":{"appEncryptionDeclaration":{"data":{"type":"appEncryptionDeclarations","id":"d1"}},"betaGroups":{"data":[{"type":"betaGroups","id":"g1"}]}}}],
          "included":[{"type":"buildBetaDetails","id":"b2","attributes":{"internalBuildState":"MISSING_EXPORT_COMPLIANCE"}},
            {"type":"preReleaseVersions","id":"p","attributes":{"version":"1.0"}},
            {"type":"betaBuildLocalizations","id":"l1","attributes":{"locale":"zh-Hans","whatsNew":"旧的"}}]}"#;
        let list = builds_of(&json::loads(text).unwrap());
        let (b2, b1) = (&list[0], &list[1]);
        assert_eq!((b2.id.as_str(), b2.version.as_str(), b2.marketing.as_str()), ("b2", "2", "1.0"));
        assert_eq!((b2.internal.as_str(), b2.nonexempt.is_none(), b2.decl.is_none()), ("MISSING_EXPORT_COMPLIANCE", true, true));
        assert_eq!(b2.notes, [("l1".to_string(), "zh-Hans".to_string(), "旧的".to_string())]);
        assert_eq!((yes_no(&b1.nonexempt), b1.expired, b1.groups.as_slice()), ("true", true, &["g1".to_string()][..]));
        assert_eq!(b1.decl.as_ref().map(id_of).as_deref(), Some("d1"), "没带过来的加密说明只有编号");
        let err = json::loads(
            r#"{"errors":[{"status":"409","code":"ENTITY_ERROR","title":"t","detail":"说明"},{"code":"X","title":"只有标题"}]}"#,
        )
        .unwrap();
        assert_eq!(errors_of(&err), "ENTITY_ERROR 说明；X 只有标题");
        assert_eq!(errors_of(&V::None), "没说为什么");
    }
}
