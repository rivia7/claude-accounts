//! 打开前比对：打开账号的浏览器、桌面 App 以前，比一比它们报给网站的时区、语言和出口所在地（docs/dev/isolation.md「打开前比对」）。
//! 网页用 JavaScript 就读得到时区和语言，和 IP 的归属地一比就知道对不对得上。对不上时先问用户再打开，问是 bash 的 `exit_match` 的事，
//! 这里只管算和记：
//!
//! - 出口那一头照 health.json：打开之前的出口检测刚记下的国家、时区，不另外联网；
//! - 打开以后那一头：时区开着「时区跟出口」的是出口的，关着的是这台 Mac 的；语言照浏览器资料里设的，没设过的、桌面 App 照系统给它的；
//! - 选过「以后不再问」的记在工具的 state 里（`OK`）：对不上的还是那几样就不再问，出口换了国家、时区或者语言变了重新问，
//!   改一次「时区跟出口」的开关也重新问。
//!
//! 没法比的（没拿到出口所在地）不当成对得上，另外说。

use super::{exit_tz_of, system_local_tz, valid_tz};
use crate::cmd::browser::identity::languages_for_country;
use crate::cmd::browser::setup;
use crate::cmd::gui::health_view;
use crate::cmd::table::need;
use crate::cmd::team::commercial::resolve_account_browser;
use crate::cmd::{arg, arity};
use crate::core::base::{sh, Lock, HOME};
use crate::core::ctx::{cfg_save, ctx};
use crate::core::model::{acct_id, adir, cfg_load, name_of, parse_key};
use crate::core::tool::{t, Kind, Tool};
use crate::py::fs::load_quiet;
use crate::py::obj::{str_list, Dict, V};
use crate::py::path;
use crate::py::plist::{self, P};
use crate::py::time::time;
use crate::py::{die, R};
use crate::{dict, out};

/// 工具的 state 里选过「以后不再问」的：账号目录名（`acct_id`，改别名不变）→ 那时候对不上的（`Sides::sign`）的列表
const OK: &str = "exit_match_ok";

/// 一个账号最多记几条（来回换的那几个出口各记一条），多了去掉最早的
const OK_MAX: usize = 8;

const ZONEINFO: &str = "/usr/share/zoneinfo";

/// 各个国家、地区有不少人用的语言：浏览器设成其中一种，在那里看着不奇怪。照 Unicode CLDR 的各地语言人口（有千分之一的人用，或者是官方语言），
/// 写主语言代码；英语哪里都算，不写。不在这里的地方不比语言
const SPOKEN: &str = "\
US es zh fr de fil it vi ko ru haw|CA fr zh es pa ar fil it de ur fa pt ru hi ta vi pl ko gu el ro bn uk sr nl ja hu so hr tr iu cr|\
MX es|PR es|GT es|DO es|CR es|PA es zh|VE es|CO es|EC es qu|PE es qu ay|BO es qu ay gn|PY gn es de|CL es|UY es|AR es|BR pt de it ja|\
GB fr de es pl pa ur ta gu cy ro bn ar zh it lt pt so tr ga gd|IE ga fr|FR fr es de oc it pt br co ca nl eu|BE nl fr de wa|\
NL nl de fr fy id tr|LU fr lb de pt|DE de fr nl it es ru tr da hr ku el pl|AT de fr it hr sl hu|CH de fr it pt rm|\
ES es ca gl eu an oc|PT pt fr es gl|IT it fr sc de sl|MT mt it fr|GR el fr de mk tr bg|CY el tr fr hy|\
DK da de sv fo kl|SE sv fi se|NO no se|FI fi sv de ru et|IS is da|EE et ru fi|LV lv ru|LT lt ru de|PL pl de ru be uk lt|\
CZ cs sk de pl|SK sk cs de hu uk pl|HU hu de fr ro hr|RO ro fr es hu de tr sr|BG bg ru tr de|HR hr it|SI sl hr de hu it|\
RS sr sq hu ro hr sk|BA bs hr sr|MK mk sq tr|AL sq el mk|UA uk ru pl yi be ro bg tr hu|MD ro uk bg ru|BY be ru|RU ru tt ba cv hy ce|\
GE ka ru hy ab os ku|AM hy ku|AZ az ku|TR tr ku az ar bg|IL he ar ru ro yi pl hu am ti|AE ar ml ps fa|SA ar|QA ar fa ml|KW ar|BH ar ml|\
OM ar fa|JO ar|LB ar hy ku fr|IQ ar ckb az fa|EG ar|MA ar fr|DZ ar fr|TN ar fr|\
ZA zu xh af nso tn st ts ss ve hi nr|NG ha ig yo|KE sw ki so|GH ak ee ha|ET am om so ti|TZ sw|UG sw lg rw|\
HK zh|MO zh pt|TW zh|CN zh ug mn bo ko|JP ja ko|KR ko|MN mn kk zh ru|KZ ru kk de ug|UZ uz ru tr|\
SG zh ms ta ml pa|MY ms zh ta jv ml|TH th zh|VN vi zh|PH fil es zh|ID id jv su ms zh|KH km|LA lo|MM my|\
IN hi bn te mr ta ur gu kn ml or pa as ne ks sd sa|PK ur pa ps sd fa tg|BD bn my|LK si ta|NP ne hi bo|AU zh it|NZ mi";

/// 一样东西比得怎样
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Same,
    Differs,
    /// 没法比：缺一头，或者说不准
    Unknown,
}

/// 比的两头。不知道的是空的
#[derive(Clone, Debug, Default, PartialEq)]
struct Sides {
    /// 出口在哪个国家、地区（两个大写字母），那里的时区
    country: String,
    exit_tz: String,
    /// 打开以后网页读到的：时区、排在第一个的语言
    tz: String,
    lang: String,
}

impl Sides {
    /// 时区：要是同一个（同一个时区的旧名字也算：Asia/Calcutta 和 Asia/Kolkata）。没拿到出口具体的时区时退一步：那个国家没有一个地方用它的是对不上，
    /// 全国就这一个时区的是对得上，有几个的说不准
    fn tz(&self) -> Verdict {
        if self.tz.is_empty() {
            return Verdict::Unknown;
        }
        if !self.exit_tz.is_empty() {
            return if same_zone(&self.exit_tz, &self.tz) { Verdict::Same } else { Verdict::Differs };
        }
        let zones = zones_of(&self.country);
        match zones.iter().filter(|z| same_zone(z, &self.tz)).count() {
            _ if zones.is_empty() => Verdict::Unknown,
            0 => Verdict::Differs,
            n if n == zones.len() => Verdict::Same,
            _ => Verdict::Unknown,
        }
    }

    /// 语言：出口那里有没有人用它（哪怕不是当地的第一语言：在美国用中文、西班牙语的浏览器多得是）
    fn lang(&self) -> Verdict {
        let p = primary(&self.lang);
        match spoken(&self.country) {
            _ if p.is_empty() => Verdict::Unknown,
            _ if p == "en" => Verdict::Same,
            None => Verdict::Unknown,
            Some(l) if l.split(' ').any(|x| x == p) => Verdict::Same,
            Some(_) => Verdict::Differs,
        }
    }

    /// 对不上的写成一条：`国家:时区:语言`，对得上、没法比的那样是空的；都没有对不上的是 None。同意的范围、「以后不再问」都认它：里面没有出口 IP 和
    /// 出口具体的时区，同一个国家里换了 IP、城市不重新问
    fn sign(&self) -> Option<String> {
        let (tz, lang) = (self.tz() == Verdict::Differs, self.lang() == Verdict::Differs);
        (tz || lang).then(|| {
            format!(
                "{}:{}:{}",
                self.country,
                if tz { &self.tz } else { "" },
                if lang { primary(&self.lang) } else { String::new() }
            )
        })
    }

    /// 没比成的是哪几样、为什么，给人看的：说不准的（`Verdict::Unknown`）一样一句，对得上、对不上的都不在里面——没有结果的不能当成对得上。
    /// tz_said：没拿到出口的时区这件事已经说过了（bash 的 `exit_tz_pick`），不说第二遍
    fn gaps(&self, tz_said: bool) -> Vec<String> {
        let mut said = Vec::new();
        if self.tz() == Verdict::Unknown && !(tz_said && self.exit_tz.is_empty()) {
            let why = if self.exit_tz.is_empty() { "没拿到出口所在地的时区" } else { "读不到这台 Mac 的时区" };
            said.push(format!("{why}，没法比对时区"));
        }
        if self.lang() == Verdict::Unknown {
            let why = if primary(&self.lang).is_empty() {
                "读不到系统的语言设置".to_string()
            } else if self.country.is_empty() {
                "没拿到出口在哪个国家、地区".to_string()
            } else {
                format!("不知道 {} 那里用什么语言", self.country)
            };
            said.push(format!("{why}，没法比对语言"));
        }
        said
    }

    /// 出口在哪，给人看的
    fn place(&self) -> String {
        match (self.country.as_str(), self.exit_tz.as_str()) {
            (cc, "") => cc.to_string(),
            ("", tz) => tz.to_string(),
            (cc, tz) => format!("{cc}（{tz}）"),
        }
    }
}

/// 这两个时区名是不是同一个时区：名字一样，或者时区库里是同一份（旧名字是新名字的拷贝）。名字都核对过（`valid_tz`、系统自己的）
fn same_zone(a: &str, b: &str) -> bool {
    let of = |tz: &str| std::fs::read(path::join(ZONEINFO, tz)).ok();
    a.eq_ignore_ascii_case(b) || of(a).is_some_and(|x| Some(x) == of(b))
}

/// 一个国家、地区有哪几个时区（系统时区库的 zone.tab：国家代码、经纬度、时区，制表符隔开）
fn zones_of(country: &str) -> Vec<String> {
    if country.is_empty() {
        return Vec::new();
    }
    let tab = std::fs::read_to_string(path::join(ZONEINFO, "zone.tab")).unwrap_or_default();
    let rows = tab.lines().filter_map(|l| l.strip_prefix(country)?.strip_prefix('\t')?.split('\t').nth(1));
    rows.map(|tz| tz.to_string()).collect()
}

/// 这个国家、地区有不少人用的语言（空格隔开）；表里没有是 None
fn spoken(country: &str) -> Option<&'static str> {
    SPOKEN.split('|').find_map(|row| row.split_once(' ').filter(|(cc, _)| *cc == country).map(|(_, l)| l))
}

/// 语言代码的第一段（zh-Hant-TW 的 zh），几种旧的、分开写的归到一起
fn primary(lang: &str) -> String {
    let p = lang.trim().split(['-', '_']).next().unwrap_or("").to_ascii_lowercase();
    match p.as_str() {
        "nb" | "nn" => "no",
        "iw" => "he",
        "in" => "id",
        "tl" => "fil",
        "ji" => "yi",
        "yue" | "cmn" => "zh",
        p => p,
    }
    .to_string()
}

/// 对不上的这几样是不是都同意过（`seen` 里的每条也是 `Sides::sign` 写的）：同一个国家的那几条里，时区、语言各自出现过就算
fn covered(sig: &str, seen: &[String]) -> bool {
    let parts = |s: &str| {
        let mut p = s.split(':').map(|x| x.to_string());
        (p.next().unwrap_or_default(), p.next().unwrap_or_default(), p.next().unwrap_or_default())
    };
    let (cc, tz, lang) = parts(sig);
    let same: Vec<_> = seen.iter().map(|s| parts(s)).filter(|(c, _, _)| *c == cc).collect();
    (tz.is_empty() || same.iter().any(|(_, x, _)| *x == tz)) && (lang.is_empty() || same.iter().any(|(_, _, x)| *x == lang))
}

/// 选过「以后不再问」的那几条
fn muted(tool: &Tool, c: &Dict, key: &str) -> Vec<String> {
    let l = tool.state(c, false).dict(OK).and_then(|d| d.list(&acct_id(key, tool)));
    l.map(|l| l.strs().iter().map(|s| s.to_string()).collect()).unwrap_or_default()
}

/// 这个账号的「以后不再问」都不算了（改了「时区跟出口」的开关时）
pub(super) fn forget(st: &Dict, id: &str) {
    if let Some(d) = st.dict(OK) {
        d.pop(id);
        if d.is_empty() {
            st.pop(OK);
        }
    }
}

/// 最近一次的出口检测（`health_view`）里出口在哪：国家、时区。换过节点的、没拿到出口的是空的
fn exit_side(health: Option<&Dict>) -> (String, String) {
    let Some(h) = health.filter(|h| h.truthy("applies") && h.str("kind").as_deref() == Some("exit")) else {
        return Default::default();
    };
    let cc = h.str("country").map(|c| c.trim().to_ascii_uppercase()).unwrap_or_default();
    let cc = if cc.len() == 2 && cc.bytes().all(|b| b.is_ascii_uppercase()) { cc } else { String::new() };
    (cc, h.str("timezone").map(|tz| tz.to_string()).filter(|tz| valid_tz(tz)).unwrap_or_default())
}

/// 逗号隔开的语言列表里的第一个（Chrome 的偏好里有的写法带权重：`zh-TW;q=0.9`）
fn first_of(list: &str) -> Option<String> {
    let l = list.split(',').next()?.split(';').next()?.trim().to_string();
    (!l.is_empty()).then_some(l)
}

/// 系统给一个 App 的语言：「系统设置 → 通用 → 语言与地区」里单独给它设过的照它，没有的照系统排第一的；读不到是空的
fn system_lang(bundle: &str) -> String {
    let dir = path::join_all(&[&HOME, "Library", "Preferences"]);
    let first = |name: &str| {
        let prefs = plist::loads(&std::fs::read(path::join(&dir, name)).ok()?).ok()?;
        match prefs.get("AppleLanguages") {
            Some(P::Array(l)) => first_of(l.first()?.as_str()?),
            _ => None,
        }
    };
    let own = if bundle.is_empty() { None } else { first(&format!("{bundle}.plist")) };
    own.or_else(|| first(".GlobalPreferences.plist")).unwrap_or_default()
}

/// 账号的浏览器自己的语言设置里排第一的；没设过的照系统给这个浏览器的
fn browser_lang(key: &str, dedicated: bool) -> String {
    let prefs = load_quiet(&path::join_all(&[&adir(key), "chrome", "Default", "Preferences"]));
    let intl = prefs.and_then(|p| p.as_dict()).and_then(|p| p.dict("intl")).unwrap_or_default();
    let set = |k: &str| intl.str(k).and_then(|l| first_of(&l));
    set("accept_languages").or_else(|| set("selected_languages")).unwrap_or_else(|| {
        let app = setup::browser_of(key, dedicated).map(|b| b.app_path).unwrap_or_default();
        system_lang(&crate::cmd::browser::kernel::resolve_app_bundle(&app).map(|(id, ..)| id).unwrap_or_default())
    })
}

/// 桌面 App 的语言：照系统给它的
fn app_lang(tool: &Tool) -> String {
    system_lang(match tool.kind {
        Kind::Claude => "com.anthropic.claudefordesktop",
        Kind::Codex => "com.openai.codex",
        Kind::Agy => "com.google.antigravity",
    })
}

/// 这个账号用不用独立浏览器（CCA-Chromium）
fn dedicated(key: &str) -> bool {
    matches!(resolve_account_browser(t(), &parse_key(key).1), Ok(Some(_)))
}

/// 独立浏览器开着「时区跟出口」时语言也跟着出口（identity.rs 的 `write_launch_identity`）
fn aligned_lang(country: &str) -> Option<String> {
    (!country.is_empty()).then(|| languages_for_country(country)[0].to_string())
}

/// 出口检测时顺带记下浏览器、桌面 App 的语言（health.json 的 `languages`）：`_gui state` 照它比，不用每次去读各个账号的浏览器资料。
/// Linux 上没有账号专属的浏览器和 App，是 None
pub fn languages(key: &str) -> V {
    if !cfg!(target_os = "macos") {
        return V::None;
    }
    let or_none = |s: String| if s.is_empty() { V::None } else { V::from(s) };
    V::Dict(dict! { "browser" => or_none(browser_lang(key, dedicated(key))), "app" => or_none(app_lang(t())) })
}

/// 账号的浏览器、桌面 App 和出口对不对得上（`_gui state` 的 `exit_match`，PROTOCOL 2.2；cca check、cca tz 说的也是它）：照最近一次的出口检测和
/// 现在的开关算，不联网。还没测过、换了节点的是 None。dedicated：用独立浏览器的
pub fn state_view(tool: &Tool, c: &Dict, key: &str, health: Option<&Dict>, dedicated: bool) -> V {
    let (country, exit_tz) = exit_side(health);
    if country.is_empty() && exit_tz.is_empty() {
        return V::None;
    }
    // 开着开关、上一次没拿到出口的时区：下次打开前会再测，这里说不准
    let on = exit_tz_of(tool, c, key);
    let tz = if on { exit_tz.clone() } else { system_local_tz() };
    let langs = health.and_then(|h| h.dict("languages"));
    let lang = |k: &str| langs.as_ref().and_then(|l| l.str(k)).map(|l| l.to_string()).unwrap_or_default();
    let browser = aligned_lang(&country).filter(|_| on && !exit_tz.is_empty() && dedicated).unwrap_or_else(|| lang("browser"));
    let both =
        [browser, lang("app")].map(|lang| Sides { country: country.clone(), exit_tz: exit_tz.clone(), tz: tz.clone(), lang });
    let sigs = [both[0].sign(), both[1].sign()];
    let who = match &sigs {
        [None, None] => {
            // 以前的版本记下的出口检测里没有语言：算还没测过，不说对得上（下一次检测就有了）。时区对不上的照样说，在下面
            if langs.is_none() {
                return V::None;
            }
            let mut gaps = both[0].gaps(false);
            for g in both[1].gaps(false) {
                if !gaps.contains(&g) {
                    gaps.push(g);
                }
            }
            let result = if gaps.is_empty() { "ok" } else { "unknown" };
            return V::Dict(dict! { "result" => result, "muted" => false, "message" => gaps.join("；") });
        }
        [Some(_), Some(_)] => "浏览器和 App",
        [Some(_), None] => "浏览器",
        [None, Some(_)] => "App",
    };
    let seen = muted(tool, c, key);
    let quiet = sigs.iter().flatten().all(|s| covered(s, &seen));
    let tz = (both[0].tz() == Verdict::Differs).then(|| format!("时区 {tz}"));
    let lang = both.iter().find(|s| s.lang() == Verdict::Differs).map(|s| format!("语言 {}", s.lang));
    let what = [tz, lang].into_iter().flatten().collect::<Vec<_>>().join("、");
    let tail = if quiet {
        "（选过以后不再问；改一次「时区跟出口」就重新问）".to_string()
    } else {
        format!("，打开{who}前会先问")
    };
    let at = both[0].place();
    let gap = if at.ends_with('）') { "" } else { " " };
    let message = format!("{what} 和出口 {at}{gap}对不上{tail}");
    V::Dict(dict! { "result" => "mismatch", "muted" => quiet, "message" => message })
}

/// 打开之前算一遍，给 bash 的 `exit_match`（eval）：
/// - `EM_STATE`：ok（对得上；没比成的已经说过了也是它）、mismatch（要问）、muted（对不上，同意过了）、unknown（有没比成的，`EM_TEXT` 说是哪样）
/// - `EM_TZ`：这次该带的时区。开着「时区跟出口」、起它的那条命令却没传下来的（会话开始以后才打开的开关），照最近一次的出口检测补上
/// - `EM_SIG`：对不上的那一条；`EM_SCOPE`：同意的范围（哪个账号的哪一条）；`EM_TITLE`、`EM_TEXT`、`EM_HOW`：给人看的标题、哪里对不上、怎么对上
/// - `EM_FOLLOW`：现在打开「时区跟出口」的话该带的时区，`EM_LABEL` 是这个选项的说法；用不着、对不上的和它无关的是空的
fn look(what: &str, key: &str, exit_tz: &str, seen: &str, tz_said: bool) -> R<()> {
    let (c, table, _) = ctx()?;
    need(&table, key)?;
    let health = health_view(key, &table.at(key), time());
    let (country, at) = exit_side(health.as_ref());
    let on = exit_tz_of(t(), &c, key);
    let use_tz = if exit_tz.is_empty() && on { at.clone() } else { exit_tz.to_string() };
    let own = what == "browser" && dedicated(key);
    let lang = match what {
        "browser" => aligned_lang(&country).filter(|_| own && !use_tz.is_empty()).unwrap_or_else(|| browser_lang(key, own)),
        _ => app_lang(t()),
    };
    let tz = if use_tz.is_empty() { system_local_tz() } else { use_tz.clone() };
    let s = Sides { country, exit_tz: at.clone(), tz, lang };
    let Some(sig) = s.sign() else {
        let gaps = s.gaps(tz_said).join("；");
        sh(&[("EM_STATE", if gaps.is_empty() { "ok" } else { "unknown" }), ("EM_TZ", &use_tz), ("EM_TEXT", &gaps)]);
        return Ok(());
    };
    let id = acct_id(key, t());
    let mut ok = muted(t(), &c, key);
    ok.extend(seen.split(',').filter_map(|x| x.strip_prefix(&id)?.strip_prefix(':')).map(|x| x.to_string()));
    if covered(&sig, &ok) {
        sh(&[("EM_STATE", "muted"), ("EM_TZ", &use_tz)]);
        return Ok(());
    }
    let (tz_bad, lang_bad) = (s.tz() == Verdict::Differs, s.lang() == Verdict::Differs);
    let app = t().app_label;
    let it = if what == "browser" { "浏览器".to_string() } else { format!(" {app} ") };
    let has = [tz_bad.then(|| format!("时区是 {}", s.tz)), lang_bad.then(|| format!("语言是 {}", s.lang))];
    let has = has.into_iter().flatten().collect::<Vec<_>>().join("，");
    // 打开「时区跟出口」能对上哪几样：时区；独立浏览器的语言也跟着
    let follow = if !on && (tz_bad || own) { at } else { String::new() };
    let (both, label) = match (follow.is_empty(), own) {
        (true, _) => ("", ""),
        (_, true) => ("时区、浏览器的语言", "用出口的时区和语言打开，以后都这样"),
        _ => ("时区", "用出口的时区打开，以后都这样"),
    };
    let mut how = Vec::new();
    if !follow.is_empty() {
        how.push(format!("「时区跟出口」关着：打开它，以后这个账号的浏览器和 App 都照出口所在地来（{both}）"));
    }
    if lang_bad && (follow.is_empty() || !own) {
        how.push(match what {
            "browser" => "语言在这个浏览器的「设置 → 语言」里改：把英语，或者出口那里的语言放到第一个".to_string(),
            _ => format!("语言在「系统设置 → 通用 → 语言与地区」里改，能单独给 {app} 设"),
        });
    }
    sh(&[
        ("EM_STATE", "mismatch"),
        ("EM_TZ", &use_tz),
        ("EM_SIG", &sig),
        ("EM_SCOPE", &format!("{id}:{sig}")),
        ("EM_TITLE", &format!("{} 的{it}和出口对不上", name_of(key))),
        ("EM_TEXT", &format!("{has}，出口在 {}", s.place())),
        ("EM_HOW", &how.join("；")),
        ("EM_FOLLOW", &follow),
        ("EM_LABEL", label),
    ]);
    Ok(())
}

/// 以后不再问：记下对不上的这一条
fn keep(key: &str, sig: &str) -> R<()> {
    let _lock = Lock::acquire()?;
    let (_, table, _) = ctx()?;
    need(&table, key)?;
    let c = cfg_load()?;
    let st = t().state(&c, true);
    let mut all = muted(t(), &c, key);
    all.retain(|s| s != sig);
    all.push(sig.to_string());
    let kept = all.split_off(all.len().saturating_sub(OK_MAX));
    let map = st.dict(OK).unwrap_or_default();
    map.set(acct_id(key, t()), str_list(kept));
    st.set(OK, map);
    cfg_save(&c)?;
    crate::cmd::remote::status_kick(); // 手机上账号那一页的那句话跟着变
    Ok(())
}

/// `exit-match look browser|app <账号> <这次打开要带的时区，没有是空的> [这次已经同意过的（几个 EM_SCOPE，逗号隔开） [没拿到出口的时区已经说过了（1）]]`：见 `look`。
/// `exit-match keep <账号> <对不上的那一条>`：以后不再问。
/// `exit-match say <账号>`：一句给人看的（cca check、cca tz）；对得上、还没测过的、Linux 上什么都不打
pub fn cmd_exit_match(args: &[String]) -> R<()> {
    arity("cmd_exit_match", args, 2, 6)?;
    match (args[0].as_str(), args.len()) {
        ("look", 4..=6) if matches!(args[1].as_str(), "browser" | "app") => {
            look(&args[1], &args[2], &args[3], arg(args, 4, ""), !arg(args, 5, "").is_empty())
        }
        ("keep", 3) => keep(&args[1], &args[2]),
        ("say", 2) if !cfg!(target_os = "macos") => Ok(()),
        ("say", 2) => {
            let (c, table, _) = ctx()?;
            need(&table, &args[1])?;
            let health = health_view(&args[1], &table.at(&args[1]), time());
            let said = state_view(t(), &c, &args[1], health.as_ref(), dedicated(&args[1])).as_dict().and_then(|d| d.str("message"));
            if let Some(s) = said.filter(|s| !s.is_empty()) {
                out!("{s}");
            }
            Ok(())
        }
        _ => die("用法：exit-match look browser|app <账号> <时区> [同意过的 [说过了]] | keep <账号> <对不上的> | say <账号>"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sides(country: &str, exit_tz: &str, tz: &str, lang: &str) -> Sides {
        Sides { country: country.into(), exit_tz: exit_tz.into(), tz: tz.into(), lang: lang.into() }
    }

    #[test]
    fn timezones_are_compared_by_zone_not_by_clock() {
        let of = |cc: &str, at: &str, tz: &str| sides(cc, at, tz, "").tz();
        assert_eq!(of("US", "America/Los_Angeles", "America/Los_Angeles"), Verdict::Same);
        assert_eq!(of("US", "America/Los_Angeles", "Asia/Taipei"), Verdict::Differs);
        assert_eq!(of("US", "America/Los_Angeles", "America/New_York"), Verdict::Differs, "同一个国家的另一个时区");
        assert_eq!(of("HK", "Asia/Hong_Kong", "Asia/Shanghai"), Verdict::Differs, "钟点一样，网页看得到的名字不一样");
        // 旧名字是时区库里的一份拷贝：macOS 自带；Debian 13 起挪进了 tzdata-legacy（测试机的镜像装了它），没装的机器上
        // 系统根本不认这个名字（valid_tz 先就拦下了，碰不到这里）
        assert_eq!(of("IN", "Asia/Kolkata", "Asia/Calcutta"), Verdict::Same, "旧名字（时区库里要有 Asia/Calcutta）");
        assert_eq!(of("US", "America/Los_Angeles", ""), Verdict::Unknown, "读不到这台 Mac 的时区");
    }

    /// 没拿到出口具体的时区：照那个国家有哪几个时区说，说不准的不当成对得上
    #[test]
    fn without_the_exit_zone_the_country_decides() {
        let of = |cc: &str, tz: &str| sides(cc, "", tz, "").tz();
        assert_eq!(of("US", "Asia/Taipei"), Verdict::Differs);
        assert_eq!(of("US", "America/Chicago"), Verdict::Unknown, "美国有好几个时区");
        assert_eq!(of("TW", "Asia/Taipei"), Verdict::Same);
        assert_eq!(of("", "Asia/Taipei"), Verdict::Unknown);
        assert_eq!(of("ZZ", "Asia/Taipei"), Verdict::Unknown, "zone.tab 里没有的");
    }

    #[test]
    fn languages_people_there_use_pass() {
        let of = |cc: &str, lang: &str| sides(cc, "", "", lang).lang();
        for (cc, lang) in
            [("US", "zh-TW"), ("US", "es-419"), ("JP", "en-US"), ("JP", "ja"), ("HK", "zh-Hant-HK"), ("HK", "yue"), ("NO", "nb-NO")]
        {
            assert_eq!(of(cc, lang), Verdict::Same, "{cc} {lang}");
        }
        for (cc, lang) in [("JP", "zh-TW"), ("DE", "zh_CN"), ("KR", "ja-JP"), ("TW", "ja")] {
            assert_eq!(of(cc, lang), Verdict::Differs, "{cc} {lang}");
        }
        for (cc, lang) in [("US", ""), ("", "zh-TW"), ("ZZ", "zh-TW")] {
            assert_eq!(of(cc, lang), Verdict::Unknown, "{cc} {lang}");
        }
    }

    /// 没比成的一样一句，比成了的一句都不说：不管哪几样凑在一起，句数都等于说不准的有几样
    #[test]
    fn gaps_name_exactly_what_was_not_compared() {
        let la = "America/Los_Angeles";
        let of = |cc: &str, at: &str, tz: &str, lang: &str| sides(cc, at, tz, lang).gaps(false).join("；");
        assert_eq!(of("LY", "Africa/Tripoli", "Africa/Tripoli", "en-US"), "", "英语哪里都算：不用知道那里用什么语言");
        assert_eq!(of("LY", "Africa/Tripoli", "Africa/Tripoli", "zh-TW"), "不知道 LY 那里用什么语言，没法比对语言");
        assert_eq!(of("US", la, la, ""), "读不到系统的语言设置，没法比对语言", "读不到的不当成对得上");
        assert_eq!(of("", la, la, "zh-TW"), "没拿到出口在哪个国家、地区，没法比对语言");
        assert_eq!(of("US", la, "", "zh-TW"), "读不到这台 Mac 的时区，没法比对时区");
        assert_eq!(of("US", "", la, ""), "没拿到出口所在地的时区，没法比对时区；读不到系统的语言设置，没法比对语言");
        let (said, both) = (sides("US", "", la, "").gaps(true), sides("US", la, "", "en").gaps(true));
        assert_eq!(said, ["读不到系统的语言设置，没法比对语言"], "时区那一句说过了，语言的照样说");
        assert_eq!(both, ["读不到这台 Mac 的时区，没法比对时区"], "说过的是没拿到出口的时区，不是这一句");
        for cc in ["US", "TW", "LY", "ZZ", ""] {
            for at in [la, "Asia/Taipei", ""] {
                for tz in [la, "Asia/Taipei", ""] {
                    for lang in ["en-US", "zh-TW", "ja", ""] {
                        let s = sides(cc, at, tz, lang);
                        let unknown = [s.tz(), s.lang()].iter().filter(|v| **v == Verdict::Unknown).count();
                        assert_eq!(s.gaps(false).len(), unknown, "{s:?}");
                    }
                }
            }
        }
    }

    /// 独立浏览器跟着出口换的语言（identity.rs 的 languages_for_country）自己不能对不上
    #[test]
    fn the_languages_cca_picks_always_match() {
        let known = "US GB CA AU SG IN CN HK TW JP KR DE FR ES MX BR PT IT NL RU UA TR VN TH ID MY PH AE";
        for cc in known.split(' ') {
            assert!(spoken(cc).is_some(), "{cc} 不在 SPOKEN 里");
            for l in languages_for_country(cc) {
                assert_eq!(sides(cc, "", "", l).lang(), Verdict::Same, "{cc} {l}");
            }
        }
        let codes: Vec<&str> = SPOKEN.split('|').map(|r| r.split(' ').next().unwrap()).collect();
        for (i, cc) in codes.iter().enumerate() {
            assert!(cc.len() == 2 && cc.bytes().all(|b| b.is_ascii_uppercase()), "{cc:?}");
            assert!(!codes[..i].contains(cc), "{cc} 写了两遍");
            assert!(!zones_of(cc).is_empty(), "{cc} 不是国家、地区代码");
        }
    }

    #[test]
    fn consent_is_bound_to_what_differs() {
        let s = sides("US", "America/Los_Angeles", "Asia/Taipei", "zh-TW");
        assert_eq!(s.sign().as_deref(), Some("US:Asia/Taipei:"));
        assert_eq!(sides("JP", "Asia/Tokyo", "Asia/Tokyo", "zh-Hant-TW").sign().as_deref(), Some("JP::zh"));
        assert_eq!(sides("JP", "Asia/Tokyo", "Asia/Taipei", "zh-TW").sign().as_deref(), Some("JP:Asia/Taipei:zh"));
        assert_eq!(sides("US", "America/Los_Angeles", "America/Los_Angeles", "zh-TW").sign(), None);
        let seen = |l: &[&str]| l.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(covered("US:Asia/Taipei:", &seen(&["", "US:Asia/Taipei:"])));
        assert!(covered("JP:Asia/Taipei:zh", &seen(&["JP:Asia/Taipei:", "JP::zh"])), "时区、语言分两次同意的");
        assert!(!covered("JP:Asia/Taipei:zh", &seen(&["JP:Asia/Taipei:"])), "语言还没问过");
        assert!(!covered("JP:Asia/Taipei:", &seen(&["US:Asia/Taipei:"])), "出口换了国家");
        assert!(!covered("US:Europe/Paris:", &seen(&["US:Asia/Taipei:"])), "这台 Mac 换了时区");
        assert!(!covered("US:Asia/Taipei:", &seen(&[""])));
    }

    #[test]
    fn the_exit_comes_from_a_check_that_still_applies() {
        let h = |applies: bool, kind: &str, cc: &str, tz: V| dict! { "applies" => applies, "kind" => kind, "country" => cc, "timezone" => tz };
        let la = || V::from("America/Los_Angeles");
        let side = |h: Dict| exit_side(Some(&h));
        assert_eq!(side(h(true, "exit", "us", la())), ("US".into(), "America/Los_Angeles".into()));
        assert_eq!(side(h(true, "exit", "US", V::None)), ("US".into(), String::new()), "没拿到时区");
        assert_eq!(side(h(true, "exit", "US", V::from("../../etc/passwd"))), ("US".into(), String::new()));
        assert_eq!(side(h(false, "exit", "US", la())), Default::default(), "换过节点");
        assert_eq!(side(h(true, "api", "US", la())), Default::default());
        assert_eq!(exit_side(None), Default::default());
    }

    #[test]
    fn first_language_of_a_list() {
        assert_eq!(first_of("zh-TW,zh,en-US,en").as_deref(), Some("zh-TW"));
        assert_eq!(first_of(" en-US;q=0.9, en").as_deref(), Some("en-US"));
        assert_eq!(first_of(""), None);
    }
}
