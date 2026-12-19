//! 请求是谁发来的（`--behind-proxy` 时）：按网络的那些限额（一天几个免费的 Team、付款页、问付款的结果）照它算。
//!
//! 头谁都能写，只信前面的反向代理自己加的那一项：`X-Forwarded-For` 最右边的是连到它的那个地址。那个地址是 CDN（Cloudflare）的，才认 CDN 写的
//! `CF-Connecting-IP`；不是的就是绕过 CDN 直接连到源站的，照那个地址算，写什么头都换不了。

use crate::server::http::Request;
use std::net::IpAddr;

/// Cloudflare 连源站用的网段（https://www.cloudflare.com/ips-v4、ips-v6，2026-12-20 的）。它加了新的、这里还没有：从那里来的人合用一份限额，别的照旧
const CDN_V4: [([u8; 4], u32); 15] = [
    ([173, 245, 48, 0], 20),
    ([103, 21, 244, 0], 22),
    ([103, 22, 200, 0], 22),
    ([103, 31, 4, 0], 22),
    ([141, 101, 64, 0], 18),
    ([108, 162, 192, 0], 18),
    ([190, 93, 240, 0], 20),
    ([188, 114, 96, 0], 20),
    ([197, 234, 240, 0], 22),
    ([198, 41, 128, 0], 17),
    ([162, 158, 0, 0], 15),
    ([104, 16, 0, 0], 13),
    ([104, 24, 0, 0], 14),
    ([172, 64, 0, 0], 13),
    ([131, 0, 72, 0], 22),
];
const CDN_V6: [(u32, u32); 7] = [
    (0x2400_cb00, 32),
    (0x2606_4700, 32),
    (0x2803_f800, 32),
    (0x2405_b500, 32),
    (0x2405_8100, 32),
    (0x2a06_98c0, 29),
    (0x2c0f_f248, 32),
];

fn from_cdn(ip: IpAddr) -> bool {
    let within = |a: u32, net: u32, bits: u32| (a ^ net).leading_zeros() >= bits;
    match ip {
        IpAddr::V4(ip) => CDN_V4.iter().any(|(net, bits)| within(ip.to_bits(), u32::from_be_bytes(*net), *bits)),
        IpAddr::V6(ip) => {
            let [a, b, ..] = ip.segments();
            CDN_V6.iter().any(|(net, bits)| within((u32::from(a) << 16) | u32::from(b), *net, *bits))
        }
    }
}

/// 只在自己这边有的地址：里面的一层代理、容器的网桥、本机的隧道
fn inner(ip: &IpAddr) -> bool {
    match ip {
        IpAddr::V4(ip) => ip.is_private() || ip.is_loopback() || ip.is_link_local(),
        IpAddr::V6(ip) => ip.is_loopback() || ip.is_unique_local() || ip.is_unicast_link_local(),
    }
}

/// 发来的是谁；`peer` 是连到这个程序的（反向代理）
pub fn caller(req: &Request, peer: IpAddr) -> IpAddr {
    let read = |s: &str| s.trim().parse::<IpAddr>().ok().map(|ip| ip.to_canonical());
    let hops = req.header_all("X-Forwarded-For").join(",");
    let hop = hops.rsplit(',').map_while(read).find(|ip| !inner(ip));
    let told = req.header("CF-Connecting-IP").and_then(read);
    match hop {
        Some(direct) if !from_cdn(direct) => direct,
        Some(edge) => told.unwrap_or(edge),
        // 看不出是谁连过来的（前面是本机的隧道、代理没加那一项）：外面的人连不到这里，CDN 写的照认
        None => told.unwrap_or_else(|| peer.to_canonical()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]
mod tests {
    use super::*;
    use crate::server::http::Method;

    const EDGE: &str = "162.158.1.2";
    const USER: &str = "198.51.100.7";

    fn who(hops: &str, told: &str) -> String {
        let headers = [("X-Forwarded-For", hops), ("CF-Connecting-IP", told), ("X-Real-IP", "198.51.100.99")];
        let headers = headers.iter().filter(|(_, v)| !v.is_empty()).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        let req = Request { method: Method::Post, target: "/v1/team/activate".into(), headers, body: Vec::new() };
        caller(&req, "172.31.0.3".parse().expect("代理的地址")).to_string()
    }

    #[test]
    fn through_the_cdn_it_is_whoever_the_cdn_says() {
        assert_eq!(who(EDGE, USER), USER);
        assert_eq!(who(&format!("203.0.113.5, {USER}, {EDGE}"), USER), USER, "前面的几项是那个人自己写的");
        assert_eq!(who("2400:cb00:12::9", "2001:db8::7"), "2001:db8::7");
        assert_eq!(who(&format!("{EDGE}, 10.0.0.4"), USER), USER, "里面还有一层自己的代理");
        assert_eq!(who(EDGE, ""), EDGE);
        assert_eq!(who("", USER), USER, "前面是本机的隧道");
    }

    #[test]
    fn headers_cannot_make_a_direct_caller_someone_else() {
        for told in ["", USER, "2001:db8::7", "junk"] {
            for before in ["", "198.51.100.8, ", "198.51.100.8, 162.158.1.2, ", "junk, 10.0.0.1, "] {
                assert_eq!(who(&format!("{before}203.0.113.9"), told), "203.0.113.9", "{before:?} {told:?}");
            }
        }
        assert_eq!(who("junk", ""), "172.31.0.3");
        assert_eq!(who("", ""), "172.31.0.3");
    }

    #[test]
    fn where_each_range_ends() {
        let nets = [("173.245.48.0", "173.245.63.255", "173.245.64.0"), ("104.24.0.0", "104.27.255.255", "104.28.0.0")];
        let more = [("172.64.0.0", "172.71.255.255", "172.72.0.0"), ("2a06:98c0::", "2a06:98c7:ffff::1", "2a06:98c8::")];
        for (first, last, next) in nets.into_iter().chain(more) {
            let cdn = |s: &str| from_cdn(s.parse().expect("地址"));
            assert!(cdn(first) && cdn(last) && !cdn(next), "{first}");
        }
    }
}
