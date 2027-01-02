# S1 Implementation Plan — Syntactic Analysis (de foundation)

Companion to `docs/superpowers/specs/2026-12-21-syntactic-analysis-design.md`.
Scope: end-to-end dependency parsing for **German** only (data → pack → Rust → CLI → gates).
en + ar + macOS UI are S2; rollout + parity is S3.

## Tasks

### T1 — UD data (Python ETL)

- `data_pipeline/syntax/__init__.py`, `data_pipeline/syntax/download.py`
  - Fetch UD **v2.14 German-GSD** (CoNLL-U train/dev/test) from the official
    `UniversalDependencies/UD_German-GSD` GitHub release into
    `data_pipeline/.cache/ud/de-gsd/` (reuse the existing cache convention).
  - `DatasetSpec`-style record: pinned release URL + tag, license **CC BY-SA 4.0**,
    attribution "Universal Dependencies German-GSD (UD v2.14)".
  - Verify: file counts (train/dev/test present), sentence count sanity, UTF-8.
- Exit: `python3 -m data_pipeline.syntax.download de` → cache populated + printed summary.

### T2 — Training (Python ETL, PyTorch CPU)

- `data_pipeline/syntax/train.py`
  - Features (shared layout, must match Rust inference exactly):
    char 3–5-gram buckets (lowercased, shared 100k-vocab hash) + UPOS 18 one-hot
    (incl. `spacepunct`) + 6 universal coarse feature bits (Num, Case, Gender,
    Tense, Person, Politeness — present/valence-encoded; absent = 0).
  - Model: unidirectional LSTM encoder (hidden 96) + MLP arc classifier over the
    ±15 candidate window; targets: head-offset (31+1 classes incl. `none`) and
    relation (UD label set + `root`).
  - Train on GSD train, early-stop on dev UAS; fixed seed (20261221) for reproducibility.
  - Gate: dev UAS ≥ 92 or the run fails (exit 1).
  - Artifact: `data_pipeline/.cache/ud/de-gsd/model_fp32.pt` + `train_summary.json`
    (final dev UAS, epochs, seed, data sha256).
- Exit: training run reports dev UAS ≥ 92.

### T3 — Export to pack format

- `data_pipeline/syntax/export.py`
  - Quantize fp32 → int8 (per-tensor scales in header).
  - `syntax.bin` layout v1 (documented in `docs/pack-format.md`):
    header (magic `POPSYN1`, version, lang, dims, label table, scales) + weights.
  - Compute reference vector: run the model on a fixed reference sentence
    (chosen: `Das Arbeitsvertragsrecht regelt die Beziehungen.`) and store
    heads+labels in `pack_meta.syntax.reference`.
  - Gates: int8 dev UAS drop ≤ 0.5 pt; file ≤ 1 MB; UAS ≥ 92. Emit
    `pack_meta.syntax` dict (format, language, uas_dev, uas_dev_fp32,
    quantization, dataset, train_split sha256, labels, tokens_cap, reference).
- Exit: `syntax.bin` ≤ 1 MB + `pack_meta.syntax` JSON.

### T4 — Pack integration

- `data_pipeline/langs/de.py`: after lexicon build, if a trained model exists,
  write `syntax.bin` into `packs/de.pack/`, add UD dataset to `datasets_json` /
  `licenses_summary` (CC BY-SA 4.0), add `syntax` key to `pack_meta`, include
  `syntax.bin` in the SHA-256 manifest.
- `data_pipeline/common/verify_pack.py`: when `syntax.bin` present — header magic /
  version, valid UD label table, `uas_dev` ≥ 92 (per-language table in
  `data_pipeline/syntax/gates.py`), file ≤ 1 MB, reference vector present.
  Absent `syntax.bin` = valid pack (no syntax), never an error.
- Rebuild `de.pack`; run `python3 -m data_pipeline.common.verify_pack packs/de.pack`;
  run `python3 scripts/generate-readme.py` (per data_pipeline AGENTS.md);
  report de.pack total size vs the 40 MB gate. If over → size-management trim
  (literary examples first), documented in SPEC.md.
- Exit: rebuilt de.pack verifies, ≤ 40 MB.

### T5 — Rust inference

- `crates/morph-core/src/syntax/` (new module):
  - `format.rs`: parse `syntax.bin` header/weights (typed errors →
    `MorphError::InvalidPack` at pack load, per "Zero Silent Failures").
  - `model.rs`: int8 LSTM + MLP inference (ndarray), per-sentence, ≤ 128 tokens.
    Feature builder consumes: surface + top parse's POS + UniMorph tags
    (fixed UniMorph→UPOS/coarse-bits mapping table, documented in code).
  - `LoadedPack.syntax: Option<SyntaxModel>` (optional like `charsplit_fst`).
- `schema.rs`: `TokenSyntax { head: u32, relation: String, pos: PartOfSpeech,
pos_score: f32 }`; `TokenAnalysis.syntax: Option<TokenSyntax>` (serde default).
- `lib.rs analyze_sentence`: attach syntax when the pack has the component and
  the sentence has 2+ tokens; inference failure → `None` for that sentence (typed,
  never a panic).
- `crates/morph-uniffi/src/lib.rs`: mirror `TokenSyntax` record + `TokenAnalysis`
  field; regenerate Swift/Kotlin bindings via `uniffi-bindgen`.
- Unit tests: header parse (bad magic → typed error), reference-vector test
  (Rust inference == exported reference for the fixed sentence), feature-builder
  table tests, absent-component no-op.
- Exit: `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace` green.

### T6 — CLI, golden, latency

- `morph-cli`: `analyze --sentence "<text>"` prints per-token `head→relation`
  (dev + golden support).
- Golden: **add** `syntax-de-*` cases (2–3 hand-verified GSD sentences; assert
  head + relation for 2–3 tokens each) — additions only, oracle otherwise untouched.
- Latency: extend `scripts/check_latency.py`/`check-latency.sh` with a 128-token
  German sentence case (syntax on); assert p99 < 20 ms.
- Exit: `./scripts/run-golden-tests.sh --langs de` green incl. new cases;
  `cargo bench -p morph-core` p99 < 20 ms; `pytest data_pipeline/tests` green
  (new `test_syntax_export.py`: header, gates, reference, size).

### T7 — Docs

- `SPEC.md`: new § Syntactic Analysis (component, format, `pack_meta.syntax`,
  gates, absence semantics) + §3 schema additions.
- `docs/pack-format.md`: `syntax.bin` layout.
- Commit per task with full verification output; push after each green task.

## Verification matrix (AGENTS.md §5, exact)

- `cargo fmt --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace`
- `./scripts/run-golden-tests.sh` (+ `--langs de` for iteration)
- `cargo bench -p morph-core`
- `pytest data_pipeline/tests`
- `python3 -m data_pipeline.common.verify_pack packs/de.pack`
- `python3 scripts/generate-readme.py`
