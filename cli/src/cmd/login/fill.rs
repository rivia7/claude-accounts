//! 登录时在账号专属的 Chrome 里自动填 Team 给的登录密码（3.8.9 起；docs/dev/team.md「登录密码」）。
//!
//! 照密码管理器的做法，经 macOS 的「辅助功能」看账号专属的那个 Chrome（照 open_chrome 记下的 browser-runtime.json：进程号、启动时间
//! 都对得上）：焦点在这个工具的登录网站（Tool::pw_host，https）的密码框里、框是空的、页面上写着这个账号的邮箱时，把 Team 给的密码填进去、
//! 回车提交。一次登录只填一次：又回到空的密码框（对方不认这个密码）时说一声、改成自己输，不反复试。Google 的登录页先问邮箱时
//! 也替它填邮箱、回车；Google 已经照登录网址里的 login_hint 填好了这个邮箱时（agy 的登录就是这样，实测）只回车。Chrome 设好框里的字
//! 以后过一会儿才报新的字数：填完再看几眼、真有字了才提交（typed）。Antigravity 登录完跳到 antigravity.google 的页面上显示授权码：
//! 地址栏里那一下（state 对得上）也接住，交给 agy，不用贴。要点「继续」「允许」、要验证码的照常自己来。
//!
//! 不用 Chrome 的调试接口（CDP）：要带 --remote-debugging-* 起 Chrome，页面知道自己被自动控制（navigator.webdriver），Google 不让这样
//! 登录；固定端口的调试接口本机谁都连得上。辅助功能要运行 cca 的终端在「系统设置 › 隐私与安全性 › 辅助功能」里被允许：没允许时说一声、
//! 弹出系统的询问，这次照旧自己输。测试里（HOME 换过时）CCA_FAKE_AX 指一份假的页面（FakeScreen），不碰真的辅助功能

use super::sys::{interrupted, trap};
use super::{agy_login_target, ascii_only, q_get, q_some, visible_ascii, AGY_REDIRECT};
use crate::cmd::dock::home_swapped;
#[cfg(target_os = "macos")]
use crate::cmd::session::proc_starts;
use crate::cmd::team::team_password;
use crate::cmd::{arg, arity};
#[cfg(target_os = "macos")]
use crate::core::model::adir;
use crate::core::model::{name_of, parse_key};
use crate::core::tool::t;
use crate::py::fs::load_quiet;
use crate::py::obj::Dict;
#[cfg(any(target_os = "macos", test))]
use crate::py::path;
use crate::py::proc::{Cmd as Proc, Out};
use crate::py::time::{monotonic, sleep};
use crate::py::url::{parse_qsl, urlsplit};
use crate::py::{die, exit, R};
use crate::py::{io, proc};
use crate::{err, err_raw, out};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

/// 多久看一眼
const POLL: f64 = 0.3;
/// 最多盯多久（登录本身最多等 15 分钟）
const LIMIT: f64 = 1800.0;
/// Google 的登录页先问邮箱时，邮箱框的 id（accounts.google.com 的 identifierId）
const GOOGLE_EMAIL_ID: &str = "identifierId";

/// 一次登录要的
#[derive(Clone)]
struct Plan {
    /// 只在这个网站上填（Tool::pw_host）
    host: &'static str,
    /// 只认 https 的页面（只有手动测本机的测试页时是 false）
    https: bool,
    /// 给人看的：谁的登录页（Google、OpenAI）
    provider: &'static str,
    email: String,
    password: String,
    /// 给密码的 Team 的名字
    team: String,
    /// agy：这次登录的 state（接授权码）；别的工具是 None
    state: Option<String>,
    /// 多久看一眼（单元测试里是 0）
    poll: f64,
}

/// 浏览器这时的样子
#[derive(Debug, Clone, Default, PartialEq)]
struct View {
    /// 当前标签页的地址（窗口的 AXDocument）
    url: String,
    /// 有焦点的输入框（没有是 None）
    field: Option<Field>,
}

#[derive(Debug, Clone, Default, PartialEq)]
struct Field {
    /// 密码框
    secure: bool,
    /// 页面里这个框的 id（AXDOMIdentifier）
    id: String,
    /// 框里有几个字（AXNumberOfCharacters）；读不出是 -1（当作不是空的）
    chars: i64,
    /// 框里的字：只读 Google 的邮箱框（认出 Google 已经填好的这个邮箱：agy 的登录网址带着 login_hint），密码框、别的框都是空的
    value: String,
    /// 框所在的页面的地址（往上找到的 AXWebArea 的 AXURL：框在别的网站嵌进来的页面里时是那个网站的）
    page: String,
}

/// 看一眼的结果
enum Look {
    See(View),
    /// 这会儿看不到（窗口没有焦点、Chrome 一时没回）：只有真的辅助功能（macOS）会这样
    #[cfg_attr(not(target_os = "macos"), allow(dead_code))]
    Nothing,
    /// 不用再看了（假的页面放完了）
    Gone,
}

/// 看了一眼以后要做的
#[derive(Debug, PartialEq)]
enum Act {
    Wait,
    /// agy 的授权码
    Code(String),
    /// 说一句（跳到了授权码那一页却拿不到：state 对不上、登录页报错）
    Note(String),
    Email,
    /// Google 已经填好了这个邮箱（登录网址里的 login_hint）：只按回车
    Next,
    Password,
    /// 填过一次密码以后又回到了空的密码框：对方不认这个密码
    Refused,
}

/// 这次登录里已经做了的
#[derive(Default)]
struct Done {
    email: bool,
    password: bool,
    refused: bool,
    noted: Vec<String>,
}

/// 地址是这个网站的（scheme、主机名都对得上、不带端口；主机名不分大小写，子域名、别的端口上的同名主机都不算）
fn on_host(url: &str, host: &str, https: bool) -> bool {
    let Ok(u) = urlsplit(url) else { return false };
    (u.scheme == "https" || (!https && u.scheme == "http"))
        && u.hostname().is_some_and(|h| h == host)
        && matches!(u.port(), Ok(None))
}

/// agy 登录完跳到的那一页（AGY_REDIRECT?code=…&state=…）：Some(Ok(授权码)) 是这次登录的，Some(Err(给人看的)) 是那一页、却拿不到
/// （state 对不上、登录页报错），不是那一页（或者还没带上 code）是 None
fn callback(url: &str, state: &str) -> Option<Result<String, String>> {
    let (u, r) = (urlsplit(url).ok()?, urlsplit(AGY_REDIRECT).ok()?);
    if u.scheme != r.scheme || u.hostname() != r.hostname() || u.port().ok()? != r.port().ok()? || u.path != r.path {
        return None;
    }
    let q = parse_qsl(&u.query, true);
    if let Some(e) = q_some(&q, "error") {
        return Some(Err(format!("登录页报错：{}", ascii_only(e, None, 80))));
    }
    let code = q_some(&q, "code")?;
    if q_get(&q, "state") != Some(state) {
        return Some(Err("浏览器里跳到的不是这次登录的授权码（state 对不上）：照旧把这次的授权码贴回来".into()));
    }
    if !visible_ascii(code) {
        return Some(Err("浏览器地址里的授权码读不出来：照旧把页面上的授权码贴回来".into()));
    }
    Some(Ok(code.to_string()))
}

/// 照看到的定下一步（只看、不动手；说过的话、做过的事记在 d 里）
fn decide(p: &Plan, d: &mut Done, v: &View) -> Act {
    if let Some(got) = p.state.as_deref().and_then(|s| callback(&v.url, s)) {
        return match got {
            Ok(code) => Act::Code(code),
            Err(why) if d.noted.contains(&why) => Act::Wait,
            Err(why) => {
                d.noted.push(why.clone());
                Act::Note(why)
            }
        };
    }
    let Some(f) = v.field.as_ref().filter(|f| on_host(&f.page, p.host, p.https)) else { return Act::Wait };
    if f.secure {
        return match (f.chars, d.password, d.refused) {
            (0, false, _) => Act::Password,
            (0, true, false) => Act::Refused,
            _ => Act::Wait,
        };
    }
    if p.host == "accounts.google.com" && f.id == GOOGLE_EMAIL_ID && !d.email {
        if f.chars == 0 {
            return Act::Email;
        }
        // agy 的登录网址带着 login_hint：Google 已经把这个邮箱填好了（实测），只要按「下一步」；填着别的邮箱时不动
        if f.value.trim().to_lowercase() == p.email.to_lowercase() {
            return Act::Next;
        }
    }
    Act::Wait
}

/// 盯着浏览器的那一头：真的（辅助功能）或者测试里假的
trait Screen {
    fn look(&mut self) -> Look;
    /// 有焦点的框所在的页面上写着这个邮箱（不分大小写）
    fn mentions(&mut self, email: &str) -> bool;
    /// 把字填进有焦点的框（系统接受了是 true；框里真有字了没有，run 再看几眼：typed）
    fn type_in(&mut self, text: &str) -> bool;
    /// 回车提交（焦点还在刚填的框里、按出去了是 true）
    fn submit(&mut self) -> bool;
    /// 收尾（打开过的照原样关上）
    fn finish(&mut self);
}

/// 后台话的那一句提问（agy 问授权码、还没回车的）：后台说话时先换行，说完再打一遍它
static PROMPT: Mutex<Option<String>> = Mutex::new(None);

/// agy 问授权码时设上（问完是 None）
pub fn prompt_shown(p: Option<&str>) {
    *PROMPT.lock().unwrap_or_else(|e| e.into_inner()) = p.map(String::from);
}

/// 后台说一句（stderr）
fn say(msg: &str) {
    let g = PROMPT.lock().unwrap_or_else(|e| e.into_inner());
    match g.as_deref() {
        Some(p) => err_raw!("\n{msg}\n{p}"),
        None => err!("{msg}"),
    }
    io::flush_err();
}

/// 填进去以后最多再看几眼（每眼 0.1 秒）等框里真有字：Chrome 设好值以后过一会儿才报新的字数（实测：刚设完读还是 0）
const TYPE_LOOKS: usize = 30;

/// 刚填的那个框（还是它：密码框还是邮箱框、id、页面都一样）里有字了；单元测试里（poll 是 0）不等
fn typed(p: &Plan, s: &mut dyn Screen, want: &Field) -> bool {
    for _ in 0..TYPE_LOOKS {
        if let Look::See(v) = s.look() {
            if v.field.as_ref().is_some_and(|f| f.secure == want.secure && f.id == want.id && f.page == want.page && f.chars > 0) {
                return true;
            }
        }
        sleep(if p.poll > 0.0 { 0.1 } else { 0.0 });
    }
    false
}

/// 盯一次登录（后台线程里）；拿到 agy 的授权码放进 got
fn run(p: &Plan, s: &mut dyn Screen, stop: &AtomicBool, got: &Mutex<Option<String>>) {
    let mut d = Done::default();
    // 查过的页面写没写着这个邮箱（同一页不再查）
    let mut checked: Option<(String, bool)> = None;
    let t0 = monotonic();
    while !stop.load(Ordering::SeqCst) && monotonic() - t0 < LIMIT {
        let v = match s.look() {
            Look::See(v) => v,
            Look::Nothing => {
                sleep(p.poll);
                continue;
            }
            Look::Gone => break,
        };
        match decide(p, &mut d, &v) {
            Act::Code(c) => {
                *got.lock().unwrap_or_else(|e| e.into_inner()) = Some(c);
                break;
            }
            Act::Note(m) => say(&format!("  {m}")),
            Act::Email => {
                d.email = true;
                let want = v.field.clone().unwrap_or_default();
                if s.type_in(&p.email) && typed(p, s, &want) {
                    let then = if s.submit() { "、提交" } else { "：在浏览器里点「下一步」" };
                    say(&format!("  已在登录页填好邮箱 {}{then}", p.email));
                } else {
                    say("  没能把邮箱填进登录页：请自己输入");
                }
            }
            Act::Next => {
                d.email = true;
                let then = if s.submit() { "已提交" } else { "在浏览器里点「下一步」" };
                say(&format!("  登录页上已经填好邮箱 {}：{then}", p.email));
            }
            Act::Password => {
                let page = v.field.as_ref().map(|f| f.page.clone()).unwrap_or_default();
                let mine = match &checked {
                    Some((pg, ok)) if *pg == page => *ok,
                    _ => {
                        let ok = s.mentions(&p.email);
                        if !ok {
                            say(&format!("  登录页上不是 {} 的登录：没有自动填密码", p.email));
                        }
                        checked = Some((page, ok));
                        ok
                    }
                };
                if mine {
                    d.password = true;
                    let want = v.field.clone().unwrap_or_default();
                    if !(s.type_in(&p.password) && typed(p, s, &want)) {
                        // 不再试；之后看到的空密码框也不当成对方不认
                        d.refused = true;
                        say("  没能把密码填进登录页：请自己输入");
                    } else if s.submit() {
                        say(&format!("  已填好「{}」给的密码、提交", p.team));
                    } else {
                        say(&format!("  已填好「{}」给的密码：在浏览器里点「下一步」", p.team));
                    }
                }
            }
            Act::Refused => {
                d.refused = true;
                say(&format!(
                    "  {} 没接受「{}」给的密码（可能改过了）：请在浏览器里自己输入，再告诉 Team 的管理员",
                    p.provider, p.team
                ));
            }
            Act::Wait => {}
        }
        sleep(p.poll);
    }
    s.finish();
}

/// 测试里假的页面：HOME 换过（测试的沙箱）时才认 CCA_FAKE_AX
fn fake_path() -> Option<String> {
    proc::getenv("CCA_FAKE_AX").filter(|f| !f.is_empty() && home_swapped())
}

/// 测试里假的浏览器（CCA_FAKE_AX 指的 JSON）：{"trusted": 默认 true（false：像终端没被允许用辅助功能）, "chrome": 默认 true（false：像
/// 找不到账号的 Chrome）, "pages": [{"url": 地址（{state} 换成这次登录的）, "field": {"secure", "id", "chars"（默认是 value 的长度）, "value"（框里原来的字：
/// Google 照 login_hint 填好的邮箱）, "lag"（填了以后还有几眼看到的是原来的样子：像 Chrome，设好值以后过一会儿才报新的字数）, "page"（默认同 url）} | 没有,
/// "texts": [页面上的字…], "auto": 看几眼以后自己翻到下一页（像用户点了「继续」）}]}。提交以后翻到下一页；放完了就不再看。
/// 做了什么一行一句记在同名的 .log 里（TYPE 字、SUBMIT、FINISH）
struct FakeScreen {
    pages: Vec<Dict>,
    at: usize,
    looks: i64,
    /// 这一页填进去的字（几个字、是什么）
    typed: Option<(i64, String)>,
    /// 填了以后还有几眼看到的是原来的样子（field 的 lag）
    lag: i64,
    log: String,
    state: String,
}

impl FakeScreen {
    fn open(file: &str, state: &str) -> Option<FakeScreen> {
        let j = load_quiet(file)?.as_dict()?;
        let pages = j.list("pages").map(|l| l.items().iter().filter_map(|p| p.as_dict()).collect()).unwrap_or_default();
        Some(FakeScreen { pages, at: 0, looks: 0, typed: None, lag: 0, log: format!("{file}.log"), state: state.to_string() })
    }

    fn note(&self, line: &str) {
        use std::io::Write;
        if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&self.log) {
            let _ = writeln!(f, "{line}");
        }
    }

    fn turn(&mut self) {
        self.at += 1;
        self.looks = 0;
        self.typed = None;
        self.lag = 0;
    }
}

impl Screen for FakeScreen {
    fn look(&mut self) -> Look {
        let Some(p) = self.pages.get(self.at).cloned() else { return Look::Gone };
        self.looks += 1;
        let url = p.str("url").map(|u| u.replace("{state}", &self.state)).unwrap_or_default();
        let lagging = self.typed.is_some() && self.lag > 0;
        if lagging {
            self.lag -= 1;
        }
        let field = p.dict("field").map(|f| {
            let secure = f.truthy("secure");
            let shown = f.str("value").map(|s| s.to_string()).unwrap_or_default();
            let n = f.get("chars").and_then(|c| c.as_int()).unwrap_or(shown.encode_utf16().count() as i64);
            let (chars, value) = match &self.typed {
                Some((k, t)) if !lagging => (*k, t.clone()),
                _ => (n, shown),
            };
            let id = f.str("id").map(|s| s.to_string()).unwrap_or_default();
            Field {
                secure,
                // 和真的一样：只给 Google 的邮箱框里的字
                value: if !secure && id == GOOGLE_EMAIL_ID { value } else { String::new() },
                id,
                chars,
                page: f.str("page").map(|s| s.to_string()).unwrap_or_else(|| url.clone()),
            }
        });
        if p.get("auto").and_then(|n| n.as_int()).is_some_and(|n| self.looks >= n) {
            self.turn();
        }
        Look::See(View { url, field })
    }

    fn mentions(&mut self, email: &str) -> bool {
        let texts = self.pages.get(self.at).and_then(|p| p.list("texts")).map(|l| l.items()).unwrap_or_default();
        texts.iter().filter_map(|x| x.as_str()).any(|s| s.to_lowercase().contains(&email.to_lowercase()))
    }

    fn type_in(&mut self, text: &str) -> bool {
        self.note(&format!("TYPE {text}"));
        self.typed = Some((text.encode_utf16().count() as i64, text.to_string()));
        self.lag =
            self.pages.get(self.at).and_then(|p| p.dict("field")).and_then(|f| f.get("lag").and_then(|n| n.as_int())).unwrap_or(0);
        true
    }

    fn submit(&mut self) -> bool {
        self.note("SUBMIT");
        self.turn();
        true
    }

    fn finish(&mut self) {
        self.note("FINISH");
    }
}

/// 盯哪一个
enum Source {
    /// 真的：账号专属的 Chrome 的进程号
    #[cfg(target_os = "macos")]
    Ax(i32),
    /// 测试里假的：那份 JSON
    Fake(String),
}

impl Source {
    fn open(&self, p: &Plan) -> Option<Box<dyn Screen>> {
        match self {
            #[cfg(target_os = "macos")]
            Source::Ax(pid) => Some(Box::new(ax::AxScreen::new(*pid)?)),
            Source::Fake(f) => Some(Box::new(FakeScreen::open(f, p.state.as_deref().unwrap_or(""))?)),
        }
    }
}

/// 账号专属的 Chrome 的进程号：open_chrome 记下的 browser-runtime.json 里的进程号，它的启动时间还对得上（没退出、号没被别的进程用掉）
#[cfg(target_os = "macos")]
fn chrome_pid(key: &str) -> Option<i32> {
    let j = load_quiet(&path::join(&adir(key), "browser-runtime.json"))?.as_dict()?;
    let (pid, started) = (j.get("pid")?.as_int()?, j.get("started")?.as_int()?);
    (started != 0 && proc_starts(&[pid]).get(&pid) == Some(&started)).then_some(i32::try_from(pid).ok()?)
}

/// 运行 cca 的终端叫什么（说要在系统设置里允许谁：这里的辅助功能、客户端更新的「App管理」）
pub(crate) fn terminal_name() -> String {
    match proc::getenv("TERM_PROGRAM").unwrap_or_default().as_str() {
        "Apple_Terminal" => "「终端」".into(),
        "iTerm.app" => "iTerm".into(),
        "WarpTerminal" => "Warp".into(),
        "vscode" => "VS Code".into(),
        "" => "运行 cca 的终端".into(),
        other => format!("运行 cca 的终端（{other}）"),
    }
}

/// 一次登录里在后台盯着账号专属的 Chrome 的那个线程；drop 时停下、等它收尾
pub struct Filler {
    stop: Arc<AtomicBool>,
    got: Arc<Mutex<Option<String>>>,
    kid: Option<JoinHandle<()>>,
}

impl Filler {
    /// 这个账号（key）有 Team 给的登录密码时，在后台盯着它专属的 Chrome（登录页已经打开了：run_browser 之后）。state：agy 这次登录的
    /// state（接授权码）。没有密码、登录不用密码的工具、服务器上登录（只记下网址交给 Mac）、不在 macOS 上时是 None，不说话；终端没被
    /// 允许用辅助功能、找不到它的 Chrome 时说一声，也是 None：照旧自己输
    pub fn start(key: &str, state: Option<&str>) -> Option<Filler> {
        let tool = t();
        let email = parse_key(key).1.to_lowercase();
        if email.is_empty() || tool.pw_host.is_empty() || proc::getenv("CCA_LOGIN_URL_FILE").is_some_and(|f| !f.is_empty()) {
            return None;
        }
        let tp = team_password(tool, &email)?;
        let name = name_of(key);
        let not_trusted = || {
            say(&format!(
                "  {name} 的登录密码是「{}」给的，要自动填得在「系统设置 › 隐私与安全性 › 辅助功能」里允许{}（允许以后下次登录就会自动填）：这次请自己输入密码",
                tp.team,
                terminal_name()
            ))
        };
        let no_chrome = || say(&format!("  找不到 {name} 专属的 Chrome，没有自动填「{}」给的密码：请自己输入", tp.team));
        let src = match fake_path() {
            Some(f) => {
                let j = load_quiet(&f).and_then(|j| j.as_dict()).unwrap_or_default();
                if matches!(j.get("trusted"), Some(crate::py::obj::V::Bool(false))) {
                    not_trusted();
                    return None;
                }
                if matches!(j.get("chrome"), Some(crate::py::obj::V::Bool(false))) {
                    no_chrome();
                    return None;
                }
                Source::Fake(f)
            }
            None => {
                #[cfg(target_os = "macos")]
                {
                    if !ax::available() {
                        return None;
                    }
                    if !ax::trusted(false) {
                        ax::trusted(true); // 弹出系统的询问：把这个终端加进辅助功能的名单（还没勾上）
                        not_trusted();
                        return None;
                    }
                    let Some(pid) = chrome_pid(key) else {
                        no_chrome();
                        return None;
                    };
                    Source::Ax(pid)
                }
                #[cfg(not(target_os = "macos"))]
                return None;
            }
        };
        say(&format!(
            "  {name} 的登录密码是「{}」给的：会在它专属的 Chrome 里自动填好、提交（要你点「继续」「允许」、要验证码的照常自己来）",
            tp.team
        ));
        let plan = Plan {
            host: tool.pw_host,
            https: true,
            provider: tool.region_name,
            email,
            password: tp.password,
            team: tp.team,
            state: state.map(String::from),
            poll: POLL,
        };
        let (stop, got) = (Arc::new(AtomicBool::new(false)), Arc::new(Mutex::new(None)));
        let (s2, g2) = (stop.clone(), got.clone());
        let kid = std::thread::Builder::new()
            .name("cca-fill".into())
            .spawn(move || {
                if let Some(mut s) = src.open(&plan) {
                    run(&plan, s.as_mut(), &s2, &g2);
                }
            })
            .ok()?;
        Some(Filler { stop, got, kid: Some(kid) })
    }

    /// 接住的 agy 授权码（拿一次就没了：agy 不认它时改成自己贴）
    pub fn take_code(&self) -> Option<String> {
        self.got.lock().unwrap_or_else(|e| e.into_inner()).take()
    }

    /// 还在盯着
    pub fn running(&self) -> bool {
        self.kid.as_ref().is_some_and(|k| !k.is_finished())
    }
}

impl Drop for Filler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(k) = self.kid.take() {
            let _ = k.join();
        }
    }
}

/// 经 dlopen 用 CoreFoundation、ApplicationServices（辅助功能）和 CoreGraphics（按回车）。用到时才载入（cli/CLAUDE.md：启动的路上
/// 不加东西）
#[cfg(target_os = "macos")]
mod ax {
    use super::{sleep, Look, Screen, View, GOOGLE_EMAIL_ID};
    use std::collections::VecDeque;
    use std::ffi::{c_char, c_void, CStr, CString};
    use std::sync::OnceLock;

    type Ref = *const c_void;

    const UTF8: u32 = 0x0800_0100; // kCFStringEncodingUTF8
    const SINT64: isize = 4; // kCFNumberSInt64Type
    const RETURN: u16 = 36; // kVK_Return
    /// 找邮箱时最多看几个元素、几秒（Google、OpenAI 的登录页都只有几百个）
    const SCAN_MAX: usize = 4000;
    const SCAN_SECS: f64 = 3.0;

    struct Lib {
        string_create: unsafe extern "C" fn(Ref, *const c_char, u32) -> Ref,
        string_length: unsafe extern "C" fn(Ref) -> isize,
        string_max: unsafe extern "C" fn(isize, u32) -> isize,
        string_get: unsafe extern "C" fn(Ref, *mut c_char, isize, u32) -> u8,
        type_of: unsafe extern "C" fn(Ref) -> usize,
        string_type: unsafe extern "C" fn() -> usize,
        url_type: unsafe extern "C" fn() -> usize,
        url_string: unsafe extern "C" fn(Ref) -> Ref,
        number_type: unsafe extern "C" fn() -> usize,
        number_get: unsafe extern "C" fn(Ref, isize, *mut c_void) -> u8,
        array_type: unsafe extern "C" fn() -> usize,
        array_count: unsafe extern "C" fn(Ref) -> isize,
        array_at: unsafe extern "C" fn(Ref, isize) -> Ref,
        boolean_type: unsafe extern "C" fn() -> usize,
        boolean_value: unsafe extern "C" fn(Ref) -> u8,
        equal: unsafe extern "C" fn(Ref, Ref) -> u8,
        retain: unsafe extern "C" fn(Ref) -> Ref,
        release: unsafe extern "C" fn(Ref),
        dict_create: unsafe extern "C" fn(Ref, *const Ref, *const Ref, isize, Ref, Ref) -> Ref,
        k_true: Ref,
        k_false: Ref,
        key_callbacks: Ref,
        value_callbacks: Ref,
        element_type: unsafe extern "C" fn() -> usize,
        app_element: unsafe extern "C" fn(i32) -> Ref,
        copy_attr: unsafe extern "C" fn(Ref, Ref, *mut Ref) -> i32,
        set_attr: unsafe extern "C" fn(Ref, Ref, Ref) -> i32,
        set_timeout: unsafe extern "C" fn(Ref, f32) -> i32,
        trusted: unsafe extern "C" fn() -> u8,
        trusted_with: unsafe extern "C" fn(Ref) -> u8,
        k_prompt: Ref,
        key_event: unsafe extern "C" fn(Ref, u16, bool) -> Ref,
        post_to_pid: unsafe extern "C" fn(i32, Ref),
    }

    // SAFETY: 里面的指针都指着系统框架里的常量（kCFBooleanTrue 这些）和函数，载入以后不变、不释放，哪个线程读都一样
    unsafe impl Send for Lib {}
    // SAFETY: 同上：只读
    unsafe impl Sync for Lib {}

    /// 库里的一个函数
    ///
    /// # Safety
    /// handle 是 dlopen 给的；T 必须是和这个符号的 C 声明一致的 extern "C" fn 指针类型
    unsafe fn symbol<T: Copy>(handle: *mut c_void, name: &CStr) -> Option<T> {
        assert_eq!(std::mem::size_of::<T>(), std::mem::size_of::<*mut c_void>());
        // SAFETY: handle 有效，name 以 0 结尾
        let p = unsafe { libc::dlsym(handle, name.as_ptr()) };
        // SAFETY: T 和指针一样大（上面核对过），调用方保证它就是这个符号的类型
        (!p.is_null()).then(|| unsafe { std::mem::transmute_copy::<*mut c_void, T>(&p) })
    }

    /// 库里的一个常量的地址
    fn data(handle: *mut c_void, name: &CStr) -> Option<*const c_void> {
        // SAFETY: handle 有效，name 以 0 结尾
        let p = unsafe { libc::dlsym(handle, name.as_ptr()) };
        (!p.is_null()).then_some(p as *const c_void)
    }

    fn open(path: &CStr) -> Option<*mut c_void> {
        // SAFETY: 路径以 0 结尾；库载入以后一直留着（不 dlclose），里面的函数、常量一直有效
        let h = unsafe { libc::dlopen(path.as_ptr(), libc::RTLD_LAZY) };
        (!h.is_null()).then_some(h)
    }

    fn lib() -> Option<&'static Lib> {
        static LIB: OnceLock<Option<Lib>> = OnceLock::new();
        LIB.get_or_init(|| {
            let cf = open(c"/System/Library/Frameworks/CoreFoundation.framework/CoreFoundation")?;
            let ax = open(c"/System/Library/Frameworks/ApplicationServices.framework/ApplicationServices")?;
            let cg = open(c"/System/Library/Frameworks/CoreGraphics.framework/CoreGraphics")?;
            // 常量是 CFTypeRef 型的变量（kCFBooleanTrue 这些）：取它的值；kCFType…CallBacks 是结构体：要的就是它的地址
            // SAFETY: 这几个符号在头文件里就是 const CFTypeRef
            let value = |h, n| data(h, n).map(|p| unsafe { *(p as *const Ref) });
            // SAFETY: 各个字段的类型就是这些函数在 CoreFoundation、HIServices、CoreGraphics 头文件里的声明
            unsafe {
                Some(Lib {
                    string_create: symbol(cf, c"CFStringCreateWithCString")?,
                    string_length: symbol(cf, c"CFStringGetLength")?,
                    string_max: symbol(cf, c"CFStringGetMaximumSizeForEncoding")?,
                    string_get: symbol(cf, c"CFStringGetCString")?,
                    type_of: symbol(cf, c"CFGetTypeID")?,
                    string_type: symbol(cf, c"CFStringGetTypeID")?,
                    url_type: symbol(cf, c"CFURLGetTypeID")?,
                    url_string: symbol(cf, c"CFURLGetString")?,
                    number_type: symbol(cf, c"CFNumberGetTypeID")?,
                    number_get: symbol(cf, c"CFNumberGetValue")?,
                    array_type: symbol(cf, c"CFArrayGetTypeID")?,
                    array_count: symbol(cf, c"CFArrayGetCount")?,
                    array_at: symbol(cf, c"CFArrayGetValueAtIndex")?,
                    boolean_type: symbol(cf, c"CFBooleanGetTypeID")?,
                    boolean_value: symbol(cf, c"CFBooleanGetValue")?,
                    equal: symbol(cf, c"CFEqual")?,
                    retain: symbol(cf, c"CFRetain")?,
                    release: symbol(cf, c"CFRelease")?,
                    dict_create: symbol(cf, c"CFDictionaryCreate")?,
                    k_true: value(cf, c"kCFBooleanTrue")?,
                    k_false: value(cf, c"kCFBooleanFalse")?,
                    key_callbacks: data(cf, c"kCFTypeDictionaryKeyCallBacks")?,
                    value_callbacks: data(cf, c"kCFTypeDictionaryValueCallBacks")?,
                    element_type: symbol(ax, c"AXUIElementGetTypeID")?,
                    app_element: symbol(ax, c"AXUIElementCreateApplication")?,
                    copy_attr: symbol(ax, c"AXUIElementCopyAttributeValue")?,
                    set_attr: symbol(ax, c"AXUIElementSetAttributeValue")?,
                    set_timeout: symbol(ax, c"AXUIElementSetMessagingTimeout")?,
                    trusted: symbol(ax, c"AXIsProcessTrusted")?,
                    trusted_with: symbol(ax, c"AXIsProcessTrustedWithOptions")?,
                    k_prompt: value(ax, c"kAXTrustedCheckOptionPrompt")?,
                    key_event: symbol(cg, c"CGEventCreateKeyboardEvent")?,
                    post_to_pid: symbol(cg, c"CGEventPostToPid")?,
                })
            }
        })
        .as_ref()
    }

    /// 载得了这几个库
    pub fn available() -> bool {
        lib().is_some()
    }

    /// 这个进程（实际是运行它的终端）被允许用辅助功能。prompt：没被允许时弹出系统的询问（把终端加进名单，用户去勾上）
    pub fn trusted(prompt: bool) -> bool {
        let Some(l) = lib() else { return false };
        if !prompt {
            // SAFETY: 没有参数
            return unsafe { (l.trusted)() } != 0;
        }
        let (keys, values) = ([l.k_prompt], [l.k_true]);
        // SAFETY: 一对键值，回调是 CoreFoundation 自己的那两套（会 retain 键值）
        let opts = Cf::own(unsafe {
            (l.dict_create)(std::ptr::null(), keys.as_ptr(), values.as_ptr(), 1, l.key_callbacks, l.value_callbacks)
        });
        // SAFETY: opts 是刚建的字典
        opts.is_some_and(|o| unsafe { (l.trusted_with)(o.0) } != 0)
    }

    /// 自己会放掉的 CF 对象（Create、Copy 来的；Get 来的先 retain）
    struct Cf(Ref);

    impl Drop for Cf {
        fn drop(&mut self) {
            // 空的不放：CFRelease(NULL) 让进程当场停下。own、borrowed 不造空的，这里再挡一道（同 dock.rs 的 Held）
            if let (false, Some(l)) = (self.0.is_null(), lib()) {
                // SAFETY: 这一份引用是这个 Cf 自己的
                unsafe { (l.release)(self.0) }
            }
        }
    }

    impl Cf {
        fn own(r: Ref) -> Option<Cf> {
            // 不能写成 then_some(Cf(r))：它先造出 Cf(r) 再看真假，r 是空的时丢掉那个 Cf，drop 就对空指针 CFRelease，CoreFoundation
            // 当场停下这个进程（Trace/BPT trap，3.8.9）。读不到的属性（AXEnhancedUserInterface 没开时这些）拿回来的就是空的
            if r.is_null() {
                None
            } else {
                Some(Cf(r))
            }
        }

        fn borrowed(r: Ref) -> Option<Cf> {
            let l = lib()?;
            // SAFETY: r 是有效的 CF 对象（Get 规则：不归我们），retain 一份归这个 Cf
            (!r.is_null()).then(|| Cf(unsafe { (l.retain)(r) }))
        }

        fn is(&self, ty: unsafe extern "C" fn() -> usize) -> bool {
            // SAFETY: self.0 是有效的 CF 对象；ty 是 …GetTypeID
            lib().is_some_and(|l| unsafe { (l.type_of)(self.0) == ty() })
        }

        fn text(&self) -> Option<String> {
            let l = lib()?;
            if !self.is(l.string_type) {
                return None;
            }
            // SAFETY: 是 CFString
            unsafe { string_of(l, self.0) }
        }

        fn url_text(&self) -> Option<String> {
            let l = lib()?;
            if !self.is(l.url_type) {
                return self.text();
            }
            // SAFETY: 是 CFURL；CFURLGetString 给的不归我们（不放）
            unsafe { string_of(l, (l.url_string)(self.0)) }
        }

        fn int(&self) -> Option<i64> {
            let l = lib()?;
            if !self.is(l.number_type) {
                return None;
            }
            let mut n: i64 = 0;
            // SAFETY: 是 CFNumber，n 放得下 64 位整数
            (unsafe { (l.number_get)(self.0, SINT64, (&mut n as *mut i64).cast()) } != 0).then_some(n)
        }

        fn boolean(&self) -> Option<bool> {
            let l = lib()?;
            // SAFETY: 是 CFBoolean
            self.is(l.boolean_type).then(|| unsafe { (l.boolean_value)(self.0) } != 0)
        }

        fn items(&self) -> Vec<Cf> {
            let Some(l) = lib() else { return Vec::new() };
            if !self.is(l.array_type) {
                return Vec::new();
            }
            // SAFETY: 是 CFArray；取出来的每一项不归我们：borrowed 会 retain
            let n = unsafe { (l.array_count)(self.0) };
            (0..n).filter_map(|i| Cf::borrowed(unsafe { (l.array_at)(self.0, i) })).collect()
        }
    }

    /// CFString → String
    ///
    /// # Safety
    /// s 是有效的 CFString 或空指针
    unsafe fn string_of(l: &Lib, s: Ref) -> Option<String> {
        if s.is_null() {
            return None;
        }
        // SAFETY: s 是 CFString
        let cap = unsafe { (l.string_max)((l.string_length)(s), UTF8) } + 1;
        if !(1..1 << 24).contains(&cap) {
            return None;
        }
        let mut buf = vec![0u8; cap as usize];
        // SAFETY: buf 有 cap 个字节
        if unsafe { (l.string_get)(s, buf.as_mut_ptr().cast(), cap, UTF8) } == 0 {
            return None;
        }
        let end = buf.iter().position(|b| *b == 0).unwrap_or(buf.len());
        buf.truncate(end);
        String::from_utf8(buf).ok()
    }

    fn cf_string(s: &str) -> Option<Cf> {
        let l = lib()?;
        let c = CString::new(s).ok()?;
        // SAFETY: c 以 0 结尾；建出来的归 Cf
        Cf::own(unsafe { (l.string_create)(std::ptr::null(), c.as_ptr(), UTF8) })
    }

    /// 辅助功能里的一个元素（App、窗口、网页里的框……）
    struct El(Cf);

    impl El {
        fn app(pid: i32) -> Option<El> {
            let l = lib()?;
            // SAFETY: 建出来的归这个 El
            let e = El(Cf::own(unsafe { (l.app_element)(pid) })?);
            // 对方卡住时最多等 3 秒（默认 6 秒）
            // SAFETY: e 是有效的 AXUIElement
            unsafe { (l.set_timeout)(e.0 .0, 3.0) };
            Some(e)
        }

        fn attr(&self, name: &str) -> Option<Cf> {
            let l = lib()?;
            let k = cf_string(name)?;
            let mut out: Ref = std::ptr::null();
            // SAFETY: 元素、属性名都有效；拿到的值归我们（Copy 规则）
            let rc = unsafe { (l.copy_attr)(self.0 .0, k.0, &mut out) };
            let v = Cf::own(out);
            if rc != 0 {
                return None;
            }
            v
        }

        fn el(&self, name: &str) -> Option<El> {
            let l = lib()?;
            self.attr(name).filter(|v| v.is(l.element_type)).map(El)
        }

        fn text(&self, name: &str) -> Option<String> {
            self.attr(name).and_then(|v| v.text())
        }

        fn set(&self, name: &str, v: Ref) -> bool {
            let (Some(l), Some(k)) = (lib(), cf_string(name)) else { return false };
            // SAFETY: 元素、属性名、值都有效
            unsafe { (l.set_attr)(self.0 .0, k.0, v) == 0 }
        }

        fn set_bool(&self, name: &str, on: bool) -> bool {
            lib().is_some_and(|l| self.set(name, if on { l.k_true } else { l.k_false }))
        }

        fn same(&self, o: &El) -> bool {
            // SAFETY: 两个都是有效的 CF 对象
            lib().is_some_and(|l| unsafe { (l.equal)(self.0 .0, o.0 .0) } != 0)
        }

        fn kids(&self) -> Vec<El> {
            let Some(l) = lib() else { return Vec::new() };
            self.attr("AXChildren")
                .map(|a| a.items().into_iter().filter(|x| x.is(l.element_type)).map(El).collect())
                .unwrap_or_default()
        }
    }

    /// 往上找到这个元素所在的网页（AXWebArea：框在嵌进来的页面里时是那一页）
    fn web_area(e: &El) -> Option<El> {
        let mut cur = e.el("AXParent")?;
        for _ in 0..100 {
            if cur.text("AXRole").as_deref() == Some("AXWebArea") {
                return Some(cur);
            }
            cur = cur.el("AXParent")?;
        }
        None
    }

    /// 经辅助功能看账号专属的那个 Chrome
    pub struct AxScreen {
        pid: i32,
        app: El,
        /// 上一眼看到的有焦点的框、它所在的网页
        field: Option<El>,
        area: Option<El>,
        /// 是我们打开的网页内容的辅助功能：收尾时关上
        restore: bool,
    }

    impl AxScreen {
        pub fn new(pid: i32) -> Option<AxScreen> {
            let app = El::app(pid)?;
            // Chrome 平时不把网页的内容交给辅助功能：像读屏软件那样打开它（AXEnhancedUserInterface；设的时候 Chrome 回的错不用管，实测照样
            // 打开）。原来就开着的（用着读屏软件）收尾时不动
            let was = app.attr("AXEnhancedUserInterface").and_then(|v| v.boolean()).unwrap_or(false);
            if !was {
                app.set_bool("AXEnhancedUserInterface", true);
            }
            Some(AxScreen { pid, app, field: None, area: None, restore: !was })
        }
    }

    impl Screen for AxScreen {
        fn look(&mut self) -> Look {
            // 地址看主窗口：Chrome 自己的小窗（登录 Chrome 的提示、翻译、存密码）拿走焦点时，焦点所在的那个窗口没有地址（实测：
            // 第一次在这个 Chrome 里登录 Google 以后就会弹「以…的身份继续」）
            let Some(win) = self.app.el("AXMainWindow").or_else(|| self.app.el("AXFocusedWindow")) else { return Look::Nothing };
            let url = win.attr("AXDocument").and_then(|v| v.url_text()).unwrap_or_default();
            self.field = None;
            self.area = None;
            let field = self.app.el("AXFocusedUIElement").and_then(|f| {
                let role = f.text("AXRole")?;
                let secure = role == "AXSecureTextField" || f.text("AXSubrole").as_deref() == Some("AXSecureTextField");
                if role != "AXTextField" && !secure {
                    return None;
                }
                let area = web_area(&f)?;
                let page = area.attr("AXURL").and_then(|v| v.url_text()).unwrap_or_default();
                let chars = f.attr("AXNumberOfCharacters").and_then(|v| v.int()).unwrap_or(-1);
                let id = f.text("AXDOMIdentifier").unwrap_or_default();
                // 只读 Google 的邮箱框里的字（认出 Google 已经填好的邮箱）；密码框、别的框不读
                let value = if !secure && id == GOOGLE_EMAIL_ID { f.text("AXValue").unwrap_or_default() } else { String::new() };
                self.field = Some(f);
                self.area = Some(area);
                Some(super::Field { secure, id, chars, value, page })
            });
            Look::See(View { url, field })
        }

        fn mentions(&mut self, email: &str) -> bool {
            let Some(area) = self.area.as_ref() else { return false };
            let want = email.to_lowercase();
            let t0 = super::monotonic();
            let mut queue: VecDeque<El> = area.kids().into();
            let mut seen = 0;
            while let Some(e) = queue.pop_front() {
                seen += 1;
                if seen > SCAN_MAX || super::monotonic() - t0 > SCAN_SECS {
                    break;
                }
                if ["AXValue", "AXTitle", "AXDescription"]
                    .iter()
                    .any(|k| e.text(k).is_some_and(|s| s.to_lowercase().contains(&want)))
                {
                    return true;
                }
                queue.extend(e.kids());
            }
            false
        }

        fn type_in(&mut self, text: &str) -> bool {
            let (Some(f), Some(v)) = (self.field.as_ref(), cf_string(text)) else { return false };
            // 设 AXValue：Chrome 照用户输入一样发 input、change（实测）。框里的字数要过一会儿才更新（实测：刚设完读还是 0，3.8.9 当成了
            // 没填进去），填进去了没有由 run 再看几眼（typed）
            f.set("AXValue", v.0)
        }

        fn submit(&mut self) -> bool {
            let Some(f) = self.field.as_ref() else { return false };
            // 回车只送得到最前面的窗口：先把 Chrome 叫到前面，等它到了、焦点还在刚填的框里才按
            self.app.set_bool("AXFrontmost", true);
            sleep(0.4);
            if !self.app.el("AXFocusedUIElement").is_some_and(|now| now.same(f)) {
                return false;
            }
            let Some(l) = lib() else { return false };
            for down in [true, false] {
                // SAFETY: 不带事件源建一个键盘事件，建出来的归 Cf
                let Some(ev) = Cf::own(unsafe { (l.key_event)(std::ptr::null(), RETURN, down) }) else { return false };
                // SAFETY: ev 是有效的 CGEvent
                unsafe { (l.post_to_pid)(self.pid, ev.0) };
            }
            true
        }

        fn finish(&mut self) {
            self.field = None;
            self.area = None;
            if self.restore {
                self.app.set_bool("AXEnhancedUserInterface", false);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// 真的经辅助功能读：读不到的（这个测试进程没有窗口；没允许用辅助功能时什么都读不到）拿回来是空指针，不能对它 CFRelease。
        /// 3.8.9 的 own 先造出 Cf(空) 再丢掉，第一次读不到就让整个进程停下（测试里假的页面不走这一层，没测到）
        #[test]
        fn values_that_are_not_there() {
            assert!(Cf::own(std::ptr::null()).is_none());
            assert!(Cf::borrowed(std::ptr::null()).is_none());
            let l = lib().expect("载得了 CoreFoundation、ApplicationServices");
            let me = El::app(i32::try_from(std::process::id()).expect("进程号")).expect("建得了 AXUIElement");
            // SAFETY: me 是有效的 AXUIElement；等不到回答时别等满 3 秒
            unsafe { (l.set_timeout)(me.0 .0, 0.5) };
            assert!(me.el("AXMainWindow").is_none());
            assert!(me.el("AXFocusedWindow").is_none());
            assert!(me.el("AXFocusedUIElement").is_none());
            assert!(me.attr("AXEnhancedUserInterface").and_then(|v| v.boolean()) != Some(true));
            assert!(me.kids().is_empty());
        }
    }
}

/// py login-fill 账号 登录网址 [秒]（Mac 上，cca agy login-page：服务器上的账号在这台 Mac 上它专属的 Chrome 里登录，登录页已经打开了）：
/// 这个账号有 Team 给的登录密码时在那里自动填（Filler），接住登录后跳到的那一页上的授权码（state 照登录网址里的），放进剪贴板、打到 stdout。
/// 退出码：0 拿到了、复制好了；3 拿到了、没复制成；2 没有 Team 给的密码、自动填不了、不是 agy 的登录网址（原因说过了；bash 照旧让用户自己抄授权码）；
/// 1 没等到（最多等 秒，默认 900）、取消了（原因打到 stderr）
pub fn cmd_login_fill(args: &[String]) -> R<()> {
    arity("cmd_login_fill", args, 2, 3)?;
    let (key, url, timeout) = (args[0].as_str(), args[1].as_str(), arg(args, 2, "900"));
    let Some(secs) = crate::py::text::to_float(timeout) else {
        return die(format!("等多久写的不是秒数：{timeout}"));
    };
    // 只有 agy 的登录页登录完停在显示授权码的那一页上（Codex 的跳回本机：login-catch 接）；state 是空的接不住
    let Some(state) = agy_login_target(url).filter(|s| !s.is_empty()) else {
        return exit(2);
    };
    let Some(f) = Filler::start(key, Some(&state)) else {
        return exit(2);
    };
    err!("  登录完这里会接住页面上显示的授权码、放进剪贴板（不想等了按 Ctrl-C，照页面上显示的抄回服务器）");
    trap(libc::SIGINT, true);
    trap(libc::SIGTERM, false);
    let end = monotonic() + secs;
    let code = loop {
        if interrupted() {
            drop(f);
            return die("已取消");
        }
        if let Some(c) = f.take_code() {
            break c;
        }
        if !f.running() || monotonic() > end {
            drop(f);
            return die("没等到登录后页面上的授权码：登录完照页面上显示的复制下来，贴回服务器");
        }
        sleep(0.2);
    };
    drop(f);
    // 放进剪贴板；没有 pbcopy、10 秒没做完、退出码不是 0 都算没复制成
    let copied = matches!(Proc::new(["pbcopy"]).input(code.as_bytes()).stdout(Out::Null).stderr(Out::Null).timeout(10.0).run(), Ok(done) if done.rc == 0);
    out!("{code}");
    exit(if copied { 0 } else { 3 })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(host: &'static str, state: Option<&str>) -> Plan {
        Plan {
            host,
            https: true,
            provider: "Google",
            email: "alice@example.com".into(),
            password: "pw-1".into(),
            team: "组".into(),
            state: state.map(String::from),
            poll: 0.0,
        }
    }

    fn field(secure: bool, id: &str, chars: i64, page: &str) -> Option<Field> {
        Some(Field { secure, id: id.into(), chars, page: page.into(), ..Default::default() })
    }

    const PWD: &str = "https://accounts.google.com/v3/signin/challenge/pwd?TL=x";

    #[test]
    fn decides_only_on_the_right_page() {
        let p = plan("accounts.google.com", None);
        let mut d = Done::default();
        let v = |f: Option<Field>| View { url: PWD.into(), field: f };
        assert_eq!(decide(&p, &mut d, &v(field(true, "", 0, PWD))), Act::Password);
        for page in [
            "http://accounts.google.com/v3/signin/challenge/pwd",
            "https://accounts.google.com.evil.example/pwd",
            "https://evil.example/?next=https://accounts.google.com/",
            "https://sub.accounts.google.com/pwd",
            "https://accounts.google.com:8443/pwd",
            "",
        ] {
            assert_eq!(decide(&p, &mut d, &v(field(true, "", 0, page))), Act::Wait, "{page}");
        }
        assert_eq!(decide(&p, &mut d, &v(field(true, "", 3, PWD))), Act::Wait, "框里已经有字");
        assert_eq!(decide(&p, &mut d, &v(field(true, "", -1, PWD))), Act::Wait, "读不出几个字");
        assert_eq!(decide(&p, &mut d, &v(None)), Act::Wait);
        assert_eq!(decide(&p, &mut d, &v(field(false, "", 0, PWD))), Act::Wait, "普通的框不填密码");
        // 邮箱：只有 Google 那个框、空的、一次
        let id = "https://accounts.google.com/v3/signin/identifier";
        assert_eq!(decide(&p, &mut d, &v(field(false, GOOGLE_EMAIL_ID, 0, id))), Act::Email);
        assert_eq!(decide(&p, &mut d, &v(field(false, "other", 0, id))), Act::Wait);
        d.email = true;
        assert_eq!(decide(&p, &mut d, &v(field(false, GOOGLE_EMAIL_ID, 0, id))), Act::Wait);
        // Google 已经照登录网址里的 login_hint 填好了这个邮箱（真的 agy 登录就是这样）：只按「下一步」，一次；填着别的邮箱时不动
        let pre = |val: &str| {
            Some(Field {
                id: GOOGLE_EMAIL_ID.into(),
                chars: val.len() as i64,
                value: val.into(),
                page: id.into(),
                ..Default::default()
            })
        };
        let mut d2 = Done::default();
        assert_eq!(decide(&p, &mut d2, &v(pre("bob@example.com"))), Act::Wait);
        assert_eq!(decide(&p, &mut d2, &v(pre(" Alice@Example.com "))), Act::Next);
        d2.email = true;
        assert_eq!(decide(&p, &mut d2, &v(pre("alice@example.com"))), Act::Wait);
        let o = plan("auth.openai.com", None);
        assert_eq!(
            decide(&o, &mut Done::default(), &v(field(false, GOOGLE_EMAIL_ID, 0, "https://auth.openai.com/log-in"))),
            Act::Wait
        );
        assert_eq!(
            decide(&o, &mut Done::default(), &v(field(true, "", 0, "https://auth.openai.com/log-in/password"))),
            Act::Password
        );
        // 填过一次以后又是空的密码框：说一次对方不认，不再填
        d.password = true;
        assert_eq!(decide(&p, &mut d, &v(field(true, "", 0, PWD))), Act::Refused);
        d.refused = true;
        assert_eq!(decide(&p, &mut d, &v(field(true, "", 0, PWD))), Act::Wait);
    }

    #[test]
    fn catches_the_agy_code() {
        let p = plan("accounts.google.com", Some("st-1"));
        let mut d = Done::default();
        let at = |u: &str| View { url: u.into(), field: None };
        assert_eq!(
            decide(&p, &mut d, &at("https://antigravity.google/oauth-callback?code=4/abc&state=st-1")),
            Act::Code("4/abc".into())
        );
        let wrong = decide(&p, &mut d, &at("https://antigravity.google/oauth-callback?code=x&state=st-2"));
        assert!(matches!(wrong, Act::Note(ref m) if m.contains("state 对不上")), "{wrong:?}");
        assert_eq!(decide(&p, &mut d, &at("https://antigravity.google/oauth-callback?code=x&state=st-2")), Act::Wait, "说一次");
        assert!(
            matches!(decide(&p, &mut d, &at("https://antigravity.google/oauth-callback?error=access_denied&state=st-1")), Act::Note(ref m) if m.contains("access_denied"))
        );
        for u in [
            "https://antigravity.google/oauth-callback",
            "http://antigravity.google/oauth-callback?code=x&state=st-1",
            "https://antigravity.google.evil.example/oauth-callback?code=x&state=st-1",
            "https://antigravity.google/other?code=x&state=st-1",
            "https://evil.example/oauth-callback?code=x&state=st-1",
        ] {
            assert_eq!(decide(&p, &mut d, &at(u)), Act::Wait, "{u}");
        }
        // 不接授权码的工具（Codex）不看这一页
        assert_eq!(
            decide(
                &plan("auth.openai.com", None),
                &mut Done::default(),
                &at("https://antigravity.google/oauth-callback?code=x&state=st-1")
            ),
            Act::Wait
        );
    }

    /// 照一份假的页面走一遍 run：做了什么（.log）、接住的授权码
    fn walk(pages: &str, state: Option<&str>) -> (String, Option<String>) {
        let dir = crate::py::fs::TempDir::new().expect("临时目录");
        let f = path::join(&dir.path, "ax.json");
        std::fs::write(&f, format!(r#"{{"pages": {pages}}}"#)).expect("写得了");
        let p = plan("accounts.google.com", state);
        let mut s = FakeScreen::open(&f, state.unwrap_or("")).expect("读得了");
        let (stop, got) = (AtomicBool::new(false), Mutex::new(None));
        run(&p, &mut s, &stop, &got);
        let log = std::fs::read_to_string(format!("{f}.log")).unwrap_or_default();
        (log, got.into_inner().unwrap())
    }

    #[test]
    fn fills_once_and_catches_the_code() {
        let (log, code) = walk(
            r#"[{"url": "https://accounts.google.com/v3/signin/identifier", "field": {"id": "identifierId"}},
                {"url": "https://accounts.google.com/v3/signin/challenge/pwd", "field": {"secure": true}, "texts": ["Alice@Example.com"]},
                {"url": "https://accounts.google.com/signin/oauth/consent", "auto": 2},
                {"url": "https://antigravity.google/oauth-callback?code=good-ax&state={state}"}]"#,
            Some("st-9"),
        );
        assert_eq!(log, "TYPE alice@example.com\nSUBMIT\nTYPE pw-1\nSUBMIT\nFINISH\n");
        assert_eq!(code.as_deref(), Some("good-ax"));
        // 像真的 Google（2026-11-30 实测）：邮箱已经照 login_hint 填好（只按回车），填进密码框的字过两眼才看得到
        let (log, code) = walk(
            r#"[{"url": "https://accounts.google.com/v3/signin/identifier", "field": {"id": "identifierId", "value": "alice@example.com"}},
                {"url": "https://accounts.google.com/v3/signin/challenge/pwd", "field": {"secure": true, "lag": 2}, "texts": ["alice@example.com"]},
                {"url": "https://antigravity.google/oauth-callback?code=good-ax&state={state}"}]"#,
            Some("st-9"),
        );
        assert_eq!(log, "SUBMIT\nTYPE pw-1\nSUBMIT\nFINISH\n");
        assert_eq!(code.as_deref(), Some("good-ax"));
        // 填了以后字数一直不变（没填进去）：不提交，之后的空密码框也不说对方不认
        let (log, _) = walk(
            r#"[{"url": "https://accounts.google.com/pwd", "field": {"secure": true, "lag": 1000}, "texts": ["alice@example.com"], "auto": 40}]"#,
            None,
        );
        assert_eq!(log, "TYPE pw-1\nFINISH\n");
        // 页面上不是这个账号：不填
        let (log, _) = walk(
            r#"[{"url": "https://accounts.google.com/pwd", "field": {"secure": true}, "texts": ["bob@example.com"], "auto": 3}]"#,
            None,
        );
        assert_eq!(log, "FINISH\n");
        // 对方不认（又回到空的密码框）：不再填
        let (log, _) = walk(
            r#"[{"url": "https://accounts.google.com/pwd", "field": {"secure": true}, "texts": ["alice@example.com"]},
                {"url": "https://accounts.google.com/pwd", "field": {"secure": true}, "texts": ["alice@example.com"], "auto": 3}]"#,
            None,
        );
        assert_eq!(log, "TYPE pw-1\nSUBMIT\nFINISH\n");
    }
}
