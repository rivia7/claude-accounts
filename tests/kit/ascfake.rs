//! 假的 App Store Connect API，给 `cca-core testflight-*` 的测试（tests/testflight.rs）。照苹果的 OpenAPI 规范（4.6）回 JSON:API 的文档，
//! 每个请求都核对：
//!
//! - 令牌：ES256 的 JWT，头只有 alg（ES256）、kid（密钥编号）、typ（JWT），内容 iss（Issuer ID）、aud（appstoreconnect-v1）、iat、exp
//!   （20 分钟以内过期），签名拿 .p8 的公钥验；不对回 401 NOT_AUTHORIZED
//! - 路径和查询参数：只认 testflight-* 用到的那几条，参数名、取值照规范（include、sort 的取值，limit 的上限）；不认识的回 400
//!   PARAMETER_ERROR.INVALID、404 NOT_FOUND。规范（4.6.1）里还有、线上已经不认的 /v1/apps/{id}/appEncryptionDeclarations 照线上回 404
//!   PATH_ERROR（2026-12-03 实测），列加密说明要用 /v1/appEncryptionDeclarations?filter[app]=…
//! - 请求体：Content-Type 是 application/json，data 的 type、id、attributes、relationships 照规范的 *CreateRequest / *UpdateRequest，
//!   多写了不认识的项也不行（409 ENTITY_ERROR）
//!
//! 这几种算客户端写错了，记进 [`FakeAsc::complaints`]（好好的一次运行，这里应该是空的）；照规矩回的拒绝（重复的语言、构建还没
//! 处理完、外部测试的信息没填）不算。
//!
//! 状态在 [`State`] 里：一个 App、几个构建、加密说明、测试组。新传的构建（[`Build::new_upload`]）照「构建列表被问到第几次」往前走：
//! 先是查不到（hidden），再是 PROCESSING，再是 VALID（或者 FAILED、INVALID）；处理完、没答出口合规的内部测试的状态是
//! MISSING_EXPORT_COMPLIANCE，答了（PATCH 构建）变成 [`State::after_answer`]。
//! 外部测试的状态跟着走：没答是 MISSING_EXPORT_COMPLIANCE，答了是 READY_FOR_BETA_SUBMISSION，交了审核（POST betaAppReviewSubmissions）
//! 是 WAITING_FOR_BETA_REVIEW，下一次问构建列表时照 [`State::review`] 过了（在外部测试组里是 IN_BETA_TESTING，不在是 BETA_APPROVED）、
//! 没过（BETA_REJECTED）或者接着等；外部测试的信息没填（[`Review::Unfilled`]）交不了。做过的每个请求记一行 `方法 路径`（[`FakeAsc::log`]）。

use crate::crypto;
use crate::httpd::{self, Request, Response};
use crate::json::{self, Obj, Style, Value};
use crate::tlsd::Acceptor;
use crate::{list, obj, pki};
use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_FIXED};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{SystemTime, UNIX_EPOCH};

/// 测试用的密钥编号、Issuer ID
pub const KEY_ID: &str = "KEYID12345";
pub const ISSUER: &str = "69a6de70-79a7-47e3-e053-5b8c7c11a4d1";

/// GET /v1/builds 的 include 认的（规范里的枚举）
const BUILD_INCLUDES: [&str; 12] = [
    "preReleaseVersion",
    "individualTesters",
    "betaGroups",
    "betaBuildLocalizations",
    "appEncryptionDeclaration",
    "betaAppReviewSubmission",
    "app",
    "buildBetaDetail",
    "appStoreVersion",
    "icons",
    "buildBundles",
    "buildUpload",
];

/// 验令牌用的：密钥编号、Issuer ID、.p8 的公钥（04 X Y）
#[derive(Clone, Debug)]
pub struct Keys {
    pub key_id: String,
    pub issuer: String,
    pub public: Vec<u8>,
}

/// 一份加密说明（App Encryption Declaration）
#[derive(Clone, Debug)]
pub struct Decl {
    pub id: String,
    /// appEncryptionDeclarationState：CREATED、IN_REVIEW、APPROVED、REJECTED、INVALID、EXPIRED
    pub state: String,
    pub proprietary: bool,
    pub third_party: bool,
    pub french: bool,
    pub exempt: bool,
    pub code: String,
}

impl Decl {
    /// 照定下来的答法的那一种：不含专有算法、含标准算法、不在法国、批准了
    pub fn standard(id: &str) -> Decl {
        Decl {
            id: id.into(),
            state: "APPROVED".into(),
            proprietary: false,
            third_party: true,
            french: false,
            exempt: false,
            code: format!("code-{id}"),
        }
    }
}

/// 一个测试组
#[derive(Clone, Debug)]
pub struct Group {
    pub id: String,
    pub name: String,
    pub internal: bool,
    /// hasAccessToAllBuilds：自动拿到新构建
    pub all_builds: bool,
    /// 组里的构建（编号）
    pub builds: Vec<String>,
    /// 外部测试组开着的公开链接
    pub link: Option<String>,
}

/// 一个构建的「测试内容」（betaBuildLocalization）
#[derive(Clone, Debug, PartialEq)]
pub struct Loc {
    pub id: String,
    pub locale: String,
    pub whats_new: Option<String>,
}

/// 一个构建
#[derive(Clone, Debug)]
pub struct Build {
    pub id: String,
    /// 构建号
    pub version: String,
    /// uploadedDate（排先后用：照字面比，测试里都写成一样的格式）
    pub uploaded: String,
    /// processingState
    pub processing: String,
    /// usesNonExemptEncryption：None 是没答
    pub nonexempt: Option<bool>,
    /// 连着的加密说明
    pub decl: Option<String>,
    /// buildBetaDetail 的 internalBuildState
    pub internal: String,
    /// buildBetaDetail 的 externalBuildState
    pub external: String,
    pub expired: bool,
    pub locs: Vec<Loc>,
    /// 接下来几次构建列表里查不到它
    pub hidden: u32,
    /// 出现以后还有几次是 PROCESSING（再下一次就处理完了）
    pub processing_for: u32,
    /// 处理完是什么：VALID、FAILED、INVALID
    pub outcome: String,
}

impl Build {
    /// 处理完、答过出口合规、在测试的一个旧构建
    pub fn answered(id: &str, version: &str, uploaded: &str, nonexempt: bool, decl: Option<&str>) -> Build {
        Build {
            id: id.into(),
            version: version.into(),
            uploaded: uploaded.into(),
            processing: "VALID".into(),
            nonexempt: Some(nonexempt),
            decl: decl.map(String::from),
            internal: "IN_BETA_TESTING".into(),
            external: "IN_BETA_TESTING".into(),
            expired: false,
            locs: Vec::new(),
            hidden: 0,
            processing_for: 0,
            outcome: "VALID".into(),
        }
    }

    /// 刚传上去的：前 hidden 次构建列表里查不到，出现以后 processing_for 次是 PROCESSING，再下一次是 outcome
    pub fn new_upload(id: &str, version: &str, uploaded: &str, hidden: u32, processing_for: u32, outcome: &str) -> Build {
        Build {
            id: id.into(),
            version: version.into(),
            uploaded: uploaded.into(),
            processing: "PROCESSING".into(),
            nonexempt: None,
            decl: None,
            internal: "PROCESSING".into(),
            external: "PROCESSING".into(),
            expired: false,
            locs: Vec::new(),
            hidden,
            processing_for,
            outcome: outcome.into(),
        }
    }
}

/// 交了外部测试的审核（Beta App Review）以后怎么样
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Review {
    /// 下一次问构建列表时就过了（同一个版本审过的，后面的构建常常这样）
    Pass,
    /// 一直在等审核
    Hold,
    /// 下一次问构建列表时没过
    Reject,
    /// 交不了：外部测试的信息（Beta 版 App 说明、反馈邮箱、联系人）没填
    Unfilled,
}

/// 假的 App Store Connect 里的东西
#[derive(Debug)]
pub struct State {
    pub app_id: String,
    pub bundle: String,
    pub name: String,
    pub locale: String,
    /// 构建（先后不要紧：列的时候照 uploaded 排）
    pub builds: Vec<Build>,
    pub decls: Vec<Decl>,
    pub groups: Vec<Group>,
    /// 答了出口合规以后内部测试的状态（默认 READY_FOR_BETA_TESTING；测「答了还是缺」时写 MISSING_EXPORT_COMPLIANCE）
    pub after_answer: String,
    /// 交了外部测试的审核以后怎么样（默认 [`Review::Pass`]）
    pub review: Review,
    /// 接下来这么多个请求回 503（测再试）
    pub fail_next: u32,
    /// 做过的请求：`方法 路径`
    pub log: Vec<String>,
    /// 客户端写错了的地方
    pub complaints: Vec<String>,
    /// 收到的令牌
    pub tokens: Vec<String>,
    next: u32,
}

impl State {
    /// 一个 App（套装 ID、名字、主语言），别的都是空的
    pub fn new(bundle: &str, name: &str, locale: &str) -> State {
        State {
            app_id: "1234567890".into(),
            bundle: bundle.into(),
            name: name.into(),
            locale: locale.into(),
            builds: Vec::new(),
            decls: Vec::new(),
            groups: Vec::new(),
            after_answer: "READY_FOR_BETA_TESTING".into(),
            review: Review::Pass,
            fail_next: 0,
            log: Vec::new(),
            complaints: Vec::new(),
            tokens: Vec::new(),
            next: 0,
        }
    }

    pub fn build(&self, id: &str) -> &Build {
        self.builds.iter().find(|b| b.id == id).unwrap_or_else(|| panic!("没有构建 {id}"))
    }

    pub fn group(&self, id: &str) -> &Group {
        self.groups.iter().find(|g| g.id == id).unwrap_or_else(|| panic!("没有测试组 {id}"))
    }

    /// 构建列表被问了一次：新传的往前走一步。给出这一次还查不到的那几个
    fn tick(&mut self) -> Vec<String> {
        let mut unseen = Vec::new();
        for b in &mut self.builds {
            if b.hidden > 0 {
                b.hidden -= 1;
                unseen.push(b.id.clone());
            } else if b.processing == "PROCESSING" {
                if b.processing_for > 0 {
                    b.processing_for -= 1;
                } else {
                    b.processing = b.outcome.clone();
                    let (internal, external) = match (b.processing.as_str(), b.nonexempt) {
                        ("VALID", None) => ("MISSING_EXPORT_COMPLIANCE", "MISSING_EXPORT_COMPLIANCE"),
                        ("VALID", Some(_)) => ("READY_FOR_BETA_TESTING", "READY_FOR_BETA_SUBMISSION"),
                        _ => ("PROCESSING_EXCEPTION", "PROCESSING_EXCEPTION"),
                    };
                    b.internal = internal.into();
                    b.external = external.into();
                }
            } else if b.external == "WAITING_FOR_BETA_REVIEW" {
                let outside = self.groups.iter().any(|g| !g.internal && g.builds.contains(&b.id));
                match self.review {
                    Review::Pass => b.external = if outside { "IN_BETA_TESTING" } else { "BETA_APPROVED" }.into(),
                    Review::Reject => b.external = "BETA_REJECTED".into(),
                    Review::Hold | Review::Unfilled => {}
                }
            }
        }
        unseen
    }
}

/// 跑着的假 App Store Connect；丢掉就停
pub struct FakeAsc {
    state: Arc<Mutex<State>>,
    _srv: httpd::Server,
    /// `https://127.0.0.1:端口`
    pub url: String,
    /// 签它的证书的证书机构（给 --ca）
    pub ca: PathBuf,
}

impl FakeAsc {
    /// 在 127.0.0.1 的空闲端口上起（HTTPS：dir 下现造测试的证书机构和证书）
    pub fn start(dir: &Path, keys: Keys, state: State) -> FakeAsc {
        pki::make_ca_cert(dir);
        let acceptor = Acceptor::from_pem_files(&dir.join("cert.pem"), &dir.join("key.pem"))
            .unwrap_or_else(|e| panic!("假的 App Store Connect 的证书用不了：{e}"));
        let state = Arc::new(Mutex::new(state));
        let shared = state.clone();
        let srv = httpd::Server::bind(("127.0.0.1", 0))
            .and_then(|s| s.tls(acceptor).start(move |req| handle(&shared, &keys, req)))
            .unwrap_or_else(|e| panic!("假的 App Store Connect 起不来：{e}"));
        let url = format!("https://127.0.0.1:{}", srv.port());
        FakeAsc { state, _srv: srv, url, ca: dir.join("ca.pem") }
    }

    pub fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 做过的请求：`方法 路径`
    pub fn log(&self) -> Vec<String> {
        self.state().log.clone()
    }

    /// 改了东西的那几个（不是 GET 的）
    pub fn writes(&self) -> Vec<String> {
        self.log().into_iter().filter(|l| !l.starts_with("GET ")).collect()
    }

    pub fn complaints(&self) -> Vec<String> {
        self.state().complaints.clone()
    }

    pub fn tokens(&self) -> Vec<String> {
        self.state().tokens.clone()
    }
}

// ---- 一个请求 ----

/// 没成的请求：Bad 是客户端写错了（记进 complaints），Refuse 是照规矩拒绝
enum Fail {
    Bad(u16, &'static str, String),
    Refuse(u16, &'static str, String),
}

type Out = Result<Response, Fail>;

fn bad<T>(status: u16, code: &'static str, why: impl Into<String>) -> Result<T, Fail> {
    Err(Fail::Bad(status, code, why.into()))
}

fn refuse<T>(status: u16, code: &'static str, why: impl Into<String>) -> Result<T, Fail> {
    Err(Fail::Refuse(status, code, why.into()))
}

fn now() -> i64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

fn reply(status: u16, v: &Value) -> Response {
    Response::new(status).header("Content-Type", "application/json").body(json::dumps(v, &Style::compact()))
}

fn error(status: u16, code: &str, detail: &str) -> Response {
    let title = match status {
        401 => "Authentication credentials are missing or invalid.",
        400 => "A parameter has an invalid value",
        404 => "The specified resource does not exist",
        _ => "The request entity is not valid",
    };
    let e = obj! { "id" => crypto::uuid4(), "status" => status.to_string(), "code" => code, "title" => title, "detail" => detail };
    reply(status, &obj! { "errors" => list![e] })
}

/// %XX 解开（+ 不当空格）
fn unquote(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        match (b[i], b.get(i + 1).copied().and_then(hex), b.get(i + 2).copied().and_then(hex)) {
            (b'%', Some(h), Some(l)) => {
                out.push((h * 16 + l) as u8);
                i += 3;
            }
            (c, _, _) => {
                out.push(c);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 路径、解开的查询参数
fn split(target: &str) -> (String, Vec<(String, String)>) {
    let (path, q) = target.split_once('?').unwrap_or((target, ""));
    let params = q
        .split('&')
        .filter(|p| !p.is_empty())
        .map(|p| {
            let (k, v) = p.split_once('=').unwrap_or((p, ""));
            (unquote(k), unquote(v))
        })
        .collect();
    (path.to_string(), params)
}

fn handle(st: &Mutex<State>, keys: &Keys, req: &Request) -> Response {
    let mut s = st.lock().unwrap_or_else(PoisonError::into_inner);
    let (path, q) = split(&req.path);
    s.log.push(format!("{} {path}", req.method));
    let token = req.header("Authorization").and_then(|h| h.strip_prefix("Bearer ")).unwrap_or_default().to_string();
    s.tokens.push(token.clone());
    if let Err(why) = jwt_check(keys, &token, now()) {
        s.complaints.push(format!("{} {path}：令牌 {why}", req.method));
        return error(
            401,
            "NOT_AUTHORIZED",
            "Provide a properly configured and signed bearer token, and make sure that it has not expired.",
        );
    }
    if s.fail_next > 0 {
        s.fail_next -= 1;
        return error(503, "SERVICE_UNAVAILABLE", "try again later");
    }
    match route(&mut s, req, &path, &q) {
        Ok(r) => r,
        Err(Fail::Bad(status, code, why)) => {
            s.complaints.push(format!("{} {path}：{why}", req.method));
            error(status, code, &why)
        }
        Err(Fail::Refuse(status, code, why)) => error(status, code, &why),
    }
}

/// 令牌验得过没有：不过是为什么
fn jwt_check(keys: &Keys, token: &str, now: i64) -> Result<(), String> {
    let parts: Vec<&str> = token.split('.').collect();
    let &[head, claims, sig] = parts.as_slice() else { return Err("不是三段".into()) };
    let part = |p: &str| crypto::b64url_nopad_decode(p).ok().and_then(|raw| json::parse_bytes(&raw).ok());
    let (Some(h), Some(c)) = (part(head), part(claims)) else { return Err("头、内容解不开".into()) };
    let hk: Vec<&str> = h.as_obj().map(|o| o.keys().collect()).unwrap_or_default();
    if hk != ["alg", "kid", "typ"] {
        return Err(format!("头里是 {hk:?}"));
    }
    if (h.path(&["alg"]).as_str(), h.path(&["kid"]).as_str(), h.path(&["typ"]).as_str())
        != (Some("ES256"), Some(keys.key_id.as_str()), Some("JWT"))
    {
        return Err(format!("头不对：{}", json::dumps(&h, &Style::compact())));
    }
    let mut ck: Vec<&str> = c.as_obj().map(|o| o.keys().collect()).unwrap_or_default();
    ck.sort_unstable();
    if ck != ["aud", "exp", "iat", "iss"] {
        return Err(format!("内容里是 {ck:?}"));
    }
    if c.path(&["iss"]).as_str() != Some(keys.issuer.as_str()) || c.path(&["aud"]).as_str() != Some("appstoreconnect-v1") {
        return Err(format!("iss、aud 不对：{}", json::dumps(&c, &Style::compact())));
    }
    let (Some(iat), Some(exp)) = (c.path(&["iat"]).as_i64(), c.path(&["exp"]).as_i64()) else {
        return Err("iat、exp 不是整数".into());
    };
    if iat > now + 60 || exp <= now || exp - now > 20 * 60 || exp - iat > 20 * 60 || exp <= iat {
        return Err(format!("时间不对：iat {iat}、exp {exp}、现在 {now}"));
    }
    let sig = crypto::b64url_nopad_decode(sig).map_err(|e| format!("签名解不开：{e}"))?;
    let signed = format!("{head}.{claims}");
    UnparsedPublicKey::new(&ECDSA_P256_SHA256_FIXED, &keys.public)
        .verify(signed.as_bytes(), &sig)
        .map_err(|_| "签名验不过".to_string())
}

/// 查询参数只能是这几个、每个只写一次
fn params(q: &[(String, String)], allowed: &[&str]) -> Result<(), Fail> {
    for (i, (k, _)) in q.iter().enumerate() {
        if !allowed.contains(&k.as_str()) {
            return bad(400, "PARAMETER_ERROR.INVALID", format!("'{k}' is not a valid parameter for this request"));
        }
        if q[..i].iter().any(|(x, _)| x == k) {
            return bad(400, "PARAMETER_ERROR.INVALID", format!("'{k}' is given twice"));
        }
    }
    Ok(())
}

fn param<'a>(q: &'a [(String, String)], k: &str) -> Option<&'a str> {
    q.iter().find(|(x, _)| x == k).map(|(_, v)| v.as_str())
}

/// limit 这类：没写是 default，写了要是 1..=max 的整数
fn limit(q: &[(String, String)], k: &str, default: usize, max: usize) -> Result<usize, Fail> {
    match param(q, k) {
        None => Ok(default),
        Some(v) => match v.parse::<usize>() {
            Ok(n) if (1..=max).contains(&n) => Ok(n),
            _ => bad(400, "PARAMETER_ERROR.INVALID", format!("'{v}' is not a valid value for {k}")),
        },
    }
}

fn route(s: &mut State, req: &Request, path: &str, q: &[(String, String)]) -> Out {
    let segs: Vec<&str> = path.trim_start_matches('/').split('/').collect();
    match (req.method.as_str(), segs.as_slice()) {
        ("GET", ["v1", "apps"]) => apps(s, q),
        ("GET", ["v1", "builds"]) => builds(s, q),
        ("GET", ["v1", "apps", _, "appEncryptionDeclarations"]) => {
            bad(404, "PATH_ERROR", "The relationship 'appEncryptionDeclarations' does not exist")
        }
        ("GET", ["v1", "appEncryptionDeclarations"]) => decls(s, q),
        ("GET", ["v1", "apps", id, "betaGroups"]) => groups(s, id, q),
        ("POST", ["v1", "betaBuildLocalizations"]) => create_loc(s, req, q),
        ("PATCH", ["v1", "betaBuildLocalizations", id]) => update_loc(s, id, req, q),
        ("PATCH", ["v1", "builds", id]) => update_build(s, id, req, q),
        ("POST", ["v1", "betaGroups", id, "relationships", "builds"]) => add_to_group(s, id, req, q),
        ("POST", ["v1", "betaAppReviewSubmissions"]) => submit_review(s, req, q),
        _ => bad(404, "NOT_FOUND", format!("没有这条路径：{} {path}", req.method)),
    }
}

// ---- 读 ----

fn links(path: &str) -> Value {
    obj! { "self" => format!("https://api.appstoreconnect.apple.com{path}") }
}

fn app_json(s: &State) -> Value {
    obj! {
        "type" => "apps", "id" => s.app_id.clone(),
        "attributes" => obj! { "name" => s.name.clone(), "bundleId" => s.bundle.clone(), "sku" => "cca", "primaryLocale" => s.locale.clone() },
        "links" => links(&format!("/v1/apps/{}", s.app_id)),
    }
}

fn apps(s: &mut State, q: &[(String, String)]) -> Out {
    params(q, &["filter[bundleId]", "limit", "fields[apps]", "include"])?;
    limit(q, "limit", 50, 200)?;
    let data: Vec<Value> = match param(q, "filter[bundleId]") {
        Some(b) if b.split(',').any(|x| x == s.bundle) => vec![app_json(s)],
        Some(_) => Vec::new(),
        None => vec![app_json(s)],
    };
    Ok(reply(200, &obj! { "data" => data, "links" => links("/v1/apps") }))
}

fn decl_json(d: &Decl) -> Value {
    obj! {
        "type" => "appEncryptionDeclarations", "id" => d.id.clone(),
        "attributes" => obj! {
            "appDescription" => "cca", "createdDate" => "2026-11-20T08:00:00.000+00:00", "usesEncryption" => true, "exempt" => d.exempt,
            "containsProprietaryCryptography" => d.proprietary, "containsThirdPartyCryptography" => d.third_party,
            "availableOnFrenchStore" => d.french, "platform" => "IOS", "uploadedDate" => Value::Null, "documentUrl" => Value::Null,
            "documentName" => Value::Null, "documentType" => Value::Null, "appEncryptionDeclarationState" => d.state.clone(),
            "codeValue" => d.code.clone(),
        },
        "links" => links(&format!("/v1/appEncryptionDeclarations/{}", d.id)),
    }
}

fn group_json(g: &Group) -> Value {
    obj! {
        "type" => "betaGroups", "id" => g.id.clone(),
        "attributes" => obj! {
            "name" => g.name.clone(), "createdDate" => "2026-11-01T08:00:00.000+00:00", "isInternalGroup" => g.internal,
            "hasAccessToAllBuilds" => g.all_builds, "publicLinkEnabled" => g.link.is_some(),
            "publicLinkId" => g.link.as_ref().and_then(|l| l.rsplit('/').next()).map_or(Value::Null, |x| Value::from(x.to_string())),
            "publicLinkLimitEnabled" => false, "publicLinkLimit" => Value::Null,
            "publicLink" => g.link.clone().map_or(Value::Null, Value::from), "feedbackEnabled" => true,
            "iosBuildsAvailableForAppleSiliconMac" => false, "iosBuildsAvailableForAppleVision" => false,
        },
        "links" => links(&format!("/v1/betaGroups/{}", g.id)),
    }
}

fn loc_json(l: &Loc) -> Value {
    obj! {
        "type" => "betaBuildLocalizations", "id" => l.id.clone(),
        "attributes" => obj! { "whatsNew" => l.whats_new.clone(), "locale" => l.locale.clone() },
        "links" => links(&format!("/v1/betaBuildLocalizations/{}", l.id)),
    }
}

fn ident(typ: &str, id: &str) -> Value {
    obj! { "type" => typ, "id" => id }
}

/// 一个构建；include 里有的关系带上 data，带过来的资源放进 inc
fn build_json(s: &State, b: &Build, include: &[&str], inc: &mut Vec<Value>) -> Value {
    let groups: Vec<&Group> = s.groups.iter().filter(|g| g.builds.contains(&b.id)).collect();
    let mut rel = Obj::new();
    for name in ["preReleaseVersion", "betaGroups", "betaBuildLocalizations", "appEncryptionDeclaration", "buildBetaDetail"] {
        let mut r = Obj::new();
        r.insert("links", obj! { "related" => format!("https://api.appstoreconnect.apple.com/v1/builds/{}/{name}", b.id) });
        if include.contains(&name) {
            let (data, more): (Value, Vec<Value>) = match name {
                "preReleaseVersion" => (
                    ident("preReleaseVersions", "pre-1"),
                    vec![
                        obj! { "type" => "preReleaseVersions", "id" => "pre-1", "attributes" => obj! { "version" => "1.0", "platform" => "IOS" } },
                    ],
                ),
                "betaGroups" => (
                    Value::List(groups.iter().map(|g| ident("betaGroups", &g.id)).collect()),
                    groups.iter().map(|g| group_json(g)).collect(),
                ),
                "betaBuildLocalizations" => (
                    Value::List(b.locs.iter().map(|l| ident("betaBuildLocalizations", &l.id)).collect()),
                    b.locs.iter().map(loc_json).collect(),
                ),
                "appEncryptionDeclaration" => match b.decl.as_ref().and_then(|id| s.decls.iter().find(|d| &d.id == id)) {
                    Some(d) => (ident("appEncryptionDeclarations", &d.id), vec![decl_json(d)]),
                    None => (Value::Null, Vec::new()),
                },
                _ => (
                    ident("buildBetaDetails", &b.id),
                    vec![obj! {
                        "type" => "buildBetaDetails", "id" => b.id.clone(),
                        "attributes" => obj! { "autoNotifyEnabled" => false, "internalBuildState" => b.internal.clone(), "externalBuildState" => b.external.clone() },
                    }],
                ),
            };
            r.insert("data", data);
            for m in more {
                let key = (m.path(&["type"]).str().to_string(), m.path(&["id"]).str().to_string());
                if !inc.iter().any(|x| (x.path(&["type"]).str(), x.path(&["id"]).str()) == (key.0.as_str(), key.1.as_str())) {
                    inc.push(m);
                }
            }
        }
        rel.insert(name, Value::Obj(r));
    }
    obj! {
        "type" => "builds", "id" => b.id.clone(),
        "attributes" => obj! {
            "version" => b.version.clone(), "uploadedDate" => b.uploaded.clone(), "expirationDate" => "2027-03-01T08:00:00-08:00",
            "expired" => b.expired, "minOsVersion" => "17.0", "processingState" => b.processing.clone(),
            "buildAudienceType" => "APP_STORE_ELIGIBLE", "usesNonExemptEncryption" => b.nonexempt,
        },
        "relationships" => Value::Obj(rel),
        "links" => links(&format!("/v1/builds/{}", b.id)),
    }
}

fn builds(s: &mut State, q: &[(String, String)]) -> Out {
    params(
        q,
        &["filter[app]", "filter[version]", "sort", "limit", "include", "limit[betaGroups]", "limit[betaBuildLocalizations]"],
    )?;
    let Some(app) = param(q, "filter[app]") else {
        return bad(400, "PARAMETER_ERROR.REQUIRED", "测试里一定要按 App 筛（filter[app]）");
    };
    let include: Vec<&str> = param(q, "include").map(|v| v.split(',').collect()).unwrap_or_default();
    if let Some(x) = include.iter().find(|x| !BUILD_INCLUDES.contains(x)) {
        return bad(400, "PARAMETER_ERROR.INVALID", format!("'{x}' is not a valid relationship name"));
    }
    let sort = param(q, "sort").unwrap_or("uploadedDate");
    if !["version", "-version", "uploadedDate", "-uploadedDate", "preReleaseVersion", "-preReleaseVersion"].contains(&sort) {
        return bad(400, "PARAMETER_ERROR.INVALID", format!("'{sort}' is not a valid sort"));
    }
    let n = limit(q, "limit", 50, 200)?;
    limit(q, "limit[betaGroups]", 10, 50)?;
    limit(q, "limit[betaBuildLocalizations]", 10, 50)?;
    let unseen = s.tick();
    let version = param(q, "filter[version]");
    let mut list: Vec<&Build> = s
        .builds
        .iter()
        .filter(|b| app == s.app_id && !unseen.contains(&b.id) && version.is_none_or(|v| v.split(',').any(|x| x == b.version)))
        .collect();
    list.sort_by(|a, b| a.uploaded.cmp(&b.uploaded));
    if sort == "-uploadedDate" {
        list.reverse();
    }
    let total = list.len();
    list.truncate(n);
    let mut inc = Vec::new();
    let data: Vec<Value> = list.iter().map(|b| build_json(s, b, &include, &mut inc)).collect();
    let mut doc = obj! { "data" => data };
    if let Value::Obj(o) = &mut doc {
        if !include.is_empty() {
            o.insert("included", inc);
        }
        o.insert("links", links("/v1/builds"));
        o.insert("meta", obj! { "paging" => obj! { "total" => total as i64, "limit" => n as i64 } });
    }
    Ok(reply(200, &doc))
}

fn decls(s: &mut State, q: &[(String, String)]) -> Out {
    params(
        q,
        &[
            "filter[app]",
            "filter[platform]",
            "filter[builds]",
            "limit",
            "include",
            "limit[builds]",
            "fields[appEncryptionDeclarations]",
        ],
    )?;
    limit(q, "limit", 50, 200)?;
    // 加密说明都是这个 App 的：按 App 筛（逗号隔开的几个）时不是它就是空的
    let mine = param(q, "filter[app]").is_none_or(|a| a.split(',').any(|x| x == s.app_id));
    let data: Vec<Value> = if mine { s.decls.iter().map(decl_json).collect() } else { Vec::new() };
    Ok(reply(200, &obj! { "data" => data, "links" => links("/v1/appEncryptionDeclarations") }))
}

fn groups(s: &mut State, id: &str, q: &[(String, String)]) -> Out {
    params(q, &["limit", "fields[betaGroups]"])?;
    limit(q, "limit", 50, 200)?;
    if id != s.app_id {
        return bad(404, "NOT_FOUND", format!("没有 App {id}"));
    }
    let data: Vec<Value> = s.groups.iter().map(group_json).collect();
    Ok(reply(200, &obj! { "data" => data, "links" => links(&format!("/v1/apps/{id}/betaGroups")) }))
}

// ---- 写 ----

/// 请求体的 data（对象）：Content-Type 要是 application/json，整个只有 data 一项
fn body(req: &Request, q: &[(String, String)]) -> Result<Value, Fail> {
    params(q, &[])?;
    if req.header("Content-Type") != Some("application/json") {
        return bad(415, "UNSUPPORTED_MEDIA_TYPE", format!("Content-Type 是 {:?}", req.header("Content-Type")));
    }
    let v = json::parse_bytes(&req.body).map_err(|e| Fail::Bad(400, "ENTITY_UNPROCESSABLE", format!("请求体不是 JSON：{e}")))?;
    match v.as_obj() {
        Some(o) if o.keys().eq(["data"]) => Ok(o.get("data").cloned().unwrap_or(Value::Null)),
        _ => bad(409, "ENTITY_ERROR", "请求体只能有 data 一项"),
    }
}

/// 对象里只能有这几项
fn only(v: &Value, allowed: &[&str], what: &str) -> Result<(), Fail> {
    let Some(o) = v.as_obj() else { return bad(409, "ENTITY_ERROR", format!("{what} 不是对象")) };
    match o.keys().find(|k| !allowed.contains(k)) {
        Some(k) => bad(409, "ENTITY_ERROR.ATTRIBUTE.UNKNOWN", format!("{what} 里不认识 {k}")),
        None => Ok(()),
    }
}

/// {"type": typ, "id": …} 那种：给出 id
fn linkage(v: &Value, typ: &str, what: &str) -> Result<String, Fail> {
    only(v, &["type", "id"], what)?;
    match (v.path(&["type"]).as_str(), v.path(&["id"]).as_str()) {
        (Some(t), Some(id)) if t == typ && !id.is_empty() => Ok(id.to_string()),
        _ => bad(409, "ENTITY_ERROR.RELATIONSHIP.INVALID", format!("{what} 要是 {{type: {typ}, id}}")),
    }
}

fn create_loc(s: &mut State, req: &Request, q: &[(String, String)]) -> Out {
    let d = body(req, q)?;
    only(&d, &["type", "attributes", "relationships"], "data")?;
    if d.path(&["type"]).as_str() != Some("betaBuildLocalizations") {
        return bad(409, "ENTITY_ERROR.TYPE", "type 要是 betaBuildLocalizations");
    }
    let attrs = d.path(&["attributes"]);
    only(attrs, &["whatsNew", "locale"], "attributes")?;
    let Some(locale) = attrs.path(&["locale"]).as_str() else { return bad(409, "ENTITY_ERROR.ATTRIBUTE.REQUIRED", "要 locale") };
    let whats_new = match attrs.get("whatsNew") {
        None | Some(Value::Null) => None,
        Some(Value::Str(t)) => Some(t.clone()),
        Some(_) => return bad(409, "ENTITY_ERROR.ATTRIBUTE.TYPE", "whatsNew 要是字符串"),
    };
    let rels = d.path(&["relationships"]);
    only(rels, &["build"], "relationships")?;
    only(rels.path(&["build"]), &["data"], "relationships.build")?;
    let bid = linkage(rels.path(&["build", "data"]), "builds", "relationships.build.data")?;
    s.next += 1;
    let id = format!("loc-{}", s.next);
    let Some(b) = s.builds.iter_mut().find(|b| b.id == bid && b.hidden == 0) else {
        return bad(409, "ENTITY_ERROR.RELATIONSHIP.INVALID", format!("没有构建 {bid}"));
    };
    if b.locs.iter().any(|l| l.locale == locale) {
        return refuse(409, "ENTITY_ERROR.ATTRIBUTE.INVALID.DUPLICATE", format!("构建 {bid} 已经有 {locale} 的测试内容了"));
    }
    let loc = Loc { id, locale: locale.into(), whats_new };
    b.locs.push(loc.clone());
    Ok(reply(201, &obj! { "data" => loc_json(&loc) }))
}

fn update_loc(s: &mut State, id: &str, req: &Request, q: &[(String, String)]) -> Out {
    let d = body(req, q)?;
    only(&d, &["type", "id", "attributes"], "data")?;
    if d.path(&["type"]).as_str() != Some("betaBuildLocalizations") || d.path(&["id"]).as_str() != Some(id) {
        return bad(409, "ENTITY_ERROR", "type、id 要和路径对上");
    }
    let attrs = d.path(&["attributes"]);
    only(attrs, &["whatsNew"], "attributes")?;
    let Some(text) = attrs.path(&["whatsNew"]).as_str().map(String::from) else {
        return bad(409, "ENTITY_ERROR.ATTRIBUTE.TYPE", "whatsNew 要是字符串");
    };
    let Some(l) = s.builds.iter_mut().flat_map(|b| b.locs.iter_mut()).find(|l| l.id == id) else {
        return bad(404, "NOT_FOUND", format!("没有 {id}"));
    };
    l.whats_new = Some(text);
    let l = l.clone();
    Ok(reply(200, &obj! { "data" => loc_json(&l) }))
}

fn update_build(s: &mut State, id: &str, req: &Request, q: &[(String, String)]) -> Out {
    let d = body(req, q)?;
    only(&d, &["type", "id", "attributes", "relationships"], "data")?;
    if d.path(&["type"]).as_str() != Some("builds") || d.path(&["id"]).as_str() != Some(id) {
        return bad(409, "ENTITY_ERROR", "type、id 要和路径对上");
    }
    let attrs = d.get("attributes").cloned().unwrap_or(Value::Obj(Obj::new()));
    only(&attrs, &["expired", "usesNonExemptEncryption"], "attributes")?;
    let nonexempt = match attrs.get("usesNonExemptEncryption") {
        None => None,
        Some(Value::Bool(x)) => Some(*x),
        Some(_) => return bad(409, "ENTITY_ERROR.ATTRIBUTE.TYPE", "usesNonExemptEncryption 要是 true / false"),
    };
    let mut decl = None;
    if let Some(rels) = d.get("relationships") {
        only(rels, &["appEncryptionDeclaration"], "relationships")?;
        only(rels.path(&["appEncryptionDeclaration"]), &["data"], "relationships.appEncryptionDeclaration")?;
        let did = linkage(rels.path(&["appEncryptionDeclaration", "data"]), "appEncryptionDeclarations", "加密说明")?;
        if !s.decls.iter().any(|x| x.id == did) {
            return bad(409, "ENTITY_ERROR.RELATIONSHIP.INVALID", format!("没有加密说明 {did}"));
        }
        decl = Some(did);
    }
    let after = s.after_answer.clone();
    let Some(b) = s.builds.iter_mut().find(|b| b.id == id && b.hidden == 0) else {
        return bad(404, "NOT_FOUND", format!("没有构建 {id}"));
    };
    if b.processing != "VALID" {
        return refuse(409, "STATE_ERROR", format!("构建 {id} 还没处理完（{}）", b.processing));
    }
    if nonexempt.is_some() {
        b.nonexempt = nonexempt;
    }
    if decl.is_some() {
        b.decl = decl;
    }
    if b.internal == "MISSING_EXPORT_COMPLIANCE" && b.nonexempt.is_some() {
        b.internal = after;
    }
    if b.external == "MISSING_EXPORT_COMPLIANCE" && b.nonexempt.is_some() && b.internal != "MISSING_EXPORT_COMPLIANCE" {
        b.external = "READY_FOR_BETA_SUBMISSION".into();
    }
    let b = b.clone();
    let mut inc = Vec::new();
    Ok(reply(200, &obj! { "data" => build_json(s, &b, &[], &mut inc) }))
}

/// 交外部测试的审核（BetaAppReviewSubmissionCreateRequest：只有 relationships.build）
fn submit_review(s: &mut State, req: &Request, q: &[(String, String)]) -> Out {
    let d = body(req, q)?;
    only(&d, &["type", "relationships"], "data")?;
    if d.path(&["type"]).as_str() != Some("betaAppReviewSubmissions") {
        return bad(409, "ENTITY_ERROR", "type 要是 betaAppReviewSubmissions");
    }
    let rels = d.path(&["relationships"]);
    only(rels, &["build"], "relationships")?;
    only(rels.path(&["build"]), &["data"], "relationships.build")?;
    let bid = linkage(rels.path(&["build", "data"]), "builds", "构建")?;
    let review = s.review;
    let Some(b) = s.builds.iter_mut().find(|b| b.id == bid && b.hidden == 0) else {
        return bad(409, "ENTITY_ERROR.RELATIONSHIP.INVALID", format!("没有构建 {bid}"));
    };
    if b.external != "READY_FOR_BETA_SUBMISSION" {
        return refuse(409, "STATE_ERROR", format!("构建 {bid} 现在交不了外部测试的审核（{}）", b.external));
    }
    if review == Review::Unfilled {
        return refuse(409, "ENTITY_ERROR.RELATIONSHIP.REQUIRED", "外部测试的信息没填：Beta 版 App 说明、反馈邮箱、联系人");
    }
    b.external = "WAITING_FOR_BETA_REVIEW".into();
    let sid = format!("sub-{bid}");
    let attrs = obj! { "betaReviewState" => "WAITING_FOR_REVIEW", "submittedDate" => "2026-12-03T08:00:00-08:00" };
    let rel = obj! { "build" => obj! { "data" => ident("builds", &bid) } };
    let data = obj! {
        "type" => "betaAppReviewSubmissions", "id" => sid.clone(), "attributes" => attrs, "relationships" => rel,
        "links" => links(&format!("/v1/betaAppReviewSubmissions/{sid}")),
    };
    Ok(reply(201, &obj! { "data" => data }))
}

fn add_to_group(s: &mut State, id: &str, req: &Request, q: &[(String, String)]) -> Out {
    let d = body(req, q)?;
    let Some(items) = d.as_list().filter(|l| !l.is_empty()) else { return bad(409, "ENTITY_ERROR", "data 要是构建的列表") };
    let mut ids = Vec::new();
    for x in items {
        let bid = linkage(x, "builds", "data 的一项")?;
        if !s.builds.iter().any(|b| b.id == bid && b.hidden == 0) {
            return bad(409, "ENTITY_ERROR.RELATIONSHIP.INVALID", format!("没有构建 {bid}"));
        }
        ids.push(bid);
    }
    let Some(g) = s.groups.iter_mut().find(|g| g.id == id) else { return bad(404, "NOT_FOUND", format!("没有测试组 {id}")) };
    for bid in ids {
        // 外部测试组：答了出口合规的才加得进去；审过了的加进去就是在测试了
        if let Some(b) = s.builds.iter_mut().find(|b| b.id == bid).filter(|_| !g.internal) {
            if matches!(b.external.as_str(), "PROCESSING" | "MISSING_EXPORT_COMPLIANCE" | "PROCESSING_EXCEPTION") {
                return refuse(409, "STATE_ERROR", format!("构建 {bid} 现在加不进外部测试组（{}）", b.external));
            }
            if b.external == "BETA_APPROVED" {
                b.external = "IN_BETA_TESTING".into();
            }
        }
        if !g.builds.contains(&bid) {
            g.builds.push(bid);
        }
    }
    Ok(Response::new(204))
}
