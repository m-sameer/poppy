use std::collections::HashMap;
use std::fs::{self, File};
use std::path::Path;
use std::sync::Mutex;

use fst::Map;
use memmap2::Mmap;
use rusqlite::{Connection, OpenFlags};
use serde::Deserialize;

use crate::schema::{Language, MorphError, PackInfo, PartOfSpeech};

pub const EXPECTED_SCHEMA_VERSION: &str = "1.0.0";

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
}

#[derive(Debug, Clone, Deserialize)]
pub struct RawMorphemeJson {
    #[serde(rename = "type")]
    pub mtype: String,
    pub surface: String,
    #[serde(default)]
    pub citation: Option<String>,
    #[serde(default)]
    pub gloss: String,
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

/// A loaded offline language pack (`packs/<lang>.pack/`).
pub struct LoadedPack {
    pub info: PackInfo,
    conn: Mutex<Connection>,
    surface_fst: Map<Mmap>,
    stems_fst: Map<Mmap>,
    charsplit_fst: Option<Map<Mmap>>,
    pub arabic_tables: Option<ArabicTables>,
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
        if schema_version != EXPECTED_SCHEMA_VERSION {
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
            conn: Mutex::new(conn),
            surface_fst,
            stems_fst,
            charsplit_fst,
            arabic_tables,
        })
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

    pub fn lookup_lemma_by_id(&self, id: i64) -> Result<Option<LemmaRow>, MorphError> {
        let conn = self.conn.lock().map_err(|_| MorphError::Internal {
            message: "SQLite mutex poisoned".to_string(),
        })?;
        let mut stmt = conn
            .prepare_cached(
                "SELECT id, lemma, lemma_unvocalized, pos, gloss, root, pattern, log_freq \
                 FROM lemmas WHERE id = ?1",
            )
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
            }))
        } else {
            Ok(None)
        }
    }

    pub fn lookup_morph_forms(&self, surface_norm: &str) -> Result<Vec<MorphFormRow>, MorphError> {
        if !self.surface_contains(surface_norm) {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().map_err(|_| MorphError::Internal {
            message: "SQLite mutex poisoned".to_string(),
        })?;
        let mut stmt = conn
            .prepare_cached(
                "SELECT mf.id, mf.surface_norm, mf.lemma_id, l.lemma, l.lemma_unvocalized, \
                        l.pos, l.gloss, l.root, l.pattern, l.log_freq, \
                        mf.unimorph_tags, mf.morphemes_json, mf.score_prior \
                 FROM morph_forms mf \
                 JOIN lemmas l ON l.id = mf.lemma_id \
                 WHERE mf.surface_norm = ?1",
            )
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

    pub fn lookup_arabic_stems(
        &self,
        surface_norm: &str,
    ) -> Result<Vec<ArabicStemRow>, MorphError> {
        if !self.stems_fst.contains_key(surface_norm) {
            return Ok(Vec::new());
        }
        let conn = self.conn.lock().map_err(|_| MorphError::Internal {
            message: "SQLite mutex poisoned".to_string(),
        })?;
        let mut stmt = conn
            .prepare_cached(
                "SELECT s.surface_norm, s.vocalized, s.lemma_id, l.lemma, l.lemma_unvocalized, \
                        l.pos, l.gloss, l.root, l.pattern, l.log_freq, \
                        s.cat_id, s.pattern, s.unimorph_tags, s.is_broken_plural, s.score_prior \
                 FROM arabic_stems s \
                 JOIN lemmas l ON l.id = s.lemma_id \
                 WHERE s.surface_norm = ?1",
            )
            .map_err(|e| MorphError::Internal {
                message: format!("SQLite prepare failed: {e}"),
            })?;
        let rows = stmt
            .query_map([surface_norm], |row| {
                let pos_str: String = row.get(5)?;
                Ok(ArabicStemRow {
                    surface_norm: row.get(0)?,
                    vocalized: row.get(1)?,
                    lemma_id: row.get(2)?,
                    lemma: row.get(3)?,
                    lemma_unvocalized: row.get(4)?,
                    pos: PartOfSpeech::parse_str(&pos_str),
                    gloss: row.get(6)?,
                    root: row.get(7)?,
                    lemma_pattern: row.get(8)?,
                    log_freq: row.get::<_, f64>(9)? as f32,
                    cat_id: row.get::<_, i64>(10)? as usize,
                    stem_pattern: row.get(11)?,
                    unimorph_tags: row.get(12)?,
                    is_broken_plural: row.get::<_, i64>(13)? != 0,
                    score_prior: row.get::<_, f64>(14)? as f32,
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

    pub fn lookup_mwe(
        &self,
        head_norm: &str,
        partner_lemma: &str,
    ) -> Result<Option<MweRow>, MorphError> {
        let conn = self.conn.lock().map_err(|_| MorphError::Internal {
            message: "SQLite mutex poisoned".to_string(),
        })?;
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
