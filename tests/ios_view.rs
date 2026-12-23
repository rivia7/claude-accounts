//! 登录时手机画面的本机网页（cli/src/cmd/login/ios_viewer.html，`cca-core ios-remote` 发给浏览器的那一页，docs/dev/ios-login.md「实时画面」）。
//! - the_picture_comes_back：网页的脚本在 Node 里对着假的浏览器跑（tests/ios_viewer.mjs，各种情形写在它的 cases 里）：解码器坏了、画布空了、
//!   重新连接以后，画面自己回得来；浏览器解不了时照实说。只要 Node，没有时跳过。真的解码要在真的浏览器里看
//! - the_page_is_complete_in_itself：不从别处载入东西（发它的那一头只放行写在网页里的脚本和样式、连回自己）。哪台机器都测得了

use kit::harness::{self, Ctx, Module, Need};
use kit::json::{self, Value};
use kit::proc::Cmd;
use kit::relay::secs;
use kit::{case, fsx, list};
use std::path::PathBuf;

pub const MODULE: Module = Module {
    name: "ios_view",
    src: include_str!("ios_view.rs"),
    default: true,
    tests: &[case!(the_picture_comes_back).needs(&[Need::Bin("node")]), case!(the_page_is_complete_in_itself)],
};

fn page() -> PathBuf {
    harness::repo().join("cli/src/cmd/login/ios_viewer.html")
}

/// 解码器出过错就不能再用，而手机发来的参数集每次都一样：照旧的那个接着喂，画面就一直停在那里（显卡进程重启、有一帧的数据坏了都会这样）。
/// 每一步以后页面上是：盖着的那一层写着什么（空的是看得到画面）、建过几个解码器、画过几帧、向手机要过几次完整的画面
fn the_picture_comes_back(t: &mut Ctx) {
    let node = crate::web_relay::node_bin().unwrap_or_else(|| t.skip("没有 Node 22 以上：手机画面的网页这次没测"));
    let mut cmd = Cmd::new(&node);
    cmd.arg(harness::repo().join("tests/ios_viewer.mjs")).arg(page()).pass_env(&["PATH"]).timeout(secs(60));
    let r = cmd.output().unwrap_or_else(|e| panic!("起不了 Node：{e}"));
    let Ok(j) = json::parse(&r.out()) else { panic!("Node 那一头没给结果：{} {}", r.out(), r.err()) };

    let (joining, waiting) = ("正在连接 iOS 设备实时画面…", "已经连上，等手机的画面…");
    let (bad, cannot) =
        ("画面出错了，正在恢复…", "当前浏览器不支持 HEVC (H.265) 硬件解码，请改用 Safari 或 Chrome，或在 cca Mac App 里登录。");
    let steps = |rows: &[(&str, i64, i64, i64)]| Value::List(rows.iter().map(|r| list![r.0, r.1, r.2, r.3]).collect());
    for (case, want) in [
        // 出错：马上要一帧完整的，来了就换一个新的解码器；接着上一帧变的那些没法画，跳过
        ("broken", steps(&[("", 1, 2, 0), (bad, 1, 2, 1), (bad, 1, 2, 1), ("", 2, 4, 1)])),
        // 一秒里坏了两次：要完整画面一秒最多一次，第二次的到时候也要——屏幕不动时手机不会自己再发一帧。好了就不再要
        ("twice", steps(&[("", 2, 2, 1), (bad, 2, 2, 1), (bad, 2, 2, 2), ("", 3, 3, 2), ("", 3, 3, 2)])),
        // 画布上的画面没了、解码器没说出错
        ("blank", steps(&[("", 1, 1, 0), (bad, 1, 1, 1), ("", 2, 2, 1)])),
        // 「重新连接」是从头来
        ("again", steps(&[("", 1, 1, 0), (joining, 1, 1, 0), (waiting, 1, 1, 0), ("", 2, 2, 0)])),
        // 浏览器解不了：断开、重新连上以后也照实说，不说成在等手机
        ("unsupported", steps(&[(cannot, 0, 0, 0), (cannot, 0, 0, 0)])),
        ("no_api", steps(&[(cannot, 0, 0, 0)])),
    ] {
        assert_eq!(j[case], want, "{case}：{}", j[case]);
    }
}

fn the_page_is_complete_in_itself(_t: &mut Ctx) {
    let text = fsx::read_text(page());
    assert_eq!(text.matches("<script>").count(), 1, "ios_viewer.mjs 照它取出脚本");
    assert_eq!(text.matches("{{DEVICE_LABEL}}").count(), text.matches("{{").count(), "发它的时候只填手机的名字");
    for no in ["src=", "href=", "@import", "url(", "import(", "https://"] {
        assert!(!text.contains(no), "网页里有 {no}");
    }
}
