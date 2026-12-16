//! 假的 Google Chrome：账号浏览器资料的导出、导入（`cca-core browser-data export|import`，docs/dev/browser.md「测试」）要经
//! 无界面的 Chrome 读写 Cookie，测试里换成这个。照辅助程序起真 Chrome 的样子工作：
//! - App 里的主程序 `Contents/MacOS/Google Chrome`（[`install`] 装一个，里面是 `exec cca-test fake-chrome` 的一段 sh），
//!   测试里辅助程序经 `CCA_CHROME_APP` 找到它
//! - 经 `--remote-debugging-pipe` 说 CDP：从 fd 3 读、往 fd 4 写，一条消息以 `\0` 结尾。先说一句事件（真的也会说，客户端只能
//!   认 id 对得上的回答）；认 `Browser.getVersion`、`Storage.getCookies`、`Storage.setCookies`、`Browser.close`，别的回错
//! - Cookie 存在资料目录的 `Default/Cookies`（这里是 JSON：[`read_jar`]、[`write_jar`]），值用「这台 Mac 的钥匙串」里的密钥
//!   加密（[`keychain_key`]：HOME 下的一个文件，两个沙箱就是两台 Mac）：换一台解不开的读出来就没有了，和真的一样。起来时读进来，
//!   `Browser.close` 时才写回去（真的也是退出时才写完）；过期的不给
//! - `Storage.setCookies` 里有一条不对（没有名字、域名，SameSite 不认识，SameSite=None 却不是 Secure）整批都不收、回错
//! - 每次起来在 `$HOME/fake-chrome.log` 记一行 JSON：参数、从起它的进程继承来的描述符（5 到 64 号里开着的）
//! - `$HOME/fake-chrome-mode` 里一行一个，让它出错：`nowrite`（关掉时不写 Cookie）、`lose-one`（起来时丢掉最后一条，像有一条没
//!   熬过重启）、`crash`（叫它关掉时退出码 1）、`nokeychain`（钥匙串打不开：原来的解不开，新写的用一把用完就丢的密钥）

use crate::json::{self, Obj, Style, Value};
use crate::{crypto, fsx, obj};
use std::fs::File;
use std::io::{Read, Write};
use std::os::fd::FromRawFd;
use std::path::{Path, PathBuf};

const INFO_PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleExecutable</key>
	<string>Google Chrome</string>
	<key>CFBundleIdentifier</key>
	<string>com.google.Chrome</string>
</dict>
</plist>
"#;

/// 产品名（`Browser.getVersion` 的 product）
pub const PRODUCT: &str = "HeadlessChrome/159.0.7000.0";

/// 在 dir 下装一个假的 `Google Chrome.app`，主程序 exec `tool fake-chrome 参数…`；返回 App 的路径
pub fn install(dir: &Path, tool: &Path) -> PathBuf {
    let app = dir.join("Google Chrome.app");
    fsx::write(app.join("Contents/Info.plist"), INFO_PLIST);
    let quoted = format!("'{}'", tool.to_string_lossy().replace('\'', r"'\''"));
    fsx::write_script(app.join("Contents/MacOS/Google Chrome"), &format!("#!/bin/sh\nexec {quoted} fake-chrome \"$@\"\n"));
    app
}

/// 这台「Mac」的钥匙串里 Chrome 的密钥：home 下的一个文件，没有就建（真的 Chrome 第一次用时也是这样建一把）
pub fn keychain_key(home: &Path) -> Vec<u8> {
    let p = home.join("Library/Keychains/fake-chrome-safe-storage");
    if let Some(k) = fsx::try_read_text(&p).and_then(|t| crypto::unhex(t.trim()).ok()).filter(|k| !k.is_empty()) {
        return k;
    }
    let k = crypto::random(16);
    fsx::write_mode(&p, crypto::hex(&k), 0o600);
    k
}

fn kid(key: &[u8]) -> String {
    crypto::sha256_hex(key)[..16].to_string()
}

fn stream(key: &[u8], nonce: &[u8], n: usize) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0u32;
    while out.len() < n {
        let mut m = nonce.to_vec();
        m.extend_from_slice(&i.to_be_bytes());
        out.extend_from_slice(&crypto::hmac_sha256(key, &m));
        i += 1;
    }
    out.truncate(n);
    out
}

fn xor(a: &[u8], b: &[u8]) -> Vec<u8> {
    a.iter().zip(b).map(|(x, y)| x ^ y).collect()
}

/// 资料目录里的 Cookie（解开的，`value` 是明文）：没有、不是这里写的、这把密钥解不开的都没有
pub fn read_jar(udd: &Path, key: &[u8]) -> Vec<Obj> {
    let Some(v) = fsx::try_read_text(udd.join("Default/Cookies")).and_then(|t| json::parse(&t).ok()) else { return Vec::new() };
    let me = kid(key);
    let open = |o: &Obj| -> Option<Obj> {
        if o.get("kid")?.as_str()? != me {
            return None;
        }
        let nonce = crypto::unhex(o.get("nonce")?.as_str()?).ok()?;
        let ct = crypto::unhex(o.get("v11")?.as_str()?).ok()?;
        let value = String::from_utf8(xor(&ct, &stream(key, &nonce, ct.len()))).ok()?;
        let mut out = Obj::new();
        for (k, v) in o.iter() {
            if !matches!(k, "kid" | "nonce" | "v11") {
                out.insert(k, v);
            }
        }
        out.insert("value", value);
        Some(out)
    };
    v.get("cookies").and_then(|c| c.as_list()).unwrap_or(&[]).iter().filter_map(|c| c.as_obj().and_then(open)).collect()
}

/// 把 Cookie（`value` 是明文）用这把密钥加密写进资料目录的 `Default/Cookies`
pub fn write_jar(udd: &Path, key: &[u8], cookies: &[Obj]) {
    let list: Vec<Value> = cookies
        .iter()
        .map(|c| {
            let mut o = Obj::new();
            for (k, v) in c.iter() {
                if k != "value" {
                    o.insert(k, v);
                }
            }
            let value = c.get("value").and_then(|v| v.as_str()).unwrap_or("").as_bytes();
            let nonce = crypto::random(8);
            o.insert("kid", kid(key));
            o.insert("nonce", crypto::hex(&nonce));
            o.insert("v11", crypto::hex(&xor(value, &stream(key, &nonce, value.len()))));
            Value::Obj(o)
        })
        .collect();
    fsx::write_mode(
        udd.join("Default/Cookies"),
        json::dumps(&obj! { "fake_chrome_cookies" => 1, "cookies" => list }, &Style::default()),
        0o600,
    );
}

/// 一条 Cookie（给 [`write_jar`] 的）：会话 Cookie 的 expires 写 -1
pub fn cookie(name: &str, value: &str, domain: &str, expires: f64) -> Obj {
    let secure = !domain.starts_with("plain.");
    let v = obj! {
        "name" => name, "value" => value, "domain" => domain, "path" => "/", "expires" => expires,
        "httpOnly" => true, "secure" => secure, "sameSite" => "Lax", "priority" => "Medium",
        "sourceScheme" => if secure { "Secure" } else { "NonSecure" }, "sourcePort" => if secure { 443 } else { 80 },
    };
    v.obj().clone()
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64())
}

fn expired(c: &Obj) -> bool {
    c.get("expires").and_then(|e| e.as_f64()).is_some_and(|e| e > 0.0 && e <= now())
}

/// `Storage.getCookies` 给的样子：另有 size、session
fn shown(c: &Obj) -> Value {
    let mut o = c.clone();
    let len = |k: &str| c.get(k).and_then(|v| v.as_str()).map_or(0, str::len);
    o.insert("size", (len("name") + len("value")) as i64);
    o.insert("session", c.get("expires").and_then(|e| e.as_f64()).is_none_or(|e| e <= 0.0));
    Value::Obj(o)
}

/// `Storage.setCookies`：都对才收下（同名、同域名、同路径、同分区的换掉）
fn set_cookies(jar: &mut Vec<Obj>, params: &Obj) -> Result<Value, Value> {
    let bad = || Err(obj! { "code" => -32602, "message" => "Invalid cookie fields" });
    let Some(list) = params.get("cookies").and_then(|c| c.as_list()) else { return bad() };
    let mut new = Vec::new();
    for c in list {
        let Some(c) = c.as_obj() else { return bad() };
        let s = |k: &str| c.get(k).and_then(|v| v.as_str());
        let (Some(name), Some(domain)) = (s("name").filter(|n| !n.is_empty()), s("domain").filter(|d| !d.is_empty())) else {
            return bad();
        };
        let secure = c.get("secure").and_then(|v| v.as_bool()).unwrap_or(false);
        let same = s("sameSite");
        if same.is_some_and(|x| !matches!(x, "Strict" | "Lax" | "None")) || (same == Some("None") && !secure) {
            return bad();
        }
        let mut o = Obj::new();
        o.insert("name", name);
        o.insert("value", s("value").unwrap_or(""));
        o.insert("domain", domain);
        o.insert("path", s("path").unwrap_or("/"));
        o.insert("expires", c.get("expires").and_then(|e| e.as_f64()).unwrap_or(-1.0));
        o.insert("httpOnly", c.get("httpOnly").and_then(|v| v.as_bool()).unwrap_or(false));
        o.insert("secure", secure);
        if let Some(x) = same {
            o.insert("sameSite", x);
        }
        o.insert("priority", s("priority").unwrap_or("Medium"));
        o.insert("sourceScheme", s("sourceScheme").unwrap_or(if secure { "Secure" } else { "NonSecure" }));
        o.insert("sourcePort", c.get("sourcePort").and_then(|v| v.as_i64()).unwrap_or(if secure { 443 } else { 80 }));
        if let Some(pk) = c.get("partitionKey") {
            if pk.as_obj().and_then(|p| p.get("topLevelSite")).and_then(|t| t.as_str()).is_none() {
                return bad();
            }
            o.insert("partitionKey", pk);
        }
        new.push(o);
    }
    let same_slot = |a: &Obj, b: &Obj| ["name", "domain", "path", "partitionKey"].iter().all(|k| a.get(k) == b.get(k));
    for o in new {
        jar.retain(|x| !same_slot(x, &o));
        jar.push(o);
    }
    Ok(obj! {})
}

/// 5 到 64 号里开着的描述符（起它的进程漏给它的；3、4 是 CDP 的管道，不算）
fn inherited_fds() -> Vec<i64> {
    // SAFETY: F_GETFD 只是问一下这个号开没开着
    (5..=64).filter(|fd| unsafe { libc::fcntl(*fd, libc::F_GETFD) } != -1).map(i64::from).collect()
}

fn send(tx: &mut File, v: &Value) {
    let mut text = json::dumps(v, &Style::compact()).into_bytes();
    text.push(0);
    if tx.write_all(&text).is_err() {
        std::process::exit(1); // 那头走了
    }
}

/// `cca-test fake-chrome 参数…`（App 里的主程序 exec 它）：见模块开头
pub fn run(args: &[String]) -> i32 {
    let fds = inherited_fds();
    let home = PathBuf::from(std::env::var_os("HOME").unwrap_or_default());
    let line = obj! { "argv" => args.to_vec(), "fds" => fds, "pid" => std::process::id() as i64 };
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(home.join("fake-chrome.log")) {
        let _ = writeln!(f, "{}", json::dumps(&line, &Style::compact()));
    }
    let Some(udd) = args.iter().find_map(|a| a.strip_prefix("--user-data-dir=")).map(PathBuf::from) else {
        eprintln!("fake-chrome：没有 --user-data-dir");
        return 2;
    };
    if !args.iter().any(|a| a == "--remote-debugging-pipe") {
        eprintln!("fake-chrome：只会经 --remote-debugging-pipe 说话");
        return 2;
    }
    let mode = fsx::try_read_text(home.join("fake-chrome-mode")).unwrap_or_default();
    let has = |m: &str| mode.lines().any(|l| l.trim() == m);
    let key = if has("nokeychain") { crypto::random(16) } else { keychain_key(&home) };
    let mut jar = read_jar(&udd, &key);
    if has("lose-one") {
        jar.pop();
    }
    // SAFETY: 起它的辅助程序把 CDP 的两个管道放在 3、4 号上
    let (mut rx, mut tx) = unsafe { (File::from_raw_fd(3), File::from_raw_fd(4)) };
    send(&mut tx, &obj! { "method" => "Target.targetCreated", "params" => obj! { "targetInfo" => obj! { "type" => "browser" } } });
    let mut buf = Vec::new();
    let mut chunk = vec![0u8; 1 << 16];
    loop {
        while let Some(end) = buf.iter().position(|b| *b == 0) {
            let one: Vec<u8> = buf.drain(..=end).collect();
            let Ok(msg) = json::parse_bytes(&one[..end]) else {
                eprintln!("fake-chrome：收到的不是 JSON");
                return 2;
            };
            let id = msg.get("id").cloned().unwrap_or(Value::Null);
            let method = msg.get("method").and_then(|m| m.as_str()).unwrap_or("").to_string();
            let params = msg.get("params").and_then(|p| p.as_obj()).cloned().unwrap_or_default();
            let reply = match method.as_str() {
                "Browser.getVersion" => Ok(obj! {
                    "protocolVersion" => "1.3", "product" => PRODUCT, "revision" => "@fake",
                    "userAgent" => format!("Mozilla/5.0 (Macintosh) {PRODUCT}"), "jsVersion" => "15.9",
                }),
                "Storage.getCookies" => Ok(obj! { "cookies" => jar.iter().filter(|c| !expired(c)).map(shown).collect::<Vec<_>>() }),
                "Storage.setCookies" => set_cookies(&mut jar, &params),
                "Browser.close" => {
                    send(&mut tx, &obj! { "id" => id, "result" => obj! {} });
                    if !has("nowrite") {
                        write_jar(&udd, &key, &jar);
                    }
                    return if has("crash") { 1 } else { 0 };
                }
                _ => Err(obj! { "code" => -32601, "message" => format!("'{method}' wasn't found") }),
            };
            match reply {
                Ok(r) => send(&mut tx, &obj! { "id" => id, "result" => r }),
                Err(e) => send(&mut tx, &obj! { "id" => id, "error" => e }),
            }
        }
        match rx.read(&mut chunk) {
            Ok(0) => return 0,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
            Err(_) => return 1,
        }
    }
}
