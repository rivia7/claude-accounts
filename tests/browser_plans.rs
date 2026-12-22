//! 账号浏览器的套餐、安装引导、按（Team、工具、账号）的配置同步（docs/dev/browser.md「套餐」「安装引导」「配置的同步」）：真的授权网关
//! （`cca-core commercial-server`）、真的 Team 服务器，辅助程序当黑盒跑。资料本身（备份、导出、云端）、下载内核、网关防攻击的那些在
//! browser_data.rs。

use crate::browser_data::{all_files_bytes, fill, lines, raw_commercial_post, refused, Mac, ALICE, BOB};
use kit::fleet::{now, Server, ServerOpts, ServerProc, STARTUP};
use kit::harness::{self, Ctx, Module, Need};
use kit::json::{self, Style, Value};
use kit::sandbox::{ran, Ran, Sandbox};
use kit::{case, chromefake, crypto, fsx, list, obj, spec};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MODULE: Module = Module {
    name: "browser_plans",
    src: include_str!("browser_plans.rs"),
    default: true,
    tests: &[
        case!(every_plan_says_what_it_gives),
        case!(codes_add_up_and_no_day_is_lost),
        case!(what_is_enabled_still_opens_after_it_runs_out),
        case!(a_refund_takes_the_plan_back),
        case!(the_free_plan_asks_nothing_and_is_limited_per_network),
        case!(the_old_ledger_is_carried_over),
        case!(a_421_in_front_of_the_gateway_is_sent_again),
        case!(setup_walks_through_the_steps).needs(MAC),
        case!(the_teams_config_follows_the_account).needs(MAC),
        case!(a_full_ultra_team_reaches_one_device),
        case!(a_used_browser_is_never_switched_silently).needs(MAC),
        case!(swapping_an_account_is_all_or_nothing),
        case!(the_kernel_opens_only_what_the_gateway_signed),
        case!(an_offline_team_gets_its_licences_once_online),
        case!(a_licence_is_for_the_teams_own_devices_and_accounts),
    ],
};

/// 账号浏览器装在这台 Mac 上的那一半（安装引导、`_gui state` 里账号的 browser）只在 macOS 上有：Linux 上这几个用例看到的是空的
const MAC: &[Need] = &[Need::MacOs];

const CAROL: &str = "carol@example.com";
const DAVE: &str = "dave@example.com";
pub const DAY: i64 = 86400;
/// 旧版策略默认开着的几样（第 2 版起都关着）
const NOISE: [&str; 4] = ["canvas_noise", "audio_noise", "client_rects_noise", "fonts_noise"];

/// 一台真的授权网关。它签凭证的公钥给沙箱里的 cca 认（`CCA_COMMERCIAL_PUBKEY` 只在换过 HOME 的沙箱里认）
pub struct Gateway {
    srv: ServerProc,
    /// 证书、签凭证的私钥、激活码表（codes.json）、账本（data/commercial-state.json）
    pub dir: PathBuf,
    /// 另外的参数
    more: Vec<String>,
    pub port: u16,
    pub pin: String,
    pubkey: String,
}

impl Gateway {
    /// codes：激活码表。移出的名额留 30 秒才给别的账号（真的是 72 小时）；more：另外的参数
    pub fn start(t: &mut Ctx, codes: &Value, more: &[&str]) -> Gateway {
        let d = t.tmp("cca-plans-gateway-");
        kit::pki::make_cert(&d);
        let pin = kit::pki::openssl_pin(d.join("cert.pem"));
        let seed = kit::crypto::token_hex(32);
        fsx::write_mode(d.join("signing.key"), format!("{seed}\n"), 0o600);
        fsx::write_mode(d.join("codes.json"), json::dumps(codes, &Style::pretty()), 0o600);
        std::fs::create_dir(d.join("data")).expect("建 data");
        let key = ran(Sandbox::new(t, "cca-plans-key-").helper(["commercial-issue", "pubkey"]).input(format!("{seed}\n")));
        let pubkey = lines(&key)[0].clone();
        let more: Vec<String> = more.iter().map(|s| s.to_string()).collect();
        let (srv, port) = Gateway::spawn(&d, 0, &more);
        Gateway { srv, dir: d, more, port, pin, pubkey }
    }

    /// 在这个端口上起来（0 是随便挑一个）；给出听的是哪个
    fn spawn(d: &Path, port: u16, more: &[String]) -> (ServerProc, u16) {
        let mut args: Vec<String> = vec!["--listen".into(), format!("127.0.0.1:{port}"), "--swap-cooldown".into(), "30".into()];
        for (flag, name) in [
            ("--cert", "cert.pem"),
            ("--key", "key.pem"),
            ("--signing-key", "signing.key"),
            ("--data-dir", "data"),
            ("--codes-file", "codes.json"),
            ("--port-file", "port"),
        ] {
            args.extend([flag.to_string(), d.join(name).to_string_lossy().into_owned()]);
        }
        args.extend(more.iter().cloned());
        let _ = std::fs::remove_file(d.join("port"));
        let head = vec![harness::helper().to_string_lossy().into_owned(), "commercial-server".to_string()];
        let mut srv = ServerProc::spawn_with(head, &args, &[]);
        let port = srv.wait_file(&d.join("port"), "授权网关起来", STARTUP).trim().parse().expect("端口号");
        (srv, port)
    }

    pub fn url(&self) -> String {
        format!("https://127.0.0.1:{}", self.port)
    }

    /// 换一张激活码表（网关每次现读，不用重起）
    pub fn set_codes(&self, codes: &Value) {
        fsx::write_mode(self.dir.join("codes.json"), json::dumps(codes, &Style::pretty()), 0o600);
    }

    /// 停下来，拿账本那个文件做点什么，在原来的端口上再起来
    pub fn restart(&mut self, meanwhile: impl FnOnce(&Path)) {
        self.srv.stop();
        meanwhile(&self.dir.join("data/commercial-state.json"));
        fsx::settle_port(self.port);
        self.srv = Gateway::spawn(&self.dir, self.port, &self.more).0;
    }

    /// 停下来改一改账本，再起来
    fn rewrite(&mut self, edit: impl FnOnce(&mut Value)) {
        self.restart(|file| {
            let mut doc = if file.exists() {
                fsx::read_json(file)
            } else {
                obj! {}
            };
            edit(&mut doc);
            fsx::write_mode(file, json::dumps(&doc, &Style::pretty()), 0o600);
        });
    }

    /// 当作过了这么多秒：账本里每一次购买都往前挪
    fn travel(&mut self, secs: i64) {
        self.rewrite(|doc| {
            let bought = doc.as_obj_mut().and_then(|d| d.get_mut("bought")).and_then(Value::as_obj_mut).expect("账本里买过的");
            for tid in bought.keys().map(String::from).collect::<Vec<_>>() {
                let Some(Value::List(rows)) = bought.get_mut(&tid) else { panic!("{tid} 买过的不是列表") };
                for row in rows {
                    let at = row["at"].i64() - secs;
                    row.as_obj_mut().expect("一次购买").insert("at", at);
                }
            }
        });
    }

    /// 网关和这台 Mac 上都当作过了这么多秒：账本往前挪，手里的凭证也往前挪、照 docs/dev/browser.md 写的原文重新签一份
    /// （签名的原文是这里另写的一份：和 cca 的对不上就验不过）
    pub fn travel_both(&mut self, m: &Mac, tid: &str, secs: i64) {
        self.travel(secs);
        let file = m.sb.cca.join("teams").join(tid).join("admin.json");
        let mut doc = fsx::read_json(&file);
        let mut at = &mut doc;
        for k in ["config", "browser_service", "grant"] {
            at = at.as_obj_mut().and_then(|o| o.get_mut(k)).unwrap_or_else(|| panic!("admin.json 里没有 {k}"));
        }
        for k in ["iat", "exp"] {
            let moved = at[k].i64() - secs;
            at.as_obj_mut().expect("凭证").insert(k, moved);
        }
        let mut text = "cca-commercial-grant-v1".to_string();
        for k in ["v", "tid", "root", "plan", "max_profiles", "max_seats", "vault_versions", "vault_max_bytes", "iat", "exp"] {
            text.push('\0');
            text.push_str(&at[k].as_str().map_or_else(|| at[k].i64().to_string(), String::from));
        }
        let seed = kit::crypto::unhex(fsx::read_text(self.dir.join("signing.key")).trim()).expect("签名的私钥");
        let pair = ring::signature::Ed25519KeyPair::from_seed_unchecked(&seed).expect("Ed25519 的种子");
        at.as_obj_mut().expect("凭证").insert("sig", kit::crypto::b64(pair.sign(text.as_bytes()).as_ref()));
        fsx::write_mode(&file, json::dumps(&doc, &Style::pretty()), 0o600);
    }

    /// 一台认得这台网关的 Mac；Claude 的账号多两个（carol、dave）
    pub fn mac(&self, t: &mut Ctx, name: &str) -> Mac {
        let mut m = Mac::new(t, name, "工作");
        let mut table = fsx::read_json(m.sb.cca.join("accounts.json"));
        let o = table.as_obj_mut().expect("账号表");
        o.insert(CAROL, "US-C");
        o.insert(DAVE, "US-D");
        fsx::write(m.sb.cca.join("accounts.json"), json::dumps(&table, &Style::pretty()));
        m.sb.set_env("CCA_KEYSTORE", "file")
            .set_env("CCA_COMMERCIAL_PUBKEY", &self.pubkey)
            .set_env("CCA_COMMERCIAL_ENDPOINT", self.url());
        m
    }

    /// `team-activate 怎么激活 Team 参数…`，带上网关的地址和指纹
    fn activate(&self, m: &Mac, how: &str, tid: &str, more: &[&str], stdin: &str) -> Ran {
        let url = self.url();
        let mut args = vec!["team-activate", how, tid];
        args.extend(more);
        args.extend(["--endpoint", &url, "--pins", &self.pin]);
        helper(m, &args, stdin)
    }

    /// 开免费版：什么都不用填。want：顺带点名的账号（工具:邮箱）
    pub fn free(&self, m: &Mac, tid: &str, want: Option<&str>) -> Vec<String> {
        let more: Vec<&str> = want.into_iter().flat_map(|w| ["--want", w]).collect();
        lines(&self.activate(m, "free", tid, &more, ""))
    }

    /// 输激活码
    pub fn redeem(&self, m: &Mac, tid: &str, code: &str) -> Vec<String> {
        lines(&self.activate(m, "redeem", tid, &[], &format!("{code}\n")))
    }
}

/// 和授权网关对一遍：写了 Team 的现在就问，没写的是后台那一趟（各个 Team 到时候才问）；给出哪几个变了
pub fn refresh(m: &Mac, tid: Option<&str>) -> Vec<String> {
    let mut args = vec!["team-activate", "refresh"];
    args.extend(tid);
    lines(&helper(m, &args, ""))
}

pub fn helper(m: &Mac, args: &[&str], stdin: &str) -> Ran {
    ran(m.sb.helper(args).input(stdin).timeout(Duration::from_secs(60)))
}

pub fn plan(id: &str) -> Value {
    obj! { "plan" => id }
}

/// 只给这么多天的激活码
pub fn days(id: &str, n: i64) -> Value {
    obj! { "plan" => id, "ttl" => n * DAY }
}

/// 在这台上建一个 Team，accounts 是 Claude 的账号；给出编号、根公钥
pub fn new_team(m: &Mac, name: &str, emails: &[&str]) -> (String, String) {
    let accounts = emails.iter().map(|e| format!("claude:{e}")).collect::<Vec<_>>().join(",");
    let l = lines(&helper(m, &["team-new", name, "--device", "admin-mac", "--accounts", &accounts], ""));
    (l[0].clone(), l[1].clone())
}

/// 给 Team 起一台同步服务器、接上
pub fn serve(t: &mut Ctx, m: &Mac, (tid, root): &(String, String)) -> Server {
    let d = t.tmp("cca-plans-team-");
    kit::pki::make_cert(&d);
    let pin = kit::pki::openssl_pin(d.join("cert.pem"));
    let srv = Server::start_with(&d, root, &ServerOpts::new());
    lines(&helper(m, &["team-attach", tid, &srv.url(), &pin], ""));
    srv
}

/// member 加入 admin 的 Team，拿到这几个账号
pub fn join(admin: &Mac, member: &Mac, tid: &str, emails: &[&str]) {
    let accounts = emails.iter().map(|e| format!("claude:{e}")).collect::<Vec<_>>().join(",");
    let invite = lines(&helper(admin, &["team-invite", tid, "member-mac", "--accounts", &accounts], ""));
    lines(&helper(member, &["team-join", "--name", "member-mac"], &format!("{}\n", invite[0])));
    lines(&helper(admin, &["team-devices", tid], ""));
    sync(member, tid);
}

pub fn sync(m: &Mac, tid: &str) {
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
pub fn key(m: &Mac, email: &str) -> String {
    lines(&helper(m, &["team-apply"], ""));
    let table = fsx::read_json(m.sb.cca.join("accounts.json"));
    let key = table.obj().keys().find(|k| *k == email || k.ends_with(&format!("({email})"))).map(String::from);
    key.unwrap_or_else(|| panic!("账号表里没有 {email}：{table}"))
}

/// 打开浏览器之前的那一步（冷启动：写身份文件、该换配置的换上）
pub fn prepare(m: &Mac, email: &str) -> Ran {
    helper(m, &["browser-profile", "prepare", &key(m, email), "America/Los_Angeles"], "")
}

/// 改用 Team 定的（team）、换回自己的（own）、看一眼（peek）
pub fn config(m: &Mac, email: &str, what: &str) -> Ran {
    m.run(&["config", &key(m, email), what], "")
}

/// 现在对得怎样：状态、Team、第几版、Team 定的、现在的、自己原来的
pub fn peek(m: &Mac, email: &str) -> Vec<String> {
    lines(&config(m, email, "peek"))[0].split('\t').map(String::from).collect()
}

pub fn record(m: &Mac, email: &str) -> Value {
    fsx::read_json(m.acc("claude", email).join("browser.json"))
}

/// 4.1.0 的测试版里，没进 Team 的账号也用独立浏览器：这台早就拿它打开过这个账号
pub fn opened_before(m: &Mac, email: &str, tag: &str) {
    assert_eq!(prepare(m, email).code, 0);
    fill(&m.live(email), tag);
    fsx::write(m.live(email).join("cca-kernel-state.json"), r#"{"kernel_id": "cca-chromium"}"#);
}

/// 把这台的记录换成 4.1.0-beta.3 及以前的样子：没有策略的版本、带着默认噪声，用的是一款机型（打开浏览器时才就地升级）
pub fn legacy(m: &Mac, email: &str) {
    let mut rec = record(m, email);
    let fp = rec.as_obj_mut().and_then(|r| r.get_mut("fingerprint")).and_then(Value::as_obj_mut).expect("有指纹");
    fp.remove("fp_v");
    fp.remove("hardware_mode");
    for k in NOISE {
        fp.insert(k, true);
    }
    fp.insert("anti_tamper_mode", false);
    fsx::write_mode(m.acc("claude", email).join("browser.json"), json::dumps(&rec, &Style::pretty()), 0o600);
}

/// App 看到的这个 Claude 账号（只读地跑：什么文件都不动）
pub fn seen(m: &Mac, email: &str) -> Value {
    let before = all_files_bytes(&m.sb.cca);
    let r = ran(m.sb.helper(["gui-state"]).env("CCA_RO", "1").input("").timeout(Duration::from_secs(60)));
    assert!(all_files_bytes(&m.sb.cca) == before, "App 来看一眼，什么都不写");
    let state = json::parse(&lines(&r).join("\n")).expect("_gui state 的 JSON");
    let claude = state["tools"].list().iter().find(|x| x["id"].str() == "claude").expect("Claude 的账号").clone();
    claude["accounts"].list().iter().find(|a| a["email"].str() == email).expect("这个账号").clone()
}

/// App 看到的这个 Team 的「浏览器服务」（`config.teams[].browser_plan`）
pub fn brief(m: &Mac, tid: &str) -> Value {
    let doc = json::parse(&lines(&helper(m, &["team-list", "--json"], "")).join("\n")).expect("JSON");
    doc["teams"].list().iter().find(|x| x["id"].str() == tid).expect("这个 Team")["browser_plan"].clone()
}

/// App 看到的：现在是哪一档、还有几天（免费版不到期，是 0）、用完以后接着用哪几档各几天
pub fn left(m: &Mac, tid: &str) -> (String, i64, Vec<(String, i64)>) {
    let p = brief(m, tid);
    let days = p["expires_epoch"].as_i64().map_or(0, |e| ((e as f64 - now()) / DAY as f64).ceil() as i64);
    let later = p["later"].list().iter().map(|x| (x["label"].str().to_string(), x["days"].i64())).collect();
    (p["plan"].str().to_string(), days, later)
}

/// `cca team activate [Team] --status` 给人看的
fn show(m: &Mac, tid: &str) -> String {
    lines(&helper(m, &["team-activate", "show", tid], "")).join("\n")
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
    let gw = Gateway::start(t, &codes, &[]);
    let m = gw.mac(t, "plans");

    // 对照表：从低到高四档，一档比一档多；这四档 App、终端、网关用的是同一张
    let doc = json::parse(&lines(&helper(&m, &["team-plans", "json"], "")).join("\n")).expect("JSON");
    let plans = doc["plans"].list();
    let col = |k: &str| plans.iter().map(|p| p[k].str().to_string()).collect::<Vec<_>>();
    assert_eq!(col("id"), ["free", "pro", "max", "ultra"]);
    assert_eq!(col("label"), ["Free", "Pro", "Max", "Ultra"]);
    assert_eq!(col("tier"), ["entry", "standard", "advanced", "premium"]);
    let ns = |k: &str| plans.iter().map(|p| p[k].i64()).collect::<Vec<_>>();
    assert!(ns("profiles").windows(2).all(|w| w[0] < w[1]), "独立浏览器一档比一档多：{:?}", ns("profiles"));
    for k in ["vault_versions", "vault_max_bytes"] {
        assert!(ns(k).windows(2).all(|w| w[0] <= w[1]), "{k} 往上不会变少：{:?}", ns(k));
    }
    assert!(ns("seats").windows(2).all(|w| w[0] == w[1]), "设备哪一档都不限：{:?}", ns("seats"));
    assert!(plans[0]["teams"].i64() == 2 && plans[1..].iter().all(|p| p["teams"].is_null()), "只有免费版限几个 Team：{doc}");
    let given = |id: &str| plans.iter().find(|p| p["id"].str() == id).expect("有这一档")["profiles"].i64();

    // 免费版开始，一档档往上升：激活时说的、列表里、单看这个 Team、App 里说的是同一档、同样的数
    let (tid, _) = new_team(&m, "示例组", &[ALICE]);
    let off = lines(&helper(&m, &["team-list"], ""));
    assert_eq!(off[0].split('\t').nth(9), Some("-"), "还没激活：{off:?}");
    let bare_card = lines(&helper(&m, &["team-list", "show"], ""));
    assert!(bare_card[0].starts_with("示例组（") && !bare_card.join("").contains("独立浏览器"), "没激活的没有牌子：{bare_card:?}");
    assert!(lines(&helper(&m, &["team-list", "marks", "80"], "")).is_empty(), "都没激活时选账号的菜单里什么都不加");
    for (code, id, mark, next) in [
        ("", "free", "○ Free", Some("Pro")),
        ("PRO-1", "pro", "● Pro", Some("Max")),
        ("MAX-1", "max", "◆ Max", Some("Ultra")),
        ("ULTRA-1", "ultra", "✦ Ultra", None),
    ] {
        let got = if code.is_empty() { gw.free(&m, &tid, None) } else { gw.redeem(&m, &tid, code) };
        let max = given(id);
        assert_eq!((got[2].as_str(), got[3].as_str(), got[4].as_str(), got[6].as_str()), (id, "1", max.to_string().as_str(), mark));
        let list = lines(&helper(&m, &["team-list"], ""));
        assert_eq!(list[0].split('\t').nth(9), Some(format!("{mark} 1/{max}").as_str()), "{list:?}");
        let show = show(&m, &tid);
        assert!(show.contains(mark) && show.contains(&format!("1/{max}")), "{show}");
        assert_eq!(show.contains("用到"), id != "free", "免费版不到期：{show}");
        let team =
            json::parse(&lines(&helper(&m, &["team-list", "--json"], "")).join("\n")).expect("JSON")["teams"].list()[0].clone();
        let p = &team["browser_plan"];
        assert_eq!(
            (p["plan"].str(), p["max_profiles"].i64(), p["next"].get("label").and_then(Value::as_str)),
            (id, max, next),
            "{p}"
        );
        assert_eq!(p["tier"].str(), plans.iter().find(|x| x["id"].str() == id).expect("有")["tier"].str());
        // 给人看的几处（cca team 的卡片、选账号的菜单标题下面那一行）说的是同一档、同样的数
        let cards = lines(&helper(&m, &["team-list", "show"], ""));
        assert!(cards[0].starts_with(mark) && cards[0].contains("示例组") && cards[0].ends_with("你创建的"), "{cards:?}");
        assert!(cards[1].contains(&format!("独立浏览器 1/{max} 个账号")), "{cards:?}");
        assert_eq!(cards[1].contains("用到 20"), id != "free", "免费版不到期：{cards:?}");
        assert_eq!(lines(&helper(&m, &["team-list", "marks", "80"], "")), [format!("{mark} 示例组")]);
        // 终端里上不上色说的字一样；档位靠记号也分得开，不是只靠颜色（牌子两边的空、左边的竖条是上色时才有的）
        let words = |s: &str| s.replace('┃', " ").split_whitespace().collect::<Vec<_>>().join(" ");
        for args in [
            vec!["team-plans", "table"],
            vec!["team-list"],
            vec!["team-list", "show"],
            vec!["team-list", "marks", "80"],
            vec!["team-activate", "show", &tid],
        ] {
            let plain = lines(&helper(&m, &args, "")).join("\n");
            let mut colored = args.clone();
            colored.push("--color");
            let rich = ran(m.sb.helper(&colored).env("TERM", "xterm-256color").input("").timeout(Duration::from_secs(60)));
            let rich = lines(&rich).join("\n");
            assert!(rich.contains("\x1b[") && words(&bare(&rich)) == words(&plain), "{args:?}：\n{rich}\n{plain}");
        }
    }

    // 以前的叫法照旧认；说好了数的照说好的
    let (biz, _) = new_team(&m, "另一组", &[BOB]);
    let got = gw.redeem(&m, &biz, "BIZ-1");
    assert_eq!((got[2].as_str(), got[4].as_str(), got[6].as_str()), ("business", "77", "◆ Business"), "{got:?}");
    let table = lines(&helper(&m, &["team-plans", "table"], "")).join("\n");
    assert!(table.contains("◆ Business") && table.contains("▲ 现在"), "手里有旧的那一档时也列出来：\n{table}");
    assert!(table.contains("设备都不限"), "{table}");
    refused(&gw.activate(&m, "redeem", &biz, &[], "ODD-1\n"), "bad_code");
}

fn codes_add_up_and_no_day_is_lost(t: &mut Ctx) {
    let codes =
        obj! { "PRO-A" => days("pro", 30), "PRO-B" => days("pro", 30), "PRO-C" => days("pro", 30), "MAX-A" => days("max", 10) };
    let mut gw = Gateway::start(t, &codes, &[]);
    let (m, other) = (gw.mac(t, "renew"), gw.mac(t, "other"));
    let (tid, _) = new_team(&m, "示例组", &[ALICE]);
    let waits = |n: i64| if n > 0 { vec![("Pro".to_string(), n)] } else { Vec::new() };
    // 激活码、说的那句话的开头、现在是哪一档、还有几天、后面还排着几天的 Pro
    for (code, said, id, n, pro) in [
        ("PRO-A", "用到 ", "pro", 30, 0),
        ("PRO-B", "天数加上了，用到 ", "pro", 60, 0),
        ("MAX-A", "马上换成了 Max，用到 ", "max", 10, 60),
        ("PRO-C", "现在的 Max 更大，先用到 ", "max", 10, 90),
        // 用过的再输一次（换了电脑、凭证丢了）：重发一份，不加天数
        ("PRO-A", "这个激活码早就用在这个 Team 上了，天数没有变，用到 ", "max", 10, 90),
    ] {
        let got = gw.redeem(&m, &tid, code);
        assert!(got[2] == id && got[8].starts_with(said), "{code}：{got:?}");
        assert_eq!(got[8].ends_with(&format!("用完以后接着用 Pro {pro} 天")), pro > 0, "{code}：{got:?}");
        assert_eq!(left(&m, &tid), (id.to_string(), n, waits(pro)), "{code}");
    }
    let said = show(&m, &tid);
    assert!(said.contains("还有 10 天") && said.contains("接着用") && said.contains("Pro 90 天"), "{said}");
    // 用过的给不了别的 Team；没有的能当场重输
    let (tb, _) = new_team(&other, "乙组", &[ALICE]);
    let why = refused(&gw.activate(&other, "redeem", &tb, &[], "PRO-A\n"), "denied");
    assert!(why.contains("别的 Team"), "{why}");
    refused(&gw.activate(&other, "redeem", &tb, &[], "NOPE\n"), "bad_code");

    // Max 用完了：和网关对一遍就换成后面排着的，不用再输什么
    gw.travel(10 * DAY + 3600);
    assert_eq!(refresh(&m, Some(&tid)), std::slice::from_ref(&tid));
    assert_eq!(left(&m, &tid), ("pro".to_string(), 90, Vec::new()));
    assert!(refresh(&m, Some(&tid)).is_empty(), "没变就不说、不重新发布");
}

fn what_is_enabled_still_opens_after_it_runs_out(t: &mut Ctx) {
    let mut gw = Gateway::start(t, &obj! { "PRO-1" => days("pro", 30), "PRO-2" => days("pro", 30) }, &[]);
    let m = gw.mac(t, "late");
    let (tid, _) = new_team(&m, "示例组", &[ALICE, BOB, CAROL, DAVE]);
    assert_eq!(gw.redeem(&m, &tid, "PRO-1")[3], "4");
    gw.travel_both(&m, &tid, 31 * DAY);
    assert_eq!(brief(&m, &tid)["expired"], Value::Bool(true));

    // 启用过的照常打得开（比免费版多的也是）；和网关对过也不换成免费版：换了就只剩 3 个打得开
    assert!(refresh(&m, Some(&tid)).is_empty());
    for e in [ALICE, BOB, CAROL, DAVE] {
        assert_eq!(prepare(&m, e).code, 0, "{e}");
        assert_eq!(setup(&m, &key(&m, e))["BS_READY"], "1", "{e}");
    }
    let p = brief(&m, &tid);
    assert_eq!((p["plan"].str(), p["used_profiles"].i64(), p["max_profiles"].i64()), ("pro", 4, 20), "{p}");
    let said = show(&m, &tid);
    assert!(said.contains("已经到期") && said.contains("照常打得开") && said.contains("cca team upgrade"), "{said}");
    let row = lines(&helper(&m, &["team-activate", "status", &tid], ""))[2].clone();
    assert_eq!(row.split('\t').nth(7), Some("1"), "{row}");

    // 移得出去；再启用的按免费版的 3 个算，安装引导说的是同一件事
    let slot = |verb: &str| helper(&m, &["team-browser-profile", &tid, verb, "claude:bob@example.com"], "");
    lines(&slot("rm"));
    let why = refused(&slot("add"), "profile_limit");
    assert!(why.contains("到期了") && why.contains("最多 3 个"), "{why}");
    let s = setup(&m, &key(&m, BOB));
    assert_eq!((s["BS_STEP"].as_str(), s["BS_ACTION"].as_str(), s["BS_EXPIRED"].as_str()), ("slot", "upgrade", "1"), "{s:?}");
    assert!(s["BS_WHY"].contains("到期了") && s["BS_WHY"].contains("续上"), "{s:?}");
    // 用完了的码不能再用；换一个新的续上：从今天起算，又启用得了
    let why = refused(&gw.activate(&m, "redeem", &tid, &[], "PRO-1\n"), "denied");
    assert!(why.contains("用完了"), "{why}");
    assert!(gw.redeem(&m, &tid, "PRO-2")[8].starts_with("用到 "));
    assert_eq!(left(&m, &tid), ("pro".to_string(), 30, Vec::new()));
    assert_eq!(lines(&slot("add"))[3], "4");
}

fn a_refund_takes_the_plan_back(t: &mut Ctx) {
    let codes = |gone: bool| obj! { "PRO-1" => obj! { "plan" => "pro", "revoked" => gone } };
    let gw = Gateway::start(t, &codes(false), &[]);
    let (m, member) = (gw.mac(t, "refund"), gw.mac(t, "member"));
    let team = new_team(&m, "示例组", &[ALICE, BOB, CAROL, DAVE]);
    let tid = team.0.clone();
    let _srv = serve(t, &m, &team);
    assert_eq!(gw.redeem(&m, &tid, "PRO-1")[3], "4");
    join(&m, &member, &tid, &[ALICE, DAVE]);
    for x in [&m, &member] {
        assert_eq!(prepare(x, DAVE).code, 0);
    }
    // 后台那一趟一周问一次：刚问过的先不问
    assert!(refresh(&m, None).is_empty());
    gw.set_codes(&codes(true));
    assert!(refresh(&m, None).is_empty());
    assert_eq!(brief(&m, &tid)["plan"].str(), "pro");
    let asked = m.sb.cca.join("teams").join(&tid).join("plan.checked");
    let last: i64 = fsx::read_text(&asked).trim().parse().expect("上次问的时候");
    fsx::write(&asked, format!("{}\n", last - 7 * DAY));
    assert_eq!(refresh(&m, None), std::slice::from_ref(&tid), "到时候问了：换成免费版");
    assert_eq!(left(&m, &tid), ("free".to_string(), 0, Vec::new()));
    // 排在免费版名额后面的那个换回本机的 Google Chrome，别的设备上也是；作废了的码再输也没用
    sync(&member, &tid);
    for (x, how) in [(&m, "升到 Pro"), (&member, "管理员")] {
        assert!(prepare(x, ALICE).out.contains("B_KIND=cca-chromium"));
        refused(&prepare(x, DAVE), "no_chrome");
        let why = setup(x, &key(x, DAVE))["BS_WHY"].clone();
        assert!(why.contains("满了") && why.contains(how), "{why}");
    }
    let member = member.with_chrome();
    let r = prepare(&member, DAVE);
    assert!(r.code == 0 && r.out.is_empty(), "{r:?}");
    assert_eq!(setup(&member, &key(&member, DAVE))["BS_ACTION"], "ask");
    let why = refused(&gw.activate(&m, "redeem", &tid, &[], "PRO-1\n"), "denied");
    assert!(why.contains("退款"), "{why}");
}

fn the_free_plan_asks_nothing_and_is_limited_per_network(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro") }, &["--free-per-ip", "2"]);
    let on = |t: &mut Ctx, name: &str| {
        let m = gw.mac(t, name);
        let (tid, root) = new_team(&m, "个人组", &[ALICE]);
        (m, tid, root)
    };
    let (a, b, c) = (on(t, "a"), on(t, "b"), on(t, "c"));
    for (m, tid, _) in [&a, &b, &a] {
        assert_eq!(gw.free(m, tid, None)[2], "free", "开过的再开一次不另算");
    }
    assert_eq!(brief(&a.0, &a.1)["endpoint"].str(), gw.url(), "记着是哪台网关");
    let why = refused(&gw.activate(&c.0, "free", &c.1, &[], ""), "busy");
    assert!(why.contains("明天") && why.contains("激活码"), "说清楚什么时候行、现在还能怎样：{why}");
    assert_eq!(gw.redeem(&c.0, &c.1, "PRO-1")[2], "pro", "有激活码的不受这个限制");

    // 还没更新的授权网关（没有这个接口）：照实说，不说成连不上
    let srv = serve(t, &b.0, &(b.1.clone(), b.2.clone()));
    let pin = kit::pki::openssl_pin(srv.d.join("cert.pem"));
    let old = helper(&b.0, &["team-activate", "free", &b.1, "--endpoint", &srv.url(), "--pins", &pin], "");
    assert!(refused(&old, "not_found").contains("还没有更新"), "{old:?}");
}

/// 4.1.0-beta.4 及以前的授权网关留下的账本：换上新的程序以后，各个 Team 的档位、名额、到期的日子都不变，用过的激活码还是用过的
fn the_old_ledger_is_carried_over(t: &mut Ctx) {
    let mut gw = Gateway::start(t, &obj! { "OLD-1" => plan("pro"), "MAX-1" => days("max", 10) }, &[]);
    let m = gw.mac(t, "old");
    let (signed, _) = new_team(&m, "直签的", &[ALICE]);
    let (bought, _) = new_team(&m, "输过激活码的", &[BOB]);
    let paid = |profiles: i64, n: i64| {
        obj! {
            "plan" => "pro", "max_profiles" => profiles, "max_seats" => 100, "vault_versions" => 20, "vault_max_bytes" => 20 << 20,
            "exp" => now() as i64 + n * DAY,
        }
    };
    let old = obj! {
        "v" => 1,
        "owner_free_teams" => obj! {},
        "paid_teams" => obj! { signed.as_str() => paid(500, 3650), bought.as_str() => paid(50, 100) },
        "redeemed_codes" => obj! { "OLD-1" => bought.as_str() },
        "rosters" => obj! {},
    };
    gw.rewrite(|doc| *doc = old.clone());
    assert_eq!(gw.free(&m, &signed, None)[2..5], ["pro", "1", "500"], "再激活一次：还是原来那一档");
    assert_eq!(left(&m, &signed).1, 3650);
    // 名额比往上几档都多：别叫它「升」到更少的；没那么多的照常说
    assert!(brief(&m, &signed)["next"].is_null() && !show(&m, &signed).contains("再往上"), "{}", show(&m, &signed));
    assert!(gw.redeem(&m, &bought, "OLD-1")[8].contains("天数没有变"));
    assert_eq!(left(&m, &bought), ("pro".to_string(), 100, Vec::new()));
    assert!(brief(&m, &bought)["next"]["id"].str() == "max" && show(&m, &bought).contains("再往上        ◆ Max：60 个"));
    refused(&gw.activate(&m, "redeem", &signed, &[], "OLD-1\n"), "denied");
    gw.redeem(&m, &bought, "MAX-1");
    assert_eq!(left(&m, &bought), ("max".to_string(), 10, vec![("Pro".to_string(), 100)]), "升档：原来剩的天数留着");
    assert_eq!(fsx::read_json(gw.dir.join("data/commercial-state.json.v1")), old, "原来的那一份留着");
}

/// 授权网关前面的反向代理有时不收（421，请求没有到网关）：自己再送，人看不出来，激活码也只算一次；一直不收才说
fn a_421_in_front_of_the_gateway_is_sent_again(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro") }, &[]);
    let mut m = gw.mac(t, "front");
    let (tid, _) = new_team(&m, "示例组", &[ALICE]);
    m.misdirect(4);
    assert_eq!(gw.free(&m, &tid, None)[2], "free");
    assert_eq!(m.misdirected(), "0", "四次都碰上了");
    m.misdirect(4);
    assert_eq!(gw.redeem(&m, &tid, "PRO-1")[2], "pro");
    assert_eq!((m.misdirected().as_str(), left(&m, &tid).1), ("0", 365), "天数没有多算");
    m.misdirect(99);
    let why = refused(&gw.activate(&m, "redeem", &tid, &[], "PRO-1\n"), "server");
    assert!(why.contains("421"), "{why}");
    assert_eq!(m.misdirected(), "94", "再送四次还是这样就停");
}

fn setup_walks_through_the_steps(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! {}, &[]);
    let mut m = gw.mac(t, "setup");
    let app = m.sb.home.join("Apps/CCA Chromium.app");
    m.sb.set_env("CCA_CHROMIUM_APP", "");
    let at = |m: &Mac, key: &str| {
        let s = setup(m, key);
        (s["BS_STEP"].clone(), s["BS_ACTION"].clone(), s["BS_READY"] == "1")
    };
    let step = |a: &str, b: &str| (a.to_string(), b.to_string(), false);
    let now = |s: &BTreeMap<String, String>| ["BS_STEP", "BS_ACTION", "BS_TID", "BS_ENROLL"].map(|k| s[k].clone());

    // 1. 下载。一个 Team 都没有：之前先给自动建的「个人组」开免费版，不用注册
    let s = setup(&m, "-");
    assert_eq!(now(&s), ["kernel", "install", "", "1"]);
    assert!(s["BS_WHY"].contains("不用注册") && s["BS_PAID"].contains("Max"), "{s:?}");
    // 有一个、还没激活：开的就是它
    let (tid, _) = new_team(&m, "示例组", &[ALICE, BOB, CAROL, DAVE]);
    let s = setup(&m, ALICE);
    assert_eq!(now(&s), ["kernel", "install", tid.as_str(), "1"]);
    assert_eq!((s["BS_ADMIN"].as_str(), s["BS_WHO"].as_str()), ("1", "claude:alice@example.com"));
    // 开的时候点了名的只启用它，别的账号接着用 Google Chrome，不悄悄换；接着是下载
    let got = gw.free(&m, &tid, Some("claude:dave@example.com"));
    assert_eq!((got[3].as_str(), got[4].as_str(), got[7].as_str()), ("1", "3", "1"), "{got:?}");
    for who in ["claude:alice@example.com", "claude:bob@example.com"] {
        lines(&helper(&m, &["team-browser-profile", &tid, "add", who], ""));
    }
    let s = setup(&m, DAVE);
    assert_eq!(now(&s), ["kernel", "install", tid.as_str(), ""]);
    assert!(s["BS_WHY"].contains("示例组"), "{s:?}");
    let two = lines(&helper(&m, &["browser-setup", DAVE, "show"], "")).join("\n");
    assert!(two.contains("› 下载浏览器") && two.contains("· 启用账号") && two.lines().count() == 2, "{two}");

    // 2. 装好了：点名的那个能用了；名额给满了，排不上的要换一个或者升级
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
    assert_eq!(at(&m, "-"), ("ready".to_string(), String::new(), true), "没挑账号的只看下载那一步");

    // App 的账号页照同一份算，看的时候什么都不写
    for email in [ALICE, BOB, CAROL, DAVE] {
        let (s, g) = (setup(&m, if email == BOB { &m.bob } else { email }), seen(&m, email)["browser"]["setup"].clone());
        assert_eq!(
            (g["step"].str(), g["action"].as_str().unwrap_or(""), g["why"].as_str().unwrap_or(""), g["ready"].bool()),
            (s["BS_STEP"].as_str(), s["BS_ACTION"].as_str(), s["BS_WHY"].as_str(), s["BS_READY"] == "1"),
            "{email}"
        );
        let done: Vec<bool> = g["steps"].list().iter().map(|x| x["done"].bool()).collect();
        assert_eq!(done, [true, email == ALICE || email == DAVE], "{email}：{g}");
    }
}

fn the_teams_config_follows_the_account(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro") }, &[]);
    let (admin, member) = (gw.mac(t, "admin").with_chrome(), gw.mac(t, "member"));
    // 管理员的这台早就在用 alice 的浏览器了，还是旧版策略的记录
    opened_before(&admin, ALICE, "admin");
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
        let clean = fp["fp_v"].i64() == 3 && fp["anti_tamper_mode"].bool() && !NOISE.iter().any(|k| fp[*k].bool());
        assert!(clean && fp["hardware_mode"].str() == "host", "旧的默认噪声不跟着配置走，改用每台的真实硬件：{fp}");
    }
    let again = prepare(&admin, ALICE);
    assert!(again.code == 0 && !again.err.contains("已换上"), "管理员自己的还是那一台电脑，没什么要说的：{again:?}");
    // 「启用账号」列的（还没启用的那几个）只给管得了这个 Team 的设备
    assert!(brief(&admin, tid)["idle_profiles"].as_obj().is_some() && brief(&member, tid)["idle_profiles"].is_null());
    assert_eq!(peek(&member, ALICE)[0], "synced");
    fill(&member.live(ALICE), "member");

    // 管理员重新定一份：管理员这台的浏览器没开着，当场换上（打开时没什么要说的）；别的设备下次打开时换上，换的时候说一声
    let new = lines(&helper(&admin, &["team-browser-config", tid, "new", "claude:alice@example.com"], ""));
    assert_eq!((new[0].as_str(), new[2].as_str(), new[3].as_str(), new[5].as_str()), ("示例组", ALICE, "2", "2"), "{new:?}");
    assert_eq!(peek(&admin, ALICE)[..3], ["synced", "示例组", "2"]);
    sync(&member, tid);
    assert_eq!(peek(&member, ALICE)[..3], ["pending", "示例组", "2"]);
    let g = seen(&member, ALICE)["browser"]["config"].clone();
    assert_eq!((g["state"].str(), g["rev"].i64(), g["theirs"]["chip"].is_null()), ("pending", 2, false), "{g}");
    let r = prepare(&member, ALICE);
    assert!(r.code == 0 && r.err.contains("已换上「示例组」定的浏览器配置（第 2 版"), "{r:?}");
    assert!(r.err.contains(&new[4]), "说清楚换成了什么样的电脑：{r:?}");
    assert_eq!(peek(&member, ALICE)[0], "synced");
    for m in [&admin, &member] {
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

/// Ultra 的名额用满、全给了一台成员设备：一份配置原样装不下（服务器一台设备最多收 128 KB），压在一起带，收到以后一份都不少
fn a_full_ultra_team_reaches_one_device(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "ULTRA-1" => plan("ultra") }, &[]);
    let (admin, member) = (gw.mac(t, "admin"), gw.mac(t, "member"));
    let emails: Vec<String> = (1..=200).map(|i| format!("first.lastname{i:03}@example.com")).collect();
    let all: Vec<&str> = emails.iter().map(String::as_str).collect();
    for m in [&admin, &member] {
        let mut table = fsx::read_json(m.sb.cca.join("accounts.json"));
        for e in &all {
            table.as_obj_mut().expect("账号表").insert(*e, "US-A");
        }
        fsx::write(m.sb.cca.join("accounts.json"), json::dumps(&table, &Style::pretty()));
    }
    let team = new_team(&admin, "示例组", &all);
    let tid = team.0.as_str();
    let _srv = serve(t, &admin, &team);
    gw.redeem(&admin, tid, "ULTRA-1");
    join(&admin, &member, tid, &all);

    let doc = fsx::read_json(member.sb.cca.join("teams").join(tid).join("doc.json"))["doc"].clone();
    let raw = json::dumps(&doc, &Style::default()).len();
    assert!(raw > 98_304, "原样就装得下的话这条用例什么也没测到：{raw}");
    let many = |k: &str| doc[k]["claude"].as_obj().map_or(0, |m| m.len());
    assert_eq!((many("browser_configs"), many("browser_keys"), doc["browser_profiles"]["claude"].list().len()), (200, 200, 200));
    for e in [all[0], all[199]] {
        assert_eq!(peek(&member, e)[..3], ["first", "示例组", "1"], "第一次打开就用 Team 的：{e}");
    }
    // 管理员重新定了一份：照样发得过去
    lines(&helper(&admin, &["team-browser-config", tid, "new", &format!("claude:{}", all[199])], ""));
    sync(&member, tid);
    assert_eq!(peek(&member, all[199])[..3], ["first", "示例组", "2"]);
}

fn a_used_browser_is_never_switched_silently(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro") }, &[]);
    let (admin, member) = (gw.mac(t, "admin"), gw.mac(t, "member").with_chrome());
    // 成员加入以前就在用 alice 的独立浏览器；bob 只拿 Google Chrome 打开过
    opened_before(&member, ALICE, "member");
    assert_eq!(prepare(&member, BOB).code, 0);
    fill(&member.live(BOB), "chrome");
    let own = record(&member, ALICE)["fingerprint"].clone();
    let team = new_team(&admin, "示例组", &[ALICE, BOB]);
    let tid = team.0.as_str();
    let _srv = serve(t, &admin, &team);
    gw.redeem(&admin, tid, "PRO-1");
    join(&admin, &member, tid, &[ALICE, BOB]);

    assert_eq!(peek(&member, BOB)[0], "first", "网站没见过这台给它抽的那份配置：第一次用独立浏览器打开就用 Team 的");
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
    refused(&config(&member, CAROL, "team"), "browser_config_none");
}

fn swapping_an_account_is_all_or_nothing(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "SMALL-1" => obj! { "plan" => "pro", "max_profiles" => 3 } }, &[]);
    let m = gw.mac(t, "swap");
    let (tid, _) = new_team(&m, "示例组", &[ALICE, BOB, CAROL, DAVE]);
    gw.free(&m, &tid, None);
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
    assert!(prepare(&m, DAVE).out.contains("B_KIND=cca-chromium"));
    refused(&prepare(&m, BOB), "no_chrome"); // 换下来的用 Google Chrome，这台上没装
    let why = setup(&m, &m.bob)["BS_WHY"].clone();
    assert!(why.contains("3/3") && why.contains("满了"), "{why}");
    refused(&swap(BOB, ALICE), "no_slot");
    refused(&swap(ALICE, CAROL), "profile_limit");
}

/// 这台上这个账号的 `cca-identity.json`
pub fn identity(m: &Mac, email: &str) -> Value {
    fsx::read_json(m.live(email).join("cca-identity.json"))
}

/// 扔掉手里存着的授权（像换了电脑、从备份恢复的）
fn drop_licence(m: &Mac, email: &str) {
    let mut rec = record(m, email);
    rec.as_obj_mut().expect("记录").remove("license");
    fsx::write_mode(m.acc("claude", email).join("browser.json"), json::dumps(&rec, &Style::pretty()), 0o600);
}

/// 内核自己验授权（Info.plist 带 `CCALicense` 的）：第一次打开向网关要一份，以后不用联网；换了配置再要，要得到的份数有限
fn the_kernel_opens_only_what_the_gateway_signed(t: &mut Ctx) {
    let mut gw = Gateway::start(t, &obj! { "PRO-1" => days("pro", 30) }, &[]);
    let m = gw.mac(t, "licence");
    let (tid, _) = new_team(&m, "示例组", &[ALICE, BOB, CAROL]);
    gw.free(&m, &tid, None);
    // 以前的内核不验：不带授权，也不用联网
    assert_eq!(prepare(&m, ALICE).code, 0);
    assert!(identity(&m, ALICE).get("license").is_none() && identity(&m, ALICE).get("fixed").is_none());

    let app = m.sb.home.join("Apps/CCA Chromium.app");
    chromefake::want_license(&app, 1);
    gw.srv.stop();
    let why = refused(&prepare(&m, ALICE), "browser_license");
    assert!(why.contains("浏览器授权") && why.contains("连不上授权网关"), "{why}");
    gw.rewrite(|_| {});
    assert_eq!(prepare(&m, ALICE).code, 0);
    let doc = identity(&m, ALICE);
    let fixed = spec::identity_open(&doc, &gw.pubkey).expect("内核打得开");
    let salt = fsx::read_json(m.sb.cca.join("teams").join(&tid).join("admin.json"))["salt"].str().to_string();
    let pid = spec::browser_pid(&salt, "claude", ALICE);
    assert_eq!((doc["license"]["tid"].str(), doc["license"]["pid"].str()), (tid.as_str(), pid.as_str()));
    assert_eq!(fixed["salt"].str(), spec::identity_salt(&salt, &pid), "掺着盐：网关猜不出是什么配置");
    for (k, v) in fixed.obj().iter().filter(|(k, _)| *k != "salt") {
        assert_eq!(doc[k], *v, "平铺着的和授权的是同一份：{k}");
    }
    assert_eq!(fixed["seed"], record(&m, ALICE)["fingerprint"]["seed"]);

    // 网关停着也打得开；管理员重新定了一份配置，就要再要一份
    gw.srv.stop();
    let again = prepare(&m, ALICE);
    assert!(again.code == 0 && spec::identity_open(&identity(&m, ALICE), &gw.pubkey).is_ok(), "{again:?}");
    lines(&helper(&m, &["team-browser-config", &tid, "new", "claude:alice@example.com"], ""));
    refused(&prepare(&m, ALICE), "browser_license");
    gw.rewrite(|_| {});
    assert_eq!(prepare(&m, ALICE).code, 0);
    let new = spec::identity_open(&identity(&m, ALICE), &gw.pubkey).expect("换了配置也打得开");
    assert!(new["seed"] != fixed["seed"] && identity(&m, ALICE)["license"]["cfg"] != doc["license"]["cfg"]);

    // 网关只记得摘要：看不出配置、邮箱。30 天里给得出的份数有限，给过的随时再给
    let led = fsx::read_text(gw.dir.join("data/commercial-state.json"));
    assert!(!led.contains(&fixed["seed"].to_string()) && !led.contains("alice"), "{led}");
    assert_eq!(json::parse(&led).expect("账本")["rosters"][tid.as_str()]["configs"].list().len(), 2);
    gw.rewrite(|doc| {
        let row = ["rosters", tid.as_str()].iter().fold(doc, |at, k| at.as_obj_mut().and_then(|o| o.get_mut(k)).expect("名册"));
        let Some(Value::List(used)) = row.as_obj_mut().and_then(|o| o.get_mut("configs")) else { panic!("没记给过的配置") };
        while used.len() < 15 {
            used.push(list![pid.as_str(), crypto::token_hex(16), now() as i64]);
        }
    });
    let why = refused(&prepare(&m, BOB), "browser_quota");
    assert!(why.contains("30 天") && why.contains("升级套餐"), "{why}");
    drop_licence(&m, ALICE);
    assert_eq!(prepare(&m, ALICE).code, 0, "给过的随时再给");

    // 升级了就有；可一个账号自己也有个上限（上面记的都是它的）：定新的时就说，不等到打开；原来的那一份照常打得开
    gw.redeem(&m, &tid, "PRO-1");
    assert_eq!(prepare(&m, BOB).code, 0);
    let used = record(&m, ALICE);
    let alice = "claude:alice@example.com";
    let models = lines(&m.run(&["models", "all"], ""));
    let mut ids = models.iter().map(|l| l.split('\t').next().expect("编号"));
    let other = ids.find(|id| used["fingerprint"]["hardware_tier_id"].str() != *id).expect("别的机型");
    for r in [
        helper(&m, &["team-browser-config", &tid, "new", alice], ""),
        helper(&m, &["team-browser-config", &tid, "pick", alice, other, "-"], ""),
    ] {
        let why = refused(&r, "quota");
        assert!(why.contains("这个账号") && why.contains("照常打得开"), "{why}");
    }
    let why = refused(&m.run(&["config", &key(&m, ALICE), "set", other, "-"], ""), "browser_quota");
    assert!(why.contains("这个账号"), "只换这台的也一样：{why}");
    assert_eq!((peek(&m, ALICE)[0].as_str(), record(&m, ALICE)["fingerprint"] == used["fingerprint"]), ("synced", true));
    assert_eq!(prepare(&m, ALICE).code, 0);
    // 只换系统不用另外要：授权管的是机型那些（这台读不出自己的硬件，网站看到的是留着的那一款：指定成它、换个系统；真实硬件的系统是每台自己的）
    let now = used["fingerprint"]["os_version"].str().to_string();
    let tier = used["fingerprint"]["hardware_tier_id"].str();
    let fits = lines(&m.run(&["models", tier], ""));
    let to = fits.iter().find(|v| **v != now).expect("另一个装得上的系统");
    assert_eq!(lines(&helper(&m, &["team-browser-config", &tid, "pick", alice, tier, to], ""))[3], "3");
    assert!(prepare(&m, ALICE).code == 0 && spec::identity_open(&identity(&m, ALICE), &gw.pubkey).is_ok());
    assert_eq!(identity(&m, ALICE)["platform_version"].str(), to);

    // 到期以后，启用着的照样拿得到
    gw.travel_both(&m, &tid, 31 * DAY);
    assert_eq!(brief(&m, &tid)["expired"], Value::Bool(true));
    drop_licence(&m, BOB);
    assert_eq!(prepare(&m, BOB).code, 0);
    assert!(spec::identity_open(&identity(&m, BOB), &gw.pubkey).is_ok());

    // 内核比这一版 cca 新：先更新 cca，不写一份它打不开的
    chromefake::want_license(&app, 2);
    let why = refused(&prepare(&m, ALICE), "browser_license");
    assert!(why.contains("cca update"), "{why}");
}

/// 离线激活的 Team 没和授权网关连过，要不到授权：说清楚请管理员运行哪一句。运行过就行，套餐、启用着的账号都不变
fn an_offline_team_gets_its_licences_once_online(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! {}, &[]);
    let m = gw.mac(t, "offline");
    let (tid, root) = new_team(&m, "示例组", &[ALICE, BOB]);
    let salt = fsx::read_json(m.sb.cca.join("teams").join(&tid).join("admin.json"))["salt"].str().to_string();
    let pids = [ALICE, BOB].map(|e| spec::browser_pid(&salt, "claude", e)).join(",");
    let args = ["commercial-issue", "bundle", "--tid", &tid, "--root", &root, "--plan", "pro", "--pids", &pids];
    let bundle = lines(&helper(&m, &args, &fsx::read_text(gw.dir.join("signing.key")))).remove(0);
    lines(&helper(&m, &["team-activate", "bundle", &tid], &bundle));
    let before = left(&m, &tid);
    assert_eq!((before.0.as_str(), prepare(&m, ALICE).code), ("pro", 0), "以前的内核不用授权");
    chromefake::want_license(&m.sb.home.join("Apps/CCA Chromium.app"), 1);
    let why = refused(&prepare(&m, ALICE), "browser_license");
    assert!(why.contains("离线激活") && why.contains(&format!("cca team activate {} --free", &tid[..8])), "{why}");
    let got = gw.free(&m, &tid, None);
    assert_eq!((got[2].as_str(), got[3].as_str(), left(&m, &tid)), ("pro", "2", before), "{got:?}");
    for who in [ALICE, BOB] {
        let r = prepare(&m, who);
        assert!(r.code == 0 && spec::identity_open(&identity(&m, who), &gw.pubkey).is_ok(), "{who}：{r:?}");
    }
}

/// 授权只给 Team 自己的设备、启用着的账号：成员的设备也要得到；别人的签名、没启用的账号要不到
fn a_licence_is_for_the_teams_own_devices_and_accounts(t: &mut Ctx) {
    let mut gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro") }, &[]);
    let (admin, member) = (gw.mac(t, "admin"), gw.mac(t, "member"));
    let team = new_team(&admin, "示例组", &[ALICE, BOB]);
    let tid = team.0.as_str();
    let _srv = serve(t, &admin, &team);
    gw.redeem(&admin, tid, "PRO-1");
    join(&admin, &member, tid, &[ALICE]);
    for m in [&admin, &member] {
        chromefake::want_license(&m.sb.home.join("Apps/CCA Chromium.app"), 1);
        assert_eq!(prepare(m, ALICE).code, 0);
    }
    let (a, b) = (identity(&admin, ALICE), identity(&member, ALICE));
    assert!(spec::identity_open(&a, &gw.pubkey).is_ok() && spec::identity_open(&b, &gw.pubkey).is_ok());
    assert_eq!(a["license"]["cfg"], b["license"]["cfg"], "两台用的是同一份配置：网关那边只算一份");
    let configs = || fsx::read_json(gw.dir.join("data/commercial-state.json"))["rosters"][tid]["configs"].list().len();
    assert_eq!(configs(), 1);

    // 拿着成员的凭证，换一把私钥签；编号、摘要乱写；问一个没启用的账号
    let dir = member.sb.cca.join("teams").join(tid);
    let service = fsx::read_json(dir.join("doc.json"))["doc"]["browser_service"].clone();
    let body = |pid: &str, cfg: &str| {
        obj! { "tid" => tid, "pid" => pid, "cfg" => cfg, "grant" => service["grant"].clone(), "seat" => service["seat"].clone() }
    };
    let (pid, cfg) = (a["license"]["pid"].str(), crypto::token_hex(32));
    let ask = |key: &Path, pid: &str, cfg: &str| {
        let (code, j) = raw_commercial_post(gw.port, &gw.pin, "/v1/browser/license", key, body(pid, cfg));
        (code, j.get("error").and_then(Value::as_str).unwrap_or("").to_string())
    };
    let thief = gw.dir.join("thief");
    kit::pki::keygen_as(&thief, "thief");
    let mine = dir.join("id_ed25519");
    assert_eq!(ask(&mine, pid, a["license"]["cfg"].str()), (200, String::new()), "成员的设备签的认");
    assert_eq!(ask(&thief, pid, &cfg), (403, "denied".to_string()));
    assert_eq!(ask(&mine, &crypto::token_hex(16), &cfg), (402, "profile_limit".to_string()));
    for (pid, cfg) in [("nobody", cfg.as_str()), (pid, "short")] {
        assert_eq!(ask(&mine, pid, cfg), (400, "bad_id".to_string()));
    }
    // 那台电脑的时间不准：签名对也不收（怕是重放的），说清楚差多少
    let mut early = body(pid, &cfg);
    early.as_obj_mut().expect("请求").insert("ts", now() as i64 + 3 * 3600 + 60);
    let (code, j) = raw_commercial_post(gw.port, &gw.pin, "/v1/browser/license", &mine, early);
    assert!(code == 403 && j["error"].str() == "clock" && j["message"].str().contains("快了 3 小时"), "{j}");
    assert_eq!(configs(), 1, "没给的不算数");

    // 网关的名单里没有它了（名单没对上）：说清楚请谁、怎么对
    gw.rewrite(|doc| {
        let row = ["rosters", tid].iter().fold(doc, |at, k| at.as_obj_mut().and_then(|o| o.get_mut(k)).expect("名册"));
        row.as_obj_mut().expect("名册").insert("pids", Vec::<Value>::new());
    });
    drop_licence(&member, ALICE);
    let why = refused(&prepare(&member, ALICE), "browser_quota");
    assert!(why.contains("管理员") && why.contains("browser-profile sync"), "{why}");
}
