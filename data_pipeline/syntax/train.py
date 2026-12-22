"""Train the Poppy fast dependency parser for a language (one-off step).

Architecture (S1, de — see docs/superpowers/specs/2026-12-21-syntactic-analysis-design.md
and the documented deviation note in SPEC.md §Syntactic Analysis):

    Single-layer BiLSTM encoder, hidden 64/direction (128 to the scorer),
    over the word-only token sequence, with per-token features
    [char 3-5-gram embedding sum (25000 x 10) | UPOS one-hot (18) | coarse bits (6)]
    + dropout(0.2) on the encoder output + two factorized bilinear arc scorers
    (head/offset, per-label relation) with a learned root vector.

Head (offset) arc score:
    s(i, j) = (H_i W) . H_j + p . H_j + q . H_i + r
The candidate-side term p.H_j and the dependent-side term q.H_i are precomputed
per token; per candidate only (H_i W).H_j (a 128-dim dot) is evaluated. The
factorized bilinear scorer replaces the design's MLP arc classifier (the MLP
variant cannot meet the <= 5 ms syntax latency budget / 10 ms CI bench guard on
x86). Capacity is fixed by the de.pack budget (~450K params int8; a second LSTM
layer does not fit, and hidden 96 is disqualified on latency — see gates.py).
Dropout 0.2 + a long cosine schedule are required: without regularization the
model overfits (train UAS 90.4 vs dev 82.2, no dropout).

Training data: UD v2.14 German-GSD train + German-HDT train (a-1..b-2, 4
files, ~153K sentences). The dev split — and therefore the UAS gate — is the
frozen GSD dev only. The UAS gate (de >= 92) is the arbiter.

Determinism: fixed seed 20261221, CPU device.

Usage:
    data_pipeline/.venv/bin/python -m data_pipeline.syntax.train de
Outputs:
    data_pipeline/.cache/ud/de-gsd/model_fp32.pt
    data_pipeline/.cache/ud/de-gsd/train_summary.json
"""

from __future__ import annotations

import json
import random
import sys
import time
from dataclasses import dataclass
from pathlib import Path

import torch
import torch.nn as nn
import torch.nn.functional as F

from data_pipeline.common.download import sha256_file
from data_pipeline.syntax.conllu import ConlluSentence, read_conllu, word_only
from data_pipeline.syntax.features import (
    CHAR_BUCKETS,
    NGRAM_MAX,
    NGRAM_MIN,
    UPOS_INDEX,
    coarse_bits_from_feats,
    fnv1a_64,
)
from data_pipeline.syntax.gates import ARCHITECTURE, MAX_QUANT_UAS_DROP, UAS_THRESHOLD

SEED = 20261221
ROOT_DIR = Path(__file__).resolve().parent.parent


class FastParser(nn.Module):
    def __init__(self, arch: dict[str, float], n_labels: int, n_offsets: int):
        super().__init__()
        self.hidden = arch["hidden"]  # per direction
        self.concat = 2 * arch["hidden"]
        self.n_labels = n_labels
        self.n_offsets = n_offsets
        self.window = arch["window"]
        self.char_emb = nn.Embedding(arch["char_buckets"], arch["emb_dim"])
        self.lstm = nn.LSTM(
            arch["input_dim"], arch["hidden"], num_layers=1, batch_first=True, bidirectional=True
        )
        self.dropout = nn.Dropout(arch.get("dropout", 0.0))
        self.root_vec = nn.Parameter(torch.empty(self.concat))
        self.head_W = nn.Parameter(torch.empty(self.concat, self.concat))
        self.head_u = nn.Parameter(torch.empty(self.concat))  # candidate-side p
        self.head_v = nn.Parameter(torch.empty(self.concat))  # dependent-side q
        self.head_r = nn.Parameter(torch.zeros(1))
        # Relation scorer: per-label factorized bilinear
        #   logits_l(i, j) = (H_i U_l) * (H_j V_l) + q . H_i + p . H_j + r + b_l
        # The shared (W, u, v) bilinear of the first draft is degenerate for a
        # multi-class logit: the arc score is a constant offset across labels
        # and cancels in the softmax, leaving only rel_bias to learn.
        self.rel_U = nn.Parameter(torch.empty(self.concat, n_labels))
        self.rel_V = nn.Parameter(torch.empty(self.concat, n_labels))
        self.rel_q = nn.Parameter(torch.empty(self.concat))
        self.rel_p = nn.Parameter(torch.empty(self.concat))
        self.rel_r = nn.Parameter(torch.zeros(1))
        self.off_bias = nn.Parameter(torch.zeros(n_offsets))
        self.rel_bias = nn.Parameter(torch.zeros(n_labels))
        nn.init.normal_(self.char_emb.weight, 0.0, 0.1)
        for p in (
            self.root_vec,
            self.head_W,
            self.head_u,
            self.head_v,
            self.rel_U,
            self.rel_V,
            self.rel_q,
            self.rel_p,
        ):
            nn.init.normal_(p, 0.0, 0.02)

    def encode(self, x: torch.Tensor, pad: torch.Tensor) -> torch.Tensor:
        """x: (B, T, D), pad: (B,T) bool (True = real token) -> (B, T, 2*hidden).

        Each sentence must run at its own length: the backward LSTM must NOT
        read the zero padding that follows shorter sentences (its hidden state
        would then depend on the batch's max length, not the sentence).
        Mirrors Rust, which processes one sentence per parse call.
        """
        if x.shape[0] == 1:
            # No padding to remove; a plain call is equivalent. But torch 2.16
            # on this CPU build crashes any size-1 RNN forward under
            # torch.no_grad() ("could not create a primitive"); batch elements
            # are independent, so duplicating to B=2 is exact.
            if torch.is_grad_enabled():
                out, _ = self.lstm(x)
                return self.dropout(out)
            out, _ = self.lstm(torch.cat([x, x], 0))
            return self.dropout(out[:1])
        lens = pad.sum(dim=1).tolist()
        packed = nn.utils.rnn.pack_padded_sequence(
            x, lens, batch_first=True, enforce_sorted=False
        )
        out, _ = self.lstm(packed)
        unpacked, _ = nn.utils.rnn.pad_packed_sequence(out, batch_first=True)
        return self.dropout(unpacked)

    def _arc(
        self, H: torch.Tensor, W: torch.Tensor, u: torch.Tensor, v: torch.Tensor
    ) -> tuple[torch.Tensor, torch.Tensor, torch.Tensor]:
        """Precompute A_i = H_i W (rows), P_i = u.H_i (candidate-side), Q_i = v.H_i."""
        A = H @ W
        P = H @ u
        Q = H @ v
        return A, P, Q

    def offset_logits(self, H: torch.Tensor):
        """(B,T,n_offsets) logits; (B,T,n_offsets) candidate head positions (1-based, 0=root)."""
        B, T, D = H.shape
        A, P, Q = self._arc(H, self.head_W, self.head_u, self.head_v)
        idx = torch.arange(T, device=H.device)
        fill = torch.finfo(H.dtype).min / 4
        logits = torch.zeros(B, T, self.n_offsets, device=H.device)
        cand = torch.full((B, T, self.n_offsets), -1, dtype=torch.long, device=H.device)

        # class 0 = root: s(i, root) = A_i . root + u . root + Q_i + r
        root_A = H @ (self.root_vec @ self.head_W)
        root_P = self.root_vec @ self.head_u  # 0-d tensor (keeps grad)
        logits[:, :, 0] = root_A + root_P + Q + self.head_r
        cand[:, :, 0] = 0

        for d in range(1, self.window + 1):
            # right candidate j = i + d (0-based); exists iff idx + d < T
            jr = idx + d
            mask_r = (jr < T)[None, :].expand(B, T)
            jr_c = jr.clamp(max=T - 1)[None, :, None].expand(B, T, D)
            H_j = torch.gather(H, 1, jr_c)
            s_r = (A * H_j).sum(2) + torch.gather(P, 1, jr.clamp(max=T - 1)[None, :].expand(B, T))
            s_r = torch.where(mask_r, s_r, fill)
            logits[:, :, d] = s_r + Q + self.head_r
            cand[:, :, d] = torch.where(mask_r, jr + 1, torch.tensor(-1, dtype=torch.long, device=H.device))

            # left candidate j = i - d
            jl = idx - d
            mask_l = (jl >= 0)[None, :].expand(B, T)
            jl_c = jl.clamp(min=0)[None, :, None].expand(B, T, D)
            H_j = torch.gather(H, 1, jl_c)
            s_l = (A * H_j).sum(2) + torch.gather(P, 1, jl.clamp(min=0)[None, :].expand(B, T))
            s_l = torch.where(mask_l, s_l, fill)
            logits[:, :, self.window + d] = s_l + Q + self.head_r
            cand[:, :, self.window + d] = torch.where(
                mask_l, jl + 1, torch.tensor(-1, dtype=torch.long, device=H.device)
            )
        return logits + self.off_bias, cand

    def relation_logits(self, H: torch.Tensor, cand_pos: torch.Tensor) -> torch.Tensor:
        """(B,T,n_labels) logits for arcs (i, cand_pos[i]); cand_pos 1-based, 0=root.

        Per-label factorized bilinear:
            logits_l(i, j) = (H_i U_l) * (H_j V_l) + q . H_i + p . H_j + r + b_l
        """
        B, T, D = H.shape
        HU = H @ self.rel_U                      # (B,T,L) dependent-side per-label
        Hq = H @ self.rel_q                       # (B,T) dependent-side shared linear
        is_root = cand_pos == 0
        j = cand_pos.clamp(min=1) - 1  # 1-based head pos -> 0-based index
        H_j = torch.gather(H, 1, j[:, :, None].expand(B, T, D))
        HJ_V = H_j @ self.rel_V                   # (B,T,L) candidate-side per-label
        HJ_p = H_j @ self.rel_p                    # (B,T) candidate-side shared linear
        # Root substitution.
        root_V = self.root_vec @ self.rel_V       # (L,)
        root_p = self.root_vec @ self.rel_p       # 0-d tensor (keeps grad)
        HJ_V = torch.where(is_root[:, :, None], root_V, HJ_V)
        HJ_p = torch.where(is_root, root_p, HJ_p)
        pair = HU * HJ_V                          # (B,T,L)
        return pair + Hq[:, :, None] + HJ_p[:, :, None] + self.rel_r + self.rel_bias

    def forward(
        self, x: torch.Tensor, pad: torch.Tensor, gold_heads: torch.Tensor, gold_deps: torch.Tensor
    ) -> tuple[torch.Tensor, tuple[torch.Tensor, torch.Tensor], torch.Tensor, torch.Tensor]:
        H = self.encode(x, pad)
        logits, cand = self.offset_logits(H)
        B, T = H.shape[0], H.shape[1]
        idx = torch.arange(T, device=H.device)

        target = torch.zeros(B, T, dtype=torch.long, device=H.device)
        for d in range(1, self.window + 1):
            right = (gold_heads == (idx + d + 1)[None, :]) & ((idx + d) < T)[None, :]
            left = (gold_heads == (idx - d + 1)[None, :]) & ((idx - d) >= 0)[None, :]
            target = torch.where(right, d, target)
            target = torch.where(left, self.window + d, target)
        in_window = target != 0
        target = torch.where(pad & in_window, target, 0)

        pad_fill = torch.finfo(logits.dtype).min / 4
        K = logits.size(2)
        off_loss = F.cross_entropy(
            logits.masked_fill(~pad[:, :, None], pad_fill).reshape(B * T, K),
            target.reshape(B * T),
            reduction="none",
        ).reshape(B, T)
        off_loss = off_loss.masked_fill(~pad, 0.0).sum() / pad.sum().clamp(min=1)

        cand_gold = cand.gather(2, target[:, :, None]).squeeze(2)
        rel_logit = self.relation_logits(H, cand_gold)
        L = rel_logit.size(2)
        rel_loss = F.cross_entropy(
            rel_logit.masked_fill(~pad[:, :, None], pad_fill).reshape(B * T, L),
            gold_deps.clamp(min=0).reshape(B * T),
            reduction="none",
        ).reshape(B, T)
        rel_mask = pad & in_window & (gold_deps >= 0)
        rel_loss_v = (
            rel_loss.masked_fill(~rel_mask, 0.0).sum() / rel_mask.sum()
            if rel_mask.any()
            else torch.zeros((), device=H.device)
        )
        return off_loss + rel_loss_v, (logits, cand), off_loss, rel_loss_v


def remove_cycles(head: torch.Tensor, score: torch.Tensor, pad: torch.Tensor) -> torch.Tensor:
    """Deterministic cycle removal.

    head: (B,T) 1-based head positions, 0 = root. score: (B,T) logit of the chosen
    arc. Repeatedly finds a cycle in the functional graph and reassigns the
    cycle arc with the lowest (score, token pos, head pos) key to root.
    """
    head = head.clone()
    B, T = head.shape
    for b in range(B):
        for _ in range(T):
            active = [i + 1 for i in range(T) if pad[b, i] and head[b, i] != 0]
            if not active:
                break
            active_set = set(active)
            cycle: list[int] = []
            for start in active:
                path: list[int] = []
                pos: dict[int, int] = {}
                cur = start
                while cur in active_set and head[b, cur - 1] != 0:
                    if cur in pos:
                        cycle = path[pos[cur] :]
                        break
                    pos[cur] = len(path)
                    path.append(cur)
                    cur = int(head[b, cur - 1])
                if cycle:
                    break
            if not cycle:
                break
            worst = min(cycle, key=lambda i: (float(score[b, i - 1]), i, int(head[b, i - 1])))
            head[b, worst - 1] = 0
    return head


@dataclass(frozen=True)
class StaticSplit:
    """Pre-tokenized, feature-precomputed split (static across epochs)."""

    x: list[torch.Tensor]  # per sentence (T, D) — upos + coarse bits part
    buckets: list[torch.Tensor]  # per sentence (T, K) long, -1 padded
    pad_len: list[int]
    gold_h: list[torch.Tensor]  # (T,) 1-based, 0=root
    gold_d: list[torch.Tensor]  # (T,) label index
    forms: list[str]


def precompute_split(ws: list[ConlluSentence], label_idx: dict[str, int], arch: dict[str, float]) -> StaticSplit:
    x_rows, bucket_rows, lens, gold_h, gold_d, forms = [], [], [], [], [], []
    for s in ws:
        lim = min(len(s.tokens), arch["seq_len_cap"])
        T = lim
        x = torch.zeros(T, arch["input_dim"])
        bk: list[list[int]] = []
        gh = torch.zeros(T, dtype=torch.long)
        gd = torch.zeros(T, dtype=torch.long)
        for k in range(T):
            t = s.tokens[k]
            upos = UPOS_INDEX.get(t.upos, -1)
            if upos >= 0:
                x[k, arch["emb_dim"] + upos] = 1.0
            for f, bit in enumerate(coarse_bits_from_feats(t.feats)):
                if bit:
                    x[k, arch["emb_dim"] + arch["upos_dim"] + f] = 1.0
            s_ = "\x01" + t.form.lower() + "\x02"
            buckets: set[int] = set()
            for n in range(NGRAM_MIN, NGRAM_MAX + 1):
                for i in range(len(s_) - n + 1):
                    buckets.add(fnv1a_64(s_[i : i + n].encode("utf-8")) % CHAR_BUCKETS)
            bk.append(sorted(buckets))
            gh[k] = t.head if t.head <= T else 0
            gd[k] = label_idx.get(t.dep, 0)
        K = max((len(b) for b in bk), default=0)
        mat = torch.full((T, max(K, 1)), -1, dtype=torch.long)
        for k in range(T):
            if bk[k]:
                mat[k, : len(bk[k])] = torch.tensor(bk[k], dtype=torch.long)
        x_rows.append(x)
        bucket_rows.append(mat)
        lens.append(T)
        gold_h.append(gh)
        gold_d.append(gd)
        forms.append(" ".join(s.tokens[k].form for k in range(T)))
    return StaticSplit(
        x=x_rows, buckets=bucket_rows, pad_len=lens, gold_h=gold_h, gold_d=gold_d, forms=forms
    )


def move_split_to_device(split: StaticSplit, device: torch.device) -> StaticSplit:
    """Move all tensors in a StaticSplit to the target device."""
    return StaticSplit(
        x=[t.to(device) for t in split.x],
        buckets=[t.to(device) for t in split.buckets],
        pad_len=split.pad_len,
        gold_h=[t.to(device) for t in split.gold_h],
        gold_d=[t.to(device) for t in split.gold_d],
        forms=split.forms,
    )


def stack_batch(split: StaticSplit, idxs: list[int], arch: dict[str, float], device: torch.device | None = None):
    B = len(idxs)
    T = max(split.pad_len[i] for i in idxs)
    D = arch["input_dim"]
    dev = device if device is not None else torch.device("cpu")
    x = torch.zeros(B, T, D, device=dev)
    pad = torch.zeros(B, T, dtype=torch.bool, device=dev)
    gold_h = torch.zeros(B, T, dtype=torch.long, device=dev)
    gold_d = torch.zeros(B, T, dtype=torch.long, device=dev)
    Kmax = 1
    for b, i in enumerate(idxs):
        T_i = split.pad_len[i]
        Kmax = max(Kmax, split.buckets[i].size(1))
        x[b, :T_i] = split.x[i][:T_i]
        pad[b, :T_i] = True
        gold_h[b, :T_i] = split.gold_h[i][:T]
        gold_d[b, :T_i] = split.gold_d[i][:T]
    emb_idx = torch.full((B, T, Kmax), -1, dtype=torch.long, device=dev)
    for b, i in enumerate(idxs):
        T_i = split.pad_len[i]
        mat = split.buckets[i][:T_i]
        W = mat.size(1)
        if W:
            emb_idx[b, :T_i, :W] = mat
    return x, pad, gold_h, gold_d, emb_idx


def run_epoch(
    model: FastParser,
    split: StaticSplit,
    order: list[int],
    arch: dict[str, float],
    batch: int,
    opt: torch.optim.Optimizer | None,
    device: torch.device | None = None,
) -> tuple[float, float]:
    total_off = total_rel = 0.0
    for start in range(0, len(order), batch):
        idxs = order[start : start + batch]
        x, pad, gold_h, gold_d, emb_idx = stack_batch(split, idxs, arch, device)
        valid = emb_idx != -1
        e = F.embedding(emb_idx.masked_fill(~valid, 0), model.char_emb.weight)
        emb_sum = (e * valid[:, :, :, None]).sum(2)
        x[..., : arch["emb_dim"]] = emb_sum  # x already carries upos+feats at emb_dim offset
        loss, _, off_l, rel_l = model(x, pad, gold_h, gold_d)
        if opt is not None:
            opt.zero_grad()
            loss.backward()
            torch.nn.utils.clip_grad_norm_(model.parameters(), 5.0)
            opt.step()
        total_off += float(off_l.detach())
        total_rel += float(rel_l.detach())
    n = max(1, (len(order) + batch - 1) // batch)
    return total_off / n, total_rel / n


def evaluate(
    model: FastParser,
    split: StaticSplit,
    arch: dict[str, float],
    batch: int,
    fix_cycles: bool = True,
    device: torch.device | None = None,
) -> tuple[float, int]:
    """Returns (dev UAS %, arcs reassigned by cycle repair)."""
    model.eval()
    correct = total = broken = 0
    with torch.no_grad():
        for start in range(0, len(split.pad_len), batch):
            idxs = list(range(start, min(start + batch, len(split.pad_len))))
            x, pad, gold_h, gold_d, emb_idx = stack_batch(split, idxs, arch, device)
            valid = emb_idx != -1
            e = F.embedding(emb_idx.masked_fill(~valid, 0), model.char_emb.weight)
            x[..., : arch["emb_dim"]] = (e * valid[:, :, :, None]).sum(2)
            _, (logits, cand), _, _ = model(x, pad, gold_h, gold_d)
            pred_class = logits.argmax(2)
            pred_head = cand.gather(2, pred_class[:, :, None]).squeeze(2)
            score = logits.gather(2, pred_class[:, :, None]).squeeze(2)
            if fix_cycles:
                fixed = remove_cycles(pred_head, score, pad)
                broken += int((fixed != pred_head).masked_select(pad).sum().item())
                pred_head = fixed
            pred_head = pred_head.masked_fill(~pad, 0)
            correct += int((pred_head == gold_h).masked_select(pad).sum().item())
            total += int(pad.sum().item())
    model.train()
    return 100.0 * correct / max(total, 1), broken


def main() -> int:
    if len(sys.argv) < 2 or sys.argv[1] != "de":
        print("usage: train.py de", file=sys.stderr)
        return 2
    arch = ARCHITECTURE["de"]
    cache = ROOT_DIR / ".cache" / "ud" / "de-gsd"
    hdt_cache = ROOT_DIR / ".cache" / "ud" / "de-hdt"
    ws_train = [word_only(s) for s in read_conllu(str(cache / "de_gsd-ud-train.conllu"))]
    hdt_files = [
        "de_hdt-ud-train-a-1.conllu",
        "de_hdt-ud-train-a-2.conllu",
        "de_hdt-ud-train-b-1.conllu",
        "de_hdt-ud-train-b-2.conllu",
    ]
    for fname in hdt_files:
        path = hdt_cache / fname
        if not path.exists():
            raise SystemExit(
                f"missing {path} — run `python3 -m data_pipeline.syntax.download de` first"
            )
        ws_train += [word_only(s) for s in read_conllu(str(path))]
    # Dev stays frozen GSD only: the UAS gate is defined on the GSD dev split.
    ws_dev = [word_only(s) for s in read_conllu(str(cache / "de_gsd-ud-dev.conllu"))]
    labels = {t.dep for s in ws_train for t in s.tokens}
    labels.add("root")
    label_table = ["root"] + sorted(l for l in labels if l != "root")
    label_idx = {l: i for i, l in enumerate(label_table)}
    print(
        f"[train] de: {len(ws_train)} train (GSD+HDT) / {len(ws_dev)} dev (GSD) sentences, "
        f"{len(label_table)} labels, arch={arch}"
    )

    random.seed(SEED)
    torch.manual_seed(SEED)

    # Device selection: prefer MPS (Apple Silicon GPU) if available, fall back to CPU.
    if torch.backends.mps.is_available():
        device = torch.device("mps")
        print(f"[train] using MPS (Apple Silicon GPU) for training")
    else:
        device = torch.device("cpu")
        print(f"[train] using CPU for training (MPS not available)")

    print("[train] precomputing features ...")
    train = precompute_split(ws_train, label_idx, arch)
    dev = precompute_split(ws_dev, label_idx, arch)

    # Move precomputed features to the training device
    if device.type != "cpu":
        train = move_split_to_device(train, device)
        dev = move_split_to_device(dev, device)

    model = FastParser(arch, n_labels=len(label_table), n_offsets=arch["n_offsets"]).float().to(device)
    n_params = sum(p.numel() for p in model.parameters())
    print(f"[train] parameters: {n_params:,}")
    opt = torch.optim.Adam(model.parameters(), lr=1e-3, weight_decay=1e-5)

    epochs = 60
    patience = 10
    sched = torch.optim.lr_scheduler.CosineAnnealingLR(opt, T_max=epochs, eta_min=5e-5)
    best_uas = 0.0
    best_state: dict | None = None
    bad_epochs = 0
    t0 = time.time()
    for epoch in range(1, epochs + 1):
        order = list(range(len(ws_train)))
        random.shuffle(order)
        off_avg, rel_avg = run_epoch(model, train, order, arch, batch=64, opt=opt, device=device)
        dev_uas, _broken = evaluate(model, dev, arch, batch=64, device=device)
        sched.step()
        dt = (time.time() - t0) / 60
        print(
            f"[train] epoch {epoch:2d}: off={off_avg:.4f} rel={rel_avg:.4f} "
            f"dev_uas={dev_uas:.2f} elapsed={dt:.1f}m"
        )
        if dev_uas > best_uas:
            best_uas = dev_uas
            # Save state to CPU (MPS tensors can't be serialized directly)
            best_state = {k: v.detach().cpu().clone() for k, v in model.state_dict().items()}
            bad_epochs = 0
        else:
            bad_epochs += 1
        if bad_epochs >= patience:
            print(f"[train] early stop at epoch {epoch} (best dev UAS {best_uas:.2f})")
            break

    if best_state is None:
        raise RuntimeError("training produced no valid checkpoint")
    model.load_state_dict(best_state)
    dev_uas, broken = evaluate(model, dev, arch, batch=64, device=device)
    dev_uas_nocyc, _ = evaluate(model, dev, arch, batch=64, fix_cycles=False, device=device)
    out = cache / "model_fp32.pt"
    torch.save(
        {
            "state_dict": best_state,
            "label_table": label_table,
            "arch": arch,
            "seed": SEED,
            "best_dev_uas": dev_uas,
        },
        out,
    )
    data_sha = {
        "gsd_train": sha256_file(cache / "de_gsd-ud-train.conllu"),
        "gsd_dev": sha256_file(cache / "de_gsd-ud-dev.conllu"),
        "gsd_test": sha256_file(cache / "de_gsd-ud-test.conllu"),
        "hdt_train_a_1": sha256_file(hdt_cache / "de_hdt-ud-train-a-1.conllu"),
        "hdt_train_a_2": sha256_file(hdt_cache / "de_hdt-ud-train-a-2.conllu"),
        "hdt_train_b_1": sha256_file(hdt_cache / "de_hdt-ud-train-b-1.conllu"),
        "hdt_train_b_2": sha256_file(hdt_cache / "de_hdt-ud-train-b-2.conllu"),
    }
    # Always record the outcome (pass or fail) so export.py and post-mortems
    # can rely on the summary next to the checkpoint.
    summary = {
        "lang": "de",
        "dataset": "UD v2.14 German-GSD + German-HDT (r2.14, word-only; dev = GSD only)",
        "license": "CC BY-SA 4.0",
        "seed": SEED,
        "device": str(device),
        "best_dev_uas": round(dev_uas, 2),
        "dev_uas_no_cycle_repair": round(dev_uas_nocyc, 2),
        "cycle_repaired_arcs_dev": broken,
        "gate": UAS_THRESHOLD["de"],
        "gate_passed": bool(dev_uas >= UAS_THRESHOLD["de"]),
        "n_params": n_params,
        "label_table": label_table,
        "data_sha256": data_sha,
        "checkpoint": str(out),
    }
    (cache / "train_summary.json").write_text(json.dumps(summary, indent=2) + "\n")
    if dev_uas < UAS_THRESHOLD["de"]:
        print(
            f"[train] FAILED gate: dev UAS {dev_uas:.2f} < {UAS_THRESHOLD['de']} "
            f"(without cycle repair: {dev_uas_nocyc:.2f}, repaired arcs: {broken}; "
            f"quant budget {MAX_QUANT_UAS_DROP} pt not yet applied)",
            file=sys.stderr,
        )
        return 1
    print(
        f"[train] OK: best dev UAS {dev_uas:.2f} "
        f"(no repair {dev_uas_nocyc:.2f}, repaired arcs {broken}) -> {out}"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
