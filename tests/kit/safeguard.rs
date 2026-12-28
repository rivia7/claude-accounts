//! 触发 SafeGuard 的会话记录（docs/dev/risk.md「SafeGuard」）：请求被 Claude 的 safeguards 拦下来时，Claude Code 往会话记录里写的那几行（2.1.358
//! 实测）。几份测试共用：怎么数、存在哪在 tests/cost_view.rs，提醒在 tests/risk.rs，几台设备合计在 tests/presence.rs。时间都是毫秒。

use crate::json::{self, Style, Value};
use crate::{fsx, obj, plist};
use std::path::Path;

fn stamp(ms: i64) -> String {
    let d = plist::date_from_unix(ms.div_euclid(1000));
    let frac = ms.rem_euclid(1000);
    format!("{:04}-{:02}-{:02}T{:02}:{:02}:{:02}.{frac:03}Z", d.year, d.month, d.day, d.hour, d.minute, d.second)
}

/// at 那一刻被拦了一次：先说一句、照原样重试；kind 是类别，又拦下来换后备模型的那一行才写着（None：重试就过了，哪儿都没写）
pub fn refused(sid: &str, at: i64, kind: Option<&str>) -> Vec<Value> {
    let again = obj! { "role" => "user", "content" => "Your response above was stopped by a safety classifier" };
    let mut rows = vec![
        obj! {
            "type" => "system", "subtype" => "informational", "content" => "safeguards stopped the response above", "isMeta" => false,
            "timestamp" => stamp(at), "sessionId" => sid,
        },
        obj! {
            "type" => "user", "message" => again, "isMeta" => true, "refusalRetry" => true, "timestamp" => stamp(at), "sessionId" => sid,
        },
    ];
    if let Some(kind) = kind {
        rows.push(obj! {
            "type" => "system", "subtype" => "model_refusal_fallback", "trigger" => "refusal", "originalModel" => "claude-opus-5-6",
            "fallbackModel" => "claude-opus-4-8", "apiRefusalCategory" => kind, "timestamp" => stamp(at + 40), "sessionId" => sid,
        });
    }
    rows
}

/// 人又说了一句：前面那一次到此为止
pub fn asked(sid: &str, at: i64, text: &str) -> Value {
    let message = obj! { "role" => "user", "content" => text };
    obj! { "type" => "user", "message" => message, "timestamp" => stamp(at), "sessionId" => sid }
}

/// home 下的一个会话，at 里的每一刻各被拦过一次（类别都是 cyber）；没有一条回复，也就没有用量。uuid 是账号的登录身份（第三方 API 账号的
/// 会话里没有：None，另写会话开始的记录）
pub fn session(home: &Path, sid: &str, uuid: Option<&str>, at: &[i64]) {
    let owner =
        |uuid: &str| obj! { "type" => "session-owner", "accountUuid" => uuid, "organizationUuid" => "org-1", "sessionId" => sid };
    let mut rows: Vec<Value> = uuid.map(owner).into_iter().collect();
    for ms in at {
        rows.extend(refused(sid, *ms, Some("cyber")));
        rows.push(asked(sid, ms + 1000, "换个说法"));
    }
    let style = Style { compact: true, ..Style::default() };
    let text: String = rows.iter().map(|r| json::dumps(r, &style) + "\n").collect();
    let dir = home.join(".claude/projects/-work");
    std::fs::create_dir_all(&dir).unwrap_or_else(|e| panic!("建不了目录 {}：{e}", dir.display()));
    fsx::write(dir.join(format!("{sid}.jsonl")), text);
}
