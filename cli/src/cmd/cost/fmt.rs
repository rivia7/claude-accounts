//! 金额、token 数的写法，照 Mac App 的 `Texts.money`、`Texts.tokens`、`Texts.costTokens`（macos/Sources/CcaKit/Model/CostTexts.swift）：
//! 终端、Mac、iPhone 上看到的是同一种写法。状态栏里 cca 的那一段（`segment`、上下文的 `context`，meter/claude.rs；前面模型检测的提醒
//! `suspect_note`、`with_note`）、会话结束时终端里那一句（`end_line`，meter/end.rs）也在这里。只算字，不读文件

/// 四种 token 的个数（会话记录、cost-state 里的那几项）
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tokens {
    pub input: i64,
    pub output: i64,
    pub cache_read: i64,
    pub cache_write: i64,
}

impl Tokens {
    /// 都是 0
    pub fn is_zero(&self) -> bool {
        *self == Tokens::default()
    }

    /// 逐项相减（小于 0 的算 0）
    pub fn minus(&self, o: &Tokens) -> Tokens {
        let d = |a: i64, b: i64| (a - b).max(0);
        Tokens {
            input: d(self.input, o.input),
            output: d(self.output, o.output),
            cache_read: d(self.cache_read, o.cache_read),
            cache_write: d(self.cache_write, o.cache_write),
        }
    }

    /// 逐项相加
    pub fn plus(&self, o: &Tokens) -> Tokens {
        Tokens {
            input: self.input + o.input,
            output: self.output + o.output,
            cache_read: self.cache_read + o.cache_read,
            cache_write: self.cache_write + o.cache_write,
        }
    }
}

/// 金额：0 写 `$0`，不到一分写 `<$0.01`，不到 100 带两位小数（`$12.35`），再大取整、加千分位（`$123`、`$1,235`）
pub fn money(usd: f64) -> String {
    if !usd.is_finite() || usd <= 0.0 {
        return "$0".to_string();
    }
    if usd < 0.01 {
        return "<$0.01".to_string();
    }
    let cents = (usd * 100.0).round();
    if cents < 10000.0 {
        return format!("${:.2}", cents / 100.0);
    }
    format!("${}", grouped(usd.round() as i64))
}

/// 整数加千分位：`1,234,567`
pub fn grouped(n: i64) -> String {
    let digits = n.unsigned_abs().to_string();
    let mut out = String::with_capacity(digits.len() + digits.len() / 3 + 1);
    if n < 0 {
        out.push('-');
    }
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// token 数：不到一千照写，再大写成 `1.2K`、`3.4M`、`1.2B`（100 以上不带小数：`210M`；四舍五入以后到一千的进一级：`1M`，
/// 不写 `1000K`）
pub fn tokens(n: i64) -> String {
    if n < 1000 {
        return n.max(0).to_string();
    }
    let (mut value, mut unit) = (n as f64, "");
    for u in ["K", "M", "B"] {
        if value >= 999.5 {
            value /= 1000.0;
            unit = u;
        }
    }
    let mut s = if value >= 99.95 { format!("{value:.0}") } else { format!("{value:.1}") };
    if s.ends_with(".0") {
        s.truncate(s.len() - 2);
    }
    s + unit
}

/// 几种 token：「输入 120K · 输出 802K · 缓存读 210M · 缓存写 4M」
pub fn token_line(t: &Tokens) -> String {
    format!(
        "输入 {} · 输出 {} · 缓存读 {} · 缓存写 {}",
        tokens(t.input),
        tokens(t.output),
        tokens(t.cache_read),
        tokens(t.cache_write)
    )
}

/// 额度用了多少：四舍五入到整数（`32%`）
pub fn pct(used: f64) -> String {
    format!("{}%", used.max(0.0).round() as i64)
}

/// 上下文：现在的上下文有多长、模型的上限（Claude Code 状态栏 JSON 的 context_window，meter/claude.rs 的 `ctx_of`）
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ctx {
    /// 最近一次请求带上的 token（输入 + 缓存写 + 缓存读）
    pub used: i64,
    /// 这个模型的上下文窗口（1M、200K……），大于 0
    pub window: i64,
}

/// 上下文用了多少：「上下文 312K/1M 31%」。token 数照 `tokens`，百分比是 used / window、四舍五入到整数（同 Claude Code 自己算的
/// context_window.used_percentage）
pub fn context(c: &Ctx) -> String {
    context_at(c, c.used.max(0) as f64 * 100.0 / c.window.max(1) as f64)
}

/// 同 `context`，百分比用给的（Codex 自己算的 used_percentage：扣掉了系统提示那一截，和它底栏的「Context 15% used」一样）
pub fn context_at(c: &Ctx, used_pct: f64) -> String {
    format!("上下文 {}/{} {}", tokens(c.used), tokens(c.window), pct(used_pct))
}

/// 状态栏里 cca 的那一段（Claude Code 每次回复以后刷新一次状态栏）：「本次 $3.42 · 上下文 312K/1M 31% · 5h 32% · 周 41%」。usd 是
/// 这一次启动以来花的（Claude Code 自己算的 total_cost_usd，从这次第一次看到的算起；还不知道是 None），ctx 是现在的上下文（`context`：
/// 还没回复过时没有），five、week 是 5 小时、每周的额度用了百分之几（状态栏 JSON 的 rate_limits：第一次回复以前、没有订阅的会话里
/// 没有）。用户自己的状态栏接在它后面（meter/claude.rs 的 `join`，中间是 `│`）；返回空字符串时只显示用户自己的
pub fn segment(usd: Option<f64>, ctx: Option<Ctx>, five: Option<f64>, week: Option<f64>) -> String {
    segment_with(usd, ctx.map(|c| context(&c)), five, week)
}

/// 同 `segment`，上下文那一项是写好的（`context_at`）
pub fn segment_with(usd: Option<f64>, ctx: Option<String>, five: Option<f64>, week: Option<f64>) -> String {
    // 缺的那一项不写（还没回复过、没有订阅额度时没有 5 小时 / 每周的）；刚开始的 $0 照样写：看得出状态栏在工作。不加颜色
    let parts = [
        usd.map(|u| format!("本次 {}", money(u))),
        ctx,
        five.map(|f| format!("5h {}", pct(f))),
        week.map(|w| format!("周 {}", pct(w))),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// 模型检测的提醒（fingerprint/report.rs 的 `suspected`：上次检测照现在的阈值说是疑似降智的系列）：「Opus 疑似降智」「Fable、Opus 疑似降智」。
/// 和 App 做完检测弹的那一句（「Opus 疑似降智 22%」）一个说法，不带比例：状态栏里没地方说这个百分比是什么，挨着额度的百分比容易看错。
/// 没有疑似降智的系列时是 None
pub fn suspect_note(labels: &[String]) -> Option<String> {
    use crate::cmd::fingerprint::report::verdict_text;
    (!labels.is_empty()).then(|| format!("{} {}", labels.join("、"), verdict_text("downgraded")))
}

/// Claude Code、agy 状态栏里 cca 的那一行：有模型检测的提醒（`suspect_note`）时放在最前面、标成红色（ANSI 的前景色 31，和
/// `cca fingerprint` 的表格里疑似降智一个颜色；用完只换回默认的前景色，工具自己给状态栏加的样式不动；color 是 false 时不加：设了 NO_COLOR），
/// 和后面的那一段（`segment`）用 ` · ` 隔开；没有提醒时就是那一段（和以前一样）
pub fn with_note(note: Option<&str>, seg: &str, color: bool) -> String {
    let Some(n) = note else { return seg.to_string() };
    let n = if color { format!("\x1b[31m{n}\x1b[39m") } else { n.to_string() };
    if seg.is_empty() {
        n
    } else {
        format!("{n} · {seg}")
    }
}

/// 会话结束时终端里那一句（bash 在前面加「本次」）：`$3.42 · 输入 120K · 输出 802K · 缓存读 210M · 缓存写 4M`；
/// token 数不知道时只有金额
pub fn end_line(usd: f64, t: Option<&Tokens>) -> String {
    match t {
        Some(t) => format!("{} · {}", money(usd), token_line(t)),
        None => money(usd),
    }
}

/// 缓存命中率（cca 给的 0～1）：「97.3%」，千分之一往下取（没到 100% 的不写成 100%），同 Mac 的 `CostTexts.costCacheHit`；
/// 没有（这一段没有输入）时是空的
pub fn hit(v: Option<f64>) -> String {
    let Some(v) = v.filter(|v| v.is_finite()) else {
        return String::new();
    };
    let tenths = (v.clamp(0.0, 1.0) * 1000.0 + 1e-6).floor() as i64;
    if tenths % 10 == 0 {
        format!("{}%", tenths / 10)
    } else {
        format!("{}.{}%", tenths / 10, tenths % 10)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 和 Mac App 的 `Texts.money` 一样（CostTexts.swift 的说明里那几个例子，加上边界）
    #[test]
    fn money_like_the_app() {
        for (v, want) in [
            (0.0, "$0"),
            (-1.0, "$0"),
            (f64::NAN, "$0"),
            (0.004, "<$0.01"),
            (0.01, "$0.01"),
            (0.005, "<$0.01"),
            (3.4159, "$3.42"),
            (12.346, "$12.35"),
            (99.994, "$99.99"),
            (99.996, "$100"),
            (123.4, "$123"),
            (1234.5, "$1,235"),
            (1_234_567.0, "$1,234,567"),
        ] {
            assert_eq!(money(v), want, "{v}");
        }
    }

    /// 和 Mac App 的 `Texts.tokens` 一样
    #[test]
    fn tokens_like_the_app() {
        for (n, want) in [
            (-5, "0"),
            (0, "0"),
            (999, "999"),
            (1000, "1K"),
            (1234, "1.2K"),
            (99_949, "99.9K"),
            (99_950, "100K"),
            (120_000, "120K"),
            (999_499, "999K"),
            (999_500, "1M"),
            (3_400_000, "3.4M"),
            (210_000_000, "210M"),
            (1_200_000_000, "1.2B"),
        ] {
            assert_eq!(tokens(n), want, "{n}");
        }
        assert_eq!(grouped(-1234), "-1,234");
        assert_eq!(grouped(999), "999");
        let t = Tokens { input: 120_000, output: 802_000, cache_read: 210_000_000, cache_write: 4_000_000 };
        assert_eq!(token_line(&t), "输入 120K · 输出 802K · 缓存读 210M · 缓存写 4M");
        assert_eq!(end_line(3.42, Some(&t)), "$3.42 · 输入 120K · 输出 802K · 缓存读 210M · 缓存写 4M");
        assert_eq!(end_line(0.004, None), "<$0.01");
        assert_eq!(pct(31.6), "32%");
        assert_eq!(pct(-3.0), "0%");
    }

    /// 和 Mac App 的 `CostTexts.costCacheHit` 一样
    #[test]
    fn hit_like_the_app() {
        for (v, want) in [
            (Some(0.9736), "97.3%"),
            (Some(0.97), "97%"),
            (Some(0.9999), "99.9%"),
            (Some(1.0), "100%"),
            (Some(0.0), "0%"),
            (Some(0.12345), "12.3%"),
            (Some(-0.5), "0%"),
            (Some(1.5), "100%"),
            (Some(f64::NAN), ""),
            (None, ""),
        ] {
            assert_eq!(hit(v), want, "{v:?}");
        }
    }

    #[test]
    fn token_sums() {
        let a = Tokens { input: 10, output: 5, cache_read: 7, cache_write: 1 };
        let b = Tokens { input: 4, output: 9, cache_read: 7, cache_write: 0 };
        assert_eq!(a.minus(&b), Tokens { input: 6, output: 0, cache_read: 0, cache_write: 1 });
        assert_eq!(a.plus(&b), Tokens { input: 14, output: 14, cache_read: 14, cache_write: 1 });
        assert!(Tokens::default().is_zero() && !a.is_zero());
    }

    #[test]
    fn segment_skips_what_is_missing() {
        let ctx = Some(Ctx { used: 312_456, window: 1_000_000 });
        assert_eq!(segment(Some(3.42), ctx, Some(31.6), Some(41.0)), "本次 $3.42 · 上下文 312K/1M 31% · 5h 32% · 周 41%");
        assert_eq!(segment(Some(3.42), None, Some(31.6), Some(41.0)), "本次 $3.42 · 5h 32% · 周 41%");
        assert_eq!(segment(Some(0.0), None, None, None), "本次 $0");
        assert_eq!(segment(None, None, Some(5.0), None), "5h 5%");
        assert_eq!(segment(None, ctx, None, None), "上下文 312K/1M 31%");
        assert_eq!(segment(Some(1.0), None, None, Some(100.4)), "本次 $1.00 · 周 100%");
        assert_eq!(segment(None, None, None, None), "");
    }

    /// 模型检测的提醒在最前面（红的；不上色时只是字），没有时那一段原样
    #[test]
    fn suspect_note_goes_first() {
        let one = suspect_note(&["Opus".to_string()]);
        assert_eq!(one.as_deref(), Some("Opus 疑似降智"));
        let two = suspect_note(&["Fable".to_string(), "Opus".to_string()]);
        assert_eq!(two.as_deref(), Some("Fable、Opus 疑似降智"));
        assert_eq!(suspect_note(&[]), None);
        let seg = segment(Some(3.42), None, Some(31.6), Some(41.0));
        assert_eq!(with_note(one.as_deref(), &seg, true), "\x1b[31mOpus 疑似降智\x1b[39m · 本次 $3.42 · 5h 32% · 周 41%");
        assert_eq!(with_note(two.as_deref(), &seg, false), "Fable、Opus 疑似降智 · 本次 $3.42 · 5h 32% · 周 41%");
        assert_eq!(with_note(one.as_deref(), "", false), "Opus 疑似降智");
        assert_eq!(with_note(None, &seg, true), seg);
        assert_eq!(with_note(None, "", true), "");
    }

    /// 上下文：token 数照 App 的写法，百分比照 Claude Code 的 used_percentage（四舍五入到整数）
    #[test]
    fn context_like_claude_code_counts_it() {
        for (used, window, want) in [
            (312_456, 1_000_000, "上下文 312K/1M 31%"),
            (15_234, 200_000, "上下文 15.2K/200K 8%"),
            (0, 1_000_000, "上下文 0/1M 0%"),
            (4_999, 1_000_000, "上下文 5K/1M 0%"),
            (5_000, 1_000_000, "上下文 5K/1M 1%"),
            (995_000, 1_000_000, "上下文 995K/1M 100%"),
            (180_000, 200_000, "上下文 180K/200K 90%"),
            (-3, 200_000, "上下文 0/200K 0%"),
        ] {
            assert_eq!(context(&Ctx { used, window }), want, "{used} {window}");
        }
    }
}
