//! Codex 的自动审查按哪个模型折算（docs/dev/cost.md「自动审查的等效模型」）。Codex 把要提升权限的命令交给 guardian 子代理判
//! （`approvals_reviewer = "auto_review"`），它用的模型 codex-auto-review 官方没有公开价格：默认按 GPT-6 Luna 的标价折算，算作估算
//! （`priced_as` 是它，金额前面带「≈」）；config.json 的 `cost_review_as` 能换成价格表里别的 OpenAI 模型（`cca cost review`、Mac App
//! 的设置、手机的远程管理）。各台设备按自己的设置算自己的那一份（经 Team 同步的是算好的金额）。scan.json 的 `ra` 记着统计时按的
//! 哪个，和现在的设置对不上就从头重算（cost_load_scan）

use super::*;
use crate::core::ctx::cfg_save;
use crate::core::model::cfg_load;
use std::sync::Mutex;
use std::time::SystemTime;

/// Codex 自动审查用的模型（会话记录里的模型名）：官方没有公开价格
pub const REVIEW_MODEL: &str = "codex-auto-review";
/// 没设时按它的标价折算
pub const REVIEW_DEFAULT: &str = "gpt-6-luna";
/// config.json 里的这一项（不是默认的才写）
const REVIEW_KEY: &str = "cost_review_as";

/// 能选的：价格表里 OpenAI 的模型，照价格表的先后
fn choices() -> impl Iterator<Item = &'static str> {
    OPENAI_PRICES.iter().map(|(n, _, _)| *n)
}

/// 能选的里面的这一个（`default` 是默认的那个）；不认识的是 None
pub fn review_choice(m: &str) -> Option<&'static str> {
    if m == "default" {
        return Some(REVIEW_DEFAULT);
    }
    choices().find(|n| *n == m)
}

/// 设置里的（config.json 的 cost_review_as）：没设、不认识的是 REVIEW_DEFAULT
pub fn review_as_in(c: &Dict) -> &'static str {
    let set = c.get(REVIEW_KEY);
    set.as_ref().and_then(|v| v.as_str()).and_then(|m| choices().find(|n| *n == m)).unwrap_or(REVIEW_DEFAULT)
}

/// 这台设备现在的设置（`review_as_in`）。统计时每个自动审查的请求都要问：记着读过的 config.json 的修改时间、大小，变了才重读
/// （统计到一半改了的，scan.json 的 ra 是开始时的，下一遍对不上从头重算）。单元测试里总是默认的（不读这台机器上真的 config.json）
pub fn review_as() -> &'static str {
    if cfg!(test) {
        return REVIEW_DEFAULT;
    }
    type Stamp = Option<(SystemTime, u64)>;
    static SEEN: Mutex<Option<(Stamp, &'static str)>> = Mutex::new(None);
    let stamp: Stamp = std::fs::metadata(&*CFG).ok().and_then(|m| Some((m.modified().ok()?, m.len())));
    let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
    if let Some((s, v)) = *seen {
        if s == stamp {
            return v;
        }
    }
    let v = review_as_in(&load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default());
    *seen = Some((stamp, v));
    v
}

/// 好读的名字（App 的选择栏、说明里那一句）：gpt-6.2-astra → GPT-6.2 Astra，gpt-5.3-codex → GPT-5.3 Codex；认不出的原样
pub fn review_name(id: &str) -> String {
    let Some(c) = re!(OPENAI_NAME).fullmatch(id) else { return id.to_string() };
    let (Some(major), Some(tier)) = (c.group(1), c.group(3)) else { return id.to_string() };
    let ver = c.group(2).map_or_else(|| major.to_string(), |minor| format!("{major}.{minor}"));
    let mut t = tier.chars();
    let tier: String = t.next().map(|f| f.to_ascii_uppercase()).into_iter().chain(t).collect();
    format!("GPT-{ver} {tier}")
}

/// _gui state 的 config.cost_review（PROTOCOL 2.2）、手机上那台电脑的一栏（remote/status.rs 的 host_of）：自动审查的模型名、现在按哪个、
/// 默认的、能选的（照价格表的先后，name 是好读的名字）
pub fn review_doc(c: &Dict) -> Dict {
    let list: Vec<V> = choices().map(|n| V::Dict(dict! { "id" => n, "name" => review_name(n) })).collect();
    dict! { "model" => REVIEW_MODEL, "as" => review_as_in(c), "default" => REVIEW_DEFAULT, "choices" => V::from(list) }
}

/// `cost-review-set status|default|模型`（bash 的 `cca cost review`）。status：打印现在按哪个、能选哪些（两行）。default、模型：改
/// config.json（拿着锁读了再写整份；默认的不写，去掉这一项），马上在后台从头重新统计一遍（cost_kick_now；scan.json 的 ra 对不上），
/// 手机上那台电脑的一栏跟着变，打印改完的那一句；本来就是它的只说一句。不认识的模型：打印能选的，退出码 3
pub fn cmd_cost_review_set(args: &[String]) -> R<()> {
    arity("cmd_cost_review_set", args, 1, 1)?;
    let all = choices().collect::<Vec<_>>().join("、");
    if args[0] == "status" {
        let now = review_as_in(&load_quiet(&CFG).and_then(|c| c.as_dict()).unwrap_or_default());
        let tail = if now == REVIEW_DEFAULT { "（默认）" } else { "" };
        out!("Codex 的自动审查（{REVIEW_MODEL}）官方没有公开价格，现在按 {now} 的价格折算{tail}");
        out!("可以换成：{all}");
        return Ok(());
    }
    let Some(want) = review_choice(&args[0]) else {
        out!("不认识的模型：{}。可以选：{all}", args[0]);
        return exit(3);
    };
    let (c, before) = {
        let _lock = Lock::acquire()?;
        let c = cfg_load()?;
        let before = review_as_in(&c);
        if want == REVIEW_DEFAULT {
            c.pop(REVIEW_KEY);
        } else {
            c.set(REVIEW_KEY, want);
        }
        cfg_save(&c)?;
        (c, before)
    };
    if before == want {
        out!("本来就是按 {want} 的价格折算");
        return Ok(());
    }
    crate::cmd::remote::status_kick(); // 手机上那台电脑的一栏照新的说（remote/status.rs 的 host_of）
    let done = if want == REVIEW_DEFAULT {
        format!("已改回默认：按 {want} 的价格折算")
    } else {
        format!("已改成按 {want} 的价格折算")
    };
    if cost_off_in(&c) {
        out!("{done}；不过折合金额关着（config.json 里写着 \"cost\": false），不统计");
    } else {
        cost_kick_now();
        out!("{done}；正在后台从头重新统计一遍，统计完金额照新的算");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_and_names() {
        let c = |v: V| dict! { "cost_review_as" => v };
        assert_eq!(review_as_in(&Dict::new()), "gpt-6-luna", "没设：默认的");
        assert_eq!(review_as_in(&c(V::from("gpt-6-astra"))), "gpt-6-astra");
        let odd = [V::from("gpt-9-nova"), V::from(""), V::Int(3), V::None, V::from(REVIEW_MODEL), V::from("claude-opus-5-5")];
        for (i, v) in odd.into_iter().enumerate() {
            assert_eq!(review_as_in(&c(v)), REVIEW_DEFAULT, "第 {i} 个：不认识的照默认");
        }
        assert_eq!(review_choice("default"), Some(REVIEW_DEFAULT));
        assert_eq!(review_choice("gpt-6.2-sol"), Some("gpt-6.2-sol"));
        assert_eq!(review_choice("claude-opus-5-5"), None, "只能选 OpenAI 的");
        assert!(review_choice(REVIEW_DEFAULT).is_some(), "默认的在价格表里");
        assert_eq!(review_as(), REVIEW_DEFAULT, "单元测试里不读真的 config.json");
        assert_eq!(review_name("gpt-6-luna"), "GPT-6 Luna");
        assert_eq!(review_name("gpt-6.2-astra"), "GPT-6.2 Astra");
        assert_eq!(review_name("gpt-5.3-codex"), "GPT-5.3 Codex");
        assert_eq!(review_name("o3"), "o3");
        let d = review_doc(&c(V::from("gpt-6-sol")));
        let got = (d.str("model"), d.str("as"), d.str("default"));
        assert_eq!(
            (got.0.as_deref(), got.1.as_deref(), got.2.as_deref()),
            (Some(REVIEW_MODEL), Some("gpt-6-sol"), Some("gpt-6-luna"))
        );
        let list = d.list("choices").map(|l| l.items()).unwrap_or_default();
        let ids: Vec<String> = list.iter().filter_map(|x| x.as_dict()?.str("id").map(|s| s.to_string())).collect();
        assert_eq!(ids.len(), OPENAI_PRICES.len());
        assert_eq!(
            (ids[0].as_str(), list[0].as_dict().and_then(|x| x.str("name")).as_deref()),
            ("gpt-6.2-astra", Some("GPT-6.2 Astra"))
        );
    }
}
