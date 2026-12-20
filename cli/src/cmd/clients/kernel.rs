//! `CCA-Chromium` 浏览器内核接入 `cca clients`（与桌面客户端、终端工具共用统一的状态文档、暂存凭据确认与「允许自动更新」开关）：
//! - 这台 Mac 上有账号跟着自动更新内核（`hold.rs`，默认都跟着）时查到就装，不看「允许自动更新」：开着的窗口照旧用原来那一版，不用退出什么。
//!   账号都关了的只下载好、等确认；退回过的那一版不再自动装。后台由 App 的检查、bash 的 `kernel_hook`（`check kernel`）来查。
//! - `status`：读取 `~/.cca/kernels/cca-chromium` 已装版本（未安装时返回 `status: "missing"`，不在「客户端更新」页打扰用户；一旦安装即纳入管理）。
//! - `check`：向已激活 Team 的商业授权网关（`POST /v1/kernel/resolve`）获取 Cloudflare R2 5 分钟预签名直链，校验大小和 SHA-256 后暂存 `package.dmg`。
//! - `install` / `cu_auto`：在空环境里只读挂载暂存的 `package.dmg`，核验 `CCA Chromium.app` 的 `Info.plist`、无链接逃逸、`codesign --verify --deep --strict`
//!   与架构后，装入 `versions/<ver>/CCA Chromium.app` 并原子切换 `current.json`（保留 `previous_version` 供 `cca browser kernel rollback` 回滚，
//!   无需关闭正在运行的旧窗口，真正零停机热升级）。

use super::pyv::*;
use super::{
    bytes_strip, cca_home, cu, cu_auto_install, cu_file_id, cu_hash, cu_host, cu_mode, cu_private, cu_root, cu_run, cu_save_state,
    cu_time, cu_token, cu_validate_plan, strs, with_tempdir, ClientUpdateLock,
};
#[cfg(test)]
use super::{cu_download, getenv};
use crate::cmd::browser::hold::{self, Follow};
#[cfg(test)]
use crate::cmd::browser::kernel::hex64;
use crate::cmd::browser::kernel::{
    curl_download_presigned, detect_cca_chromium_at, directory_in_use, download_in_background, extract_chromium_version,
    fetch_latest_release, find_app_in_dir, gc_unused_versions, kernel_dir_at, parse_version_key, read_pointer, resolve_app_bundle,
    rolled_back_from, write_pointer, InstalledKernel, ReleaseInfo, CCA_CHROMIUM_BUNDLE_ID,
};
use crate::dict;
use crate::py::fs::{self, makedirs_mode, save_json};
use crate::py::hash::compare_digest;
use crate::py::obj::{Dict, V};
use crate::py::time::time;
use crate::py::{json, path, text, R};
use std::collections::HashSet;

fn detected() -> Option<InstalledKernel> {
    #[cfg(test)]
    if super::tests::world().is_some() {
        let ch = cca_home();
        if let Some(k) = detect_cca_chromium_at(&ch) {
            if k.source == "installed" {
                return Some(k);
            }
        }
        // 单元测试的假世界里也支持 CCA_CHROMIUM_APP 显式指向测试包
        if let Some(ov) = getenv("CCA_CHROMIUM_APP").filter(|s| !s.is_empty()) {
            if let Some((bid, exec_name, binary_path, short_ver)) = resolve_app_bundle(&ov) {
                if bid == CCA_CHROMIUM_BUNDLE_ID {
                    return Some(InstalledKernel {
                        app_path: path::realpath(&ov),
                        binary_path,
                        exec_name,
                        version: short_ver.clone(),
                        chromium_version: extract_chromium_version(&short_ver),
                        source: "env".to_string(),
                        rollback_target: String::new(),
                    });
                }
            }
        }
        return None;
    }
    detect_cca_chromium_at(&cca_home())
}

fn follow() -> Follow {
    #[cfg(test)]
    if is_test_world() {
        return match getenv("CCA_TEST_KERNEL_FOLLOW").as_deref() {
            Some("yes") => Follow::Yes,
            Some("off") => Follow::AllOff,
            _ => Follow::Nobody,
        };
    }
    hold::follow()
}

/// 查到新版以后自动装不装：有账号跟着自动更新就装；启用了独立浏览器的都关了的不装；还没有账号启用的照「允许自动更新」
pub fn cu_kernel_auto() -> bool {
    match follow() {
        Follow::Yes => cu_mode() == "auto",
        Follow::AllOff => false,
        Follow::Nobody => cu_auto_install(),
    }
}

/// 这一版（或者比它新的）退回过：自动更新不再装它
fn rolled_back(version: &str) -> Option<String> {
    rolled_back_from(&cca_home()).filter(|from| parse_version_key(version) <= parse_version_key(from))
}

pub fn cu_kernel_target() -> String {
    detected().map_or_else(String::new, |k| k.app_path)
}

#[cfg(test)]
fn is_test_world() -> bool {
    super::tests::world().is_some()
}

#[cfg(not(test))]
fn is_test_world() -> bool {
    false
}

fn fetch_release_via_cu(_folder: &str) -> R<Option<ReleaseInfo>> {
    #[cfg(test)]
    if is_test_world() {
        const TEST_MANIFEST_URL: &str = "https://cca.r2.cloudflarestorage.com/cca-prod/kernels/release.json?X-Amz-Algorithm=AWS4-HMAC-SHA256&X-Amz-Signature=1111111111111111111111111111111111111111111111111111111111111111";
        let feed = path::join(_folder, "release.json");
        cu_download(TEST_MANIFEST_URL, &feed, _folder, false, None, &[])?;
        let raw = std::fs::read_to_string(&feed)?;
        let Some(d) = json::loads(&raw).ok().and_then(|v| v.as_dict()) else {
            return Ok(None);
        };
        let version = d.str("version").map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).unwrap_or_default();
        let url = d.str("url").map(|s| s.trim().to_string()).unwrap_or_default();
        let sha256 = d.str("sha256").map(|s| s.trim().to_ascii_lowercase()).unwrap_or_default();
        if version.is_empty() || url.is_empty() || !hex64(&sha256) {
            return Ok(None);
        }
        let cr_ver = d
            .str("chromium_version")
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| extract_chromium_version(&version));
        let size = d.get("size").and_then(|v| v.as_int()).filter(|&n| n > 0);
        let catalog_url = d.str("catalog_url").map(|s| s.trim().to_string()).unwrap_or_default();
        return Ok(Some(ReleaseInfo {
            channel: "r2:cca-prod".into(),
            version,
            chromium_version: cr_ver,
            url,
            sha256,
            size,
            catalog_url,
            pins: Vec::new(),
        }));
    }
    if crate::cmd::team::commercial::active_kernel_service_team().is_none() {
        return cu_error("blocked", "这台 Mac 上还没有激活过浏览器服务的 Team：运行 cca browser setup，它会开一个免费的再下载");
    }
    match fetch_latest_release() {
        Ok(rel) => Ok(Some(rel)),
        Err(_) => cu_error("error", "授权网关没有给出最新的 CCA-Chromium：过会儿再试"),
    }
}

pub fn cu_kernel_view(state: &Dict, problem: Option<&(String, String)>) -> R<Dict> {
    let cu = cu();
    let cur = detected();
    let row = dict! {
        "id" => cu.id,
        "label" => cu.label,
        "kind" => "desktop",
        "path" => cur.as_ref().map_or(V::None, |k| V::from(k.app_path.as_str())),
        "installed_version" => cur.as_ref().map_or(V::None, |k| V::from(k.version.as_str())),
        "available_version" => V::None,
        "staged_version" => V::None,
        "package_version" => V::None,
        "package_build" => V::None,
        "install_token" => V::None,
        "can_install" => false,
        "status" => state.get("status").unwrap_or_else(|| V::from("unchecked")),
        "message" => state.get("message").unwrap_or_else(|| V::from("尚未检查内核更新")),
        "checked_epoch" => state.get("checked_epoch"),
        "auto_install_pending" => false,
    };
    let Some(k) = cur else {
        row.set("status", "missing");
        row.set("message", "未安装 CCA-Chromium 浏览器内核");
        return Ok(row);
    };

    let fill = || -> R<()> {
        if let Some(V::Dict(metadata)) = state.get("metadata") {
            row.set("available_version", metadata.get("version"));
            if let Some(av) = metadata.str("version") {
                if parse_version_key(&av) <= parse_version_key(&k.version)
                    && !matches!(state.get("status"), Some(V::Str(s)) if &*s == "updated")
                {
                    row.set("status", "current");
                    row.set("message", "当前内核已是最新版本");
                    return Ok(());
                }
            }
        }
        if let Some(V::Dict(stage)) = state.get("stage") {
            let metadata = at(&stage, "metadata")?;
            let (version, build) = (sub(&metadata, "version")?, sub(&metadata, "build")?);
            row.set("staged_version", version.clone());
            row.set("package_version", version.clone());
            row.set("package_build", build);
            let archive = path::join(&cu_root(false)?, "package.dmg");
            cu_private(&archive, false, false)?;
            let now_id = cu_file_id(&archive)?;
            if !stage.get("archive_identity").is_some_and(|id| now_id.eq_py(&id)) {
                row.set("status", "needs_recheck");
                row.set("message", "暂存的内核安装包已变化，请重新检查更新");
            } else if matches!(state.get("status"), Some(V::Str(s)) if matches!(&*s, "staged" | "running"))
                && parse_version_key(&version.py_str()) > parse_version_key(&k.version)
            {
                row.set("install_token", at(&stage, "token")?);
                row.set("can_install", true);
            }
        }
        Ok(())
    };
    match fill() {
        Ok(()) => {}
        Err(e) if caught(&e) => {
            let (status, message) = cu_parts(&e).unwrap_or(("blocked", "无法安全读取浏览器内核更新状态"));
            row.set("status", status);
            row.set("message", message);
        }
        Err(e) => return Err(e),
    }
    if let Some((status, message)) = problem {
        row.set("status", status.as_str());
        row.set("message", message.as_str());
        row.set("install_token", V::None);
        row.set("can_install", false);
    }
    Ok(row)
}

fn metadata_of(rel: &ReleaseInfo) -> Dict {
    dict! {
        "version" => rel.version.as_str(),
        "build" => if rel.chromium_version.is_empty() { rel.version.as_str() } else { rel.chromium_version.as_str() },
        "url" => rel.url.as_str(),
        "sha256" => rel.sha256.as_str(),
        "length" => rel.size.map_or(V::None, V::Int),
        "catalog_url" => rel.catalog_url.as_str(),
        "channel" => rel.channel.as_str(),
    }
}

/// 下载好、等着装的那一句
fn staged_text() -> &'static str {
    match follow() {
        Follow::AllOff => "新版本内核已下载好；这台 Mac 上的账号都关了自动更新内核，等你确认安装",
        _ => "新版本内核已暂存，等待确认安装（热升级不打断已打开的浏览器窗口）",
    }
}

pub fn cu_kernel_check(state: &Dict, root: &str) -> R<()> {
    let Some(k) = detected() else {
        return cu_error("missing", "未安装 CCA-Chromium 浏览器内核");
    };
    state.set("checked_epoch", time());
    let body = || -> R<()> {
        cu_save_state(state)?;
        own_package(&path::join(root, "package.dmg"));
        with_tempdir("check-", root, |folder| {
            let Some(rel) = fetch_release_via_cu(folder)? else {
                return cu_error("unsupported", "商业授权网关未返回适合此 Mac 的 Cloudflare R2 CCA-Chromium 发布包");
            };
            state.set("metadata", metadata_of(&rel));

            if let Some(from) =
                rolled_back(&rel.version).filter(|_| parse_version_key(&rel.version) > parse_version_key(&k.version))
            {
                state.pop("stage");
                state.pop("metadata"); // 不说成「有新版本」：它还在这台 Mac 上，是自己退回来的
                state.set("status", "current");
                state.set("message", format!("从 {from} 退回来的，出了更新的版本再换（要换回它：cca browser kernel rollback）"));
                return Ok(());
            }
            if parse_version_key(&rel.version) <= parse_version_key(&k.version) {
                state.pop("stage");
                state.set("status", "current");
                state.set("message", "当前内核已是相同或更新版本");
                return Ok(());
            }

            let target = dict! { "path" => k.app_path.as_str(), "version" => k.version.as_str() };
            if let Some(V::Dict(stage)) = state.get("stage") {
                // 同一份安装包：只比版本和校验值（下载地址是临时签的，每次都不一样）
                let staged = stage.dict("metadata");
                let same = |k: &str, want: &str| staged.as_ref().is_some_and(|m| m.str(k).as_deref() == Some(want));
                if same("version", &rel.version) && same("sha256", &rel.sha256) {
                    let existing = path::join(root, "package.dmg");
                    if path::isfile(&existing) {
                        cu_private(&existing, false, false)?;
                        let digest = cu_hash(&existing)?;
                        if compare_digest(digest.as_bytes(), rel.sha256.as_bytes())
                            && stage.get("package_sha256").is_some_and(|h| h.eq_py(&V::from(digest.as_str())))
                        {
                            let target_v = V::Dict(target.clone());
                            if !stage.get("target").is_some_and(|t| target_v.eq_py(&t)) {
                                stage.set("target", target);
                                stage.set("token", cu_token(&stage)?);
                            }
                            stage.set("archive_identity", cu_file_id(&existing)?);
                            state.set("status", "staged");
                            state.set("message", staged_text());
                            return Ok(());
                        }
                    }
                }
            }

            let (archive, rel) = fetch_package(folder, rel)?;
            own_package(&archive);
            let metadata = metadata_of(&rel);
            state.set("metadata", metadata.clone());
            let digest = cu_hash(&archive)?;
            if !compare_digest(digest.as_bytes(), rel.sha256.as_bytes()) {
                let _ = std::fs::remove_file(&archive); // 不留着接着下
                return cu_error("blocked", "内核 DMG 安装包 SHA-256 校验不一致，未暂存或安装");
            }

            if !rel.catalog_url.is_empty() {
                let cat_tmp = path::join(folder, "catalog.json");
                let mut cat_ok = false;
                #[cfg(test)]
                if is_test_world() {
                    cat_ok = cu_download(&rel.catalog_url, &cat_tmp, folder, false, None, &[]).is_ok();
                }
                if !is_test_world() {
                    cat_ok = curl_download_presigned(&rel.catalog_url, &rel.pins, &cat_tmp).is_ok_and(|c| c == 200);
                }
                if cat_ok {
                    if let Ok(raw) = std::fs::read(&cat_tmp) {
                        if let Some(d) = json::loads(&String::from_utf8_lossy(&raw)).ok().and_then(|v| v.as_dict()) {
                            if d.list("hardware_tiers").is_some()
                                || d.dict("os_versions").is_some()
                                || d.dict("browser_versions").is_some()
                            {
                                let dest_cat = path::join(root, "catalog.json");
                                let _ = save_json(&dest_cat, &V::Dict(d), Some(0o600), false);
                            }
                        }
                    }
                }
            }

            let destination = path::join(root, "package.dmg");
            if path::lexists(&destination) {
                cu_private(&destination, false, false)?;
            }
            std::fs::rename(&archive, &destination)?;
            let stage = dict! {
                "metadata" => metadata,
                "target" => target,
                "package_sha256" => digest,
            };
            stage.set("token", cu_token(&stage)?);
            stage.set("archive_identity", cu_file_id(&destination)?);
            state.set("stage", stage);
            state.set("status", "staged");
            state.set("message", staged_text());
            Ok(())
        })
    };
    let result = body();
    if let Err(e) = &result {
        if let Some((status, message)) = cu_parts(e) {
            state.set("status", status);
            state.set("message", message);
            if status != "error" {
                state.pop("stage"); // 网络一时不通的不丢已经下载好的那一份
            }
        }
    }
    cu_save_state(state)?;
    result
}

/// 安装包收成只有自己读写得了：curl 照 umask 建的是 644，装之前查的（cu_private）要 600。它在只有自己进得去的目录里，内容又对着网关给的校验值
/// 核对，收一次放不过被换掉的。4.1.0-beta.5 及以前下好的也是 644、从来装不上，下次检查时一起收好
fn own_package(file: &str) {
    if path::isfile(file) && !path::islink(file) {
        let _ = fs::chmod(file, 0o600);
    }
}

/// 下载安装包：断了接着下（和前台的安装共用没下完的那一份）。这次检查剩下的时间里留两分钟给校验和安装；时间不够的下次接着下。
/// 返回文件、它是哪一版（下的时候又出了新版的话不是原来那一版）
fn fetch_package(_folder: &str, rel: ReleaseInfo) -> R<(String, ReleaseInfo)> {
    #[cfg(test)]
    if is_test_world() {
        let archive = path::join(_folder, "package.dmg");
        let size_v = rel.size.map(V::Int);
        cu_download(&rel.url, &archive, _folder, true, size_v.as_ref(), &[])?;
        return Ok((archive, rel));
    }
    let most = (cu_time(7200)? - 120).max(30);
    match download_in_background(&cca_home(), rel, most)? {
        Ok(x) => Ok(x),
        Err(why) => cu_error("error", format!("没下载成 CCA-Chromium（{why}）：下好的那部分留着，下次检查接着下")),
    }
}

pub fn cu_kernel_validate(stage: &Dict) -> R<Dict> {
    let Some(cur) = detected() else {
        return cu_error("needs_recheck", "未找到已安装的 CCA-Chromium，请重新检查");
    };
    let stage_v = V::Dict(stage.clone());
    let want_ver = path_str(&sub2(&stage_v, "metadata", "version")?)?;
    if parse_version_key(&want_ver) <= parse_version_key(&cur.version) {
        return cu_error("needs_recheck", "CCA-Chromium 已经是相同或更新的版本");
    }
    let archive = path::join(&cu_root(false)?, "package.dmg");
    cu_private(&archive, false, false)?;
    let digest = cu_hash(&archive)?;
    if !stage.get("package_sha256").is_some_and(|h| h.eq_py(&V::from(digest.as_str()))) {
        return cu_error("needs_recheck", "暂存的内核安装包已变化，请重新检查");
    }
    let out = stage.copy();
    out.set("target", dict! { "path" => cur.app_path.as_str(), "version" => cur.version.as_str() });
    Ok(out)
}

fn verify_and_activate_staged_dmg(
    cca_home_dir: &str,
    dmg_path: &str,
    expected_sha: &str,
    version: &str,
    chromium_version: &str,
    source: &str,
    work_root: &str,
) -> R<String> {
    let digest = cu_hash(dmg_path)?;
    if !compare_digest(digest.as_bytes(), expected_sha.as_bytes()) {
        return cu_error("needs_recheck", "暂存的内核 DMG 校验值已变化，请重新检查");
    }
    let (arch, _) = cu_host()?;
    let want_arch = if arch == "x64" { "x86_64" } else { arch.as_str() };

    let kdir = kernel_dir_at(cca_home_dir);
    let vroot = path::join(&kdir, "versions");
    makedirs_mode(&vroot, 0o700)?;
    let old_pointer = read_pointer(&kdir);
    let old_ver = old_pointer.str("version").map(|s| s.trim().trim_start_matches(['v', 'V']).to_string()).unwrap_or_default();

    with_tempdir("mnt-", work_root, |folder| {
        let mnt_dir = path::join(folder, "vol");
        makedirs_mode(&mnt_dir, 0o700)?;
        let attach = cu_run(
            &strs(&["/usr/bin/hdiutil", "attach", "-nobrowse", "-readonly", "-mountpoint", &mnt_dir, dmg_path]),
            folder,
            120.0,
            None,
        )?;
        if attach.rc != 0 {
            return cu_error("blocked", "挂载 CCA-Chromium DMG 安装包失败");
        }
        let staging_dir = path::join(&vroot, &format!(".staging_{}_{}", std::process::id(), (time() * 1000.0) as i64));
        let staging_app = path::join(&staging_dir, "CCA Chromium.app");

        let step = (|| -> R<String> {
            let Some(src_app) = find_app_in_dir(&mnt_dir) else {
                return cu_error("blocked", "DMG 镜像内未找到有效的 CCA Chromium.app");
            };
            makedirs_mode(&staging_dir, 0o700)?;
            let copied = cu_run(&strs(&["/usr/bin/ditto", &src_app, &staging_app]), folder, 300.0, None)?;
            if copied.rc != 0 {
                return cu_error("blocked", "提取 CCA Chromium.app 失败");
            }
            let _ = cu_run(&strs(&["/usr/bin/xattr", "-cr", &staging_app]), folder, 60.0, None);

            let Some((bid, exec_name, binary_path, plist_ver)) = resolve_app_bundle(&staging_app) else {
                return cu_error("blocked", "提取的 CCA Chromium.app 缺少有效可执行文件");
            };
            if bid != CCA_CHROMIUM_BUNDLE_ID {
                return cu_error("blocked", "安装包产品标识与 CCA-Chromium 不符");
            }
            let real_app = path::realpath(&staging_app);
            if path::realpath(&binary_path) != path::join_all(&[&real_app, "Contents", "MacOS", &exec_name]) {
                return cu_error("blocked", "安装包关键程序文件不能通过链接替换");
            }
            let sig = cu_run(&strs(&["/usr/bin/codesign", "--verify", "--deep", "--strict", &staging_app]), folder, 120.0, None)?;
            if sig.rc != 0 {
                return cu_error("blocked", "CCA Chromium.app 代码签名完整性核验未通过");
            }
            let lipo = cu_run(&strs(&["/usr/bin/lipo", "-archs", &binary_path]), folder, 30.0, None)?;
            let listed = String::from_utf8_lossy(bytes_strip(&lipo.stdout));
            if lipo.rc != 0 || !text::split_ws(&listed).contains(&want_arch) {
                return cu_error("unsupported", "内核安装包不支持当前 Mac 处理器架构");
            }

            let norm_ver = version.trim().trim_start_matches(['v', 'V']);
            let mut final_ver = if norm_ver.is_empty() { format!("{plist_ver}-cca.1") } else { norm_ver.to_string() };
            let cr_ver = {
                let ex = extract_chromium_version(&final_ver);
                if !ex.is_empty() {
                    ex
                } else if !chromium_version.is_empty() {
                    chromium_version.to_string()
                } else {
                    plist_ver
                }
            };

            let mut dest_dir = path::join(&vroot, &final_ver);
            if path::lexists(&dest_dir) {
                if directory_in_use(&dest_dir) {
                    final_ver = format!("{final_ver}.{}", time() as i64);
                    dest_dir = path::join(&vroot, &final_ver);
                } else {
                    fs::rmtree(&dest_dir)?;
                }
            }
            std::fs::rename(&staging_dir, &dest_dir)?;

            let prev_ver = if !old_ver.is_empty() && old_ver != final_ver {
                old_ver.clone()
            } else {
                old_pointer.str("previous_version").map(|s| s.to_string()).unwrap_or_default()
            };
            let new_pointer = dict! {
                "version" => final_ver.as_str(),
                "chromium_version" => cr_ver.as_str(),
                "bundle_rel_path" => format!("versions/{final_ver}/CCA Chromium.app"),
                "previous_version" => prev_ver.as_str(),
                "installed_at" => time(),
                "source" => source,
                "sha256" => digest.as_str(),
            };
            write_pointer(&kdir, &new_pointer)?;

            let mut keep = HashSet::new();
            keep.insert(final_ver.clone());
            if !prev_ver.is_empty() {
                keep.insert(prev_ver);
            }
            gc_unused_versions(&kdir, &keep);
            Ok(final_ver)
        })();

        let _ = cu_run(&strs(&["/usr/bin/hdiutil", "detach", &mnt_dir, "-force"]), folder, 60.0, None);
        if path::lexists(&staging_dir) {
            let _ = fs::rmtree(&staging_dir);
        }
        step
    })
}

pub fn cu_kernel_install(state: &Dict, token: &V, root: &str) -> R<()> {
    let _lock = ClientUpdateLock::acquire(&path::join(root, "install.lock"))?;
    let stage = cu_validate_plan(state, token)?;
    let dmg = path::join(root, "package.dmg");
    let sha = path_str(&sub(&stage, "package_sha256")?)?;
    let want_ver = path_str(&sub2(&stage, "metadata", "version")?)?;
    let cr_ver = path_str(&sub2(&stage, "metadata", "build")?)?;
    let channel = sub2(&stage, "metadata", "channel").map_or_else(|_| "r2".into(), |v| v.py_str());

    let ch = cca_home();
    let final_ver = verify_and_activate_staged_dmg(&ch, &dmg, &sha, &want_ver, &cr_ver, &channel, root)?;

    let staged_cat = path::join(root, "catalog.json");
    if path::isfile(&staged_cat) {
        let dest_cat = path::join(&kernel_dir_at(&ch), "fingerprint_catalog.json");
        let _ = std::fs::rename(&staged_cat, &dest_cat);
    }

    state.pop("stage");
    state.set("status", "updated");
    state.set("message", format!("已热升级到 {final_ver}（保留上一版供回滚），新打开的窗口用新版本"));
    cu_save_state(state)
}
