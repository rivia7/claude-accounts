//! 手机接着的那台 Mac（控机）上的设备解析程序（Team 写明了的，ios_host.rs 的 OVER_SSH）：经 SSH 在那里运行它，docs/dev/ios-login.md「程序在那台 Mac 上」。
//! 程序只有一份，各台设备不用装，也不在那里运行 Team 给的程序；请求从 stdin 给它，结果是它的 stdout，和在这台机器上运行的一样（ios.rs 的
//! `invoke_resolver`）。

use super::ios_ssh::Link;
use crate::py::proc::Done;
use crate::py::text::{self, sh_quote};

/// 在控机上起它的一段，用系统自带的 perl（和列手机、看画面的一样，那里不用另外装什么）。参数是它的路径（能写 `~/`）；后面再有一个的是只看它在不在。
/// - 非交互的 SSH 没有 Homebrew 的路径，补在 `PATH` 最后；
/// - 这一头断开了（用户按了停止、网断了），sshd 不管还在跑的程序，它会接着占着手机。所以每 5 秒往 stderr 写一个空行，写不进去就是断开了，告诉它停下来：
///   和在这台机器上运行时按 Ctrl-C 一样，它和它起的都收到。只说一次：再来一次会打断它收尾；
/// - 退出码是它的；255 换成 254：ssh 自己没连上才是 255
const RUNNER: &str = r#"
use strict; use warnings;
my ($p, $look) = @ARGV;
$p =~ s{^~(?=/)}{$ENV{HOME}};
unless (-f $p && -x _) { print "CCA_IOS_NO_RESOLVER\n"; exit 1 }
if ($look) { print "CCA_IOS_RESOLVER\n"; exit 0 }
$ENV{PATH} .= ":/opt/homebrew/bin:/usr/local/bin";
defined(my $kid = fork) or die "fork: $!\n";
if ($kid == 0) { setpgrp; exec { $p } $p or die "$p: $!\n" }
my $told = 0;
$SIG{PIPE} = "IGNORE";
$SIG{ALRM} = sub { $told ||= syswrite(STDERR, "\n") ? 0 : kill(INT => -$kid); alarm 5 };
alarm 5;
waitpid($kid, 0);
my $rc = $? & 127 ? 128 + ($? & 127) : $? >> 8;
exit($rc == 255 ? 254 : $rc);
"#;

/// 它说：那里没有这个程序，或者运行不了；有它（只看在不在的）
const NONE: &str = "CCA_IOS_NO_RESOLVER";
const HERE: &str = "CCA_IOS_RESOLVER";

/// 控机上的命令。sshd 把它交给登录 shell 的 `-c`，是 tcsh 的也要认：拼成一行（它的引号里不能换行）
fn command(resolver: &str, look: bool) -> String {
    let code = text::strip(RUNNER).lines().collect::<Vec<_>>().join(" ");
    format!("exec /usr/bin/perl -e {} {}{}", sh_quote(&code), sh_quote(resolver), if look { " look" } else { "" })
}

/// 登录 shell 自己可能也说几句：照整行认
fn said(done: &Done, mark: &str) -> bool {
    done.out().lines().any(|l| l == mark)
}

fn none(link: &Link, resolver: &str) -> String {
    format!(
        "手机接着的 {} 上没有设备解析程序 {resolver}，或者运行不了：请管理员在那台 Mac 上放好它，或者改对路径（cca team ios Team --resolver 路径）",
        link.ssh
    )
}

/// 运行它，最多等 secs 秒。没连上、那里没有它的说为什么，别的照它的退出码、输出
pub fn run(link: &Link, resolver: &str, req: &str, secs: f64) -> Result<Done, String> {
    let mut argv = link.argv(10, command(resolver, false))?;
    // 几分钟里没有别的动静：隔一会儿问一声那头还在不在，断了的一分钟里就知道
    argv.splice(1..1, ["-o", "ServerAliveInterval=15", "-o", "ServerAliveCountMax=4"].map(String::from));
    let done = link.run(&argv, req, secs)?;
    if said(&done, NONE) {
        return Err(none(link, resolver));
    }
    Ok(done)
}

/// 登录以前先看一眼：连得上（最多等 wait 秒）、那里有它
pub fn ready(link: &Link, resolver: &str, wait: u32) -> Result<(), String> {
    let done = link.run(&link.argv(wait, command(resolver, true))?, "", f64::from(wait) + 15.0)?;
    if said(&done, HERE) {
        return Ok(());
    }
    if said(&done, NONE) {
        return Err(none(link, resolver));
    }
    let last = text::strip(&done.err()).lines().last().unwrap_or("").to_string();
    let why = if last.is_empty() { format!("退出码 {}", done.rc) } else { last };
    Err(format!("在手机接着的 {} 上看不了有没有设备解析程序：{why}", link.ssh))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::py::fs::{self, TempDir};
    use crate::py::path;
    use crate::py::proc::Cmd as Proc;
    use std::io::{Read, Write};
    use std::process::{Command, Stdio};
    use std::time::{Duration, Instant};

    /// 一台假的控机：主目录里放一个程序（sh）。返回（临时目录，主目录）
    fn mac(name: &str, body: &str) -> (TempDir, String) {
        let d = TempDir::new().unwrap();
        let home = path::join(&d.path, "主 目录");
        let at = path::join(&home, name);
        std::fs::create_dir_all(path::dirname(&at)).unwrap();
        fs::put(&at, format!("#!/bin/sh\n{body}\n").as_bytes(), 0o700).unwrap();
        (d, home)
    }

    /// 和 sshd 一样把命令交给登录 shell
    fn over(shell: &str, home: &str, cmd: &str, req: &str) -> Done {
        let env = vec![("HOME".to_string(), home.to_string()), ("PATH".to_string(), "/usr/bin:/bin".to_string())];
        Proc::new([shell, "-c", cmd]).env(env).input(req).capture().run().unwrap()
    }

    /// 这台机器上有的每种 shell 都真的跑一遍：路径里什么字都行（只有 tcsh 的 `!` 不行，单引号也挡不住它），请求、输出、退出码原样
    #[test]
    fn it_runs_there_through_every_login_shell() {
        let odd = "小 工具/find it's \"$HOME\" `id`.sh";
        let (_d, home) = mac(odd, r#"printf '%s|%s|' "$#" "$PATH"; cat; echo '一句话' >&2; exit 7"#);
        let req = "{\"email\": \"a'b$HOME`id`!x@example.com\"}\n";
        let shells = ["/bin/sh", "/bin/bash", "/bin/zsh", "/bin/dash", "/bin/ksh", "/bin/tcsh"];
        for shell in shells.into_iter().filter(|s| path::isfile(s)) {
            for at in [format!("~/{odd}"), format!("{home}/{odd}")] {
                let done = over(shell, &home, &command(&at, false), req);
                let want = format!("0|/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin|{req}");
                assert_eq!((done.rc, done.out(), done.err()), (7, want, "一句话\n".to_string()), "{shell}");
                let done = over(shell, &home, &command(&at, true), "");
                assert_eq!((done.rc, said(&done, HERE)), (0, true), "{shell}：只看在不在，不运行它：{}", done.out());
                assert_eq!(done.out().lines().count(), 1);
            }
            for look in [false, true] {
                let done = over(shell, &home, &command("~/bin/没有的", look), req);
                assert_eq!((done.rc, said(&done, NONE)), (1, true), "{shell}");
            }
        }
        // 不能运行的、是目录的，和没有一样
        fs::put(&path::join(&home, "plain"), b"#!/bin/sh\n", 0o600).unwrap();
        for at in ["~/plain", "~/小 工具"] {
            assert!(said(&over("/bin/sh", &home, &command(at, true), ""), NONE), "{at}");
        }
    }

    /// 255 是 ssh 自己的：程序的退出码不能是它。起不来的说为什么
    #[test]
    fn exit_codes_are_the_programs_own() {
        for (body, want) in [("exit 0", 0), ("exit 255", 254), ("kill -9 $$", 137)] {
            let (_d, home) = mac("find", body);
            assert_eq!(over("/bin/sh", &home, &command("~/find", false), "{}").rc, want, "{body}");
        }
        let (_d, home) = mac("find", "");
        fs::put(&path::join(&home, "find"), b"#!/nope/interpreter\n", 0o700).unwrap();
        let done = over("/bin/sh", &home, &command("~/find", false), "{}");
        assert!(done.rc != 0 && done.err().contains("No such file"), "{} {}", done.rc, done.err());
    }

    /// 这一头断开了：程序和它起的各收到一次中断，有时间收尾；没断开的时候一直等着它
    #[test]
    fn a_dropped_connection_interrupts_it_once() {
        let (_d, home) = mac(
            "find",
            r#"cat > /dev/null; echo ready
            perl -e '$SIG{INT} = sub { open(my $h, ">>", "$ENV{HOME}/log"); print $h "kid\n"; exit }; sleep 1 while 1' &
            trap 'n=$((n + 1)); echo "told $n" >> "$HOME/log"' INT
            i=0; while [ -z "$n" ] && [ $i -lt 300 ]; do sleep 0.1; i=$((i + 1)); done
            sleep 1; sleep 1; sleep 1; echo "done $n" >> "$HOME/log""#,
        );
        let cmd = command("~/find", false);
        let fast = cmd.replace("alarm 5", "alarm 1"); // 不用等那么久
        assert_eq!(cmd.matches("alarm 5").count(), 2);
        let mut kid = Command::new("/bin/sh")
            .args(["-c", &fast])
            .env("HOME", &home)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        kid.stdin.take().unwrap().write_all(b"{}").unwrap();
        let mut out = kid.stdout.take().unwrap();
        let mut got = [0; 6];
        out.read_exact(&mut got).unwrap();
        assert_eq!(&got, b"ready\n");
        std::thread::sleep(Duration::from_millis(2500));
        let log = path::join(&home, "log");
        assert!(!path::isfile(&log), "连着的时候不打扰它");
        drop((out, kid.stderr.take()));
        let t = Instant::now();
        kid.wait().unwrap();
        assert!(t.elapsed() < Duration::from_secs(20), "不等它自己跑完");
        let mut said: Vec<String> = fs::read_text(&log).unwrap().lines().map(str::to_string).collect();
        said.sort();
        assert_eq!(said, ["done 1", "kid", "told 1"]);
    }
}
