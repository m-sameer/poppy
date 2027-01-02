"""Score sentence links for English or Persian through the call the apps make.

Reports the share of right links on the test split, and what the `?` on uncertain links is
worth: how many links carry it, how many of those are wrong, and how many of all wrong links
they catch (`SPEC.md §10.6`).

    cargo build --release -p morph-cli && python -m data_pipeline.syntax.score_links en
"""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

from data_pipeline.syntax import treebank
from data_pipeline.syntax.download import treebank_files
from data_pipeline.syntax.engine_features import CLI

PACKS = Path(__file__).resolve().parents[2] / "packs"


def main() -> int:
    if len(sys.argv) != 2 or sys.argv[1] != "fa":
        print("usage: score_links.py fa", file=sys.stderr)
        return 2
    lang = sys.argv[1]
    sentences = treebank.load(treebank_files(lang)["test"])
    if lang == "fa":
        sentences = [treebank.with_object_marker(s) for s in sentences]

    with tempfile.TemporaryDirectory() as packs:
        # One pack opens faster than five, and each sentence is its own process.
        (Path(packs) / f"{lang}.pack").symlink_to(PACKS / f"{lang}.pack")

        def links(text: str) -> list[dict | None]:
            text = f" {text}"  # so that a sentence starting with dashes is not read as an option
            command = [
                str(CLI),
                "sentence",
                "--packs",
                packs,
                "--lang",
                lang,
                "--max",
                "1",
                "--json",
                text,
            ]
            run = subprocess.run(command, capture_output=True, text=True, check=True)
            answer = json.loads(run.stdout)
            # Links are counted from the start of each sentence, so a text Poppy splits is not scored.
            return (
                [t.get("syntax") for t in answer["tokens"]] if len(answer["sentences"]) == 1 else []
            )

        with ThreadPoolExecutor(8) as pool:
            answers = list(pool.map(links, [s.metadata["text"] for s in sentences]))

    total = right = labelled = marked = marked_wrong = skipped = 0
    for sentence, answer in zip(sentences, answers):
        gold = [(t.head - 1 if t.head else i, t.dep) for i, t in enumerate(sentence.tokens)]
        if len(answer) != len(gold) or None in answer:
            skipped += 1
            continue
        for (head, relation), link in zip(gold, answer):
            ok = link["head"] == head
            total += 1
            right += ok
            labelled += ok and link["relation"] == relation
            marked += link["uncertain"]
            marked_wrong += link["uncertain"] and not ok
    wrong = total - right
    print(
        f"[score_links] {lang}: {len(sentences) - skipped} sentences ({skipped} skipped), {total} words; "
        f"right word {100 * right / total:.2f} %, with right label {100 * labelled / total:.2f} %; "
        f"marked {100 * marked / total:.1f} %, of these wrong {100 * marked_wrong / marked:.1f} %, "
        f"of all wrong links {100 * marked_wrong / wrong:.0f} % marked"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
