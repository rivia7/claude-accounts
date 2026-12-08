//! 断言用的小工具：会长的东西只比写出来的那几项，不整份写死（不然每加一个字段、一栏都要跟着改一遍，见 tests/CLAUDE.md「写法」）。
//!
//! - [`assert_has`]：给界面 App 的接口对象只加字段，比写出来的那几个键（回归的 `jok` 里是 `has(对象, {…})`）
//! - [`first_cols`]：辅助程序给 bash 的行是 tab 隔开的几栏，新的栏只往后面加，比前几栏

use crate::json::{Obj, Value};

/// d 里有 want 写的那几项、值一样（没有这个键就 panic），d 里别的键不管；值里面一层照整份比
#[track_caller]
pub fn assert_has(d: &Value, want: Value, why: &str) {
    let got = Obj::from_pairs(want.obj().keys().map(|k| (k.to_string(), d[k].clone())).collect());
    assert_eq!(Value::Obj(got), want, "{why}");
}

/// 一行（末尾带不带换行都行）的前 n 栏；不止一行就 panic
#[track_caller]
pub fn first_cols(line: &str, n: usize) -> Vec<&str> {
    let line = line.strip_suffix('\n').unwrap_or(line);
    assert!(!line.contains('\n'), "不止一行：{line:?}");
    line.split('\t').take(n).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{list, obj};

    #[test]
    fn assert_has_compares_only_the_listed_keys() {
        let d = obj! { "a" => 1, "b" => Value::Null, "c" => obj! { "x" => 1 }, "later" => "新加的" };
        assert_has(&d, obj! { "a" => 1, "b" => Value::Null, "c" => obj! { "x" => 1 } }, "别的键不管");
        assert_has(&d, obj! {}, "什么都没写");
        let fails = |want: Value| std::panic::catch_unwind(|| assert_has(&d, want, "")).is_err();
        assert!(fails(obj! { "a" => 2 }), "值不一样");
        assert!(fails(obj! { "z" => Value::Null }), "没有的键不当成 null");
        assert!(fails(obj! { "c" => obj! {} }), "里面一层照整份比");
        assert!(fails(obj! { "c" => list![] }), "类型不一样");
    }

    #[test]
    fn first_cols_takes_the_head_of_one_line() {
        assert_eq!(first_cols("a\tb\tc\n", 2), ["a", "b"]);
        assert_eq!(first_cols("a\tb\t\n", 3), ["a", "b", ""], "最后一栏是空的也算一栏");
        assert_eq!(first_cols("a\tb", 5), ["a", "b"], "栏不够就少几项（拿去比就不相等）");
        assert!(std::panic::catch_unwind(|| first_cols("a\tb\nc\td\n", 2)).is_err(), "不止一行");
    }
}
