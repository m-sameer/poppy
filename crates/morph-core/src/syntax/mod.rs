//! Offline int8 dependency parsing (S1 — SPEC.md §Syntactic Analysis).
//!
//! `format` parses the canonical `syntax.bin` layout defined by
//! `data_pipeline/syntax/format.py`. `features` is the Rust mirror of
//! `data_pipeline/syntax/features.py`. `model` is the inference engine, a
//! mirror of `data_pipeline/syntax/export.py::NumpyParser`. The two sides are
//! pinned together by the reference-vector tests here and by
//! `data_pipeline/tests/test_syntax_export.py`.

pub mod arabic_dp;
pub mod features;
pub mod format;
pub mod model;
pub mod phrases;
