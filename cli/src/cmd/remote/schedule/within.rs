//! 收拾 worktree 以前（branch.rs）看还有没有人在里面：续接的会话、停在那个文件夹里的终端。照「有终端的程序，工作目录在不在里面」看：工具、shell
//! 都在终端里跑。没有终端的不算：会话留在后台的服务，文件夹收走了它也没有用。看不到的（别人的进程、没有 /proc）当没有：到这一步要去掉的都是再检出来
//! 就有的东西，没提交的改动另外看。

use crate::py::path;

/// dir 里有哪个有终端的程序：`名字（进程号）`；没有是 None
pub fn someone(dir: &str) -> Option<String> {
    another(dir, &[])
}

/// 同上，不算 not 里的几个（自己就是在里面起来的）
pub fn another(dir: &str, not: &[i64]) -> Option<String> {
    // macOS 的文件系统多半不分大小写，写法不一样也是同一个
    let fold = |s: &str| if cfg!(target_os = "macos") { s.to_lowercase() } else { s.to_string() };
    let top = fold(&path::realpath(dir));
    let inside = |cwd: &str| fold(cwd).strip_prefix(&top).is_some_and(|rest| rest.is_empty() || rest.starts_with('/'));
    let mut all = on_terminals().into_iter().filter(|(pid, _, _)| !not.contains(&i64::from(*pid)));
    all.find(|(_, _, cwd)| inside(cwd)).map(|(pid, name, _)| format!("{name}（{pid}）"))
}

/// 有控制终端的程序：(进程号, 名字, 工作目录)
#[cfg(target_os = "macos")]
fn on_terminals() -> Vec<(i32, String, String)> {
    let mut pids = vec![0 as libc::pid_t; 4096];
    loop {
        // SAFETY: pids 有这么多字节，proc_listallpids 只往里写这么多，返回有几个
        let n = unsafe { libc::proc_listallpids(pids.as_mut_ptr().cast(), std::mem::size_of_val(pids.as_slice()) as i32) };
        if n <= 0 {
            return Vec::new();
        }
        if (n as usize) < pids.len() {
            pids.truncate(n as usize);
            break;
        }
        pids.resize(pids.len() * 4, 0);
    }
    let text = |s: &mut dyn Iterator<Item = &libc::c_char>| {
        let b: Vec<u8> = s.take_while(|c| **c != 0).map(|c| *c as u8).collect();
        String::from_utf8_lossy(&b).into_owned()
    };
    let one = |pid: libc::pid_t| {
        // SAFETY: 全是整数和字符数组，全零是有效的；proc_pidinfo 只往里写 size 个字节
        let (mut who, mut at): (libc::proc_bsdinfo, libc::proc_vnodepathinfo) = unsafe { (std::mem::zeroed(), std::mem::zeroed()) };
        let size = std::mem::size_of::<libc::proc_bsdinfo>() as i32;
        // SAFETY: 同上
        let got = unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDTBSDINFO, 0, (&mut who as *mut libc::proc_bsdinfo).cast(), size) };
        if got != size || who.e_tdev == u32::MAX {
            return None;
        }
        let size = std::mem::size_of::<libc::proc_vnodepathinfo>() as i32;
        let into = (&mut at as *mut libc::proc_vnodepathinfo).cast();
        // SAFETY: 同上
        if unsafe { libc::proc_pidinfo(pid, libc::PROC_PIDVNODEPATHINFO, 0, into, size) } != size {
            return None;
        }
        Some((pid, text(&mut who.pbi_comm.iter()), text(&mut at.pvi_cdir.vip_path.iter().flatten())))
    };
    pids.into_iter().filter(|p| *p > 0).filter_map(one).collect()
}

/// 同上，照 /proc
#[cfg(not(target_os = "macos"))]
fn on_terminals() -> Vec<(i32, String, String)> {
    let one = |e: std::fs::DirEntry| {
        let pid: i32 = e.file_name().to_str()?.parse().ok()?;
        let stat = std::fs::read_to_string(e.path().join("stat")).ok()?;
        // 第 2 栏是括号里的名字（里面可能有空格、括号），第 7 栏是终端（0 是没有）
        let (head, rest) = stat.rsplit_once(')')?;
        if rest.split_whitespace().nth(4)? == "0" {
            return None;
        }
        let cwd = std::fs::read_link(e.path().join("cwd")).ok()?;
        Some((pid, head.split_once('(')?.1.to_string(), cwd.to_string_lossy().into_owned()))
    };
    std::fs::read_dir("/proc").into_iter().flatten().flatten().filter_map(one).collect()
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
pub mod tests {
    use super::super::super::pty::{self, Size};
    use super::*;
    use crate::py::proc::Cmd;
    use std::os::fd::OwnedFd;
    use std::process::Child;

    /// 一个在 dir 里、有终端的程序（用例里当续接的会话）；不要了的时候结束它
    pub struct Seat(Child, #[allow(dead_code)] OwnedFd);

    impl Seat {
        pub fn in_dir(dir: &str) -> Seat {
            let (master, slave) = pty::open(None, Size { cols: 80, rows: 24 }).unwrap();
            let mut c = pty::command(&["sleep".to_string(), "60".to_string()], slave).unwrap();
            Seat(c.current_dir(dir).spawn().unwrap(), master)
        }
    }

    impl Drop for Seat {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    #[test]
    fn who_is_there() {
        let tmp = crate::py::shutil::TemporaryDirectory::new("cca-schedule.", &crate::py::fs::gettempdir()).unwrap();
        let top = path::realpath(&tmp.name);
        let (one, two) = (path::join(&top, "a b/c"), path::join(&top, "a b2"));
        [&one, &two].into_iter().for_each(|d| std::fs::create_dir_all(d).unwrap());
        assert_eq!(someone(&top), None);
        // 没有终端的不算
        let mut service = Cmd::new(["sleep", "60"]).cwd(&one).new_session().spawn().unwrap();
        assert_eq!(someone(&one), None);
        let seat = Seat::in_dir(&one);
        for d in [&one, &path::join(&top, "a b"), &top] {
            assert!(someone(d).is_some_and(|s| s == format!("sleep（{}）", seat.0.id())), "{d}");
            assert_eq!(another(d, &[i64::from(seat.0.id())]), None, "{d}");
        }
        assert_eq!(someone(&two), None, "只是名字的开头一样");
        drop(seat);
        assert_eq!(someone(&top), None);
        let _ = service.kill();
        let _ = service.wait();
    }
}
