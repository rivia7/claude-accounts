//! 经目录的 fd 一层层往下走（`openat` 这些），链接一律不跟：路径里哪一层被换成了指到别处的链接，也不会顺着出去。评审的项目副本
//! （读项目、写副本两边都这样走：review/copy.rs）、删评审的临时目录（mods.rs）用

use std::ffi::{CStr, CString};
use std::fs::File;
use std::io;
use std::os::fd::{AsRawFd, FromRawFd, OwnedFd};

/// 打开文件夹：只读、必须是文件夹、是链接的不跟
const DIR_FLAGS: libc::c_int = libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;

pub fn cstr(name: &[u8]) -> io::Result<CString> {
    CString::new(name).map_err(|_| io::Error::from(io::ErrorKind::InvalidInput))
}

/// 系统调用的返回值：负的是出错
pub fn ok(rc: libc::c_int) -> io::Result<libc::c_int> {
    if rc < 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(rc)
}

#[allow(clippy::unnecessary_cast)] // st_mode、S_IF* 在 macOS 上是 16 位，Linux 上是 32 位
fn kind(st: &libc::stat) -> u32 {
    st.st_mode as u32 & libc::S_IFMT as u32
}

#[allow(clippy::unnecessary_cast)]
pub fn is_dir(st: &libc::stat) -> bool {
    kind(st) == libc::S_IFDIR as u32
}

#[allow(clippy::unnecessary_cast)]
pub fn is_file(st: &libc::stat) -> bool {
    kind(st) == libc::S_IFREG as u32
}

#[allow(clippy::unnecessary_cast)]
pub fn is_link(st: &libc::stat) -> bool {
    kind(st) == libc::S_IFLNK as u32
}

/// 权限的那几位
#[allow(clippy::unnecessary_cast)]
pub fn perm(st: &libc::stat) -> u32 {
    st.st_mode as u32 & 0o777
}

/// 一个文件夹：往下走都经它的 fd，不跟链接
pub struct Dir(OwnedFd);

impl Dir {
    /// 打开 p（最后一层是链接的不开；上面几层照常解开）
    pub fn open(p: &str) -> io::Result<Dir> {
        let c = cstr(p.as_bytes())?;
        // SAFETY: c 是以 0 结尾的路径；返回的 fd 是新开的，只归这里
        Ok(Dir(unsafe { OwnedFd::from_raw_fd(ok(libc::open(c.as_ptr(), DIR_FLAGS))?) }))
    }

    pub fn fd(&self) -> libc::c_int {
        self.0.as_raw_fd()
    }

    /// 里面的一个文件夹；没有、不是文件夹（链接也不算）是 Err
    pub fn sub(&self, name: &CStr) -> io::Result<Dir> {
        // SAFETY: fd 开着，name 以 0 结尾；返回的 fd 是新开的
        Ok(Dir(unsafe { OwnedFd::from_raw_fd(ok(libc::openat(self.fd(), name.as_ptr(), DIR_FLAGS))?) }))
    }

    /// 同上，没有就建；是文件、链接的先删掉
    pub fn enter(&self, name: &CStr) -> io::Result<Dir> {
        if let Ok(d) = self.sub(name) {
            return Ok(d);
        }
        self.remove(name)?;
        // SAFETY: fd 开着，name 以 0 结尾
        ok(unsafe { libc::mkdirat(self.fd(), name.as_ptr(), 0o755) })?;
        self.sub(name)
    }

    /// 里面一项的样子（是链接的说链接自己）
    pub fn stat(&self, name: &CStr) -> Option<libc::stat> {
        let mut st = std::mem::MaybeUninit::<libc::stat>::uninit();
        // SAFETY: fd 开着，name 以 0 结尾，st 够大；返回 0 时它填好了
        unsafe {
            let rc = libc::fstatat(self.fd(), name.as_ptr(), st.as_mut_ptr(), libc::AT_SYMLINK_NOFOLLOW);
            (rc == 0).then(|| st.assume_init())
        }
    }

    /// 里面的一个链接指到哪；不是链接是 None
    pub fn link_of(&self, name: &CStr) -> Option<Vec<u8>> {
        let mut buf = vec![0u8; 4096];
        // SAFETY: fd 开着，name 以 0 结尾，长度照实给
        let n = unsafe { libc::readlinkat(self.fd(), name.as_ptr(), buf.as_mut_ptr().cast(), buf.len()) };
        buf.truncate(usize::try_from(n).ok()?);
        Some(buf)
    }

    pub fn names(&self) -> io::Result<Vec<CString>> {
        // SAFETY: 另开一个 fd 交给 fdopendir（它接管，closedir 时关掉）；readdir 返回的名字以 0 结尾，到下一次 readdir 以前有效
        unsafe {
            let fd = ok(libc::openat(self.fd(), c".".as_ptr(), DIR_FLAGS))?;
            let d = libc::fdopendir(fd);
            if d.is_null() {
                let e = io::Error::last_os_error();
                libc::close(fd);
                return Err(e);
            }
            let mut out = Vec::new();
            loop {
                let e = libc::readdir(d);
                if e.is_null() {
                    break;
                }
                let n = CStr::from_ptr((*e).d_name.as_ptr());
                if !matches!(n.to_bytes(), b"." | b"..") {
                    out.push(n.to_owned());
                }
            }
            libc::closedir(d);
            Ok(out)
        }
    }

    /// 删掉里面的一项（文件夹连同里面的；链接只删它自己）。没有不算错。只给自己的目录用：打不开、只读的文件夹先放开
    pub fn remove(&self, name: &CStr) -> io::Result<()> {
        // SAFETY: fd 开着，name 以 0 结尾
        let Err(e) = ok(unsafe { libc::unlinkat(self.fd(), name.as_ptr(), 0) }) else { return Ok(()) };
        match e.raw_os_error() {
            Some(libc::ENOENT) => return Ok(()),
            Some(libc::EPERM | libc::EISDIR) => {} // 是文件夹
            _ => return Err(e),
        }
        let d = match self.sub(name) {
            // 权限被改成了 000 这些的：先放开它自己（不跟链接）再开
            Err(e) if e.raw_os_error() == Some(libc::EACCES) => {
                // SAFETY: fd 开着，name 以 0 结尾
                unsafe { libc::fchmodat(self.fd(), name.as_ptr(), 0o700, libc::AT_SYMLINK_NOFOLLOW) };
                self.sub(name)?
            }
            d => d?,
        };
        // SAFETY: d 开着；只读的文件夹里删不掉东西，先放开
        unsafe { libc::fchmod(d.fd(), 0o700) };
        for n in d.names()? {
            d.remove(&n)?;
        }
        // SAFETY: 同上
        ok(unsafe { libc::unlinkat(self.fd(), name.as_ptr(), libc::AT_REMOVEDIR) }).map(drop)
    }

    pub fn create(&self, name: &CStr, mode: u32) -> io::Result<File> {
        let flags = libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        // SAFETY: fd 开着，name 以 0 结尾；返回的 fd 是新开的
        Ok(unsafe { File::from_raw_fd(ok(libc::openat(self.fd(), name.as_ptr(), flags, mode as libc::c_uint))?) })
    }

    /// 新建一个文件，写好内容
    pub fn write(&self, name: &CStr, data: &[u8]) -> io::Result<()> {
        self.remove(name)?;
        io::Write::write_all(&mut self.create(name, 0o644)?, data)
    }

    /// 打开里面的一个普通文件来读：是链接、不是普通文件的不开（管道这些也不会卡住）
    pub fn read(&self, name: &CStr) -> io::Result<File> {
        let flags = libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK | libc::O_CLOEXEC;
        // SAFETY: fd 开着，name 以 0 结尾；返回的 fd 是新开的
        let f = unsafe { File::from_raw_fd(ok(libc::openat(self.fd(), name.as_ptr(), flags))?) };
        if !f.metadata()?.is_file() {
            return Err(io::Error::from(io::ErrorKind::InvalidInput));
        }
        Ok(f)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::{symlink, PermissionsExt};

    /// 删的时候：换进去的链接只删它自己，指到的不动；打不开、只读的文件夹照样删得掉
    #[test]
    fn remove_does_not_follow_links() {
        let base = std::env::temp_dir().join(format!("cca-dirfd-{}", std::process::id()));
        let (mine, other) = (base.join("mine"), base.join("other"));
        std::fs::create_dir_all(mine.join("a/b")).unwrap();
        std::fs::create_dir_all(&other).unwrap();
        std::fs::write(other.join("keep.txt"), "x").unwrap();
        std::fs::write(mine.join("a/b/f.txt"), "x").unwrap();
        symlink(&other, mine.join("a/link")).unwrap();
        std::fs::create_dir(mine.join("locked")).unwrap();
        std::fs::write(mine.join("locked/f"), "x").unwrap();
        std::fs::set_permissions(mine.join("locked"), std::fs::Permissions::from_mode(0o000)).unwrap();
        std::fs::set_permissions(mine.join("a"), std::fs::Permissions::from_mode(0o500)).unwrap();
        let before = std::fs::metadata(&other).unwrap().permissions().mode();
        let up = Dir::open(base.to_str().unwrap()).unwrap();
        up.remove(c"mine").unwrap();
        assert!(!mine.exists());
        assert!(other.join("keep.txt").exists());
        assert_eq!(std::fs::metadata(&other).unwrap().permissions().mode(), before, "指到的文件夹的权限不动");
        std::fs::remove_dir_all(&base).unwrap();
    }
}
