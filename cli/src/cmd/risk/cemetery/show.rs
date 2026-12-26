//! `cca risk cemetery` 在终端里看的：先后、说法和 App 的那一页一样。存活率画成一道山坡（[`hill`]），按套餐、按来源各一张小表（[`groups`]），
//! 然后是三个列表。

use super::super::marks::SOURCE;
use super::{DAY, UNKNOWN};
use crate::cmd::cost::fmt::{grouped, money};
use crate::cmd::team::plans::{tier_badge, Paint};
use crate::cmd::usage::span;
use crate::py::obj::{Dict, V};
use crate::py::time::strftime_local;
use crate::py::uni::width;
use crate::py::R;

/// 图上四段一样宽，到 48 小时、7 天、14 天、30 天；再往后是一小截，画到 90 天
const MARKS: [(i64, &str); 4] = [(2 * DAY, "48 小时"), (7 * DAY, "7 天"), (14 * DAY, "14 天"), (30 * DAY, "30 天")];
const LAST: i64 = 90 * DAY;
/// 一段几格宽、最后一小截几格宽、山坡几行高、上面的天几行
const ZONE: usize = 12;
const TAIL: usize = 8;
const HIGH: usize = 6;
const SKY: usize = 2;
const BLOCKS: [&str; 9] = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];

fn int(d: &Dict, k: &str) -> i64 {
    d.get(k).and_then(|v| v.as_int()).unwrap_or(0)
}

fn num(d: &Dict, k: &str) -> Option<f64> {
    d.get(k).and_then(|v| v.as_num())
}

fn text(d: &Dict, k: &str) -> String {
    d.str(k).map(|s| s.to_string()).unwrap_or_default()
}

fn rows(d: &Dict, k: &str) -> Vec<Dict> {
    d.list(k).map(|l| l.items()).unwrap_or_default().iter().filter_map(V::as_dict).collect()
}

/// 百分之几：整的不写小数；说不准的是「—」
fn share(d: &Dict, k: &str) -> String {
    match num(d, k) {
        None => "—".to_string(),
        Some(p) if p.fract() == 0.0 => format!("{p:.0}%"),
        Some(p) => format!("{p:.1}%"),
    }
}

/// 一行一行的，行末没有换行
pub(super) fn page(doc: &Dict, paint: Paint) -> R<Vec<String>> {
    if int(doc, "total_accounts") == 0 {
        return Ok(vec!["还没有 Claude 账号（第三方 API 账号不算在内）".to_string()]);
    }
    let mut out = Vec::new();
    let (active, banned, retired) = (int(doc, "active_accounts"), int(doc, "banned_accounts"), int(doc, "retired_accounts"));
    let mut head = if banned > 0 {
        format!("{active} 个在用 · {banned} 个已封号")
    } else {
        format!("{active} 个在用，还没有账号被封")
    };
    if retired > 0 {
        head.push_str(&format!("；另有 {retired} 个已移出或删除，不算封号"));
    }
    out.push(format!("Claude 账号：{head}"));
    out.push(format!(
        "  存活率：48 小时 {} · 7 天 {} · 14 天 {} · 30 天 {}",
        share(doc, "survival_48h_pct"),
        share(doc, "survival_7d_pct"),
        share(doc, "survival_14d_pct"),
        share(doc, "survival_30d_pct")
    ));
    let hill = hill(doc, paint);
    if !hill.is_empty() {
        out.push(String::new());
        out.extend(hill);
        out.push(String::new());
    }
    if banned > 0 {
        out.extend(totals(doc, banned)?);
    }
    let parts: Vec<String> = rows(doc, "buckets")
        .iter()
        .filter(|b| int(b, "banned") + int(b, "active") > 0)
        .map(|b| format!("{} 封号 {} / 在用 {}", text(b, "label"), int(b, "banned"), int(b, "active")))
        .collect();
    if !parts.is_empty() {
        out.push(format!("  账号用了多久：{}", parts.join(" · ")));
    }
    out.extend(groups(doc, paint)?);
    let teams: Vec<(String, String)> = rows(doc, "teams").iter().map(|t| (text(t, "id"), text(t, "name"))).collect();
    for (title, list) in [("已封号", "tombs"), ("在用", "active"), ("已移出或删除", "retired")] {
        let list = rows(doc, list);
        if !list.is_empty() {
            out.push(String::new());
            out.push(format!("{title}（{}）：", list.len()));
        }
        for r in &list {
            out.push(format!("  {}", row(r, &teams)?));
        }
    }
    let mut hints = Vec::new();
    let alone = rows(doc, "tombs").iter().filter(|r| r.truthy("team_markable") && picked(r, &teams).is_none()).count();
    if alone > 0 {
        hints.push(format!(
            "已封号的里面有 {alone} 个不知道来自哪个 Team，封号记录和标记只留在这台设备上；运行 cca risk mark <账号> team <Team 名字> 选一下，就会同步给那个 Team 的设备"
        ));
    }
    if retired > 0 {
        hints.push("已移出或删除的里面有被封了的，运行 cca risk banned <邮箱> 标记一下，就会算进来".to_string());
    }
    if !hints.is_empty() {
        out.push(String::new());
        out.extend(hints);
    }
    Ok(out)
}

/// 人选的是哪个 Team 给的（名字）；cca 自己知道的、没选的、选的那个已经不在了的是 None
fn picked<'a>(r: &Dict, teams: &'a [(String, String)]) -> Option<&'a str> {
    let id = text(r, "team");
    teams.iter().find(|(tid, _)| r.truthy("team_markable") && *tid == id).map(|(_, name)| name.as_str())
}

/// 被封的那些：多早被封、用了多久、花了多少
fn totals(doc: &Dict, banned: i64) -> R<Vec<String>> {
    let mut out = Vec::new();
    if let (Some(mid), Some(lo), Some(hi)) =
        (num(doc, "median_lifespan_secs"), num(doc, "shortest_lifespan_secs"), num(doc, "longest_lifespan_secs"))
    {
        let early = match int(doc, "early_accounts") {
            0 => "没有".to_string(),
            e => format!("{e} 个，占已封号的 {}", share(doc, "early_pct")),
        };
        out.push(format!("  48 小时内被封：{early}"));
        let unknown = int(doc, "unknown_accounts");
        let mut used = if banned - unknown > 1 {
            format!("中位数 {}，最短 {}，最长 {}", span(mid)?, span(lo)?, span(hi)?)
        } else {
            span(mid)?
        };
        if unknown > 0 {
            used.push_str(&format!("；另有 {unknown} 个没有使用记录，不算在内"));
        }
        out.push(format!("  被封前用了多久：{used}"));
    } else {
        out.push("  没有使用记录，不知道被封前用了多久".to_string());
    }
    if let Some(all) = num(doc, "banned_usd") {
        let each = num(doc, "banned_average_usd").map_or("没有用量记录".to_string(), |a| {
            format!("平均每个 {}，共 {} 次请求", money(a), grouped(int(doc, "banned_requests")))
        });
        out.push(format!("  封号前的折合金额：{}（{each}）", money(all)));
    }
    Ok(out)
}

/// 用了这么久在图上第几格（从 0 数，小数）
fn column(secs: i64) -> f64 {
    let mut from = 0;
    for (i, (to, _)) in MARKS.iter().enumerate() {
        if secs <= *to {
            return (i as f64 + (secs - from) as f64 / (to - from) as f64) * ZONE as f64;
        }
        from = *to;
    }
    (MARKS.len() * ZONE) as f64 + ((secs - from) as f64 / (LAST - from) as f64).min(1.0) * TAIL as f64
}

/// 第几格（小数）是用了多久
fn secs_at(column: f64) -> i64 {
    let zone = (column / ZONE as f64).floor() as usize;
    let from = if zone == 0 { 0 } else { MARKS[zone.min(MARKS.len()) - 1].0 };
    let (part, to) = match MARKS.get(zone) {
        Some((to, _)) => (column / ZONE as f64 - zone as f64, *to),
        None => ((column - (MARKS.len() * ZONE) as f64) / TAIL as f64, LAST),
    };
    from + ((to - from) as f64 * part) as i64
}

/// 存活率画成一道山坡：横着是用了多久，高的是还剩百分之几；被封的立一块碑（†），在用的点一盏灯（•）。没有账号用到过那么久的地方不画。
/// 没有账号被封过（没有起伏）、一个有使用记录的都没有时不画
fn hill(doc: &Dict, paint: Paint) -> Vec<String> {
    let curve: Vec<(i64, f64)> = rows(doc, "curve").iter().filter_map(|d| Some((num(d, "secs")? as i64, num(d, "pct")?))).collect();
    if curve.is_empty() {
        return Vec::new();
    }
    let used =
        |list: &str, key: &str| -> Vec<i64> { rows(doc, list).iter().filter_map(|r| num(r, key)).map(|s| s as i64).collect() };
    let (dead, alive) = (used("tombs", "lifespan_secs"), used("active", "age_secs"));
    let wiped = curve.last().is_some_and(|(_, pct)| *pct <= 0.0);
    let reach = dead.iter().chain(&alive).chain(&used("retired", "lifespan_secs")).copied().max().unwrap_or(0);
    let wide = MARKS.len() * ZONE + TAIL;
    // 每一格还剩百分之几；没人用到过那么久的是 None
    let height: Vec<Option<f64>> = (0..wide)
        .map(|c| {
            let at = secs_at(c as f64 + 0.5);
            let known = wiped || at <= reach || column(reach).floor() as usize == c;
            known.then(|| curve.iter().take_while(|(s, _)| *s <= at).last().map_or(100.0, |(_, pct)| *pct))
        })
        .collect();
    let eighths = |pct: f64| ((pct / 100.0 * (HIGH * 8) as f64).round() as usize).clamp(usize::from(pct > 0.0), HIGH * 8);
    // 天和山坡，一格一格的
    let mut grid = vec![vec![String::from(" "); wide]; SKY + HIGH];
    for (c, pct) in height.iter().enumerate() {
        let Some(pct) = pct else { continue };
        let full = eighths(*pct);
        for r in 0..HIGH {
            let cell = full.saturating_sub((HIGH - 1 - r) * 8).min(8);
            if cell > 0 {
                let top = r == 0 || full <= (HIGH - r) * 8;
                grid[SKY + r][c] = soil(BLOCKS[cell], *pct, top, paint);
            }
        }
    }
    // 在山坡上面第几行（1 是紧挨着的那一行）
    let above = |c: usize, up: usize| (SKY + HIGH - height[c].map_or(0, |pct| eighths(pct).div_ceil(8))).saturating_sub(up);
    let at = |secs: i64| (column(secs).floor() as usize).min(wide - 1);
    for s in &dead {
        let c = at(*s);
        grid[above(c, 1)][c] = paint.bold("†");
    }
    for s in &alive {
        let c = at(*s);
        let r = if grid[above(c, 1)][c].contains('†') { above(c, 2) } else { above(c, 1) };
        if grid[r][c] == " " {
            grid[r][c] = paint.warn("•");
        }
    }
    let mut out: Vec<String> = Vec::new();
    for (r, cells) in grid.iter().enumerate() {
        let label = match r {
            r if r == SKY => "100%",
            r if r == SKY + HIGH / 2 => "50%",
            _ => "",
        };
        let line = cells.concat();
        if r >= SKY || !line.trim().is_empty() {
            out.push(format!("  {label:>4} {line}").trim_end().to_string());
        }
    }
    out.push(format!("  {:>4} {}", "0%", paint.dim(&(("─".repeat(ZONE - 1) + "┴").repeat(MARKS.len()) + &"─".repeat(TAIL)))));
    // 刻度的字，中间对着那一格
    let (mut ticks, mut at) = (String::new(), 0);
    for (i, (_, label)) in MARKS.iter().enumerate() {
        let start = 7 + (i + 1) * ZONE - 1 - width(label) / 2;
        ticks.push_str(&" ".repeat(start - at));
        ticks.push_str(label);
        at = start + width(label);
    }
    out.push(ticks);
    out.push(format!("       {}", paint.dim("† 被封的  • 在用的")));
    out
}

/// 山坡的一格：面上的一格照还剩百分之几换颜色（和 App 一样：青绿 → 琥珀 → 玫红），下面的是土
fn soil(cell: &str, pct: f64, top: bool, paint: Paint) -> String {
    let code = match (paint, top) {
        (Paint::Plain, _) => return cell.to_string(),
        (Paint::Rich, false) => "38;5;60",
        (Paint::Basic, false) => "2",
        (Paint::Rich, true) => match pct {
            p if p >= 75.0 => "38;5;43",
            p if p >= 50.0 => "38;5;149",
            p if p >= 25.0 => "38;5;215",
            _ => "38;5;204",
        },
        (Paint::Basic, true) => match pct {
            p if p >= 75.0 => "36",
            p if p >= 25.0 => "33",
            _ => "35",
        },
    };
    format!("\x1b[{code}m{cell}\x1b[0m")
}

/// 按套餐、按来源各一张小表：在用、已封号的各几个，存活率，被封的一般用了多久。来源一个都没标过的不列表，只说怎么标
fn groups(doc: &Dict, paint: Paint) -> R<Vec<String>> {
    const COLS: [(&str, usize); 7] =
        [("在用", 6), ("已封号", 8), ("48 小时", 9), ("7 天", 8), ("14 天", 8), ("30 天", 8), ("被封前用了", 14)];
    const HEAD: usize = 12;
    let left = |shown: &str, cells: usize, to: usize| format!("{shown}{}", " ".repeat(to.saturating_sub(cells)));
    let right = |s: &str, to: usize| format!("{}{s}", " ".repeat(to.saturating_sub(width(s))));
    let mut out = Vec::new();
    for (key, title, how) in [("by_plan", "按套餐", "plan pro|max|ultra"), ("by_source", "按来源", "source own|bought")] {
        let list = rows(doc, key);
        let unknown = list.iter().find(|g| text(g, "id") == UNKNOWN).map_or(0, |g| int(g, "total_accounts"));
        let known = list.iter().filter(|g| text(g, "id") != UNKNOWN).map(|g| int(g, "total_accounts")).sum::<i64>();
        if known > 0 {
            out.push(String::new());
            let head = COLS.iter().map(|(name, wide)| right(name, *wide)).collect::<String>();
            out.push(format!("  {}{}", left(title, width(title), HEAD), paint.dim(&head)));
            for g in &list {
                let (id, label) = (text(g, "id"), text(g, "label"));
                let tier = match id.as_str() {
                    "pro" => "standard",
                    "max" => "advanced",
                    "ultra" => "premium",
                    _ => "",
                };
                let plain = tier_badge(&label, tier, Paint::Plain);
                let median = num(g, "median_lifespan_secs").map(span).transpose()?.unwrap_or("—".to_string());
                let cells = [
                    int(g, "active_accounts").to_string(),
                    int(g, "banned_accounts").to_string(),
                    share(g, "survival_48h_pct"),
                    share(g, "survival_7d_pct"),
                    share(g, "survival_14d_pct"),
                    share(g, "survival_30d_pct"),
                    median,
                ];
                let cells = cells.iter().zip(COLS).map(|(c, (_, wide))| right(c, wide)).collect::<String>();
                out.push(format!("  {}{cells}", left(&tier_badge(&label, tier, paint), width(&plain), HEAD)));
            }
        }
        if unknown > 0 {
            if known == 0 {
                out.push(String::new());
            }
            let run = format!("cca risk mark <账号> {how}");
            out.push(match (key, known) {
                ("by_plan", _) => format!("  有 {unknown} 个不知道是什么套餐，运行 {run} 标一下，对比才准"),
                (_, 0) => format!("  想把自养和外采的分开对比，运行 {run} 标记一下（own 是自养，bought 是外采）"),
                _ => format!("  有 {unknown} 个没标记来源，运行 {run} 标一下，对比才准"),
            });
        }
    }
    Ok(out)
}

/// 列表里的一行：叫什么（邮箱）、套餐、来源、人选的 Team、用了多久、花了多少、节点、为什么
fn row(r: &Dict, teams: &[(String, String)]) -> R<String> {
    let s = |k: &str| text(r, k);
    let day = |k: &str| num(r, k).map(|at| strftime_local("%Y-%m-%d", at));
    let mut bits = vec![s("plan"), SOURCE.label(&s("source")).to_string()];
    bits.extend(picked(r, teams).map(|name| format!("Team「{name}」")));
    bits.push(match (num(r, "age_secs"), num(r, "lifespan_secs")) {
        (Some(age), _) => format!("已用 {}", span(age)?),
        (_, Some(life)) => format!("用了 {}", span(life)?),
        _ => "没有使用记录".to_string(),
    });
    match (day("born_epoch"), day("end_epoch")) {
        (Some(a), None) => bits.push(format!("从 {a} 开始")),
        (Some(a), Some(b)) if a != b => bits.push(format!("{a} 到 {b}")),
        (None, Some(b)) if s("status") == "banned" => bits.push(format!("{b} 标记")),
        (_, Some(b)) => bits.push(b),
        _ => {}
    }
    if let (Some(usd), Some(count)) = (num(r, "usd"), num(r, "requests").filter(|c| *c > 0.0)) {
        bits.push(format!("{}（{} 次请求）", money(usd), grouped(count as i64)));
    }
    let nodes = r.list("nodes").map(|l| l.strs()).unwrap_or_default();
    let node = if nodes.is_empty() { s("node") } else { nodes.join("、") };
    if !node.is_empty() {
        bits.push(format!("节点 {node}"));
    }
    bits.push(s("reason"));
    bits.retain(|b| !b.is_empty());
    let (name, email) = (s("name"), s("email"));
    let who = if email.is_empty() || email == name { name } else { format!("{name}（{email}）") };
    Ok(format!("{who}  {}", bits.join(" · ")))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict;

    fn doc(dead: &[i64], alive: &[i64], curve: &[(i64, f64)]) -> Dict {
        let list = |key: &str, secs: &[i64]| -> Vec<V> { secs.iter().map(|s| V::Dict(dict! { key => *s })).collect() };
        dict! {
            "tombs" => list("lifespan_secs", dead), "active" => list("age_secs", alive), "retired" => Vec::<V>::new(),
            "curve" => curve.iter().map(|(s, p)| V::Dict(dict! { "secs" => *s, "pct" => *p })).collect::<Vec<V>>(),
        }
    }

    #[test]
    fn columns_and_seconds_go_both_ways() {
        assert_eq!((column(0), column(2 * DAY), column(30 * DAY)), (0.0, 12.0, 48.0));
        assert_eq!((column(60 * DAY), column(400 * DAY)), (52.0, 56.0), "30 天以后挤成一小截，90 天以后都在最右边");
        for c in [0.5, 11.5, 12.5, 30.0, 47.5, 48.5, 55.5] {
            assert!((column(secs_at(c)) - c).abs() < 0.01, "{c}");
        }
    }

    #[test]
    fn the_hill_steps_down_at_every_ban() {
        let lines = hill(&doc(&[DAY, 10 * DAY], &[20 * DAY], &[(DAY, 66.7), (10 * DAY, 33.3)]), Paint::Plain);
        let cell = |line: &str, c: usize| line.chars().nth(7 + c).unwrap_or(' ');
        let row = |label: &str| lines.iter().position(|l| l.trim_start().starts_with(label)).unwrap();
        // 一开始是满的，封了一个以后低一截；用得最久的才 20 天，再往后不画
        let (full, half, base) = (&lines[row("100%")], &lines[row("50%")], &lines[row("0%") - 1]);
        assert_eq!((cell(full, 0), cell(full, 8), cell(half, 8), cell(half, 32)), ('█', ' ', '█', ' '), "{lines:#?}");
        assert_eq!((cell(base, 20), cell(base, 40), cell(base, 41)), ('█', '█', ' '), "{lines:#?}");
        assert_eq!(lines.concat().matches('†').count(), 2 + 1, "两块碑，加上图例里的一个");
        assert_eq!(lines.concat().matches('•').count(), 1 + 1);
        assert!(lines.iter().any(|l| l.contains("48 小时") && l.contains("30 天")));
        // 都封了：掉到 0 以后一直是平地；没有账号被封过：没有图
        let wiped = hill(&doc(&[DAY], &[], &[(DAY, 0.0)]), Paint::Plain);
        assert!(wiped.iter().all(|l| cell(l, 30) != '█'));
        assert!(hill(&doc(&[], &[DAY], &[]), Paint::Plain).is_empty());
        // 上色：一格一个颜色，字还是那些字
        let rich = hill(&doc(&[DAY], &[3 * DAY], &[(DAY, 50.0)]), Paint::Rich).concat();
        assert!(rich.contains("\x1b[38;5;43m█") && rich.contains("\x1b[1m†"), "{rich}");
    }

    #[test]
    fn tables_line_up_and_say_how_to_mark() {
        let group = |id: &str, label: &str, active: i64, banned: i64, pct: V| {
            V::Dict(dict! {
                "id" => id, "label" => label, "total_accounts" => active + banned, "active_accounts" => active, "banned_accounts" => banned,
                "survival_48h_pct" => pct.clone(), "survival_7d_pct" => pct, "median_lifespan_secs" => 3 * DAY,
            })
        };
        let d = dict! {
            "by_plan" => vec![group("pro", "Pro", 2, 1, V::Float(66.7)), group("ultra", "Ultra", 0, 3, V::None), group(UNKNOWN, "没标记", 0, 10, V::None)],
            "by_source" => vec![group("own", "自养", 0, 0, V::None), group("bought", "外采", 0, 0, V::None), group(UNKNOWN, "没标记", 2, 14, V::None)],
        };
        let out = groups(&d, Paint::Plain).unwrap();
        let table = &out[1..5];
        assert!(
            table[0].starts_with("  按套餐") && table[1].starts_with("  ● Pro") && table[2].starts_with("  ✦ Ultra"),
            "{out:#?}"
        );
        assert!(table.iter().all(|l| width(l) == width(&table[0])), "右边对齐：{out:#?}");
        let has = |want: &str| out.iter().any(|l| l.contains(want));
        assert!(has("有 10 个不知道是什么套餐，运行 cca risk mark <账号> plan pro|max|ultra 标一下"), "{out:#?}");
        assert!(!has("按来源"), "一个都没标过：不列表 {out:#?}");
        assert!(
            out.last().unwrap().starts_with("  想把自养和外采的分开对比，运行 cca risk mark <账号> source own|bought "),
            "{out:#?}"
        );
    }
}
