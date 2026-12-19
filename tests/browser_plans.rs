//! 账号浏览器的套餐、安装引导、按（Team、工具、账号）的配置同步（docs/dev/browser.md「套餐」「安装引导」「配置的同步」）：真的授权网关
//! （`cca-core commercial-server`）、真的 Team 服务器，辅助程序当黑盒跑。资料本身（备份、导出、云端）、下载内核、网关防攻击的那些在
//! browser_data.rs。

use crate::browser_data::{all_files_bytes, fill, lines, refused, Mac, ALICE};
use kit::fleet::{Server, ServerOpts, ServerProc, STARTUP};
use kit::harness::{self, Ctx, Module};
use kit::json::{self, Style, Value};
use kit::sandbox::{ran, Ran, Sandbox};
use kit::{case, fsx, list, obj};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::Duration;

pub const MODULE: Module = Module {
    name: "browser_plans",
    src: include_str!("browser_plans.rs"),
    default: true,
    tests: &[
        case!(every_plan_says_what_it_gives),
        case!(a_code_is_used_once_and_wrong_ones_run_out),
        case!(setup_walks_through_the_steps),
        case!(the_teams_config_follows_the_account),
        case!(a_used_browser_is_never_switched_silently),
        case!(swapping_an_account_is_all_or_nothing),
    ],
};

const BOB: &str = "bob@example.com";
const CAROL: &str = "carol@example.com";
const DAVE: &str = "dave@example.com";
/// 旧版策略默认开着的几样（第 2 版起都关着）
const NOISE: [&str; 4] = ["canvas_noise", "audio_noise", "client_rects_noise", "fonts_noise"];

/// 一台真的授权网关。它签凭证的公钥给沙箱里的 cca 认（`CCA_COMMERCIAL_PUBKEY` 只在换过 HOME 的沙箱里认）
struct Gateway {
    _srv: ServerProc,
    url: String,
    pin: String,
    pubkey: String,
    otp_log: PathBuf,
}

impl Gateway {
    /// codes：激活码表。移出的名额留 30 秒才给别的账号（真的是 72 小时）
    fn start(t: &mut Ctx, codes: &Value) -> Gateway {
        let d = t.tmp("cca-plans-gateway-");
        kit::pki::make_cert(&d);
        let pin = kit::pki::openssl_pin(d.join("cert.pem"));
        let seed = kit::crypto::token_hex(32);
        fsx::write_mode(d.join("signing.key"), format!("{seed}\n"), 0o600);
        fsx::write_mode(d.join("codes.json"), json::dumps(codes, &Style::pretty()), 0o600);
        std::fs::create_dir(d.join("data")).expect("建 data");
        let key = ran(Sandbox::new(t, "cca-plans-key-").helper(["commercial-issue", "pubkey"]).input(format!("{seed}\n")));
        let pubkey = lines(&key)[0].clone();
        let mut args: Vec<String> = ["--listen", "127.0.0.1:0", "--swap-cooldown", "30"].map(String::from).to_vec();
        for (flag, name) in [
            ("--cert", "cert.pem"),
            ("--key", "key.pem"),
            ("--signing-key", "signing.key"),
            ("--data-dir", "data"),
            ("--codes-file", "codes.json"),
            ("--otp-log", "otp.jsonl"),
            ("--port-file", "port"),
        ] {
            args.extend([flag.to_string(), d.join(name).to_string_lossy().into_owned()]);
        }
        let head = vec![harness::helper().to_string_lossy().into_owned(), "commercial-server".to_string()];
        let mut srv = ServerProc::spawn_with(head, &args, &[]);
        let port = srv.wait_file(&d.join("port"), "授权网关起来", STARTUP).trim().to_string();
        Gateway { _srv: srv, url: format!("https://127.0.0.1:{port}"), pin, pubkey, otp_log: d.join("otp.jsonl") }
    }

    /// 一台认得这台网关的 Mac；Claude 的账号多两个（carol、dave）
    fn mac(&self, t: &mut Ctx, name: &str) -> Mac {
        let mut m = Mac::new(t, name, "工作");
        let mut table = fsx::read_json(m.sb.cca.join("accounts.json"));
        let o = table.as_obj_mut().expect("账号表");
        o.insert(CAROL, "US-C");
        o.insert(DAVE, "US-D");
        fsx::write(m.sb.cca.join("accounts.json"), json::dumps(&table, &Style::pretty()));
        m.sb.set_env("CCA_KEYSTORE", "file").set_env("CCA_COMMERCIAL_PUBKEY", &self.pubkey);
        m
    }

    /// `team-activate 怎么激活 Team 参数…`，带上网关的地址和指纹
    fn activate(&self, m: &Mac, how: &str, tid: &str, more: &[&str], stdin: &str) -> Ran {
        let mut args = vec!["team-activate", how, tid];
        args.extend(more);
        args.extend(["--endpoint", &self.url, "--pins", &self.pin]);
        helper(m, &args, stdin)
    }

    /// 发给这次激活的验证码（网关记在 --otp-log 里）
    fn otp(&self, challenge: &str) -> String {
        let log = fsx::read_text(&self.otp_log);
        let mut rows = log.lines().filter_map(|l| json::parse(l).ok());
        let row = rows.find(|v| v["challenge_id"].str() == challenge).unwrap_or_else(|| panic!("没发验证码：{log}"));
        row["code"].str().to_string()
    }

    /// 邮箱验证、激活免费版；want：顺带点名的账号（工具:邮箱）
    fn free(&self, m: &Mac, tid: &str, email: &str, want: Option<&str>) -> Vec<String> {
        let start = lines(&self.activate(m, "start", tid, &["--email", email], ""));
        let mut more = vec!["--challenge", start[2].as_str()];
        if let Some(w) = want {
            more.extend(["--want", w]);
        }
        lines(&self.activate(m, "verify", tid, &more, &format!("{}\n", self.otp(&start[2]))))
    }

    /// 输激活码
    fn redeem(&self, m: &Mac, tid: &str, code: &str) -> Vec<String> {
        lines(&self.activate(m, "redeem", tid, &[], &format!("{code}\n")))
    }
}

fn helper(m: &Mac, args: &[&str], stdin: &str) -> Ran {
    ran(m.sb.helper(args).input(stdin).timeout(Duration::from_secs(60)))
}

fn plan(id: &str) -> Value {
    obj! { "plan" => id }
}

/// 在这台上建一个 Team，accounts 是 Claude 的账号；给出编号、根公钥
fn new_team(m: &Mac, name: &str, emails: &[&str]) -> (String, String) {
    let accounts = emails.iter().map(|e| format!("claude:{e}")).collect::<Vec<_>>().join(",");
    let l = lines(&helper(m, &["team-new", name, "--device", "admin-mac", "--accounts", &accounts], ""));
    (l[0].clone(), l[1].clone())
}

/// 给 Team 起一台同步服务器、接上
fn serve(t: &mut Ctx, m: &Mac, (tid, root): &(String, String)) -> Server {
    let d = t.tmp("cca-plans-team-");
    kit::pki::make_cert(&d);
    let pin = kit::pki::openssl_pin(d.join("cert.pem"));
    let srv = Server::start_with(&d, root, &ServerOpts::new());
    lines(&helper(m, &["team-attach", tid, &srv.url(), &pin], ""));
    srv
}

/// member 加入 admin 的 Team，拿到这几个账号
fn join(admin: &Mac, member: &Mac, tid: &str, emails: &[&str]) {
    let accounts = emails.iter().map(|e| format!("claude:{e}")).collect::<Vec<_>>().join(",");
    let invite = lines(&helper(admin, &["team-invite", tid, "member-mac", "--accounts", &accounts], ""));
    lines(&helper(member, &["team-join", "--name", "member-mac"], &format!("{}\n", invite[0])));
    lines(&helper(admin, &["team-devices", tid], ""));
    sync(member, tid);
}

fn sync(m: &Mac, tid: &str) {
    lines(&helper(m, &["team-sync", tid], ""));
}

/// `py browser-setup 账号` 给 bash 的那几项
fn setup(m: &Mac, key: &str) -> BTreeMap<String, String> {
    let unquote = |v: &str| {
        let v = v.strip_prefix('\'').and_then(|v| v.strip_suffix('\'')).unwrap_or(v);
        v.replace("'\"'\"'", "'")
    };
    let out = lines(&helper(m, &["browser-setup", key], ""));
    out.iter()
        .map(|l| l.split_once('=').unwrap_or_else(|| panic!("不是 名字=值：{l}")))
        .map(|(k, v)| (k.into(), unquote(v)))
        .collect()
}

/// 这个 Claude 账号现在的键：先照 Team 的配置改好账号表（cca 的命令开头都这样做），别名是 Team 给的
fn key(m: &Mac, email: &str) -> String {
    lines(&helper(m, &["team-apply"], ""));
    let table = fsx::read_json(m.sb.cca.join("accounts.json"));
    let key = table.obj().keys().find(|k| *k == email || k.ends_with(&format!("({email})"))).map(String::from);
    key.unwrap_or_else(|| panic!("账号表里没有 {email}：{table}"))
}

/// 打开浏览器之前的那一步（冷启动：写身份文件、该换配置的换上）
fn prepare(m: &Mac, email: &str) -> Ran {
    helper(m, &["browser-profile", "prepare", &key(m, email), "America/Los_Angeles"], "")
}

/// 改用 Team 定的（team）、换回自己的（own）、看一眼（peek）
fn config(m: &Mac, email: &str, what: &str) -> Ran {
    m.run(&["config", &key(m, email), what], "")
}

/// 现在对得怎样：状态、Team、第几版、Team 定的、现在的、自己原来的
fn peek(m: &Mac, email: &str) -> Vec<String> {
    lines(&config(m, email, "peek"))[0].split('\t').map(String::from).collect()
}

fn record(m: &Mac, email: &str) -> Value {
    fsx::read_json(m.acc("claude", email).join("browser.json"))
}

/// 把这台的记录换成 4.1.0-beta.3 及以前的样子：没有策略的版本、带着默认噪声（打开浏览器时才就地升级）
fn legacy(m: &Mac, email: &str) {
    let mut rec = record(m, email);
    let fp = rec.as_obj_mut().and_then(|r| r.get_mut("fingerprint")).and_then(Value::as_obj_mut).expect("有指纹");
    fp.remove("fp_v");
    for k in NOISE {
        fp.insert(k, true);
    }
    fp.insert("anti_tamper_mode", false);
    fsx::write_mode(m.acc("claude", email).join("browser.json"), json::dumps(&rec, &Style::pretty()), 0o600);
}

/// App 看到的这个 Claude 账号（只读地跑：什么文件都不动）
fn seen(m: &Mac, email: &str) -> Value {
    let before = all_files_bytes(&m.sb.cca);
    let r = ran(m.sb.helper(["gui-state"]).env("CCA_RO", "1").input("").timeout(Duration::from_secs(60)));
    assert!(all_files_bytes(&m.sb.cca) == before, "App 来看一眼，什么都不写");
    let state = json::parse(&lines(&r).join("\n")).expect("_gui state 的 JSON");
    let claude = state["tools"].list().iter().find(|x| x["id"].str() == "claude").expect("Claude 的账号").clone();
    claude["accounts"].list().iter().find(|a| a["email"].str() == email).expect("这个账号").clone()
}

/// App 看到的这个 Team 的「浏览器服务」（`config.teams[].browser_plan`）
fn brief(m: &Mac, tid: &str) -> Value {
    let doc = json::parse(&lines(&helper(m, &["team-list", "--json"], "")).join("\n")).expect("JSON");
    doc["teams"].list().iter().find(|x| x["id"].str() == tid).expect("这个 Team")["browser_plan"].clone()
}

/// 去掉颜色
fn bare(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some((head, tail)) = rest.split_once("\x1b[") {
        out.push_str(head);
        rest = tail.split_once('m').map_or("", |(_, t)| t);
    }
    out + rest
}

fn every_plan_says_what_it_gives(t: &mut Ctx) {
    let codes = obj! {
        "PRO-1" => plan("pro"), "MAX-1" => plan("max"), "ULTRA-1" => plan("ultra"),
        // 以前的叫法、另外说好了数的
        "BIZ-1" => obj! { "plan" => "business", "max_profiles" => 77 },
        // 这台网关不认得的档位
        "ODD-1" => plan("titan"),
    };
    let gw = Gateway::start(t, &codes);
    let m = gw.mac(t, "plans");

    // 对照表：从低到高四档，一档比一档多；这四档 App、终端、网关用的是同一张
    let doc = json::parse(&lines(&helper(&m, &["team-plans", "json"], "")).join("\n")).expect("JSON");
    let plans = doc["plans"].list();
    let col = |k: &str| plans.iter().map(|p| p[k].str().to_string()).collect::<Vec<_>>();
    assert_eq!(col("id"), ["free", "pro", "max", "ultra"]);
    assert_eq!(col("label"), ["Free", "Pro", "Max", "Ultra"]);
    assert_eq!(col("tier"), ["entry", "standard", "advanced", "premium"]);
    for k in ["profiles", "seats", "vault_versions", "vault_max_bytes"] {
        let ns: Vec<i64> = plans.iter().map(|p| p[k].i64()).collect();
        assert!(ns.windows(2).all(|w| w[0] < w[1]), "{k} 一档比一档多：{ns:?}");
    }
    let given = |id: &str| plans.iter().find(|p| p["id"].str() == id).expect("有这一档")["profiles"].i64();

    // 免费版开始，一档档往上升：激活时说的、列表里、单看这个 Team、App 里说的是同一档、同样的数
    let (tid, _) = new_team(&m, "示例组", &[ALICE]);
    let off = lines(&helper(&m, &["team-list"], ""));
    assert_eq!(off[0].split('\t').nth(9), Some("-"), "还没激活：{off:?}");
    for (code, id, mark, next) in [
        ("", "free", "○ Free", Some("Pro")),
        ("PRO-1", "pro", "● Pro", Some("Max")),
        ("MAX-1", "max", "◆ Max", Some("Ultra")),
        ("ULTRA-1", "ultra", "✦ Ultra", None),
    ] {
        let got = if code.is_empty() { gw.free(&m, &tid, "owner@example.com", None) } else { gw.redeem(&m, &tid, code) };
        let max = given(id);
        assert_eq!((got[2].as_str(), got[3].as_str(), got[4].as_str(), got[6].as_str()), (id, "1", max.to_string().as_str(), mark));
        let list = lines(&helper(&m, &["team-list"], ""));
        assert_eq!(list[0].split('\t').nth(9), Some(format!("{mark} 1/{max}").as_str()), "{list:?}");
        let show = lines(&helper(&m, &["team-activate", "show", &tid], "")).join("\n");
        assert!(show.contains(mark) && show.contains(&format!("1/{max}")), "{show}");
        let team =
            json::parse(&lines(&helper(&m, &["team-list", "--json"], "")).join("\n")).expect("JSON")["teams"].list()[0].clone();
        let p = &team["browser_plan"];
        assert_eq!(
            (p["plan"].str(), p["max_profiles"].i64(), p["next"].get("label").and_then(Value::as_str)),
            (id, max, next),
            "{p}"
        );
        assert_eq!(p["tier"].str(), plans.iter().find(|x| x["id"].str() == id).expect("有")["tier"].str());
        // 终端里上不上色说的字一样；档位靠记号也分得开，不是只靠颜色
        for args in [vec!["team-plans", "table"], vec!["team-list"], vec!["team-activate", "show", &tid]] {
            let plain = lines(&helper(&m, &args, "")).join("\n");
            let mut colored = args.clone();
            colored.push("--color");
            let rich = ran(m.sb.helper(&colored).env("TERM", "xterm-256color").input("").timeout(Duration::from_secs(60)));
            let rich = lines(&rich).join("\n");
            assert!(rich.contains("\x1b[") && bare(&rich) == plain, "{args:?}：\n{rich}\n{plain}");
        }
    }

    // 以前的叫法照旧认；说好了数的照说好的
    let (biz, _) = new_team(&m, "另一组", &[BOB]);
    let got = gw.redeem(&m, &biz, "BIZ-1");
    assert_eq!((got[2].as_str(), got[4].as_str(), got[6].as_str()), ("business", "77", "◆ Business"), "{got:?}");
    let table = lines(&helper(&m, &["team-plans", "table"], "")).join("\n");
    assert!(table.contains("◆ Business") && table.contains("▲ 现在"), "手里有旧的那一档时也列出来：\n{table}");
    refused(&gw.activate(&m, "redeem", &biz, &[], "ODD-1\n"), "bad_code");
}

fn a_code_is_used_once_and_wrong_ones_run_out(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro"), "ULTRA-1" => plan("ultra") });
    let (a, b) = (gw.mac(t, "a"), gw.mac(t, "b"));
    let (ta, _) = new_team(&a, "甲组", &[ALICE]);
    let (tb, _) = new_team(&b, "乙组", &[ALICE]);
    let until = || {
        let row = lines(&helper(&a, &["team-activate", "status", &ta], ""))[2].clone();
        row.split('\t').nth(3).expect("到期").parse::<i64>().expect("秒")
    };
    gw.redeem(&a, &ta, "PRO-1");
    let first = until();
    // 同一个 Team 再输一次（换了电脑、凭证丢了）：照现在的重发一份，不延期
    std::thread::sleep(Duration::from_millis(1100));
    assert_eq!(gw.redeem(&a, &ta, "PRO-1")[2], "pro");
    assert_eq!(until(), first, "再输一次不多给时间");
    // 升了档以后再输原来的那个：不降回去
    assert_eq!(gw.redeem(&a, &ta, "ULTRA-1")[2], "ultra");
    assert_eq!(gw.redeem(&a, &ta, "PRO-1")[2], "ultra");
    // 用过的给不了别的 Team；没有的能当场重输
    let why = refused(&gw.activate(&b, "redeem", &tb, &[], "PRO-1\n"), "denied");
    assert!(why.contains("别的 Team"), "{why}");
    refused(&gw.activate(&b, "redeem", &tb, &[], "NOPE\n"), "bad_code");

    // 验证码：输错能重输，第 5 次起这一个作废，对的也没用了；重新发一个就好
    let start = lines(&gw.activate(&b, "start", &tb, &["--email", "b@example.com"], ""));
    let right = gw.otp(&start[2]);
    let wrong = if right.starts_with('0') { right.replacen('0', "1", 1) } else { format!("0{}", &right[1..]) };
    let verify = |code: &str| gw.activate(&b, "verify", &tb, &["--challenge", &start[2]], &format!("{code}\n"));
    for _ in 0..4 {
        refused(&verify(&wrong), "bad_otp");
    }
    refused(&verify(&wrong), "auth");
    refused(&verify(&right), "auth");
    assert_eq!(gw.free(&b, &tb, "b@example.com", None)[2], "free");
}

fn setup_walks_through_the_steps(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! {});
    let mut m = gw.mac(t, "setup");
    let app = m.sb.home.join("Apps/CCA Chromium.app");
    m.sb.set_env("CCA_CHROMIUM_APP", "");
    let at = |m: &Mac, key: &str| {
        let s = setup(m, key);
        (s["BS_STEP"].clone(), s["BS_ACTION"].clone(), s["BS_READY"] == "1")
    };
    let step = |a: &str, b: &str| (a.to_string(), b.to_string(), false);

    // 1. 一个 Team 都没有：激活浏览器服务，到时候自动建一个只在这台上的「个人组」
    let s = setup(&m, "-");
    assert_eq!((s["BS_STEP"].as_str(), s["BS_ACTION"].as_str(), s["BS_TID"].as_str()), ("service", "activate", ""));
    assert!(s["BS_WHY"].contains("个人组") && s["BS_FREE"].contains("3 个") && s["BS_PAID"].contains("Max"), "{s:?}");
    // 建了、还没激活：说的就是它
    let (tid, _) = new_team(&m, "示例组", &[ALICE, BOB, CAROL, DAVE]);
    let s = setup(&m, ALICE);
    assert_eq!((s["BS_STEP"].as_str(), s["BS_ACTION"].as_str(), s["BS_TID"].as_str()), ("service", "activate", tid.as_str()));
    assert_eq!((s["BS_ADMIN"].as_str(), s["BS_WHO"].as_str()), ("1", "claude:alice@example.com"));

    // 2. 激活时点名的账号一定有份（不照字母的先后把它挤掉）；接着是下载内核
    let got = gw.free(&m, &tid, "owner@example.com", Some("claude:dave@example.com"));
    assert_eq!((got[3].as_str(), got[4].as_str(), got[7].as_str()), ("3", "3", "1"), "{got:?}");
    assert_eq!(at(&m, DAVE), step("kernel", "install"));
    let three = lines(&helper(&m, &["browser-setup", DAVE, "show"], "")).join("\n");
    assert!(three.contains("✓ 浏览器服务") && three.contains("› 安装内核") && three.contains("· 启用账号"), "{three}");

    // 3. 装好了：点名的那个能用了；名额给满了，排不上的要换一个或者升级
    m.sb.set_env("CCA_CHROMIUM_APP", &app);
    assert_eq!(at(&m, DAVE), ("ready".to_string(), String::new(), true));
    assert_eq!(at(&m, CAROL), step("slot", "upgrade"));
    let s = setup(&m, CAROL);
    assert_eq!((s["BS_USED"].as_str(), s["BS_MAX"].as_str(), s["BS_NEXT"].as_str()), ("3", "3", "Pro"));
    let idle = |m: &Mac| brief(m, &tid)["idle_profiles"]["claude"].clone();
    assert_eq!(idle(&m), list![CAROL], "App 的「启用账号」列的是还没启用的");
    lines(&helper(&m, &["team-browser-profile", &tid, "rm", "claude:bob@example.com"], ""));
    assert_eq!(at(&m, CAROL), step("slot", "enable"), "空出来了：启用就行");
    assert_eq!(idle(&m).list().len(), 2);
    assert_eq!(at(&m, "-"), ("ready".to_string(), String::new(), true), "没挑账号的只看前两步");

    // App 的账号页照同一份算，看的时候什么都不写
    for email in [ALICE, BOB, CAROL, DAVE] {
        let (s, g) = (setup(&m, if email == BOB { &m.bob } else { email }), seen(&m, email)["browser"]["setup"].clone());
        assert_eq!(
            (g["step"].str(), g["action"].as_str().unwrap_or(""), g["why"].as_str().unwrap_or(""), g["ready"].bool()),
            (s["BS_STEP"].as_str(), s["BS_ACTION"].as_str(), s["BS_WHY"].as_str(), s["BS_READY"] == "1"),
            "{email}"
        );
        let done: Vec<bool> = g["steps"].list().iter().map(|x| x["done"].bool()).collect();
        assert_eq!(done, [true, true, email == ALICE || email == DAVE], "{email}：{g}");
    }
}

fn the_teams_config_follows_the_account(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro") });
    let (admin, member) = (gw.mac(t, "admin"), gw.mac(t, "member"));
    // 管理员的这台早就在用 alice 的浏览器了，还是旧版策略的记录
    assert_eq!(prepare(&admin, ALICE).code, 0);
    fill(&admin.live(ALICE), "admin");
    legacy(&admin, ALICE);
    let mine = record(&admin, ALICE)["fingerprint"].clone();
    let team = new_team(&admin, "示例组", &[ALICE, BOB]);
    let tid = team.0.as_str();
    let _srv = serve(t, &admin, &team);
    gw.redeem(&admin, tid, "PRO-1");
    assert_eq!(peek(&admin, ALICE)[..3], ["synced", "示例组", "1"], "第 1 版就是管理员正在用的：不用换");

    // 成员：只拿到分给他的账号的；第一次打开就用它，看到的是同一台电脑，也不用多说
    join(&admin, &member, tid, &[ALICE]);
    let doc = fsx::read_json(member.sb.cca.join("teams").join(tid).join("doc.json"))["doc"].clone();
    let configs = doc["browser_configs"]["claude"].obj();
    assert!(configs.get(ALICE).is_some() && configs.len() == 1, "没分给他的不带：{doc}");
    assert_eq!(peek(&member, ALICE)[..3], ["first", "示例组", "1"]);
    let first = prepare(&member, ALICE);
    assert!(first.code == 0 && !first.err.contains("浏览器配置"), "{first:?}");
    let got = record(&member, ALICE);
    for k in ["seed", "chip", "screen_width", "hardware_concurrency"] {
        assert_eq!(got["fingerprint"][k], mine[k], "两台 Mac 上是同一台电脑：{k}");
    }
    assert!(mine["canvas_noise"].bool(), "{mine}");
    for m in [&admin, &member] {
        let fp = record(m, ALICE)["fingerprint"].clone();
        let clean = fp["fp_v"].i64() == 2 && fp["anti_tamper_mode"].bool() && !NOISE.iter().any(|k| fp[*k].bool());
        assert!(clean, "旧的默认噪声不跟着配置走：{fp}");
    }
    let again = prepare(&admin, ALICE);
    assert!(again.code == 0 && !again.err.contains("已换上"), "管理员自己的还是那一台电脑，没什么要说的：{again:?}");
    // 「启用账号」列的（还没启用的那几个）只给管得了这个 Team 的设备
    assert!(brief(&admin, tid)["idle_profiles"].as_obj().is_some() && brief(&member, tid)["idle_profiles"].is_null());
    assert_eq!(peek(&member, ALICE)[0], "synced");
    fill(&member.live(ALICE), "member");

    // 管理员重新定一份：两台都是下次打开时换上，换的时候说一声
    let new = lines(&helper(&admin, &["team-browser-config", tid, "new", "claude:alice@example.com"], ""));
    assert_eq!((new[0].as_str(), new[2].as_str(), new[3].as_str(), new[5].as_str()), ("示例组", ALICE, "2", "2"), "{new:?}");
    sync(&member, tid);
    for m in [&admin, &member] {
        assert_eq!(peek(m, ALICE)[..3], ["pending", "示例组", "2"]);
        let g = seen(m, ALICE)["browser"]["config"].clone();
        assert_eq!((g["state"].str(), g["rev"].i64(), g["theirs"]["chip"].is_null()), ("pending", 2, false), "{g}");
        let r = prepare(m, ALICE);
        assert!(r.code == 0 && r.err.contains("已换上「示例组」定的浏览器配置（第 2 版"), "{r:?}");
        assert!(r.err.contains(&new[4]), "说清楚换成了什么样的电脑：{r:?}");
        assert_eq!(peek(m, ALICE)[0], "synced");
        assert!(!prepare(m, ALICE).err.contains("已换上"), "只在换的那一次说");
    }
    assert_eq!(record(&admin, ALICE)["fingerprint"], record(&member, ALICE)["fingerprint"]);

    // 换成管理员这台正在用的：就是现在这一版，不涨版本、不打扰别的设备
    let same = lines(&helper(&admin, &["team-browser-config", tid, "set", "claude:alice@example.com"], ""));
    assert_eq!((same[3].as_str(), same[5].as_str()), ("2", "-"), "{same:?}");
    let list = lines(&helper(&admin, &["team-browser-config", tid, "list"], "")).join("\n");
    assert!(list.contains("第 2 版") && list.contains(&new[4]) && list.contains("第 1 版"), "两个账号各一行：{list}");
    // 指定机型；没有的机型、没打开过的账号说清楚
    let model = lines(&helper(&admin, &["team-browser-config", "models"], ""))[0].split('\t').next().expect("编号").to_string();
    let picked = lines(&helper(&admin, &["team-browser-config", tid, "new", "claude:bob@example.com", &model], ""));
    assert_eq!((picked[2].as_str(), picked[3].as_str()), (BOB, "2"), "{picked:?}");
    refused(&helper(&admin, &["team-browser-config", tid, "new", "claude:bob@example.com", "no-such-mac"], ""), "bad_model");
    refused(&helper(&admin, &["team-browser-config", tid, "set", "claude:bob@example.com"], ""), "no_local");
}

fn a_used_browser_is_never_switched_silently(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro") });
    let (admin, member) = (gw.mac(t, "admin"), gw.mac(t, "member"));
    // 成员加入以前就在用 alice 的浏览器
    assert_eq!(prepare(&member, ALICE).code, 0);
    fill(&member.live(ALICE), "member");
    let own = record(&member, ALICE)["fingerprint"].clone();
    let team = new_team(&admin, "示例组", &[ALICE]);
    let tid = team.0.as_str();
    let _srv = serve(t, &admin, &team);
    gw.redeem(&admin, tid, "PRO-1");
    join(&admin, &member, tid, &[ALICE]);

    assert_eq!(peek(&member, ALICE)[0], "differs");
    let r = prepare(&member, ALICE);
    assert!(r.code == 0 && !r.err.contains("已换上"), "{r:?}");
    assert_eq!(record(&member, ALICE)["fingerprint"]["seed"], own["seed"], "没说过要换的不换");
    assert!(!seen(&member, ALICE)["browser"]["config"]["own_kept"].bool());

    // 说了要换才换；原来的留着，能换回来
    let to = lines(&config(&member, ALICE, "team"));
    assert!(to[0].starts_with("示例组\t"), "{to:?}");
    assert_eq!(peek(&member, ALICE)[0], "synced");
    let now = seen(&member, ALICE)["browser"]["config"].clone();
    assert!(now["own_kept"].bool() && now["theirs"].is_null(), "{now}");
    assert_ne!(record(&member, ALICE)["fingerprint"]["seed"], own["seed"]);
    lines(&config(&member, ALICE, "own"));
    assert_eq!(record(&member, ALICE)["fingerprint"]["seed"], own["seed"]);
    assert_eq!(peek(&member, ALICE)[0], "differs", "说过用自己的：以后也不替他换");
    prepare(&member, ALICE);
    assert_eq!(record(&member, ALICE)["fingerprint"]["seed"], own["seed"]);
    // 没有 Team 给它定过的
    refused(&config(&member, BOB, "team"), "browser_config_none");
}

fn swapping_an_account_is_all_or_nothing(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "SMALL-1" => obj! { "plan" => "pro", "max_profiles" => 3 } });
    let m = gw.mac(t, "swap");
    let (tid, _) = new_team(&m, "示例组", &[ALICE, BOB, CAROL, DAVE]);
    gw.free(&m, &tid, "owner@example.com", None);
    let on = || -> Vec<String> {
        let l = lines(&helper(&m, &["team-browser-profile", &tid, "list"], ""));
        l[3..].iter().map(|r| r.split('\t').nth(1).expect("邮箱").to_string()).collect()
    };
    let swap = |out: &str, new: &str| {
        helper(&m, &["team-browser-profile", &tid, "swap", &format!("claude:{out}"), &format!("claude:{new}")], "")
    };
    assert_eq!(on(), [ALICE, BOB, CAROL]);
    // 免费版：移出的名额要等，换不了。两个都和原来一样，不会移掉一个、另一个又加不上
    let why = refused(&swap(BOB, DAVE), "swap_cooldown");
    assert!(why.contains("72 小时") && why.contains("升级"), "{why}");
    assert_eq!(on(), [ALICE, BOB, CAROL]);
    refused(&helper(&m, &["team-browser-profile", &tid, "add", "claude:dave@example.com"], ""), "profile_limit");
    // 付费的当场就换
    gw.redeem(&m, &tid, "SMALL-1");
    let got = lines(&swap(BOB, DAVE));
    assert_eq!((got[2].as_str(), got[3].as_str(), got[4].as_str()), (DAVE, "3", "3"), "{got:?}");
    assert_eq!(on(), [ALICE, DAVE, CAROL], "换进原来那一个的位置");
    assert_eq!(prepare(&m, DAVE).code, 0);
    let why = refused(&prepare(&m, BOB), "browser_quota");
    assert!(why.contains("3/3") && why.contains("cca browser setup"), "{why}");
    refused(&swap(BOB, ALICE), "no_slot");
    refused(&swap(ALICE, CAROL), "profile_limit");
}
