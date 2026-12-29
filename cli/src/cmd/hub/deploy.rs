//! Team 的同步服务器的一键部署（docs/dev/team.md「部署」）：
//! - hub-installer：安装脚本。模板 server/hub-install.sh（编进辅助程序里：改了要重新编）里标着 CCA-HUB-EMBED 的那一行换成版本和
//!   服务端程序——就是 Linux 上的 cca-core（`team-server`、`team-acme` 两条子命令；x86_64、aarch64 各一份，gzip 以后 base64，
//!   服务器上照 `uname -m` 挑一份。从哪来见 payload.rs）。`cca team deploy --script` 打出来的、release.sh 放到发布页上的
//!   cca-hub-install.sh 都是它：在服务器上用 root 运行（加 --team-root 这个 Team 的根公钥）。服务器上不用 Python、不拉镜像
//! - `team_install`（cca team deploy 经 cmd/team/admin.rs 调）：经 SSH 在服务器上运行同一个脚本（从 stdin 给过去，前面放进根公钥和参数）
//! - `team_uninstall`（删除 Team：cca team leave 的管理员经 cmd/team/admin.rs 的 cmd_team_undeploy 调）：同样经 SSH 运行它的 --uninstall
//!   （这一份不带服务端程序：卸载用不着，不白传几 MB）
//! - `entry_install`、`entry_uninstall`（cca team entry … add / rm 经 cmd/team/admin/entry.rs 调）：同一个脚本的入口模式（--entry-to）——
//!   在另一台机器上装（卸）这个 Team 的入口：只转连接的 `cca-core team-entry`，没有证书、没有数据

use super::fail;
use super::payload::{self, Core};
use crate::cmd::cost::version_ok;
use crate::cmd::presence::{PRESENCE_PIN_RE, PRESENCE_URL_RE};
use crate::core::base::HOST_RE;
use crate::py::base64::b64encode;
use crate::py::path::{abspath, expanduser};
use crate::py::proc::{getenv, Cmd as Proc, In, Out, ProcError};
use crate::py::re::Re;
use crate::py::{text, Fail, R};
use std::net::{Ipv4Addr, Ipv6Addr};
use std::sync::LazyLock;

const TEMPLATE: &str = include_str!("../../../../server/hub-install.sh");
/// 模板里换成版本、服务端程序这些的那一行
const EMBED: &str = "# @CCA-HUB-EMBED@\n";
/// 在服务器上运行脚本的命令：root 直接运行，别的用户经免密码的 sudo（要密码时不运行，说一声：没有终端可问）。
/// 外面再包一层 sh -c：登录 shell 不一定是 sh（fish、csh）
const REMOTE: &str = r#"sh -c 'if [ "$(id -u)" = 0 ]; then exec sh -s; elif sudo -n true 2>/dev/null; then exec sudo -n sh -s; else echo "CCA-HUB fail sudo"; exit 1; fi'"#;
const USAGE: &str = "用法: py team-deploy Team [用户@]主机 [--ssh-port 端口] [--identity 私钥] [--port 端口] [--host 地址] \
                     [--web-port 端口 | --no-web] [--push 网关 --push-pin 公钥 | --no-push] [--mode docker|systemd] [--dir 目录] \
                     [--batch] [--askpass] [--check]";
const UNDEPLOY_USAGE: &str =
    "用法: py team-undeploy Team [用户@]主机 [--ssh-port 端口] [--identity 私钥] [--dir 目录] [--batch] [--askpass] [--check]";
const ENTRY_USAGE: &str =
    "用法: py team-entries Team add [用户@]主机 [--ssh-port 端口] [--identity 私钥] [--port 端口] [--host 地址] \
                           [--to 主机:端口] [--mode docker|systemd] [--dir 目录] [--batch] [--askpass] [--check]";
const ENTRY_RM_USAGE: &str =
    "用法: py team-entries Team uninstall 编号 [用户@]主机 [--ssh-port 端口] [--identity 私钥] [--dir 目录] [--batch] [--askpass] [--check]";

/// 经 SSH 在服务器上做的是哪一件：部署（装、更新：team_install）、卸载（删除 Team 时：team_uninstall），装、卸这个 Team 的入口
/// （entry_install、entry_uninstall）。说给人听的话不一样，收的选项也不一样（opts）
#[derive(Clone, Copy, Default, Debug, PartialEq)]
enum Job {
    #[default]
    Deploy,
    Undeploy,
    Entry,
    EntryRemove,
}

impl Job {
    fn usage(self) -> &'static str {
        match self {
            Job::Deploy => USAGE,
            Job::Undeploy => UNDEPLOY_USAGE,
            Job::Entry => ENTRY_USAGE,
            Job::EntryRemove => ENTRY_RM_USAGE,
        }
    }
    /// 「再部署」「SSH 登录不上……再卸载」里的那个词
    fn verb(self) -> &'static str {
        match self {
            Job::Deploy => "部署",
            Job::Undeploy => "卸载",
            Job::Entry => "装入口",
            Job::EntryRemove => "卸掉入口",
        }
    }
    /// 「服务器上没装完」「没卸载完」
    fn act(self) -> &'static str {
        match self {
            Job::Deploy | Job::Entry => "装",
            Job::Undeploy | Job::EntryRemove => "卸载",
        }
    }
    /// 要输私钥的密码、密码时在终端里接着做的那一条，和 App 里的那一步
    fn cmd(self) -> &'static str {
        match self {
            Job::Deploy => "cca team deploy",
            Job::Undeploy => "cca team leave",
            Job::Entry => "cca team entry Team add",
            Job::EntryRemove => "cca team entry Team rm",
        }
    }
    fn app(self) -> &'static str {
        match self {
            Job::Deploy => "部署",
            Job::Undeploy => "删掉这个 Team",
            Job::Entry => "添加入口",
            Job::EntryRemove => "去掉这个入口",
        }
    }
    /// 只是卸载：只收 SSH 的几项和 --dir
    fn removes(self) -> bool {
        matches!(self, Job::Undeploy | Job::EntryRemove)
    }
}

/// SSH 的目标（[用户@]主机；ssh 配置里的别名也行）：不能以 - 开头（会被当成 ssh 的选项）
static TARGET_RE: LazyLock<Re> = LazyLock::new(|| Re::new(r"^[A-Za-z0-9_][A-Za-z0-9._@:%\[\]-]*$"));

/// 服务端程序放在 here-document 里，这是这种机器的那一段的结束行（base64 里没有 _：数据的哪一行都不会和它一样；release.sh、
/// regress 照它取出那一段核对）
fn core_eof(arch: &str) -> String {
    format!("CCA_HUB_CORE_{arch}_EOF")
}

/// 安装脚本：模板里 EMBED 那一行换成
/// - 版本（CCA_HUB_VERSION）、带着哪几种机器的服务端程序（CCA_HUB_CORES：机器名用空格隔开，一份都不带是空的）和各份解开以后的
///   SHA-256（CCA_HUB_CORE_SHA256_<机器名>）
/// - 给 team_install 的几项（preamble；直接在服务器上运行的那一份是空的）
/// - 每种机器一个函数 hub_core_<机器名>：把那一份 gzip 过的 cca-core 的 base64 打出来（一行 64 个字符：openssl base64 -d 认的
///   样子），安装脚本的 core_put 解开、核对、试运行
///
/// cores 是空的（卸载用的那一份）就没有那几个函数：安装脚本装的时候看 CCA_HUB_CORES 是空的就停下
pub fn installer(preamble: &str, cores: &[Core]) -> String {
    let version = getenv("CCA_VERSION").filter(|v| version_ok(v)).unwrap_or_default();
    let arches: Vec<&str> = cores.iter().map(|c| c.arch).collect();
    let mut embed = format!("CCA_HUB_VERSION='{version}'\nCCA_HUB_CORES='{}'\n", arches.join(" "));
    for c in cores {
        embed.push_str(&format!("CCA_HUB_CORE_SHA256_{}='{}'\n", c.arch, c.sha256));
    }
    embed.push_str(preamble);
    for c in cores {
        let eof = core_eof(c.arch);
        let b = b64encode(&c.gz);
        embed.reserve(b.len() + b.len() / 64 + 128);
        embed.push_str(&format!("hub_core_{}() {{\n\tcat <<'{eof}'\n", c.arch));
        for line in b.as_bytes().chunks(64) {
            embed.push_str(std::str::from_utf8(line).unwrap_or_default());
            embed.push('\n');
        }
        embed.push_str(&format!("{eof}\n}}\n"));
    }
    TEMPLATE.replacen(EMBED, &embed, 1)
}

/// py hub-installer：把安装脚本打到 stdout（cca team deploy --script；release.sh 的 cca-hub-install.sh）。带着找得到的每种机器的
/// 服务端程序（发布的 cca 是两种都带）；一份都找不到就不打（payload.rs 说了为什么、怎么办）
pub fn cmd_hub_installer(args: &[String]) -> R<()> {
    if !args.is_empty() {
        return Err(Fail::Die("用法: py hub-installer".into()));
    }
    let cores = payload::linux_cores().map_err(Fail::Die)?;
    crate::out_raw!("{}", installer("", &cores));
    Ok(())
}

/// team_install 的参数
#[derive(Default)]
struct Opts {
    target: String,
    ssh_port: Option<String>,
    identity: Option<String>,
    port: Option<i64>,
    host: Option<String>,
    /// 手机的网页端：端口（--web-port）；Some(0) 是不开（--no-web）
    web: Option<i64>,
    /// 推送网关（--push、--push-pin：照服务端的规矩核对过的）；no_push 是 --no-push。都没有时服务器上照上次的
    push: Option<(String, String)>,
    no_push: bool,
    mode: Option<String>,
    dir: String,
    /// 没有终端：ssh 不问密码、不问要不要认这台主机
    batch: bool,
    /// 密码经 SSH_ASKPASS 给，只问一次（bash 的 askpass_run）
    askpass: bool,
    /// 只看登录得上不，不部署（ssh_check）
    check: bool,
    job: Job,
}

/// 读参数、核对：不对的都是 usage，还没连服务器。def_dir：没写 --dir 时装在哪。卸载只收 SSH 的几项和 --dir；入口没有网页端、推送
fn opts(args: &[String], def_dir: &str, job: Job) -> R<Opts> {
    let usage = job.usage();
    let mut o = Opts { dir: def_dir.into(), job, ..Default::default() };
    let (mut port, mut web, mut push_url, mut push_pin) = (None, None, None, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--batch" => o.batch = true,
            "--askpass" => o.askpass = true,
            "--check" => o.check = true,
            "--port" | "--host" | "--mode" if job.removes() => return fail("usage", usage),
            "--no-web" | "--web-port" | "--push" | "--push-pin" | "--no-push" if job != Job::Deploy => return fail("usage", usage),
            "--no-web" if web.is_none() => web = Some(String::new()),
            "--no-push" => o.no_push = true,
            f @ ("--ssh-port" | "--identity" | "--port" | "--host" | "--web-port" | "--mode" | "--dir" | "--push"
            | "--push-pin") => {
                let Some(v) = it.next().cloned() else { return fail("usage", usage) };
                match f {
                    "--ssh-port" => o.ssh_port = Some(v),
                    "--identity" => o.identity = Some(v),
                    "--port" => port = Some(v),
                    "--web-port" if web.is_none() => web = Some(v),
                    "--web-port" => return fail("usage", "--web-port 和 --no-web 只能写一个"),
                    "--host" => o.host = Some(v),
                    "--mode" => o.mode = Some(v),
                    "--push" => push_url = Some(v),
                    "--push-pin" => push_pin = Some(v),
                    _ => o.dir = v,
                }
            }
            t if o.target.is_empty() && !t.starts_with('-') => o.target = t.to_string(),
            _ => return fail("usage", usage),
        }
    }
    if o.target.is_empty() {
        return fail("usage", usage);
    }
    if TARGET_RE.fullmatch(&o.target).is_none() {
        return fail("usage", &format!("服务器写错了：{}", o.target));
    }
    if o.ssh_port.as_deref().is_some_and(|p| !p.bytes().all(|b| b.is_ascii_digit()) || !matches!(p.parse::<u32>(), Ok(1..=65535))) {
        return fail("usage", "SSH 端口要是 1～65535 的数字");
    }
    if let Some(p) = port {
        match p.parse::<i64>() {
            Ok(n @ 1024..=65535) if p.bytes().all(|b| b.is_ascii_digit()) => o.port = Some(n),
            _ => return fail("usage", "--port 要是 1024～65535 的端口"),
        }
    }
    match web.as_deref() {
        None => {}
        Some("") => o.web = Some(0),
        Some(p) => match p.parse::<i64>() {
            Ok(n @ 1024..=65535) if p.bytes().all(|b| b.is_ascii_digit()) && o.port != Some(n) => o.web = Some(n),
            _ => return fail("usage", "--web-port 要是 1024～65535 的端口（不能和 --port 一样）"),
        },
    }
    if o.mode.as_deref().is_some_and(|m| m != "docker" && m != "systemd") {
        return fail("usage", "--mode 是 docker 或者 systemd");
    }
    // 推送网关：--push、--push-pin 一起写，照服务端的规矩查（server/push.rs 的 Gateway::parse：安装脚本的 pick_push 也查）；--no-push 不用
    o.push = match (push_url, push_pin) {
        (None, None) => None,
        _ if o.no_push => return fail("usage", "--no-push 和 --push、--push-pin 只能写一种"),
        (Some(url), Some(pin)) => match crate::server::push::Gateway::parse(&url, &pin) {
            Ok(_) => Some((url, pin)),
            Err(why) => return fail("usage", &why),
        },
        _ => return fail("usage", "--push 和 --push-pin（推送网关证书的公钥）要一起写"),
    };
    o.dir = match dir_of(&o.dir) {
        Ok(d) => d,
        Err(why) => return fail("usage", why),
    };
    if o.host.as_deref().is_some_and(|h| HOST_RE.fullmatch(h).is_none()) {
        return fail("usage", "--host 要是 IP 或者域名");
    }
    Ok(o)
}

/// systemd 方式的服务看不到、写不了，或者重启就清掉的地方（unit 的 ProtectSystem=full、ProtectHome、PrivateTmp、PrivateDevices；
/// /run 是 tmpfs）：--dir 不能在它们下面。和安装脚本的 dir_check 一样
const DIR_HIDDEN: [&str; 17] = [
    "/usr", "/boot", "/efi", "/etc", "/home", "/root", "/run", "/var/run", "/tmp", "/var/tmp", "/dev", "/proc", "/sys", "/bin",
    "/sbin", "/lib", "/lib64",
];

/// 几个 Team 共用的证书助手装在这里（安装脚本的 AD）：Team 的服务器不能装进去，照它卸载会把证书助手的程序和账户删掉
const ACME_DIR: &str = "/opt/cca-team-acme";

/// --dir：/ 下面的一个目录（不是 /，没有空的、.、.. 这样的一节），只用字母、数字和 . _ - /，不在 DIR_HIDDEN 下面，不是 ACME_DIR；
/// 末尾的 / 去掉。和安装脚本的 dir_check 一样
fn dir_of(d: &str) -> Result<String, &'static str> {
    let d = d.strip_suffix('/').unwrap_or(d);
    let ok = d.strip_prefix('/').is_some_and(|rest| rest.split('/').all(|p| !p.is_empty() && p != "." && p != ".."))
        && d.bytes().all(|b| b.is_ascii_alphanumeric() || b"._/-".contains(&b));
    if !ok {
        return Err("--dir 要是服务器上 / 下面的一个目录（绝对路径，只用字母、数字和 . _ - /）");
    }
    if DIR_HIDDEN.iter().any(|h| d.strip_prefix(h).is_some_and(|r| r.is_empty() || r.starts_with('/'))) {
        return Err("--dir 不能在 /usr、/etc、/home、/root、/run、/tmp 这些下面（systemd 方式的服务看不到、写不了那里）");
    }
    if d.strip_prefix(ACME_DIR).is_some_and(|r| r.is_empty() || r.starts_with('/')) {
        return Err("--dir 不能是 /opt/cca-team-acme（或者它下面）：几个 Team 共用的证书助手装在那里");
    }
    Ok(d.to_string())
}

/// 单引号包起来（只给已经核对过样子的值用：里面没有单引号）
fn sq(v: &str) -> String {
    format!("'{v}'")
}

/// 单引号包起来，里面的单引号写成 '\''：Team 的名字什么字都可能有（只是没有控制字符）
fn shq(v: &str) -> String {
    format!("'{}'", v.replace('\'', r"'\''"))
}

/// ssh 的那几个选项（-p、-i）。没有终端（--batch）：BatchMode，不问密码；--askpass：只用密码，经 SSH_ASKPASS 问一次（bash 的 askpass_run
/// 只给一次，问第二次读不到东西）。App 里（先 --check，再 --askpass）没人能答要不要认这台主机：第一次见的认下（accept-new，和在终端里
/// 答 yes 一样；要 OpenSSH 7.6），和记下的不一样时照旧不连（ssh_check 说是 ssh_hostkey），ssh 自己的提醒（记下了新主机）不打出来。
/// 命令行里没有终端（只有 --batch）的照旧：没见过的主机不连
fn ssh_argv(o: &Opts) -> Vec<String> {
    let mut v: Vec<String> = vec!["ssh".into(), "-o".into(), "ConnectTimeout=15".into()];
    let opt = |v: &mut Vec<String>, kv: &str| v.extend(["-o".into(), kv.into()]);
    if o.askpass {
        for kv in ["PubkeyAuthentication=no", "PreferredAuthentications=keyboard-interactive,password", "NumberOfPasswordPrompts=1"]
        {
            opt(&mut v, kv);
        }
    } else if o.batch {
        opt(&mut v, "BatchMode=yes");
    }
    if o.askpass || o.check {
        opt(&mut v, "StrictHostKeyChecking=accept-new");
        opt(&mut v, "LogLevel=ERROR");
    }
    if let Some(p) = &o.ssh_port {
        v.extend(["-p".into(), p.clone()]);
    }
    if let Some(k) = &o.identity {
        v.extend(["-i".into(), k.clone(), "-o".into(), "IdentitiesOnly=yes".into()]);
    }
    v
}

/// 经 SSH 在服务器上运行安装脚本（装、更新、卸载），读它的结果：安装脚本说了 ok 才算成。-T：不要伪终端（ssh 配置里写了 RequestTTY
/// 也不要：脚本从 stdin 过去）；ServerAliveInterval：等服务起来、等证书时可能好一阵没有输出，别让路上的 NAT 把连接断了。整个最多
/// 等半个小时。cores：要传过去的服务端程序（卸载时是空的）。服务器那头没读完就退出了（sudo 要密码：REMOTE 说一声就退出）也没关系：
/// 往断了的管道里写不算错（py::proc）
fn run_remote(o: &Opts, preamble: &str, cores: &[Core]) -> R<Report> {
    let mut argv = ssh_argv(o);
    argv.extend(["-T".into(), "-o".into(), "ServerAliveInterval=30".into(), o.target.clone(), REMOTE.into()]);
    let ran = Proc::new(argv).input(installer(preamble, cores)).capture().stderr(Out::Inherit).timeout(1800.0).run();
    crate::py::signal::check()?;
    let done = match ran {
        Ok(d) => d,
        Err(ProcError::Timeout { .. }) => {
            return fail(
                "install",
                &format!("服务器上半个小时还没{}完：停下了（在服务器上看看 docker、systemd 在做什么）", o.job.act()),
            )
        }
        Err(_) => return fail("ssh", "这台设备上没有 ssh"),
    };
    let r = report(&done.out());
    if let Some((code, why)) = &r.fail {
        return fail(fail_code(code), &fail_why(code, why, o));
    }
    if !r.ok {
        if done.rc == 255 {
            let hint = if o.batch && !o.askpass {
                format!("；要输密码的话，在终端里运行 {}（或者在 cca App 里{}）", o.job.cmd(), o.job.app())
            } else {
                String::new()
            };
            // 部署到一半断了也是 255：服务起来以后才断的，服务器上已经是这一次的了（安装脚本不再换回），再运行时照它判断
            return fail("ssh", &format!("SSH 连不上 {}、登录不了，或者中途断了（上面是 ssh 说的）{hint}", o.target));
        }
        return fail("install", &format!("服务器上没{}完（上面是服务器那边的输出）", o.job.act()));
    }
    Ok(r)
}

/// 装、更新（team_install）：run_remote，再要安装脚本说清楚装好的服务器用哪个端口、哪张证书
fn run_installer(o: &Opts, preamble: &str, cores: &[Core]) -> R<Report> {
    let r = run_remote(o, preamble, cores)?;
    if PRESENCE_PIN_RE.fullmatch(&r.pin).is_none() || !(1..=65535).contains(&r.port) {
        return fail("install", "服务器没说清楚装好的服务器用哪个端口、哪张证书");
    }
    Ok(r)
}

/// 安装脚本回来的结果（stdout 里 CCA-HUB 开头的那些行：安装脚本的 report_managed、die）
#[derive(Default, Debug, PartialEq)]
struct Report {
    mode: String,
    port: i64,
    /// 安装脚本这次定下的服务器地址（--host、服务器上记着的、放进的 ssh -G 的 hostname、它看得到的公网 IP；认不出时空着）
    host: String,
    /// Team 的服务器：远程会话的中转的数据端口（没开是 0；旧的安装脚本不说这一项）
    relay: i64,
    /// 手机的网页端的地址（https://地址:端口/；没开是空的）、证书拿到了没有（ok | wait）、没开的原因（port80 | acme_old | lan | host |
    /// web_port；acme_old：80 端口被另一个 Team 用以前的安装脚本装的、它自己的证书助手占着）
    web: String,
    web_cert: String,
    web_off: String,
    /// 推送网关的地址（开着中转、用着推送时；旧的安装脚本不说这一项）
    push: String,
    /// 装的是入口时：它的公钥（32 个字节的 base64）、Team 的服务器认不认它（ok | unknown：还没登记）
    entry_key: String,
    entry_check: String,
    pin: String,
    state: String,
    ok: bool,
    fail: Option<(String, String)>,
}

fn report(stdout: &str) -> Report {
    let mut r = Report::default();
    for line in stdout.lines() {
        let Some(rest) = line.strip_prefix("CCA-HUB ") else { continue };
        let (k, v) = rest.split_once(' ').unwrap_or((rest, ""));
        match k {
            "mode" => r.mode = v.to_string(),
            "port" => r.port = v.parse().unwrap_or(0),
            "host" => r.host = v.to_string(),
            "relay" => r.relay = v.parse().unwrap_or(0),
            "web" => r.web = v.to_string(),
            "web_cert" => r.web_cert = v.to_string(),
            "web_off" => r.web_off = v.to_string(),
            "push" => r.push = v.to_string(),
            "entry_key" => r.entry_key = v.to_string(),
            "entry_check" => r.entry_check = v.to_string(),
            "pin" => r.pin = v.to_string(),
            "state" => r.state = v.to_string(),
            "ok" => r.ok = true,
            "fail" => {
                let (c, why) = v.split_once(' ').unwrap_or((v, ""));
                r.fail = Some((c.to_string(), why.to_string()));
            }
            _ => {}
        }
    }
    r
}

/// 安装脚本说的原因码 → bash 的（认不出的当作 install）
fn fail_code(code: &str) -> &'static str {
    match code {
        "root" | "sudo" => "root",
        "deps" => "deps",
        "image" => "image",
        "port" => "port",
        "taken" => "taken",
        "usage" => "usage",
        "start" => "start",
        "host" => "host",
        // 装入口：那台机器连不上 Team 的服务器的数据端口 / 服务器太旧、不认入口 / 那台机器的时间不对
        "entry_to" => "entry_to",
        "entry_old" => "old",
        "entry_clock" => "clock",
        _ => "install",
    }
}

/// 给人看的原因：安装脚本说的就是全部（那个目录里装着别的：换 --dir）；sudo 要密码的再说怎么办
fn fail_why(code: &str, why: &str, o: &Opts) -> String {
    match code {
        "sudo" => format!("{} 不是 root，sudo 又要密码：用 root 登录（root@服务器），或者给这个用户免密码的 sudo", o.target),
        _ if why.is_empty() => format!("服务器上没{}成", o.job.act()),
        _ => why.to_string(),
    }
}

/// Team 的同步服务器装好了（team_install）：各台设备该连的地址、证书公钥的指纹、怎么装的
pub struct TeamInstalled {
    pub url: String,
    pub pin: String,
    pub mode: String,
    pub state: String,
    pub port: i64,
    /// 远程会话的中转的数据端口（Team 的服务器给这个 Team 的会话做中转）；0 是没开
    pub relay: i64,
    /// 手机的网页端（安装脚本的 report_managed）：地址（没开是空的）、证书（ok | wait）、没开的原因
    pub web: String,
    pub web_cert: String,
    pub web_off: String,
    /// 推送网关的地址（会话里的通知经它推到手机上；没用推送是空的）
    pub push: String,
    pub dir: String,
    /// 地址是内网的：别的网络里的设备连不上
    pub lan: bool,
    /// 经 SSH 装到的哪台（[用户@]主机，ssh 配置里的别名也行）和 SSH 端口（没写是空的：照 ssh 的配置）：删除 Team 时照它卸载
    pub target: String,
    pub ssh_port: String,
    /// 部署时写的私钥（-i，绝对路径：换个目录运行也找得到；没写是空的）：删除 Team 时照它登录（App 里没法写 -i）
    pub identity: String,
}

/// Team 的根公钥（ssh-ed25519 AAAA…）里 base64 的那一段：放进安装脚本的 CCA_HUB_TEAM_ROOT
fn root_key(root: &str) -> R<String> {
    match root.split(' ').nth(1).filter(|k| !k.is_empty() && k.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'/'))
    {
        Some(k) => Ok(k.to_string()),
        None => fail("key", "这个 Team 的根公钥读不出来"),
    }
}

/// Team 的同步服务器的一键部署（cca team deploy：cmd/team/admin.rs 的 cmd_team_deploy 调）。args 是 Opts 那一套参数；root 是 Team 的
/// 根公钥（ssh-ed25519 AAAA…），svc 是服务名（cca-team-<编号的前 8 位>：一台服务器上每个 Team
/// 一个服务，目录默认 /opt/<服务名>），name 是 Team 的名字（--name：网页端的标题、手机主屏幕上的名字带上它）；old 是这个 Team
/// 现在接着的地址和证书公钥的指纹。--check 只看登录得上不（返回 None）。
/// 装好了返回各台设备该连的地址：--host；没写时，装好的那台用的证书就是现在接着的那张（还是那台服务器：只是更新）就照原来的地址，
/// 不然照安装脚本定下的（report 的 host）。安装脚本在装之前定地址（手机的网页端的证书要它）：--host；没写时照服务器上记着的（.env 的
/// CCA_HUB_HOST：只是更新，不拿 ssh 的主机名盖掉——ssh 走的可能是内网地址、别名），没记着（第一次装、搬到别的服务器）才用这里放进的
/// ssh -G 的 hostname（CCA_HUB_HOST_HINT），再是它看得到的公网 IP
pub fn team_install(
    args: &[String],
    root: &str,
    svc: &str,
    name: &str,
    old: Option<(&str, &[String])>,
) -> R<Option<TeamInstalled>> {
    let o = opts(args, &format!("/opt/{svc}"), Job::Deploy)?;
    if o.check {
        ssh_check(&o)?;
        return Ok(None);
    }
    let key = root_key(root)?;
    // 要传过去的服务端程序：连服务器之前先找齐（这份 cca 不完整、刚更新过时，不用登录一次才知道）
    let cores = match payload::linux_cores() {
        Ok(c) => c,
        Err(why) => return fail("install", &why),
    };
    let mut pre = format!("CCA_HUB_MANAGED=1\nCCA_HUB_TEAM_ROOT={}\n", sq(&key));
    if o.host.is_none() {
        let hint = ssh_host(&o);
        if HOST_RE.fullmatch(&hint).is_some() {
            pre.push_str(&format!("CCA_HUB_HOST_HINT={}\n", sq(&hint)));
        }
    }
    pre.push_str(&format!("set -- --dir {}", sq(&o.dir)));
    if !name.is_empty() && !name.contains(['\n', '\r']) {
        pre.push_str(&format!(" --name {}", shq(name)));
    }
    if let Some(p) = o.port {
        pre.push_str(&format!(" --port {p}"));
    }
    match o.web {
        Some(0) => pre.push_str(" --no-web"),
        Some(p) => pre.push_str(&format!(" --web-port {p}")),
        None => {}
    }
    match &o.push {
        Some((url, pin)) => pre.push_str(&format!(" --push {} --push-pin {}", shq(url), shq(pin))),
        None if o.no_push => pre.push_str(" --no-push"),
        None => {}
    }
    if let Some(h) = o.host.as_ref().filter(|h| HOST_RE.fullmatch(h).is_some()) {
        pre.push_str(&format!(" --host {}", sq(h)));
    }
    if let Some(m) = &o.mode {
        pre.push_str(&format!(" --{m}"));
    }
    pre.push('\n');
    let r = run_installer(&o, &pre, &cores)?;
    let host = match (&o.host, old) {
        (Some(h), _) => h.clone(),
        (None, Some((u, pins))) if pins.contains(&r.pin) => url_parts(u).0,
        _ if !r.host.is_empty() => r.host.clone(),
        _ => ssh_host(&o),
    };
    if HOST_RE.fullmatch(&host).is_none() {
        return fail("host", &format!("服务器装好了，但认不出各台设备该连的地址（{host}）：加 --host 公网IP或域名，再运行一次"));
    }
    let hp = if host.contains(':') { format!("[{host}]") } else { host.clone() };
    Ok(Some(TeamInstalled {
        url: format!("https://{hp}:{}", r.port),
        pin: r.pin,
        mode: r.mode,
        state: r.state,
        port: r.port,
        relay: r.relay,
        web: r.web,
        web_cert: r.web_cert,
        web_off: r.web_off,
        push: r.push,
        dir: o.dir.clone(),
        lan: lan_only(&host),
        target: o.target.clone(),
        ssh_port: o.ssh_port.clone().unwrap_or_default(),
        identity: o.identity.as_deref().map(|k| abspath(&expanduser(k))).unwrap_or_default(),
    }))
}

/// 卸载时放进安装脚本的几项：根公钥（安装脚本核对目录里装着的是这个 Team 的：不是就说 taken，什么都不动）和 --uninstall --dir
fn uninstall_preamble(key: &str, dir: &str) -> String {
    format!("CCA_HUB_MANAGED=1\nCCA_HUB_TEAM_ROOT={}\nset -- --uninstall --dir {}\n", sq(key), sq(dir))
}

/// 删除 Team 时卸掉它的同步服务器（cmd/team/admin.rs 的 cmd_team_undeploy 调）：经 SSH 运行同一个安装脚本的 --uninstall --dir 目录——停掉
/// 这个 Team 的服务、删掉它的程序、证书、数据和系统用户，去掉它在共用的证书助手里的登记（最后一个用证书助手的 Team 连证书助手一起删）。
/// args 是 Opts 里 SSH 的那几项和 --dir（默认 /opt/<服务名>）；--check 只看登录得上不（返回 None）。卸好了返回目录。
/// 目录里没装（安装脚本的 none）、装着别的 Team（taken）都算没卸成：原因码 install、taken
pub fn team_uninstall(args: &[String], root: &str, svc: &str) -> R<Option<String>> {
    let o = opts(args, &format!("/opt/{svc}"), Job::Undeploy)?;
    if o.check {
        ssh_check(&o)?;
        return Ok(None);
    }
    let key = root_key(root)?;
    // 卸载用不着服务端程序：这一份不带（安装脚本的 --uninstall 不看它）
    run_remote(&o, &uninstall_preamble(&key, &o.dir), &[])?;
    Ok(Some(o.dir))
}

/// 入口把连接转到哪里（主机:端口；IPv6 的地址放在方括号里）：和安装脚本的 pick_entry 查的一样
static ENTRY_TO_RE: LazyLock<Re> =
    LazyLock::new(|| Re::new(r"^(?:[A-Za-z0-9](?:[A-Za-z0-9.-]*[A-Za-z0-9])?|\[[0-9A-Fa-f:.]+\]):([0-9]{1,5})$"));

/// --to 的样子对不对（端口 1～65535）
pub fn entry_to_ok(to: &str) -> bool {
    ENTRY_TO_RE.fullmatch(to).is_some_and(|m| matches!(m.g(1).parse::<u32>(), Ok(1..=65535)))
}

/// Team 的入口装好了（entry_install）
pub struct EntryInstalled {
    /// 这次定下的入口的地址（IPv6 不带方括号）：--host，没写时照安装脚本定下的（那台机器上记着的、ssh 的主机名、它看得到的公网 IP）
    pub host: String,
    /// 命令里写了 --host
    pub host_given: bool,
    pub port: i64,
    /// 入口的公钥（32 个字节的 base64）：要登记到 Team 的服务器上
    pub key: String,
    pub mode: String,
    pub dir: String,
    /// 地址是内网的：别的网络里的设备连不上
    pub lan: bool,
    /// 经 SSH 装到的哪台、SSH 端口、写的私钥（和 TeamInstalled 的一样）：去掉这个入口时照它卸载
    pub target: String,
    pub ssh_port: String,
    pub identity: String,
}

/// 在另一台机器上装这个 Team 的入口（cca team entry Team add：cmd/team/admin/entry.rs 调）：经 SSH 运行安装脚本的入口模式
/// （--entry-to：只转连接的 cca-core team-entry，没有证书、没有数据；再运行是更新，密钥不变）。args 是 Opts 里 SSH 的几项和
/// --port、--host、--mode、--dir（默认 /opt/<服务名>）；root 是 Team 的根公钥，svc 是服务名（cca-entry-<编号的前 8 位>），to 是它
/// 把连接转到哪里（Team 的服务器的 主机:数据端口；调用方查过样子：entry_to_ok）。--check 只看登录得上不（返回 None）。
/// 安装脚本先看那台机器连得上 to 不、服务器认不认入口（连不上是 entry_to，服务器太旧是 old，那台机器的时间不对是 clock），
/// 装好了说它的公钥——还要登记到 Team 的服务器上，服务器才认它转来的连接
pub fn entry_install(args: &[String], root: &str, svc: &str, to: &str) -> R<Option<EntryInstalled>> {
    let o = opts(args, &format!("/opt/{svc}"), Job::Entry)?;
    if o.check {
        ssh_check(&o)?;
        return Ok(None);
    }
    if !entry_to_ok(to) {
        return fail("usage", "--to 要写成 主机:端口（Team 的服务器的数据端口；IPv6 的地址放在方括号里）");
    }
    let key = root_key(root)?;
    let cores = match payload::linux_cores() {
        Ok(c) => c,
        Err(why) => return fail("install", &why),
    };
    // 没写 --host：ssh 照它的配置连的那台的地址给安装脚本当参考（那台机器上记着的优先，和 team_install 一样）
    let hint = if o.host.is_none() { Some(ssh_host(&o)).filter(|h| HOST_RE.fullmatch(h).is_some()) } else { None };
    let r = run_remote(&o, &entry_preamble(&key, &o, to, hint.as_deref()), &cores)?;
    let said = crate::server::entry::key_bytes(&r.entry_key).is_some()
        && (1..=65535).contains(&r.port)
        && matches!(r.entry_check.as_str(), "ok" | "unknown");
    if !said {
        return fail("install", "那台机器没说清楚装好的入口用哪个端口、哪把密钥");
    }
    let host = match &o.host {
        Some(h) => h.clone(),
        None if !r.host.is_empty() => r.host.clone(),
        None => ssh_host(&o),
    };
    if HOST_RE.fullmatch(&host).is_none() {
        return fail("host", &format!("入口装好了，但认不出各台设备该连的地址（{host}）：加 --host 公网IP或域名，再运行一次"));
    }
    Ok(Some(EntryInstalled {
        lan: lan_only(&host),
        host,
        host_given: o.host.is_some(),
        port: r.port,
        key: r.entry_key,
        mode: r.mode,
        dir: o.dir.clone(),
        target: o.target.clone(),
        ssh_port: o.ssh_port.clone().unwrap_or_default(),
        identity: o.identity.as_deref().map(|k| abspath(&expanduser(k))).unwrap_or_default(),
    }))
}

/// 去掉一个入口时卸掉那台机器上的（cmd/team/admin/entry.rs 调）：经 SSH 运行安装脚本的 --uninstall --entry --dir 目录——停掉这个
/// Team 的入口、删掉它的程序、密钥和系统用户（带着根公钥：目录里装着的不是这个 Team 的入口就说 taken，什么都不动）。args 是 Opts 里
/// SSH 的那几项和 --dir（默认 /opt/<服务名>）；--check 只看登录得上不（返回 None）。卸好了返回目录
pub fn entry_uninstall(args: &[String], root: &str, svc: &str) -> R<Option<String>> {
    let o = opts(args, &format!("/opt/{svc}"), Job::EntryRemove)?;
    if o.check {
        ssh_check(&o)?;
        return Ok(None);
    }
    let key = root_key(root)?;
    run_remote(&o, &entry_uninstall_preamble(&key, &o.dir), &[])?;
    Ok(Some(o.dir))
}

/// 装入口时放进安装脚本的几项：根公钥（照它算服务名，那一行的签名也是给这个 Team 的）、没写 --host 时参考的地址、--entry-to 和
/// 别的选项（值都核对过样子：opts、entry_to_ok）
fn entry_preamble(key: &str, o: &Opts, to: &str, hint: Option<&str>) -> String {
    let mut pre = format!("CCA_HUB_MANAGED=1\nCCA_HUB_TEAM_ROOT={}\n", sq(key));
    if let Some(h) = hint {
        pre.push_str(&format!("CCA_HUB_HOST_HINT={}\n", sq(h)));
    }
    pre.push_str(&format!("set -- --dir {} --entry-to {}", sq(&o.dir), sq(to)));
    if let Some(p) = o.port {
        pre.push_str(&format!(" --port {p}"));
    }
    if let Some(h) = o.host.as_ref().filter(|h| HOST_RE.fullmatch(h).is_some()) {
        pre.push_str(&format!(" --host {}", sq(h)));
    }
    if let Some(m) = &o.mode {
        pre.push_str(&format!(" --{m}"));
    }
    pre.push('\n');
    pre
}

/// 卸掉入口时放进安装脚本的几项：--entry 是说目录里装着的该是这个 Team 的入口（不是的说 taken，什么都不动）
fn entry_uninstall_preamble(key: &str, dir: &str) -> String {
    format!("CCA_HUB_MANAGED=1\nCCA_HUB_TEAM_ROOT={}\nset -- --uninstall --entry --dir {}\n", sq(key), sq(dir))
}

/// --check：只看登录得上不（`ssh … true`，不运行安装脚本，什么都不动）。App 里部署前先查：成了退出码 0，没成见 ssh_trouble
fn ssh_check(o: &Opts) -> R<()> {
    let mut argv = ssh_argv(o);
    argv.extend(["-T".into(), o.target.clone(), "true".into()]);
    let ran = Proc::new(argv).stdin(In::Null).capture().stderr(Out::Capture).timeout(60.0).run();
    crate::py::signal::check()?;
    match ran {
        Ok(d) if d.rc == 0 => Ok(()),
        Ok(d) => {
            let (code, why) = ssh_trouble(&d.err(), o);
            fail(code, &why)
        }
        Err(ProcError::Timeout { .. }) => fail("ssh", &format!("SSH 一分钟还没登录上 {}", o.target)),
        Err(_) => fail("ssh", "这台设备上没有 ssh"),
    }
}

/// ssh 没登录上时说的（stderr）→ 原因码和给人看的原因：ssh_auth 这台设备的密钥登录不了、服务器认密码（bash 接着问密码）|
/// ssh_denied 密码不对（--askpass；不让 root 用密码登录的服务器，密码对了也是这样）| ssh_keyonly 服务器不让用密码、只认密钥（不认
/// 这台设备的）| ssh_hostkey 主机密钥和以前记下的不一样 | ssh 连不上（地址、端口不对，服务器没开机……：ssh 说的最后一句）。
/// Too many authentication failures：服务器只让试几次（MaxAuthTries），ssh-agent 里的密钥太多、还没轮到密码就断了：当作密钥登录不了
fn ssh_trouble(err: &str, o: &Opts) -> (&'static str, String) {
    let t = &o.target;
    if err.contains("REMOTE HOST IDENTIFICATION HAS CHANGED") || err.contains("Host key verification failed") {
        return (
            "ssh_hostkey",
            format!(
                "{t} 的 SSH 主机密钥和这台设备以前记下的不一样（服务器重装过系统，或者有人在中间冒充它）：确认是重装过的话，\
                 在终端里运行 ssh-keygen -R 服务器地址 删掉记下的那一把，再{}",
                o.job.verb()
            ),
        );
    }
    let methods = err.split_once("Permission denied (").map(|(_, rest)| rest.split(')').next().unwrap_or(""));
    let many = err.contains("Too many authentication failures");
    if methods.is_some() || many {
        let password = many || methods.is_some_and(|m| m.split(',').any(|m| m == "password" || m == "keyboard-interactive"));
        return match (o.askpass, password) {
            (true, true) => ("ssh_denied", "密码不对".into()),
            (false, true) => match &o.identity {
                Some(k) => ("ssh_auth", format!("私钥 {k} 登录不了 {t}，要用密码登录")),
                None => ("ssh_auth", format!("这台设备的 SSH 密钥登录不了 {t}，要用密码登录")),
            },
            (true, false) => (
                "ssh_keyonly",
                format!(
                    "{t} 不让用密码登录，只认 SSH 密钥：把这台设备的公钥加进服务器的 ~/.ssh/authorized_keys；加过了的话，可能是这台设备的\
                     密钥太多、服务器只让试几把，在 ~/.ssh/config 里给它写上 IdentityFile 和 IdentitiesOnly yes"
                ),
            ),
            // 写了私钥（-i；删除 Team 时照部署时记下的那把）：说是哪一把，它的公钥要在服务器上
            (false, false) => match &o.identity {
                Some(k) => (
                    "ssh_keyonly",
                    format!(
                        "{t} 不认私钥 {k}，也不让用密码登录：把它的公钥（{k}.pub）加进服务器的 ~/.ssh/authorized_keys，\
                         或者这把私钥有密码的话，在终端里运行 {}（在那里输私钥的密码）",
                        o.job.cmd()
                    ),
                ),
                None => (
                    "ssh_keyonly",
                    format!(
                        "{t} 不认这台设备的 SSH 密钥，也不让用密码登录：把这台设备的公钥加进服务器的 ~/.ssh/authorized_keys，\
                         或者私钥有密码的话，在终端里运行 {}（在那里输私钥的密码）",
                        o.job.cmd()
                    ),
                ),
            },
        };
    }
    match err.lines().rev().map(str::trim).find(|l| !l.is_empty()) {
        Some(last) => ("ssh", format!("SSH 连不上 {t}：{last}")),
        None => ("ssh", format!("SSH 连不上 {t}")),
    }
}

/// 服务器的地址（IPv6 不带方括号）：ssh 照它的配置连的那台（`ssh -G` 的 hostname：目标是 ssh 配置里的别名时是真的地址）；
/// ssh 太旧没有 -G 时是 @ 后面那段
fn ssh_host(o: &Opts) -> String {
    let mut argv = ssh_argv(o);
    argv.extend(["-G".into(), o.target.clone()]);
    let got = Proc::new(argv).stdin(In::Null).capture().stderr(Out::Null).timeout(15.0).run().ok().filter(|d| d.rc == 0);
    let host = got.and_then(|d| d.out().lines().find_map(|l| l.strip_prefix("hostname ").map(|h| h.trim().to_string())));
    let host = host.filter(|h| !h.is_empty()).unwrap_or_else(|| o.target.rsplit('@').next().unwrap_or("").to_string());
    host.trim_matches(['[', ']']).to_string()
}

/// 服务器的地址（https://主机:端口）里的主机（IPv6 不带方括号）和端口（认不出时是空的、0）
pub fn url_parts(url: &str) -> (String, i64) {
    let m = PRESENCE_URL_RE.match_(url);
    let host = m.as_ref().and_then(|m| m.name("host")).unwrap_or("").trim_matches(['[', ']']).to_string();
    (host, m.as_ref().and_then(|m| m.name("port")).and_then(text::to_int).unwrap_or(0))
}

/// 这个地址只在内网里连得上（私有地址、本机、链路本地、运营商级 NAT 的 100.64/10，IPv6 的 fc00::/7、fe80::/10）：别的设备出门在外就连不上
fn lan_only(host: &str) -> bool {
    if let Ok(ip) = host.parse::<Ipv4Addr>() {
        let [a, b, ..] = ip.octets();
        ip.is_private() || ip.is_loopback() || ip.is_link_local() || (a == 100 && (64..128).contains(&b))
    } else if let Ok(ip) = host.parse::<Ipv6Addr>() {
        let s = ip.segments()[0];
        ip.is_loopback() || (s & 0xfe00) == 0xfc00 || (s & 0xffc0) == 0xfe80
    } else {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::py::hash::sha256_hex;

    /// 冒充 Linux 上的服务端程序：两份不一样，一半能压、一半压不动（和 payload.rs 的测试一个办法）
    fn fake_core(arch: &'static str, n: usize) -> (Core, Vec<u8>) {
        let mut raw = format!("\x7fELF {arch} ").repeat(n).into_bytes();
        raw.extend((0..n as u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8));
        (Core { arch, gz: crate::py::gzip::compress(&raw, 9), sha256: sha256_hex(&raw) }, raw)
    }

    /// 在 sh 里运行一段脚本（从 stdin 给：和 ssh … sh -s 一样），给出退出码和 stdout
    fn sh_s(shell: &str, script: &str) -> (Option<i32>, String) {
        use std::io::Write;
        use std::process::{Command, Stdio};
        let mut p = Command::new(shell)
            .arg("-s")
            .current_dir(std::env::temp_dir())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .unwrap();
        let mut stdin = p.stdin.take().unwrap();
        let text = script.to_string();
        // 另起一个线程喂：脚本有几百 KB，管道装不下，sh 一边读一边往 stdout 写
        let feed = std::thread::spawn(move || {
            let _ = stdin.write_all(text.as_bytes());
        });
        let out = p.wait_with_output().unwrap();
        feed.join().unwrap();
        (out.status.code(), String::from_utf8_lossy(&out.stdout).into_owned())
    }

    #[test]
    fn installer_embeds_each_core_once() {
        assert!(TEMPLATE.contains(EMBED), "模板里要有 {EMBED}");
        let ((x, _), (a, _)) = (fake_core("X86_64", 3000), fake_core("AARCH64", 2000));
        let cores = [x, a];
        let s = installer("CCA_HUB_MANAGED=1\n", &cores);
        assert!(!s.contains(EMBED));
        assert!(s.starts_with("#!/bin/sh\n"));
        assert!(s.trim_end().ends_with("main \"$@\""));
        // 版本、带着哪几种、各自的校验值、放进的那几项，照这个先后，后面紧跟第一段
        let head = format!(
            "\nCCA_HUB_VERSION=''\nCCA_HUB_CORES='X86_64 AARCH64'\nCCA_HUB_CORE_SHA256_X86_64='{}'\n\
             CCA_HUB_CORE_SHA256_AARCH64='{}'\nCCA_HUB_MANAGED=1\nhub_core_X86_64() {{\n\tcat <<'CCA_HUB_CORE_X86_64_EOF'\n",
            cores[0].sha256, cores[1].sha256
        );
        assert!(s.contains(&head), "{}", &s[..s.find("hub_core_").unwrap_or(2000).min(s.len())]);
        // 每种机器正好一段：一行最多 64 个字符，解开就是给的那一份 gzip
        for c in &cores {
            let (open, close) =
                (format!("hub_core_{}() {{\n\tcat <<'{}'\n", c.arch, core_eof(c.arch)), format!("\n{}\n}}\n", core_eof(c.arch)));
            assert_eq!((s.matches(&open).count(), s.matches(&close).count()), (1, 1), "{}", c.arch);
            let body = s.split(&open).nth(1).and_then(|r| r.split(&close).next()).unwrap();
            assert!(body.lines().all(|l| !l.is_empty() && l.len() <= 64), "{}", c.arch);
            assert!(!body.contains('_'), "base64 里没有 _：哪一行都不会和结束行一样");
            assert!(
                crate::py::base64::b64decode(&body.replace('\n', ""), true).ok().as_deref() == Some(c.gz.as_slice()),
                "{}",
                c.arch
            );
        }
        // 只带一种的：CCA_HUB_CORES 里只有它，没有另一种的函数和校验值
        let one = installer("", &cores[1..]);
        assert!(one.contains("\nCCA_HUB_CORES='AARCH64'\nCCA_HUB_CORE_SHA256_AARCH64='"));
        assert!(!one.contains("hub_core_X86_64") && !one.contains("CCA_HUB_CORE_SHA256_X86_64"));
    }

    #[test]
    fn installer_parses_and_the_core_comes_back() {
        // 生成的脚本语法过得去（dash：Debian、Ubuntu 的 sh；没有时用 /bin/sh）；在 sh 里照安装脚本的 core_put 那一条管道解开，
        // 就是原样的程序（SHA-256 和写在脚本里的那一行一样）。脚本从 stdin 给（ssh … sh -s 就是这样）
        if !["/usr/bin/openssl", "/bin/openssl", "/usr/local/bin/openssl", "/opt/homebrew/bin/openssl"]
            .iter()
            .any(|p| std::path::Path::new(p).exists())
        {
            return; // 没有 openssl 的机器上测不了这一条
        }
        let ((x, x_raw), (a, a_raw)) = (fake_core("X86_64", 30000), fake_core("AARCH64", 20000));
        let s = installer("", &[x, a]);
        let dash = if std::path::Path::new("/bin/dash").exists() { "/bin/dash" } else { "/bin/sh" };
        let dir = crate::py::fs::TempDir::new().unwrap();
        let file = format!("{}/cca-hub-install.sh", dir.path);
        std::fs::write(&file, &s).unwrap();
        let body = s.trim_end().strip_suffix("main \"$@\"").expect("最后一行是 main \"$@\"");
        for shell in [dash, "/bin/sh"] {
            let syntax = std::process::Command::new(shell).arg("-n").arg(&file).current_dir(std::env::temp_dir()).output().unwrap();
            assert!(syntax.status.success(), "{shell} -n：{}", String::from_utf8_lossy(&syntax.stderr));
            for (arch, raw) in [("X86_64", &x_raw), ("AARCH64", &a_raw)] {
                // 模板里的函数（hexof）都定义了，不运行 main：只做 core_put 的那一条管道，再打出脚本里记的校验值
                let script = format!(
                    "{body}hub_core_{arch} | openssl base64 -d | gzip -dc | openssl dgst -sha256 -binary | hexof\n\
                     printf ' %s' \"$CCA_HUB_CORE_SHA256_{arch}\"\n"
                );
                let sum = sha256_hex(raw);
                assert_eq!(sh_s(shell, &script), (Some(0), format!("{sum} {sum}")), "{shell} {arch}");
            }
        }
    }

    #[test]
    fn team_names_survive_the_shell() {
        // 放进 set -- … --name 的 Team 的名字：sh 读回来一个字不差（单引号、$、反引号、空格都不当真）
        for name in ["甲组", "it's", "a'b'c", "$(touch x) `y` ${z}", " 两头空格 ", "\\'"] {
            let out = std::process::Command::new("/bin/sh")
                .arg("-c")
                .arg(format!("set -- --name {}; printf %s \"$2\"", shq(name)))
                .current_dir(std::env::temp_dir())
                .output()
                .unwrap();
            assert_eq!(String::from_utf8_lossy(&out.stdout), name);
        }
    }

    #[test]
    fn the_binary_carries_every_web_file() {
        // 安装脚本不再带网页端的文件：装上去的服务器给出的页面全靠编进服务端程序的那一张表（server/web.rs 的 FILES）。
        // server/web/ 里新加、删掉了文件而表没跟着改，部署出去的服务器就少一个文件（多一个编不过）
        use crate::server::web::FILES;
        let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../server/web");
        let mut have: Vec<String> =
            std::fs::read_dir(dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        have.sort();
        let mut want: Vec<String> = FILES.iter().map(|(n, _)| n.to_string()).collect();
        want.sort();
        assert_eq!(have, want, "server/web/ 里新加、删掉了文件：server/web.rs 的 FILES 跟着改");
    }

    #[test]
    fn reads_the_report() {
        let r = report("noise\nCCA-HUB mode docker\nCCA-HUB port 18445\nCCA-HUB pin sha256//abc=\nCCA-HUB state new\nCCA-HUB ok\n");
        assert_eq!(
            (r.mode.as_str(), r.port, r.pin.as_str(), r.state.as_str(), r.ok, r.web.as_str(), r.host.as_str()),
            ("docker", 18445, "sha256//abc=", "new", true, "", "")
        );
        assert_eq!(report("CCA-HUB host 2001:db8::1\nCCA-HUB ok\n").host, "2001:db8::1");
        let r = report("CCA-HUB web https://192.0.2.10:18447/\nCCA-HUB web_cert wait\nCCA-HUB ok\n");
        assert_eq!((r.web.as_str(), r.web_cert.as_str(), r.web_off.as_str()), ("https://192.0.2.10:18447/", "wait", ""));
        assert_eq!(report("CCA-HUB web_off port80\n").web_off, "port80");
        assert_eq!(report("CCA-HUB push https://192.0.2.10:18460\nCCA-HUB ok\n").push, "https://192.0.2.10:18460");
        let r = report("CCA-HUB fail port 端口 18445 被别的程序占着\n");
        assert_eq!(r.fail, Some(("port".into(), "端口 18445 被别的程序占着".into())));
        assert!(!r.ok);
        let codes = ["root", "sudo", "deps", "image", "port", "taken", "usage", "start", "host", "none", "bogus"].map(fail_code);
        assert_eq!(codes, ["root", "root", "deps", "image", "port", "taken", "usage", "start", "host", "install", "install"]);
    }

    #[test]
    fn lan_addresses() {
        for h in [
            "10.1.2.3",
            "192.168.1.20",
            "172.16.0.1",
            "172.31.255.255",
            "100.64.0.1",
            "127.0.0.1",
            "169.254.1.1",
            "::1",
            "fd00::1",
            "fe80::1",
        ] {
            assert!(lan_only(h), "{h}");
        }
        for h in ["192.0.2.10", "172.32.0.1", "100.128.0.1", "example.com", "2001:db8::1", "1.2.3"] {
            assert!(!lan_only(h), "{h}");
        }
    }

    #[test]
    fn dirs() {
        for (d, want) in [
            ("/opt/cca-hub", "/opt/cca-hub"),
            ("/opt/cca-hub/", "/opt/cca-hub"),
            ("/srv/.hub", "/srv/.hub"),
            ("/a", "/a"),
            ("/var/lib/cca-hub", "/var/lib/cca-hub"),
            ("/homework", "/homework"),
            ("/usr2/hub", "/usr2/hub"),
        ] {
            assert_eq!(dir_of(d).as_deref(), Ok(want), "{d}");
        }
        for d in ["/", "//", "/.", "/./", "/a/..", "/a/../b", "/a//b", "/a/./b", "relative", "", "/a b", "/a/b//", "/opt/x'"] {
            assert!(dir_of(d).is_err_and(|why| why.contains("下面的一个目录")), "{d}");
        }
        for d in [
            "/home/me/hub",
            "/home",
            "/root/hub",
            "/etc/cca-hub",
            "/usr/local/hub",
            "/tmp/hub",
            "/var/tmp/hub",
            "/run/hub",
            "/var/run/x",
        ] {
            assert!(dir_of(d).is_err_and(|why| why.contains("systemd 方式的服务看不到")), "{d}");
        }
        for d in ["/opt/cca-team-acme", "/opt/cca-team-acme/", "/opt/cca-team-acme/x"] {
            assert!(dir_of(d).is_err_and(|why| why.contains("共用的证书助手")), "{d}");
        }
        assert_eq!(dir_of("/opt/cca-team-acme2").as_deref(), Ok("/opt/cca-team-acme2"));
    }

    #[test]
    fn web_options() {
        let o = |a: &[&str]| {
            opts(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "/opt/cca-team-0123abcd", Job::Deploy).map(|o| o.web)
        };
        assert_eq!(o(&["root@192.0.2.10"]).ok(), Some(None), "没写：照安装脚本（上次的，第一次是开着）");
        assert_eq!(o(&["root@192.0.2.10", "--no-web"]).ok(), Some(Some(0)));
        assert_eq!(o(&["root@192.0.2.10", "--web-port", "18448"]).ok(), Some(Some(18448)));
        for bad in [
            &["root@192.0.2.10", "--web-port", "80"][..],
            &["root@192.0.2.10", "--web-port", "x"],
            &["root@192.0.2.10", "--port", "18448", "--web-port", "18448"],
            &["root@192.0.2.10", "--no-web", "--web-port", "18448"],
            &["root@192.0.2.10", "--web-port", "18448", "--no-web"],
        ] {
            assert!(o(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn push_options() {
        let o = |a: &[&str], job| opts(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "/opt/cca-team-0123abcd", job);
        let push = |a: &[&str]| o(a, Job::Deploy).map(|o| (o.push, o.no_push)).ok();
        let (url, pin) = ("https://192.0.2.10:18460", "sha256//AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=");
        assert_eq!(push(&["root@192.0.2.10"]), Some((None, false)), "没写：服务器上照上次的");
        assert_eq!(push(&["root@192.0.2.10", "--no-push"]), Some((None, true)));
        assert_eq!(push(&["root@192.0.2.10", "--push", url, "--push-pin", pin]), Some((Some((url.into(), pin.into())), false)));
        for bad in [
            &["root@192.0.2.10", "--push", url][..],
            &["root@192.0.2.10", "--push-pin", pin],
            &["root@192.0.2.10", "--push", "http://192.0.2.10", "--push-pin", pin],
            &["root@192.0.2.10", "--push", url, "--push-pin", "sha256//abc="],
            &["root@192.0.2.10", "--no-push", "--push", url, "--push-pin", pin],
        ] {
            assert!(push(bad).is_none(), "{bad:?}");
        }
        assert!(o(&["root@192.0.2.10", "--no-push"], Job::Undeploy).is_err(), "卸载不收");
    }

    #[test]
    fn ssh_options() {
        let o = |batch, askpass| Opts {
            target: "root@192.0.2.10".into(),
            ssh_port: Some("2222".into()),
            batch,
            askpass,
            ..Default::default()
        };
        let s = |o: &Opts| ssh_argv(o).join(" ");
        assert_eq!(s(&o(false, false)), "ssh -o ConnectTimeout=15 -p 2222", "终端里：ssh 自己问密码、问要不要认这台主机");
        assert_eq!(s(&o(true, false)), "ssh -o ConnectTimeout=15 -o BatchMode=yes -p 2222", "命令行里没有终端：没见过的主机不连");
        assert_eq!(
            s(&Opts { check: true, ..o(true, false) }),
            "ssh -o ConnectTimeout=15 -o BatchMode=yes -o StrictHostKeyChecking=accept-new -o LogLevel=ERROR -p 2222",
            "App 里先查登录：第一次见的主机认下"
        );
        let a = s(&o(true, true));
        assert!(!a.contains("BatchMode"), "BatchMode 连 SSH_ASKPASS 也不问");
        assert!(a.contains(
            "-o PubkeyAuthentication=no -o PreferredAuthentications=keyboard-interactive,password -o NumberOfPasswordPrompts=1"
        ));
        assert!(a.contains("StrictHostKeyChecking=accept-new"));
    }

    #[test]
    fn ssh_troubles() {
        let o = |askpass| Opts { target: "root@192.0.2.10".into(), batch: true, askpass, ..Default::default() };
        let code = |err: &str, askpass| ssh_trouble(err, &o(askpass)).0;
        let pw = "root@192.0.2.10: Permission denied (publickey,gssapi-keyex,gssapi-with-mic,password).\n";
        assert_eq!(code(pw, false), "ssh_auth");
        assert_eq!(code("root@192.0.2.10: Permission denied (publickey,keyboard-interactive).\n", false), "ssh_auth");
        assert_eq!(code("root@192.0.2.10: Permission denied (publickey).\n", false), "ssh_keyonly");
        assert_eq!(code(pw, true), "ssh_denied", "用了密码还不让进：密码不对");
        assert_eq!(code("root@192.0.2.10: Permission denied (publickey).\n", true), "ssh_keyonly", "没问密码：服务器不让用密码");
        let many = "Received disconnect from 192.0.2.10 port 22:2: Too many authentication failures\n";
        assert_eq!(code(many, false), "ssh_auth", "ssh-agent 里的密钥太多：还没轮到密码就断了，接着问密码（那时不用密钥）");
        assert_eq!(code(many, true), "ssh_denied");
        assert_eq!(code("Host key verification failed.\n", false), "ssh_hostkey");
        let (c, why) = ssh_trouble("\nssh: connect to host 192.0.2.10 port 22: Connection refused\n\n", &o(false));
        assert_eq!(
            (c, why.as_str()),
            ("ssh", "SSH 连不上 root@192.0.2.10：ssh: connect to host 192.0.2.10 port 22: Connection refused")
        );
        assert_eq!(ssh_trouble("", &o(false)), ("ssh", "SSH 连不上 root@192.0.2.10".into()));
    }

    #[test]
    fn undeploy_options() {
        let o = |a: &[&str]| opts(&a.iter().map(|s| s.to_string()).collect::<Vec<_>>(), "/opt/cca-team-0123abcd", Job::Undeploy);
        let x = o(&["root@192.0.2.10", "--ssh-port", "2222", "--batch", "--askpass", "--check"]).expect("SSH 的几项都收");
        assert_eq!(
            (x.target.as_str(), x.ssh_port.as_deref(), x.dir.as_str()),
            ("root@192.0.2.10", Some("2222"), "/opt/cca-team-0123abcd")
        );
        assert!(x.batch && x.askpass && x.check);
        assert_eq!(o(&["vps", "--dir", "/srv/team"]).map(|o| o.dir).ok().as_deref(), Some("/srv/team"));
        for only_deploy in [
            &["root@192.0.2.10", "--port", "18445"][..],
            &["root@192.0.2.10", "--host", "192.0.2.10"],
            &["root@192.0.2.10", "--web-port", "18448"],
            &["root@192.0.2.10", "--no-web"],
            &["root@192.0.2.10", "--mode", "docker"],
        ] {
            let args: Vec<String> = only_deploy.iter().map(|s| s.to_string()).collect();
            assert!(opts(&args, "/opt/cca-team-0123abcd", Job::Deploy).is_ok(), "部署收：{only_deploy:?}");
            assert!(o(only_deploy).is_err(), "卸载只收 SSH 的几项和 --dir：{only_deploy:?}");
        }
        assert!(o(&[]).is_err(), "要写服务器");
    }

    #[test]
    fn entry_options() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let dir = "/opt/cca-entry-0123abcd";
        let x = opts(
            &args(&[
                "root@192.0.2.20",
                "--ssh-port",
                "2222",
                "--port",
                "18445",
                "--host",
                "192.0.2.20",
                "--mode",
                "systemd",
                "--batch",
            ]),
            dir,
            Job::Entry,
        )
        .expect("装入口收地址、端口、怎么装");
        assert_eq!(
            (x.port, x.host.as_deref(), x.mode.as_deref(), x.dir.as_str()),
            (Some(18445), Some("192.0.2.20"), Some("systemd"), dir)
        );
        // 放进安装脚本的几项：照这个先后
        let key = "AAAAC3NzaC1lZDI1NTE5AAAAIExample";
        assert_eq!(
            entry_preamble(key, &x, "192.0.2.10:18446", None),
            "CCA_HUB_MANAGED=1\nCCA_HUB_TEAM_ROOT='AAAAC3NzaC1lZDI1NTE5AAAAIExample'\n\
             set -- --dir '/opt/cca-entry-0123abcd' --entry-to '192.0.2.10:18446' --port 18445 --host '192.0.2.20' --systemd\n"
        );
        let plain = opts(&args(&["vps"]), dir, Job::Entry).unwrap();
        assert_eq!(
            entry_preamble(key, &plain, "[2001:db8::1]:18446", Some("192.0.2.20")),
            "CCA_HUB_MANAGED=1\nCCA_HUB_TEAM_ROOT='AAAAC3NzaC1lZDI1NTE5AAAAIExample'\nCCA_HUB_HOST_HINT='192.0.2.20'\n\
             set -- --dir '/opt/cca-entry-0123abcd' --entry-to '[2001:db8::1]:18446'\n"
        );
        assert_eq!(
            entry_uninstall_preamble(key, dir),
            "CCA_HUB_MANAGED=1\nCCA_HUB_TEAM_ROOT='AAAAC3NzaC1lZDI1NTE5AAAAIExample'\n\
             set -- --uninstall --entry --dir '/opt/cca-entry-0123abcd'\n"
        );
        // 入口没有网页端、推送
        for no in [
            &["root@192.0.2.20", "--no-web"][..],
            &["root@192.0.2.20", "--web-port", "18448"],
            &["root@192.0.2.20", "--no-push"],
            &["root@192.0.2.20", "--push", "https://192.0.2.30:18460"],
        ] {
            assert!(opts(&args(no), dir, Job::Entry).is_err(), "{no:?}");
            assert!(opts(&args(no), dir, Job::EntryRemove).is_err(), "{no:?}");
        }
        // 卸掉入口只收 SSH 的几项和 --dir
        assert!(opts(&args(&["root@192.0.2.20", "--dir", "/srv/entry", "--batch"]), dir, Job::EntryRemove).is_ok());
        for no in [
            &["root@192.0.2.20", "--port", "18445"][..],
            &["root@192.0.2.20", "--host", "192.0.2.20"],
            &["vps", "--mode", "docker"],
        ] {
            assert!(opts(&args(no), dir, Job::Entry).is_ok(), "装入口收：{no:?}");
            assert!(opts(&args(no), dir, Job::EntryRemove).is_err(), "{no:?}");
        }
        // 转到哪里：主机:端口（和安装脚本的 pick_entry 一样）
        for ok in ["a.example.com:18446", "192.0.2.10:18446", "[2001:db8::1]:18446", "a:1", "a:65535"] {
            assert!(entry_to_ok(ok), "{ok}");
        }
        for bad in [
            "",
            "a.example.com",
            "a.example.com:",
            ":18446",
            "a.example.com:0",
            "a.example.com:65536",
            "2001:db8::1:18446",
            "a b:1",
            "a;b:1",
            "a'b:1",
            "-a:1",
            "a-:1",
            "https://a:1",
        ] {
            assert!(!entry_to_ok(bad), "{bad}");
        }
        // 安装脚本说的
        let r = report(
            "CCA-HUB mode systemd\nCCA-HUB port 18445\nCCA-HUB host 192.0.2.20\n\
             CCA-HUB entry_key AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=\nCCA-HUB entry_check unknown\nCCA-HUB state new\nCCA-HUB ok\n",
        );
        assert_eq!(
            (r.entry_key.len(), r.entry_check.as_str(), r.port, r.host.as_str(), r.ok),
            (44, "unknown", 18445, "192.0.2.20", true)
        );
        assert_eq!(["entry_to", "entry_old", "entry_clock"].map(fail_code), ["entry_to", "old", "clock"]);
        // 说给人听的
        let o = Opts { target: "root@192.0.2.20".into(), batch: true, job: Job::Entry, ..Default::default() };
        let (c, why) = ssh_trouble("root@192.0.2.20: Permission denied (publickey).\n", &o);
        assert_eq!(c, "ssh_keyonly");
        assert!(why.contains("在终端里运行 cca team entry Team add（在那里输私钥的密码）"), "{why}");
        let (_, why) = ssh_trouble("Host key verification failed.\n", &o);
        assert!(why.ends_with("再装入口"), "{why}");
        assert_eq!(fail_why("install", "", &Opts { job: Job::EntryRemove, ..Default::default() }), "服务器上没卸载成");
        assert_eq!(fail_why("install", "", &o), "服务器上没装成");
    }

    #[test]
    fn uninstall_script() {
        let pre = uninstall_preamble("AAAAC3NzaC1lZDI1NTE5AAAAIExample", "/opt/cca-team-0123abcd");
        assert_eq!(
            pre,
            "CCA_HUB_MANAGED=1\nCCA_HUB_TEAM_ROOT='AAAAC3NzaC1lZDI1NTE5AAAAIExample'\nset -- --uninstall --dir '/opt/cca-team-0123abcd'\n"
        );
        let s = installer(&pre, &[]);
        assert!(s.contains(&format!("\nCCA_HUB_VERSION=''\nCCA_HUB_CORES=''\n{pre}")), "前面放进的几项原样进了安装脚本");
        // 模板里自己提到这两个名字（core_put 调的、开头的说明）：看的是有没有顶格写的那几行
        assert!(!s.contains("\nhub_core_") && !s.contains("\nCCA_HUB_CORE_SHA256_"), "卸载的那一份不带服务端程序");
        assert!(s.len() < TEMPLATE.len() + 512, "只比模板多这几行");
        assert!(root_key("ssh-ed25519 AAAA+/09 cca-team").is_ok());
        for bad in ["", "ssh-ed25519", "ssh-ed25519  x", "ssh-ed25519 AAAA;rm"] {
            assert!(root_key(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn undeploy_wording() {
        let o = Opts { target: "root@192.0.2.10".into(), batch: true, job: Job::Undeploy, ..Default::default() };
        let (_, why) = ssh_trouble("Host key verification failed.\n", &o);
        assert!(why.ends_with("再卸载"), "{why}");
        let (c, why) = ssh_trouble("root@192.0.2.10: Permission denied (publickey).\n", &o);
        assert_eq!(c, "ssh_keyonly");
        assert!(why.contains("在终端里运行 cca team leave（在那里输私钥的密码）"), "{why}");
        assert_eq!(fail_why("install", "", &o), "服务器上没卸载成", "安装脚本没说原因时");
        let k = Opts {
            target: "root@192.0.2.10".into(),
            batch: true,
            job: Job::Undeploy,
            identity: Some("/Users/me/.ssh/vps/id_rsa".into()),
            ..Default::default()
        };
        let (c, why) = ssh_trouble("root@192.0.2.10: Permission denied (publickey).\n", &k);
        assert_eq!(c, "ssh_keyonly");
        assert!(
            why.contains("不认私钥 /Users/me/.ssh/vps/id_rsa") && why.contains("（/Users/me/.ssh/vps/id_rsa.pub）"),
            "写了私钥：说是哪一把：{why}"
        );
        assert_eq!(
            ssh_trouble("root@192.0.2.10: Permission denied (publickey,password).\n", &k),
            ("ssh_auth", "私钥 /Users/me/.ssh/vps/id_rsa 登录不了 root@192.0.2.10，要用密码登录".to_string())
        );
        let d = Opts { job: Job::Deploy, ..o };
        assert!(ssh_trouble("Host key verification failed.\n", &d).1.ends_with("再部署"), "部署的说法不变");
        assert_eq!(fail_why("install", "", &d), "服务器上没装成");
    }

    #[test]
    fn targets_and_urls() {
        for t in ["root@192.0.2.10", "vps", "me@host.example.com", "root@[2001:db8::1]"] {
            assert!(TARGET_RE.fullmatch(t).is_some(), "{t}");
        }
        for t in ["-oProxyCommand=x", "root@host;rm", "a b", ""] {
            assert!(TARGET_RE.fullmatch(t).is_none(), "{t}");
        }
        assert_eq!(url_parts("https://192.0.2.10:18445"), ("192.0.2.10".into(), 18445));
        assert_eq!(url_parts("https://[2001:db8::1]:20000"), ("2001:db8::1".into(), 20000));
    }
}
