use serde::{Deserialize, Serialize};

use crate::normalize::normalize_for_language;
use crate::schema::Language;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunStyle {
    Plain,
    Italic,
    Bold,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Run {
    pub text: String,
    pub style: RunStyle,
    /// True when the run is in the dictionary's studied language (wrapped in FSI/PDI by UI).
    pub studied: bool,
}

impl Run {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            style: RunStyle::Plain,
            studied: false,
        }
    }

    pub fn styled(text: impl Into<String>, style: RunStyle, studied: bool) -> Self {
        Self {
            text: text.into(),
            style,
            studied,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BlockKind {
    Sense,
    Example,
    Note,
    Text,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Block {
    pub kind: BlockKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub number: Option<String>,
    pub runs: Vec<Run>,
}

impl Block {
    pub fn plain_text(&self) -> String {
        let mut out = String::new();
        for run in &self.runs {
            out.push_str(&run.text);
        }
        out.split_whitespace().collect::<Vec<_>>().join(" ")
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEntry {
    pub headword: String,
    pub variants: Vec<String>,
    pub root: Option<String>,
    pub word_class: Option<String>,
    pub source_id: Option<String>,
    pub score: i64,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictionaryMeta {
    pub title: String,
    pub language: Language,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub edition: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub license: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    pub format: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictionaryInfo {
    pub id: String,
    pub meta: DictionaryMeta,
    pub entry_count: u64,
    pub size_bytes: u64,
    pub enabled: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictionaryEntry {
    pub headword: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub word_class: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source_id: Option<String>,
    pub blocks: Vec<Block>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictionaryResult {
    pub dictionary: DictionaryInfo,
    pub preview: String,
    pub entries: Vec<DictionaryEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LookupTerms {
    pub language: Language,
    pub lemma: String,
    pub lemma_unvocalized: Option<String>,
    pub surface: String,
    pub root: Option<String>,
}

/// Deterministic normalized lookup key for a word in `language`:
/// `normalize_for_language`, ZWNJ removed, lowercased for `de`, whitespace collapsed.
pub fn lookup_key(text: &str, language: Language) -> String {
    let mut norm = normalize_for_language(text, language).replace('\u{200C}', "");
    if language == Language::De {
        norm = norm.to_lowercase();
    }
    norm.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Normalize a root key (strips hyphens, spaces, and Arabic/Persian diacritics).
pub(crate) fn root_lookup_key(root: &str, language: Language) -> String {
    let cleaned: String = root
        .chars()
        .filter(|c| !matches!(c, '-' | '‐' | '‑' | '–' | '—' | ' ' | '√'))
        .collect();
    lookup_key(&cleaned, language)
}

/// Deterministic dictionary ID from title and language code.
pub(crate) fn make_dictionary_id(title: &str, language: Language) -> String {
    let raw = format!("{}-{}", title.to_lowercase(), language.as_code());
    let mut out = String::with_capacity(raw.len());
    let mut last_dash = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    while out.ends_with('-') {
        out.pop();
    }
    if out.is_empty() {
        format!("dict-{}", language.as_code())
    } else {
        out
    }
}

/// One-line preview: text of the first `Sense` block (else the first block),
/// truncated at a word boundary to 90 characters plus `…`.
pub(crate) fn make_preview(entries: &[DictionaryEntry]) -> String {
    let Some(first) = entries.first() else {
        return String::new();
    };
    let block = first
        .blocks
        .iter()
        .find(|b| b.kind == BlockKind::Sense)
        .or_else(|| first.blocks.first());
    let Some(block) = block else {
        return String::new();
    };
    let text = block.plain_text();
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= 90 {
        return text;
    }
    let slice: String = chars[..90].iter().collect();
    let cut = slice
        .rfind(char::is_whitespace)
        .filter(|&i| i >= 40)
        .unwrap_or(slice.len());
    format!("{}…", slice[..cut].trim_end())
}

/// Standard scholarly citation for a dictionary entry.
/// Missing optional parts are omitted along with their surrounding punctuation.
pub fn citation(info: &DictionaryInfo, entry: &DictionaryEntry, accessed: &str) -> String {
    let mut parts: Vec<String> = Vec::new();
    parts.push(format!("“{}”", entry.headword));
    parts.push(info.meta.title.clone());

    match (&info.meta.edition, &info.meta.author) {
        (Some(ed), Some(au)) if !ed.is_empty() && !au.is_empty() => {
            parts.push(format!("ed. {ed} ({au})"));
        }
        (Some(ed), _) if !ed.is_empty() => parts.push(format!("ed. {ed}")),
        (_, Some(au)) if !au.is_empty() => parts.push(au.clone()),
        _ => {}
    }

    if let Some(sid) = &entry.source_id {
        if !sid.is_empty() {
            parts.push(format!("entry {sid}"));
        }
    }
    if let Some(lic) = &info.meta.license {
        if !lic.is_empty() {
            parts.push(lic.clone());
        }
    }
    if let Some(url) = &info.meta.url {
        if !url.is_empty() {
            parts.push(url.clone());
        }
    }
    if !accessed.is_empty() {
        parts.push(format!("accessed {accessed}"));
    }
    format!("{}.", parts.join(", "))
}
