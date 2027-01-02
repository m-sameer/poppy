"""Train the Arabic sentence-link parser on Extended Quranic Treebank + UD_Arabic-PUD.

Covers both Quranic Arabic (vowelled + plain) and Modern Standard Arabic prose (`UD_Arabic-PUD`,
CC BY-SA 3.0). Inputs come from the engine, vowelling included, so accuracy is what the app gets.
The dev set is every verse of the held-out Quranic chapters (vowelled & plain) plus 20% held-out
MSA sentences from UD_Arabic-PUD.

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
from data_pipeline.syntax import quranic, treebank
from data_pipeline.syntax.conllu import ConlluSentence
from data_pipeline.syntax.engine_features import with_engine_features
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
PUD_PATH = ROOT_DIR / ".cache" / "ar" / "ar_pud-ud-test.conllu"
TUNING = frozenset({"5", "20", "41", "70", "80"})
EPOCHS = 20
BATCH = 32
LEARNING_RATE = 3e-3

# Map UD_Arabic-PUD relations onto Poppy's traditional Arabic `irab:*` labels (`labels.rs`).
UD_TO_IRAB = {
    "root": "root",
    "nsubj": "irab:subj",
    "csubj": "irab:subj",
    "nsubj:pass": "irab:pass",
    "csubj:pass": "irab:pass",
    "obj": "irab:obj",
    "iobj": "irab:obj",
    "ccomp": "irab:obj",
    "xcomp": "irab:obj",
    "nmod": "irab:poss",
    "nmod:poss": "irab:poss",
    "flat": "irab:poss",
    "fixed": "irab:poss",
    "compound": "irab:poss",
    "amod": "irab:adj",
    "acl": "irab:adj",
    "acl:relcl": "irab:adj",
    "conj": "irab:conj",
    "cc": "irab:conj",
    "appos": "irab:app",
    "advcl": "irab:circ",
    "advmod": "irab:circ",
    "obl": "irab:link",
    "case": "irab:prp",
    "mark": "irab:sub",
    "nummod": "irab:spec",
    "vocative": "irab:voc",
}


def _map_pud_sentence(sent: ConlluSentence) -> ConlluSentence:
    for tok in sent.tokens:
        if tok.head == 0:
            tok.dep = "root"
        else:
            base = tok.dep.split(":")[0]
            tok.dep = UD_TO_IRAB.get(tok.dep, UD_TO_IRAB.get(base, "irab:other"))
    return sent


def load_pud_splits() -> tuple[list[ConlluSentence], list[ConlluSentence]]:
    """Deterministic 80/20 train/dev split of UD_Arabic-PUD (CC BY-SA 3.0) with engine features."""
    if not PUD_PATH.exists():
        return [], []
    all_sents = [_map_pud_sentence(s) for s in treebank.load(PUD_PATH)]
    train_raw = [s for i, s in enumerate(all_sents) if i % 5 != 0]
    dev_raw = [s for i, s in enumerate(all_sents) if i % 5 == 0]
    return with_engine_features(train_raw, "ar"), with_engine_features(dev_raw, "ar")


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
    pud_train, pud_dev = load_pud_splits()
    vowelled = with_engine_features([v for v in verses if v.metadata["chapter"] not in skip], "ar")
    parts = with_engine_features([s for s in sentences if s.metadata["chapter"] not in skip], "ar")
    typed = [v for v in quranic.load(typed=True)[0] if v.metadata["chapter"] not in skip]
    # Oversample MSA PUD 3x so modern prose gets strong coverage without diluting Quranic accuracy.
    train = vowelled + plain(typed) + parts + pud_train * 3
    labels = ["root"] + sorted({t.dep for s in train for t in s.tokens} - {"root"})
    index = {label: i for i, label in enumerate(labels)}
    print(
        f"[train] ar: {len(train)} train ({len(pud_train)}x3 MSA PUD) / "
        f"{len(dev)} Quranic dev + {len(pud_dev)} MSA dev, {len(labels)} labels",
        flush=True,
    )

    random.seed(SEED)
    torch.manual_seed(SEED)
    torch.set_num_threads(4)  # the thread count can change rounding, so it is fixed
    train_split = precompute_split(train, index, arch)
    half = len(dev) // 2
    dev_splits = [precompute_split(part, index, arch) for part in (dev, dev[:half], dev[half:])]
    pud_dev_split = precompute_split(pud_dev, index, arch) if pud_dev else None
    model = FastParser(arch, n_labels=len(labels), n_offsets=arch["n_offsets"]).float()
    opt = torch.optim.Adam(model.parameters(), lr=LEARNING_RATE, weight_decay=1e-5)
    schedule = torch.optim.lr_scheduler.CosineAnnealingLR(opt, T_max=EPOCHS, eta_min=5e-5)
    for epoch in range(1, EPOCHS + 1):
        off, rel = run_epoch(model, train_split, batches(train_split.pad_len), arch, BATCH, opt)
        schedule.step()
        note = ""
        if tune:
            uas, las, _ = evaluate(model, dev_splits[0], arch, 64)
            note = f"dev UAS {uas:.2f} LAS {las:.2f}"
        print(f"[train] epoch {epoch:2d}: off={off:.4f} rel={rel:.4f} {note}", flush=True)
    scores = [evaluate(model, split, arch, 64) for split in dev_splits]
    for name, (uas, las, _) in zip(("all", "vowelled", "plain"), scores):
        print(f"[train] quranic {name}: UAS {uas:.2f} LAS {las:.2f}")
    if pud_dev_split is not None:
        m_uas, m_las, _ = evaluate(model, pud_dev_split, arch, 64)
        print(f"[train] msa pud dev: UAS {m_uas:.2f} LAS {m_las:.2f}")
    if tune:
        return 0

    CACHE.mkdir(parents=True, exist_ok=True)
    torch.save(
        {"state_dict": model.state_dict(), "label_table": labels, "arch": arch}, CACHE / CHECKPOINT
    )
    archive = ROOT_DIR / ".cache" / "ar" / quranic.SPEC.filename
    sha_map = {"quranic_treebank": sha256_file(archive)}
    if PUD_PATH.exists():
        sha_map["ud_arabic_pud"] = sha256_file(PUD_PATH)
    summary = {
        "lang": "ar",
        "dataset": f"Extended Quranic Treebank ({quranic.COMMIT[:7]}) + UD_Arabic-PUD (CC BY-SA 3.0); "
        f"dev = chapters {', '.join(sorted(quranic.HELD_OUT, key=int))}, vowelled and plain",
        "license": f"{quranic.SPEC.license}; CC BY-SA 3.0 (UD_Arabic-PUD)",
        "seed": SEED,
        "best_dev_uas": round(scores[0][0], 2),
        "best_dev_las": round(scores[0][1], 2),
        "n_params": sum(p.numel() for p in model.parameters()),
        "data_sha256": sha_map,
    }
    (CACHE / SUMMARY).write_text(json.dumps(summary, indent=2) + "\n")
    return 0 if scores[0][0] >= UAS_THRESHOLD["ar"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
