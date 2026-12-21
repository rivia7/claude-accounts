//! 假的并行评审的接收进程（docs/dev/review.md「远程会话里的按钮」）：Codex、agy 的会话的说明文件（`~/.cca/review/<编号>.json`）
//! 和旁边的 socket，socket 上收 `POST /ev`、记下内容、照 `answer` 答（review/serve.rs 那样回 JSON）。会话的宿主照说明文件里的
//! `launcher`（启动会话的 cca：宿主的上一层）认出它是哪个会话的。`tests/remote_host.rs` 的 `review_buttons`、`kit::phone` 的
//! `a_phone_decides_review_findings` 用

use crate::harness::Ctx;
use crate::json::{self, Value};
use std::io::{Read, Write};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// 收着的那个 socket。drop 了再来一个连接就走
pub struct Receiver {
    sock: PathBuf,
    heard: Arc<Mutex<Vec<String>>>,
    answer: Arc<Mutex<String>>,
    stop: Arc<AtomicBool>,
}

impl Receiver {
    /// 在 sock 上收（先答 `{"done": 1}`：交上了一条）
    pub fn start(sock: PathBuf) -> Receiver {
        let listener = UnixListener::bind(&sock).unwrap_or_else(|e| panic!("{sock:?}：{e}"));
        let me = Receiver {
            sock,
            heard: Arc::new(Mutex::new(Vec::new())),
            answer: Arc::new(Mutex::new(r#"{"done": 1}"#.to_string())),
            stop: Arc::new(AtomicBool::new(false)),
        };
        let (heard, answer, stop) = (me.heard.clone(), me.answer.clone(), me.stop.clone());
        std::thread::spawn(move || {
            for conn in listener.incoming() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                let Ok(mut c) = conn else { continue };
                let body = read_post(&mut c);
                heard.lock().unwrap().push(body);
                let a = answer.lock().unwrap().clone();
                let _ = write!(c, "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{a}", a.len());
            }
        });
        me
    }

    /// 收到的（取走）
    pub fn heard(&self) -> Vec<Value> {
        std::mem::take(&mut *self.heard.lock().unwrap()).iter().map(|b| json::parse(b).unwrap_or(Value::Null)).collect()
    }

    /// 以后都这样答
    pub fn answer(&self, a: &str) {
        *self.answer.lock().unwrap() = a.to_string();
    }
}

impl Drop for Receiver {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        let _ = UnixStream::connect(&self.sock);
    }
}

/// 说明文件的内容：编号 id、工具 tool 的会话，启动它的 cca 是 launcher；review 是等着定的意见那一项（带前面的逗号，空的是没有）
pub fn meta(id: &str, launcher: u32, tool: &str, review: &str) -> String {
    format!(
        r#"{{"id": "{id}", "pid": {launcher}, "launcher": {launcher}, "tool": "{tool}", "since": 1, "bar": "评审 opus high"{review}}}"#
    )
}

/// 编号 id 的会话的接收进程的 socket 在哪（mods.rs 的 `sock_dir`：cca 的数据目录 cca 下面的 review 里放不下时放在系统给这个用户的
/// 临时目录（Linux 是 XDG_RUNTIME_DIR）下面的 `cca-review-<数据目录的摘要>`）；目录照接收进程那样建好（700）
pub fn sock(t: &mut Ctx, cca: &Path, id: &str) -> PathBuf {
    let mut dir = cca.join("review");
    if dir.join("00000000.sock").as_os_str().len() >= 100 {
        let home = cca.to_str().expect("临时目录的路径是 UTF-8");
        let base = short_base().expect("~/.cca 太深时要有个短的地方放 socket");
        dir = PathBuf::from(base).join(format!("cca-review-{}", &crate::crypto::sha256_hex(home.as_bytes())[..8]));
        // 在临时 HOME 外面：用例完了删掉
        let gone = dir.clone();
        t.defer(move || {
            let _ = std::fs::remove_dir_all(gone);
        });
    }
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700)).unwrap();
    dir.join(format!("{id}.sock"))
}

#[cfg(target_os = "macos")]
fn short_base() -> Option<String> {
    let mut buf = vec![0u8; 1024];
    // SAFETY: buf 可写、长度照实给；confstr 写进去的是以 NUL 结尾的字符串，返回要的长度（连 NUL）
    let n = unsafe { libc::confstr(libc::_CS_DARWIN_USER_TEMP_DIR, buf.as_mut_ptr().cast(), buf.len()) };
    (n > 0 && n <= buf.len()).then(|| String::from_utf8_lossy(&buf[..n - 1]).to_string())
}

#[cfg(not(target_os = "macos"))]
fn short_base() -> Option<String> {
    std::env::var("XDG_RUNTIME_DIR").ok().filter(|s| s.starts_with('/'))
}

/// 一个 HTTP 请求的内容（照 content-length）
fn read_post(c: &mut UnixStream) -> String {
    let _ = c.set_read_timeout(Some(Duration::from_secs(10)));
    let (mut got, mut buf) = (Vec::new(), [0u8; 4096]);
    loop {
        if let Some(end) = got.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&got[..end]).to_lowercase();
            let len = head.lines().find_map(|l| l.strip_prefix("content-length:")).and_then(|v| v.trim().parse().ok());
            let len: usize = len.unwrap_or(0);
            if got.len() >= end + 4 + len {
                return String::from_utf8_lossy(&got[end + 4..end + 4 + len]).to_string();
            }
        }
        match c.read(&mut buf) {
            Ok(0) | Err(_) => return String::new(),
            Ok(n) => got.extend_from_slice(&buf[..n]),
        }
    }
}
