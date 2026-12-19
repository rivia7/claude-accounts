//! 一个账号的浏览器的授权（docs/dev/browser.md「内核自己验授权」）：授权网关给「哪个 Team、哪个账号、什么样的电脑」签一小份，CCA-Chromium
//! 打开以前自己验。拿到安装包的人绕过 cca，也只开得了网关签过的那几份配置。
//!
//! - [`fixed_text`]：配置里网站看得到、每次打开都一样的那些（种子、芯片、核数、屏幕、显卡……，`identity::fixed_part`），写成一段 JSON 文字。
//!   内核先对它的原文算摘要，和授权里的对得上再用；每次打开都可能变的（出口 IP、时区、语言、系统和 Chrome 的小版本、标题栏的字）不在里面。
//! - 网关只看得到摘要。原文里掺着一段从 Team 的随机数算出来的盐：种子只有 31 位，没有盐的话猜得回来。几台设备用同一份配置，算出来是同一个摘要，
//!   网关那边只算一份。
//! - 拿到的存在 `browser.json` 的 `license` 里，以后打开不用联网；换了配置、换了 Team 才要再拿。里面没有到期日：启用过的，套餐到期以后照常打得开。
//!
//! 原文和要签的字节的写法，定了就不改：内核照它验（cca-browser 仓库的 `cca_license.cc`），`tests/kit/spec.rs` 照文档另写了一份。

use super::{identity, RECORD};
use crate::cmd::hub::hex32;
use crate::cmd::team::commercial::{
    commercial_post, commercial_pubkey, gateway_fault, hex64_ok, verify_raw_ed25519, AccountBrowserAccess,
};
use crate::core::base::Lock;
use crate::core::model::adir;
use crate::dict;
use crate::py::base64::b64encode;
use crate::py::fs::{load_quiet, save_json};
use crate::py::hash::{from_hex, hmac_sha256, sha256_hex, to_hex};
use crate::py::obj::{Dict, V};
use crate::py::{json, path, R};
use ring::signature::Ed25519KeyPair;

const NS: &str = "cca-identity-license-v1";
const DEV_NS: &str = "cca-kernel-dev-license-v1";
/// 这一版 cca 写得出第几版的授权（向网关要安装包时带上：要得更高的内核不给它装）
pub const LEVEL: i64 = 1;
/// 内核的 Info.plist 里写着它要第几版授权的那一项；没有的是以前不验的
pub const PLIST_KEY: &str = "CCALicense";

/// 网关签的一份
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct License {
    pub tid: String,
    /// 账号的编号（`profile_pid`）：网关反推不出邮箱
    pub pid: String,
    /// 那段原文的 SHA-256
    pub cfg: String,
    pub iat: i64,
    /// 裸的 64 字节 Ed25519，base64
    pub sig: String,
}

impl License {
    fn signing_bytes(&self) -> Vec<u8> {
        format!("{NS}\0{}\0{}\0{}\0{}", self.tid, self.pid, self.cfg, self.iat).into_bytes()
    }

    pub fn sign(kp: &Ed25519KeyPair, tid: &str, pid: &str, cfg: &str, iat: i64) -> Option<License> {
        if !hex32(tid) || !hex32(pid) || !hex64_ok(cfg) {
            return None;
        }
        let mut l = License { tid: tid.into(), pid: pid.into(), cfg: cfg.into(), iat, sig: String::new() };
        l.sig = b64encode(kp.sign(&l.signing_bytes()).as_ref());
        Some(l)
    }

    pub fn from_dict(d: &Dict) -> Option<License> {
        let text = |k: &str| d.str(k).map(|s| s.to_string());
        Some(License {
            tid: text("tid").filter(|s| hex32(s))?,
            pid: text("pid").filter(|s| hex32(s))?,
            cfg: text("cfg").filter(|s| hex64_ok(s))?,
            iat: d.get("iat")?.as_int().filter(|n| *n > 0)?,
            sig: text("sig").filter(|s| !s.is_empty() && s.len() <= 128)?,
        })
    }

    pub fn verify_with(&self, gateway_pub: &str) -> bool {
        verify_raw_ed25519(gateway_pub, &self.signing_bytes(), &self.sig)
    }

    pub fn to_dict(&self) -> Dict {
        dict! {
            "v" => LEVEL, "tid" => self.tid.as_str(), "pid" => self.pid.as_str(), "cfg" => self.cfg.as_str(), "iat" => self.iat,
            "sig" => self.sig.as_str(),
        }
    }
}

/// 开发者许可（放在身份文件的 `license.dev` 里）：维护者给自己的一台 Mac 签的，那台上什么配置都开得了。不经过 cca 的 cca-browser、
/// 内核的冒烟测试用它。`host` 是 [`host_digest`]；内核认维护者的公钥
pub fn dev_license(kp: &Ed25519KeyPair, name: &str, host: &str, iat: i64) -> Option<Dict> {
    if name.trim().is_empty() || name.chars().any(char::is_control) || !hex64_ok(host) {
        return None;
    }
    let sig = b64encode(kp.sign(format!("{DEV_NS}\0{name}\0{host}\0{iat}").as_bytes()).as_ref());
    Some(dict! { "name" => name, "host" => host, "iat" => iat, "sig" => sig.as_str() })
}

/// 这台 Mac 在开发者许可里的写法：硬件编号（大写的 UUID）的 SHA-256。内核自己算出来的是同一个
#[cfg(target_os = "macos")]
pub fn host_digest() -> Option<String> {
    let mut id = [0u8; 16];
    let wait = libc::timespec { tv_sec: 5, tv_nsec: 0 };
    // SAFETY: id 正好是 uuid_t 的 16 个字节，wait 在调用期间一直有效
    (unsafe { libc::gethostuuid(id.as_mut_ptr(), &wait) } == 0).then(|| uuid_digest(&id))
}

#[cfg(not(target_os = "macos"))]
pub fn host_digest() -> Option<String> {
    None
}

#[cfg_attr(not(target_os = "macos"), allow(dead_code))]
fn uuid_digest(id: &[u8; 16]) -> String {
    let h = to_hex(id).to_uppercase();
    sha256_hex([&h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]].join("-").as_bytes())
}

/// 掺进原文里的盐：Team 的每台设备算出来一样，网关没有 Team 的随机数、算不出来
pub fn salt_of(team_salt: &str, pid: &str) -> Option<String> {
    let key = from_hex(&team_salt.split_whitespace().collect::<String>()).filter(|k| !k.is_empty())?;
    Some(to_hex(hmac_sha256(&key, format!("cca-identity-salt-v1\0{pid}").as_bytes()).get(..16)?))
}

/// 授权管的那一段原文
pub fn fixed_text(fp: &Dict, salt: &str) -> String {
    let d = dict! { "salt" => salt };
    for (k, v) in identity::fixed_part(fp).items() {
        d.set(&*k, v);
    }
    json::dumps(&V::Dict(d), json::Fmt::new().utf8().compact())
}

/// 这个账号现在这份配置要什么样的授权
#[derive(Clone)]
pub struct Want {
    pub fixed: String,
    pub cfg: String,
    access: AccountBrowserAccess,
}

impl Want {
    /// Team 的配置不完整（没有随机数）的是 None
    pub fn of(access: &AccountBrowserAccess, fp: &Dict) -> Option<Want> {
        let fixed = fixed_text(fp, &salt_of(&access.salt, &access.pid)?);
        let cfg = sha256_hex(fixed.as_bytes());
        Some(Want { fixed, cfg, access: access.clone() })
    }

    fn fits(&self, l: &License) -> bool {
        l.tid == self.access.tid && l.pid == self.access.pid && l.cfg == self.cfg && l.verify_with(&commercial_pubkey())
    }

    /// 手里已经有的（`browser.json` 的 `license`）：每次都重新核对签名
    pub fn held(&self, rec: &Dict) -> Option<License> {
        rec.dict("license").and_then(|d| License::from_dict(&d)).filter(|l| self.fits(l))
    }

    /// 向网关要一份，存进这个账号的记录。联网：别拿着锁调。没要到时是（原因码，原因）
    pub fn get(&self, key: &str) -> R<Result<(), (&'static str, String)>> {
        let a = &self.access;
        let (Some(grant), Some(seat)) = (&a.grant, &a.seat) else {
            return Ok(Err((
                "browser_license",
                format!("这台设备在「{}」里的凭证不完整：先运行 cca team sync 同步一次", a.team_name),
            )));
        };
        if a.endpoint.is_empty() {
            return Ok(Err((
                "browser_license",
                format!(
                    "「{}」是离线激活的，还没和授权网关连过：请它的管理员联网运行一次 cca team activate {} --free，现在的套餐不变",
                    a.team_name,
                    a.tid.get(..8).unwrap_or(&a.tid)
                ),
            )));
        }
        let req = dict! {
            "tid" => a.tid.as_str(), "pid" => a.pid.as_str(), "cfg" => self.cfg.as_str(), "grant" => grant.to_dict(), "seat" => seat.to_dict(),
        };
        if let Some(adm) = load_quiet(&crate::core::team::team_path(&a.tid, "admins.json")).and_then(|v| v.as_dict()) {
            req.set("admins", adm);
        }
        let (code, j) = commercial_post(&a.endpoint, &a.pins, "v1/browser/license", Some(&a.id_key_path), &req, 15)?;
        if code != 200 {
            let (_, why) = gateway_fault(code, &j);
            let code = if code == 402 { "browser_quota" } else { "browser_license" };
            return Ok(Err((code, format!("没拿到这个账号的浏览器授权：{why}"))));
        }
        let Some(got) = j.dict("license").and_then(|d| License::from_dict(&d)).filter(|l| self.fits(l)) else {
            return Ok(Err(("browser_license", "授权网关给的授权核对不上，没有用：过会儿再试".into())));
        };
        let _lock = Lock::acquire()?;
        let file = path::join(&adir(key), RECORD);
        if let Some(rec) = load_quiet(&file).and_then(|v| v.as_dict()) {
            rec.set("license", got.to_dict());
            save_json(&file, &V::Dict(rec), Some(0o600), false)?;
        }
        Ok(Ok(()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::team::commercial::load_ed25519_keypair;

    const TID: &str = "45391bb0e9129a8a817e3e03219a08a8";
    const PID: &str = "0123456789abcdef0123456789abcdef";

    fn fp() -> Dict {
        dict! {
            "seed" => 987_654_321, "os" => "macos", "brand" => "Chrome", "chip" => "Apple M3 Pro", "hardware_concurrency" => 12,
            "device_memory" => 8, "screen_width" => 1512, "screen_height" => 982, "device_scale_factor" => 2.0, "storage_quota_gb" => 512,
            "webgl_renderer" => "ANGLE (Apple, ANGLE Metal Renderer: Apple M3 Pro, Unspecified Version)",
        }
    }

    #[test]
    fn the_text_and_the_signed_bytes_never_change() {
        // 内核（C++）和 tests/kit/spec.rs 照同样的数据核对：改了这里的任何一个字，发出去的授权就都对不上了
        let salt = salt_of(&"ab".repeat(32), PID).expect("有随机数");
        assert_eq!(salt, SALT);
        let text = fixed_text(&fp(), &salt);
        assert_eq!(text, TEXT);
        let (kp, public) = load_ed25519_keypair(&"11".repeat(32)).expect("种子");
        let l = License::sign(&kp, TID, PID, &sha256_hex(text.as_bytes()), 1_766_000_000).expect("签得出");
        assert_eq!((l.cfg.as_str(), l.sig.as_str()), (CFG, SIG));
        assert!(l.verify_with(&public));
        assert_eq!(License::from_dict(&l.to_dict()), Some(l.clone()));
        // 换了账号、换了 Team、换了配置都对不上
        for other in [
            License { pid: TID.into(), ..l.clone() },
            License { tid: PID.into(), ..l.clone() },
            License { cfg: "0".repeat(64), ..l.clone() },
            License { iat: l.iat + 1, ..l.clone() },
        ] {
            assert!(!other.verify_with(&public));
        }
    }

    #[test]
    fn a_developer_licence_is_for_one_mac() {
        let (kp, public) = load_ed25519_keypair(&"11".repeat(32)).expect("种子");
        let host = "c0".repeat(32);
        let d = dev_license(&kp, "test mac", &host, 1_766_000_000).expect("签得出");
        // 内核的 tests/verify_license.cc 照同样的数据核对
        let sig = "hCk3Vy67iAHIt6Ize/uflYJ8tP6XR4vh6bzOt0kGcqQCxfo1ZyhJrZNEgF8C9yJU0AYgC00H3VnSc7olNV/rBQ==";
        assert_eq!(d.str("sig").as_deref(), Some(sig));
        let text = format!("cca-kernel-dev-license-v1\0test mac\0{host}\01766000000");
        assert!(verify_raw_ed25519(&public, text.as_bytes(), sig));
        for (name, host) in [("", host.as_str()), ("a\0b", &host), ("test mac", "c0")] {
            assert!(dev_license(&kp, name, host, 1).is_none(), "{name:?}");
        }
        // SHA-256("00112233-4455-6677-8899-AABBCCDDEEFF")
        let id = std::array::from_fn(|i| (i * 17) as u8);
        assert_eq!(uuid_digest(&id), sha256_hex(b"00112233-4455-6677-8899-AABBCCDDEEFF"));
    }

    #[test]
    fn only_what_sites_see_counts() {
        let text = |f: &dyn Fn(&Dict)| {
            let d = fp();
            f(&d);
            fixed_text(&d, "00")
        };
        let same = text(&|_| {});
        // 会跟着时间、出口变的不算：系统和 Chrome 的小版本、经纬度、锁不锁版本
        assert_eq!(same, text(&|d| d.set("os_version", "27.1.0")));
        assert_eq!(same, text(&|d| d.set("brand_version", "159.0.8154.99")));
        assert_eq!(same, text(&|d| d.set("latitude", 1.5)));
        for (k, v) in [
            ("seed", V::Int(5)),
            ("hardware_concurrency", V::Int(8)),
            ("screen_width", V::Int(1728)),
            ("canvas_noise", V::Bool(true)),
        ] {
            let changed = text(&|d| {
                d.set("anti_tamper_mode", false);
                d.set(k, v.clone());
            });
            assert_ne!(changed, text(&|d| d.set("anti_tamper_mode", false)), "{k}");
        }
    }

    const SALT: &str = "5b73e53a33f56f6a2be22e6bd626efb7";
    const TEXT: &str = concat!(
        r#"{"salt":"5b73e53a33f56f6a2be22e6bd626efb7","seed":987654321,"platform":"macos","brand":"Chrome","#,
        r#""hardware_concurrency":12,"device_memory":8,"screen_width":1512,"screen_height":982,"device_scale_factor":2.0,"#,
        r#""storage_quota_gb":512,"canvas_noise":false,"audio_noise":false,"client_rects_noise":false,"fonts_noise":false,"#,
        r#""webgl_spoof":true,"anti_tamper_mode":true,"avail_top":38,"color_depth":30,"webgl_vendor":"Google Inc. (Apple)","#,
        r#""webgl_renderer":"ANGLE (Apple, ANGLE Metal Renderer: Apple M3 Pro, Unspecified Version)","webgpu_vendor":"apple","#,
        r#""webgpu_architecture":"metal-3"}"#,
    );
    const CFG: &str = "c3f6f55dc0869ff60cec1914d8ed3120fa4b3dc894504145311139818d02c027";
    const SIG: &str = "qwtYrrSll7q8ei6Zppotifj9h6W0kn/miSZU+bEE4ZQuNPI9ujiEOeHrsWBLYDLh7KmYMjh7RPT7F2Gamj+IBQ==";
}
