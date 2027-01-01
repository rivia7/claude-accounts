//! 别的机器上的会话：宿主那头把每个会话的说明封给各个配对（`dir_doc`，服务器存着转交、看不到里面），这一头问服务器
//! 要来、用配对的密钥打开（`fetch`）。说明是对方写的：显示之前去掉控制字符。
//!
//! 那台机器允许这台机器远程启动时（launch.rs），它的启动器也在里面：在服务器上登记成一个“会话”，说明用另一把密钥封
//! （`crypto::launch_open`，server/README.md「启动器」），打开了是一份模板的清单（`FarLauncher`）。
//!
//! 共享给这台机器的会话（share.rs：不是配对过的机器，只有这一个会话）也从这里来：Team 里的设备共享的，问服务器时一起要（`shares`）；打开了链接的，
//! 去链接里写着的那台服务器问。它们带着 `Loan`：改名、结束会话、评审的按钮、局域网直连都没有，经链接的只能看。

use super::local::{alias_text, topic_text, Meta, Review, SwarmTag, Turn};
use super::peers::{self, Incoming, Peer};
use super::relay::{self, Fault, Server};
use super::{crypto, member, share};
use crate::cmd::hub::{HubKind, TeamTag};
use crate::cmd::presence::presence_aid;
use crate::cmd::settings::home_tilde;
use crate::core::model::parse_key;
use crate::core::tool::tools;
use crate::dict;
use crate::py::fs::load_quiet;
use crate::py::obj::{Dict, List, V};
use crate::py::time::{strftime_local, time};
use crate::py::R;
use std::collections::{HashMap, HashSet};
use std::net::SocketAddrV4;

/// 别的机器上的一个会话
#[derive(Clone, Debug)]
pub struct Far {
    pub sid: String,
    /// 是哪个配对的那台机器上的
    pub pid: String,
    /// 那台机器的名字（配对时记下的）
    pub peer: String,
    pub tool: String,
    /// 账号的名字：这台机器上也有这个账号（`aid` 对得上）时是这台机器上的别名，否则是那台机器说的
    pub name: String,
    /// 那台机器说的名字（它那里的别名）
    pub host_name: String,
    /// 那台机器给的账号摘要（`presence_aid`，用这个配对的 Team 的盐算的；旧版的 cca 不给：空的）
    pub aid: String,
    pub cwd: String,
    pub since: f64,
    pub viewers: i64,
    /// 那台机器现在连着服务器
    pub online: bool,
    /// 连着服务器、宿主却有一阵没说话了（服务器给的 `busy`：被挂起了、机器睡着了），这会儿接不上；旧的服务器不给，当它有回应
    pub busy: bool,
    /// 那边只让看
    pub view_only: bool,
    /// 会话的内容简介（会话的标题，`local::topic_text` 清理过的；旧版的 cca、还不知道的是空的）
    pub topic: String,
    /// 用户给会话起的别名（`local::alias_text` 清理过的；没起、旧版的 cca 是空的）
    pub alias: String,
    /// 这台机器改得了它的别名（那边的宿主认 `RENAME`、这台机器能操作）
    pub rename: bool,
    /// 这台机器贴得了图片进去（那边的宿主收 `IMAGE`、里面的程序收图片、这台机器能操作）
    pub image: bool,
    /// 这台机器结束得了它（`cca remote end`）：说明里的 `end`，那边的转接进程替能操作的配对转 `END`（旧版的 cca 只给远程启动的会话说）
    pub end: bool,
    /// 那台机器在局域网里给这个会话开着的地址（说明里的 `lan`，lan.rs：在同一个局域网里时先直接连）；关着、旧版的 cca 是空的
    pub lan: Vec<SocketAddrV4>,
    /// 在哪一次多账号协作里、是领队还是哪个队员（说明里的 `swarm`）；不在协作里、旧版的 cca 是 None
    pub swarm: Option<SwarmTag>,
    /// 协作的队员这一轮怎么样了（说明里的 `turn`：状态、什么时候、额度用完了没有、退出码）
    pub turn: Option<Turn>,
    /// 并行评审等着定交不交的意见（说明里的 `review`：只给能操作的配对；旧版的 cca、Claude Code 的会话没有）
    pub review: Option<Review>,
    /// 共享给这台机器的（share.rs）；是配对过的机器上的是 None
    pub loan: Option<Loan>,
}

/// 会话是共享给这台机器的：谁给的、什么时候到期
#[derive(Clone, Debug, PartialEq)]
pub struct Loan {
    /// Team 里的设备共享的：接进去时要的那几样；打开链接来的是 None
    pub from: Option<Lender>,
    /// 什么时候到期；到会话结束为止的是 None
    pub until: Option<f64>,
}

/// 共享会话的那台 Team 里的设备（服务器说的）：在哪个 Team、它的指纹和公钥、算密钥用的随机数
#[derive(Clone, Debug, PartialEq)]
pub struct Lender {
    pub hub: HubKind,
    pub fp: String,
    pub key: String,
    seed: String,
}

impl Lender {
    /// 共享的密钥（两头各自算：member.rs）；编号对不上（盐、公钥、随机数哪样不对）是 None
    fn secret(&self, srv: &Server, pid: &str) -> Option<Vec<u8>> {
        let p = member::share_secret(&srv.cfg().str("salt")?, &self.seed, &self.fp, &srv.fp)?;
        (crypto::pid_of(&p) == pid && member::key_is(&self.key, &self.fp)).then(|| p.to_vec())
    }
}

/// 怎么到别的机器上的一个会话：经哪台服务器、对方是谁、密钥
pub struct Way {
    pub srv: Server,
    pub peer: Peer,
    pub secret: Vec<u8>,
    /// Team 里的设备共享的：对方那台设备的公钥，握手前先互相证明（member.rs）
    pub member: Option<String>,
}

impl Far {
    /// 怎么到这个会话（all：配对表）。Err：现在到不了的原因
    pub fn way(&self, all: &[Peer]) -> R<Result<Way, String>> {
        let lost = |what: &str| Ok(Err(format!("「{}」共享的这个会话{what}", self.peer)));
        match &self.loan {
            None => {
                let Some(peer) = all.iter().find(|p| p.pid == self.pid) else {
                    return Ok(Err(format!("这台机器上已经没有和「{}」的配对了", self.peer)));
                };
                let srv = match relay::server_of(peer.hub)? {
                    Ok(srv) => srv,
                    Err(why) => return Ok(Err(format!("和「{}」的配对记在的那台服务器现在用不了：{why}", self.peer))),
                };
                let Some(secret) = peers::secret(&self.pid) else {
                    let again = "两边重新配对（cca remote pair / cca remote join）";
                    return Ok(Err(format!("和「{}」配对的密钥读不到了：{again}", self.peer)));
                };
                Ok(Ok(Way { srv, peer: peer.clone(), secret, member: None }))
            }
            Some(Loan { from: Some(l), .. }) => {
                let srv = match relay::server_of(l.hub)? {
                    Ok(srv) => srv,
                    Err(why) => return Ok(Err(why)),
                };
                let Some(secret) = l.secret(&srv, &self.pid) else {
                    return lost("接不进去：密钥对不上（让对方重新共享一次）");
                };
                let peer = share::end(&self.pid, &l.fp, &self.peer, Incoming::None, l.hub);
                Ok(Ok(Way { srv, peer, secret, member: Some(l.key.clone()) }))
            }
            Some(Loan { from: None, .. }) => {
                let Some(t) = share::taken(&self.pid) else { return lost("已经去掉了") };
                let srv = match t.server()? {
                    Ok(srv) => srv,
                    Err(why) => return Ok(Err(why)),
                };
                let Some(secret) = peers::secret(&t.id) else { return lost("的密钥读不到了：让对方再给一个链接") };
                Ok(Ok(Way { srv, peer: t.peer(), secret, member: None }))
            }
        }
    }
}

/// 别的机器上的启动器（远程启动：那台机器允许这台机器用它的模板新建会话，start.rs）
#[derive(Clone, Debug)]
pub struct FarLauncher {
    /// 它在服务器上登记成的那个会话的编号：进启动器要的是它的票据
    pub sid: String,
    /// 是哪个配对的那台机器上的
    pub pid: String,
    /// 那台机器的名字（配对时记下的）
    pub peer: String,
    /// 启动器这会儿连着服务器
    pub online: bool,
    /// 连着服务器、却有一阵没说话了（同 `Far::busy`）：这会儿起不了会话
    pub busy: bool,
    /// 说明里放不下的模板还有几个
    pub more: i64,
    pub templates: Vec<FarTemplate>,
    /// 起会话时能挑的账号（3.7.10 起：模板不带账号）；那台机器上的 cca 是旧版、说明里没有这一项时是 None（模板用它自己的账号）
    pub accounts: Option<Vec<FarAccount>>,
    /// 起会话时能打开并行评审的工具，和评审的是哪种工具（4.1.28 起）；那台机器上的 cca 是旧版、说明里没有这一项时是 None（打不开）
    pub reviews: Option<Vec<(String, String)>>,
}

impl FarLauncher {
    /// 起这种工具的会话时打开并行评审的话由哪种工具评审；那台机器上还没选、cca 是旧版是 None
    pub fn reviewer(&self, tool: &str) -> Option<&str> {
        self.reviews.as_ref()?.iter().find(|(t, _)| t == tool).map(|(_, by)| by.as_str())
    }
}

/// 启动器的说明里起会话时能挑的一个账号（清理过：和 iOS 的 Launch.swift 的 `launchOpen` 一样）
#[derive(Clone, Debug, PartialEq)]
pub struct FarAccount {
    /// 编号（16 个小写的十六进制字符）：按这个配对算的，起会话时说用它（LAUNCH 的 `a`）
    pub id: String,
    /// claude、codex、agy
    pub tool: String,
    /// 名字：这台机器上也有这个账号（`aid` 对得上）时是这台机器上的别名，否则是那台机器说的（短名字）
    pub name: String,
    /// 那台机器说的名字
    pub host_name: String,
    /// 账号摘要（同会话的说明；那台机器不在 Team 里、账号没有邮箱时是空的）
    pub aid: String,
}

/// 启动器的说明里的一个模板（清理过：和 iOS 的 Launch.swift 的 `launchOpen` 一样）
#[derive(Clone, Debug, PartialEq)]
pub struct FarTemplate {
    /// 编号（8 个小写的十六进制字符）
    pub id: String,
    /// 摘要（16 个小写的十六进制字符）：起的时候带回去，那台机器上改过了就对不上（`changed`）
    pub digest: String,
    pub name: String,
    /// claude、codex、agy
    pub tool: String,
    /// 账号的名字（3.7.9 及以前的模板带着账号；新的说明里这是给旧版看的：能挑的只有一个时是它，几个时是「启动时选账号」）：这台机器上
    /// 也有这个账号（`aid` 对得上）时是这台机器上的别名，否则是那台机器说的（短名字）
    pub account: String,
    /// 那台机器说的账号的名字
    pub host_account: String,
    /// 账号摘要（同会话的说明；那台机器不在 Team 里时是空的）
    pub aid: String,
    /// 文件夹（`~/…` 的样子）；启动时要挑的（pick）是那台机器写的一句话
    pub dir: String,
    /// 在哪个文件夹启动要挑（说明的 `p`，4.2.8 起）：先问那台机器有哪些项目，起的时候说一个（LAUNCH 的 `d`）
    pub pick: bool,
    /// 参数（给人看的一行，太长的截断了）
    pub args: String,
    /// 能不能带开场白
    pub line: bool,
    /// 那台机器上另外设的模型、思考强度（清理过、限长度；没设的、旧版的 cca 写的是空的）、快速模式（没设是 None）：3.9.5 起
    pub model: String,
    pub effort: String,
    pub fast: Option<bool>,
    /// 带着协作的模板（说明的 `sw`）：起的会话当领队；None：普通的会话（旧版的 cca 写的也是）
    pub swarm: Option<FarSwarm>,
}

/// 模板的协作（说明的 `sw`）：最多几个队员，队员能用的账号（工具、那台机器说的名字，照那台机器给的先后）
#[derive(Clone, Debug, PartialEq)]
pub struct FarSwarm {
    pub max: i64,
    pub accounts: Vec<(String, String)>,
}

impl FarSwarm {
    /// 说明里的 `sw`：`{"m":N,"a":[{"k":工具,"n":名字}…]}`；样子不对是 None（工具不认得的那个账号不要；最多 32 个）
    fn of(v: &V) -> Option<FarSwarm> {
        let d = v.as_dict()?;
        let max = d.get("m")?.as_int().filter(|m| (1..=8).contains(m))?;
        let mut accounts = Vec::new();
        for a in d.list("a")?.items().iter().take(32) {
            let Some(a) = a.as_dict() else { continue };
            let tool = a.str("k").filter(|k| matches!(&**k, "claude" | "codex" | "agy"));
            if let (Some(tool), Some(name)) = (tool, a.str("n").map(|n| clean(&n, 64)).filter(|n| !n.is_empty())) {
                accounts.push((tool.to_string(), name));
            }
        }
        Some(FarSwarm { max, accounts })
    }

    /// 给人看的样子（template.rs 的 `swarm_text`：和这台机器上的模板一样的说法）
    pub fn text(&self) -> String {
        let who: Vec<String> = self
            .accounts
            .iter()
            .map(|(k, n)| format!("{} {n}", tools().iter().find(|t| t.name == k).map_or(k.as_str(), |t| t.label)))
            .collect();
        super::template::swarm_text(&who, self.max as usize)
    }
}

/// 看不见的排版字符（改变文字方向的、零宽的、换行换段的、软连字符、标签字符：能让一行字看起来是另一个意思）
fn hidden(c: char) -> bool {
    matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}'..='\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{2069}' | '\u{feff}'
        | '\u{e0000}'..='\u{e007f}')
}

/// 去掉控制字符和看不见的排版字符、限制长度。对方写的、服务器转交的文字都先过这一道再显示
pub fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control() && !hidden(*c)).take(max).collect()
}

/// 同上，一整段话：换行、制表符留着
pub fn clean_text(s: &str, max: usize) -> String {
    s.chars().filter(|c| matches!(c, '\n' | '\t') || !c.is_control() && !hidden(*c)).take(max).collect()
}

/// 账号的短名字：别名；没起别名的账号名字就是邮箱，只给 @ 前面那一截
pub(super) fn short_name(name: &str) -> &str {
    match name.split_once('@') {
        Some((head, _)) if !head.is_empty() => head,
        _ => name,
    }
}

/// 对方说的“什么时候启动的”：不是个像样的时间（不是数、无穷大、负的、远得离谱）就当没有（0）。无穷大、NaN 写进给界面 App
/// 的 JSON 里是 `Infinity`、`NaN`，App 整份都解不开
fn sane_time(t: f64) -> f64 {
    if t.is_finite() && t > 0.0 && t < 1e11 {
        t
    } else {
        0.0
    }
}

/// 一个 Team 的盐（设备统计里认账号用的那个，Team 里的设备都有）；这台设备没在这个 Team 里、还没同步到配置时没有
pub fn team_salt(hub: HubKind) -> Option<String> {
    let id = hub.team();
    crate::cmd::team::hub_cfgs().into_iter().find(|(t, _)| *t == id).map(|(_, c)| c.at("salt").py_str()).filter(|s| !s.is_empty())
}

/// 账号摘要（和设备统计的一样：同一个 Team 里的设备各自算得出来，不知道邮箱的算不出邮箱）；没有邮箱的账号没有
pub(super) fn aid_of(salt: &str, tool: &str, key: &str) -> Option<String> {
    let email = parse_key(key).1;
    if email.is_empty() {
        return None;
    }
    presence_aid(salt, tool, &email).ok()
}

/// 这台机器上的账号：(工具, 账号摘要) → 名字（别名；没起别名的是邮箱 @ 前面那一截，和 dir_doc 给的一样短）
fn local_names(salt: &str) -> HashMap<(String, String), String> {
    let mut out = HashMap::new();
    for t in tools() {
        let Some(table) = load_quiet(&t.table).and_then(|v| v.as_dict()) else { continue };
        for (key, _) in table.items() {
            let key = key.to_string();
            if let Some(aid) = aid_of(salt, t.name, &key) {
                out.insert((t.name.to_string(), aid), short_name(&crate::core::model::name_of(&key)).to_string());
            }
        }
    }
    out
}

/// 会话的说明里宿主记着、会变的那几样：内容简介、用户起的别名，和宿主的本事（认不认 `RENAME`、收不收图片、能不能共享：宿主的状态里说的，
/// 旧版的宿主不说）；转接进程在局域网里开着的地址（lan.rs 的 `Lan::addrs`，`IP:端口`）；协作的队员这一轮怎么样了（宿主说的 `TURN`）；
/// 并行评审等着定的意见（宿主说的 `REVIEW`）；现在共享给了几个（转接进程照共享的表数）
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Said {
    pub topic: String,
    pub alias: String,
    pub rename: bool,
    pub image: bool,
    pub lan: Vec<String>,
    pub turn: Option<Turn>,
    /// 协作的领队：看板最新一条的编号（0 是还没有；转接进程隔一会儿看一眼，手机看到变了再经 MANAGE `swarm_board` 要）
    pub board: i64,
    pub review: Option<Review>,
    pub share: bool,
    pub shared: usize,
}

impl Said {
    pub fn of(st: &super::local::Status) -> Said {
        Said {
            topic: st.topic.clone(),
            alias: st.alias.clone(),
            rename: st.rename,
            image: st.image,
            lan: Vec::new(),
            turn: st.turn.clone(),
            board: 0,
            review: st.review.clone(),
            share: st.share,
            shared: 0,
        }
    }
}

/// 这台机器上的会话给一个配对看的说明。账号只给短名字（别名；没起别名的给邮箱 @ 前面那一截）和账号摘要（`salt`：这个配对的 Team 的盐；
/// 接入方用它认出自己那里的同一个账号、显示自己起的别名），不给邮箱；各项和显示时一样限制长度（封好的密文太长的话服务器不收，整条说明都发不出去）。
/// said：会话的内容简介（宿主记着的会话的标题）、别名、局域网里开着的地址，有才写；改得了名、贴得了图片只告诉能操作的配对（只看的那边说了也不转）
pub fn dir_doc(meta: &Meta, said: &Said, access: Incoming, salt: Option<&str>) -> Dict {
    let d = dict! {
        "v" => 1, "machine" => peers::machine_name(), "tool" => clean(&meta.tool, 16), "name" => clean(short_name(&meta.name), 64),
        "cwd" => clean(&home_tilde(&meta.cwd), 200), "since" => meta.since, "access" => access.word()
    };
    if let Some(aid) = salt.and_then(|s| aid_of(s, &meta.tool, &meta.key)) {
        d.set("aid", aid);
    }
    // 那一头结束得了它（END，转接进程只替能操作的转）：能操作的配对，终端里起的、远程启动的会话都是（能操作的本来就能在里面
    // 让程序退出）。旧版只给远程启动的（无头的）会话写，终端里起的只在这台机器上结束得了
    if access == Incoming::Control {
        d.set("end", true);
    }
    let topic = topic_text(&said.topic);
    if !topic.is_empty() {
        d.set("topic", topic);
    }
    let alias = alias_text(&said.alias);
    if !alias.is_empty() {
        d.set("alias", alias);
    }
    // 局域网直连（lan.rs）：同一个局域网里的接入方先直接连这几个地址（只看的也连：握手以后照旧只让看）
    if !said.lan.is_empty() {
        let l = List::new();
        for a in said.lan.iter().take(super::lan::MAX_ADDRS) {
            l.push(a.as_str());
        }
        d.set("lan", l);
    }
    if access == Incoming::Control {
        if said.rename {
            d.set("rename", true);
        }
        if said.image {
            d.set("image", true);
        }
        // 会话共享（share.rs）：能操作的配对看得出这个会话能不能共享（经远程管理）、现在共享给了几个
        if said.share {
            d.set("share", true);
        }
        if said.shared > 0 {
            d.set("shared", said.shared);
        }
    }
    // 多账号协作：领队、队员（App、手机把队员挂在领队下面），队员这一轮怎么样了（只看的也给：只是状态，通知里的话不给）
    if let Some(s) = &meta.swarm {
        let sd = s.to_dict();
        if !s.worker && said.board > 0 {
            sd.set("board", said.board);
        }
        d.set("swarm", sd);
    }
    if let Some(t) = &said.turn {
        d.set("turn", t.wire());
    }
    // 并行评审等着定交不交的意见：只给能操作的配对（按钮只给它们；只看的接进来看终端、收 REVIEW 帧）
    if let Some(r) = said.review.as_ref().filter(|_| access == Incoming::Control) {
        d.set("review", r.to_dict());
    }
    d
}

/// 列表里的一行（和这台机器上的会话一个样子，最后说在哪台机器上）
pub fn row(f: &Far) -> String {
    let mut note = match &f.loan {
        None => format!("在「{}」上", f.peer),
        Some(l) => match l.until {
            Some(t) => format!("「{}」共享的，到 {}", f.peer, strftime_local("%m-%d %H:%M", t)),
            None => format!("「{}」共享的，到会话结束", f.peer),
        },
    };
    if f.view_only {
        note.push_str("，只能看");
    }
    if f.viewers > 0 {
        note.push_str(&format!("，{} 处接入", f.viewers));
    }
    if !f.online {
        note.push_str("，那台机器暂时连不上");
    } else if f.busy {
        note.push_str("，那台机器没有回应");
    }
    let when = if f.since > 0.0 { format!("{} 开始  ", strftime_local("%m-%d %H:%M", f.since)) } else { String::new() };
    let review = review_tail(f.review.as_ref());
    // 共享的不说文件夹，经链接的连账号也不说：空的不占地方
    let what: Vec<&str> = [&f.tool, &f.name, &f.cwd].into_iter().map(String::as_str).filter(|s| !s.is_empty()).collect();
    format!("{}  {}{}  {}{}{}", &f.sid[..8], alias_head(&f.alias), what.join("  "), when, note, review)
}

/// 列表里一行的后面：并行评审有几条意见等着定交不交（`cca remote review 编号 pass|decline`）；没有是空的
pub fn review_tail(r: Option<&Review>) -> String {
    r.filter(|r| r.pending()).map(|r| format!("  评审有 {} 条意见等着定交不交给 {}", r.n, r.to)).unwrap_or_default()
}

/// 列表里一行的编号后面：用户给会话起的别名（有才有）
pub fn alias_head(alias: &str) -> String {
    if alias.is_empty() {
        String::new()
    } else {
        format!("「{alias}」  ")
    }
}

pub struct Listing {
    pub sessions: Vec<Far>,
    /// 服务器上还在的配对（不在里面的：对方取消了配对，或者太久没用被服务器清掉了）
    pub known: HashSet<String>,
    /// 允许这台机器远程启动的那几台的启动器（一个配对最多一个：连着服务器的优先）
    pub launchers: Vec<FarLauncher>,
    /// 这台机器经这台服务器共享出去、服务器还记着的（编号）；没问、旧版的服务器不说的是 None
    pub given: Option<HashSet<String>>,
    /// 共享给这台机器的是哪几个会话（编号）：那台机器这会儿没连着服务器、还没报上说明的也在里面
    pub lent: HashSet<String>,
}

/// 服务器说的共享给这台机器的一个：对方是谁、密钥、是哪个会话
struct Lent {
    peer: Peer,
    secret: Vec<u8>,
    sid: String,
    loan: Loan,
}

/// 服务器说 pid 是个共享（info 是 `peers` 里那一行，s 是里面的 `share`）。Team 里的设备共享的：照它给的公钥、随机数和这个 Team 的盐算得出同一个
/// 编号才算；经链接的：这台机器打开过的（asked 里有、存着密钥）才算
fn lent_of(srv: &Server, pid: &str, info: &Dict, s: &Dict, asked: &[Peer]) -> Option<Lent> {
    let sid = s.str("sid").filter(|x| peers::hex32(x))?.to_string();
    let left = s.get("left")?.as_num().filter(|l| l.is_finite() && *l >= 0.0)?;
    let until = Some(time() + left);
    let (Some(key), Some(seed)) = (s.str("key"), s.str("seed")) else {
        let peer = asked.iter().find(|p| p.pid == pid)?.clone();
        return Some(Lent { secret: peers::secret(pid)?, peer, sid, loan: Loan { from: None, until } });
    };
    let l = Lender { hub: srv.kind, fp: info.str("fp")?.to_string(), key: key.to_string(), seed: seed.to_string() };
    let secret = l.secret(srv, pid)?;
    let name = info.str("name").map(|n| clean(&n, 48).trim().to_string()).unwrap_or_default();
    let peer = share::end(pid, &l.fp, &name, Incoming::None, srv.kind);
    Some(Lent { peer, secret, sid, loan: Loan { from: Some(l), until } })
}

/// 打开了的启动器的说明（`launcher_of`）
struct Opened {
    templates: Vec<FarTemplate>,
    /// 放不下的模板的个数
    more: i64,
    accounts: Option<Vec<FarAccount>>,
    reviews: Option<Vec<(String, String)>>,
}

/// 启动器的说明（打开了的明文）里的模板：编号、摘要、工具不是那个样子的不要，编号和前面留下的重复的不要（留头一个）；字照会话的说明那样
/// 清理、限长度。能挑的账号（`accounts`）同样：编号、工具不是那个样子的、编号重复的不要；没有这一项（旧版的 cca）是 None。
/// 能打开并行评审的工具（`rv`）：不认识的工具、自己评自己的不要；没有这一项是 None。不是 v1 的是 None
fn launcher_of(doc: &Dict) -> Option<Opened> {
    if doc.get("v").and_then(|v| v.as_int()) != Some(1) {
        return None;
    }
    let accounts = doc.get("accounts").map(|v| {
        let mut out: Vec<FarAccount> = Vec::new();
        for a in v.as_list().map(|l| l.items()).unwrap_or_default() {
            let Some(a) = a.as_dict() else { continue };
            let id = a.str("i").filter(|s| peers::lower_hex(s, 16));
            let tool = a.str("k").filter(|k| matches!(&**k, "claude" | "codex" | "agy"));
            let (Some(id), Some(tool)) = (id, tool) else { continue };
            if out.iter().any(|x| *x.id == *id) {
                continue;
            }
            let name = a.str("n").map(|s| clean(&s, 64)).unwrap_or_default();
            out.push(FarAccount {
                id: id.to_string(),
                tool: tool.to_string(),
                host_name: name.clone(),
                name,
                aid: a.str("aid").filter(|x| peers::hex32(x)).map(|x| x.to_string()).unwrap_or_default(),
            });
        }
        out
    });
    let reviews = doc.get("rv").map(|v| {
        let known = |t: &str| matches!(t, "claude" | "codex" | "agy");
        let rows = v.as_dict().map(|d| d.items()).unwrap_or_default().into_iter();
        let rows = rows.filter_map(|(tool, by)| Some((tool.to_string(), by.as_str()?.to_string())));
        rows.filter(|(tool, by)| known(tool) && known(by) && tool != by).collect()
    });
    let mut rows: Vec<FarTemplate> = Vec::new();
    for t in doc.list("t").map(|l| l.items()).unwrap_or_default() {
        let Some(t) = t.as_dict() else { continue };
        let id = t.str("i").filter(|s| peers::lower_hex(s, 8));
        let digest = t.str("h").filter(|s| peers::lower_hex(s, 16));
        let tool = t.str("k").filter(|k| matches!(&**k, "claude" | "codex" | "agy"));
        let (Some(id), Some(digest), Some(tool)) = (id, digest, tool) else { continue };
        if rows.iter().any(|r| *r.id == *id) {
            continue;
        }
        let text = |k: &str, max: usize| t.str(k).map(|s| clean(&s, max)).unwrap_or_default();
        let account = text("a", 64);
        rows.push(FarTemplate {
            id: id.to_string(),
            digest: digest.to_string(),
            name: text("n", 40),
            tool: tool.to_string(),
            host_account: account.clone(),
            account,
            aid: t.str("aid").filter(|a| peers::hex32(a)).map(|a| a.to_string()).unwrap_or_default(),
            dir: text("d", 200),
            pick: t.get("p").and_then(|v| v.as_bool()) == Some(true),
            args: text("x", 300),
            line: t.get("l").and_then(|v| v.as_bool()) == Some(true),
            model: text("mo", 64),
            effort: text("ef", 16),
            fast: t.get("fa").and_then(|v| v.as_bool()),
            swarm: t.get("sw").as_ref().and_then(FarSwarm::of),
        });
    }
    Some(Opened { templates: rows, more: doc.get("more").and_then(|v| v.as_int()).unwrap_or(0).clamp(0, 99), accounts, reviews })
}

/// 说明里的局域网地址（`IP:端口`，最多 lan::MAX_ADDRS 个；不是这个样子的、端口是 0 的不要）
fn lan_of(doc: &Dict) -> Vec<SocketAddrV4> {
    let rows = doc.list("lan").map(|l| l.items()).unwrap_or_default();
    let addrs = rows.iter().filter_map(|v| v.as_str()?.parse::<SocketAddrV4>().ok()).filter(|a| a.port() != 0);
    addrs.take(super::lan::MAX_ADDRS).collect()
}

/// 问服务器：配对过的各台机器上现在有哪些可以接入的会话。打不开的说明（不是那台机器用配对的密钥封的）不算。shares：连同 Team 里的设备共享给
/// 这台机器的，和这台机器共享出去的还剩哪几个（`given`）；peers 里也可以是共享的（问的就是那一个）
pub fn fetch(srv: &Server, peers: &[Peer], shares: bool, timeout: i64) -> R<Result<Listing, Fault>> {
    let pids = List::new();
    for p in peers.iter().take(16) {
        pids.push(p.pid.as_str());
    }
    let ask = dict! { "pids" => pids };
    if shares {
        ask.set("shares", true);
    }
    let j = match srv.post("relay_list", &ask, timeout)? {
        Ok(j) => j,
        Err(f) => return Ok(Err(f)),
    };
    let infos = j.dict("peers").map(|d| d.items()).unwrap_or_default();
    let known: HashSet<String> = infos.iter().map(|(k, _)| k.to_string()).collect();
    let (mut given, mut lent) = (HashSet::new(), HashMap::new());
    for (pid, info) in &infos {
        let Some(info) = info.as_dict() else { continue };
        let Some(s) = info.dict("share") else { continue };
        if s.get("out").and_then(|v| v.as_bool()) == Some(true) {
            given.insert(pid.to_string());
        } else if let Some(l) = lent_of(srv, pid, &info, &s, peers) {
            lent.insert(pid.to_string(), l);
        }
    }
    let given = (j.get("shares").and_then(|v| v.as_bool()) == Some(true)).then_some(given);
    let offered = lent.values().map(|l| l.sid.clone()).collect();
    let mut sessions = Vec::new();
    let mut launchers: Vec<FarLauncher> = Vec::new();
    for (pid, rows) in j.dict("sessions").map(|d| d.items()).unwrap_or_default() {
        let lent = lent.get(&*pid);
        let Some(peer) = lent.map(|l| &l.peer).or_else(|| peers.iter().find(|p| *p.pid == *pid)) else { continue };
        let rows = rows.as_list().map(|l| l.items()).unwrap_or_default();
        if rows.is_empty() {
            continue;
        }
        let Some(secret) = lent.map(|l| l.secret.clone()).or_else(|| peers::secret(&peer.pid)) else { continue };
        for r in rows {
            let Some(r) = r.as_dict() else { continue };
            let Some(sid) = r.str("sid").filter(|s| peers::hex32(s)) else { continue };
            // 共享的只有说好的那一个会话
            if lent.is_some_and(|l| *l.sid != *sid) {
                continue;
            }
            let Some(blob) = r.get("blob") else { continue };
            // 服务器回的、对方写的都可能缺了哪一项：用 `get`（`at` 取不存在的键会崩）
            let online = r.get("online").and_then(|v| v.as_bool()).unwrap_or(false);
            let busy = online && r.get("busy").and_then(|v| v.as_bool()).unwrap_or(false);
            let Some(doc) = crypto::dir_open(&secret, &peer.pid, &sid, &blob) else {
                // 会话的说明的密钥解不开的：可能是那台机器的启动器（另一把密钥封的），也解不开的不算
                let opened = crypto::launch_open(&secret, &peer.pid, &sid, &blob).filter(|_| lent.is_none());
                let opened = opened.and_then(|d| launcher_of(&d));
                if let Some(o) = opened {
                    let l = FarLauncher {
                        sid: sid.to_string(),
                        pid: peer.pid.clone(),
                        peer: peer.name.clone(),
                        online,
                        busy,
                        more: o.more,
                        templates: o.templates,
                        accounts: o.accounts,
                        reviews: o.reviews,
                    };
                    match launchers.iter_mut().find(|x| x.pid == l.pid) {
                        // 有回应的优先（一个配对只给一个）
                        Some(x) if l.online && !l.busy && (!x.online || x.busy) => *x = l,
                        Some(_) => {}
                        None => launchers.push(l),
                    }
                }
                continue;
            };
            let text = |k: &str, max: usize| doc.str(k).map(|s| clean(&s, max)).unwrap_or_default();
            let name = text("name", 64);
            // 共享的：说了能操作的才能操作，经链接的一律只能看；改名、结束会话、评审、局域网直连都没有（那头也不认）
            let view_only = match lent {
                None => doc.str("access").as_deref() == Some("view"),
                Some(l) => l.loan.from.is_none() || doc.str("access").as_deref() != Some("control"),
            };
            let yes = |k: &str| doc.get(k).and_then(|v| v.as_bool()) == Some(true);
            let can = |k: &str| !view_only && yes(k);
            let whole = yes("whole"); // 共享到会话结束为止（服务器给的期限只是它最多记多久）
            let machine = Some(peer.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| text("machine", 48));
            sessions.push(Far {
                sid: sid.to_string(),
                pid: peer.pid.clone(),
                peer: machine,
                tool: text("tool", 16),
                host_name: name.clone(),
                name,
                aid: doc.str("aid").filter(|a| peers::hex32(a)).map(|a| a.to_string()).unwrap_or_default(),
                cwd: text("cwd", 200),
                since: sane_time(doc.get("since").and_then(|v| v.as_num()).unwrap_or(0.0)),
                viewers: r.get("viewers").and_then(|v| v.as_int()).unwrap_or(0).clamp(0, 99),
                online,
                busy,
                view_only,
                topic: doc.str("topic").map(|t| topic_text(&t)).unwrap_or_default(),
                alias: doc.str("alias").map(|t| alias_text(&t)).unwrap_or_default(),
                rename: lent.is_none() && can("rename"),
                image: can("image"),
                end: lent.is_none() && can("end"),
                lan: if lent.is_none() { lan_of(&doc) } else { Vec::new() },
                swarm: doc.dict("swarm").and_then(|s| SwarmTag::from_dict(&s)),
                turn: doc.dict("turn").and_then(|t| Turn::from_dict(&t)).map(|t| Turn { at: sane_time(t.at), ..t }),
                review: doc.dict("review").filter(|_| !view_only && lent.is_none()).and_then(|r| Review::from_dict(&r)),
                loan: lent.map(|l| Loan { until: l.loan.until.filter(|_| !whole), ..l.loan.clone() }),
            });
        }
    }
    sessions.sort_by(|a, b| a.since.total_cmp(&b.since));
    Ok(Ok(Listing { sessions, known, launchers, given, lent: offered }))
}

/// 各台服务器上问来的合在一起
pub struct Seen {
    pub sessions: Vec<Far>,
    /// 允许这台机器远程启动的那几台的启动器
    pub launchers: Vec<FarLauncher>,
    /// 问到了的那几台服务器上还在的配对
    pub known: HashSet<String>,
    /// 它的服务器这次问到了的配对（不在 known 里的：对方取消了；不在这里面的：这次不知道）
    pub asked: HashSet<String>,
    /// 没问到的服务器：是哪台、原因、服务器回的（没问出去的是 None）
    pub errors: Vec<(HubKind, String, Option<Fault>)>,
    /// 这台机器共享出去的，各台服务器上还记着哪几个（问到了、认共享的才在里面）
    pub given: Vec<(HubKind, HashSet<String>)>,
    /// 这台机器打开的链接，服务器说已经没有了的（对方收回了、到期了）
    pub gone: HashSet<String>,
}

/// 配对记在哪台服务器上就问哪台：每台只问它上面的那几个配对。shares：共享给这台机器的也要——各个 Team 的服务器都问一声（没有配对的那几台没
/// 问到不算一回事，不说、也不多等），打开了的链接去它们那台服务器问
pub fn fetch_all(peers: &[Peer], shares: bool, timeout: i64) -> R<Seen> {
    let mut seen = Seen {
        sessions: Vec::new(),
        launchers: Vec::new(),
        known: HashSet::new(),
        asked: HashSet::new(),
        errors: Vec::new(),
        given: Vec::new(),
        gone: HashSet::new(),
    };
    let mut hubs: Vec<HubKind> = Vec::new();
    for p in peers {
        if !hubs.contains(&p.hub) {
            hubs.push(p.hub);
        }
    }
    if shares {
        for s in relay::servers()? {
            if !hubs.contains(&s.kind) {
                hubs.push(s.kind);
            }
        }
    }
    for hub in hubs {
        let group: Vec<Peer> = peers.iter().filter(|p| p.hub == hub).cloned().collect();
        let srv = match relay::server_of(hub)? {
            Ok(s) => s,
            Err(_) if group.is_empty() => continue,
            Err(why) => {
                seen.errors.push((hub, why, None));
                continue;
            }
        };
        match fetch(&srv, &group, shares, if group.is_empty() { timeout.min(4) } else { timeout })? {
            Ok(mut l) => {
                if let Some(g) = l.given.take() {
                    seen.given.push((hub, g));
                }
                rename_here(hub, &mut l.sessions, &mut l.launchers);
                seen.sessions.extend(l.sessions);
                seen.launchers.extend(l.launchers);
                seen.known.extend(l.known);
                seen.asked.extend(group.iter().map(|p| p.pid.clone()));
            }
            Err(_) if group.is_empty() => {}
            Err(f) => seen.errors.push((hub, f.text.clone(), Some(f))),
        }
    }
    if shares {
        for (srv, list) in share::taken_servers()? {
            let ends: Vec<Peer> = list.iter().map(|t| t.peer()).collect();
            let asked = match srv {
                Ok(srv) => fetch(&srv, &ends, false, timeout)?.map_err(|f| (f.text.clone(), Some(f))),
                Err(why) => Err((why, None)),
            };
            match asked {
                Ok(l) => {
                    for mut f in l.sessions {
                        let Some(t) = list.iter().find(|t| t.id == f.pid && t.sid == f.sid) else { continue };
                        // 服务器怎么说都一样：打开链接来的只能看、照链接说好的时间
                        (f.view_only, f.loan) = (true, Some(Loan { from: None, until: Some(t.until) }));
                        (f.rename, f.image, f.end, f.review, f.lan) = (false, false, false, None, Vec::new());
                        seen.sessions.push(f);
                    }
                    seen.gone.extend(list.iter().filter(|t| !l.known.contains(&t.id)).map(|t| t.id.clone()));
                }
                Err((_, Some(f))) if f.unknown() => seen.gone.extend(list.iter().map(|t| t.id.clone())),
                Err((why, fault)) => seen.errors.push((HubKind::Team(TeamTag::NONE), why, fault)),
            }
        }
    }
    seen.sessions.sort_by(|a, b| a.since.total_cmp(&b.since));
    Ok(seen)
}

/// 账号的名字以这台机器为准：这台机器上也有这个账号（hub 那个 Team 的盐算出来的摘要对得上）就用这里的别名。会话、启动器的模板、
/// 启动器能挑的账号都是
pub fn rename_here(hub: HubKind, sessions: &mut [Far], launchers: &mut [FarLauncher]) {
    let tagged = sessions.iter().any(|f| !f.aid.is_empty())
        || launchers.iter().flat_map(|l| &l.templates).any(|t| !t.aid.is_empty())
        || launchers.iter().flat_map(|l| l.accounts.iter().flatten()).any(|a| !a.aid.is_empty());
    if !tagged {
        return;
    }
    let Some(salt) = team_salt(hub) else { return };
    let names = local_names(&salt);
    rename(sessions, &names);
    for l in launchers.iter_mut() {
        for t in l.templates.iter_mut() {
            if let Some(n) = names.get(&(t.tool.clone(), t.aid.clone())) {
                t.account = n.clone();
            }
        }
        for a in l.accounts.iter_mut().flatten() {
            if let Some(n) = names.get(&(a.tool.clone(), a.aid.clone())) {
                a.name = n.clone();
            }
        }
    }
}

/// 认得出账号的会话换成这台机器上的名字
fn rename(sessions: &mut [Far], names: &HashMap<(String, String), String>) {
    for f in sessions {
        if let Some(n) = names.get(&(f.tool.clone(), f.aid.clone())) {
            f.name = n.clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_from_the_other_side_is_cleaned() {
        assert_eq!(clean("a\x1b[31mb\r\nc\u{9b}d", 10), "a[31mbcd");
        assert_eq!(clean("ab\u{202e}dc\u{200b}\u{2066}e\u{feff}", 10), "abdce", "改文字方向的、零宽的也去掉");
        assert_eq!(clean("a\u{2028}b\u{2029}c\u{ad}d\u{e0041}e\u{e007f}f", 10), "abcdef", "换行换段的、软连字符、标签字符也去掉");
        assert_eq!(clean("很长的名字很长的名字", 4), "很长的名");
        assert_eq!(clean_text("一\r\n\t二\x1b[31m\u{202e}三\n", 100), "一\n\t二[31m三\n");
        let f = Far {
            sid: "0123456789abcdef0123456789abcdef".into(),
            pid: "ab".repeat(16),
            peer: "服务器".into(),
            tool: "claude".into(),
            name: "工作".into(),
            host_name: "工作".into(),
            aid: String::new(),
            cwd: "~/项目".into(),
            since: 0.0,
            viewers: 2,
            online: false,
            busy: false,
            view_only: true,
            topic: "修登录".into(),
            alias: String::new(),
            rename: false,
            image: false,
            end: false,
            lan: Vec::new(),
            swarm: None,
            turn: None,
            review: None,
            loan: None,
        };
        let r = row(&f);
        assert_eq!(
            r, "01234567  claude  工作  ~/项目  在「服务器」上，只能看，2 处接入，那台机器暂时连不上",
            "没有启动时间的不写时间"
        );
        let r = row(&Far { alias: "前端".into(), ..f.clone() });
        assert!(r.starts_with("01234567  「前端」  claude  工作  "), "别名写在编号后面：{r}");
        let r = row(&Far { online: true, busy: true, viewers: 0, view_only: false, ..f.clone() });
        assert!(r.ends_with("在「服务器」上，那台机器没有回应"), "连着服务器、宿主没有回应：{r}");
        let f2 = f.clone();
        let r = row(&Far { since: 1794000000.0, ..f });
        assert!(r.starts_with("01234567  claude  工作  ~/项目  ") && r.contains(" 开始  在「服务器」上"), "{r}");
        // 共享给这台机器的：说是谁共享的、到什么时候；没说的（文件夹、账号）不留空
        let lent = Loan { from: None, until: Some(1794000000.0) };
        let g = Far { online: true, viewers: 0, name: String::new(), cwd: String::new(), loan: Some(lent.clone()), ..f2 };
        let r = row(&g);
        assert!(r.starts_with("01234567  claude  「服务器」共享的，到 ") && r.ends_with("，只能看"), "{r}");
        let r = row(&Far { view_only: false, loan: Some(Loan { until: None, ..lent }), ..g });
        assert_eq!(r, "01234567  claude  「服务器」共享的，到会话结束");
    }

    /// 服务器说的共享给这台机器的：Team 里的要照盐、公钥、随机数算得出同一个编号；经链接的要是这台机器打开过的
    #[test]
    fn what_counts_as_shared_with_this_machine() {
        let hub = HubKind::Team(TeamTag::new(&"ab".repeat(16)).unwrap());
        let key = |b: u8| {
            let blob = [&[0, 0, 0, 11][..], b"ssh-ed25519", &[0, 0, 0, 32], &[b; 32]].concat();
            let line = format!("ssh-ed25519 {}", crate::py::base64::b64encode(&blob));
            (crate::server::sshsig::key_fp(&blob), line)
        };
        let ((host, host_key), (me, _), (_, other)) = (key(1), key(2), key(3));
        let cfg = dict! { "url" => "https://192.0.2.10:18443", "fp" => me.as_str(), "salt" => "salt" };
        let srv = Server::of(hub, cfg).unwrap();
        let (sid, seed) = ("cd".repeat(16), "0f".repeat(16));
        let p = member::share_secret("salt", &seed, &host, &me).unwrap();
        let pid = crypto::pid_of(&p);
        let info = dict! { "fp" => host.as_str(), "name" => "studio\u{202e}" };
        let s = |seed: &str, key: &str| dict! { "sid" => sid.as_str(), "left" => 60, "seed" => seed, "key" => key };
        let l = lent_of(&srv, &pid, &info, &s(&seed, &host_key), &[]).expect("共享给这台机器的");
        assert_eq!((l.peer.name.as_str(), l.sid.as_str(), l.secret.as_slice()), ("studio", sid.as_str(), &p[..]));
        assert!(l.peer.incoming == Incoming::None && !l.peer.launch && !l.peer.manage);
        assert_eq!(l.loan.from.as_ref().map(|f| (f.key.as_str(), f.hub)), Some((host_key.as_str(), hub)));
        assert!(l.loan.until.is_some_and(|t| (t - time() - 60.0).abs() < 5.0));
        // 编号、随机数、公钥哪样对不上：不算
        assert!(lent_of(&srv, &"ef".repeat(16), &info, &s(&seed, &host_key), &[]).is_none());
        assert!(lent_of(&srv, &pid, &info, &s(&"0e".repeat(16), &host_key), &[]).is_none());
        assert!(lent_of(&srv, &pid, &info, &s(&seed, &other), &[]).is_none(), "不是那台设备的公钥");
        let bad = s(&seed, &host_key);
        bad.set("sid", "../x");
        assert!(lent_of(&srv, &pid, &info, &bad, &[]).is_none());
        // 经链接的（没有公钥、随机数）：没问过它的不算
        let link = dict! { "sid" => sid.as_str(), "left" => 60 };
        assert!(lent_of(&srv, &pid, &info, &link, &[]).is_none());
    }

    #[test]
    fn launcher_docs_from_the_other_side() {
        let doc = |s: &str| crate::py::json::loads(s).expect("JSON").as_dict().expect("对象");
        let long = "字".repeat(50);
        let good = format!(
            r#"{{"v":1,"machine":"box","more":3,"t":[
            {{"i":"0a1b2c3d","h":"0011223344556677","n":"修 bug\u001b[2J","k":"claude","a":"alice","aid":"0123456789abcdef0123456789abcdef","d":"~/work","x":"--model opus","l":true,"mo":"opus\u202e[1m]","ef":"high","fa":false}},
            {{"i":"0a1b2c3d","h":"8899aabbccddeeff","n":"同一个编号","k":"claude","a":"x","d":"~","x":"","l":true}},
            {{"i":"0A1B2C3D","h":"0011223344556677","n":"大写的编号","k":"claude"}},
            {{"i":"1a1b1c1d","h":"00112233","n":"摘要太短","k":"claude"}},
            {{"i":"2a2b2c2d","h":"0011223344556677","n":"不认识的工具","k":"vim"}},
            {{"i":"3a3b3c3d","h":"0011223344556677","n":"{long}","k":"agy","aid":"not-hex","l":"yes","mo":7,"fa":"on","p":1}},
            {{"i":"4a4b4c4d","h":"0011223344556677","n":"要挑项目","k":"codex","d":"启动时选项目","p":true}},
            "不是对象"]}}"#
        );
        let opened = launcher_of(&doc(&good)).expect("认得");
        let (rows, more) = (opened.templates, opened.more);
        assert_eq!(more, 3);
        assert_eq!(opened.accounts, None, "旧版的 cca 写的：没有能挑的账号（模板用它自己的）");
        assert_eq!(
            rows.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
            ["0a1b2c3d", "3a3b3c3d", "4a4b4c4d"],
            "编号重复的、样子不对的、不认识的工具不要"
        );
        let (a, b) = (&rows[0], &rows[1]);
        assert_eq!(
            (a.digest.as_str(), a.name.as_str(), a.tool.as_str()),
            ("0011223344556677", "修 bug[2J", "claude"),
            "那台机器写的字去掉控制字符"
        );
        assert_eq!((a.account.as_str(), a.host_account.as_str(), a.aid.len()), ("alice", "alice", 32));
        assert_eq!((a.dir.as_str(), a.args.as_str(), a.line), ("~/work", "--model opus", true));
        assert_eq!((a.model.as_str(), a.effort.as_str(), a.fast), ("opus[1m]", "high", Some(false)), "另外设的模型这些照样清理");
        assert_eq!((b.model.as_str(), b.effort.as_str(), b.fast), ("", "", None), "不是字、不是真假的当没设");
        assert_eq!((a.pick, b.pick, rows[2].pick), (false, false, true), "旧版的都写着文件夹；不是真假的当没有");
        assert_eq!(b.name.chars().count(), 40, "名字最多 40 个字");
        assert_eq!(
            (b.account.as_str(), b.aid.as_str(), b.dir.as_str(), b.args.as_str(), b.line),
            ("", "", "", "", false),
            "没写的空着，l 不是 true 就不能带"
        );
        // 版本不对的不认；more 夹在 0..=99；没有模板的也认（列表里照样有这个启动器：那台机器上还没有模板）
        assert!(launcher_of(&doc(r#"{"v":2,"t":[]}"#)).is_none());
        assert!(launcher_of(&doc(r#"{"t":[]}"#)).is_none());
        assert_eq!(launcher_of(&doc(r#"{"v":1,"more":500}"#)).map(|o| (o.templates.len(), o.more)), Some((0, 99)));
        assert_eq!(launcher_of(&doc(r#"{"v":1,"more":-5,"t":"不是列表"}"#)).map(|o| (o.templates.len(), o.more)), Some((0, 0)));
        // 3.7.10 起：起会话时能挑的账号
        let picks = format!(
            r#"{{"v":1,"t":[],"accounts":[
            {{"i":"00112233aabbccdd","k":"claude","n":"工作\u202e","aid":"0123456789abcdef0123456789abcdef"}},
            {{"i":"00112233aabbccdd","k":"codex","n":"编号重复"}},
            {{"i":"00112233AABBCCDD","k":"claude","n":"大写的编号"}},
            {{"i":"0011","k":"claude","n":"编号太短"}},
            {{"i":"99112233aabbccdd","k":"vim","n":"不认识的工具"}},
            {{"i":"44112233aabbccdd","k":"agy","n":"{long}","aid":"not-hex"}},
            7]}}"#
        );
        let accts = launcher_of(&doc(&picks)).and_then(|o| o.accounts).expect("有能挑的账号");
        assert_eq!(accts.iter().map(|a| a.id.as_str()).collect::<Vec<_>>(), ["00112233aabbccdd", "44112233aabbccdd"]);
        assert_eq!(
            (accts[0].tool.as_str(), accts[0].name.as_str(), accts[0].host_name.as_str(), accts[0].aid.len()),
            ("claude", "工作", "工作", 32),
            "那台机器写的字去掉看不见的字符"
        );
        assert_eq!((accts[1].name.chars().count(), accts[1].aid.as_str()), (50, ""));
        assert_eq!(launcher_of(&doc(r#"{"v":1,"accounts":"不是列表"}"#)).and_then(|o| o.accounts), Some(Vec::new()));
        // 4.1.28 起：起会话时能打开并行评审的工具，各由哪种工具评审
        let reviews = |rv: &str| launcher_of(&doc(&format!(r#"{{"v":1,"rv":{rv}}}"#))).expect("认得").reviews;
        let pair = |a: &str, b: &str| (a.to_string(), b.to_string());
        assert_eq!(opened.reviews, None, "旧版的 cca 写的：起会话时打不开并行评审");
        assert_eq!(
            reviews(r#"{"claude":"codex","codex":"vim","agy":"agy","vim":"claude","x":7}"#),
            Some(vec![pair("claude", "codex")]),
            "不认识的工具、自己评自己的不要"
        );
        assert_eq!((reviews("{}"), reviews("7")), (Some(Vec::new()), Some(Vec::new())), "那台机器上还没选由谁评审");
        // 带着协作的模板（`sw`）：样子不对的当普通的模板（照样起得了：那台机器照它自己存的起），账号里不认识的工具、没名字的不要
        let swarm = |sw: &str| {
            let s = format!(r#"{{"v":1,"t":[{{"i":"0a1b2c3d","h":"0011223344556677","n":"协作","k":"claude","sw":{sw}}}]}}"#);
            launcher_of(&doc(&s)).expect("认得").templates.into_iter().next().expect("模板").swarm
        };
        let sw =
            swarm(r#"{"m":3,"a":[{"k":"codex","n":"bob\u202e"},{"k":"vim","n":"x"},{"k":"agy","n":""},7,{"k":"agy","n":"dana"}]}"#)
                .expect("有协作");
        assert_eq!(sw.max, 3);
        assert_eq!(sw.accounts, [("codex".to_string(), "bob".to_string()), ("agy".to_string(), "dana".to_string())]);
        assert_eq!(sw.text(), "协作：队员用 ChatGPT bob、Gemini dana（最多 3 个）");
        for bad in [r#"{"m":0,"a":[]}"#, r#"{"m":9,"a":[]}"#, r#"{"m":"3","a":[]}"#, r#"{"a":[]}"#, r#"{"m":3}"#, r#""x""#, "null"]
        {
            assert_eq!(swarm(bad), None, "{bad}");
        }
        assert_eq!(swarm(r#"{"m":2,"a":[]}"#).map(|s| s.text()).as_deref(), Some("协作：圈的账号都不在了（最多 2 个）"));
    }

    #[test]
    fn times_from_the_other_side_are_checked() {
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0, 0.0, 1e300] {
            assert_eq!(sane_time(bad), 0.0, "{bad}");
        }
        assert_eq!(sane_time(1794000000.5), 1794000000.5);
    }

    #[test]
    fn directory_entry_hides_the_email() {
        let meta = Meta {
            sid: "0123456789abcdef0123456789abcdef".into(),
            pid: 1,
            tool: "codex".into(),
            key: "工作(alice@example.com)".into(),
            name: "工作".into(),
            cwd: format!("{}/proj", crate::core::base::HOME.as_str()),
            since: 1794000000.0,
            headless: false,
            swarm: None,
        };
        // 那一头结束不结束得了它：能操作的配对，终端里起的、远程启动的（无头的）会话都是；只让看的结束不了
        let launched = Meta { headless: true, ..meta.clone() };
        for m in [&meta, &launched] {
            assert_eq!(dir_doc(m, &Said::default(), Incoming::Control, None).at("end").as_bool(), Some(true), "{m:?}");
            assert!(dir_doc(m, &Said::default(), Incoming::View, None).get("end").is_none(), "只让看的结束不了：{m:?}");
        }
        let d = dir_doc(&meta, &Said::default(), Incoming::View, None);
        assert_eq!(d.str("cwd").as_deref(), Some("~/proj"));
        assert!(d.get("aid").is_none(), "没有 Team 的盐：不给摘要");
        assert_eq!(d.str("access").as_deref(), Some("view"));
        assert!(d.get("topic").is_none(), "没有内容简介：不写这一项");
        assert!(!crate::py::json::dumps(&crate::py::obj::V::Dict(d), crate::py::json::LINE).contains("example.com"));
        // 内容简介（会话的标题）：清理成一行、限长度
        let said = |topic: &str| Said { topic: topic.into(), ..Said::default() };
        let d = dir_doc(&meta, &said(" 修\n登录\u{202e} "), Incoming::View, None);
        assert_eq!(d.str("topic").as_deref(), Some("修 登录"));
        let d = dir_doc(&meta, &said(&"字".repeat(200)), Incoming::View, None);
        assert_eq!(d.str("topic").map(|t| t.chars().count()), Some(crate::cmd::remote::local::TOPIC_MAX));
        // 别名：清理成一行、限长度，谁都给；改得了名、贴得了图片只告诉能操作的
        let all = Said { alias: " 前端\n重构\u{200b} ".into(), rename: true, image: true, ..Said::default() };
        let d = dir_doc(&meta, &all, Incoming::Control, None);
        assert_eq!(d.str("alias").as_deref(), Some("前端 重构"));
        assert_eq!((d.at("rename").as_bool(), d.at("image").as_bool()), (Some(true), Some(true)));
        let d = dir_doc(&meta, &all, Incoming::View, None);
        assert_eq!(d.str("alias").as_deref(), Some("前端 重构"));
        assert!(d.get("rename").is_none() && d.get("image").is_none(), "只让看的改不了名、贴不了图片");
        let d = dir_doc(&meta, &Said::default(), Incoming::Control, None);
        assert!(d.get("alias").is_none() && d.get("rename").is_none() && d.get("image").is_none(), "旧版的宿主：都不写");
        assert!(d.get("lan").is_none(), "局域网里没开端口：不写");
        // 并行评审等着定的意见：只给能操作的配对（按钮只给它们）；读的这头只看的不认
        let waiting = Review { to: "ChatGPT".into(), n: 2, items: vec![(7, "a.rs 改错了".into())], by: "Claude".into() };
        let r = Said { review: Some(waiting.clone()), ..Said::default() };
        let d = dir_doc(&meta, &r, Incoming::Control, None);
        assert_eq!(d.dict("review").and_then(|r| Review::from_dict(&r)), Some(waiting.clone()));
        assert!(dir_doc(&meta, &r, Incoming::View, None).get("review").is_none(), "只让看的：不给");
        assert!(dir_doc(&meta, &Said::default(), Incoming::Control, None).get("review").is_none(), "没有等着的：不写");
        assert_eq!(review_tail(Some(&waiting)), "  评审有 2 条意见等着定交不交给 ChatGPT");
        assert_eq!(review_tail(None), "");
        // 开着评审、没有等着定的（n 是 0）：说明里照样有（给「评审从头开始」），列表那一行不说
        let on = Review { n: 0, items: Vec::new(), ..waiting.clone() };
        let d = dir_doc(&meta, &Said { review: Some(on.clone()), ..Said::default() }, Incoming::Control, None);
        assert_eq!(d.dict("review").and_then(|r| Review::from_dict(&r)), Some(on.clone()));
        assert_eq!(review_tail(Some(&on)), "");
        // 局域网里开着的地址：只看的也给；读的这头只认 IP:端口（最多 lan::MAX_ADDRS 个）
        let lan = Said { lan: vec!["192.168.1.20:52011".into(), "10.0.0.5:52012".into()], ..Said::default() };
        let d = dir_doc(&meta, &lan, Incoming::View, None);
        let got: Vec<String> = d.list("lan").unwrap().items().iter().map(|v| v.as_str().unwrap().to_string()).collect();
        assert_eq!(got, lan.lan);
        d.set(
            "lan",
            crate::py::obj::str_list([
                "192.168.1.20:52011",
                "x",
                "[::1]:3",
                "10.0.0.5:0",
                "192.0.2.10:5",
                "198.51.100.7:9",
                "203.0.113.9:9",
                "192.0.2.11:8",
            ]),
        );
        let read: Vec<String> = lan_of(&d).iter().map(|a| a.to_string()).collect();
        assert_eq!(read, ["192.168.1.20:52011", "192.0.2.10:5", "198.51.100.7:9", "203.0.113.9:9"]);
        // 没起别名的账号，名字就是邮箱：只给 @ 前面那一截
        let d = dir_doc(
            &Meta { name: "alice@example.com".into(), key: "alice@example.com".into(), ..meta.clone() },
            &Said::default(),
            Incoming::Control,
            None,
        );
        assert_eq!(d.str("name").as_deref(), Some("alice"));
        assert!(!crate::py::json::dumps(&crate::py::obj::V::Dict(d), crate::py::json::LINE).contains("example.com"));
        // 有 Team 的盐：给账号摘要（和设备统计的一样），还是不给邮箱
        let salt = "ab".repeat(16);
        let d = dir_doc(&meta, &Said::default(), Incoming::Control, Some(&salt));
        let aid = presence_aid(&salt, "codex", "alice@example.com").unwrap();
        assert_eq!(d.str("aid").as_deref(), Some(aid.as_str()));
        assert!(!crate::py::json::dumps(&crate::py::obj::V::Dict(d), crate::py::json::LINE).contains("example.com"));
        assert_eq!((short_name("工作"), short_name("@x"), short_name("")), ("工作", "@x", ""));
        // 多账号协作：领队、队员都写 swarm；队员这一轮怎么样了写 turn（只看的也给），通知里的话、会话记录的编号不出这台机器
        let d = dir_doc(&meta, &Said::default(), Incoming::View, None);
        assert!(d.get("swarm").is_none() && d.get("turn").is_none(), "不在协作里：都不写");
        let id = "0123456789abcdef";
        let lead = Meta { swarm: SwarmTag::parse(&format!("{id}:lead")), ..meta.clone() };
        let d = dir_doc(&lead, &Said::default(), Incoming::View, None);
        assert_eq!(SwarmTag::from_dict(&d.dict("swarm").unwrap()), lead.swarm);
        assert!(d.dict("swarm").unwrap().get("name").is_none());
        let worker = Meta { swarm: SwarmTag::parse(&format!("{id}:worker:w1")), ..meta.clone() };
        let turn = Turn {
            seq: 3,
            reference: "sess-1".into(),
            why: "额度用完了：Claude AI usage limit reached".into(),
            limit: true,
            code: Some(0),
            ..Turn::new("failed")
        };
        let d = dir_doc(&worker, &Said { turn: Some(turn.clone()), ..Said::default() }, Incoming::View, None);
        assert_eq!(d.dict("swarm").unwrap().str("name").as_deref(), Some("w1"));
        let wire = d.dict("turn").unwrap();
        assert_eq!(wire.keys().iter().map(|k| k.to_string()).collect::<Vec<_>>(), ["state", "at", "limit", "code"]);
        let back = Turn::from_dict(&wire).unwrap();
        assert_eq!((back.state, back.at, back.limit, back.code), ("failed", turn.at, true, Some(0)));
        assert!(back.why.is_empty() && back.reference.is_empty() && back.seq == 0);
        // 读的这头：认不出的状态、名字不对的队员都不要
        assert!(Turn::from_dict(&crate::dict! { "state" => "sleeping", "at" => 1.0 }).is_none());
        assert!(SwarmTag::from_dict(&crate::dict! { "id" => id, "role" => "worker", "name" => "W 1" }).is_none());
    }

    #[test]
    fn the_name_on_this_machine_wins() {
        let salt = "cd".repeat(16);
        let aid = aid_of(&salt, "claude", "主力(alice@example.com)").unwrap();
        assert_eq!(aid_of(&salt, "claude", "ALICE@example.com"), Some(aid.clone()), "邮箱不分大小写");
        assert_eq!(aid_of(&salt, "claude", "只有别名"), None);
        let far = |aid: &str, tool: &str| Far {
            sid: "0123456789abcdef0123456789abcdef".into(),
            pid: "ab".repeat(16),
            peer: "Mac mini".into(),
            tool: tool.into(),
            name: "那边的名字".into(),
            host_name: "那边的名字".into(),
            aid: aid.into(),
            cwd: "~".into(),
            since: 0.0,
            viewers: 0,
            online: true,
            busy: false,
            view_only: false,
            topic: String::new(),
            alias: String::new(),
            rename: false,
            image: false,
            end: false,
            lan: Vec::new(),
            swarm: None,
            turn: None,
            review: None,
            loan: None,
        };
        let names = HashMap::from([(("claude".to_string(), aid.clone()), "这边的名字".to_string())]);
        let mut s = vec![far(&aid, "claude"), far(&aid, "codex"), far("", "claude"), far(&"0".repeat(32), "claude")];
        rename(&mut s, &names);
        let got: Vec<(&str, &str)> = s.iter().map(|f| (f.name.as_str(), f.host_name.as_str())).collect();
        assert_eq!(
            got,
            [
                ("这边的名字", "那边的名字"),
                ("那边的名字", "那边的名字"),
                ("那边的名字", "那边的名字"),
                ("那边的名字", "那边的名字")
            ],
            "只有同一个工具、摘要对得上的才换"
        );
    }
}
