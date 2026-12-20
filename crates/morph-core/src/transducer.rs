//! Transducer abstraction behind `SPEC.md §5.3`.
//!
//! Allows swapping between pure-Rust `rustfst` and memory-mapped `hfst-rs`
//! backends for Apertium FSTs (Persian/Urdu/English) without changing analyzers.

/// Output produced by a weighted morphological transducer.
#[derive(Debug, Clone, PartialEq)]
pub struct TransducerOutput {
    pub lemma: String,
    pub tags: Vec<String>,
    pub weight: f32,
}

/// Pluggable finite-state transducer backend (`SPEC.md §5.3`).
pub trait TransducerBackend: Send + Sync {
    fn analyze(&self, surface: &str) -> Vec<TransducerOutput>;
}
