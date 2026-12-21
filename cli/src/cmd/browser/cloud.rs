//! Team 的云端备份（授权网关的 `/v1/vault/<tid>/<pid>/…`）：在这台 Mac 上用 Team 的密钥加密好才传，云端看不到内容。谁有、请求怎么发、手动的
//! 存和取回在这里；用完自动存、打开前换上别的设备存的新一份在 `sync.rs`。

use super::{
    adir, collect_export_payload, name_now, need_closed, open_payload_bytes, pack, path, put_in, refuse, size_text, sync, t, when,
    Fit,
};
use crate::cmd::team::commercial::{all_team_browser_views, commercial_post, commercial_raw, resolve_in, AccountBrowserAccess};
use crate::cmd::team::plans::label_of;
use crate::py::fail::R;
use crate::py::fs::load_quiet;
use crate::py::json;
use crate::py::obj::{Dict, V};
use crate::py::time::time;
use crate::{dict, out};

/// 这个账号现在用得了云端的哪些：`save` 存得上、也取得回来；`load` 只能取回以前存的（套餐到期了；免费版没有云端，
/// 换成它以前存过的也算）；没有的是空的
pub fn of(a: &AccountBrowserAccess, synced: bool) -> &'static str {
    match &a.grant {
        Some(g) if a.endpoint.is_empty() || !(g.has_cloud() || synced) => "",
        Some(g) if g.saves_cloud_at(time() as i64) => "save",
        Some(_) => "load",
        None => "",
    }
}

/// 能不能存到云端：付费的套餐才有云端备份，到期了的存不上新的。取回、看有哪几份不看这个：以前存的是用户自己的
fn need_plan(a: &AccountBrowserAccess) -> R<()> {
    let Some(g) = a.grant.as_ref().filter(|g| !g.saves_cloud_at(time() as i64)) else { return Ok(()) };
    let (why, how) = if g.has_cloud() {
        (format!("「{}」的 {} 套餐到期了，云端存不上新的（以前存的还取得回来）", a.team_name, label_of(&g.plan)), "续上")
    } else {
        (format!("「{}」是免费版，没有云端备份（这台 Mac 上的备份照常能用）", a.team_name), "换成付费的套餐")
    };
    let next = if a.admin {
        format!("{how}就能存：cca team upgrade {}", &a.tid[..8])
    } else {
        format!("要存的话，请它的管理员{how}")
    };
    refuse("browser_no_cloud", format!("{why}：{next}"))
}

/// 云端的一份（新的在前）
#[derive(Clone, Debug, PartialEq)]
pub struct Version {
    /// `存的时间（秒）-八位`
    pub id: String,
    pub at: i64,
    pub size: u64,
    /// 哪台设备存的：它在 Team 里的编号
    pub dev: String,
    /// 用完浏览器自动存的；以前的网关不说，是 None
    pub auto: Option<bool>,
}

/// 存的时候还要网关做的（`put`）
#[derive(Clone, Copy, Default)]
pub struct Put<'a> {
    /// 最新的一份还是这一份才存（空的是还没有存过）；不是的没存上，重新看一遍再定。以前的网关不认得：照存
    pub expect: Option<&'a str>,
    /// 自动存的：同一台设备一天里自动存的只留最后一份，不挤掉以前的
    pub auto: bool,
}

/// 一个账号在云端的那一处
pub struct Vault {
    pub access: AccountBrowserAccess,
    meta: Dict,
}

impl Vault {
    /// 这个账号在云端的那一处；用不了的说清楚为什么
    pub fn open(email: &str) -> R<Vault> {
        match resolve_in(&all_team_browser_views(), t(), email) {
            Ok(Some(a)) => Vault::of(a),
            Ok(None) => refuse(
                "browser_no_cloud",
                format!("{} 还用不了云端：云端备份只给启用了独立浏览器的账号（cca browser setup）", name_now()),
            ),
            Err((_, why)) => refuse("browser_quota", why),
        }
    }

    pub fn of(access: AccountBrowserAccess) -> R<Vault> {
        if access.endpoint.is_empty() {
            return refuse("browser_no_cloud", format!("「{}」是离线激活的，没有云端：联网再激活一次就有", access.team_name));
        }
        let (Some(grant), Some(roster), Some(seat)) = (&access.grant, &access.roster, &access.seat) else {
            return refuse(
                "browser_no_cloud",
                format!("这台设备在「{}」里的凭证不完整：先运行 cca team sync 同步一次", access.team_name),
            );
        };
        let meta = dict! {
            "tid" => access.tid.as_str(),
            "pid" => access.pid.as_str(),
            "grant" => grant.to_dict(),
            "roster" => roster.to_dict(),
            "seat" => seat.to_dict(),
        };
        if let Some(adm) = load_quiet(&crate::core::team::team_path(&access.tid, "admins.json")).and_then(|v| v.as_dict()) {
            meta.set("admins", adm);
        }
        Ok(Vault { access, meta })
    }

    /// 这台设备在 Team 里的编号
    pub fn me(&self) -> &str {
        self.access.seat.as_ref().map_or("", |s| s.dev.as_str())
    }

    fn rel(&self, what: &str) -> String {
        format!("v1/vault/{}/{}/{what}", self.access.tid, self.access.pid)
    }

    /// 有哪几份，新的在前
    pub fn versions(&self, timeout: i64) -> R<Vec<Version>> {
        let a = &self.access;
        let (code, j) = commercial_post(&a.endpoint, &a.pins, &self.rel("versions"), Some(&a.id_key_path), &self.meta, timeout)?;
        if code != 200 {
            let msg = j.str("message").map(|s| s.to_string()).unwrap_or_else(|| format!("查询云端备份版本失败（{}）", http(code)));
            return refuse(if code == 402 { "browser_quota" } else { "browser_cloud" }, msg);
        }
        let list = j.list("versions").unwrap_or_default();
        Ok(list
            .items()
            .iter()
            .filter_map(|v| {
                let v = v.as_dict()?;
                Some(Version {
                    id: v.str("version")?.to_string(),
                    at: v.get("at").and_then(|x| x.as_int()).unwrap_or(0),
                    size: v.get("size").and_then(|x| x.as_int()).unwrap_or(0).max(0) as u64,
                    dev: v.str("dev").map_or_else(|| "-".into(), |s| s.to_string()),
                    auto: v.get("auto").and_then(|x| x.as_bool()),
                })
            })
            .collect())
    }

    /// 取一份、解开，核对是不是这个账号的：（内容，密文多大）。version 空着是最新的
    pub fn get(&self, email: &str, version: &str, timeout: i64) -> R<(Dict, u64)> {
        let a = &self.access;
        let meta = self.meta.copy();
        if !version.is_empty() {
            meta.set("version", version);
        }
        let (code, body) =
            commercial_raw("POST", &a.endpoint, &a.pins, &self.rel("get"), &a.id_key_path, &meta, Some(&[]), timeout)?;
        if code != 200 {
            let msg = reply_of(&body).str("message").map(|s| s.to_string()).unwrap_or_else(|| match code {
                404 => format!(
                    "{} 在 Team「{}」云端还没有上传过浏览器备份（先在已登录的设备上运行 cca browser push）",
                    name_now(),
                    a.team_name
                ),
                _ => format!("云端拉取失败（{}）", http(code)),
            });
            let err_code = match code {
                404 => "browser_none",
                402 => "browser_quota",
                _ => "browser_cloud",
            };
            return refuse(err_code, msg);
        }
        let d = open_payload_bytes(&body, b"", "云端加密备份")?;
        let tool = d.str("tool").unwrap_or_default();
        if &*tool != t().name {
            return refuse("browser_mismatch", format!("云端的这一份是 {tool} 账号的，不是 {} 账号的", t().label));
        }
        let theirs = d.str("email").unwrap_or_default().to_lowercase();
        if email.is_empty() || theirs != email.to_lowercase() {
            return refuse("browser_mismatch", format!("云端的这一份是 {theirs} 的，不是 {} 的", name_now()));
        }
        Ok((d, body.len() as u64))
    }

    /// 加密
    pub fn seal(&self, payload: Dict) -> R<Vec<u8>> {
        let a = &self.access;
        let Some(k_bytes) = crate::py::hash::from_hex(&a.key_hex).filter(|b| b.len() == 32) else {
            return refuse("browser_team_key", "这台设备拿到的密钥不对：先运行 cca team sync 同步一次");
        };
        let mut k32 = [0u8; 32];
        k32.copy_from_slice(&k_bytes);
        let sealed = pack::seal_team(&a.tid, &a.pid, a.key_epoch, &k32, json::dumps(&V::Dict(payload), json::LINE).as_bytes())?;
        if let Some(g) = a.grant.as_ref().filter(|g| (sealed.len() as i64) > g.vault_max_bytes) {
            return refuse(
                "browser_big",
                format!(
                    "这份资料加密以后有 {}，比套餐里云端一份的上限（{}）大：删掉一些站点数据，或者升级套餐",
                    size_text(sealed.len() as u64),
                    size_text(g.vault_max_bytes as u64)
                ),
            );
        }
        Ok(sealed)
    }

    /// 存上去，返回它的编号；别的设备抢先存了一份的（`Put::expect`）是 None
    pub fn put(&self, sealed: &[u8], how: Put) -> R<Option<String>> {
        let a = &self.access;
        let meta = self.meta.copy();
        if let Some(head) = how.expect {
            meta.set("expect", head);
        }
        if how.auto {
            meta.set("auto", true);
        }
        let (code, body) = commercial_raw("POST", &a.endpoint, &a.pins, &self.rel("put"), &a.id_key_path, &meta, Some(sealed), 45)?;
        let reply = reply_of(&body);
        let said = reply.str("error").map(|s| s.to_string()).unwrap_or_default();
        match code {
            200 => Ok(Some(reply.str("version").map(|s| s.to_string()).unwrap_or_else(|| "latest".into()))),
            409 if said == "moved" => Ok(None),
            _ => {
                let msg = reply.str("message").map(|s| s.to_string()).unwrap_or_else(|| format!("云端同步失败（{}）", http(code)));
                let err_code = match code {
                    402 if said == "no_cloud" => "browser_no_cloud",
                    402 => "browser_quota",
                    413 => "browser_big",
                    _ => "browser_cloud",
                };
                refuse(err_code, msg)
            }
        }
    }
}

fn reply_of(body: &[u8]) -> Dict {
    std::str::from_utf8(body).ok().and_then(|s| json::loads(s).ok()).and_then(|v| v.as_dict()).unwrap_or_default()
}

/// 没有原因的失败怎么说：0 是没连上
fn http(code: i64) -> String {
    if code == 0 {
        "连不上".into()
    } else {
        format!("HTTP {code}")
    }
}

/// `cca browser push`：自己点的，不管云端有没有别的设备存的新的，存上去就是最新的一份
pub fn push(key: &str, email: &str) -> R<()> {
    let vault = Vault::open(email)?;
    need_plan(&vault.access)?;
    // 自己点的这一份单独留着（备份）：只有建 Team 的设备存，成员、给了管理员身份的设备只同步（4.1.2 起，维护者 2026-12-21 定的）
    if !vault.access.creator {
        return refuse(
            "team_owner",
            format!("「{}」给的账号由建 Team 的设备往云端存备份：这台 Mac 只和云端同步", vault.access.team_name),
        );
    }
    let _turn = sync::turn(&adir(key), sync::TURN_WAIT)?;
    let (at, live) = (time(), path::join(&adir(key), "chrome"));
    let (payload, n_cookies, n_files) = collect_export_payload(key)?;
    let sum = sync::sum_of(&live)?;
    let login = sync::logged_in(t().name, &payload);
    payload.set("used", sync::used_doc(key));
    let sealed = vault.seal(payload)?;
    let rev = vault.put(&sealed, Put::default())?.unwrap_or_else(|| "latest".into());
    let size = sealed.len() as u64;
    sync::record(
        key,
        &sync::Done { tid: &vault.access.tid, rev: &rev, at, cookies: n_cookies, size, pushed: true, sum: &sum, login },
    )?;
    out!("{}\n{rev}\n{n_cookies}\n{n_files}\n{}", vault.access.team_name, size_text(size));
    Ok(())
}

/// `cca browser pull`：自己点的，整份换上（硬件配置也跟着那一份）。换的是以前的一份时，这台从此以它为准：下次存上去就是最新的
pub fn pull(key: &str, email: &str, version_sel: &str) -> R<()> {
    let vault = Vault::open(email)?;
    let _turn = sync::turn(&adir(key), sync::TURN_WAIT)?;
    let live = path::join(&adir(key), "chrome");
    need_closed(&live)?;
    let want = if version_sel == "latest" { "" } else { version_sel };
    // 最新的是哪一份：记下真的编号，下次照它看云端有没有更新的。问不到的照样取（记成 latest，照时间看）
    let head = match super::caught(|| vault.versions(20))? {
        Ok(list) => list.first().map(|v| v.id.clone()).unwrap_or_default(),
        Err(_) => String::new(),
    };
    let (d, size) = vault.get(email, if want.is_empty() { &head } else { want }, 45)?;
    let from_dev = d.str("device").map(|s| s.to_string()).unwrap_or_default();
    let made = d.get("made").and_then(|x| x.as_num()).map(when).unwrap_or_default();
    let (set, expired, refused, auto) = put_in(key, &d, Fit::Whole("pull"))?;
    let older = !want.is_empty() && want != head;
    let (rev, sum) = (if head.is_empty() { "latest" } else { &head }, if older { String::new() } else { sync::sum_of(&live)? });
    let login = sync::logged_in(t().name, &d);
    let done = sync::Done { tid: &vault.access.tid, rev, at: time(), cookies: set, size, pushed: false, sum: &sum, login };
    sync::record(key, &done)?;
    if older {
        sync::touched(key)?;
    }
    out!("{}\n{from_dev}\n{made}\n{set}\n{expired}\n{refused}\n{}", vault.access.team_name, auto.map_or(String::new(), |a| a.id));
    Ok(())
}

/// `cca browser cloud`：云端有哪几份
pub fn list(email: &str) -> R<()> {
    let vault = Vault::open(email)?;
    let got = vault.versions(20)?;
    out!("{}\n{}", vault.access.team_name, vault.access.pid);
    for v in got {
        out!("{}\t{}\t{}\t{}", v.id, when(v.at as f64), size_text(v.size), v.dev);
    }
    Ok(())
}
