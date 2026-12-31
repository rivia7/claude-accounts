//! 远程启动（docs/dev/launch.md）：配对过的手机照这台机器上的模板新建会话、接进去；配对过的电脑也行（`remote-launch`，Mac 上的
//! cca App 用它的 `--json`：a_machine_launches_a_session）。
//!
//! 真的服务器（一个 Team 的同步服务器，开着中转）、真的辅助程序：这台机器（box）上跑 `remote-launcher serve`（LaunchAgent、
//! crontab 起的就是它），手机那一头是 kit::spec 照文档独立实现的那一份（SpecPeer）。手机配对本身（网页端、App 的访客）在
//! web_relay.rs、ios_kit.rs 里测：这里的“手机”是一台照文档说话的设备，box 的配对表里那一行标成手机（web）——启动器只照配对表认手机。
//! 启动器起的会话里的“cca”是假客户端（启动器的 CCA_SELF 指着它）：它一启动报一行 `<ready 行 列 … args=[…]>`，看得到起它的参数；
//! 环境、当前目录让它 `run` 一下 env、pwd 看。

use kit::check::{assert_has, first_cols};
use kit::fleet::{self, CliSession, Device, Team};
use kit::fsx::{self, wait_for};
use kit::harness::{Ctx, Module};
use kit::json::Value;
use kit::proc::Cmd;
use kit::relay::{
    self, cols, frame, has, parsed, secs, Base, Old, Popen, Reader, SpecPeer, DETACH, END, EXIT, HELLO, INPUT, LAUNCH, MANAGE,
    OUTPUT, TOPIC,
};
use kit::sandbox::ident;
use kit::{case, crypto, list, obj};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::time::Duration;

pub const MODULE: Module = Module {
    name: "remote_launch",
    src: include_str!("remote_launch.rs"),
    default: true,
    tests: &[
        case!(a_phone_launches_a_session),
        case!(a_phone_picks_a_project),
        case!(what_the_launcher_refuses),
        case!(joining_too_often),
        case!(what_changed_on_the_host),
        case!(the_launcher_keeps_up_with_the_teams),
        case!(an_agy_template_takes_the_line_as_an_option),
        case!(a_fast_template_names_an_opus_that_has_it),
        case!(a_swarm_template_launches_a_lead),
        case!(a_session_opens_with_review),
        case!(a_phone_resumes_a_session),
        case!(a_machine_launches_a_session),
        case!(a_machine_picks_a_project),
        case!(a_risky_launch_asks_first),
        case!(a_risky_resume_asks_first),
        case!(a_quick_yes_waits_for_the_launcher),
        case!(a_phone_manages_the_host),
        case!(session_limits_refuse_account_busy_and_rate),
    ],
};

/// a 显示配对码、b 照文档输入：配上的一台电脑，那一头照文档说话
fn computer<'a>(fx: &'a Base, a: &Device, b: &'a Device) -> SpecPeer<'a> {
    let mut peer = SpecPeer::new(fx, b);
    let mut p = Popen::spawn(&mut relay::helper_cmd(a, &["remote-pair-show"]));
    let line = p.out_line();
    peer.join(line.split_whitespace().nth(1).expect("配对码"));
    let (rc, out, said) = p.communicate(secs(60));
    assert_eq!((rc, out), (0, format!("peer {}\n", b.name)), "{said}");
    peer
}

/// 同 [`computer`]，配好以后 a 的配对表里把这一行标成手机（真的手机经 remote pair --web 配上就是这样）
fn phone<'a>(fx: &'a Base, a: &Device, b: &'a Device) -> SpecPeer<'a> {
    let peer = computer(fx, a, b);
    let f = a.cca.join("remote").join("peers.json");
    let mut j = fsx::read_json(&f);
    let row = j.as_obj_mut().and_then(|o| o.get_mut("peers")).and_then(|p| p.as_obj_mut()).and_then(|p| p.get_mut(&peer.pid));
    row.and_then(|r| r.as_obj_mut()).expect("配对表里有这一行").insert("web", true);
    fsx::write_json(&f, &j);
    peer
}

/// a 上加一个 Claude Code 的模板（在 dir 里，带着 args；账号不在模板里：起的时候挑；归属的 Team 没说：加入的第一个）。返回 (编号, 摘要)
fn template(a: &Device, name: &str, dir: &str, args: &[&str]) -> (String, String) {
    template_in(a, name, dir, args, None)
}

/// 同 [`template`]，带着 3.7.12～3.9.0 的 App 给的 `--team`（模板归属的 Team）：现在模板不分 Team，认得、不理
fn template_in(a: &Device, name: &str, dir: &str, args: &[&str], team: Option<&str>) -> (String, String) {
    template_add(a, "claude", name, dir, args, team, &[])
}

/// 同 [`template`]，是 tool（claude、codex、agy）的模板
fn template_for(a: &Device, tool: &str, name: &str, dir: &str, args: &[&str]) -> (String, String) {
    template_add(a, tool, name, dir, args, None, &[])
}

/// 同 [`template_for`]，另外设了模型、思考强度、快速模式（knobs：`--effort low` 这样的，放在 `--` 前面；docs/dev/launch.md「模型、思考强度、快速模式」）
fn template_knobs(a: &Device, tool: &str, name: &str, dir: &str, knobs: &[&str], args: &[&str]) -> (String, String) {
    template_add(a, tool, name, dir, args, None, knobs)
}

fn template_add(
    a: &Device,
    tool: &str,
    name: &str,
    dir: &str,
    args: &[&str],
    team: Option<&str>,
    knobs: &[&str],
) -> (String, String) {
    let mut argv = vec!["remote-template", "add", name, tool, dir];
    if let Some(t) = team {
        argv.extend(["--team", t]);
    }
    argv.extend(knobs);
    argv.push("--");
    argv.extend(args);
    let out = a.ok(&argv);
    let f: Vec<&str> = out.trim_end_matches('\n').split('\t').collect();
    assert!(f.len() == 2 && f[1] == name, "编号<TAB>名字：{out:?}");
    let id = f[0];
    let doc = parsed(&a.ok(&["remote-template", "list", "--json"]));
    let row = doc["templates"].list().iter().find(|t| t["id"].str() == id).expect("列出来了").clone();
    (id.to_string(), row["digest"].str().to_string())
}

/// a 上起启动器（前台的 serve）：它起的会话里的 cca 换成假客户端；环境里多一个不该带进会话的变量。同一台手机两次接进来只要隔
/// 一小会儿（[`relay::join_gap`]），照真的 3 秒测的是 [`joining_too_often`]
fn launcher(a: &Device) -> Popen {
    let mut cmd = relay::helper_cmd(a, &["remote-launcher", "serve"]);
    cmd.env("CCA_SELF", relay::client(a)).env("CCA_TEST_CANARY", "do-not-pass");
    Popen::spawn(relay::quick_joins(&mut cmd))
}

/// LAUNCH 的内容：200 列（假客户端报到的那一行比 100 列长：接入时它已经说完了的话，宿主回放的是画好的屏幕，100 列会折行）。
/// 不说用哪个账号（旧版的 App）：能挑的只有一个时启动器就用它
fn ask(id: &str, digest: &str, line: Option<&str>) -> Value {
    let mut v = obj! { "v" => 1, "t" => id, "h" => digest, "c" => 200, "r" => 30 };
    if let Some(l) = line {
        v.as_obj_mut().expect("对象").insert("l", l);
    }
    v
}

/// 同 [`ask`]，挑了账号 account（说明里 accounts 的编号）
fn ask_as(id: &str, digest: &str, line: Option<&str>, account: &str) -> Value {
    let mut v = ask(id, digest, line);
    v.as_obj_mut().expect("对象").insert("a", account);
    v
}

/// 说明里能挑的账号：名字 → 编号（编号按配对算的：每台手机看到的不一样）
fn account_ids(doc: &Value) -> Vec<(String, String)> {
    doc["accounts"].list().iter().map(|a| (a["n"].str().to_string(), a["i"].str().to_string())).collect()
}

/// 说明里叫 name 的那个账号的编号
fn account_id(doc: &Value, name: &str) -> String {
    account_ids(doc).into_iter().find(|(n, _)| n == name).unwrap_or_else(|| panic!("说明里没有 {name}：{doc}")).1
}

/// 没起成：(code, 说明里有字)
fn refused(got: &Value) -> (String, bool) {
    assert_eq!((got["v"].i64(), got["ok"].as_bool()), (1, Some(false)), "{got}");
    (got["code"].str().to_string(), !got["text"].str().is_empty())
}

fn log_of(a: &Device) -> String {
    fsx::try_read_text(a.cca.join("remote").join("launch.log")).unwrap_or_default()
}

fn a_phone_launches_a_session(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("phone"));
    fx.machines(&[&a, &b]);
    let peer = phone(&fx, &a, &b);
    let pid = peer.pid.clone();
    let work = relay::work(&a);
    let (id, digest) = template(&a, "修 bug", work.to_str().expect("UTF-8"), &["--model", "opus"]);

    // 只有一台只能看的手机：启动器没有要接着的，什么都不做就退出（退出码 0：launchd 不再起它）
    a.ok(&["remote-allow", &pid, "view"]);
    assert_eq!(a.run(&["remote-launcher", "wanted"]).code, 1);
    assert_eq!(launcher(&a).wait(secs(15)), 0);
    // 打开：只有能操作的（手机、电脑都行：电脑的见 a_machine_launches_a_session）。能操作的手机没打开时启动器也接着它（续接以前的会话）
    let r = a.run(&["remote-allow", &pid, "launch", "on"]);
    assert!(r.code != 0 && r.err.contains("先让它能看和操作"), "{r:?}");
    a.ok(&["remote-allow", &pid, "control"]);
    assert_eq!(a.run(&["remote-launcher", "wanted"]).code, 0);
    assert_eq!(a.run(&["remote-launcher", "wanted", "launch"]).code, 1);
    assert_eq!(a.ok(&["remote-allow", &pid, "launch", "on"]), "phone\n");
    assert_eq!(a.run(&["remote-launcher", "wanted", "launch"]).code, 0);
    // 几栏：配对编号、名字、是不是手机、能做什么、远程启动、在哪个 Team 的服务器上配的（bash 打开远程启动前照它数这台手机能用几个模板）、远程管理
    let show = a.ok(&["remote-allow", "--show", "phone"]);
    assert_eq!(first_cols(&show, 7), [pid.as_str(), "phone", "1", "control", "1", fx.team.id.as_str(), "0"]);

    let mut l = launcher(&a);
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher());
    // 说明：机器的名字、模板（编号、摘要、名字、工具、~ 开头的文件夹、参数、能带开场白；能挑的只有 alice：给旧版的 App 看的账号就是它）、
    // 能挑的账号（3.7.10 起：模板用到的工具的、会话走这台服务器的；编号按配对算的，带账号摘要）；账号的邮箱不给
    assert_eq!((doc["v"].i64(), doc["machine"].str() != "", doc["more"].i64()), (1, true, 0));
    assert_eq!(doc["t"].list().len(), 1, "{doc}");
    let row = &doc["t"].list()[0];
    assert_eq!(
        cols(row, &["i", "h", "n", "k", "a", "d", "x", "l"]),
        list![id.as_str(), digest.as_str(), "修 bug", "claude", "alice", "~/work", "--model opus", true]
    );
    assert_eq!(row["aid"].str().len(), 32, "Team 给的账号带账号摘要：{row}");
    let accts = doc["accounts"].list();
    assert_eq!(accts.len(), 1, "{doc}");
    assert_eq!(cols(&accts[0], &["k", "n", "aid"]), list!["claude", "alice", row["aid"].str()]);
    let alice = accts[0]["i"].str().to_string();
    assert!(alice.len() == 16 && alice.bytes().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{alice}");
    assert!(!doc.compact().contains("example.com"));
    assert!(peer.sessions().is_empty(), "启动器不算会话");
    // 第二个启动器起不来（锁着）：说一句；--if-down（crontab 每 10 分钟那一下）什么都不说
    let r = a.run(&["remote-launcher", "serve"]);
    assert!(r.code == 0 && r.err.contains("已经在运行"), "{r:?}");
    assert_eq!(a.run(&["remote-launcher", "serve", "--if-down"]).err, "");
    let list_doc = parsed(&a.ok(&["remote-list", "--local", "--json"]));
    assert_has(&list_doc["launcher"], obj! { "running" => true, "templates" => 1, "peers" => 1 }, "启动器在跑");
    assert_eq!(list_doc["peers"].list()[0]["launch"], Value::Bool(true));

    // 起一个：挑 alice、带开场白。回的是新会话的编号；它在列表里，接得上
    let got = peer.launch(&lsid, &ask_as(&id, &digest, Some("你好 world"), &alice));
    assert_eq!((got["v"].i64(), got["ok"].as_bool()), (1, Some(true)), "{got}");
    let sid = got["sid"].str().to_string();
    assert!(sid.len() == 32 && sid.bytes().all(|c| c.is_ascii_hexdigit()), "{sid}");
    let found = wait_for("新会话", secs(30), || peer.sessions().into_iter().find(|s| s["sid"].str() == sid));
    assert_eq!(cols(&found, &["tool", "name", "cwd", "access"]), list!["claude", "alice", "~/work", "control"]);
    assert_eq!(found["end"], Value::Bool(true), "远程启动的会话：能操作的手机结束得了");
    let (s, ch) = peer.attach(&sid);
    let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 200, 0, 30]));
    // 客户端（cca）收到的：账号、--、模板的参数、--、开场白；窗口是手机说的大小；没有终端也是会话的头、有控制终端（伪终端）
    let want =
        format!("200 leader=True ctty=True tty=True args=['@{}', '--', '--model', 'opus', '--', '你好 world']>", Device::KEY);
    r.until(|out| has(out, &want));
    // （刚起的客户端可能赶上接入时让它重画的那一下：报到时少一行，接着回到 30 行）
    r.until(|out| has(out, "<ready 30 200 ") || has(out, "<size 30 200>"));
    // 环境只带白名单里的，加上 CCA_REMOTE、CCA_REMOTE_HOSTED（bash 的 cca 照它不再套一层宿主）；当前目录是模板的文件夹
    // （run 起的程序的输出不到终端上：让它写进当前目录里的文件）
    r.send(&frame(INPUT, b"run /bin/sh -c env>env.txt;pwd>pwd.txt\n"));
    r.until(|out| has(out, "<ran 0>"));
    let env = fsx::read_text(work.join("env.txt"));
    // CCA_REMOTE_LAN（只给测试，fleet 设成空的）也带着：不然起的会话在这台机器真的网卡上开局域网直连的端口
    let hosted = format!("CCA_REMOTE_HOSTED={sid}");
    for line in ["CCA_REMOTE=1", &hosted, "TERM=xterm-256color", "CCA_KEYSTORE=file", "CCA_REMOTE_LAN="] {
        assert!(env.lines().any(|l| l == line), "{line}：{env}");
    }
    for word in ["CCA_TEST_CANARY", "CCA_SELF=", "CCA_TOOL="] {
        assert!(!env.contains(word), "{word} 不该带进会话：{env}");
    }
    assert_eq!(fsx::read_text(work.join("pwd.txt")).trim_end(), work.to_str().expect("UTF-8"));
    // 会话的通道上发 LAUNCH、MANAGE：转接进程不转（只有启动器认它们），什么都不起、不做
    let before = log_of(&a);
    r.send(&frame(LAUNCH, ask(&id, &digest, None).compact().as_bytes()));
    r.send(&frame(MANAGE, br#"{"v":1,"op":"cost"}"#));
    r.send(&frame(INPUT, b"say still-here\n"));
    r.until(|out| has(out, "<still-here>"));
    assert_eq!(r.kinds, BTreeSet::from([OUTPUT, TOPIC]));
    // 记下了：什么时候、哪台手机、哪个模板、起了哪个会话（不记开场白）
    let log = log_of(&a);
    assert_eq!(log, before);
    assert!(log.contains("phone") && log.contains("修 bug") && log.contains(&format!("起了会话 {}", &sid[..8])), "{log}");
    assert!(!log.contains("你好"));
    // 会话结束：手机收到退出码；接入过的无头会话不再留着
    r.send(&frame(INPUT, b"exit 3\n"));
    assert!(has(r.until(|out| has(out, "<EXIT")), "<EXIT 3>"));
    assert!(r.kinds.contains(&EXIT));
    wait_for("会话从列表里没了", secs(30), || !a.ok(&["remote-list", "--local"]).contains(&sid[..8]));
    // 再起一个（最后在手机上结束它）
    relay::join_gap();
    let got = peer.launch(&lsid, &ask_as(&id, &digest, None, &alice));
    assert_eq!(got["ok"].as_bool(), Some(true), "{got}");
    let sid2 = got["sid"].str().to_string();
    wait_for("第二个会话", secs(30), || {
        peer.sessions().into_iter().find(|s| s["sid"].str() == sid2 && s["end"] == Value::Bool(true))
    });

    // 启动器重启：还是原来那个编号（手机上不用重新找）
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
    let state = fsx::read_json(a.cca.join("remote").join("launcher.json"));
    assert_eq!(state["sids"].obj().values().map(|v| v.str().to_string()).collect::<Vec<_>>(), vec![lsid.clone()]);
    let mut l = launcher(&a);
    wait_for("重启以后的启动器", secs(30), || peer.launcher().filter(|(s, _)| *s == lsid));
    // 关掉：说明里没有模板了；还能操作的手机照样能续接以前的会话，启动器照旧接着它
    assert_eq!(a.ok(&["remote-allow", &pid, "launch", "off"]), "phone\n");
    let (_, doc) = wait_for("说明里没有模板了", secs(30), || peer.launcher().filter(|(_, d)| d["t"].list().is_empty()));
    assert_eq!(cols(&doc, &["launch", "rs"]), list![false, true], "{doc}");
    // 改成只看也关掉远程启动（再改回能操作时不自己打开）；启动器自己退出（没有要它接着的了），服务器上它的说明跟着没了。只看的结束不了
    // 远程启动的会话：说明里不说结束得了，硬发 END 宿主那头也不转（同一条连接上后面的 DETACH 宿主收到了，前面的 END 要转的话早到了；会话
    // 一直在，下面又能操作时还看得到它）
    a.ok(&["remote-allow", &pid, "launch", "on"]);
    a.ok(&["remote-allow", &pid, "view"]);
    assert_eq!(l.wait(secs(20)), 0);
    wait_for("启动器的说明没了", secs(30), || peer.launcher().is_none());
    assert_eq!(a.run(&["remote-launcher", "wanted"]).code, 1);
    let viewers = |sid: &str| {
        let doc = parsed(&a.ok(&["remote-list", "--local", "--json"]));
        doc["sessions"].list().iter().find(|s| s["id"].str() == sid).map(|s| s["viewers"].i64())
    };
    let ends = |access: &str, end: bool| {
        peer.sessions().into_iter().find(|s| s["sid"].str() == sid2 && s["access"].str() == access && s.get("end").is_some() == end)
    };
    wait_for("说明里改成只看", secs(30), || ends("view", false));
    let (s, ch) = peer.attach(&sid2);
    let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 80, 0, 24]));
    wait_for("只看的接上了", secs(20), || viewers(&sid2) == Some(1));
    r.send(&frame(END, b""));
    r.send(&frame(DETACH, b""));
    wait_for("只看的断开了", secs(20), || viewers(&sid2) == Some(0));
    drop(r);
    a.ok(&["remote-allow", &pid, "control"]);
    assert_eq!(a.run(&["remote-launcher", "wanted", "launch"]).code, 1);
    // 能操作的手机结束它：里面的程序收到 SIGHUP（128 + 1），手机收到退出码，会话没了
    wait_for("说明里又结束得了", secs(30), || ends("control", true));
    let (s, ch) = peer.attach(&sid2);
    let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 80, 0, 24]));
    wait_for("接上了", secs(20), || viewers(&sid2) == Some(1));
    r.send(&frame(END, b""));
    assert!(has(r.until(|out| has(out, "<EXIT")), "<EXIT 129>"), "{:?}", String::from_utf8_lossy(&r.out));
    wait_for("会话从列表里没了", secs(30), || viewers(&sid2).is_none().then_some(()));
}

/// 没写文件夹的模板（docs/dev/launch.md「在哪个文件夹里启动」）：手机先问这台机器能选哪些项目，起的时候说选了哪个。能选的只有主人授权的目录和
/// 它下面的：最近用过的在前，隐藏的、链接、装依赖的不列；说的在别处的（写成 `..`、经链接出去的、藏着的都算）、没有了的、没说的都不起。
/// 一个授权目录都没有时说明里没有这样的模板；写了文件夹的模板不让另选
fn a_phone_picks_a_project(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("phone"));
    fx.machines(&[&a, &b]);
    let peer = phone(&fx, &a, &b);
    let work = relay::work(&a);
    for p in ["api/.git", "docs", "group/site/.git", "group/notes", ".secret", "node_modules/x"] {
        std::fs::create_dir_all(work.join(p)).expect("建文件夹");
    }
    std::os::unix::fs::symlink("/usr", work.join("link")).expect("建链接");
    let docs = work.join("docs");
    let (id, digest) = template(&a, "修 bug", "", &["--model", "opus"]);
    let (fid, fdigest) = template(&a, "写文档", docs.to_str().expect("UTF-8"), &[]);
    let rows = || parsed(&a.ok(&["remote-template", "list", "--json"]))["templates"].clone();
    assert_eq!(cols(&rows().list()[0], &["dir", "problem"]), list!["", "no_roots"]);
    a.ok(&["remote-allow", &peer.pid, "launch", "on"]);
    let mut l = launcher(&a);
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher());
    let names = |doc: &Value| doc["t"].list().iter().map(|r| r["n"].str().to_string()).collect::<Vec<_>>();
    assert_eq!(names(&doc), ["写文档"], "没有授权目录：起不了的不放进说明");
    let projects = || {
        relay::join_gap();
        peer.launch(&lsid, &obj! { "v" => 1, "dirs" => true })
    };
    assert_eq!(refused(&projects()), ("no_roots".to_string(), true));

    // 加上授权目录（主人在这台机器上加的）：说明里有它了，写着启动时要选
    assert_eq!(a.ok(&["remote-dirs", "add", work.to_str().expect("UTF-8")]), "~/work\n");
    assert_eq!(rows().list()[0]["problem"], Value::Null);
    let (_, doc) = wait_for("说明里有它了", secs(30), || peer.launcher().filter(|(_, d)| d["t"].list().len() == 2));
    assert_eq!(cols(&doc["t"].list()[0], &["i", "d", "p"]), list![id.as_str(), "启动时选项目", true], "{doc}");
    assert_eq!(cols(&doc["t"].list()[1], &["i", "d"]), list![fid.as_str(), "~/work/docs"], "{doc}");
    assert!(doc["t"].list()[1].get("p").is_none(), "写了文件夹的和以前一样：{doc}");
    // 能选的：授权目录本身、它里面的文件夹、再往下的 git 仓库。上次的会话开在哪个文件夹里（cca 统计过的）的排在最前面，那里不是单独列着的也列上
    let listed = |dirs: &[&str], recent: i64| {
        obj! { "v" => 1, "ok" => true, "roots" => list!["~/work"], "dirs" => dirs.to_vec(), "recent" => recent, "more" => 0 }
    };
    let plain = ["~/work", "~/work/api", "~/work/docs", "~/work/group", "~/work/group/site"];
    assert_eq!(projects(), listed(&plain, 0));
    let old = |id: &'static str, dir: &'static str| (id, work.join(dir));
    let used = [old("11111111-0000-4000-8000-000000000000", "group/notes"), old("22222222-0000-4000-8000-000000000000", "docs")];
    let used = used.each_ref().map(|(id, dir)| Old { tool: "claude", id, who: "alice@example.com", dir, topic: "以前的" });
    relay::past_sessions(&a, &used);
    let after = ["~/work/group/notes", "~/work/docs", "~/work", "~/work/api", "~/work/group", "~/work/group/site"];
    assert_eq!(projects(), listed(&after, 2));

    // 起不了的：没说在哪、说的不是授权目录下面的、没有了的；写了文件夹的模板又说一个（看不懂的请求）；模板后来写上了文件夹（手机拿的是旧的摘要）
    let start = |id: &str, digest: &str, dir: Option<&str>| {
        relay::join_gap();
        let mut v = ask(id, digest, None);
        if let Some(d) = dir {
            v.as_obj_mut().expect("对象").insert("d", d);
        }
        peer.launch(&lsid, &v)
    };
    for (dir, code) in [
        (None, "need_dir"),
        (Some("~"), "bad_dir"),
        (Some("/usr"), "bad_dir"),
        (Some("work"), "bad_dir"),
        (Some("~/work/../work/api"), "bad_dir"),
        (Some("~/work/link/bin"), "bad_dir"),
        (Some("~/work/.secret"), "bad_dir"),
        (Some("~/work/没有"), "no_dir"),
        (Some(""), "bad"),
    ] {
        assert_eq!(refused(&start(&id, &digest, dir)), (code.to_string(), true), "{dir:?}");
    }
    assert_eq!(refused(&start(&fid, &fdigest, Some("~/work/api"))).0, "bad");
    assert!(peer.sessions().is_empty(), "一个会话都没起");

    // 选了一个：会话开在那里；日志里写着是哪个
    let got = start(&id, &digest, Some("~/work/group/site"));
    assert_eq!(got["ok"].as_bool(), Some(true), "{got}");
    let sid = got["sid"].str().to_string();
    let row = wait_for("新会话", secs(30), || peer.sessions().into_iter().find(|s| s["sid"].str() == sid));
    assert_eq!(cols(&row, &["name", "cwd"]), list!["alice", "~/work/group/site"]);
    let (s, ch) = peer.attach(&sid);
    let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 200, 0, 30]));
    r.until(|out| has(out, format!("args=['@{}', '--', '--model', 'opus']>", Device::KEY)));
    r.send(&frame(INPUT, b"run /bin/sh -c pwd>pwd.txt\n"));
    r.until(|out| has(out, "<ran 0>"));
    let site = work.join("group/site");
    assert_eq!(fsx::read_text(site.join("pwd.txt")).trim_end(), site.to_str().expect("UTF-8"));
    r.send(&frame(INPUT, b"exit 0\n"));
    r.until(|out| has(out, "<EXIT"));
    let log = log_of(&a);
    assert!(log.contains("修 bug（~/work/group/site）  起了会话") && log.contains("修 bug  没起（need_dir）"), "{log}");

    // 写了文件夹的改成启动时选：手机拿着的那一份说的不是它了。去掉授权目录：两个都起不了，说明里没有了；以前列过的也不起
    a.ok(&["remote-template", "add", "写文档", "claude", "", "--replace", &fid, "--"]);
    assert_eq!(refused(&start(&fid, &fdigest, None)).0, "changed");
    assert_eq!(a.ok(&["remote-dirs", "rm", work.to_str().expect("UTF-8")]), "~/work\n");
    wait_for("说明里没有模板了", secs(30), || peer.launcher().filter(|(_, d)| d["t"].list().is_empty()));
    assert_eq!(refused(&start(&id, &digest, Some("~/work/api"))).0, "bad_dir");
    assert_eq!(refused(&projects()).0, "no_roots");
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
}

fn what_the_launcher_refuses(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("phone"));
    fx.machines(&[&a, &b]);
    let peer = phone(&fx, &a, &b);
    let pid = peer.pid.clone();
    let work = relay::work(&a);
    let gone = work.join("gone");
    std::fs::create_dir(&gone).expect("建文件夹");
    let (id, digest) = template(&a, "工作", work.to_str().expect("UTF-8"), &[]);
    let (gid, gdigest) = template(&a, "要删掉的文件夹", gone.to_str().expect("UTF-8"), &[]);
    a.ok(&["remote-allow", &pid, "launch", "on"]);
    let mut l = launcher(&a);
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher().filter(|(_, d)| d["t"].list().len() == 2));
    assert_eq!(doc["t"].list().iter().map(|r| r["n"].str()).collect::<Vec<_>>(), ["工作", "要删掉的文件夹"]);

    // 模板在这台机器上改过了（手机拿的是改之前的摘要）：不起，说改过了
    let (_, changed) = {
        let out = a.ok(&[
            "remote-template",
            "add",
            "工作",
            "claude",
            work.to_str().expect("UTF-8"),
            "--replace",
            &id,
            "--",
            "--model",
            "fable",
        ]);
        assert_eq!(out, format!("{id}\t工作\n"));
        let doc = parsed(&a.ok(&["remote-template", "list", "--json"]));
        (id.clone(), doc["templates"].list()[0]["digest"].str().to_string())
    };
    assert_ne!(changed, digest);
    assert_eq!(refused(&peer.launch(&lsid, &ask(&id, &digest, None))), ("changed".to_string(), true));
    // 没有这个模板；请求不对（窗口太小、开场白是空白、有控制字符）
    relay::join_gap();
    assert_eq!(refused(&peer.launch(&lsid, &ask("0badc0de", &digest, None))), ("no_template".to_string(), true));
    // LAUNCH 缺了一项：看不懂（bad），不能崩（崩了手机收不到回话）
    relay::join_gap();
    let mut short = ask(&id, &changed, None);
    short.as_obj_mut().expect("对象").remove("r");
    assert_eq!(refused(&peer.launch(&lsid, &short)).0, "bad");
    relay::join_gap();
    let mut small = ask(&id, &changed, None);
    small.as_obj_mut().expect("对象").insert("c", 10);
    assert_eq!(refused(&peer.launch(&lsid, &small)).0, "bad");
    relay::join_gap();
    assert_eq!(refused(&peer.launch(&lsid, &ask(&id, &changed, Some("a\u{1b}[31m")))).0, "bad");
    // 账号的编号不是那个样子（不是 16 个小写的十六进制字符）：看不懂；样子对、这台机器上没有这个账号（删了、换了邮箱）：no_account
    relay::join_gap();
    assert_eq!(refused(&peer.launch(&lsid, &ask_as(&id, &changed, None, "ABCDEF0123456789"))).0, "bad");
    relay::join_gap();
    assert_eq!(refused(&peer.launch(&lsid, &ask_as(&id, &changed, None, "0123456789abcdef"))), ("no_account".to_string(), true));
    // 模板的文件夹没了
    std::fs::remove_dir(&gone).expect("删文件夹");
    relay::join_gap();
    assert_eq!(refused(&peer.launch(&lsid, &ask(&gid, &gdigest, None))).0, "no_dir");
    // 说明里也不再有它（下一次发说明的时候：模板的文件变了就重发）
    a.ok(&["remote-template", "rm", "要删掉的文件夹"]);
    wait_for("说明里只剩一个模板", secs(30), || peer.launcher().filter(|(_, d)| d["t"].list().len() == 1));
    let log = log_of(&a);
    for code in ["changed", "no_template", "bad", "no_account", "no_dir"] {
        assert!(log.contains(&format!("没起（{code}）")), "{code}：{log}");
    }
    // 一个会话都没起
    assert!(peer.sessions().is_empty());
    assert_eq!(a.ok(&["remote-list", "--local"]), "");
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
}

/// 同一台手机接得太勤（上一次接进来不到 3 秒：launch.rs 的 JOIN_GAP，这里照真的来）：照样接上、回它 rate（不理的话手机要等到服务器说
/// 启动器不在，说的原因就错了），远程管理、起会话都是，那一次什么都不做；隔够了照常做
fn joining_too_often(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("phone"));
    fx.machines(&[&a, &b]);
    let peer = phone(&fx, &a, &b);
    let (id, digest) = template(&a, "工作", relay::work(&a).to_str().expect("UTF-8"), &[]);
    a.ok(&["remote-allow", &peer.pid, "launch", "on"]);
    a.ok(&["remote-allow", &peer.pid, "manage", "on"]);
    let mut l = Popen::spawn(&mut relay::manager_cmd(&a));
    let (lsid, _) = wait_for("启动器的说明", secs(30), || peer.launcher().filter(|(_, d)| d["t"].list().len() == 1));
    let cost = obj! { "v" => 1, "op" => "cost" };
    let ran = || fsx::try_read_text(a.home.join("manage.log")).unwrap_or_default().matches("cost sync --now --json").count();
    let got = peer.manage(&lsid, &cost);
    assert_eq!((got["ok"].as_bool(), got.get("pending").is_none()), (Some(true), true), "{got}");
    assert_eq!(refused(&peer.manage(&lsid, &cost)).0, "rate");
    assert_eq!(refused(&peer.launch(&lsid, &ask(&id, &digest, None))), ("rate".to_string(), true));
    assert_eq!(refused(&peer.launch(&lsid, &obj! { "v" => 1, "dirs" => true })).0, "rate", "问有哪些项目也一样");
    assert_eq!(ran(), 1, "只有第一次运行了");
    assert_eq!(a.ok(&["remote-list", "--local"]), "", "会话没起");
    std::thread::sleep(Duration::from_millis(3200));
    let got = peer.manage(&lsid, &cost);
    assert_eq!((got["ok"].as_bool(), ran()), (Some(true), 2), "{got}");
    let log = log_of(&a);
    for want in ["远程管理：统计折合金额  没做（rate）", "没起（rate）", "远程管理：统计折合金额  做了"]
    {
        assert!(log.contains(want), "{want}：{log}");
    }
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
}

/// 模板加好以后这台机器上变了的，和起会话时挑的账号：能挑的是会话走这台服务器的（另一个 Team 给的 bob 不在里面），归属另一个 Team 的
/// 模板这两台手机看不到、照它也起不了，不说挑哪个（旧版的 App）而能挑的不止一个时不起；挑的账号后来走别的 Team 的服务器了、参数现在过不了检查、会话已经太多（旧的服务器给一台设备 8 个）；
/// 参数里已经有一句话的模板不能带开场白；关掉一台手机的远程启动，它就看不到模板了，再改成只看（另一台还开着、启动器接着跑），它接不进启动器
fn what_changed_on_the_host(t: &mut Ctx) {
    let fx = Base::new(t);
    let (mut a, b, c) = (fx.device("box"), fx.device("phone"), fx.device("phone2"));
    fx.machines(&[&a, &b, &c]);
    // 这台机器自己的账号 dave（走加入的第一个 Team 的服务器，就是这一台）、另一个 Team 给的 bob（走那个 Team 的服务器：没起，
    // 启动器也不连它——没有在那台上配的手机）
    let accounts = a.cca.join("accounts.json");
    let mut table = fsx::read_json(&accounts);
    let rows = table.as_obj_mut().expect("账号表是对象");
    rows.insert("dave(dave@example.com)", "US-A");
    rows.insert("bob(bob@example.com)", "US-A");
    fsx::write_json(&accounts, &table);
    let other = Team::named(&fx.d, "另一个组", "root2", &"11".repeat(16));
    let (url, pins) = ("https://127.0.0.1:9", [fx.pin.as_str()]);
    let given = |emails: &[&str]| {
        let mut claude = kit::json::Obj::new();
        for e in emails {
            claude.insert(*e, "US-A");
        }
        other.doc(url, &pins, &obj! { "accounts" => obj! { "claude" => Value::Obj(claude) } })
    };
    a.join_with(&other, url, &pins, Some(&given(&["bob@example.com"])), None);
    let r = a.run(&["team-apply"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    let peer = phone(&fx, &a, &b);
    let peer2 = phone(&fx, &a, &c);
    let work = relay::work(&a);
    let dir = work.to_str().expect("UTF-8");
    let extra = work.join("extra.json");
    fsx::write(&extra, "{}");
    let (wid, wdigest) = template(&a, "工作", dir, &[]);
    let (sid, sdigest) = template(&a, "带设置", dir, &["--settings", "extra.json"]);
    let (lid, ldigest) = template(&a, "带话", dir, &["--model", "opus", "说中文"]);
    // 模板不分 Team：旧版的 App 给的 --team 认得、不理（写的是这台机器不在的 Team 也一样），哪个 Team 配对的设备都看得到
    let (oid, _) = template_in(&a, "另一个组的", dir, &[], Some("不在的组"));
    let doc = parsed(&a.ok(&["remote-template", "list", "--json"]));
    let tpl_team = |id: &str| {
        let row = doc["templates"].list().iter().find(|t| t["id"].str() == id).expect("列出来了").clone();
        relay::cols(&row, &["team", "team_name", "problem"])
    };
    for id in [&wid, &oid] {
        assert_eq!(tpl_team(id), list![Value::Null, Value::Null, Value::Null], "team、team_name 总是 null");
    }
    assert_eq!(doc["teams"], Value::Null, "teams 总是 null：App 不让选 Team");
    // 打开远程启动前说那台设备能用几个（remote-template list --team 那台服务器）：文件夹在、有会话走那台服务器的账号的，四个都是；
    // 另一个 Team 的服务器（bob 的会话走它）也是四个
    assert_eq!(a.ok(&["remote-template", "list", "--team", &fx.team.id]).lines().count(), 4);
    assert_eq!(a.ok(&["remote-template", "list", "--team", &other.id]).lines().count(), 4);
    assert_eq!(a.ok(&["remote-template", "list", "--team", &"22".repeat(16)]).lines().count(), 0, "没有账号走那台服务器");
    for p in [&peer.pid, &peer2.pid] {
        a.ok(&["remote-allow", p, "launch", "on"]);
    }
    let mut l = launcher(&a);
    // 参数里已经有一句话的不能带开场白（再接一句：claude 不理它，codex 起不来）
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher().filter(|(_, d)| d["t"].list().len() == 4));
    let rows: Vec<(String, bool)> =
        doc["t"].list().iter().map(|r| (r["n"].str().to_string(), r["l"].as_bool() == Some(true))).collect();
    let want = [("工作", true), ("带设置", true), ("带话", false), ("另一个组的", true)];
    assert_eq!(rows, want.map(|(n, l)| (n.to_string(), l)));
    // 能挑的账号：会话走这台服务器的 alice、dave（bob 走另一个 Team 的：不给挑）；能挑的不止一个，给旧版的 App 看的账号是
    // 「启动时选账号」、不带账号摘要。编号按配对算的：两台手机看到的不一样
    let names: Vec<String> = account_ids(&doc).into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["alice", "dave"], "{doc}");
    assert!(doc["t"].list().iter().all(|r| r["a"].str() == "启动时选账号" && r.get("aid").is_none()), "{doc}");
    let (_, doc2) = wait_for("另一台手机的说明", secs(30), || peer2.launcher().filter(|(_, d)| d["t"].list().len() == 4));
    let (alice, dave, dave2) = (account_id(&doc, "alice"), account_id(&doc, "dave"), account_id(&doc2, "dave"));
    assert_ne!(dave, dave2, "编号按配对算的");
    // 两台手机轮流来（同一台两次接进来要隔一会儿）：参数里有话的模板带开场白；旧版的 App 不说挑哪个（能挑的有两个）；
    // 挑了另一台手机看到的编号（这台手机的配对算不出来：这台机器上没有这个账号）；没有这个模板
    let tries: [(&SpecPeer, Value, &str); 4] = [
        (&peer, ask_as(&lid, &ldigest, Some("再说一句"), &alice), "bad"),
        (&peer2, ask(&wid, &wdigest, None), "need_account"),
        (&peer, ask_as(&wid, &wdigest, None, &dave2), "no_account"),
        (&peer, ask("0badc0de", &wdigest, None), "no_template"),
    ];
    for (i, (p, ask, code)) in tries.into_iter().enumerate() {
        if i >= 2 {
            relay::join_gap();
        }
        assert_eq!(refused(&p.launch(&lsid, &ask)), (code.to_string(), true));
    }
    // dave 后来归另一个 Team 管了（那个 Team 的配置里也给了它）：会话走那个 Team 的服务器，从这台服务器起不了
    a.set_doc(&other, &given(&["bob@example.com", "dave@example.com"]));
    let r = a.run(&["team-apply"]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(refused(&peer2.launch(&lsid, &ask_as(&wid, &wdigest, None, &dave2))), ("other_hub".to_string(), true));
    // 参数现在过不了启动前的检查（--settings 的那个文件后来写进了 apiKeyHelper）
    fsx::write(&extra, r#"{"apiKeyHelper": "echo test"}"#);
    relay::join_gap();
    assert_eq!(refused(&peer.launch(&lsid, &ask_as(&sid, &sdigest, None, &alice))), ("bad_args".to_string(), true));
    // 这台机器走这台服务器的会话已经有 7 个：服务器是 3.7.10 以前的（同步配置时记下的级别不到 3；还没问过的也这么算）给一台设备 8 个，
    // 启动器自己占一个，不再起
    let names7: Vec<String> = (1..=7).map(|i| format!("s{i}")).collect();
    let busy: Vec<_> = names7.iter().map(|n| relay::session(&a, Device::KEY, n, &[n.as_str()])).collect();
    let sync = a.cca.join("teams").join(&fx.team.id).join("sync.json");
    let level = |n: i64| fsx::write_json(&sync, &obj! { "v" => 1, "state" => "ok", "error" => "", "at" => 1, "level" => n });
    level(2);
    relay::join_gap();
    let alice2 = account_id(&doc2, "alice");
    assert_eq!(refused(&peer2.launch(&lsid, &ask_as(&wid, &wdigest, None, &alice2))), ("busy".to_string(), true));
    // 3.7.10 起的服务器（级别 3）给 101 个：照起（这台机器上一共 9 个，旧的服务器不收）
    level(3);
    relay::join_gap();
    let got = peer.launch(&lsid, &ask_as(&wid, &wdigest, None, &alice));
    assert_eq!((got["v"].i64(), got["ok"].as_bool()), (1, Some(true)), "{got}");
    let nsid = got["sid"].str().to_string();
    wait_for("第 8 个会话", secs(30), || peer.sessions().into_iter().find(|s| s["sid"].str() == nsid));
    let (s, ch) = peer.attach(&nsid);
    let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 200, 0, 30]));
    r.until(|out| has(out, format!("args=['@{}', '--']>", Device::KEY)));
    r.send(&frame(INPUT, b"exit 0\n"));
    r.until(|out| has(out, "<EXIT"));
    drop(busy);
    let log = log_of(&a);
    for code in ["bad", "need_account", "no_account", "no_template", "other_hub", "bad_args", "busy"] {
        assert!(log.contains(&format!("没起（{code}）")), "{code}：{log}");
    }
    assert!(log.contains(&format!("起了会话 {}", &nsid[..8])), "{log}");
    // 关掉一台手机的远程启动：给它的说明里没有模板了。改成只看：不再收到说明、要不来接入启动器的票据；另一台照旧（启动器接着跑）
    a.ok(&["remote-allow", &peer.pid, "launch", "off"]);
    wait_for("关掉的那台手机看不到模板了", secs(30), || peer.launcher().filter(|(_, d)| d["t"].list().is_empty()));
    a.ok(&["remote-allow", &peer.pid, "view"]);
    wait_for("只看的手机收不到说明了", secs(30), || peer.launcher().is_none().then_some(()));
    wait_for("另一台照旧收得到", secs(30), || peer2.launcher().filter(|(s, _)| *s == lsid));
    let (st, j) = fx.call(&b, "relay_attach", &obj! { "sid" => lsid.as_str(), "pid" => peer.pid.as_str() });
    assert_eq!((st, j["error"].str()), (404, "no_session"), "{j}");
    assert!(l.poll().is_none(), "启动器还在跑");
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
}

/// 启动器一直开着，隔一阵在后台和别的设备对一遍模型检测的结果（fingerprint/sync.rs）：每次照各个 Team 现在的配置。它起来以后配置才同步
/// 下来的 Team 也对；被管理员移除了的不再对
fn the_launcher_keeps_up_with_the_teams(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("phone"));
    fx.machines(&[&a, &b]);
    let peer = phone(&fx, &a, &b);
    a.ok(&["remote-allow", &peer.pid, "launch", "on"]);
    let team = a.cca.join("teams").join(&fx.team.id);
    let (doc, late) = (team.join("doc.json"), a.home.join("late.json"));
    std::fs::rename(&doc, &late).expect("刚加入，配置还没同步下来");
    let mut cmd = relay::helper_cmd(&a, &["remote-launcher", "serve"]);
    let mut l = Popen::spawn(cmd.env("CCA_FP_AUTO", "").env("CCA_FP_SYNC", "0.1"));
    let rounds = || a.kicks().iter().filter(|k| *k == "_fp-sync").count();
    wait_for("启动器起来", secs(30), || a.cca.join("remote").join("launcher.json").exists());
    std::thread::sleep(Duration::from_millis(1500)); // 它一秒看一回：这时已经看过了，一个 Team 都没有
    assert_eq!(rounds(), 0, "没有 Team：没什么要对的");
    std::fs::rename(&late, &doc).expect("配置同步下来了");
    wait_for("配置同步下来以后开始对", secs(20), || rounds() > 0);
    let removed = obj! { "v" => 1, "state" => "removed", "error" => "", "at" => 1 };
    fsx::write_json(team.join("sync.json"), &removed);
    std::thread::sleep(Duration::from_millis(1500));
    let was = rounds();
    std::thread::sleep(Duration::from_millis(2500));
    assert_eq!(rounds(), was, "被移除了：不再对");
    assert!(l.poll().is_none(), "启动器还在跑");
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
}

/// a 显示配对码、b（真的辅助程序，另一台电脑）输入：a 的配对表里 b 能看和操作（显示配对码的这一头默认这样）。返回配对编号
/// Antigravity 的模板：开场白不接在 `--` 后面（agy 不认参数里的话：unexpected argument），是一项 `--prompt-interactive=开场白`；
/// 参数里已经有 -i 的不能带开场白
fn an_agy_template_takes_the_line_as_an_option(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("phone"));
    fx.machines(&[&a, &b]);
    let peer = phone(&fx, &a, &b);
    a.ok(&["remote-allow", &peer.pid, "launch", "on"]);
    // 这台机器自己的 agy 账号 carol（会话走加入的第一个 Team 的服务器，就是这一台）
    fsx::write_json(a.cca.join("agy.json"), &obj! { "carol(carol@example.com)" => "US-A" });
    let work = relay::work(&a);
    let dir = work.to_str().expect("UTF-8");
    // 另外设了思考强度（模型写在参数里）：说明里写着，起的会话在模板的参数前面带上 --effort
    let (id, digest) = template_knobs(&a, "agy", "问问 agy", dir, &["--effort", "low"], &["--model", "gemini-x"]);
    let (iid, idigest) = template_for(&a, "agy", "带话", dir, &["-i", "说中文"]);
    let _l = launcher(&a);
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher().filter(|(_, d)| d["t"].list().len() == 2));
    let rows: Vec<Value> = doc["t"].list().iter().map(|r| cols(r, &["n", "k", "l"])).collect();
    assert_eq!(rows, [list!["问问 agy", "agy", true], list!["带话", "agy", false]]);
    let set: Vec<Option<&str>> = doc["t"].list().iter().map(|r| r.get("ef").map(|v| v.str())).collect();
    assert_eq!(set, [Some("low"), None], "另外设的思考强度在说明里（ef）；没设的不放");
    assert!(doc["t"].list().iter().all(|r| r.get("mo").is_none() && r.get("fa").is_none()), "没设的不放：{doc}");
    let carol = account_id(&doc, "carol");
    // 参数里已经有 -i 的带了开场白：不起
    let got = peer.launch(&lsid, &ask_as(&iid, &idigest, Some("再说一句"), &carol));
    assert_eq!(refused(&got), ("bad".to_string(), true), "{got}");
    relay::join_gap();
    let got = peer.launch(&lsid, &ask_as(&id, &digest, Some("-看看 README"), &carol));
    assert_eq!((got["v"].i64(), got["ok"].as_bool()), (1, Some(true)), "{got}");
    let sid = got["sid"].str().to_string();
    let found = wait_for("新会话", secs(30), || peer.sessions().into_iter().find(|s| s["sid"].str() == sid));
    assert_eq!(cols(&found, &["tool", "name", "cwd"]), list!["agy", "carol", "~/work"]);
    let (s, ch) = peer.attach(&sid);
    let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 200, 0, 30]));
    // 客户端（cca agy）收到的：工具、账号、--、模板的参数，开场白是一项 --prompt-interactive=…（以 - 开头的也不会被当成选项）
    let want = "args=['agy', '@carol(carol@example.com)', '--', '--effort', 'low', '--model', 'gemini-x', '--prompt-interactive=-看看 README']>";
    r.until(|out| has(out, want));
    r.send(&frame(INPUT, b"exit 0\n"));
    assert!(has(r.until(|out| has(out, "<EXIT")), "<EXIT 0>"));
    wait_for("会话从列表里没了", secs(30), || !a.ok(&["remote-list", "--local"]).contains(&sid[..8]));
}

/// 开着快速模式、模型写的是别名的 Claude Code 模板：官方账号起的时候换成有快速模式的那一代（`cli/src/core/tool.rs` 的 `FAST_PIN`，
/// docs/dev/launch.md「模型、思考强度、快速模式」），第三方 API 账号的别名指的是它自己的模型、不换。说明里照写的那个
fn a_fast_template_names_an_opus_that_has_it(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("phone"));
    fx.machines(&[&a, &b]);
    let peer = phone(&fx, &a, &b);
    a.ok(&["remote-allow", &peer.pid, "launch", "on"]);
    // 这台机器自己的第三方 API 账号 kimi（会话走加入的第一个 Team 的服务器，就是这一台）
    let mut table = fsx::read_json(a.cca.join("accounts.json"));
    let kimi = obj! { "base_url" => "https://api.example.com/anthropic", "model" => "kimi-k3", "id" => "kimi" };
    table.as_obj_mut().expect("账号表").insert("kimi", kimi);
    fsx::write_json(a.cca.join("accounts.json"), &table);
    let work = relay::work(&a);
    let knobs = ["--model", "opus", "--fast", "on"];
    let (id, digest) = template_knobs(&a, "claude", "快的", work.to_str().expect("UTF-8"), &knobs, &["--verbose"]);
    let _l = launcher(&a);
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher().filter(|(_, d)| account_ids(d).len() == 2));
    assert_eq!(cols(&doc["t"].list()[0], &["n", "mo", "fa"]), list!["快的", "opus", true], "{doc}");
    for (name, key, model) in [("alice", Device::KEY, "claude-opus-5-5"), ("kimi", "kimi", "opus")] {
        relay::join_gap();
        let got = peer.launch(&lsid, &ask_as(&id, &digest, None, &account_id(&doc, name)));
        assert_eq!((got["v"].i64(), got["ok"].as_bool()), (1, Some(true)), "{name}：{got}");
        let sid = got["sid"].str().to_string();
        wait_for("新会话", secs(30), || peer.sessions().into_iter().find(|s| s["sid"].str() == sid));
        let (s, ch) = peer.attach(&sid);
        let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
        r.send(&frame(HELLO, &[1, 0, 0, 200, 0, 30]));
        let want = format!("args=['@{key}', '--', '--model', '{model}', '--fast-mode', 'on', '--verbose']>");
        r.until(|out| has(out, &want));
        r.send(&frame(INPUT, b"exit 0\n"));
        assert!(has(r.until(|out| has(out, "<EXIT")), "<EXIT 0>"));
    }
}

/// 带着「协作」的模板（docs/dev/swarm.md「从模板开」）：起的会话是 `cca [工具] swarm @账号 --allow … --max N --id 编号 -- 参数…`，
/// 同意照模板给（`CCA_GRANT`，和 bash 的 `cca swarm` 问的同一个范围），宿主标着领队（列表里认得出来）；手机挑的领队的账号这一次
/// 不给队员用，圈的账号只剩它的不起（`swarm`）；没有协作的模板起的照旧（a_phone_launches_a_session）
fn a_swarm_template_launches_a_lead(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("phone"));
    fx.machines(&[&a, &b]);
    let peer = phone(&fx, &a, &b);
    a.ok(&["remote-allow", &peer.pid, "launch", "on"]);
    // 这台机器自己的 ChatGPT 账号 bob（会话走加入的第一个 Team 的服务器）
    fsx::write_json(a.cca.join("codex.json"), &obj! { "bob(bob@example.com)" => "US-A" });
    let work = relay::work(&a);
    let dir = work.to_str().expect("UTF-8");
    let knobs = |allow: &'static str| ["--swarm-allow", allow, "--swarm-max", "3"];
    let (id, digest) = template_knobs(&a, "claude", "拆活", dir, &knobs("codex:bob, claude:alice"), &["--model", "opus"]);
    let (cid, cdigest) = template_knobs(&a, "codex", "让 bob 领", dir, &knobs("claude:alice"), &[]);
    let (sid1, sdigest) = template_knobs(&a, "claude", "只圈了自己", dir, &knobs("claude:alice"), &[]);
    // 存的是账号的编号（改别名不变），照工具、编号排好；摘要和不带协作的不一样
    let listed = parsed(&a.ok(&["remote-template", "list", "--json"]));
    let row_of = |id: &str| listed["templates"].list().iter().find(|t| t["id"].str() == id).expect("列出来了").clone();
    let sw = row_of(&id)["swarm"].clone();
    assert_eq!(sw["max"].i64(), 3, "{sw}");
    let allow: Vec<String> = sw["allow"].list().iter().map(|v| v.str().to_string()).collect();
    assert!(allow.len() == 2 && allow[0].starts_with("claude:alice-") && allow[1].starts_with("codex:bob-"), "{allow:?}");
    let (alice_spec, bob_spec) = (allow[0].clone(), allow[1].clone());
    assert_eq!(row_of(&id)["problem"], Value::Null, "{listed}");
    let text = a.ok(&["remote-template", "list"]);
    assert!(text.contains("协作：队员用 Claude alice、ChatGPT bob（最多 3 个）"), "{text}");
    // 不行的：agy 当领队、没有的账号、上限不对、只给上限
    for (tool, extra, said) in [
        ("agy", &["--swarm-allow", "codex:bob"][..], "Antigravity 当不了协作的领队"),
        ("claude", &["--swarm-allow", "codex:没有这个"], "没有"),
        ("claude", &["--swarm-allow", "codex:bob", "--swarm-max", "9"], "1 到 8"),
        ("claude", &["--swarm-max", "3"], "--swarm-allow"),
    ] {
        let mut argv = vec!["remote-template", "add", "不行", tool, dir];
        argv.extend(extra);
        argv.push("--");
        let r = a.run(&argv);
        assert!(r.code != 0 && r.err.contains(said), "{extra:?}：{r:?}");
    }

    let _l = launcher(&a);
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher().filter(|(_, d)| d["t"].list().len() == 3));
    // 说明里：最多几个队员、队员能用的账号（工具、名字；不给邮箱、编号）
    let row = doc["t"].list().iter().find(|r| r["i"].str() == id).expect("说明里有").clone();
    assert_eq!(
        row["sw"],
        obj! { "m" => 3, "a" => list![obj! { "k" => "claude", "n" => "alice" }, obj! { "k" => "codex", "n" => "bob" }] }
    );
    assert!(!doc.compact().contains("example.com") && !doc.compact().contains(&bob_spec));
    let alice = account_id(&doc, "alice");
    let bob = account_id(&doc, "bob");

    // 挑 alice 当领队：alice 这一次不给队员用，只剩 bob
    let got = peer.launch(&lsid, &ask_as(&id, &digest, Some("拆一下"), &alice));
    assert_eq!((got["v"].i64(), got["ok"].as_bool()), (1, Some(true)), "{got}");
    let sid = got["sid"].str().to_string();
    let lead = |sid: &str| {
        let doc = parsed(&a.ok(&["remote-list", "--local", "--json"]));
        doc["sessions"].list().iter().find(|s| s["id"].str() == sid).map(|s| s["swarm"].clone())
    };
    let tag = wait_for("列表里的领队", secs(30), || lead(&sid).filter(|s| !s.is_null()));
    assert_eq!((tag["role"].str(), tag["name"].clone()), ("lead", Value::Null), "{tag}");
    let swarm_id = tag["id"].str().to_string();
    assert!(swarm_id.len() == 16 && swarm_id.bytes().all(|c| c.is_ascii_hexdigit()), "{swarm_id}");
    let found = wait_for("手机上的领队", secs(30), || peer.sessions().into_iter().find(|s| s["sid"].str() == sid));
    assert_eq!(found["swarm"]["role"].str(), "lead", "{found}");
    let (s, ch) = peer.attach(&sid);
    let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 250, 0, 30]));
    let want = format!(
        "args=['swarm', '@{}', '--allow', '{bob_spec}', '--max', '3', '--id', '{swarm_id}', '--', '--model', 'opus', '--', '拆一下']>",
        Device::KEY
    );
    r.until(|out| has(out, &want));
    // 同意照模板给：和 bash 的 cca swarm 问的同一个范围（swarm-new --check 算的）
    r.send(&frame(INPUT, b"run /bin/sh -c env>env.txt\n"));
    r.until(|out| has(out, "<ran 0>"));
    let env = fsx::read_text(work.join("env.txt"));
    let pid = std::process::id().to_string();
    let check = a.ok(&["swarm-new", "--check", Device::KEY, &pid, dir, "3", &bob_spec]);
    let scope = check.lines().find_map(|l| l.strip_prefix("SWARM_SCOPE=")).expect("范围").trim_matches('\'');
    assert!(env.lines().any(|l| l == format!("CCA_GRANT=swarm:{scope}")), "{scope}：{env}");
    r.send(&frame(INPUT, b"exit 0\n"));
    assert!(has(r.until(|out| has(out, "<EXIT")), "<EXIT 0>"));
    wait_for("会话从列表里没了", secs(30), || !a.ok(&["remote-list", "--local"]).contains(&sid[..8]));

    // 圈的账号只剩手机挑的领队的：不起
    relay::join_gap();
    let got = peer.launch(&lsid, &ask_as(&sid1, &sdigest, None, &alice));
    assert_eq!(refused(&got), ("swarm".to_string(), true), "{got}");
    // Codex 当领队：`cca codex swarm …`
    relay::join_gap();
    let got = peer.launch(&lsid, &ask_as(&cid, &cdigest, None, &bob));
    assert_eq!(got["ok"].as_bool(), Some(true), "{got}");
    let sid = got["sid"].str().to_string();
    let tag = wait_for("列表里的领队", secs(30), || lead(&sid).filter(|s| !s.is_null()));
    wait_for("手机上的领队", secs(30), || peer.sessions().into_iter().find(|s| s["sid"].str() == sid));
    let (s, ch) = peer.attach(&sid);
    let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
    r.send(&frame(HELLO, &[1, 0, 0, 250, 0, 30]));
    let want = format!(
        "args=['codex', 'swarm', '@bob(bob@example.com)', '--allow', '{alice_spec}', '--max', '3', '--id', '{}', '--']>",
        tag["id"].str()
    );
    r.until(|out| has(out, &want));
    r.send(&frame(INPUT, b"exit 0\n"));
    assert!(has(r.until(|out| has(out, "<EXIT")), "<EXIT 0>"));

    // 圈的账号都不在账号表里了：模板用不了（no_swarm），说明里也不放
    let only_bob = template_knobs(&a, "claude", "只圈 bob", dir, &knobs("codex:bob"), &[]).0;
    fsx::write_json(a.cca.join("codex.json"), &obj! {});
    let listed = parsed(&a.ok(&["remote-template", "list", "--json"]));
    let problem = |id: &str| listed["templates"].list().iter().find(|t| t["id"].str() == id).map(|t| t["problem"].clone());
    assert_eq!(problem(&only_bob), Some(Value::from("no_swarm")), "{listed}");
    assert_eq!(problem(&cid), Some(Value::from("no_account")), "Codex 一个账号都没有了");
    let text = a.ok(&["remote-template", "list"]);
    assert!(text.contains("协作：圈的账号都不在了（最多 3 个）"), "{text}");
}

/// 起会话时打开并行评审（4.1.28 起，docs/dev/launch.md「起会话时打开并行评审」）：说明的 `rv` 写着模板用到的工具里能打开的、各由哪种工具评审
/// （这台机器上 `cca reviewer` 选的，改了跟着变），LAUNCH 带 `"rv":true` 的起成 `cca @账号 … --review -- 参数…`，不带、说 false 的照旧；
/// 没选由谁评审的不起（`no_reviewer`）；模板里不收 `--review`；在别的电脑上是 `cca remote launch … --review`，不能打开的不去起、说为什么
fn a_session_opens_with_review(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b, c) = (fx.device("box"), fx.device("phone"), fx.device("mac"));
    fx.machines(&[&a, &b, &c]);
    let peer = phone(&fx, &a, &b);
    a.ok(&["remote-allow", &peer.pid, "launch", "on"]);
    a.ok(&["remote-allow", &machine(&a, &c), "launch", "on"]);
    // 这台机器自己的 ChatGPT 账号 bob：能评审 Claude Code 的会话
    fsx::write_json(a.cca.join("codex.json"), &obj! { "bob(bob@example.com)" => "US-A" });
    let work = relay::work(&a);
    let dir = work.to_str().expect("UTF-8");
    let r = a.run(&["remote-template", "add", "带评审", "claude", dir, "--", "--model", "opus", "--review"]);
    assert!(r.code != 0 && r.err.contains("模板里不写 --review"), "{r:?}");
    let (id, digest) = template(&a, "修 bug", dir, &["--model", "opus"]);
    let (tid, tdigest) = template_knobs(&a, "claude", "拆活", dir, &["--swarm-allow", "codex:bob"], &[]);
    let _l = launcher(&a);
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher().filter(|(_, d)| d["t"].list().len() == 2));
    let alice = account_id(&doc, "alice");
    let with = |id: &str, digest: &str, rv: Value| {
        let mut v = ask_as(id, digest, None, &alice);
        v.as_obj_mut().expect("对象").insert("rv", rv);
        v
    };
    // 还没选由谁评审：说明里一个都没有，硬要打开的不起；电脑上不去起，说在那台机器上先选
    assert_eq!(doc["rv"], obj! {}, "{doc}");
    assert_eq!(refused(&peer.launch(&lsid, &with(&id, &digest, true.into()))), ("no_reviewer".to_string(), true));
    let argv = ["remote-launch", "box", "修 bug", "--review", "--json"];
    let far = |want: Value| far_doc(&c, move |d| d["peer_launchers"].list().iter().any(|l| l["reviews"] == want));
    wait_for("mac 看得到 box 的启动器", secs(30), || far(obj! {}));
    let r = c.run(&argv);
    assert!(r.code == 64 && r.err.contains("「box」上还没选 Claude Code 的会话由谁评审"), "{r:?}");

    // 选了 bob：说明跟着变（只有模板用到的工具）
    a.ok(&["reviewer", "codex:bob"]);
    a.run_with(&["reviewer", "claude:alice"], "", &[("CCA_TOOL", "codex")]);
    wait_for("说明里能打开评审", secs(30), || peer.launcher().filter(|(_, d)| d["rv"] == obj! { "claude" => "codex" }));
    // 起的会话里的客户端收到的参数（起不起得来、接得上都经它看）
    let args_of = |ask: &Value, want: &str| {
        relay::join_gap();
        let got = peer.launch(&lsid, ask);
        assert_eq!((got["v"].i64(), got["ok"].as_bool()), (1, Some(true)), "{ask}：{got}");
        let sid = got["sid"].str().to_string();
        wait_for("新会话", secs(30), || peer.sessions().into_iter().find(|s| s["sid"].str() == sid));
        let (s, ch) = peer.attach(&sid);
        let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
        r.send(&frame(HELLO, &[1, 0, 0, 250, 0, 30]));
        r.until(|out| has(out, want));
        r.send(&frame(INPUT, b"exit 0\n"));
        assert!(has(r.until(|out| has(out, "<EXIT")), "<EXIT 0>"));
    };
    args_of(&with(&id, &digest, true.into()), &format!("args=['@{}', '--review', '--', '--model', 'opus']>", Device::KEY));
    args_of(&with(&id, &digest, false.into()), &format!("args=['@{}', '--', '--model', 'opus']>", Device::KEY));
    // 带着「协作」的模板：打开的是领队的（cca swarm 的参数里）
    args_of(&with(&tid, &tdigest, true.into()), "', '--review', '--']>");
    // 不是真假的：看不懂
    relay::join_gap();
    assert_eq!(refused(&peer.launch(&lsid, &with(&id, &digest, 1.into()))).0, "bad");

    // 电脑上（cca remote launch … --review，Mac 上的 App 用 --json）：起的会话一样带着
    wait_for("mac 上看得到能打开评审", secs(30), || far(obj! { "claude" => "codex" }));
    let r = c.run(&argv);
    assert_eq!(r.code, 0, "{r:?}");
    let mut v = relay::term_sized(&c, &["remote-attach", &parsed(&r.out)["id"].str()[..8]], 30, 200);
    v.expect(&regex::escape(&format!("args=['@{}', '--review', '--', '--model', 'opus']>", Device::KEY)));
    v.send("exit 0\n");
    assert_eq!(v.wait(), 0);
}

/// 账号的状态里以前的会话：内容简介 → 怎么续接（那一行的第 15 样：[会话的编号, 用哪个账号]；没有这一样的是空的）
fn past_of(st: &Value) -> BTreeMap<String, Vec<String>> {
    let row = |r: &Value| {
        let again = r.list().get(14).map(|x| x.list().iter().map(|v| v.str().to_string()).collect());
        (r.list()[12].str().to_string(), again.unwrap_or_default())
    };
    st["cost"]["sessions"].list().iter().map(row).collect()
}

/// 续接以前的会话（docs/dev/launch.md「在手机上续接会话」）：能操作的手机都能，没有另外的开关；只看的手机、电脑不能。手机从账号的状态里拿到会话的
/// 编号和原来的账号，请启动器接着它：文件夹、参数是这台机器照记录定的（三种工具各有各的写法），换一个账号也行；原来的账号没有了的要先选一个。
/// 续接不了的说为什么、一个会话都不起。改成只看以后编号、说明都没了；日志里不写是哪个会话
fn a_phone_resumes_a_session(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b, c) = (fx.device("box"), fx.device("phone"), fx.device("mac"));
    fx.machines(&[&a, &b, &c]);
    let peer = phone(&fx, &a, &b);
    let pid = peer.pid.clone();
    let mac = computer(&fx, &a, &c);
    // 这台机器上的账号：Claude 的 alice（Team 给的）和 dave，ChatGPT 的 bob，Gemini 的 carol；会话都走这台服务器
    fsx::write_json(a.cca.join("accounts.json"), &obj! { Device::KEY => "US-A", "dave(dave@example.com)" => "US-A" });
    fsx::write_json(a.cca.join("codex.json"), &obj! { "bob(bob@example.com)" => "US-A" });
    fsx::write_json(a.cca.join("agy.json"), &obj! { "carol(carol@example.com)" => "US-A" });
    let work = relay::work(&a);
    let (moved, nowhere) = (work.join("old"), Path::new(""));
    std::fs::create_dir(&moved).expect("建文件夹");
    // agy 的会话在哪个文件夹记在它的会话索引里：没有 sqlite3 读不了，那一个不续接
    let has_db = std::process::Command::new("sqlite3").arg("-version").output().is_ok_and(|o| o.status.success());
    let ids = ["a", "b", "c", "d", "e", "f"].map(|x| format!("{}-0000-4000-8000-000000000000", x.repeat(8)));
    let [login, colors, logs, left, away, lost] = &ids;
    relay::past_sessions(
        &a,
        &[
            Old { tool: "claude", id: login, who: "alice@example.com", dir: &work, topic: "修登录页" },
            Old {
                tool: "agy", id: colors, who: "carol@example.com", dir: if has_db { &work } else { nowhere }, topic: "改配色"
            },
            Old { tool: "codex", id: logs, who: "bob@example.com", dir: &work, topic: "查日志" },
            Old { tool: "claude", id: left, who: "erin@example.com", dir: &work, topic: "删掉的账号的" },
            Old { tool: "claude", id: away, who: "alice@example.com", dir: &moved, topic: "搬走了" },
            Old { tool: "agy", id: lost, who: "carol@example.com", dir: nowhere, topic: "没记在哪" },
        ],
    );

    // 只看的手机：知道这台电脑会这一样，会话都没有编号；启动器不接它，能操作的电脑也不因为这个接（以前的会话只列给手机看）
    a.ok(&["remote-allow", &pid, "view"]);
    assert_eq!(a.run(&["remote-launcher", "wanted"]).code, 1);
    relay::publish(&a);
    let st = wait_for("账号的状态", secs(30), || peer.status());
    assert_eq!((st["resume_launch"].i64(), st.get("resume").is_none()), (1, true), "{st}");
    let past = past_of(&st);
    assert!(past.len() == ids.len() && past.values().all(Vec::is_empty), "{st}");
    // 能操作的就能（配好的手机默认就是），不用另外打开什么；远程启动、远程管理还关着
    a.ok(&["remote-allow", &pid, "control"]);
    let team = fx.team.id.as_str();
    let show = a.ok(&["remote-allow", "--show", "phone"]);
    assert_eq!(first_cols(&show, 7), [pid.as_str(), "phone", "1", "control", "0", team, "0"]);
    assert_eq!(a.run(&["remote-launcher", "wanted"]).code, 0);
    for what in ["launch", "manage"] {
        assert_eq!(a.run(&["remote-launcher", "wanted", what]).code, 1, "{what}");
    }
    assert!(a.ok(&["remote-peers"]).contains("能续接以前的会话"));

    // 手机上：每个会话一个按配对算的编号，原来的账号还在的带着它的编号；会话 id、邮箱都不给
    relay::publish(&a);
    let st = wait_for("能操作以后的状态", secs(30), || peer.status().filter(|s| s["resume"].as_bool() == Some(true)));
    let acct = |name: &str| {
        let found = st["accounts"].list().iter().find(|x| x["name"].str() == name).map(|x| x["id"].str().to_string());
        found.unwrap_or_else(|| panic!("没有 {name}：{st}"))
    };
    let past = past_of(&st);
    let own = |topic: &str| past[topic].get(1).cloned();
    assert_eq!(
        (own("修登录页"), own("查日志"), own("改配色")),
        (Some(acct("alice")), Some(acct("bob")), Some(acct("carol"))),
        "{st}"
    );
    assert_eq!(own("删掉的账号的"), None, "原来的账号不在账号列表里了：只有会话的编号");
    let tags: BTreeSet<&str> = past.values().map(|x| x[0].as_str()).collect();
    assert!(tags.len() == ids.len() && tags.iter().all(|x| x.len() == 16), "{past:?}");
    assert!(ids.iter().all(|id| !st.compact().contains(id.as_str())) && !st.compact().contains("example.com"), "{st}");

    // 启动器的说明：能续接，起不了新的会话（没有模板、账号）
    let mut l = launcher(&a);
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher());
    assert_eq!(cols(&doc, &["rs", "launch", "t", "accounts"]), list![true, false, list![], list![]], "{doc}");
    assert!(doc.get("rv").is_none() && doc.get("m").is_none(), "{doc}");
    let ask = |topic: &str, account: Option<&str>| {
        let mut v = obj! { "v" => 1, "s" => past[topic][0].as_str(), "c" => 250, "r" => 30 };
        if let Some(x) = account {
            v.as_obj_mut().expect("对象").insert("a", x);
        }
        v
    };
    // 接着它起的会话：叫什么、客户端收到的参数、在哪个文件夹
    let resumed = |lsid: &str, ask: &Value, who: &str, args: &str| {
        relay::join_gap();
        let got = peer.launch(lsid, ask);
        assert_eq!((got["v"].i64(), got["ok"].as_bool()), (1, Some(true)), "{ask}：{got}");
        let sid = got["sid"].str().to_string();
        let row = wait_for("新会话", secs(30), || peer.sessions().into_iter().find(|s| s["sid"].str() == sid));
        assert_eq!(cols(&row, &["name", "cwd"]), list![who, "~/work"]);
        let (s, ch) = peer.attach(&sid);
        let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
        r.send(&frame(HELLO, &[1, 0, 0, 250, 0, 30]));
        r.until(|out| has(out, format!("args=[{args}]>")));
        r.send(&frame(INPUT, b"run /bin/sh -c pwd>pwd.txt\n"));
        r.until(|out| has(out, "<ran 0>"));
        assert_eq!(fsx::read_text(work.join("pwd.txt")).trim_end(), work.to_str().expect("UTF-8"));
        r.send(&frame(INPUT, b"exit 0\n"));
        assert!(has(r.until(|out| has(out, "<EXIT")), "<EXIT 0>"));
    };
    let no = |lsid: &str, ask: &Value| {
        relay::join_gap();
        let got = peer.launch(lsid, ask);
        (refused(&got).0, got["text"].str().to_string())
    };
    // 起的就是 cca resume：给工具什么参数由它定（Codex 是接着还是分叉一份，要登录以后才知道），三种工具一样
    let args = |id: &str, key: &str| format!("'resume', '{id}', '@{key}'");
    let by_alice = args(login, Device::KEY);
    let by_dave = |id: &str| args(id, "dave(dave@example.com)");
    // 不说用哪个账号：用它原来的
    resumed(&lsid, &ask("修登录页", None), "alice", &by_alice);
    resumed(&lsid, &ask("查日志", None), "bob", &args(logs, "bob(bob@example.com)"));
    if has_db {
        resumed(&lsid, &ask("改配色", None), "carol", &args(colors, "carol(carol@example.com)"));
    } else {
        resumed(&lsid, &ask("搬走了", Some(&acct("dave"))), "dave", &by_dave(away));
    }
    // 原来的账号没有了的，选了一个就行
    resumed(&lsid, &ask("删掉的账号的", Some(&acct("dave"))), "dave", &by_dave(left));
    // 一分钟最多起 4 个（和照模板起的算在一起）；换一个启动器接着测
    assert_eq!(no(&lsid, &ask("修登录页", None)).0, "rate");
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
    wait_for("旧的下线", secs(30), || peer.launcher().is_none().then_some(()));
    let mut l = launcher(&a);
    let (again, _) = wait_for("新的启动器", secs(30), || peer.launcher());
    assert_eq!(again, lsid, "重开的还是同一个编号");
    // 原来的账号还在，换一个也行
    resumed(&lsid, &ask("修登录页", Some(&acct("dave"))), "dave", &by_dave(login));

    // 续接不了的
    let no = |ask: &Value| no(&lsid, ask);
    // Team 不再分配、还没定删除还是保留的账号：手机上那一行记着（没允许远程管理：只有编号，不说是哪个 Team），硬要用它的不做；定了保留的照旧
    let dave = ident("dave@example.com");
    a.config_edit(|c| {
        c.insert("team_dropped", obj! { &dave => obj! { "team" => team, "name" => "测试组" } });
    });
    relay::publish(&a);
    let dropped = |st: &Value| -> Vec<(String, Value)> {
        let rows = st["accounts"].list().iter().filter(|x| x.get("dropped").is_some());
        rows.map(|x| (x["name"].str().to_string(), x["dropped"].clone())).collect()
    };
    let marked =
        wait_for("手机看到 dave 不再分配了", secs(30), || peer.status().map(|s| dropped(&s)).filter(|d| !d.is_empty()));
    let [(name, what)] = marked.as_slice() else { panic!("{marked:?}") };
    assert!(name == "dave" && what["id"].str().len() == 16 && what.as_obj().is_some_and(|o| o.len() == 1), "{marked:?}");
    let (code, text) = no(&ask("修登录页", Some(&acct("dave"))));
    assert!(code == "dropped" && text.contains("Team 不再分配"), "{code}：{text}");
    a.ok(&["team-dropped", "keep", "claude:dave@example.com"]);
    resumed(&lsid, &ask("删掉的账号的", Some(&acct("dave"))), "dave", &by_dave(left));
    let with = |topic: &str, more: &[(&str, Value)]| {
        let mut v = ask(topic, None);
        for (k, x) in more {
            v.as_obj_mut().expect("对象").insert(*k, x.clone());
        }
        v
    };
    assert_eq!(no(&ask("删掉的账号的", None)).0, "need_account");
    // 这台机器上没有这个账号；ChatGPT 的账号接不了 Claude Code 的会话
    assert_eq!(no(&ask("修登录页", Some("0123456789abcdef"))).0, "no_account");
    assert_eq!(no(&ask("修登录页", Some(&acct("bob")))).0, "no_account");
    assert_eq!(no(&with("修登录页", &[("s", "0123456789abcdef".into())])).0, "no_record");
    // 又说会话又说模板、带着开场白、说了在哪个文件夹（总是原来的那个）：看不懂
    assert_eq!(no(&with("修登录页", &[("t", "0123abcd".into()), ("h", "0123456789abcdef".into())])).0, "bad");
    assert_eq!(no(&with("修登录页", &[("l", "看看 README".into())])).0, "bad");
    assert_eq!(no(&with("修登录页", &[("d", "~/work".into())])).0, "bad");
    // 这台机器上还没选由谁评审
    assert_eq!(no(&with("修登录页", &[("rv", true.into())])).0, "no_reviewer");
    // 没允许远程启动：照模板的不起
    assert_eq!(no(&obj! { "v" => 1, "t" => "0123abcd", "h" => "0123456789abcdef", "c" => 80, "r" => 24 }).0, "denied");
    // 文件夹不在了、没记下在哪个文件夹
    std::fs::remove_dir(&moved).expect("删文件夹");
    let (code, text) = no(&ask("搬走了", None));
    assert!(code == "no_dir" && text.contains("~/work/old"), "{code}：{text}");
    let (code, text) = no(&ask("没记在哪", None));
    assert!(code == "no_dir" && text.contains("cca resume"), "{code}：{text}");
    // 还开着（这台机器的终端里）：两边会往同一份记录里写。当它的是一个真的进程：Linux 上辅助程序看 /proc（什么时候起来的要对得上），
    // macOS 上问假的 ps（一律说 T0）
    let started = if cfg!(target_os = "linux") { fleet::now() as i64 } else { fleet::t0_epoch() };
    let mut open = Cmd::new("/bin/sleep").arg("600").spawn().expect("起来");
    fleet::session(&a, &CliSession { pid: open.pid().into(), started, ..CliSession::default() });
    let (home, mark) = (a.acct(Device::KEY), format!("cli-{}.json", open.pid()));
    let live = obj! {
        "v" => 1, "tool" => "claude", "id" => Device::acct_ident(), "pid" => open.pid(), "usd" => 0.5, "now" => login.as_str(),
        "s" => obj! { login.as_str() => obj! { "b" => 0, "l" => 0.5 } },
    };
    fsx::write_json(home.join("live").join(&mark), &live);
    let (code, text) = no(&ask("修登录页", None));
    assert!(code == "running" && text.contains("还开着"), "{code}：{text}");
    assert_eq!(a.ok(&["remote-list", "--local"]), "", "续接不了的一个会话都没起");
    // 关掉了：又能续接
    open.stop().expect("停掉");
    std::fs::remove_file(home.join(&mark)).expect("删登记");
    resumed(&lsid, &ask("修登录页", None), "alice", &by_alice);

    // 能远程启动的电脑：说明里不说能续接，硬要续接的不做
    a.ok(&["remote-allow", &mac.pid, "launch", "on"]);
    let (mac_lsid, doc) = wait_for("给电脑的说明", secs(30), || mac.launcher());
    assert!(doc.get("rs").is_none(), "{doc}");
    let got = mac.launch(&mac_lsid, &ask("修登录页", None));
    assert!(refused(&got).0 == "denied" && got["text"].str().contains("续接"), "{got}");
    a.ok(&["remote-allow", &mac.pid, "launch", "off"]);
    // 手机改成只看：它那一份里没有编号了；没有要启动器接着的了，它自己退出
    a.ok(&["remote-allow", &pid, "view"]);
    relay::publish(&a);
    let st = wait_for("只看以后的状态", secs(30), || peer.status().filter(|s| s.get("resume").is_none()));
    assert!(past_of(&st).values().all(Vec::is_empty), "{st}");
    assert_eq!(l.wait(secs(20)), 0);

    // 日志：哪台手机、续接、起没起成；不写是哪个会话
    let log = log_of(&a);
    for code in ["rate", "dropped", "need_account", "no_account", "no_record", "bad", "no_reviewer", "denied", "no_dir", "running"]
    {
        assert!(log.contains(&format!("没起（{code}）")), "{code}：{log}");
    }
    assert!(log.contains("phone") && log.contains("续接以前的会话") && log.contains("起了会话"), "{log}");
    assert!(ids.iter().all(|id| !log.contains(id.as_str())) && past.keys().all(|topic| !log.contains(topic.as_str())), "{log}");
}

fn machine(a: &Device, b: &Device) -> String {
    let mut p = Popen::spawn(&mut relay::helper_cmd(a, &["remote-pair-show"]));
    let line = p.out_line();
    let code = line.split_whitespace().nth(1).expect("配对码").to_lowercase().replace('-', " ");
    let r = b.run_with(&["remote-pair-join"], &format!("{code}\n"), &[]);
    assert_eq!((r.code, r.out.trim_end()), (0, a.name.as_str()), "{}", r.err);
    let (rc, out, said) = p.communicate(secs(60));
    assert_eq!((rc, out), (0, format!("peer {}\n", b.name)), "{said}");
    let show = a.ok(&["remote-allow", "--show", &b.name]);
    show.split('\t').next().expect("配对编号").to_string()
}

/// b 上问一次配对过的机器上的会话和启动器（remote-list --json）；服务器按设备限流（每 2 秒 1 次、最多攒 30 次）：等的时候隔 1 秒问一次
fn far_doc(b: &Device, ready: impl Fn(&Value) -> bool) -> Option<Value> {
    let doc = parsed(&b.ok(&["remote-list", "--json"]));
    if ready(&doc) {
        return Some(doc);
    }
    std::thread::sleep(Duration::from_secs(1));
    None
}

/// 配对过的电脑（cca remote launch；Mac 上的 cca App 用 --json）照这台机器上的模板新建会话：2026-11-27 起不只手机（3.7.6 只给手机）。
/// 列出能用的模板、不在终端里不起、给 App 的 --json（起好了等它登记上，说是哪个会话；窗口大小、开场白照它说的）、终端里起好接进去、
/// 那台机器不起时说原因（另记一条 fail 事件）、关掉以后起不了
fn a_machine_launches_a_session(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("mac"));
    fx.machines(&[&a, &b]);
    let pid = machine(&a, &b);
    let work = relay::work(&a);
    let (id, digest) = template(&a, "修 bug", work.to_str().expect("UTF-8"), &["--model", "opus"]);
    // 不是手机也能打开（要能看和操作：显示配对码的这一头默认就是）
    assert_eq!(a.ok(&["remote-allow", &pid, "launch", "on"]), "mac\n");
    assert_eq!(
        first_cols(&a.ok(&["remote-allow", "--show", "mac"]), 7),
        [pid.as_str(), "mac", "0", "control", "1", fx.team.id.as_str(), "0"]
    );
    // 远程管理只给手机
    let r = a.run(&["remote-allow", &pid, "manage", "on"]);
    assert!(r.code != 0 && r.err.contains("不是手机"), "{r:?}");
    let mut l = launcher(&a);

    // mac 上列出来的：box 的启动器（不算会话）和它的模板；账号是 mac 上的名字
    let doc = wait_for("mac 看得到 box 的启动器", secs(30), || {
        far_doc(&b, |d| d["peer_launchers"].list().iter().any(|l| !l["templates"].list().is_empty()))
    });
    let ls = doc["peer_launchers"].list();
    assert_eq!(ls.len(), 1, "{doc}");
    assert_eq!(cols(&ls[0], &["peer", "machine", "state", "more"]), list![pid.as_str(), "box", "ok", 0]);
    assert_eq!(ls[0]["id"].str().len(), 32, "{doc}");
    let row = &ls[0]["templates"].list()[0];
    assert_eq!(
        cols(row, &["id", "digest", "name", "tool", "account", "host_account", "dir", "args", "line"]),
        list![id.as_str(), digest.as_str(), "修 bug", "claude", "alice", "alice", "~/work", "--model opus", true]
    );
    // 能挑的账号（3.7.10 起）：box 上走这台服务器的 alice；名字是 mac 上的（mac 也有 alice），编号按配对算的
    let accts = ls[0]["accounts"].list();
    assert_eq!(accts.len(), 1, "{doc}");
    assert_eq!(cols(&accts[0], &["tool", "name", "host_name"]), list!["claude", "alice", "alice"]);
    let alice = accts[0]["id"].str().to_string();
    assert_eq!(alice.len(), 16, "{doc}");
    assert!(doc["sessions"].list().is_empty(), "启动器不算会话：{doc}");
    let r = b.run(&["remote-launch"]);
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, format!("box  {id}  修 bug  claude  alice  ~/work  --model opus\n").as_str()),
        "{}",
        r.err
    );

    // 起之前先查的：不在终端里（起了接不进去）、开场白不对、没有这台机器、没有这个模板：什么都不起
    let r = b.run(&["remote-launch", "box", "修 bug"]);
    assert!(r.code == 69 && r.err.contains("要在终端里运行"), "{r:?}");
    let r = b.run(&["remote-launch", "box", "修 bug", "--json", "--line", "a\nb"]);
    assert!(r.code == 64 && r.err.contains("控制字符"), "{r:?}");
    let r = b.run(&["remote-launch", "nobox", "修 bug", "--json"]);
    assert!(r.code == 65 && r.err.contains("没有叫「nobox」的配对"), "{r:?}");
    let r = b.run(&["remote-launch", "没有这个", "--json"]);
    assert!(r.code == 65 && r.err.contains("没有叫「没有这个」的模板"), "{r:?}");
    let r = b.run(&["remote-launch", "box", "修 bug", "--json", "--account", "nobody"]);
    assert!(r.code == 65 && r.err.contains("能挑的账号里没有「nobody」（能挑：alice）"), "{r:?}");
    assert_eq!(log_of(&a), "", "一个都没起");

    // 界面 App 的：--json，窗口大小、开场白、看到的摘要、挑的账号（编号）照它说的；起好了等它登记上，stdout 是新会话（remote list --json
    // 里它那一项）
    let events = b.home.join("ev.jsonl");
    let ev = events.to_str().expect("UTF-8");
    let argv = [
        "remote-launch",
        "box",
        &id,
        "--json",
        "--size",
        "200x30",
        "--line",
        "你好 world",
        "--digest",
        &digest,
        "--account",
        &alice,
    ];
    let r = b.run_with(&argv, "", &[("CCA_EVENTS", ev)]);
    assert_eq!(r.code, 0, "{r:?}");
    let got = parsed(&r.out);
    assert_eq!(cols(&got, &["version", "kind"]), list![1, "remote_launch"]);
    let sid = got["id"].str().to_string();
    assert!(sid.len() == 32 && sid.bytes().all(|c| c.is_ascii_hexdigit()), "{got}");
    assert_eq!(
        cols(&got["session"], &["id", "where", "peer", "machine", "tool", "name", "cwd", "state", "access"]),
        list![sid.as_str(), "peer", pid.as_str(), "box", "claude", "alice", "~/work", "ok", "control"]
    );
    assert_eq!(fsx::try_read_text(&events).unwrap_or_default(), "", "成了不记 fail 事件");
    let log = log_of(&a);
    assert!(log.contains("mac") && log.contains("修 bug") && log.contains(&format!("起了会话 {}", &sid[..8])), "{log}");
    assert!(!log.contains("你好"), "{log}");
    // 接进去看：客户端拿到的参数里有开场白，窗口是 App 说的大小
    let mut v = relay::term_sized(&b, &["remote-attach", &sid[..8]], 30, 200);
    let want =
        format!("200 leader=True ctty=True tty=True args=['@{}', '--', '--model', 'opus', '--', '你好 world']>", Device::KEY);
    v.expect(&regex::escape(&want));
    v.send("exit 5\n");
    assert_eq!(v.wait(), 5);

    // 终端里：起好了接进去（大小是这个终端的），会话结束时退出码是它的；能挑的只有一个账号时不用 --account
    relay::join_gap();
    let mut v = relay::term(&b, &["remote-launch", "box", "修 bug"]);
    v.expect("正在「box」上用模板「修 bug」新建会话");
    v.expect("<ready 24 80 ");
    v.send("say from-the-mac\n");
    v.expect("<from-the-mac>");
    v.send("exit 4\n");
    assert_eq!(v.wait(), 4);
    v.expect("会话已经结束（退出码 4）");

    // 那台机器不起（App 看到的模板后来改过了）：退出码 67，说原因；App 的另记一条 fail 事件
    relay::join_gap();
    let r = b.run_with(&["remote-launch", "box", &id, "--json", "--digest", "0000000000000000"], "", &[("CCA_EVENTS", ev)]);
    assert!(r.code == 67 && r.err.contains("没起成：模板在那台机器上改过了"), "{r:?}");
    assert_eq!(r.out, "");
    let evs = fsx::read_text(&events);
    let fail = parsed(evs.lines().last().expect("记了一条"));
    assert_eq!(cols(&fail, &["v", "ev", "code"]), list![1, "fail", "error"], "{evs}");
    assert!(fail["message"].str().contains("模板在那台机器上改过了"), "{fail}");
    assert!(log_of(&a).contains("没起（changed）"), "{}", log_of(&a));

    // 关掉：启动器自己退出（没有允许的了），mac 上列不出来、起不了
    assert_eq!(a.ok(&["remote-allow", &pid, "launch", "off"]), "mac\n");
    assert_eq!(l.wait(secs(20)), 0);
    wait_for("mac 上没有 box 的启动器了", secs(30), || far_doc(&b, |d| d["peer_launchers"].list().is_empty()));
    let r = b.run(&["remote-launch", "box", "修 bug", "--json"]);
    assert!(r.code == 65 && r.err.contains("「box」现在没让这台机器远程启动会话"), "{r:?}");
}

/// 配对过的电脑照没写文件夹的模板起（docs/dev/launch.md「在哪个文件夹里启动」）：`remote-projects` 列出那台机器上能选的（`--json` 给 App），起的时候
/// `--dir` 写路径或者名字；没写的在终端里问，给 App 的那种不问、说要加上。对不上的不起
fn a_machine_picks_a_project(t: &mut Ctx) {
    let fx = Base::new(t);
    let (mut a, b) = (fx.device("box"), fx.device("mac"));
    a.env.insert("CCA_HEADLESS_LINGER".into(), "0.1".into());
    fx.machines(&[&a, &b]);
    let pid = machine(&a, &b);
    let work = relay::work(&a);
    for p in ["api/.git", "docs", "group/api/.git"] {
        std::fs::create_dir_all(work.join(p)).expect("建文件夹");
    }
    a.ok(&["remote-dirs", "add", work.to_str().expect("UTF-8")]);
    let (id, _) = template(&a, "修 bug", "", &[]);
    template(&a, "写文档", work.join("docs").to_str().expect("UTF-8"), &[]);
    a.ok(&["remote-allow", &pid, "launch", "on"]);
    let mut l = launcher(&a);
    let doc = wait_for("mac 看得到 box 的模板", secs(30), || {
        far_doc(&b, |d| d["peer_launchers"].list().iter().any(|l| l["templates"].list().len() == 2))
    });
    let rows = doc["peer_launchers"].list()[0]["templates"].list();
    assert_eq!(cols(&rows[0], &["id", "dir", "pick"]), list![id.as_str(), "启动时选项目", true], "{doc}");
    assert_eq!(cols(&rows[1], &["dir", "pick"]), list!["~/work/docs", false], "{doc}");
    let r = b.run(&["remote-launch"]);
    assert!(r.out.contains("修 bug  claude  alice  启动时选项目") && r.err.contains("cca remote projects"), "{r:?}");

    // 有哪些项目：一行一个；给 App 的另说是哪台机器、授权目录是哪几个
    let dirs = ["~/work", "~/work/api", "~/work/docs", "~/work/group", "~/work/group/api"];
    let r = b.run(&["remote-projects"]);
    assert_eq!((r.code, r.out.lines().collect::<Vec<_>>()), (0, dirs.to_vec()), "{}", r.err);
    relay::join_gap();
    let r = b.run(&["remote-projects", "box", "--json"]);
    let want = obj! {
        "version" => 1, "kind" => "remote_projects", "peer" => pid.as_str(), "machine" => "box", "roots" => list!["~/work"],
        "dirs" => dirs.to_vec(), "recent" => 0, "more" => 0, "partial" => false
    };
    assert_eq!((r.code, parsed(&r.out)), (0, want), "{}", r.err);

    // 不起的：没说选哪个、写了文件夹的又说一个、名字对上了几个、没有这个名字、不在授权目录里的（那台机器说的）
    for (more, code, why) in [
        (vec!["修 bug"], 64, "启动时要选项目"),
        (vec!["写文档", "--dir", "~/work/api"], 64, "写好了在哪个文件夹启动"),
        (vec!["修 bug", "--dir", "api"], 64, "有 2 个项目叫「api」"),
        (vec!["修 bug", "--dir", "没有这个"], 65, "没有叫「没有这个」的项目"),
        (vec!["修 bug", "--dir", "/usr"], 67, "没起成：选的文件夹不在那台机器的授权目录里"),
    ] {
        relay::join_gap();
        let r = b.run(&[&["remote-launch", "box"], more.as_slice(), &["--json"]].concat());
        assert!(r.code == code && r.err.contains(why) && r.out.is_empty(), "{more:?}：{r:?}");
    }
    assert_eq!(a.ok(&["remote-list", "--local"]), "", "一个都没起");
    // 写名字：对得上一个的那一个
    relay::join_gap();
    let r = b.run(&["remote-launch", "box", "修 bug", "--json", "--dir", "group/api"]);
    assert_eq!(r.code, 0, "{r:?}");
    let got = parsed(&r.out);
    assert_eq!(cols(&got["session"], &["name", "cwd"]), list!["alice", "~/work/group/api"], "{got}");

    // 终端里没写：列出来问，输入名字的一部分（对得上几个就在这几个里接着问）或者编号；回车是不启动
    relay::join_gap();
    let mut v = relay::term(&b, &["remote-launch", "box", "修 bug"]);
    v.expect("在「box」上的哪个项目里启动");
    v.expect("5. ~/work/group/api");
    v.send("api\n");
    v.expect("2. ~/work/group/api");
    v.send("1\n");
    v.expect("正在「box」上用模板「修 bug」在 ~/work/api 里新建会话");
    v.expect("<ready 24 80 ");
    v.send("exit 0\n");
    assert_eq!(v.wait(), 0);
    relay::join_gap();
    let mut v = relay::term(&b, &["remote-launch", "box", "修 bug"]);
    v.expect("回车不启动");
    v.send("\n");
    v.expect("没有启动");
    assert_eq!(v.wait(), 1);
    end_sessions(&a);
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
}

/// [`share_an_exit`] 加的账号
const BOB: &str = "副号(bob@example.com)";

/// box 上再加一个账号「副号」，和 alice 用同一个节点 node；打开启动前的检查（默认关着，测试的环境里整个关掉）：用哪一个起都要先问
fn share_an_exit(a: &mut Device, node: &str) {
    a.env.remove("CCA_RISK");
    let table = a.cca.join("accounts.json");
    let mut tab = fsx::read_json(&table);
    for (key, uid) in [(Device::KEY, "uuid-alice"), (BOB, "uuid-bob")] {
        tab.as_obj_mut().expect("账号表").insert(key, node);
        a.login_as(Some(uid), key);
    }
    fsx::write_json(&table, &tab);
    a.ok(&["risk", "set", "intercept", "on"]);
    a.env.insert("CCA_HEADLESS_LINGER".into(), "0.1".into());
}

/// a 上开着的会话都结束、等它们收场（没人接着的那些：用例完了不留下进程）
fn end_sessions(a: &Device) {
    wait_for("会话都收场", secs(20), || {
        let doc = parsed(&a.ok(&["remote-list", "--local", "--json"]));
        for s in doc["sessions"].list() {
            a.run(&["remote-end", &s["id"].str()[..8]]);
        }
        doc["sessions"].list().is_empty().then_some(())
    });
}

/// 手机请启动器起一个（req），发现了风险的照样启动：问到的那一样选第 pick(标题) 种，带着它给的授权再说一次。给出问了哪几样（最多 most 样）、
/// 起来的会话的编号
fn launch_anyway(peer: &SpecPeer, lsid: &str, req: &Value, most: usize, pick: impl Fn(&str) -> usize) -> (Vec<String>, String) {
    let (mut asked, mut req) = (Vec::new(), req.clone());
    loop {
        relay::join_gap();
        let got = peer.launch(lsid, &req);
        if got["ok"].as_bool() == Some(true) {
            return (asked, got["sid"].str().to_string());
        }
        assert_eq!(refused(&got).0, "risk_confirm", "{req}：{got}");
        let title = got["risk"]["title"].str();
        let g = got["risk"]["choices"].list()[pick(title)]["grant"].str();
        asked.push(title.to_string());
        assert!(asked.len() <= most, "来回问：{asked:?}");
        let visible = g.bytes().all(|b| (0x21..=0x7e).contains(&b));
        assert!(visible && g.len() <= 160 && g.starts_with("risk_conflict"), "手机上只有这样的才带得回去：{g}");
        req.as_obj_mut().expect("对象").insert("g", g);
    }
}

/// 那台机器启动前的检查发现了可以照样启动的风险：哪一头起的都先问，选了照样启动的带着它给的授权再说一次。这里连着两样：两个账号共用
/// 一个节点（节点的名字里有中文、空格、逗号、emoji），又刚在这个项目里换过账号。手机每次只带回最后选的那一项；终端里当场问；给界面 App 的
/// --json 记一条 consent 事件（字段和契约测试里 App 认的那一份一样），App 问好了带着 CCA_GRANT 重跑
fn a_risky_launch_asks_first(t: &mut Ctx) {
    const ASKED: [&str; 2] = ["两个账号共用一个出口", "这个项目刚换过账号"];
    let fx = Base::new(t);
    let (mut a, b, c) = (fx.device("box"), fx.device("mac"), fx.device("phone"));
    share_an_exit(&mut a, "美国 01, 备用 🇺🇸");
    fx.machines(&[&a, &b, &c]);
    // alice 刚在模板的文件夹里用完，接着要用「副号」起
    let work = relay::work(&a);
    std::fs::create_dir_all(work.join(".git")).expect("建 .git");
    for what in ["start", "end"] {
        let r = kit::sandbox::ran(&mut relay::helper_cmd(&a, &["risk-record", what, Device::KEY]));
        assert_eq!(r.code, 0, "{r:?}");
    }
    let (id, digest) = template(&a, "修 bug", work.to_str().expect("UTF-8"), &[]);
    let (peer, pid) = (phone(&fx, &a, &c), machine(&a, &b));
    for p in [&peer.pid, &pid] {
        a.ok(&["remote-allow", p, "launch", "on"]);
    }
    let mut l = launcher(&a);
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher().filter(|(_, d)| d["accounts"].list().len() == 2));
    let bob = account_id(&doc, "副号");
    wait_for("mac 看得到 box 的启动器", secs(30), || {
        far_doc(&b, |d| d["peer_launchers"].list().iter().any(|l| l["accounts"].list().len() == 2))
    });
    let started = || log_of(&a).matches("起了会话").count();

    // 手机上起一个，头一种照样启动的都选：起好以前问了哪几样
    let from_phone = || launch_anyway(&peer, &lsid, &ask_as(&id, &digest, None, &bob), ASKED.len(), |_| 0).0;
    assert_eq!(from_phone(), ASKED);

    // 终端里：当场问，回车是不启动；照样启动的接着问下一样，都同意了就起、接进去
    let argv = ["remote-launch", "box", "修 bug", "--account", "副号"];
    let before = started();
    relay::join_gap();
    let mut v = relay::term(&b, &argv);
    v.expect(ASKED[0]);
    v.expect("1. 这次照样启动\r\n    2. 不启动\r\n  输入编号（回车是 2）：");
    v.send("\n");
    assert_eq!((v.wait(), started()), (1, before));
    v.expect("没有启动");
    relay::join_gap();
    let mut v = relay::term(&b, &argv);
    v.expect("（回车是 2）：");
    relay::join_gap();
    v.send("1\n");
    v.expect(ASKED[1]);
    v.expect("（回车是 3）：");
    relay::join_gap();
    v.send("1\n");
    v.expect("<ready 24 80 ");
    v.send("exit 4\n");
    assert_eq!((v.wait(), started()), (4, before + 1));

    // 界面 App 的：一次问一样，记下事件就退出，什么都不起；第二次只问新的那一样。后一样选「以后不再问」
    let events = b.home.join("ev.jsonl");
    let ev = events.to_str().expect("UTF-8");
    let argv = ["remote-launch", "box", &id, "--json", "--account", "副号"];
    let evs = || -> Vec<Value> { fsx::read_text(&events).lines().map(parsed).collect() };
    let keys = |v: &Value| v.obj().keys().map(str::to_string).collect::<Vec<_>>();
    let sample = fsx::read_text(kit::harness::repo().join("macos/Tests/Fixtures/events_remote_launch.jsonl"));
    let sample: Vec<Vec<String>> = sample.lines().map(|l| keys(&parsed(l))).collect();
    let mut grants: Vec<String> = Vec::new();
    for title in ASKED {
        relay::join_gap();
        let _ = std::fs::remove_file(&events);
        let r = b.run_with(&argv, "", &[("CCA_EVENTS", ev), ("CCA_GRANT", &grants.join(","))]);
        assert!(r.code == 2 && r.out.is_empty() && r.err.contains("没有启动，要你先确认"), "{r:?}");
        let evs = evs();
        assert_eq!(evs.iter().map(keys).collect::<Vec<_>>(), sample, "字段和 App 的契约测试用的那一份一样：{evs:?}");
        let ask = &evs[0];
        assert_has(
            ask,
            obj! { "ev" => "consent", "item" => "risk_conflict", "title" => title, "severity" => "warn", "default" => "no" },
            title,
        );
        assert_eq!(ask["grant"].str(), format!("risk_conflict:{}", ask["scope"].str()));
        let ways: Vec<&str> = ask["choices"].list().iter().map(|c| c["grant"].str()).collect();
        assert!(
            ways[0] == ask["grant"].str() && ways.iter().all(|g| !g.contains(',') && !grants.contains(&g.to_string())),
            "{ways:?}"
        );
        grants.push(ways[ways.len() - 1].to_string());
    }
    assert!(grants[1].starts_with("risk_conflict.mute:"), "{grants:?}");
    assert_eq!(started(), before + 1);
    relay::join_gap();
    let r = b.run_with(&argv, "", &[("CCA_GRANT", &grants.join(","))]);
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(cols(&parsed(&r.out), &["version", "kind"]), list![1, "remote_launch"]);
    assert_eq!(started(), before + 2);
    // 那台机器记下来了：这个项目换账号不再问，别的照问
    assert_eq!(from_phone(), ASKED[..1]);
    end_sessions(&a);
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
}

/// 那台机器开着启动前的检查，手机用别的账号续接 Claude Code 的对话：同照模板起的，先问，最后一样是「要继续的是另一个账号的对话」。选复制一份再
/// 继续的，启动器先复制好去掉原账号标识的那一份、起的是它，原来的不动；选直接继续的照旧交给 cca resume
fn a_risky_resume_asks_first(t: &mut Ctx) {
    const ASKED: [&str; 2] = ["两个账号共用一个出口", "要继续的是另一个账号的对话"];
    let fx = Base::new(t);
    let (mut a, b) = (fx.device("box"), fx.device("phone"));
    share_an_exit(&mut a, "US-A");
    fx.machines(&[&a, &b]);
    let peer = phone(&fx, &a, &b);
    let id = "aaaaaaaa-0000-4000-8000-000000000000";
    relay::past_sessions(&a, &[Old { tool: "claude", id, who: "alice@example.com", dir: &relay::work(&a), topic: "修登录页" }]);
    // 会话记录里写着它是 alice 的；各个账号的 projects 都指着共享的那一份（真的 cca 就这样）
    let projects = a.home.join(".claude/projects");
    std::os::unix::fs::symlink(&projects, a.acct(BOB).join("claude/projects")).expect("建链接");
    let project = std::fs::read_dir(&projects).expect("列得出来").next().expect("有一个").expect("读得出来").path();
    let record = project.join(format!("{id}.jsonl"));
    let owner = obj! { "type" => "session-owner", "accountUuid" => "uuid-alice", "organizationUuid" => "org-1", "sessionId" => id };
    let was = fsx::read_text(&record) + &owner.compact() + "\n";
    fsx::write(&record, &was);
    let copies = || -> Vec<String> {
        let names = std::fs::read_dir(&project).expect("列得出来").map(|e| e.expect("读得出来").file_name());
        let names = names.map(|n| n.to_str().expect("UTF-8").trim_end_matches(".jsonl").to_string());
        names.filter(|n| n != id).collect()
    };

    relay::publish(&a);
    let st = wait_for("账号的状态", secs(30), || peer.status().filter(|s| s["resume"].as_bool() == Some(true)));
    let bob = st["accounts"].list().iter().find(|x| x["name"].str() == "副号").expect("有「副号」")["id"].str();
    let req = obj! { "v" => 1, "s" => past_of(&st)["修登录页"][0].as_str(), "c" => 250, "r" => 30, "a" => bob };
    let mut l = launcher(&a);
    let (lsid, _) = wait_for("启动器的说明", secs(30), || peer.launcher());
    // 最后那一样选第 nth 种：问了哪几样、起来的会话收到的参数对不对
    let resumed = |nth: usize, args: &dyn Fn() -> String| {
        let (asked, sid) = launch_anyway(&peer, &lsid, &req, ASKED.len(), |title| if title == ASKED[1] { nth } else { 0 });
        assert_eq!(asked, ASKED);
        wait_for("新会话", secs(30), || peer.sessions().into_iter().find(|s| s["sid"].str() == sid));
        let (s, ch) = peer.attach(&sid);
        let mut r = Reader::new(s, ch.expect("握手：宿主的证明对得上"));
        r.send(&frame(HELLO, &[1, 0, 0, 250, 0, 30]));
        let args = args();
        r.until(|out| has(out, format!("args=[{args}]>")));
        r.send(&frame(INPUT, b"exit 0\n"));
        r.until(|out| has(out, "<EXIT"));
    };
    resumed(1, &|| format!("'resume', '{id}', '@{BOB}'"));
    assert_eq!(copies(), Vec::<String>::new(), "启动器自己不复制：起来的 cca 照平常的来");
    resumed(0, &|| {
        let made = copies();
        let [copy] = made.as_slice() else { panic!("复制了一份：{made:?}") };
        let text = fsx::read_text(project.join(format!("{copy}.jsonl")));
        assert!(text.contains(copy.as_str()) && !text.contains("uuid-alice") && !text.contains(id), "{text}");
        format!("'@{BOB}', '--', '--resume', '{copy}'")
    });
    assert_eq!(fsx::read_text(&record), was, "原来的不动");
    end_sessions(&a);
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
}

/// 同意得快的：带着授权再来时离上一次接进去不到 3 秒（launch.rs 的 JOIN_GAP，这里照真的来），启动器回 rate；这一头等够了自己再说一次，
/// 不说「起得太勤了」
fn a_quick_yes_waits_for_the_launcher(t: &mut Ctx) {
    let fx = Base::new(t);
    let (mut a, b) = (fx.device("box"), fx.device("mac"));
    share_an_exit(&mut a, "US-A");
    fx.machines(&[&a, &b]);
    let pid = machine(&a, &b);
    let (id, _) = template(&a, "工作", relay::work(&a).to_str().expect("UTF-8"), &[]);
    a.ok(&["remote-allow", &pid, "launch", "on"]);
    let mut cmd = relay::helper_cmd(&a, &["remote-launcher", "serve"]);
    let mut l = Popen::spawn(cmd.env("CCA_SELF", relay::client(&a)));
    wait_for("mac 看得到 box 的启动器", secs(30), || {
        far_doc(&b, |d| d["peer_launchers"].list().iter().any(|l| l["accounts"].list().len() == 2))
    });
    let events = b.home.join("ev.jsonl");
    let argv = ["remote-launch", "box", &id, "--json", "--account", "副号"];
    let r = b.run_with(&argv, "", &[("CCA_EVENTS", events.to_str().expect("UTF-8"))]);
    assert_eq!(r.code, 2, "{r:?}");
    let ev = parsed(fsx::read_text(&events).lines().next().expect("记了一条"));
    let r = b.run_with(&argv, "", &[("CCA_GRANT", ev["grant"].str())]);
    assert_eq!(r.code, 0, "{r:?}");
    let log = log_of(&a);
    let turns: Vec<&str> = log.lines().map(|l| l.rsplit("  ").next().unwrap_or(l)).collect();
    assert!(matches!(turns[..], ["没起（risk_confirm）", "没起（rate）", last] if last.starts_with("起了会话")), "{log}");
    end_sessions(&a);
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);
}

/// 远程管理用的假 cca（[`a_phone_manages_the_host`]）：参数、CCA_GRANT、这一条的事件文件（只记后缀：一条命令一个）记进 ~/manage.log；
/// 照参数写事件、退出码（和 bash 的 consent、gui_fail 写的一个样子）
/// 远程管理（docs/dev/launch.md「远程管理」）：只给看和操作都让的手机；启动器替它在这台机器上运行 cca 的命令（查用量、统计折合金额、
/// 开关远程会话和状态栏里的本次金额、改别名、恢复默认别名、排序、重置额度），账号只认它看得到的、用按配对算的编号；要同意的照 consent 事件把那句话交给手机（邮箱、地址
/// 去掉），手机同意了再来一次时启动器自己算出 CCA_GRANT 的范围；同一时间只做一样，跑得久的先回 pending；只让远程管理的手机起不了会话
fn a_phone_manages_the_host(t: &mut Ctx) {
    let fx = Base::new(t);
    let (mut a, b) = (fx.device("box"), fx.device("phone"));
    fx.machines(&[&a, &b]);
    // 恢复默认别名要的：box 在两个 Team 里，都给 alice 起了别名（先加入的「测试组」的服务器中转会话；「设计组」的服务器这里用不上）
    let t2 = Team::named(&fx.d, "设计组", "root2", &"11".repeat(16));
    let pins = [fx.pin.as_str()];
    a.set_doc(&fx.team, &fx.team.doc(&fx.url(), &pins, &obj! { "aliases" => obj! { "alice@example.com" => "测试-1" } }));
    let far = "https://127.0.0.1:9";
    a.join_with(&t2, far, &pins, Some(&t2.doc(far, &pins, &obj! { "aliases" => obj! { "alice@example.com" => "设计-1" } })), None);
    let peer = phone(&fx, &a, &b);
    let pid = peer.pid.clone();
    fsx::write(a.cca.join("codex.json"), r#"{"bob@example.com": "US-A"}"#);
    let mlog = a.home.join("manage.log");
    let said = || fsx::try_read_text(&mlog).unwrap_or_default();

    // 只给看和操作都让的手机（电脑：a_machine_launches_a_session 里说不行）
    a.ok(&["remote-allow", &pid, "view"]);
    let r = a.run(&["remote-allow", &pid, "manage", "on"]);
    assert!(r.code != 0 && r.err.contains("先让它能看和操作"), "{r:?}");
    a.ok(&["remote-allow", &pid, "control"]);
    assert_eq!(a.ok(&["remote-allow", &pid, "manage", "on"]), "phone\n");
    assert_eq!(
        first_cols(&a.ok(&["remote-allow", "--show", "phone"]), 7),
        [pid.as_str(), "phone", "1", "control", "0", fx.team.id.as_str(), "1"]
    );
    // 启动器要接着它（远程启动没开也要）；bash 分开说两样
    assert_eq!(a.run(&["remote-launcher", "wanted"]).code, 0);
    assert_eq!(a.run(&["remote-launcher", "wanted", "launch"]).code, 1);
    assert_eq!(a.run(&["remote-launcher", "wanted", "manage"]).code, 0);
    let list_doc = parsed(&a.ok(&["remote-list", "--local", "--json"]));
    let row = &list_doc["peers"].list()[0];
    assert_eq!((row["manage"].as_bool(), row["launch"].as_bool()), (Some(true), Some(false)), "{row}");
    assert_eq!(list_doc["launcher"]["peers"].i64(), 0, "launcher.peers 只数能远程启动的");
    assert!(a.ok(&["remote-peers"]).contains("能在手机上管理这台机器"));
    assert!(a.ok(&["remote-launcher"]).contains("远程管理开着：1 台手机"));

    // 说明：只让远程管理的那一份不带模板、账号，说不能远程启动、能远程管理
    let mut l = relay::manager(&a);
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher());
    assert!(doc["t"].list().is_empty() && doc["accounts"].list().is_empty(), "{doc}");
    assert_eq!((doc["launch"].as_bool(), doc["m"].as_bool(), doc["more"].i64()), (Some(false), Some(true), 0), "{doc}");
    // 账号的编号：手机从账号的状态里拿（和说明里能挑的账号同一个编号）；这里打开远程启动、加两个模板，从说明里拿
    let work = relay::work(&a);
    let (id, digest) = template_for(&a, "claude", "c", work.to_str().expect("UTF-8"), &[]);
    template_for(&a, "codex", "x", work.to_str().expect("UTF-8"), &[]);
    a.ok(&["remote-allow", &pid, "launch", "on"]);
    let (_, doc) =
        wait_for("能远程启动以后的说明", secs(30), || peer.launcher().filter(|(_, d)| d["accounts"].list().len() == 2));
    assert!(doc.get("launch").is_none() && doc["m"].as_bool() == Some(true), "能远程启动的那一份和原来一样，多一个 m：{doc}");
    let (alice, bob) = (account_id(&doc, "alice"), account_id(&doc, "bob"));
    let ask = |op: Value| {
        let got = peer.manage(&lsid, &op);
        relay::join_gap();
        got
    };
    let ok = |got: &Value| got["v"].i64() == 1 && got["ok"].as_bool() == Some(true) && got.get("pending").is_none();

    // 查用量：这台手机看得到的官方账号，一个工具一条命令、各用各的事件文件；完了放一轮账号的状态
    let got = ask(obj! { "v" => 1, "op" => "usage" });
    assert!(ok(&got), "{got}");
    let log = said();
    assert!(log.contains("usage alice(alice@example.com) --json |grant= |events=0\n"), "{log}");
    assert!(log.contains("codex usage bob@example.com --json |grant= |events=1\n"), "{log}");
    assert!(!log.contains("agy "), "没有 Antigravity 账号：不查");
    wait_for("放了一轮账号的状态", secs(20), || said().contains("_remote-status").then_some(()));
    assert!(ok(&ask(obj! { "v" => 1, "op" => "usage", "a" => alice.as_str() })));
    assert!(said().contains("\nusage alice(alice@example.com) --json |grant= |events=0\n"));
    // 改别名（空的是去掉别名）、排序（看得到的那几个的新先后）、开关远程会话和状态栏里的本次金额
    assert!(ok(&ask(obj! { "v" => 1, "op" => "rename", "a" => alice.as_str(), "n" => "主力" })));
    assert!(ok(&ask(obj! { "v" => 1, "op" => "rename", "a" => alice.as_str(), "n" => "" })));
    assert!(ok(&ask(obj! { "v" => 1, "op" => "reorder", "k" => "claude", "o" => vec![alice.as_str()] })));
    assert!(ok(&ask(obj! { "v" => 1, "op" => "remote", "on" => true })));
    // 状态栏里的本次金额（cca cost line on|off）：做完把 cca 说的那句交给手机（折合金额关着时打开了也不显示，cca 照实说）
    let got = ask(obj! { "v" => 1, "op" => "cost_line", "on" => true });
    assert!(ok(&got) && got["text"].str().starts_with("已打开："), "{got}");
    let got = ask(obj! { "v" => 1, "op" => "cost_line", "on" => false });
    assert!(ok(&got) && got.get("text").is_none(), "{got}");
    // 自动审查的等效模型（cca cost review 模型）：做完把 cca 说的那句交给手机；价格表里没有的模型启动器不收（bad）
    let got = ask(obj! { "v" => 1, "op" => "cost_review", "m" => "gpt-6-astra" });
    assert!(ok(&got) && got["text"].str().starts_with("已改成按 gpt-6-astra 的价格折算"), "{got}");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "cost_review", "m" => "gpt-9-nova" })).0, "bad");
    // 时区跟出口（cca [codex|agy] tz 账号 on|off）：按账号的编号找回是哪个工具的哪个账号；没说开还是关的不收
    assert!(ok(&ask(obj! { "v" => 1, "op" => "exit_tz", "a" => alice.as_str(), "on" => false })));
    assert!(ok(&ask(obj! { "v" => 1, "op" => "exit_tz", "a" => bob.as_str(), "on" => true })));
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "exit_tz", "a" => alice.as_str() })).0, "bad");
    // 模型检测（cca [codex|agy] fingerprint 账号 --json，几分钟：先回 pending；假的 cca 马上做完）：按账号的编号找回是哪个工具的哪个账号；
    // 没说哪个账号的不收
    assert!(ok(&ask(obj! { "v" => 1, "op" => "fingerprint", "a" => alice.as_str() })));
    assert!(ok(&ask(obj! { "v" => 1, "op" => "fingerprint", "a" => bob.as_str() })));
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "fingerprint" })).0, "bad");
    // 模型检测的阈值（cca [codex|agy] fingerprint threshold 百分比）：做完把 cca 说的那句交给手机；不在 1～99 的不收
    let got = ask(obj! { "v" => 1, "op" => "fp_threshold", "k" => "codex", "p" => 70 });
    assert!(ok(&got) && got["text"].str().starts_with("已改好：ChatGPT 的回答像要的模型的比例不到 70%"), "{got}");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "fp_threshold", "k" => "codex", "p" => 0 })).0, "bad");
    // 会话限制（cca session-limits 项 数）：做完把 cca 说的那句交给手机；超出这一项范围的、不能调的项不收
    let got = ask(obj! { "v" => 1, "op" => "session_limit", "i" => "claude_max", "x" => 3 });
    assert!(ok(&got) && got["text"].str() == "已改好：Claude 单账号同时运行的会话最多 3 个", "{got}");
    let got = ask(obj! { "v" => 1, "op" => "session_limit", "i" => "claude_max", "x" => 3 });
    assert!(ok(&got) && got["text"].str() == "本来就是：Claude 单账号同时运行的会话最多 3 个", "{got}");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "session_limit", "i" => "claude_gap", "x" => 61 })).0, "bad");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "session_limit", "i" => "smooth", "x" => 1 })).0, "bad");
    // 并行评审请哪个账号（cca reviewer 工具:账号目录名|off）：按账号的编号找回是哪个工具的哪个账号，做完把 cca 说的那句交给手机（邮箱去掉）；
    // Claude 账号是被评审的：不能当评审；没说请谁的不收。换模型（m）、思考强度（e）、快速模式（f）：同一条命令后面带着，不像样的不收
    let got = ask(obj! { "v" => 1, "op" => "reviewer", "on" => true, "a" => bob.as_str() });
    assert!(ok(&got) && got["text"].str().starts_with("Claude Code 的会话由 ChatGPT（bob）评审"), "{got}");
    let got = ask(
        obj! { "v" => 1, "op" => "reviewer", "on" => true, "a" => bob.as_str(), "m" => "gpt-6.2-sol", "e" => "default", "f" => false },
    );
    assert!(ok(&got) && got["text"].str().starts_with("评审改用 "), "{got}");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "reviewer", "on" => true, "a" => bob.as_str(), "m" => "--json" })).0, "bad");
    let got = ask(obj! { "v" => 1, "op" => "reviewer", "on" => false });
    assert!(ok(&got) && got["text"].str() == "Claude Code 的会话不请评审了：正在评审的会话也停下", "{got}");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "reviewer", "on" => true, "a" => alice.as_str() })).0, "unsupported");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "reviewer", "on" => true })).0, "bad");
    // 代理中转（cca relay）：手机说哪一边、哪个中转（账号的状态里它的代号：Team 的编号和名字的摘要的前 6 位），启动器照这个配对的 Team 的配置
    // 找回名字；换好了、测出来的延迟回 cca 说的那句，要重载路由器的只记下、说在电脑上同步，没测成的照 cca 说的原因（地址去掉）；没有这个代号的
    // 是 relay_gone（写错的、不走 Cloudflare 的测速：ops.rs 的单元测试）
    let cf = crypto::hex(&crypto::sha256(format!("{}\nSG-CF", fx.team.id).as_bytes()))[..6].to_string();
    let use_cf = obj! { "v" => 1, "op" => "relay", "w" => "local", "n" => cf.as_str() };
    assert_eq!(refused(&ask(use_cf.clone())).0, "relay_gone", "这个 Team 还没定中转");
    let nodes = list![obj! { "name" => "HK-A", "kind" => "proxy" }, obj! { "name" => "SG-CF", "kind" => "cf" }];
    let over = obj! { "aliases" => obj! { "alice@example.com" => "测试-1" }, "relay" => obj! { "nodes" => nodes, "via" => list!["US-A"] } };
    a.set_doc(&fx.team, &fx.team.doc(&fx.url(), &pins, &over));
    let got = ask(use_cf);
    assert!(ok(&got) && got["text"].str() == "「测试组」的账号经 SG-CF 连（内置代理）", "{got}");
    let ips = list!["192.0.2.1", "192.0.2.2"];
    let got = ask(obj! { "v" => 1, "op" => "relay_ip", "w" => "router", "n" => cf.as_str(), "ips" => ips });
    assert!(ok(&got) && got["text"].str().starts_with("已记下，路由器下次同步以后生效"), "不在手机上重载路由器：{got}");
    // 几个 Team 都要经中转连的节点优先用这个配对的 Team 的：路由器上的一样只记下
    let got = ask(obj! { "v" => 1, "op" => "relay_prefer", "w" => "router" });
    assert!(ok(&got) && got["text"].str().starts_with("已记下，路由器下次同步以后生效"), "不在手机上重载路由器：{got}");
    let got = ask(obj! { "v" => 1, "op" => "relay_prefer", "w" => "local" });
    assert!(ok(&got) && got["text"].str() == "几个 Team 都有的节点优先用「测试组」的中转（内置代理）", "{got}");
    let got = ask(obj! { "v" => 1, "op" => "relay_speed", "w" => "local", "n" => cf.as_str() });
    assert_eq!(refused(&got), ("relay_speed".to_string(), true));
    assert_eq!(got["text"].str(), "Cloudflare 的地址一个都连不上（试了 …）");
    let got = ask(obj! { "v" => 1, "op" => "relay_test", "w" => "local" });
    assert!(ok(&got) && got["text"].str().starts_with("中转的延迟：HK-A 182 毫秒，SG-CF 90 毫秒，网络直连 连不上；"), "{got}");
    let log = said();
    for want in [
        format!("\nrelay use SG-CF --team {} --local |grant= |", fx.team.id),
        format!("\nrelay ip SG-CF 192.0.2.1 192.0.2.2 --team {} --router |grant= |", fx.team.id),
        format!("\nrelay prefer --team {} --router |grant= |", fx.team.id),
        format!("\nrelay prefer --team {} --local |grant= |", fx.team.id),
        format!("\nrelay speedtest SG-CF --team {} --local |grant= |", fx.team.id),
        format!("\nrelay test --team {} --local |grant= |", fx.team.id),
    ] {
        assert!(log.contains(&want), "{want}：{log}");
    }
    assert!(!log.contains("router_reload"), "要重载路由器的手机替不了，没有带着同意再来：{log}");
    let log = said();
    for want in [
        "tz alice(alice@example.com) off |",
        "codex tz bob@example.com on |",
        "fingerprint alice(alice@example.com) --json |",
        "codex fingerprint bob@example.com --json |",
        "codex fingerprint threshold 70 |",
        "session-limits claude_max 3 |",
        "reviewer off |",
    ] {
        assert!(log.contains(want), "{want}：{log}");
    }
    let bobs_dir = kit::sandbox::ident("bob@example.com");
    assert!(log.contains(&format!("\nreviewer codex:{bobs_dir} |grant= |")), "{log}");
    assert!(
        log.contains(&format!("\nreviewer codex:{bobs_dir} --model gpt-6.2-sol --effort default --fast off |grant= |")),
        "{log}"
    );
    assert!(!log.contains("reviewer claude:"), "{log}");
    for want in [
        "rename alice(alice@example.com) 主力 |",
        "rename alice(alice@example.com) - |",
        "reorder alice(alice@example.com) |",
        "remote on |",
        "cost line on |",
        "cost line off |",
        "cost review gpt-6-astra |",
    ] {
        assert!(log.contains(want), "{want}：{log}");
    }
    // 恢复默认别名：手机说改回哪个 Team 给的（账号的状态里 team_aliases 的 id：按配对算的 Team 的编号），启动器找回是哪个 Team、带着
    // 它的编号运行 cca rename --team（改不改得成由 cca 判断）；不是给了这个账号别名的 Team（别的配对算的编号、Team 没给 bob 别名）：alias_no_team
    let tag = |p: &[u8], tid: &str| {
        crypto::hex(&crypto::hmac_sha256(p, format!("cca-remote/v1/usage\0team\0{tid}").as_bytes()))[..16].to_string()
    };
    assert!(ok(&ask(obj! { "v" => 1, "op" => "team_alias", "a" => alice.as_str(), "t" => tag(&peer.p, &t2.id) })));
    assert!(said().contains(&format!("\nrename alice(alice@example.com) --team {} |", t2.id)), "{}", said());
    assert!(ok(&ask(obj! { "v" => 1, "op" => "team_alias", "a" => alice.as_str(), "t" => tag(&peer.p, &fx.team.id) })));
    assert!(said().contains(&format!("\nrename alice(alice@example.com) --team {} |", fx.team.id)), "{}", said());
    let other = obj! { "v" => 1, "op" => "team_alias", "a" => alice.as_str(), "t" => tag(&[9; 32], &fx.team.id) };
    assert_eq!(refused(&ask(other)), ("alias_no_team".to_string(), true));
    let bobs = obj! { "v" => 1, "op" => "team_alias", "a" => bob.as_str(), "t" => tag(&peer.p, &fx.team.id) };
    assert_eq!(refused(&ask(bobs)).0, "alias_no_team");
    // 一起恢复默认别名（这台手机看得到的账号）：有账号在几个 Team 里都有别名时要说优先哪个（没说：手机看到的过时了，changed）；启动器运行
    // cca team reset-aliases 那个 Team --hub 这台服务器，cca 不交互时要的同意（alias_reset，范围是它列出的那张单子的编号）连同问的几句
    // 交给手机（s），手机同意了带着它再来（CCA_GRANT=alias_reset:那个编号）；做完了回 cca 说的那句；带来的对不上了（单子变了）：changed
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "team_alias_all" })).0, "changed");
    let t2tag = tag(&peer.p, &t2.id);
    let got = ask(obj! { "v" => 1, "op" => "team_alias_all", "t" => t2tag.as_str() });
    assert_eq!(refused(&got).0, "consent", "{got}");
    assert_eq!((got["item"].str(), got["s"].str(), got["title"].str()), ("alias_reset", "0123456789abcdef", "恢复默认别名"));
    assert_eq!(got["detail"].str(), "要改的：Claude 账号 alice（alice） → 设计-1。以后跟着 Team 改别名；登录、资料和端口都不变。");
    let run = format!("\nteam reset-aliases {} --hub {} |grant=", t2.id, fx.team.id);
    assert!(said().contains(&format!("{run} |")), "{}", said());
    let got = ask(obj! { "v" => 1, "op" => "team_alias_all", "t" => t2tag.as_str(), "s" => "0123456789abcdef" });
    assert!(ok(&got), "{got}");
    assert_eq!(
        got["text"].str(),
        "1 个账号的别名改回了 Team 给的，以后跟着 Team 改：登录、资料和端口都不变；有 1 个账号这次没改：ChatGPT 账号 客厅-1（dave）：「书房-1」已经是 书房-1（eve） 的别名"
    );
    assert!(said().contains(&format!("{run}alias_reset:0123456789abcdef |")), "{}", said());
    let stale = obj! { "v" => 1, "op" => "team_alias_all", "t" => t2tag.as_str(), "s" => "ffffffffffffffff" };
    assert_eq!(refused(&ask(stale)).0, "changed");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "team_alias_all", "t" => tag(&[9; 32], &t2.id) })).0, "alias_no_team");
    // cca 说的原因原样交给手机（code 和邮箱去掉以后的那句话）；要别的同意的（不是重置额度的）手机替不了
    let got = ask(obj! { "v" => 1, "op" => "rename", "a" => alice.as_str(), "n" => "locked" });
    assert_eq!(refused(&got), ("alias_locked".to_string(), true));
    assert_eq!(got["text"].str(), "alice(alice) 的别名是 Team 定的");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "remote", "on" => false })).0, "host_consent");
    // 重置额度：先问（cca 的那句话交给手机，邮箱、地址去掉），手机上同意了再来：启动器自己算出同意的范围（这个账号），手机说不了
    let got = ask(obj! { "v" => 1, "op" => "reset", "a" => bob.as_str() });
    assert_eq!(refused(&got).0, "consent", "{got}");
    assert_eq!((got["item"].str(), got["title"].str()), ("reset_credit", "重置 bob 的额度"));
    assert_eq!(got["question"].str(), "现在用掉一次重置机会吗？");
    assert_eq!(got["detail"].str(), "会用掉一次（现在还剩 2 次），经 … 查的");
    assert!(ok(&ask(obj! { "v" => 1, "op" => "reset", "a" => bob.as_str(), "g" => "reset_credit" })));
    let grant =
        format!("codex reset bob@example.com --json |grant=reset_credit:{} |events=0", kit::sandbox::ident("bob@example.com"));
    assert!(said().contains(&grant), "{}", said());
    assert!(!said().contains("usage alice(alice@example.com) --json |grant=reset"), "同意只给那一条");
    // 账号浏览器的资料（cca [codex|agy] browser backup|restore）：备份不用同意，做完回 cca 说的那句；恢复先问（cca 问的几句交给手机，邮箱去掉），
    // 手机上同意了再来：启动器自己算出同意的范围（这个账号的目录名:这一份备份），手机说不了别的；Chrome 开着、那一份没了照 cca 说的回；
    // 备份的编号不是 cca 的样子的不收
    let got = ask(obj! { "v" => 1, "op" => "browser_backup", "a" => alice.as_str() });
    assert!(ok(&got) && got["text"].str() == "在这台 Mac 上备份好了 alice(alice) 的浏览器资料（554 B）", "{got}");
    let got = ask(obj! { "v" => 1, "op" => "browser_restore", "a" => alice.as_str(), "b" => "20261216-121459" });
    assert_eq!(refused(&got).0, "consent", "{got}");
    assert_eq!((got["item"].str(), got["title"].str()), ("browser_restore", "恢复 alice(alice) 的浏览器资料"));
    assert!(got.get("s").is_none(), "范围不交给手机：{got}");
    let got = ask(
        obj! { "v" => 1, "op" => "browser_restore", "a" => alice.as_str(), "b" => "20261216-121459", "g" => "browser_restore" },
    );
    assert!(ok(&got) && got["text"].str() == "alice(alice) 的浏览器资料换成了 2026-12-16 12:14 的备份", "{got}");
    let grant = format!(
        "\nbrowser restore alice(alice@example.com) 20261216-121459 |grant=browser_restore:{}:20261216-121459 |",
        kit::sandbox::ident("alice@example.com")
    );
    assert!(said().contains(&grant), "{}", said());
    assert!(said().contains("\nbrowser backup alice(alice@example.com) |grant= |"), "备份不带同意：{}", said());
    let got = ask(obj! { "v" => 1, "op" => "browser_backup", "a" => bob.as_str() });
    assert_eq!(refused(&got), ("browser_open".to_string(), true));
    assert_eq!(got["text"].str(), "bob 的 Chrome 还开着：先退出它（在那个窗口里按 ⌘Q），再备份");
    let got = ask(obj! { "v" => 1, "op" => "browser_restore", "a" => alice.as_str(), "b" => "20261201-000000" });
    assert_eq!(refused(&got).0, "browser_none", "{got}");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "browser_restore", "a" => alice.as_str(), "b" => "latest" })).0, "bad");
    // 换浏览器的配置（cca browser config team|own）：先问，手机上同意了再来：范围是这个账号、换成哪一种；没有能换回去的照 cca 说的回（写错的：ops.rs 的单元测试）
    let got = ask(obj! { "v" => 1, "op" => "browser_config", "a" => alice.as_str(), "b" => "team" });
    assert_eq!(refused(&got).0, "consent", "{got}");
    assert_eq!((got["item"].str(), got["title"].str()), ("browser_config", "更换 alice(alice) 的浏览器配置"));
    assert!(got.get("s").is_none(), "范围不交给手机：{got}");
    let got = ask(obj! { "v" => 1, "op" => "browser_config", "a" => alice.as_str(), "b" => "team", "g" => "browser_config" });
    assert!(ok(&got) && got["text"].str() == "alice(alice) 的浏览器换成了「书房组」定的配置，下次打开时生效", "{got}");
    let grant = format!(
        "\nbrowser config team alice(alice@example.com) |grant=browser_config:{}:team |",
        kit::sandbox::ident("alice@example.com")
    );
    assert!(said().contains(&grant), "{}", said());
    let got = ask(obj! { "v" => 1, "op" => "browser_config", "a" => alice.as_str(), "b" => "own" });
    assert_eq!(refused(&got), ("browser_config_none".to_string(), true), "{got}");
    // 给它指定机型和系统（cca browser config set）：同上，范围是这个账号、这一款、这一版；装不上的照 cca 说的回
    let pick = |model: &str, os: &str, granted: bool| {
        let mut x = obj! { "v" => 1, "op" => "browser_config", "a" => alice.as_str(), "b" => "set", "m" => model, "os" => os };
        if granted {
            x.as_obj_mut().expect("对象").insert("g", "browser_config");
        }
        x
    };
    let got = ask(pick("apple-m4-mbp14", "27.3.0", false));
    assert_eq!(refused(&got).0, "consent", "{got}");
    assert_eq!((got["item"].str(), got["title"].str()), ("browser_config", "指定 alice(alice) 的浏览器"));
    assert!(got.get("s").is_none() && got["detail"].str().ends_with("拿到这个账号的每台 Mac 下次打开它时都换上"), "{got}");
    let got = ask(pick("apple-m4-mbp14", "27.3.0", true));
    assert!(
        ok(&got) && got["text"].str().starts_with("alice(alice) 的浏览器定成了 MacBook Pro (14-inch, 2024) · Apple M4 · 10 核"),
        "{got}"
    );
    let grant = format!(
        "\nbrowser config set alice(alice@example.com) --model apple-m4-mbp14 --macos 27.3.0 |grant=browser_config:{}:set:apple-m4-mbp14:27.3.0 |",
        kit::sandbox::ident("alice@example.com")
    );
    assert!(said().contains(&grant), "{}", said());
    assert_eq!(refused(&ask(pick("apple-m6-mini-12c", "26.7.4", false))), ("browser_config_bad".to_string(), true));
    // 跟不跟着自动更新内核（cca [codex|agy] browser kernel auto）：不用同意；用 Google Chrome 的照 cca 说的回
    let got = ask(obj! { "v" => 1, "op" => "browser_kernel", "a" => alice.as_str(), "on" => false });
    assert!(ok(&got) && got["text"].str().ends_with("不跟着自动更新"), "{got}");
    assert!(said().contains("\nbrowser kernel auto off alice(alice@example.com) |grant= |"), "{}", said());
    let got = ask(obj! { "v" => 1, "op" => "browser_kernel", "a" => bob.as_str(), "on" => true });
    assert_eq!(refused(&got), ("browser_config_none".to_string(), true), "{got}");
    // 和云端自动同步（cca browser sync on|off 账号 | --all 看得到的那几个）、一键备份（cca browser backup --all 看得到的那几个）、立即同步（cca
    // [codex|agy] browser sync now 账号）、全部同步（--all 看得到的那几个）：不用同意，做完把 cca 说的那句交给手机，没同步成的也是
    let got = ask(obj! { "v" => 1, "op" => "browser_sync", "a" => alice.as_str(), "on" => false });
    assert!(ok(&got) && got["text"].str().starts_with("alice(alice) 的浏览器在这台 Mac 上不自动同步"), "{got}");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "browser_sync", "on" => true })), ("browser_no_cloud".to_string(), true));
    let got = ask(obj! { "v" => 1, "op" => "browser_backup_all" });
    assert!(ok(&got) && got["text"].str() == "备份好了 2 个账号的浏览器，1 个在云端也有了", "{got}");
    let got = ask(obj! { "v" => 1, "op" => "browser_sync_now" });
    assert!(ok(&got) && got["text"].str() == "2 个账号的浏览器和云端同步好了", "{got}");
    let got = ask(obj! { "v" => 1, "op" => "browser_sync_now", "a" => alice.as_str() });
    assert!(ok(&got) && got["text"].str() == "alice(alice)：存到云端了（3 条 Cookie，1.2 KB）", "{got}");
    let got = ask(obj! { "v" => 1, "op" => "browser_sync_now", "a" => bob.as_str() });
    assert_eq!(refused(&got), ("browser_sync_part".to_string(), true));
    assert!(got["text"].str().starts_with("没同步成。bob："), "{got}");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "browser_sync_now", "a" => "0123456789abcdef" })).0, "no_account");
    for want in [
        "\nbrowser sync off alice(alice@example.com) |grant= |",
        "\nbrowser sync on --all claude:alice(alice@example.com) codex:bob@example.com |grant= |",
        "\nbrowser backup --all claude:alice(alice@example.com) codex:bob@example.com |grant= |",
        "\nbrowser sync now --all claude:alice(alice@example.com) codex:bob@example.com |grant= |",
        "\nbrowser sync now alice(alice@example.com) |grant= |",
        "\ncodex browser sync now bob@example.com |grant= |",
    ] {
        assert!(said().contains(want), "{want}：{}", said());
    }
    // 不做的：Claude 账号重置不了；不是这几个账号（排序的不是现在看得到的那几个）；看不懂的（同一台手机太勤：joining_too_often）
    let before = said();
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "reset", "a" => alice.as_str() })), ("unsupported".to_string(), true));
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "reset", "a" => "0123456789abcdef" })).0, "no_account");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "reorder", "k" => "claude", "o" => vec![bob.as_str()] })).0, "changed");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "login" })).0, "bad");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "rename", "a" => alice.as_str(), "n" => "-x" })).0, "bad");
    assert_eq!(
        said().lines().filter(|l| !l.starts_with("_remote-status")).count(),
        before.lines().filter(|l| !l.starts_with("_remote-status")).count(),
        "一条都没运行：{}",
        said()
    );
    // 跑得久的：先回 pending，命令照样跑完；跑着的时候别的不做（running）
    fsx::write(a.home.join("slow"), "");
    let got = ask(obj! { "v" => 1, "op" => "cost" });
    assert_eq!((got["ok"].as_bool(), got["pending"].as_bool()), (Some(true), Some(true)), "{got}");
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "remote", "on" => true })).0, "running");
    std::fs::remove_file(a.home.join("slow")).expect("删掉");
    wait_for("跑久的那一条做完了", secs(30), || {
        (said().matches("cost sync --now --json").count() == 1
            && !a
                .cca
                .join("remote")
                .read_dir()
                .expect("目录")
                .any(|e| e.expect("目录项").file_name().to_string_lossy().ends_with(".events")))
        .then_some(())
    });
    assert!(ok(&ask(obj! { "v" => 1, "op" => "remote", "on" => true })), "做完了就又能做");
    // 模型检测不占着远程管理（remote-manage-run --free：cca 自己排队，前面有别的账号在检测时要等好一阵）：检测着的时候别的照样做
    fsx::write(a.home.join("slow"), "");
    let got = ask(obj! { "v" => 1, "op" => "fingerprint", "a" => alice.as_str() });
    assert_eq!((got["ok"].as_bool(), got["pending"].as_bool()), (Some(true), Some(true)), "{got}");
    assert!(ok(&ask(obj! { "v" => 1, "op" => "remote", "on" => true })), "检测模型的时候别的远程管理照样做");
    std::fs::remove_file(a.home.join("slow")).expect("删掉");
    wait_for("检测模型那一条做完了", secs(30), || {
        (!a.cca
            .join("remote")
            .read_dir()
            .expect("目录")
            .any(|e| e.expect("目录项").file_name().to_string_lossy().ends_with(".events")))
        .then_some(())
    });
    // 记在 launch.log 里：哪台手机、做了什么、做没做（不记别名、账号）
    let log = log_of(&a);
    for want in [
        "远程管理：刷新用量  做了",
        "远程管理：改别名  没做（alias_locked）",
        "远程管理：恢复默认别名  做了",
        "远程管理：恢复默认别名  没做（alias_no_team）",
        "远程管理：恢复所有账号的默认别名  没做（consent）",
        "远程管理：恢复所有账号的默认别名  做了",
        "远程管理：恢复所有账号的默认别名  没做（changed）",
        "远程管理：重置额度  没做（consent）",
        "远程管理：统计折合金额  开始做了",
        "远程管理：模型检测  开始做了",
        "远程管理：改模型检测的阈值  做了",
        "没做（running）",
    ] {
        assert!(log.contains(want), "{want}：{log}");
    }
    assert!(!log.contains("主力") && !log.contains("example.com"), "{log}");

    // 只让远程管理（关掉远程启动）的手机起不了会话；关掉远程管理以后说明里没有 m、MANAGE 不做
    a.ok(&["remote-allow", &pid, "launch", "off"]);
    wait_for("只让远程管理的说明", secs(30), || {
        peer.launcher().filter(|(_, d)| d.get("launch").and_then(Value::as_bool) == Some(false))
    });
    assert_eq!(refused(&peer.launch(&lsid, &ask_as(&id, &digest, None, &alice))).0, "denied");
    relay::join_gap();
    a.ok(&["remote-allow", &pid, "launch", "on"]);
    a.ok(&["remote-allow", &pid, "manage", "off"]);
    let (_, doc) = wait_for("不让远程管理的说明", secs(30), || {
        peer.launcher().filter(|(_, d)| d.get("m").is_none() && d.get("launch").is_none())
    });
    assert_eq!(doc["t"].list().len(), 2);
    assert_eq!(refused(&ask(obj! { "v" => 1, "op" => "cost" })).0, "denied");
    // 改成只看：两样都关掉；一台都不剩，启动器自己退出
    a.ok(&["remote-allow", &pid, "manage", "on"]);
    a.ok(&["remote-allow", &pid, "view"]);
    let row = &parsed(&a.ok(&["remote-list", "--local", "--json"]))["peers"].list()[0].clone();
    assert_eq!((row["manage"].as_bool(), row["launch"].as_bool()), (Some(false), Some(false)), "{row}");
    assert_eq!(l.wait(secs(20)), 0);
    assert_eq!(a.run(&["remote-launcher", "wanted"]).code, 1);
}

/// 官方账号单账号并发上限与新建频率窗口：单账号已满时回 `account_busy`（同一台机器上别的账号照起），超过单账号窗口时回 `rate`
fn session_limits_refuse_account_busy_and_rate(t: &mut Ctx) {
    let fx = Base::new(t);
    let (mut a, b) = (fx.device("box"), fx.device("phone"));
    // 再给 box 加一个走这台 Team 服务器的官方账号 bob（本机自己的账号走加入的第一个 Team）
    let mut tab = fsx::read_json(a.cca.join("accounts.json"));
    tab.as_obj_mut().unwrap().insert("副号(bob@example.com)", "US-A");
    fsx::write_json(a.cca.join("accounts.json"), &tab);
    fx.machines(&[&a, &b]);
    let peer = phone(&fx, &a, &b);
    a.ok(&["remote-allow", &peer.pid, "launch", "on"]);
    let work = a.home.join("work-lim");
    std::fs::create_dir(&work).unwrap();
    let (wid, wdigest) = template(&a, "限流测试", work.to_str().unwrap(), &[]);

    // 1. max=1、acct_win=60:1：alice 起第 1 个成功，未结束前再起 alice 回 account_busy；换副号 bob 照常起成
    a.env.insert("CCA_HEADLESS_LINGER".into(), "0.1".into());
    a.env.insert(
        "CCA_SESSION_LIMIT".into(),
        "max=1,gap=0,acct_win=60:1,burst=60:10,global_win=60:10,smooth=0,reserve_ttl=60".into(),
    );
    let mut l = launcher(&a);
    let (lsid, doc) = wait_for("启动器的说明", secs(30), || peer.launcher());
    let alice = account_id(&doc, "alice");
    let bob = account_id(&doc, "副号");

    let got1 = peer.launch(&lsid, &ask_as(&wid, &wdigest, None, &alice));
    assert_eq!(got1["ok"].as_bool(), Some(true), "{got1}");
    let sid_alice = got1["sid"].str().to_string();
    relay::join_gap();
    let bad_busy = peer.launch(&lsid, &ask_as(&wid, &wdigest, None, &alice));
    assert_eq!((bad_busy["ok"].as_bool(), bad_busy["code"].str()), (Some(false), "account_busy"), "{bad_busy}");
    assert!(bad_busy["text"].str().contains("上限"), "{bad_busy}");
    relay::join_gap();
    let got_bob = peer.launch(&lsid, &ask_as(&wid, &wdigest, None, &bob));
    assert_eq!(got_bob["ok"].as_bool(), Some(true), "{got_bob}");
    let sid_bob = got_bob["sid"].str().to_string();

    // 2. 结束 bob 的会话后并发槽位马上释放，但 60s 内已起过 1 个：再起 bob 命中新建频率窗口回 rate（不再是 account_busy）
    wait_for("两个会话都登记好了", secs(20), || {
        (parsed(&a.ok(&["remote-list", "--local", "--json"]))["sessions"].list().len() == 2).then_some(())
    });
    a.ok(&["remote-end", &sid_bob[..8]]);
    wait_for("bob 的会话收场", secs(20), || {
        (parsed(&a.ok(&["remote-list", "--local", "--json"]))["sessions"].list().len() == 1).then_some(())
    });
    relay::join_gap();
    let bad_rate = peer.launch(&lsid, &ask_as(&wid, &wdigest, None, &bob));
    assert_eq!((bad_rate["ok"].as_bool(), bad_rate["code"].str()), (Some(false), "rate"), "{bad_rate}");

    a.ok(&["remote-end", &sid_alice[..8]]);
    wait_for("全部会话收场", secs(20), || {
        parsed(&a.ok(&["remote-list", "--local", "--json"]))["sessions"].list().is_empty().then_some(())
    });
    l.signal(libc::SIGTERM);
    assert_eq!(l.wait(secs(15)), 0);

    let log = log_of(&a);
    assert!(log.contains("没起（account_busy）") && log.contains("没起（rate）"), "{log}");
}
