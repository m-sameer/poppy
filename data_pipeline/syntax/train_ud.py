"""Train the English or Persian sentence-link parser on one Universal Dependencies treebank.

Texts are cut into Poppy's own words (`treebank.py`) and the inputs come from the engine
(`engine_features.py`), so accuracy is what the app gets. The best epoch is chosen on the dev
split; the test split is scored once at the end and decides nothing.

    cargo build --release -p morph-cli && python -m data_pipeline.build_pack --lang en
    python -m data_pipeline.syntax.download en
    python -m data_pipeline.syntax.train_ud en      # then: python -m data_pipeline.syntax.export en
"""

from __future__ import annotations

import json
import random
import sys
import time

import torch

from data_pipeline.common.download import sha256_file
from data_pipeline.syntax import treebank
from data_pipeline.syntax.conllu import ConlluSentence
from data_pipeline.syntax.download import treebank_files
from data_pipeline.syntax.engine_features import with_engine_features
from data_pipeline.syntax.gates import ARCHITECTURE
from data_pipeline.syntax.train import (
    AVERAGE_DECAY,
    CHECKPOINT,
    SEED,
    SUMMARY,
    FastParser,
    evaluate,
    precompute_split,
    run_epoch,
)
from data_pipeline.syntax.train_ar import batches

DATASETS = {
    "fa": "UD v2.14 Persian-PerDT (r2.14)",
}
EPOCHS = {"fa": 25}
BATCH = 32
LEARNING_RATE = 2e-3


def load_split(lang: str, split: str) -> list[ConlluSentence]:
    sentences = treebank.load(treebank_files(lang)[split])
    if lang == "fa":
        sentences = [treebank.with_object_marker(s) for s in sentences]
    return with_engine_features(sentences, lang)


def main() -> int:
    if len(sys.argv) != 2 or sys.argv[1] not in DATASETS:
        print("usage: train_ud.py fa", file=sys.stderr)
        return 2
    lang = sys.argv[1]
    arch = ARCHITECTURE[lang]
    files = treebank_files(lang)
    train, dev, test = (load_split(lang, split) for split in ("train", "dev", "test"))
    labels = ["root"] + sorted({t.dep for s in train for t in s.tokens} - {"root"})
    index = {label: i for i, label in enumerate(labels)}
    print(
        f"[train] {lang}: {len(train)} train / {len(dev)} dev sentences, {len(labels)} labels, {arch}",
        flush=True,
    )

    random.seed(SEED)
    torch.manual_seed(SEED)
    torch.set_num_threads(4)  # the thread count can change rounding, so it is fixed
    train_split, dev_split, test_split = (
        precompute_split(part, index, arch) for part in (train, dev, test)
    )
    model = FastParser(arch, n_labels=len(labels), n_offsets=arch["n_offsets"]).float()
    average = torch.optim.swa_utils.AveragedModel(
        model, multi_avg_fn=torch.optim.swa_utils.get_ema_multi_avg_fn(AVERAGE_DECAY)
    )
    opt = torch.optim.Adam(model.parameters(), lr=LEARNING_RATE, weight_decay=1e-5)
    schedule = torch.optim.lr_scheduler.CosineAnnealingLR(opt, T_max=EPOCHS[lang], eta_min=5e-5)
    best, best_state = 0.0, None
    began = time.time()
    for epoch in range(1, EPOCHS[lang] + 1):
        off, rel = run_epoch(
            model, train_split, batches(train_split.pad_len), arch, BATCH, opt, average=average
        )
        schedule.step()
        uas, las, _ = evaluate(average.module, dev_split, arch, 64)
        print(
            f"[train] epoch {epoch:2d}: off={off:.4f} rel={rel:.4f} dev UAS {uas:.2f} LAS {las:.2f} "
            f"{(time.time() - began) / 60:.1f}m",
            flush=True,
        )
        if uas > best:
            best = uas
            best_state = {k: v.detach().clone() for k, v in average.module.state_dict().items()}
    model.load_state_dict(best_state)
    dev_uas, dev_las, _ = evaluate(model, dev_split, arch, 64)
    test_uas, test_las, _ = evaluate(model, test_split, arch, 64)
    print(
        f"[train] dev UAS {dev_uas:.2f} LAS {dev_las:.2f}; test UAS {test_uas:.2f} LAS {test_las:.2f}"
    )

    cache = files["train"].parent
    torch.save({"state_dict": best_state, "label_table": labels, "arch": arch}, cache / CHECKPOINT)
    summary = {
        "lang": lang,
        "dataset": DATASETS[lang],
        "license": "CC BY-SA 4.0",
        "seed": SEED,
        "best_dev_uas": round(dev_uas, 2),
        "best_dev_las": round(dev_las, 2),
        "test_uas": round(test_uas, 2),
        "test_las": round(test_las, 2),
        "n_params": sum(p.numel() for p in model.parameters()),
        "data_sha256": {split: sha256_file(path) for split, path in files.items()},
    }
    (cache / SUMMARY).write_text(json.dumps(summary, indent=2) + "\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
