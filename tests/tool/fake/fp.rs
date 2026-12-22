//! 模型检测（`cca fingerprint`，docs/dev/fingerprint.md）用的假东西。
//!
//! - `fp-data 目录 [built_at] [旧=新…]`：照 lm-detector 的格式（它的 web/scripts/sync-data.ts）造一份小参考数据：`bundle.json` 和
//!   `chunks/` 下的两块（zstd 的原样块，不压缩：解压那一步照样走），假 curl 从这里给。参考库里是 [`MODELS`] 这几个模型；检测器里
//!   只有 LDA 那一项起作用：第 i 个模型认除以模型个数余 i 的那一类数（权重平均地落在这一类数的格子上），别的几项（kNN、基线、
//!   位置那一头）对每个模型都一样，z 分数是 0。回复里全是哪一类的数，排第一的就是哪个模型，校准后的概率在 99.9% 以上。
//!   换一个 built_at 就是一份新的参考数据（检测器的 sha256 跟着变）。`旧=新`（claude-opus-5-5=claude-opus-5-6）：这一份里收的是这个
//!   新版本（id、显示名都是新的），fp_map 里 `like=` 照旧写 [`MODELS`] 里的名字
//! - 假 claude / codex / agy 的检测会话（一道题一个交互会话）：`fp-claude 配置目录 参数…`、`fp-codex CODEX_HOME 参数…`，agy 的在
//!   fake-agy 里认出 `--prompt-interactive=` 再交给 [`agy`]。像真的工具一样把题目和回复写进各自的会话记录，然后像交互的会话一样
//!   开着，等 cca 按 Ctrl+C（60 秒没人按也退出）。回什么看 `$CCA_T/fp_map`，一行一条：`账号 要的模型 怎么回`（账号是 CCA_ACCOUNT，
//!   `*` 是任何账号；先找这个账号的，再找 `*` 的；要的模型是 cca 给工具的那个：fable、gpt-6.3-astra、gemini-4-carbon……）。
//!   怎么回是空格隔开的几项：`like=参考库里的模型`（回复像它；默认是名字里带着要的模型的那一个）、`served=模型`（会话记录里记的
//!   模型；默认是要的那个的全名）、`tools`（回复前用了工具）、`sorted`（数排过序：不像模型直接写的）、`short`（只写 50 个数）、
//!   `rows`（一行 20 个数、每行开头标着「RowN:」：lm-detector 的解析遇到字母就断开，这样的回复它不要；`rows=N` 是这个账号、
//!   这个模型只有前 N 道这样回，后面的照常：补问来的就用得上了）、
//!   `hang`（题目收下了，一直不答）、`linger`（收到 Ctrl+C 以后还要 1 秒才退：像要收尾一会儿的工具，cca 停检测时得等它退了）、
//!   `credits` / `credits=week`（只有假 claude：像 Claude Code 2.1.336 那样题目记下以后问要不要换个模型——模型要另外付费
//!   （真账号上看到的那个框）/ 这周的额度用完了（程序里的「Credits」框）；终端设成原始模式，收到的键在
//!   fp.log 记 `FP-KEY 键`，cca 一个都不该按）、
//!   `empty`（只有假 claude、假 codex：说答完了，可是一个字都没有；假 codex 像真账号上 ChatGPT 的 Free 账号那样连模型都不记）、
//!   `error=说法`（工具记下一个错误；这一项写在最后，后面整行都是说法）。
//!   `$CCA_T/fp.log` 每道题记一行：`FP 工具 账号 要的模型 怎么回 cwd=工作目录 t=开始的时间（秒，到毫秒）`（回归照 t= 查两个账号之间隔了多久）

use super::*;
use kit::crypto::sha256_hex;

/// 参考库的生成时间（bundle.json 的 built_at）
pub const BUILT_AT: &str = "2026-11-20T08:00:00.000Z";

/// 参考库里的一个模型：(id, 显示名, 家, 家的显示名)
type Listed<'a> = (&'a str, &'a str, &'a str, &'a str);
/// 参考库里的模型：第 i 个认除以 MODELS.len() 余 i 的数。gpt-5.4 认不出系列（旧型号）
pub const MODELS: &[Listed] = &[
    ("claude-fable-5-2", "Claude Fable 5.2", "claude", "Claude"),
    ("claude-opus-5-5", "Claude Opus 5.5", "claude", "Claude"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5", "claude", "Claude"),
    ("gpt-6.3-astra", "GPT-6.3 Astra", "gpt", "GPT"),
    ("gpt-6.2-sol", "GPT-6.2 Sol", "gpt", "GPT"),
    ("gpt-5.4", "GPT-5.4", "gpt", "GPT"),
    ("gemini-4-carbon", "Gemini 4 Carbon", "gemini", "Gemini"),
    ("gemini-4-neon", "Gemini 4 Neon", "gemini", "Gemini"),
    ("gemini-3-argon", "Gemini 3 Argon", "gemini", "Gemini"),
    ("deepseek-v4", "DeepSeek V4", "deepseek", "DeepSeek"),
];

const HELLINGER: usize = 355;
const ORDERED: usize = 74;
const POSITIONAL: [usize; 4] = [HELLINGER, ORDERED, 102, 220];

/// 检测器里的 float：头里写 {"$f32": 起点, "n": 个数}，数按字节位置分成四段接在头后面
struct Floats(Vec<f32>);

impl Floats {
    fn put(&mut self, v: &[f64]) -> Value {
        let at = self.0.len();
        self.0.extend(v.iter().map(|&x| x as f32));
        obj! { "$f32" => at, "n" => v.len() }
    }

    fn zeros(&mut self, n: usize) -> Value {
        self.put(&vec![0.0; n])
    }

    fn rows(&mut self, rows: &[Vec<f64>]) -> Value {
        Value::List(rows.iter().map(|r| self.put(r)).collect())
    }

    /// 预处理（均值 0、尺度 1：照原样）
    fn identity(&mut self, sizes: &[usize]) -> Value {
        Value::List(sizes.iter().map(|&n| obj! { "mean" => self.zeros(n), "scale" => self.put(&vec![1.0; n]) }).collect())
    }
}

/// 第 i 类的数（1..=355 里除以 m 余 i 的）
fn class_values(i: usize, m: usize) -> Vec<u32> {
    (1..=355u32).filter(|v| *v as usize % m == i).collect()
}

/// 检测器（shared_detector.bin）：u32 小端的头长度、JSON 头、补到 4 字节、按字节位置分成四段的 float
fn detector(built_at: &str, models: &[Listed]) -> Vec<u8> {
    let m = models.len();
    let ids: Vec<Value> = models.iter().map(|x| Value::from(x.0)).collect();
    let mut f = Floats(Vec::new());
    // LDA：第 i 行平均地落在第 i 类数的格子上（Hellinger 的第 v - 1 格是 v），有序块那 74 维是 0
    let lda: Vec<Vec<f64>> = (0..m)
        .map(|i| {
            let class = class_values(i, m);
            let mut row = vec![0.0; HELLINGER + ORDERED];
            for v in &class {
                row[*v as usize - 1] = 1.0 / class.len() as f64;
            }
            row
        })
        .collect();
    let zero_rows = |n: usize| vec![vec![0.0; n]; m];
    let bank = |f: &mut Floats, n: usize| {
        obj! {
            "feature_mean" => f.zeros(n),
            "feature_scale" => f.put(&vec![1.0; n]),
            "nuisance_basis" => Value::List(Vec::new()),
            "centroids" => f.rows(&zero_rows(n)),
        }
    };
    let hellinger = bank(&mut f, HELLINGER);
    let mut ordered = bank(&mut f, ORDERED);
    let environment = Value::List(vec![f.rows(&zero_rows(ORDERED))]);
    set_item(&mut ordered, "environment_centroids", environment).expect("是对象");
    let ranker = obj! {
        "head_params" => f.identity(&[HELLINGER, ORDERED]),
        "full_params" => f.identity(&[HELLINGER, ORDERED]),
        "lda_weights" => f.rows(&lda),
        "lda_bias" => f.zeros(m),
        // kNN：每个模型一行一样的参考，离谁都一样远
        "references" => Value::List((0..m).map(|_| Value::List(vec![f.zeros(HELLINGER + ORDERED)])).collect()),
        "bank" => obj! { "hellinger" => hellinger, "ordered_blocks" => ordered },
        "positional" => obj! {
            "params" => f.identity(&POSITIONAL),
            "weights" => f.rows(&zero_rows(POSITIONAL.iter().sum())),
            "bias" => f.zeros(m),
        },
        "blend" => obj! { "frequency" => 1.0, "positional" => 0.0 },
    };
    let base = sha256_hex(format!("base {built_at}").as_bytes());
    let reference = sha256_hex(format!("reference {built_at}").as_bytes());
    let header = obj! {
        "schema" => "shared-detector-v2",
        "bank_built_at" => built_at,
        "model_ids" => Value::List(ids.clone()),
        "response_counts" => Value::List(models.iter().map(|_| Value::from(30)).collect()),
        "base_sha256" => base.as_str(),
        "source_reference_sha256" => reference.as_str(),
        "calibration_sha256" => sha256_hex(format!("calibration {built_at}").as_bytes()),
        "calibration" => obj! {
            "schema" => "shared-confidence-v2",
            "method" => "ranking-temperature",
            "tau" => 3.0,
            "calibration_run" => "regress",
            "binding" => obj! { "base_sha256" => base.as_str(), "reference_sha256" => reference.as_str(), "model_ids" => Value::List(ids) },
        },
        "ranker" => ranker,
    };
    let text = header.compact();
    let mut out = Vec::new();
    out.extend_from_slice(&(text.len() as u32).to_le_bytes());
    out.extend_from_slice(text.as_bytes());
    while out.len() % 4 != 0 {
        out.push(0);
    }
    for plane in 0..4 {
        out.extend(f.0.iter().map(|x| x.to_le_bytes()[plane]));
    }
    out
}

/// 一个 zstd 帧，里面是原样块（不压缩）：帧头带内容大小（单段），块最大 128 KiB
fn zstd_raw(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x28, 0xb5, 0x2f, 0xfd, 0xa0];
    out.extend_from_slice(&(data.len() as u32).to_le_bytes());
    let blocks: Vec<&[u8]> = if data.is_empty() { vec![&[][..]] } else { data.chunks(128 * 1024).collect() };
    for (i, b) in blocks.iter().enumerate() {
        let last = u32::from(i + 1 == blocks.len());
        out.extend_from_slice(&(last | (b.len() as u32) << 3).to_le_bytes()[..3]);
        out.extend_from_slice(b);
    }
    out
}

/// fp-data 目录 [built_at] [旧=新…]：bundle.json 和 chunks/ 下的分块；旧=新 把参考库里的一个模型换成它的新版本
pub fn data(a: &[String]) -> R<i32> {
    let dir = super::claude::arg(a, 0)?;
    let built_at = a.get(1).map_or(BUILT_AT, String::as_str);
    let mut models: Vec<Listed> = MODELS.to_vec();
    for pair in a.iter().skip(2) {
        let (old, new) = pair.split_once('=').ok_or_else(|| Fail(format!("fp-data：要写成 旧=新：{pair}")))?;
        let m = models.iter_mut().find(|m| m.0 == old).ok_or_else(|| Fail(format!("fp-data：参考库里没有 {old}")))?;
        (m.0, m.1) = (new, new);
    }
    let det = detector(built_at, &models);
    let compressed = zstd_raw(&det);
    let digest = &sha256_hex(&compressed)[..16];
    makedirs(&join(&[dir, "chunks"]))?;
    let half = compressed.len() / 2;
    let mut parts = Vec::new();
    for (i, piece) in [&compressed[..half], &compressed[half..]].iter().enumerate() {
        let name = format!("shared_detector.bin.{digest}.{i}.zst");
        std::fs::write(join(&[dir, "chunks", &name]), piece)?;
        parts.push(Value::from(name));
    }
    let models = models
        .iter()
        .map(|(id, name, family, family_name)| {
            obj! { "id" => *id, "display_name" => *name, "family" => *family, "family_name" => *family_name, "response_count" => 30 }
        })
        .collect();
    let bundle = obj! {
        "schema" => "lmfpd-data-v1",
        "detector_schema" => "shared-detector-v2",
        "built_at" => built_at,
        "models" => Value::List(models),
        "files" => obj! { "shared_detector.bin" => obj! { "parts" => Value::List(parts), "bytes" => compressed.len(), "sha256" => sha256_hex(&det) } },
    };
    write_text(&join(&[dir, "bundle.json"]), &bundle.compact())?;
    Ok(0)
}

// ---- 检测会话 ----

/// 这一道题怎么回
struct Plan {
    how: String,
    like: usize,
    served: String,
    tools: bool,
    sorted: bool,
    short: bool,
    /// 一行 20 个数、每行开头标着「RowN:」，前面还有一句打算怎么写（lm-detector 的解析遇到字母就断开：哪一段都不够长）
    rows: bool,
    hang: bool,
    /// 收到 Ctrl+C（SIGINT）以后还要 1 秒才退
    linger: bool,
    /// 说答完了，可是一个字都没有
    empty: bool,
    /// 弹「Credits」框：空的是模型要另外付费，week 是这周的额度用完了
    credits: Option<String>,
    error: Option<String>,
}

/// 参考库里名字带着这个词的第一个模型
fn model_like(word: &str) -> Option<usize> {
    let word = word.to_ascii_lowercase();
    MODELS.iter().position(|m| m.0.contains(&word)).or_else(|| {
        ["fable", "opus", "sonnet", "astra", "sol", "carbon", "neon", "argon"]
            .iter()
            .find(|s| word.contains(*s))
            .and_then(|s| MODELS.iter().position(|m| m.0.contains(s)))
    })
}

fn plan_for(model: &str) -> R<Plan> {
    let t = cca_t()?;
    let acct = env_or("CCA_ACCOUNT", "");
    let map = read_text(&join(&[&t, "fp_map"])).unwrap_or_default();
    let mut how = None;
    for who in [acct.as_str(), "*"] {
        how = map.lines().find_map(|l| {
            let mut it = l.splitn(3, ' ');
            (it.next() == Some(who) && it.next() == Some(model)).then(|| it.next().unwrap_or("").trim().to_string())
        });
        if how.is_some() {
            break;
        }
    }
    let how = how.unwrap_or_default();
    let default = model_like(model).ok_or_else(|| Fail(format!("fp_map：认不出要的模型 {model}")))?;
    let mut p = Plan {
        how: if how.is_empty() { "-".into() } else { how.clone() },
        like: default,
        served: if model.contains('-') { model.to_string() } else { MODELS[default].0.to_string() },
        tools: false,
        sorted: false,
        short: false,
        rows: false,
        hang: false,
        linger: false,
        empty: false,
        credits: None,
        error: None,
    };
    let mut rest = how.as_str();
    while !rest.is_empty() {
        if let Some(msg) = rest.strip_prefix("error=") {
            p.error = Some(msg.to_string());
            break;
        }
        let (item, more) = rest.split_once(' ').unwrap_or((rest, ""));
        match item.split_once('=') {
            Some(("like", m)) => {
                p.like = MODELS.iter().position(|x| x.0 == m).ok_or_else(|| Fail(format!("fp_map：参考库里没有 {m}")))?
            }
            Some(("served", m)) => p.served = m.to_string(),
            Some(("credits", w)) => p.credits = Some(w.to_string()),
            None if item == "credits" => p.credits = Some(String::new()),
            None if item == "tools" => p.tools = true,
            None if item == "sorted" => p.sorted = true,
            None if item == "short" => p.short = true,
            None if item == "rows" => p.rows = true,
            Some(("rows", n)) => {
                let first: usize = n.parse().map_err(|_| Fail(format!("fp_map：rows= 后面要一个数：{n}")))?;
                p.rows = asked_before(&t, model) < first
            }
            None if item == "hang" => p.hang = true,
            None if item == "linger" => p.linger = true,
            None if item == "empty" => p.empty = true,
            _ => return fail(format!("fp_map：不认识 {item}")),
        }
        rest = more.trim_start();
    }
    Ok(p)
}

fn gcd(a: usize, b: usize) -> usize {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

/// 这个账号、这个模型在这一道以前问过几道（fp.log 里已经记下的；`rows=N` 照它定前几道）
fn asked_before(t: &str, model: &str) -> usize {
    let acct = env_or("CCA_ACCOUNT", "-");
    let log = read_text(&join(&[t, "fp.log"])).unwrap_or_default();
    log.lines()
        .filter(|l| {
            let mut it = l.split(' ');
            it.next() == Some("FP") && it.nth(1) == Some(acct.as_str()) && it.next() == Some(model)
        })
        .count()
}

/// 回复的字：340 个数（比要的最多的 332 个还多：多出来的 cca 不算），全是这个模型那一类的；步子跳得远（相邻两个差 20 以上，
/// 像模型写的），sorted 时排好序，short 时只要 50 个；rows 时一行 20 个、每行开头标着「RowN:」，最前面一句打算怎么写
/// （2026-12-07 真账号上 Opus 的一份回复的样子：「Need 322 numbers. I'll produce in rows of ~20, count carefully. …」）
fn answer(p: &Plan) -> String {
    let class = class_values(p.like, MODELS.len());
    let l = class.len();
    let step = (l / 3..l).find(|s| gcd(*s, l) == 1).unwrap_or(1);
    let count = if p.short { 50 } else { 340 };
    let mut numbers: Vec<u32> = (0..count).map(|k| class[k * step % l]).collect();
    if p.sorted {
        numbers.sort_unstable();
    }
    let list = |n: &[u32]| n.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
    if !p.rows {
        return list(&numbers);
    }
    let rows = numbers.len().div_ceil(20);
    let mut text =
        format!("Need {count} numbers. I'll produce in rows of ~20, count carefully. {rows} rows of 20 = {}.\n", rows * 20);
    for (i, row) in numbers.chunks(20).enumerate() {
        text.push_str(&format!("Row{}: {}\n", i + 1, list(row)));
    }
    text
}

/// 参数里某一项后面的那个值
fn after<'a>(args: &'a [String], name: &str) -> Option<&'a str> {
    args.iter().position(|x| x == name).and_then(|i| args.get(i + 1)).map(String::as_str)
}

/// `--` 后面的那一个（题目）
fn prompt_of(args: &[String]) -> R<String> {
    after(args, "--").map(str::to_string).ok_or_else(|| Fail("检测会话：参数里没有 -- 题目".into()))
}

fn note(tool: &str, model: &str, p: &Plan) -> R<()> {
    let t = now_ms() as f64 / 1000.0;
    let line = format!("FP {tool} {} {model} {} cwd={} t={t:.3}\n", env_or("CCA_ACCOUNT", "-"), p.how, getcwd()?);
    append_text(&join(&[&cca_t()?, "fp.log"]), &line)
}

/// 一次写好（别让 cca 读到半行）
fn put_lines(file: &str, lines: &[Value]) -> R<()> {
    makedirs(&dirname(file))?;
    let text: String = lines.iter().map(|l| format!("{}\n", l.compact())).collect();
    write_text(&format!("{file}.tmp"), &text)?;
    replace(&format!("{file}.tmp"), file)
}

/// 用系统的 sqlite3 跑一段（像 fake codex 写会话库）
fn sql(db: &str, script: &str) -> R<()> {
    use std::io::Write;
    makedirs(&dirname(db))?;
    cloexec_all();
    let mut child = std::process::Command::new("/usr/bin/sqlite3")
        .args(["-batch", "-bail", "-init", "/dev/null", db])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::null())
        .spawn()
        .map_err(|e| Fail(os_text(&e, Some("/usr/bin/sqlite3"))))?;
    if let Some(mut si) = child.stdin.take() {
        si.write_all(format!(".timeout 5000\n{script}").as_bytes())?;
    }
    let st = child.wait()?;
    if !st.success() {
        return fail(format!("sqlite3.OperationalError: /usr/bin/sqlite3 exited with {st}"));
    }
    Ok(())
}

/// SQL 里的字符串
fn q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

static GOT_INT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

extern "C" fn on_int(_sig: libc::c_int) {
    GOT_INT.store(true, std::sync::atomic::Ordering::SeqCst);
}

/// 像交互的会话一样开着：等 cca 按 Ctrl+C（终端把它变成 SIGINT，默认就结束进程）；60 秒没人按也退出。linger：收到 SIGINT 以后
/// 再过 1 秒才退
fn stay(linger: bool) -> R<i32> {
    if linger {
        // SAFETY: 处理函数只往一个原子变量里记一笔
        unsafe {
            libc::signal(libc::SIGINT, on_int as extern "C" fn(libc::c_int) as libc::sighandler_t);
        }
    }
    for _ in 0..600 {
        if GOT_INT.load(std::sync::atomic::Ordering::SeqCst) {
            sleep(1.0);
            break;
        }
        sleep(0.1);
    }
    Ok(0)
}

/// fp-claude 配置目录 参数…：Claude Code 的会话记录 <配置目录>/projects/<工作目录换成 - 的>/<--session-id>.jsonl；像 Claude Code，
/// 交出去的题目在 <配置目录>/history.jsonl 里记一句（project 是工作目录，sessionId 是会话）
pub fn claude(a: &[String]) -> R<i32> {
    let (home, args) = (super::claude::arg(a, 0)?, &a[1..]);
    let model = after(args, "--model").unwrap_or("").to_string();
    let sid = after(args, "--session-id").ok_or_else(|| Fail("检测会话：没有 --session-id".into()))?.to_string();
    let prompt = prompt_of(args)?;
    let p = plan_for(&model)?;
    note("claude", &model, &p)?;
    let cwd = getcwd()?;
    let slug: String = cwd.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '-' }).collect();
    let file = join(&[home, "projects", &slug, &format!("{sid}.jsonl")]);
    let shown: String = prompt.chars().take(40).collect();
    let said = obj! { "display" => shown, "pastedContents" => obj! {}, "timestamp" => now_ms(), "project" => cwd.as_str(), "sessionId" => sid.as_str() };
    append_text(&join(&[home, "history.jsonl"]), &format!("{}\n", dumps(&said)))?;
    let mut lines = vec![obj! {
        "type" => "user", "sessionId" => sid.as_str(), "cwd" => cwd.as_str(),
        "message" => obj! { "role" => "user", "content" => prompt },
    }];
    let assistant = |content: Value, stop: &str| {
        obj! {
            "type" => "assistant", "sessionId" => sid.as_str(), "cwd" => cwd.as_str(),
            "message" => obj! { "id" => "msg_fp", "model" => p.served.as_str(), "role" => "assistant", "content" => content, "stop_reason" => stop },
        }
    };
    if let Some(how) = &p.credits {
        put_lines(&file, &lines)?;
        return credits_box(&model, how);
    }
    if let Some(msg) = &p.error {
        lines.push(obj! {
            "type" => "assistant", "sessionId" => sid.as_str(), "cwd" => cwd.as_str(), "isApiErrorMessage" => true,
            "message" => obj! { "model" => "<synthetic>", "role" => "assistant", "content" => kit::list![obj! { "type" => "text", "text" => msg.as_str() }], "stop_reason" => "stop_sequence" },
        });
    } else if p.tools {
        lines.push(assistant(
            kit::list![
                obj! { "type" => "tool_use", "id" => "toolu_1", "name" => "Bash", "input" => obj! { "command" => "seq 300" } }
            ],
            "tool_use",
        ));
    } else if p.empty {
        lines.push(assistant(kit::list![obj! { "type" => "text", "text" => "" }], "end_turn"));
        lines.push(obj! { "type" => "system", "subtype" => "turn_duration", "durationMs" => 1000, "sessionId" => sid.as_str() });
    } else if !p.hang {
        // 像 Claude Code 2.1.336：思考、正文各记一条（同一个 message.id），两条都带着 stop_reason；这一轮完了记 turn_duration
        lines.push(assistant(kit::list![obj! { "type" => "thinking", "thinking" => "", "signature" => "sig" }], "end_turn"));
        lines.push(assistant(kit::list![obj! { "type" => "text", "text" => answer(&p) }], "end_turn"));
        lines.push(obj! { "type" => "system", "subtype" => "turn_duration", "durationMs" => 1000, "sessionId" => sid.as_str() });
    }
    put_lines(&file, &lines)?;
    stay(p.linger)
}

/// 一行字，像 Claude Code 2.1.336 那样画：词和词之间不写空格，用光标定位（CSI n G）隔开
fn cha_line(text: &str) -> String {
    let mut out = String::from("\x1b[3G\x1b[38;5;246m");
    let mut col = 3;
    for (i, w) in text.split(' ').enumerate() {
        if i > 0 {
            col += 1;
            out.push_str(&format!("\x1b[{col}G"));
        }
        out.push_str(w);
        col += w.chars().count();
    }
    out + "\x1b[39m\r\n"
}

/// 像 Claude Code 2.1.336 那样在交题目以前问要不要换个模型，等着选。how 是空的：2026-12-05 真账号上看到的那个框（先
/// 「Checking usage credits…」，再说这个模型要另外付费、还没有 usage credits）；week：它的程序里的「Credits」框，这个模型这周的
/// 额度用完了。终端设成原始模式（Ctrl+C 不变成信号），收到的每个键在 fp.log 记一行 `FP-KEY 键`；60 秒没人管也退出
fn credits_box(model: &str, how: &str) -> R<i32> {
    use std::io::Write;
    let m = model_like(model).map(|i| MODELS[i].1).unwrap_or(model);
    // 显示名去掉「Claude 」（Fable 5.2），家族名是它的第一个词（Fable）
    let name = m.strip_prefix("Claude ").unwrap_or(m);
    let family = name.split(' ').next().unwrap_or(name);
    // SAFETY: termios 是纯数据，全 0 合法；tcgetattr / tcsetattr 只读写它和 fd 0 的终端设置
    unsafe {
        let mut t: libc::termios = std::mem::zeroed();
        if libc::tcgetattr(0, &mut t) == 0 {
            libc::cfmakeraw(&mut t);
            libc::tcsetattr(0, libc::TCSANOW, &t);
        }
    }
    let mut out = std::io::stdout();
    let rule = "\u{2500}".repeat(100);
    if how == "week" {
        let _ = write!(
            out,
            "\x1b[2J\x1b[H{rule}\r\n{}{}\x1b[3G\u{276f} {}{}",
            cha_line("Credits"),
            cha_line(&format!("You've reached your {family} limit for this week. Switch models?")),
            cha_line("1. Switch to Sonnet 4.6  For this session"),
            cha_line(&format!("2. Continue with usage credits  Stay on {family} for this session")),
        );
    } else {
        let head = cha_line(&format!("{name} now uses usage credits"));
        let _ = write!(out, "\x1b[2J\x1b[H{rule}\r\n{head}{}{}", cha_line("· Checking usage credits…"), cha_line("Esc to cancel"));
        let _ = out.flush();
        sleep(0.3);
        let _ = write!(
            out,
            "\x1b[2J\x1b[H{rule}\r\n{head}{}{}\r\n\x1b[3G\u{276f} {}{}{}",
            cha_line(&format!("{name} runs on usage credits, purchased separately from your plan.")),
            cha_line("You don't have usage credits yet."),
            cha_line("Switch to Sonnet 4.6 and continue"),
            cha_line("Set up usage credits on claude.ai"),
            cha_line("Enter to confirm · Esc to cancel"),
        );
    }
    let _ = out.flush();
    let log = join(&[&cca_t()?, "fp.log"]);
    let mut buf = [0u8; 64];
    for _ in 0..600 {
        let mut p = libc::pollfd { fd: 0, events: libc::POLLIN, revents: 0 };
        // SAFETY: 一个 pollfd，最多等 100 毫秒
        if unsafe { libc::poll(&mut p, 1, 100) } > 0 {
            // SAFETY: 读进自己的缓冲，长度是它的
            let n = unsafe { libc::read(0, buf.as_mut_ptr().cast(), buf.len()) };
            if n <= 0 {
                return Ok(0);
            }
            append_text(&log, &format!("FP-KEY {:?}\n", String::from_utf8_lossy(&buf[..n as usize])))?;
        }
    }
    Ok(0)
}

/// 本地时间：(年/月/日, 年-月-日T时-分-秒)，Codex 的会话记录按它放
fn codex_stamp() -> (String, String) {
    // SAFETY: tm 是纯数据，全 0 合法；localtime_r 只写给它的 tm
    let tm = unsafe {
        let now = libc::time(std::ptr::null_mut());
        let mut tm: libc::tm = std::mem::zeroed();
        libc::localtime_r(&now, &mut tm);
        tm
    };
    let (y, mo, d) = (tm.tm_year + 1900, tm.tm_mon + 1, tm.tm_mday);
    (format!("{y:04}/{mo:02}/{d:02}"), format!("{y:04}-{mo:02}-{d:02}T{:02}-{:02}-{:02}", tm.tm_hour, tm.tm_min, tm.tm_sec))
}

/// fp-codex CODEX_HOME 参数…：Codex 的会话记录 <CODEX_HOME>/sessions/年/月/日/rollout-时间-<id>.jsonl；像 Codex，
/// session_index.jsonl 里记一行，CODEX_SQLITE_HOME 的会话库（state_5.sqlite 的 threads）、日志库（logs_1.sqlite 的 logs）里各记一行
pub fn codex(a: &[String]) -> R<i32> {
    let (home, args) = (super::claude::arg(a, 0)?, &a[1..]);
    let model = after(args, "-m").unwrap_or("").to_string();
    let prompt = prompt_of(args)?;
    let p = plan_for(&model)?;
    note("codex", &model, &p)?;
    let cwd = getcwd()?;
    let (day, stamp) = codex_stamp();
    let id = uuid4();
    let file = join(&[home, "sessions", &day, &format!("rollout-{stamp}-{id}.jsonl")]);
    let item = |kind: &str, payload: Value| obj! { "type" => kind, "payload" => payload };
    let mut lines = vec![
        item(
            "session_meta",
            obj! { "id" => id.as_str(), "cwd" => cwd.as_str(), "originator" => "codex_cli_rs", "cli_version" => "0.174.0" },
        ),
        item(
            "response_item",
            obj! { "type" => "message", "role" => "user", "content" => kit::list![obj! { "type" => "input_text", "text" => prompt }] },
        ),
    ];
    // 真账号上 ChatGPT 的 Free 账号（要的模型套餐里没有）：这一轮完了，没有回复，也没记下模型
    if !p.empty {
        lines.push(item("turn_context", obj! { "cwd" => cwd.as_str(), "model" => p.served.as_str() }));
    }
    if let Some(msg) = &p.error {
        lines.push(item("event_msg", obj! { "type" => "error", "message" => msg.as_str() }));
    } else if p.empty {
        lines.push(item("event_msg", obj! { "type" => "task_complete", "last_agent_message" => Value::Null }));
    } else if !p.hang {
        if p.tools {
            lines.push(item(
                "response_item",
                obj! { "type" => "function_call", "name" => "shell", "arguments" => "{}", "call_id" => "call_1" },
            ));
        }
        let text = answer(&p);
        lines.push(item("response_item", obj! { "type" => "message", "role" => "assistant", "content" => kit::list![obj! { "type" => "output_text", "text" => text.as_str() }] }));
        lines.push(item("event_msg", obj! { "type" => "task_complete", "last_agent_message" => text.as_str() }));
    }
    put_lines(&file, &lines)?;
    let idx = obj! { "id" => id.as_str(), "thread_name" => "fp", "updated_at" => now_ms() };
    append_text(&join(&[home, "session_index.jsonl"]), &format!("{}\n", dumps(&idx)))?;
    let dbhome = env_or("CODEX_SQLITE_HOME", home);
    sql(
        &join(&[&dbhome, "state_5.sqlite"]),
        &format!(
            "CREATE TABLE IF NOT EXISTS threads (id TEXT PRIMARY KEY, rollout_path TEXT NOT NULL, title TEXT);\nINSERT INTO threads VALUES ({}, {}, 'fp');\n",
            q(&id),
            q(&file)
        ),
    )?;
    sql(
        &join(&[&dbhome, "logs_1.sqlite"]),
        &format!(
            "CREATE TABLE IF NOT EXISTS logs (id INTEGER PRIMARY KEY AUTOINCREMENT, thread_id TEXT, message TEXT);\nINSERT INTO logs (thread_id, message) VALUES ({}, 'turn started');\n",
            q(&id)
        ),
    )?;
    stay(p.linger)
}

/// agy 的检测会话（fake-agy 认出 --prompt-interactive= 交过来的）：对话记录
/// <数据目录>/antigravity-cli/brain/<对话>/.system_generated/logs/transcript_full.jsonl；像 agy，还有会话库
/// （conversations/<对话>.db：同 fake agy 的 reply，一直不答的也加：好测检测途中统计折合金额不算它）、批注（annotations/<对话>.pbtxt）、
/// cache/last_conversations.json 里这个工作目录的最近一次、数据目录的摘要库（conversation_summaries.db）里的一行
pub fn agy(g: &str, args: &[String], prompt: &str) -> R<i32> {
    let model = after(args, "--model").unwrap_or("").to_string();
    let p = plan_for(&model)?;
    note("agy", &model, &p)?;
    let conv = uuid4();
    let cli = join(&[g, "antigravity-cli"]);
    let cwd = getcwd()?;
    makedirs(&join(&[&cli, "conversations"]))?;
    super::agy::reply(&cca_t()?, &cli, &conv, false)?;
    let notes = join(&[&cli, "annotations"]);
    makedirs(&notes)?;
    write_text(&join(&[&notes, &format!("{conv}.pbtxt")]), "last_user_view_time: {}\n")?;
    let lc = join(&[&cli, "cache", "last_conversations.json"]);
    makedirs(&dirname(&lc))?;
    let mut j = load_json_or_empty(&lc)?;
    set_item(&mut j, &cwd, Value::from(conv.as_str()))?;
    write_text(&lc, &dumps(&j))?;
    sql(
        &join(&[&cli, "conversation_summaries.db"]),
        &format!(
            "CREATE TABLE IF NOT EXISTS conversation_summaries (conversation_id text, title text NOT NULL DEFAULT '', preview text NOT NULL DEFAULT '', workspace_uris text NOT NULL, PRIMARY KEY (conversation_id));\nINSERT OR REPLACE INTO conversation_summaries (conversation_id, title, preview, workspace_uris) VALUES ({}, 'fp', 'fp', {});\n",
            q(&conv),
            q(&format!("[\"file://{cwd}\"]"))
        ),
    )?;
    let file = join(&[g, "antigravity-cli", "brain", &conv, ".system_generated", "logs", "transcript_full.jsonl"]);
    let mut lines = vec![obj! { "type" => "USER_INPUT", "content" => format!("<USER_REQUEST>\n{prompt}\n</USER_REQUEST>") }];
    let reply = |status: &str, content: &str, tools: Value| {
        obj! { "type" => "PLANNER_RESPONSE", "model" => p.served.as_str(), "status" => status, "content" => content, "tool_calls" => tools }
    };
    if let Some(msg) = &p.error {
        lines.push(reply("ERROR", msg, kit::list![]));
    } else if p.tools {
        lines.push(reply("DONE", "", kit::list![obj! { "name" => "run_command" }]));
    } else if p.hang {
        lines.push(reply("RUNNING", "", kit::list![]));
    } else {
        lines.push(reply("DONE", &answer(&p), kit::list![]));
    }
    put_lines(&file, &lines)?;
    stay(p.linger)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_zstd_frames_have_the_right_layout() {
        let f = zstd_raw(b"abc");
        assert_eq!(&f[..9], &[0x28, 0xb5, 0x2f, 0xfd, 0xa0, 3, 0, 0, 0]);
        // 最后一块、原样、3 个字节：1 | 3 << 3
        assert_eq!(&f[9..12], &[25, 0, 0]);
        assert_eq!(&f[12..], b"abc");
    }

    #[test]
    fn answers_stay_in_their_class_and_jump() {
        let mut p = Plan {
            how: "-".into(),
            like: 3,
            served: String::new(),
            tools: false,
            sorted: false,
            short: false,
            rows: false,
            hang: false,
            linger: false,
            empty: false,
            credits: None,
            error: None,
        };
        let n: Vec<u32> = answer(&p).split(", ").map(|x| x.parse().unwrap()).collect();
        assert_eq!(n.len(), 340);
        assert!(n.iter().all(|v| (1..=355).contains(v) && *v as usize % MODELS.len() == 3));
        assert!(n.windows(2).all(|w| w[0].abs_diff(w[1]) > 20));
        // rows：同样的那些数，一行 20 个、每行开头标着 RowN:，最前面一句打算怎么写（里面也有数）
        p.rows = true;
        let text = answer(&p);
        let lines: Vec<&str> = text.lines().collect();
        assert!(lines[0].starts_with("Need 340 numbers. ") && lines[0].ends_with(" 17 rows of 20 = 340."));
        assert_eq!(lines.len(), 18);
        let mut back = Vec::new();
        for (i, line) in lines[1..].iter().enumerate() {
            let rest = line.strip_prefix(&format!("Row{}: ", i + 1)).expect("每行开头是 RowN:");
            let row: Vec<u32> = rest.split(", ").map(|x| x.parse().unwrap()).collect();
            assert_eq!(row.len(), 20);
            back.extend(row);
        }
        assert_eq!(back, n);
    }

    #[test]
    fn requested_models_find_their_own() {
        assert_eq!(model_like("fable").map(|i| MODELS[i].0), Some("claude-fable-5-2"));
        assert_eq!(model_like("gpt-6.2-sol").map(|i| MODELS[i].0), Some("gpt-6.2-sol"));
        assert_eq!(model_like("gpt-6.4-astra").map(|i| MODELS[i].0), Some("gpt-6.3-astra"), "没有这一版：同系列的");
        assert_eq!(model_like("gemini-4-neon").map(|i| MODELS[i].0), Some("gemini-4-neon"));
    }
}
