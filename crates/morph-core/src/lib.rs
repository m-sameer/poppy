//! Poppy pure-Rust offline morphological decomposition engine (`morph-core`).
//!
//! Zero network I/O, zero OS/UI dependencies, zero embedded pack data.

pub mod analyzers;
pub mod normalize;
pub mod pack;
pub mod ranker;
pub mod schema;
pub mod script;
pub mod transducer;

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::normalize::{clean_query_token, normalize_for_language};
use crate::pack::LoadedPack;
use crate::ranker::rank_and_dedup;
use crate::schema::{AnalysisResponse, CandidateParse, Language, MorphError, PackInfo};
use crate::script::{detect_script, rank_languages};

/// Shared offline morphological engine holding memory-mapped language packs.
pub struct Engine {
    packs: HashMap<Language, LoadedPack>,
}

impl Engine {
    /// Open all valid `<lang>.pack/` directories found inside `packs_dir`.
    pub fn open<P: AsRef<Path>>(packs_dir: P) -> Result<Self, MorphError> {
        let root = packs_dir.as_ref();
        if !root.is_dir() {
            return Err(MorphError::PackNotFound {
                path: root.display().to_string(),
            });
        }

        let mut packs = HashMap::new();
        let entries = fs::read_dir(root).map_err(|e| MorphError::Internal {
            message: format!("failed reading packs directory {}: {e}", root.display()),
        })?;

        for entry in entries.flatten() {
            let path = entry.path();
            if !path.is_dir() {
                continue;
            }
            let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
                continue;
            };
            if !name.ends_with(".pack") {
                continue;
            }
            let loaded = LoadedPack::open(&path)?;
            packs.insert(loaded.info.language, loaded);
        }

        if packs.is_empty() {
            return Err(MorphError::PackNotFound {
                path: format!("{} (no *.pack directories found)", root.display()),
            });
        }

        Ok(Self { packs })
    }

    /// Return metadata for all loaded language packs.
    pub fn loaded_packs(&self) -> Vec<PackInfo> {
        let mut infos: Vec<PackInfo> = self.packs.values().map(|p| p.info.clone()).collect();
        infos.sort_by_key(|i| i.language.as_code());
        infos
    }

    /// Analyze a surface token without surrounding sentence context.
    pub fn analyze(
        &self,
        surface: &str,
        language_hint: Option<Language>,
        max_parses: u8,
    ) -> Result<AnalysisResponse, MorphError> {
        self.analyze_internal(surface, None, None, language_hint, max_parses)
    }

    /// Analyze a surface token with its surrounding sentence context.
    pub fn analyze_with_context(
        &self,
        surface: &str,
        context_sentence: &str,
        cursor_utf16_offset: Option<u32>,
        language_hint: Option<Language>,
        max_parses: u8,
    ) -> Result<AnalysisResponse, MorphError> {
        let ctx = if context_sentence.trim().is_empty() {
            None
        } else {
            Some(context_sentence)
        };
        self.analyze_internal(surface, ctx, cursor_utf16_offset, language_hint, max_parses)
    }

    fn analyze_internal(
        &self,
        raw_surface: &str,
        context: Option<&str>,
        _cursor_utf16_offset: Option<u32>,
        language_hint: Option<Language>,
        max_parses: u8,
    ) -> Result<AnalysisResponse, MorphError> {
        let start = Instant::now();
        let cleaned = clean_query_token(raw_surface);
        let detected_script = detect_script(&cleaned);
        let language_candidates = rank_languages(
            &cleaned,
            context,
            detected_script,
            language_hint,
            &self.packs,
        );

        let limit = if max_parses == 0 {
            10usize
        } else {
            max_parses as usize
        };

        if cleaned.is_empty() || language_candidates.is_empty() {
            return Ok(AnalysisResponse {
                query_surface: raw_surface.to_string(),
                normalized_surface: cleaned,
                detected_script,
                language_candidates,
                parses: Vec::new(),
                elapsed_us: start.elapsed().as_micros() as u64,
            });
        }

        // Per SPEC.md §6.3: if top language exceeds runner-up by >= 0.25, run only top language;
        // otherwise run top-2 (or all close) candidates and interleave.
        let mut langs_to_run = vec![language_candidates[0].language];
        if language_candidates.len() > 1 {
            let top_score = language_candidates[0].score;
            for cand in &language_candidates[1..] {
                if top_score - cand.score < 0.25 {
                    langs_to_run.push(cand.language);
                }
            }
        }

        let primary_lang = langs_to_run[0];
        let normalized_surface = normalize_for_language(&cleaned, primary_lang);

        let mut all_parses: Vec<CandidateParse> = Vec::new();
        for &lang in &langs_to_run {
            let Some(pack) = self.packs.get(&lang) else {
                continue;
            };
            let lang_parses = match lang {
                Language::De => analyzers::german::analyze(pack, &cleaned, context)?,
                Language::En => analyzers::english::analyze(pack, &cleaned, context)?,
                Language::Ar => analyzers::arabic::analyze(pack, &cleaned, context)?,
                Language::Fa => analyzers::persian::analyze(pack, &cleaned, context)?,
                Language::Ur => analyzers::urdu::analyze(pack, &cleaned, context)?,
            };
            all_parses.extend(lang_parses);
        }

        let lang_priors: HashMap<Language, f32> = language_candidates
            .iter()
            .map(|ls| (ls.language, ls.score))
            .collect();
        let parses = rank_and_dedup(all_parses, &lang_priors, limit);

        Ok(AnalysisResponse {
            query_surface: raw_surface.to_string(),
            normalized_surface,
            detected_script,
            language_candidates,
            parses,
            elapsed_us: start.elapsed().as_micros() as u64,
        })
    }
}
