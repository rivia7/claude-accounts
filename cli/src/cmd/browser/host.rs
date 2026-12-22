//! 这台 Mac 自己的硬件：账号的浏览器用「真实硬件」（过验证，`identity::HOST`）时网站看到的就是它（docs/dev/browser.md「真实硬件」）。
//! 芯片、核数、内存、硬盘、macOS 的版本，照 sysctl、statfs 读，一个进程只读一次（不起外部命令）。读不出来的（Linux 上、读到的不像话）
//! 是 None：这时照配置里留着的那一款机型（identity.rs）。

/// 这台 Mac 的硬件
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Host {
    /// `Apple M2 Pro`（`machdep.cpu.brand_string`）
    pub chip: String,
    /// 网页读到的核数（`navigator.hardwareConcurrency`）：逻辑核的个数（`hw.logicalcpu`），和 Chrome 报的一样
    pub cores: i64,
    /// 内存，GB（`hw.memsize`）
    pub memory_gb: i64,
    /// 系统所在的那块硬盘一共多大，GB（1000³ 字节，`statfs("/")`；512 GB 的约 494）：Chrome 照它的六成给网站存东西
    pub disk_gb: i64,
    /// `27.3.0`（`kern.osproductversion` 补齐三段：Chrome 报的 platformVersion 就是这样）
    pub os: String,
}

/// 这台 Mac 的硬件：读不出来的是 None。测试的沙箱里（HOME 换过：`dock::home_swapped`）照 `CCA_HOST_MAC`，不读这台电脑的：
/// `芯片|核数|内存|硬盘|系统`（`Apple M4|10|16|494|26.7.4`）是假的这么一台，别的（`none`）是读不出来
#[cfg(not(test))]
pub fn host() -> Option<Host> {
    static HOST: std::sync::OnceLock<Option<Host>> = std::sync::OnceLock::new();
    HOST.get_or_init(|| match crate::py::proc::getenv("CCA_HOST_MAC") {
        Some(fake) if crate::cmd::dock::home_swapped() => parse(&fake),
        _ => probe(),
    })
    .clone()
}

/// 单元测试里不读这台电脑的（测试机是 Linux，这台 Mac 上读到的又各不一样）：要的用例自己给一份（[`tests::with_host`]）
#[cfg(test)]
pub fn host() -> Option<Host> {
    tests::HOST.with(|h| h.borrow().clone())
}

/// 读到的合不合规矩：芯片的名字不长、没有控制字符，核数、内存、硬盘是正的，系统是 `X.Y.Z`
fn sane(h: Host) -> Option<Host> {
    let chip_ok = !h.chip.is_empty() && h.chip.chars().count() <= 64 && !h.chip.chars().any(char::is_control);
    let os_ok = crate::re!(r"^\d{1,3}\.\d{1,3}\.\d{1,3}$").matches(&h.os);
    (chip_ok && os_ok && (1..=1024).contains(&h.cores) && (1..=65536).contains(&h.memory_gb) && h.disk_gb > 0).then_some(h)
}

/// `CCA_HOST_MAC` 写的那一台：`芯片|核数|内存|硬盘|系统`；样子不对的是 None
fn parse(text: &str) -> Option<Host> {
    let parts: Vec<&str> = text.split('|').collect();
    let [chip, cores, memory, disk, os] = parts.as_slice() else { return None };
    sane(Host {
        chip: chip.trim().to_string(),
        cores: cores.trim().parse().ok()?,
        memory_gb: memory.trim().parse().ok()?,
        disk_gb: disk.trim().parse().ok()?,
        os: three_parts(os)?,
    })
}

/// `27.3` → `27.3.0`；不是版本号的是 None
fn three_parts(v: &str) -> Option<String> {
    let parts: Vec<&str> = v.trim().split('.').collect();
    if parts.is_empty()
        || parts.len() > 3
        || parts.iter().any(|p| p.is_empty() || p.len() > 3 || !p.bytes().all(|b| b.is_ascii_digit()))
    {
        return None;
    }
    let mut out: Vec<String> =
        parts.iter().map(|p| p.trim_start_matches('0').to_string()).map(|p| if p.is_empty() { "0".into() } else { p }).collect();
    out.resize(3, "0".into());
    Some(out.join("."))
}

#[cfg(target_os = "macos")]
#[cfg_attr(test, allow(dead_code))]
fn probe() -> Option<Host> {
    let mem = sysctl_int("hw.memsize")?;
    sane(Host {
        chip: sysctl_text("machdep.cpu.brand_string")?,
        cores: sysctl_int("hw.logicalcpu").or_else(|| sysctl_int("hw.ncpu"))?,
        memory_gb: (mem + (1 << 29)) >> 30,
        disk_gb: disk_gb("/")?,
        os: three_parts(&sysctl_text("kern.osproductversion")?)?,
    })
}

#[cfg(not(target_os = "macos"))]
#[cfg_attr(test, allow(dead_code))]
fn probe() -> Option<Host> {
    None
}

#[cfg(target_os = "macos")]
fn sysctl_text(name: &str) -> Option<String> {
    let c = std::ffi::CString::new(name).ok()?;
    let mut len: libc::size_t = 0;
    // SAFETY: 先只问要多长（不给缓冲区），再读进那么长的缓冲区；len 一直是缓冲区的长度
    if unsafe { libc::sysctlbyname(c.as_ptr(), std::ptr::null_mut(), &mut len, std::ptr::null_mut(), 0) } != 0
        || len == 0
        || len > 4096
    {
        return None;
    }
    let mut buf = vec![0u8; len];
    // SAFETY: 同上
    if unsafe { libc::sysctlbyname(c.as_ptr(), buf.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) } != 0 {
        return None;
    }
    buf.truncate(len);
    while buf.last() == Some(&0) {
        buf.pop();
    }
    String::from_utf8(buf).ok().map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

/// 整数的一项：4 个字节的（`hw.logicalcpu`）和 8 个字节的（`hw.memsize`）都认
#[cfg(target_os = "macos")]
fn sysctl_int(name: &str) -> Option<i64> {
    let c = std::ffi::CString::new(name).ok()?;
    let mut v = [0u8; 8];
    let mut len: libc::size_t = v.len();
    // SAFETY: v 有 8 个字节，len 是它的长度；系统写进去几个字节记在 len 里
    if unsafe { libc::sysctlbyname(c.as_ptr(), v.as_mut_ptr().cast(), &mut len, std::ptr::null_mut(), 0) } != 0 {
        return None;
    }
    match len {
        4 => Some(i64::from(u32::from_ne_bytes([v[0], v[1], v[2], v[3]]))),
        8 => i64::try_from(u64::from_ne_bytes(v)).ok(),
        _ => None,
    }
}

#[cfg(target_os = "macos")]
fn disk_gb(path: &str) -> Option<i64> {
    let c = std::ffi::CString::new(path).ok()?;
    // SAFETY: statfs 是只有数和定长数组的 C 结构，全零是合法的初值；调用期间 c 和 s 都有效
    let mut s: libc::statfs = unsafe { std::mem::zeroed() };
    if unsafe { libc::statfs(c.as_ptr(), &mut s) } != 0 {
        return None;
    }
    let bytes = u128::from(s.f_blocks) * u128::from(s.f_bsize);
    i64::try_from(bytes / 1_000_000_000).ok().filter(|g| *g > 0)
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use std::cell::RefCell;

    thread_local! {
        pub static HOST: RefCell<Option<Host>> = const { RefCell::new(None) };
    }

    /// 测试用的一台 Mac（Mac mini M4 Pro）
    pub fn mini() -> Host {
        Host { chip: "Apple M4 Pro".into(), cores: 14, memory_gb: 24, disk_gb: 994, os: "26.7.4".into() }
    }

    /// 在 f 里这台 Mac 是 h（None：读不出来）
    pub fn with_host<T>(h: Option<Host>, f: impl FnOnce() -> T) -> T {
        let was = HOST.with(|x| x.replace(h));
        let out = f();
        HOST.with(|x| *x.borrow_mut() = was);
        out
    }

    #[test]
    fn versions_get_three_parts() {
        for (v, want) in [("27.3", Some("27.3.0")), ("26.7.4", Some("26.7.4")), ("15", Some("15.0.0")), ("15.07", Some("15.7.0"))] {
            assert_eq!(three_parts(v).as_deref(), want, "{v}");
        }
        for v in ["", "x", "1.2.3.4", "27.", "1234.1", "27.3b"] {
            assert_eq!(three_parts(v), None, "{v}");
        }
        assert!(sane(mini()).is_some());
        assert!(sane(Host { cores: 0, ..mini() }).is_none() && sane(Host { chip: "Apple\nM2".into(), ..mini() }).is_none());
        assert!(sane(Host { os: "27.3".into(), ..mini() }).is_none(), "系统要补齐三段");
    }

    /// 测试的沙箱里假的那一台（CCA_HOST_MAC）：五样都对才认，系统补齐三段；none、少一样、多一样、数不对的都是读不出来
    #[test]
    fn fake_mac_for_sandboxes() {
        assert_eq!(parse("Apple M4 Pro|14|24|994|26.7.4"), Some(mini()));
        assert_eq!(parse("Apple M4|10|16|494|27.3").map(|h| h.os), Some("27.3.0".into()));
        for bad in [
            "none",
            "",
            "Apple M4|10|16|494",
            "Apple M4|10|16|494|26.7.4|x",
            "Apple M4|十|16|494|26.7.4",
            "Apple M4|10|16|0|26.7.4",
            "|10|16|494|26.7.4",
        ] {
            assert_eq!(parse(bad), None, "{bad}");
        }
    }

    /// 这台电脑上真读一次（macOS 上）：读得出来，像一台 Mac
    #[cfg(target_os = "macos")]
    #[test]
    fn this_mac_is_readable() {
        let h = probe().expect("macOS 上读得出来");
        assert!(h.cores >= 2 && h.memory_gb >= 4 && h.disk_gb >= 100, "{h:?}");
        assert!(three_parts(&h.os).as_deref() == Some(h.os.as_str()), "{h:?}");
    }
}
