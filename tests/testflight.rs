//! TestFlight 那几步（`cca-core testflight-*`，docs/dev/ios.md「TestFlight」）：把辅助程序当黑盒，对着假的 App Store Connect
//! （kit::ascfake：照苹果的 OpenAPI 规范回 JSON:API 的文档，核对每个请求的令牌、参数、请求体）跑——.env 里 API 密钥的几种写法和写错的
//! 样子、传上去以后等处理完 / 写测试内容 / 答出口合规 / 加进内部测试组的整条和再跑一遍不重复做、出口合规照最近答过的构建答和不照着答
//! 的几种、处理没成和等不到、「测试内容」改和不改、只读的 testflight-status、密钥不对和连不上、命令行。令牌、私钥不进 curl 的命令行和
//! 环境变量（PATH 上放一个记下参数和环境的 curl）。不联网。

use kit::ascfake::{self, Build, Decl, FakeAsc, Group, Keys, Loc, Review, State};
use kit::harness::{self, Ctx, Module, Need};
use kit::proc::{self, Cmd};
use kit::{apnsfake, case, crypto, fsx};
use std::path::{Path, PathBuf};
use std::time::Duration;

/// 假的 App Store Connect 要现造证书（openssl），请求经 curl
const NEEDS: &[Need] = &[Need::Bin("openssl"), Need::Bin("curl")];

pub const MODULE: Module = Module {
    name: "testflight",
    src: include_str!("testflight.rs"),
    default: true,
    tests: &[
        case!(key_from_env),
        case!(the_whole_flow).needs(NEEDS),
        case!(compliance_choices).needs(NEEDS),
        case!(processing_outcomes).needs(NEEDS),
        case!(what_to_test_kept_or_replaced).needs(NEEDS),
        case!(status_is_read_only).needs(NEEDS),
        case!(key_and_connection_errors).needs(NEEDS),
        case!(internal_groups).needs(NEEDS),
        case!(external_review).needs(NEEDS),
        case!(arguments),
    ],
};

// ---- 几份用例共用的小东西 ----

/// iOS App 的套装 ID（辅助程序默认照它找 App）
const BUNDLE: &str = "com.cca.remote";
/// 新传的构建、之前答过出口合规的构建
const NEW: &str = "20261203.1";
const OLD: &str = "20261201.1";
/// 外部测试组的公开链接
const LINK: &str = "https://testflight.apple.com/join/AbCd1234";
/// 答完出口合规以后加进测试组的那几个请求：不自动拿新构建的内部测试组、交外部测试的审核、外部测试组
const GROUPED: [&str; 3] = [
    "POST /v1/betaGroups/g-int/relationships/builds",
    "POST /v1/betaAppReviewSubmissions",
    "POST /v1/betaGroups/g-ext/relationships/builds",
];
/// 外部测试的审核过了以后最后那一行
const EXTERNAL_OK: &str = "外部测试组「外部」也可以装了（外部测试的状态 IN_BETA_TESTING）";

/// 「更新了什么」的样子（ios/App/Model/WhatsNew.swift）：标题、一点里有 Swift 的转义
const NOTES: &str = r#"import Foundation

enum WhatsNew {
    static let all: [ReleaseNote] = [
        ReleaseNote(n: 17, date: "12 月 3 日", title: "远程会话写出 \"在做什么\"", points: [
            .init(symbol: "text.bubble", text: "列表里每个会话一句简介, 路径 C:\\work"),
            .init(symbol: "rectangle.stack", text: "页顶只写账号名"),
        ], art: "sessions"),
        ReleaseNote(n: 16, date: "12 月 2 日", title: "旧的", points: [], art: "logo"),
    ]
}
"#;
/// 照它写成的「测试内容」：标题，空一行，一点一行
const WHATS_NEW: &str = "远程会话写出 \"在做什么\"\n\n· 列表里每个会话一句简介, 路径 C:\\work\n· 页顶只写账号名";

fn text(p: &Path) -> String {
    p.to_str().unwrap_or_else(|| panic!("路径不是 UTF-8：{}", p.display())).to_string()
}

/// 造一把苹果那种样子的 API 密钥（.p8）写进 dir：(验令牌用的, .p8 的内容)
fn new_key(dir: &Path, name: &str) -> (Keys, String) {
    let p8 = dir.join(name);
    let public = apnsfake::auth_key(&p8);
    (Keys { key_id: ascfake::KEY_ID.into(), issuer: ascfake::ISSUER.into(), public }, fsx::read_text(&p8))
}

/// .p8 中间那段 base64（一行）
fn body_of(pem: &str) -> String {
    pem.lines().filter(|l| !l.starts_with("-----")).map(str::trim).collect()
}

/// 主检出的 .env 的样子：别的几行（测试 Mac 的密码、注释）在前，.p8 原样几行包在双引号里
fn env_text(pem: &str) -> String {
    format!(
        "# 测试 Mac\nTEST_MAC_PASSWORD=pa\"ss word\nASC_KEY_ID={}\nASC_ISSUER_ID={}\nASC_KEY_P8=\"{}\"\n",
        ascfake::KEY_ID,
        ascfake::ISSUER,
        pem.trim_end()
    )
}

/// 一套：.env（API 密钥）、PATH 上记参数和环境的 curl、假的 App Store Connect
struct Fx {
    dir: PathBuf,
    env: PathBuf,
    asc: FakeAsc,
    /// .p8 中间那段 base64：查它没漏出去
    secret: String,
    curl_log: PathBuf,
}

fn fx(t: &mut Ctx, state: State) -> Fx {
    let dir = t.tmp("cca-tf-");
    let (keys, pem) = new_key(&dir, "AuthKey_KEYID12345.p8");
    let env = dir.join(".env");
    fsx::write_mode(&env, env_text(&pem), 0o600);
    std::fs::create_dir_all(dir.join("asc")).unwrap();
    let asc = FakeAsc::start(&dir.join("asc"), keys, state);
    let real = proc::which("curl").unwrap_or_else(|| panic!("PATH 上没有 curl"));
    let curl_log = dir.join("curl.log");
    let script = format!(
        "#!/bin/sh\n{{ printf 'ARGV'; for a in \"$@\"; do printf ' [%s]' \"$a\"; done; printf '\\n'; env | sed 's/^/ENV /'; }} >> '{}'\nexec '{}' \"$@\"\n",
        text(&curl_log),
        text(&real)
    );
    fsx::write_script(dir.join("bin/curl"), &script);
    Fx { dir, env, asc, secret: body_of(&pem), curl_log }
}

/// 跑一次 `cca-core 参数…`（PATH 上先是记参数的 curl）：(退出码, stdout, stderr)
fn helper(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let exe = harness::helper();
    let mut cmd = Cmd::new(&exe);
    cmd.args(args)
        .env("PATH", format!("{}:/usr/bin:/bin", text(&dir.join("bin"))))
        .env("HOME", text(dir))
        .env("LC_ALL", "en_US.UTF-8")
        .env("CCA_RETRY_WAIT", "0")
        .timeout(Duration::from_secs(120));
    let out = cmd.output().unwrap_or_else(|e| panic!("{} 运行不了：{e}", exe.display()));
    (out.status.py(), out.out(), out.err())
}

/// 对着假的 App Store Connect 跑一条 testflight-*
fn run(fx: &Fx, sub: &str, args: &[&str]) -> (i32, String, String) {
    let (env, ca) = (text(&fx.env), text(&fx.asc.ca));
    let mut all = vec![sub, "--env", &env, "--api", &fx.asc.url, "--ca", &ca];
    all.extend_from_slice(args);
    helper(&fx.dir, &all)
}

/// testflight-finish 新传的那个构建，不等（--every 0），最多等 30 秒
fn finish(fx: &Fx, more: &[&str]) -> (i32, String, String) {
    let mut args = vec!["--build", NEW, "--every", "0", "--wait", "30"];
    args.extend_from_slice(more);
    run(fx, "testflight-finish", &args)
}

/// 假的 App Store Connect 没挑出毛病；令牌、私钥没进 curl 的命令行、环境变量
#[track_caller]
fn clean(fx: &Fx) {
    assert_eq!(fx.asc.complaints(), Vec::<String>::new());
    let log = fsx::try_read_text(&fx.curl_log).unwrap_or_default();
    assert!(log.contains("ARGV"), "没经过 PATH 上的 curl");
    assert!(!log.contains("Bearer") && !log.contains(&fx.secret[60..120]), "令牌、私钥进了 curl 的命令行或者环境变量：\n{log}");
    for token in fx.asc.tokens().iter().filter(|t| !t.is_empty()) {
        assert!(!log.contains(token.as_str()), "令牌进了 curl 的命令行或者环境变量");
    }
}

/// 一个 App（主语言 zh-Hans）、一份加密说明（只在状态里列出来）、一个在网页上照定下来的答过出口合规的旧构建（usesNonExemptEncryption
/// false、不连加密说明：2026-12-03 实测网页上答过的都是这样）、一个新传的构建（被问 hidden 次构建
/// 列表以后出现，再问 processing 次处理完）、三个测试组（内部的、自动拿到新构建的内部的、开着公开链接的外部的；旧构建在内部的、外部的里，外部测试审过了）
fn store(hidden: u32, processing: u32) -> State {
    let mut s = State::new(BUNDLE, "cca", "zh-Hans");
    s.decls = vec![Decl::standard("d1")];
    s.builds = vec![
        Build::answered("b1", OLD, "2026-12-01T08:00:00-08:00", false, None),
        Build::new_upload("b2", NEW, "2026-12-03T08:00:00-08:00", hidden, processing, "VALID"),
    ];
    s.groups = vec![
        Group {
            id: "g-int".into(),
            name: "自己人".into(),
            internal: true,
            all_builds: false,
            builds: vec!["b1".into()],
            link: None,
        },
        Group { id: "g-all".into(), name: "全部构建".into(), internal: true, all_builds: true, builds: Vec::new(), link: None },
        Group {
            id: "g-ext".into(),
            name: "外部".into(),
            internal: false,
            all_builds: false,
            builds: vec!["b1".into()],
            link: Some(LINK.into()),
        },
    ];
    s
}

/// testflight-finish 照定下来的答出口合规时说的
const ANSWERED: &str = "出口合规答了：「代替在 Apple 操作系统中使用或访问加密，或与这些操作同时使用的标准加密算法」，不在法国分发（usesNonExemptEncryption false）";

#[track_caller]
fn said(err: &str, phrases: &[&str]) {
    for p in phrases {
        assert!(err.contains(p), "没说「{p}」：\n{err}");
    }
}

// ---- 用例 ----

/// testflight-key：.env 里的几种写法都写得出同一把密钥（目录 700、文件 600），再写一遍盖掉；写错的几种说清楚、退出码 1，说的话里没有私钥
fn key_from_env(t: &mut Ctx) {
    let dir = t.tmp("cca-tf-key-");
    let (_, pem) = new_key(&dir, "AuthKey.p8");
    let body = body_of(&pem);
    let der = crypto::b64_decode(&body).unwrap();
    let out = dir.join("key");
    let env = dir.join(".env");
    let key = |env_body: &str| {
        fsx::write_mode(&env, env_body, 0o600);
        helper(&dir, &["testflight-key", "--env", &text(&env), "--out", &text(&out)])
    };
    let one_line = pem.trim_end().replace('\n', "\\n");
    let forms = [
        ("双引号里原样几行", env_text(&pem)),
        (
            "写成一行的 \\n",
            format!("ASC_KEY_ID={}\nASC_ISSUER_ID={}\nASC_KEY_P8=\"{one_line}\"\n", ascfake::KEY_ID, ascfake::ISSUER),
        ),
        (
            "只写中间那段、export、单引号、注释",
            format!("export ASC_KEY_ID={} # 编号\nASC_ISSUER_ID='{}'\nASC_KEY_P8={body}\n", ascfake::KEY_ID, ascfake::ISSUER),
        ),
        ("后面的盖掉前面的", format!("ASC_KEY_ID=OLDKEY0000\n{}ASC_KEY_ID={}\n", env_text(&pem), ascfake::KEY_ID)),
    ];
    for (label, env_body) in forms {
        t.sub(label, |_| {
            let _ = std::fs::remove_dir_all(&out);
            let (code, stdout, stderr) = key(&env_body);
            assert_eq!((code, stdout), (0, format!("{}\n", text(&out))), "{stderr}");
            said(&stderr, &["编号 KEYID12345"]);
            let p8 = fsx::read_text(out.join("AuthKey.p8"));
            assert!(p8.starts_with("-----BEGIN PRIVATE KEY-----\n") && p8.ends_with("-----END PRIVATE KEY-----\n"), "{p8}");
            assert_eq!(crypto::b64_decode(&body_of(&p8)).unwrap(), der);
            assert_eq!(fsx::read_text(out.join("key-id")), format!("{}\n", ascfake::KEY_ID));
            assert_eq!(fsx::read_text(out.join("issuer-id")), format!("{}\n", ascfake::ISSUER));
            for f in ["AuthKey.p8", "key-id", "issuer-id"] {
                assert_eq!(fsx::mode(out.join(f)), 0o600, "{f}");
            }
            assert_eq!(fsx::mode(&out), 0o700);
            assert!(!stderr.contains(&body[60..120]));
        });
    }
    t.sub("再写一遍", |_| {
        let (code, _, stderr) = key(&env_text(&pem));
        assert_eq!(code, 0, "{stderr}");
        let names: Vec<String> =
            std::fs::read_dir(&out).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).collect();
        assert_eq!(names.len(), 3, "留下了临时文件：{names:?}");
    });
    let good_id = format!("ASC_KEY_ID={}\n", ascfake::KEY_ID);
    let good_issuer = format!("ASC_ISSUER_ID={}\n", ascfake::ISSUER);
    let good_p8 = format!("ASC_KEY_P8=\"{}\"\n", pem.trim_end());
    let bad = [
        ("没有 ASC_KEY_P8", format!("{good_id}{good_issuer}"), "没有 ASC_KEY_P8"),
        ("编号是小写的", format!("ASC_KEY_ID=keyid12345\n{good_issuer}{good_p8}"), "不像 API 密钥的编号"),
        ("Issuer ID 不是 UUID", format!("{good_id}ASC_ISSUER_ID=issuer\n{good_p8}"), "不像 Issuer ID"),
        ("写的是路径", format!("{good_id}{good_issuer}ASC_KEY_P8=~/Downloads/AuthKey_KEYID12345.p8\n"), "不是它的路径"),
        ("引号没配上", format!("{good_id}{good_issuer}ASC_KEY_P8=\"{}\n", pem.trim_end()), "引号没有配上"),
        (
            "引号没配上、后面还有别的",
            format!("ASC_KEY_P8=\"{}\n{good_id}{good_issuer}", pem.trim_end()),
            "ASC_KEY_P8 的引号没有配上",
        ),
        ("空的", format!("{good_id}{good_issuer}ASC_KEY_P8=\n"), "ASC_KEY_P8 是空的"),
        ("缺了一截", format!("{good_id}{good_issuer}ASC_KEY_P8={}\n", &body[..body.len() - 8]), "ASC_KEY_P8"),
    ];
    for (label, env_body, why) in bad {
        t.sub(label, |_| {
            let (code, stdout, stderr) = key(&env_body);
            assert_eq!((code, stdout.as_str()), (1, ""), "{stderr}");
            said(&stderr, &[why]);
            assert!(!stderr.contains(&body[60..120]), "说的话里有私钥：{stderr}");
        });
    }
    t.sub("别人读得到的 .env", |_| {
        fsx::write_mode(&env, env_text(&pem), 0o644);
        let (code, _, stderr) = helper(&dir, &["testflight-key", "--env", &text(&env), "--out", &text(&out)]);
        assert_eq!(code, 1, "{stderr}");
        said(&stderr, &["chmod 600"]);
    });
    t.sub("--out 不是目录", |_| {
        fsx::write_mode(&env, env_text(&pem), 0o600);
        let file = dir.join("a-file");
        fsx::write(&file, "x");
        let link = dir.join("a-link");
        std::os::unix::fs::symlink(&out, &link).unwrap();
        for target in [&file, &link] {
            let (code, _, stderr) = helper(&dir, &["testflight-key", "--env", &text(&env), "--out", &text(target)]);
            assert_eq!(code, 1, "{stderr}");
            said(&stderr, &["不是目录"]);
        }
        assert_eq!(fsx::read_text(&file), "x");
    });
}

/// 传上去以后的整条：等它出现、处理完，写测试内容，照定下来的答出口合规，加进不自动拿新构建的内部测试组，
/// 交外部测试的审核、加进外部测试组，最后说内部、外部都可以装了；旧构建不动。再跑一遍什么都不改
fn the_whole_flow(t: &mut Ctx) {
    let fx = fx(t, store(1, 2));
    let notes = fx.dir.join("WhatsNew.swift");
    fsx::write(&notes, NOTES);
    let notes = text(&notes);
    let (code, out, err) = finish(&fx, &["--notes", &notes]);
    assert_eq!(code, 0, "{err}");
    assert_eq!(
        out,
        format!("可以装了：cca 的构建 {NEW}（1.0），内部测试的状态 READY_FOR_BETA_TESTING；在 iPhone 的 TestFlight 里更新\n{EXTERNAL_OK}\n")
    );
    said(
        &err,
        &[
            "还没出现",
            "在处理（PROCESSING）",
            "处理完了",
            "「测试内容」写好了：最新的那条「更新了什么」（zh-Hans）",
            ANSWERED,
            "加进了内部测试组「自己人」",
            "内部测试组「全部构建」自动拿到新构建",
            "交了外部测试的审核（Beta App Review）",
            "加进了外部测试组「外部」",
        ],
    );
    {
        let s = fx.asc.state();
        let b = s.build("b2");
        let states = (b.internal.as_str(), b.external.as_str());
        assert_eq!((b.nonexempt, b.decl.as_deref(), states), (Some(false), None, ("READY_FOR_BETA_TESTING", "IN_BETA_TESTING")));
        assert_eq!(b.locs, [Loc { id: "loc-1".into(), locale: "zh-Hans".into(), whats_new: Some(WHATS_NEW.into()) }]);
        assert_eq!(s.group("g-int").builds, ["b1", "b2"]);
        assert!(s.group("g-all").builds.is_empty());
        assert_eq!(s.group("g-ext").builds, ["b1", "b2"]);
        assert!(s.build("b1").locs.is_empty());
    }
    let writes = [&["POST /v1/betaBuildLocalizations", "PATCH /v1/builds/b2"][..], &GROUPED[..]].concat();
    assert_eq!(fx.asc.writes(), writes);
    clean(&fx);

    let (code, again, err) = finish(&fx, &["--notes", &notes]);
    assert_eq!((code, again), (0, out), "{err}");
    said(
        &err,
        &[
            "已经是这一条了",
            "出口合规已经答过（usesNonExemptEncryption false）",
            "已经在内部测试组「自己人」里",
            "外部测试的审核已经过了（IN_BETA_TESTING）",
            "已经在外部测试组「外部」里",
        ],
    );
    assert!(!err.contains("和定下来的不一样"), "{err}");
    assert_eq!(fx.asc.writes(), writes, "再跑一遍又改了东西");
    clean(&fx);
}

/// 出口合规：没答的照定下来的答（usesNonExemptEncryption false，不连加密说明）；最近在网页上答过的构建答的是 true、传上来时说要
/// 报备的停下来，不改构建；传上来时就答了的不动（和定下来的不一样时说一句）
fn compliance_choices(t: &mut Ctx) {
    let answers: [(&str, fn(&mut State)); 3] = [
        ("一个答过的都没有", |s| s.builds.retain(|b| b.id == "b2")),
        ("最近答过的是 false", |_| {}),
        ("更早答过 true、最近的是 false", |s| {
            s.builds.insert(0, Build::answered("b0", "20261120.1", "2026-11-20T08:00:00-08:00", true, Some("d1")))
        }),
    ];
    for (label, change) in answers {
        t.sub(label, |t| {
            let mut s = store(0, 0);
            change(&mut s);
            let fx = fx(t, s);
            let (code, _, err) = finish(&fx, &[]);
            assert_eq!(code, 0, "{err}");
            said(&err, &[ANSWERED]);
            let b = fx.asc.state().build("b2").clone();
            assert_eq!((b.nonexempt, b.decl, b.internal.as_str()), (Some(false), None, "READY_FOR_BETA_TESTING"));
            assert_eq!(fx.asc.writes(), [&["PATCH /v1/builds/b2"][..], &GROUPED[..]].concat());
            clean(&fx);
        });
    }
    let stops: [(&str, fn(&mut State), &[&str]); 2] = [
        (
            "最近答过的是 true",
            |s| s.builds[0] = Build::answered("b1", OLD, "2026-12-01T08:00:00-08:00", true, Some("d1")),
            &["答的是 usesNonExemptEncryption true", "和定下来的", "在 App Store Connect 的网页上给构建 20261203.1 答"],
        ),
        (
            "传上来时说要报备、还缺文件",
            |s| {
                let b = Build::answered("b2", NEW, "2026-12-03T08:00:00-08:00", true, None);
                s.builds[1] = Build { internal: "MISSING_EXPORT_COMPLIANCE".into(), ..b }
            },
            &["传上来时说用到了要报备的加密（usesNonExemptEncryption true）"],
        ),
    ];
    for (label, change, why) in stops {
        t.sub(label, |t| {
            let mut s = store(0, 0);
            change(&mut s);
            let before = s.build("b2").nonexempt;
            let fx = fx(t, s);
            let (code, out, err) = finish(&fx, &[]);
            assert_eq!((code, out.as_str()), (1, ""), "{err}");
            said(&err, why);
            assert_eq!(fx.asc.writes(), Vec::<String>::new());
            assert_eq!(fx.asc.state().build("b2").nonexempt, before);
            clean(&fx);
        });
    }
    for (value, warns) in [(false, false), (true, true)] {
        t.sub(format!("传上来时就答了 {value}"), |t| {
            let mut s = store(0, 0);
            s.builds[1].nonexempt = Some(value);
            let fx = fx(t, s);
            let (code, _, err) = finish(&fx, &[]);
            assert_eq!(code, 0, "{err}");
            said(&err, &[&format!("出口合规已经答过（usesNonExemptEncryption {value}）")]);
            assert_eq!(err.contains("和定下来的不一样") && err.contains("ITSAppUsesNonExemptEncryption"), warns, "{err}");
            assert_eq!(fx.asc.writes(), GROUPED);
            clean(&fx);
        });
    }
    t.sub("答了还是说缺", |t| {
        let mut s = store(0, 0);
        s.after_answer = "MISSING_EXPORT_COMPLIANCE".into();
        let fx = fx(t, s);
        let (code, _, err) = run(&fx, "testflight-finish", &["--build", NEW, "--every", "0.1", "--wait", "1"]);
        assert_eq!(code, 1, "{err}");
        said(&err, &["还是说缺出口合规（MISSING_EXPORT_COMPLIANCE）"]);
        clean(&fx);
    });
}

/// 处理没成（FAILED、INVALID）退出码 1；等到 --wait 还没出现、没处理完退出码 2；苹果那头一时出错的再试
fn processing_outcomes(t: &mut Ctx) {
    for outcome in ["FAILED", "INVALID"] {
        t.sub(outcome, |t| {
            let mut s = store(0, 1);
            s.builds[1].outcome = outcome.into();
            let fx = fx(t, s);
            let (code, _, err) = finish(&fx, &[]);
            assert_eq!(code, 1, "{err}");
            said(&err, &[&format!("构建 {NEW} 没处理成（{outcome}）")]);
            assert_eq!(fx.asc.writes(), Vec::<String>::new());
            clean(&fx);
        });
    }
    for (label, hidden, processing, why) in [("还没出现", 1000, 0, "还没出现"), ("还在处理", 0, 1000, "在处理（PROCESSING）")]
    {
        t.sub(label, |t| {
            let fx = fx(t, store(hidden, processing));
            let (code, out, err) = run(&fx, "testflight-finish", &["--build", NEW, "--wait", "0"]);
            assert_eq!((code, out.as_str()), (2, ""), "{err}");
            said(&err, &[why, "还没处理完：过一会儿再跑一次同一条命令"]);
            assert_eq!(fx.asc.writes(), Vec::<String>::new());
            clean(&fx);
        });
    }
    t.sub("一时出错的再试", |t| {
        let mut s = store(0, 0);
        s.fail_next = 2;
        let fx = fx(t, s);
        let (code, _, err) = finish(&fx, &[]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(fx.asc.log()[..3], ["GET /v1/apps", "GET /v1/apps", "GET /v1/apps"]);
        clean(&fx);
    });
    t.sub("一直出错", |t| {
        let mut s = store(0, 0);
        s.fail_next = 3;
        let fx = fx(t, s);
        let (code, _, err) = finish(&fx, &[]);
        assert_eq!(code, 1, "{err}");
        said(&err, &["App Store Connect 回了 503（GET /v1/apps）", "SERVICE_UNAVAILABLE"]);
        assert_eq!(fx.asc.log().len(), 3);
    });
}

/// 「测试内容」：主语言下有别的改掉、只有别的语言的加上主语言的、一样的不动、没给 --notes 不动；很长的、带引号和反斜杠的原样到；
/// 超过 4000 个字、有 App Store Connect 不收的字（✓ ✕ 这类符号、emoji：说出是哪一处的哪几个）、读不出来的不发请求就停
fn what_to_test_kept_or_replaced(t: &mut Ctx) {
    let loc = |id: &str, locale: &str, text: &str| Loc { id: id.into(), locale: locale.into(), whats_new: Some(text.into()) };
    let cases: [(&str, Vec<Loc>, bool, &[&str], Vec<Loc>); 4] = [
        (
            "主语言下有别的",
            vec![loc("loc-old", "zh-Hans", "上一版的")],
            true,
            &["PATCH /v1/betaBuildLocalizations/loc-old"],
            vec![loc("loc-old", "zh-Hans", WHATS_NEW)],
        ),
        (
            "只有别的语言的",
            vec![loc("loc-en", "en-US", "old")],
            true,
            &["POST /v1/betaBuildLocalizations"],
            vec![loc("loc-en", "en-US", "old"), loc("loc-1", "zh-Hans", WHATS_NEW)],
        ),
        ("一样的", vec![loc("loc-same", "zh-Hans", WHATS_NEW)], true, &[], vec![loc("loc-same", "zh-Hans", WHATS_NEW)]),
        ("没给 --notes", vec![loc("loc-old", "zh-Hans", "上一版的")], false, &[], vec![loc("loc-old", "zh-Hans", "上一版的")]),
    ];
    for (label, before, with_notes, loc_writes, after) in cases {
        t.sub(label, |t| {
            let mut s = store(0, 0);
            s.builds[1].locs = before;
            let fx = fx(t, s);
            let notes = fx.dir.join("WhatsNew.swift");
            fsx::write(&notes, NOTES);
            let notes = text(&notes);
            let with: [&str; 2] = ["--notes", &notes];
            let (code, _, err) = finish(&fx, if with_notes { &with } else { &[] });
            assert_eq!(code, 0, "{err}");
            let writes: Vec<String> = fx.asc.writes().into_iter().filter(|w| w.contains("betaBuildLocalizations")).collect();
            assert_eq!(writes, loc_writes);
            assert_eq!(fx.asc.state().build("b2").locs, after);
            if !with_notes {
                said(&err, &["没给 --notes：「测试内容」不动"]);
            }
            clean(&fx);
        });
    }
    t.sub("很长的", |t| {
        let fx = fx(t, store(0, 0));
        let point = format!("引号\"、反斜杠\\、制表\t{}", "汉字".repeat(1980));
        let swift = point.replace('\\', "\\\\").replace('"', "\\\"").replace('\t', "\\t");
        let src = format!(
            "ReleaseNote(n: 18, date: \"12 月 4 日\", title: \"长\", points: [.init(symbol: \"a\", text: \"{swift}\")], art: \"logo\")"
        );
        let notes = fx.dir.join("Long.swift");
        fsx::write(&notes, src);
        let (code, _, err) = finish(&fx, &["--notes", &text(&notes)]);
        assert_eq!(code, 0, "{err}");
        let want = format!("长\n\n· {point}");
        assert!(want.chars().count() > 3900 && want.chars().count() <= 4000);
        assert_eq!(fx.asc.state().build("b2").locs[0].whats_new.as_deref(), Some(want.as_str()));
        clean(&fx);
    });
    t.sub("超过 4000 个字、有不收的字、读不出来", |t| {
        let fx = fx(t, store(0, 0));
        let long = fx.dir.join("TooLong.swift");
        let src = format!(
            "ReleaseNote(n: 18, date: \"d\", title: \"长\", points: [.init(symbol: \"a\", text: \"{}\")], art: \"x\")",
            "字".repeat(4000)
        );
        fsx::write(&long, src);
        let odd = fx.dir.join("Odd.swift");
        fsx::write(
            &odd,
            "ReleaseNote(n: 40, date: \"d\", title: \"弹出的页面 ✨\", points: [.init(symbol: \"a\", text: \"按 ↑ ↓ 翻\"), \
             .init(symbol: \"b\", text: \"角上换成系统的 ✕ 和 ✓，还是 ✕\")], art: \"x\")",
        );
        let broken = fx.dir.join("Broken.swift");
        fsx::write(&broken, "ReleaseNote(n: 18, date: \"d\", title: \"插值 \\(x)\", points: [], art: \"x\")");
        for (p, why) in [
            (&long, "「测试内容」最多 4000 个字"),
            (&odd, "（第 40 条）有 App Store Connect 不收的字：标题的 ✨（U+2728）；第 2 点的 ✕（U+2715）、✓（U+2713）。"),
            (&broken, "读不出最前面那条「更新了什么」"),
        ] {
            let (code, _, err) = finish(&fx, &["--notes", &text(p)]);
            assert_eq!(code, 1, "{err}");
            said(&err, &[why]);
        }
        assert_eq!(fx.asc.log(), Vec::<String>::new(), "「测试内容」写不了还发了请求");
    });
}

/// testflight-status：只发 GET；App、构建（新的在前，--limit 个；内部、外部测试的状态）、加密说明、测试组（外部的写出公开链接）都列出来；
/// 没有这个 App 的说清楚
fn status_is_read_only(t: &mut Ctx) {
    let mut s = store(0, 0);
    let loc = |id: &str, locale: &str, text: &str| Loc { id: id.into(), locale: locale.into(), whats_new: Some(text.into()) };
    s.builds[0].locs = vec![loc("loc-en", "en-US", "English notes"), loc("loc-zh", "zh-Hans", "\n3.9.3：时区跟着出口\n\n· 一点")];
    let fx = fx(t, s);
    let (code, out, err) = run(&fx, "testflight-status", &[]);
    assert_eq!(code, 0, "{err}");
    let want = [
        "App：cca（com.cca.remote，编号 1234567890，主语言 zh-Hans）",
        "最近的 2 个构建，新的在前（出口合规那一项是 usesNonExemptEncryption）：",
        &format!("  {NEW}（1.0）VALID，内部测试 MISSING_EXPORT_COMPLIANCE，外部测试 MISSING_EXPORT_COMPLIANCE，出口合规 没答，测试内容没有，2026-12-03T08:00:00-08:00 传的"),
        &format!("  {OLD}（1.0）VALID，内部测试 IN_BETA_TESTING，外部测试 IN_BETA_TESTING（在「外部」里），出口合规 false，测试内容「3.9.3：时区跟着出口」，2026-12-01T08:00:00-08:00 传的"),
        "加密说明：",
        "  d1 APPROVED：专有算法 否，标准算法 是，在法国 否，豁免 否，代码 code-d1，2026-11-20T08:00:00.000+00:00 建的",
        "测试组：",
        "  内部「自己人」",
        "  内部「全部构建」，自动拿到新构建",
        &format!("  外部「外部」，公开链接 {LINK}"),
    ]
    .join("\n");
    assert_eq!(out, format!("{want}\n"));
    fx.asc.state().groups[2].link = None;
    let (code, out, err) = run(&fx, "testflight-status", &[]);
    assert_eq!(code, 0, "{err}");
    assert!(out.ends_with("  外部「外部」，公开链接关着\n"), "{out}");
    let (code, out, err) = run(&fx, "testflight-status", &["--limit", "1"]);
    assert_eq!(code, 0, "{err}");
    assert!(out.contains("最近的 1 个构建") && out.contains(NEW) && !out.contains(OLD), "{out}");
    let (code, _, err) = run(&fx, "testflight-status", &["--bundle", "com.example.other"]);
    assert_eq!(code, 1, "{err}");
    said(&err, &["没有套装 ID 是 com.example.other 的 App"]);
    assert!(fx.asc.log().iter().all(|l| l.starts_with("GET ")), "{:?}", fx.asc.log());
    assert!(fx.asc.log().contains(&"GET /v1/appEncryptionDeclarations".to_string()), "{:?}", fx.asc.log());
    clean(&fx);
}

/// 密钥不对（别的私钥、别的编号）回 401 时说清楚；连不上（端口没开、证书验不过）、--api 不是 https 的说清楚
fn key_and_connection_errors(t: &mut Ctx) {
    let fx = fx(t, store(0, 0));
    let (_, other) = new_key(&fx.dir, "Other.p8");
    let wrong = [
        ("别的私钥", env_text(&other)),
        ("别的编号", env_text(&fsx::read_text(fx.dir.join("AuthKey_KEYID12345.p8"))).replace(ascfake::KEY_ID, "OTHER12345")),
    ];
    for (label, body) in wrong {
        t.sub(label, |_| {
            let env = fx.dir.join(format!("{label}.env"));
            fsx::write_mode(&env, body, 0o600);
            let (ca, env) = (text(&fx.asc.ca), text(&env));
            let (code, _, err) = helper(&fx.dir, &["testflight-status", "--env", &env, "--api", &fx.asc.url, "--ca", &ca]);
            assert_eq!(code, 1, "{err}");
            said(&err, &["App Store Connect 不认这把 API 密钥（401）"]);
        });
    }
    let complaints = fx.asc.complaints();
    assert!(complaints.len() == 2 && complaints.iter().all(|c| c.contains("令牌")), "{complaints:?}");
    let env = text(&fx.env);
    let closed = format!("https://127.0.0.1:{}", fsx::free_port());
    let cases = [
        ("端口没开", vec!["--api", closed.as_str()], "连不上 App Store Connect（GET /v1/apps）"),
        ("证书验不过", vec!["--api", fx.asc.url.as_str()], "连不上 App Store Connect（GET /v1/apps）"),
        ("不是 https", vec!["--api", "http://127.0.0.1:9"], "--api 要 https:// 开头"),
    ];
    for (label, more, why) in cases {
        t.sub(label, |_| {
            let mut args = vec!["testflight-status", "--env", env.as_str()];
            args.extend(more);
            let (code, _, err) = helper(&fx.dir, &args);
            assert_eq!(code, 1, "{err}");
            said(&err, &[why]);
        });
    }
}

/// 测试组：只有外部的不说内部可以装了（说去建一个），外部的照样交审核、加进去；只有自动拿到新构建的内部的不用加，不交外部测试的审核
fn internal_groups(t: &mut Ctx) {
    t.sub("只有外部的", |t| {
        let mut s = store(0, 0);
        s.groups.retain(|g| !g.internal);
        let fx = fx(t, s);
        let (code, out, err) = finish(&fx, &[]);
        assert_eq!(code, 0, "{err}");
        assert_eq!(
            out,
            format!("构建 {NEW}（1.0）准备好了（内部测试的状态 READY_FOR_BETA_TESTING），可是没有内部测试组：在 App Store Connect 的 TestFlight 里建一个、把自己加进去才装得了\n{EXTERNAL_OK}\n")
        );
        said(&err, &["没有内部测试组"]);
        assert_eq!(fx.asc.writes(), ["PATCH /v1/builds/b2", GROUPED[1], GROUPED[2]]);
        assert_eq!(fx.asc.state().group("g-ext").builds, ["b1", "b2"]);
        clean(&fx);
    });
    t.sub("只有自动拿到新构建的", |t| {
        let mut s = store(0, 0);
        s.groups.retain(|g| g.id == "g-all");
        let fx = fx(t, s);
        let (code, out, err) = finish(&fx, &[]);
        assert_eq!(code, 0, "{err}");
        assert!(out.starts_with("可以装了：") && out.lines().count() == 1, "{out}");
        said(&err, &["没有外部测试组：不交外部测试的审核"]);
        assert_eq!(fx.asc.writes(), ["PATCH /v1/builds/b2"]);
        clean(&fx);
    });
}

/// 外部测试的审核：还在审的等到 --wait 说等审核（退出码 0；再跑不重交，审过了说可以装了）；没过的、外部测试的信息没填的退出码 1
/// （内部那一行照样说了）；没有外部测试组的不交；已经审过、已经在组里的什么都不改
fn external_review(t: &mut Ctx) {
    let wait = ["--build", NEW, "--every", "0.1", "--wait", "1"];
    let pending =
        "外部测试组「外部」等苹果审核（WAITING_FOR_BETA_REVIEW）：审过了，用公开链接的人才装得到；过一会儿再跑同一条命令看";
    t.sub("等审核", |t| {
        let mut s = store(0, 0);
        s.review = Review::Hold;
        let fx = fx(t, s);
        let (code, out, err) = run(&fx, "testflight-finish", &wait);
        assert_eq!((code, out.lines().nth(1)), (0, Some(pending)), "{err}");
        said(&err, &["交了外部测试的审核（Beta App Review）", "加进了外部测试组「外部」"]);
        let (code, out, err) = run(&fx, "testflight-finish", &wait);
        assert_eq!((code, out.lines().nth(1)), (0, Some(pending)), "{err}");
        said(&err, &["外部测试的审核已经交了（WAITING_FOR_BETA_REVIEW）", "已经在外部测试组「外部」里"]);
        fx.asc.state().review = Review::Pass;
        let (code, out, err) = run(&fx, "testflight-finish", &wait);
        assert_eq!((code, out.lines().nth(1)), (0, Some(EXTERNAL_OK)), "{err}");
        said(&err, &["外部测试的审核已经过了（IN_BETA_TESTING）"]);
        assert_eq!(fx.asc.writes(), [&["PATCH /v1/builds/b2"][..], &GROUPED[..]].concat(), "再跑一遍又交了一次");
        clean(&fx);
    });
    let stops: [(&str, Review, &str); 2] = [
        ("没过", Review::Reject, "外部测试的审核没过（BETA_REJECTED）"),
        ("外部测试的信息没填", Review::Unfilled, "App Store Connect 回了 409（POST /v1/betaAppReviewSubmissions）"),
    ];
    for (label, review, why) in stops {
        t.sub(label, |t| {
            let mut s = store(0, 0);
            s.review = review;
            let fx = fx(t, s);
            let (code, out, err) = finish(&fx, &[]);
            assert_eq!(code, 1, "{err}");
            assert!(out.starts_with("可以装了：") && out.lines().count() == 1, "{out}");
            said(&err, &[why]);
            clean(&fx);
        });
    }
    t.sub("没有外部测试组", |t| {
        let mut s = store(0, 0);
        s.groups.retain(|g| g.internal);
        let fx = fx(t, s);
        let (code, out, err) = finish(&fx, &[]);
        assert_eq!((code, out.lines().count()), (0, 1), "{err}");
        said(&err, &["没有外部测试组：不交外部测试的审核"]);
        assert_eq!(fx.asc.writes(), ["PATCH /v1/builds/b2", GROUPED[0]]);
        clean(&fx);
    });
    t.sub("已经审过、已经在组里", |t| {
        let fx = fx(t, store(0, 0));
        let (code, out, err) = run(&fx, "testflight-finish", &["--build", OLD, "--every", "0", "--wait", "30"]);
        assert_eq!((code, out.lines().nth(1)), (0, Some(EXTERNAL_OK)), "{err}");
        said(&err, &["外部测试的审核已经过了（IN_BETA_TESTING）", "已经在外部测试组「外部」里"]);
        assert_eq!(fx.asc.writes(), Vec::<String>::new());
        clean(&fx);
    });
}

/// 命令行写错的说用法、退出码 1，不读 .env、不发请求
fn arguments(t: &mut Ctx) {
    let dir = t.tmp("cca-tf-args-");
    let cases: [(&[&str], &str); 9] = [
        (&["testflight-finish", "--env", ".env"], "--build 写 testflight.sh 给的构建号"),
        (&["testflight-finish", "--env", ".env", "--build", "1.2.3.4"], "--build 写 testflight.sh 给的构建号"),
        (&["testflight-finish", "--env", ".env", "--build", "1", "--foo", "1"], "看不懂 --foo"),
        (&["testflight-finish", "--env"], "看不懂 --env"),
        (&["testflight-finish", "--build", "1"], "要 --env"),
        (&["testflight-finish", "--env", ".env", "--build", "1", "--wait", "-1"], "--wait 要一个不小于 0 的数"),
        (&["testflight-status", "--env", ".env", "--build", "1"], "看不懂 --build"),
        (&["testflight-status", "--env", ".env", "--limit", "x"], "--limit 要一个不小于 0 的数"),
        (&["testflight-key", "--env", ".env"], "要 --out"),
    ];
    for (args, why) in cases {
        let (code, out, err) = helper(&dir, args);
        assert_eq!((code, out.as_str()), (1, ""), "{args:?}：{err}");
        said(&err, &["用法：cca-core testflight-", why]);
    }
}
