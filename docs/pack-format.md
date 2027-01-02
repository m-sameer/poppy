# Poppy Offline Pack Format

Each Poppy language pack is a self-contained directory named `<lang>.pack/` (distributed as an uncompressed `.poppypack.zip` archive so internal files can be `mmap`'d directly after extraction).

## Pack Layout

| File                 |        Required        | Purpose                                                                                                                                                                  | Loading Strategy                                                            |
| :------------------- | :--------------------: | :----------------------------------------------------------------------------------------------------------------------------------------------------------------------- | :-------------------------------------------------------------------------- |
| `manifest.json`      |          Yes           | Pack version, language, schema version (`1.2.0`), dataset provenance, SHA-256 checksums for every file, row counts                                                       | Read once on open                                                           |
| `LICENSE-<lang>.txt` |          Yes           | Human-readable attribution & license summary for all upstream datasets                                                                                                   | Shipped alongside pack                                                      |
| `lexicon.db`         |          Yes           | Read-only SQLite database (`pack_meta`, `lemmas`, `morph_forms`, `mwe_patterns`, plus Arabic 3-part tables for `ar`)                                                     | `rusqlite` (`OPEN_READ_ONLY`, `immutable=1`, `PRAGMA mmap_size = 67108864`) |
| `surface.fst`        |          Yes           | BurntSushi `fst::Map` mapping normalized surface forms to `u64` row IDs                                                                                                  | `memmap2::Mmap` (zero-copy, `< 5 µs` lookup)                                |
| `stems.fst`          |          Yes           | BurntSushi `fst::Map` mapping stems (and language-specific namespaced stems like `VP:`/`VR:` for Persian or `V:`/`NM:` for Urdu) to packed `(lemma_id << 8) \| pos_code` | `memmap2::Mmap` (zero-copy)                                                 |
| `charsplit.fst`      |       `de` only        | BurntSushi `fst::Map` of CharSplit character n-gram boundary probabilities                                                                                               | `memmap2::Mmap` (zero-copy)                                                 |
| `syntax.bin`         | `de`, `ar`, `en`, `fa` | int8 dependency-parser weights (format v1, `POPSYN1\0`) — see below                                                                                                      | Read once on pack open; dequantized to f32 in RAM                           |

### Scope (flag bit 0; required for `ar`)

`f32` smallest share of known word pairs, `u32` size, then that many bytes: a Bloom filter of neighbouring word pairs from the texts the parser is fit for. Sentences below the share get no links ([SPEC.md §10.8](../SPEC.md#108-arabic-ar)).

## `vocalize.bin` v2 — Arabic vowelling model

Ichkil v0.3.0. Little-endian. Written by `data_pipeline/vocalize/export.py`, read by `crates/morph-core/src/vocalize/network.rs`.

1. Magic `POPVOC2\0`; `u32` GRU layers, attention blocks, experts, attention heads; `f32` uncertainty limit, dictionary margin.
2. `u32` length and UTF-8 text: the characters the model knows. The first has id 2; 0 is padding, 1 unknown.
3. Weights, in the order the network uses them. A matrix is `u32` rows, `u32` columns, one `f32` scale per row, int8 values. Biases, norms and scales are `u32` count and `f32` values.
   - Embedding
   - Per GRU layer, forward then backward: input matrix, recurrent matrix, biases (gates in ONNX order: update, reset, candidate)
   - Norm after the GRU (weight, bias)
   - Per attention block: norm; query-key-value matrix, bias; output matrix, bias; scale; norm; two inner matrices with biases; scale
   - Per expert: gate; two matrices with biases
   - Final norm; classifier matrix, bias

`verify_pack` requires the file in `ar.pack` and recorded error rates of at most 5.5 % (classical) and 12 % (news).

## `syntax.bin` v1 — optional syntax component

Little-endian. Canonical source of truth: `data_pipeline/syntax/format.py` (mirrored by `crates/morph-core/src/syntax/format.rs`).

### Header

| offset | size | field                                                                   |
| -----: | ---: | :---------------------------------------------------------------------- |
|      0 |    8 | magic `b"POPSYN1\0"`                                                    |
|      8 |    1 | format version (`1`)                                                    |
|      9 |    2 | ISO-639-1 language code                                                 |
|     11 |    6 | reserved (zero)                                                         |
|     17 |    2 | flags: bit 0 = a scope section follows the tensors                      |
|     19 |    4 | `seq_len_cap`                                                           |
|     23 |    4 | `window` (arc candidate radius)                                         |
|     27 |    4 | `hidden` (per LSTM direction; arc input = 2·hidden)                     |
|     31 |    4 | `emb_dim`                                                               |
|     35 |    4 | `char_buckets`                                                          |
|     39 |    4 | `upos_dim`                                                              |
|     43 |    4 | `feats_dim`                                                             |
|     47 |    4 | `input_dim` (= emb_dim + upos_dim + feats_dim)                          |
|     51 |    4 | `n_offsets` (= 2·window + 1; class 0 = root/none)                       |
|     55 |    4 | `n_labels`                                                              |
|     59 |    8 | `train_seed`                                                            |
|     67 |  var | label table: `n_labels` × (u8 len + utf8 bytes); must start with `root` |
|      … |  4·n | per-tensor int8 scales (f32, tensor order below)                        |

### Tensors (fixed order; each = u32 element count + int8 payload)

|   # | name           | elements                 |
| --: | :------------- | :----------------------- |
|   0 | `char_emb`     | `char_buckets · emb_dim` |
|   1 | `lstm_fw_w_ih` | `4·hidden · input_dim`   |
|   2 | `lstm_fw_b_ih` | `4·hidden`               |
|   3 | `lstm_fw_w_hh` | `4·hidden · hidden`      |
|   4 | `lstm_fw_b_hh` | `4·hidden`               |
|   5 | `lstm_bw_w_ih` | `4·hidden · input_dim`   |
|   6 | `lstm_bw_b_ih` | `4·hidden`               |
|   7 | `lstm_bw_w_hh` | `4·hidden · hidden`      |
|   8 | `lstm_bw_b_hh` | `4·hidden`               |
|   9 | `head_W`       | `2·hidden · 2·hidden`    |
|  10 | `head_u`       | `2·hidden`               |
|  11 | `head_v`       | `2·hidden`               |
|  12 | `head_r`       | 1                        |
|  13 | `rel_U`        | `2·hidden · n_labels`    |
|  14 | `rel_V`        | `2·hidden · n_labels`    |
|  15 | `rel_q`        | `2·hidden`               |
|  16 | `rel_p`        | `2·hidden`               |
|  17 | `rel_r`        | 1                        |
|  18 | `off_bias`     | `n_offsets`              |
|  19 | `rel_bias`     | `n_labels`               |
|  20 | `root_vec`     | `2·hidden`               |

**Quantization:** per-tensor symmetric int8, `q = clamp(round(w/scale), -127, 127)`; inference dequantizes `q · scale` to f32 at load (file stays int8 on disk, memory is f32).

**LSTM gate order:** `weight_ih`/`weight_hh` rows and **both** `bias_ih` and `bias_hh` are `[i, f, g, o]` (torch 2.16 ATen primitive). Consumers MUST NOT reindex.

Scoring conventions (pinned by the parity fixture — Rust is bit-identical to the numpy reference): non-root arc logits use `A_i = H_i · W_head` (row-major reference term order); the root logit uses the transposed bilinear `H_i · (root_vec · W_head)`; out-of-range candidates carry the fill `f32_min/4`; argmax is first-max-wins; cycle repair removes the lowest `(score, dependent, head)` arc repeatedly.

## Verification Gate (`verify_pack.py`)

Every compiled pack must pass `python3 -m data_pipeline.common.verify_pack packs/<lang>.pack`, which enforces:

1. Total directory size is reported; there is no limit.
2. Valid `manifest.json` schema version (`1.2.0`) and matching SHA-256 checksums for every file on disk.
3. Valid BurntSushi FST v3 headers on all `*.fst` files.
4. SQLite `PRAGMA integrity_check` and `PRAGMA foreign_key_check`.
5. Populated `pack_meta.datasets_json` and `pack_meta.licenses_summary` with zero references to prohibited proprietary/non-commercial datasets.
6. _(When `syntax.bin` present — required for `de`, `ar`, `en` and `fa`; `ar` must also carry a scope)_ header parses at format v1, language matches the pack, label table starts with `root`, size ≤ 1 MB, `pack_meta.syntax` present with `uas_dev` ≥ the language threshold, and a structurally valid reference sentence (see [SPEC.md §10.6](../SPEC.md#106-hard-gates)).

See [SPEC.md §5](../SPEC.md#5-offline-pack-format-sqlite-schema--binary-fst-strategy) for the complete SQLite DDL.
