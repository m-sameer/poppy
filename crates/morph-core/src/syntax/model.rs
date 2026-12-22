//! Int8-dequantized f32 dependency parser — mirrors
//! `data_pipeline/syntax/export.py::NumpyParser` exactly (validated against
//! it by the reference-vector tests).
//!
//! Model: single-layer BiLSTM over per-token features + factorized bilinear
//! arc scorers (±`window` candidate radius) + per-label factorized bilinear
//! relation head. Cycle repair is deterministic (lowest
//! (score, dependent, head) arc of the cycle is removed, repeated).

use super::features::{char_buckets, coarse_bits_from_tags, upos_index};
use super::format::{SyntaxBin, TENSOR_NAMES};

/// One input token to the parser (surface + chosen POS + UniMorph tags from
/// the top morphological parse; `upos`/`tags` are absent for OOV tokens).
pub struct TokenFeatures<'a> {
    pub surface: &'a str,
    pub upos: Option<&'a str>,
    pub tags: &'a [String],
}

/// Parsed arc for one token. `head` is 0 for root/none, otherwise the
/// 1-based position of the head token within the parsed sentence.
pub struct ParsedArc {
    pub head: usize,
    pub relation: String,
}

#[inline]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

#[inline]
fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub struct SyntaxModel {
    pub seq_len_cap: usize,
    pub window: usize,
    pub n_offsets: usize,
    pub n_labels: usize,
    pub labels: Vec<String>,

    h: usize,
    d: usize,
    c2: usize,
    /// Width of the char n-gram embedding block (feature-row offset of the
    /// UPOS one-hot); public so the reference-vector test can reconstruct
    /// the export-side feature matrix.
    pub emb_dim: usize,
    /// Width of the UPOS one-hot block (feature-row offset of the coarse
    /// feature bits).
    pub upos_dim: usize,

    char_w: Vec<f32>,    // char_buckets * emb_dim
    w_ih: [Vec<f32>; 2], // [fw, bw] 4h x d
    b_ih: [Vec<f32>; 2],
    w_hh: [Vec<f32>; 2], // [fw, bw] 4h x h
    b_hh: [Vec<f32>; 2],
    /// Transposed head_W (c2 x c2; row p = column p of the on-disk head_W).
    /// The file layout is unchanged; only the in-memory access pattern
    /// differs, and the dot-product term order is identical, so logits stay
    /// bit-identical to the numpy reference.
    head_w_t: Vec<f32>,
    head_u: Vec<f32>,
    head_v: Vec<f32>,
    head_r: f32,
    /// Transposed rel_U / rel_V (n_labels x c2; row l = column l on disk).
    rel_u_t: Vec<f32>,
    rel_v_t: Vec<f32>,
    rel_q: Vec<f32>,
    rel_p: Vec<f32>,
    rel_r: f32,
    off_bias: Vec<f32>,
    rel_bias: Vec<f32>,
    root_vec: Vec<f32>,
}

/// `out[c * rows + r] = w[r * cols + c]` (row-major transpose).
fn transpose(w: &[f32], rows: usize, cols: usize) -> Vec<f32> {
    let mut out = vec![0f32; rows * cols];
    for r in 0..rows {
        for c in 0..cols {
            out[c * rows + r] = w[r * cols + c];
        }
    }
    out
}

impl SyntaxModel {
    /// Build the model from a parsed `syntax.bin` (tensors dequantized to
    /// f32 at load; the file stays int8 on disk).
    pub fn from_bin(bin: SyntaxBin) -> Result<Self, String> {
        fn tensor<'a>(
            bin: &'a SyntaxBin,
            name: &str,
            expected: usize,
        ) -> Result<&'a [f32], String> {
            let i = TENSOR_NAMES
                .iter()
                .position(|n| *n == name)
                .ok_or_else(|| format!("tensor '{name}' missing from file"))?;
            let v = bin
                .tensors
                .get(i)
                .ok_or_else(|| format!("tensor '{name}' missing from file"))?;
            if v.len() != expected {
                return Err(format!(
                    "tensor '{name}': {} elements, expected {expected}",
                    v.len()
                ));
            }
            Ok(v)
        }

        let h = bin.hidden as usize;
        let d = bin.input_dim as usize;
        let c2 = 2 * h;
        let n_labels = bin.n_labels as usize;

        let char_w = tensor(
            &bin,
            "char_emb",
            (bin.char_buckets as usize) * (bin.emb_dim as usize),
        )?
        .to_vec();
        let w_ih = [
            tensor(&bin, "lstm_fw_w_ih", 4 * h * d)?.to_vec(),
            tensor(&bin, "lstm_bw_w_ih", 4 * h * d)?.to_vec(),
        ];
        let b_ih = [
            tensor(&bin, "lstm_fw_b_ih", 4 * h)?.to_vec(),
            tensor(&bin, "lstm_bw_b_ih", 4 * h)?.to_vec(),
        ];
        let w_hh = [
            tensor(&bin, "lstm_fw_w_hh", 4 * h * h)?.to_vec(),
            tensor(&bin, "lstm_bw_w_hh", 4 * h * h)?.to_vec(),
        ];
        let b_hh = [
            tensor(&bin, "lstm_fw_b_hh", 4 * h)?.to_vec(),
            tensor(&bin, "lstm_bw_b_hh", 4 * h)?.to_vec(),
        ];
        let head_w_t = transpose(tensor(&bin, "head_W", c2 * c2)?, c2, c2);
        let head_u = tensor(&bin, "head_u", c2)?.to_vec();
        let head_v = tensor(&bin, "head_v", c2)?.to_vec();
        let head_r = tensor(&bin, "head_r", 1)?[0];
        let rel_u_t = transpose(tensor(&bin, "rel_U", c2 * n_labels)?, c2, n_labels);
        let rel_v_t = transpose(tensor(&bin, "rel_V", c2 * n_labels)?, c2, n_labels);
        let rel_q = tensor(&bin, "rel_q", c2)?.to_vec();
        let rel_p = tensor(&bin, "rel_p", c2)?.to_vec();
        let rel_r = tensor(&bin, "rel_r", 1)?[0];
        let off_bias = tensor(&bin, "off_bias", bin.n_offsets as usize)?.to_vec();
        let rel_bias = tensor(&bin, "rel_bias", n_labels)?.to_vec();
        let root_vec = tensor(&bin, "root_vec", c2)?.to_vec();

        Ok(Self {
            seq_len_cap: bin.seq_len_cap as usize,
            window: bin.window as usize,
            n_offsets: bin.n_offsets as usize,
            n_labels,
            labels: bin.labels,
            h,
            d,
            c2,
            emb_dim: bin.emb_dim as usize,
            upos_dim: bin.upos_dim as usize,
            char_w,
            w_ih,
            b_ih,
            w_hh,
            b_hh,
            head_w_t,
            head_u,
            head_v,
            head_r,
            rel_u_t,
            rel_v_t,
            rel_q,
            rel_p,
            rel_r,
            off_bias,
            rel_bias,
            root_vec,
        })
    }

    /// Per-token feature rows (Tn, D), exactly as features.py / the training
    /// side produce them. Truncates to `seq_len_cap` tokens.
    pub fn build_features(&self, toks: &[TokenFeatures]) -> Vec<Vec<f32>> {
        let tn = toks.len().min(self.seq_len_cap);
        let emb = self.emb_dim;
        let mut x: Vec<Vec<f32>> = Vec::with_capacity(tn);
        for t in toks.iter().take(tn) {
            let mut row = vec![0f32; self.d];
            if let Some(u) = t.upos.and_then(upos_index) {
                row[emb + u] = 1.0;
            }
            let bits = coarse_bits_from_tags(t.tags);
            for (f, b) in bits.iter().enumerate() {
                if *b == 1 {
                    row[emb + self.upos_dim + f] = 1.0;
                }
            }
            for b in char_buckets(t.surface) {
                let base = b * emb;
                for j in 0..emb {
                    row[j] += self.char_w[base + j];
                }
            }
            x.push(row);
        }
        x
    }

    /// One LSTM direction over `x` (T, D); writes h_t (T, h) into `out`.
    /// Gate order [i, f, g, o] for both bias blocks (torch 2.16 convention).
    fn lstm_dir<I: AsRef<[f32]>>(&self, x: &[I], dir: usize, out: &mut [Vec<f32>]) {
        let h = self.h;
        let d = self.d;
        let w_ih = &self.w_ih[dir];
        let b_ih = &self.b_ih[dir];
        let w_hh = &self.w_hh[dir];
        let b_hh = &self.b_hh[dir];
        let mut c = vec![0f32; h];
        let mut hp = vec![0f32; h];
        let mut z = vec![0f32; 4 * h];
        for k in 0..x.len() {
            let xk = x[k].as_ref();
            for g in 0..4 * h {
                let mut acc = b_ih[g] + b_hh[g];
                let wrow = &w_ih[g * d..g * d + d];
                for j in 0..d {
                    acc += wrow[j] * xk[j];
                }
                let wrow = &w_hh[g * h..g * h + h];
                for j in 0..h {
                    acc += wrow[j] * hp[j];
                }
                z[g] = acc;
            }
            for j in 0..h {
                let i = sigmoid(z[j]);
                let f = sigmoid(z[h + j]);
                let g = z[2 * h + j].tanh();
                let o = sigmoid(z[3 * h + j]);
                c[j] = f * c[j] + i * g;
                hp[j] = o * c[j].tanh();
            }
            out[k] = hp.clone();
        }
    }

    /// X: (T, D) -> (T, 2h) = [h_t^fw; h_t^bw]. One sentence at its own
    /// length (no padding; the backward direction must never read zeros
    /// beyond the sentence, so it runs over the reversed sequence).
    fn encode(&self, x: &[Vec<f32>]) -> Vec<Vec<f32>> {
        let tn = x.len();
        let mut fw = vec![vec![0f32; self.h]; tn];
        let mut bw_rev = vec![vec![0f32; self.h]; tn];
        self.lstm_dir(x, 0, &mut fw);
        let x_rev: Vec<&Vec<f32>> = (0..tn).rev().map(|k| &x[k]).collect();
        self.lstm_dir(&x_rev, 1, &mut bw_rev);
        let mut out: Vec<Vec<f32>> = Vec::with_capacity(tn);
        for k in 0..tn {
            let bw = bw_rev[tn - 1 - k].clone();
            out.push(fw[k].iter().cloned().chain(bw).collect());
        }
        out
    }

    /// Deterministic cycle repair: break the cycle arc with the lowest
    /// (score, dependent, head); must mirror `_remove_cycles` in export.py.
    fn remove_cycles(head: &mut [usize], score: &[f32], tn: usize) {
        for _ in 0..tn {
            let active: Vec<usize> = (1..=tn).filter(|&p| head[p - 1] != 0).collect();
            if active.is_empty() {
                break;
            }
            let active_set: std::collections::HashSet<usize> = active.iter().copied().collect();
            let mut cycle: Option<Vec<usize>> = None;
            'outer: for start in &active {
                let mut path: Vec<usize> = Vec::new();
                let mut pos: std::collections::HashMap<usize, usize> =
                    std::collections::HashMap::new();
                let mut cur = *start;
                while active_set.contains(&cur) && head[cur - 1] != 0 {
                    if let Some(&p) = pos.get(&cur) {
                        cycle = Some(path[p..].to_vec());
                        break 'outer;
                    }
                    pos.insert(cur, path.len());
                    path.push(cur);
                    cur = head[cur - 1];
                }
            }
            let Some(cyc) = cycle else {
                break;
            };
            let mut worst = *cyc.first().expect("cycle non-empty");
            for &i in &cyc[1..] {
                let key = |j: usize| (score[j - 1], j, head[j - 1]);
                if key(i) < key(worst) {
                    worst = i;
                }
            }
            head[worst - 1] = 0;
        }
    }

    /// Parse one sentence: returns (head, relation) per token. `head` is 0 for
    /// root/none, otherwise the 1-based head position.
    pub fn parse_sentence(&self, toks: &[TokenFeatures]) -> Vec<ParsedArc> {
        let x = self.build_features(toks);
        self.parse_matrix(&x)
    }

    /// Parse from a prebuilt (Tn, D) f32 feature matrix (Tn <= seq_len_cap).
    pub fn parse_matrix(&self, x: &[Vec<f32>]) -> Vec<ParsedArc> {
        let tn = x.len();
        if tn == 0 {
            return Vec::new();
        }
        let h_enc = self.encode(x);

        // A_i = H_i @ head_W (precomputed): A_i[p] = dot(H_i, col_p(head_W))
        // = dot(H_i, row_p(head_W^T)) — same term order as the reference,
        // bit-identical, just contiguous memory access.
        let mut a = vec![0f32; tn * self.c2];
        for i in 0..tn {
            let h_i = &h_enc[i];
            for pidx in 0..self.c2 {
                a[i * self.c2 + pidx] =
                    dot(h_i, &self.head_w_t[pidx * self.c2..(pidx + 1) * self.c2]);
            }
        }
        let p: Vec<f32> = h_enc.iter().map(|row| dot(row, &self.head_u)).collect();
        let q: Vec<f32> = h_enc.iter().map(|row| dot(row, &self.head_v)).collect();
        // Root logit mirrors the reference `H @ (root_vec @ head_W)`:
        //   v[p] = sum_q root_vec[q] * head_W[q, p]   (root_vec @ head_W)
        //   root_a[i] = dot(H[i], v)
        // (i.e. the transposed bilinear — head_W is a free learned matrix,
        // and the trained weights encode this convention).
        let mut v = vec![0f32; self.c2];
        for pidx in 0..self.c2 {
            v[pidx] = dot(
                &self.root_vec,
                &self.head_w_t[pidx * self.c2..(pidx + 1) * self.c2],
            );
        }
        let root_a: Vec<f32> = h_enc.iter().map(|h| dot(h, &v)).collect();
        let root_p = dot(&self.root_vec, &self.head_u);
        let fill = f32::MIN / 4.0; // same mask fill as the torch/numpy reference

        let mut head = vec![0usize; tn];
        let mut score = vec![0f32; tn];
        for i in 0..tn {
            // Column order [0, +1..+W, -1..-W]; first max wins (argmax parity).
            let mut best = f32::MIN;
            let mut best_cls = 0usize;
            for c in 0..self.n_offsets {
                let s = if c == 0 {
                    root_a[i] + root_p + q[i] + self.head_r
                } else if c <= self.window {
                    let j = i + c;
                    if j < tn {
                        dot(&a[i * self.c2..(i + 1) * self.c2], &h_enc[j])
                            + p[j]
                            + q[i]
                            + self.head_r
                            + self.off_bias[c]
                    } else {
                        fill
                    }
                } else {
                    let d_off = c - self.window;
                    if i >= d_off {
                        let j = i - d_off;
                        dot(&a[i * self.c2..(i + 1) * self.c2], &h_enc[j])
                            + p[j]
                            + q[i]
                            + self.head_r
                            + self.off_bias[c]
                    } else {
                        fill
                    }
                };
                if s > best {
                    best = s;
                    best_cls = c;
                }
            }
            head[i] = match best_cls {
                0 => 0,
                c if c <= self.window => i + c + 1,
                c => i - (c - self.window) + 1,
            };
            score[i] = best;
        }
        Self::remove_cycles(&mut head, &score, tn);

        // Per-label relation head:
        //   logits_l(i, j) = (H_i U_l) * (H_j V_l) + q . H_i + p . H_j + r + b_l
        let mut arcs = Vec::with_capacity(tn);
        let n_labels = self.n_labels;
        for i in 0..tn {
            let h_i = &h_enc[i];
            // hu[l] = dot(H_i, col_l(rel_U)) — same term order as the
            // reference, bit-identical; contiguous access via the transpose.
            let mut hu = vec![0f32; n_labels];
            for l in 0..n_labels {
                hu[l] = dot(h_i, &self.rel_u_t[l * self.c2..(l + 1) * self.c2]);
            }
            let hq = dot(h_i, &self.rel_q);
            let head_pos = head[i];
            let hj: &[f32] = if head_pos == 0 {
                &self.root_vec
            } else {
                &h_enc[head_pos - 1]
            };
            let hjp = dot(hj, &self.rel_p);
            let mut best_l = 0usize;
            let mut best_s = f32::MIN;
            for l in 0..n_labels {
                let hv = dot(hj, &self.rel_v_t[l * self.c2..(l + 1) * self.c2]);
                let s = hu[l] * hv + hq + hjp + self.rel_r + self.rel_bias[l];
                if s > best_s {
                    best_s = s;
                    best_l = l;
                }
            }
            arcs.push(ParsedArc {
                head: head[i],
                relation: self.labels[best_l].clone(),
            });
        }
        arcs
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Cross-check the full inference path (LSTM, arc scores, cycle repair,
    /// relation head) against the numpy reference (export.py::NumpyParser) on
    /// a random model. The fixture (rand.syntax.bin + x.json + parses.json) is
    /// generated by `data_pipeline/syntax/make_parity_fixture.py`; the test
    /// skips when the fixture is absent (CI keeps the suite hermetic).
    #[test]
    fn parity_with_numpy_reference_when_fixture_present() {
        let Ok(dir) = std::env::var("SYNTAX_PARITY_DIR") else {
            eprintln!("parity fixture not set (SYNTAX_PARITY_DIR); skipping");
            return;
        };
        let dir = Path::new(&dir);
        if !dir.join("rand.syntax.bin").is_file() {
            eprintln!("parity fixture missing at {dir:?}; skipping");
            return;
        }

        let data = std::fs::read(dir.join("rand.syntax.bin")).expect("read fixture bin");
        let bin = SyntaxBin::from_bytes(&data).expect("fixture bin parses");
        let model = SyntaxModel::from_bin(bin).expect("model builds");

        let raw = std::fs::read_to_string(dir.join("x.json")).expect("read x.json");
        #[derive(serde::Deserialize)]
        struct XJson {
            sents: Vec<Vec<Vec<f64>>>,
        }
        let x: XJson = serde_json::from_str(&raw).expect("parse x.json");

        let raw = std::fs::read_to_string(dir.join("parses.json")).expect("read parses.json");
        #[derive(serde::Deserialize)]
        struct ParsedJson {
            head: usize,
            relation: String,
        }
        let expected: Vec<Vec<ParsedJson>> = serde_json::from_str(&raw).expect("parse parses.json");

        let raw = std::fs::read_to_string(dir.join("debug.json")).expect("read debug.json");
        #[derive(serde::Deserialize)]
        struct DebugSent {
            #[serde(rename = "H")]
            h: Vec<Vec<f64>>,
            pre_head: Vec<usize>,
        }
        let dbg: Vec<DebugSent> = serde_json::from_str(&raw).expect("parse debug.json");

        assert_eq!(expected.len(), x.sents.len(), "sentence count mismatch");
        for (s, (sent_x, sent_e)) in x.sents.iter().zip(expected.iter()).enumerate() {
            let rows: Vec<Vec<f32>> = sent_x
                .iter()
                .map(|row| row.iter().map(|v| *v as f32).collect())
                .collect();

            // Layer 1: BiLSTM hidden states (BLAS vs naive loops: tight tol).
            let h = model.encode(&rows);
            for (k, (gh, eh)) in h.iter().zip(dbg[s].h.iter()).enumerate() {
                let d = gh
                    .iter()
                    .zip(eh)
                    .map(|(a, b)| (a - *b as f32).abs())
                    .max_by(f32::total_cmp)
                    .unwrap_or(0.0);
                assert!(d < 1e-4, "sent {s} tok {k}: H divergence {d:.3e}");
            }

            // Layer 2: final arcs (heads + relations).
            let got = model.parse_matrix(&rows);
            assert_eq!(got.len(), sent_e.len(), "sent {s}: token count");
            for (k, (g, e)) in got.iter().zip(sent_e.iter()).enumerate() {
                assert_eq!(
                    g.head, e.head,
                    "sent {s} tok {k}: head {} != {} (numpy pre_head {}, relation {} vs {})",
                    g.head, e.head, dbg[s].pre_head[k], g.relation, e.relation
                );
                assert_eq!(g.relation, e.relation, "sent {s} tok {k}: relation");
            }
        }
    }

    /// Latency phase breakdown for the 128-token bench sentence (the one that
    /// feeds scripts/check_latency.py). Skips when packs/de.pack has no
    /// syntax.bin so CI without packs stays green.
    #[test]
    fn profile_128_token_parse_phases() {
        use std::time::Instant;
        let packs = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../packs/de.pack");
        let Ok(pack) = crate::pack::LoadedPack::open(&packs) else {
            eprintln!("de.pack not openable; skipping profile");
            return;
        };
        let Some(model) = &pack.syntax else {
            eprintln!("de.pack has no syntax.bin; skipping profile");
            return;
        };
        let clause =
            "Der Mann liest das Buch im Garten und er spricht leise mit der Frau am Tisch ";
        let long_de: String = clause.repeat(8);
        let surfaces: Vec<&str> = long_de.split_whitespace().collect();
        assert_eq!(surfaces.len(), 128);
        let toks: Vec<TokenFeatures> = surfaces
            .iter()
            .map(|s| TokenFeatures {
                surface: s,
                upos: None,
                tags: &[],
            })
            .collect();

        let x = model.build_features(&toks);
        for _ in 0..3 {
            std::hint::black_box(model.parse_matrix(&x));
        }
        let iters: f64 = 30.0;
        let t = Instant::now();
        for _ in 0..iters as u32 {
            std::hint::black_box(model.build_features(&toks));
        }
        let feat_ms = t.elapsed().as_secs_f64() / iters * 1e3;
        let t = Instant::now();
        for _ in 0..iters as u32 {
            std::hint::black_box(model.encode(&x));
        }
        let enc_ms = t.elapsed().as_secs_f64() / iters * 1e3;
        let t = Instant::now();
        for _ in 0..iters as u32 {
            std::hint::black_box(model.parse_matrix(&x));
        }
        let full_ms = t.elapsed().as_secs_f64() / iters * 1e3;
        println!(
            "profile: features={feat_ms:.3} ms encode={enc_ms:.3} ms full={full_ms:.3} ms (scorer ~= {:.3} ms)",
            full_ms - enc_ms
        );
    }

    /// Reference-vector test for the COMMITTED int8 artifact: run the
    /// reference sentence recorded in `syntax_meta.json` through the
    /// committed `syntax.bin` and require exact head + relation agreement.
    /// The export picks a reference sentence whose offset AND relation
    /// logit margins are all >= 0.1, so the comparison is stable against
    /// last-ulp differences. Skips when the committed artifact is absent
    /// (pre-commit checkouts / other languages).
    #[test]
    fn reference_vector_matches_committed_de_artifact_when_present() {
        use super::super::features::{coarse_bits_from_feats, upos_index};

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let models_dir = root.join("../data_pipeline/syntax/models/de");
        let meta_path = models_dir.join("syntax_meta.json");
        let Ok(meta_raw) = std::fs::read_to_string(&meta_path) else {
            eprintln!("committed de syntax artifact not present; skipping reference test");
            return;
        };
        let bin_path = models_dir.join("syntax.bin");
        let data = std::fs::read(&bin_path).expect("read committed syntax.bin");

        #[derive(serde::Deserialize)]
        struct RefToken {
            surface: String,
            upos: String,
            feats: String,
            head: u32,
            relation: String,
        }
        #[derive(serde::Deserialize)]
        struct RefSent {
            sentence: String,
            tokens: Vec<RefToken>,
        }
        #[derive(serde::Deserialize)]
        struct Pms {
            reference: RefSent,
        }
        #[derive(serde::Deserialize)]
        struct Meta {
            labels: Vec<String>,
            #[serde(rename = "pack_meta_syntax")]
            pms: Pms,
        }
        let meta: Meta = serde_json::from_str(&meta_raw).expect("parse committed syntax_meta.json");

        let bin = SyntaxBin::from_bytes(&data).expect("committed bin parses");
        let model = SyntaxModel::from_bin(bin).expect("model builds");
        assert_eq!(
            model.n_labels,
            meta.labels.len(),
            "label table mismatch vs committed meta"
        );
        let ref_sent = meta.pms.reference;

        // Reconstruct the feature matrix exactly as export.py::build_features
        // does (char n-gram sum | UPOS one-hot | coarse bits).
        let mut x: Vec<Vec<f32>> = Vec::with_capacity(ref_sent.tokens.len());
        for t in &ref_sent.tokens {
            let mut row = model.build_features(&[TokenFeatures {
                surface: t.surface.as_str(),
                upos: None,
                tags: &[],
            }])[0]
                .clone();
            if let Some(u) = upos_index(&t.upos) {
                row[model.emb_dim + u] = 1.0;
            }
            let bits = coarse_bits_from_feats(&t.feats);
            for (f, b) in bits.iter().enumerate() {
                if *b == 1 {
                    row[model.emb_dim + model.upos_dim + f] = 1.0;
                }
            }
            x.push(row);
        }

        let arcs = model.parse_matrix(&x);
        assert_eq!(arcs.len(), ref_sent.tokens.len());
        for (k, (arc, t)) in arcs.iter().zip(ref_sent.tokens.iter()).enumerate() {
            assert_eq!(
                arc.head, t.head as usize,
                "ref '{}' token {k} '{}': head {}, expected {}",
                ref_sent.sentence, t.surface, arc.head, t.head
            );
            assert_eq!(
                arc.relation, t.relation,
                "ref '{}' token {k} '{}': relation '{}', expected '{}'",
                ref_sent.sentence, t.surface, arc.relation, t.relation
            );
        }
    }
}
