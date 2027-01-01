//! 远程管理（docs/dev/launch.md「远程管理」）：允许远程管理的手机（配对表里的 `manage`：看和操作都让的手机，
//! `cca remote allow 名字 manage on`）在手机上让这台机器做 Mac App 上的那几样：马上查一次用量、马上统计折合金额、开关远程会话、
//! 开关状态栏里的本次金额、换 Codex 的自动审查按哪个模型折算、改别名、恢复默认别名（一个账号的、这台手机看得到的账号一起的）、Team 不再分配的账号删除还是保留、排序、重置额度（Codex）、模型检测和它的阈值、会话限制、并行评审请哪个账号、备份和恢复账号浏览器的资料（4.0.27 起）、换它的配置、指定机型和系统、跟不跟着自动更新内核（4.1.0 起）、一键备份、和云端自动同步（4.1.1 起）、代理中转（换、测速、填优选 IP、测延迟）、定时任务（4.2.9 起，schedule/phone.rs）。走远程启动的那条路：启动器（launch.rs）也给它封一份说明（`manage`），手机进启动器、头一帧发
//! MANAGE（不发 LAUNCH），启动器分出的子进程照 Mac App 那样在这台机器上运行同一条 cca 命令（`remote-manage-run`：同一时间只做一样；
//! 模型检测除外，它在 cca 里排队，几个账号一个一个来），回 MANAGED。
//!
//! - 账号只认这个配对看得到的（会话走这台服务器的，和账号的状态里的一样），用按配对算的编号（`Pick::tag`）：手机拿不到账号表的键、邮箱。
//!   标记为已封号、标记套餐和来源另认「Claude 墓碑」页上不在用了的（`status.rs` 的 `tomb_tag`）
//! - 要同意的（重置额度会用掉一次机会：`reset_credit`；删除 Team 不再分配的账号：`dropped_delete`；换账号浏览器的配置：`browser_config`；用一份备份换掉账号浏览器现在的资料：
//!   `browser_restore`；不要定时任务改的那些：`schedule_drop`）照 cca 的同意：cca 不交互时记一条 consent 事件、不做，启动器把问的那句话交给
//!   手机；手机上同意了再发一次（`g`），启动器替它带上 CCA_GRANT——范围（账号；恢复浏览器的资料是账号和那一份备份）由启动器自己算，手机说不了别的账号、别的同意项。
//!   别的同意（以后的 cca 在这几样里加了的）手机替不了：回 `host_consent`，要在电脑上做。一起恢复默认别名（`alias_reset`）也是这样问，
//!   范围是 cca 列出来的那张单子的编号：启动器把它连同问的那几句交给手机（`s`），手机同意了带回来；单子变了（账号刚变过）cca 重问，回 `changed`
//! - 代理中转只认这个配对所在的那个 Team 的（docs/dev/relay.md）。要重载路由器的不在手机上同意：选的、测出来的 cca 已经记下了，回「已记下」，
//!   说要在电脑上同步路由器（家里的网会断一下，出了岔子人不在旁边：docs/dev/ios.md「做不了、不做的」）
//! - 回给手机的字（cca 说的原因、问的那句话）里的邮箱只留 @ 前面那一截（和手机上的账号名字一样）
//! - 跑得久的（查用量、统计折合金额、模型检测）等 WAIT 秒还没完就先回 `pending`：命令照样跑完，账号的状态照常放上去（手机照它看结果）。
//!   中转的测速、测延迟、一键备份浏览器多等一会儿（WAIT_TEST）：没做成的原因、测出来的延迟只在回话里

use super::far::clean;
use super::launch::{log_line, KEEP_ENV};
use super::link::Allowed;
use super::local::{self, Decoder};
use super::peers;
use super::relay::Tunnel;
use super::schedule::phone::{Ask as Job, Phone};
use super::share;
use super::status::{left_seen, team_tag, tomb_tag};
use super::template::{self, tool_named, Pick};
use crate::cmd::arity;
use crate::cmd::hub::HubKind;
use crate::cmd::presence::flock;
use crate::cmd::risk::{cemetery, marks};
use crate::core::base::SELF_PATH;
use crate::core::model::{acct_id, cfg_load, is_api, parse_key};
use crate::core::policy::{alias_candidates, alias_choices, AliasFrom};
use crate::core::relay::{self, ip_list, Place, IPS_MAX};
use crate::core::team::forget_grants;
use crate::core::tool::{claude, tools, Tool};
use crate::dict;
use crate::py::fs;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::proc::{self, getenv, In, Out};
use crate::py::rand::token_hex;
use crate::py::time::{monotonic, time};
use crate::py::{die, exit, R};
use std::io::Write;
use std::os::fd::AsRawFd;
use std::os::unix::fs::OpenOptionsExt;

/// MANAGE 的内容最长多少（定时任务交给会话的话最多 12000 字节：task.rs 的 PROMPT_BYTES）
const ASK_MAX: usize = 16384;
/// 别名最多几个字（cca 自己还会查一遍：`py rename`）
const ALIAS_MAX: usize = 64;
/// 排序时最多几个账号
const ORDER_MAX: usize = 64;
/// 判别器的偏好表里一类最多列几个模型
const ROUTE_MODELS_MAX: usize = 8;
/// 等 cca 的命令跑完最多等这么久（秒）：再久先回 `pending`（手机等 MANAGED 的时候比它长：CcaRemoteKit 的 `ManageWait`）。
/// 测试里用 CCA_MANAGE_WAIT 改短（1～60）
const WAIT: f64 = 15.0;
/// 代理中转的测速（试几百个地址、测下载，约半分钟）、测延迟，一键备份所有账号的浏览器（每个几秒），共享会话（链接只在回话里：先回
/// `pending` 就拿不到了）等这么久
const WAIT_TEST: f64 = 75.0;
/// `remote-manage-run`：已经有一样在做（manage.lock 拿不到）
const EXIT_BUSY: i32 = 75;
/// 事件文件留多久还没人删（启动器的子进程等不到命令跑完、命令那头又没删掉的）：之后的管理顺手删掉
const STALE: f64 = 3600.0;

/// Team 不再分配的账号怎么办（MANAGE 的 `team_rm`、`team_keep`、`team_park`）
#[derive(Debug, PartialEq, Clone, Copy)]
enum Dropped {
    /// 删除（`team_rm`，3.9.18 起）：和 cca rm 一样退出登录、删掉登录凭证和账号目录。granted：手机上同意了 cca 问的 dropped_delete
    Delete { granted: bool },
    /// 保留（`team_keep`）：以后算这台电脑自己的账号
    Keep,
    /// 移出账号列表、登录留着（`team_park`）：3.9.17 以前的手机只有这一样和保留
    Park,
}

/// 代理中转要做的（MANAGE 的 `relay`、`relay_prefer`、`relay_speed`、`relay_ip`、`relay_test`）：哪个中转用它的代号说（Set::id_of，账号的状态里 relays 的 `id`）
#[derive(Debug, PartialEq)]
enum Relay {
    /// 换成哪个（RELAY_DIRECT 是网络直连）
    Use(String),
    /// 几个 Team 都要经中转连的节点，优先用这个配对的 Team 的
    Prefer,
    /// 给走 Cloudflare 的测速、换上最快的几个优选 IP
    Speed(String),
    /// 自己填的优选 IP（先用前面的）；空的是不用
    Ips(String, Vec<String>),
    /// 测各个中转通不通、多快
    Test,
}

/// 账号的浏览器换成哪一份配置（MANAGE 的 `browser_config` 的 `b`）
#[derive(Debug, PartialEq)]
enum ConfigTo {
    /// Team 给它定的
    Team,
    /// 这台电脑自己原来的
    Own,
    /// 指定机型、系统：能选的在账号的状态外面那一层的 browser_macs 里（config.rs 的 catalog_doc），不对的由 cca 说。
    /// 机型是 `host` 的是用那台 Mac 的真实硬件（过验证）：不带系统（os 是空的），系统就是那台自己的
    Set { model: String, os: String },
}

/// 手机说网络直连的写法（账号的状态里 relay 的 `use` 也是它）
pub(super) const RELAY_DIRECT: &str = "direct";
/// 中转改好了、记下了，路由器要重载一次才照它连（重载只在电脑上同意）
const RELAY_LATER: &str = "已记下，路由器下次同步以后生效：同步要重载路由器上的 Clash，请在电脑上操作";

/// 并行评审请谁（MANAGE 的 `reviewer`，`on` 是 true 的）：账号的编号，另外设的模型（`m`）、思考强度（`e`）、快速模式（`f`）。后三样没带的不动
/// （4.1.1 以前的手机不带），`default` 是改回默认的
#[derive(Debug, Default, PartialEq)]
struct Review {
    account: String,
    model: Option<String>,
    effort: Option<String>,
    /// Some(None) 是改回默认的
    fast: Option<Option<bool>>,
}

impl Review {
    /// `cca reviewer` 的参数；who：`工具:账号目录名`
    fn args(&self, who: String) -> Vec<String> {
        let mut out = vec!["reviewer".to_string(), who];
        for (flag, v) in [("--model", &self.model), ("--effort", &self.effort)] {
            if let Some(v) = v {
                out.extend([flag.to_string(), v.clone()]);
            }
        }
        if let Some(on) = self.fast {
            out.extend(["--fast".to_string(), on.map_or("default", |on| if on { "on" } else { "off" }).to_string()]);
        }
        out
    }

    /// 只换账号
    fn only_account(&self) -> bool {
        self.model.is_none() && self.effort.is_none() && self.fast.is_none()
    }
}

/// 手机要做的（MANAGE 的内容，server/README.md「启动器」）
#[derive(Debug, PartialEq)]
enum Op {
    /// 马上查一次用量：tool 是 None 时三种工具都查；account 是一个账号的编号（只查它）
    Usage { tool: Option<String>, account: Option<String> },
    /// 马上统计折合金额（`cca cost sync --now`）
    Cost,
    /// 开关远程会话（`cca remote on|off`）
    Remote(bool),
    /// 开关「状态栏里显示本次金额」（`cca cost line on|off`）
    CostLine(bool),
    /// 开关「在终端里启动的会话也用普通屏幕」（`cca remote inline on|off`，4.0.2 起）
    Inline(bool),
    /// 开关「局域网里直接连」（`cca remote lan on|off`，4.0.2 起）
    Lan(bool),
    /// Codex 的自动审查按哪个模型的价格折算（`cca cost review 模型`）：价格表里的 OpenAI 模型（cost/review.rs 的 review_choice）
    CostReview(&'static str),
    /// 账号的浏览器和桌面 App 用不用出口所在地的时区（`cca [codex|agy] tz 账号 on|off`）：账号的编号、开或关
    ExitTz { account: String, on: bool },
    /// 改别名：账号的编号、新别名（空的是去掉别名、只留邮箱）
    Rename { account: String, alias: String },
    /// 恢复默认别名：账号的编号、改回哪个 Team 给的（账号的状态里 team_aliases 的 id：按配对算的 Team 的编号，status.rs 的 team_tag）
    TeamAlias { account: String, team: String },
    /// 这个配对看得到的账号一起恢复默认别名（`cca team reset-aliases [Team] --hub 这台服务器`）：team 是优先用的那个 Team（按配对算的编号；
    /// 有账号在几个 Team 里都有别名时要有）；scope：手机上同意了 cca 问的 alias_reset，那张单子的编号
    TeamAliasAll { team: Option<String>, scope: Option<String> },
    /// Team 不再分配、这台电脑本来就有的账号怎么办（`cca team dropped delete|keep|park 工具:邮箱`）：账号的编号（账号的状态里带着 dropped 的那几个）
    TeamDropped { account: String, how: Dropped },
    /// 排序：工具、这个配对看得到的那几个账号的新先后（编号）；看不到的留在原来的位置上
    Reorder { tool: String, order: Vec<String> },
    /// 重置额度（Codex）：账号的编号；granted：手机上同意了 cca 问的 reset_credit
    Reset { account: String, granted: bool },
    /// 模型检测（`cca [codex|agy] fingerprint 账号 --json`）：账号的编号。一个账号几分钟（那台电脑上一次只检测一个账号，前面有在查的要排队），
    /// 先回 `pending`，不占着远程管理（别的照样能做：run 不拿 manage.lock）；结论在账号的状态里（`fp`），一个都没检测成时回 cca 说的原因
    Fingerprint { account: String },
    /// 模型检测的阈值（`cca [codex|agy] fingerprint threshold 百分比`）：工具、百分之几（fingerprint/threshold.rs 的 MIN～MAX）
    FpThreshold { tool: String, pct: i64 },
    /// 官方账号的会话限制（`cca session-limits 项 数`，4.0.22 起）：哪一项（session/limit.rs 的 KNOBS）、设成多少（0～它的 max，0 是不限）
    SessionLimit { key: &'static str, value: i64 },
    /// 并行评审由哪个账号评审、用什么模型（`cca [codex|agy] reviewer 工具:账号 [--model …] [--effort …] [--fast …]|off`）：哪种工具的会话
    /// （`t`，新加的；旧版的手机不带，是 Claude Code 的）由另一种工具的哪个账号评审；None 是不选了。选好不等于打开：起会话时再说（LAUNCH 的 `rv`）
    Reviewer(&'static str, Option<Review>),
    /// 备份账号浏览器的资料（`cca [codex|agy] browser backup 账号`，4.0.27 起）：账号的编号。不交互、不用同意；这个账号的 Chrome 开着、
    /// 资料目录是空的这些由 cca 说（browser_open、browser_empty）
    BrowserBackup { account: String },
    /// 用一份备份换掉账号浏览器现在的资料（`cca [codex|agy] browser restore 账号 编号`，4.0.27 起）：账号的编号、备份的编号（账号的状态里
    /// browser.backups 的 id）；granted：手机上同意了 cca 问的 browser_restore（范围是这个账号和这一份备份：启动器自己算）
    BrowserRestore { account: String, backup: String, granted: bool },
    /// 账号的浏览器改用 Team 定的配置、换回这台电脑自己的、指定机型和系统（`cca [codex|agy] browser config team|own|set 账号`，4.1.0 起）：下次
    /// 打开时生效；granted：手机上同意了 cca 问的 browser_config（范围是这个账号和换成哪一种：启动器自己算）
    BrowserConfig { account: String, to: ConfigTo, granted: bool },
    /// 账号的浏览器跟不跟着自动更新内核（`cca [codex|agy] browser kernel auto on|off 账号`，4.1.0 起）：只记在这台电脑上，不用同意
    BrowserKernel { account: String, on: bool },
    /// 账号的浏览器和云端自动同步（`cca [codex|agy] browser sync on|off 账号`，4.1.1 起）：只记在这台电脑上，不用同意。None 是这台手机看得到的
    /// 一起开、关
    BrowserSync { account: Option<String>, on: bool },
    /// 一键备份（`cca browser backup --all 工具:账号…`，4.1.1 起）：这台手机看得到的账号里这台电脑备份的（不是 Team 给的、给它的 Team 是这台建的，
    /// 4.1.2 起），用过浏览器的都备份，有云端备份的也存一份到云端。不用同意
    BrowserBackupAll,
    /// 现在就和云端同步一遍（`cca [codex|agy] browser sync now 账号`、`cca browser sync now --all 工具:账号…`，4.1.2 起）：存得了云端、开着自动同步的，不用
    /// 同意。None 是这台手机看得到的一起；只同步一个的 4.1.12 起才认（以前的不看带没带账号，一律一起同步：手机照账号的状态的 `browser_now_one` 发）
    BrowserSyncNow { account: Option<String> },
    /// 代理中转（`cca relay use|prefer|speedtest|ip|test … --team 这个配对的 Team`）：路由器上的还是内置代理的、做什么
    Relay { place: Place, how: Relay },
    /// 看一次多账号协作的看板（只读，`cca swarm board`）：协作的编号（领队会话说明里的 swarm.id）、从第几条以后、看一条的全文。
    /// 领队的账号要是这个配对看得到的
    SwarmBoard { swarm: String, since: i64, entry: Option<i64> },
    /// 判别器的偏好表（`cca swarm route --show|--set|--reset`）：看（set、reset 都没有）、改一类的先后（类、`工具:模型` 们，空的是不排先后）、
    /// 回到 cca 默认的
    SwarmRoute { set: Option<(String, Vec<String>)>, reset: bool },
    /// 账号风控策略设置（`cca risk set <项> <值>` 或 `cca risk set default`）
    RiskSet { key: &'static str, val: Option<String> },
    /// 清除同仓库切号接力豁免（`cca [工具] risk unmute [仓库|all] [--all]`）
    RiskUnmute { tool: Option<String>, repo: Option<String> },
    /// 确认立下 30 天封号墓碑（`cca [工具] risk banned <账号>`）
    RiskBan { account: String },
    /// 撤销封号墓碑或消除疑似封禁（`cca [工具] risk unban <账号或墓碑编号>`）
    RiskUnban { account: Option<String>, tool: Option<String>, tomb: Option<String> },
    /// 「Claude 墓碑」页上标记一个账号的套餐、来源（`cca risk mark <账号|记录编号> plan|source 值`），选它是不是这个配对的 Team 给的（item 是 team，
    /// value 是 this）；account 是它在那一页上的编号，value 是 default 清掉
    RiskMark { account: String, item: &'static str, value: &'static str },
    /// 会话共享（docs/dev/remote.md「会话共享」）：这个会话能共享给 Team 里的哪几台设备、现在共享给了谁（只读，启动器自己答）
    ShareList { sid: String },
    /// 把会话共享给 Team 里的这几台设备（`cca remote share 会话 成员… [--control] --for 多久`）：to 是成员的编号，life 是 `end`、`8h` 这样的；
    /// granted：手机上同意了 cca 问的 remote_share（让它们能操作的才问，范围是这个会话和这几台：启动器自己算）
    Share { sid: String, to: Vec<String>, control: bool, life: String, granted: bool },
    /// 给 Team 外面的人一个只能看的链接（`cca remote share 会话 --link --for 多久 --json`）：总要同意，链接只在这一次的回话里
    ShareLink { sid: String, life: String, granted: bool },
    /// 停止共享（`cca remote unshare 编号`）：共享的编号
    Unshare { id: String },
    /// 定时任务的那几样（`schedule_…`，`cca schedule …`；4.2.9 起）：schedule/phone.rs
    Schedule(Job),
}

impl Op {
    /// `{"v":1,"op":…,"k":工具,"a":账号的编号,"n":别名 | 中转的代号,"t":Team 的编号,"o":[编号…],"on":true|false,"m":模型,"e":思考强度,"f":true|false,"g":"reset_credit"|"dropped_delete"|"browser_restore"|"browser_config","s":单子的编号,"p":百分比,"i":会话限制的项,"x":数,"b":备份的编号|"team"|"own"|"set","os":macOS 的版本,"w":"router"|"local","ips":[IP…],"sid":会话的编号,"to":[成员的编号…],"for":多久,"id":共享的编号}`：各样只带它要的；
    /// 缺了、样子不对是 None（回 `bad`）
    fn parse(p: &[u8]) -> Option<Op> {
        if p.len() > ASK_MAX {
            return None;
        }
        let d = json::loads(std::str::from_utf8(p).ok()?).ok()?.as_dict()?;
        if d.get("v").and_then(|v| v.as_int()) != Some(1) {
            return None;
        }
        let tag = |v: &V| v.as_str().filter(|a| peers::lower_hex(a, 16)).map(|a| a.to_string());
        // 没带（或者是 null）的是 None；带了的样子不对时外面那一层是 None（看不懂）
        let val = |k: &str| d.get(k).filter(|v| !matches!(v, V::None));
        let account = || match val("a") {
            None => Some(None),
            Some(v) => tag(&v).map(Some),
        };
        let tool = || match val("k") {
            None => Some(None),
            Some(v) => v.as_str().filter(|k| tool_named(k).is_some()).map(|k| Some(k.to_string())),
        };
        // 会话共享：完整的编号（会话的、共享的），给看多久，手机上同意了没有
        let whole = |k: &str| d.str(k).filter(|s| peers::hex32(s)).map(|s| s.to_string());
        let life = |kind| d.str("for").filter(|w| share::life_ok(w, kind)).map(|w| w.to_string());
        let shared = || match val("g") {
            None => Some(false),
            Some(v) => (v.as_str() == Some("remote_share")).then_some(true),
        };
        // 并行评审：哪种工具的会话（`t`，新加的；没写的是 Claude Code 的）
        let reviewed = || match val("t") {
            None => Some(crate::core::tool::claude().name),
            Some(v) => v.as_str().and_then(tool_named).map(|t| t.name),
        };
        Some(match &*d.str("op")? {
            "usage" => Op::Usage { tool: tool()?, account: account()? },
            "cost" => Op::Cost,
            "remote" => Op::Remote(d.get("on")?.as_bool()?),
            "cost_line" => Op::CostLine(d.get("on")?.as_bool()?),
            "inline" => Op::Inline(d.get("on")?.as_bool()?),
            "lan" => Op::Lan(d.get("on")?.as_bool()?),
            "cost_review" => Op::CostReview(crate::cmd::cost::review_choice(&d.str("m")?)?),
            "rename" => {
                let alias = d.str("n")?.trim().to_string();
                // 「-」开头的不收：cca rename 拿「-」当去掉别名
                if alias.chars().count() > ALIAS_MAX || alias.chars().any(char::is_control) || alias.starts_with('-') {
                    return None;
                }
                Op::Rename { account: account()??, alias }
            }
            "exit_tz" => Op::ExitTz { account: account()??, on: d.get("on")?.as_bool()? },
            "team_alias" => Op::TeamAlias { account: account()??, team: tag(&val("t")?)? },
            "team_park" => Op::TeamDropped { account: account()??, how: Dropped::Park },
            "team_keep" => Op::TeamDropped { account: account()??, how: Dropped::Keep },
            "team_rm" => {
                let granted = match val("g") {
                    None => false,
                    Some(v) if v.as_str() == Some("dropped_delete") => true,
                    Some(_) => return None,
                };
                Op::TeamDropped { account: account()??, how: Dropped::Delete { granted } }
            }
            "fingerprint" => Op::Fingerprint { account: account()?? },
            "fp_threshold" => {
                use crate::cmd::fingerprint::threshold::{MAX, MIN};
                Op::FpThreshold { tool: tool()??, pct: d.get("p")?.as_int().filter(|p| (MIN..=MAX).contains(p))? }
            }
            "session_limit" => {
                let k = crate::cmd::session::limit::knob(&d.str("i")?)?;
                Op::SessionLimit { key: k.key, value: d.get("x")?.as_int().filter(|x| (0..=k.max).contains(x))? }
            }
            "reviewer" => match (d.get("on")?.as_bool()?, account()?) {
                // 哪种工具的会话：没写的是 Claude Code 的（旧版的手机），写了认不得的不做
                _ if reviewed().is_none() => return None,
                (true, Some(account)) => {
                    let opt = |k: &str, ok: &dyn Fn(&str) -> bool| match val(k) {
                        None => Some(None),
                        Some(v) => v.as_str().filter(|s| *s == "default" || ok(s)).map(|s| Some(s.to_string())),
                    };
                    let fast = match val("f") {
                        None => None,
                        Some(v) if v.as_str() == Some("default") => Some(None),
                        Some(v) => Some(Some(v.as_bool()?)),
                    };
                    let effort_ok = |e: &str| tools().iter().any(|t| t.efforts.contains(&e));
                    let (model, effort) = (opt("m", &crate::cmd::review::model_ok)?, opt("e", &effort_ok)?);
                    Op::Reviewer(reviewed()?, Some(Review { account, model, effort, fast }))
                }
                (false, None) => Op::Reviewer(reviewed()?, None),
                _ => return None,
            },
            "team_alias_all" => {
                let opt = |k: &str| match val(k) {
                    None => Some(None),
                    Some(v) => tag(&v).map(Some),
                };
                Op::TeamAliasAll { team: opt("t")?, scope: opt("s")? }
            }
            "reorder" => {
                let order = d.list("o")?.items().iter().map(tag).collect::<Option<Vec<String>>>()?;
                if order.is_empty() || order.len() > ORDER_MAX {
                    return None;
                }
                Op::Reorder { tool: tool()??, order }
            }
            "reset" => {
                let granted = match val("g") {
                    None => false,
                    Some(v) if v.as_str() == Some("reset_credit") => true,
                    Some(_) => return None,
                };
                Op::Reset { account: account()??, granted }
            }
            "browser_backup" => Op::BrowserBackup { account: account()?? },
            "browser_restore" => {
                let granted = match val("g") {
                    None => false,
                    Some(v) if v.as_str() == Some("browser_restore") => true,
                    Some(_) => return None,
                };
                let backup = val("b")?.as_str().filter(|b| crate::cmd::browser::stamp_ok(b))?.to_string();
                Op::BrowserRestore { account: account()??, backup, granted }
            }
            "browser_config" => {
                let granted = match val("g") {
                    None => false,
                    Some(v) if v.as_str() == Some("browser_config") => true,
                    Some(_) => return None,
                };
                let to = match val("b")?.as_str()? {
                    "team" => ConfigTo::Team,
                    "own" => ConfigTo::Own,
                    "set" => {
                        let model =
                            d.str("m").filter(|m| crate::re!(r"[a-z0-9][a-z0-9-]{0,63}").fullmatch(m).is_some())?.to_string();
                        let os = match d.str("os") {
                            None if model == crate::cmd::browser::identity::HOST => String::new(),
                            os => os.filter(|v| crate::re!(r"[0-9][0-9.]{0,15}").fullmatch(v).is_some())?.to_string(),
                        };
                        ConfigTo::Set { model, os }
                    }
                    _ => return None,
                };
                Op::BrowserConfig { account: account()??, to, granted }
            }
            "browser_kernel" => Op::BrowserKernel { account: account()??, on: d.get("on")?.as_bool()? },
            "browser_sync" => Op::BrowserSync { account: account()?, on: d.get("on")?.as_bool()? },
            "browser_backup_all" => Op::BrowserBackupAll,
            "browser_sync_now" => Op::BrowserSyncNow { account: account()? },
            how @ ("relay" | "relay_prefer" | "relay_speed" | "relay_ip" | "relay_test") => {
                let place = Place::of(val("w")?.as_str()?)?;
                // 是不是这个 Team 的中转照现在的配置看（plan）
                let id = || val("n")?.as_str().filter(|n| peers::lower_hex(n, 6) || *n == RELAY_DIRECT).map(str::to_string);
                let how = match how {
                    "relay" => Relay::Use(id()?),
                    "relay_prefer" => Relay::Prefer,
                    "relay_speed" => Relay::Speed(id()?),
                    "relay_ip" => {
                        let ips: Vec<V> = d.list("ips")?.items();
                        let ok: Vec<String> = ip_list(ips.iter().filter_map(|x| x.as_str()));
                        // 有一个不是 IP（不全是重复的）就不收：悄悄丢掉的话填的和用的对不上
                        if ips.len() > IPS_MAX || ips.iter().any(|x| !x.as_str().is_some_and(|x| ok.iter().any(|o| o == x.trim())))
                        {
                            return None;
                        }
                        Relay::Ips(id()?, ok)
                    }
                    _ => Relay::Test,
                };
                Op::Relay { place, how }
            }
            "swarm_board" => {
                let swarm = val("w")?.as_str().filter(|w| super::SwarmTag::id_ok(w))?.to_string();
                let num = |k: &str| match val(k) {
                    None => Some(None),
                    Some(v) => v.as_int().filter(|n| *n >= 0).map(Some),
                };
                Op::SwarmBoard { swarm, since: num("f")?.unwrap_or(0), entry: num("e")? }
            }
            "swarm_route" => {
                let reset = match val("r") {
                    None => false,
                    Some(v) => v.as_bool()?,
                };
                let set = match val("c") {
                    None => None,
                    Some(c) => {
                        let kind = c.as_str().filter(|k| crate::cmd::swarm::route_kind_ok(k))?.to_string();
                        let ms = d.list("ms")?.items();
                        if ms.len() > ROUTE_MODELS_MAX {
                            return None;
                        }
                        let ms = ms
                            .iter()
                            .map(|m| m.as_str().filter(|s| route_spec_ok(s)).map(str::to_string))
                            .collect::<Option<Vec<_>>>()?;
                        Some((kind, ms))
                    }
                };
                if reset && set.is_some() {
                    return None;
                }
                Op::SwarmRoute { set, reset }
            }
            "risk_set" => {
                let raw_key = d.str("i")?;
                match &*raw_key {
                    "default" => Op::RiskSet { key: "default", val: None },
                    key if crate::cmd::risk::settings::switch_key(key).is_some() => {
                        let v = if let Some(b) = val("on").and_then(|v| v.as_bool()) {
                            if b {
                                "on"
                            } else {
                                "off"
                            }
                        } else if val("m").as_ref().and_then(|v| v.as_str()) == Some("default") {
                            "default"
                        } else {
                            return None;
                        };
                        Op::RiskSet { key: crate::cmd::risk::settings::switch_key(key)?, val: Some(v.into()) }
                    }
                    other => {
                        let k = crate::cmd::risk::settings::int_knob(other)?;
                        let v = if val("m").as_ref().and_then(|v| v.as_str()) == Some("default") {
                            "default".to_string()
                        } else {
                            let n = d.get("x")?.as_int().filter(|x| (0..=k.max).contains(x))?;
                            n.to_string()
                        };
                        Op::RiskSet { key: k.key, val: Some(v) }
                    }
                }
            }
            "risk_unmute" => {
                let repo = match val("n") {
                    None => None,
                    Some(v) => {
                        let s = v.as_str()?;
                        if s != "all" && !peers::lower_hex(s, 16) && !(4..=16).contains(&s.len()) {
                            return None;
                        }
                        if !s.bytes().all(|b| b.is_ascii_hexdigit() || b.is_ascii_lowercase()) {
                            return None;
                        }
                        Some(s.to_string())
                    }
                };
                Op::RiskUnmute { tool: tool()?, repo }
            }
            "risk_ban" => Op::RiskBan { account: account()?? },
            "risk_unban" => {
                let acc = account()?;
                let tl = tool()?;
                let tb = match val("n") {
                    None => None,
                    Some(v) => {
                        let s = v.as_str()?;
                        if !(4..=32).contains(&s.len()) || !s.bytes().all(|b| b.is_ascii_hexdigit()) {
                            return None;
                        }
                        Some(s.to_ascii_lowercase())
                    }
                };
                if acc.is_none() && (tl.is_none() || tb.is_none()) {
                    return None;
                }
                Op::RiskUnban { account: acc, tool: tl, tomb: tb }
            }
            "risk_mark" => {
                let (item, said) = (d.str("i")?, d.str("m")?);
                let (item, values) = match marks::ITEMS.into_iter().find(|i| i.key == &*item) {
                    Some(i) => (i.key, i.values),
                    None if &*item == "team" => ("team", &[("this", "")][..]),
                    None => return None,
                };
                let value = match &*said {
                    "default" => "default",
                    v => values.iter().find(|(id, _)| *id == v)?.0,
                };
                Op::RiskMark { account: account()??, item, value }
            }
            "share_list" => Op::ShareList { sid: whole("sid")? },
            "share" => {
                let to = d.list("to")?.items().iter().map(tag).collect::<Option<Vec<String>>>()?;
                let twice = to.iter().enumerate().any(|(i, m)| to[..i].contains(m));
                if to.is_empty() || to.len() > share::PER_SESSION || twice {
                    return None;
                }
                let (control, life) = (d.get("on")?.as_bool()?, life(share::Kind::Team)?);
                Op::Share { sid: whole("sid")?, to, control, life, granted: shared()? }
            }
            "share_link" => Op::ShareLink { sid: whole("sid")?, life: life(share::Kind::Link)?, granted: shared()? },
            "unshare" => Op::Unshare { id: whole("id")? },
            op if op.starts_with("schedule_") => Op::Schedule(Job::parse(op, &d)?),
            _ => return None,
        })
    }

    /// 记进 launch.log 的那几个字
    fn what(&self) -> &'static str {
        match self {
            Op::Usage { .. } => "刷新用量",
            Op::Cost => "统计折合金额",
            Op::Remote(true) => "打开远程会话",
            Op::Remote(false) => "关掉远程会话",
            Op::CostLine(true) => "打开状态栏里的本次金额",
            Op::CostLine(false) => "关掉状态栏里的本次金额",
            Op::Inline(true) => "终端里启动的会话也用普通屏幕：打开",
            Op::Inline(false) => "终端里启动的会话也用普通屏幕：关掉",
            Op::Lan(true) => "局域网直连：打开",
            Op::Lan(false) => "局域网直连：关掉",
            Op::CostReview(_) => "换自动审查的等效模型",
            Op::ExitTz { on: true, .. } => "时区跟出口：打开",
            Op::ExitTz { on: false, .. } => "时区跟出口：关掉",
            Op::Rename { .. } => "改别名",
            Op::TeamAlias { .. } => "恢复默认别名",
            Op::TeamAliasAll { .. } => "恢复所有账号的默认别名",
            Op::TeamDropped { how: Dropped::Delete { .. }, .. } => "删除 Team 不再分配的账号",
            Op::TeamDropped { how: Dropped::Keep, .. } => "保留 Team 不再分配的账号",
            Op::TeamDropped { how: Dropped::Park, .. } => "移出 Team 不再分配的账号",
            Op::Reorder { .. } => "排序",
            Op::Reset { .. } => "重置额度",
            Op::Fingerprint { .. } => "模型检测",
            Op::FpThreshold { .. } => "改模型检测的阈值",
            Op::SessionLimit { .. } => "改会话限制",
            Op::Reviewer(_, Some(r)) if r.only_account() => "换并行评审的账号",
            Op::Reviewer(_, Some(_)) => "换并行评审的模型",
            Op::Reviewer(_, None) => "并行评审不选账号",
            Op::BrowserBackup { .. } => "备份浏览器资料",
            Op::BrowserRestore { .. } => "恢复浏览器资料",
            Op::BrowserConfig { to: ConfigTo::Set { .. }, .. } => "指定浏览器的机型和系统",
            Op::BrowserConfig { .. } => "换浏览器的配置",
            Op::BrowserKernel { on: true, .. } => "打开自动更新内核",
            Op::BrowserKernel { on: false, .. } => "关掉自动更新内核",
            Op::BrowserSync { on: true, .. } => "浏览器和云端自动同步：打开",
            Op::BrowserSync { on: false, .. } => "浏览器和云端自动同步：关掉",
            Op::BrowserBackupAll => "备份所有账号的浏览器",
            Op::BrowserSyncNow { account: Some(_) } => "浏览器和云端同步",
            Op::BrowserSyncNow { account: None } => "所有账号的浏览器和云端同步",
            Op::Relay { how: Relay::Use(_), .. } => "换代理中转",
            Op::Relay { how: Relay::Prefer, .. } => "换优先用哪个 Team 的中转",
            Op::Relay { how: Relay::Speed(_), .. } => "给代理中转测速",
            Op::Relay { how: Relay::Ips(..), .. } => "改代理中转的优选 IP",
            Op::Relay { how: Relay::Test, .. } => "测代理中转的延迟",
            Op::SwarmBoard { .. } => "看协作的看板",
            Op::SwarmRoute { set: None, reset: false } => "看判别器的偏好表",
            Op::SwarmRoute { .. } => "改判别器的偏好表",
            Op::RiskSet { .. } => "改账号风控的设置",
            Op::RiskUnmute { .. } => "恢复换账号提醒",
            Op::RiskBan { .. } => "标记为已封号",
            Op::RiskUnban { .. } => "撤销封号标记",
            Op::RiskMark { item: "team", .. } => "标记是哪个 Team 给的",
            Op::RiskMark { .. } => "标记账号的套餐、来源",
            Op::ShareList { .. } => "看会话共享给了谁",
            Op::Share { control: true, .. } => "共享会话（能操作）",
            Op::Share { .. } => "共享会话（只能看）",
            Op::ShareLink { .. } => "给 Team 外面的人共享链接（只能看）",
            Op::Unshare { .. } => "停止共享",
            Op::Schedule(job) => job.what(),
        }
    }

    /// 等它跑完最多几秒
    fn wait(&self) -> f64 {
        match self {
            Op::Relay { how: Relay::Speed(_) | Relay::Test, .. } | Op::BrowserBackupAll | Op::BrowserSyncNow { .. } => WAIT_TEST,
            Op::Share { .. } | Op::ShareLink { .. } => WAIT_TEST,
            Op::Schedule(job) if job.slow() => WAIT_TEST,
            _ => WAIT,
        }
    }
}

/// 这个配对看得到的账号（会话走 hub 的），照账号表的先后；tool：只要这个工具的
fn visible(hub: HubKind, tool: Option<&str>) -> Vec<Pick> {
    tools().iter().filter(|t| tool.is_none_or(|k| t.name == k)).flat_map(template::picks).filter(|p| p.hub == Some(hub)).collect()
}

/// 编号是 a 的那个账号（这个配对看得到的里面）
fn find(hub: HubKind, p: &[u8], a: &str) -> Option<Pick> {
    visible(hub, None).into_iter().find(|x| x.tag(p) == a)
}

/// 手机的「Claude 墓碑」页上已封号、还在账号表里的一个账号（a 是它在那一页上的编号：status.rs 的 tomb_tag，不是账号的编号）在账号表里的键；只认
/// 这个配对看得到的
fn buried(hub: HubKind, p: &[u8], a: &str) -> Option<String> {
    visible(hub, Some(claude().name)).into_iter().find(|x| tomb_tag(p, &acct_id(&x.key, x.tool)) == a).map(|x| x.key)
}

/// 同上，已移出或删除了的：它的邮箱
fn left(hub: HubKind, p: &[u8], a: &str) -> Option<String> {
    let all = cemetery::left_accounts(&cfg_load().ok()?, claude()).ok()?;
    let home = super::relay::home_hub() == Some(hub);
    all.into_iter().find(|x| left_seen(x.team.as_deref(), hub, home) && tomb_tag(p, &x.id) == a).map(|x| x.email)
}

/// 同上，只有封号记录、说不出是哪个账号的（哪个配对都看得到：status.rs 的 cemetery_for）：记录的编号
fn stranger(p: &[u8], a: &str) -> Option<String> {
    cemetery::strangers(&cfg_load().ok()?, claude()).ok()?.into_iter().find(|id| tomb_tag(p, id) == a)
}

/// 这个工具的账号表里哪些是第三方 API 账号（没有订阅用量可查、额度可重置）
fn api_keys(tool: &Tool) -> Vec<String> {
    let Some(table) = fs::load_quiet(&tool.table).and_then(|v| v.as_dict()) else { return Vec::new() };
    table.items().into_iter().filter(|(_, v)| is_api(v)).map(|(k, _)| k.to_string()).collect()
}

/// `cca [codex|agy] 参数…`
fn cca(tool: &str, args: &[&str]) -> Vec<String> {
    let mut v = vec![SELF_PATH.to_string()];
    if tool != "claude" {
        v.push(tool.to_string());
    }
    v.extend(args.iter().map(|a| a.to_string()));
    v
}

/// 要运行的 cca 命令（一条或几条：查用量是一个工具一条）和要带的同意（CCA_GRANT）；不能做是回给手机的代码
fn plan(op: &Op, hub: HubKind, p: &[u8]) -> Result<(Vec<Vec<String>>, Option<String>), &'static str> {
    let one = |a: &str| find(hub, p, a).ok_or("no_account");
    Ok(match op {
        Op::Usage { tool, account: Some(a) } => {
            let x = one(a)?;
            if tool.as_deref().is_some_and(|k| k != x.tool.name) {
                return Err("no_account");
            }
            if api_keys(x.tool).contains(&x.key) {
                return Err("unsupported");
            }
            (vec![cca(x.tool.name, &["usage", &x.key, "--json"])], None)
        }
        Op::Usage { tool, account: None } => {
            let mut cmds = Vec::new();
            for t in tools().iter().filter(|t| tool.as_deref().is_none_or(|k| t.name == k)) {
                let api = api_keys(t);
                let keys: Vec<String> =
                    visible(hub, Some(t.name)).into_iter().map(|x| x.key).filter(|k| !api.contains(k)).collect();
                if !keys.is_empty() {
                    let mut args: Vec<&str> = vec!["usage"];
                    args.extend(keys.iter().map(String::as_str));
                    args.push("--json");
                    cmds.push(cca(t.name, &args));
                }
            }
            if cmds.is_empty() {
                return Err("no_account");
            }
            (cmds, None)
        }
        Op::Cost => (vec![cca("claude", &["cost", "sync", "--now", "--json"])], None),
        Op::Remote(on) => (vec![cca("claude", &["remote", if *on { "on" } else { "off" }])], None),
        Op::CostLine(on) => (vec![cca("claude", &["cost", "line", if *on { "on" } else { "off" }])], None),
        Op::Inline(on) => (vec![cca("claude", &["remote", "inline", if *on { "on" } else { "off" }])], None),
        Op::Lan(on) => (vec![cca("claude", &["remote", "lan", if *on { "on" } else { "off" }])], None),
        Op::CostReview(m) => (vec![cca("claude", &["cost", "review", m])], None),
        Op::Rename { account, alias } => {
            let x = one(account)?;
            let new = if alias.is_empty() { "-" } else { alias.as_str() };
            (vec![cca(x.tool.name, &["rename", &x.key, new])], None)
        }
        Op::ExitTz { account, on } => {
            let x = one(account)?;
            // 第三方 API 账号没有账号专属的浏览器和 App
            if api_keys(x.tool).contains(&x.key) {
                return Err("unsupported");
            }
            (vec![cca(x.tool.name, &["tz", &x.key, if *on { "on" } else { "off" }])], None)
        }
        Op::TeamAlias { account, team } => {
            let x = one(account)?;
            let tid = alias_team(&x, p, team).ok_or("alias_no_team")?;
            (vec![cca(x.tool.name, &["rename", &x.key, "--team", &tid])], None)
        }
        Op::TeamAliasAll { team, scope } => {
            let sets = alias_sets(hub);
            if sets.is_empty() {
                return Err("alias_no_team"); // 这台手机看得到的账号里没有 Team 给了别名的
            }
            let tid = match team {
                Some(t) => Some(sets.iter().flatten().find(|f| team_tag(p, &f.tid) == *t).ok_or("alias_no_team")?.tid.clone()),
                // 有账号在几个 Team 里都有别名，手机却没说优先哪个：它看到的过时了（它照账号的状态里的 team_aliases 问）
                None if sets.iter().any(|fs| fs.len() >= 2) => return Err("changed"),
                None => None,
            };
            let HubKind::Team(at) = hub;
            let here = at.id();
            let mut args: Vec<&str> = vec!["team", "reset-aliases"];
            args.extend(tid.as_deref());
            args.extend(["--hub", &here]);
            // 和 bash 的 consent 一样：项:范围，范围是 cca 列出的那张单子的编号（手机带回来的，十六进制，没有逗号）
            (vec![cca("claude", &args)], scope.as_ref().map(|s| format!("alias_reset:{s}")))
        }
        Op::TeamDropped { account, how } => {
            let x = one(account)?;
            let email = parse_key(&x.key).1;
            // 第三方 API 账号不是 Team 分配的那种（没有邮箱）；还是不是没定的那几个由 cca 看（不是的话它说 no_account）
            if email.is_empty() || api_keys(x.tool).contains(&x.key) {
                return Err("no_account");
            }
            let spec = format!("{}:{email}", x.tool.name);
            let verb = match how {
                Dropped::Delete { .. } => "delete",
                Dropped::Keep => "keep",
                Dropped::Park => "park",
            };
            // 和 bash 的 consent 一样：项:范围（范围里的逗号换成下划线），删一个账号时范围是它的账号目录名（acct_id）
            let grant = matches!(how, Dropped::Delete { granted: true })
                .then(|| format!("dropped_delete:{}", acct_id(&x.key, x.tool).replace(',', "_")));
            (vec![cca("claude", &["team", "dropped", verb, &spec])], grant)
        }
        Op::Reorder { tool, order } => {
            let here = visible(hub, Some(tool));
            let mut tags: Vec<String> = here.iter().map(|x| x.tag(p)).collect();
            let mut asked = order.clone();
            tags.sort();
            asked.sort();
            asked.dedup();
            if tags != asked || asked.len() != order.len() {
                return Err("changed"); // 手机上看到的不是现在这几个：刷新一下再排
            }
            let Some(t) = tool_named(tool) else { return Err("bad") };
            // 账号表的先后里，这个配对看得到的那几个位置照手机排的放，看不到的（别的 Team 给的）不动
            let mut next = order.iter().map(|a| here.iter().find(|x| x.tag(p) == *a).expect("刚核对过").key.clone());
            let keys: Vec<String> = template::picks(t)
                .into_iter()
                .map(|x| if x.hub == Some(hub) { next.next().expect("个数一样") } else { x.key })
                .collect();
            let mut args: Vec<&str> = vec!["reorder"];
            args.extend(keys.iter().map(String::as_str));
            (vec![cca(tool, &args)], None)
        }
        Op::Reset { account, granted } => {
            let x = one(account)?;
            if x.tool.name != "codex" || api_keys(x.tool).contains(&x.key) {
                return Err("unsupported"); // 只有 ChatGPT 账号重置得了（Claude 在 claude.ai 上，Antigravity 没有）
            }
            // 和 bash 的 consent 一样：项:范围（范围里的逗号换成下划线），范围是账号（acct_id）
            let grant = granted.then(|| format!("reset_credit:{}", acct_id(&x.key, x.tool).replace(',', "_")));
            (vec![cca("codex", &["reset", &x.key, "--json"])], grant)
        }
        // 官方账号、第三方 API 账号都能查（和 Mac App 的 can.fingerprint 一样）；没登录这些由 cca 说（fail 事件，回给手机）
        Op::Fingerprint { account } => {
            let x = one(account)?;
            (vec![cca(x.tool.name, &["fingerprint", &x.key, "--json"])], None)
        }
        Op::FpThreshold { tool, pct } => (vec![cca(tool, &["fingerprint", "threshold", &pct.to_string()])], None),
        Op::SessionLimit { key, value } => (vec![cca("claude", &["session-limits", key, &value.to_string()])], None),
        Op::Reviewer(of, None) => (vec![cca(of, &["reviewer", "off"])], None),
        Op::Reviewer(of, Some(r)) => {
            let x = one(&r.account)?;
            // 请的是另一种工具的账号：评不了自己这一种的会话
            if x.tool.name == *of {
                return Err("unsupported");
            }
            let args = r.args(format!("{}:{}", x.tool.name, acct_id(&x.key, x.tool)));
            (vec![cca(of, &args.iter().map(String::as_str).collect::<Vec<_>>())], None)
        }
        // 账号浏览器的资料：第三方 API 账号没有账号专属的浏览器（和 can.browser 一样）；不是 macOS、Chrome 开着这些由 cca 说（fail 事件，回给手机）
        Op::BrowserBackup { account } => {
            let x = one(account)?;
            if api_keys(x.tool).contains(&x.key) {
                return Err("unsupported");
            }
            (vec![cca(x.tool.name, &["browser", "backup", &x.key])], None)
        }
        Op::BrowserRestore { account, backup, granted } => {
            let x = one(account)?;
            if api_keys(x.tool).contains(&x.key) {
                return Err("unsupported");
            }
            // 和 bash 的 consent 一样：项:范围（范围里的逗号换成下划线），范围是账号目录名（acct_id）:备份的编号（stamp_ok：没有逗号、冒号）
            let grant = granted.then(|| format!("browser_restore:{}:{backup}", acct_id(&x.key, x.tool).replace(',', "_")));
            (vec![cca(x.tool.name, &["browser", "restore", &x.key, backup])], grant)
        }
        Op::BrowserConfig { account, to, granted } => {
            let x = one(account)?;
            if api_keys(x.tool).contains(&x.key) {
                return Err("unsupported");
            }
            let (scope, args) = match to {
                ConfigTo::Team => ("team".to_string(), vec!["team", &x.key]),
                ConfigTo::Own => ("own".to_string(), vec!["own", &x.key]),
                ConfigTo::Set { model, os } => {
                    let mut args = vec!["set", &x.key, "--model", model.as_str()];
                    if !os.is_empty() {
                        args.extend(["--macos", os.as_str()]);
                    }
                    (format!("set:{model}:{}", if os.is_empty() { "-" } else { os.as_str() }), args)
                }
            };
            let grant = granted.then(|| format!("browser_config:{}:{scope}", acct_id(&x.key, x.tool).replace(',', "_")));
            (vec![cca(x.tool.name, &[&["browser", "config"], args.as_slice()].concat())], grant)
        }
        Op::BrowserKernel { account, on } => {
            let x = one(account)?;
            if api_keys(x.tool).contains(&x.key) {
                return Err("unsupported");
            }
            (vec![cca(x.tool.name, &["browser", "kernel", "auto", if *on { "on" } else { "off" }, &x.key])], None)
        }
        Op::BrowserSync { account: Some(a), on } => {
            let x = one(a)?;
            if api_keys(x.tool).contains(&x.key) {
                return Err("unsupported");
            }
            (vec![cca(x.tool.name, &["browser", "sync", if *on { "on" } else { "off" }, &x.key])], None)
        }
        // 几个账号一起的：只说这台手机看得到的那几个
        Op::BrowserSync { account: None, on } => (
            vec![cca(
                "claude",
                &[&["browser", "sync", if *on { "on" } else { "off" }, "--all"], strs(&seen(hub)?).as_slice()].concat(),
            )],
            None,
        ),
        Op::BrowserBackupAll => {
            (vec![cca("claude", &[&["browser", "backup", "--all"], strs(&seen(hub)?).as_slice()].concat())], None)
        }
        Op::BrowserSyncNow { account: Some(a) } => {
            let x = one(a)?;
            if api_keys(x.tool).contains(&x.key) {
                return Err("unsupported");
            }
            (vec![cca(x.tool.name, &["browser", "sync", "now", &x.key])], None)
        }
        Op::BrowserSyncNow { account: None } => {
            (vec![cca("claude", &[&["browser", "sync", "now", "--all"], strs(&seen(hub)?).as_slice()].concat())], None)
        }
        Op::Relay { place, how } => {
            let tid = hub.team();
            let set = relay::sets().into_iter().find(|s| *s.tid == *tid).ok_or("relay_gone")?;
            (vec![relay_cmd(&set, *place, how)?], None)
        }
        Op::RiskSet { key, val } => match val {
            Some(v) => (vec![cca("claude", &["risk", "set", key, v.as_str()])], None),
            None => (vec![cca("claude", &["risk", "set", key])], None),
        },
        Op::RiskUnmute { tool, repo } => match tool {
            Some(tl) => {
                let mut args = vec!["risk", "unmute"];
                if let Some(r) = repo {
                    args.push(r.as_str());
                }
                (vec![cca(tl, &args)], None)
            }
            None => {
                let mut args = vec!["risk", "unmute"];
                if let Some(r) = repo {
                    args.push(r.as_str());
                }
                args.push("--all");
                (vec![cca("claude", &args)], None)
            }
        },
        Op::RiskBan { account } => match find(hub, p, account) {
            Some(x) if api_keys(x.tool).contains(&x.key) => return Err("unsupported"),
            Some(x) => (vec![cca(x.tool.name, &["risk", "banned", &x.key])], None),
            // 「Claude 墓碑」页上已移出或删除的
            None => (vec![cca("claude", &["risk", "banned", &left(hub, p, account).ok_or("no_account")?])], None),
        },
        Op::RiskUnban { account, tool, tomb } => {
            if let Some(a) = account {
                let x = one(a)?;
                (vec![cca(x.tool.name, &["risk", "unban", &x.key])], None)
            } else if let (Some(tl), Some(tb)) = (tool, tomb) {
                (vec![cca(tl, &["risk", "unban", tb])], None)
            } else {
                return Err("bad");
            }
        }
        Op::RiskMark { account, item, value } => {
            let who = match find(hub, p, account) {
                Some(x) if x.tool.name != "claude" || api_keys(x.tool).contains(&x.key) => return Err("unsupported"),
                Some(x) => x.key,
                None => buried(hub, p, account)
                    .or_else(|| left(hub, p, account))
                    .or_else(|| stranger(p, account))
                    .ok_or("no_account")?,
            };
            let team = hub.team();
            let value = if *item == "team" && *value == "this" { team.as_str() } else { value };
            (vec![cca("claude", &["risk", "mark", &who, item, value])], None)
        }
        Op::Share { sid, to, control, life, granted } => {
            share::session_on(hub, sid).ok_or("no_session")?;
            let mut args = vec!["remote", "share", sid.as_str()];
            args.extend(strs(to));
            args.extend(["--for", life.as_str()]);
            if *control {
                args.push("--control");
            }
            // 和 bash 的 consent 一样：项:范围（范围里的逗号换成下划线），范围是会话:这几台设备（照手机说的先后）:control
            let grant = (*control && *granted).then(|| format!("remote_share:{sid}:{}:control", to.join("_")));
            (vec![cca("claude", &args)], grant)
        }
        Op::ShareLink { sid, life, granted } => {
            share::session_on(hub, sid).ok_or("no_session")?;
            let grant = granted.then(|| format!("remote_share:{sid}:link"));
            (vec![cca("claude", &["remote", "share", sid, "--link", "--for", life, "--json"])], grant)
        }
        Op::Unshare { id } => {
            share::given_on(hub, id).ok_or("no_share")?;
            (vec![cca("claude", &["remote", "unshare", id])], None)
        }
        // 只读的、改一个文件的，启动器自己答（`swarm_reply`、`share_reply`），定时任务的另算（`schedule_reply`），到不了这里
        Op::SwarmBoard { .. } | Op::SwarmRoute { .. } | Op::ShareList { .. } | Op::Schedule(_) => return Err("bad"),
    })
}

/// 这个配对看得到的官方账号，`工具:账号表的键`（`cca browser … --all` 认的样子）；一个都没有是 `no_account`
fn seen(hub: HubKind) -> Result<Vec<String>, &'static str> {
    let all: Vec<String> = visible(hub, None)
        .into_iter()
        .filter(|x| !api_keys(x.tool).contains(&x.key))
        .map(|x| format!("{}:{}", x.tool.name, x.key))
        .collect();
    if all.is_empty() {
        return Err("no_account");
    }
    Ok(all)
}

fn strs(v: &[String]) -> Vec<&str> {
    v.iter().map(String::as_str).collect()
}

/// 代理中转：要运行的 cca 命令。set：这个配对所在的 Team 的；没有手机说的这个中转（Team 换过了，手机上看到的过时了）是 `relay_gone`
fn relay_cmd(set: &relay::Set, place: Place, how: &Relay) -> Result<Vec<String>, &'static str> {
    let name = |id: &str, cf: bool| {
        set.relays.iter().find(|r| set.id_of(&r.name) == id && (r.cf || !cf)).map(|r| r.name.as_str()).ok_or("relay_gone")
    };
    let mut args: Vec<&str> = match how {
        Relay::Use(id) if id == RELAY_DIRECT => vec!["relay", "use", RELAY_DIRECT],
        Relay::Use(id) => vec!["relay", "use", name(id, false)?],
        Relay::Prefer => vec!["relay", "prefer"],
        Relay::Speed(id) => vec!["relay", "speedtest", name(id, true)?],
        Relay::Ips(id, ips) if ips.is_empty() => vec!["relay", "ip", name(id, true)?, "off"],
        Relay::Ips(id, ips) => ["relay", "ip", name(id, true)?].into_iter().chain(ips.iter().map(String::as_str)).collect(),
        Relay::Test => vec!["relay", "test"],
    };
    args.extend(["--team", &set.tid, if place == Place::Router { "--router" } else { "--local" }]);
    Ok(cca("claude", &args))
}

/// 这个配对看得到的官方账号里 Team 给了别名的，各自能改回的那几个（alias_choices：和账号的状态里的 team_aliases 是同几个），照账号表的先后
fn alias_sets(hub: HubKind) -> Vec<Vec<AliasFrom>> {
    let mut out = Vec::new();
    for t in tools() {
        let cands = alias_candidates(t);
        if cands.is_empty() {
            continue;
        }
        let api = api_keys(t);
        for x in visible(hub, Some(t.name)) {
            let email = parse_key(&x.key).1.to_lowercase();
            if email.is_empty() || api.contains(&x.key) {
                continue;
            }
            if let Some((_, fs)) = cands.iter().find(|(e, _)| *e == email) {
                out.push(alias_choices(fs).to_vec());
            }
        }
    }
    out.retain(|fs| !fs.is_empty());
    out
}

/// 恢复默认别名时手机选的那个 Team（team：按配对算的编号）的编号：这个账号能改回的那几个里（alias_choices，和 _gui state、账号的状态里的
/// team_aliases 是同几个：先加入的那个锁定了别名时只有它）；不在里面（Team 没给它别名了、手机上看到的过时了）、第三方 API 账号是 None。
/// 改不改得成（别名和别的账号撞了这些）由 cca rename --team 判断
fn alias_team(x: &Pick, p: &[u8], team: &str) -> Option<String> {
    let email = parse_key(&x.key).1.to_lowercase();
    if email.is_empty() || api_keys(x.tool).contains(&x.key) {
        return None;
    }
    let (_, fs) = alias_candidates(x.tool).into_iter().find(|(e, _)| *e == email)?;
    alias_choices(&fs).iter().find(|f| team_tag(p, &f.tid) == team).map(|f| f.tid.clone())
}

/// 回给手机的字：邮箱只留 @ 前面那一截（手机上的账号名字就是这样：far.rs 的 short_name），网址、IP 地址、带端口的地址、端口号换成「…」
/// （和账号的状态的明文一个规矩：不带邮箱、服务器地址、带端口号的说明；钟点那样的「14:30」不动），控制字符去掉、截短
pub(super) fn tidy(s: &str, n: usize) -> String {
    let at = crate::re!(r"([A-Za-z0-9._%+-]+)@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+");
    let url = crate::re!(r"[A-Za-z][A-Za-z0-9+.-]*://[A-Za-z0-9._~:/?#@!$&'*+,;=%\[\]-]+");
    let addr = crate::re!(
        r"\[[0-9A-Fa-f:]*:[0-9A-Fa-f:]*\](?::\d{1,5})?|\d{1,3}(?:\.\d{1,3}){3}(?::\d{1,5})?|(?:localhost|[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+):\d{1,5}"
    );
    let port = crate::re!(r"(端口|[Pp]ort)\s*\d+");
    let s = at.sub(r"\1", s);
    let s = url.sub("…", &s);
    let s = addr.sub("…", &s);
    let s = port.sub(r"\1 …", &s);
    clean(&s, n)
}

/// 命令跑完以后事件文件里的：最后一条 fail（code、说明）、最后一条 consent、最后一条 result 的说明
#[derive(Default, Debug)]
struct Said {
    fail: Option<(String, String)>,
    consent: Option<Asked>,
    /// 做完了说的那句（result 事件的 message）
    done: Option<String>,
}

/// cca 不交互时要的同意（consent 事件：项、范围、标题、问题、说明）
#[derive(Default, Debug)]
struct Asked {
    item: String,
    scope: String,
    title: String,
    question: String,
    detail: String,
}

fn read_events(f: &str) -> Said {
    let mut said = Said::default();
    for line in std::fs::read_to_string(f).unwrap_or_default().lines() {
        let Some(e) = json::loads(line).ok().and_then(|v| v.as_dict()) else { continue };
        let s = |k: &str| e.str(k).map(|v| v.to_string()).unwrap_or_default();
        match &*s("ev") {
            "fail" => said.fail = Some((s("code"), s("message"))),
            "consent" => {
                said.consent = Some(Asked {
                    item: s("item"),
                    scope: s("scope"),
                    title: s("title"),
                    question: s("question"),
                    detail: s("detail"),
                })
            }
            "result" => said.done = Some(s("message")),
            _ => {}
        }
    }
    said
}

/// cca 给的原因码：小写字母和下划线，最多 32 个（不是这样的不转给手机）
fn code_ok(c: &str) -> bool {
    (1..=32).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_lowercase() || b == b'_')
}

/// 给手机看的原因（MANAGED 的 text；App 照 code 自己说，这句给不认识这个 code 的）
fn fail_text(code: &str) -> &'static str {
    match code {
        "denied" => "这台手机现在不能管理那台电脑（在那台电脑上运行 cca remote allow 它的名字 manage on）",
        "rate" => "点得太勤了：过一会儿再试",
        "running" => "那台电脑上正在做另一样：等它做完再试",
        "no_account" => "那台电脑上没有这个账号了：刷新一下",
        "changed" => "账号在那台电脑上变过了：刷新一下再排",
        // 查用量、切换时区、重置额度、当评审、浏览器的资料共用这一个代码：说法对每一样都要成立
        "unsupported" => "这个账号做不了这一项",
        "alias_no_team" => "那台电脑上这个 Team 没有给这个账号的别名了：刷新一下",
        "relay_gone" => "那台电脑上没有这个中转了：刷新一下",
        "host_consent" => "这一步要在那台电脑上同意",
        "spawn" => "那台电脑上没能开始（在那台电脑上运行 cca remote launcher log 看看）",
        "no_swarm" => "那台电脑上没有这次协作了：刷新一下",
        "no_entry" => "看板上没有这一条了：刷新一下",
        "no_session" => "那台电脑上没有这个会话了：刷新一下",
        "no_share" => "这个共享已经没有了：刷新一下",
        "no_launch" => "这台手机还不能在那台电脑上新建会话，所以加、改、运行不了定时任务（在那台电脑上运行 cca remote allow 它的名字 launch on）",
        "no_task" => "那台电脑上没有这个定时任务了：刷新一下",
        "no_run" => "那台电脑上没有这一次运行了：刷新一下",
        "no_template" => "那台电脑上没有这个模板了：刷新一下",
        _ => "请求看不懂：更新一下 App",
    }
}

fn refused(code: &str) -> Dict {
    dict! { "v" => 1, "ok" => false, "code" => code, "text" => fail_text(code) }
}

/// 偏好表里的一项「工具:模型」（手机的 SwarmRoute.specOK 一样）：工具认得，模型名用得了（template::model_ok），没有逗号（cca 拿逗号
/// 分开几个）
fn route_spec_ok(s: &str) -> bool {
    s.split_once(':').is_some_and(|(t, m)| tool_named(t).is_some() && template::model_ok(m) && !m.contains(','))
}

/// 协作的两样（看板、判别器的偏好表）：启动器自己答，不起 cca（看板只读；偏好表改的是一个文件，回改完的那一份）
fn swarm_reply(op: &Op, hub: HubKind) -> Dict {
    use crate::cmd::swarm;
    match op {
        Op::SwarmBoard { swarm: id, since, entry } => {
            // 领队的账号要是这个配对看得到的（会话走这台服务器的）：别的协作的看板不给。按账号的身份比（协作开着时改了别名，账号表的键
            // 变了，还是那个账号）
            let seen = swarm::lead_of(id).is_some_and(|(tool, key)| {
                visible(hub, Some(&tool)).iter().any(|p| acct_id(&p.key, p.tool) == acct_id(&key, p.tool))
            });
            if !seen {
                return refused("no_swarm");
            }
            match swarm::phone_board(id, *since, *entry) {
                Some(d) => {
                    d.set("v", 1);
                    d.set("ok", true);
                    d
                }
                None => refused("no_entry"),
            }
        }
        Op::SwarmRoute { set, reset } => {
            let done = match (set, reset) {
                (Some((kind, models)), _) => swarm::route_change(Some(kind), models),
                (None, true) => swarm::route_change(None, &[]),
                (None, false) => Ok(()),
            };
            match done {
                Ok(()) => dict! { "v" => 1, "ok" => true, "route" => swarm::route_doc() },
                Err(why) => dict! { "v" => 1, "ok" => false, "code" => "bad_route", "text" => tidy(&why, 200) },
            }
        }
        _ => refused("bad"),
    }
}

/// 手机要看一个会话共享给了谁、还能共享给谁：启动器自己答，不起 cca（只读；问一次服务器有哪几台设备）
fn share_reply(hub: HubKind, sid: &str) -> Dict {
    let Some(s) = share::session_on(hub, sid) else { return refused("no_session") };
    match share::phone_doc(&s) {
        Ok(d) => {
            if let Some(why) = d.str("error") {
                d.set("error", tidy(&why, 200));
            }
            dict! { "v" => 1, "ok" => true, "share" => d }
        }
        Err(e) => {
            e.swallowed();
            dict! { "v" => 1, "ok" => false, "code" => "failed", "text" => "没查到这个会话的共享：过一会儿再试" }
        }
    }
}

/// 定时任务的那几样：看的启动器自己答，别的经 `cca schedule`（cca：运行它、照它说的回话），做完了带上新的列表
fn schedule_reply(
    job: &Job,
    phone: &Phone,
    me: &peers::Peer,
    cca: impl FnOnce(Vec<String>, Option<String>) -> (Dict, String),
) -> Dict {
    if job.launches() && !me.launches() {
        return refused("no_launch");
    }
    if let Job::List { .. } | Job::Log { .. } = job {
        return phone.answer(job).unwrap_or_else(|| refused("no_run"));
    }
    let (cmd, grant) = match job.plan(phone, &me.name) {
        Ok(x) => x,
        Err(code) => return refused(code),
    };
    let since = time();
    let (reply, out) = cca(cmd, grant);
    if finished(&reply) {
        phone.done(job, since, &reply, &out);
    }
    reply
}

/// 做成了，而且不是「先回一声，还在做」
fn finished(reply: &Dict) -> bool {
    reply.get("ok").and_then(|v| v.as_bool()) == Some(true) && reply.get("pending").is_none()
}

/// 共享的几样做完了：现在共享给了谁（手机照它换掉列表，不用再问一次）；给链接的另有链接（out：cca 的 stdout，PROTOCOL 9.7 的
/// `remote_share_link`）——读不出链接就算没做成
fn share_done(op: &Op, was: Option<&str>, hub: HubKind, out: &str, reply: Dict) -> Dict {
    if let Op::ShareLink { .. } = op {
        let doc = json::loads(out).ok().and_then(|v| v.as_dict());
        let got = doc.and_then(|d| {
            let url = d.str("url").filter(|u| u.starts_with("cca-remote://share?"))?;
            Some((url, d.str("id").filter(|i| peers::hex32(i))?, d.get("expires_epoch")?.as_num()?))
        });
        let Some((url, id, until)) = got else {
            return dict! { "v" => 1, "ok" => false, "code" => "failed", "text" => "没有拿到链接：再试一次" };
        };
        reply.set("link", url);
        reply.set("id", id);
        reply.set("until", until);
    }
    if let Some(s) = was.and_then(|sid| share::session_on(hub, sid)) {
        reply.set("shares", share::rows(&s));
    }
    reply
}

/// 删掉放了很久的事件文件（等不到命令跑完的子进程留下、命令那头又没删掉的）
fn sweep(dir: &str) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if !(name.starts_with("manage-") && name.ends_with(".events")) {
            continue;
        }
        let old = e
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .and_then(|m| m.elapsed().ok())
            .is_some_and(|d| d.as_secs_f64() > STALE);
        if old {
            let _ = std::fs::remove_file(e.path());
        }
    }
}

/// 启动器的子进程里：手机发来了 MANAGE（raw）。查、做、交出回给它的 MANAGED（tun：等命令跑完的时候照样保着连接；parent：
/// 分出这个子进程的转接进程，它不在了就不等了）。soon：同一台手机接进来得太勤
pub fn serve(tun: &mut Tunnel, parent: libc::pid_t, hub: HubKind, a: &Allowed, soon: bool, raw: &[u8]) -> Dict {
    forget_grants(); // 启动器一直开着：账号可能刚改归别的 Team（会话走那台服务器）
    let me = peers::load().into_iter().find(|p| p.pid == a.peer.pid && p.hub == hub && p.manage);
    let op = Op::parse(raw);
    let what = op.as_ref().map_or("（看不懂的请求）", Op::what);
    let Some(me) = me else {
        log_line(&a.peer.name, &format!("远程管理：{what}  没做（denied）"));
        return refused("denied");
    };
    let reply = if soon {
        refused("rate")
    } else {
        match &op {
            None => refused("bad"),
            Some(op @ (Op::SwarmBoard { .. } | Op::SwarmRoute { .. })) => swarm_reply(op, hub),
            Some(Op::ShareList { sid }) => share_reply(hub, sid),
            Some(op @ Op::Schedule(job)) => {
                let phone = Phone::new(hub, &a.secret, me.launches());
                schedule_reply(job, &phone, &me, |cmd, grant| run(tun, parent, op, &[cmd], grant))
            }
            Some(op) => match plan(op, hub, &a.secret) {
                Err(code) => refused(code),
                Ok((cmds, grant)) => {
                    // 停止共享的：是哪个会话的，做完就查不到了
                    let sid = match op {
                        Op::Share { sid, .. } | Op::ShareLink { sid, .. } => Some(sid.clone()),
                        Op::Unshare { id } => share::given_on(hub, id),
                        _ => None,
                    };
                    let (reply, out) = run(tun, parent, op, &cmds, grant);
                    if finished(&reply) && sid.is_some() {
                        share_done(op, sid.as_deref(), hub, &out, reply)
                    } else {
                        reply
                    }
                }
            },
        }
    };
    let tail = match (reply.get("ok").and_then(|v| v.as_bool()), reply.get("pending").is_some()) {
        (Some(true), false) => "做了".to_string(),
        (Some(true), true) => "开始做了".to_string(),
        _ => format!("没做（{}）", reply.str("code").map(|c| c.to_string()).unwrap_or_default()),
    };
    log_line(&a.peer.name, &format!("远程管理：{what}  {tail}"));
    reply
}

/// 起 `remote-manage-run`（自己一个会话：这个子进程先走了它照样跑完）、等它，照它的退出码和事件文件回话；另交出 cca 的 stdout
/// （只有给共享链接的、看定时任务用哪个账号的要：经管道拿，不写进文件）
fn run(tun: &mut Tunnel, parent: libc::pid_t, op: &Op, cmds: &[Vec<String>], grant: Option<String>) -> (Dict, String) {
    let no = |code| (refused(code), String::new());
    let Ok(dir) = local::ensure_dir() else { return no("spawn") };
    sweep(&dir);
    let events = path::join(&dir, &format!("manage-{}.events", token_hex(8)));
    let made = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).open(&events);
    let (Ok(_), Ok(exe)) = (made, std::env::current_exe()) else { return no("spawn") };
    let list: Vec<V> = cmds.iter().map(|c| V::from(c.iter().map(|a| V::from(a.as_str())).collect::<Vec<V>>())).collect();
    // 事件文件不经环境交给它（每条命令另给一个：cca usage 结束时照它记这一次的结果，几条混在一起就记错了）
    let mut argv = vec![exe.to_string_lossy().into_owned(), "remote-manage-run".into()];
    // 模型检测不占着远程管理：cca 自己排队（这台机器上一次只检测一个账号，前面有在查的要等好一阵），同一个账号不会查两次；只看不改的也不占
    if matches!(op, Op::Fingerprint { .. }) || matches!(op, Op::Schedule(job) if job.reads()) {
        argv.push("--free".into());
    }
    let want_out = matches!(op, Op::ShareLink { .. } | Op::Schedule(Job::Pick { .. }));
    if want_out {
        argv.push("--out".into());
    }
    argv.extend([events.clone(), json::dumps(&V::from(list), json::Fmt::new().utf8().compact())]);
    // 同意不放进它自己的环境：只交给那几条 cca 命令（它放账号的状态时起的 cca 不该带着）
    argv.extend(grant);
    let mut env: Vec<(String, String)> = proc::environ().into_iter().filter(|(k, _)| KEEP_ENV.contains(&k.as_str())).collect();
    env.push(("CCA_SELF".into(), SELF_PATH.to_string())); // 放一轮账号的状态时照它找 cca
    let to = if want_out { Out::Capture } else { Out::Null };
    let cmd = proc::Cmd::new(&argv).env(env).stdin(In::Null).stdout(to).stderr(Out::Null);
    let Ok(mut child) = cmd.new_session().spawn() else {
        let _ = std::fs::remove_file(&events);
        return no("spawn");
    };
    let pending = || (dict! { "v" => 1, "ok" => true, "pending" => true }, String::new());
    let wait =
        getenv("CCA_MANAGE_WAIT").and_then(|s| s.parse::<f64>().ok()).filter(|w| (1.0..=60.0).contains(w)).unwrap_or(op.wait());
    let end = monotonic() + wait;
    let mut dec = Decoder::default();
    let mut out = Piped::new(child.stdout.take());
    let rc = loop {
        out.more(); // 账号多的时候一根管道装不下：边等边拿，不然它写不完、也就跑不完
        if let Ok(Some(st)) = child.try_wait() {
            break st.code();
        }
        // SAFETY: getppid 没有参数、不会失败
        let gone = unsafe { libc::getppid() } != parent || !tun.tick() || tun.flush().is_err();
        if gone || monotonic() >= end {
            // 等不了了：命令照样跑完（它看到这个子进程不在了会自己删掉事件文件）
            return pending();
        }
        let mut p = libc::pollfd { fd: tun.fd(), events: libc::POLLIN, revents: 0 };
        // SAFETY: p 是有效的一项
        unsafe { libc::poll(&mut p, 1, 200) };
        if p.revents != 0 {
            match tun.recv() {
                Ok(Some(data)) => dec.push(&data), // 手机不该再说什么：收下、不理
                _ => return pending(),
            }
            while let Ok(Some(_)) = dec.next() {}
        }
    };
    let said = read_events(&events);
    let _ = std::fs::remove_file(&events);
    (answer(op, rc, &said), out.text())
}

/// 那条命令的 stdout 最多留多少（再多的照样读走，不留）
const OUT_MAX: usize = 256 << 10;

/// 命令写在管道里的：每次只拿现在有的，不等它写完，也不等别的还开着这根管道的进程
struct Piped<T> {
    from: Option<T>,
    got: Vec<u8>,
}

impl<T: std::io::Read + AsRawFd> Piped<T> {
    fn new(from: Option<T>) -> Piped<T> {
        if let Some(f) = &from {
            // SAFETY: f 开着；F_SETFL 只改它的状态标志
            unsafe { libc::fcntl(f.as_raw_fd(), libc::F_SETFL, libc::O_NONBLOCK) };
        }
        Piped { from, got: Vec::new() }
    }

    fn more(&mut self) {
        let Some(from) = &mut self.from else { return };
        let mut buf = [0u8; 4096];
        for _ in 0..OUT_MAX / buf.len() {
            match from.read(&mut buf) {
                Ok(n) if n > 0 && self.got.len() < OUT_MAX => self.got.extend_from_slice(&buf[..n]),
                Ok(n) if n > 0 => {}
                _ => return,
            }
        }
    }

    /// 命令退出以后：连最后那一点一起
    fn text(mut self) -> String {
        self.more();
        String::from_utf8_lossy(&self.got).into_owned()
    }
}

/// 命令跑完了：照退出码和它记的事件回话
fn answer(op: &Op, rc: Option<i32>, said: &Said) -> Dict {
    if rc == Some(EXIT_BUSY) {
        return refused("running");
    }
    if let Some(c) = &said.consent {
        // 代理中转：选的、测出来的 cca 记下了，只差路由器重载一次（不在手机上同意）
        if matches!(op, Op::Relay { how: Relay::Use(_) | Relay::Prefer | Relay::Speed(_) | Relay::Ips(..), .. })
            && ["router_reload", "router_restart"].contains(&c.item.as_str())
        {
            return dict! { "v" => 1, "ok" => true, "text" => RELAY_LATER };
        }
        let ask = || {
            dict! {
                "v" => 1, "ok" => false, "code" => "consent", "item" => c.item.as_str(), "title" => tidy(&c.title, 80),
                "question" => tidy(&c.question, 120), "detail" => tidy(&c.detail, 600), "text" => tidy(&c.question, 120)
            }
        };
        return match op {
            Op::Reset { granted: false, .. } if c.item == "reset_credit" => ask(),
            Op::TeamDropped { how: Dropped::Delete { granted: false }, .. } if c.item == "dropped_delete" => ask(),
            Op::BrowserRestore { granted: false, .. } if c.item == "browser_restore" => ask(),
            Op::BrowserConfig { granted: false, .. } if c.item == "browser_config" => ask(),
            Op::Share { granted: false, .. } | Op::ShareLink { granted: false, .. } if c.item == "remote_share" => ask(),
            Op::Schedule(Job::Drop { granted: false, .. }) if c.item == "schedule_drop" => ask(),
            // 范围是 cca 列出的那张单子的编号：交给手机，同意了它带回来（只认这个样子的；别的同意项手机替不了）
            Op::TeamAliasAll { scope: None, .. } if c.item == "alias_reset" && peers::lower_hex(&c.scope, 16) => {
                let d = ask();
                d.set("s", c.scope.as_str());
                d
            }
            // 带着同意又问了：单子变了（手机上同意的那张不是现在这张），刷新再来
            Op::TeamAliasAll { scope: Some(_), .. } if c.item == "alias_reset" => refused("changed"),
            _ => refused("host_consent"),
        };
    }
    // 查用量：各个账号查没查成在账号的状态里（手机照它说），不算这一次没做成
    if rc == Some(0) || matches!(op, Op::Usage { .. }) {
        let d = dict! { "v" => 1, "ok" => true };
        // 一起恢复默认别名：cca 做完说的那句（改了几个、本来就是的几个），有这次没改成的另接一句（fail_warn）：手机照它说
        if let (Op::TeamAliasAll { .. }, Some(msg)) = (op, &said.done) {
            let text = match &said.fail {
                Some((_, warn)) if rc == Some(0) && !warn.trim().is_empty() => format!("{msg}；{warn}"),
                _ => msg.clone(),
            };
            d.set("text", tidy(&text, 300));
        }
        // 状态栏里的本次金额、自动审查的等效模型：cca 说的那句（折合金额关着时打开了照样不显示、换了正在重新统计：手机照它说）；
        // Team 不再分配的账号：删了、保留了（3.9.17 以前的手机请的移出：移出了、还开着命令行会话先不移）；浏览器的资料：备份好了多大、换成了哪一份；
        // 代理中转：换成了哪个、测出来的延迟；并行评审：请了谁、对话发给谁；账号风控：以后怎么检查、标记以后会怎样（不在账号列表里了的只进统计）
        if let (
            Op::CostLine(_)
            | Op::Inline(_)
            | Op::Lan(_)
            | Op::CostReview(_)
            | Op::TeamDropped { .. }
            | Op::FpThreshold { .. }
            | Op::SessionLimit { .. }
            | Op::Reviewer(..)
            | Op::BrowserBackup { .. }
            | Op::BrowserRestore { .. }
            | Op::BrowserConfig { .. }
            | Op::BrowserKernel { .. }
            | Op::BrowserSync { .. }
            | Op::BrowserBackupAll
            | Op::BrowserSyncNow { .. }
            | Op::Relay { .. }
            | Op::RiskSet { .. }
            | Op::RiskUnmute { .. }
            | Op::RiskBan { .. }
            | Op::RiskUnban { .. }
            | Op::RiskMark { .. }
            | Op::Share { .. }
            | Op::ShareLink { .. }
            | Op::Unshare { .. },
            Some(msg),
        ) = (op, &said.done)
        {
            d.set("text", tidy(msg, 300));
        }
        // 定时任务：加好了哪个、下一次什么时候、合进了哪个分支
        if let (Op::Schedule(_), Some(msg)) = (op, said.done.as_ref().filter(|m| !m.is_empty())) {
            d.set("text", tidy(&over_there(msg), 300));
        }
        return d;
    }
    match &said.fail {
        // 定时任务：没做成的原因（文件夹不在授权目录里、合并时有冲突）
        Some((code, msg)) if matches!(op, Op::Schedule(_)) && code_ok(code) && !msg.trim().is_empty() => {
            dict! { "v" => 1, "ok" => false, "code" => code.as_str(), "text" => tidy(&over_there(msg), 300) }
        }
        // Team 不再分配的账号已经不用定了（Team 又分配回来了、在电脑上定过了）：cca 说的是 team_no_account，手机照 no_account 刷新一下
        Some((code, msg)) if code == "team_no_account" && matches!(op, Op::TeamDropped { .. }) => {
            let text = if msg.trim().is_empty() { fail_text("no_account").to_string() } else { tidy(msg, 200) };
            dict! { "v" => 1, "ok" => false, "code" => "no_account", "text" => text }
        }
        Some((code, msg)) if code_ok(code) => {
            let text = if msg.trim().is_empty() { "没有做成".to_string() } else { tidy(msg, 200) };
            dict! { "v" => 1, "ok" => false, "code" => code.as_str(), "text" => text }
        }
        _ => dict! { "v" => 1, "ok" => false, "code" => "failed", "text" => "没有做成（在那台电脑上看看 cca 说了什么）" },
    }
}

/// 电脑上说的「这台电脑」，在手机上是那一台
fn over_there(s: &str) -> String {
    s.replace("这台电脑", "那台电脑")
}

/// `remote-manage-run [--free] [--out] 事件文件 '[[命令…]…]' [同意]`（启动器的子进程起的）：拿着 manage.lock（同一时间只做一样；拿不到退出码
/// EXIT_BUSY；--free 的不拿：模型检测）
/// 一条条运行这几条 cca 命令（标准输入输出都没有：cca 不交互；--out 的 stdout 照样往外写：给共享链接的；几条的只有查用量，一个工具一条，
/// 一条没成照样查下一个），带着 CCA_GRANT=同意
/// （有的话）；完了放一轮账号的状态。退出码是最后一条没成的那条的（都成了是 0）。起它的子进程已经不在了（等不及先回了话）的话事件文件
/// 没人读：删掉
pub fn cmd_remote_manage_run(args: &[String]) -> R<()> {
    let (mut free, mut to, mut args) = (false, Out::Null, args);
    while let Some((first, rest)) = args.split_first() {
        match first.as_str() {
            "--free" => free = true,
            "--out" => to = Out::Inherit,
            _ => break,
        }
        args = rest;
    }
    arity("remote-manage-run", args, 2, 3)?;
    let usage = "用法：remote-manage-run [--free] [--out] 事件文件 '[[\"cca\",…],…]' [同意]";
    let Some(cmds) = json::loads(&args[1]).ok().and_then(|v| v.as_list()) else { return die(usage) };
    let mut list: Vec<Vec<String>> = Vec::new();
    for c in cmds.items() {
        let Some(c) = c.as_list() else { return die(usage) };
        let argv: Option<Vec<String>> = c.items().iter().map(|a| a.as_str().map(|s| s.to_string())).collect();
        match argv {
            Some(a) if !a.is_empty() => list.push(a),
            _ => return die(usage),
        }
    }
    // SAFETY: getppid 没有参数、不会失败
    let parent = unsafe { libc::getppid() };
    let dir = local::ensure_dir()?;
    let lock = if free {
        None
    } else {
        let f = std::fs::OpenOptions::new().append(true).create(true).mode(0o600).open(path::join(&dir, "manage.lock"))?;
        if !flock(&f, libc::LOCK_EX | libc::LOCK_NB) {
            return exit(EXIT_BUSY);
        }
        Some(f)
    };
    let mut rc = 0;
    for (i, argv) in list.iter().enumerate() {
        // 这一条自己的事件文件：跑完接到总的那一份后面（起它的子进程读那一份）
        let mine = format!("{}.{i}", args[0]);
        let _ = std::fs::remove_file(&mine);
        let mut env = proc::environ();
        proc::env_set(&mut env, "CCA_EVENTS", &mine);
        match args.get(2) {
            Some(g) => proc::env_set(&mut env, "CCA_GRANT", g),
            None => env.retain(|(k, _)| k != "CCA_GRANT"),
        }
        let cmd = proc::Cmd::new(argv).env(env).stdin(In::Null).stdout(to).stderr(Out::Null);
        let st = cmd.spawn().and_then(|mut c| c.wait().map_err(proc::ProcError::Os));
        let code = st.ok().and_then(|s| s.code()).unwrap_or(1);
        if let Ok(text) = std::fs::read(&mine) {
            if let Ok(mut all) = std::fs::OpenOptions::new().append(true).open(&args[0]) {
                let _ = all.write_all(&text);
            }
        }
        let _ = std::fs::remove_file(&mine);
        if code != 0 {
            rc = code;
        }
    }
    super::status::status_kick();
    drop(lock);
    // SAFETY: 同上
    if unsafe { libc::getppid() } != parent {
        let _ = std::fs::remove_file(&args[0]);
    }
    if rc != 0 {
        return exit(rc);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn op(j: &str) -> Option<Op> {
        Op::parse(j.as_bytes())
    }

    #[test]
    fn swarm_asks() {
        let w = "0123456789abcdef";
        let board = |j: String| op(&format!(r#"{{"v":1,"op":"swarm_board","w":"{w}"{j}}}"#));
        assert_eq!(board(String::new()), Some(Op::SwarmBoard { swarm: w.into(), since: 0, entry: None }));
        assert_eq!(board(r#","f":12,"e":3"#.into()), Some(Op::SwarmBoard { swarm: w.into(), since: 12, entry: Some(3) }));
        for bad in [r#","f":-1"#, r#","f":"1""#, r#","e":1.5"#] {
            assert_eq!(board(bad.into()), None, "{bad}");
        }
        assert_eq!(op(r#"{"v":1,"op":"swarm_board","w":"0123456789ABCDEF"}"#), None);
        assert_eq!(op(r#"{"v":1,"op":"swarm_board"}"#), None);
        let route = |j: &str| op(&format!(r#"{{"v":1,"op":"swarm_route"{j}}}"#));
        assert_eq!(route(""), Some(Op::SwarmRoute { set: None, reset: false }));
        assert_eq!(route(r#","r":true"#), Some(Op::SwarmRoute { set: None, reset: true }));
        let set = |k: &str, ms: &[&str]| {
            Some(Op::SwarmRoute { set: Some((k.into(), ms.iter().map(|m| m.to_string()).collect())), reset: false })
        };
        assert_eq!(
            route(r#","c":"code","ms":["claude:fable","agy:gemini-4-carbon"]"#),
            set("code", &["claude:fable", "agy:gemini-4-carbon"])
        );
        assert_eq!(route(r#","c":"review","ms":[]"#), set("review", &[]));
        // 手机上的 SwarmRoute.specOK 一样：工具认得、模型名用得了（64 个字以内，非 ASCII 也行）、没有逗号；类认得、最多 8 个、不能又改又回到默认的
        let long = format!(r#","c":"code","ms":["codex:{}"]"#, "模".repeat(64));
        assert_eq!(route(&long), set("code", &[&format!("codex:{}", "模".repeat(64))]));
        for bad in [
            r#","c":"poetry","ms":[]"#,
            r#","c":"code""#,
            r#","c":"code","ms":["gemini:x"]"#,
            r#","c":"code","ms":["fable"]"#,
            r#","c":"code","ms":["claude:-x"]"#,
            r#","c":"code","ms":["claude:a,b"]"#,
            r#","c":"code","ms":["claude: x"]"#,
            ",\"c\":\"code\",\"ms\":[\"claude:a\u{ad}b\"]",
            r#","c":"code","ms":[1]"#,
            r#","c":"code","ms":["claude:fable"],"r":true"#,
            r#","r":"yes""#,
        ] {
            assert_eq!(route(bad), None, "{bad}");
        }
        let nine: Vec<String> = (1..=9).map(|i| format!(r#""codex:m{i}""#)).collect();
        assert_eq!(route(&format!(r#","c":"code","ms":[{}]"#, nine.join(","))), None, "多于 8 个");
        assert_eq!(route(&format!(r#","c":"code","ms":["codex:{}"]"#, "a".repeat(65))), None, "模型名太长");
    }

    #[test]
    fn risk_asks() {
        let ask = |j: &str| op(&format!(r#"{{"v":1,"op":"risk_set",{j}}}"#));
        let set = |key, val: &str| Some(Op::RiskSet { key, val: Some(val.into()) });
        assert_eq!(ask(r#""i":"safeguard","on":false"#), set("safeguard", "off"));
        assert_eq!(ask(r#""i":"safeguard","m":"default""#), set("safeguard", "default"));
        assert_eq!(ask(r#""i":"intercept","on":true"#), set("intercept", "on"));
        assert_eq!(ask(r#""i":"codex","on":true"#), set("codex", "on"));
        assert_eq!(ask(r#""i":"cooldown","x":15"#), set("cooldown", "15"));
        for bad in
            [r#""i":"safeguard""#, r#""i":"safeguard","x":1"#, r#""i":"safeguard","on":"yes""#, r#""i":"Safeguard","on":true"#]
        {
            assert_eq!(ask(bad), None, "{bad}");
        }
    }

    #[test]
    fn share_asks() {
        let (sid, m) = ("ab".repeat(16), "0123456789abcdef");
        let ask = |j: &str| op(&format!(r#"{{"v":1,"op":{j}}}"#));
        let of = |op: &str, more: &str| ask(&format!(r#""{op}","sid":"{sid}"{more}"#));
        assert_eq!(of("share_list", ""), Some(Op::ShareList { sid: sid.clone() }));
        let to = |n: usize| (0..n).map(|i| format!("{i:016x}")).collect::<Vec<_>>();
        let share = |ids: &[String], more: &str| of("share", &format!(r#","to":["{}"]{more}"#, ids.join("\",\"")));
        let want = |ids: &[String], control, life: &str, granted| {
            Some(Op::Share { sid: sid.clone(), to: ids.to_vec(), control, life: life.into(), granted })
        };
        assert_eq!(share(&to(1), r#","on":false,"for":"end""#), want(&to(1), false, "end", false));
        assert_eq!(share(&to(8), r#","on":true,"for":"8h","g":"remote_share""#), want(&to(8), true, "8h", true));
        let link = |life: &str, granted| Some(Op::ShareLink { sid: sid.clone(), life: life.into(), granted });
        assert_eq!(of("share_link", r#","for":"30m""#), link("30m", false));
        assert_eq!(of("share_link", r#","for":"1d","g":"remote_share""#), link("1d", true));
        assert_eq!(ask(&format!(r#""unshare","id":"{sid}""#)), Some(Op::Unshare { id: sid.clone() }));
        // 给谁、能不能操作、多久都要说清楚：少说一样的不当成默认的
        for more in
            [r#","on":true"#, r#","for":"8h""#, r#","on":1,"for":"8h""#, r#","on":true,"for":"8d""#, r#","on":true,"for":"""#]
        {
            assert_eq!(share(&to(1), more), None, "{more}");
        }
        let two = r#","on":false,"for":"end""#;
        let twice = [to(2), to(1)].concat();
        for bad in [to(9), twice, vec!["ABCDEF0123456789".into()], vec!["laptop".into()], vec![]] {
            assert_eq!(share(&bad, two), None, "{bad:?}");
        }
        assert_eq!(of("share", two), None);
        // 给 Team 外面的：不认「到会话结束」、超过一天的，也没有「能操作」这一说（写了不理）
        for life in ["end", "2d", "25h", "", "1h; rm -rf ~"] {
            assert_eq!(of("share_link", &format!(r#","for":"{life}""#)), None, "{life}");
        }
        assert_eq!(of("share_link", r#","for":"1h","on":true,"to":["0123456789abcdef"]"#), link("1h", false));
        for bad in [
            r#""share_list""#.to_string(),
            r#""share_list","sid":"abababab""#.into(),
            format!(r#""share_list","sid":"{}""#, sid.to_uppercase()),
            format!(r#""unshare","sid":"{sid}""#),
            r#""unshare","id":"abababab""#.into(),
            format!(r#""share_link","sid":"{sid}","for":"1h","g":"remote_pair""#),
            format!(r#""share","sid":"{sid}","to":["{m}"],"on":true,"for":"8h","g":true"#),
        ] {
            assert_eq!(ask(&bad), None, "{bad}");
        }
        // 做没做成、链接都在回话里：多等一会儿；看一看是启动器自己答的
        for j in [format!(r#""share_link","sid":"{sid}","for":"1h""#), format!(r#""share","sid":"{sid}","to":["{m}"]{two}"#)] {
            assert_eq!(ask(&j).unwrap().wait(), WAIT_TEST, "{j}");
        }
    }

    /// 共享的同意交给手机问；做完的回话里带着链接、现在共享给了谁
    #[test]
    fn share_answers() {
        let (sid, m) = ("ab".repeat(16), "0123456789abcdef");
        let asked = |item: &str| Said {
            fail: None,
            consent: Some(Asked {
                item: item.into(),
                scope: format!("{sid}:link"),
                title: "共享给 Team 外面的人".into(),
                question: "给一个只能看的链接吗？".into(),
                detail: "长".repeat(700),
            }),
            done: None,
        };
        let link = |granted| Op::ShareLink { sid: sid.clone(), life: "1h".into(), granted };
        let share = |granted| Op::Share { sid: sid.clone(), to: vec![m.into()], control: true, life: "end".into(), granted };
        for op in [link(false), share(false)] {
            let d = answer(&op, Some(1), &asked("remote_share"));
            assert_eq!((d.str("code").as_deref(), d.str("item").as_deref()), (Some("consent"), Some("remote_share")));
            assert!(d.str("detail").unwrap().chars().count() <= 600 && d.get("s").is_none(), "范围由启动器自己算，不交给手机");
        }
        // 同意过了还问、问的是别的：要在电脑上做
        for (op, item) in [(link(true), "remote_share"), (share(true), "remote_share"), (link(false), "remote_pair")] {
            assert_eq!(answer(&op, Some(1), &asked(item)).str("code").as_deref(), Some("host_consent"), "{op:?}：{item}");
        }
        let ok = || dict! { "v" => 1, "ok" => true };
        let url = "cca-remote://share?v=1&u=https%3A%2F%2Fhub.example.com&c=ABCD";
        let doc = |url: &str, id: &str| {
            format!(
                r#"{{"version":1,"kind":"remote_share_link","session":"{sid}","id":"{id}","url":"{url}","expires_epoch":1798600000}}"#
            )
        };
        let hub = HubKind::Team(crate::cmd::hub::TeamTag::NONE);
        let d = share_done(&link(true), None, hub, &doc(url, &sid), ok());
        assert_eq!((d.str("link").as_deref(), d.str("id").as_deref()), (Some(url), Some(sid.as_str())));
        assert_eq!(d.get("until").and_then(|v| v.as_num()), Some(1798600000.0));
        // 读不出链接：不当成做成了
        for bad in [String::new(), "不是 JSON".into(), doc("https://hub.example.com", &sid), doc(url, "abab")] {
            let d = share_done(&link(true), None, hub, &bad, ok());
            assert_eq!((d.get("ok").and_then(|v| v.as_bool()), d.str("code").as_deref()), (Some(false), Some("failed")), "{bad}");
        }
        assert!(share_done(&share(true), None, hub, "", ok()).get("link").is_none());
    }

    /// 定时任务的那几样：各自怎么读在 schedule/phone.rs 测，这里是它们怎么接进来
    #[test]
    fn schedule_asks() {
        let run = "0123456789abcdef";
        let ask = |j: &str| op(&format!(r#"{{"v":1,"op":{j}}}"#));
        assert_eq!(ask(r#""schedule_list""#), Some(Op::Schedule(Job::List { have: None })));
        assert_eq!(ask(r#""schedule_run","id":"0a1b2c3d""#), Some(Op::Schedule(Job::Do { id: "0a1b2c3d".into(), verb: "run" })));
        assert!(ask(r#""schedule_""#).is_none() && ask(r#""schedule_what","id":"0a1b2c3d""#).is_none());
        // 话最长 12000 字节，一帧放得下；要重新查额度、先结束那个会话的多等一会儿
        let long = "字".repeat(4000);
        assert!(ask(&format!(r#""schedule_add","t":"00000001","n":"整理","l":"{long}","at":["03:10"]"#)).is_some());
        let drop = |granted| Op::Schedule(Job::Drop { run: run.into(), granted });
        let pick = Op::Schedule(Job::Pick { template: "00000001".into() });
        assert!(pick.wait() == WAIT_TEST && drop(true).wait() == WAIT_TEST);
        assert_eq!(Op::Schedule(Job::Do { id: "0a1b2c3d".into(), verb: "run" }).wait(), WAIT);
        // 不要那些改动：cca 问的 schedule_drop 交给手机；同意过了还问、问的是别的：要在电脑上做
        let asked = |item: &str| Said {
            fail: None,
            consent: Some(Asked {
                item: item.into(),
                scope: run.into(),
                title: "不要「整理代码」改的这 3 个文件".into(),
                question: "删掉吗？".into(),
                detail: "删掉以后找不回来。".into(),
            }),
            done: None,
        };
        let d = answer(&drop(false), Some(1), &asked("schedule_drop"));
        assert_eq!((d.str("code").as_deref(), d.str("item").as_deref()), (Some("consent"), Some("schedule_drop")));
        for (op, item) in [(drop(true), "schedule_drop"), (drop(false), "reset_credit"), (pick, "schedule_drop")] {
            assert_eq!(answer(&op, Some(1), &asked(item)).str("code").as_deref(), Some("host_consent"), "{op:?}：{item}");
        }
        // 做成了：cca 说的那一句，在手机上说的是「那台电脑」
        let done =
            Said { fail: None, consent: None, done: Some("合并进 main 了：只在这台电脑上，没有推送".into()) };
        let merge = Op::Schedule(Job::Merge { run: run.into() });
        let d = answer(&merge, Some(0), &done);
        assert_eq!(d.str("text").as_deref(), Some("合并进 main 了：只在那台电脑上，没有推送"));
        assert!(finished(&d) && !finished(&refused("no_run")));
        let failed =
            Said {
                fail: Some(("error".into(), "没有合并：这台电脑上 main 有没提交的改动".into())), consent: None, done: None
            };
        let d = answer(&merge, Some(1), &failed);
        assert_eq!(
            (d.str("code").as_deref(), d.str("text").as_deref()),
            (Some("error"), Some("没有合并：那台电脑上 main 有没提交的改动"))
        );
        assert!(!finished(&dict! { "v" => 1, "ok" => true, "pending" => true }), "还在做的不算做完");
    }

    /// 命令退出了，它起的后台进程还拿着管道：只拿已经写了的，不等
    #[test]
    fn what_a_finished_command_wrote() {
        let argv = ["/bin/sh", "-c", "echo one; sleep 20 & echo two"].map(String::from);
        let mut child = proc::Cmd::new(&argv).stdin(In::Null).stdout(Out::Capture).stderr(Out::Null).spawn().unwrap();
        child.wait().unwrap();
        let at = monotonic();
        assert_eq!(Piped::new(child.stdout.take()).text(), "one\ntwo\n");
        assert!(monotonic() - at < 5.0);
        assert_eq!(Piped::new(None::<std::process::ChildStdout>).text(), "", "没要 stdout 的");
    }

    /// 一根管道装不下的：边等边拿，它才跑得完；太多的只留前面那些
    #[test]
    fn what_a_long_command_writes() {
        for (kib, want) in [(200, 200 << 10), (600, OUT_MAX)] {
            let argv = ["/bin/sh".into(), "-c".into(), format!("head -c {} /dev/zero | tr '\\0' x", kib << 10)];
            let mut child = proc::Cmd::new(&argv).stdin(In::Null).stdout(Out::Capture).stderr(Out::Null).spawn().unwrap();
            let (mut out, end) = (Piped::new(child.stdout.take()), monotonic() + 30.0);
            while child.try_wait().unwrap().is_none() {
                assert!(monotonic() < end, "没跑完");
                out.more();
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            assert_eq!(out.text().len(), want, "{kib} KiB");
        }
    }

    #[test]
    fn relay_asks() {
        let ask = |j: &str| op(&format!(r#"{{"v":1,"op":{j}}}"#));
        let relay = |place, how| Some(Op::Relay { place, how });
        assert_eq!(ask(r#""relay","w":"router","n":"2890d7""#), relay(Place::Router, Relay::Use("2890d7".into())));
        assert_eq!(ask(r#""relay","w":"local","n":"direct""#), relay(Place::Local, Relay::Use("direct".into())));
        assert_eq!(ask(r#""relay_prefer","w":"router""#), relay(Place::Router, Relay::Prefer));
        assert_eq!(ask(r#""relay_speed","w":"local","n":"9e6c92""#), relay(Place::Local, Relay::Speed("9e6c92".into())));
        assert_eq!(ask(r#""relay_test","w":"router""#), relay(Place::Router, Relay::Test));
        let ips = |l: &[&str]| relay(Place::Router, Relay::Ips("9e6c92".into(), l.iter().map(|s| s.to_string()).collect()));
        let set = |l: &str| ask(&format!(r#""relay_ip","w":"router","n":"9e6c92","ips":[{l}]"#));
        assert_eq!(set(""), ips(&[]), "不用优选 IP");
        assert_eq!(set(r#""192.0.2.1"," 192.0.2.2 ","192.0.2.1","2001:db8::1""#), ips(&["192.0.2.1", "192.0.2.2", "2001:db8::1"]));
        let many: Vec<String> = (1..=11).map(|i| format!(r#""192.0.2.{i}""#)).collect();
        assert!(set(&many[..10].join(",")).is_some() && set(&many.join(",")).is_none(), "最多 10 个");
        for bad in [r#""relay.example.com""#, r#""0.0.0.0""#, r#""192.0.2.1",7"#, r#""192.0.2.1 off""#] {
            assert_eq!(set(bad), None, "{bad}");
        }
        for bad in [
            r#""relay","n":"2890d7""#,
            r#""relay","w":"away","n":"2890d7""#,
            r#""relay","w":"router""#,
            r#""relay","w":"router","n":"HK-A""#,
            r#""relay","w":"router","n":"2890D7""#,
            r#""relay_speed","w":"router""#,
            r#""relay_ip","w":"router","n":"9e6c92""#,
            r#""relay_test""#,
            r#""relay_prefer""#,
        ] {
            assert_eq!(ask(bad), None, "{bad}");
        }

        // 照这个配对的 Team 的中转变成 cca 命令；Team 换过了的、不走 Cloudflare 的测速是 relay_gone
        let s = relay::Set {
            tid: "4f".repeat(16),
            team: "Lab".into(),
            relays: vec![relay::Relay { name: "HK-A".into(), cf: false }, relay::Relay { name: "SG-CF".into(), cf: true }],
            via: vec!["US-A".into()],
        };
        let run = |place, how| relay_cmd(&s, place, &how).map(|c| c[1..].join(" "));
        let (hk, cf, tid) = (s.id_of("HK-A"), s.id_of("SG-CF"), s.tid.clone());
        assert_eq!(run(Place::Router, Relay::Use(hk.clone())), Ok(format!("relay use HK-A --team {tid} --router")));
        assert_eq!(run(Place::Local, Relay::Use("direct".into())), Ok(format!("relay use direct --team {tid} --local")));
        assert_eq!(run(Place::Router, Relay::Prefer), Ok(format!("relay prefer --team {tid} --router")));
        assert_eq!(run(Place::Local, Relay::Speed(cf.clone())), Ok(format!("relay speedtest SG-CF --team {tid} --local")));
        assert_eq!(run(Place::Router, Relay::Ips(cf.clone(), vec![])), Ok(format!("relay ip SG-CF off --team {tid} --router")));
        assert_eq!(
            run(Place::Router, Relay::Ips(cf, vec!["192.0.2.1".into(), "192.0.2.2".into()])),
            Ok(format!("relay ip SG-CF 192.0.2.1 192.0.2.2 --team {tid} --router"))
        );
        assert_eq!(run(Place::Router, Relay::Test), Ok(format!("relay test --team {tid} --router")));
        for gone in [Relay::Use("000000".into()), Relay::Speed(hk.clone()), Relay::Ips(hk, vec![]), Relay::Speed("direct".into())] {
            assert_eq!(run(Place::Router, gone), Err("relay_gone"));
        }
        // 测速、测延迟多等一会儿：没测成的原因、测出来的延迟只在回话里
        assert_eq!(ask(r#""relay_speed","w":"local","n":"9e6c92""#).unwrap().wait(), WAIT_TEST);
        assert_eq!((ask(r#""relay_test","w":"local""#).unwrap().wait(), Op::Cost.wait()), (WAIT_TEST, WAIT));
    }

    #[test]
    fn asks() {
        let a = "0123456789abcdef";
        assert_eq!(op(r#"{"v":1,"op":"usage"}"#), Some(Op::Usage { tool: None, account: None }));
        assert_eq!(op(r#"{"v":1,"op":"usage","k":"codex"}"#), Some(Op::Usage { tool: Some("codex".into()), account: None }));
        assert_eq!(op(&format!(r#"{{"v":1,"op":"usage","a":"{a}"}}"#)), Some(Op::Usage { tool: None, account: Some(a.into()) }));
        assert_eq!(op(r#"{"v":1,"op":"cost"}"#), Some(Op::Cost));
        // 标记套餐、来源：项和值都要认得，账号不能少
        let mark = |more: &str| op(&format!(r#"{{"v":1,"op":"risk_mark","a":"{a}"{more}}}"#));
        assert_eq!(mark(r#","i":"plan","m":"ultra""#), Some(Op::RiskMark { account: a.into(), item: "plan", value: "ultra" }));
        assert_eq!(
            mark(r#","i":"source","m":"default""#),
            Some(Op::RiskMark { account: a.into(), item: "source", value: "default" })
        );
        for team in ["this", "default"] {
            assert_eq!(
                mark(&format!(r#","i":"team","m":"{team}""#)),
                Some(Op::RiskMark { account: a.into(), item: "team", value: team }),
                "是不是这个配对的 Team 给的"
            );
        }
        for bad in [
            r#","i":"plan","m":"own""#,
            r#","i":"source""#,
            r#","i":"name","m":"pro""#,
            r#","i":"team","m":"abababababababababababababababab""#,
            "",
        ] {
            assert_eq!(mark(bad), None, "{bad}");
        }
        assert_eq!(op(r#"{"v":1,"op":"risk_mark","i":"plan","m":"pro"}"#), None);
        assert_eq!(op(r#"{"v":1,"op":"remote","on":false}"#), Some(Op::Remote(false)));
        assert_eq!(op(r#"{"v":1,"op":"cost_line","on":true}"#), Some(Op::CostLine(true)));
        assert_eq!(op(r#"{"v":1,"op":"cost_line","on":false}"#), Some(Op::CostLine(false)));
        assert_eq!(op(r#"{"v":1,"op":"inline","on":true}"#), Some(Op::Inline(true)));
        assert_eq!(op(r#"{"v":1,"op":"lan","on":false}"#), Some(Op::Lan(false)));
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"exit_tz","a":"{a}","on":false}}"#)),
            Some(Op::ExitTz { account: a.into(), on: false })
        );
        assert_eq!(op(&format!(r#"{{"v":1,"op":"exit_tz","a":"{a}"}}"#)), None, "没说开还是关");
        assert_eq!(op(r#"{"v":1,"op":"exit_tz","on":true}"#), None, "没说哪个账号");
        assert_eq!(op(&format!(r#"{{"v":1,"op":"exit_tz","a":"{a}","on":"yes"}}"#)), None);
        assert_eq!(op(r#"{"v":1,"op":"cost_review","m":"gpt-6.2-astra"}"#), Some(Op::CostReview("gpt-6.2-astra")));
        assert_eq!(op(r#"{"v":1,"op":"cost_review","m":"default"}"#), Some(Op::CostReview("gpt-6-luna")));
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"rename","a":"{a}","n":" 新名字 "}}"#)),
            Some(Op::Rename { account: a.into(), alias: "新名字".into() })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"rename","a":"{a}","n":""}}"#)),
            Some(Op::Rename { account: a.into(), alias: "".into() })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"reorder","k":"claude","o":["{a}"]}}"#)),
            Some(Op::Reorder { tool: "claude".into(), order: vec![a.into()] })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"team_alias","a":"{a}","t":"fedcba9876543210"}}"#)),
            Some(Op::TeamAlias { account: a.into(), team: "fedcba9876543210".into() })
        );
        assert_eq!(op(r#"{"v":1,"op":"team_alias_all"}"#), Some(Op::TeamAliasAll { team: None, scope: None }));
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"team_alias_all","t":"fedcba9876543210","s":"{a}"}}"#)),
            Some(Op::TeamAliasAll { team: Some("fedcba9876543210".into()), scope: Some(a.into()) })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"team_alias_all","s":"{a}"}}"#)),
            Some(Op::TeamAliasAll { team: None, scope: Some(a.into()) })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"team_park","a":"{a}"}}"#)),
            Some(Op::TeamDropped { account: a.into(), how: Dropped::Park })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"team_keep","a":"{a}"}}"#)),
            Some(Op::TeamDropped { account: a.into(), how: Dropped::Keep })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"team_rm","a":"{a}"}}"#)),
            Some(Op::TeamDropped { account: a.into(), how: Dropped::Delete { granted: false } })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"team_rm","a":"{a}","g":"dropped_delete"}}"#)),
            Some(Op::TeamDropped { account: a.into(), how: Dropped::Delete { granted: true } })
        );
        assert_eq!(op(&format!(r#"{{"v":1,"op":"fingerprint","a":"{a}"}}"#)), Some(Op::Fingerprint { account: a.into() }));
        assert_eq!(op(r#"{"v":1,"op":"fingerprint"}"#), None, "没说哪个账号");
        assert_eq!(op(r#"{"v":1,"op":"fingerprint","a":"0123"}"#), None);
        assert_eq!(
            op(r#"{"v":1,"op":"fp_threshold","k":"codex","p":70}"#),
            Some(Op::FpThreshold { tool: "codex".into(), pct: 70 })
        );
        assert_eq!(op(r#"{"v":1,"op":"fp_threshold","k":"agy","p":1}"#), Some(Op::FpThreshold { tool: "agy".into(), pct: 1 }));
        for bad in [
            r#"{"v":1,"op":"fp_threshold","k":"codex","p":0}"#,
            r#"{"v":1,"op":"fp_threshold","k":"codex","p":100}"#,
            r#"{"v":1,"op":"fp_threshold","k":"codex","p":"70"}"#,
            r#"{"v":1,"op":"fp_threshold","k":"codex"}"#,
            r#"{"v":1,"op":"fp_threshold","k":"gemini","p":70}"#,
            r#"{"v":1,"op":"fp_threshold","p":70}"#,
        ] {
            assert_eq!(op(bad), None, "阈值不在 1～99、不是整数，工具不认得、没说：{bad}");
        }
        assert_eq!(op(r#"{"v":1,"op":"session_limit","i":"max","x":5}"#), Some(Op::SessionLimit { key: "max", value: 5 }));
        assert_eq!(
            op(r#"{"v":1,"op":"session_limit","i":"claude_max","x":3}"#),
            Some(Op::SessionLimit { key: "claude_max", value: 3 })
        );
        assert_eq!(op(r#"{"v":1,"op":"session_limit","i":"global","x":0}"#), Some(Op::SessionLimit { key: "global", value: 0 }));
        assert_eq!(
            op(r#"{"v":1,"op":"session_limit","i":"global","x":999}"#),
            Some(Op::SessionLimit { key: "global", value: 999 })
        );
        for bad in [
            r#"{"v":1,"op":"session_limit","i":"max","x":100}"#,
            r#"{"v":1,"op":"session_limit","i":"gap","x":61}"#,
            r#"{"v":1,"op":"session_limit","i":"max","x":-1}"#,
            r#"{"v":1,"op":"session_limit","i":"max","x":"5"}"#,
            r#"{"v":1,"op":"session_limit","i":"smooth","x":1}"#,
            r#"{"v":1,"op":"session_limit","x":5}"#,
            r#"{"v":1,"op":"session_limit","i":"max"}"#,
        ] {
            assert_eq!(op(bad), None, "超出这一项的范围、不是整数，项不认得（不能调的不认）、没说：{bad}");
        }
        // 并行评审：开着要说请哪个账号，关掉不带账号（少说一样的不当成关掉）；模型、强度、快速模式没带的不动
        let review = |more: &str| op(&format!(r#"{{"v":1,"op":"reviewer","on":true,"a":"{a}"{more}}}"#));
        let only = || Review { account: a.into(), ..Review::default() };
        assert_eq!(review(""), Some(Op::Reviewer("claude", Some(only()))));
        let all = Review { model: Some("gpt-6.2-sol".into()), effort: Some("default".into()), fast: Some(Some(false)), ..only() };
        assert_eq!(
            all.args("codex:x".into()),
            ["reviewer", "codex:x", "--model", "gpt-6.2-sol", "--effort", "default", "--fast", "off"]
        );
        assert_eq!(only().args("agy:x".into()), ["reviewer", "agy:x"]);
        assert_eq!(review(r#","f":"default""#), Some(Op::Reviewer("claude", Some(Review { fast: Some(None), ..only() }))));
        assert_eq!(Review { fast: Some(None), ..only() }.args("codex:x".into()), ["reviewer", "codex:x", "--fast", "default"]);
        assert_eq!(review(r#","m":"gpt-6.2-sol","e":"default","f":false"#), Some(Op::Reviewer("claude", Some(all))));
        assert_eq!(op(r#"{"v":1,"op":"reviewer","on":false}"#), Some(Op::Reviewer("claude", None)));
        // 哪种工具的会话（`t`）：没写的是 Claude Code 的；认不得的不做
        assert_eq!(review(r#","t":"codex""#), Some(Op::Reviewer("codex", Some(only()))));
        assert_eq!(op(r#"{"v":1,"op":"reviewer","on":false,"t":"agy"}"#), Some(Op::Reviewer("agy", None)));
        for bad in [r#","t":"gemini""#, r#","t":1"#, r#","t":"""#] {
            assert_eq!(review(bad), None, "{bad}");
        }
        for bad in [r#"{"v":1,"op":"reviewer"}"#, r#"{"v":1,"op":"reviewer","on":true}"#, r#"{"v":1,"op":"reviewer","on":1}"#] {
            assert_eq!(op(bad), None, "{bad}");
        }
        for bad in [r#","m":"--help""#, r#","m":"a b""#, r#","m":1"#, r#","e":"ultra""#, r#","f":"on""#] {
            assert_eq!(review(bad), None, "{bad}");
        }
        assert_eq!(op(&format!(r#"{{"v":1,"op":"reviewer","on":false,"a":"{a}"}}"#)), None);
        assert_eq!(op(&format!(r#"{{"v":1,"op":"reset","a":"{a}"}}"#)), Some(Op::Reset { account: a.into(), granted: false }));
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"reset","a":"{a}","g":"reset_credit"}}"#)),
            Some(Op::Reset { account: a.into(), granted: true })
        );
        // 账号浏览器的资料：备份只要账号；恢复还要备份的编号（browser.backups 的 id 那个样子），同意的只认 browser_restore
        assert_eq!(op(&format!(r#"{{"v":1,"op":"browser_backup","a":"{a}"}}"#)), Some(Op::BrowserBackup { account: a.into() }));
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"browser_restore","a":"{a}","b":"20261216-101500"}}"#)),
            Some(Op::BrowserRestore { account: a.into(), backup: "20261216-101500".into(), granted: false })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"browser_restore","a":"{a}","b":"20261216-101500-2","g":"browser_restore"}}"#)),
            Some(Op::BrowserRestore { account: a.into(), backup: "20261216-101500-2".into(), granted: true })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"team"}}"#)),
            Some(Op::BrowserConfig { account: a.into(), to: ConfigTo::Team, granted: false })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"own","g":"browser_config"}}"#)),
            Some(Op::BrowserConfig { account: a.into(), to: ConfigTo::Own, granted: true })
        );
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"set","m":"apple-m4-mbp14","os":"26.3.0"}}"#)),
            Some(Op::BrowserConfig {
                account: a.into(),
                to: ConfigTo::Set { model: "apple-m4-mbp14".into(), os: "26.3.0".into() },
                granted: false
            })
        );
        // 真实硬件不带系统；别的机型要带
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"set","m":"host","g":"browser_config"}}"#)),
            Some(Op::BrowserConfig {
                account: a.into(),
                to: ConfigTo::Set { model: "host".into(), os: String::new() },
                granted: true
            })
        );
        assert_eq!(op(&format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"set","m":"apple-m4-mbp14"}}"#)), None);
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"browser_kernel","a":"{a}","on":false}}"#)),
            Some(Op::BrowserKernel { account: a.into(), on: false })
        );
        // 和云端自动同步、现在就同步：一个账号的，或者看得到的一起；一键备份不带别的
        assert_eq!(
            op(&format!(r#"{{"v":1,"op":"browser_sync","a":"{a}","on":false}}"#)),
            Some(Op::BrowserSync { account: Some(a.into()), on: false })
        );
        assert_eq!(op(r#"{"v":1,"op":"browser_sync","on":true}"#), Some(Op::BrowserSync { account: None, on: true }));
        assert_eq!(op(r#"{"v":1,"op":"browser_backup_all"}"#), Some(Op::BrowserBackupAll));
        let now = |account: Option<&str>| Op::BrowserSyncNow { account: account.map(str::to_string) };
        assert_eq!(op(r#"{"v":1,"op":"browser_sync_now"}"#), Some(now(None)));
        assert_eq!(op(&format!(r#"{{"v":1,"op":"browser_sync_now","a":"{a}"}}"#)), Some(now(Some(a))));
        for who in [None, Some(a)] {
            assert!(now(who).wait() > Op::BrowserBackup { account: a.into() }.wait(), "传到云端：多等一会儿");
        }
        assert!(Op::BrowserBackupAll.wait() > Op::BrowserBackup { account: a.into() }.wait(), "账号多：多等一会儿");
        // 看不懂的：回 bad
        for bad in [
            r#"{"v":1,"op":"browser_sync"}"#.to_string(),
            r#"{"v":1,"op":"browser_sync","a":"0123","on":true}"#.into(),
            r#"{"v":1,"op":"browser_sync_now","a":"0123"}"#.into(),
            format!(r#"{{"v":1,"op":"browser_sync","a":"{a}","on":1}}"#),
            format!(r#"{{"v":1,"op":"browser_config","a":"{a}"}}"#),
            format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"latest"}}"#),
            format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"team","g":"browser_restore"}}"#),
            format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"set"}}"#),
            format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"set","m":"apple-m4-mbp14"}}"#),
            format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"set","m":"--macos","os":"26.3.0"}}"#),
            format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"set","m":"apple-m4-mbp14","os":"latest"}}"#),
            format!(r#"{{"v":1,"op":"browser_config","a":"{a}","b":"set","m":"a:b,c","os":"26.3.0"}}"#),
            format!(r#"{{"v":1,"op":"browser_kernel","a":"{a}"}}"#),
            format!(r#"{{"v":1,"op":"browser_kernel","a":"{a}","on":"off"}}"#),
            r#"{"v":2,"op":"cost"}"#.to_string(),
            r#"{"v":1}"#.into(),
            r#"{"v":1,"op":"login"}"#.into(),
            r#"{"v":1,"op":"usage","k":"gemini"}"#.into(),
            r#"{"v":1,"op":"usage","a":"0123"}"#.into(),
            r#"{"v":1,"op":"remote"}"#.into(),
            r#"{"v":1,"op":"remote","on":"yes"}"#.into(),
            r#"{"v":1,"op":"cost_line"}"#.into(),
            r#"{"v":1,"op":"inline"}"#.into(),
            r#"{"v":1,"op":"lan","on":1}"#.into(),
            r#"{"v":1,"op":"cost_review"}"#.into(),
            r#"{"v":1,"op":"cost_review","m":"codex-auto-review"}"#.into(),
            r#"{"v":1,"op":"cost_review","m":"claude-opus-5-5"}"#.into(),
            r#"{"v":1,"op":"cost_review","m":"gpt-6-luna; rm -rf ~"}"#.into(),
            r#"{"v":1,"op":"cost_review","m":true}"#.into(),
            format!(r#"{{"v":1,"op":"rename","a":"{a}"}}"#),
            r#"{"v":1,"op":"rename","n":"x"}"#.into(),
            format!(r#"{{"v":1,"op":"rename","a":"{a}","n":"a\nb"}}"#),
            format!(r#"{{"v":1,"op":"rename","a":"{a}","n":"{}"}}"#, "长".repeat(65)),
            format!(r#"{{"v":1,"op":"team_alias","a":"{a}"}}"#),
            format!(r#"{{"v":1,"op":"team_alias","a":"{a}","t":"FEDCBA9876543210"}}"#),
            format!(r#"{{"v":1,"op":"team_alias","t":"{a}"}}"#),
            r#"{"v":1,"op":"team_alias_all","t":"FEDCBA9876543210"}"#.into(),
            r#"{"v":1,"op":"team_alias_all","s":"alias_reset"}"#.into(),
            r#"{"v":1,"op":"team_alias_all","s":true}"#.into(),
            r#"{"v":1,"op":"team_park"}"#.into(),
            r#"{"v":1,"op":"team_keep","a":"ABCDEF0123456789"}"#.into(),
            r#"{"v":1,"op":"team_rm"}"#.into(),
            format!(r#"{{"v":1,"op":"team_rm","a":"{a}","g":"reset_credit"}}"#),
            format!(r#"{{"v":1,"op":"team_rm","a":"{a}","g":true}}"#),
            format!(r#"{{"v":1,"op":"reorder","o":["{a}"]}}"#),
            r#"{"v":1,"op":"reorder","k":"claude","o":[]}"#.into(),
            r#"{"v":1,"op":"reorder","k":"claude","o":["ABCDEF0123456789"]}"#.into(),
            format!(r#"{{"v":1,"op":"reset","a":"{a}","g":"router_reload"}}"#),
            r#"{"v":1,"op":"reset"}"#.into(),
            r#"{"v":1,"op":"browser_backup"}"#.into(),
            r#"{"v":1,"op":"browser_restore","b":"20261216-101500"}"#.into(),
            format!(r#"{{"v":1,"op":"browser_restore","a":"{a}"}}"#),
            format!(r#"{{"v":1,"op":"browser_restore","a":"{a}","b":"latest"}}"#),
            format!(r#"{{"v":1,"op":"browser_restore","a":"{a}","b":"../20261216-101500"}}"#),
            format!(r#"{{"v":1,"op":"browser_restore","a":"{a}","b":"20261216-101500:x"}}"#),
            format!(r#"{{"v":1,"op":"browser_restore","a":"{a}","b":20261216}}"#),
            format!(r#"{{"v":1,"op":"browser_restore","a":"{a}","b":"20261216-101500","g":"reset_credit"}}"#),
            "不是 JSON".into(),
            format!(r#"{{"v":1,"op":"cost","x":"{}"}}"#, "x".repeat(ASK_MAX)),
        ] {
            assert_eq!(op(&bad), None, "{bad}");
        }
    }

    #[test]
    fn answers() {
        let said = |fail: Option<(&str, &str)>, consent: Option<&str>| Said {
            fail: fail.map(|(c, m)| (c.to_string(), m.to_string())),
            consent: consent.map(|i| Asked {
                item: i.to_string(),
                scope: "0123456789abcdef".into(),
                title: "重置 bob@example.com 的额度".into(),
                question: "现在用掉一次重置机会吗？".into(),
                detail: "还剩 2 次".into(),
            }),
            done: None,
        };
        let reset = |granted| Op::Reset { account: "0".repeat(16), granted };
        let d = answer(&reset(false), Some(1), &said(None, Some("reset_credit")));
        assert_eq!(d.str("code").as_deref(), Some("consent"));
        assert_eq!(d.str("title").as_deref(), Some("重置 bob 的额度"), "邮箱只留 @ 前面那一截");
        assert_eq!(d.str("detail").as_deref(), Some("还剩 2 次"));
        // 同意过了还问、问的是别的：要在电脑上做
        assert_eq!(answer(&reset(true), Some(1), &said(None, Some("reset_credit"))).str("code").as_deref(), Some("host_consent"));
        // 删除 Team 不再分配的账号：cca 问的 dropped_delete 交给手机；同意过了还问、问的是别的同意项：要在电脑上做
        let rm = |granted| Op::TeamDropped { account: "0".repeat(16), how: Dropped::Delete { granted } };
        let d = answer(&rm(false), Some(1), &said(None, Some("dropped_delete")));
        assert_eq!((d.str("code").as_deref(), d.str("item").as_deref()), (Some("consent"), Some("dropped_delete")));
        assert_eq!(answer(&rm(true), Some(1), &said(None, Some("dropped_delete"))).str("code").as_deref(), Some("host_consent"));
        assert_eq!(answer(&rm(false), Some(1), &said(None, Some("reset_credit"))).str("code").as_deref(), Some("host_consent"));
        // 恢复账号浏览器的资料：cca 问的 browser_restore 交给手机（邮箱只留 @ 前面那一截）；同意过了还问、问的是别的同意项：要在电脑上做
        let restore = |granted| Op::BrowserRestore { account: "0".repeat(16), backup: "20261216-101500".into(), granted };
        let mut asked = said(None, Some("browser_restore"));
        if let Some(c) = asked.consent.as_mut() {
            c.title = "恢复 alice@example.com 的浏览器资料".into();
            c.question = "用 2026-12-16 10:15 的这份手动备份（554 B）换掉 alice@example.com 现在的浏览器资料吗？".into();
        }
        let d = answer(&restore(false), Some(1), &asked);
        assert_eq!((d.str("code").as_deref(), d.str("item").as_deref()), (Some("consent"), Some("browser_restore")));
        assert_eq!(
            (d.str("title").as_deref(), d.str("question").as_deref()),
            (Some("恢复 alice 的浏览器资料"), Some("用 2026-12-16 10:15 的这份手动备份（554 B）换掉 alice 现在的浏览器资料吗？"))
        );
        assert!(d.get("s").is_none(), "范围由启动器自己算，不交给手机");
        assert_eq!(answer(&restore(true), Some(1), &asked).str("code").as_deref(), Some("host_consent"));
        assert_eq!(
            answer(&restore(false), Some(1), &said(None, Some("reset_credit"))).str("code").as_deref(),
            Some("host_consent")
        );
        // 换账号浏览器的配置：cca 问的 browser_config 交给手机，别的同意项替不了
        let switch = |granted| Op::BrowserConfig { account: "0".repeat(16), to: ConfigTo::Team, granted };
        let d = answer(&switch(false), Some(1), &said(None, Some("browser_config")));
        assert_eq!((d.str("code").as_deref(), d.str("item").as_deref()), (Some("consent"), Some("browser_config")));
        assert_eq!(
            answer(&switch(true), Some(1), &said(None, Some("browser_config"))).str("code").as_deref(),
            Some("host_consent")
        );
        assert_eq!(answer(&switch(false), Some(1), &asked).str("code").as_deref(), Some("host_consent"));
        let backup = Op::BrowserBackup { account: "0".repeat(16) };
        assert_eq!(answer(&backup, Some(1), &asked).str("code").as_deref(), Some("host_consent"), "备份不用同意");
        // 做完：cca 说的那句（备份好了多大、换成了哪一份）；Chrome 开着：cca 的原因码和那句话
        let mut backed = said(None, None);
        backed.done = Some("备份好了 alice@example.com 的浏览器资料（554 B）".into());
        assert_eq!(answer(&backup, Some(0), &backed).str("text").as_deref(), Some("备份好了 alice 的浏览器资料（554 B）"));
        let mut restored = said(None, None);
        restored.done = Some("alice@example.com 的浏览器资料换成了 2026-12-16 10:15 的备份".into());
        assert_eq!(
            answer(&restore(true), Some(0), &restored).str("text").as_deref(),
            Some("alice 的浏览器资料换成了 2026-12-16 10:15 的备份")
        );
        let open = said(Some(("browser_open", "alice@example.com 的 Chrome 还开着：先退出它（在那个窗口里按 ⌘Q），再备份")), None);
        let d = answer(&backup, Some(1), &open);
        assert_eq!(
            (d.str("code").as_deref(), d.str("text").as_deref()),
            (Some("browser_open"), Some("alice 的 Chrome 还开着：先退出它（在那个窗口里按 ⌘Q），再备份"))
        );
        // 一键备份：做完说备份好了几个；有没备份成的，说清楚是哪几个
        let mut all = said(Some(("browser_backup_part", "备份好了 2 个账号的浏览器。没备份成的：bob@example.com：存不上")), None);
        let d = answer(&Op::BrowserBackupAll, Some(1), &all);
        assert_eq!(
            (d.str("code").as_deref(), d.str("text").as_deref()),
            (Some("browser_backup_part"), Some("备份好了 2 个账号的浏览器。没备份成的：bob：存不上"))
        );
        all = said(None, None);
        all.done = Some("备份好了 3 个账号的浏览器，3 个在云端也有了".into());
        let text = |op: &Op| answer(op, Some(0), &all).str("text").map(|s| s.to_string());
        assert_eq!(text(&Op::BrowserBackupAll).as_deref(), Some("备份好了 3 个账号的浏览器，3 个在云端也有了"));
        assert!(text(&Op::BrowserSync { account: None, on: true }).is_some());
        // 代理中转：要重载路由器的不交给手机（已经记下了，说在电脑上同步）；别的同意项替不了；换好了、没测成照 cca 说的
        let relay = |how| Op::Relay { place: Place::Router, how };
        for (how, item) in [
            (Relay::Use("2890d7".into()), "router_reload"),
            (Relay::Prefer, "router_reload"),
            (Relay::Speed("9e6c92".into()), "router_restart"),
            (Relay::Ips("9e6c92".into(), vec![]), "router_reload"),
        ] {
            let d = answer(&relay(how), Some(1), &said(Some(("sync_failed", "记下了，要等路由器重载一次才生效")), Some(item)));
            assert_eq!((d.get("ok").and_then(|v| v.as_bool()), d.str("text").as_deref()), (Some(true), Some(RELAY_LATER)));
        }
        let d = answer(&relay(Relay::Use("direct".into())), Some(1), &said(None, Some("core_download")));
        assert_eq!(d.str("code").as_deref(), Some("host_consent"));
        let mut used = said(None, None);
        used.done = Some("「Lab」的账号经 SG-CF 连（路由器 192.0.2.10）".into());
        assert_eq!(
            answer(&relay(Relay::Use("9e6c92".into())), Some(0), &used).str("text").as_deref(),
            Some("「Lab」的账号经 SG-CF 连（路由器 …）")
        );
        let d = answer(
            &relay(Relay::Speed("9e6c92".into())),
            Some(1),
            &said(Some(("relay_speed", "Cloudflare 的地址一个都连不上")), None),
        );
        assert_eq!(
            (d.str("code").as_deref(), d.str("text").as_deref()),
            (Some("relay_speed"), Some("Cloudflare 的地址一个都连不上"))
        );
        let keep = Op::TeamDropped { account: "0".repeat(16), how: Dropped::Keep };
        assert_eq!(answer(&keep, Some(1), &said(None, Some("dropped_delete"))).str("code").as_deref(), Some("host_consent"));
        assert_eq!(answer(&Op::Cost, Some(1), &said(None, Some("router_reload"))).str("code").as_deref(), Some("host_consent"));
        assert_eq!(answer(&Op::Cost, Some(EXIT_BUSY), &said(None, None)).str("code").as_deref(), Some("running"));
        assert_eq!(answer(&Op::Cost, Some(0), &said(None, None)).get("ok").and_then(|v| v.as_bool()), Some(true));
        let usage = Op::Usage { tool: None, account: None };
        assert_eq!(
            answer(&usage, Some(3), &said(Some(("x", "y")), None)).get("ok").and_then(|v| v.as_bool()),
            Some(true),
            "查用量的结果在账号的状态里"
        );
        let ren = Op::Rename { account: "0".repeat(16), alias: "x".into() };
        let d = answer(&ren, Some(1), &said(Some(("alias_locked", "工作(alice@example.com) 的别名是 Team 定的")), None));
        assert_eq!(
            (d.str("code").as_deref(), d.str("text").as_deref()),
            (Some("alias_locked"), Some("工作(alice) 的别名是 Team 定的"))
        );
        let d = answer(&ren, Some(1), &said(Some(("Bad Code", "x")), None));
        assert_eq!(d.str("code").as_deref(), Some("failed"));
        assert_eq!(answer(&ren, None, &said(None, None)).str("code").as_deref(), Some("failed"), "被信号结束的");
        // 一起恢复默认别名：cca 问的 alias_reset 交给手机，范围（那张单子的编号）一起给；带着它又问了是单子变了；别的同意项、样子不对的范围替不了
        let all = |scope: Option<&str>| Op::TeamAliasAll { team: None, scope: scope.map(str::to_string) };
        let d = answer(&all(None), Some(1), &said(None, Some("alias_reset")));
        assert_eq!((d.str("code").as_deref(), d.str("s").as_deref()), (Some("consent"), Some("0123456789abcdef")));
        assert_eq!(d.str("item").as_deref(), Some("alias_reset"));
        assert_eq!(
            answer(&all(Some("0123456789abcdef")), Some(1), &said(None, Some("alias_reset"))).str("code").as_deref(),
            Some("changed")
        );
        assert_eq!(answer(&all(None), Some(1), &said(None, Some("reset_credit"))).str("code").as_deref(), Some("host_consent"));
        assert_eq!(answer(&reset(false), Some(1), &said(None, Some("alias_reset"))).str("code").as_deref(), Some("host_consent"));
        let mut odd = said(None, Some("alias_reset"));
        if let Some(c) = odd.consent.as_mut() {
            c.scope = "a,b".into();
        }
        assert_eq!(answer(&all(None), Some(1), &odd).str("code").as_deref(), Some("host_consent"));
        // 做完了：cca 说的那句，有这次没改成的接在后面（邮箱只留 @ 前面那一截）
        let mut ok = said(Some(("alias_invalid", "有 1 个账号这次没改：ChatGPT 账号 客厅-1（dave@example.com）")), None);
        ok.done = Some("2 个账号的别名改回了 Team 给的".into());
        let d = answer(&all(Some("0123456789abcdef")), Some(0), &ok);
        assert_eq!(d.get("ok").and_then(|v| v.as_bool()), Some(true));
        assert_eq!(
            d.str("text").as_deref(),
            Some("2 个账号的别名改回了 Team 给的；有 1 个账号这次没改：ChatGPT 账号 客厅-1（dave）")
        );
        assert!(answer(&Op::Cost, Some(0), &ok).get("text").is_none(), "别的只说做了");
        let mut line = said(None, None);
        line.done = Some("已打开；不过折合金额关着".into());
        assert_eq!(answer(&Op::CostLine(true), Some(0), &line).str("text").as_deref(), Some("已打开；不过折合金额关着"));
        assert!(answer(&Op::CostLine(false), Some(0), &said(None, None)).get("text").is_none());
        // 普通屏幕、局域网直连：cca 说的那句（只管之后新开的会话）照样给手机
        let mut screen = said(None, None);
        screen.done = Some("之后在终端里启动的会话也用普通屏幕".into());
        assert_eq!(answer(&Op::Inline(true), Some(0), &screen).str("text").as_deref(), Some("之后在终端里启动的会话也用普通屏幕"));
        assert_eq!(answer(&Op::Lan(false), Some(0), &screen).str("text").as_deref(), Some("之后在终端里启动的会话也用普通屏幕"));
        let mut review = said(None, None);
        review.done = Some("已改成按 gpt-6-sol 的价格折算；正在后台从头重新统计一遍，统计完金额照新的算".into());
        assert_eq!(
            answer(&Op::CostReview("gpt-6-sol"), Some(0), &review).str("text").as_deref(),
            Some("已改成按 gpt-6-sol 的价格折算；正在后台从头重新统计一遍，统计完金额照新的算")
        );
        // Team 不再分配的账号：做完照 cca 说的那句（邮箱只留 @ 前面那一截）；已经不用定了（cca 的 team_no_account）手机照 no_account 刷新，别的照原样
        let dropped = |how| Op::TeamDropped { account: "0".repeat(16), how };
        let mut deleted = said(None, None);
        deleted.done = Some("已删除 Claude 账号 alice@example.com".into());
        assert_eq!(
            answer(&dropped(Dropped::Delete { granted: true }), Some(0), &deleted).str("text").as_deref(),
            Some("已删除 Claude 账号 alice")
        );
        let mut parked = said(None, None);
        parked.done = Some("已将 1 个账号移出账号列表（登录信息仍保留，Team 重新分配时无需再次登录）".into());
        assert_eq!(
            answer(&dropped(Dropped::Park), Some(0), &parked).str("text").as_deref(),
            Some("已将 1 个账号移出账号列表（登录信息仍保留，Team 重新分配时无需再次登录）")
        );
        let gone = said(
            Some(("team_no_account", "claude:alice@example.com 不在需要处理的账号里（运行 cca team dropped 查看有哪些）")),
            None,
        );
        let d = answer(&dropped(Dropped::Keep), Some(1), &gone);
        assert_eq!(
            (d.str("code").as_deref(), d.str("text").as_deref()),
            (Some("no_account"), Some("claude:alice 不在需要处理的账号里（运行 cca team dropped 查看有哪些）"))
        );
        assert_eq!(answer(&ren, Some(1), &gone).str("code").as_deref(), Some("team_no_account"), "别的照原样");
        let d = answer(&dropped(Dropped::Park), Some(1), &said(Some(("team_usage", "用法")), None));
        assert_eq!(d.str("code").as_deref(), Some("team_usage"));
    }

    #[test]
    fn events_and_texts() {
        let dir = std::env::temp_dir().join(format!("cca-ops-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let f = dir.join("e").to_string_lossy().into_owned();
        std::fs::write(
            &f,
            "{\"v\":1,\"ev\":\"step\",\"code\":\"x\"}\n不是 JSON\n{\"v\":1,\"ev\":\"fail\",\"code\":\"a\",\"message\":\"m1\"}\n{\"v\":1,\"ev\":\"fail\",\"code\":\"b\",\"message\":\"m2\"}\n",
        )
        .unwrap();
        let s = read_events(&f);
        assert_eq!(s.fail, Some(("b".into(), "m2".into())), "最后一条");
        assert!(s.consent.is_none() && s.done.is_none());
        std::fs::write(
            &f,
            "{\"v\":1,\"ev\":\"consent\",\"item\":\"alias_reset\",\"scope\":\"0123456789abcdef\",\"title\":\"t\",\"question\":\"q\",\"detail\":\"d\"}\n{\"v\":1,\"ev\":\"result\",\"code\":\"alias_reset\",\"message\":\"做完了\"}\n",
        )
        .unwrap();
        let s = read_events(&f);
        let c = s.consent.expect("consent");
        assert_eq!((c.item.as_str(), c.scope.as_str(), c.question.as_str()), ("alias_reset", "0123456789abcdef", "q"));
        assert_eq!(s.done.as_deref(), Some("做完了"));
        assert!(read_events("/nonexistent/x").fail.is_none());
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(tidy("a.b+c@mail.example.com 和 x@example.org\u{7}", 100), "a.b+c 和 x");
        assert_eq!(
            tidy(
                "连不上127.0.0.1:7901（https://relay.example.com/x?a=1），hub.example.com:18445、[::1]:7902、端口 7903；14:30 恢复",
                200
            ),
            "连不上…（…），…、…、端口 …；14:30 恢复"
        );
        assert_eq!(tidy("工作(alice@example.com) 的别名是 Team 定的", 200), "工作(alice) 的别名是 Team 定的");
        assert!(tidy(&"长".repeat(300), 10).chars().count() <= 10);
        assert!(code_ok("alias_locked") && !code_ok("") && !code_ok("A") && !code_ok(&"a".repeat(33)));
        for c in [
            "denied",
            "rate",
            "running",
            "no_account",
            "changed",
            "unsupported",
            "alias_no_team",
            "relay_gone",
            "host_consent",
            "spawn",
            "no_session",
            "no_share",
            "no_launch",
            "no_task",
            "no_run",
            "no_template",
        ] {
            assert!(!fail_text(c).is_empty() && fail_text(c) != fail_text("bad"), "{c}");
        }
    }
}
