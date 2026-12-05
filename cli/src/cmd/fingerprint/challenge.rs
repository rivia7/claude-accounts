//! 出题（lm-detector 的 `challenge.rs`，原版 `shared/challenge-browser.js`），模板是带进来的 templates.json。

use crate::py::obj::V;

/// 一道题：要的个数和题目
pub struct Challenge {
    pub expected_count: u64,
    pub prompt: String,
}

struct Language {
    space: String,
    openings: Vec<String>,
    actions: Vec<String>,
    request: String,
    rules: String,
    endings: Vec<String>,
    separators: Vec<String>,
    start: String,
}

fn languages() -> Vec<Language> {
    let v = crate::py::json::loads(include_str!("templates.json")).expect("templates.json 能解析");
    let text = |l: &V, k: &str| l.as_dict().and_then(|d| d.str(k)).map(|s| s.to_string()).expect("templates.json 的字段");
    let texts = |l: &V, k: &str| {
        l.as_dict()
            .and_then(|d| d.list(k))
            .map(|x| x.strs().iter().map(|s| s.to_string()).collect())
            .expect("templates.json 的字段")
    };
    let list = v.as_dict().and_then(|d| d.list("languages")).expect("templates.json 有 languages");
    list.items()
        .iter()
        .map(|l| Language {
            space: text(l, "space"),
            openings: texts(l, "openings"),
            actions: texts(l, "actions"),
            request: text(l, "request"),
            rules: text(l, "rules"),
            endings: texts(l, "endings"),
            separators: texts(l, "separators"),
            start: text(l, "start"),
        })
        .collect()
}

/// 小于 length 的均匀随机下标（系统的随机源，照原版的拒绝采样）
fn random_index(length: usize) -> usize {
    let length = length as u64;
    let limit = (1u64 << 32) / length * length;
    loop {
        let b = crate::py::rand::urandom(4);
        let value = u64::from(u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
        if value < limit {
            return (value % length) as usize;
        }
    }
}

fn choose<T>(values: &[T]) -> &T {
    &values[random_index(values.len())]
}

/// count 道题（1～3），五种语言里随机一种，各要 292～332 个数，个数互不相同
pub fn generate(count: usize) -> Vec<Challenge> {
    let count = count.clamp(1, 3);
    let languages = languages();
    let mut available: Vec<u64> = (292..=332).collect();
    let mut lengths = Vec::with_capacity(count);
    while lengths.len() < count {
        lengths.push(available.remove(random_index(available.len())));
    }
    lengths
        .into_iter()
        .map(|length| {
            let language = choose(&languages);
            let request =
                language.request.replacen("{action}", choose(&language.actions), 1).replacen("{count}", &length.to_string(), 1);
            let prompt = [
                choose(&language.openings).as_str(),
                &request,
                &language.rules,
                choose(&language.endings),
                choose(&language.separators),
                &language.start,
            ]
            .join(&language.space);
            Challenge { expected_count: length, prompt }
        })
        .collect()
}
