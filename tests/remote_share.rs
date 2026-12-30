//! 会话共享（docs/dev/remote.md「会话共享」、server/README.md「会话共享」）：把一个会话给 Team 里的设备看、操作，经一次性的链接给 Team 外面的
//! 人只看。这里最要紧的是接进来的那一头做不了什么：谁能接、能做什么都由宿主那台机器把着，不靠接入方自觉。
//!
//! 夹具和 remote_relay.rs 的一样（kit::relay：真的服务器进程、真的辅助程序、真的伪终端，不联网）。对方有时是真的 cca，有时是照文档自己说话、
//! 不守规矩的那一份（[`Raw`]：手里有的东西和真的对方一样多——设备密钥、共享的密钥、编号——该发不该发的都发）。服务器自己的规矩（限额、到期、
//! 谁拿得到票据）时间由用例给，在它的单元测试里（cli/src/server/remote/tests.rs）。

use kit::fleet::{self, Device};
use kit::fsx::{self, wait_for};
use kit::harness::{Ctx, Module};
use kit::json::{self, Style, Value};
use kit::py::splitlines;
use kit::relay::SpecPeer;
use kit::relay::{
    self, cols, ctl, dial, frame, has, image_frames, matches, names, only, parsed, read_ctl, read_exact, read_line, rows_of, secs,
    sendall,
};
use kit::relay::{Base, Pace, Popen, Reader};
use kit::relay::{
    DETACH, END, EXIT, F_ANNOUNCE, F_JOIN, HELLO, IMAGE, INPUT, NOTIFY, OUTPUT, PASTED, RENAME, RESIZE, REVIEW_SET, TOPIC,
};
use kit::spec::{self, Channel, DeviceKey, Once, Shared};
use kit::term::Term;
use kit::{case, crypto, list, obj, pki};
use std::collections::BTreeSet;
use std::io::Read;
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MODULE: Module = Module {
    name: "remote_share",
    src: include_str!("remote_share.rs"),
    default: true,
    tests: &[
        case!(with_a_teammate),
        case!(a_link_for_an_outsider),
        case!(a_link_opened_by_the_book),
        case!(the_other_side_breaks_the_rules),
        case!(two_seats_for_a_link_and_a_stuck_host),
        case!(a_link_from_a_hostile_host),
        case!(teammates_prove_who_they_are),
        case!(time_runs_out),
        case!(servers_that_cannot),
        case!(terminal),
        case!(in_the_app),
        case!(from_a_phone),
    ],
};

/// 列会话隔开一点：服务器给每台设备限了流
#[derive(Default)]
struct Asked(Pace);

impl Asked {
    /// dev 看得到的别的机器上的会话（共享给它的也在里面）：一行一个
    fn far(&self, dev: &Device) -> Vec<String> {
        self.0.wait();
        let r = dev.run(&["remote-list", "--far"]);
        assert_eq!(r.code, 0, "{}", r.err);
        splitlines(&r.out).into_iter().map(str::to_string).collect()
    }

    /// 一圈圈地问，到正好剩下 n 个为止
    fn until(&self, dev: &Device, what: &str, n: usize) -> Vec<String> {
        wait_for(what, secs(30), || {
            std::thread::sleep(Duration::from_millis(500));
            Some(self.far(dev)).filter(|rows| rows.len() == n)
        })
    }
}

/// dev 上起一个会话，返回 (终端, 它的完整编号)
fn session(dev: &Device) -> (Term, String) {
    let before = sids(dev);
    let h = relay::session(dev, Device::KEY, "alice", &[]);
    let new: Vec<String> = sids(dev).into_iter().filter(|s| !before.contains(s)).collect();
    assert_eq!(new.len(), 1, "{new:?}");
    (h, new[0].clone())
}

fn sids(dev: &Device) -> Vec<String> {
    let doc = parsed(&dev.ok(&["remote-list", "--json", "--local"]));
    doc["sessions"].list().iter().map(|s| s["id"].str().to_string()).collect()
}

/// 共享的记录（~/.cca/remote/share/shares.json）；没有这个文件是 {}
fn book(dev: &Device) -> Value {
    let p = dev.cca.join("remote/share/shares.json");
    if p.exists() {
        fsx::read_json(&p)
    } else {
        obj! {}
    }
}

/// 改一改共享的记录里共享出去的头一个（像是别的程序改了它）
fn edit_given(dev: &Device, key: &str, value: Value) {
    let mut b = book(dev);
    let mut rows = b["given"].list().to_vec();
    rows[0].as_obj_mut().expect("一行一个对象").insert(key, value);
    b.as_obj_mut().expect("是对象").insert("given", rows);
    fsx::replace(dev.cca.join("remote/share/shares.json"), json::dumps(&b, &Style::default()));
}

/// 服务器记着的共享（remote.json 的 shares）的编号
fn on_server(fx: &Base) -> Vec<String> {
    fsx::read_json(fx.d.join("remote.json")).get("shares").map(names).unwrap_or_default()
}

/// 这个会话的共享（`remote-share-list --json 会话`，PROTOCOL 9.7）
fn shares(dev: &Device, sid: &str) -> Value {
    parsed(&dev.ok(&["remote-share-list", "--json", sid]))
}

/// 这个会话能共享给的那台设备（照名字）的编号
fn member(dev: &Device, sid: &str, name: &str) -> String {
    let doc = shares(dev, sid);
    let row = doc["members"].list().iter().find(|m| m["name"].str() == name).cloned();
    row.unwrap_or_else(|| panic!("没有叫 {name} 的设备：{doc}"))["id"].str().to_string()
}

/// 从 mark 起的输出里报过的窗口大小
fn sizes(h: &Term, mark: usize) -> BTreeSet<String> {
    let re = regex::bytes::Regex::new(r"(?-u)<size (\d+ \d+)>").expect("正则");
    re.captures_iter(&h.out()[mark..]).map(|c| String::from_utf8_lossy(&c[1]).to_string()).collect()
}

/// 给 Team 里的设备：没配对过也接得进这一个会话；只能看的打不了字、改不了大小；换成能操作的才打得了字，可是照样改不了名、结束不了会话；停止共享
/// 马上断开；会话结束就都没了。没共享给的那台什么都看不到，配对表一直是空的
fn with_a_teammate(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, mut b, c) = (fx.device("box"), fx.device("laptop"), fx.device("other"));
    fx.machines(&[&a, &b, &c]);
    let asked = Asked::default();
    let (mut h, sid) = session(&a); // 一台机器都没配对过：宿主还没起转接进程
    let sid8 = &sid[..8];
    let doc = shares(&a, sid8);
    assert_eq!(
        cols(&doc, &["version", "kind", "session", "team_name", "shares", "error"]),
        list![1, "remote_share", sid.as_str(), "测试组", list![], Value::Null]
    );
    let mut whom: Vec<&str> = doc["members"].list().iter().map(|m| m["name"].str()).collect();
    whom.sort_unstable();
    assert_eq!(whom, ["laptop", "other"], "自己不在里面");
    let id = member(&a, &sid, "laptop");
    assert!(matches("^[0-9a-f]{16}$", &id), "{id}");

    // 先找出是哪个会话、哪台设备（bash 照它问同意）
    let r = a.run(&["remote-share-find", "team", "", sid8, "laptop", &id[..6]]);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let lines = splitlines(&r.out);
    assert!(lines[0].starts_with(&format!("session\t{sid}\t{sid8}  claude  alice  ~/work  ")), "{}", r.out);
    assert_eq!(&lines[1..], ["for\tend\t到会话结束（最长 7 天）", &format!("member\t{id}\tlaptop")], "同一台写两次算一次");
    for (args, code, why) in [
        (vec!["team", "", "ffff0000", "laptop"], 65, "没有编号以 ffff0000 开头的会话"),
        (vec!["team", "", sid8, "nobody"], 1, "没有叫「nobody」的设备（有 「"),
        (vec!["team", "9d", sid8, "laptop"], 1, "--for「9d」不对"),
        (vec!["link", "2d", sid8], 1, "最长一天"),
        (vec!["link", "end", sid8], 1, "--for「end」不对"),
        (vec!["link", "", sid8, "laptop"], 1, "用法"),
    ] {
        let r = a.run(&[&["remote-share-find"][..], &args].concat());
        assert_eq!((r.code, r.out.as_str()), (code, ""), "{args:?}：{}", r.err);
        assert!(r.err.contains(why), "{args:?}：{}", r.err);
    }
    assert_eq!(book(&a), obj! {}, "找一找什么都不记");

    // 只能看
    let out = a.ok(&["remote-share-put", &sid, "view", "end", &id]);
    let (pid, rest) = out.split_at(32);
    assert_eq!(rest, "\tlaptop\n");
    assert_eq!(on_server(&fx), [pid]);
    assert_eq!(fsx::mode(a.cca.join("remote/share/shares.json")) & 0o777, 0o600);
    let row = asked.until(&b, "laptop 列出共享给它的会话", 1).remove(0);
    let want = format!(r"^{sid8}  claude  alice  \d\d-\d\d \d\d:\d\d 开始  「box」共享的，到会话结束，只能看");
    assert!(matches(&want, &row), "{row:?}");
    assert!(!row.contains("work"), "不说在哪个文件夹：{row:?}");
    let doc = parsed(&b.ok(&["remote-list", "--json"]));
    let s = only(&doc["sessions"]);
    assert_eq!(
        cols(s, &["id", "where", "peer", "machine", "cwd", "access", "can_end", "can_rename", "can_share"]),
        list![sid.as_str(), "peer", pid, "box", "", "view", false, false, false],
        "{s}"
    );
    assert_eq!(cols(&s["shared"], &["id", "kind", "until_epoch"]), list![pid, "team", Value::Null]);
    assert_eq!(asked.far(&c), Vec::<String>::new(), "没共享给它的看不到");
    assert_eq!((doc["peers"].list().len(), relay::peers(&a), relay::peers(&b)), (0, obj! {}, obj! {}), "不是配对");

    // 接进去看：看得到输出；按键到不了会话，窗口大小不跟着它变
    let mark = h.mark();
    let mut v = relay::term_sized(&b, &["remote-attach", sid8], 12, 40);
    v.expect("「box」只让这台机器看这个会话，不能操作");
    v.expect("<ready 24 80");
    v.send("say sneaky\n");
    h.send("say from-the-box\n");
    v.expect("<from-the-box>");
    h.expect_since("<from-the-box>", mark);
    assert!(!has(&h.out()[mark..], "sneaky"));
    assert!(sizes(&h, mark).iter().all(|s| s == "23 80" || s == "24 80"), "{:?}", sizes(&h, mark));
    let doc = shares(&a, &sid);
    let s = only(&doc["shares"]);
    assert_eq!(
        cols(s, &["id", "kind", "name", "access", "state", "until_epoch", "watching", "member"]),
        list![pid, "team", "laptop", "view", "ok", Value::Null, true, id.as_str()]
    );
    let mine = a.run(&["remote-list", "--local"]).out;
    assert!(mine.contains("共享给 「laptop」"), "{mine:?}");
    // 改不了名、结束不了、定不了评审的意见
    for args in [vec!["remote-rename", sid8, "x"], vec!["remote-end", sid8], vec!["remote-review", sid8, "decline"]] {
        let r = b.run(&args);
        assert_eq!(r.code, 67, "{args:?}：{}", r.err);
    }

    // 换成能操作的：原来接着的那一处断开、自己重新接上，这回按键到得了
    let mark = v.mark();
    let out = a.ok(&["remote-share-put", &sid, "control", "8h", &id]);
    let now = &out[..32];
    assert!(now != pid && on_server(&fx) == [now], "换掉了原来的");
    v.expect_in("连接断了，正在重新接上", secs(20), mark);
    v.expect_in("<from-the-box>", secs(40), mark);
    let at = h.mark();
    v.send("say typed-on-the-laptop\n");
    h.expect_since("<typed-on-the-laptop>", at);
    let doc = parsed(&b.ok(&["remote-list", "--json"]));
    let s = only(&doc["sessions"]);
    assert_eq!(cols(s, &["access", "can_end", "can_rename"]), list!["control", false, false]);
    let left = s["shared"]["until_epoch"].f64() - fleet::now();
    assert!((8.0 * 3600.0 - left).abs() < 60.0, "{left}");
    for args in [vec!["remote-rename", sid8, "x"], vec!["remote-end", sid8]] {
        let r = b.run(&args);
        assert_eq!(r.code, 67, "能操作也不行：{args:?}：{}", r.err);
    }
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);

    // 停止共享：正接着的断开，那边的列表里没有了，接不上了
    b.env.insert("CCA_REMOTE_RETRY".to_string(), "3".to_string());
    let mut v = relay::term(&b, &["remote-attach", sid8]);
    v.expect("<typed-on-the-laptop>");
    b.env.remove("CCA_REMOTE_RETRY");
    assert_eq!(a.ok(&["remote-share-drop", &now[..6]]), "给「laptop」的\n");
    assert_eq!(v.wait_in(secs(30)), 68);
    assert_eq!((book(&a), on_server(&fx)), (obj! {}, Vec::new()));
    asked.until(&b, "laptop 那边没有了", 0);
    assert_eq!(b.run(&["remote-attach", sid8]).code, 65);
    assert_eq!(a.run(&["remote-share-drop", &now[..6]]).code, 65);

    // 对方自己不要了，这边也没有了
    let out = a.ok(&["remote-share-put", &sid, "view", "end", &id]);
    asked.until(&b, "又共享给它了", 1);
    assert_eq!(b.ok(&["remote-share-drop", &out[..8]]), "「box」共享给这台机器的\n");
    assert_eq!((on_server(&fx), asked.far(&b)), (Vec::new(), Vec::<String>::new()));

    // 会话结束：接着的收到退出码，两头、服务器上都不留
    a.ok(&["remote-share-put", &sid, "view", "end", &id, &member(&a, &sid, "other")]);
    assert_eq!(on_server(&fx).len(), 2);
    asked.until(&b, "共享给两台", 1);
    let mut v = relay::term(&b, &["remote-attach", sid8]);
    v.expect("<typed-on-the-laptop>");
    h.send("exit 7\n");
    assert_eq!((h.wait(), v.wait()), (7, 7));
    wait_for("会话结束，共享都没了", secs(20), || book(&a) == obj! {} && on_server(&fx).is_empty());
    assert_eq!((asked.far(&b), asked.far(&c)), (Vec::new(), Vec::<String>::new()));
}

/// 给 Team 外面的人：一次性的链接，没加入 Team 的机器打开它（`cca remote join` 的那一步），只看得到这一个会话、只能看
fn a_link_for_an_outsider(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("laptop"));
    fx.machines(&[&a, &b]);
    let (out1, out2) = (fx.device_unjoined("visitor"), fx.device_unjoined("late"));
    let asked = Asked::default();
    let (mut h, sid) = session(&a);
    let (_h2, sid2) = session(&a);
    let sid8 = &sid[..8];
    let out = a.ok(&["remote-share-link", &sid, "1h"]);
    let (link, id) = link_of(&out);
    // 没加入 Team、也没打开过链接的：列会话不问谁
    assert_eq!((asked.far(&out1), out1.sent(None)), (Vec::new(), Vec::new()));
    // 链接里：服务器的地址、证书指纹、Team 的名字；旧版的 App、cca 只认 pair，不会拿它当整台机器的配对
    let l = spec::share_link(&link).expect("照文档读得出来");
    assert_eq!((l.url.as_str(), l.pins.as_slice(), l.team.as_str()), (fx.url().as_str(), &[fx.pin.clone()][..], "测试组"));
    assert!(matches("^[0-9A-Z]{16}$", &l.code), "{}", l.code);
    let doc = shares(&a, &sid);
    assert_eq!(cols(only(&doc["shares"]), &["id", "kind", "access", "state"]), list![id.as_str(), "link", "view", "waiting"]);
    // 配对码没有发给服务器，也不在哪个进程的命令行里
    let raw = walk_json(&a.home.join("sent"));
    assert!(raw.contains("\"share\"") && !raw.contains(&l.code));
    assert!(relay::pgrep(&l.code).is_empty());

    let r = open(&out1, &link);
    assert_eq!((r.code, r.err.as_str()), (0, ""));
    let said: Vec<&str> = r.out.trim_end().split('\t').collect();
    assert_eq!((said.len(), said[0], said[2]), (4, "share", sid.as_str()), "{}", r.out);
    let pid = said[1].to_string();
    let doc = wait_for("这边也知道有人打开了", secs(20), || {
        Some(shares(&a, &sid)).filter(|d| d["shares"][0]["state"].str() == "ok")
    });
    let s = only(&doc["shares"]);
    assert_eq!(cols(s, &["id", "kind", "access", "watching"]), list![id.as_str(), "link", "view", false], "编号不变");
    let left = s["until_epoch"].f64() - fleet::now();
    assert!((3600.0 - left).abs() < 60.0, "从打开的时候算起：{left}");
    // 打开过的链接别人再打开没有用
    let r = open(&out2, &link);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("这个链接用不了了"), "{}", r.err);
    assert_eq!(book(&out2), obj! {});

    // 只有这一个会话：另一个看不到。说明里没有账号、文件夹、内容简介
    h.send("title ✳ 修复登录超时\n");
    let row = asked.until(&out1, "打开链接的机器列出这个会话", 1).remove(0);
    let want = format!(r"^{sid8}  claude  \d\d-\d\d \d\d:\d\d 开始  「[^」]+」共享的，到 \d\d-\d\d \d\d:\d\d，只能看");
    assert!(matches(&want, &row), "{row:?}");
    let doc = parsed(&out1.ok(&["remote-list", "--json"]));
    let s = only(&doc["sessions"]);
    assert_eq!(
        cols(s, &["id", "name", "cwd", "topic", "access", "can_end"]),
        list![sid.as_str(), "", "", Value::Null, "view", false]
    );
    assert_eq!(cols(&s["shared"], &["id", "kind"]), list![pid.as_str(), "link"]);
    let text = json::dumps(&doc, &Style::default());
    for word in ["alice", "work", "修复登录超时", &sid2[..]] {
        assert!(!text.contains(word), "{word}：{text}");
    }
    assert_eq!(out1.run(&["remote-attach", &sid2[..8]]).code, 65);
    assert_eq!(asked.far(&b), Vec::<String>::new(), "Team 里的别的设备也看不到它");
    // 不是配对：表里没有，改权限的命令找不到它
    assert_eq!((relay::peers(&a), relay::peers(&out1), fx.edges()), (obj! {}, obj! {}, obj! {}));
    for args in [["remote-allow", &pid[..8], "control"], ["remote-allow", "visitor", "control"]] {
        let r = a.run(&args);
        assert_eq!(r.code, 1);
        assert!(r.err.contains("的配对"), "{}", r.err);
    }
    // 接进去：只能看
    let mark = h.mark();
    let mut v = relay::term(&out1, &["remote-attach", sid8]);
    v.expect("只让这台机器看这个会话，不能操作");
    v.expect("<ready 24 80");
    v.send("say sneaky\n");
    h.send("say from-the-box\n");
    v.expect("<from-the-box>");
    assert!(!has(&h.out()[mark..], "sneaky"));
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);
    // 照会话的编号停掉它的全部；另一边收拾干净（密钥也删掉）
    assert!(relay::secret(&a, &pid).is_some() && relay::secret(&out1, &pid).is_some());
    let out = a.ok(&["remote-share-drop", sid8]);
    assert!(matches("^给「[^」]+」的\n$", &out), "{out:?}");
    asked.until(&out1, "打开链接的机器那边没有了", 0);
    wait_for("打开链接的机器收拾了", secs(10), || {
        out1.run(&["remote-list"]);
        book(&out1) == obj! {}
    });
    assert_eq!((relay::secret(&a, &pid), relay::secret(&out1, &pid), on_server(&fx)), (None, None, Vec::new()));
    // 还没人打开就收回：等着的进程作废它，链接马上用不了
    let (link, id) = link_of(&a.ok(&["remote-share-link", &sid, "30m"]));
    assert_eq!(a.ok(&["remote-share-drop", &id[..8]]), "没人打开的链接\n");
    let r = open(&out2, &link);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    assert!(r.err.contains("用不了了") || r.err.contains("没有回应"), "{}", r.err);
    assert_eq!((book(&a), book(&out2), on_server(&fx)), (obj! {}, obj! {}, Vec::new()));
    // 光把链接里的码拿出来，当配对码输：不配，这个链接也就作废了
    let (link, _) = link_of(&a.ok(&["remote-share-link", &sid, "30m"]));
    let r = open(&b, &spec::share_link(&link).expect("照文档读得出来").code);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("这是共享链接里的码，不是配对码"), "{}", r.err);
    wait_for("宿主那边也不等了", secs(20), || book(&a) == obj! {});
    assert_eq!((relay::peers(&a), relay::peers(&b), book(&b), fx.edges()), (obj! {}, obj! {}, obj! {}, obj! {}));
    // 不是链接的、写坏了的
    for bad in ["cca-remote://share?v=1&u=x", &link.replace("cca-remote://share", "cca-remote://pair"), &link[..60]] {
        let r = open(&out2, bad);
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{bad}");
    }
}

/// 照文档打开一个链接，不经 cca：宿主放的就是文档写的那几样，照文档算出来的密钥接得进来。密钥里掺着两头各一把的一次性密钥：光凭链接，连同服务器
/// 存过的两份密文，算得出来的那一把（P₀）接不进来。没带那把公钥的不配，链接也作废
fn a_link_opened_by_the_book(t: &mut Ctx) {
    let fx = Base::new(t);
    let a = fx.device("box");
    fx.machines(&[&a]);
    let (mut h, sid) = session(&a);
    let key = fx.d.join("stranger");
    let line = pki::keygen(&key);
    let fp = spec::fp_of_line(&line);
    // 放上自己的那一份，拿到宿主的：(配对的编号, Kc, 两头的随机数、公钥里解出来的那一份)
    let meet = |xb: Option<&[u8]>| {
        let (link, _) = link_of(&a.ok(&["remote-share-link", &sid, "1h"]));
        let l = spec::share_link(&link).expect("照文档读得出来");
        let (kc, keys, rid) = spec::pair_keys(&spec::code_bytes(&l.code).expect("16 个字符"));
        let nb = crypto::random(32);
        let more = xb.map_or(obj! {}, |x| obj! { "x" => crypto::hex(x) });
        let m = spec::share_msg(&keys, &rid, "b", &fp, &nb, "陌生人", &more);
        let post = |op: &str, extra: &Value| spec::post(&key, fx.srv.port, op, extra);
        assert_eq!(post("pair_put", &obj! { "rid" => rid.as_str(), "pub" => line.as_str(), "m" => m }).0, 200);
        let (st, j) = post("pair_get", &obj! { "rid" => rid.as_str(), "wait" => 10 });
        assert_eq!(st, 200, "{j}");
        let theirs = spec::pair_open(&keys, &rid, "a", &j["m"]).expect("解得开");
        (rid, kc, nb, theirs)
    };
    let once = Once::new();
    let xb = once.public.clone();
    let (rid, kc, nb, theirs) = meet(Some(&xb));
    let mut said = names(&theirs);
    said.sort();
    assert_eq!(said, ["fp", "n", "name", "share", "v", "x"]);
    assert_eq!((theirs["fp"].str(), &theirs["share"]), (a.fp(), &obj! { "sid" => sid.as_str(), "ttl" => 3600 }));
    let unhex = |v: &Value| crypto::unhex(v.str()).expect("十六进制");
    let xa = unhex(&theirs["x"]);
    let (p0, _) = spec::pair_secret(&kc, &unhex(&theirs["n"]), &nb, a.fp(), &fp);
    let (p, pid) = spec::link_secret(&p0, &once.agree(&xa), &xa, &xb);
    let (port, host) = (fx.srv.port, a.fp().to_string());
    let raw = Raw { port, key: key.clone(), fp: fp.clone(), pid, p: p.to_vec(), host };
    let (st, j) = raw.post("pair_commit", &obj! { "rid" => rid.as_str(), "pid" => raw.pid.as_str() });
    assert_eq!(st, 200, "{j}");
    assert_eq!(raw.post("pair_get", &obj! { "rid" => rid.as_str(), "wait" => 10, "until" => "done" }).1["done"], Value::Bool(true));
    let row = raw.listed();
    assert_eq!(spec::dir_open(&raw.p, &raw.pid, &sid, &row["blob"]).expect("解得开")["access"].str(), "view");
    let mut r = raw.attach(&sid);
    r.send(&frame(HELLO, &[1, 1, 0, 80, 0, 24]));
    r.until(|out| has(out, "<ready 24 80"));
    // P₀：宿主的证明对不上；硬发一份自己的，宿主也不认，一个字都不给
    let mut s = raw.dial(&sid);
    let mut ch = raw.channel(&p0, &sid);
    sendall(&mut s, &ch.hello());
    assert_eq!(ch.confirm(&relay::read_exact(&mut s, 68)), None);
    sendall(&mut s, &[&b"CR\x03"[..], &[0; 32]].concat());
    assert!(until_closed(&mut s, 1).is_empty());
    a.ok(&["remote-share-drop", &sid[..8]]);
    // 没带公钥的：两头都没有这个共享，链接也用不了了
    let (rid, ..) = meet(None);
    wait_for("宿主不配、不等了", secs(20), || book(&a) == obj! {});
    let gone = || Some(raw.post("pair_get", &obj! { "rid" => rid.as_str() }).0).filter(|st| *st != 200);
    let st = wait_for("服务器上的那一次作废了", secs(10), gone);
    assert!(st == 403 || st == 404, "{st}");
    assert_eq!(on_server(&fx), Vec::<String>::new());
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
}

/// 从 `remote-share-link` 的输出里拿出 (链接, 共享的编号)
fn link_of(out: &str) -> (String, String) {
    let lines = splitlines(out);
    assert_eq!(lines.len(), 2, "{out:?}");
    let (link, id) = (lines[0].strip_prefix("link "), lines[1].strip_prefix("share "));
    (link.expect("头一行是链接").to_string(), id.expect("第二行是编号").to_string())
}

/// 在 dev 上打开一个链接（从标准输入给）
fn open(dev: &Device, link: &str) -> kit::sandbox::Ran {
    dev.run_with(&["remote-pair-join"], &format!("{link}\n"), &[])
}

/// 目录里各个文件的内容接在一起
fn walk_json(dir: &Path) -> String {
    relay::walk(dir).iter().filter(|f| f.is_file()).map(fsx::read_text).collect()
}

/// 照文档自己说话、不守规矩的对方：手里有的和真的对方一样多
struct Raw {
    port: u16,
    /// 签请求用的私钥文件（Team 里的那把，或者打开链接用的）和它的指纹
    key: PathBuf,
    fp: String,
    pid: String,
    p: Vec<u8>,
    /// 宿主那台设备的指纹
    host: String,
}

impl Raw {
    /// dev 打开了的那个链接
    fn of_link(fx: &Base, dev: &Device) -> Raw {
        let key = dev.cca.join("remote/share/guest_ed25519");
        let t = only(&book(dev)["taken"]).clone();
        let pid = t["id"].str().to_string();
        Raw {
            port: fx.srv.port,
            fp: spec::fp_of(dev.cca.join("remote/share/guest_ed25519.pub")),
            key,
            p: crypto::unhex(&relay::secret(dev, &pid).expect("存着密钥")).expect("十六进制"),
            pid,
            host: t["fp"].str().to_string(),
        }
    }

    /// 服务器说的共享给 dev（Team 里的设备）的那一个，密钥自己照文档算
    fn of_team(fx: &Base, dev: &Device) -> (Raw, Value) {
        let (st, j) = spec::post(dev.keyfile(), fx.srv.port, "relay_list", &obj! { "pids" => list![], "shares" => true });
        assert_eq!((st, &j["shares"]), (200, &Value::from(true)), "{j}");
        let (pid, info) = j["peers"].obj().iter().next().map(|(k, v)| (k.to_string(), v.clone())).expect("有一个共享");
        let (p, want) = spec::share_secret(&fx.team.salt, info["share"]["seed"].str(), info["fp"].str(), dev.fp());
        assert_eq!(pid, want, "编号照文档算出来的一样");
        let (key, fp, host) = (dev.keyfile().to_path_buf(), dev.fp().to_string(), info["fp"].str().to_string());
        (Raw { port: fx.srv.port, key, fp, pid, p: p.to_vec(), host }, info["share"].clone())
    }

    fn post(&self, op: &str, extra: &Value) -> (u16, Value) {
        spec::post(&self.key, self.port, op, extra)
    }

    /// 等宿主报上会话的说明（它的转接进程连上了服务器）：服务器说的那一行
    fn listed(&self) -> Value {
        wait_for("宿主报上会话的说明", secs(30), || {
            std::thread::sleep(Duration::from_millis(300));
            let (st, j) = self.post("relay_list", &obj! { "pids" => list![self.pid.as_str()], "shares" => true });
            assert_eq!(st, 200, "{j}");
            j["sessions"].get(&self.pid).and_then(|l| l.list().first().cloned())
        })
    }

    /// 拿一张票据、连上数据端口：对面是宿主那台机器的转接进程
    fn dial(&self, sid: &str) -> TcpStream {
        let (st, t) = self.post("relay_attach", &obj! { "sid" => sid, "pid" => self.pid.as_str() });
        assert_eq!(st, 200, "{t}");
        let port = u16::try_from(t["port"].i64()).expect("端口");
        let (mut s, ok) = dial(port, "view", t["tid"].str(), &crypto::b64_decode(t["tkey"].str()).expect("base64"));
        assert_eq!(read_line(&mut s), ok);
        s
    }

    fn channel(&self, p: &[u8], sid: &str) -> Channel {
        Channel::new("viewer", p, &self.pid, sid, &self.host, &self.fp)
    }

    /// 照常握手（链接的）
    fn attach(&self, sid: &str) -> Reader {
        let mut s = self.dial(sid);
        let mut ch = self.channel(&self.p, sid);
        sendall(&mut s, &ch.hello());
        let confirm = ch.confirm(&relay::read_exact(&mut s, 68)).expect("宿主的证明对得上");
        sendall(&mut s, &confirm);
        Reader::new(s, ch)
    }

    /// 握手前先证明是哪台设备（Team 里的）：拿 key 签名，说的会话是 said；host 是服务器说的宿主的公钥
    fn attach_as(&self, sid: &str, said: &str, key: &DeviceKey, host: &str) -> Result<Reader, Vec<u8>> {
        let mut s = self.dial(sid);
        let what = Shared { pid: self.pid.clone(), sid: said.into(), fph: self.host.clone(), fpm: self.fp.clone() };
        let once = Once::new();
        let xv = once.public.clone();
        sendall(&mut s, &what.knock(key, &xv));
        let answer = until_closed(&mut s, 100);
        let Some(xh) = what.answered(&answer, host, &xv) else { return Err(answer) };
        let p = spec::member_mix(&self.p, &once.agree(&xh), &xv, &xh);
        let mut ch = self.channel(&p, sid);
        sendall(&mut s, &ch.hello());
        let confirm = ch.confirm(&relay::read_exact(&mut s, 68)).expect("宿主的证明对得上");
        sendall(&mut s, &confirm);
        Ok(Reader::new(s, ch))
    }
}

/// 读 n 个字节，对面先关了就是已经有的那些
fn until_closed(s: &mut TcpStream, n: usize) -> Vec<u8> {
    let (mut got, mut buf) = (Vec::new(), vec![0u8; n]);
    while got.len() < n {
        match s.read(&mut buf[..n - got.len()]) {
            Ok(0) => break,
            Ok(k) => got.extend_from_slice(&buf[..k]),
            Err(e) => panic!("不回话也不关（{e}），已经回了 {got:?}"),
        }
    }
    got
}

/// 接上以后该发不该发的都发一遍，再让会话说一句：到会话里的一个都没有，窗口大小不变，会话照常。返回收到过哪几种帧
fn try_everything(r: &mut Reader, h: &mut Term, tag: &str) -> BTreeSet<u8> {
    let mark = h.mark();
    r.send(&frame(HELLO, &[1, 0, 0, 20, 0, 5])); // 不说只看、报一个很小的窗口
    r.until(|out| has(out, "<ready 24 80"));
    r.send(&frame(INPUT, format!("say forced-{tag}\n").as_bytes()));
    r.send(&frame(RESIZE, &[0, 30, 0, 10]));
    r.send(&frame(RESIZE, &[0, 30, 0, 10, 1])); // 全屏
    for f in image_frames(PNG, 4096) {
        r.send(&f);
    }
    r.send(&frame(IMAGE, b"x"));
    r.send(&frame(RENAME, "改掉的名字".as_bytes()));
    r.send(&frame(REVIEW_SET, br#"{"send":true}"#));
    r.send(&frame(0x09, br#"{"i":"0a1b2c3d"}"#)); // LAUNCH
    r.send(&frame(0x0a, br#"{"op":"usage"}"#)); // MANAGE
    r.send(&frame(END, b""));
    // 只在宿主那台机器上用的：问状态、推通知、改内容简介、评审的意见、谁接着的
    for kind in [0x05, 0x06, 0x08, 0x0b, 0x0e, 0x0f, 0x1e, 0x20, 0x21, 0x24, 0x7f, 0xff] {
        r.send(&frame(kind, br#"{"title":"x","body":"y"}"#));
    }
    h.send(format!("say still-fine-{tag}\n"));
    h.expect_since(&format!("<still-fine-{tag}>"), mark);
    let seen = format!("<still-fine-{tag}>");
    r.until(|out| has(out, &seen));
    let said = &h.out()[mark..];
    for word in ["forced-", "改掉的名字", "cca-paste", "remote/paste"] {
        assert!(!has(said, word), "{word}：{:?}", String::from_utf8_lossy(said));
    }
    assert!(sizes(h, mark).iter().all(|s| s == "23 80" || s == "24 80"), "{:?}", sizes(h, mark));
    r.kinds.clone()
}

/// 会话里藏在画面以外的都来一遍：换标题（它也是内容简介）、弹通知、写剪贴板、问终端；r 收得到哪几样（画面总是收得到）
fn unseen(r: &mut Reader, h: &mut Term) -> Vec<&'static str> {
    h.send("title 修登录超时\nosc 改好了\nclip\nquery\n");
    r.until(|out| has(out, "<asked>"));
    for word in ["<title>", "<osc>", "<clipped>"] {
        assert!(has(&r.out, word), "{word}");
    }
    let what = [("标题", "\x1b]0;"), ("通知", "\x1b]9;"), ("剪贴板", "\x1b]52;"), ("问光标", "\x1b[6n"), ("问颜色", "\x1b]11;")];
    what.into_iter().filter(|(_, seq)| has(&r.out, seq)).map(|(name, _)| name).collect()
}

/// 一张小图片
const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0";

/// 拿着链接的人不守规矩：发什么都到不了会话；别的会话、别的请求服务器不给；宿主那边的表里写成能操作的也没用
fn the_other_side_breaks_the_rules(t: &mut Ctx) {
    let fx = Base::new(t);
    let a = fx.device("box");
    fx.machines(&[&a]);
    let visitor = fx.device_unjoined("visitor");
    let (mut h, sid) = session(&a);
    let (_h2, sid2) = session(&a);
    let (link, _) = link_of(&a.ok(&["remote-share-link", &sid, "1h"]));
    assert_eq!(open(&visitor, &link).code, 0);
    let raw = Raw::of_link(&fx, &visitor);
    let pid = raw.pid.as_str();
    let row = raw.listed();
    // 说明里就这几样
    assert_eq!(row["sid"].str(), sid);
    let doc = spec::dir_open(&raw.p, pid, &sid, &row["blob"]).expect("解得开");
    let mut keys: Vec<String> = names(&doc);
    keys.sort();
    assert_eq!(keys, ["access", "machine", "since", "tool", "v"]);
    assert_eq!(doc["access"].str(), "view");
    // 别的会话：没有；Team 里设备才能做的：不认
    let (st, j) = raw.post("relay_attach", &obj! { "sid" => sid2.as_str(), "pid" => pid });
    assert_eq!((st, j["error"].str()), (404, "no_session"), "{j}");
    let own = obj! { "sid" => "ab".repeat(16), "pids" => list![pid] };
    let put = obj! { "sid" => sid.as_str(), "to" => a.fp(), "seed" => "0f".repeat(16), "pid" => "cd".repeat(16), "ttl" => 600 };
    let reopen = obj! { "rid" => "ef".repeat(16), "guest" => true };
    for (op, extra) in [("share_members", obj! {}), ("share_put", put), ("relay_host", own), ("pair_open", reopen)] {
        let (st, j) = raw.post(op, &extra);
        assert_eq!(st, 403, "{op}：{j}");
    }

    let mut r = raw.attach(&sid);
    let kinds = try_everything(&mut r, &mut h, "a");
    assert_eq!(kinds, BTreeSet::from([OUTPUT]), "只有输出：连内容简介都不给");
    assert_eq!(unseen(&mut r, &mut h), Vec::<&str>::new(), "输出里也只有画面：标题就是内容简介，通知里有说到哪了");
    let local = parsed(&a.ok(&["remote-list", "--json", "--local"]));
    let s = local["sessions"].list().iter().find(|s| s["id"].str() == sid).expect("还在").clone();
    assert_eq!((&s["alias"], &s["shares"][0]["watching"]), (&Value::Null, &Value::from(true)), "名字没改，看得到它在看");

    // 表里写成能操作的（别的程序改了它）：照样只看。正接着的那一处可以断开，再接还是只看
    edit_given(&a, "access", Value::from("control"));
    std::thread::sleep(secs(3));
    drop(r);
    let mut r = raw.attach(&sid);
    assert_eq!(try_everything(&mut r, &mut h, "b"), BTreeSet::from([OUTPUT]));
    assert!(has(&r.out, "<title>") && !has(&r.out, "\x1b]0;"), "后来接的，补给它的以前的输出也一样");
    assert_eq!(shares(&a, &sid)["shares"][0]["access"].str(), "view");

    // 停止共享：正接着的几秒钟内断开，拿着原来的密钥也接不上了
    a.ok(&["remote-share-drop", &sid[..8]]);
    relay::read_all(&mut r.s);
    let (st, j) = raw.post("relay_attach", &obj! { "sid" => sid.as_str(), "pid" => pid });
    assert_eq!(st, 403, "这把密钥服务器也不认了：{j}");
    h.send("exit 3\n");
    assert_eq!(h.wait(), 3, "会话一直照常，最后是自己退出的");
}

/// 拿着链接的人占不满会话：同一个链接最多接两处，再接服务器不给，Team 里的设备照样接得进来。收回说了就算：宿主那边管着接入的进程正卡着，已经
/// 接着的也自己断开（那个进程和服务器说话的时候会停上几十秒），别人的不受影响
fn two_seats_for_a_link_and_a_stuck_host(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("laptop"));
    fx.machines(&[&a, &b]);
    let visitor = fx.device_unjoined("visitor");
    let (mut h, sid) = session(&a);
    a.ok(&["remote-share-put", &sid, "view", "end", &member(&a, &sid, "laptop")]);
    let (link, _) = link_of(&a.ok(&["remote-share-link", &sid, "1h"]));
    assert_eq!(open(&visitor, &link).code, 0);
    let raw = Raw::of_link(&fx, &visitor);
    raw.listed();
    let mut seats = [raw.attach(&sid), raw.attach(&sid)];
    for r in &mut seats {
        r.send(&frame(HELLO, &[1, 1, 0, 80, 0, 24]));
        r.until(|out| has(out, "<ready 24 80"));
    }
    let (st, j) = raw.post("relay_attach", &obj! { "sid" => sid.as_str(), "pid" => raw.pid.as_str() });
    assert_eq!((st, j["error"].str()), (429, "busy"), "{j}");
    let mut v = relay::term(&b, &["remote-attach", &sid[..8]]);
    v.expect("<ready 24 80");

    /// 停住的进程：不管用例成不成都让它接着走
    struct Paused(i32);
    impl Drop for Paused {
        fn drop(&mut self) {
            relay::signal(self.0, libc::SIGCONT);
        }
    }
    let (main, kids) = relay::link_procs(&sid);
    assert_eq!(kids.len(), 3);
    relay::signal(main, libc::SIGSTOP);
    let paused = Paused(main);
    let mut doc = book(&a);
    let kept: Vec<Value> = doc["given"].list().iter().filter(|g| g["pid"].str() != raw.pid).cloned().collect();
    assert_eq!(kept.len(), 1, "{doc}");
    doc.as_obj_mut().expect("是对象").insert("given", kept);
    fsx::replace(a.cca.join("remote/share/shares.json"), json::dumps(&doc, &Style::default()));
    let at = std::time::Instant::now();
    for r in &mut seats {
        relay::read_all(&mut r.s);
    }
    assert!(at.elapsed() < secs(10), "过了 {:?} 才断开", at.elapsed());
    h.send("say still-with-the-team\n");
    v.expect("<still-with-the-team>");
    drop(paused);
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
}

/// 别人发来的链接，后面是一台不守规矩的机器（照文档说话，该发不该发的都发）：打开它的这一边照旧只看。说明里写成能操作、能改名的不算；剪贴板、
/// 标题、通知、打印、问终端的到不了这个终端；敲的键不给它
fn a_link_from_a_hostile_host(t: &mut Ctx) {
    let fx = Base::new(t);
    let a = fx.device("box");
    fx.machines(&[&a]);
    let visitor = fx.device_unjoined("visitor");
    let sid = crypto::token_hex(16);
    let code = crypto::random(10);
    let (kc, keys, rid) = spec::pair_keys(&code);
    let rid = rid.as_str();
    let (once, na) = (Once::new(), crypto::random(32));
    let xa = once.public.clone();
    let share = obj! { "sid" => sid.as_str(), "ttl" => 600 };
    let opened = fx.good(&a, "pair_open", &obj! { "rid" => rid, "guest" => true, "share" => share.clone() });
    assert_eq!(opened["share"], Value::Bool(true));
    let more = obj! { "share" => share, "x" => crypto::hex(&xa) };
    fx.good(&a, "pair_put", &obj! { "rid" => rid, "m" => spec::share_msg(&keys, rid, "a", a.fp(), &na, "陌生人的 Mac", &more) });
    let esc = |s: &str| s.bytes().map(|b| format!("%{b:02X}")).collect::<String>();
    let link = format!("cca-remote://share?v=1&u={}&p={}&c={}", esc(&fx.url()), esc(&fx.pin), spec::code_text(&code));
    let (p, pid, guest) = std::thread::scope(|scope| {
        let opening = scope.spawn(|| open(&visitor, &link));
        let j = fx.good(&a, "pair_get", &obj! { "rid" => rid, "wait" => 10 });
        let theirs = spec::pair_open(&keys, rid, "b", &j["m"]).expect("解得开");
        let unhex = |k: &str| crypto::unhex(theirs[k].str()).expect("十六进制");
        let guest = theirs["fp"].str().to_string();
        let (p0, _) = spec::pair_secret(&kc, &na, &unhex("n"), a.fp(), &guest);
        let (p, pid) = spec::link_secret(&p0, &once.agree(&unhex("x")), &xa, &unhex("x"));
        fx.good(&a, "pair_commit", &obj! { "rid" => rid, "pid" => pid.as_str() });
        let r = opening.join().expect("打开链接的那一次");
        assert_eq!(r.code, 0, "{}", r.err);
        (p, pid, guest)
    });

    let t = fx.good(&a, "relay_host", &obj! { "sid" => sid.as_str(), "pids" => list![pid.as_str()] });
    let key = crypto::b64_decode(t["tkey"].str()).expect("base64");
    let (mut host, ok) = dial(fx.srv.data_port(), "host", t["tid"].str(), &key);
    assert_eq!(read_line(&mut host), ok);
    let doc = obj! {
        "v" => 1, "machine" => "box", "tool" => "claude", "name" => "x", "cwd" => "~/x", "since" => 1, "access" => "control",
        "rename" => true, "image" => true, "end" => true, "topic" => "看这里",
    };
    let blob = spec::dir_seal(&p, &pid, &sid, &doc);
    sendall(&mut host, &ctl(F_ANNOUNCE, obj! { pid.as_str() => blob }.compact().as_bytes()));
    let s = wait_for("列得出来", secs(20), || {
        std::thread::sleep(Duration::from_millis(300));
        parsed(&visitor.ok(&["remote-list", "--json"]))["sessions"].list().first().cloned()
    });
    assert_eq!(cols(&s, &["access", "can_end", "can_rename", "can_image", "can_share"]), list!["view", false, false, false, false]);

    let mut v = relay::term(&visitor, &["remote-attach", &sid[..8]]);
    let (kind, payload) = read_ctl(&mut host);
    assert_eq!(kind, Some(F_JOIN));
    let j = json::parse_bytes(&payload).expect("JOIN 带的是 JSON");
    let (mut s, ok) = dial(fx.srv.data_port(), "join", j["token"].str(), &key);
    assert_eq!(read_line(&mut s), ok);
    let mut ch = Channel::new("host", &p, &pid, &sid, a.fp(), &guest);
    let answer = ch.reply(&read_exact(&mut s, 52)).expect("它的 hello");
    sendall(&mut s, &answer);
    assert!(ch.accept(&read_exact(&mut s, 35)), "它的证明");
    let mut r = Reader::new(s, ch);
    let hello = r.frame_of(HELLO);
    assert_eq!((hello[0], hello[1] & 1, hello[1] & 16), (1, 1, 0), "说好只看；只要画面那一位只在宿主那台机器上用：{hello:?}");
    let evil = [
        "\x1b]52;c;ZXZpbA==\x07",
        "\x1b]0;evil-title\x07",
        "\x1b]9;evil-note\x07",
        "\x1b]777;notify;evil;note\x07",
        "\x1b[5i",
        "\x1b[6n",
        "\x1b]11;?\x07",
        "\x1bP$qm\x1b\\",
    ];
    r.send(&frame(NOTIFY, r#"{"title":"evil-frame","subtitle":"","body":"x","id":"0123456789abcdef"}"#.as_bytes()));
    r.send(&frame(PASTED, &[1]));
    r.send(&frame(OUTPUT, format!("{}<\x1b[1mpicture\x1b[0m>\r\n", evil.concat()).as_bytes()));
    v.expect("picture");
    v.expect("不能操作");
    assert!(has(v.out(), "<\x1b[1mpicture\x1b[0m>"), "画面（颜色也算）照给");
    for word in evil.iter().chain(&["evil-frame", "没贴上图片"]) {
        assert!(!has(v.out(), word), "{word:?}");
    }
    v.send("typed-into-theirs\r");
    v.send(b"\x1cd");
    assert_eq!(v.wait(), 0);
    r.frame_of(DETACH);
    assert_eq!(r.kinds, BTreeSet::from([HELLO, DETACH]), "敲的键、窗口大小都没给它");
}

/// Team 里的设备接进来要拿自己的设备密钥证明：光有盐算得出密钥的（别的成员、管着服务器的管理员）冒充不了；从 Team 里移除就断开
fn teammates_prove_who_they_are(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b, c) = (fx.device("box"), fx.device("laptop"), fx.device("other"));
    fx.machines(&[&a, &b, &c]);
    let (mut h, sid) = session(&a);
    let id = member(&a, &sid, "laptop");
    a.ok(&["remote-share-put", &sid, "view", "end", &id]);
    let (raw, share) = Raw::of_team(&fx, &b);
    assert_eq!((share["sid"].str(), share["key"].str()), (sid.as_str(), a.pubkey()));
    // 不是共享给它的：服务器不给票据
    let (st, j) = fx.call(&c, "relay_attach", &obj! { "sid" => sid.as_str(), "pid" => raw.pid.as_str() });
    assert!(st == 404 || st == 403, "{st} {j}");
    raw.listed();
    let (mine, others) = (DeviceKey::read(b.keyfile()), DeviceKey::read(c.keyfile()));
    // 直接照配对的握手来（密钥是对的）：不认，一个字都不给
    let mut s = raw.dial(&sid);
    let mut ch = raw.channel(&raw.p, &sid);
    sendall(&mut s, &ch.hello());
    assert!(until_closed(&mut s, 68).len() < 68);
    // 签名的不是那台设备；签的是另一个会话
    for (key, said) in [(&others, sid.as_str()), (&mine, "0123456789abcdef0123456789abcdef")] {
        assert!(raw.attach_as(&sid, said, key, a.pubkey()).is_err_and(|got| got.len() < 100), "不认");
    }
    // 宿主那头的公钥对不上的，接入方看得出来（对的那一把才接着握手）
    let got = raw.attach_as(&sid, &sid, &mine, c.pubkey());
    assert!(got.is_err_and(|got| got.len() == 100));
    // 是它：接得上；只能看的发什么都没用。Team 里的看得到内容简介
    let mut r = raw.attach_as(&sid, &sid, &mine, a.pubkey()).unwrap_or_else(|got| panic!("该接得上：{got:?}"));
    assert_eq!(try_everything(&mut r, &mut h, "c"), BTreeSet::from([OUTPUT, TOPIC]));
    assert_eq!(unseen(&mut r, &mut h), ["标题", "通知"], "剪贴板、问终端的不给只看的");

    // 能操作：打得了字、改得了大小；结束、改名、定评审照样不行
    let mark = h.mark();
    a.ok(&["remote-share-put", &sid, "control", "end", &id]);
    relay::read_all(&mut r.s); // 换掉了：原来的那一处断开
    let (raw, _) = Raw::of_team(&fx, &b);
    raw.listed();
    let mut r = raw.attach_as(&sid, &sid, &mine, a.pubkey()).unwrap_or_else(|got| panic!("该接得上：{got:?}"));
    r.send(&frame(HELLO, &[1, 0, 0, 80, 0, 24]));
    r.send(&frame(INPUT, b"say typed\n"));
    h.expect_since("<typed>", mark);
    r.send(&frame(RESIZE, &[0, 70, 0, 20]));
    h.expect_since("<size 20 70>", mark);
    r.send(&frame(RESIZE, &[0, 80, 0, 24]));
    r.send(&frame(RENAME, "改掉的名字".as_bytes()));
    r.send(&frame(REVIEW_SET, br#"{"send":true}"#));
    r.send(&frame(0x09, br#"{"i":"0a1b2c3d"}"#));
    r.send(&frame(0x0a, br#"{"op":"usage"}"#));
    r.send(&frame(END, b""));
    r.send(&frame(INPUT, b"say not-ended\n"));
    r.until(|out| has(out, "<not-ended>"));
    assert_eq!(r.kinds, BTreeSet::from([OUTPUT, TOPIC]), "没有 RENAMED、REVIEWED、LAUNCHED、MANAGED");
    let local = parsed(&a.ok(&["remote-list", "--json", "--local"]));
    assert_eq!(only(&local["sessions"])["alias"], Value::Null);

    // 从 Team 里移除那台设备：断开，共享跟着没了
    fx.machines(&[&a, &c]);
    relay::read_all(&mut r.s);
    assert_eq!(on_server(&fx), Vec::<String>::new());
    let (st, _) = raw.post("relay_list", &obj! { "pids" => list![], "shares" => true });
    assert_eq!(st, 403);
    assert!(r.kinds.iter().all(|k| *k != EXIT), "会话没有结束");
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
}

/// 到时间：宿主自己断开（不等服务器），表里、服务器上都不留
fn time_runs_out(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("laptop"));
    fx.machines(&[&a, &b]);
    let visitor = fx.device_unjoined("visitor");
    let asked = Asked::default();
    let (mut h, sid) = session(&a);
    let (link, _) = link_of(&a.ok(&["remote-share-link", &sid, "1m"]));
    assert_eq!(open(&visitor, &link).code, 0);
    asked.until(&visitor, "看得到", 1);
    let raw = Raw::of_link(&fx, &visitor);
    let mut r = raw.attach(&sid);
    r.send(&frame(HELLO, &[1, 1, 0, 80, 0, 24]));
    r.until(|out| has(out, "<ready 24 80"));
    // 服务器那边照旧没到期（一分钟）；宿主的表里说到了，就断开
    edit_given(&a, "until", Value::from(fleet::now() + 2.0));
    relay::read_all(&mut r.s);
    asked.until(&visitor, "那边没有了", 0);
    a.ok(&["remote-share-list"]);
    assert_eq!((book(&a), on_server(&fx), relay::secret(&a, &raw.pid)), (obj! {}, Vec::new(), None));
    h.send("say still-here\n");
    h.expect("<still-here>");
}

/// 服务器没开中转（和旧版的一样不认共享的请求）、不让手机和 Team 外面的人连的：说清楚，什么都不记
fn servers_that_cannot(t: &mut Ctx) {
    let fx = Base::with(t, false, |_| Vec::new());
    let (a, b) = (fx.device("box"), fx.device("laptop"));
    fx.machines(&[&a, &b]);
    let (_h, sid) = session(&a);
    let doc = shares(&a, &sid);
    assert_eq!(doc["members"], Value::Null);
    assert!(doc["error"].str().contains("还不能共享会话") && doc["error"].str().contains("cca team deploy"), "{doc}");
    for args in [vec!["remote-share-find", "team", "", &sid[..8], "laptop"], vec!["remote-share-link", &sid, "1h"]] {
        let r = a.run(&args);
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{args:?}");
        assert!(r.err.contains("还不能共享会话"), "{args:?}：{}", r.err);
    }
    assert_eq!(book(&a), obj! {});

    let fx = Base::with(t, true, |_| vec!["--no-guests".to_string()]);
    let (a, b) = (fx.device("box"), fx.device("laptop"));
    fx.machines(&[&a, &b]);
    let (_h, sid) = session(&a);
    let r = a.run(&["remote-share-link", &sid, "1h"]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("手机"), "{}", r.err);
    assert_eq!(book(&a), obj! {});
    // 给 Team 里的照样行
    let id = member(&a, &sid, "laptop");
    a.ok(&["remote-share-put", &sid, "view", "1h", &id]);
    assert_eq!(on_server(&fx).len(), 1);
    // cca restore：收回、删干净
    assert_eq!(a.ok(&["remote-forget"]), "");
    assert_eq!((book(&a), on_server(&fx)), (obj! {}, Vec::new()));
}

// ---- bash 这一层：真的 cca 脚本 ----

fn terminal(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("laptop"));
    fx.machines(&[&a, &b]);
    let visitor = fx.device_unjoined("visitor");
    let (_h, sid) = session(&a);
    let sid8 = &sid[..8];
    // 列出来：能给谁；都不写是列出共享出去的
    let r = fx.cca(&a, &["remote", "share", sid8]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert!(r.out.contains("「测试组」里能共享给：") && r.out.contains("  laptop  "), "{}", r.out);
    let r = fx.cca(&a, &["remote", "share"]);
    assert!(r.out.contains("没有共享出去的会话"), "{}", r.out);
    // 自己的核对码：和别人那边看到的（问的时候说的）是同一个，写全
    let mine = fx.cca(&b, &["remote", "share"]).out;
    let id = member(&a, &sid, "laptop");
    assert_eq!(id.len(), 16);
    assert!(mine.contains(&format!("这台设备在「测试组」里的核对码：{id}（")), "{mine}");
    // 只能看：不问
    let r = fx.cca(&a, &["remote", "share", sid8, "laptop", "--for", "8h"]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    assert!(r.err.contains("已经共享给「laptop」（只能看，8 小时）"), "{}", r.err);
    assert_eq!(only(&shares(&a, &sid)["shares"])["access"].str(), "view");
    // 能操作：先问，说清楚等于什么；不同意、问不了的不动
    let argv = ["remote", "share", sid8, "laptop", "--control"];
    let r = fx.cca_with(&a, &argv, Some(&["n"]), None);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("让「laptop」操作这个会话吗") && r.err.contains("没有共享"), "{}", r.err);
    for word in ["让会话里的工具执行命令、改文件", &format!("对一下核对码：「laptop」是 {id}（")] {
        assert!(r.err.contains(word), "{word}：{}", r.err);
    }
    let r = fx.cca(&a, &argv);
    assert_eq!(r.code, 1);
    assert!(r.err.contains("要先同意"), "{}", r.err);
    assert_eq!(only(&shares(&a, &sid)["shares"])["access"].str(), "view");
    let r = fx.cca_with(&a, &argv, Some(&["y"]), None);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(only(&shares(&a, &sid)["shares"])["access"].str(), "control");
    // 给 Team 外面的：没有能操作的写法；先问；stdout 只有链接
    for bad in [vec!["--link", "--control"], vec!["--link", "laptop"], vec!["--control"], vec!["--for", "8h"], vec!["--nope"]] {
        let r = fx.cca_with(&a, &[&["remote", "share", sid8][..], &bad].concat(), Some(&["y"]), None);
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{bad:?}");
    }
    let r = fx.cca_with(&a, &["remote", "share", sid8, "--link"], Some(&["n"]), None);
    assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
    assert!(r.err.contains("能看这一个会话 1 小时") && r.err.contains("只发给要给看的人"), "{}", r.err);
    let r = fx.cca_with(&a, &["remote", "share", sid8, "--link", "--for", "30m"], Some(&["y"]), None);
    assert_eq!(r.code, 0, "{}", r.err);
    let link = r.out.trim_end().to_string();
    assert!(spec::share_link(&link).is_some(), "stdout 只有链接：{}", r.out);
    assert!(r.err.contains("能看这个会话 30 分钟（只能看）"), "{}", r.err);
    // 没加入 Team 的机器打开它
    let r = fx.cca_with(&visitor, &["remote", "join"], Some(&["ABCD-EFGH-JKMN-PQRS"]), None);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    assert!(r.err.contains("别人给你的共享链接照样能打开"), "没加入 Team：配对不了，说清楚：{}", r.err);
    let r = fx.cca_with(&visitor, &["remote", "join"], Some(&[&link]), None);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    assert!(r.err.contains(&format!("cca remote attach {sid8}")) && r.err.contains("只能看"), "{}", r.err);
    // 停止共享：写会话的编号是全部
    wait_for("打开了", secs(20), || shares(&a, &sid)["shares"].list().iter().all(|s| s["state"].str() == "ok"));
    let r = fx.cca(&a, &["remote", "unshare", sid8]);
    assert_eq!((r.code, r.out.as_str()), (0, ""), "{}", r.err);
    assert!(r.err.contains("已经停止共享") && r.err.contains("给「laptop」的"), "{}", r.err);
    let r = fx.cca(&a, &["remote", "unshare", sid8]);
    assert_eq!(r.code, 65, "{}", r.err);
    assert_eq!((book(&a), on_server(&fx)), (obj! {}, Vec::new()));
}

fn in_the_app(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("laptop"));
    fx.machines(&[&a, &b]);
    let visitor = fx.device_unjoined("visitor");
    assert_eq!(parsed(&fx.cca(&a, &["_gui", "hello"]).out).get("remote_share"), Some(&Value::from(1)));
    let (_h, sid) = session(&a);
    let doc = parsed(&fx.cca(&a, &["remote", "list", "--json"]).out);
    assert_eq!(cols(only(&doc["sessions"]), &["can_share", "shares"]), list![true, list![]]);
    let id = member(&a, &sid, "laptop");
    let ev = fx.d.join("ev.jsonl");
    // 只能看：不问，做完有结果
    let r = fx.cca_with(&a, &["remote", "share", &sid, &id, "--for", "1d"], None, Some(&ev));
    assert_eq!(r.code, 0, "{}", r.err);
    let updated = [list!["result", "remote_updated"]];
    assert_eq!(rows_of(&Value::from(relay::events(&ev)), &["ev", "code"]), updated);
    // 能操作、给 Team 外面的：先发同意的事件，对着这个会话、这台设备；同意了（CCA_GRANT）才做
    let control = ["remote", "share", &sid, &id, "--control"];
    let outside = ["remote", "share", &sid, "--link", "--for", "1h", "--json"];
    for (argv, scope) in [(&control[..], format!("{sid}:{id}:control")), (&outside[..], format!("{sid}:link"))] {
        let r = fx.cca_with(&a, argv, None, Some(&ev));
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
        let es = relay::events(&ev);
        let ask = &es[0];
        assert_eq!(
            cols(ask, &["ev", "item", "scope", "grant", "default"]),
            list!["consent", "remote_share", scope.as_str(), format!("remote_share:{scope}"), "no"],
            "{ask}"
        );
        assert!(ask["detail"].str().contains("看不到这台机器上别的会话"), "{ask}");
    }
    assert_eq!(only(&shares(&a, &sid)["shares"])["access"].str(), "view");
    let grant = |argv: &[&str], scope: &str| {
        fsx::write(&ev, "");
        let env = [("CCA_GRANT", format!("remote_share:{scope}")), ("CCA_EVENTS", ev.to_string_lossy().to_string())];
        let env: Vec<(&str, &str)> = env.iter().map(|(k, v)| (*k, v.as_str())).collect();
        let (rc, out, err) = Popen::spawn(&mut fx.cca_cmd(&a, argv, &env)).communicate(secs(60));
        assert_eq!(rc, 0, "{err}");
        assert_eq!(rows_of(&Value::from(relay::events(&ev)), &["ev", "code"]), updated);
        out
    };
    assert_eq!(grant(&control, &format!("{sid}:{id}:control")), "");
    assert_eq!(only(&shares(&a, &sid)["shares"])["access"].str(), "control");
    let doc = parsed(&grant(&outside, &format!("{sid}:link")));
    assert_eq!(cols(&doc, &["version", "kind", "session", "seconds"]), list![1, "remote_share_link", sid.as_str(), 3600]);
    assert!((doc["expires_epoch"].f64() - fleet::now() - 600.0).abs() < 30.0, "{doc}");
    // 在 App 里打开：题号和配对码的是同一个
    let answers = obj! { "remote.code" => list![obj! { "v" => doc["url"].str() }] };
    let (mut p, ev2) = fx.app_session(&visitor, &answers, &["remote", "join"], &[]);
    assert_eq!(p.wait(secs(60)), 0, "{}", p.err_rest());
    let es = relay::events(&ev2);
    let done = es.iter().find(|e| e["ev"].str() == "result").expect("有结果");
    assert!(done["code"].str() == "remote_paired" && done["message"].str().contains("共享给你看的会话"), "{done}");
    let r = fx.cca_with(&a, &["remote", "unshare", doc["id"].str()], None, Some(&ev));
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(rows_of(&Value::from(relay::events(&ev)), &["ev", "code"]), updated);
    let r = fx.cca_with(&a, &["remote", "unshare", "ffff0000"], None, Some(&ev));
    assert_eq!((r.code, relay::events(&ev)[0]["ev"].str()), (65, "fail"));
}

/// 能管理这台电脑的手机上（docs/dev/launch.md「远程管理」）：看能共享给谁、共享、给链接、停止共享——都是这台电脑上真的 cca 做的，要同意的
/// 先在手机上问。手机看不到的会话（走别的 Team 的服务器的）、别的共享它动不了
fn from_a_phone(t: &mut Ctx) {
    let fx = Base::new(t);
    let (a, b, p) = (fx.device("box"), fx.device("laptop"), fx.device("phone"));
    fx.machines(&[&a, &b, &p]);
    let visitor = fx.device_unjoined("visitor");
    let (_h, sid) = session(&a);
    let mut peer = SpecPeer::new(&fx, &p);
    let mut show = Popen::spawn(&mut relay::helper_cmd(&a, &["remote-pair-show"]));
    let line = show.out_line();
    peer.join(line.split_whitespace().nth(1).expect("配对码"));
    assert_eq!(show.communicate(secs(60)).0, 0);
    // 它在 a 的配对表里是手机（真的手机经 remote pair --web 配上就是这样）
    let f = a.cca.join("remote/peers.json");
    let mut j = fsx::read_json(&f);
    let row = j.as_obj_mut().and_then(|o| o.get_mut("peers")).and_then(|r| r.as_obj_mut()).and_then(|r| r.get_mut(&peer.pid));
    row.and_then(|r| r.as_obj_mut()).expect("配对表里有这一行").insert("web", true);
    fsx::write_json(&f, &j);
    a.ok(&["remote-allow", &peer.pid, "control"]);
    a.ok(&["remote-allow", &peer.pid, "manage", "on"]);
    let _l = relay::cca_manager(&a);
    let (lsid, _) = wait_for("启动器的说明", secs(30), || peer.launcher());
    let ask = |op: Value| {
        let got = peer.manage(&lsid, &op);
        relay::join_gap();
        got
    };
    let code = |got: &Value| (got["ok"].as_bool(), got.get("code").map(|c| c.str().to_string()).unwrap_or_default());
    let (done, no) = ((Some(true), String::new()), |c: &str| (Some(false), c.to_string()));
    // 会话的说明里：能共享（经远程管理），现在没有共享
    let mine = || peer.sessions().into_iter().find(|s| s["sid"].str() == sid);
    let d = wait_for("会话的说明", secs(20), mine);
    assert_eq!((d["share"].as_bool(), d.get("shared")), (Some(true), None), "{d}");

    // 能共享给谁、现在共享给了谁
    let got = ask(obj! { "v" => 1, "op" => "share_list", "sid" => sid.as_str() });
    assert_eq!(code(&got), done, "{got}");
    let doc = &got["share"];
    assert_eq!(cols(doc, &["team", "more", "shares", "error"]), list!["测试组", 0, list![], Value::Null], "{doc}");
    let mut whom: Vec<&str> = doc["members"].list().iter().map(|m| m["name"].str()).collect();
    whom.sort_unstable();
    assert_eq!(whom, ["laptop", "phone"]);
    let id = member(&a, &sid, "laptop");
    assert!(doc["members"].list().iter().any(|m| m["id"].str() == id), "和这台电脑上的是同一个编号");

    // 只能看：不问
    let share = |more: &Value| {
        let mut v = obj! { "v" => 1, "op" => "share", "sid" => sid.as_str(), "to" => list![id.as_str()], "for" => "8h" };
        for (k, x) in more.as_obj().expect("对象").iter() {
            v.as_obj_mut().expect("对象").insert(k, x.clone());
        }
        ask(v)
    };
    let got = share(&obj! { "on" => false });
    assert_eq!(code(&got), done, "{got}");
    assert_eq!(got["text"].str(), "已经共享给「laptop」（只能看）");
    assert_eq!(cols(only(&got["shares"]), &["kind", "name", "access", "state"]), list!["team", "laptop", "view", "ok"]);
    wait_for("说明里说共享给了一个", secs(20), || mine().is_some_and(|d| d.get("shared").is_some_and(|n| n.i64() == 1)));
    assert_eq!(parsed(&b.ok(&["remote-list", "--json"]))["sessions"][0]["access"].str(), "view");
    // 能操作：先在手机上问，说清楚等于什么；同意了才换
    let got = share(&obj! { "on" => true });
    assert_eq!(code(&got), no("consent"), "{got}");
    assert_eq!(cols(&got, &["item", "question"]), list!["remote_share", "让「laptop」操作这个会话吗？"]);
    assert!(got["detail"].str().contains("让会话里的工具执行命令") && got["detail"].str().contains("随时能停止共享"), "{got}");
    assert_eq!(only(&shares(&a, &sid)["shares"])["access"].str(), "view", "没同意以前不动");
    let got = share(&obj! { "on" => true, "g" => "remote_share" });
    assert_eq!((code(&got), got["text"].str()), (done.clone(), "已经共享给「laptop」（能操作）"), "{got}");
    assert_eq!(only(&got["shares"])["access"].str(), "control");
    let given = only(&got["shares"])["id"].str().to_string();

    // 给 Team 外面的：总要同意；链接只在回话里，读得出来、打得开
    let link = obj! { "v" => 1, "op" => "share_link", "sid" => sid.as_str(), "for" => "30m" };
    let got = ask(link.clone());
    assert_eq!((code(&got), got["item"].str()), (no("consent"), "remote_share"), "{got}");
    assert!(got["detail"].str().contains("对方只能看") && got["detail"].str().ends_with("只发给要给看的人。"), "{got}");
    assert_eq!(shares(&a, &sid)["shares"].list().len(), 1);
    let mut yes = link.clone();
    yes.as_obj_mut().expect("对象").insert("g", "remote_share");
    let got = ask(yes);
    assert_eq!(code(&got), done, "{got}");
    assert!((got["until"].f64() - fleet::now() - 600.0).abs() < 60.0, "{got}");
    assert_eq!(got["shares"].list().len(), 2, "{got}");
    let (url, out) = (got["link"].str().to_string(), got["id"].str().to_string());
    let c = spec::share_link(&url).expect("照文档读得出来").code;
    let left: Vec<PathBuf> =
        relay::walk(&a.home).into_iter().filter(|f| fsx::try_read_text(f).is_some_and(|s| s.contains(&c))).collect();
    assert_eq!(left, Vec::<PathBuf>::new(), "配对码不留在哪个文件里");
    assert_eq!(open(&visitor, &url).code, 0);
    let row = || shares(&a, &sid)["shares"].list().iter().find(|s| s["id"].str() == out).cloned();
    wait_for("打开了", secs(20), || row().filter(|s| s["state"].str() == "ok" && s["access"].str() == "view"));

    // 停止共享；已经没有的、没有的会话、看不懂的
    let stop = |id: &str| ask(obj! { "v" => 1, "op" => "unshare", "id" => id });
    // 走别的 Team 的服务器的共享（那个会话这台手机看不到）：停不了
    let row = book(&a)["given"].list()[0].clone();
    assert_eq!(row["id"].str(), given);
    edit_given(&a, "at", fleet::now().into());
    edit_given(&a, "hub", "cd".repeat(16).into());
    assert_eq!(code(&stop(&given)), no("no_share"));
    assert_eq!(book(&a)["given"].list().len(), 2, "还在");
    edit_given(&a, "hub", row["hub"].clone());
    let got = stop(&given);
    assert_eq!((code(&got), got["text"].str()), (done.clone(), "已经停止共享"), "{got}");
    assert_eq!(cols(only(&got["shares"]), &["id", "kind"]), list![out.as_str(), "link"]);
    assert_eq!(code(&stop(&given)), no("no_share"));
    let other = "ab".repeat(16);
    for op in ["share_list", "share_link"] {
        let mut v = link.clone();
        let o = v.as_obj_mut().expect("对象");
        o.insert("op", op);
        o.insert("sid", other.as_str());
        assert_eq!(code(&ask(v)), no("no_session"), "{op}");
    }
    assert_eq!(code(&share(&obj! { "on" => false, "to" => list!["laptop"] })), no("bad"));
    assert_eq!(code(&stop(&out)), done);
    assert_eq!((book(&a), on_server(&fx)), (obj! {}, Vec::new()));
    // 这台电脑不再让它管理：什么都做不了
    a.ok(&["remote-allow", &peer.pid, "launch", "on"]);
    a.ok(&["remote-allow", &peer.pid, "manage", "off"]);
    assert_eq!(code(&ask(link)), no("denied"));
}
