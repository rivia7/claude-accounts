//! 手机那一头的协议核心的测试：iPhone（tests/ios_kit.rs：ios/CcaRemoteKit，Swift）和 Android（tests/android_kit.rs：android/kit，Kotlin）
//! 共用（docs/dev/ios.md、docs/dev/android.md「测试」）。两份照同一份文档写，测的也是同一套；[`Phone`] 说测哪一份。
//! - [`against_the_spec`]：kit::spec（照 server/README.md 独立写的那一份）出数据，那一份的对照程序（iPhone 的 ios/Tests/KitTests、
//!   Android 的 ccaguest kit-tests）逐项核对；它封的配对消息、发的记录、拼的 LAUNCH、签名再拿回这边核对（签名用 ssh-keygen -Y verify）
//! - [`pair_list_attach_type`]、[`wrong_pin_and_used_code`]、[`session_ends`]、[`a_phone_renames_and_pastes`]、[`a_phone_decides_review_findings`]、
//!   [`lan_direct_from_the_phone`]、[`a_phone_launches_a_session`]、[`a_phone_resumes_a_session`]、
//!   [`a_phone_manages_the_host`]、[`a_phone_manages_team_things`]、[`a_phone_plans_tasks`]（定时任务）、[`pushes_reach_the_phone`]、[`accounts_reach_the_phone`]、
//!   [`a_phone_behind_an_entry`]（连不上服务器的手机经入口走）、[`a_phone_opens_a_shared_session`]、
//!   [`a_phone_shares_a_session`]（会话共享的两头）：整条路。box 上是真的 cca（辅助程序：
//!   在宿主里运行的会话、remote-pair-show --web），手机那一头是 ccaguest（和 App 用的是同一份协议核心：钉住证书的 HTTPS、TCP 进数据端口）：
//!   扫二维码（链接）配对、列会话、接入、敲键、只看、取消配对、远程启动、远程管理；登记推送，会话里的通知、额度的通知经服务器、推送网关
//!   （kit::apnsfake 的假网关、假推送服务）送到，像通知扩展那样拿通知密钥解开；列会话时带回 box 上的账号
//!
//! 夹具（Base、服务器）在 kit::relay 里。

use crate::apnsfake::{Gateway, Knobs};
use crate::fleet::{self, Device};
use crate::fsx::{self, wait_for};
use crate::harness::{self, Ctx};
use crate::json::{self, Style, Value};
use crate::proc::{Child, Cmd, Stdio};
use crate::relay::{self, has, secs, Base, Entry, Old, Pace, Popen};
use crate::spec::{self, Channel};
use crate::{crypto, list, obj, pki};
use std::ffi::OsString;
use std::fs::File;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// 测哪一份：ccaguest、对照的程序在哪、怎么起，设备叫什么
pub struct Phone {
    /// ccaguest（iPhone 的是 swiftc 编的程序；Android 的是 Gradle 的 installDist 出的脚本，用 java 跑）。against_the_spec 不用
    pub guest: PathBuf,
    /// 对照 kit::spec 的程序和它前面的参数，后面接 in.json、out.json（iPhone 的 KitTests；Android 的 ccaguest kit-tests）。只有
    /// against_the_spec 用
    pub kit_tests: Vec<OsString>,
    /// 起它们时从这个进程带过去的环境变量（别的都不带）：Android 的要找得到 java、UTF-8 的 locale（JVM 照它解命令行参数）
    pub env: &'static [&'static str],
    /// 配对时告诉电脑的设备名（对照的程序封配对消息时也用这个名字）
    pub name: &'static str,
    /// 另一台（同一个配对码只能用一次、只推开着的会话）
    pub other: &'static str,
    /// ccaguest 的 status 带不带 `android`（那台电脑说的 Android App 最近一次改动的那一版，Android 才有：App 的新版本提示）
    pub android: bool,
}

/// 路径当参数用（临时目录都是 UTF-8 的）
pub fn text(path: &Path) -> String {
    path.to_str().unwrap_or_else(|| panic!("路径不是 UTF-8：{}", path.display())).to_string()
}

// ---- 对照 kit::spec ----

/// 对照的程序跑完通过的项数：Swift（ios/Tests/KitTests）、Kotlin（android/guest 的 KitTests）一项对一项，跑出来一样多。两边都加了对照项再把它
/// 改成新的数（只加了一边的话另一边跑不过）；少了是有一段输入没认出来、整段跳过了
pub const KIT_CHECKS: u32 = 752;

/// 0、7、14……（每个字节是下标乘 7 的低 8 位）
fn pattern(n: usize) -> Vec<u8> {
    (0..n).map(|i| (i * 7) as u8).collect()
}

/// 证书（PEM）换成 DER
fn der_of(cert: &Path) -> Vec<u8> {
    let mut cmd = Cmd::new("openssl");
    cmd.args(["x509", "-in"]).arg(cert).args(["-outform", "der"]).pass_env(&["PATH"]);
    cmd.output().unwrap_or_else(|e| panic!("{e}")).check().stdout
}

/// 网址里的一项：字母、数字和 `-._~` 原样，别的（UTF-8 的每个字节）写成 %XX（Python 的 `quote(s, safe='-._~')`）
fn enc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

pub fn against_the_spec(t: &mut Ctx, phone: &Phone) {
    assert!(!phone.kit_tests.is_empty(), "没给对照的程序");
    let d = t.tmp("cca-kit-");
    let hx = |b: &[u8]| crypto::hex(b);
    let code_row = |c: &[u8]| obj! { "hex" => hx(c), "text" => spec::code_text(c), "rid" => spec::pair_keys(c).2 };
    let codes: Vec<Vec<u8>> = vec![crypto::random(10), crypto::random(10), crypto::random(10), vec![0; 10], vec![0xff; 10]];
    let mut v = json::Obj::new();
    let rows: Vec<Value> = codes[..2].iter().chain(&codes[3..]).map(|c| code_row(c)).collect();
    v.insert("codes", Value::List(rows));
    v.insert(
        "bad_codes",
        list![
            "",
            "ABCD-EFGH-JKMN-PQR",
            "ABCD-EFGH-JKMN-PQRST",
            "ABCD-EFGH-JKMN-PQRU",
            "ABCD-EFGH-JKMN-PQR*",
            "ＡBCD-EFGH-JKMN-PQRS"
        ],
    );
    // 配对
    let code = &codes[2];
    let (kc, keys, rid) = spec::pair_keys(code);
    let (na, nb) = (crypto::random(32), crypto::random(32));
    let (fpa, fpb) = (format!("SHA256:{}xyz", "a/b+".repeat(10)), format!("SHA256:{}", "Q".repeat(43)));
    let (p, pid) = spec::pair_secret(&kc, &na, &nb, &fpa, &fpb);
    // 共享一个会话的：宿主多写两项，share 和一把一次性公钥 x。写着 share、样子不对的（share 不是对象、少一样、编号不对、秒数不对，
    // x 没有、短了、不是十六进制）解不开
    let lent = crypto::token_hex(16);
    let once = spec::Once::new();
    let xa = once.public.clone();
    let share_msg = |more: Value| spec::share_msg(&keys, &rid, "a", &fpa, &na, "Mac 上的 cca", &more);
    let good = obj! { "sid" => &lent, "ttl" => 5400 };
    let mut share_odd: Vec<Value> = [
        Value::Bool(true),
        Value::Null,
        obj! { "sid" => &lent },
        obj! { "sid" => "x".repeat(32), "ttl" => 60 },
        obj! { "sid" => lent[..16].to_string(), "ttl" => 60 },
        obj! { "sid" => &lent, "ttl" => 0 },
        obj! { "sid" => &lent, "ttl" => "60" },
    ]
    .into_iter()
    .map(|s| share_msg(obj! { "share" => s, "x" => hx(&xa) }))
    .collect();
    share_odd.push(share_msg(obj! { "share" => good.clone() }));
    share_odd.extend([hx(&xa[..31]), "zz".repeat(32)].map(|x| share_msg(obj! { "share" => good.clone(), "x" => x })));
    v.insert(
        "pair",
        obj! {
            "code" => hx(code), "other_code" => crypto::token_hex(10),
            "msg_share" => share_msg(obj! { "share" => good.clone(), "x" => hx(&xa) }), "share" => good, "x_a" => hx(&xa),
            "share_odd" => share_odd,
            "msg_a" => spec::pair_msg(&keys, &rid, "a", &fpa, &na, "Mac 上的 cca"),
            "fp_a" => &fpa, "n_a" => hx(&na), "name_a" => "Mac 上的 cca", "nb" => hx(&nb), "fp_b" => &fpb, "p" => hx(&p), "pid" => &pid
        },
    );
    // 会话的说明
    let sid = crypto::token_hex(16);
    let cwd = format!("~/srv/{}", "x".repeat(300));
    // 会话的内容简介：换行、几个空白并成一个空格，看不见的字符去掉，最多 80 个字
    let topic = format!("修\n  登录\u{202e}{}", "长".repeat(100));
    // 别名：一样清理，最多 40 个字；只让看的说明里写了能改名、贴图片也不算
    let alias = format!("部署\t  脚本\u{202e}{}", "名".repeat(60));
    let doc = obj! {
        "v" => 1, "machine" => "box\u{202e}\u{1b}", "tool" => "claude", "name" => "账号 1", "cwd" => &cwd, "since" => 1763800000.5,
        "access" => "view", "topic" => &topic, "alias" => &alias, "rename" => true, "image" => true
    };
    // 多账号协作（说明里的 swarm、turn；和辅助程序 local.rs 的 SwarmTag::from_dict、Turn::from_dict，far.rs 的 sane_time 一样）：编号是 16 个
    // 小写十六进制字符，队员的名字 1～24 个小写字母、数字、-（不以 - 开头），role、state 认得的才算，样子不对的当没有；at 不是数、不在 0～1e11 里
    // 是 0，limit 只认 true，code 只认整数；领队的 board（看板最新一条的编号，far.rs 的 dir_doc）只认不小于 0 的整数，别的是 0，队员的不认
    let sa = "0123456789abcdef";
    let worker = |n: &str| obj! { "id" => sa, "role" => "worker", "name" => n };
    let tag = |worker: bool, name: &str| obj! { "id" => sa, "worker" => worker, "name" => name };
    let led = |board: i64| obj! { "id" => sa, "worker" => false, "name" => "", "board" => board };
    let turn =
        |state: &str, at: Value, limit: bool, code: Value| obj! { "state" => state, "at" => at, "limit" => limit, "code" => code };
    let sw_case = |swarm: Value, turn: Value, want_swarm: Value, want_turn: Value| {
        let mut doc = obj! { "v" => 1, "machine" => "m" };
        let o = doc.as_obj_mut().expect("对象");
        for (k, x) in [("swarm", swarm), ("turn", turn)] {
            if !x.is_null() {
                o.insert(k, x);
            }
        }
        obj! { "blob" => spec::dir_seal(&p, &pid, &sid, &doc), "want" => obj! { "swarm" => want_swarm, "turn" => want_turn } }
    };
    let (n24, null) = ("a".repeat(24), Value::Null);
    let swarm_cases = list![
        sw_case(obj! { "id" => sa, "role" => "lead" }, null.clone(), tag(false, ""), null.clone()),
        sw_case(obj! { "id" => sa, "role" => "lead", "name" => "x" }, null.clone(), tag(false, ""), null.clone()),
        sw_case(obj! { "id" => sa, "role" => "lead", "board" => 7 }, null.clone(), led(7), null.clone()),
        sw_case(obj! { "id" => sa, "role" => "lead", "board" => -3 }, null.clone(), led(0), null.clone()),
        sw_case(obj! { "id" => sa, "role" => "lead", "board" => "7" }, null.clone(), led(0), null.clone()),
        sw_case(obj! { "id" => sa, "role" => "lead", "board" => 2.5 }, null.clone(), led(0), null.clone()),
        sw_case(obj! { "id" => sa, "role" => "lead", "board" => true }, null.clone(), led(0), null.clone()),
        sw_case(obj! { "id" => sa, "role" => "worker", "name" => "w1", "board" => 5 }, null.clone(), tag(true, "w1"), null.clone()),
        sw_case(
            worker("api-2"),
            obj! { "state" => "failed", "at" => 1763800000.5, "limit" => true },
            tag(true, "api-2"),
            turn("failed", Value::from(1763800000.5), true, null.clone())
        ),
        sw_case(
            worker(&n24),
            obj! { "state" => "ended", "at" => 1763800001.25, "code" => 3 },
            tag(true, &n24),
            turn("ended", Value::from(1763800001.25), false, Value::from(3))
        ),
        sw_case(
            worker("w1"),
            obj! { "state" => "done", "at" => "x", "limit" => "yes", "code" => "3" },
            tag(true, "w1"),
            turn("done", Value::from(0), false, null.clone())
        ),
        sw_case(
            worker("w1"),
            obj! { "state" => "ask", "at" => 1e12, "limit" => 1 },
            tag(true, "w1"),
            turn("ask", Value::from(0), false, null.clone())
        ),
        sw_case(worker("w1"), obj! { "state" => "paused", "at" => 1763800000.5 }, tag(true, "w1"), null.clone()),
        sw_case(worker("w1"), Value::from("done"), tag(true, "w1"), null.clone()),
        sw_case(
            null.clone(),
            obj! { "state" => "working", "at" => -5 },
            null.clone(),
            turn("working", Value::from(0), false, null.clone())
        ),
        sw_case(obj! { "id" => "0123456789ABCDEF", "role" => "lead" }, null.clone(), null.clone(), null.clone()),
        sw_case(obj! { "id" => "0123456789abcde", "role" => "lead" }, null.clone(), null.clone(), null.clone()),
        sw_case(obj! { "id" => sa, "role" => "worker" }, null.clone(), null.clone(), null.clone()),
        sw_case(worker("-x"), null.clone(), null.clone(), null.clone()),
        sw_case(worker("Api"), null.clone(), null.clone(), null.clone()),
        sw_case(worker("a b"), null.clone(), null.clone(), null.clone()),
        sw_case(worker(&"a".repeat(25)), null.clone(), null.clone(), null.clone()),
        sw_case(obj! { "id" => sa, "role" => "boss" }, null.clone(), null.clone(), null.clone()),
        sw_case(obj! { "role" => "lead" }, null.clone(), null.clone(), null.clone()),
        sw_case(Value::from("lead"), null.clone(), null.clone(), null.clone())
    ];
    // 能共享的会话的说明（宿主给能操作的配对写的那种：什么都有）
    let lending = |access: &str, share: Value, shared: i64| {
        obj! {
            "v" => 1, "machine" => "box", "tool" => "claude", "name" => "账号 1", "cwd" => "~/srv", "since" => 1763800000.5, "aid" => "ab".repeat(16),
            "access" => access, "topic" => "修复登录", "alias" => "部署", "rename" => true, "image" => true, "end" => true,
            "lan" => list!["192.0.2.10:5"], "swarm" => obj! { "id" => sa, "role" => "lead" }, "share" => share, "shared" => shared
        }
    };
    v.insert(
        "dir",
        obj! {
            "p" => hx(&p), "pid" => &pid, "sid" => &sid, "blob" => spec::dir_seal(&p, &pid, &sid, &doc),
            "forged" => spec::dir_seal(&crypto::random(32), &pid, &sid, &doc),
            "control" => spec::dir_seal(&p, &pid, &sid, &obj! { "v" => 1, "machine" => "m", "since" => true }),
            // 那一头结束得了它（能操作的配对：远程启动的、终端里起的会话都算）；只让看的写了也不算，不是 true 的（字、数）不算
            "ends" => spec::dir_seal(&p, &pid, &sid, &obj! { "v" => 1, "machine" => "m", "access" => "control", "end" => true }),
            "ends_view" => spec::dir_seal(&p, &pid, &sid, &obj! { "v" => 1, "machine" => "m", "access" => "view", "end" => true }),
            "ends_odd" => spec::dir_seal(&p, &pid, &sid, &obj! { "v" => 1, "machine" => "m", "end" => "yes" }),
            "ends_one" => spec::dir_seal(&p, &pid, &sid, &obj! { "v" => 1, "machine" => "m", "end" => 1 }),
            // 能操作的配对：改得了名、贴得了图片；不是 true 的（字、数）不算
            "tools" => spec::dir_seal(&p, &pid, &sid, &obj! { "v" => 1, "machine" => "m", "access" => "control", "rename" => true, "image" => true }),
            "tools_odd" => spec::dir_seal(&p, &pid, &sid, &obj! { "v" => 1, "machine" => "m", "rename" => "yes", "image" => 1 }),
            // 能操作的配对：共享得了、现在共享着几个；只让看的写了也不算，不是 true 的、负数不算
            "share" => spec::dir_seal(&p, &pid, &sid, &lending("control", Value::Bool(true), 3)),
            "share_view" => spec::dir_seal(&p, &pid, &sid, &lending("view", Value::Bool(true), 3)),
            "share_odd" => spec::dir_seal(&p, &pid, &sid, &lending("control", Value::from("yes"), -2)),
            // 宿主在局域网里的地址（和辅助程序 far.rs 的 lan_of 的测试同一份）：样子不对的、端口是 0 的、不是字的不要，最多 4 个
            "lan" => spec::dir_seal(&p, &pid, &sid, &obj! { "v" => 1, "machine" => "m", "lan" => list![
                "192.168.1.20:52011", "x", "[::1]:3", "10.0.0.5:0", 5, "192.0.2.10:5", "198.51.100.7:9", "203.0.113.9:9", "192.0.2.11:8"
            ] }),
            "swarm" => swarm_cases,
            "want" => obj! {
                "machine" => "box", "tool" => "claude", "name" => "账号 1", "cwd" => &cwd[..200], "since" => 1763800000.5, "view" => true,
                "topic" => format!("修 登录{}", "长".repeat(76)),
                "alias" => format!("部署 脚本{}", "名".repeat(35)),
                "lan" => list!["192.168.1.20:52011", "192.0.2.10:5", "198.51.100.7:9", "203.0.113.9:9"]
            }
        },
    );
    // 推送的通知（辅助程序的 note_seal 封的那种）：标题、副标题、正文清理过、限长度；别的配对的、别的密钥封的、样子不对的都不认
    let (nid, nsid) = (crypto::token_hex(8), crypto::token_hex(16));
    let long = format!("改好了\n两处{}", "字".repeat(300));
    let note = |patch: &[(&str, Value)]| {
        let mut doc = obj! {
            "v" => 1, "id" => &nid, "sid" => &nsid, "at" => 1763800000, "title" => "做完了\u{1b}[31m", "subtitle" => "alice · work\u{202e}",
            "body" => &long
        };
        let o = doc.as_obj_mut().expect("对象");
        for (k, x) in patch {
            if x.is_null() {
                o.remove(k);
            } else {
                o.insert(*k, x.clone());
            }
        }
        doc
    };
    let body: String = format!("改好了两处{}", "字".repeat(300)).chars().take(240).collect();
    v.insert(
        "note",
        obj! {
            "p" => hx(&p), "pid" => &pid, "key" => hx(&crypto::hmac_sha256(&p, b"cca-remote/v1/note")),
            "other_pid" => crypto::token_hex(16), "other_p" => hx(&crypto::random(32)),
            "blob" => spec::note_seal(&p, &pid, &note(&[])),
            "forged" => spec::note_seal(&crypto::random(32), &pid, &note(&[])),
            "no_id" => spec::note_seal(&p, &pid, &note(&[("id", Value::Null)])),
            "bad_id" => spec::note_seal(&p, &pid, &note(&[("id", Value::from("0123456789ABCDEF"))])),
            "bad_sid" => spec::note_seal(&p, &pid, &note(&[("sid", Value::from("xyz"))])),
            "empty" => spec::note_seal(&p, &pid, &note(&[("title", Value::from("")), ("body", Value::from(" \u{1b}"))])),
            "v2" => spec::note_seal(&p, &pid, &note(&[("v", Value::from(2))])),
            "dir" => spec::dir_seal(&p, &pid, &nsid, &note(&[])),
            "want" => obj! {
                "id" => &nid, "sid" => &nsid, "at" => 1763800000, "title" => "做完了[31m", "subtitle" => "alice · work", "body" => &body
            }
        },
    );
    // 账号的状态（辅助程序的 status_seal 封的那种，3.7.5 起）：读成模型；额度用完的规则和辅助程序 status.rs 的 exhausted 一样（下面这几种
    // 情形和那里的 what_counts_as_used_up、antigravity_counts_the_least_used_group 是同样的）
    let now = 1_794_000_000.0; // UTC 21:20
    let patched = |mut doc: Value, patch: &[(&str, Value)]| {
        let o = doc.as_obj_mut().expect("对象");
        for (k, x) in patch {
            if x.is_null() {
                o.remove(k);
            } else {
                o.insert(*k, x.clone());
            }
        }
        doc
    };
    let win = |u: f64, r: f64| obj! { "utilization" => u, "resets_epoch" => r, "reset" => false };
    let usage = |five: Value, week: Value| {
        obj! {
            "source" => "live", "fetched_epoch" => now - 60.0, "stale" => false, "error_code" => Value::Null, "five_hour" => five,
            "seven_day" => week, "model_scoped" => Value::List(vec![]), "use_first" => Value::Null
        }
    };
    let row = |id: char, name: &str, tool: &str, login: &str, u: Value| {
        obj! {
            "id" => id.to_string().repeat(16), "tool" => tool, "name" => name, "kind" => "oauth", "login" => login, "plan" => "Max",
            "tier" => "premium", "busy" => false, "usage" => u, "weeks" => Value::Null
        }
    };
    let bucket = |slot: &str, u: f64, r: f64| {
        obj! { "utilization" => u, "resets_epoch" => r, "reset" => false, "slot" => slot, "disabled" => false, "remaining_amount" => Value::Null }
    };
    let alice_usage = patched(
        usage(win(100.0, now + 3600.0), win(41.0, now + 3.0 * 86400.0)),
        &[
            (
                "model_scoped",
                list![obj! {
                    "name" => "Fable", "utilization" => 18.0, "resets_epoch" => now + 3.0 * 86400.0, "reset" => false,
                    "allowance_percent_of_weekly" => 50.0, "used_percent_of_weekly" => 9.0
                }],
            ),
            ("outdated_login_plan", Value::from("Max\u{202e}")),
        ],
    );
    let week = |start: f64, used: f64, current: bool| {
        obj! {
            "start_epoch" => start, "end_epoch" => start + 7.0 * 86400.0, "used_percent" => used, "resets" => 0.0, "current" => current,
            "partial" => false
        }
    };
    // 折合金额（status.rs 的 cost_of 给的样子）：按周的有一项是 120 小时（中间换过切法），开始有记录的时间在第二项里面；按模型、
    // 按设备的各有一项特别的（没名字的是没按模型记下的那一部分；以前的 cca 给的只有三四样；少几项的设备不要）。3.8.0 起：每一项的请求数、
    // 其中没有公开价格的（比金额少几项的从后往前对齐）、今天是那台电脑上的哪天、读缓存的和输入的 token、没有公开价格的模型、没算进来的设备的
    // 名字；按模型的每一行带请求数、缓存命中率、token；每台设备带编号（不是 16 个小写十六进制字符的不要），两台以上时带它自己的那一份。
    // 后来加的：每一项的 token（tk：比金额少几项的从后往前对齐，不是四个数的不要，负的算 0）、按模型的每一行最后的四样 token（2026-12-02 起
    // 设备的那几行也带）
    let (week_end, day_end) = (now + 3.0 * 86400.0, now + 2.0 * 3600.0);
    let cost = obj! {
        "since" => week_end - 432.0 * 3600.0, "weeks" => list![0, 1250, 4800, 483], "week_end" => week_end,
        "week_hours" => list![168, 168, 120, 168], "days" => list![120, 0, 377], "day_end" => day_end, "sum" => list![6533, 497],
        "average" => list![4800, Value::Null], "average_n" => list![1, 0], "cache_hit" => list![0.973, Value::Null], "sync" => "error",
        "missing" => 2, "missing_names" => list!["mini\u{202e}", "", "air"],
        "req" => list![list![1, 2, 3, 4], list![5, 6]], "unpriced" => list![list![0, 0, 1, 0], list![0, 0, 0]], "day_date" => "2026-11-01",
        "hit_tokens" => list![list![973, 1000], Value::Null], "unpriced_models" => list!["codex-auto-review", ""], "unpriced_n" => 1,
        "tk" => list![
            list![list![10, 20, 30, 40], list![1, 2, 3], list![120334, 802112, 210334112, 4011223]],
            list![list![5, 6, 7, 8], Value::Null, list![-3, 1.6, 2, "x"]]
        ],
        "models" => list![
            list![
                "claude-opus-5-5",
                5000,
                400,
                Value::Null,
                list![30, 4],
                list![0, 0],
                list![0.97, 0.5],
                list![list![97, 100], list![1, 2]],
                list![list![20, 5, 80, 1], list![1, 2, 3, 4]]
            ],
            list![Value::Null, 1533, 97],
            list!["claude-haiku-5-6", 0, 0, "claude-haiku-5-5", list![3, 0], list![3, 0], list![Value::Null, Value::Null]]
        ],
        "devices" => list![
            list![
                "studio-mac",
                1,
                5000,
                400,
                0,
                now - 60.0,
                obj! {
                    "k" => "0123456789abcdef", "weeks" => list![1250, 3750], "days" => list![0, 0, 400], "sum" => list![5000, 400],
                    "average" => list![3750, Value::Null], "average_n" => list![1, 0], "cache_hit" => list![0.9, Value::Null],
                    "models" => list![list![
                        "claude-opus-5-5",
                        5000,
                        400,
                        Value::Null,
                        list![20, 3],
                        list![0, 0],
                        list![0.9, Value::Null],
                        list![list![90, 100], Value::Null],
                        list![list![10, 2, 90, 0], Value::Null]
                    ]]
                }
            ],
            list!["office-imac\u{202e}", 0, 1533, 97, 1, Value::Null, obj! { "k" => "BAD" }],
            list!["short", 1]
        ]
    };
    let alice = patched(
        row('a', "alice", "claude", "logged_in", alice_usage),
        &[
            ("app", Value::from(true)),
            ("cli", Value::from(2)),
            ("since", Value::from(now - 7200.5)),
            // 状态栏记下的这次合计花了多少（分；row_of 的 usd）、两个会话里只有一个记下了（usd_n）
            ("usd", Value::from(342)),
            ("usd_n", Value::from(1)),
            // 触发 SafeGuard 的次数（guard_of）：不认得的类别没给说法时手机用编号，说法清理过，不是一类几次的不要
            (
                "sg",
                obj! {
                    "d" => 2, "w" => 3, "m" => 5, "t" => 12, "next" => 60, "last" => now - 300.0, "until" => now + 1500.0, "mins" => 30,
                    "k" => list![
                        list!["cyber", "网络安全\u{202e}", 9], list!["zz_new", "", 2], list!["", "没写类别", 1], "bad", list!["bio", "生物", 0]
                    ]
                },
            ),
            // 其中放在远程会话里的那一个花了多少（分；row_of 的 ss）：编号不像、负的手机不认
            ("ss", obj! { "ab".repeat(16) => 125, "zz" => 1, "cd".repeat(16) => -5 }),
            ("cost", cost),
            ("aid", Value::from("ab".repeat(16))),
            ("color", Value::from("#7C3AED")),
            ("badge", Value::from("AL")),
            ("busy", Value::from(true)),
            // 出口检测（status.rs 的 net_of）、为什么用不了（why_of）、哪个 Team 给的（team_name）
            (
                "net",
                obj! {
                    "result" => "restricted", "region" => "某地\u{202e}", "trust" => 40, "trust_label" => "可疑", "dns" => "leak", "webrtc" => "note",
                    "at" => now - 101.0, "source" => "launch", "why" => "节点的服务器没有回应\u{202e}"
                },
            ),
            ("why", obj! { "app" => "app_missing", "cli" => "tool_missing" }),
            ("team", Value::from("示例 Team\u{202e}")),
            // 「恢复默认别名」能改回哪几个 Team 给的别名（doc_for：只给能远程管理的手机）：编号不对、没有别名、重复的手机不要
            (
                "team_aliases",
                list![
                    obj! { "id" => "1234567890abcdef", "name" => "示例 Team\u{202e}", "alias" => "alice", "same" => true },
                    obj! { "id" => "BAD", "name" => "x", "alias" => "x" },
                    obj! { "id" => "fedcba0987654321", "name" => "设计组", "alias" => "" },
                    obj! { "id" => "fedcba0987654321", "name" => "设计组", "alias" => "设计-1", "locked" => true },
                    obj! { "id" => "1234567890abcdef", "name" => "重复", "alias" => "重复" },
                    obj! { "id" => "0f0f0f0f0f0f0f0f", "alias" => "没名字" }
                ],
            ),
            // 端口池的实况里它的端口连不上（status.rs 的 live_of：那台电脑的界面 App 开着时才有）
            ("port", Value::from("closed")),
            (
                "weeks",
                obj! {
                    "weeks" => list![week(now - 4.0 * 86400.0, 41.0, true), week(now - 11.0 * 86400.0, 63.0, false)],
                    "summary" => obj! { "weeks" => 1.0, "average_percent" => 63.0, "maxed" => 0.0, "under_half" => 0.0 }
                },
            ),
        ],
    );
    let bob_usage = patched(usage(win(100.0, now + 60.0), Value::Null), &[("error_code", Value::from("auth"))]);
    // 从没测过出口（{}）；第三方 API 的模型
    let bob = patched(
        row('b', "bob", "codex", "logged_in", bob_usage),
        &[
            ("net", obj! {}),
            ("model", Value::from("model-x\u{202e}")),
            ("port", Value::from("weird")),
            ("usd", Value::from(100)),
            // 一共 0 次：手机当没触发过
            ("sg", obj! { "d" => 1, "t" => 0 }),
        ],
    );
    // 过时了、换了节点测的出口（纯净度到 100 为止）；没登录，额度是同一个 Team 里别的设备查到、同步来的（usage_of 的 by、row_of 的 usage_sync）
    let away = patched(
        usage(win(100.0, now + 60.0), Value::Null),
        &[("source", Value::from("cache")), ("by", Value::from("mini\u{202e}"))],
    );
    let carol = patched(
        row('c', "carol", "claude", "logged_out", away),
        &[
            ("usage_sync", Value::from(true)),
            ("net", obj! { "result" => "ok", "stale" => true, "applies" => false, "trust" => 140 }),
            // 以前触发过几次，建议停的时候过了
            ("sg", obj! { "d" => -1, "t" => 4, "until" => now - 5.0 }),
        ],
    );
    let dave =
        row('d', "dave", "claude", "logged_in", usage(win(99.6, now + 600.0), obj! { "utilization" => 100.0, "reset" => true }));
    let gem_usage = patched(
        usage(Value::Null, Value::Null),
        &[(
            "quota_groups",
            list![
                obj! { "name" => "Gemini Models", "buckets" => list![bucket("five_hour", 100.0, now + 100.0), bucket("seven_day", 100.0, now + 5000.0)] },
                obj! {
                    "name" => "Claude and GPT models",
                    "buckets" => list![bucket("five_hour", 30.0, now + 200.0), bucket("seven_day", 100.0, now + 4000.0)]
                }
            ],
        )],
    );
    // Antigravity 每组额度各记一份每周用量（status.rs 的 groups_of：weeks_groups）；没有 id 的组手机不要
    // 实际模型（status.rs 的 act_of：一行是 [结论, 来源, 选的模型, 实际模型, 几次, 头一次, 最近一次]）：结论码不像样的、没有实际模型的、重复的、
    // 不是一行的不要；认不出的结论、后面多出来的项照样认；一致的那几行选的模型是空的，时间可以没有
    let gem_act = obj! {
        "n" => 1840, "d" => 49, "days" => 30, "more" => 2,
        "rows" => list![
            list!["other", "cli", "Gemini Neon (High)", "gemini-4-carbon", 12, now - 7200.0, now - 3600.0],
            list!["variant", "cli", "Gemini Carbon (High)\u{202e}", "gemini-4-carbon-ultra-b", 37.4, now - 7200.0, now - 3600.0, "以后加的"],
            list!["zz_new", "cli", "Gemini Neon (High)", "gemini-4-argon", 1, Value::Null, now],
            list!["Bad Verdict", "cli", "x", "y", 1, now, now],
            list!["other", "cli", "x", "", 1, now, now],
            list!["other", "cli", "Gemini Neon (High)", "gemini-4-carbon", 5, now, now],
            "nope",
            list!["same", "cli", "", "gemini-4-neon", 1790]
        ]
    };
    let gem = patched(
        row('e', "gem", "agy", "logged_in", gem_usage),
        &[
            (
                "weeks_groups",
                list![
                    obj! {
                        "id" => "gemini-weekly", "name" => "Gemini Models", "weeks" => list![week(now - 4.0 * 86400.0, 52.0, true)],
                        "summary" => obj! { "weeks" => 0.0, "average_percent" => Value::Null, "maxed" => 0.0, "under_half" => 0.0 }
                    },
                    obj! { "name" => "no id", "weeks" => list![] },
                    obj! { "id" => "3p-weekly", "name" => "Claude and GPT models", "weeks" => list![] }
                ],
            ),
            ("act", gem_act),
        ],
    );
    let fay = row(
        'f',
        "fay",
        "claude",
        "logged_in",
        patched(usage(win(100.0, now + 60.0), Value::Null), &[("source", Value::from("none"))]),
    );
    let gus = row('1', "gus", "claude", "logged_in", usage(win(100.0, now - 5.0), Value::Null));
    let hal = row('2', "hal", "claude", "logged_in", usage(win(92.0, now + 60.0), Value::Null));
    let ivy =
        row('3', "ivy", "claude", "logged_in", patched(usage(win(95.0, now + 60.0), Value::Null), &[("stale", Value::from(true))]));
    let bad = patched(row('9', "bad", "claude", "logged_in", Value::Null), &[("id", Value::from("XYZ"))]);
    // 那台电脑的折合金额那几样（cost_meta，账号太多时带 brief）、这个配对所在的 Team（team_of）
    let rcost = obj! {
        "since" => week_end - 432.0 * 3600.0, "weeks" => list![0, 0, 0, 312], "week_end" => week_end, "week_hours" => list![168, 168, 168, 168],
        "days" => list![0, 12, 300], "day_end" => day_end, "day_date" => "2026-11-01", "sum" => list![312, 312],
        "average" => list![Value::Null, 6], "average_n" => list![0, 2], "cache_hit" => list![0.5, 0.5], "hit_tokens" => list![list![10, 20], list![5, 10]]
    };
    let sdoc = obj! {
        "v" => 1, "machine" => "box\u{202e}", "more" => 3, "at" => now - 30.0,
        "accounts" => list![alice, bob, carol, dave, gem, bad, fay, gus, hal, ivy],
        // 3.8.0 起还有这台电脑在设备列表里的编号、它自己认不出账号的用量（cca 在 brief 时不带 orphan：这里只看手机认不认）
        "cost" => obj! {
            "prices_date" => "2026-11-01", "updated" => now - 240.0, "unattributed" => 312, "brief" => true, "me" => "fedcba9876543210",
            "orphan" => obj! {
                "since" => week_end - 432.0 * 3600.0, "weeks" => list![0, 0, 0, 312], "week_end" => week_end, "week_hours" => list![168, 168, 168, 168],
                "days" => list![0, 12, 300], "day_end" => day_end, "day_date" => "2026-11-01", "sum" => list![312, 312],
                "average" => list![Value::Null, 6], "average_n" => list![0, 2], "cache_hit" => list![0.5, 0.5], "name" => "studio-mac\u{202e}"
            },
            // 3.9.8 起：不在账号表里的账号（removed_doc：{tool, n: 几个账号, aid, cost}）。没有工具、没有按周按天的不要；aid 不像的当没有，
            // 没有 n 的算一个。3.9.11 起以前经 Team 同步过的另带别的设备的 others（{k, name, stale, cost}）：只有别的设备用过的没有 cost；
            // 编号不像的、没有按周按天的、编号重复的不要，没有 aid 的不认 others；cost、others 都没有的不要
            "removed" => list![
                obj! { "tool" => "claude", "n" => 1, "aid" => "c9".repeat(16), "cost" => rcost.clone() },
                obj! {
                    "tool" => "claude", "n" => 2, "aid" => "d8".repeat(16),
                    "others" => list![
                        obj! { "k" => "0123456789abcdef", "name" => "old-air\u{202e}", "stale" => true, "cost" => rcost.clone() },
                        obj! { "k" => "0123456789abcdef", "name" => "again", "cost" => rcost.clone() },
                        obj! { "k" => "BAD", "name" => "bad-key", "cost" => rcost.clone() },
                        obj! { "k" => "1123456789abcdef", "name" => "no-cost" },
                        obj! { "k" => "2123456789abcdef", "name" => "lab", "cost" => rcost.clone() }
                    ]
                },
                obj! { "tool" => "agy", "aid" => "e7".repeat(16), "others" => list![obj! { "k" => "BAD", "cost" => rcost.clone() }] },
                obj! { "tool" => "codex", "aid" => "XYZ", "cost" => rcost.clone(), "others" => list![obj! { "k" => "0123456789abcdef", "cost" => rcost.clone() }] },
                obj! { "n" => 2, "cost" => rcost.clone() },
                obj! { "tool" => "agy", "n" => 3 },
                "bad"
            ],
            // 3.8.12 起：这台电脑的会话用量（sessions_doc：[工具, 账号编号, 目录, 开始, 最后, 美分, 请求数, token, 记号, 补上的美分,
            // 没算钱的请求数, 模型]）。不是数组、没有工具、没有最后的时间的不要；账号编号不像的当作认不出，目录清理过，开始晚于最后的当作同一刻，
            // 负的金额是 0，token 不是四个数的不要，没有记号、认不出的记号是 0；模型（[名字, 美分, 请求数, 没算钱的, 按谁的价格]）只看前 3 项，
            // 不是数组、不到四样的不要，名字清理过。后面两样：内容简介（清理过，不是字符串的不要）、评审（评审过的会话是 [评了几次, 几次有问题,
            // 最后一次的结果]，一次都没评的不要；评审自己的对话是它评的那个会话的内容简介）、续接（[会话的编号, 用哪个账号]：账号不像的当作要先选
            // 一个，编号不像的、不是数组的当作不能续接）
            "sessions" => list![
                list![
                    "claude", "a".repeat(16), "~/work/app\u{202e}", now - 7200.0, now - 60.0, 1243, 186, list![41230, 98211, 8233190, 412003], 1,
                    41, 2,
                    list![list!["claude-sonnet-5-6\u{202e}", 900, 20, 0, "claude-sonnet-5-5"], "bad", list!["x", 1], list!["claude-haiku-4-5", 5, 1, 0]],
                    "改登录\u{202e}", list![9, 2, "f"], list!["5".repeat(16), "a".repeat(16)]
                ],
                list![
                    "codex", Value::Null, Value::Null, now - 90000.0, now - 86400.0, 185, 40, list![30000, 12000, 50000, 0], 0, 0, 0, list![],
                    Value::Null, "改登录\u{202e}"
                ],
                obj! { "tool" => "claude" },
                list!["", Value::Null, Value::Null, now, now, 1, 1, list![0, 0, 0, 0]],
                list!["claude", "a".repeat(16), "~/x", now - 5.0, Value::Null, 1, 1, list![0, 0, 0, 0]],
                list!["agy", "XYZ", "", now - 50.0, now - 100.0, -5, 2, list![1, 2], 2, 0, 0, list![], Value::Null, Value::Null, list!["6".repeat(16), "XYZ"]],
                list![
                    "claude", Value::Null, "~/y", now - 300.0, now - 200.0, 7, 1, list![0, 0, 0, 0], 9, -3, "x", "not-a-list", 7, list![0, 0, "o"],
                    list!["5555", "a".repeat(16)]
                ]
            ],
            // 按金额挑的那一份（sessions_by_usd，2026-12 起：同样的一项，金额多的在前、宿主排好的；「会话用量」的「按金额」）：坏的照样不要，
            // 编号是在这一份里第几个
            "sessions_by_usd" => list![
                list!["claude", "b".repeat(16), "~/old", now - 9.0 * 86400.0 - 600.0, now - 9.0 * 86400.0, 4200, 300, list![1, 2, 3, 4]],
                list![
                    "claude", "a".repeat(16), "~/work/app\u{202e}", now - 7200.0, now - 60.0, 1243, 186, list![41230, 98211, 8233190, 412003], 1,
                    41, 2, list![list!["claude-sonnet-5-6\u{202e}", 900, 20, 0, "claude-sonnet-5-5"]]
                ],
                "bad",
                list!["codex", Value::Null, Value::Null, now - 90000.0, now - 86400.0, 185, 40, list![30000, 12000, 50000, 0]]
            ]
        },
        // 电脑上 cca 的版本、「远程会话」的开关、这台手机能不能操作、页顶的提示（host_of；没有原因码的不要，共享设置的那几项清理过）
        "cca" => "3.8.0\u{202e}", "update" => "3.8.1\u{202e}", "android" => "3.7.9\u{202e}", "remote" => true, "allow" => "view", "cost_line" => true,
        // 触发 SafeGuard 的次数，整机的那几样（host_of 的 safeguard）：今天、这一周、这个月到什么时候
        "safeguard" => obj! {
            "on" => true, "warn" => false, "since" => now - 2592000.0, "ends" => list![now + 3600.0, now + 172800.0, Value::Null], "none" => 2
        },
        // 实际模型里无法识别账号的那一份（host_of 的 act）：不一致的不比一共的多，没写来源的算命令行，天数至少是 1
        "act" => obj! {
            "n" => 3, "d" => 9, "days" => 0,
            "rows" => list![
                list!["variant", "app", "Gemini Carbon (High)", "gemini-4-carbon-ultra-b", 1, now - 7200.0, now - 3600.0],
                list!["same", "", "", "gemini-4-neon", 1, now, now],
                list!["same", "ide", "", "gemini-4-neon", 1, now, now]
            ]
        },
        // 普通屏幕、局域网直连的开关（host_of 的 inline、lan）；并行评审启动时才打开（review_launch，旧版的没有）；有定时任务（schedule）；能让手机续接会话（resume_launch）、
        // 让这台手机续接（doc_for 的 resume）
        "inline" => true, "lan" => false, "review_launch" => 1, "schedule" => 1, "resume_launch" => 1, "resume" => true,
        // 自动审查的等效模型（host_of 的 cost_review）：不像模型名的、重复的不要，没写名字的用模型名，现在按的那个不在能选的里面时补上
        "cost_review" => obj! {
            "model" => "codex-auto-review", "as" => "gpt-6-astra", "default" => "gpt-6-luna",
            "choices" => list![
                obj! { "id" => "gpt-6.2-astra", "name" => "GPT-6.2 Astra" }, obj! { "id" => "gpt-6-luna" }, obj! { "id" => "GPT 6", "name" => "x" },
                obj! { "id" => "gpt-6.2-astra", "name" => "dup" }, "bad"
            ]
        },
        // 模型检测的阈值（host_of 的 fp_threshold，同 config.fingerprint_threshold）：不在 1～99 的、重复的、不是数的选项不要（四舍五入），
        // 不认得的工具、样子不对的照默认
        "fp_threshold" => obj! {
            "default" => 60, "min" => 1, "max" => 99, "choices" => list![95, 30, 60, 0, 100, 60, "x", 70.4],
            "tools" => obj! { "claude" => 70, "codex" => 0, "agy" => "x", "zz" => 50 }
        },
        // 会话限制（host_of 的 session_limits，同 config.session_limits）：Claude 的一组名字带 claude_；现在的、默认的不是整数的整项不要，
        // 超出范围的照范围收，不在范围里的、重复的、不是整数的选项不要，不认得的项不要
        "session_limits" => obj! {
            "claude_max" => obj! { "value" => 3, "default" => 5, "max" => 99, "choices" => list![0, 3, 5] },
            "claude_gap" => "x",
            "max" => obj! { "value" => 5, "default" => 10, "max" => 99, "choices" => list![10, 0, 5, 100, "x", 5] },
            "gap" => obj! { "value" => 3, "default" => 3, "max" => 60, "choices" => list![0, 3] },
            "acct" => obj! { "value" => 200, "default" => 3, "max" => 99, "choices" => list![3], "window" => 60 },
            "burst" => obj! { "default" => 4 },
            "global" => "x",
            "later" => obj! { "value" => 1, "default" => 1 }
        },
        // 并行评审请哪个账号（status.rs 的 reviewer_of，取自 config.reviewer）：看得到的账号给编号（关着、看不到、不在了的在 KitTests 里直接写）、
        // 用的模型、思考强度、快速模式和能换成哪些（发不了的名字、重复的、不是字符串的不要）
        "reviewer" => obj! {
            "on" => true, "tool" => "codex", "id" => "0011223344556677", "model" => "gpt-6.3-astra", "effort" => "high", "fast" => true,
            "default" => obj! { "model" => "gpt-6.3-astra", "effort" => "xhigh", "fast" => true },
            "choices" => obj! {
                "models" => list!["gpt-6.3-astra", "gpt-6.2-sol", "--bad", "a b", "gpt-6.2-sol", 7], "efforts" => list!["low", "high", "xhigh", "HIGH"],
                "fast" => true
            }
        },
        // 评过的会话（status.rs 的 reviews_doc：[Claude 账号编号, 名字, 内容简介, 目录, 最后评审的时间, [[工具, 账号编号, 名字, 模型, 思考强度, 快速
        // 模式, 评了几次, 几次有问题, [[时间, 结果, 确凿几条, 待核实几条]…]]…]]）：不是数组、没有时间、一个评审都没有的不要；评审没有工具的、
        // 一次评审的结果认不出的不要，账号编号不像的当作没有，有问题的次数不比评的次数多。后面两样：工具（Claude Code 的会话是 null）、续接（同会话用量的）
        "reviews" => list![
            list![
                "a".repeat(16), Value::Null, "改登录\u{202e}", "~/work/app\u{202e}", now - 60.0,
                list![
                    list![
                        "codex", "b".repeat(16), Value::Null, "gpt-6.3-astra", "xhigh", 1, 9, 2,
                        list![list![now - 900.0, "o", 0, 0], "bad", list![now - 500.0, "?", 1, 0], list![now - 60.0, "f", 2, 1]]
                    ],
                    list!["agy", Value::Null, "旧账号\u{202e}", Value::Null, Value::Null, 0, 1, 5, list![list![now - 3000.0, "x", 0, 0]]],
                    list!["", Value::Null, Value::Null, Value::Null, Value::Null, 0, 1, 0, list![]],
                    "bad"
                ],
                Value::Null, list!["7".repeat(16)]
            ],
            list![Value::Null, "以前的", Value::Null, Value::Null, now - 7000.0, list![list!["codex", "XYZ", Value::Null, "m", "high", 0, 1, 0, list![]]]],
            list![Value::Null, Value::Null, "没有评审的", Value::Null, now - 8000.0, list![]],
            list![Value::Null, Value::Null, "没有时间的", Value::Null, Value::Null, list![list!["agy", Value::Null, Value::Null, "m", "high", 0, 1, 0, list![]]]],
            "bad"
        ],
        // 代理中转（status.rs 的 relay_of）：认不出是哪一边的、重复的一边不要；代号不像样的、重复的中转不要，没写名字的用代号，名字清理过，
        // 不走 Cloudflare 的没有优选 IP；用的那个不在里面时当网络直连；经别的 Team 的中转连的节点另列（一共几个不比名字少，经谁的不是字的当没说）
        "relay" => list![
            obj! {
                "w" => "router", "use" => "9e6c92",
                "relays" => list![
                    obj! { "id" => "2890d7", "name" => "HK-A\u{202e}", "ips" => 3, "at" => now, "test" => true },
                    obj! { "id" => "9e6c92", "name" => "SG-CF", "cf" => true, "ips" => 5, "at" => now - 3600.0, "test" => true },
                    obj! { "id" => "9e6c92", "name" => "dup" }, obj! { "id" => "9E6C92", "name" => "x" }, "bad"
                ],
                "nodes" => list!["US-A", "", "US-B"], "count" => 5, "wait" => true,
                "away" => list!["US-C", "", "US-D\u{202e}"], "away_count" => 4, "away_by" => "备用组\u{202e}"
            },
            obj! { "w" => "away", "relays" => list![obj! { "id" => "2890d7", "name" => "HK-A" }] },
            obj! { "w" => "router", "use" => "direct", "relays" => list![obj! { "id" => "2890d7", "name" => "HK-A" }] },
            obj! {
                "w" => "local", "use" => "000000", "relays" => list![obj! { "id" => "2890d7" }], "nodes" => "x", "count" => -1,
                "away" => list!["US-E"], "away_count" => "x", "away_by" => 7
            }
        ],
        "problems" => list![
            obj! { "code" => "table_invalid", "tool" => "claude" },
            obj! { "code" => "settings_problems", "tool" => "codex", "items" => list!["settings.json:OPENAI_BASE_URL", "", "x".repeat(80)] },
            obj! { "tool" => "agy" },
            // 后台查用量要同意（usage-poll）、内置代理停了（live_of）、私有版收不到更新（GitHub 不认存着的令牌）
            obj! { "code" => "usage_consent", "tool" => "codex" },
            obj! { "code" => "core_down" },
            obj! { "code" => "update_token" }
        ],
        "team" => obj! {
            "name" => "示例 Team\u{202e}", "role" => "member", "coadmin" => true, "state" => "error", "error" => "连不上服务器", "seq" => 12,
            "accounts" => 3, "device" => "studio-mac", "host" => "team.example.com:18445", "joined" => now - 86400.0,
            "update" => "服务器不认 status_put",
            // 服务器的入口、那台电脑现在经哪个走（team_of 的 entries、via）
            "via" => "192.0.2.20:443", "entries" => list!["entry.example.com:18445", "192.0.2.20:443"]
        }
    };
    // 放不下时：不带折合金额、每周用量（"cost": false、"weeks": false），旧版的宿主不给 Team
    let lean = patched(sdoc.clone(), &[("cost", Value::from(false)), ("weeks", Value::from(false)), ("team", Value::Null)]);
    // 再长一点时最先去掉的：按金额挑的会话（"sessions_by_usd": false），再是会话用量（"sessions": false，这时不写 sessions_by_usd）
    let nousd = patched(sdoc.clone(), &[("cost", patched(sdoc["cost"].clone(), &[("sessions_by_usd", Value::from(false))]))]);
    let nosess = patched(
        sdoc.clone(),
        &[("cost", patched(sdoc["cost"].clone(), &[("sessions", Value::from(false)), ("sessions_by_usd", Value::Null)]))],
    );
    let id = |c: char| c.to_string().repeat(16);
    v.insert(
        "status",
        obj! {
            "p" => hx(&p), "pid" => &pid, "now" => now, "key" => hx(&crypto::hmac_sha256(&p, b"cca-remote/v1/status")),
            "other_pid" => crypto::token_hex(16),
            "blob" => spec::status_seal(&p, &pid, &sdoc),
            "forged" => spec::status_seal(&crypto::random(32), &pid, &sdoc),
            "dir" => spec::dir_seal(&p, &pid, &nsid, &sdoc),
            "note" => spec::note_seal(&p, &pid, &sdoc),
            "v2" => spec::status_seal(&p, &pid, &patched(sdoc.clone(), &[("v", Value::from(2))])),
            "lean" => spec::status_seal(&p, &pid, &lean),
            "nosess" => spec::status_seal(&p, &pid, &nosess),
            "nousd" => spec::status_seal(&p, &pid, &nousd),
            // 以前的 cca 放的没压过的 JSON（照样认）；解出来超过 4 MiB 的（不要）
            "plain" => spec::seal(spec::STATUS, &spec::status_keys(&p), &[&pid], &{
                let mut b = sdoc.compact().into_bytes();
                b.resize(b.len().div_ceil(256) * 256, b' ');
                b
            }),
            "bomb" => spec::seal(spec::STATUS, &spec::status_keys(&p), &[&pid], &miniz_oxide::deflate::compress_to_vec_zlib(&vec![b' '; 5 << 20], 9)),
            // 新加的那几样清理过的样子（KitTests 里核对；放不下时那台电脑那几样照样带着）
            "want_more" => obj! {
                "region" => "某地", "why" => "节点的服务器没有回应", "team" => "示例 Team", "outdated" => "Max", "model" => "model-x", "cca" => "3.8.0", "update" => "3.8.1",
                // Android 才认的（iPhone 的 App 不经这里更新：KitTests 不看它）
                "android" => "3.7.9",
                "items" => list!["settings.json:OPENAI_BASE_URL", "x".repeat(64)]
            },
            "want" => obj! {
                "machine" => "box", "more" => 3, "at" => now - 30.0,
                "cost" => obj! { "week_end" => week_end, "day_end" => day_end, "cli_since" => now - 7200.5 },
                "names" => list!["alice", "bob", "carol", "dave", "gem", "fay", "gus", "hal", "ivy"],
                "exhausted" => obj! {
                    id('a') => list![list!["five_hour", now + 3600.0]], id('d') => list![list!["five_hour", now + 600.0]],
                    id('e') => list![list!["seven_day", now + 4000.0]]
                },
                "near" => list!["hal"], "groups" => list!["Gemini 模型", "Claude、GPT 模型"],
                "group_weeks" => list!["Gemini 模型", "Claude、GPT 模型"],
                "first" => obj! { "aid" => "ab".repeat(16), "color" => "#7C3AED", "badge" => "AL", "plan" => "Max", "tier" => "premium", "five_resets" => now + 3600.0 }
            }
        },
    );
    // 额度的通知（辅助程序 status.rs 的 usage_note 封的那种：kind 是 usage）：字在手机上照窗口、重置时间写，时间是手机的时区（这里用 UTC）
    let (atag, uaid) = (crypto::token_hex(8), crypto::token_hex(16));
    let unote = |patch: &[(&str, Value)]| {
        let doc = obj! {
            "v" => 1, "id" => crypto::token_hex(8), "kind" => "usage", "event" => "used_up", "at" => now, "account" => &atag,
            "tool" => "claude", "name" => "alice", "machine" => "box", "window" => "five_hour", "resets_epoch" => now + 3600.0,
            "title" => "额度用完了", "subtitle" => "alice · Claude", "body" => "宿主写的", "aid" => &uaid
        };
        patched(doc, patch)
    };
    let who = "来自「Mac mini」 · alice · Claude";
    v.insert(
        "usage",
        obj! {
            "p" => hx(&p), "pid" => &pid, "now" => now, "account" => &atag, "aid" => &uaid, "resets" => now + 3600.0,
            "used" => spec::note_seal(&p, &pid, &unote(&[])),
            "used_tomorrow" => spec::note_seal(&p, &pid, &unote(&[("window", Value::from("seven_day")), ("resets_epoch", Value::from(now + 4.0 * 3600.0))])),
            "back" => spec::note_seal(&p, &pid, &unote(&[("event", Value::from("back")), ("at", Value::from(now + 3600.0))])),
            "bad_window" => spec::note_seal(&p, &pid, &unote(&[("window", Value::from("fortnight"))])),
            "other_kind" => spec::note_seal(&p, &pid, &unote(&[("kind", Value::from("weather"))])),
            "bad_account" => spec::note_seal(&p, &pid, &unote(&[("account", Value::from("ABC"))])),
            "no_event" => spec::note_seal(&p, &pid, &unote(&[("event", Value::Null)])),
            "want" => obj! {
                "used" => list!["额度用完了", who, "5 小时的额度用完了，22:20 恢复"],
                "used_tomorrow" => list!["额度用完了", who, "本周的额度用完了，明天 01:20 恢复"],
                "back" => list!["额度恢复了", who, "5 小时的额度恢复了，可以接着用了"]
            }
        },
    );
    // 触发 SafeGuard 的通知（status.rs 的 slow_note 封的那种：没有 kind，会话编号是假的，另带 safeguard）：字在手机上照它写；说不清是哪个账号、停到
    // 什么时候的和没更新的 App 一样，照宿主写的字
    let gnote = |patch: &[(&str, Value)]| {
        let about = obj! {
            "account" => &atag, "tool" => "claude", "name" => "alice", "today" => 2, "until_epoch" => now + 1500.0, "aid" => &uaid
        };
        let doc = obj! {
            "v" => 1, "id" => crypto::token_hex(8), "sid" => "0".repeat(32), "at" => now, "machine" => "box", "safeguard" => patched(about, patch),
            "title" => "宿主写的标题", "subtitle" => "alice · Claude", "body" => "宿主写的"
        };
        spec::note_seal(&p, &pid, &doc)
    };
    let (late, titled) = (Value::from(now - 1.0), "触发了 SafeGuard");
    v.insert(
        "safeguard",
        obj! {
            "p" => hx(&p), "pid" => &pid, "now" => now, "account" => &atag, "aid" => &uaid, "until" => now + 1500.0,
            "note" => gnote(&[]),
            // 零点以前触发的：不说今天第几次
            "tomorrow" => gnote(&[("today", Value::from(0)), ("until_epoch", Value::from(now + 4.0 * 3600.0))]),
            // 送到时建议停的时候已经过了
            "late" => gnote(&[("until_epoch", late.clone())]),
            "bare" => gnote(&[("today", Value::Null), ("until_epoch", late), ("name", Value::Null), ("aid", Value::from("x"))]),
            "bad_account" => gnote(&[("account", Value::from("ABC"))]),
            "no_until" => gnote(&[("until_epoch", Value::Null)]),
            "want" => obj! {
                "note" => list![titled, who, "今天第 2 次，建议停到 21:45 再用"],
                "tomorrow" => list![titled, who, "建议停到 明天 01:20 再用"],
                "late" => list![titled, who, "今天第 2 次"],
                "bare" => list![titled, "来自「Mac mini」 · Claude", "别把同样的内容再发一遍"]
            }
        },
    );
    // 握手和记录：这边是宿主
    let csid = crypto::token_hex(16);
    let mut viewer = Channel::new("viewer", &p, &pid, &csid, &fpa, &fpb);
    let mut host = Channel::new("host", &p, &pid, &csid, &fpa, &fpb);
    let nv = crypto::random(32);
    let hello = viewer.hello_with(&nv);
    let reply = host.reply(&hello).expect("宿主认 hello");
    let confirm = viewer.confirm(&reply).expect("接入方认宿主的证明");
    assert!(host.accept(&confirm));
    let lens = [0usize, 1, 30, 31, 1000, 16384];
    let records: Vec<Value> = lens.iter().map(|n| Value::from(hx(&host.seal(&pattern(*n))))).collect();
    let tail = hx(&host.seal(b"\x09"));
    v.insert(
        "chan",
        obj! {
            "p" => hx(&p), "pid" => &pid, "sid" => &csid, "fph" => &fpa, "fpv" => &fpb, "nv" => hx(&nv), "hello" => hx(&hello),
            "reply" => hx(&reply), "confirm" => hx(&confirm), "records" => Value::List(records),
            "lens" => Value::List(lens.iter().map(|n| Value::from(*n)).collect()), "tail" => tail
        },
    );
    // 开场白
    let (tid, tkey, cn) = (crypto::token_hex(16), crypto::random(32), crypto::token_hex(8));
    let (line, ok) = spec::relay_line_with("view", &tid, &tkey, &cn);
    let utf = |b: Vec<u8>| String::from_utf8(b).expect("开场白是 ASCII");
    v.insert("relay", obj! { "tid" => &tid, "tkey" => hx(&tkey), "cn" => &cn, "line" => utf(line), "expect" => utf(ok) });
    // 证书：EC（cca 的服务器都是这种）、RSA、Ed25519
    pki::make_cert(&d);
    let mut spki = vec![
        obj! { "what" => "EC P-256", "der" => hx(&der_of(&d.join("cert.pem"))), "pin" => pki::openssl_pin(d.join("cert.pem")) },
    ];
    for (what, newkey) in [("RSA", "rsa:2048"), ("Ed25519", "ed25519")] {
        let c = d.join(format!("{what}.pem"));
        let mut cmd = Cmd::new("openssl");
        cmd.args(["req", "-x509", "-newkey", newkey, "-nodes", "-keyout"]).arg(d.join("k.pem"));
        cmd.args(["-subj", "/CN=x", "-days", "2", "-out"]).arg(&c).pass_env(&["PATH"]).stdout(Stdio::Null).stderr(Stdio::Null);
        cmd.output().unwrap_or_else(|e| panic!("{e}")).check();
        spki.push(obj! { "what" => what, "der" => hx(&der_of(&c)), "pin" => pki::openssl_pin(&c) });
    }
    v.insert("spki", Value::List(spki));
    // 二维码里的链接（cli/src/cmd/remote/pair.rs 的 app_link 出的那种）
    let pin = pki::openssl_pin(d.join("cert.pem"));
    let ctext = spec::code_text(code);
    let bare = ctext.replace('-', "");
    let url = "https://192.0.2.10:18443";
    let base = format!("cca-remote://pair?v=1&u={}&p={}&c={bare}&n={}", enc(url), enc(&pin), enc("我的 Mac"));
    let link = |link: String, pins: Value, team: Value, entries: Value| {
        let share = link.trim().starts_with("cca-remote://share?");
        obj! {
            "link" => link, "url" => url, "pins" => pins, "code" => &ctext, "name" => "我的 Mac", "team" => team, "entries" => entries,
            "share" => share
        }
    };
    // 共享一个会话的（cca remote share --link 出的）：只有开头不一样
    let share = format!("{}&t={}", base.replacen("cca-remote://pair", "cca-remote://share", 1), enc("Team A"));
    // 入口（&a=主机:端口,…：pair.rs 的 link_of）：写法不对的、重复的、和服务器自己的地址一样的不要，最多 8 个；没有指纹的服务器没有入口
    let pinless = base.replace(&format!("&p={}", enc(&pin)), "");
    let entry = "https://entry.example.com:18445";
    let messy =
        "192.0.2.10:18443,bad host:1,entry.example.com:0,entry.example.com,,entry.example.com:18445,entry.example.com:018445";
    let ten: Vec<String> = (1..=10).map(|i| format!("192.0.2.{i}:18445")).collect();
    let first8: Vec<Value> = ten[..8].iter().map(|e| Value::from(format!("https://{e}"))).collect();
    v.insert(
        "links",
        list![
            link(base.clone(), list![&pin], Value::Null, list![]),
            link(format!("{base}&t={}", enc("Team A")), list![&pin], Value::from("Team A"), list![]),
            link(format!(" {base}&p={}\n", enc(&pin)), list![&pin, &pin], Value::Null, list![]),
            link(pinless.clone(), list![], Value::Null, list![]),
            link(
                format!("{base}&a={}", enc("entry.example.com:18445,[2001:db8::1]:443")),
                list![&pin],
                Value::Null,
                list![entry, "https://[2001:db8::1]:443"]
            ),
            link(format!("{base}&a={}", enc(&format!("{messy},entry.example.com:18445"))), list![&pin], Value::Null, list![entry]),
            link(format!("{pinless}&a={}", enc("entry.example.com:18445")), list![], Value::Null, list![]),
            link(format!("{base}&a={}", enc(&ten.join(","))), list![&pin], Value::Null, Value::List(first8)),
            link(share.clone(), list![&pin], Value::from("Team A"), list![])
        ],
    );
    let many_pins: String = (0..4).map(|_| format!("&p={}", enc(&pin))).collect();
    v.insert(
        "bad_links",
        list![
            base.replace("v=1", "v=2"),
            base.replace("cca-remote://pair", "cca-remote://join"),
            share.replace("cca-remote://share", "cca-remote://share/x"),
            share.replace("v=1", "v=2"),
            base.replace("cca-remote", "https"),
            base.replace(&enc("https://"), &enc("http://")),
            base.replace(&bare, &"U".repeat(16)),
            format!("{base}&c={ctext}"),
            base.replace(&enc(&pin), &enc("sha256//abc=")),
            format!("{base}{many_pins}"),
            base.replace(&enc(url), &enc("https://u@192.0.2.10/")),
            format!("{base}&a={}&a={}", enc("entry.example.com:1"), enc("entry.example.com:2")),
            "https://example.com/",
            ""
        ],
    );
    // 启动器的说明（远程启动，docs/dev/launch.md：辅助程序 template.rs 的 launch_doc、crypto.rs 的 launch_seal 封的那种）：解开、清理，样子不对的
    // 模板（编号、摘要不是小写十六进制，不认识的工具，重复的编号）丢掉，能挑的账号（3.7.10 起的 accounts）也一样；旧版的 cca 的说明没有
    // accounts。会话的说明的密钥解不开它，它的密钥也解不开会话的说明。LAUNCH 由这一份拼（下面核对），LAUNCHED 照样读
    let (lp, lpid, lsid) = (crypto::random(32), crypto::token_hex(16), crypto::token_hex(16));
    let tpl = |i: &str, h: &str, n: &str, k: &str| {
        obj! { "i" => i, "h" => h, "n" => n, "k" => k, "a" => "a", "d" => "~", "x" => "", "l" => false }
    };
    let ldoc = obj! {
        "v" => 1, "machine" => "box\u{202e}\u{1b}", "more" => 3,
        "t" => list![
            obj! {
                "i" => "0123abcd", "h" => "0123456789abcdef", "n" => "工作\u{1b}[31m", "k" => "claude", "a" => "alice",
                "aid" => "ab".repeat(16), "d" => "~/work", "x" => "--model opus", "l" => true,
                // 起的时候选项目（p）：只认 true
                "p" => 1,
                // 带着「协作」的模板（sw）：不认识的工具、没名字的、不是对象的那一项不要，名字清理过、最多 64 个字
                "sw" => obj! { "m" => 3, "a" => list![
                    obj! { "k" => "codex", "n" => "bob\u{202e}" }, obj! { "k" => "vim", "n" => "x" }, obj! { "k" => "agy", "n" => "" }, 7,
                    obj! { "k" => "agy", "n" => "名".repeat(70) }
                ] }
            },
            obj! {
                "i" => "89abcdef", "h" => "fedcba9876543210", "n" => "x".repeat(60), "k" => "codex", "a" => "bob", "aid" => "XYZ",
                "d" => format!("~/{}", "y".repeat(250)), "x" => "z".repeat(400), "l" => false,
                // 另外设的模型、思考强度、快速模式（3.9.5 起）：照样清理、限长度
                "mo" => format!("gpt\u{202e}-{}", "m".repeat(80)), "ef" => "xhigh\u{1b}", "fa" => true, "p" => true,
                // 上限不在 1～8 的 sw 当普通的模板
                "sw" => obj! { "m" => 9, "a" => list![obj! { "k" => "codex", "n" => "bob" }] }
            },
            tpl("XYZ12345", "0123456789abcdef", "编号不对", "claude"),
            tpl("00000000", "0123", "摘要不对", "claude"),
            tpl("11111111", "1111111111111111", "别的工具", "vim"),
            tpl("0123abcd", "1111111111111111", "重复的编号", "claude")
        ],
        "accounts" => list![
            obj! { "i" => "0011223344556677", "k" => "claude", "n" => "主力\u{1b}[31m", "aid" => "cd".repeat(16) },
            obj! { "i" => "8899aabbccddeeff", "k" => "codex", "n" => "x".repeat(80), "aid" => "XYZ" },
            obj! { "i" => "0011223344556677", "k" => "claude", "n" => "重复的编号" },
            obj! { "i" => "00112233", "k" => "claude", "n" => "编号不对" },
            obj! { "i" => "FFFFFFFFFFFFFFFF", "k" => "claude", "n" => "大写的编号" },
            obj! { "i" => "1111222233334444", "k" => "vim", "n" => "别的工具" },
            obj! { "k" => "claude", "n" => "没有编号" }
        ],
        // 起会话时能打开并行评审的工具，各由哪种工具评审（4.1.28 起）：不认识的工具、自己评自己的不要
        "rv" => obj! { "claude" => "codex", "codex" => "vim", "agy" => "agy", "vim" => "claude" }
    };
    let launched = |payload: &str, want: Value| obj! { "payload_hex" => hx(payload.as_bytes()), "want" => want };
    let new_sid = crypto::token_hex(16);
    let ok_reply = |sid: &str, v: i64| format!("{{\"v\":{v},\"ok\":true,\"sid\":\"{sid}\"}}");
    v.insert(
        "launch",
        obj! {
            "p" => hx(&lp), "pid" => &lpid, "sid" => &lsid, "other_sid" => crypto::token_hex(16),
            "blob" => spec::launch_seal(&lp, &lpid, &lsid, &ldoc),
            "forged" => spec::launch_seal(&crypto::random(32), &lpid, &lsid, &ldoc),
            "dir" => spec::dir_seal(&lp, &lpid, &lsid, &obj! { "v" => 1, "machine" => "m", "tool" => "claude", "name" => "n", "cwd" => "~", "since" => 1 }),
            "old_blob" => spec::launch_seal(&lp, &lpid, &lsid, &obj! { "v" => 1, "machine" => "m", "more" => 0, "t" => list![tpl("0a0b0c0d", "0123456789abcdef", "旧的", "claude")] }),
            // 远程管理（3.8.0 起）：只让远程管理的那一份（launch 是 false、没有模板）、两样都让的那一份（多一个 m）；只让续接会话的（rs）
            "manage_blob" => spec::launch_seal(&lp, &lpid, &lsid, &obj! { "v" => 1, "machine" => "m", "more" => 0, "t" => list![], "accounts" => list![], "launch" => false, "m" => true }),
            "both_blob" => spec::launch_seal(&lp, &lpid, &lsid, &obj! { "v" => 1, "machine" => "m", "more" => 0, "t" => list![tpl("0a0b0c0d", "0123456789abcdef", "旧的", "claude")], "accounts" => list![], "m" => true }),
            "resume_blob" => spec::launch_seal(&lp, &lpid, &lsid, &obj! { "v" => 1, "machine" => "m", "more" => 0, "t" => list![], "accounts" => list![], "launch" => false, "rs" => true }),
            "want" => obj! {
                "machine" => "box", "more" => 3,
                "t" => list![
                    obj! {
                        "i" => "0123abcd", "h" => "0123456789abcdef", "n" => "工作[31m", "k" => "claude", "a" => "alice",
                        "aid" => "ab".repeat(16), "d" => "~/work", "x" => "--model opus", "l" => true, "p" => false,
                        "sw" => obj! { "m" => 3, "a" => list![obj! { "k" => "codex", "n" => "bob" }, obj! { "k" => "agy", "n" => "名".repeat(64) }] }
                    },
                    obj! {
                        "i" => "89abcdef", "h" => "fedcba9876543210", "n" => "x".repeat(40), "k" => "codex", "a" => "bob", "aid" => "",
                        "d" => format!("~/{}", "y".repeat(198)), "x" => "z".repeat(300), "l" => false,
                        "mo" => format!("gpt-{}", "m".repeat(60)), "ef" => "xhigh", "fa" => true, "p" => true
                    }
                ],
                "accounts" => list![
                    obj! { "i" => "0011223344556677", "k" => "claude", "n" => "主力[31m", "aid" => "cd".repeat(16) },
                    obj! { "i" => "8899aabbccddeeff", "k" => "codex", "n" => "x".repeat(64), "aid" => "" }
                ],
                "rv" => obj! { "claude" => "codex" }
            },
            "ask" => obj! { "t" => "0123abcd", "h" => "0123456789abcdef", "c" => 100, "r" => 30, "l" => "你好", "a" => "0011223344556677", "d" => "~/网站", "s" => "8899aabbccddeeff" },
            "bad_lines" => list!["", "   ", "a\u{1b}b", "a\nb", "字".repeat(501)],
            "bad_dirs" => list!["", "~/a\u{1b}b", "~/a\u{202e}b", format!("~/{}", "x".repeat(1023))],
            "launched" => list![
                launched(&ok_reply(&new_sid, 1), obj! { "ok" => true, "sid" => &new_sid }),
                launched(
                    "{\"v\":1,\"ok\":false,\"code\":\"changed\",\"text\":\"模板\\n改过了\"}",
                    obj! { "ok" => false, "code" => "changed", "text" => "模板改过了" }
                ),
                launched(&ok_reply(&new_sid, 2), Value::Null),
                launched(&ok_reply("xyz", 1), Value::Null),
                launched(&ok_reply(&new_sid.to_uppercase(), 1), Value::Null),
                launched("{\"v\":1,\"ok\":false,\"code\":\"Bad Code\",\"text\":\"x\"}", Value::Null),
                launched("nope", Value::Null)
            ],
            // 问能选哪些项目的回话（没写文件夹的模板）：不是路径的、带不回去的不要，recent 只数留下的；起来了的回话不是它
            "projects" => list![
                launched(
                    "{\"v\":1,\"ok\":true,\"roots\":[\"~/Projects\",\"~\",7],\"dirs\":[\"~/Projects/网站\",\"srv\",\"~\",\"~/a\u{202e}b\",\"/data/x\"],\"recent\":2,\"more\":3,\"part\":true}",
                    obj! {
                        "ok" => true, "roots" => list!["~/Projects", "~"], "dirs" => list!["~/Projects/网站", "~", "/data/x"],
                        "recent" => 1, "more" => 3, "part" => true
                    }
                ),
                launched(
                    "{\"v\":1,\"ok\":true,\"roots\":[],\"dirs\":[]}",
                    obj! { "ok" => true, "roots" => list![], "dirs" => list![], "recent" => 0, "more" => 0, "part" => false }
                ),
                launched(
                    "{\"v\":1,\"ok\":false,\"code\":\"no_roots\",\"text\":\"没有\\n授权目录\"}",
                    obj! { "ok" => false, "code" => "no_roots", "text" => "没有授权目录" }
                ),
                launched("{\"v\":2,\"ok\":true,\"roots\":[],\"dirs\":[]}", Value::Null),
                launched("{\"v\":1,\"ok\":true,\"roots\":[\"~\"]}", Value::Null),
                launched("{\"v\":1,\"ok\":false,\"code\":\"No Roots\"}", Value::Null),
                launched(&ok_reply(&new_sid, 1), Value::Null)
            ]
        },
    );
    let data = b"{\"op\":\"relay_list\",\"pids\":[]}";
    v.insert("sign", obj! { "raw" => crypto::token_hex(32), "data" => hx(data) });
    fsx::write(d.join("in.json"), json::dumps(&Value::Obj(v), &Style::default()));

    let mut cmd = Cmd::new(&phone.kit_tests[0]);
    cmd.args(&phone.kit_tests[1..]).arg(d.join("in.json")).arg(d.join("out.json")).pass_env(phone.env).timeout(secs(120));
    let r = cmd.output().unwrap_or_else(|e| panic!("{e}"));
    let said = format!("{}{}", r.out(), r.err());
    assert!(r.status.success(), "{said}");
    let passed =
        regex::Regex::new(r"通过 (\d+)，失败 0").expect("写死的正则").captures(&r.out()).and_then(|c| c[1].parse::<u32>().ok());
    assert_eq!(passed, Some(KIT_CHECKS), "对照的项数不对（两份一项对一项；两边都加了对照项再改 KIT_CHECKS）：{said}");
    let out = fsx::read_json(d.join("out.json"));
    // 这一份封的配对消息：kit::spec 解得开、内容对
    let theirs = spec::pair_open(&keys, &rid, "b", &out["msg_b"]).expect("那一份封的配对消息认证得过");
    assert_eq!(relay::cols(&theirs, &["v", "fp", "n", "name"]), list![1, &fpb, hx(&nb), phone.name]);
    let c = crypto::b64_decode(out["msg_b"]["c"].str()).unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(c.len() % 256, 0, "补齐到 256 的整数倍");
    assert!(theirs.get("x").is_none(), "普通的配对没有一次性的公钥：{theirs}");
    // 打开共享的链接的那一份：多一把一次性的公钥；kit::spec 拿自己的私钥算，两边是同一把密钥、同一个编号
    let link = &out["link"];
    let theirs = spec::pair_open(&keys, &rid, "b", &link["msg"]).expect("那一份封的认证得过");
    assert_eq!(relay::cols(&theirs, &["v", "fp", "n", "name"]), list![1, &fpb, hx(&nb), phone.name]);
    let xb = crypto::unhex(theirs["x"].str()).expect("十六进制");
    let (lp, lpid) = spec::link_secret(&p, &once.agree(&xb), &xa, &xb);
    assert_eq!((link["p"].str(), link["pid"].str()), (hx(&lp).as_str(), lpid.as_str()));
    // 这一份发的记录：宿主收得到
    let mut buf: Vec<u8> = out["records"].list().iter().flat_map(|x| crypto::unhex(x.str()).expect("十六进制")).collect();
    let got: Vec<Vec<u8>> = lens.iter().map(|_| host.open(&mut buf).expect("记录认证得过").expect("够一条")).collect();
    assert_eq!(got, lens.iter().map(|n| pattern(*n)).collect::<Vec<_>>());
    assert!(buf.is_empty(), "多出来 {} 个字节", buf.len());
    // 这一份拼的 LAUNCH：类型、长度、内容（JSON；开场白、账号只在有的时候带）
    let launch_frame = |key: &str| {
        let raw = crypto::unhex(out[key].str()).unwrap_or_else(|e| panic!("{key} 不是十六进制：{e}"));
        assert_eq!(raw.first(), Some(&relay::LAUNCH), "{key}");
        let n = u32::from_be_bytes([raw[1], raw[2], raw[3], raw[4]]) as usize;
        assert_eq!(raw.len(), 5 + n, "{key}");
        relay::parsed(std::str::from_utf8(&raw[5..]).expect("LAUNCH 是 UTF-8"))
    };
    let got = launch_frame("launch_frame");
    assert_eq!(
        (got.obj().len(), relay::cols(&got, &["v", "t", "h", "c", "r", "l", "a"])),
        (7, list![1, "0123abcd", "0123456789abcdef", 100, 30, "你好", "0011223344556677"])
    );
    let got = launch_frame("launch_frame_plain");
    assert_eq!(
        (got.obj().len(), relay::cols(&got, &["v", "t", "h", "c", "r"])),
        (5, list![1, "0123abcd", "0123456789abcdef", 100, 30])
    );
    // 打开并行评审的多一个 rv
    let got = launch_frame("launch_frame_review");
    assert_eq!((got.obj().len(), relay::cols(&got, &["a", "rv"])), (7, list!["0011223344556677", true]));
    // 选了项目的多一个 d；问能选哪些的那一帧只有 dirs
    let got = launch_frame("launch_frame_dir");
    assert_eq!((got.obj().len(), relay::cols(&got, &["a", "d", "rv"])), (8, list!["0011223344556677", "~/网站", true]));
    assert_eq!(launch_frame("projects_frame"), obj! { "v" => 1, "dirs" => true });
    // 续接以前的会话：说的是会话的编号（没有模板、开场白）；不说用哪个账号的是用它原来的
    let got = launch_frame("resume_frame");
    assert_eq!(
        (got.obj().len(), relay::cols(&got, &["v", "s", "c", "r", "a", "rv"])),
        (6, list![1, "8899aabbccddeeff", 100, 30, "0011223344556677", true])
    );
    let got = launch_frame("resume_frame_plain");
    assert_eq!((got.obj().len(), relay::cols(&got, &["v", "s", "c", "r"])), (4, list![1, "8899aabbccddeeff", 100, 30]));
    // 签名：ssh-keygen 认
    let s = &out["sign"];
    assert!(s["pub"].str().starts_with("ssh-ed25519 "), "{s}");
    fsx::write(d.join("pub"), format!("{}\n", s["pub"].str()));
    assert_eq!(s["fp"].str(), spec::fp_of(d.join("pub")));
    assert!(spec::ssh_verify(s["pub"].str(), "cca-presence", data, s["sig"].str().as_bytes()), "ssh-keygen 不认那一份的签名：{s}");
}

// ---- 手机那一头：ccaguest（iPhone 的 ios/tools/ccaguest、Android 的 android/guest） ----

/// 手机那一头：ccaguest，配对表、密钥都在自己的目录里（Android 才有的用例也用它：tests/android_kit.rs）
pub struct Guest {
    exe: PathBuf,
    env: &'static [&'static str],
    dir: PathBuf,
    name: String,
    listed: Pace,
}

/// ccaguest 跑完的结果
pub struct Done {
    pub code: i32,
    pub out: String,
    pub err: String,
}

impl Guest {
    pub fn new(fx: &Base, phone: &Phone, name: &str) -> Guest {
        let dir = fx.d.join(format!("guest-{}", crypto::token_hex(3)));
        std::fs::create_dir(&dir).unwrap_or_else(|e| panic!("{e}"));
        Guest { exe: phone.guest.clone(), env: phone.env, dir, name: name.to_string(), listed: Pace::default() }
    }

    fn cmd(&self, args: &[&str]) -> Cmd {
        let mut cmd = Cmd::new(&self.exe);
        cmd.arg("--store").arg(&self.dir).args(["--name", self.name.as_str()]).args(args).pass_env(self.env);
        cmd
    }

    /// 跑一条命令（标准输入是 input），等它跑完（最多 90 秒）
    fn run_with(&self, args: &[&str], input: &str) -> Done {
        let r = self.cmd(args).input(input).timeout(secs(90)).output().unwrap_or_else(|e| panic!("{e}"));
        Done { code: r.status.py(), out: r.out(), err: r.err() }
    }

    pub fn run(&self, args: &[&str]) -> Done {
        self.run_with(args, "")
    }

    /// 该成的：退出码不是 0 就 panic；给出标准输出
    #[track_caller]
    pub fn ok(&self, args: &[&str]) -> String {
        let r = self.run(args);
        assert_eq!(r.code, 0, "{} {}", r.out, r.err);
        r.out
    }

    /// 列出来的（一行一个 JSON）
    pub fn rows(&self) -> Vec<Value> {
        self.listed.wait();
        self.ok(&["list"]).lines().map(relay::parsed).collect()
    }

    /// 接入（不等）：敲的键写到它的标准输入，终端的字节、它说的状态（state open……）一直有线在收
    fn attach(&self, pid: &str, sid: &str, flags: &[&str]) -> Attached {
        self.spawn(&[&["attach", pid, sid], flags].concat())
    }

    /// 起一条一直开着的命令（不等）：标准输入接着，标准输出、标准错误一直有线在收
    pub fn spawn(&self, args: &[&str]) -> Attached {
        let mut cmd = self.cmd(args);
        cmd.stdin(Stdio::Piped).stdout(Stdio::Piped).stderr(Stdio::Piped);
        let mut child = cmd.spawn().unwrap_or_else(|e| panic!("{e}"));
        let (out, err) = (collect(child.stdout.take().expect("管道")), collect(child.stderr.take().expect("管道")));
        let stdin = child.stdin.take();
        Attached { child, stdin, out, err }
    }
}

/// 另起一条线一直读，读到的攒起来
fn collect(mut from: File) -> Arc<Mutex<Vec<u8>>> {
    let got = Arc::new(Mutex::new(Vec::new()));
    let sink = got.clone();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = from.read(&mut buf) {
            if n == 0 {
                break;
            }
            sink.lock().unwrap_or_else(|e| e.into_inner()).extend_from_slice(&buf[..n]);
        }
    });
    got
}

/// 接着会话（一直开着）的 ccaguest
pub struct Attached {
    child: Child,
    stdin: Option<File>,
    out: Arc<Mutex<Vec<u8>>>,
    err: Arc<Mutex<Vec<u8>>>,
}

impl Attached {
    pub fn out(&self) -> Vec<u8> {
        self.out.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub fn err(&self) -> Vec<u8> {
        self.err.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// 敲键
    fn type_in(&mut self, keys: &[u8]) {
        let stdin = self.stdin.as_mut().expect("标准输入还开着");
        stdin.write_all(keys).and_then(|_| stdin.flush()).unwrap_or_else(|e| panic!("{e}"));
    }

    /// 等它说 state open
    fn wait_open(&self) {
        wait_for("接上了", secs(30), || has(&self.err(), "state open"));
    }

    /// 关上标准输入（读到头：断开），等它退出：退出码
    pub fn finish(&mut self) -> i32 {
        drop(self.stdin.take());
        self.wait()
    }

    pub fn wait(&mut self) -> i32 {
        match self.child.wait_timeout(secs(30)).unwrap_or_else(|e| panic!("{e}")) {
            Some(exit) => exit.py(),
            None => panic!("ccaguest 30 秒还没退出：{}", String::from_utf8_lossy(&self.err())),
        }
    }
}

/// 开着中转的服务器，box 登记在上面
pub fn guest_fx(t: &mut Ctx) -> (Base, Device) {
    let fx = Base::new(t);
    let a = fx.device("box");
    fx.machines(&[&a]);
    (fx, a)
}

/// box 上 remote-pair-show --web（不等它配完）；给出进程和 link 那一行里的链接
pub fn show(a: &Device) -> (Popen, String) {
    let mut p = Popen::spawn(&mut relay::helper_cmd(a, &["remote-pair-show", "--web"]));
    let first = p.out_line();
    assert!(first.starts_with("code "), "{first:?}");
    let line = p.out_line();
    let link = line.strip_prefix("link cca-remote://").map(|_| line[5..].trim().to_string());
    (p, link.unwrap_or_else(|| panic!("配对码后面该是给 App 的链接：{line:?}")))
}

/// box 上 remote-pair-show --web，手机拿 link 那一行配对。回 (手机说的那一行, box 说的对方的名字)
pub fn pair(a: &Device, g: &Guest) -> (String, String) {
    let (mut p, link) = show(a);
    let out = g.ok(&["pair", &link]);
    let (rc, said, err) = p.communicate(secs(60));
    assert_eq!((rc, err.as_str()), (0, ""));
    (out, said.trim().trim_start_matches("peer ").to_string())
}

/// 服务器记着的配对和访客（d/remote.json）
pub fn remote(d: &Path) -> Value {
    fsx::read_json(d.join("remote.json"))
}

/// 手机列出来的会话（有 sid 的那几行）：等到正好一个
pub fn one_session(g: &Guest) -> Value {
    wait_for("手机看到会话", secs(30), || {
        let rows: Vec<Value> = g.rows().into_iter().filter(|r| r.get("sid").is_some()).collect();
        (rows.len() == 1).then(|| rows[0].clone())
    })
}

pub fn pair_list_attach_type(t: &mut Ctx, phone: &Phone) {
    let (fx, a) = guest_fx(t);
    let g = Guest::new(&fx, phone, phone.name);
    assert_eq!(g.ok(&["list"]), "", "没配对过：什么都没有");
    let (out, said) = pair(&a, &g);
    assert_eq!(said, phone.name);
    let words: Vec<&str> = out.splitn(3, ' ').collect();
    assert_eq!((words.len(), words[0], words.get(2).map(|n| n.trim())), (3, "peer", Some("box")), "{out:?}");
    let pid = words[1].to_string();
    let row = relay::peers(&a)[pid.as_str()].clone();
    assert_eq!(relay::cols(&row, &["incoming", "web"]), list!["control", true]);
    let peers = a.ok(&["remote-peers"]);
    assert!(peers.contains(&format!("{}（手机）", phone.name)), "{peers}");
    let mut h = relay::session(&a, Device::KEY, "alice", &[]);
    let r = one_session(&g);
    assert_eq!(relay::cols(&r, &["pid", "tool", "online", "view"]), list![&pid, "claude", true, false], "{r}");
    assert!(!r["machine"].str().is_empty(), "{r}");
    let sid = r["sid"].str().to_string();
    let mark = h.mark();
    let mut p = g.attach(&pid, &sid, &["--size", "40x20"]);
    p.wait_open();
    // App 说自己能缩放：一接上会话就照它的窗口排，宿主告诉它会话多大（ccaguest 说的 size 是列、行，最后说的那一次是现在的）
    let last_size = |p: &Attached| -> Option<String> {
        let err = String::from_utf8_lossy(&p.err()).into_owned();
        err.lines().filter_map(|l| l.strip_prefix("size ")).next_back().map(str::to_string)
    };
    h.expect_since("<size 20 40>", mark);
    wait_for("手机知道会话照它排了", secs(20), || (last_size(&p).as_deref() == Some("40 20")).then_some(()));
    // 这边打了字：又照这边的终端排（手机缩小了画）；手机上打了字再照它排
    let mark = h.mark();
    h.send(b"say sync\r");
    h.expect_since("<sync>", mark);
    h.expect_since("<size 24 80>", mark);
    wait_for("手机知道会话照这边排了", secs(20), || (last_size(&p).as_deref() == Some("80 24")).then_some(()));
    let mark = h.mark();
    p.type_in(b"say hello-from-the-phone\r");
    h.expect("<hello-from-the-phone>"); // 会话程序收到了（宿主那边的终端里看得到它的回答）
    h.expect_since("<size 20 40>", mark);
    wait_for("手机收到会话的输出", secs(20), || has(&p.out(), "<hello-from-the-phone>"));
    wait_for("手机知道会话又照它排了", secs(20), || (last_size(&p).as_deref() == Some("40 20")).then_some(()));
    // 会话里的钩子推一条通知（cca remote notify）：手机收到协议核心解好的
    h.send(format!("run {} remote-notify --title 做完了 --subtitle alice 第一行回复\n", relay::helper(&a).display()));
    // 新版的宿主给每一条一个编号（经推送也来了一份时照它只弹一次）
    let note = r#"note \{"body":"第一行回复","id":"[0-9a-f]{16}","subtitle":"alice","title":"做完了"\}"#;
    wait_for("手机收到通知", secs(20), || relay::matches(note, &String::from_utf8_lossy(&p.err())));
    assert_eq!(p.finish(), 0, "{}", String::from_utf8_lossy(&p.err())); // 读到头：断开（会话接着运行）
    assert!(has(&p.err(), "closed detached"), "{}", String::from_utf8_lossy(&p.err()));
    h.send(b"say still-here\r");
    h.expect("<still-here>");
    // 只看：敲的不送
    let mut q = g.attach(&pid, &sid, &["--view"]);
    q.wait_open();
    q.type_in(b"say not-sent\r");
    h.send(b"say from-the-mac\r");
    wait_for("只看的也收到输出", secs(20), || has(&q.out(), "<from-the-mac>"));
    assert_eq!(q.finish(), 0);
    assert!(!has(&q.out(), "<not-sent>"), "只看：敲的不送");
    // 全屏（Attachment.fill：RESIZE 的第 5 个字节）：照手机的整个窗口排，比这边的终端高也照它（30 行；不全屏的话行数取这边的 24）
    let mark = h.mark();
    let mut f = g.attach(&pid, &sid, &["--size", "40x30", "--fill"]);
    f.wait_open();
    h.expect_since("<size 30 40>", mark);
    wait_for("手机知道会话照它的整个窗口排了", secs(20), || {
        (last_size(&f).as_deref() == Some("40 30")).then_some(())
    });
    assert_eq!(f.finish(), 0);
    // 会话的内容简介：Claude Code 写在终端标题里的。接着的手机马上知道（TOPIC：接上时说一次，变了再说；ccaguest 说的 topic）；
    // 宿主那边的转接进程再报一次会话的说明以后（TOPIC_GAP 以内）手机列出来也有
    assert_eq!(one_session(&g)["topic"].str(), "", "还没有标题");
    let topics = |p: &Attached| -> Vec<String> {
        let err = String::from_utf8_lossy(&p.err()).into_owned();
        err.lines().filter_map(|l| l.strip_prefix("topic ").or((l == "topic").then_some(""))).map(str::to_string).collect()
    };
    let mut v = g.attach(&pid, &sid, &[]);
    v.wait_open();
    wait_for("接上时宿主说现在没有内容简介", secs(20), || (topics(&v) == [""]).then_some(()));
    h.send("title ✳ 修复登录超时\r");
    h.expect("<title>");
    wait_for("接着的手机马上知道内容简介", secs(20), || (topics(&v) == ["", "修复登录超时"]).then_some(()));
    assert_eq!(v.finish(), 0);
    wait_for("手机看到会话的内容简介", secs(40), || {
        std::thread::sleep(Duration::from_secs(2)); // 服务器给每台设备的请求限了流：别问得太勤
        (one_session(&g)["topic"].str() == "修复登录超时").then_some(())
    });
    // 取消配对：服务器上的记录没了
    assert_eq!(g.ok(&["unpair", &pid]).trim(), "unpaired");
    assert_eq!(g.ok(&["list"]), "");
    let doc = remote(&fx.d);
    assert_eq!((&doc["edges"], &doc["guests"]), (&obj! {}, &obj! {}));
}

pub fn wrong_pin_and_used_code(t: &mut Ctx, phone: &Phone) {
    let (fx, a) = guest_fx(t);
    let g = Guest::new(&fx, phone, phone.name);
    let (mut p, link) = show(&a);
    // 证书和二维码里的指纹对不上（服务器被换掉了、路上有人）：一个请求都不发成
    let other = format!("sha256//{}", crypto::b64(&crypto::random(32)));
    let bad = link.replace(&enc(&fx.pin), &enc(&other));
    assert_ne!(bad, link);
    let r = g.run(&["pair", &bad]);
    assert_eq!((r.code, r.out.trim()), (1, "fail pin"), "{}", r.err);
    assert_eq!(g.run(&["pair", "cca-remote://pair?v=1"]).out.trim(), "fail link");
    g.ok(&["pair", &link]);
    assert_eq!(p.wait(secs(60)), 0);
    // 同一个配对码只能用一次
    let r = Guest::new(&fx, phone, phone.other).run(&["pair", &link]);
    assert_eq!((r.code, r.out.trim()), (1, "fail no_pairing"), "{}", r.err);
}

/// 结束会话：能操作的配对，终端里起的会话手机上也结束得了（远程启动的在 [`a_phone_launches_a_session`]；4.0.17 及以前的 cca 只给远程启动的会话
/// 说结束得了）。说明里说结束得了；接上就请宿主结束（END），里面的程序收到 SIGHUP（128 + 1），手机收到退出码，会话没了。会话自己退出的：手机收到它的退出码
pub fn session_ends(t: &mut Ctx, phone: &Phone) {
    let (fx, a) = guest_fx(t);
    let g = Guest::new(&fx, phone, phone.name);
    let (out, _) = pair(&a, &g);
    let pid = out.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    let mut h = relay::session(&a, Device::KEY, "alice", &[]);
    let r = one_session(&g);
    assert_eq!(r["end"], Value::Bool(true), "终端里起的会话、能操作的配对：手机也结束得了");
    let sid = r["sid"].str().to_string();
    let mut p = g.attach(&pid, &sid, &["--end"]);
    assert_eq!(p.wait(), 0, "{}", String::from_utf8_lossy(&p.err()));
    let said = String::from_utf8_lossy(&p.err()).to_string();
    assert!(said.contains("end sent\n") && said.contains("exit 129\nclosed ended"), "{said}");
    assert_eq!(h.wait(), 129, "宿主照关掉它的终端那样结束里面的程序");
    // 会话没了：再接是 gone
    let r2 = g.run_with(&["attach", &pid, &sid], "");
    assert!(r2.err.contains("closed gone"), "{}", r2.err);
    // 会话程序自己退出（退出码 3）：手机收到退出码，连接关上
    let _h = relay::session(&a, Device::KEY, "alice", &[]);
    let r = wait_for("手机看到新会话", secs(30), || {
        let rows: Vec<Value> = g.rows().into_iter().filter(|r| r.get("sid").is_some_and(|s| s.str() != sid)).collect();
        (rows.len() == 1).then(|| rows[0].clone())
    });
    let mut p = g.attach(&pid, r["sid"].str(), &[]);
    p.wait_open();
    p.type_in(b"exit 3\r");
    let rc = p.wait();
    assert!(has(&p.err(), "exit 3\nclosed ended"), "{}", String::from_utf8_lossy(&p.err()));
    assert_eq!(rc, 0);
}

/// 改别名、贴图片（docs/dev/remote.md「会话的别名」「贴图片」）：手机（ccaguest，和 App 同一份协议核心）列出来的会话说它改得了名、贴得了
/// 图片；改名不用接进会话（RENAME 是头一帧），box 上的列表、手机再列一次都照它（宿主清理过）。接进去贴一张图片（比一帧大：拆成两帧）：
/// 宿主存进 ~/.cca/remote/paste/、把路径敲给会话里的程序，回 pasted；不是图片的这一头就不送。只让看的：说明里没有，硬发了宿主那头也不理
pub fn a_phone_renames_and_pastes(t: &mut Ctx, phone: &Phone) {
    let (fx, a) = guest_fx(t);
    let g = Guest::new(&fx, phone, phone.name);
    let (out, _) = pair(&a, &g);
    let pid = out.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    let _h = relay::session(&a, Device::KEY, "alice", &[]);
    let r = one_session(&g);
    assert_eq!(relay::cols(&r, &["alias", "rename", "image"]), list!["", true, true], "{r}");
    let sid = r["sid"].str().to_string();
    let local = || relay::parsed(&a.ok(&["remote-list", "--json", "--local"]));
    // 改名：宿主回清理过的别名；box 上马上照它，手机等转接进程再报一次说明
    let done = g.run(&["rename", &pid, &sid, "  修\t登录\u{7}  "]);
    assert_eq!((done.code, done.out.as_str()), (0, "renamed 修 登录\n"), "{}", done.err);
    assert_eq!(relay::only(&local()["sessions"])["alias"], Value::from("修 登录"));
    wait_for("手机看到别名", secs(30), || g.rows().into_iter().any(|r| r.get("alias").is_some_and(|a| a.str() == "修 登录")));
    // 去掉
    assert_eq!(g.ok(&["rename", &pid, &sid, ""]), "renamed \n");
    assert_eq!(relay::only(&local()["sessions"])["alias"], Value::Null);

    // 贴图片：先敲 say 和空格，图片的路径接在后面，回车以后程序把这一行说回来
    let png = [&b"\x89PNG\r\n\x1a\n"[..], &[5u8; 300_000][..]].concat();
    let shot = fx.d.join("shot.png");
    fsx::write(&shot, &png);
    let mut p = g.attach(&pid, &sid, &["--image", &text(&shot)]);
    p.wait_open();
    p.type_in(b"say ");
    wait_for("送出去了", secs(10), || has(&p.err(), "image sent"));
    wait_for("宿主贴上了", secs(20), || has(&p.err(), "pasted pasted"));
    p.type_in(b"\r");
    let paste_dir = a.cca.join("remote/paste");
    let said = wait_for("程序收到图片的路径", secs(20), || {
        let out = String::from_utf8_lossy(&p.out()).to_string();
        out.split('<')
            .find_map(|s| s.split_once(".png>").map(|(path, _)| format!("{path}.png")))
            .filter(|s| s.contains("/remote/paste/"))
    });
    assert!(said.starts_with(&text(&paste_dir)) && said.contains(&sid[..12]), "{said}");
    assert_eq!(fsx::read(&said), png);
    assert_eq!(p.finish(), 0);
    // 不是图片的：这一头就不送
    let note = fx.d.join("note.png");
    fsx::write(&note, "not an image");
    let mut p = g.attach(&pid, &sid, &["--image", &text(&note)]);
    p.wait_open();
    p.type_in(b" ");
    wait_for("没送", secs(10), || has(&p.err(), "image not_sent kind"));
    assert_eq!(p.finish(), 0);

    // 只让看：说明里没有 rename、image；硬发了宿主那头也不理（改名等不到回话，贴图片宿主不回）
    a.ok(&["remote-allow", &pid, "view"]);
    let r = wait_for("说明里改成只看", secs(30), || {
        g.rows().into_iter().find(|r| r.get("sid").is_some() && r["view"] == Value::Bool(true))
    });
    assert_eq!(relay::cols(&r, &["rename", "image"]), list![false, false], "{r}");
    let mut p = g.attach(&pid, &sid, &["--image", &text(&shot), "--view"]);
    p.wait_open();
    p.type_in(b" ");
    wait_for("只看的不送", secs(10), || has(&p.err(), "image not_sent tool"));
    assert_eq!(p.finish(), 0);
    assert_eq!(std::fs::read_dir(&paste_dir).map(|d| d.count()).unwrap_or(0), 1, "存下的只有贴上的那一张");
}

/// 远程会话里并行评审的按钮（docs/dev/review.md「远程会话里的按钮」）：box 上一个 Codex 的会话，它的接收进程（这里是假的 kit::reviewfake：
/// 说明文件加一个 socket；启动会话的 cca 是宿主的上一层，也就是测试程序自己）写着等着定的意见。能操作的手机（ccaguest，和 App 同一份
/// 协议核心）列出来的会话说明里有它（`review`），接进去宿主马上说（REVIEW）；按「交给 …」（REVIEW_SET）经宿主交给接收进程（`op` 是
/// `button`），回 ok，说的那几条已经不在等了的回 stale；定完了（说明里没有了）接着的那一处收到空的、列表里也没了。开着评审、没有等着定的
/// （`n` 是 0，说了谁在评）：列表、宿主说的都有，按「评审从头开始」（REVIEW_SET 的 `anew`）交给接收进程，回 ok。改成只让看：说明里没有，
/// 宿主说的照样看得到（看得到终端的都看得到），App 不送（offline），接收进程什么也没收到
pub fn a_phone_decides_review_findings(t: &mut Ctx, phone: &Phone) {
    let (fx, a) = guest_fx(t);
    let g = Guest::new(&fx, phone, phone.name);
    let (out, _) = pair(&a, &g);
    let pid = out.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    let rx = crate::reviewfake::Receiver::start(crate::reviewfake::sock(t, &a.cca, "abcdef12"));
    let meta = |review: &str| {
        let doc = crate::reviewfake::meta("abcdef12", std::process::id(), "codex", review);
        fsx::write(a.cca.join("review/abcdef12.json"), doc);
    };
    // 宿主清理过（一行），手机照它
    let raw =
        r#", "review": {"to": "ChatGPT", "n": 3, "items": [{"id": 3, "text": "a.rs:1 改错了"}, {"id": 4, "text": "漏了\t一处"}]}"#;
    let items = list![obj! { "id" => 3, "text" => "a.rs:1 改错了" }, obj! { "id" => 4, "text" => "漏了 一处" }];
    let waiting = obj! { "to" => "ChatGPT", "n" => 3, "items" => items };
    meta(raw);
    let _h = relay::session_as(&a, "codex", Device::KEY, "alice", &[]);
    // 宿主说的（stderr 最后一行 review 后面的 JSON；没有了是 null）
    let said = |p: &Attached| {
        let err = String::from_utf8_lossy(&p.err()).to_string();
        err.lines().filter_map(|l| l.strip_prefix("review ")).next_back().map(relay::parsed)
    };
    let heard = || rx.heard().iter().map(Value::compact).collect::<Vec<String>>();

    // 列出来的说明里有等着定的意见；接进去宿主马上说，按「交给 ChatGPT」：交给接收进程的是显示着的那几条，回 ok
    let r = wait_for("手机看到等着定的意见", secs(30), || Some(one_session(&g)).filter(|r| r["review"] != Value::Null));
    assert_eq!(r["review"], waiting, "{r}");
    let sid = r["sid"].str().to_string();
    let mut p = g.attach(&pid, &sid, &["--review", "pass"]);
    p.wait_open();
    assert_eq!(wait_for("宿主说了等着的意见", secs(20), || said(&p)), waiting);
    wait_for("定下了", secs(20), || has(&p.err(), "reviewed ok"));
    assert_eq!(heard(), [r#"{"v":1,"op":"button","send":true,"ids":[3,4]}"#]);
    assert_eq!(p.finish(), 0);

    // 说的那几条已经不在等了（别处定过了）：stale。定完了（接收进程的说明里没有了）：接着的那一处收到空的，列表里也没了
    rx.answer(r#"{"done": 0}"#);
    let mut p = g.attach(&pid, &sid, &["--review", "decline", "--ids", "3"]);
    p.wait_open();
    wait_for("说已经不在等了", secs(20), || has(&p.err(), "reviewed stale"));
    assert_eq!(heard(), [r#"{"v":1,"op":"button","send":false,"ids":[3]}"#]);
    meta("");
    assert_eq!(wait_for("接着的知道没有了", secs(20), || said(&p).filter(|r| *r == Value::Null)), Value::Null);
    assert_eq!(p.finish(), 0);
    wait_for("列表里也没了", secs(30), || one_session(&g)["review"] == Value::Null);

    // 开着评审、没有等着定的：说谁在评；接进去按「评审从头开始」，交给接收进程的只有 anew
    rx.answer(r#"{"done": 1}"#);
    meta(r#", "review": {"to": "ChatGPT", "n": 0, "items": [], "by": "Gemini"}"#);
    let on = obj! { "to" => "ChatGPT", "n" => 0, "items" => list![], "by" => "Gemini" };
    wait_for("手机看到谁在评", secs(30), || Some(one_session(&g)).filter(|r| r["review"] == on));
    let mut p = g.attach(&pid, &sid, &["--review", "new"]);
    p.wait_open();
    assert_eq!(wait_for("宿主说了谁在评", secs(20), || said(&p)), on);
    wait_for("从头开始了", secs(20), || has(&p.err(), "reviewed ok"));
    assert_eq!(heard(), [r#"{"v":1,"op":"button","anew":true}"#]);
    assert_eq!(p.finish(), 0);

    // 又有了，改成只让看：同一份说明里只看、没有意见
    meta(raw);
    wait_for("又有了", secs(30), || one_session(&g)["review"] == waiting);
    a.ok(&["remote-allow", &pid, "view"]);
    let r = wait_for("说明里改成只看", secs(30), || Some(one_session(&g)).filter(|r| r["view"] == Value::Bool(true)));
    assert_eq!(r["review"], Value::Null, "只让看的说明里不给：{r}");
    // 接进去：宿主说的照样收得到；App 不送（只看的），接收进程什么也没收到
    let mut p = g.attach(&pid, &sid, &["--view", "--review", "pass", "--ids", "3"]);
    p.wait_open();
    assert_eq!(wait_for("只看的也知道", secs(20), || said(&p)), waiting);
    wait_for("只看的不送", secs(10), || has(&p.err(), "reviewed offline"));
    assert_eq!(p.finish(), 0);
    assert!(heard().is_empty());
}

/// 局域网直连（docs/dev/remote.md「局域网直连」）：box 的转接进程在 127.0.0.1 上开端口（CCA_REMOTE_LAN 换掉照网卡找的地址）、写进会话的说明；
/// 手机（ccaguest，和 App 同一份协议核心）列出来看得到这个地址，它的本机网卡和 127.0.0.1 在同一个网段里，接入时先直接连过去
/// （说 direct），敲的、输出照常。box 关了局域网直连：说明里没了，手机照旧经服务器
pub fn lan_direct_from_the_phone(t: &mut Ctx, phone: &Phone) {
    let (fx, mut a) = guest_fx(t);
    a.env.insert("CCA_REMOTE_LAN".to_string(), "127.0.0.1".to_string());
    a.fake("socketfilterfw", "echo 'Firewall is disabled. (State = 0)'\n");
    let g = Guest::new(&fx, phone, phone.name);
    let (out, _) = pair(&a, &g);
    let pid = out.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    let mut h = relay::session(&a, Device::KEY, "alice", &[]);
    // 服务器给每台设备的请求限了流：别问得太勤
    let listed = |want: bool| {
        wait_for("手机列出来的说明里的地址", secs(40), || {
            let r = one_session(&g);
            if r["lan"].list().is_empty() == want {
                std::thread::sleep(Duration::from_secs(1));
                return None;
            }
            Some(r)
        })
    };
    let r = listed(true);
    let lan: Vec<&str> = r["lan"].list().iter().map(Value::str).collect();
    assert!(lan.len() == 1 && relay::matches(r"^127\.0\.0\.1:[0-9]+$", lan[0]), "{r}");
    let sid = r["sid"].str().to_string();

    let mut p = g.attach(&pid, &sid, &["--lan"]);
    p.wait_open();
    wait_for("手机说直接连上了", secs(10), || has(&p.err(), "direct"));
    let mark = h.mark();
    p.type_in(b"say over-the-lan\r");
    h.expect_since("<over-the-lan>", mark);
    wait_for("手机收到会话的输出", secs(20), || has(&p.out(), "<over-the-lan>"));
    assert_eq!(p.finish(), 0, "{}", String::from_utf8_lossy(&p.err()));

    // 关了：说明里没有地址了，手机照旧经服务器
    a.ok(&["remote-set", "lan", "off"]);
    listed(false);
    let mut p = g.attach(&pid, &sid, &["--lan"]);
    p.wait_open();
    let mark = h.mark();
    p.type_in(b"say via-the-relay\r");
    h.expect_since("<via-the-relay>", mark);
    wait_for("手机收到会话的输出", secs(20), || has(&p.out(), "<via-the-relay>"));
    assert_eq!(p.finish(), 0);
    assert!(!has(&p.err(), "direct"), "{}", String::from_utf8_lossy(&p.err()));
    h.send(b"exit 0\r");
    assert_eq!(h.wait(), 0);
}

/// 远程启动（docs/dev/launch.md）：手机（ccaguest，和 App 同一份协议核心）列出来那台机器的启动器和模板，照模板起一个会话，
/// 马上接进去（刚起的会话服务器可能还不知道：--fresh 接着问）。启动器起的会话里的“cca”是假客户端（CCA_SELF 指着它）。
/// 起的会话在 127.0.0.1 上开局域网直连的端口：手机接入时还没列到它，先只列这一台、拿到说明里的地址，直接连上（4.0.2 总是经服务器）
pub fn a_phone_launches_a_session(t: &mut Ctx, phone: &Phone) {
    let (fx, mut a) = guest_fx(t);
    a.env.insert("CCA_REMOTE_LAN".to_string(), "127.0.0.1".to_string());
    a.fake("socketfilterfw", "echo 'Firewall is disabled. (State = 0)'\n");
    let g = Guest::new(&fx, phone, phone.name);
    let (out, _) = pair(&a, &g);
    let pid = out.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    let work = relay::work(&a);
    let dir = work.to_str().expect("临时目录的路径是 UTF-8");
    // 另外设了思考强度、快速模式（模型写在参数里）：手机上看得到，起的会话带着它们（在模板的参数前面）
    let added =
        a.ok(&["remote-template", "add", "修 bug", "claude", dir, "--effort", "high", "--fast", "on", "--", "--model", "opus"]);
    let tid = added.split('\t').next().expect("编号").to_string();
    a.ok(&["remote-allow", &pid, "launch", "on"]);
    let mut cmd = relay::helper_cmd(&a, &["remote-launcher", "serve"]);
    cmd.env("CCA_SELF", relay::client(&a));
    let mut l = Popen::spawn(relay::quick_joins(&mut cmd));
    // 手机上：那台机器有启动器（不算会话），模板的编号、名字、工具、账号（能挑的只有 alice：给旧版的 App 看的就是它）、文件夹、参数、
    // 能带开场白；能挑的账号（编号按配对算的）
    let row = wait_for("手机看到启动器", secs(30), || g.rows().into_iter().find(|r| r["launcher"].as_obj().is_some()));
    let launcher = &row["launcher"];
    assert_eq!(launcher["online"], Value::Bool(true), "{row}");
    let first = &launcher["t"].list()[0];
    assert_eq!(
        relay::cols(first, &["i", "n", "k", "a", "d", "x", "l", "mo", "ef", "fa"]),
        list![&tid, "修 bug", "claude", "alice", "~/work", "--model opus", true, "", "high", true]
    );
    let accts = launcher["accounts"].list();
    assert_eq!(accts.len(), 1, "{launcher}");
    assert_eq!(relay::cols(&accts[0], &["k", "n", "aid"]), list!["claude", "alice", first["aid"].str()]);
    let acct = accts[0]["i"].str().to_string();
    assert!(acct.len() == 16 && acct.bytes().all(|c| c.is_ascii_hexdigit()), "{acct}");
    assert!(g.rows().iter().all(|r| r.get("sid").is_none()), "启动器不是会话");
    // 并行评审：那台机器上还没选由谁评审，说明里一个都没有；选了 ChatGPT 的 bob 以后起会话时能打开
    assert_eq!(launcher["rv"], obj! {}, "{launcher}");
    fsx::write(a.cca.join("codex.json"), r#"{"bob@example.com": "US-A"}"#);
    a.ok(&["reviewer", "codex"]);
    wait_for("手机看到能打开并行评审", secs(30), || {
        g.rows().into_iter().find(|r| r["launcher"].get("rv").is_some_and(|v| *v == obj! { "claude" => "codex" }))
    });
    // 起一个：挑 alice、带开场白、打开并行评审，窗口是手机说的；起来了马上接进去
    let r = g.run(&["launch", &pid, &tid, "--size", "120x40", "--line", "看一下 README", "--account", &acct, "--review"]);
    assert_eq!(r.code, 0, "{} {}", r.out, r.err);
    let sid = r.out.trim().strip_prefix("launched ").unwrap_or_else(|| panic!("{:?}", r.out)).to_string();
    let mut p = g.attach(&pid, &sid, &["--fresh", "--size", "120x40"]);
    p.wait_open();
    wait_for("手机直接连上了刚起的会话", secs(10), || has(&p.err(), "direct"));
    wait_for("手机看到会话里的客户端", secs(20), || {
        has(&p.out(), "'--review', '--', '--effort', 'high', '--fast-mode', 'on', '--model', 'opus', '--', '看一下 README']>")
    });
    p.type_in(b"exit 0\r");
    assert_eq!(p.wait(), 0, "{}", String::from_utf8_lossy(&p.err()));
    assert!(has(&p.err(), "closed ended"), "{}", String::from_utf8_lossy(&p.err()));
    // 再起一个，在手机上结束它：说明里说这台手机结束得了（远程启动的、能操作的配对）；接上就请宿主结束（END），
    // 里面的程序收到 SIGHUP（128 + 1），手机收到退出码，会话没了
    relay::join_gap();
    let r = g.run(&["launch", &pid, &tid, "--account", &acct]);
    assert_eq!(r.code, 0, "{} {}", r.out, r.err);
    let sid2 = r.out.trim().strip_prefix("launched ").unwrap_or_else(|| panic!("{:?}", r.out)).to_string();
    let row2 = wait_for("手机看到新会话", secs(30), || {
        g.rows().into_iter().find(|r| r.get("sid").is_some_and(|s| s.str() == sid2))
    });
    assert_eq!(row2["end"], Value::Bool(true), "{row2}");
    let mut p = g.attach(&pid, &sid2, &["--end"]);
    assert_eq!(p.wait(), 0, "{}", String::from_utf8_lossy(&p.err()));
    let said = String::from_utf8_lossy(&p.err()).to_string();
    assert!(said.contains("end sent\n") && said.contains("exit 129\nclosed ended"), "{said}");
    let again = g.run_with(&["attach", &pid, &sid2], "");
    assert!(again.err.contains("closed gone"), "{}", again.err);
    // 没写文件夹的模板（4.2.8 起）：手机先问能选哪些项目——授权目录本身、它里面的文件夹（隐藏的不列）——起的时候说选了哪个。
    // 不说、说的不在授权目录里的都不起
    for sub in ["api", "网站", ".hidden"] {
        std::fs::create_dir_all(work.join(sub)).expect("建文件夹");
    }
    a.ok(&["remote-dirs", "add", dir]);
    let added = a.ok(&["remote-template", "add", "选项目", "claude", "", "--"]);
    let tid2 = added.split('\t').next().expect("编号").to_string();
    let row = wait_for("手机看到没写文件夹的模板", secs(30), || {
        g.rows().into_iter().find(|r| r["launcher"].as_obj().is_some() && r["launcher"]["t"].list().len() == 2)
    });
    let rows: Vec<Value> = row["launcher"]["t"].list().iter().map(|x| relay::cols(x, &["i", "d", "p"])).collect();
    assert_eq!(rows, [list![&tid, "~/work", false], list![&tid2, "启动时选项目", true]], "{row}");
    relay::join_gap();
    let r = g.run(&["projects", &pid]);
    let all = obj! {
        "roots" => list!["~/work"], "dirs" => list!["~/work", "~/work/api", "~/work/网站"], "recent" => 0, "more" => 0, "part" => false
    };
    assert_eq!((r.code, relay::parsed(&r.out)), (0, all), "{}", r.err);
    for (more, code) in [(vec![], "need_dir"), (vec!["--dir", "~"], "bad_dir"), (vec!["--dir", "~/work/没有"], "no_dir")] {
        relay::join_gap();
        let mut argv = vec!["launch", &pid, &tid2, "--account", &acct];
        argv.extend(more);
        let r = g.run(&argv);
        assert!(r.code == 1 && r.out.starts_with(&format!("refused {code} ")), "{code}：{} {}", r.out, r.err);
    }
    relay::join_gap();
    let r = g.run(&["launch", &pid, &tid2, "--account", &acct, "--dir", "~/work/网站"]);
    assert_eq!(r.code, 0, "{} {}", r.out, r.err);
    let sid3 = r.out.trim().strip_prefix("launched ").unwrap_or_else(|| panic!("{:?}", r.out)).to_string();
    let row3 = wait_for("手机看到新会话", secs(30), || {
        g.rows().into_iter().find(|r| r.get("sid").is_some_and(|s| s.str() == sid3))
    });
    assert_eq!(row3["cwd"].str(), "~/work/网站", "{row3}");
    let mut p = g.attach(&pid, &sid3, &["--end"]);
    assert_eq!(p.wait(), 0, "{}", String::from_utf8_lossy(&p.err()));
    // 关掉远程启动：手机上没有模板了；它还能操作这台机器，启动器还在（续接以前的会话经它）。改成只能看：启动器自己退出，手机上看不到它了
    a.ok(&["remote-allow", &pid, "launch", "off"]);
    let row = wait_for("手机上没有模板了", secs(30), || {
        g.rows().into_iter().find(|r| r["launcher"].as_obj().is_some() && r["launcher"]["t"].list().is_empty())
    });
    assert_eq!(relay::cols(&row["launcher"], &["launch", "rs"]), list![false, true], "{row}");
    a.ok(&["remote-allow", &pid, "view"]);
    assert_eq!(l.wait(secs(20)), 0);
    wait_for("手机上启动器没了", secs(30), || g.rows().iter().all(|r| r["launcher"].is_null()));
}

/// 续接以前的会话（docs/dev/launch.md「在手机上续接会话」）：能操作 box 的手机从账号的状态里看到哪些会话能续接、用哪个账号（没有另外的开关），
/// 会话用量和评审导图上同一个会话是同一个编号；请 box 接着它、接进去。原来的账号没有了的要先选一个。只能看的手机都没有。
/// 三种工具各自的参数、文件夹、续接不了的那些在 tests/remote_launch.rs 的同名用例里测
pub fn a_phone_resumes_a_session(t: &mut Ctx, phone: &Phone) {
    let (fx, a) = guest_fx(t);
    let g = Guest::new(&fx, phone, phone.name);
    let pid = pair(&a, &g).0.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    fsx::write_json(a.cca.join("accounts.json"), &obj! { Device::KEY => "US-A", "dave(dave@example.com)" => "US-A" });
    let work = relay::work(&a);
    let (login, left) = ("aaaaaaaa-0000-4000-8000-000000000000", "dddddddd-0000-4000-8000-000000000000");
    relay::past_sessions(
        &a,
        &[
            Old { tool: "claude", id: login, who: "alice@example.com", dir: &work, topic: "修登录页" },
            Old { tool: "claude", id: left, who: "erin@example.com", dir: &work, topic: "删掉的账号的" },
        ],
    );
    // 头一个还评审过：评审导图上有它
    let round = list![fleet::now().floor(), 40, "ok", 0, 0];
    let talk = obj! { "tool" => "codex", "id" => "bob-x", "name" => "bob", "count" => 1, "found" => 0, "rounds" => list![round] };
    let reviewed = obj! {
        "v" => 1, "tool" => "claude", "topic" => "修登录页", "cwd" => work.to_str().expect("UTF-8"), "account" => Device::acct_ident(),
        "name" => "alice", "at" => fleet::now().floor(), "by" => list![talk],
    };
    fsx::write_json(a.cca.join(format!("review/log/{login}.json")), &reviewed);
    // 手机上那台电脑的账号的状态：以前的会话（内容简介 → 怎么续接），评审导图上的那一个怎么续接
    let status = |want: bool| {
        relay::publish(&a);
        wait_for("手机看到 box 放上来的", secs(30), || {
            let head = g.rows().into_iter().find(|r| r["pid"].str() == pid && r.get("sid").is_none())?;
            (head["status"]["resume"].as_bool() == Some(want)).then(|| head["status"].clone())
        })
    };
    let past = |st: &Value, topic: &str| -> Value {
        let rows = st["cost"]["sessions"].list();
        rows.iter().find(|r| r.list()[12].str() == topic).unwrap_or_else(|| panic!("没有「{topic}」：{st}")).list()[15].clone()
    };
    let on_map = |st: &Value| relay::only(&st["reviews"]).list()[7].clone();

    // 只能看的手机：知道这台电脑会这一样，哪个都不能续接。能操作的都能
    a.ok(&["remote-allow", &pid, "view"]);
    let st = status(false);
    assert_eq!(st["resume_launch"], Value::Bool(true), "{st}");
    assert!(past(&st, "修登录页").is_null() && past(&st, "删掉的账号的").is_null() && on_map(&st).is_null(), "{st}");
    a.ok(&["remote-allow", &pid, "control"]);
    let st = status(true);
    let acct = |name: &str| {
        let found = st["accounts"].list().iter().find(|x| x["name"].str() == name).map(|x| x["id"].str().to_string());
        found.unwrap_or_else(|| panic!("没有 {name}：{st}"))
    };
    let (one, two) = (past(&st, "修登录页"), past(&st, "删掉的账号的"));
    assert_eq!(one.list()[1].str(), acct("alice"), "{st}");
    assert!(two.list()[1].is_null(), "原来的账号不在账号列表里了：要先选一个：{st}");
    assert_eq!(on_map(&st), one, "评审导图上的和会话用量里的一样");
    let (one, two) = (one.list()[0].str(), two.list()[0].str());

    // 启动器：能续接，没有模板（没允许远程启动）
    let mut cmd = relay::helper_cmd(&a, &["remote-launcher", "serve"]);
    cmd.env("CCA_SELF", relay::client(&a));
    let mut l = Popen::spawn(relay::quick_joins(&mut cmd));
    let row = wait_for("手机看到启动器", secs(30), || g.rows().into_iter().find(|r| r["launcher"].as_obj().is_some()));
    assert_eq!(relay::cols(&row["launcher"], &["rs", "t", "accounts"]), list![true, list![], list![]], "{row}");
    let resumed = |more: &[&str], who: &str, id: &str| {
        relay::join_gap();
        let mut argv = vec!["resume", pid.as_str()];
        argv.extend(more);
        argv.extend(["--size", "150x40"]);
        let r = g.run(&argv);
        assert_eq!(r.code, 0, "{} {}", r.out, r.err);
        let sid = r.out.trim().strip_prefix("launched ").unwrap_or_else(|| panic!("{:?}", r.out)).to_string();
        let mut p = g.attach(&pid, &sid, &["--fresh", "--size", "150x40"]);
        p.wait_open();
        wait_for("手机看到会话里的客户端", secs(20), || has(&p.out(), format!("args=['resume', '{id}', '@{who}']>")));
        p.type_in(b"exit 0\r");
        assert_eq!(p.wait(), 0, "{}", String::from_utf8_lossy(&p.err()));
    };
    // 用原来的账号；原来的账号没有了的：不选不行，选了 dave 就用它
    resumed(&[one], Device::KEY, login);
    relay::join_gap();
    let r = g.run(&["resume", &pid, two]);
    assert!(r.code == 1 && r.out.starts_with("refused need_account "), "{} {}", r.out, r.err);
    resumed(&[two, "--account", &acct("dave")], "dave(dave@example.com)", left);

    // 改成只能看：启动器自己退出，手机上编号都没了
    a.ok(&["remote-allow", &pid, "view"]);
    assert_eq!(l.wait(secs(20)), 0);
    let st = status(false);
    assert!(past(&st, "修登录页").is_null() && on_map(&st).is_null(), "{st}");
    let r = g.run(&["resume", &pid, one]);
    assert_eq!((r.code, r.out.trim()), (1, "fail no_launcher"), "{}", r.err);
}

/// 让一台手机远程管理 box（[`managed`]）
struct Managed {
    fx: Base,
    a: Device,
    /// box 在的另一个 Team「设计组」
    t2: fleet::Team,
    g: Guest,
    /// 配对编号
    pid: String,
    /// 启动器
    l: Popen,
    /// 两个账号的编号（按这个配对算的）
    alice: String,
    bob: String,
}

/// 手机（ccaguest，和 App 同一份协议核心）配好了、让它远程管理 box 的场面：手机看得懂只让远程管理的启动器（不能起会话、能管理）和又打开
/// 远程启动的。启动器替手机运行的「cca」是 kit::relay 的 MANAGE_CCA（tests/remote_launch.rs 测得更全），它把运行的命令记进 ~/manage.log。
/// 远程管理的用例分成几个、各有各的服务器：服务器给一台手机的请求限了流（cli/src/server/limits.rs 的 FP_RATE：一下子 150 个，之后
/// 两秒一个），做一样要两个（列一次、接进启动器）
fn managed(t: &mut Ctx, phone: &Phone) -> Managed {
    let (fx, mut a) = guest_fx(t);
    // 恢复默认别名要的：box 在两个 Team 里，都给 alice 起了别名（先加入的「测试组」的服务器中转会话；「设计组」的服务器这里用不上）
    let t2 = fleet::Team::named(&fx.d, "设计组", "root2", &"11".repeat(16));
    let pins = [fx.pin.as_str()];
    a.set_doc(&fx.team, &fx.team.doc(&fx.url(), &pins, &obj! { "aliases" => obj! { "alice@example.com" => "测试-1" } }));
    let far = "https://127.0.0.1:9";
    a.join_with(&t2, far, &pins, Some(&t2.doc(far, &pins, &obj! { "aliases" => obj! { "alice@example.com" => "设计-1" } })), None);
    let g = Guest::new(&fx, phone, phone.name);
    let (out, _) = pair(&a, &g);
    let pid = out.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    fsx::write(a.cca.join("codex.json"), r#"{"bob@example.com": "US-A"}"#);
    a.ok(&["remote-allow", &pid, "manage", "on"]);
    let l = relay::manager(&a);
    let row = wait_for("手机看到启动器", secs(30), || g.rows().into_iter().find(|r| r["launcher"].as_obj().is_some()));
    let launcher = &row["launcher"];
    assert_eq!((launcher["launch"].as_bool(), launcher["m"].as_bool()), (Some(false), Some(true)), "{launcher}");
    assert!(launcher["t"].list().is_empty() && launcher["accounts"].list().is_empty(), "{launcher}");
    // 账号的编号：App 从账号的状态里拿（和说明里能挑的账号同一个编号）；这里打开远程启动、加两个模板，从说明里拿
    let work = relay::work(&a);
    let dir = work.to_str().expect("临时目录的路径是 UTF-8");
    a.ok(&["remote-template", "add", "c", "claude", dir, "--"]);
    a.ok(&["remote-template", "add", "x", "codex", dir, "--"]);
    a.ok(&["remote-allow", &pid, "launch", "on"]);
    let row = wait_for("能远程启动以后的启动器", secs(30), || {
        g.rows().into_iter().find(|r| r["launcher"].as_obj().is_some() && r["launcher"]["accounts"].list().len() == 2)
    });
    let launcher = &row["launcher"];
    assert_eq!((launcher["launch"].as_bool(), launcher["m"].as_bool()), (Some(true), Some(true)), "{launcher}");
    let id_of = |n: &str| {
        let found = launcher["accounts"].list().iter().find(|x| x["n"].str() == n).map(|x| x["i"].str().to_string());
        found.unwrap_or_else(|| panic!("没有 {n}：{launcher}"))
    };
    let (alice, bob) = (id_of("alice"), id_of("bob"));
    Managed { fx, a, t2, g, pid, l, alice, bob }
}

/// 远程管理（docs/dev/launch.md「远程管理」）：手机进 box 的启动器，让它查用量、改别名（去掉首尾的空白）、重置额度（先回要同意，手机上
/// 同意了再来：启动器自己算同意的范围），动账号的浏览器（资料、配置、内核），改各样设置，检测模型；cca 说的原因原样交给手机；关掉远程
/// 管理以后不做
pub fn a_phone_manages_the_host(t: &mut Ctx, phone: &Phone) {
    let Managed { fx: _fx, a, t2: _t2, g, pid, mut l, alice, bob } = managed(t, phone);
    let mlog = a.home.join("manage.log");
    let said = || fsx::try_read_text(&mlog).unwrap_or_default();
    // 查用量：这台手机看得到的官方账号，一个工具一条
    let r = g.run(&["manage", &pid, "usage"]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    let log = said();
    assert!(
        log.contains("usage alice(alice@example.com) --json |grant= |")
            && log.contains("codex usage bob@example.com --json |grant= |"),
        "{log}"
    );
    relay::join_gap();
    let r = g.run(&["manage", &pid, "rename", &alice, " 主力 "]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    assert!(said().contains("rename alice(alice@example.com) 主力 |grant= |"), "{}", said());
    relay::join_gap();
    // 重置额度：先问（那台机器上的 cca 问的几句，邮箱、地址去掉），手机上同意了再来：启动器自己带上这个账号的同意
    let r = g.run(&["manage", &pid, "reset", &bob]);
    assert_eq!(r.code, 2, "{} {}", r.out, r.err);
    assert_eq!(
        r.out.trim(),
        "consent reset_credit\t重置 bob 的额度\t现在用掉一次重置机会吗？\t会用掉一次（现在还剩 2 次），经 … 查的"
    );
    assert!(!said().contains("|grant=reset_credit"), "没同意不带同意：{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "reset", &bob, "--granted"]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    let grant = format!("codex reset bob@example.com --json |grant=reset_credit:{} |", crate::sandbox::ident("bob@example.com"));
    assert!(said().contains(&grant), "{}", said());
    relay::join_gap();
    // 账号浏览器的资料：备份不用同意，做完说 cca 说的那句；恢复先问（那台机器上的 cca 问的几句，邮箱去掉），手机上同意了再来：启动器自己带上
    // 这个账号和这一份备份的同意
    let r = g.run(&["manage", &pid, "browser_backup", &alice]);
    assert_eq!((r.code, r.out.trim()), (0, "done 在这台 Mac 上备份好了 alice(alice) 的浏览器资料（554 B）"), "{}", r.err);
    assert!(said().contains("browser backup alice(alice@example.com) |grant= |"), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_restore", &alice, "20261216-121459"]);
    assert_eq!(r.code, 2, "{} {}", r.out, r.err);
    assert_eq!(
        r.out.trim(),
        "consent browser_restore\t恢复 alice(alice) 的浏览器资料\t用 2026-12-16 12:14 的这份手动备份（554 B）换掉 alice(alice) 现在的浏览器资料吗？\t\
         登录状态、Local Storage、书签、历史都换成那时候的；现在的先自动备份一份，换错了还能换回来。这个账号的 Chrome 要关着"
    );
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_restore", &alice, "20261216-121459", "--granted"]);
    assert_eq!((r.code, r.out.trim()), (0, "done alice(alice) 的浏览器资料换成了 2026-12-16 12:14 的备份"), "{}", r.err);
    let grant = format!(
        "browser restore alice(alice@example.com) 20261216-121459 |grant=browser_restore:{}:20261216-121459 |",
        crate::sandbox::ident("alice@example.com")
    );
    assert!(said().contains(&grant), "{}", said());
    relay::join_gap();
    // 浏览器改用 Team 定的配置：先问（从什么样的电脑换成什么样的），手机上同意了再来：启动器自己带上这个账号、换成哪一种的同意；没有能换回去的照 cca 说的回
    let r = g.run(&["manage", &pid, "browser_config", &alice, "team"]);
    assert_eq!(r.code, 2, "{} {}", r.out, r.err);
    assert_eq!(
        r.out.trim(),
        "consent browser_config\t更换 alice(alice) 的浏览器配置\t让 alice(alice) 的浏览器改用「书房组」定的配置吗？\t\
         从 MacBook Pro (14-inch, 2024) · Apple M4 Pro 换成 MacBook Air (13-inch, 2025) · Apple M4。网站会当成换了一台电脑，可能要重新验证登录；Cookie、书签这些不动，以后能换回来"
    );
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_config", &alice, "team", "--granted"]);
    assert_eq!((r.code, r.out.trim()), (0, "done alice(alice) 的浏览器换成了「书房组」定的配置，下次打开时生效"), "{}", r.err);
    let grant = format!(
        "browser config team alice(alice@example.com) |grant=browser_config:{}:team |",
        crate::sandbox::ident("alice@example.com")
    );
    assert!(said().contains(&grant), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_config", &alice, "own"]);
    assert!(
        r.code == 1 && r.out.starts_with("refused browser_config_none 这台 Mac 没有 alice(alice) 自己原来的配置"),
        "{} {}",
        r.out,
        r.err
    );
    relay::join_gap();
    // 给账号的浏览器指定机型和系统：先问（换成什么样的、哪几台跟着换），同意了再来：启动器自己带上这个账号、这一款、这一版的同意；装不上的照 cca 说的回
    let r = g.run(&["manage", &pid, "browser_config", &alice, "set", "apple-m4-mbp14", "27.3.0"]);
    assert_eq!(r.code, 2, "{} {}", r.out, r.err);
    assert_eq!(
        r.out.trim(),
        "consent browser_config\t指定 alice(alice) 的浏览器\t把 alice(alice) 的浏览器换成 MacBook Pro (14-inch, 2024) · Apple M4 · 10 核 · 10 核 GPU · macOS 27.3.0 吗？\t\
         现在是 MacBook Air (13-inch, 2025) · Apple M4 · 10 核 · 8 核 GPU · macOS 15.8.4。网站会当成换了一台电脑，可能要重新验证登录；Cookie、书签这些不动。\
         改的是「书房组」给它定的那一份：拿到这个账号的每台 Mac 下次打开它时都换上"
    );
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_config", &alice, "set", "apple-m4-mbp14", "27.3.0", "--granted"]);
    assert_eq!(
        (r.code, r.out.trim()),
        (0, "done alice(alice) 的浏览器定成了 MacBook Pro (14-inch, 2024) · Apple M4 · 10 核 · 10 核 GPU · macOS 27.3.0，下次打开时换上"),
        "{}",
        r.err
    );
    let grant = format!(
        "browser config set alice(alice@example.com) --model apple-m4-mbp14 --macos 27.3.0 |grant=browser_config:{}:set:apple-m4-mbp14:27.3.0 |",
        crate::sandbox::ident("alice@example.com")
    );
    assert!(said().contains(&grant), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_config", &alice, "set", "apple-m6-mini-12c", "26.7.4"]);
    assert_eq!(
        (r.code, r.out.trim()),
        (1, "refused browser_config_bad Mac mini (2026) · Apple M6 装不了 macOS 26.7.4：它最早的是 macOS 27.0.0"),
        "{}",
        r.err
    );
    relay::join_gap();
    // 用那台 Mac 的真实硬件（过验证）：不带系统，同意的范围是 set:host:-
    let r = g.run(&["manage", &pid, "browser_config", &alice, "set", "host"]);
    assert_eq!(r.code, 2, "{} {}", r.out, r.err);
    assert_eq!(
        r.out.trim(),
        "consent browser_config\t指定 alice(alice) 的浏览器\t把 alice(alice) 的浏览器换成 真实硬件 吗？\t\
         现在是 MacBook Air (13-inch, 2025) · Apple M4 · 10 核 · 8 核 GPU · macOS 15.8.4。网站会当成换了一台电脑，可能要重新验证登录；Cookie、书签这些不动。\
         改的是「书房组」给它定的那一份：拿到这个账号的每台 Mac 下次打开它时都换上"
    );
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_config", &alice, "set", "host", "--granted"]);
    assert_eq!(
        (r.code, r.out.trim()),
        (0, "done alice(alice) 的浏览器定成了 真实硬件（每台 Mac 用自己的），下次打开时换上"),
        "{}",
        r.err
    );
    let grant = format!(
        "browser config set alice(alice@example.com) --model host |grant=browser_config:{}:set:host:- |",
        crate::sandbox::ident("alice@example.com")
    );
    assert!(said().contains(&grant), "{}", said());
    relay::join_gap();
    // 跟不跟着自动更新内核：不用同意，做完说 cca 说的那句；用 Google Chrome 的照 cca 说的回
    let r = g.run(&["manage", &pid, "browser_kernel", &alice, "off"]);
    assert_eq!(
        (r.code, r.out.trim()),
        (0, "done alice(alice) 的浏览器停在 CCA-Chromium 159.0.8154.108-cca.3，不跟着自动更新"),
        "{}",
        r.err
    );
    assert!(said().contains("browser kernel auto off alice(alice@example.com) |grant= |"), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_kernel", &bob, "on"]);
    assert_eq!((r.code, r.out.trim()), (1, "refused browser_config_none bob 用的是 Google Chrome，它由 Google 更新"), "{}", r.err);
    relay::join_gap();
    // 和云端自动同步、现在就同步（一个账号的，或者看得到的一起）、一键备份：不用同意，做完说 cca 说的那句；几个账号一起的，那台机器只做这台手机看得到的那几个
    let r = g.run(&["manage", &pid, "browser_sync", &alice, "off"]);
    assert!(r.code == 0 && r.out.starts_with("done alice(alice) 的浏览器在这台 Mac 上不自动同步："), "{} {}", r.out, r.err);
    assert!(said().contains("browser sync off alice(alice@example.com) |grant= |"), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_sync", "on"]);
    assert!(r.code == 1 && r.out.starts_with("refused browser_no_cloud 没有存得了云端的账号："), "{} {}", r.out, r.err);
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_backup_all"]);
    assert_eq!((r.code, r.out.trim()), (0, "done 备份好了 2 个账号的浏览器，1 个在云端也有了"), "{}", r.err);
    assert!(said().contains("browser backup --all claude:alice(alice@example.com) codex:bob@example.com |grant= |"), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_sync_now"]);
    assert_eq!((r.code, r.out.trim()), (0, "done 2 个账号的浏览器和云端同步好了"), "{}", r.err);
    assert!(
        said().contains("browser sync now --all claude:alice(alice@example.com) codex:bob@example.com |grant= |"),
        "{}",
        said()
    );
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_sync_now", &alice]);
    assert_eq!((r.code, r.out.trim()), (0, "done alice(alice)：存到云端了（3 条 Cookie，1.2 KB）"), "{}", r.err);
    assert!(said().contains("browser sync now alice(alice@example.com) |grant= |"), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "browser_sync_now", &bob]);
    assert!(r.code == 1 && r.out.starts_with("refused browser_sync_part 没同步成。bob："), "{} {}", r.out, r.err);
    relay::join_gap();
    let r = g.run(&["manage", &pid, "rename", &alice, "locked"]);
    assert_eq!((r.code, r.out.trim()), (1, "refused alias_locked alice(alice) 的别名是 Team 定的"), "{}", r.err);
    relay::join_gap();
    // 状态栏里的本次金额：那台机器运行 cca cost line on，做完说 cca 说的那句
    let r = g.run(&["manage", &pid, "cost_line", "on"]);
    assert_eq!(
        (r.code, r.out.trim()),
        (0, "done 已打开：之后启动的会话在状态栏里显示本次金额、上下文和额度（你自己配了状态栏的不加；开着的会话不变）"),
        "{}",
        r.err
    );
    assert!(said().contains("cost line on |grant= |"), "{}", said());
    relay::join_gap();
    // 普通屏幕、局域网直连：那台机器运行 cca remote inline on、cca remote lan off，做完说 cca 说的那句
    let r = g.run(&["manage", &pid, "inline", "on"]);
    assert_eq!((r.code, r.out.trim()), (0, "done 之后在终端里启动的会话也用普通屏幕"), "{}", r.err);
    assert!(said().contains("remote inline on |grant= |"), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "lan", "off"]);
    assert_eq!((r.code, r.out.trim()), (0, "done 已关闭局域网直连"), "{}", r.err);
    assert!(said().contains("remote lan off |grant= |"), "{}", said());
    relay::join_gap();
    // 自动审查的等效模型：那台机器运行 cca cost review 那个模型，做完说 cca 说的那句
    let r = g.run(&["manage", &pid, "cost_review", "gpt-6-astra"]);
    assert_eq!(
        (r.code, r.out.trim()),
        (0, "done 已改成按 gpt-6-astra 的价格折算；正在后台从头重新统计一遍，统计完金额照新的算"),
        "{}",
        r.err
    );
    assert!(said().contains("cost review gpt-6-astra |grant= |"), "{}", said());
    relay::join_gap();
    // 时区跟出口：那台机器运行 cca [codex] tz 账号 on|off（按账号的编号找回是哪个工具的哪个账号）
    let r = g.run(&["manage", &pid, "exit_tz", &alice, "off"]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    assert!(said().contains("tz alice(alice@example.com) off |grant= |"), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "exit_tz", &bob, "on"]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    assert!(said().contains("codex tz bob@example.com on |grant= |"), "{}", said());
    relay::join_gap();
    // 模型检测：那台机器运行 cca [codex] fingerprint 账号 --json（真的要几分钟，先回 pending；假的 cca 马上做完）
    let r = g.run(&["manage", &pid, "fingerprint", &alice]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    assert!(said().contains("fingerprint alice(alice@example.com) --json |grant= |"), "{}", said());
    relay::join_gap();
    // 模型检测的阈值：那台机器运行 cca [codex|agy] fingerprint threshold 百分比，做完说 cca 说的那句
    let r = g.run(&["manage", &pid, "fp_threshold", "codex", "70"]);
    assert_eq!(
        (r.code, r.out.trim()),
        (0, "done 已改好：ChatGPT 的回答像要的模型的比例不到 70% 算疑似降智，已有的结果也照这个说"),
        "{}",
        r.err
    );
    assert!(said().contains("codex fingerprint threshold 70 |grant= |"), "{}", said());
    relay::join_gap();
    // 会话限制：那台机器运行 cca session-limits 项 数，做完说 cca 说的那句
    let r = g.run(&["manage", &pid, "session_limit", "claude_max", "3"]);
    assert_eq!((r.code, r.out.trim()), (0, "done 已改好：Claude 单账号同时运行的会话最多 3 个"), "{}", r.err);
    assert!(said().contains("session-limits claude_max 3 |grant= |"), "{}", said());
    relay::join_gap();
    // 账号风控查哪种工具的账号：那台机器运行 cca risk set 工具 on|off；不认得的工具手机不发
    let r = g.run(&["manage", &pid, "risk_set", "codex", "on"]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    assert!(said().contains("risk set codex on |grant= |"), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "risk_set", "claude", "off"]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    assert!(said().contains("risk set claude off |grant= |"), "{}", said());
    relay::join_gap();
    // 触发 SafeGuard 以后提不提醒：那台机器运行 cca risk set safeguard on|off
    let r = g.run(&["manage", &pid, "risk_set", "safeguard", "off"]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    assert!(said().contains("risk set safeguard off |grant= |"), "{}", said());
    relay::join_gap();
    // 并行评审请哪个账号：那台机器运行 cca reviewer 工具:账号目录名（按账号的编号找回），做完说 cca 说的那句（邮箱去掉）；Claude 账号是被评审的
    let r = g.run(&["manage", &pid, "reviewer", &bob]);
    assert_eq!(
        (r.code, r.out.trim()),
        (
            0,
            "done Claude Code 的会话由 ChatGPT（bob）评审，用 gpt-6.3-astra · xhigh · Fast。启动时打开了的会话才评审（终端里是 cca --review）：每一轮的对话会发给 OpenAI，用这个账号的额度"
        ),
        "{}",
        r.err
    );
    let who = format!("reviewer codex:{}", crate::sandbox::ident("bob@example.com"));
    assert!(said().contains(&format!("{who} |grant= |")), "{}", said());
    relay::join_gap();
    // 换评审用的思考强度：同一条命令后面带着那一项；改回默认的是 default
    let r = g.run(&["manage", &pid, "reviewer", &bob, "--effort", "high"]);
    assert_eq!((r.code, r.out.trim()), (0, "done 评审改用 gpt-6.3-astra · high · Fast：正在评审的会话从下一次起用它"), "{}", r.err);
    assert!(said().contains(&format!("{who} --effort high |grant= |")), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "reviewer", &bob, "--fast", "default"]);
    assert_eq!(r.code, 0, "{} {}", r.out, r.err);
    assert!(said().contains(&format!("{who} --fast default |grant= |")), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "reviewer", &alice]);
    assert_eq!((r.code, r.out.trim()), (1, "refused unsupported 这个账号做不了这一项"), "{}", r.err);
    relay::join_gap();
    let r = g.run(&["manage", &pid, "reviewer", "off"]);
    assert_eq!((r.code, r.out.trim()), (0, "done Claude Code 的会话不请评审了：正在评审的会话也停下"), "{}", r.err);
    assert!(said().contains("reviewer off |grant= |"), "{}", said());
    relay::join_gap();
    // 关掉远程管理（远程启动还开着，启动器照旧在）：说明里没有 m，不做
    a.ok(&["remote-allow", &pid, "manage", "off"]);
    let _ = wait_for("说明里没有 m 了", secs(30), || {
        g.rows().into_iter().find(|r| r["launcher"].as_obj().is_some() && r["launcher"]["m"].as_bool() == Some(false))
    });
    let r = g.run(&["manage", &pid, "cost"]);
    assert!(r.code == 1 && r.out.starts_with("refused denied "), "{} {}", r.out, r.err);
    assert!(!said().contains("cost sync"), "{}", said());
    a.ok(&["remote-allow", &pid, "view"]);
    assert_eq!(l.wait(secs(20)), 0);
}

/// 定时任务（docs/dev/schedule.md「手机上」）：能远程管理的手机看得到有哪些、哪些现成的，加、改、打开、现在就跑另要电脑允许它远程启动（box 那一头是
/// [`PlanOut`]）。手机照会话模板加一个、改、关掉、现在就跑，看得到它说了什么、改了几个文件；改的在单独的分支里，在手机上合并，不要的先同意
pub fn a_phone_plans_tasks(t: &mut Ctx, phone: &Phone) {
    let (fx, mut a) = guest_fx(t);
    let g = Guest::new(&fx, phone, phone.name);
    let pid = pair(&a, &g).0.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    let out = PlanOut::new(&mut a);
    let (tpl, work) = (out.tid.clone(), out.work.clone());
    let git = |args: &[&str]| out.git(args);
    a.ok(&["remote-allow", &pid, "manage", "on"]);
    relay::publish(&a);
    let row = wait_for("手机看到 box 放上来的", secs(30), || {
        g.rows().into_iter().find(|r| r["pid"].str() == pid && r.get("sid").is_none() && r["status"].as_obj().is_some())
    });
    assert_eq!(row["status"]["schedule"], Value::Bool(true), "{row}");
    let mut l = Popen::spawn(relay::quick_joins(&mut relay::helper_cmd(&a, &["remote-launcher", "serve"])));
    let launcher = |launch: bool| {
        wait_for("手机看到启动器", secs(30), || {
            g.rows().into_iter().find(|r| r["launcher"].as_obj().is_some() && r["launcher"]["launch"].as_bool() == Some(launch))
        })
    };
    launcher(false);
    let ask = |args: &[&str]| {
        let r = g.run(&[&["schedule", &pid], args].concat());
        relay::join_gap();
        r
    };
    let got = |head: &str, args: &[&str]| {
        let r = ask(args);
        let line = r.out.trim().strip_prefix(head).unwrap_or_else(|| panic!("{args:?}：{} {}", r.out, r.err));
        relay::parsed(line)
    };
    let done = |args: &[&str]| got("done ", args);

    // 还没允许远程启动：看得到（现成的任务也给），加不了
    let all = done(&["list"]);
    let doc = &all["schedule"];
    assert_eq!(relay::cols(doc, &["can_add", "more", "tasks", "runs"]), list![false, 0, list![], list![]], "{doc}");
    assert!(
        doc["presets"].list().len() >= 10 && doc["presets"].list().iter().all(|p| !p["prompts"]["claude"].str().is_empty()),
        "{doc}"
    );
    let own = "@write notes/a.txt 甲乙\n@reply 整理好了：多了一份笔记";
    let add = ["add", "--template", &tpl, "--name", "整理", "--prompt", own, "--at", "03:10", "--days", "1,3"];
    let r = ask(&add);
    assert!(r.code == 1 && r.out.starts_with("refused no_launch "), "{} {}", r.out, r.err);

    // 允许了：加一个（在哪台手机上加的记着），会用哪个账号说得出来；没变的不再给一遍
    a.ok(&["remote-allow", &pid, "launch", "on"]);
    launcher(true);
    let all = done(&add);
    assert!(all["text"].str().contains("「整理」"), "{all}");
    let doc = &all["schedule"];
    let task = relay::only(&doc["tasks"]);
    assert_eq!(
        relay::cols(
            task,
            &[
                "name",
                "prompt",
                "template",
                "template_name",
                "tool",
                "dir",
                "days",
                "times",
                "weeks",
                "fixed",
                "branch",
                "on",
                "by",
                "problem"
            ]
        ),
        list![
            "整理",
            own,
            &tpl,
            "改代码",
            "claude",
            "~/work",
            list![1, 3],
            list!["03:10"],
            1,
            false,
            true,
            true,
            phone.name,
            Value::Null
        ],
        "{task}"
    );
    assert!(doc["can_add"].bool() && task["next"].f64() > fleet::now() && task["pick"]["name"].str() == "alice", "{doc}");
    let id = task["id"].str().to_string();
    let r = ask(&["list", "--have", doc["digest"].str()]);
    assert_eq!((r.code, r.out.trim()), (0, "same"), "{}", r.err);
    let who = got("picked ", &["pick", &tpl]);
    let first = &who["accounts"].list()[0];
    assert_eq!(relay::cols(first, &["name", "usable", "hidden"]), list!["alice", true, false], "{who}");
    // 重新查额度时才发现登录失效了的：手机上照那条 cca 说的，不照记着的额度说成能用
    let said = a.ok(&["remote-schedule", "pick", &tpl, "--json"]);
    let gone = said.replacen(r#""usable": true, "code": """#, r#""usable": false, "code": "login""#, 1);
    assert_ne!(said, gone, "{said}");
    fsx::write(a.home.join("pick.json"), &gone);
    let who = got("picked ", &["pick", &tpl]);
    assert_eq!(relay::cols(&who["accounts"].list()[0], &["name", "usable", "code"]), list!["alice", false, "login"], "{who}");
    assert!(who["none"].str().contains("没有能用的账号"), "{who}");
    std::fs::remove_file(a.home.join("pick.json")).unwrap();

    // 改、关掉：只动说到的
    let all = done(&["edit", &id, "--name", "每周整理", "--at", "04:00,12:30", "--days", "7", "--weeks", "2"]);
    let task = relay::only(&all["schedule"]["tasks"]).clone();
    assert_eq!(
        relay::cols(&task, &["id", "name", "prompt", "days", "times", "weeks"]),
        list![&id, "每周整理", own, list![7], list!["04:00", "12:30"], 2],
        "{all}"
    );
    let all = done(&["off", &id]);
    let task = relay::only(&all["schedule"]["tasks"]).clone();
    assert!(!task["on"].bool() && task["next"].is_null(), "{all}");
    let r = ask(&["on", "00000000"]);
    assert!(r.code == 1 && r.out.starts_with("refused no_task "), "{} {}", r.out, r.err);

    // 现在就跑（关着的也行）：做完了看得到它说的、改了几个文件；交给它的话、怎么续接在「这一次的全部」里
    let once = || {
        let all = done(&["run", &id]);
        let run = all["started"].str().to_string();
        assert!(run.len() == 16 && all["schedule"]["runs"].list().iter().any(|r| r["id"].str() == run), "{all}");
        // 等它收场看 box 上记的（手机一直问的话服务器要限流），再从手机上看一遍
        let (at, end) = (a.cca.join("remote/schedule/runs").join(format!("{run}.json")), Instant::now() + secs(60));
        loop {
            let r = fsx::read_json(&at);
            if !r["over"].is_null() {
                break;
            }
            let agents = fsx::try_read_text(a.home.join("agent.log")).unwrap_or_default();
            assert!(Instant::now() < end, "这一次没收场：{r}\n起过的：{agents}");
            std::thread::sleep(Duration::from_millis(200));
        }
        let r = got("run ", &["log", &run]);
        (run, r)
    };
    let (run, r) = once();
    assert_eq!(
        relay::cols(
            &r,
            &["state", "name", "manual", "account_name", "files", "decide", "fate", "said", "prompt", "hidden", "more"]
        ),
        list!["done", "每周整理", true, "alice", 1, true, Value::Null, "整理好了：多了一份笔记", own, false, false],
        "{r}"
    );
    assert!(r["branch"].str().starts_with("cca-schedule/") && r["onto"].str() == "main" && r["dir"].str() == "~/work", "{r}");
    assert!(r["sid"].is_null() && r["resume"].list().len() == 2 && !work.join("notes").exists(), "{r}");
    let all = done(&["merge", &run]);
    assert!(all["text"].str().contains("main"), "{all}");
    assert_eq!(relay::only(&all["schedule"]["runs"])["fate"].str(), "merged", "{all}");
    assert_eq!(fsx::read_text(work.join("notes/a.txt")), "甲乙\n");

    // 再跑一次、不要了：先同意（那台电脑上的 cca 问的那几句）
    done(&["edit", &id, "--prompt", "@write notes/b.txt 丙\n@reply 又多了一份"]);
    let (run, r) = once();
    assert_eq!((r["said"].str(), r["files"].i64()), ("又多了一份", 1), "{r}");
    let r = ask(&["drop", &run]);
    assert!(r.code == 2 && r.out.starts_with("consent 不要这次的改动\t删掉这一次的改动吗？\t"), "{} {}", r.out, r.err);
    let all = done(&["drop", &run, "--granted"]);
    let gone = all["schedule"]["runs"].list().iter().find(|r| r["id"].str() == run).cloned().unwrap_or(Value::Null);
    assert_eq!((gone["fate"].str(), gone["decide"].bool(), work.join("notes/b.txt").exists()), ("dropped", false, false), "{all}");

    // 删掉任务：运行记录一起删，没合并的分支留在电脑上（手机上只说有几个）；关掉远程管理以后看都看不了
    done(&["edit", &id, "--prompt", "@write notes/c.txt 丁\n@reply 还没看过的"]);
    let (_, r) = once();
    let branch = r["branch"].str();
    let all = done(&["rm", &id]);
    let said = all["text"].str();
    assert!(said.contains("还没合并的分支还在那台电脑上：1 个") && !said.contains("cca-schedule/"), "{all}");
    assert!(git(&["branch", "--list", branch]).contains(branch), "{branch}");
    let doc = &all["schedule"];
    assert!(doc["tasks"].list().is_empty() && doc["runs"].list().is_empty(), "{} {}", doc["tasks"], doc["runs"]);
    a.ok(&["remote-allow", &pid, "manage", "off"]);
    wait_for("说明里没有 m 了", secs(30), || {
        g.rows().into_iter().find(|r| r["launcher"].as_obj().is_some() && r["launcher"]["m"].as_bool() == Some(false))
    });
    let r = ask(&["list"]);
    assert!(r.code == 1 && r.out.starts_with("refused denied "), "{} {}", r.out, r.err);
    a.ok(&["remote-allow", &pid, "view"]);
    assert_eq!(l.wait(secs(20)), 0);
}

/// 远程管理里 Team 的那几样（都从账号的状态里看，照它说的来改）：恢复 Team 给的默认别名（一个账号的、一起的），Team 不再分配的账号
/// （移出、保留、删除先问），代理中转；多账号协作的看板、判别器的偏好表
pub fn a_phone_manages_team_things(t: &mut Ctx, phone: &Phone) {
    let Managed { fx, a, t2, g, pid, l: _l, alice, bob } = managed(t, phone);
    let pins = [fx.pin.as_str()];
    let mlog = a.home.join("manage.log");
    let said = || fsx::try_read_text(&mlog).unwrap_or_default();
    // 恢复默认别名：账号的状态里带着能改回哪几个 Team 给的别名（能远程管理的手机才有，Team 是按配对算的编号），手机说改回哪一个，
    // 那台机器运行 cca rename --team 那个 Team 的编号；不是给了它别名的 Team 的编号：alias_no_team
    relay::publish(&a);
    let row = wait_for("账号的状态里有 team_aliases", secs(30), || {
        g.rows().into_iter().find(|r| {
            r["pid"].str() == pid
                && r.get("sid").is_none()
                && r["status"]["accounts"].list().iter().any(|x| !x["team_aliases"].list().is_empty())
        })
    });
    let st = &row["status"];
    let acct = st["accounts"].list().iter().find(|x| x["id"].str() == alice).unwrap_or_else(|| panic!("没有 alice：{st}"));
    // 模型检测：没检测过（fp 是 null）；能远程管理的手机知道能不能请电脑检测（fp_can）
    assert!(acct["fp"].is_null() && acct["fp_can"].as_bool().is_some(), "{acct}");
    // 账号浏览器的资料（能远程管理的手机才有）：macOS 上的官方账号才能备份，还没打开过、没有备份；Linux 上的电脑没有这一项
    let b = &acct["browser"];
    if cfg!(target_os = "macos") {
        assert!(
            b["id"].is_null() && b["used"].as_bool() == Some(false) && b["keep"].i64() == 5 && b["backups"].list().is_empty(),
            "{acct}"
        );
        // 还差哪一步（这里没装 Google Chrome，它的 Team 没激活过浏览器服务：要请管理员给它启用）；没有网站看到的是什么样的电脑
        assert_eq!((b["need"].str(), b["chrome"].as_bool()), ("slot", Some(false)), "{acct}");
        assert!(b["hw"].is_null() && b["cfg"].is_null() && b["rev"].is_null() && b["own"].as_bool() == Some(false), "{acct}");
        // 没启用独立浏览器：没有能指定的机型和系统、没有内核；没有账号能指定，能选的那一份也不给
        assert!(b["pick"].is_null() && b["ker"].is_null() && st["browser_macs"].is_null(), "{acct}");
        // 存不了云端：没有自动同步；那台电脑能一键备份（browser_all：手机照它给「所有账号的浏览器」那一页），备份、同步分开（browser_now），
        // 能只同步一个账号（browser_now_one）
        let flags = ["browser_all", "browser_now", "browser_now_one"].map(|k| st[k].as_bool());
        assert!(b["sync"].is_null() && flags == [Some(true); 3], "{st}");
        // Team 给的、这台电脑是加入的（不是建 Team 的设备）：「全部备份」不备份它，只同步（owner 是 false）
        assert_eq!(b["owner"].as_bool(), Some(false), "{acct}");
    } else {
        let flags = ["browser_all", "browser_now", "browser_now_one"].map(|k| st[k].as_bool());
        assert!(b.is_null() && flags == [Some(false); 3], "{st}");
    }
    // 这个 Team 没激活过浏览器服务：没有档位
    assert!(st["team"].as_obj().is_some() && st["team"]["plan"].is_null(), "{st}");
    // 这台电脑上的 cca 能开多账号协作（swarm：手机的「⋯」里放「判别器…」）
    assert_eq!(st["swarm"].f64(), 1.0, "{st}");
    let tas = acct["team_aliases"].list();
    let got: Vec<Value> = tas.iter().map(|x| relay::cols(x, &["name", "alias", "same", "locked"])).collect();
    assert_eq!(got, vec![list!["测试组", "测试-1", false, false], list!["设计组", "设计-1", false, false]], "{acct}");
    assert!(tas.iter().all(|x| x["id"].str().len() == 16), "{acct}");
    assert!(!st.compact().contains(&fx.team.id) && !st.compact().contains(&t2.id), "不给 Team 的编号：{st}");
    let r = g.run(&["manage", &pid, "team_alias", &alice, tas[1]["id"].str()]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    assert!(said().contains(&format!("rename alice(alice@example.com) --team {} |", t2.id)), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "team_alias", &alice, "0123456789abcdef"]);
    assert!(r.code == 1 && r.out.starts_with("refused alias_no_team "), "{} {}", r.out, r.err);
    relay::join_gap();
    // 一起恢复默认别名（这台手机看得到的账号）：有账号在几个 Team 里时手机说优先哪个，那台机器运行 cca team reset-aliases 那个 Team
    // --hub 这台服务器；cca 列出的要改的那张单子手机照它问（consent alias_reset，带着单子的编号），同意了带着编号再来才改，做完说 cca 说的那句
    let r = g.run(&["manage", &pid, "team_alias_all"]);
    assert!(r.code == 1 && r.out.starts_with("refused changed "), "没说优先哪个：{} {}", r.out, r.err);
    relay::join_gap();
    let r = g.run(&["manage", &pid, "team_alias_all", "--team", tas[1]["id"].str()]);
    assert_eq!(
        (r.code, r.out.trim()),
        (
            2,
            "consent alias_reset\t恢复默认别名\t把这 1 个账号的别名改回 Team 给的？\t要改的：Claude 账号 alice（alice） → 设计-1。以后跟着 Team 改别名；登录、资料和端口都不变。\t0123456789abcdef"
        ),
        "{}",
        r.err
    );
    let run = format!("team reset-aliases {} --hub {} |grant=", t2.id, fx.team.id);
    assert!(said().contains(&format!("{run} |")), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "team_alias_all", "--team", tas[1]["id"].str(), "--scope", "0123456789abcdef"]);
    assert_eq!(
        (r.code, r.out.trim()),
        (0, "done 1 个账号的别名改回了 Team 给的，以后跟着 Team 改：登录、资料和端口都不变；有 1 个账号这次没改：ChatGPT 账号 客厅-1（dave）：「书房-1」已经是 书房-1（eve） 的别名"),
        "{}",
        r.err
    );
    assert!(said().contains(&format!("{run}alias_reset:0123456789abcdef |")), "{}", said());
    relay::join_gap();
    // Team 不再给、那台机器本来就有、还没定删除还是保留的账号（快照里账号的 team_dropped；这里直接写进 Codex 的 bob 的状态，哪个 Team 都没给它）：
    // 账号的状态里带着 dropped（能远程管理的手机才有：Team 是按配对算的编号、名字，del 说这台机器能删除），手机说删除 / 保留 / 移出账号列表（3.9.17 以前
    // 的电脑只能这样），那台机器运行 cca team dropped delete|keep|park 工具:邮箱
    let bob_dir = crate::sandbox::ident("bob@example.com");
    a.config_edit(|c| {
        let rec = obj! { &bob_dir => obj! { "team" => fx.team.id.as_str(), "name" => "测试组" } };
        match c.get_mut("codex").and_then(|x| x.as_obj_mut()) {
            Some(cx) => {
                cx.insert("team_dropped", rec);
            }
            None => {
                c.insert("codex", obj! { "team_dropped" => rec });
            }
        }
    });
    relay::publish(&a);
    let row = wait_for("账号的状态里有 dropped", secs(30), || {
        g.rows().into_iter().find(|r| {
            r["pid"].str() == pid
                && r.get("sid").is_none()
                && r["status"]["accounts"].list().iter().any(|x| x["dropped"].as_obj().is_some())
        })
    });
    let st = &row["status"];
    let dropped: Vec<&Value> = st["accounts"].list().iter().filter(|x| x["dropped"].as_obj().is_some()).collect();
    assert_eq!(dropped.len(), 1, "只有 bob：{st}");
    assert_eq!(dropped[0]["id"].str(), bob, "{st}");
    assert_eq!(
        (dropped[0]["dropped"]["name"].str(), dropped[0]["dropped"]["id"].str().len(), dropped[0]["dropped"]["del"].as_bool()),
        ("测试组", 16, Some(true)),
        "{st}"
    );
    assert!(!st.compact().contains(&fx.team.id), "不给 Team 的编号：{st}");
    let r = g.run(&["manage", &pid, "team_park", &bob]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    assert!(said().contains("team dropped park codex:bob@example.com |grant= |"), "{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "team_keep", &bob]);
    assert_eq!((r.code, r.out.trim()), (0, "done"), "{}", r.err);
    assert!(said().contains("team dropped keep codex:bob@example.com |grant= |"), "{}", said());
    relay::join_gap();
    // 删除：和重置额度一样先问（那台机器上的 cca 问的几句，邮箱去掉；默认不删），手机上同意了再来：启动器自己带上这个账号的同意，做完说删了哪个
    let r = g.run(&["manage", &pid, "team_rm", &bob]);
    assert_eq!(r.code, 2, "{} {}", r.out, r.err);
    assert_eq!(
        r.out.trim(),
        "consent dropped_delete\t删除账号\t删除 ChatGPT 账号 bob？\t会退出登录，删除它的登录凭证、浏览器资料等账号专属的数据；共享的会话、记忆和设置不受影响。以后 Team 再分配时需要重新登录。"
    );
    assert!(!said().contains("|grant=dropped_delete"), "没同意不带同意：{}", said());
    relay::join_gap();
    let r = g.run(&["manage", &pid, "team_rm", &bob, "--granted"]);
    assert_eq!((r.code, r.out.trim()), (0, "done 已删除 ChatGPT 账号 bob"), "{}", r.err);
    let grant = format!("team dropped delete codex:bob@example.com |grant=dropped_delete:{bob_dir} |");
    assert!(said().contains(&grant), "{}", said());
    relay::join_gap();
    // 代理中转（docs/dev/relay.md）：这个配对所在的 Team 定了的，账号的状态里每一边一项（这台机器走内置代理），说是哪个中转用它的代号；那台机器运行
    // cca relay，照 cca 说的回：换好了、没测成的原因、测出来的延迟；要重载路由器的只记下（到电脑上同步）；没有这个代号的是 relay_gone
    let hops = list![obj! { "name" => "HK-A", "kind" => "proxy" }, obj! { "name" => "SG-CF", "kind" => "cf" }];
    let over = obj! { "relay" => obj! { "nodes" => hops, "via" => list!["US-A"] } };
    a.set_doc(&fx.team, &fx.team.doc(&fx.url(), &pins, &over));
    a.config_edit(|c| {
        c.insert("local", obj! { "client" => "builtin" });
    });
    relay::publish(&a);
    let row = wait_for("账号的状态里有代理中转", secs(30), || {
        g.rows().into_iter().find(|r| r["pid"].str() == pid && r.get("sid").is_none() && !r["status"]["relay"].list().is_empty())
    });
    let rl = relay::only(&row["status"]["relay"]);
    let cf = rl["relays"][1][0].str().to_string();
    assert_eq!(
        (rl["w"].str(), rl["use"].clone(), rl["nodes"].clone(), rl["count"].f64(), rl["wait"].as_bool()),
        ("local", rl["relays"][0][0].clone(), list!["US-A"], 1.0, Some(false)),
        "{rl}"
    );
    assert_eq!(
        (rl["relays"][1][1].str(), rl["relays"][1][2].as_bool(), rl["relays"][1][3].f64()),
        ("SG-CF", Some(true), 0.0),
        "{rl}"
    );
    let tail = |place: &str| format!(" --team {} --{place} |grant= |", fx.team.id);
    for (args, want, ran) in [
        (vec!["relay", "local", &cf], "done 「测试组」的账号经 SG-CF 连（内置代理）", format!("relay use SG-CF{}", tail("local"))),
        (vec!["relay", "router", "direct"], "done", format!("relay use direct{}", tail("router"))),
        (
            vec!["relay_prefer", "local"],
            "done 几个 Team 都有的节点优先用「测试组」的中转（内置代理）",
            format!("relay prefer{}", tail("local")),
        ),
        (
            vec!["relay_ip", "router", &cf, "192.0.2.1", "192.0.2.2"],
            "done 已记下，路由器下次同步以后生效：同步要重载路由器上的 Clash，请在电脑上操作",
            format!("relay ip SG-CF 192.0.2.1 192.0.2.2{}", tail("router")),
        ),
        (
            vec!["relay_test", "local"],
            "done 中转的延迟：HK-A 182 毫秒，SG-CF 90 毫秒，网络直连 连不上；节点的延迟（经 SG-CF）：US-A 240 毫秒",
            format!("relay test{}", tail("local")),
        ),
    ] {
        relay::join_gap();
        let argv: Vec<&str> = ["manage", &pid].into_iter().chain(args).collect();
        let r = g.run(&argv);
        assert_eq!((r.code, r.out.trim()), (0, want), "{argv:?}：{}", r.err);
        assert!(said().contains(&ran), "{ran}：{}", said());
    }
    relay::join_gap();
    let r = g.run(&["manage", &pid, "relay_speed", "local", &cf]);
    assert!(r.code == 1 && r.out.starts_with("refused relay_speed Cloudflare 的地址一个都连不上"), "{} {}", r.out, r.err);
    relay::join_gap();
    let r = g.run(&["manage", &pid, "relay", "local", "000000"]);
    assert!(r.code == 1 && r.out.starts_with("refused relay_gone "), "{} {}", r.out, r.err);
    relay::join_gap();
    // 多账号协作（docs/dev/swarm.md「共享看板和判别器」）：看板、判别器的偏好表启动器自己答，不起 cca。偏好表：回到默认的那一份（改代码先
    // Claude Code 的 Fable、Opus，纯文字先 Antigravity 的 Gemini 4 Carbon，别的不排先后）；改一类，回话是改完的那一份，写进那台机器的
    // ~/.cca/swarm-route.json
    let reply = |r: &Done, head: &str| -> Value {
        assert_eq!(r.code, 0, "{} {}", r.out, r.err);
        let line = r.out.trim().strip_prefix(head).unwrap_or_else(|| panic!("不是 {head}：{}", r.out));
        json::parse(line).unwrap_or_else(|e| panic!("{head}不是 JSON（{e:?}）：{line}"))
    };
    let models = |t: &Value, k: &str| -> Vec<String> {
        let kind = t["kinds"].list().iter().find(|x| x["kind"].str() == k).unwrap_or_else(|| panic!("没有 {k}：{t}"));
        kind["models"].list().iter().map(|m| m.str().to_string()).collect()
    };
    let t0 = reply(&g.run(&["swarm", &pid, "route", "--reset"]), "route ");
    let kinds: Vec<&str> = t0["kinds"].list().iter().map(|x| x["kind"].str()).collect();
    assert_eq!(kinds, ["code", "review", "text", "research", "vision", "reason"], "{t0}");
    assert_eq!(
        (t0["custom"].as_bool(), models(&t0, "code"), models(&t0, "text"), models(&t0, "review").len()),
        (Some(false), vec!["claude:fable".to_string(), "claude:opus".into()], vec!["agy:gemini-4-carbon".to_string()], 0),
        "{t0}"
    );
    assert_eq!(t0["default_since"].str().len(), 10, "{t0}");
    let first = |tool: &str| {
        let c = t0["choices"].list().iter().find(|c| c["tool"].str() == tool).unwrap_or_else(|| panic!("没有 {tool} 的模型：{t0}"));
        format!("{tool}:{}", c["model"].str())
    };
    // 「只读代码」那一类：先 Codex 的头一个模型，再 Claude Code 的头一个
    let want = vec![first("codex"), first("claude")];
    relay::join_gap();
    let t1 = reply(&g.run(&["swarm", &pid, "route", "--set", "review", &want.join(",")]), "route ");
    assert_eq!(
        (t1["custom"].as_bool(), models(&t1, "review"), models(&t1, "code")),
        (Some(true), want.clone(), models(&t0, "code")),
        "{t1}"
    );
    let saved = fsx::read_text(a.cca.join("swarm-route.json"));
    assert!(saved.contains("\"review\"") && saved.contains(&want[0]), "{saved}");
    // 写错的（没有这一类、不是「工具:模型」）手机上就拦下（bad_ask），不接进启动器；那台机器上的偏好表不动
    for bad in [["poetry", want[0].as_str()], ["text", "gpt-6.2-sol"]] {
        let r = g.run(&["swarm", &pid, "route", "--set", bad[0], bad[1]]);
        assert_eq!((r.code, r.out.trim()), (1, "fail bad_ask"), "{bad:?}：{}", r.err);
    }
    assert_eq!(fsx::read_text(a.cca.join("swarm-route.json")), saved);
    relay::join_gap();
    // 看板：只给这个配对看得到的领队的（领队的账号的会话走这台服务器；按账号的身份认：上面改过 alice 的别名，记录里的还是原来的键）。
    // 在那台机器上放两次协作的记录：alice 当领队的那一次有三条（第 2 条另存了全文），zed（不在账号表里）当领队的那一次手机看不到
    let (at, dir) = (fleet::now() - 600.0, text(&relay::work(&a)));
    let put = |id: &str, lead: &str, lines: &[Value]| {
        let d = a.cca.join("swarm").join(id);
        let rec = obj! {
            "v" => 1, "id" => id, "dir" => dir.as_str(), "repo" => "", "base" => "", "allow" => list![], "max" => 3, "since" => at,
            "lead" => obj! { "tool" => "claude", "key" => lead, "pid" => 0, "start" => 0 }
        };
        fsx::write_mode(d.join("swarm.json"), rec.compact(), 0o600);
        let body: String = lines.iter().map(|l| l.compact() + "\n").collect();
        fsx::write_mode(d.join("board.jsonl"), body, 0o600);
    };
    let (sw, other) = ("0123456789abcdef", "fedcba9876543210");
    let full = "摘要：登录接口加上了「记住我」\n\n改动：\n- api/login.ts\n- api/token.ts\n\n测试全过";
    put(
        sw,
        "alice(alice@example.com)",
        &[
            obj! { "n" => 1, "at" => at + 1.0, "by" => "lead", "tool" => "claude", "model" => "", "kind" => "task", "to" => "w1", "text" => "登录接口加上「记住我」" },
            obj! { "n" => 2, "at" => at + 60.0, "by" => "w1", "tool" => "codex", "model" => "gpt-6.2-sol", "kind" => "result", "to" => "", "text" => "做完了：摘要：登录接口加上了「记住我」", "full" => true },
            obj! { "n" => 3, "at" => at + 90.0, "by" => "lead", "tool" => "claude", "model" => "", "kind" => "post", "to" => "", "text" => "大家先别动 api/" },
        ],
    );
    fsx::write_mode(a.cca.join("swarm").join(sw).join("board").join("2.txt"), full, 0o600);
    put(
        other,
        "zed(zed@example.com)",
        &[
            obj! { "n" => 1, "at" => at, "by" => "lead", "tool" => "claude", "model" => "", "kind" => "post", "to" => "", "text" => "x" },
        ],
    );
    let b = reply(&g.run(&["swarm", &pid, "board", sw]), "board ");
    assert_eq!((b["latest"].f64(), b["more"].f64(), b["entries"].list().len()), (3.0, 0.0, 3), "{b}");
    let got: Vec<Value> =
        b["entries"].list().iter().map(|e| relay::cols(e, &["by", "kind", "to", "text", "full", "who"])).collect();
    assert_eq!(
        got,
        vec![
            list!["lead", "task", "w1", "登录接口加上「记住我」", false, "lead"],
            list!["w1", "result", "", "做完了：摘要：登录接口加上了「记住我」", true, "w1（Codex · gpt-6.2-sol）"],
            list!["lead", "post", "", "大家先别动 api/", false, "lead"],
        ],
        "{b}"
    );
    let ns: Vec<f64> = b["entries"].list().iter().map(|e| e["n"].f64()).collect();
    assert_eq!(ns, [1.0, 2.0, 3.0], "{b}");
    assert!((b["entries"].list()[1]["at"].f64() - (at + 60.0)).abs() < 0.01, "{b}");
    relay::join_gap();
    let e = reply(&g.run(&["swarm", &pid, "board", sw, "--entry", "2"]), "entry ");
    assert_eq!((e["n"].f64(), e["full_text"].str()), (2.0, full), "{e}");
    relay::join_gap();
    // 只要 #2 以后的（MANAGE 的 f）；看板上没有的那一条
    let b = reply(&g.run(&["swarm", &pid, "board", sw, "--since", "2"]), "board ");
    let ns: Vec<f64> = b["entries"].list().iter().map(|e| e["n"].f64()).collect();
    assert_eq!((b["latest"].f64(), ns), (3.0, vec![3.0]), "{b}");
    relay::join_gap();
    let r = g.run(&["swarm", &pid, "board", sw, "--entry", "9"]);
    assert!(r.code == 1 && r.out.starts_with("refused no_entry "), "{} {}", r.out, r.err);
    relay::join_gap();
    let r = g.run(&["swarm", &pid, "board", other]);
    assert!(r.code == 1 && r.out.starts_with("refused no_swarm "), "{} {}", r.out, r.err);
}

/// 推送：手机（ccaguest，和 App、通知扩展同一份协议核心）在服务器上登记推送令牌；box、mini 两台都和它配了对，mini 上的会话
/// 说一条通知，经服务器、推送网关（假的，kit::apnsfake）到推送服务（假的）；推送服务收到的那一份，手机拿每个配对的通知密钥试着解：
/// 解开的是 mini 的、说话的是那个会话。登记里说了只推哪几个会话（「已关闭的会话也推送」关着）：别的会话的不推，说了的照推。
/// 取消和 mini 的配对以后解不开了（通知扩展照推送里写的那句「有新的通知」说）
pub fn pushes_reach_the_phone(t: &mut Ctx, phone: &Phone) {
    let gw = Gateway::start(&t.tmp("cca-push-"), Knobs::default());
    let push = vec!["--push".to_string(), gw.url(), "--push-pin".to_string(), gw.pin.clone()];
    let fx = Base::with(t, true, move |_| push);
    let (a, b) = (fx.device("box"), fx.device("mini"));
    fx.machines(&[&a, &b]);
    let g = Guest::new(&fx, phone, phone.name);
    // 推送服务都回 200（最后两个字符定它回什么：kit::apnsfake 的 by_tail）
    let token = Gateway::token("aa");
    // 还没配对：没有服务器可登记
    assert_eq!(g.ok(&["push-set", &token, "sandbox"]), "");
    let pid_of = |out: &str| out.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    let pid_a = pid_of(&pair(&a, &g).0);
    let pid_b = pid_of(&pair(&b, &g).0);
    // 两台机器在同一台服务器上：登记一次
    let said = g.ok(&["push-set", &token, "sandbox"]);
    assert_eq!(said.trim(), format!("push {} ok", fx.url()), "{said}");
    let guests = remote(&fx.d)["guests"].clone();
    let regs: Vec<Value> = guests.obj().values().map(|g| relay::cols(&g["push"], &["token", "env"])).collect();
    assert_eq!(regs, [list![&token, "sandbox"]], "{guests}");
    let mut h = relay::session(&b, Device::KEY, "alice", &[]);
    let rows = wait_for("手机看到 mini 上的会话", secs(30), || {
        let rows: Vec<Value> = g.rows().into_iter().filter(|r| r.get("sid").is_some() && r["pid"].str() == pid_b).collect();
        (!rows.is_empty()).then_some(rows)
    });
    h.send(format!("run {} remote-notify --title 做完了 --subtitle alice 第一行回复\n", relay::helper(&b).display()));
    let seen = gw.sandbox.wait_seen(1, secs(30)).remove(0);
    assert_eq!(seen.token(), token);
    let file = fx.d.join("pushed.json");
    fsx::write(&file, &seen.body);
    let file = text(&file);
    let n = relay::parsed(&g.ok(&["push-open", &file]));
    assert_eq!(
        relay::cols(&n, &["pid", "machine", "title", "subtitle", "body"]),
        list![&pid_b, "mini", "做完了", "alice", "第一行回复"]
    );
    assert_eq!(n["card"], list!["做完了", "来自「mini」 · alice", "第一行回复"]);
    assert_eq!(n["sound"].str(), "done", "标题以「做完了」结尾：响做完了的那一声");
    assert_eq!(n["id"].str(), seen.header("apns-collapse-id"), "推送服务照通知的编号合并");
    assert_eq!(n["sid"], rows[0]["sid"], "点开通知接入的就是说话的这个会话");
    assert!(!String::from_utf8_lossy(&seen.body).contains("第一行回复"), "推送服务看得到通知里的字");
    // 只推 App 里开着的会话（push_set 带 sids）：另一台手机（g2）说开着的是别的会话，这一条不推给它；g（没带 sids）照推。g 那一份
    // 到了时推不推给 g2 已经定了（宿主一下子交给服务器的，服务器一条线程照先后转），再等一会儿还是只多了 g 那一份
    let sid_b = rows[0]["sid"].str().to_string();
    let g2 = Guest::new(&fx, phone, phone.other);
    let pid_b2 = pid_of(&pair(&b, &g2).0);
    // 转接进程每 3 秒看一眼配对表：等 g2 看得到这个会话（它也就在推给谁的里面了）。隔得开一点问：服务器给每台设备限了流
    let end = Instant::now() + secs(30);
    while !g2.rows().iter().any(|r| r.get("sid").is_some() && r["pid"].str() == pid_b2) {
        assert!(Instant::now() < end, "另一台手机一直看不到 mini 上的会话");
        std::thread::sleep(Duration::from_millis(500));
    }
    let token2 = Gateway::token("aa");
    let only = |sids: &str| g2.ok(&["push-set", &token2, "sandbox", "--only", sids]).trim().to_string();
    let elsewhere = "0".repeat(32);
    assert_eq!(only(&elsewhere), format!("push {} ok only", fx.url()));
    let guests = remote(&fx.d)["guests"].clone();
    let sids: Vec<Option<&Value>> = guests.obj().values().map(|g| g.get("push").and_then(|p| p.get("sids"))).collect();
    assert!(sids.contains(&Some(&list![&elsewhere])), "{guests}");
    h.send(format!("run {} remote-notify --title 第二条 --subtitle alice 只推开着的\n", relay::helper(&b).display()));
    assert_eq!(gw.sandbox.wait_seen(2, secs(30))[1].token(), token);
    std::thread::sleep(Duration::from_secs(1));
    assert_eq!(gw.sandbox.seen().len(), 2, "开着的不是这个会话：不该推给 g2");
    // 开着的就是这个会话：推
    assert_eq!(only(&sid_b), format!("push {} ok only", fx.url()));
    h.send(format!("run {} remote-notify --title 第三条 --subtitle alice 开着的会话\n", relay::helper(&b).display()));
    let mut tokens: Vec<String> = gw.sandbox.wait_seen(4, secs(30))[2..].iter().map(|s| s.token().to_string()).collect();
    tokens.sort();
    let mut both = vec![token.clone(), token2.clone()];
    both.sort();
    assert_eq!(tokens, both);
    // 取消和 mini 的配对：它推来的这一份手机就解不开了（box 的那把通知密钥解不开 mini 封的）
    assert_eq!(g.ok(&["unpair", &pid_b]).trim(), "unpaired");
    let r = g.run(&["push-open", &file]);
    assert_eq!((r.code, r.out.trim()), (1, "fail"), "{}", r.err);
    assert!(g.rows().iter().any(|r| r["pid"].str() == pid_a), "box 的配对还在");
    // 拿掉登记（通知被关掉了）：服务器上没有了
    assert_eq!(g.ok(&["push-set", "", "sandbox"]).trim(), format!("push {} ok", fx.url()));
    assert_eq!(g2.ok(&["push-set", "", "sandbox"]).trim(), format!("push {} ok", fx.url()));
    let guests = remote(&fx.d)["guests"].clone();
    assert!(guests.obj().values().all(|g| g.get("push").is_none()), "{guests}");
    h.send("exit 0\n");
    assert_eq!(h.wait(), 0);
    assert_eq!((gw.production.complaints(), gw.sandbox.complaints()), (Vec::<String>::new(), Vec::<String>::new()));
}

/// 手机上的「账号」页和额度的通知（docs/dev/remote.md「手机上的账号」、docs/dev/push.md「额度的通知」）：box 上 alice 的 5 小时
/// 额度用完了、半分钟后重置。App 的协议核心列会话时连这台机器的账号一起取回（名字、用量、用完了没有：`AccountStatus.exhausted`）；
/// 登记推送时带着 usage，用完的那一条 box 马上推、恢复的那一条服务器到点推，像通知扩展那样解开、字在手机上写（`UsageText`）。
/// 登记时不带 usage（手机上关掉了这种通知）就不推，再打开又推。最后是触发 SafeGuard 的次数和通知
/// 连不上服务器、连得上入口的手机（docs/dev/team.md「入口」；入口是真的 `cca-core team-entry`）：二维码里带着入口，配对的请求、列会话、
/// 接入都经入口走——服务器自己的地址、早就没了的入口试过了、记下了，下一次先走通的那个；以后照电脑放上来的 Team 状态换入口的名单；
/// 一个地址都连不上时说连不上；取消了最后一个配对，记着的入口也不留
pub fn a_phone_behind_an_entry(t: &mut Ctx, phone: &Phone) {
    let (fx, a) = guest_fx(t);
    let entry = Entry::start(&fx, "one", &[]);
    // box 记着这个入口（管理员发布的配置里带的：team.json 的 alt）
    let alt = entry.url();
    a.team_json(&fx.team, |t| {
        t.insert("alt", list![alt.as_str()]);
    });
    let g = Guest::new(&fx, phone, phone.name);
    let mut h = relay::session(&a, Device::KEY, "alice", &[]);
    // 给 App 的链接最后是入口。这台手机连不上服务器自己的地址（换成连不上的那一个），链接里还多一个早就没了的入口
    let (mut p, link) = show(&a);
    let item = format!("&a={}", enc(&entry.host()));
    assert!(link.ends_with(&item), "给 App 的链接带着入口：{link}");
    let gone = format!("127.0.0.1:{}", fsx::free_port());
    let both = format!("&a={}", enc(&format!("{gone},{}", entry.host())));
    let far = link.replace(&enc(&fx.url()), &enc(&fx.far_url())).replace(&item, &both);
    assert!(far.contains(&enc(&fx.far_url())) && far.ends_with(&both), "{far}");
    let out = g.ok(&["pair", &far]);
    let (rc, _, err) = p.communicate(secs(60));
    assert_eq!((rc, err.as_str()), (0, ""));
    let pid = out.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    // 配对的请求是经入口发的：服务器自己的地址、没了的那个入口连不上，通的是入口；远程会话的连接还没试过
    let paths = || relay::parsed(g.ok(&["paths"]).trim());
    assert_eq!(
        relay::cols(&paths(), &["server", "entries", "api", "relay"]),
        list![fx.far_url(), list![gone.as_str(), entry.host()], entry.host(), Value::Null]
    );
    // 列会话、接入、敲键：数据端口也经入口（服务器自己的地址上、票据里说的那个端口连不上）
    let sid = one_session(&g)["sid"].str().to_string();
    let mut v = g.attach(&pid, &sid, &[]);
    v.wait_open();
    v.type_in(b"say through-the-entry\r");
    h.expect("<through-the-entry>");
    wait_for("手机收到会话的输出", secs(20), || has(&v.out(), "<through-the-entry>"));
    assert_eq!(v.finish(), 0, "{}", String::from_utf8_lossy(&v.err()));
    assert_eq!(paths()["relay"].str(), entry.host(), "远程会话的连接也记下了经入口走");
    // 电脑放上来的 Team 状态里是现在的入口（team_of 的 entries；box 自己直接连服务器：没有 via）：手机照它换，没了的那个不再留着
    relay::signed_in(&a, 10, fleet::now().floor() + 3600.0);
    relay::publish(&a);
    let head = wait_for("手机看到 box 所在的 Team", secs(30), || {
        g.rows().into_iter().find(|r| r["pid"].str() == pid && r.get("sid").is_none() && !r["status"].is_null())
    });
    assert_eq!(relay::cols(&head["status"]["team"], &["entries", "via"]), list![list![entry.host()], Value::Null], "{head}");
    assert_eq!(relay::cols(&paths(), &["entries", "api", "relay"]), list![list![entry.host()], entry.host(), entry.host()]);
    // 入口也停了：这台手机一个地址都连不上，说连不上（不是别的）；取消配对照样删本地的，这台服务器的入口、记着的先后不留
    let host = entry.host();
    drop(entry);
    let rows = g.rows();
    assert_eq!(relay::cols(&rows[0], &["pid", "failure"]), list![pid.as_str(), "unreachable"], "{rows:?}");
    assert_eq!(paths()["entries"], list![host], "连不上的时候入口还记着");
    assert_eq!(g.ok(&["unpair", &pid]).trim(), "told-no");
    assert_eq!((g.ok(&["list"]), g.ok(&["paths"])), (String::new(), String::new()));
}

/// a 上的会话（都是这台机器上的）的编号
fn local_sids(a: &Device) -> Vec<String> {
    let doc = relay::parsed(&a.ok(&["remote-list", "--json", "--local"]));
    doc["sessions"].list().iter().map(|s| s["id"].str().to_string()).collect()
}

/// 别人只共享一个会话给这台手机（docs/dev/remote.md「会话共享」）：打开 box 给的链接，列得出、接得进那一个会话，只能看——说明里没有账号、
/// 文件夹、内容简介，敲的键、结束会话都不送，box 那头也不照它的屏幕排、不给它通知；它不算配对的电脑（不登记推送，box 的配对表里没有它）。
/// box 停止共享：手机马上断开、两头都收拾干净；手机上不要了，box 那头也没有了。改过的链接（配对的写成共享的、共享的写成配对的）不认：
/// 封在里面的说了算
pub fn a_phone_opens_a_shared_session(t: &mut Ctx, phone: &Phone) {
    let (fx, a) = guest_fx(t);
    let g = Guest::new(&fx, phone, phone.name);
    let mut h = relay::session(&a, Device::KEY, "alice", &[]);
    let sid = local_sids(&a).remove(0);
    let _other = relay::session(&a, Device::KEY, "alice", &[]);
    h.send("title ✳ 修复登录超时\r");
    h.expect("<title>");
    let share = || {
        let out = a.ok(&["remote-share-link", &sid, "1h"]);
        let line = |k: &str| out.lines().find_map(|l| l.strip_prefix(k)).unwrap_or_else(|| panic!("{out:?}")).to_string();
        (line("link "), line("share "))
    };
    // 那个会话现在的共享
    let shares = || relay::parsed(&a.ok(&["remote-share-list", "--json", &sid]))["shares"].clone();
    // 改过的链接：不认，也不会配成整台机器的
    let (link, _) = share();
    let r = g.run(&["pair", &link.replacen("cca-remote://share", "cca-remote://pair", 1)]);
    assert_eq!((r.code, r.out.trim()), (1, "fail bad_peer"), "{}", r.err);
    let (mut p, pairing) = show(&a);
    let r = g.run(&["pair", &pairing.replacen("cca-remote://pair", "cca-remote://share", 1)]);
    assert_eq!((r.code, r.out.trim()), (1, "fail bad_peer"), "{}", r.err);
    assert_eq!(p.wait(secs(60)), 1, "box 那头也没配成");
    assert_eq!((g.ok(&["list"]), relay::peers(&a)), (String::new(), obj! {}));
    wait_for("作废的链接收走了", secs(20), || shares().list().is_empty());

    let (link, id) = share();
    let out = g.ok(&["pair", &link]);
    let said: Vec<&str> = out.trim().splitn(4, ' ').collect();
    assert_eq!((said.len(), said[0], said[2]), (4, "share", sid.as_str()), "{out:?}");
    let pid = said[1].to_string();
    let r = Guest::new(&fx, phone, phone.other).run(&["pair", &link]);
    assert_eq!((r.code, r.out.trim()), (1, "fail no_pairing"), "只能一台设备打开：{}", r.err);
    // 只有那一个会话，说明里只有是哪个程序、哪台机器
    let r = one_session(&g);
    assert_eq!(relay::cols(&r, &["pid", "sid", "tool", "online", "view"]), list![&pid, &sid, "claude", true, true], "{r}");
    assert_eq!(relay::cols(&r, &["name", "cwd", "topic", "aid"]), list!["", "", "", ""], "{r}");
    assert_eq!(relay::cols(&r, &["end", "rename", "image", "can_share", "shared"]), list![false, false, false, false, 0], "{r}");
    assert!(
        !r["machine"].str().is_empty() && (r["share"]["left"].f64() - 3600.0).abs() < 60.0 && r["share"]["sid"].str() == sid,
        "{r}"
    );
    let head = g.rows().into_iter().find(|r| r.get("sid").is_none()).expect("那台机器的一行");
    assert_eq!(relay::cols(&head, &["pid", "gone", "status", "launcher"]), list![&pid, false, Value::Null, Value::Null], "{head}");
    // 不算配对的电脑
    assert_eq!((g.ok(&["push-set", &"ab".repeat(32), "sandbox"]), g.ok(&["paths"])), (String::new(), String::new()));
    assert_eq!(relay::peers(&a), obj! {});

    // 接进去（不带 --view）：只看
    let mark = h.mark();
    let mut p = g.attach(&pid, &sid, &["--size", "40x20", "--end"]);
    p.wait_open();
    p.type_in(b"say sneaky\r");
    h.send(format!("run {} remote-notify --title 做完了 第一行回复\n", relay::helper(&a).display()));
    h.send(b"say from-the-box\r");
    wait_for("手机收到会话的输出", secs(20), || has(&p.out(), "<from-the-box>"));
    let row = wait_for("box 知道谁在看", secs(20), || {
        shares().list().first().filter(|s| s["watching"] == Value::Bool(true)).cloned()
    });
    assert_eq!(relay::cols(&row, &["id", "kind", "name", "access", "state"]), list![&id, "link", phone.name, "view", "ok"]);
    let said = String::from_utf8_lossy(&p.err()).to_string();
    assert!(said.contains("end not_sent\n"), "{said}");
    assert!(!said.contains("note ") && !said.contains("topic") && !said.contains("修复登录超时"), "{said}");
    let shown = String::from_utf8_lossy(&h.out()[mark..]).to_string();
    assert!(!shown.contains("sneaky") && !shown.contains("<size 20 40>"), "{shown}");
    // box 停止共享：马上断开（不是一直重新接），手机上没有它了
    a.ok(&["remote-share-drop", &id[..8]]);
    assert_eq!(p.wait(), 1, "{}", String::from_utf8_lossy(&p.err()));
    assert!(has(&p.err(), "closed unshared"), "{}", String::from_utf8_lossy(&p.err()));
    assert_eq!(g.ok(&["list"]), "");
    h.send(b"say still-here\r");
    h.expect("<still-here>");
    let on_server = || {
        let doc = remote(&fx.d);
        (doc["edges"].clone(), doc["guests"].clone(), doc.get("shares").map(relay::names).unwrap_or_default())
    };
    assert_eq!(on_server(), (obj! {}, obj! {}, vec![]));

    // 手机上不要了：服务器上也没有了（box 列会话时照它收走自己那一条：tests/remote_share.rs）
    let out = g.ok(&["pair", &share().0]);
    let pid = out.split_whitespace().nth(1).expect("share 后面是编号").to_string();
    assert_eq!((shares().list().len(), on_server().2.len()), (1, 1));
    assert_eq!(g.ok(&["unpair", &pid]).trim(), "unpaired");
    assert_eq!((g.ok(&["list"]), on_server()), (String::new(), (obj! {}, obj! {}, vec![])));
    // 会话结束：转接进程收了场才退，box 上剩的那一条也没有了
    h.send(b"exit 0\r");
    assert_eq!(h.wait(), 0);
    wait_for("转接进程退了", secs(20), || relay::pgrep(&format!("remote-link {sid}")).is_empty());
    assert!(!a.cca.join("remote/share/shares.json").exists());
}

/// 手机请 box 把一个会话共享出去（Share.swift / Share.kt；box 的启动器替它运行的是真的 cca）：看能共享给 Team 里的哪几台、共享给一台（只能看的不问，
/// 能操作的先同意）、给 Team 外面的人一个链接（先同意；另一台手机打得开、只能看）、停止共享；会话的说明里跟着写共享着几个。不让这台手机管理了就
/// 共享不了
pub fn a_phone_shares_a_session(t: &mut Ctx, phone: &Phone) {
    let fx = Base::new(t);
    let (a, b) = (fx.device("box"), fx.device("laptop"));
    fx.machines(&[&a, &b]);
    let g = Guest::new(&fx, phone, phone.name);
    let (out, _) = pair(&a, &g);
    let pid = out.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    let _h = relay::session(&a, Device::KEY, "alice", &[]);
    let r = one_session(&g);
    assert_eq!(relay::cols(&r, &["can_share", "shared", "share"]), list![true, 0, Value::Null], "{r}");
    let sid = r["sid"].str().to_string();
    a.ok(&["remote-allow", &pid, "manage", "on"]);
    let _l = relay::cca_manager(&a);
    wait_for("手机看到启动器", secs(30), || {
        g.rows().into_iter().find(|r| r.get("launcher").is_some_and(|l| l.as_obj().is_some()))
    });
    let ask = |args: &[&str]| {
        let r = g.run(&[&["share", &pid], args].concat());
        relay::join_gap();
        r
    };
    let done = |head: &str, args: &[&str]| {
        let r = ask(args);
        let line = r.out.trim().strip_prefix(head).unwrap_or_else(|| panic!("{args:?}：{} {}", r.out, r.err));
        relay::parsed(line)
    };
    let asked = |args: &[&str]| {
        let r = ask(args);
        assert_eq!(r.code, 2, "{} {}", r.out, r.err);
        r.out.trim().split('\t').map(str::to_string).collect::<Vec<String>>()
    };
    let doc = done("list ", &["list", &sid]);
    assert_eq!(relay::cols(&doc, &["team", "more", "shares", "error"]), list!["测试组", 0, list![], Value::Null], "{doc}");
    let m = relay::only(&doc["members"]);
    assert_eq!(m["name"].str(), "laptop");
    let m = m["id"].str();

    let got = done("done ", &["to", &sid, m, "8h"]);
    assert_eq!((got["text"].str(), &got["link"]), ("已经共享给「laptop」（只能看）", &Value::Null));
    let row = relay::only(&got["shares"]);
    assert_eq!(relay::cols(row, &["outside", "name", "control", "waiting", "member"]), list![false, "laptop", false, false, m]);
    let said = asked(&["to", &sid, m, "end", "--control"]);
    assert_eq!(said[..2], ["consent 让 Team 里的设备操作会话", "让「laptop」操作这个会话吗？"]);
    let got = done("done ", &["to", &sid, m, "end", "--control", "--granted"]);
    let row = relay::only(&got["shares"]);
    assert_eq!(relay::cols(row, &["name", "control", "until"]), list!["laptop", true, Value::Null], "{got}");
    let given = row["id"].str().to_string();
    wait_for("会话的说明里说共享着一个", secs(30), || {
        std::thread::sleep(Duration::from_secs(1));
        (one_session(&g)["shared"].i64() == 1).then_some(())
    });

    let said = asked(&["link", &sid, "30m"]);
    assert_eq!(said[..2], ["consent 共享给 Team 外面的人", "给一个只能看的链接吗？"]);
    let got = done("done ", &["link", &sid, "30m", "--granted"]);
    let link = &got["link"];
    assert!(link["url"].str().starts_with("cca-remote://share?"), "{got}");
    let id = link["id"].str().to_string();
    let find = |doc: &Value| doc["shares"].list().iter().find(|s| s["id"].str() == id).cloned().unwrap_or(Value::Null);
    assert_eq!(relay::cols(&find(&got), &["outside", "name", "waiting"]), list![true, "", true], "{got}");
    let visitor = Guest::new(&fx, phone, phone.other);
    let out = visitor.ok(&["pair", link["url"].str()]);
    assert!(out.starts_with("share "), "{out}");
    let row = wait_for("手机上看得到谁打开了", secs(20), || {
        Some(find(&done("list ", &["list", &sid]))).filter(|s| s["waiting"] == Value::Bool(false))
    });
    assert_eq!(relay::cols(&row, &["outside", "name", "control"]), list![true, phone.other, false], "{row}");
    assert_eq!(one_session(&visitor)["view"], Value::Bool(true));

    let got = done("done ", &["stop", &given]);
    assert_eq!((got["text"].str(), relay::only(&got["shares"])["id"].str()), ("已经停止共享", id.as_str()));
    let r = ask(&["stop", &given]);
    assert_eq!((r.code, r.out.trim()), (1, "refused no_share 这个共享已经没有了：刷新一下"));
    assert_eq!(done("done ", &["stop", &id])["shares"], list![]);
    wait_for("另一台手机上没有了", secs(20), || visitor.ok(&["list"]).is_empty());
    a.ok(&["remote-allow", &pid, "manage", "off"]);
    let r = ask(&["link", &sid, "30m", "--granted"]);
    assert_eq!(r.code, 1, "{} {}", r.out, r.err);
    assert!(["fail no_launcher", "refused denied "].iter().any(|s| r.out.starts_with(s)), "{}", r.out);
    assert_eq!(relay::parsed(&a.ok(&["remote-share-list", "--json", &sid]))["shares"], list![]);
}

/// 在模拟器里开真的 App 打开共享链接的那一条（ios_kit、android_kit 各有一条，App 那一半各写各的）：box 这一头两边一样。开着两个会话，把头一个的
/// 链接给 Team 外面的人
pub struct SharedOut<'a> {
    a: &'a Device,
    h: crate::term::Term,
    /// 没共享的那一个：App 列不出来
    _other: crate::term::Term,
    pub sid: String,
    pub link: String,
    id: String,
    mark: usize,
}

impl<'a> SharedOut<'a> {
    pub fn new(a: &'a Device) -> SharedOut<'a> {
        let h = relay::session(a, Device::KEY, "alice", &[]);
        let sid = local_sids(a).remove(0);
        let _other = relay::session(a, Device::KEY, "alice", &[]);
        let out = a.ok(&["remote-share-link", &sid, "1h"]);
        let line = |k: &str| out.lines().find_map(|l| l.strip_prefix(k)).unwrap_or_else(|| panic!("{out:?}")).to_string();
        let (link, id, mark) = (line("link "), line("share "), h.mark());
        SharedOut { a, h, _other, sid, link, id, mark }
    }

    /// App 接进来、敲过一行 `say sneaky` 以后：会话照常，box 知道是哪台手机在看、只能看；敲的字没到会话，窗口的大小也没跟着手机变
    pub fn watched_by(&mut self, name: &str) {
        self.h.send(b"say from-the-box\r");
        self.h.expect_since("<from-the-box>", self.mark);
        let row = wait_for("box 知道谁在看", secs(20), || {
            let doc = relay::parsed(&self.a.ok(&["remote-share-list", "--json", &self.sid]));
            doc["shares"].list().first().filter(|s| s["watching"] == Value::Bool(true)).cloned()
        });
        assert_eq!(relay::cols(&row, &["id", "kind", "name", "access"]), list![&self.id, "link", name, "view"], "{row}");
        let shown = String::from_utf8_lossy(&self.h.out()[self.mark..]).to_string();
        let sizes: Vec<&str> = shown.split("<size ").skip(1).filter_map(|s| s.split('>').next()).collect();
        assert!(!shown.contains("sneaky") && sizes.iter().all(|s| ["23 80", "24 80"].contains(s)), "{shown}");
    }

    /// box 停止共享（App 那头接着该断开）
    pub fn stop(&self) {
        self.a.ok(&["remote-share-drop", &self.id[..8]]);
    }

    /// 会话结束，转接进程也退了
    pub fn end(mut self) {
        self.h.send(b"exit 0\r");
        assert_eq!(self.h.wait(), 0);
        wait_for("转接进程退了", secs(20), || relay::pgrep(&format!("remote-link {}", self.sid)).is_empty());
    }
}

/// 在模拟器里开真的 App、照没写文件夹的模板起一个会话的那一条（docs/dev/launch.md「在哪个文件夹里启动」；ios_kit、android_kit 各有一条，
/// App 那一半各写各的）：box 这一头两边一样。授权 ~/work（里面有 api、网站），加一个启动时选项目的模板。启动器照平时那样隔 3 秒才再接待
/// 同一台手机（不用 [`relay::quick_joins`]）：App 问完能选哪些项目接着就启动，两次之间要它自己等够
pub struct ProjectOut<'a> {
    a: &'a Device,
    /// 模板的编号
    pub tid: String,
    launcher: Option<Popen>,
}

impl<'a> ProjectOut<'a> {
    /// App 选的项目，写成手机上列的那样
    pub const DIR: &'static str = "~/work/网站";
    /// App 接上以后敲的那一行：假客户端照它把自己在哪个文件夹写进那里的 pwd.txt
    pub const SAY: &'static str = "run /bin/sh -c pwd>pwd.txt";

    pub fn new(a: &'a Device) -> ProjectOut<'a> {
        let work = relay::work(a);
        for sub in ["api", "网站"] {
            std::fs::create_dir_all(work.join(sub)).expect("建文件夹");
        }
        a.ok(&["remote-dirs", "add", &text(&work)]);
        let added = a.ok(&["remote-template", "add", "选项目", "claude", "", "--"]);
        let tid = added.split('\t').next().expect("编号").to_string();
        ProjectOut { a, tid, launcher: None }
    }

    /// App 配好了：让这个配对远程启动，开启动器
    pub fn allow(&mut self, pid: &str) {
        self.a.ok(&["remote-allow", pid, "launch", "on"]);
        let mut cmd = relay::helper_cmd(self.a, &["remote-launcher", "serve"]);
        cmd.env("CCA_SELF", relay::client(self.a));
        self.launcher = Some(Popen::spawn(&mut cmd));
    }

    /// App 说起来了、敲过 [`ProjectOut::SAY`] 以后：敲的到了那个会话，它开在选的那个项目里
    pub fn started(&self, sid: &str) {
        let said = relay::work(self.a).join("网站").join("pwd.txt");
        let at = wait_for("会话说自己在哪个文件夹", secs(20), || {
            std::fs::read_to_string(&said).ok().filter(|s| s.ends_with('\n'))
        });
        assert!(at.trim_end().ends_with("/work/网站"), "{at}");
        let doc = relay::parsed(&self.a.ok(&["remote-list", "--json", "--local"]));
        let row = doc["sessions"].list().iter().find(|s| s["id"].str() == sid).unwrap_or_else(|| panic!("没有 {sid}：{doc}"));
        assert_eq!(relay::cols(row, &["tool", "cwd"]), list!["claude", ProjectOut::DIR], "{row}");
    }

    /// box 上结束那个会话（App 那头接着该说它结束了）
    pub fn stop(&self, sid: &str) {
        self.a.ok(&["remote-end", sid]);
    }

    /// 手机改成只能看：启动器自己退出
    pub fn end(mut self, pid: &str) {
        self.a.ok(&["remote-allow", pid, "view"]);
        assert_eq!(self.launcher.take().expect("开着").wait(secs(20)), 0);
    }
}

/// 定时任务的那一头（docs/dev/schedule.md「手机上」）：[`a_phone_plans_tasks`]，还有两边真的 App 里走一遍的用例（a_schedule_in_the_simulator、
/// a_schedule_in_the_emulator）共用。额度够用的账号、一个 git 仓库（main 上一个提交）、开在它里面的会话模板。启动器替手机运行的是真的 cca；会话是
/// 真的宿主里跑着假的工具程序（`cca-test fake-agent`），所以「现在就跑」经辅助程序起（它照 CCA_SELF 起会话）
pub struct PlanOut {
    /// 模板的编号
    pub tid: String,
    /// 那个 git 仓库
    pub work: PathBuf,
    home: PathBuf,
    launcher: Option<Popen>,
}

impl PlanOut {
    /// 真的 App 里加的那个任务：头一次让它做的、改成的（`\n` 照字面给 App，它换成换行）
    pub const FIRST: &'static str = r"@write notes/a.txt 甲乙\n@reply 整理好了：多了一份笔记";
    pub const THEN: &'static str = r"@write notes/b.txt 丙\n@reply 又多了一份";

    pub fn new(a: &mut Device) -> PlanOut {
        relay::signed_in(a, 20, fleet::now().floor() + 3.0 * 3600.0);
        let mut out = PlanOut { tid: String::new(), work: relay::work(a), home: a.home.clone(), launcher: None };
        out.git(&["init", "-q", "-b", "main"]);
        out.git(&["config", "user.name", "测试"]);
        out.git(&["config", "user.email", "test@example.com"]);
        fsx::write(out.work.join("README.md"), "一个仓库\n");
        out.git(&["add", "README.md"]);
        out.git(&["commit", "-q", "-m", "起头"]);
        let added = a.ok(&["remote-template", "add", "改代码", "claude", &text(&out.work), "--"]);
        out.tid = added.split('\t').next().expect("模板的编号").to_string();
        let (helper, script) = (text(&relay::helper(a)), text(&harness::repo().join("cca")));
        let ev = r#"'{"v":1,"ev":"%s","code":"%s","message":"%s"}\n'"#;
        a.fake(
            "plan-cca",
            &format!(
                "case \"${{1:-}}:${{2:-}}\" in\n_*) exit 0 ;;\nschedule:run)\n\tif out=$(CCA_JOB_AFTER=1 '{helper}' remote-schedule run \"$3\" 2>&1); then set -- result schedule_updated; else set -- fail error; fi\n\t\
                 printf {ev} \"$1\" \"$2\" \"$out\" >> \"$CCA_EVENTS\"; [ \"$1\" = result ]; exit ;;\n\
                 schedule:pick) [ ! -s \"$HOME/pick.json\" ] || {{ cat \"$HOME/pick.json\"; exit 0; }}; exec /bin/bash '{script}' \"$@\" ;;\n\
                 schedule:*) exec /bin/bash '{script}' \"$@\" ;;\nesac\nexec '{}' fake-agent \"$0\" \"$@\"\n",
                text(&harness::tool())
            ),
        );
        let cca = text(&a.home.join("bin").join("plan-cca"));
        for (k, x) in [("CCA_SELF", cca.as_str()), ("CCA_HELPER", &helper), ("LANG", "en_US.UTF-8")] {
            a.env.insert(k.to_string(), x.to_string());
        }
        out
    }

    pub fn git(&self, args: &[&str]) -> String {
        let mut cmd = Cmd::new("git");
        cmd.args(args).cwd(&self.work).env("HOME", &self.home).env("PATH", "/usr/bin:/bin").env("GIT_CONFIG_NOSYSTEM", "1");
        let r = cmd.timeout(secs(30)).output().unwrap_or_else(|e| panic!("{e}"));
        assert_eq!(r.status.py(), 0, "git {args:?}：{}", r.err());
        r.out()
    }

    /// 真的 App 配好了：让这个配对远程管理、远程启动，放上账号的状态（写着有定时任务），开启动器
    pub fn allow(&mut self, a: &Device, pid: &str) {
        a.ok(&["remote-allow", pid, "manage", "on"]);
        a.ok(&["remote-allow", pid, "launch", "on"]);
        relay::publish(a);
        self.launcher = Some(Popen::spawn(&mut relay::helper_cmd(a, &["remote-launcher", "serve"])));
    }

    /// 真的 App 照界面上的步骤走一遍（TestDriver 的 schedule）：next 等它说下一句，shot 截一张（改动还没定的那一次运行的详情）；每一步对着 box 上的看
    pub fn walk(&self, a: &Device, next: &mut dyn FnMut() -> String, shot: &dyn Fn()) {
        let tasks = || {
            let doc = relay::parsed(&a.ok(&["remote-schedule", "list", "--json"]));
            doc["tasks"].list().iter().map(|t| t["prompt"].str().to_string()).collect::<Vec<_>>()
        };
        let said = next();
        let presets = said.strip_prefix("schedule list 0 ").and_then(|n| n.parse::<usize>().ok());
        assert!(presets.is_some_and(|n| n >= 10), "{said}");
        assert_eq!(next(), "schedule added 整理 alice");
        assert_eq!(tasks(), [PlanOut::FIRST.replace("\\n", "\n")]);
        assert_eq!(next(), "schedule ran done 1 整理好了：多了一份笔记");
        shot();
        assert_eq!(next(), "schedule merged");
        assert_eq!(fsx::read_text(self.work.join("notes/a.txt")), "甲乙\n");
        assert_eq!(next(), "schedule edited");
        assert_eq!(next(), "schedule ran done 1 又多了一份");
        // 不要了：电脑上的 cca 先问，同意了才删
        assert_eq!(next(), "schedule asks 不要这次的改动");
        assert_eq!(next(), "schedule dropped");
        assert!(!self.work.join("notes/b.txt").exists());
        assert_eq!(self.git(&["branch", "--list", "cca-schedule/*"]), "");
        assert_eq!(next(), "schedule removed");
        assert!(tasks().is_empty());
    }

    /// 手机改成只能看：启动器自己退出
    pub fn end(mut self, a: &Device, pid: &str) {
        a.ok(&["remote-allow", pid, "view"]);
        assert_eq!(self.launcher.take().expect("开着").wait(secs(20)), 0);
    }
}

pub fn accounts_reach_the_phone(t: &mut Ctx, phone: &Phone) {
    let gw = Gateway::start(&t.tmp("cca-push-"), Knobs::default());
    let push = vec!["--push".to_string(), gw.url(), "--push-pin".to_string(), gw.pin.clone()];
    let fx = Base::with(t, true, move |_| push);
    let mut a = fx.device("box");
    fx.machines(&[&a]);
    let g = Guest::new(&fx, phone, phone.name);
    let out = pair(&a, &g).0;
    let pid = out.split_whitespace().nth(1).expect("peer 后面是配对编号").to_string();
    let token = Gateway::token("aa");
    let usage_on = format!("push {} ok usage", fx.url());
    assert_eq!(g.ok(&["push-set", &token, "sandbox", "--usage"]).trim(), usage_on);
    let resets = fleet::now().floor() + 30.0;
    relay::signed_in(&a, 100, resets);
    relay::publish(&a);
    // 列会话时带回来的这台机器的账号（这台机器上没有会话：只有配对那一行）
    let head = wait_for("手机看到 box 上的账号", secs(30), || {
        g.rows().into_iter().find(|r| r["pid"].str() == pid && r.get("sid").is_none() && !r["status"].is_null())
    });
    assert_eq!(head["served"], Value::Bool(true), "{head}");
    let st = &head["status"];
    // 机器名和会话的说明里的一样（这台机器的短主机名）；配对表里叫它 box
    assert!(!st["machine"].str().is_empty() && st["off"] == Value::Bool(false), "{st}");
    assert_eq!(head["peer"].str(), "box", "{head}");
    let acct = relay::only(&st["accounts"]);
    assert_eq!(relay::cols(acct, &["tool", "name", "kind", "login"]), list!["claude", "alice", "oauth", "logged_in"]);
    // 这个配对所在的 Team（team_of）：box 是 Team 里的成员，分给它 alice 一个账号；alice 没在用（没有会话、没开 App）
    let team = &st["team"];
    assert_eq!((team["role"].str(), team["accounts"].f64(), team["coadmin"].clone()), ("member", 1.0, Value::Bool(false)), "{st}");
    assert!(!team["name"].str().is_empty() && !team["host"].str().is_empty() && !team["state"].str().is_empty(), "{team}");
    assert_eq!((acct["app"].clone(), acct["cli"].f64(), acct["since"].is_null()), (Value::Bool(false), 0.0, true), "{acct}");
    // alice 没测过出口（net 是 {}），是这个 Team 给的（status.rs 的 team_name）；这台手机能操作，box 的「远程会话」开关没开（host_of）。
    // box 的 config.json 是空的、没有可选节点：账号表校验不过（Mac App 页顶也提示这一条），手机只拿到原因码，不带说明
    assert_eq!(
        (acct["net"]["checked"].clone(), acct["net"]["current"].clone()),
        (Value::Bool(false), Value::Bool(false)),
        "{acct}"
    );
    assert_eq!(acct["team"].str(), team["name"].str(), "{acct}");
    assert_eq!((st["allow"].str(), st["remote"].clone()), ("control", Value::Bool(false)), "{st}");
    // 普通屏幕、局域网直连的开关（config.json 里没写：普通屏幕关着、局域网直连开着，host_of）
    assert_eq!((st["inline"].clone(), st["lan"].clone()), (Value::Bool(false), Value::Bool(true)), "{st}");
    // 这一版的并行评审启动会话时才打开（host_of 的 review_launch）：选了评审账号的说法照它分
    assert_eq!(st["review_launch"].as_bool(), Some(true), "{st}");
    // 能让手机续接以前的会话（resume_launch）；这台手机能操作它，就能续接（resume）
    assert_eq!((st["resume_launch"].as_bool(), st["resume"].as_bool()), (Some(true), Some(true)), "{st}");
    // 「状态栏里显示本次金额」的开关（config.json 里没写：开着，host_of）；alice 没在用，没有本次金额（row_of）
    assert_eq!((st["cost_line"].clone(), acct["usd"].clone(), acct["usd_n"].f64()), (Value::Bool(true), Value::Null, 0.0), "{st}");
    // 自动审查的等效模型（config.json 里没写：默认的 gpt-6-luna；能选的照 cca 的价格表，名字是 cca 给的）
    let rv = &st["cost_review"];
    assert_eq!((rv["model"].str(), rv["as"].str(), rv["default"].str()), ("codex-auto-review", "gpt-6-luna", "gpt-6-luna"), "{st}");
    assert!(rv["choices"].list().iter().any(|c| c["id"].str() == "gpt-6-luna" && c["name"].str() == "GPT-6 Luna"), "{st}");
    // 模型检测的阈值（config.json 里没写：三种工具都是默认的 60%；能选的照 cca 的 CHOICES）
    let ft = &st["fp_threshold"];
    assert_eq!(
        (ft["default"].f64(), ft["tools"]["claude"].f64(), ft["tools"]["codex"].f64(), ft["tools"]["agy"].f64()),
        (60.0, 60.0, 60.0, 60.0),
        "{st}"
    );
    assert!(ft["choices"].list().iter().any(|c| c.f64() == 60.0) && ft["choices"].list().len() > 5, "{st}");
    // 这个 Team 没定代理中转：没有那一块
    assert_eq!(st["relay"], list![], "{st}");
    // 会话限制（config.json 里没写：都是默认的；手机写回的每一项是 [现在的, 默认的, 最大的, 能选的, 窗口]）
    let sl = &st["session_limits"];
    assert_eq!((sl["max"][0].f64(), sl["max"][1].f64(), sl["max"][4].clone()), (10.0, 10.0, Value::Null), "{st}");
    assert_eq!((sl["claude_max"][0].f64(), sl["claude_max"][1].f64(), sl["claude_acct"][4].f64()), (5.0, 5.0, 60.0), "{st}");
    assert_eq!((sl["burst"][1].f64(), sl["burst"][4].f64(), sl["global"][2].f64()), (4.0, 10.0, 999.0), "{st}");
    // 账号风控（config.json 里没写：只查 Claude 的账号；手机写回的开关是 [现在的, 默认的]）
    let rs = &st["risk_settings"];
    assert_eq!(
        (rs["claude"].clone(), rs["codex"].clone(), rs["agy"].clone()),
        (list![true, true], list![false, false], list![false, false]),
        "{st}"
    );
    // 触发 SafeGuard 以后提不提醒（config.json 里没写：提醒）；alice 没触发过
    assert_eq!((rs["safeguard"].clone(), acct["safeguard"].clone()), (list![true, true], Value::Null), "{st}");
    assert_eq!((st["safeguard"]["on"].clone(), st["safeguard"]["ends"].list().len()), (Value::Bool(true), 3), "{st}");
    // 并行评审请哪个账号（config.json 里没写：关着；手机写回的是 [状态, 工具, 账号的编号]）；关着的没有模型可换，一个会话都没评过
    assert_eq!(st["reviewer"], list!["off", Value::Null, Value::Null], "{st}");
    assert_eq!(
        (st["reviewer_knobs"].clone(), st["reviews"].clone(), st["reviews_left_out"].clone()),
        (Value::Null, list![], Value::Bool(false)),
        "{st}"
    );
    assert_eq!(acct["ss"], obj! {}, "没在用：没有哪个远程会话的金额 {acct}");
    assert_eq!(st["problems"], list![obj! { "code" => "table_invalid", "items" => list![], "tool" => "claude" }], "{st}");
    assert!(!head.compact().contains("可选节点"), "不给账号表校验的说明：{head}");
    assert_eq!((acct["five_hour"]["utilization"].f64(), acct["seven_day"]["utilization"].f64()), (100.0, 41.0));
    let used = &acct["exhausted"];
    assert_eq!((used.list().len(), used[0][0].str(), used[0][1].f64()), (1, "five_hour", resets), "{acct}");
    assert!(!head.compact().contains("example.com"), "不给邮箱：{head}");
    // 用完的那一条：box 马上推；推送服务那里看不到里面的字
    let seen = gw.sandbox.wait_seen(1, secs(30)).remove(0);
    assert_eq!(seen.token(), token);
    assert!(!String::from_utf8_lossy(&seen.body).contains("alice"), "推送服务看得到通知里的字");
    let n = opened(&g, &fx, &seen.body);
    let now = fleet::now();
    assert_eq!((n["pid"].str(), n["id"].str()), (pid.as_str(), seen.header("apns-collapse-id")));
    let u = &n["usage"];
    assert_eq!(
        relay::cols(u, &["event", "window", "tool", "name", "account", "aid"]),
        list!["used_up", "five_hour", "claude", "alice", acct["id"].str(), acct["aid"].str()]
    );
    assert_eq!(u["resets_epoch"].f64(), resets);
    let body = format!("5 小时的额度用完了，{} 恢复", utc_back_time(resets, now));
    assert_eq!(n["card"], list!["额度用完了", "来自「box」 · alice · Claude", body]);
    assert_eq!(n["sound"].str(), "ask", "额度用完了：响在等你的那一声");
    // 恢复的那一条：服务器到点推（box 这期间什么都不用做）
    let back = gw.sandbox.wait_seen(2, secs(60)).remove(1);
    assert!(fleet::now() >= resets, "到了重置的时候才推");
    let n2 = opened(&g, &fx, &back.body);
    assert_eq!(relay::cols(&n2["usage"], &["event", "window", "account"]), list!["back", "five_hour", acct["id"].str()]);
    assert_eq!(n2["card"], list!["额度恢复了", "来自「box」 · alice · Claude", "5 小时的额度恢复了，可以接着用了"]);
    assert_eq!(n2["sound"].str(), "done", "额度恢复了：响做完了的那一声");
    // 登记时不带 usage：下一轮用完了不推；再带上又推
    assert_eq!(g.ok(&["push-set", &token, "sandbox"]).trim(), format!("push {} ok", fx.url()));
    relay::signed_in(&a, 100, fleet::now().floor() + 4.0 * 3600.0);
    relay::publish(&a);
    std::thread::sleep(secs(2));
    assert_eq!(gw.sandbox.seen().len(), 2, "关掉了额度的通知：不推");
    assert_eq!(g.ok(&["push-set", &token, "sandbox", "--usage"]).trim(), usage_on);
    relay::signed_in(&a, 100, fleet::now().floor() + 8.0 * 3600.0);
    relay::publish(&a);
    let third = gw.sandbox.wait_seen(3, secs(30)).remove(2);
    assert_eq!(opened(&g, &fx, &third.body)["usage"]["event"].str(), "used_up");
    assert_eq!((gw.production.complaints(), gw.sandbox.complaints()), (Vec::<String>::new(), Vec::<String>::new()));
    // 电脑那头另查的（status.rs 的 publish，remote.md「电脑那头另查的」）：上次检查更新查到的新版本（update/check.json）一直给；
    // App 后台刷新用量没查成（remote/usage-poll.json：记下它的那个 App 还开着才算）只在 box 的界面 App 开着时给（watched：照进程认）
    a.env.insert("CCA_VERSION".to_string(), "3.8.0".to_string());
    // Android App 最近一次改动的那一版（cca 的 ANDROID_APP）：不比这台的 cca 新的正式版才给（status.rs 的 android_of）
    a.env.insert("CCA_ANDROID_APP".to_string(), "3.7.9".to_string());
    let check = obj! { "kind" => "update", "cca_version" => "3.8.0", "latest" => "3.8.1", "available" => true, "generated_epoch" => fleet::now() };
    fsx::write(a.cca.join("update").join("check.json"), json::dumps(&check, &Style::default()));
    let app = FakeApp::start(&a.home);
    let poll = obj! { "v" => 1, "tools" => obj! { "claude" => obj! { "failed" => app.0.pid() } } };
    fsx::write(a.cca.join("remote").join("usage-poll.json"), json::dumps(&poll, &Style::default()));
    relay::publish(&a);
    let with_app = wait_for("手机看到新版本、后台刷新没查成", secs(30), || {
        g.rows().into_iter().find(|r| r["pid"].str() == pid && r.get("sid").is_none() && r["status"]["update"].str() == "3.8.1")
    });
    let failed = obj! { "code" => "usage_failed", "items" => list![], "tool" => "claude" };
    let invalid = obj! { "code" => "table_invalid", "items" => list![], "tool" => "claude" };
    assert_eq!(with_app["status"]["problems"], list![invalid.clone(), failed], "{with_app}");
    if phone.android {
        assert_eq!(with_app["status"]["android"].str(), "3.7.9", "{with_app}");
    }
    // 实况（cca _gui live）是 box 的假 cca 回的：什么都没有，账号不带 port
    assert!(relay::only(&with_app["status"]["accounts"])["port"].is_null(), "{with_app}");
    // App 退出了：没查成的那一条不算了，新版本照样说
    drop(app);
    relay::publish(&a);
    let closed = wait_for("App 关了：手机上不再说后台刷新没查成", secs(30), || {
        g.rows().into_iter().find(|r| r["pid"].str() == pid && r.get("sid").is_none() && r["status"]["problems"].list().len() == 1)
    });
    assert_eq!((closed["status"]["problems"].clone(), closed["status"]["update"].str()), (list![invalid], "3.8.1"), "{closed}");
    // 触发 SafeGuard（docs/dev/push.md「触发 SafeGuard 的通知」）：box 数到 alice 刚触发了两次（cost/safeguard.json）。推来一条，字在手机上写
    a.env.remove("CCA_RISK");
    let last = (fleet::now() * 1000.0) as i64 - 60_000;
    let until = (last + 1_800_000) as f64 / 1000.0;
    let hits = obj! { "e" => obj! { "cyber" => list![last - 600_000, last] } };
    let book = obj! {
        "v" => 1, "since" => fleet::now() - 259_200.0, "own" => obj! { "claude:alice@example.com" => hits }, "far" => obj! {}
    };
    std::fs::create_dir_all(a.cca.join("cost")).unwrap_or_else(|e| panic!("{e}"));
    fsx::write(a.cca.join("cost").join("safeguard.json"), json::dumps(&book, &Style::default()));
    relay::publish(&a);
    let slow = opened(&g, &fx, &gw.sandbox.wait_seen(4, secs(30)).remove(3).body);
    let sg = &slow["safeguard"];
    assert_eq!(relay::cols(sg, &["account", "aid", "tool", "name"]), list![acct["id"].str(), acct["aid"].str(), "claude", "alice"]);
    assert!(
        (sg["until_epoch"].f64() - until).abs() < 1.0 && slow["sid"].str().is_empty() && slow["sound"].str() == "ask",
        "{slow}"
    );
    // 半夜跑的时候，前一次可能是昨天的
    let nth = if sg["today"].f64() > 0.0 { format!("今天第 {} 次，", sg["today"].f64()) } else { String::new() };
    let body = format!("{nth}建议停到 {} 再用", utc_back_time(until, fleet::now()));
    assert_eq!(slow["card"], list!["触发了 SafeGuard", "来自「box」 · alice · Claude", body]);
    // 「账号风控」页、账号页上的次数；同一次的不再推，关了提醒以后次数照样有、不建议停
    let counted = |what: &str, warn: bool| {
        relay::publish(&a);
        wait_for(what, secs(30), || {
            let on = Value::Bool(warn);
            g.rows().into_iter().find(|r| r["pid"].str() == pid && r.get("sid").is_none() && r["status"]["safeguard"]["warn"] == on)
        })
    };
    let on = counted("手机看到触发 SafeGuard 的次数", true);
    let one = &relay::only(&on["status"]["accounts"])["safeguard"];
    assert_eq!(
        (one["n"][3].f64(), one["mins"].f64(), one["next"].f64(), one["kinds"].clone()),
        (2.0, 30.0, 60.0, list![list!["cyber", "网络安全", 2]]),
        "{on}"
    );
    fsx::write(a.cca.join("config.json"), "{\"risk\": {\"safeguard\": false}}");
    let off = counted("手机看到关了提醒", false);
    let quiet = &relay::only(&off["status"]["accounts"])["safeguard"];
    assert_eq!((quiet["n"][3].f64(), quiet["until"].clone()), (2.0, Value::Null), "{off}");
    assert_eq!(off["status"]["risk_settings"]["safeguard"], list![false, true], "{off}");
    std::thread::sleep(secs(2));
    assert_eq!(gw.sandbox.seen().len(), 4, "同一次触发只推一条");
}

/// 假的界面 App（status.rs 的 watched 照进程认：~/Applications/cca.app/Contents/MacOS/cca 在跑）：拷一份 /bin/sleep 过去起着，丢掉时停掉
struct FakeApp(Child);

impl FakeApp {
    fn start(home: &Path) -> FakeApp {
        let exe = home.join("Applications").join("cca.app").join("Contents").join("MacOS").join("cca");
        std::fs::create_dir_all(exe.parent().expect("有上一层")).unwrap_or_else(|e| panic!("{e}"));
        std::fs::copy("/bin/sleep", &exe).unwrap_or_else(|e| panic!("拷 /bin/sleep：{e}"));
        let child = Cmd::new(&exe).arg("300").stdin(Stdio::Null).stdout(Stdio::Null).stderr(Stdio::Null).spawn();
        FakeApp(child.unwrap_or_else(|e| panic!("起假的 App：{e}")))
    }
}

/// 像通知扩展那样解开推来的那一份（ccaguest push-open；时区是 UTC，字里的钟点照它写）
fn opened(g: &Guest, fx: &Base, body: &[u8]) -> Value {
    let file = fx.d.join(format!("pushed-{}.json", crypto::token_hex(3)));
    fsx::write(&file, body);
    let path = text(&file);
    let r = g.cmd(&["push-open", &path]).env("TZ", "UTC").timeout(secs(90)).output().unwrap_or_else(|e| panic!("{e}"));
    assert_eq!(r.status.py(), 0, "{} {}", r.out(), r.err());
    relay::parsed(&r.out())
}

/// 手机上说的几点恢复（UTC）：和 now 同一天的“09:05”，第二天的“明天 09:05”（只用在半分钟以内的重置时间上）
fn utc_back_time(epoch: f64, now: f64) -> String {
    let (d, n) = (crate::plist::date_from_unix(epoch as i64), crate::plist::date_from_unix(now as i64));
    let clock = format!("{:02}:{:02}", d.hour, d.minute);
    if (d.year, d.month, d.day) == (n.year, n.month, n.day) {
        clock
    } else {
        format!("明天 {clock}")
    }
}
