//! 参考数据（lm-detector 的 `data.rs`）：解码、核对、缓存。下载由 bash 经 retry3 做（cca 的规矩），这里只认文件。
//!
//! 缓存 `~/.cca/fingerprint/data.bin`：u32 小端的 bundle.json 长度、bundle.json、解压好的 shared_detector.bin
//! （和 lmfpd 自己的缓存同一种布局）。文件的修改时间是上次查新的时间。

use super::codec::{self, field};
use crate::py::obj::V;

pub const DATA_SCHEMA: &str = "lmfpd-data-v1";
pub const DETECTOR_SCHEMA: &str = "shared-detector-v2";
pub const DETECTOR: &str = "shared_detector.bin";

pub struct Model {
    pub id: String,
    pub display_name: String,
    pub family: String,
    pub family_name: String,
}

/// 校准：输出里的那几项和温度
#[derive(Clone)]
pub struct Calibration {
    pub run: String,
    pub tau: f64,
    pub sha256: Option<String>,
}

/// 解码好、核对过的参考库和检测器
pub struct Data {
    pub built_at: String,
    pub models: Vec<Model>,
    pub base_sha256: String,
    pub ranker: super::ranker::Ranker,
    /// 只有绑定和这个检测器对得上时才有
    pub calibration: Option<Calibration>,
}

fn string(value: &V, key: &str) -> Option<String> {
    field(value, key).as_str().map(str::to_string)
}

fn strings(value: &V) -> Option<Vec<String>> {
    value.as_list()?.items().iter().map(|v| v.as_str().map(str::to_string)).collect()
}

/// 原版 calibrateRanking 的那一头：加载时查一次，不用每次打分都查
fn calibration(detector: &V, model_ids: &[String]) -> Option<Calibration> {
    let head = field(detector, "calibration");
    let binding = field(&head, "binding");
    let tau = field(&head, "tau").as_num()?;
    let valid = string(&head, "schema").as_deref() == Some("shared-confidence-v2")
        && string(&head, "method").as_deref() == Some("ranking-temperature")
        && tau.is_finite()
        && (0.001..=1000.0).contains(&tau)
        && string(&binding, "base_sha256").is_some_and(|s| Some(s) == string(detector, "base_sha256"))
        && string(&binding, "reference_sha256").is_some_and(|s| Some(s) == string(detector, "source_reference_sha256"))
        && strings(&field(&binding, "model_ids")).is_some_and(|ids| ids == model_ids);
    valid.then(|| Calibration {
        run: string(&head, "calibration_run").unwrap_or_default(),
        tau,
        sha256: string(detector, "calibration_sha256"),
    })
}

/// 解码并核对参考库（bundle.json 或 unified_bank.json：打分只用 built_at 和模型的名字、条数，bundle.json 顶层也有）和检测器
pub fn decode_data(bank: &[u8], detector: &[u8]) -> Result<Data, String> {
    let bank =
        std::str::from_utf8(bank).ok().and_then(|t| crate::py::json::loads(t).ok()).filter(V::is_dict).ok_or("参考库读不了")?;
    let decoded = codec::decode(detector).ok_or("检测器读不了")?;
    let header = &decoded.header;
    let model_ids = strings(&field(header, "model_ids")).unwrap_or_default();
    let response_counts = decoded.vec(&field(header, "response_counts")).unwrap_or_default();
    let built_at = string(&bank, "built_at");
    let models = field(&bank, "models").as_list().map(|l| l.items()).unwrap_or_default();
    let matches = string(header, "schema").as_deref() == Some(DETECTOR_SCHEMA)
        && built_at.is_some()
        && built_at == string(header, "bank_built_at")
        && models.len() == model_ids.len()
        && response_counts.len() == model_ids.len()
        && models.iter().zip(&model_ids).zip(&response_counts).all(|((model, id), count)| {
            string(model, "id").as_deref() == Some(id.as_str()) && field(model, "response_count").as_num() == Some(*count)
        });
    if !matches {
        return Err("参考库和检测器对不上".into());
    }
    let ranker = decoded.ranker(model_ids.len()).ok_or("检测器读不了")?;
    let models = models
        .iter()
        .map(|m| {
            Some(Model {
                id: string(m, "id")?,
                display_name: string(m, "display_name")?,
                family: string(m, "family")?,
                family_name: string(m, "family_name")?,
            })
        })
        .collect::<Option<Vec<_>>>()
        .ok_or("参考库读不了")?;
    Ok(Data {
        built_at: built_at.unwrap_or_default(),
        base_sha256: string(header, "base_sha256").ok_or("检测器读不了")?,
        calibration: calibration(header, &model_ids),
        models,
        ranker,
    })
}

/// bundle.json 里检测器的那一项：(解压后的 sha256, 分块的文件名)。schema 不认识的是 Err（叫用户更新 cca）。
/// 那一项的 bytes 是压缩后的大小（lm-detector 的 web/scripts/sync-data.ts，网页显示下载进度用的），SDK 都不看它，这里也不看
pub fn bundle_parts(bundle: &[u8]) -> Result<(String, Vec<String>), String> {
    let v = std::str::from_utf8(bundle).ok().and_then(|t| crate::py::json::loads(t).ok()).ok_or("bundle.json 读不了")?;
    if string(&v, "schema").as_deref() != Some(DATA_SCHEMA) || string(&v, "detector_schema").as_deref() != Some(DETECTOR_SCHEMA) {
        return Err("参考数据的格式这一版 cca 不认识：更新 cca 再试".into());
    }
    let file = field(&field(&v, "files"), DETECTOR);
    let sha = string(&file, "sha256").filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()));
    let parts = strings(&field(&file, "parts")).filter(|p| !p.is_empty());
    match (sha, parts) {
        // 分块的名字只能是一个文件名（拼进下载地址和临时目录）
        (Some(sha), Some(parts))
            if parts.iter().all(|p| !p.is_empty() && p.bytes().all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))) =>
        {
            Ok((sha.to_ascii_lowercase(), parts))
        }
        _ => Err("bundle.json 里没有检测器的分块".into()),
    }
}

fn decompress(compressed: &[u8]) -> Result<Vec<u8>, String> {
    use std::io::Read;
    let mut decoder = ruzstd::decoding::StreamingDecoder::new(compressed).map_err(|e| e.to_string())?;
    let mut content = Vec::new();
    decoder.read_to_end(&mut content).map_err(|e| e.to_string())?;
    Ok(content)
}

/// 把下载好的分块解压、核对（解压后的 sha256 和 bundle.json 说的一样，能解码）后打包成缓存文件的内容
pub fn pack(bundle: &[u8], compressed: &[u8]) -> Result<Vec<u8>, String> {
    let (sha, _) = bundle_parts(bundle)?;
    let detector = decompress(compressed).map_err(|e| format!("检测器解压不了：{e}"))?;
    if crate::py::hash::sha256_hex(&detector) != sha {
        return Err("下载的检测器和 bundle.json 说的不一样".into());
    }
    decode_data(bundle, &detector)?;
    let mut packed = Vec::with_capacity(4 + bundle.len() + detector.len());
    packed.extend_from_slice(&(bundle.len() as u32).to_le_bytes());
    packed.extend_from_slice(bundle);
    packed.extend_from_slice(&detector);
    Ok(packed)
}

/// 缓存文件（pack 写的那一份）里检测器的 sha256 和校准用的温度：只读开头的参考库和检测器的头，不解码整个检测器（读结论时补算比例
/// 用：report.rs 的 tau_for）。读不了、校准和检测器对不上时是 None
pub fn cached_calibration(file: &str) -> Option<(String, f64)> {
    use std::io::Read;
    let mut f = std::fs::File::open(file).ok()?;
    let size = f.metadata().ok()?.len();
    // 一段：u32 小端的长度和那么多字节（长度比文件还大的是坏了的文件，不照它分配）
    let mut part = || -> Option<Vec<u8>> {
        let mut n = [0u8; 4];
        f.read_exact(&mut n).ok()?;
        let n = u32::from_le_bytes(n);
        let mut b = vec![0u8; usize::try_from(n).ok().filter(|_| u64::from(n) <= size)?];
        f.read_exact(&mut b).ok()?;
        Some(b)
    };
    let bundle = part()?;
    let (sha, _) = bundle_parts(&bundle).ok()?;
    // 检测器开头是 u32 小端的头长度和 JSON 的头（codec.rs）
    let head = part()?;
    let header = crate::py::json::loads(std::str::from_utf8(&head).ok()?).ok()?;
    let ids = strings(&field(&header, "model_ids")).unwrap_or_default();
    calibration(&header, &ids).map(|c| (sha, c.tau))
}

/// 缓存文件的内容：(数据, 检测器的 sha256)。坏了的是 None
pub fn unpack(bytes: &[u8]) -> Option<(Data, String)> {
    let length = u32::from_le_bytes(bytes.get(..4)?.try_into().ok()?) as usize;
    let bundle = bytes.get(4..4usize.checked_add(length)?)?;
    let (sha, _) = bundle_parts(bundle).ok()?;
    let data = decode_data(bundle, &bytes[4 + length..]).ok()?;
    Some((data, sha))
}
