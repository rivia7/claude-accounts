//! 无界面的 Chrome，经 `--remote-debugging-pipe` 说 CDP：它从 fd 3 读命令、往 fd 4 写结果，一条消息是一段 JSON、以 `\0` 结尾。
//! 不开调试端口（本机别的程序连不上它），代理指向没人听的地址（什么都出不去），资料目录是临时的那一份，从不是账号自己的。
//! 只用浏览器这一层的几个方法：`Storage.getCookies` / `setCookies`、`Browser.getVersion`、`Browser.close`（docs/dev/browser.md）。
//!
//! Cookie 在磁盘上是用这台 Mac 钥匙串里 Chrome 的密钥加密的（`v11`，有界面、无界面的 Chrome 是同一把，2026-12-16 实测互相读得出）：
//! 换一台 Mac 解不开，所以导出时经它读成明文、导入时经它写回去（用那一台的密钥加密）。

use crate::py::fail::{die, R};
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::time::monotonic;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

/// 一次调用最多等多久（秒）：第一次调用还包括 Chrome 起来的时间（实测 0.6 到 0.8 秒）
const CALL_WAIT: f64 = 30.0;
/// 叫它关掉以后等它退出多久（秒）：退出时才把 Cookie 写进磁盘
const EXIT_WAIT: f64 = 15.0;
/// 一条回答最长多少：读回来的 Cookie 一条几百字节，几千条也就几 MB
const MSG_MAX: usize = 64 << 20;
/// 代理：127.0.0.1 的 9 号端口（discard，一般没有程序听；1024 以下的端口别的用户的程序也占不了），连不上就什么都出不去
pub const BLACKHOLE: &str = "http://127.0.0.1:9";

/// 起它的参数（资料目录另加）。不带 `--use-mock-keychain`：那样用的是假的密钥，读不出、写不对真的 Cookie
pub const ARGS: &[&str] = &[
    "--headless=new",
    "--remote-debugging-pipe",
    "--no-first-run",
    "--no-default-browser-check",
    "--disable-sync",
    "--disable-background-networking",
    "--disable-component-update",
    "--disable-extensions",
    "--disable-features=Translate,MediaRouter,OptimizationHints,AutofillServerCommunication",
];

pub struct Chrome {
    child: Child,
    tx: File,
    rx: File,
    buf: Vec<u8>,
    next: i64,
    log: String,
}

/// 一对管道，两头都是 exec 时关掉的
fn pipe() -> io::Result<(OwnedFd, OwnedFd)> {
    let mut fds = [0; 2];
    // SAFETY: fds 是两个 int 的数组，pipe 往里写两个新的描述符
    if unsafe { libc::pipe(fds.as_mut_ptr()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: 两个都是刚建的、只归这里的描述符
    let (r, w) = unsafe { (OwnedFd::from_raw_fd(fds[0]), OwnedFd::from_raw_fd(fds[1])) };
    for fd in [&r, &w] {
        // SAFETY: fd 开着
        unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_SETFD, libc::FD_CLOEXEC) };
    }
    Ok((r, w))
}

/// 挪到 10 以上的一份（exec 时关掉）：pipe 给的号可能正好是 3、4，子进程里 dup2(3, 3) 什么也不做，清不掉 close-on-exec
fn high(fd: &OwnedFd) -> io::Result<OwnedFd> {
    // SAFETY: fd 开着；F_DUPFD_CLOEXEC 给一个不小于 10 的新描述符
    let n = unsafe { libc::fcntl(fd.as_raw_fd(), libc::F_DUPFD_CLOEXEC, 10) };
    if n < 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: 刚复制出来的，只归这里
    Ok(unsafe { OwnedFd::from_raw_fd(n) })
}

impl Chrome {
    /// 起一个用 udd 当资料目录的无界面 Chrome（binary 是 App 里的主程序），它的输出记进 log
    pub fn launch(binary: &str, udd: &str, log: &str) -> R<Chrome> {
        let (cmd_r, cmd_w) = pipe()?;
        let (res_r, res_w) = pipe()?;
        let (a, b) = (high(&cmd_r)?, high(&res_w)?);
        drop((cmd_r, res_w));
        let err = File::options().create(true).append(true).open(log)?;
        // 继承来的描述符（bash 拿着的启动锁 fd 9、提问会话的答案管道）不交给 Chrome：它的子进程可能比它晚走，锁会一直被拿着
        crate::py::proc::cloexec_inherited();
        let mut c = Command::new(binary);
        c.args(ARGS)
            .arg(format!("--user-data-dir={udd}"))
            .arg(format!("--proxy-server={BLACKHOLE}"))
            .arg("about:blank")
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::from(err));
        let (fa, fb) = (a.as_raw_fd(), b.as_raw_fd());
        // SAFETY: fork 之后、exec 之前只调 dup2（可以在这里调的系统调用）；dup2 出来的 3、4 没有 close-on-exec，a、b 本身 exec 时关掉
        unsafe {
            c.pre_exec(move || {
                if libc::dup2(fa, 3) < 0 || libc::dup2(fb, 4) < 0 {
                    return Err(io::Error::last_os_error());
                }
                Ok(())
            });
        }
        let child = match c.spawn() {
            Ok(child) => child,
            Err(e) => return die(format!("起不了 Chrome（{binary}）：{e}")),
        };
        drop((a, b));
        Ok(Chrome { child, tx: File::from(cmd_w), rx: File::from(res_r), buf: Vec::new(), next: 0, log: log.to_string() })
    }

    /// Chrome 自己说的最后一句（出错时附上，方便看是怎么了）
    fn last_words(&self) -> String {
        let text = std::fs::read(&self.log).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
        match text.lines().rev().find(|l| !l.trim().is_empty()) {
            Some(l) => format!("（Chrome 说：{}）", l.trim().chars().take(200).collect::<String>()),
            None => String::new(),
        }
    }

    /// 调一个方法，它说没做成也是出错
    pub fn call(&mut self, method: &str, params: Dict) -> R<Dict> {
        match self.ask(method, params)? {
            Ok(got) => Ok(got),
            Err(why) => die(format!("Chrome 没做成 {method}：{why}")),
        }
    }

    /// 调一个方法，等它的回答（只认 id 对得上的那一条；事件不管）。里面那层 Err 是它说没做成，外面的是说不上话（退出了、太久没回答）
    pub fn ask(&mut self, method: &str, params: Dict) -> R<Result<Dict, String>> {
        self.next += 1;
        let id = self.next;
        let msg = crate::dict! { "id" => id, "method" => method, "params" => params };
        let mut text = json::dumps(&V::Dict(msg), json::LINE).into_bytes();
        text.push(0);
        if self.tx.write_all(&text).is_err() {
            return die(format!("Chrome 提前退出了{}", self.last_words()));
        }
        let deadline = monotonic() + CALL_WAIT;
        let mut chunk = vec![0u8; 1 << 16];
        loop {
            while let Some(end) = self.buf.iter().position(|b| *b == 0) {
                let one: Vec<u8> = self.buf.drain(..=end).collect();
                let Ok(v) = json::loads(&String::from_utf8_lossy(&one[..end])) else { continue };
                let Some(d) = v.as_dict().filter(|d| d.get("id").and_then(|x| x.as_int()) == Some(id)) else { continue };
                if let Some(e) = d.dict("error") {
                    return Ok(Err(e.get("message").map_or(String::new(), |m| m.py_str())));
                }
                return Ok(Ok(d.dict("result").unwrap_or_default()));
            }
            let left = deadline - monotonic();
            if left <= 0.0 {
                return die(format!("Chrome 过了 {CALL_WAIT:.0} 秒还没回答 {method}{}", self.last_words()));
            }
            let mut p = libc::pollfd { fd: self.rx.as_raw_fd(), events: libc::POLLIN, revents: 0 };
            // SAFETY: p 是一个 pollfd，等到可读、断开或者到期
            let n = unsafe { libc::poll(&mut p, 1, (left * 1000.0).ceil() as i32) };
            if n < 0 {
                let e = io::Error::last_os_error();
                if e.kind() == io::ErrorKind::Interrupted {
                    continue;
                }
                return Err(e.into());
            }
            if n == 0 {
                continue;
            }
            match self.rx.read(&mut chunk) {
                Ok(0) => return die(format!("Chrome 提前退出了{}", self.last_words())),
                Ok(k) => self.buf.extend_from_slice(&chunk[..k]),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
                Err(e) => return Err(e.into()),
            }
            if self.buf.len() > MSG_MAX {
                return die(format!("Chrome 回答的 {method} 太长了"));
            }
        }
    }

    /// 叫它关掉，等它退出（Cookie 这时才写完）：到时候还没退出就杀掉、算失败
    pub fn close(mut self) -> R<()> {
        let _ = self.call("Browser.close", Dict::new()); // 常常来不及回答就退出了
        let deadline = monotonic() + EXIT_WAIT;
        loop {
            if let Some(st) = self.child.try_wait()? {
                return if st.success() {
                    Ok(())
                } else {
                    die(format!("Chrome 不是正常退出的（{st}）{}", self.last_words()))
                };
            }
            if monotonic() > deadline {
                let _ = self.child.kill();
                let _ = self.child.wait();
                return die(format!("Chrome 过了 {EXIT_WAIT:.0} 秒还没退出，已经结束了它{}", self.last_words()));
            }
            crate::py::time::sleep(0.05);
        }
    }
}

impl Drop for Chrome {
    /// 中途出错没关掉的：结束它（资料目录是临时的那一份，不要了）
    fn drop(&mut self) {
        if matches!(self.child.try_wait(), Ok(None)) {
            let _ = self.child.kill();
            let _ = self.child.wait();
        }
    }
}

/// 读回来的一条 Cookie → `Storage.setCookies` 的参数：只带它认的那几项；会话 Cookie 不带 `expires`
pub fn cookie_param(c: &Dict) -> Option<Dict> {
    let name = c.get("name")?.as_str()?.to_string();
    let domain = c.get("domain")?.as_str()?.to_string();
    let out = crate::dict! { "name" => name, "value" => c.get("value").unwrap_or_else(|| V::from("")), "domain" => domain };
    for k in ["path", "secure", "httpOnly", "sameSite", "priority", "sourceScheme", "sourcePort", "partitionKey"] {
        if let Some(v) = c.get(k).filter(|v| !v.is_none()) {
            out.set(k, v);
        }
    }
    let session = c.get("session").is_some_and(|s| s.truthy());
    if let Some(e) = c.get("expires").filter(|e| e.isinstance_num() && !session) {
        // -1 是会话 Cookie
        if e.as_num().is_some_and(|x| x > 0.0) {
            out.set("expires", e);
        }
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cookie_params_keep_what_set_cookies_takes() {
        let got = crate::dict! {
            "name" => "sessionKey", "value" => "sk", "domain" => ".claude.example", "path" => "/", "expires" => 1.9e9,
            "size" => 12, "httpOnly" => true, "secure" => true, "session" => false, "sameSite" => "Lax", "priority" => "Medium",
            "sourceScheme" => "Secure", "sourcePort" => 443,
            "partitionKey" => crate::dict! { "topLevelSite" => "https://top.example", "hasCrossSiteAncestor" => false },
        };
        let p = cookie_param(&got).unwrap();
        assert!(!p.has("size") && !p.has("session"), "读回来才有的那两项不带");
        assert_eq!(p.get("expires").and_then(|e| e.as_num()), Some(1.9e9));
        assert!(p.dict("partitionKey").is_some(), "分区 Cookie 带着分区");
        let session = crate::dict! { "name" => "s", "value" => "v", "domain" => "x.example", "expires" => -1, "session" => true };
        assert!(!cookie_param(&session).unwrap().has("expires"), "会话 Cookie 不带过期时间");
        assert!(cookie_param(&crate::dict! { "value" => "v" }).is_none(), "没名字、没域名的不要");
    }

    #[test]
    fn never_uses_the_mock_keychain_or_a_debugging_port() {
        assert!(ARGS.contains(&"--remote-debugging-pipe"));
        assert!(!ARGS.iter().any(|a| a.contains("mock-keychain") || a.starts_with("--remote-debugging-port")));
    }
}
