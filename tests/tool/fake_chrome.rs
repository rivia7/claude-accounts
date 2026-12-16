//! 假的 Google Chrome 和它的 Cookie（kit::chromefake）：账号浏览器资料的导出、导入（cca browser export|import）的测试用。
//!
//! ```text
//! fake-chrome 参数…           假 App（kit::chromefake::install 装的）的主程序 exec 它：经 fd 3、4 说 CDP，见 kit::chromefake
//! chrome-jar get 资料目录     资料目录里的 Cookie，用 $HOME 的「钥匙串」解开：一个 JSON 数组一行（解不开的没有）
//! chrome-jar put 资料目录 JSON   把 JSON 数组里的 Cookie（value 是明文）加密写进资料目录的 Default/Cookies
//! chrome-app 目录 cca-test     在目录下装一个假的 Google Chrome.app（主程序 exec 这个 cca-test），打出 App 的路径
//! ```

use crate::trap::usage;
use kit::chromefake;
use kit::json::{self, Style, Value};
use std::path::{Path, PathBuf};

pub const CMDS: &[(&str, crate::Run)] = &[("fake-chrome", chromefake::run), ("chrome-jar", jar), ("chrome-app", app)];

fn home() -> PathBuf {
    PathBuf::from(std::env::var_os("HOME").unwrap_or_default())
}

fn jar(a: &[String]) -> i32 {
    match (a.first().map(String::as_str), a.len()) {
        (Some("get"), 2) => {
            let list: Vec<Value> =
                chromefake::read_jar(Path::new(&a[1]), &chromefake::keychain_key(&home())).into_iter().map(Value::Obj).collect();
            println!("{}", json::dumps(&Value::List(list), &Style::compact()));
            0
        }
        (Some("put"), 3) => {
            let Ok(Value::List(list)) = json::parse(&a[2]) else {
                return usage("chrome-jar", a, "put 的第二个参数要是 JSON 数组");
            };
            let Some(cookies) = list.iter().map(|c| c.as_obj().cloned()).collect::<Option<Vec<_>>>() else {
                return usage("chrome-jar", a, "数组里要都是对象");
            };
            chromefake::write_jar(Path::new(&a[1]), &chromefake::keychain_key(&home()), &cookies);
            0
        }
        _ => usage("chrome-jar", a, "用法：chrome-jar get 资料目录 | put 资料目录 JSON"),
    }
}

fn app(a: &[String]) -> i32 {
    if a.len() != 2 {
        return usage("chrome-app", a, "用法：chrome-app 目录 cca-test");
    }
    println!("{}", chromefake::install(Path::new(&a[0]), Path::new(&a[1])).display());
    0
}
