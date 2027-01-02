# Syntactic Analysis — Design (Pilot: Dependency Parsing)

**Date:** 2026-12-21
**Status:** Approved design (approach 1 of 3 considered); S1 implemented for `de`
**Pilot languages:** `de`, `en`, `ar`
**Companion docs:** `SPEC.md` (updated in S1/S2), `docs/pack-format.md` (extended in S1)

> **Implementation status (S1, `de`) — documented deviations from this design:**
>
> 1. **Architecture (§3.2):** the shipped model is a **single-layer BiLSTM hidden 64**
>    (not hidden 96) with **factorized bilinear arc scorers** (not an MLP arc
>    classifier). Reason: measured against the hard budgets — the 40 MB `de.pack` gate
>    caps the int8 model at ~450K params (h96 fits at 406K, a 2-layer model does not),
>    and h96's syntax-only 128-token latency (12.0 ms) violates the 10 ms CI bench
>    guard for a +0.15 pt dev-UAS gain over h64 (84.41 vs 84.26 on GSD-only dev).
> 2. **Training data (§4) & `de` gate (§6):** GSD-only training plateaued below
>    the 92 UAS floor (84.26, h64 + dropout), so the full **German-HDT r2.14
>    train split** (153,035 sentences, CC BY-SA 4.0) was added to the pool
>    (166,849 total): final measured dev UAS **85.93** (epoch 26/36, seed 20261221) — still below 92, which is unreachable within the §3/§5 size and
>    latency budgets. The `de` floor was therefore **re-scoped 92.0 → 85.0 with
>    maintainer approval (2026-12-22)**; see SPEC.md §10.6 / §11 item 7.
>    The frozen GSD dev split is unchanged and remains the sole gate metric.
> 3. **Committed artifacts:** the trained int8 `syntax.bin` + `syntax_meta.json` are
>    committed under `data_pipeline/syntax/models/de/` and staged by `build_pack`;
>    CI never trains or downloads UD.
>
> The numeric contract (Rust bit-identical to the numpy reference, parity fixture)
> and the hard gates (UAS/size/quantization/latency) are unchanged.
> See `SPEC.md` §10 (and §11.7 for the gate outcome).

## 1. Problem & Goal

Poppy analyzes words (morphology) and sentences (tokenization + per-token morphology),
but has no syntax: no chosen part-of-speech per word, no information about how words
connect (who governs whom). This adds **dependency parsing** to the sentence pipeline:
each token receives a head, a UD relation label, and the chosen POS. Part-of-speech
disambiguation is a byproduct (the parser must commit to one POS per token).

**End state (pilot):** selecting a sentence (or a word within one) shows, in the macOS
app, a role label under every ribbon word and a **Syntax** section in the popup for the
selected word (its governor and its dependents).

### Non-goals (pilot)

- Constituency / phrase-structure parsing and visual dependency-tree rendering (deferred;
  the data in the pack will support a tree view later).
- Semantic role labeling, clause diagrams, translation.
- Syntax for context-free single-word lookups (no sentence → no relations; the section
  simply does not appear).
- Sindhi (`sd`): no UD treebank exists; deferred to the S3 decision (exclude or
  cross-lingual Hindi/Urdu-informed model).

## 2. Chosen Approach

**Approach 1 — small learned parser, trained on Universal Dependencies, compiled into
the pack, inferred in pure Rust.**

Reconsidered and rejected:

- _Feature-based CRF parser:_ lower accuracy ceiling, per-language feature engineering
  treadmill.
- _ONNX via Rust bindings (`ort`):_ pulls the onnxruntime C library into `morph-core`,
  violating the layering rule ("pure Rust crates + bundled SQLite + mmap FSTs").
- _HFST syntax FSTs:_ no mature per-language UD FSTs; hand-building 12 grammar FSTs is
  the heavy linguistic handcraft this project avoids.

Why approach 1 fits the project:

- Analysis comes from **compiled linguistic data** (a model trained on UD treebanks),
  processed by a genuine algorithm — not hardcoded rules (AGENTS.md §1).
- The weights file is the same species as the FSTs: shipped in the pack, mmap'd,
  offline, zero network (AGENTS.md §2, §4).
- Our engine's rich morphological output is used as **input features**, letting a small
  model reach high accuracy.

## 3. Architecture

```
UD treebanks (CC-BY-SA 4.0)
   └─ data_pipeline/syntax/train.py        (PyTorch, one-off per language)
        └─ data_pipeline/syntax/export.py  → syntax.bin (plain binary, int8)
             └─ build_pack.py --with-syntax → packs/<lang>.pack
                  (lexicon.db + *.fst + syntax.bin + pack_meta["syntax"])
morph-core (pure Rust):
   └─ src/syntax/  (loader, features, BiLSTM+MLP inference via ndarray)
        └─ analyze_sentence → TokenAnalysis.syntax: Option<TokenSyntax>  (UniFFI)
             └─ shells: macOS UI (S2), Android/iOS parity (S3)
```

### 3.1 Pack format extension

- New file `syntax.bin` inside the pack (absent for packs without syntax).
- Fixed binary layout: header (magic, format version, language, label table,
  embedding/layer dims, quantization params) + int8 weights, in layer order.
  Mmap'd at load; no zero-copy surprises (single `mmap`, read-only).
- `pack_meta` gains a `syntax` key:
  `{"format": 1, "language": "de", "uas_dev": 85.6, "quantization": "int8",
"dataset": "UD v2.14 German-GSD", "train_split": "<sha256 of split manifest>",
"labels": ["root", "nsubj", ...], "tokens_cap": 128}`.
- `verify_pack.py` (S1): when `syntax.bin` present — header parses, label table is a
  valid UD subset, `uas_dev` ≥ language threshold, file ≤ 1 MB, and a fixed
  reference sentence produces the recorded reference head/label vector
  (guards Rust inference against silent bit-rot; the reference is produced by the
  PyTorch export and stored in `pack_meta.syntax.reference`).
- `datasets_json` / `licenses_summary` gain the UD treebank entries (CC-BY-SA 4.0),
  keeping data-code separation (AGENTS.md §3).

### 3.2 Rust inference (`crates/morph-core/src/syntax/`)

- `mod syntax` — new module; `pack.rs` loads it lazily per pack (optional).
- Inference path in `analyze_sentence`: after per-token morphology, if the pack has a
  syntax component, run the parser over the (≤ 128) tokens and attach results.
- **Input features per token:** char n-gram bucket (3–5, lowercased where applicable)
  - one-hot/feature bits from _our_ morphology (POS, top UniMorph tags, lemma-hit flag).
    OOV words degrade gracefully: morphology bits are absent, char n-grams carry the load.
- **Model:** LSTM encoder (hidden 96) over the token sequence + MLP arc classifier
  over the ±15-token candidate window — the AllenNLP fast-parser recipe; outputs
  head-offset class and relation class per token. Chosen POS = the POS of the parse
  consistent with the head assignment (ties broken by morphological score).
- **Error handling:** syntax load/decode failures surface as a typed `MorphError`
  variant for _pack loading_ (a corrupt component fails the pack load, not a lookup);
  a per-sentence inference failure returns `None` syntax for that sentence (explicit
  lookup-level degradation) — never a panic, never silent `catch`-style swallowing
  (AGENTS.md §6.3).
- **Latency budget:** ≤ 5 ms for a 128-token sentence (ndarray, no allocations beyond
  the token matrices); total `analyze_sentence` p99 stays < 20 ms (AGENTS.md §4.2).
  Verified by extending `scripts/check_latency.sh` / `check_latency.py` with a
  128-token sentence case (syntax on) in S1.

### 3.3 Schema & UniFFI

- New type: `TokenSyntax { head: u32, relation: String, pos: PartOfSpeech,
pos_score: f32 }` (`head` = token index, 0-based; `relation` = UD label).
- `TokenAnalysis` gains `syntax: Option<TokenSyntax>` (serde default `None`; old
  packs/clients unaffected).
- UniFFI `analyze_sentence` signature unchanged (field added to the response type);
  all shells rebuild. `analyze` / `analyze_with_context` (single-word) return no
  syntax by definition.
- `morph-cli` gains `--sentence` syntax output for dev/golden use (S1).

## 4. Data & Training

- **Treebanks (UD v2.x, CC-BY-SA 4.0 — allowed as copyleft):**
  - `de`: German-GSD
  - `en`: English-EWT
  - `ar`: Arabic-UAD
- Frozen train/dev split, recorded (sha256 of the split manifest) in `pack_meta` so
  every rebuild is reproducible and the UAS gate is meaningful.
- `train.py`: standard UD preprocessing (consecutive sentence IDs, UPOS), features as
  in §3.2, early stopping on dev UAS.
- **Accuracy gate (CI, via `verify_pack.py` thresholds):** `de` ≥ 85 (approved
  at 92, re-scoped during S1 — see the implementation-status note at the top),
  `en` ≥ 94, `ar` ≥ 85 UAS on the frozen dev set. `export.py` refuses to emit
  `syntax.bin` below threshold; the recorded value lands in
  `pack_meta.syntax.uas_dev`.
- **Quantization:** export at fp32 → int8 (per-tensor, with scales in the header);
  dev UAS measured pre- and post-quantization; export refuses if int8 UAS drops > 0.5
  points. Target file size ≤ 1 MB per language.

## 5. UI (macOS in S2; Android/iOS parity in S3)

- **Ribbon role labels:** under each token chip, a 9 pt role label:
  - ~30 common UD relations → short English role names (`subject`, `object`,
    `verb`, `adjective`, `adverb`, `prepositional object`, `conjunction`,
    `determiner`, `case marker`, `copula`, …) — the mapping table lives in the shell
    (UI copy, not morphology).
  - Relations outside the table fall back to the raw UD label (e.g. `conj`);
    in Debug Mode the raw label is always shown alongside the role name.
  - `root` tokens show no label.
- **Popup Syntax section** (rendered only when the token has syntax, i.e. only for
  contextual lookups with a syntax-enabled pack):
  - `governed by → regelt (verb) — subject`
  - `governs → die Beziehungen (noun) — object`
  - Dependents listed as wrapping chips (FlowLayout), BiDi-isolated per §8.3 rules.
- Arrives with the ribbon (async, after the popup shows the word result); the panel
  refits via the existing `onResize` path.

## 6. Verification & Gates (AGENTS.md §5, exact)

Per phase, the applicable project verification suite is run and its exact output
reported (also recorded in the per-directory `AGENTS.md` files):

- **Rust check & test:** `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
- **Golden oracle:** `./scripts/run-golden-tests.sh` (new `syntax-*` cases are
  _additions only_ — 2–3 hand-verified sentences per pilot language asserting
  expected head/relation; the existing oracle is untouched)
- **Core benchmarks:** `cargo bench -p morph-core` (p99 < 20 ms; new 128-token syntax case)
- **Python ETL tests:** `pytest data_pipeline/tests` (new `test_syntax_export.py`:
  header, thresholds, reference vector, size)
- **Pack verification:** `python3 -m data_pipeline.common.verify_pack packs/<lang>.pack`
- **Sync README pack tables:** `python3 scripts/generate-readme.py` (new syntax column)
- **macOS smoke build:** `./scripts/build-macos.sh && swift run --package-path apps/macos --build-system native PoppySmokeRunner`
  plus `swift test` (new: syntax section rendering, role-label mapping, absent-component no-op)
- **Android (S3 only):** `./scripts/build-android.sh && (cd apps/android && ./gradlew assembleDebug testDebugUnitTest)`

The `poppy-pack-gate` skill (under-40 MB, SHA-256 manifest, license isolation, README
sync) MUST be applied whenever `data_pipeline/` or `packs/` is touched in S1/S2/S3.

**Size gate (40 MB, non-negotiable):** the pilot includes an explicit _de size
management_ work item — if `de.pack` breaches 40 MB with `syntax.bin`, trim
low-value lexicon rows (literary examples first), re-verify, and document the trim in
SPEC.md §9. The gate itself is never touched.

## 7. Phases & Exit Criteria

| Phase                       | Contents                                                                                                                                                                                                            | Exit criteria                                                                                      |
| --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | -------------------------------------------------------------------------------------------------- |
| **S1 — de foundation**      | ETL train/export for `de`; `syntax.bin` format + `pack_format.md`; Rust `syntax` module + inference; schema/UniFFI `TokenSyntax`; CLI `--sentence` syntax output; UAS + latency + size gates wired; de golden cases | `de` syntax works end-to-end via CLI; all gates green; pack ≤ 40 MB with trim documented if needed |
| **S2 — en + ar + macOS UI** | Train/export `en`, `ar` (verify per-language tuning); ribbon role labels; popup Syntax section; Swift tests                                                                                                         | App shows syntax for de/en/ar sentences; gates green; app reinstalled                              |
| **S3 — rollout + parity**   | Remaining 9 languages (`fa, ur, he, hi, bn, pa, tr, az` + `sd` decision: exclude or cross-lingual); Android + iOS UI parity; golden expansion                                                                       | All decided packs ship syntax; parity verified on device/sim; gates green                          |

## 8. Risks & Mitigations

| Risk                                                | Mitigation                                                                                                         |
| --------------------------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `de.pack` at ~39.8 MB breaches 40 MB with the model | int8 ≤ 1 MB model; de size-management trim work item in S1; CI reports per-pack model size                         |
| int8 quantization accuracy drop                     | pre/post-quant dev UAS measured at export; hard 0.5 pt ceiling                                                     |
| Rust inference diverges from training reference     | reference head/label vector for a fixed sentence in `pack_meta`, asserted by `verify_pack.py` and a Rust unit test |
| Weak morphology for OOV words (parser input)        | char n-gram fallback features; UAS gate measures the combined system on real dev data                              |
| Arabic UAD is small (~4.5k train sentences)         | ar threshold set lower (85); may merge additional permissive Arabic UD data in S2 if below threshold               |
| Schema growth across shells                         | additive `Option` field; shells rebuild in lockstep (all in-repo)                                                  |

## 9. SPEC.md Changes (to be made during S1/S2)

- New §: **Syntactic Analysis** — component definition, `syntax.bin` format,
  `pack_meta.syntax` keys, accuracy/size/latency gates, absence semantics.
- §3 (schema): `TokenSyntax` type, `TokenAnalysis.syntax` field.
- §8.1/§8.3: ribbon role labels + Syntax section rendering rules (BiDi, Debug Mode).
- §9 (datasets): UD treebanks + CC-BY-SA 4.0 entries.
- `docs/pack-format.md`: `syntax.bin` layout section.
