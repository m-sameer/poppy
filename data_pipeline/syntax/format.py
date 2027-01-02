"""syntax.bin v1 — canonical binary layout, writer, and parser (pure stdlib).

This module is the single source of truth for the on-disk format.
`crates/morph-core/src/syntax/format.rs` MUST parse exactly this layout
(guarded by the reference-vector tests on both sides).

Layout (little-endian):

Header:
    offset  size  field
    0       8     magic  b"POPSYN1\\0"
    8       1     format version (= 1)
    9       2     ISO-639-1 language code
    11      6     reserved (zero)
    17      2     flags (1 = a scope section follows the tensors)
    19      4     seq_len_cap
    23      4     window (arc candidate radius)
    27      4     hidden (per LSTM direction; arc input = 2*hidden)
    31      4     emb_dim
    35      4     char_buckets
    39      4     upos_dim
    43      4     feats_dim
    47      4     input_dim (emb_dim + upos_dim + feats_dim)
    51      4     n_offsets (= 2*window + 1; class 0 = root/none)
    55      4     n_labels
    59      8     train_seed
    67      var   label table: n_labels x (u8 len + utf8 bytes)
    ...     4*n   per-tensor int8 scales (f32, tensor order below)

Tensors (tensor order is fixed; each entry = u32 elem_count + int8 bytes):
    0  char_emb        char_buckets * emb_dim
    1  lstm_fw_w_ih    4*hidden * input_dim
    2  lstm_fw_b_ih    4*hidden
    3  lstm_fw_w_hh    4*hidden * hidden
    4  lstm_fw_b_hh    4*hidden
    5  lstm_bw_w_ih    4*hidden * input_dim
    6  lstm_bw_b_ih    4*hidden
    7  lstm_bw_w_hh    4*hidden * hidden
    8  lstm_bw_b_hh    4*hidden
    9  head_W          2*hidden * 2*hidden
    10 head_u          2*hidden
    11 head_v          2*hidden
    12 head_r          1
    13 rel_U           2*hidden * n_labels
    14 rel_V           2*hidden * n_labels
    15 rel_q           2*hidden
    16 rel_p           2*hidden
    17 rel_r           1
    18 off_bias        n_offsets
    19 rel_bias        n_labels
    20 root_vec        2*hidden

Scope section (flag 1): f32 min_share, u32 size, `size` bytes of Bloom filter over
neighbouring word pairs. Sentences with a smaller share of known pairs are not parsed.

Quantization: per-tensor symmetric int8 (q = clamp(round(w/scale), -127, 127));
inference dequantizes q * scale to f32 (the file is int8, memory is f32).

LSTM gate order (torch 2.16 ATen primitive, empirically verified by the
export selftest against the torch implementation): weight_ih/weight_hh
rows, bias_ih AND bias_hh are all [i, f, g, o]. (Pre-2.16 builds stored
bias_hh as [o, i, f, g]; the file always carries what the training build
produces, so consumers MUST NOT reindex.)
"""

from __future__ import annotations

import struct
from dataclasses import dataclass, field
from pathlib import Path

from data_pipeline.syntax.gates import SYNTAX_FORMAT_VERSION, SYNTAX_MAGIC

TENSOR_NAMES: tuple[str, ...] = (
    "char_emb",
    "lstm_fw_w_ih",
    "lstm_fw_b_ih",
    "lstm_fw_w_hh",
    "lstm_fw_b_hh",
    "lstm_bw_w_ih",
    "lstm_bw_b_ih",
    "lstm_bw_w_hh",
    "lstm_bw_b_hh",
    "head_W",
    "head_u",
    "head_v",
    "head_r",
    "rel_U",
    "rel_V",
    "rel_q",
    "rel_p",
    "rel_r",
    "off_bias",
    "rel_bias",
    "root_vec",
)

FLAG_SCOPE = 1
_HEADER_STRUCT = struct.Struct("<8sB2s6sH8I8s")  # placeholder; real packing below


@dataclass
class SyntaxBin:
    """Parsed syntax.bin contents."""

    version: int
    lang: str
    flags: int
    seq_len_cap: int
    window: int
    hidden: int
    emb_dim: int
    char_buckets: int
    upos_dim: int
    feats_dim: int
    input_dim: int
    n_offsets: int
    n_labels: int
    train_seed: int
    labels: list[str]
    scales: list[float] = field(default_factory=list)
    tensors: dict[str, bytes] = field(default_factory=dict)
    scope: tuple[float, bytes] | None = None


def tensor_counts(arch: dict[str, int], n_labels: int) -> list[tuple[str, int]]:
    """(name, elem_count) for every tensor, in canonical order."""
    h = arch["hidden"]
    d = arch["input_dim"]
    return [
        ("char_emb", arch["char_buckets"] * arch["emb_dim"]),
        ("lstm_fw_w_ih", 4 * h * d),
        ("lstm_fw_b_ih", 4 * h),
        ("lstm_fw_w_hh", 4 * h * h),
        ("lstm_fw_b_hh", 4 * h),
        ("lstm_bw_w_ih", 4 * h * d),
        ("lstm_bw_b_ih", 4 * h),
        ("lstm_bw_w_hh", 4 * h * h),
        ("lstm_bw_b_hh", 4 * h),
        ("head_W", 2 * h * 2 * h),
        ("head_u", 2 * h),
        ("head_v", 2 * h),
        ("head_r", 1),
        ("rel_U", 2 * h * n_labels),
        ("rel_V", 2 * h * n_labels),
        ("rel_q", 2 * h),
        ("rel_p", 2 * h),
        ("rel_r", 1),
        ("off_bias", arch["n_offsets"]),
        ("rel_bias", n_labels),
        ("root_vec", 2 * h),
    ]


def quantize_per_tensor(values: list[float] | tuple[float, ...]) -> tuple[bytes, float]:
    """Symmetric per-tensor int8 quantization. Returns (int8 bytes, scale)."""
    peak = max((abs(v) for v in values), default=0.0)
    scale = peak / 127.0 if peak > 0 else 1.0 / 127.0
    out = bytearray(len(values))
    for i, v in enumerate(values):
        q = int(round(v / scale))
        if q > 127:
            q = 127
        elif q < -127:
            q = -127
        out[i] = q & 0xFF
    return bytes(out), scale


def write_syntax_bin(
    path: Path,
    *,
    lang: str,
    arch: dict[str, int],
    labels: list[str],
    train_seed: int,
    scales: list[float],
    tensors: dict[str, bytes],
    scope: tuple[float, bytes] | None = None,
) -> None:
    """Serialize a SyntaxBin. `tensors` values are raw int8 bytes (len = elem_count).

    `scope` limits the model to the texts it was trained for: the least share of neighbouring
    word pairs that must be in the Bloom filter, and the filter (features.scope_bits).
    """
    expected = dict(tensor_counts(arch, len(labels)))
    for name, count in expected.items():
        if name not in tensors or len(tensors[name]) != count:
            raise ValueError(
                f"tensor '{name}': expected {count} bytes, got {len(tensors.get(name, b''))}"
            )
    if len(scales) != len(TENSOR_NAMES):
        raise ValueError(f"expected {len(TENSOR_NAMES)} scales, got {len(scales)}")

    out = bytearray()
    out += SYNTAX_MAGIC
    out += struct.pack(
        "<B2s6sH",
        SYNTAX_FORMAT_VERSION,
        lang.encode("ascii"),
        b"\x00" * 6,
        FLAG_SCOPE if scope else 0,
    )
    out += struct.pack(
        "<8I",
        arch["seq_len_cap"],
        arch["window"],
        arch["hidden"],
        arch["emb_dim"],
        arch["char_buckets"],
        arch["upos_dim"],
        arch["feats_dim"],
        arch["input_dim"],
    )
    out += struct.pack("<II", arch["n_offsets"], len(labels))
    out += struct.pack("<Q", train_seed)
    for lab in labels:
        b = lab.encode("utf-8")
        if len(b) > 255:
            raise ValueError(f"label too long: {lab!r}")
        out += bytes([len(b)]) + b
    out += struct.pack(f"<{len(scales)}f", *scales)
    for name, count in expected.items():
        out += struct.pack("<I", count)
        out += tensors[name]
    if scope:
        out += struct.pack("<fI", scope[0], len(scope[1])) + scope[1]
    path.write_bytes(bytes(out))


def parse_syntax_bin(data: bytes) -> SyntaxBin:
    """Parse and structurally validate a syntax.bin payload."""
    if len(data) < 67:
        raise ValueError(f"syntax.bin too small: {len(data)} bytes")
    magic = data[0:8]
    if magic != SYNTAX_MAGIC:
        raise ValueError(f"bad magic: {magic!r}")
    off = 8
    version = data[off]
    off += 1
    lang = data[off : off + 2].decode("ascii")
    off += 2
    off += 6  # reserved
    (flags,) = struct.unpack_from("<H", data, off)
    off += 2
    (
        seq_len_cap,
        window,
        hidden,
        emb_dim,
        char_buckets,
        upos_dim,
        feats_dim,
        input_dim,
        n_offsets,
        n_labels,
    ) = struct.unpack_from("<10I", data, off)
    off += 40
    (train_seed,) = struct.unpack_from("<Q", data, off)
    off += 8

    labels: list[str] = []
    for _ in range(n_labels):
        ln = data[off]
        off += 1
        labels.append(data[off : off + ln].decode("utf-8"))
        off += ln

    n_tensors = len(TENSOR_NAMES)
    scales = list(struct.unpack_from(f"<{n_tensors}f", data, off))
    off += 4 * n_tensors

    counts = dict(
        tensor_counts(
            {
                "hidden": hidden,
                "input_dim": input_dim,
                "emb_dim": emb_dim,
                "char_buckets": char_buckets,
                "upos_dim": upos_dim,
                "feats_dim": feats_dim,
                "n_offsets": n_offsets,
            },
            n_labels,
        )
    )
    tensors: dict[str, bytes] = {}
    for name in TENSOR_NAMES:
        (count,) = struct.unpack_from("<I", data, off)
        off += 4
        if count != counts[name]:
            raise ValueError(f"tensor '{name}': count {count} != expected {counts[name]}")
        tensors[name] = data[off : off + count]
        off += count
    scope = None
    if flags & FLAG_SCOPE:
        min_share, size = struct.unpack_from("<fI", data, off)
        off += 8
        if not size or len(data) - off < size:
            raise ValueError("invalid scope")
        scope = (min_share, data[off : off + size])
        off += size
    if off != len(data):
        raise ValueError(f"trailing bytes: parsed {off}, file {len(data)}")

    return SyntaxBin(
        version=version,
        lang=lang,
        flags=flags,
        seq_len_cap=seq_len_cap,
        window=window,
        hidden=hidden,
        emb_dim=emb_dim,
        char_buckets=char_buckets,
        upos_dim=upos_dim,
        feats_dim=feats_dim,
        input_dim=input_dim,
        n_offsets=n_offsets,
        n_labels=n_labels,
        train_seed=train_seed,
        labels=labels,
        scales=scales,
        tensors=tensors,
        scope=scope,
    )


def parse_syntax_file(path: Path) -> SyntaxBin:
    return parse_syntax_bin(Path(path).read_bytes())
