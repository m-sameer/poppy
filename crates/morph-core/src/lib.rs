//! Poppy pure-Rust offline morphological decomposition engine (`morph-core`).
//!
//! Zero network I/O, zero OS/UI dependencies, zero embedded pack data.

pub mod analyzers;
pub mod normalize;
pub mod pack;
pub mod ranker;
pub mod schema;
pub mod script;
pub mod syntax;
pub mod tokenize;
pub mod transducer;

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::time::Instant;

use crate::normalize::{clean_query_token, normalize_for_language};
use crate::pack::LoadedPack;
use crate::ranker::rank_and_dedup;
use crate::schema::{
    AnalysisResponse, CandidateParse, Language, MorphError, PackInfo, PartOfSpeech,
    SentenceAnalysisResponse, SentenceSplit, TokenAnalysis, TokenSyntax,
};
use crate::script::{detect_script, rank_languages};
use crate::tokenize::{split_sentences, tokenize_sentence};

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
                Language::He => analyzers::hebrew::analyze(pack, &cleaned, context)?,
                Language::Hi => analyzers::hindi::analyze(pack, &cleaned, context)?,
                Language::Sd => analyzers::sindhi::analyze(pack, &cleaned, context)?,
                Language::Az => analyzers::azerbaijani::analyze(pack, &cleaned, context)?,
                Language::Pa => analyzers::punjabi::analyze(pack, &cleaned, context)?,
                Language::Bn => analyzers::bengali::analyze(pack, &cleaned, context)?,
                Language::Tr => analyzers::turkish::analyze(pack, &cleaned, context)?,
            };
            all_parses.extend(lang_parses);
        }

        let lang_priors: HashMap<Language, f32> = language_candidates
            .iter()
            .map(|ls| (ls.language, ls.score))
            .collect();
        let mut parses = rank_and_dedup(all_parses, &lang_priors, limit);
        self.hydrate_parses_by_language(&mut parses, 2);

        Ok(AnalysisResponse {
            query_surface: raw_surface.to_string(),
            normalized_surface,
            detected_script,
            language_candidates,
            parses,
            elapsed_us: start.elapsed().as_micros() as u64,
        })
    }

    /// Analyze a full sentence (or multi-sentence passage) into selectable word tokens
    /// with context-aware morphological parses, etymologies, and literary examples.
    pub fn analyze_sentence(
        &self,
        text: &str,
        language_hint: Option<Language>,
        max_parses_per_token: u8,
    ) -> Result<SentenceAnalysisResponse, MorphError> {
        let start = Instant::now();
        let detected_script = detect_script(text);
        let sentences = split_sentences(text);
        let token_spans = tokenize_sentence(text, language_hint);

        let language_candidates = rank_languages(
            text,
            Some(text),
            detected_script,
            language_hint,
            &self.packs,
        );
        let dominant_language = language_candidates.first().map(|ls| ls.language);

        let limit = (max_parses_per_token as usize).clamp(1, 10);
        let max_tokens = 128usize;
        let mut tokens = Vec::with_capacity(token_spans.len().min(max_tokens));

        for span in token_spans.into_iter().take(max_tokens) {
            // Only apply sentence-level dominant language if the token shares the same script
            // (allows code-switching inside mixed-script sentences).
            let per_token_hint = language_hint.or_else(|| {
                let dom = dominant_language?;
                if span.script == detected_script {
                    Some(dom)
                } else {
                    None
                }
            });
            let analysis = self.analyze_internal(
                &span.surface,
                Some(text),
                Some(span.span.utf16_start),
                per_token_hint,
                limit as u8,
            )?;
            tokens.push(TokenAnalysis {
                index: span.index,
                surface: span.surface,
                normalized_surface: analysis.normalized_surface,
                span: span.span,
                detected_script: span.script,
                parses: analysis.parses,
                syntax: None,
            });
        }

        self.attach_syntax(&mut tokens, &sentences, dominant_language);

        Ok(SentenceAnalysisResponse {
            text: text.to_string(),
            detected_script,
            dominant_language,
            language_candidates,
            sentences,
            tokens,
            elapsed_us: start.elapsed().as_micros() as u64,
        })
    }

    /// Attach dependency syntax (S1) to the tokens of each sentence whose
    /// dominant language has a syntax component. Sentences need >= 2 tokens;
    /// sentences longer than the model cap are parsed for their first
    /// `seq_len_cap` tokens. Tokens without a parse degrade gracefully
    /// (surface char n-grams carry the load).
    fn attach_syntax(
        &self,
        tokens: &mut [TokenAnalysis],
        sentences: &[SentenceSplit],
        dominant: Option<Language>,
    ) {
        let Some(lang) = dominant else {
            return;
        };
        let Some(pack) = self.packs.get(&lang) else {
            return;
        };
        let Some(model) = &pack.syntax else {
            return;
        };

        for sent in sentences {
            let idxs: Vec<usize> = tokens
                .iter()
                .enumerate()
                .filter(|(_, t)| {
                    t.span.utf16_start >= sent.span.utf16_start
                        && t.span.utf16_start < sent.span.utf16_end
                })
                .map(|(i, _)| i)
                .collect();
            if idxs.len() < 2 {
                continue;
            }
            let cap = idxs.len().min(model.seq_len_cap);
            let feats: Vec<crate::syntax::model::TokenFeatures> = idxs
                .iter()
                .take(cap)
                .map(|&ti| {
                    let top = tokens[ti]
                        .parses
                        .iter()
                        .find(|p| p.language == lang)
                        .or_else(|| tokens[ti].parses.first());
                    crate::syntax::model::TokenFeatures {
                        surface: &tokens[ti].surface,
                        upos: top.and_then(|p| crate::syntax::features::upos_for_pos(p.pos)),
                        tags: top.map(|p| p.unimorph_tags.as_slice()).unwrap_or(&[]),
                    }
                })
                .collect();
            let parse = model.parse_sentence(&feats);
            for k in 0..cap {
                let ti = idxs[k];
                // Root (head == 0) points at the token itself; otherwise the
                // 1-based head position becomes a 0-based sentence index.
                let head = match parse[k].head {
                    0 => k as u32,
                    h => (h - 1) as u32,
                };
                let (pos, pos_score) = tokens[ti]
                    .parses
                    .first()
                    .map_or((PartOfSpeech::Unknown, 0.0f32), |p| (p.pos, p.score));
                tokens[ti].syntax = Some(TokenSyntax {
                    head,
                    relation: parse[k].relation.clone(),
                    pos,
                    pos_score,
                });
            }
        }
    }

    fn hydrate_parses_by_language(&self, parses: &mut [CandidateParse], max_examples: usize) {
        // Hydrate in place via filtered iterators — no per-parse clones.
        let mut langs: Vec<Language> = Vec::new();
        for parse in parses.iter() {
            if !langs.contains(&parse.language) {
                langs.push(parse.language);
            }
        }
        for lang in langs {
            let Some(pack) = self.packs.get(&lang) else {
                continue;
            };
            if !pack.has_etymologies && !pack.has_literary_examples {
                continue;
            }
            pack.hydrate_parses(
                parses.iter_mut().filter(|p| p.language == lang),
                max_examples,
            );
        }
    }
}
