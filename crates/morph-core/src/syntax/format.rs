//! `syntax.bin` v1 — canonical binary layout (single source of truth:
//! `data_pipeline/syntax/format.py`).
//!
//! The layout (little-endian) is documented in `format.py`:
//!
//! ```text
//! offset  size  field
//! 0       8     magic  b"POPSYN1\0"
//!     8       1     format version (= 1)
//!     9       2     ISO-639-1 language code
//!     11      6     reserved (zero)
//!     17      2     flags (1 = a scope section follows the tensors)
//!     19      4     seq_len_cap
//!     23      4     window (arc candidate radius)
//!     27      4     hidden (per LSTM direction; arc input = 2*hidden)
//!     31      4     emb_dim
//!     35      4     char_buckets
//!     39      4     upos_dim
//!     43      4     feats_dim
//!     47      4     input_dim (emb_dim + upos_dim + feats_dim)
//!     51      4     n_offsets (= 2*window + 1; class 0 = root/none)
//!     55      4     n_labels
//!     59      8     train_seed
//!     67      var   label table: n_labels x (u8 len + utf8 bytes)
//!     ...     4*n   per-tensor int8 scales (f32, tensor order below)
//! ```
//!
//! Tensors (fixed order; each entry = u32 elem_count + int8 bytes):
//!
//! ```text
//! 0  char_emb        char_buckets * emb_dim
//!     1  lstm_fw_w_ih    4*hidden * input_dim
//!     2  lstm_fw_b_ih    4*hidden
//!     3  lstm_fw_w_hh    4*hidden * hidden
//!     4  lstm_fw_b_hh    4*hidden
//!     5  lstm_bw_w_ih    4*hidden * input_dim
//!     6  lstm_bw_b_ih    4*hidden
//!     7  lstm_bw_w_hh    4*hidden * hidden
//!     8  lstm_bw_b_hh    4*hidden
//!     9  head_W          2*hidden * 2*hidden
//!     10 head_u          2*hidden
//!     11 head_v          2*hidden
//!     12 head_r          1
//!     13 rel_U           2*hidden * n_labels
//!     14 rel_V           2*hidden * n_labels
//!     15 rel_q           2*hidden
//!     16 rel_p           2*hidden
//!     17 rel_r           1
//!     18 off_bias        n_offsets
//!     19 rel_bias        n_labels
//!     20 root_vec        2*hidden
//! ```
//!
//! Scope section (flag 1): f32 min_share, u32 size, then `size` bytes of Bloom filter over
//! neighbouring word pairs (`features::scope_bits`).
//!
//! Quantization: per-tensor symmetric int8 (q = clamp(round(w/scale), -127,
//! 127)); inference dequantizes q * scale to f32 (the file is int8, memory
//! is f32). LSTM gate order: weight_ih/weight_hh rows, bias_ih AND bias_hh
//! are all [i, f, g, o] (torch 2.16 ATen primitive; consumers MUST NOT
//! reindex).

use std::path::Path;

use super::features::scope_bits;
use crate::schema::MorphError;

pub const SYNTAX_MAGIC: &[u8; 8] = b"POPSYN1\0";
pub const SYNTAX_FORMAT_VERSION: u8 = 1;

/// The 21 tensors in canonical on-disk order (must match TENSOR_NAMES in
/// format.py).
pub const TENSOR_NAMES: [&str; 21] = [
    "char_emb",
    "lstm_fw_w_ih",
    "lstm_fw_b_ih",
    "lstm_fw_w_hh",
    "lstm_fw_b_hh",
    "lstm_bw_w_ih",
    "lstm_bw_b_ih",
    "lstm_bw_w_hh",
    "lstm_bw_b_hh",
    "head_W",
    "head_u",
    "head_v",
    "head_r",
    "rel_U",
    "rel_V",
    "rel_q",
    "rel_p",
    "rel_r",
    "off_bias",
    "rel_bias",
    "root_vec",
];

/// Bloom filter of the neighbouring word pairs in the training texts. A sentence is parsed
/// only when at least `min_share` of its pairs are in it.
pub struct Scope {
    pub min_share: f32,
    pub bits: Vec<u8>,
}

impl Scope {
    /// Whether the training texts cover a sentence of these words.
    pub fn covers(&self, words: &[&str]) -> bool {
        let n_bits = self.bits.len() * 8;
        let known = words
            .windows(2)
            .filter(|pair| {
                scope_bits(pair[0], pair[1], n_bits)
                    .iter()
                    .all(|b| self.bits[b / 8] >> (b % 8) & 1 == 1)
            })
            .count();
        words.len() > 1 && known as f32 >= self.min_share * (words.len() - 1) as f32
    }
}

const FLAG_SCOPE: u16 = 1;

/// Parsed, dequantized `syntax.bin` (tensors are f32, file was int8).
pub struct SyntaxBin {
    pub version: u8,
    pub lang: String,
    pub seq_len_cap: u32,
    pub window: u32,
    pub hidden: u32,
    pub emb_dim: u32,
    pub char_buckets: u32,
    pub upos_dim: u32,
    pub feats_dim: u32,
    pub input_dim: u32,
    pub n_offsets: u32,
    pub n_labels: u32,
    pub train_seed: u64,
    pub labels: Vec<String>,
    /// Per-tensor dequantization scales, in TENSOR_NAMES order.
    pub scales: Vec<f32>,
    /// Which texts the model was trained for; `None` = any text of its language.
    pub scope: Option<Scope>,
    /// Dequantized f32 tensors (q * scale), in TENSOR_NAMES order, flat.
    pub tensors: Vec<Vec<f32>>,
}

fn le_u32(data: &[u8], off: usize) -> u32 {
    u32::from_le_bytes(data[off..off + 4].try_into().unwrap())
}

fn le_u64(data: &[u8], off: usize) -> u64 {
    u64::from_le_bytes(data[off..off + 8].try_into().unwrap())
}

fn expected_tensor_counts(
    hidden: u32,
    input_dim: u32,
    emb_dim: u32,
    char_buckets: u32,
    n_offsets: u32,
    n_labels: u32,
) -> [u32; 21] {
    let h = hidden;
    let c2 = 2 * h;
    [
        char_buckets * emb_dim,
        4 * h * input_dim,
        4 * h,
        4 * h * h,
        4 * h,
        4 * h * input_dim,
        4 * h,
        4 * h * h,
        4 * h,
        c2 * c2,
        c2,
        c2,
        1,
        c2 * n_labels,
        c2 * n_labels,
        c2,
        c2,
        1,
        n_offsets,
        n_labels,
        c2,
    ]
}

impl SyntaxBin {
    /// Parse and structurally validate a `syntax.bin` payload.
    pub fn from_bytes(data: &[u8]) -> Result<Self, String> {
        if data.len() < 67 {
            return Err(format!("syntax.bin too small: {} bytes", data.len()));
        }
        if &data[0..8] != SYNTAX_MAGIC {
            return Err(format!("bad magic: {:?}", &data[0..8]));
        }
        let mut off = 8usize;
        let version = data[off];
        off += 1;
        if version != SYNTAX_FORMAT_VERSION {
            return Err(format!(
                "unsupported format version {version} (expected {SYNTAX_FORMAT_VERSION})"
            ));
        }
        let lang = std::str::from_utf8(&data[off..off + 2])
            .map_err(|_| "non-ASCII lang code".to_string())?
            .to_string();
        off += 8; // 2s lang + 6s reserved
        let flags = u16::from_le_bytes(data[off..off + 2].try_into().unwrap());
        off += 2;
        if flags & !FLAG_SCOPE != 0 {
            return Err(format!("unsupported flags: {flags:#x}"));
        }
        let seq_len_cap = le_u32(data, off);
        let window = le_u32(data, off + 4);
        let hidden = le_u32(data, off + 8);
        let emb_dim = le_u32(data, off + 12);
        let char_buckets = le_u32(data, off + 16);
        let upos_dim = le_u32(data, off + 20);
        let feats_dim = le_u32(data, off + 24);
        let input_dim = le_u32(data, off + 28);
        let n_offsets = le_u32(data, off + 32);
        let n_labels = le_u32(data, off + 36);
        off += 40;
        let train_seed = le_u64(data, off);
        off += 8;

        if hidden == 0 || emb_dim == 0 || char_buckets == 0 || n_labels == 0 {
            return Err("degenerate arch dimensions in header".to_string());
        }
        if input_dim != emb_dim + upos_dim + feats_dim {
            return Err("input_dim != emb_dim + upos_dim + feats_dim".to_string());
        }
        if n_offsets != 2 * window + 1 {
            return Err("n_offsets != 2*window + 1".to_string());
        }

        let n_labels_us = n_labels as usize;
        let mut labels = Vec::with_capacity(n_labels_us);
        for _ in 0..n_labels_us {
            if off >= data.len() {
                return Err("truncated label table".to_string());
            }
            let ln = data[off] as usize;
            off += 1;
            let Some(end) = off.checked_add(ln) else {
                return Err("truncated label table".to_string());
            };
            if end > data.len() {
                return Err("truncated label table".to_string());
            }
            labels.push(
                std::str::from_utf8(&data[off..end])
                    .map_err(|_| "non-UTF8 label".to_string())?
                    .to_string(),
            );
            off = end;
        }

        let n_tensors = TENSOR_NAMES.len();
        let Some(scales_end) = off.checked_add(4 * n_tensors) else {
            return Err("truncated scales".to_string());
        };
        if scales_end > data.len() {
            return Err("truncated scales".to_string());
        }
        let mut scales = Vec::with_capacity(n_tensors);
        for i in 0..n_tensors {
            scales.push(f32::from_le_bytes(
                data[off + 4 * i..off + 4 * i + 4].try_into().unwrap(),
            ));
        }
        off = scales_end;

        let expected = expected_tensor_counts(
            hidden,
            input_dim,
            emb_dim,
            char_buckets,
            n_offsets,
            n_labels,
        );
        let mut tensors = Vec::with_capacity(n_tensors);
        for (i, name) in TENSOR_NAMES.iter().enumerate() {
            if off + 4 > data.len() {
                return Err(format!("truncated tensor header for '{name}'"));
            }
            let cnt = le_u32(data, off);
            off += 4;
            if cnt != expected[i] {
                return Err(format!(
                    "tensor '{name}': count {cnt} != expected {}",
                    expected[i]
                ));
            }
            let Some(end) = off.checked_add(cnt as usize) else {
                return Err(format!("truncated tensor '{name}'"));
            };
            if end > data.len() {
                return Err(format!("truncated tensor '{name}'"));
            }
            let scale = scales[i];
            let mut flat = Vec::with_capacity(cnt as usize);
            for &b in &data[off..end] {
                flat.push(f32::from(b as i8) * scale);
            }
            off = end;
            tensors.push(flat);
        }
        let scope = if flags & FLAG_SCOPE != 0 {
            if off + 8 > data.len() {
                return Err("truncated scope".to_string());
            }
            let min_share = f32::from_le_bytes(data[off..off + 4].try_into().unwrap());
            let size = le_u32(data, off + 4) as usize;
            off += 8;
            if size == 0 || data.len() - off < size || !(0.0..=1.0).contains(&min_share) {
                return Err("invalid scope".to_string());
            }
            let bits = data[off..off + size].to_vec();
            off += size;
            Some(Scope { min_share, bits })
        } else {
            None
        };
        if off != data.len() {
            return Err(format!("trailing bytes: parsed {off}, file {}", data.len()));
        }

        Ok(Self {
            version,
            lang,
            seq_len_cap,
            window,
            hidden,
            emb_dim,
            char_buckets,
            upos_dim,
            feats_dim,
            input_dim,
            n_offsets,
            n_labels,
            train_seed,
            labels,
            scales,
            scope,
            tensors,
        })
    }

    /// Load and parse `path`; failures map to `MorphError::InvalidPack`
    /// (a corrupt syntax component fails the pack load, not a lookup).
    pub fn load(path: &Path, lang: &str) -> Result<Self, MorphError> {
        let data = std::fs::read(path).map_err(|e| MorphError::InvalidPack {
            lang: lang.to_string(),
            reason: format!("failed reading syntax.bin: {e}"),
        })?;
        Self::from_bytes(&data).map_err(|reason| MorphError::InvalidPack {
            lang: lang.to_string(),
            reason,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_bytes() -> Vec<u8> {
        // Minimal valid file: hidden=1, emb=1, buckets=2, dims 1/1/1, d=3,
        // window=1, n_offsets=3, n_labels=1.
        let h = 1u32;
        let d = 3u32;
        let counts = expected_tensor_counts(h, d, 1, 2, 3, 1);
        let mut out = Vec::new();
        out.extend_from_slice(SYNTAX_MAGIC);
        out.push(SYNTAX_FORMAT_VERSION);
        out.extend_from_slice(b"de");
        out.extend_from_slice(&[0u8; 6]);
        out.extend_from_slice(&0u16.to_le_bytes());
        let arch: [u32; 10] = [128, 1, h, 1, 2, 1, 1, d, 3, 1];
        for v in arch {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&20261221u64.to_le_bytes());
        out.push(4);
        out.extend_from_slice(b"root");
        for _ in 0..TENSOR_NAMES.len() {
            out.extend_from_slice(&1.0f32.to_le_bytes());
        }
        for (i, count) in counts.iter().enumerate() {
            out.extend_from_slice(&count.to_le_bytes());
            // Deterministic pseudo-quantized bytes in [-127, 127].
            for k in 0..*count {
                out.push((((k as usize) * 7 + i) % 255) as u8);
            }
        }
        out
    }

    #[test]
    fn round_trip_sample_file() {
        let data = sample_bytes();
        let bin = SyntaxBin::from_bytes(&data).expect("sample file parses");
        assert_eq!(bin.lang, "de");
        assert_eq!(bin.window, 1);
        assert_eq!(bin.hidden, 1);
        assert_eq!(bin.labels, vec!["root"]);
        assert_eq!(bin.tensors.len(), TENSOR_NAMES.len());
        assert_eq!(bin.tensors[0].len(), 2);
        assert_eq!(bin.train_seed, 20261221);
    }

    #[test]
    fn scope_section_limits_the_model_to_its_texts() {
        let mut data = sample_bytes();
        data[17] = 1;
        assert!(SyntaxBin::from_bytes(&data).is_err());
        let mut bits = [0u8; 64];
        for b in scope_bits("رب", "العالمين", 512) {
            bits[b / 8] |= 1 << (b % 8);
        }
        data.extend_from_slice(&0.5f32.to_le_bytes());
        data.extend_from_slice(&64u32.to_le_bytes());
        data.extend_from_slice(&bits);
        let scope = SyntaxBin::from_bytes(&data).unwrap().scope.unwrap();
        assert!(scope.covers(&["رَبِّ", "ٱلْعَٰلَمِينَ"]));
        assert!(!scope.covers(&["رب", "البيت"]));
        assert!(!scope.covers(&["رب"]));
    }

    #[test]
    fn rejects_bad_magic_and_truncation() {
        let mut data = sample_bytes();
        data[0] = b'X';
        assert!(SyntaxBin::from_bytes(&data).is_err());
        let truncated = &data[..data.len() - 1];
        assert!(SyntaxBin::from_bytes(truncated).is_err());
        assert!(SyntaxBin::from_bytes(&data[..10]).is_err());
    }
}
