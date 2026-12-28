//! 远程会话的会话宿主和接入端（docs/dev/remote.md）：只运行 cca 的辅助程序（cli/），都在临时 HOME 里、真的伪终端上。
//!
//! 宿主（remote-host）顶替客户端的位置：客户端跑在它开的 pty 里，环境、参数、退出码原样；启动它的终端没了会话照样运行；
//! 接入端（remote-attach）经 ~/.cca/remote/ 里的 socket 接进来。客户端是 cca-test fake-client（一行一条命令，见
//! tests/tool/fake_client.rs），终端是 kit::term 的 Term。
//!
//! 每个用例跑两遍，各是一个子用例：RemoteHost（平常的 ~/.cca）和 DeepHome（~/.cca 的路径很长，socket 的地址放不下整个
//! 路径：照样能开、能列、能接入）。原来是两个类，DeepHome 继承 RemoteHost 的全部用例、只把 ~/.cca 换成很深的目录。

use kit::check::assert_has;
use kit::fsx::{self, wait_for};
use kit::harness::{self, Ctx, Module};
use kit::json::{self, Style, Value};
use kit::proc::{Cmd, Output};
use kit::term::{self, Term};
use kit::{case, list, obj, relay, reviewfake};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::os::unix::net::UnixStream;
use std::path::PathBuf;
use std::time::{Duration, Instant};

pub const MODULE: Module = Module {
    name: "remote_host",
    src: include_str!("remote_host.rs"),
    default: true,
    tests: &[
        case!(client_runs_as_before_and_exit_code_comes_back),
        case!(environment_is_untouched),
        case!(killed_client_and_forwarded_signal),
        case!(slow_terminal_loses_nothing_when_the_client_exits),
        case!(client_closes_the_terminal_and_runs_on),
        case!(without_a_terminal_the_client_runs_directly),
        case!(terminal_gone_session_goes_on_and_can_be_attached),
        case!(two_terminals_share_one_session),
        case!(ctrl_c_quits_where_keys_do_not_reach),
        case!(fullscreen_takes_the_whole_size),
        case!(only_the_primary_terminal_gets_what_is_not_plainly_safe),
        case!(late_viewer_gets_the_modes_and_puts_its_terminal_back),
        case!(attach_from_a_terminal_the_app_owns),
        case!(attach_errors),
        case!(end_a_session),
        case!(review_buttons),
        case!(a_host_that_does_not_answer_is_not_cleaned_up),
        case!(headless_sessions),
        case!(switch),
    ],
};

/// 一个用例的临时 HOME 和里面的东西
struct Fx {
    /// ~/.cca；DeepHome 里是 HOME 下面很深的一个目录，经 CCA_HOME 告诉辅助程序
    cca: PathBuf,
    /// 会话起在这个目录里
    work: PathBuf,
    /// 假客户端：写成脚本的 cca-test fake-client
    client: String,
    /// 给辅助程序的环境：就这几个
    env: Vec<(String, String)>,
}

impl Fx {
    fn new(t: &mut Ctx, deep: bool) -> Fx {
        let home = t.tmp("cca-remote-");
        let cca = if deep { home.join("d".repeat(60)).join("e".repeat(60)).join(".cca") } else { home.join(".cca") };
        std::fs::create_dir_all(&cca).unwrap();
        fsx::write(cca.join("config.json"), "{}");
        let work = home.join("项目 one");
        std::fs::create_dir(&work).unwrap();
        let client = term::write_client(&home);
        let text = |path: &PathBuf| path.to_str().expect("临时目录的路径是 UTF-8").to_string();
        let mut env = vec![
            ("HOME".to_string(), text(&home)),
            ("PATH".to_string(), "/usr/bin:/bin".to_string()),
            ("TERM".to_string(), "xterm-256color".to_string()),
            ("MARK".to_string(), "kept".to_string()),
        ];
        if deep {
            env.push(("CCA_HOME".to_string(), text(&cca)));
        }
        Fx { client: text(&client), cca, work, env }
    }

    /// 辅助程序的一条命令：只有 env 里那几个环境变量，在 work 里
    fn cmd(&self, args: &[&str]) -> Cmd {
        let mut cmd = Cmd::new(harness::helper());
        cmd.args(args).envs(self.env.iter().map(|(k, v)| (k, v))).cwd(&self.work);
        cmd
    }

    /// 在一个新的终端里运行辅助程序
    fn term(&self, args: &[&str], rows: u16, cols: u16) -> Term {
        Term::start(&mut self.cmd(args), rows, cols)
    }

    /// 起一个会话：宿主在 24 行 80 列的终端里，客户端是假客户端
    fn host(&self, client_args: &[&str]) -> Term {
        let mut args = vec!["remote-host", "claude", "工作(alice@example.com)", "工作", "--", self.client.as_str()];
        args.extend(client_args);
        self.term(&args, 24, 80)
    }

    fn attach(&self, args: &[&str]) -> Term {
        self.attach_sized(args, 24, 80)
    }

    fn attach_sized(&self, args: &[&str], rows: u16, cols: u16) -> Term {
        let mut argv = vec!["remote-attach"];
        argv.extend(args);
        self.term(&argv, rows, cols)
    }

    /// 不在终端里运行辅助程序，输出收回来
    fn run_helper(&self, args: &[&str]) -> Output {
        self.cmd(args).timeout(Duration::from_secs(15)).output().unwrap_or_else(|e| panic!("{e}"))
    }

    /// 会话目录里现在有哪些文件
    fn files(&self) -> Vec<String> {
        let Ok(dir) = std::fs::read_dir(self.cca.join("remote")) else { return Vec::new() };
        let mut names: Vec<String> = dir.map(|e| e.unwrap().file_name().to_str().unwrap().to_string()).collect();
        names.sort();
        names
    }

    /// 这个宿主进程的会话说明
    fn metas(&self, pid: i32) -> Vec<Value> {
        let dir = self.cca.join("remote");
        let names = self.files().into_iter().filter(|n| n.ends_with(".json"));
        names.map(|n| fsx::read_json(dir.join(n))).filter(|m| m["pid"] == Value::from(pid)).collect()
    }
}

/// 一个用例在两种 ~/.cca 上各跑一遍
fn both(t: &mut Ctx, body: impl Fn(&Fx)) {
    for (class, deep) in [("RemoteHost", false), ("DeepHome", true)] {
        t.sub(class, |t| body(&Fx::new(t, deep)));
    }
}

/// 字节里有没有这一截
fn has(hay: &[u8], needle: impl AsRef<[u8]>) -> bool {
    term::find(hay, needle).is_some()
}

/// Python 的 re.search(pattern, text) 找不找得到。正则照原来的写；只有末尾的 $ 换一种写法：Python 里它在最后那个换行的
/// 前面也算数，regex 这个库的 $ 只认真正的末尾
fn matches(pattern: &str, text: &str) -> bool {
    let pattern = match pattern.strip_suffix('$') {
        Some(head) => format!("{head}\n?\\z"),
        None => pattern.to_string(),
    };
    regex::Regex::new(&pattern).unwrap_or_else(|e| panic!("正则 {pattern:?} 写得不对：{e}")).is_match(text)
}

/// 正好一个
fn only(mut metas: Vec<Value>) -> Value {
    assert_eq!(metas.len(), 1, "{metas:?}");
    metas.remove(0)
}

const NO_FILES: [&str; 0] = [];

fn client_runs_as_before_and_exit_code_comes_back(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&["--flag", "two words"]);
        h.expect(r"<ready 24 80 leader=True ctty=True tty=True args=\['--flag', 'two words'\]>");
        // 会话目录只给自己，socket 和说明各一个；说明里是哪个账号、哪个文件夹，没有别的
        let d = fx.cca.join("remote");
        assert_eq!(fsx::mode(&d), 0o700);
        let names = fx.files();
        assert_eq!(names.iter().map(|n| n.split('.').nth(1).unwrap()).collect::<Vec<_>>(), ["json", "sock"]);
        assert_eq!(names.iter().map(|n| fsx::mode(d.join(n))).collect::<BTreeSet<_>>(), BTreeSet::from([0o600]));
        let meta = fsx::read_json(d.join(&names[0]));
        assert_eq!(
            list![&meta["v"], &meta["tool"], &meta["key"], &meta["name"], &meta["cwd"], &meta["pid"]],
            list![1, "claude", "工作(alice@example.com)", "工作", fx.work.to_str().unwrap(), h.pid()]
        );
        assert_eq!(
            meta.obj().keys().collect::<BTreeSet<_>>(),
            BTreeSet::from(["v", "sid", "pid", "tool", "key", "name", "cwd", "since"])
        );
        assert_eq!(names[0], format!("{}.json", &meta["sid"].str()[..12]));
        // 按键过去、输出回来（中文也一样）
        h.send("say 你好\r");
        h.expect("<你好>");
        // 窗口大小变了，客户端跟着变
        h.resize(30, 100);
        h.expect("<size 30 100>");
        h.send("exit 7\r");
        assert_eq!(h.wait(), 7);
        assert_eq!(fx.files(), NO_FILES, "退出以后 socket 和说明都删掉");
    });
}

fn environment_is_untouched(t: &mut Ctx) {
    both(t, |fx| {
        let mut t = fx.term(&["remote-host", "claude", "k", "n", "--", "/usr/bin/env"], 24, 80);
        assert_eq!(t.wait(), 0);
        let text = t.text().replace('\r', "");
        let mut got: Vec<&str> = text.split('\n').filter(|line| !line.is_empty()).collect();
        got.sort();
        let mut want: Vec<String> = fx.env.iter().map(|(k, v)| format!("{k}={v}")).collect();
        want.sort();
        assert_eq!(got, want, "宿主不给客户端加、减环境变量");
    });
}

fn killed_client_and_forwarded_signal(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&[]);
        h.expect("<ready");
        h.send("kill\r");
        assert_eq!(h.wait(), 128 + libc::SIGKILL, "客户端被信号杀掉：128 + 信号");
        let mut h = fx.host(&[]);
        h.expect("<ready");
        h.signal(libc::SIGTERM); // 发给宿主的转给客户端
        h.expect("<term>");
        assert_eq!(h.wait(), 5);
    });
}

fn slow_terminal_loses_nothing_when_the_client_exits(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&[]);
        h.expect("<ready");
        let mark = h.mark();
        h.send("dump\r");
        std::thread::sleep(Duration::from_millis(1500)); // 终端先不收：客户端写了两兆多就退出，宿主要等终端把它们都收完
        h.expect_in("<dumped>", Duration::from_secs(30), mark);
        assert_eq!(h.wait(), 6);
        // pty 把 \n 换成 \r\n，所以是 \r\r\n
        let rx = regex::bytes::Regex::new(r"(?-u)dump (\d{7}) \.+\r+\n").unwrap();
        let lines: Vec<u32> =
            rx.captures_iter(&h.out()[mark..]).map(|c| std::str::from_utf8(&c[1]).unwrap().parse().unwrap()).collect();
        let wrong = lines.iter().zip(0u32..).find(|(got, want)| *got != want);
        assert!(
            lines.len() == 40000 && wrong.is_none(),
            "一行不少、先后不乱：收到 {} 行，头一处不对的（收到的, 该是的）：{wrong:?}",
            lines.len()
        );
    });
}

fn client_closes_the_terminal_and_runs_on(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&[]);
        h.expect("<ready");
        h.send("closetty\r");
        h.expect("<closing>");
        assert_eq!(h.wait(), 4, "客户端关了终端还在跑：等到它真的退出，退出码照旧");
        assert!(h.cpu() < Duration::from_millis(500), "等的这一秒多不能空转：用了 {:?}", h.cpu());
    });
}

fn without_a_terminal_the_client_runs_directly(t: &mut Ctx) {
    both(t, |fx| {
        let r = fx.run_helper(&["remote-host", "claude", "k", "n", "--", "/bin/sh", "-c", "echo direct; exit 3"]);
        assert_eq!((r.status.py(), r.out().as_str(), r.err().as_str()), (3, "direct\n", ""));
        assert_eq!(fx.files(), NO_FILES);
        // 找不到客户端：和 env 一样 127
        let r = fx.run_helper(&["remote-host", "claude", "k", "n", "--", "/nonexistent/client"]);
        assert_eq!(r.status.py(), 127);
        assert!(r.err().contains("/nonexistent/client"), "{}", r.err());
    });
}

fn terminal_gone_session_goes_on_and_can_be_attached(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&[]);
        h.expect("<ready");
        h.send("say before\r");
        h.expect("<before>");
        let listed = fx.run_helper(&["remote-list"]).out();
        assert!(listed.contains("启动它的终端开着"), "{listed}");
        h.hangup();
        wait_for("列表里说没有终端接着", Duration::from_secs(5), || {
            if fx.run_helper(&["remote-list"]).out().contains("没有终端接着") {
                return true;
            }
            assert!(h.alive(), "终端没了宿主不能退出");
            false
        });
        let row = fx.run_helper(&["remote-list"]).out();
        let sid8 = row.split_whitespace().next().unwrap();
        assert!(matches(r"^[0-9a-f]{8}  claude  工作  ~/项目 one  \d\d-\d\d \d\d:\d\d 开始  没有终端接着\n$", &row), "{row:?}");
        // 接进去：先看到之前的输出（回放），再能操作
        let mut a = fx.attach_sized(&[], 20, 60);
        a.expect("<before>");
        a.expect("<size 20 60>"); // 只有它一个：照它的大小
        a.send("say again\r");
        a.expect("<again>");
        let listed = fx.run_helper(&["remote-list"]).out();
        assert!(listed.contains("1 处接入"), "{listed}");
        // 断开：Ctrl-\ 再按 d。会话还在
        a.send(b"\x1cd");
        assert_eq!(a.wait(), 0);
        let said = a.text();
        assert!(said.contains(&format!("已断开，会话还在运行（再接入：cca remote attach {sid8}）")), "{said:?}");
        assert!(h.alive());
        // 按编号的前缀再接入；会话结束时接入端的退出码是客户端的
        let mut b = fx.attach(&[&sid8[..5]]);
        b.expect("<again>");
        b.send("exit 3\r");
        assert_eq!(b.wait(), 3);
        let said = b.text();
        assert!(said.contains("会话已经结束（退出码 3）"), "{said:?}");
        assert_eq!(h.wait(), 3);
        assert_eq!(fx.files(), NO_FILES);
    });
}

fn two_terminals_share_one_session(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&[]);
        h.expect("<ready");
        let mut a = fx.attach_sized(&[], 40, 60);
        a.expect("<ready"); // 回放
        h.expect("<size 24 60>"); // 两边都画得下的大小
        let (mut mark_h, mut mark_a) = (h.mark(), a.mark());
        // 查询只发给最近有输入的那个终端：一开始是启动的终端
        h.send("query\r");
        h.expect_since("<asked>", mark_h);
        a.expect_since("<asked>", mark_a);
        assert!(has(&h.out()[mark_h..], b"\x1b[6n"));
        assert!(has(&h.out()[mark_h..], b"\x1b]11;?\x07"));
        assert!(!has(&a.out()[mark_a..], b"\x1b[6n"));
        assert!(!has(&a.out()[mark_a..], b"\x1b]11;?"));
        // 接入端敲了键以后是它
        (mark_h, mark_a) = (h.mark(), a.mark());
        a.send("query\r");
        a.expect_since("<asked>", mark_a);
        h.expect_since("<asked>", mark_h);
        assert!(has(&a.out()[mark_a..], b"\x1b[6n"));
        assert!(!has(&h.out()[mark_h..], b"\x1b[6n"));
        // 只看的接入：按键不过去
        let mut r = fx.attach_sized(&["-r"], 50, 120);
        r.expect("<ready");
        mark_h = h.mark();
        r.send("say from-reader\r");
        h.send("say from-host\r");
        h.expect_since("<from-host>", mark_h);
        assert!(!has(&h.out()[mark_h..], b"from-reader"));
        let listed = fx.run_helper(&["remote-list"]).out();
        assert!(listed.contains("另有 2 处接入"), "{listed}");
        // 小的那个走了，大小回到启动的终端的
        mark_h = h.mark();
        a.send(b"\x1c.");
        assert_eq!(a.wait(), 0);
        h.expect_since("<size 24 80>", mark_h);
        h.send("exit 0\r");
        assert_eq!(h.wait(), 0);
        assert_eq!(r.wait(), 0);
        let said = r.text();
        assert!(said.contains("会话已经结束"), "{said:?}");
    });
}

/// Ctrl+C：只看的接入端按了是退出（退出码 70，会话接着运行，Ctrl+C 不送过去；kitty 键盘协议报的也认）。能操作的照常送给程序：
/// 假客户端的终端是行模式，Ctrl+C 让它收到 SIGINT 退出，会话结束，接入端的退出码是客户端的 128 + 2
fn ctrl_c_quits_where_keys_do_not_reach(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&[]);
        h.expect("<ready");
        let mut r = fx.attach(&["-r"]);
        r.expect("<ready");
        r.send(b"\x03");
        assert_eq!(r.wait(), 70);
        let said = r.text();
        assert!(said.contains("已断开，会话还在运行"), "{said:?}");
        h.send("kitty\r");
        h.expect("<kitty>");
        let mut k = fx.attach(&["-r"]);
        k.expect("<kitty>"); // 回放
        k.send(b"\x1b[99;5u");
        assert_eq!(k.wait(), 70);
        let mark = h.mark();
        h.send("say still-here\r");
        h.expect_since("<still-here>", mark);
        assert!(h.alive());
        // 能操作的：Ctrl+C 送给程序
        let mut a = fx.attach(&[]);
        a.expect("<still-here>");
        a.send(b"\x03");
        assert_eq!(a.wait(), 130);
        assert!(a.text().contains("会话已经结束（退出码 130）"), "{:?}", a.text());
        assert_eq!(h.wait(), 130);
        assert_eq!(fx.files(), NO_FILES);
    });
}

/// 全屏显示（App 写进终端的 `ESC _ cca;fill=1 ESC \`、命令行里先按 Ctrl-\ 再按 f）：会话照这个终端排，比启动的终端大也照它；
/// 那一句不送给会话。别处打了字照旧取都画得下的，这边再打字又照它；窗口变了跟着变；说不要了、它走了照旧；只看的说了不算
fn fullscreen_takes_the_whole_size(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&[]);
        h.expect("<ready");
        let mut a = fx.attach_sized(&[], 40, 120);
        a.expect("<ready");
        let mut mark = h.mark();
        a.send(b"say a\x1b_cca;fill=1\x1b\\b\r");
        h.expect_since("<size 40 120>", mark);
        h.expect_since("<ab>", mark);
        // 启动的终端打了字：两处都画得下的
        mark = h.mark();
        h.send("say from-host\r");
        h.expect_since("<size 24 80>", mark);
        // 这边再打字：又照它
        mark = h.mark();
        a.send("say from-app\r");
        h.expect_since("<size 40 120>", mark);
        mark = h.mark();
        a.resize(45, 130);
        h.expect_since("<size 45 130>", mark);
        mark = h.mark();
        a.send(b"\x1b_cca;fill=0\x1b\\");
        h.expect_since("<size 24 80>", mark);
        // 命令行里：先按 Ctrl-\ 再按 f 换一下，再按一次换回来；这两个键不送给会话
        mark = h.mark();
        a.send(b"\x1cf");
        h.expect_since("<size 45 130>", mark);
        mark = h.mark();
        a.send(b"\x1cF");
        h.expect_since("<size 24 80>", mark);
        a.send("say keys-kept\r"); // 漏过去的话这一行不是 say 开头（Ctrl-\ 还会让客户端收到 SIGQUIT）
        h.expect_since("<keys-kept>", mark);
        // 只看的说了、按了都不算
        let mut r = fx.attach_sized(&["-r"], 50, 140);
        r.expect("<ready");
        mark = h.mark();
        r.send(b"\x1b_cca;fill=1\x1b\\\x1cf");
        h.send("say still\r");
        h.expect_since("<still>", mark);
        assert!(!has(&h.out()[mark..], b"<size 50 140>"));
        // 照它排着的那一处走了：回到都画得下的
        mark = h.mark();
        a.send(b"\x1cf");
        h.expect_since("<size 45 130>", mark);
        mark = h.mark();
        a.send(b"\x1c.");
        assert_eq!(a.wait(), 0);
        h.expect_since("<size 24 80>", mark);
        h.send("exit 0\r");
        assert_eq!(h.wait(), 0);
        assert_eq!(r.wait(), 0);
    });
}

fn only_the_primary_terminal_gets_what_is_not_plainly_safe(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&[]);
        h.expect("<ready");
        let mut a = fx.attach(&[]);
        a.expect("<ready");
        let (mut mark_h, mut mark_a) = (h.mark(), a.mark());
        h.send("evil\r");
        h.expect_since("<done>", mark_h);
        a.expect_since("<done>", mark_a);
        // 主的那个（启动的终端）收到的和客户端写的逐字节一样
        let written = [&b"<evil>\x1b\x1b[c]52;c;ZXZpbA==\x07\x1b["[..], &b"0;".repeat(300), b"c<done>"].concat();
        assert!(has(&h.out()[mark_h..], &written));
        // 另一个：残缺的 ESC、查询、超长的序列都没有；那截字只是字，前面没有 ESC
        let got = &a.out()[mark_a..];
        assert!(has(got, b"<evil>]52;c;ZXZpbA==\x07<done>"));
        assert!(!has(got, b"\x1b]52"));
        assert!(!has(got, b"\x1b[c"));
        // 写剪贴板只给主的那个
        (mark_h, mark_a) = (h.mark(), a.mark());
        h.send("clip\r");
        h.expect_since("<clipped>", mark_h);
        a.expect_since("<clipped>", mark_a);
        assert!(has(&h.out()[mark_h..], b"\x1b]52;c;Y2xpcA==\x07"));
        assert!(!has(&a.out()[mark_a..], b"52;c;Y2xpcA"));
        // 后接入的：回放里也没有
        let mut late = fx.attach(&[]);
        late.expect("<clipped>");
        assert!(!has(late.out(), b"\x1b]52"));
        assert!(!has(late.out(), b"Y2xpcA"));
        assert!(!has(late.out(), b"\x1b[c"));
        assert!(has(late.out(), b"<evil>]52;c;ZXZpbA==<done>"), "回放里那截字还在（响铃去掉了）");
        h.send("exit 0\r");
        assert_eq!(h.wait(), 0);
    });
}

fn late_viewer_gets_the_modes_and_puts_its_terminal_back(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&[]);
        h.expect("<ready");
        h.send("alt\r");
        h.expect("<alt>");
        // 把打开模式的那几条序列挤出回放：后接入的照样要先进备用屏幕
        h.send("flood\r");
        h.expect_in("<flooded>", Duration::from_secs(30), 0);
        let mut a = fx.attach(&[]);
        let end = a.expect("<flooded>");
        let first = &a.out()[..a.out().len().min(200)];
        assert!(first.starts_with(b"\x1b[?1049h"), "{:?}", String::from_utf8_lossy(first));
        assert!(has(first, b"\x1b[?25l"));
        assert!(has(first, b"\x1b[?2004h"));
        assert!(!has(&a.out()[..end], b"<alt>"), "回放只留最近的");
        assert!(end < 400 * 1024, "{end}");
        a.send(b"\x1cd");
        assert_eq!(a.wait(), 0);
        let tail = &a.out()[end..];
        for seq in [&b"\x1b[?25h"[..], b"\x1b[?2004l", b"\x1b[0m", b"\x1b[?1049l"] {
            assert!(has(tail, seq), "{:?}", String::from_utf8_lossy(seq));
        }
        assert!(term::find(tail, b"\x1b[?2004l").unwrap() < term::find(tail, b"\x1b[?1049l").unwrap(), "最后才离开备用屏幕");
        h.send("exit 0\r");
        assert_eq!(h.wait(), 0);
    });
}

fn attach_from_a_terminal_the_app_owns(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&[]);
        h.expect("<ready 24 80");
        // 界面 App 那样起的终端：只给环境，不换目录
        let mut cmd = Cmd::new(harness::helper());
        cmd.arg("remote-attach").envs(fx.env.iter().map(|(k, v)| (k, v)));
        let mut v = Term::start_app(&mut cmd, 24, 80);
        v.expect("<ready 24 80");
        // 接入端把这个终端认成了控制终端：窗口大小变了它收得到信号、告诉宿主（不认的话会话的大小永远不跟着变）
        v.resize(20, 70);
        h.expect("<size 20 70>");
        v.send("say typed-in-the-app\n");
        h.expect("<typed-in-the-app>");
        v.expect("<typed-in-the-app>");
        // App 的「断开」是把终端关掉：接入端断开（退出码 0），会话接着运行、大小回到启动它的终端的
        v.hangup();
        assert_eq!(v.wait(), 0);
        h.expect("<size 24 80>");
        h.send("say still-running\n");
        h.expect("<still-running>");
        h.send("exit 0\n");
        assert_eq!(h.wait(), 0);
    });
}

fn attach_errors(t: &mut Ctx) {
    both(t, |fx| {
        let r = fx.run_helper(&["remote-attach"]);
        assert_eq!((r.status.py(), r.out().as_str()), (65, ""));
        assert!(r.err().contains("现在没有可以接入的会话"), "{}", r.err());
        assert_eq!(fx.run_helper(&["remote-attach", "not-hex"]).status.py(), 64);
        let mut h1 = fx.host(&[]);
        h1.expect("<ready");
        let mut h2 = fx.host(&[]);
        h2.expect("<ready");
        let listed = fx.run_helper(&["remote-list"]).out();
        let rows: Vec<&str> = listed.lines().collect();
        assert_eq!(rows.len(), 2, "{listed}");
        let first = rows[0].split_whitespace().next().unwrap();
        // 两个会话：要说接入哪个
        let r = fx.run_helper(&["remote-attach"]);
        assert_eq!(r.status.py(), 64);
        assert!(r.err().contains("有 2 个会话"), "{}", r.err());
        assert_eq!(fx.run_helper(&["remote-attach", "ffffffffffff0000"]).status.py(), 65);
        // 不在终端里：不接
        let r = fx.run_helper(&["remote-attach", first]);
        assert_eq!(r.status.py(), 69);
        assert!(r.err().contains("要在终端里运行"), "{}", r.err());
        // 宿主被强行结束：接入端说连接断了；它留下的文件下一次列表时清掉
        let mut a = fx.attach(&[first]);
        a.expect("<ready");
        let of_h1 = json::dumps(&Value::List(fx.metas(h1.pid())), &Style::default());
        let target = if of_h1.contains(first) { &mut h1 } else { &mut h2 };
        target.signal(libc::SIGKILL);
        assert_eq!(a.wait(), 68);
        let said = a.text();
        assert!(said.contains("连接断了"), "{said:?}");
        target.wait();
        assert_eq!(fx.files().len(), 4);
        assert_eq!(fx.run_helper(&["remote-list"]).out().lines().count(), 1);
        assert_eq!(fx.files().len(), 2);
    });
}

/// remote-end：等于关掉会话的终端。里面的程序收到 SIGHUP；不理的过几秒被强行结束
fn end_a_session(t: &mut Ctx) {
    both(t, |fx| {
        let r = fx.run_helper(&["remote-end"]);
        assert_eq!((r.status.py(), r.out().as_str()), (65, ""));
        assert!(r.err().contains("没有在会话宿主里运行的会话"), "{}", r.err());
        assert_eq!(fx.run_helper(&["remote-end", "not-hex"]).status.py(), 64);
        let mut h1 = fx.host(&[]);
        h1.expect("<ready");
        // 不理 SIGHUP 的客户端（忽略是连它起的进程一起的）。脚本后面多带的那个参数（它的 $0）只为了让这个进程的命令行里
        // 有临时目录：万一没收场，运行器找得到它
        let stubborn = "trap \"\" HUP; echo stubborn; while :; do sleep 1; done";
        let mut h2 = fx.term(&["remote-host", "codex", "k", "倔", "--", "/bin/sh", "-c", stubborn, fx.client.as_str()], 24, 80);
        h2.expect("stubborn");
        // 两个会话：要说结束哪个；--show 只找出是哪一个，不动它
        let r = fx.run_helper(&["remote-end"]);
        assert_eq!((r.status.py(), r.out().as_str()), (64, ""));
        assert!(r.err().contains("有 2 个会话"), "{}", r.err());
        assert_eq!(fx.run_helper(&["remote-end", "ffffffffffff0000"]).status.py(), 65);
        let (m1, m2) = (only(fx.metas(h1.pid())), only(fx.metas(h2.pid())));
        let r = fx.run_helper(&["remote-end", "--show", &m1["sid"].str()[..6].to_uppercase()]);
        assert_eq!((r.status.py(), r.err().as_str()), (0, ""));
        let shown = r.out();
        let fields: Vec<&str> = shown.trim_end_matches('\n').split('\t').collect();
        assert_eq!(fields.len(), 2, "{shown:?}");
        let (sid, row) = (fields[0], fields[1]);
        assert_eq!(sid, m1["sid"].str());
        assert!(matches(&format!(r"^{}  claude  工作  ~/项目 one  .* 开始  启动它的终端开着$", &sid[..8]), row), "{row:?}");
        assert!(h1.alive());
        // 接着的各处都收到“会话结束了”；客户端是被 SIGHUP 结束的（128 + 1），文件都清掉
        h1.hangup();
        let mut a = fx.attach(&[&sid[..8]]);
        a.expect("<ready");
        let r = fx.run_helper(&["remote-end", sid]);
        assert_eq!((r.status.py(), r.out().as_str(), r.err().as_str()), (0, "", ""));
        assert_eq!((a.wait(), h1.wait()), (129, 129));
        let said = a.text();
        assert!(said.contains("会话已经结束（退出码 129）"), "{said:?}");
        assert_eq!(fx.metas(h1.pid()), Vec::<Value>::new());
        // 不理 SIGHUP 的：过几秒被强行结束（128 + 9），命令等到它真的结束才回来
        let start = Instant::now();
        let r = fx.run_helper(&["remote-end", &m2["sid"].str()[..8]]);
        assert_eq!((r.status.py(), r.out().as_str(), r.err().as_str()), (0, "", ""));
        assert!(start.elapsed() > Duration::from_secs(4), "{:?}", start.elapsed());
        assert_eq!(h2.wait(), 137);
        assert_eq!(fx.files(), NO_FILES);
        assert_eq!(fx.run_helper(&["remote-end", sid]).status.py(), 65, "已经结束的：没有这个会话");
    });
}

/// 远程会话里并行评审的按钮（docs/dev/review.md「远程会话里的按钮」）：Codex、agy 的会话的接收进程在说明里写着等着定的意见（`review`），
/// 宿主照它告诉各处（remote list 的 `review`）；`cca remote review 编号 pass|decline [编号…]` 经宿主交给接收进程（`op` 是 `button`），
/// 回一句话。说的那几条已经不在等了、没有等着的是 67，接收进程不回话的说没有回应。开着评审就有谁在评（`by`，三种工具的会话都有，
/// Claude Code 的没有等着定的）：`cca remote review 编号 new` 让评审从头开始（`anew`），没开评审的是 67。接收进程是这里假的：说明文件
/// 加一个 socket，启动会话的 cca 是宿主的上一层（这里就是测试程序自己）
fn review_buttons(t: &mut Ctx) {
    let fx = Fx::new(t, false);
    // 评审新评出来的意见（说明里的 note）：第几次评的、几条
    let note =
        |no: i64, n: i64| format!(r#", "note": {{"no": {no}, "title": "Gemini 评审有 {n} 条意见", "body": "改错了；漏了"}}"#);
    let mut h = fx.term(&["remote-host", "codex", "乙(b@example.com)", "乙", "--", fx.client.as_str()], 24, 80);
    h.expect("<ready");
    let sid = only(fx.metas(h.pid()))["sid"].str().to_string();
    let short = &sid[..8];
    let dir = fx.cca.join("review");
    let sock = reviewfake::sock(t, &fx.cca, "abcdef12");
    std::fs::create_dir_all(&dir).unwrap();
    let meta = |review: &str| reviewfake::meta("abcdef12", std::process::id(), "codex", review);
    let waiting =
        r#", "review": {"to": "ChatGPT", "n": 3, "items": [{"id": 3, "text": "a.rs:1 改错了"}, {"id": 3, "text": "漏了"}]}"#;
    let rx = reviewfake::Receiver::start(sock.clone());
    fsx::write(dir.join("abcdef12.json"), meta(waiting));
    let listed =
        || json::parse(&fx.run_helper(&["remote-list", "--json", "--local"]).out()).unwrap()["sessions"][0]["review"].clone();
    let r = wait_for("宿主看到等着定的意见", Duration::from_secs(30), || Some(listed()).filter(|r| *r != Value::Null));
    assert_eq!(r.compact(), r#"{"to":"ChatGPT","n":3,"items":[{"id":3,"text":"a.rs:1 改错了"},{"id":3,"text":"漏了"}]}"#);
    assert!(fx.run_helper(&["remote-list"]).out().contains("评审有 3 条意见等着定交不交给 ChatGPT"));
    // 新评出来的：给接着的各处推一条（手机收到的也是它），一次评审一条，说明里别的变了不再推
    let mut near = Near::new(t, &fx, &sid);
    let told = |title: &str| obj! { "title" => title, "subtitle" => "乙 · 项目 one", "body" => "改错了；漏了" };
    fsx::write(dir.join("abcdef12.json"), meta(&format!("{waiting}{}", note(3, 2))));
    assert_has(&near.note(), told("Gemini 评审有 2 条意见"), "推了一条");
    fsx::write(dir.join("abcdef12.json"), meta(&format!(r#"{waiting}, "deliver": 1{}"#, note(3, 2))));
    std::thread::sleep(Duration::from_millis(2500));
    fsx::write(dir.join("abcdef12.json"), meta(&format!("{waiting}{}", note(4, 1))));
    assert_has(&near.note(), told("Gemini 评审有 1 条意见"), "下一条就是下一次评出来的");
    // 交：经宿主说给接收进程，回一句话
    let r = fx.run_helper(&["remote-review", short, "pass", "3"]);
    assert_eq!(
        (r.status.py(), r.out().as_str()),
        (0, "评审的意见定了交给 ChatGPT：它还在做就接着带去，停着就随下一句话带去\n"),
        "{}",
        r.err()
    );
    let said = rx.heard();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].compact(), r#"{"v":1,"op":"button","send":true,"ids":[3]}"#);
    // 不交、没说编号：是等着的全部（空的）；接收进程说已经不在等了：67
    rx.answer(r#"{"done": 0}"#);
    let r = fx.run_helper(&["remote-review", short, "decline"]);
    assert_eq!((r.status.py(), r.out().as_str()), (67, ""));
    assert!(r.err().contains("已经不在等了"), "{}", r.err());
    assert_eq!(rx.heard()[0].compact(), r#"{"v":1,"op":"button","send":false,"ids":[]}"#);
    // 接收进程不认（不是会话的宿主说的那样）：说没有回应
    rx.answer(r#"{"done": -1}"#);
    let r = fx.run_helper(&["remote-review", short, "pass"]);
    assert_eq!(r.status.py(), 1);
    assert!(r.err().contains("评审没有回应"), "{}", r.err());
    // 定完了（说明里没有了）：各处跟着去掉，再按是 67、不去问接收进程
    fsx::write(dir.join("abcdef12.json"), meta(""));
    wait_for("等着的意见去掉了", Duration::from_secs(30), || listed() == Value::Null);
    rx.heard();
    let r = fx.run_helper(&["remote-review", short, "pass"]);
    assert_eq!((r.status.py(), r.out().as_str()), (67, ""));
    assert!(r.err().contains("没有等着定的评审意见"), "{}", r.err());
    let r = fx.run_helper(&["remote-review", short, "new"]);
    assert_eq!((r.status.py(), r.out().as_str()), (67, ""));
    assert!(r.err().contains("这个会话没开并行评审"), "{}", r.err());
    assert!(rx.heard().is_empty());
    // 开着评审、没有等着定的（n 是 0，说了谁在评）：列表里有（给「评审从头开始」），那一行不说「评审有 … 条」；定不了，能让它从头开始
    fsx::write(dir.join("abcdef12.json"), meta(r#", "review": {"to": "ChatGPT", "n": 0, "items": [], "by": "Gemini"}"#));
    let r = wait_for("宿主看到谁在评", Duration::from_secs(30), || Some(listed()).filter(|r| *r != Value::Null));
    assert_eq!(r.compact(), r#"{"to":"ChatGPT","n":0,"items":[],"by":"Gemini"}"#);
    assert!(!fx.run_helper(&["remote-list"]).out().contains("评审有"));
    assert_eq!(fx.run_helper(&["remote-review", short, "decline"]).status.py(), 67);
    rx.answer(r#"{"done": 1}"#);
    let r = fx.run_helper(&["remote-review", short, "new"]);
    assert_eq!(
        (r.status.py(), r.out().as_str()),
        (0, "评审从头开始：下一轮评审起一个新的对话，先给它看这个会话到现在的记录和它以前提过的几条\n"),
        "{}",
        r.err()
    );
    assert_eq!(rx.heard().iter().map(Value::compact).collect::<Vec<_>>(), [r#"{"v":1,"op":"button","anew":true}"#]);
    // 用法不对的 64，没有这个会话的 65
    for bad in [
        &["remote-review", short][..],
        &["remote-review", short, "maybe"],
        &["remote-review", "xyz", "pass"],
        &["remote-review", short, "pass", "-1"],
        &["remote-review", short, "new", "3"],
    ] {
        assert_eq!(fx.run_helper(bad).status.py(), 64, "{bad:?}");
    }
    assert_eq!(fx.run_helper(&["remote-review", "ffffffff0000", "pass"]).status.py(), 65);
    drop(rx);
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);

    // Claude Code 的会话：宿主一样报谁在评（等着定的在它自己的按钮上，这里总是 0 条），「评审从头开始」一样交得到
    let mut c = fx.term(&["remote-host", "claude", "甲(a@example.com)", "甲", "--", fx.client.as_str()], 24, 80);
    c.expect("<ready");
    let csid = only(fx.metas(c.pid()))["sid"].str().to_string();
    let rx = reviewfake::Receiver::start(reviewfake::sock(t, &fx.cca, "abcdef13"));
    let on = r#", "review": {"to": "Claude", "n": 0, "items": [], "by": "ChatGPT"}"#;
    fsx::write(dir.join("abcdef13.json"), reviewfake::meta("abcdef13", std::process::id(), "claude", on));
    let r = wait_for("Claude Code 的会话的宿主看到谁在评", Duration::from_secs(30), || {
        Some(listed()).filter(|r| *r != Value::Null)
    });
    assert_eq!(r.compact(), r#"{"to":"Claude","n":0,"items":[],"by":"ChatGPT"}"#);
    let mut near = Near::new(t, &fx, &csid);
    fsx::write(
        dir.join("abcdef13.json"),
        reviewfake::meta("abcdef13", std::process::id(), "claude", &format!("{on}{}", note(1, 2))),
    );
    assert_has(&near.note(), obj! { "title" => "Gemini 评审有 2 条意见", "subtitle" => "甲 · 项目 one" }, "Claude Code 的会话也推");
    assert_eq!(fx.run_helper(&["remote-review", &csid[..8], "pass"]).status.py(), 67);
    let r = fx.run_helper(&["remote-review", &csid[..8], "new"]);
    assert_eq!(r.status.py(), 0, "{}", r.err());
    assert_eq!(rx.heard().iter().map(Value::compact).collect::<Vec<_>>(), [r#"{"v":1,"op":"button","anew":true}"#]);
    drop(rx);
    c.send("exit 0\n");
    assert_eq!(c.wait(), 0);
}

/// 接着宿主的一处（照 server/README.md「两头之间的通道」的帧另写的）：说过 HELLO，等它推来的通知
struct Near {
    sock: UnixStream,
    got: Vec<u8>,
}

impl Near {
    fn new(t: &mut Ctx, fx: &Fx, sid: &str) -> Near {
        // 临时目录的路径可能太长，socket 的地址放不下：经一个短的链接连
        let link = PathBuf::from(format!("/tmp/cca-near-{}-{}", std::process::id(), &sid[..8]));
        std::os::unix::fs::symlink(fx.cca.join("remote"), &link).unwrap();
        let gone = link.clone();
        t.defer(move || {
            let _ = std::fs::remove_file(gone);
        });
        let mut sock = UnixStream::connect(link.join(format!("{}.sock", &sid[..12]))).unwrap();
        sock.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        sock.write_all(&relay::frame(relay::HELLO, &[1, 0, 0, 80, 0, 24])).unwrap();
        Near { sock, got: Vec::new() }
    }

    /// 下一条通知；别的帧不要
    fn note(&mut self) -> Value {
        loop {
            while self.got.len() >= 5 {
                let end = 5 + u32::from_be_bytes(self.got[1..5].try_into().unwrap()) as usize;
                if self.got.len() < end {
                    break;
                }
                let f: Vec<u8> = self.got.drain(..end).collect();
                if f[0] == relay::NOTIFY {
                    return json::parse(std::str::from_utf8(&f[5..]).unwrap()).unwrap();
                }
            }
            let mut buf = [0u8; 4096];
            let n = self.sock.read(&mut buf).expect("宿主推来通知");
            assert!(n > 0, "宿主关掉了连接");
            self.got.extend_from_slice(&buf[..n]);
        }
    }
}

/// 无头的会话（远程启动起的，docs/dev/launch.md）：没有终端，会话编号、窗口大小是给的。客户端退出时还没人接入过：留着
/// （CCA_HEADLESS_LINGER）等人接上来看它最后说了什么；一直没人接入：过一阵（CCA_HEADLESS_IDLE）照 cca remote end 那样结束
fn headless_sessions(t: &mut Ctx) {
    both(t, |fx| {
        let sid = "0123456789abcdef0123456789abcdef";
        let start = |size: &str, env: &[(&str, &str)], client: &[&str]| {
            let mut args =
                vec!["remote-host", "--headless", "--sid", sid, "--size", size, "claude", "工作(alice@example.com)", "工作", "--"];
            args.extend(client);
            let mut cmd = fx.cmd(&args);
            cmd.envs(env.iter().copied());
            kit::relay::Popen::spawn(&mut cmd)
        };
        // 参数不对：不起（不会像没有终端时那样直接运行客户端）
        for bad in [
            &["--headless", "claude", "k", "n", "--", "/bin/echo", "x"][..],
            &["--headless", "--sid", "xyz", "--size", "80x24", "claude", "k", "n", "--", "/bin/echo"][..],
        ] {
            let mut args = vec!["remote-host"];
            args.extend(bad);
            let r = fx.run_helper(&args);
            assert!(r.status.py() != 0 && r.out().is_empty() && r.err().contains("用法"), "{bad:?}：{}", r.err());
        }
        assert_eq!(fx.files(), NO_FILES);

        // 起来：编号是给的那个，列表里是“没有终端接着”；接上去照常（接入时的窗口是接入的终端的）
        let mut h = start("100x30", &[], &[fx.client.as_str()]);
        let m = wait_for("会话说明", Duration::from_secs(10), || fx.metas(h.pid()).into_iter().next());
        assert_eq!(m["sid"].str(), sid);
        let listed = fx.run_helper(&["remote-list"]).out();
        assert!(listed.starts_with(&sid[..8]) && listed.contains("没有终端接着"), "{listed}");
        let mut a = fx.attach_sized(&[&sid[..8]], 30, 100);
        a.expect("<ready");
        a.send("say headless\r");
        a.expect("<headless>");
        a.send("exit 4\r");
        assert_eq!(a.wait(), 4);
        assert_eq!(h.wait(Duration::from_secs(10)), 4);
        assert_eq!(fx.files(), NO_FILES);

        // 客户端马上就退出了、还没人接入过：留着；接上来的看得到它最后说的话和退出码，之后宿主才收场
        let linger = [("CCA_HEADLESS_LINGER", "30")];
        let mut h = start("80x24", &linger, &["/bin/sh", "-c", "echo bye-bye; exit 5", fx.client.as_str()]);
        wait_for("会话说明", Duration::from_secs(10), || fx.metas(h.pid()).into_iter().next());
        std::thread::sleep(Duration::from_millis(500));
        assert_eq!(h.poll(), None, "还没人接入过：宿主留着");
        let mut a = fx.attach(&[&sid[..8]]);
        a.expect("bye-bye");
        assert_eq!(a.wait(), 5);
        assert!(a.text().contains("会话已经结束（退出码 5）"), "{:?}", a.text());
        assert_eq!(h.wait(Duration::from_secs(10)), 5);
        assert_eq!(fx.files(), NO_FILES);
        // 一直没人来：留够了就收场
        let mut h = start("80x24", &[("CCA_HEADLESS_LINGER", "1")], &["/bin/sh", "-c", "exit 6", fx.client.as_str()]);
        assert_eq!(h.wait(Duration::from_secs(10)), 6);
        assert_eq!(fx.files(), NO_FILES);

        // 一直没人接入：过了 CCA_HEADLESS_IDLE 结束它（客户端收到 SIGHUP，128 + 1）
        let t0 = Instant::now();
        let mut h = start("80x24", &[("CCA_HEADLESS_IDLE", "1")], &[fx.client.as_str()]);
        assert_eq!(h.wait(Duration::from_secs(15)), 129);
        assert!(t0.elapsed() >= Duration::from_secs(1), "{:?}", t0.elapsed());
        assert_eq!(fx.files(), NO_FILES);

        // 多账号协作的队员（--swarm 编号:worker:名字）：一直没人接入也不结束（跟着领队走：这里没有协作的记录，别让它去看领队）；
        // cca remote end 照常结束它，程序退出以后留 CCA_SWARM_LINGER 秒
        let mut args = vec!["remote-host", "--headless", "--sid", sid, "--size", "80x24", "--swarm", "fedcba9876543210:worker:w1"];
        args.extend(["claude", "工作(alice@example.com)", "工作", "--", fx.client.as_str()]);
        let mut cmd = fx.cmd(&args);
        cmd.envs([("CCA_HEADLESS_IDLE", "1"), ("CCA_SWARM_CHECK", "600"), ("CCA_SWARM_LINGER", "1")]);
        let mut h = kit::relay::Popen::spawn(&mut cmd);
        wait_for("会话说明", Duration::from_secs(10), || fx.metas(h.pid()).into_iter().next());
        std::thread::sleep(Duration::from_millis(2500));
        assert_eq!(h.poll(), None, "队员一直没人接入也不结束");
        let r = fx.run_helper(&["remote-end", &sid[..8]]);
        assert_eq!(r.status.py(), 0, "{}", r.err());
        assert_eq!(h.wait(Duration::from_secs(10)), 129);
        assert_eq!(fx.files(), NO_FILES);
    });
}

fn a_host_that_does_not_answer_is_not_cleaned_up(t: &mut Ctx) {
    both(t, |fx| {
        let mut h = fx.host(&[]);
        h.expect("<ready");
        h.signal(libc::SIGSTOP); // 被挂起的宿主不回答：不能当它不在了、把它的 socket 删掉
        let checked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let row = fx.run_helper(&["remote-list"]).out();
            assert!(matches(r"^[0-9a-f]{8}  claude  工作  .* 开始  没有回应（可能被挂起了、正忙）\n$", &row), "{row:?}");
            assert_eq!(fx.files().len(), 2);
        }));
        h.signal(libc::SIGCONT);
        if let Err(failed) = checked {
            std::panic::resume_unwind(failed);
        }
        let listed = fx.run_helper(&["remote-list"]).out();
        assert!(listed.contains("启动它的终端开着"), "{listed}");
        h.send("exit 0\r");
        assert_eq!(h.wait(), 0);
        assert_eq!(fx.files(), NO_FILES);
    });
}

fn switch(t: &mut Ctx) {
    both(t, |fx| {
        let cfg = fx.cca.join("config.json");
        assert_eq!(fx.run_helper(&["remote-set", "on"]).status.py(), 0);
        assert_eq!(fsx::read_json(&cfg)["remote"], Value::Bool(true));
        assert_eq!(fx.run_helper(&["remote-set", "off"]).status.py(), 0);
        assert!(!fsx::read_json(&cfg).obj().contains_key("remote"));
        assert_eq!(fx.run_helper(&["remote-set", "maybe"]).status.py(), 1);
        assert_eq!(fx.run_helper(&["remote-list"]).out(), "");
    });
}
