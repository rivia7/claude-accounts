//! mod 和接收进程说话：Unix socket 上的 HTTP/1.1（mod 只有 Claude Code 给的 `$.http.fetch`，它认 socketPath）。一条连接上可以发好几次。

use std::os::fd::AsRawFd;
use std::os::unix::net::UnixStream;

/// 一次请求的内容最多这么大
pub const BODY_MAX: usize = 16 << 20;
/// 请求头最多这么大
const HEAD_MAX: usize = 64 << 10;

/// 收到的一个请求
#[derive(Debug, PartialEq)]
pub struct Request {
    pub method: String,
    pub target: String,
    pub body: Vec<u8>,
}

/// 连上来的是哪个进程
pub fn peer_pid(s: &UnixStream) -> Option<i32> {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: cred、len 是有效的，SO_PEERCRED 往里写
        unsafe {
            let mut cred: libc::ucred = std::mem::zeroed();
            let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
            let rc = libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut cred).cast(), &mut len);
            (rc == 0 && cred.pid > 0).then_some(cred.pid)
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        // SAFETY: pid、len 是有效的，LOCAL_PEERPID 往里写
        unsafe {
            let mut pid: libc::pid_t = 0;
            let mut len = std::mem::size_of::<libc::pid_t>() as libc::socklen_t;
            let rc = libc::getsockopt(s.as_raw_fd(), libc::SOL_LOCAL, libc::LOCAL_PEERPID, (&raw mut pid).cast(), &mut len);
            (rc == 0 && pid > 0).then_some(pid)
        }
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    hay.windows(needle.len()).position(|w| w == needle)
}

/// 分块传的内容：(内容, 用掉了多少字节)；没收全是 None
fn dechunk(b: &[u8]) -> Result<Option<(Vec<u8>, usize)>, ()> {
    let (mut pos, mut out) = (0, Vec::new());
    loop {
        let Some(nl) = find(&b[pos..], b"\r\n") else { return Ok(None) };
        let line = std::str::from_utf8(&b[pos..pos + nl]).map_err(drop)?;
        let size = usize::from_str_radix(line.split(';').next().unwrap_or("").trim(), 16).map_err(drop)?;
        pos += nl + 2;
        if size == 0 {
            loop {
                let Some(nl) = find(&b[pos..], b"\r\n") else { return Ok(None) };
                pos += nl + 2;
                if nl == 0 {
                    return Ok(Some((out, pos)));
                }
            }
        }
        if size > BODY_MAX || out.len() + size > BODY_MAX {
            return Err(());
        }
        if b.len() < pos + size + 2 {
            return Ok(None);
        }
        out.extend_from_slice(&b[pos..pos + size]);
        pos += size + 2;
    }
}

/// 从收到的字节里取出一个完整的请求；没收全是 None，不像样子是 Err
pub fn take_request(buf: &mut Vec<u8>) -> Result<Option<Request>, ()> {
    let Some(h) = find(buf, b"\r\n\r\n") else {
        return if buf.len() > HEAD_MAX { Err(()) } else { Ok(None) };
    };
    let head = std::str::from_utf8(&buf[..h]).map_err(drop)?;
    let mut lines = head.split("\r\n");
    let mut first = lines.next().unwrap_or("").split(' ');
    let (method, target) = (first.next().unwrap_or("").to_string(), first.next().unwrap_or("").to_string());
    let (mut len, mut chunked) = (0usize, false);
    for l in lines {
        let Some((k, v)) = l.split_once(':') else { continue };
        match k.trim().to_ascii_lowercase().as_str() {
            "content-length" => len = v.trim().parse().map_err(drop)?,
            "transfer-encoding" => chunked = v.to_ascii_lowercase().contains("chunked"),
            _ => {}
        }
    }
    let start = h + 4;
    let (body, used) = if chunked {
        match dechunk(&buf[start..])? {
            Some((body, n)) => (body, start + n),
            None => return Ok(None),
        }
    } else {
        if len > BODY_MAX {
            return Err(());
        }
        if buf.len() < start + len {
            return Ok(None);
        }
        (buf[start..start + len].to_vec(), start + len)
    };
    buf.drain(..used);
    Ok(Some(Request { method, target, body }))
}

/// 回一个 JSON
pub fn ok_json(body: &str) -> Vec<u8> {
    let head = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n", body.len());
    [head.as_bytes(), body.as_bytes()].concat()
}

/// 没有内容的回答（403、400 之后断开这条连接）
pub fn refuse(status: &str) -> Vec<u8> {
    format!("HTTP/1.1 {status}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n").into_bytes()
}

/// 这一头发一个 `POST`、等回话（钩子用：review/hook.rs）：回话的内容。连不上、wait 秒内没回完、不是 200 是 None。回话的样子和请求一样
/// （头一行是 `HTTP/1.1 200 OK`），照 `take_request` 拆
pub fn post(sock: &str, target: &str, body: &[u8], wait: f64) -> Option<Vec<u8>> {
    use std::io::{Read, Write};
    let until = std::time::Instant::now() + std::time::Duration::from_secs_f64(wait);
    let mut s = UnixStream::connect(sock).ok()?;
    let t = Some(std::time::Duration::from_secs_f64(wait.max(0.01)));
    s.set_read_timeout(t).ok()?;
    s.set_write_timeout(t).ok()?;
    let head = format!(
        "POST {target} HTTP/1.1\r\nhost: localhost\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n",
        body.len()
    );
    s.write_all(head.as_bytes()).ok()?;
    s.write_all(body).ok()?;
    let (mut got, mut buf) = (Vec::new(), [0u8; 65536]);
    loop {
        if let Some(r) = take_request(&mut got).ok()? {
            return (r.target == "200").then_some(r.body);
        }
        if std::time::Instant::now() > until {
            return None;
        }
        match s.read(&mut buf) {
            Ok(0) | Err(_) => return None,
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_by_length_and_chunked() {
        let take = |b: &mut Vec<u8>| take_request(b).map(|r| r.map(|r| (r.target, String::from_utf8(r.body).unwrap())));
        let mut b = b"POST /ev HTTP/1.1\r\nHost: cca\r\nContent-Length: 5\r\n\r\nhelloPOST /ev HTTP/1.1\r\ntransfer-encoding: chunked\r\n\r\n3\r\nabc\r\n2;x=y\r\nde\r\n0\r\n\r\nGET /next HTTP/1.1\r\n\r\nPOST /ev HT".to_vec();
        assert_eq!(take(&mut b), Ok(Some(("/ev".into(), "hello".into()))));
        assert_eq!(take(&mut b), Ok(Some(("/ev".into(), "abcde".into()))));
        assert_eq!(take(&mut b), Ok(Some(("/next".into(), String::new()))));
        assert_eq!(take(&mut b), Ok(None));
        assert_eq!(b, b"POST /ev HT");
        // 没收全的分块、内容
        for half in ["transfer-encoding: chunked\r\n\r\n3\r\nab", "content-length: 9\r\n\r\nabc"] {
            assert_eq!(take(&mut format!("POST /ev HTTP/1.1\r\n{half}").into_bytes()), Ok(None), "{half}");
        }
        // 不像样子的、太大的
        let long = format!("content-length: {}\r\n\r\n", BODY_MAX + 1);
        for bad in ["content-length: x\r\n\r\n", long.as_str(), "transfer-encoding: chunked\r\n\r\nffffffffffffffff\r\n"] {
            assert_eq!(take(&mut format!("POST /ev HTTP/1.1\r\n{bad}").into_bytes()), Err(()), "{bad}");
        }
        assert_eq!(take(&mut vec![b'a'; HEAD_MAX + 1]), Err(()));
    }
}
