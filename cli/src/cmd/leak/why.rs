//! 出口检测拿不到出口 IP、第三方 API 账号的接口连不上时的原因（`cmd_exit_why`）。经内置代理的先看内核的日志：它连节点时最后报的错；
//! 日志里没有（节点连上了、网站那头没有回应）的和经路由器的，看 curl 的退出码。
//!
//! 只说固定的几句，不带节点和接口的地址：这句话记进账号目录的 health.json（账号的会话读得到那个目录），也给配对的手机。报错的原话在内核的日志里。
//! 内核报错的样子是拿 mihomo v1.19.33 连各种坏掉的节点试出来的（下面的测试）。`dial tcp …: i/o timeout` 一定是没连上；`context deadline exceeded`
//! 分不出来：多半是连上了、握手等不到回应，可是开着 TCP Fast Open 的节点没连上时大约三次里有一次也报它，hysteria2、tuic 走 UDP 更看不出来。

use super::arg;
use crate::cmd::arity;
use crate::out;
use crate::py::json;
use crate::py::R;

/// 内核的日志（控制接口的 `/logs`，一行一个 `{"type": "warning", "payload": "…"}`）里，这个账号的选择组连这个网站时最后报的错：
/// `[TCP] dial CCA-9 127.0.0.1:50000 --> claude.ai:443 error: 报错`（按规则匹配到的，组名后面还有 `(match …)`）
fn dial_error(log: &str, group: &str, host: &str) -> Option<String> {
    let (from, to) = (format!(" dial {group} "), format!(" --> {host}:"));
    log.lines().rev().find_map(|l| {
        let said = json::loads(l).ok()?.as_dict()?.str("payload")?.to_string();
        let (head, rest) = said.split_once(&to)?;
        let (_, err) = rest.split_once(" error: ")?;
        format!("{head} ").contains(&from).then(|| err.to_string())
    })
}

/// 等不到回应（cmd_exit_why 照它多说一句）
const SILENT: &str = "节点的服务器没有回应";
/// 路由器上的透明代理会替服务器把连接先接下来，再照自己的规则转出去：转不过去的，这边看到的就是没有回应
const SILENT_HINT: &str = "节点的服务器可能出了问题；路由器上也开着代理（比如 OpenClash）的话，也可能是它截住了连接";

/// 内核连节点时报的错 → 一句话
fn node_said(err: &str) -> &'static str {
    let e = err.to_lowercase();
    let any = |words: &[&str]| words.iter().any(|w| e.contains(w));
    if any(&["connection refused"]) {
        "节点的服务器拒绝连接"
    } else if any(&["dns resolve failed", "couldn't find ip", "no such host"]) {
        "节点的域名解析不了"
    } else if any(&[
        "network is unreachable",
        "no route to host",
        "host is down",
        "network is down",
        "can't assign requested address",
    ]) {
        "到节点的网络不通"
    } else if any(&["x509", "certificate"]) {
        "节点的证书校验不过"
    } else if any(&["username/password", "need auth", "authentication", "unauthorized"]) {
        "节点不认用户名或密码"
    } else if e.contains("dial tcp") && e.contains("i/o timeout") {
        "连节点的服务器超时"
    } else if any(&["deadline exceeded", "timeout", "timed out"]) {
        SILENT
    } else if any(&["connection reset", "broken pipe", "eof", "closed"]) {
        "节点断开了连接"
    } else {
        "节点没有接受这次连接"
    }
}

/// curl 的退出码 → 一句话。side：local 经内置代理、router 经路由器、direct 直连（第三方 API 账号）
fn curl_said(rc: &str, side: &str) -> String {
    match (rc, side) {
        ("7", "local") => "内置代理的端口连不上".into(),
        ("7", "router") => "路由器的端口连不上".into(),
        ("7", _) => "服务器拒绝连接".into(),
        ("6", _) => "域名解析不了".into(),
        ("28", "router") => "8 秒内没有回应，多半是节点不通".into(),
        ("28", _) => "8 秒内没有回应".into(),
        ("35" | "52" | "56", "router") => "连接被断开了，多半是路由器连不上节点".into(),
        ("35" | "52" | "56", _) => "连接被断开了".into(),
        ("51" | "60", _) => "证书校验不过".into(),
        ("0", _) => "回应里没有出口 IP".into(),
        _ => format!("curl 的错误码 {rc}"),
    }
}

/// `exit-why curl的退出码 local|router|direct 选择组 网站 [内核的日志]`：两次都没成时（bash 的 exit_why）。第一行是原因；
/// 有要多说的（可能是什么造成的）再一行
pub fn cmd_exit_why(args: &[String]) -> R<()> {
    arity("cmd_exit_why", args, 4, 5)?;
    let log = match arg(args, 4, "") {
        "" => String::new(),
        file => String::from_utf8_lossy(&std::fs::read(file).unwrap_or_default()).into_owned(),
    };
    let Some(err) = dial_error(&log, &args[2], &args[3]) else {
        out!("{}", curl_said(&args[0], &args[1]));
        return Ok(());
    };
    let said = node_said(&err);
    out!("{said}");
    if said == SILENT {
        out!("{SILENT_HINT}");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(group: &str, host: &str, err: &str) -> String {
        format!(r#"{{"type":"warning","payload":"[TCP] dial {group} 127.0.0.1:50000 --\u003e {host}:443 error: {err}"}}"#)
    }

    /// 右边的报错都是 mihomo v1.19.33 的原话（服务器的地址换成了示例的）
    #[test]
    fn what_the_kernel_says() {
        for (err, said) in [
            ("192.0.2.1:443 connect error: dial tcp 192.0.2.1:443: connect: connection refused", "节点的服务器拒绝连接"),
            ("192.0.2.1:443 connect error: dial tcp 192.0.2.1:443: i/o timeout", "连节点的服务器超时"),
            ("failed to create session: dial tcp 192.0.2.1:443: i/o timeout", "连节点的服务器超时"),
            ("192.0.2.1:443 connect error: context deadline exceeded", "节点的服务器没有回应"),
            ("failed to create session: context deadline exceeded", "节点的服务器没有回应"),
            ("context deadline exceeded", "节点的服务器没有回应"),
            ("[2001:db8::1]:443 connect error: dial tcp [2001:db8::1]:443: connect: no route to host", "到节点的网络不通"),
            ("write udp [::]:50001->[2001:db8::1]:443: sendmsg: no route to host", "到节点的网络不通"),
            ("dial tcp 192.0.2.1:443: connect: network is unreachable", "到节点的网络不通"),
            ("failed to create session: dns resolve failed: couldn't find ip", "节点的域名解析不了"),
            ("a.example.com:443 connect error: dns resolve failed: couldn't find ip", "节点的域名解析不了"),
            (
                "192.0.2.1:443 connect error: read tcp 192.0.2.9:50001->192.0.2.1:443: read: connection reset by peer",
                "节点断开了连接",
            ),
            ("192.0.2.1:443 connect error: write tcp 192.0.2.9:50001->192.0.2.1:443: write: broken pipe", "节点断开了连接"),
            ("rejected username/password", "节点不认用户名或密码"),
            ("HTTP need auth", "节点不认用户名或密码"),
            (
                "192.0.2.1:443 connect error: tls: failed to verify certificate: x509: certificate is not valid for any names, but wanted to match a.example.com",
                "节点的证书校验不过",
            ),
            ("192.0.2.1:443 connect error: unexpected status: 403 X", "节点没有接受这次连接"),
            ("can not connect remote err code: 403", "节点没有接受这次连接"),
            ("502 X", "节点没有接受这次连接"),
        ] {
            assert_eq!(node_said(err), said, "{err}");
            let log = format!("{}\n", line("CCA-9", "www.cloudflare.com", err));
            assert_eq!(dial_error(&log, "CCA-9", "www.cloudflare.com").as_deref(), Some(err));
        }
    }

    /// 只看这个账号的选择组、这个网站的，取最后一条；写了一半的那一行、别的日志跳过
    #[test]
    fn the_last_line_of_this_account() {
        let log = [
            line("CCA-9", "claude.ai", "first"),
            line("CCA-9", "claude.ai", "last"),
            line("CCA-1", "claude.ai", "CCA-1 的"),
            line("CCA-9", "chatgpt.com", "别的网站"),
            r#"{"type":"warning","payload":"Mihomo shutting down"}"#.into(),
            r#"{"type":"warning","payload":"[TCP] dial CCA-9 127.0.0.1:50000 --\u003e claude.ai:443 err"#.into(),
        ]
        .join("\n");
        let of = |group: &str, host: &str| dial_error(&log, group, host);
        assert_eq!(of("CCA-9", "claude.ai").as_deref(), Some("last"));
        assert_eq!(of("CCA-1", "claude.ai").as_deref(), Some("CCA-1 的"));
        assert_eq!(of("CCA-9", "chatgpt.com").as_deref(), Some("别的网站"));
        assert!(
            of("CCA-90", "claude.ai").is_none() && of("CCA-9", "ai").is_none() && dial_error("", "CCA-9", "claude.ai").is_none()
        );
        let matched =
            r#"{"type":"warning","payload":"[TCP] dial CCA-9 (match Match/) 127.0.0.1:1 --\u003e claude.ai:443 error: EOF"}"#;
        assert_eq!(dial_error(matched, "CCA-9", "claude.ai").as_deref(), Some("EOF"));
    }

    #[test]
    fn what_curl_says() {
        for (rc, side, said) in [
            ("7", "local", "内置代理的端口连不上"),
            ("7", "router", "路由器的端口连不上"),
            ("7", "direct", "服务器拒绝连接"),
            ("6", "direct", "域名解析不了"),
            ("28", "local", "8 秒内没有回应"),
            ("28", "router", "8 秒内没有回应，多半是节点不通"),
            ("35", "local", "连接被断开了"),
            ("56", "router", "连接被断开了，多半是路由器连不上节点"),
            ("60", "direct", "证书校验不过"),
            ("0", "router", "回应里没有出口 IP"),
            ("97", "local", "curl 的错误码 97"),
        ] {
            assert_eq!(curl_said(rc, side), said, "{rc} {side}");
        }
    }
}
