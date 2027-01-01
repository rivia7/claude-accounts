//! 到点了起任务：后台的启动器（launch.rs 的 `serve`，每秒转一圈）每圈看一眼 [`Ticker::tick`]。平常只比两个数，任务的文件变了、到了下一个
//! 时候才读它。一次只起一个（好几个同时到点的一个一个来，也就不会几个账号同一秒一起动）；电脑睡醒、断网以后都先等一会儿，等网络、路由器连上。

use super::super::peers;
use super::task;
use crate::py::proc::getenv;
use crate::py::time::time;
use std::os::unix::process::CommandExt;
use std::process::{Child, Command, Stdio};

/// 两圈隔了这么久（秒）：电脑睡过去了，醒来再等 [`SETTLE`] 才起（刚开机、刚登录也是：补跑的不抢在网络连上以前）
const JUMP: f64 = 30.0;
/// 测试里用 CCA_SCHEDULE_SETTLE 调短
const SETTLE: f64 = 60.0;
/// 起一个会话的进程最多跑这么久（秒；电脑睡着的不算）：再久的当它卡住了，结束它（会话已经起来了的不受影响）。大仓库检出一份、试三个账号都要时间
const START_MAX: f64 = 3600.0;
/// 没有要跑的、文件也没变：最多隔这么久再看一眼（秒；钟改过、换了时区也跟得上）
const LOOK: f64 = 300.0;

#[derive(Default)]
pub struct Ticker {
    /// 正在起的那一个、什么时候起的
    child: Option<(Child, f64)>,
    stamp: peers::Stamp,
    /// 下一次什么时候看；上一圈是什么时候；在这以前先不起（都是墙上的钟）
    next: f64,
    last: f64,
    hold: f64,
}

fn settle() -> f64 {
    getenv("CCA_SCHEDULE_SETTLE").and_then(|v| v.parse().ok()).unwrap_or(SETTLE)
}

/// 有没有开着的任务：有的话启动器要一直开着
pub fn wanted() -> bool {
    task::load().iter().any(|t| t.on)
}

impl Ticker {
    /// 正在起会话：换版本、退出以前等它一下
    pub fn busy(&self) -> bool {
        self.child.is_some()
    }

    pub fn tick(&mut self) {
        let now = time();
        let step = if self.last == 0.0 { f64::INFINITY } else { now - self.last };
        if step > JUMP {
            self.hold = now + settle();
        }
        if step < 0.0 {
            self.next = 0.0; // 钟往回拨了
            self.hold = self.hold.min(now + settle());
        }
        if let Some((_, since)) = self.child.as_mut().filter(|_| !(0.0..=JUMP).contains(&step)) {
            *since += step; // 睡过去的、拨钟拨掉的，不算它跑了那么久
        }
        self.last = now;
        if let Some((c, since)) = self.child.as_mut() {
            match c.try_wait() {
                Ok(None) if now - *since < START_MAX => return,
                Ok(None) => {
                    let _ = c.kill();
                    let _ = c.wait();
                }
                _ => {}
            }
            self.child = None;
            self.next = 0.0; // 还有别的到点了的，接着起
        }
        let stamp = task::stamp();
        if now < self.hold || (stamp == self.stamp && now < self.next) {
            return;
        }
        self.stamp = stamp;
        let all = task::load_mended();
        let first = all.iter().filter_map(|t| t.due(now).map(|d| (d, t))).min_by(|a, b| a.0.total_cmp(&b.0));
        if let Some((due, t)) = first {
            // 先记下这一次处理过了再起：起它的进程出什么事也不会一直重来
            let until = t.retry.as_ref().filter(|r| r.due == due).map(|r| r.until);
            let noted = task::change(&t.id, |t| {
                t.done = t.done.max(due);
                t.retry = None;
            });
            if noted.is_some() {
                let (due, until) = (due.to_string(), until.map(|u| u.to_string()));
                let mut args = vec![t.id.as_str(), "--due", &due];
                args.extend(until.iter().flat_map(|u| ["--until", u.as_str()]));
                self.child = spawn(&args).map(|c| (c, now));
            }
            self.stamp = task::stamp();
        }
        self.next = all.iter().filter_map(|t| t.next(now)).fold(now + LOOK, f64::min);
    }
}

/// 另起一个进程去起它（`remote-schedule start …`）：自己一个会话，启动器换版本、终端关掉都不影响它
pub fn spawn(args: &[&str]) -> Option<Child> {
    let mut c = Command::new(std::env::current_exe().ok()?);
    c.args(["remote-schedule", "start"]).args(args);
    // SAFETY: 子进程里只调 setsid
    unsafe {
        c.pre_exec(|| {
            libc::setsid();
            Ok(())
        });
    }
    c.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).spawn().ok()
}
