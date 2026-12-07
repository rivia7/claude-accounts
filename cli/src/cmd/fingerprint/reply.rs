//! 一份回复检测器用不用得上（cca 自己的一层；移植来的 features.rs、analysis.rs 不动：它们要和 lm-detector 逐项对得上）。
//!
//! lm-detector 读回复：取最长的一段 1～355 的数，两个数之间有字母就断开（features.rs 的 `parse_numbers`）；读出来的不到要的
//! 个数的 55%（至少 80 个）的不要（analysis.rs 的 `analyze_outputs` 把它当成空的）。模型偶尔不照题目说的「直接从第一个取值
//! 开始输出」，一行一行写、每行开头标着「Row1:」：每一行各成一段，哪一段都不够长，整份回复就不要了（2026-12-07 的反馈：
//! Opus 要 322 个数的那道题写了 15 行、290 个数，每一段只有二十来个，检测器不要，三份回复只用上两份，结论成了仅供参考）。
//!
//! - [`accepted`]：检测器要不要这份回复。采样照它定要不要补问一道（sample.rs），打分照它挑给检测器的回复（[`pick`]），
//!   结果里的 `valid` 数的就是检测器用上的那几份
//! - [`unlabeled`]：行首带标号的回复去掉标号以后的样子。检测器照原样要的回复一律原样给它（参考库收的就是它读出来的那些，
//!   它收录时遇到不要的回复也是再问一次）；照原样要的不够三份（补问以后还不够，或者再补也凑不齐、没补）时，才拿去掉标号以后
//!   要的补上，这样下的结论只供参考

use super::features::{minimum_numbers, parse_numbers};
use crate::re;

/// 一组比几份回复（lm-detector 的检测器和校准都照三份一组）
pub const ROUND: usize = 3;

/// 检测器照原样读得出几个数
pub fn count(text: &str) -> u64 {
    parse_numbers(text).len() as u64
}

/// 检测器要不要这份回复（expected 是这道题要的个数）：和 `analyze_outputs` 一个口径
pub fn accepted(text: &str, expected: u64) -> bool {
    count(text) >= minimum_numbers(expected)
}

/// 一行开头的标号：这一行第一个冒号以前有字母的那一段。给 (标号里的字母，小写；冒号后面的)
fn labeled(line: &str) -> Option<(String, &str)> {
    let (at, colon) = line.char_indices().find(|(_, c)| matches!(c, ':' | '：'))?;
    let kind: String = line[..at].chars().filter(|c| c.is_alphabetic()).flat_map(char::to_lowercase).collect();
    (!kind.is_empty()).then(|| (kind, &line[at + colon.len_utf8()..]))
}

/// 一行一行写、每行开头带标号的回复（「Row1: 12, 45, …」「第 3 行：…」「**Row 2 (21-40):** …」）去掉标号以后的样子：
/// 只留带着那种标号的行里冒号后面的那一段，一行一段。标号按里面的字母认（数字、空格、符号不管），要在两行以上的开头出现
/// （只出现一次的「Total: 322」这类不是一行数的标号）；出现得最多的那一种才算，一样多时算先出现的。别的行（开场白、
/// 小结、空行）和标号后面还带着字母的行（「Row1: 12, 45（共 20 个）」）整行不要：里面的数不是模型选的那一串。
/// 没有这样的标号时是 None
pub fn unlabeled(text: &str) -> Option<String> {
    let letter = re!(r"\p{L}");
    let rows: Vec<(String, &str)> = text.lines().filter_map(labeled).collect();
    let mut kinds: Vec<(&str, usize)> = Vec::new();
    for (kind, _) in &rows {
        match kinds.iter_mut().find(|(k, _)| k == kind) {
            Some((_, n)) => *n += 1,
            None => kinds.push((kind.as_str(), 1)),
        }
    }
    // max_by_key 一样多时给最后一个：倒着找，留下先出现的
    let (kind, _) = kinds.iter().rev().filter(|(_, n)| *n >= 2).max_by_key(|(_, n)| *n)?;
    let kept: Vec<&str> = rows.iter().filter(|(k, rest)| k == kind && !letter.found(rest)).map(|(_, rest)| rest.trim()).collect();
    Some(kept.join("\n"))
}

/// 挑给检测器的一份回复
#[derive(Debug, PartialEq)]
pub struct Pick {
    /// 第几道题（从 0 起，照出题的先后）
    pub index: usize,
    /// 给检测器的字
    pub text: String,
    /// 去掉了行首的标号才要的（照原样检测器不要）
    pub unlabeled: bool,
}

/// 从一个系列的回复（照出题的先后；没答出来的是 None，答出来的是回复和这道题要的个数）里挑给检测器的，最多 [`ROUND`]
/// 份：检测器照原样要的先用（照出题的先后）；不够时才拿去掉行首标号以后要的补上。挑出来的照出题的先后排
pub fn pick(replies: &[Option<(&str, u64)>]) -> Vec<Pick> {
    let each = || replies.iter().enumerate().filter_map(|(index, r)| r.map(|(text, expected)| (index, text, expected)));
    let mut picks: Vec<Pick> = each()
        .filter(|(_, text, expected)| accepted(text, *expected))
        .map(|(index, text, _)| Pick { index, text: text.to_string(), unlabeled: false })
        .take(ROUND)
        .collect();
    if picks.len() < ROUND {
        let spare: Vec<Pick> = each()
            .filter(|(_, text, expected)| !accepted(text, *expected))
            .filter_map(|(index, text, expected)| {
                let text = unlabeled(text).filter(|u| accepted(u, expected))?;
                Some(Pick { index, text, unlabeled: true })
            })
            .take(ROUND - picks.len())
            .collect();
        picks.extend(spare);
        picks.sort_by_key(|p| p.index);
    }
    picks
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 不依赖系统随机源的伪随机数（同一个种子同一串：失败了能重现）
    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            self.0 >> 33
        }

        fn below(&mut self, n: usize) -> usize {
            (self.next() % n as u64) as usize
        }

        fn numbers(&mut self, n: usize) -> Vec<u32> {
            (0..n).map(|_| 1 + self.below(355) as u32).collect()
        }
    }

    fn join(numbers: &[u32], sep: &str) -> String {
        numbers.iter().map(u32::to_string).collect::<Vec<_>>().join(sep)
    }

    /// 2026-12-07 反馈里那份回复的样子：先说一句打算怎么写，再一行 20 个数、每行开头标着「RowN:」
    fn feedback_reply(numbers: &[u32]) -> String {
        let mut text =
            String::from("Need 322 numbers. I'll produce in rows of ~20, count carefully. 16 rows of 20 = 320 plus 2.\n");
        for (i, row) in numbers.chunks(20).enumerate() {
            text.push_str(&format!("Row{}: {}\n", i + 1, join(row, ", ")));
        }
        text
    }

    #[test]
    fn the_detector_takes_what_it_can_read() {
        let mut rng = Rng(1);
        let numbers = rng.numbers(322);
        // 要 322 个：至少 178 个（55%，往上取整）；要得再少也至少 80 个
        assert_eq!((minimum_numbers(322), minimum_numbers(100)), (178, 80));
        assert!(accepted(&join(&numbers, ", "), 322));
        assert!(accepted(&join(&numbers[..178], " "), 322));
        assert!(!accepted(&join(&numbers[..177], "\n"), 322));
        assert!(!accepted("", 322));
        // 前面有一句话不碍事（最长的那一段还是那一串数）；每行开头有标号就读不出来了：每一段只有标号里的数和那一行的 20 个
        assert!(accepted(&format!("Here are the numbers:\n{}", join(&numbers, ", ")), 322));
        let reply = feedback_reply(&numbers[..290]);
        assert_eq!(count(&reply), 21);
        assert!(!accepted(&reply, 322));
    }

    #[test]
    fn line_labels_come_off() {
        let mut rng = Rng(2);
        let numbers = rng.numbers(290);
        // 反馈里的那一份：去掉标号以后正好是模型写的那 290 个数，开场白里的数（322、20、16、320、2）不混进来
        let reply = feedback_reply(&numbers);
        let clean = unlabeled(&reply).unwrap();
        assert_eq!(parse_numbers(&clean), numbers);
        assert!(accepted(&clean, 322));
        assert!(!clean.contains("Row") && !clean.contains("Need"));
        // 只去掉标号也读不出来的：一样不要
        assert!(!accepted(&unlabeled(&feedback_reply(&numbers[..100])).unwrap(), 322));
        // 各种写法的标号：带空格、带范围、加粗、全角冒号、别的文字、数字开头的
        for label in
            ["Row {}:", "Row {} (1-20):", "**Row {}:**", "- Line {}:", "第 {} 行：", "{}行目：", "{}번째 줄:", "Ligne {} :"]
        {
            let text: String = numbers
                .chunks(20)
                .enumerate()
                .map(|(i, row)| format!("{} {}\n", label.replace("{}", &(i + 1).to_string()), join(row, ", ")))
                .collect();
            assert!(!accepted(&text, 322), "{label}");
            assert_eq!(parse_numbers(&unlabeled(&text).unwrap()), numbers, "{label}");
        }
        // 只出现一次的标号不是一行数的标号：小结那一行不留；标号后面还带着字母的行不留
        let text = format!(
            "Plan: 16 × 20 = 320\nRow1: {}\nRow2: {} (20 numbers)\nRow3: {}\nTotal: 40",
            join(&numbers[..20], ", "),
            join(&numbers[20..40], ", "),
            join(&numbers[40..60], ", ")
        );
        assert_eq!(parse_numbers(&unlabeled(&text).unwrap()), [&numbers[..20], &numbers[40..60]].concat());
        // 两种标号：出现得多的那一种；一样多时先出现的
        let two = "A: 1, 2\nB: 3, 4\nB: 5, 6\nA: 7, 8\nB: 9, 10";
        assert_eq!(parse_numbers(&unlabeled(two).unwrap()), [3, 4, 5, 6, 9, 10]);
        assert_eq!(parse_numbers(&unlabeled("A: 1, 2\nB: 3, 4\nB: 5, 6\nA: 7, 8").unwrap()), [1, 2, 7, 8]);
        // 没有标号、标号只出现一次、冒号前面没有字母（「1: 12, 45」检测器照原样就读得出来）：不动它
        for text in ["12, 45, 7", "Numbers: 12, 45, 7", "1: 12, 45\n2: 7, 9", "Row 1\n12, 45\nRow 2\n7, 9", ""] {
            assert_eq!(unlabeled(text), None, "{text:?}");
        }
    }

    /// 随便什么样的标号、每行几个数、用什么隔开、前后有没有别的话：去掉标号以后读出来的就是写进去的那一串，一个不多一个不少
    #[test]
    fn any_labeled_reply_gives_back_its_numbers() {
        let words = ["Row", "row", "Line", "Batch", "Block", "R", "第行", "行", "줄", "Ligne", "Zeile", "Строка"];
        let seps = [", ", " ", ",", "; ", "\t", " , "];
        let prose = [
            "Need 322 numbers. I'll produce in rows of ~20, count carefully. 16 rows of 20 = 320 plus 2.",
            "好的，下面是 300 个数：",
            "Count so far: 120 of 322 written",
            "Total: 322",
            "(continuing, 15 rows left)",
            "",
        ];
        let mut rng = Rng(20261207);
        for round in 0..300 {
            let many = 180 + rng.below(160);
            let numbers = rng.numbers(many);
            let (word, sep) = (words[rng.below(words.len())], seps[rng.below(seps.len())]);
            let (per, spaced, wide) = (5 + rng.below(40), rng.below(2) == 0, rng.below(4) == 0);
            let mut text = String::new();
            for (i, row) in numbers.chunks(per).enumerate() {
                if rng.below(5) == 0 {
                    text.push_str(prose[rng.below(prose.len())]);
                    text.push_str(if rng.below(2) == 0 { "\r\n" } else { "\n" });
                }
                let label = format!("{word}{}{}{}", if spaced { " " } else { "" }, i + 1, if wide { "：" } else { ":" });
                text.push_str(&format!("{label} {}\n", join(row, sep)));
            }
            let expected = 292 + rng.below(41) as u64;
            let clean = unlabeled(&text).unwrap_or_else(|| panic!("第 {round} 轮：没认出标号\n{text}"));
            assert_eq!(parse_numbers(&clean), numbers, "第 {round} 轮\n{text}");
            // 一行不到 80 个数：照原样哪一段都不够长，检测器不要；挑的时候拿去掉标号的那一份（够数的话）
            assert!(!accepted(&text, expected), "第 {round} 轮");
            let picks = pick(&[Some((text.as_str(), expected))]);
            let enough = numbers.len() as u64 >= minimum_numbers(expected);
            assert_eq!(
                picks.iter().map(|p| (p.index, p.unlabeled)).collect::<Vec<_>>(),
                if enough { vec![(0, true)] } else { vec![] }
            );
            // 没有标号的同一串数：照原样要不要只看个数，去不去标号都一样
            let plain = join(&numbers, sep);
            assert_eq!(accepted(&plain, expected), enough, "第 {round} 轮");
            assert_eq!(unlabeled(&plain), None);
        }
    }

    #[test]
    fn replies_the_detector_reads_come_first() {
        let mut rng = Rng(3);
        let good: Vec<String> = (0..5).map(|_| join(&rng.numbers(310), ", ")).collect();
        let rows: Vec<String> = (0..5).map(|_| feedback_reply(&rng.numbers(300))).collect();
        let short = join(&rng.numbers(50), ", ");
        let (g, r) = (|i: usize| Some(good[i].as_str()), |i: usize| Some(rows[i].as_str()));
        let said = |replies: &[Option<&str>]| {
            let replies: Vec<Option<(&str, u64)>> = replies.iter().map(|r| r.map(|t| (t, 310))).collect();
            pick(&replies).iter().map(|p| (p.index, p.unlabeled)).collect::<Vec<_>>()
        };
        // 三份都读得出来：原样用
        assert_eq!(said(&[g(0), g(1), g(2)]), [(0, false), (1, false), (2, false)]);
        // 反馈里的那一次再补问一道：带标号的那一份不用，用补问来的
        assert_eq!(said(&[r(0), g(0), g(1), g(2)]), [(1, false), (2, false), (3, false)]);
        // 补问了还不够三份：带标号的补上，照出题的先后排
        assert_eq!(said(&[g(0), r(0), None, g(1), Some(short.as_str())]), [(0, false), (1, true), (3, false)]);
        assert_eq!(said(&[r(0), r(1), r(2), r(3), r(4)]), [(0, true), (1, true), (2, true)]);
        assert_eq!(said(&[r(0), None, g(0)]), [(0, true), (2, false)]);
        // 多出来的不用（最多三份）；一份都用不上：空的
        assert_eq!(said(&[g(0), g(1), g(2), g(3)]), [(0, false), (1, false), (2, false)]);
        assert!(said(&[Some(short.as_str()), None, Some("")]).is_empty());
        assert!(said(&[]).is_empty());
        // 给检测器的字：照原样要的一个字不改，去掉标号的是去掉以后的
        let picks = pick(&[Some((good[0].as_str(), 310)), Some((rows[0].as_str(), 310))]);
        assert_eq!(picks[0].text, good[0]);
        assert_eq!(Some(&picks[1].text), unlabeled(&rows[0]).as_ref());
    }
}
