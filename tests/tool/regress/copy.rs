//! 复制一个沙箱到别处：里面写着的自己的路径一起换成新的那一个。
//!
//! 回归的每一节从前面某一节的沙箱接着跑（mod.rs），几节同时跑就要各有各的一份。沙箱里到处写着它自己的路径：假命令、配置、会话记录、
//! 链接、sqlite 的库、目录名（Claude Code 把工作目录的路径写成目录名，不是字母数字的都换成 -）。沙箱的名字都一样长
//! （`cca-test.` 加 6 个字符），所以照字节原地换掉，二进制的文件也不会坏；大小、权限、修改时间照旧（照它们缓存的东西还认得）。
//! 套接字、命名管道不带：用它们的进程不在这一份里。

use regex::bytes::Regex;
use std::ffi::{OsStr, OsString};
use std::fs::{FileTimes, Metadata, OpenOptions, Permissions};
use std::io;
use std::os::unix::ffi::{OsStrExt, OsStringExt};
use std::os::unix::fs::{FileExt, PermissionsExt};
use std::path::Path;

/// 路径写成目录名时的样子：不是字母数字的都换成 -
fn slug(name: &[u8]) -> Vec<u8> {
    name.iter().map(|b| if b.is_ascii_alphanumeric() { *b } else { b'-' }).collect()
}

/// 旧的沙箱的名字（两种写法）换成新的
pub struct Names {
    rx: Regex,
    old: Vec<u8>,
    new: Vec<u8>,
}

impl Names {
    pub fn new(from: &Path, to: &Path) -> io::Result<Names> {
        let base = |p: &Path| p.file_name().map(|n| n.as_bytes().to_vec()).filter(|n| n.len() >= 12);
        let (Some(old), Some(new)) = (base(from), base(to)) else {
            return Err(io::Error::other("沙箱的名字太短：认不准"));
        };
        if old.len() != new.len() {
            return Err(io::Error::other("两个沙箱的名字要一样长：照字节原地换"));
        }
        let either = [&old, &slug(&old)].map(|n| regex::escape(&String::from_utf8_lossy(n))).join("|");
        Ok(Names { rx: Regex::new(&either).map_err(io::Error::other)?, old, new })
    }

    /// data 里要换的：（从哪开始，换成什么），长度都一样
    fn spots(&self, data: &[u8]) -> Vec<(usize, Vec<u8>)> {
        let put = |m: regex::bytes::Match| {
            let new = if m.as_bytes() == self.old { self.new.clone() } else { slug(&self.new) };
            (m.start(), new)
        };
        self.rx.find_iter(data).map(put).collect()
    }

    fn swap(&self, text: &OsStr) -> OsString {
        let mut bytes = text.as_bytes().to_vec();
        for (at, new) in self.spots(text.as_bytes()) {
            bytes[at..at + new.len()].copy_from_slice(&new);
        }
        OsString::from_vec(bytes)
    }
}

/// 被别的进程删掉了（还有后台的在收尾）：不算错
fn unless_gone(r: io::Result<()>) -> io::Result<()> {
    r.or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) })
}

/// 把 from 整个复制成 to（to 还没有，或者是个空目录）。复制的时候被删掉的文件跳过
pub fn tree(from: &Path, to: &Path, names: &Names) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    match std::fs::create_dir(to) {
        Err(e) if e.kind() != io::ErrorKind::AlreadyExists => return Err(e),
        _ => std::fs::set_permissions(to, Permissions::from_mode(0o700))?,
    }
    for entry in std::fs::read_dir(from)? {
        let entry = entry?;
        let (src, dst) = (entry.path(), to.join(names.swap(&entry.file_name())));
        let kind = entry.file_type()?;
        unless_gone(if kind.is_dir() {
            tree(&src, &dst, names)
        } else if kind.is_symlink() {
            std::fs::read_link(&src).and_then(|to| std::os::unix::fs::symlink(names.swap(to.as_os_str()), &dst))
        } else if kind.is_file() {
            file(&src, &dst, names)
        } else {
            Ok(())
        })?;
    }
    dress(to, &meta)
}

/// 权限、时间照 meta
fn dress(path: &Path, meta: &Metadata) -> io::Result<()> {
    let times = FileTimes::new().set_accessed(meta.accessed()?).set_modified(meta.modified()?);
    std::fs::File::open(path)?.set_times(times)?;
    std::fs::set_permissions(path, meta.permissions())
}

/// 复制一个文件
pub fn file(from: &Path, to: &Path, names: &Names) -> io::Result<()> {
    let meta = std::fs::symlink_metadata(from)?;
    duplicate(from, to)?;
    // 读不了的（用例把它改成了 000）照样带过去，不看内容
    let Ok(data) = std::fs::read(from) else { return Ok(()) };
    let spots = names.spots(&data);
    if !spots.is_empty() {
        std::fs::set_permissions(to, Permissions::from_mode(0o600))?;
        let out = OpenOptions::new().write(true).open(to)?;
        for (at, new) in spots {
            out.write_all_at(&new, at as u64)?;
        }
    }
    dress(to, &meta)
}

/// 一个文件原样一份。macOS 上是写时复制的（发布用的那几个文件十几 MB 一个，真的抄一遍慢）
#[cfg(target_os = "macos")]
fn duplicate(from: &Path, to: &Path) -> io::Result<()> {
    let c = |p: &Path| std::ffi::CString::new(p.as_os_str().as_bytes()).map_err(io::Error::other);
    let (a, b) = (c(from)?, c(to)?);
    // SAFETY: 两个都是以 NUL 结尾的路径，clonefile 只读它们
    if unsafe { libc::clonefile(a.as_ptr(), b.as_ptr(), 0) } == 0 {
        return Ok(());
    }
    let e = io::Error::last_os_error();
    match e.raw_os_error() {
        // 文件系统不支持、不在同一个盘上：真的抄
        Some(libc::ENOTSUP | libc::EXDEV) => std::fs::copy(from, to).map(drop),
        _ => Err(e),
    }
}

#[cfg(not(target_os = "macos"))]
fn duplicate(from: &Path, to: &Path) -> io::Result<()> {
    std::fs::copy(from, to).map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;
    use kit::fsx::{self, TempDir};

    #[test]
    fn a_copy_names_itself() {
        let base = TempDir::new("cca-copy-");
        let (a, b) = (base.join("cca-test.AAAAAA"), base.join("cca-test.BBBBBB"));
        let dir = a.join("home/.claude/projects/-T-cca-test-AAAAAA-home");
        fsx::write(dir.join("x.jsonl"), format!("{{\"cwd\": \"{}/home\"}}\n", a.display()));
        // 二进制的、里面有好几处
        let mut blob = vec![0u8, 255, 10];
        blob.extend(a.as_os_str().as_bytes());
        blob.push(0);
        blob.extend(b"-T-cca-test-AAAAAA-home cca-test.AAAAAB");
        fsx::write(a.join("db.sqlite"), &blob);
        fsx::write(a.join("same"), "cca-test.CCCCCC");
        fsx::chmod(a.join("db.sqlite"), 0o400);
        std::os::unix::fs::symlink(a.join("same"), a.join("link")).unwrap();
        std::os::unix::fs::symlink("same", a.join("near")).unwrap();
        let stamp = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::new(1_700_000_000, 123_456_789);
        for name in ["same", "home"] {
            std::fs::File::open(a.join(name)).unwrap().set_times(FileTimes::new().set_modified(stamp)).unwrap();
        }
        fsx::chmod(a.join("home"), 0o500);
        let _sock = std::os::unix::net::UnixListener::bind(a.join("sock")).ok();

        tree(&a, &b, &Names::new(&a, &b).unwrap()).unwrap();
        let said = fsx::read_text(b.join("home/.claude/projects/-T-cca-test-BBBBBB-home/x.jsonl"));
        assert_eq!(said, format!("{{\"cwd\": \"{}/home\"}}\n", b.display()));
        let mut want = vec![0u8, 255, 10];
        want.extend(b.as_os_str().as_bytes());
        want.push(0);
        want.extend(b"-T-cca-test-BBBBBB-home cca-test.AAAAAB");
        assert_eq!(fsx::read(b.join("db.sqlite")), want);
        assert_eq!((fsx::mode(b.join("db.sqlite")), fsx::mode(b.join("home"))), (0o400, 0o500));
        assert_eq!(std::fs::read_link(b.join("link")).unwrap(), b.join("same"));
        assert_eq!(std::fs::read_link(b.join("near")).unwrap(), Path::new("same"));
        for name in ["same", "home"] {
            assert_eq!(std::fs::metadata(b.join(name)).unwrap().modified().unwrap(), stamp, "{name} 的修改时间照旧");
        }
        assert!(!b.join("sock").exists(), "套接字不带");
        assert_eq!(fsx::read(a.join("db.sqlite")), blob, "原来的那一份不动");
        fsx::chmod(a.join("home"), 0o700);
        fsx::chmod(b.join("home"), 0o700);
    }

    #[test]
    fn names_must_be_the_same_length() {
        let base = TempDir::new("cca-copy-");
        let a = base.join("cca-test.AAAAAA");
        assert!(Names::new(&a, &base.join("cca-test.BB")).is_err());
        assert!(Names::new(&base.join("a"), &base.join("b")).is_err(), "名字太短：认不准");
    }
}
