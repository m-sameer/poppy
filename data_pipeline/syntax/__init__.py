"""Syntactic analysis (dependency parsing) ETL — UD treebank training & export.

Pipeline (S1, de pilot):
    download.py  -> data_pipeline/.cache/ud/de-gsd/   (pinned UD v2.14 GSD, CC BY-SA 4.0)
    train.py     -> data_pipeline/.cache/ud/de-gsd/model_fp32.pt  (PyTorch, one-off)
    export.py    -> data_pipeline/syntax/models/de/syntax.bin + syntax_meta.json
                     (int8 pack component + pack_meta["syntax"] dict; COMMITTED)
    langs/de.py  -> copies syntax.bin into packs/de.pack + merges pack_meta["syntax"]

The binary layout, feature mapping, and quantization rules are canonical here and
must be mirrored exactly by crates/morph-core/src/syntax/ (see docs/pack-format.md).
"""
