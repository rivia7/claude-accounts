//! 配对：两台机器各存一把一样的密钥，之后凭它互相认、给会话的内容加密（`crypto.rs`）。
//!
//! 一台机器显示配对码（`remote-pair-show`，`cca remote pair`），另一台输入（`remote-pair-join`，`cca remote join`；
//! 配对码从 stdin 来，不进命令行）。两边各往服务器上放一份用配对码封起来的密文（自己的设备指纹、一个随机数、机器名），
//! 取到对方的那一份就算出同一把密钥，各自报一次它的编号，服务器看两边报的一样才记下这两台设备配了对。服务器见不到
//! 配对码和密钥；两边还各自核对“密文里写的指纹”和“服务器验过签名的指纹”是同一个。
//!
//! 默认是单向的：显示配对码的那台让对方看和操作自己的会话，输入的那台不让对方接入自己（`remote-allow` 改）。
//! `remote-peers` 列出来，`remote-unpair` 取消，`remote-forget` 是 `cca restore` 用的（全部取消、密钥都删掉）。

use super::crypto::{self, PairKeys};
use super::far::{self, clean};
use super::peers::{self, Incoming, Peer};
use super::relay::{self, Fault, Server};
use super::share;
use crate::cmd::arity;
use crate::cmd::hub::{HubKind, TeamTag};
use crate::cmd::secrets::keystore_name;
use crate::cmd::team::route::{host_port, ALT_MAX};
use crate::core::base::Lock;
use crate::core::team::teams;
use crate::dict;
use crate::py::io::read_stdin_line;
use crate::py::obj::{Dict, V};
use crate::py::rand::urandom;
use crate::py::time::{monotonic, strftime_local, time};
use crate::py::{die, signal, R};

/// 配对码多久过期（和服务器的 PAIR_TTL 一样）
const CODE_TTL: f64 = 600.0;

/// `--hub` 的值是哪台服务器：Team 的编号或者名字。`maintainer`（以前是维护者的那一台）3.6.0 起是用法错误
fn hub_named(want: &str) -> R<HubKind> {
    if want == "maintainer" {
        return die("没有维护者的服务器了（远程会话只经 Team 的服务器中转）：--hub 后面写 Team 的名字或者编号");
    }
    let all = teams();
    let hit: Vec<_> = all.iter().filter(|t| t.id == want || t.name == want).collect();
    match hit.as_slice() {
        [t] => match TeamTag::new(&t.id) {
            Some(tag) => Ok(HubKind::Team(tag)),
            None => die(format!("「{want}」这个 Team 的编号不对")),
        },
        [] => die(format!("这台机器不在叫「{want}」的 Team 里（cca team 看在哪些 Team 里）")),
        _ => die(format!("有好几个 Team 都叫「{want}」：写它的编号（cca team 看得到）")),
    }
}

/// 在哪台服务器上配对。说了（`--hub`）就是它；没说是这台机器的家（`relay::home_hub`：加入的第一个 Team 的）——
/// 配对记在哪台服务器上，经它看得到的就是走那台服务器的会话（哪个 Team 的账号）。没有家（不在哪个 Team 里、一台都用不了）时配不了
pub fn need_server(hub: Option<&str>) -> R<Server> {
    let kind = match hub {
        Some(want) => hub_named(want)?,
        None => match relay::home_hub() {
            Some(kind) => kind,
            None => return die(relay::no_home_why()),
        },
    };
    match relay::server_of(kind)? {
        Ok(s) => Ok(s),
        Err(why) => die(format!("远程会话要经服务器中转，现在用不了：{why}")),
    }
}

/// 参数里的 `--hub 服务器`（没有是 None），和剩下的参数
fn hub_arg(args: &[String]) -> R<(Option<String>, Vec<String>)> {
    let mut rest = Vec::new();
    let mut hub = None;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if a == "--hub" {
            match it.next() {
                Some(v) if hub.is_none() && !v.is_empty() => hub = Some(v.clone()),
                _ => return die("--hub 后面要跟一台服务器（Team 的名字或者编号），只能写一次"),
            }
        } else {
            rest.push(a.clone());
        }
    }
    Ok((hub, rest))
}

pub(super) fn ask(srv: &Server, op: &str, payload: &Dict, timeout: i64) -> R<Dict> {
    match srv.post(op, payload, timeout)? {
        Ok(j) => Ok(j),
        Err(f) => die(f.text),
    }
}

/// 对方放上来的那一份，和服务器说的：它验过签名的对方的指纹、服务器的设备清单（Team 的）里对方的名字（没有是空的）
pub(super) struct Theirs {
    pub(super) m: V,
    pub(super) fp: String,
    listed: String,
}

/// 没问成的照原因退出
fn or_die<T>(got: Result<T, Fault>) -> R<T> {
    got.or_else(|f| die(f.text))
}

/// 等对方放上来的那一份；到 until 还没等到是 None，Err：服务器说这次配对没有了、别的不用再等的。服务器一次最多等 10 秒
pub(super) fn wait_theirs(srv: &Server, rid: &str, until: f64) -> R<Result<Option<Theirs>, Fault>> {
    loop {
        let left = until - monotonic();
        if left <= 0.0 {
            return Ok(Ok(None));
        }
        let asked = monotonic();
        let mut pause = 2.0;
        match srv.post("pair_get", &dict! { "rid" => rid, "wait" => left.min(10.0) }, 15)? {
            Ok(j) => {
                if let (Some(m), Some(fp)) = (j.get("m").filter(|m| !m.is_none()), j.str("fp")) {
                    let listed = j.str("name").map(|n| n.to_string()).unwrap_or_default();
                    return Ok(Ok(Some(Theirs { m, fp: fp.to_string(), listed })));
                }
            }
            // 网络断了一下、问得太勤：歇一会儿接着等
            Err(f) if f.code == 0 && f.error == "unreachable" => {}
            Err(f) if f.code == 429 => pause = 5.0,
            Err(f) => return Ok(Err(f)),
        }
        if monotonic() - asked < pause {
            signal::sleep(pause)?; // 服务器没替我们等（等着的太多了）：自己等，别一个接一个地问
        }
    }
}

/// 把算出来的编号（pid）报给服务器，等对方也报了、对上了才算成；false：等了一分钟对方没有确认，Err：服务器说不成
pub(super) fn commit(srv: &Server, rid: &str, pid: &str) -> R<Result<bool, Fault>> {
    let mut j = match srv.post("pair_commit", &dict! { "rid" => rid, "pid" => pid }, 10)? {
        Ok(j) => j,
        Err(f) => return Ok(Err(f)),
    };
    let end = monotonic() + 60.0;
    while j.at("done").as_bool() != Some(true) {
        if monotonic() > end {
            return Ok(Ok(false));
        }
        let asked = monotonic();
        match srv.post("pair_get", &dict! { "rid" => rid, "wait" => 10, "until" => "done" }, 15)? {
            Ok(got) => j = got,
            // 网络断了一下、问得太勤：歇一会儿接着等（和等对方输入时一样）
            Err(f) if (f.code == 0 && f.error == "unreachable") || f.code == 429 => {}
            Err(f) => return Ok(Err(f)),
        }
        if j.at("done").as_bool() != Some(true) && monotonic() - asked < 2.0 {
            signal::sleep(2.0)?;
        }
    }
    Ok(Ok(true))
}

/// 两边的密文都有了：算出密钥、存好、报给服务器、等它记下，再写进配对表。shown：配对码是这台机器显示的；
/// web：这次配对是开给网页端的（输入配对码的那一头不在设备清单里时，配对表里记成网页端）
fn conclude(srv: &Server, k: &PairKeys, shown: bool, web: bool, mine: &[u8], theirs: Theirs) -> R<Peer> {
    let Theirs { m, fp: server_fp, listed } = theirs;
    let web = web && listed.is_empty();
    let Some((fp, n, name)) = crypto::pair_open(&k.keys, &k.rid, if shown { "b" } else { "a" }, &m) else {
        return die("对方放上来的内容打不开（不是用这个配对码封的）：没有配对，重新来一次");
    };
    if fp != server_fp || fp == srv.fp {
        return die("服务器说的那台设备和对方自己说的不一样：没有配对");
    }
    // 对方开的是共享链接（只给看一个会话），有人把里面的码拿来当配对码输：不配，也告诉对方不用等了
    if !shown && crypto::pair_is_share(&k.keys, &k.rid, &m) {
        let _ = srv.post("pair_close", &dict! { "rid" => k.rid.as_str() }, 5);
        return die(
            "这是共享链接里的码，不是配对码，拿出来输过就作废了：让对方再给一个链接，整个粘贴过来（cca-remote://share? 开头的）",
        );
    }
    let p =
        if shown { crypto::pair_secret(&k.kc, mine, &n, &srv.fp, &fp) } else { crypto::pair_secret(&k.kc, &n, mine, &fp, &srv.fp) };
    let pid = crypto::pid_of(&p);
    if !peers::put_secret(&pid, &p)? {
        return die(format!("配对的密钥存不进{}：没有配对", keystore_name()));
    }
    let committed = commit(srv, &k.rid, &pid);
    if !matches!(committed, Ok(Ok(true))) {
        peers::del_secret(&pid)?; // 没配成：密钥不留
        or_die(committed?)?;
        return die("对方没有确认（它那边可能取消了）：没有配对，重新来一次");
    }
    // 写进配对表。先写表、再删以前那一把：表没写成的话把新的这一把删掉，不留下表里没有的密钥，也不让表指着删掉了的
    let written = (|| -> R<(Peer, Vec<String>)> {
        let _lock = Lock::acquire()?;
        let mut all = peers::load();
        let (peer, old) = entry(&mut all, &pid, &fp, [listed, name], shown, web, srv.kind);
        peers::save(&all)?;
        Ok((peer, old))
    })();
    match written {
        Ok((peer, old)) => {
            for pid in old {
                let _ = peers::del_secret(&pid); // 以前那一把：表里已经没有它了，删不掉也只是多留一条没人用的
            }
            if peer.web {
                super::status::status_kick(); // 手机马上看得到这台机器上的账号（remote/status.rs）
            }
            Ok(peer)
        }
        Err(e) => {
            let _ = peers::del_secret(&pid);
            Err(e)
        }
    }
}

/// 配对表里换上这一次配对的那一项。返回它，和这台设备以前配过的那些配对编号（它们的密钥该删了；服务器上也是换掉）
///
/// 同一台设备在不同的服务器上各配各的（各是一项、各有一把密钥）：换掉的只是同一台服务器上的那一个
fn entry(
    all: &mut Vec<Peer>,
    pid: &str,
    fp: &str,
    names: [String; 2],
    shown: bool,
    web: bool,
    hub: HubKind,
) -> (Peer, Vec<String>) {
    // 输入配对码不改“让不让它接入”：以前让的照旧
    let same = |x: &Peer| x.fp == fp && x.hub == hub;
    let before = all.iter().find(|x| same(x)).map(|x| x.incoming);
    let old = all.iter().filter(|x| same(x) && x.pid != pid).map(|x| x.pid.clone()).collect();
    all.retain(|x| !same(x) && x.pid != pid);
    // 名字：服务器的设备清单（Team 的）里那台设备叫什么（cca team devices 里看到的也是它）；清单里没写就用对方自己说的机器名。
    // 只是给人看的：认设备靠的是上面核对过的指纹
    let name = names
        .iter()
        .map(|n| clean(n, 48).trim().to_string())
        .find(|n| !n.is_empty())
        .unwrap_or_else(|| format!("{} {}", if web { "手机" } else { "机器" }, &pid[..6]));
    let incoming = if shown { Incoming::Control } else { before.unwrap_or(Incoming::None) };
    let peer = Peer {
        pid: pid.to_string(),
        fp: fp.to_string(),
        name,
        incoming,
        shown,
        at: time(),
        web,
        hub,
        launch: false,
        manage: false,
        resume: false,
    };
    all.push(peer.clone());
    (peer, old)
}

/// `remote-pair-show [--web] [--hub 服务器]`：出一个配对码、等另一台机器输入。在哪台服务器上配见 `need_server`。
/// stdout：先是 `code 配对码`（马上写出去：调用方——bash——
/// 把它显示给用户，终端里打印、界面 App 里是一页），配好以后 `peer 对方的名字`。
/// --web：这次配对开给手机（iOS 上的 cca App；输入配对码的可以是不在设备清单里的设备）；`code` 那一行后面紧跟一行
/// `link cca-remote://pair?…`（一起写出去：画成二维码，App 扫了就配对，格式见 `app_link`）
pub fn cmd_remote_pair_show(args: &[String]) -> R<()> {
    let (hub, rest) = hub_arg(args)?;
    let web = match rest.as_slice() {
        [] => false,
        [a] if a == "--web" => true,
        _ => return die("用法：remote-pair-show [--web] [--hub 服务器]"),
    };
    let srv = need_server(hub.as_deref())?;
    let code = crypto::code_new();
    let k = crypto::pair_keys(&code);
    let open = dict! { "rid" => k.rid.as_str() };
    if web {
        open.set("guest", true);
    }
    let opened = ask(&srv, "pair_open", &open, 10)?;
    // 旧版的服务器不认 guest 这一项、照普通的配对开了：手机输入配对码会被拒，所以这里就停下
    let link = if web {
        match (opened.at("guest").as_bool(), app_link("pair", &srv, &crypto::code_text(&code))) {
            (Some(true), Some(link)) => Some(link),
            (Some(true), None) => {
                let _ = srv.post("pair_close", &dict! { "rid" => k.rid.as_str() }, 5);
                return die(format!("{}的地址、证书指纹做不成给手机扫的二维码", relay::label(srv.kind)));
            }
            _ => {
                let _ = srv.post("pair_close", &dict! { "rid" => k.rid.as_str() }, 5);
                return die(srv.no_guest());
            }
        }
    } else {
        None
    };
    let na = urandom(32);
    let m = crypto::pair_msg(&k.keys, &k.rid, "a", &srv.fp, &na, &peers::machine_name())?;
    ask(&srv, "pair_put", &dict! { "rid" => k.rid.as_str(), "m" => m }, 10)?;
    crate::out!("code {}", crypto::code_text(&code));
    if let Some(link) = &link {
        crate::out!("link {link}");
    }
    crate::py::io::flush_out();
    // 等的时候被叫停（Ctrl-C、调用方不等了：界面 App 里点了取消）要能收场，所以这几个信号不直接把进程带走
    for sig in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        signal::raise_on(sig, "Stop");
    }
    let paired = (|| -> R<Peer> {
        let Some(theirs) = or_die(wait_theirs(&srv, &k.rid, monotonic() + CODE_TTL)?)? else {
            return die("配对码过期了，没有配对：要配对的话重新运行 cca remote pair");
        };
        conclude(&srv, &k, true, web, &na, theirs)
    })();
    match paired {
        Ok(peer) => {
            crate::out!("peer {}", peer.name);
            Ok(())
        }
        Err(e) => {
            // 没配成（叫停了、过期了、出错了）：告诉服务器这次配对作废，另一台这时输入配对码马上知道，不用干等对方确认
            let _ = signal::check();
            let _ = srv.post("pair_close", &dict! { "rid" => k.rid.as_str() }, 5);
            match e {
                crate::py::Fail::Other("Stop", _) => crate::py::exit(130),
                e => Err(e),
            }
        }
    }
}

/// `remote-pair-join [--hub 服务器]`：stdin 一行是另一台机器显示的配对码。配好以后 stdout 一行：对方的名字。粘过来的是别人共享会话的链接
/// （`cca-remote://share?…`）的话打开它（share.rs 的 `open_link`，stdout 是它那一行）。
/// 没说在哪台服务器上：这台机器用得了的几台挨个试——配对码是在哪台上开的，哪台才认它（别的回“没有这个配对”，马上就回）
pub fn cmd_remote_pair_join(args: &[String]) -> R<()> {
    let (hub, rest) = hub_arg(args)?;
    arity("cmd_remote_pair_join", &rest, 0, 0)?;
    let said = read_stdin_line();
    if said.trim().starts_with("cca-remote://") {
        return share::open_link(&said);
    }
    let Some(code) = crypto::code_bytes(&said) else {
        return die("配对码不对：是 16 个字母和数字，照另一台机器上显示的输入（大小写、横线随意）");
    };
    let candidates = match hub.as_deref() {
        Some(_) => vec![need_server(hub.as_deref())?],
        None => {
            let all = relay::servers()?;
            if all.is_empty() {
                vec![need_server(None)?] // 一台都用不了：照它说原因
            } else {
                all
            }
        }
    };
    let k = crypto::pair_keys(&code);
    let nb = urandom(32);
    let mut found = None;
    let mut trouble: Option<String> = None;
    for srv in candidates {
        let m = crypto::pair_msg(&k.keys, &k.rid, "b", &srv.fp, &nb, &peers::machine_name())?;
        match srv.post("pair_put", &dict! { "rid" => k.rid.as_str(), "m" => m }, 10)? {
            Ok(_) => {
                found = Some(srv);
                break;
            }
            Err(f) if f.code == 404 && f.error == "no_pairing" => {}
            Err(f) if f.code == 400 => {
                return die("这个配对码用不了：它是这台机器自己显示的（要在另一台机器上输入），或者已经输入过一次了")
            }
            // 这一台问不了（连不上、没开中转）：别的照试，都没成再说它
            Err(f) => trouble = trouble.or(Some(f.text)),
        }
    }
    let Some(srv) = found else {
        return die(match trouble {
            Some(why) => format!("没找到这个配对码，而且有一台服务器没问到（{why}）：配对码要是在那台上开的，修好了再输一次"),
            None => "没有这个配对码：输错了，或者过期了（10 分钟内有效）".into(),
        });
    };
    let Some(theirs) = or_die(wait_theirs(&srv, &k.rid, monotonic() + 30.0)?)? else {
        return die("没等到对方那一份：显示配对码的那台机器还开着 cca remote pair 吗？");
    };
    let peer = conclude(&srv, &k, false, false, &nb, theirs)?;
    crate::out!("{}", peer.name);
    Ok(())
}

fn row(p: &Peer, note: &str) -> String {
    let kind = if p.web { "（手机）" } else { "" };
    let launch = if p.launch { "、能用模板新建会话" } else { "" };
    let manage = if p.manage { "、能在手机上管理这台机器" } else { "" };
    let resume = if p.resume { "、能续接以前的会话" } else { "" };
    // 记在哪个 Team 的服务器上（经它看得到的是这个 Team 的账号的会话）
    let via = format!("  经{}", relay::label(p.hub));
    format!(
        "{}  {}{}  对方{}{}{}{}  {} 配对{}{}",
        &p.pid[..8],
        p.name,
        kind,
        p.incoming.text(),
        launch,
        manage,
        resume,
        strftime_local("%Y-%m-%d", p.at),
        via,
        note
    )
}

/// `remote-hubs`：这台机器现在用得了的中转服务器，一行一台：`编号<TAB>给人看的名字`（编号是 Team 的编号；3.6.0 起没有
/// maintainer 那一行了），没说在哪台上配对时用的那一台（home_hub）后面再有 `<TAB>home`。bash 拿它给人看配对记在哪台服务器上。
/// `--need`：配对之前（还没问同意，bash 的 remote_need_hub）看一眼：用得了的话什么都不输出；一台都用不了时和配对一样说原因
/// （need_server：不在哪个 Team 里、Team 还没接上服务器、配置还没同步下来……；stderr，退出码 1）
pub fn cmd_remote_hubs(args: &[String]) -> R<()> {
    arity("cmd_remote_hubs", args, 0, 1)?;
    let servers = relay::servers()?;
    match args.first().map(String::as_str) {
        None => {}
        Some("--need") if servers.is_empty() => {
            need_server(None)?;
            return die("远程会话经 Team 的服务器中转，这台机器现在一台都用不了");
        }
        Some("--need") => return Ok(()),
        Some(_) => return die("用法: remote-hubs [--need]"),
    }
    let home = relay::home_hub();
    for s in servers {
        let mark = if Some(s.kind) == home { "\thome" } else { "" };
        crate::out!("{}\t{}{mark}", s.kind.team(), relay::label(s.kind));
    }
    Ok(())
}

/// 给手机扫的二维码（iPhone、Android 上的 cca App 认它）：
/// `cca-remote://pair?v=1&u=服务器的地址&p=证书公钥的指纹（0～4 个）&c=配对码&n=这台机器的名字[&t=Team 的名字][&a=入口]`，
/// 每一项都百分号转义过。配对码本来就显示在同一页上：扫二维码和照着输入是一回事（服务器见不到它：只在手机和这台机器之间）。
/// 没有 p 时（托管平台：证书是证书机构签的）App 照系统的证书机构验。a 是这台服务器的入口（team/route.rs：手机连不上服务器自己的
/// 地址时经它们走），`主机:端口` 用逗号隔开写成一项（同一项写两次的链接 App 不认），只在钉着证书的服务器上有；旧版的 App 不认
/// 这一项、照旧只连服务器自己的地址。地址、指纹不像样（要画进二维码）时是 None
///
/// what：`pair` 是配对；`share` 是把一个会话共享给打开它的那台（share.rs；旧版的 App、cca 不认它，不会当成配对）
pub(super) fn app_link(what: &str, srv: &Server, code: &str) -> Option<String> {
    let cfg = srv.cfg();
    let pins: Vec<String> = cfg.list("pins").map(|p| p.items().iter().map(|x| x.py_str()).collect()).unwrap_or_default();
    let alt: Vec<String> = cfg.list("alt").map(|l| l.items().iter().map(|x| x.py_str()).collect()).unwrap_or_default();
    link_of(what, &cfg.at("url").py_str(), &pins, &alt, code, &peers::machine_name(), &relay::team_name(srv.kind))
}

/// 链接里的入口最多写这么长（转义以前）：二维码太密了不好扫，App 认的链接也有上限（2048 个字符）。放不下的不写——手机配好以后
/// 电脑放上来的 Team 状态里还有整份
const LINK_ALT: usize = 400;

/// `app_link` 的那一行：地址、指纹、入口（`https://主机:端口`，样子不对的、和服务器自己的地址一样的、重复的不写）、配对码、
/// 这台机器的名字、Team 的名字
fn link_of(what: &str, url: &str, pins: &[String], alt: &[String], code: &str, machine: &str, team: &str) -> Option<String> {
    let url = url.trim_end_matches('/');
    if !web_url_ok(&format!("{url}/")) || url.starts_with("http://") {
        return None;
    }
    if pins.len() > 4 || !pins.iter().all(|p| pin_ok(p)) {
        return None;
    }
    let mut q = format!("v=1&u={}", pct(url));
    for p in pins {
        q += &format!("&p={}", pct(p));
    }
    q += &format!("&c={}&n={}", code.replace('-', ""), pct(&clean(machine, 48)));
    // Team 的名字（App 里给这台电脑标上是哪个 Team 的）
    q += &format!("&t={}", pct(&clean(team, 64)));
    let mut entries: Vec<String> = Vec::new();
    for u in alt.iter().filter(|u| !pins.is_empty() && u.as_str() != url) {
        let Some((host, port)) = host_port(u) else { continue };
        let e = if host.contains(':') { format!("[{host}]:{port}") } else { format!("{host}:{port}") };
        let room = entries.iter().map(|x| x.len() + 1).sum::<usize>() + e.len() <= LINK_ALT;
        if entries.len() < ALT_MAX && room && !entries.contains(&e) {
            entries.push(e);
        }
    }
    if !entries.is_empty() {
        q += &format!("&a={}", pct(&entries.join(",")));
    }
    Some(format!("cca-remote://{what}?{q}"))
}

/// 共享链接里写着的（`link_read`）
#[derive(Debug, PartialEq)]
pub(super) struct Invite {
    pub(super) url: String,
    pub(super) pins: Vec<String>,
    /// 入口：`https://主机:端口`
    pub(super) alt: Vec<String>,
    pub(super) code: [u8; crypto::CODE_LEN],
    pub(super) machine: String,
    pub(super) team: String,
}

/// 读一个共享链接（`cca-remote://share?…`，`link_of` 写的那种，规矩和手机上的 cca App 一样）：地址、指纹、入口、配对码都要像样，
/// 除了 p 每一项只能写一次；不认识的项不管，v 不是 1 的不认
pub(super) fn link_read(text: &str) -> Option<Invite> {
    let q = text.trim().strip_prefix("cca-remote://share?").filter(|_| text.len() <= 2048)?;
    let mut one: std::collections::HashMap<&str, String> = std::collections::HashMap::new();
    let mut pins = Vec::new();
    for item in q.split('&') {
        let (k, v) = item.split_once('=')?;
        let v = unpct(v)?;
        if k == "p" {
            pins.push(v);
        } else if one.insert(k, v).is_some() {
            return None;
        }
    }
    let mut take = |k: &str| one.remove(k);
    if take("v")? != "1" || pins.len() > 4 || !pins.iter().all(|p| pin_ok(p)) {
        return None;
    }
    let url = take("u").filter(|u| u.starts_with("https://") && web_url_ok(&format!("{u}/")))?;
    let mut alt = Vec::new();
    for e in take("a").iter().flat_map(|a| a.split(',')).filter(|_| !pins.is_empty()) {
        let e = format!("https://{e}");
        host_port(&e)?;
        alt.push(e);
    }
    alt.truncate(ALT_MAX);
    let name = |v: Option<String>, max: usize| clean(&v.unwrap_or_default(), max).trim().to_string();
    let code = crypto::code_bytes(&take("c")?)?;
    Some(Invite {
        url: crate::cmd::hub::with_https_port(&url),
        pins,
        alt,
        code,
        machine: name(take("n"), 48),
        team: name(take("t"), 64),
    })
}

/// `pct` 反过来；不是 UTF-8、% 后面不是两个十六进制字符是 None
fn unpct(s: &str) -> Option<String> {
    let (b, mut out) = (s.as_bytes(), Vec::new());
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' {
            let hex = b.get(i + 1..i + 3).filter(|h| h.iter().all(u8::is_ascii_hexdigit))?;
            out.push(u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok()?);
            i += 3;
        } else {
            out.push(b[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

/// curl 的 `--pinnedpubkey` 那种写法：`sha256//` 加 44 个字符的 base64（32 个字节）
fn pin_ok(p: &str) -> bool {
    p.strip_prefix("sha256//").is_some_and(|b| {
        b.len() == 44 && b.ends_with('=') && b[..43].bytes().all(|c| c.is_ascii_alphanumeric() || c == b'+' || c == b'/')
    })
}

/// 网址里的一项：字母、数字和 `-._~` 原样，别的（UTF-8 的每个字节）写成 %XX
fn pct(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// 服务器的地址：要画进二维码，所以只认 `https://主机[:端口]/` 这一种样子（本机试的时候是
/// `http://localhost[:端口]/`、`http://127.0.0.1[:端口]/`——主机要整个相等，`localhost.别的域名` 不算）
fn web_url_ok(u: &str) -> bool {
    let (local, rest) = match (u.strip_prefix("https://"), u.strip_prefix("http://")) {
        (Some(r), _) => (false, r),
        (None, Some(r)) => (true, r),
        _ => return false,
    };
    let Some(hostport) = rest.strip_suffix('/') else { return false };
    let (host, port) = match hostport.split_once(':') {
        Some((h, p)) => (h, Some(p)),
        None => (hostport, None),
    };
    let port_ok = port.is_none_or(|p| !p.is_empty() && p.len() <= 5 && p.bytes().all(|b| b.is_ascii_digit()));
    let host_ok = !host.is_empty()
        && host.len() <= 200
        && host.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'-'))
        && (!local || host == "localhost" || host == "127.0.0.1");
    host_ok && port_ok
}

/// `remote-peers [--check]`：一行一台配对过的机器；一台都没有时什么都不打印。--check：问一下服务器，对方取消了的标出来
pub fn cmd_remote_peers(args: &[String]) -> R<()> {
    let check = match args {
        [] => false,
        [a] if a == "--check" => true,
        _ => return die("用法：remote-peers [--check]"),
    };
    let all = peers::load();
    let mut gone = std::collections::HashSet::new();
    if check && !all.is_empty() {
        // 配对记在哪台服务器上就问哪台；没问到的那一台上的配对，这次不知道对方取消了没有
        let seen = far::fetch_all(&all, false, 8)?;
        gone = all.iter().filter(|p| seen.asked.contains(&p.pid) && !seen.known.contains(&p.pid)).map(|p| p.pid.clone()).collect();
        for (_, why, asked) in &seen.errors {
            match asked {
                Some(_) => crate::err!("没问到服务器，对方那边取消了没有不知道：{why}"),
                None => crate::err!("{why}"),
            }
        }
    }
    for p in &all {
        crate::out!("{}", row(p, if gone.contains(&p.pid) { "（对方已经取消了配对：cca remote unpair 把它删掉）" } else { "" }));
    }
    Ok(())
}

fn pick<'a>(all: &'a [Peer], who: &str) -> R<&'a Peer> {
    match peers::find(all, who) {
        Ok(p) => Ok(p),
        Err(why) => die(why),
    }
}

const ALLOW_USAGE: &str =
    "用法：remote-allow 名字 control|view|none | remote-allow 名字 launch|manage|resume on|off | remote-allow --show 名字";

/// `remote-allow 名字 control|view|none`：对方能对这台机器的会话做什么。开着的会话几秒钟内照新的来
/// （不让了的、改成只看的，正接着的那一处会被断开；不再是看和操作都让的，下面三样也一起关上）。stdout 一行：对方的名字。
/// `remote-allow 名字 launch on|off`：能不能用这台机器上的模板新建会话（launch.rs）：只给看和操作都让的，手机、配对过的电脑都行（同意 bash 问过）。
/// `remote-allow 名字 manage on|off`：能不能在手机上管理这台机器（ops.rs）：只给看和操作都让的手机（同意 bash 问过）。
/// `remote-allow 名字 resume on|off`：能不能在手机上续接这台机器上以前的会话（launch.rs）：同上。
/// `remote-allow --show 名字`：只是找出是哪一个（bash 照它问同意）：一行 `配对编号<TAB>名字<TAB>手机 1|0<TAB>control|view|none<TAB>远程启动 1|0<TAB>在哪个 Team 的服务器上配的（Team 的编号）<TAB>远程管理 1|0<TAB>续接会话 1|0`
pub fn cmd_remote_allow(args: &[String]) -> R<()> {
    arity("cmd_remote_allow", args, 2, 3)?;
    if args[0] == "--show" {
        if args.len() != 2 {
            return die(ALLOW_USAGE);
        }
        let all = peers::load();
        let p = pick(&all, &args[1])?;
        let (web, launch, manage, resume) = (u8::from(p.web), u8::from(p.launch), u8::from(p.manage), u8::from(p.resume));
        crate::out!("{}\t{}\t{web}\t{}\t{launch}\t{}\t{manage}\t{resume}", p.pid, p.name, p.incoming.word(), p.hub.team());
        return Ok(());
    }
    let _lock = Lock::acquire()?;
    let mut all = peers::load();
    let pid = pick(&all, &args[0])?.pid.clone();
    let p = all.iter_mut().find(|p| p.pid == pid).expect("刚找到的");
    match (args[1].as_str(), args.get(2).map(String::as_str)) {
        ("launch", Some(word @ ("on" | "off"))) => {
            let on = word == "on";
            if on && p.incoming != Incoming::Control {
                return die(format!("「{}」现在{}：先让它能看和操作（cca remote allow 名字 control）", p.name, p.incoming.text()));
            }
            p.launch = on;
        }
        (what @ ("manage" | "resume"), Some(word @ ("on" | "off"))) => {
            let on = word == "on";
            if on && !p.web {
                let only = match what {
                    "manage" => "远程管理只给手机上的 cca App（电脑上的 cca App 只管它自己那一台）",
                    _ => "续接会话只给手机上的 cca App（以前的会话只列给手机看）",
                };
                return die(format!("「{}」不是手机：{only}", p.name));
            }
            if on && p.incoming != Incoming::Control {
                return die(format!("「{}」现在{}：先让它能看和操作（cca remote allow 名字 control）", p.name, p.incoming.text()));
            }
            *(if what == "manage" { &mut p.manage } else { &mut p.resume }) = on;
        }
        (word, None) => {
            let Some(incoming) = Incoming::parse(word) else { return die(ALLOW_USAGE) };
            p.incoming = incoming;
            if incoming != Incoming::Control {
                p.launch = false;
                p.manage = false;
                p.resume = false;
            }
        }
        _ => return die(ALLOW_USAGE),
    }
    crate::out!("{}", p.name);
    let web = p.web;
    peers::save(&all)?;
    if web {
        super::status::status_kick(); // 手机上的账号页照新的来：不让接入了就盖掉服务器上的那一份（remote/status.rs）
    }
    Ok(())
}

/// 从这台机器上删掉一个配对（密钥也删），再告诉服务器。服务器没告诉成也算取消了：这边没有密钥，对方已经接不进来
fn drop_peer(pid: &str) -> R<Option<String>> {
    let hub;
    {
        let _lock = Lock::acquire()?;
        let mut all = peers::load();
        hub = all.iter().find(|p| p.pid == pid).map(|p| p.hub);
        all.retain(|p| p.pid != pid);
        peers::save(&all)?;
        peers::del_secret(pid)?;
    }
    // 告诉记着这个配对的那台服务器（刚才找到的配对，这期间被别的 cca 删掉了的话不用再说）
    let Some(hub) = hub else { return Ok(None) };
    let srv = match relay::server_of(hub)? {
        Ok(srv) => srv,
        Err(why) => return Ok(Some(why)),
    };
    for attempt in 0..3 {
        match srv.post("pair_drop", &dict! { "pid" => pid }, 6)? {
            Ok(_) => break,
            // 问得太勤被挡了：歇一下再说一次（这一句没说到的话，对方那边一直列着这台机器）
            Err(f) if f.code == 429 && attempt < 2 => signal::sleep(2.0)?,
            Err(f) => return Ok(Some(f.text)),
        }
    }
    Ok(None)
}

/// `remote-unpair 名字`：取消一个配对。stdout 第一行是对方的名字；这台机器上取消了、服务器上的记录却没删掉时，第二行说明
pub fn cmd_remote_unpair(args: &[String]) -> R<()> {
    arity("cmd_remote_unpair", args, 1, 1)?;
    let all = peers::load();
    let p = pick(&all, &args[0])?;
    let why = drop_peer(&p.pid)?;
    crate::out!("{}", p.name);
    if let Some(why) = why {
        crate::out!("这台机器上已经取消了；服务器上的记录没删掉（{why}），对方那边还列着这台机器，但接不进来了");
    }
    Ok(())
}

/// `remote-forget`：`cca restore` 用。所有配对、会话的共享都取消，密钥都删掉；什么都不说
pub fn cmd_remote_forget(args: &[String]) -> R<()> {
    arity("cmd_remote_forget", args, 0, 0)?;
    share::forget_all()?;
    for p in peers::load() {
        drop_peer(&p.pid)?;
    }
    // 以前在维护者那一台上配的（load 不认了，那台服务器也没了）：写回配对表时只删这台机器上的密钥（peers::save）
    if peers::has_old() {
        let _lock = Lock::acquire()?;
        peers::save(&peers::load())?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn link_parts() {
        assert_eq!(pct("https://192.0.2.10:18443"), "https%3A%2F%2F192.0.2.10%3A18443");
        assert_eq!(pct("我的 Mac"), "%E6%88%91%E7%9A%84%20Mac");
        assert_eq!(pct("a-b._~"), "a-b._~");
        assert!(pin_ok("sha256//47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU="));
        for bad in [
            "",
            "sha256//",
            "sha256//47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU",
            "sha1//47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=",
            "sha256//47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSu&U=",
        ] {
            assert!(!pin_ok(bad), "{bad:?}");
        }
    }

    /// 共享的链接写了读得回来；是配对的、少了哪样、写了两次的、样子不对的都不认
    #[test]
    fn share_links_round_trip() {
        let pin = "sha256//47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=".to_string();
        let (url, code) = ("https://team.example.com:18443", "ABCD-EFGH-JKMN-PQRS");
        let pins = vec![pin.clone()];
        let alt = vec!["https://entry.example.com:443".to_string()];
        let text = link_of("share", url, &pins, &alt, code, "我的 Mac", "书房组").unwrap();
        let got = link_read(&format!(" {text}\n")).expect("读得回来");
        assert_eq!((got.url.as_str(), &got.pins, &got.alt), (url, &pins, &alt));
        assert_eq!((crypto::code_text(&got.code).as_str(), got.machine.as_str(), got.team.as_str()), (code, "我的 Mac", "书房组"));
        assert!(link_read(&link_of("pair", url, &pins, &alt, code, "x", "y").unwrap()).is_none(), "配对的二维码不是共享的链接");
        for (from, to) in [
            ("v=1", "v=2"),
            ("v=1&", ""),
            ("https%3A", "http%3A"),
            ("&c=ABCDEFGHJKMNPQRS", ""),
            ("&c=", "&c=ABCD&c="),
            ("sha256", "sha1"),
            ("%2F", "%2"),
            ("%2F", "%zz"),
            ("entry.example.com%3A443", "entry.example.com"),
        ] {
            let bad = text.replacen(from, to, 1);
            assert_ne!(bad, text, "{from}");
            assert!(link_read(&bad).is_none(), "{from} → {to}：{bad}");
        }
        assert!(link_read(&format!("{text}&x=1")).is_some(), "以后加的项不管");
        assert!(link_read(&format!("{text}&x={}", "a".repeat(3000))).is_none(), "太长的不看");
        assert_eq!(unpct("a%20b%E6%88%91").as_deref(), Some("a b我"));
        assert_eq!((unpct("%"), unpct("%4"), unpct("%FF"), unpct("%+1")), (None, None, None, None));
    }

    /// 给手机的链接：没有入口的和以前一个样；有入口的多一项 a（主机:端口，逗号隔开，一项）
    #[test]
    fn the_link_for_phones() {
        let pin = "sha256//47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=".to_string();
        let url = "https://team.example.com:18443";
        let head = "cca-remote://pair?v=1&u=https%3A%2F%2Fteam.example.com%3A18443&p=sha256%2F%2F47DEQpj8HBSa%2B%2FTImW%2B5JCeuQeRkm5NMpJWZG3hSuFU%3D\
                    &c=ABCDEFGHJKMNPQRS&n=studio&t=%E4%B9%A6%E6%88%BF%E7%BB%84";
        let link = |pins: &[String], alt: &[&str]| {
            let alt: Vec<String> = alt.iter().map(|a| a.to_string()).collect();
            link_of("pair", &format!("{url}/"), pins, &alt, "ABCD-EFGH-JKMN-PQRS", "studio", "书房组")
        };
        assert_eq!(link(std::slice::from_ref(&pin), &[]).as_deref(), Some(head));
        let alt = [
            "https://entry.example.com:18445",
            "https://[2001:db8::1]:443",
            url,
            "http://x.example.com:1",
            "https://entry.example.com:18445",
        ];
        assert_eq!(
            link(std::slice::from_ref(&pin), &alt),
            Some(format!("{head}&a=entry.example.com%3A18445%2C%5B2001%3Adb8%3A%3A1%5D%3A443")),
            "样子不对的、服务器自己的地址、重复的不写"
        );
        // 照证书机构验的服务器（没有指纹）没有入口
        let ca = link(&[], &alt).unwrap();
        assert!(!ca.contains("&a=") && !ca.contains("&p="), "{ca}");
        // 最多 ALT_MAX 个；太长的放不下就不写（二维码太密不好扫）
        let many: Vec<String> = (0..12).map(|i| format!("https://192.0.2.{i}:18445")).collect();
        let many: Vec<&str> = many.iter().map(|s| s.as_str()).collect();
        let got = link(std::slice::from_ref(&pin), &many).unwrap();
        assert_eq!(got.matches("%3A18445").count(), ALT_MAX, "{got}");
        let long: Vec<String> = (0..8).map(|i| format!("https://{}{i}.example.com:18445", "e".repeat(60))).collect();
        let long: Vec<&str> = long.iter().map(|s| s.as_str()).collect();
        let got = link(std::slice::from_ref(&pin), &long).unwrap();
        let a = got.split("&a=").nth(1).unwrap();
        assert_eq!(a.matches("%2C").count() + 1, 5, "{a}");
        assert!(got.len() < 2048, "{}", got.len());
        assert!(
            link(&[pin.clone(), "sha256//x".into()], &[]).is_none()
                && link_of("pair", "http://team.example.com/", &[], &[], "A", "m", "t").is_none()
        );
    }

    #[test]
    fn web_urls() {
        for ok in [
            "https://relay.example.com/",
            "https://relay.example.com:18445/",
            "https://192.0.2.10:8443/",
            "http://localhost:8080/",
            "http://127.0.0.1:8080/",
            "http://localhost/",
        ] {
            assert!(web_url_ok(ok), "{ok}");
        }
        // 没有结尾的斜杠、带路径 / 账号 / 空白 / 控制字符的、不是本机的明文地址、别的协议：都不认（要显示出来、画成二维码）
        for bad in [
            "",
            "https://",
            "https:///",
            "https://relay.example.com",
            "https://relay.example.com/x",
            "https://relay.example.com/?a=1",
            "https://user@relay.example.com/",
            "https://relay.example.com:/",
            "https://relay.example.com:123456/",
            "https://relay.example.com:80a/",
            "https://relay.example.com:1:2/",
            "https://relay example.com/",
            "https://relay.example.com/\nq=x",
            "https://relay.example.com\u{1b}[31m/",
            "http://relay.example.com/",
            "http://localhost.evil.example/",
            "http://127.0.0.1.evil.example/",
            "http://localhostx/",
            "javascript:alert(1)/",
            "ftp://relay.example.com/",
        ] {
            assert!(!web_url_ok(bad), "{bad:?}");
        }
    }
}
