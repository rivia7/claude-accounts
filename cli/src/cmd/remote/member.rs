//! Team 里的设备接进共享给它的会话（share.rs）：两头算得出同一把密钥，握手前再互相证明一次。
//!
//! 共享给 Team 里的设备不用配对码：密钥由 Team 的盐、这次共享的随机数（`seed`，服务器转交）和两台设备的指纹算出来
//! （`share_secret`），两头各算各的。服务器没有盐，算不出来；可是盐全 Team 都有、管理员也有，光凭它的话别的成员能冒充、
//! 管着服务器的管理员能旁听。所以照常握手之前先走一段：两头各出一把只用这一次的 X25519 密钥，用自己的设备密钥
//! （Ed25519，公钥登记在 Team 的服务器上）签名，算出来的掺进密钥里，再照常握手（crypto.rs 的 `Channel`）。
//!
//! - 接入方 → 宿主：`CR 04 版本 共享的编号(16) xv(32) 签名(64)`
//! - 宿主 → 接入方：`CR 05 版本 xh(32) 签名(64)`
//!
//! 签的是 `cca-remote/v1/member\0` 加 `viewer\0`（宿主的是 `host\0`）、版本、共享和会话的编号、两台设备的指纹、xv（宿主的再加
//! xh）：换一个会话、换一对设备、重放旧的都对不上。格式在 server/README.md「会话共享」，tests/kit/spec.rs 照它独立实现了一遍。
//!
//! 谁是谁（指纹、名字、公钥）是 Team 的服务器说的：信它的设备清单，和 Team 别的地方一样。

use super::crypto::{Channel, Once, VER};
use super::peers::Peer;
use super::relay::{self, read_exact_or, refuse, Server, HOST_WAIT, REFUSE_SHARE, REFUSE_VERSION};
use crate::cmd::team::commercial::{sign_with_keyfile, verify_raw_ed25519};
use crate::py::base64::{b64decode, b64encode};
use crate::py::hash::{from_hex, hmac_sha256};
use crate::py::time::monotonic;
use crate::server::sshsig;
use std::io::{self, Write};
use std::net::TcpStream;
use std::time::Duration;

/// 签名的用途（写在签的东西最前面）
const NS: &str = "cca-remote/v1/member";
const KNOCK_LEN: usize = 116;
const ANSWER_LEN: usize = 100;

/// 共享给 Team 里一台设备（fpm）的那把密钥：fph 是宿主那台设备。seed 是 32 个十六进制字符，不是的话 None
pub fn share_secret(salt: &str, seed: &str, fph: &str, fpm: &str) -> Option<[u8; 32]> {
    let seed = from_hex(seed).filter(|s| s.len() == 16)?;
    let k = hmac_sha256(salt.as_bytes(), b"cca-remote/v1/share");
    Some(hmac_sha256(&k, &[b"member\0", &seed[..], fph.as_bytes(), b"\0", fpm.as_bytes(), b"\0"].concat()))
}

/// 公钥那一行（`ssh-ed25519 AAAA…`）是不是这个指纹的
pub fn key_is(key: &str, fp: &str) -> bool {
    sshsig::key_blob(key).is_some_and(|b| sshsig::key_fp(&b) == fp)
}

/// 这一次是哪个共享、哪个会话、谁和谁
struct At<'a> {
    pid: &'a str,
    sid: &'a str,
    fph: &'a str,
    fpm: &'a str,
}

impl At<'_> {
    /// 签的那一串（前面还有 `NS\0`）；编号不是 32 个十六进制字符是 None
    fn text(&self, role: &str, xs: &[&[u8]]) -> Option<Vec<u8>> {
        let id = |s: &str| from_hex(s).filter(|x| x.len() == 16);
        let (pid, sid) = (id(self.pid)?, id(self.sid)?);
        let head = [role.as_bytes(), b"\0", &[VER], &pid, &sid, self.fph.as_bytes(), b"\0", self.fpm.as_bytes(), b"\0"].concat();
        Some([&head[..], &xs.concat()].concat())
    }
}

/// 用这台机器在 srv 上的设备密钥签名（64 个字节）
fn signed(srv: &Server, text: &[u8]) -> io::Result<Vec<u8>> {
    let made = match sign_with_keyfile(&srv.cfg().at("key").py_str(), NS, text) {
        Ok(s) => s,
        Err(e) => {
            e.swallowed(); // 密钥文件读不了、签名的程序起不来：下面照没签成说
            None
        }
    };
    let raw = made.and_then(|s| b64decode(&s, true).ok()).filter(|s| s.len() == 64);
    raw.ok_or_else(|| io::Error::other("这台机器在 Team 里的设备密钥签不了名"))
}

fn verified(key: &str, text: &[u8], sig: &[u8]) -> bool {
    verify_raw_ed25519(key, &[NS.as_bytes(), b"\0", text].concat(), &b64encode(sig))
}

fn odd() -> io::Error {
    io::Error::other("会话的编号不对")
}

/// 接入方的握手（经服务器接到共享给这台设备的会话）：peer 是宿主那台设备，key 是它的公钥，p 是 `share_secret` 给的
pub fn handshake_viewer(s: &mut TcpStream, srv: &Server, peer: &Peer, key: &str, p: &[u8], sid: &str) -> io::Result<Channel> {
    let end = monotonic() + 10.0;
    let at = At { pid: &peer.pid, sid, fph: &peer.fp, fpm: &srv.fp };
    let once = Once::new().ok_or_else(|| io::Error::other("算不出临时的密钥"))?;
    let xv = once.public.clone();
    let sig = signed(srv, &at.text("viewer", &[&xv]).ok_or_else(odd)?)?;
    let pid = from_hex(&peer.pid).ok_or_else(odd)?;
    s.write_all(&[b"CR\x04", &[VER][..], &pid, &xv, &sig].concat())?;
    let answer = read_exact_or(s, ANSWER_LEN, end)?;
    let (head, rest) = answer.split_at(4);
    let (xh, sig) = rest.split_at(32);
    let text = at.text("host", &[&xv, xh]).ok_or_else(odd)?;
    if head != [b'C', b'R', 5, VER] || !key_is(key, &peer.fp) || !verified(key, &text, sig) {
        return Err(io::Error::other("对面证明不了它是共享这个会话的那台设备：没有接入"));
    }
    let p = once.mix("member", xh, p, &xv, xh).ok_or_else(|| io::Error::other("对面给的临时密钥不对"))?;
    relay::handshake_viewer(s, peer, &p, sid, &srv.fp)
}

/// 宿主的握手：接进来的要是这个共享给的那台设备（peer，公钥 key）。别的（没有这一段、直接照配对的来握手的也算）一律不认
pub fn handshake_host(s: &mut TcpStream, srv: &Server, peer: &Peer, key: &str, p: &[u8], sid: &str) -> io::Result<Channel> {
    let end = monotonic() + HOST_WAIT;
    s.set_write_timeout(Some(Duration::from_secs_f64(HOST_WAIT)))?;
    let head = read_exact_or(s, 4, end)?;
    if head[..3] != [b'C', b'R', 4] || head[3] != VER {
        refuse(s, if head[..3] == [b'C', b'R', 4] { REFUSE_VERSION } else { REFUSE_SHARE });
        return Err(io::Error::other("不是共享的握手"));
    }
    let rest = read_exact_or(s, KNOCK_LEN - 4, end)?;
    let (pid, rest) = rest.split_at(16);
    let (xv, sig) = rest.split_at(32);
    let at = At { pid: &peer.pid, sid, fph: &srv.fp, fpm: &peer.fp };
    let text = at.text("viewer", &[xv]).ok_or_else(odd)?;
    if from_hex(&peer.pid).as_deref() != Some(pid) || !key_is(key, &peer.fp) || !verified(key, &text, sig) {
        refuse(s, REFUSE_SHARE);
        return Err(io::Error::other("对面证明不了它是共享给的那台设备"));
    }
    let once = Once::new().ok_or_else(|| io::Error::other("算不出临时的密钥"))?;
    let xh = once.public.clone();
    let sig = signed(srv, &at.text("host", &[xv, &xh]).ok_or_else(odd)?)?;
    let Some(p) = once.mix("member", xv, p, xv, &xh) else {
        refuse(s, REFUSE_SHARE);
        return Err(io::Error::other("对面给的临时密钥不对"));
    };
    s.write_all(&[b"CR\x05", &[VER][..], &xh, &sig].concat())?;
    let (chan, _) = relay::handshake_host(s, sid, &srv.fp, |id| (id == peer.pid).then(|| (peer, p.to_vec())))?;
    Ok(chan)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::hub::{keygen, HubKind, TeamTag};
    use crate::cmd::remote::crypto::{mixed, pid_of};
    use crate::cmd::remote::peers::Incoming;
    use crate::py::fs::TempDir;
    use crate::py::hash::to_hex;
    use std::net::TcpListener;

    const SID: &str = "00112233445566778899aabbccddeeff";
    const SEED: &str = "0f0e0d0c0b0a09080706050403020100";
    const SALT: &str = "salt-for-tests";

    /// 固定的数（tests/kit/spec.rs 里是同样的几个：两边各算各的）
    #[test]
    fn the_numbers() {
        let p = share_secret(SALT, SEED, "SHA256:host", "SHA256:member").unwrap();
        assert_eq!(to_hex(&p), "424e4e2b1f7e521911abaedbd4b587e64595640372df312497cb5e656b641748");
        assert_eq!(pid_of(&p), "d9af591c9246e2ecd139f773645f3054");
        assert_eq!(
            to_hex(&mixed("member", &p, &[7; 32], &[8; 32], &[9; 32])),
            "461755786df147551fdf327a84fbf032614b44fa7fccd9a6b6c09d66129b7fb6"
        );
        for bad in ["", "0f", "zz0e0d0c0b0a09080706050403020100", "0f0e0d0c0b0a090807060504030201"] {
            assert!(share_secret(SALT, bad, "a", "b").is_none(), "{bad}");
        }
        // 盐、随机数、哪头是宿主：差一样就是另一把
        for q in [
            share_secret("other", SEED, "SHA256:host", "SHA256:member"),
            share_secret(SALT, SID, "SHA256:host", "SHA256:member"),
            share_secret(SALT, SEED, "SHA256:member", "SHA256:host"),
        ] {
            assert_ne!(q.unwrap(), p);
        }
    }

    /// 一台设备：密钥文件在 dir 里
    struct Dev {
        srv: Server,
        line: String,
    }

    fn dev(dir: &str, name: &str) -> Dev {
        let key = format!("{dir}/{name}");
        if !std::path::Path::new(&key).exists() {
            keygen(&key, "test").unwrap();
        }
        let line = std::fs::read_to_string(format!("{key}.pub")).unwrap();
        let line = line.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
        let fp = sshsig::key_fp(&sshsig::key_blob(&line).unwrap());
        let cfg = crate::dict! { "url" => "https://192.0.2.10:18443", "key" => key, "fp" => fp };
        Dev { srv: Server::of(HubKind::Team(TeamTag::new(&"ab".repeat(16)).unwrap()), cfg).unwrap(), line }
    }

    fn peer(d: &Dev, pid: &str) -> Peer {
        Peer {
            pid: pid.to_string(),
            fp: d.srv.fp.clone(),
            name: "x".into(),
            incoming: Incoming::View,
            shown: false,
            at: 0.0,
            web: false,
            hub: d.srv.kind,
            launch: false,
            manage: false,
            resume: false,
        }
    }

    /// 两头各跑一边（viewer 先说），交出两头的结果
    fn talk(
        viewer: impl FnOnce(&mut TcpStream) -> io::Result<Channel> + Send + 'static,
        host: impl FnOnce(&mut TcpStream) -> io::Result<Channel>,
    ) -> (io::Result<Channel>, io::Result<Channel>) {
        let l = TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        let v = std::thread::spawn(move || viewer(&mut TcpStream::connect(at).unwrap()));
        let h = {
            let (mut s, _) = l.accept().unwrap();
            host(&mut s)
        };
        (v.join().unwrap(), h)
    }

    /// 共享给的那台设备接得进来，两头说得上话；拿别的设备的密钥签的、换了会话的、照配对那样直接握手的都不认；宿主是冒充的，接入方也不认
    #[test]
    fn only_the_device_it_was_shared_with() {
        let dir = TempDir::new().unwrap();
        let (h, v, other) = (dev(&dir.path, "h"), dev(&dir.path, "v"), dev(&dir.path, "o"));
        let p = share_secret(SALT, SEED, &h.srv.fp, &v.srv.fp).unwrap();
        let pid = pid_of(&p);
        let host = |s: &mut TcpStream| handshake_host(s, &h.srv, &peer(&v, &pid), &v.line, &p, SID);
        // who 拿自己的密钥、说自己是 fp 那台去接 sid，认宿主的公钥是 key 那一把
        let enter = |who: &str, fp: &str, sid: &'static str, key: &str| {
            let (dir, who, fp, peer, key) = (dir.path.clone(), who.to_string(), fp.to_string(), peer(&h, &pid), key.to_string());
            move |s: &mut TcpStream| {
                let mut d = dev(&dir, &who); // 配置（Dict）搬不进别的线程：在这里再读一次
                d.srv.fp = fp;
                handshake_viewer(s, &d.srv, &peer, &key, &p, sid)
            }
        };
        let (a, b) = talk(enter("v", &v.srv.fp, SID, &h.line), host);
        let (mut a, mut b) = (a.unwrap(), b.unwrap());
        let mut rec = a.seal(b"hi");
        assert_eq!(b.open(&mut rec).unwrap().unwrap(), b"hi");
        let mut rec = b.seal(b"there");
        assert_eq!(a.open(&mut rec).unwrap().unwrap(), b"there");
        // 别的成员：知道盐、随机数，编号也对，可是签名的不是那台设备
        let (a, b) = talk(enter("o", &v.srv.fp, SID, &h.line), host);
        assert!(a.is_err_and(|e| e.to_string().contains("收回")) && b.is_err());
        // 签的是另一个会话
        let (a, b) = talk(enter("v", &v.srv.fp, SEED, &h.line), host);
        assert!(a.is_err() && b.is_err());
        // 宿主那头的公钥不是服务器说的那一把：接入方不接
        let (a, b) = talk(enter("v", &v.srv.fp, SID, &other.line), host);
        assert!(a.is_err_and(|e| e.to_string().contains("证明不了")) && b.is_err());
        // 拿着同一把密钥、照配对的那种握手来（没有设备密钥也算得出来的那几步）：不认
        let (fp, hp) = (v.srv.fp.clone(), peer(&h, &pid));
        let (a, b) = talk(move |s| relay::handshake_viewer(s, &hp, &p, SID, &fp), host);
        assert!(a.is_err() && b.is_err());
    }
}
