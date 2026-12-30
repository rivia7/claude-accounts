//! 这台机器上的会话目录（`~/.cca/remote/`，700）：每个在宿主里运行的会话一个 socket（`<编号前 12 位>.sock`，600）和一份
//! 说明（`.json`，600：哪个账号、哪个文件夹、什么时候开始；不含密钥，终端内容不落盘）。接入方和宿主在 socket 上说的话是
//! 下面的帧：`类型(1) 长度(4，大端) 内容`。

use super::pty::Size;
use crate::core::base::CCA_HOME;
use crate::dict;
use crate::py::fs;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::time::monotonic;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::{UnixListener, UnixStream};
use std::time::Duration;

/// 帧的类型。接入方 → 宿主
pub const HELLO: u8 = 0x01;
pub const INPUT: u8 = 0x02;
pub const RESIZE: u8 = 0x03;
pub const DETACH: u8 = 0x04;
pub const STATUS_REQ: u8 = 0x06;
/// 结束这个会话（`cca remote end`、手机上的「结束会话」）：这台机器上的 socket 上说得了；别的机器上的接入方要能操作、先说过 HELLO，
/// 转接那头才替它转（link.rs 的 `bridge`；旧版只替无头的会话、也就是远程启动的转）。只看的说了不算
pub const END: u8 = 0x07;
/// 推一条通知给接着的各处（`cca remote notify`：会话里的钩子说的）。也只有这台机器上的 socket 上说得了，转接那头不转这一种
pub const NOTIFY_REQ: u8 = 0x08;
/// 用一个模板起一个会话（JSON，launch.rs 的 `Ask`）：只在手机和启动器之间的通道上说（转接会话的那头不转这一种）
pub const LAUNCH: u8 = 0x09;
/// 要这台机器做一样事（远程管理：JSON，ops.rs 的 `Op`）：也只在手机和启动器之间的通道上说
pub const MANAGE: u8 = 0x0a;
/// 这个会话在做什么（内容简介：会话的标题，UTF-8 的字；空的是没有了）：会话里的程序说的（Codex 的 notify、Antigravity 的状态栏命令：
/// manage.rs 的 `topic_host`；Claude Code 的宿主自己从终端标题里看）。也只有这台机器上的 socket 上说得了，转接那头不转这一种
pub const TOPIC_REQ: u8 = 0x0b;
/// 给会话起个别名（UTF-8 的字；空的是去掉，`alias_text` 清理）：这台机器上的 socket 上（`cca remote rename`、界面 App）不用先说 HELLO；
/// 别的机器上的接入方，转接那头只替能操作的配对转（也不用先 HELLO：手机改个名字不用接进会话）。只看的说了不算。宿主回 `RENAMED`
pub const RENAME: u8 = 0x0c;
/// 粘贴一张图片：`总长(4) 偏移(4) 数据`（大端）。一张图分几帧发（每帧的数据最多 `IMAGE_CHUNK`），偏移 0 的是新的一张，接着的偏移要
/// 正好是收到的长度；总长最多 `IMAGE_MAX`。收齐了宿主照开头的几个字节认格式（`image_kind`），存成文件，把路径打进会话（程序开着括号粘贴
/// 时带上两头的标记：Claude Code、Codex 把贴进来的图片路径当成贴了一张图），回 `PASTED`。说过 HELLO、能操作的才收；转接那头只替能操作的转
pub const IMAGE: u8 = 0x0d;
/// 往会话里打一句话（多账号协作的领队派活：swarm/mcp.rs 的 `swarm_send`；UTF-8 的字）：只在这台机器上的 socket 上说得了（转接那头不转
/// 这一种），不用先说 HELLO（不算接入、不改窗口大小）。只有协作的队员的宿主收（`Meta.swarm`），会话里的程序闲着（`Turn` 不是 working、
/// ask、ended）时才打进去：开着括号粘贴（2004）时整句包成一次粘贴，过一会儿再按回车（host.rs 的 `SAY_CR_GAP`）。回 `SAID`
pub const SAY: u8 = 0x0e;
/// 要会话最近的输出（多账号协作的领队看队员的屏幕：`swarm_peek`）：同 SAY，只在这台机器上、不用先说 HELLO、只有协作里的会话收。
/// 宿主回一帧 `OUTPUT`（和接入时的回放一样：终端的模式、最近的输出）
pub const PEEK: u8 = 0x0f;
/// 定并行评审等着的意见交不交给会话里的模型（远程会话里的按钮：Mac App、手机；`cca remote review`）：JSON `{"send": 交不交, "ids": [意见的编号…]}`
/// （`ReviewSet`；编号是 `REVIEW` 里给的，没有、空的是现在等着的全部）。这台机器上的 socket 上不用先说 HELLO；别的机器上的接入方，转接那头
/// 只替能操作的配对转（也不用先 HELLO，像 RENAME）。只看的说了不算。宿主交给这个会话的评审的接收进程（review/serve.rs 的 `button`），回 `REVIEWED`
pub const REVIEW_SET: u8 = 0x10;
/// 宿主 → 接入方
pub const WELCOME: u8 = 0x11;
pub const OUTPUT: u8 = 0x12;
pub const EXIT: u8 = 0x13;
pub const STATUS: u8 = 0x15;
/// 一条通知（`Note` 的 JSON，宿主清理过、限过长度）：转接那头转给别的机器上的接入方，那边弹出来
pub const NOTIFY: u8 = 0x16;
/// 会话现在的大小（`size_bytes`）：只给说过 `FLAG_ZOOM` 的，接入时说一次（在回放前面），变了再说。转接那头照转
pub const SIZE: u8 = 0x17;
/// 启动器 → 手机：起了没有（JSON：新会话的编号，或者原因的代码和说明），说完就断开
pub const LAUNCHED: u8 = 0x18;
/// 启动器 → 手机：做了没有（JSON：ops.rs 的 `answer`），说完就断开
pub const MANAGED: u8 = 0x19;
/// 宿主 → 说 NOTIFY_REQ 的那一处（这台机器上会话里的钩子）：这一条宿主照会话的状态咽下了（Codex 一轮做完了、停在等你决定上：
/// 到点它推压着的那一条），你也别弹。没有内容；旧版的宿主什么都不回（当它推了）。转接那头不转 NOTIFY_REQ：别的机器上收不到它
pub const NOTIFIED: u8 = 0x1a;
/// 会话的内容简介（`topic_text` 清理过的字；空的是没有）。宿主 → 转接进程（写进它的标准输入）：变了时说，转接那头照它重新封一遍会话的
/// 说明。宿主 → 接入方（后加的）：说过 HELLO 以后说一次（在回放前面），变了再说；转接那头照转（手机上终端上面那一行照它写，三种工具
/// 一样；旧版的宿主不说，接入方照会话的说明里的 `topic`）
pub const TOPIC: u8 = 0x1b;
/// 宿主 → 粘贴图片的那一处：贴进去了没有（1 个字节：`PASTE_OK`…`PASTE_SAVE`）。转接那头照转；旧版的宿主什么都不回
pub const PASTED: u8 = 0x1c;
/// 宿主 → 改别名的那一处：现在的别名（`alias_text` 清理过的；空的是没有）。转接那头照转；旧版的宿主什么都不回
pub const RENAMED: u8 = 0x1d;
/// 宿主 → 转接进程（写进它的标准输入）：会话的别名变了（`alias_text` 清理过的字；空的是没有了）。和 `TOPIC` 一样，转接那头照它重新封一遍
/// 会话的说明。不给接入方
pub const ALIAS: u8 = 0x1e;
/// 宿主 → 说过 `FLAG_SIZED` 的接入方：回放的一段，`列(2) 行(2) 输出`（大端，同 `size_bytes`）：这一段是会话照这个大小时写的。接入时
/// 代替回放的那一个 `OUTPUT`，按先后一段接一段（模式在头一段的最前面），最后一段总是会话现在的大小（之后的输出照它）。转接那头照转
pub const PAST: u8 = 0x1f;
/// 宿主 → 说 SAY 的那一处：打进去了没有（1 个字节：`SAY_OK`…`SAY_BIG`）。只在这台机器上
pub const SAID: u8 = 0x20;
/// 宿主 → 转接进程（写进它的标准输入）：协作的队员这一轮变了（JSON：`Turn::to_json`）。和 `ALIAS` 一样，转接那头照它重新封一遍会话的说明
/// （说明里的 `turn`：别的机器、手机上看得到队员做完了、在等你、额度用完）。不给接入方
pub const TURN: u8 = 0x21;
/// 并行评审有等着定交不交的意见（JSON：`Review::to_json`；空的是没有了）。宿主 → 说过 HELLO 的接入方：接上时有就说一次（在回放前面），
/// 变了再说，转接那头照转（只看的也转：它看得到终端，按钮只给能操作的）；宿主 → 转接进程（写进它的标准输入）：照它重新封一遍会话的说明
/// （说明里的 `review` 只给能操作的配对）。只有 Codex、Antigravity 的会话有（Claude Code 的在终端里问，review/plugin 的 `decide`）
pub const REVIEW: u8 = 0x22;
/// 宿主 → 说 REVIEW_SET 的那一处：定下了没有（1 个字节：`REVIEW_OK`…`REVIEW_OFF`）。转接那头照转
pub const REVIEWED: u8 = 0x23;
/// 转接进程 → 宿主：经它接进来的这一处是谁（配对的、会话共享的编号，32 个十六进制字符）。接上时说一次，宿主记着，列表里照它说得出共享给的那一个
/// 正不正在看（`Status.who`）。只在这台机器上的 socket 上说：对面发来的这一种转接那头不转
pub const WHO: u8 = 0x24;
/// `REVIEWED` 的那一个字节：定下了；说的那几条已经不在等了（别处定过了、换了一轮）；这个会话没开评审、接收进程没有回应
pub const REVIEW_OK: u8 = 0;
pub const REVIEW_STALE: u8 = 1;
pub const REVIEW_OFF: u8 = 2;
/// `Review` 里最多放几条意见、每条最多几个字（会话的说明里也放它：封给每个配对一份，不能大）
pub const REVIEW_ITEMS: usize = 4;
pub const REVIEW_TEXT_MAX: usize = 100;
/// 内容简介最多这么多个字（会话的说明里、列表里都是）
pub const TOPIC_MAX: usize = 80;
/// 会话的别名最多这么多个字
pub const ALIAS_MAX: usize = 40;
/// 粘贴的一张图片最多这么大（字节）
pub const IMAGE_MAX: usize = 10 << 20;
/// 发图片时一帧最多带这么多（字节）：一帧太大的话，这一阵按键、窗口大小都排在它后面
pub const IMAGE_CHUNK: usize = 256 << 10;
/// `PASTED` 的那一个字节：贴进去了；太大；不是认得的图片（PNG、JPEG、GIF、WebP）；会话里的程序不收图片；这台机器上存不下（或者
/// 没收齐就换了一张、偏移对不上）
pub const PASTE_OK: u8 = 0;
pub const PASTE_BIG: u8 = 1;
pub const PASTE_KIND: u8 = 2;
pub const PASTE_TOOL: u8 = 3;
pub const PASTE_SAVE: u8 = 4;
/// `SAID` 的那一个字节：打进去了；在干活；在等用户确认；程序已经退出了；不是协作的队员；空的、太长（`SAY_MAX`）；以 `/`、`!` 开头
/// （会话里的命令、直接跑的 shell 命令：领队不能经队员绕过用户的确认）
pub const SAY_OK: u8 = 0;
pub const SAY_BUSY: u8 = 1;
pub const SAY_ASK: u8 = 2;
pub const SAY_ENDED: u8 = 3;
pub const SAY_NOT: u8 = 4;
pub const SAY_BIG: u8 = 5;
pub const SAY_CMD: u8 = 6;
/// SAY 的一句话最长多少（字节）
pub const SAY_MAX: usize = 64 << 10;

/// 这一版的帧格式
pub const PROTO: u8 = 1;
/// HELLO 的标志：只看、不操作
pub const FLAG_READ_ONLY: u8 = 1;
/// HELLO 的标志：不算进窗口大小。别的机器上只让看的接入方带着它（转接那头加的）：它的窗口多小都不该让会话跟着变，
/// 比会话小的话它那边画不全，是它的事
pub const FLAG_PASSIVE: u8 = 2;
/// HELLO 的标志：画得了和自己的窗口不一样大的会话（缩小了画、拖着看：iOS 上的 cca App）。它的窗口只在它是最后打字的那一处时
/// 算进会话的大小（宿主的 `lead`）：一接上就算它打了字（只看的除外），电脑上又打了字就照电脑排，手机上只是看着、滚着看不抢回来。
/// 会话的大小宿主告诉它（`SIZE`）。旧的宿主不认这一位，照旧算进去；3.7.4～3.7.6 开的会话接上时不照它排，等它打了字
pub const FLAG_ZOOM: u8 = 4;
/// HELLO 的标志：回放要按写的时候的大小一段一段给（`PAST`）。会话的大小变过的话（电脑上打字照电脑的窗口排、手机上打字照手机排），
/// 最近的输出是照不同的大小写的：接入方照每一段的大小排好再画，终端的回滚里留着的历史和写的时候一样折行，最后改回会话现在的大小时
/// 终端自己重新折行（iOS 上的 App）。不带它的照旧收一整段 `OUTPUT`；旧的宿主不认这一位，也照旧
pub const FLAG_SIZED: u8 = 8;
/// HELLO 的标志：只要画面（和回放给的一样：字、排版和颜色的序列、链接，vt.rs 的 `Class::replayed`）。会话里的程序写给终端的别的——标题
/// （Claude Code 把会话的标题写在那里）、通知、改终端的颜色——都不给。转接那头替打开了共享链接的（Team 外面的）加上它
pub const FLAG_SCREEN: u8 = 16;
/// RESIZE 的第 5 个字节（可以没有：没有就是 0）里的一位：照这一处排——全屏显示时（Mac App 的全屏、iPhone / iPad 的全屏、
/// `cca remote attach` 里先按 Ctrl-\ 再按 f），会话照这个窗口的大小排，不管别处画不画得下（宿主的 `fit`）。只在它是最后打字的
/// 那一处时算：一说要就算它打了字，别处打了字照旧取各处都画得下的，这边再打字又照它排；说不要了照旧。只看的、不算进窗口大小的说了不算。
/// 旧的宿主只看前 4 个字节（照旧取都画得下的），旧的转接那头原样转
pub const FILL: u8 = 1;
/// 结束会话（`END`）：里面的程序收到 SIGHUP 以后这么久（秒）还没退出就强行结束
pub const END_GRACE: f64 = 5.0;
/// 一帧最多这么大（多了就是对面乱了，断开）
pub const MAX_FRAME: usize = 1 << 20;

pub fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(5 + payload.len());
    out.push(kind);
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    out.extend_from_slice(payload);
    out
}

/// 一条通知：标题、副标题、正文，和宿主给它的编号。字都是别人写的（会话里的程序、别的机器）：`parse` 去掉控制字符和看不见的
/// 排版字符、限长度
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub title: String,
    pub subtitle: String,
    pub body: String,
    /// 宿主推出去时给的编号（`ID_LEN` 个小写的十六进制字符）：手机经推送、经接着的会话各收到一份同一条时认得出来。
    /// 会话里推来的（`NOTIFY_REQ`）没有，有也换掉；旧版的宿主推来的没有（空的）
    pub id: String,
    /// 会话里的钩子知道的这一轮怎么样了：只经 `NOTIFY_REQ` 告诉宿主（`req_json`），协作的队员的宿主照它记这一轮（host.rs 的 `note_kind`）。
    /// `to_json`（通知帧、推送）不写它，`parse` 不读它
    pub turn: Option<Turned>,
}

/// 一轮怎么样了（`Note.turn`）：kind 是 done、ask、failed；reference 是这个会话在它自己的记录里的编号（Claude Code 的 session_id、
/// Codex 的 thread-id、agy 的 conversation_id；不知道是空的）
#[derive(Clone, Debug, PartialEq)]
pub struct Turned {
    pub kind: &'static str,
    pub reference: String,
}

impl Turned {
    pub fn new(kind: &'static str, reference: impl Into<String>) -> Turned {
        Turned { kind, reference: reference.into() }
    }
}

impl Note {
    pub const TITLE_MAX: usize = 64;
    pub const BODY_MAX: usize = 240;
    pub const ID_LEN: usize = 16;

    pub fn new(title: impl Into<String>, subtitle: impl Into<String>, body: impl Into<String>) -> Note {
        Note { title: title.into(), subtitle: subtitle.into(), body: body.into(), id: String::new(), turn: None }
    }

    /// 带上这一轮怎么样了（`turn`）
    pub fn with_turn(mut self, t: Turned) -> Note {
        self.turn = Some(t);
        self
    }

    fn dict(&self) -> Dict {
        let d = dict! { "title" => self.title.as_str(), "subtitle" => self.subtitle.as_str(), "body" => self.body.as_str() };
        if !self.id.is_empty() {
            d.set("id", self.id.as_str());
        }
        d
    }

    pub fn to_json(&self) -> Vec<u8> {
        json::dumps(&V::Dict(self.dict()), json::LINE).into_bytes()
    }

    /// 会话里推给宿主的那一帧（`NOTIFY_REQ`）：`to_json` 再加上 `kind`、`ref`（有 `turn` 才有；旧版的宿主不认得，不理它们）
    pub fn req_json(&self) -> Vec<u8> {
        let d = self.dict();
        if let Some(t) = &self.turn {
            d.set("kind", t.kind);
            if !t.reference.is_empty() {
                d.set("ref", t.reference.as_str());
            }
        }
        json::dumps(&V::Dict(d), json::LINE).into_bytes()
    }

    /// 帧里的 JSON → 通知；不是 JSON、什么字都没有的不算。编号不是那个样子的不要（当没有）
    pub fn parse(p: &[u8]) -> Option<Note> {
        let d = json::loads(std::str::from_utf8(p).ok()?).ok()?.as_dict()?;
        let get = |k: &str, max: usize| super::far::clean(&d.str(k).unwrap_or_default(), max).trim().to_string();
        let n = Note {
            title: get("title", Note::TITLE_MAX),
            subtitle: get("subtitle", Note::TITLE_MAX),
            body: get("body", Note::BODY_MAX),
            id: d.str("id").filter(|i| Note::id_ok(i)).map(|i| i.to_string()).unwrap_or_default(),
            turn: None,
        };
        (!n.title.is_empty() || !n.body.is_empty()).then_some(n)
    }

    /// 编号的样子：`ID_LEN` 个小写的十六进制字符
    pub fn id_ok(id: &str) -> bool {
        id.len() == Note::ID_LEN && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    /// 说的一样（编号不比）
    pub fn same_text(&self, o: &Note) -> bool {
        (&self.title, &self.subtitle, &self.body) == (&o.title, &o.subtitle, &o.body)
    }
}

/// 内容简介（会话的标题：会话里的程序、别的机器说的）清理成一行：换行、制表这些空白换成一个空格，去掉控制字符和看不见的排版字符
/// （`far::clean`），前后的空白去掉，最多 `TOPIC_MAX` 个字
pub fn topic_text(s: &str) -> String {
    one_line(s, TOPIC_MAX)
}

/// 会话的别名（用户起的：这台机器上、别的机器上说的）清理成一行：和内容简介一样的规矩（`topic_text`），最多 `ALIAS_MAX` 个字
pub fn alias_text(s: &str) -> String {
    one_line(s, ALIAS_MAX)
}

/// 并行评审等着定交不交的意见（`REVIEW` 帧、宿主的状态、会话的说明里的 `review`）：交给谁（会话里的模型：ChatGPT、Gemini）、一共几条、
/// 前几条（编号、头一行：`REVIEW_ITEMS` 条，每条 `REVIEW_TEXT_MAX` 个字）。JSON `{"to": "ChatGPT", "n": 2, "items": [{"id": 3, "text": "…"}]}`
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Review {
    pub to: String,
    pub n: i64,
    pub items: Vec<(i64, String)>,
    /// 谁在评（`ChatGPT`、`Gemini`、`Claude`，一行、最多 16 个字）：这个会话开着并行评审就有（接入方照它给「评审从头开始」），
    /// 没有等着定的意见时 `n` 是 0。空的：没开评审的说明里没有这一项
    pub by: String,
}

impl Review {
    pub fn to_dict(&self) -> Dict {
        let items = crate::py::obj::List::new();
        for (id, text) in self.items.iter().take(REVIEW_ITEMS) {
            items.push(dict! { "id" => *id, "text" => one_line(text, REVIEW_TEXT_MAX) });
        }
        let d = dict! { "to" => one_line(&self.to, 16), "n" => self.n.max(self.items.len() as i64), "items" => items };
        if !self.by.is_empty() {
            d.set("by", one_line(&self.by, 16));
        }
        d
    }

    /// 有等着定交不交的意见（`n` 是 0 的只是说这个会话开着评审）
    pub fn pending(&self) -> bool {
        self.n > 0
    }

    pub fn to_json(&self) -> Vec<u8> {
        json::dumps(&V::Dict(self.to_dict()), json::LINE).into_bytes()
    }

    /// 认不出的是 None；一条都没有的、又没说谁在评的也是 None（没有等着的、没开评审）
    pub fn from_dict(d: &Dict) -> Option<Review> {
        let to = one_line(&d.str("to")?, 16);
        let by = d.str("by").map(|s| one_line(&s, 16)).unwrap_or_default();
        let mut items = Vec::new();
        for it in d.list("items").map(|l| l.items()).unwrap_or_default().iter().take(REVIEW_ITEMS) {
            let Some(it) = it.as_dict() else { continue };
            let (Some(id), Some(text)) = (it.get("id").and_then(|v| v.as_int()).filter(|i| *i >= 0), it.str("text")) else {
                continue;
            };
            items.push((id, one_line(&text, REVIEW_TEXT_MAX)));
        }
        let n = d.get("n").and_then(|v| v.as_int()).unwrap_or(0).clamp(0, 999).max(items.len() as i64);
        ((n > 0 || !by.is_empty()) && !to.is_empty()).then_some(Review { to, n, items, by })
    }

    pub fn from_json(b: &[u8]) -> Option<Review> {
        Review::from_dict(&json::loads(std::str::from_utf8(b).ok()?).ok()?.as_dict()?)
    }
}

/// REVIEW_SET 的内容：交不交，定的是哪几条（空的是现在等着的全部）
#[derive(Clone, Debug, PartialEq)]
pub struct ReviewSet {
    pub send: bool,
    pub ids: Vec<i64>,
    /// 评审从头开始（`{"anew": true}`，不带 `send`：不认它的宿主读不出来，回 `REVIEW_OFF`，不会当成「不交」）：它的那个对话不接着了，
    /// 下一轮起一个新的。这时 `send`、`ids` 不算数
    pub anew: bool,
}

impl ReviewSet {
    pub fn to_json(&self) -> Vec<u8> {
        if self.anew {
            return json::dumps(&V::Dict(dict! { "anew" => true }), json::LINE).into_bytes();
        }
        let ids = crate::py::obj::List::new();
        for i in &self.ids {
            ids.push(*i);
        }
        json::dumps(&V::Dict(dict! { "send" => self.send, "ids" => ids }), json::LINE).into_bytes()
    }

    pub fn from_json(b: &[u8]) -> Option<ReviewSet> {
        let d = json::loads(std::str::from_utf8(b).ok()?).ok()?.as_dict()?;
        if d.get("anew").and_then(|v| v.as_bool()) == Some(true) {
            return Some(ReviewSet { send: false, ids: Vec::new(), anew: true });
        }
        let send = d.get("send")?.as_bool()?;
        let ids = d.list("ids").map(|l| l.items()).unwrap_or_default();
        let ids: Vec<i64> = ids.iter().filter_map(|v| v.as_int()).filter(|i| *i >= 0).take(64).collect();
        Some(ReviewSet { send, ids, anew: false })
    }
}

fn one_line(s: &str, max: usize) -> String {
    let one: String = s.split_whitespace().collect::<Vec<_>>().join(" ");
    super::far::clean(&one, max).trim().to_string()
}

/// 图片的格式（照开头的几个字节认，文件名的后缀用它）：PNG、JPEG、GIF、WebP，别的不认
pub fn image_kind(data: &[u8]) -> Option<&'static str> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if data.starts_with(b"\xff\xd8\xff") {
        Some("jpg")
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        Some("gif")
    } else if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        Some("webp")
    } else {
        None
    }
}

/// 一张图片拆成几帧 `IMAGE`（每帧最多 `IMAGE_CHUNK`）。空的、比 `IMAGE_MAX` 大的是 None
pub fn image_frames(data: &[u8]) -> Option<Vec<Vec<u8>>> {
    if data.is_empty() || data.len() > IMAGE_MAX {
        return None;
    }
    let total = (data.len() as u32).to_be_bytes();
    let frames = data
        .chunks(IMAGE_CHUNK)
        .enumerate()
        .map(|(i, part)| {
            let mut p = Vec::with_capacity(8 + part.len());
            p.extend_from_slice(&total);
            p.extend_from_slice(&((i * IMAGE_CHUNK) as u32).to_be_bytes());
            p.extend_from_slice(part);
            frame(IMAGE, &p)
        })
        .collect();
    Some(frames)
}

/// 收图片的一头（宿主）：一帧帧攒起来，收齐了交出整张。规矩见 `IMAGE`
#[derive(Default)]
pub struct ImageIn {
    total: usize,
    data: Vec<u8>,
}

impl ImageIn {
    /// 收一帧 `IMAGE` 的内容。Ok(None)：还没齐；Ok(Some(图))：齐了；Err(PASTED 的那个字节)：这一张不要了
    pub fn feed(&mut self, payload: &[u8]) -> Result<Option<Vec<u8>>, u8> {
        let num = |at: usize| payload.get(at..at + 4).map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize);
        let (Some(total), Some(offset)) = (num(0), num(4)) else {
            *self = ImageIn::default();
            return Err(PASTE_SAVE);
        };
        let part = &payload[8..];
        if offset == 0 {
            *self = ImageIn::default();
            if total == 0 || total > IMAGE_MAX {
                return Err(if total == 0 { PASTE_KIND } else { PASTE_BIG });
            }
            self.total = total;
        } else if total != self.total || offset != self.data.len() {
            *self = ImageIn::default();
            return Err(PASTE_SAVE);
        }
        if self.data.len() + part.len() > self.total {
            *self = ImageIn::default();
            return Err(PASTE_SAVE);
        }
        self.data.extend_from_slice(part);
        if self.data.len() < self.total {
            return Ok(None);
        }
        let whole = std::mem::take(&mut self.data);
        *self = ImageIn::default();
        Ok(Some(whole))
    }
}

/// 通知的限流：攒得下 `cap` 条、每 `gap` 秒回一条。会话里的程序、别的机器一个劲地发，也只弹这么多
pub struct NoteBudget {
    left: f64,
    at: f64,
    cap: f64,
    gap: f64,
}

impl NoteBudget {
    pub fn new(cap: f64, gap: f64) -> NoteBudget {
        NoteBudget { left: cap, at: monotonic(), cap, gap }
    }

    pub fn take(&mut self) -> bool {
        let now = monotonic();
        self.left = (self.left + (now - self.at) / self.gap).min(self.cap);
        self.at = now;
        if self.left >= 1.0 {
            self.left -= 1.0;
            true
        } else {
            false
        }
    }
}

pub fn hello(size: Size, read_only: bool) -> Vec<u8> {
    let mut p = vec![PROTO, if read_only { FLAG_READ_ONLY } else { 0 }];
    p.extend_from_slice(&size_bytes(size));
    frame(HELLO, &p)
}

/// 窗口大小变了（fill：照这一处排，`FILL`；不要的不带第 5 个字节，和旧版一样）
pub fn resize(size: Size, fill: bool) -> Vec<u8> {
    let mut p = size_bytes(size).to_vec();
    if fill {
        p.push(FILL);
    }
    frame(RESIZE, &p)
}

/// RESIZE 里说没说照这一处排（`FILL`）
pub fn fill_at(payload: &[u8]) -> bool {
    payload.get(4).is_some_and(|f| f & FILL != 0)
}

/// 帧里的大小：列数、行数，各两个字节（大端）。HELLO（从第 2 个字节起）、RESIZE、SIZE 里都是这样
pub fn size_bytes(size: Size) -> [u8; 4] {
    let (c, r) = (size.cols.to_be_bytes(), size.rows.to_be_bytes());
    [c[0], c[1], r[0], r[1]]
}

/// HELLO、RESIZE 里的大小（从第 at 个字节起的 4 个字节）
pub fn size_at(payload: &[u8], at: usize) -> Option<Size> {
    let b = payload.get(at..at + 4)?;
    let s = Size { cols: u16::from_be_bytes([b[0], b[1]]), rows: u16::from_be_bytes([b[2], b[3]]) };
    s.valid().then_some(s)
}

/// 把收到的字节拼成帧
#[derive(Default)]
pub struct Decoder {
    buf: Vec<u8>,
    /// buf 里这之前的已经交出去了。不每交一帧就挪一次：一大块里全是几个字节的小帧时，那样是平方级的
    at: usize,
}

impl Decoder {
    pub fn push(&mut self, data: &[u8]) {
        if self.at > 0 {
            self.buf.drain(..self.at);
            self.at = 0;
        }
        self.buf.extend_from_slice(data);
    }

    /// 下一帧；还不够是 Ok(None)；长度不对是 Err（断开）
    pub fn next(&mut self) -> Result<Option<(u8, Vec<u8>)>, ()> {
        let rest = &self.buf[self.at..];
        if rest.len() < 5 {
            return Ok(None);
        }
        let len = u32::from_be_bytes([rest[1], rest[2], rest[3], rest[4]]) as usize;
        if len > MAX_FRAME {
            return Err(());
        }
        if rest.len() < 5 + len {
            return Ok(None);
        }
        let frame = (rest[0], rest[5..5 + len].to_vec());
        self.at += 5 + len;
        Ok(Some(frame))
    }
}

/// 把队列里待写的尽量写到一条不阻塞的连接上（写不动了就先停）；连接没了是 Err
pub fn write_queue(w: &mut impl Write, q: &mut VecDeque<u8>) -> io::Result<()> {
    while !q.is_empty() {
        match w.write(q.as_slices().0) {
            Ok(0) => return Err(io::ErrorKind::WriteZero.into()),
            Ok(n) => {
                q.drain(..n);
            }
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
            Err(e) => return Err(e),
        }
    }
    Ok(())
}

pub fn dir() -> String {
    path::join(&CCA_HOME, "remote")
}

/// 建好会话目录：700、是自己的、不是链接（别人的、是链接的不用：里面的 socket 能往会话里敲键盘）
pub fn ensure_dir() -> io::Result<String> {
    let d = dir();
    fs::makedirs_mode(&d, 0o700)?;
    let m = std::fs::symlink_metadata(&d)?;
    // SAFETY: geteuid 没有参数、不会失败
    if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } {
        return Err(io::Error::other(format!("{d} 不是自己的目录")));
    }
    if m.mode() & 0o777 != 0o700 {
        fs::chmod(&d, 0o700)?;
    }
    Ok(d)
}

/// 会话目录下的一个目录（贴进会话的图片存在 `paste`，会话共享的在 `share`），建好：和它一样 700、是自己的、不是链接
pub(super) fn sub_dir(name: &str) -> io::Result<String> {
    let d = path::join(&ensure_dir()?, name);
    fs::makedirs_mode(&d, 0o700)?;
    let m = std::fs::symlink_metadata(&d)?;
    // SAFETY: geteuid 没有参数、不会失败
    if !m.is_dir() || m.uid() != unsafe { libc::geteuid() } {
        return Err(io::Error::other(format!("{d} 不是自己的目录")));
    }
    Ok(d)
}

/// 贴进来的图片留多久（秒）：宿主收场时删掉自己的，被强行结束的留下的过了这么久，下一次有人贴图片时删
const PASTE_KEEP: f64 = 7.0 * 86400.0;

/// 把贴进会话的一张图片存成文件（`<会话编号的前 12 位>-<序号>.<格式>`，600、新建的：同名的已经有了就换个序号），交出它的路径。
/// 顺手删掉放了太久的（`PASTE_KEEP`）
pub fn save_paste(sid: &str, n: u32, ext: &str, data: &[u8]) -> io::Result<String> {
    use std::os::unix::fs::OpenOptionsExt;
    let d = sub_dir("paste")?;
    if let Ok(names) = fs::listdir_sorted(&d) {
        let now = crate::py::time::time();
        for name in names {
            let p = path::join(&d, &name);
            if std::fs::symlink_metadata(&p).is_ok_and(|m| now - crate::py::shutil::st_mtime(&m) > PASTE_KEEP) {
                let _ = std::fs::remove_file(&p);
            }
        }
    }
    for k in 0..16 {
        let p = path::join(&d, &format!("{}-{}.{ext}", short(sid), n + k * 1000));
        let opened = std::fs::OpenOptions::new().write(true).create_new(true).mode(0o600).custom_flags(libc::O_NOFOLLOW).open(&p);
        match opened {
            Ok(mut f) => {
                if let Err(e) = f.write_all(data) {
                    let _ = std::fs::remove_file(&p);
                    return Err(e);
                }
                return Ok(p);
            }
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("文件名都被占了"))
}

/// 删掉一个会话贴进来的图片（它收场时）
pub fn drop_pastes(sid: &str) {
    let d = path::join(&dir(), "paste");
    let head = format!("{}-", short(sid));
    for name in fs::listdir_sorted(&d).unwrap_or_default() {
        if name.starts_with(&head) {
            let _ = std::fs::remove_file(path::join(&d, &name));
        }
    }
}

/// 文件名里用的那一截编号
pub fn short(sid: &str) -> &str {
    &sid[..sid.len().min(12)]
}

/// socket 地址最长 104 个字节（macOS；Linux 是 108）：`~/.cca` 很深时放不下，先进到目录里再用相对路径
const SUN_MAX: usize = 100;

/// 进到 dir 里做一件事再回来（当前目录是整个进程的：只在还没有别的线程、没起子进程的时候用）。
/// 先试一下回不回得来（当前目录读得了却进不去时 fchdir 会失败）：回不来就不去——客户端要在原来的目录里启动
fn in_dir<T>(dir: &str, f: impl FnOnce() -> io::Result<T>) -> io::Result<T> {
    let here = File::open(".")?;
    // SAFETY: here 开着，是一个目录
    let back = || if unsafe { libc::fchdir(here.as_raw_fd()) } == 0 { Ok(()) } else { Err(io::Error::last_os_error()) };
    back()?;
    std::env::set_current_dir(dir)?;
    let r = f();
    back()?;
    r
}

/// 开会话的 socket（600，不阻塞）。权限是建好以后改的，不动 umask（它是整个进程的：别的线程这时建的文件、目录也会
/// 跟着变）；建好到改好之间别的用户也碰不到它，会话目录本身只有自己进得去
pub fn listen(dir: &str, name: &str) -> io::Result<UnixListener> {
    let full = path::join(dir, name);
    let _ = std::fs::remove_file(&full);
    let l = if full.len() < SUN_MAX { UnixListener::bind(&full) } else { in_dir(dir, || UnixListener::bind(name)) }?;
    if let Err(e) = fs::chmod(&full, 0o600).and_then(|()| l.set_nonblocking(true)) {
        let _ = std::fs::remove_file(&full);
        return Err(e);
    }
    Ok(l)
}

pub fn connect(dir: &str, name: &str) -> io::Result<UnixStream> {
    let full = path::join(dir, name);
    if full.len() < SUN_MAX {
        UnixStream::connect(&full)
    } else {
        in_dir(dir, || UnixStream::connect(name))
    }
}

/// 接在宿主 socket 上的一条不阻塞的连接：`send` 排队、`flush` 写出去、`recv` 读现在有的（和中转那头的
/// `relay::Tunnel` 一个用法：接入端、宿主那头的转接两边都用）
pub struct Conn {
    stream: UnixStream,
    out: VecDeque<u8>,
}

impl Conn {
    pub fn new(stream: UnixStream) -> io::Result<Conn> {
        stream.set_nonblocking(true)?;
        Ok(Conn { stream, out: VecDeque::new() })
    }

    pub fn fd(&self) -> RawFd {
        self.stream.as_raw_fd()
    }

    /// 还没写出去的有多少
    pub fn pending(&self) -> usize {
        self.out.len()
    }

    pub fn send(&mut self, data: &[u8]) {
        self.out.extend(data.iter().copied());
    }

    pub fn flush(&mut self) -> io::Result<()> {
        write_queue(&mut self.stream, &mut self.out)
    }

    /// 读现在有的（可能是空的）；Ok(None) 是对面关了、之前读到的都交出去了。读到一半出了错：先把已经读到的交出去
    /// （对面说完“会话结束了”马上断开时，那一句不能丢），错误下一次再报
    pub fn recv(&mut self) -> io::Result<Option<Vec<u8>>> {
        let mut got = Vec::new();
        let mut buf = [0u8; 32 * 1024];
        loop {
            match self.stream.read(&mut buf) {
                Ok(0) if got.is_empty() => return Ok(None),
                Ok(0) => break,
                Ok(n) => got.extend_from_slice(&buf[..n]),
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => break,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) if !got.is_empty() => break,
                Err(e) => return Err(e),
            }
            if got.len() >= 1024 * 1024 {
                break; // 先交出去这些
            }
        }
        Ok(Some(got))
    }

    /// 收场：把还没写出去的写完（最多等 secs 秒）
    pub fn drain(&mut self, secs: f64) {
        let end = monotonic() + secs;
        while !self.out.is_empty() && monotonic() < end {
            let mut p = libc::pollfd { fd: self.fd(), events: libc::POLLOUT, revents: 0 };
            // SAFETY: p 是有效的一项
            unsafe { libc::poll(&mut p, 1, 100) };
            if self.flush().is_err() {
                break;
            }
        }
    }
}

/// 连上来的是不是同一个用户（目录和 socket 的权限已经只给自己，这里再核对一遍）
pub fn peer_is_me(s: &UnixStream) -> bool {
    // SAFETY: geteuid 没有参数、不会失败
    let me = unsafe { libc::geteuid() };
    #[cfg(target_os = "linux")]
    {
        // SAFETY: cred、len 是有效的，SO_PEERCRED 往里写
        unsafe {
            let mut cred: libc::ucred = std::mem::zeroed();
            let mut len = std::mem::size_of::<libc::ucred>() as libc::socklen_t;
            let rc = libc::getsockopt(s.as_raw_fd(), libc::SOL_SOCKET, libc::SO_PEERCRED, (&raw mut cred).cast(), &mut len);
            rc == 0 && cred.uid == me
        }
    }
    #[cfg(not(target_os = "linux"))]
    {
        let (mut uid, mut gid): (libc::uid_t, libc::gid_t) = (0, 0);
        // SAFETY: uid、gid 是有效的，getpeereid 往里写
        unsafe { libc::getpeereid(s.as_raw_fd(), &mut uid, &mut gid) == 0 && uid == me }
    }
}

/// 一个在宿主里运行的会话
#[derive(Clone, Debug, PartialEq)]
pub struct Meta {
    /// 32 个十六进制字符
    pub sid: String,
    /// 宿主的进程号
    pub pid: i64,
    pub tool: String,
    /// 账号表的键
    pub key: String,
    /// 账号的短名字（别名，没有就是邮箱）
    pub name: String,
    pub cwd: String,
    pub since: f64,
    /// 无头的（远程启动的：启动器起的，这台机器上没有它的终端）。旧版的转接进程照它放不放行别的机器说的 `END`（现在能操作的都放行）。
    /// 说明里只有是的才写这一项（3.7.11 及以前的宿主写的没有：当它不是）
    pub headless: bool,
    /// 多账号协作里的（docs/dev/swarm.md）：哪一次协作、领队还是队员。说明里只有是的才写这一项
    pub swarm: Option<SwarmTag>,
}

/// 会话在哪一次多账号协作里（宿主的 `--swarm 编号:lead`、`--swarm 编号:worker:名字`）
#[derive(Clone, Debug, PartialEq)]
pub struct SwarmTag {
    /// 协作的编号（`SwarmTag::id_ok`）
    pub id: String,
    /// 领队的会话是 false
    pub worker: bool,
    /// 队员的名字（`SwarmTag::name_ok`）；领队是空的
    pub name: String,
}

impl SwarmTag {
    /// 协作的编号：16 个小写的十六进制字符
    pub fn id_ok(id: &str) -> bool {
        id.len() == 16 && id.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    }

    /// 队员的名字（分支名、文件夹名里也用它）：1～24 个小写字母、数字、`-`，字母或数字开头
    pub fn name_ok(name: &str) -> bool {
        (1..=24).contains(&name.len())
            && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && name.bytes().next().is_some_and(|b| b != b'-')
    }

    /// `编号:lead`、`编号:worker:名字`（宿主的 `--swarm`）
    pub fn parse(s: &str) -> Option<SwarmTag> {
        let mut it = s.splitn(3, ':');
        let (id, role, name) = (it.next()?, it.next()?, it.next());
        if !SwarmTag::id_ok(id) {
            return None;
        }
        match (role, name) {
            ("lead", None) => Some(SwarmTag { id: id.to_string(), worker: false, name: String::new() }),
            ("worker", Some(n)) if SwarmTag::name_ok(n) => Some(SwarmTag { id: id.to_string(), worker: true, name: n.to_string() }),
            _ => None,
        }
    }

    pub fn arg(&self) -> String {
        if self.worker {
            format!("{}:worker:{}", self.id, self.name)
        } else {
            format!("{}:lead", self.id)
        }
    }

    pub fn to_dict(&self) -> Dict {
        let d = dict! { "id" => self.id.as_str(), "role" => if self.worker { "worker" } else { "lead" } };
        if self.worker {
            d.set("name", self.name.as_str());
        }
        d
    }

    pub fn from_dict(d: &Dict) -> Option<SwarmTag> {
        let id = d.str("id")?.to_string();
        let name = d.str("name").map(|n| n.to_string()).unwrap_or_default();
        match d.str("role").as_deref() {
            Some("lead") if SwarmTag::id_ok(&id) => Some(SwarmTag { id, worker: false, name: String::new() }),
            Some("worker") if SwarmTag::id_ok(&id) && SwarmTag::name_ok(&name) => Some(SwarmTag { id, worker: true, name }),
            _ => None,
        }
    }
}

/// 协作的队员这一轮怎么样了（宿主照会话里的通知、Codex 报的状态、打进去的话记下的；只在内存里，状态里有）
#[derive(Clone, Debug, PartialEq)]
pub struct Turn {
    /// `TURN_STATES` 之一
    pub state: &'static str,
    /// 变一次加一（领队等的是它变了）
    pub seq: i64,
    /// 什么时候变成这样的（Unix 时间，秒）
    pub at: f64,
    /// 会话记录的编号（Claude Code 的 session_id、Codex 的 thread id、Antigravity 的 conversation id）：通知带来的，不知道是空的
    pub reference: String,
    /// ended：程序的退出码
    pub code: Option<i64>,
    /// ask、failed、done：通知里的那一句（`Note::BODY_MAX` 以内）
    pub why: String,
    /// failed：是额度用完了（宿主照会话记录认的，`swarm::limit_of`）
    pub limit: bool,
}

/// 队员一轮的状态：刚起来（还没交过话）、在干活、做完了、在等用户（确认、回答）、出错了（额度用完、登录失效……）、程序已经退出了
pub const TURN_STATES: [&str; 6] = ["starting", "working", "done", "ask", "failed", "ended"];

impl Turn {
    pub fn new(state: &'static str) -> Turn {
        Turn { state, seq: 0, at: crate::py::time::time(), reference: String::new(), code: None, why: String::new(), limit: false }
    }

    fn to_dict(&self) -> Dict {
        let d = dict! { "state" => self.state, "seq" => self.seq, "at" => self.at };
        if !self.reference.is_empty() {
            d.set("ref", self.reference.as_str());
        }
        if let Some(c) = self.code {
            d.set("code", c);
        }
        if !self.why.is_empty() {
            d.set("why", self.why.as_str());
        }
        if self.limit {
            d.set("limit", true);
        }
        d
    }

    /// 宿主 → 转接进程的那一帧（`TURN`）里的
    pub fn to_json(&self) -> String {
        json::dumps(&V::Dict(self.to_dict()), json::LINE)
    }

    pub fn from_json(p: &[u8]) -> Option<Turn> {
        Turn::from_dict(&json::loads(std::str::from_utf8(p).ok()?).ok()?.as_dict()?)
    }

    /// 会话的说明里的（far.rs 的 `dir_doc`，server/README.md「会话的说明」）：状态、什么时候、额度用完了没有、退出码。通知里的话、会话记录的编号
    /// 不出这台机器
    pub fn wire(&self) -> Dict {
        let d = dict! { "state" => self.state, "at" => self.at };
        if self.limit {
            d.set("limit", true);
        }
        if let Some(c) = self.code {
            d.set("code", c);
        }
        d
    }

    /// 给界面 App 的（`remote list --json` 的 `turn`，PROTOCOL 9.1）
    pub fn doc(&self) -> Dict {
        dict! { "state" => self.state, "at_epoch" => self.at, "limit" => self.limit, "code" => self.code.map_or(V::None, V::from) }
    }

    /// 会话的说明里的、状态里的都认（说明里没有的几项是空的）
    pub fn from_dict(d: &Dict) -> Option<Turn> {
        let state = d.str("state")?;
        let state = *TURN_STATES.iter().find(|s| **s == &*state)?;
        Some(Turn {
            state,
            seq: d.get("seq").and_then(|v| v.as_int()).unwrap_or(0),
            at: d.get("at").and_then(|v| v.as_num()).unwrap_or(0.0),
            reference: d.str("ref").map(|r| r.to_string()).unwrap_or_default(),
            code: d.get("code").and_then(|v| v.as_int()),
            why: d.str("why").map(|w| super::far::clean(&w, Note::BODY_MAX)).unwrap_or_default(),
            // 只认 true（手机那两份也一样：别的机器写来的 1、"yes" 不算）
            limit: d.get("limit").and_then(|v| v.as_bool()) == Some(true),
        })
    }
}

impl Meta {
    pub fn to_dict(&self) -> Dict {
        let d = dict! {
            "v" => 1, "sid" => self.sid.as_str(), "pid" => self.pid, "tool" => self.tool.as_str(), "key" => self.key.as_str(),
            "name" => self.name.as_str(), "cwd" => self.cwd.as_str(), "since" => self.since
        };
        if self.headless {
            d.set("headless", true);
        }
        if let Some(s) = &self.swarm {
            d.set("swarm", s.to_dict());
        }
        d
    }

    pub fn from_dict(d: &Dict) -> Option<Meta> {
        let s = |k: &str| d.str(k).map(|x| x.to_string());
        let sid = s("sid")?;
        if d.at("v").as_int() != Some(1) || sid.len() != 32 || !sid.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        Some(Meta {
            sid,
            pid: d.at("pid").as_int()?,
            tool: s("tool")?,
            key: s("key")?,
            name: s("name")?,
            cwd: s("cwd")?,
            since: d.at("since").as_num()?,
            headless: d.get("headless").and_then(|v| v.as_bool()).unwrap_or(false),
            swarm: d.dict("swarm").and_then(|s| SwarmTag::from_dict(&s)),
        })
    }

    pub fn file(&self, dir: &str, ext: &str) -> String {
        path::join(dir, &format!("{}.{}", short(&self.sid), ext))
    }

    pub fn save(&self, dir: &str) -> crate::py::R<()> {
        fs::save_json(&self.file(dir, "json"), &V::Dict(self.to_dict()), Some(0o600), true)
    }

    /// 宿主退出时：socket 和说明都删掉
    pub fn remove(&self, dir: &str) {
        let _ = std::fs::remove_file(self.file(dir, "sock"));
        let _ = std::fs::remove_file(self.file(dir, "json"));
    }
}

/// 宿主现在的状态（STATUS 帧的内容）
#[derive(Clone, Debug, PartialEq)]
pub struct Status {
    pub meta: Meta,
    pub size: Size,
    /// 经 socket 接入的有几个
    pub viewers: i64,
    /// 启动它的那个终端还在不在
    pub local: bool,
    /// 没问到（宿主没回应）：上面三项不知道，只有说明文件里的那些
    pub busy: bool,
    /// 内容简介（`topic_text` 清理过的；不知道、旧版的宿主是空的）。只在宿主的内存里，不写进说明文件
    pub topic: String,
    /// 用户给会话起的别名（`alias_text` 清理过的；没起、旧版的宿主是空的）。也只在宿主的内存里
    pub alias: String,
    /// 宿主认 `RENAME`（旧版的宿主不认：别处不给改名）
    pub rename: bool,
    /// 宿主收 `IMAGE`、会话里的程序收图片（`takes_images`；旧版的宿主不收）
    pub image: bool,
    /// 协作的队员这一轮怎么样了（`Meta.swarm` 是队员的才有）
    pub turn: Option<Turn>,
    /// 并行评审等着定交不交的意见（`REVIEW`；没有、旧版的宿主是 None）
    pub review: Option<Review>,
    /// 这个会话共享得了（share.rs：宿主起的转接进程认共享的表；旧版的宿主、没回应的是 false）
    pub share: bool,
    /// 现在经转接进程接着的是哪几个配对、共享（`WHO`；旧版的宿主是空的）
    pub who: Vec<String>,
}

impl Status {
    pub fn to_json(&self) -> String {
        let d = self.meta.to_dict();
        d.set("cols", self.size.cols as i64);
        d.set("rows", self.size.rows as i64);
        d.set("viewers", self.viewers);
        d.set("local", self.local);
        if !self.topic.is_empty() {
            d.set("topic", self.topic.as_str());
        }
        if !self.alias.is_empty() {
            d.set("alias", self.alias.as_str());
        }
        if self.rename {
            d.set("rename", true);
        }
        if self.image {
            d.set("image", true);
        }
        if let Some(t) = &self.turn {
            d.set("turn", t.to_dict());
        }
        if let Some(r) = &self.review {
            d.set("review", r.to_dict());
        }
        if self.share {
            d.set("share", true);
        }
        if !self.who.is_empty() {
            d.set("who", self.who.iter().map(V::from).collect::<Vec<V>>());
        }
        json::dumps(&V::Dict(d), json::LINE)
    }

    pub fn from_json(s: &str) -> Option<Status> {
        let d = json::loads(s).ok()?.as_dict()?;
        let yes = |k: &str| d.get(k).and_then(|v| v.as_bool()) == Some(true);
        Some(Status {
            meta: Meta::from_dict(&d)?,
            size: Size { cols: d.at("cols").as_int()? as u16, rows: d.at("rows").as_int()? as u16 },
            viewers: d.at("viewers").as_int()?,
            local: d.at("local").as_bool()?,
            busy: false,
            topic: d.str("topic").map(|t| topic_text(&t)).unwrap_or_default(),
            alias: d.str("alias").map(|t| alias_text(&t)).unwrap_or_default(),
            rename: yes("rename"),
            image: yes("image"),
            turn: d.dict("turn").and_then(|t| Turn::from_dict(&t)),
            review: d.dict("review").and_then(|r| Review::from_dict(&r)),
            share: yes("share"),
            who: d
                .list("who")
                .map(|l| {
                    l.items().iter().filter_map(|v| v.as_str().filter(|s| super::peers::hex32(s)).map(str::to_string)).collect()
                })
                .unwrap_or_default(),
        })
    }
}

/// 会话里的程序收不收贴进来的图片（贴进来的是图片文件的绝对路径，括号粘贴：Claude Code 2.1、Codex 0.172、Antigravity 1.5 都认它，
/// 粘贴的当时把文件读进去、当成贴了一张图；没开括号粘贴时 Claude Code 只当是字）。三种工具都收，别的（以后加的工具）先不收
pub fn takes_images(tool: &str) -> bool {
    matches!(tool, "claude" | "codex" | "agy")
}

/// 问一个宿主的结果
#[derive(Debug, PartialEq)]
pub enum Asked {
    /// 答了（状态比别的两种大得多：放在堆上）
    Alive(Box<Status>),
    /// 连上了却没答、答的看不懂，或者连的时候出了别的错：它多半还在（被挂起了、机器正忙），不能当它没了
    Busy,
    /// 确实没人在听这个 socket 了（宿主被强行结束留下的文件）
    Gone,
}

/// 问一个宿主它现在的状态（半秒没回就算没答）
pub fn ask_status(dir: &str, sock: &str) -> Asked {
    let mut s = match connect(dir, sock) {
        Ok(s) => s,
        Err(e) if matches!(e.raw_os_error(), Some(libc::ECONNREFUSED | libc::ENOENT)) => return Asked::Gone,
        Err(_) => return Asked::Busy,
    };
    let mut talk = || -> Option<Status> {
        s.set_read_timeout(Some(Duration::from_millis(500))).ok()?;
        s.set_write_timeout(Some(Duration::from_millis(500))).ok()?;
        s.write_all(&frame(STATUS_REQ, b"")).ok()?;
        let mut dec = Decoder::default();
        let mut buf = [0u8; 4096];
        loop {
            match dec.next().ok()? {
                Some((STATUS, payload)) => return Status::from_json(std::str::from_utf8(&payload).ok()?),
                Some(_) => continue,
                None => {}
            }
            let n = s.read(&mut buf).ok()?;
            if n == 0 {
                return None;
            }
            dec.push(&buf[..n]);
        }
    };
    talk().map_or(Asked::Busy, |st| Asked::Alive(Box::new(st)))
}

/// 往一个宿主说一帧（不用先说 HELLO 的那几种：`END`、`SAY`……）。want：等它回这一种帧（最多 wait 秒），交出回的内容；不等回话的
/// 说出去了交出空的。连不上、没说出去、没等到是 None
pub fn tell(dir: &str, sock: &str, kind: u8, payload: &[u8], want: Option<u8>, wait: f64) -> Option<Vec<u8>> {
    let mut s = connect(dir, sock).ok()?;
    s.set_write_timeout(Some(Duration::from_secs(2))).ok()?;
    s.write_all(&frame(kind, payload)).ok()?;
    let Some(want) = want else { return Some(Vec::new()) };
    s.set_read_timeout(Some(Duration::from_millis(200))).ok()?;
    let end = monotonic() + wait;
    let mut dec = Decoder::default();
    let mut buf = [0u8; 4096];
    loop {
        match dec.next().ok()? {
            Some((k, p)) if k == want => return Some(p),
            Some(_) => continue,
            None => {}
        }
        if monotonic() >= end {
            return None;
        }
        match s.read(&mut buf) {
            Ok(0) => return None,
            Ok(n) => dec.push(&buf[..n]),
            Err(e) if matches!(e.kind(), io::ErrorKind::WouldBlock | io::ErrorKind::TimedOut | io::ErrorKind::Interrupted) => {}
            Err(_) => return None,
        }
    }
}

/// 各个宿主最后一次有动静的时间（宿主的进程号 → 说明文件的修改时间：宿主收到输入、客户端有输出时碰它，最多 5 秒一次）。
/// 设备统计算闲置用（`presence_scan`）：只读文件，不去问宿主
pub fn activity() -> std::collections::HashMap<i64, f64> {
    activity_in(&dir())
}

/// `activity`，会话目录由调用方给
pub fn activity_in(d: &str) -> std::collections::HashMap<i64, f64> {
    let mut out = std::collections::HashMap::new();
    let Ok(names) = fs::listdir_sorted(d) else { return out };
    for n in names {
        let Some(stem) = n.strip_suffix(".json") else { continue };
        let file = path::join(d, &n);
        let meta = fs::load_quiet(&file).and_then(|j| j.as_dict()).and_then(|j| Meta::from_dict(&j));
        let Some(meta) = meta.filter(|m| short(&m.sid) == stem) else { continue }; // peers.json 这类不是会话的说明
        if let Ok(st) = std::fs::metadata(&file) {
            out.insert(meta.pid, crate::py::shutil::st_mtime(&st));
        }
    }
    out
}

/// 这台机器上现在在宿主里运行的会话（按开始的先后）。clean：宿主已经不在了的，把它留下的 socket 和说明删掉
/// 这台机器上登记着的宿主的进程号（只读说明文件，不问宿主：并行评审的接收进程认按钮是不是会话的宿主说的，review/serve.rs 的 `host_of_session`）
pub fn host_pids() -> Vec<i64> {
    let d = dir();
    let Ok(names) = fs::listdir_sorted(&d) else { return Vec::new() };
    names
        .iter()
        .filter(|n| n.ends_with(".json"))
        .filter_map(|n| fs::load_quiet(&path::join(&d, n)).and_then(|j| j.as_dict()).and_then(|j| Meta::from_dict(&j)))
        .map(|m| m.pid)
        .collect()
}

pub fn sessions(clean: bool) -> Vec<Status> {
    sessions_in(&dir(), clean)
}

/// `sessions`，会话目录由调用方给。只有确实没人在听的才算不在了：没答的（宿主被挂起、机器正忙）照说明文件列出来、
/// 标成没回应，它的文件不动——删了的话这个会话就再也接不上了
pub fn sessions_in(d: &str, clean: bool) -> Vec<Status> {
    let Ok(names) = fs::listdir_sorted(d) else { return Vec::new() };
    let mut out = Vec::new();
    for n in names {
        let Some(stem) = n.strip_suffix(".sock") else { continue };
        let json = path::join(d, &format!("{stem}.json"));
        match ask_status(d, &n) {
            Asked::Alive(st) if short(&st.meta.sid) == stem => out.push(*st),
            Asked::Alive(_) => {} // 答的不是这个会话：不认，也不动它
            Asked::Busy => {
                let meta = fs::load_quiet(&json).and_then(|j| j.as_dict()).and_then(|j| Meta::from_dict(&j));
                if let Some(meta) = meta.filter(|m| short(&m.sid) == stem) {
                    out.push(Status {
                        meta,
                        size: Size { cols: 0, rows: 0 },
                        viewers: 0,
                        local: false,
                        busy: true,
                        topic: String::new(),
                        alias: String::new(),
                        rename: false,
                        image: false,
                        turn: None,
                        review: None,
                        share: false,
                        who: Vec::new(),
                    });
                }
            }
            Asked::Gone if clean => {
                let _ = std::fs::remove_file(path::join(d, &n));
                let _ = std::fs::remove_file(&json);
            }
            Asked::Gone => {}
        }
    }
    out.sort_by(|a, b| a.meta.since.total_cmp(&b.meta.since));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta() -> Meta {
        Meta {
            sid: "0123456789abcdef0123456789abcdef".into(),
            pid: 4242,
            tool: "claude".into(),
            key: "工作(alice@example.com)".into(),
            name: "工作".into(),
            cwd: "/tmp/项目".into(),
            since: 1794000000.5,
            headless: false,
            swarm: None,
        }
    }

    #[test]
    fn frames() {
        let mut d = Decoder::default();
        let mut bytes = hello(Size { cols: 120, rows: 40 }, true);
        bytes.extend(frame(INPUT, "你好".as_bytes()));
        bytes.extend(resize(Size { cols: 80, rows: 24 }, false));
        bytes.extend(resize(Size { cols: 100, rows: 30 }, true));
        // 一个字节一个字节地到
        let mut got = Vec::new();
        for b in &bytes {
            d.push(&[*b]);
            while let Some(f) = d.next().unwrap() {
                got.push(f);
            }
        }
        assert_eq!(got.len(), 4);
        assert_eq!(got[0].0, HELLO);
        assert_eq!((got[0].1[0], got[0].1[1] & FLAG_READ_ONLY), (PROTO, 1));
        assert_eq!(size_at(&got[0].1, 2), Some(Size { cols: 120, rows: 40 }));
        assert_eq!(got[1], (INPUT, "你好".as_bytes().to_vec()));
        assert_eq!(size_at(&got[2].1, 0), Some(Size { cols: 80, rows: 24 }));
        // 不照这一处排的和旧版一样只有 4 个字节；照这一处排的多一个字节（旧的宿主只看前 4 个）
        assert_eq!((got[2].1.len(), fill_at(&got[2].1)), (4, false));
        assert_eq!((got[3].0, size_at(&got[3].1, 0), fill_at(&got[3].1)), (RESIZE, Some(Size { cols: 100, rows: 30 }), true));
        assert!(!fill_at(&[0, 80, 0, 24, 0]) && !fill_at(&[0, 80, 0, 24, 2]) && fill_at(&[0, 80, 0, 24, 3]));
        // 大小是 0、内容不够长：不认
        assert_eq!(size_at(&[0, 0, 0, 24], 0), None);
        assert_eq!(size_at(&[0, 80], 0), None);
        // 长度离谱：断开
        let mut d = Decoder::default();
        d.push(&[OUTPUT, 0x7f, 0xff, 0xff, 0xff]);
        assert!(d.next().is_err());
        // 一大块里全是小帧（一兆、二十万帧），中间还断在半帧上：一帧不少，也不慢（逐帧挪缓冲区的话这里要好几秒）
        let small = frame(RESIZE, &[]);
        let block: Vec<u8> = small.iter().copied().cycle().take(1024 * 1024).collect();
        let (mut d, mut n) = (Decoder::default(), 0);
        let started = std::time::Instant::now();
        for part in [&block[..700_003], &block[700_003..]] {
            d.push(part);
            while let Some((kind, payload)) = d.next().unwrap() {
                assert!(kind == RESIZE && payload.is_empty());
                n += 1;
            }
        }
        assert_eq!(n, 1024 * 1024 / small.len());
        assert!(started.elapsed().as_secs_f64() < 2.0);
    }

    #[test]
    fn topics_are_one_short_line() {
        assert_eq!(topic_text("  修\n登录\t超时  "), "修 登录 超时");
        assert_eq!(topic_text("a\u{202e}b\u{200b}c\u{7}"), "abc", "看不见的排版字符、控制字符去掉");
        assert_eq!(topic_text(" \n "), "");
        let long = "字".repeat(TOPIC_MAX + 10);
        assert_eq!(topic_text(&long).chars().count(), TOPIC_MAX);
    }

    #[test]
    fn aliases_are_one_short_line() {
        assert_eq!(alias_text("  前端\n重构 "), "前端 重构");
        assert_eq!(alias_text("a\u{202e}b\u{7}"), "ab");
        assert_eq!(alias_text(&"名".repeat(ALIAS_MAX + 5)).chars().count(), ALIAS_MAX);
    }

    #[test]
    fn images_by_their_first_bytes() {
        assert_eq!(image_kind(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
        assert_eq!(image_kind(b"\xff\xd8\xff\xe0rest"), Some("jpg"));
        assert_eq!(image_kind(b"GIF89a..."), Some("gif"));
        assert_eq!(image_kind(b"RIFF\x10\0\0\0WEBPVP8 "), Some("webp"));
        assert_eq!(image_kind(b"RIFF\x10\0\0\0WAVEfmt "), None);
        assert_eq!(image_kind(b"<svg"), None);
        assert_eq!(image_kind(b""), None);
    }

    /// 一张图拆成几帧，宿主那头一帧帧收齐了原样拿回来；偏移不对、太大、换了一张的都照规矩来
    #[test]
    fn images_in_frames() {
        let img: Vec<u8> = b"\x89PNG\r\n\x1a\n".iter().copied().chain((0..IMAGE_CHUNK * 2 + 77).map(|i| i as u8)).collect();
        let frames = image_frames(&img).unwrap();
        assert_eq!(frames.len(), 3);
        let mut dec = Decoder::default();
        for f in &frames {
            assert!(f.len() <= IMAGE_CHUNK + 13);
            dec.push(f);
        }
        let mut got = ImageIn::default();
        let mut whole = None;
        while let Ok(Some((kind, p))) = dec.next() {
            assert_eq!(kind, IMAGE);
            if let Some(w) = got.feed(&p).unwrap() {
                whole = Some(w);
            }
        }
        assert_eq!(whole.as_deref(), Some(img.as_slice()));
        assert!(image_frames(&[]).is_none());
        assert!(image_frames(&vec![0u8; IMAGE_MAX + 1]).is_none());
        let payload = |total: u32, off: u32, data: &[u8]| [&total.to_be_bytes()[..], &off.to_be_bytes(), data].concat();
        let mut got = ImageIn::default();
        assert_eq!(got.feed(&payload(IMAGE_MAX as u32 + 1, 0, b"x")), Err(PASTE_BIG));
        assert_eq!(got.feed(&payload(0, 0, b"")), Err(PASTE_KIND));
        assert_eq!(got.feed(&payload(6, 0, b"abc")), Ok(None));
        assert_eq!(got.feed(&payload(6, 4, b"de")), Err(PASTE_SAVE), "偏移对不上");
        assert_eq!(got.feed(&payload(6, 3, b"def")), Err(PASTE_SAVE), "前一张已经不要了");
        assert_eq!(got.feed(&payload(4, 0, b"ab")), Ok(None));
        assert_eq!(got.feed(&payload(4, 2, b"cde")), Err(PASTE_SAVE), "比说的总长多");
        assert_eq!(got.feed(&payload(4, 0, b"ab")), Ok(None));
        assert_eq!(got.feed(&payload(4, 0, b"wxyz")), Ok(Some(b"wxyz".to_vec())), "偏移 0 是新的一张");
        assert_eq!(got.feed(b"\0\0"), Err(PASTE_SAVE));
    }

    /// 并行评审等着定的意见（REVIEW 帧、状态、会话的说明里的 `review`）：最多 REVIEW_ITEMS 条、每条一行最多 REVIEW_TEXT_MAX 个字，
    /// 一共几条不比给的少；没有交给谁、一条都没有的当没有。REVIEW_SET：交不交是必须的，编号认不出的丢掉
    #[test]
    fn review_docs() {
        let many: Vec<(i64, String)> = (0..9).map(|i| (i, format!("第 {i} 条\n第二行\u{202e}"))).collect();
        let r = Review { to: " ChatGPT\n".into(), n: 0, items: many, ..Default::default() };
        let d = r.to_dict();
        assert_eq!(d.str("to").as_deref(), Some("ChatGPT"));
        assert_eq!(d.at("n").as_int(), Some(9), "一共几条不比给的少");
        let items = d.list("items").unwrap();
        assert_eq!(items.len(), REVIEW_ITEMS);
        assert_eq!(items.at(0).as_dict().unwrap().str("text").as_deref(), Some("第 0 条 第二行"));
        let back = Review::from_json(&r.to_json()).unwrap();
        assert_eq!((back.n, back.items.len(), back.items[1].clone()), (9, REVIEW_ITEMS, (1, "第 1 条 第二行".to_string())));
        let long = Review { to: "Gemini".into(), n: 1, items: vec![(1, "长".repeat(300))], ..Default::default() };
        assert_eq!(Review::from_json(&long.to_json()).unwrap().items[0].1.chars().count(), REVIEW_TEXT_MAX);
        for bad in [
            r#"{"to":"","n":2}"#,
            r#"{"to":"ChatGPT","n":0,"items":[]}"#,
            r#"{"to":"ChatGPT","n":0,"by":""}"#,
            r#"{"n":1}"#,
            "[]",
            "",
            "x",
        ] {
            assert_eq!(Review::from_json(bad.as_bytes()), None, "{bad}");
        }
        // 只有几条、没有内容的也认（会话的说明太长时去掉了内容）
        let two = Review { to: "Gemini".into(), n: 2, ..Default::default() };
        assert_eq!(Review::from_json(br#"{"to":"Gemini","n":2}"#), Some(two.clone()));
        assert!(two.pending() && two.to_dict().get("by").is_none(), "没说谁在评的不写 by");
        // 开着评审、没有等着定的：n 是 0，说谁在评（给「评审从头开始」）；by 照样清理
        let on = Review::from_json(br#"{"to":"Claude","n":0,"items":[],"by":" Gemini\n"}"#).unwrap();
        assert_eq!((on.n, on.by.as_str(), on.pending()), (0, "Gemini", false));
        assert_eq!(Review::from_json(&on.to_json()), Some(on.clone()));
        let set = ReviewSet { send: true, ids: vec![3, 5], anew: false };
        assert_eq!(ReviewSet::from_json(&set.to_json()), Some(set));
        assert_eq!(ReviewSet::from_json(br#"{"send":false}"#), Some(ReviewSet { send: false, ids: Vec::new(), anew: false }));
        assert_eq!(
            ReviewSet::from_json(br#"{"send":true,"ids":[1,"x",-2,7]}"#),
            Some(ReviewSet { send: true, ids: vec![1, 7], anew: false })
        );
        // 评审从头开始：只写 anew，send、ids 不算数
        let anew = ReviewSet { send: true, ids: vec![1], anew: true };
        assert_eq!(anew.to_json(), br#"{"anew": true}"#.to_vec());
        assert_eq!(ReviewSet::from_json(&anew.to_json()), Some(ReviewSet { send: false, ids: Vec::new(), anew: true }));
        assert_eq!(ReviewSet::from_json(br#"{"anew":false,"send":true}"#).map(|r| r.anew), Some(false));
        for bad in [r#"{"ids":[1]}"#, r#"{"send":1}"#, r#"{"anew":1}"#, "{", ""] {
            assert_eq!(ReviewSet::from_json(bad.as_bytes()), None, "{bad}");
        }
    }

    #[test]
    fn meta_and_status_round_trip() {
        let m = meta();
        assert_eq!(Meta::from_dict(&m.to_dict()), Some(m.clone()));
        let st = Status {
            meta: m.clone(),
            size: Size { cols: 100, rows: 30 },
            viewers: 2,
            local: false,
            busy: false,
            topic: String::new(),
            alias: String::new(),
            rename: false,
            image: false,
            turn: None,
            review: None,
            share: false,
            who: Vec::new(),
        };
        assert_eq!(Status::from_json(&st.to_json()), Some(st.clone()));
        assert!(!st.to_json().contains("topic"), "没有内容简介时不写这一项（和旧版的宿主答的一样）");
        for k in ["alias", "rename", "image", "share", "who"] {
            assert!(!st.to_json().contains(k), "没有的不写：{k}");
        }
        // 内容简介：有才写；读的时候照样清理（旧版、别的程序答的也一样对待）
        let t = Status { topic: "修 iOS 的登录".into(), ..st.clone() };
        assert_eq!(Status::from_json(&t.to_json()), Some(t.clone()));
        let raw = t.to_json().replace("修 iOS 的登录", "修\\n iOS\u{202e} 的登录");
        assert_eq!(Status::from_json(&raw).map(|s| s.topic), Some("修 iOS 的登录".into()));
        // 别名和宿主的本事：一样有才写、读的时候清理
        let a = Status { alias: "前端 重构".into(), rename: true, image: true, ..st.clone() };
        assert_eq!(Status::from_json(&a.to_json()), Some(a.clone()));
        let raw = a.to_json().replace("前端 重构", "前端\\n\u{200b}重构");
        assert_eq!(Status::from_json(&raw).map(|s| s.alias), Some("前端 重构".into()));
        // 共享得了、谁正接着：有才写；不像编号的不要
        let a = Status { share: true, who: vec!["ab".repeat(16)], ..st.clone() };
        assert_eq!(Status::from_json(&a.to_json()), Some(a.clone()));
        let raw = a.to_json().replace(&"ab".repeat(16), "../../x");
        assert_eq!(Status::from_json(&raw).map(|s| (s.share, s.who)), Some((true, Vec::new())));
        // 并行评审等着定的意见：有才写，读的时候照样清理
        assert!(!st.to_json().contains("review"));
        let r =
            Review {
                to: "ChatGPT".into(), n: 3, items: vec![(4, "a.rs 改错了".into()), (4, "漏了".into())], by: "Claude".into()
            };
        let w = Status { review: Some(r.clone()), ..st.clone() };
        assert_eq!(Status::from_json(&w.to_json()), Some(w.clone()));
        // 无头的（远程启动的）记一笔，STATUS 里也有；不是的不写这一项（和以前的说明一样）
        assert!(m.to_dict().get("headless").is_none());
        let h = Meta { headless: true, ..m.clone() };
        assert_eq!(h.to_dict().at("headless").as_bool(), Some(true));
        assert_eq!(Meta::from_dict(&h.to_dict()), Some(h.clone()));
        let st = Status {
            meta: h.clone(),
            size: Size { cols: 100, rows: 30 },
            viewers: 0,
            local: false,
            busy: false,
            topic: String::new(),
            alias: String::new(),
            rename: true,
            image: false,
            turn: None,
            review: None,
            share: false,
            who: Vec::new(),
        };
        assert_eq!(Status::from_json(&st.to_json()).map(|s| s.meta.headless), Some(true));
        // 编号不是 32 个十六进制字符、版本不对：不认
        let d = m.to_dict();
        d.set("sid", "../../etc");
        assert_eq!(Meta::from_dict(&d), None);
        let d = m.to_dict();
        d.set("v", 2);
        assert_eq!(Meta::from_dict(&d), None);
        assert_eq!(short(&m.sid), "0123456789ab");
    }

    #[test]
    fn swarm_tags_and_turns() {
        // 宿主的 --swarm：领队、队员；编号、名字不对的不认
        let lead = SwarmTag::parse("0123456789abcdef:lead").unwrap();
        assert_eq!((lead.worker, lead.name.as_str(), lead.arg().as_str()), (false, "", "0123456789abcdef:lead"));
        let w = SwarmTag::parse("0123456789abcdef:worker:api-2").unwrap();
        assert_eq!((w.worker, w.name.as_str()), (true, "api-2"));
        assert_eq!(SwarmTag::parse(&w.arg()), Some(w.clone()));
        for bad in [
            "0123456789ABCDEF:lead",
            "0123456789abcde:lead",
            "0123456789abcdef:lead:x",
            "0123456789abcdef:worker",
            "0123456789abcdef:worker:",
            "0123456789abcdef:worker:-x",
            "0123456789abcdef:worker:a/b",
            "0123456789abcdef:worker:Ab",
            "0123456789abcdef:boss:x",
        ] {
            assert_eq!(SwarmTag::parse(bad), None, "{bad}");
        }
        assert!(SwarmTag::name_ok(&"a".repeat(24)) && !SwarmTag::name_ok(&"a".repeat(25)));
        // 说明里只有协作的会话才有 swarm，状态里只有队员才有 turn；读回来一样
        let m = Meta { swarm: Some(w.clone()), headless: true, ..meta() };
        assert_eq!(Meta::from_dict(&m.to_dict()), Some(m.clone()));
        assert!(meta().to_dict().get("swarm").is_none());
        let mut turn = Turn::new("done");
        turn.seq = 3;
        turn.reference = "a1b2".into();
        turn.why = "改好了".into();
        let st = Status {
            meta: m,
            size: Size { cols: 160, rows: 50 },
            viewers: 0,
            local: false,
            busy: false,
            topic: String::new(),
            alias: String::new(),
            rename: true,
            image: true,
            turn: Some(turn.clone()),
            review: None,
            share: false,
            who: Vec::new(),
        };
        assert_eq!(Status::from_json(&st.to_json()), Some(st.clone()));
        let ended = Turn { state: "ended", code: Some(1), ..turn };
        let st = Status { turn: Some(ended.clone()), ..st };
        assert_eq!(Status::from_json(&st.to_json()), Some(st.clone()));
        // 宿主 → 转接进程的 TURN 帧：整份读回来；给界面 App 的那一份时间叫 at_epoch，没有退出码是 null
        assert_eq!(Turn::from_json(ended.to_json().as_bytes()), Some(ended.clone()));
        assert_eq!(Turn::from_json(b"not json"), None);
        let doc = Turn { limit: true, code: None, ..ended.clone() }.doc();
        assert_eq!((doc.str("state").as_deref(), doc.at("limit").as_bool()), (Some("ended"), Some(true)));
        assert_eq!(doc.get("at_epoch").and_then(|v| v.as_num()), Some(ended.at));
        assert!(matches!(doc.get("code"), Some(V::None)), "没有退出码：null");
        // 认不出的状态、坏了的 swarm：当没有（别的都照读）
        let raw = st.to_json().replace("\"ended\"", "\"dancing\"");
        assert_eq!(Status::from_json(&raw).map(|s| s.turn), Some(None));
        let raw = st.to_json().replace("\"worker\"", "\"boss\"");
        assert_eq!(Status::from_json(&raw).map(|s| s.meta.swarm), Some(None));
    }

    #[test]
    fn socket_is_private_and_answers_status() {
        let tmp = crate::py::fs::gettempdir();
        // 名字要短：整个路径超过 socket 地址的长度就会走“先进到目录里”那条路，而当前目录是整个进程的，别的测试正在跑
        let d = path::join(&tmp, &format!("ccar-{}", crate::py::rand::token_hex(4)));
        std::fs::create_dir(&d).unwrap();
        let m = meta();
        let name = format!("{}.sock", short(&m.sid));
        let l = listen(&d, &name).unwrap();
        let mode = std::fs::symlink_metadata(path::join(&d, &name)).unwrap().mode() & 0o777;
        assert_eq!(mode, 0o600);
        let st = Status {
            meta: m,
            size: Size { cols: 90, rows: 20 },
            viewers: 1,
            local: true,
            busy: false,
            topic: "看日志".into(),
            alias: String::new(),
            rename: true,
            image: true,
            turn: None,
            review: None,
            share: false,
            who: Vec::new(),
        };
        let reply = frame(STATUS, st.to_json().as_bytes());
        let server = std::thread::spawn(move || {
            l.set_nonblocking(false).unwrap();
            let (mut s, _) = l.accept().unwrap();
            assert!(peer_is_me(&s));
            let mut dec = Decoder::default();
            let mut buf = [0u8; 64];
            loop {
                let n = s.read(&mut buf).unwrap();
                dec.push(&buf[..n]);
                if let Some((STATUS_REQ, _)) = dec.next().unwrap() {
                    break;
                }
            }
            s.write_all(&reply).unwrap();
        });
        assert_eq!(ask_status(&d, &name), Asked::Alive(Box::new(st)));
        server.join().unwrap();
        // 没人听的 socket（宿主的线程收场了、文件还在）：确实不在了。别的测试这时正好在起子进程的话，那个子进程 exec 之前
        // 还带着这个监听的 socket（测试进程是多线程的；辅助程序自己不是），要过一瞬间才真的没人听：等它过去
        let mut asked = ask_status(&d, &name);
        for _ in 0..40 {
            if asked == Asked::Gone {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
            asked = ask_status(&d, &name);
        }
        assert_eq!(asked, Asked::Gone);
        assert_eq!(ask_status(&d, "nothing.sock"), Asked::Gone);
        // 设备统计用的：宿主的进程号 → 说明文件的修改时间；不是会话说明的文件（配对表）不算
        let m = meta();
        assert!(m.save(&d).is_ok());
        std::fs::write(path::join(&d, "peers.json"), "{\"v\": 1, \"peers\": {}}").unwrap();
        let act = activity_in(&d);
        assert_eq!(act.keys().copied().collect::<Vec<_>>(), vec![m.pid]);
        assert!((act[&m.pid] - crate::py::time::time()).abs() < 60.0, "{act:?}");
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// 宿主没回应（被挂起了、机器正忙）不等于不在了：照说明文件列出来，它的文件一个都不删；确实没人听的才清掉
    #[test]
    fn a_silent_host_is_listed_and_its_files_are_kept() {
        let tmp = crate::py::fs::gettempdir();
        // 名字要短：整个路径超过 socket 地址的长度就会走“先进到目录里”那条路，而当前目录是整个进程的，别的测试正在跑
        let d = path::join(&tmp, &format!("ccar-{}", crate::py::rand::token_hex(4)));
        std::fs::create_dir(&d).unwrap();
        let (silent, dead) = (meta(), Meta { sid: "ffffffffffffffffffffffffffffffff".into(), since: 1794000001.0, ..meta() });
        // 开着却从不回答的
        let quiet = listen(&d, &format!("{}.sock", short(&silent.sid))).unwrap();
        silent.save(&d).unwrap();
        // 被强行结束留下的：socket 文件在，没人听
        drop(listen(&d, &format!("{}.sock", short(&dead.sid))).unwrap());
        dead.save(&d).unwrap();
        let files = |d: &str| fs::listdir_sorted(d).unwrap();
        assert_eq!(files(&d).len(), 4);

        // 不清理：只列出没回应的那个，四个文件都在
        let got = sessions_in(&d, false);
        assert_eq!(got.len(), 1);
        assert!(got[0].busy && got[0].meta == silent);
        assert_eq!(files(&d).len(), 4);
        // 清理：没人听的那两个文件删掉，没回应的那个不动
        let got = sessions_in(&d, true);
        assert_eq!(got.len(), 1);
        assert_eq!(files(&d), vec![format!("{}.json", short(&silent.sid)), format!("{}.sock", short(&silent.sid))]);
        drop(quiet);
        std::fs::remove_dir_all(&d).unwrap();
    }
}
