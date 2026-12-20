//! Thin UniFFI proc-macro bridge over `morph-core` (`SPEC.md §7`).
//!
//! Contains zero morphological logic: only type conversions and delegation to `morph_core::Engine`.

use std::sync::Arc;

uniffi::setup_scaffolding!();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum Language {
    De,
    En,
    Ar,
    Fa,
    Ur,
}

impl From<Language> for morph_core::schema::Language {
    fn from(value: Language) -> Self {
        match value {
            Language::De => Self::De,
            Language::En => Self::En,
            Language::Ar => Self::Ar,
            Language::Fa => Self::Fa,
            Language::Ur => Self::Ur,
        }
    }
}

impl From<morph_core::schema::Language> for Language {
    fn from(value: morph_core::schema::Language) -> Self {
        match value {
            morph_core::schema::Language::De => Self::De,
            morph_core::schema::Language::En => Self::En,
            morph_core::schema::Language::Ar => Self::Ar,
            morph_core::schema::Language::Fa => Self::Fa,
            morph_core::schema::Language::Ur => Self::Ur,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Script {
    Latin,
    Arabic,
    Mixed,
    Unknown,
}

impl From<morph_core::schema::Script> for Script {
    fn from(value: morph_core::schema::Script) -> Self {
        match value {
            morph_core::schema::Script::Latin => Self::Latin,
            morph_core::schema::Script::Arabic => Self::Arabic,
            morph_core::schema::Script::Mixed => Self::Mixed,
            morph_core::schema::Script::Unknown => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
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

impl From<morph_core::schema::PartOfSpeech> for PartOfSpeech {
    fn from(value: morph_core::schema::PartOfSpeech) -> Self {
        match value {
            morph_core::schema::PartOfSpeech::Noun => Self::Noun,
            morph_core::schema::PartOfSpeech::Verb => Self::Verb,
            morph_core::schema::PartOfSpeech::Adj => Self::Adj,
            morph_core::schema::PartOfSpeech::Adv => Self::Adv,
            morph_core::schema::PartOfSpeech::Pron => Self::Pron,
            morph_core::schema::PartOfSpeech::Adp => Self::Adp,
            morph_core::schema::PartOfSpeech::Conj => Self::Conj,
            morph_core::schema::PartOfSpeech::Part => Self::Part,
            morph_core::schema::PartOfSpeech::Det => Self::Det,
            morph_core::schema::PartOfSpeech::Num => Self::Num,
            morph_core::schema::PartOfSpeech::Propn => Self::Propn,
            morph_core::schema::PartOfSpeech::Intj => Self::Intj,
            morph_core::schema::PartOfSpeech::Aux => Self::Aux,
            morph_core::schema::PartOfSpeech::Unknown => Self::Unknown,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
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

impl From<morph_core::schema::MorphemeType> for MorphemeType {
    fn from(value: morph_core::schema::MorphemeType) -> Self {
        match value {
            morph_core::schema::MorphemeType::Proclitic => Self::Proclitic,
            morph_core::schema::MorphemeType::Prefix => Self::Prefix,
            morph_core::schema::MorphemeType::Root => Self::Root,
            morph_core::schema::MorphemeType::Pattern => Self::Pattern,
            morph_core::schema::MorphemeType::Stem => Self::Stem,
            morph_core::schema::MorphemeType::LinkingElement => Self::LinkingElement,
            morph_core::schema::MorphemeType::Suffix => Self::Suffix,
            morph_core::schema::MorphemeType::Enclitic => Self::Enclitic,
            morph_core::schema::MorphemeType::ZeroMorpheme => Self::ZeroMorpheme,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TextSpan {
    pub byte_start: u32,
    pub byte_end: u32,
    pub utf16_start: u32,
    pub utf16_end: u32,
}

impl From<morph_core::schema::TextSpan> for TextSpan {
    fn from(value: morph_core::schema::TextSpan) -> Self {
        Self {
            byte_start: value.byte_start,
            byte_end: value.byte_end,
            utf16_start: value.utf16_start,
            utf16_end: value.utf16_end,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Morpheme {
    pub morpheme_type: MorphemeType,
    pub surface: String,
    pub citation: Option<String>,
    pub gloss: String,
    pub span: Option<TextSpan>,
    pub is_non_concatenative: bool,
    pub features: Vec<String>,
}

impl From<morph_core::schema::Morpheme> for Morpheme {
    fn from(value: morph_core::schema::Morpheme) -> Self {
        Self {
            morpheme_type: value.morpheme_type.into(),
            surface: value.surface,
            citation: value.citation,
            gloss: value.gloss,
            span: value.span.map(Into::into),
            is_non_concatenative: value.is_non_concatenative,
            features: value.features,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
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

impl From<morph_core::schema::CandidateParse> for CandidateParse {
    fn from(value: morph_core::schema::CandidateParse) -> Self {
        Self {
            rank: value.rank,
            language: value.language.into(),
            score: value.score,
            lemma: value.lemma,
            lemma_unvocalized: value.lemma_unvocalized,
            pos: value.pos.into(),
            gloss: value.gloss,
            root: value.root,
            pattern: value.pattern,
            morphemes: value.morphemes.into_iter().map(Into::into).collect(),
            unimorph_tags: value.unimorph_tags,
            notes: value.notes,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct LanguageScore {
    pub language: Language,
    pub score: f32,
}

impl From<morph_core::schema::LanguageScore> for LanguageScore {
    fn from(value: morph_core::schema::LanguageScore) -> Self {
        Self {
            language: value.language.into(),
            score: value.score,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct AnalysisResponse {
    pub query_surface: String,
    pub normalized_surface: String,
    pub detected_script: Script,
    pub language_candidates: Vec<LanguageScore>,
    pub parses: Vec<CandidateParse>,
    pub elapsed_us: u64,
}

impl From<morph_core::schema::AnalysisResponse> for AnalysisResponse {
    fn from(value: morph_core::schema::AnalysisResponse) -> Self {
        Self {
            query_surface: value.query_surface,
            normalized_surface: value.normalized_surface,
            detected_script: value.detected_script.into(),
            language_candidates: value
                .language_candidates
                .into_iter()
                .map(Into::into)
                .collect(),
            parses: value.parses.into_iter().map(Into::into).collect(),
            elapsed_us: value.elapsed_us,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct PackInfo {
    pub language: Language,
    pub pack_version: String,
    pub schema_version: String,
    pub size_bytes: u64,
    pub licenses_summary: String,
}

impl From<morph_core::schema::PackInfo> for PackInfo {
    fn from(value: morph_core::schema::PackInfo) -> Self {
        Self {
            language: value.language.into(),
            pack_version: value.pack_version,
            schema_version: value.schema_version,
            size_bytes: value.size_bytes,
            licenses_summary: value.licenses_summary,
        }
    }
}

#[derive(Debug, thiserror::Error, uniffi::Error)]
pub enum MorphError {
    #[error("Pack directory not found: {path}")]
    PackNotFound { path: String },
    #[error("Invalid or corrupted pack ({lang}): {reason}")]
    InvalidPack { lang: String, reason: String },
    #[error("Incompatible schema version: expected {expected}, found {found}")]
    SchemaMismatch { expected: String, found: String },
    #[error("Internal engine error: {detail}")]
    Internal { detail: String },
}

impl From<morph_core::schema::MorphError> for MorphError {
    fn from(value: morph_core::schema::MorphError) -> Self {
        match value {
            morph_core::schema::MorphError::PackNotFound { path } => Self::PackNotFound { path },
            morph_core::schema::MorphError::InvalidPack { lang, reason } => {
                Self::InvalidPack { lang, reason }
            }
            morph_core::schema::MorphError::SchemaMismatch { expected, found } => {
                Self::SchemaMismatch { expected, found }
            }
            morph_core::schema::MorphError::Internal { message } => {
                Self::Internal { detail: message }
            }
        }
    }
}

#[derive(uniffi::Object)]
pub struct MorphEngine {
    inner: Arc<morph_core::Engine>,
}

#[uniffi::export]
impl MorphEngine {
    #[uniffi::constructor]
    pub fn open(packs_dir: String) -> Result<Arc<Self>, MorphError> {
        let engine = morph_core::Engine::open(packs_dir)?;
        Ok(Arc::new(Self {
            inner: Arc::new(engine),
        }))
    }

    pub fn loaded_packs(&self) -> Vec<PackInfo> {
        self.inner
            .loaded_packs()
            .into_iter()
            .map(Into::into)
            .collect()
    }

    pub fn analyze(
        &self,
        surface: String,
        language_hint: Option<Language>,
        max_parses: u8,
    ) -> Result<AnalysisResponse, MorphError> {
        let res = self
            .inner
            .analyze(&surface, language_hint.map(Into::into), max_parses)?;
        Ok(res.into())
    }

    pub fn analyze_with_context(
        &self,
        surface: String,
        context_sentence: String,
        cursor_utf16_offset: Option<u32>,
        language_hint: Option<Language>,
        max_parses: u8,
    ) -> Result<AnalysisResponse, MorphError> {
        let res = self.inner.analyze_with_context(
            &surface,
            &context_sentence,
            cursor_utf16_offset,
            language_hint.map(Into::into),
            max_parses,
        )?;
        Ok(res.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn packs_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .and_then(|p| p.parent())
            .expect("workspace root")
            .join("packs")
    }

    #[test]
    fn open_nonexistent_returns_typed_error() {
        let err = MorphEngine::open("/nonexistent/poppy/packs".to_string())
            .err()
            .expect("expected PackNotFound error");
        assert!(matches!(err, MorphError::PackNotFound { .. }));
    }

    #[test]
    fn bridge_analyzes_german_and_arabic_packs() {
        let dir = packs_dir();
        if !dir.join("de.pack").is_dir() || !dir.join("ar.pack").is_dir() {
            return;
        }
        let engine = MorphEngine::open(dir.to_string_lossy().into_owned()).expect("open packs");
        let packs = engine.loaded_packs();
        assert!(packs.iter().any(|p| p.language == Language::De));
        assert!(packs.iter().any(|p| p.language == Language::Ar));

        let de = engine
            .analyze("Arbeitsvertragsrecht".to_string(), Some(Language::De), 5)
            .expect("analyze de");
        assert_eq!(de.detected_script, Script::Latin);
        assert!(!de.parses.is_empty());
        assert_eq!(de.parses[0].lemma, "Arbeitsvertragsrecht");
        assert!(de.parses[0]
            .morphemes
            .iter()
            .any(|m| m.morpheme_type == MorphemeType::LinkingElement));

        let ar = engine
            .analyze("وبكتابهم".to_string(), Some(Language::Ar), 5)
            .expect("analyze ar");
        assert_eq!(ar.detected_script, Script::Arabic);
        assert!(!ar.parses.is_empty());
        assert_eq!(ar.parses[0].root.as_deref(), Some("ك-ت-ب"));
        assert!(ar.parses[0]
            .morphemes
            .iter()
            .any(|m| m.morpheme_type == MorphemeType::Proclitic));
        assert!(ar.parses[0]
            .morphemes
            .iter()
            .any(|m| m.morpheme_type == MorphemeType::Root && m.is_non_concatenative));
    }
}
