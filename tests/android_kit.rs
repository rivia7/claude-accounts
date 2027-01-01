//! Android 版（android/）在这台 Mac 上查得了的那一半：不用 Java、不连测试机，回归每次都跑（docs/dev/android.md「测试」）。
//! 编、单元测试、模拟器里截图在测试机的 Docker 里（`bash android/box.sh test`），不在这里。
//! - pinned：编译环境、依赖的版本都钉死。Dockerfile 的基础镜像按摘要钉住、下载的文件核对 SHA-256、SDK 的包写全版本；
//!   gradle/libs.versions.toml 里都是确定的版本，编译脚本不另写版本、只从 Google 和 Maven Central 拿
//! - verified：Gradle 的依赖校验开着（gradle/verification-metadata.xml），每个组件都有 SHA-256，libs.versions.toml 里的库、插件
//!   都在里面（换了版本却没重新生成：bash android/box.sh deps）
//! - no_keys_or_addresses：android/ 下没有签名的钥匙、编出来的包，没有真实的 IP 地址（测试机的地址只放在 .env）；编译脚本里没有签名的配置
//! - manifest：App 不备份、换机不迁移数据、不走明文的 HTTP；要的权限、对外开放的界面和这里的表一样（表里写着为什么）
//! - same_logo：启动器的图标、通知的小图标和网页端的 server/web/logo.svg 是同一个字形（路径、渐变、粗细），底色和 macos/tools/make-icon 画的一样
//! - same_sounds：通知的两声（res/raw 的 WAV）和 iPhone 的 ios/Sounds 是同样的采样；通知渠道的编号带着采样的指纹
//! - same_xterm：终端那一页用的 xterm.js、xterm.css 和许可证原文是网页端 server/web 里的那一份；页面目录里只有 TermView 给的那几个文件；
//!   页面不挤全角标点（和网页端一样）
//! - same_panel：评审的窗口（cca 的 mod 画的，手机、Mac 上直接拖着翻）开头的那个记号、一下最多翻几行，两份协议核心、mod、假的客户端写的一样
//! - term_page：终端那一页在真的浏览器里（无界面的 Chrome，tests/android_term.mjs）：回放的几段照各自的大小解析，之后说的大小排在它们后面；
//!   没有 Node 22 以上、没有 Chrome 时跳过
//! - released：发布版压代码（R8）、不改名字；签名证书的摘要 box.sh 钉的和 docs/dev/android.md 写的一样；cca 的 ANDROID_APP 是正式版的号、
//!   不比 VERSION 新，「更新了什么」（model/WhatsNew.kt）最前面那一条就是它；下载的固定链接（App 里的、两份 README、cca remote pair --web 说的）是同一个，release.sh 附上 box.sh 签好的那一份；
//!   签好的安装包要的权限（box.sh 的 APK_PERMISSIONS，box.sh release 拿签好的核对）正好是 PERMISSIONS 加上依赖带进来的 LIBRARY_PERMISSIONS
//! - shared_cases：kit::phone 里和 iPhone 共用的用例，tests/ios_kit.rs、这里都登记了、都转给了它（只在一边加的话另一边不跑也不报）
//! - against_the_spec、pair_list_attach_type、wrong_pin_and_used_code、session_ends、a_phone_renames_and_pastes、a_phone_decides_review_findings、
//!   lan_direct_from_the_phone、
//!   a_phone_launches_a_session、a_phone_resumes_a_session、
//!   a_phone_manages_the_host、a_phone_manages_team_things、a_phone_plans_tasks、pushes_reach_the_phone、accounts_reach_the_phone、a_phone_behind_an_entry、
//!   a_phone_opens_a_shared_session、a_phone_shares_a_session：和 iPhone 共用的那几个（kit::phone，说明在那里）：协议核心 android/kit 对照 kit::spec，
//!   和真的服务器、真的 cca 端到端，手机那一头是 android/guest 的 ccaguest（JVM 上跑，和 App 用同一份 :kit）。要 Java：只在测试机的 Docker
//!   里跑（bash android/box.sh e2e 编好 ccaguest、用 CCA_ANDROID_GUEST 指给它），没有时跳过
//! - direct_pushes_reach_the_phone：Android 才有的直推（不经推送服务，手机连着服务器的数据端口收），也是端到端、也只在测试机上跑
//! - in_the_emulator：模拟器里真的 App（调试版，App 里的 TestDriver 照 am start 带的参数走，不点界面）：配对、列出会话；小组件（写给它的那一份
//!   另开一份读得出来，桌面上放一个、点账号那一行打开那一页）；接入会话（照手机排、敲字、按键条和「快捷键」菜单的传统写法和 kitty 键盘协议、
//!   实体键盘的键、鼠标上报时的滚轮，手指拖着、会话里的程序自己翻页时跟着手指走（滚轮、隔着网络的滚轮、方向键），xterm.js 自己的回滚也是，返回就断开）；直推（后台、待机时弹通知，点它回到会话，两条路来的只弹一次，App 更新以后接着收）；
//!   切到后台再回来（离开一会儿接着、过了 30 秒断开回来再接，换语言重建这一页时接着，被系统关掉以后接回正看着的、先点了链接的照点的，
//!   接回以后粘贴）；关掉再开配对还在，密钥库在真的系统上试一遍，取消配对（前台服务跟着停，小组件说没配对）。只在 bash android/box.sh e2e 里跑（开着模拟器、
//!   CCA_ANDROID_APK 指着 APK），没有时跳过
//! - a_shared_session_in_the_emulator：同样在模拟器里：没配对过电脑的 App 打开别人共享会话的链接，接进去只能看，那头停止共享就断开
//! - a_launch_in_the_emulator：同样在模拟器里：App 照没写文件夹的模板起一个会话，先从授权目录里选项目，新会话开在那里
//! - a_schedule_in_the_emulator：同样在模拟器里：App 照会话模板加一个定时任务、现在就跑、看它说了什么、合并，改了再跑一次、不要了（先问），删掉

use kit::case;
use kit::crypto::sha256_hex;
use kit::fleet::{self, Device};
use kit::fsx::{self, wait_for};
use kit::harness::{self, Ctx, Module, Need};
use kit::json::{self, Value};
use kit::phone::{self, Attached, Guest, Phone};
use kit::proc::{Cmd, Session, Stdio};
use kit::relay::{self, has, secs};
use kit::term::Term;
use kit::{list, obj};
use regex::{Captures, Regex};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

pub const MODULE: Module = Module {
    name: "android_kit",
    src: include_str!("android_kit.rs"),
    default: true,
    tests: &[
        case!(pinned),
        case!(verified),
        case!(no_keys_or_addresses),
        case!(manifest),
        case!(same_logo),
        case!(same_sounds),
        case!(same_xterm),
        case!(same_panel),
        case!(term_page),
        case!(released),
        case!(shared_cases),
        // JVM 每起一次要半秒上下，比 iPhone 的慢
        case!(against_the_spec).needs(GUEST).timeout(600),
        case!(pair_list_attach_type).needs(GUEST).timeout(600),
        case!(wrong_pin_and_used_code).needs(GUEST).timeout(600),
        case!(session_ends).needs(GUEST).timeout(600),
        case!(a_phone_renames_and_pastes).needs(GUEST).timeout(600),
        case!(a_phone_decides_review_findings).needs(GUEST).timeout(600),
        case!(lan_direct_from_the_phone).needs(GUEST).timeout(600),
        case!(a_phone_launches_a_session).needs(GUEST).timeout(600),
        case!(a_phone_resumes_a_session).needs(GUEST).timeout(600),
        case!(a_phone_manages_the_host).needs(GUEST).timeout(600),
        case!(a_phone_manages_team_things).needs(GUEST).timeout(600),
        case!(a_phone_plans_tasks).needs(GUEST).timeout(600),
        case!(pushes_reach_the_phone).needs(GUEST).timeout(600),
        case!(accounts_reach_the_phone).needs(GUEST).timeout(600),
        case!(a_phone_behind_an_entry).needs(GUEST).timeout(600),
        case!(a_phone_opens_a_shared_session).needs(GUEST).timeout(600),
        case!(a_phone_shares_a_session).needs(GUEST).timeout(600),
        case!(direct_pushes_reach_the_phone).needs(GUEST).timeout(600),
        case!(in_the_emulator).needs(EMULATOR).timeout(600),
        case!(a_shared_session_in_the_emulator).needs(EMULATOR).timeout(600),
        case!(a_launch_in_the_emulator).needs(EMULATOR).timeout(600),
        case!(a_schedule_in_the_emulator).needs(EMULATOR).timeout(600),
    ],
};

/// 端到端的那几个要的：box.sh e2e 编好的 ccaguest（Gradle 的 installDist 出的启动脚本）
const GUEST: &[Need] = &[Need::Env("CCA_ANDROID_GUEST")];

/// App 要的权限，和为什么（AndroidManifest.xml 里的要和这张表一样）。装的时候、系统设置里用户看得到：加一项先想清楚
const PERMISSIONS: &[(&str, &str)] = &[
    ("android.permission.INTERNET", "连配对的电脑所在的服务器（Team 的中转服务器）"),
    ("android.permission.CAMERA", "扫电脑上「和手机配对」的二维码：只在配对那一页、要扫的时候才问；不给也能用「粘贴」配对"),
    (
        "android.permission.POST_NOTIFICATIONS",
        "弹会话里的通知（做完了、在等你）和额度的通知：Android 13 起要问，有配对过的电脑时问一次；不给也能用，只是不弹",
    ),
    (
        "android.permission.FOREGROUND_SERVICE",
        "直推：在后台一直连着服务器收通知的前台服务（PushService），通知栏里常驻一条；普通权限，装的时候不问",
    ),
    (
        "android.permission.FOREGROUND_SERVICE_REMOTE_MESSAGING",
        "前台服务的类型 remoteMessaging（接收别处发来的消息）：Android 14 起前台服务要说是哪一类、各要各的权限；普通权限",
    ),
    ("android.permission.RECEIVE_BOOT_COMPLETED", "开机以后接着连服务器收通知（上次连着的才连）；普通权限"),
    (
        "android.permission.WAKE_LOCK",
        "收到一条通知、定时叫醒时让手机醒一会儿（弹出来、回执、等回音、重连），用完马上放开；普通权限",
    ),
    (
        "android.permission.REQUEST_IGNORE_BATTERY_OPTIMIZATIONS",
        "设置里点了「允许在后台保持连接」时，系统问一句让 cca 不受省电优化限制（待机久了也收得到）；不点不问；普通权限",
    ),
    (
        "android.permission.ACCESS_NETWORK_STATE",
        "网络换了、断了又回来时马上看一眼收通知的连接（默认网络的回调）；扫码用的 CameraX 也带它；普通权限，装的时候不问",
    ),
    (
        "android.permission.ACCESS_LOCAL_NETWORK",
        "局域网直连（和电脑在同一个网段里时直接连过去，不经服务器中转）：Android 17 起连局域网里的地址要它（「附近的设备」那一组）；有能直接连的会话时问一次，不给照旧经服务器",
    ),
];

/// 依赖的清单带进来的权限，和为什么（并进签好的安装包，装的时候、系统设置里一样看得到）。签好的安装包要的正好是 PERMISSIONS 加上这些：
/// box.sh 的 APK_PERMISSIONS，`bash android/box.sh release` 拿签好的核对（released 查两边一样）。依赖换了版本多要了一样，先写进来
const LIBRARY_PERMISSIONS: &[(&str, &str)] = &[(
    "com.cca.remote.DYNAMIC_RECEIVER_NOT_EXPORTED_PERMISSION",
    "AndroidX core 给 App 自己定的签名级权限：App 动态注册的广播接收器只收 App 自己发的，别的 App 用不了",
)];

/// 对外开放（android:exported="true"）的界面，和为什么：别的 App 能直接打开它们
const EXPORTED: &[(&str, &str)] = &[
    (
        ".MainActivity",
        "桌面上点开的那一页；也接配对、共享会话的链接（cca-remote://pair?…、cca-remote://share?…，系统相机扫的、在别处点的）：打开后先问一句，不直接配、不直接打开",
    ),
    (
        ".widget.WidgetSetup",
        "加小组件、改小组件时选看哪个工具（只有一个对话框）：桌面是别的 App，要能打开它；带的小组件编号不是这个 App 的就直接关掉，什么都不改",
    ),
];

fn android() -> PathBuf {
    harness::repo().join("android")
}

/// 相对仓库根的路径（报错时说）
fn rel(path: &Path) -> String {
    path.strip_prefix(harness::repo()).unwrap_or(path).display().to_string()
}

fn re(pattern: &str) -> Regex {
    Regex::new(pattern).unwrap_or_else(|e| panic!("正则写错了：{e}"))
}

/// 目录下的文件（编出来的 build/、Gradle 和 Kotlin 的缓存不算）
fn files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = std::fs::read_dir(dir).unwrap_or_else(|e| panic!("读不了 {}：{e}", dir.display()));
    for entry in entries {
        let path = entry.unwrap_or_else(|e| panic!("{e}")).path();
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if path.is_dir() {
            if !matches!(name.as_str(), "build" | ".gradle" | ".kotlin") {
                files(&path, out);
            }
        } else {
            out.push(path);
        }
    }
}

/// 编译脚本：settings.gradle.kts、各个 build.gradle.kts
fn gradle_scripts() -> Vec<PathBuf> {
    let mut all = Vec::new();
    files(&android(), &mut all);
    all.retain(|p| p.to_string_lossy().ends_with(".gradle.kts"));
    assert!(all.len() >= 5, "编译脚本少了：{all:?}");
    all
}

/// gradle/libs.versions.toml：只认这几种写法——版本一行一个，库、插件的版本都经 version.ref（BOM 管版本的库不写）
struct Catalog {
    versions: Vec<(String, String)>,
    /// (库, "组:名", version.ref)
    libraries: Vec<(String, String, Option<String>)>,
    /// (插件, id, version.ref)
    plugins: Vec<(String, String, String)>,
}

fn line_of<'a>(pattern: &Regex, line: &'a str, section: &str) -> Captures<'a> {
    pattern.captures(line).unwrap_or_else(|| panic!("libs.versions.toml 的 {section} 里看不懂这一行（写法照文件里别的行）：{line}"))
}

impl Catalog {
    fn read() -> Catalog {
        let text = fsx::read_text(android().join("gradle/libs.versions.toml"));
        let version = re(r#"^([\w-]+) = "([^"]+)"$"#);
        let library = re(r#"^([\w-]+) = \{ module = "([\w.-]+:[\w.-]+)"(?:, version\.ref = "([\w-]+)")? \}$"#);
        let plugin = re(r#"^([\w-]+) = \{ id = "([\w.-]+)", version\.ref = "([\w-]+)" \}$"#);
        let mut cat = Catalog { versions: Vec::new(), libraries: Vec::new(), plugins: Vec::new() };
        let mut section = String::new();
        for line in text.lines().map(str::trim) {
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            if line.starts_with('[') {
                section = line.to_string();
                continue;
            }
            match section.as_str() {
                "[versions]" => {
                    let c = line_of(&version, line, &section);
                    cat.versions.push((c[1].to_string(), c[2].to_string()));
                }
                "[libraries]" => {
                    let c = line_of(&library, line, &section);
                    cat.libraries.push((c[1].to_string(), c[2].to_string(), c.get(3).map(|m| m.as_str().to_string())));
                }
                "[plugins]" => {
                    let c = line_of(&plugin, line, &section);
                    cat.plugins.push((c[1].to_string(), c[2].to_string(), c[3].to_string()));
                }
                _ => panic!("libs.versions.toml 里不认识的一节：{section}"),
            }
        }
        cat
    }

    fn version(&self, key: &str) -> &str {
        self.versions
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
            .unwrap_or_else(|| panic!("libs.versions.toml 的 [versions] 里没有 {key}"))
    }
}

fn pinned(_t: &mut Ctx) {
    let docker = fsx::read_text(android().join("docker/Dockerfile"));
    let from = re(r"^FROM \S+@sha256:[0-9a-f]{64}$");
    let froms: Vec<&str> = docker.lines().filter(|l| l.starts_with("FROM ")).collect();
    assert!(!froms.is_empty() && froms.iter().all(|l| from.is_match(l)), "基础镜像按摘要钉住（FROM 名字@sha256:…）：{froms:?}");
    let (curls, checks) = (docker.matches("curl -q ").count(), docker.matches("sha256sum -c").count());
    assert!(curls > 0 && curls == checks, "下载的每个文件都核对 SHA-256：curl {curls} 次、sha256sum -c {checks} 次");
    let sums: Vec<(String, String)> =
        re(r"(?m)^ARG (\w+_SHA256)=(.*)$").captures_iter(&docker).map(|c| (c[1].to_string(), c[2].to_string())).collect();
    assert_eq!(sums.len(), checks, "每个下载的文件一个写死的 SHA-256：{sums:?}");
    let hex64 = re(r"^[0-9a-f]{64}$");
    for (name, value) in &sums {
        assert!(hex64.is_match(value), "{name} 不是 64 位的十六进制：{value}");
    }
    // 编译用的 SDK 包写全版本；emulator、platform-tools、系统镜像 sdkmanager 只装得了最新的，装了什么记在镜像的 installed.txt
    for want in [r#""platforms;android-\d+\.\d+""#, r#""build-tools;\d+\.\d+\.\d+""#] {
        assert!(re(want).is_match(&docker), "Dockerfile 里 SDK 的包写全版本：{want}");
    }

    let cat = Catalog::read();
    let exact = re(r"^\d+(\.\d+)+(-[0-9A-Za-z.]+)?$");
    for (key, v) in &cat.versions {
        assert!(exact.is_match(v), "libs.versions.toml 的 {key} 要写确定的版本：{v}");
    }
    let used: BTreeSet<&str> =
        cat.libraries.iter().filter_map(|(_, _, r)| r.as_deref()).chain(cat.plugins.iter().map(|(_, _, r)| r.as_str())).collect();
    for (key, _) in &cat.versions {
        assert!(used.contains(key.as_str()), "libs.versions.toml 的 [versions] 里 {key} 没人用：删掉");
    }
    for r in &used {
        cat.version(r);
    }

    let inline = re(r#""[\w.-]+:[\w.-]+:[\w.+-]+""#);
    let repo = re(r"\b(mavenLocal|jcenter|maven|ivy|flatDir)\s*[({]");
    for path in gradle_scripts() {
        let text = fsx::read_text(&path);
        assert!(!inline.is_match(&text), "{}：依赖的版本只写在 libs.versions.toml（这里写成了 \"组:名:版本\"）", rel(&path));
        assert!(!repo.is_match(&text), "{}：只从 google() 和 mavenCentral() 拿", rel(&path));
    }
}

fn verified(_t: &mut Ctx) {
    let path = android().join("gradle/verification-metadata.xml");
    let meta =
        fsx::try_read_text(&path).unwrap_or_else(|| panic!("没有 {}：在测试机上生成（bash android/box.sh deps）", rel(&path)));
    assert!(meta.contains("<verify-metadata>true</verify-metadata>"), "依赖的 POM 也要核对（verify-metadata）");
    let component = re(r#"(?s)<component group="([^"]+)" name="([^"]+)" version="([^"]+)">(.*?)</component>"#);
    let sha = re(r#"<sha256 value="[0-9a-f]{64}""#);
    let mut have = BTreeSet::new();
    for c in component.captures_iter(&meta) {
        let id = format!("{}:{}:{}", &c[1], &c[2], &c[3]);
        assert!(sha.is_match(&c[4]), "{id} 没有 SHA-256");
        have.insert(id);
    }
    assert!(have.len() > 100, "组件太少（{}）：Android 的 Gradle 插件、Kotlin、Compose 加起来有好几百个", have.len());
    let cat = Catalog::read();
    let stale = "换了版本却没重新生成：bash android/box.sh deps";
    for (name, module, r) in &cat.libraries {
        match r {
            Some(r) => {
                let id = format!("{module}:{}", cat.version(r));
                assert!(have.contains(&id), "{name}（{id}）不在依赖的校验和里：{stale}");
            }
            None => {
                let prefix = format!("{module}:");
                assert!(have.iter().any(|id| id.starts_with(&prefix)), "{name}（{module}）不在依赖的校验和里：{stale}");
            }
        }
    }
    for (name, id, r) in &cat.plugins {
        let marker = format!("{id}:{id}.gradle.plugin:{}", cat.version(r));
        assert!(have.contains(&marker), "插件 {name}（{marker}）不在依赖的校验和里：{stale}");
    }
}

fn no_keys_or_addresses(_t: &mut Ctx) {
    let mut all = Vec::new();
    files(&android(), &mut all);
    let ext = |p: &Path| p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let keys: Vec<String> = all
        .iter()
        .filter(|p| {
            matches!(
                ext(p).as_str(),
                "jks" | "keystore" | "p12" | "pfx" | "pk8" | "p8" | "pem" | "key" | "der" | "apk" | "aab" | "idsig"
            )
        })
        .map(|p| rel(p))
        .collect();
    assert!(
        keys.is_empty(),
        "android/ 下不放签名的钥匙、编出来的包（钥匙只在维护者的 Mac 上，docs/dev/android.md「签名和发布」）：{keys:?}"
    );
    let ip = re(r"\b(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})\b");
    for path in &all {
        // 里面只有组件的版本号（有四段的）和校验和；版本先后的单元测试里只有版本号（私有版 X.Y.Z.N 是四段的）
        if path.ends_with("gradle/verification-metadata.xml")
            || path.ends_with("app/src/test/kotlin/com/cca/remote/AppVersionTest.kt")
        {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(path) else { continue };
        for c in ip.captures_iter(&text) {
            let o: Vec<u32> = (1..=4).map(|i| c[i].parse().unwrap_or(999)).collect();
            if o.iter().any(|&x| x > 255) {
                continue;
            }
            // 文档用的（RFC 5737）、本机、模拟器里看主机的
            let ok = matches!((o[0], o[1], o[2]), (192, 0, 2) | (198, 51, 100) | (203, 0, 113) | (127, 0, 0) | (10, 0, 2))
                || o == [0, 0, 0, 0];
            assert!(ok, "{}：{} 像是真实的地址（仓库是公开的：例子用 192.0.2.10，测试机的地址只放在 .env）", rel(path), &c[0]);
        }
    }
    for path in gradle_scripts() {
        let text = fsx::read_text(&path);
        for word in ["signingConfig", "storePassword", "keyPassword", "storeFile"] {
            assert!(
                !text.contains(word),
                "{}：编译脚本里不写签名的配置（{word}）。签名在测试机上一个不联网的临时容器里做，钥匙不落盘：docs/dev/android.md「签名和发布」",
                rel(&path)
            );
        }
    }
}

fn manifest(_t: &mut Ctx) {
    let main = android().join("app/src/main");
    let text = fsx::read_text(main.join("AndroidManifest.xml"));
    for need in [
        r#"android:allowBackup="false""#,
        r#"android:dataExtractionRules="@xml/data_extraction_rules""#,
        r#"android:usesCleartextTraffic="false""#,
    ] {
        assert!(text.contains(need), "AndroidManifest.xml 要有 {need}");
    }
    for never in ["android:debuggable", "android:testOnly"] {
        assert!(!text.contains(never), "AndroidManifest.xml 里不写 {never}");
    }
    // Android 12 起 allowBackup="false" 只关了云备份：换机时设备之间的迁移也要一个不留
    let rules = fsx::read_text(main.join("res/xml/data_extraction_rules.xml"));
    for part in ["cloud-backup", "device-transfer"] {
        let body = rules
            .split(&format!("<{part}>"))
            .nth(1)
            .and_then(|s| s.split(&format!("</{part}>")).next())
            .unwrap_or_else(|| panic!("data_extraction_rules.xml 里没有 <{part}>"));
        assert!(!body.contains("<include"), "{part} 里不放 include：一个都不留");
        for domain in [
            "root",
            "file",
            "database",
            "sharedpref",
            "external",
            "device_root",
            "device_file",
            "device_database",
            "device_sharedpref",
        ] {
            assert!(body.contains(&format!(r#"<exclude domain="{domain}" path="." />"#)), "{part} 要去掉 {domain}");
        }
    }
    let have: BTreeSet<String> =
        re(r#"<uses-permission\s+android:name="([^"]+)""#).captures_iter(&text).map(|c| c[1].to_string()).collect();
    let want: BTreeSet<String> = PERMISSIONS.iter().map(|(p, _)| p.to_string()).collect();
    assert_eq!(have, want, "AndroidManifest.xml 的权限要和 tests/android_kit.rs 的 PERMISSIONS 一样（表里写着为什么）");
    let name = re(r#"android:name="([^"]+)""#);
    let exported: BTreeSet<String> = re(r"<(activity|activity-alias|service|receiver|provider)\b([^>]*)>")
        .captures_iter(&text)
        .filter(|c| c[2].contains(r#"android:exported="true""#))
        .map(|c| name.captures(&c[2]).map_or(String::new(), |n| n[1].to_string()))
        .collect();
    let want: BTreeSet<String> = EXPORTED.iter().map(|(n, _)| n.to_string()).collect();
    assert_eq!(exported, want, "对外开放（exported）的界面要和 tests/android_kit.rs 的 EXPORTED 一样（表里写着为什么）");
}

fn same_logo(_t: &mut Ctx) {
    let svg = fsx::read_text(harness::repo().join("server/web/logo.svg"));
    let paths: Vec<String> = re(r#"<path d="([^"]+)""#).captures_iter(&svg).map(|c| c[1].to_string()).collect();
    let stops: Vec<String> = re(r##"<stop offset="([0-9.]+)" stop-color="#([0-9A-F]{6})"/>"##)
        .captures_iter(&svg)
        .map(|c| format!("{} {}", &c[1], &c[2]))
        .collect();
    let ends: Vec<String> = re(r#"<linearGradient [^>]*x1="([0-9.]+)" y1="([0-9.]+)" x2="([0-9.]+)" y2="([0-9.]+)""#)
        .captures_iter(&svg)
        .map(|c| format!("{} {} {} {}", &c[1], &c[2], &c[3], &c[4]))
        .collect();
    assert!(
        paths.len() == 4 && stops.len() == 10 && ends.len() == 3,
        "logo.svg 的样子变了，这里跟着改：{paths:?} {stops:?} {ends:?}"
    );

    let drawable = android().join("app/src/main/res/drawable");
    let path_data = re(r#"android:pathData="([^"]+)""#);
    for name in ["ic_launcher_foreground.xml", "ic_launcher_monochrome.xml", "ic_note.xml"] {
        let xml = fsx::read_text(drawable.join(name));
        let got: Vec<String> = path_data.captures_iter(&xml).map(|c| c[1].to_string()).collect();
        assert_eq!(got, paths, "{name} 的路径要和 server/web/logo.svg 一样（照它原样抄）");
        assert_eq!(xml.matches(r#"android:strokeWidth="15" android:strokeLineCap="round""#).count(), 4, "{name}：线宽 15、圆头");
    }
    let fg = fsx::read_text(drawable.join("ic_launcher_foreground.xml"));
    let got: Vec<String> = re(r##"<item android:offset="([0-9.]+)" android:color="#FF([0-9A-F]{6})" />"##)
        .captures_iter(&fg)
        .map(|c| format!("{} {}", &c[1], &c[2]))
        .collect();
    assert_eq!(got, stops, "前景的渐变要和 logo.svg 一样");
    let got: Vec<String> =
        re(r#"android:startX="([0-9.]+)" android:startY="([0-9.]+)" android:endX="([0-9.]+)" android:endY="([0-9.]+)""#)
            .captures_iter(&fg)
            .map(|c| format!("{} {} {} {}", &c[1], &c[2], &c[3], &c[4]))
            .collect();
    assert_eq!(got, ends, "渐变的起止要和 logo.svg 一样");
    assert!(fg.contains(r##"android:strokeColor="#FF3B7BFF""##), "根上那一段是纯的蓝（和 logo.svg 一样）");
    // 底：白，往下到 EDF0F6（macos/tools/make-icon 画 iPhone、网页端的图标用的同一个）
    let bg = fsx::read_text(drawable.join("ic_launcher_background.xml"));
    let make = fsx::read_text(harness::repo().join("macos/tools/make-icon/main.swift"));
    assert!(make.contains("0xFFFFFF") && make.contains("0xEDF0F6"), "make-icon 的底色换了：ic_launcher_background.xml 跟着换");
    assert!(
        bg.contains(r##"android:color="#FFFFFFFF""##) && bg.contains(r##"android:color="#FFEDF0F6""##),
        "图标的底色和 make-icon 画的一样"
    );
}

/// 线性 PCM：采样率、声道、每个采样几位，采样（16 位、小端，逐字节）
struct Pcm {
    rate: f64,
    channels: u64,
    bits: u64,
    data: Vec<u8>,
}

/// 大端、小端的无符号整数
fn be(b: &[u8]) -> u64 {
    b.iter().fold(0, |n, &x| (n << 8) | u64::from(x))
}

fn le(b: &[u8]) -> u64 {
    b.iter().rev().fold(0, |n, &x| (n << 8) | u64::from(x))
}

/// 一块一块往下读（CAF 的块头 12 个字节、长度是大端的 i64，-1 是到文件末尾；WAV 的 8 个字节、小端的 u32，奇数长度后面补一个字节）
fn chunks(b: &[u8], from: usize, caf: bool) -> Result<Vec<([u8; 4], &[u8])>, String> {
    let (head, mut at, mut out) = (if caf { 12 } else { 8 }, from, Vec::new());
    while at + head <= b.len() {
        let kind = [b[at], b[at + 1], b[at + 2], b[at + 3]];
        let size = if caf { be(&b[at + 4..at + 12]) } else { le(&b[at + 4..at + 8]) };
        let start = at + head;
        let end = if caf && size == u64::MAX { b.len() } else { start + usize::try_from(size).map_err(|e| e.to_string())? };
        if end > b.len() {
            return Err(format!("{} 块的长度超出了文件", String::from_utf8_lossy(&kind)));
        }
        out.push((kind, &b[start..end]));
        at = end + if caf { 0 } else { end % 2 };
    }
    Ok(out)
}

/// CAF（ios/tools/make-sounds 写的）：desc 说格式（采样率是大端的 f64，只认整数、小端的 lpcm），data 前 4 个字节是编辑计数
fn caf_pcm(b: &[u8]) -> Result<Pcm, String> {
    if b.len() < 8 || &b[..4] != b"caff" {
        return Err("不是 CAF".into());
    }
    let all = chunks(b, 8, true)?;
    let find = |k: &[u8; 4]| all.iter().find(|(kind, _)| kind == k).map(|(_, d)| *d);
    let desc = find(b"desc").filter(|d| d.len() == 32).ok_or("没有 desc 块")?;
    if &desc[8..12] != b"lpcm" || be(&desc[12..16]) != 2 {
        return Err("不是整数、小端的线性 PCM".into());
    }
    let data = find(b"data").filter(|d| d.len() >= 4).ok_or("没有 data 块")?;
    Ok(Pcm { rate: f64::from_bits(be(&desc[..8])), channels: be(&desc[24..28]), bits: be(&desc[28..32]), data: data[4..].to_vec() })
}

/// WAV（res/raw 的）：fmt 是整数的 PCM（格式 1），data 就是采样
fn wav_pcm(b: &[u8]) -> Result<Pcm, String> {
    if b.len() < 12 || &b[..4] != b"RIFF" || &b[8..12] != b"WAVE" {
        return Err("不是 WAV".into());
    }
    let all = chunks(b, 12, false)?;
    let find = |k: &[u8; 4]| all.iter().find(|(kind, _)| kind == k).map(|(_, d)| *d);
    let fmt = find(b"fmt ").filter(|f| f.len() >= 16).ok_or("没有 fmt 块")?;
    if le(&fmt[..2]) != 1 {
        return Err("不是整数的 PCM".into());
    }
    let data = find(b"data").ok_or("没有 data 块")?;
    Ok(Pcm { rate: le(&fmt[4..8]) as f64, channels: le(&fmt[2..4]), bits: le(&fmt[14..16]), data: data.to_vec() })
}

/// 通知的两声：res/raw 的 WAV 和 iPhone 带着的 ios/Sounds 的 CAF（ios/tools/make-sounds 合成的）是同样的采样。
/// iPhone 那边换了声音，这边照它重新转（docs/dev/android.md「推送」）。通知渠道建好以后系统记着它的声音、App 改不了：渠道的编号
/// （SystemNotes 的 DONE、ASK）带着采样的指纹（SHA-256 的前 8 个十六进制字），换了声音编号跟着换，系统才用新的声音
fn same_sounds(_t: &mut Ctx) {
    let notes = fsx::read_text(android().join("app/src/main/kotlin/com/cca/remote/SystemNotes.kt"));
    for (caf, wav, name) in [("done.caf", "note_done.wav", "DONE"), ("ask.caf", "note_ask.wav", "ASK")] {
        let (cp, wp) = (harness::repo().join("ios/Sounds").join(caf), android().join("app/src/main/res/raw").join(wav));
        let c = caf_pcm(&fsx::read(&cp)).unwrap_or_else(|e| panic!("{}：{e}", rel(&cp)));
        let w = wav_pcm(&fsx::read(&wp)).unwrap_or_else(|e| panic!("{}：{e}", rel(&wp)));
        assert!(
            c.rate.to_bits() == w.rate.to_bits() && (c.channels, c.bits) == (w.channels, w.bits),
            "{wav}（{} Hz、{} 声道、{} 位）和 {caf}（{} Hz、{} 声道、{} 位）的格式不一样",
            w.rate,
            w.channels,
            w.bits,
            c.rate,
            c.channels,
            c.bits
        );
        assert!(
            c.data == w.data,
            "{wav} 和 {caf} 的采样不一样：iPhone 那边换了声音，这边照它重新转（docs/dev/android.md「推送」）"
        );
        let id = format!("{}_{}", wav.trim_end_matches(".wav"), &sha256_hex(&w.data)[..8]);
        assert!(
            notes.contains(&format!("const val {name} = \"{id}\"")),
            "SystemNotes.kt 的 {name} 要是 \"{id}\"：渠道的编号带着 {wav} 的采样的指纹，换了声音编号跟着换（系统记着渠道的声音，App 改不了）"
        );
    }
}

/// 评审的窗口（`/reviewer`）：App 照它开头的「↑↓ 翻看」认出来，替手指发带修饰的键，mod 照着翻（docs/dev/ios.md「滚动」的「屏幕上自己滚的一块」，
/// .claude/rules/scroll-panels.md）。记号、一下最多几行写在四处，各自的测试只看得到自己那一份，这里查它们一样
fn same_panel(_t: &mut Ctx) {
    let repo = harness::repo();
    let swift = repo.join("ios/CcaRemoteKit/Sources/CcaRemoteKit/Scroll.swift");
    let kotlin = android().join("kit/src/main/kotlin/com/cca/remote/kit/Scroll.kt");
    let plugin = repo.join("cli/src/cmd/review/plugin/hooks/register.tsx");
    let fake = repo.join("tests/tool/fake_client.rs");
    let one = |p: &Path, pattern: &str| {
        let text = fsx::read_text(p);
        let found: Vec<String> = re(pattern).captures_iter(&text).map(|c| c[1].to_string()).collect();
        assert_eq!(found.len(), 1, "{} 里要正好有一处 {pattern}", rel(p));
        found[0].clone()
    };
    let mark = one(&swift, r#"static let ours = "([^"]+)""#);
    assert_eq!(one(&kotlin, r#"const val OURS = "([^"]+)""#), mark, "Scroll.kt 和 Scroll.swift 认的记号不一样");
    assert_eq!(
        one(&plugin, r"isSplit \? '([^']+) · ' : ''"),
        mark,
        "register.tsx 画的窗口开头不是 App 认的记号：手机上就拖不动它了"
    );
    assert_eq!(one(&fake, r#""([^" ]+ [^" ]+) · Esc 关上 · review""#), mark, "假客户端的 scroll N pane 画的记号不一样");
    // 一下翻几行：修饰最多 7 行，F7、F8 再加 7
    let most = one(&swift, r"static let stride = (\d+)");
    assert_eq!(one(&kotlin, r"const val stride = (\d+)"), most, "Scroll.kt 和 Scroll.swift 一下最多翻几行不一样");
    assert_eq!(most, "14");
    let text = fsx::read_text(&plugin);
    for hook in ["on('ui.key', { component: 'Pane', requestId: PANE, key: ['up', 'down', 'f7', 'f8'] }", "on('ui.scroll', "] {
        assert!(text.contains(hook), "register.tsx 里没有 {hook}：App 发的键没人照着翻");
    }
}

/// 终端那一页（android/app/src/main/assets/term/）用的 xterm.js 和网页端的是同一份：换版本时一起换（.claude/rules/android-terminal.md）。
/// 页面目录里只有 TermView.serve 给的那几个文件（FILES：别的一律 404）
fn same_xterm(_t: &mut Ctx) {
    let web = harness::repo().join("server/web");
    let term = android().join("app/src/main/assets/term");
    for (mine, theirs) in [
        (term.join("xterm.js"), web.join("xterm.js")),
        (term.join("xterm.css"), web.join("xterm.css")),
        (android().join("app/src/main/res/raw/xterm.txt"), web.join("xterm-LICENSE.txt")),
    ] {
        assert!(fsx::read(&mine) == fsx::read(&theirs), "{} 和 {} 不一样：xterm.js 换版本时一起换", rel(&mine), rel(&theirs));
    }
    let mut files: Vec<String> = std::fs::read_dir(&term)
        .unwrap_or_else(|e| panic!("{}：{e}", rel(&term)))
        .filter_map(|e| e.ok())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    files.sort();
    let view = fsx::read_text(android().join("app/src/main/kotlin/com/cca/remote/ui/TermView.kt"));
    let mut served: Vec<String> = re(r#""([a-z]+\.[a-z]+)" to "text/"#).captures_iter(&view).map(|c| c[1].to_string()).collect();
    served.sort();
    assert_eq!(files, served, "页面目录里的文件和 TermView 的 FILES 对不上");
    assert_eq!(files, ["index.html", "term.js", "xterm.css", "xterm.js"]);
    // 不挤全角标点：Chrome 默认把挨着的全角标点挤成半个字宽，xterm.js 一连量 32 个同样的字算字宽，量歪了，画出来一行里中文标点后面的字
    // 往右错开、撑出屏幕。网页端 app.css 同一句，tests/web_page.mjs 在真的 Chrome 里量着
    let page = term.join("index.html");
    assert!(fsx::read_text(&page).contains("text-spacing-trim: space-all"), "{} 里没有 text-spacing-trim: space-all", rel(&page));
}

/// 终端那一页（term.js）在真的浏览器里（无界面的 Chrome，tests/android_term.mjs）：照 TermView 的消息一下子交过去，回放以前就有的输出照
/// 那时的大小解析，回放的几段（P）照各自的大小，攒着的交完以后说的大小（s）排在那几段后面。xterm.js 的 write 排着队、过一会儿才解析，
/// 马上改大小的话几段都照最后的大小解析（docs/dev/android.md「终端」）。拖动时的几种消息（TermRoll 说的 r、i、j、g……，页面交来的 R）也在这儿试。
/// 没有 Node 22 以上、没有 Chrome 时跳过（和 web_relay 的一样）
fn term_page(t: &mut Ctx) {
    let chrome = crate::web_relay::chrome();
    let node = match crate::web_relay::node_bin() {
        Some(node) if Path::new(&chrome).exists() => node,
        _ => t.skip(crate::web_relay::NO_BROWSER),
    };
    // 临时目录指着用例自己的：Chrome 的资料目录建在里面（web_relay 的 the_page_in_a_browser 一样）
    let scratch = t.tmp("cca-term-page-");
    let mut cmd = Cmd::new(&node);
    cmd.arg(harness::repo().join("tests/android_term.mjs")).arg(android().join("app/src/main/assets/term"));
    cmd.pass_env(&["PATH"]).env("CCA_CHROME", &chrome).env("TMPDIR", &scratch);
    // 自己一个进程组：等不到时连同它起的 Chrome 一起停掉
    let mut browser = relay::Popen::spawn(cmd.session(Session::New));
    let end = Instant::now() + secs(120);
    while browser.poll().is_none() {
        if Instant::now() >= end {
            browser.stop();
            let (out, err) = (browser.out_rest(), browser.err_rest());
            panic!("浏览器那一头两分钟没走完：{out} {err}");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let (_rc, out, err) = browser.communicate(secs(10));
    let Ok(j) = json::parse(&out) else {
        panic!("浏览器那一头没给结果：{out} {err}");
    };
    assert_eq!(j["ok"], Value::Bool(true), "{out}");
    assert_eq!(j["errors"], list![], "页面报了错：{out}");
    // 记号在第几列（从 0 数）是解析它时终端有几列减一：80（接入时），100、60（回放的两段），70（之后说的大小）
    assert_eq!(j["at"], obj! { "W" => 79, "X" => 99, "Y" => 59, "Z" => 69 }, "{out}");
    // 拖动时页面交来的每一帧、只盖几列的那一层（对不上的写在里面）
    assert_eq!(j["wrong"], list![], "{out}");
}

// ---- 和 iPhone 共用的用例（kit::phone） ----

/// kit::phone 里和 iPhone 共用的用例（`pub fn 名字(t: &mut Ctx, phone: &Phone)`）两边的表里都有、都转给了它。源码编进程序里
/// （测试机的容器里只有 android/ 那几样，没有 tests/）
/// X.Y.Z（正式版的号）
fn formal(v: &str) -> Option<[u64; 3]> {
    let parts: Vec<&str> = v.split('.').collect();
    if parts.len() != 3 || parts.iter().any(|p| p.is_empty() || p.len() > 9 || !p.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    Some([parts[0].parse().ok()?, parts[1].parse().ok()?, parts[2].parse().ok()?])
}

/// 发布用的安装包、有新版本时的提示（docs/dev/android.md「签名和发布」「新版本的提示」）
fn released(_t: &mut Ctx) {
    let repo = harness::repo();
    let gradle = fsx::read_text(android().join("app/build.gradle.kts"));
    for want in ["isMinifyEnabled = true", "isShrinkResources = true", "\"proguard-rules.pro\""] {
        assert!(gradle.contains(want), "app/build.gradle.kts 的 buildTypes 里要有 {want}（R8：发布版、调试版都压）");
    }
    let rules = fsx::read_text(android().join("app/proguard-rules.pro"));
    assert!(
        rules.lines().any(|l| l.trim() == "-dontobfuscate"),
        "proguard-rules.pro 要有 -dontobfuscate（不改名字：出错时的调用栈看得懂）"
    );

    let box_sh = fsx::read_text(android().join("box.sh"));
    let pin = re(r"(?m)^CERT_SHA256=([0-9a-f]{64})$")
        .captures(&box_sh)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| panic!("android/box.sh 里没有 CERT_SHA256=<64 位十六进制>"));
    let doc = fsx::read_text(repo.join("docs/dev/android.md"));
    assert!(
        doc.contains(&format!("`{pin}`")),
        "docs/dev/android.md「签名和发布」写的证书摘要和 box.sh 的 CERT_SHA256（{pin}）不一样：Android 只认同一把钥匙签的更新，钥匙别换"
    );
    let apk = re(r#"(?m)^APK_PERMISSIONS="([^"]*)"$"#)
        .captures(&box_sh)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| panic!("android/box.sh 里没有 APK_PERMISSIONS=\"…\""));
    let listed: Vec<&str> = apk.split(' ').collect();
    let want: BTreeSet<&str> = PERMISSIONS.iter().chain(LIBRARY_PERMISSIONS).map(|(p, _)| *p).collect();
    assert_eq!(
        listed,
        want.iter().copied().collect::<Vec<_>>(),
        "box.sh 的 APK_PERMISSIONS（签好的安装包要的权限，按字节排好）要正好是 PERMISSIONS 加上 LIBRARY_PERMISSIONS"
    );
    assert!(LIBRARY_PERMISSIONS.iter().all(|(_, why)| !why.is_empty()), "LIBRARY_PERMISSIONS 每一项都写清楚为什么");
    assert!(
        box_sh.contains("--out /out/cca-android.apk"),
        "box.sh 签好的安装包叫 cca-android.apk（release.sh 附的、下载的链接都是这个名字）"
    );

    let cca = fsx::read_text(repo.join("cca"));
    let var = |name: &str| {
        re(&format!(r#"(?m)^{name}="([^"]*)""#))
            .captures(&cca)
            .map(|c| c[1].to_string())
            .unwrap_or_else(|| panic!("cca 里没有 {name}=\"…\""))
    };
    let (app, version) = (var("ANDROID_APP"), var("VERSION"));
    let a = formal(&app).unwrap_or_else(|| panic!("cca 的 ANDROID_APP 写正式版的号（X.Y.Z）：{app}"));
    let v =
        formal(version.split("-beta.").next().unwrap_or_default()).unwrap_or_else(|| panic!("cca 的 VERSION 看不懂：{version}"));
    assert!(a <= v, "cca 的 ANDROID_APP（{app}）比 VERSION（{version}）还新：它是已经发了、或者这次要发的那一版");
    // App 改了的那次发布（ANDROID_APP 改成这一版）在「更新了什么」最前面加一条：没加的话装了新版的手机上不说改了什么
    let notes = fsx::read_text(android().join("app/src/main/kotlin/com/cca/remote/model/WhatsNew.kt"));
    let newest = re(r#"ReleaseNote\(\s*(?:version\s*=\s*)?"([^"]+)""#)
        .captures(&notes)
        .map(|c| c[1].to_string())
        .unwrap_or_else(|| panic!("model/WhatsNew.kt 里没有 ReleaseNote(version = \"…\")"));
    assert_eq!(
        newest, app,
        "model/WhatsNew.kt 最前面那一条「更新了什么」（{newest}）要是 cca 的 ANDROID_APP（{app}）：App 改了的那次发布在最前面加一条"
    );

    let url = format!("{}/releases/latest/download/cca-android.apk", var("UPDATE_REPO"));
    let model = fsx::read_text(android().join("app/src/main/kotlin/com/cca/remote/model/AppModel.kt"));
    assert!(model.contains(&format!("APK_URL = \"{url}\"")), "AppModel.kt 的 APK_URL 要是 {url}");
    for readme in ["README.md", "README.en.md"] {
        assert!(fsx::read_text(repo.join(readme)).contains(&url), "{readme} 里要有 Android 的安装包的链接 {url}");
    }
    assert!(
        cca.contains("${UPDATE_REPO}/releases/latest/download/cca-android.apk"),
        "cca remote pair --web 说的那一句用同一个固定链接"
    );
    let release = fsx::read_text(repo.join("release.sh"));
    assert!(release.contains("assets+=(\"$out/cca-android.apk\")"), "release.sh 要附上 cca-android.apk");
}

fn shared_cases(_t: &mut Ctx) {
    let names: Vec<&str> = re(r"(?m)^pub fn ([a-z_]+)\(t: &mut Ctx, phone: &Phone\)")
        .captures_iter(include_str!("kit/phone.rs"))
        .map(|c| c.get(1).expect("有这一组").as_str())
        .collect();
    assert!(names.len() >= 8, "kit::phone 里认出的共用用例太少（写法变了？）：{names:?}");
    for module in [crate::ios_kit::MODULE, MODULE] {
        let missing: Vec<&str> = names
            .iter()
            .copied()
            .filter(|n| !module.tests.iter().any(|t| t.name == *n) || !module.src.contains(&format!("phone::{n}(t, ")))
            .collect();
        assert!(missing.is_empty(), "{} 的表里没有、没转给 kit::phone 的：{}", module.name, missing.join("、"));
    }
}

/// Android 的 ccaguest：CCA_ANDROID_GUEST 指着的启动脚本；对照 kit::spec 的是它的 kit-tests。设备名和 guest 的 KitTests.kt 里的
/// PHONE_NAME 是同一个（它封的配对消息里写着）
fn guest() -> Phone {
    let guest = PathBuf::from(std::env::var_os("CCA_ANDROID_GUEST").unwrap_or_default());
    let kit_tests = vec![guest.clone().into_os_string(), "kit-tests".into()];
    // 启动脚本靠 JAVA_HOME 或 PATH 找 java；JVM 照 locale 解命令行参数（设备名、别名是中文）
    Phone {
        guest,
        kit_tests,
        env: &["PATH", "JAVA_HOME", "LANG", "LC_ALL"],
        name: "我的 Android 手机",
        other: "Android 平板",
        android: true,
    }
}

fn against_the_spec(t: &mut Ctx) {
    phone::against_the_spec(t, &guest());
}

fn pair_list_attach_type(t: &mut Ctx) {
    phone::pair_list_attach_type(t, &guest());
}

fn wrong_pin_and_used_code(t: &mut Ctx) {
    phone::wrong_pin_and_used_code(t, &guest());
}

fn session_ends(t: &mut Ctx) {
    phone::session_ends(t, &guest());
}

fn a_phone_renames_and_pastes(t: &mut Ctx) {
    phone::a_phone_renames_and_pastes(t, &guest());
}

fn a_phone_decides_review_findings(t: &mut Ctx) {
    phone::a_phone_decides_review_findings(t, &guest());
}

fn lan_direct_from_the_phone(t: &mut Ctx) {
    phone::lan_direct_from_the_phone(t, &guest());
}

fn a_phone_launches_a_session(t: &mut Ctx) {
    phone::a_phone_launches_a_session(t, &guest());
}

fn a_phone_resumes_a_session(t: &mut Ctx) {
    phone::a_phone_resumes_a_session(t, &guest());
}

fn a_phone_manages_the_host(t: &mut Ctx) {
    phone::a_phone_manages_the_host(t, &guest());
}

fn a_phone_manages_team_things(t: &mut Ctx) {
    phone::a_phone_manages_team_things(t, &guest());
}

fn a_phone_plans_tasks(t: &mut Ctx) {
    phone::a_phone_plans_tasks(t, &guest());
}

fn pushes_reach_the_phone(t: &mut Ctx) {
    phone::pushes_reach_the_phone(t, &guest());
}

fn accounts_reach_the_phone(t: &mut Ctx) {
    phone::accounts_reach_the_phone(t, &guest());
}

fn a_phone_behind_an_entry(t: &mut Ctx) {
    phone::a_phone_behind_an_entry(t, &guest());
}

fn a_phone_opens_a_shared_session(t: &mut Ctx) {
    phone::a_phone_opens_a_shared_session(t, &guest());
}

fn a_phone_shares_a_session(t: &mut Ctx) {
    phone::a_phone_shares_a_session(t, &guest());
}

// ---- Android 才有的 ----

/// 直推（docs/dev/push.md「直推」）：手机不经推送服务，登记直推（`push-set direct`）、连着服务器的数据端口收（`ccaguest listen`，和
/// App 同一份 Listen.kt）；服务器没接推送网关也推得了，没登记的换不到收通知的票据。box 上的会话说一条：连着的手机马上收到、拿通知密钥
/// 解开（说话的是哪个会话、卡片上的字），回执过的再连上时不再发。没连着时说的留在服务器上这台手机的信箱里，再连上时先说有几条、再发
/// 过来。拿掉登记（手机上关掉了通知）：服务器断开它收通知的那一条，不再给票据
fn direct_pushes_reach_the_phone(t: &mut Ctx) {
    let phone = guest();
    let (fx, a) = phone::guest_fx(t);
    let url = fx.url();
    let (g, g2) = (Guest::new(&fx, &phone, phone.name), Guest::new(&fx, &phone, phone.other));
    // 还没配对：没有服务器可登记、可连
    assert_eq!(g.ok(&["push-set", "direct"]), "");
    assert_eq!(g.ok(&["listen"]), "");
    let said = phone::pair(&a, &g).0;
    let pid = said.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    phone::pair(&a, &g2);
    let no_direct = format!("listen {url} fail no_direct");
    let r = g.run(&["listen"]);
    assert_eq!((r.code, r.out.trim()), (1, no_direct.as_str()), "{}", r.err);
    // 服务器上记的是 direct，没有令牌
    assert_eq!(g.ok(&["push-set", "direct"]).trim(), format!("push {url} ok"));
    let guests = phone::remote(&fx.d)["guests"].clone();
    let regs: Vec<&Value> = guests.obj().values().filter_map(|x| x.get("push")).collect();
    assert!(regs.len() == 1 && regs[0]["env"].str() == "direct" && regs[0].get("token").is_none(), "{guests}");
    let opened = |l: &Attached, n: usize| has(&l.out(), format!("listen {url} open {n}\n"));
    let mut l = g.spawn(&["listen"]);
    wait_for("手机连上来收通知", secs(30), || opened(&l, 0));
    let mut h = relay::session(&a, Device::KEY, "alice", &[]);
    let s = phone::one_session(&g);
    say(&mut h, &a, "做完了", "第一行回复");
    let n = wait_for("手机收到通知", secs(30), || notes(&l).into_iter().next());
    assert_eq!(
        relay::cols(&n, &["pid", "machine", "title", "subtitle", "body"]),
        list![&pid, "box", "做完了", "alice", "第一行回复"]
    );
    assert_eq!(n["card"], list!["做完了", "来自「box」 · alice", "第一行回复"]);
    assert_eq!(n["sid"], s["sid"], "点开通知接入的就是说话的这个会话");
    assert!((0..=5).contains(&n["age"].i64()), "{n}");
    // 不收了：说 BYE、断开。回执过的那一条，再连上时不再发
    assert_eq!(l.finish(), 0, "{}", String::from_utf8_lossy(&l.err()));
    assert!(has(&l.out(), format!("listen {url} closed closed\n")), "{}", String::from_utf8_lossy(&l.out()));
    let mut l = g.spawn(&["listen"]);
    wait_for("又连上来", secs(30), || opened(&l, 0));
    assert_eq!(l.finish(), 0, "{}", String::from_utf8_lossy(&l.err()));
    assert_eq!(notes(&l), Vec::<Value>::new());
    // 没连着时说的两条：另一台（g2：只推这个会话、也推额度的通知）连着，它收到了后一条，给 g 的前一条服务器就一定已经放进了信箱
    // （宿主给每台手机各发一帧，同一条控制连接上先后到）
    let sid = s["sid"].str().to_string();
    assert_eq!(g2.ok(&["push-set", "direct", "--only", &sid, "--usage"]).trim(), format!("push {url} ok only usage"));
    let mut l2 = g2.spawn(&["listen"]);
    wait_for("另一台连上来", secs(30), || opened(&l2, 0));
    say(&mut h, &a, "第二条", "没连着时说的");
    say(&mut h, &a, "第三条", "也是");
    wait_for("另一台收到两条", secs(30), || notes(&l2).len() == 2);
    let mut l = g.spawn(&["listen"]);
    let got = wait_for("g 连上来收到那两条", secs(30), || Some(notes(&l)).filter(|n| n.len() == 2));
    let titles: Vec<&str> = got.iter().map(|n| n["title"].str()).collect();
    assert_eq!(titles, ["第二条", "第三条"]);
    // 先说信箱里有几条：后一条给 g 的那一帧可能比给 g2 的晚一点到，那就是连上以后才来的
    assert!(opened(&l, 1) || opened(&l, 2), "{}", String::from_utf8_lossy(&l.out()));
    // 拿掉登记：服务器断开它收通知的那一条（ccaguest 自己退出），不再给票据
    assert_eq!(g.ok(&["push-set", "", "sandbox"]).trim(), format!("push {url} ok"));
    assert_eq!(l.wait(), 1, "{}", String::from_utf8_lossy(&l.err()));
    assert!(has(&l.out(), format!("listen {url} closed lost\n")), "{}", String::from_utf8_lossy(&l.out()));
    let r = g.run(&["listen"]);
    assert_eq!((r.code, r.out.trim()), (1, no_direct.as_str()), "{}", r.err);
    assert_eq!(l2.finish(), 0, "{}", String::from_utf8_lossy(&l2.err()));
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
}

/// box 上的会话里说一条通知
fn say(h: &mut Term, a: &Device, title: &str, body: &str) {
    h.send(format!("run {} remote-notify --title {title} --subtitle alice {body}\n", relay::helper(a).display()));
}

/// listen 说的通知（note 开头的那几行）
fn notes(l: &Attached) -> Vec<Value> {
    String::from_utf8_lossy(&l.out()).lines().filter_map(|line| line.strip_prefix("note ")).map(relay::parsed).collect()
}

// ---- 模拟器里真的 App ----

const PKG: &str = "com.cca.remote";

/// 模拟器里的端到端要的：bash android/box.sh e2e 开着模拟器（suite 的容器和它共用网络，adb 连得上）、编好调试版的 APK 指给这里
const EMULATOR: &[Need] = &[Need::Env("CCA_ANDROID_APK")];

/// adb 的一条命令（模拟器只开着一台）：回 (成没成, 输出)
fn adb(args: &[&str]) -> (bool, String) {
    let mut cmd = Cmd::new("adb");
    cmd.args(args).env_inherit().stdin(Stdio::Null).stderr(Stdio::Piped).timeout(secs(120));
    cmd.output().map_or((false, String::new()), |r| (r.status.success(), r.out() + &r.err()))
}

/// 单引号括起来：adb shell 把参数拼成一行交给设备上的 sh
fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', r"'\''"))
}

/// App 说的话：调试版的 TestDriver（app/src/debug/kotlin/com/cca/remote/TestDriver.kt）打到 logcat 的那几行（标签 cca-test）。
/// 每次打开带一个记号，App 先说 run 记号，只认那一句往后的（不靠清掉 logcat：logcat -c 时不时清不掉）
struct AppSays {
    token: String,
    read: usize,
    seen: Vec<String>,
    /// 先到的、还没问到的几句（接入的几句谁先谁后不一定）
    unread: Vec<String>,
}

impl AppSays {
    /// 停掉 App，带着这些参数（am start 的 --es、--ez）从头打开
    fn open(extras: &[&str]) -> AppSays {
        adb(&["shell", "am", "force-stop", PKG]);
        AppSays::start(extras)
    }

    /// 不停掉 App 再开一次（singleTask：交给开着的那一个，onNewIntent），App 里的状态（接着的终端）还在
    fn again(extras: &[&str]) -> AppSays {
        AppSays::start(extras)
    }

    fn start(extras: &[&str]) -> AppSays {
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        let token = format!("{}-{}", std::process::id(), RUNS.fetch_add(1, Ordering::SeqCst));
        let extras: Vec<String> = ["--es", "run", &token].iter().chain(extras).map(|a| sh_quote(a)).collect();
        let (ok, out) = adb(&["shell", &format!("am start -W -n {PKG}/.MainActivity {}", extras.join(" "))]);
        assert!(ok && !out.contains("Error"), "打不开 App：{out}");
        AppSays { token, read: 0, seen: Vec::new(), unread: Vec::new() }
    }

    /// 像别的 App（系统相机、浏览器）那样打开配对、共享会话的链接（先停掉 App）。说配对那一页在哪一步
    fn view(link: &str) -> AppSays {
        adb(&["shell", "am", "force-stop", PKG]);
        AppSays::link(link, false, &["--ez", "phase", "true"])
    }

    /// 不停掉 App，打开链接（VIEW）。named：像小组件那样指名交给 MainActivity（GlanceViews 的 actionStartActivity：总览、账号页的
    /// 链接只这样进得来）；不指名时像别的 App（系统相机、浏览器）那样，系统照清单里的 intent-filter（对外只接配对、共享会话的链接）交给谁就是谁
    fn link(link: &str, named: bool, extras: &[&str]) -> AppSays {
        static RUNS: AtomicUsize = AtomicUsize::new(0);
        let token = format!("link-{}-{}", std::process::id(), RUNS.fetch_add(1, Ordering::SeqCst));
        let main = format!("{PKG}/.MainActivity");
        let mut args = vec!["--es", "run", token.as_str()];
        if named {
            args.extend(["-n", main.as_str()]);
        }
        args.extend(extras);
        let extras: Vec<String> = args.iter().map(|a| sh_quote(a)).collect();
        let line = format!("am start -W -a android.intent.action.VIEW -d {} {}", sh_quote(link), extras.join(" "));
        let (ok, out) = adb(&["shell", &line]);
        assert!(ok && out.contains(&format!("{PKG}/.MainActivity")), "链接没交给 App：{out}");
        AppSays { token, read: 0, seen: Vec::new(), unread: Vec::new() }
    }

    /// 等 App 说以 word 开头的一句（最多 limit 秒）：先到的、还没问到的几句留着，后面问到时从它们里找
    fn wait(&mut self, word: &str, limit: u64) -> String {
        let end = Instant::now() + secs(limit);
        loop {
            self.pull();
            if let Some(i) = self.unread.iter().position(|l| l.starts_with(word)) {
                return self.unread.remove(i);
            }
            assert!(Instant::now() < end, "App {limit} 秒没说「{word}」：{:?}", self.seen);
            std::thread::sleep(Duration::from_millis(300));
        }
    }

    /// 已经说了的、以 word 开头的几句不算了：后面等的是这以后才说的（终端照多大排的 shown：一接上先照 box 上的终端排过）
    fn forget(&mut self, word: &str) {
        self.pull();
        self.unread.retain(|l| !l.starts_with(word));
    }

    /// 等终端的连接关了（pull 见到它就当没成：别处等的都是接着的）：说的那一句
    fn closed(&mut self, limit: u64) -> String {
        wait_for("终端的连接关了", secs(limit), || self.news().into_iter().find(|l| l.starts_with("state closed")))
    }

    /// logcat 里这一次打开以后说的、还没读过的几句
    fn news(&mut self) -> Vec<String> {
        let out = adb(&["logcat", "-d", "-v", "raw", "-s", "cca-test:I"]).1;
        let lines: Vec<String> =
            out.lines().map(|l| l.trim_end().to_string()).filter(|l| !l.is_empty() && !l.starts_with("--------- ")).collect();
        let mine = format!("run {}", self.token);
        let from = lines.iter().rposition(|l| *l == mine).map_or(lines.len(), |i| i + 1);
        let new: Vec<String> = lines.into_iter().skip(from + self.read).collect();
        self.read += new.len();
        self.seen.extend(new.iter().cloned());
        new
    }

    /// 又说了的几句（news）收进 unread。说了没成的（… fail …、终端的连接关了）就停
    fn pull(&mut self) {
        for line in self.news() {
            assert!(
                !format!(" {line} ").contains(" fail ") && !line.starts_with("state closed"),
                "App 说没成：{line}（说过的：{:?}）",
                self.seen
            );
            self.unread.push(line);
        }
    }
}

/// 模拟器的屏幕截一张，存成 dir/名字.png
fn screenshot(dir: &Path, name: &str) {
    let on_device = "/data/local/tmp/cca-test-shot.png";
    assert!(adb(&["shell", "screencap", "-p", on_device]).0, "截不了图");
    let _ = std::fs::create_dir_all(dir);
    let to = dir.join(format!("{name}.png"));
    assert!(adb(&["pull", on_device, &phone::text(&to)]).0, "拿不回截图");
}

/// 链接里的一个参数（照百分号解码）
fn link_param(link: &str, key: &str) -> String {
    let query = link.split_once('?').map_or("", |(_, q)| q);
    let raw = query.split('&').find_map(|kv| kv.strip_prefix(key)?.strip_prefix('=')).unwrap_or_default();
    let mut out = Vec::new();
    let mut b = raw.bytes();
    while let Some(c) = b.next() {
        if c == b'%' {
            let hex: String = b.by_ref().take(2).map(char::from).collect();
            out.push(u8::from_str_radix(&hex, 16).unwrap_or(b'?'));
        } else {
            out.push(c);
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// 模拟器里重新装上 App（CCA_ANDROID_APK 指着的调试版），连得到 fx 的服务器；用例完了停掉它。给出安装包的路径
fn fresh_app(t: &mut Ctx, fx: &relay::Base) -> String {
    let apk = std::env::var("CCA_ANDROID_APK").unwrap_or_default();
    // 每次重新装：上一次的配对表、密钥库里的钥匙都不留（卸载时系统一起删掉）
    adb(&["uninstall", PKG]);
    let (ok, out) = adb(&["install", &apk]);
    assert!(ok, "装不上 {apk}：{out}");
    t.defer(|| {
        adb(&["shell", "am", "force-stop", PKG]);
        adb(&["reverse", "--remove-all"]);
    });
    // 通知的权限先给上：Android 13 起有配对过的电脑时 App 问一次（系统弹的那一句会挡住后面按的键）
    let (ok, out) = adb(&["shell", "pm", "grant", PKG, "android.permission.POST_NOTIFICATIONS"]);
    assert!(ok, "给不了通知的权限：{out}");
    // 链接里的服务器在 127.0.0.1 上：模拟器里的 127.0.0.1 是它自己，经 adb 转到这边（suite 和模拟器共用网络）。
    // 接入会话连的是数据端口：服务器让设备连转发器的那一个（fx.sniff）
    for port in [fx.srv.port, fx.sniff.port] {
        let tcp = format!("tcp:{port}");
        assert!(adb(&["reverse", &tcp, &tcp]).0, "adb reverse {tcp} 没成");
    }
    apk
}

/// 模拟器里真的 App（调试版；box.sh e2e 开着 api37 的模拟器）：配对链接、共享会话的链接像别的 App 那样打开，交给了 App、先问一句；
/// 拿 cca remote pair --web 给的链接配对（am start 带的参数代替点界面）、
/// 电脑上记着的名字是 App 的默认名字（不是系统里的设备名）、列出 box 上的会话；关掉 App 再开（新的进程）配对还在、服务器还认
/// （配对的密钥封着存，封的钥匙在 Android 的密钥库里）；密钥库、封好的密钥文件在真的系统上试一遍；取消配对以后服务器上也没了。
/// 直推那几步见 direct_push。列着会话的那一页、终端、设置里「通知」那一节、拉下来的通知栏各截一张（CCA_ANDROID_SHOTS 指的目录：
/// box.sh 拿回 android/build/e2e/shots/）
fn in_the_emulator(t: &mut Ctx) {
    let (fx, a) = phone::guest_fx(t);
    let apk = fresh_app(t, &fx);
    let mut h = relay::session(&a, Device::KEY, "alice", &[]);
    let (mut p, link) = phone::show(&a);
    // 经链接打开：先问一句（和链接里写的那台电脑配对？），不直接配。名字是 box 上的主机名（容器里是容器的编号）
    let machine = link_param(&link, "n");
    assert!(!machine.is_empty(), "{link}");
    assert_eq!(AppSays::view(&link).wait("phase ", 60), format!("phase confirm {machine}"));
    // 别人共享会话的链接（只有开头不一样）系统也交给它：一样先问一句，不直接打开
    let shared = link.replacen("cca-remote://pair", "cca-remote://share", 1);
    assert!(shared != link, "{link}");
    assert_eq!(AppSays::view(&shared).wait("phase ", 60), format!("phase confirm {machine}"));
    let mut app = AppSays::open(&["--es", "pair", &link]);
    let pid = app.wait("pair ok ", 90).trim_start_matches("pair ok ").to_string();
    assert_eq!(p.wait(secs(60)), 0);
    let rows: Vec<Value> = relay::peers(&a).obj().values().map(|r| relay::cols(r, &["name", "web"])).collect();
    assert_eq!(rows, [list!["我的 Android 手机", true]]);
    // box 放上来账号的状态（alice：5 小时用了 40%、本周 41%）：App 取到以后写给小组件（widget 那一段）
    relay::signed_in(&a, 40, fleet::now().floor() + 3600.0);
    relay::publish(&a);
    // box 把会话的说明封给新配的这台手机要一会儿：重开 App 查，查到为止（和 phone.rs 的 one_session 一样最多等 30 秒）。
    // 每次重开都是新的进程：配对表、封好的密钥是从存着的读回来的
    let want = re(&format!("^list {pid} 1 [0-9a-f]{{32}}:on$"));
    let end = Instant::now() + secs(30);
    let listed = loop {
        let l = AppSays::open(&["--ez", "list", "true"]).wait(&format!("list {pid} "), 60);
        if want.is_match(&l) {
            break l;
        }
        assert!(Instant::now() < end, "30 秒内 App 没列出 box 上的会话：{l}");
    };
    let shots = std::env::var_os("CCA_ANDROID_SHOTS").map(PathBuf::from);
    if let Some(dir) = &shots {
        screenshot(dir, "e2e-sessions");
    }
    widget(&pid, shots.as_deref());
    // 接入 box 上的会话（照 iPhone 的 in_the_simulator）：App 说自己能缩放，一接上会话就照手机排（列数是手机的；行数是两边都画得下的），
    // App 的终端也照它排；敲的字到了 box 上的会话
    let mark = h.mark();
    let mut extras = vec!["--es", "type", "say from-the-android"];
    extras.extend("--ez attach true --ez keys true --ez wheel true --ez swipe true --ez sizes true".split(' '));
    let mut app = AppSays::open(&extras);
    app.wait("session ", 90);
    app.wait("state open", 90);
    let end = h.expect_since(r"<size \d+ (\d|[0-7]\d)>", mark);
    let got = String::from_utf8_lossy(&h.out()[mark..end]).into_owned();
    let sizes = re(r"<size (\d+) (\d+)>");
    let last = sizes.captures_iter(&got).last().map(|c| (c[1].to_string(), c[2].to_string())).expect("会话改了大小");
    app.wait(&format!("shown {} {}", last.1, last.0), 30);
    app.wait("typed", 30);
    h.expect("<from-the-android>");
    // 按键条、「快捷键」菜单（--ez keys true）：会话没开 kitty 键盘协议时是传统的写法，box 上的会话的终端把收到的回显出来（ESC 回显成 ^[）：
    // Esc、Shift+Tab（CSI Z）、/、上（CSI A）、选模型（Claude Code 的 Alt+P：ESC p），换行（Ctrl+J：LF）把这一行交出去
    // App 敲完那一行接着就按，不等会话回话（真的终端里也一样）：会话回的「<from-the-android>」那一行可能夹在这几个键的回显中间，先去掉它再认
    let e = r"(?:\^\[|\x1b)";
    app.wait("keys legacy", 30);
    h.expect_apart(&format!(r"{e}{e}\[Z/{e}\[A{e}p\r?\n"), mark, r"<from-the-android>\r*\n");
    // 手机上敲 kitty：会话开了 kitty 键盘协议（像 Claude Code、Codex 那样），同样的键照协议写，换行是 Ctrl+J 的 CSI u。最后是按键条上的
    // 回车（「一直显示按键条」：键盘不在时才有的那一个；只要了消除歧义时回车照旧是 CR）：这一行交出去了，终端回显一个换行
    h.expect("<kitty>");
    app.wait("keys kitty", 60);
    h.expect(&format!(r"{e}\[27u{e}\[9;2u{e}\[106;5u[\r\n]"));
    // 接着实体键盘（adb 按的键和真的键盘一样先经输入法、再到终端）：F5、Ctrl+Shift+A 照协议写（kitty 的 1：CSI 15~、CSI 97;6u），
    // 单按下去的 Ctrl、Shift 不发什么；回车把这一行交出去（假客户端按行读，不交出去后面敲的 mouse 就对不上了）
    let mark = h.mark();
    for keys in ["KEYCODE_F5", "KEYCODE_CTRL_LEFT KEYCODE_SHIFT_LEFT KEYCODE_A", "KEYCODE_ENTER"] {
        let how = if keys.contains(' ') { "keycombination" } else { "keyevent" };
        let mut args = vec!["shell", "input", how];
        args.extend(keys.split(' '));
        assert!(adb(&args).0, "adb shell input {how} {keys} 没成");
    }
    h.expect_since(&format!(r"{e}\[15~{e}\[97;6u\r?\n"), mark);
    // 会话开了鼠标上报（像 Claude Code 的全屏界面）：手指往下拖三行是三格往上的滚轮（SGR 64），box 上的终端把它回显出来。
    // 这边打了字（box 上的终端）：会话又照 box 上的终端排，App 缩小了画；滚轮不算打字，会话的大小没跟着手机变
    let mark = h.mark();
    app.forget("shown ");
    h.send(b"mouse\n");
    h.expect_since("<size 24 80>", mark);
    app.wait("shown 80 24", 30);
    assert_eq!(app.wait("wheel", 60), "wheel");
    let wheel_at = h.expect_since(r"(\^\[|\x1b)\[<64;\d+;\d+M(\^\[|\x1b)\[<64;\d+;\d+M(\^\[|\x1b)\[<64;\d+;\d+M", mark);
    std::thread::sleep(Duration::from_millis(1500));
    assert!(!has(&h.out()[wheel_at..], "<size"), "{:?}", String::from_utf8_lossy(&h.out()[wheel_at..]));
    if let Some(dir) = &shots {
        screenshot(dir, "e2e-terminal");
    }
    swipes(&mut h, &mut app, shots.as_deref());
    // 返回会话列表（--ez leave true：像按了返回）就断开，App 不再留着接着的终端：接着时服务器数的接入里算着这台手机，返回以后没有了
    // （App 等服务器看到了才再查列表，不把自己算成「另有 1 处接入」）。会话在 box 上照常运行
    let mut app = AppSays::again(&["--ez", "leave", "true"]);
    assert_eq!(app.wait("attached viewers ", 60), "attached viewers 1");
    app.wait("left ok", 30);
    assert_eq!(app.wait("left viewers ", 60), "left viewers 0");
    // 前面滚轮的那几下还在这一行里（没有换行，假客户端按行读）：先换一行
    h.send(b"\nsay still-here\n");
    h.expect("<still-here>");
    let sid = listed.rsplit(' ').next().and_then(|s| s.strip_suffix(":on")).expect("列出的会话").to_string();
    direct_push(t, &mut h, &a, &apk, &sid, shots.as_deref());
    // 直推开着前台服务（进程在后台一直活着，和用户的手机上一样）以后再切到后台再回来
    back_from_the_background(&mut h, &fx, &a, &sid, shots.as_deref());
    // 关掉再开：配对表、封好的密钥都读得回来，服务器还认这台手机
    let mut app = AppSays::open(&["--ez", "list", "true"]);
    assert_eq!(app.wait(&format!("list {pid} "), 60), listed);
    let mut app = AppSays::open(&["--es", "selftest", "store"]);
    assert_eq!(app.wait("selftest ", 60), "selftest store ok");
    // 取消配对：服务器上的记录没了；没有要连着收通知的服务器了，前台服务跟着停（先等它连上：不然停没停看不出来）
    let mut app = AppSays::open(&["--ez", "push", "true"]);
    app.wait("listen 127.0.0.1 open ", 60);
    assert!(service_running(), "直推的前台服务没开着");
    let mut app = AppSays::again(&["--ez", "unpair", "true"]);
    assert_eq!(app.wait("unpaired ", 60), format!("unpaired {pid}"));
    let doc = phone::remote(&fx.d);
    assert_eq!((&doc["edges"], &doc["guests"]), (&obj! {}, &obj! {}));
    wait_for("取消配对以后前台服务停了", secs(30), || !service_running());
    // 桌面上的小组件跟着说没配对（App 删掉了写给它的那一份，让它重画）
    on_home("取消配对以后小组件说没配对", UNPAIRED);
    if let Some(dir) = &shots {
        screenshot(dir, "e2e-widget-unpaired");
    }
}

/// 没配对过电脑的 App 打开别人共享会话的链接（docs/dev/remote.md「会话共享」；照 iPhone 的 a_shared_session_in_the_simulator，box 那一头是
/// `phone::SharedOut`）：只列得出那一个会话、接得进去，看得到画面，敲的字到不了会话；box 停止共享，App 马上断开（不是一直重新接）。
/// 截图：e2e-shared（看着的时候）、e2e-shared-over（停止共享以后）
fn a_shared_session_in_the_emulator(t: &mut Ctx) {
    let (fx, a) = phone::guest_fx(t);
    fresh_app(t, &fx);
    let mut out = phone::SharedOut::new(&a);
    let mut extras = vec!["--es", "pair", &out.link, "--es", "type", "say sneaky"];
    extras.extend("--ez attach true --ez states true".split(' '));
    let mut app = AppSays::open(&extras);
    app.wait("pair ok ", 90);
    assert_eq!(app.wait("session ", 90), format!("session {}", out.sid));
    app.wait("state open", 90);
    app.wait("typed", 30);
    out.watched_by("我的 Android 手机");
    let shots = std::env::var_os("CCA_ANDROID_SHOTS").map(PathBuf::from);
    let shot = |name: &str| {
        std::thread::sleep(Duration::from_millis(1500));
        if let Some(dir) = &shots {
            screenshot(dir, name);
        }
    };
    shot("e2e-shared");
    out.stop();
    assert_eq!(app.closed(30), "state closed unshared");
    shot("e2e-shared-over");
    out.end();
}

/// 没写文件夹的模板在真的 App 里起一个会话（docs/dev/launch.md「在哪个文件夹里启动」；照 iPhone 的 a_launch_in_the_simulator，box 那一头是
/// `phone::ProjectOut`）：配对，box 让它远程启动以后问能选哪些项目、选一个、启动，接进去看得到画面；敲的字到了新会话，它就开在选的那个文件夹里；
/// box 结束了它，App 也知道。截图：e2e-launch（刚起的会话）
fn a_launch_in_the_emulator(t: &mut Ctx) {
    let (fx, a) = phone::guest_fx(t);
    fresh_app(t, &fx);
    let mut out = phone::ProjectOut::new(&a);
    let (mut p, link) = phone::show(&a);
    let mut extras = vec!["--es", "pair", &link, "--es", "launch", &out.tid, "--es", "dir", phone::ProjectOut::DIR];
    extras.extend(["--es", "type", phone::ProjectOut::SAY, "--ez", "states", "true"]);
    let mut app = AppSays::open(&extras);
    let pid = app.wait("pair ok ", 90).trim_start_matches("pair ok ").to_string();
    assert_eq!(p.wait(secs(60)), 0);
    out.allow(&pid);
    assert_eq!(app.wait("launch projects ", 90), "launch projects 3", "授权目录和它里面的两个");
    let sid = app.wait("launch ok ", 60).trim_start_matches("launch ok ").to_string();
    app.wait("state open", 60);
    app.wait("typed", 30);
    out.started(&sid);
    if let Some(dir) = std::env::var_os("CCA_ANDROID_SHOTS").map(PathBuf::from) {
        std::thread::sleep(Duration::from_millis(1500));
        screenshot(&dir, "e2e-launch");
    }
    out.stop(&sid);
    assert_eq!(app.closed(30), "state closed ended");
    out.end(&pid);
}

/// 定时任务在真的 App 里走一遍（docs/dev/schedule.md「手机上」；照 iPhone 的 a_schedule_in_the_simulator，box 那一头是 `phone::PlanOut`）：配对，box 让它
/// 远程管理、远程启动以后，App 自己要到那台电脑的定时任务，照会话模板加一个、现在就跑、点开那一次看它说了什么、合并；改了要说的话再跑一次，这次的不要
/// （电脑上的 cca 先问），删掉任务。截图：e2e-schedule（改动还没定的那一次运行的详情）
fn a_schedule_in_the_emulator(t: &mut Ctx) {
    let (fx, mut a) = phone::guest_fx(t);
    fresh_app(t, &fx);
    let mut out = phone::PlanOut::new(&mut a);
    let (mut p, link) = phone::show(&a);
    let (first, then) = (phone::PlanOut::FIRST, phone::PlanOut::THEN);
    let mut app =
        AppSays::open(&["--es", "pair", &link, "--es", "schedule", &out.tid, "--es", "line", first, "--es", "then", then]);
    let pid = app.wait("pair ok ", 90).trim_start_matches("pair ok ").to_string();
    assert_eq!(p.wait(secs(60)), 0);
    out.allow(&a, &pid);
    let shots = std::env::var_os("CCA_ANDROID_SHOTS").map(PathBuf::from);
    let shot = || {
        if let Some(dir) = &shots {
            std::thread::sleep(Duration::from_millis(1500));
            screenshot(dir, "e2e-schedule");
        }
    };
    out.walk(&a, &mut || app.wait("schedule ", 150), &shot);
    out.end(&a, &pid);
}

/// 手指拖着、会话里的程序自己翻页（--ez swipe true，照 iPhone 的 in_the_simulator 那一段；docs/dev/android.md「终端」）：假的客户端的 scroll
/// 照收到的滚轮翻、每次整块重画（像 Claude Code 的全屏界面）；App 照节奏发滚轮、拿页面拷下来的几帧拼成一条跟着手指走，松手以后照惯性滑、
/// 停在整行上。App 认出来的翻了几行和客户端那头翻到的一样，盖着的那一层用上了。再是普通屏幕上自己滚的两种窗口，最后是 xterm.js 自己的回滚
/// （照 Mac 的 ScrollCheck 的 native）。截图：e2e-swipe-1.png（松手的那一刻）、-2（停稳以后），那两种窗口的 e2e-swipe-btw、-pane，自己的
/// 回滚的 e2e-native-1、-2，App 说的那几句在 e2e-swipe.txt
fn swipes(h: &mut Term, app: &mut AppSays, shots: Option<&Path>) {
    h.send(b"\nscroll 200\n");
    let num = |line: &str, word: &str| -> i64 {
        let words: Vec<&str> = line.split_whitespace().collect();
        let at = if word.is_empty() { Some(0) } else { words.iter().position(|w| *w == word) };
        at.and_then(|i| words.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{line}"))
    };
    // 手指带着走时画面往回退得最多的几行（back，小数）
    let back_of = |line: &str| -> f64 {
        let words: Vec<&str> = line.split_whitespace().collect();
        let at = words.iter().position(|w| *w == "back");
        at.and_then(|i| words.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{line}"))
    };
    // 小数的那几项（stretch）
    let real = |line: &str, word: &str| -> f64 {
        let words: Vec<&str> = line.split_whitespace().collect();
        let at = words.iter().position(|w| *w == word);
        at.and_then(|i| words.get(i + 1)).and_then(|v| v.parse().ok()).unwrap_or_else(|| panic!("{line}"))
    };
    let swiped = app.wait("swiped ", 120);
    let lines = num(&swiped, "");
    // 盖着的那一层用的是页面拷下来的 xterm.js 画好的那几帧，没有另外再画（rendered）；手指按着、惯性带着时画面不往回退
    assert!(lines >= 12 && num(&swiped, "veil") > 0 && num(&swiped, "rendered") == 0 && back_of(&swiped) <= 0.25, "{swiped}");
    let back = h.mark();
    h.send(b"q");
    h.expect_since(&format!("<scrolled {lines}>"), back);
    // 同样收滚轮、画面晚 80 毫秒传回来（像隔着网络）：认出过会挪的那一块，一按下就盖上；拖着的时候盖着的那一层一直跟着手指（手指带着走的
    // 几帧里没跟上的不到 5%：没拼上的几行先空着），停在惯性停下的那一行（rest），那头也翻到那儿
    let back = h.mark();
    h.send(b"scroll 200 lag=80\n");
    let lagged = app.wait("swiped ", 120);
    let far = num(&lagged, "");
    assert!(
        far >= 24
            && num(&lagged, "veil") > 0
            && num(&lagged, "rendered") == 0
            && num(&lagged, "behind") * 20 <= num(&lagged, "follow")
            && back_of(&lagged) <= 0.25
            && num(&lagged, "rest") == far,
        "{lagged}"
    );
    h.send(b"q");
    h.expect_since(&format!("<scrolled {far}>"), back);
    // 像 less 那样收方向键的（不开鼠标上报），只比一屏多 9 行：甩到顶，停在那头翻到的第 9 行；再甩回最下面。方向键算打字：App 先打一个
    // 空格，会话照手机排了再拖
    let back = h.mark();
    h.send(b"scroll +9 keys\n");
    let top = app.wait("swiped ", 120);
    assert_eq!(num(&top, ""), 9, "{top}");
    let bottom = app.wait("swiped ", 120);
    assert_eq!(num(&bottom, ""), -9, "{bottom}");
    h.send(b"q");
    h.expect_since("<scrolled 0>", back);
    // 普通屏幕上自己滚的一块（不进备用屏幕、不开鼠标上报，会话以前的输出还在终端的回滚里）：拖的是它，不是回滚。像 Claude Code 的 /btw 那样
    // 一下方向键翻 3 行的，像评审的窗口那样一下翻几行写在修饰里的（画面晚 80 毫秒）；App 又各先打一个空格，会话照手机排
    let mut blocks = Vec::new();
    for (look, step) in [("80 btw", 3), ("80 pane lag=80", 1)] {
        let back = h.mark();
        h.send(format!("scroll {look}\n"));
        let line = app.wait("swiped ", 120);
        let far = num(&line, "");
        assert!(
            far >= 12
                && far % step == 0
                && num(&line, "veil") > 0
                && num(&line, "rendered") == 0
                && back_of(&line) <= 0.25
                && num(&line, "rest") == far,
            "{look}: {line}"
        );
        h.send(b"q");
        h.expect_since(&format!("<scrolled {far}>"), back);
        blocks.push(line);
    }
    // xterm.js 自己的回滚（会话不收滚轮、方向键：Claude Code 平常的样子）：flood 写两万行，往回拖 30 行带惯性，屏幕最上面那一行正好
    // 往回翻了那么多行，要的那几行是页面翻过去画的（draws），盖着的那一层用上了，手指带着走时画面不往回退；再甩回最下面、拉过头，
    // 停在最下面（屏幕最上面那一行又是拖以前的那一行）
    h.send(b"flood\n");
    h.expect("<flooded>");
    let native = app.wait("swiped ", 180);
    let p = num(&native, "");
    let from = num(&native, "from");
    assert!(
        p > 30
            && num(&native, "top") == from - p
            && num(&native, "draws") > 0
            && num(&native, "rendered") == 0
            && num(&native, "veil") > 0
            && back_of(&native) <= 0.25,
        "{native}"
    );
    let home = app.wait("swiped ", 120);
    assert!(num(&home, "") == -p && num(&home, "top") == from && real(&home, "stretch") > 0.3, "{home}");
    if let Some(dir) = shots {
        for n in ["1", "2"] {
            app_file(&format!("swipe-{n}.png"), &dir.join(format!("e2e-swipe-{n}.png")));
            app_file(&format!("native-{n}.png"), &dir.join(format!("e2e-native-{n}.png")));
        }
        for n in ["btw", "pane"] {
            app_file(&format!("swipe-{n}.png"), &dir.join(format!("e2e-swipe-{n}.png")));
        }
        fsx::write(
            dir.join("e2e-swipe.txt"),
            format!("{swiped}\n{lagged}\n{top}\n{bottom}\n{}\n{native}\n{home}\n", blocks.join("\n")),
        );
    }
}

/// App 缓存目录里的一个文件（调试版用 run-as 读：TestDriver 截的图），存到 to；没有就算了
fn app_file(name: &str, to: &Path) {
    let mut cmd = Cmd::new("adb");
    cmd.args(["exec-out", "run-as", PKG, "cat", &format!("cache/{name}")]);
    cmd.env_inherit().stdin(Stdio::Null).stderr(Stdio::Piped).timeout(secs(60));
    if let Ok(r) = cmd.output() {
        if r.status.success() && !r.stdout.is_empty() {
            fsx::write(to, &r.stdout);
        }
    }
}

/// 切到后台再回来（照 iPhone 的 back_from_the_background；docs/dev/android.md「终端」）。接着 box 上的会话时：
/// 1. 回到桌面 10 秒：还没到断开的时候（AppModel.PARK_AFTER_MS，30 秒），宿主一直数着这台手机；回来时连接还接着，没断过、不重新接
/// 2. 回到桌面 40 秒：过了 30 秒断开了（推送的前台服务让进程一直活着，不断开的话看不见的终端一直收着输出），宿主不再数着它；
///    回来马上照这块屏幕重新接上（截一张 e2e-back：画面是宿主重放的，没叠在原来的上面）
/// 3. 换了 App 的语言（系统重建这一页、进程还在：别的配置变了也这样）：终端一直接着（宿主照旧数着这台手机），新的一页照宿主重放的画，
///    敲的字照样到；系统记下的正看着的终端（下一条用的那个）这时不另接一份
/// 4. 在后台被系统关掉（进程没了，「最近任务」里还在）以后再打开：照记着的（onSaveInstanceState）接回正看着的那个终端；接回以后
///    敲的字、粘贴的（像长按的那一小条里点了「粘贴」：剪贴板里的一整行经页面的 paste，换行换成回车）都到了 box 上的会话
/// 5. 接回的那个正看着时又被系统关掉，再打开时先点了小组件的链接：照用户点的（总览），不接回
///
/// 每次回来以后敲的字 box 上的会话都收到了
fn back_from_the_background(h: &mut Term, fx: &relay::Base, a: &Device, sid: &str, shots: Option<&Path>) {
    let home = || assert!(adb(&["shell", "input", "keyevent", "KEYCODE_HOME"]).0, "回不到桌面");
    // 不带参数打开，像从「最近任务」里点回来：TestDriver 照旧跟着（--ez states true）
    let back = || {
        let (ok, out) = adb(&["shell", &format!("am start -W -n {PKG}/.MainActivity")]);
        assert!(ok && !out.contains("Error"), "回不到 App：{out}");
    };
    // 推送的前台服务开着（direct_push 开的，App 更新以后自己接着开）：进程在后台一直活着，不会被系统冻住
    wait_for("直推的前台服务开着", secs(30), service_running);
    let mut app = AppSays::again(&["--ez", "attach", "true", "--ez", "states", "true"]);
    assert_eq!(app.wait("session ", 90), format!("session {sid}"));
    app.wait("state open", 90);
    wait_for("接上以后宿主数着这台手机", secs(30), || viewers(fx, a, sid) == 1);
    for (away, word) in [(10, "back-10"), (40, "back-40")] {
        app.pull();
        let from = app.seen.len();
        home();
        if away == 10 {
            std::thread::sleep(secs(8));
            assert_eq!(viewers(fx, a, sid), 1, "回到桌面 8 秒就断开了");
            std::thread::sleep(secs(2));
        } else {
            std::thread::sleep(secs(20));
            assert_eq!(viewers(fx, a, sid), 1, "回到桌面 20 秒就断开了");
            wait_for("在后台待了 30 秒断开", secs(25), || viewers(fx, a, sid) == 0);
        }
        back();
        if away == 10 {
            std::thread::sleep(secs(3));
            app.pull();
            let moved: Vec<&String> = app.seen[from..]
                .iter()
                .filter(|l| l.starts_with("link drop") || (l.starts_with("state ") && *l != "state open"))
                .collect();
            assert!(moved.is_empty(), "离开 {away} 秒回来断过、重新接了：{moved:?}");
        }
        wait_for("回来以后宿主又数着这台手机", secs(30), || viewers(fx, a, sid) == 1);
        let mark = h.mark();
        let say = format!("say {word}");
        app = AppSays::again(&["--ez", "attach", "true", "--ez", "states", "true", "--es", "type", &say]);
        app.wait("typed", 60);
        h.expect_since(&format!("<{word}>"), mark);
        if let (40, Some(dir)) = (away, shots) {
            screenshot(dir, "e2e-back");
        }
    }
    // 换语言：系统重建这一页（事件日志里 MainActivity 又 onCreate 了一次），换回来再重建一次。换成和系统不一样的（模拟器的系统是
    // en-US，一样的话配置没变，不重建）
    let created = || {
        let out = adb(&["shell", "logcat -b events -d | grep -c 'wm_on_create_called.*com.cca.remote.MainActivity'"]).1;
        out.trim().parse::<usize>().unwrap_or(0)
    };
    // 先清掉事件日志，免得等的时候旧的几行转出去（清不掉也不要紧：按前后的差算）
    adb(&["shell", "logcat", "-b", "events", "-c"]);
    for (n, locales) in [(1, Some("fr-FR")), (2, None)] {
        let before = created();
        let mut args = vec!["shell", "cmd", "locale", "set-app-locales", PKG];
        args.extend(locales.map(|l| ["--locales", l]).iter().flatten());
        let (ok, out) = adb(&args);
        assert!(ok, "换不了 App 的语言：{out}");
        wait_for("换了语言以后这一页重建了", secs(30), || created() > before);
        std::thread::sleep(secs(2));
        assert_eq!(viewers(fx, a, sid), 1, "重建这一页时断开了");
        let mark = h.mark();
        let say = format!("say recreated-{n}");
        let mut app = AppSays::again(&["--ez", "attach", "true", "--es", "type", &say]);
        app.wait("typed", 60);
        h.expect_since(&format!("<recreated-{n}>"), mark);
        assert_eq!(viewers(fx, a, sid), 1, "重建以后另接了一份");
    }
    home();
    std::thread::sleep(secs(3));
    kill_app();
    let mark = h.mark();
    let mut app = AppSays::again(&[
        "--ez",
        "restore",
        "true",
        "--es",
        "type",
        "say restored-on-android",
        "--es",
        "paste",
        "say pasted-on-android",
    ]);
    assert_eq!(app.wait("restored ", 90), format!("restored {sid}"));
    app.wait("state open", 90);
    app.wait("typed", 30);
    h.expect_since("<restored-on-android>", mark);
    app.wait("pasted", 30);
    h.expect_since("<pasted-on-android>", mark);
    // 又被系统关掉，回来时先点的是小组件（指名交给 MainActivity 的总览链接）：照点的打开总览，不接回记着的终端
    home();
    std::thread::sleep(secs(3));
    kill_app();
    assert_eq!(
        AppSays::link("cca-remote://overview?t=claude", true, &["--ez", "opened", "true"]).wait("opened ", 90),
        "opened none"
    );
}

/// box 上这个会话现在有几处接入（宿主数的：cca remote list --json 的 viewers）；没有这个会话是 -1
fn viewers(fx: &relay::Base, a: &Device, sid: &str) -> i64 {
    let r = fx.cca(a, &["remote", "list", "--json"]);
    assert_eq!(r.code, 0, "{}", r.err);
    relay::parsed(&r.out)["sessions"].list().iter().find(|s| s["id"].str() == sid).map_or(-1, |s| s["viewers"].i64())
}

/// 像系统在内存紧张时那样关掉 App：进程没了，「最近任务」里还在（系统替它留着这一页的状态）。am kill 关不掉有前台服务的进程：
/// 调试版用 run-as 以 App 自己的身份发 SIGKILL（SELinux 的 runas_app 对 untrusted_app_all 有 sigkill）。推送的前台服务系统过一会儿
/// 再开（START_STICKY）
fn kill_app() {
    let pids = adb(&["shell", "pidof", PKG]).1;
    assert!(!pids.trim().is_empty(), "App 没在运行");
    for pid in pids.split_whitespace() {
        let (ok, out) = adb(&["shell", "run-as", PKG, "kill", "-9", pid]);
        assert!(ok, "关不掉 App 的进程 {pid}：{out}");
    }
    wait_for("App 的进程没了", secs(30), || {
        adb(&["shell", "pidof", PKG]).1.split_whitespace().all(|p| !pids.split_whitespace().any(|q| q == p))
    });
}

/// 桌面（Launcher3）问要不要加小组件时「添加」那个按钮上的字（几个版本不一样）
const ADD: &[&str] = &["Add to home screen", "Add automatically", "ADD TO HOME SCREEN", "ADD AUTOMATICALLY"];

/// 没配对时小组件说的（GlanceText.empty）
const UNPAIRED: &str = "打开 cca 和电脑配对后，这里显示各个账号的额度。";

/// 小组件（docs/dev/android.md「小组件」），接着 in_the_emulator（已经配好对、box 放上来了 alice 的用量）：App 取到以后写给小组件的那一份，
/// 另开一份读得出来（封着存；照 iPhone 的 -test-glance）。像在桌面上加的那样放一个（App 请桌面放，桌面问一句，点添加），桌面上画出 alice 那一行
/// （截一张 e2e-widget）；点它打开 App 里 alice 的那一页
fn widget(pid: &str, shots: Option<&Path>) {
    assert_eq!(AppSays::open(&["--ez", "glance", "true"]).wait("glance ", 90), "glance 1 claude:alice:5h=40,周=41");
    AppSays::again(&["--ez", "widget", "true"]).wait("widget asked", 30);
    tap(wait_for("桌面问要不要加小组件", secs(30), || ui_center_any(ADD)));
    // 回到桌面：刚开的模拟器上加在第一页
    let alice = on_home("桌面上的小组件画出 alice 那一行", "alice");
    if let Some(dir) = shots {
        screenshot(dir, "e2e-widget");
    }
    tap(alice);
    // 点的那一下经桌面交给 App（不一定比下面这一次打开先到）：说的是账号的那一页为止
    let w = wait_for("点了小组件打开 App 里的那一页", secs(30), || {
        Some(AppSays::again(&["--ez", "where", "true"]).wait("where ", 30)).filter(|l| l.starts_with("where accounts account:"))
    });
    assert!(w.starts_with(&format!("where accounts account:{pid}/")) && w.ends_with(" claude"), "{w}");
}

/// 直推（docs/dev/android.md「推送」），接着 in_the_emulator（已经配好对、box 上开着会话 sid）：App 在服务器上登记直推、前台服务一直连着收。
/// 回到桌面时会话里说的一条弹成系统的通知（标题、来自哪台电脑、正文），点它回到那个会话的终端；接着这个会话时说的经接着的会话、经直推
/// 各来一份，只弹一次；手机待机（拔了电、关了屏、进了 Doze）时照样马上弹；App 更新以后前台服务自己接着开、接着收
fn direct_push(t: &mut Ctx, h: &mut Term, a: &Device, apk: &str, sid: &str, shots: Option<&Path>) {
    let mut app = AppSays::open(&["--ez", "push", "true", "--es", "screen", "settings"]);
    assert_eq!(app.wait("push 127.0.0.1 ", 60), "push 127.0.0.1 ok usage");
    assert_eq!(app.wait("listen 127.0.0.1 ", 60), "listen 127.0.0.1 open 0");
    assert!(service_running(), "直推的前台服务没开着");
    wait_for("通知栏里常驻的那一条", secs(30), || notified("title", "正在接收通知"));
    if let Some(dir) = shots {
        // 设置里「通知」那一节（往下滚一点）
        adb(&["shell", "input", "swipe", "540", "1500", "540", "700", "300"]);
        std::thread::sleep(Duration::from_secs(1));
        screenshot(dir, "e2e-settings-push");
    }
    // 回到桌面（App 到了后台，不接着会话）：经服务器直推来，弹成系统的通知
    assert!(adb(&["shell", "input", "keyevent", "KEYCODE_HOME"]).0);
    // 来自哪台电脑：App 的配对表里记的名字（配对时 box 上的 cca 说的 box，不是链接里的主机名），和 direct_pushes_reach_the_phone 一样
    say(h, a, "做完了", "从服务器收到");
    assert_eq!(app.wait("noted ", 60), "noted 做完了 | 来自「box」 · alice | 从服务器收到");
    let heard = app.wait("listen 127.0.0.1 note ", 30);
    assert!(heard.ends_with(" shown"), "{heard}");
    wait_for("通知栏里有这一条", secs(30), || notified("text", "从服务器收到"));
    // 拉下通知栏，点它：App 打开、接入说话的这个会话
    assert!(adb(&["shell", "cmd", "statusbar", "expand-notifications"]).0);
    std::thread::sleep(Duration::from_secs(2));
    if let Some(dir) = shots {
        screenshot(dir, "e2e-notification");
    }
    tap(wait_for("通知栏里找到这一条", secs(30), || ui_center("从服务器收到")));
    app.wait(&format!("terminal {sid} open"), 90);
    // 接着这个会话时说的：接着的会话推来一份（NOTIFY）、直推一份，同一个编号，只弹先到的那一份
    say(h, a, "在等你", "两条路都来");
    let noted = app.wait("noted 在等你 | ", 60);
    assert!(noted.ends_with(" | 两条路都来"), "{noted}");
    let heard = app.wait("listen 127.0.0.1 note ", 30);
    assert!(heard.ends_with(" seen") || heard.ends_with(" shown"), "{heard}");
    std::thread::sleep(Duration::from_secs(3));
    app.pull();
    assert!(!app.unread.iter().any(|l| l.starts_with("noted ")), "弹了两次：{:?}", app.seen);
    let mut app = AppSays::again(&["--ez", "leave", "true"]);
    app.wait("left ok", 60);
    // 待机：拔了电、关了屏、进了 Doze（前台服务的进程不受 Doze 断网），说的一条照样马上弹。模拟器的系统默认没开深度待机
    // （config_enableAutoPowerModes：force-idle 只说「not enabled」），先打开（模拟器每次开机都是新的，不用关回去）
    t.defer(awake);
    assert!(adb(&["shell", "dumpsys", "battery", "unplug"]).0);
    assert!(adb(&["shell", "input", "keyevent", "KEYCODE_SLEEP"]).0);
    let (ok, out) = adb(&["shell", "dumpsys", "deviceidle", "enable", "deep"]);
    assert!(ok, "打开深度待机：{out}");
    let (ok, out) = adb(&["shell", "dumpsys", "deviceidle", "force-idle", "deep"]);
    assert!(ok && out.contains("Now forced in to deep idle mode"), "进不了 Doze：{out}");
    assert_eq!(adb(&["shell", "dumpsys", "deviceidle", "get", "deep"]).1.trim(), "IDLE", "force-idle 说：{out}");
    say(h, a, "做完了", "待机时也收到");
    wait_for("待机时也弹出通知", secs(60), || notified("text", "待机时也收到"));
    awake();
    // App 更新（换上同一份：进程停了，系统发 MY_PACKAGE_REPLACED）：前台服务自己接着开、接着收（没连上时说的留在服务器的信箱里）
    let (ok, out) = adb(&["install", "-r", apk]);
    assert!(ok, "更新不了 {apk}：{out}");
    wait_for("更新以后前台服务又开着了", secs(60), service_running);
    say(h, a, "做完了", "更新以后也收到");
    wait_for("更新以后也弹出通知", secs(60), || notified("text", "更新以后也收到"));
}

/// 不再假装待机：插上电、出 Doze、亮屏、解锁
fn awake() {
    adb(&["shell", "dumpsys", "deviceidle", "unforce"]);
    adb(&["shell", "dumpsys", "battery", "reset"]);
    adb(&["shell", "input", "keyevent", "KEYCODE_WAKEUP"]);
    adb(&["shell", "wm", "dismiss-keyguard"]);
}

/// 直推的前台服务开着（dumpsys 列出的这个 App 的服务里有它）
fn service_running() -> bool {
    adb(&["shell", "dumpsys", "activity", "services", PKG]).1.contains(&format!("{PKG}/.PushService"))
}

/// 系统的通知里有一条的 android.标题、正文（key：title、text）是 value（dumpsys 带 --noredact 才写出字）
fn notified(key: &str, value: &str) -> bool {
    adb(&["shell", "dumpsys", "notification", "--noredact"]).1.contains(&format!("android.{key}=String ({value})"))
}

/// 屏幕上（uiautomator 看到的，拉下来的通知栏也在里面）写着 text 的那一个的中心；这会儿没看到（还在动、没找到）是 None
fn ui_center(text: &str) -> Option<(u32, u32)> {
    ui_center_any(&[text])
}

/// 点屏幕上的这一点
fn tap((x, y): (u32, u32)) {
    assert!(adb(&["shell", "input", "tap", &x.to_string(), &y.to_string()]).0, "点不了 ({x}, {y})");
}

/// 回到桌面，等写着 text 的出现（桌面上的小组件；桌面刚换过来时还在动，一直按 HOME 再看）：回它的中心
fn on_home(what: &str, text: &str) -> (u32, u32) {
    wait_for(what, secs(30), || {
        adb(&["shell", "input", "keyevent", "KEYCODE_HOME"]);
        ui_center(text)
    })
}

/// 写着 texts 里哪一句的那一个的中心（照先后找，只看一次屏幕）
fn ui_center_any(texts: &[&str]) -> Option<(u32, u32)> {
    let on_device = "/data/local/tmp/cca-test-ui.xml";
    if !adb(&["shell", "uiautomator", "dump", on_device]).0 {
        return None;
    }
    let xml = adb(&["shell", "cat", on_device]).1;
    let bounds = re(r#"bounds="\[(\d+),(\d+)\]\[(\d+),(\d+)\]""#);
    let nodes: Vec<&str> = re(r"<node [^>]*>").find_iter(&xml).map(|m| m.as_str()).collect();
    texts.iter().find_map(|text| {
        let want = format!(r#" text="{text}""#);
        nodes.iter().filter(|n| n.contains(&want)).find_map(|n| {
            let c = bounds.captures(n)?;
            let v: Vec<u32> = (1..=4).map(|i| c[i].parse().unwrap_or(0)).collect();
            Some(((v[0] + v[2]) / 2, (v[1] + v[3]) / 2))
        })
    })
}
