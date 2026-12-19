//! stripe-fake 目录：假的 Stripe（kit::stripefake 的命令行），给回归里真的授权网关用。
//!
//! 在 目录 下现造证书机构、起一个 HTTPS 的，写出 目录/url、目录/stripe.key（网关的 --stripe-key-file）和 目录/ca.pem（--stripe-ca-cert）；一直跑到
//! 被 kill。目录/pay_after 里写着一个数时，开着的付款页被问过这么多次以后自己付好（0 是头一次问就付好了）；没有这个文件时谁也不付。网关的请求
//! 写得不对的记在 目录/complaints 里，一行一条（好好的一次运行没有这个文件）。

use kit::stripefake::{self, FakeStripe};
use std::path::Path;
use std::time::Duration;

pub const CMDS: &[(&str, crate::Run)] = &[("stripe-fake", run)];

fn run(args: &[String]) -> i32 {
    let [dir] = args else {
        return crate::trap::usage_with("stripe-fake", args, "要一个目录", "\n用法：cca-test stripe-fake 目录");
    };
    let dir = Path::new(dir);
    let fake = FakeStripe::start(dir);
    let write = |name: &str, text: &str| std::fs::write(dir.join(name), text).unwrap_or_else(|e| panic!("写不了 {name}：{e}"));
    write("stripe.key", &format!("{}\n", stripefake::KEY));
    write("url", &format!("{}\n", fake.url)); // 最后写：等它出现就是都好了
    loop {
        let after = std::fs::read_to_string(dir.join("pay_after")).ok().and_then(|s| s.trim().parse().ok());
        fake.state().pay_after = after;
        let wrong = fake.complaints();
        if !wrong.is_empty() {
            write("complaints", &(wrong.join("\n") + "\n"));
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}
