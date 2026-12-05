//! 读 `shared_detector.bin`（lm-detector 的 `codec.rs`）：开头是 JSON 的头，后面是 float32 的数，按字节位置分成四段存。

use super::ranker::{FeatureBank, PositionalHead, Preprocessing, Ranker, References};
use crate::py::obj::V;

/// 头和它指着的那些数
pub struct Decoded {
    pub header: V,
    floats: Vec<f32>,
}

/// 布局：u32 小端的头长度、JSON 头、补到 4 字节、再是按字节位置分组的 float
pub fn decode(data: &[u8]) -> Option<Decoded> {
    let length = u32::from_le_bytes(data.get(..4)?.try_into().ok()?) as usize;
    let text = std::str::from_utf8(data.get(4..4usize.checked_add(length)?)?).ok()?;
    let header = crate::py::json::loads(text).ok()?;
    let start = (4 + length).div_ceil(4) * 4;
    let planes = data.get(start..)?;
    if planes.len() % 4 != 0 {
        return None;
    }
    let count = planes.len() / 4;
    let (b0, rest) = planes.split_at(count);
    let (b1, rest) = rest.split_at(count);
    let (b2, b3) = rest.split_at(count);
    let floats = (0..count).map(|i| f32::from_le_bytes([b0[i], b1[i], b2[i], b3[i]])).collect();
    Some(Decoded { header, floats })
}

/// 字典里的一项，没有（或者不是字典）时是 None
pub fn field(value: &V, key: &str) -> V {
    value.as_dict().and_then(|d| d.get(key)).unwrap_or(V::None)
}

fn index(value: &V) -> Option<usize> {
    usize::try_from(value.as_int()?).ok()
}

impl Decoded {
    /// 一串数：`{"$f32": 起点, "n": 个数}`，或者直接写着的数组（空数组编码时留在头里）
    pub fn vec(&self, value: &V) -> Option<Vec<f64>> {
        if let Some(d) = value.as_dict() {
            let offset = index(&d.get("$f32")?)?;
            let n = index(&d.get("n")?)?;
            let values = self.floats.get(offset..offset.checked_add(n)?)?;
            return Some(values.iter().map(|&x| f64::from(x)).collect());
        }
        value.as_list()?.items().iter().map(|x| if x.is_bool() { None } else { x.as_num() }).collect()
    }

    fn mat(&self, value: &V) -> Option<Vec<Vec<f64>>> {
        value.as_list()?.items().iter().map(|row| self.vec(row)).collect()
    }

    fn rows(&self, value: &V, rows: usize, columns: usize) -> Option<Vec<Vec<f64>>> {
        let matrix = self.mat(value)?;
        (matrix.len() == rows && matrix.iter().all(|row| row.len() == columns)).then_some(matrix)
    }

    fn sized(&self, value: &V, length: usize) -> Option<Vec<f64>> {
        self.vec(value).filter(|v| v.len() == length)
    }

    fn preprocessing(&self, value: &V, sizes: &[usize]) -> Option<Vec<Preprocessing>> {
        let blocks = value.as_list()?.items();
        if blocks.len() != sizes.len() {
            return None;
        }
        blocks
            .iter()
            .zip(sizes)
            .map(|(block, &size)| {
                Some(Preprocessing {
                    mean: self.sized(&field(block, "mean"), size)?,
                    scale: self.sized(&field(block, "scale"), size)?,
                })
            })
            .collect()
    }

    fn feature_bank(&self, value: &V, models: usize, size: usize) -> Option<FeatureBank> {
        let nuisance_basis = self.mat(&field(value, "nuisance_basis"))?;
        if nuisance_basis.iter().any(|row| row.len() != size) {
            return None;
        }
        Some(FeatureBank {
            feature_mean: self.sized(&field(value, "feature_mean"), size)?,
            feature_scale: self.sized(&field(value, "feature_scale"), size)?,
            nuisance_basis,
            centroids: self.rows(&field(value, "centroids"), models, size)?,
        })
    }

    /// models 个模型的排序器。每一维都查过：打分时不会越界
    pub fn ranker(&self, models: usize) -> Option<Ranker> {
        const HELLINGER: usize = 355;
        const ORDERED: usize = 74;
        const POSITIONAL: [usize; 4] = [HELLINGER, ORDERED, 102, 220];
        let ranker = field(&self.header, "ranker");
        let bank = field(&ranker, "bank");
        let width = HELLINGER + ORDERED;
        let references = field(&ranker, "references")
            .as_list()?
            .items()
            .iter()
            .map(|own| {
                let rows = self.mat(own)?;
                if rows.is_empty() || rows.iter().any(|row| row.len() != width) {
                    return None;
                }
                Some(References::new(width, &rows))
            })
            .collect::<Option<Vec<_>>>()?;
        let ordered = field(&bank, "ordered_blocks");
        let environment_centroids = field(&ordered, "environment_centroids")
            .as_list()?
            .items()
            .iter()
            .map(|rows| self.rows(rows, models, ORDERED))
            .collect::<Option<Vec<_>>>()?;
        let positional = field(&ranker, "positional");
        let blend = field(&ranker, "blend");
        (references.len() == models && !environment_centroids.is_empty()).then_some(())?;
        Some(Ranker {
            head_params: self.preprocessing(&field(&ranker, "head_params"), &[HELLINGER, ORDERED])?,
            full_params: self.preprocessing(&field(&ranker, "full_params"), &[HELLINGER, ORDERED])?,
            lda_weights: self.rows(&field(&ranker, "lda_weights"), models, width)?,
            lda_bias: self.sized(&field(&ranker, "lda_bias"), models)?,
            references,
            hellinger: self.feature_bank(&field(&bank, "hellinger"), models, HELLINGER)?,
            ordered: self.feature_bank(&ordered, models, ORDERED)?,
            environment_centroids,
            blend_frequency: field(&blend, "frequency").as_num()?,
            blend_positional: field(&blend, "positional").as_num()?,
            positional: PositionalHead {
                params: self.preprocessing(&field(&positional, "params"), &POSITIONAL)?,
                weights: self.rows(&field(&positional, "weights"), models, POSITIONAL.iter().sum())?,
                bias: self.sized(&field(&positional, "bias"), models)?,
            },
        })
    }
}
