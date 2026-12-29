//! 三种工具（模型叫 Claude、ChatGPT、Gemini，终端里的程序叫 Claude Code、Codex、Antigravity）各自的账号表、目录和叫法：原来的
//! `Tool` / `CodexTool` / `AgyTool`。
//!
//! 取值不同的属性是 `Tool` 的字段，做法不同的方法（`email`、`run_args`、`settings_problems`……）按 `kind` 分派，
//! 写在各自的模块里（见 `impl Tool` 的其余部分）。当前管的是哪个工具（原来的全局变量 `T`）用 `t()` 取，
//! `Using::tool(…)` 临时换一个（原来的 `with using(工具)`）。

use super::base::{AGY_RESTRICTED, CCA_HOME, CLAUDE_RESTRICTED, CODEX_RESTRICTED, HOME};
use crate::py::obj::{Dict, V};
use crate::py::path;
use crate::py::proc::getenv;
use crate::py::{die, R};
use crate::re;
use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::LazyLock;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Claude,
    Codex,
    Agy,
}

pub struct Tool {
    pub kind: Kind,
    pub name: &'static str,
    /// 模型的名字（说账号、额度、套餐时用；说终端里的程序用 `product`）：Claude、ChatGPT、Gemini（账号表、提示里的「X 账号」，`_gui state` 的 `label`）
    pub label: &'static str,
    /// 提示里的命令前缀：`cca`、`cca codex`、`cca agy`
    pub cmd: &'static str,
    /// 账号表
    pub table: String,
    /// 账号目录都在 sroot/accounts/ 下
    pub sroot: String,
    /// 共享主目录（~/.claude、~/.codex、~/.gemini）
    pub master: String,
    /// 主目录里还没有也先建好、并在账号目录里链接的共享目录
    pub precreate: &'static [&'static str],
    /// 共享条目所在的子目录（相对主目录；空的是只共享顶层的条目）
    pub nests: &'static [&'static str],
    /// 共享配置（三方合并）：主目录里还没有时也记进基线
    pub config_names: &'static [&'static str],
    /// 账号目录里交给工具的配置目录（CLAUDE_CONFIG_DIR、CODEX_HOME、--gemini_dir）
    pub sub: &'static str,
    /// 提示里“模型写在哪”
    pub settings_disp: &'static str,
    /// config.json 里这个工具的 ports、last、api_ids…… 放在哪：None 是顶层
    pub state_key: Option<&'static str>,
    /// 钥匙串里第三方 API key 的服务名前缀
    pub kc_prefix: &'static str,
    /// 官方账号记下备查的 API key 的服务名前缀
    pub kc_ref_prefix: &'static str,
    /// 路由器端口池里的账号名前缀
    pub pool_prefix: &'static str,
    /// ~/Applications 里启动器的名字前缀
    pub launcher_prefix: &'static str,
    pub launcher_id: &'static str,
    pub app_label: &'static str,
    /// 桌面 App 主进程命令行里的路径（正则）；没有桌面 App 的是 None
    pub app_proc: Option<&'static str>,
    /// 启动器调用的 cca 子命令
    pub app_cmd: &'static str,
    pub api_fields: &'static [&'static str],
    pub url_example: &'static str,
    /// 出口在受限地区时的提示
    pub region_name: &'static str,
    /// 不能用的地区（地区代码、名字），照这家官方的名单（base.rs 的 CLAUDE_RESTRICTED 这些）
    pub restricted: &'static [(&'static str, &'static str)],
    /// 出口检测：经账号的端口取这个网站看到的 IP 和地区
    pub trace_host: &'static str,
    pub web_url: &'static str,
    pub billing_url: &'static str,
    /// 登录页的域名（补 login_hint）
    pub login_hosts: &'static [&'static str],
    pub login_paths: &'static [&'static str],
    /// 登录时在哪个网站上输登录密码（Team 给的登录密码在账号专属的 Chrome 里自动填，只填在这个域名的页面上：login/fill.rs）；
    /// 空的是这个工具的登录不用密码（Claude：登录邮件里的链接）
    pub pw_host: &'static str,
    /// 邮箱助手认哪几种登录邮件
    pub mail_rules: &'static [&'static str],
    /// 终端里的程序（harness）的名字，说程序本身时用（会话、通知、共享设置、查不了用量、模板）：Claude Code、Codex、Antigravity
    pub product: &'static str,
    /// cca usage --json 的窗口
    pub usage_windows: &'static [&'static str],
    pub update_cmd: &'static str,
    /// 官方安装脚本
    pub install_url: &'static str,
    pub install_shell: &'static str,
    pub has_app: bool,
    pub has_api: bool,
    /// 图形界面显示不显示这个工具的用量（_gui state 的 features.usage、can.usage）。三种都显示：agy 的格式不一样（几组额度，
    /// --json 的 quota_groups，没有 5 小时、本周这些窗口），每周用量每组各记一份（usage_weeks_groups；usage_weeks 是 null）
    pub has_usage: bool,
    pub has_cost: bool,
    /// 会话记录里每次请求既记着要的模型、也记着服务器报的实际回答的模型：能对出「实际模型」（_gui state 的 features.actual_models，
    /// cmd/cost/actual.rs）。只有 Antigravity 的会话库两样都有；Claude Code、Codex 的会话记录里只有一个模型名（docs/dev/parity.md）
    pub has_actual: bool,
    /// 远程启动的模板里另外设的（docs/dev/launch.md「模型、思考强度、快速模式」）：常用的模型（只是给人挑的：写别的也行，工具自己认）、
    /// 思考强度的档位（参数照工具的写法拼：template.rs 的 `knob_args`）、有没有快速模式（Antigravity 1.5.22 没有：docs/dev/parity.md）
    pub models: &'static [&'static str],
    pub efforts: &'static [&'static str],
    pub has_fast: bool,
}

/// 三种工具都认的思考强度（Claude Code 2.1.335 的 `--effort`、Codex 0.173 的 `model_reasoning_effort`、Antigravity 1.5.22 的 `--effort`）
pub const EFFORTS: &[&str] = &["low", "medium", "high", "xhigh", "max"];

/// 开着快速模式时 Claude Code 的别名换成哪个（[`fast_model`]）：别名指向最新的那一代，最新的那一代不一定有快速模式。2026-12-22
/// （Claude Code 2.1.354）`opus` 是 Opus 5.6，它的快速模式在 Anthropic 自己的接口（含订阅）上还没开放，只有 Google Cloud 上有
/// （code.claude.com 的 docs/en/fast-mode）。设置里选的是 `opus` 时 Claude Code 自己留在 Opus 5.5；命令行上给的 `--model opus`
/// 它照用 5.6、按标准速度跑，只在屏幕底下有一行小字。最新的 Opus 有了快速模式就去掉这一行（怎么试：.claude/skills/new-model 的 claude-lab.sh）
pub const FAST_PIN: &[(&str, &str)] = &[("opus", "claude-opus-5-5")];

/// 开着快速模式起 Claude Code 时 `--model` 给什么：别名照 [`FAST_PIN`] 换（`[1m]` 留着），写全了的名字、别的别名原样。第三方 API
/// 账号的别不经这里：它的别名指的是它自己的模型（accounts.rs 的 `ANTHROPIC_DEFAULT_OPUS_MODEL`）
pub fn fast_model(model: &str) -> String {
    let low = model.to_ascii_lowercase();
    let (name, tail) = low.strip_suffix("[1m]").map_or((low.as_str(), ""), |n| (n, "[1m]"));
    match FAST_PIN.iter().find(|(alias, _)| *alias == name) {
        Some((_, full)) => format!("{full}{tail}"),
        None => model.to_string(),
    }
}

pub const CLAUDE_SHARED: &[&str] = &[
    "projects",
    "skills",
    "commands",
    "agents",
    "plugins",
    "todos",
    "tasks",
    "plans",
    "file-history",
    "ide",
    "settings.json",
    "settings.local.json",
    "history.jsonl",
    "CLAUDE.md",
    "CLAUDE.local.md",
    "AGENTS.md",
    "AGENTS.override.md",
    "keybindings.json",
    "rules",
    "output-styles",
    "themes",
    "workflows",
    "agent-memory",
    "agent-memory-local",
    "memory",
    "memories",
    "prompts",
    "hooks",
];
pub const CLAUDE_SHARED_CONFIG: &[&str] = &[
    "settings.json",
    "settings.local.json",
    "keybindings.json",
    "CLAUDE.md",
    "CLAUDE.local.md",
    "AGENTS.md",
    "AGENTS.override.md",
];
pub const PRECREATE: &[&str] =
    &["projects", "skills", "commands", "agents", "plugins", "todos", "tasks", "plans", "file-history", "ide"];
/// ~/.claude.json 里与账号无关、跨账号同步的键；其余（oauthAccount、订阅、功能开关缓存等）留在各账号
pub const SHARED_KEYS: &[&str] = &[
    "projects",
    "mcpServers",
    "githubRepoPaths",
    "hasCompletedOnboarding",
    "lastOnboardingVersion",
    "installMethod",
    "autoUpdates",
    "autoUpdatesProtectedForNative",
    "theme",
    "editorMode",
    "verbose",
    "preferredNotifChannel",
    "autoCompactEnabled",
    "autoConnectIde",
    "autoInstallIdeExtension",
    "diffTool",
    "diffSidebarOpen",
    "showSpinnerTree",
    "fileCheckpointingEnabled",
    "terminalProgressBarEnabled",
    "respectGitignore",
    "hasIdeOnboardingBeenShown",
    "hasSeenAutoDefaultNudge",
    "hasCompletedClaudeInChromeOnboarding",
    "claudeInChromeDefaultEnabled",
    "shiftEnterKeyBindingInstalled",
    "optionAsMetaKeyInstalled",
    "hasUsedBackslashReturn",
    "lastReleaseNotesSeen",
    "tipsHistory",
    "officialMarketplaceAutoInstallAttempted",
    "officialMarketplaceAutoInstalled",
];
pub const CODEX_SHARED: &[&str] = &[
    "config.toml",
    ".env",
    "AGENTS.md",
    "AGENTS.override.md",
    "hooks.json",
    "history.jsonl",
    "session_index.jsonl",
    "sessions",
    "archived_sessions",
    "memories",
    "skills",
    "rules",
    "prompts",
    "plugins",
    "agents",
    "themes",
];
pub const CODEX_PRECREATE: &[&str] = &["sessions", "archived_sessions", "memories", "skills", "rules", "plugins"];
pub const CODEX_SHARED_CONFIG: &[&str] = &["config.toml", "hooks.json", ".env", "AGENTS.md", "AGENTS.override.md"];
/// cca 启动的 codex（以及它的 app-server）都加上：连不上账号的代理时不许改走 macOS 的系统代理，也不许系统代理排在环境变量前面
pub const CODEX_FLAGS: &[&str] = &["--disable", "system_proxy_fallback", "--disable", "respect_system_proxy"];
/// 第三方 API 账号：cca 经 -c 定义的模型服务名
pub const CODEX_PROVIDER: &str = "cca";
/// cca 经 app-server 登录、查用量时报的客户端名：和 codex login 发出的请求一样
pub const CODEX_CLIENT: &str = "codex_cli_rs";
pub const AGY_SHARED: &[&str] = &[
    "GEMINI.md",
    "AGENTS.md",
    "antigravity-cli/conversations",
    "antigravity-cli/brain",
    "antigravity-cli/annotations",
    "antigravity-cli/implicit",
    "antigravity-cli/presence",
    "antigravity-cli/history.jsonl",
    "antigravity-cli/settings.json",
    "antigravity-cli/keybindings.json",
    "antigravity-cli/cache/last_conversations.json",
    // Antigravity App（cca agy app）的：和命令行的同名的几样一样共享，会话的摘要（conversation_summaries.db、
    // agyhub_summaries_proto.pb）、安装的标识（installation_id、antigravity_state.pbtxt）各账号自己的
    "antigravity/conversations",
    "antigravity/brain",
    "antigravity/annotations",
    "antigravity/implicit",
    "antigravity/presence",
    "config/mcp_config.json",
    "config/config.json",
    "config/hooks.json",
    "config/skills.json",
    "config/plugins.json",
    "config/projects",
    "config/skills",
    "config/rules",
    "config/workflows",
    "config/agents",
    "config/plugins",
    "config/GEMINI.md",
    "config/AGENTS.md",
];
pub const AGY_NESTS: &[&str] = &["antigravity-cli", "antigravity-cli/cache", "antigravity", "config"];
pub const AGY_PRECREATE: &[&str] = &[
    "antigravity-cli/conversations",
    "antigravity-cli/brain",
    "antigravity-cli/annotations",
    "antigravity-cli/implicit",
    "antigravity-cli/presence",
    "antigravity/conversations",
    "antigravity/brain",
    "antigravity/annotations",
    "antigravity/implicit",
    "antigravity/presence",
    "config/projects",
];
pub const AGY_SHARED_CONFIG: &[&str] = &[
    "GEMINI.md",
    "AGENTS.md",
    "antigravity-cli/settings.json",
    "antigravity-cli/keybindings.json",
    "config/mcp_config.json",
    "config/config.json",
    "config/hooks.json",
    "config/skills.json",
    "config/plugins.json",
    "config/GEMINI.md",
    "config/AGENTS.md",
];
/// 登录 token：设了 AGY_FILE_ENV 时 agy 存进这个文件（不进钥匙串），cca 只读里面的邮箱和档位。agy 现在用的是不是它见 `agy_token`
pub const AGY_TOKEN: &str = "antigravity-cli/antigravity-oauth-token";
/// agy 1.5.28 起的另一种登录（它叫 unified）：在会话里退出再登录、运行 agy login 得到的。存在登录文件旁边，名字多这一截；cca 用的
/// agy acp --login 还是原来那一种，登好时 agy 自己删掉这一份
pub const AGY_UNIFIED: &str = "-unified";
/// 登录文件旁边的空文件，名字多这一截：在的时候只认 unified 的那一份（没有、坏了也不退回原来的），不在时只认原来的（agy 1.6.0 实测；
/// Antigravity App 的后台服务对它自己的那几个文件也是这样，2.40.0 实测）
pub const AGY_UNIFIED_FLAG: &str = "-unified-session";
/// 给 agy 的 SSH_CONNECTION：它只看有没有，写本机地址不带出真实 IP
pub const AGY_SSH: &str = "127.0.0.1 22 127.0.0.1 22";
/// 让 agy 把登录存成数据目录里的文件（AGY_TOKEN）、不进钥匙串（钥匙串里只有一份，所有账号会共用它）的环境变量，
/// 和 bash 的 agy_env 设的一样（一起改）。AGY_CLI_FORCE_FILE_TOKEN_STORAGE 是 agy 自己的开关（1.5.16 里有，值是 1 或 true；
/// 这一版在 macOS 上要钥匙串锁着才认 SSH 会话）；SSH_CONNECTION 是以前的做法（1.5.5 看到 SSH 会话就存文件），留给不认开关的版本
pub const AGY_FILE_ENV: [(&str, &str); 2] = [("SSH_CONNECTION", AGY_SSH), ("AGY_CLI_FORCE_FILE_TOKEN_STORAGE", "1")];

/// 数据目录（gemini）里 agy 现在用的登录文件（不一定在），是不是 unified 的
pub fn agy_token(gemini: &str) -> (String, bool) {
    let p = path::join(gemini, AGY_TOKEN);
    if path::exists(&format!("{p}{AGY_UNIFIED_FLAG}")) {
        (format!("{p}{AGY_UNIFIED}"), true)
    } else {
        (p, false)
    }
}

/// agy 的档位 ID → (叫法, 档位)。登录 token 里的 user_tier（1.5.5）是 ID，状态栏 JSON 里的 plan_tier 是叫法（真的账号上是全名，
/// 像 Google AI Ultra），都按这张表认（usage.rs 的 `agy_plan_of`）。叫法不带 Google AI：和 Claude、ChatGPT 的套餐名一样简短。
/// Google AI Plus 比 Pro 便宜一档，和 ChatGPT 的 Go 一样算 entry
pub const AGY_TIERS: &[(&str, &str, &str)] = &[
    ("free-tier", "Free", "entry"),
    ("legacy-tier", "Legacy", "standard"),
    ("standard-tier", "Standard", "standard"),
    ("g1-plus-tier", "Plus", "entry"),
    ("g1-pro-tier", "Pro", "standard"),
    ("g1-ultra-tier", "Ultra", "premium"),
];

/// 端口池里先 Claude、再 Codex、最后 agy：只有 Claude 账号时，路由器上的内容和以前逐字节一样。顺序不能变
pub static TOOLS: LazyLock<[Tool; 3]> = LazyLock::new(|| {
    let home = |p: &str| path::join(&HOME, p);
    let cca = |p: &str| path::join(&CCA_HOME, p);
    [
        Tool {
            kind: Kind::Claude,
            name: "claude",
            label: "Claude",
            cmd: "cca",
            table: cca("accounts.json"),
            sroot: CCA_HOME.clone(),
            master: home(".claude"),
            precreate: PRECREATE,
            nests: &[],
            config_names: CLAUDE_SHARED_CONFIG,
            sub: "claude",
            settings_disp: "~/.claude/settings.json",
            state_key: None,
            kc_prefix: "cca-api-",
            kc_ref_prefix: "cca-ref-",
            pool_prefix: "",
            launcher_prefix: "Claude ",
            launcher_id: "local.cca.launcher.",
            app_label: "Claude App",
            app_proc: Some(r"Contents/MacOS/Claude "),
            app_cmd: "app",
            api_fields: &["base_url", "model", "node", "env", "key", "id"],
            url_example: "https://api.example.com/anthropic",
            region_name: "Claude",
            restricted: CLAUDE_RESTRICTED,
            trace_host: "claude.ai",
            web_url: "https://claude.ai/",
            billing_url: "https://platform.claude.com/settings/billing",
            login_hosts: &["claude.com", "claude.ai", "platform.claude.com", "console.anthropic.com"],
            login_paths: &["/oauth/authorize"],
            pw_host: "",
            mail_rules: &["claude-login"],
            product: "Claude Code",
            usage_windows: &["five_hour", "seven_day", "seven_day_opus", "seven_day_sonnet", "seven_day_oauth_apps"],
            update_cmd: "claude update",
            install_url: "https://claude.ai/install.sh",
            install_shell: "bash",
            has_app: true,
            has_api: true,
            has_usage: true,
            has_cost: true,
            has_actual: false,
            // 别名（指向最新的那一代：出了新版本不用改这里，快速模式的例外在 FAST_PIN），也可以写完整的名字（claude-opus-5-6 这样）
            models: &["fable", "opus", "sonnet", "haiku"],
            efforts: EFFORTS,
            has_fast: true,
        },
        Tool {
            kind: Kind::Codex,
            name: "codex",
            label: "ChatGPT",
            cmd: "cca codex",
            table: cca("codex.json"),
            sroot: cca("codex"),
            master: home(".codex"),
            precreate: CODEX_PRECREATE,
            nests: &[],
            config_names: CODEX_SHARED_CONFIG,
            sub: "codex",
            settings_disp: "~/.codex/config.toml",
            state_key: Some("codex"),
            kc_prefix: "cca-codex-api-",
            kc_ref_prefix: "cca-codex-ref-",
            pool_prefix: "codex-",
            launcher_prefix: "ChatGPT ",
            launcher_id: "local.cca.launcher.codex.",
            app_label: "ChatGPT App",
            app_proc: Some(r"Contents/MacOS/(?:ChatGPT|Codex) "),
            app_cmd: "codex app",
            api_fields: &["base_url", "model", "node", "key", "id"],
            url_example: "https://api.example.com/v1",
            region_name: "OpenAI",
            restricted: CODEX_RESTRICTED,
            trace_host: "chatgpt.com",
            web_url: "https://chatgpt.com/",
            billing_url: "https://platform.openai.com/settings/organization/billing/overview",
            login_hosts: &["auth.openai.com"],
            login_paths: &["/oauth/authorize"],
            pw_host: "auth.openai.com",
            mail_rules: &["openai-code"],
            product: "Codex",
            usage_windows: &["five_hour", "seven_day"],
            update_cmd: "codex update",
            install_url: "https://chatgpt.com/codex/install.sh",
            install_shell: "sh",
            has_app: true,
            has_api: true,
            has_usage: true,
            has_cost: true,
            has_actual: false,
            // Codex 0.178 的模型表里列出来的（照它的先后，2026-12-16）；/model 里看得到的都能写。模型检测要每个系列排在最前面的
            // 那个（verdict.rs 的 request_model）：加了一个系列的新版本，检测就改成查它
            models: &[
                "gpt-6.3-astra",
                "gpt-6.2-astra",
                "gpt-6.2-sol",
                "gpt-6.1-terra",
                "gpt-6.1-sol",
                "gpt-6-astra",
                "gpt-6-sol",
                "gpt-6-luna",
                "gpt-5.6-luna",
            ],
            efforts: EFFORTS,
            has_fast: true,
        },
        Tool {
            kind: Kind::Agy,
            name: "agy",
            label: "Gemini",
            cmd: "cca agy",
            table: cca("agy.json"),
            sroot: cca("agy"),
            master: home(".gemini"),
            precreate: AGY_PRECREATE,
            nests: AGY_NESTS,
            config_names: AGY_SHARED_CONFIG,
            sub: "gemini",
            settings_disp: "~/.gemini/antigravity-cli/settings.json",
            state_key: Some("agy"),
            kc_prefix: "cca-agy-api-",
            kc_ref_prefix: "cca-agy-ref-",
            pool_prefix: "agy-",
            launcher_prefix: "Antigravity ",
            launcher_id: "local.cca.launcher.agy.",
            app_label: "Antigravity App",
            app_proc: Some(r"Contents/MacOS/Antigravity "),
            app_cmd: "agy app",
            api_fields: &[],
            url_example: "",
            region_name: "Google",
            restricted: AGY_RESTRICTED,
            trace_host: "www.cloudflare.com",
            web_url: "https://gemini.google.com/",
            // Google AI Pro / Ultra 附带的 Google Developer Program 权益（每月的 Google Cloud 额度）在这里领、看余额（页面现在叫 Google Builders Hub 的福利页）
            billing_url: "https://me.developers.google.com/benefits",
            login_hosts: &["accounts.google.com"],
            login_paths: &["/o/oauth2/auth", "/o/oauth2/v2/auth"],
            pw_host: "accounts.google.com",
            mail_rules: &["google-code"],
            product: "Antigravity",
            usage_windows: &[],
            update_cmd: "agy update",
            install_url: "https://antigravity.google/cli/install.sh",
            install_shell: "bash",
            has_app: true,
            has_api: false,
            has_usage: true,
            has_cost: true,
            has_actual: true,
            // 1.5.22 里有的几个，加上官方文档的模型表里后来多出来的（Gemini Helium，2026-12-22，名字照那一页 --model 的例子）。登录的
            // 方式不同，能用的也不同：agy models 看全部
            models: &[
                "gemini-4-neon",
                "gemini-helium",
                "gemini-4-hydrogen",
                "gemini-4-carbon",
                "gemini-4-argon",
                "claude-opus-5-5",
                "claude-sonnet-5-5",
            ],
            efforts: EFFORTS,
            has_fast: false,
        },
    ]
});

pub fn claude() -> &'static Tool {
    &TOOLS[0]
}

pub fn codex() -> &'static Tool {
    &TOOLS[1]
}

pub fn agy() -> &'static Tool {
    &TOOLS[2]
}

/// `TOOLS`
pub fn tools() -> &'static [Tool; 3] {
    &TOOLS
}

/// 当前工具在 TOOLS 里的位置（原来的全局变量 `T`）：整个进程一个（进程开头选好，另起的线程读到的也是它），`usize::MAX` 是还没选（当 claude）
#[cfg(not(test))]
mod current {
    use std::sync::atomic::{AtomicUsize, Ordering};

    static AT: AtomicUsize = AtomicUsize::new(usize::MAX);

    pub fn get() -> usize {
        AT.load(Ordering::Relaxed)
    }

    pub fn set(i: usize) {
        AT.store(i, Ordering::Relaxed);
    }

    /// 换成 i，返回原来的
    pub fn swap(i: usize) -> usize {
        AT.swap(i, Ordering::Relaxed)
    }
}

/// 单元测试里一个线程一个：`cargo test` 把各个用例放在同一个进程的不同线程里同时跑，整个进程共用一个的话，一个用例
/// `Using::tool` 换了工具，别的用例那一会儿读到的也是它；两个用例的 `Using` 交错着放开时，后放开的换回去的是前一个换上的，
/// 之后读到的一直是错的（`cost::agy` 的 `clobbered_logs_lose_ids_but_never_invent_one` 在 Linux 上十遍里有三遍就是这样没过）。
/// 所以用例另起的线程读到的是没选过的（claude），不是起它的那个线程换上的：线程里要用当前工具的，在线程里自己
/// `Using::tool`（2026-12-29 在 macOS、Linux 上各查过一遍：现有的单元测试里没有哪个另起的线程读它）
#[cfg(test)]
mod current {
    use std::cell::Cell;

    thread_local! {
        static AT: Cell<usize> = const { Cell::new(usize::MAX) };
    }

    pub fn get() -> usize {
        AT.get()
    }

    pub fn set(i: usize) {
        AT.set(i);
    }

    pub fn swap(i: usize) -> usize {
        AT.replace(i)
    }
}

/// 进程开头照 `CCA_TOOL` 选当前工具（没设是 claude）；认不出就报错退出
pub fn init_current() -> R<()> {
    let name = getenv("CCA_TOOL").filter(|s| !s.is_empty()).unwrap_or_else(|| "claude".into());
    match TOOLS.iter().position(|x| x.name == name) {
        Some(i) => {
            current::set(i);
            Ok(())
        }
        None => die(format!("cca(py): 未知工具 {name}")),
    }
}

/// 当前工具（原来的 `T`）
pub fn t() -> &'static Tool {
    let i = current::get();
    &TOOLS[if i == usize::MAX { 0 } else { i }]
}

thread_local! {
    /// 各工具的第三方 API 账号：账号表的键 → id（原来的 `Tool.ids`）
    static IDS: RefCell<[HashMap<String, String>; 3]> = RefCell::new(Default::default());
    /// 读进来的各工具账号表（工具名 → 表）；格式不对、读不了的不在里面
    static TABS: RefCell<[Option<Dict>; 3]> = const { RefCell::new([None, None, None]) };
    /// 各工具账号表的问题
    static ERRS: RefCell<[Option<Vec<String>>; 3]> = const { RefCell::new([None, None, None]) };
    /// 账号目录里的 .claude.json，一次进程里只读一次（原来的 `ACCT_JSON`，按账号的键记；换工具时清掉）
    static ACCT_JSON: RefCell<HashMap<String, Dict>> = RefCell::new(HashMap::new());
}

/// `ACCT_JSON.get(key)`
pub fn acct_json_cached(key: &str) -> Option<Dict> {
    ACCT_JSON.with(|m| m.borrow().get(key).cloned())
}

/// `ACCT_JSON[key] = j`
pub fn acct_json_store(key: &str, j: &Dict) {
    ACCT_JSON.with(|m| m.borrow_mut().insert(key.to_string(), j.clone()));
}

/// `ACCT_JSON.clear()`
pub fn acct_json_clear() {
    ACCT_JSON.with(|m| m.borrow_mut().clear());
}

impl Tool {
    /// 账号目录名对应的账号目录：名字要像账号目录名、目录要在。钩子、状态栏的命令从参数里拿到账号目录名，只碰 cca 自己的账号目录
    pub fn account_dir(&self, id: &str) -> Option<String> {
        re!(r"[a-z0-9][a-z0-9-]{0,63}").fullmatch(id)?;
        let dir = path::join_all(&[&self.sroot, "accounts", id]);
        path::isdir(&dir).then_some(dir)
    }

    pub fn index(&self) -> usize {
        self.kind as usize
    }

    /// `tool is T`
    pub fn is_current(&self) -> bool {
        self.kind == t().kind
    }

    /// `tool.ids.get(key)`
    pub fn id_of(&self, key: &str) -> Option<String> {
        IDS.with(|m| m.borrow()[self.index()].get(key).cloned())
    }

    /// `tool.set_ids(t)`：第三方 API 账号的键 → id（改别名时 id 不变，账号目录、钥匙串里的 key 和端口都跟着 id 走）
    pub fn set_ids(&self, table: &Dict) {
        let ids = table
            .items()
            .into_iter()
            .filter_map(|(k, v)| match v.as_dict()?.get("id") {
                Some(V::Str(id)) if !id.is_empty() => Some((k.to_string(), id.to_string())),
                _ => None,
            })
            .collect();
        IDS.with(|m| m.borrow_mut()[self.index()] = ids);
    }

    /// `TABS.get(tool.name)`
    pub fn tab(&self) -> Option<Dict> {
        TABS.with(|m| m.borrow()[self.index()].clone())
    }

    /// `TABS[tool.name] = t` / `TABS.pop(tool.name, None)`
    pub fn set_tab(&self, table: Option<Dict>) {
        TABS.with(|m| m.borrow_mut()[self.index()] = table);
    }

    /// `ERRS.get(tool.name, [])`
    pub fn errs(&self) -> Vec<String> {
        ERRS.with(|m| m.borrow()[self.index()].clone().unwrap_or_default())
    }

    pub fn set_errs(&self, errs: Vec<String>) {
        ERRS.with(|m| m.borrow_mut()[self.index()] = Some(errs));
    }

    /// `ERRS.clear()` 里这个工具的那一份
    pub fn clear_errs(&self) {
        ERRS.with(|m| m.borrow_mut()[self.index()] = None);
    }

    /// `tool.state(c, create)`：config.json 里属于这个工具的那部分（ports、last、api_ids、api_keys、ref_keys、
    /// key_hints、policy_skip）。Claude 的就是 c 自己。别的工具那一节不在（或不是字典）时给一个新的空字典：
    /// create 时接到 c 上，否则不接（往里写的东西不会进 c，原来就是这样）
    pub fn state(&self, c: &Dict, create: bool) -> Dict {
        let Some(key) = self.state_key else {
            return c.clone();
        };
        let s = match c.dict(key) {
            Some(s) => s,
            None => {
                let s = Dict::new();
                if create {
                    c.set(key, &s);
                }
                s
            }
        };
        s.setdefault("ports", Dict::new());
        s.setdefault("last", "");
        s
    }

    /// 账号目录里的这个条目链接到共享主目录吗
    pub fn shares(&self, n: &str) -> bool {
        match self.kind {
            Kind::Claude => CLAUDE_SHARED.contains(&n),
            Kind::Codex => CODEX_SHARED.contains(&n) || codex_profile_file(n),
            Kind::Agy => AGY_SHARED.contains(&n),
        }
    }

    pub fn shared_config(&self, n: &str) -> bool {
        match self.kind {
            Kind::Claude => CLAUDE_SHARED_CONFIG.contains(&n),
            Kind::Codex => CODEX_SHARED_CONFIG.contains(&n) || codex_profile_file(n),
            Kind::Agy => AGY_SHARED_CONFIG.contains(&n),
        }
    }
}

/// 换掉当前工具，离开作用域时换回来（原来的 `with using(工具)`）。按键缓存的 .claude.json 跟着清掉：
/// 同一个邮箱可以既是 Claude 账号又是 Codex 账号
pub struct Using {
    prev: usize,
    /// 在哪个线程换的，就在哪个线程换回来（按键的缓存、单元测试里的当前工具都是一个线程一个）：不能送到别的线程
    _here: std::marker::PhantomData<*const ()>,
}

impl Using {
    pub fn tool(tool: &Tool) -> Using {
        let prev = current::swap(tool.index());
        acct_json_clear();
        Using { prev, _here: std::marker::PhantomData }
    }
}

impl Drop for Using {
    fn drop(&mut self) {
        current::set(self.prev);
        acct_json_clear();
    }
}

/// Codex 的 profile 文件名（`名字.config.toml`，不在子目录里、不以点开头）
pub fn codex_profile_file(name: &str) -> bool {
    path::basename(name) == name && !name.starts_with('.') && name.ends_with(".config.toml")
}

/// 选择的 profile 必须是会被发现并校验的同目录配置；允许 Unicode 和空格
pub fn codex_profile_name(name: &str) -> bool {
    !name.is_empty()
        && !name.chars().any(|c| (c as u32) < 0x20 || c == '\u{7f}')
        && codex_profile_file(&format!("{name}.config.toml"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dict;

    /// 各工具的受限地区照各家自己的名单（base.rs 里写着出处）：两个大写字母、不重复；三家都不能用的那几个三份都有，
    /// 各家不一样的地方分得开
    #[test]
    fn restricted_regions_per_tool() {
        let lists = [claude().restricted, codex().restricted, agy().restricted];
        for l in lists {
            for (i, (cc, name)) in l.iter().enumerate() {
                assert!(cc.len() == 2 && cc.chars().all(|c| c.is_ascii_uppercase()), "{cc}");
                assert!(!name.is_empty() && !l[..i].iter().any(|(x, _)| x == cc), "{cc}");
            }
        }
        let has = |l: &[(&str, &str)], cc: &str| l.iter().any(|(x, _)| *x == cc);
        for cc in ["CN", "RU", "KP", "IR", "CU", "BY"] {
            assert!(lists.iter().all(|l| has(l, cc)), "{cc}");
        }
        let [c, x, g] = lists;
        assert!(has(c, "HK") && has(x, "HK") && !has(g, "HK"));
        assert!(has(c, "MO") && has(x, "MO") && !has(g, "MO"));
        assert!(has(c, "MM") && !has(x, "MM") && has(g, "MM"));
        assert!(has(c, "VE") && has(x, "VE") && !has(g, "VE"));
        assert!(has(c, "SY") && has(x, "SY") && !has(g, "SY"));
        assert!(!has(c, "MD") && !has(x, "MD") && has(g, "MD"));
        assert!(has(c, "YE") && !has(x, "YE") && !has(g, "YE"));
        assert!(has(c, "XK") && has(x, "XK") && !has(g, "XK"));
    }

    /// 开着快速模式时别名换成有快速模式的那一代，`[1m]` 留着；写全了的、别的别名不动
    #[test]
    fn fast_mode_keeps_an_opus_that_has_it() {
        let Some((_, opus)) = FAST_PIN.iter().find(|(a, _)| *a == "opus") else { return };
        assert_eq!(fast_model("opus"), *opus);
        assert_eq!(fast_model("opus[1m]"), format!("{opus}[1m]"));
        assert_eq!(fast_model("Opus[1M]"), format!("{opus}[1m]"));
        for same in ["fable", "sonnet", "haiku", "opusplan", "claude-opus-5-6", "claude-opus-5-6[1m]", "kimi-k3", ""] {
            assert_eq!(fast_model(same), same);
        }
        for (alias, full) in FAST_PIN {
            assert!(claude().models.contains(alias) && full.starts_with(&format!("claude-{alias}-")), "{alias} → {full}");
        }
    }

    #[test]
    fn state_semantics() {
        let c = dict! { "ports" => dict! { "a" => 7901 } };
        assert!(claude().state(&c, false).same(&c));
        let s = codex().state(&c, false);
        s.set("last", "x");
        assert!(!c.has("codex")); // 没接上：写的东西不进 c
        let s = codex().state(&c, true);
        s.dict("ports").unwrap().set("k", 7902);
        assert_eq!(c.dict("codex").unwrap().dict("ports").unwrap().get("k").unwrap().as_int(), Some(7902));
        assert_eq!(c.dict("codex").unwrap().str("last").as_deref(), Some(""));
    }

    #[test]
    fn ids_and_shares() {
        let table =
            dict! { "官方(me@example.com)" => "US-A", "api1" => dict! { "id" => "api1-x" }, "api2" => dict! { "id" => "" } };
        codex().set_ids(&table);
        assert_eq!(codex().id_of("api1").as_deref(), Some("api1-x"));
        assert_eq!(codex().id_of("api2"), None);
        assert_eq!(claude().id_of("api1"), None);
        assert!(claude().shares("projects") && !claude().shares(".credentials.json"));
        assert!(codex().shares("work.config.toml") && !codex().shares(".hidden.config.toml") && !codex().shares("a/b.config.toml"));
        assert!(agy().shared_config("config/GEMINI.md") && !agy().has_api);
        assert!(codex_profile_name("工作 1") && !codex_profile_name("a\nb") && !codex_profile_name(""));
    }

    #[test]
    fn profile_names_match_discovery() {
        // tests/isolation_settings.rs 的 profile_names_match_discovery_and_cannot_escape_checked_files：能选的 profile 就是
        // ~/.codex 里会被找到、照样校验的那个文件，名字逃不出这个目录。后两项是原来的 Python 给的：
        // codex_profile_file(名字 + '.config.toml')、codex_profile_name(名字)
        for (name, file, selectable) in [
            ("deep-review", true, true),
            ("工作 配置", true, true),
            ("review.v2", true, true),
            ("with spaces", true, true),
            ("../outside", false, false),
            ("/tmp/outside", false, false),
            ("nested/profile", false, false),
            (".hidden", false, false),
            ("", false, false),
            // 控制字符：文件找得到，但不能选
            ("bad\nname", true, false),
            ("a\tb", true, false),
            ("a\u{7f}b", true, false),
            ("tab\u{1f}", true, false),
            ("a\u{80}b", true, true),
            ("x.config.toml", true, true),
            ("a/", false, false),
            ("..", false, false),
            (".", false, false),
            (" ", true, true),
            ("é", true, true),
            ("trailing.", true, true),
        ] {
            assert_eq!(codex_profile_file(&format!("{name}.config.toml")), file, "{name:?}");
            assert_eq!(codex_profile_name(name), selectable, "{name:?}");
        }
        for (file, want) in [
            ("deep-review.config.toml", true),
            ("工作 配置.config.toml", true),
            (".config.toml", false),
            (".hidden.config.toml", false),
            ("config.toml", false),
            ("a/b.config.toml", false),
            ("/abs.config.toml", false),
            ("x.config.toml/", false),
            ("notes.toml", false),
            ("x.config.toml.bak", false),
            ("X.CONFIG.TOML", false),
        ] {
            assert_eq!(codex_profile_file(file), want, "{file:?}");
        }
    }

    #[test]
    fn using_restores() {
        assert_eq!(t().name, "claude");
        {
            let _g = Using::tool(agy());
            assert_eq!(t().name, "agy");
            assert!(agy().is_current());
        }
        assert_eq!(t().name, "claude");
    }

    #[test]
    fn tests_running_side_by_side_keep_their_own_tool() {
        // `cargo test` 把各个用例放在同一个进程的不同线程里同时跑：别的线程一直在换当前工具，这个线程读到的只是它自己换的
        // （单元测试里当前工具是一个线程一个，见 `current`）
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::Arc;
        let (stop, going) = (Arc::new(AtomicBool::new(false)), Arc::new(AtomicUsize::new(0)));
        let others: Vec<_> = (0..4usize)
            .map(|n| {
                let (stop, going) = (stop.clone(), going.clone());
                std::thread::spawn(move || {
                    let (mut rounds, mut own) = (0usize, true);
                    while !stop.load(Ordering::Relaxed) {
                        let tool = &tools()[(n + rounds) % 3];
                        let _g = Using::tool(tool);
                        own &= t().name == tool.name;
                        rounds += 1;
                        if rounds == 1 {
                            going.fetch_add(1, Ordering::Relaxed);
                        }
                    }
                    (rounds, own, t().name)
                })
            })
            .collect();
        while going.load(Ordering::Relaxed) < others.len() {
            std::thread::yield_now();
        }
        let steady = |name: &str| (0..100_000).all(|_| t().name == name);
        assert!(steady("claude"), "没换过的时候");
        {
            let _g = Using::tool(agy());
            assert!(steady("agy"), "换成 agy 以后");
            {
                let _g = Using::tool(codex());
                assert!(steady("codex"), "里面再换一层");
            }
            assert!(steady("agy"), "里面那一层放开以后");
        }
        assert!(steady("claude"), "都放开以后");
        stop.store(true, Ordering::Relaxed);
        for h in others {
            let (rounds, own, after) = h.join().unwrap();
            assert!(rounds > 0 && own, "别的线程自己换的自己读得到（{rounds} 轮）");
            assert_eq!(after, "claude", "它们放开以后也换回来了");
        }
    }
}
