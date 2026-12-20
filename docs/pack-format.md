# Poppy Offline Pack Format

Each Poppy language pack is a self-contained directory named `<lang>.pack/` (distributed as an uncompressed `.poppypack.zip` archive so internal files can be `mmap`'d directly after extraction).

## Pack Layout

| File | Required | Purpose | Loading Strategy |
| :--- | :---: | :--- | :--- |
| `manifest.json` | Yes | Pack version, language, schema version (`1.0.0`), dataset provenance, SHA-256 checksums for every file | Read once on open |
| `LICENSE-<lang>.txt` | Yes | Human-readable attribution & license summary for all upstream datasets | Shipped alongside pack |
| `lexicon.db` | Yes | Read-only SQLite database (`pack_meta`, `lemmas`, `morph_forms`, `mwe_patterns`, plus Arabic 3-part tables for `ar`) | `rusqlite` (`OPEN_READ_ONLY`, `immutable=1`, `PRAGMA mmap_size = 67108864`) |
| `surface.fst` | Yes | BurntSushi `fst::Map` mapping normalized surface forms to `u64` row IDs | `memmap2::Mmap` (zero-copy, `< 5 µs` lookup) |
| `stems.fst` | Yes | BurntSushi `fst::Map` mapping stems (and language-specific namespaced stems like `VP:`/`VR:` for Persian or `V:`/`NM:` for Urdu) to packed `(lemma_id << 8) \| pos_code` | `memmap2::Mmap` (zero-copy) |
| `charsplit.fst` | `de` only | BurntSushi `fst::Map` of CharSplit character n-gram boundary probabilities | `memmap2::Mmap` (zero-copy) |

## Verification Gate (`verify_pack.py`)

Every compiled pack must pass `python3 -m data_pipeline.common.verify_pack packs/<lang>.pack`, which enforces:
1. Total directory size strictly **`< 40 MB`**.
2. Valid `manifest.json` schema version (`1.0.0`) and matching SHA-256 checksums for every file on disk.
3. Valid BurntSushi FST v3 headers on all `*.fst` files.
4. SQLite `PRAGMA integrity_check` and `PRAGMA foreign_key_check`.
5. Populated `pack_meta.datasets_json` and `pack_meta.licenses_summary` with zero references to prohibited proprietary/non-commercial datasets.

See [SPEC.md §5](../SPEC.md#5-offline-pack-format-sqlite-schema--binary-fst-strategy) for the complete SQLite DDL.
