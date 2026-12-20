# Poppy Compiled Language Packs (`packs/`)

Each compiled language pack lives in `packs/<lang>.pack/` and is loaded dynamically at runtime by `morph-core` (never embedded in binaries via `include_bytes!`).

## Pack Structure

| File | Description |
| :--- | :--- |
| `manifest.json` | Pack version, language, schema version, total size, SHA-256 checksums, and dataset licenses |
| `LICENSE-<lang>.txt` | Human-readable license attribution for all datasets compiled into the pack |
| `lexicon.db` | Read-only SQLite database conforming to `SPEC.md §5.2` |
| `surface.fst` | BurntSushi `fst::Map` mapping normalized surface forms to `u64` row IDs |
| `stems.fst` | BurntSushi `fst::Map` mapping normalized stems to `u64` packed stem IDs |
| `charsplit.fst` | *(German `de` only)* BurntSushi `fst::Map` mapping CharSplit n-grams to fixed-point `u64` probabilities |
| `morph.rfst` | *(Optional per language)* Weighted transducer compiled from Apertium AT&T FST |

## Building and Verifying

```bash
python -m data_pipeline.build_pack --lang de
python -m data_pipeline.common.verify_pack packs/de.pack
```

Every pack must remain strictly under **40 MB** on disk and pass `verify_pack.py` (SHA-256 manifest, SQLite integrity & foreign keys, and required license metadata).
