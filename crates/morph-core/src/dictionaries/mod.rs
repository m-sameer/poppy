//! External dictionary library: SQLite-backed storage, ordered lookup, and multi-format importers
//! (Yomitan v3, StarDict, TEI P4/P5, WordNet LMF) with zero network I/O.

pub mod catalogue;
pub mod import;
pub mod markup;
pub mod model;
pub mod stardict;
pub mod store;
pub mod tei;
pub mod wordnet;
pub mod yomitan;

pub use catalogue::{catalogue, CatalogueFile, CatalogueItem};
pub use import::{Format, Preview, Progress};
pub use model::{
    citation, lookup_key, Block, BlockKind, DictionaryEntry, DictionaryInfo, DictionaryMeta,
    DictionaryResult, LookupTerms, NewEntry, Run, RunStyle,
};
pub use store::Library;
