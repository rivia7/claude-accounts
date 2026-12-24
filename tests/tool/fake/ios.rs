//! 在 iPhone 上登录账号（docs/dev/ios-login.md）：手机那边的 swipt，和脚本没走完时请来接着做的那个 agy。旁边的开关、记录都放在 $CCA_T 里，没有
//! 它放在 $HOME（tests/ios_helper.rs）。
//!
//! fake-swipt repl run -d 设备 -：假的 swipt。从 stdin 读整份脚本，认头一行的 `const CFG = {…};`，照 phase 回一行 CCA_IOS_RESULT；swipt.log 里记
//! SWIPT-ARGS（参数、配置目录）、SWIPT-CFG（哪一步、哪个账号，密码和登录网址只记有没有）、SWIPT-STEP（一步一步做时的那一步）。开关：
//! - swipt_fail：每次都没成，原因是里面的字；swipt_hold：start、写着 hold 的那一步停在正操作着，它没了才往下走
//! - swipt_need_human（一次性的）：start 停在人机验证；swipt_code：授权码，没有是 good-ios-<工具>
//! - swipt_stuck：start 没走完（换个办法也许行）：里面的字是原因；是 JSON 的就是整个结果
//! - swipt_steps：每一步的结果，一行一个 JSON，用一行少一行，用完了是登录页（STEP_USUAL）。`{"done": true}` 是登录做完了，`{"dead": "原因"}` 是没连上
//!   手机；字里的 {url}、{state}、{password} 换成这次的
//!
//! fake-ios-helper 程序 agy @账号 -- acp --sandbox：顶替 cca 和 agy 两样（tests/ios_helper.rs 里 CCA_SELF 指着它）：像 bash 那样先问辅助程序的
//! launch-args，再说 ACP（`acp`：回归里真的 cca 起的假 agy 也交到这里）。helper_refuse 在时像 cca 没让它启动（原因是里面的字）。
//! 它做什么照 ios_helper 里写的，一行一个 JSON（每次请它说话从上一次停下的地方接着念，念完了就算说完了）：
//! - `{"use": 工具, "with": 参数}`：用一次 cca_phone 的工具；`on` 是屏幕上那一项写着的字，换成它的编号放进参数的 n
//! - `{"ask": 名字}`：来问许不许用这个工具；`{"say": 话}`：说一句；`{"broke": 原因}`：请求没成（agy 单独说这么一句，照样算说完了）
//! - `{"stop": true}`：说完了，停下；`{"hang": true}`：不回话了；`{"deaf": true}`：断开了也不退；`{"quit": 退出码}`：马上退出
//!
//! 收到什么、工具回了什么都记在 helper.log 里，一行一个 JSON，`op` 是：launch（launch-args 说的）、start（参数、工作目录、环境）、overlay（它的
//! 数据目录里有什么、设置）、open（开对话的参数）、tools（工具的说明）、model、turn（请它做的）、used（用了哪个工具、回了什么）、permission、deaf、exit

use super::*;
use std::io::BufRead;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

fn dir() -> String {
    env("CCA_T").unwrap_or_else(home_dir)
}

fn beside(name: &str) -> String {
    join(&[&dir(), name])
}

/// 开关里写的（没有这个开关是 None）
fn flag(name: &str) -> Option<String> {
    read_text(&beside(name)).ok().map(|s| py::strip(&s).to_string())
}

/// 一行一个的那几份：取走头一行
fn take_line(name: &str) -> R<Option<String>> {
    let Ok(all) = read_text(&beside(name)) else { return Ok(None) };
    let mut lines = all.lines().filter(|l| !py::strip(l).is_empty());
    let first = lines.next().map(str::to_string);
    write_text(&beside(name), &lines.map(|l| format!("{l}\n")).collect::<String>())?;
    Ok(first)
}

// ---- swipt ----

/// 没写别的时屏幕上的样子：登录页
const STEP_USUAL: &str = r#"{"status": "seen", "said": "", "app": "browser", "host": "claude.ai", "size": [375, 667],
    "image": [{"top": 0, "bottom": 334, "data": "VVA="}, {"top": 314, "bottom": 667, "data": "RE9XTg=="}], "items": [
    {"role": "textField", "label": "Email", "value": "", "at": [187, 300]}, {"role": "button", "label": "Continue", "at": [187, 360]}]}"#;

pub fn swipt(a: &[String]) -> R<i32> {
    let log = |s: String| append_text(&beside("swipt.log"), &format!("{s}\n"));
    log(format!("SWIPT-ARGS: {} XDG={}", a.join(" "), env_or("XDG_CONFIG_HOME", "")))?;
    let mut src = String::new();
    io::stdin().read_to_string(&mut src)?;
    let cfg = src.lines().next().and_then(|l| l.strip_prefix("const CFG = ")?.strip_suffix(';'));
    let Some(cfg) = cfg.and_then(|c| json::parse(c).ok()) else { return fail("missing CFG on stdin") };
    let of = |k: &str| cfg.get(k).and_then(|v| v.as_str()).unwrap_or_default().to_string();
    let dev = a.iter().position(|x| x == "-d").and_then(|i| a.get(i + 1)).cloned().unwrap_or_default();
    let (phase, tool) = (of("phase"), of("tool"));
    let has = |k: &str| !of(k).is_empty();
    log(format!(
        "SWIPT-CFG: dev={dev} phase={phase} tool={tool} browser={} email={} has_pw={} has_url={}",
        of("browser"),
        of("email"),
        has("password"),
        has("url")
    ))?;
    let say = |doc: &Value| print(&format!("CCA_IOS_RESULT {}", dumps(doc)));
    let hold = || {
        while exists(&beside("swipt_hold")) {
            sleep(0.05); // 手机正操作着：测试在这时候看画面、点画面、按停止
        }
    };
    if let Some(why) = flag("swipt_fail") {
        say(&obj! { "status" => "error", "error" => why });
        return Ok(0);
    }
    // 登录做完了：浏览器跳到的那个打不开的地址
    let done = || -> R<Value> {
        let q = parse_qsl(&urlsplit(&of("url"))?.query);
        let get = |k: &str| q.iter().find(|(n, _)| n == k).map(|(_, v)| v.clone());
        let state = get("state").unwrap_or_else(|| of("state"));
        let code = flag("swipt_code").unwrap_or_else(|| format!("good-ios-{tool}"));
        let back = if tool == "agy" {
            "https://antigravity.google/oauth-callback".to_string()
        } else {
            get("redirect_uri").unwrap_or_else(|| "http://localhost:1455/callback".into())
        };
        Ok(obj! { "status" => "ok", "device" => dev.as_str(), "code" => format!("{back}?code={code}&state={state}") })
    };
    match phase.as_str() {
        "probe" => {
            say(&obj! { "status" => "ok", "device" => dev.as_str(), "model" => "iPhone14,6", "os" => "27.2", "locked" => true });
        }
        "lock" => say(&obj! { "status" => "ok", "device" => dev.as_str(), "locked" => true, "display" => "off" }),
        "start" | "collect" => {
            if phase == "start" {
                hold();
                if flag("swipt_need_human").is_some() {
                    remove(&beside("swipt_need_human"))?;
                    let detail = "登录页出现了人机验证，已保持手机亮屏";
                    say(&obj! { "status" => "need_human", "reason" => "captcha", "detail" => detail });
                    return Ok(0);
                }
                if let Some(why) = flag("swipt_stuck") {
                    say(&json::parse(&why).unwrap_or_else(|_| obj! { "status" => "error", "error" => why, "stuck" => true }));
                    return Ok(0);
                }
            }
            say(&done()?);
        }
        "step" => {
            log(format!("SWIPT-STEP: {}", cfg["step"].compact()))?;
            let mut text = take_line("swipt_steps")?.unwrap_or_else(|| STEP_USUAL.into());
            for k in ["url", "state", "password"] {
                text = text.replace(&format!("{{{k}}}"), &of(k));
            }
            let doc = json::parse(&text).map_err(|e| Fail(format!("swipt_steps：{e}")))?;
            if doc.get("hold").is_some() {
                hold();
            }
            if let Some(why) = doc.get("dead") {
                eprintln!("error: {}", why.str());
                return Ok(1);
            }
            say(&if doc.get("done").is_some() { done()? } else { doc });
        }
        _ => {}
    }
    Ok(0)
}

// ---- 接着做的那个 agy ----

fn note(v: Value) -> R<()> {
    append_text(&beside("helper.log"), &format!("{}\n", v.compact()))
}

/// agy 照 session/new 里写的起的 MCP 服务
struct Mcp {
    child: Child,
    to: ChildStdin,
    from: io::Lines<io::BufReader<ChildStdout>>,
    sent: i64,
}

impl Mcp {
    fn start(s: &Value) -> R<Mcp> {
        let mut c = Command::new(s["command"].str());
        c.args(s["args"].list().iter().map(|a| a.str())).stdin(Stdio::piped()).stdout(Stdio::piped());
        for e in s["env"].list() {
            c.env(e["name"].str(), e["value"].str());
        }
        cloexec_all();
        let mut child = c.spawn()?;
        let (to, from) = (child.stdin.take().expect("接的是管道"), child.stdout.take().expect("接的是管道"));
        let mut m = Mcp { child, to, from: io::BufReader::new(from).lines(), sent: 0 };
        let info = obj! { "name" => "antigravity", "version" => "1.6.3" };
        let hello = obj! { "protocolVersion" => "2025-11-25", "capabilities" => obj! {}, "clientInfo" => info };
        m.ask("initialize", hello)?;
        writeln!(m.to, r#"{{"jsonrpc":"2.0","method":"notifications/initialized"}}"#)?;
        note(obj! { "op" => "tools", "tools" => m.ask("tools/list", obj! {})?["tools"].clone() })?;
        Ok(m)
    }

    fn ask(&mut self, method: &str, params: Value) -> R<Value> {
        self.sent += 1;
        let m = obj! { "jsonrpc" => "2.0", "id" => self.sent, "method" => method, "params" => params };
        writeln!(self.to, "{}", m.compact()).and_then(|()| self.to.flush())?;
        while let Some(Ok(line)) = self.from.next() {
            let Ok(r) = json::parse(&line) else { return fail(format!("MCP 服务说的不是 JSON：{line}")) };
            if r.get("id").and_then(|v| v.as_i64()) == Some(self.sent) {
                return match r.get("error") {
                    Some(e) => fail(format!("MCP 服务：{}", e.compact())),
                    None => Ok(r["result"].clone()),
                };
            }
        }
        fail("MCP 服务断了")
    }
}

impl Drop for Mcp {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// 屏幕上写着 on 的那一项的编号：照看过的几屏里最后一次出现的
fn number_of(seen: &str, on: &str) -> R<i64> {
    let hit = seen.lines().rev().find(|l| l.contains(&format!("「{on}」")) && l.starts_with(|c: char| c.is_ascii_digit()));
    let n = hit.and_then(|l| l.split(' ').next()?.parse().ok());
    n.ok_or_else(|| Fail(format!("屏幕上没有「{on}」：{seen}")))
}

/// agy acp：读到头为止。home 是它的数据目录
pub fn acp(home: &str) -> R<i32> {
    let cli = join(&[home, "antigravity-cli"]);
    let mut names: Vec<String> = std::fs::read_dir(&cli)?.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect();
    names.sort();
    let names: Vec<Value> = names.iter().map(Value::from).collect();
    note(
        obj! { "op" => "overlay", "dir" => home, "names" => names, "settings" => load_json_or_empty(&join(&[&cli, "settings.json"]))? },
    )?;
    let send = |v: Value| print_flush(&v.compact());
    let (mut lines, mut mcp, mut seen) = (io::stdin().lock().lines(), None, String::new());
    while let Some(Ok(line)) = lines.next() {
        let Ok(m) = json::parse(&line) else { continue };
        let (rid, p) = (m.get("id").cloned().unwrap_or(Value::Null), m.get("params").cloned().unwrap_or_else(|| obj! {}));
        let reply = |v: Value| send(obj! { "jsonrpc" => "2.0", "id" => rid.clone(), "result" => v });
        match m["method"].as_str().unwrap_or("") {
            "initialize" => {
                let info = obj! { "name" => "Antigravity ACP Server", "version" => "1.6.3" };
                reply(obj! { "protocolVersion" => 1, "agentCapabilities" => obj! {}, "agentInfo" => info });
            }
            "session/new" => {
                note(
                    obj! { "op" => "open", "params" => p.clone(), "cwd_names" => std::fs::read_dir(p["cwd"].str())?.count() as i64 },
                )?;
                mcp = p["mcpServers"].at(0).map(Mcp::start).transpose()?;
                let have =
                    flag("helper_models").unwrap_or_else(|| "gemini-4-neon-medium gemini-helium-medium gemini-helium-high".into());
                let have: Vec<Value> = have.split(' ').map(|id| obj! { "modelId" => id, "name" => id }).collect();
                let models = obj! { "currentModelId" => have[0]["modelId"].clone(), "availableModels" => have };
                reply(obj! { "sessionId" => uuid4(), "models" => models });
            }
            "session/set_model" => {
                note(obj! { "op" => "model", "id" => p["modelId"].clone() })?;
                reply(obj! {});
            }
            "session/prompt" => {
                note(obj! { "op" => "turn", "text" => p["prompt"].at(0).map_or(Value::Null, |x| x["text"].clone()) })?;
                let update = |v: Value| {
                    let p = obj! { "sessionId" => p["sessionId"].clone(), "update" => v };
                    send(obj! { "jsonrpc" => "2.0", "method" => "session/update", "params" => p });
                };
                let chunk = |text: &str| {
                    update(
                        obj! { "sessionUpdate" => "agent_message_chunk", "content" => obj! { "type" => "text", "text" => text } },
                    );
                };
                while let Some(act) = take_line("ios_helper")? {
                    let act = json::parse(&act).map_err(|e| Fail(format!("ios_helper：{e}：{act}")))?;
                    if let Some(tool) = act.get("use") {
                        let mut with = act.get("with").cloned().unwrap_or_else(|| obj! {});
                        if let Some(on) = act.get("on") {
                            set_item(&mut with, "n", number_of(&seen, on.str())?.into())?;
                        }
                        update(obj! { "sessionUpdate" => "tool_call", "toolCallId" => "1", "title" => tool.clone() });
                        let Some(m) = mcp.as_mut() else { return fail("没有 MCP 服务") };
                        let got = m.ask("tools/call", obj! { "name" => tool.clone(), "arguments" => with.clone() })?;
                        let text = got["content"].at(0).map(|c| c["text"].str().to_string()).unwrap_or_default();
                        // 真的 agy（1.6.3）只把 10240 字节以内的图交给模型，大的存成文件、告诉它在哪
                        let small = |c: &&Value| c["data"].str().trim_end_matches('=').len() * 3 / 4 <= 10240;
                        let images: Vec<Value> = got["content"].list().iter().skip(1).filter(small).cloned().collect();
                        let bad = got.get("isError").is_some();
                        note(
                            obj! { "op" => "used", "tool" => tool.clone(), "with" => with, "text" => text.as_str(), "images" => images, "bad" => bad },
                        )?;
                        seen.push_str(&text);
                        seen.push('\n');
                    } else if let Some(name) = act.get("ask") {
                        let options = vec![
                            obj! { "optionId" => "yes", "name" => "Allow", "kind" => "allow_once" },
                            obj! { "optionId" => "always", "name" => "Always allow", "kind" => "allow_always" },
                            obj! { "optionId" => "no", "name" => "Deny", "kind" => "reject_once" },
                        ];
                        let p = obj! { "toolCall" => obj! { "name" => name.clone() }, "options" => options };
                        send(obj! { "jsonrpc" => "2.0", "id" => "ask-1", "method" => "session/request_permission", "params" => p });
                        let Some(Ok(a)) = lines.next() else { break };
                        let a = json::parse(&a).unwrap_or(Value::Null).path(&["result", "outcome"]).clone();
                        note(obj! { "op" => "permission", "name" => name.clone(), "answer" => a })?;
                    } else if let Some(text) = act.get("say") {
                        chunk(text.str());
                    } else if let Some(why) = act.get("broke") {
                        chunk(&format!("\n⚠ {}\n", why.str()));
                        break;
                    } else if let Some(code) = act.get("quit") {
                        return Ok(code.i64() as i32);
                    } else if act.get("hang").is_some() {
                        for _ in lines.by_ref() {}
                        return Ok(0);
                    } else if act.get("deaf").is_some() {
                        note(obj! { "op" => "deaf" })?;
                        sleep(60.0);
                    } else {
                        break;
                    }
                }
                reply(obj! { "stopReason" => "end_turn" });
            }
            _ if !rid.is_null() => {
                let e = obj! { "code" => -32601, "message" => "Method not found" };
                send(obj! { "jsonrpc" => "2.0", "id" => rid.clone(), "error" => e });
            }
            _ => {}
        }
    }
    Ok(0)
}

pub fn helper(a: &[String]) -> R<i32> {
    let vars = std::env::vars().map(|(k, v)| (k, Value::from(v))).collect();
    let args: Vec<Value> = a.iter().skip(1).map(Value::from).collect();
    note(
        obj! { "op" => "start", "pid" => std::process::id(), "args" => args, "cwd" => getcwd()?, "env" => Value::Obj(json::Obj::from_pairs(vars)) },
    )?;
    let key = a.get(2).and_then(|k| k.strip_prefix('@')).unwrap_or_default();
    let mut c = Command::new(env_or("CCA_HELPER", ""));
    c.args(["launch-args", key]).args(a.iter().skip_while(|x| *x != "--")).env("CCA_TOOL", a.get(1).map_or("", String::as_str));
    let out = c.stdin(Stdio::null()).output()?;
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    note(obj! { "op" => "launch", "code" => out.status.code().unwrap_or(-1), "out" => said.as_str() })?;
    if let Some(why) = flag("helper_refuse") {
        let ev = obj! { "ev" => "fail", "message" => why };
        append_text(&env_or("CCA_EVENTS", ""), &format!("{}\n", dumps(&ev)))?;
        eprintln!("没让它启动");
        return Ok(1);
    }
    let home = said.split("--gemini_dir=").nth(1).and_then(|s| s.split(['\'', ')', '\n']).next()).unwrap_or_default().to_string();
    let code = acp(&home)?;
    note(obj! { "op" => "exit" })?;
    Ok(code)
}
