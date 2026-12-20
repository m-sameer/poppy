use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Supported target languages (`SPEC.md §3.1`, `§7.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    De,
    En,
    Ar,
    Fa,
    Ur,
}

impl Language {
    pub fn as_code(self) -> &'static str {
        match self {
            Language::De => "de",
            Language::En => "en",
            Language::Ar => "ar",
            Language::Fa => "fa",
            Language::Ur => "ur",
        }
    }

    pub fn parse_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().as_str() {
            "de" => Some(Language::De),
            "en" => Some(Language::En),
            "ar" => Some(Language::Ar),
            "fa" => Some(Language::Fa),
            "ur" => Some(Language::Ur),
            _ => None,
        }
    }

    pub fn is_rtl(self) -> bool {
        matches!(self, Language::Ar | Language::Fa | Language::Ur)
    }
}

/// Detected Unicode script (`SPEC.md §3.1`, `§6.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Script {
    Latin,
    Arabic,
    Mixed,
    Unknown,
}

/// Universal Part of Speech tag (`SPEC.md §3.1`, `§7.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "UPPERCASE")]
pub enum PartOfSpeech {
    Noun,
    Verb,
    Adj,
    Adv,
    Pron,
    Adp,
    Conj,
    Part,
    Det,
    Num,
    Propn,
    Intj,
    Aux,
    Unknown,
}

impl PartOfSpeech {
    pub fn parse_str(s: &str) -> Self {
        match s.trim().to_ascii_uppercase().as_str() {
            "NOUN" | "N" => PartOfSpeech::Noun,
            "VERB" | "V" => PartOfSpeech::Verb,
            "ADJ" => PartOfSpeech::Adj,
            "ADV" => PartOfSpeech::Adv,
            "PRON" => PartOfSpeech::Pron,
            "ADP" => PartOfSpeech::Adp,
            "CONJ" | "CCONJ" | "SCONJ" => PartOfSpeech::Conj,
            "PART" => PartOfSpeech::Part,
            "DET" => PartOfSpeech::Det,
            "NUM" => PartOfSpeech::Num,
            "PROPN" => PartOfSpeech::Propn,
            "INTJ" => PartOfSpeech::Intj,
            "AUX" => PartOfSpeech::Aux,
            _ => PartOfSpeech::Unknown,
        }
    }

    pub fn from_pos_code(code: u8) -> Self {
        match code {
            1 => PartOfSpeech::Noun,
            2 => PartOfSpeech::Verb,
            3 => PartOfSpeech::Adj,
            4 => PartOfSpeech::Adv,
            5 => PartOfSpeech::Pron,
            6 => PartOfSpeech::Adp,
            7 => PartOfSpeech::Conj,
            8 => PartOfSpeech::Part,
            9 => PartOfSpeech::Det,
            10 => PartOfSpeech::Num,
            11 => PartOfSpeech::Propn,
            12 => PartOfSpeech::Intj,
            13 => PartOfSpeech::Aux,
            _ => PartOfSpeech::Unknown,
        }
    }
}

/// Morpheme role in OntoLex-Morph–inspired decomposition (`SPEC.md §3.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum MorphemeType {
    Proclitic,
    Prefix,
    Root,
    Pattern,
    Stem,
    LinkingElement,
    Suffix,
    Enclitic,
    ZeroMorpheme,
}

impl MorphemeType {
    pub fn parse_str(s: &str) -> Self {
        match s.trim() {
            "Proclitic" => MorphemeType::Proclitic,
            "Prefix" => MorphemeType::Prefix,
            "Root" => MorphemeType::Root,
            "Pattern" => MorphemeType::Pattern,
            "Stem" => MorphemeType::Stem,
            "LinkingElement" => MorphemeType::LinkingElement,
            "Suffix" => MorphemeType::Suffix,
            "Enclitic" => MorphemeType::Enclitic,
            "ZeroMorpheme" => MorphemeType::ZeroMorpheme,
            _ => MorphemeType::Stem,
        }
    }
}

/// Byte and UTF-16 character span relative to `normalized_surface`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct TextSpan {
    pub byte_start: u32,
    pub byte_end: u32,
    pub utf16_start: u32,
    pub utf16_end: u32,
}

impl TextSpan {
    /// Construct a `TextSpan` from UTF-8 byte offsets into `text`.
    pub fn from_byte_range(text: &str, byte_start: usize, byte_end: usize) -> Self {
        let clamped_start = byte_start.min(text.len());
        let clamped_end = byte_end.clamp(clamped_start, text.len());
        let utf16_start = text[..clamped_start].encode_utf16().count() as u32;
        let utf16_end =
            utf16_start + text[clamped_start..clamped_end].encode_utf16().count() as u32;
        Self {
            byte_start: clamped_start as u32,
            byte_end: clamped_end as u32,
            utf16_start,
            utf16_end,
        }
    }

    pub fn full_str(text: &str) -> Self {
        Self::from_byte_range(text, 0, text.len())
    }
}

/// A single morpheme in a morphological breakdown (`SPEC.md §3.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Morpheme {
    pub morpheme_type: MorphemeType,
    pub surface: String,
    pub citation: Option<String>,
    pub gloss: String,
    pub span: Option<TextSpan>,
    pub is_non_concatenative: bool,
    pub features: Vec<String>,
}

/// A ranked morphological parse candidate (`SPEC.md §3.1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CandidateParse {
    pub rank: u8,
    pub language: Language,
    pub score: f32,
    pub lemma: String,
    pub lemma_unvocalized: Option<String>,
    pub pos: PartOfSpeech,
    pub gloss: String,
    pub root: Option<String>,
    pub pattern: Option<String>,
    pub morphemes: Vec<Morpheme>,
    pub unimorph_tags: Vec<String>,
    pub notes: Option<String>,
}

/// Ranked language candidate probability (`SPEC.md §3.1`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LanguageScore {
    pub language: Language,
    pub score: f32,
}

/// Full engine response for a query (`SPEC.md §3.1`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AnalysisResponse {
    pub query_surface: String,
    pub normalized_surface: String,
    pub detected_script: Script,
    pub language_candidates: Vec<LanguageScore>,
    pub parses: Vec<CandidateParse>,
    pub elapsed_us: u64,
}

/// Metadata describing a loaded offline pack (`SPEC.md §7.1`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PackInfo {
    pub language: Language,
    pub pack_version: String,
    pub schema_version: String,
    pub size_bytes: u64,
    pub licenses_summary: String,
}

/// Typed engine errors (`SPEC.md §7.1`).
#[derive(Debug, Error)]
pub enum MorphError {
    #[error("Pack directory not found: {path}")]
    PackNotFound { path: String },
    #[error("Invalid or corrupted pack ({lang}): {reason}")]
    InvalidPack { lang: String, reason: String },
    #[error("Incompatible schema version: expected {expected}, found {found}")]
    SchemaMismatch { expected: String, found: String },
    #[error("Internal engine error: {message}")]
    Internal { message: String },
}
