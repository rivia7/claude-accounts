//! 远程启动的这一头（`remote-launch`，`cca remote launch`）：配对过的另一台机器允许这台机器用它的模板新建会话（那台机器上
//! `cca remote allow 这台机器的名字 launch on`）时，挑一个模板让它起一个会话、接进去——和 iPhone 上的 cca App 做的一样
//! （docs/dev/launch.md）。那台机器上的启动器在服务器上是一个“会话”（`far::FarLauncher`）：照接入会话那样要票据、连数据端口、
//! 握手，头一帧说要起哪个（LAUNCH，不发 HELLO），等它回话（LAUNCHED），它回完就断开。起来的是一个普通的会话，接着照
//! `cca remote attach` 那样接进去；刚起的可能还没在服务器上登记好：头 45 秒里隔 1.5 秒再问一次（同 iOS 的 `Attachment` 的
//! `freshFor`、`freshGap`）。线上的格式见 server/README.md「启动器」。
//!
//! - `remote-launch`：列出配对过的机器上能用的模板，一行一个：`机器  编号  名字  工具  账号  文件夹  参数`（账号是起的时候能挑的那几个）
//! - `remote-projects [机器] [--json]`：那台机器的授权目录里能挑哪些项目（dirs.rs；最近用过的在前），一行一个
//! - `remote-launch [机器] 模板 [--dir 项目] [--account 账号] [--line 开场白] [--review] [--size 列x行]`：起一个、接进去（要在终端里：先查，
//!   不在终端里什么都不起）。没写文件夹的模板要挑一个项目：`--dir` 写路径（`~/…` 是那台机器的主目录）或者名字，没写的在终端里问。
//!   机器认配对的名字、配对编号的前几位（同 `cca remote allow`）；模板认编号、名字；只有一台机器上有这个模板时不用写机器。账号认名字
//!   （这台机器上的别名、那台机器说的名字）、编号（`--json` 里的 `accounts[].id`）；那台机器上能挑的只有一个时不用写。`--review`：这个会话打开
//!   并行评审（由谁评审是那台机器上选的：`FarLauncher::reviewer`）
//! - 加 `--json`（界面 App，PROTOCOL 9.5）：起一个、等它在服务器上登记好，stdout 一份文档（新会话的编号、`remote list --json` 里
//!   它那一项），不接进去。`--digest 摘要`：App 列出来时看到的模板的摘要（那台机器上改过了就不起：`changed`）。失败时设了
//!   `CCA_EVENTS` 的话另记一条 `fail` 事件（原因的话和 stderr 的一样）
//! - 那台机器打开了启动前的检查（`cca risk set intercept on`）、发现了可以照样启动的风险（`risk_confirm`）：照它写的问（[`RiskPrompt`]）。
//!   终端里当场问；`--json` 的记一条 `consent` 事件就退出，App 问好了带着 `CCA_GRANT` 重跑。同意了的带着它给的授权（`g`）再说一次；
//!   几样一样一样地问，前面同意过的一直带着
//!
//! 退出码：1 问了、不启动，2 `--json` 的要先问用户，64 用法不对、对上了好几个，65 没有这台机器、这个模板，那台机器没让这台机器远程启动
//! （或者它的启动器不在），66 经服务器没成（连不上、那台机器不在线、没等到回话，起来的会话 45 秒还没登记上），67 那台机器不起（模板改过了、
//! 会话太多……原因写在 stderr），69 不在终端里；接进去以后同 `cca remote attach`。

use super::attach::{self, EXIT_NOT_FOUND, EXIT_NO_TTY, EXIT_RELAY, EXIT_USAGE};
use super::far::{self, clean, Far, FarAccount, FarLauncher, FarTemplate};
use super::launch::{grant_ok, JOIN_GAP};
use super::local::{self, Decoder};
use super::manage::far_entry;
use super::peers::{self, Peer};
use super::pty::{self, Size};
use super::relay::{self, Server, Tunnel};
use crate::cmd::settings::home_tilde;
use crate::dict;
use crate::py::io::{flush_err, read_stdin_line};
use crate::py::json;
use crate::py::obj::{Dict, List, V};
use crate::py::path;
use crate::py::proc::getenv;
use crate::py::time::{monotonic, sleep};
use crate::py::{exit, R};

/// 那台机器不起（LAUNCHED 说了 `ok: false`）
pub const EXIT_REFUSED: i32 = 67;
/// 那台机器发现了可以照样启动的风险：终端里问了、不启动，`--json` 的要 App 先问用户
const EXIT_DECLINED: i32 = 1;
const EXIT_CONSENT: i32 = 2;
/// 发了 LAUNCH 以后最多等这么久回话（启动器自己等 LAUNCH 20 秒、起会话最多 4 秒，读有哪些项目最多 8 秒）
const ANSWER_WAIT: f64 = 25.0;
/// 起来的会话最多等这么久在服务器上登记好（iOS 的 `Attachment.freshFor`）
const FRESH_FOR: f64 = 45.0;
/// 等的时候隔这么久问一次（`freshGap`；服务器给每台设备限了流：每 2 秒 1 次、最多攒 30 次）
const FRESH_GAP: f64 = 1.5;
/// 新会话的大小的范围（和启动器的 `Ask::parse` 一样）；App 没说、问不到终端的大小时用 DEFAULT_SIZE
const COLS: std::ops::RangeInclusive<u16> = 20..=500;
const ROWS: std::ops::RangeInclusive<u16> = 5..=300;
const DEFAULT_SIZE: Size = Size { cols: 120, rows: 36 };
/// 开场白最多几个字（同 launch.rs 的 LINE_MAX）
const LINE_MAX: usize = 500;
/// 那台机器说的项目最多认这么多个（它自己最多列 400 个），一个的路径最多多少字节（dirs.rs 的 PATH_MAX）
const PROJECTS_MAX: usize = 1000;
const PATH_MAX: usize = 1024;
/// 终端里挑项目时一次列几个
const PROJECTS_SHOW: usize = 20;

const USAGE: &str =
    "用法：cca remote launch [机器] [模板] [--dir 项目] [--account 账号] [--line 开场白] [--review]（不写模板是列出能用的；起好以后接进去）";

fn usage() -> R<()> {
    crate::err!("{USAGE}");
    exit(EXIT_USAGE)
}

/// 没成：原因写到 stderr；给界面 App 跑的（设了 CCA_EVENTS）另记一条 fail 事件（PROTOCOL 4.1）。返回退出码
fn fail(code: i32, why: &str) -> R<()> {
    crate::err!("{why}");
    crate::cmd::fail_event("error", why);
    exit(code)
}

/// 开场白能不能发：不是空白，不超过 500 个字，没有控制字符（换行、制表符也算）
fn line_ok(s: &str) -> bool {
    s.chars().count() <= LINE_MAX && !s.trim().is_empty() && !s.chars().any(char::is_control)
}

/// `列x行`
fn parse_size(s: &str) -> Option<Size> {
    let (c, r) = s.split_once('x')?;
    Some(Size { cols: c.parse().ok()?, rows: r.parse().ok()? })
}

fn clamp(s: Size) -> Size {
    Size { cols: s.cols.clamp(*COLS.start(), *COLS.end()), rows: s.rows.clamp(*ROWS.start(), *ROWS.end()) }
}

/// 起这个模板时能挑的账号（那台机器上的 cca 是旧版的：None，模板用它自己的账号）
fn choices<'a>(l: &'a FarLauncher, t: &FarTemplate) -> Option<Vec<&'a FarAccount>> {
    l.accounts.as_ref().map(|list| list.iter().filter(|a| a.tool == t.tool).collect())
}

/// 列出来的一行：`机器  编号  名字  工具  账号  文件夹  参数`  另外设的`（账号是起的时候能挑的那几个；没有参数、没另外设模型这些的没有那一截）
fn row(l: &FarLauncher, t: &FarTemplate) -> String {
    let who = match choices(l, t) {
        Some(c) => c.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join("、"),
        None => t.account.clone(),
    };
    let mut s = format!("{}  {}  {}  {}  {}  {}", l.peer, t.id, t.name, t.tool, who, t.dir);
    if !t.args.is_empty() {
        s.push_str("  ");
        s.push_str(&t.args);
    }
    let knobs =
        super::template::knobs_text(Some(&*t.model).filter(|m| !m.is_empty()), Some(&*t.effort).filter(|e| !e.is_empty()), t.fast);
    if !knobs.is_empty() {
        s.push_str("  ");
        s.push_str(&knobs);
    }
    // 带着协作的：起的会话当领队（那台机器上的 cca 是旧版的看不出来）
    if let Some(sw) = &t.swarm {
        s.push_str("  ");
        s.push_str(&sw.text());
    }
    s
}

/// 用哪个账号起（want：--account 写的，认名字——这台机器上的别名、那台机器说的名字——和编号）。那台机器上能挑的只有一个时不用写；
/// 那台机器上的 cca 是旧版（说明里没有能挑的账号）时模板用它自己的账号：None，写了 --account 不行。Err：(退出码, 原因)
fn pick_for<'a>(l: &'a FarLauncher, t: &FarTemplate, want: Option<&str>) -> Result<Option<&'a FarAccount>, (i32, String)> {
    let Some(mine) = choices(l, t) else {
        return match want {
            None => Ok(None),
            Some(_) => Err((
                EXIT_USAGE,
                format!(
                    "「{}」上的 cca 是旧版：模板「{}」只能用它自己的账号（{}），不能 --account（先把那台机器上的 cca 更新到最新版）",
                    l.peer, t.name, t.account
                ),
            )),
        };
    };
    let names = || mine.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join("、");
    let Some(want) = want else {
        return match mine.as_slice() {
            [one] => Ok(Some(*one)),
            [] => Err((EXIT_NOT_FOUND, format!("「{}」上没有能用模板「{}」起会话的账号", l.peer, t.name))),
            _ => Err((EXIT_USAGE, format!("模板「{}」起的时候要挑账号：加上 --account 账号（能挑：{}）", t.name, names()))),
        };
    };
    if let Some(a) = mine.iter().find(|a| a.id == want) {
        return Ok(Some(*a));
    }
    let low = want.to_lowercase();
    let mut hits: Vec<&FarAccount> = mine.iter().copied().filter(|a| a.name == want || a.host_name == want).collect();
    if hits.is_empty() {
        hits = mine.iter().copied().filter(|a| a.name.to_lowercase() == low || a.host_name.to_lowercase() == low).collect();
    }
    match hits.as_slice() {
        [one] => Ok(Some(*one)),
        [] => Err((EXIT_NOT_FOUND, format!("模板「{}」能挑的账号里没有「{want}」（能挑：{}）", t.name, names()))),
        _ => {
            let ids: Vec<String> = hits.iter().map(|a| format!("{}（{}）", a.name, a.id)).collect();
            Err((EXIT_USAGE, format!("有 {} 个账号叫「{want}」：用编号（--account 编号）：{}", hits.len(), ids.join("、"))))
        }
    }
}

/// 起这个模板时能不能打开并行评审；Err：为什么不能（那台机器上还没选由谁评审、cca 是旧版）
fn review_ok(l: &FarLauncher, t: &FarTemplate) -> Result<(), String> {
    if l.reviewer(&t.tool).is_some() {
        return Ok(());
    }
    let tool = crate::core::tool::tools().iter().find(|x| x.name == t.tool);
    let (product, cmd) = tool.map_or(("", "cca"), |x| (x.product, x.cmd));
    Err(match l.reviews {
        None => format!("「{}」上的 cca 是旧版，起会话时打不开并行评审：先把它更新到最新版，或者不写 --review", l.peer),
        Some(_) => format!("「{}」上还没选 {product} 的会话由谁评审：先在那台机器上运行 {cmd} reviewer，或者不写 --review", l.peer),
    })
}

/// 启动器说不起的原因（LAUNCHED 的 code）：照这一头说（那台机器写的 text 是给手机看的，不认识的 code 才用它）
fn refused_text(code: &str, text: &str) -> String {
    let s = match code {
        "denied" => "那台机器现在不让这台机器远程启动会话（在那台机器上运行 cca remote allow 这台机器的名字 launch on）",
        "no_template" => "那台机器上没有这个模板了（cca remote launch 看现在有哪些）",
        "changed" => "模板在那台机器上改过了：刷新一下再起",
        "no_account" => "选的账号在那台机器的账号表里没有了（cca remote launch 看现在能挑哪些）",
        "need_account" => "那台机器要知道用哪个账号：加上 --account 账号（cca remote launch 看能挑哪些）",
        "no_dir" => "要启动的文件夹在那台机器上没有了",
        "need_dir" => "那台机器要知道在哪个项目里启动：加上 --dir 项目（cca remote projects 看能选哪些）",
        "bad_dir" => "选的文件夹不在那台机器的授权目录里（cca remote projects 看能选哪些）",
        "no_roots" => "那台机器上还没有授权目录：先在那台机器上加一个（cca remote dirs add 文件夹）",
        "bad_args" => "模板的参数在那台机器上用不了（启动前的检查过不了）",
        "other_hub" => "选的账号现在走别的 Team 的服务器：在那个 Team 的配对上起",
        "account_busy" => "选的账号在那台机器上开着的会话已经到上限：先结束几个，或者 --account 换一个账号",
        "busy" => "那台机器上开着的会话太多了：先结束几个",
        "rate" => "起得太勤了：过一会儿再试",
        "spawn" => "会话没起来（在那台机器上运行 cca remote launcher log 看看）",
        "swarm" => {
            "模板圈给队员的账号在那台机器上都没有了，或者只剩选的领队这一个：--account 换一个账号当领队，或者在那台机器上改模板"
        }
        "no_reviewer" => "那台机器上还没选由谁评审，或者选的账号不在了：在那台机器上重新选，或者不写 --review",
        // 问得了的走不到这里（RiskPrompt）：旧版给的授权里写着节点名，有中文、空格的它自己也不收
        "risk_confirm" => "那台机器启动前发现了风险，要确认才能启动，可是它给的选项这里用不了：先把那台机器上的 cca 更新到最新版",
        "bad" => "那台机器看不懂这个请求（两边的 cca 版本差得太多：更新一下）",
        _ if !text.is_empty() => return text.to_string(),
        _ => return format!("那台机器没起（{code}）"),
    };
    s.to_string()
}

/// 那台机器启动前的检查发现了风险、可以照样启动（LAUNCHED 的 `risk`，server/README.md「启动器」；手机上的 `LaunchRiskPrompt`）
#[derive(Clone, Debug, PartialEq, Eq)]
struct RiskPrompt {
    title: String,
    text: String,
    how: String,
    /// 照样启动的几种办法：(要带回去的授权, 说法)，至少一种
    choices: Vec<(String, String)>,
}

impl RiskPrompt {
    /// 字清理过、几种办法和多长同手机上的；授权不能带回去的那一种不要，一种都没有是 None
    fn parse(rk: &Dict) -> Option<RiskPrompt> {
        let word = |d: &Dict, key: &str, max: usize| d.str(key).map(|s| clean(&s, max)).unwrap_or_default();
        let choice = |c: &V| {
            let c = c.as_dict()?;
            let grant = c.str("grant").filter(|g| grant_ok(g))?.to_string();
            Some((grant, word(&c, "label", 64))).filter(|(_, label)| !label.trim().is_empty())
        };
        let choices: Vec<_> = rk.list("choices")?.items().iter().take(6).filter_map(choice).collect();
        let title = Some(word(rk, "title", 80)).filter(|t| !t.trim().is_empty()).unwrap_or_else(|| "启动前发现风险".into());
        (!choices.is_empty()).then(|| RiskPrompt { title, text: word(rk, "text", 300), how: word(rk, "how", 240), choices })
    }

    /// 只留这一次要问的：那台机器把前面同意过的写在每个授权的前面（手机只带回最后选的那一项），这一头自己都带着（have）。
    /// 全是同意过的（它不认）是 None：不再问，不然问个没完
    fn unsaid(mut self, have: &[String]) -> Option<RiskPrompt> {
        for (grant, _) in &mut self.choices {
            *grant = grant.split(',').filter(|g| !have.iter().any(|h| h == g)).collect::<Vec<_>>().join(",");
        }
        self.choices.retain(|(grant, _)| !grant.is_empty());
        (!self.choices.is_empty()).then_some(self)
    }

    /// 给界面 App 的 consent 事件（PROTOCOL 4.2），和 bash 的 `consent_choose` 记的一个样子：`grant` 是平常的同意（没有它的 App 不认、不问）
    fn event(&self) -> Dict {
        let plain = self.choices.iter().find(|(g, _)| g.starts_with("risk_conflict:")).unwrap_or(&self.choices[0]).0.as_str();
        let choices = self.choices.iter().map(|(g, l)| V::Dict(dict! { "grant" => g.as_str(), "label" => l.as_str() })).collect();
        let detail = if self.how.is_empty() { self.text.clone() } else { format!("{}。{}", self.text, self.how) };
        dict! {
            "v" => 1,
            "ev" => "consent",
            "item" => "risk_conflict",
            "scope" => plain.split_once(':').map_or("", |(_, scope)| scope),
            "grant" => plain,
            "title" => self.title.as_str(),
            "question" => "仍然启动吗？",
            "detail" => detail.as_str(),
            "severity" => "warn",
            "default" => "no",
            "refuse" => "不启动",
            "choices" => List::from_vec(choices)
        }
    }

    /// 终端里问（样子照 bash 的 `choose_opt`）：返回选的那一种的授权；回车、读到头、不认识的都是不启动
    fn ask(&self) -> Option<String> {
        crate::err!("{}：{}", self.title, self.text);
        if !self.how.is_empty() {
            crate::err!("  {}", self.how);
        }
        crate::err!("\n  仍然启动吗？");
        for (i, (_, label)) in self.choices.iter().enumerate() {
            crate::err!("    {}. {label}", i + 1);
        }
        let none = self.choices.len() + 1;
        crate::err!("    {none}. 不启动");
        crate::err_raw!("  输入编号（回车是 {none}）：");
        flush_err();
        let at: usize = read_stdin_line().trim().parse().ok()?;
        self.choices.get(at.checked_sub(1)?).map(|(grant, _)| grant.clone())
    }
}

/// LAUNCHED 说不起的：(code, 那台机器写的原因, `risk_confirm` 的问法)
type LaunchErr = (String, String, Option<RiskPrompt>);
/// 认 LAUNCHED 的内容：样子不对是 None
type Read<T> = fn(&[u8]) -> Option<Result<T, LaunchErr>>;
/// 没成：(退出码, 原因)
type No = (i32, String);

/// LAUNCHED 的内容：Ok(那台机器说的那一份)，或者 Err(为什么不行)；样子不对是 None
fn replied(p: &[u8]) -> Option<Result<Dict, LaunchErr>> {
    let d = json::loads(std::str::from_utf8(p).ok()?).ok()?.as_dict()?;
    if d.get("v").and_then(|v| v.as_int()) != Some(1) {
        return None;
    }
    if d.get("ok")?.as_bool()? {
        return Some(Ok(d));
    }
    let code = d.str("code").filter(|c| (1..=32).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_'))?;
    let text = d.str("text").map(|t| clean(&t, 240)).unwrap_or_default();
    let risk = d.dict("risk").filter(|_| &*code == "risk_confirm").and_then(|rk| RiskPrompt::parse(&rk));
    Some(Err((code.to_string(), text, risk)))
}

/// 起会话的回话：新会话的编号
fn launched(p: &[u8]) -> Option<Result<String, LaunchErr>> {
    Some(match replied(p)? {
        Ok(d) => Ok(d.str("sid").filter(|s| peers::hex32(s))?.to_string()),
        Err(no) => Err(no),
    })
}

/// 问能挑哪些项目的回话
fn projects(p: &[u8]) -> Option<Result<FarProjects, LaunchErr>> {
    Some(match replied(p)? {
        Ok(d) => Ok(FarProjects::parse(&d)?),
        Err(no) => Err(no),
    })
}

/// 那台机器上能挑的项目（server/README.md「启动器」；那头是 dirs.rs 的 `Projects`），路径写成 `~/…`（那台机器的主目录）
#[derive(Clone, Debug, PartialEq)]
struct FarProjects {
    /// 授权目录
    roots: Vec<String>,
    /// 能挑的：最近用过的在前（recent 个）
    dirs: Vec<String>,
    recent: usize,
    /// 太多了没列出来的
    more: i64,
    /// 有的授权目录没读到
    part: bool,
}

impl FarProjects {
    /// 不是路径的、有看不见的字符的不要（显示的和说回去的要一样）；没有这两张单子是 None
    fn parse(d: &Dict) -> Option<FarProjects> {
        let is_path = |s: &str| s == "~" || s.starts_with("~/") || s.starts_with('/');
        let ok = |v: &V| Some(v.as_str().filter(|s| is_path(s) && s.len() <= PATH_MAX && clean(s, usize::MAX) == **s)?.to_string());
        let int = |k: &str| d.get(k).and_then(|v| v.as_int()).unwrap_or(0).clamp(0, 99_999);
        let all = d.list("dirs")?.items();
        let kept: Vec<(i64, String)> = (0..).zip(all.iter().take(PROJECTS_MAX)).filter_map(|(i, v)| Some((i, ok(v)?))).collect();
        Some(FarProjects {
            roots: d.list("roots")?.items().iter().take(PROJECTS_MAX).filter_map(ok).collect(),
            recent: kept.iter().filter(|(i, _)| *i < int("recent")).count(),
            dirs: kept.into_iter().map(|(_, d)| d).collect(),
            more: int("more"),
            part: d.get("part").and_then(|v| v.as_bool()) == Some(true),
        })
    }

    /// 照名字找（路径的最后一截、几截；没有一模一样的再不分大小写）。Err：(退出码, 原因)
    fn find(&self, name: &str) -> Result<String, (i32, String)> {
        let ends = |d: &str, n: &str| d == n || d.strip_suffix(n).is_some_and(|h| h.ends_with('/'));
        let mut hits: Vec<&String> = self.dirs.iter().filter(|d| ends(d, name)).collect();
        if hits.is_empty() {
            let low = name.to_lowercase();
            hits = self.dirs.iter().filter(|d| ends(&d.to_lowercase(), &low)).collect();
        }
        match hits.as_slice() {
            [one] => Ok((*one).clone()),
            [] => Err((EXIT_NOT_FOUND, format!("那台机器的授权目录里没有叫「{name}」的项目（cca remote projects 看有哪些）"))),
            some => {
                let all: Vec<&str> = some.iter().map(|d| d.as_str()).collect();
                Err((EXIT_USAGE, format!("有 {} 个项目叫「{name}」，--dir 要写它的路径：{}", some.len(), all.join("、"))))
            }
        }
    }

    /// 名字里带这几个字的（不分大小写）
    fn with(&self, part: &str) -> Vec<&String> {
        let low = part.to_lowercase();
        self.dirs.iter().filter(|d| d.to_lowercase().contains(&low)).collect()
    }

    /// 没列全的时候说一句
    fn notes(&self) {
        if self.more > 0 {
            crate::err!("另外 {} 个没列出来（太多了）：知道路径的话写 --dir 路径", self.more);
        }
        if self.part {
            crate::err!("有的授权目录没读到：那台机器可能在问要不要允许读它（macOS 的文件夹权限），或者读得太慢");
        }
    }

    /// 终端里挑：输入编号，或者名字的一部分（只剩一个就是它，几个的话接着在这几个里挑）。回车、读到头是不启动（None）
    fn ask(&self, machine: &str) -> Option<String> {
        crate::err!("在「{machine}」上的哪个项目里启动{}：", if self.recent > 0 { "（最近用过的在前）" } else { "" });
        let mut shown = self.with("");
        self.notes();
        loop {
            for (i, d) in shown.iter().take(PROJECTS_SHOW).enumerate() {
                crate::err!("  {:>3}. {d}", i + 1);
            }
            if shown.len() > PROJECTS_SHOW {
                crate::err!("  还有 {} 个：输入名字的一部分来找", shown.len() - PROJECTS_SHOW);
            }
            crate::err_raw!("  输入编号，或者名字的一部分（回车不启动）：");
            flush_err();
            let said = read_stdin_line();
            let said = said.trim();
            if said.is_empty() {
                return None;
            }
            let at = said.parse::<usize>().ok().filter(|n| (1..=PROJECTS_SHOW).contains(n));
            if let Some(d) = at.and_then(|n| shown.get(n - 1)) {
                return Some(d.to_string());
            }
            let hits = self.with(said);
            match hits.as_slice() {
                [] => crate::err!("  没有名字里带「{said}」的"),
                [one] => return Some(one.to_string()),
                _ => shown = hits,
            }
        }
    }
}

/// 等启动器回话（LAUNCHED，read 认它的内容；别的帧不理），最多 ANSWER_WAIT 秒。Err：断了、没等到、看不懂（原因）
fn answer<T>(tun: &mut Tunnel, read: Read<T>) -> Result<Result<T, LaunchErr>, &'static str> {
    let end = monotonic() + ANSWER_WAIT;
    let mut dec = Decoder::default();
    loop {
        loop {
            match dec.next() {
                Ok(Some((local::LAUNCHED, p))) => return read(&p).ok_or("那台机器的启动器回的话看不懂"),
                Ok(Some(_)) => {}
                Ok(None) => break,
                Err(()) => return Err("那台机器的启动器回的话看不懂"),
            }
        }
        let left = end - monotonic();
        if left <= 0.0 {
            return Err("等了一阵那台机器的启动器没回话（它不在线，或者网络不通）");
        }
        if tun.flush().is_err() {
            return Err("还没回话连接就断了");
        }
        let mut p = libc::pollfd { fd: tun.fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: p 是有效的一项
        unsafe { libc::poll(&mut p, 1, (left * 1000.0).clamp(1.0, 1000.0) as i32) };
        if p.revents != 0 {
            match tun.recv() {
                Ok(Some(data)) => dec.push(&data),
                _ => return Err("还没回话连接就断了"),
            }
        }
    }
}

/// 进启动器说一句（ask：LAUNCH 的内容）、等它回话
fn talk<T>(l: &FarLauncher, way: &far::Way, ask: &Dict, read: Read<T>) -> R<Result<Result<T, LaunchErr>, No>> {
    let mut tun = match attach::dial(&l.sid, way)? {
        Ok(tun) => tun,
        Err(m) if m.code == EXIT_NOT_FOUND && !m.dialed => {
            let why = format!("「{}」的启动器现在不在（那边刚关掉了远程启动，或者那台机器不在线）", l.peer);
            return Ok(Err((EXIT_NOT_FOUND, why)));
        }
        Err(m) => return Ok(Err((m.code, format!("{}{}", if m.dialed { "没进得了启动器：" } else { "" }, m.why)))),
    };
    tun.send(&local::frame(local::LAUNCH, json::dumps(&V::Dict(ask.clone()), json::Fmt::new().utf8().compact()).as_bytes()));
    let got = answer(&mut tun, read);
    tun.close();
    Ok(got.map_err(|why| (EXIT_RELAY, why.to_string())))
}

/// 进得了那台机器的启动器没有（连着服务器、有回应），和进它要的密钥、服务器
fn way_to(l: &FarLauncher, all: &[Peer]) -> R<Result<far::Way, No>> {
    let no = |why: String| Ok(Err((EXIT_RELAY, why)));
    if !l.online {
        return no(format!("「{}」暂时没连着服务器：过一会儿再试", l.peer));
    }
    if l.busy {
        return no(format!("「{}」没有回应（可能睡着了）：过一会儿再试", l.peer));
    }
    let (Some(peer), Some(secret)) = (all.iter().find(|p| p.pid == l.pid), peers::secret(&l.pid)) else {
        return no(format!("和「{}」配对的密钥读不到了：两边重新配对（cca remote pair / cca remote join）", l.peer));
    };
    match relay::server_of(peer.hub)? {
        Ok(srv) => Ok(Ok(far::Way { srv, peer: peer.clone(), secret, member: None })),
        Err(why) => no(why),
    }
}

/// 问那台机器能挑哪些项目。离上一次进启动器还不到 JOIN_GAP 秒的（`rate`）等够了再问一次
fn projects_on(l: &FarLauncher, way: &far::Way) -> R<Result<FarProjects, No>> {
    let mut waited = false;
    loop {
        return Ok(match talk(l, way, &dict! { "v" => 1, "dirs" => true }, projects)? {
            Ok(Ok(p)) => Ok(p),
            Ok(Err((code, ..))) if code == "rate" && !waited => {
                waited = true;
                sleep(JOIN_GAP + 0.2);
                continue;
            }
            Ok(Err((code, text, _))) => {
                Err((EXIT_REFUSED, format!("没问到「{}」上有哪些项目：{}", l.peer, refused_text(&code, &text))))
            }
            Err(no) => Err(no),
        });
    }
}

/// 让这台机器远程启动的那几台的启动器；who：只要这一台（配对的名字、编号的前几位）
fn launchers_on<'a>(seen: &'a far::Seen, all: &[Peer], who: Option<&str>) -> Result<Vec<&'a FarLauncher>, No> {
    let Some(who) = who else { return Ok(seen.launchers.iter().collect()) };
    let peer = peers::find(all, who).map_err(|why| (EXIT_NOT_FOUND, why))?;
    let mine: Vec<&FarLauncher> = seen.launchers.iter().filter(|l| l.pid == peer.pid).collect();
    if !mine.is_empty() {
        return Ok(mine);
    }
    if seen.asked.contains(&peer.pid) {
        let why = format!(
            "「{}」现在没让这台机器远程启动会话（那台机器上要运行 cca remote allow 这台机器的名字 launch on，它的启动器也要在运行）",
            peer.name
        );
        return Err((EXIT_NOT_FOUND, why));
    }
    Err((EXIT_RELAY, format!("没问到「{}」上有哪些模板", peer.name)))
}

/// 一台配对过的机器都没有时怎么说
const NO_PEERS: &str = "还没有配对过的机器：在要远程启动会话的那台上运行 cca remote pair，在这台上运行 cca remote join";

/// 各台机器上的启动器（没问到的说一句）
fn ask_all(all: &[Peer]) -> R<far::Seen> {
    let seen = far::fetch_all(all, false, 8)?;
    for (_, why, asked) in &seen.errors {
        crate::err!("别的机器上的模板{}：{why}", if asked.is_some() { "没查到" } else { "没查" });
    }
    Ok(seen)
}

/// `remote-projects [机器] [--json]`：那台机器的授权目录里能挑哪些项目，一行一个。只有一台让这台机器远程启动时不用写机器。
/// --json 是给界面 App 的（PROTOCOL 9.5）
pub fn cmd_remote_projects(args: &[String]) -> R<()> {
    let (mut who, mut as_json) = (None, false);
    for a in args {
        match a.as_str() {
            "--json" if !as_json => as_json = true,
            s if !s.starts_with("--") && who.is_none() => who = Some(s),
            _ => return fail(EXIT_USAGE, "用法：cca remote projects [机器] [--json]"),
        }
    }
    let all = peers::load();
    if all.is_empty() {
        return fail(EXIT_NOT_FOUND, NO_PEERS);
    }
    let seen = ask_all(&all)?;
    let l = match launchers_on(&seen, &all, who).as_deref() {
        Ok([one]) => *one,
        Ok([]) => return fail(EXIT_NOT_FOUND, "配对过的机器现在都没让这台机器远程启动会话"),
        Ok(some) => {
            let names: Vec<&str> = some.iter().map(|l| l.peer.as_str()).collect();
            return fail(EXIT_USAGE, &format!("说一下是哪台机器：cca remote projects 机器（{}）", names.join("、")));
        }
        Err((code, why)) => return fail(*code, why),
    };
    let got = match way_to(l, &all)? {
        Ok(way) => projects_on(l, &way)?,
        Err(no) => Err(no),
    };
    let p = match got {
        Ok(p) => p,
        Err((code, why)) => return fail(code, &why),
    };
    if as_json {
        let list = |v: &[String]| V::from(v.iter().map(|d| V::from(d.as_str())).collect::<Vec<V>>());
        let doc = dict! {
            "version" => 1, "kind" => "remote_projects", "peer" => l.pid.as_str(), "machine" => l.peer.as_str(),
            "roots" => list(&p.roots), "dirs" => list(&p.dirs), "recent" => p.recent, "more" => p.more, "partial" => p.part
        };
        crate::out!("{}", json::dumps(&V::Dict(doc), json::LINE));
        return Ok(());
    }
    for d in &p.dirs {
        crate::out!("{d}");
    }
    p.notes();
    Ok(())
}

/// 起来的会话等它在服务器上登记好（连着服务器）；FRESH_FOR 秒还没有是 None
fn fresh(srv: &Server, peer: &Peer, sid: &str) -> Option<Far> {
    let end = monotonic() + FRESH_FOR;
    loop {
        if let Ok(Ok(mut l)) = far::fetch(srv, std::slice::from_ref(peer), false, 8) {
            far::rename_here(peer.hub, &mut l.sessions, &mut []);
            if let Some(f) = l.sessions.into_iter().find(|f| f.sid == sid && f.online) {
                return Some(f);
            }
        }
        if monotonic() + FRESH_GAP >= end {
            return None;
        }
        sleep(FRESH_GAP);
    }
}

/// `remote-launch …`（见开头）
pub fn cmd_remote_launch(args: &[String]) -> R<()> {
    let mut pos: Vec<&str> = Vec::new();
    let (mut line, mut size, mut digest, mut as_json) = (None::<String>, None::<Size>, None::<String>, false);
    let (mut account, mut dir) = (None::<String>, None::<String>);
    let mut review = false;
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--json" if !as_json => as_json = true,
            "--review" => review = true,
            "--line" | "--size" | "--digest" | "--account" | "--dir" => {
                let Some(v) = it.next() else { return usage() };
                match a.as_str() {
                    "--line" if line.is_none() => line = Some(v.clone()),
                    "--account" if account.is_none() && !v.trim().is_empty() => account = Some(v.clone()),
                    "--dir" if dir.is_none() && !v.trim_matches('/').trim().is_empty() => dir = Some(v.clone()),
                    "--size" if size.is_none() => match parse_size(v) {
                        Some(s) => size = Some(s),
                        None => return usage(),
                    },
                    "--digest" if digest.is_none() && peers::lower_hex(v, 16) => digest = Some(v.clone()),
                    _ => return usage(),
                }
            }
            "--" => {
                pos.extend(it.by_ref().map(String::as_str));
                break;
            }
            s if s.starts_with("--") => return usage(),
            s => pos.push(s),
        }
    }
    let told = as_json || review || [&line, &digest, &account, &dir].iter().any(|x| x.is_some()) || size.is_some();
    if pos.len() > 2 || (pos.is_empty() && told) {
        return usage();
    }
    let all = peers::load();
    if all.is_empty() {
        if pos.is_empty() {
            crate::err!("{NO_PEERS}");
            return Ok(());
        }
        return fail(EXIT_NOT_FOUND, NO_PEERS);
    }
    let seen = ask_all(&all)?;

    // 不写模板：列出能用的
    if pos.is_empty() {
        if seen.launchers.iter().all(|l| l.templates.is_empty()) {
            crate::err!("配对过的机器上现在都没有能用的模板（那台机器上要先 cca remote template add，再 cca remote allow 这台机器的名字 launch on）");
            return Ok(());
        }
        let (mut pick, mut place) = (false, false);
        for l in &seen.launchers {
            for t in &l.templates {
                crate::out!("{}", row(l, t));
                pick = pick || choices(l, t).is_some_and(|c| c.len() > 1);
                place = place || t.pick;
            }
            if !l.online {
                crate::err!("「{}」暂时没连着服务器：它上面的模板现在起不了", l.peer);
            } else if l.busy {
                crate::err!("「{}」没有回应（可能睡着了）：它上面的模板现在起不了", l.peer);
            }
            if l.more > 0 {
                crate::err!("「{}」上还有 {} 个模板没列出来（说明里放不下）", l.peer, l.more);
            }
        }
        if place {
            crate::err!("「启动时选项目」的在终端里会问，也能写 --dir 项目（cca remote projects [机器] 看能选哪些）");
        }
        if pick {
            crate::err!("起的时候用 --account 挑账号（能挑的只有一个时不用写）：cca remote launch [机器] 模板 --account 账号");
        }
        return Ok(());
    }

    // 哪台机器上的哪个模板
    let (who, wanted) = match pos.as_slice() {
        [t] => (None, *t),
        [m, t] => (Some(*m), *t),
        _ => return usage(),
    };
    let launchers = match launchers_on(&seen, &all, who) {
        Ok(v) => v,
        Err((code, why)) => return fail(code, &why),
    };
    let low = wanted.to_ascii_lowercase();
    let hits: Vec<(&FarLauncher, &FarTemplate)> = launchers
        .iter()
        .flat_map(|l| l.templates.iter().map(move |t| (*l, t)))
        .filter(|(_, t)| t.name == wanted || t.id == low)
        .collect();
    let (l, t) = match hits.as_slice() {
        [one] => *one,
        [] => return fail(EXIT_NOT_FOUND, &format!("没有叫「{wanted}」的模板（cca remote launch 看有哪些）")),
        _ => {
            crate::err!("有 {} 个模板对得上：说一下是哪台机器上的（cca remote launch 机器 模板）", hits.len());
            for (l, t) in &hits {
                crate::err!("  {}", row(l, t));
            }
            return fail(EXIT_USAGE, "对上了好几个模板");
        }
    };
    // 终端里的：起之前先看是不是在终端里（不然起了接不进去）
    if !as_json && (!pty::isatty(0) || !pty::isatty(1)) {
        return fail(EXIT_NO_TTY, "cca remote launch 要在终端里运行（起好以后接进去）");
    }
    if let Some(s) = &line {
        if !line_ok(s) {
            return fail(EXIT_USAGE, &format!("开场白不能是空白、不能超过 {LINE_MAX} 个字、不能有控制字符（换行也不行）"));
        }
        if !t.line {
            return fail(EXIT_USAGE, &format!("「{}」不能带开场白（参数里已经有一句话了，或者这个工具不认）", t.name));
        }
    }
    let acct = match pick_for(l, t, account.as_deref()) {
        Ok(a) => a,
        Err((code, why)) => return fail(code, &why),
    };
    if review {
        if let Err(why) = review_ok(l, t) {
            return fail(EXIT_USAGE, &why);
        }
    }
    match (t.pick, &dir) {
        (false, Some(_)) => {
            return fail(EXIT_USAGE, &format!("模板「{}」写好了在哪个文件夹启动（{}），不能 --dir", t.name, t.dir));
        }
        (true, None) if as_json => {
            let why = format!("模板「{}」启动时要选项目：加上 --dir 项目（cca remote projects 看能选哪些）", t.name);
            return fail(EXIT_USAGE, &why);
        }
        _ => {}
    }
    let size = clamp(size.or_else(|| if as_json { None } else { pty::get_size(0) }).unwrap_or(DEFAULT_SIZE));
    let way = match way_to(l, &all)? {
        Ok(w) => w,
        Err((code, why)) => return fail(code, &why),
    };

    // 在哪个项目里启动：写了路径的原样交给那台机器核对（这台机器的 shell 把 ~ 换成了自己的主目录：换回来），写了名字的照它列的找，没写的问
    let mut asked = f64::NEG_INFINITY;
    let place = match dir.as_deref() {
        _ if !t.pick => None,
        Some(d) if d.starts_with('~') || d.starts_with('/') => Some(home_tilde(&path::normpath(d))),
        name => {
            let p = match projects_on(l, &way)? {
                Ok(p) => p,
                Err((code, why)) => return fail(code, &why),
            };
            asked = monotonic();
            let picked = match name {
                Some(n) => p.find(&path::normpath(n)),
                None => p.ask(&l.peer).ok_or((EXIT_DECLINED, String::new())),
            };
            match picked {
                Ok(d) => Some(d),
                Err((EXIT_DECLINED, _)) => {
                    crate::err!("没有启动");
                    return exit(EXIT_DECLINED);
                }
                Err((code, why)) => return fail(code, &why),
            }
        }
    };

    // 进启动器、说要起哪个、等回话
    crate::err!(
        "正在「{}」上用模板「{}」{}新建会话…",
        l.peer,
        t.name,
        place.as_ref().map(|d| format!("在 {d} 里")).unwrap_or_default()
    );
    let ask = dict! {
        "v" => 1, "t" => t.id.as_str(), "h" => digest.as_deref().unwrap_or(&t.digest),
        "c" => i64::from(size.cols), "r" => i64::from(size.rows)
    };
    if let Some(s) = &line {
        ask.set("l", s.as_str());
    }
    if let Some(a) = acct {
        ask.set("a", a.id.as_str());
    }
    if let Some(d) = &place {
        ask.set("d", d.as_str());
    }
    if review {
        ask.set("rv", true);
    }
    // 同意过的风险（App 问好了带着 CCA_GRANT 重跑的，终端里当场答的）
    let mut grants: Vec<String> = getenv("CCA_GRANT")
        .map(|s| s.split(',').filter(|g| g.starts_with("risk_conflict")).map(str::to_string).collect())
        .unwrap_or_default();
    let mut waited = false;
    // 启动器隔 JOIN_GAP 秒才接同一台设备一次：刚问过有哪些项目的等够了再去
    let soon = asked + JOIN_GAP + 0.2 - monotonic();
    if soon > 0.0 {
        sleep(soon);
    }
    let sid = loop {
        if !grants.is_empty() {
            ask.set("g", grants.join(",").as_str());
        }
        let (code, text, risk) = match talk(l, &way, &ask, launched)? {
            Ok(Ok(sid)) => break sid,
            Ok(Err(no)) => no,
            Err((code, why)) => return fail(code, &why),
        };
        // 刚答完就再来的、App 刚问过有哪些项目的（另一条命令）：也等够了再说一次，不算起得太勤
        if code == "rate" && (!grants.is_empty() || place.is_some()) && !waited {
            waited = true;
            sleep(JOIN_GAP + 0.2);
            continue;
        }
        let Some(rk) = risk.and_then(|rk| rk.unsaid(&grants)) else {
            return fail(EXIT_REFUSED, &format!("没起成：{}", refused_text(&code, &text)));
        };
        if as_json {
            crate::cmd::event(&rk.event());
            return fail(EXIT_CONSENT, &format!("没有启动，要你先确认：{}", rk.text));
        }
        let Some(grant) = rk.ask() else {
            crate::err!("没有启动");
            return exit(EXIT_DECLINED);
        };
        grants.push(grant);
        waited = false;
    };

    // 起来了：等它在服务器上登记好
    if !as_json {
        crate::err!("起好了会话 {}，等它在服务器上登记好…", local::short(&sid));
    }
    let found = fresh(&way.srv, &way.peer, &sid);
    if as_json {
        let session = found.as_ref().map_or(V::None, |f| V::Dict(far_entry(f, &all)));
        let doc = dict! { "version" => 1, "kind" => "remote_launch", "id" => sid.as_str(), "session" => session };
        crate::out!("{}", json::dumps(&V::Dict(doc), json::LINE));
        return Ok(());
    }
    let Some(f) = found else {
        let short = local::short(&sid);
        let why = format!(
            "会话 {short} 起来了，但 {FRESH_FOR:.0} 秒里服务器上一直没有它（过一会儿 cca remote list 看看，再 cca remote attach {short}）"
        );
        return fail(EXIT_RELAY, &why);
    };
    attach::attach_launched(f)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn answers_from_the_launcher() {
        let sid = "0123456789abcdef0123456789abcdef";
        assert_eq!(launched(format!(r#"{{"v":1,"ok":true,"sid":"{sid}"}}"#).as_bytes()), Some(Ok(sid.to_string())));
        assert_eq!(
            launched(r#"{"v":1,"ok":false,"code":"changed","text":"改过了\u001b[2J"}"#.as_bytes()),
            Some(Err(("changed".to_string(), "改过了[2J".to_string(), None))),
            "那台机器写的字去掉控制字符"
        );
        for bad in [
            r#"{"v":2,"ok":true,"sid":"0123456789abcdef0123456789abcdef"}"#,
            r#"{"v":1,"ok":true,"sid":"0123456789ABCDEF0123456789ABCDEF"}"#,
            r#"{"v":1,"ok":true}"#,
            r#"{"v":1,"ok":false,"code":"Changed"}"#,
            r#"{"v":1,"ok":false,"code":""}"#,
            r#"{"v":1,"ok":"yes","sid":"0123456789abcdef0123456789abcdef"}"#,
            r#"{"ok":true,"sid":"0123456789abcdef0123456789abcdef"}"#,
            "[]",
            "not json",
        ] {
            assert_eq!(launched(bad.as_bytes()), None, "{bad}");
        }
        // 认识的 code 照这一头说；不认识的用那台机器写的，什么都没写的说 code
        assert!(refused_text("changed", "模板在那台机器上改过了：刷新一下再选").contains("刷新一下再起"));
        assert_eq!(refused_text("new_code", "那边说的"), "那边说的");
        assert_eq!(refused_text("new_code", ""), "那台机器没起（new_code）");
        for code in [
            "denied",
            "no_template",
            "changed",
            "no_account",
            "need_account",
            "no_dir",
            "need_dir",
            "bad_dir",
            "no_roots",
            "bad_args",
            "other_hub",
            "account_busy",
            "busy",
            "rate",
            "spawn",
            "swarm",
            "no_reviewer",
        ] {
            assert_ne!(refused_text(code, ""), refused_text("bad", ""), "{code}");
        }
    }

    /// 那台机器说有哪些项目：不是路径的、有看不见的字符的不要，前面几个最近用过的跟着少；照名字找
    #[test]
    fn projects_on_the_other_side() {
        let said = |body: &str| projects(format!(r#"{{"v":1,"ok":true,{body}}}"#).as_bytes());
        let p = said(
            r#""roots":["~/Projects","~/work",7],"dirs":["~/Projects/cca","rel","~/a\nb","~/work/Web","~/Projects","~/Projects/web/api","~/work"],"recent":4,"more":3,"part":true"#,
        );
        let p = p.expect("看得懂").expect("问到了");
        assert_eq!(p.roots, ["~/Projects", "~/work"]);
        assert_eq!(p.dirs, ["~/Projects/cca", "~/work/Web", "~/Projects", "~/Projects/web/api", "~/work"]);
        assert_eq!((p.recent, p.more, p.part), (2, 3, true));
        let code = |r: Result<String, No>| r.map_err(|(c, _)| c);
        assert_eq!(code(p.find("cca")), Ok("~/Projects/cca".to_string()));
        assert_eq!(code(p.find("web")), Ok("~/work/Web".to_string()), "没有一模一样的：不分大小写");
        assert_eq!(code(p.find("web/api")), Ok("~/Projects/web/api".to_string()), "写最后几截");
        assert_eq!(code(p.find("pi")), Err(EXIT_NOT_FOUND), "要整个一截");
        let twice = FarProjects { dirs: vec!["~/a/x".into(), "~/b/x".into()], ..p.clone() };
        assert_eq!(code(twice.find("x")), Err(EXIT_USAGE));
        assert!(twice.find("x").unwrap_err().1.contains("~/a/x、~/b/x"));
        assert_eq!(p.with("WEB").len(), 2);
        // 起会话的回话不是这一种；没有那两张单子的看不懂
        assert_eq!(said(r#""sid":"0123456789abcdef0123456789abcdef""#), None);
        assert_eq!(projects(br#"{"v":1,"ok":false,"code":"no_roots"}"#), Some(Err(("no_roots".into(), String::new(), None))));
    }

    /// 那台机器发现了可以照样启动的风险：照它写的问（清理过），给 App 的事件和 bash 的 consent_choose 记的一个样子，只问还没同意过的
    #[test]
    fn a_risk_that_may_be_waved_through() {
        let said = |code: &str, choices: &str| {
            let risk =
                format!(r#""title":"刚换过\t账号","text":"「主力」刚用过这个项目","how":"建议隔 5 分钟","choices":[{choices}]"#);
            let j =
                format!(r#"{{"v":1,"ok":false,"code":"{code}","text":"要确认","risk":{{"scope":"b2","default":"once",{risk}}}}}"#);
            launched(j.as_bytes()).expect("看得懂").expect_err("没起").2
        };
        // 第二样：第一样同意过的写在每个授权的前面
        let ways = r#"{"grant":"risk_conflict:a1,risk_conflict.mute:b2","label":"以后不再问"},{"grant":"risk_conflict:a1,risk_conflict:b2","label":"这次照样启动"}"#;
        let first = "risk_conflict:a1".to_string();
        let ask = said("risk_confirm", ways).expect("问得了");
        let event = ask.clone().unsaid(std::slice::from_ref(&first)).expect("有新的").event();
        assert_eq!(
            json::dumps(&V::Dict(event), json::Fmt::new().utf8().compact()),
            concat!(
                r#"{"v":1,"ev":"consent","item":"risk_conflict","scope":"b2","grant":"risk_conflict:b2","title":"刚换过账号","question":"仍然启动吗？","#,
                r#""detail":"「主力」刚用过这个项目。建议隔 5 分钟","severity":"warn","default":"no","refuse":"不启动","choices":["#,
                r#"{"grant":"risk_conflict.mute:b2","label":"以后不再问"},{"grant":"risk_conflict:b2","label":"这次照样启动"}]}"#
            )
        );
        // 都同意过了它还问：不再问下去
        assert_eq!(ask.unsaid(&[first, "risk_conflict:b2".into(), "risk_conflict.mute:b2".into()]), None);
        // 带不回去的授权（旧版的写着节点名）、没有说法的不要，一种都不剩就问不了：说更新那台机器；不是 risk_confirm 的不问
        for bad in [
            r#"{"grant":"risk_conflict:exit:alice:美国 01","label":"照样启动"}"#,
            r#"{"grant":"router_reload:OpenClash","label":"照样启动"}"#,
            r#"{"grant":"risk_conflict:b2","label":" "}"#,
            r#"{"value":"once","label":"照样启动"}"#,
            "",
        ] {
            assert_eq!(said("risk_confirm", bad), None, "{bad}");
        }
        assert_eq!(said("changed", ways), None);
        assert!(refused_text("risk_confirm", "要确认").contains("更新到最新版"));
    }

    #[test]
    fn which_account_to_ask_for() {
        let acct = |id: &str, tool: &str, name: &str, host: &str| FarAccount {
            id: id.into(),
            tool: tool.into(),
            name: name.into(),
            host_name: host.into(),
            aid: String::new(),
        };
        let tpl = |tool: &str| FarTemplate {
            id: "0a1b2c3d".into(),
            digest: "0011223344556677".into(),
            name: "修 bug".into(),
            tool: tool.into(),
            account: "启动时选账号".into(),
            host_account: "启动时选账号".into(),
            aid: String::new(),
            dir: "~/work".into(),
            pick: false,
            args: String::new(),
            line: true,
            model: String::new(),
            effort: String::new(),
            fast: None,
            swarm: None,
        };
        let launcher = |accounts: Option<Vec<FarAccount>>| FarLauncher {
            sid: "0123456789abcdef0123456789abcdef".into(),
            pid: "ab".repeat(16),
            peer: "Mac mini".into(),
            online: true,
            busy: false,
            more: 0,
            templates: Vec::new(),
            accounts,
            reviews: None,
        };
        let l = launcher(Some(vec![
            acct("1111111111111111", "claude", "工作", "主力"),
            acct("2222222222222222", "claude", "Alice", "alice"),
            acct("3333333333333333", "codex", "工作", "工作"),
        ]));
        let id = |r: Result<Option<&FarAccount>, (i32, String)>| r.map(|a| a.map(|a| a.id.clone())).map_err(|(c, _)| c);
        let (claude, codex) = (tpl("claude"), tpl("codex"));
        assert_eq!(id(pick_for(&l, &claude, Some("工作"))), Ok(Some("1111111111111111".into())), "这台机器上的别名");
        assert_eq!(id(pick_for(&l, &claude, Some("主力"))), Ok(Some("1111111111111111".into())), "那台机器说的名字");
        assert_eq!(id(pick_for(&l, &claude, Some("ALICE"))), Ok(Some("2222222222222222".into())), "不分大小写（对不上原样的时候）");
        assert_eq!(id(pick_for(&l, &claude, Some("2222222222222222"))), Ok(Some("2222222222222222".into())), "编号");
        assert_eq!(id(pick_for(&l, &claude, Some("3333333333333333"))), Err(EXIT_NOT_FOUND), "别的工具的账号");
        assert_eq!(id(pick_for(&l, &claude, None)), Err(EXIT_USAGE), "能挑的不止一个：要写");
        assert_eq!(id(pick_for(&l, &codex, None)), Ok(Some("3333333333333333".into())), "只有一个：不用写");
        assert_eq!(id(pick_for(&l, &tpl("agy"), None)), Err(EXIT_NOT_FOUND));
        let same =
            launcher(Some(vec![acct("1111111111111111", "claude", "工作", "x"), acct("2222222222222222", "claude", "工作", "y")]));
        assert_eq!(id(pick_for(&same, &claude, Some("工作"))), Err(EXIT_USAGE), "重名：要写编号");
        // 那台机器上的 cca 是旧版：模板用它自己的账号，不能 --account
        let old = launcher(None);
        assert_eq!(id(pick_for(&old, &claude, None)), Ok(None));
        assert_eq!(id(pick_for(&old, &claude, Some("工作"))), Err(EXIT_USAGE));
        assert_eq!(row(&l, &claude), "Mac mini  0a1b2c3d  修 bug  claude  工作、Alice  ~/work");
        assert_eq!(row(&old, &claude), "Mac mini  0a1b2c3d  修 bug  claude  启动时选账号  ~/work");
        // --review：那台机器上选好了由谁评审的工具才行
        let picked = FarLauncher { reviews: Some(vec![("claude".into(), "codex".into())]), ..l.clone() };
        assert_eq!((picked.reviewer("claude"), picked.reviewer("codex")), (Some("codex"), None));
        assert_eq!(review_ok(&picked, &claude), Ok(()));
        let why = review_ok(&picked, &codex).unwrap_err();
        assert!(why.contains("还没选 Codex 的会话由谁评审") && why.contains("cca codex reviewer"), "{why}");
        assert!(review_ok(&old, &claude).unwrap_err().contains("旧版"));
    }

    #[test]
    fn sizes_and_lines() {
        assert_eq!(parse_size("120x36"), Some(Size { cols: 120, rows: 36 }));
        for bad in ["120", "x36", "120x", "a x b", "-1x5", "120X36"] {
            assert_eq!(parse_size(bad), None, "{bad}");
        }
        assert_eq!(clamp(Size { cols: 5, rows: 1000 }), Size { cols: 20, rows: 300 });
        assert_eq!(clamp(Size { cols: 900, rows: 2 }), Size { cols: 500, rows: 5 });
        assert!(line_ok("看看 README") && line_ok(&"字".repeat(LINE_MAX)));
        assert!(!line_ok(&"字".repeat(LINE_MAX + 1)) && !line_ok("  ") && !line_ok("a\nb") && !line_ok("a\tb") && !line_ok(""));
    }
}
