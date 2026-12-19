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
	<key>CFBundleShortVersionString</key>
	<string>159.0.7000.0</string>
</dict>
</plist>
"#;

const CCA_CHROMIUM_INFO_PLIST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleExecutable</key>
	<string>Chromium</string>
	<key>CFBundleIdentifier</key>
	<string>io.ungoogled-software.ungoogled-chromium</string>
	<key>CFBundleShortVersionString</key>
	<string>159.0.8154.108</string>
</dict>
</plist>
"#;

/// 产品名（`Browser.getVersion` 的 product）
pub const PRODUCT: &str = "HeadlessChrome/159.0.7000.0";

/// 在 dir 下装一个假的 `Google Chrome.app`（用于旧资料首次切换自动迁移、Intel Mac 回退测试），主程序 exec `tool fake-chrome 参数…`；返回 App 的路径
pub fn install(dir: &Path, tool: &Path) -> PathBuf {
    let app = dir.join("Google Chrome.app");
    fsx::write(app.join("Contents/Info.plist"), INFO_PLIST);
    let quoted = format!("'{}'", tool.to_string_lossy().replace('\'', r"'\''"));
    fsx::write_script(app.join("Contents/MacOS/Google Chrome"), &format!("#!/bin/sh\nexec {quoted} fake-chrome \"$@\"\n"));
    app
}

/// 在 dir 下装一个假的 `CCA Chromium.app`（默认内核；离线 SQLite 导出/导入不应起任何 CDP 进程，若被直接拉起则记入 `fake-chrome.log` 并报错退出）
pub fn install_cca_chromium(dir: &Path) -> PathBuf {
    install_cca_chromium_version(dir, "159.0.8154.108")
}

/// 在 dir 下装一个指定 Chromium 版本号的假 `CCA Chromium.app`
pub fn install_cca_chromium_version(dir: &Path, short_ver: &str) -> PathBuf {
    let app = dir.join("CCA Chromium.app");
    fsx::write(app.join("Contents/Info.plist"), CCA_CHROMIUM_INFO_PLIST.replace("159.0.8154.108", short_ver));
    fsx::write_script(
        app.join("Contents/MacOS/Chromium"),
        "#!/bin/sh\necho '{\"unexpected_chromium_launch\":true}' >> \"$HOME/fake-chrome.log\"\nexit 2\n",
    );
    app
}

/// 把装好的假 `CCA Chromium.app` 换成自己验授权的那一种：Info.plist 里写着要第几版（`CCALicense`）。验的那几步在 `kit::spec::identity_open`
pub fn want_license(app: &Path, level: i64) {
    let file = app.join("Contents/Info.plist");
    let plist = fsx::read_text(&file);
    let head = plist.split("\t<key>CCALicense</key>").next().and_then(|p| p.split("</dict>").next()).expect("Info.plist");
    fsx::write(&file, format!("{head}\t<key>CCALicense</key>\n\t<integer>{level}</integer>\n</dict>\n</plist>\n"));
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

// ---- CCA-Chromium 钥匙串主密钥与 SQLite v11 Cookie 独立黑盒实现（不引 cli/src，从另一头交叉校验） ----

const CHROMIUM_EPOCH_DELTA_SECS: f64 = 11_644_473_600.0;

/// 读取或初始化沙箱内 `cca-browser-safe-storage` / `master-key-v1` 的 256-bit 主密钥（64 位 hex）：
/// - `regress.sh` 沙箱（带 `CCA_T` 且走假 `security`）：`$CCA_T/keychain/cca-browser-safe-storage/master-key-v1`
/// - `Sandbox` 黑盒测试（无假 `security`）：`<home>/.cca/secrets/cca-browser-safe-storage`
pub fn cca_master_key(home: &Path) -> String {
    if let Some(cca_t) = std::env::var_os("CCA_T").filter(|s| !s.is_empty()).map(PathBuf::from) {
        let kc = cca_t.join("keychain/cca-browser-safe-storage/master-key-v1");
        if let Some(existing) = fsx::try_read_text(&kc).map(|s| s.trim().to_string()).filter(|s| !s.is_empty()) {
            return existing;
        }
        let fresh = crypto::token_hex(32);
        fsx::write_mode(&kc, &fresh, 0o600);
        return fresh;
    }
    let secrets_dir = home.join(".cca/secrets");
    let sf = secrets_dir.join("cca-browser-safe-storage");
    if let Some(v) = fsx::try_read_text(&sf).and_then(|t| json::parse(&t).ok()) {
        if v.get("host").and_then(Value::as_str) == Some("master-key-v1") {
            if let Some(k) = v.get("key").and_then(Value::as_str).filter(|s| !s.is_empty()) {
                return k.to_string();
            }
        }
    }
    std::fs::create_dir_all(&secrets_dir).expect("建 .cca/secrets");
    fsx::chmod(&secrets_dir, 0o700);
    let fresh = crypto::token_hex(32);
    let body =
        format!("{}\n", json::dumps(&obj! { "v" => 1, "host" => "master-key-v1", "key" => fresh.as_str() }, &Style::default()));
    fsx::write_mode(&sf, body, 0o600);
    fresh
}

mod aes128_test {
    const SBOX: [u8; 256] = [
        0x63, 0x7c, 0x77, 0x7b, 0xf2, 0x6b, 0x6f, 0xc5, 0x30, 0x01, 0x67, 0x2b, 0xfe, 0xd7, 0xab, 0x76, 0xca, 0x82, 0xc9, 0x7d,
        0xfa, 0x59, 0x47, 0xf0, 0xad, 0xd4, 0xa2, 0xaf, 0x9c, 0xa4, 0x72, 0xc0, 0xb7, 0xfd, 0x93, 0x26, 0x36, 0x3f, 0xf7, 0xcc,
        0x34, 0xa5, 0xe5, 0xf1, 0x71, 0xd8, 0x31, 0x15, 0x04, 0xc7, 0x23, 0xc3, 0x18, 0x96, 0x05, 0x9a, 0x07, 0x12, 0x80, 0xe2,
        0xeb, 0x27, 0xb2, 0x75, 0x09, 0x83, 0x2c, 0x1a, 0x1b, 0x6e, 0x5a, 0xa0, 0x52, 0x3b, 0xd6, 0xb3, 0x29, 0xe3, 0x2f, 0x84,
        0x53, 0xd1, 0x00, 0xed, 0x20, 0xfc, 0xb1, 0x5b, 0x6a, 0xcb, 0xbe, 0x39, 0x4a, 0x4c, 0x58, 0xcf, 0xd0, 0xef, 0xaa, 0xfb,
        0x43, 0x4d, 0x33, 0x85, 0x45, 0xf9, 0x02, 0x7f, 0x50, 0x3c, 0x9f, 0xa8, 0x51, 0xa3, 0x40, 0x8f, 0x92, 0x9d, 0x38, 0xf5,
        0xbc, 0xb6, 0xda, 0x21, 0x10, 0xff, 0xf3, 0xd2, 0xcd, 0x0c, 0x13, 0xec, 0x5f, 0x97, 0x44, 0x17, 0xc4, 0xa7, 0x7e, 0x3d,
        0x64, 0x5d, 0x19, 0x73, 0x60, 0x81, 0x4f, 0xdc, 0x22, 0x2a, 0x90, 0x88, 0x46, 0xee, 0xb8, 0x14, 0xde, 0x5e, 0x0b, 0xdb,
        0xe0, 0x32, 0x3a, 0x0a, 0x49, 0x06, 0x24, 0x5c, 0xc2, 0xd3, 0xac, 0x62, 0x91, 0x95, 0xe4, 0x79, 0xe7, 0xc8, 0x37, 0x6d,
        0x8d, 0xd5, 0x4e, 0xa9, 0x6c, 0x56, 0xf4, 0xea, 0x65, 0x7a, 0xae, 0x08, 0xba, 0x78, 0x25, 0x2e, 0x1c, 0xa6, 0xb4, 0xc6,
        0xe8, 0xdd, 0x74, 0x1f, 0x4b, 0xbd, 0x8b, 0x8a, 0x70, 0x3e, 0xb5, 0x66, 0x48, 0x03, 0xf6, 0x0e, 0x61, 0x35, 0x57, 0xb9,
        0x86, 0xc1, 0x1d, 0x9e, 0xe1, 0xf8, 0x98, 0x11, 0x69, 0xd9, 0x8e, 0x94, 0x9b, 0x1e, 0x87, 0xe9, 0xce, 0x55, 0x28, 0xdf,
        0x8c, 0xa1, 0x89, 0x0d, 0xbf, 0xe6, 0x42, 0x68, 0x41, 0x99, 0x2d, 0x0f, 0xb0, 0x54, 0xbb, 0x16,
    ];
    const INV_SBOX: [u8; 256] = [
        0x52, 0x09, 0x6a, 0xd5, 0x30, 0x36, 0xa5, 0x38, 0xbf, 0x40, 0xa3, 0x9e, 0x81, 0xf3, 0xd7, 0xfb, 0x7c, 0xe3, 0x39, 0x82,
        0x9b, 0x2f, 0xff, 0x87, 0x34, 0x8e, 0x43, 0x44, 0xc4, 0xde, 0xe9, 0xcb, 0x54, 0x7b, 0x94, 0x32, 0xa6, 0xc2, 0x23, 0x3d,
        0xee, 0x4c, 0x95, 0x0b, 0x42, 0xfa, 0xc3, 0x4e, 0x08, 0x2e, 0xa1, 0x66, 0x28, 0xd9, 0x24, 0xb2, 0x76, 0x5b, 0xa2, 0x49,
        0x6d, 0x8b, 0xd1, 0x25, 0x72, 0xf8, 0xf6, 0x64, 0x86, 0x68, 0x98, 0x16, 0xd4, 0xa4, 0x5c, 0xcc, 0x5d, 0x65, 0xb6, 0x92,
        0x6c, 0x70, 0x48, 0x50, 0xfd, 0xed, 0xb9, 0xda, 0x5e, 0x15, 0x46, 0x57, 0xa7, 0x8d, 0x9d, 0x84, 0x90, 0xd8, 0xab, 0x00,
        0x8c, 0xbc, 0xd3, 0x0a, 0xf7, 0xe4, 0x58, 0x05, 0xb8, 0xb3, 0x45, 0x06, 0xd0, 0x2c, 0x1e, 0x8f, 0xca, 0x3f, 0x0f, 0x02,
        0xc1, 0xaf, 0xbd, 0x03, 0x01, 0x13, 0x8a, 0x6b, 0x3a, 0x91, 0x11, 0x41, 0x4f, 0x67, 0xdc, 0xea, 0x97, 0xf2, 0xcf, 0xce,
        0xf0, 0xb4, 0xe6, 0x73, 0x96, 0xac, 0x74, 0x22, 0xe7, 0xad, 0x35, 0x85, 0xe2, 0xf9, 0x37, 0xe8, 0x1c, 0x75, 0xdf, 0x6e,
        0x47, 0xf1, 0x1a, 0x71, 0x1d, 0x29, 0xc5, 0x89, 0x6f, 0xb7, 0x62, 0x0e, 0xaa, 0x18, 0xbe, 0x1b, 0xfc, 0x56, 0x3e, 0x4b,
        0xc6, 0xd2, 0x79, 0x20, 0x9a, 0xdb, 0xc0, 0xfe, 0x78, 0xcd, 0x5a, 0xf4, 0x1f, 0xdd, 0xa8, 0x33, 0x88, 0x07, 0xc7, 0x31,
        0xb1, 0x12, 0x10, 0x59, 0x27, 0x80, 0xec, 0x5f, 0x60, 0x51, 0x7f, 0xa9, 0x19, 0xb5, 0x4a, 0x0d, 0x2d, 0xe5, 0x7a, 0x9f,
        0x93, 0xc9, 0x9c, 0xef, 0xa0, 0xe0, 0x3b, 0x4d, 0xae, 0x2a, 0xf5, 0xb0, 0xc8, 0xeb, 0xbb, 0x3c, 0x83, 0x53, 0x99, 0x61,
        0x17, 0x2b, 0x04, 0x7e, 0xba, 0x77, 0xd6, 0x26, 0xe1, 0x69, 0x14, 0x63, 0x55, 0x21, 0x0c, 0x7d,
    ];
    const RCON: [u8; 10] = [0x01, 0x02, 0x04, 0x08, 0x10, 0x20, 0x40, 0x80, 0x1b, 0x36];

    fn gf_mul(mut a: u8, mut b: u8) -> u8 {
        let mut p = 0u8;
        for _ in 0..8 {
            if (b & 1) != 0 {
                p ^= a;
            }
            let hi = a & 0x80;
            a <<= 1;
            if hi != 0 {
                a ^= 0x1b;
            }
            b >>= 1;
        }
        p
    }

    fn expand_key(key: &[u8; 16]) -> [[u8; 16]; 11] {
        let mut rk = [[0u8; 16]; 11];
        rk[0] = *key;
        for r in 0..10 {
            let prev = rk[r];
            let t = [SBOX[prev[13] as usize] ^ RCON[r], SBOX[prev[14] as usize], SBOX[prev[15] as usize], SBOX[prev[12] as usize]];
            let mut next = [0u8; 16];
            for i in 0..4 {
                next[i] = prev[i] ^ t[i];
            }
            for col in 1..4 {
                for i in 0..4 {
                    next[col * 4 + i] = prev[col * 4 + i] ^ next[(col - 1) * 4 + i];
                }
            }
            rk[r + 1] = next;
        }
        rk
    }

    fn encrypt_block(rk: &[[u8; 16]; 11], block: &[u8; 16]) -> [u8; 16] {
        let mut s = *block;
        for i in 0..16 {
            s[i] ^= rk[0][i];
        }
        for rkey in &rk[1..10] {
            for b in &mut s {
                *b = SBOX[*b as usize];
            }
            s = [s[0], s[5], s[10], s[15], s[4], s[9], s[14], s[3], s[8], s[13], s[2], s[7], s[12], s[1], s[6], s[11]];
            for col in 0..4 {
                let i = col * 4;
                let (a0, a1, a2, a3) = (s[i], s[i + 1], s[i + 2], s[i + 3]);
                s[i] = gf_mul(a0, 2) ^ gf_mul(a1, 3) ^ a2 ^ a3;
                s[i + 1] = a0 ^ gf_mul(a1, 2) ^ gf_mul(a2, 3) ^ a3;
                s[i + 2] = a0 ^ a1 ^ gf_mul(a2, 2) ^ gf_mul(a3, 3);
                s[i + 3] = gf_mul(a0, 3) ^ a1 ^ a2 ^ gf_mul(a3, 2);
            }
            for i in 0..16 {
                s[i] ^= rkey[i];
            }
        }
        for b in &mut s {
            *b = SBOX[*b as usize];
        }
        s = [s[0], s[5], s[10], s[15], s[4], s[9], s[14], s[3], s[8], s[13], s[2], s[7], s[12], s[1], s[6], s[11]];
        for i in 0..16 {
            s[i] ^= rk[10][i];
        }
        s
    }

    fn decrypt_block(rk: &[[u8; 16]; 11], block: &[u8; 16]) -> [u8; 16] {
        let mut s = *block;
        for i in 0..16 {
            s[i] ^= rk[10][i];
        }
        for rkey in rk[1..10].iter().rev() {
            s = [s[0], s[13], s[10], s[7], s[4], s[1], s[14], s[11], s[8], s[5], s[2], s[15], s[12], s[9], s[6], s[3]];
            for b in &mut s {
                *b = INV_SBOX[*b as usize];
            }
            for i in 0..16 {
                s[i] ^= rkey[i];
            }
            for col in 0..4 {
                let i = col * 4;
                let (a0, a1, a2, a3) = (s[i], s[i + 1], s[i + 2], s[i + 3]);
                s[i] = gf_mul(a0, 0x0e) ^ gf_mul(a1, 0x0b) ^ gf_mul(a2, 0x0d) ^ gf_mul(a3, 0x09);
                s[i + 1] = gf_mul(a0, 0x09) ^ gf_mul(a1, 0x0e) ^ gf_mul(a2, 0x0b) ^ gf_mul(a3, 0x0d);
                s[i + 2] = gf_mul(a0, 0x0d) ^ gf_mul(a1, 0x09) ^ gf_mul(a2, 0x0e) ^ gf_mul(a3, 0x0b);
                s[i + 3] = gf_mul(a0, 0x0b) ^ gf_mul(a1, 0x0d) ^ gf_mul(a2, 0x09) ^ gf_mul(a3, 0x0e);
            }
        }
        s = [s[0], s[13], s[10], s[7], s[4], s[1], s[14], s[11], s[8], s[5], s[2], s[15], s[12], s[9], s[6], s[3]];
        for b in &mut s {
            *b = INV_SBOX[*b as usize];
        }
        for i in 0..16 {
            s[i] ^= rk[0][i];
        }
        s
    }

    pub fn cbc_encrypt(key: &[u8; 16], data: &[u8]) -> Vec<u8> {
        let rk = expand_key(key);
        let pad = 16 - (data.len() % 16);
        let mut out = Vec::with_capacity(data.len() + pad);
        let mut prev = [b' '; 16];
        let (chunks, rem) = data.as_chunks::<16>();
        for chunk in chunks {
            let mut blk = [0u8; 16];
            for i in 0..16 {
                blk[i] = chunk[i] ^ prev[i];
            }
            let ct = encrypt_block(&rk, &blk);
            out.extend_from_slice(&ct);
            prev = ct;
        }
        let mut last = [pad as u8; 16];
        last[..rem.len()].copy_from_slice(rem);
        for i in 0..16 {
            last[i] ^= prev[i];
        }
        let ct = encrypt_block(&rk, &last);
        out.extend_from_slice(&ct);
        out
    }

    pub fn cbc_decrypt(key: &[u8; 16], data: &[u8]) -> Option<Vec<u8>> {
        if data.is_empty() || !data.len().is_multiple_of(16) {
            return None;
        }
        let rk = expand_key(key);
        let mut out = Vec::with_capacity(data.len());
        let mut prev = [b' '; 16];
        for ct in data.as_chunks::<16>().0 {
            let mut pt = decrypt_block(&rk, ct);
            for i in 0..16 {
                pt[i] ^= prev[i];
            }
            out.extend_from_slice(&pt);
            prev = *ct;
        }
        let pad = *out.last()? as usize;
        if !(1..=16).contains(&pad) || out.len() < pad {
            return None;
        }
        if out[out.len() - pad..].iter().any(|&b| b != pad as u8) {
            return None;
        }
        out.truncate(out.len() - pad);
        Some(out)
    }
}

fn derive_v11_aes_key(master_key: &str) -> [u8; 16] {
    let pw = crypto::b64url_nopad(&crypto::hmac_sha256(master_key.as_bytes(), b"cca-chromium-os-crypt-password-v1"));
    let mut key = [0u8; 16];
    ring::pbkdf2::derive(
        ring::pbkdf2::PBKDF2_HMAC_SHA1,
        std::num::NonZeroU32::new(1003).unwrap(),
        b"pepper",
        pw.as_bytes(),
        &mut key,
    );
    key
}

fn derive_v10_aes_key(master_key: &str) -> [u8; 16] {
    let pw = crypto::b64url_nopad(&crypto::hmac_sha256(master_key.as_bytes(), b"cca-chromium-os-crypt-password-v1"));
    let mut key = [0u8; 16];
    ring::pbkdf2::derive(
        ring::pbkdf2::PBKDF2_HMAC_SHA1,
        std::num::NonZeroU32::new(1003).unwrap(),
        b"saltysalt",
        pw.as_bytes(),
        &mut key,
    );
    key
}

pub fn encrypt_v11_cookie(master_key: &str, host_key: &str, plaintext: &str) -> Vec<u8> {
    let key = derive_v11_aes_key(master_key);
    let mut body = Vec::with_capacity(32 + plaintext.len());
    body.extend_from_slice(&crypto::sha256(host_key.as_bytes()));
    body.extend_from_slice(plaintext.as_bytes());
    let mut out = b"v11".to_vec();
    out.extend_from_slice(&aes128_test::cbc_encrypt(&key, &body));
    out
}

pub fn decrypt_v11_cookie(master_key: &str, host_key: &str, blob: &[u8]) -> Option<String> {
    let key = if blob.starts_with(b"v11") {
        derive_v11_aes_key(master_key)
    } else if blob.starts_with(b"v10") {
        derive_v10_aes_key(master_key)
    } else {
        return None;
    };
    let pt = aes128_test::cbc_decrypt(&key, &blob[3..])?;
    if pt.len() < 32 || pt[..32] != crypto::sha256(host_key.as_bytes()) {
        return None;
    }
    String::from_utf8(pt[32..].to_vec()).ok()
}

pub fn is_sqlite_jar(udd: &Path) -> bool {
    for rel in ["Default/Cookies", "Default/Network/Cookies"] {
        let p = udd.join(rel);
        if let Ok(mut f) = std::fs::File::open(&p) {
            let mut magic = [0u8; 16];
            if f.read_exact(&mut magic).is_ok() && &magic == b"SQLite format 3\0" {
                return true;
            }
        }
    }
    false
}

mod sqlite_test {
    use std::ffi::{c_char, c_int, c_void, CStr, CString};
    use std::path::Path;
    use std::ptr;
    use std::sync::OnceLock;

    pub const SQLITE_OK: c_int = 0;
    pub const SQLITE_ROW: c_int = 100;
    pub const SQLITE_DONE: c_int = 101;
    const SQLITE_OPEN_READONLY: c_int = 0x0000_0001;
    const SQLITE_OPEN_READWRITE: c_int = 0x0000_0002;
    const SQLITE_OPEN_CREATE: c_int = 0x0000_0004;

    pub struct Api {
        pub open_v2: unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int,
        pub close_v2: unsafe extern "C" fn(*mut c_void) -> c_int,
        pub exec: unsafe extern "C" fn(*mut c_void, *const c_char, *const c_void, *mut c_void, *mut *mut c_char) -> c_int,
        pub prepare_v2: unsafe extern "C" fn(*mut c_void, *const c_char, c_int, *mut *mut c_void, *mut *const c_char) -> c_int,
        pub step: unsafe extern "C" fn(*mut c_void) -> c_int,
        pub finalize: unsafe extern "C" fn(*mut c_void) -> c_int,
        pub bind_int64: unsafe extern "C" fn(*mut c_void, c_int, i64) -> c_int,
        pub bind_text: unsafe extern "C" fn(*mut c_void, c_int, *const c_char, c_int, isize) -> c_int,
        pub bind_blob: unsafe extern "C" fn(*mut c_void, c_int, *const c_void, c_int, isize) -> c_int,
        pub column_int64: unsafe extern "C" fn(*mut c_void, c_int) -> i64,
        pub column_text: unsafe extern "C" fn(*mut c_void, c_int) -> *const u8,
        pub column_blob: unsafe extern "C" fn(*mut c_void, c_int) -> *const c_void,
        pub column_bytes: unsafe extern "C" fn(*mut c_void, c_int) -> c_int,
    }

    static API: OnceLock<Api> = OnceLock::new();

    pub fn api() -> &'static Api {
        API.get_or_init(|| {
            let soname = if cfg!(target_os = "macos") { c"/usr/lib/libsqlite3.dylib" } else { c"libsqlite3.so.0" };
            // SAFETY: 只读加载系统自带的 libsqlite3 动态库
            let h = unsafe { libc::dlopen(soname.as_ptr(), libc::RTLD_LAZY) };
            assert!(!h.is_null(), "dlopen libsqlite3 失败");
            unsafe fn sym<T: Copy>(h: *mut c_void, name: &CStr) -> T {
                // SAFETY: 符号均属 SQLite3 标准 C ABI
                let p = unsafe { libc::dlsym(h, name.as_ptr()) };
                assert!(!p.is_null(), "缺少符号 {:?}", name);
                // SAFETY: 函数指针转换
                unsafe { std::mem::transmute_copy(&p) }
            }
            // SAFETY: 同上
            unsafe {
                Api {
                    open_v2: sym(h, c"sqlite3_open_v2"),
                    close_v2: sym(h, c"sqlite3_close_v2"),
                    exec: sym(h, c"sqlite3_exec"),
                    prepare_v2: sym(h, c"sqlite3_prepare_v2"),
                    step: sym(h, c"sqlite3_step"),
                    finalize: sym(h, c"sqlite3_finalize"),
                    bind_int64: sym(h, c"sqlite3_bind_int64"),
                    bind_text: sym(h, c"sqlite3_bind_text"),
                    bind_blob: sym(h, c"sqlite3_bind_blob"),
                    column_int64: sym(h, c"sqlite3_column_int64"),
                    column_text: sym(h, c"sqlite3_column_text"),
                    column_blob: sym(h, c"sqlite3_column_blob"),
                    column_bytes: sym(h, c"sqlite3_column_bytes"),
                }
            }
        })
    }

    pub struct Conn(*mut c_void);

    impl Conn {
        pub fn open_rw(path: &Path) -> Conn {
            let api = api();
            let cpath = CString::new(path.to_string_lossy().as_bytes()).expect("路径无 NUL");
            let mut db = ptr::null_mut();
            // SAFETY: 标准 sqlite3_open_v2
            let rc = unsafe { (api.open_v2)(cpath.as_ptr(), &mut db, SQLITE_OPEN_READWRITE | SQLITE_OPEN_CREATE, ptr::null()) };
            assert_eq!(rc, SQLITE_OK, "sqlite3_open_v2 rw 失败: {}", path.display());
            Conn(db)
        }

        pub fn open_ro(path: &Path) -> Option<Conn> {
            let api = api();
            let cpath = CString::new(path.to_string_lossy().as_bytes()).ok()?;
            let mut db = ptr::null_mut();
            // SAFETY: 标准 sqlite3_open_v2
            let rc = unsafe { (api.open_v2)(cpath.as_ptr(), &mut db, SQLITE_OPEN_READONLY, ptr::null()) };
            if rc != SQLITE_OK || db.is_null() {
                if !db.is_null() {
                    // SAFETY: 关闭句柄
                    unsafe { (api.close_v2)(db) };
                }
                return None;
            }
            Some(Conn(db))
        }

        pub fn exec(&self, sql: &str) {
            let csql = CString::new(sql).expect("SQL 无 NUL");
            // SAFETY: 标准 sqlite3_exec
            let rc = unsafe { (api().exec)(self.0, csql.as_ptr(), ptr::null(), ptr::null_mut(), ptr::null_mut()) };
            assert_eq!(rc, SQLITE_OK, "sqlite3_exec 失败: {sql}");
        }

        pub fn prepare(&self, sql: &str) -> Stmt {
            let csql = CString::new(sql).expect("SQL 无 NUL");
            let mut st = ptr::null_mut();
            // SAFETY: 标准 sqlite3_prepare_v2
            let rc = unsafe { (api().prepare_v2)(self.0, csql.as_ptr(), csql.as_bytes().len() as c_int, &mut st, ptr::null_mut()) };
            assert_eq!(rc, SQLITE_OK, "sqlite3_prepare_v2 失败: {sql}");
            Stmt(st)
        }
    }

    impl Drop for Conn {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: 关闭数据库
                unsafe { (api().close_v2)(self.0) };
            }
        }
    }

    pub struct Stmt(*mut c_void);

    impl Stmt {
        pub fn bind_i64(&self, idx: c_int, v: i64) {
            // SAFETY: 绑定整数
            assert_eq!(unsafe { (api().bind_int64)(self.0, idx, v) }, SQLITE_OK);
        }

        pub fn bind_str(&self, idx: c_int, s: &str) {
            let ptr = if s.is_empty() { c"".as_ptr() } else { s.as_ptr().cast::<c_char>() };
            // SAFETY: SQLITE_TRANSIENT (-1) 立即拷贝
            assert_eq!(unsafe { (api().bind_text)(self.0, idx, ptr, s.len() as c_int, -1) }, SQLITE_OK);
        }

        pub fn bind_bytes(&self, idx: c_int, b: &[u8]) {
            let ptr = if b.is_empty() { ptr::null() } else { b.as_ptr().cast::<c_void>() };
            // SAFETY: SQLITE_TRANSIENT (-1) 立即拷贝
            assert_eq!(unsafe { (api().bind_blob)(self.0, idx, ptr, b.len() as c_int, -1) }, SQLITE_OK);
        }

        pub fn step(&self) -> c_int {
            // SAFETY: 单步执行
            unsafe { (api().step)(self.0) }
        }

        pub fn col_i64(&self, col: c_int) -> i64 {
            // SAFETY: 当前在 SQLITE_ROW
            unsafe { (api().column_int64)(self.0, col) }
        }

        pub fn col_str(&self, col: c_int) -> String {
            let api = api();
            // SAFETY: 当前在 SQLITE_ROW
            let p = unsafe { (api.column_text)(self.0, col) };
            if p.is_null() {
                return String::new();
            }
            // SAFETY: 同列字节数
            let n = unsafe { (api.column_bytes)(self.0, col) }.max(0) as usize;
            // SAFETY: 有效字节切片
            String::from_utf8_lossy(unsafe { std::slice::from_raw_parts(p, n) }).into_owned()
        }

        pub fn col_bytes(&self, col: c_int) -> Vec<u8> {
            let api = api();
            // SAFETY: 当前在 SQLITE_ROW
            let p = unsafe { (api.column_blob)(self.0, col) };
            // SAFETY: 同列字节数
            let n = unsafe { (api.column_bytes)(self.0, col) }.max(0) as usize;
            if p.is_null() || n == 0 {
                return Vec::new();
            }
            // SAFETY: 有效字节切片
            unsafe { std::slice::from_raw_parts(p.cast::<u8>(), n) }.to_vec()
        }
    }

    impl Drop for Stmt {
        fn drop(&mut self) {
            if !self.0.is_null() {
                // SAFETY: 释放语句
                unsafe { (api().finalize)(self.0) };
            }
        }
    }
}

/// 把明文 Cookie 数组用 `master_key` 按 Chromium M159+ `v11`（`pepper` + `SHA256(host_key)` 前缀）写入 SQLite `Default/Cookies`
pub fn write_sqlite_jar(udd: &Path, master_key: &str, cookies: &[Obj]) {
    let default_dir = udd.join("Default");
    std::fs::create_dir_all(&default_dir).expect("建 Default");
    let db_path = default_dir.join("Cookies");
    let _ = std::fs::remove_file(&db_path);
    let conn = sqlite_test::Conn::open_rw(&db_path);
    fsx::chmod(&db_path, 0o600);
    conn.exec(
        "CREATE TABLE meta(key LONGVARCHAR NOT NULL UNIQUE PRIMARY KEY, value LONGVARCHAR);\
         INSERT INTO meta VALUES ('version', '24');\
         INSERT INTO meta VALUES ('last_compatible_version', '24');\
         CREATE TABLE cookies(\
             creation_utc INTEGER NOT NULL,\
             host_key TEXT NOT NULL,\
             top_frame_site_key TEXT NOT NULL,\
             name TEXT NOT NULL,\
             value TEXT NOT NULL,\
             encrypted_value BLOB NOT NULL,\
             path TEXT NOT NULL,\
             expires_utc INTEGER NOT NULL,\
             is_secure INTEGER NOT NULL,\
             is_httponly INTEGER NOT NULL,\
             last_access_utc INTEGER NOT NULL,\
             has_expires INTEGER NOT NULL,\
             is_persistent INTEGER NOT NULL,\
             priority INTEGER NOT NULL,\
             samesite INTEGER NOT NULL,\
             source_scheme INTEGER NOT NULL,\
             source_port INTEGER NOT NULL,\
             last_update_utc INTEGER NOT NULL,\
             source_type INTEGER NOT NULL DEFAULT 0,\
             has_cross_site_ancestor INTEGER NOT NULL DEFAULT 0\
         );\
         CREATE UNIQUE INDEX cookies_unique_index ON cookies(\
             host_key, top_frame_site_key, has_cross_site_ancestor, name, path, source_scheme, source_port\
         );",
    );
    let now_cr = ((now() + CHROMIUM_EPOCH_DELTA_SECS) * 1_000_000.0).round() as i64;
    for (idx, c) in cookies.iter().enumerate() {
        let s = |k: &str| c.get(k).and_then(Value::as_str).unwrap_or("");
        let name = s("name");
        let domain = s("domain");
        let value = s("value");
        let path_v = {
            let p = s("path");
            if p.is_empty() {
                "/"
            } else {
                p
            }
        };
        let expires = c.get("expires").and_then(Value::as_f64).unwrap_or(-1.0);
        let (expires_utc, has_expires, is_persistent) = if expires > 0.0 {
            (((expires + CHROMIUM_EPOCH_DELTA_SECS) * 1_000_000.0).round() as i64, 1i64, 1i64)
        } else {
            (0i64, 0i64, 0i64)
        };
        let secure = c.get("secure").and_then(Value::as_bool).unwrap_or(false);
        let httponly = c.get("httpOnly").and_then(Value::as_bool).unwrap_or(false);
        let samesite = match s("sameSite") {
            "None" => 0,
            "Lax" => 1,
            "Strict" => 2,
            _ => -1,
        };
        let priority = match s("priority") {
            "Low" => 0,
            "High" => 2,
            _ => 1,
        };
        let source_scheme = match s("sourceScheme") {
            "NonSecure" => 1,
            "Secure" => 2,
            _ => {
                if secure {
                    2
                } else {
                    1
                }
            }
        };
        let source_port = c.get("sourcePort").and_then(Value::as_i64).unwrap_or(if secure { 443 } else { 80 });
        let (top_site, cross) = match c.get("partitionKey").and_then(Value::as_obj) {
            Some(pk) => (
                pk.get("topLevelSite").and_then(Value::as_str).unwrap_or("").trim_end_matches('/').to_string(),
                i64::from(pk.get("hasCrossSiteAncestor").and_then(Value::as_bool).unwrap_or(false)),
            ),
            None => (String::new(), 0i64),
        };
        let enc = encrypt_v11_cookie(master_key, domain, value);
        let st = conn.prepare(
            "INSERT OR REPLACE INTO cookies(\
                creation_utc, host_key, top_frame_site_key, name, value, encrypted_value, path, expires_utc,\
                is_secure, is_httponly, last_access_utc, has_expires, is_persistent, priority, samesite,\
                source_scheme, source_port, last_update_utc, source_type, has_cross_site_ancestor\
             ) VALUES (?1,?2,?3,?4,'',?5,?6,?7,?8,?9,?10,?11,?12,?13,?14,?15,?16,?17,0,?18)",
        );
        let ts = now_cr + idx as i64;
        st.bind_i64(1, ts);
        st.bind_str(2, domain);
        st.bind_str(3, &top_site);
        st.bind_str(4, name);
        st.bind_bytes(5, &enc);
        st.bind_str(6, path_v);
        st.bind_i64(7, expires_utc);
        st.bind_i64(8, i64::from(secure));
        st.bind_i64(9, i64::from(httponly));
        st.bind_i64(10, ts);
        st.bind_i64(11, has_expires);
        st.bind_i64(12, is_persistent);
        st.bind_i64(13, priority);
        st.bind_i64(14, samesite);
        st.bind_i64(15, source_scheme);
        st.bind_i64(16, source_port);
        st.bind_i64(17, ts);
        st.bind_i64(18, cross);
        assert_eq!(st.step(), sqlite_test::SQLITE_DONE);
    }
}

/// 用 `master_key` 读取 SQLite `Default/Cookies`（或 `Default/Network/Cookies`）中能解开且未过期的 Cookie
pub fn read_sqlite_jar(udd: &Path, master_key: &str) -> Vec<Obj> {
    let db_path = ["Default/Cookies", "Default/Network/Cookies"].into_iter().map(|r| udd.join(r)).find(|p| p.is_file());
    let Some(db_path) = db_path else { return Vec::new() };
    if !is_sqlite_jar(udd) {
        return Vec::new();
    }
    let Some(conn) = sqlite_test::Conn::open_ro(&db_path) else { return Vec::new() };
    let st = conn.prepare(
        "SELECT host_key, top_frame_site_key, name, value, encrypted_value, path, expires_utc, is_secure, is_httponly,\
                has_expires, priority, samesite, source_scheme, source_port, has_cross_site_ancestor \
         FROM cookies ORDER BY creation_utc ASC",
    );
    let now_s = now();
    let mut out = Vec::new();
    while st.step() == sqlite_test::SQLITE_ROW {
        let host_key = st.col_str(0);
        let top_site = st.col_str(1);
        let name = st.col_str(2);
        let plain_col = st.col_str(3);
        let enc = st.col_bytes(4);
        let path_v = st.col_str(5);
        let expires_utc = st.col_i64(6);
        let is_secure = st.col_i64(7) != 0;
        let is_httponly = st.col_i64(8) != 0;
        let has_expires = st.col_i64(9) != 0;
        let priority = match st.col_i64(10) {
            0 => "Low",
            2 => "High",
            _ => "Medium",
        };
        let samesite = match st.col_i64(11) {
            0 => "None",
            1 => "Lax",
            2 => "Strict",
            _ => "",
        };
        let source_scheme = match st.col_i64(12) {
            1 => "NonSecure",
            2 => "Secure",
            _ => "Unset",
        };
        let source_port = st.col_i64(13);
        let cross = st.col_i64(14) != 0;

        let expires = if has_expires && expires_utc > 0 {
            let u = (expires_utc as f64) / 1_000_000.0 - CHROMIUM_EPOCH_DELTA_SECS;
            if u <= now_s {
                continue;
            }
            u
        } else {
            -1.0
        };
        let value = if !enc.is_empty() {
            let Some(v) = decrypt_v11_cookie(master_key, &host_key, &enc) else { continue };
            v
        } else if !plain_col.is_empty() {
            plain_col
        } else {
            continue;
        };

        let mut o = Obj::new();
        o.insert("name", name);
        o.insert("value", value);
        o.insert("domain", host_key);
        o.insert("path", if path_v.is_empty() { "/".to_string() } else { path_v });
        o.insert("expires", expires);
        o.insert("httpOnly", is_httponly);
        o.insert("secure", is_secure);
        if !samesite.is_empty() {
            o.insert("sameSite", samesite);
        }
        o.insert("priority", priority);
        o.insert("sourceScheme", source_scheme);
        o.insert("sourcePort", source_port);
        if !top_site.is_empty() {
            o.insert("partitionKey", obj! { "topLevelSite" => top_site, "hasCrossSiteAncestor" => cross });
        }
        out.push(o);
    }
    out
}
