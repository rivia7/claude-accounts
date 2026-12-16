//! 账号浏览器的资料（`cca-core browser-data …`，docs/dev/browser.md）：本机的备份和恢复、换一台 Mac 的导出和导入、`_gui state`
//! 里的 `browser`。辅助程序当黑盒跑，HOME 是临时的；导出、导入要的 Chrome 是假的（kit::chromefake，经 `CCA_CHROME_APP` 找到），
//! 每个沙箱的「钥匙串」里有自己的一把密钥：两个沙箱就是两台 Mac，一台写的 Cookie 另一台解不开（和真的一样）。

use kit::chromefake::{self, cookie};
use kit::harness::{self, Ctx, Module};
use kit::json::{self, Obj, Style, Value};
use kit::sandbox::{ident, ran, Ran, Sandbox};
use kit::{case, fsx, obj};
use std::os::fd::OwnedFd;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MODULE: Module = Module {
    name: "browser_data",
    src: include_str!("browser_data.rs"),
    default: true,
    tests: &[
        case!(backup_then_restore_brings_back_the_same_profile),
        case!(keeps_the_newest_five_but_never_the_one_being_restored),
        case!(nothing_happens_while_the_accounts_chrome_is_open),
        case!(nothing_to_back_up_restore_or_export_and_api_accounts),
        case!(an_interrupted_swap_is_put_back),
        case!(export_then_import_on_another_mac),
        case!(the_file_the_passphrase_and_the_account_are_checked),
        case!(import_stops_when_chrome_does_not_keep_the_cookies),
        case!(a_cookie_chrome_refuses_is_counted_not_fatal),
        case!(gui_state_shows_the_profile_without_writing),
        case!(codex_and_agy_accounts_have_their_own),
    ],
};

const ALICE: &str = "alice@example.com";
const API: &str = "直连";
const PASS: &str = "correct horse battery";

/// 一台「Mac」：临时的 HOME 和 ~/.cca（三种工具的账号表），装好的假 Chrome，钥匙串里的密钥
struct Mac {
    sb: Sandbox,
    key: Vec<u8>,
    /// 这台上 bob 的账号表的键（两台的别名不一样）
    bob: String,
}

impl Mac {
    fn new(t: &mut Ctx, name: &str, bob_alias: &str) -> Mac {
        let mut sb = Sandbox::new(t, &format!("cca-browser-{name}-"));
        std::fs::create_dir(&sb.cca).expect("建 ~/.cca");
        let bob = format!("{bob_alias}(bob@example.com)");
        let api = obj! { "id" => "zhilian1", "base_url" => "https://api.example.com" };
        let table = obj! { ALICE => "US-A", bob.as_str() => "US-B", API => api };
        fsx::write(sb.cca.join("accounts.json"), json::dumps(&table, &Style::pretty()));
        fsx::write(sb.cca.join("codex.json"), json::dumps(&obj! { ALICE => "US-A", bob.as_str() => "US-B" }, &Style::pretty()));
        fsx::write(sb.cca.join("agy.json"), json::dumps(&obj! { ALICE => "US-A" }, &Style::pretty()));
        fsx::write(sb.cca.join("config.json"), "{}");
        let app = chromefake::install(&sb.home.join("Apps"), &harness::tool());
        sb.set_env("PATH", "/usr/bin:/bin").set_env("LANG", "en_US.UTF-8").set_env("CCA_CHROME_APP", &app);
        let key = chromefake::keychain_key(&sb.home);
        Mac { sb, key, bob }
    }

    /// 账号目录（tool：claude、codex、agy）
    fn acc(&self, tool: &str, email: &str) -> PathBuf {
        let root = if tool == "claude" { self.sb.cca.clone() } else { self.sb.cca.join(tool) };
        root.join("accounts").join(ident(email))
    }

    fn live(&self, email: &str) -> PathBuf {
        self.acc("claude", email).join("chrome")
    }

    fn backups(&self, email: &str) -> PathBuf {
        self.acc("claude", email).join("browser-backups")
    }

    /// 跑 `cca-core browser-data 参数…`（Claude 的账号），stdin 是 input（口令）
    fn run(&self, args: &[&str], input: &str) -> Ran {
        self.run_tool("claude", args, input)
    }

    fn run_tool(&self, tool: &str, args: &[&str], input: &str) -> Ran {
        ran(self.sb.helper(["browser-data"].iter().chain(args)).env("CCA_TOOL", tool).input(input).timeout(Duration::from_secs(90)))
    }

    /// 这台的 fake-chrome.log：每次起来一行
    fn launches(&self) -> Vec<Value> {
        let p = self.sb.home.join("fake-chrome.log");
        fsx::try_read_text(&p).unwrap_or_default().lines().map(|l| json::parse(l).expect("fake-chrome.log 的一行")).collect()
    }
}

/// 资料目录里放一份像样的：Cookie（tag 是内容）、偏好（上次没正常退出、登录了 Chrome）、书签、Local Storage、缓存、
/// 正在用的标记（别的机器上的，早就不算数了），一个指到外面的链接
fn fill(live: &Path, tag: &str) {
    fsx::write(live.join("Local State"), format!("{{\"tag\": \"{tag}\"}}"));
    fsx::write(
        live.join("Default/Preferences"),
        r#"{"profile": {"exit_type": "Crashed", "exited_cleanly": false}, "signin": {"allowed": true}}"#,
    );
    fsx::write(live.join("Default/Cookies"), format!("cookies-{tag}"));
    fsx::write(live.join("Default/Bookmarks"), format!("{{\"roots\": {{\"tag\": \"{tag}\"}}}}"));
    fsx::write(live.join("Default/Local Storage/leveldb/000003.log"), format!("ls-{tag}"));
    fsx::write(live.join("Default/Local Storage/leveldb/LOCK"), "");
    fsx::write(live.join("Default/Cache/Cache_Data/data_0"), vec![7u8; 4096]);
    fsx::write(live.join("Default/Code Cache/js/index"), "x");
    fsx::write(live.join("GrShaderCache/data_1"), "x");
    fsx::write(live.join("BrowserMetrics-spare.pma"), "x");
    let _ = std::fs::remove_file(live.join("SingletonLock"));
    std::os::unix::fs::symlink("some-other-mac.local-4242", live.join("SingletonLock")).expect("SingletonLock");
    let _ = std::fs::remove_file(live.join("Default/outside"));
    std::os::unix::fs::symlink("/etc", live.join("Default/outside")).expect("链接");
}

/// 备份里该有的文件（缓存、标记、指标、链接都不带）
const KEPT: &[&str] = &[
    "Default/Bookmarks",
    "Default/Cookies",
    "Default/Local Storage/leveldb/000003.log",
    "Default/Local Storage/leveldb/LOCK",
    "Default/Preferences",
    "Local State",
];

/// 目录下的普通文件（相对路径，排好序；不跟着链接走）
fn files(dir: &Path) -> Vec<String> {
    fn walk(root: &Path, dir: &Path, out: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap_or_else(|e| panic!("读 {}：{e}", dir.display())) {
            let p = e.expect("目录项").path();
            let m = std::fs::symlink_metadata(&p).expect("看文件");
            if m.is_dir() {
                walk(root, &p, out);
            } else if m.is_file() {
                out.push(p.strip_prefix(root).expect("在里面").to_string_lossy().into_owned());
            }
        }
    }
    let mut out = Vec::new();
    walk(dir, dir, &mut out);
    out.sort();
    out
}

/// 备份目录里的东西：编号（照时间排好）和别的（中转的 .work-*、换下来的 .old-*）
fn listing(dir: &Path) -> (Vec<String>, Vec<String>) {
    let mut names: Vec<String> = match std::fs::read_dir(dir) {
        Ok(rd) => rd.map(|e| e.expect("目录项").file_name().to_string_lossy().into_owned()).collect(),
        Err(_) => Vec::new(),
    };
    names.sort();
    names.into_iter().partition(|n| stamp_like(n))
}

fn stamp_like(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() >= 15
        && b[8] == b'-'
        && b[..15].iter().enumerate().all(|(i, c)| i == 8 || c.is_ascii_digit())
        && (b.len() == 15 || (b[15] == b'-' && b.len() > 16 && b[16..].iter().all(u8::is_ascii_digit)))
}

fn lines(r: &Ran) -> Vec<String> {
    assert_eq!(r.code, 0, "{r:?}");
    r.out.lines().map(String::from).collect()
}

/// 没做成：退出码 1，stdout 是一行「原因码\t原因」；给出原因
fn refused(r: &Ran, code: &str) -> String {
    assert_eq!(r.code, 1, "{r:?}");
    let (c, msg) = r.out.trim_end().split_once('\t').unwrap_or_else(|| panic!("stdout 不是「原因码\\t原因」：{r:?}"));
    assert_eq!(c, code, "{r:?}");
    assert!(!r.out.trim_end().contains('\n'), "只有一行：{r:?}");
    msg.to_string()
}

fn now() -> f64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).expect("时间").as_secs_f64()
}

/// 这台机器的主机名（全名：Chrome 写进 SingletonLock 的那个）
fn hostname() -> String {
    let mut buf = [0u8; 256];
    // SAFETY: buf 够长，最后一个字节留着是 0
    unsafe { libc::gethostname(buf.as_mut_ptr().cast(), buf.len() - 1) };
    let end = buf.iter().position(|b| *b == 0).unwrap_or(0);
    String::from_utf8_lossy(&buf[..end]).into_owned()
}

fn short_host() -> String {
    let h = hostname();
    let s = h.split('.').next().unwrap_or("").trim().to_string();
    if s.is_empty() {
        "cca".into()
    } else {
        s.chars().take(48).collect()
    }
}

/// 一个命令行里带着资料目录的进程（扮演开着这份资料的 Chrome），用完结束它
struct Holder(std::process::Child);

impl Holder {
    fn new(live: &Path) -> Holder {
        Holder(std::process::Command::new("/bin/sh").args(["-c", "sleep 60; :"]).arg(live).spawn().expect("起 sh"))
    }
}

impl Drop for Holder {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn lock_to(live: &Path, pid: u32) {
    let _ = std::fs::remove_file(live.join("SingletonLock"));
    std::os::unix::fs::symlink(format!("{}-{pid}", hostname()), live.join("SingletonLock")).expect("SingletonLock");
}

fn backup_meta(dir: &Path, id: &str) -> Value {
    fsx::read_json(dir.join(id).join("backup.json"))
}

fn backup_then_restore_brings_back_the_same_profile(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    let live = m.live(ALICE);
    fill(&live, "one");
    let r = m.run(&["backup", ALICE], "");
    let got = lines(&r);
    assert_eq!(got.len(), 4, "{r:?}");
    let id1 = got[0].clone();
    assert!(stamp_like(&id1), "编号是时间：{id1}");
    assert!(got[1].ends_with(" B") || got[1].ends_with(" KB"), "大小：{}", got[1]);
    assert_eq!((got[2].as_str(), got[3].as_str()), ("6", "0"), "6 个文件（缓存、标记、指标、链接不算），没清掉旧的");
    let dir = m.backups(ALICE);
    assert_eq!(files(&dir.join(&id1).join("profile")), KEPT, "备份里只有登录状态、偏好、书签、Local Storage");
    let meta = backup_meta(&dir, &id1);
    assert_eq!((meta["v"].i64(), meta["id"].str(), meta["files"].i64(), meta["auto"].is_null()), (1, id1.as_str(), 6, true));
    assert!(meta["at"].f64() > now() - 60.0 && meta["size"].i64() > 0);
    assert_eq!((fsx::mode(&dir), fsx::mode(dir.join(&id1).join("backup.json"))), (0o700, 0o600), "只给自己读写");
    let rec = fsx::read_json(m.acc("claude", ALICE).join("browser.json"));
    let rid = rec["id"].str().to_string();
    assert!(rid.len() == 16 && rid.bytes().all(|b| b.is_ascii_hexdigit()), "资料的编号：{rec}");
    assert_eq!((rec["device"].str(), rec["from"].is_null(), meta["profile"].str()), (short_host().as_str(), true, rid.as_str()));
    assert_eq!(fsx::mode(m.acc("claude", ALICE).join("browser.json")), 0o600);

    // 资料变了：Cookie 换了、多了一个文件、书签没了
    fsx::write(live.join("Default/Cookies"), "cookies-two");
    fsx::write(live.join("Default/new-file"), "new");
    std::fs::remove_file(live.join("Default/Bookmarks")).expect("删书签");
    let pick = lines(&m.run(&["pick", ALICE], ""));
    assert_eq!((pick[0].as_str(), pick[3].as_str()), (id1.as_str(), "手动备份"), "{pick:?}");
    let back = lines(&m.run(&["restore", ALICE, "latest"], ""));
    assert_eq!(back.len(), 3, "{back:?}");
    let auto = back[2].clone();
    assert!(back[0] == id1 && stamp_like(&auto) && auto != id1, "恢复了哪份、先自动备份的编号：{back:?}");
    assert_eq!(fsx::read_text(live.join("Default/Cookies")), "cookies-one", "换回那时候的登录状态");
    assert!(
        live.join("Default/Bookmarks").exists() && !live.join("Default/new-file").exists() && !live.join("Default/Cache").exists()
    );
    let prefs = fsx::read_json(live.join("Default/Preferences"));
    assert_eq!(
        (prefs.path(&["profile", "exit_type"]).str(), prefs.path(&["profile", "exited_cleanly"]).bool()),
        ("Normal", true),
        "标成上次是正常退出的：{prefs}"
    );
    assert!(prefs.path(&["signin", "allowed"]).bool(), "已有的资料不改 Chrome 自己的登录（改了会被登出）：{prefs}");
    assert_eq!(prefs.path(&["webrtc", "ip_handling_policy"]).str(), "disable_non_proxied_udp", "照常写账号专属的偏好");
    assert_eq!(fsx::mode(&live), 0o700);
    let am = backup_meta(&dir, &auto);
    assert_eq!(am["auto"].str(), "restore", "{am}");
    assert_eq!(fsx::read_text(dir.join(&auto).join("profile/Default/Cookies")), "cookies-two", "恢复前的那一份留着");
    assert_eq!(fsx::read_json(m.acc("claude", ALICE).join("browser.json"))["id"].str(), rid, "编号跟着资料走，不变");
    // 换错了还能换回来：按编号恢复刚才自动备份的那一份
    let again = lines(&m.run(&["restore", ALICE, &auto], ""));
    assert_eq!(again[0], auto);
    assert_eq!(fsx::read_text(live.join("Default/Cookies")), "cookies-two");
    assert!(live.join("Default/new-file").exists());
    let (ids, other) = listing(&dir);
    assert_eq!((ids.len(), other), (3, Vec::<String>::new()), "三份备份，没有留下中转的目录：{ids:?}");
}

fn keeps_the_newest_five_but_never_the_one_being_restored(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    fill(&m.live(ALICE), "one");
    let mut made = Vec::new();
    for i in 0..6 {
        let got = lines(&m.run(&["backup", ALICE], ""));
        assert_eq!(got[3], if i < 5 { "0" } else { "1" }, "第 {} 份：{got:?}", i + 1);
        made.push(got[0].clone());
    }
    let dir = m.backups(ALICE);
    let (ids, _) = listing(&dir);
    assert_eq!(ids.len(), 5, "留最近的 5 份：{ids:?}");
    assert!(!ids.contains(&made[0]), "最早的那份清掉了");
    // 恢复最旧的那份（第 5 新的）：恢复前自动备份一份，要恢复的这份不清掉
    let back = lines(&m.run(&["restore", ALICE, "5"], ""));
    assert_eq!(back[0], made[1]);
    let (ids, _) = listing(&dir);
    assert!(ids.len() == 6 && ids.contains(&made[1]) && ids.contains(&back[2]), "{ids:?}");
    let got = lines(&m.run(&["backup", ALICE], ""));
    assert_eq!(got[3], "2", "下一次备份照常清到 5 份");
    assert_eq!(listing(&dir).0.len(), 5);
    let r = m.run(&["pick", ALICE, "6"], "");
    refused(&r, "browser_none");
    refused(&m.run(&["restore", ALICE, "20260101-000000"], ""), "browser_none");
    refused(&m.run(&["restore", ALICE, "../../x"], ""), "browser_none");
}

fn nothing_happens_while_the_accounts_chrome_is_open(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    let live = m.live(ALICE);
    fill(&live, "one");
    chromefake::write_jar(&live, &m.key, &[cookie("sid", "v", ".example.com", -1.0)]);
    let id = lines(&m.run(&["backup", ALICE], ""))[0].clone();
    let chrome = Holder::new(&live);
    lock_to(&live, chrome.0.id());
    for args in [vec!["backup", ALICE], vec!["restore", ALICE, id.as_str()]] {
        let why = refused(&m.run(&args, ""), "browser_open");
        assert!(why.contains("alice@example.com 的 Chrome 还开着"), "{why}");
    }
    let file = m.sb.home.join("a.ccab");
    refused(&m.run(&["export", ALICE, &file.to_string_lossy()], PASS), "browser_open");
    assert!(!file.exists() && m.launches().is_empty(), "开着的时候不导出、不起 Chrome");
    assert_eq!(listing(&m.backups(ALICE)), (vec![id.clone()], Vec::new()), "没多出备份、没换资料");
    drop(chrome);
    // 那个进程已经没了（Chrome 被强制退出、留下的标记）：照常备份
    lines(&m.run(&["backup", ALICE], ""));
    // 进程号被别的程序拿去了（命令行里没有这份资料）：也不算开着
    lock_to(&live, std::process::id());
    lines(&m.run(&["backup", ALICE], ""));
}

fn nothing_to_back_up_restore_or_export_and_api_accounts(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    let why = refused(&m.run(&["backup", ALICE], ""), "browser_empty");
    assert!(why.contains("还没用过"), "{why}");
    refused(&m.run(&["restore", ALICE], ""), "browser_none");
    refused(&m.run(&["pick", ALICE, "latest"], ""), "browser_none");
    let file = m.sb.home.join("a.ccab").to_string_lossy().into_owned();
    refused(&m.run(&["export", ALICE, &file], PASS), "browser_empty");
    let st = lines(&m.run(&["status", ALICE], ""));
    assert_eq!(st[0], "Claude 账号「alice@example.com」的浏览器资料");
    assert!(st[1].contains("还没用过") && st[2].contains("还没有"), "{st:?}");
    assert!(!m.acc("claude", ALICE).join("browser.json").exists(), "什么都没做的时候不建记录");
    let why = refused(&m.run(&["backup", API], ""), "api_account");
    assert!(why.contains("第三方 API 账号"), "{why}");
    refused(&m.run(&["frob", ALICE], ""), "browser_usage");
    refused(&m.run(&["export", ALICE], PASS), "browser_usage");
    refused(&m.run(&["export", ALICE, &file, "--forse"], PASS), "browser_usage");
    // 起过一次、有了东西以后
    fill(&m.live(ALICE), "one");
    lines(&m.run(&["backup", ALICE], ""));
    let st = lines(&m.run(&["status", ALICE], ""));
    assert!(
        st[1].contains("资料编号") && st.iter().any(|l| l.trim_start().starts_with("1  ") && l.ends_with("手动备份")),
        "{st:?}"
    );
}

fn an_interrupted_swap_is_put_back(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    let live = m.live(ALICE);
    fill(&live, "one");
    lines(&m.run(&["backup", ALICE], ""));
    // 换到一半进程没了：原来的资料在 .old-<号>，资料目录不在；中转的目录也留着
    let mut gone = std::process::Command::new("/usr/bin/true").spawn().expect("起 true");
    let dead = gone.id();
    gone.wait().expect("等 true");
    let dir = m.backups(ALICE);
    std::fs::rename(&live, dir.join(format!(".old-{dead}"))).expect("挪走");
    fsx::write(dir.join(format!(".work-{dead}-3/udd/Default/Cookies")), "x");
    // 另一个还在跑的（这个测试自己）：不动它的
    let mine = dir.join(format!(".work-{}-0", std::process::id()));
    fsx::write(mine.join("x"), "x");
    lines(&m.run(&["status", ALICE], ""));
    assert_eq!(fsx::read_text(live.join("Default/Cookies")), "cookies-one", "原来的资料换回来了");
    let (_, other) = listing(&dir);
    assert_eq!(other, vec![format!(".work-{}-0", std::process::id())], "没跑完的中转目录删掉，还在跑的不动");
}

/// 一份要导出的资料：四条 Cookie（会话的、一天后过期的、几秒后就过期的、分区的），书签、Local Storage，还有不导出的历史
fn exported_profile(m: &Mac, soon: f64) -> Vec<Obj> {
    let live = m.live("bob@example.com");
    fill(&live, "a");
    let mut part = cookie("__Host-part", "p-1", "embed.example.com", now() + 86400.0);
    part.insert("partitionKey", obj! { "topLevelSite" => "https://top.example.com", "hasCrossSiteAncestor" => false });
    let jar = vec![
        cookie("sessionKey", "sk-secret-value-1", ".claude.example.com", now() + 86400.0),
        cookie("sid", "session-only-2", "chat.example.com", -1.0),
        cookie("soon", "soon-gone-3", ".example.com", soon),
        part,
    ];
    chromefake::write_jar(&live, &m.key, &jar);
    fsx::write(live.join("Default/Local Storage/leveldb/MANIFEST-000001"), "manifest");
    fsx::write(live.join("Default/Local Storage/leveldb/CURRENT"), "MANIFEST-000001\n");
    fsx::write(live.join("Default/Local Storage/leveldb/LOG"), "log");
    fsx::write(live.join("Default/History"), "history-secret");
    jar
}

/// 一条 Cookie 里的一项（字符串；没有是空的）
fn field<'a>(c: &'a Obj, k: &str) -> &'a str {
    c.get(k).and_then(|v| v.as_str()).unwrap_or("")
}

/// 照这台的钥匙串读资料目录里的 Cookie：名字 → 值
fn jar_values(m: &Mac, live: &Path) -> Vec<(String, String)> {
    let mut v: Vec<(String, String)> =
        chromefake::read_jar(live, &m.key).iter().map(|c| (field(c, "name").to_string(), field(c, "value").to_string())).collect();
    v.sort();
    v
}

/// 导出（口令在 stdin，另外给辅助程序一个没设 close-on-exec 的 9 号描述符：像 bash 拿着的启动锁）
fn export(m: &Mac, file: &Path, extra: &[&str]) -> Ran {
    let lock = std::fs::File::create(m.sb.home.join("launch.lock")).expect("建锁文件");
    let mut args = vec!["browser-data", "export", m.bob.as_str()];
    let f = file.to_string_lossy().into_owned();
    args.push(&f);
    args.extend_from_slice(extra);
    ran(m.sb.helper(&args).env("CCA_TOOL", "claude").input(PASS).fd(9, OwnedFd::from(lock)).timeout(Duration::from_secs(90)))
}

fn export_then_import_on_another_mac(t: &mut Ctx) {
    let a = Mac::new(t, "a", "工作");
    let b = Mac::new(t, "b", "办公");
    let soon = now() + 2.5;
    let jar = exported_profile(&a, soon);
    let live_a = a.live("bob@example.com");
    let before = fsx::read(live_a.join("Default/Cookies"));
    let file = a.sb.home.join("导出/工作 浏览器资料.ccab");
    std::fs::create_dir_all(file.parent().unwrap()).expect("建目录");
    let r = export(&a, &file, &[]);
    let got = lines(&r);
    assert_eq!(got.len(), 4, "{r:?}");
    assert_eq!(
        (got[0].as_str(), got[1].as_str(), got[2].as_str()),
        (file.to_str().unwrap(), "4", "4"),
        "四条 Cookie、四个文件：{got:?}"
    );
    let bytes = fsx::read(&file);
    assert!(bytes.starts_with(b"CCAB") && fsx::mode(&file) == 0o600, "只给自己读写");
    for secret in ["sk-secret-value-1", "session-only-2", "manifest", "roots", "history-secret"] {
        assert!(!bytes.windows(secret.len()).any(|w| w == secret.as_bytes()), "文件里没有明文：{secret}");
    }
    assert_eq!(fsx::read(live_a.join("Default/Cookies")), before, "账号自己的资料不动");
    let launched = a.launches();
    assert_eq!(launched.len(), 1, "起了一次 Chrome：{launched:?}");
    let argv: Vec<&str> = launched[0]["argv"].list().iter().map(|v| v.str()).collect();
    let work = a.acc("claude", "bob@example.com").join("browser-backups");
    let udd = argv.iter().find_map(|x| x.strip_prefix("--user-data-dir=")).expect("有资料目录");
    assert!(
        udd.starts_with(&*work.to_string_lossy()) && udd.contains("/.work-") && udd.ends_with("/udd"),
        "临时的资料目录，不是账号的：{udd}"
    );
    for want in
        ["--headless=new", "--remote-debugging-pipe", "--proxy-server=http://127.0.0.1:9", "--no-first-run", "--disable-sync"]
    {
        assert!(argv.contains(&want), "{want}：{argv:?}");
    }
    assert!(!argv.iter().any(|x| x.starts_with("--remote-debugging-port") || x.contains("mock-keychain")), "{argv:?}");
    assert_eq!(launched[0]["fds"], Value::List(Vec::new()), "继承来的描述符（启动锁）没交给 Chrome");
    assert_eq!(listing(&work), (Vec::new(), Vec::new()), "中转的目录删掉了");
    let rec_a = fsx::read_json(a.acc("claude", "bob@example.com").join("browser.json"));

    // 另一台：口令对才看得到是谁的
    let f = file.to_string_lossy().into_owned();
    let peek = lines(&b.run(&["peek", &f], PASS));
    assert_eq!(peek.len(), 6, "{peek:?}");
    assert_eq!(
        (peek[0].as_str(), peek[1].as_str(), peek[2].as_str(), peek[4].as_str(), peek[5].as_str()),
        ("claude", "bob@example.com", "工作", short_host().as_str(), "4")
    );
    let why = refused(&b.run(&["peek", &f], "wrong horse battery"), "browser_pass");
    assert!(why.contains("口令不对"), "{why}");
    // 那一台的 Cookie 文件原样拷过来是解不开的（每台 Mac 的密钥不一样）：所以要经 Chrome 导出、导入
    assert!(chromefake::read_jar(&live_a, &b.key).is_empty());
    let live_b = b.live("bob@example.com");
    fill(&live_b, "b");
    chromefake::write_jar(&live_b, &b.key, &[cookie("old", "old-b", ".example.com", -1.0)]);
    while now() < soon + 0.3 {
        std::thread::sleep(Duration::from_millis(100));
    }
    let r = b.run(&["import", &b.bob, &f], PASS);
    let got = lines(&r);
    assert_eq!(got.len(), 4, "{r:?}");
    assert_eq!((got[0].as_str(), got[1].as_str(), got[2].as_str()), ("3", "1", "0"), "写进去三条，一条在路上过期了：{got:?}");
    let auto = got[3].clone();
    let mut want: Vec<(String, String)> =
        jar.iter().filter(|c| field(c, "name") != "soon").map(|c| (field(c, "name").into(), field(c, "value").into())).collect();
    want.sort();
    assert_eq!(jar_values(&b, &live_b), want, "这一台的 Chrome 读得出来");
    assert!(chromefake::read_jar(&live_b, &a.key).is_empty(), "是用这一台的密钥加密的");
    let part = chromefake::read_jar(&live_b, &b.key).into_iter().find(|c| field(c, "name") == "__Host-part").expect("分区的");
    assert_eq!(part.get("partitionKey").map(|p| p["topLevelSite"].str()), Some("https://top.example.com"), "分区 Cookie 带着分区");
    for f in [
        "Default/Bookmarks",
        "Default/Local Storage/leveldb/000003.log",
        "Default/Local Storage/leveldb/MANIFEST-000001",
        "Default/Local Storage/leveldb/CURRENT",
    ] {
        assert_eq!(fsx::read(live_b.join(f)), fsx::read(live_a.join(f)), "{f} 原样带过来");
    }
    for f in [
        "Default/Local Storage/leveldb/LOCK",
        "Default/Local Storage/leveldb/LOG",
        "Default/History",
        "Local State",
        "Default/Cache",
    ] {
        assert!(!live_b.join(f).exists(), "{f} 不带");
    }
    let prefs = fsx::read_json(live_b.join("Default/Preferences"));
    assert!(
        !prefs.path(&["signin", "allowed"]).bool()
            && !prefs.path(&["signin", "allowed_on_next_startup"]).bool()
            && prefs.path(&["browser", "has_seen_welcome_page"]).bool()
            && prefs.path(&["webrtc", "ip_handling_policy"]).str() == "disable_non_proxied_udp",
        "新建的资料：关掉 Chrome 自己的登录、照常写账号专属的偏好：{prefs}"
    );
    let rec = fsx::read_json(b.acc("claude", "bob@example.com").join("browser.json"));
    assert_eq!((rec["id"].str(), rec["device"].str()), (rec_a["id"].str(), rec_a["device"].str()), "编号跟着资料走");
    assert_eq!(rec["created"], rec_a["created"]);
    assert!(
        rec["from"]["device"].str() == short_host()
            && rec["from"]["at"].f64() > now() - 60.0
            && rec["from"]["made"].f64() < rec["from"]["at"].f64() + 1.0,
        "{rec}"
    );
    let dir_b = b.backups("bob@example.com");
    let am = backup_meta(&dir_b, &auto);
    assert_eq!(am["auto"].str(), "import");
    assert_eq!(chromefake::read_jar(&dir_b.join(&auto).join("profile"), &b.key).len(), 1, "原来的先自动备份了一份");
    let launched = b.launches();
    assert_eq!(launched.len(), 2, "起了两次：写进去、读回来核对：{launched:?}");
    for l in &launched {
        let udd = l["argv"].list().iter().find_map(|x| x.str().strip_prefix("--user-data-dir=")).expect("资料目录").to_string();
        assert!(udd.contains("/browser-backups/.work-") && !udd.ends_with("/chrome"), "{udd}");
    }
    assert_eq!(listing(&dir_b), (vec![auto.clone()], Vec::new()), "中转的目录删掉了");
    // 导入的那一份也能备份、恢复（换回导入以前的）
    let back = lines(&b.run(&["restore", &b.bob, &auto], ""));
    assert_eq!(back[0], auto);
    assert_eq!(jar_values(&b, &live_b), vec![("old".to_string(), "old-b".to_string())]);
}

fn the_file_the_passphrase_and_the_account_are_checked(t: &mut Ctx) {
    let a = Mac::new(t, "a", "工作");
    let b = Mac::new(t, "b", "工作");
    exported_profile(&a, now() + 86400.0);
    let home = a.sb.home.clone();
    let file = home.join("x.ccab");
    let f = file.to_string_lossy().into_owned();
    let short =
        ran(a.sb.helper(["browser-data", "export", a.bob.as_str(), f.as_str()]).input("short").timeout(Duration::from_secs(60)));
    assert!(refused(&short, "browser_short").contains("至少 8 个字符"));
    lines(&export(&a, &file, &[]));
    let why = refused(&export(&a, &file, &[]), "browser_exists");
    assert!(why.contains("--force"), "已经有了不覆盖：{why}");
    lines(&export(&a, &file, &["--force"]));
    refused(&export(&a, &home, &["--force"]), "browser_exists");
    // 没装 Chrome：停下，不用别的浏览器
    let r = ran(a
        .sb
        .helper(["browser-data", "export", a.bob.as_str(), &format!("{f}.2")])
        .env("CCA_CHROME_APP", home.join("nowhere.app"))
        .input(PASS)
        .timeout(Duration::from_secs(60)));
    assert!(refused(&r, "no_chrome").contains("没装 Google Chrome"));
    // 钥匙串打不开：Chrome 读不出 Cookie，不导出一份空的
    fsx::write(home.join("fake-chrome-mode"), "nokeychain\n");
    assert!(refused(&export(&a, &home.join("y.ccab"), &[]), "browser_empty").contains("钥匙串"));
    std::fs::remove_file(home.join("fake-chrome-mode")).expect("删");

    // 导到别的账号、别的工具：不收
    let why = refused(&b.run(&["import", ALICE, &f], PASS), "browser_mismatch");
    assert!(why.contains("bob@example.com 的浏览器资料，不是 alice@example.com"), "{why}");
    let why = refused(&b.run_tool("codex", &["import", &b.bob, &f], PASS), "browser_mismatch");
    assert!(why.contains("claude") && why.contains("ChatGPT"), "{why}");
    refused(&b.run(&["import", &b.bob, &f], "wrong horse battery"), "browser_pass");
    let bytes = fsx::read(&file);
    let cut = home.join("cut.ccab");
    fsx::write(&cut, &bytes[..bytes.len() - 10]);
    refused(&b.run(&["import", &b.bob, &cut.to_string_lossy()], PASS), "browser_pass");
    let mut flipped = bytes.clone();
    let last = flipped.len() - 1;
    flipped[last] ^= 1;
    fsx::write(&cut, &flipped);
    refused(&b.run(&["import", &b.bob, &cut.to_string_lossy()], PASS), "browser_pass");
    let mut newer = bytes.clone();
    newer[4] = 2;
    fsx::write(&cut, &newer);
    refused(&b.run(&["import", &b.bob, &cut.to_string_lossy()], PASS), "browser_newer");
    fsx::write(&cut, "{\"cookies\": []}");
    refused(&b.run(&["import", &b.bob, &cut.to_string_lossy()], PASS), "browser_foreign");
    refused(&b.run(&["import", &b.bob, &home.join("missing.ccab").to_string_lossy()], PASS), "browser_foreign");
    assert!(b.launches().is_empty(), "都没起 Chrome");
    assert!(!b.live("bob@example.com").exists() && !b.acc("claude", "bob@example.com").join("browser.json").exists());
    // 都对：还没用过浏览器的账号也能导入
    let got = lines(&b.run(&["import", &b.bob, &f], PASS));
    assert_eq!((got[0].as_str(), got[3].as_str()), ("4", ""), "原来没有资料：不用先备份：{got:?}");
    assert_eq!(jar_values(&b, &b.live("bob@example.com")).len(), 4);
}

fn import_stops_when_chrome_does_not_keep_the_cookies(t: &mut Ctx) {
    let a = Mac::new(t, "a", "工作");
    let b = Mac::new(t, "b", "工作");
    exported_profile(&a, now() + 86400.0);
    let file = a.sb.home.join("x.ccab");
    lines(&export(&a, &file, &[]));
    let f = file.to_string_lossy().into_owned();
    let live_b = b.live("bob@example.com");
    fill(&live_b, "b");
    chromefake::write_jar(&live_b, &b.key, &[cookie("old", "old-b", ".example.com", -1.0)]);
    let before = fsx::read(live_b.join("Default/Cookies"));
    for (mode, code, said) in [
        ("nowrite", Some("browser_chrome"), "没把 Cookie 写进磁盘"),
        ("lose-one", Some("browser_chrome"), "只读回 3 条 Cookie（写进去的是 4 条）"),
        ("crash", None, "不是正常退出的"),
    ] {
        fsx::write(b.sb.home.join("fake-chrome-mode"), format!("{mode}\n"));
        let r = b.run(&["import", &b.bob, &f], PASS);
        match code {
            Some(code) => assert!(refused(&r, code).contains(said), "{mode}：{r:?}"),
            None => assert!(r.code != 0 && r.err.contains(said), "{mode}：{r:?}"),
        }
        assert_eq!(fsx::read(live_b.join("Default/Cookies")), before, "{mode}：没换上，原来的资料不动");
        assert_eq!(listing(&b.backups("bob@example.com")), (Vec::new(), Vec::new()), "{mode}：没备份、没留下中转的目录");
    }
}

fn a_cookie_chrome_refuses_is_counted_not_fatal(t: &mut Ctx) {
    let a = Mac::new(t, "a", "工作");
    let b = Mac::new(t, "b", "工作");
    exported_profile(&a, now() + 86400.0);
    let live_a = a.live("bob@example.com");
    let mut jar = chromefake::read_jar(&live_a, &a.key);
    let mut odd = cookie("odd", "v", "plain.example.com", -1.0);
    odd.insert("sameSite", "None"); // SameSite=None 却不是 Secure：Chrome 不收
    jar.push(odd);
    chromefake::write_jar(&live_a, &a.key, &jar);
    let file = a.sb.home.join("x.ccab");
    assert_eq!(lines(&export(&a, &file, &[]))[1], "5");
    let got = lines(&b.run(&["import", &b.bob, &file.to_string_lossy()], PASS));
    assert_eq!((got[0].as_str(), got[1].as_str(), got[2].as_str()), ("4", "0", "1"), "一条一条地写，那一条不收：{got:?}");
    assert!(!jar_values(&b, &b.live("bob@example.com")).iter().any(|(n, _)| n == "odd"));
}

fn gui_state_shows_the_profile_without_writing(t: &mut Ctx) {
    let a = Mac::new(t, "a", "工作");
    let b = Mac::new(t, "b", "工作");
    exported_profile(&a, now() + 86400.0);
    let file = a.sb.home.join("x.ccab");
    lines(&export(&a, &file, &[]));
    fill(&b.live("bob@example.com"), "b");
    let auto = lines(&b.run(&["import", &b.bob, &file.to_string_lossy()], PASS))[3].clone();
    fill(&b.live(ALICE), "alice"); // 用过，还没定编号（cca 2026-12 以前打开过的）
    let snap = files(&b.sb.cca);
    let r = ran(b.sb.helper(["gui-state"]).env("CCA_RO", "1").input("").timeout(Duration::from_secs(60)));
    assert_eq!(r.code, 0, "{r:?}");
    assert_eq!(files(&b.sb.cca), snap, "只读：一个文件都没多（没建记录）");
    let st = json::parse(&r.out).expect("gui-state 是 JSON");
    let acct = |key: &str| {
        st["tools"].list().iter().find(|t| t["id"].str() == "claude").expect("claude")["accounts"]
            .list()
            .iter()
            .find(|x| x["key"].str() == key)
            .unwrap_or_else(|| panic!("没有 {key}"))
            .clone()
    };
    let mac = cfg!(target_os = "macos");
    let bob = acct(&b.bob);
    let rec = fsx::read_json(b.acc("claude", "bob@example.com").join("browser.json"));
    let br = &bob["browser"];
    assert_eq!(bob["can"]["browser"].bool(), mac, "macOS 上的官方账号才有");
    if mac {
        assert_eq!(
            (br["id"].str(), br["device"].str(), br["used"].bool(), br["keep"].i64()),
            (rec["id"].str(), rec["device"].str(), true, 5),
            "{br}"
        );
        assert_eq!(br["created_epoch"].i64(), rec["created"].f64().floor() as i64);
        assert_eq!(
            (br["from"]["device"].str(), br["from"]["at_epoch"].i64()),
            (short_host().as_str(), rec["from"]["at"].f64().floor() as i64),
            "{br}"
        );
        let bk = &br["backups"].list()[0];
        assert_eq!((bk["id"].str(), bk["auto"].str(), br["backups"].list().len()), (auto.as_str(), "import", 1), "{br}");
        assert!(bk["at_epoch"].i64() > 0 && bk["size"].i64() > 0 && bk["files"].i64() == 6, "{bk}");
        let al = acct(ALICE);
        assert_eq!(
            (al["browser"]["id"].is_null(), al["browser"]["used"].bool(), al["browser"]["backups"].list().len()),
            (true, true, 0),
            "{al}"
        );
    }
    let api = acct(API);
    assert!(!api["can"]["browser"].bool() && api["browser"].is_null(), "第三方 API 账号没有账号专属的浏览器：{api}");
}

fn codex_and_agy_accounts_have_their_own(t: &mut Ctx) {
    let m = Mac::new(t, "a", "工作");
    for (tool, label) in [("codex", "ChatGPT"), ("agy", "Gemini")] {
        let acc = m.acc(tool, ALICE);
        fill(&acc.join("chrome"), tool);
        let got = lines(&m.run_tool(tool, &["backup", ALICE], ""));
        assert_eq!(files(&acc.join("browser-backups").join(&got[0]).join("profile")), KEPT, "{tool}");
        let st = lines(&m.run_tool(tool, &["status", ALICE], ""));
        assert_eq!(st[0], format!("{label} 账号「alice@example.com」的浏览器资料"));
        fsx::write(acc.join("chrome/Default/Cookies"), "changed");
        lines(&m.run_tool(tool, &["restore", ALICE], ""));
        assert_eq!(fsx::read_text(acc.join("chrome/Default/Cookies")), format!("cookies-{tool}"), "{tool}");
        assert!(acc.join("browser.json").exists(), "{tool} 的账号有自己的记录");
    }
    assert!(!m.acc("claude", ALICE).exists(), "同一个邮箱的 Claude 账号不受影响");
}
