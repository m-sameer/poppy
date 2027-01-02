"""Export the trained parser to the int8 syntax.bin pack component.

Steps:
  1. Load the fp32 checkpoint and recompute fp32 dev UAS (gate >= UAS_THRESHOLD).
  2. Per-tensor symmetric int8 quantization (scales stored in the header).
  3. Run dev UAS with the *int8-dequantized* weights through the numpy
     reference implementation (f32, mirrors the Rust inference that the
     reference vector is asserted against).
  4. Pick a deterministic reference sentence from dev (6-12 tokens,
     >= 4 distinct relations, confident int8 margins) and record its
     per-token head/relation vector.
  5. Write data_pipeline/syntax/models/<lang>/syntax.bin + syntax_meta.json
     (the committed, CI-consumed artifacts; CI never trains or downloads).

Gates (gates.py): dev UAS >= per-language floor (fp32 AND int8),
int8 drop <= 0.5 pt, syntax.bin <= 1 MB.

Usage:
    data_pipeline/.venv/bin/python -m data_pipeline.syntax.export de|ar|en|fa
    data_pipeline/.venv/bin/python -m data_pipeline.syntax.export --selftest
"""

from __future__ import annotations

import json
import sys
from pathlib import Path

import numpy as np

from data_pipeline.common.download import sha256_file
from data_pipeline.syntax import format as fmt
from data_pipeline.syntax.conllu import ConlluSentence
from data_pipeline.syntax.engine_features import with_engine_features
from data_pipeline.syntax.features import char_buckets, feature_bits, upos_indices
from data_pipeline.syntax.gates import (
    ARCHITECTURE,
    MAX_QUANT_UAS_DROP,
    MAX_SYNTAX_BIN_BYTES,
    UAS_THRESHOLD,
)

ROOT_DIR = Path(__file__).resolve().parent.parent
CHECKPOINT_DIRS = {"de": "de-gsd", "ar": "ar-quranic", "fa": "fa-perdt"}


def _sigmoid(x: np.ndarray) -> np.ndarray:
    return 1.0 / (1.0 + np.exp(-x))


class NumpyParser:
    """Int8-dequantized f32 reference inference — mirrors Rust exactly.

    The tensor dict maps TENSOR_NAMES -> f32 numpy arrays (dequantized from
    the int8 bytes with the header scales). All arithmetic is f32, matching
    the Rust implementation; the LSTM gate conventions are torch 2.16's
    (empirically verified against the ATen primitive in the selftest):
      weight_ih/weight_hh rows, bias_ih and bias_hh: all [i, f, g, o].
    """

    def __init__(self, arch: dict[str, float], labels: list[str], tensors: dict[str, np.ndarray]):
        self.arch = arch
        self.labels = labels
        h = arch["hidden"]
        self.h = h
        self.window = arch["window"]
        n_labels = len(labels)
        t = tensors
        self.char_w = t["char_emb"].reshape(arch["char_buckets"], arch["emb_dim"])
        self.w_ih = {
            "fw": t["lstm_fw_w_ih"].reshape(4 * h, arch["input_dim"]),
            "bw": t["lstm_bw_w_ih"].reshape(4 * h, arch["input_dim"]),
        }
        self.b_ih = {"fw": t["lstm_fw_b_ih"], "bw": t["lstm_bw_b_ih"]}
        self.w_hh = {
            "fw": t["lstm_fw_w_hh"].reshape(4 * h, h),
            "bw": t["lstm_bw_w_hh"].reshape(4 * h, h),
        }
        # torch 2.16 stores bias_hh in [i, f, g, o] already (verified: the
        # old [o, i, f, g] reindex diverges from the ATen primitive by ~0.1).
        self.b_hh = {
            "fw": t["lstm_fw_b_hh"].astype(np.float32),
            "bw": t["lstm_bw_b_hh"].astype(np.float32),
        }
        c2 = 2 * h
        self.head_W = t["head_W"].reshape(c2, c2)
        self.head_u = t["head_u"]
        self.head_v = t["head_v"]
        self.head_r = float(t["head_r"][0])
        self.rel_U = t["rel_U"].reshape(c2, n_labels)
        self.rel_V = t["rel_V"].reshape(c2, n_labels)
        self.rel_q = t["rel_q"]
        self.rel_p = t["rel_p"]
        self.rel_r = float(t["rel_r"][0])
        self.off_bias = t["off_bias"]
        self.rel_bias = t["rel_bias"]
        self.root_vec = t["root_vec"]

    # ------------------------------------------------------------------ LSTM
    def _lstm_dir(self, seq: np.ndarray, name: str) -> np.ndarray:
        h = self.h
        w_ih, b_ih = self.w_ih[name], self.b_ih[name]
        w_hh, b_hh = self.w_hh[name], self.b_hh[name]
        out = np.zeros((seq.shape[0], h), dtype=np.float32)
        c = np.zeros(h, dtype=np.float32)
        hp = np.zeros(h, dtype=np.float32)
        for k in range(seq.shape[0]):
            z = (w_ih @ seq[k] + b_ih + w_hh @ hp + b_hh).astype(np.float32)
            i = _sigmoid(z[0:h])
            f = _sigmoid(z[h : 2 * h])
            g = np.tanh(z[2 * h : 3 * h])
            o = _sigmoid(z[3 * h : 4 * h])
            c = f * c + i * g
            hp = o * np.tanh(c)
            out[k] = hp
        return out

    def encode(self, X: np.ndarray) -> np.ndarray:
        """X: (T, D) f32 -> (T, 2h) f32. One sentence (no padding)."""
        fw = self._lstm_dir(X, "fw")
        bw = self._lstm_dir(X[::-1].copy(), "bw")[::-1]
        return np.concatenate([fw, bw], axis=1).astype(np.float32)

    # ----------------------------------------------------------------- arcs
    def offset_scores(self, H: np.ndarray) -> tuple[np.ndarray, np.ndarray]:
        """(T, n_offsets) logits + (T, n_offsets) cand (1-based pos, 0=root).

        Out-of-range candidates carry the same fill (f32 min / 4) as the
        torch/Rust implementations so argmax is unaffected by the mask.
        """
        Tn = H.shape[0]
        W = self.window
        A = H @ self.head_W
        P = H @ self.head_u
        Q = H @ self.head_v
        fill = np.float32(np.finfo(np.float32).min) / np.float32(4.0)
        logits = np.full((Tn, 2 * W + 1), fill, dtype=np.float32)
        cand = np.full((Tn, 2 * W + 1), -1, dtype=int)
        root_A = H @ (self.root_vec @ self.head_W)
        root_P = float(self.root_vec @ self.head_u)
        logits[:, 0] = root_A + root_P + Q + self.head_r + self.off_bias[0]
        cand[:, 0] = 0
        for i in range(Tn):
            for d in range(1, W + 1):
                if i + d < Tn:
                    s = float(A[i] @ H[i + d]) + float(P[i + d]) + float(Q[i]) + self.head_r
                    logits[i, d] = s + self.off_bias[d]
                    cand[i, d] = i + d + 1
                if i - d >= 0:
                    s = float(A[i] @ H[i - d]) + float(P[i - d]) + float(Q[i]) + self.head_r
                    logits[i, W + d] = s + self.off_bias[W + d]
                    cand[i, W + d] = i - d + 1
        return logits, cand

    def relation_scores(self, H: np.ndarray, i: int, head_pos: int) -> np.ndarray:
        """(n_labels,) logits for the arc (dependent i, head head_pos).

        Per-label factorized bilinear (must mirror train.py / model.rs):
            logits_l(i, j) = (H_i U_l) * (H_j V_l) + q . H_i + p . H_j + r + b_l
        """
        HU = H[i] @ self.rel_U  # (L,) dependent-side per-label
        Hq = float(H[i] @ self.rel_q)
        if head_pos == 0:
            HJ_V = self.root_vec @ self.rel_V  # (L,)
            HJ_p = float(self.root_vec @ self.rel_p)
        else:
            j = head_pos - 1
            HJ_V = H[j] @ self.rel_V  # (L,)
            HJ_p = float(H[j] @ self.rel_p)
        return (HU * HJ_V + Hq + HJ_p + self.rel_r + self.rel_bias).astype(np.float32)

    def _remove_cycles(self, head: np.ndarray, score: np.ndarray, Tn: int) -> np.ndarray:
        """Deterministic: break the cycle arc with the lowest (score, i, head).

        Must mirror crates/morph-core/src/syntax/model.rs exactly.
        """
        head = head.copy()
        for _ in range(Tn):
            active = [i + 1 for i in range(Tn) if head[i] != 0]
            if not active:
                break
            active_set = set(active)
            cycle: list[int] = []
            for start in active:
                path: list[int] = []
                pos: dict[int, int] = {}
                cur = start
                while cur in active_set and head[cur - 1] != 0:
                    if cur in pos:
                        cycle = path[pos[cur] :]
                        break
                    pos[cur] = len(path)
                    path.append(cur)
                    cur = int(head[cur - 1])
                if cycle:
                    break
            if not cycle:
                break
            worst = min(cycle, key=lambda i: (float(score[i - 1]), i, int(head[i - 1])))
            head[worst - 1] = 0
        return head

    def parse_sentence(
        self, X: np.ndarray
    ) -> tuple[list[tuple[int, str]], np.ndarray, list[np.ndarray]]:
        """X: (T, D) f32. Returns ([(head, relation), ...], offset logits, rel logits)."""
        Tn = X.shape[0]
        H = self.encode(X)
        logits, cand = self.offset_scores(H)
        pred_class = logits.argmax(axis=1)
        pred_head = cand[np.arange(Tn), pred_class]
        score = logits[np.arange(Tn), pred_class]
        pred_head = self._remove_cycles(pred_head, score, Tn)
        rel_logits: list[np.ndarray] = []
        rels: list[str] = []
        for i in range(Tn):
            rl = self.relation_scores(H, i, int(pred_head[i]))
            rel_logits.append(rl)
            rels.append(self.labels[int(rl.argmax())])
        return [(int(pred_head[i]), rels[i]) for i in range(Tn)], logits, rel_logits


def dequant_tensors(sbin: fmt.SyntaxBin) -> dict[str, np.ndarray]:
    out: dict[str, np.ndarray] = {}
    for idx, name in enumerate(fmt.TENSOR_NAMES):
        q = np.frombuffer(sbin.tensors[name], dtype=np.int8).astype(np.float32)
        out[name] = (q * np.float32(sbin.scales[idx])).astype(np.float32)
    return out


def build_features(s: ConlluSentence, arch: dict[str, int], char_w: np.ndarray) -> np.ndarray:
    """Per-token features exactly as features.py / Rust produce them."""
    Tn = min(len(s.tokens), arch["seq_len_cap"])
    X = np.zeros((Tn, arch["input_dim"]), dtype=np.float32)
    for k in range(Tn):
        t = s.tokens[k]
        for upos in upos_indices(t.upos):
            X[k, arch["emb_dim"] + upos] = 1.0
        for f, bit in enumerate(feature_bits(t.feats, arch["feats_dim"])):
            if bit:
                X[k, arch["emb_dim"] + arch["upos_dim"] + f] = 1.0
        for b in char_buckets(t.form):
            X[k, : arch["emb_dim"]] += char_w[b]
    return X


def _flat_state_dict(model, arch: dict[str, float]) -> dict[str, list[float]]:
    """Canonical per-tensor flattening of a FastParser (train.py) state dict."""
    h = int(arch["hidden"])
    sd = model.state_dict()
    # torch 2.x stores the two LSTM directions as separate parameters
    # (weight_*_l0 / weight_*_l0_reverse), one (4h, .) block each.
    return {
        "char_emb": sd["char_emb.weight"].flatten().tolist(),
        "lstm_fw_w_ih": sd["lstm.weight_ih_l0"].flatten().tolist(),
        "lstm_fw_b_ih": sd["lstm.bias_ih_l0"].tolist(),
        "lstm_fw_w_hh": sd["lstm.weight_hh_l0"].flatten().tolist(),
        "lstm_fw_b_hh": sd["lstm.bias_hh_l0"].tolist(),
        "lstm_bw_w_ih": sd["lstm.weight_ih_l0_reverse"].flatten().tolist(),
        "lstm_bw_b_ih": sd["lstm.bias_ih_l0_reverse"].tolist(),
        "lstm_bw_w_hh": sd["lstm.weight_hh_l0_reverse"].flatten().tolist(),
        "lstm_bw_b_hh": sd["lstm.bias_hh_l0_reverse"].tolist(),
        "head_W": sd["head_W"].flatten().tolist(),
        "head_u": sd["head_u"].tolist(),
        "head_v": sd["head_v"].tolist(),
        "head_r": sd["head_r"].tolist(),
        "rel_U": sd["rel_U"].flatten().tolist(),
        "rel_V": sd["rel_V"].flatten().tolist(),
        "rel_q": sd["rel_q"].tolist(),
        "rel_p": sd["rel_p"].tolist(),
        "rel_r": sd["rel_r"].tolist(),
        "off_bias": sd["off_bias"].tolist(),
        "rel_bias": sd["rel_bias"].tolist(),
        "root_vec": sd["root_vec"].tolist(),
    }


def _torch_state_from_arrays(
    arr: dict[str, np.ndarray], arch: dict[str, float], n_labels: int
) -> dict:
    """Rebuild a FastParser state dict from per-tensor numpy arrays (selftest)."""
    import torch

    h = int(arch["hidden"])
    d = int(arch["input_dim"])

    def t(name: str) -> torch.Tensor:
        return torch.from_numpy(np.ascontiguousarray(arr[name].astype(np.float32)))

    return {
        "char_emb.weight": t("char_emb").reshape(int(arch["char_buckets"]), int(arch["emb_dim"])),
        "lstm.weight_ih_l0": t("lstm_fw_w_ih").reshape(4 * h, d),
        "lstm.bias_ih_l0": t("lstm_fw_b_ih"),
        "lstm.weight_hh_l0": t("lstm_fw_w_hh").reshape(4 * h, h),
        "lstm.bias_hh_l0": t("lstm_fw_b_hh"),
        "lstm.weight_ih_l0_reverse": t("lstm_bw_w_ih").reshape(4 * h, d),
        "lstm.bias_ih_l0_reverse": t("lstm_bw_b_ih"),
        "lstm.weight_hh_l0_reverse": t("lstm_bw_w_hh").reshape(4 * h, h),
        "lstm.bias_hh_l0_reverse": t("lstm_bw_b_hh"),
        "head_W": t("head_W").reshape(2 * h, 2 * h),
        "head_u": t("head_u"),
        "head_v": t("head_v"),
        "head_r": t("head_r"),
        "rel_U": t("rel_U").reshape(2 * h, n_labels),
        "rel_V": t("rel_V").reshape(2 * h, n_labels),
        "rel_q": t("rel_q"),
        "rel_p": t("rel_p"),
        "rel_r": t("rel_r"),
        "off_bias": t("off_bias"),
        "rel_bias": t("rel_bias"),
        "root_vec": t("root_vec"),
    }


def _selftest() -> int:
    """Cross-validate NumpyParser against torch.

    Both sides receive the *same* dequantized f32 weights (random-init model
    -> int8 quantize -> dequantize), so any divergence is pure f32
    accumulation noise: this validates the file round-trip AND the numpy
    reference implementation in one shot.
    """
    import torch

    from data_pipeline.syntax import train as T
    from data_pipeline.syntax.conllu import read_conllu, word_only

    torch.manual_seed(0)
    arch = ARCHITECTURE["de"]
    labels = ["root", "case", "det", "nsubj", "root2", "obl", "obj", "punct"]
    model = T.FastParser(arch, n_labels=len(labels), n_offsets=arch["n_offsets"]).float()
    # Biases start at zero; randomize them so a side that forgets one is caught.
    torch.nn.init.normal_(model.off_bias)
    torch.nn.init.normal_(model.rel_bias)
    flat = _flat_state_dict(model, arch)
    sbin_tensors, scales = {}, []
    for name in fmt.TENSOR_NAMES:
        b, s = fmt.quantize_per_tensor(flat[name])
        sbin_tensors[name] = b
        scales.append(s)

    class _SB:
        pass

    sb = _SB()
    sb.tensors = sbin_tensors
    sb.scales = scales
    deq = dequant_tensors(sb)
    np_pars = NumpyParser(arch, labels, deq)

    # Torch twin holding the IDENTICAL dequantized f32 weights: any divergence
    # from here on is pure f32 accumulation noise, not quantization error.
    model_q = T.FastParser(arch, n_labels=len(labels), n_offsets=arch["n_offsets"]).float()
    model_q.load_state_dict(_torch_state_from_arrays(deq, arch, len(labels)))
    model_q.eval()

    cache = ROOT_DIR / ".cache" / "ud" / "de-gsd"
    dev = [word_only(s) for s in read_conllu(str(cache / "de_gsd-ud-dev.conllu"))[:40]]

    worst = 0.0
    for s in dev:
        Tn = min(len(s.tokens), arch["seq_len_cap"])
        X = build_features(s, arch, np_pars.char_w)
        with torch.no_grad():
            x = torch.from_numpy(X).unsqueeze(0)
            pad = torch.ones(1, Tn, dtype=torch.bool)
            H = model_q.encode(x, pad).numpy()[0]
        H_np = np_pars.encode(X)
        d = float(np.abs(H - H_np).max())
        worst = max(worst, d)
        assert d < 5e-3, f"LSTM divergence {d} on {s.tokens[0].form!r}"
        # offset logits
        with torch.no_grad():
            tl, tc = model_q.offset_logits(torch.from_numpy(H_np).unsqueeze(0))
        nl, nc = np_pars.offset_scores(H_np)
        assert np.array_equal(tc.numpy()[0], nc), "candidate mismatch"
        d2 = float(np.abs(tl.numpy()[0] - nl).max())
        worst = max(worst, d2)
        assert d2 < 5e-3, f"offset logits divergence {d2}"
        # relation logits for root + a few head positions, all tokens
        for hp in [0] + list(range(1, min(Tn, 4))):
            cand_pos = torch.full((1, Tn), hp, dtype=torch.long)
            with torch.no_grad():
                trl = model_q.relation_logits(torch.from_numpy(H_np).unsqueeze(0), cand_pos)
            for i in range(Tn):
                nrl = np_pars.relation_scores(H_np, i, hp)
                d3 = float(np.abs(trl.numpy()[0, i] - nrl).max())
                assert d3 < 5e-3, f"relation logits divergence {d3} (token={i}, head={hp})"
    print(f"[selftest] numpy<->torch max abs divergence: {worst:.2e} — OK")
    return 0


def main() -> int:
    if len(sys.argv) >= 2 and sys.argv[1] == "--selftest":
        return _selftest()
    if len(sys.argv) < 2 or sys.argv[1] not in ARCHITECTURE:
        print("usage: export.py de|ar|fa [--force] | --selftest", file=sys.stderr)
        return 2
    lang = sys.argv[1]
    # --force: dev-only escape hatch to write the artifacts even when the UAS
    # gates fail (size/quant gates stay hard). Never used by CI.
    force = "--force" in sys.argv[2:]

    import torch

    from data_pipeline.syntax import train as T

    arch = ARCHITECTURE[lang]
    cache = ROOT_DIR / ".cache" / "ud" / CHECKPOINT_DIRS[lang]
    ckpt_path = cache / "model_fp32.pt"
    if not ckpt_path.exists():
        print(f"[export] missing checkpoint {ckpt_path}; run train.py first", file=sys.stderr)
        return 1
    ckpt = torch.load(ckpt_path, map_location="cpu")
    label_table: list[str] = ckpt["label_table"]
    summary = json.loads((cache / "train_summary.json").read_text())
    print(f"[export] checkpoint: dev UAS (recorded) = {summary['best_dev_uas']}")

    # --- fp32 dev UAS (recomputed, torch) ---
    scope = None
    if lang == "ar":
        from data_pipeline.syntax import train_ar

        ws_dev = train_ar.load_dev()
        # No Quran-only scope filter: trained jointly on Quranic + UD_Arabic-PUD MSA prose.
        scope = None
    elif lang == "fa":
        from data_pipeline.syntax import train_ud

        ws_dev = train_ud.load_split(lang, "dev")
    else:
        from data_pipeline.syntax.conllu import read_conllu, word_only

        gsd = read_conllu(str(cache / "de_gsd-ud-dev.conllu"))
        ws_dev = with_engine_features([word_only(s) for s in gsd], "de")
    label_idx = {l: i for i, l in enumerate(label_table)}
    dev = T.precompute_split(ws_dev, label_idx, arch)
    model = T.FastParser(arch, n_labels=len(label_table), n_offsets=arch["n_offsets"]).float()
    model.load_state_dict(ckpt["state_dict"])
    fp32_uas, _las, _broken = T.evaluate(model, dev, arch, batch=64)
    if fp32_uas < UAS_THRESHOLD[lang]:
        if not force:
            print(
                f"[export] GATE FAIL: fp32 dev UAS {fp32_uas:.2f} < {UAS_THRESHOLD[lang]}",
                file=sys.stderr,
            )
            return 1
        print(f"[export] FORCE: fp32 dev UAS {fp32_uas:.2f} < {UAS_THRESHOLD[lang]} (bypassed)")
    print(f"[export] fp32 dev UAS = {fp32_uas:.2f}")

    # --- Quantize (per-tensor symmetric int8) ---
    flat = _flat_state_dict(model, arch)
    int8: dict[str, bytes] = {}
    scales: list[float] = []
    for name in fmt.TENSOR_NAMES:
        b, s = fmt.quantize_per_tensor(flat[name])
        int8[name] = b
        scales.append(s)

    out_dir = ROOT_DIR / "syntax" / "models" / lang
    out_dir.mkdir(parents=True, exist_ok=True)
    bin_path = out_dir / "syntax.bin"
    fmt.write_syntax_bin(
        bin_path,
        lang=lang,
        arch=arch,
        labels=label_table,
        train_seed=summary["seed"],
        scales=scales,
        tensors=int8,
        scope=scope,
    )
    size = bin_path.stat().st_size
    if size > MAX_SYNTAX_BIN_BYTES:
        print(
            f"[export] GATE FAIL: syntax.bin {size} B > {MAX_SYNTAX_BIN_BYTES} B", file=sys.stderr
        )
        return 1
    print(f"[export] syntax.bin written: {size / 1024:.1f} KB")

    # --- Int8 dev UAS (numpy reference inference, f32) ---
    sbin = fmt.parse_syntax_file(bin_path)
    assert sbin.labels == label_table
    np_pars = NumpyParser(arch, label_table, dequant_tensors(sbin))
    correct = labeled = total = 0
    for s in ws_dev:
        X = build_features(s, arch, np_pars.char_w)
        Tn = X.shape[0]
        parse, _, _ = np_pars.parse_sentence(X)
        for k in range(Tn):
            gold_head = s.tokens[k].head if s.tokens[k].head <= Tn else 0
            total += 1
            if parse[k][0] == gold_head:
                correct += 1
                labeled += parse[k][1] == s.tokens[k].dep
    int8_uas = 100.0 * correct / total
    int8_las = 100.0 * labeled / total
    print(
        f"[export] int8 dev UAS = {int8_uas:.2f}, LAS = {int8_las:.2f} (UAS drop {fp32_uas - int8_uas:.2f} pt)"
    )
    if int8_uas < UAS_THRESHOLD[lang]:
        if not force:
            print(
                f"[export] GATE FAIL: int8 dev UAS {int8_uas:.2f} < {UAS_THRESHOLD[lang]}",
                file=sys.stderr,
            )
            return 1
        print(f"[export] FORCE: int8 dev UAS {int8_uas:.2f} < {UAS_THRESHOLD[lang]} (bypassed)")
    if fp32_uas - int8_uas > MAX_QUANT_UAS_DROP:
        if not force:
            print(
                f"[export] GATE FAIL: quant drop {fp32_uas - int8_uas:.2f} pt > {MAX_QUANT_UAS_DROP}",
                file=sys.stderr,
            )
            return 1
        print(
            f"[export] FORCE: quant drop {fp32_uas - int8_uas:.2f} pt > {MAX_QUANT_UAS_DROP} (bypassed)"
        )

    # --- Reference sentence (deterministic: first dev sentence that qualifies) ---
    ref = None
    for s in ws_dev:
        Tn = len(s.tokens)
        if not (6 <= Tn <= 12):
            continue
        if len({t.dep for t in s.tokens}) < 4:
            continue
        if any(len(t.form) > 12 or "-" in t.form or "'" in t.form for t in s.tokens):
            continue
        X = build_features(s, arch, np_pars.char_w)
        parse, logits, rel_logits = np_pars.parse_sentence(X)
        ok = True
        for i in range(Tn):
            top = np.sort(logits[i])[::-1]
            if top[0] - top[1] < 0.1:
                ok = False
                break
            rl = np.sort(rel_logits[i])[::-1]
            if rl[0] - rl[1] < 0.1:
                ok = False
                break
        if not ok or sum(head == 0 for head, _ in parse) != 1:
            continue
        ref = {
            "sentence": " ".join(t.form for t in s.tokens),
            "tokens": [
                {
                    "surface": s.tokens[k].form,
                    "upos": s.tokens[k].upos,
                    "feats": s.tokens[k].feats,
                    "head": parse[k][0],
                    "relation": parse[k][1],
                }
                for k in range(Tn)
            ],
        }
        break
    if ref is None:
        print("[export] GATE FAIL: no confident reference sentence in dev split", file=sys.stderr)
        return 1
    print(f"[export] reference: {ref['sentence']!r}")

    # --- syntax_meta.json ---
    meta = {
        "syntax_bin_sha256": sha256_file(bin_path),
        "labels": label_table,
        "pack_meta_syntax": {
            "format": fmt.SYNTAX_FORMAT_VERSION,
            "language": lang,
            "uas_dev": round(int8_uas, 2),
            "uas_dev_fp32": round(fp32_uas, 2),
            "las_dev": round(int8_las, 2),
            "features": "engine",
            "quantization": "int8-symmetric",
            "dataset": summary["dataset"],
            "dataset_license": summary["license"],
            "train_split_sha256": {
                k: v
                for k, v in summary["data_sha256"].items()
                if k not in ("gsd_dev", "gsd_test", "dev", "test")
            },
            # Arabic dev verses come from the same file as the training verses.
            "dev_split_sha256": summary["data_sha256"].get("gsd_dev")
            or summary["data_sha256"].get("dev")
            or summary["data_sha256"]["quranic_treebank"],
            "tokens_cap": arch["seq_len_cap"],
            "window": arch["window"],
            "train_seed": summary["seed"],
            "n_params": summary["n_params"],
            "reference": ref,
        },
    }
    (out_dir / "syntax_meta.json").write_text(json.dumps(meta, indent=2, ensure_ascii=False) + "\n")
    print(f"[export] OK: {out_dir}/syntax.bin + syntax_meta.json")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
