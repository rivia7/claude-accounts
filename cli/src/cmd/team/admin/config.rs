//! Team 的配置整份导出、导入、修改（`cca team export|import|edit`，3.6.14 起；docs/dev/team.md「导出、导入、修改配置」）：管理员把
//! 这个 Team 的配置——账号走哪个节点、别名、锁定别名、安装客户端用的节点、节点的定义——写成一个 JSON 文件，或者照这样一个文件整份换掉
//! （先说清楚改了什么，bash 那边问过同意再换、发布）。文件的样子：
//! ```text
//! {"kind": "cca-team-config", "version": 1 … 10（见下面）,
//!  "team": 导出时 Team 的名字（只给人看：导入时不管，名字照 cca team name 改）,
//!  "accounts": {工具: {邮箱: {"node": 节点, "alias": 别名}}}（值也可以只写节点；账号照文件里的先后，没写别名的照它在这个工具里排
//!   第几编成「Team 的名字-N」（第 3 个是「Team 的名字-3」：挪了位置跟着变；导出时照位置编的不写）；
//!   账号还可以写 "mail_forwarders": [域名…]：单独给这个账号信任的转发中转（3.8.0 起），和 "verify_inbox": 收验证邮件的邮箱（3.8.2 起）：
//!   它在各台设备上用哪个 Gmail 收登录、验证邮件（不一定是它注册用的邮箱，也可以就是）；不写时它自己的邮箱在 inbox_app_passwords 里就用它
//!   自己的，写 false 是不用。这几项按邮箱记，同一个邮箱的 Claude、ChatGPT、Antigravity 账号共用：导出时写在这个邮箱排在最前面的那一行
//!   （工具照 claude、codex、agy 的先后），导入时写在哪一行都行，写了几处要写得一样。version 1 的文件（3.8.0、3.8.1 导出的）里账号写的是
//!   "gmail": 地址、"gmail_password": 应用专用密码，照样认）；ChatGPT（codex）、Antigravity（agy）的账号还可以写 "password": 登录密码
//!   （3.8.9 起，version 3：登录时在账号专属的 Chrome 里自动填，见 team/admin/password.rs；按工具记，同一个邮箱的两种账号各写各的；
//!   Claude 的登录不用密码，Claude 账号不写）；"ios_device": 在哪台 iPhone 上登录（4.1.11 起，version 5：Swipt 里的设备名，见
//!   team/admin/ios.rs；和 mail_forwarders 一样按邮箱记、写一处，"" 是没指定）,
//!  "default_verify_inbox": 默认的收验证邮件的邮箱（没写 verify_inbox 的账号都用它，自己的邮箱在 inbox_app_passwords 里的除外；账号里写 false 是
//!   连默认的也不用。没设时没有这一项）,
//!  "inbox_app_passwords": {收验证邮件的邮箱: 应用专用密码}（一个邮箱一个密码，几个账号共用一个邮箱也只写一次；只列默认的和有账号用的）,
//!  （这两项 version 8、4.1.18 起叫这两个名字。以前叫 verify_inbox（4.1.17，version 7）、verify_inboxes（3.8.2 起，version 2）：只差一个词尾，一个是
//!   地址、一个是密码，挨着写容易看混。以前的文件照样认，导出时不写了）,
//!  "alias_lock": true | false, "install_node": 节点（没指定是 ""）,
//!  "mail_forwarders": [域名…]（Team 给的每个账号都信任的转发中转，不安全：没设时没有这一项；导入时没写就是不信任）,
//!  "nodes": {"group": 策略组, "proxies": [节点定义…]} | null,
//!  "relay": {"nodes": [{"name": 节点, "kind": "proxy" | "cf"}…], "via": [要经中转的节点…]}（代理中转，version 4，见 team/admin/relay.rs：没有
//!   中转时没有这一项，导入时没写就是不用中转；没写 via 是除了中转都要）,
//!  "ios_login": {"ssh": 手机接着的那台 Mac（[用户@]主机[:端口]）, "config_home": 它上面的 Swipt 配置目录（能写 *）,
//!   "ssh_key": 连它用的 SSH 私钥（-----BEGIN OPENSSH PRIVATE KEY----- 那一整段，直接换着行贴进引号里也行；以前写的是它在各台设备上的哪里，照样认）,
//!   "known_hosts": 那台 Mac 的主机密钥（ssh-ed25519 AAAA…：各台设备连它时只认这一把，也记进自己的 known_hosts；没写的话第一次连上时各自记下）,
//!   "resolver": 设备解析程序在各台设备上的哪里, "resolver_over_ssh": true（设备解析程序就在手机接着的那台 Mac 上，resolver 是那里的路径：各台设备
//!   经 SSH 用它，不用各自装；要和 ssh、resolver 一起写）, "hub_port": 那台 Mac 上 Device Hub 的端口, "hub_token_file": 那台 Mac 上放它的令牌的文件,
//!   "auto": false（没写 --ios 时不走手机）}（怎么连登录用的 iPhone：version 5 只有前两项；resolver_over_ssh 是 version 10；私钥本身、known_hosts 是
//!   version 9，4.1.19 起；别的几项是 version 6，4.1.13 起。没设的不写，都没设时没有这一项，导入时没写就是没指定）}
//! ```
//! 节点的定义带着密钥（密码、uuid），inbox_app_passwords 是应用专用密码，password 是账号的登录密码，ssh_key 是能登录那台 Mac 的私钥：文件只给自己读写
//! （600），和根密钥一样当密码保管。导出时用得着哪一版就写哪一版（设备解析程序在手机接着的那台 Mac 上是 10，带着 SSH 私钥、主机密钥是 9，有收验证
//! 邮件的邮箱是 8，iPhone 怎么连写了 4.1.13 才有的几项是 6，指定了 iPhone 是 5，有代理中转是 4，有登录密码是 3，都没有还写 1）：没用新写法的 Team
//! 导出的文件，旧版本的 cca 照样能导入。设备、每台设备能用哪些账号不在里面（它们是这个 Team 自己的：导到别的 Team 里没有意义），导入时照旧。写错了的、
//! 不认得的项都不导（说出是哪几处），免得改动悄悄丢了

use super::ios::{doc_ios, put_ios, TeamIos};
use super::password::{doc_login_passwords, put_passwords, pw_ok, sort_pws, LoginPw, PW_MAX};
use super::relay::{relay_in_file, TeamRelay};
use super::{admin_of, admin_save, alias_plan, default_aliases, fail, put_forwarders, settle};
use crate::cmd::login::ios::device_problem;
use crate::cmd::login::ios_host::{team_problem, KEYS, OVER_SSH};
use crate::cmd::login::ios_ssh::{HostKey, Key};
use crate::cmd::mail::{doc_mail_accounts, fwd_norm, gmail_pw_ok, team_fwd_check, FwdSet, Gmail, TeamMail, FWD_MAX, MAIL_ADDR_RE};
use crate::core::model::cfg_load;
use crate::core::policy::{alias_ok, fill_problems, in_nodes, team_default_alias};
use crate::core::team::{team_path, Team};
use crate::core::tool::tools;
use crate::py::fs::{read_text, save_json};
use crate::py::hash::sha256_hex;
use crate::py::obj::{str_list, Dict, List, V};
use crate::py::{json, path, text, uni, R};
use crate::{dict, out};

/// 导出的文件开头的 kind
const KIND: &str = "cca-team-config";
/// 认得的最高的 version：2 是有 verify_inboxes 的（3.8.2 起），3 是账号里能写 password 的（3.8.9 起），4 是有 relay（代理中转）的，5 是能指定
/// iPhone（ios_login、账号里的 ios_device）的（4.1.11 起），6 是 ios_login 里除了 ssh、config_home 还能写别的几项的（4.1.13 起），7 是最外层能写
/// verify_inbox（默认的收验证邮件的邮箱）的（4.1.17 起），8 是最外层这两项换了名字的（4.1.18 起，见 INBOX_KEYS），9 是 ios_login 里能写 SSH 私钥本身、
/// known_hosts 的（4.1.19 起），10 是 ios_login 里能写 resolver_over_ssh 的。导出时写用得着的最低的那一版
const VERSION: i64 = 10;
/// 最外层的两项：默认的收验证邮件的邮箱，{收验证邮件的邮箱: 应用专用密码}
const INBOX_KEYS: (&str, &str) = ("default_verify_inbox", "inbox_app_passwords");
/// 它们在 version 7 以前的名字
const INBOX_KEYS_OLD: (&str, &str) = ("verify_inbox", "verify_inboxes");
/// cca team edit 改的那一份：Team 的目录里（只给自己读写，cca 启动的 Claude Code 读不到，cca restore 的备份不带它），改完就删
const EDIT_FILE: &str = "edit.json";
/// 列改动时一种最多列几个（多了说「等 N 个」）
const LIST_MAX: usize = 6;
/// 文件不对时最多说几处
const PROBLEMS_MAX: usize = 8;
const ALIAS_RULE: &str = "别名不能是空的，不能有空格、引号、括号、反斜杠或 @，最多 12 个汉字或 24 个字母";
const USAGE: &str =
    "用法: py team-config export Team 文件 [--force] | export Team --edit | check Team 文件 [--base 摘要] | testconfig 文件 | apply Team 文件 [--sha 校验和] [--fwd 摘要]";

/// 文件里的配置（查过、规整过）
struct Parsed {
    /// {工具: {邮箱: 节点}}：邮箱小写，照文件里的先后
    accounts: Dict,
    /// {工具: {邮箱: 别名}}：文件里写了别名的
    aliases: Dict,
    alias_lock: bool,
    install_node: String,
    /// 给每个 Claude 账号信任的转发中转（规整过的；没写是空的）
    mail_forwarders: Vec<String>,
    /// 单独给 Claude 账号的 [(邮箱, 名单)]（规整过的，名单不是空的）
    account_forwarders: Vec<(String, Vec<String>)>,
    /// 收登录邮件的 Gmail：默认的、单独给账号的、说了不用的（一个收件邮箱只有一个应用专用密码）
    mail: TeamMail,
    /// 给 ChatGPT、Antigravity 账号设的登录密码 [(工具, 邮箱, 密码)]（照工具、邮箱排好）
    login_passwords: Vec<LoginPw>,
    /// {"group", "proxies"} | null
    nodes: V,
    /// 代理中转（没写是空的）
    relay: TeamRelay,
    /// 在哪台 iPhone 上登录（没写是空的；账号照邮箱排好）
    ios: TeamIos,
}

/// py team-config export Team 文件 [--force] | export Team --edit | check Team 文件 [--base 摘要] | testconfig 文件 | apply Team 文件 [--sha 校验和] [--fwd 摘要]。
/// 原因码：no_team、not_admin、usage、file（写不了、读不了、内容不对：原因里一一说出来；apply 时文件和确认时的不一样了）、consent（apply 时信任的转发中转
/// 比现在宽了，--fwd 却对不上）、server、publish（apply 发布没成：配置已经换了，照 cca team publish 再发）
pub fn cmd_team_config(args: &[String]) -> R<()> {
    match args.first().map(|s| s.as_str()) {
        Some("export") => export(&args[1..]),
        Some("check") => check(&args[1..]),
        Some("testconfig") => testconfig(&args[1..]),
        Some("apply") => apply(&args[1..]),
        _ => fail("usage", USAGE),
    }
}

/// export：把这个 Team 的配置写进文件（600；--edit 是 Team 的目录里给 cca team edit 改的那一份，原来有就换掉）。文件已经有了不覆盖，
/// 除非 --force（App 的保存面板问过了）。stdout 一行一项：文件的路径、Team 的编号、名字、几个账号、几个节点、配置的摘要（check 的 --base）
fn export(args: &[String]) -> R<()> {
    let (sel, dest, force) = match args {
        [s, flag] if flag == "--edit" => (s, None, true),
        [s, f] => (s, Some(f), false),
        [s, f, flag] if flag == "--force" => (s, Some(f), true),
        _ => return fail("usage", "用法: cca team export Team 文件 [--force]"),
    };
    let (t, a, _lk) = admin_of(sel)?;
    let file = match dest {
        None => team_path(&t.id, EDIT_FILE),
        Some(f) => {
            let file = path::abspath(&path::expanduser(f));
            let dir = path::dirname(&file);
            if path::isdir(&file) {
                return fail("file", &format!("「{file}」是一个文件夹：写一个文件名"));
            }
            if path::lexists(&file) && !force {
                return fail("file", &format!("「{file}」已经有了：换一个文件名，或者加 --force 覆盖它"));
            }
            if !path::isdir(&dir) {
                return fail("file", &format!("没有「{dir}」这个文件夹"));
            }
            file
        }
    };
    let doc = export_doc(&t, &a);
    // 不跟着链接写：文件里有节点的密钥，别让放在那里的链接把它引到别处
    if let Err(e) = save_json(&file, &V::Dict(doc.clone()), Some(0o600), false) {
        return fail("file", &format!("写不了「{file}」（{e}）"));
    }
    let accounts: usize = doc.dict("accounts").map_or(0, |m| m.values().iter().filter_map(|x| x.as_dict()).map(|x| x.len()).sum());
    out!("{file}\n{}\n{}\n{accounts}\n{}\n{}", t.id, t.name, proxy_defs(&doc.at("nodes")).len(), config_digest(&a));
    Ok(())
}

/// check：照文件换掉的话会改什么（不改）。stdout 一行一项：Team 的编号、名字、改了几项（0 是一样）、去掉几个账号、文件的 SHA-256（apply 的
/// --sha）、新加和改了的节点定义有几个（不是 0 时 bash 先拿内核校验 testconfig 给的配置）、信任的转发中转比现在宽了时换上以后整份的摘要
/// （apply 的 --fwd：bash 先问 team_forwarders 的同意，范围是它；没宽是 -）和问同意时说的（FwdSet::widen_phrase；没宽是 -），再往下是
/// 给人看的说明，一行一种改动；「! 」开头的是提醒（不算改动）。--base：export 时的摘要，这中间配置在别处改过的话提醒一句（cca team edit 用）
fn check(args: &[String]) -> R<()> {
    let (sel, file, base) = match args {
        [s, f] => (s, f, None),
        [s, f, flag, d] if flag == "--base" => (s, f, Some(d.as_str())),
        _ => return fail("usage", "用法: cca team import Team 文件"),
    };
    let (t, a, _lk) = admin_of(sel)?;
    let (p, sha) = read_parsed(file)?;
    let b = candidate(&a, &p, &t.name);
    let here = cfg_load().ok().and_then(|c| c.list("nodes"));
    let mut ch = changes(&a, &b, &here, &t.name);
    if base.is_some_and(|d| d != config_digest(&a)) {
        ch.lines.push(format!("! 打开以后「{}」的配置在别处改过（App 里、别的命令）：照这份换掉的话，那些改动就没了", t.name));
    }
    let (old_fw, new_fw) = (forwarders(&a), forwarders(&b));
    let (fwd, say) = if old_fw.widens(&new_fw) { (new_fw.token(), old_fw.widen_phrase(&new_fw)) } else { ("-".into(), "-".into()) };
    out!("{}\n{}\n{}\n{}\n{sha}\n{}\n{fwd}\n{say}", t.id, t.name, ch.count, ch.removed, ch.defs);
    for l in &ch.lines {
        out!("{l}");
    }
    Ok(())
}

/// testconfig：拿文件里全部的节点定义拼一份内核的最小配置（和 node-testconfig 一个样子：不监听端口、全都 REJECT），bash 拿内核 -t 校验
/// （和 cca team node add 一样：内核认不出的节点发出去，各台设备的路由器、内置代理整份配置都载不进去）。一起校验：dialer-proxy 连着的也在里面。
/// stdout 有节点的密钥：bash 写进只有自己能读的临时目录
fn testconfig(args: &[String]) -> R<()> {
    let [file] = args else { return fail("usage", USAGE) };
    let (p, _) = read_parsed(file)?;
    let px = p.nodes.as_dict().map_or(V::None, |n| n.at("proxies"));
    let names: Vec<V> = proxy_defs(&p.nodes).into_iter().map(|(n, _)| V::from(n.as_str())).collect();
    if names.is_empty() {
        return fail("usage", "这份配置里没有节点的定义");
    }
    let cfg = dict! {
        "allow-lan" => false, "bind-address" => "127.0.0.1", "mode" => "rule", "log-level" => "silent",
        "proxies" => px,
        "proxy-groups" => List::from_vec(vec![V::Dict(dict! { "name" => "CCA-TEST", "type" => "select", "proxies" => List::from_vec(names) })]),
        "rules" => List::from_vec(vec![V::from("MATCH,REJECT")]),
    };
    out!("{}", json::dumps(&V::Dict(cfg), json::LINE));
    Ok(())
}

/// apply：照文件整份换掉这个 Team 的配置，再发布（接上了服务器才发）。--sha：check 时文件的 SHA-256（问过同意的是那一份：中间改过了不换）。
/// --fwd：信任的转发中转比现在宽了时，同意过的换上以后整份的摘要（在锁里照现在的再算一遍：宽了而对不上就不换）。stdout：存上了几台的配置
fn apply(args: &[String]) -> R<()> {
    let [sel, file, flags @ ..] = args else { return fail("usage", "用法: cca team import Team 文件") };
    let (mut want, mut fwd_ok) = (None, None);
    for pair in flags.chunks(2) {
        match pair {
            [k, v] if k == "--sha" => want = Some(v.as_str()),
            [k, v] if k == "--fwd" => fwd_ok = Some(v.as_str()),
            _ => return fail("usage", "用法: cca team import Team 文件"),
        }
    }
    let (t, a, _lk) = admin_of(sel)?;
    let (p, sha) = read_parsed(file)?;
    if want.is_some_and(|h| h != sha) {
        return fail("file", &format!("「{}」在确认以后又改过了：没有换，重新导入一次", path::abspath(&path::expanduser(file))));
    }
    let b = candidate(&a, &p, &t.name);
    let new_fw = forwarders(&b);
    if forwarders(&a).widens(&new_fw) && fwd_ok != Some(new_fw.token().as_str()) {
        return fail("consent", "这份配置让信任的转发中转比现在宽了，要先同意（也可能刚在别处改过）：重新导入一次，会先问你");
    }
    a.set("config", b.at("config"));
    a.pop("alias_n");
    admin_save(&t.id, &a)?;
    let stored = if t.attached() { settle(&t, &a, None)? } else { 0 };
    out!("{stored}");
    Ok(())
}

/// 配置的摘要（只用来看中间有没有在别处改过）
fn config_digest(a: &Dict) -> String {
    sha256_hex(json::dumps(&a.at("config"), json::Fmt::new().compact().sort_keys()))[..16].to_string()
}

/// 这份 admin.json（原来的，或者 candidate 算的）的配置信任的转发中转
fn forwarders(a: &Dict) -> FwdSet {
    FwdSet::of(&a.dict("config").unwrap_or_default())
}

/// 导出的内容：各工具都列出来（没有账号的是 {}，照着加就行），每个账号带着别名，照位置编的不写（export_accounts）
fn export_doc(t: &Team, a: &Dict) -> Dict {
    let config = a.dict("config").unwrap_or_default();
    let (accounts, inboxes) = export_accounts(&config, &alias_plan(a, &t.name).by_tool, &t.name);
    let fw = FwdSet::of(&config);
    let relay = TeamRelay::of(&config);
    let ios = doc_ios(&config);
    let inbox = TeamMail::of(&config).default.map(|g| g.user);
    // 写用得着的最低的那一版（设备解析程序在手机接着的那台 Mac 上才写 10，带着 SSH 私钥、主机密钥才写 9，有收验证邮件的邮箱才写 8，iPhone 怎么连写了
    // 别的几项才写 6，指定了 iPhone 才写 5，有代理中转才写 4，有登录密码才写 3）：没用新写法的 Team 导出的文件，旧版本的 cca 照样能导入
    let version: i64 = if ios.over_ssh {
        10
    } else if !ios.creds.is_empty() {
        9
    } else if !inboxes.is_empty() {
        8
    } else if ios.beyond_ssh() {
        6
    } else if !ios.is_empty() {
        5
    } else if !relay.nodes.is_empty() {
        4
    } else if !doc_login_passwords(&config).is_empty() {
        3
    } else {
        1
    };
    let doc = dict! { "kind" => KIND, "version" => version, "team" => t.name.as_str(), "accounts" => accounts };
    if let Some(u) = inbox {
        doc.set(INBOX_KEYS.0, u.as_str());
    }
    if !inboxes.is_empty() {
        doc.set(INBOX_KEYS.1, inboxes);
    }
    doc.set("alias_lock", matches!(config.get("alias_lock"), Some(V::Bool(true))));
    doc.set("install_node", config.str("install_node").map_or(String::new(), |n| n.to_string()));
    // 设了才写：没设的 Team 导出的文件，旧版本的 cca 照样能导入
    if !fw.team.is_empty() {
        doc.set("mail_forwarders", str_list(&fw.team));
    }
    doc.set("nodes", config.get("nodes").filter(|n| n.as_dict().is_some()).unwrap_or(V::None));
    relay.put(&doc);
    if ios.has_host() {
        let host = Dict::new();
        ios.put_host(&host);
        // 文件里私钥就写在 ssh_key（发给设备的那一份里另用一个键：ios_ssh.rs 的 Creds）
        if let Some(k) = &ios.creds.key {
            host.set("ssh_key", k.text());
        }
        if let Some(k) = &ios.creds.known {
            host.set("known_hosts", k.line());
        }
        doc.set("ios_login", host);
    }
    doc
}

/// 导出的账号（{工具: {邮箱: {"node", "alias"?, …}}}，names：{工具: {邮箱: 别名}}）和收验证邮件的邮箱（{邮箱: 应用专用密码}）。
/// 照位置编的别名（这个工具里第 N 个账号叫「Team 的名字-N」，team 是这个 Team 的名字）不写：导入时没写别名的照位置编，原样导回去
/// 还是它，改的时候插进、去掉、挪动了账号，后面的跟着重新编号。
/// 单独给账号的那几项按邮箱记，写在这个邮箱排在最前面的那一行（同一个邮箱的几种账号共用，写一处）。收验证邮件的邮箱：用默认的、用自己的
/// 邮箱的不写（自己的导入时照 inbox_app_passwords 认出来），不用的有默认的时写 false；它自己的邮箱在那里面（是别的账号的收件邮箱）、它却
/// 不用自己的，用默认的写默认的那个、都不用的写 false（不然导入时会当成它用自己的）。
/// 一个收件邮箱只写一个应用专用密码：默认的先写，再照账号的先后取先用它的那个账号的（以前的版本里几个账号可能各存了一个不一样的：导入回去就都是
/// 这一个）
fn export_accounts(config: &Dict, names: &Dict, team: &str) -> (Dict, Dict) {
    let all = config.dict("accounts").unwrap_or_default();
    let (fw, gm, pws, ios) = (FwdSet::of(config), TeamMail::of(config), doc_login_passwords(config), doc_ios(config));
    let inboxes = Dict::new();
    if let Some(g) = &gm.default {
        inboxes.set(g.user.as_str(), g.password.as_str());
    }
    for tool in tools().iter() {
        for e in all.dict(tool.name).map(|m| m.keys()).unwrap_or_default() {
            if let Some(g) = gm.own(&e).filter(|g| !inboxes.has(&g.user)) {
                inboxes.set(g.user.as_str(), g.password.as_str());
            }
        }
    }
    let accounts = Dict::new();
    let mut said: Vec<String> = Vec::new();
    for tool in tools().iter() {
        let (m, n, rows) = (all.dict(tool.name).unwrap_or_default(), names.dict(tool.name).unwrap_or_default(), Dict::new());
        for (i, (e, node)) in m.items().into_iter().enumerate() {
            let row = dict! { "node" => node };
            if let Some(x) = n.get(&e).filter(|x| x.as_str() != Some(pos_alias(team, i).as_str())) {
                row.set("alias", x);
            }
            let first = !said.iter().any(|x| x == &*e);
            if first {
                said.push(e.to_string());
                // 单独给这个账号的转发中转：设了才写（和最外层的 mail_forwarders 一样：没设的 Team 导出的文件，旧版本照样能导入）
                if !fw.own(&e).is_empty() {
                    row.set("mail_forwarders", str_list(fw.own(&e)));
                }
                // 收验证邮件的邮箱（cca team mail）：不写就认得出来的不写（parse 照同样的规矩认），应用专用密码在最外层的 inbox_app_passwords 里
                let unsaid = if inboxes.has(&e) { Some(&*e) } else { gm.default.as_ref().map(|g| g.user.as_str()) };
                match gm.given(&e).map(|g| g.user.as_str()) {
                    x if x == unsaid => {}
                    Some(u) => row.set("verify_inbox", u),
                    None => row.set("verify_inbox", false),
                }
                // 在哪台 iPhone 上登录（cca team ios）：指定了才写
                if let Some(d) = ios.device(&e) {
                    row.set("ios_device", d);
                }
            }
            // 登录密码按工具记：每一行写自己的
            if let Some((_, _, p)) = pws.iter().find(|(x, y, _)| *x == tool.name && **y == *e) {
                row.set("password", p.as_str());
            }
            rows.set(&*e, row);
        }
        accounts.set(tool.name, rows);
    }
    (accounts, inboxes)
}

/// 读文件、查一遍；不对时 fail("file")，原因里一处处说（最多 PROBLEMS_MAX 处）。连同文件的 SHA-256
fn read_parsed(file: &str) -> R<(Parsed, String)> {
    let f = path::abspath(&path::expanduser(file));
    let Ok(text) = read_text(&f) else { return fail("file", &format!("读不了「{f}」")) };
    // 私钥整段贴进引号里、中间直接换行的也认。没有私钥的照严的来：漏了引号时说得准是哪一行
    let loads = if text.contains("PRIVATE KEY-----") { json::loads_loose } else { json::loads };
    let doc = match loads(&text) {
        Ok(v) => v,
        Err(e) => return fail("file", &format!("「{f}」不是合法的 JSON（{e}）")),
    };
    let errs = match parse(&doc) {
        Ok(p) => return Ok((p, sha256_hex(text.as_bytes()))),
        Err(errs) => errs,
    };
    let more = errs.len().saturating_sub(PROBLEMS_MAX);
    let mut why = errs.into_iter().take(PROBLEMS_MAX).collect::<Vec<_>>().join("；");
    if more > 0 {
        why += &format!("；还有 {more} 处");
    }
    fail("file", &format!("「{f}」里有不对的地方：{why}"))
}

fn email_ok(e: &str) -> bool {
    e.contains('@') && !e.starts_with('@') && !e.ends_with('@') && !e.chars().any(|c| c.is_whitespace() || c.is_control())
}

/// 查文件的内容，规整（邮箱小写、去掉首尾空格）；不对的地方一处一句
fn parse(doc: &V) -> Result<Parsed, Vec<String>> {
    let Some(d) = doc.as_dict() else { return Err(vec!["不是 JSON 对象".into()]) };
    if d.str("kind").as_deref() != Some(KIND) {
        return Err(vec![format!("不是 cca team export 导出的 Team 配置（开头要有 \"kind\": \"{KIND}\"）")]);
    }
    // version 2 起账号里写 verify_inbox、应用专用密码集中在 verify_inboxes；1 是账号里的 gmail、gmail_password。3 起账号里还能写 password，
    // 4 起还能写 relay，5 起还能写 ios_login 和账号里的 ios_device，6 起 ios_login 里还能写别的几项，7 起最外层还能写 verify_inbox（默认的），
    // 8 起最外层的这两项换了名字（INBOX_KEYS），9 起 ios_login 里能写 SSH 私钥本身、known_hosts，10 起还能写 resolver_over_ssh
    let version = match d.get("version") {
        Some(V::Int(n)) if (1..=VERSION).contains(&n) => n,
        Some(V::Int(n)) if n > VERSION => {
            return Err(vec![format!("这份配置是新版本的 cca 导出的（version {n}）：先更新 cca（cca update）")])
        }
        _ => return Err(vec![format!("version 应该是 1 到 {VERSION} 的整数")]),
    };
    let mut errs: Vec<String> = Vec::new();
    // 收验证邮件的邮箱照现在的名字写、version 却不到 8 的，多半是忘了改 version：只说这一句，别的照 version 8 查（不然又会叫人写以前的名字）
    let early: Vec<&str> = [INBOX_KEYS.0, INBOX_KEYS.1].into_iter().filter(|k| version < 8 && d.has(k)).collect();
    if !early.is_empty() {
        errs.push(format!("{} 是 version 8 的写法（4.1.18 起）：version 写 8", early.join("、")));
    }
    let n = if early.is_empty() { version } else { 8 };
    let (v2, v3, v4, v5, v7, v8) = (n >= 2, n >= 3, n >= 4, n >= 5, n >= 7, n >= 8);
    const TOP: &[&str] =
        &["kind", "version", "team", "accounts", "alias_lock", "install_node", "mail_forwarders", "nodes", "relay", "ios_login"];
    // 收验证邮件的邮箱那两项在这一版里叫什么（key）、另一套名字（other）。写成以前的名字的说改成什么，值照样往下查：一处写错只说一句
    let (key, other) = if v8 { (INBOX_KEYS, INBOX_KEYS_OLD) } else { (INBOX_KEYS_OLD, INBOX_KEYS) };
    for k in d.keys() {
        if TOP.contains(&&*k) || *k == *key.0 || *k == *key.1 {
            continue;
        }
        errs.push(match [(other.0, key.0), (other.1, key.1)].iter().find(|(old, _)| *k == **old) {
            Some((old, now)) => format!("最外层的 {old} 从 version 8 起叫 {now}：改成它"),
            None => format!(
                "不认得「{k}」（能写的是 accounts、{}、{}、alias_lock、install_node、mail_forwarders、nodes、relay、ios_login）",
                INBOX_KEYS.0, INBOX_KEYS.1
            ),
        });
    }
    let (inboxes, bad_inboxes) = match (d.get(key.1), d.get(other.1)) {
        (None, Some(v)) => inbox_map(Some(v), other.1, v2, &mut errs),
        (v, _) => inbox_map(v, key.1, v2, &mut errs),
    };
    // 收验证邮件的邮箱（最外层的、账号里的一样写）→ 规整过的地址；不像地址、没写它的应用专用密码的说清楚（密码写得不对的上面说过了）
    let inbox_addr = |x: &V, s: &str| {
        let addr = text::strip(s).to_lowercase();
        if !MAIL_ADDR_RE.matches(&addr) {
            Err(format!("{} 不像邮箱地址", x.py_repr()))
        } else if !inboxes.iter().any(|(a, _)| *a == addr) && !bad_inboxes.contains(&addr) {
            Err(format!("{addr} 没写在 {} 里（那里写它的应用专用密码）", key.1))
        } else {
            Ok(addr)
        }
    };
    // 默认的那个：写 ""、false 是没有
    let default_inbox = match d.get(key.0).or_else(|| d.get(other.0)) {
        None | Some(V::None | V::Bool(false)) => None,
        Some(_) if !v7 => {
            errs.push(format!("最外层的 {}（默认的收验证邮件的邮箱）是 version 7 的写法（4.1.17 起）：version 写 7", key.0));
            None
        }
        Some(V::Str(s)) if text::strip(&s).is_empty() => None,
        Some(x) => match x.as_str().map(|s| inbox_addr(&x, s)) {
            Some(Ok(addr)) => Some(addr),
            Some(Err(e)) => {
                errs.push(format!("最外层的 {} {e}", key.0));
                None
            }
            None => {
                errs.push(format!("最外层的 {} 应该是默认的收验证邮件的邮箱（没有就不写）", key.0));
                None
            }
        },
    };
    let (accounts, aliases) = (Dict::new(), Dict::new());
    let mut account_forwarders: Vec<(String, Vec<String>)> = Vec::new();
    let mut account_gmail: Vec<(String, Gmail)> = Vec::new();
    let mut login_passwords: Vec<LoginPw> = Vec::new();
    // 单独给账号的那几项写在了哪个工具的那一行、写的是什么（按邮箱记：同一个邮箱写了几处要写得一样）
    let mut fwd_at: Vec<(String, &str, Vec<String>)> = Vec::new();
    let mut gm_at: Vec<(String, &str, Gmail)> = Vec::new();
    let mut inbox_at: Vec<(String, &str, Option<String>)> = Vec::new();
    let mut phone_at: Vec<(String, &str, String)> = Vec::new();
    let differs = |place: &str, what: &str, at: &str| {
        format!("{place}：{what}和 {at} 的那一行写的不一样（按邮箱记，同一个邮箱的几种账号共用一份：写成一样的，或者只写一处）")
    };
    match d.get("accounts") {
        Some(V::Dict(m)) => {
            for (tool, v) in m.items() {
                let Some(t) = tools().iter().find(|t| t.name == &*tool) else {
                    let known: Vec<&str> = tools().iter().map(|t| t.name).collect();
                    errs.push(format!("accounts 里的「{tool}」不是工具（能写的是 {}）", known.join("、")));
                    continue;
                };
                let Some(v) = v.as_dict() else {
                    errs.push(format!("accounts.{tool} 应该是 {{邮箱: 节点或者 {{\"node\": …, \"alias\": …}}}}"));
                    continue;
                };
                let (nodes, names) = (Dict::new(), Dict::new());
                for (raw, x) in v.items() {
                    let email = raw.trim().to_lowercase();
                    let place = format!("{} 的 {raw}", t.label);
                    if !email_ok(&email) {
                        errs.push(format!("{place}：不是邮箱"));
                        continue;
                    }
                    if nodes.has(&email) {
                        errs.push(format!("{place}：写了两次"));
                        continue;
                    }
                    let (node, alias, fwd, gm, inbox, phone, pw) = match &x {
                        V::Str(s) => (s.trim().to_string(), None, None, (None, None), None, None, None),
                        V::Dict(o) => {
                            // 单独给这个账号信任的转发中转、收验证邮件的邮箱：三种工具都有登录邮件；按邮箱记，同一个邮箱写了几处要写得一样。
                            // 登录密码（version 3）只有登录用密码的工具（Tool::pw_host）有，按工具记
                            let mut row: Vec<&str> = if v2 {
                                vec!["node", "alias", "mail_forwarders", "verify_inbox"]
                            } else {
                                vec!["node", "alias", "mail_forwarders", "gmail", "gmail_password"]
                            };
                            if v5 {
                                row.push("ios_device");
                            }
                            let pw_here = v3 && !t.pw_host.is_empty();
                            if pw_here {
                                row.push("password");
                            }
                            for k in o.keys().iter().filter(|k| !row.contains(&&***k)) {
                                errs.push(match &**k {
                                    "gmail" | "gmail_password" => format!(
                                        "{place}：version 2 起不写 {k}：收验证邮件的邮箱写 verify_inbox，应用专用密码写在最外层的 {} 里",
                                        key.1
                                    ),
                                    "verify_inbox" => format!(
                                        "{place}：version 1 里不写 verify_inbox：version 写 8，应用专用密码写在最外层的 {} 里",
                                        INBOX_KEYS.1
                                    ),
                                    "password" if t.pw_host.is_empty() => {
                                        format!("{place}：{} 账号的登录不用密码（登录邮件里的链接），不写 password", t.label)
                                    }
                                    "password" => format!("{place}：password 是 version 3 的写法（3.8.9 起）：version 写 3"),
                                    "ios_device" => {
                                        format!("{place}：ios_device 是 version 5 的写法（4.1.11 起）：version 写 5")
                                    }
                                    _ => format!("{place}：不认得「{k}」（能写的是 {}）", row.join("、")),
                                });
                            }
                            let some = |k: &str| o.get(k).filter(|x| !x.is_none());
                            let gm = if v2 { (None, None) } else { (some("gmail"), some("gmail_password")) };
                            let node = o.str("node").map_or(String::new(), |n| n.trim().to_string());
                            let pw = some("password").filter(|_| pw_here);
                            let (inbox, phone) = (some("verify_inbox").filter(|_| v2), some("ios_device").filter(|_| v5));
                            (node, some("alias"), some("mail_forwarders"), gm, inbox, phone, pw)
                        }
                        _ => {
                            errs.push(format!("{place}：应该写节点的名字，或者 {{\"node\": 节点, \"alias\": 别名}}"));
                            continue;
                        }
                    };
                    if node.is_empty() || node.chars().any(char::is_control) {
                        errs.push(format!("{place}：没写走哪个节点（node）"));
                        continue;
                    }
                    if node == "-" {
                        errs.push(format!("{place}：节点不能写 -（不要这个账号就把这一行删掉）"));
                        continue;
                    }
                    if let Some(a) = alias {
                        if !alias_ok(&a) {
                            errs.push(format!("{place}：别名 {} 不行（{ALIAS_RULE}）", a.py_repr()));
                            continue;
                        }
                        let a = a.py_str();
                        if let Some((other, _)) = names.items().into_iter().find(|(_, x)| x.as_str() == Some(a.as_str())) {
                            errs.push(format!("{} 里 {other} 和 {email} 都叫「{a}」", t.label));
                            continue;
                        }
                        names.set(email.as_str(), a.as_str());
                    }
                    match fwd.map(|f| fwd_list(&f)) {
                        Some(Err(es)) => {
                            errs.extend(es.into_iter().map(|e| format!("{place}：{e}")));
                            continue;
                        }
                        Some(Ok(l)) => {
                            let prev = fwd_at.iter().find(|(e, _, _)| *e == email).map(|(_, at, w)| (*at, w.clone()));
                            match prev {
                                Some((_, w)) if w == l => {}
                                Some((at, _)) => {
                                    errs.push(differs(&place, "mail_forwarders ", at));
                                    continue;
                                }
                                None => {
                                    if !l.is_empty() {
                                        account_forwarders.push((email.clone(), l.clone()));
                                    }
                                    fwd_at.push((email.clone(), t.label, l));
                                }
                            }
                        }
                        None => {}
                    }
                    match gmail_row(gm.0, gm.1) {
                        Err(e) => {
                            errs.push(format!("{place}：{e}"));
                            continue;
                        }
                        Ok(Some(g)) => {
                            let prev = gm_at.iter().find(|(e, _, _)| *e == email).map(|(_, at, w)| (*at, w.clone()));
                            match prev {
                                Some((_, w)) if w == g => {}
                                Some((at, _)) => {
                                    errs.push(differs(&place, "gmail、gmail_password ", at));
                                    continue;
                                }
                                None => {
                                    gm_at.push((email.clone(), t.label, g.clone()));
                                    account_gmail.push((email.clone(), g));
                                }
                            }
                        }
                        Ok(None) => {}
                    }
                    if let Some(x) = inbox {
                        let want = match &x {
                            V::Bool(false) => Ok(None),
                            V::Str(s) => inbox_addr(&x, s).map(Some).map_err(|e| format!("{place}：verify_inbox {e}")),
                            _ => Err(format!("{place}：verify_inbox 应该是收验证邮件的邮箱（不用就写 false）")),
                        };
                        let w = match want {
                            Ok(w) => w,
                            Err(e) => {
                                errs.push(e);
                                continue;
                            }
                        };
                        let prev = inbox_at.iter().find(|(e, _, _)| *e == email).map(|(_, at, p)| (*at, p.clone()));
                        match prev {
                            Some((_, p)) if p == w => {}
                            Some((at, _)) => {
                                errs.push(differs(&place, "verify_inbox ", at));
                                continue;
                            }
                            None => inbox_at.push((email.clone(), t.label, w)),
                        }
                    }
                    // 在哪台 iPhone 上登录：写成 "" 是没指定（照着模板填、还没填的）
                    if let Some(x) = phone {
                        let Some(d) = x.as_str().map(|s| text::strip(s).to_string()) else {
                            errs.push(format!("{place}：ios_device 应该是 Swipt 里的设备名（像 \"iPhone-SE3-1\"；不指定就不写）"));
                            continue;
                        };
                        let why = if d.is_empty() { String::new() } else { device_problem(&d) };
                        if !why.is_empty() {
                            errs.push(format!("{place}：ios_device 不对：{why}"));
                            continue;
                        }
                        let prev = phone_at.iter().find(|(e, _, _)| *e == email).map(|(_, at, p)| (*at, p.clone()));
                        match prev {
                            _ if d.is_empty() => {}
                            Some((_, p)) if p == d => {}
                            Some((at, _)) => {
                                errs.push(differs(&place, "ios_device ", at));
                                continue;
                            }
                            None => phone_at.push((email.clone(), t.label, d)),
                        }
                    }
                    if let Some(p) = pw {
                        match p.as_str().filter(|s| pw_ok(s)) {
                            Some(s) => login_passwords.push((t.name, email.clone(), s.to_string())),
                            None => {
                                errs.push(format!("{place}：password 应该是登录密码（一行字，不能是空的，最长 {PW_MAX} 个字节）"));
                                continue;
                            }
                        }
                    }
                    nodes.set(email.as_str(), node.as_str());
                }
                accounts.set(t.name, nodes);
                if !names.is_empty() {
                    aliases.set(t.name, names);
                }
            }
        }
        None => errs.push("没有 accounts（一个账号都不要时写 \"accounts\": {}）".into()),
        Some(_) => errs.push("accounts 应该是 {工具: {邮箱: …}}".into()),
    }
    // 说了不用的（verify_inbox 写 false：有默认的也不用）
    let off: Vec<String> = inbox_at.iter().filter(|(_, _, w)| w.is_none()).map(|(e, _, _)| e.clone()).collect();
    let gmail = |a: &str| inboxes.iter().find(|(x, _)| x == a).map(|(u, p)| Gmail { user: u.clone(), password: p.clone() });
    if v2 {
        // 每个邮箱用哪个收件邮箱：写了的照写的（false 是不用）；没写的、它自己的邮箱写了应用专用密码就用它自己的，别的用默认的（有的话）
        let mut seen: Vec<String> = Vec::new();
        for tool in tools().iter() {
            for e in accounts.dict(tool.name).map(|m| m.keys()).unwrap_or_default() {
                let e = e.to_string();
                if seen.contains(&e) {
                    continue;
                }
                seen.push(e.clone());
                let addr = match inbox_at.iter().find(|(x, _, _)| *x == e) {
                    Some((_, _, w)) => w.clone(),
                    None => inboxes.iter().any(|(a, _)| *a == e).then(|| e.clone()),
                };
                if let Some(g) = addr.and_then(|a| gmail(&a)) {
                    account_gmail.push((e, g));
                }
            }
        }
    } else {
        // version 1：账号里各写各的，一个收件邮箱却只有一个应用专用密码（现在导出的也只写一个）
        let mut said: Vec<&str> = Vec::new();
        for (i, (e, g)) in account_gmail.iter().enumerate() {
            if said.contains(&g.user.as_str()) {
                continue;
            }
            if let Some((o, _)) = account_gmail[..i].iter().find(|(_, x)| x.user == g.user && x.password != g.password) {
                said.push(&g.user);
                errs.push(format!(
                    "{o}、{e} 收登录邮件的 Gmail 都是 {}，写的应用专用密码不一样（一个邮箱只有一个应用专用密码：写成一样的）",
                    g.user
                ));
            }
        }
    }
    // 写了却没有账号用的收件邮箱：多半是漏写了 verify_inbox（导入时悄悄丢掉的话，改动就丢了）
    let used = |a: &String| default_inbox.as_ref() == Some(a) || account_gmail.iter().any(|(_, g)| g.user == *a);
    let also = if v7 { "" } else { "，version 写 7" };
    for (a, _) in inboxes.iter().filter(|(a, _)| !used(a)) {
        errs.push(format!(
            "{} 里的 {a}：没有账号用它（哪个账号用它，就在那个账号里写 \"verify_inbox\": \"{a}\"；要没写的账号都用它，就在最外层写 \"{}\": \"{a}\"{also}；不要了就删掉这一项）",
            key.1, key.0
        ));
    }
    let alias_lock = match d.get("alias_lock") {
        None | Some(V::None) => false,
        Some(V::Bool(b)) => b,
        Some(_) => {
            errs.push("alias_lock 应该是 true 或者 false".into());
            false
        }
    };
    let nodes = match d.get("nodes") {
        None | Some(V::None) => V::None,
        Some(V::Dict(n)) => {
            for k in n.keys().iter().filter(|k| !["group", "proxies"].contains(&&***k)) {
                errs.push(format!("nodes 里不认得「{k}」（能写的是 group、proxies）"));
            }
            match n.get("proxies") {
                Some(V::List(l)) if l.is_empty() => V::None,
                px => {
                    let probe =
                        V::Dict(dict! { "version" => 1, "group" => n.at("group"), "proxies" => px.clone().unwrap_or(V::None) });
                    let probs = fill_problems(&probe);
                    errs.extend(probs.iter().map(|p| format!("nodes：{p}")));
                    if probs.is_empty() {
                        V::Dict(dict! { "group" => n.at("group"), "proxies" => px.unwrap_or(V::None) })
                    } else {
                        V::None
                    }
                }
            }
        }
        Some(_) => {
            errs.push("nodes 应该是 {\"group\": 策略组, \"proxies\": [节点定义…]}，没有节点写 null".into());
            V::None
        }
    };
    let install_node = match d.get("install_node") {
        None | Some(V::None) => String::new(),
        Some(V::Str(s)) => s.trim().to_string(),
        Some(_) => {
            errs.push("install_node 应该是节点的名字（不指定写 \"\"）".into());
            String::new()
        }
    };
    if !install_node.is_empty() && !proxy_defs(&nodes).iter().any(|(n, _)| *n == install_node) {
        errs.push(format!("install_node「{install_node}」不是 nodes 里定义的节点（安装客户端用的只能是 Team 的节点）"));
    }
    let relay = match d.get("relay") {
        None | Some(V::None) => TeamRelay::default(),
        Some(_) if !v4 => {
            errs.push("relay（代理中转）是 version 4 的写法：version 写 4".into());
            TeamRelay::default()
        }
        Some(r) => relay_in_file(&r, &nodes, &mut errs),
    };
    let mut ios = match d.get("ios_login") {
        None | Some(V::None) => TeamIos::default(),
        Some(_) if !v5 => {
            errs.push("ios_login（在 iPhone 上登录）是 version 5 的写法（4.1.11 起）：version 写 5".into());
            TeamIos::default()
        }
        Some(r) => ios_host_in_file(&r, n, &mut errs),
    };
    ios.devices = phone_at.into_iter().map(|(e, _, d)| (e, d)).collect();
    ios.devices.sort();
    let mail_forwarders = match d.get("mail_forwarders") {
        None => Vec::new(),
        Some(v) => fwd_list(&v).unwrap_or_else(|es| {
            errs.extend(es);
            Vec::new()
        }),
    };
    account_forwarders.sort();
    let mail = TeamMail::new(default_inbox.and_then(|a| gmail(&a)), account_gmail, off);
    sort_pws(&mut login_passwords);
    if errs.is_empty() {
        Ok(Parsed {
            accounts,
            aliases,
            alias_lock,
            install_node,
            mail_forwarders,
            account_forwarders,
            mail,
            login_passwords,
            nodes,
            relay,
            ios,
        })
    } else {
        Err(errs)
    }
}

/// 最外层的 ios_login（version 5；除了 ssh、config_home 的几项是 version 6，私钥本身、known_hosts 是 9，resolver_over_ssh 是 10）：怎么连登录用的
/// iPhone，没写、写成 "" 的是没指定（哪个账号用哪台手机写在账号里）；不对的地方一处一句，不带私钥
fn ios_host_in_file(v: &V, version: i64, errs: &mut Vec<String>) -> TeamIos {
    const LATER: &str = "是 version 9 的写法（4.1.19 起）：version 写 9";
    let mut out = TeamIos::default();
    let Some(m) = v.as_dict() else {
        errs.push("ios_login 应该是 {\"ssh\": 手机接着的那台 Mac, \"config_home\": 它上面的 Swipt 配置目录, …}".into());
        return out;
    };
    for (k, v) in m.items() {
        let k = &*k;
        if k == "devices" {
            // 哪台手机写在账号里（和收验证邮件的邮箱一样）：写在这里的话说清楚写到哪
            errs.push("ios_login 里不写 devices：哪个账号用哪台手机，在那个账号里写 \"ios_device\"".into());
        } else if !["auto", "known_hosts", OVER_SSH].contains(&k) && !KEYS.contains(&k) {
            errs.push(format!("ios_login 里不认得「{k}」（能写的是 {}、known_hosts、{OVER_SSH}、auto）", KEYS.join("、")));
        } else if k == OVER_SSH && version < 10 {
            errs.push(format!("ios_login 的 {k} 是 version 10 的写法：version 写 10"));
        } else if k == "known_hosts" && version < 9 {
            errs.push(format!("ios_login 的 known_hosts {LATER}"));
        } else if version < 6 && !["ssh", "config_home", "known_hosts"].contains(&k) {
            errs.push(format!("ios_login 的 {k} 是 version 6 的写法（4.1.13 起）：version 写 6"));
        } else {
            let said = match (k, &v) {
                (_, V::None) => continue,
                ("auto", V::Bool(on)) => {
                    out.manual = !on;
                    continue;
                }
                (OVER_SSH, V::Bool(on)) => {
                    out.over_ssh = *on;
                    continue;
                }
                ("auto" | OVER_SSH, _) => Err(" true 或者 false"),
                ("hub_port", V::Int(n)) => Ok(n.to_string()),
                ("hub_port", _) => Err("端口（1–65535 的数字）"),
                (_, V::Str(s)) => Ok(text::strip(s).to_string()),
                _ => Err("一行字"),
            };
            match said {
                Ok(s) if s.is_empty() => {}
                // 私钥本身（路径是以前的写法：各台设备自己备着的那把在哪）
                Ok(s) if k == "ssh_key" && !s.starts_with(['/', '~']) => match Key::parse(&s) {
                    Ok(_) if version < 9 => errs.push(format!("ios_login 的 ssh_key 写 SSH 私钥本身{LATER}")),
                    Ok(key) => out.set_key(Some(key)),
                    // 像是贴了一把、却用不了的说为什么；别的（只写了文件名……）说该怎么写
                    Err(why) if s.len() > 40 => errs.push(format!("ios_login 的 ssh_key：{why}")),
                    Err(_) => errs.push(
                        "ios_login 的 ssh_key：写 SSH 私钥本身（-----BEGIN OPENSSH PRIVATE KEY----- 那一整段），或者它在各台设备上的完整路径（/… 或者 ~/…）".into(),
                    ),
                },
                Ok(s) if k == "known_hosts" => match HostKey::parse(&s) {
                    Ok(key) => out.creds.known = Some(key),
                    Err(why) => errs.push(format!("ios_login 的 known_hosts：{why}")),
                },
                Ok(s) => match team_problem(k, &s) {
                    why if why.is_empty() => out.host.set(k, &s),
                    why => errs.push(format!("ios_login 的 {k}：{why}")),
                },
                Err(want) => errs.push(format!("ios_login 的 {k} 应该是{want}，不是 {}", v.py_repr())),
            }
        }
    }
    // 写了、却不对的上面说过了，这里只说没写的
    let unsaid = |k: &str| m.str(k).is_none_or(|s| text::strip(&s).is_empty());
    if out.creds.known.is_some() && unsaid("ssh") {
        errs.push("ios_login 的 known_hosts 要和 ssh 一起写（它是哪台 Mac 的主机密钥）".into());
    }
    if out.over_ssh && (unsaid("ssh") || unsaid("resolver")) {
        errs.push(format!("ios_login 的 {OVER_SSH} 要和 ssh、resolver 一起写（设备解析程序在哪台 Mac 上、它在那里的路径）"));
    }
    out
}

/// 最外层的 inbox_app_passwords（version 7 以前叫 verify_inboxes：name 是文件里写的那个）：{收验证邮件的邮箱: 应用专用密码} →
/// [(地址小写, 密码去掉空白)]，连同写了却不合格的地址（账号里写它时不再说一遍没写）；不对的地方一处一句，不带密码本身
fn inbox_map(v: Option<V>, name: &str, v2: bool, errs: &mut Vec<String>) -> (Vec<(String, String)>, Vec<String>) {
    let (mut ok, mut bad): (Vec<(String, String)>, Vec<String>) = (Vec::new(), Vec::new());
    match v {
        None | Some(V::None) => {}
        Some(_) if !v2 => errs.push(format!(
            "version 1 里不写 {name}：version 写 8，最外层的 {name} 改成 {}，账号里收验证邮件的邮箱写 verify_inbox",
            INBOX_KEYS.1
        )),
        Some(V::Dict(m)) => {
            for (raw, pw) in m.items() {
                let addr = text::strip(&raw).to_lowercase();
                if !MAIL_ADDR_RE.matches(&addr) {
                    errs.push(format!("{name} 里的 {raw}：不像邮箱地址"));
                    continue;
                }
                if ok.iter().any(|(a, _)| *a == addr) || bad.contains(&addr) {
                    errs.push(format!("{name} 里的 {raw}：写了两次"));
                    continue;
                }
                let p: Option<String> = pw.as_str().map(|s| s.chars().filter(|c| !uni::is_space(*c)).collect());
                match p.filter(|p| gmail_pw_ok(p)) {
                    Some(p) => ok.push((addr, p)),
                    None => {
                        errs.push(format!("{name} 里 {raw} 的应用专用密码不对（Gmail 的应用专用密码：16 个字母，空格可以带着）"));
                        bad.push(addr);
                    }
                }
            }
        }
        Some(_) => errs.push(format!("{name} 应该是 {{收验证邮件的邮箱: 应用专用密码}}")),
    }
    (ok, bad)
}

/// 文件里的一份转发中转（最外层的 mail_forwarders、Claude 账号里的 mail_forwarders：域名的列表；null 是没写）→ 规整好的名单（最多 FWD_MAX 个）；
/// 不对的地方一处一句
fn fwd_list(v: &V) -> Result<Vec<String>, Vec<String>> {
    let (mut fw, mut errs) = (Vec::new(), Vec::new());
    match v {
        V::None => {}
        V::List(l) => {
            for x in l.items() {
                match x.as_str().map(team_fwd_check) {
                    Some(Ok(dom)) => fw.push(dom),
                    Some(Err(why)) => errs.push(format!("mail_forwarders：{why}")),
                    None => errs.push(format!("mail_forwarders 里的 {} 不是域名", x.py_repr())),
                }
            }
        }
        _ => errs.push("mail_forwarders 应该是域名的列表（像 [\"relay.example.com\"]；不信任转发中转就不写，或者写 []）".into()),
    }
    let fw = fwd_norm(fw);
    if fw.len() > FWD_MAX {
        errs.push(format!("mail_forwarders 最多 {FWD_MAX} 个（写了 {} 个）", fw.len()));
    }
    if errs.is_empty() {
        Ok(fw)
    } else {
        Err(errs)
    }
}

/// 账号那一项里的 gmail、gmail_password（version 1 的写法；都没写是 None）→ Gmail（地址小写、密码去掉空格）；不对时说哪里不对（不带密码本身）
fn gmail_row(user: Option<V>, pw: Option<V>) -> Result<Option<Gmail>, String> {
    let (user, pw) = match (user, pw) {
        (None, None) => return Ok(None),
        (None, Some(_)) => return Err("写了 gmail_password，没写 gmail（收登录邮件的 Gmail 地址）".into()),
        (Some(_), None) => return Err("写了 gmail，没写 gmail_password（这个 Gmail 的应用专用密码）".into()),
        (Some(u), Some(p)) => (u, p),
    };
    let Some(addr) = user.as_str().map(|s| text::strip(s).to_lowercase()).filter(|s| MAIL_ADDR_RE.matches(s)) else {
        return Err(format!("gmail {} 不像邮箱地址", user.py_repr()));
    };
    let password: Option<String> = pw.as_str().map(|s| s.chars().filter(|c| !uni::is_space(*c)).collect());
    match password.filter(|p| gmail_pw_ok(p)) {
        Some(password) => Ok(Some(Gmail { user: addr, password })),
        None => Err("gmail_password 不对（Gmail 的应用专用密码：16 个字母，空格可以带着）".into()),
    }
}

/// 照位置编的别名：这个工具里排第 i 个（从 0 数）、没写别名的账号叫什么：「Team 的名字-(i+1)」（team_default_alias；第 3 个是「Team 的名字-3」）
fn pos_alias(team: &str, i: usize) -> String {
    team_default_alias(team, i as i64 + 1)
}

/// 照文件换掉配置以后的 admin.json（深拷贝，a 不动）。账号照文件里的先后（导出时也照这个先后列：导出、改了、再导入，看到的还是这个
/// 先后；只是先后变了、别名都写了的，changes 说没有改动，不换）。别名：文件里写了的照它；没写的（和写了默认编的样子的）照它在这个工具里
/// 排第几编（default_aliases，和 cca team map 加、去掉账号时一样）：插进、去掉、挪动了账号，后面默认编的跟着重新编号（team：这个 Team 的名字）
fn candidate(a: &Dict, p: &Parsed, team: &str) -> Dict {
    let b = V::Dict(a.clone()).deepcopy().as_dict().unwrap_or_default();
    let config = b.dict("config").unwrap_or_default();
    let (accounts, by_tool) = (Dict::new(), Dict::new());
    for tool in tools().iter() {
        let (want, given) = (p.accounts.dict(tool.name).unwrap_or_default(), p.aliases.dict(tool.name).unwrap_or_default());
        let (m, names) = (Dict::new(), Dict::new());
        for (e, node) in want.items() {
            m.set(&*e, node);
            if let Some(x) = given.get(&e) {
                names.set(&*e, x);
            }
        }
        if !m.is_empty() {
            accounts.set(tool.name, m);
        }
        by_tool.set(tool.name, names);
    }
    config.set("accounts", accounts);
    config.set("tool_aliases", by_tool);
    if p.alias_lock {
        config.set("alias_lock", true);
    } else {
        config.pop("alias_lock");
    }
    if !p.install_node.is_empty() || config.has("install_node") {
        config.set("install_node", p.install_node.as_str());
    }
    put_forwarders(&config, &FwdSet { team: p.mail_forwarders.clone(), accts: p.account_forwarders.clone() });
    p.mail.put(&config);
    put_passwords(&config, &p.login_passwords);
    put_ios(&config, &p.ios);
    config.set("nodes", p.nodes.clone());
    p.relay.put(&config);
    b.set("config", config);
    default_aliases(&b, team);
    b
}

/// 照文件换掉会改的：给人看的说明（一种一行，「! 」开头的是提醒）、改了几项、去掉几个账号、新加和改了的节点定义有几个
struct Changes {
    lines: Vec<String>,
    count: usize,
    removed: usize,
    defs: usize,
}

/// 节点的定义：[(名字, 整个定义排好键的 JSON)]
fn proxy_defs(nodes: &V) -> Vec<(String, String)> {
    let px = nodes.as_dict().and_then(|n| n.list("proxies")).map(|l| l.items()).unwrap_or_default();
    px.iter()
        .filter_map(|p| p.as_dict())
        .filter_map(|p| {
            p.str("name").map(|n| (n.to_string(), json::dumps(&V::Dict(p.clone()), json::Fmt::new().compact().sort_keys())))
        })
        .collect()
}

/// 前 LIST_MAX 个用「、」连起来，多了说一共几个
fn listed(v: &[String]) -> String {
    let head = v.iter().take(LIST_MAX).cloned().collect::<Vec<_>>().join("、");
    if v.len() > LIST_MAX {
        format!("{head} 等 {} 个", v.len())
    } else {
        head
    }
}

/// a（原来的）换成 b（candidate 算的）会改什么。here：这台设备的可选节点（config.json 的 nodes；没有是 None，不提醒节点的事：说不准）；
/// team：这个 Team 的名字
fn changes(a: &Dict, b: &Dict, here: &Option<List>, team: &str) -> Changes {
    let (oc, nc) = (a.dict("config").unwrap_or_default(), b.dict("config").unwrap_or_default());
    let (oa, na) = (oc.dict("accounts").unwrap_or_default(), nc.dict("accounts").unwrap_or_default());
    let (old_names, new_names) = (alias_plan(a, team).by_tool, nc.dict("tool_aliases").unwrap_or_default());
    let (np, op) = (proxy_defs(&nc.at("nodes")), proxy_defs(&oc.at("nodes")));
    let (mut added, mut removed, mut moved, mut renamed) = (vec![], vec![], vec![], vec![]);
    // 新加的、换了节点的账号走的节点
    let mut wanted: Vec<String> = Vec::new();
    for tool in tools().iter() {
        let (om, nm) = (oa.dict(tool.name).unwrap_or_default(), na.dict(tool.name).unwrap_or_default());
        let (on, nn) = (old_names.dict(tool.name).unwrap_or_default(), new_names.dict(tool.name).unwrap_or_default());
        for (e, n) in nm.items() {
            let n = n.py_str();
            let Some(o) = om.str(&e) else {
                added.push(format!("{} {e}（{n}）", tool.label));
                wanted.push(n);
                continue;
            };
            if *o != *n {
                moved.push(format!("{} {e}：{o} → {n}", tool.label));
                wanted.push(n);
            }
            let (x, y) =
                (on.str(&e).map(|s| s.to_string()).unwrap_or_default(), nn.str(&e).map(|s| s.to_string()).unwrap_or_default());
            if x != y {
                renamed.push(format!("{} {e}：{x} → {y}", tool.label));
            }
        }
        removed.extend(om.keys().iter().filter(|e| !nm.has(e)).map(|e| format!("{} {e}", tool.label)));
    }
    let mut lines = Vec::new();
    if !added.is_empty() {
        lines.push(format!("加 {} 个账号：{}", added.len(), listed(&added)));
    }
    if !removed.is_empty() {
        lines.push(format!("去掉 {} 个账号：{}（各台设备上移出账号列表，登录信息保留）", removed.len(), listed(&removed)));
    }
    if !moved.is_empty() {
        lines.push(format!("换节点：{}", listed(&moved)));
    }
    if !renamed.is_empty() {
        lines.push(format!("改别名：{}", listed(&renamed)));
    }
    let n_add: Vec<String> = np.iter().filter(|(n, _)| !op.iter().any(|(o, _)| o == n)).map(|(n, _)| n.clone()).collect();
    let n_mod: Vec<String> =
        np.iter().filter(|(n, d)| op.iter().any(|(o, od)| o == n && od != d)).map(|(n, _)| n.clone()).collect();
    let n_rm: Vec<String> = op.iter().filter(|(o, _)| !np.iter().any(|(n, _)| n == o)).map(|(o, _)| o.clone()).collect();
    let parts: Vec<String> = [("加", &n_add), ("改", &n_mod), ("去掉", &n_rm)]
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(w, v)| format!("{w} {}", listed(v)))
        .collect();
    if !parts.is_empty() {
        lines.push(format!("节点的定义：{}", parts.join("；")));
    }
    let group = |c: &Dict| c.dict("nodes").map(|n| n.at("group").py_str()).unwrap_or_default();
    let regroup = !op.is_empty() && !np.is_empty() && group(&oc) != group(&nc);
    if regroup {
        lines.push(format!("节点的策略组：{} → {}", group(&oc), group(&nc)));
    }
    let locked = |c: &Dict| matches!(c.get("alias_lock"), Some(V::Bool(true)));
    let relock = locked(&oc) != locked(&nc);
    if relock {
        let say = if locked(&nc) {
            "锁定别名（各台设备上照 Team 给的别名用，自己改不了）"
        } else {
            "解开别名（各台设备上又能自己改）"
        };
        lines.push(say.into());
    }
    let install = |c: &Dict| c.str("install_node").map_or(String::new(), |n| n.to_string());
    let reinstall = install(&oc) != install(&nc);
    if reinstall {
        let say = |n: String| if n.is_empty() { "不指定".to_string() } else { n };
        lines.push(format!("安装客户端用的节点：{} → {}", say(install(&oc)), say(install(&nc))));
    }
    let (or, nr) = (TeamRelay::of(&oc), TeamRelay::of(&nc));
    let rerelay = or != nr;
    if rerelay {
        lines.push(format!("代理中转：{} → {}", or.say(), nr.say()));
    }
    let (of, nf) = (FwdSet::of(&oc), FwdSet::of(&nc));
    let refwd = of.team != nf.team;
    if refwd {
        let say = |v: &[String]| if v.is_empty() { "不信任".to_string() } else { format!("{}（不安全）", v.join("、")) };
        lines.push(format!("Team 给的账号信任的转发中转：{} → {}", say(&of.team), say(&nf.team)));
    }
    // 单独给账号的：一个邮箱一行、算一项（去掉了的账号上面说过了，不再说它的；同一个邮箱别的工具里还有账号时照样说：几种账号共用）
    let kept: Vec<String> =
        tools().iter().filter_map(|x| na.dict(x.name)).flat_map(|m| m.keys().into_iter().map(|k| k.to_string())).collect();
    let kept = |e: &str| kept.iter().any(|k| k == e);
    let mut emails: Vec<&String> = of.accts.iter().chain(&nf.accts).map(|(e, _)| e).filter(|e| kept(e)).collect();
    emails.sort();
    emails.dedup();
    let mut reown = 0;
    for e in emails.into_iter().filter(|e| of.own(e) != nf.own(e)) {
        let say = |v: &[String]| if v.is_empty() { "没有".to_string() } else { format!("{}（不安全）", v.join("、")) };
        lines.push(format!("单独给账号 {e} 信任的转发中转：{} → {}", say(of.own(e)), say(nf.own(e))));
        reown += 1;
    }
    // 收登录邮件的 Gmail：换了默认的一行；换了用哪个的一个账号一行（只是跟着默认的变的不再一个个说）；只换了应用专用密码的一个收件邮箱一行（一个邮箱
    // 一个密码：用它的几个账号一起换）；各算一项，去掉了的账号上面说过了，不再说它的；不说应用专用密码本身
    let (og, ng) = (TeamMail::of(&oc), TeamMail::of(&nc));
    let (od, nd) = (og.default.as_ref(), ng.default.as_ref());
    // 原来就用着的（地址和密码都没变）不用再提醒没核对过；以前的版本给它存过几个不一样的密码的不算：留下的可能是旧的那个
    let checked = |g: &Gmail| {
        let same: Vec<&Gmail> = od.into_iter().chain(og.own.iter().map(|(_, o)| o)).filter(|o| o.user == g.user).collect();
        !same.is_empty() && same.iter().all(|o| *o == g)
    };
    let (mut regm, mut unchecked) = (0, nd.is_some_and(|g| !checked(g)));
    let mut repw: Vec<(String, Vec<String>)> = Vec::new();
    let redefault = od.map(|g| &g.user) != nd.map(|g| &g.user);
    if redefault {
        let user = |g: Option<&Gmail>| g.map_or("没有".to_string(), |g| g.user.clone());
        let using = nd.map_or(String::new(), |_| format!("（{} 个账号用它）", ng.followers(&nc).len()));
        lines.push(format!("默认的收登录邮件的 Gmail（没单独设的账号都用它）：{} → {}{using}", user(od), user(nd)));
        regm += 1;
    } else if let Some(g) = nd.filter(|_| od != nd) {
        repw.push((g.user.clone(), Vec::new()));
    }
    let old_accts = doc_mail_accounts(&oc);
    for e in doc_mail_accounts(&nc) {
        // 它自己的事：单独设了，或者说了不用；别的跟着默认的变
        let set = |m: &TeamMail| m.own(&e).is_some() || m.off.contains(&e);
        let say = |m: &TeamMail, g: Option<&Gmail>| match g {
            None => "没有".to_string(),
            Some(g) if m.follows(&e) => format!("{}（默认的）", g.user),
            Some(g) => g.user.clone(),
        };
        let had = old_accts.contains(&e);
        let (o, n) = (og.given(&e).filter(|_| had), ng.given(&e));
        match (o, n) {
            (None, None) => {}
            // 还是那个地址（单独设的那个成了默认的也是）：只看应用专用密码换没换
            (Some(x), Some(y)) if x.user == y.user && (set(&og) || !set(&ng)) => {
                if x != y {
                    match repw.iter_mut().find(|(u, _)| *u == y.user) {
                        Some((_, es)) => es.push(e.clone()),
                        None => repw.push((y.user.clone(), vec![e.clone()])),
                    }
                }
            }
            // 跟着默认的变，上面那一行说过了；新加的账号用默认的也不用说
            _ if !set(&ng) && (!had || redefault && !set(&og)) => {}
            _ => {
                lines.push(format!("账号 {e} 收登录邮件的 Gmail：{} → {}", say(&og, o), say(&ng, n)));
                regm += 1;
            }
        }
        unchecked |= n.is_some_and(|g| !checked(g));
    }
    for (u, es) in &repw {
        let who = if es.is_empty() {
            "默认的那个，现在没有账号用它".into()
        } else {
            format!("用它的账号：{}", listed(es))
        };
        lines.push(format!("收登录邮件的 Gmail {u} 换了应用专用密码（{who}）"));
        regm += 1;
    }
    // 登录密码：一个账号一行、算一项（按工具；去掉了的账号上面说过了，不再说它的；不说密码本身）
    let (old_pw, new_pw) = (doc_login_passwords(&oc), doc_login_passwords(&nc));
    let (mut re_pw, mut pw_unchecked) = (0, false);
    for tool in tools().iter() {
        let pw_of = |l: &[LoginPw], e: &str| l.iter().find(|(x, y, _)| *x == tool.name && y == e).map(|(_, _, p)| p.clone());
        let mut es: Vec<String> = old_pw
            .iter()
            .chain(&new_pw)
            .filter(|(x, e, _)| *x == tool.name && na.dict(tool.name).is_some_and(|m| m.has(e)))
            .map(|(_, e, _)| e.clone())
            .collect();
        es.sort();
        es.dedup();
        for e in es {
            let (o, n) = (pw_of(&old_pw, &e), pw_of(&new_pw, &e));
            let say = match (&o, &n) {
                (None, Some(_)) => "设上（登录时在专属的 Chrome 里自动填）",
                (Some(_), None) => "去掉（登录时自己输）",
                (Some(x), Some(y)) if x != y => "换了",
                _ => continue,
            };
            lines.push(format!("{} {e} 的登录密码：{say}", tool.label));
            re_pw += 1;
            pw_unchecked |= n.is_some();
        }
    }
    // 在哪台 iPhone 上登录：一个账号一行、算一项（去掉了的账号上面说过了，不再说它的）；那些手机怎么连另算一项
    let (o_ios, n_ios) = (doc_ios(&oc), doc_ios(&nc));
    let mut re_ios = 0;
    let mut on_phone: Vec<&String> = o_ios.devices.iter().chain(&n_ios.devices).map(|(e, _)| e).filter(|e| kept(e)).collect();
    on_phone.sort();
    on_phone.dedup();
    for e in on_phone.into_iter().filter(|e| o_ios.device(e) != n_ios.device(e)) {
        let say = |d: Option<&str>| d.unwrap_or("没指定").to_string();
        lines.push(format!("账号 {e} 在哪台 iPhone 上登录：{} → {}", say(o_ios.device(e)), say(n_ios.device(e))));
        re_ios += 1;
    }
    let how = |x: &TeamIos| (x.host.clone(), x.creds.clone(), x.over_ssh, x.manual);
    let rehost = how(&o_ios) != how(&n_ios);
    if rehost {
        lines.push(format!("登录用的 iPhone 怎么连：{} → {}", o_ios.say_host(), n_ios.say_host()));
    }
    let count =
        [added.len(), removed.len(), moved.len(), renamed.len(), n_add.len(), n_mod.len(), n_rm.len()].iter().sum::<usize>()
            + usize::from(regroup)
            + usize::from(relock)
            + usize::from(reinstall)
            + usize::from(rerelay)
            + usize::from(refwd)
            + reown
            + regm
            + re_pw
            + re_ios
            + usize::from(rehost);
    if unchecked {
        lines.push(
            "! 文件里给的应用专用密码这里不登录 Gmail 核对：写错了的话，各台设备上登录时才会说（cca team mail 改的会先核对）"
                .into(),
        );
    }
    if pw_unchecked {
        lines.push("! 登录密码这里不核对：写错了的话，登录时自动填进去对方不认（登录的那台设备上会说，改成自己输）".into());
    }
    // 设备解析程序在哪运行：各台设备上的只看路径，手机接着的那台 Mac 上的连同是哪台
    let program = |x: &TeamIos| (x.host.resolver.clone(), x.over_ssh.then(|| x.host.ssh.clone()));
    if !n_ios.host.resolver.is_empty() && program(&n_ios) != program(&o_ios) {
        let resolver = &n_ios.host.resolver;
        lines.push(if n_ios.over_ssh {
            format!(
                "! 设备解析程序 {resolver} 要在 {} 上放好：各台设备登录时经 SSH 在那里运行它，不用各自装、各自同意（还没更新的旧版本 cca 不认得这一项，那里照旧要）",
                n_ios.host.ssh
            )
        } else {
            format!("! 设备解析程序 {resolver} 在各台设备上运行：每台设备上的人同意过才用它（cca ios import），没同意以前那里不能照 Team 的设置在 iPhone 上登录")
        });
    }
    if let Some(k) = n_ios.creds.key.as_ref().filter(|k| o_ios.creds.key.as_ref() != Some(k)) {
        let at = if n_ios.host.ssh.is_empty() { "认它的那台 Mac" } else { &n_ios.host.ssh };
        lines.push(format!(
            "! SSH 私钥 {} 会发给拿到这个 Team 的账号的每台设备，它们都能用它登录 {at}；以后移除一台设备收不回来，要紧的话换一把，在那台 Mac 上去掉原来的公钥",
            k.fp
        ));
    }
    if rehost && n_ios.creds.key.is_some() && n_ios.creds.known.is_none() && !n_ios.host.ssh.is_empty() {
        lines.push("! 没写那台 Mac 的主机密钥（ios_login 的 known_hosts）：各台设备第一次连上时各自记下，以后变了就不连".into());
    }
    if (re_ios > 0 || rehost) && !n_ios.devices.is_empty() && n_ios.host.ssh.is_empty() {
        lines.push(
            "! 没写登录用的 iPhone 接在哪台 Mac 上（ios_login 的 ssh）：各台设备要自己配（cca ios setup），或者手机就接在那台设备上".into(),
        );
    }
    if here.is_some() {
        let mut said: Vec<&str> = Vec::new();
        for n in &wanted {
            if !np.iter().any(|(x, _)| x == n) && !in_nodes(here, n) && !said.contains(&n.as_str()) {
                said.push(n);
                lines.push(format!("! 节点「{n}」：这份配置里没有它的定义，这台设备上也没有：各台设备上要有同名的节点才连得上"));
            }
        }
        for n in n_add.iter().filter(|n| in_nodes(here, n)) {
            lines.push(format!("! 节点「{n}」和这台设备上已有的节点同名：有同名节点的设备照它自己的那个走，不用这份配置里的定义"));
        }
    }
    Changes { lines, count, removed: removed.len(), defs: n_add.len() + n_mod.len() }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::login::ios_ssh::tests::keygen;
    use crate::py::fs::TempDir;

    fn d(s: &str) -> V {
        json::loads(s).expect("测试数据是 JSON")
    }

    /// 名字叫 Lab 的 Team（导出时只用名字）
    fn lab() -> Team {
        let no = String::new;
        Team {
            id: no(),
            name: "Lab".into(),
            url: no(),
            pins: vec![],
            root: no(),
            role: crate::core::team::Role::Admin,
            dev: no(),
            device: no(),
            raw: Dict::new(),
        }
    }

    fn parsed(s: &str) -> Parsed {
        parse(&d(s)).expect("合格")
    }

    fn errs(s: &str) -> Vec<String> {
        parse(&d(s)).err().unwrap_or_default()
    }

    fn js(v: &V) -> String {
        json::dumps(v, json::Fmt::new().utf8())
    }

    #[test]
    fn parse_normalizes_and_rejects() {
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1, "team": "x",
            "accounts": {"claude": {" Alice@Example.com ": {"node": " JP-A ", "alias": "小王"}, "bob@example.com": "JP-B"}, "codex": {}},
            "alias_lock": true, "install_node": "", "nodes": null}"#,
        );
        assert_eq!(
            js(&V::Dict(p.accounts.clone())),
            r#"{"claude": {"alice@example.com": "JP-A", "bob@example.com": "JP-B"}, "codex": {}}"#
        );
        assert_eq!(js(&V::Dict(p.aliases.clone())), r#"{"claude": {"alice@example.com": "小王"}}"#);
        assert!(p.alias_lock && p.install_node.is_empty() && p.nodes.is_none());
        assert_eq!(
            errs(r#"{"kind": "team_devices", "version": 1}"#),
            ["不是 cca team export 导出的 Team 配置（开头要有 \"kind\": \"cca-team-config\"）"]
        );
        // 比这一版认的新一版：版本号照 VERSION 算，不写死（VERSION 加了一这条不用跟着改）
        let newer = VERSION + 1;
        assert_eq!(
            errs(&format!(r#"{{"kind": "cca-team-config", "version": {newer}, "accounts": {{}}}}"#)),
            [format!("这份配置是新版本的 cca 导出的（version {newer}）：先更新 cca（cca update）")]
        );
        let not_a_version = [format!("version 应该是 1 到 {VERSION} 的整数")];
        assert_eq!(errs(r#"{"kind": "cca-team-config", "version": "2", "accounts": {}}"#), not_a_version);
        assert!(
            parsed(r#"{"kind": "cca-team-config", "version": 2, "accounts": {}}"#).mail.own.is_empty(),
            "2 不写收验证邮件的邮箱也行"
        );
        assert_eq!(errs(r#"{"kind": "cca-team-config", "version": 1}"#), ["没有 accounts（一个账号都不要时写 \"accounts\": {}）"]);
        let e = errs(
            r#"{"kind": "cca-team-config", "version": 1, "nodez": null, "alias_lock": "yes",
            "accounts": {"gemini": {}, "claude": {"nope": "JP-A", "a@x.com": {"node": "JP-A", "alais": "y"}, "b@x.com": {"alias": "b"},
                         "c@x.com": {"node": "JP-A", "alias": "a b"}, "d@x.com": {"node": "JP-A", "alias": "同名"}, "e@x.com": {"node": "JP-A", "alias": "同名"},
                         "A@x.com": "JP-B", "f@x.com": "-"}}}"#,
        );
        assert_eq!(
            e,
            [
                "不认得「nodez」（能写的是 accounts、default_verify_inbox、inbox_app_passwords、alias_lock、install_node、mail_forwarders、nodes、relay、ios_login）",
                "accounts 里的「gemini」不是工具（能写的是 claude、codex、agy）",
                "Claude 的 nope：不是邮箱",
                "Claude 的 a@x.com：不认得「alais」（能写的是 node、alias、mail_forwarders、gmail、gmail_password）",
                "Claude 的 b@x.com：没写走哪个节点（node）",
                "Claude 的 c@x.com：别名 'a b' 不行（别名不能是空的，不能有空格、引号、括号、反斜杠或 @，最多 12 个汉字或 24 个字母）",
                "Claude 里 d@x.com 和 e@x.com 都叫「同名」",
                "Claude 的 A@x.com：写了两次",
                "Claude 的 f@x.com：节点不能写 -（不要这个账号就把这一行删掉）",
                "alias_lock 应该是 true 或者 false",
            ]
        );
        let e = errs(
            r#"{"kind": "cca-team-config", "version": 1, "accounts": {}, "install_node": "JP-C",
            "nodes": {"group": "AI", "proxies": [{"name": "JP-A", "type": "socks5", "server": "192.0.2.10", "port": 1080}], "extra": 1}}"#,
        );
        assert_eq!(
            e,
            [
                "nodes 里不认得「extra」（能写的是 group、proxies）",
                "install_node「JP-C」不是 nodes 里定义的节点（安装客户端用的只能是 Team 的节点）"
            ]
        );
        let e = errs(
            r#"{"kind": "cca-team-config", "version": 1, "accounts": {}, "nodes": {"group": "AI", "proxies": [{"name": "JP-A"}]}}"#,
        );
        assert!(!e.is_empty() && e.iter().all(|e| e.starts_with("nodes：")), "{e:?}");
        let p = parsed(r#"{"kind": "cca-team-config", "version": 1, "accounts": {}, "nodes": {"group": "AI", "proxies": []}}"#);
        assert!(p.nodes.is_none(), "一个节点都没有就是 null");
    }

    #[test]
    fn candidate_follows_the_file() {
        let a = d(r#"{"alias_n": {"claude": 5}, "config": {"accounts": {"claude": {"a@x.com": "JP-A", "b@x.com": "JP-B", "c@x.com": "JP-A"}},
            "tool_aliases": {"claude": {"a@x.com": "Lab-1", "b@x.com": "小王", "c@x.com": "Lab-5"}}, "aliases": {}, "nodes": null}}"#)
        .as_dict()
        .expect("对象");
        // 照文件里的先后；没写别名的照位置编：插在第 2 个的 n 是 Lab-2，排第 3 的 b 是 Lab-3（原来的小王不留）；c 写了别名照它。
        // 以前记着编到第几的 alias_n 去掉
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1,
            "accounts": {"claude": {"a@x.com": "JP-A", "n@x.com": "JP-B", "b@x.com": "JP-B", "c@x.com": {"node": "JP-B", "alias": "老三"}}}}"#,
        );
        let b = candidate(&a, &p, "Lab");
        let c = b.dict("config").expect("有");
        assert_eq!(
            js(&c.at("accounts")),
            r#"{"claude": {"a@x.com": "JP-A", "n@x.com": "JP-B", "b@x.com": "JP-B", "c@x.com": "JP-B"}}"#
        );
        assert_eq!(
            js(&c.at("tool_aliases")),
            r#"{"claude": {"a@x.com": "Lab-1", "n@x.com": "Lab-2", "b@x.com": "Lab-3", "c@x.com": "老三"}}"#
        );
        assert!(!b.has("alias_n"));
        assert_eq!(
            a.dict("config").and_then(|c| c.dict("accounts")).and_then(|m| m.dict("claude")).map(|m| m.len()),
            Some(3),
            "a 不动"
        );
        // 原来的 c 是以前编的 Lab-5（3.9.5 及以前用过的号不再用）：现在照位置算是 Lab-3
        let ch = changes(&a, &b, &None, "Lab");
        assert_eq!(
            ch.lines,
            [
                "加 1 个账号：Claude n@x.com（JP-B）",
                "换节点：Claude c@x.com：JP-A → JP-B",
                "改别名：Claude b@x.com：小王 → Lab-3、Claude c@x.com：Lab-3 → 老三",
            ],
            "不知道这台设备的节点：不提醒"
        );
        assert_eq!((ch.count, ch.removed, ch.defs), (4, 0, 0));
        // 去掉 c；d 写的别名是 b 原来的小王，b 没写：照位置是 Lab-2；d 走的节点哪儿都没有：提醒
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1,
            "accounts": {"claude": {"a@x.com": "JP-A", "b@x.com": "JP-B", "d@x.com": {"node": "JP-Z", "alias": "小王"}}}, "alias_lock": true}"#,
        );
        let b = candidate(&a, &p, "Lab");
        let ch = changes(&a, &b, &Some(List::from_vec(vec![V::from("JP-A"), V::from("JP-B")])), "Lab");
        assert_eq!(
            ch.lines,
            [
                "加 1 个账号：Claude d@x.com（JP-Z）",
                "去掉 1 个账号：Claude c@x.com（各台设备上移出账号列表，登录信息保留）",
                "改别名：Claude b@x.com：小王 → Lab-2",
                "锁定别名（各台设备上照 Team 给的别名用，自己改不了）",
                "! 节点「JP-Z」：这份配置里没有它的定义，这台设备上也没有：各台设备上要有同名的节点才连得上",
            ]
        );
        assert_eq!((ch.count, ch.removed), (4, 1));
        // 去掉 b、c，加两个节点的定义（JP-A 和这台设备上的同名）、指定安装用的节点
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1, "accounts": {"claude": {"a@x.com": "JP-A"}}, "install_node": "JP-C",
            "nodes": {"group": "AI", "proxies": [{"name": "JP-A", "type": "socks5", "server": "192.0.2.10", "port": 1080},
                                                 {"name": "JP-C", "type": "socks5", "server": "192.0.2.10", "port": 1081}]}}"#,
        );
        let b = candidate(&a, &p, "Lab");
        let ch = changes(&a, &b, &Some(List::from_vec(vec![V::from("JP-A")])), "Lab");
        assert_eq!(
            ch.lines,
            [
                "去掉 2 个账号：Claude b@x.com、Claude c@x.com（各台设备上移出账号列表，登录信息保留）",
                "节点的定义：加 JP-A、JP-C",
                "安装客户端用的节点：不指定 → JP-C",
                "! 节点「JP-A」和这台设备上已有的节点同名：有同名节点的设备照它自己的那个走，不用这份配置里的定义",
            ]
        );
        assert_eq!((ch.count, ch.removed, ch.defs), (5, 2, 2));
        assert_eq!(js(&b.at("config").as_dict().expect("有").at("tool_aliases")), r#"{"claude": {"a@x.com": "Lab-1"}}"#);
        // 和自己比：什么都没改
        assert_eq!(changes(&b, &candidate(&b, &p, "Lab"), &None, "Lab").count, 0);
        assert_eq!(listed(&(1..=8).map(|i| i.to_string()).collect::<Vec<_>>()), "1、2、3、4、5、6 等 8 个");
    }

    #[test]
    fn aliases_by_position() {
        // 3.9.5 及以前编的：b 是 Lab-5（用过的号不再用），d 是管理员起的小王
        let a = d(r#"{"alias_n": {"claude": 5, "codex": 1}, "config": {
              "accounts": {"claude": {"a@x.com": "JP-A", "b@x.com": "JP-A", "c@x.com": "JP-A", "d@x.com": "JP-A"}, "codex": {"b@x.com": "JP-A"}},
              "tool_aliases": {"claude": {"a@x.com": "Lab-1", "b@x.com": "Lab-5", "c@x.com": "Lab-3", "d@x.com": "小王"},
                               "codex": {"b@x.com": "Lab-1"}}, "aliases": {}, "nodes": null}}"#)
        .as_dict()
        .expect("对象");
        // 导出：默认编的样子的都照位置算（b 是 Lab-2），照位置编的不写，只写起过的小王
        let (accounts, _) = export_accounts(&a.dict("config").expect("有"), &alias_plan(&a, "Lab").by_tool, "Lab");
        let rows = js(&V::Dict(accounts));
        assert_eq!(
            rows,
            concat!(
                r#"{"claude": {"a@x.com": {"node": "JP-A"}, "b@x.com": {"node": "JP-A"}, "c@x.com": {"node": "JP-A"}, "#,
                r#""d@x.com": {"node": "JP-A", "alias": "小王"}}, "codex": {"b@x.com": {"node": "JP-A"}}, "agy": {}}"#
            )
        );
        // 原样导回去：没有改动（b 本来就该是 Lab-2：下次发布时各台设备跟着换），alias_n 去掉
        let p = parsed(&format!(r#"{{"kind": "cca-team-config", "version": 1, "accounts": {rows}}}"#));
        let b = candidate(&a, &p, "Lab");
        assert_eq!(changes(&a, &b, &None, "Lab").count, 0, "原样导回去：没有改动");
        assert!(!b.has("alias_n"));
        // 第 2 个插进一个只写了节点的：它是 Lab-2，后面默认编的 b、c 跟着挪成 Lab-3、Lab-4；写了的 d 照旧；写了默认编的样子、号不对的
        // （c 写 Lab-9）照位置算
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1, "accounts": {
              "claude": {"a@x.com": {"node": "JP-A"}, "n@x.com": "JP-A", "b@x.com": {"node": "JP-A"}, "c@x.com": {"node": "JP-A", "alias": "Lab-9"},
                         "d@x.com": {"node": "JP-A", "alias": "小王"}},
              "codex": {"b@x.com": {"node": "JP-A", "alias": "Lab-1"}}}}"#,
        );
        let b = candidate(&a, &p, "Lab");
        assert_eq!(
            js(&b.dict("config").expect("有").at("tool_aliases")),
            concat!(
                r#"{"claude": {"a@x.com": "Lab-1", "n@x.com": "Lab-2", "b@x.com": "Lab-3", "c@x.com": "Lab-4", "d@x.com": "小王"}, "#,
                r#""codex": {"b@x.com": "Lab-1"}}"#
            )
        );
        assert_eq!(
            changes(&a, &b, &None, "Lab").lines,
            ["加 1 个账号：Claude n@x.com（JP-A）", "改别名：Claude b@x.com：Lab-2 → Lab-3、Claude c@x.com：Lab-3 → Lab-4"]
        );
        // 写的别名是默认编的样子（3.9.5 以前会撞：照位置编的和别的账号写了的一样）：都照位置算，不撞
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1, "accounts": {
              "claude": {"a@x.com": "JP-A", "b@x.com": {"node": "JP-A", "alias": "Lab-1"}}, "codex": {"c@x.com": {"node": "JP-A", "alias": "Lab-1"}}}}"#,
        );
        assert_eq!(
            js(&candidate(&a, &p, "Lab").dict("config").expect("有").at("tool_aliases")),
            r#"{"claude": {"a@x.com": "Lab-1", "b@x.com": "Lab-2"}, "codex": {"c@x.com": "Lab-1"}}"#
        );
    }

    #[test]
    fn default_aliases_by_position() {
        // 3.7.10 的 Team：a、c 是以前默认的 team-N，b 是 Lab-1，d 还没有别名，e 是管理员起的小王
        let a = d(r#"{"alias_n": {"claude": 2}, "config": {"accounts": {"claude": {"a@x.com": "JP-A", "b@x.com": "JP-A", "c@x.com": "JP-A",
            "d@x.com": "JP-A", "e@x.com": "JP-A"}}, "tool_aliases": {"claude": {"a@x.com": "team-1", "b@x.com": "Lab-1", "c@x.com": "team-2",
            "e@x.com": "小王"}}, "aliases": {}, "nodes": null}}"#)
        .as_dict()
        .expect("对象");
        let names = |a: &Dict| js(&a.dict("config").expect("有").at("tool_aliases"));
        default_aliases(&a, "Lab");
        assert_eq!(
            names(&a),
            r#"{"claude": {"a@x.com": "Lab-1", "b@x.com": "Lab-2", "c@x.com": "Lab-3", "d@x.com": "Lab-4", "e@x.com": "小王"}}"#,
            "默认编的样子的（以前的 team-N 也是）照位置编；起过的照旧，也占着自己的位置"
        );
        assert!(!a.has("alias_n"), "alias_n 不再要了");
        // 再算一遍还是一样：不用记换没换过，配置的摘要不会白变
        let once = js(&V::Dict(a.clone()));
        default_aliases(&a, "Lab");
        assert_eq!(js(&V::Dict(a.clone())), once);
        // Team 改名：照原来的名字默认编的换成新名字的
        super::super::rename_defaults(&a, "Lab", "设计 组");
        default_aliases(&a, "设计 组");
        assert_eq!(
            names(&a),
            r#"{"claude": {"a@x.com": "设计组-1", "b@x.com": "设计组-2", "c@x.com": "设计组-3", "d@x.com": "设计组-4", "e@x.com": "小王"}}"#
        );
        // 去掉一个、再加一个：后面的跟着挪，新加的是最后一个号（用过的号照样再用）
        let acc = a.dict("config").and_then(|c| c.dict("accounts")).and_then(|m| m.dict("claude")).expect("有");
        acc.pop("b@x.com");
        acc.set("f@x.com", "JP-A");
        default_aliases(&a, "设计 组");
        assert_eq!(
            names(&a),
            r#"{"claude": {"a@x.com": "设计组-1", "c@x.com": "设计组-2", "d@x.com": "设计组-3", "e@x.com": "小王", "f@x.com": "设计组-5"}}"#
        );
    }

    #[test]
    fn mail_forwarders_in_the_file() {
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1, "accounts": {},
            "mail_forwarders": [" Relay.Example.com ", "a.relay.example.com", "b.example.net"]}"#,
        );
        assert_eq!(p.mail_forwarders, ["b.example.net", "relay.example.com"], "规整：小写、去掉被盖住的、排好序");
        let e = errs(
            r#"{"kind": "cca-team-config", "version": 1, "accounts": {}, "mail_forwarders": ["gmail.com", 1, "relay.example.com:25"]}"#,
        );
        assert_eq!(e.len(), 3, "{e:?}");
        assert!(e[0].starts_with("mail_forwarders：「gmail.com」是公共邮箱的域名"), "{e:?}");
        assert_eq!(e[1], "mail_forwarders 里的 1 不是域名");
        let e = errs(r#"{"kind": "cca-team-config", "version": 1, "accounts": {}, "mail_forwarders": "relay.example.com"}"#);
        assert_eq!(e.len(), 1, "{e:?}");
        let many: Vec<String> = (1..=65).map(|i| format!(r#""r{i}.example.com""#)).collect();
        let e = errs(&format!(
            r#"{{"kind": "cca-team-config", "version": 1, "accounts": {{}}, "mail_forwarders": [{}]}}"#,
            many.join(", ")
        ));
        assert_eq!(e, ["mail_forwarders 最多 64 个（写了 65 个）"], "最多 64 个");
        // 换上：candidate 照文件；changes 说一行、算一项
        let a = d(r#"{"config": {"accounts": {}, "nodes": null}}"#).as_dict().expect("对象");
        let b = candidate(&a, &p, "Lab");
        assert_eq!(js(&b.dict("config").expect("有").at("mail_forwarders")), r#"["b.example.net", "relay.example.com"]"#);
        let ch = changes(&a, &b, &None, "Lab");
        assert_eq!(ch.lines, ["Team 给的账号信任的转发中转：不信任 → b.example.net、relay.example.com（不安全）"]);
        assert_eq!(ch.count, 1);
        // 没写就是去掉
        let b0 = candidate(&b, &parsed(r#"{"kind": "cca-team-config", "version": 1, "accounts": {}}"#), "Lab");
        assert!(!b0.dict("config").expect("有").has("mail_forwarders"));
        assert_eq!(
            changes(&b, &b0, &None, "Lab").lines,
            ["Team 给的账号信任的转发中转：b.example.net、relay.example.com（不安全） → 不信任"]
        );
        assert_eq!(changes(&b, &candidate(&b, &p, "Lab"), &None, "Lab").count, 0, "一样的名单：不算改动");
    }

    #[test]
    fn account_forwarders_in_the_file() {
        // 账号里的 mail_forwarders：单独给这个账号的；哪种工具的账号都能写，同一个邮箱写了几处要写得一样
        let e = errs(
            r#"{"kind": "cca-team-config", "version": 1,
            "accounts": {"claude": {"a@x.com": {"node": "US-A", "mail_forwarders": ["gmail.com"]},
                                    "b@x.com": {"node": "US-A", "mail_forwarders": "relay.example.com"},
                                    "e@x.com": {"node": "US-A", "mail_forwarders": ["relay.example.com"]}},
                         "codex": {"c@x.com": {"node": "US-A", "mail_forwarders": ["relay.example.com"]}, "d@x.com": {"node": "US-A", "mail_fwd": 1},
                                   "e@x.com": {"node": "US-A", "mail_forwarders": ["other.example.com"]}}}}"#,
        );
        assert_eq!(e.len(), 4, "{e:?}");
        assert!(e[0].starts_with("Claude 的 a@x.com：mail_forwarders：「gmail.com」是公共邮箱的域名"), "{e:?}");
        assert_eq!(
            e[1],
            "Claude 的 b@x.com：mail_forwarders 应该是域名的列表（像 [\"relay.example.com\"]；不信任转发中转就不写，或者写 []）"
        );
        assert_eq!(e[2], "ChatGPT 的 d@x.com：不认得「mail_fwd」（能写的是 node、alias、mail_forwarders、gmail、gmail_password）");
        assert_eq!(
            e[3],
            "ChatGPT 的 e@x.com：mail_forwarders 和 Claude 的那一行写的不一样（按邮箱记，同一个邮箱的几种账号共用一份：写成一样的，或者只写一处）"
        );
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1,
            "accounts": {"codex": {"c@x.com": {"node": "US-A", "mail_forwarders": ["relay.example.com"]}}, "agy": {"c@x.com": "US-A"}}}"#,
        );
        assert_eq!(
            p.account_forwarders,
            [("c@x.com".to_string(), vec!["relay.example.com".to_string()])],
            "ChatGPT 的账号那一行写的"
        );
        // 几行写得一样（规整以后）：认，算一份
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1,
            "accounts": {"claude": {"e@x.com": {"node": "US-A", "mail_forwarders": ["relay.example.com"]}},
                         "codex": {"e@x.com": {"node": "US-A", "mail_forwarders": [" Relay.example.com "]}}}}"#,
        );
        assert_eq!(p.account_forwarders, [("e@x.com".to_string(), vec!["relay.example.com".to_string()])]);
        let a = d(r#"{"alias_n": {"claude": 2}, "config": {"accounts": {"claude": {"a@x.com": "US-A", "b@x.com": "US-A"}},
            "tool_aliases": {"claude": {"a@x.com": "Lab-1", "b@x.com": "Lab-2"}}, "aliases": {}, "mail_forwarders": ["relay.example.com"],
            "account_forwarders": {"b@x.com": ["c.example.org"]}, "nodes": null}}"#)
        .as_dict()
        .expect("对象");
        // 单独给 a 的规整（小写、去掉被盖住的）；b 写了 [] 是去掉；给每个账号的照旧
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1, "mail_forwarders": ["relay.example.com"],
            "accounts": {"claude": {"a@x.com": {"node": "US-A", "mail_forwarders": [" B.example.net ", "a.b.example.net"]},
                                    "b@x.com": {"node": "US-A", "mail_forwarders": []}}}}"#,
        );
        assert_eq!(p.account_forwarders, [("a@x.com".to_string(), vec!["b.example.net".to_string()])]);
        let b = candidate(&a, &p, "Lab");
        assert_eq!(js(&b.dict("config").expect("有").at("account_forwarders")), r#"{"a@x.com": ["b.example.net"]}"#);
        let ch = changes(&a, &b, &None, "Lab");
        assert_eq!(
            ch.lines,
            [
                "单独给账号 a@x.com 信任的转发中转：没有 → b.example.net（不安全）",
                "单独给账号 b@x.com 信任的转发中转：c.example.org（不安全） → 没有",
            ]
        );
        assert_eq!(ch.count, 2);
        assert!(forwarders(&a).widens(&forwarders(&b)), "a 单独多了 b.example.net：宽了");
        assert!(forwarders(&b).widens(&forwarders(&a)), "反过来 b 单独的又多了 c.example.org：也宽");
        // 去掉了的账号：单独给它的跟着去掉，只说去掉了这个账号
        let p2 = parsed(
            r#"{"kind": "cca-team-config", "version": 1, "mail_forwarders": ["relay.example.com"],
            "accounts": {"claude": {"a@x.com": {"node": "US-A", "alias": "Lab-1"}}}}"#,
        );
        let b2 = candidate(&a, &p2, "Lab");
        assert!(!b2.dict("config").expect("有").has("account_forwarders"));
        assert_eq!(changes(&a, &b2, &None, "Lab").lines, ["去掉 1 个账号：Claude b@x.com（各台设备上移出账号列表，登录信息保留）"]);
    }

    #[test]
    fn account_gmail_in_the_file() {
        // version 1 的写法（3.8.0、3.8.1 导出的）：账号里的 gmail、gmail_password，它在各台设备上用哪个 Gmail 收登录邮件；两个要一起写；
        // 说错处时不带密码
        let e = errs(
            r#"{"kind": "cca-team-config", "version": 1,
            "accounts": {"claude": {"a@x.com": {"node": "US-A", "gmail": "inbox@example.com"},
                                    "b@x.com": {"node": "US-A", "gmail_password": "abcdefghijklmnop"},
                                    "c@x.com": {"node": "US-A", "gmail": "not mail", "gmail_password": "abcdefghijklmnop"},
                                    "d@x.com": {"node": "US-A", "gmail": "d@example.com", "gmail_password": "abc def"}},
                         "codex": {"e@x.com": {"node": "US-A", "gmail": "e@example.com", "gmail_password": "abcdefghijklmnop"}},
                         "agy": {"e@x.com": {"node": "US-A", "gmail": "e@example.com", "gmail_password": "ponmlkjihgfedcba"}}}}"#,
        );
        assert_eq!(
            e,
            [
                "Claude 的 a@x.com：写了 gmail，没写 gmail_password（这个 Gmail 的应用专用密码）",
                "Claude 的 b@x.com：写了 gmail_password，没写 gmail（收登录邮件的 Gmail 地址）",
                "Claude 的 c@x.com：gmail 'not mail' 不像邮箱地址",
                "Claude 的 d@x.com：gmail_password 不对（Gmail 的应用专用密码：16 个字母，空格可以带着）",
                "Gemini 的 e@x.com：gmail、gmail_password 和 ChatGPT 的那一行写的不一样（按邮箱记，同一个邮箱的几种账号共用一份：写成一样的，或者只写一处）",
            ]
        );
        // 同一个邮箱几行写得一样：认（地址照小写、密码去掉空格以后比）；几个账号用同一个 Gmail、写的应用专用密码不一样：一个邮箱只有一个密码
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1,
            "accounts": {"codex": {"e@x.com": {"node": "US-A", "gmail": "in@example.com", "gmail_password": "abcdefghijklmnop"}},
                         "agy": {"e@x.com": {"node": "US-A", "gmail": "In@example.com", "gmail_password": "abcd efgh ijkl mnop"}}}}"#,
        );
        assert_eq!(p.mail.own.len(), 1);
        let e = errs(
            r#"{"kind": "cca-team-config", "version": 1,
            "accounts": {"claude": {"a@x.com": {"node": "US-A", "gmail": "in@example.com", "gmail_password": "abcdefghijklmnop"},
                                    "b@x.com": {"node": "US-A", "gmail": "in@example.com", "gmail_password": "ponmlkjihgfedcba"},
                                    "c@x.com": {"node": "US-A", "gmail": "in@example.com", "gmail_password": "qrstuvwxyzabcdef"}}}}"#,
        );
        assert_eq!(e, ["a@x.com、b@x.com 收登录邮件的 Gmail 都是 in@example.com，写的应用专用密码不一样（一个邮箱只有一个应用专用密码：写成一样的）"]);
        let a = d(r#"{"alias_n": {"claude": 2}, "config": {"accounts": {"claude": {"a@x.com": "US-A", "b@x.com": "US-A"}},
            "tool_aliases": {"claude": {"a@x.com": "Lab-1", "b@x.com": "Lab-2"}}, "aliases": {},
            "account_gmail": {"a@x.com": {"user": "inbox.a@example.com", "password": "abcdefghijklmnop"},
                              "b@x.com": {"user": "inbox.b@example.com", "password": "abcdefghijklmnop"}}, "nodes": null}}"#)
        .as_dict()
        .expect("对象");
        // a 换了密码、b 去掉、新加的 c 带着（地址照小写认、密码去掉空格）
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 1,
            "accounts": {"claude": {"a@x.com": {"node": "US-A", "gmail": "inbox.a@example.com", "gmail_password": "ponm lkji hgfe dcba"},
                                    "b@x.com": "US-A",
                                    "c@x.com": {"node": "US-A", "gmail": " Inbox.C@Example.com ", "gmail_password": "abcdefghijklmnop"}}}}"#,
        );
        assert_eq!(
            p.mail.own.iter().map(|(e, g)| (e.as_str(), g.user.as_str())).collect::<Vec<_>>(),
            [("a@x.com", "inbox.a@example.com"), ("c@x.com", "inbox.c@example.com")]
        );
        let b = candidate(&a, &p, "Lab");
        assert_eq!(
            js(&b.dict("config").expect("有").at("account_gmail")),
            r#"{"a@x.com": {"user": "inbox.a@example.com", "password": "ponmlkjihgfedcba"}, "c@x.com": {"user": "inbox.c@example.com", "password": "abcdefghijklmnop"}}"#
        );
        let ch = changes(&a, &b, &None, "Lab");
        assert_eq!(
            ch.lines,
            [
                "加 1 个账号：Claude c@x.com（US-A）",
                "账号 b@x.com 收登录邮件的 Gmail：inbox.b@example.com → 没有",
                "账号 c@x.com 收登录邮件的 Gmail：没有 → inbox.c@example.com",
                "收登录邮件的 Gmail inbox.a@example.com 换了应用专用密码（用它的账号：a@x.com）",
                "! 文件里给的应用专用密码这里不登录 Gmail 核对：写错了的话，各台设备上登录时才会说（cca team mail 改的会先核对）",
            ]
        );
        assert_eq!(ch.count, 4);
        assert!(!ch.lines.iter().any(|l| l.contains("ponm") || l.contains("abcdefgh")), "不说密码");
        assert_eq!(changes(&b, &candidate(&b, &p, "Lab"), &None, "Lab").count, 0, "一样的：不算改动");
        // 去掉了的账号：给它的 Gmail 跟着去掉，只说去掉了这个账号
        let p2 = parsed(r#"{"kind": "cca-team-config", "version": 1, "accounts": {"claude": {"b@x.com": "US-A"}}}"#);
        let b2 = candidate(&a, &p2, "Lab");
        assert!(!b2.dict("config").expect("有").has("account_gmail"));
        assert_eq!(
            changes(&a, &b2, &None, "Lab").lines,
            [
                "去掉 1 个账号：Claude a@x.com（各台设备上移出账号列表，登录信息保留）",
                "改别名：Claude b@x.com：Lab-2 → Lab-1",
                "账号 b@x.com 收登录邮件的 Gmail：inbox.b@example.com → 没有"
            ],
            "b 排到了第 1 个、没写别名：照位置是 Lab-1"
        );
    }

    #[test]
    fn login_passwords_in_the_file() {
        // version 3（3.8.9 起）：ChatGPT、Antigravity 账号那一行的 password 是它的登录密码，按工具记（同一个邮箱的两种账号各写各的）；
        // Claude 的登录不用密码。说错处时不带密码
        let long = "x".repeat(PW_MAX + 1);
        let e = errs(&format!(
            r#"{{"kind": "cca-team-config", "version": 3,
            "accounts": {{"claude": {{"a@x.com": {{"node": "US-A", "password": "pw-a"}}}},
                         "codex": {{"b@x.com": {{"node": "US-A", "password": ""}}, "c@x.com": {{"node": "US-A", "password": "two\nlines"}},
                                   "d@x.com": {{"node": "US-A", "password": 12345678}}, "g@x.com": {{"node": "US-A", "pasword": "pw-g"}}}},
                         "agy": {{"e@x.com": {{"node": "US-A", "password": "{long}"}}}}}}}}"#
        ));
        let bad = "password 应该是登录密码（一行字，不能是空的，最长 256 个字节）";
        assert_eq!(
            e,
            [
                "Claude 的 a@x.com：Claude 账号的登录不用密码（登录邮件里的链接），不写 password".to_string(),
                format!("ChatGPT 的 b@x.com：{bad}"),
                format!("ChatGPT 的 c@x.com：{bad}"),
                format!("ChatGPT 的 d@x.com：{bad}"),
                "ChatGPT 的 g@x.com：不认得「pasword」（能写的是 node、alias、mail_forwarders、verify_inbox、password）"
                    .to_string(),
                format!("Gemini 的 e@x.com：{bad}"),
            ]
        );
        assert!(!e.iter().any(|l| l.contains("pw-") || l.contains("xxxx")), "不说密码");
        assert_eq!(
            errs(
                r#"{"kind": "cca-team-config", "version": 2, "accounts": {"agy": {"e@x.com": {"node": "US-A", "password": "pw"}}}}"#
            ),
            ["Gemini 的 e@x.com：password 是 version 3 的写法（3.8.9 起）：version 写 3"]
        );
        assert_eq!(
            errs(
                r#"{"kind": "cca-team-config", "version": 3, "accounts": {"claude": {"a@x.com": {"node": "US-A", "pasword": "pw"}}}}"#
            ),
            ["Claude 的 a@x.com：不认得「pasword」（能写的是 node、alias、mail_forwarders、verify_inbox）"],
            "Claude 的那一行不列 password"
        );
        // 合格的：空格照原样留着（密码里可以有空格），照工具、邮箱排好
        let p = parsed(
            r#"{"kind": "cca-team-config", "version": 3,
            "accounts": {"agy": {"f@x.com": "US-A", "e@x.com": {"node": "US-A", "password": "g-pw"}},
                         "codex": {"e@x.com": {"node": "US-A", "password": " pass word "}}}}"#,
        );
        assert_eq!(
            p.login_passwords,
            [("codex", "e@x.com".to_string(), " pass word ".to_string()), ("agy", "e@x.com".to_string(), "g-pw".to_string())]
        );
        // 换上：a 里 agy 的 e 是旧密码、f 有密码；文件里 f 没写（去掉）、Codex 的 e 新设上
        let a = d(r#"{"alias_n": {"codex": 1, "agy": 2}, "config": {"accounts": {"codex": {"e@x.com": "US-A"}, "agy": {"e@x.com": "US-A", "f@x.com": "US-A"}},
            "tool_aliases": {"codex": {"e@x.com": "Lab-1"}, "agy": {"e@x.com": "Lab-1", "f@x.com": "Lab-2"}}, "aliases": {},
            "login_passwords": {"agy": {"e@x.com": "old-pw", "f@x.com": "f-pw"}}, "nodes": null}}"#)
        .as_dict()
        .expect("对象");
        let b = candidate(&a, &p, "Lab");
        assert_eq!(
            js(&b.dict("config").expect("有").at("login_passwords")),
            r#"{"codex": {"e@x.com": " pass word "}, "agy": {"e@x.com": "g-pw"}}"#
        );
        let ch = changes(&a, &b, &None, "Lab");
        assert_eq!(
            ch.lines,
            [
                "改别名：Gemini f@x.com：Lab-2 → Lab-1、Gemini e@x.com：Lab-1 → Lab-2",
                "ChatGPT e@x.com 的登录密码：设上（登录时在专属的 Chrome 里自动填）",
                "Gemini e@x.com 的登录密码：换了",
                "Gemini f@x.com 的登录密码：去掉（登录时自己输）",
                "! 登录密码这里不核对：写错了的话，登录时自动填进去对方不认（登录的那台设备上会说，改成自己输）",
            ]
        );
        assert_eq!(ch.count, 5);
        assert!(!ch.lines.iter().any(|l| l.contains("pass word") || l.contains("g-pw") || l.contains("old-pw")), "不说密码");
        assert_eq!(changes(&b, &candidate(&b, &p, "Lab"), &None, "Lab").count, 0, "一样的：不算改动");
        // 导出：每一行写自己的（Codex 和 Antigravity 的 e 各是各的）；没有密码的那一行不写
        let (accounts, _) = export_accounts(&b.dict("config").expect("有"), &Dict::new(), "Lab");
        assert_eq!(
            js(&V::Dict(accounts)),
            concat!(
                r#"{"claude": {}, "codex": {"e@x.com": {"node": "US-A", "password": " pass word "}}, "#,
                r#""agy": {"f@x.com": {"node": "US-A"}, "e@x.com": {"node": "US-A", "password": "g-pw"}}}"#
            )
        );
        // 去掉了的账号：给它的密码跟着去掉，只说去掉了这个账号
        let p2 = parsed(
            r#"{"kind": "cca-team-config", "version": 3, "accounts": {"codex": {"e@x.com": {"node": "US-A", "password": " pass word "}}}}"#,
        );
        let b2 = candidate(&b, &p2, "Lab");
        assert!(!b2.dict("config").and_then(|c| c.dict("login_passwords")).is_some_and(|m| m.has("agy")));
        assert_eq!(
            changes(&b, &b2, &None, "Lab").lines,
            ["去掉 2 个账号：Gemini f@x.com、Gemini e@x.com（各台设备上移出账号列表，登录信息保留）"]
        );
    }

    #[test]
    fn phones_in_the_file() {
        // version 5（4.1.11 起）：账号写 ios_device（Swipt 里的设备名，按邮箱记），最外层的 ios_login 说手机接在哪台 Mac 上
        let file = |version: i64, accounts: &str, more: &str| {
            format!(r#"{{"kind": "cca-team-config", "version": {version}, "accounts": {accounts}{more}}}"#)
        };
        // 以前的写法里没有它：说 version 要写 5（不悄悄丢掉）
        assert_eq!(
            errs(&file(
                4,
                r#"{"claude": {"a@x.com": {"node": "US-A", "ios_device": "SE3-1"}}}"#,
                r#", "ios_login": {"ssh": "ops@192.0.2.10"}"#
            )),
            [
                "Claude 的 a@x.com：ios_device 是 version 5 的写法（4.1.11 起）：version 写 5",
                "ios_login（在 iPhone 上登录）是 version 5 的写法（4.1.11 起）：version 写 5",
            ]
        );
        // 写错的一处一句；带令牌的网址不照抄出来
        let e = errs(&file(
            5,
            r#"{"claude": {"a@x.com": {"node": "US-A", "ios_device": "http://tok-1@192.0.2.10:62078"}, "b@x.com": {"node": "US-A", "ios_device": 1},
                "c@x.com": {"node": "US-A", "ios_device": "SE3-3"}, "d@x.com": {"node": "US-A", "ios_devices": "SE3-4"}},
                "codex": {"c@x.com": {"node": "US-A", "ios_device": "SE3-4"}}}"#,
            r#", "ios_login": {"ssh": "ops at mac", "config_home": "swipt", "ssh_key": "~/.ssh/x", "devices": {}, "later": 1}"#,
        ));
        assert_eq!(
            e,
            [
                "Claude 的 a@x.com：ios_device 不对：设备标识里不能直接带访问令牌（先在 swipt 里配好设备别名，或用 --swipt-config 指定配置目录）",
                "Claude 的 b@x.com：ios_device 应该是 Swipt 里的设备名（像 \"iPhone-SE3-1\"；不指定就不写）",
                "Claude 的 d@x.com：不认得「ios_devices」（能写的是 node、alias、mail_forwarders、verify_inbox、ios_device）",
                "ChatGPT 的 c@x.com：ios_device 和 Claude 的那一行写的不一样（按邮箱记，同一个邮箱的几种账号共用一份：写成一样的，或者只写一处）",
                "ios_login 的 ssh：SSH 地址写成 [用户@]主机[:端口]，不能有空格",
                "ios_login 的 config_home：Swipt 配置目录要写手机接着的那台 Mac 上的完整路径（/… 或者 ~/…）",
                "ios_login 的 ssh_key 是 version 6 的写法（4.1.13 起）：version 写 6",
                "ios_login 里不写 devices：哪个账号用哪台手机，在那个账号里写 \"ios_device\"",
                "ios_login 里不认得「later」（能写的是 ssh、ssh_key、config_home、resolver、hub_port、hub_token_file、known_hosts、resolver_over_ssh、auto）",
            ]
        );
        assert!(!e.iter().any(|l| l.contains("tok-1")), "不说令牌");
        // 合格的：首尾空格去掉，"" 是没指定，几处写一样的算一处
        let p = parsed(&file(
            5,
            r#"{"claude": {"b@x.com": {"node": "US-A", "ios_device": " SE3-2 "}, "a@x.com": {"node": "US-A", "ios_device": ""}},
                "codex": {"b@x.com": {"node": "US-A", "ios_device": "SE3-2"}, "a@x.com": {"node": "US-A", "ios_device": "iPhone SE3-1"}},
                "agy": {"c@x.com": {"node": "US-A", "ios_device": null}}}"#,
            r#", "ios_login": {"ssh": "ops@192.0.2.10:22", "config_home": "~/.config/swipt x/*"}"#,
        ));
        let dev = |e: &str, d: &str| (e.to_string(), d.to_string());
        assert_eq!(p.ios.devices, [dev("a@x.com", "iPhone SE3-1"), dev("b@x.com", "SE3-2")]);
        // 换上：b 原来是另一台，c 原来有、现在没写；手机接在哪也换了
        let a = d(r#"{"config": {"accounts": {"claude": {"b@x.com": "US-A", "a@x.com": "US-A"}, "codex": {"b@x.com": "US-A", "a@x.com": "US-A"},
            "agy": {"c@x.com": "US-A"}}, "tool_aliases": {}, "aliases": {}, "nodes": null,
            "ios_login": {"devices": {"b@x.com": "SE3-9", "c@x.com": "SE3-3", "gone@x.com": "SE3-8"}}}}"#)
        .as_dict()
        .expect("对象");
        default_aliases(&a, "Lab");
        let b = candidate(&a, &p, "Lab");
        let ch = changes(&a, &b, &None, "Lab");
        assert_eq!(
            ch.lines,
            [
                "账号 a@x.com 在哪台 iPhone 上登录：没指定 → iPhone SE3-1",
                "账号 b@x.com 在哪台 iPhone 上登录：SE3-9 → SE3-2",
                "账号 c@x.com 在哪台 iPhone 上登录：SE3-3 → 没指定",
                "登录用的 iPhone 怎么连：各台设备自己配 → ops@192.0.2.10:22（Swipt 配置目录 ~/.config/swipt x/*）",
            ]
        );
        assert_eq!(ch.count, 4);
        assert_eq!(changes(&b, &candidate(&b, &p, "Lab"), &None, "Lab").count, 0, "一样的：不算改动");
        // 导出：写在这个邮箱排在最前面的那一行，version 5；原样导回去没有改动。没写手机接在哪台 Mac 上的提醒一句
        let cfg = b.dict("config").expect("有");
        let (accounts, _) = export_accounts(&cfg, &Dict::new(), "Lab");
        assert_eq!(
            js(&V::Dict(accounts.clone())),
            concat!(
                r#"{"claude": {"b@x.com": {"node": "US-A", "ios_device": "SE3-2"}, "a@x.com": {"node": "US-A", "ios_device": "iPhone SE3-1"}}, "#,
                r#""codex": {"b@x.com": {"node": "US-A"}, "a@x.com": {"node": "US-A"}}, "agy": {"c@x.com": {"node": "US-A"}}}"#
            )
        );
        let back = dict! { "kind" => KIND, "version" => 5, "accounts" => accounts };
        let ch = changes(&b, &candidate(&b, &parse(&V::Dict(back)).expect("能导回去"), "Lab"), &None, "Lab");
        assert_eq!(ch.count, 1);
        assert_eq!(ch.lines[0], "登录用的 iPhone 怎么连：ops@192.0.2.10:22（Swipt 配置目录 ~/.config/swipt x/*） → 各台设备自己配");
        assert!(ch.lines[1].starts_with("! 没写登录用的 iPhone 接在哪台 Mac 上"), "{:?}", ch.lines);
        // 去掉了的账号：跟着去掉，只说去掉了这个账号
        let p2 = parsed(&file(
            5,
            r#"{"claude": {"b@x.com": {"node": "US-A", "ios_device": "SE3-2"}}}"#,
            r#", "ios_login": {"ssh": "ops@192.0.2.10:22", "config_home": "~/.config/swipt x/*"}"#,
        ));
        let b2 = candidate(&b, &p2, "Lab");
        assert_eq!(
            js(&b2.dict("config").expect("有").at("ios_login")),
            r#"{"devices": {"b@x.com": "SE3-2"}, "ssh": "ops@192.0.2.10:22", "config_home": "~/.config/swipt x/*"}"#
        );
        assert!(!changes(&b, &b2, &None, "Lab").lines.iter().any(|l| l.contains("iPhone")));
    }

    #[test]
    fn how_to_reach_the_phones_in_the_file() {
        // version 6（4.1.13 起）：ios_login 里有 `cca ios setup` 的那几项
        let file = |version: i64, ios: &str| {
            format!(
                r#"{{"kind": "cca-team-config", "version": {version}, "accounts": {{"claude": {{"a@x.com": "US-A"}}}}, "ios_login": {ios}}}"#
            )
        };
        let all = r#"{"ssh": "ops@192.0.2.10", "ssh_key": "~/.ssh/phones", "config_home": "~/.config/swipt/cli/*", "resolver": "~/bin/find-phone", "hub_port": 9000, "hub_token_file": "~/hub", "auto": false}"#;
        let p = parsed(&file(6, all));
        assert!(p.ios.manual && p.ios.devices.is_empty() && p.ios.host.hub_port == Some(9000));
        assert_eq!(parsed(&file(6, r#"{"ssh": "", "hub_port": null, "auto": true}"#)).ios, TeamIos::default(), "都是没指定");
        assert_eq!(
            errs(&file(
                6,
                r#"{"ssh_key": "id_ed25519", "resolver": "/bin/sh", "hub_port": "9000", "hub_token_file": 1, "auto": "off", "config_home": 2}"#
            )),
            [
                "ios_login 的 ssh_key：写 SSH 私钥本身（-----BEGIN OPENSSH PRIVATE KEY----- 那一整段），或者它在各台设备上的完整路径（/… 或者 ~/…）",
                "ios_login 的 resolver：设备解析程序要写它自己的路径（不能是系统自带的程序、shell、脚本解释器，也不能带 ..）",
                "ios_login 的 hub_port 应该是端口（1–65535 的数字），不是 '9000'",
                "ios_login 的 hub_token_file 应该是一行字，不是 1",
                "ios_login 的 auto 应该是 true 或者 false，不是 'off'",
                "ios_login 的 config_home 应该是一行字，不是 2",
            ]
        );
        assert_eq!(
            errs(&file(6, r#"{"hub_port": 70000}"#)),
            ["ios_login 的 hub_port：Hub 端口是 1–65535 之间的数字（留空用默认 8923）"]
        );
        // 换上：说改成了什么，新的设备解析程序另外提醒一句；再导一遍没有改动
        let a = d(r#"{"config": {"accounts": {"claude": {"a@x.com": "US-A"}}, "tool_aliases": {}, "aliases": {}, "nodes": null}}"#)
            .as_dict()
            .expect("对象");
        default_aliases(&a, "Lab");
        let b = candidate(&a, &p, "Lab");
        let ch = changes(&a, &b, &None, "Lab");
        assert_eq!((ch.count, ch.lines.len()), (1, 2), "{:?}", ch.lines);
        assert!(
            ch.lines[0].starts_with("登录用的 iPhone 怎么连：各台设备自己配 → ops@192.0.2.10（Swipt 配置目录"),
            "{:?}",
            ch.lines
        );
        assert!(ch.lines[0].ends_with("；没写 --ios 时不走手机") && ch.lines[1].starts_with("! 设备解析程序 ~/bin/find-phone"));
        assert_eq!(changes(&b, &candidate(&b, &p, "Lab"), &None, "Lab").lines, Vec::<String>::new());
        let saved = b.dict("config").expect("有").dict("ios_login").expect("有");
        assert_eq!(js(&V::Dict(saved)), all);
    }

    #[test]
    fn the_ssh_key_itself_in_the_file() {
        // version 9（4.1.19 起）：ssh_key 能写私钥本身，known_hosts 是那台 Mac 的主机密钥
        let dir = TempDir::new().expect("有临时目录");
        let gen = |name: &str, more: &[&str]| keygen(&dir.path, name, more);
        let key = Key::read(&gen("phones", &["-t", "ed25519", "-N", ""])).expect("刚生成的");
        let locked = read_text(&gen("locked", &["-t", "ed25519", "-N", "hunter22"])).expect("刚生成的");
        let public = read_text(&format!("{}.pub", gen("host", &["-t", "ed25519", "-N", ""]))).expect("刚生成的");
        let known = HostKey::parse(&public).expect("是公钥");
        let file = |version: i64, ios: Dict| dict! { "kind" => KIND, "version" => version, "accounts" => dict! { "claude" => dict! { "a@x.com" => "US-A" } }, "ios_login" => ios };
        let ios = |k: &str, h: &str| dict! { "ssh" => "ops@192.0.2.10", "ssh_key" => k, "known_hosts" => h };
        let errs = |doc: Dict| parse(&V::Dict(doc)).err().expect("不对");
        // 以前的 version 里不收，说写 9；写错的说为什么，不带私钥
        assert_eq!(
            errs(file(8, ios(key.text(), &public))),
            [
                "ios_login 的 ssh_key 写 SSH 私钥本身是 version 9 的写法（4.1.19 起）：version 写 9",
                "ios_login 的 known_hosts 是 version 9 的写法（4.1.19 起）：version 写 9",
            ]
        );
        let e = errs(file(9, ios(&locked, "SHA256:x")));
        assert!(e[0].starts_with("ios_login 的 ssh_key：带着口令，各台设备上没人能输") && e.len() == 2, "{e:?}");
        assert!(e[1].starts_with("ios_login 的 known_hosts：写成 ssh-ed25519 AAAA…"), "{e:?}");
        assert!(errs(file(9, ios(&public, "")))[0].contains("这是公钥"));
        assert_eq!(
            errs(file(9, dict! { "known_hosts" => public.as_str() })),
            ["ios_login 的 known_hosts 要和 ssh 一起写（它是哪台 Mac 的主机密钥）"]
        );
        // 换上：说改成了什么（只有指纹），提醒拿到的设备都能登录那台 Mac；贴成一行的也是它
        let a = d(r#"{"config": {"accounts": {"claude": {"a@x.com": "US-A"}}, "tool_aliases": {}, "aliases": {}, "nodes": null,
            "ios_login": {"ssh": "ops@192.0.2.10", "ssh_key": "~/.ssh/phones"}}}"#)
        .as_dict()
        .expect("对象");
        default_aliases(&a, "Lab");
        let p = parse(&V::Dict(file(9, ios(&key.text().replace('\n', " "), "")))).expect("能导入");
        let b = candidate(&a, &p, "Lab");
        let ch = changes(&a, &b, &None, "Lab");
        assert_eq!(ch.count, 1);
        assert_eq!(
            ch.lines[0],
            format!("登录用的 iPhone 怎么连：ops@192.0.2.10（SSH 私钥 ~/.ssh/phones） → ops@192.0.2.10（SSH 私钥 {}）", key.fp)
        );
        assert!(ch.lines[1].starts_with(&format!("! SSH 私钥 {} 会发给", key.fp)) && ch.lines[1].contains("登录 ops@192.0.2.10"));
        assert!(ch.lines[2].starts_with("! 没写那台 Mac 的主机密钥") && ch.lines.len() == 3, "{:?}", ch.lines);
        // 补上主机密钥：私钥没变，不再提醒
        let p = parse(&V::Dict(file(9, ios(key.text(), &public)))).expect("能导入");
        let c = candidate(&b, &p, "Lab");
        let ch = changes(&b, &c, &None, "Lab");
        assert_eq!((ch.count, ch.lines.len()), (1, 1), "{:?}", ch.lines);
        // 导出：私钥写在 ssh_key，version 9；原样导回去没有改动。去掉了它们就还写以前的 version
        let out = export_doc(&lab(), &c);
        assert_eq!(out.get("version").and_then(|v| v.as_int()), Some(9));
        assert_eq!(js(&out.at("ios_login")), js(&V::Dict(ios(key.text(), &known.line()))));
        assert_eq!(changes(&c, &candidate(&c, &parse(&V::Dict(out)).expect("能导回去"), "Lab"), &None, "Lab").count, 0);
        assert_eq!(export_doc(&lab(), &a).get("version").and_then(|v| v.as_int()), Some(6), "只写了路径的");
        // 整段贴进引号里、中间直接换行的（不是合法的 JSON）也读得了
        let pasted = js(&V::Dict(file(9, ios("那把私钥", &public)))).replace("那把私钥", &format!("\n{}", key.text()));
        let at = path::join(&dir.path, "team.json");
        std::fs::write(&at, &pasted).expect("写得了");
        assert!(json::loads(&pasted).is_err());
        assert_eq!(read_parsed(&at).ok().and_then(|(p, _)| p.ios.creds.key), Some(key));
    }

    #[test]
    fn a_program_on_the_phones_mac_in_the_file() {
        // version 10：设备解析程序在手机接着的那台 Mac 上，各台设备经 SSH 用它
        let file = |version: i64, ios: &str| {
            format!(
                r#"{{"kind": "cca-team-config", "version": {version}, "accounts": {{"claude": {{"a@x.com": "US-A"}}}}, "ios_login": {ios}}}"#
            )
        };
        let all = r#"{"ssh": "ops@192.0.2.10", "resolver": "~/bin/find-phone", "resolver_over_ssh": true}"#;
        assert_eq!(errs(&file(9, all)), ["ios_login 的 resolver_over_ssh 是 version 10 的写法：version 写 10"]);
        let alone = "ios_login 的 resolver_over_ssh 要和 ssh、resolver 一起写（设备解析程序在哪台 Mac 上、它在那里的路径）";
        for ios in [
            r#"{"resolver_over_ssh": true}"#,
            r#"{"ssh": "ops@192.0.2.10", "resolver": "", "resolver_over_ssh": true}"#,
            r#"{"resolver": "~/bin/find-phone", "resolver_over_ssh": true}"#,
        ] {
            assert_eq!(errs(&file(10, ios)), [alone], "{ios}");
        }
        assert_eq!(
            errs(&file(10, r#"{"ssh": "ops at mac", "resolver": "/bin/sh", "resolver_over_ssh": true, "auto": 1}"#)).len(),
            3,
            "写错的各说一句，不再说没写"
        );
        assert_eq!(
            errs(&file(10, r#"{"resolver_over_ssh": "yes"}"#)),
            ["ios_login 的 resolver_over_ssh 应该是 true 或者 false，不是 'yes'"]
        );
        assert_eq!(parsed(&file(10, r#"{"resolver_over_ssh": false}"#)).ios, TeamIos::default());
        // 换上：先是各台设备上的，改成那台 Mac 上的；提醒那里要有它，换了一台 Mac 也提醒
        let a = d(r#"{"config": {"accounts": {"claude": {"a@x.com": "US-A"}}, "tool_aliases": {}, "aliases": {}, "nodes": null,
            "ios_login": {"ssh": "ops@192.0.2.10", "resolver": "~/bin/find-phone"}}}"#)
        .as_dict()
        .expect("对象");
        default_aliases(&a, "Lab");
        let b = candidate(&a, &parsed(&file(10, all)), "Lab");
        let ch = changes(&a, &b, &None, "Lab");
        assert_eq!((ch.count, ch.lines.len()), (1, 2), "{:?}", ch.lines);
        assert_eq!(
            ch.lines[0],
            "登录用的 iPhone 怎么连：ops@192.0.2.10（设备解析程序 ~/bin/find-phone） → ops@192.0.2.10（那台 Mac 上的设备解析程序 ~/bin/find-phone）"
        );
        assert!(ch.lines[1].starts_with("! 设备解析程序 ~/bin/find-phone 要在 ops@192.0.2.10 上放好"), "{:?}", ch.lines);
        let c = candidate(&b, &parsed(&file(10, &all.replace("2.10", "2.99"))), "Lab");
        assert!(changes(&b, &c, &None, "Lab").lines[1].contains("要在 ops@192.0.2.99 上放好"));
        // 改回各台设备上的：又要那里的人同意
        assert!(changes(&b, &a, &None, "Lab").lines[1].starts_with("! 设备解析程序 ~/bin/find-phone 在各台设备上运行"));
        // 导出是 version 10，原样导回去没有改动；没用它的还写以前的 version
        let out = export_doc(&lab(), &b);
        assert_eq!(out.at("version").as_int(), Some(10));
        assert_eq!(js(&out.at("ios_login")), all);
        assert_eq!(changes(&b, &candidate(&b, &parse(&V::Dict(out)).expect("能导回去"), "Lab"), &None, "Lab").count, 0);
        assert_eq!(export_doc(&lab(), &a).at("version").as_int(), Some(6));
    }

    #[test]
    fn relay_in_the_file() {
        let nodes = r#""nodes": {"group": "AI", "proxies": [{"name": "US-A", "type": "socks5", "server": "192.0.2.10", "port": 1080},
            {"name": "HK-A", "type": "socks5", "server": "192.0.2.11", "port": 1080},
            {"name": "SG-CF", "type": "socks5", "server": "192.0.2.12", "port": 443}]}"#;
        let file = |version: i64, relay: &str| {
            format!(
                r#"{{"kind": "cca-team-config", "version": {version}, "accounts": {{"claude": {{"a@x.com": "US-A"}}}}, {nodes}, "relay": {relay}}}"#
            )
        };
        // 以前的写法里没有它：说 version 要写 4（不悄悄丢掉）
        assert_eq!(errs(&file(3, r#"{"nodes": [{"name": "HK-A"}]}"#)), ["relay（代理中转）是 version 4 的写法：version 写 4"]);
        // 写错的一处一句
        assert!(errs(&file(4, "[]"))[0].starts_with("relay 应该是 {"));
        assert!(errs(&file(4, r#"{"nodes": []}"#))[0].starts_with("relay 应该是 {"));
        assert_eq!(
            errs(&file(
                4,
                r#"{"nodes": [{"name": "HK-A", "kind": "ws", "ip": 1}, {"name": "HK-A"}, "SG-CF"], "via": "US-A", "use": 1}"#
            )),
            [
                "relay 里不认得「use」（能写的是 nodes、via）",
                "中转「HK-A」的 kind 应该是 proxy（普通节点）或者 cf（走 Cloudflare）",
                "中转「HK-A」里不认得「ip」（能写的是 name、kind）",
                "relay.nodes 里「HK-A」写了两次",
                "relay.nodes 里的 'SG-CF' 应该是 {\"name\": 节点, \"kind\": \"proxy\" 或者 \"cf\"}",
                "relay.via 应该是节点名字的列表（不写就是除了中转都经中转连）",
            ]
        );
        assert_eq!(
            errs(&file(4, r#"{"nodes": [{"name": "HK-B"}], "via": ["US-A", "US-Z"]}"#)),
            ["中转「HK-B」不是 nodes 里定义的节点", "要经中转的「US-Z」不是 nodes 里定义的节点"]
        );
        // 换上、列改动、导出、原样导回去
        let a =
            d(&format!(r#"{{"config": {{"accounts": {{"claude": {{"a@x.com": "US-A"}}}}, {nodes}}}}}"#)).as_dict().expect("对象");
        let p = parsed(&file(4, r#"{"nodes": [{"name": "SG-CF", "kind": "cf"}, {"name": "HK-A"}]}"#));
        let b = candidate(&a, &p, "Lab");
        let ch = changes(&a, &b, &None, "Lab");
        assert_eq!(
            (ch.lines, ch.count),
            (vec!["代理中转：没有 → SG-CF（走 Cloudflare）、HK-A；别的节点都经中转连".to_string()], 1)
        );
        let out = export_doc(&lab(), &b);
        assert_eq!(out.at("version").as_int(), Some(4));
        assert_eq!(js(&out.at("relay")), r#"{"nodes": [{"name": "SG-CF", "kind": "cf"}, {"name": "HK-A", "kind": "proxy"}]}"#);
        let same = parse(&V::Dict(out)).expect("导出的能导回去");
        assert_eq!(changes(&b, &candidate(&b, &same, "Lab"), &None, "Lab").count, 0);
        // 没写 relay 的文件：中转去掉，导出的又是 1
        let p = parsed(&format!(
            r#"{{"kind": "cca-team-config", "version": 1, "accounts": {{"claude": {{"a@x.com": "US-A"}}}}, {nodes}}}"#
        ));
        let c = candidate(&b, &p, "Lab");
        assert_eq!(changes(&b, &c, &None, "Lab").lines, ["代理中转：SG-CF（走 Cloudflare）、HK-A；别的节点都经中转连 → 没有"]);
        let out = export_doc(&lab(), &c);
        assert!(!out.has("relay") && out.at("version").as_int() == Some(1));
    }

    /// 收验证邮件的邮箱那两项在 version v 的文件里叫什么：（默认的，应用专用密码）
    fn inbox_keys(v: i64) -> (&'static str, &'static str) {
        if v >= 8 {
            INBOX_KEYS
        } else {
            INBOX_KEYS_OLD
        }
    }

    #[test]
    fn inboxes_in_the_file() {
        // 应用专用密码一个收件邮箱写一次（最外层的 inbox_app_passwords），账号里只写用哪个（verify_inbox）；
        // 用自己的邮箱收的不写，自己的邮箱给别的账号收信、自己不用的写 false
        let a = d(r#"{"alias_n": {"claude": 3, "codex": 3, "agy": 1}, "config": {
              "accounts": {"claude": {"a@x.com": "US-A", "b@x.com": "US-A", "in@x.com": "US-A"},
                           "codex": {"in@x.com": "US-B", "c@x.com": "US-B", "o@x.com": "US-B"}, "agy": {"in@x.com": "US-A"}},
              "tool_aliases": {"claude": {"a@x.com": "Lab-1", "b@x.com": "Lab-2", "in@x.com": "Lab-3"},
                               "codex": {"in@x.com": "Lab-1", "c@x.com": "Lab-2", "o@x.com": "Lab-3"}, "agy": {"in@x.com": "Lab-1"}}, "aliases": {},
              "account_gmail": {"a@x.com": {"user": "in@x.com", "password": "abcdefghijklmnop"},
                                "b@x.com": {"user": "in@x.com", "password": "ponmlkjihgfedcba"},
                                "in@x.com": {"user": "in@x.com", "password": "abcdefghijklmnop"},
                                "c@x.com": {"user": "o@x.com", "password": "qrstuvwxyzabcdef"}}, "nodes": null}}"#)
        .as_dict()
        .expect("对象");
        let (accounts, inboxes) = export_accounts(&a.dict("config").expect("有"), &Dict::new(), "Lab");
        // 一个收件邮箱一个密码：以前的版本里 b 单独存的那个不写（照账号的先后取 a 的）
        assert_eq!(js(&V::Dict(inboxes.clone())), r#"{"in@x.com": "abcdefghijklmnop", "o@x.com": "qrstuvwxyzabcdef"}"#);
        assert_eq!(
            js(&V::Dict(accounts.clone())),
            concat!(
                r#"{"claude": {"a@x.com": {"node": "US-A", "verify_inbox": "in@x.com"}, "b@x.com": {"node": "US-A", "verify_inbox": "in@x.com"}, "#,
                r#""in@x.com": {"node": "US-A"}}, "codex": {"in@x.com": {"node": "US-B"}, "c@x.com": {"node": "US-B", "verify_inbox": "o@x.com"}, "#,
                r#""o@x.com": {"node": "US-B", "verify_inbox": false}}, "agy": {"in@x.com": {"node": "US-A"}}}"#
            )
        );
        // 导回去：一样的几项照旧，b 换成 a 的那个密码（一个收件邮箱一行，带着用它的账号）
        let doc = Dict::new();
        doc.set("kind", KIND);
        doc.set("version", VERSION);
        doc.set("accounts", accounts);
        doc.set("inbox_app_passwords", inboxes);
        let p = parse(&V::Dict(doc)).expect("导出的能导回去");
        let got = |p: &Parsed| -> Vec<(String, String, String)> {
            p.mail.own.iter().map(|(e, g)| (e.clone(), g.user.clone(), g.password.clone())).collect()
        };
        let want = |l: &[(&str, &str, &str)]| -> Vec<(String, String, String)> {
            l.iter().map(|(e, u, w)| (e.to_string(), u.to_string(), w.to_string())).collect()
        };
        assert_eq!(
            got(&p),
            want(&[
                ("a@x.com", "in@x.com", "abcdefghijklmnop"),
                ("b@x.com", "in@x.com", "abcdefghijklmnop"),
                ("c@x.com", "o@x.com", "qrstuvwxyzabcdef"),
                ("in@x.com", "in@x.com", "abcdefghijklmnop"),
            ])
        );
        let b = candidate(&a, &p, "Lab");
        let ch = changes(&a, &b, &None, "Lab");
        assert_eq!(
            ch.lines,
            [
                "收登录邮件的 Gmail in@x.com 换了应用专用密码（用它的账号：b@x.com）",
                "! 文件里给的应用专用密码这里不登录 Gmail 核对：写错了的话，各台设备上登录时才会说（cca team mail 改的会先核对）",
            ]
        );
        assert_eq!(ch.count, 1);
        assert_eq!(changes(&b, &candidate(&b, &p, "Lab"), &None, "Lab").count, 0, "一样的：不算改动");
        // 以前的文件（version 2 起，最外层叫 verify_inboxes）和现在的（version 8，叫 inbox_app_passwords）只差名字：读出来一样，写错的说它自己的名字
        for v in [2, VERSION] {
            let (dflt, pws) = inbox_keys(v);
            let file = |s: &str| s.replace("@V", &v.to_string()).replace("@PWS", pws);
            // 用自己的邮箱收的：不写 verify_inbox 也认，写了也行；写 false 的不用；地址照小写、密码去掉空格
            let p = parsed(&file(
                r#"{"kind": "cca-team-config", "version": @V,
                "@PWS": {" In@X.com ": "abcd efgh ijkl mnop", "self@x.com": "ponmlkjihgfedcba", "e@x.com": "qrstuvwxyzabcdef"},
                "accounts": {"claude": {"a@x.com": {"node": "US-A", "verify_inbox": "IN@x.com"}, "b@x.com": "US-A", "self@x.com": "US-A"},
                             "codex": {"in@x.com": {"node": "US-A", "verify_inbox": false}, "self@x.com": "US-A",
                                       "e@x.com": {"node": "US-A", "verify_inbox": "e@x.com"}},
                             "agy": {"in@x.com": "US-A"}}}"#,
            ));
            assert_eq!(
                got(&p),
                want(&[
                    ("a@x.com", "in@x.com", "abcdefghijklmnop"),
                    ("e@x.com", "e@x.com", "qrstuvwxyzabcdef"),
                    ("self@x.com", "self@x.com", "ponmlkjihgfedcba"),
                ])
            );
            // 写错的：一处一句，不带密码；写了不合格的收件邮箱，用它的账号那里不再说一遍
            let e = errs(&file(
                r#"{"kind": "cca-team-config", "version": @V,
                "@PWS": {"in@x.com": "abcdefghijklmnop", "IN@x.com": "abcdefghijklmnop", "bad": "abcdefghijklmnop",
                         "short@x.com": "abc", "unused@x.com": "abcdefghijklmnop"},
                "accounts": {"claude": {"a@x.com": {"node": "US-A", "gmail": "in@x.com", "gmail_password": "abcdefghijklmnop"},
                                        "b@x.com": {"node": "US-A", "verify_inbox": "nope@x.com"},
                                        "c@x.com": {"node": "US-A", "verify_inbox": "not mail"},
                                        "d@x.com": {"node": "US-A", "verify_inbox": true},
                                        "e@x.com": {"node": "US-A", "verify_inbox": "short@x.com"},
                                        "f@x.com": {"node": "US-A", "verify_inbox": "in@x.com"}},
                             "codex": {"f@x.com": {"node": "US-A", "verify_inbox": false}}}}"#,
            ));
            let also = if v >= 7 { "" } else { "，version 写 7" };
            assert_eq!(
                e,
                [
                    format!("{pws} 里的 IN@x.com：写了两次"),
                    format!("{pws} 里的 bad：不像邮箱地址"),
                    format!("{pws} 里 short@x.com 的应用专用密码不对（Gmail 的应用专用密码：16 个字母，空格可以带着）"),
                    format!("Claude 的 a@x.com：version 2 起不写 gmail：收验证邮件的邮箱写 verify_inbox，应用专用密码写在最外层的 {pws} 里"),
                    format!("Claude 的 a@x.com：version 2 起不写 gmail_password：收验证邮件的邮箱写 verify_inbox，应用专用密码写在最外层的 {pws} 里"),
                    format!("Claude 的 b@x.com：verify_inbox nope@x.com 没写在 {pws} 里（那里写它的应用专用密码）"),
                    "Claude 的 c@x.com：verify_inbox 'not mail' 不像邮箱地址".into(),
                    "Claude 的 d@x.com：verify_inbox 应该是收验证邮件的邮箱（不用就写 false）".into(),
                    "ChatGPT 的 f@x.com：verify_inbox 和 Claude 的那一行写的不一样（按邮箱记，同一个邮箱的几种账号共用一份：写成一样的，或者只写一处）".into(),
                    format!("{pws} 里的 unused@x.com：没有账号用它（哪个账号用它，就在那个账号里写 \"verify_inbox\": \"unused@x.com\"；要没写的账号都用它，就在最外层写 \"{dflt}\": \"unused@x.com\"{also}；不要了就删掉这一项）"),
                ]
            );
            assert!(!e.iter().any(|l| l.contains("abcdefgh")), "不说密码");
            assert_eq!(
                errs(&file(r#"{"kind": "cca-team-config", "version": @V, "@PWS": ["in@x.com"], "accounts": {}}"#)),
                [format!("{pws} 应该是 {{收验证邮件的邮箱: 应用专用密码}}")]
            );
        }
    }

    #[test]
    fn inbox_names_of_another_version() {
        // 最外层的两项在 version 8 换了名字：写成了另一套的，说改成什么，一处一句（值照样往下查，不会跟着说一串「没写应用专用密码」）
        let file = |v: i64, top: &str, a: &str| {
            errs(&format!(
                r#"{{"kind": "cca-team-config", "version": {v}, {top}, "accounts": {{"claude": {{"a@x.com": {{"node": "US-A"{a}}}}}}}}}"#
            ))
        };
        const OLD: &str = r#""verify_inbox": "in@x.com", "verify_inboxes": {"in@x.com": "abcdefghijklmnop"}"#;
        const NEW: &str = r#""default_verify_inbox": "in@x.com", "inbox_app_passwords": {"in@x.com": "abcdefghijklmnop"}"#;
        const ROW: &str = r#", "verify_inbox": "in@x.com""#;
        let renamed = [
            "最外层的 verify_inbox 从 version 8 起叫 default_verify_inbox：改成它",
            "最外层的 verify_inboxes 从 version 8 起叫 inbox_app_passwords：改成它",
        ];
        assert_eq!(file(8, OLD, ""), renamed);
        assert_eq!(file(8, OLD, ROW), renamed);
        // 照现在的名字写、忘了改 version 的：只说这一句，别的照 version 8 查（账号那一行的 verify_inbox 在 version 1 里也不另外说）
        const NEWER: &str = "default_verify_inbox、inbox_app_passwords 是 version 8 的写法（4.1.18 起）：version 写 8";
        for v in 1..8 {
            assert_eq!(file(v, NEW, ROW), [NEWER], "{v}");
        }
        // 以前导出的文件里照现在的名字加了一个默认的：连同要一起换的一次说完，说的都是现在的名字
        const DEFAULT: &str = r#""default_verify_inbox": "in@x.com""#;
        const ONE: &str = "default_verify_inbox 是 version 8 的写法（4.1.18 起）：version 写 8";
        for v in 2..8 {
            assert_eq!(
                file(v, &format!(r#"{DEFAULT}, "verify_inboxes": {{"in@x.com": "abcdefghijklmnop"}}"#), ""),
                [ONE, renamed[1]],
                "{v}"
            );
            assert_eq!(
                file(v, DEFAULT, ""),
                [ONE, "最外层的 default_verify_inbox in@x.com 没写在 inbox_app_passwords 里（那里写它的应用专用密码）"],
                "{v}"
            );
        }
        // version 1 里没有这几项：都指到现在的写法
        assert_eq!(
            file(1, r#""verify_inboxes": {"in@x.com": "abcdefghijklmnop"}"#, ROW),
            [
                "version 1 里不写 verify_inboxes：version 写 8，最外层的 verify_inboxes 改成 inbox_app_passwords，账号里收验证邮件的邮箱写 verify_inbox",
                "Claude 的 a@x.com：version 1 里不写 verify_inbox：version 写 8，应用专用密码写在最外层的 inbox_app_passwords 里",
            ]
        );
        // 两套都写了的：照这一版的名字读，另一套的说改掉
        let both = r#""inbox_app_passwords": {"in@x.com": "abcdefghijklmnop"}, "verify_inboxes": {"in@x.com": "abc"}"#;
        assert_eq!(file(8, both, ROW), [renamed[1]]);
        // 以前的文件，换了名字和 version 读出来一模一样
        let mail = |v: i64, top: &str| {
            parsed(&format!(
                r#"{{"kind": "cca-team-config", "version": {v}, {top}, "accounts": {{"claude": {{"a@x.com": "US-A", "in@x.com": "US-A"}}}}}}"#
            ))
            .mail
        };
        assert_eq!(mail(7, OLD), mail(8, NEW));
    }

    /// 一个地址一个密码：地址打头的 16 个字母
    fn inbox(u: &str) -> Gmail {
        Gmail { user: u.into(), password: format!("{}abcdefghijklmnop", u.split('@').next().unwrap_or_default())[..16].into() }
    }

    /// 一份只有账号和收验证邮件的邮箱的配置（admin.json 的样子）
    fn with_mail(accounts: &str, m: &TeamMail) -> Dict {
        let config = d(&format!(r#"{{"accounts": {accounts}, "nodes": null}}"#)).as_dict().expect("对象");
        m.put(&config);
        let a = dict! { "config" => config };
        default_aliases(&a, "Lab");
        a
    }

    /// 导出再读回来
    fn there_and_back(a: &Dict) -> Parsed {
        let config = a.dict("config").expect("有");
        let (accounts, inboxes) = export_accounts(&config, &Dict::new(), "Lab");
        let doc = dict! { "kind" => KIND, "version" => VERSION, "accounts" => accounts, "inbox_app_passwords" => inboxes };
        if let Some(g) = TeamMail::of(&config).default {
            doc.set("default_verify_inbox", g.user.as_str());
        }
        let text = js(&V::Dict(doc));
        parse(&d(&text)).unwrap_or_else(|e| panic!("导出的能导回去：{e:?} {text}"))
    }

    #[test]
    fn a_default_inbox_in_the_file() {
        // 最外层的 default_verify_inbox 是默认的，没写的账号都用它；单独设的写它的，说了不用的写 false；自己的邮箱写了应用专用密码、却用默认的，
        // 要写出来（不写的话照老规矩是用自己的）
        const ACCTS: &str = r#"{"claude": {"a@x.com": "US-A", "b@x.com": "US-A", "c@x.com": "US-A", "o@x.com": "US-A"},
                                "codex": {"a@x.com": "US-B", "s@x.com": "US-B"}, "agy": {"in@x.com": "US-A"}}"#;
        let own = |l: &[(&str, &str)]| -> Vec<(String, Gmail)> { l.iter().map(|(e, u)| (e.to_string(), inbox(u))).collect() };
        let off = |l: &[&str]| -> Vec<String> { l.iter().map(|e| e.to_string()).collect() };
        let m = TeamMail::new(Some(inbox("in@x.com")), own(&[("b@x.com", "o@x.com"), ("s@x.com", "s@x.com")]), off(&["c@x.com"]));
        let a = with_mail(ACCTS, &m);
        let (accounts, inboxes) = export_accounts(&a.dict("config").expect("有"), &Dict::new(), "Lab");
        assert_eq!(
            inboxes.keys().iter().map(|k| k.to_string()).collect::<Vec<_>>(),
            ["in@x.com", "o@x.com", "s@x.com"],
            "默认的在最前面"
        );
        let said = |t: &str, e: &str| accounts.dict(t).expect("有").dict(e).expect("有").get("verify_inbox").map(|v| js(&v));
        assert_eq!(
            [said("claude", "a@x.com"), said("codex", "a@x.com"), said("agy", "in@x.com"), said("codex", "s@x.com")],
            [None, None, None, None]
        );
        assert_eq!(
            [said("claude", "b@x.com"), said("claude", "c@x.com"), said("claude", "o@x.com")].map(|x| x.unwrap_or_default()),
            [r#""o@x.com""#, "false", r#""in@x.com""#]
        );
        assert_eq!(there_and_back(&a).mail, m);

        // 换掉会改什么：换了默认的一行，说现在几个账号用它；换成单独设的、不用的各一行；跟着默认的变的不一个个说
        let say = |from: &TeamMail, to: &TeamMail| {
            let ch = changes(&with_mail(ACCTS, from), &with_mail(ACCTS, to), &None, "Lab");
            (ch.count, ch.lines)
        };
        const WARN: &str =
            "! 文件里给的应用专用密码这里不登录 Gmail 核对：写错了的话，各台设备上登录时才会说（cca team mail 改的会先核对）";
        let none = TeamMail::default();
        let plain = TeamMail::new(Some(inbox("in@x.com")), Vec::new(), Vec::new());
        assert_eq!(
            say(&none, &plain),
            (1, vec!["默认的收登录邮件的 Gmail（没单独设的账号都用它）：没有 → in@x.com（6 个账号用它）".into(), WARN.into()])
        );
        assert_eq!(
            say(&plain, &m),
            (
                3,
                vec![
                    "账号 b@x.com 收登录邮件的 Gmail：in@x.com（默认的） → o@x.com".into(),
                    "账号 c@x.com 收登录邮件的 Gmail：in@x.com（默认的） → 没有".into(),
                    "账号 s@x.com 收登录邮件的 Gmail：in@x.com（默认的） → s@x.com".into(),
                    WARN.into()
                ]
            )
        );
        assert_eq!(
            say(&m, &none),
            (
                3,
                vec![
                    "默认的收登录邮件的 Gmail（没单独设的账号都用它）：in@x.com → 没有".into(),
                    "账号 b@x.com 收登录邮件的 Gmail：o@x.com → 没有".into(),
                    "账号 s@x.com 收登录邮件的 Gmail：s@x.com → 没有".into()
                ]
            )
        );
        // 原来就用着的那个成了默认的：地址、密码都没变，不用再提醒没核对过；原来单独设着它的不再单独说
        let each = TeamMail::new(None, own(&[("a@x.com", "o@x.com"), ("b@x.com", "o@x.com")]), Vec::new());
        let all = TeamMail::new(Some(inbox("o@x.com")), Vec::new(), off(&["s@x.com"]));
        assert_eq!(
            say(&each, &all),
            (1, vec!["默认的收登录邮件的 Gmail（没单独设的账号都用它）：没有 → o@x.com（5 个账号用它）".into()])
        );
        assert_eq!(
            say(&all, &each),
            (
                3,
                vec![
                    "默认的收登录邮件的 Gmail（没单独设的账号都用它）：o@x.com → 没有".into(),
                    "账号 a@x.com 收登录邮件的 Gmail：o@x.com（默认的） → o@x.com".into(),
                    "账号 b@x.com 收登录邮件的 Gmail：o@x.com（默认的） → o@x.com".into()
                ]
            )
        );
        // 只换了默认的那个的应用专用密码：一行，带着用它的账号
        let mut fresh = all.clone();
        fresh.set(None, Gmail { user: "o@x.com".into(), password: "newnewnewnewnewn".into() });
        assert_eq!(
            say(&all, &fresh),
            (
                1,
                vec![
                    format!(
                        "收登录邮件的 Gmail o@x.com 换了应用专用密码（用它的账号：{}）",
                        "a@x.com、b@x.com、c@x.com、in@x.com、o@x.com"
                    ),
                    WARN.into()
                ]
            )
        );
        // 新加的账号用默认的：加账号那一行说过了；单独设的另说
        let few = with_mail(r#"{"claude": {"a@x.com": "US-A"}}"#, &plain);
        let ch = changes(&few, &with_mail(r#"{"claude": {"a@x.com": "US-A", "n@x.com": "US-A"}}"#, &plain), &None, "Lab");
        assert_eq!((ch.count, ch.lines.iter().filter(|l| l.contains("Gmail")).count()), (1, 0), "{:?}", ch.lines);

        // 写错的说清楚；写 ""、false、null 是没有默认的。version 7（4.1.17）里它叫 verify_inbox，别的一样
        let file = |v: i64, x: &str| {
            let (dflt, pws) = inbox_keys(v);
            format!(
                r#"{{"kind": "cca-team-config", "version": {v}, "{dflt}": {x}, "{pws}": {{"in@x.com": "abcdefghijklmnop"}},
                "accounts": {{"claude": {{"a@x.com": {{"node": "US-A", "verify_inbox": "in@x.com"}}}}}}}}"#
            )
        };
        for v in [7, 8] {
            let (dflt, pws) = inbox_keys(v);
            assert_eq!(
                parsed(&file(v, r#"" IN@X.com ""#)).mail,
                TeamMail::new(Some(Gmail { user: "in@x.com".into(), password: "abcdefghijklmnop".into() }), Vec::new(), Vec::new())
            );
            for no in [r#""""#, "false", "null"] {
                let m = parsed(&file(v, no)).mail;
                assert!(m.default.is_none() && m.own.len() == 1, "{no}");
            }
            for (x, why) in [
                (r#""nope@x.com""#, format!(" nope@x.com 没写在 {pws} 里（那里写它的应用专用密码）")),
                (r#""not mail""#, " 'not mail' 不像邮箱地址".into()),
                ("true", " 应该是默认的收验证邮件的邮箱（没有就不写）".into()),
            ] {
                assert_eq!(errs(&file(v, x)), [format!("最外层的 {dflt}{why}")]);
            }
        }
        assert_eq!(
            errs(&file(6, r#""in@x.com""#)),
            ["最外层的 verify_inbox（默认的收验证邮件的邮箱）是 version 7 的写法（4.1.17 起）：version 写 7"]
        );
    }

    /// 各种组合（三个账号各自跟着默认的、不用、用自己的、用别的账号的、用外面的，没有默认的、默认的是一个账号自己的、是外面的）：导出再读回来都是
    /// 原样，和自己比没有改动，和别的比都说得出改了什么
    #[test]
    fn every_way_to_set_inboxes_goes_there_and_back() {
        const ACCTS: &str =
            r#"{"claude": {"a@x.com": "US-A", "b@x.com": "US-A"}, "codex": {"b@x.com": "US-B", "c@x.com": "US-B"}}"#;
        let who = ["a@x.com", "b@x.com", "c@x.com"];
        let mut all: Vec<TeamMail> = Vec::new();
        for n in 0..3 * 6usize.pow(3) {
            let default = [None, Some("c@x.com"), Some("out@y.com")][n % 3].map(inbox);
            let (mut own, mut off) = (Vec::new(), Vec::new());
            for (i, e) in who.iter().enumerate() {
                match n / 3 / 6usize.pow(i as u32) % 6 {
                    0 => {}
                    1 => off.push(e.to_string()),
                    2 => own.push((e.to_string(), inbox(e))),
                    3 => own.push((e.to_string(), inbox("c@x.com"))),
                    4 => own.push((e.to_string(), inbox("b@x.com"))),
                    _ => own.push((e.to_string(), inbox("out@y.com"))),
                }
            }
            let m = TeamMail::new(default, own, off);
            let a = with_mail(ACCTS, &m);
            assert_eq!(TeamMail::of(&a.dict("config").expect("有")), m);
            let back = there_and_back(&a).mail;
            assert_eq!(back, m);
            for e in who {
                assert_eq!(back.given(e), m.given(e));
            }
            if !all.contains(&m) {
                all.push(m);
            }
        }
        assert!(all.len() > 200, "{}", all.len());
        // 两两比：挑着来（每 7 个取一个），一样的没有改动，不一样的说得出来
        let some: Vec<(Dict, &TeamMail)> = all.iter().step_by(7).map(|m| (with_mail(ACCTS, m), m)).collect();
        for (a, x) in &some {
            for (b, y) in &some {
                let ch = changes(a, b, &None, "Lab");
                assert_eq!(ch.count == 0, x == y, "{x:?} → {y:?}：{:?}", ch.lines);
                assert_eq!(ch.lines.iter().filter(|l| !l.starts_with("! ")).count(), ch.count, "一行一项：{:?}", ch.lines);
            }
        }
    }
}
