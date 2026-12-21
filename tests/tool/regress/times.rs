//! 各样大约要多久（`tests/regress.times`）：排先后、拆模块、说这一次大约多久都照它。旧了也不要紧

use kit::fsx;
use std::collections::BTreeMap;
use std::path::Path;

/// suite 的一个模块拆成几份同时跑：一份大约不超过这么久（秒）
const PART: f64 = 40.0;
/// 表里没有的大约要多久（秒）：一节、一个用例
pub const SECT_SECS: f64 = 30.0;
const CASE_SECS: f64 = 3.0;

/// 名字 → 秒，文件里一行一个（Tab 隔开）：各节、`cargo-test` 这些单独的命令、suite 的 `模块::用例`
#[derive(Default)]
pub struct Times(BTreeMap<String, f64>);

impl Times {
    pub fn read(path: &Path) -> Times {
        let text = fsx::try_read_text(path).unwrap_or_default();
        let row = |l: &str| l.split_once('\t').and_then(|(name, secs)| Some((name.to_string(), secs.trim().parse().ok()?)));
        Times(text.lines().filter_map(row).collect())
    }

    pub fn text(&self) -> String {
        self.0.iter().map(|(name, secs)| format!("{name}\t{secs:.1}\n")).collect()
    }

    /// 一节、一条单独的命令
    pub fn of(&self, name: &str) -> f64 {
        self.0.get(name).copied().unwrap_or(SECT_SECS)
    }

    pub fn case(&self, module: &str, case: &str) -> f64 {
        self.0.get(&format!("{module}::{case}")).copied().unwrap_or(CASE_SECS)
    }

    pub fn note(&mut self, name: &str, secs: f64) {
        self.0.insert(name.to_string(), secs);
    }

    /// 新记的盖过旧的；这一次没跑的照旧留着，keep 说不要了的（节、用例已经没有了）去掉
    pub fn merge(&mut self, new: &Times, keep: impl Fn(&str) -> bool) {
        self.0.extend(new.0.iter().map(|(name, secs)| (name.clone(), *secs)));
        self.0.retain(|name, _| keep(name));
    }

    /// suite 一个模块的记录（`unit/logs/<模块>.log`，一行 `ok|FAIL|skip… 用例 秒`）：一个用例一笔
    pub fn note_cases(&mut self, module: &str, log: &str) {
        for line in log.lines().filter(|l| !l.starts_with(' ')) {
            let mut words = line.split(' ').skip(1);
            if let (Some(case), Some(Ok(secs))) = (words.next(), words.next().map(str::parse)) {
                self.note(&format!("{module}::{case}"), secs);
            }
        }
    }

    /// 把一个模块的用例拆成几份：总共多久除以 [`PART`] 份，长的先放、放进最空的那一份；一份里还照原来的先后
    pub fn split(&self, module: &str, cases: &[String]) -> Vec<(Vec<String>, f64)> {
        let secs: Vec<f64> = cases.iter().map(|c| self.case(module, c)).collect();
        let total: f64 = secs.iter().sum();
        let parts = ((total / PART).ceil() as usize).clamp(1, cases.len().max(1));
        let mut order: Vec<usize> = (0..cases.len()).collect();
        order.sort_by(|a, b| secs[*b].total_cmp(&secs[*a]));
        let mut bins: Vec<(Vec<usize>, f64)> = vec![(Vec::new(), 0.0); parts];
        for i in order {
            let bin = bins.iter_mut().min_by(|a, b| a.1.total_cmp(&b.1)).expect("至少一份");
            bin.0.push(i);
            bin.1 += secs[i];
        }
        let name = |(mut at, secs): (Vec<usize>, f64)| {
            at.sort_unstable();
            (at.into_iter().map(|i| cases[i].clone()).collect(), secs)
        };
        bins.into_iter().filter(|(at, _)| !at.is_empty()).map(name).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn long_modules_are_split() {
        let times = Times([("m::a", 50.0), ("m::b", 5.0), ("m::c", 30.0), ("m::d", 20.0)].map(|(n, s)| (n.to_string(), s)).into());
        // 共 105 秒：三份，长的先放，一份里照原来的先后
        let parts = times.split("m", &strings(&["a", "b", "c", "d"]));
        assert_eq!(parts, [(strings(&["a"]), 50.0), (strings(&["c"]), 30.0), (strings(&["b", "d"]), 25.0)]);
        assert_eq!(times.split("other", &strings(&["x", "y"])), [(strings(&["x", "y"]), 6.0)]);
        assert_eq!(times.split("none", &[]), [], "没有用例");
    }

    #[test]
    fn times_are_kept_per_case() {
        let mut times = Times::default();
        times.note("10f3", 2.5);
        times.note_cases("team", "ok join 3.30\nFAIL leave 1.26 没过\n    ok 缩进的 1.00\nskip web 0.00 没有 node\n坏的一行\n");
        assert_eq!(times.text(), "10f3\t2.5\nteam::join\t3.3\nteam::leave\t1.3\nteam::web\t0.0\n");
        assert_eq!(
            (times.of("10f3"), times.of("new"), times.case("team", "join"), times.case("team", "new")),
            (2.5, 30.0, 3.3, 3.0)
        );
        // 合进新记的：跑了的换成新的，没跑的留着，没有了的去掉
        let mut new = Times::default();
        new.note("10f3", 4.0);
        new.note("11b2.gone", 2.4);
        times.merge(&new, |name| name != "team::web");
        assert_eq!(times.text(), "10f3\t4.0\n11b2.gone\t2.4\nteam::join\t3.3\nteam::leave\t1.3\n");
    }
}
