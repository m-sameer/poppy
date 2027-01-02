"""Convert Ichkil's published ONNX model into `vocalize.bin` v2 (int8, one scale per row).

The layout is documented in `docs/pack-format.md`. Needs `pip install onnx`; building a pack
does not, because the result is committed.

    data_pipeline/.venv/bin/python -m data_pipeline.vocalize.export
"""

from __future__ import annotations

import hashlib
import json
import re
import struct
from pathlib import Path

import numpy as np

from data_pipeline.common.download import download_dataset
from data_pipeline.vocalize.datasets import ICHKIL, ICHKIL_CONFIG

MODEL_DIR = Path(__file__).resolve().parent / "models" / "ar"
MAGIC = b"POPVOC2\0"
LAYERS, BLOCKS, EXPERTS, HEADS = 3, 2, 8, 8
# Below this confidence a word is shown as doubtful; see `data_pipeline/vocalize/score.py`.
UNCERTAIN_BELOW = 0.7
# A dictionary form this close to the model's own (in nats) is shown instead of it.
DICTIONARY_MARGIN = 1.0


def quantize(values: np.ndarray) -> bytes:
    """`u32` rows, `u32` columns, one `f32` scale per row, int8 values."""
    rows = values.reshape(-1, values.shape[-1]).astype(np.float32)
    scale = np.abs(rows).max(axis=1, keepdims=True) / 127
    scale[scale == 0] = 1
    q = np.clip(np.round(rows / scale), -127, 127).astype(np.int8)
    return struct.pack("<2I", *rows.shape) + scale.astype("<f4").tobytes() + q.tobytes()


def floats(values: np.ndarray) -> bytes:
    """`u32` count and `f32` values, for biases and norms."""
    return struct.pack("<I", values.size) + values.astype("<f4").tobytes()


def tensors(path: Path) -> list[bytes]:
    import onnx
    from onnx import numpy_helper

    graph = onnx.load(str(path)).graph
    named = {i.name: numpy_helper.to_array(i) for i in graph.initializer}
    # The exporter renamed the matrices; they keep the order in which the network uses them.
    grus = [[named[n] for n in node.input[1:4]] for node in graph.node if node.op_type == "GRU"]
    products = [
        named[node.input[1]]
        for node in graph.node
        if node.op_type == "MatMul"
        and node.input[1] in named
        and re.fullmatch(r"onnx::MatMul_\d+", node.input[1])
    ]
    assert len(grus) == LAYERS and len(products) == 4 * BLOCKS + 2 * EXPERTS + 1
    matrix = iter(products)

    def norm(name: str) -> list[bytes]:
        return [floats(named[f"model.{name}.weight"]), floats(named[f"model.{name}.bias"])]

    out = [quantize(named["model.embedding.weight"])]
    for w, r, b in grus:
        for direction in range(2):
            out += [quantize(w[direction]), quantize(r[direction]), floats(b[direction])]
    out += norm("context_norm")
    for i in range(BLOCKS):
        block = f"attn_blocks.{i}"
        out += norm(f"{block}.norm1")
        out += [quantize(next(matrix)), floats(named[f"model.{block}.attn.in_proj_bias"])]
        out += [quantize(next(matrix)), floats(named[f"model.{block}.attn.out_proj.bias"])]
        out += [floats(named[f"model.{block}.scale1"])]
        out += norm(f"{block}.norm2")
        out += [quantize(next(matrix)), floats(named[f"model.{block}.ff.0.bias"])]
        out += [quantize(next(matrix)), floats(named[f"model.{block}.ff.3.bias"])]
        out += [floats(named[f"model.{block}.scale2"])]
    for i in range(EXPERTS):
        out += [floats(named[f"model.experts.{i}.gate"])]
        out += [quantize(next(matrix)), floats(named[f"model.experts.{i}.fc1.bias"])]
        out += [quantize(next(matrix)), floats(named[f"model.experts.{i}.fc2.bias"])]
    out += norm("feature_norm")
    out += [quantize(next(matrix)), floats(named["model.classifier.bias"])]
    return out


def main() -> None:
    config = json.loads(download_dataset(ICHKIL_CONFIG).path.read_text(encoding="utf-8"))
    assert config["sha256"] == ICHKIL.sha256 and config["num_tags"] == 16
    symbols = sorted(config["sym2id"], key=config["sym2id"].get)
    assert symbols[:2] == ["<pad>", "<unk>"] and all(len(s) == 1 for s in symbols[2:])
    letters = "".join(symbols[2:]).encode()
    data = b"".join(
        [
            MAGIC,
            struct.pack("<4I", LAYERS, BLOCKS, EXPERTS, HEADS),
            struct.pack("<2f", UNCERTAIN_BELOW, DICTIONARY_MARGIN),
            struct.pack("<I", len(letters)),
            letters,
            *tensors(download_dataset(ICHKIL).path),
        ]
    )
    MODEL_DIR.mkdir(parents=True, exist_ok=True)
    (MODEL_DIR / "vocalize.bin").write_bytes(data)
    meta = {
        "format": 2,
        "language": "ar",
        "model": "Ichkil",
        "model_version": config["version"],
        "model_sha256": ICHKIL.sha256,
        "uncertain_below": UNCERTAIN_BELOW,
        "dictionary_margin": DICTIONARY_MARGIN,
    }
    path = MODEL_DIR / "vocalize_meta.json"
    path.write_text(
        json.dumps({"sha256": hashlib.sha256(data).hexdigest(), "pack_meta": meta}, indent=2) + "\n"
    )
    print(f"{MODEL_DIR / 'vocalize.bin'}: {len(data) / 1e6:.2f} MB")


if __name__ == "__main__":
    main()
