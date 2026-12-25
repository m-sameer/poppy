"""Train the Arabic sentence-link parser on the Quranic Treebank (one-off step).

Each verse is seen three times: as printed with vowels, as plain unvowelled text, and split into
the treebank's own sentences. Inputs come from the engine, vowelling included, so accuracy is
what the app gets. The dev set is every verse of the held-out chapters, in both spellings,
without verses that also occur elsewhere in the Quran. It decides nothing during training.

    cargo build --release -p morph-cli && python -m data_pipeline.build_pack --lang ar
    python -m data_pipeline.syntax.train_ar            # then: python -m data_pipeline.syntax.export ar
    python -m data_pipeline.syntax.train_ar --tune     # score on other chapters, save nothing
"""

from __future__ import annotations

import json
import random
import sys

import torch

from data_pipeline.common.download import sha256_file
from data_pipeline.syntax import quranic
from data_pipeline.syntax.conllu import ConlluSentence
from data_pipeline.syntax.engine_features import with_engine_features
from data_pipeline.syntax.features import scope_bits
from data_pipeline.syntax.gates import ARCHITECTURE, UAS_THRESHOLD
from data_pipeline.syntax.train import (
    CHECKPOINT,
    ROOT_DIR,
    SEED,
    SUMMARY,
    FastParser,
    evaluate,
    precompute_split,
    run_epoch,
)

CACHE = ROOT_DIR / ".cache" / "ud" / "ar-quranic"
TUNING = frozenset({"5", "20", "41", "70", "80"})
EPOCHS = 20
BATCH = 32
LEARNING_RATE = 3e-3

# A sentence is parsed only when this share of its neighbouring word pairs occurs in the Quran.
SCOPE_MIN_SHARE = 0.5
SCOPE_BYTES = 1 << 16


def plain(typed: list[ConlluSentence]) -> list[ConlluSentence]:
    """The sentences without vowels, in today's spelling, analysed as the app would."""
    # The first pass returns each word that way; the second analyses what is left.
    return with_engine_features(with_engine_features(typed, "ar"), "ar")


def dev_verses(verses: list[ConlluSentence], held: frozenset[str]) -> list[ConlluSentence]:
    """Verses of the `held` chapters whose wording occurs nowhere else."""
    seen = {quranic.text(v) for v in verses if v.metadata["chapter"] not in held}
    out = []
    for verse in verses:
        wording = quranic.text(verse)
        if verse.metadata["chapter"] in held and len(verse.tokens) > 1 and wording not in seen:
            seen.add(wording)
            out.append(verse)
    return out


def load_dev(held: frozenset[str] = quranic.HELD_OUT) -> list[ConlluSentence]:
    """Dev verses with engine inputs: all vowelled, then all plain."""
    return with_engine_features(dev_verses(quranic.load()[0], held), "ar") + plain(
        dev_verses(quranic.load(typed=True)[0], held)
    )


def scope_filter() -> tuple[float, bytes]:
    bits = bytearray(SCOPE_BYTES)
    verses = quranic.load()[0] + quranic.load(typed=True)[0]
    for verse in with_engine_features(verses, "ar"):
        for first, second in zip(verse.tokens, verse.tokens[1:]):
            for bit in scope_bits(first.form, second.form, SCOPE_BYTES * 8):
                bits[bit // 8] |= 1 << bit % 8
    return SCOPE_MIN_SHARE, bytes(bits)


def batches(lengths: list[int]) -> list[int]:
    """All sentences in random order, those of like length together, short batch last."""
    order = sorted(range(len(lengths)), key=lambda i: lengths[i] + random.random() * 6)
    groups = [order[i : i + BATCH] for i in range(0, len(order), BATCH)]
    random.shuffle(groups)
    groups.sort(key=len, reverse=True)
    return [i for group in groups for i in group]


def main() -> int:
    tune = "--tune" in sys.argv[1:]
    held = TUNING if tune else quranic.HELD_OUT
    skip = quranic.HELD_OUT | held if tune else held
    arch = ARCHITECTURE["ar"]
    verses, sentences = quranic.load()
    dev = load_dev(held)
    vowelled = with_engine_features([v for v in verses if v.metadata["chapter"] not in skip], "ar")
    parts = with_engine_features([s for s in sentences if s.metadata["chapter"] not in skip], "ar")
    typed = [v for v in quranic.load(typed=True)[0] if v.metadata["chapter"] not in skip]
    train = vowelled + plain(typed) + parts
    labels = ["root"] + sorted({t.dep for s in train for t in s.tokens} - {"root"})
    index = {label: i for i, label in enumerate(labels)}
    print(f"[train] ar: {len(train)} train / {len(dev)} dev units, {len(labels)} labels", flush=True)

    random.seed(SEED)
    torch.manual_seed(SEED)
    torch.set_num_threads(4)  # the thread count can change rounding, so it is fixed
    train_split = precompute_split(train, index, arch)
    half = len(dev) // 2
    dev_splits = [precompute_split(part, index, arch) for part in (dev, dev[:half], dev[half:])]
    model = FastParser(arch, n_labels=len(labels), n_offsets=arch["n_offsets"]).float()
    opt = torch.optim.Adam(model.parameters(), lr=LEARNING_RATE, weight_decay=1e-5)
    schedule = torch.optim.lr_scheduler.CosineAnnealingLR(opt, T_max=EPOCHS, eta_min=5e-5)
    for epoch in range(1, EPOCHS + 1):
        off, rel = run_epoch(model, train_split, batches(train_split.pad_len), arch, BATCH, opt)
        schedule.step()
        note = "dev UAS %.2f LAS %.2f" % evaluate(model, dev_splits[0], arch, 64)[:2] if tune else ""
        print(f"[train] epoch {epoch:2d}: off={off:.4f} rel={rel:.4f} {note}", flush=True)
    scores = [evaluate(model, split, arch, 64) for split in dev_splits]
    for name, (uas, las, _) in zip(("all", "vowelled", "plain"), scores):
        print(f"[train] {name}: UAS {uas:.2f} LAS {las:.2f}")
    if tune:
        return 0

    CACHE.mkdir(parents=True, exist_ok=True)
    torch.save({"state_dict": model.state_dict(), "label_table": labels, "arch": arch}, CACHE / CHECKPOINT)
    archive = ROOT_DIR / ".cache" / "ar" / quranic.SPEC.filename
    summary = {
        "lang": "ar",
        "dataset": f"Extended Quranic Treebank ({quranic.COMMIT[:7]}), whole verses; "
        f"dev = chapters {', '.join(sorted(quranic.HELD_OUT, key=int))}, vowelled and plain",
        "license": quranic.SPEC.license,
        "seed": SEED,
        "best_dev_uas": round(scores[0][0], 2),
        "best_dev_las": round(scores[0][1], 2),
        "n_params": sum(p.numel() for p in model.parameters()),
        "data_sha256": {"quranic_treebank": sha256_file(archive)},
    }
    (CACHE / SUMMARY).write_text(json.dumps(summary, indent=2) + "\n")
    return 0 if scores[0][0] >= UAS_THRESHOLD["ar"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
