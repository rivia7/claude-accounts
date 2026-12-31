//! fake-client：远程会话的测试里，会话宿主（cca-core remote-host）起的那个“客户端”，顶替 Claude Code。
//! 原来是 tests/remote_host.py 里内嵌的 Python 脚本 CLIENT（remote_relay、team_relay、web_relay 也用它）：说出来的字节、
//! 退出码都和原来一样，那几份测试照着匹配。
//!
//! 用法：cca-test fake-client 脚本的路径 [参数…]
//!
//! 测试不直接起它：kit::term::write_client 在临时目录里写一个两行的 sh 脚本（exec cca-test fake-client "$0" "$@"），把那个
//! 脚本当客户端交给宿主。所以第一个参数是那个脚本的路径，相当于 Python 的 sys.argv[0]，这里不看——带着它，进程的命令行里
//! 就有测试的临时目录，没收场的找得到（pgrep -f、运行器的 LEFTOVER）。
//!
//! 一启动报一行 `<ready 行 列 leader=… ctty=… tty=… args=[…]>`：窗口大小、是不是会话的头、打不打得开 /dev/tty（有没有控制
//! 终端）、0/1/2 是不是都是终端、收到的参数（照 Python 的写法：True / False、列表的 repr）。之后一行一条命令：
//!
//!   exit N     退出，退出码 N
//!   say 文字    回 <文字>
//!   query      问终端两件事（光标在哪 CSI 6n、背景色 OSC 11），再回 <asked>
//!   evil       一串不怀好意的字节，最后 <done>：去掉中间那条查询以后，前后两截不能在别的终端上拼成 ESC ] 52…（写剪贴板）
//!   clip       写剪贴板（OSC 52），再回 <clipped>
//!   osc 文字    写一条通知（OSC 9，像 Codex 的 tui.notifications 设成 osc9：ESC ] 9 ; 文字 BEL），再回 <osc>
//!   title 文字  写终端的标题（OSC 0：ESC ] 0 ; 文字 BEL，像 Claude Code 把会话的主题写在标题里），再回 <title>
//!   state 状态…  像 Codex 0.172.0 那样报自己的状态（OSC 7501：ESC ] 7501 ; state=状态 : app=codex ST，clear 是清掉），
//!              几个照先后一次写出去，再回 <state>
//!   note 状态 文字  写一条通知（OSC 9）、紧跟着报状态（OSC 7501），同一次写出去（Codex 写批准计划的那一句时和 done 同一帧），
//!              再回 <note>
//!   A ;; B     一行里几句照先后做（中间没在终端里打字：像 Codex 写完通知、报完状态接着起 notify）
//!   spawn 程序 参数…  起这个程序、不等它（像 Codex 起 notify：起了接着画），回 <spawned 0>（起不来是 -1）
//!   sleep 秒   等这么久再回 <slept>（和 ;; 一起用：隔开前后两句）
//!   alt        进备用屏幕、藏光标、开括号粘贴，再回 <alt>
//!   mouse      进备用屏幕、开鼠标上报（按下、拖动，SGR 的写法：像 Claude Code 的全屏界面），再回 <mouse>
//!   scroll N   像 Claude Code 的全屏界面那样翻页（手机上手指拖动的端到端，tests/ios_kit.rs）：进备用屏幕、开鼠标上报、
//!              终端不回显、有一个字节就读；第 0 行是「── scroll ready N ──」（N 连着后面的照写：「── scroll ready +9 keys ──」），
//!              最后两行是一条线和「offset 翻了几行」，中间是 N 行里的一段（翻 0 行时是最后那几行）。
//!              一格往上的滚轮（SGR 的 64）往回翻一行、往下的（65）往新的翻一行，到头了不动；
//!              一次读到的都办完再整块重画（光标挪到每一行开头写，不卷动）。收到 q：退出备用屏幕、关鼠标上报、终端换回来，
//!              回 <scrolled 翻了几行>
//!   scroll N keys  同上，像 less 那样：不开鼠标上报、开 DECCKM（方向键是 ESC O A），↑ 往回翻一行、↓ 往新的翻一行。
//!              N 写成 +M 是比一屏多 M 行（终端改了大小也是：最多往回翻 M 行）。终端改了大小照新的大小重画（不说 <size …>）
//!   scroll N btw   像 Claude Code 在普通屏幕上的 /btw：不进备用屏幕、不开鼠标上报（终端里以前的输出还在回滚里）、开 DECCKM，第 0 行
//!              一样，下面是「  /btw …」那一行、N 行里的一段（翻 0 行时是最后那几行）、提示「  ↑/↓ to scroll · … · esc to close」，底下
//!              没有别的字；一下方向键翻 3 行（带修饰的也是），滚轮不理。收到 q：擦掉、终端换回来，回 <scrolled 翻了几行>
//!   scroll N pane  像 Claude Code 在普通屏幕上开着评审的窗口：同上，画成 ╭──✕─╮ 的框，里面头一行「↑↓ 翻看 · …」，最后有一行「↑ 45
//!              more · ↓ 19 more」；一下键翻几行写在修饰里（⇧ 1、⌥ 2、⌃ 4，F7、F8 的再加 7；不带修饰的方向键 1 行），一次读到
//!              不止一下的一下都不算，滚轮不理
//!   scroll N lag=毫秒  （可以带着 keys、btw、pane）每次重画晚这么久才写出去，像隔着网络传回来：收到的滚轮、方向键照样马上翻，画好的
//!              几屏按先后排着、到点写出去，退出前排着的先写完
//!   kitty      开 kitty 键盘协议（压一层「消除歧义」：CSI > 1 u，像 Claude Code 那样），再回 <kitty>
//!   asks       回 <asks>；从这以后窗口大小变了，回 <size 行 列> 之前先问终端两件事（光标在哪 CSI 6n、键盘协议开着哪几项 CSI ? u：
//!              Codex 每次改大小都问前一句，Antigravity 问后一句），和 <size …> 同一次写出去
//!   kill       拿 SIGKILL 杀掉自己
//!   flood      两万行，最后 <flooded>（一次 write）
//!   dump       四万行（两兆多），最后 <dumped>，马上退出，退出码 6
//!   closetty   回 <closing>，把 0/1/2 都关掉，过 1.5 秒退出，退出码 4
//!   run 程序 参数…  起这个程序（会话里的钩子那样，是客户端的子进程；参数按空白分开），等它结束，回 <ran 退出码>
//!   runin 文件 程序 参数…  一样，程序的标准输入是这个文件（Claude Code 把钩子的输入写进 stdin）
//!
//! 别的行不理。标准输入读到头：回 <eof>，退出码 9。窗口大小变了（SIGWINCH）：回 <size 行 列>。收到 SIGTERM：回 <term>，
//! 退出码 5。每句话一次 write、以 \r\n 结尾（它的终端是行模式，到了外面是 \r\r\n）。
//!
//! 照原来的地方：信号不在处理函数里办，记下来、等手头这一步做完再办（Python 的处理函数也是在两条语句之间跑的），一句话
//! 不会被 <size …> 从中间插开；Python 里没人接的异常（0 号不是终端、写不出去、exit 后面不是数……）在 stderr 上说一句、
//! 退出码 1。不一样的只有一处：一句话写到一半被信号打断时接着写完（原来剩下的就丢了）。

use crate::fake::os_text;
use kit::py::{self, repr_str};
use std::collections::VecDeque;
use std::io::Write;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::time::{Duration, Instant};

pub const CMDS: &[(&str, crate::Run)] = &[("fake-client", run)];

/// 信号处理函数往这个描述符里写一个字节（信号的号）：管道的另一头由主循环来读
static WAKE: AtomicI32 = AtomicI32::new(-1);

/// 说过 asks：窗口大小变了先问终端（见最上面）
static ASKS: AtomicBool = AtomicBool::new(false);

/// 这条线程的 errno 在哪
fn errno_ptr() -> *mut libc::c_int {
    // SAFETY: 两个函数都只是给出这条线程的 errno 的地址
    unsafe {
        #[cfg(target_os = "macos")]
        return libc::__error();
        #[cfg(not(target_os = "macos"))]
        return libc::__errno_location();
    }
}

extern "C" fn on_signal(sig: libc::c_int) {
    let byte = sig as u8;
    // SAFETY: write 可以在信号处理函数里调，写的是栈上的一个字节（管道满了写不进去就算了：里面已经有没办的）；
    // errno 先存起来、完了放回去，被打断的那一步还要看它
    unsafe {
        let errno = errno_ptr();
        let saved = *errno;
        libc::write(WAKE.load(Ordering::Relaxed), std::ptr::from_ref(&byte).cast(), 1);
        *errno = saved;
    }
}

/// Python 里没人接的异常：stderr 上说一句（原来是一段 traceback，只留最后那一行的意思），退出码 1
fn die(what: &str) -> ! {
    let _ = writeln!(std::io::stderr(), "{what}");
    std::process::exit(1)
}

/// 刚才那个系统调用没成：OSError
fn os_die() -> ! {
    die(&os_text(&std::io::Error::last_os_error(), None))
}

/// os.write(1, …)：不经缓冲，一句话一次 write（被信号打断了接着写完）
fn say(text: impl AsRef<[u8]>) {
    let mut rest = text.as_ref();
    while !rest.is_empty() {
        // SAFETY: 写的就是 rest 的那些字节
        let n = unsafe { libc::write(1, rest.as_ptr().cast(), rest.len()) };
        if n >= 0 {
            rest = &rest[n as usize..];
        } else if std::io::Error::last_os_error().kind() != std::io::ErrorKind::Interrupted {
            os_die();
        }
    }
}

/// 0 号那个终端的窗口大小：（行，列）
fn size() -> (u16, u16) {
    // SAFETY: ws 清零后是有效的，TIOCGWINSZ 往里写
    unsafe {
        let mut ws: libc::winsize = std::mem::zeroed();
        if libc::ioctl(0, libc::TIOCGWINSZ as _, &mut ws) != 0 {
            os_die();
        }
        (ws.ws_row, ws.ws_col)
    }
}

/// 读空信号的管道：收到过 SIGTERM 就说一声退出；回收到过 SIGWINCH 没有
fn drain(pipe: libc::c_int) -> bool {
    let (mut term, mut winch) = (false, false);
    let mut buf = [0u8; 64];
    loop {
        // SAFETY: 往 buf 里读，不超过它的长度；管道设了不阻塞
        let n = unsafe { libc::read(pipe, buf.as_mut_ptr().cast(), buf.len()) };
        if n <= 0 {
            break; // 读空了（被打断的话，剩下的下一圈再读）
        }
        for sig in &buf[..n as usize] {
            term |= libc::c_int::from(*sig) == libc::SIGTERM;
            winch |= libc::c_int::from(*sig) == libc::SIGWINCH;
        }
    }
    if term {
        say("<term>\r\n");
        // SAFETY: 马上退出，不经收尾（原来是 os._exit）
        unsafe { libc::_exit(5) };
    }
    winch
}

/// 把到了的信号办掉。号小的先办，同一种攒了几次只办一次（Python 也是这样）
fn signals(pipe: libc::c_int) {
    if drain(pipe) {
        let (rows, cols) = size();
        let asks = if ASKS.load(Ordering::Relaxed) { "\x1b[6n\x1b[?u" } else { "" };
        say(format!("{asks}<size {rows} {cols}>\r\n"));
    }
}

/// 等 fds 里哪个读得了，最多等 limit（None：一直等）；给出读得了的那几个。被信号打断了就是一个都没有
fn readable(fds: &[libc::c_int], limit: Option<Duration>) -> Vec<libc::c_int> {
    // select，不用 poll：macOS 的 poll 对终端这类设备不保证管用
    // SAFETY: set 清零再 FD_ZERO 就是有效的；fds 里都是这个进程开着的小号描述符；timeval 是有效的
    unsafe {
        let mut set: libc::fd_set = std::mem::zeroed();
        libc::FD_ZERO(&mut set);
        for fd in fds {
            libc::FD_SET(*fd, &mut set);
        }
        let mut tv = limit.map(|d| libc::timeval { tv_sec: d.as_secs() as _, tv_usec: d.subsec_micros() as _ });
        let tv_ptr = tv.as_mut().map_or(std::ptr::null_mut(), std::ptr::from_mut);
        let max = fds.iter().copied().max().unwrap_or(0);
        if libc::select(max + 1, &mut set, std::ptr::null_mut(), std::ptr::null_mut(), tv_ptr) <= 0 {
            return Vec::new();
        }
        fds.iter().copied().filter(|fd| libc::FD_ISSET(*fd, &set)).collect()
    }
}

/// True / False
fn py_bool(b: bool) -> &'static str {
    if b {
        "True"
    } else {
        "False"
    }
}

/// sys.exit(int(文字)) 的退出码；文字不是整数是 None。认正负号、十进制数字（数字之间可以夹一个下划线）；
/// 大得 C 的 long 放不下的，Python 拿 -1 退出
fn exit_code(text: &str) -> Option<i32> {
    let (negative, digits) = match text.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, text.strip_prefix('+').unwrap_or(text)),
    };
    let well_formed = !digits.is_empty()
        && digits.bytes().all(|b| b.is_ascii_digit() || b == b'_')
        && !digits.starts_with('_')
        && !digits.ends_with('_')
        && !digits.contains("__");
    if !well_formed {
        return None;
    }
    let mut n: i64 = 0;
    for b in digits.bytes().filter(|b| *b != b'_') {
        match n.checked_mul(10).and_then(|n| n.checked_add(i64::from(b - b'0'))) {
            Some(next) => n = next,
            None => return Some(-1),
        }
    }
    // C 里把 long 截成 int
    Some((if negative { -n } else { n }) as i32)
}

/// 一行命令。要退出的在里面直接退出
fn command(line: &[u8], pipe: libc::c_int) {
    // sys.stdin 是照 UTF-8 读的：不是 UTF-8 的字节留在字符串里（surrogateescape），哪条命令都对不上，原样说回去时才出错
    let text = String::from_utf8_lossy(line);
    let cmd = py::strip(&text);
    if let Some((first, rest)) = cmd.split_once(" ;; ") {
        command(first.as_bytes(), pipe);
        command(rest.as_bytes(), pipe);
        return;
    }
    if cmd.starts_with("exit ") {
        // cmd.split()[1]
        let word = py::split(cmd).nth(1).unwrap_or_default();
        match exit_code(word) {
            Some(code) => std::process::exit(code),
            None => die(&format!("ValueError: invalid literal for int() with base 10: {}", repr_str(word))),
        }
    } else if let Some(words) = cmd.strip_prefix("say ") {
        if std::str::from_utf8(line).is_err() {
            die("UnicodeEncodeError: 'utf-8' codec can't encode character: surrogates not allowed");
        }
        say(format!("<{words}>\r\n"));
    } else if let Some(secs) = cmd.strip_prefix("sleep ") {
        std::thread::sleep(Duration::from_secs_f64(secs.trim().parse().unwrap_or(0.0)));
        say("<slept>\r\n");
    } else if let Some(rest) = cmd.strip_prefix("spawn ") {
        // 不等它，也不收它：它结束了留个僵尸，客户端退出时一起收掉
        let mut words = py::split(rest);
        let ok = words.next().is_some_and(|prog| {
            std::process::Command::new(prog)
                .args(words)
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .spawn()
                .is_ok()
        });
        say(format!("<spawned {}>\r\n", if ok { 0 } else { -1 }));
    } else if let Some(rest) = cmd.strip_prefix("run ").or_else(|| cmd.strip_prefix("runin ")) {
        // 在会话里起一个程序（会话里的钩子那样：它是这个客户端的子进程），等它结束，回它的退出码。runin 的第一个词是给它当
        // 标准输入的文件（Claude Code 把钩子的输入写进 stdin）
        let mut words = py::split(rest);
        let input = if cmd.starts_with("runin ") { words.next().and_then(|f| std::fs::File::open(f).ok()) } else { None };
        let code = words.next().map_or(-1, |prog| {
            let st = std::process::Command::new(prog)
                .args(words)
                .stdin(input.map_or_else(std::process::Stdio::null, std::process::Stdio::from))
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status();
            st.ok().and_then(|s| s.code()).unwrap_or(-1)
        });
        say(format!("<ran {code}>\r\n"));
    } else if cmd == "query" {
        say("\x1b[6n\x1b]11;?\x07<asked>\r\n");
    } else if cmd == "evil" {
        // 去掉中间那条查询以后，前后两截不能在别的终端上拼成 ESC ] 52…（写剪贴板）
        say(format!("<evil>\x1b\x1b[c]52;c;ZXZpbA==\x07\x1b[{}c<done>\r\n", "0;".repeat(300)));
    } else if cmd == "clip" {
        say("\x1b]52;c;Y2xpcA==\x07<clipped>\r\n");
    } else if let Some(words) = cmd.strip_prefix("osc ") {
        say(format!("\x1b]9;{words}\x07<osc>\r\n"));
    } else if let Some(words) = cmd.strip_prefix("title ") {
        say(format!("\x1b]0;{words}\x07<title>\r\n"));
    } else if let Some(states) = cmd.strip_prefix("state ") {
        let mut text: String = states
            .split_whitespace()
            .map(|s| match s {
                "clear" => "\x1b]7501;state=clear\x1b\\".to_string(),
                _ => format!("\x1b]7501;state={s}:app=codex\x1b\\"),
            })
            .collect();
        text.push_str("<state>\r\n");
        say(text);
    } else if let Some(rest) = cmd.strip_prefix("note ") {
        let (state, words) = rest.split_once(' ').unwrap_or((rest, ""));
        say(format!("\x1b]9;{words}\x07\x1b]7501;state={state}:app=codex\x1b\\<note>\r\n"));
    } else if cmd == "alt" {
        say("\x1b[?1049h\x1b[?25l\x1b[?2004h<alt>\r\n");
    } else if cmd == "mouse" {
        say("\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1006h<mouse>\r\n");
    } else if let Some(rest) = cmd.strip_prefix("scroll ") {
        let words: Vec<&str> = rest.split_whitespace().collect();
        let n = words.first().copied().unwrap_or("200");
        let total = n.trim_start_matches('+').parse().unwrap_or(200);
        let lag = words.iter().find_map(|w| w.strip_prefix("lag=")?.parse().ok()).map_or(Duration::ZERO, Duration::from_millis);
        let look = match () {
            () if words.contains(&"keys") => Look::Keys,
            () if words.contains(&"btw") => Look::Btw,
            () if words.contains(&"pane") => Look::Pane,
            () => Look::Wheel,
        };
        let lines = Lines { n: total, beyond: n.starts_with('+'), label: words.join(" "), look };
        scroll(lines, lag, pipe);
    } else if cmd == "kitty" {
        say("\x1b[>1u<kitty>\r\n");
    } else if cmd == "asks" {
        ASKS.store(true, Ordering::Relaxed);
        say("<asks>\r\n");
    } else if cmd == "kill" {
        // SAFETY: 给自己发 SIGKILL
        unsafe { libc::kill(libc::getpid(), libc::SIGKILL) };
    } else if cmd == "flood" {
        let mut text: String = (0..20000).map(|i| format!("line {i:06} of the flood\r\n")).collect();
        text.push_str("<flooded>\r\n");
        say(text);
    } else if cmd == "dump" {
        let mut text: String =
            (0..40000).map(|i| format!("dump {i:07} ................................................\r\n")).collect();
        text.push_str("<dumped>\r\n");
        say(text);
        std::process::exit(6);
    } else if cmd == "closetty" {
        say("<closing>\r\n");
        // SAFETY: 关掉自己的 0、1、2 号；_exit 马上退出，不经收尾（原来是 os._exit）
        unsafe {
            for fd in 0..3 {
                libc::close(fd);
            }
            // time.sleep(1.5)：中间来了信号照样办（这时处理函数里的 write、ioctl 都不成了：没人接的异常，退出码 1）
            let end = Instant::now() + Duration::from_millis(1500);
            loop {
                let left = end.saturating_duration_since(Instant::now());
                if left.is_zero() {
                    break;
                }
                if !readable(&[pipe], Some(left)).is_empty() {
                    signals(pipe);
                }
            }
            libc::_exit(4);
        }
    }
}

/// scroll 有几行：n 行，或者比一屏多 n 行（beyond）；label 是命令里 scroll 后面的那一句（写在第 0 行）；look 是哪一种样子
struct Lines {
    n: usize,
    beyond: bool,
    label: String,
    look: Look,
}

/// scroll 的几种样子（见最上面）：全屏的收滚轮（不写）、收方向键（keys），普通屏幕上的 /btw（btw）、评审的窗口（pane）
#[derive(Clone, Copy, PartialEq)]
enum Look {
    Wheel,
    Keys,
    Btw,
    Pane,
}

impl Look {
    /// 开始、退出时写的
    fn enter(self) -> &'static str {
        match self {
            Look::Wheel => "\x1b[?1049h\x1b[?1000h\x1b[?1002h\x1b[?1006h\x1b[?25l",
            Look::Keys => "\x1b[?1049h\x1b[?1h\x1b=\x1b[?25l",
            Look::Btw | Look::Pane => "\x1b[?1h\x1b=\x1b[?25l\x1b[2J",
        }
    }

    fn leave(self) -> &'static str {
        match self {
            Look::Wheel => "\x1b[?1006l\x1b[?1002l\x1b[?1000l\x1b[?25h\x1b[?1049l",
            Look::Keys => "\x1b[?1l\x1b>\x1b[?25h\x1b[?1049l",
            Look::Btw | Look::Pane => "\x1b[?1l\x1b>\x1b[?25h\x1b[2J\x1b[H",
        }
    }

    /// 屏幕有 rows 行时，会翻的是从第几行起的几行（第 0 行起算）
    fn region(self, rows: usize) -> (usize, usize) {
        let (top, under) = match self {
            Look::Wheel | Look::Keys => (1, 2),
            Look::Btw => (4, 3),
            Look::Pane => (4, 5),
        };
        (top, rows.saturating_sub(top + under).max(1))
    }

    /// 一下键往回翻几行（往新的是负的，不收的是 0）：ESC [ 后面的 body 和结尾的 end。修饰写的是加起来再加 1（xterm 的写法）
    fn key(self, body: &str, end: u8) -> isize {
        let mods = body.split(';').nth(1).and_then(|m| m.parse::<isize>().ok()).map_or(0, |m| m - 1);
        let way = match (body.split(';').next(), end) {
            (_, b'A') | (Some("18"), b'~') => 1,
            (_, b'B') | (Some("19"), b'~') => -1,
            _ => return 0,
        };
        let rows = match self {
            Look::Pane if end == b'~' => 7 + mods,
            Look::Pane => mods.max(1),
            _ if end == b'~' => 0,
            Look::Btw => 3,
            // less、Codex、Antigravity 只认不带修饰的
            Look::Wheel | Look::Keys => isize::from(mods == 0),
        };
        way * rows
    }
}

/// scroll N [keys|btw|pane] [lag=毫秒]（见最上面）
fn scroll(total: Lines, lag: Duration, pipe: libc::c_int) {
    let look = total.look;
    // SAFETY: termios 清零后由 tcgetattr 填上；改过的那一份、原来的那一份由 tcsetattr 写回去
    let saved = unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(0, &mut t) != 0 {
            os_die();
        }
        let mut raw = t;
        raw.c_lflag &= !(libc::ICANON | libc::ECHO);
        raw.c_cc[libc::VMIN] = 1;
        raw.c_cc[libc::VTIME] = 0;
        libc::tcsetattr(0, libc::TCSANOW, &raw);
        t
    };
    say(look.enter());
    let mut offset = 0usize;
    say(scroll_screen(&total, &mut offset));
    // 晚 lag 才写出去的那几屏（到点的时刻、画好的那一屏），按先后排着
    let mut later: VecDeque<(Instant, String)> = VecDeque::new();
    let mut pending: Vec<u8> = Vec::new();
    let mut buf = [0u8; 4096];
    let mut quit = false;
    let wheel = matches!(look, Look::Wheel | Look::Keys);
    while !quit {
        let ready = readable(&[0, pipe], later.front().map(|(at, _)| at.saturating_duration_since(Instant::now())));
        while let Some((_, screen)) = later.pop_front_if(|(at, _)| *at <= Instant::now()) {
            say(screen);
        }
        if ready.contains(&pipe) && drain(pipe) {
            // 改了大小：照新的大小重画（不说 <size …>：写在最后一行会把整屏顶上去一行）
            show(scroll_screen(&total, &mut offset), lag, &mut later);
        }
        if !ready.contains(&0) {
            continue;
        }
        // SAFETY: 往 buf 里读，不超过它的长度
        let n = unsafe { libc::read(0, buf.as_mut_ptr().cast(), buf.len()) };
        if n < 0 && std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
            continue;
        }
        if n <= 0 {
            break;
        }
        pending.extend_from_slice(&buf[..n as usize]);
        let mut keys: Vec<isize> = Vec::new();
        let mut i = 0;
        while i < pending.len() {
            let rest = &pending[i..];
            if rest[0] == b'q' {
                quit = true;
                i += 1;
            } else if rest.starts_with(b"\x1b[<") {
                // SGR 的鼠标上报：ESC [ < 键 ; 列 ; 行 M（松开是 m）；没收全的留到下一次
                let Some(end) = rest[3..].iter().position(|c| *c == b'M' || *c == b'm') else { break };
                let body = String::from_utf8_lossy(&rest[3..3 + end]).into_owned();
                match body.split(';').next() {
                    Some("64") if wheel => offset += 1,
                    Some("65") if wheel => offset = offset.saturating_sub(1),
                    _ => {}
                }
                i += 3 + end + 1;
            } else if rest.starts_with(b"\x1b[") || rest.starts_with(b"\x1bO") {
                // 键：ESC [ A、DECCKM 的 ESC O A、带修饰的 ESC [ 1 ; 2 A、F7 的 ESC [ 18 ; 2 ~；没收全的留到下一次
                let Some(end) = rest[2..].iter().position(|c| (b'@'..=b'~').contains(c)) else { break };
                keys.push(look.key(&String::from_utf8_lossy(&rest[2..2 + end]), rest[2 + end]));
                i += 2 + end + 1;
            } else if rest[0] == 0x1b && rest.len() < 3 {
                break;
            } else {
                i += 1;
            }
        }
        pending.drain(..i);
        // 评审的窗口：一次读到不止一下的，Claude Code 不交给 mod
        if look != Look::Pane || keys.len() == 1 {
            for n in keys {
                offset = offset.saturating_add_signed(n);
            }
        }
        show(scroll_screen(&total, &mut offset), lag, &mut later);
    }
    for (_, screen) in later {
        say(screen);
    }
    say(look.leave());
    // SAFETY: 写回进来时的那一份
    unsafe { libc::tcsetattr(0, libc::TCSANOW, &saved) };
    say(format!("<scrolled {offset}>\r\n"));
}

/// scroll 画好的一屏：lag 是 0 时马上写出去，不然排在 later 的最后，到点再写
fn show(screen: String, lag: Duration, later: &mut VecDeque<(Instant, String)>) {
    if lag.is_zero() {
        say(screen);
    } else {
        later.push_back((Instant::now() + lag, screen));
    }
}

/// scroll 的一屏：翻了 offset 行（到头了改成到头的那个数）
fn scroll_screen(lines: &Lines, offset: &mut usize) -> String {
    const WORDS: [&str; 7] =
        ["alpha bravo", "charlie", "delta echo foxtrot", "golf", "hotel india juliet kilo", "lima mike", "november"];
    let (rows, cols) = size();
    let (rows, cols) = (usize::from(rows), usize::from(cols));
    let (first, region) = lines.look.region(rows);
    let total = if lines.beyond { region + lines.n } else { lines.n };
    *offset = (*offset).min(total.saturating_sub(region));
    let top = total.saturating_sub(region + *offset);
    let mut screen = vec![String::new(); rows.max(first + region)];
    screen[0] = format!("── scroll ready {} ──", lines.label);
    for r in 0..region {
        let n = top + r;
        screen[first + r] = format!("{n:04} {}", WORDS[n % WORDS.len()]);
    }
    match lines.look {
        Look::Wheel | Look::Keys => {
            screen[rows - 2] = "─".repeat(cols.min(40));
            screen[rows - 1] = format!("offset {}", *offset);
        }
        Look::Btw => {
            screen[2] = "  /btw what is on the list".to_string();
            for line in &mut screen[first..first + region] {
                line.insert_str(0, "    ");
            }
            screen[rows - 2] = "  ↑/↓ to scroll · esc to close".to_string();
        }
        Look::Pane => {
            // 上面、下面还有几行没露出来（没有的那一半不写）
            let more = |n: usize, arrow: &str| (n > 0).then(|| format!("{arrow} {n} more"));
            screen[3] = "↑↓ 翻看 · Esc 关上 · review".to_string();
            screen[first + region] = [more(top, "↑"), more(*offset, "↓")].into_iter().flatten().collect::<Vec<_>>().join(" · ");
            screen[first + region + 2] = "ask: ...".to_string();
            let inner = cols.saturating_sub(4);
            for line in &mut screen[3..rows - 2] {
                // 汉字占两格
                let pad = inner.saturating_sub(line.chars().map(|c| if c >= '\u{2e80}' { 2 } else { 1 }).sum());
                *line = format!("│ {line}{} │", " ".repeat(pad));
            }
            screen[2] = format!("╭{}✕─╮", "─".repeat(inner));
            screen[rows - 2] = format!("╰{}╯", "─".repeat(inner + 2));
        }
    }
    screen.iter().enumerate().map(|(r, line)| format!("\x1b[{};1H{line}\x1b[K", r + 1)).collect()
}

fn run(args: &[String]) -> i32 {
    // 信号经一根管道交给主循环：处理函数只往里写一个字节
    let mut ends = [0 as libc::c_int; 2];
    // SAFETY: pipe 往 ends 里写两个新的描述符；fcntl 只改它们的标志；sigaction 清零后填上处理函数就是有效的
    // （不带 SA_RESTART：等输入的那一步要被打断）
    unsafe {
        if libc::pipe(ends.as_mut_ptr()) != 0 {
            os_die();
        }
        for fd in ends {
            libc::fcntl(fd, libc::F_SETFD, libc::FD_CLOEXEC);
            libc::fcntl(fd, libc::F_SETFL, libc::fcntl(fd, libc::F_GETFL) | libc::O_NONBLOCK);
        }
        WAKE.store(ends[1], Ordering::SeqCst);
        for sig in [libc::SIGWINCH, libc::SIGTERM] {
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(sig, &action, std::ptr::null_mut());
        }
    }
    let pipe = ends[0];
    // SAFETY: 都只是问一下；open 成了给的描述符马上关掉
    let (leader, ctty, tty) = unsafe {
        let leader = libc::getsid(0) == libc::getpid();
        let fd = libc::open(c"/dev/tty".as_ptr(), libc::O_RDWR);
        if fd >= 0 {
            libc::close(fd);
        }
        (leader, fd >= 0, libc::isatty(0) == 1 && libc::isatty(1) == 1 && libc::isatty(2) == 1)
    };
    signals(pipe);
    let (rows, cols) = size();
    let argv: Vec<String> = args.iter().skip(1).map(|a| repr_str(a)).collect();
    say(format!(
        "<ready {rows} {cols} leader={} ctty={} tty={} args=[{}]>\r\n",
        py_bool(leader),
        py_bool(ctty),
        py_bool(tty),
        argv.join(", ")
    ));

    // sys.stdin.readline()：文本模式，\n、\r\n、单独的 \r 都算一行的结尾（一块的最后一个字节是 \r 时先留着，下一块
    // 到了才知道后面是不是 \n）。终端是行模式时到这里的只有 \n
    let mut line: Vec<u8> = Vec::new();
    let mut held_cr = false;
    let mut buf = [0u8; 8192];
    loop {
        let ready = readable(&[0, pipe], None);
        if ready.contains(&pipe) {
            signals(pipe);
        }
        if !ready.contains(&0) {
            continue;
        }
        // SAFETY: 往 buf 里读，不超过它的长度
        let n = unsafe { libc::read(0, buf.as_mut_ptr().cast(), buf.len()) };
        if n < 0 {
            if std::io::Error::last_os_error().kind() == std::io::ErrorKind::Interrupted {
                continue;
            }
            os_die();
        }
        if n == 0 {
            // 读到头。手里还有没换行的半行：它也算一行，办完再读一次才知道是不是真的没有了
            // （终端上按 Ctrl-D 的“读到头”只管这一次，readline 也是这样）
            if line.is_empty() && !held_cr {
                say("<eof>\r\n");
                return 9;
            }
            held_cr = false;
            command(&std::mem::take(&mut line), pipe);
            signals(pipe);
            continue;
        }
        for byte in &buf[..n as usize] {
            if held_cr {
                held_cr = false;
                command(&std::mem::take(&mut line), pipe);
                signals(pipe);
                if *byte == b'\n' {
                    continue;
                }
            }
            match byte {
                b'\n' => {
                    command(&std::mem::take(&mut line), pipe);
                    signals(pipe);
                }
                b'\r' => held_cr = true,
                other => line.push(*other),
            }
        }
    }
}
