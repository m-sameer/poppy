use std::fs::{self, File};
use std::io::{self, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use tar::Archive;
use zip::ZipArchive;

use crate::dictionaries::model::{DictionaryInfo, DictionaryMeta, NewEntry};
use crate::dictionaries::store::Library;
use crate::dictionaries::{stardict, tei, wordnet, yomitan};
use crate::schema::{Language, MorphError};

const MAX_UNPACKED_BYTES: u64 = 4 * 1024 * 1024 * 1024; // 4 GiB zip-bomb guard
static TEMP_COUNTER: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Format {
    Yomitan,
    StarDict,
    Tei,
    WordNet,
}

impl Format {
    pub fn as_str(&self) -> &'static str {
        match self {
            Format::Yomitan => "yomitan",
            Format::StarDict => "stardict",
            Format::Tei => "tei",
            Format::WordNet => "wordnet",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preview {
    pub format: Format,
    pub title: String,
    pub language: Option<Language>,
    pub license: Option<String>,
}

/// Progress callback invoked every 1,000 imported entries; returning `false` cancels cleanly.
pub trait Progress: Send + Sync {
    fn update(&self, entries_done: u64) -> bool;
}

/// No-op progress implementation for callers that do not cancel.
pub struct NoopProgress;
impl Progress for NoopProgress {
    fn update(&self, _entries_done: u64) -> bool {
        true
    }
}

/// RAII temporary extraction directory inside the library folder; always deleted on drop.
pub(crate) struct TempWorkDir {
    pub path: PathBuf,
}

impl TempWorkDir {
    pub fn new(parent: &Path) -> Result<Self, MorphError> {
        let n = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let pid = std::process::id();
        let path = parent.join(format!(".import-tmp-{pid}-{n}"));
        fs::create_dir_all(&path).map_err(|e| MorphError::Internal {
            message: format!("failed to create temp import dir: {e}"),
        })?;
        Ok(Self { path })
    }
}

impl Drop for TempWorkDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

/// Parses 2- and 3-letter ISO 639 codes for Poppy's supported languages (`de`, `ar`, `fa`).
pub(crate) fn parse_language_code(code: &str, file: &str) -> Result<Language, MorphError> {
    let lower = code.trim().to_ascii_lowercase();
    let primary = lower.split(['-', '_']).next().unwrap_or("");
    match primary {
        "de" | "deu" | "ger" | "german" => Ok(Language::De),
        "ar" | "ara" | "arb" | "arabic" => Ok(Language::Ar),
        "fa" | "fas" | "per" | "pes" | "prs" | "persian" | "farsi" => Ok(Language::Fa),
        other => Err(MorphError::DictionaryFormat {
            file: file.to_string(),
            reason: format!("Poppy does not support {other}"),
        }),
    }
}

pub(crate) fn display_name(path: &Path) -> String {
    path.file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("dictionary")
        .to_string()
}

pub(crate) struct ProgressIterator<'a, I> {
    inner: I,
    progress: &'a dyn Progress,
    count: u64,
}

impl<'a, I> ProgressIterator<'a, I> {
    pub fn new(inner: I, progress: &'a dyn Progress) -> Self {
        Self {
            inner,
            progress,
            count: 0,
        }
    }
}

impl<'a, I> Iterator for ProgressIterator<'a, I>
where
    I: Iterator<Item = Result<NewEntry, MorphError>>,
{
    type Item = Result<NewEntry, MorphError>;

    fn next(&mut self) -> Option<Self::Item> {
        let item = self.inner.next()?;
        if item.is_ok() {
            self.count += 1;
            if self.count.is_multiple_of(1000) && !self.progress.update(self.count) {
                return Some(Err(MorphError::Cancelled));
            }
        }
        Some(item)
    }
}

impl Library {
    /// Inspects a file or folder and returns its detected format, title, language (if stated), and license.
    pub fn inspect(&self, path: &Path) -> Result<Preview, MorphError> {
        let fname = display_name(path);
        if path.is_file() && is_yomitan_zip(path)? {
            return yomitan::inspect_zip(path);
        }
        let (_guard, target) = prepare_input(path, &self.dir, &fname)?;
        detect_and_inspect(&target, &fname)
    }

    /// Imports a dictionary file, archive, or folder into the library.
    /// If `language` is `None`, the dictionary file itself must state a supported language.
    pub fn import(
        &self,
        path: &Path,
        language: Option<Language>,
        progress: &dyn Progress,
    ) -> Result<DictionaryInfo, MorphError> {
        self.import_with_meta_override(path, language, None, progress)
    }

    pub(crate) fn import_with_meta_override(
        &self,
        path: &Path,
        language: Option<Language>,
        meta_override: Option<DictionaryMeta>,
        progress: &dyn Progress,
    ) -> Result<DictionaryInfo, MorphError> {
        let fname = display_name(path);
        if path.is_file() && is_yomitan_zip(path)? {
            let (mut meta, entries) = yomitan::read_zip(path, language)?;
            if let Some(ov) = meta_override {
                meta = ov;
            }
            let mut wrapped = ProgressIterator::new(entries.into_iter().map(Ok), progress);
            return self.add(meta, &mut wrapped);
        }

        let (_guard, target) = prepare_input(path, &self.dir, &fname)?;
        let preview = detect_and_inspect(&target, &fname)?;
        let resolved_lang = match (
            meta_override.as_ref().map(|m| m.language),
            language,
            preview.language,
        ) {
            (Some(l), _, _) => l,
            (None, Some(l), _) => l,
            (None, None, Some(l)) => l,
            (None, None, None) => {
                return Err(MorphError::DictionaryFormat {
                    file: fname,
                    reason: "language not stated".to_string(),
                });
            }
        };

        match preview.format {
            Format::Yomitan => {
                let (mut meta, entries) = yomitan::read_dir(&target, Some(resolved_lang))?;
                if let Some(ov) = meta_override {
                    meta = ov;
                }
                let mut wrapped = ProgressIterator::new(entries.into_iter().map(Ok), progress);
                self.add(meta, &mut wrapped)
            }
            Format::StarDict => {
                let (mut meta, entries) = stardict::read_stardict(&target, resolved_lang)?;
                if let Some(ov) = meta_override {
                    meta = ov;
                }
                let mut wrapped = ProgressIterator::new(entries.into_iter().map(Ok), progress);
                self.add(meta, &mut wrapped)
            }
            Format::Tei => {
                let (mut meta, entries) = tei::read_tei(&target, resolved_lang)?;
                if let Some(ov) = meta_override {
                    meta = ov;
                }
                let mut wrapped = ProgressIterator::new(entries.into_iter().map(Ok), progress);
                self.add(meta, &mut wrapped)
            }
            Format::WordNet => {
                let (mut meta, entries) = wordnet::read_wordnet(&target, resolved_lang)?;
                if let Some(ov) = meta_override {
                    meta = ov;
                }
                let mut wrapped = ProgressIterator::new(entries.into_iter().map(Ok), progress);
                self.add(meta, &mut wrapped)
            }
        }
    }
}

fn is_yomitan_zip(path: &Path) -> Result<bool, MorphError> {
    let lower = path.to_string_lossy().to_ascii_lowercase();
    if !lower.ends_with(".zip") {
        return Ok(false);
    }
    let file = File::open(path).map_err(|e| MorphError::DictionaryFormat {
        file: display_name(path),
        reason: format!("cannot open zip: {e}"),
    })?;
    let mut archive = ZipArchive::new(file).map_err(|e| MorphError::DictionaryFormat {
        file: display_name(path),
        reason: format!("corrupt or truncated zip archive: {e}"),
    })?;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| MorphError::DictionaryFormat {
                file: display_name(path),
                reason: format!("corrupt zip entry: {e}"),
            })?;
        let name = entry.name();
        if name == "index.json" || name.ends_with("/index.json") {
            return Ok(true);
        }
    }
    Ok(false)
}

fn prepare_input(
    path: &Path,
    lib_dir: &Path,
    fname: &str,
) -> Result<(Option<TempWorkDir>, PathBuf), MorphError> {
    if path.is_dir() {
        return Ok((None, path.to_path_buf()));
    }
    if !path.is_file() {
        return Err(MorphError::DictionaryFormat {
            file: fname.to_string(),
            reason: "file or folder does not exist".to_string(),
        });
    }

    let lower = fname.to_ascii_lowercase();
    if lower.ends_with(".zip") {
        let tmp = TempWorkDir::new(lib_dir)?;
        let out = tmp.path.clone();
        extract_zip(path, &out, fname)?;
        return Ok((Some(tmp), out));
    }
    if lower.ends_with(".tar.gz") || lower.ends_with(".tgz") {
        let tmp = TempWorkDir::new(lib_dir)?;
        let out = tmp.path.clone();
        let file = File::open(path).map_err(|e| fmt_err(fname, &e.to_string()))?;
        let gz = GzDecoder::new(BufReader::new(file));
        extract_tar(gz, &out, fname)?;
        return Ok((Some(tmp), out));
    }
    if lower.ends_with(".tar.xz") || lower.ends_with(".txz") {
        let tmp = TempWorkDir::new(lib_dir)?;
        let out = tmp.path.clone();
        let file = File::open(path).map_err(|e| fmt_err(fname, &e.to_string()))?;
        let mut buf_reader = BufReader::new(file);
        let mut unpacked = Vec::new();
        lzma_rs::xz_decompress(&mut buf_reader, &mut unpacked)
            .map_err(|e| fmt_err(fname, &format!("corrupt xz archive: {e}")))?;
        if unpacked.len() as u64 > MAX_UNPACKED_BYTES {
            return Err(fmt_err(fname, "archive exceeds 4 GB unpacked limit"));
        }
        extract_tar(io::Cursor::new(unpacked), &out, fname)?;
        return Ok((Some(tmp), out));
    }
    if lower.ends_with(".gz") {
        let tmp = TempWorkDir::new(lib_dir)?;
        let file = File::open(path).map_err(|e| fmt_err(fname, &e.to_string()))?;
        let mut gz = GzDecoder::new(BufReader::new(file));
        let inner_name = fname.strip_suffix(".gz").unwrap_or("dictionary.xml");
        let out_path = tmp
            .path
            .join(Path::new(inner_name).file_name().unwrap_or_default());
        copy_limited(&mut gz, &out_path, &mut 0, fname)?;
        return Ok((Some(tmp), out_path));
    }

    Ok((None, path.to_path_buf()))
}

fn extract_zip(src: &Path, dst: &Path, fname: &str) -> Result<(), MorphError> {
    let file = File::open(src).map_err(|e| fmt_err(fname, &e.to_string()))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| fmt_err(fname, &format!("corrupt zip: {e}")))?;
    let mut total: u64 = 0;
    for i in 0..archive.len() {
        let mut entry = archive
            .by_index(i)
            .map_err(|e| fmt_err(fname, &format!("corrupt zip entry: {e}")))?;
        if entry.is_dir() {
            continue;
        }
        let Some(base) = Path::new(entry.name()).file_name() else {
            continue;
        };
        let out_path = dst.join(base);
        copy_limited(&mut entry, &out_path, &mut total, fname)?;
    }
    Ok(())
}

fn extract_tar<R: Read>(reader: R, dst: &Path, fname: &str) -> Result<(), MorphError> {
    let mut archive = Archive::new(reader);
    let mut total: u64 = 0;
    let entries = archive
        .entries()
        .map_err(|e| fmt_err(fname, &format!("corrupt tar archive: {e}")))?;
    for entry_res in entries {
        let mut entry =
            entry_res.map_err(|e| fmt_err(fname, &format!("corrupt tar entry: {e}")))?;
        if !entry.header().entry_type().is_file() {
            continue;
        }
        let path = entry
            .path()
            .map_err(|e| fmt_err(fname, &format!("invalid tar path: {e}")))?;
        let Some(base) = path.file_name().map(|n| n.to_os_string()) else {
            continue;
        };
        let out_path = dst.join(base);
        copy_limited(&mut entry, &out_path, &mut total, fname)?;
    }
    Ok(())
}

fn copy_limited<R: Read>(
    reader: &mut R,
    out_path: &Path,
    total: &mut u64,
    fname: &str,
) -> Result<(), MorphError> {
    let mut out = File::create(out_path).map_err(|e| fmt_err(fname, &e.to_string()))?;
    let mut buf = [0u8; 32 * 1024];
    loop {
        let n = reader
            .read(&mut buf)
            .map_err(|e| fmt_err(fname, &format!("corrupt archive stream: {e}")))?;
        if n == 0 {
            break;
        }
        *total += n as u64;
        if *total > MAX_UNPACKED_BYTES {
            return Err(fmt_err(fname, "archive exceeds 4 GB unpacked limit"));
        }
        out.write_all(&buf[..n])
            .map_err(|e| fmt_err(fname, &e.to_string()))?;
    }
    Ok(())
}

fn detect_and_inspect(target: &Path, fname: &str) -> Result<Preview, MorphError> {
    if target.is_dir() {
        if target.join("index.json").is_file() {
            return yomitan::inspect_dir(target);
        }
        if stardict::find_ifo(target).is_some() {
            return stardict::inspect_stardict(target);
        }
        let xmls = collect_xml_files(target);
        if let Some(first) = xmls.first() {
            return inspect_xml_file(first, fname);
        }
    } else if target.is_file() {
        let lower = target.to_string_lossy().to_ascii_lowercase();
        if lower.ends_with(".ifo") {
            return stardict::inspect_stardict(target);
        }
        if let Ok(prev) = inspect_xml_file(target, fname) {
            return Ok(prev);
        }
    }

    Err(MorphError::DictionaryFormat {
        file: fname.to_string(),
        reason: "not a Yomitan, StarDict, TEI or WordNet dictionary".to_string(),
    })
}

fn inspect_xml_file(path: &Path, fname: &str) -> Result<Preview, MorphError> {
    let root = peek_xml_root_tag(path)?;
    match root.as_str() {
        "TEI" | "TEI.2" => tei::inspect_tei(path),
        "LexicalResource" => wordnet::inspect_wordnet(path),
        _ => Err(MorphError::DictionaryFormat {
            file: fname.to_string(),
            reason: "not a Yomitan, StarDict, TEI or WordNet dictionary".to_string(),
        }),
    }
}

pub(crate) fn collect_xml_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = fs::read_dir(dir)
        .ok()
        .into_iter()
        .flatten()
        .filter_map(|e| e.ok().map(|de| de.path()))
        .filter(|p| {
            p.is_file()
                && matches!(
                    p.extension()
                        .and_then(|e| e.to_str())
                        .map(|s| s.to_ascii_lowercase())
                        .as_deref(),
                    Some("xml") | Some("tei")
                )
        })
        .collect();
    files.sort();
    files
}

fn peek_xml_root_tag(path: &Path) -> Result<String, MorphError> {
    use quick_xml::events::Event;
    use quick_xml::Reader;

    let file = File::open(path).map_err(|e| fmt_err(&display_name(path), &e.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    let mut buf = Vec::new();
    for _ in 0..64 {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let raw = String::from_utf8_lossy(e.name().as_ref()).to_string();
                let local = raw.rsplit(':').next().unwrap_or(&raw).to_string();
                return Ok(local);
            }
            Ok(Event::Eof) => break,
            Err(_) => break,
            _ => {}
        }
    }
    Err(MorphError::DictionaryFormat {
        file: display_name(path),
        reason: "not a Yomitan, StarDict, TEI or WordNet dictionary".to_string(),
    })
}

fn fmt_err(file: &str, reason: &str) -> MorphError {
    MorphError::DictionaryFormat {
        file: file.to_string(),
        reason: reason.to_string(),
    }
}
