//! 账号浏览器的自动同步（docs/dev/browser.md「自动同步」）：用完就存到云端、打开以前换上别的设备存的新一份、两台同时用了的以建 Team 的设备为准、
//! 登录状态不因为它丢、网关出什么事都不挡着打开；在云端单独留一份（备份）只有建 Team 的设备做，别的设备只同步；手里的 Team 配置旧了不耽误。真的授权
//! 网关、真的 Team 服务器、两台「Mac」，辅助程序当黑盒跑。怎么判断的随机试在 `cmd/browser/sync.rs` 的单元测试里，命令和打开浏览器的那一路在回归的 10h。

use crate::browser_data::{jar_values, lines, Mac, ALICE, BOB};
use crate::browser_plans::{helper, join, key, new_team, plan, prepare, record, seen, serve, sync, Gateway};
use kit::fleet::{now, Server};
use kit::harness::{Ctx, Module, Need};
use kit::json::{self, Style, Value};
use kit::sandbox::{ran, utime};
use kit::{case, chromefake, fsx, obj};
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MODULE: Module = Module {
    name: "browser_sync",
    src: include_str!("browser_sync.rs"),
    default: true,
    tests: &[
        case!(what_was_used_here_is_there_on_the_other_mac).needs(MAC),
        case!(the_admins_device_wins_when_both_were_in_use).needs(MAC),
        case!(the_later_use_wins_when_they_were_not),
        case!(storing_at_the_same_moment_loses_nothing),
        case!(a_login_is_never_lost_to_it).needs(MAC),
        case!(an_open_browser_is_stored_too).needs(MAC),
        case!(an_open_browser_is_still_one_use),
        case!(a_crashed_browser_is_not_still_open),
        case!(an_intel_mac_syncs_with_google_chrome),
        case!(an_old_team_learns_which_devices_are_the_admins),
        case!(the_admin_list_is_sent_until_every_device_has_it),
        case!(nothing_keeps_the_browser_from_opening).needs(MAC),
        case!(by_hand_and_switched_off).needs(MAC),
        case!(a_browser_that_used_its_own_key).needs(MAC),
        case!(only_the_creators_device_backs_up).needs(MAC),
        case!(an_old_list_does_not_stop_it),
        case!(it_catches_up_with_the_team_by_itself),
        case!(the_creators_mac_follows_another_admin).needs(MAC),
        case!(a_new_key_is_picked_up_by_itself),
        case!(a_new_device_waits_for_its_credentials),
        case!(a_new_mac_starts_from_the_cloud),
        case!(nothing_is_fetched_that_should_not_be),
        case!(a_new_mac_stops_once_when_the_cloud_is_out_of_reach),
        case!(a_codex_login_leaves_nothing_on_chatgpt_com),
        case!(a_changed_cookie_stays_changed),
    ],
};

/// 这几个读 `_gui state` 里账号的 browser（sync、backups）：账号浏览器只在 macOS 上有，Linux 上那里是 null
const MAC: &[Need] = &[Need::MacOs];

/// 设备手里的名单（启用了哪些账号）换过了就不认的网关：4.1.11 以前的都是这样（现在的再认一个星期）
const STRICT: &[&str] = &["--roster-grace", "0"];

/// 一个付费的 Team：管理员的 Mac 和成员的 Mac，都拿到了 bob
struct Pair {
    gw: Gateway,
    admin: Mac,
    member: Mac,
    tid: String,
    _srv: Server,
}

impl Pair {
    fn new(t: &mut Ctx) -> Pair {
        Pair::with(t, &[])
    }

    /// more：网关另外的参数
    fn with(t: &mut Ctx, more: &[&str]) -> Pair {
        let gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro") }, more);
        let (admin, member) = (gw.mac(t, "admin"), gw.mac(t, "member"));
        let team = new_team(&admin, "示例组", &[ALICE, BOB]);
        let srv = serve(t, &admin, &team);
        gw.redeem(&admin, &team.0, "PRO-1");
        join(&admin, &member, &team.0, &[BOB]);
        Pair { gw, admin, member, tid: team.0, _srv: srv }
    }

    /// 网关上这个账号的目录：新的在前
    fn index(&self) -> Vec<Value> {
        let dirs = fsx::read_json(self.vault().join("index.json"));
        dirs["versions"].list().to_vec()
    }

    fn vault(&self) -> PathBuf {
        let root = self.gw.dir.join("data/vault").join(&self.tid);
        std::fs::read_dir(&root).expect("存过").next().expect("有一个账号").expect("目录项").path()
    }

    /// by 这台（管理员的）给账号启用（add）、移出（rm）、换云端的密钥（rotate-key），发布到 Team 的服务器。别的设备还没同步
    fn change(&self, by: &Mac, verb: &str, email: &str) {
        lines(&helper(by, &["team-browser-profile", &self.tid, verb, &format!("claude:{email}")], ""));
    }

    /// 成员也成了管理员，两台都知道了
    fn promote(&self) {
        let member = record_dev(&self.member, &self.tid);
        lines(&helper(&self.admin, &["team-admin", "add", &self.tid, &member], ""));
        lines(&helper(&self.admin, &["team-devices", &self.tid], ""));
        sync(&self.member, &self.tid);
        sync(&self.admin, &self.tid);
    }

    fn team_dir(&self, m: &Mac) -> PathBuf {
        m.sb.cca.join("teams").join(&self.tid)
    }

    /// 这台手里的是第几版配置
    fn seq(&self, m: &Mac) -> i64 {
        fsx::read_json(self.team_dir(m).join("doc.json"))["seq"].i64()
    }

    /// 存、取的时候自己同步过，账号表、路由器还没照新的一版改（bash 的 `team_bg_sync` 看它）
    fn unsettled(&self, m: &Mac) -> bool {
        self.team_dir(m).join("unsettled").exists()
    }

    /// 两台都和云端一样，里面是 tag
    fn both_have(&self, tag: &str) {
        visit(&self.admin, tag);
        assert_eq!(store(&self.admin).0, "saved");
        assert!(open(&self.member).contains("换上了云端的新一份"));
        assert_eq!(holds(&self.member), tag);
    }
}

fn sync_cmd(m: &Mac, what: &str, more: &[&str]) -> String {
    let k = key(m, BOB);
    let args = [&["browser-sync", what, &k], more].concat();
    let r = ran(m.sb.helper(&args).env("CCA_SYNC_PAUSE", "0.1").input("").timeout(Duration::from_secs(60)));
    assert_eq!(r.code, 0, "{r:?}");
    r.out
}

/// 浏览器退出以后在后台存：做成了什么、给人看的
fn store(m: &Mac) -> (String, String) {
    stored(&sync_cmd(m, "store", &["after"]))
}

fn stored(out: &str) -> (String, String) {
    let (code, why) = out.trim_end().split_once('\t').unwrap_or_else(|| panic!("不是「代号\\t说法」：{out}"));
    (code.to_string(), why.to_string())
}

/// 打开以前的那一步：说了什么
fn open(m: &Mac) -> String {
    sync_cmd(m, "open", &[])
}

/// 没赶上存的（每小时补的那一趟做的）里有没有 bob
fn due(m: &Mac) -> bool {
    lines(&helper(m, &["browser-sync", "due"], "")).contains(&format!("claude\t{}", key(m, BOB)))
}

/// 打开以前的那一步没换上：每次都说为什么，说的是用着这台上的
fn left_alone(said: &str, why: &str) {
    let line = said.lines().last().unwrap_or_default();
    assert!(line.starts_with("kept\t") && line.contains(why) && line.contains("先用这台 Mac 上的"), "{why}：{said}");
}

/// 这台上还没登录过它、又没取到云端的：这一次先别打开
fn stopped(said: &str, why: &str) {
    let line = said.lines().last().unwrap_or_default();
    assert!(line.starts_with("stop\t") && line.contains(why) && line.contains("再试一次会重新取"), "{why}：{said}");
}

/// 同上，停过一次了：照样打开，说清楚是没登录的
fn not_yet(said: &str, why: &str) {
    let line = said.lines().last().unwrap_or_default();
    assert!(line.starts_with("kept\t") && line.contains(why) && line.contains("打开是没登录的"), "{why}：{said}");
}

/// 还没在这台上用过、云端取得回来的（`missing`）里有没有这个账号
fn wants(m: &Mac, email: &str) -> bool {
    lines(&helper(m, &["browser-sync", "missing"], "")).contains(&format!("claude\t{}", key(m, email)))
}

/// 后台先从云端取下来的那一趟
fn fetch(m: &Mac) {
    sync_cmd(m, "fetch", &[]);
}

/// 账号目录里浏览器的那几样都没有
fn untouched(m: &Mac) -> bool {
    !m.live(BOB).exists() && !m.acc("claude", BOB).join("browser.json").exists()
}

/// 登录着的 Cookie，内容是 tag
fn login(tag: &str) -> Vec<json::Obj> {
    vec![chromefake::cookie("sessionKey", tag, ".claude.ai", now() + 86400.0)]
}

/// 浏览器里干了点什么：Cookie 换成这几条，它退出时要重写的那几个文件跟着动
fn wrote(m: &Mac, jar: &[json::Obj]) {
    chromefake::write_sqlite_jar(&m.live(BOB), &m.master_key, jar);
    touched(m);
}

fn touched(m: &Mac) {
    let live = m.live(BOB);
    fsx::write(live.join("Local State"), format!("{{\"n\": {}}}", now()));
    fsx::write(live.join("Default/Preferences"), r#"{"profile": {"exit_type": "Normal"}}"#);
}

/// 冷启动、登录成 tag、退出（还没存）
fn visit(m: &Mac, tag: &str) {
    let r = prepare(m, BOB);
    assert!(r.code == 0 && r.out.contains("B_SYNC=1"), "退出以后要存：{r:?}");
    wrote(m, &login(tag));
}

/// 现在登录的是哪一份
fn holds(m: &Mac) -> String {
    let jar = jar_values(m, &m.live(BOB));
    jar.iter().find(|(k, _)| k == "sessionKey").map(|(_, v)| v.clone()).unwrap_or_default()
}

/// App 看到的 `browser.sync`
fn shown(m: &Mac) -> Value {
    seen(m, BOB)["browser"]["sync"].clone()
}

fn note(m: &Mac) -> String {
    shown(m)["note"].get("code").map_or("-".to_string(), |c| c.str().to_string())
}

/// 这台上的备份为什么做的，新的在前
fn autos(m: &Mac) -> Vec<String> {
    seen(m, BOB)["browser"]["backups"].list().iter().map(|b| b["auto"].as_str().unwrap_or("-").to_string()).collect()
}

/// 当作这台是这么多秒以前用的：那几个文件的时间、第一次打开的时间往前挪
fn used_ago(m: &Mac, from: i64, to: i64) {
    let live = m.live(BOB);
    for f in [
        "Local State",
        "Default/Preferences",
        "Default/Bookmarks",
        "Default/Cookies",
        "Default/Cookies-wal",
        "Default/Cookies-journal",
    ] {
        let p = live.join(f);
        if p.exists() {
            utime(&p, now() as i64 - to, true);
        }
    }
    edit(m, |rec| {
        let s = rec.as_obj_mut().and_then(|r| r.get_mut("sync")).and_then(Value::as_obj_mut).expect("记着什么时候打开的");
        s.insert("opened", now() - from as f64);
    });
}

fn edit(m: &Mac, f: impl FnOnce(&mut Value)) {
    let mut rec = record(m, BOB);
    f(&mut rec);
    fsx::write_mode(m.acc("claude", BOB).join("browser.json"), json::dumps(&rec, &Style::pretty()), 0o600);
}

/// 当作上次和云端同步是这么多秒以前的事
fn synced_ago(m: &Mac, secs: f64) {
    edit(m, |rec| {
        let c = rec.as_obj_mut().and_then(|r| r.get_mut("cloud")).and_then(Value::as_obj_mut).expect("同步过");
        c.insert("at", now() - secs);
    });
}

/// 开着的时候存过的那一次打开（`kept`）
fn kept(m: &Mac) -> Option<f64> {
    record(m, BOB)["sync"].get("kept").and_then(Value::as_f64)
}

fn what_was_used_here_is_there_on_the_other_mac(t: &mut Ctx) {
    let p = Pair::new(t);
    assert!(open(&p.admin).is_empty() && shown(&p.admin)["auto"].bool(), "付费的套餐默认开着，云端还没有：什么都不说");
    visit(&p.admin, "one");
    assert!(shown(&p.admin)["pending"].bool(), "用过了，还没存");
    let (code, said) = store(&p.admin);
    assert!(code == "saved" && said.contains("存到云端了"), "{said}");
    assert!(!shown(&p.admin)["pending"].bool() && note(&p.admin) == "-");
    let first = p.index();
    assert!(first.len() == 1 && first[0]["auto"].bool(), "{first:?}");
    assert_eq!(store(&p.admin).0, "same", "没再用过");

    // 开过、什么都没变：不再存一份
    let live = p.admin.live(BOB);
    fsx::write(live.join("Local State"), "{}");
    assert!(shown(&p.admin)["pending"].bool());
    assert_eq!(store(&p.admin).0, "same");
    assert!(p.index() == first && !shown(&p.admin)["pending"].bool());

    // 另一台从没用过它：打开以前换上，硬件配置还是照 Team 定的来
    let said = open(&p.member);
    assert!(said.contains("换上了云端的新一份") && !said.contains("备份"), "{said}");
    assert_eq!(holds(&p.member), "one");
    assert_eq!(prepare(&p.member, BOB).code, 0);
    let seed = |m: &Mac| record(m, BOB)["fingerprint"]["seed"].i64();
    assert_eq!(seed(&p.admin), seed(&p.member), "两台是同一台电脑");
    assert_eq!(store(&p.member).0, "same", "刚换上的不用存回去");

    // 那一台接着用：历史、设置、缓存是每台自己的，换上时不动
    fsx::write(live.join("Default/History"), "admin-history");
    fsx::write(live.join("Default/Preferences"), r#"{"mine": "admin"}"#);
    fsx::write(live.join("Default/Cache/Cache_Data/data_0"), "admin-cache");
    visit(&p.member, "two");
    fsx::write(p.member.live(BOB).join("Default/Local Storage/leveldb/000003.log"), "ls-two");
    fsx::write(p.member.live(BOB).join("Default/Bookmarks"), r#"{"roots": {"tag": "two"}}"#);
    assert_eq!(store(&p.member).0, "saved");
    assert_eq!(p.index().len(), 2, "两台各留一份");
    assert_eq!(store(&p.admin).0, "same", "写了历史、偏好，同步的那几样没变");
    assert!(open(&p.admin).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.admin), "two");
    for (f, want) in [
        ("Default/Local Storage/leveldb/000003.log", "ls-two"),
        ("Default/Bookmarks", r#"{"roots": {"tag": "two"}}"#),
        ("Default/History", "admin-history"),
        ("Default/Cache/Cache_Data/data_0", "admin-cache"),
    ] {
        assert_eq!(fsx::read_text(live.join(f)), want, "{f}");
    }
    assert_eq!(fsx::read_json(live.join("Default/Preferences"))["mine"].str(), "admin");
    assert!(autos(&p.admin).is_empty(), "这台的早就存上去了，换上时不用再备份");
    assert!(open(&p.admin).is_empty(), "换过了");

    // 一台设备一天里自动存的只留最后一份：不挤掉以前的
    visit(&p.admin, "three");
    assert_eq!(store(&p.admin).0, "saved");
    let devs: Vec<String> = p.index().iter().map(|v| v["dev"].str().to_string()).collect();
    assert!(devs.len() == 2 && devs[0] != devs[1], "{devs:?}");
}

fn the_admins_device_wins_when_both_were_in_use(t: &mut Ctx) {
    let p = Pair::new(t);
    p.both_have("base");
    // 同时开着，成员先退出：管理员的后存，照样以它为准
    visit(&p.member, "member-1");
    visit(&p.admin, "admin-1");
    wrote(&p.member, &login("member-1"));
    assert_eq!(store(&p.member).0, "saved");
    assert_eq!(store(&p.admin).0, "saved");
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert_eq!((holds(&p.member).as_str(), autos(&p.member).len()), ("admin-1", 0), "成员那一份存上去过，不用另外备份");

    // 管理员先退出，成员退出得晚：还是管理员的。成员的先在本机留一份再换
    visit(&p.member, "member-2");
    visit(&p.admin, "admin-2");
    assert_eq!(store(&p.admin).0, "saved");
    wrote(&p.member, &login("member-2"));
    let (code, why) = store(&p.member);
    assert!(code == "behind" && why.contains("别的设备"), "{code}：{why}");
    assert_eq!((note(&p.member).as_str(), holds(&p.member).as_str()), ("behind", "member-2"), "没打开以前不动它");
    let said = open(&p.member);
    assert!(said.contains("换上了云端的新一份") && said.contains("存成了备份"), "{said}");
    assert_eq!((holds(&p.member).as_str(), autos(&p.member)), ("admin-2", vec!["pull".to_string()]));
    let id = seen(&p.member, BOB)["browser"]["backups"][0]["id"].str().to_string();
    let kept = p.member.acc("claude", BOB).join("browser-backups").join(id).join("profile");
    assert_eq!(jar_values(&p.member, &kept)[0].1, "member-2", "换下来的找得回来");
    assert_eq!(note(&p.member), "-");

    // 没等退出以后存（没赶上），直接又打开：一样让给管理员的
    visit(&p.member, "member-3");
    visit(&p.admin, "admin-3");
    assert_eq!(store(&p.admin).0, "saved");
    wrote(&p.member, &login("member-3"));
    assert!(open(&p.member).contains("存成了备份"));
    assert_eq!(holds(&p.member), "admin-3");

    // 给了管理员身份的设备和成员一样：只以建 Team 的那台为准（配置里的 owner，4.1.2 起）。管理员的名单照样发，给以前的 cca 看
    let devs = || lines(&helper(&p.admin, &["team-devices", &p.tid], ""));
    let member = record_dev(&p.member, &p.tid);
    lines(&helper(&p.admin, &["team-admin", "add", &p.tid, &member], ""));
    devs();
    sync(&p.member, &p.tid);
    sync(&p.admin, &p.tid);
    let doc = fsx::read_json(p.member.sb.cca.join("teams").join(&p.tid).join("doc.json"));
    assert_eq!(owner(&doc["doc"]), Some(record_dev(&p.admin, &p.tid)), "建 Team 的那台");
    assert!(lead(&doc["doc"]).is_some_and(|l| l.contains(&member)), "以前的 cca 照名单");
    visit(&p.member, "member-4");
    visit(&p.admin, "admin-4");
    assert_eq!(store(&p.admin).0, "saved");
    wrote(&p.member, &login("member-4"));
    assert_eq!(store(&p.member).0, "behind", "给了管理员身份的也让给建 Team 的那台");
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.member), "admin-4");
    assert!(open(&p.admin).is_empty() && holds(&p.admin) == "admin-4");
}

/// 这台设备在 Team 里的编号
fn record_dev(m: &Mac, tid: &str) -> String {
    let doc = fsx::read_json(m.sb.cca.join("teams").join(tid).join("doc.json"));
    doc["doc"]["browser_service"]["seat"]["dev"].str().to_string()
}

fn the_later_use_wins_when_they_were_not(t: &mut Ctx) {
    let p = Pair::new(t);
    p.both_have("base");
    // 同步到那一份是一天前的事；管理员的 Mac 一小时前用过、没存上，成员刚刚用过：成员的为准
    for m in [&p.admin, &p.member] {
        edit(m, |rec| {
            let c = rec.as_obj_mut().and_then(|r| r.get_mut("cloud")).and_then(Value::as_obj_mut).expect("同步过");
            c.insert("at", now() - 86400.0);
        });
    }
    visit(&p.admin, "admin-old");
    used_ago(&p.admin, 3700, 3600);
    visit(&p.member, "member-new");
    assert_eq!(store(&p.member).0, "saved");
    assert_eq!(store(&p.admin).0, "behind", "管理员的设备没在用的时候不占着");
    assert!(open(&p.admin).contains("存成了备份"));
    assert_eq!(holds(&p.admin), "member-new");
    // 反过来：成员的是早先的，管理员的是刚刚的
    visit(&p.member, "member-old");
    visit(&p.admin, "admin-new");
    assert_eq!(store(&p.admin).0, "saved");
    used_ago(&p.member, 0, 0);
    edit(&p.member, |rec| {
        let r = rec.as_obj_mut().expect("记录");
        r.get_mut("cloud").and_then(Value::as_obj_mut).expect("同步过").insert("at", now() - 86400.0);
    });
    used_ago(&p.member, 3700, 3600);
    assert_eq!(store(&p.member).0, "behind");
}

fn storing_at_the_same_moment_loses_nothing(t: &mut Ctx) {
    let p = Pair::new(t);
    p.both_have("base");
    for round in 0..4 {
        let tags = (format!("admin-{round}"), format!("member-{round}"));
        visit(&p.admin, &tags.0);
        visit(&p.member, &tags.1);
        wrote(&p.admin, &login(&tags.0));
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| store(&p.admin).0);
            let b = s.spawn(|| store(&p.member).0);
            (a.join().expect("管理员的"), b.join().expect("成员的"))
        });
        assert!(a == "saved" && (b == "saved" || b == "behind"), "第 {round} 轮：{a} {b}");
        open(&p.member);
        open(&p.admin);
        assert_eq!((holds(&p.admin), holds(&p.member)), (tags.0.clone(), tags.0), "两台都是管理员的那一份");
    }
}

fn a_login_is_never_lost_to_it(t: &mut Ctx) {
    let mut p = Pair::new(t);
    let out = vec![chromefake::cookie("lang", "zh", ".claude.ai", now() + 86400.0)];
    // 管理员那台没登录、先存了一份；成员这台早先登录过，后来才第一次存：登录着的为准，管理员那台也跟着登录了
    visit(&p.member, "base");
    used_ago(&p.member, 3700, 3600);
    prepare(&p.admin, BOB);
    wrote(&p.admin, &out);
    assert_eq!(store(&p.admin).0, "saved", "云端还没有：没登录的也存");
    assert_eq!(store(&p.member).0, "saved");
    assert!(open(&p.admin).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.admin), "base");

    // 新的一台（重装过的也是）第一次打开时正好连不上网关，没登录、用了一会儿就退出：不拿它压住云端登录着的，再打开就换上
    fsx::remove_tree(&p.member.live(BOB));
    std::fs::remove_file(p.member.acc("claude", BOB).join("browser.json")).expect("记录");
    p.member.in_front(50, 502);
    stopped(&open(&p.member), "没问到云端有没有它的备份");
    not_yet(&open(&p.member), "没问到云端有没有它的备份");
    p.member.in_front(0, 502);
    prepare(&p.member, BOB);
    wrote(&p.member, &out);
    let before = p.index();
    assert_eq!(store(&p.member).0, "behind");
    assert!(p.index() == before && open(&p.member).contains("换上了云端的新一份"), "刚才没问到的不再等那五分钟");
    assert_eq!(holds(&p.member), "base");

    // 在这个浏览器里退出了登录：不拿它换掉云端登录着的
    prepare(&p.member, BOB);
    wrote(&p.member, &out);
    let before = p.index();
    let (code, why) = store(&p.member);
    assert!(code == "logged_out" && why.contains("退出了登录"), "{code}：{why}");
    assert!(p.index() == before && note(&p.member) == "logged_out");
    // 别的设备登录着的新一份照样换上
    visit(&p.admin, "fresh");
    assert_eq!(store(&p.admin).0, "saved");
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.member), "fresh");

    // 有人自己点着把没登录的存了上去：登录着的那台不换，下次存上去又是登录着的
    prepare(&p.admin, BOB);
    wrote(&p.admin, &out);
    lines(&p.admin.run(&["push", &key(&p.admin, BOB)], ""));
    let said = open(&p.member);
    assert!(said.contains("没有登录状态") && holds(&p.member) == "fresh", "{said}");
    assert!(open(&p.member).is_empty(), "说过了");
    assert_eq!(store(&p.member).0, "saved");
    assert!(open(&p.admin).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.admin), "fresh");
}

/// 一个命令行里带着资料目录的进程（扮演开着这份资料的浏览器）
struct Running(std::process::Child);

impl Running {
    fn new(m: &Mac) -> Running {
        let live = m.live(BOB);
        let child = std::process::Command::new("/bin/sh").args(["-c", "sleep 60; :"]).arg(&live).spawn().expect("起 sh");
        let _ = std::fs::remove_file(live.join("SingletonLock"));
        std::os::unix::fs::symlink(format!("{}-{}", hostname(), child.id()), live.join("SingletonLock")).expect("SingletonLock");
        Running(child)
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: buf 够长，最后一个字节留着是 0
    unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len() - 1) };
    let end = buf.iter().position(|b| *b == 0).unwrap_or(0);
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

fn an_open_browser_is_stored_too(t: &mut Ctx) {
    let p = Pair::new(t);
    p.both_have("base");
    visit(&p.member, "open-1");
    let running = Running::new(&p.member);
    assert_eq!(store(&p.member).0, "saved", "窗口关了、程序还开着的也是用完了");
    // 别的设备存了新的一份：开着的时候换不了，也不盖掉它；说清楚要退出
    visit(&p.admin, "admin-1");
    assert_eq!(store(&p.admin).0, "saved");
    wrote(&p.member, &login("open-2"));
    let (code, why) = store(&p.member);
    assert!(code == "newer" && why.contains("退出"), "{code}：{why}");
    assert_eq!(note(&p.member), "newer");
    wrote(&p.member, &login("open-3"));
    assert_eq!(note(&p.member), "newer", "还开着就一直这样说");
    drop(running);
    assert_eq!(note(&p.member), "-", "退出了：接着就会再看一遍");
    assert_eq!(store(&p.member).0, "behind", "同时开着的，以管理员的为准");
}

fn an_open_browser_is_still_one_use(t: &mut Ctx) {
    let p = Pair::new(t);
    p.both_have("base");
    // 同步到那一份是一天前的事。成员三个小时以前打开、一直开着：每小时存一次
    for m in [&p.admin, &p.member] {
        synced_ago(m, 86400.0);
    }
    visit(&p.member, "member-1");
    used_ago(&p.member, 3 * 3600, 0);
    let running = Running::new(&p.member);
    // 先自己点着同步一次（「全部同步」），后面是每小时自动存的
    assert_eq!(stored(&sync_cmd(&p.member, "store", &["now"])).0, "saved");
    // 开着的时候只动了站点存储，看时间的那几个文件都没动：开着就是在用，下一趟照样存上去
    let ls = p.member.live(BOB).join("Default/Local Storage/leveldb");
    std::fs::create_dir_all(&ls).expect("建 Local Storage");
    fsx::write(ls.join("000003.log"), "member-2");
    assert_eq!(store(&p.member).0, "saved", "开着的时候动了的照样存");
    // 管理员一个半小时以前用过（成员一直开着），现在才存上去：是同时用的。成员开着时存的两份是同一次打开，比最新的那一份
    visit(&p.admin, "admin-1");
    used_ago(&p.admin, 2 * 3600, 3600 + 1800);
    assert_eq!(store(&p.admin).0, "saved", "管理员的为准");
    // 成员接着用、退出：中间存过两次，还是三个小时以前那一次打开，和管理员的同时，不盖掉它
    wrote(&p.member, &login("member-3"));
    drop(running);
    let (code, why) = store(&p.member);
    assert_eq!(code, "behind", "{why}");
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.member), "admin-1");
}

/// 开着的时候存过以后浏览器崩溃了、Mac 死机了：那一次打开就完了。过几个小时再打开是新的一次，和别的设备这中间用的那一段不算同时；
/// 从备份恢复了的也一样
fn a_crashed_browser_is_not_still_open(t: &mut Ctx) {
    let p = Pair::new(t);
    p.both_have("base");
    for m in [&p.admin, &p.member] {
        synced_ago(m, 86400.0);
    }
    // 成员十个小时以前打开，开着的时候每小时存一次。九个小时以前存过以后 Mac 死机了：那以后什么都没动，退出以后的那一趟也没有
    visit(&p.member, "member-1");
    used_ago(&p.member, 10 * 3600, 10 * 3600);
    let running = Running::new(&p.member);
    assert_eq!(store(&p.member).0, "saved");
    assert!(kept(&p.member).is_some(), "开着的时候存的");
    synced_ago(&p.member, 9.0 * 3600.0);
    drop(running);
    // 现在重新打开、用了一会儿。管理员五个小时以前用过、四个小时以前退出（成员那时候没开着），现在才存上去
    visit(&p.member, "member-2");
    visit(&p.admin, "admin-1");
    used_ago(&p.admin, 5 * 3600, 4 * 3600);
    assert_eq!(store(&p.admin).0, "saved");
    // 成员是后来用的：它的为准
    let (code, why) = store(&p.member);
    assert_eq!(code, "saved", "{why}");
    assert!(open(&p.admin).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.admin), "member-2");

    // 开着的时候又存过一次，然后浏览器崩溃了：退出以后的那一趟没有要存的，那一次打开也到此为止
    visit(&p.member, "member-3");
    let running = Running::new(&p.member);
    assert_eq!(store(&p.member).0, "saved");
    assert!(kept(&p.member).is_some());
    drop(running);
    assert_eq!(store(&p.member).0, "same");
    assert_eq!(kept(&p.member), None, "崩溃了的那一次不再接着算");

    // 开着存过以后 Mac 死机了，回来以后从备份恢复：换上的是这台定的新内容，也不再是那一次打开
    let k = key(&p.member, BOB);
    lines(&p.member.run(&["backup", &k], ""));
    visit(&p.member, "member-4");
    let running = Running::new(&p.member);
    assert_eq!(store(&p.member).0, "saved");
    drop(running);
    assert!(kept(&p.member).is_some());
    lines(&p.member.run(&["restore", &k, "latest"], ""));
    assert_eq!(kept(&p.member), None, "恢复以后是新的一次");
}

fn an_intel_mac_syncs_with_google_chrome(t: &mut Ctx) {
    // Intel 的 Mac 上没有独立浏览器，给了名额的账号也用 Google Chrome：Cookie 是它存的，后台起一个无界面的它来读，一样同步
    let mut p = Pair::new(t);
    p.member.intel();
    let r = prepare(&p.member, BOB);
    assert!(r.code == 0 && r.out.contains("B_SYNC=1"), "退出以后要存：{r:?}");
    let live = p.member.live(BOB);
    chromefake::write_jar(&live, &p.member.legacy_key, &login("intel-1"));
    let before = p.member.launches().len();
    let (code, why) = store(&p.member);
    assert_eq!(code, "saved", "{why}");
    let read = p.member.launches();
    assert!(read[before..].iter().any(|l| l["argv"].list().iter().any(|a| a.str() == "--headless=new")), "{read:?}");
    assert!(open(&p.admin).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.admin), "intel-1");
}

fn an_old_team_learns_which_devices_are_the_admins(t: &mut Ctx) {
    let p = Pair::new(t);
    let file = p.admin.sb.cca.join("teams").join(&p.tid).join("admin.json");
    let member = record_dev(&p.member, &p.tid);
    let sent = lead(&fsx::read_json(&file)["config"]).expect("发布时写上了名单");
    assert!(sent.len() == 1 && sent[0] != member, "建 Team 的那一台：{sent:?}");
    assert_eq!(owner(&fsx::read_json(&file)["config"]).as_ref(), Some(&sent[0]), "也写上了建 Team 的那台");
    as_before(&file, &["lead", "owner"], "4.1.0");
    // 成员的设备上什么都不做；管理员的设备升级以后，后台那一趟补发一次，成员同步以后认得出
    for m in [&p.member, &p.admin] {
        let r = helper(m, &["team-activate", "lead"], "");
        assert!(r.code == 0 && r.out.is_empty(), "{r:?}");
    }
    assert_eq!(lead(&fsx::read_json(&file)["config"]).as_ref(), Some(&sent), "补发了");
    sync(&p.member, &p.tid);
    let doc = fsx::read_json(p.member.sb.cca.join("teams").join(&p.tid).join("doc.json"));
    assert_eq!(lead(&doc["doc"]).as_ref(), Some(&sent));
    assert_eq!(owner(&doc["doc"]).as_ref(), Some(&sent[0]));
    // 4.1.1 发的：有名单，没有建 Team 的那台。一样补发一次
    as_before(&file, &["owner"], "4.1.1");
    let r = helper(&p.admin, &["team-activate", "lead"], "");
    assert!(r.code == 0 && r.out.is_empty(), "{r:?}");
    assert_eq!(owner(&fsx::read_json(&file)["config"]).as_ref(), Some(&sent[0]), "补发了");
    sync(&p.member, &p.tid);
    let doc = fsx::read_json(p.member.sb.cca.join("teams").join(&p.tid).join("doc.json"));
    assert_eq!(owner(&doc["doc"]).as_ref(), Some(&sent[0]));
    // 发过了的不再发
    let when = || std::fs::metadata(&file).and_then(|m| m.modified()).expect("admin.json 的时间");
    let before = when();
    assert_eq!(helper(&p.admin, &["team-activate", "lead"], "").code, 0);
    assert_eq!(when(), before, "没再发");
}

/// 配置里管理员的设备的名单
fn lead(config: &Value) -> Option<Vec<String>> {
    let l = config["browser_service"].get("lead").and_then(Value::as_list)?;
    Some(l.iter().map(|d| d.str().to_string()).collect())
}

/// 配置里建 Team 的那台（4.1.2 起）
fn owner(config: &Value) -> Option<String> {
    config["browser_service"].get("owner").and_then(Value::as_str).map(String::from)
}

/// 以前的 cca 发的配置：4.1.0 的里面还没有管理员的设备的名单（`lead`），4.1.1 的还没有建 Team 的那台（`owner`），各台拿到的那一份也没有
fn as_before(file: &Path, keys: &[&str], sha: &str) {
    let mut a = fsx::read_json(file);
    let o = a.as_obj_mut().expect("admin.json");
    let bs = o.get_mut("config").and_then(Value::as_obj_mut).and_then(|c| c.get_mut("browser_service"));
    let bs = bs.and_then(Value::as_obj_mut).expect("浏览器服务");
    for k in keys {
        bs.remove(k);
    }
    let devs = o.get_mut("devices").and_then(Value::as_obj_mut).expect("设备");
    for id in devs.keys().map(String::from).collect::<Vec<_>>() {
        devs.get_mut(&id).and_then(Value::as_obj_mut).expect("一台设备").insert("sha", sha);
    }
    fsx::write_mode(file, json::dumps(&a, &Style::pretty()), 0o600);
}

/// 名单发到了每台设备才算发过：服务器没收、没说存上了没有、别的修改顺带发布时没发到的，下一趟再发。这台上另一个 Team 出了错不耽误它
fn the_admin_list_is_sent_until_every_device_has_it(t: &mut Ctx) {
    let mut p = Pair::new(t);
    let teams = p.admin.sb.cca.join("teams");
    let file = teams.join(&p.tid).join("admin.json");
    let sent = lead(&fsx::read_json(&file)["config"]).expect("发布时写上了名单");
    as_before(&file, &["lead", "owner"], "4.1.0");
    let due = || lead(&fsx::read_json(&file)["config"]).is_none() || owner(&fsx::read_json(&file)["config"]).is_none();
    // 服务器没收（503）、回的不是它的回答（200，但没说存上了哪几台）
    for code in [503, 200] {
        p.admin.in_front_of(1, code, "/v1/team_put");
        let r = helper(&p.admin, &["team-activate", "lead"], "");
        assert!(r.code == 0 && r.out.is_empty(), "{r:?}");
        assert_eq!(p.admin.misdirected(), "0", "{code}：发过");
        assert!(due(), "{code}：没发到，还算没发过");
    }
    // 别的修改顺带发布（这里是换一个账号的浏览器密钥）时没发到的也一样
    p.admin.in_front_of(5, 503, "/v1/team_put");
    let r = helper(&p.admin, &["team-browser-profile", p.tid.as_str(), "rotate-key", BOB], "");
    assert!(r.code != 0 && p.admin.misdirected() != "5", "{r:?}");
    assert!(due(), "换密钥时没发到");
    p.admin.in_front(0, 503);
    // 只发给了一台（改它能用哪些账号）：别的设备还没拿到
    let member = record_dev(&p.member, &p.tid);
    let r = helper(&p.admin, &["team-grant", p.tid.as_str(), member.as_str(), "all"], "");
    assert_eq!(r.code, 0, "{r:?}");
    assert_ne!(fsx::read_json(&file)["devices"][member.as_str()]["sha"].str(), "4.1.0", "成员的那一份存上了");
    assert!(due(), "只发给了一台");
    // 这台上排在前面的另一个 Team 锁不上：不耽误这一个
    let other = "0".repeat(32);
    let copy = teams.join(&other);
    let cp = std::process::Command::new("cp").arg("-R").arg(teams.join(&p.tid)).arg(&copy).status().expect("cp");
    assert!(cp.success());
    let mut tj = fsx::read_json(copy.join("team.json"));
    tj.as_obj_mut().expect("team.json").insert("id", other.as_str());
    fsx::write_mode(copy.join("team.json"), json::dumps(&tj, &Style::pretty()), 0o600);
    let _ = std::fs::remove_file(copy.join("lock"));
    std::fs::create_dir(copy.join("lock")).expect("锁的位置换成一个目录");
    let index = teams.join("index.json");
    let mut order = fsx::read_json(&index);
    let both = Value::List(vec![Value::from(other.as_str()), Value::from(p.tid.as_str())]);
    order.as_obj_mut().expect("index.json").insert("order", both);
    fsx::write_mode(&index, json::dumps(&order, &Style::pretty()), 0o600);
    let r = helper(&p.admin, &["team-activate", "lead"], "");
    assert!(r.code == 0 && r.out.is_empty(), "{r:?}");
    assert!(lead(&fsx::read_json(copy.join("admin.json"))["config"]).is_none(), "那个 Team 没动");
    assert_eq!(lead(&fsx::read_json(&file)["config"]).as_ref(), Some(&sent), "这一趟发到了");
    sync(&p.member, &p.tid);
    let doc = fsx::read_json(p.member.sb.cca.join("teams").join(&p.tid).join("doc.json"));
    assert_eq!(lead(&doc["doc"]), Some(sent));
}

fn nothing_keeps_the_browser_from_opening(t: &mut Ctx) {
    let mut p = Pair::new(t);
    p.both_have("base");
    visit(&p.admin, "new");
    assert_eq!(store(&p.admin).0, "saved");
    // 网关那边坏了：照样打开，过一会儿再问；存不上的记着，以后补
    p.member.in_front(50, 502);
    left_alone(&open(&p.member), "没问到云端有没有新的一份（");
    assert_eq!(holds(&p.member), "base");
    let asked = p.member.misdirected();
    assert!(asked.parse::<i64>().is_ok_and(|n| n < 50), "问过一次：{asked}");
    left_alone(&open(&p.member), "刚才没问到");
    assert_eq!(p.member.misdirected(), asked, "五分钟里不再问，不用每次打开都等");
    sync_cmd(&p.member, "open", &["hand"]);
    assert_ne!(p.member.misdirected(), asked, "自己点的照样问");
    visit(&p.member, "offline");
    let (code, why) = store(&p.member);
    assert!(code == "browser_cloud" && note(&p.member) == "browser_cloud", "{code}：{why}");
    assert!(due(&p.member));
    p.member.in_front(0, 502);
    assert_eq!(store(&p.member).0, "saved", "成员是后来用的");
    assert!(!due(&p.member));

    // 云端最新的那一份坏了、解不开：说一句，用这台的；同一份不再下载一遍，还是每次都说。别的设备存了新的就接着换
    let head = p.index()[0]["version"].str().to_string();
    let file = ccab(&p.vault(), &head);
    fsx::write(&file, "not a backup");
    left_alone(&open(&p.admin), "云端有新的一份，没换上（");
    assert_eq!(holds(&p.admin), "new");
    p.admin.in_front_of(50, 502, "/get");
    left_alone(&open(&p.admin), "没换上（云端加密备份 不是");
    assert_eq!(p.admin.misdirected(), "50", "记着它打不开");
    p.admin.in_front(0, 502);
    visit(&p.member, "good");
    assert_eq!(store(&p.member).0, "saved");
    assert!(open(&p.admin).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.admin), "good");
}

fn ccab(dir: &Path, version: &str) -> PathBuf {
    let all = std::fs::read_dir(dir).expect("有").map(|e| e.expect("目录项").path());
    all.into_iter().find(|f| f.to_string_lossy().contains(version) && f.extension().is_some_and(|x| x == "ccab")).expect("那一份")
}

fn by_hand_and_switched_off(t: &mut Ctx) {
    let p = Pair::new(t);
    p.both_have("base");
    let auto = |m: &Mac, to: &[&str]| sync_cmd(m, "auto", to).trim_end().to_string();
    assert_eq!((auto(&p.admin, &[]).as_str(), auto(&p.admin, &["off"]).as_str()), ("on", "off"));
    assert!(!shown(&p.admin)["auto"].bool());
    // 关了的：用完不存，打开也不换；自己点的照样存（在云端单独留一份是建 Team 的设备的事：only_the_creators_device_backs_up）
    let r = prepare(&p.admin, BOB);
    assert!(r.code == 0 && !r.out.contains("B_SYNC"), "{r:?}");
    wrote(&p.admin, &login("alone"));
    assert_eq!(store(&p.admin).0, "off");
    visit(&p.member, "member-1");
    assert_eq!(store(&p.member).0, "saved");
    assert!(open(&p.admin).is_empty() && holds(&p.admin) == "alone");
    let rows = |m: &Mac, what: &[&str]| lines(&helper(m, &[&["browser-sync"], what].concat(), ""));
    let bob = key(&p.member, BOB);
    assert_eq!(sync_cmd(&p.admin, "store", &["hand"]).split('\t').next(), Some("off"), "一键备份也不碰它的云端");
    let (code, why) = stored(&sync_cmd(&p.admin, "store", &["now"]));
    assert!(code == "off" && why.contains("关了自动同步"), "一键同步也是：{code}：{why}");
    assert!(rows(&p.member, &["able"]) == [format!("claude\t{bob}")] && rows(&p.member, &["used"]) == [format!("claude\t{bob}")]);
    assert_eq!(rows(&p.admin, &["able"]).len(), 2, "alice 没用过，也能开关");
    let only = format!("claude:{}", key(&p.admin, ALICE));
    assert_eq!(rows(&p.admin, &["able", &only, "codex:x"]), [only.replacen(':', "\t", 1)], "只看写了的这几个");
    assert!(rows(&p.admin, &["used", &only]).is_empty());
    lines(&p.admin.run(&["push", &key(&p.admin, BOB)], ""));
    assert!(!p.index()[0]["auto"].bool(), "自己存的那一份不算自动的：以后自动存的不替换它");
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.member), "alone");
    assert_eq!(auto(&p.admin, &["on"]), "on");

    // 自己取回以前的一份：这台从此以它为准，用完存上去，别的设备跟着
    let old = p.index().into_iter().find(|v| v["auto"].bool()).expect("成员自动存的那一份")["version"].str().to_string();
    lines(&p.admin.run(&["pull", &key(&p.admin, BOB), &old], ""));
    assert_eq!(holds(&p.admin), "member-1");
    assert!(shown(&p.admin)["pending"].bool());
    assert_eq!(store(&p.admin).0, "saved");
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.member), "member-1");

    // 没有云端备份的账号：什么都不做，开关也没有
    let k = key(&p.admin, ALICE);
    let one = |what: &[&str]| lines(&helper(&p.admin, &[&["browser-sync"], what].concat(), "")).join("\n");
    assert_eq!(one(&["auto", &k]), "on", "alice 也启用了");
    let said = one(&["store", &k, "now"]);
    assert!(said.starts_with("unused\t") && said.contains("还没用过"), "没用过的不说「已经是最新的」：{said}");
    // 给了名额、还没用独立浏览器打开过的：登录状态还是 Google Chrome 存的。后台不去起它来读，说清楚打开一次就好，也不一遍遍试
    let alice = p.admin.live(ALICE);
    fsx::write(alice.join("Default/Cookies"), "Google Chrome 存的");
    fsx::write(alice.join("Local State"), "{}");
    let due = || rows(&p.admin, &["due"]);
    assert_eq!(due(), [format!("claude\t{k}")]);
    let said = one(&["store", &k, "after"]);
    assert!(said.starts_with("no_chrome\t") && said.contains("用独立浏览器打开一次"), "{said}");
    assert!(seen(&p.admin, ALICE)["browser"]["sync"]["note"]["code"].str() == "no_chrome" && due().is_empty());
    assert_eq!(prepare(&p.admin, ALICE).code, 0, "打开一次：照旧搬、搬不了的说清楚");
    let carol = key(&p.admin, "carol@example.com");
    assert_eq!((one(&["auto", &carol]).as_str(), one(&["open", &carol]).as_str()), ("none", ""));
    assert_eq!(one(&["store", &carol]), "off\t没有云端备份");
    assert!(seen(&p.admin, "carol@example.com")["browser"]["sync"].is_null());
    let list = one(&["list"]);
    for want in ["Claude", "macOS", "自动同步开着", "没有装 Google Chrome", "这台 Mac 上没有备份"] {
        assert!(list.contains(want), "{want}：{list}");
    }
}

/// 浏览器没拿到 cca 给的密钥、用它自己的存了的（4.1.13 及以前常常这样）：后台不悄悄起它来读，说清楚再打开一次就好，也不一遍遍试；自己点的当场请它
/// 读出来存上去；再打开一次就换过来，以后照常自动存
fn a_browser_that_used_its_own_key(t: &mut Ctx) {
    let p = Pair::new(t);
    p.both_have("base");
    let own = chromefake::chromium_key(&p.admin.sb.home);
    assert_eq!(prepare(&p.admin, BOB).code, 0);
    chromefake::write_jar(&p.admin.live(BOB), &own, &login("own-1"));
    touched(&p.admin);
    let (code, why) = store(&p.admin);
    assert!(code == "browser_empty" && why.contains("再打开一次就换过来"), "{code}：{why}");
    assert!(p.admin.launches().is_empty() && !due(&p.admin), "{:?}", p.admin.launches());
    assert_eq!(note(&p.admin), "browser_empty");

    assert_eq!(stored(&sync_cmd(&p.admin, "store", &["now"])).0, "saved");
    assert_eq!((p.admin.launches().len(), note(&p.admin).as_str()), (1, "-"));
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.member), "own-1");

    let r = prepare(&p.admin, BOB);
    assert!(r.code == 0 && r.err.contains("登录状态接回来了（1 条 Cookie）"), "{r:?}");
    assert_eq!(holds(&p.admin), "own-1");
    wrote(&p.admin, &login("two"));
    assert_eq!((store(&p.admin).0.as_str(), p.admin.launches().len()), ("saved", 2), "换过来了，不用再请它读");
}

/// 备份和同步分开（4.1.2 起，维护者 2026-12-21 定的）：在云端单独留一份（「存到云端」「全部备份」）只有建 Team 的设备做，成员、给了管理员身份的
/// 设备只同步（「全部同步」存的是自动的那一份）；本机的备份、从云端恢复每台都有
fn only_the_creators_device_backs_up(t: &mut Ctx) {
    let p = Pair::new(t);
    p.both_have("base");
    let bob = key(&p.member, BOB);
    let rows = |m: &Mac, what: &str| lines(&helper(m, &["browser-sync", what], ""));
    let owns = |m: &Mac| seen(m, BOB)["browser"]["owner"].bool();
    assert!(owns(&p.admin) && !owns(&p.member), "App 看到的：成员的设备上 bob 不由这台备份");
    assert!(rows(&p.member, "owned").is_empty(), "Team 给的：由建 Team 的设备备份");
    assert_eq!(rows(&p.member, "used"), [format!("claude\t{bob}")]);
    assert_eq!(rows(&p.admin, "owned"), [format!("claude\t{}", key(&p.admin, BOB))]);

    // 成员的：「全部备份」不往云端存，自己点的存到云端不让存；「全部同步」存的是自动的那一份
    visit(&p.member, "member-1");
    let n = p.index().len();
    assert_eq!(stored(&sync_cmd(&p.member, "store", &["hand"])).0, "member");
    let r = p.member.run(&["push", &bob], "");
    assert!(r.code != 0 && r.out.starts_with("team_owner\t"), "{r:?}");
    assert_eq!(p.index().len(), n, "云端没多出一份");
    assert_eq!(stored(&sync_cmd(&p.member, "store", &["now"])).0, "saved");
    assert!(p.index().len() == n + 1 && p.index()[0]["auto"].bool(), "自动的那一份");
    assert!(open(&p.admin).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.admin), "member-1");

    // 给了管理员身份的也一样
    let member = record_dev(&p.member, &p.tid);
    lines(&helper(&p.admin, &["team-admin", "add", &p.tid, &member], ""));
    lines(&helper(&p.admin, &["team-devices", &p.tid], ""));
    sync(&p.member, &p.tid);
    assert!(!owns(&p.member) && rows(&p.member, "owned").is_empty());
    visit(&p.member, "member-2");
    assert_eq!(stored(&sync_cmd(&p.member, "store", &["hand"])).0, "member");

    // 建 Team 的：单独留一份，以后自动存的不替换它
    visit(&p.admin, "admin-1");
    assert_eq!(stored(&sync_cmd(&p.admin, "store", &["hand"])).0, "saved");
    assert!(!p.index()[0]["auto"].bool(), "单独留着的");
}

/// 别的管理员刚启用、移出了哪个账号，没和 Team 同步过的设备手里的名单就是旧的：网关照自己记着的看，不因为它旧就不收（4.1.12 起。以前要等这台同步过，
/// 存不上的还要再等一天才试）
fn an_old_list_does_not_stop_it(t: &mut Ctx) {
    let p = Pair::new(t);
    p.both_have("base");
    let had = p.seq(&p.member);
    p.change(&p.admin, "rm", ALICE);
    visit(&p.member, "member-1");
    assert_eq!(store(&p.member).0, "saved");
    visit(&p.admin, "admin-1");
    assert_eq!(store(&p.admin).0, "saved");
    p.change(&p.admin, "add", ALICE);
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert_eq!((holds(&p.member).as_str(), p.seq(&p.member), p.unsettled(&p.member)), ("admin-1", had, false), "不用为它同步");

    // 这台的账号刚被移出去：它还不知道，照网关记着的，存不上新的。名额的事，Team 的配置没变以前不一遍遍试
    p.change(&p.admin, "rm", BOB);
    visit(&p.member, "member-2");
    let (code, why) = store(&p.member);
    assert!(code == "browser_quota" && why.contains("还没有给这个账号启用"), "{code}：{why}");
    assert!(!due(&p.member));
    // 又启用了：同步到新的一版，补的那一趟就再存，不等一天
    p.change(&p.admin, "add", BOB);
    assert!(!due(&p.member), "还没同步");
    sync(&p.member, &p.tid);
    assert!(due(&p.member));
    assert_eq!(store(&p.member).0, "saved");
    // 移出去了，以前存的还取得回来
    p.change(&p.admin, "rm", BOB);
    lines(&p.member.run(&["pull", &key(&p.member, BOB), "latest"], ""));
    assert_eq!(holds(&p.member), "member-2");
}

/// 还不认旧名单的网关（线上的更新以前、手里的旧了一个多星期）：自己和 Team 同步一次再送，不用谁去运行什么
fn it_catches_up_with_the_team_by_itself(t: &mut Ctx) {
    let mut p = Pair::with(t, STRICT);
    p.both_have("base");
    let mut had = p.seq(&p.member);
    let mut newer = |p: &Pair| {
        let seq = p.seq(&p.member);
        std::mem::replace(&mut had, seq) < seq
    };
    // 存、打开以前换上、自己点着取回
    p.change(&p.admin, "rm", ALICE);
    visit(&p.member, "member-1");
    assert!(!newer(&p) && !p.unsettled(&p.member));
    assert_eq!(store(&p.member).0, "saved");
    assert!(newer(&p) && p.unsettled(&p.member), "同步过了；账号表、路由器留给后台的那一趟照它改");
    visit(&p.admin, "admin-1");
    assert_eq!(store(&p.admin).0, "saved");
    p.change(&p.admin, "add", ALICE);
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert!(newer(&p) && holds(&p.member) == "admin-1");
    p.change(&p.admin, "rm", ALICE);
    lines(&p.member.run(&["pull", &key(&p.member, BOB), "latest"], ""));
    assert!(newer(&p));

    // Team 的服务器连不上，同步不了：说清楚，等会儿再试（不当成名额不够，等一天）
    visit(&p.admin, "admin-2");
    assert_eq!(store(&p.admin).0, "saved");
    p.change(&p.admin, "add", ALICE);
    p.member.in_front_of(50, 502, "/v1/team_get");
    left_alone(&open(&p.member), "没换上（要先和「示例组」同步，没同步成");
    visit(&p.member, "member-2");
    let (code, why) = store(&p.member);
    assert!(code == "browser_cloud" && why.contains("没同步成"), "{code}：{why}");
    assert!(due(&p.member) && !newer(&p));
    p.member.in_front(0, 502);
    assert_eq!(store(&p.member).0, "saved");
    assert!(newer(&p) && !due(&p.member));

    // 网关那边换了，没发到 Team 的服务器（管理员那台发布时断了）：同步也没有新的，一样等会儿再试
    p.admin.in_front_of(5, 503, "/v1/team_put");
    let r = helper(&p.admin, &["team-browser-profile", &p.tid, "rm", &format!("claude:{ALICE}")], "");
    assert!(r.code != 0 && p.admin.misdirected() != "5", "{r:?}");
    p.admin.in_front(0, 503);
    visit(&p.member, "member-3");
    let (code, why) = store(&p.member);
    assert!(code == "browser_cloud" && why.contains("还没发到这台设备"), "{code}：{why}");
    assert!(due(&p.member) && !newer(&p));
    lines(&helper(&p.admin, &["team-browser-profile", &p.tid, "sync"], ""));
    assert_eq!(store(&p.member).0, "saved");

    // 这台的账号被移出去了、这台被移出 Team 了：说的是这个，以后也不再试
    p.change(&p.admin, "rm", BOB);
    visit(&p.member, "member-4");
    let (code, why) = store(&p.member);
    assert!(code == "browser_quota" && why.contains("还没有给"), "{code}：{why}");
    assert!(!due(&p.member));
    p.change(&p.admin, "add", BOB);
    sync(&p.member, &p.tid);
    let member = record_dev(&p.member, &p.tid);
    lines(&helper(&p.admin, &["team-revoke", "apply", &p.tid, &member], ""));
    p.change(&p.admin, "add", ALICE);
    let (code, why) = stored(&sync_cmd(&p.member, "store", &["now"]));
    assert!(code == "browser_cloud" && why.contains("被「示例组」的管理员移除了"), "{code}：{why}");
    assert_eq!(store(&p.member), ("off".to_string(), "没有云端备份".to_string()));
}

/// 别的管理员改了名单：建 Team 的那台同步以后照新的来，不拿自己记着的旧的（`admin.json`）盖掉它。它自己改的照旧马上算数
fn the_creators_mac_follows_another_admin(t: &mut Ctx) {
    let p = Pair::with(t, STRICT);
    p.both_have("base");
    p.promote();
    let alice = || seen(&p.admin, ALICE)["browser"]["cloud"].as_str().unwrap_or("-").to_string();
    assert_eq!(alice(), "save");
    p.change(&p.member, "rm", ALICE);
    assert_eq!(alice(), "save", "还没同步");
    visit(&p.admin, "admin-1");
    assert_eq!(store(&p.admin).0, "saved", "存的时候自己同步");
    assert_eq!(alice(), "-", "照另一位管理员改的");
    p.change(&p.member, "add", ALICE);
    lines(&p.admin.run(&["push", &key(&p.admin, BOB)], ""));
    assert_eq!(alice(), "save");
    p.change(&p.member, "rm", ALICE);
    sync(&p.admin, &p.tid);
    assert_eq!(alice(), "-");
    p.change(&p.admin, "add", ALICE);
    assert_eq!(alice(), "save", "自己改的");
}

/// 给账号换了云端的密钥，没同步过的设备取下来解不开：自己和 Team 同步，换上新的密钥再解。真打不开的（用旧密钥存的）每次都说，不一遍遍下载
fn a_new_key_is_picked_up_by_itself(t: &mut Ctx) {
    let mut p = Pair::new(t);
    p.both_have("base");
    p.change(&p.admin, "rotate-key", BOB);
    visit(&p.admin, "key-2");
    assert_eq!(store(&p.admin).0, "saved");
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert!(holds(&p.member) == "key-2" && p.unsettled(&p.member));

    // 同步不了：没换上，下次打开再试
    p.change(&p.admin, "rotate-key", BOB);
    visit(&p.admin, "key-3");
    assert_eq!(store(&p.admin).0, "saved");
    p.member.in_front_of(50, 502, "/v1/team_get");
    left_alone(&open(&p.member), "没同步成");
    p.member.in_front(0, 502);
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.member), "key-3");

    // 又换了，成员还没同步就用旧的密钥存了一份：管理员那台打不开，说清楚为什么；用新的存了就换得上
    p.change(&p.admin, "rotate-key", BOB);
    visit(&p.member, "old-key");
    assert_eq!(store(&p.member).0, "saved");
    left_alone(&open(&p.admin), "没换上（管理员给这个账号换过云端的密钥");
    p.admin.in_front_of(50, 502, "/get");
    left_alone(&open(&p.admin), "没换上（管理员给这个账号换过云端的密钥");
    assert_eq!((p.admin.misdirected().as_str(), holds(&p.admin).as_str()), ("50", "key-3"), "不再下载一遍");
    p.admin.in_front(0, 502);
    sync(&p.member, &p.tid);
    visit(&p.member, "new-key");
    assert_eq!(store(&p.member).0, "saved");
    assert!(open(&p.admin).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.admin), "new-key");
}

/// 刚加入的设备还没有凭证（管理员的设备对一遍设备时才发）：说清楚要谁做什么。发了以后不用在这台上同步，用到的时候自己去取
fn a_new_device_waits_for_its_credentials(t: &mut Ctx) {
    let p = Pair::new(t);
    visit(&p.admin, "base");
    assert_eq!(store(&p.admin).0, "saved");
    let third = p.gw.mac(t, "third");
    let invite = lines(&helper(&p.admin, &["team-invite", &p.tid, "third-mac", "--accounts", &format!("claude:{BOB}")], ""));
    lines(&helper(&third, &["team-join", "--name", "third-mac"], &format!("{}\n", invite[0])));
    let said = open(&third);
    stopped(&said, "凭证还没发下来");
    assert!(said.contains("cca team devices"), "{said}");
    not_yet(&open(&third), "凭证还没发下来");
    lines(&helper(&p.admin, &["team-devices", &p.tid], ""));
    assert!(sync_cmd(&third, "open", &["hand"]).contains("换上了云端的新一份"));
    assert!(holds(&third) == "base" && p.unsettled(&third));
}

/// 还没在这台 Mac 上登录过的账号，一开始就用云端的（4.1.17 起）：后台先取下来，打开时已经是登录着的；还没取下来就要登录、打开的当场取
fn a_new_mac_starts_from_the_cloud(t: &mut Ctx) {
    let mut p = Pair::new(t);
    p.member.sb.set_env("CCA_BROWSER_ARCH", "arm64");
    // 云端还没有备份：什么都不留下，打开、登录照旧从头来
    assert!(wants(&p.member, BOB) && !wants(&p.admin, "carol@example.com"), "没有云端备份的不算");
    fetch(&p.member);
    assert!(untouched(&p.member) && open(&p.member).is_empty() && sync_cmd(&p.member, "open", &["login"]).is_empty());
    assert!(untouched(&p.member), "问过了也不留下什么");

    // 有了：后台取下来。硬件配置照 Team 定的来，内容是这台的密钥存的；刚换上的不用存回去、不再问要不要取
    visit(&p.admin, "one");
    fsx::write(p.admin.live(BOB).join("Default/Bookmarks"), r#"{"roots": {"tag": "one"}}"#);
    assert_eq!(store(&p.admin).0, "saved");
    fetch(&p.member);
    assert_eq!(holds(&p.member), "one");
    assert_eq!(fsx::read_text(p.member.live(BOB).join("Default/Bookmarks")), r#"{"roots": {"tag": "one"}}"#);
    assert!(!wants(&p.member, BOB) && open(&p.member).is_empty() && store(&p.member).0 == "same");
    assert_eq!(prepare(&p.member, BOB).code, 0);
    let seed = |m: &Mac| record(m, BOB)["fingerprint"]["seed"].i64();
    assert_eq!(seed(&p.admin), seed(&p.member), "两台是同一台电脑");

    // 用过了的不归它管：别的设备存了新的，留到打开以前换
    visit(&p.admin, "two");
    assert_eq!(store(&p.admin).0, "saved");
    fetch(&p.member);
    assert!(sync_cmd(&p.member, "open", &["login"]).is_empty() && holds(&p.member) == "one", "登录过的，打开登录页以前也不管");
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert_eq!(holds(&p.member), "two");

    // 资料没了（重装过、删掉了账号的目录又回来）：云端的那一份是这台自己存的也一样取
    visit(&p.member, "three");
    assert_eq!(store(&p.member).0, "saved");
    fsx::remove_tree(&p.member.live(BOB));
    assert!(wants(&p.member, BOB));
    fetch(&p.member);
    assert_eq!(holds(&p.member), "three");

    // 还没取下来就要登录：打开登录页以前当场取。在这台上打开过、没登录就退出了的也算没登录过
    let out = vec![chromefake::cookie("lang", "zh", ".claude.ai", now() + 86400.0)];
    fsx::remove_tree(&p.member.live(BOB));
    std::fs::remove_file(p.member.acc("claude", BOB).join("browser.json")).expect("记录");
    prepare(&p.member, BOB);
    wrote(&p.member, &out);
    assert!(!wants(&p.member, BOB), "用过了：后台不动它");
    let said = sync_cmd(&p.member, "open", &["login"]);
    assert!(said.contains("换上了云端的新一份"), "{said}");
    assert_eq!(holds(&p.member), "three");
}

/// 后台先取下来的那一趟不该动的：关了自动同步的、正在打开的、浏览器开着的、已经有内容的；放不进去的不每小时下载一遍；Intel 的 Mac 上不起浏览器；
/// 套餐到期了的，以前存的照样取得下来
fn nothing_is_fetched_that_should_not_be(t: &mut Ctx) {
    let mut p = Pair::new(t);
    p.member.sb.set_env("CCA_BROWSER_ARCH", "arm64");
    visit(&p.admin, "one");
    assert_eq!(store(&p.admin).0, "saved");
    let acc = p.member.acc("claude", BOB);
    let clear = |m: &Mac| {
        for f in ["chrome", "browser.json"] {
            let f = m.acc("claude", BOB).join(f);
            if f.is_dir() {
                fsx::remove_tree(&f);
            } else {
                let _ = std::fs::remove_file(&f);
            }
        }
    };

    // 关了自动同步：不取，打开时也不停
    assert_eq!(sync_cmd(&p.member, "auto", &["off"]).trim_end(), "off");
    assert!(!wants(&p.member, BOB));
    fetch(&p.member);
    assert!(!p.member.live(BOB).exists() && open(&p.member).is_empty());
    clear(&p.member);

    // 正在打开它（拿着启动锁）：不动它，取好的留给打开的那一边，它不用再下载一遍；云端又有了新的一份的，留下的不算数
    std::fs::create_dir_all(&acc).expect("账号目录");
    let lock = std::fs::File::create(acc.join("browser-launch.lock")).expect("启动锁");
    lock.try_lock().expect("锁上");
    let left = acc.join("browser-backups/.cloud");
    fetch(&p.member);
    assert!(!p.member.live(BOB).join("Default").exists(), "没换上");
    assert_eq!(fsx::mode(&left), 0o600, "留着");
    p.member.in_front_of(50, 502, "/get");
    assert!(open(&p.member).contains("换上了云端的新一份"), "拿着锁打开的那一边");
    assert!(p.member.misdirected() == "50" && holds(&p.member) == "one" && !left.exists(), "没有再下载，用过就删");
    p.member.in_front(0, 502);
    clear(&p.member);
    fetch(&p.member);
    visit(&p.admin, "two");
    assert!(left.exists() && store(&p.admin).0 == "saved");
    assert!(open(&p.member).contains("换上了云端的新一份") && holds(&p.member) == "two" && !left.exists());
    drop(lock);
    clear(&p.member);

    // 打开以前正好后台在取：等它取完
    let turn = std::fs::File::create(acc.join("browser-sync.lock")).expect("轮到谁");
    turn.try_lock().expect("锁上");
    let said = std::thread::scope(|s| {
        let waiting = s.spawn(|| open(&p.member));
        std::thread::sleep(Duration::from_millis(1500));
        turn.unlock().expect("取完了");
        waiting.join().expect("打开的那一边")
    });
    assert!(said.contains("后台正在从云端取") && said.contains("换上了云端的新一份"), "{said}");
    clear(&p.member);

    // 放不进去的（这里是读不出钥匙串里 cca 的那把密钥）：后台一天里不再为它下载，打开时照样再试
    let (master, aside) = (p.member.sb.cca.join("secrets/cca-browser-safe-storage"), p.member.sb.home.join("master-key"));
    std::fs::rename(&master, &aside).expect("拿走密钥");
    std::fs::create_dir_all(master.join("in-the-way")).expect("占着它的位置");
    fetch(&p.member);
    assert!(!p.member.live(BOB).join("Default").exists() && wants(&p.member, BOB));
    p.member.in_front_of(50, 502, "/get");
    fetch(&p.member);
    assert_eq!(p.member.misdirected(), "50", "记着它放不进去");
    p.member.in_front(0, 502);
    stopped(&open(&p.member), "云端有它的备份，没换上（");
    fsx::remove_tree(&master);
    std::fs::rename(&aside, &master).expect("放回去");
    assert!(open(&p.member).contains("换上了云端的新一份"));
    assert!(
        record(&p.member, BOB).get("sync").is_none_or(|s| s.get("tried").is_none() && s.get("held").is_none()),
        "换上了就不记着"
    );
    clear(&p.member);

    p.member.sb.set_env("CCA_BROWSER_ARCH", "x86_64");
    assert!(!wants(&p.member, BOB), "Intel 的 Mac 上要请 Google Chrome 写：打开的时候再取");
    p.member.sb.set_env("CCA_BROWSER_ARCH", "arm64");

    // 套餐到期了：存不了新的，以前存的后台照样取下来
    p.gw.travel_both(&p.admin, &p.tid, 31 * 86400);
    fetch(&p.member);
    assert_eq!(holds(&p.member), "two");
}

/// 没登录过、又取不到云端的：先停一次，说清楚为什么；再来一次照样打开，不一遍遍等。一天里只停这一次
fn a_new_mac_stops_once_when_the_cloud_is_out_of_reach(t: &mut Ctx) {
    let mut p = Pair::new(t);
    let login_page = |m: &Mac| sync_cmd(m, "open", &["login"]);
    let held = |m: &Mac| record(m, BOB).path(&["sync", "held"]).as_f64();
    // 问到了、云端没有备份的不停
    p.member.in_front(50, 502);
    stopped(&open(&p.member), "没问到云端有没有它的备份");
    p.member.in_front(0, 502);
    assert!(held(&p.member).is_some() && open(&p.member).is_empty() && held(&p.member).is_none(), "从头登录就行，也不记着停过");

    visit(&p.admin, "one");
    assert_eq!(store(&p.admin).0, "saved");
    p.member.in_front(50, 502);
    fetch(&p.member);
    assert!(
        p.member.misdirected() != "50" && !p.member.live(BOB).exists() && held(&p.member).is_none(),
        "后台没取成：不说，也不算停过"
    );
    // 正登录着、等不得的：不停，照样说清楚为什么；不算停过，下次打开还是先停
    let forget = |m: &Mac| {
        edit(m, |rec| {
            rec.as_obj_mut().expect("记录").remove("sync");
        })
    };
    not_yet(&sync_cmd(&p.member, "open", &["anyway"]), "没问到云端有没有它的备份");
    assert!(held(&p.member).is_none());
    forget(&p.member);
    // 登录以前停一次；再登录一次照样往下走，登录命令接着打开它的时候不再等一遍
    stopped(&login_page(&p.member), "没问到云端有没有它的备份");
    not_yet(&login_page(&p.member), "没问到云端有没有它的备份");
    let asked = p.member.misdirected();
    not_yet(&open(&p.member), "刚才没取到云端的那一份");
    not_yet(&login_page(&p.member), "刚才没取到云端的那一份");
    assert_eq!(p.member.misdirected(), asked, "一分钟里不再问");
    not_yet(&sync_cmd(&p.member, "open", &["hand"]), "没问到云端有没有它的备份");
    assert_ne!(p.member.misdirected(), asked, "自己点的照样问");
    // 过了一天的再停一次
    edit(&p.member, |rec| {
        let s = rec.as_obj_mut().and_then(|r| r.get_mut("sync")).and_then(Value::as_obj_mut).expect("记着停过");
        s.insert("held", now() - 86400.0 - 1.0);
        s.remove("wait");
    });
    stopped(&open(&p.member), "没问到云端有没有它的备份");

    // 问到了、没取下来的一样
    p.member.in_front(0, 502);
    forget(&p.member);
    p.member.in_front_of(50, 502, "/get");
    stopped(&open(&p.member), "云端有它的备份，没换上（");
    not_yet(&open(&p.member), "云端有它的备份，没换上（");
    // 网好了：换上，以前的都不记着
    p.member.in_front(0, 502);
    not_yet(&login_page(&p.member), "刚才没取到云端的那一份");
    edit(&p.member, |rec| {
        rec.as_obj_mut().and_then(|r| r.get_mut("sync")).and_then(Value::as_obj_mut).expect("记着").remove("wait");
    });
    assert!(login_page(&p.member).contains("换上了云端的新一份"));
    assert!(holds(&p.member) == "one" && held(&p.member).is_none() && open(&p.member).is_empty());
}

/// `cca codex login` 在 auth.openai.com 上就登录完了，浏览器里没有 chatgpt.com 的登录状态：Codex 登录着、浏览器里有那个网站的 Cookie 的算登录过，
/// 没取到云端的照样打开，不说「还没登录过」
fn a_codex_login_leaves_nothing_on_chatgpt_com(t: &mut Ctx) {
    let gw = Gateway::start(t, &obj! { "PRO-1" => plan("pro") }, &[]);
    let mut m = gw.mac(t, "mac");
    let team = lines(&helper(&m, &["team-new", "示例组", "--device", "mac", "--accounts", &format!("codex:{BOB}")], ""));
    let team = (team[0].clone(), team[1].clone());
    let _srv = serve(t, &m, &team);
    gw.redeem(&m, &team.0, "PRO-1");
    m.in_front(500, 502);
    let acc = m.acc("codex", BOB);
    let open = |sites: &[&str]| {
        let jar: Vec<json::Obj> = sites.iter().map(|s| chromefake::cookie("id", "1", s, now() + 86400.0)).collect();
        fsx::remove_tree(&acc.join("chrome"));
        chromefake::write_sqlite_jar(&acc.join("chrome"), &m.master_key, &jar);
        let _ = std::fs::remove_file(acc.join("browser.json"));
        let r = ran(m.sb.helper(["browser-sync", "open", &m.bob]).env("CCA_TOOL", "codex").timeout(Duration::from_secs(60)));
        assert_eq!(r.code, 0, "{r:?}");
        r.out
    };
    stopped(&open(&["auth.openai.com"]), "没问到云端有没有它的备份");
    let claims = json::dumps(&obj! { "email" => BOB }, &Style::compact());
    let token = format!("e30.{}.sig", kit::crypto::b64url_nopad(claims.as_bytes()));
    std::fs::create_dir_all(acc.join("codex")).expect("Codex 的目录");
    fsx::write_json(acc.join("codex/auth.json"), &obj! { "tokens" => obj! { "id_token" => token } });
    left_alone(&open(&["auth.openai.com"]), "没问到云端有没有新的一份");
    stopped(&open(&[".chatgpt.com"]), "没问到云端有没有它的备份");
}

/// 云端的那一份（`.ccab`，格式照 docs/dev/browser.md「导出和导入」另写的一份）：解开、改一改，照原来的头重新封好
fn reseal(p: &Pair, version: &str, edit: impl FnOnce(&mut Value)) {
    use kit::crypto::{b64_decode, hmac_sha256, unhex};
    let file = ccab(&p.vault(), version);
    let bytes = fsx::read(&file);
    let hlen = u32::from_be_bytes(bytes[5..9].try_into().expect("头的长度")) as usize;
    let (top, body) = bytes.split_at(9 + hlen);
    let head = json::parse(std::str::from_utf8(&top[9..]).expect("头")).expect("头是 JSON");
    let doc = fsx::read_json(p.team_dir(&p.member).join("doc.json"));
    let secret = unhex(doc["doc"]["browser_keys"]["claude"][BOB]["key"].str()).expect("它的密钥");
    let key = hmac_sha256(&secret, &b64_decode(head["salt"].str()).expect("盐"));
    let key = ring::aead::LessSafeKey::new(ring::aead::UnboundKey::new(&ring::aead::AES_256_GCM, &key).expect("256 位"));
    let nonce: [u8; 12] = b64_decode(head["nonce"].str()).expect("nonce").try_into().expect("12 个字节");
    let nonce = || ring::aead::Nonce::assume_unique_for_key(nonce);
    let mut body = body.to_vec();
    let plain = key.open_in_place(nonce(), ring::aead::Aad::from(top), &mut body).expect("解得开");
    let plain = miniz_oxide::inflate::decompress_to_vec_zlib(plain).expect("zlib");
    let mut doc = json::parse(std::str::from_utf8(&plain).expect("明文")).expect("明文是 JSON");
    edit(&mut doc);
    let mut body = miniz_oxide::deflate::compress_to_vec_zlib(doc.compact().as_bytes(), 6);
    key.seal_in_place_append_tag(nonce(), ring::aead::Aad::from(top), &mut body).expect("封得上");
    fsx::write(&file, [top, &body].concat());
}

/// 离线写进去的 Cookie，网站后来改了的要留得住（4.1.0–4.1.16 写错了一栏，浏览器当成另一条：库里留着旧的、新的两行，下次打开又变回旧的，存到云端的
/// 也有两份，别的设备「写进去 63 条，读回 60 条」换不上）
fn a_changed_cookie_stays_changed(t: &mut Ctx) {
    let p = Pair::new(t);
    p.both_have("base");
    // 以前写坏了的库：存上去的是改过的那一条，不是两条
    let jar = |tag: &str| {
        let kept = chromefake::cookie("theme", "dark", ".claude.ai", now() + 86400.0);
        [login(tag), vec![kept]].concat()
    };
    let doubled = |m: &Mac, old: &str, new: &str| {
        chromefake::write_doubled_jar(&m.live(BOB), &m.master_key, &jar(old), &login(new));
        touched(m);
    };
    let has = |m: &Mac, tag: &str| {
        let want = [("sessionKey", tag), ("theme", "dark")].map(|(k, v)| (k.to_string(), v.to_string()));
        assert_eq!(jar_values(m, &m.live(BOB)), want);
    };
    assert_eq!(prepare(&p.admin, BOB).code, 0);
    doubled(&p.admin, "stale", "fresh");
    assert_eq!(jar_values(&p.admin, &p.admin.live(BOB)).len(), 3, "旧的、新的都在库里");
    let (code, said) = store(&p.admin);
    assert!(code == "saved" && said.contains("2 条 Cookie"), "{said}");
    assert!(open(&p.member).contains("换上了云端的新一份"));
    has(&p.member, "fresh");

    // 这台自己的库：下次打开以前改对，只留改过的那一条
    assert_eq!(prepare(&p.admin, BOB).code, 0);
    has(&p.admin, "fresh");

    // 以前的 cca 存到云端的那一份里有两条：照样换得上，用后写的
    visit(&p.admin, "newer");
    assert_eq!(store(&p.admin).0, "saved");
    let head = p.index()[0]["version"].str().to_string();
    reseal(&p, &head, |doc| {
        let Some(Value::List(all)) = doc.as_obj_mut().and_then(|d| d.get_mut("cookies")) else { panic!("没有 cookies") };
        let mut old = all[0].clone();
        old.as_obj_mut().expect("一条 Cookie").insert("value", "stale");
        all.insert(0, old);
    });
    let said = open(&p.member);
    assert!(said.contains("换上了云端的新一份"), "{said}");
    assert_eq!((holds(&p.member).as_str(), jar_values(&p.member, &p.member.live(BOB)).len()), ("newer", 1));
}
