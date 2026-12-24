//! 在 iPhone 上登录账号、脚本没走完时请 Gemini 接着做（docs/dev/ios-login.md「脚本没走完时」）：`ios-run` 说脚本停下了（退出码 21）、`ios-helpers` 说能请
//! 谁、`ios-assist` 起一个 Antigravity 看着手机一步一步做完。真的辅助程序当黑盒测，手机那边的 swipt 是 `cca-test fake-swipt`，cca 和 agy 两样由
//! `cca-test fake-ios-helper` 顶替（CCA_SELF 指着它）：它照 ios_helper 里写的用工具、说话，手机每一步回什么在 swipt_steps 里（tests/tool/fake/ios.rs）。
//! 它和真的一样自己起 `ios-tool`（MCP 服务），所以工具的说明、参数、回的话、截图都经真的那条路。
//!
//! 手机上每一步怎么做（ios_step.js）在 tests/ios_kit.rs 的 login_script；经真的 cca 起它、问用哪个账号在回归 10f2.gem；真的 agy 对过的做法见
//! docs/dev/ios-login.md「测试」。CCA_HOME 放在 /tmp 下：辅助程序的 socket 用完整路径，得短于 sun_path。

use kit::check::assert_has;
use kit::fleet::now;
use kit::harness::{self, tool, Ctx, Module};
use kit::json::{self, Value};
use kit::relay::iso;
use kit::sandbox::{self, email_of, ident, ran, Ran, Sandbox};
use kit::{case, fsx, list, obj};
use std::io::{ErrorKind, Read, Write};
use std::os::unix::net::UnixStream;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const MODULE: Module = Module {
    name: "ios_helper",
    src: include_str!("ios_helper.rs"),
    default: true,
    tests: &[
        case!(who_can_take_over),
        case!(no_quota_left),
        case!(the_setting),
        case!(gemini_finishes_a_claude_login),
        case!(chatgpt_and_google_logins),
        case!(nothing_secret_is_told),
        case!(it_gives_up),
        case!(steps_that_fail),
        case!(it_only_gets_so_far),
        case!(what_agy_asks_for),
        case!(agy_that_does_not_work),
        case!(the_user_stops_it),
        case!(only_its_own_agy_gets_in),
        case!(codex_waits_ten_minutes),
        case!(no_limits_no_start),
    ],
};

/// 等一样东西最多等多久（等得到的话一下就到了：只在出毛病时碰得到）
const T: Duration = Duration::from_secs(20);

const A: &str = "甲(a@example.com)";
const B: &str = "乙(b@example.com)";
/// Gemini 账号：丙、丁登录着，戊没有
const C: &str = "丙(c@example.com)";
const D: &str = "丁(d@icloud.com)";
const E: &str = "戊(e@example.com)";

const STUCK: &str = "找不到「Continue」按钮";
const PHONE: &str = "iPhone-SE3-1";

struct Fx {
    sb: Sandbox,
    /// CCA_HOME
    home: PathBuf,
    /// 登录的是哪个账号
    key: &'static str,
    /// 这次登录的网址、会话文件（bash 放在临时目录里的）
    url: String,
    session: String,
}

/// 这次登录的网址：工具自己给的那个样子
fn oauth_url(tool: &str) -> String {
    let (at, back) = match tool {
        "claude" => ("https://claude.com/cai/oauth/authorize", "http%3A%2F%2Flocalhost%3A54545%2Fcallback"),
        "codex" => ("https://auth.openai.com/oauth/authorize", "http%3A%2F%2Flocalhost%3A1455%2Fauth%2Fcallback"),
        _ => ("https://accounts.google.com/o/oauth2/auth", "https%3A%2F%2Fantigravity.google%2Foauth-callback"),
    };
    format!("{at}?response_type=code&client_id=x&redirect_uri={back}&code_challenge=abc&state={}", state_of(tool))
}

fn state_of(tool: &str) -> String {
    format!("st-secret-{tool}")
}

impl Fx {
    /// 在 PHONE 上登录这种工具的账号（agy 登录的是丙），解析好了手机、脚本停在 STUCK
    fn new(t: &mut Ctx, tool_name: &'static str) -> Fx {
        let key = match tool_name {
            "claude" => A,
            "codex" => B,
            _ => C,
        };
        let mut sb = Sandbox::new(t, "cca-iosh-");
        let home = sandbox::mkdtemp(Path::new("/tmp"), "cca-ih-");
        let d = home.clone();
        t.defer(move || {
            if !fsx::keep() {
                fsx::remove_tree(&d)
            }
        });
        std::fs::create_dir(sb.bin()).unwrap();
        fsx::write_json(home.join("accounts.json"), &obj! { A => "US-A" });
        fsx::write_json(home.join("codex.json"), &obj! { B => "US-A" });
        fsx::write_json(home.join("agy.json"), &obj! { C => "US-A", D => "US-B", E => "US-C" });
        let bound = json::Obj::from_pairs(vec![(ident(email_of(key)), obj! { "device" => PHONE })]);
        fsx::write_json(home.join("config.json"), &obj! { "ios" => obj! { "accounts" => Value::Obj(bound) } });
        for k in [C, D] {
            let cli = gemini_dir(&home, k).join("antigravity-cli");
            fsx::write_json(
                cli.join("antigravity-oauth-token"),
                &obj! { "id_token_email" => email_of(k), "token" => "gemini-token" },
            );
            fsx::write(cli.join("installation_id"), "0123456789abcdef0123456789abcdef0123");
        }
        for (name, role) in [("cca", "fake-ios-helper \"$0\""), ("swipt", "fake-swipt")] {
            fsx::write_script(sb.bin().join(name), &format!("#!/bin/sh\nexec '{}' {role} \"$@\"\n", tool().display()));
        }
        let path = format!("{}:/usr/bin:/bin", sb.bin().display());
        sb.set_env("CCA_HOME", &home).set_env("CCA_TOOL", tool_name).set_env("PATH", path).set_env("LANG", "en_US.UTF-8");
        sb.set_env("CCA_SELF", sb.bin().join("cca")).set_env("CCA_HELPER", harness::helper()).set_env("CCA_KEYSTORE", "file");
        // 用户的 shell 里才有、不该到接着做的那个进程手里的
        sb.set_env("SESSION_ONLY", "1").set_env("ANTHROPIC_API_KEY", "sk-not-for-others").set_env("SSH_AUTH_SOCK", "/nowhere");
        let tmp = sb.home.join("登录");
        fsx::write_mode(tmp.join("url"), oauth_url(tool_name), 0o600);
        let at = |n: &str| tmp.join(n).to_str().unwrap().to_string();
        let fx = Fx { url: at("url"), session: at("ios.json"), sb, home, key };
        fx.ok(&["ios-resolve", key, &fx.session]);
        fx.flag("swipt_stuck", STUCK);
        fx
    }

    fn run(&self, args: &[&str]) -> Ran {
        ran(self.sb.helper(args).timeout(Duration::from_secs(60)))
    }

    fn ok(&self, args: &[&str]) -> String {
        let r = self.run(args);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{args:?}：{}", r.out);
        r.out
    }

    /// 能请谁：选好的那个、为什么停下、谁请不了，往下一行一个
    fn ask(&self) -> Vec<String> {
        self.ok(&["ios-helpers", self.key, &self.session]).lines().map(str::to_string).collect()
    }

    /// 这个 Gemini 账号记着的用量：Gemini、Claude 两组的本周额度各用了百分之几，几秒后重置。另有一档停用了的（总是用完了）
    fn quota(&self, key: &str, gemini: i64, claude: i64, secs: f64) {
        let group = |name: &str, used: i64| {
            let bucket = |window: &str, left: f64, off: bool| {
                obj! { "window" => window, "remaining_fraction" => left, "reset_time" => iso(now() + secs), "disabled" => off }
            };
            obj! { "name" => name, "buckets" => list![bucket("5h", 0.0, true), bucket("weekly", (100 - used) as f64 / 100.0, false)] }
        };
        let groups = list![group("Gemini Models", gemini), group("Claude and GPT models", claude)];
        let rl = obj! { "plan" => "g1-ultra-tier", "groups" => groups };
        let at = gemini_dir(&self.home, key).with_file_name("usage.json");
        fsx::write_json(at, &obj! { "fetchedAtMs" => (now() * 1000.0) as i64, "utilization" => rl });
    }

    /// 旁边放一个开关（假的 swipt、agy 认的），里面是 text
    fn flag(&self, name: &str, text: &str) -> PathBuf {
        let p = self.sb.home.join(name);
        fsx::write(&p, text);
        p
    }

    /// 脚本跑一遍（`start`、`collect`）
    fn script(&self, phase: &str) -> Ran {
        self.run(&["ios-run", self.key, &self.url, &self.session, phase])
    }

    /// 脚本跑到停下
    fn stopped(&self) {
        let r = self.script("start");
        assert_eq!((r.code, r.out.as_str()), (21, ""), "{}", r.err);
    }

    /// 请 who（账号目录名，- 是不请）接着做
    fn assist(&self, who: &str) -> Ran {
        self.run(&["ios-assist", self.key, &self.url, &self.session, who])
    }

    /// 脚本停下以后请丁接着做：acts 是它做什么，steps 是手机每一步回什么（没写的是登录页）
    fn helped(&self, acts: &[Value], steps: &[Value]) -> Ran {
        self.stopped();
        self.plays(acts, steps);
        let r = self.assist(&ident(email_of(D)));
        self.nothing_left();
        r
    }

    fn plays(&self, acts: &[Value], steps: &[Value]) {
        let lines = |l: &[Value]| l.iter().map(|v| v.compact() + "\n").collect::<String>();
        self.flag("ios_helper", &lines(acts));
        self.flag("swipt_steps", &lines(steps));
    }

    /// 起过的都结束了、给它的东西都删了
    fn nothing_left(&self) {
        let left: Vec<_> =
            std::fs::read_dir(self.home.join("ios")).into_iter().flatten().flatten().map(|e| e.file_name()).collect();
        assert!(left.is_empty(), "{left:?}");
        for v in self.heard("start") {
            assert!(!alive(v["pid"].i64()), "还开着：{}", v["args"].compact());
        }
    }

    /// 接着做的那一头记下的（op 是这个的）
    fn heard(&self, op: &str) -> Vec<Value> {
        let log = fsx::try_read_text(self.sb.home.join("helper.log")).unwrap_or_default();
        log.lines()
            .map(|l| json::parse(l).unwrap_or_else(|e| panic!("不是 JSON：{l}（{e:?}）")))
            .filter(|v| v["op"].str() == op)
            .collect()
    }

    /// 手机上做过的每一步（交给脚本的）
    fn steps(&self) -> Vec<Value> {
        let log = fsx::try_read_text(self.sb.home.join("swipt.log")).unwrap_or_default();
        log.lines().filter_map(|l| l.strip_prefix("SWIPT-STEP: ")).map(|l| json::parse(l).unwrap()).collect()
    }

    /// 它听到的每一句（工具回的）
    fn told(&self) -> Vec<String> {
        self.heard("used").iter().map(|v| v["text"].str().to_string()).collect()
    }

    fn helper_setting(&self) -> Value {
        fsx::read_json(self.home.join("config.json"))["ios"].get("helper").cloned().unwrap_or(Value::Null)
    }
}

fn alive(pid: i64) -> bool {
    // SAFETY: 信号 0 只问在不在
    pid > 0 && unsafe { libc::kill(pid as i32, 0) } == 0
}

fn gemini_dir(home: &Path, key: &str) -> PathBuf {
    home.join("agy").join("accounts").join(ident(email_of(key))).join("gemini")
}

fn use_tool(name: &str, with: Value) -> Value {
    obj! { "use" => name, "with" => with }
}

/// 点屏幕上写着这几个字的那一项
fn tap(on: &str) -> Value {
    obj! { "use" => "tap", "on" => on }
}

fn done() -> Value {
    obj! { "done" => true }
}

/// 手机这一步以后的屏幕
fn screen(app: &str, host: &str, items: Vec<Value>) -> Value {
    let image = list![obj! { "top" => 0, "bottom" => 667, "data" => "U0NSRUVO" }];
    obj! { "status" => "seen", "app" => app, "host" => host, "size" => list![375, 667], "items" => Value::List(items), "image" => image }
}

fn item(role: &str, label: &str, x: i64, y: i64) -> Value {
    obj! { "role" => role, "label" => label, "at" => list![x, y] }
}

/// 说给人听的（stderr）里有这一句
#[track_caller]
fn says(r: &Ran, what: &str) {
    assert!(r.err.contains(what), "没说「{what}」：{}", r.err);
}

fn who_can_take_over(t: &mut Ctx) {
    let fx = Fx::new(t, "claude");
    // 脚本停下了、有登录着的 Gemini 账号：退出码 21，说一句为什么
    let r = fx.script("start");
    assert_eq!((r.code, r.out.as_str()), (21, ""), "{}", r.err);
    says(&r, &format!("{PHONE}（Chrome）：脚本没走完：{STUCK}"));
    // 头一行是选好的那个（没选过是 ask），第二行是脚本为什么停下，第三行是谁请不了（这时没有），往下是登录着的；没登录的不列
    let row = |k: &str, name: &str| format!("{}\t{name}\t没查过用量", ident(email_of(k)));
    assert_eq!(fx.ask(), ["ask".into(), STUCK.into(), String::new(), row(C, "丙"), row(D, "丁")]);
    // 不请：照脚本说的收场
    let r = fx.assist("-");
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    says(&r, &format!("在 {PHONE}（Chrome） 上完成登录失败：{STUCK}"));
    assert!(fx.heard("start").is_empty(), "没有请它");
    // 停下来要人的（找不到信）：不请就照旧请人，退出码 20
    fx.flag("swipt_stuck", r#"{"status": "need_human", "reason": "mail", "detail": "没等到 Claude 的信", "stuck": true}"#);
    fx.stopped();
    let r = fx.assist("-");
    assert_eq!((r.code, r.out.as_str()), (20, "没等到 Claude 的信\n"));
    says(&r, "没等到 Claude 的信");
    // 换个办法也没用的（没有 stuck）：不请
    fx.flag("swipt_stuck", r#"{"status": "error", "error": "这个账号登录不了"}"#);
    let r = fx.script("start");
    assert_eq!(r.code, 1);
    says(&r, "完成登录失败：这个账号登录不了");
    // 说好了不请的、一个登录着的 Gemini 账号都没有的：和没有这个功能时一样
    fx.flag("swipt_stuck", STUCK);
    fx.ok(&["ios-setup", "helper=off"]);
    let r = fx.script("start");
    assert_eq!(r.code, 1);
    says(&r, &format!("完成登录失败：{STUCK}"));
    fx.ok(&["ios-setup", "helper=ask"]);
    fx.stopped();
    for k in [C, D] {
        std::fs::remove_file(gemini_dir(&fx.home, k).join("antigravity-cli/antigravity-oauth-token")).unwrap();
    }
    assert_eq!(fx.script("start").code, 1);
    // 登录的就是一个 Gemini 账号时，请的不能是它自己
    let fx = Fx::new(t, "agy");
    fx.stopped();
    assert_eq!(fx.ask()[2..], [String::new(), row(D, "丁")]);
    // 平时请的就是它：这一次另选一个（头一行是 once，bash 照它不改原来选的）
    fx.ok(&["ios-setup", "helper=丙"]);
    assert_eq!(fx.ask()[..3], ["once", STUCK, "平时请的就是正要登录的这个账号"]);
    let r = fx.assist(&ident("c@example.com"));
    assert_eq!(r.code, 1);
    says(&r, "请 Gemini 接着做也没成：选的 Gemini 账号现在没有登录");
}

/// Gemini 的额度用完了的不请：记着的用量里看得出来的，请了才知道的
fn no_quota_left(t: &mut Ctx) {
    let out = |name: &str| format!("{name} 的 Gemini 额度用完了，2 小时后恢复");
    let (soon, row) =
        (7230.0, |k: &str, name: &str, used: i64| format!("{}\t{name}\tUltra · 额度已用 {used}%", ident(email_of(k))));
    let fx = Fx::new(t, "claude");
    fx.stopped();
    // 用完了、还没恢复的不列，说是谁、什么时候恢复。同一个账号里 Claude 那一组、停用了的那一档用完了没关系
    fx.quota(C, 84, 100, soon);
    fx.quota(D, 100, 0, soon);
    assert_eq!(fx.ask(), ["ask".into(), STUCK.into(), out("丁"), row(C, "丙", 84)]);
    // 平时请的就是它：这一次另选一个
    fx.ok(&["ios-setup", "helper=丁"]);
    assert_eq!(fx.ask()[..3], ["once".into(), STUCK.into(), out("丁")]);
    // 都用完了：不问，照脚本说的收场，说清楚为什么没请
    fx.quota(C, 100, 0, soon);
    let r = fx.script("start");
    assert_eq!(r.code, 1);
    says(&r, &format!("这次请不了 Gemini 接着做：{}；{}\n", out("丙"), out("丁")));
    says(&r, &format!("完成登录失败：{STUCK}"));
    // 过了恢复的时间：照常请它
    fx.quota(D, 100, 0, -1.0);
    fx.stopped();
    assert_eq!(fx.ask()[..3], [ident(email_of(D)), STUCK.into(), out("丙")]);

    // 请了才知道的（agy 单独说一句，不算它停下了）：再问一次，那时它不在里面。另选的接着做
    let broke = |said: &str| obj! { "broke" => format!("Individual quota reached. Please upgrade your subscription.{said}") };
    let fx = Fx::new(t, "claude");
    let r = fx.helped(&[broke(" Resets in 2h0m30s.")], &[]);
    assert_eq!((r.code, r.out.as_str(), fx.heard("turn").len()), (21, "", 1), "{}", r.err);
    assert_eq!(fx.ask()[..3], ["ask".into(), STUCK.into(), out("丁")]);
    fx.plays(&[use_tool("give_up", obj! { "reason" => "要证明是真人", "human" => true })], &[]);
    let r = fx.assist(&ident(email_of(C)));
    assert_eq!(r.code, 20, "{}", r.err);
    // 没做成的那一回不算：人帮过一把，又停住了还能再请
    fx.stopped();
    // 一个都不剩了：两边为什么停下都说。没说什么时候恢复的不写
    fx.plays(&[broke("")], &[]);
    let r = fx.assist(&ident(email_of(C)));
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    says(&r, &format!("完成登录失败：{STUCK}；请 Gemini 接着做也没成：丙 的 Gemini 额度用完了；{}", out("丁")));
    fx.nothing_left();
}

fn the_setting(t: &mut Ctx) {
    let fx = Fx::new(t, "claude");
    let said = |fx: &Fx| {
        let out = fx.ok(&["ios-status"]);
        out.lines().find_map(|l| l.trim().strip_prefix("脚本没走完时：")).expect("说了这一行").to_string()
    };
    assert!(said(&fx).starts_with("问你要不要请 Gemini 接着做、用哪个账号"), "{}", said(&fx));
    // 别名、邮箱、账号键都认；记的是账号的编号，改别名不影响
    for name in ["丁", "D@icloud.com", D] {
        fx.ok(&["ios-setup", "helper=ask"]);
        assert_eq!(fx.helper_setting(), Value::Null);
        fx.ok(&["ios-setup", &format!("helper={name}")]);
        assert_eq!(fx.helper_setting().str(), ident("d@icloud.com"));
    }
    assert!(said(&fx).starts_with("请 Gemini 账号 丁 看着屏幕接着做"), "{}", said(&fx));
    fx.stopped();
    assert_eq!(fx.ok(&["ios-helpers", A, &fx.session]).lines().next(), Some(ident("d@icloud.com").as_str()));
    // 写错的、没登录的说为什么，原来选的不动
    for (name, why) in
        [("没有这个", "没有 没有这个 这个 Gemini 账号"), ("甲", "没有 甲 这个 Gemini 账号"), ("戊", "Gemini 账号 戊 还没登录")]
    {
        let r = fx.run(&["ios-setup", &format!("helper={name}")]);
        assert_eq!(r.code, 1, "{name}");
        says(&r, why);
    }
    assert_eq!(fx.helper_setting().str(), ident("d@icloud.com"));
    // 选的账号后来退出登录了、删掉了：真到那时候照样问
    std::fs::remove_file(gemini_dir(&fx.home, D).join("antigravity-cli/antigravity-oauth-token")).unwrap();
    assert_eq!(fx.ok(&["ios-helpers", A, &fx.session]).lines().next(), Some("ask"));
    fsx::write_json(fx.home.join("agy.json"), &obj! { C => "US-A", E => "US-C" });
    assert!(said(&fx).starts_with("问你要不要请"), "{}", said(&fx));
    // 只改别的几项、绑定手机时留着；去掉「怎么连」的设置时一起回到每次问
    fx.ok(&["ios-setup", "helper=off", "screen=off"]);
    fx.ok(&["ios-setup", "screen=on"]);
    assert_eq!(fx.helper_setting().str(), "off");
    assert!(said(&fx).starts_with("不请 Gemini"), "{}", said(&fx));
    fx.ok(&["ios-forget", "default"]);
    assert_eq!(fx.helper_setting(), Value::Null);
}

fn gemini_finishes_a_claude_login(t: &mut Ctx) {
    let fx = Fx::new(t, "claude");
    fsx::write_json(
        fx.sb.home.join(".gemini/antigravity-cli/settings.json"),
        &obj! {
            "model" => "Gemini 4 Neon", "permissions" => obj! { "allow" => list!["command(*)"] }, "statusLine" => obj! { "command" => "x" }
        },
    );
    let mail = || vec![item("button", "Sign in to Claude", 180, 420), item("button", "返回", 20, 40)];
    let r = fx.helped(
        &[
            use_tool("look", obj! {}),
            use_tool("type", obj! { "what" => "email" }),
            tap("Continue"),
            use_tool("open", obj! { "what" => "gmail" }),
            tap("Your sign-in link"),
            use_tool("mail_link", obj! {}),
            use_tool("type", obj! { "what" => "code", "enter" => true }),
            tap("Authorize"),
        ],
        &[
            screen("browser", "claude.ai", vec![
                obj! { "role" => "textField", "label" => "Email", "value" => "", "at" => list![187, 300], "on" => true },
                obj! { "role" => "button", "label" => "Continue", "at" => list![187, 360], "off" => true, "id" => "submit" },
                obj! { "role" => "button", "label" => "", "id" => "ic_menu", "at" => list![350, 40] },
            ]),
            screen("browser", "claude.ai", vec![
                obj! { "role" => "textField", "label" => "Email", "value" => "a@example.com", "at" => list![187, 300] },
                item("button", "Continue", 187, 360),
            ]),
            screen("browser", "claude.ai", vec![item("staticText", "We sent a link to your email", 187, 200)]),
            screen("gmail", "", vec![item("cell", "Your sign-in link", 187, 150)]),
            screen("gmail", "", mail()),
            obj! {
                "status" => "seen", "app" => "browser", "host" => "claude.ai", "size" => list![375, 667], "code" => "271828",
                "image" => list![obj! { "top" => 0, "bottom" => 334, "data" => "VVA=" }, obj! { "top" => 314, "bottom" => 667, "data" => "RE9XTg==" }],
                "said" => "信里的链接打开过了，记下了那一页的 6 位数字", "items" => list![item("textField", "Verification code", 187, 300)]
            },
            screen("browser", "claude.ai", vec![item("button", "Authorize", 187, 500)]),
            done(),
        ],
    );
    // 和脚本自己走完一样：stdout 上只有授权码
    assert_eq!((r.code, r.out.as_str()), (0, "good-ios-claude#st-secret-claude\n"), "{}", r.err);
    // 说给人听的：谁在接着做、用什么模型，每一步做了什么
    for line in [
        "正在启动 Gemini（账号 丁）",
        "Gemini 接手了（",
        "• Gemini 第 1 步：看屏幕",
        "• Gemini 第 2 步：填邮箱",
        "• Gemini 第 3 步：点「Continue」",
        "• Gemini 第 4 步：打开 Gmail",
        "• Gemini 第 5 步：点「Your sign-in link」",
        "• Gemini 第 6 步：打开信里的链接，记下验证码",
        "• Gemini 第 7 步：填验证码",
        "• Gemini 第 8 步：点「Authorize」",
    ] {
        says(&r, line);
    }
    // 起它：真的 cca 起 agy 的那条命令，在一个空文件夹里；环境只带该带的
    let start = &fx.heard("start")[0];
    let args: Vec<&str> = start["args"].list().iter().map(|a| a.str()).collect();
    assert_eq!(args, ["agy", &format!("@{D}"), "--", "acp", "--sandbox"]);
    let env = &start["env"];
    assert!(!env["CCA_IOS_HELPER"].str().is_empty() && env["CCA_EVENTS"].str().ends_with(".ev"), "{}", env.compact());
    for no in ["SESSION_ONLY", "ANTHROPIC_API_KEY", "SSH_AUTH_SOCK"] {
        assert!(env.get(no).is_none(), "带上了 {no}");
    }
    // 限制：另一份数据目录里的设置只许用手机的工具，用户自己的放行、状态栏都不带；登录还是这个账号的
    let over = &fx.heard("overlay")[0];
    let allow = list!["mcp(cca_phone/*)"];
    let deny = list!["command(*)", "read_file(*)", "write_file(*)", "read_url(*)", "execute_url(*)"];
    assert_has(
        &over["settings"],
        obj! {
            "model" => "Gemini 4 Neon", "permissions" => obj! { "allow" => allow, "deny" => deny }, "enableTerminalSandbox" => true
        },
        "给它的设置",
    );
    assert!(over["settings"].get("statusLine").is_none());
    assert!(over["names"].list().iter().any(|n| n.str() == "antigravity-oauth-token"), "{}", over.compact());
    // 开对话：空文件夹里，工具一开头就给它，规矩接在系统提示后面
    let open = &fx.heard("open")[0];
    assert_eq!(open["cwd_names"].i64(), 0);
    let more = open["params"].path(&["_meta", "antigravity"]);
    assert_eq!(more["eagerMcpServers"], list!["cca_phone"]);
    assert!(more.path(&["systemPrompt", "append"]).str().contains("人机验证"), "{}", more.compact());
    assert_eq!(fx.heard("model")[0]["id"].str(), "gemini-helium-medium");
    // 请它做的：哪个账号、脚本停在哪、这一种登录怎么走
    let turn = fx.heard("turn")[0]["text"].str().to_string();
    for has in ["a@example.com", STUCK, "open，what=gmail", "mail_link", "Authorize"] {
        assert!(turn.contains(has), "没写 {has}：{turn}");
    }
    let tools: Vec<String> = fx.heard("tools")[0]["tools"].list().iter().map(|t| t["name"].str().to_string()).collect();
    assert_eq!(tools, ["look", "tap", "scroll", "type", "enter", "open", "mail_link", "wait", "give_up"]);
    // 它看到的：在前台的是什么、每一项的编号（接着往后排，前面的不重用），截图
    let used = fx.heard("used");
    let first = used[0]["text"].str();
    assert_eq!(
        first,
        "在前台的：Chrome，网页是 claude.ai 的。屏幕 375×667，上面有（编号 种类 文字 @位置）：\n1 textField「Email」，光标在这里 @187,300\n\
         2 button「Continue」，灰的 @187,360\n3 button（ic_menu） @350,40"
    );
    let jpeg = |data: &str| obj! { "type" => "image", "data" => data, "mimeType" => "image/jpeg" };
    assert_eq!(used[0]["images"], list![jpeg("U0NSRUVO")]);
    // 大的一屏切成几张：各是哪一段写在最后
    assert_eq!(used[5]["images"], list![jpeg("VVA="), jpeg("RE9XTg==")]);
    assert!(
        used[5]["text"].str().ends_with("截图切成 2 张，从上到下是 y 0–334、314–667（前后重着一点）。"),
        "{}",
        used[5].compact()
    );
    assert!(
        used[1]["text"].str().contains("4 textField「Email」，里面是「a@example.com」 @187,300\n5 button「Continue」 @187,360"),
        "{}",
        used[1].compact()
    );
    assert_eq!(used[2]["with"], obj! { "n" => 5 });
    // 手机上做的：点的是它说的那一项（连同在哪），要填的由脚本自己有的；信里链接后面的数字它没见过，填的时候 cca 自己带上
    let steps = fx.steps();
    assert_eq!(steps[1], obj! { "do" => "type", "what" => "email", "enter" => false });
    assert_eq!(steps[2], obj! { "do" => "tap", "item" => item("button", "Continue", 187, 360) });
    assert_eq!(steps[5], obj! { "do" => "mail_link" });
    assert_eq!(steps[6], obj! { "do" => "type", "what" => "code", "code" => "271828", "enter" => true });
    assert!(!fx.told().concat().contains("271828"), "数字给它看了");
    assert!(fx.told()[5].starts_with("信里的链接打开过了"), "{}", fx.told()[5]);
    assert_eq!(used.last().unwrap()["text"].str(), "登录这边已经有结果了：停下，不用再做了。");
    // 它的对话不出现在这个账号的 /resume 里
    let notes = gemini_dir(&fx.home, D).join("antigravity-cli/annotations");
    assert_eq!(std::fs::read_dir(notes).unwrap().count(), 1);
}

fn chatgpt_and_google_logins(t: &mut Ctx) {
    // ChatGPT：验证码是它从信里看到的，横杠、空格去掉；不是数字的不收
    let fx = Fx::new(t, "codex");
    let r = fx.helped(
        &[
            use_tool("type", obj! { "what" => "password" }),
            use_tool("type", obj! { "what" => "code" }),
            use_tool("type", obj! { "what" => "code", "code" => "see the mail" }),
            use_tool("type", obj! { "what" => "code", "code" => " 314-159 " }),
        ],
        &[screen("browser", "auth.openai.com", vec![]), done()],
    );
    assert_eq!((r.code, r.out.as_str()), (0, "good-ios-codex#st-secret-codex\n"), "{}", r.err);
    let steps = fx.steps();
    assert_eq!(steps.len(), 2, "参数不对的没到手机上：{steps:?}");
    assert_eq!(steps[1], obj! { "do" => "type", "what" => "code", "code" => "314159", "enter" => false });
    let told = fx.told();
    assert!(told[1].contains("还没有验证码") && told[2].contains("4 到 8 位数字"), "{told:?}");
    let turn = fx.heard("turn")[0]["text"].str().to_string();
    assert!(turn.contains("b@example.com") && turn.contains("Codex") && !turn.contains("mail_link"), "{turn}");
    assert!(fx.heard("tools")[0]["tools"].list().iter().all(|t| t["name"].str() != "mail_link"));
    // Google：登录的是丙，请的是丁
    let fx = Fx::new(t, "agy");
    fx.flag("swipt_code", "4/good-ios-agy");
    let at = || use_tool("tap", obj! { "x" => 187, "y" => "500" });
    let r = fx.helped(&[at(), use_tool("look", obj! {}), at()], &[screen("browser", "accounts.google.com", vec![]), done()]);
    assert_eq!(
        (r.code, r.out.as_str()),
        (0, "https://antigravity.google/oauth-callback?code=4/good-ios-agy&state=st-secret-agy\n"),
        "{}",
        r.err
    );
    assert!(fx.told()[0].contains("先 look"), "没看过屏幕就照坐标点");
    assert_eq!(fx.steps(), [obj! { "do" => "look" }, obj! { "do" => "tap", "at" => list![187, 500] }]);
    assert!(fx.heard("turn")[0]["text"].str().contains("要登录的账号：c@example.com"));
}

fn nothing_secret_is_told(t: &mut Ctx) {
    let fx = Fx::new(t, "claude");
    // 脚本为什么停下、页面上、出错的话里正好写着登录网址、state
    fx.flag("swipt_stuck", &format!("停在 {} 那一页", state_of("claude")));
    let r = fx.helped(
        &[use_tool("look", obj! {}), tap("Copy"), use_tool("look", obj! {})],
        &[
            screen(
                "browser",
                "claude.ai",
                vec![
                    obj! { "role" => "staticText", "label" => "{url}", "at" => list![187, 100] },
                    obj! { "role" => "textField", "label" => "Address", "value" => "x {state} y", "at" => list![187, 20] },
                    item("button", "Copy", 187, 140),
                ],
            ),
            obj! { "status" => "error", "error" => "没有点成：{url}", "stuck" => true },
            done(),
        ],
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let told = fx.told();
    assert!(told[0].contains("1 staticText「…」") && told[0].contains("x … y"), "{}", told[0]);
    assert!(told[1].contains("没有点成"), "{}", told[1]);
    // 收到的全部：参数、环境、设置、说明、请它做的、工具回的，都没有这几样
    let all = fsx::read_text(fx.sb.home.join("helper.log"));
    for no in [oauth_url("claude"), state_of("claude"), "good-ios-claude".into(), "sk-not-for-others".into()] {
        assert!(!all.contains(&no), "给它看了 {no}");
    }
    // swipt 的命令行里也没有
    assert!(!fsx::read_text(fx.sb.home.join("swipt.log")).contains(&state_of("claude")));
}

/// Codex 给出登录网址以后自己只等 10 分钟：剩下的不够了就不请，请了的只做到那以前，要人来的说最晚几点做完
fn codex_waits_ten_minutes(t: &mut Ctx) {
    let given = |fx: &Fx, ago: u64| {
        let f = std::fs::File::options().write(true).open(&fx.url).unwrap();
        f.set_modified(std::time::SystemTime::now() - Duration::from_secs(ago)).unwrap();
    };
    let d = ident(email_of(D));
    let fx = Fx::new(t, "codex");
    given(&fx, 500);
    let r = fx.script("start");
    assert_eq!(r.code, 1);
    says(&r, &format!("完成登录失败：{STUCK}"));
    // 停下的时候还早，选账号花了太久
    given(&fx, 0);
    fx.stopped();
    given(&fx, 500);
    let r = fx.assist(&d);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    says(&r, "请 Gemini 接着做也没成：Codex 的登录只等 10 分钟，剩下的时间不够了");
    assert!(fx.heard("start").is_empty(), "没有请它");
    // 还来得及：说的是真的还能做多久
    given(&fx, 300);
    fx.plays(&[use_tool("look", obj! {})], &[done()]);
    let r = fx.assist(&d);
    assert_eq!((r.code, r.out.as_str()), (0, "good-ios-codex#st-secret-codex\n"), "{}", r.err);
    says(&r, "最多 40 步、5 分钟");
    // 停下来要人的打印为什么、那是几点（这台机器上的时间），bash 的那一问照它说：请来的说要人的、脚本自己停下来的都是
    let mut fx = Fx::new(t, "codex");
    fx.sb.set_env("TZ", "UTC-8");
    given(&fx, 60);
    let at = std::fs::metadata(&fx.url).unwrap().modified().unwrap().duration_since(std::time::UNIX_EPOCH).unwrap();
    let till = iso(at.as_secs_f64() + 600.0 + 8.0 * 3600.0)[11..16].to_string();
    let r = fx.helped(&[use_tool("give_up", obj! { "reason" => "要用触控 ID", "human" => true })], &[]);
    assert_eq!((r.code, r.out), (20, format!("Gemini 停在这里：要用触控 ID\n{till}\n")), "{}", r.err);
    fx.flag("swipt_stuck", r#"{"status": "need_human", "reason": "apple", "detail": "停在 Apple 的那一页"}"#);
    let r = fx.script("start");
    assert_eq!((r.code, r.out), (20, format!("停在 Apple 的那一页\n{till}\n")), "{}", r.err);
    // 别的两种一直等着
    let fx = Fx::new(t, "claude");
    given(&fx, 9000);
    fx.stopped();
}

fn it_gives_up(t: &mut Ctx) {
    let fx = Fx::new(t, "claude");
    let quit = |human: bool| use_tool("give_up", obj! { "reason" => "停在拼图验证那一页", "human" => human });
    // 要人做一步的：和脚本停下来要人时一样，退出码 20，做完了接着走
    let r = fx.helped(&[use_tool("look", obj! {}), quit(true)], &[]);
    assert_eq!((r.code, r.out.as_str()), (20, "Gemini 停在这里：停在拼图验证那一页\n"), "{}", r.err);
    says(&r, &format!("{PHONE}（Chrome）：Gemini 停在这里：停在拼图验证那一页"));
    assert_eq!(fx.steps().len(), 1);
    // 人做完了又停住了：还能再请一回；第三回就不请了
    let r = fx.helped(&[quit(false)], &[]);
    assert_eq!((r.code, r.out.as_str()), (1, ""));
    says(&r, &format!("完成登录失败：{STUCK}；请 Gemini 接着做也没成：停在拼图验证那一页"));
    let r = fx.script("start");
    assert_eq!(r.code, 1);
    says(&r, &format!("完成登录失败：{STUCK}"));
    // 本来就是停下来要人的（找不到信）：它没做成，还是请人
    let fx = Fx::new(t, "claude");
    fx.flag("swipt_stuck", r#"{"status": "need_human", "reason": "mail", "detail": "没等到 Claude 的信", "stuck": true}"#);
    let r = fx.helped(&[use_tool("give_up", obj! {})], &[]);
    assert_eq!((r.code, r.out.as_str()), (20, "没等到 Claude 的信\n"));
    says(&r, "请 Gemini 接着做也没成：它没有说为什么");
    says(&r, "没等到 Claude 的信");
}

fn steps_that_fail(t: &mut Ctx) {
    // 参数不对的不碰手机；做成一步，前面没做成的就不算数了
    let fx = Fx::new(t, "claude");
    let bad = [
        (use_tool("tap", obj! {}), "要给 n"),
        (use_tool("tap", obj! { "n" => 9 }), "没有编号 9"),
        (use_tool("tap", obj! { "n" => 0 }), "没有编号 0"),
    ];
    let more = [
        (use_tool("tap", obj! { "x" => 800, "y" => 20 }), "截图里的像素，这张截图是 375×667"),
        (use_tool("open", obj! { "what" => "settings" }), "what 是 login、browser"),
        (use_tool("fly", obj! {}), "没有 fly 这个工具"),
    ];
    let mut acts: Vec<Value> = bad.iter().map(|x| x.0.clone()).collect();
    acts.push(use_tool("look", obj! {}));
    acts.extend(more.iter().map(|x| x.0.clone()));
    acts.push(use_tool("look", obj! {}));
    let look = || screen("browser", "claude.ai", vec![]);
    let r = fx.helped(&acts, &[look(), done()]);
    assert_eq!(r.code, 0, "{}", r.err);
    assert_eq!(fx.steps().len(), 2);
    let used = fx.heard("used");
    for (at, (_, why)) in bad.iter().enumerate().chain(more.iter().enumerate().map(|(i, x)| (i + 4, x))) {
        assert!(used[at]["bad"].bool() && used[at]["text"].str().contains(why), "{}", used[at].compact());
    }
    // 连着 4 步没做成：算了。没连上手机的原因（地址这些）只给人看
    let fx = Fx::new(t, "claude");
    let miss = |why: &str| obj! { "status" => "error", "error" => why, "stuck" => true };
    let r = fx.helped(
        &vec![use_tool("scroll", obj! { "up" => true }); 6],
        &[
            miss("被键盘挡住了"),
            obj! { "dead" => "ssh: connect to host 192.0.2.10 port 22" },
            miss("还是挡着"),
            miss("最后这次也不行"),
        ],
    );
    assert_eq!(r.code, 1);
    says(&r, "请 Gemini 接着做也没成：连着 4 步没有做成，最后一次：最后这次也不行");
    says(&r, "没有做成：连接 iOS 设备 iPhone-SE3-1 失败");
    assert_eq!(fx.steps(), vec![obj! { "do" => "scroll", "up" => true }; 4]);
    let told = fx.told();
    assert!(told[0].contains("被键盘挡住了") && told[1] == "手机没连上，这一步没有做成", "{told:?}");
    assert!(!told.concat().contains("192.0.2.10"));
    // 再试也没用的（没有 stuck）：马上停下
    let fx = Fx::new(t, "claude");
    let r = fx.helped(&vec![use_tool("look", obj! {}); 3], &[obj! { "status" => "error", "error" => "登录页说这个账号停用了" }]);
    assert_eq!((r.code, fx.steps().len()), (1, 1));
    says(&r, "请 Gemini 接着做也没成：登录页说这个账号停用了");
}

fn it_only_gets_so_far(t: &mut Ctx) {
    // 40 步
    let fx = Fx::new(t, "claude");
    let r = fx.helped(&vec![use_tool("wait", obj! { "seconds" => 99 }); 45], &[]);
    assert_eq!(r.code, 1);
    says(&r, "走了 40 步还没有登录完");
    assert_eq!(fx.steps(), vec![obj! { "do" => "wait", "seconds" => 15 }; 40]);
    // 时间
    let mut fx = Fx::new(t, "claude");
    fx.sb.set_env("CCA_IOS_HELP_WAIT", "1.5");
    let r = fx.helped(&[use_tool("look", obj! {}), obj! { "hang" => true }], &[]);
    assert_eq!(r.code, 1);
    says(&r, "请 Gemini 接着做也没成：时间到了还没有登录完");
    // 没做完就停下来说话：叫它接着做，三次还是这样就算了
    let fx = Fx::new(t, "claude");
    let stop = || obj! { "stop" => true };
    let talk = |s: &str| obj! { "say" => s };
    let r = fx.helped(
        &[talk("我先想想"), use_tool("look", obj! {}), stop(), talk("登录好了"), stop(), stop(), talk("真的好"), talk("了")],
        &[],
    );
    assert_eq!(r.code, 1);
    says(&r, "请 Gemini 接着做也没成：它没做完就停下了：真的好了");
    let turns = fx.heard("turn");
    assert_eq!(turns.len(), 4);
    assert!(turns[1..].iter().all(|t| t["text"].str().starts_with("登录还没有做完")), "{turns:?}");
}

fn what_agy_asks_for(t: &mut Ctx) {
    let fx = Fx::new(t, "claude");
    let ask = |n: &str| obj! { "ask" => n };
    let r = fx.helped(
        &[ask("mcp_cca_phone_tap"), ask("run_command"), ask("mcp_other_look"), ask("mcp_cca_phone"), use_tool("look", obj! {})],
        &[done()],
    );
    assert_eq!(r.code, 0, "{}", r.err);
    let got: Vec<String> = fx.heard("permission").iter().map(|v| v["answer"]["optionId"].str().to_string()).collect();
    assert_eq!(got, ["yes", "no", "no", "no"], "只许用手机的工具，每次只许这一次");
}

fn agy_that_does_not_work(t: &mut Ctx) {
    let why = |r: &Ran, said: &str| {
        assert_eq!((r.code, r.out.as_str()), (1, ""), "{}", r.err);
        says(r, &format!("完成登录失败：{STUCK}；请 Gemini 接着做也没成：{said}"));
    };
    // 请求没成：agy 单独说一句，不算它停下了
    let fx = Fx::new(t, "claude");
    let r = fx.helped(&[obj! { "broke" => "Internal error encountered." }], &[]);
    why(&r, "Internal error encountered.");
    assert_eq!(fx.heard("turn").len(), 1);
    // cca 没让它启动：说的是 cca 给的原因
    let fx = Fx::new(t, "claude");
    fx.flag("helper_refuse", "节点「US-B」不在路由器上");
    why(&fx.helped(&[], &[]), "节点「US-B」不在路由器上");
    // 自己退出了
    let fx = Fx::new(t, "claude");
    why(&fx.helped(&[use_tool("look", obj! {}), obj! { "quit" => 3 }], &[]), "它退出了");
    // 这个账号没有 Helium：说一句，照它平时用的
    let fx = Fx::new(t, "claude");
    fx.flag("helper_models", "gemini-4-neon-medium gemini-4-neon-high");
    let r = fx.helped(&[use_tool("look", obj! {})], &[done()]);
    assert_eq!(r.code, 0, "{}", r.err);
    says(&r, "没有 gemini-helium，照它平时用的模型");
    assert!(fx.heard("model").is_empty());
}

fn the_user_stops_it(t: &mut Ctx) {
    // 按停止（App 给整个进程组发 SIGTERM；它自己一个会话，由 ios-assist 结束）：手机正操作着的时候，还有它断开了也不退的时候
    let look = || use_tool("look", obj! {});
    let held = obj! { "hold" => true, "status" => "seen" };
    let busy = |fx: &Fx| !fx.steps().is_empty();
    let deaf = |fx: &Fx| !fx.heard("deaf").is_empty();
    for (acts, steps, then) in
        [(vec![look(), look()], vec![held], &busy as &dyn Fn(&Fx) -> bool), (vec![look(), obj! { "deaf" => true }], vec![], &deaf)]
    {
        let fx = Fx::new(t, "claude");
        fx.stopped();
        let hold = fx.flag("swipt_hold", "");
        fx.plays(&acts, &steps);
        let mut c = fx.sb.helper(["ios-assist", fx.key, &fx.url, &fx.session, &ident(email_of(D))]);
        let mut child = c.session(kit::proc::Session::New).spawn().unwrap();
        fsx::wait_for("正做着", T, || then(&fx));
        let agy = fx.heard("start")[0]["pid"].i64();
        assert!(alive(agy));
        child.signal_group(libc::SIGTERM).unwrap();
        let over = child.wait_timeout(T).unwrap().expect("停下了");
        assert_eq!(over.shell(), 130);
        fsx::wait_for("agy 结束了", T, || !alive(agy));
        fx.nothing_left();
        std::fs::remove_file(hold).unwrap();
    }
}

fn only_its_own_agy_gets_in(t: &mut Ctx) {
    let fx = Fx::new(t, "claude");
    fx.stopped();
    fx.flag("swipt_hold", "");
    fx.plays(&[use_tool("look", obj! {})], &[obj! { "hold" => true, "done" => true }]);
    let mut c = fx.sb.helper(["ios-assist", fx.key, &fx.url, &fx.session, &ident(email_of(D))]);
    let mut child = c.spawn().unwrap();
    fsx::wait_for("手机上正做着", T, || !fx.steps().is_empty());
    let sock = std::fs::read_dir(fx.home.join("ios")).unwrap().flatten().map(|e| e.path());
    let sock = sock.into_iter().find(|p| p.extension().is_some_and(|x| x == "sock")).expect("听着的 socket");
    // 别的进程连得上（同一个用户），说什么都没有回话、马上断开
    let mut s = UnixStream::connect(&sock).unwrap();
    s.set_read_timeout(Some(T)).unwrap();
    let _ = s.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/call\",\"params\":{\"name\":\"give_up\",\"arguments\":{\"reason\":\"x\"}}}\n");
    let mut got = String::new();
    let open = s.read_to_string(&mut got).is_err_and(|e| matches!(e.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut));
    assert_eq!((got.as_str(), open), ("", false));
    std::fs::remove_file(fx.sb.home.join("swipt_hold")).unwrap();
    assert_eq!(child.wait_timeout(T).unwrap().expect("做完了").shell(), 0);
    fx.nothing_left();
}

fn no_limits_no_start(t: &mut Ctx) {
    // bash 起它以前问的：没有这一次登录的编号（环境里自己写的）、请的不是 Antigravity，都没有参数、只有原因（bash 就不启动）
    let mut fx = Fx::new(t, "agy");
    fx.sb.set_env("CCA_IOS_HELPER", "abcd1234");
    let ask = |fx: &Fx, key: &str| {
        sandbox::shell_vars(&fx.ok(&["launch-args", key, "--", "acp", "--sandbox"]).replace("LAUNCH_ARGS=()", "LAUNCH_ARGS="))
    };
    let v = ask(&fx, D);
    assert_eq!((v["LAUNCH_ARGS"].as_str(), v["LAUNCH_NOTE"].as_str()), ("", "没有要它接着做的登录"));
    assert!(!fx.home.join("ios/abcd1234.agy").exists());
}
