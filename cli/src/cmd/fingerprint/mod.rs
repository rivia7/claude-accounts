//! 模型检测（降智检测）：检查账号的旗舰、次旗舰模型是不是真的（Claude 的 Fable、Opus，GPT 的 Astra、Sol，Gemini 的 Carbon、Neon）。
//! 让模型写三百来个 1～355 之间的数，数的分布和先后像指纹，和参考库里各模型的比（lm-detector 的做法）。
//!
//! 打分移植自 lm-detector（https://github.com/Ikaleio/lm-detector，MIT 许可，Copyright (c) 2026 xqy2006；许可全文在同目录的
//! LICENSE-lm-detector，templates.json 是它的原样拷贝）：features、ranker、codec、data、analysis、challenge 照它的 Rust SDK，
//! 和它的一致性数据逐项对得上（tests.rs）。采样（sample.rs）、回复用不用得上（reply.rs）和结论（verdict.rs、report.rs）是 cca
//! 自己的。见 docs/dev/fingerprint.md。

pub mod analysis;
pub mod challenge;
pub mod clean;
pub mod codec;
pub mod data;
pub mod features;
pub mod lease;
pub mod limit;
pub mod plans;
pub mod queue;
pub mod ranker;
pub mod reply;
pub mod report;
pub mod sample;
pub mod sync;
pub mod threshold;
pub mod verdict;

use crate::cmd::Cmd;

pub const CMDS: &[Cmd] = &[
    Cmd::all("fp-parts", report::cmd_fp_parts),
    Cmd::all("fp-pack", report::cmd_fp_pack),
    Cmd::all("fp-sample", sample::cmd_fp_sample),
    Cmd::all("fp-unlisted", report::cmd_fp_unlisted),
    Cmd::all("fp-store", report::cmd_fp_store),
    Cmd::all("fp-render", report::cmd_fp_render),
    Cmd::all("fp-gate", limit::cmd_fp_gate),
    Cmd::all("fp-auto", limit::cmd_fp_auto),
    Cmd::all("fp-sync", sync::cmd_fp_sync),
    Cmd::all("fp-threshold", threshold::cmd_fp_threshold),
    Cmd::all("fp-queue", queue::cmd_fp_queue),
];

#[cfg(test)]
mod tests;
