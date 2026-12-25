"""CoNLL-U reading and word-only preprocessing for dependency parsing.

Poppy's tokenizer (`crates/morph-core/src/tokenize.rs`) emits word tokens only —
punctuation is dropped at inference time. Training data must therefore match
that distribution: PUNCT tokens are removed and heads are remapped so that the
parser sees exactly the token sequence Poppy will feed it.

GSD r2.14 encoding (classic fused layout, verified against the cached splits):
  * A fused token occupies THREE lines: a header `A-B  form  _  _  ...` followed
    by the two component lines (word indices A and B).
  * The fused token's UPOS/FEATS/HEAD/DEP come from the PRIMARY component
    (word index A, the first index of the fused id).
  * HEAD references are WORD indices (a head may point inside a fused token).

Word-only remap (deterministic):
  * Drop every token whose UPOS is PUNCT (or spacepunct, legacy).
  * A surviving token whose head was a dropped token inherits the dropped
    token's head (standard head-redirection); its own relation is kept.
  * Token ids are renumbered to the 1-based sequential position in the
    surviving sequence (mirroring Poppy's 0-based tokenizer index + 1).
"""

from __future__ import annotations

import re
from dataclasses import dataclass, field

_LINE = re.compile(r"^(\S+)\t(\S+)\t(\S+)\t(\S+)\t(\S+)\t(\S+)\t(\S+)\t(\S+)\t([^\t]*)\t([^\t]*)$")


@dataclass
class ConlluToken:
    """One dependency token (sequential 1-based position within the sentence)."""

    id: int
    word_ids: tuple[int, ...]  # (id,) normal; (A, B) fused
    form: str
    lemma: str
    upos: str
    feats: str
    head: int  # WORD index of the head (0 = root)
    dep: str


@dataclass
class ConlluSentence:
    tokens: list[ConlluToken] = field(default_factory=list)
    metadata: dict[str, str] = field(default_factory=dict)


def _fields(line: str, path: str) -> tuple[str, ...]:
    m = _LINE.match(line)
    if m is None:
        raise ValueError(f"Unparseable CoNLL-U line in {path}: {line[:80]!r}")
    return m.groups()


def read_conllu(path: str) -> list[ConlluSentence]:
    """Parse a CoNLL-U file (GSD fused layout) into token sequences."""
    sentences: list[ConlluSentence] = []
    cur: ConlluSentence | None = None
    with open(path, "r", encoding="utf-8") as fh:
        lines = [ln.rstrip("\n") for ln in fh]
    i = 0
    while i < len(lines):
        line = lines[i]
        i += 1
        if not line:
            if cur is not None and cur.tokens:
                sentences.append(cur)
            cur = None
            continue
        if line.startswith("#"):
            if cur is None:
                cur = ConlluSentence()
            if " " in line:
                k, v = line[1:].split(" ", 1)
                cur.metadata[k] = v
            continue
        if cur is None:
            cur = ConlluSentence()
        f = _fields(line, path)
        if "-" in f[0]:
            # Fused header: A-B form _ _ ...; next two lines are components.
            a_str, b_str = f[0].split("-", 1)
            form = f[1]
            if form == "_":
                raise ValueError(f"Malformed fused token header in {path}: {line[:80]!r}")
            comps: dict[str, tuple[str, ...]] = {}
            for _ in range(2):
                if i >= len(lines) or not lines[i]:
                    raise ValueError(f"Truncated fused token in {path}: {line[:80]!r}")
                cf = _fields(lines[i], path)
                if "-" in cf[0]:
                    raise ValueError(f"Unexpected fused id in component line: {lines[i][:80]!r}")
                comps[cf[0]] = cf
                i += 1
            if a_str not in comps or b_str not in comps:
                raise ValueError(
                    f"Fused components {a_str},{b_str} not found for {line[:60]!r} (got {sorted(comps)})"
                )
            p = comps[a_str]  # primary component carries the token annotation
            cur.tokens.append(
                ConlluToken(
                    id=len(cur.tokens) + 1,
                    word_ids=(int(a_str), int(b_str)),
                    form=form,
                    lemma=p[2],
                    upos=p[3],
                    feats=p[5],
                    head=0 if p[6] == "0" else int(p[6]),
                    dep=p[7],
                )
            )
        else:
            cur.tokens.append(
                ConlluToken(
                    id=len(cur.tokens) + 1,
                    word_ids=(int(f[0]),),
                    form=f[1],
                    lemma=f[2],
                    upos=f[3],
                    feats=f[5],
                    head=0 if f[6] == "0" else int(f[6]),
                    dep=f[7],
                )
            )
    if cur is not None and cur.tokens:
        sentences.append(cur)
    return sentences


def word_only(sentence: ConlluSentence) -> ConlluSentence:
    """Drop PUNCT tokens and redirect heads (see module docstring)."""
    n = len(sentence.tokens)
    word_to_pos: dict[int, int] = {}
    for tok in sentence.tokens:
        for w in tok.word_ids:
            word_to_pos[w] = tok.id
    is_punct = [t.upos in ("PUNCT", "spacepunct") for t in sentence.tokens]
    # Head as token position (0 = root).
    head_pos = [0 if t.head == 0 else word_to_pos[t.head] for t in sentence.tokens]

    def surviving_ancestor(t: int) -> int:
        h = head_pos[t]
        if h == 0:
            return 0
        while is_punct[h - 1]:
            h = head_pos[h - 1]
            if h == 0:
                return 0
        return h

    old_to_new: dict[int, int] = {}
    new_id = 0
    for t in range(n):
        if is_punct[t]:
            continue
        new_id += 1
        old_to_new[t + 1] = new_id

    new_sentence = ConlluSentence(metadata=dict(sentence.metadata))
    for t in range(n):
        if is_punct[t]:
            continue
        tok = sentence.tokens[t]
        hp = head_pos[t]
        target = 0 if hp == 0 else (surviving_ancestor(t) if is_punct[hp - 1] else hp)
        new_sentence.tokens.append(
            ConlluToken(
                id=old_to_new[t + 1],
                word_ids=tok.word_ids,
                form=tok.form,
                lemma=tok.lemma,
                upos=tok.upos,
                feats=tok.feats,
                head=0 if target == 0 else old_to_new[target],
                dep=tok.dep,
            )
        )
    return new_sentence


def with_gsd_possessives(sentence: ConlluSentence) -> ConlluSentence:
    """Label HDT's possessive determiners ("sein", "ihr") `det:poss`, as GSD does.

    HDT writes plain `det` for all of them. Trained on both conventions, the parser
    could not learn either. Call it before the treebank's features are replaced.
    """
    for tok in sentence.tokens:
        if tok.dep == "det" and "Poss=Yes" in tok.feats.split("|"):
            tok.dep = "det:poss"
    return sentence
