"""Score the vowels Poppy shows, through the same call the apps make.

    cargo build --release -p morph-cli
    data_pipeline/.venv/bin/python -m data_pipeline.vocalize.score test|wikinews [--record]

Counts words whose vowels differ from the edited text, case ending included. Spelling choices
that do not change the pronunciation are ignored (`corpus.heard`). Words Poppy leaves
unvowelled count as wrong. `--record` writes the result into `vocalize_meta.json`. The `test`
texts are classical, `wikinews` is modern news.
"""

from __future__ import annotations

import json
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from data_pipeline.vocalize.corpus import MARKS, SUKUN, Token, bare, heard, read
from data_pipeline.vocalize.datasets import text as split_text
from data_pipeline.vocalize.export import MODEL_DIR, UNCERTAIN_BELOW

REPO = Path(__file__).resolve().parents[2]
CLI = REPO / "target" / "release" / "morph-cli"
ENDING = "\u064b\u064c\u064d\u064e\u064f\u0650\u0651"
MAX_WORDS = 96


def vowelled(line: list[Token]) -> list[dict | None]:
    text = "".join(t.gap + bare(t.marked) for t in line)
    run = subprocess.run(
        [
            str(CLI),
            "sentence",
            "--packs",
            str(REPO / "packs"),
            "--lang",
            "ar",
            "--max",
            "1",
            "--json",
            text,
        ],
        capture_output=True,
        text=True,
        check=True,
    )
    tokens = json.loads(run.stdout)["tokens"]
    out, at = [], 0
    for token in line:
        word = bare(token.marked)
        hit = next(
            (k for k in range(at, min(at + 4, len(tokens))) if tokens[k]["surface"] == word), None
        )
        at = at if hit is None else hit + 1
        out.append(None if hit is None else tokens[hit].get("vocalization"))
    return out


def agrees(got: str, gold: str, following: str) -> bool:
    """Same pronunciation. This corpus writes `قَالَتْ الـ` where recitation joins the words as
    `قَالَتِ الـ`; Poppy writes the joined form, which counts as the same reading."""
    if heard(got) == heard(gold):
        return True
    unjoined = gold.endswith(SUKUN) and following[:1] in ("ا", "ٱ")
    return unjoined and heard(got)[:-1] == heard(gold)


def score(split: str, limit: int | None = None) -> dict[str, float]:
    lines = [
        line[i : i + MAX_WORDS]
        for line in read(split_text(split))[:limit]
        for i in range(0, len(line), MAX_WORDS)
    ]
    words = wrong = wrong_stem = missing = flagged = flagged_wrong = 0
    confidences: list[tuple[float, bool]] = []
    with ThreadPoolExecutor(8) as pool:
        for line, answers in zip(lines, pool.map(vowelled, lines)):
            nexts = [bare(t.marked) for t in line[1:]] + [""]
            for token, answer, following in zip(line, answers, nexts):
                if not token.is_marked:
                    continue
                words += 1
                gold = heard(token.marked)
                if answer is None:
                    missing += 1
                    wrong += 1
                    wrong_stem += 1
                    continue
                assert MARKS.sub("", answer["text"]) == bare(token.marked), (
                    "vowelling changed the spelling"
                )
                got = heard(answer["text"])
                ok = agrees(answer["text"], token.marked, following)
                confidences.append((answer["confidence"], ok))
                wrong += not ok
                wrong_stem += got.rstrip(ENDING) != gold.rstrip(ENDING)
                flagged += answer["uncertain"]
                flagged_wrong += answer["uncertain"] and not ok
    for limit_at in (0.3, 0.4, 0.5, 0.6, 0.7, 0.8):
        low = [ok for c, ok in confidences if c < limit_at]
        bad = low.count(False)
        print(
            f"below {limit_at}: {len(low) / words:.1%} of words, {bad / max(1, len(low)):.0%} wrong, {bad / wrong:.0%} of errors"
        )
    return {
        "words": words,
        "wer": round(100 * wrong / words, 2),
        "wer_no_ending": round(100 * wrong_stem / words, 2),
        "unvowelled": round(100 * missing / words, 2),
        "uncertain_below": UNCERTAIN_BELOW,
        "flagged": round(100 * flagged / words, 2),
        "flagged_wrong": round(100 * flagged_wrong / max(1, flagged), 1),
        "errors_flagged": round(100 * flagged_wrong / max(1, wrong), 1),
    }


def main() -> None:
    split = sys.argv[1] if len(sys.argv) > 1 else "test"
    result = score(split)
    print(json.dumps(result, indent=2))
    if "--record" in sys.argv:
        path = MODEL_DIR / "vocalize_meta.json"
        meta = json.loads(path.read_text())
        meta["pack_meta"][f"{split}_engine"] = result
        path.write_text(json.dumps(meta, indent=2) + "\n")


if __name__ == "__main__":
    main()
