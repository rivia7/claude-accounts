//! 照名字找到登录用的那台 iPhone：Team 给账号指定的（`cca team ios`）、配置目录写了 `*` 的。
//!
//! Swipt 的命令行只认配置目录里 `swipt/devices.json` 记着的完整名字（忽略大小写），一台手机一个配置目录时还得先知道是哪个目录；管理员写的
//! 却多半是手机上贴的号（`SE3-1`，登记的是 `iPhone-SE3-1`）。所以先看一眼那台 Mac 上登记了哪些手机，找出完整的名字和登记着它的目录，后面跑
//! 脚本、看画面都照这两项。连不上那台 Mac、没登记这台手机，也在这一步就知道，说得清楚。
//! `devices.json` 里的网址带着手机的令牌：只取名字和目录，令牌不离开那台 Mac。

use super::ios::{hub_slug, ssh_problem};
use crate::cmd::team::TeamPhone;
use crate::py::fs::load_quiet;
use crate::py::json;
use crate::py::obj::{str_list, V};
use crate::py::path;
use crate::py::proc::{self, Cmd as Proc, Out, ProcError};
use crate::py::text::{self, sh_quote};
use crate::{dict, re};

/// 最多看几个配置目录（写了 `*` 的：不让一个写错的 `/*/*` 看上半天）
const DIRS_MAX: usize = 500;

/// 在控机上列出登记了哪些手机：stdin 是 {"dirs": [配置目录…]}（空的是默认的那个，能写 `~/`、`*`），每个登记着手机的目录打一行
/// `CCA_IOS_DIR {"dir": 目录, "names": [名字…]}`，最后一行 `CCA_IOS_DIRS_DONE`（登录 shell 自己可能也说几句：只认这两种行）。
/// 用系统自带的 perl，和看画面的那一段（ios_remote.rs）一样：控机上不用另外装什么
const LISTER: &str = r#"
use strict;
use warnings;
use JSON::PP;

my $home = $ENV{HOME} // "";
my $in = do { local $/; <STDIN> };
my $req = eval { decode_json($in // "") };
exit 3 if ref($req) ne "HASH" || ref($req->{dirs}) ne "ARRAY";
my $js = JSON::PP->new->utf8->canonical;

sub grow {
    my ($p) = @_;
    return ($p) if $p !~ /\*/;
    my @out = ("");
    for my $seg (grep { $_ ne "" } split(m{/}, $p)) {
        if ($seg !~ /\*/) { $_ .= "/$seg" for @out; next; }
        my $re = join(".*", map { quotemeta } split(/\*/, $seg, -1));
        my @next;
        for my $d (@out) {
            opendir(my $h, $d eq "" ? "/" : $d) or next;
            push @next, map { "$d/$_" } sort grep { !/^\./ && /^$re\z/s } readdir($h);
            closedir($h);
        }
        @out = @next;
    }
    return @out;
}

my $left = 500;
for my $pat (@{$req->{dirs}}) {
    my $p = $pat;
    utf8::encode($p);
    my $own = $p eq "";
    $p = ($ENV{XDG_CONFIG_HOME} // "") ne "" ? $ENV{XDG_CONFIG_HOME} : "$home/.config" if $own;
    $p =~ s{^~(?=/|\z)}{$home};
    for my $d (grow($p)) {
        last if $left-- <= 0;
        open(my $h, "<", "$d/swipt/devices.json") or next;
        my $raw = do { local $/; <$h> };
        close($h);
        my $m = eval { decode_json($raw // "") };
        next if ref($m) ne "HASH";
        my $shown = $own ? "" : $d;
        utf8::decode($shown);
        print "CCA_IOS_DIR ", $js->encode({ dir => $shown, names => [sort keys %$m] }), "\n";
    }
}
print "CCA_IOS_DIRS_DONE\n";
"#;

/// 一个配置目录里登记着的手机。dir 就是给 swipt 的 `XDG_CONFIG_HOME`（空的：默认的那个，不用给）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub dir: String,
    pub names: Vec<String>,
}

/// 手机在哪：swipt 在哪台 Mac 上跑（空的是本机）、它认得的设备名、登记着它的配置目录（空的是默认的）
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub ssh: String,
    pub device: String,
    pub config_home: String,
}

/// 名字比的时候的样子：照 Swipt 的写法（空格、标点都当成 `-`），小写
fn slug(name: &str) -> String {
    hub_slug(text::strip(name)).to_lowercase()
}

/// 两个名字说的是不是同一台手机：照 Swipt 的写法一样，或者一个只是少了前面的一截（`SE3-1` 就是 `iPhone-SE3-1`，不是 `SE3-11`、`SE3-21`）
pub fn same_phone(a: &str, b: &str) -> bool {
    let (a, b) = (slug(a), slug(b));
    !a.is_empty() && !b.is_empty() && (a == b || a.ends_with(&format!("-{b}")) || b.ends_with(&format!("-{a}")))
}

/// 登记着的手机里哪一台叫 wanted：（完整的名字, 目录）；没有是 None，对得上好几台时说有哪些
fn pick(wanted: &str, listed: &[Listed]) -> Result<Option<(String, String)>, String> {
    let want = slug(wanted);
    let all = || listed.iter().flat_map(|l| l.names.iter().map(move |n| (n, &l.dir)));
    if let Some((n, d)) = all().find(|(n, _)| slug(n) == want) {
        return Ok(Some((n.clone(), d.clone())));
    }
    let mut near: Vec<(&String, &String)> = Vec::new();
    for (n, d) in all().filter(|(n, _)| same_phone(n, wanted)) {
        if !near.iter().any(|(x, _)| slug(x) == slug(n)) {
            near.push((n, d));
        }
    }
    match near.as_slice() {
        [] => Ok(None),
        [(n, d)] => Ok(Some((n.to_string(), d.to_string()))),
        many => {
            let names: Vec<&str> = many.iter().map(|(n, _)| n.as_str()).collect();
            Err(format!("「{wanted}」对得上好几台手机（{}）：写完整的名字", names.join("、")))
        }
    }
}

/// `*` 只在一段路径里算（不跨 `/`）：照顺序对上隔开的几截
fn wild(pat: &str, name: &str) -> bool {
    let parts: Vec<&str> = pat.split('*').collect();
    let (first, last) = (parts[0], parts[parts.len() - 1]);
    let Some(mut rest) = name.strip_prefix(first) else { return false };
    for p in &parts[1..parts.len() - 1] {
        let Some(i) = rest.find(p) else { return false };
        rest = &rest[i + p.len()..];
    }
    rest.ends_with(last)
}

/// 配置目录里的 `*` 换成实际有的目录（照名字排好，点开头的不算）；没写 `*` 的原样
fn grow(pattern: &str) -> Vec<String> {
    let full = path::expanduser(pattern);
    if !full.contains('*') {
        return vec![full];
    }
    let mut out = vec![String::new()];
    for seg in full.split('/').filter(|s| !s.is_empty()) {
        if !seg.contains('*') {
            out.iter_mut().for_each(|d| *d = format!("{d}/{seg}"));
            continue;
        }
        let mut next = Vec::new();
        for d in &out {
            let entries = std::fs::read_dir(if d.is_empty() { "/" } else { d }).map(|r| r.flatten().collect::<Vec<_>>());
            let mut names: Vec<String> = entries
                .unwrap_or_default()
                .into_iter()
                .filter_map(|e| e.file_name().into_string().ok())
                .filter(|n| !n.starts_with('.') && wild(seg, n))
                .collect();
            names.sort();
            next.extend(names.into_iter().map(|n| format!("{d}/{n}")));
        }
        out = next;
    }
    out.truncate(DIRS_MAX);
    out
}

fn names_in(dir: &str) -> Vec<String> {
    match load_quiet(&path::join(dir, "swipt/devices.json")) {
        Some(V::Dict(d)) => {
            let mut names: Vec<String> = d.keys().iter().map(|k| k.to_string()).collect();
            names.sort();
            names
        }
        _ => Vec::new(),
    }
}

/// 本机的 swipt 登记了哪些手机
fn list_here(dirs: &[&str]) -> Vec<Listed> {
    let mut out = Vec::new();
    for pat in dirs {
        if pat.is_empty() {
            let base = proc::getenv("XDG_CONFIG_HOME").filter(|v| !v.is_empty()).unwrap_or_else(|| path::expanduser("~/.config"));
            out.push(Listed { dir: String::new(), names: names_in(&base) });
        } else {
            out.extend(grow(pat).into_iter().map(|d| Listed { names: names_in(&d), dir: d }));
        }
    }
    out.retain(|l| !l.names.is_empty());
    out
}

/// 经 SSH 在控机上跑一条命令的参数。不问密码、不问指纹（BatchMode）：没人在旁边答；wait 是最多等几秒连上。控机的地址可能是 Team 给的：
/// 不把这台机器的 SSH agent、X11 转过去（`~/.ssh/config` 里对所有主机都开着的也不算）
pub fn ssh_argv(ssh: &str, ssh_key: &str, wait: u32, remote_cmd: String) -> Result<Vec<String>, String> {
    let (user_host, port) = ssh_problem(ssh)?;
    let mut argv = vec!["ssh".to_string()];
    for o in ["BatchMode=yes", "ForwardAgent=no", "ForwardX11=no", &format!("ConnectTimeout={wait}")] {
        argv.extend(["-o".to_string(), o.to_string()]);
    }
    if let Some(p) = port {
        argv.extend(["-p".to_string(), p.to_string()]);
    }
    if !ssh_key.is_empty() {
        argv.extend(["-i".to_string(), ssh_key.to_string()]);
    }
    argv.extend(["--".to_string(), user_host, remote_cmd]);
    Ok(argv)
}

/// SSH 没连上控机：照 ssh 说的，告诉人怎么办
fn ssh_why(ssh: &str, err: &str) -> String {
    let last = text::strip(err).lines().last().map(|l| text::strip(l).to_string()).unwrap_or_default();
    if err.contains("REMOTE HOST IDENTIFICATION HAS CHANGED") {
        format!("手机接着的 {ssh} 的指纹和这台机器记着的不一样：先弄清楚为什么（重装过系统，还是连到了别的机器），再连")
    } else if err.contains("Host key verification failed") {
        format!("这台机器还没连过手机接着的 {ssh}：先在终端里 ssh 登录它一次，确认指纹")
    } else if err.contains("Permission denied") {
        format!("手机接着的 {ssh} 不认这台机器的 SSH 密钥：把公钥加到那台 Mac 上，或者用 cca ios setup --ssh-key 说用哪把私钥")
    } else if last.is_empty() {
        format!("连不上手机接着的 {ssh}")
    } else {
        format!("连不上手机接着的 {ssh}（{last}）")
    }
}

/// 控机的 swipt 登记了哪些手机
fn list_over_ssh(ssh: &str, ssh_key: &str, dirs: &[&str], wait: u32) -> Result<Vec<Listed>, String> {
    let argv = ssh_argv(ssh, ssh_key, wait, format!("exec /usr/bin/perl -e {}", sh_quote(LISTER)))?;
    let refs: Vec<&str> = argv.iter().map(String::as_str).collect();
    let input = json::dumps(&V::Dict(dict! { "dirs" => str_list(dirs) }), json::LINE);
    let done = match Proc::new(refs)
        .input(input.as_bytes())
        .stdout(Out::Capture)
        .stderr(Out::Capture)
        .timeout(f64::from(wait) + 15.0)
        .run()
    {
        Ok(d) => d,
        Err(ProcError::Timeout { .. }) => return Err(format!("手机接着的 {ssh} 没有回音")),
        Err(ProcError::Interrupted) => return Err("已中断".into()),
        Err(ProcError::Os(e)) => return Err(format!("运行 ssh 失败：{e}")),
    };
    let text = done.out();
    let mut out = Vec::new();
    for l in text.lines() {
        if let Some(rest) = l.strip_prefix("CCA_IOS_DIR ") {
            let Ok(V::Dict(d)) = json::loads(rest) else { continue };
            let names = d.list("names").map(|l| l.items()).unwrap_or_default();
            out.push(Listed {
                dir: d.str("dir").map(|s| s.to_string()).unwrap_or_default(),
                names: names.iter().filter_map(|n| n.as_str().map(str::to_string)).collect(),
            });
        }
    }
    if text.lines().any(|l| l == "CCA_IOS_DIRS_DONE") {
        return Ok(out);
    }
    if done.rc == 255 {
        return Err(ssh_why(ssh, &done.err()));
    }
    let last = text::strip(&done.err()).lines().last().unwrap_or("").to_string();
    let why = if last.is_empty() { format!("退出码 {}", done.rc) } else { last };
    Err(format!("在手机接着的 {ssh} 上看不了登记了哪些手机：{why}"))
}

/// 没登记这台手机：说登记了哪些
fn unknown(wanted: &str, whose: &str, listed: &[Listed], dirs: &[&str]) -> String {
    let mut names: Vec<&str> = listed.iter().flat_map(|l| l.names.iter().map(String::as_str)).collect();
    names.sort();
    names.dedup();
    if names.is_empty() {
        let shown: Vec<&str> = dirs.iter().map(|d| if d.is_empty() { "~/.config" } else { d }).collect();
        return format!("{whose}的 swipt 里一台手机都没登记（看的是 {}）", shown.join("、"));
    }
    let more = if names.len() > 12 { format!(" 等 {} 台", names.len()) } else { String::new() };
    format!("{whose}的 swipt 里没有登记「{wanted}」（登记了 {}{more}）", names[..names.len().min(12)].join("、"))
}

/// 找手机时知道的
pub struct Ask<'a> {
    /// 要找的名字
    pub wanted: &'a str,
    /// 名字不是这台机器上的人和连接一起写的（Team 给账号指定的、设备解析程序给的）：先看它登记在哪
    pub look: bool,
    /// 这台机器上配的控机（`cca ios setup --ssh`、绑定时单独写的）：空的是没配
    pub ssh: &'a str,
    pub ssh_key: &'a str,
    pub config_home: &'a str,
    pub team: Option<&'a TeamPhone>,
    /// 这台机器上有 swipt
    pub swipt_here: bool,
    /// 连控机最多等几秒
    pub wait: u32,
}

/// 手机在哪。先照这台机器上自己配的；没配控机时，本机的 swipt 登记着它就在本机，不然去 Team 说的那台 Mac 上找（没自己写私钥时用 Team 说的
/// 那一把）。这台机器上自己写了名字和连接的（配置目录里没有 `*`）照原样交给 swipt，不先看一遍——和没有 Team 时一样
pub fn locate(q: &Ask) -> Result<Place, String> {
    let (t_ssh, t_dir) = q.team.map_or(("", ""), |t| (t.host.ssh.as_str(), t.host.config_home.as_str()));
    let key_for = |ssh: &str| match q.team {
        Some(t) if q.ssh_key.is_empty() => t.host.at(ssh).ssh_key,
        _ => q.ssh_key.to_string(),
    };
    let place = |ssh: &str, device: &str, dir: &str| Place { ssh: ssh.into(), device: device.into(), config_home: dir.into() };
    let mine = !q.ssh.is_empty() || q.swipt_here; // 照这台机器自己的就能跑 swipt
    if !q.look && !q.config_home.contains('*') && (mine || t_ssh.is_empty()) {
        return Ok(place(q.ssh, q.wanted, q.config_home));
    }
    if re!(r"[:/]").found(q.wanted) {
        // 直接写的地址：swipt 不查登记，配置目录用不上
        let dir = if q.config_home.contains('*') { "" } else { q.config_home };
        return Ok(place(if mine { q.ssh } else { t_ssh }, q.wanted, dir));
    }
    let mut not_here = None;
    if mine {
        let mut dirs = vec![q.config_home];
        if !t_dir.is_empty() && t_dir != q.config_home {
            dirs.push(t_dir);
        }
        let (listed, whose) = if q.ssh.is_empty() {
            (list_here(&dirs), "这台 Mac ".to_string())
        } else {
            (list_over_ssh(q.ssh, &key_for(q.ssh), &dirs, q.wait)?, format!("手机接着的 {} ", q.ssh))
        };
        if let Some((name, dir)) = pick(q.wanted, &listed)? {
            return Ok(place(q.ssh, &name, &dir));
        }
        not_here = Some(unknown(q.wanted, &whose, &listed, &dirs));
    }
    if q.ssh.is_empty() && !t_ssh.is_empty() {
        let listed = list_over_ssh(t_ssh, &key_for(t_ssh), &[t_dir], q.wait)?;
        return match pick(q.wanted, &listed)? {
            Some((name, dir)) => Ok(place(t_ssh, &name, &dir)),
            None => Err(unknown(q.wanted, &format!("手机接着的 {t_ssh} "), &listed, &[t_dir])),
        };
    }
    Err(not_here.unwrap_or_else(|| {
        "这台机器上没有 swipt，也没说手机接在哪台 Mac 上（cca ios setup --ssh，或者管理员在 Team 里写上）".into()
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::login::ios_host::Host;
    use crate::py::fs as pyfs;

    fn l(dir: &str, names: &[&str]) -> Listed {
        Listed { dir: dir.into(), names: names.iter().map(|s| s.to_string()).collect() }
    }

    #[test]
    fn short_names_match_whole_segments_only() {
        assert!(
            same_phone("SE3-1", "iPhone-SE3-1")
                && same_phone("iPhone SE3-1", "iphone-se3-1")
                && same_phone("iPhone-SE3-1", "SE3-1")
        );
        assert!(
            !same_phone("SE3-1", "iPhone-SE3-11") && !same_phone("SE3-1", "iPhone-SE3-21") && !same_phone("SE3-1", "iPhoneSE3-1")
        );
        assert!(!same_phone("", "iPhone-SE3-1") && !same_phone("", ""));
        assert!(same_phone("小明的手机", "小明的手机") && !same_phone("小明的手机", "小红的手机"));

        let all =
            [l("", &["iPhone-SE3-2"]), l("/c/A", &["iPhone-SE3-1"]), l("/c/B", &["iPhone-SE3-11"]), l("/c/C", &["Old-SE3-11"])];
        let got = |w: &str| pick(w, &all);
        assert_eq!(got("SE3-1"), Ok(Some(("iPhone-SE3-1".into(), "/c/A".into()))));
        assert_eq!(got("iphone se3-2"), Ok(Some(("iPhone-SE3-2".into(), String::new()))));
        assert_eq!(got("old-se3-11"), Ok(Some(("Old-SE3-11".into(), "/c/C".into()))), "写全了的只认那一台");
        assert_eq!(got("SE3-9"), Ok(None));
        assert_eq!(got("SE3-11"), Err("「SE3-11」对得上好几台手机（iPhone-SE3-11、Old-SE3-11）：写完整的名字".into()));
        // 同一台登记在两个目录里：先列出来的那个，不算两台
        let twice = [l("/c/A", &["iPhone-SE3-1"]), l("/c/B", &["iphone-se3-1"])];
        assert_eq!(pick("SE3-1", &twice), Ok(Some(("iPhone-SE3-1".into(), "/c/A".into()))));
    }

    #[test]
    fn wildcards_stay_inside_one_path_segment() {
        for (pat, name, want) in [
            ("*", "UDID-1", true),
            ("UDID-*", "UDID-1", true),
            ("UDID-*", "udid-1", false),
            ("*-1", "UDID-1", true),
            ("*-1", "UDID-11", false),
            ("a*b*c", "a--b--c", true),
            ("a*b*c", "a--c--b", false),
            ("a*a", "a", false),
            ("x(1)*", "x(1)y", true),
        ] {
            assert_eq!(wild(pat, name), want, "{pat} {name}");
        }
    }

    /// 一台假的控机：两台手机各一个配置目录，另有默认的那个。返回（临时目录，主目录）
    fn phones() -> (pyfs::TempDir, String) {
        let d = pyfs::TempDir::new().unwrap();
        let home = path::join(&d.path, "主 目录");
        for (dir, body) in [
            (".config", r#"{"iPhone-Desk": "http://tok-desk@192.0.2.20:62078"}"#),
            (".config/swipt x/cli/UDID-A", r#"{"iPhone-SE3-1": "http://tok-one@192.0.2.21:62078"}"#),
            (
                ".config/swipt x/cli/UDID-B",
                r#"{"iPhone-SE3-2": {"url": "http://tok-two@192.0.2.22:62078"}, "小明的手机": "192.0.2.23"}"#,
            ),
            (".config/swipt x/cli/.hidden", r#"{"iPhone-SE3-3": "http://192.0.2.24"}"#),
            (".config/swipt x/cli/broken", "not json"),
        ] {
            let at = path::join(&home, &format!("{dir}/swipt"));
            std::fs::create_dir_all(&at).unwrap();
            std::fs::write(path::join(&at, "devices.json"), body).unwrap();
        }
        (d, home)
    }

    /// 控机那一头的 perl 和本机的列法一样：目录里带空格、中文，`*`，默认的目录；令牌不出来
    #[test]
    fn the_control_mac_lists_names_and_directories_without_tokens() {
        // Debian 最小的那种 perl 没有 JSON::PP（控机都是 macOS，自带）
        if !Proc::new(["/usr/bin/perl", "-MJSON::PP", "-e", "1"]).capture().run().is_ok_and(|d| d.rc == 0) {
            return;
        }
        let (_d, home) = phones();
        let run = |dirs: &[&str]| {
            let input = json::dumps(&V::Dict(dict! { "dirs" => str_list(dirs) }), json::LINE);
            let env = vec![("HOME".to_string(), home.clone()), ("PATH".to_string(), "/usr/bin:/bin".to_string())];
            // 和控机的登录 shell 一样经 `-c` 跑
            let cmd = format!("exec /usr/bin/perl -e {}", sh_quote(LISTER));
            let done = Proc::new(["/bin/sh", "-c", cmd.as_str()]).env(env).input(input.as_bytes()).capture().run().unwrap();
            assert_eq!(done.rc, 0, "{}", done.err());
            done.out()
        };
        let out = run(&["", "~/.config/swipt x/cli/*", "/nope/*/x"]);
        let at = format!("{home}/.config/swipt x/cli");
        assert_eq!(
            out,
            format!(
                "CCA_IOS_DIR {{\"dir\":\"\",\"names\":[\"iPhone-Desk\"]}}\n\
                 CCA_IOS_DIR {{\"dir\":\"{at}/UDID-A\",\"names\":[\"iPhone-SE3-1\"]}}\n\
                 CCA_IOS_DIR {{\"dir\":\"{at}/UDID-B\",\"names\":[\"iPhone-SE3-2\",\"小明的手机\"]}}\n\
                 CCA_IOS_DIRS_DONE\n"
            )
        );
        assert!(!out.contains("tok-") && !out.contains("192.0.2"), "网址、令牌不拿出来");
        assert_eq!(run(&[&format!("{at}/UDID-A")]).lines().count(), 2);
        // 本机的列法给一样的
        let here = list_here(&[&format!("{at}/*")]);
        assert_eq!(
            here,
            [l(&format!("{at}/UDID-A"), &["iPhone-SE3-1"]), l(&format!("{at}/UDID-B"), &["iPhone-SE3-2", "小明的手机"])]
        );
    }

    #[test]
    fn where_the_phone_is() {
        let (_d, home) = phones();
        let all = format!("{home}/.config/swipt x/cli/*");
        let host = |ssh: &str, dir: &str| Host { ssh: ssh.into(), config_home: dir.into(), ..Host::default() };
        let team = TeamPhone { team: "测试组".into(), device: "SE3-2".into(), host: host("", &all), ..TeamPhone::default() };
        let ask = |wanted: &'static str| Ask {
            wanted,
            look: true,
            ssh: "",
            ssh_key: "",
            config_home: "",
            team: Some(&team),
            swipt_here: true,
            wait: 1,
        };
        let at = |dir: &str, name: &str| Place { ssh: String::new(), device: name.into(), config_home: dir.into() };
        // 本机的 swipt 登记着它：完整的名字、它的目录
        let b = format!("{home}/.config/swipt x/cli/UDID-B");
        assert_eq!(locate(&ask("SE3-2")), Ok(at(&b, "iPhone-SE3-2")));
        // 没登记的说有哪些；一台都没登记的说看了哪里
        let why = locate(&ask("SE3-7")).unwrap_err();
        assert!(why.starts_with("这台 Mac 的 swipt 里没有登记「SE3-7」（登记了 iPhone-SE3-1、iPhone-SE3-2"), "{why}");
        let empty = TeamPhone { host: host("", "/nope/*"), ..team.clone() };
        let why = locate(&Ask { team: Some(&empty), config_home: "/nope", ..ask("SE3-7") }).unwrap_err();
        assert_eq!(why, "这台 Mac 的 swipt 里一台手机都没登记（看的是 /nope、/nope/*）");
        // 这台机器上自己写的名字照原样用，不先看；目录里有 `*` 的才找
        let own = |dir: &'static str| Ask { look: false, team: None, config_home: dir, ..ask("随便写的") };
        assert_eq!(locate(&own("")), Ok(at("", "随便写的")));
        assert_eq!(locate(&Ask { ssh: "ops@192.0.2.10", ..own("/cfg") }).unwrap().config_home, "/cfg");
        assert_eq!(locate(&Ask { look: false, team: None, config_home: &all, ..ask("se3-1") }).unwrap().device, "iPhone-SE3-1");
        // 地址：不查登记
        assert_eq!(locate(&ask("192.0.2.30:62078")), Ok(at("", "192.0.2.30:62078")));
        // 本机没有 swipt、哪儿都没说手机接在哪
        let why = locate(&Ask { swipt_here: false, ..ask("SE3-2") }).unwrap_err();
        assert!(why.contains("这台机器上没有 swipt"), "{why}");
        // 自己写的名字、本机没有 swipt 也没配控机、Team 也没说：和以前一样交给 swipt（由它说没有这个命令）
        assert_eq!(locate(&Ask { swipt_here: false, ..own("") }), Ok(at("", "随便写的")));
    }

    #[test]
    fn says_what_to_do_when_ssh_fails() {
        let why = |e: &str| ssh_why("ops@192.0.2.10", e);
        assert!(why("Host key verification failed.\n").contains("先在终端里 ssh 登录它一次"));
        assert!(
            why("@@@\n@ WARNING: REMOTE HOST IDENTIFICATION HAS CHANGED! @\nHost key verification failed.\n").contains("不一样")
        );
        assert!(why("ops@192.0.2.10: Permission denied (publickey).\n").contains("--ssh-key"));
        assert_eq!(
            why("ssh: connect to host 192.0.2.10 port 22: Operation timed out\r\n"),
            "连不上手机接着的 ops@192.0.2.10（ssh: connect to host 192.0.2.10 port 22: Operation timed out）"
        );
        assert_eq!(why(""), "连不上手机接着的 ops@192.0.2.10");
        assert_eq!(
            ssh_argv("ops@192.0.2.10:2222", "/k y", 3, "cmd".into()).unwrap().join("|"),
            "ssh|-o|BatchMode=yes|-o|ForwardAgent=no|-o|ForwardX11=no|-o|ConnectTimeout=3|-p|2222|-i|/k y|--|ops@192.0.2.10|cmd"
        );
    }
}
