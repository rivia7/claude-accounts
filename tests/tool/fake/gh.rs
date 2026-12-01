//! gh-releases 目录 [--repo 仓库] [--tag v版本]：假 GitHub 的最近的发布（cca update --check；私有版的 private-release）——按
//! 目录/v<版本>/ 生成（里面要有 cca），测试版是 pre-release；更新说明取 v<版本>/notes（没有就是“cca 版本”）；附带的文件（assets）
//! 是目录里有的 cca、cca.sig、cca-app.zip、cca-app.zip.sig，编号照 asset_id。写到 stdout，像 json.dump(…, ensure_ascii=False)。
//! --repo：网址里的仓库（默认公开的 rivia7/claude-accounts）；--tag：只要这一个发布（一个对象，没有退出码 1：GitHub 的 404）。
//!
//! gh-asset 目录 编号：编号是哪个文件（打印路径；没有退出码 1）。假 curl 下载私有仓库的发布文件（releases/assets/<编号>）用它

use super::claude::arg;
use super::*;
use kit::json::Style;

/// 发布附带的文件，编号照这里的先后
const FILES: [&str; 4] = ["cca", "cca.sig", "cca-app.zip", "cca-app.zip.sig"];

/// 目录里的发布（v 开头、里面有 cca 的子目录），排好序
fn releases(g: &str) -> R<Vec<String>> {
    let mut names: Vec<String> = match std::fs::metadata(g) {
        Ok(m) if m.is_dir() => {
            std::fs::read_dir(g)?.filter_map(|e| e.ok()).map(|e| e.file_name().to_string_lossy().into_owned()).collect()
        }
        _ => Vec::new(),
    };
    names.sort();
    Ok(names
        .into_iter()
        .filter(|d| d.starts_with('v') && std::fs::metadata(join(&[g, d, "cca"])).is_ok_and(|m| m.is_file()))
        .collect())
}

/// 第 i 个发布的第 j 个文件的编号（稳定：目录里的发布、文件不变就不变）
fn asset_id(i: usize, j: usize) -> u64 {
    1000 + 10 * i as u64 + j as u64
}

pub fn run(a: &[String]) -> R<i32> {
    let g = arg(a, 0)?;
    let (mut repo, mut tag) = ("rivia7/claude-accounts".to_string(), None::<String>);
    let mut k = 1;
    while k < a.len() {
        match a[k].as_str() {
            "--repo" => repo = arg(a, k + 1)?.to_string(),
            "--tag" => tag = Some(arg(a, k + 1)?.to_string()),
            other => return Err(Fail(format!("gh-releases：不认识 {other}"))),
        }
        k += 2;
    }
    let mut rel = Vec::new();
    for (i, d) in releases(g)?.iter().enumerate() {
        if tag.as_deref().is_some_and(|t| t != d) {
            continue;
        }
        let n = join(&[g, d, "notes"]);
        let body = if exists(&n) { read_text(&n)? } else { format!("cca {}", &d[1..]) };
        let assets: Vec<Value> = FILES
            .iter()
            .enumerate()
            .filter(|(_, f)| exists(&join(&[g, d, f])))
            .map(|(j, f)| obj! { "name" => *f, "id" => asset_id(i, j) as i64 })
            .collect();
        rel.push(obj! {
            "tag_name" => d.as_str(),
            "name" => d.as_str(),
            "draft" => false,
            "prerelease" => d.contains("-beta."),
            "body" => body,
            "html_url" => format!("https://github.com/{repo}/releases/tag/{d}"),
            "published_at" => "2026-11-01T08:00:00Z",
            "assets" => Value::List(assets),
        });
    }
    let doc = match tag {
        Some(_) => match rel.pop() {
            Some(one) => one,
            None => return Ok(1),
        },
        None => Value::List(rel),
    };
    write_out(&json::dumps(&doc, &Style::default().unicode()));
    Ok(0)
}

/// gh-asset 目录 编号：打印这个编号的文件的路径
pub fn asset(a: &[String]) -> R<i32> {
    let (g, want) = (arg(a, 0)?, arg(a, 1)?);
    for (i, d) in releases(g)?.iter().enumerate() {
        for (j, f) in FILES.iter().enumerate() {
            let p = join(&[g, d, f]);
            if asset_id(i, j).to_string() == want && exists(&p) {
                write_out(&p);
                return Ok(0);
            }
        }
    }
    Ok(1)
}
