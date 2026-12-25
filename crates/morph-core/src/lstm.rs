//! Single-layer bidirectional LSTM shared by the dependency parser and the vowelling model.
//!
//! Weights come from torch; the parser's results must stay bit-identical to its numpy
//! reference, so the order of additions here is part of the contract (`SPEC.md §10.3`).

#[inline]
fn sigmoid(x: f32) -> f32 {
    1.0 / (1.0 + (-x).exp())
}

/// `out += x @ rows`, where row `k` of `rows` belongs to `x[k]`. Adds the terms of each
/// output in the same order as a plain dot product, so results are bit-identical to it,
/// but the inner loop runs over independent outputs and can use SIMD.
#[inline]
pub fn add_vec_mat(out: &mut [f32], x: &[f32], rows: &[f32]) {
    add_vec_columns(out, x, rows, out.len(), 0);
}

/// `add_vec_mat` over the columns `first..first + out.len()` of rows that are `width` long.
pub fn add_vec_columns(out: &mut [f32], x: &[f32], rows: &[f32], width: usize, first: usize) {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("avx2") {
        // SAFETY: the processor has AVX2, which is all the function requires.
        return unsafe { add_vec_columns_avx2(out, x, rows, width, first) };
    }
    add_rows(out, x, rows, width, first);
}

/// The same code compiled for 8 numbers at a time instead of 4. Without fused
/// multiply-add, which rounds differently, so results stay bit-identical.
#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "avx2")]
fn add_vec_columns_avx2(out: &mut [f32], x: &[f32], rows: &[f32], width: usize, first: usize) {
    add_rows(out, x, rows, width, first);
}

#[inline(always)]
fn add_rows(out: &mut [f32], x: &[f32], rows: &[f32], width: usize, first: usize) {
    let n = out.len();
    let row = |k: usize| &rows[k * width + first..][..n];
    let (blocks, rest) = x.as_chunks::<4>();
    // Four rows per pass load and store `out` a quarter as often.
    for (b, xs) in blocks.iter().enumerate() {
        // Most parser inputs are switches that are off.
        if *xs == [0.0; 4] {
            continue;
        }
        let [r0, r1, r2, r3] = [row(4 * b), row(4 * b + 1), row(4 * b + 2), row(4 * b + 3)];
        for ((((o, w0), w1), w2), w3) in out.iter_mut().zip(r0).zip(r1).zip(r2).zip(r3) {
            *o = *o + w0 * xs[0] + w1 * xs[1] + w2 * xs[2] + w3 * xs[3];
        }
    }
    for (k, xk) in rest.iter().enumerate() {
        for (o, w) in out.iter_mut().zip(row(4 * blocks.len() + k)) {
            *o += w * xk;
        }
    }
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

/// From this length on, the directions run on two threads.
const MIN_PARALLEL_STEPS: usize = 24;

pub struct BiLstm {
    hidden: usize,
    /// `[fw, bw]`, each `[w_ih, b_ih, w_hh, b_hh]`; the matrices are transposed from disk to
    /// `input x 4h` and `h x 4h`.
    directions: Vec<[Vec<f32>; 4]>,
}

impl BiLstm {
    /// `directions` holds the torch tensors `[weight_ih, bias_ih, weight_hh, bias_hh]` of the
    /// forward, then the backward direction.
    pub fn new(input: usize, hidden: usize, directions: Vec<[&[f32]; 4]>) -> Self {
        let directions = directions
            .into_iter()
            .map(|[w_ih, b_ih, w_hh, b_hh]| {
                [
                    transpose(w_ih, 4 * hidden, input),
                    b_ih.to_vec(),
                    transpose(w_hh, 4 * hidden, hidden),
                    b_hh.to_vec(),
                ]
            })
            .collect();
        Self { hidden, directions }
    }

    /// One LSTM direction over `x` (T, D); writes h_t (T, h) into `out`.
    /// Gate order [i, f, g, o] for both bias blocks (torch 2.16 convention).
    fn lstm_dir<I: AsRef<[f32]>>(&self, x: &[I], dir: usize, out: &mut [Vec<f32>]) {
        let h = self.hidden;
        let [w_ih, b_ih, w_hh, b_hh] = &self.directions[dir];
        let mut c = vec![0f32; h];
        let mut hp = vec![0f32; h];
        let mut z = vec![0f32; 4 * h];
        for k in 0..x.len() {
            let xk = x[k].as_ref();
            for (zg, (bi, bh)) in z.iter_mut().zip(b_ih.iter().zip(b_hh)) {
                *zg = bi + bh;
            }
            add_vec_mat(&mut z, xk, w_ih);
            add_vec_mat(&mut z, &hp, w_hh);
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
    pub fn encode(&self, x: &[Vec<f32>]) -> Vec<Vec<f32>> {
        let tn = x.len();
        let mut fw = vec![vec![0f32; self.hidden]; tn];
        let mut bw_rev = vec![vec![0f32; self.hidden]; tn];
        let x_rev: Vec<&Vec<f32>> = x.iter().rev().collect();
        if tn < MIN_PARALLEL_STEPS {
            self.lstm_dir(x, 0, &mut fw);
            self.lstm_dir(&x_rev, 1, &mut bw_rev);
        } else {
            std::thread::scope(|scope| {
                scope.spawn(|| self.lstm_dir(x, 0, &mut fw));
                self.lstm_dir(&x_rev, 1, &mut bw_rev);
            });
        }
        let mut out: Vec<Vec<f32>> = Vec::with_capacity(tn);
        for k in 0..tn {
            let bw = bw_rev[tn - 1 - k].clone();
            out.push(fw[k].iter().cloned().chain(bw).collect());
        }
        out
    }
}
