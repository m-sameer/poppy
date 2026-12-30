use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Supported target languages (`SPEC.md §3.1`, `§7.1`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    De,
    Ar,
    Fa,
}

impl Language {
    pub fn as_code(self) -> &'static str {
        match self {
            Language::De => "de",
            Language::Ar => "ar",
            Language::Fa => "fa",
        }
    }

    pub fn parse_code(code: &str) -> Option<Self> {
        match code.trim().to_ascii_lowercase().as_str() {
            "de" => Some(Language::De),
            "ar" => Some(Language::Ar),
            "fa" => Some(Language::Fa),
            _ => None,
        }
    }

    pub fn is_rtl(self) -> bool {
        matches!(self, Language::Ar | Language::Fa)
    }

    /// Surface-aware RTL check (kept for API stability; with the current
    /// five-language set the per-language RTL set is static).
    pub fn is_rtl_for_surface(self, _surface: &str) -> bool {
        self.is_rtl()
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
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

    /// Canonical UniMorph POS string (inverse of `parse_str`, `SPEC.md §3.1`).
    pub fn as_str(self) -> &'static str {
        match self {
            PartOfSpeech::Noun => "NOUN",
            PartOfSpeech::Verb => "VERB",
            PartOfSpeech::Adj => "ADJ",
            PartOfSpeech::Adv => "ADV",
            PartOfSpeech::Pron => "PRON",
            PartOfSpeech::Adp => "ADP",
            PartOfSpeech::Conj => "CONJ",
            PartOfSpeech::Part => "PART",
            PartOfSpeech::Det => "DET",
            PartOfSpeech::Num => "NUM",
            PartOfSpeech::Propn => "PROPN",
            PartOfSpeech::Intj => "INTJ",
            PartOfSpeech::Aux => "AUX",
            PartOfSpeech::Unknown => "UNKNOWN",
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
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

/// Structured etymology step derived from Wiktionary templates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtymologyStep {
    pub rel: String,
    pub lang: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub term: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tr: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gloss: Option<String>,
}

/// Offline etymology entry hydrated from `etymologies` table (`schema_version = "1.1.0"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EtymologyEntry {
    pub origin_lang: Option<String>,
    pub summary: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<EtymologyStep>,
}

/// Literary example category (`couplet`, `quote`, `idiom`, `proverb`, `usage`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExampleKind {
    Couplet,
    Quote,
    Idiom,
    Proverb,
    Usage,
}

impl ExampleKind {
    pub fn parse_str(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "couplet" => Self::Couplet,
            "quote" => Self::Quote,
            "idiom" => Self::Idiom,
            "proverb" => Self::Proverb,
            _ => Self::Usage,
        }
    }
}

/// What a medieval Arabic dictionary says about a root (`SPEC.md §5.2`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassicalArticle {
    pub title: String,
    /// Author and year of death.
    pub author: String,
    /// Arabic text; lines are separated by `\n`.
    pub text: String,
}

/// Traditional Arabic morphology of one reading (`SPEC.md §4.2.1`). Terms are Arabic, labels and
/// notes English.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sarf {
    pub facts: Vec<SarfFact>,
    /// The short conjugation (الصرف الصغير) of a verb; singular and broken plurals of a noun.
    pub forms: Vec<SarfForm>,
    /// The long conjugation (الصرف الكبير), fourteen persons; empty for nouns.
    pub persons: Vec<SarfPerson>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SarfFact {
    pub label: String,
    pub term: String,
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SarfForm {
    pub label: String,
    /// The Arabic name of the form, or the measure of a noun.
    pub term: String,
    /// Fully vowelled; several are separated by `،`.
    pub form: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SarfPerson {
    pub person: String,
    pub pronoun: String,
    pub term: String,
    pub past: String,
    pub present: String,
    /// Empty outside the second person.
    pub command: String,
}

/// Offline literary example / couplet / idiom hydrated from `literary_examples` table.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiteraryExample {
    pub kind: ExampleKind,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attribution: Option<String>,
}

/// Sentence span returned by `tokenize::split_sentences`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SentenceSplit {
    pub text: String,
    pub span: TextSpan,
}

/// Word token span returned by `tokenize::tokenize_sentence`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TokenSpan {
    pub index: u32,
    pub surface: String,
    pub span: TextSpan,
    pub script: Script,
}

/// Dependency-syntax attachment for one token (`SPEC.md §Syntactic
/// Analysis`, S1). Present only for tokens in a sentence parsed by a
/// syntax-enabled pack.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TokenSyntax {
    /// 0-based index of the head token within the same sentence; root tokens
    /// point to themselves.
    pub head: u32,
    /// UD relation label (e.g. `nsubj`, `root`).
    pub relation: String,
    /// POS of the chosen morphological parse for this token.
    pub pos: PartOfSpeech,
    /// Score of the chosen morphological parse.
    pub pos_score: f32,
    /// The parser's probability for this head.
    #[serde(default)]
    pub confidence: f32,
    /// The head is a doubtful choice; more than half of such links are wrong.
    #[serde(default)]
    pub uncertain: bool,
    /// What the word is to its head, in a word or two: `object`.
    #[serde(default)]
    pub short_label: String,
    /// The technical label, and where the link comes from.
    #[serde(default)]
    pub source: String,
}

/// An Arabic word written with all its vowels, chosen for its place in the sentence
/// (`SPEC.md §4.5`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Vocalization {
    /// The typed letters with every mark, case or mood ending included.
    pub text: String,
    /// Probability of this form among those known for the word.
    pub confidence: f32,
    /// The choice is doubtful and should be marked as such.
    pub uncertain: bool,
}

/// Analyzed word token within a `SentenceAnalysisResponse`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TokenAnalysis {
    pub index: u32,
    pub surface: String,
    pub normalized_surface: String,
    pub span: TextSpan,
    pub detected_script: Script,
    pub parses: Vec<CandidateParse>,
    /// Punctuation written right after the word.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub after: String,
    /// Dependency syntax (head/relation from the int8 dependency parser).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub syntax: Option<TokenSyntax>,
    /// `None` for other languages and for words with no known vowelled form.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vocalization: Option<Vocalization>,
}

/// What a phrase does in its clause. Decides its colour; its name is in [`Phrase::label`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PhraseRole {
    Subject,
    /// The verb, or what is said of the subject.
    Predicate,
    Object,
    Recipient,
    Detail,
    Connector,
}

/// Neighbouring words that play one part in their clause (`SPEC.md §8.4`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Phrase {
    /// Positions in `SentenceAnalysisResponse::tokens`, both included.
    pub first_token: u32,
    pub last_token: u32,
    pub role: PhraseRole,
    /// Plain name, for Arabic with the traditional term: `Subject (فاعل)`.
    pub label: String,
    /// Word that carries the clause; phrases of one clause share it.
    pub clause: u32,
    /// `Main clause`, or how the clause hangs from another: `Describes Lehrer`.
    pub clause_label: String,
    /// 0 for a main clause, 1 for a clause inside it, and so on.
    pub depth: u32,
}

/// Structural ambiguity configuration in Arabic Determiner Phrases (`arXiv:2610.02529 §2.6, §3.2`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DpAmbiguityType {
    /// Construct state (*iḍāfa*): `[NP N1 [NP N2]] + Modifier`.
    ConstructState,
    /// Coordinated DP: `[DP1 wa/aw DP2] + Modifier`.
    CoordinatedDp,
    /// Competing High/VP vs Low/NP attachment: `[V ... NP] + PP`.
    VpNpAttachment,
}

/// Candidate-conditioned structural ambiguity pair `C(S) = (c_N1, c_N2)` (`arXiv:2610.02529` Eq. 1–3).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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

/// AraBERTv02 WordPiece tensors for `S [SEP] N1: cN1 [SEP] N2: cN2` (`arXiv:2610.02529 §3.7`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArabertEncoding {
    pub input_ids: Vec<i64>,
    pub attention_mask: Vec<i64>,
    pub token_type_ids: Vec<i64>,
    pub formatted_prompt: String,
}

/// Full response for sentence-level morphological analysis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SentenceAnalysisResponse {
    pub text: String,
    pub detected_script: Script,
    pub dominant_language: Option<Language>,
    pub language_candidates: Vec<LanguageScore>,
    pub sentences: Vec<SentenceSplit>,
    pub tokens: Vec<TokenAnalysis>,
    /// Empty when the sentence has no links.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub phrases: Vec<Phrase>,
    /// Generative-informed symbolic Arabic DP syntactic ambiguity candidates (`arXiv:2610.02529`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ambiguity_candidates: Vec<DpAmbiguityCandidate>,
    pub elapsed_us: u64,
}

/// How a reading is supported (`SPEC.md §3.3`). Ordered from strongest to weakest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Evidence {
    /// A dataset lists this surface form under this lemma.
    Attested,
    /// Regular inflection, clitic, or compounding rules applied to a listed lemma.
    Derived,
    /// The word is not listed; the analysis is inferred from its parts.
    Conjectured,
}

/// Internal link from a parse back to its pack row; never serialized.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Origin {
    pub lemma_id: Option<i64>,
    /// Bit `i` refers to entry `i` of `pack_meta.datasets_json`.
    pub source_mask: u32,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub etymology: Option<EtymologyEntry>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub literary_examples: Vec<LiteraryExample>,
    pub evidence: Evidence,
    /// Names of the datasets behind the lemma and form, in pack order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    /// Vocalized form: the analyzed surface for `ar`, the headword for `fa`/`ur`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vocalized: Option<String>,
    /// Romanized headword (`fa`/`ur`), as given by the source.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub translit: Option<String>,
    #[serde(skip)]
    pub origin: Origin,
}

impl CandidateParse {
    /// Empty parse carrying only its language, evidence, and origin. Analyzers fill in
    /// the rest with struct-update syntax.
    pub fn base(language: Language, evidence: Evidence, origin: Origin) -> Self {
        Self {
            rank: 0,
            language,
            score: 0.0,
            lemma: String::new(),
            lemma_unvocalized: None,
            pos: PartOfSpeech::Unknown,
            gloss: String::new(),
            root: None,
            pattern: None,
            morphemes: Vec::new(),
            unimorph_tags: Vec::new(),
            notes: None,
            etymology: None,
            literary_examples: Vec::new(),
            evidence,
            sources: Vec::new(),
            vocalized: None,
            translit: None,
            origin,
        }
    }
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
    #[error("Unsupported or invalid dictionary ({file}): {reason}")]
    DictionaryFormat { file: String, reason: String },
    #[error("Dictionary operation cancelled")]
    Cancelled,
    #[error("Internal engine error: {message}")]
    Internal { message: String },
}
