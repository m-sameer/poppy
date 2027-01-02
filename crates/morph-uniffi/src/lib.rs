//! Thin UniFFI proc-macro bridge over `morph-core` (`SPEC.md §7`).
//!
//! Contains zero morphological logic: only type conversions and delegation to `morph_core::Engine`.

use std::path::Path;
use std::sync::Arc;

uniffi::setup_scaffolding!();

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, uniffi::Enum)]
pub enum Language {
    De,
    Ar,
    Fa,
}

impl From<Language> for morph_core::schema::Language {
    fn from(value: Language) -> Self {
        match value {
            Language::De => Self::De,
            Language::Ar => Self::Ar,
            Language::Fa => Self::Fa,
        }
    }
}

impl From<morph_core::schema::Language> for Language {
    fn from(value: morph_core::schema::Language) -> Self {
        match value {
            morph_core::schema::Language::De => Self::De,
            morph_core::schema::Language::Ar => Self::Ar,
            morph_core::schema::Language::Fa => Self::Fa,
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

impl From<PartOfSpeech> for morph_core::schema::PartOfSpeech {
    fn from(value: PartOfSpeech) -> Self {
        match value {
            PartOfSpeech::Noun => Self::Noun,
            PartOfSpeech::Verb => Self::Verb,
            PartOfSpeech::Adj => Self::Adj,
            PartOfSpeech::Adv => Self::Adv,
            PartOfSpeech::Pron => Self::Pron,
            PartOfSpeech::Adp => Self::Adp,
            PartOfSpeech::Conj => Self::Conj,
            PartOfSpeech::Part => Self::Part,
            PartOfSpeech::Det => Self::Det,
            PartOfSpeech::Num => Self::Num,
            PartOfSpeech::Propn => Self::Propn,
            PartOfSpeech::Intj => Self::Intj,
            PartOfSpeech::Aux => Self::Aux,
            PartOfSpeech::Unknown => Self::Unknown,
        }
    }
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

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EtymologyStep {
    pub rel: String,
    pub lang: String,
    pub term: Option<String>,
    pub tr: Option<String>,
    pub gloss: Option<String>,
}

impl From<morph_core::schema::EtymologyStep> for EtymologyStep {
    fn from(value: morph_core::schema::EtymologyStep) -> Self {
        Self {
            rel: value.rel,
            lang: value.lang,
            term: value.term,
            tr: value.tr,
            gloss: value.gloss,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct EtymologyEntry {
    pub origin_lang: Option<String>,
    pub summary: String,
    pub steps: Vec<EtymologyStep>,
}

impl From<morph_core::schema::EtymologyEntry> for EtymologyEntry {
    fn from(value: morph_core::schema::EtymologyEntry) -> Self {
        Self {
            origin_lang: value.origin_lang,
            summary: value.summary,
            steps: value.steps.into_iter().map(Into::into).collect(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum ExampleKind {
    Couplet,
    Quote,
    Idiom,
    Proverb,
    Usage,
}

impl From<morph_core::schema::ExampleKind> for ExampleKind {
    fn from(value: morph_core::schema::ExampleKind) -> Self {
        match value {
            morph_core::schema::ExampleKind::Couplet => Self::Couplet,
            morph_core::schema::ExampleKind::Quote => Self::Quote,
            morph_core::schema::ExampleKind::Idiom => Self::Idiom,
            morph_core::schema::ExampleKind::Proverb => Self::Proverb,
            morph_core::schema::ExampleKind::Usage => Self::Usage,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct LiteraryExample {
    pub kind: ExampleKind,
    pub text: String,
    pub translation: Option<String>,
    pub attribution: Option<String>,
}

impl From<morph_core::schema::LiteraryExample> for LiteraryExample {
    fn from(value: morph_core::schema::LiteraryExample) -> Self {
        Self {
            kind: value.kind.into(),
            text: value.text,
            translation: value.translation,
            attribution: value.attribution,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ClassicalArticle {
    pub title: String,
    pub author: String,
    pub text: String,
}

/// Traditional Arabic morphology of one reading (`SPEC.md §4.2.1`).
#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct Sarf {
    pub facts: Vec<SarfFact>,
    pub forms: Vec<SarfForm>,
    pub persons: Vec<SarfPerson>,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SarfFact {
    pub label: String,
    pub term: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SarfForm {
    pub label: String,
    pub term: String,
    pub form: String,
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SarfPerson {
    pub person: String,
    pub pronoun: String,
    pub term: String,
    pub past: String,
    pub present: String,
    pub command: String,
}

impl From<morph_core::schema::Sarf> for Sarf {
    fn from(value: morph_core::schema::Sarf) -> Self {
        let facts = value.facts.into_iter().map(|f| SarfFact {
            label: f.label,
            term: f.term,
            note: f.note,
        });
        let forms = value.forms.into_iter().map(|f| SarfForm {
            label: f.label,
            term: f.term,
            form: f.form,
        });
        let persons = value.persons.into_iter().map(|p| SarfPerson {
            person: p.person,
            pronoun: p.pronoun,
            term: p.term,
            past: p.past,
            present: p.present,
            command: p.command,
        });
        Self {
            facts: facts.collect(),
            forms: forms.collect(),
            persons: persons.collect(),
        }
    }
}

impl From<morph_core::schema::ClassicalArticle> for ClassicalArticle {
    fn from(value: morph_core::schema::ClassicalArticle) -> Self {
        Self {
            title: value.title,
            author: value.author,
            text: value.text,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct SentenceSplit {
    pub text: String,
    pub span: TextSpan,
}

impl From<morph_core::schema::SentenceSplit> for SentenceSplit {
    fn from(value: morph_core::schema::SentenceSplit) -> Self {
        Self {
            text: value.text,
            span: value.span.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct TokenSpan {
    pub index: u32,
    pub surface: String,
    pub span: TextSpan,
    pub script: Script,
}

impl From<morph_core::schema::TokenSpan> for TokenSpan {
    fn from(value: morph_core::schema::TokenSpan) -> Self {
        Self {
            index: value.index,
            surface: value.surface,
            span: value.span.into(),
            script: value.script.into(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TokenSyntax {
    pub head: u32,
    pub relation: String,
    pub pos: PartOfSpeech,
    pub pos_score: f32,
    #[uniffi(default = 0.0)]
    pub confidence: f32,
    #[uniffi(default = false)]
    pub uncertain: bool,
    #[uniffi(default = "")]
    pub short_label: String,
    #[uniffi(default = "")]
    pub source: String,
}

impl From<morph_core::schema::TokenSyntax> for TokenSyntax {
    fn from(value: morph_core::schema::TokenSyntax) -> Self {
        Self {
            head: value.head,
            relation: value.relation,
            pos: value.pos.into(),
            pos_score: value.pos_score,
            confidence: value.confidence,
            uncertain: value.uncertain,
            short_label: value.short_label,
            source: value.source,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Vocalization {
    pub text: String,
    pub confidence: f32,
    pub uncertain: bool,
}

impl From<morph_core::schema::Vocalization> for Vocalization {
    fn from(value: morph_core::schema::Vocalization) -> Self {
        Self {
            text: value.text,
            confidence: value.confidence,
            uncertain: value.uncertain,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct TokenAnalysis {
    pub index: u32,
    pub surface: String,
    pub normalized_surface: String,
    pub span: TextSpan,
    pub detected_script: Script,
    pub parses: Vec<CandidateParse>,
    pub syntax: Option<TokenSyntax>,
    pub vocalization: Option<Vocalization>,
    #[uniffi(default = "")]
    pub after: String,
}

impl From<morph_core::schema::TokenAnalysis> for TokenAnalysis {
    fn from(value: morph_core::schema::TokenAnalysis) -> Self {
        Self {
            index: value.index,
            surface: value.surface,
            normalized_surface: value.normalized_surface,
            span: value.span.into(),
            detected_script: value.detected_script.into(),
            parses: value.parses.into_iter().map(Into::into).collect(),
            syntax: value.syntax.map(Into::into),
            vocalization: value.vocalization.map(Into::into),
            after: value.after,
        }
    }
}

/// What a phrase does in its clause; decides its colour.
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum PhraseRole {
    Subject,
    Predicate,
    Object,
    Recipient,
    Detail,
    Connector,
}

impl From<morph_core::schema::PhraseRole> for PhraseRole {
    fn from(value: morph_core::schema::PhraseRole) -> Self {
        use morph_core::schema::PhraseRole as Core;
        match value {
            Core::Subject => Self::Subject,
            Core::Predicate => Self::Predicate,
            Core::Object => Self::Object,
            Core::Recipient => Self::Recipient,
            Core::Detail => Self::Detail,
            Core::Connector => Self::Connector,
        }
    }
}

/// Neighbouring words that play one part in their clause (`SPEC.md §8.4`).
#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct Phrase {
    pub first_token: u32,
    pub last_token: u32,
    pub role: PhraseRole,
    pub label: String,
    pub clause: u32,
    pub clause_label: String,
    pub depth: u32,
}

impl From<morph_core::schema::Phrase> for Phrase {
    fn from(value: morph_core::schema::Phrase) -> Self {
        Self {
            first_token: value.first_token,
            last_token: value.last_token,
            role: value.role.into(),
            label: value.label,
            clause: value.clause,
            clause_label: value.clause_label,
            depth: value.depth,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DpAmbiguityType {
    ConstructState,
    CoordinatedDp,
    VpNpAttachment,
}

impl From<morph_core::schema::DpAmbiguityType> for DpAmbiguityType {
    fn from(value: morph_core::schema::DpAmbiguityType) -> Self {
        match value {
            morph_core::schema::DpAmbiguityType::ConstructState => Self::ConstructState,
            morph_core::schema::DpAmbiguityType::CoordinatedDp => Self::CoordinatedDp,
            morph_core::schema::DpAmbiguityType::VpNpAttachment => Self::VpNpAttachment,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct DpAmbiguityCandidate {
    pub modifier_token_index: u32,
    pub modifier_end_index: u32,
    pub head_n1_index: u32,
    pub complement_n2_index: u32,
    pub ambiguity_type: DpAmbiguityType,
    pub head_n1_surface: String,
    pub complement_n2_surface: String,
    pub modifier_surface: String,
    pub n1_interpretation: String,
    pub n2_interpretation: String,
    pub agreement_features: String,
    pub arabert_prompt: String,
    pub symbolic_n1_prior: f32,
}

impl From<morph_core::schema::DpAmbiguityCandidate> for DpAmbiguityCandidate {
    fn from(value: morph_core::schema::DpAmbiguityCandidate) -> Self {
        Self {
            modifier_token_index: value.modifier_token_index,
            modifier_end_index: value.modifier_end_index,
            head_n1_index: value.head_n1_index,
            complement_n2_index: value.complement_n2_index,
            ambiguity_type: value.ambiguity_type.into(),
            head_n1_surface: value.head_n1_surface,
            complement_n2_surface: value.complement_n2_surface,
            modifier_surface: value.modifier_surface,
            n1_interpretation: value.n1_interpretation,
            n2_interpretation: value.n2_interpretation,
            agreement_features: value.agreement_features,
            arabert_prompt: value.arabert_prompt,
            symbolic_n1_prior: value.symbolic_n1_prior,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct ArabertEncoding {
    pub input_ids: Vec<i64>,
    pub attention_mask: Vec<i64>,
    pub token_type_ids: Vec<i64>,
    pub formatted_prompt: String,
}

impl From<morph_core::schema::ArabertEncoding> for ArabertEncoding {
    fn from(value: morph_core::schema::ArabertEncoding) -> Self {
        Self {
            input_ids: value.input_ids,
            attention_mask: value.attention_mask,
            token_type_ids: value.token_type_ids,
            formatted_prompt: value.formatted_prompt,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct CattEdChunk {
    pub token_ids: Vec<i64>,
    pub char_positions: Vec<i32>,
}

impl From<morph_core::bayan::CattEdChunk> for CattEdChunk {
    fn from(value: morph_core::bayan::CattEdChunk) -> Self {
        Self {
            token_ids: value.token_ids,
            char_positions: value.char_positions,
        }
    }
}

impl From<CattEdChunk> for morph_core::bayan::CattEdChunk {
    fn from(value: CattEdChunk) -> Self {
        Self {
            token_ids: value.token_ids,
            char_positions: value.char_positions,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, uniffi::Record)]
pub struct RawiPrompt {
    pub input_ids: Vec<i64>,
    pub char_offsets: Vec<u32>,
}

impl From<morph_core::bayan::RawiPrompt> for RawiPrompt {
    fn from(value: morph_core::bayan::RawiPrompt) -> Self {
        Self {
            input_ids: value.input_ids,
            char_offsets: value.char_offsets,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct BayanSynthPacket {
    pub vowelled_text: String,
    pub tokens_with_cues: Vec<i64>,
    pub stress_with_cues: Vec<i64>,
    pub added_cue_indices: Vec<u32>,
    pub tokens_no_cues: Vec<i64>,
    pub stress_no_cues: Vec<i64>,
    pub speaker_id: i64,
    pub speed: f32,
}

impl From<morph_core::bayan::BayanSynthPacket> for BayanSynthPacket {
    fn from(value: morph_core::bayan::BayanSynthPacket) -> Self {
        Self {
            vowelled_text: value.vowelled_text,
            tokens_with_cues: value.tokens_with_cues,
            stress_with_cues: value.stress_with_cues,
            added_cue_indices: value.added_cue_indices,
            tokens_no_cues: value.tokens_no_cues,
            stress_no_cues: value.stress_no_cues,
            speaker_id: value.speaker_id,
            speed: value.speed,
        }
    }
}

#[derive(Debug, Clone, PartialEq, uniffi::Record)]
pub struct SentenceAnalysisResponse {
    pub text: String,
    pub detected_script: Script,
    pub dominant_language: Option<Language>,
    pub language_candidates: Vec<LanguageScore>,
    pub sentences: Vec<SentenceSplit>,
    pub tokens: Vec<TokenAnalysis>,
    pub elapsed_us: u64,
    #[uniffi(default = [])]
    pub phrases: Vec<Phrase>,
    #[uniffi(default = [])]
    pub ambiguity_candidates: Vec<DpAmbiguityCandidate>,
}

impl From<morph_core::schema::SentenceAnalysisResponse> for SentenceAnalysisResponse {
    fn from(value: morph_core::schema::SentenceAnalysisResponse) -> Self {
        Self {
            text: value.text,
            detected_script: value.detected_script.into(),
            dominant_language: value.dominant_language.map(Into::into),
            language_candidates: value
                .language_candidates
                .into_iter()
                .map(Into::into)
                .collect(),
            sentences: value.sentences.into_iter().map(Into::into).collect(),
            tokens: value.tokens.into_iter().map(Into::into).collect(),
            elapsed_us: value.elapsed_us,
            phrases: value.phrases.into_iter().map(Into::into).collect(),
            ambiguity_candidates: value
                .ambiguity_candidates
                .into_iter()
                .map(Into::into)
                .collect(),
        }
    }
}

/// How a reading is supported (`SPEC.md §3.3`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum Evidence {
    Attested,
    Derived,
    Conjectured,
}

impl From<morph_core::schema::Evidence> for Evidence {
    fn from(value: morph_core::schema::Evidence) -> Self {
        match value {
            morph_core::schema::Evidence::Attested => Self::Attested,
            morph_core::schema::Evidence::Derived => Self::Derived,
            morph_core::schema::Evidence::Conjectured => Self::Conjectured,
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
    pub etymology: Option<EtymologyEntry>,
    pub literary_examples: Vec<LiteraryExample>,
    pub evidence: Evidence,
    pub sources: Vec<String>,
    pub vocalized: Option<String>,
    pub translit: Option<String>,
    /// The dictionary entry behind the reading, for `sarf`.
    #[uniffi(default = None)]
    pub entry_id: Option<i64>,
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
            etymology: value.etymology.map(Into::into),
            literary_examples: value
                .literary_examples
                .into_iter()
                .map(Into::into)
                .collect(),
            evidence: value.evidence.into(),
            sources: value.sources,
            vocalized: value.vocalized,
            translit: value.translit,
            entry_id: value.origin.lemma_id,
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
    #[error("Unsupported or invalid dictionary ({file}): {reason}")]
    DictionaryFormat { file: String, reason: String },
    #[error("Dictionary operation cancelled")]
    Cancelled,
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
            morph_core::schema::MorphError::DictionaryFormat { file, reason } => {
                Self::DictionaryFormat { file, reason }
            }
            morph_core::schema::MorphError::Cancelled => Self::Cancelled,
            morph_core::schema::MorphError::Internal { message } => {
                Self::Internal { detail: message }
            }
        }
    }
}

/// Plain words for a part of speech (`SPEC.md §8.3`).
#[uniffi::export]
pub fn word_class(pos: PartOfSpeech) -> String {
    morph_core::labels::word_class(pos.into()).to_string()
}

/// Plain one-line description of a reading's form.
#[uniffi::export]
pub fn form_label(language: Language, pos: PartOfSpeech, tags: Vec<String>) -> String {
    morph_core::labels::form_label(language.into(), pos.into(), &tags)
}

/// Plain wording for a morpheme gloss.
#[uniffi::export]
pub fn part_label(gloss: String) -> String {
    morph_core::labels::part_label(&gloss)
}

/// Plain wording that goes before the head of a dependency link.
#[uniffi::export]
pub fn relation_label(relation: String) -> String {
    morph_core::labels::relation_label(&relation)
}

/// Encode `(sentence, head_n1, complement_n2)` into AraBERTv02 WordPiece tensors (`arXiv:2610.02529`).
#[uniffi::export]
pub fn encode_arabert_dp(
    vocab_txt: String,
    sentence: String,
    head_n1: String,
    complement_n2: String,
    max_len: u32,
) -> ArabertEncoding {
    morph_core::syntax::arabic_dp::encode_arabert_dp(
        &vocab_txt,
        &sentence,
        &head_n1,
        &complement_n2,
        max_len as usize,
    )
    .into()
}

/// Expand Western/Arabic-Indic numbers into MSA words prior to Bayan TTS diacritization.
#[uniffi::export]
pub fn bayan_expand_numbers(text: String) -> String {
    morph_core::bayan::expand_arabic_numbers(&text)
}

/// Encode plain Arabic line for `catt_eo.onnx`.
#[uniffi::export]
pub fn bayan_catt_eo_encode(text: String) -> Vec<i64> {
    morph_core::bayan::catt_eo_encode(&text)
}

/// Decode `catt_eo.onnx` tag predictions onto `text`.
#[uniffi::export]
pub fn bayan_catt_eo_decode(text: String, tag_ids: Vec<i64>) -> String {
    morph_core::bayan::catt_eo_decode(&text, &tag_ids)
}

/// Chunk plain Arabic line for `catt_ed_encoder.onnx` + `catt_ed_decoder.onnx`.
#[uniffi::export]
pub fn bayan_catt_ed_chunks(text: String) -> Vec<CattEdChunk> {
    morph_core::bayan::catt_ed_chunks(&text)
        .into_iter()
        .map(Into::into)
        .collect()
}

/// Apply `catt_ed` greedy decoder tag predictions onto `text`.
#[uniffi::export]
pub fn bayan_catt_ed_decode(
    text: String,
    chunks: Vec<CattEdChunk>,
    chunk_tags: Vec<Vec<i64>>,
) -> String {
    let core_chunks: Vec<morph_core::bayan::CattEdChunk> =
        chunks.into_iter().map(Into::into).collect();
    morph_core::bayan::catt_ed_decode(&text, &core_chunks, &chunk_tags)
}

/// Encode Arabic line for `rawi_ensemble.onnx` in NFD space.
#[uniffi::export]
pub fn bayan_rawi_encode(text: String, vocab_json: String) -> Result<RawiPrompt, MorphError> {
    Ok(morph_core::bayan::rawi_encode(&text, &vocab_json)?.into())
}

/// Decode `rawi_ensemble.onnx` `gated_cls` predictions onto `text`.
#[uniffi::export]
pub fn bayan_rawi_decode(
    text: String,
    vocab_json: String,
    char_offsets: Vec<u32>,
    gated_cls: Vec<i64>,
) -> Result<String, MorphError> {
    Ok(morph_core::bayan::rawi_decode(
        &text,
        &vocab_json,
        &char_offsets,
        &gated_cls,
    )?)
}

/// Fuse specialist readings (`CATT-EO`, `CATT-ED`, `Rawi`, windowed variants) + optional Poppy vocalization.
#[uniffi::export]
pub fn bayan_fuse_readings(
    original_line: String,
    specialist_candidates: Vec<String>,
    poppy_vocalized: Option<String>,
) -> String {
    morph_core::bayan::bayans_fuse_readings(
        &original_line,
        &specialist_candidates,
        poppy_vocalized.as_deref(),
    )
}

/// Phonemize a vowelled Arabic sentence into `tiny-voca.onnx` tensors (`"pm2"` or `"sm3"`).
#[uniffi::export]
pub fn bayan_phonemize_phrase(
    vowelled_sentence: String,
    voice: String,
) -> Result<BayanSynthPacket, MorphError> {
    Ok(morph_core::bayan::bayan_phonemize_phrase(&vowelled_sentence, &voice)?.into())
}

/// Render 24 kHz 16-bit mono RIFF WAV bytes from `tiny-voca.onnx` float32 waveform outputs.
#[uniffi::export]
pub fn bayan_render_wav(phrase_waveforms: Vec<Vec<f32>>) -> Result<Vec<u8>, MorphError> {
    Ok(morph_core::bayan::bayan_render_wav(&phrase_waveforms)?)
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

    /// The whole sentence, Arabic vowels included. Call it off the main thread.
    pub fn analyze_sentence(
        &self,
        text: String,
        language_hint: Option<Language>,
        max_parses_per_token: u8,
    ) -> Result<SentenceAnalysisResponse, MorphError> {
        let res = self.inner.analyze_sentence_with_vowels(
            &text,
            language_hint.map(Into::into),
            max_parses_per_token,
        )?;
        Ok(res.into())
    }

    pub fn classical_articles(&self, root: String) -> Result<Vec<ClassicalArticle>, MorphError> {
        let articles = self.inner.classical_articles(&root)?;
        Ok(articles.into_iter().map(Into::into).collect())
    }

    /// Traditional morphology of an Arabic reading (Ṣarf) or German inflection paradigm;
    /// `None` when the pack has nothing to say.
    pub fn sarf(&self, parse: CandidateParse) -> Result<Option<Sarf>, MorphError> {
        let Some(id) = parse.entry_id else {
            return Ok(None);
        };
        let sarf = match parse.language {
            Language::Ar => self
                .inner
                .sarf(id, &parse.unimorph_tags, parse.pattern.as_deref())?,
            Language::De => self.inner.german_paradigm(id, parse.pos.into())?,
            _ => None,
        };
        Ok(sarf.map(Into::into))
    }

    pub fn tokenize_sentence(
        &self,
        sentence: String,
        language_hint: Option<Language>,
    ) -> Vec<TokenSpan> {
        morph_core::tokenize::tokenize_sentence(&sentence, language_hint.map(Into::into))
            .into_iter()
            .map(Into::into)
            .collect()
    }
}

// =========================================================================
// External Dictionary Library (UniFFI Surface)
// =========================================================================

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DictRunStyle {
    Plain,
    Italic,
    Bold,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct DictRun {
    pub text: String,
    pub style: DictRunStyle,
    pub studied: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DictBlockKind {
    Sense,
    Example,
    Note,
    Text,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct DictBlock {
    pub kind: DictBlockKind,
    pub number: Option<String>,
    pub runs: Vec<DictRun>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, uniffi::Enum)]
pub enum DictFormat {
    Yomitan,
    StarDict,
    Tei,
    WordNet,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct DictPreview {
    pub format: DictFormat,
    pub title: String,
    pub language: Option<Language>,
    pub license: Option<String>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct DictionaryMeta {
    pub title: String,
    pub language: Language,
    pub edition: Option<String>,
    pub author: Option<String>,
    pub license: Option<String>,
    pub url: Option<String>,
    pub format: String,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct DictionaryInfo {
    pub id: String,
    pub meta: DictionaryMeta,
    pub entry_count: u64,
    pub size_bytes: u64,
    pub enabled: bool,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct DictionaryEntry {
    pub headword: String,
    pub word_class: Option<String>,
    pub source_id: Option<String>,
    pub blocks: Vec<DictBlock>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct DictionaryResult {
    pub dictionary: DictionaryInfo,
    pub preview: String,
    pub entries: Vec<DictionaryEntry>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CatalogueFile {
    pub url: String,
    pub sha512: String,
    pub size_bytes: u64,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct CatalogueItem {
    pub id: String,
    pub meta: DictionaryMeta,
    pub summary: String,
    pub files: Vec<CatalogueFile>,
}

#[derive(Debug, Clone, uniffi::Record)]
pub struct DamagedDictionary {
    pub file: String,
    pub reason: String,
}

impl From<morph_core::dictionaries::RunStyle> for DictRunStyle {
    fn from(v: morph_core::dictionaries::RunStyle) -> Self {
        match v {
            morph_core::dictionaries::RunStyle::Plain => Self::Plain,
            morph_core::dictionaries::RunStyle::Italic => Self::Italic,
            morph_core::dictionaries::RunStyle::Bold => Self::Bold,
        }
    }
}

impl From<morph_core::dictionaries::Run> for DictRun {
    fn from(v: morph_core::dictionaries::Run) -> Self {
        Self {
            text: v.text,
            style: v.style.into(),
            studied: v.studied,
        }
    }
}

impl From<morph_core::dictionaries::BlockKind> for DictBlockKind {
    fn from(v: morph_core::dictionaries::BlockKind) -> Self {
        match v {
            morph_core::dictionaries::BlockKind::Sense => Self::Sense,
            morph_core::dictionaries::BlockKind::Example => Self::Example,
            morph_core::dictionaries::BlockKind::Note => Self::Note,
            morph_core::dictionaries::BlockKind::Text => Self::Text,
        }
    }
}

impl From<morph_core::dictionaries::Block> for DictBlock {
    fn from(v: morph_core::dictionaries::Block) -> Self {
        Self {
            kind: v.kind.into(),
            number: v.number,
            runs: v.runs.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<morph_core::dictionaries::Format> for DictFormat {
    fn from(v: morph_core::dictionaries::Format) -> Self {
        match v {
            morph_core::dictionaries::Format::Yomitan => Self::Yomitan,
            morph_core::dictionaries::Format::StarDict => Self::StarDict,
            morph_core::dictionaries::Format::Tei => Self::Tei,
            morph_core::dictionaries::Format::WordNet => Self::WordNet,
        }
    }
}

impl From<morph_core::dictionaries::Preview> for DictPreview {
    fn from(v: morph_core::dictionaries::Preview) -> Self {
        Self {
            format: v.format.into(),
            title: v.title,
            language: v.language.map(Into::into),
            license: v.license,
        }
    }
}

impl From<morph_core::dictionaries::DictionaryMeta> for DictionaryMeta {
    fn from(v: morph_core::dictionaries::DictionaryMeta) -> Self {
        Self {
            title: v.title,
            language: v.language.into(),
            edition: v.edition,
            author: v.author,
            license: v.license,
            url: v.url,
            format: v.format,
        }
    }
}

impl From<morph_core::dictionaries::DictionaryInfo> for DictionaryInfo {
    fn from(v: morph_core::dictionaries::DictionaryInfo) -> Self {
        Self {
            id: v.id,
            meta: v.meta.into(),
            entry_count: v.entry_count,
            size_bytes: v.size_bytes,
            enabled: v.enabled,
        }
    }
}

impl From<morph_core::dictionaries::DictionaryEntry> for DictionaryEntry {
    fn from(v: morph_core::dictionaries::DictionaryEntry) -> Self {
        Self {
            headword: v.headword,
            word_class: v.word_class,
            source_id: v.source_id,
            blocks: v.blocks.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<morph_core::dictionaries::DictionaryResult> for DictionaryResult {
    fn from(v: morph_core::dictionaries::DictionaryResult) -> Self {
        Self {
            dictionary: v.dictionary.into(),
            preview: v.preview,
            entries: v.entries.into_iter().map(Into::into).collect(),
        }
    }
}

impl From<morph_core::dictionaries::CatalogueFile> for CatalogueFile {
    fn from(v: morph_core::dictionaries::CatalogueFile) -> Self {
        Self {
            url: v.url,
            sha512: v.sha512,
            size_bytes: v.size_bytes,
        }
    }
}

impl From<morph_core::dictionaries::CatalogueItem> for CatalogueItem {
    fn from(v: morph_core::dictionaries::CatalogueItem) -> Self {
        Self {
            id: v.id,
            meta: v.meta.into(),
            summary: v.summary,
            files: v.files.into_iter().map(Into::into).collect(),
        }
    }
}

#[uniffi::export(callback_interface)]
pub trait ImportProgress: Send + Sync {
    fn update(&self, entries_done: u64) -> bool;
}

struct ProgressAdapter(Box<dyn ImportProgress>);
impl morph_core::dictionaries::Progress for ProgressAdapter {
    fn update(&self, entries_done: u64) -> bool {
        self.0.update(entries_done)
    }
}

#[uniffi::export]
pub fn dictionary_catalogue() -> Result<Vec<CatalogueItem>, MorphError> {
    Ok(morph_core::dictionaries::catalogue()?
        .into_iter()
        .map(Into::into)
        .collect())
}

#[uniffi::export]
pub fn dictionary_citation(
    info: DictionaryInfo,
    entry: DictionaryEntry,
    accessed: String,
) -> String {
    let core_info = morph_core::dictionaries::DictionaryInfo {
        id: info.id,
        meta: morph_core::dictionaries::DictionaryMeta {
            title: info.meta.title,
            language: info.meta.language.into(),
            edition: info.meta.edition,
            author: info.meta.author,
            license: info.meta.license,
            url: info.meta.url,
            format: info.meta.format,
        },
        entry_count: info.entry_count,
        size_bytes: info.size_bytes,
        enabled: info.enabled,
    };
    let core_entry = morph_core::dictionaries::DictionaryEntry {
        headword: entry.headword,
        word_class: entry.word_class,
        source_id: entry.source_id,
        blocks: Vec::new(),
    };
    morph_core::dictionaries::citation(&core_info, &core_entry, &accessed)
}

#[derive(uniffi::Object)]
pub struct DictionaryLibrary {
    inner: morph_core::dictionaries::Library,
}

#[uniffi::export]
impl DictionaryLibrary {
    #[uniffi::constructor]
    pub fn open(dir: String) -> Result<Arc<Self>, MorphError> {
        let lib = morph_core::dictionaries::Library::open(Path::new(&dir))?;
        Ok(Arc::new(Self { inner: lib }))
    }

    pub fn damaged(&self) -> Vec<DamagedDictionary> {
        self.inner
            .damaged()
            .into_iter()
            .map(|(file, reason)| DamagedDictionary { file, reason })
            .collect()
    }

    pub fn list(&self) -> Vec<DictionaryInfo> {
        self.inner.list().into_iter().map(Into::into).collect()
    }

    pub fn set_enabled(&self, id: String, on: bool) -> Result<(), MorphError> {
        Ok(self.inner.set_enabled(&id, on)?)
    }

    pub fn set_order(&self, ids: Vec<String>) -> Result<(), MorphError> {
        Ok(self.inner.set_order(&ids)?)
    }

    pub fn remove(&self, id: String) -> Result<(), MorphError> {
        Ok(self.inner.remove(&id)?)
    }

    pub fn inspect(&self, path: String) -> Result<DictPreview, MorphError> {
        Ok(self.inner.inspect(Path::new(&path))?.into())
    }

    pub fn import_file(
        &self,
        path: String,
        language: Option<Language>,
        progress: Box<dyn ImportProgress>,
    ) -> Result<DictionaryInfo, MorphError> {
        let adapter = ProgressAdapter(progress);
        Ok(self
            .inner
            .import(Path::new(&path), language.map(Into::into), &adapter)?
            .into())
    }

    pub fn import_catalogue_item(
        &self,
        item_id: String,
        downloaded_dir: String,
        progress: Box<dyn ImportProgress>,
    ) -> Result<DictionaryInfo, MorphError> {
        let adapter = ProgressAdapter(progress);
        Ok(self
            .inner
            .import_catalogue_item(&item_id, Path::new(&downloaded_dir), &adapter)?
            .into())
    }

    /// Looks up a word across enabled dictionaries using the reading's base form and root.
    pub fn lookup(
        &self,
        parse: CandidateParse,
        surface: String,
    ) -> Result<Vec<DictionaryResult>, MorphError> {
        let terms = morph_core::dictionaries::LookupTerms {
            language: parse.language.into(),
            lemma: parse.lemma,
            lemma_unvocalized: parse.lemma_unvocalized,
            surface,
            root: parse.root,
        };
        Ok(self
            .inner
            .lookup(&terms)?
            .into_iter()
            .map(Into::into)
            .collect())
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

    #[test]
    fn lookup_uses_the_reading_not_the_written_word() {
        let dir = packs_dir();
        if !dir.join("ar.pack").is_dir() {
            return;
        }
        let engine = MorphEngine::open(dir.to_string_lossy().into_owned()).expect("open packs");
        let ar = engine
            .analyze("وبكتابهم".to_string(), Some(Language::Ar), 5)
            .expect("analyze ar");
        let top = ar.parses.first().expect("expected parse").clone();

        let tmp = std::env::temp_dir().join(format!("poppy-uniffi-dict-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let core_lib = morph_core::dictionaries::Library::open(&tmp).unwrap();
        let meta = morph_core::dictionaries::DictionaryMeta {
            title: "BridgeTest".into(),
            language: morph_core::schema::Language::Ar,
            edition: None,
            author: None,
            license: Some("CC0".into()),
            url: None,
            format: "test".into(),
        };
        let entry = morph_core::dictionaries::NewEntry {
            headword: "كتاب".into(),
            variants: vec![],
            root: Some("كتب".into()),
            word_class: Some("n".into()),
            source_id: None,
            score: 0,
            blocks: vec![morph_core::dictionaries::Block {
                kind: morph_core::dictionaries::BlockKind::Sense,
                number: None,
                runs: vec![morph_core::dictionaries::Run::plain("book")],
            }],
        };
        core_lib
            .add(meta, &mut vec![Ok(entry)].into_iter())
            .unwrap();
        drop(core_lib);

        let bridge_lib = DictionaryLibrary::open(tmp.to_string_lossy().into_owned()).unwrap();
        let results = bridge_lib.lookup(top, "وبكتابهم".to_string()).unwrap();
        assert_eq!(results.len(), 1);
        assert_eq!(results[0].entries[0].headword, "كتاب");
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
