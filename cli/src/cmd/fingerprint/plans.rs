//! 套餐里有没有要检测的模型（docs/dev/fingerprint.md「套餐和模型」：照 Anthropic、OpenAI、Google 的官方文档，2026-12-06 查的）。
//! 最高一档的套餐（plan_tier 是 premium）照常检测；别的套餐，官方说不含、或者要另外付费的那个模型不检测：问了只会是「要另外付费」
//! 「用不了这个模型」，白占排队的时间，要另外付费的还可能真的扣钱。表里没有的套餐（Enterprise、Edu 这些看席位、看管理员开没开的，
//! 认不出的）照常检测（不猜）；第三方 API 账号没有套餐，照常检测。官方改了套餐、换了模型，照文档改这张表和那一节

use crate::cmd::usage::{claude_plan_parts, claude_plan_tier, usage_cached};
use crate::core::ctx::oauth_of;
use crate::core::tool::{Kind, Tool};
use crate::py::obj::{Dict, V};

/// 套餐里有没有一个模型
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Access {
    /// 含在套餐的额度里
    Included,
    /// 要另外付费（Claude 的 usage credits）
    Credits,
    /// 没有
    No,
}

use Access::{Credits, Included, No};

/// (工具, 套餐, 旗舰, 次旗舰)：旗舰、次旗舰是 verdict.rs 的 targets 的先后。套餐是 `of` 认出的名字：Claude 照种类和额度档位，
/// ChatGPT、Gemini 照 cca 显示的叫法（小写）。只列官方文档说了的
const PLANS: &[(Kind, &str, Access, Access)] = &[
    // Claude Fable 5.2、Opus 5.5（support.claude.com「Claude Fable models on your plan」、claude.com/pricing）：Free 用不了 Claude Code；
    // Pro 和 Team 的标准席位用 Fable 要另外付费（usage credits），Max、Team 的 Premium 席位含 Fable（最多每周额度的一半），Ultra 含 Fable
    (Kind::Claude, "free", No, No),
    (Kind::Claude, "pro", Credits, Included),
    (Kind::Claude, "team", Credits, Included),
    (Kind::Claude, "max", Included, Included),
    (Kind::Claude, "team premium", Included, Included),
    (Kind::Claude, "ultra", Included, Included),
    // GPT-6.2 Astra、Sol（learn.chatgpt.com 的 pricing、models）：Plus、Pro、Business、Enterprise、Edu 有（Enterprise、Edu 要管理员开：照常检测），
    // Free、Go 只有 GPT-6 Luna
    (Kind::Codex, "free", No, No),
    (Kind::Codex, "go", No, No),
    (Kind::Codex, "plus", Included, Included),
    (Kind::Codex, "pro 100", Included, Included),
    (Kind::Codex, "pro 200", Included, Included),
    (Kind::Codex, "pro 500", Included, Included),
    (Kind::Codex, "business", Included, Included),
    (Kind::Codex, "business premium", Included, Included),
    // Gemini 4 Carbon、Neon（antigravity.google 的 docs/models、docs/plans）：付费的 Google AI Pro、Ultra、Gemini Enterprise 有，
    // Free、Google AI Plus 只有 Hydrogen（Pro 的普通试用也没有，但认不出是不是试用：照常检测）
    (Kind::Agy, "free", No, No),
    (Kind::Agy, "plus", No, No),
    (Kind::Agy, "pro", Included, Included),
    (Kind::Agy, "ultra", Included, Included),
];

/// 账号现在的套餐
#[derive(Clone, Debug, PartialEq)]
pub struct AccountPlan {
    /// 查 PLANS 用的名字
    pub id: String,
    /// cca 显示的叫法（Pro、Free……）
    pub label: String,
    /// 档位（entry / standard / advanced / premium，认不出是 ''）
    pub tier: &'static str,
}

/// 官方账号现在的套餐，和 _gui state 的 plan、plan_tier 一样取（用量缓存里的套餐，没有就用登录身份里的）；读不出来是 None
pub fn of(tool: &Tool, key: &str) -> Option<AccountPlan> {
    let sub = usage_cached(key).ok().flatten().and_then(|x| x.rl.get("plan")).unwrap_or(V::None);
    let label = tool.plan(key, &sub).ok().filter(|p| !p.is_empty() && p != "—")?;
    let tier = tool.plan_tier(key, &sub).ok()?;
    let id = match tool.kind {
        Kind::Claude => claude_id(&oauth_of(key).ok()?, &sub),
        _ => label.to_lowercase(),
    };
    Some(AccountPlan { id, label, tier })
}

/// Claude 照种类和额度档位认（显示的叫法是官方给的 planDisplayName，改了名也认得）：Max 的最高一档是 ultra，Team 的 Premium 席位是 team premium
fn claude_id(oa: &Dict, sub: &V) -> String {
    let (kind, _) = claude_plan_parts(oa, sub);
    match (kind.as_str(), claude_plan_tier(oa, sub)) {
        ("max", "premium") => "ultra".into(),
        ("team", "advanced") => "team premium".into(),
        (k, _) => k.to_string(),
    }
}

/// 这个套餐里有没有这种工具的第 i 个系列（targets 的先后：0 是旗舰，1 是次旗舰）。最高一档的、表里没有的都当作有
pub fn access(kind: Kind, plan: &AccountPlan, i: usize) -> Access {
    if plan.tier == "premium" {
        return Included;
    }
    PLANS.iter().find(|(k, id, _, _)| *k == kind && *id == plan.id).map_or(Included, |(_, _, a, b)| if i == 0 { *a } else { *b })
}

/// 套餐不含、不检测的那个系列的说明（结果里的 note）
pub fn note(plan: &str, label: &str, credits: bool) -> String {
    if credits {
        format!("{plan} 套餐不含 {label}（要另外付费），不检测")
    } else {
        format!("{plan} 套餐不含 {label}，不检测")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cmd::codex::codex_plan_label;
    use crate::core::tool::AGY_TIERS;
    use crate::dict;

    fn plan(id: &str, tier: &'static str) -> AccountPlan {
        AccountPlan { id: id.into(), label: id.into(), tier }
    }

    #[test]
    fn plans_without_the_model_skip_it() {
        let cases = [
            (Kind::Claude, "free", "entry", [No, No]),
            (Kind::Claude, "pro", "standard", [Credits, Included]),
            (Kind::Claude, "team", "standard", [Credits, Included]),
            (Kind::Claude, "max", "advanced", [Included, Included]),
            (Kind::Claude, "team premium", "advanced", [Included, Included]),
            (Kind::Claude, "ultra", "premium", [Included, Included]),
            // 表里没有：看席位、看管理员的（Enterprise）、认不出的照常检测
            (Kind::Claude, "enterprise", "standard", [Included, Included]),
            (Kind::Claude, "", "", [Included, Included]),
            (Kind::Codex, "free", "entry", [No, No]),
            (Kind::Codex, "go", "entry", [No, No]),
            (Kind::Codex, "plus", "standard", [Included, Included]),
            (Kind::Codex, "pro 100", "advanced", [Included, Included]),
            (Kind::Codex, "enterprise", "standard", [Included, Included]),
            (Kind::Codex, "edu", "standard", [Included, Included]),
            (Kind::Agy, "free", "entry", [No, No]),
            (Kind::Agy, "plus", "entry", [No, No]),
            (Kind::Agy, "pro", "standard", [Included, Included]),
            (Kind::Agy, "legacy", "standard", [Included, Included]),
        ];
        for (kind, id, tier, want) in cases {
            let p = plan(id, tier);
            assert_eq!([access(kind, &p, 0), access(kind, &p, 1)], want, "{kind:?} {id}");
        }
    }

    #[test]
    fn the_top_tier_is_always_checked() {
        // 最高一档照常检测，不管表里怎么写
        for kind in [Kind::Claude, Kind::Codex, Kind::Agy] {
            assert_eq!(access(kind, &plan("free", "premium"), 0), Included);
        }
    }

    #[test]
    fn claude_plans_by_kind_and_tier() {
        let oa = |org: &str, tier: &str, name: &str| -> Dict {
            dict! { "organizationType" => org, "organizationRateLimitTier" => tier, "planDisplayName" => name }
        };
        assert_eq!(claude_id(&oa("claude_max", "default_claude_max_20x", ""), &V::None), "ultra");
        assert_eq!(claude_id(&oa("claude_max", "default_claude_max_5x", ""), &V::None), "max");
        assert_eq!(claude_id(&oa("claude_team", "default_claude_max_5x", ""), &V::None), "team premium");
        assert_eq!(claude_id(&oa("claude_team", "default_claude_ai", ""), &V::None), "team");
        assert_eq!(claude_id(&oa("claude_pro", "default_claude_ai", ""), &V::None), "pro");
        assert_eq!(claude_id(&oa("claude_free", "", ""), &V::None), "free");
        // 没有额度倍数时照官方给的叫法分档（原来的 Max 20x 叫 Ultra）；叫法换成别的也照种类认
        assert_eq!(claude_id(&oa("claude_max", "", "Ultra"), &V::None), "ultra");
        assert_eq!(claude_id(&oa("claude_pro", "", "Claude Pro Plus"), &V::None), "pro");
        // 账号资料里没有种类：照登录时记下的
        assert_eq!(claude_id(&Dict::new(), &V::from("pro")), "pro");
    }

    #[test]
    fn notes_say_why() {
        assert_eq!(note("Pro", "Fable", true), "Pro 套餐不含 Fable（要另外付费），不检测");
        assert_eq!(note("Free", "Astra", false), "Free 套餐不含 Astra，不检测");
    }

    #[test]
    fn names_in_the_table_are_names_cca_shows() {
        // ChatGPT、Gemini 照 cca 显示的叫法查：叫法改了这张表要跟着改
        let codex: Vec<String> = ["free", "go", "plus", "prolite", "pro", "promax", "team", "self_serve_business_prolite"]
            .iter()
            .map(|raw| codex_plan_label(&V::from(*raw)).to_lowercase())
            .collect();
        let agy: Vec<String> = AGY_TIERS.iter().map(|(_, name, _)| name.to_lowercase()).collect();
        let claude = ["free", "pro", "team", "max", "team premium", "ultra"];
        for (kind, id, _, _) in PLANS {
            let known = match kind {
                Kind::Claude => claude.contains(id),
                Kind::Codex => codex.iter().any(|c| c == id),
                Kind::Agy => agy.iter().any(|a| a == id),
            };
            assert!(known, "{kind:?} 的 {id} 不是 cca 认得的套餐");
        }
    }
}
