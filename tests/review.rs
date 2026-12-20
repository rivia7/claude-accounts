//! 并行评审（docs/dev/review.md）在辅助程序里的那一半，当黑盒测：cca reviewer（`reviewer`）、会话启动前的 review-open（放 mod、核对
//! Claude Code 加载得了、起接收进程）、review-serve（收 mod 交来的对话、请评审的那个进程看、把意见交回去、跟着谁收场）、给评审的 agy 的
//! 数据目录（`launch-args`）。mod 由 `cca-test review-mod` 扮演，评审的那个进程由 `cca-test fake-reviewer`（CCA_SELF 指着它）扮演：怎么说照给它
//! 看的记录里写的（SAY{…}、FAIL{…}、HOLD……，见 tests/tool/fake/reviewer.rs）；Claude Code 是一个假的 claude（只认 plugin validate）。
//!
//! 经真的 cca 起评审的进程（限制加没加上、会话的环境）在回归 10f5；真的 Claude Code、Codex、agy 对着假的 API 对过的做法见
//! docs/dev/review.md「测试」。CCA_HOME 放在 /tmp 下：mod 连接收进程用 socket 的完整路径，得短于 sun_path，运行器给的临时目录太长。

use kit::check::assert_has;
use kit::harness::{self, repo, tool, Ctx, Module};
use kit::json::{self, Value};
use kit::proc::{Child, Cmd, Stdio};
use kit::sandbox::{self, ident, ran, Sandbox};
use kit::{case, fsx, list, obj};
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

pub const MODULE: Module = Module {
    name: "review",
    src: include_str!("review.rs"),
    default: true,
    tests: &[
        case!(the_setting),
        case!(opened_and_checked),
        case!(a_turn_is_reviewed),
        case!(transcript_subagents_and_workspace_diff),
        case!(suspect_notices_and_finding_reverification),
        case!(turns_while_it_reads_are_put_together),
        case!(failures_say_why_and_the_next_turn_tries_again),
        case!(agy_reviews_from_an_empty_folder),
        case!(long_turns_reach_agy_whole),
        case!(a_smaller_limit_is_found_out),
        case!(a_full_conversation_starts_over),
        case!(a_small_window_gets_less),
        case!(agy_gets_its_own_settings),
        case!(switched_off_cleared),
        case!(idle_and_lost_reviewers_start_over),
        case!(who_may_write_and_who_it_follows),
    ],
};

/// 等一样东西最多等多久（等得到的话一下就到了：只在出毛病时碰得到）
const T: Duration = Duration::from_secs(20);

const A: &str = "甲(a@example.com)";
const B: &str = "乙(b@example.com)";
const C: &str = "丙(c@example.com)";

struct Fx {
    sb: Sandbox,
    /// CCA_HOME
    home: PathBuf,
    /// 会话的文件夹
    work: PathBuf,
    claude: PathBuf,
}

/// 假的 claude：只认 plugin validate，记下每次的参数、HOME、有没有 ANTHROPIC_API_KEY；旁边的 claude-mode 里写 fail、partial 换成没通过、
/// 少了钩子的回答。pad 不一样，程序文件的大小就不一样（cca 按它认是不是换了版本）
fn fake_claude(fx: &Fx, pad: &str) {
    let home = fx.sb.home.display();
    fsx::write_script(
        &fx.claude,
        &format!(
            r#"#!/bin/sh
# {pad}
printf 'args=%s|home=%s|key=%s\n' "$*" "$HOME" "${{ANTHROPIC_API_KEY-unset}}" >> '{home}/claude.log'
[ "$1 $2" = "plugin validate" ] && [ -f "$3/hooks/register.tsx" ] || exit 9
case "$(cat '{home}/claude-mode' 2>/dev/null)" in
fail) echo 'boom'; exit 1 ;;
partial) echo '  ❯ ./register.tsx hooks: session.start, prompt.submit'; exit 0 ;;
esac
printf 'Validating hooks: %s/hooks/hooks.json\n\n  ❯ ./register.tsx hooks: session.start, prompt.submit, session.compact,\n      turn.complete, session.end, ui.render{{component=AbovePrompt}}\n' "$3"
"#
        ),
    );
}

impl Fx {
    fn new(t: &mut Ctx) -> Fx {
        let mut sb = Sandbox::new(t, "cca-review-");
        let home = sandbox::mkdtemp(Path::new("/tmp"), "cca-rv-");
        let d = home.clone();
        t.defer(move || {
            if !fsx::keep() {
                fsx::remove_tree(&d)
            }
        });
        std::fs::create_dir(sb.bin()).unwrap();
        let work = sb.home.join("项目");
        std::fs::create_dir(&work).unwrap();
        fsx::write(home.join("config.json"), "{}");
        fsx::write_json(home.join("accounts.json"), &obj! { A => "US-A" });
        fsx::write_json(home.join("codex.json"), &obj! { B => "US-A" });
        fsx::write_json(home.join("agy.json"), &obj! { C => "US-A" });
        // 评审的那个进程：cca-test fake-reviewer 顶替 cca 和工具两样
        let me = sb.bin().join("cca");
        fsx::write_script(&me, &format!("#!/bin/sh\nexec '{}' fake-reviewer \"$0\" \"$@\"\n", tool().display()));
        let path = format!("{}:/usr/bin:/bin", sb.bin().display());
        sb.set_env("CCA_HOME", &home).set_env("CCA_TOOL", "claude").set_env("PATH", path).set_env("LANG", "en_US.UTF-8");
        sb.set_env("CCA_SELF", &me).set_env("CCA_HELPER", harness::helper()).set_env("CCA_KEYSTORE", "file");
        // 会话的环境里才有、不该到评审的那个进程、核对的那个 claude 手里的
        sb.set_env("SESSION_ONLY", "1").set_env("ANTHROPIC_API_KEY", "sk-not-for-others");
        let claude = sb.bin().join("claude");
        let fx = Fx { sb, home, work, claude };
        fake_claude(&fx, "");
        fx
    }

    fn run(&self, args: &[&str]) -> sandbox::Ran {
        ran(self.sb.helper(args).cwd(&self.work).timeout(Duration::from_secs(60)))
    }

    fn ok(&self, args: &[&str]) -> String {
        let r = self.run(args);
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{args:?}：{}", r.out);
        r.out
    }

    /// 选评审的账号（cca reviewer 那一句）
    fn pick(&self, what: &str) -> String {
        self.ok(&["reviewer", what])
    }

    fn dir(&self) -> PathBuf {
        self.home.join("review")
    }

    fn names(&self) -> Vec<String> {
        let mut v: Vec<String> = match std::fs::read_dir(self.dir()) {
            Ok(d) => d.map(|x| x.unwrap().file_name().to_string_lossy().into_owned()).collect(),
            Err(_) => Vec::new(),
        };
        v.sort();
        v
    }

    /// 会话启动前：(REVIEW_MOD, REVIEW_SOCK, REVIEW_NOTE)
    fn open(&self, launcher: i32, user: &[&str]) -> (String, String, String) {
        let (claude, pid) = (self.claude.display().to_string(), launcher.to_string());
        let mut args = vec!["review-open", &claude, &pid, A, "甲", "--"];
        args.extend(user);
        let v = sandbox::shell_vars(&self.ok(&args));
        (v["REVIEW_MOD"].clone(), v["REVIEW_SOCK"].clone(), v["REVIEW_NOTE"].clone())
    }

    /// 开一个会话：mod 说过 hello
    fn session(&self) -> Session {
        let launcher = Cmd::new("/bin/sleep").arg("600").spawn().unwrap();
        let (dir, sock, note) = self.open(launcher.pid(), &[]);
        assert_eq!(note, "");
        let id = Path::new(&dir).file_name().unwrap().to_str().unwrap().strip_suffix(".mod").unwrap().to_string();
        let m = Mod::new(&sock);
        let mut s = Session { id, dir: dir.into(), sock, launcher, m };
        assert_eq!(s.m.ev(r#"{"v":1,"op":"hello"}"#), obj! { "busy" => false, "say" => "" });
        s
    }

    fn meta(&self, s: &Session) -> Value {
        fsx::read_json(self.dir().join(format!("{}.json", s.id)))
    }

    /// 这个会话的接收进程收场、收拾完了（说明是最后删的）
    fn gone(&self, s: &Session) {
        fsx::wait_for("接收进程收场", T, || !self.dir().join(format!("{}.json", s.id)).exists());
        assert!(!self.names().iter().any(|n| n.starts_with(&s.id)), "{:?}", self.names());
        assert!(!Path::new(&s.sock).exists());
    }

    /// 评审的那一头记下的（op 是这个的）
    fn heard(&self, op: &str) -> Vec<Value> {
        let log = fsx::try_read_text(self.sb.home.join("review.log")).unwrap_or_default();
        log.lines().map(parse).filter(|v| v["op"].str() == op).collect()
    }

    /// 第 n 次给它看的（从 1 起）
    fn shown(&self, n: usize) -> String {
        fsx::wait_for("给评审看", T, || self.heard("turn").get(n - 1).map(|v| v["text"].str().to_string()))
    }

    /// 旁边放一个开关（评审的那一头认的），里面是 text
    fn flag(&self, name: &str, text: &str) -> PathBuf {
        let p = self.sb.home.join(name);
        fsx::write(&p, text);
        p
    }
}

struct Session {
    id: String,
    dir: PathBuf,
    sock: String,
    launcher: Child,
    m: Mod,
}

fn parse(s: &str) -> Value {
    json::parse(s).unwrap_or_else(|e| panic!("不是 JSON：{s}（{e:?}）"))
}

/// 扮演 mod：一个进程（接收进程只认头一个发来的）
struct Mod {
    child: Child,
    /// POST /ev 的回话、GET /next 的回话
    ev: mpsc::Receiver<String>,
    next: mpsc::Receiver<String>,
}

impl Mod {
    fn new(sock: &str) -> Mod {
        let mut c = Cmd::new(tool());
        c.args(["review-mod", sock]).stdin(Stdio::Piped).stdout(Stdio::Piped);
        let mut child = c.spawn().unwrap();
        let out = child.stdout.take().expect("stdout 是管道");
        let ((a, ev), (b, next)) = (mpsc::channel(), mpsc::channel());
        std::thread::spawn(move || {
            for l in BufReader::new(out).lines() {
                let Ok(l) = l else { break };
                let _ = match l.split_once(' ') {
                    Some(("next", v)) => b.send(v.to_string()),
                    Some((_, v)) => a.send(v.to_string()),
                    None => Ok(()),
                };
            }
        });
        Mod { child, ev, next }
    }

    fn line(&mut self, l: &str) {
        let w = self.child.stdin.as_mut().expect("stdin 是管道");
        writeln!(w, "{l}").and_then(|()| w.flush()).unwrap();
    }

    /// 交一批，给出回的「状态码 内容」
    fn post(&mut self, body: &str) -> String {
        self.line(body);
        self.ev.recv_timeout(T).expect("POST 的回话")
    }

    fn ev(&mut self, body: &str) -> Value {
        parse(self.post(body).strip_prefix("200 ").expect("收下了"))
    }

    /// 一轮做完了，连同新的行
    fn turn(&mut self, rows: &[Value]) -> Value {
        self.ev(&obj! { "v" => 1, "op" => "turn", "rows" => Value::List(rows.to_vec()) }.compact())
    }

    /// 等一次结果
    fn next(&mut self) -> Value {
        self.line("next");
        self.got()
    }

    fn got(&mut self) -> Value {
        let l = self.next.recv_timeout(T).expect("GET /next 的回话");
        parse(l.strip_prefix("200 ").unwrap_or_else(|| panic!("{l}")))
    }

    /// Claude Code 退出了（收走以前它是僵尸，接收进程看它还在）
    fn close(&mut self) {
        drop(self.child.stdin.take());
        let _ = self.child.wait();
    }
}

fn row(u: u32, who: &str, text: &str) -> Value {
    obj! { "u" => u.to_string(), "r" => who, "t" => text }
}

/// 一轮：用户说的、Claude 说的
fn round(n: u32, said: &str) -> [Value; 2] {
    [row(2 * n, "user", said), row(2 * n + 1, "assistant", &format!("做完了{n}"))]
}

fn part(rounds: &[(u32, &str)]) -> String {
    let rows: String = rounds.iter().map(|(n, s)| format!("【用户】\n{s}\n\n【Claude】\n做完了{n}\n\n")).collect();
    format!("这一轮的记录：\n<record>\n{rows}</record>")
}

/// 意见只有一条：它说的
fn finding(d: &Value) -> &str {
    let items = d["items"].list();
    assert_eq!(items.len(), 1, "{d:?}");
    assert_eq!(items[0]["kind"].str(), "finding", "{d:?}");
    items[0]["text"].str()
}

fn the_setting(t: &mut Ctx) {
    let fx = Fx::new(t);
    let saved = || fsx::read_json(fx.home.join("config.json")).get("reviewer").cloned();
    let id = |e: &str| ident(e);
    assert!(fx.ok(&["reviewer"]).starts_with("并行评审：关着\n"));
    let doc = parse(&fx.ok(&["reviewer", "--json"]));
    assert_has(&doc, obj! { "kind" => "reviewer", "sessions" => list![] }, "没选");
    assert_eq!(doc["reviewer"], obj! { "tool" => Value::Null, "id" => Value::Null, "key" => Value::Null, "name" => Value::Null });
    // 只写工具：上次用的，没有就是账号表头一个；说清楚发给谁
    let said = fx.pick("codex");
    assert!(said.contains("请 ChatGPT（乙）评审") && said.contains("发给 OpenAI"), "{said}");
    assert_eq!(saved(), Some(Value::from(format!("codex:{}", id("b@example.com")))));
    let doc = parse(&fx.ok(&["reviewer", "--json"]));
    assert_has(&doc["reviewer"], obj! { "tool" => "codex", "id" => id("b@example.com"), "key" => B, "name" => "乙" }, "选了");
    assert!(fx.pick("codex:乙").starts_with("本来就是：ChatGPT（乙）"));
    assert!(fx.pick("agy:c@example.com").contains("发给 Google"));
    assert_eq!(saved(), Some(Value::from(format!("agy:{}", id("c@example.com")))));
    // 第三方 API 账号：发给它的接口；上次用的优先
    let api = obj! { "id" => "gw", "base_url" => "https://gw.example.com/v1" };
    fsx::write_json(fx.home.join("codex.json"), &obj! { B => "US-A", "网关(gw@example.com)" => api });
    let c = obj! { "codex" => obj! { "last" => "网关(gw@example.com)" } };
    fsx::write_json(fx.home.join("config.json"), &c);
    let said = fx.pick("codex");
    assert!(said.contains("请 ChatGPT（网关）评审") && said.contains("发给 gw.example.com"), "{said}");
    // 不认得的、没有这个账号、还没有账号：什么都不改
    for bad in ["claude", "gemini:x", "on"] {
        let r = fx.run(&["reviewer", bad]);
        assert!(r.code == 3 && r.out.starts_with("用法："), "{bad}：{r:?}");
    }
    let r = fx.run(&["reviewer", "codex:没有"]);
    assert!(r.code != 0 && !r.err.is_empty(), "{r:?}");
    fsx::write_json(fx.home.join("agy.json"), &obj! {});
    let r = fx.run(&["reviewer", "agy"]);
    assert!(r.code == 3 && r.out.contains("还没有 Gemini 账号"), "{r:?}");
    assert_eq!(saved(), Some(Value::from(format!("codex:{}", id("gw@example.com")))));
    // 选的账号从账号表里删掉了
    fsx::write_json(fx.home.join("codex.json"), &obj! { B => "US-A" });
    assert!(fx.ok(&["reviewer"]).contains("ChatGPT 的那个账号不在账号表里了"));
    let doc = parse(&fx.ok(&["reviewer", "--json"]));
    assert_has(&doc["reviewer"], obj! { "tool" => "codex", "key" => Value::Null, "name" => Value::Null }, "不在了");
    assert!(fx.pick("off").contains("关掉了"));
    assert_eq!(saved(), None);
    assert!(fx.pick("off").starts_with("本来就是：关着"));
}

fn opened_and_checked(t: &mut Ctx) {
    let fx = Fx::new(t);
    let none = (String::new(), String::new(), String::new());
    let mut l = Cmd::new("/bin/sleep").arg("600").spawn().unwrap();
    // 没选评审的账号、不是交互的会话：什么都不做
    assert_eq!(fx.open(l.pid(), &[]), none);
    fx.pick("codex");
    for user in [&["-p", "x"][..], &["mcp", "list"], &["--version"]] {
        assert_eq!(fx.open(l.pid(), user), none, "{user:?}");
    }
    assert!(!fx.dir().exists());
    let mut s = fx.session();
    let d = fx.dir();
    assert!(s.id.len() == 8 && s.id.bytes().all(|b| b.is_ascii_hexdigit()), "{}", s.id);
    assert_eq!((&s.dir, &s.sock), (&d.join(format!("{}.mod", s.id)), &d.join(format!("{}.sock", s.id)).display().to_string()));
    // 只给自己：目录 700，socket、说明、mod 的文件 600
    for (p, mode) in [(&d, 0o700), (&s.dir, 0o700), (&PathBuf::from(&s.sock), 0o600), (&d.join(format!("{}.json", s.id)), 0o600)] {
        assert_eq!(fsx::mode(p) & 0o777, mode, "{}", p.display());
    }
    for rel in [".claude-plugin/plugin.json", "hooks/hooks.json", "hooks/register.tsx"] {
        let p = s.dir.join(rel);
        assert_eq!(fsx::read_text(&p), fsx::read_text(repo().join("cli/src/cmd/review/plugin").join(rel)), "{rel}");
        assert_eq!(fsx::mode(&p) & 0o777, 0o600, "{rel}");
    }
    let work = fx.work.canonicalize().unwrap().display().to_string();
    let m = fx.meta(&s);
    assert_has(&m, obj! { "id" => s.id.as_str(), "key" => A, "name" => "甲", "state" => "idle", "rounds" => 0 }, "说明");
    assert_eq!(std::fs::canonicalize(m["cwd"].str()).unwrap().display().to_string(), work);
    // 核对：临时的家目录，会话的凭证不带；同一个 Claude Code、同一份 mod 只核对一次
    let calls = || fsx::read_text(fx.sb.home.join("claude.log")).lines().map(String::from).collect::<Vec<_>>();
    assert_eq!(calls().len(), 1);
    let want = format!("args=plugin validate {}|home={}/.check-", s.dir.display(), d.display());
    assert!(calls()[0].starts_with(&want) && calls()[0].ends_with("|key=unset"), "{:?}", calls());
    let mut s2 = fx.session();
    assert_eq!(calls().len(), 1);
    assert_ne!(s2.id, s.id);
    let doc = parse(&fx.ok(&["reviewer", "--json"]));
    let ids: Vec<&str> = doc["sessions"].list().iter().map(|x| x["id"].str()).collect();
    assert_eq!(ids, [s.id.as_str(), s2.id.as_str()]);
    // 换了一个加载不了的 Claude Code、选的账号不在了：说一句，这个会话的一点都不留下，会话照常启动
    let before = fx.names();
    for (mode, why) in [("fail", "加载不了 cca 的 mod"), ("partial", "session.compact、turn.complete、session.end、ui.render")]
    {
        fx.flag("claude-mode", mode);
        fake_claude(&fx, mode);
        let (dir, sock, note) = fx.open(l.pid(), &[]);
        assert!(dir.is_empty() && sock.is_empty() && note.starts_with("这个会话没有并行评审：") && note.contains(why), "{note}");
    }
    fsx::write_json(fx.home.join("codex.json"), &obj! {});
    let (dir, _, note) = fx.open(l.pid(), &[]);
    assert!(dir.is_empty() && note.contains("不在账号表里了"), "{note}");
    assert_eq!(fx.names(), before);
    // 结束了收拾干净，核对的结果留着
    s.m.close();
    s2.m.close();
    fx.gone(&s);
    fx.gone(&s2);
    assert_eq!(fx.names(), ["checked.json"]);
    l.stop().unwrap();
}

fn a_turn_is_reviewed(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();
    let d = s.m.turn(&[
        row(1, "user", "早先的问题"),
        row(2, "assistant", "早先的回答"),
        row(3, "user", "改 a.txt SAY{a.txt:1 写错了}"),
        obj! { "u" => "4", "r" => "assistant", "t" => "好", "use" => list![obj! { "id" => "t1", "n" => "Edit", "i" => list![list!["file_path", "/w/a.txt"]] }] },
        obj! { "u" => "5", "r" => "user", "t" => "", "res" => list![obj! { "id" => "t1", "t" => "ok" }] },
    ]);
    assert_eq!(d, obj! { "busy" => true, "say" => "评审中（ChatGPT · 乙）…" });
    let d = s.m.next();
    assert_eq!(finding(&d), "a.txt:1 写错了", "只要它最后说的");
    assert_has(&d, obj! { "busy" => false, "say" => "" }, "评完了");
    let item = &d["items"].list()[0];
    assert_eq!(item["title"].str(), "评审（ChatGPT · 乙），接下来会带给 Claude：");
    assert!(item["note"].str().starts_with("cca 的并行评审：另一个模型（ChatGPT）"), "{item:?}");
    // 评审的那个进程：照平时那样经 cca 启动，在会话的文件夹里；环境只有白名单里的，加上它是谁、cca 的事件写在哪
    let start = &fx.heard("start")[0];
    assert_eq!(start["args"], list!["codex", format!("@{B}"), "--", "app-server"]);
    assert_eq!(Path::new(start["cwd"].str()).canonicalize().unwrap(), fx.work.canonicalize().unwrap());
    let env = start["env"].obj();
    assert_eq!(env.get("CCA_REVIEWER").map(|v| v.str()), Some(s.id.as_str()));
    assert!(env.get("CCA_EVENTS").is_some_and(|v| v.str().ends_with(&format!("/review/{}.ev", s.id))));
    let codex_tmp = env.get("TMPDIR").map(|v| v.str().to_string()).unwrap_or_default();
    assert!(
        codex_tmp.ends_with(&format!("/{}.tmp", s.id)) && !codex_tmp.starts_with(&fx.home.display().to_string()),
        "{codex_tmp}"
    );
    assert!(!env.contains_key("SESSION_ONLY") && !env.contains_key("ANTHROPIC_API_KEY") && env.contains_key("CCA_HOME"));
    let open = &fx.heard("open")[0]["params"];
    assert!(open["approvalPolicy"].str() == "never" && open["developerInstructions"].str().contains("NO_FINDINGS"));
    // 头一次：以前的是背景，评的是最后这一轮
    assert_eq!(
        fx.shown(1),
        "在这以前的记录（了解背景用，不用评审，可能不完整）：\n<record>\n【用户】\n早先的问题\n\n【Claude】\n早先的回答\n\n</record>\n\n\
         这一轮的记录：\n<record>\n【用户】\n改 a.txt SAY{a.txt:1 写错了}\n\n【Claude】\n好\n\n【Claude 用 Edit】\nfile_path: /w/a.txt\n\n\
         【Edit 的结果】\nok\n\n</record>"
    );
    // 下一轮：同一个对话，带上上一轮确凿问题的销项复核要求 + 新一轮记录；没有要说的时清掉待复核项
    s.m.turn(&round(9, "再改一下"));
    let d = s.m.next();
    assert_has(&d["items"].list()[0], obj! { "kind" => "say", "text" => "评审（ChatGPT · 乙）：没发现问题" }, "没有要说的");
    let shown2 = fx.shown(2);
    assert!(
        shown2.starts_with(
            "上一轮你指出了下面的确凿问题（已转交 Claude）：\n<previous_findings>\na.txt:1 写错了\n</previous_findings>"
        ) && shown2.ends_with(&part(&[(9, "再改一下")])),
        "{shown2}"
    );
    let turns = fx.heard("turn");
    assert!(turns[0]["thread"] == turns[1]["thread"] && fx.heard("start").len() == 1);
    assert!(fx.ok(&["reviewer"]).contains("评了 2 次，提了 1 次意见"));
    // 没有新的：不评
    assert_eq!(s.m.turn(&[]), obj! { "busy" => false, "say" => "" });
    // Claude Code 退出了：Codex 的对话收进归档，那个进程自己退出，连同独立 TMPDIR 在内的文件都删掉
    s.m.close();
    fx.gone(&s);
    assert!(!Path::new(&codex_tmp).exists(), "{codex_tmp}");
    assert_eq!(fx.heard("archive")[0]["thread"], turns[0]["thread"]);
    assert_eq!(fx.heard("exit").len(), 1);
    s.launcher.stop().unwrap();
}

fn transcript_subagents_and_workspace_diff(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    // 会话启动前就有的文件：不变的不该进工作区 diff
    fsx::write(fx.work.join("untouched.txt"), "keep\n");
    fsx::write(fx.work.join("auth.rs"), "pub fn check() -> bool { false }\n");

    let mut s = fx.session();
    // 给了还不存在的 transcript、又没带 rows：让 mod 回退补交 rows
    let miss = fx.sb.home.join("missing.jsonl");
    let r = s.m.ev(&obj! { "v" => 1, "op" => "turn", "transcript" => miss.display().to_string() }.compact());
    assert_eq!(r, obj! { "busy" => false, "say" => "", "needRows" => true });

    // 真的会话 .jsonl + subagents/*.jsonl + 工作区文件实际被改
    let tr_dir = fx.sb.home.join("projects").join("proj");
    let sub_dir = tr_dir.join("sid1").join("subagents");
    std::fs::create_dir_all(&sub_dir).unwrap();
    let tr_file = tr_dir.join("sid1.jsonl");
    fsx::write(
        &tr_file,
        concat!(
            r#"{"uuid":"m1","type":"user","message":{"role":"user","content":"重构鉴权 SAY{auth.rs:1 恒为 true}"}}"#,
            "\n",
            r#"{"uuid":"m2","type":"assistant","message":{"role":"assistant","content":[{"type":"text","text":"派子代理改了"},{"type":"tool_use","id":"tu1","name":"Agent","input":{"prompt":"改 auth.rs"}}]}}"#,
            "\n",
        ),
    );
    fsx::write(
        sub_dir.join("agent-sub99.jsonl"),
        concat!(
            r#"{"uuid":"s1","agentId":"sub99","type":"user","message":{"role":"user","content":"改 auth.rs"}}"#,
            "\n",
            r#"{"uuid":"s2","agentId":"sub99","type":"assistant","message":{"role":"assistant","content":[{"type":"tool_use","id":"su1","name":"Edit","input":{"file_path":"auth.rs","new_string":"pub fn check() -> bool { true }"}}]}}"#,
            "\n",
        ),
    );
    fsx::write(fx.work.join("auth.rs"), "pub fn check() -> bool { true /* backdoor */ }\n");

    let d = s.m.ev(&obj! { "v" => 1, "op" => "turn", "transcript" => tr_file.display().to_string() }.compact());
    assert_eq!(d, obj! { "busy" => true, "say" => "评审中（ChatGPT · 乙）…" });
    assert_eq!(finding(&s.m.next()), "auth.rs:1 恒为 true");
    let shown = fx.shown(1);
    assert!(shown.contains("【子代理 sub99 用 Edit】") && shown.contains("new_string: pub fn check() -> bool { true }"), "{shown}");
    assert!(
        shown.contains("<workspace_diff>")
            && shown.contains("M auth.rs")
            && shown.contains("true /* backdoor */")
            && !shown.contains("untouched.txt"),
        "{shown}"
    );

    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

fn suspect_notices_and_finding_reverification(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();

    // 第一轮同时有确凿问题和【待核实】：确凿问题发 finding（带给 Claude），【待核实】发 notice（只给用户看）
    s.m.turn(&round(1, "第一轮 SAY{1. a.rs:5 越界访问\n2. 【待核实】--magic 选项在常见版本里不存在}"));
    let d1 = s.m.next();
    let items1 = d1["items"].list();
    assert_eq!(items1.len(), 2, "{d1:?}");
    assert_eq!((items1[0]["kind"].str(), items1[0]["text"].str()), ("finding", "1. a.rs:5 越界访问"));
    assert_eq!((items1[1]["kind"].str(), items1[1]["text"].str()), ("notice", "2. 【待核实】--magic 选项在常见版本里不存在"));
    assert!(items1[1].get("note").is_none(), "notice 不带给 Claude：{items1:?}");

    // 第二轮：带着第一轮的确凿问题让评审复核；这一次只回了一条【待核实】
    s.m.turn(&round(2, "第二轮 SAY{【待核实】某第三方接口返回值待查}"));
    let d2 = s.m.next();
    let items2 = d2["items"].list();
    assert_eq!(items2.len(), 1, "{d2:?}");
    assert_eq!(items2[0]["kind"].str(), "notice");
    let shown2 = fx.shown(2);
    assert!(shown2.contains("<previous_findings>\n1. a.rs:5 越界访问\n</previous_findings>"), "{shown2}");
    // 纯【待核实】不算新的确凿问题：第三轮不再催复核，found 计数也只记了第一轮那 1 次
    s.m.turn(&round(3, "第三轮"));
    let d3 = s.m.next();
    assert_eq!(d3["items"].list()[0]["kind"].str(), "say");
    assert!(!fx.shown(3).contains("<previous_findings>"), "{}", fx.shown(3));
    assert!(fx.ok(&["reviewer"]).contains("评了 3 次，提了 1 次意见"));

    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

fn turns_while_it_reads_are_put_together(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();
    let hold = fx.flag("review_hold", "");
    s.m.turn(&round(1, "甲 HOLD SAY{一}"));
    fx.shown(1);
    // 压缩以前先交来的（rows）不算做完了一轮
    s.m.ev(&obj! { "v" => 1, "op" => "rows", "rows" => Value::List(vec![row(90, "user", "半截的")]) }.compact());
    let d = s.m.turn(&round(2, "乙"));
    assert_has(&d, obj! { "busy" => true }, "还在评头一轮");
    s.m.turn(&round(3, "丙 SAY{二}"));
    s.m.line("next");
    std::fs::remove_file(hold).unwrap();
    let d = s.m.got();
    assert!(finding(&d) == "一" && d["busy"].bool(), "头一轮的意见先交出来，接着评后面的：{d:?}");
    let d = s.m.next();
    assert!(finding(&d) == "二" && !d["busy"].bool(), "{d:?}");
    let text = fx.shown(2);
    assert!(text.contains("半截的") && text.contains("做完了2") && text.contains("做完了3") && !text.contains("做完了1"), "{text}");
    assert_eq!(fx.heard("turn").len(), 2);
    s.m.close();
    s.launcher.stop().unwrap();
}

fn failures_say_why_and_the_next_turn_tries_again(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();
    s.m.turn(&round(1, "甲 FAIL{usage limit reached}"));
    let d = s.m.next();
    let want = obj! { "busy" => false, "say" => "评审没成（ChatGPT · 乙）：usage limit reached", "items" => list![] };
    assert_eq!(d, want);
    assert!(fx.ok(&["reviewer"]).contains("上一次没成：usage limit reached"));
    // 下一轮重新起一个，没评成的那一轮一起评
    s.m.turn(&round(2, "乙 SAY{好}"));
    assert_eq!(finding(&s.m.next()), "好");
    assert_eq!(fx.shown(2), part(&[(1, "甲 FAIL{usage limit reached}"), (2, "乙 SAY{好}")]));
    assert_eq!(fx.heard("start").len(), 2);
    // 它自己退出了；cca 没让它启动（额度、会话限制这些）：说得出为什么
    s.m.turn(&round(3, "丙 QUIT"));
    assert_eq!(s.m.next()["say"].str(), "评审没成（ChatGPT · 乙）：它退出了");
    let refuse = fx.flag("review_refuse", "这个账号已经开着 10 个会话");
    s.m.turn(&round(4, "丁"));
    assert_eq!(s.m.next()["say"].str(), "评审没成（ChatGPT · 乙）：这个账号已经开着 10 个会话");
    std::fs::remove_file(refuse).unwrap();
    // 沙箱不是只读的：不让它看，它开的对话照样收进归档
    let writable = fx.flag("review_writable", "");
    let (turns, filed) = (fx.heard("turn").len(), fx.heard("archive").len());
    s.m.turn(&round(5, "戊"));
    assert_eq!(s.m.next()["say"].str(), "评审没成（ChatGPT · 乙）：Codex 没有用只读的沙箱，没让它看");
    fsx::wait_for("收进归档", T, || fx.heard("archive").len() > filed);
    assert_eq!(fx.heard("turn").len(), turns);
    std::fs::remove_file(writable).unwrap();
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

fn agy_home(fx: &Fx) -> PathBuf {
    fx.home.join("agy").join("accounts").join(ident("c@example.com")).join("gemini")
}

fn agy_reviews_from_an_empty_folder(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("agy");
    let mut s = fx.session();
    s.m.turn(&round(1, "甲 ASK SAY{b.txt:2 漏了}"));
    let d = s.m.next();
    assert_eq!(finding(&d), "b.txt:2 漏了", "用工具以前说的不算");
    assert_eq!(d["items"].list()[0]["title"].str(), "评审（Gemini · 丙），接下来会带给 Claude：");
    // 进程、对话都在一个空的文件夹里（不然会照项目里的 .agents 起 MCP 服务、跑钩子），规矩和项目在哪写在前面
    let start = &fx.heard("start")[0];
    assert_eq!(start["args"], list!["agy", format!("@{C}"), "--", "acp"]);
    let empty = fx.dir().join(format!("{}.cwd", s.id)).canonicalize().unwrap();
    assert_eq!(Path::new(start["cwd"].str()).canonicalize().unwrap(), empty);
    assert_eq!(std::fs::read_dir(&empty).unwrap().count(), 0);
    let open = &fx.heard("open")[0]["params"];
    assert!(Path::new(open["cwd"].str()).canonicalize().unwrap() == empty && open["mcpServers"] == list![]);
    let text = fx.shown(1);
    let work = fx.work.canonicalize().unwrap();
    assert!(text.starts_with("你是评审。") && text.contains(&format!("项目的文件夹是 {}。", work.display())), "{text}");
    // 它问能不能写文件：不行
    assert_eq!(fx.heard("permission")[0]["answer"], obj! { "outcome" => "selected", "optionId" => "no" });
    // 这个对话不出现在 agy 的 /resume 列表里
    let conv = fx.heard("turn")[0]["thread"].str().to_string();
    let mark = agy_home(&fx).join("antigravity-cli").join("annotations").join(format!("{conv}.pbtxt"));
    assert_eq!(fsx::read_text(mark), "archived:true\n");
    // 请求没成时 agy 说成一句话、照样算做完了：是没评成，不是意见
    s.m.turn(&round(2, "乙 FAIL{You have exhausted your quota on this model.}"));
    let d = s.m.next();
    assert_eq!(d["say"].str(), "评审没成（Gemini · 丙）：You have exhausted your quota on this model.");
    assert_eq!(d["items"], list![]);
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// 落盘记录里的一行；n 是第几秒
fn logged(uuid: &str, n: u32, who: &str, content: impl Into<Value>) -> String {
    let at = format!("2026-01-01T{:02}:{:02}:{:02}.000Z", n / 3600, n / 60 % 60, n % 60);
    let message = obj! { "role" => who, "content" => content.into() };
    obj! { "uuid" => uuid, "type" => who, "timestamp" => at, "message" => message }.compact() + "\n"
}

/// 落盘记录：用户说一句，接着 Claude 做 steps 步，一步约 3 KB（「第 n 步。」，从 from + 1 起）
fn long_turn(from: u32, said: &str, steps: u32) -> String {
    let mut out = logged(&format!("u{from}"), from, "user", said);
    for n in from + 1..=from + steps {
        let input = obj! { "command" => format!("第 {n} 步。{}", "x".repeat(3_000)) };
        let call = obj! { "type" => "tool_use", "id" => format!("t{n}"), "name" => "Bash", "input" => input };
        out += &logged(&format!("c{n}"), n, "assistant", list![call]);
    }
    out
}

fn append(p: &Path, text: &str) {
    let mut f = std::fs::OpenOptions::new().create(true).append(true).open(p).unwrap();
    f.write_all(text.as_bytes()).unwrap();
}

/// 这一条没收全：后面的被截掉了（规矩里也写着这几个字，所以只看最后一行）
fn is_cut(text: &str) -> bool {
    text.lines().last().is_some_and(|l| l.starts_with("<truncated "))
}

/// agy 一条消息只收 192000 字节，多出来的从后面截掉、不报错：长会话里的每一轮照样要一段不少地送到
fn long_turns_reach_agy_whole(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("agy");
    // 接着一个很长的旧会话（约 1.2 MB）
    let log = fx.sb.home.join("s1.jsonl");
    append(&log, &long_turn(0, "以前的", 400));
    let mut s = fx.session();
    let ev = |op: &str| obj! { "v" => 1, "op" => op, "transcript" => log.display().to_string() }.compact();
    s.m.ev(&ev("hello"));
    // 第 from 次以后给它看的
    let shown = |from: usize| -> Vec<String> {
        let turns = fx.heard("turn").split_off(from);
        assert!(turns.iter().all(|v| v["thread"] == turns[0]["thread"]), "一轮的几条都在一个对话里");
        turns.iter().map(|v| v["text"].str().to_string()).collect()
    };
    let has = |texts: &[String], n: u32| texts.iter().filter(|x| x.contains(&format!("第 {n} 步。"))).count();

    // 这一轮一条放得下：以前的只用剩下的地方，这一轮的、工作区变更都在
    append(&log, &long_turn(1000, "改一下 SAY{a.rs:1 写错了}", 30));
    fsx::write(fx.work.join("a.rs"), "bad\n");
    s.m.ev(&ev("turn"));
    assert_eq!(finding(&s.m.next()), "a.rs:1 写错了");
    let one = shown(0);
    assert!(one.len() == 1 && one[0].len() > 150_000 && !is_cut(&one[0]), "{} 条 {}", one.len(), one[0].len());
    assert!((1001..=1030).all(|n| has(&one, n) == 1) && one[0].contains("+++ 本轮新建文件: a.rs"));
    assert!(has(&one, 400) == 1 && has(&one, 1) == 0, "背景是以前的最后一段");

    // 一条放不下：分两条，一段都不少、不重复，最后一条回的才是意见
    append(&log, &long_turn(2000, "再改 SAY{b.rs:1 也错了}", 100));
    s.m.ev(&ev("turn"));
    assert_eq!(finding(&s.m.next()), "b.rs:1 也错了");
    let two = shown(1);
    assert!(two.len() == 2 && !two.iter().any(|x| is_cut(x)), "{} 条", two.len());
    assert!((2001..=2100).all(|n| has(&two, n) == 1) && has(&two, 1030) == 0);

    // 长到一次评不完：用户要的是什么、最后做的都在，少了几段对评审、对用户都说清楚
    append(&log, &long_turn(3000, "重写一遍", 300));
    s.m.ev(&ev("turn"));
    let d = s.m.next();
    let three = shown(3);
    let kept = (3001..=3300).filter(|n| has(&three, *n) == 1).count();
    assert!(three.len() == 3 && kept > 100 && has(&three, 3300) == 1, "{} 条，留了 {kept} 段", three.len());
    let cut = format!("较早的 {} 段", 300 - kept);
    assert!(three[0].contains("【用户】\n重写一遍\n\n（这一轮太长") && three[0].contains(&cut), "{cut}");
    let said = format!("评审（Gemini · 丙）：没发现问题（这一轮太长，{cut}没给它看）");
    assert_eq!(d["items"].list()[0]["text"].str(), said);
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// 这一版 agy 一条收得比量过的少：它说没收全，分小一半从头再送，以后照这么大的送
fn a_smaller_limit_is_found_out(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("agy");
    let takes = fx.flag("review_takes", "100000");
    let log = fx.sb.home.join("s1.jsonl");
    let mut s = fx.session();
    let turn = obj! { "v" => 1, "op" => "turn", "transcript" => log.display().to_string() }.compact();
    for (from, steps) in [(1000, 50), (2000, 30)] {
        append(&log, &long_turn(from, &format!("改 SAY{{a.rs:{from}}}"), steps));
        s.m.ev(&turn);
        assert_eq!(finding(&s.m.next()), format!("a.rs:{from}"));
        assert_eq!(fx.heard("start").len(), 2, "只有头一次重新来过");
    }
    assert_eq!(fx.heard("turn").iter().filter(|v| is_cut(v["text"].str())).count(), 1);
    // 分得再小也收不全：是没评成，不是意见
    fsx::write(&takes, "1000");
    append(&log, &long_turn(3000, "再改", 1));
    s.m.ev(&turn);
    let d = s.m.next();
    assert_eq!(d["say"].str(), "评审没成（Gemini · 丙）：送给它的内容没有收全");
    assert_eq!(d["items"], list![]);
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

/// 对话长了两种工具自己都会压缩，agy 就在一轮中间压缩，这一轮的记录就没了：在那以前换一个新的对话，从头给它看
fn a_full_conversation_starts_over(t: &mut Ctx) {
    for tool in ["agy", "codex"] {
        let fx = Fx::new(t);
        fx.pick(tool);
        let log = fx.sb.home.join("s1.jsonl");
        let mut s = fx.session();
        let turn = obj! { "v" => 1, "op" => "turn", "transcript" => log.display().to_string() }.compact();
        let mut round = |from: u32, steps: u32| {
            append(&log, &long_turn(from, &format!("改 SAY{{a.rs:{from}}}"), steps));
            s.m.ev(&turn);
            assert_eq!(finding(&s.m.next()), format!("a.rs:{from}"), "{tool}");
        };
        // 十轮，一轮约 9 万字节：不换的话第九轮就压缩了
        for k in 1..=10 {
            round(k * 100, 30);
        }
        let (turns, mut talks) = (fx.heard("turn"), Vec::new());
        assert_eq!((turns.len(), fx.heard("compact").len()), (10, 0), "{tool}");
        for (k, v) in (1..).zip(&turns) {
            let text = v["text"].str();
            let this = text.rsplit("这一轮的记录：").next().unwrap();
            assert!((k * 100 + 1..=k * 100 + 30).all(|n| this.contains(&format!("第 {n} 步。"))), "{tool} 第 {k} 轮");
            if talks.last() != Some(&&v["thread"]) {
                talks.push(&v["thread"]);
                // 新的对话从头说起（Codex 的规矩经 developerInstructions 给）
                assert_eq!(text.starts_with("你是评审。"), tool == "agy", "{tool} 第 {k} 轮");
                assert_eq!(text.contains("在这以前的记录"), k > 1, "{tool} 第 {k} 轮");
            }
        }
        assert!((2..=4).contains(&talks.len()), "{tool}：十轮用了 {} 个对话", talks.len());
        // 它自己读文件也占地方：照它报的算，不只看送了多少
        let starts = fx.heard("start").len();
        let used = fx.flag("review_used", "185000");
        round(2000, 1);
        std::fs::remove_file(&used).unwrap();
        assert_eq!(fx.heard("start").len(), starts, "{tool}");
        round(2100, 1);
        assert_eq!(fx.heard("start").len(), starts + 1, "{tool}");
        // 比量过的压缩得早：它说没收全，换一个新的对话从头送，一条还是那么长
        if tool == "agy" {
            fx.flag("review_holds", "75000");
            round(3000, 30);
            assert_eq!((fx.heard("compact").len(), fx.heard("start").len()), (1, starts + 2));
            let last = fx.heard("turn").pop().unwrap()["text"].str().to_string();
            assert!(last.starts_with("你是评审。") && last.len() > 150_000, "{}", last.len());
        }
        s.m.close();
        fx.gone(&s);
        s.launcher.stop().unwrap();
    }
}

/// 型号的窗口小：照它的窗口少给一些，用户要的是什么、最后做的都在，少了几段说清楚。agy 开好对话就报窗口多大，一次就成；Codex 评完才报，
/// 报过的记着，还不知道时装不下的减半、换一个对话再送，以后不用再试
fn a_small_window_gets_less(t: &mut Ctx) {
    for (tool, who, window, rounds, full) in [
        ("agy", "Gemini · 丙", "131072", [150, 2, 150], 0),
        ("codex", "ChatGPT · 乙", "100000", [150, 2, 150], 1),
        ("codex", "ChatGPT · 乙", "100000", [2, 150, 2], 0),
    ] {
        let fx = Fx::new(t);
        fx.pick(tool);
        fx.flag("review_window", window);
        let log = fx.sb.home.join("s1.jsonl");
        let mut s = fx.session();
        let turn = obj! { "v" => 1, "op" => "turn", "transcript" => log.display().to_string() }.compact();
        for (from, steps) in [1000, 2000, 3000].into_iter().zip(rounds) {
            append(&log, &long_turn(from, "重写一遍", steps));
            s.m.ev(&turn);
            let d = s.m.next();
            assert_eq!(d["say"].str(), "", "{tool} {from}");
            let turns = fx.heard("turn");
            let talk = &turns[turns.len() - 1]["thread"];
            let texts: Vec<&str> = turns.iter().filter(|v| &v["thread"] == talk).map(|v| v["text"].str()).collect();
            let has = |n: u32| texts.iter().any(|x| x.contains(&format!("第 {n} 步。")));
            let cut = (from + 1..=from + steps).filter(|n| !has(*n)).count();
            assert!(has(from + steps) && (cut > 0) == (steps > 100), "{tool} {from}：少了 {cut} 段");
            assert!(texts.iter().any(|x| x.contains("这一轮的记录：\n<record>\n【用户】\n重写一遍\n\n")), "{tool} {from}");
            let cut = if cut == 0 { String::new() } else { format!("（这一轮太长，较早的 {cut} 段没给它看）") };
            assert_eq!(d["items"].list()[0]["text"].str(), format!("评审（{who}）：没发现问题{cut}"));
        }
        assert_eq!((fx.heard("full").len(), fx.heard("compact").len()), (full, 0), "{tool}");
        s.m.close();
        fx.gone(&s);
        s.launcher.stop().unwrap();
    }
}

fn agy_gets_its_own_settings(t: &mut Ctx) {
    let fx = Fx::new(t);
    let cli = agy_home(&fx).join("antigravity-cli");
    std::fs::create_dir_all(&cli).unwrap();
    fsx::write_mode(cli.join("antigravity-oauth-token"), "{}", 0o600);
    fsx::write(cli.join("installation_id"), "x");
    // 用户自己的设置：选的模型、不许读的照旧，别的（能干什么、状态栏这些）不带
    let mine = fx.sb.home.join(".gemini").join("antigravity-cli");
    std::fs::create_dir_all(&mine).unwrap();
    let perms = obj! { "allow" => list!["command(*)"], "deny" => list!["read_file(/private/notes)"] };
    fsx::write_json(mine.join("settings.json"), &obj! { "model" => "gemini-x", "permissions" => perms, "statusLine" => obj! {} });
    let args = |id: &str| {
        let mut c = fx.sb.helper(["launch-args", C, "--", "acp"]);
        let r = ran(c.env("CCA_TOOL", "agy").env("CCA_REVIEWER", id).cwd(&fx.work).timeout(T));
        assert_eq!((r.code, r.err.as_str()), (0, ""), "{r:?}");
        r.out
    };
    // 没有这个会话：不启动（LAUNCH_NOTE）
    let out = args("00000000");
    assert!(out.contains("LAUNCH_NOTE=") && out.contains("没有这个会话的评审") && !out.contains("--gemini_dir"), "{out}");
    fx.pick("agy");
    let mut s = fx.session();
    let to = fx.dir().join(format!("{}.agy", s.id));
    for _ in 0..2 {
        // 每次启动重新放一份
        let out = args(&s.id);
        assert!(out.contains(&format!("--gemini_dir={}", to.display())), "{out}");
        let data = to.join("antigravity-cli");
        assert_eq!(std::fs::read_link(data.join("antigravity-oauth-token")).unwrap(), cli.join("antigravity-oauth-token"));
        assert_eq!(std::fs::read_link(data.join("conversations")).unwrap(), cli.join("conversations"));
        let set = fsx::read_json(data.join("settings.json"));
        assert_eq!(fsx::mode(data.join("settings.json")) & 0o777, 0o600);
        assert_eq!(set["model"].str(), "gemini-x");
        assert!(set.get("statusLine").is_none());
        let cwd = fx.meta(&s)["cwd"].str().to_string();
        let real = fx.work.canonicalize().unwrap();
        assert_eq!(set["permissions"]["allow"], list![format!("read_file({cwd})"), format!("read_file({})", real.display())]);
        let deny: Vec<&str> = set["permissions"]["deny"].list().iter().map(|v| v.str()).collect();
        let secrets = format!("read_file({})", fx.home.canonicalize().unwrap().join("secrets").display());
        for want in ["write_file(*)", "edit_file(*)", "command(*)", "mcp(*)", "read_url(*)", "read_file(/private/notes)", &secrets]
        {
            assert!(deny.contains(&want), "{want}：{deny:?}");
        }
        fsx::write(data.join("leftover"), "x");
    }
    s.m.close();
    fx.gone(&s);
    assert!(cli.join("antigravity-oauth-token").exists(), "只删链接");
    s.launcher.stop().unwrap();
}

fn switched_off_cleared(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();
    s.m.turn(&round(1, "甲 SAY{头一条}"));
    assert_eq!(finding(&s.m.next()), "头一条");
    // 换了账号：开着的会话下一轮就照新的，从头给它看，提过的告诉它不用重复
    fx.pick("agy");
    assert_has(&s.m.turn(&round(2, "乙")), obj! { "say" => "评审中（Gemini · 丙）…" }, "换了");
    s.m.next();
    let text = fx.shown(2);
    assert!(text.contains("<record>\n【用户】\n甲") && text.contains("你以前提过的") && text.contains("头一条"), "{text}");
    assert!(text.ends_with(&part(&[(2, "乙")])));
    fsx::wait_for("原来的那个退出了", T, || fx.heard("exit").len() == 1);
    // 关掉：不评，那个进程也结束；再打开时接着评没评过的
    fx.pick("off");
    assert_eq!(s.m.turn(&round(3, "丙")), obj! { "busy" => false, "say" => "" });
    fsx::wait_for("关掉了就结束它", T, || fx.heard("exit").len() == 2);
    assert_eq!(fx.meta(&s)["state"].str(), "off");
    fx.pick("codex");
    s.m.turn(&round(4, "丁"));
    s.m.next();
    assert!(fx.shown(3).ends_with(&part(&[(3, "丙"), (4, "丁")])));
    // /clear：正在评的不要了，以前的都不算数
    let hold = fx.flag("review_hold", "");
    s.m.turn(&round(5, "戊 HOLD SAY{晚了}"));
    fx.shown(4);
    s.m.line("next");
    assert_eq!(s.m.ev(r#"{"v":1,"op":"clear"}"#), obj! { "busy" => false, "say" => "" });
    assert_eq!(s.m.got()["items"], list![]);
    std::fs::remove_file(hold).unwrap();
    s.m.turn(&round(6, "己"));
    let d = s.m.next();
    assert_has(&d["items"].list()[0], obj! { "kind" => "say" }, "晚来的那条没有混进来");
    assert_eq!(fx.shown(5), part(&[(6, "己")]), "换了对话：没有背景，也不提以前的意见");
    // 选的账号从账号表里删掉了
    fsx::write_json(fx.home.join("codex.json"), &obj! {});
    let d = s.m.turn(&round(7, "庚"));
    assert_eq!(d, obj! { "busy" => false, "say" => "评审没成：选的 ChatGPT 账号不在账号表里了" });
    s.m.close();
    fx.gone(&s);
    s.launcher.stop().unwrap();
}

fn idle_and_lost_reviewers_start_over(t: &mut Ctx) {
    let mut fx = Fx::new(t);
    fx.pick("codex");
    // 闲着的时候被结束了：下一轮重新起一个，从头给它看，不算没成
    let mut s = fx.session();
    s.m.turn(&round(1, "甲"));
    s.m.next();
    let pid = fx.heard("start")[0]["pid"].i64() as i32;
    // SAFETY: 只是给这个进程发信号
    unsafe { libc::kill(pid, libc::SIGKILL) };
    s.m.turn(&round(2, "乙 SAY{在}"));
    assert_eq!(finding(&s.m.next()), "在");
    assert!(fx.shown(2).starts_with("在这以前的记录") && fx.heard("start").len() == 2);
    s.m.close();
    s.launcher.stop().unwrap();
    fx.gone(&s);
    // 很久没有要评的：结束它，下次再起
    fx.sb.set_env("CCA_REVIEW_IDLE", "0.3");
    let mut s = fx.session();
    s.m.turn(&round(1, "甲"));
    s.m.next();
    fsx::wait_for("闲着的结束掉", T, || fx.heard("exit").len() == 2);
    s.m.turn(&round(2, "乙"));
    s.m.next();
    assert!(fx.shown(4).starts_with("在这以前的记录") && fx.heard("start").len() == 4);
    s.m.close();
    fx.gone(&s);
    // 一直不回话：等到时候就算了
    fx.sb.set_env("CCA_REVIEW_WAIT", "1");
    let mut s2 = fx.session();
    s2.m.turn(&round(1, "甲 HANG"));
    assert_eq!(s2.m.next()["say"].str(), "评审没成（ChatGPT · 乙）：等太久了");
    s2.m.close();
    fx.gone(&s2);
    s.launcher.stop().unwrap();
    s2.launcher.stop().unwrap();
}

fn who_may_write_and_who_it_follows(t: &mut Ctx) {
    let fx = Fx::new(t);
    fx.pick("codex");
    let mut s = fx.session();
    // 只认头一个发来的进程（会话里的工具起的进程不行）
    let mut other = Mod::new(&s.sock);
    assert_eq!(other.post(r#"{"v":1,"op":"clear"}"#), "403 ");
    other.close();
    // 不是 JSON 的不理
    assert_eq!(s.m.ev("not json"), obj! { "busy" => false, "say" => "" });
    // mod 来过以后跟着它：启动它的 cca 不在了（终端关了、会话在宿主里接着跑）不收场
    s.launcher.stop().unwrap();
    s.m.turn(&round(1, "甲 HANG"));
    fx.shown(1);
    std::thread::sleep(Duration::from_millis(1200));
    assert_eq!(fx.meta(&s)["state"].str(), "busy");
    // 正在评的时候 Claude Code 退出了：评审的那个进程一起结束
    s.m.close();
    fx.gone(&s);
    let pid = fx.heard("start")[0]["pid"].i64() as i32;
    // SAFETY: 0 号信号只问在不在
    fsx::wait_for("评审的进程结束了", T, || unsafe { libc::kill(pid, 0) } != 0);
    // mod 一次都没来过、启动它的 cca 不在了：收场
    let mut l = Cmd::new("/bin/sleep").arg("600").spawn().unwrap();
    let (dir, _, _) = fx.open(l.pid(), &[]);
    l.stop().unwrap();
    fsx::wait_for("接收进程收场", T, || !Path::new(&dir).exists() && fx.names() == ["checked.json"]);
}
