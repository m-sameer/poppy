use std::collections::HashMap;
use std::fs::{self, File};
use std::io::Read;
use std::path::Path;
use std::sync::{Mutex, MutexGuard};

use flate2::read::ZlibDecoder;
use fst::Map;
use memmap2::Mmap;
use rusqlite::{Connection, OpenFlags, OptionalExtension};
use serde::{Deserialize, Deserializer};

use crate::schema::{
    CandidateParse, ClassicalArticle, EtymologyEntry, EtymologyStep, Evidence, ExampleKind,
    Language, LiteraryExample, MorphError, Origin, PackInfo, PartOfSpeech,
};

pub const EXPECTED_SCHEMA_VERSION: &str = "1.2.0";
/// Older schemas that still load; their rows simply carry no provenance.
const LEGACY_SCHEMA_VERSIONS: &[&str] = &["1.0.0", "1.1.0"];

/// Lemma and its attested `(surface_norm, unimorph_tags)` rows from `morph_forms`.
pub type LemmaForms = (String, Vec<(String, String)>);

#[derive(Debug, Clone)]
pub struct LemmaRow {
    pub id: i64,
    pub lemma: String,
    pub lemma_unvocalized: Option<String>,
    pub pos: PartOfSpeech,
    pub gloss: String,
    pub root: Option<String>,
    pub pattern: Option<String>,
    pub log_freq: f32,
    pub vocalized: Option<String>,
    pub translit: Option<String>,
    pub source_mask: u32,
}

#[derive(Debug, Clone)]
pub struct MorphFormRow {
    pub id: i64,
    pub surface_norm: String,
    pub lemma_id: i64,
    pub lemma: String,
    pub lemma_unvocalized: Option<String>,
    pub pos: PartOfSpeech,
    pub gloss: String,
    pub root: Option<String>,
    pub pattern: Option<String>,
    pub log_freq: f32,
    pub unimorph_tags: String,
    pub morphemes_json: String,
    pub score_prior: f32,
    pub vocalized: Option<String>,
    pub translit: Option<String>,
    /// Datasets behind the lemma or this form.
    pub source_mask: u32,
}

#[derive(Debug, Clone)]
pub struct RawMorphemeJson {
    pub mtype: String,
    pub surface: String,
    pub citation: Option<String>,
    pub gloss: String,
}

/// Accepts the object encoding and the compact array encoding of schema 1.2.0
/// (`[code, surface]` or `[code, surface, gloss]`, `SPEC.md §5.2`).
impl<'de> Deserialize<'de> for RawMorphemeJson {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Encoded {
            Object {
                #[serde(rename = "type")]
                mtype: String,
                surface: String,
                #[serde(default)]
                citation: Option<String>,
                #[serde(default)]
                gloss: String,
            },
            WithGloss(String, String, String),
            WithoutGloss(String, String),
        }
        let (code, surface, citation, gloss) = match Encoded::deserialize(deserializer)? {
            Encoded::Object {
                mtype,
                surface,
                citation,
                gloss,
            } => (mtype, surface, citation, gloss),
            Encoded::WithGloss(code, surface, gloss) => (code, surface, None, gloss),
            Encoded::WithoutGloss(code, surface) => (code, surface, None, String::new()),
        };
        let mtype = match code.as_str() {
            "S" => "Stem".to_string(),
            "P" => "Prefix".to_string(),
            "X" => "Suffix".to_string(),
            _ => code,
        };
        Ok(Self {
            mtype,
            surface,
            citation,
            gloss,
        })
    }
}

impl MorphFormRow {
    pub fn origin(&self) -> Origin {
        Origin {
            lemma_id: Some(self.lemma_id),
            source_mask: self.source_mask,
        }
    }

    /// Stored segmentation of this form; empty when the pack stores none.
    pub fn stored_morphemes(&self) -> Result<Vec<RawMorphemeJson>, MorphError> {
        if self.morphemes_json.is_empty() || self.morphemes_json == "[]" {
            return Ok(Vec::new());
        }
        let mut morphemes: Vec<RawMorphemeJson> = serde_json::from_str(&self.morphemes_json)
            .map_err(|e| MorphError::Internal {
                message: format!("invalid morphemes_json for '{}': {e}", self.surface_norm),
            })?;
        for morpheme in &mut morphemes {
            // Compact rows omit a stem gloss that just repeats the lemma's short gloss.
            if morpheme.gloss.is_empty() && morpheme.mtype == "Stem" {
                let clause = self.gloss.split([',', ';']).next().unwrap_or("").trim();
                morpheme.gloss = if clause.is_empty() {
                    self.lemma.clone()
                } else {
                    clause.chars().take(32).collect()
                };
            }
        }
        Ok(morphemes)
    }

    pub fn parse_base(&self, language: Language, evidence: Evidence) -> CandidateParse {
        CandidateParse {
            vocalized: self.vocalized.clone(),
            translit: self.translit.clone(),
            ..CandidateParse::base(language, evidence, self.origin())
        }
    }
}

impl ArabicStemRow {
    pub fn origin(&self) -> Origin {
        Origin {
            lemma_id: Some(self.lemma_id),
            source_mask: self.source_mask,
        }
    }
}

impl LemmaRow {
    pub fn origin(&self) -> Origin {
        Origin {
            lemma_id: Some(self.id),
            source_mask: self.source_mask,
        }
    }

    pub fn parse_base(&self, language: Language, evidence: Evidence) -> CandidateParse {
        CandidateParse {
            vocalized: self.vocalized.clone(),
            translit: self.translit.clone(),
            ..CandidateParse::base(language, evidence, self.origin())
        }
    }
}

#[derive(Debug, Clone)]
pub struct ArabicAffixRow {
    pub surface_norm: String,
    pub vocalized: String,
    pub cat_id: usize,
    pub morphemes: Vec<RawMorphemeJson>,
    pub unimorph_tags: Vec<String>,
    pub score_prior: f32,
}

#[derive(Debug, Clone)]
pub struct ArabicStemRow {
    pub surface_norm: String,
    pub vocalized: String,
    pub lemma_id: i64,
    pub lemma: String,
    pub lemma_unvocalized: Option<String>,
    pub pos: PartOfSpeech,
    pub gloss: String,
    pub root: Option<String>,
    pub lemma_pattern: Option<String>,
    pub log_freq: f32,
    pub cat_id: usize,
    pub stem_pattern: Option<String>,
    pub unimorph_tags: String,
    pub is_broken_plural: bool,
    pub score_prior: f32,
    pub source_mask: u32,
}

#[derive(Debug, Clone)]
pub struct MweRow {
    pub combined_lemma: String,
    pub gloss: String,
    pub pos: PartOfSpeech,
}

/// Compact LSB-first 2D compatibility bitset (`AB`, `BC`, or `AC`).
#[derive(Debug, Clone)]
pub struct CompatBitset {
    pub rows: usize,
    pub cols: usize,
    pub bits: Vec<u8>,
}

impl CompatBitset {
    #[inline]
    pub fn is_compatible(&self, row: usize, col: usize) -> bool {
        if row >= self.rows || col >= self.cols {
            return false;
        }
        let idx = row * self.cols + col;
        let byte_idx = idx >> 3;
        let bit_mask = 1u8 << (idx & 7);
        self.bits.get(byte_idx).is_some_and(|b| (b & bit_mask) != 0)
    }
}

/// In-memory Arabic affix lookup maps and O(1) compatibility matrices.
#[derive(Debug)]
pub struct ArabicTables {
    pub prefixes: HashMap<String, Vec<ArabicAffixRow>>,
    pub suffixes: HashMap<String, Vec<ArabicAffixRow>>,
    pub max_prefix_chars: usize,
    pub max_suffix_chars: usize,
    pub compat_ab: CompatBitset,
    pub compat_bc: CompatBitset,
    pub compat_ac: CompatBitset,
}

/// One dictionary entry with what `crate::sarf` needs to know about it.
#[derive(Debug, Clone)]
pub struct SarfEntry {
    pub lemma: String,
    pub pos: PartOfSpeech,
    pub root: Option<String>,
    pub pattern: Option<String>,
    pub stems: Vec<SarfStem>,
    /// `a~u`: middle vowel of a basic verb in the past and in the present.
    pub vowels: Option<String>,
    pub masdars: Vec<String>,
    pub active: Vec<String>,
    pub passive: Vec<String>,
    /// For a noun or adjective: `masdar`, `active` or `passive` with the verb it comes from, or
    /// `elative`, which has no verb.
    pub derived_from: Vec<(String, Option<String>)>,
}

#[derive(Debug, Clone)]
pub struct SarfStem {
    pub vocalized: String,
    pub cat_id: usize,
    pub pattern: Option<String>,
    pub tags: Vec<String>,
    pub broken_plural: bool,
}

/// Hydration memoization caps (clear-all-on-overflow; packs are immutable
/// at runtime, so cached resolutions never go stale).
const LEMMA_ID_CACHE_CAP: usize = 8192;
const ETYMOLOGY_CACHE_CAP: usize = 4096;
const EXAMPLES_CACHE_CAP: usize = 4096;

type LemmaIdCache = HashMap<(String, Option<String>), Option<i64>>;
type EtymologyCache = HashMap<i64, Option<EtymologyEntry>>;
type ExamplesCache = HashMap<(i64, u64), Vec<LiteraryExample>>;

/// A loaded offline language pack (`packs/<lang>.pack/`).
pub struct LoadedPack {
    pub info: PackInfo,
    /// One read-only connection per analysis thread, so that lookups never wait on each other.
    conns: Vec<Mutex<Connection>>,
    /// Persistent (across queries) hydration memo caches. Without these,
    /// every parse paid a `lemmas` table scan (only `lemma_unvocalized`
    /// is indexed in shipped packs) plus an unindexed `etymologies`
    /// scan — the v0.2.0 latency regression on ambiguous queries.
    lemma_id_cache: Mutex<LemmaIdCache>,
    etymology_cache: Mutex<EtymologyCache>,
    examples_cache: Mutex<ExamplesCache>,
    surface_fst: Map<Mmap>,
    stems_fst: Map<Mmap>,
    charsplit_fst: Option<Map<Mmap>>,
    pub arabic_tables: Option<ArabicTables>,
    pub has_etymologies: bool,
    pub has_literary_examples: bool,
    has_classical: bool,
    has_sarf: bool,
    /// The schema 1.2.0 columns `vocalized`, `translit` and `source_mask` exist.
    has_provenance: bool,
    dataset_names: Vec<String>,
    /// Optional int8 dependency parser (`syntax.bin`, S1). Loaded at pack
    /// open; a corrupt component fails the pack load (never a lookup).
    pub syntax: Option<crate::syntax::model::SyntaxModel>,
    /// Optional Arabic vowelling model (`vocalize.bin`), with the same load rules.
    pub vocalizer: Option<crate::vocalize::model::VocalizeModel>,
}

impl LoadedPack {
    pub fn open(pack_dir: &Path) -> Result<Self, MorphError> {
        let dir_str = pack_dir.display().to_string();
        if !pack_dir.is_dir() {
            return Err(MorphError::PackNotFound { path: dir_str });
        }

        let db_path = pack_dir.join("lexicon.db");
        if !db_path.is_file() {
            return Err(MorphError::InvalidPack {
                lang: dir_str,
                reason: "missing lexicon.db".to_string(),
            });
        }

        // Open read-only SQLite with immutable=1 and 64 MB mmap per SPEC.md §5.1.
        let uri = format!("file:{}?immutable=1", db_path.display());
        let connect = || {
            let conn = Connection::open_with_flags(
                &uri,
                OpenFlags::SQLITE_OPEN_READ_ONLY
                    | OpenFlags::SQLITE_OPEN_URI
                    | OpenFlags::SQLITE_OPEN_NO_MUTEX,
            )
            .map_err(|e| MorphError::InvalidPack {
                lang: dir_str.clone(),
                reason: format!("failed to open lexicon.db: {e}"),
            })?;
            conn.execute_batch(
                "PRAGMA mmap_size = 67108864; PRAGMA temp_store = MEMORY; PRAGMA cache_size = -16000;",
            )
            .map_err(|e| MorphError::InvalidPack {
                lang: dir_str.clone(),
                reason: format!("failed to configure SQLite pragmas: {e}"),
            })?;
            Ok(conn)
        };
        let conn = connect()?;

        // Read pack_meta and validate schema_version.
        let meta = read_pack_meta(&conn).map_err(|e| MorphError::InvalidPack {
            lang: dir_str.clone(),
            reason: format!("failed reading pack_meta: {e}"),
        })?;

        let lang_code = meta.get("lang").ok_or_else(|| MorphError::InvalidPack {
            lang: dir_str.clone(),
            reason: "pack_meta missing 'lang'".to_string(),
        })?;
        let language = Language::parse_code(lang_code).ok_or_else(|| MorphError::InvalidPack {
            lang: lang_code.clone(),
            reason: format!("unsupported language code: {lang_code}"),
        })?;

        let schema_version = meta
            .get("schema_version")
            .ok_or_else(|| MorphError::InvalidPack {
                lang: lang_code.clone(),
                reason: "pack_meta missing 'schema_version'".to_string(),
            })?;
        if schema_version != EXPECTED_SCHEMA_VERSION
            && !LEGACY_SCHEMA_VERSIONS.contains(&schema_version.as_str())
        {
            return Err(MorphError::SchemaMismatch {
                expected: EXPECTED_SCHEMA_VERSION.to_string(),
                found: schema_version.clone(),
            });
        }

        let pack_version = meta
            .get("pack_version")
            .cloned()
            .unwrap_or_else(|| "0.1.0".to_string());
        let licenses_summary =
            meta.get("licenses_summary")
                .cloned()
                .ok_or_else(|| MorphError::InvalidPack {
                    lang: lang_code.clone(),
                    reason: "pack_meta missing 'licenses_summary'".to_string(),
                })?;

        let dataset_names =
            read_dataset_names(&meta).map_err(|reason| MorphError::InvalidPack {
                lang: lang_code.clone(),
                reason,
            })?;

        let surface_fst = mmap_fst(&pack_dir.join("surface.fst"), lang_code)?;
        let stems_fst = mmap_fst(&pack_dir.join("stems.fst"), lang_code)?;

        let charsplit_path = pack_dir.join("charsplit.fst");
        let charsplit_fst = if charsplit_path.is_file() {
            Some(mmap_fst(&charsplit_path, lang_code)?)
        } else {
            None
        };

        let arabic_tables = if language == Language::Ar {
            Some(load_arabic_tables(&conn, lang_code)?)
        } else {
            None
        };

        let has_etymologies = table_exists(&conn, "etymologies");
        let has_literary_examples = table_exists(&conn, "literary_examples");
        let has_classical = table_exists(&conn, "classical_articles");
        let has_sarf = table_exists(&conn, "sarf_verbs");

        // Optional int8 dependency parser (S1). A present-but-corrupt
        // component fails the pack load; a missing one simply disables syntax.
        let syntax_path = pack_dir.join("syntax.bin");
        let syntax = if syntax_path.is_file() {
            let bin = crate::syntax::format::SyntaxBin::load(&syntax_path, lang_code)?;
            if bin.lang != *lang_code {
                return Err(MorphError::InvalidPack {
                    lang: lang_code.clone(),
                    reason: format!("syntax.bin lang '{}' != pack lang '{lang_code}'", bin.lang),
                });
            }
            let invalid = |reason| MorphError::InvalidPack {
                lang: lang_code.clone(),
                reason,
            };
            let mut model = crate::syntax::model::SyntaxModel::from_bin(bin).map_err(invalid)?;
            if let Some(json) = meta.get("syntax") {
                model.source = syntax_source(json).map_err(invalid)?;
            }
            Some(model)
        } else {
            None
        };

        let vocalize_path = pack_dir.join("vocalize.bin");
        let vocalizer = if vocalize_path.is_file() {
            Some(crate::vocalize::model::VocalizeModel::load(&vocalize_path)?)
        } else {
            None
        };

        let size_bytes = compute_dir_size(pack_dir);
        let info = PackInfo {
            language,
            pack_version,
            schema_version: schema_version.clone(),
            size_bytes,
            licenses_summary,
        };

        Ok(Self {
            info,
            conns: std::iter::once(Ok(conn))
                .chain(std::iter::repeat_with(connect))
                .take(crate::MAX_THREADS)
                .map(|c| c.map(Mutex::new))
                .collect::<Result<_, MorphError>>()?,
            lemma_id_cache: Mutex::new(HashMap::new()),
            etymology_cache: Mutex::new(HashMap::new()),
            examples_cache: Mutex::new(HashMap::new()),
            surface_fst,
            stems_fst,
            charsplit_fst,
            arabic_tables,
            has_etymologies,
            has_literary_examples,
            has_classical,
            has_sarf,
            has_provenance: schema_version == EXPECTED_SCHEMA_VERSION,
            dataset_names,
            syntax,
            vocalizer,
        })
    }

    /// Names of the datasets set in `mask`, in pack order.
    pub fn source_names(&self, mask: u32) -> Vec<String> {
        self.dataset_names
            .iter()
            .enumerate()
            .filter(|(bit, _)| mask.checked_shr(*bit as u32).unwrap_or(0) & 1 == 1)
            .map(|(_, name)| name.clone())
            .collect()
    }

    #[inline]
    pub fn surface_contains(&self, surface_norm: &str) -> bool {
        self.surface_fst.contains_key(surface_norm)
    }

    #[inline]
    pub fn stem_lookup(&self, stem: &str) -> Option<u64> {
        self.stems_fst.get(stem)
    }

    #[inline]
    pub fn charsplit_score(&self, key: &str) -> Option<u64> {
        self.charsplit_fst.as_ref().and_then(|m| m.get(key))
    }

    /// Hydrate `etymology` and `literary_examples` for the given parses
    /// (callers pass only surviving top-`k` parses).
    ///
    /// Acquires the SQLite mutex once for the entire batch to keep latency
    /// well under `< 20 ms` p99. Lemma-id / etymology / example resolutions
    /// are memoized on the pack (packs are immutable), so repeated lemmas
    /// across parses — and across queries — never re-scan or re-inflate.
    pub fn hydrate_parses<'a>(
        &self,
        parses: impl Iterator<Item = &'a mut CandidateParse>,
        max_examples: usize,
    ) {
        if !self.has_etymologies && !self.has_literary_examples {
            return;
        }
        let Ok(conn) = self.conn() else {
            return;
        };

        for parse in parses {
            // The row the analyzer read is exact; spelling alone cannot tell homographs apart.
            let Some(lid) = parse.origin.lemma_id.or_else(|| {
                self.lemma_id_cached(&conn, &parse.lemma, parse.lemma_unvocalized.as_deref())
            }) else {
                continue;
            };

            if self.has_etymologies && parse.etymology.is_none() {
                parse.etymology = self.etymology_cached(&conn, lid);
            }
            if self.has_literary_examples && parse.literary_examples.is_empty() && max_examples > 0
            {
                parse.literary_examples = self.examples_cached(&conn, lid, max_examples);
            }
        }
    }

    fn lemma_id_cached(
        &self,
        conn: &Connection,
        lemma: &str,
        lemma_unvocalized: Option<&str>,
    ) -> Option<i64> {
        let key = (lemma.to_string(), lemma_unvocalized.map(str::to_string));
        if let Ok(cache) = self.lemma_id_cache.lock() {
            if let Some(resolved) = cache.get(&key) {
                return *resolved;
            }
        }
        let resolved = find_lemma_id(conn, lemma, lemma_unvocalized);
        if let Ok(mut cache) = self.lemma_id_cache.lock() {
            if cache.len() >= LEMMA_ID_CACHE_CAP {
                cache.clear();
            }
            cache.insert(key, resolved);
        }
        resolved
    }

    fn etymology_cached(&self, conn: &Connection, lemma_id: i64) -> Option<EtymologyEntry> {
        if let Ok(cache) = self.etymology_cache.lock() {
            if let Some(resolved) = cache.get(&lemma_id) {
                return resolved.clone();
            }
        }
        let resolved = query_etymology(conn, lemma_id);
        if let Ok(mut cache) = self.etymology_cache.lock() {
            if cache.len() >= ETYMOLOGY_CACHE_CAP {
                cache.clear();
            }
            cache.insert(lemma_id, resolved.clone());
        }
        resolved
    }

    fn examples_cached(
        &self,
        conn: &Connection,
        lemma_id: i64,
        max_examples: usize,
    ) -> Vec<LiteraryExample> {
        let key = (lemma_id, max_examples as u64);
        if let Ok(cache) = self.examples_cache.lock() {
            if let Some(resolved) = cache.get(&key) {
                return resolved.clone();
            }
        }
        let resolved = query_literary_examples(conn, lemma_id, max_examples);
        if let Ok(mut cache) = self.examples_cache.lock() {
            if cache.len() >= EXAMPLES_CACHE_CAP {
                cache.clear();
            }
            cache.insert(key, resolved.clone());
        }
        resolved
    }

    /// Medieval dictionary articles on `root` (`ك-ت-ب`), in pack order.
    pub fn classical_articles(&self, root: &str) -> Result<Vec<ClassicalArticle>, MorphError> {
        if !self.has_classical {
            return Ok(Vec::new());
        }
        let failed = |e: rusqlite::Error| MorphError::Internal {
            message: format!("classical_articles lookup failed for '{root}': {e}"),
        };
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare_cached(
                "SELECT a.title, a.author, a.text_z FROM classical_roots r \
                 JOIN classical_articles a ON a.id = r.article_id \
                 WHERE r.root = ?1 ORDER BY a.id",
            )
            .map_err(failed)?;
        let rows = stmt
            .query_map([root], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, Vec<u8>>(2)?,
                ))
            })
            .map_err(failed)?;
        rows.map(|row| {
            let (title, author, text_z) = row.map_err(failed)?;
            let text = inflate_zlib(&text_z).ok_or_else(|| MorphError::Internal {
                message: format!("corrupt article on '{root}' in {title}"),
            })?;
            Ok(ClassicalArticle {
                title,
                author,
                text,
            })
        })
        .collect()
    }

    /// All attested inflected forms for a lemma from `morph_forms` (used for on-demand
    /// inflection paradigms such as German noun declension, verb conjugation, and adjective comparison).
    pub fn morph_forms_for_lemma(&self, lemma_id: i64) -> Result<Option<LemmaForms>, MorphError> {
        let failed = |e: rusqlite::Error| MorphError::Internal {
            message: format!("paradigm lookup failed for lemma {lemma_id}: {e}"),
        };
        let conn = self.conn()?;
        let lemma: Option<String> = conn
            .query_row(
                "SELECT lemma FROM lemmas WHERE id = ?1",
                [lemma_id],
                |row| row.get(0),
            )
            .optional()
            .map_err(failed)?;
        let Some(lemma) = lemma else {
            return Ok(None);
        };
        let mut stmt = conn
            .prepare("SELECT surface_norm, unimorph_tags FROM morph_forms WHERE lemma_id = ?1")
            .map_err(failed)?;
        let rows = stmt
            .query_map([lemma_id], |row| {
                Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
            })
            .map_err(failed)?
            .collect::<Result<Vec<_>, _>>()
            .map_err(failed)?;
        Ok(Some((lemma, rows)))
    }

    /// The entry behind a reading, or `None` for packs made before 0.4.0. Reads every stem row,
    /// so it is fetched only when a reader opens a word.
    pub fn sarf_entry(&self, lemma_id: i64) -> Result<Option<SarfEntry>, MorphError> {
        if !self.has_sarf {
            return Ok(None);
        }
        let failed = |e: rusqlite::Error| MorphError::Internal {
            message: format!("sarf lookup failed for lemma {lemma_id}: {e}"),
        };
        let list = |text: String| -> Vec<String> {
            let forms = text.split('،').filter(|f| !f.is_empty());
            forms.map(str::to_string).collect()
        };
        let conn = self.conn()?;
        let entry = conn
            .query_row(
                "SELECT l.lemma, l.pos, l.root, l.pattern, v.vowels, v.masdars, v.active, v.passive \
                 FROM lemmas l LEFT JOIN sarf_verbs v ON v.lemma_id = l.id WHERE l.id = ?1",
                [lemma_id],
                |row| {
                    let forms = |i| {
                        let text = row.get::<_, Option<String>>(i)?;
                        Ok::<_, rusqlite::Error>(list(text.unwrap_or_default()))
                    };
                    Ok(SarfEntry {
                        lemma: row.get(0)?,
                        pos: PartOfSpeech::parse_str(row.get_ref(1)?.as_str()?),
                        root: row.get(2)?,
                        pattern: row.get(3)?,
                        stems: Vec::new(),
                        vowels: row.get(4)?,
                        masdars: forms(5)?,
                        active: forms(6)?,
                        passive: forms(7)?,
                        derived_from: Vec::new(),
                    })
                },
            )
            .optional()
            .map_err(failed)?;
        let Some(mut entry) = entry else {
            return Ok(None);
        };
        let mut stems = conn
            .prepare_cached(
                "SELECT vocalized, cat_id, pattern, unimorph_tags, is_broken_plural \
                 FROM arabic_stems WHERE lemma_id = ?1 ORDER BY id",
            )
            .map_err(failed)?;
        entry.stems = stems
            .query_map([lemma_id], |row| {
                let tags: String = row.get(3)?;
                Ok(SarfStem {
                    vocalized: row.get(0)?,
                    cat_id: row.get::<_, i64>(1)? as usize,
                    pattern: row.get(2)?,
                    tags: tags.split(';').map(str::to_string).collect(),
                    broken_plural: row.get(4)?,
                })
            })
            .and_then(Iterator::collect)
            .map_err(failed)?;
        // A word that fits several verbs is shown under the two most frequent.
        let mut verbs = conn
            .prepare_cached(
                "SELECT d.kind, l.lemma FROM sarf_derived d LEFT JOIN lemmas l ON l.id = d.verb_id \
                 WHERE d.lemma_id = ?1 ORDER BY l.log_freq DESC, l.id LIMIT 2",
            )
            .map_err(failed)?;
        entry.derived_from = verbs
            .query_map([lemma_id], |row| Ok((row.get(0)?, row.get(1)?)))
            .and_then(Iterator::collect)
            .map_err(failed)?;
        Ok(Some(entry))
    }

    pub fn lookup_lemma_by_id(&self, id: i64) -> Result<Option<LemmaRow>, MorphError> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare_cached(if self.has_provenance {
                "SELECT id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq, \
                            vocalized, translit, source_mask \
                     FROM lemmas WHERE id = ?1"
            } else {
                "SELECT id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq, \
                            NULL, NULL, 0 \
                     FROM lemmas WHERE id = ?1"
            })
            .map_err(|e| MorphError::Internal {
                message: format!("SQLite prepare failed: {e}"),
            })?;
        let mut rows = stmt.query([id]).map_err(|e| MorphError::Internal {
            message: format!("SQLite query failed: {e}"),
        })?;
        if let Some(row) = rows.next().map_err(|e| MorphError::Internal {
            message: format!("SQLite row fetch failed: {e}"),
        })? {
            let pos_str: String = row.get(3).map_err(|e| MorphError::Internal {
                message: format!("SQLite column error: {e}"),
            })?;
            Ok(Some(LemmaRow {
                id: row.get(0).unwrap_or(id),
                lemma: row.get(1).unwrap_or_default(),
                lemma_unvocalized: row.get(2).unwrap_or(None),
                pos: PartOfSpeech::parse_str(&pos_str),
                gloss: row.get(4).unwrap_or_default(),
                root: row.get(5).unwrap_or(None),
                pattern: row.get(6).unwrap_or(None),
                log_freq: row.get::<_, f64>(7).unwrap_or(-10.0) as f32,
                vocalized: row.get(8).unwrap_or(None),
                translit: row.get(9).unwrap_or(None),
                source_mask: row.get(10).unwrap_or(0),
            }))
        } else {
            Ok(None)
        }
    }

    /// Look up a lemma by primary key, erroring if the id is missing (`SPEC.md §5.1`).
    pub fn get_lemma(&self, id: i64) -> Result<LemmaRow, MorphError> {
        self.lookup_lemma_by_id(id)?
            .ok_or_else(|| MorphError::Internal {
                message: format!("lemma id {id} not found in lemmas table"),
            })
    }

    pub fn lookup_morph_forms(&self, surface_norm: &str) -> Result<Vec<MorphFormRow>, MorphError> {
        if !self.surface_contains(surface_norm) {
            return Ok(Vec::new());
        }
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare_cached(if self.has_provenance {
                "SELECT mf.id, mf.surface_norm, mf.lemma_id, l.lemma, l.lemma_unvocalized, \
                            l.pos, l.gloss, l.root, l.pattern, l.log_freq, \
                            mf.unimorph_tags, mf.morphemes_json, mf.score_prior, \
                            l.vocalized, l.translit, l.source_mask | mf.source_mask \
                     FROM morph_forms mf \
                     JOIN lemmas l ON l.id = mf.lemma_id \
                     WHERE mf.surface_norm = ?1"
            } else {
                "SELECT mf.id, mf.surface_norm, mf.lemma_id, l.lemma, l.lemma_unvocalized, \
                            l.pos, l.gloss, l.root, l.pattern, l.log_freq, \
                            mf.unimorph_tags, mf.morphemes_json, mf.score_prior, \
                            NULL, NULL, 0 \
                     FROM morph_forms mf \
                     JOIN lemmas l ON l.id = mf.lemma_id \
                     WHERE mf.surface_norm = ?1"
            })
            .map_err(|e| MorphError::Internal {
                message: format!("SQLite prepare failed: {e}"),
            })?;
        let rows = stmt
            .query_map([surface_norm], |row| {
                let pos_str: String = row.get(5)?;
                Ok(MorphFormRow {
                    id: row.get(0)?,
                    surface_norm: row.get(1)?,
                    lemma_id: row.get(2)?,
                    lemma: row.get(3)?,
                    lemma_unvocalized: row.get(4)?,
                    pos: PartOfSpeech::parse_str(&pos_str),
                    gloss: row.get(6)?,
                    root: row.get(7)?,
                    pattern: row.get(8)?,
                    log_freq: row.get::<_, f64>(9)? as f32,
                    unimorph_tags: row.get(10)?,
                    morphemes_json: row.get(11)?,
                    score_prior: row.get::<_, f64>(12)? as f32,
                    vocalized: row.get(13)?,
                    translit: row.get(14)?,
                    source_mask: row.get(15)?,
                })
            })
            .map_err(|e| MorphError::Internal {
                message: format!("SQLite query failed: {e}"),
            })?;

        let mut out = Vec::new();
        for item in rows {
            out.push(item.map_err(|e| MorphError::Internal {
                message: format!("SQLite row error: {e}"),
            })?);
        }
        Ok(out)
    }

    /// A connection no other thread is using, or the first one when all are busy.
    fn conn(&self) -> Result<MutexGuard<'_, Connection>, MorphError> {
        self.conns
            .iter()
            .find_map(|c| c.try_lock().ok())
            .map_or_else(|| self.conns[0].lock(), Ok)
            .map_err(|_| MorphError::Internal {
                message: "SQLite mutex poisoned".to_string(),
            })
    }

    /// Stems written `surface_norm` whose compatibility class `wanted` accepts.
    pub fn lookup_arabic_stems(
        &self,
        surface_norm: &str,
        wanted: impl Fn(usize) -> bool,
    ) -> Result<Vec<ArabicStemRow>, MorphError> {
        if !self.stems_fst.contains_key(surface_norm) {
            return Ok(Vec::new());
        }
        let conn = self.conn()?;
        let failed = |e: rusqlite::Error| MorphError::Internal {
            message: format!("SQLite stem lookup failed: {e}"),
        };
        let mut stems = conn
            .prepare_cached(
                "SELECT cat_id, vocalized, lemma_id, pattern, unimorph_tags, is_broken_plural, \
                        score_prior \
                 FROM arabic_stems WHERE surface_norm = ?1",
            )
            .map_err(failed)?;
        // Most stems fail `wanted` and many share a lemma, so lemmas are fetched on their own.
        let mut lemmas = conn
            .prepare_cached(if self.has_provenance {
                "SELECT lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq, source_mask \
                 FROM lemmas WHERE id = ?1"
            } else {
                "SELECT lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq, 0 \
                 FROM lemmas WHERE id = ?1"
            })
            .map_err(failed)?;
        let mut out: Vec<ArabicStemRow> = Vec::new();
        let mut rows = stems.query([surface_norm]).map_err(failed)?;
        while let Some(row) = rows.next().map_err(failed)? {
            let cat_id = row.get::<_, i64>(0).map_err(failed)? as usize;
            if !wanted(cat_id) {
                continue;
            }
            let lemma_id: i64 = row.get(2).map_err(failed)?;
            let mut stem = match out.iter().find(|s| s.lemma_id == lemma_id) {
                Some(known) => known.clone(),
                None => {
                    let read = |l: &rusqlite::Row| {
                        Ok(ArabicStemRow {
                            surface_norm: surface_norm.to_string(),
                            lemma_id,
                            lemma: l.get(0)?,
                            lemma_unvocalized: l.get(1)?,
                            pos: PartOfSpeech::parse_str(l.get_ref(2)?.as_str()?),
                            gloss: l.get(3)?,
                            root: l.get(4)?,
                            lemma_pattern: l.get(5)?,
                            log_freq: l.get::<_, f64>(6)? as f32,
                            source_mask: l.get(7)?,
                            vocalized: String::new(),
                            cat_id,
                            stem_pattern: None,
                            unimorph_tags: String::new(),
                            is_broken_plural: false,
                            score_prior: 0.0,
                        })
                    };
                    match lemmas.query_row([lemma_id], read) {
                        Ok(stem) => stem,
                        // As with the join this replaces, a stem without a lemma is no reading.
                        Err(rusqlite::Error::QueryReturnedNoRows) => continue,
                        Err(e) => return Err(failed(e)),
                    }
                }
            };
            stem.cat_id = cat_id;
            stem.vocalized = row.get(1).map_err(failed)?;
            stem.stem_pattern = row.get(3).map_err(failed)?;
            stem.unimorph_tags = row.get(4).map_err(failed)?;
            stem.is_broken_plural = row.get::<_, i64>(5).map_err(failed)? != 0;
            stem.score_prior = row.get::<_, f64>(6).map_err(failed)? as f32;
            out.push(stem);
        }
        Ok(out)
    }

    /// Whether any light-verb phrase starts with this word; most words start none.
    pub fn starts_mwe(&self, head_norm: &str) -> Result<bool, MorphError> {
        let failed = |e: rusqlite::Error| MorphError::Internal {
            message: format!("SQLite query failed: {e}"),
        };
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare_cached("SELECT 1 FROM mwe_patterns WHERE head_norm = ?1 LIMIT 1")
            .map_err(failed)?;
        stmt.exists([head_norm]).map_err(failed)
    }

    pub fn lookup_mwe(
        &self,
        head_norm: &str,
        partner_lemma: &str,
    ) -> Result<Option<MweRow>, MorphError> {
        let conn = self.conn()?;
        let mut stmt = conn
            .prepare_cached(
                "SELECT combined_lemma, gloss, pos FROM mwe_patterns \
                 WHERE head_norm = ?1 AND partner_lemma = ?2 LIMIT 1",
            )
            .map_err(|e| MorphError::Internal {
                message: format!("SQLite prepare failed: {e}"),
            })?;
        let mut rows =
            stmt.query([head_norm, partner_lemma])
                .map_err(|e| MorphError::Internal {
                    message: format!("SQLite query failed: {e}"),
                })?;
        if let Some(row) = rows.next().map_err(|e| MorphError::Internal {
            message: format!("SQLite row fetch failed: {e}"),
        })? {
            let pos_str: String = row.get(2).unwrap_or_default();
            Ok(Some(MweRow {
                combined_lemma: row.get(0).unwrap_or_default(),
                gloss: row.get(1).unwrap_or_default(),
                pos: PartOfSpeech::parse_str(&pos_str),
            }))
        } else {
            Ok(None)
        }
    }
}

/// One line on the parser from `pack_meta.syntax`, for readers who want to know.
fn syntax_source(json: &str) -> Result<String, String> {
    #[derive(serde::Deserialize)]
    struct Meta {
        dataset: String,
        uas_dev: f64,
    }
    let meta: Meta =
        serde_json::from_str(json).map_err(|e| format!("pack_meta.syntax is not valid: {e}"))?;
    let dataset = meta.dataset.split(" (").next().unwrap_or(&meta.dataset);
    Ok(format!(
        "Trained on {dataset}; finds the right head for {:.0}% of words.",
        meta.uas_dev
    ))
}

fn read_pack_meta(conn: &Connection) -> Result<HashMap<String, String>, rusqlite::Error> {
    let mut stmt = conn.prepare("SELECT key, value FROM pack_meta")?;
    let rows = stmt.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
    })?;
    let mut map = HashMap::new();
    for item in rows {
        let (k, v) = item?;
        map.insert(k, v);
    }
    Ok(map)
}

fn read_dataset_names(meta: &HashMap<String, String>) -> Result<Vec<String>, String> {
    #[derive(Deserialize)]
    struct Dataset {
        #[serde(default)]
        id: String,
        #[serde(default)]
        name: String,
    }
    let raw = meta
        .get("datasets_json")
        .ok_or("pack_meta missing 'datasets_json'")?;
    let datasets: Vec<Dataset> =
        serde_json::from_str(raw).map_err(|e| format!("invalid datasets_json: {e}"))?;
    Ok(datasets
        .into_iter()
        .map(|d| if d.name.is_empty() { d.id } else { d.name })
        .collect())
}

fn mmap_fst(path: &Path, lang_code: &str) -> Result<Map<Mmap>, MorphError> {
    let file = File::open(path).map_err(|e| MorphError::InvalidPack {
        lang: lang_code.to_string(),
        reason: format!("missing {}: {e}", path.display()),
    })?;
    // SAFETY: Language pack .fst files are read-only immutable build artifacts.
    let mmap = unsafe {
        Mmap::map(&file).map_err(|e| MorphError::InvalidPack {
            lang: lang_code.to_string(),
            reason: format!("mmap failed for {}: {e}", path.display()),
        })?
    };
    Map::new(mmap).map_err(|e| MorphError::InvalidPack {
        lang: lang_code.to_string(),
        reason: format!("invalid BurntSushi FST {}: {e}", path.display()),
    })
}

fn load_arabic_tables(conn: &Connection, lang_code: &str) -> Result<ArabicTables, MorphError> {
    let mut prefixes: HashMap<String, Vec<ArabicAffixRow>> = HashMap::new();
    let mut suffixes: HashMap<String, Vec<ArabicAffixRow>> = HashMap::new();
    let mut max_prefix_chars = 0usize;
    let mut max_suffix_chars = 0usize;

    {
        let mut stmt = conn
            .prepare(
                "SELECT kind, surface_norm, vocalized, cat_id, morphemes_json, unimorph_tags, score_prior \
                 FROM arabic_affixes",
            )
            .map_err(|e| MorphError::InvalidPack {
                lang: lang_code.to_string(),
                reason: format!("failed querying arabic_affixes: {e}"),
            })?;
        let rows = stmt
            .query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, i64>(3)? as usize,
                    row.get::<_, String>(4)?,
                    row.get::<_, String>(5)?,
                    row.get::<_, f64>(6)? as f32,
                ))
            })
            .map_err(|e| MorphError::InvalidPack {
                lang: lang_code.to_string(),
                reason: format!("failed iterating arabic_affixes: {e}"),
            })?;

        for item in rows {
            let (kind, surface_norm, vocalized, cat_id, morph_json, tags_str, score_prior) =
                item.map_err(|e| MorphError::InvalidPack {
                    lang: lang_code.to_string(),
                    reason: format!("arabic_affixes row decode error: {e}"),
                })?;

            let morphemes: Vec<RawMorphemeJson> =
                serde_json::from_str(&morph_json).map_err(|e| MorphError::InvalidPack {
                    lang: lang_code.to_string(),
                    reason: format!("invalid arabic_affixes morphemes_json: {e}"),
                })?;
            let unimorph_tags: Vec<String> = tags_str
                .split(';')
                .filter(|t| !t.is_empty())
                .map(str::to_string)
                .collect();

            let char_len = surface_norm.chars().count();
            let entry = ArabicAffixRow {
                surface_norm: surface_norm.clone(),
                vocalized,
                cat_id,
                morphemes,
                unimorph_tags,
                score_prior,
            };

            if kind == "prefix" {
                max_prefix_chars = max_prefix_chars.max(char_len);
                prefixes.entry(surface_norm).or_default().push(entry);
            } else if kind == "suffix" {
                max_suffix_chars = max_suffix_chars.max(char_len);
                suffixes.entry(surface_norm).or_default().push(entry);
            }
        }
    }

    let compat_ab = load_compat_matrix(conn, "AB", lang_code)?;
    let compat_bc = load_compat_matrix(conn, "BC", lang_code)?;
    let compat_ac = load_compat_matrix(conn, "AC", lang_code)?;

    Ok(ArabicTables {
        prefixes,
        suffixes,
        max_prefix_chars,
        max_suffix_chars,
        compat_ab,
        compat_bc,
        compat_ac,
    })
}

fn load_compat_matrix(
    conn: &Connection,
    name: &str,
    lang_code: &str,
) -> Result<CompatBitset, MorphError> {
    let mut stmt = conn
        .prepare("SELECT rows, cols, bitset_blob FROM arabic_compat WHERE matrix_name = ?1")
        .map_err(|e| MorphError::InvalidPack {
            lang: lang_code.to_string(),
            reason: format!("failed querying arabic_compat({name}): {e}"),
        })?;
    let mut rows = stmt.query([name]).map_err(|e| MorphError::InvalidPack {
        lang: lang_code.to_string(),
        reason: format!("failed reading arabic_compat({name}): {e}"),
    })?;
    let row = rows
        .next()
        .map_err(|e| MorphError::InvalidPack {
            lang: lang_code.to_string(),
            reason: format!("failed fetching arabic_compat({name}): {e}"),
        })?
        .ok_or_else(|| MorphError::InvalidPack {
            lang: lang_code.to_string(),
            reason: format!("missing arabic_compat matrix {name}"),
        })?;

    Ok(CompatBitset {
        rows: row.get::<_, i64>(0).unwrap_or(0) as usize,
        cols: row.get::<_, i64>(1).unwrap_or(0) as usize,
        bits: row.get::<_, Vec<u8>>(2).unwrap_or_default(),
    })
}

fn compute_dir_size(dir: &Path) -> u64 {
    let mut total = 0u64;
    if let Ok(entries) = fs::read_dir(dir) {
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_file() {
                if let Ok(meta) = entry.metadata() {
                    total += meta.len();
                }
            } else if path.is_dir() {
                total += compute_dir_size(&path);
            }
        }
    }
    total
}

fn table_exists(conn: &Connection, name: &str) -> bool {
    conn.query_row(
        "SELECT 1 FROM sqlite_master WHERE type = 'table' AND name = ?1 LIMIT 1",
        [name],
        |_| Ok(()),
    )
    .is_ok()
}

fn inflate_zlib(blob: &[u8]) -> Option<String> {
    let mut decoder = ZlibDecoder::new(blob);
    let mut out = String::new();
    decoder.read_to_string(&mut out).ok()?;
    Some(out)
}

fn find_lemma_id(conn: &Connection, lemma: &str, lemma_unvocalized: Option<&str>) -> Option<i64> {
    // Fast path (Semitic packs): the combined predicate uses the
    // idx_lemmas_unvoc index and then filters on lemma within the few
    // rows sharing the unvocalized form — same winner as the exact-lemma
    // scan below, without scanning the whole lemmas table. Falls through
    // to the original queries when there is no unvocalized form or no
    // exact row, preserving the original resolution semantics.
    if let Some(unvoc) = lemma_unvocalized {
        if let Ok(mut stmt) = conn.prepare_cached(
            "SELECT id FROM lemmas WHERE lemma_unvocalized = ?1 AND lemma = ?2 LIMIT 1",
        ) {
            if let Ok(id) = stmt.query_row(rusqlite::params![unvoc, lemma], |r| r.get::<_, i64>(0))
            {
                return Some(id);
            }
        }
    }
    if let Ok(mut stmt) = conn.prepare_cached("SELECT id FROM lemmas WHERE lemma = ?1 LIMIT 1") {
        if let Ok(id) = stmt.query_row([lemma], |r| r.get::<_, i64>(0)) {
            return Some(id);
        }
    }
    if let Some(unvoc) = lemma_unvocalized {
        if let Ok(mut stmt) =
            conn.prepare_cached("SELECT id FROM lemmas WHERE lemma_unvocalized = ?1 LIMIT 1")
        {
            if let Ok(id) = stmt.query_row([unvoc], |r| r.get::<_, i64>(0)) {
                return Some(id);
            }
        }
    }
    None
}

fn query_etymology(conn: &Connection, lemma_id: i64) -> Option<EtymologyEntry> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT origin_lang, summary_z, steps_json_z FROM etymologies WHERE lemma_id = ?1 LIMIT 1",
        )
        .ok()?;
    stmt.query_row([lemma_id], |row| {
        let origin_lang: Option<String> = row.get(0)?;
        let summary_z: Vec<u8> = row.get(1)?;
        let steps_z: Option<Vec<u8>> = row.get(2)?;
        Ok((origin_lang, summary_z, steps_z))
    })
    .ok()
    .and_then(|(origin_lang, summary_z, steps_z)| {
        let raw_summary = inflate_zlib(&summary_z)?;
        let steps: Vec<EtymologyStep> = steps_z
            .as_deref()
            .and_then(inflate_zlib)
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default();
        // Shipped packs contain Wiktionary cross-reference stubs
        // ("See the etymology of the corresponding lemma form.") with no
        // information (22% of ar.pack rows). Never surface filler text:
        // strip the stub sentence, synthesize from steps when possible,
        // otherwise report no etymology so the UI shows no card.
        let summary = usable_etymology_summary(&raw_summary, &steps)?;
        Some(EtymologyEntry {
            origin_lang,
            summary,
            steps,
        })
    })
}

/// Strips a leading Wiktionary cross-reference stub sentence, returning
/// whatever meaningful prose follows it (possibly empty).
fn strip_etymology_stub(summary: &str) -> &str {
    let text = summary.trim_start();
    const STUB: &str = "See the etymology of the corresponding lemma form.";
    if let Some(rest) = text.strip_prefix(STUB) {
        return rest.trim_start();
    }
    let lower = text.to_ascii_lowercase();
    if lower.starts_with("see the etymology of") || lower.starts_with("see etymology of") {
        if let Some(pos) = text.find('.') {
            return text[pos + 1..].trim_start();
        }
    }
    text
}

/// One-sentence etymology summary synthesized from the first step, used
/// when the stored prose is only a cross-reference stub. Mirrors the
/// ETL fallback in `data_pipeline/common/etymology.py`.
fn fallback_etymology_summary(steps: &[EtymologyStep]) -> Option<String> {
    let first = steps.first()?;
    let mut term_part = String::new();
    if let Some(term) = &first.term {
        term_part.push(' ');
        term_part.push_str(term);
        if let Some(gloss) = &first.gloss {
            term_part.push_str(&format!(" (“{gloss}”)"));
        } else if let Some(tr) = &first.tr {
            term_part.push_str(&format!(" ({tr})"));
        }
    }
    if first.rel == "root" {
        return Some(format!("From the {} root{term_part}.", first.lang));
    }
    let phrase = match first.rel.as_str() {
        "inh" => "Inherited from",
        "bor" => "Borrowed from",
        "der" => "Derived from",
        "cog" => "Cognate with",
        "calque" => "A calque of",
        "semantic_loan" => "Semantically borrowed from",
        "compound" => "Formed from",
        _ => "From",
    };
    Some(format!("{phrase} {}{term_part}.", first.lang))
}

fn usable_etymology_summary(raw_summary: &str, steps: &[EtymologyStep]) -> Option<String> {
    let cleaned = strip_etymology_stub(raw_summary);
    if !cleaned.is_empty() {
        return Some(cleaned.to_string());
    }
    fallback_etymology_summary(steps)
}

fn query_literary_examples(
    conn: &Connection,
    lemma_id: i64,
    max_examples: usize,
) -> Vec<LiteraryExample> {
    let Ok(mut stmt) = conn.prepare_cached(
        "SELECT kind, text_z, translation_z, attribution \
         FROM literary_examples WHERE lemma_id = ?1 ORDER BY rank ASC LIMIT ?2",
    ) else {
        return Vec::new();
    };
    let rows = stmt.query_map(rusqlite::params![lemma_id, max_examples as i64], |row| {
        let kind_str: String = row.get(0)?;
        let text_z: Vec<u8> = row.get(1)?;
        let tr_z: Option<Vec<u8>> = row.get(2)?;
        let attribution: Option<String> = row.get(3)?;
        Ok((kind_str, text_z, tr_z, attribution))
    });
    let Ok(iter) = rows else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in iter.flatten() {
        let (kind_str, text_z, tr_z, attribution) = item;
        let Some(text) = inflate_zlib(&text_z) else {
            continue;
        };
        let translation = tr_z.as_deref().and_then(inflate_zlib);
        out.push(LiteraryExample {
            kind: ExampleKind::parse_str(&kind_str),
            text,
            translation,
            attribution,
        });
    }
    out
}

#[cfg(test)]
mod etymology_summary_tests {
    use super::*;

    fn step(rel: &str, lang: &str, term: Option<&str>, gloss: Option<&str>) -> EtymologyStep {
        EtymologyStep {
            rel: rel.to_string(),
            lang: lang.to_string(),
            term: term.map(str::to_string),
            tr: None,
            gloss: gloss.map(str::to_string),
        }
    }

    #[test]
    fn stub_only_without_steps_yields_no_summary() {
        // The ar.pack variant-form rows: filler stub, no steps -> no card.
        assert_eq!(
            usable_etymology_summary("See the etymology of the corresponding lemma form.", &[]),
            None
        );
    }

    #[test]
    fn stub_prefix_keeps_following_prose() {
        let steps = vec![step("inh", "Dutch", Some("bezopen"), None)];
        assert_eq!(
            usable_etymology_summary(
                "See the etymology of the corresponding lemma form. Compare also Dutch bezopen.",
                &steps
            ),
            Some("Compare also Dutch bezopen.".to_string())
        );
    }

    #[test]
    fn stub_only_with_steps_synthesizes_relation_aware_sentence() {
        let steps = vec![step("bor", "French", Some("botte"), None)];
        assert_eq!(
            usable_etymology_summary("See the etymology of the corresponding lemma form.", &steps),
            Some("Borrowed from French botte.".to_string())
        );
        let root_steps = vec![step("root", "Proto-Semitic", Some("*yad-"), Some("hand"))];
        assert_eq!(
            fallback_etymology_summary(&root_steps),
            Some("From the Proto-Semitic root *yad- (“hand”).".to_string())
        );
    }

    #[test]
    fn real_prose_passes_through_unchanged() {
        let raw = "From Middle High German arbeit, from Old High German arbeit.";
        assert_eq!(usable_etymology_summary(raw, &[]), Some(raw.to_string()));
    }
}
