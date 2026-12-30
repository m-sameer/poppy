use std::collections::{HashMap, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use flate2::Compression;
use rusqlite::{params, Connection, OpenFlags};
use serde::{Deserialize, Serialize};

use crate::dictionaries::model::{
    lookup_key, make_dictionary_id, make_preview, root_lookup_key, Block, DictionaryEntry,
    DictionaryInfo, DictionaryMeta, DictionaryResult, LookupTerms, NewEntry,
};
use crate::schema::MorphError;

const MAX_ENTRIES_PER_DICT: usize = 20;
const DICT_EXT: &str = "poppydict";

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct LibraryManifest {
    order: Vec<String>,
    disabled: Vec<String>,
}

struct LoadedDict {
    info: DictionaryInfo,
    path: PathBuf,
    conn: Connection,
}

struct LibraryState {
    order: Vec<String>,
    disabled: HashSet<String>,
    dicts: HashMap<String, LoadedDict>,
    damaged: Vec<(String, String)>,
}

/// Thread-safe handle to a folder of `.poppydict` SQLite dictionary files + `library.json`.
pub struct Library {
    pub(crate) dir: PathBuf,
    state: Mutex<LibraryState>,
}

impl Library {
    /// Opens (or creates) a dictionary library folder.
    /// Damaged `.poppydict` files are isolated and reported via `damaged()`, never hiding healthy ones.
    pub fn open(dir: &Path) -> Result<Self, MorphError> {
        fs::create_dir_all(dir).map_err(|e| MorphError::Internal {
            message: format!(
                "failed to create dictionary folder '{}': {e}",
                dir.display()
            ),
        })?;

        let manifest = read_manifest(dir);
        let disabled: HashSet<String> = manifest.disabled.into_iter().collect();
        let mut dicts = HashMap::new();
        let mut damaged = Vec::new();
        let mut discovered_ids = Vec::new();

        let entries = fs::read_dir(dir).map_err(|e| MorphError::Internal {
            message: format!("failed to read dictionary folder '{}': {e}", dir.display()),
        })?;
        let mut paths: Vec<PathBuf> = entries
            .filter_map(|e| e.ok().map(|de| de.path()))
            .filter(|p| p.extension().and_then(|e| e.to_str()) == Some(DICT_EXT))
            .collect();
        paths.sort();

        for path in paths {
            let fname = path
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("unknown")
                .to_string();
            match open_dict_file(&path, &disabled) {
                Ok(loaded) => {
                    discovered_ids.push(loaded.info.id.clone());
                    dicts.insert(loaded.info.id.clone(), loaded);
                }
                Err(reason) => {
                    damaged.push((fname, reason));
                }
            }
        }

        let mut order = Vec::new();
        for id in manifest.order {
            if dicts.contains_key(&id) && !order.contains(&id) {
                order.push(id);
            }
        }
        for id in discovered_ids {
            if !order.contains(&id) {
                order.push(id);
            }
        }

        let lib = Self {
            dir: dir.to_path_buf(),
            state: Mutex::new(LibraryState {
                order,
                disabled,
                dicts,
                damaged,
            }),
        };
        Ok(lib)
    }

    /// Returns `(file_name, reason)` for any `.poppydict` files that failed to open.
    pub fn damaged(&self) -> Vec<(String, String)> {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard.damaged.clone()
    }

    /// Lists installed dictionaries in the reader's chosen order.
    pub fn list(&self) -> Vec<DictionaryInfo> {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        guard
            .order
            .iter()
            .filter_map(|id| guard.dicts.get(id).map(|d| d.info.clone()))
            .collect()
    }

    /// Imports entries into a single `.poppydict` SQLite file atomically (`<id>.poppydict.part` → rename).
    /// Replacing an existing dictionary with the same ID preserves its order and enabled state.
    pub fn add(
        &self,
        meta: DictionaryMeta,
        entries: &mut dyn Iterator<Item = Result<NewEntry, MorphError>>,
    ) -> Result<DictionaryInfo, MorphError> {
        let id = make_dictionary_id(&meta.title, meta.language);
        let part_path = self.dir.join(format!("{id}.{DICT_EXT}.part"));
        let final_path = self.dir.join(format!("{id}.{DICT_EXT}"));
        let _ = fs::remove_file(&part_path);

        let write_result = write_poppydict(&part_path, &id, &meta, entries);
        let entry_count = match write_result {
            Ok(count) => count,
            Err(e) => {
                let _ = fs::remove_file(&part_path);
                return Err(e);
            }
        };

        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        // Drop existing connection before replacing file on disk.
        let prev_existed = guard.dicts.remove(&id).is_some();

        if let Err(e) = fs::rename(&part_path, &final_path) {
            let _ = fs::remove_file(&part_path);
            return Err(MorphError::Internal {
                message: format!("failed to commit dictionary '{id}': {e}"),
            });
        }

        let enabled = !guard.disabled.contains(&id);
        let size_bytes = fs::metadata(&final_path).map(|m| m.len()).unwrap_or(0);
        let loaded = open_dict_file(&final_path, &guard.disabled).map_err(|reason| {
            MorphError::Internal {
                message: format!("failed to reopen committed dictionary '{id}': {reason}"),
            }
        })?;
        let mut info = loaded.info.clone();
        info.entry_count = entry_count;
        info.size_bytes = size_bytes;
        info.enabled = enabled;

        guard.dicts.insert(id.clone(), loaded);
        if !prev_existed && !guard.order.contains(&id) {
            guard.order.push(id.clone());
        }
        write_manifest(&self.dir, &guard.order, &guard.disabled)?;
        Ok(info)
    }

    pub fn set_enabled(&self, id: &str, on: bool) -> Result<(), MorphError> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if on {
            guard.disabled.remove(id);
        } else {
            guard.disabled.insert(id.to_string());
        }
        if let Some(d) = guard.dicts.get_mut(id) {
            d.info.enabled = on;
        }
        write_manifest(&self.dir, &guard.order, &guard.disabled)
    }

    pub fn set_order(&self, ids: &[String]) -> Result<(), MorphError> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut next = Vec::with_capacity(guard.order.len());
        for id in ids {
            if guard.dicts.contains_key(id) && !next.contains(id) {
                next.push(id.clone());
            }
        }
        for id in &guard.order {
            if guard.dicts.contains_key(id) && !next.contains(id) {
                next.push(id.clone());
            }
        }
        guard.order = next;
        write_manifest(&self.dir, &guard.order, &guard.disabled)
    }

    pub fn remove(&self, id: &str) -> Result<(), MorphError> {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(loaded) = guard.dicts.remove(id) {
            drop(loaded.conn);
            let _ = fs::remove_file(&loaded.path);
        } else {
            let p = self.dir.join(format!("{id}.{DICT_EXT}"));
            let _ = fs::remove_file(p);
        }
        guard.order.retain(|x| x != id);
        guard.disabled.remove(id);
        write_manifest(&self.dir, &guard.order, &guard.disabled)
    }

    /// Looks up a word across all enabled dictionaries for `terms.language` in reader order.
    /// Tries lemma, unvocalized lemma, surface, then root; first matching tier wins per dictionary.
    pub fn lookup(&self, terms: &LookupTerms) -> Result<Vec<DictionaryResult>, MorphError> {
        let guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let mut word_keys: Vec<String> = Vec::new();
        let mut push_word = |raw: &str| {
            let k = lookup_key(raw, terms.language);
            if !k.is_empty() && !word_keys.contains(&k) {
                word_keys.push(k);
            }
        };
        push_word(&terms.lemma);
        if let Some(unvoc) = &terms.lemma_unvocalized {
            push_word(unvoc);
        }
        push_word(&terms.surface);

        let root_key = terms
            .root
            .as_deref()
            .map(|r| root_lookup_key(r, terms.language))
            .filter(|k| !k.is_empty());

        let mut results = Vec::new();
        for id in &guard.order {
            let Some(dict) = guard.dicts.get(id) else {
                continue;
            };
            if !dict.info.enabled || dict.info.meta.language != terms.language {
                continue;
            }
            let entries =
                query_dict_entries(&dict.conn, &word_keys, root_key.as_deref(), &terms.lemma)?;
            if !entries.is_empty() {
                let preview = make_preview(&entries);
                results.push(DictionaryResult {
                    dictionary: dict.info.clone(),
                    preview,
                    entries,
                });
            }
        }
        Ok(results)
    }
}

type EntryRow = (i64, String, Option<String>, Option<String>, i64, Vec<u8>);

fn query_dict_entries(
    conn: &Connection,
    word_keys: &[String],
    root_key: Option<&str>,
    exact_lemma: &str,
) -> Result<Vec<DictionaryEntry>, MorphError> {
    let mut rows: Vec<EntryRow> = Vec::new();

    for key in word_keys {
        rows = fetch_by_key(conn, key, "word")?;
        if !rows.is_empty() {
            break;
        }
    }
    if rows.is_empty() {
        if let Some(rk) = root_key {
            rows = fetch_by_key(conn, rk, "root")?;
            if rows.is_empty() {
                rows = fetch_by_key(conn, rk, "word")?;
            }
        }
    }
    if rows.is_empty() {
        return Ok(Vec::new());
    }

    // Deduplicate by entry id, rank exact headword == lemma first, then score desc, then source order (id asc).
    let mut seen = HashSet::new();
    rows.retain(|r| seen.insert(r.0));
    rows.sort_by(|a, b| {
        let a_exact = a.1 == exact_lemma;
        let b_exact = b.1 == exact_lemma;
        b_exact
            .cmp(&a_exact)
            .then_with(|| b.4.cmp(&a.4))
            .then_with(|| a.0.cmp(&b.0))
    });
    rows.truncate(MAX_ENTRIES_PER_DICT);

    let mut out = Vec::with_capacity(rows.len());
    for (_, headword, word_class, source_id, _, blocks_z) in rows {
        let blocks = decompress_blocks(&blocks_z)?;
        out.push(DictionaryEntry {
            headword,
            word_class,
            source_id,
            blocks,
        });
    }
    Ok(out)
}

#[allow(clippy::type_complexity)]
fn fetch_by_key(
    conn: &Connection,
    key: &str,
    kind: &str,
) -> Result<Vec<(i64, String, Option<String>, Option<String>, i64, Vec<u8>)>, MorphError> {
    let mut stmt = conn
        .prepare_cached(
            "SELECT e.id, e.headword, e.word_class, e.source_id, e.score, e.blocks_z \
             FROM keys k JOIN entries e ON e.id = k.entry_id \
             WHERE k.key = ?1 AND k.kind = ?2 \
             ORDER BY e.score DESC, e.id ASC \
             LIMIT 64",
        )
        .map_err(|e| MorphError::Internal {
            message: format!("dictionary query prepare failed: {e}"),
        })?;
    let rows = stmt
        .query_map(params![key, kind], |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
                row.get(5)?,
            ))
        })
        .map_err(|e| MorphError::Internal {
            message: format!("dictionary query failed: {e}"),
        })?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| MorphError::Internal {
            message: format!("dictionary row decode failed: {e}"),
        })?;
    Ok(rows)
}

fn write_poppydict(
    part_path: &Path,
    id: &str,
    meta: &DictionaryMeta,
    entries: &mut dyn Iterator<Item = Result<NewEntry, MorphError>>,
) -> Result<u64, MorphError> {
    let mut conn = Connection::open(part_path).map_err(|e| MorphError::Internal {
        message: format!("failed to create '{}': {e}", part_path.display()),
    })?;
    conn.execute_batch(
        "PRAGMA journal_mode = OFF;
         PRAGMA synchronous = OFF;
         PRAGMA temp_store = MEMORY;
         CREATE TABLE meta (key TEXT PRIMARY KEY, value TEXT NOT NULL) WITHOUT ROWID;
         CREATE TABLE entries (
             id INTEGER PRIMARY KEY AUTOINCREMENT,
             headword TEXT NOT NULL,
             word_class TEXT,
             source_id TEXT,
             score INTEGER NOT NULL DEFAULT 0,
             blocks_z BLOB NOT NULL
         );
         CREATE TABLE keys (
             key TEXT NOT NULL,
             kind TEXT NOT NULL,
             entry_id INTEGER NOT NULL
         );",
    )
    .map_err(|e| MorphError::Internal {
        message: format!("failed to initialize dictionary schema: {e}"),
    })?;

    let tx = conn.transaction().map_err(|e| MorphError::Internal {
        message: format!("failed to start dictionary transaction: {e}"),
    })?;

    let mut count: u64 = 0;
    {
        let mut ins_entry = tx
            .prepare(
                "INSERT INTO entries (headword, word_class, source_id, score, blocks_z) \
                 VALUES (?1, ?2, ?3, ?4, ?5)",
            )
            .map_err(|e| MorphError::Internal {
                message: format!("prepare entry insert failed: {e}"),
            })?;
        let mut ins_key = tx
            .prepare("INSERT INTO keys (key, kind, entry_id) VALUES (?1, ?2, ?3)")
            .map_err(|e| MorphError::Internal {
                message: format!("prepare key insert failed: {e}"),
            })?;

        for item in entries {
            let entry = item?;
            let blocks_z = compress_blocks(&entry.blocks)?;
            ins_entry
                .execute(params![
                    entry.headword,
                    entry.word_class,
                    entry.source_id,
                    entry.score,
                    blocks_z
                ])
                .map_err(|e| MorphError::Internal {
                    message: format!("insert entry failed: {e}"),
                })?;
            let entry_id = tx.last_insert_rowid();
            count += 1;

            let mut inserted_keys: HashSet<(String, &'static str)> = HashSet::new();
            let hw_key = lookup_key(&entry.headword, meta.language);
            if !hw_key.is_empty() && inserted_keys.insert((hw_key.clone(), "word")) {
                ins_key
                    .execute(params![hw_key, "word", entry_id])
                    .map_err(|e| MorphError::Internal {
                        message: format!("insert headword key failed: {e}"),
                    })?;
            }
            for var in &entry.variants {
                let vk = lookup_key(var, meta.language);
                if !vk.is_empty() && inserted_keys.insert((vk.clone(), "word")) {
                    ins_key
                        .execute(params![vk, "word", entry_id])
                        .map_err(|e| MorphError::Internal {
                            message: format!("insert variant key failed: {e}"),
                        })?;
                }
            }
            if let Some(root) = &entry.root {
                let rk = root_lookup_key(root, meta.language);
                if !rk.is_empty() && inserted_keys.insert((rk.clone(), "root")) {
                    ins_key
                        .execute(params![rk, "root", entry_id])
                        .map_err(|e| MorphError::Internal {
                            message: format!("insert root key failed: {e}"),
                        })?;
                }
            }
        }
    }

    let meta_json = serde_json::to_string(meta).map_err(|e| MorphError::Internal {
        message: format!("serialize dictionary metadata failed: {e}"),
    })?;
    tx.execute("INSERT INTO meta (key, value) VALUES ('id', ?1)", [id])
        .map_err(|e| MorphError::Internal {
            message: format!("insert meta id failed: {e}"),
        })?;
    tx.execute(
        "INSERT INTO meta (key, value) VALUES ('meta_json', ?1)",
        [meta_json],
    )
    .map_err(|e| MorphError::Internal {
        message: format!("insert meta_json failed: {e}"),
    })?;
    tx.execute(
        "INSERT INTO meta (key, value) VALUES ('entry_count', ?1)",
        [count.to_string()],
    )
    .map_err(|e| MorphError::Internal {
        message: format!("insert entry_count failed: {e}"),
    })?;
    tx.execute_batch("CREATE INDEX idx_keys_lookup ON keys (key, kind);")
        .map_err(|e| MorphError::Internal {
            message: format!("create dictionary index failed: {e}"),
        })?;

    tx.commit().map_err(|e| MorphError::Internal {
        message: format!("commit dictionary transaction failed: {e}"),
    })?;
    Ok(count)
}

fn open_dict_file(path: &Path, disabled: &HashSet<String>) -> Result<LoadedDict, String> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)
        .map_err(|e| format!("cannot open SQLite file: {e}"))?;

    let mut stmt = conn
        .prepare("SELECT key, value FROM meta")
        .map_err(|e| format!("missing or corrupt meta table: {e}"))?;
    let pairs: HashMap<String, String> = stmt
        .query_map([], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })
        .map_err(|e| format!("cannot read meta rows: {e}"))?
        .collect::<Result<HashMap<_, _>, _>>()
        .map_err(|e| format!("corrupt meta row: {e}"))?;
    drop(stmt);

    let id = pairs
        .get("id")
        .cloned()
        .ok_or_else(|| "missing dictionary id".to_string())?;
    let meta_json = pairs
        .get("meta_json")
        .ok_or_else(|| "missing dictionary metadata".to_string())?;
    let meta: DictionaryMeta =
        serde_json::from_str(meta_json).map_err(|e| format!("corrupt metadata JSON: {e}"))?;
    let entry_count = pairs
        .get("entry_count")
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let size_bytes = fs::metadata(path).map(|m| m.len()).unwrap_or(0);

    Ok(LoadedDict {
        info: DictionaryInfo {
            enabled: !disabled.contains(&id),
            id,
            meta,
            entry_count,
            size_bytes,
        },
        path: path.to_path_buf(),
        conn,
    })
}

fn read_manifest(dir: &Path) -> LibraryManifest {
    let path = dir.join("library.json");
    fs::read_to_string(path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default()
}

fn write_manifest(
    dir: &Path,
    order: &[String],
    disabled: &HashSet<String>,
) -> Result<(), MorphError> {
    let mut dis: Vec<String> = disabled.iter().cloned().collect();
    dis.sort();
    let manifest = LibraryManifest {
        order: order.to_vec(),
        disabled: dis,
    };
    let json = serde_json::to_string_pretty(&manifest).map_err(|e| MorphError::Internal {
        message: format!("serialize library.json failed: {e}"),
    })?;
    let tmp = dir.join("library.json.part");
    let final_path = dir.join("library.json");
    fs::write(&tmp, json).map_err(|e| MorphError::Internal {
        message: format!("write library.json.part failed: {e}"),
    })?;
    fs::rename(&tmp, &final_path).map_err(|e| MorphError::Internal {
        message: format!("commit library.json failed: {e}"),
    })
}

fn compress_blocks(blocks: &[Block]) -> Result<Vec<u8>, MorphError> {
    let json = serde_json::to_vec(blocks).map_err(|e| MorphError::Internal {
        message: format!("serialize entry blocks failed: {e}"),
    })?;
    let mut enc = ZlibEncoder::new(Vec::new(), Compression::fast());
    enc.write_all(&json).map_err(|e| MorphError::Internal {
        message: format!("compress entry blocks failed: {e}"),
    })?;
    enc.finish().map_err(|e| MorphError::Internal {
        message: format!("finish compressing entry blocks failed: {e}"),
    })
}

fn decompress_blocks(bytes: &[u8]) -> Result<Vec<Block>, MorphError> {
    let mut dec = ZlibDecoder::new(bytes);
    let mut raw = Vec::new();
    dec.read_to_end(&mut raw)
        .map_err(|e| MorphError::Internal {
            message: format!("decompress entry blocks failed: {e}"),
        })?;
    serde_json::from_slice(&raw).map_err(|e| MorphError::Internal {
        message: format!("parse entry blocks failed: {e}"),
    })
}
