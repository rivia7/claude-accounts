//! 排队（docs/dev/fingerprint.md「排队」）：这台设备上一次只检测一个账号。三种工具的、自动和主动的、终端里和 App、手机上点的都排
//! 这一个队，先来的先查；上一个查完以后随机隔一会儿（PAUSE，1～3 分钟）再开始下一个，不连着问。
//!
//! ~/.cca/fingerprint 里：`queue/` 下一个排着的检测一个号（文件名是开始排队的时间（纳秒，补齐 20 位）和进程号，排着的进程拿着它的锁：
//! 进程没了锁就没了，号作废，看到的顺手删掉）；号先建成 . 开头的临时文件、拿了锁再改名放进去，看得到的号总有人拿着锁（拿得到锁的就是
//! 进程没了）。`queue.lock` 是正在查的那一个拿着的锁（fp-sample 拿着到它结束），`queue.json` 记着下一个最早什么时候开始
//! （{"next": 时间}：真的问了的检测结束时写）。

use crate::cmd::arity;
use crate::core::base::CCA_HOME;
use crate::dict;
use crate::out;
use crate::py::fs;
use crate::py::obj::V;
use crate::py::path;
use crate::py::time::{sleep, time};
use crate::py::R;
use std::os::unix::fs::OpenOptionsExt;
use std::os::unix::io::AsRawFd;

/// 两个账号的检测之间随机隔多久（秒）：上一个结束到下一个开始。CCA_FP_PAUSE（「最短-最长」或者一个数）只给测试用
pub const PAUSE: (f64, f64) = (60.0, 180.0);
/// 排着的时候多久看一眼排到了没有
const POLL: f64 = 0.5;

fn fp_file(name: &str) -> String {
    path::join_all(&[&CCA_HOME, "fingerprint", name])
}

fn queue_dir() -> String {
    fp_file("queue")
}

fn flock(f: &std::fs::File, op: libc::c_int) -> bool {
    // SAFETY: f 开着，fd 有效
    unsafe { libc::flock(f.as_raw_fd(), op) == 0 }
}

/// 隔多久的范围（PAUSE；CCA_FP_PAUSE 改的）
fn pause_range() -> (f64, f64) {
    let Ok(s) = std::env::var("CCA_FP_PAUSE") else { return PAUSE };
    let num = |x: &str| x.trim().parse::<f64>().ok().filter(|n| *n >= 0.0 && n.is_finite());
    match s.split_once('-') {
        Some((a, b)) => match (num(a), num(b)) {
            (Some(a), Some(b)) if a <= b => (a, b),
            _ => PAUSE,
        },
        None => num(&s).map_or(PAUSE, |n| (n, n)),
    }
}

/// 这一次隔多久：范围里随机取（系统的随机源）
fn pause() -> f64 {
    let (lo, hi) = pause_range();
    let b = crate::py::rand::urandom(4);
    let r = u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as f64 / u32::MAX as f64;
    lo + (hi - lo) * r
}

/// 排到了：拿着 queue.lock（放开以前别的检测排着）
pub struct Turn {
    _lock: std::fs::File,
    /// 这一次真的问了（起了会话）：放开时记下下一个最早什么时候开始（没问的——排到了却不该查了——不让后面的等）
    pub asked: bool,
}

impl Drop for Turn {
    fn drop(&mut self) {
        if self.asked {
            let next = time() + pause();
            let _ = fs::save_json(&fp_file("queue.json"), &V::Dict(dict! { "next" => next }), Some(0o600), false);
        }
    }
}

/// 一个号还有没有人拿着（拿得到锁的是进程没了：顺手删掉）
fn live(p: &str) -> bool {
    let Ok(f) = std::fs::File::open(p) else { return false };
    if flock(&f, libc::LOCK_SH | libc::LOCK_NB) {
        let _ = std::fs::remove_file(p);
        return false;
    }
    true
}

/// 排着的号（还有人拿着的），先来的在前
fn tickets() -> Vec<String> {
    let dir = queue_dir();
    fs::listdir_sorted(&dir).unwrap_or_default().into_iter().filter(|n| !n.starts_with('.') && live(&path::join(&dir, n))).collect()
}

/// 有没有检测正在查（queue.lock 有人拿着）
fn busy() -> bool {
    let Ok(f) = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(fp_file("queue.lock")) else { return false };
    !flock(&f, libc::LOCK_SH | libc::LOCK_NB)
}

/// 排队：领一个号，等到排在最前面、拿到 queue.lock，返回拿着的；stop() 是真的（被打断了）时不等了，是 None。领不到号（~/.cca 写不了）
/// 时不看先后，等 queue.lock 空出来就查；queue.lock 都开不了时不排队（None 以外照样查不了：是 None，fp-sample 照没检测成说）
pub fn wait_turn(stop: &dyn Fn() -> bool) -> Option<Turn> {
    let dir = queue_dir();
    let _ = fs::makedirs(&dir);
    let lock = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(fp_file("queue.lock")).ok()?;
    let ns = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    let name = format!("{ns:020}-{}", std::process::id());
    let mine = path::join(&dir, &name);
    let tmp = path::join(&dir, &format!(".{name}"));
    let ticket = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&tmp).ok();
    let ticket = ticket.filter(|f| flock(f, libc::LOCK_EX | libc::LOCK_NB) && std::fs::rename(&tmp, &mine).is_ok());
    if ticket.is_none() {
        let _ = std::fs::remove_file(&tmp);
    }
    loop {
        if stop() {
            let _ = std::fs::remove_file(&mine);
            return None;
        }
        let first = ticket.is_none() || tickets().first().is_some_and(|n| *n == name);
        if first && flock(&lock, libc::LOCK_EX | libc::LOCK_NB) {
            let _ = std::fs::remove_file(&mine);
            return Some(Turn { _lock: lock, asked: false });
        }
        sleep(POLL);
    }
}

/// 上一个检测完以后隔够了再开始（queue.json 记的时间；最多等 PAUSE 的上限，钟拨过了也不会一直等）。stop() 时不等了，是 false
pub fn pause_after_last(stop: &dyn Fn() -> bool) -> bool {
    let next = fs::load_quiet(&fp_file("queue.json")).and_then(|v| v.as_dict()).and_then(|d| d.get("next")?.as_num());
    let Some(next) = next else { return true };
    let until = next.min(time() + pause_range().1);
    loop {
        if stop() {
            return false;
        }
        let left = until - time();
        if left <= 0.0 {
            return true;
        }
        sleep(left.min(POLL));
    }
}

/// 这台设备上正在查的、排着队的检测有几个
pub fn ahead() -> usize {
    tickets().len() + usize::from(busy())
}

/// `py fp-queue`：两行。这台设备上正在查的、排着队的模型检测有几个；同一个 Team 里正在检测的别的设备（lease.rs，没有是空行）。
/// bash 的 cmd_fingerprint 开始前照它说一句要排在它们后面、要等那台设备
pub fn cmd_fp_queue(args: &[String]) -> R<()> {
    arity("cmd_fp_queue", args, 0, 0)?;
    out!("{}", ahead());
    out!("{}", super::lease::holder().unwrap_or_default());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pauses_are_random_within_the_range() {
        let (lo, hi) = pause_range();
        for _ in 0..50 {
            let p = pause();
            assert!((lo..=hi).contains(&p), "{p}");
        }
        if std::env::var_os("CCA_FP_PAUSE").is_none() {
            assert_eq!((lo, hi), PAUSE);
        }
    }
}
