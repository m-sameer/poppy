//! The Ichkil network (`SPEC.md §4.5`): characters in, one of sixteen mark labels per
//! character out. Three bidirectional GRU layers, two attention blocks, eight experts.
//!
//! Weights come from the published ONNX model through `data_pipeline/vocalize/export.py`.
//! The file layout is documented in `docs/pack-format.md`.

use matrixmultiply::sgemm;

pub const LABELS: usize = 16;
const MAGIC: &[u8; 8] = b"POPVOC2\0";
const NORM_EPSILON: f32 = 1e-5;
const MAX_THREADS: usize = 4;
/// Below this many characters per thread, starting one costs more than it saves.
const MIN_ROWS_PER_THREAD: usize = 24;

/// `rows x cols` weights; a layer maps `rows` inputs to `cols` outputs.
struct Matrix {
    rows: usize,
    cols: usize,
    values: Vec<f32>,
}

impl Matrix {
    fn transposed(&self) -> Self {
        let mut values = vec![0f32; self.values.len()];
        for (r, row) in self.values.chunks_exact(self.cols).enumerate() {
            for (c, v) in row.iter().enumerate() {
                values[c * self.rows + r] = *v;
            }
        }
        Self {
            rows: self.cols,
            cols: self.rows,
            values,
        }
    }
}

/// Outputs computed together: as many as fit in processor registers.
const PANEL: usize = 16;

/// Weights for products with a single row, which a GRU needs one of per character. The
/// columns of each panel lie next to each other, so every output is loaded and stored once.
struct Panels {
    rows: usize,
    values: Vec<[f32; PANEL]>,
}

impl Panels {
    fn new(matrix: &Matrix) -> Self {
        let panels = matrix.cols.div_ceil(PANEL);
        let mut values = vec![[0f32; PANEL]; panels * matrix.rows];
        for (r, row) in matrix.values.chunks_exact(matrix.cols).enumerate() {
            for (p, part) in row.chunks(PANEL).enumerate() {
                values[p * matrix.rows + r][..part.len()].copy_from_slice(part);
            }
        }
        Self {
            rows: matrix.rows,
            values,
        }
    }

    /// `out += x @ self`.
    fn add_product(&self, x: &[f32], out: &mut [f32]) {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("avx2") && std::arch::is_x86_feature_detected!("fma")
        {
            // SAFETY: the processor has both features, which is all the function requires.
            return unsafe { self.add_product_fma(x, out) };
        }
        // Every aarch64 processor can multiply and add in one step.
        #[cfg(target_arch = "aarch64")]
        return self.add_panels(x, out, f32::mul_add);
        #[cfg(not(target_arch = "aarch64"))]
        self.add_panels(x, out, |a, b, c| a * b + c);
    }

    #[cfg(target_arch = "x86_64")]
    #[target_feature(enable = "avx2,fma")]
    fn add_product_fma(&self, x: &[f32], out: &mut [f32]) {
        self.add_panels(x, out, |a, b, c| a.mul_add(b, c));
    }

    #[inline(always)]
    fn add_panels(&self, x: &[f32], out: &mut [f32], step: impl Fn(f32, f32, f32) -> f32) {
        let panels = self.values.chunks_exact(self.rows);
        for (out, panel) in out.chunks_mut(PANEL).zip(panels) {
            let mut sums = [0f32; PANEL];
            for (row, x) in panel.iter().zip(x) {
                for (sum, w) in sums.iter_mut().zip(row) {
                    *sum = step(*w, *x, *sum);
                }
            }
            add(out, &sums);
        }
    }
}

struct Linear {
    weight: Matrix,
    bias: Vec<f32>,
}

impl Linear {
    /// One output row per input row.
    fn apply(&self, x: &[f32]) -> Vec<f32> {
        let mut out = Vec::with_capacity(x.len() / self.weight.rows * self.weight.cols);
        for _ in 0..x.len() / self.weight.rows {
            out.extend_from_slice(&self.bias);
        }
        multiply(x, &self.weight.values, self.weight.rows, 1.0, &mut out);
        out
    }
}

struct Norm {
    weight: Vec<f32>,
    bias: Vec<f32>,
}

impl Norm {
    fn apply(&self, x: &[f32]) -> Vec<f32> {
        let n = self.weight.len();
        let mut out = x.to_vec();
        for row in out.chunks_exact_mut(n) {
            let mean = row.iter().sum::<f32>() / n as f32;
            let variance = row.iter().map(|v| (v - mean) * (v - mean)).sum::<f32>() / n as f32;
            let scale = 1.0 / (variance + NORM_EPSILON).sqrt();
            for ((v, w), b) in row.iter_mut().zip(&self.weight).zip(&self.bias) {
                *v = (*v - mean) * scale * w + b;
            }
        }
        out
    }
}

/// One direction of a GRU layer, gates in ONNX order: update, reset, candidate.
struct Gru {
    input: Linear,
    recurrent: Panels,
    recurrent_bias: Vec<f32>,
}

impl Gru {
    fn hidden(&self) -> usize {
        self.recurrent.rows
    }

    /// Hidden states in reading order; the backward direction reads from the end.
    fn run(&self, x: &[f32], backward: bool) -> Vec<f32> {
        let h = self.hidden();
        // The part that does not depend on earlier characters goes through in one product.
        let from_input = self.input.apply(x);
        let steps = from_input.len() / (3 * h);
        let mut out = vec![0f32; steps * h];
        let mut state = vec![0f32; h];
        let mut gates = vec![0f32; 3 * h];
        for i in 0..steps {
            let t = if backward { steps - 1 - i } else { i };
            gates.copy_from_slice(&self.recurrent_bias);
            self.recurrent.add_product(&state, &mut gates);
            let (z, rest) = gates.split_at_mut(h);
            let (r, n) = rest.split_at_mut(h);
            let given = &from_input[3 * h * t..3 * h * (t + 1)];
            for (v, x) in z.iter_mut().zip(&given[..h]) {
                *v = sigmoid(*v + x);
            }
            for (v, x) in r.iter_mut().zip(&given[h..2 * h]) {
                *v = sigmoid(*v + x);
            }
            for ((v, r), x) in n.iter_mut().zip(r).zip(&given[2 * h..]) {
                *v = tanh(*r * *v + x);
            }
            for ((s, z), n) in state.iter_mut().zip(z).zip(n) {
                *s = *z * *s + (1.0 - *z) * *n;
            }
            out[t * h..(t + 1) * h].copy_from_slice(&state);
        }
        out
    }
}

struct Attention {
    norm: Norm,
    /// Query, key and value side by side.
    projections: Linear,
    output: Linear,
    scale: Vec<f32>,
    forward_norm: Norm,
    widen: Linear,
    narrow: Linear,
    forward_scale: Vec<f32>,
}

struct Expert {
    widen: Linear,
    narrow: Linear,
}

pub struct Network {
    embedding: Matrix,
    layers: Vec<[Gru; 2]>,
    context_norm: Norm,
    heads: usize,
    blocks: Vec<Attention>,
    experts: Vec<Expert>,
    feature_norm: Norm,
    classifier: Linear,
}

/// Settings stored next to the weights.
pub struct Header {
    pub uncertain_below: f32,
    pub dictionary_margin: f32,
    /// Characters the network knows; the first has id 2, after padding and "unknown".
    pub letters: Vec<char>,
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, n: usize) -> Result<&'a [u8], String> {
        if n > self.0.len() {
            return Err("vocalize.bin is truncated".to_string());
        }
        let (head, rest) = self.0.split_at(n);
        self.0 = rest;
        Ok(head)
    }

    fn size(&mut self) -> Result<usize, String> {
        let b = self.take(4)?;
        Ok(u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize)
    }

    fn float_values(&mut self, n: usize) -> Result<Vec<f32>, String> {
        let bytes = self.take(
            n.checked_mul(4)
                .ok_or("vocalize.bin has an impossible size")?,
        )?;
        let (values, _) = bytes.as_chunks::<4>();
        Ok(values.iter().map(|b| f32::from_le_bytes(*b)).collect())
    }

    fn floats(&mut self, expected: usize) -> Result<Vec<f32>, String> {
        match self.size()? {
            n if n == expected => self.float_values(n),
            n => Err(format!("vocalize.bin has {n} values, not {expected}")),
        }
    }

    fn matrix(&mut self, rows: Option<usize>, cols: usize) -> Result<Matrix, String> {
        let found = (self.size()?, self.size()?);
        let rows = rows.unwrap_or(found.0);
        if found != (rows, cols) {
            return Err(format!(
                "vocalize.bin has a matrix {found:?}, not {:?}",
                (rows, cols)
            ));
        }
        let scales = self.float_values(rows)?;
        let bytes = self.take(rows.checked_mul(cols).ok_or("vocalize.bin is damaged")?)?;
        let values = bytes
            .chunks_exact(cols)
            .zip(&scales)
            .flat_map(|(row, scale)| row.iter().map(move |b| f32::from(*b as i8) * scale))
            .collect();
        Ok(Matrix { rows, cols, values })
    }

    fn linear(&mut self, rows: usize, cols: usize) -> Result<Linear, String> {
        Ok(Linear {
            weight: self.matrix(Some(rows), cols)?,
            bias: self.floats(cols)?,
        })
    }

    fn norm(&mut self, n: usize) -> Result<Norm, String> {
        Ok(Norm {
            weight: self.floats(n)?,
            bias: self.floats(n)?,
        })
    }

    fn gru(&mut self, width: usize, h: usize) -> Result<Gru, String> {
        let input = self.matrix(Some(3 * h), width)?.transposed();
        let recurrent = Panels::new(&self.matrix(Some(3 * h), h)?.transposed());
        let bias = self.floats(6 * h)?;
        Ok(Gru {
            input: Linear {
                weight: input,
                bias: bias[..3 * h].to_vec(),
            },
            recurrent,
            recurrent_bias: bias[3 * h..].to_vec(),
        })
    }
}

/// Model width, GRU width per direction, inner width, and what each expert returns.
const WIDTH: usize = 320;
const HIDDEN: usize = WIDTH / 2;
const INNER: usize = 640;
const FEATURES: usize = 160;

impl Network {
    pub fn from_bytes(data: &[u8]) -> Result<(Header, Self), String> {
        let mut r = Reader(data);
        if r.take(MAGIC.len())? != MAGIC {
            return Err("vocalize.bin has the wrong magic or version".to_string());
        }
        let (layers, blocks, experts, heads) = (r.size()?, r.size()?, r.size()?, r.size()?);
        let sane = |n: usize| (1..=16).contains(&n);
        if ![layers, blocks, experts, heads].into_iter().all(sane) || !WIDTH.is_multiple_of(heads) {
            return Err("vocalize.bin has impossible sizes".to_string());
        }
        let settings = r.float_values(2)?;
        let length = r.size()?;
        let letters: Vec<char> = std::str::from_utf8(r.take(length)?)
            .map_err(|e| format!("vocalize.bin letters are not UTF-8: {e}"))?
            .chars()
            .collect();
        let header = Header {
            uncertain_below: settings[0],
            dictionary_margin: settings[1],
            letters,
        };
        let network = Self {
            embedding: r.matrix(Some(header.letters.len() + 2), WIDTH)?,
            layers: (0..layers)
                .map(|_| Ok([r.gru(WIDTH, HIDDEN)?, r.gru(WIDTH, HIDDEN)?]))
                .collect::<Result<_, String>>()?,
            context_norm: r.norm(WIDTH)?,
            heads,
            blocks: (0..blocks)
                .map(|_| {
                    Ok(Attention {
                        norm: r.norm(WIDTH)?,
                        projections: r.linear(WIDTH, 3 * WIDTH)?,
                        output: r.linear(WIDTH, WIDTH)?,
                        scale: r.floats(WIDTH)?,
                        forward_norm: r.norm(WIDTH)?,
                        widen: r.linear(WIDTH, INNER)?,
                        narrow: r.linear(INNER, WIDTH)?,
                        forward_scale: r.floats(WIDTH)?,
                    })
                })
                .collect::<Result<_, String>>()?,
            experts: (0..experts)
                .map(|_| {
                    let gate = r.floats(1)?[0];
                    let mut widen = r.linear(WIDTH, INNER)?;
                    widen.weight.values.iter_mut().for_each(|v| *v *= gate);
                    let narrow = r.linear(INNER, FEATURES)?;
                    Ok(Expert { widen, narrow })
                })
                .collect::<Result<_, String>>()?,
            feature_norm: r.norm(FEATURES)?,
            classifier: r.linear(FEATURES, LABELS)?,
        };
        if !r.0.is_empty() {
            return Err("vocalize.bin has trailing bytes".to_string());
        }
        Ok((header, network))
    }

    /// Log-probabilities of the labels for every character.
    pub fn run(&self, ids: &[usize]) -> Vec<[f32; LABELS]> {
        if ids.is_empty() {
            return Vec::new();
        }
        let rows = ids.len();
        let embedded: Vec<f32> = ids
            .iter()
            .flat_map(|id| &self.embedding.values[id * WIDTH..(id + 1) * WIDTH])
            .copied()
            .collect();
        let mut x = embedded.clone();
        for [forward, backward] in &self.layers {
            let (ahead, back) = if rows < MIN_ROWS_PER_THREAD {
                (forward.run(&x, false), backward.run(&x, true))
            } else {
                std::thread::scope(|scope| {
                    let ahead = scope.spawn(|| forward.run(&x, false));
                    let back = backward.run(&x, true);
                    (join(ahead), back)
                })
            };
            let (ahead, back) = (ahead.as_chunks::<HIDDEN>().0, back.as_chunks::<HIDDEN>().0);
            let pairs = ahead.iter().zip(back);
            x = pairs
                .flat_map(|(a, b)| a.iter().chain(b))
                .copied()
                .collect();
        }
        add(&mut x, &embedded);
        x = self.context_norm.apply(&x);
        for block in &self.blocks {
            x = self.attend(block, &x);
        }
        let logits = in_parallel(rows, |range| {
            self.classify(&x[range.start * WIDTH..range.end * WIDTH])
        });
        let (logits, _) = logits.as_chunks::<LABELS>();
        logits.iter().map(log_softmax).collect()
    }

    fn attend(&self, block: &Attention, x: &[f32]) -> Vec<f32> {
        let rows = x.len() / WIDTH;
        let size = WIDTH / self.heads;
        let projected = in_parallel(rows, |range| {
            let part = &x[range.start * WIDTH..range.end * WIDTH];
            block.projections.apply(&block.norm.apply(part))
        });
        in_parallel(rows, |range| {
            let count = range.len();
            let mut mixed = vec![0f32; count * WIDTH];
            let mut weights = vec![0f32; count * rows];
            for head in 0..self.heads {
                let at = |part: usize, row: usize| {
                    &projected[row * 3 * WIDTH + part * WIDTH + head * size..]
                };
                product(
                    [count, size, rows],
                    1.0 / (size as f32).sqrt(),
                    (at(0, range.start), 3 * WIDTH, 1),
                    (at(1, 0), 1, 3 * WIDTH),
                    0.0,
                    (&mut weights, rows),
                );
                weights.chunks_exact_mut(rows).for_each(softmax);
                product(
                    [count, rows, size],
                    1.0,
                    (&weights, rows, 1),
                    (at(2, 0), 3 * WIDTH, 1),
                    0.0,
                    (&mut mixed[head * size..], WIDTH),
                );
            }
            let mut out = block.output.apply(&mixed);
            scale_rows(&mut out, &block.scale);
            add(&mut out, &x[range.start * WIDTH..range.end * WIDTH]);
            let mut inner = block.widen.apply(&block.forward_norm.apply(&out));
            gelu(&mut inner);
            let mut change = block.narrow.apply(&inner);
            scale_rows(&mut change, &block.forward_scale);
            add(&mut out, &change);
            out
        })
    }

    fn classify(&self, x: &[f32]) -> Vec<f32> {
        let mut sum = vec![0f32; x.len() / WIDTH * FEATURES];
        for expert in &self.experts {
            let mut inner = expert.widen.apply(x);
            gelu(&mut inner);
            add(&mut sum, &expert.narrow.apply(&inner));
        }
        let share = 1.0 / self.experts.len() as f32;
        sum.iter_mut().for_each(|v| *v *= share);
        self.classifier.apply(&self.feature_norm.apply(&sum))
    }
}

fn join<T>(worker: std::thread::ScopedJoinHandle<T>) -> T {
    worker
        .join()
        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
}

/// Splits `rows` over a few threads and puts the results back together in order.
fn in_parallel(rows: usize, work: impl Fn(std::ops::Range<usize>) -> Vec<f32> + Sync) -> Vec<f32> {
    let cores = std::thread::available_parallelism().map_or(1, usize::from);
    let threads = (rows / MIN_ROWS_PER_THREAD).clamp(1, cores.min(MAX_THREADS));
    let share = rows.div_ceil(threads);
    let range = |i: usize| (i * share).min(rows)..((i + 1) * share).min(rows);
    std::thread::scope(|scope| {
        let work = &work;
        let others: Vec<_> = (1..threads)
            .map(|i| scope.spawn(move || work(range(i))))
            .collect();
        let mut out = work(range(0));
        for worker in others {
            out.extend(join(worker));
        }
        out
    })
}

/// A matrix with the distance between its rows and between its columns.
type View<'a> = (&'a [f32], usize, usize);

/// `out = beta * out + alpha * a @ b` for `a` of `m x k` and `b` of `k x n`.
fn product(
    [m, k, n]: [usize; 3],
    alpha: f32,
    (a, a_row, a_col): View,
    (b, b_row, b_col): View,
    beta: f32,
    (out, out_row): (&mut [f32], usize),
) {
    if m == 0 || k == 0 || n == 0 {
        return;
    }
    assert!((m - 1) * a_row + (k - 1) * a_col < a.len());
    assert!((k - 1) * b_row + (n - 1) * b_col < b.len());
    assert!(out_row >= n && (m - 1) * out_row + n <= out.len());
    // SAFETY: the asserts keep every element inside its slice, and rows of `out` do not overlap.
    unsafe {
        sgemm(
            m,
            k,
            n,
            alpha,
            a.as_ptr(),
            a_row as isize,
            a_col as isize,
            b.as_ptr(),
            b_row as isize,
            b_col as isize,
            beta,
            out.as_mut_ptr(),
            out_row as isize,
            1,
        );
    }
}

/// `out += alpha * x @ weights`, where `weights` has `inputs` rows.
fn multiply(x: &[f32], weights: &[f32], inputs: usize, alpha: f32, out: &mut [f32]) {
    let (rows, cols) = (x.len() / inputs, weights.len() / inputs);
    product(
        [rows, inputs, cols],
        alpha,
        (x, inputs, 1),
        (weights, cols, 1),
        1.0,
        (out, cols),
    );
}

fn add(out: &mut [f32], x: &[f32]) {
    out.iter_mut().zip(x).for_each(|(o, v)| *o += v);
}

fn scale_rows(out: &mut [f32], scale: &[f32]) {
    for row in out.chunks_exact_mut(scale.len()) {
        row.iter_mut().zip(scale).for_each(|(v, s)| *v *= s);
    }
}

/// `e^x` to about seven digits. Plain arithmetic, so the compiler can do several at a time;
/// the standard library's version is a call per number.
#[inline(always)]
fn exp(x: f32) -> f32 {
    // Adding this leaves the nearest whole number in the lowest bits.
    const ROUND: f32 = 12_582_912.0;
    let x = x.clamp(-87.0, 88.0);
    let shifted = x * std::f32::consts::LOG2_E + ROUND;
    let n = shifted - ROUND;
    let r = x - n * 0.693_359_4 + n * 2.121_944_4e-4;
    let power = f32::from_bits(
        shifted
            .to_bits()
            .wrapping_sub(ROUND.to_bits())
            .wrapping_add(127)
            << 23,
    );
    let tail = 0.041_666_67 + r * (0.008_333_34 + r * 0.001_388_9);
    power * (1.0 + r * (1.0 + r * (0.5 + r * (0.166_666_67 + r * tail))))
}

#[inline(always)]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + exp(-x))
}

#[inline(always)]
fn tanh(x: f32) -> f32 {
    1.0 - 2.0 / (1.0 + exp(2.0 * x))
}

/// `x * Φ(x)`, with the error function from Abramowitz and Stegun 7.1.26.
fn gelu(values: &mut [f32]) {
    for v in values {
        let x = v.abs() * std::f32::consts::FRAC_1_SQRT_2;
        let t = 1.0 / (1.0 + 0.327_591_1 * x);
        let series = t
            * (0.254_829_6
                + t * (-0.284_496_74 + t * (1.421_413_7 + t * (-1.453_152 + t * 1.061_405_4))));
        let tail = 0.5 * series * exp(-x * x);
        // The smaller half of the normal distribution, mirrored for positive numbers.
        *v = v.max(0.0) - v.abs() * tail;
    }
}

fn softmax(row: &mut [f32]) {
    let top = row.iter().copied().fold(f32::MIN, f32::max);
    row.iter_mut().for_each(|v| *v = exp(*v - top));
    let share = 1.0 / row.iter().sum::<f32>();
    row.iter_mut().for_each(|v| *v *= share);
}

fn log_softmax(logits: &[f32; LABELS]) -> [f32; LABELS] {
    let top = logits.iter().copied().fold(f32::MIN, f32::max);
    let total: f32 = logits.iter().map(|v| (v - top).exp()).sum();
    logits.map(|v| v - top - total.ln())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_damaged_files() {
        assert!(Network::from_bytes(b"POPVOC1\0").is_err());
        assert!(Network::from_bytes(b"POPVOC2\0\x03\0\0\0").is_err());
    }

    /// Log-probabilities of ONNX Runtime for the same weights.
    #[test]
    fn agrees_with_the_published_model() {
        let root = concat!(env!("CARGO_MANIFEST_DIR"), "/../../");
        let model = format!("{root}data_pipeline/vocalize/models/ar/vocalize.bin");
        let (_, network) = Network::from_bytes(&std::fs::read(model).unwrap()).unwrap();
        #[derive(serde::Deserialize)]
        struct Case {
            ids: Vec<usize>,
            scores: Vec<[f32; LABELS]>,
        }
        let cases: Vec<Case> =
            serde_json::from_str(include_str!("../../tests/fixtures/ichkil.json")).unwrap();
        for case in cases {
            let found = network.run(&case.ids);
            assert_eq!(found.len(), case.scores.len());
            for (a, b) in found.iter().flatten().zip(case.scores.iter().flatten()) {
                assert!((a - b).abs() < 5e-3, "{a} instead of {b}");
            }
        }
    }

    #[test]
    fn fast_functions_match_the_exact_ones() {
        for i in -400..400 {
            let x = i as f32 / 40.0;
            assert!((exp(x) / x.exp() - 1.0).abs() < 1e-6, "exp {x}");
            assert!((sigmoid(x) - 1.0 / (1.0 + (-x).exp())).abs() < 1e-6);
            assert!((tanh(x) - x.tanh()).abs() < 1e-6, "tanh {x}");
        }
        // Reference values of x * Φ(x).
        for (x, y) in [
            (0.0, 0.0),
            (1.0, 0.841_344_7),
            (-1.0, -0.158_655_3),
            (-3.0, -0.004_049_7),
            (4.0, 3.999_873_3),
        ] {
            let mut v = [x];
            gelu(&mut v);
            assert!((v[0] - y).abs() < 2e-6, "gelu {x}: {}", v[0]);
        }
    }
}
