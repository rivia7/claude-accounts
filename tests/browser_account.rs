//! 账号的浏览器上每个账号自己的三样（docs/dev/browser.md「套餐」「指定机型和系统」「内核的自动更新」）：云端备份付费的套餐才有；指定机型和
//! macOS 的版本，管理员给全组换、成员只换自己这台的；跟不跟着自动更新内核。真的授权网关、真的 Team 服务器，辅助程序当黑盒跑；命令怎么问、
//! 后台多久查一次在回归的 10h，查到新内核怎么下、怎么装在 `cmd/clients/tests.rs`。

use crate::browser_data::{exported_profile, fill, jar_values, lines, refused, Holder, Mac, ALICE, BOB};
use crate::browser_plans::{
    brief, config, days, helper, identity, join, key, legacy, new_team, peek, plan, prepare, record, seen, serve, sync, Gateway,
    DAY,
};
use kit::fleet::now;
use kit::harness::{self, Ctx, Module, Need};
use kit::json::{self, Style, Value};
use kit::sandbox::Ran;
use kit::{case, chromefake, fsx, obj};
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::Command;

pub const MODULE: Module = Module {
    name: "browser_account",
    src: include_str!("browser_account.rs"),
    default: true,
    tests: &[
        case!(the_cloud_is_for_paid_plans).needs(MAC),
        case!(an_account_gets_the_mac_it_is_told).needs(MAC),
        case!(each_mac_uses_its_own_hardware).needs(MAC),
        case!(an_account_can_stay_on_its_kernel).needs(MAC),
        case!(the_kernel_that_stored_it_reads_it),
        case!(an_open_window_keeps_the_kernel_it_was_started_with),
    ],
};

/// 账号浏览器装在这台 Mac 上的那一半（安装引导、`_gui state` 里账号的 browser）只在 macOS 上有：Linux 上这几个用例看到的是空的
const MAC: &[Need] = &[Need::MacOs];

const CAROL: &str = "carol@example.com";

/// 免费版没有云端备份；付费的存得上；退了款（网关自己拦）、到期了的存不上新的，以前存的还取得回来
fn the_cloud_is_for_paid_plans(t: &mut Ctx) {
    let mut gw = Gateway::start(t, &obj! { "PRO-1" => days("pro", 30) }, &[]);
    let m = gw.mac(t, "cloud");
    let (tid, _) = new_team(&m, "示例组", &[BOB]);
    let cloud = |m: &Mac| seen(m, BOB)["browser"]["cloud"].as_str().unwrap_or("-").to_string();
    let push = |m: &Mac| m.run(&["push", &key(m, BOB)], "");
    assert_eq!(cloud(&m), "-", "还没启用");
    gw.free(&m, &tid, None);
    assert_eq!(prepare(&m, BOB).code, 0);
    let jar = exported_profile(&m, now() + 86400.0).len();
    assert!(seen(&m, BOB)["browser"]["team_profile"].bool() && cloud(&m) == "-", "免费版有独立浏览器，没有云端");
    let why = refused(&push(&m), "browser_no_cloud");
    assert!(why.contains("免费版") && why.contains(&format!("cca team upgrade {}", &tid[..8])), "{why}");
    assert!(why.contains("这台 Mac 上的备份照常能用"), "{why}");
    lines(&m.run(&["backup", &key(&m, BOB)], ""));

    // 付费的：存得上、取得回来
    gw.redeem(&m, &tid, "PRO-1");
    assert_eq!(cloud(&m), "save");
    assert_eq!(lines(&push(&m))[2], jar.to_string());
    let pull = |m: &Mac| lines(&m.run(&["pull", &key(m, BOB)], ""));
    let stored = || all_vault_files(&gw.dir.join("data/vault"));
    let one = stored();
    assert_eq!(one.len(), 1, "存了一份：{one:?}");

    // 退了款，这台手里的凭证还写着 Pro：网关照自己的账本，不收新的
    gw.set_codes(&obj! { "PRO-1" => obj! { "plan" => "pro", "ttl" => 30 * DAY, "revoked" => true } });
    let why = refused(&push(&m), "browser_no_cloud");
    assert!(why.contains("存不上新的") && why.contains("取得回来"), "{why}");
    assert_eq!(stored(), one);
    assert_eq!(pull(&m)[3], jar.to_string(), "以前存的是他自己的");

    // 到期了：这台自己就知道，不用等网关说
    gw.set_codes(&obj! { "PRO-1" => days("pro", 30) });
    gw.travel_both(&m, &tid, 31 * DAY);
    assert!(brief(&m, &tid)["expired"].bool() && cloud(&m) == "load");
    let why = refused(&push(&m), "browser_no_cloud");
    assert!(why.contains("到期") && why.contains("续上"), "{why}");
    assert_eq!(pull(&m)[3], jar.to_string());
    assert_eq!(jar_values(&m, &m.live(BOB)).len(), jar);
}

/// 默认用每台 Mac 自己的真实硬件（过验证，docs/dev/browser.md「真实硬件」）：Team 定的一份在每台 Mac 上看到的是那一台的芯片、核数、系统，
/// 授权管的那一段照它写（屏幕、显卡是那一台自己的，不伪装）；4.1.5 及以前一直用着一款机型的，下次打开时换成它、说一句；指定一款机型的两台一样，
/// 能换回来；真实硬件不能另外指定系统，读不出这台的硬件时不给选。给人看的只写「真实硬件」，这台 Mac 的芯片和系统只在
/// `cca browser config 账号`、选机型时写
fn each_mac_uses_its_own_hardware(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro") }, &[]);
    let (mut admin, mut member) = (gw.mac(t, "admin").with_chrome(), gw.mac(t, "member"));
    admin.sb.set_env("CCA_HOST_MAC", "Apple M4 Pro|14|24|994|26.7.4");
    member.sb.set_env("CCA_HOST_MAC", "Apple M3|8|8|245|26.6.2");
    let team = new_team(&admin, "示例组", &[ALICE, BOB]);
    let tid = team.0.as_str();
    let _srv = serve(t, &admin, &team);
    gw.redeem(&admin, tid, "PRO-1");
    join(&admin, &member, tid, &[ALICE]);
    // 管理员这台早就用着它（4.1.5 及以前定的一款机型）：下次打开时换成这台的真实硬件，说从什么换成什么
    assert_eq!(prepare(&admin, ALICE).code, 0);
    fill(&admin.live(ALICE), "admin");
    legacy(&admin, ALICE);
    let was = record(&admin, ALICE)["fingerprint"].clone();
    let r = prepare(&admin, ALICE);
    let told = "这个账号的浏览器改用这台 Mac 的真实硬件，原来是 ";
    assert!(r.code == 0 && r.err.contains(told), "{r:?}");
    assert_eq!(prepare(&member, ALICE).code, 0);
    for (m, chip, cores, os) in [(&admin, "Apple M4 Pro", 14, "26.7.4"), (&member, "Apple M3", 8, "26.6.2")] {
        let g = seen(m, ALICE)["browser"]["config"].clone();
        let now = &g["now"];
        assert!(
            now.get("host").and_then(Value::as_bool) == Some(true) && now["chip"].str() == chip && now["os"].str() == os,
            "网站看到的是这台（{chip}）自己的：{g}"
        );
        assert_eq!((g["state"].str(), g["pick"]["model"].str(), g["pick"]["os"].str()), ("synced", "host", os), "{g}");
        let id = identity(m, ALICE);
        assert_eq!((id["hardware_concurrency"].i64(), id["platform_version"].str()), (cores, os), "{id}");
        assert!(id.get("screen_width").is_none() && id["webgl_spoof"].as_bool() == Some(false), "屏幕、显卡是这台自己的：{id}");
        let fp = record(m, ALICE)["fingerprint"].clone();
        assert_eq!((&fp["seed"], fp["hardware_mode"].str(), fp["fp_v"].i64()), (&was["seed"], "host", 3), "还是那一份：{fp}");
    }

    // 命令行里怎么说：看一个账号的配置时才写这台 Mac 的芯片、系统、内存（排查用），别处不写。还没打开过的（bob）也一样
    let specs =
        ["Apple M4 Pro · 14 核 · macOS 26.7.4，内存 24 GB，硬盘 1 TB", "Apple M3 · 8 核 · macOS 26.6.2，内存 8 GB，硬盘 256 GB"];
    let text = |r: Ran| lines(&r).join("\n");
    for (m, specs) in [(&admin, specs[0]), (&member, specs[1])] {
        let k = key(m, ALICE);
        let full = text(m.run(&["config", &k], ""));
        assert!(full.contains("硬件配置  真实硬件\n") && full.contains(&format!("这台 Mac：{specs}\n")), "{full}");
        assert!(full.contains("配置来源  和「示例组」一致（第 1 版"), "{full}");
        for args in [&["browser-data", "status", &k][..], &["browser-sync", "list"], &["team-activate", "show", tid]] {
            let said = text(helper(m, args, ""));
            assert!(
                said.contains("真实硬件") && !said.contains("过验证") && !said.contains("Apple M") && !said.contains("macOS 26"),
                "{args:?}：{said}"
            );
        }
    }
    let first = text(admin.run(&["config", &key(&admin, BOB)], ""));
    assert!(first.contains("硬件配置  真实硬件：第一次打开时用这台 Mac 自己的（「示例组」定的，第 1 版"), "{first}");
    assert!(first.contains(&format!("这台 Mac：{}\n", specs[0])), "{first}");

    // 能选的第一行是这台的真实硬件；管理员给它定一款机型：两台看到的是同一台电脑；再换回真实硬件：又是各自的
    let models: Vec<Vec<String>> = lines(&admin.run(&["models", "all"], "")).iter().map(|l| cols(l)).collect();
    assert_eq!(models[0], ["host", "Apple M4 Pro · 14 核 · macOS 26.7.4", ""], "{models:?}");
    let tier = models[1][0].clone();
    let alice = "claude:alice@example.com";
    let give = |to: [&str; 2]| helper(&admin, &["team-browser-config", tid, "pick", alice, to[0], to[1]], "");
    lines(&give([&tier, "-"]));
    sync(&member, tid);
    let mut looks = Vec::new();
    for m in [&admin, &member] {
        assert_eq!(prepare(m, ALICE).code, 0);
        assert_eq!(seen(m, ALICE)["browser"]["config"]["pick"]["model"].str(), tier);
        let id = identity(m, ALICE);
        assert!(id.get("screen_width").is_some(), "一款机型有它的屏幕：{id}");
        looks.push(["hardware_concurrency", "screen_width", "platform_version"].map(|k| id[k].clone()));
    }
    assert_eq!(looks[0], looks[1], "两台是同一台电脑");
    lines(&give(["host", "-"]));
    sync(&member, tid);
    for (m, cores) in [(&admin, 14), (&member, 8)] {
        assert_eq!(prepare(m, ALICE).code, 0);
        assert_eq!(identity(m, ALICE)["hardware_concurrency"].i64(), cores);
    }
    // 真实硬件的系统就是每台自己的：不能另外指定；本来就是它的说本来就是这样
    refused(&give(["host", "26.6.2"]), "bad_model");
    refused(&member.run(&["config", &key(&member, ALICE), "set", "host", "26.6.2"], ""), "browser_config_bad");
    let same = cols(&lines(&member.run(&["config", &key(&member, ALICE), "target", "host", "-"], ""))[0]);
    assert_eq!((same[3].as_str(), same[6].as_str()), ("host", "-"), "{same:?}");

    // 读不出这台的硬件：不给选，也不收；网站看到的、现在是哪一款照留着的那一款说
    member.sb.set_env("CCA_HOST_MAC", "none");
    let listed = lines(&member.run(&["models", "all"], ""));
    assert!(listed.iter().all(|l| !l.starts_with("host\t")), "{listed:?}");
    refused(&member.run(&["config", &key(&member, ALICE), "set", "host", "-"], ""), "browser_config_bad");
    let g = seen(&member, ALICE)["browser"]["config"].clone();
    assert!(g["now"].get("host").is_none() && g["pick"]["model"].str() == tier, "{g}");
}

/// 网关存着的加密备份（不算目录）
fn all_vault_files(dir: &std::path::Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for e in std::fs::read_dir(dir).into_iter().flatten().map(|e| e.expect("目录项").path()) {
        if e.is_dir() {
            out.extend(all_vault_files(&e));
        } else if e.extension().is_some_and(|x| x == "ccab") {
            out.push(e);
        }
    }
    out.sort();
    out
}

/// 一行几栏
fn cols(line: &str) -> Vec<String> {
    line.split('\t').map(String::from).collect()
}

/// 管理员指定的全组的设备都换（这台的浏览器没开着的当场换上，开着的、别的 Mac 下次打开时），成员指定的只换自己这台；种子不动，所以还是同一份配置；
/// 装不上的系统、没有的机型说清楚
fn an_account_gets_the_mac_it_is_told(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro") }, &[]);
    let (admin, member) = (gw.mac(t, "admin").with_chrome(), gw.mac(t, "member"));
    let team = new_team(&admin, "示例组", &[ALICE, BOB]);
    let tid = team.0.as_str();
    let _srv = serve(t, &admin, &team);
    gw.redeem(&admin, tid, "PRO-1");
    join(&admin, &member, tid, &[ALICE]);
    for m in [&admin, &member] {
        assert_eq!(prepare(m, ALICE).code, 0);
    }
    let target = |m: &Mac, to: &[&str]| {
        let k = key(m, ALICE);
        cols(&lines(&m.run(&[&["config", &k, "target"], to].concat(), ""))[0])
    };
    let (a, b) = (target(&admin, &[]), target(&member, &[]));
    assert_eq!(a[..3], ["team", tid, "示例组"], "管理员改的是给全组定的那一份");
    assert_eq!(b[..3], ["own", "-", "示例组"], "成员只改这台的，从此不跟着它换");
    assert!(a[3..6] == b[3..6] && a[6] == "-", "现在是同一台电脑：{a:?} {b:?}");

    // 能选的：一行一个机型、最早装得上哪一版；写一个编号是它装得上的系统，新的在前
    let models: Vec<Vec<String>> = lines(&admin.run(&["models", "all"], "")).iter().map(|l| cols(l)).collect();
    let systems = |id: &str| lines(&admin.run(&["models", id], ""));
    let oldest = models.iter().map(|m| &m[2]).min_by_key(|v| version(v)).expect("有机型").clone();
    for m in &models {
        assert_eq!(systems(&m[0]).last(), Some(&m[2]), "{m:?}");
    }
    let mut others = models.iter().filter(|m| m[0] != a[3]);
    let late = others.clone().find(|m| m[2] != oldest).expect("装不上最早那一版系统的机型");
    let any = others.find(|m| m[0] != late[0]).expect("再一个机型");
    let os = systems(&late[0])[0].clone();

    // 管理员给它指定：先说会换成什么样，种子这些不动
    let seed = record(&admin, ALICE)["fingerprint"]["seed"].clone();
    let said = target(&admin, &[&late[0], &os])[6].clone();
    assert!(said.contains(&late[1]) && said.ends_with(&format!("macOS {os}")), "{said}");
    let alice = "claude:alice@example.com";
    let give = |to: [&str; 2]| helper(&admin, &["team-browser-config", tid, "pick", alice, to[0], to[1]], "");
    let got = lines(&give([&late[0], &os]));
    assert_eq!((&*got[2], &*got[3], &*got[4], &*got[5]), (ALICE, "2", said.as_str(), "2"), "{got:?}");
    let same = lines(&give([&late[0], &os]));
    assert_eq!((&*same[3], &*same[5]), ("2", "-"), "没变的不涨版本：{same:?}");
    sync(&member, tid);
    // 管理员这台的浏览器没开着：当场换上，App 上马上就是新的那一台电脑、打开时不用再说；别的 Mac 下次打开时换上，换的时候说一句
    for (m, team) in [(&admin, true), (&member, false)] {
        let g = seen(m, ALICE)["browser"]["config"].clone();
        let (state, shown) = if team { ("synced", &g["now"]) } else { ("pending", &g["theirs"]) };
        assert_eq!((g["state"].str(), g["rev"].i64(), shown["os"].str()), (state, 2, os.as_str()), "{g}");
        assert_eq!(peek(m, ALICE)[..3], [state, "示例组", "2"]);
        assert_eq!(g["pick"], obj! { "model" => late[0].as_str(), "os" => os.as_str(), "team" => team }, "App 照它选中现在的");
        let r = prepare(m, ALICE);
        let told = r.err.contains("已换上「示例组」定的浏览器配置（第 2 版") && r.err.contains(&said);
        assert!(r.code == 0 && told != team, "当场换上了的打开时不再说：{r:?}");
        let fp = record(m, ALICE)["fingerprint"].clone();
        assert_eq!((&fp["seed"], fp["hardware_tier_id"].str()), (&seed, late[0].as_str()), "还是那一份，只换了机型和系统");
        assert_eq!(identity(m, ALICE)["platform_version"].str(), os, "网站问到的就是它");
    }

    // 装不上的、没有的：说清楚，Team 的配置不动
    let why = refused(&give(["-", &oldest]), "bad_model");
    assert!(why.contains(&format!("装不了 macOS {oldest}")) && why.contains(&late[2]), "{why}");
    for (model, os) in [("no-such-mac", "-"), ("-", "9.9.9")] {
        let why = refused(&give([model, os]), "bad_model");
        assert!(why.contains("cca browser config models"), "{why}");
        refused(&member.run(&["config", &key(&member, ALICE), "set", model, os], ""), "browser_config_bad");
    }
    refused(&admin.run(&["models", "no-such-mac"], ""), "browser_config_bad");
    assert_eq!(peek(&admin, ALICE)[..3], ["synced", "示例组", "2"]);

    // 成员换自己这台的：只换机型时系统装得上就不变；别的 Mac 不受影响
    let set = cols(&lines(&member.run(&["config", &key(&member, ALICE), "set", &any[0], "-"], ""))[0]);
    assert!(set[0] == "own" && set[1].contains(&any[1]) && set[1].ends_with(&format!("macOS {os}")), "{set:?}");
    assert_eq!((peek(&member, ALICE)[0].as_str(), peek(&admin, ALICE)[0].as_str()), ("differs", "synced"));
    // 管理员这台的浏览器开着时再换一次：开着的窗口用的还是原来那一份，不动它，照旧下次打开时换上
    let chrome = Holder::open(&admin.live(ALICE));
    lines(&give([&any[0], "-"]));
    assert_eq!(peek(&admin, ALICE)[..3], ["pending", "示例组", "3"]);
    drop(chrome);
    let r = prepare(&admin, ALICE);
    assert!(r.code == 0 && r.err.contains("已换上「示例组」定的浏览器配置（第 3 版"), "{r:?}");
    assert_eq!(peek(&admin, ALICE)[..3], ["synced", "示例组", "3"]);
    sync(&member, tid);
    assert_eq!(prepare(&member, ALICE).code, 0);
    let mine = seen(&member, ALICE)["browser"]["config"].clone();
    assert!(mine["state"].str() == "differs" || mine["state"].str() == "synced", "{mine}");
    assert_eq!(record(&member, ALICE)["cfg"]["src"].str(), "own", "说过用自己的：Team 再换也不跟着");
    let again = cols(&lines(&member.run(&["config", &key(&member, ALICE), "set", &any[0], &os], ""))[0]);
    assert_eq!(again[0], "same", "本来就是这样");
    lines(&config(&member, ALICE, "team"));
    assert_eq!(peek(&member, ALICE)[..3], ["synced", "示例组", "3"], "说了跟着才跟着");

    // 还没打开过的：在 Team 给它定的那一份上改；没启用独立浏览器的没有可改的
    let bob = ["team-browser-config", tid, "pick", "claude:bob@example.com", &late[0], "-"];
    let got = lines(&helper(&admin, &bob, ""));
    assert!(got[3] == "2" && got[4].contains(&late[1]), "{got:?}");
    for args in [["target", "-", "-"], ["set", &any[0], "-"]] {
        let k = key(&admin, CAROL);
        let why = refused(&admin.run(&[&["config", &k], &args[..]].concat(), ""), "browser_config_none");
        assert!(why.contains("Google Chrome"), "{why}");
    }
}

/// 系统的版本比先后用的
fn version(v: &str) -> Vec<u32> {
    v.split('.').map(|n| n.parse().expect("版本号")).collect()
}

const OLD: &str = "159.0.8154.108-cca.2";
const NEW: &str = "160.0.8200.10-cca.1";

/// 把一版假的内核装进这台的 `~/.cca/kernels`，成为现在用的；给出 App 的路径
fn install(m: &Mac, version: &str, previous: &str) -> String {
    let root = m.sb.cca.join("kernels/cca-chromium");
    let short = version.split('-').next().expect("版本");
    let app = chromefake::install_cca_chromium_version(&root.join("versions").join(version), short, &harness::tool());
    let current = obj! {
        "v" => 1, "version" => version, "previous_version" => previous, "source" => "r2",
        "bundle_rel_path" => format!("versions/{version}/CCA Chromium.app"),
    };
    fsx::write_mode(root.join("current.json"), json::dumps(&current, &Style::pretty()), 0o600);
    std::fs::canonicalize(app).expect("装好了").to_string_lossy().into_owned()
}

/// `py browser-kernel 参数…` 的第一行
fn kernel(m: &Mac, args: &[&str]) -> Vec<String> {
    cols(&lines(&helper(m, &[&["browser-kernel"], args].concat(), ""))[0])
}

/// 浏览器用它自己的密钥存的登录状态（没拿到 cca 给的）：请上次打开它的那一版来读，钥匙串认的是那个程序，换一版的 macOS 要先问人。那一版不在了才用现在的
fn the_kernel_that_stored_it_reads_it(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! {}, &[]);
    let m = gw.mac(t, "own-key");
    install(&m, OLD, "");
    let (tid, _) = new_team(&m, "示例组", &[BOB]);
    gw.free(&m, &tid, None);
    assert_eq!(prepare(&m, BOB).code, 0);
    let live = m.live(BOB);
    let own = chromefake::chromium_key(&m.sb.home);
    let fell_back = || {
        chromefake::write_jar(&live, &own, &[chromefake::cookie("sessionKey", "sk-1", ".claude.ai", now() + 86400.0)]);
    };
    let read_by = || m.launches().iter().map(|l| l["app"].str().to_string()).collect::<Vec<_>>();
    install(&m, NEW, OLD);
    fell_back();
    let r = prepare(&m, BOB);
    assert!(r.code == 0 && r.err.contains("登录状态接回来了（1 条 Cookie）"), "{r:?}");
    assert!(read_by().len() == 1 && read_by()[0].contains(OLD), "{:?}", read_by());

    let gone = obj! { "kernel_id" => "cca-chromium", "kernel_version" => "158.0.7000.1-cca.1" };
    fsx::write(live.join("cca-kernel-state.json"), json::dumps(&gone, &Style::pretty()));
    fell_back();
    assert!(prepare(&m, BOB).err.contains("登录状态接回来了（1 条 Cookie）"));
    assert!(read_by().len() == 2 && read_by()[1].contains(NEW), "{:?}", read_by());
    assert_eq!(jar_values(&m, &live), [("sessionKey".to_string(), "sk-1".to_string())]);
}

/// 关了自动更新的账号一直用它停着的那一版，别的照常换新的；再打开就跟上
fn an_account_can_stay_on_its_kernel(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! {}, &[]);
    let m = gw.mac(t, "kernels").with_chrome();
    let old = install(&m, OLD, "");
    let (tid, _) = new_team(&m, "示例组", &[ALICE, BOB]);
    gw.free(&m, &tid, None);
    let (alice, bob) = (key(&m, ALICE), key(&m, BOB));
    for who in [ALICE, BOB] {
        assert_eq!(prepare(&m, who).code, 0);
    }
    let shown = |email: &str| seen(&m, email)["browser"]["kernel"].clone();
    assert_eq!(shown(ALICE), obj! { "version" => OLD, "auto" => true, "newer" => Value::Null }, "都跟着自动更新");
    assert_eq!(kernel(&m, &["auto", &alice]), ["on", OLD, OLD]);
    assert_eq!(kernel(&m, &["auto", &alice, "off"]), ["off", OLD, OLD]);
    assert_eq!(kernel(&m, &["held"]), ["Claude", "alice@example.com", OLD]);

    // 装上了新的：停着的还用原来那一版，连它的记录都不动
    let new = install(&m, NEW, OLD);
    assert_eq!((&kernel(&m, &["path", &alice])[1], &kernel(&m, &["path", &bob])[1]), (&old, &new));
    assert_eq!(shown(ALICE), obj! { "version" => OLD, "auto" => false, "newer" => NEW });
    assert_eq!(shown(BOB), obj! { "version" => NEW, "auto" => true, "newer" => Value::Null });
    let opened = |email: &str| {
        assert_eq!(prepare(&m, email).code, 0);
        fsx::read_json(m.live(email).join("cca-kernel-state.json"))["kernel_version"].str().to_string()
    };
    assert_eq!((opened(ALICE), opened(BOB)), (OLD.to_string(), NEW.to_string()));

    // 又跟着更新：下次打开就是新的。还没拿新的打开过就又关了：停在它用惯的那一版
    assert_eq!(kernel(&m, &["auto", &alice, "on"]), ["on", NEW, NEW]);
    assert!(record(&m, ALICE).get("kernel").is_none() && kernel(&m, &["path", &alice])[1] == new);
    assert_eq!(kernel(&m, &["auto", &alice, "off"]), ["off", OLD, NEW]);
    assert_eq!(kernel(&m, &["auto", &alice, "off"]), ["off", OLD, NEW], "已经停着的不动");

    // 停着的那一版没了（有人删了目录）：用现在的打开，从此停在它上
    std::fs::remove_dir_all(m.sb.cca.join("kernels/cca-chromium/versions").join(OLD)).expect("删掉旧版");
    assert_eq!((kernel(&m, &["path", &alice])[1].clone(), opened(ALICE)), (new, NEW.to_string()));
    assert_eq!(record(&m, ALICE)["kernel"]["version"].str(), NEW);
    assert_eq!(shown(ALICE), obj! { "version" => NEW, "auto" => false, "newer" => Value::Null });

    // 用 Google Chrome 的不归 cca 管；不认识的说法
    let why = refused(&helper(&m, &["browser-kernel", "auto", &key(&m, CAROL), "off"], ""), "browser_config_none");
    assert!(why.contains("由 Google 更新"), "{why}");
    assert!(seen(&m, CAROL)["browser"]["kernel"].is_null());
    refused(&helper(&m, &["browser-kernel", "auto", &alice, "maybe"], ""), "browser_usage");
}

/// 后台换了新的内核，开着的窗口还是以前那一版：再要打开时认得出是它，不会拿新的去接
fn an_open_window_keeps_the_kernel_it_was_started_with(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! {}, &[]);
    let m = gw.mac(t, "open");
    let old = install(&m, OLD, "");
    // 命令行像开着的浏览器那样以它的主程序开头
    let mut window = Command::new("/bin/sleep").arg0(format!("{old}/Contents/MacOS/Chromium")).arg("60").spawn().expect("起来");
    let new = install(&m, NEW, OLD);
    let running = |pid: u32, app: &str| kernel(&m, &["running", &pid.to_string(), app])[0].clone();
    let mine = std::process::id();
    let got = (running(window.id(), &new), running(mine, &new), running(window.id(), "/Applications/Google Chrome.app"));
    window.kill().expect("停掉");
    window.wait().expect("收掉");
    assert_eq!(got, (old, new, "/Applications/Google Chrome.app".to_string()), "认不出的、别的浏览器照给的那个");
}
