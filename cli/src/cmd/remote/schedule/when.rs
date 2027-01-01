//! 定时任务什么时候跑（docs/dev/schedule.md「到点」）：星期几 × 几点几分，都是这台机器的本地时间；也可以隔几周才轮到一次（检查提示词这类，
//! 天天跑说的都是同样几条）。只有两样要算：下一次是什么时候（[`When::next`]），最近一次该跑的是哪一次（[`When::last`]：电脑睡着、关着时
//! 错过的照它补）。夏令时里没有的那个钟点由 C 库归一化（挪到有的那个时间），所以一天里的几个时间都算出来再比先后，不照写的先后

use crate::dict;
use crate::py::obj::{Dict, V};
use crate::py::time::{localtime, mktime, strftime_local, timegm};

/// 一天最多几个时间
pub const TIMES_MAX: usize = 6;
/// 最多隔几周一轮
pub const WEEKS_MAX: u8 = 4;
/// 一周七天都有
const ALL: u8 = 0b111_1111;
const NAMES: [&str; 7] = ["一", "二", "三", "四", "五", "六", "日"];

#[derive(Clone, Debug, PartialEq)]
pub struct When {
    /// 星期几：第 0 位是星期一……第 6 位是星期日，至少有一天
    pub days: u8,
    /// 几点几分（从 0 点起的分钟数）：从早到晚，不重复，1～TIMES_MAX 个
    pub times: Vec<u16>,
    /// 隔几周一轮（1～WEEKS_MAX，1 是每周都跑），轮到的是哪几周（[`week_of`] 除以 weeks 的余数）
    pub weeks: u8,
    pub turn: u8,
}

/// 那一刻在第几周（星期一开始，从 1970 年头一天所在的那一周数起；本地时间）
fn week_of(t: f64) -> i64 {
    let d = localtime(t);
    (timegm(d.year.into(), d.mon.into(), d.mday.into(), 0, 0, 0).div_euclid(86400) + 3).div_euclid(7)
}

impl When {
    /// 每周都跑的；不对的是 None
    pub fn new(days: u8, mut times: Vec<u16>) -> Option<When> {
        times.sort_unstable();
        times.dedup();
        let ok = days & ALL != 0 && days <= ALL && (1..=TIMES_MAX).contains(&times.len()) && times.iter().all(|t| *t < 24 * 60);
        ok.then_some(When { days, times, weeks: 1, turn: 0 })
    }

    /// 改成隔 weeks 周一轮：从 now 以后最早的那一次算起，刚加的不用先等上几周。不对的是 None
    pub fn every(mut self, weeks: u8, now: f64) -> Option<When> {
        if !(1..=WEEKS_MAX).contains(&weeks) {
            return None;
        }
        (self.weeks, self.turn) = (1, 0);
        self.turn = week_of(self.next(now)).rem_euclid(weeks.into()) as u8;
        self.weeks = weeks;
        Some(self)
    }

    /// 从 now 那天起第 off 天（负的是以前）要跑的几个时间；那天不跑是空的
    fn on_day(&self, now: f64, off: i32) -> Vec<f64> {
        let t = localtime(now);
        let day = (t.wday + off).rem_euclid(7);
        let ours =
            || week_of(mktime(t.year, t.mon, t.mday + off, 12, 0, 0, -1)).rem_euclid(self.weeks.into()) == i64::from(self.turn);
        if self.days & (1 << day) == 0 || !(self.weeks == 1 || ours()) {
            return Vec::new();
        }
        let at = |m: &u16| mktime(t.year, t.mon, t.mday + off, i32::from(m / 60), i32::from(m % 60), 0, -1);
        self.times.iter().map(at).collect()
    }

    /// now 以后（不含）最早的那一次
    pub fn next(&self, now: f64) -> f64 {
        (0..=self.round()).flat_map(|off| self.on_day(now, off)).filter(|t| *t > now).fold(f64::INFINITY, f64::min)
    }

    /// now 以前（含）最近的那一次
    pub fn last(&self, now: f64) -> f64 {
        (0..=self.round()).flat_map(|off| self.on_day(now, -off)).filter(|t| *t <= now).fold(f64::NEG_INFINITY, f64::max)
    }

    /// 一轮几天
    fn round(&self) -> i32 {
        7 * i32::from(self.weeks)
    }

    /// 隔多久一次（秒，最长的那一段）：还没做完过的任务，「上次」照它往前算
    pub fn gap(&self) -> f64 {
        const DAY: i32 = 24 * 60;
        // 轮到的那一周里的分钟数，首尾接上
        let mut all: Vec<i32> = (0..7)
            .filter(|d| self.days & (1 << d) != 0)
            .flat_map(|d| self.times.iter().map(move |t| d * DAY + i32::from(*t)))
            .collect();
        all.push(all[0] + self.round() * DAY);
        f64::from(all.windows(2).map(|w| w[1] - w[0]).max().unwrap_or(0)) * 60.0
    }

    /// 存的样子：`{"days":[1,3,5],"times":["03:00"],"weeks":1,"turn":0}`（星期一是 1、星期日是 7）
    pub fn to_dict(&self) -> Dict {
        let days: Vec<V> = (0..7).filter(|d| self.days & (1 << d) != 0).map(|d| V::from(d + 1i64)).collect();
        let times: Vec<V> = self.times.iter().map(|t| V::from(clock(*t))).collect();
        dict! { "days" => days, "times" => times, "weeks" => i64::from(self.weeks), "turn" => i64::from(self.turn) }
    }

    pub fn from_dict(d: &Dict) -> Option<When> {
        let mut days = 0;
        for v in d.list("days")?.items() {
            days |= 1u8.checked_shl(u32::try_from(v.as_int().filter(|n| (1..=7).contains(n))? - 1).ok()?)?;
        }
        let times: Option<Vec<u16>> = d.list("times")?.items().iter().map(|v| parse_clock(v.as_str()?)).collect();
        let n = |k: &str, or: i64| d.get(k).map_or(Some(or), |v| v.as_int()).and_then(|n| u8::try_from(n).ok());
        let (weeks, turn) = (n("weeks", 1)?, n("turn", 0)?);
        let ok = (1..=WEEKS_MAX).contains(&weeks) && turn < weeks;
        When::new(days, times?).filter(|_| ok).map(|w| When { weeks, turn, ..w })
    }

    /// 给人看的：`每天 03:00`、`工作日 09:00、18:30`、`每周一、三 03:00`、`每两周的周日 03:30`
    pub fn text(&self) -> String {
        let times: Vec<String> = self.times.iter().map(|t| clock(*t)).collect();
        format!("{} {}", self.days_text(), times.join("、"))
    }

    /// 哪几天：`工作日`、`每两周的周日`（[`parse_which`] 认得回来）
    pub fn days_text(&self) -> String {
        match weeks_text(self.weeks) {
            "每周" => days_text(self.days),
            n if self.days == ALL => format!("{n}的每一天"),
            n => format!("{n}的{}", days_text(self.days).trim_start_matches('每')),
        }
    }
}

fn clock(m: u16) -> String {
    format!("{:02}:{:02}", m / 60, m % 60)
}

/// `3:00`、`03:00`（全角的冒号也认）→ 从 0 点起的分钟数
pub fn parse_clock(s: &str) -> Option<u16> {
    let s = s.trim().replace('：', ":");
    let (h, m) = s.split_once(':')?;
    let num = |x: &str, max: usize| {
        (x.len() <= max && !x.is_empty() && x.bytes().all(|b| b.is_ascii_digit())).then(|| x.parse::<u16>().ok())
    };
    let (h, m) = (num(h, 2)??, num(m, 2).filter(|_| m.len() == 2)??);
    (h < 24 && m < 60).then_some(h * 60 + m)
}

/// 一串时间：`03:00,12:30`（逗号、顿号、空格都能隔开）
pub fn parse_times(s: &str) -> Option<Vec<u16>> {
    let all: Option<Vec<u16>> = s.split([',', '，', '、', ' ']).filter(|x| !x.is_empty()).map(parse_clock).collect();
    all.filter(|v| !v.is_empty())
}

/// 隔几周一轮的说法（也认得回来：[`parse_weeks`]）
fn weeks_text(weeks: u8) -> &'static str {
    match weeks {
        2 => "每两周",
        3 => "每三周",
        4 => "每四周",
        _ => "每周",
    }
}

/// 隔几周一轮：`2`、`每两周`、`两周`、`隔周`
pub fn parse_weeks(s: &str) -> Option<u8> {
    match s.trim().trim_start_matches('每').trim_end_matches('周') {
        "" | "1" | "一" => Some(1),
        "2" | "两" | "二" | "隔" => Some(2),
        "3" | "三" => Some(3),
        "4" | "四" => Some(4),
        _ => None,
    }
}

/// 哪几天，前面可以带隔几周一轮：`工作日`、`每两周的周日`。没带的后一项是 None
pub fn parse_which(s: &str) -> Option<(u8, Option<u8>)> {
    match s.split_once("周的") {
        Some((n, days)) => Some((parse_days(days)?, Some(parse_weeks(n)?))),
        None => Some((parse_days(s)?, None)),
    }
}

fn days_text(days: u8) -> String {
    match days {
        ALL => "每天".into(),
        0b001_1111 => "工作日".into(),
        0b110_0000 => "周末".into(),
        _ => {
            let names: Vec<&str> = (0..7).filter(|d| days & (1 << d) != 0).map(|d| NAMES[d]).collect();
            format!("每周{}", names.join("、"))
        }
    }
}

/// 星期几：`每天`、`工作日`、`周末`，`1,3,5`（星期一是 1、星期日是 7），`一三五`、`周一、周三`，`mon,wed`
fn parse_days(s: &str) -> Option<u8> {
    let s = s.trim().to_lowercase();
    match s.as_str() {
        "每天" | "天天" | "每一天" | "daily" | "all" | "everyday" => return Some(ALL),
        "工作日" | "weekdays" => return Some(0b001_1111),
        "周末" | "weekend" | "weekends" => return Some(0b110_0000),
        _ => {}
    }
    const EN: [&str; 7] = ["mon", "tue", "wed", "thu", "fri", "sat", "sun"];
    let mut days = 0u8;
    for part in s.split([',', '，', '、', ' ']).filter(|x| !x.is_empty()) {
        if let Some(i) = EN.iter().position(|e| part.starts_with(e)) {
            days |= 1 << i;
            continue;
        }
        let part = part.replace("星期", "").replace("每周", "").replace('周', "").replace('天', "日");
        if part.is_empty() {
            return None;
        }
        for c in part.chars() {
            let i = match c {
                '1'..='7' => c as usize - '1' as usize,
                _ => NAMES.iter().position(|n| n.starts_with(c))?,
            };
            days |= 1 << i;
        }
    }
    (days != 0).then_some(days)
}

/// 一个时刻给人看的样子：`今天 03:00`、`明天 03:00`、`昨天 03:00`，别的是 `1 月 5 日 03:00`
pub fn moment(t: f64, now: f64) -> String {
    let (a, b) = (localtime(t), localtime(now));
    let same = |off: i32| {
        let d = localtime(mktime(b.year, b.mon, b.mday + off, 12, 0, 0, -1));
        (d.year, d.mon, d.mday) == (a.year, a.mon, a.mday)
    };
    let day = match () {
        () if same(0) => "今天".into(),
        () if same(1) => "明天".into(),
        () if same(-1) => "昨天".into(),
        () => format!("{} 月 {} 日", a.mon, a.mday),
    };
    format!("{day} {}", strftime_local("%H:%M", t))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    fn at(y: i32, mo: i32, d: i32, h: i32, mi: i32) -> f64 {
        mktime(y, mo, d, h, mi, 0, -1)
    }

    #[test]
    fn next_and_last() {
        // 2027-01-01 是星期五
        let daily = When::new(ALL, vec![180, 12 * 60 + 30]).unwrap();
        let now = at(2027, 1, 1, 2, 0);
        assert_eq!(daily.next(now), at(2027, 1, 1, 3, 0));
        assert_eq!(daily.last(now), at(2026, 12, 31, 12, 30));
        // 正好到点：算已经到了，下一次是后面那个
        assert_eq!(daily.last(at(2027, 1, 1, 3, 0)), at(2027, 1, 1, 3, 0));
        assert_eq!(daily.next(at(2027, 1, 1, 3, 0)), at(2027, 1, 1, 12, 30));
        // 一周一次：那天的点过了就是下一周、上一周同一天的
        let friday = When::new(1 << 4, vec![180]).unwrap();
        assert_eq!(friday.next(at(2027, 1, 1, 3, 1)), at(2027, 1, 8, 3, 0));
        assert_eq!(friday.last(at(2027, 1, 1, 2, 59)), at(2026, 12, 25, 3, 0));
        // 工作日：星期五过了是星期一
        let work = When::new(0b001_1111, vec![540]).unwrap();
        assert_eq!(work.next(at(2027, 1, 1, 9, 0)), at(2027, 1, 4, 9, 0));
        assert_eq!(work.last(at(2027, 1, 3, 9, 0)), at(2027, 1, 1, 9, 0));
    }

    #[test]
    fn every_few_weeks() {
        // 2027-01-01 是星期五。每两周的星期日 03:30，今天加的：这个星期日就跑，下一次是两周以后
        let now = at(2027, 1, 1, 12, 0);
        let sun = When::new(1 << 6, vec![210]).unwrap();
        let two = sun.clone().every(2, now).unwrap();
        assert_eq!(two.next(now), at(2027, 1, 3, 3, 30));
        assert_eq!(two.next(at(2027, 1, 3, 3, 30)), at(2027, 1, 17, 3, 30));
        assert_eq!(two.last(at(2027, 1, 16, 0, 0)), at(2027, 1, 3, 3, 30));
        assert_eq!(two.last(at(2027, 1, 17, 3, 30)), at(2027, 1, 17, 3, 30));
        assert_eq!(two.gap(), 14.0 * 86400.0);
        assert_eq!(two.text(), "每两周的周日 03:30");
        // 那一周里的几天都跑：星期一、三，今天（星期五）加的从下一周算起
        let four = When::new(0b000_0101, vec![180]).unwrap().every(4, now).unwrap();
        let all: Vec<f64> = std::iter::successors(Some(four.next(now)), |t| Some(four.next(*t))).take(3).collect();
        assert_eq!(all, [at(2027, 1, 4, 3, 0), at(2027, 1, 6, 3, 0), at(2027, 2, 1, 3, 0)]);
        assert_eq!((four.text(), four.gap()), ("每四周的周一、三 03:00".into(), 26.0 * 86400.0));
        assert_eq!(When::from_dict(&four.to_dict()), Some(four));
        // 跨年：周数接着数
        let old = sun.clone().every(2, at(2026, 12, 21, 0, 0)).unwrap();
        assert_eq!(old.next(at(2026, 12, 28, 0, 0)), at(2027, 1, 10, 3, 30));
        assert!(sun.clone().every(0, now).is_none() && sun.clone().every(5, now).is_none());
        assert_eq!(sun.clone().every(1, now), Some(sun));
        for (s, n) in [("2", 2), ("每两周", 2), ("隔周", 2), ("每周", 1), ("四周", 4), (" 每三周 ", 3)] {
            assert_eq!(parse_weeks(s), Some(n), "{s}");
        }
        assert!((1..=4).all(|n| parse_weeks(weeks_text(n)) == Some(n)));
        assert_eq!((parse_weeks("5"), parse_weeks("月")), (None, None));
        // 说出来的都认得回来
        for days in [ALL, 0b001_1111, 0b110_0000, 0b000_0101, 1 << 6] {
            for weeks in 1..=4 {
                let w = When { days, weeks, turn: 0, times: vec![0] };
                assert_eq!(parse_which(&w.days_text()), Some((days, Some(weeks).filter(|n| *n > 1))), "{}", w.days_text());
            }
        }
        assert_eq!((parse_which("每五周的周日"), parse_which("每两周的")), (None, None));
    }

    #[test]
    fn gaps() {
        let w = |days, times: &[u16]| When::new(days, times.to_vec()).unwrap().gap();
        assert_eq!(w(ALL, &[180]), 86400.0);
        assert_eq!(w(1, &[180]), 7.0 * 86400.0);
        assert_eq!(w(0b001_1111, &[180]), 3.0 * 86400.0); // 星期五到星期一
        assert_eq!(w(ALL, &[0, 720]), 43200.0);
    }

    #[test]
    fn what_people_write() {
        assert_eq!(parse_times("3:00, 12:30"), Some(vec![180, 750]));
        assert_eq!(parse_times("03：05"), Some(vec![185]));
        for bad in ["", "3", "24:00", "3:60", "3:5", "a:00", "003:00"] {
            assert_eq!(parse_times(bad), None, "{bad}");
        }
        assert_eq!(parse_days("每天"), Some(ALL));
        assert_eq!(parse_days("工作日"), Some(0b001_1111));
        assert_eq!(parse_days("1,3,5"), Some(0b001_0101));
        assert_eq!(parse_days("一三五"), Some(0b001_0101));
        assert_eq!(parse_days("周一、周日"), Some(0b100_0001));
        assert_eq!(parse_days("星期天"), Some(0b100_0000));
        assert_eq!(parse_days("mon,Wed"), Some(0b000_0101));
        for bad in ["", "8", "0", "周", "昨天"] {
            assert_eq!(parse_days(bad), None, "{bad}");
        }
    }

    #[test]
    fn how_it_reads() {
        let w = |days, times: &[u16]| When::new(days, times.to_vec()).unwrap().text();
        assert_eq!(w(ALL, &[180]), "每天 03:00");
        assert_eq!(w(0b001_1111, &[1110, 540]), "工作日 09:00、18:30");
        assert_eq!(w(0b001_0101, &[0]), "每周一、三、五 00:00");
        let two = |days| When { weeks: 2, ..When::new(days, vec![0]).unwrap() }.text();
        assert_eq!([two(ALL), two(0b001_1111)], ["每两周的每一天 00:00", "每两周的工作日 00:00"]);
        let now = at(2027, 1, 1, 12, 0);
        assert_eq!(moment(at(2027, 1, 1, 3, 0), now), "今天 03:00");
        assert_eq!(moment(at(2027, 1, 2, 3, 0), now), "明天 03:00");
        assert_eq!(moment(at(2026, 12, 31, 3, 0), now), "昨天 03:00");
        assert_eq!(moment(at(2027, 1, 5, 3, 0), now), "1 月 5 日 03:00");
    }

    #[test]
    fn kept_and_read_back() {
        let w = When::new(0b001_0101, vec![180, 750]).unwrap();
        assert_eq!(When::from_dict(&w.to_dict()), Some(w));
        let bad = |days: Vec<V>, times: Vec<V>| When::from_dict(&dict! { "days" => days, "times" => times });
        assert_eq!(bad(vec![], vec![V::from("03:00")]), None);
        assert_eq!(bad(vec![V::from(8i64)], vec![V::from("03:00")]), None);
        assert_eq!(bad(vec![V::from(1i64)], vec![]), None);
        assert_eq!(bad(vec![V::from(1i64)], vec![V::from("25:00")]), None);
        for (weeks, turn) in [(0i64, 0i64), (5, 0), (2, 2), (2, -1)] {
            let d = dict! { "days" => vec![V::from(1i64)], "times" => vec![V::from("03:00")], "weeks" => weeks, "turn" => turn };
            assert_eq!(When::from_dict(&d), None, "{weeks} {turn}");
        }
        assert!(When::new(ALL, (0..7).collect()).is_none());
        assert!(When::new(0, vec![0]).is_none());
    }
}
