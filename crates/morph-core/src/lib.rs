//! Poppy pure-Rust offline morphological decomposition engine (`morph-core`).
//!
//! Zero network I/O, zero OS/UI dependencies, zero embedded pack data.

pub mod analyzers;
pub mod bayan;
pub mod dictionaries;
pub mod labels;
mod lstm;
pub mod normalize;
pub mod pack;
pub mod ranker;
pub mod sarf;
pub mod schema;
pub mod script;
pub mod syntax;
pub mod tokenize;
pub mod transducer;
pub mod vocalize;
pub mod vowels;

use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use crate::normalize::{clean_query_token, normalize_for_language, strip_arabic_diacritics};
use crate::pack::LoadedPack;
use crate::ranker::rank_and_dedup;
use crate::schema::{
    AnalysisResponse, CandidateParse, ClassicalArticle, Language, MorphError, MorphemeType,
    PackInfo, PartOfSpeech, Phrase, SentenceAnalysisResponse, SentenceSplit, TextSpan,
    TokenAnalysis, TokenSyntax, Vocalization,
};
use crate::script::{detect_script, rank_languages};
use crate::syntax::features::LexicalFeatures;
use crate::tokenize::{split_sentences, tokenize_sentence};
use crate::vocalize::candidates::{is_fully_marked, with_parses, Candidate};

/// What the parser is told about a word.
#[derive(Debug, Clone)]
pub struct SyntaxInput {
    pub spelling: String,
    pub lexical: LexicalFeatures,
}

/// What one written word gives, before its place in the sentence is considered.
struct WordAnalysis {
    normalized_surface: String,
    parses: Vec<CandidateParse>,
    lexical: LexicalFeatures,
    /// Arabic only.
    forms: Vec<Candidate>,
}

/// Moves the article reading to the front for a word the parser links as one:
/// alone, German `die` ranks as a pronoun ("who") before the article ("the").
fn prefer_determiner(parses: &mut [CandidateParse]) {
    if let Some(at) = parses.iter().position(|p| p.pos == PartOfSpeech::Det) {
        parses[..=at].rotate_right(1);
        for (i, parse) in parses[..=at].iter_mut().enumerate() {
            parse.rank = i as u8 + 1;
        }
    }
}

/// Move the reading behind the chosen vowels to the front, with the case or mood it has here.
fn prefer_vocalized(parses: &mut Vec<CandidateParse>, chosen: &CandidateParse, text: &str) {
    let parts = |p: &CandidateParse| -> Vec<(MorphemeType, String)> {
        p.morphemes
            .iter()
            .map(|m| (m.morpheme_type, m.surface.clone()))
            .collect()
    };
    let same = |p: &CandidateParse| {
        p.language == chosen.language
            && p.lemma == chosen.lemma
            && p.pos == chosen.pos
            && parts(p) == parts(chosen)
    };
    let mut reading = match parses.iter().position(same) {
        Some(at) => parses.remove(at),
        None => chosen.clone(),
    };
    reading.vocalized = Some(text.to_string());
    reading.unimorph_tags.clone_from(&chosen.unimorph_tags);
    reading.pattern.clone_from(&chosen.pattern);
    reading.notes.clone_from(&chosen.notes);
    parses.insert(0, reading);
    for (i, parse) in parses.iter_mut().enumerate() {
        parse.rank = (i + 1).min(u8::MAX as usize) as u8;
    }
}

/// Links the parser gives a lower probability than this are marked as doubtful.
const UNCERTAIN_LINK: f32 = 0.7;
const MAX_THREADS: usize = 4;
/// Below this, starting threads costs more than it saves.
const MIN_WORDS_PER_THREAD: usize = 4;

/// Readings per word that feed the dependency parser.
const SYNTAX_READINGS: u8 = 10;

/// Shared offline morphological engine holding memory-mapped language packs.
pub struct Engine {
    packs: HashMap<Language, LoadedPack>,
    skipped_packs: Vec<String>,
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
        let mut skipped_packs = Vec::new();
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
            let Some(code) = name.strip_suffix(".pack") else {
                continue;
            };
            // Left behind by a version that supported more languages: not a broken pack.
            if Language::parse_code(code).is_none() {
                skipped_packs.push(name.to_string());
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

        skipped_packs.sort();
        Ok(Self {
            packs,
            skipped_packs,
        })
    }

    /// Names of `<lang>.pack` directories ignored because this version does not support `<lang>`.
    pub fn skipped_packs(&self) -> &[String] {
        &self.skipped_packs
    }

    /// Return metadata for all loaded language packs.
    pub fn loaded_packs(&self) -> Vec<PackInfo> {
        let mut infos: Vec<PackInfo> = self.packs.values().map(|p| p.info.clone()).collect();
        infos.sort_by_key(|i| i.language.as_code());
        infos
    }

    /// Medieval dictionary articles on an Arabic root, as given in `CandidateParse::root`.
    /// Fetched on request: they are long and most lookups never open them.
    pub fn classical_articles(&self, root: &str) -> Result<Vec<ClassicalArticle>, MorphError> {
        match self.packs.get(&Language::Ar) {
            Some(pack) => pack.classical_articles(root),
            None => Ok(Vec::new()),
        }
    }

    /// Traditional morphology of an Arabic reading: its dictionary entry (`Origin::lemma_id`),
    /// tags and pattern. `None` when the pack has nothing to say. Fetched on request.
    pub fn sarf(
        &self,
        lemma_id: i64,
        tags: &[String],
        pattern: Option<&str>,
    ) -> Result<Option<schema::Sarf>, MorphError> {
        let Some(pack) = self.packs.get(&Language::Ar) else {
            return Ok(None);
        };
        let entry = pack.sarf_entry(lemma_id)?;
        Ok(entry
            .zip(pack.arabic_tables.as_ref())
            .and_then(|(entry, tables)| sarf::describe(&entry, tables, tags, pattern)))
    }

    /// On-demand inflection paradigm for a German reading, built strictly from attested
    /// `morph_forms` rows in `de.pack/lexicon.db` (declension for nouns/adjectives,
    /// principal parts + 6-person conjugation for verbs).
    pub fn german_paradigm(
        &self,
        lemma_id: i64,
        pos: PartOfSpeech,
    ) -> Result<Option<schema::Sarf>, MorphError> {
        let Some(pack) = self.packs.get(&Language::De) else {
            return Ok(None);
        };
        let Some((lemma, rows)) = pack.morph_forms_for_lemma(lemma_id)? else {
            return Ok(None);
        };
        if rows.is_empty() {
            return Ok(None);
        }

        let has_tag = |tags: &str, needle: &str| tags.split(';').any(|t| t == needle);
        let find_form = |preds: &[&str]| -> Option<String> {
            rows.iter()
                .find(|(_, tags)| preds.iter().all(|p| has_tag(tags, p)))
                .map(|(s, _)| s.clone())
        };

        let mut facts = Vec::new();
        let mut forms = Vec::new();
        let mut persons = Vec::new();

        match pos {
            PartOfSpeech::Verb | PartOfSpeech::Aux => {
                let prt = find_form(&["IND", "PST", "SG", "1"])
                    .or_else(|| find_form(&["IND", "PST", "SG", "3"]));
                let ptcp_pst = find_form(&["V.PTCP", "PST"]);
                let ptcp_prs = find_form(&["V.PTCP", "PRS"]);
                let imp_sg = find_form(&["IMP", "SG", "2"]);
                let imp_pl = find_form(&["IMP", "PL", "2"]);

                let mut principal = vec![lemma.clone()];
                if let Some(p) = &prt {
                    principal.push(p.clone());
                }
                if let Some(p) = &ptcp_pst {
                    principal.push(p.clone());
                }
                if principal.len() > 1 {
                    facts.push(schema::SarfFact {
                        label: "Principal parts".into(),
                        term: principal.join(" · "),
                        note: "Infinitive · Preterite · Past participle".into(),
                    });
                }
                forms.push(schema::SarfForm {
                    label: "Infinitive".into(),
                    term: "NFIN".into(),
                    form: lemma.clone(),
                });
                if let Some(f) = ptcp_prs {
                    forms.push(schema::SarfForm {
                        label: "Present participle".into(),
                        term: "PTCP.PRS".into(),
                        form: f,
                    });
                }
                if let Some(f) = ptcp_pst {
                    forms.push(schema::SarfForm {
                        label: "Past participle".into(),
                        term: "PTCP.PST".into(),
                        form: f,
                    });
                }

                let slots: [(&str, &str, &str, &str, &str); 6] = [
                    ("1st singular", "ich", "1SG", "1", "SG"),
                    ("2nd singular", "du", "2SG", "2", "SG"),
                    ("3rd singular", "er / sie / es", "3SG", "3", "SG"),
                    ("1st plural", "wir", "1PL", "1", "PL"),
                    ("2nd plural", "ihr", "2PL", "2", "PL"),
                    ("3rd plural", "sie / Sie", "3PL", "3", "PL"),
                ];
                for (label, pron, code, p, num) in slots {
                    let prs = find_form(&["IND", "PRS", p, num]).unwrap_or_default();
                    let pst = find_form(&["IND", "PST", p, num]).unwrap_or_default();
                    let cmd = if p == "2" && num == "SG" {
                        imp_sg.clone().unwrap_or_default()
                    } else if p == "2" && num == "PL" {
                        imp_pl.clone().unwrap_or_default()
                    } else {
                        String::new()
                    };
                    if !prs.is_empty() || !pst.is_empty() || !cmd.is_empty() {
                        persons.push(schema::SarfPerson {
                            person: label.into(),
                            pronoun: pron.into(),
                            term: code.into(),
                            past: pst,
                            present: prs,
                            command: cmd,
                        });
                    }
                }
            }
            PartOfSpeech::Noun | PartOfSpeech::Propn => {
                let gender = if rows.iter().any(|(_, t)| has_tag(t, "MASC")) {
                    Some(("Masculine (der)", "MASC"))
                } else if rows.iter().any(|(_, t)| has_tag(t, "FEM")) {
                    Some(("Feminine (die)", "FEM"))
                } else if rows.iter().any(|(_, t)| has_tag(t, "NEUT")) {
                    Some(("Neuter (das)", "NEUT"))
                } else {
                    None
                };
                if let Some((g_label, g_code)) = gender {
                    facts.push(schema::SarfFact {
                        label: "Grammatical gender".into(),
                        term: g_label.into(),
                        note: format!("UniMorph {g_code} noun declension"),
                    });
                }
                let cases: [(&str, &str, &str, &str); 8] = [
                    ("Nominative singular", "NOM.SG", "NOM", "SG"),
                    ("Genitive singular", "GEN.SG", "GEN", "SG"),
                    ("Dative singular", "DAT.SG", "DAT", "SG"),
                    ("Accusative singular", "ACC.SG", "ACC", "SG"),
                    ("Nominative plural", "NOM.PL", "NOM", "PL"),
                    ("Genitive plural", "GEN.PL", "GEN", "PL"),
                    ("Dative plural", "DAT.PL", "DAT", "PL"),
                    ("Accusative plural", "ACC.PL", "ACC", "PL"),
                ];
                for (label, code, case_tag, num_tag) in cases {
                    if let Some(f) = find_form(&[case_tag, num_tag]) {
                        forms.push(schema::SarfForm {
                            label: label.into(),
                            term: code.into(),
                            form: f,
                        });
                    }
                }
            }
            PartOfSpeech::Adj => {
                let cmpr = find_form(&["CMPR"]);
                let sprl = find_form(&["SPRL"]);
                let mut deg = vec![lemma.clone()];
                if let Some(c) = &cmpr {
                    deg.push(c.clone());
                }
                if let Some(s) = &sprl {
                    deg.push(s.clone());
                }
                if deg.len() > 1 {
                    facts.push(schema::SarfFact {
                        label: "Comparison".into(),
                        term: deg.join(" · "),
                        note: "Positive · Comparative · Superlative".into(),
                    });
                }
                let adj_slots: [(&str, &str, &[&str]); 6] = [
                    (
                        "Masculine nominative sg.",
                        "NOM.MASC.SG",
                        &["NOM", "MASC", "SG"],
                    ),
                    (
                        "Feminine nominative sg.",
                        "NOM.FEM.SG",
                        &["NOM", "FEM", "SG"],
                    ),
                    (
                        "Neuter nominative sg.",
                        "NOM.NEUT.SG",
                        &["NOM", "NEUT", "SG"],
                    ),
                    ("Plural nominative", "NOM.PL", &["NOM", "PL"]),
                    ("Comparative", "CMPR", &["CMPR"]),
                    ("Superlative", "SPRL", &["SPRL"]),
                ];
                for (label, code, preds) in adj_slots {
                    if let Some(f) = find_form(preds) {
                        forms.push(schema::SarfForm {
                            label: label.into(),
                            term: code.into(),
                            form: f,
                        });
                    }
                }
            }
            _ => {}
        }

        if facts.is_empty() && forms.is_empty() && persons.is_empty() {
            return Ok(None);
        }
        Ok(Some(schema::Sarf {
            facts,
            forms,
            persons,
        }))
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
        let mut response =
            self.rank_readings(raw_surface, context, language_hint, max_parses, None)?;
        self.attach_details(&mut response.parses);
        response.elapsed_us = start.elapsed().as_micros() as u64;
        Ok(response)
    }

    /// Add etymologies, examples, and source names to the readings that will be shown.
    fn attach_details(&self, parses: &mut [CandidateParse]) {
        self.hydrate_parses_by_language(parses, 2);
        for parse in parses {
            if let Some(pack) = self.packs.get(&parse.language) {
                parse.sources = pack.source_names(parse.origin.source_mask);
            }
        }
    }

    /// Ranked readings without their display details.
    fn rank_readings(
        &self,
        raw_surface: &str,
        context: Option<&str>,
        language_hint: Option<Language>,
        max_parses: u8,
        marked_forms: Option<&mut Vec<Candidate>>,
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
        let mut arabic_forms = Vec::new();
        for &lang in &langs_to_run {
            let Some(pack) = self.packs.get(&lang) else {
                continue;
            };
            let mut lang_parses = match lang {
                Language::De => analyzers::german::analyze(pack, &cleaned, context)?,
                Language::Ar => {
                    let (parses, forms) = vocalize::candidates::readings(pack, &cleaned)?;
                    let first = all_parses.len();
                    arabic_forms = forms;
                    arabic_forms.iter_mut().for_each(|(_, at)| *at += first);
                    all_parses.extend(parses);
                    continue;
                }
                Language::Fa => analyzers::persian::analyze(pack, &cleaned, context)?,
            };
            vowels::apply_final_ezafe(&cleaned, lang, &mut lang_parses);
            vowels::apply_vowel_evidence(&cleaned, lang, &mut lang_parses);
            all_parses.extend(lang_parses);
        }

        let lang_priors: HashMap<Language, f32> = language_candidates
            .iter()
            .map(|ls| (ls.language, ls.score))
            .collect();
        let parses = rank_and_dedup(&all_parses, &lang_priors, limit);
        if let Some(out) = marked_forms {
            *out = with_parses(arabic_forms, all_parses);
        }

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
    /// Leaves out the vowels of Arabic, which take longer than a lookup may.
    pub fn analyze_sentence(
        &self,
        text: &str,
        language_hint: Option<Language>,
        max_parses_per_token: u8,
    ) -> Result<SentenceAnalysisResponse, MorphError> {
        self.read_sentence(text, language_hint, max_parses_per_token, false)
    }

    /// `analyze_sentence`, with Arabic vowelled and its readings and links chosen to match.
    /// Takes about 15 ms for a usual Arabic sentence and up to 100 ms for 128 words, so the
    /// apps call it in the background (`SPEC.md §4.5`).
    pub fn analyze_sentence_with_vowels(
        &self,
        text: &str,
        language_hint: Option<Language>,
        max_parses_per_token: u8,
    ) -> Result<SentenceAnalysisResponse, MorphError> {
        self.read_sentence(text, language_hint, max_parses_per_token, true)
    }

    fn read_sentence(
        &self,
        text: &str,
        language_hint: Option<Language>,
        max_parses_per_token: u8,
        vowels: bool,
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
        let spans: Vec<_> = token_spans.into_iter().take(max_tokens).collect();
        // A word is analyzed once per sentence, however often it occurs.
        let mut distinct: Vec<(&str, Option<Language>)> = Vec::new();
        let mut index_of: HashMap<(&str, Option<Language>), usize> = HashMap::new();
        let word_of: Vec<usize> = spans
            .iter()
            .map(|span| {
                // Only apply sentence-level dominant language if the token shares the same script
                // (allows code-switching inside mixed-script sentences).
                let same_script = span.script == detected_script;
                let hint = language_hint.or(dominant_language.filter(|_| same_script));
                *index_of
                    .entry((span.surface.as_str(), hint))
                    .or_insert_with_key(|word| {
                        distinct.push(*word);
                        distinct.len() - 1
                    })
            })
            .collect();
        let words = self.analyze_words(text, &distinct, dominant_language)?;

        // What stands between a word and the next space, such as a comma.
        let after = |span: &TextSpan| {
            let rest = &text[span.byte_end as usize..];
            let end = rest
                .find(|c: char| c.is_whitespace() || c.is_alphanumeric())
                .unwrap_or(rest.len());
            rest[..end].to_string()
        };
        let mut tokens: Vec<TokenAnalysis> = spans
            .iter()
            .zip(&word_of)
            .map(|(span, at)| TokenAnalysis {
                after: after(&span.span),
                index: span.index,
                surface: span.surface.clone(),
                normalized_surface: words[*at].normalized_surface.clone(),
                span: span.span,
                detected_script: span.script,
                parses: words[*at].parses.clone(),
                syntax: None,
                vocalization: None,
            })
            .collect();

        let lexical: Vec<LexicalFeatures> = word_of.iter().map(|at| words[*at].lexical).collect();
        let forms: Vec<&[Candidate]> = word_of.iter().map(|at| &words[*at].forms[..]).collect();
        let options = vowels.then_some(&forms[..]);
        let inputs = self.syntax_inputs(text, &mut tokens, &lexical, options, dominant_language);
        let ambiguity_candidates = if dominant_language == Some(Language::Ar) {
            syntax::arabic_dp::extract_candidates(text, &tokens, &forms, &sentences)
        } else {
            Vec::new()
        };
        for token in &mut tokens {
            token.parses.truncate(limit);
            self.attach_details(&mut token.parses);
        }
        let phrases = self.attach_syntax(&mut tokens, &inputs, &sentences, dominant_language);

        Ok(SentenceAnalysisResponse {
            text: text.to_string(),
            detected_script,
            dominant_language,
            language_candidates,
            sentences,
            tokens,
            phrases,
            ambiguity_candidates,
            elapsed_us: start.elapsed().as_micros() as u64,
        })
    }

    /// Analyze the distinct words of a sentence, spread over a few threads when there are many.
    fn analyze_words(
        &self,
        text: &str,
        words: &[(&str, Option<Language>)],
        dominant_language: Option<Language>,
    ) -> Result<Vec<WordAnalysis>, MorphError> {
        let analyze = |(surface, hint): &(&str, Option<Language>)| {
            let mut forms = Vec::new();
            let ranked = self.rank_readings(
                surface,
                Some(text),
                *hint,
                SYNTAX_READINGS,
                Some(&mut forms),
            )?;
            Ok(WordAnalysis {
                // Syntax uses every reading, so arcs do not depend on how many are shown.
                lexical: dominant_language.map_or_else(LexicalFeatures::default, |lang| {
                    LexicalFeatures::from_parses(&ranked.parses, lang)
                }),
                normalized_surface: ranked.normalized_surface,
                parses: ranked.parses,
                forms,
            })
        };
        let threads = std::thread::available_parallelism().map_or(1, usize::from);
        let share = words.len().div_ceil(threads.min(MAX_THREADS));
        if share <= MIN_WORDS_PER_THREAD {
            return words.iter().map(analyze).collect();
        }
        // Words differ a lot in cost, so each thread takes the next one when it is free.
        let next = AtomicUsize::new(0);
        let work = || {
            let mut done = Vec::with_capacity(share);
            loop {
                let i = next.fetch_add(1, Ordering::Relaxed);
                let Some(word) = words.get(i) else { break };
                done.push((i, analyze(word)?));
            }
            Ok::<_, MorphError>(done)
        };
        std::thread::scope(|scope| {
            let workers: Vec<_> = (0..words.len().div_ceil(share))
                .map(|_| scope.spawn(work))
                .collect();
            let mut out = Vec::with_capacity(words.len());
            for worker in workers {
                out.extend(worker.join().map_err(|_| MorphError::Internal {
                    message: "word analysis thread panicked".to_string(),
                })??);
            }
            out.sort_unstable_by_key(|(i, _)| *i);
            Ok(out.into_iter().map(|(_, analysis)| analysis).collect())
        })
    }

    /// Parser inputs for an already tokenized sentence, exactly as `analyze_sentence_with_vowels`
    /// computes them. Used to build training data.
    pub fn syntax_features(
        &self,
        words: &[&str],
        language: Language,
    ) -> Result<Vec<SyntaxInput>, MorphError> {
        let text = words.join(" ");
        let queries: Vec<_> = words.iter().map(|w| (*w, Some(language))).collect();
        let analyzed = self.analyze_words(&text, &queries, Some(language))?;
        let mut start = 0;
        let mut tokens: Vec<TokenAnalysis> = words
            .iter()
            .zip(&analyzed)
            .enumerate()
            .map(|(i, (word, analysis))| {
                let span = TextSpan::from_byte_range(&text, start, start + word.len());
                start += word.len() + 1;
                TokenAnalysis {
                    index: i as u32,
                    surface: word.to_string(),
                    normalized_surface: analysis.normalized_surface.clone(),
                    span,
                    detected_script: detect_script(word),
                    parses: analysis.parses.clone(),
                    after: String::new(),
                    syntax: None,
                    vocalization: None,
                }
            })
            .collect();
        let lexical: Vec<LexicalFeatures> = analyzed.iter().map(|w| w.lexical).collect();
        let forms: Vec<&[Candidate]> = analyzed.iter().map(|w| &w.forms[..]).collect();
        Ok(self.syntax_inputs(&text, &mut tokens, &lexical, Some(&forms), Some(language)))
    }

    /// Vowel the words if the text is Arabic and `forms` are given, and return what the parser
    /// sees of each word.
    fn syntax_inputs(
        &self,
        text: &str,
        tokens: &mut [TokenAnalysis],
        lexical: &[LexicalFeatures],
        forms: Option<&[&[Candidate]]>,
        language: Option<Language>,
    ) -> Vec<SyntaxInput> {
        if language != Some(Language::Ar) {
            let inputs = tokens.iter().zip(lexical);
            return inputs
                .map(|(token, lexical)| SyntaxInput {
                    spelling: token.surface.clone(),
                    lexical: *lexical,
                })
                .collect();
        }
        let spellings = self.attach_vocalization(text, tokens, forms);
        tokens
            .iter()
            .zip(lexical)
            .zip(spellings)
            .map(|((token, lexical), spelling)| SyntaxInput {
                spelling,
                lexical: lexical.with_chosen(token.parses.first()),
            })
            .collect()
    }

    /// Write out the vowels of every Arabic word, and put the reading they stand for first.
    /// Returns each word without vowels, in today's spelling.
    fn attach_vocalization(
        &self,
        text: &str,
        tokens: &mut [TokenAnalysis],
        options: Option<&[&[Candidate]]>,
    ) -> Vec<String> {
        let plain = |text: &str| strip_arabic_diacritics(text).replace('ٱ', "ا");
        let model = self.packs.get(&Language::Ar).map(|p| p.vocalizer.as_ref());
        let (Some(model), Some(options)) = (model.flatten(), options) else {
            return tokens.iter().map(|t| plain(&t.surface)).collect();
        };
        let mut end = 0usize;
        let words: Vec<vocalize::model::Word> = tokens
            .iter()
            .zip(options)
            .map(|(t, candidates)| {
                let gap = text.get(end..t.span.byte_start as usize).unwrap_or("");
                end = t.span.byte_end as usize;
                vocalize::model::Word {
                    surface: &t.surface,
                    gap,
                    candidates,
                }
            })
            .collect();
        let tail = text.get(end..).unwrap_or("");
        let choices = model.choose(&words, tail);
        let spellings = tokens
            .iter()
            .zip(&choices)
            .map(|(t, choice)| plain(choice.as_ref().map_or(&t.surface, |c| &c.marked)))
            .collect();
        // In a text its editor vowelled, a mark left off was left off on purpose.
        let edited = 2 * tokens
            .iter()
            .filter(|t| is_fully_marked(&t.surface))
            .count()
            > tokens.len();
        for i in 0..tokens.len() {
            let Some(choice) = &choices[i] else {
                continue;
            };
            let next = choices.get(i + 1).and_then(Option::as_ref);
            // The writer's own vowels and spelling are never changed.
            let surface = &tokens[i].surface;
            let own_vowels =
                is_fully_marked(surface) || (edited && vowels::has_vowel_marks(surface));
            let text = match next {
                _ if own_vowels || plain(&choice.marked) != plain(surface) => surface.clone(),
                Some(next) => vocalize::candidates::join_to_wasla(&choice.marked, &next.marked),
                None => choice.marked.clone(),
            };
            if let Some(candidate) = choice.candidate.map(|c| &options[i][c]) {
                // Where the dictionary has no such form, the reading keeps its own vowels.
                let reading = if choice.marked == candidate.marked {
                    &text
                } else {
                    &candidate.marked
                };
                prefer_vocalized(&mut tokens[i].parses, &candidate.parse, reading);
            }
            tokens[i].vocalization = Some(Vocalization {
                text,
                confidence: if own_vowels { 1.0 } else { choice.confidence },
                uncertain: choice.uncertain && !own_vowels,
            });
        }
        spellings
    }

    /// Attach dependency syntax (S1) to the tokens of each sentence whose
    /// dominant language has a syntax component. Sentences need >= 2 tokens;
    /// sentences longer than the model cap are parsed for their first
    /// `seq_len_cap` tokens. Tokens without a parse degrade gracefully
    /// (surface char n-grams carry the load). A model with a scope leaves other texts alone.
    fn attach_syntax(
        &self,
        tokens: &mut [TokenAnalysis],
        inputs: &[SyntaxInput],
        sentences: &[SentenceSplit],
        dominant: Option<Language>,
    ) -> Vec<Phrase> {
        let mut phrases = Vec::new();
        let model = dominant
            .and_then(|lang| self.packs.get(&lang))
            .and_then(|pack| pack.syntax.as_ref());
        let Some(model) = model else {
            return phrases;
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
                .map(|&ti| crate::syntax::model::TokenFeatures {
                    surface: &inputs[ti].spelling,
                    lexical: inputs[ti].lexical,
                })
                .collect();
            let words: Vec<&str> = feats.iter().map(|f| f.surface).collect();
            if model.scope.as_ref().is_some_and(|s| !s.covers(&words)) {
                continue;
            }
            let parse = model.parse_sentence(&feats);
            for k in 0..cap {
                let ti = idxs[k];
                // Root (head == 0) points at the token itself; otherwise the
                // 1-based head position becomes a 0-based sentence index.
                let head = match parse[k].head {
                    0 => k as u32,
                    h => (h - 1) as u32,
                };
                if parse[k].relation == "det" {
                    prefer_determiner(&mut tokens[ti].parses);
                }
                let (pos, pos_score) = tokens[ti]
                    .parses
                    .first()
                    .map_or((PartOfSpeech::Unknown, 0.0f32), |p| (p.pos, p.score));
                tokens[ti].syntax = Some(TokenSyntax {
                    head,
                    relation: parse[k].relation.clone(),
                    pos,
                    pos_score,
                    confidence: parse[k].confidence,
                    uncertain: parse[k].confidence < UNCERTAIN_LINK,
                    short_label: labels::short_relation_label(&parse[k].relation),
                    source: labels::link_source(
                        &parse[k].relation,
                        parse[k].confidence,
                        &model.source,
                    ),
                });
            }
            phrases.extend(syntax::phrases::phrases(tokens, &idxs[..cap]));
        }
        phrases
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
