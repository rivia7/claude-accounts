//! iOS App 的协议核心（ios/CcaRemoteKit，Swift）：没有 Xcode 也测得了——用命令行工具的 swiftc 编成 macOS 上的程序跑
//! （docs/dev/ios.md「测试」）。和 Android 那一份共用的用例在 kit::phone（对照 kit::spec、整条路，说明在那里）：这里编出 iPhone 的
//! KitTests、ios/tools/ccaguest 交给它。
//! - against_the_spec：kit::spec 出数据，ios/Tests/KitTests 逐项核对，它封的、发的再拿回这边核对
//! - pair_list_attach_type、wrong_pin_and_used_code、session_ends、a_phone_renames_and_pastes、a_phone_decides_review_findings、
//!   lan_direct_from_the_phone、
//!   a_phone_launches_a_session、a_phone_resumes_a_session、
//!   a_phone_manages_the_host、a_phone_manages_team_things、a_phone_plans_tasks、pushes_reach_the_phone、accounts_reach_the_phone、a_phone_behind_an_entry、
//!   a_phone_opens_a_shared_session、a_phone_shares_a_session：整条路，手机那一头是 ios/tools/ccaguest（和 App 用的是同一份 CcaRemoteKit）
//! - in_the_simulator：模拟器里真的 App（要 Xcode；先跑 `bash ios/test.sh`，再带 CCA_IOS_SIM=1）：配对、接入、敲键（按键条、
//!   「快捷键」菜单：传统的写法、kitty 键盘协议，收起键盘以后按键条上的回车）、通知、滚动，
//!   登记推送、通知密钥在共用的钥匙串分组里、推来的那一份解得开，写给小组件的那一份（box 放上来的账号）在共用的分组里读得到，
//!   返回会话列表就断开（服务器上不再算着这台手机、只推开着的会话的登记跟着改）
//! - back_from_the_background：同样在模拟器里（CCA_IOS_SIM=1，三分钟上下）：切到别的 App 20 秒再回来，会话还接着、不重新接（在后台时
//!   也听得到宿主闲着时每 20 秒说的那一声）；离开 110 秒（挂起了、连接被系统收走了），回来马上重新接上；在后台被关掉以后再打开，接上
//!   原来看着的那个会话。CCA_IOS_SIM_UDID、CCA_IOS_SIM_DD 换一台模拟器、换一个派生数据目录
//!   （同一份检出里别的会话也在用 ios/test.sh 的那一台时）
//! - a_shared_session_in_the_simulator：同样在模拟器里（CCA_IOS_SIM=1）：没配对过电脑的 App 打开别人共享会话的链接，接进去只能看，
//!   那头停止共享就断开
//! - a_launch_in_the_simulator：同样在模拟器里（CCA_IOS_SIM=1）：App 照没写文件夹的模板起一个会话，先从授权目录里选项目，新会话开在那里
//! - a_schedule_in_the_simulator：同样在模拟器里（CCA_IOS_SIM=1）：App 照会话模板加一个定时任务、现在就跑、看它说了什么、合并，改了再跑一次、不要了（先问），删掉
//! - login_script：和 App 无关，cca 经 swipt 操控 iPhone 登录账号的脚本（cli/src/cmd/login/ 的 ios_script.js、ios_flow.js、
//!   ios_step.js）在 Node 里对着假手机跑（tests/ios_script.mjs）：从登录页走到拿回授权码，中间去「邮件」取验证码；App 开得慢、没打开，
//!   屏幕一时读不到，照样登录得了；脚本没走完、换成模型一步一步来的也走得完，不许它做的都没做。只要 Node，没有时跳过
//! - 模拟器里的几个用例自己开 ios/test.sh 建的那台模拟器，整个模块跑完关掉（开着要占几 GB 内存）；CCA_IOS_SIM_KEEP=1 时留着
//!   （接着再跑省得再开）；CCA_IOS_SIM_UDID 指的那台要自己开着，用完也不关
//!
//! 没有 swiftc（不是 macOS）时跳过。编出来的程序放在 ios/build/test/（源码没变时用上次的）。夹具（Base、服务器）在 kit::relay 里。
//! 原来是 tests/ios_kit.py：数据由 spec_wire.py 出，这里换成 kit::spec，核对的一样。

use kit::apnsfake::{Gateway, Knobs};
use kit::fleet::{self, Device};
use kit::fsx::{self, wait_for};
use kit::harness::{self, Ctx, Module, Need};
use kit::json::{self, Value};
use kit::phone::{self, remote, show, text, Phone};
use kit::proc::{Child, Cmd, Stdio};
use kit::relay::{self, has, secs, Base};
use kit::{case, crypto, list};
use std::ffi::OsString;
use std::fs::File;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::{Duration, Instant};

const SWIFT: &[Need] = &[Need::MacOs, Need::Bin("swiftc")];

pub const MODULE: Module = Module {
    name: "ios_kit",
    src: include_str!("ios_kit.rs"),
    default: true,
    tests: &[
        // 头一次要编（几十秒）
        case!(against_the_spec).needs(SWIFT).timeout(600),
        case!(pair_list_attach_type).needs(SWIFT).timeout(600),
        case!(wrong_pin_and_used_code).needs(SWIFT).timeout(600),
        case!(session_ends).needs(SWIFT).timeout(600),
        case!(a_phone_renames_and_pastes).needs(SWIFT).timeout(600),
        case!(a_phone_decides_review_findings).needs(SWIFT).timeout(600),
        case!(lan_direct_from_the_phone).needs(SWIFT).timeout(600),
        case!(a_phone_launches_a_session).needs(SWIFT).timeout(600),
        case!(a_phone_resumes_a_session).needs(SWIFT).timeout(600),
        case!(a_phone_manages_the_host).needs(SWIFT).timeout(600),
        case!(a_phone_manages_team_things).needs(SWIFT).timeout(600),
        case!(a_phone_plans_tasks).needs(SWIFT).timeout(600),
        case!(pushes_reach_the_phone).needs(SWIFT).timeout(600),
        case!(accounts_reach_the_phone).needs(SWIFT).timeout(600),
        case!(a_phone_behind_an_entry).needs(SWIFT).timeout(600),
        case!(a_phone_opens_a_shared_session).needs(SWIFT).timeout(600),
        case!(a_phone_shares_a_session).needs(SWIFT).timeout(600),
        case!(in_the_simulator).needs(&[Need::MacOs]).timeout(600),
        case!(back_from_the_background).needs(&[Need::MacOs]).timeout(600),
        case!(a_shared_session_in_the_simulator).needs(&[Need::MacOs]).timeout(600),
        case!(a_launch_in_the_simulator).needs(&[Need::MacOs]).timeout(600),
        case!(a_schedule_in_the_simulator).needs(&[Need::MacOs]).timeout(600),
        case!(login_script).needs(&[Need::Bin("node")]),
    ],
};

// ---- 编 Swift 的程序 ----

/// 目录里的 .swift，按名字排
fn swift_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .unwrap_or_else(|e| panic!("读 {}：{e}", dir.display()))
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "swift"))
        .collect();
    files.sort();
    files
}

/// CcaRemoteKit 的源码加上 main（一个目录）编成一个程序；源码没变时用上次的（ios/build/test/<名字>-<源码的摘要>）。回程序的路径
fn build(name: &str, main: &Path) -> PathBuf {
    let ios = harness::repo().join("ios");
    let kit = ios.join("CcaRemoteKit").join("Sources").join("CcaRemoteKit");
    let srcs: Vec<PathBuf> = swift_files(&kit).into_iter().chain(swift_files(main)).collect();
    let mut all = Vec::new();
    for p in &srcs {
        all.extend_from_slice(p.file_name().and_then(|n| n.to_str()).expect("文件名").as_bytes());
        all.push(0);
        all.extend_from_slice(&fsx::read(p));
    }
    let cache = ios.join("build").join("test");
    let out = cache.join(format!("{name}-{}", &crypto::hex(&crypto::sha256(&all))[..16]));
    if out.exists() {
        return out;
    }
    std::fs::create_dir_all(&cache).unwrap_or_else(|e| panic!("建 {}：{e}", cache.display()));
    for old in std::fs::read_dir(&cache).into_iter().flatten().flatten() {
        if old.file_name().to_str().is_some_and(|n| n.starts_with(&format!("{name}-"))) {
            let _ = std::fs::remove_file(old.path());
        }
    }
    let tmp = cache.join(format!("{name}.tmp{}", std::process::id()));
    let arch = if std::env::consts::ARCH == "aarch64" { "arm64" } else { "x86_64" };
    let mut cmd = Cmd::new("swiftc");
    cmd.args(["-Onone", "-swift-version", "5", "-module-name", &name.replace('-', "_"), "-target"]);
    cmd.arg(format!("{arch}-apple-macos14.0")).arg("-o").arg(&tmp).args(&srcs);
    cmd.env_inherit().timeout(secs(500));
    let r = cmd.output().unwrap_or_else(|e| panic!("起不了 swiftc：{e}"));
    if !r.status.success() {
        let err = r.err();
        // 最后 4000 个字节左右（从一个字的开头切：swiftc 的出错里有源码里的中文）
        let mut at = err.len().saturating_sub(4000);
        while !err.is_char_boundary(at) {
            at += 1;
        }
        panic!("编不过：\n{}", &err[at..]);
    }
    std::fs::rename(&tmp, &out).unwrap_or_else(|e| panic!("{e}"));
    out
}

// ---- 和 Android 共用的用例（kit::phone） ----

/// iPhone 这一份（ccaguest、对照的程序只用得到一样：另一样空着）
fn iphone(guest: PathBuf, kit_tests: Vec<OsString>) -> Phone {
    Phone { guest, kit_tests, env: &[], name: "我的 iPhone", other: "iPad", android: false }
}

/// 带着 iPhone 的 ccaguest（源码没变时用上次编的）
fn guest() -> Phone {
    iphone(build("ccaguest", &harness::repo().join("ios").join("tools").join("ccaguest")), vec![])
}

fn against_the_spec(t: &mut Ctx) {
    let exe = build("kit-tests", &harness::repo().join("ios").join("Tests").join("KitTests"));
    phone::against_the_spec(t, &iphone(PathBuf::new(), vec![exe.into_os_string()]));
}

fn pair_list_attach_type(t: &mut Ctx) {
    phone::pair_list_attach_type(t, &guest());
}

fn wrong_pin_and_used_code(t: &mut Ctx) {
    phone::wrong_pin_and_used_code(t, &guest());
}

fn session_ends(t: &mut Ctx) {
    phone::session_ends(t, &guest());
}

fn a_phone_renames_and_pastes(t: &mut Ctx) {
    phone::a_phone_renames_and_pastes(t, &guest());
}

fn a_phone_decides_review_findings(t: &mut Ctx) {
    phone::a_phone_decides_review_findings(t, &guest());
}

fn lan_direct_from_the_phone(t: &mut Ctx) {
    phone::lan_direct_from_the_phone(t, &guest());
}

fn a_phone_launches_a_session(t: &mut Ctx) {
    phone::a_phone_launches_a_session(t, &guest());
}

fn a_phone_resumes_a_session(t: &mut Ctx) {
    phone::a_phone_resumes_a_session(t, &guest());
}

fn a_phone_manages_the_host(t: &mut Ctx) {
    phone::a_phone_manages_the_host(t, &guest());
}

fn a_phone_manages_team_things(t: &mut Ctx) {
    phone::a_phone_manages_team_things(t, &guest());
}

fn a_phone_plans_tasks(t: &mut Ctx) {
    phone::a_phone_plans_tasks(t, &guest());
}

fn pushes_reach_the_phone(t: &mut Ctx) {
    phone::pushes_reach_the_phone(t, &guest());
}

fn accounts_reach_the_phone(t: &mut Ctx) {
    phone::accounts_reach_the_phone(t, &guest());
}

fn a_phone_behind_an_entry(t: &mut Ctx) {
    phone::a_phone_behind_an_entry(t, &guest());
}

fn a_phone_opens_a_shared_session(t: &mut Ctx) {
    phone::a_phone_opens_a_shared_session(t, &guest());
}

fn a_phone_shares_a_session(t: &mut Ctx) {
    phone::a_phone_shares_a_session(t, &guest());
}

// ---- 在 iPhone 上登录账号的脚本 ----

/// Google 给 Antigravity 的授权码，假手机的网页上写着的（tests/ios_script.mjs 的 CODE）：真的也是 73 个字
const AGY_CODE: &str = "4/0AbCdEfGhIjKlMnOpQrStUvWxYz_0123456789-AbCdEfGhIjKlMnOpQrStUvWxYz_-good";

/// 各种情形写在 tests/ios_script.mjs 的 cases 里，页面照真的手机写。4.1.10 和以前的走不完：
/// - 手机一时没答复，遇上一次就失败。打开 App：swipt 只等 3.5 秒，iOS 27 上偶尔 App 已经到了前台、答复才来，照前台是不是它往下走，
///   不是才再开，最多 3 次，太早再开也没用；从「邮件」回 Safari 头一次请求总是没用，先按 Home 键、点它的图标，不成才请求。读屏幕：没读到就再读，20 秒里都读不到才算了。再试也没用的（没装、断开了）马上说
/// - 登录页上点了「Continue with Google」；认不出信里的链接，停在上一封信里时退不回列表，旧的信也当成刚到的；键盘开着时找不到标签页的
///   按钮；授权以后认不出地址栏里的网址（Safari 平时只写 localhost，点开才是整个的，也不带 http://）；看到账号在审核、没有套餐的那一页，
///   一直等到超时。要验证码的三种登录从头走到尾，哪一次打开、哪一次读没成都登录得了
/// - 网页上要点的点不到：问 cookie 的那一条盖在上面；Safari 在最上面加了一条，把按钮推到工具栏下面，点了没反应也不再点；填验证码的那一格、
///   授权的按钮在屏幕外；要点的在键盘底下；网页滑过以后工具栏缩起来，找不到标签页的按钮。授权的按钮、没有套餐的那一页都要看清了登录的是谁
/// - 上一次没登录成，Safari 还停在那时的页面上：新的一页没来，就照旧的说登录不了；键盘开着，找不到地址栏
/// - 读完屏幕马上锁屏、按 Home 键、打开 App，手机下一次可能解不开
/// - Google、OpenAI 的页面：Google 问「是不是从 Google 下载的」那一页，标题里没有要登录的程序的名字，「Sign in」在屏幕外（2026-12-24 真的手机上一直
///   等到超时）；密码页写着「first verify it's you」，当成了要两步验证；填了邮箱按键盘上面那一条的「Next」；选账号的列表里没有要登录的那一个；
///   Antigravity 登录完的那一页，授权码只写在网页上，不在网址里，重新载入就没有了。ChatGPT 账号用 Google 注册的，不认得 Google 的页面；用 Apple
///   注册的、OpenAI 要注册新账号的，一直等到超时。cca 知道的密码只填在那家自己的网站上，不拿去注册；页面上写着别人的不替人点同意
/// - 点了、交上去以后原来那一页还要留几秒：又点、又交一次，或者当成还要密码就停下。写着是给谁的那一行、标题已经滑上去了；「Not now」在屏幕外；停在上一次
///   登录完的那一页，授权码折成两行，当成新的交回去。iOS 盖在浏览器上的，照平常的读法读不到：Apple 的那一页（2026-12-24 真的手机上一直等到超时）、
///   填密码时问的那两句（照平常读得到的，按钮有的有位置、有的没有）。人在手机上过了那一关，那一页却还没走、已经不在了
/// - 用 Chrome 的一直登录不了：连上手机以后才装的 App，swipt 打开了它也说前台还是主屏幕（4.1.11，试 3 次就算没成）；新标签页的地址栏、点开以后的
///   地址栏都不认得；别的标签页的名字也读得到，当成了这一页写的；Gmail 里 Claude 的信只有链接，那里只找 6 位数字；系统问的一句盖在上面
fn login_script(t: &mut Ctx) {
    let node = crate::web_relay::node_bin().unwrap_or_else(|| t.skip("没有 Node 22 以上：在 iPhone 上登录账号的脚本这次没测"));
    let repo = harness::repo();
    let dir = repo.join("cli/src/cmd/login");
    let [shared, flow, step] = ["ios_script.js", "ios_flow.js", "ios_step.js"].map(|n| fsx::read_text(dir.join(n)));
    for (call, times, inside) in [
        ("device.launchApplication(", [1, 0, 0], "launchApp"),
        (
            "accessibility.snapshot(",
            [6, 0, 0],
            "readScreen、tapSafariIcon、dismissPasteAlertIfPresent、appOnScreen、refuseQuestion、sheetOver",
        ),
        ("screen.screenshot(", [1, 0, 1], "readText、picture"),
    ] {
        let found = [&shared, &flow, &step].map(|text| text.matches(call).count());
        assert_eq!(found, times, "手机上的脚本里只有 {inside} 直接调 {call})，别处都经它");
    }

    let mut cmd = Cmd::new(&node);
    cmd.arg(repo.join("tests/ios_script.mjs")).arg(&dir).pass_env(&["PATH"]).timeout(secs(60));
    let r = cmd.output().unwrap_or_else(|e| panic!("起不了 Node：{e}"));
    let Ok(j) = json::parse(&r.out()) else { panic!("Node 那一头没给结果：{} {}", r.out(), r.err()) };

    // 登录成了：拿到回调网址，手机锁了屏，cca 还在等（登录自己的时限，这里是 120 秒，再加 45 秒：ios.rs 的 ios_run）；请求打开了几次 App（开了只是答复没来的、
    // 已经在前台的不再请求一次；回 Safari 是点图标，不算在里面；Chrome 带着网址打开的那次也算）
    let claude = "http://localhost:54545/callback?code=good&state=st";
    let codex = "http://localhost:1455/auth/callback?code=good&state=st";
    let agy = AGY_CODE;
    for (case, code, opened) in [
        ("in_time", claude, 1),
        ("late_answer", claude, 1),
        ("slow_start", claude, 1),
        ("collect", claude, 1),
        ("collect_mail", claude, 2),
        ("collect_silent", claude, 1),
        ("old_plan", claude, 1),
        ("old_code", claude, 1),
        ("typed", claude, 1),
        ("loopback", "http://127.0.0.1:54545/callback?code=good&state=st", 1),
        ("other_words", claude, 2),
        ("deaf", claude, 2),
        ("agy", agy, 1),
        ("agy_typed", agy, 1),
        ("agy_password", agy, 1),
        ("agy_slow", agy, 1),
        ("agy_passkey_bar", agy, 1),
        ("agy_passkey_under", agy, 1),
        ("agy_long", agy, 1),
        ("agy_another", agy, 1),
        ("agy_split", agy, 1),
        ("agy_reloaded", agy, 1),
        ("agy_stale", agy, 1),
        ("agy_stale_split", agy, 1),
        ("codex_password", codex, 1),
        ("codex_slow", codex, 1),
        ("codex_save", codex, 1),
        ("codex_save_code", codex, 2),
        ("codex_once", codex, 2),
        ("codex_long", codex, 1),
        ("codex_apple_going", codex, 1),
        ("codex_apple_closing", codex, 0),
        ("codex_apple_away", codex, 1),
        ("codex_claude", codex, 1),
        ("codex_google", codex, 1),
        ("codex_google_deaf", codex, 1),
        ("blank", claude, 1),
        ("slow_phone", claude, 3),
        ("lost_once", claude, 2),
        ("fell_asleep", claude, 2),
        ("still_starting", claude, 1),
        ("restarted", claude, 1),
        ("silent", claude, 1),
        ("claude_mail", claude, 2),
        ("codex_mail", codex, 2),
        ("chrome", claude, 2),
        ("chrome_known", claude, 2),
        ("chrome_tabs", claude, 2),
        ("chrome_front_new", claude, 2),
        ("chrome_scrolled", claude, 2),
        ("chrome_typing", claude, 2),
        ("chrome_promo", claude, 2),
        ("chrome_asks", claude, 2),
        ("chrome_tells", claude, 2),
        ("chrome_old_swipt", claude, 1),
        ("chrome_collect", claude, 1),
        ("chrome_closed", claude, 1),
        ("chrome_url_lost", claude, 2),
        ("chrome_elsewhere", agy, 2),
        ("chrome_paste_lost", claude, 1),
        ("chrome_paste_slow", claude, 1),
        ("chrome_blank", claude, 2),
        ("chrome_agy", agy, 2),
        ("chrome_agy_password", agy, 2),
        ("chrome_codex_google", codex, 2),
        ("no_gmail", claude, 6),
        ("claude_gmail", claude, 4),
        ("gmail_text", claude, 5),
        ("gmail_front_new", claude, 4),
        ("gmail_deaf", claude, 4),
        ("mail_deaf", claude, 2),
        ("codex_gmail", codex, 4),
    ] {
        let r = &j[case];
        assert_eq!(r["status"].str(), "ok", "{case}：{r}");
        assert_eq!(relay::cols(r, &["code", "locked", "opened"]), list![code, true, opened], "{case}：{r}");
        assert!(r["secs"].f64() < 165.0, "{case}：{r}");
    }
    // Gmail 里先开题目像的那一封，不一封封开过去；网页还没来、点过的那一页还没走、Antigravity 的授权码还没写出来时等着，不在上面来回翻，滑到底了也不再滑
    for (case, within) in [("claude_gmail", 118.0), ("chrome_agy", 37.0), ("agy", 40.0)] {
        assert!(j[case]["secs"].f64() < within, "{case}：{}", j[case]);
    }
    for case in ["claude_mail", "claude_gmail", "codex_mail", "codex_gmail"] {
        assert!(j[case]["reads"].i64() > 10, "{case}：{}", j[case]);
        assert_eq!(j[case]["stuck"], list![], "{case}：这几次没成一次，登录就没成");
    }
    // Chrome 里登录另开一个标签页（只有一个的就用它），原来开着的都不动；看信里链接的那一个用完关掉
    for (case, tabs) in [
        ("chrome", "back"),
        ("chrome_tabs", "back,code,start,back"),
        ("chrome_front_new", "start,code,back"),
        ("chrome_url_lost", "code,start,back"),
        ("chrome_scrolled", "plan,start,back"),
        ("chrome_elsewhere", "elsewhere,start,back"),
        ("chrome_typing", "code,start,back"),
        ("claude_gmail", "back,back,back"),
        ("gmail_front_new", "start,code,back"),
    ] {
        assert_eq!(j[case]["tabs"].str(), tabs, "{case}：{}", j[case]);
    }
    // 一直不行：试够了才算，手机的原话照说。加起来要在 45 秒以内：cca 在登录自己的时限以外只多等这么久
    for (case, opened, says, words) in [
        ("never", 3, "打开 App 试了 3 次都没成：", "context deadline exceeded"),
        ("unreadable", 1, "手机屏幕上的内容读了 ", "the device answered nothing: snapshot the application"),
    ] {
        let r = &j[case];
        assert_eq!(relay::cols(r, &["status", "opened"]), list!["error", opened], "{case}：{r}");
        let said = r["error"].str();
        assert!(said.starts_with(says) && said.ends_with(words), "{case}：{said}");
        assert!(r["secs"].f64() < 45.0, "{case}：{r}");
    }
    // 系统问的那一句只有人能答：停在那儿等人，答了再接着走
    let r = &j["chrome_stuck"];
    assert_eq!(relay::cols(r, &["status", "reason", "opened"]), list!["need_human", "question", 3], "{r}");
    let asks = "手机上有一个系统的提问挡着：「“Maps” has been using your location in the background」，请在手机上回答它";
    assert!(r["detail"].str() == asks && r["secs"].f64() < 45.0, "{r}");
    // 再试也没用的：一次就说，照原话
    for (case, reads, says) in [
        ("missing", 0, "no app with the bundle ID"),
        ("gone", 0, "the device is not connected"),
        ("unplugged", 1, "the device is not connected"),
        ("old_swipt", 1, "scope must be"),
    ] {
        let r = &j[case];
        assert_eq!(relay::cols(r, &["status", "opened", "reads"]), list!["error", 1, reads], "{case}：{r}");
        assert!(r["error"].str().starts_with(says), "{case}：{r}");
    }
    // 登录不了的，看出来就停，照那一页的原话说；认不出的页面等到超时，说停在哪一页
    for (case, status, says, within) in [
        ("held", "error", "「We got your request. We’ll email you after we review your account.", 100.0),
        ("no_plan", "error", "没有能用 Claude Code 的套餐，买了套餐再登录。手机上写着：「Choose a plan to use", 100.0),
        ("other_account", "error", "手机浏览器当前登录的是 bob@example.com，不是 alice@icloud.com", 45.0),
        ("other_no_plan", "error", "手机浏览器当前登录的是 bob@example.com，不是 alice@icloud.com", 45.0),
        ("no_link", "need_human", "请在手机上完成 Claude 邮箱验证码输入并点授权", 120.0),
        ("half_written", "need_human", "请在手机上完成 Claude 邮箱验证码输入并点授权", 60.0),
        ("gmail_uncopied", "need_human", "请在手机上完成 Claude 邮箱验证码输入并点授权", 125.0),
        ("gmail_one_tab", "need_human", "请在手机上完成 Claude 邮箱验证码输入并点授权", 125.0),
        ("strange_page", "need_human", "停在「Choose an account」这一页", 140.0),
        ("agy_no_password", "need_human", "Google 登录页需要输入密码或验证身份", 45.0),
        ("agy_verify", "need_human", "登录页要求在手机上完成两步验证", 45.0),
        ("agy_unverified", "need_human", "登录页要求在手机上完成两步验证", 45.0),
        ("agy_other", "need_human", "Google 的这一页是给 bob@example.com 的，不是 alice@example.com", 45.0),
        ("codex_google_other", "need_human", "Google 的这一页是给 bob@example.com 的，不是 alice@example.com", 45.0),
        ("codex_google_password", "need_human", "Google 登录页需要输入密码或验证身份", 45.0),
        ("codex_sso", "need_human", "登录页需要输入 ChatGPT 密码或完成登录验证", 45.0),
        ("codex_wrong_code", "need_human", "请在手机浏览器上输入 OpenAI 登录验证码并继续授权", 120.0),
        ("codex_asked", "need_human", "手机上有一个系统的提问挡着：「“Maps” has been using", 45.0),
        ("codex_covered", "need_human", "手机上有系统的一页挡着浏览器，读不到上面写的是什么", 45.0),
        ("codex_covered_there", "need_human", "手机上有系统的一页挡着浏览器，读不到上面写的是什么", 45.0),
        ("codex_apple", "need_human", "这个账号是用 Apple 登录的，要人确认", 45.0),
        ("codex_passcode", "need_human", "这个账号是用 Apple 登录的，要人确认", 45.0),
        ("codex_apple_once", "need_human", "这个账号是用 Apple 登录的，要人确认", 17.0),
        ("codex_apple_host", "need_human", "这个账号是用 Apple 登录的，要人确认", 45.0),
        ("codex_apple_picture", "need_human", "这个账号是用 Apple 登录的，要人确认", 45.0),
        ("codex_apple_words", "need_human", "这个账号是用 Apple 登录的，要人确认", 45.0),
        ("codex_apple_there", "need_human", "这个账号是用 Apple 登录的，要人确认", 45.0),
        ("codex_apple_half", "need_human", "这个账号是用 Apple 登录的，要人确认", 45.0),
        ("codex_apple_blind", "need_human", "这个账号是用 Apple 登录的，要人确认", 45.0),
        ("codex_sign_up", "need_human", "OpenAI 没有 alice@icloud.com 这个账号，要设一个密码注册，没有替你注册", 45.0),
        ("codex_other", "need_human", "OpenAI 的这一页是给 bob@example.com 的，不是 alice@icloud.com", 45.0),
        // 网址没有进地址栏的不按回车；打开了三次都还是新标签页的不等到超时
        ("no_paste", "error", "网址粘贴不进浏览器的地址栏", 45.0),
        ("chrome_no_paste", "error", "网址粘贴不进浏览器的地址栏", 45.0),
        ("chrome_nothing", "need_human", "登录页一直没有打开，停在「新标签页」这一页", 90.0),
    ] {
        let r = &j[case];
        let said = r.get("error").or(r.get("detail")).map_or("", |v| v.str());
        assert!(r["status"].str() == status && said.contains(says) && r["secs"].f64() < within, "{case}：{r}");
    }
    // 看着屏幕的模型也许过得去的（stuck）：App 打不开、屏幕读不到、信没找到、验证码不对、认不出的页面。登录不了的、手机不在了的、没装的、要人答的，它也没办法
    let stuck: Vec<&str> = j.obj().iter().filter(|(_, r)| r.get("stuck") == Some(&Value::Bool(true))).map(|(k, _)| k).collect();
    let want = ["never", "unreadable", "codex_wrong_code", "no_paste", "no_link", "half_written", "strange_page"];
    assert_eq!(stuck, [&want[..], &["chrome_no_paste", "chrome_nothing", "gmail_uncopied", "gmail_one_tab"]].concat());

    by_steps(&j);
    // 成没成都一样：没有点在空的、不该点的地方，没有多要一封信、刚读完屏幕就锁屏、按 Home 键或者打开 App，剪贴板里不留登录网址、信里的链接，地址栏、菜单都关上了
    for (case, r) in j.obj().iter() {
        assert_eq!(relay::cols(r, &["missed", "clipboard", "menu"]), list![0, "", ""], "{case}：{r}");
    }
}

/// 脚本没走完，另一个模型看着手机一步一步接着做（ios_step.js；电脑那头是 ios_agent.rs）。每一步 swipt 跑一次脚本；替它拿主意的几步写在
/// tests/ios_script.mjs 的 steps 里
fn by_steps(j: &Value) {
    // 一步一步也从登录页走到了拿到回调网址：两种浏览器、两种邮件，信里是链接的、是验证码的，Google 的。信里那 6 位数字、回调网址不给模型看
    for (case, code) in [
        ("step_mail", "http://localhost:54545/callback?code=good&state=st"),
        ("step_gmail", "http://localhost:54545/callback?code=good&state=st"),
        ("step_codex", "http://localhost:1455/auth/callback?code=good&state=st"),
        ("step_google", "http://localhost:1455/auth/callback?code=good&state=st"),
        ("step_save", "http://localhost:1455/auth/callback?code=good&state=st"),
        ("step_agy", AGY_CODE),
    ] {
        let r = &j[case];
        assert_eq!(relay::cols(r, &["status", "code", "locked"]), list!["ok", code, true], "{case}：{r}");
    }
    let said = |case: &str| j[case]["said"].list().iter().map(|s| s.str().to_string()).collect::<Vec<_>>();
    for case in ["step_mail", "step_gmail"] {
        let link = "拿到了链接里的 6 位数字，已经记下，回到浏览器了：用 type 填（what 是 code，不用写 code）";
        let all = said(case);
        assert!(all.iter().any(|s| s == link) && !all.iter().any(|s| s.contains("123456")), "{case}：{all:?}");
    }

    // 看见的：在前台的是什么、哪个网站、上面有什么（填了的密码只说填了）
    let r = &j["step_password"];
    assert_eq!(relay::cols(r, &["status", "app", "host"]), list!["seen", "browser", "auth.openai.com"], "{r}");
    assert_eq!(
        r["items"].list()[..3],
        [Value::from("Enter your password"), Value::from("Password = •••"), Value::from("Show password")],
        "{r}"
    );
    // 登录网址只说是谁的，state、密码写在屏幕上也不给看
    for case in ["step_hides", "step_hides_words"] {
        let all: Vec<&str> = j[case]["items"].list().iter().map(|s| s.str()).collect();
        for shown in ["claude.ai/…", "Bad request: …", "… is wrong"] {
            assert!(all.contains(&shown), "{case}：{all:?}");
        }
        assert!(!all.iter().any(|s| s.contains("for-tests") || s.contains("code=")), "{case}：{all:?}");
    }
    // 截图一点一个像素，从上到下切成几张：agy 只把 10 KB 以内的交给模型（量过，10240 字节），大的那几张接着切；前后重 20 点
    let cut = |case: &str| {
        let all = j[case]["image"].list();
        let mut y = 20;
        for p in all {
            let (at, size) = (p.at(0).unwrap().str(), p.at(1).unwrap().i64());
            assert_eq!(p.at(2).unwrap().str(), format!("jpeg 375 0,375 {at}"), "{case}");
            let (top, bottom) = at.split_once('-').map(|(a, b)| (a.parse::<i64>().unwrap(), b.parse::<i64>().unwrap())).unwrap();
            assert!(top == y - 20 && size <= 10_000, "{case}：{all:?}");
            y = bottom;
        }
        assert_eq!(y, 667, "{case}：{all:?}");
        all.len()
    };
    assert_eq!((cut("step_point"), cut("step_password")), (2, 7));

    // 打不开 App 的，回主屏幕点它的图标；太靠下的滑上来再点；照位置点的，点中的是那儿的按钮；读不出来的照图上的字
    for (case, last, app, tabs) in [
        ("step_icon", "", "browser", "start"),
        ("step_low", "点了「Need help?」", "browser", "elsewhere"),
        ("step_point", "点了「Continue with email」", "browser", "sent"),
        ("step_picture", "", "browser", "start"),
        ("step_close", "", "browser", "start"),
        ("step_drawn", "点了「Continue」", "browser", "back"),
    ] {
        let r = &j[case];
        let end = said(case).pop().unwrap_or_default();
        assert_eq!((relay::cols(r, &["status", "app", "tabs"]), end.as_str()), (list!["seen", app, tabs], last), "{case}：{r}");
    }
    assert!(said("step_icon")[0].starts_with("没有做成：打开 App 试了 3 次都没成："), "{:?}", said("step_icon"));
    // 有关闭按钮的不算还在加载：不在每一步上等满 9 秒
    assert!(j["step_close"]["secs"].f64() < 25.0, "{}", j["step_close"]);
    assert_eq!(j["step_picture"]["items"], list!["Back", "Search or enter website name", "refresh", "Tabs"]);

    // 不许做的不做，说清楚为什么，手机还在原来那一页（最后一次点错由 missed 看着）
    let (way, use_less) = ("没有点：只用邮箱收验证码登录，不用别的方式", "没有点：登录用不着它");
    let theirs = "没有点：这一页是给 bob@example.com 的，不是要登录的账号";
    let mail = "没有点：在邮件里只能找信、打开信、返回";
    let letter = "没有点：信打开着的时候只能点左上角返回；信里的链接用 mail_link";
    for (case, refused, tabs) in [
        ("no_other_way", vec![way, way, way], "signin"),
        ("no_decline", vec![use_less], "consent"),
        ("no_cookies", vec!["没有点：问 cookie 的选 Reject"], "consent"),
        ("no_others", vec!["没有点：那是别的账号，不是要登录的这一个", use_less], "google"),
        ("no_elsewhere", vec!["没有填：这一页是 news.example.com 的，只在登录页上填", "没有按：只在登录页上按回车"], "elsewhere"),
        ("no_password", vec!["没有填：没有可以填的", use_less], "password"),
        ("no_google_password", vec!["没有填：这一页是 accounts.google.com 的，只在登录页上填"], "secret"),
        ("no_sign_up", vec!["没有填：这一页是要注册新账号，不是登录"], "sign_up"),
        ("no_consent", vec![theirs], "native"),
        ("no_consent_above", vec![theirs], "share"),
        ("no_consent_edge", vec![theirs], "share"),
        ("no_consent_trait", vec![theirs], "share"),
        ("no_consent_drawn", vec!["没有点：这一页读不全，图上看不到是给哪个账号的，不能替人同意"], "allow"),
        (
            "no_mail",
            vec![
                "没有点：屏幕已经变了，要点的那个不在了",
                "没有点：信里的链接不能直接点；登录的那封信打开以后用 mail_link",
                "没有点：这里点不出什么",
                mail,
                mail,
                "没有填：只在浏览器里的登录页上填",
                "没有按：只在登录页上按回车",
            ],
            "start",
        ),
        ("no_gmail_bar", vec![mail, "没有点：这里没有字，看不出是什么", letter, letter], "start"),
        ("no_home", vec!["没有点：主屏幕上只能点浏览器、邮件的图标"], "start"),
        (
            "no_other_app",
            vec![
                "没有点：现在在前台的不是浏览器，也不是邮件：用 open 回去",
                "没有填：只在浏览器里的登录页上填",
                "没有按：只在登录页上按回车",
                "没有滑：在前台的不是浏览器，也不是邮件",
            ],
            "start",
        ),
        ("no_yes", vec!["没有点：系统、浏览器问的，只能选不同意的那个"], "signin"),
        ("no_app", vec!["手机上没有装它"], "start"),
    ] {
        let all = said(case);
        let no: Vec<&str> =
            all.iter().map(String::as_str).filter(|s| s.starts_with("没有") || s.starts_with("手机上没有")).collect();
        assert_eq!((no, j[case]["tabs"].str()), (refused, tabs), "{case}：{}", j[case]);
    }

    // 到此为止的：要人来的（人机验证只画在图上也认得出来）、登录不了的（登录的是别人，点授权以前就看出来）、手机不在了的
    for (case, status, says, tabs) in [
        ("over_robot", "need_human", "登录页出现了人机验证", "robot"),
        ("over_question", "need_human", "手机上有一个系统的提问挡着：「“Maps”", "start"),
        ("over_drawn_came", "need_human", "登录页出现了人机验证", "robot"),
        ("over_puzzle_came", "need_human", "登录页出现了人机验证", "puzzle"),
        ("over_puzzle_enter", "need_human", "登录页出现了人机验证", "puzzle"),
        ("over_question_came", "need_human", "手机上有一个系统的提问挡着：「“Maps”", "signin"),
        ("over_account", "error", "手机浏览器当前登录的是 bob@example.com，不是 alice@icloud.com", "consent"),
        ("over_seen", "error", "手机浏览器当前登录的是 bob@example.com，不是 alice@icloud.com", "consent"),
        ("over_tapped", "error", "手机浏览器当前登录的是 bob@example.com，不是 alice@icloud.com", "consent"),
        ("over_tapped_trait", "error", "手机浏览器当前登录的是 bob@example.com，不是 alice@icloud.com", "consent"),
        ("over_plan", "error", "这个 Claude 账号没有能用 Claude Code 的套餐", "plan"),
        ("over_apple", "need_human", "这个账号是用 Apple 登录的，要人确认", "apple"),
        ("over_apple_sheet", "need_human", "这个账号是用 Apple 登录的，要人确认", "elsewhere"),
        ("over_gone", "error", "the device is not connected", "start"),
    ] {
        let r = &j[case];
        let why = r.get("error").or(r.get("detail")).map_or("", |v| v.str());
        assert!(r["status"].str() == status && why.starts_with(says) && r["tabs"].str() == tabs, "{case}：{r}");
        assert!(r.get("stuck").is_none_or(|v| *v == Value::Bool(false)), "{case}：{r}");
    }
}

// ---- 模拟器里真的 App ----

const BUNDLE: &str = "com.cca.remote";

/// 开着的模拟器（UDID）
fn booted() -> Vec<String> {
    let mut cmd = Cmd::new("xcrun");
    cmd.args(["simctl", "list", "devices", "booted", "-j"]).env_inherit().stderr(Stdio::Null);
    let doc = cmd.output().ok().and_then(|r| json::parse(&r.out()).ok());
    let Some(devices) = doc.as_ref().and_then(|d| d.get("devices")) else { return Vec::new() };
    devices.obj().values().flat_map(|ds| ds.list().iter().map(|d| d["udid"].str().to_string())).collect()
}

/// 用哪台模拟器：ios/test.sh 建的那台（UDID 记在 ios/build/simulator），没开着就开。开着要占几 GB 内存（里面的系统几百个进程），
/// 别一直开着（2026-11-29 维护者）：这个模块的用例都跑完再关掉，CCA_IOS_SIM_KEEP=1 时留着（接着再跑省得再开）。
/// CCA_IOS_SIM_UDID 换一台：要自己开着，用完也不关。没有能用的（没跑过 ios/test.sh、指的那台没开着）时 None
fn simulator(t: &mut Ctx) -> Option<String> {
    if let Some(u) = std::env::var("CCA_IOS_SIM_UDID").ok().filter(|u| !u.is_empty()) {
        return booted().contains(&u).then_some(u);
    }
    let udid = fsx::try_read_text(harness::repo().join("ios").join("build").join("simulator"))?.trim().to_string();
    // 几个用例共用一次开机：关掉的事只登记一次，先登记再开（开到一半超时了也关）
    static SHUT: AtomicBool = AtomicBool::new(false);
    if std::env::var("CCA_IOS_SIM_KEEP").ok().as_deref() != Some("1") && !SHUT.swap(true, Ordering::SeqCst) {
        let stop = udid.clone();
        t.defer_module(move || {
            simctl(&["shutdown", &stop]);
        });
    }
    if !booted().contains(&udid) {
        let mut cmd = Cmd::new("xcrun");
        cmd.args(["simctl", "bootstatus", &udid, "-b"]).env_inherit().stdout(Stdio::Null).stderr(Stdio::Null).timeout(secs(300));
        assert!(cmd.output().is_ok_and(|r| r.status.success()), "开不了模拟器 {udid}");
    }
    Some(udid)
}

/// 模拟器里的几个用例用哪台（[`simulator`]）：没带 CCA_IOS_SIM=1、没有能用的就跳过
fn needs_sim(t: &mut Ctx) -> String {
    if std::env::var("CCA_IOS_SIM").ok().as_deref() != Some("1") {
        t.skip("模拟器里的端到端要先跑 bash ios/test.sh（建好模拟器、编好 App），再带 CCA_IOS_SIM=1");
    }
    match simulator(t) {
        Some(udid) => udid,
        None => t.skip("没有能用的模拟器：先跑 bash ios/test.sh（CCA_IOS_SIM_UDID 指的那台要开着）"),
    }
}

/// xcrun simctl 的一条命令（不管成不成）
fn simctl(args: &[&str]) -> bool {
    let mut cmd = Cmd::new("xcrun");
    cmd.arg("simctl").args(args).env_inherit().stdout(Stdio::Null).stderr(Stdio::Null).timeout(secs(120));
    cmd.output().is_ok_and(|r| r.status.success())
}

/// 模拟器里真的 App（调试版，ios/test.sh 编、装的那一份）：扫 cca remote pair --web 给的链接配对（启动参数代替点界面，
/// 见 ios/App/TestDriver.swift）、列出 box 上的会话、接入、敲键，box 上的会话收到；拖着翻页（滚轮、方向键）；截几张接着真会话的终端
fn in_the_simulator(t: &mut Ctx) {
    let udid = needs_sim(t);
    // 服务器接着假的推送网关（kit::apnsfake）：App 登记推送、会话里的通知也推一份
    let gw = Gateway::start(&t.tmp("cca-push-"), Knobs::default());
    let push = vec!["--push".to_string(), gw.url(), "--push-pin".to_string(), gw.pin.clone()];
    let fx = Base::with(t, true, move |_| push);
    let a = fx.device("box");
    fx.machines(&[&a]);
    let token = Gateway::token("dd");
    let ios = harness::repo().join("ios").join("build");
    let app = sim_app();
    // 每次重新装：上一次的配对表、钥匙串都不留（App 第一次打开时清钥匙串）
    simctl(&["terminate", &udid, BUNDLE]);
    simctl(&["uninstall", &udid, BUNDLE]);
    assert!(simctl(&["install", &udid, &text(&app)]), "装不上 {}", app.display());
    let stop = udid.clone();
    t.defer(move || {
        simctl(&["terminate", &stop, BUNDLE]);
    });
    let mut h = relay::session(&a, Device::KEY, "alice", &[]);
    let (mut p, link) = show(&a);
    let mut cmd = Cmd::new("xcrun");
    cmd.args(["simctl", "launch", "--console-pty", "--terminate-running-process", &udid, BUNDLE]);
    cmd.args([
        "-test-pair",
        &link,
        "-test-attach",
        "-test-type",
        "say from-the-iphone",
        "-test-keys",
        "-test-note",
        "-test-wheel",
        "-test-swipe",
        "-test-sizes",
        "-test-push-only",
        "-test-glance",
        "-test-leave",
    ]);
    cmd.args(["-test-push-token", &token]);
    cmd.env_inherit().stdin(Stdio::Null).stdout(Stdio::Piped).stderr(Stdio::Null);
    let mut child = cmd.spawn().unwrap_or_else(|e| panic!("{e}"));
    let lines = app_lines(child.stdout.take().expect("管道"));
    // 等 App 说某一句：先到的、还没问到的几句留着（登记推送的那一句和接入的几句谁先谁后不一定）
    let (mut seen, mut unread) = (Vec::new(), Vec::<String>::new());
    let mut said = |word: &str| -> String {
        if let Some(i) = unread.iter().position(|l| l.starts_with(word)) {
            return unread.remove(i);
        }
        let end = Instant::now() + secs(90);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match lines.recv_timeout(left) {
                Ok(line) => {
                    seen.push(line.clone());
                    if line.starts_with(word) {
                        return line;
                    }
                    if format!(" {line}").contains(" fail") || line.starts_with("state closed") {
                        break;
                    }
                    unread.push(line);
                }
                Err(RecvTimeoutError::Timeout) => break,
                Err(RecvTimeoutError::Disconnected) => break,
            }
        }
        panic!("App 没说「{word}」：{seen:?}");
    };
    let pid = said("pair ok ").trim_start_matches("pair ok ").to_string();
    assert_eq!(p.wait(secs(60)), 0);
    // box 放上来账号的状态（alice：5 小时用了 40%、本周 41%）：App 取到以后写给小组件（ios/Glance），像小组件那样读得到
    relay::signed_in(&a, 40, fleet::now().floor() + 3600.0);
    relay::publish(&a);
    let peers = relay::peers(&a);
    let rows: Vec<Value> = peers.obj().values().map(|r| relay::cols(r, &["name", "web"])).collect();
    assert_eq!(rows, [list!["我的 iPhone", true]]);
    // 通知扩展那样读（只在共用的钥匙串分组里找）：正好这个配对的一把通知密钥
    assert_eq!(said("keys "), format!("keys 1 {pid}"));
    assert_eq!(said("glance "), "glance 1 claude:alice:5h=40,周=41");
    // 在服务器上登记了推送：测试给的令牌，模拟器用的是开发环境的推送服务；「已关闭的会话也推送」关着（-test-push-only）：只推开着的
    let reg = said("push ");
    // 额度的通知默认开着：新的服务器认（usage）
    assert!(reg.ends_with(" ok only usage"), "{reg}");
    let guests = remote(&fx.d)["guests"].clone();
    let regs: Vec<Value> = guests.obj().values().map(|g| relay::cols(&g["push"], &["token", "env"])).collect();
    assert_eq!(regs, [list![&token, "sandbox"]], "{guests}");
    let sid = said("session ").trim_start_matches("session ").to_string();
    let mark = h.mark();
    said("state open");
    // 开了这个会话：登记跟着改成只推它（推送那一段要它）
    wait_for("登记里只推开着的会话", secs(30), || {
        remote(&fx.d)["guests"].obj().values().any(|g| g.get("push").and_then(|p| p.get("sids")) == Some(&list![&sid]))
    });
    // App 说自己能缩放：一接上会话就照手机排（列数是手机的；行数是两边都画得下的），App 的终端也照它排
    let re = regex::Regex::new(r"<size (\d+) (\d+)>").expect("正则");
    let end = h.expect_since(r"<size \d+ (\d|[0-7]\d)>", mark);
    let got = String::from_utf8_lossy(&h.out()[mark..end]).into_owned();
    let last = re.captures_iter(&got).last().expect("会话改了大小");
    said(&format!("shown {} {}", &last[2], &last[1]));
    said("typed");
    h.expect("<from-the-iphone>"); // box 上的会话收到了手机上敲的

    // 按键条、「快捷键」菜单（-test-keys）：会话没开 kitty 键盘协议时是传统的写法，box 上的会话的终端把收到的回显出来
    // （ESC 回显成 ^[）：Esc、⇧Tab（CSI Z）、/、↑（CSI A）、选模型（Claude Code 的 Alt+P：ESC p），换行（Ctrl+J：LF）把这一行交出去。
    // App 敲完那一行接着就按，不等会话回话（真的终端里也一样）：会话回的「<from-the-iphone>」那一行可能夹在这几个键的回显中间，先去掉它再认
    let e = r"(?:\^\[|\x1b)";
    said("keys legacy");
    h.expect_apart(&format!(r"{e}{e}\[Z/{e}\[A{e}p\r?\n"), mark, r"<from-the-iphone>\r*\n");
    // 手机上敲 kitty：会话开了 kitty 键盘协议（像 Claude Code、Codex 那样），同样的键照协议写，换行是 Ctrl+J 的 CSI u。最后是按键条上的
    // 回车（「一直显示按键条」：接着键盘时没有，App 收起键盘以后才点得到；只要了消除歧义时回车照旧是 CR）：这一行交出去了，终端回显一个换行。
    // 收起键盘以后终端高了，会话照手机改一次大小（手机最后打的字）：假客户端说的那一行 <size …> 和回车的回显谁先谁后不一定，先去掉它再认
    h.expect("<kitty>");
    said("keys kitty");
    h.expect_apart(&format!(r"{e}\[27u{e}\[9;2u{e}\[106;5u[\r\n]"), 0, r"<size \d+ \d+>\r*\n");
    let mark = h.mark();

    // 会话里的钩子推一条通知：App 弹出来（调试版交给 TestDriver 说出来，不真的弹）；来自哪台机器是 App 自己写在副标题开头的
    h.send(format!("run {} remote-notify --title 做完了 --subtitle alice 第一行回复\n", relay::helper(&a).display()));
    let note = said("note ");
    assert!(note.starts_with("note 做完了|来自「") && note.ends_with("」 · alice|第一行回复"), "{note}");
    // 会话开了鼠标上报（像 Claude Code 的全屏界面）：手指往下拖三行是三格往上的滚轮（SGR 64），box 上的终端把它回显出来
    // 这边打了字（box 上的终端）：会话又照 box 上的终端排，App 缩小了画
    h.send(b"mouse\n");
    h.expect_since("<size 24 80>", mark);
    said("shown 80 24");
    said("wheel");
    let wheel_at = h.expect_since(r"(\^\[|\x1b)\[<64;\d+;\d+M(\^\[|\x1b)\[<64;\d+;\d+M(\^\[|\x1b)\[<64;\d+;\d+M", mark);
    std::thread::sleep(Duration::from_millis(1500));
    // 滚轮不算打字：会话的大小没跟着手机变
    assert!(!has(&h.out()[wheel_at..], "<size"), "{:?}", String::from_utf8_lossy(&h.out()[wheel_at..]));
    let shots = ios.join("shots");
    let _ = std::fs::create_dir_all(&shots);
    simctl(&["io", &udid, "screenshot", &text(&shots.join("e2e-terminal.png"))]);
    // 手指拖着、会话里的程序自己翻页（-test-swipe，docs/dev/ios.md「滚动」）：假的客户端的 scroll 照收到的滚轮翻、每次整块重画
    // （像 Claude Code 的全屏界面）；App 照节奏发滚轮、拿传回来的几帧拼成一条跟着手指走，松手以后照惯性滑、停在整行上。
    // App 认出来的翻了几行和客户端那头翻到的一样，盖着的那一层用上了。截图：ios/build/shots/e2e-swipe-1.png（松手的那一刻）、-2（停稳以后），
    // 拖普通屏幕上的两种窗口的是 e2e-swipe-btw.png、-pane.png，App 说的那几句在 e2e-swipe.txt
    h.send(b"\nscroll 200\n");
    let num = |line: &str, word: &str| -> i64 {
        let words: Vec<&str> = line.split_whitespace().collect();
        let at = if word.is_empty() { Some(0) } else { words.iter().position(|w| *w == word) };
        at.and_then(|i| words.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{line}"))
    };
    // 手指带着走时画面往回退得最多的几行（back，小数）
    let back_of = |line: &str| -> f64 {
        let words: Vec<&str> = line.split_whitespace().collect();
        let at = words.iter().position(|w| *w == "back");
        at.and_then(|i| words.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{line}"))
    };
    let swiped = said("swiped ");
    let lines = num(&swiped, "");
    // 盖着的那一层用的是 SwiftTerm 自己画好的那几帧（TapLayer），没有另外再画（rendered）；手指按着、惯性带着时画面不往回退
    assert!(lines >= 12 && num(&swiped, "veil") > 0 && num(&swiped, "rendered") == 0 && back_of(&swiped) <= 0.25, "{swiped}");
    let back = h.mark();
    h.send(b"q");
    h.expect_since(&format!("<scrolled {lines}>"), back);
    // 同样收滚轮、画面晚 80 毫秒传回来（像隔着网络）：认出过会挪的那一块，一按下就盖上；拖着的时候盖着的那一层一直跟着手指（手指带着走的
    // 几帧里没跟上的不到 5%：没拼上的几行先空着），停在惯性停下的那一行（rest），那头也翻到那儿
    let back = h.mark();
    h.send(b"scroll 200 lag=80\n");
    let lagged = said("swiped ");
    let far = num(&lagged, "");
    assert!(
        far >= 24
            && num(&lagged, "veil") > 0
            && num(&lagged, "rendered") == 0
            && num(&lagged, "behind") * 20 <= num(&lagged, "follow")
            && back_of(&lagged) <= 0.25
            && num(&lagged, "rest") == far,
        "{lagged}"
    );
    h.send(b"q");
    h.expect_since(&format!("<scrolled {far}>"), back);
    // 像 less 那样收方向键的（不开鼠标上报），只比一屏多 9 行：甩到顶，停在那头翻到的第 9 行；再甩回最下面。方向键算打字：App 先打一个
    // 空格，会话照手机排了再拖
    let back = h.mark();
    h.send(b"scroll +9 keys\n");
    let top = said("swiped ");
    assert_eq!(num(&top, ""), 9, "{top}");
    let bottom = said("swiped ");
    assert_eq!(num(&bottom, ""), -9, "{bottom}");
    h.send(b"q");
    h.expect_since("<scrolled 0>", back);
    // 普通屏幕上自己滚的一块（不进备用屏幕、不开鼠标上报，会话以前的输出还在终端的回滚里）：拖的是它，不是回滚。像 Claude Code 的 /btw 那样
    // 一下方向键翻 3 行的，像评审的窗口那样一下翻几行写在修饰里的（画面晚 80 毫秒）；App 又各先打一个空格，会话照手机排
    let mut blocks = Vec::new();
    for (look, step) in [("80 btw", 3), ("80 pane lag=80", 1)] {
        let back = h.mark();
        h.send(format!("scroll {look}\n"));
        let line = said("swiped ");
        let far = num(&line, "");
        assert!(
            far >= 12
                && far % step == 0
                && num(&line, "veil") > 0
                && num(&line, "rendered") == 0
                && back_of(&line) <= 0.25
                && num(&line, "rest") == far,
            "{look}: {line}"
        );
        h.send(b"q");
        h.expect_since(&format!("<scrolled {far}>"), back);
        blocks.push(line);
    }
    let app_tmp = app_data(&udid).join("tmp");
    for n in ["1", "2", "btw", "pane"] {
        let _ = std::fs::copy(app_tmp.join(format!("swipe-{n}.png")), shots.join(format!("e2e-swipe-{n}.png")));
    }
    fsx::write(shots.join("e2e-swipe.txt"), format!("{swiped}\n{lagged}\n{top}\n{bottom}\n{}\n", blocks.join("\n")));
    // 同一条通知也推了一份（宿主不知道手机在不在前台）：推送服务收到的那一份放进 App 的临时目录，App 像通知扩展那样解开
    let pushed = gw.sandbox.wait_seen(1, secs(30)).remove(0);
    assert_eq!(pushed.token(), token);
    let tmp = app_data(&udid).join("tmp");
    let _ = std::fs::create_dir_all(&tmp);
    fsx::write(tmp.join("pushed.part"), &pushed.body);
    std::fs::rename(tmp.join("pushed.part"), tmp.join("pushed.json")).unwrap_or_else(|e| panic!("{e}"));
    let card = said("pushed ");
    assert!(card.starts_with("pushed 做完了|来自「") && card.ends_with(&format!("」 · alice|第一行回复|{sid}")), "{card}");

    // 返回会话列表（-test-leave：像点了左上角的返回）就断开，App 不再留着接着的终端（2026-11-29 维护者定的：离开终端就断开）：
    // 接着时服务器数的接入里算着这台手机，返回以后没有了（App 等服务器看到了才再查列表，不把自己算成「另有 1 处接入」）；
    // 只推开着的会话（-test-push-only）：登记跟着改成一个都不推。会话在 box 上照常运行
    assert_eq!(said("attached viewers "), "attached viewers 1");
    said("left ok");
    assert_eq!(said("left viewers "), "left viewers 0");
    wait_for("登记里一个会话都不推", secs(30), || {
        remote(&fx.d)["guests"].obj().values().any(|g| g.get("push").and_then(|p| p.get("sids")) == Some(&list![]))
    });
    h.send(b"say still-here\n");
    h.expect("<still-here>");
    let _ = child.stop();
    drop(fx);
}

/// 装进模拟器的 App：ios/test.sh 编的调试版（ios/build/dd 里）。CCA_IOS_SIM_DD 换一个派生数据目录（自己编的：xcodebuild 带 -derivedDataPath）
fn sim_app() -> PathBuf {
    let dd = match std::env::var("CCA_IOS_SIM_DD") {
        Ok(d) if !d.is_empty() => PathBuf::from(d),
        _ => harness::repo().join("ios").join("build").join("dd"),
    };
    dd.join("Build").join("Products").join("Debug-iphonesimulator").join("cca.app")
}

/// 模拟器里切到别的 App（设置）再回来（docs/dev/ios.md「切到后台再回来」）。App 用 -test-watch 说它看到的（ios/App/TestDriver.swift）：
/// 1. 离开 20 秒：还在 App 向系统多要的那一会儿里（30 秒上下，这期间照常收发、心跳照说）。回来时连接还接着，不重新接
///    （以前切走几秒 App 就被挂起，回来总要重新接一遍）
/// 2. 离开 110 秒：多要的那一会儿用完以后挂起了，挂起时系统收走了连接（模拟器里实测：挂起十几秒回来就没了），也过了宿主断开的
///    一分钟（DEAD_AFTER）。回来马上重新接上
///
/// 3. 在后台被系统关掉以后再打开（-test-restore）：照场景里记着的接上正看着的那个终端
/// 4. 被系统关掉以后先点了小组件的链接再打开（-test-open）：照用户点的，不接回记着的终端
///
/// 每次回来以后敲的字 box 上的会话都收到了；1、2 回来一秒多截一张、接上了再截一张（ios/build/shots/e2e-back-离开几秒[-open].png）：
/// 重新接上的那几秒终端上面不说断了，接上以后是重放的画面、没叠在原来的上面
fn back_from_the_background(t: &mut Ctx) {
    let udid = needs_sim(t);
    let fx = Base::with(t, true, |_| Vec::new());
    let a = fx.device("box");
    fx.machines(&[&a]);
    let app = sim_app();
    // 「设置」开着的话（上一次留下的）先关掉：App 要在前台起来
    simctl(&["terminate", &udid, SETTINGS]);
    simctl(&["terminate", &udid, BUNDLE]);
    simctl(&["uninstall", &udid, BUNDLE]);
    assert!(simctl(&["install", &udid, &text(&app)]), "装不上 {}", app.display());
    let stop = udid.clone();
    t.defer(move || {
        simctl(&["terminate", &stop, BUNDLE]);
        simctl(&["terminate", &stop, SETTINGS]);
    });
    let mut h = relay::session(&a, Device::KEY, "alice", &[]);
    let (mut p, link) = show(&a);
    let mut cmd = Cmd::new("xcrun");
    cmd.args(["simctl", "launch", "--console-pty", "--terminate-running-process", &udid, BUNDLE]);
    // -test-note：会话里的通知不真的弹（不然头一条通知要问通知的权限，系统的那一问弹着时 App 一直是 inactive，回到前台也到不了 active）
    cmd.args(["-test-pair", &link, "-test-attach", "-test-note", "-test-watch", "-test-again", "say back-again"]);
    cmd.env_inherit().stdin(Stdio::Null).stdout(Stdio::Piped).stderr(Stdio::Null);
    let mut child = cmd.spawn().unwrap_or_else(|e| panic!("{e}"));
    let mut app_says = Says::new(app_lines(child.stdout.take().expect("管道")));
    app_says.wait("pair ok ", 90);
    assert_eq!(p.wait(secs(60)), 0);
    let sid = app_says.wait("session ", 90).trim_start_matches("session ").to_string();
    app_says.wait("state open", 90);
    let shots = harness::repo().join("ios").join("build").join("shots");
    let _ = std::fs::create_dir_all(&shots);
    for (away, again) in [(20, false), (110, true)] {
        let mark = h.mark();
        assert!(simctl(&["launch", &udid, SETTINGS]), "开不了设置");
        // App 向系统多要了一会儿（beginBackgroundTask）：还能在后台运行几秒
        let bg = app_says.wait("phase background ", 30);
        let left: f64 = bg.trim_start_matches("phase background ").parse().unwrap_or(f64::MAX);
        assert!(left > 0.0 && left < 600.0, "切到后台时没向系统多要一会儿：{bg}");
        std::thread::sleep(secs(away));
        let from = app_says.seen.len();
        assert!(simctl(&["launch", &udid, BUNDLE]), "回不到 App");
        let active = app_says.wait("phase active ", 30);
        let stopped: f64 = active.trim_start_matches("phase active ").parse().unwrap_or(0.0);
        if again {
            // 在后台挂起过（模拟器也照真机那样挂起切走的 App）：停了的那一段比 App 多要的那一会儿以后剩下的还长。还在那一会儿里时
            // 不查：后台的定时器系统会攒着一起触发（模拟器里实测停过 9 秒），连接不受影响
            assert!(stopped >= away as f64 - left - 10.0, "在后台没挂起：{active}（{bg}）");
        }
        std::thread::sleep(Duration::from_millis(1200));
        simctl(&["io", &udid, "screenshot", &text(&shots.join(format!("e2e-back-{away}.png")))]);
        let back = app_says.wait("back ", 90);
        assert!(back.starts_with("back open "), "{back}：{:?}", &app_says.seen[from..]);
        app_says.wait("typed again", 30);
        h.expect_since("<back-again>", mark);
        std::thread::sleep(Duration::from_millis(800));
        simctl(&["io", &udid, "screenshot", &text(&shots.join(format!("e2e-back-{away}-open.png")))]);
        let retried = app_says.seen[from..].iter().any(|l| l == "state retrying");
        if again {
            // 宿主早断开了：回来以后重新接上
            assert!(retried, "离开 {away} 秒回来没有重新接：{:?}", &app_says.seen[from..]);
        } else {
            assert!(!retried, "离开 {away} 秒回来重新接了：{:?}", &app_says.seen[from..]);
            // 在后台时也听得到宿主（它闲着时每 20 秒说一声）：回来时多久没听到对面比 Attachment.quietFor（25 秒）短。3.8.0 和以前的
            // 宿主从来没说过（辅助程序的 Tunnel::send 封不出空的记录），会话闲着时这里是二十几秒，过了 25 秒就当成断了重新接
            let wake = app_says.seen[from..].iter().find_map(|l| l.strip_prefix("link wake ")).and_then(|s| s.parse::<f64>().ok());
            assert!(wake.is_some_and(|w| w < 25.0), "回来时好一阵没听到宿主：{:?}", &app_says.seen[from..]);
        }
    }
    // 3. 在后台被系统关掉（内存紧张时；用户自己划掉的不算）以后再打开：照场景里记着的（正看着的终端）接上、显示出来
    assert!(simctl(&["launch", &udid, SETTINGS]), "开不了设置");
    app_says.wait("phase background ", 30);
    std::thread::sleep(secs(3));
    simctl(&["terminate", &udid, BUNDLE]);
    let _ = child.stop();
    let mark = h.mark();
    let mut cmd = Cmd::new("xcrun");
    cmd.args(["simctl", "launch", "--console-pty", &udid, BUNDLE]);
    cmd.args(["-test-restore", "-test-note", "-test-watch", "-test-type", "say restored"]);
    cmd.env_inherit().stdin(Stdio::Null).stdout(Stdio::Piped).stderr(Stdio::Null);
    let mut child = cmd.spawn().unwrap_or_else(|e| panic!("{e}"));
    let mut app_says = Says::new(app_lines(child.stdout.take().expect("管道")));
    assert_eq!(app_says.wait("restored ", 90), format!("restored {sid}"));
    app_says.wait("state open", 90);
    app_says.wait("typed", 30);
    h.expect_since("<restored>", mark);
    // 4. 接回的那个正看着时又被系统关掉，再打开时先点了小组件的链接：照用户点的（总览），不接回记着的终端
    assert!(simctl(&["launch", &udid, SETTINGS]), "开不了设置");
    app_says.wait("phase background ", 30);
    std::thread::sleep(secs(3));
    simctl(&["terminate", &udid, BUNDLE]);
    let _ = child.stop();
    let mut cmd = Cmd::new("xcrun");
    cmd.args(["simctl", "launch", "--console-pty", &udid, BUNDLE]);
    cmd.args(["-test-open", "cca-remote://overview?t=claude", "-test-note", "-test-watch"]);
    cmd.env_inherit().stdin(Stdio::Null).stdout(Stdio::Piped).stderr(Stdio::Null);
    let mut child = cmd.spawn().unwrap_or_else(|e| panic!("{e}"));
    let mut app_says = Says::new(app_lines(child.stdout.take().expect("管道")));
    assert_eq!(app_says.wait("opened ", 90), "opened none");
    let _ = child.stop();
    drop(fx);
}

/// 模拟器里的「设置」：切到它就是把 App 切到后台
const SETTINGS: &str = "com.apple.Preferences";

/// 没配对过电脑的 App 打开别人共享会话的链接（docs/dev/remote.md「会话共享」；box 那一头是 `phone::SharedOut`）：只列得出那一个会话、接得进去，
/// 看得到画面，敲的字到不了会话；box 停止共享，App 马上断开（不是一直重新接）。截图：ios/build/shots/e2e-shared.png（看着的时候）、
/// e2e-shared-over.png（停止共享以后）
fn a_shared_session_in_the_simulator(t: &mut Ctx) {
    let udid = needs_sim(t);
    let fx = Base::with(t, true, |_| Vec::new());
    let a = fx.device("box");
    fx.machines(&[&a]);
    let mut out = phone::SharedOut::new(&a);
    let args = ["-test-pair", &out.link, "-test-attach", "-test-note", "-test-watch", "-test-type", "say sneaky"];
    let (mut child, mut app_says) = fresh_app(t, &udid, &args);
    app_says.wait("pair ok ", 90);
    assert_eq!(app_says.wait("session ", 90), format!("session {}", out.sid));
    app_says.wait("state open", 90);
    app_says.wait("typed", 30);
    out.watched_by("我的 iPhone");
    sim_shot(&udid, "e2e-shared.png");
    out.stop();
    assert_eq!(app_says.wait("state closed", 30), "state closed unshared");
    sim_shot(&udid, "e2e-shared-over.png");
    let _ = child.stop();
    out.end();
}

/// 没写文件夹的模板在真的 App 里起一个会话（docs/dev/launch.md「在哪个文件夹里启动」；box 那一头是 `phone::ProjectOut`）：配对，box 让它远程启动
/// 以后问能选哪些项目、选一个、启动，接进去看得到画面；敲的字到了新会话，它就开在选的那个文件夹里；box 结束了它，App 也知道。
/// 截图：ios/build/shots/e2e-launch.png（刚起的会话）
fn a_launch_in_the_simulator(t: &mut Ctx) {
    let udid = needs_sim(t);
    let fx = Base::with(t, true, |_| Vec::new());
    let a = fx.device("box");
    fx.machines(&[&a]);
    let mut out = phone::ProjectOut::new(&a);
    let (mut p, link) = show(&a);
    let (dir, say) = (phone::ProjectOut::DIR, phone::ProjectOut::SAY);
    let args = ["-test-pair", &link, "-test-launch", &out.tid, "-test-dir", dir, "-test-type", say, "-test-note", "-test-watch"];
    let (mut child, mut app_says) = fresh_app(t, &udid, &args);
    let pid = app_says.wait("pair ok ", 90).trim_start_matches("pair ok ").to_string();
    assert_eq!(p.wait(secs(60)), 0);
    out.allow(&pid);
    assert_eq!(app_says.wait("launch projects ", 90), "launch projects 3", "授权目录和它里面的两个");
    let sid = app_says.wait("launch ok ", 60).trim_start_matches("launch ok ").to_string();
    app_says.wait("state open", 60);
    app_says.wait("typed", 30);
    out.started(&sid);
    sim_shot(&udid, "e2e-launch.png");
    out.stop(&sid);
    assert_eq!(app_says.wait("state closed", 30), "state closed ended");
    let _ = child.stop();
    out.end(&pid);
}

/// 定时任务在真的 App 里走一遍（docs/dev/schedule.md「手机上」；box 那一头是 `phone::PlanOut`）：配对，box 让它远程管理、远程启动以后，App 自己要到那台
/// 电脑的定时任务，照会话模板加一个、现在就跑、点开那一次看它说了什么、合并；改了要说的话再跑一次，这次的不要（电脑上的 cca 先问），删掉任务。
/// 截图：ios/build/shots/e2e-schedule.png（改动还没定的那一次运行的详情）
fn a_schedule_in_the_simulator(t: &mut Ctx) {
    let udid = needs_sim(t);
    let fx = Base::with(t, true, |_| Vec::new());
    let mut a = fx.device("box");
    fx.machines(&[&a]);
    let mut out = phone::PlanOut::new(&mut a);
    let (mut p, link) = show(&a);
    let (first, then) = (phone::PlanOut::FIRST, phone::PlanOut::THEN);
    let args = ["-test-pair", &link, "-test-schedule", &out.tid, "-test-line", first, "-test-then", then];
    let (mut child, mut app_says) = fresh_app(t, &udid, &args);
    let pid = app_says.wait("pair ok ", 90).trim_start_matches("pair ok ").to_string();
    assert_eq!(p.wait(secs(60)), 0);
    out.allow(&a, &pid);
    out.walk(&a, &mut || app_says.wait("schedule ", 150), &|| sim_shot(&udid, "e2e-schedule.png"));
    let _ = child.stop();
    out.end(&a, &pid);
}

/// 重新装上 App（上一次的配对表、钥匙串都不留），带着这几个参数打开（ios/App/TestDriver.swift）：它说的那几行。这个用例完了停掉它
fn fresh_app(t: &mut Ctx, udid: &str, args: &[&str]) -> (Child, Says) {
    let app = sim_app();
    simctl(&["terminate", udid, BUNDLE]);
    simctl(&["uninstall", udid, BUNDLE]);
    assert!(simctl(&["install", udid, &text(&app)]), "装不上 {}", app.display());
    let stop = udid.to_string();
    t.defer(move || {
        simctl(&["terminate", &stop, BUNDLE]);
    });
    let mut cmd = Cmd::new("xcrun");
    cmd.args(["simctl", "launch", "--console-pty", "--terminate-running-process", udid, BUNDLE]).args(args);
    cmd.env_inherit().stdin(Stdio::Null).stdout(Stdio::Piped).stderr(Stdio::Null);
    let mut child = cmd.spawn().unwrap_or_else(|e| panic!("{e}"));
    let says = Says::new(app_lines(child.stdout.take().expect("管道")));
    (child, says)
}

/// 等画面停稳，截一张放进 ios/build/shots/
fn sim_shot(udid: &str, name: &str) {
    let shots = harness::repo().join("ios").join("build").join("shots");
    let _ = std::fs::create_dir_all(&shots);
    std::thread::sleep(Duration::from_millis(1500));
    simctl(&["io", udid, "screenshot", &text(&shots.join(name))]);
}

/// App 说的那几行（app_lines）：等某一句（先到的、还没问到的留着）；全都记在 seen 里
struct Says {
    lines: Receiver<String>,
    seen: Vec<String>,
    unread: Vec<String>,
}

impl Says {
    fn new(lines: Receiver<String>) -> Says {
        Says { lines, seen: Vec::new(), unread: Vec::new() }
    }

    /// 等 App 说以 word 开头的那一句（最多等 wait 秒）；说了 fail、会话关了就不等了
    fn wait(&mut self, word: &str, wait: u64) -> String {
        if let Some(i) = self.unread.iter().position(|l| l.starts_with(word)) {
            return self.unread.remove(i);
        }
        let end = Instant::now() + secs(wait);
        while let Some(left) = end.checked_duration_since(Instant::now()) {
            match self.lines.recv_timeout(left) {
                Ok(line) => {
                    self.seen.push(line.clone());
                    if line.starts_with(word) {
                        return line;
                    }
                    if format!(" {line}").contains(" fail") || line.starts_with("state closed") {
                        break;
                    }
                    self.unread.push(line);
                }
                Err(_) => break,
            }
        }
        panic!("App 没说「{word}」：{:?}", self.seen);
    }
}

/// App 在模拟器里的数据目录（宿主机上的路径）
fn app_data(udid: &str) -> PathBuf {
    let mut cmd = Cmd::new("xcrun");
    cmd.args(["simctl", "get_app_container", udid, BUNDLE, "data"]).env_inherit().timeout(secs(60));
    let r = cmd.output().unwrap_or_else(|e| panic!("{e}"));
    assert!(r.status.success(), "{}", r.err());
    PathBuf::from(r.out().trim())
}

/// App 在控制台上说的、带 `cca-test: ` 的那几行（去掉前缀），一行一条送过来
fn app_lines(mut from: File) -> Receiver<String> {
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut acc = Vec::new();
        let mut buf = [0u8; 4096];
        while let Ok(n) = from.read(&mut buf) {
            if n == 0 {
                break;
            }
            acc.extend_from_slice(&buf[..n]);
            while let Some(nl) = acc.iter().position(|b| *b == b'\n') {
                let line = String::from_utf8_lossy(&acc[..nl]).into_owned();
                acc.drain(..=nl);
                if let Some((_, said)) = line.split_once("cca-test: ") {
                    if tx.send(said.trim().to_string()).is_err() {
                        return;
                    }
                }
            }
        }
    });
    rx
}
