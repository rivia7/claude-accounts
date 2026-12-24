//! 假的 `CCA Chromium.app` / `Google Chrome.app` 和它们的 Cookie（`kit::chromefake`）：账号浏览器资料的导出、导入与迁移测试用。
//!
//! ```text
//! fake-chrome 参数…                 假 Google Chrome.app 的主程序 exec 它：经 fd 3、4 说 CDP，见 kit::chromefake
//! chrome-jar get 资料目录           读取资料目录里的 Cookie（用 cca 的主密钥解，一条都解不开的用假 Chrome 自己的）
//! chrome-jar put [--legacy] 目录 JSON   把 JSON 数组里的明文 Cookie 加密写进 Default/Cookies（用 cca 的主密钥；--legacy 用假 Chrome 自己的）
//! chrome-app 目录 cca-test          在目录下装假的 Google Chrome.app（主程序 exec cca-test），打出 App 路径
//! chromium-app 目录 [版本号]        在目录下装假的 CCA Chromium.app（主程序 exec 这个程序自己），打出 App 路径
//! ```

use crate::trap::usage;
use kit::chromefake;
use kit::json::{self, Style, Value};
use std::path::{Path, PathBuf};

pub const CMDS: &[(&str, crate::Run)] =
    &[("fake-chrome", chromefake::run), ("chrome-jar", jar), ("chrome-app", app), ("chromium-app", chromium_app)];

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

fn jar(a: &[String]) -> i32 {
    match a.first().map(String::as_str) {
        Some("get") if a.len() == 2 => {
            let udd = Path::new(&a[1]);
            let mut items = chromefake::read_sqlite_jar(udd, &chromefake::cca_master_key(&home()));
            if items.is_empty() {
                items = chromefake::read_jar(udd, &chromefake::keychain_key(&home()));
            }
            let list: Vec<Value> = items.into_iter().map(Value::Obj).collect();
            println!("{}", json::dumps(&Value::List(list), &Style::compact()));
            0
        }
        Some("put") if a.len() == 3 || (a.len() == 4 && a[1] == "--legacy") => {
            let (legacy, dir_arg, json_arg) = if a.len() == 4 { (true, &a[2], &a[3]) } else { (false, &a[1], &a[2]) };
            let Ok(Value::List(list)) = json::parse(json_arg) else {
                return usage("chrome-jar", a, "put 的 JSON 参数要是 JSON 数组");
            };
            let Some(cookies) = list.iter().map(|c| c.as_obj().cloned()).collect::<Option<Vec<_>>>() else {
                return usage("chrome-jar", a, "数组里要都是对象");
            };
            let udd = Path::new(dir_arg);
            if legacy {
                chromefake::write_jar(udd, &chromefake::keychain_key(&home()), &cookies);
            } else {
                chromefake::write_sqlite_jar(udd, &chromefake::cca_master_key(&home()), &cookies);
            }
            0
        }
        _ => usage("chrome-jar", a, "用法：chrome-jar get 资料目录 | put [--legacy] 资料目录 JSON"),
    }
}

/// 假 App 的主程序 exec 的就是这个程序自己
fn me() -> PathBuf {
    std::env::current_exe().expect("自己在哪")
}

fn app(a: &[String]) -> i32 {
    if a.len() != 2 {
        return usage("chrome-app", a, "用法：chrome-app 目录 cca-test");
    }
    println!("{}", chromefake::install(Path::new(&a[0]), Path::new(&a[1])).display());
    0
}

fn chromium_app(a: &[String]) -> i32 {
    match a.len() {
        1 => {
            println!("{}", chromefake::install_cca_chromium(Path::new(&a[0]), &me()).display());
            0
        }
        2 => {
            println!("{}", chromefake::install_cca_chromium_version(Path::new(&a[0]), &a[1], &me()).display());
            0
        }
        _ => usage("chromium-app", a, "用法：chromium-app 目录 [版本号]"),
    }
}
