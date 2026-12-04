//! 接入端从按键里认出“断开”：先按 Ctrl-\，再按 d（或者 D、.）。连按两次 Ctrl-\ 给会话本身发一个；前缀后面是别的键，
//! 两个都照发。先按 Ctrl-\ 再按 f（或者 F）是“照这个终端排”（`fill`：会话照这个终端的大小排，全屏用；再按一次照旧）。
//! 界面 App 不按键：往终端里写一条 APC（`ESC _ cca;fill=1 ESC \`，0 是不要；PROTOCOL 9.3）直接设，整条不送给会话。
//!
//! 会话里的程序会让终端换一种办法报按键，Ctrl-\ 就不再是一个字节 0x1c：kitty 键盘协议是 `CSI 92 ; 5 u`（开了“报松开”
//! 时松开是 `CSI 92 ; 5 : 3 u`，大写锁定、数字锁定开着时修饰那一项还要再加 64、128），modifyOtherKeys 是
//! `CSI 27 ; 5 ; 92 ~`；d 也可能报成 `CSI 100 u`。这几种都认。粘贴的内容（括号粘贴的两个标记之间）原样送过去，
//! 里面碰巧有这两个键也不算。
//!
//! 按键送不到会话里的程序时（只看的、重新接上的那一阵：接入端打开 `ctrl_c_quits`），Ctrl+C 是退出（`quit`）：
//! 一个字节 0x03，kitty 键盘协议的 `CSI 99 ; 5 u`，modifyOtherKeys 的 `CSI 27 ; 5 ; 99 ~`。送得到的时候 Ctrl+C 照常送给程序
//! （Claude Code 靠它清空输入、连按两次退出，Codex 靠它中断）。

/// 界面 App 说的话（APC）的开头：`ESC _ cca;fill=1 ESC \` 照这个终端排、`fill=0` 不要；`ESC _ cca;image=路径 ESC \` 贴一张图片
/// （App 存在 `…/cca-paste/` 里的文件，接入端读了就删）。`ESC _ cca;` 开头的整条都不送给会话（以后加的说法旧版不认，也不该变成按键）
const APP_SAYS: &[u8] = b"\x1b_cca;";
/// 一条最多这么长：到这么长还没有结尾（ESC \）的不是它，照原样送
const APP_MAX: usize = 1024;
/// 接别的机器上的会话时，括号粘贴进来的字攒到这么长还没完，就不会是一个图片文件的路径了：原样送过去
const PASTE_HOLD: usize = 4096;
/// 括号粘贴的开头、结尾
const PASTE_START: &[u8] = b"\x1b[200~";
const PASTE_END: &[u8] = b"\x1b[201~";
/// 修饰里的大写锁定、数字锁定：不算
const LOCKS: u32 = 64 | 128;
const CTRL: u32 = 4;
const SHIFT: u32 = 1;

/// 终端报上来的一个键（kitty 键盘协议或者 modifyOtherKeys 的写法）
struct Key {
    /// 这条序列多长
    len: usize,
    code: u32,
    mods: u32,
    /// 1 按下、2 按住重复、3 松开
    event: u32,
}

impl Key {
    fn bits(&self) -> u32 {
        self.mods.saturating_sub(1) & !LOCKS
    }

    /// Ctrl-\
    fn is_prefix(&self) -> bool {
        self.code == 92 && self.bits() == CTRL
    }

    /// d、D、.（带不带 Shift）
    fn is_detach(&self) -> bool {
        matches!(self.code, 100 | 68 | 46) && self.bits() & !SHIFT == 0
    }

    /// f、F（带不带 Shift）
    fn is_fill(&self) -> bool {
        matches!(self.code, 102 | 70) && self.bits() & !SHIFT == 0
    }

    /// Ctrl+C（只带 Ctrl：Ctrl+Shift+C 是有的终端里的复制）
    fn is_ctrl_c(&self) -> bool {
        self.code == 99 && self.bits() == CTRL
    }

    fn released(&self) -> bool {
        self.event == 3
    }
}

/// 这一截的开头是不是一个报上来的键。Ok(None)：不是；Err：可能是，还没到齐
fn key_at(input: &[u8]) -> Result<Option<Key>, ()> {
    let Some(body) = input.strip_prefix(b"\x1b[") else { return Ok(None) };
    let Some(end) = body.iter().position(|b| !(b.is_ascii_digit() || matches!(b, b';' | b':'))) else {
        return if body.len() <= 32 { Err(()) } else { Ok(None) };
    };
    // 各项用 ; 隔开，一项里再用 : 隔开
    let num = |field: usize, sub: usize| -> Option<u32> {
        let f = body[..end].split(|b| *b == b';').nth(field)?;
        std::str::from_utf8(f.split(|b| *b == b':').nth(sub)?).ok()?.parse().ok()
    };
    let key = match body[end] {
        b'u' => num(0, 0).map(|code| Key { len: end + 3, code, mods: num(1, 0).unwrap_or(1), event: num(1, 1).unwrap_or(1) }),
        b'~' if num(0, 0) == Some(27) => num(2, 0).map(|code| Key { len: end + 3, code, mods: num(1, 0).unwrap_or(1), event: 1 }),
        _ => None,
    };
    Ok(key)
}

/// 这一截的开头是不是界面 App 说的一句（`APP_SAYS`）
enum App {
    No,
    /// 是，还没到齐（只有 `ESC _ c` 以后才这样等：单独的 Esc、Alt-_ 照常马上送过去）
    Partial,
    /// 整条多长、说的是什么
    Whole(usize, Said),
}

/// 界面 App 说的
enum Said {
    /// 要不要照这个终端排
    Fill(bool),
    /// 贴这张图片（App 存好的文件）
    Image(String),
    /// 不认识的说法
    Other,
}

fn app_at(input: &[u8]) -> App {
    let n = input.len().min(APP_SAYS.len());
    if n < 3 || input[..n] != APP_SAYS[..n] {
        return App::No;
    }
    if n < APP_SAYS.len() {
        return App::Partial;
    }
    let body = &input[APP_SAYS.len()..];
    match body.windows(2).position(|w| w == b"\x1b\\") {
        Some(end) if APP_SAYS.len() + end + 2 <= APP_MAX => {
            let said = match &body[..end] {
                b"fill=1" => Said::Fill(true),
                b"fill=0" => Said::Fill(false),
                s => match s.strip_prefix(b"image=").map(std::str::from_utf8) {
                    Some(Ok(p)) => Said::Image(p.to_string()),
                    _ => Said::Other,
                },
            };
            App::Whole(APP_SAYS.len() + end + 2, said)
        }
        None if input.len() < APP_MAX => App::Partial,
        _ => App::No,
    }
}

/// 括号粘贴进来的一段字是不是这台机器上一张图片的路径（把图片文件拖进终端时终端贴的就是它）：只有一个路径（可以带引号、
/// 空格这些用 \ 转义的、前后的空白）、绝对路径或者 ~/ 开头、后缀是 png、jpg、jpeg、gif、webp、文件在、不比 `IMAGE_MAX` 大。
/// 是的话交出路径（展开了 ~、去掉了转义）
pub fn pasted_image(body: &[u8]) -> Option<String> {
    let s = std::str::from_utf8(body).ok()?.trim();
    let s = match (s.strip_prefix('\'').and_then(|x| x.strip_suffix('\'')), s.strip_prefix('"').and_then(|x| x.strip_suffix('"'))) {
        (Some(q), _) | (_, Some(q)) => q.to_string(),
        _ => {
            // 没加引号的：\ 后面的字照字面（终端把空格、括号这些转义了）；没转义的空白说明不止一个路径
            let mut out = String::new();
            let mut it = s.chars();
            while let Some(c) = it.next() {
                match c {
                    '\\' => out.push(it.next()?),
                    c if c.is_whitespace() => return None,
                    c => out.push(c),
                }
            }
            out
        }
    };
    if s.contains('\n') || s.contains('\0') {
        return None;
    }
    let path = match s.strip_prefix("~/") {
        Some(rest) => format!("{}/{rest}", crate::core::base::HOME.as_str()),
        None if s.starts_with('/') => s,
        None => return None,
    };
    let ext = path.rsplit_once('.')?.1.to_ascii_lowercase();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "gif" | "webp") {
        return None;
    }
    let m = std::fs::metadata(&path).ok()?;
    (m.is_file() && m.len() > 0 && m.len() <= super::local::IMAGE_MAX as u64).then_some(path)
}

#[derive(Default)]
pub struct Keys {
    /// 按过前缀了（记着按下去的原样：后面不是断开键时原样补发）
    armed: Option<Vec<u8>>,
    /// 按过前缀以后来了半条序列、界面 App 的一句话只到了一半：等它到齐再看
    partial: Vec<u8>,
    /// 在粘贴的内容里：结尾的标记已经对上了几个字节
    paste: Option<usize>,
    /// 照这个终端排（先按 Ctrl-\ 再按 f 换；界面 App 的 `ESC _ cca;fill=… ESC \` 直接设）：接入端照它告诉宿主（RESIZE 的 `FILL`）
    pub fill: bool,
    /// 贴图片由接入端来（接着别的机器上的会话、能操作时接入端打开）：Ctrl+V 先不送（`ctrl_v`，接入端看这台机器的剪贴板里有没有图片），
    /// 括号粘贴进来的一段是这台机器上的图片文件的路径时不送（`dropped`）。这台机器上的会话用不着：里面的程序自己读得到这台机器的剪贴板、文件
    pub grab: bool,
    /// 界面 App 要贴的图片（`ESC _ cca;image=路径 ESC \`；接入端核对路径）
    pub images: Vec<String>,
    /// 拖进来、贴进来的这台机器上的图片文件（`grab` 时；`pasted_image`）
    pub dropped: Vec<String>,
    /// 按了 Ctrl+V（`grab` 时，按下去的原样）：接入端看剪贴板，有图片就贴图片，没有就把它照原样送过去。这一批后面的按键等它处理完
    /// 再接着认（`feed` 一个空的）
    pub ctrl_v: Option<Vec<u8>>,
    /// 括号粘贴进来、还没完的那一段（`grab` 时攒着看是不是图片的路径）
    held: Option<Vec<u8>>,
    /// 按键送不到会话里的程序（只看的、重新接上的那一阵）：Ctrl+C 是退出，不送（接入端照现在的状态设）
    pub ctrl_c_quits: bool,
    /// `feed` 交出的“要断开”是按了 Ctrl+C（`ctrl_c_quits` 时）：接入端照它用退出码 70，界面 App 照它关掉终端
    pub quit: bool,
}

impl Keys {
    /// 这一批按键里要送给会话的写进 out；true：要断开
    pub fn feed(&mut self, input: &[u8], out: &mut Vec<u8>) -> bool {
        let joined;
        let input = if self.partial.is_empty() {
            input
        } else {
            joined = [std::mem::take(&mut self.partial).as_slice(), input].concat();
            joined.as_slice()
        };
        let mut i = 0;
        while i < input.len() {
            let rest = &input[i..];
            if let Some(matched) = self.paste {
                // 粘贴的内容原样过去，到结尾的标记为止；攒着看是不是图片路径的，到结尾再定
                let b = rest[0];
                match self.held.as_mut() {
                    Some(h) => h.push(b),
                    None => out.push(b),
                }
                i += 1;
                let matched = if b == PASTE_END[matched] {
                    matched + 1
                } else if b == PASTE_END[0] {
                    1
                } else {
                    0
                };
                self.paste = (matched < PASTE_END.len()).then_some(matched);
                match self.held.take() {
                    Some(h) if self.paste.is_none() => match pasted_image(&h[..h.len() - PASTE_END.len()]) {
                        Some(p) => self.dropped.push(p),
                        None => {
                            out.extend_from_slice(PASTE_START);
                            out.extend_from_slice(&h);
                        }
                    },
                    Some(h) if h.len() > PASTE_HOLD => {
                        out.extend_from_slice(PASTE_START);
                        out.extend_from_slice(&h);
                    }
                    h => self.held = h,
                }
                continue;
            }
            // 贴图片由接入端来时：括号粘贴的开头只到了一半（ESC [ 以后），等下一批到齐再看（拖进来的图片路径要整段认）
            if self.grab && rest.len() >= 2 && rest.len() < PASTE_START.len() && PASTE_START.starts_with(rest) {
                self.partial = rest.to_vec();
                return false;
            }
            if rest.starts_with(PASTE_START) {
                out.extend(self.armed.take().unwrap_or_default());
                if self.grab {
                    self.held = Some(Vec::new());
                } else {
                    out.extend_from_slice(PASTE_START);
                }
                i += PASTE_START.len();
                self.paste = Some(0);
                continue;
            }
            // 界面 App 说的话：整条拿掉（按过的前缀照样等着下一个键）；只到了一半的等下一批
            match app_at(rest) {
                App::Whole(len, said) => {
                    match said {
                        Said::Fill(on) => self.fill = on,
                        Said::Image(p) => self.images.push(p),
                        Said::Other => {}
                    }
                    i += len;
                    continue;
                }
                App::Partial => {
                    self.partial = rest.to_vec();
                    return false;
                }
                App::No => {}
            }
            let key = match key_at(rest) {
                Ok(key) => key,
                Err(()) if self.armed.is_some() => {
                    self.partial = rest.to_vec();
                    return false;
                }
                Err(()) => None,
            };
            let tok = &rest[..key.as_ref().map_or(1, |k| k.len)];
            let (prefix, detach, fill, release) = match &key {
                Some(k) => {
                    let down = !k.released();
                    (k.is_prefix() && down, k.is_detach() && down, k.is_fill() && down, k.is_prefix() && !down)
                }
                None => (tok[0] == 0x1c, matches!(tok[0], b'd' | b'D' | b'.'), matches!(tok[0], b'f' | b'F'), false),
            };
            // 按键送不到程序时的 Ctrl+C：退出（按过前缀也是）
            let ctrl_c = match &key {
                Some(k) => k.is_ctrl_c() && !k.released(),
                None => tok[0] == 0x03,
            };
            if ctrl_c && self.ctrl_c_quits {
                self.quit = true;
                return true;
            }
            // Ctrl+V（没按前缀时）：先停在这里，等接入端看完剪贴板
            let paste_key = match &key {
                Some(k) => k.code == 118 && k.bits() == CTRL && !k.released(),
                None => tok[0] == 0x16,
            };
            if paste_key && self.grab && self.armed.is_none() {
                self.ctrl_v = Some(tok.to_vec());
                self.partial = rest[tok.len()..].to_vec();
                return false;
            }
            match self.armed.take() {
                Some(held) if release => self.armed = Some(held), // 前缀松开了：不算一个键
                Some(_) if detach => return true,
                Some(_) if fill => self.fill = !self.fill,
                Some(held) if prefix => out.extend_from_slice(&held), // 连按两次：给会话一个
                Some(held) => {
                    out.extend_from_slice(&held);
                    out.extend_from_slice(tok);
                }
                None if prefix => self.armed = Some(tok.to_vec()),
                None => out.extend_from_slice(tok),
            }
            i += tok.len();
        }
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn feed(keys: &mut Keys, input: &[u8]) -> (Vec<u8>, bool) {
        let mut out = Vec::new();
        let detach = keys.feed(input, &mut out);
        (out, detach)
    }

    /// 一批批喂进去：送给会话的，和有没有断开
    fn run(batches: &[&[u8]]) -> (Vec<u8>, bool) {
        let mut k = Keys::default();
        let mut all = Vec::new();
        for b in batches {
            let (out, detach) = feed(&mut k, b);
            all.extend(out);
            if detach {
                return (all, true);
            }
        }
        (all, false)
    }

    #[test]
    fn plain_bytes() {
        assert_eq!(run(&[b"hello\r"]), (b"hello\r".to_vec(), false));
        // 前缀 + d：断开，前缀不送过去
        assert_eq!(run(&[b"ab\x1c", b"d"]), (b"ab".to_vec(), true));
        assert_eq!(run(&[b"x\x1c."]), (b"x".to_vec(), true));
        assert_eq!(run(&[b"\x1cD"]), (b"".to_vec(), true));
        // 连按两次：给会话一个
        assert_eq!(run(&[b"\x1c\x1cz"]), (b"\x1cz".to_vec(), false));
        // 前缀后面是别的键：两个都照发；不在前缀后面的 d 就是 d
        assert_eq!(run(&[b"\x1c", b"q", b"d"]), (b"\x1cqd".to_vec(), false));
        // 别的序列原样过去（方向键、功能键、鼠标）
        let other = b"\x1b[A\x1b[1;5C\x1bOP\x1b[<0;10;5M\x1b[15~\x1b";
        assert_eq!(run(&[other]), (other.to_vec(), false));
        // 前缀后面跟着方向键：都照发
        assert_eq!(run(&[b"\x1c\x1b[A"]), (b"\x1c\x1b[A".to_vec(), false));
    }

    #[test]
    fn kitty_and_modify_other_keys() {
        // kitty 键盘协议下的 Ctrl-\ 和 d
        assert_eq!(run(&[b"\x1b[92;5u", b"\x1b[100u"]), (b"".to_vec(), true));
        assert_eq!(run(&[b"\x1b[92;5u", b"d"]), (b"".to_vec(), true));
        assert_eq!(run(&[b"\x1b[92;5u\x1b[100;1u"]), (b"".to_vec(), true));
        assert_eq!(run(&[b"\x1b[92;5u\x1b[100;;100u"]), (b"".to_vec(), true), "带着文字那一项的");
        assert_eq!(run(&[b"\x1b[92;5u\x1b[100;2u"]), (b"".to_vec(), true), "Shift-d");
        assert_eq!(run(&[b"\x1b[92;5u\x1b[46u"]), (b"".to_vec(), true));
        // 开了“报松开”：前缀松开不打断；松开的 d 不算
        assert_eq!(run(&[b"\x1b[92;5:1u", b"\x1b[92;5:3u", b"\x1b[100;1:1u"]), (b"".to_vec(), true));
        // 大写锁定、数字锁定开着
        assert_eq!(run(&[b"\x1b[92;69u", b"\x1b[100;65u"]), (b"".to_vec(), true));
        assert_eq!(run(&[b"\x1b[92;133u\x1b[100;129u"]), (b"".to_vec(), true));
        // modifyOtherKeys
        assert_eq!(run(&[b"\x1b[27;5;92~", b"d"]), (b"".to_vec(), true));
        // 连按两次：给会话一个（按下的那条）
        assert_eq!(run(&[b"\x1b[92;5u\x1b[92;5u"]), (b"\x1b[92;5u".to_vec(), false));
        // 别的键：前缀照发
        assert_eq!(run(&[b"\x1b[92;5u\x1b[A"]), (b"\x1b[92;5u\x1b[A".to_vec(), false));
        assert_eq!(run(&[b"\x1b[92;5u\x1b[97u"]), (b"\x1b[92;5u\x1b[97u".to_vec(), false));
        // 不是 Ctrl 的 \（Alt-\、Ctrl-Shift-\）、带 Ctrl 的 d：都不是
        assert_eq!(run(&[b"\x1b[92;3u", b"d"]), (b"\x1b[92;3ud".to_vec(), false));
        assert_eq!(run(&[b"\x1b[92;6u", b"d"]), (b"\x1b[92;6ud".to_vec(), false));
        assert_eq!(run(&[b"\x1b[92;5u\x1b[100;5u"]), (b"\x1b[92;5u\x1b[100;5u".to_vec(), false));
    }

    #[test]
    fn a_key_split_across_reads() {
        // 前缀后面的 d 分两次到：等它到齐
        assert_eq!(run(&[b"\x1b[92;5u", b"\x1b[10", b"0u"]), (b"".to_vec(), true));
        assert_eq!(run(&[b"\x1c\x1b[", b"100;1u"]), (b"".to_vec(), true));
        // 到齐了不是断开键：一个字节都不少
        assert_eq!(run(&[b"\x1c\x1b[1", b";5C", b"z"]), (b"\x1c\x1b[1;5Cz".to_vec(), false));
        // 没按过前缀时不等：半条序列照常马上送过去
        let mut k = Keys::default();
        assert_eq!(feed(&mut k, b"\x1b[1"), (b"\x1b[1".to_vec(), false));
        assert_eq!(feed(&mut k, b";5C"), (b";5C".to_vec(), false));
        // 单独一个 Esc 键不等
        assert_eq!(run(&[b"\x1c", b"\x1b", b"x"]), (b"\x1c\x1bx".to_vec(), false));
    }

    #[test]
    fn pasted_text_is_never_the_gesture() {
        // 粘贴的内容里碰巧有 Ctrl-\ 和 d：原样过去，不断开
        let paste = b"\x1b[200~line one\x1cd line two\x1b[92;5u\x1b[100u\x1b[201~";
        assert_eq!(run(&[paste]), (paste.to_vec(), false));
        // 结尾的标记分几次到；粘贴完了手势照常
        assert_eq!(run(&[b"\x1b[200~a\x1cd\x1b[2", b"01", b"~", b"\x1cd"]), (b"\x1b[200~a\x1cd\x1b[201~".to_vec(), true));
        // 内容里有半个结尾的标记
        assert_eq!(run(&[b"\x1b[200~\x1b[20\x1b[201~\x1c", b"x"]), (b"\x1b[200~\x1b[20\x1b[201~\x1cx".to_vec(), false));
        // 按了前缀以后粘贴：前缀照发
        assert_eq!(run(&[b"\x1c\x1b[200~d\x1b[201~"]), (b"\x1c\x1b[200~d\x1b[201~".to_vec(), false));
    }

    #[test]
    fn ctrl_c_quits_only_when_keys_cannot_reach() {
        // 平常（能操作、接着）：Ctrl+C 照常送给程序
        assert_eq!(run(&[b"a\x03b"]), (b"a\x03b".to_vec(), false));
        assert_eq!(run(&[b"\x1b[99;5u"]), (b"\x1b[99;5u".to_vec(), false));
        // 按键送不到程序时：Ctrl+C 是退出，几种写法都认（开了“报松开”的按下、大写锁定开着的）；前面的照常交出去
        for c in [&b"\x03"[..], b"\x1b[99;5u", b"\x1b[99;5:1u", b"\x1b[99;69u", b"\x1b[27;5;99~"] {
            let mut k = Keys { ctrl_c_quits: true, ..Keys::default() };
            let mut out = Vec::new();
            assert!(k.feed(&[b"x", c].concat(), &mut out), "{c:?}");
            assert!(k.quit, "{c:?}");
            assert_eq!(out, b"x");
        }
        // 不是 Ctrl+C 的：Ctrl+Shift+C、Alt+C、松开的那条、粘贴进来的 0x03、c 本身
        for c in [&b"\x1b[99;6u"[..], b"\x1b[99;3u", b"\x1b[99;5:3u", b"\x1b[200~\x03\x1b[201~", b"c"] {
            let mut k = Keys { ctrl_c_quits: true, ..Keys::default() };
            assert!(!k.feed(c, &mut Vec::new()), "{c:?}");
            assert!(!k.quit, "{c:?}");
        }
        // 分两次到的也认；按过前缀以后也是退出；断开的键照旧是断开（不算 quit）
        let mut k = Keys { ctrl_c_quits: true, ..Keys::default() };
        assert!(!k.feed(b"\x1c\x1b[99", &mut Vec::new()));
        assert!(k.feed(b";5u", &mut Vec::new()) && k.quit);
        let mut k = Keys { ctrl_c_quits: true, ..Keys::default() };
        assert!(k.feed(b"\x1c\x03", &mut Vec::new()) && k.quit);
        let mut k = Keys { ctrl_c_quits: true, ..Keys::default() };
        assert!(k.feed(b"\x1cd", &mut Vec::new()) && !k.quit);
    }

    /// 一批批喂进去：送给会话的、最后要不要照这个终端排
    fn fill_after(batches: &[&[u8]]) -> (Vec<u8>, bool) {
        let mut k = Keys::default();
        let mut all = Vec::new();
        for b in batches {
            assert!(!k.feed(b, &mut all), "不该断开");
        }
        (all, k.fill)
    }

    #[test]
    fn fill_by_the_gesture_and_by_the_app() {
        // 先按 Ctrl-\ 再按 f：换一下，两个键都不送过去；再按一次换回来
        assert_eq!(fill_after(&[b"a\x1cfb"]), (b"ab".to_vec(), true));
        assert_eq!(fill_after(&[b"\x1cf", b"\x1cF"]), (b"".to_vec(), false));
        assert_eq!(fill_after(&[b"\x1b[92;5u\x1b[102u"]), (b"".to_vec(), true), "kitty 键盘协议");
        assert_eq!(fill_after(&[b"\x1b[27;5;92~f"]), (b"".to_vec(), true), "modifyOtherKeys");
        assert_eq!(fill_after(&[b"\x1b[92;5u\x1b[102;5u"]), (b"\x1b[92;5u\x1b[102;5u".to_vec(), false), "带 Ctrl 的 f 不是");
        // 不在前缀后面的 f 就是 f
        assert_eq!(fill_after(&[b"if\r"]), (b"if\r".to_vec(), false));
        // App 说的：整条拿掉，前后的字照送
        assert_eq!(fill_after(&[b"x\x1b_cca;fill=1\x1b\\y"]), (b"xy".to_vec(), true));
        assert_eq!(fill_after(&[b"\x1b_cca;fill=1\x1b\\", b"\x1b_cca;fill=0\x1b\\"]), (b"".to_vec(), false));
        // 分几次到：等到齐；不认识的说法也不送过去、不改
        assert_eq!(fill_after(&[b"\x1b_c", b"ca;fill=1\x1b", b"\\z"]), (b"z".to_vec(), true));
        assert_eq!(fill_after(&[b"\x1b_cca;zoom=2\x1b\\q"]), (b"q".to_vec(), false));
        // 别的 APC（kitty 图形协议的回话）、单独的 Esc、Alt-_ 照常马上送
        assert_eq!(fill_after(&[b"\x1b_Gi=1;OK\x1b\\"]), (b"\x1b_Gi=1;OK\x1b\\".to_vec(), false));
        let mut k = Keys::default();
        let mut out = Vec::new();
        k.feed(b"\x1b", &mut out);
        k.feed(b"\x1b_", &mut out);
        assert_eq!(out, b"\x1b\x1b_");
        // 太长、没有结尾的：不是它，原样送
        let long = [&b"\x1b_cca;"[..], &[b'x'; APP_MAX + 6]].concat();
        assert_eq!(fill_after(&[&long]), (long.clone(), false));
        // 粘贴的内容里的：原样过去
        let pasted = b"\x1b[200~\x1b_cca;fill=1\x1b\\\x1b[201~";
        assert_eq!(fill_after(&[pasted]), (pasted.to_vec(), false));
        // 按了前缀以后 App 说了一句：前缀照样等着下一个键
        assert_eq!(run(&[b"\x1c\x1b_cca;fill=1\x1b\\", b"d"]), (b"".to_vec(), true));
    }

    #[test]
    fn images_from_the_app() {
        let mut k = Keys::default();
        let mut out = Vec::new();
        let path = "/var/folders/ab/T/cca-paste/3F2A-11.png";
        k.feed(format!("a\x1b_cca;image={path}\x1b\\b").as_bytes(), &mut out);
        assert_eq!((out.as_slice(), k.images.as_slice()), (&b"ab"[..], &[path.to_string()][..]), "整条拿掉，路径交给接入端");
        // 分几次到、路径长：等到齐
        let mut k = Keys::default();
        let long = format!("/{}/cca-paste/x.png", "d".repeat(300));
        let said = format!("\x1b_cca;image={long}\x1b\\");
        let (a, b) = said.as_bytes().split_at(200);
        let mut out = Vec::new();
        k.feed(a, &mut out);
        k.feed(b, &mut out);
        assert_eq!((out.len(), k.images.len()), (0, 1));
    }

    /// 接着别的机器上的会话（grab）：Ctrl+V 停下来等接入端看剪贴板，后面的按键留着；这台机器上的照常送
    #[test]
    fn ctrl_v_waits_for_the_clipboard() {
        let mut k = Keys { grab: true, ..Keys::default() };
        let mut out = Vec::new();
        k.feed(b"ab\x16cd", &mut out);
        assert_eq!((out.as_slice(), k.ctrl_v.as_deref()), (&b"ab"[..], Some(&b"\x16"[..])));
        k.ctrl_v = None;
        k.feed(b"", &mut out);
        assert_eq!(out, b"abcd", "剩下的接着认");
        for (keys, what) in
            [(&b"\x1b[118;5u"[..], "kitty"), (b"\x1b[27;5;118~", "modifyOtherKeys"), (b"\x1b[118;69u", "大写锁定开着")]
        {
            let mut k = Keys { grab: true, ..Keys::default() };
            let mut out = Vec::new();
            k.feed(keys, &mut out);
            assert_eq!((out.len(), k.ctrl_v.as_deref()), (0, Some(keys)), "{what}");
        }
        // 松开的、带 Shift 的、按了前缀以后的、粘贴里的：不是
        for keys in [&b"\x1b[118;5:3u"[..], b"\x1b[118;6u", b"\x1c\x16", b"\x1b[200~\x16\x1b[201~"] {
            let mut k = Keys { grab: true, ..Keys::default() };
            let mut out = Vec::new();
            k.feed(keys, &mut out);
            assert!(k.ctrl_v.is_none(), "{keys:?}");
        }
        // 这台机器上的会话：照常送
        assert_eq!(run(&[b"a\x16b"]), (b"a\x16b".to_vec(), false));
    }

    /// 接着别的机器上的会话：括号粘贴进来的是这台机器上一张图片的路径（拖进终端的）时交给接入端，不送；别的照原样送
    #[test]
    fn dropped_image_files() {
        let dir = crate::py::path::join(&crate::py::fs::gettempdir(), &format!("ccak-{}", crate::py::rand::token_hex(4)));
        std::fs::create_dir(&dir).unwrap();
        let img = format!("{dir}/Screen Shot (1).PNG");
        std::fs::write(&img, b"\x89PNG\r\n\x1a\n....").unwrap();
        let escaped = img.replace(' ', "\\ ").replace('(', "\\(").replace(')', "\\)");
        for pasted in [format!("{escaped} "), format!("'{img}'"), format!("\"{img}\"\n")] {
            let mut k = Keys { grab: true, ..Keys::default() };
            let mut out = Vec::new();
            k.feed(format!("x\x1b[200~{pasted}\x1b[201~y").as_bytes(), &mut out);
            assert_eq!((out.as_slice(), k.dropped.as_slice()), (&b"xy"[..], &[img.clone()][..]), "{pasted:?}");
        }
        // 分几次到也认
        let mut k = Keys { grab: true, ..Keys::default() };
        let mut out = Vec::new();
        let all = format!("\x1b[200~{escaped}\x1b[201~");
        for part in all.as_bytes().chunks(5) {
            k.feed(part, &mut out);
        }
        assert_eq!((out.len(), k.dropped.len()), (0, 1));
        // 不是图片、不在、不止一个、相对路径、太长的：原样送
        let txt = format!("{dir}/a.txt");
        std::fs::write(&txt, b"hi").unwrap();
        let long = "x".repeat(PASTE_HOLD + 10);
        for pasted in [txt.clone(), format!("{dir}/nope.png"), format!("{escaped} {escaped}"), "a.png".into(), long, "hello".into()]
        {
            let mut k = Keys { grab: true, ..Keys::default() };
            let mut out = Vec::new();
            let raw = format!("\x1b[200~{pasted}\x1b[201~");
            k.feed(raw.as_bytes(), &mut out);
            assert_eq!((out, k.dropped.len()), (raw.into_bytes(), 0));
        }
        // 这台机器上的会话（不 grab）：图片的路径也原样送（里面的程序自己读得到）
        let raw = format!("\x1b[200~{escaped}\x1b[201~");
        assert_eq!(run(&[raw.as_bytes()]), (raw.clone().into_bytes(), false));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
