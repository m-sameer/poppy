use std::fs::{self, File};
use std::io::Read;
use std::path::Path;

use serde::Deserialize;
use serde_json::Value;
use zip::ZipArchive;

use crate::dictionaries::import::{display_name, parse_language_code, Format, Preview};
use crate::dictionaries::model::{Block, BlockKind, DictionaryMeta, NewEntry, Run, RunStyle};
use crate::schema::{Language, MorphError};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct YomitanIndex {
    title: String,
    #[serde(default)]
    format: Option<u32>,
    #[serde(default)]
    version: Option<u32>,
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    attribution: Option<String>,
    #[serde(default)]
    source_language: Option<String>,
}

pub(crate) fn inspect_zip(path: &Path) -> Result<Preview, MorphError> {
    let fname = display_name(path);
    let file = File::open(path).map_err(|e| fmt_err(&fname, &e.to_string()))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| fmt_err(&fname, &format!("corrupt zip: {e}")))?;
    let index = read_index_from_zip(&mut archive, &fname)?;
    check_version(&index, &fname)?;
    let language = match &index.source_language {
        Some(code) if !code.trim().is_empty() => Some(parse_language_code(code, &fname)?),
        _ => None,
    };
    Ok(Preview {
        format: Format::Yomitan,
        title: index.title,
        language,
        license: index.attribution.filter(|s| !s.trim().is_empty()),
    })
}

pub(crate) fn inspect_dir(dir: &Path) -> Result<Preview, MorphError> {
    let fname = display_name(dir);
    let raw = fs::read_to_string(dir.join("index.json"))
        .map_err(|e| fmt_err(&fname, &format!("cannot read index.json: {e}")))?;
    let index: YomitanIndex = serde_json::from_str(&raw)
        .map_err(|e| fmt_err(&fname, &format!("invalid index.json: {e}")))?;
    check_version(&index, &fname)?;
    let language = match &index.source_language {
        Some(code) if !code.trim().is_empty() => Some(parse_language_code(code, &fname)?),
        _ => None,
    };
    Ok(Preview {
        format: Format::Yomitan,
        title: index.title,
        language,
        license: index.attribution.filter(|s| !s.trim().is_empty()),
    })
}

pub(crate) fn read_zip(
    path: &Path,
    language_override: Option<Language>,
) -> Result<(DictionaryMeta, Vec<NewEntry>), MorphError> {
    let fname = display_name(path);
    let file = File::open(path).map_err(|e| fmt_err(&fname, &e.to_string()))?;
    let mut archive =
        ZipArchive::new(file).map_err(|e| fmt_err(&fname, &format!("corrupt zip: {e}")))?;
    let index = read_index_from_zip(&mut archive, &fname)?;
    let meta = build_meta(index, language_override, &fname)?;

    let mut bank_names: Vec<String> = Vec::new();
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| fmt_err(&fname, &format!("corrupt zip entry: {e}")))?;
        let base = Path::new(entry.name())
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("");
        if base.starts_with("term_bank_") && base.ends_with(".json") {
            bank_names.push(entry.name().to_string());
        }
    }
    if bank_names.is_empty() {
        return Err(fmt_err(
            &fname,
            "no word entries (frequency, pitch and kanji dictionaries are not supported)",
        ));
    }
    bank_names.sort();

    let mut entries = Vec::new();
    for name in bank_names {
        let mut zf = archive
            .by_name(&name)
            .map_err(|e| fmt_err(&fname, &format!("corrupt zip entry: {e}")))?;
        let mut raw = String::new();
        zf.read_to_string(&mut raw)
            .map_err(|e| fmt_err(&fname, &format!("cannot read {name}: {e}")))?;
        parse_term_bank(&raw, &fname, &mut entries)?;
    }
    Ok((meta, entries))
}

pub(crate) fn read_dir(
    dir: &Path,
    language_override: Option<Language>,
) -> Result<(DictionaryMeta, Vec<NewEntry>), MorphError> {
    let fname = display_name(dir);
    let raw = fs::read_to_string(dir.join("index.json"))
        .map_err(|e| fmt_err(&fname, &format!("cannot read index.json: {e}")))?;
    let index: YomitanIndex = serde_json::from_str(&raw)
        .map_err(|e| fmt_err(&fname, &format!("invalid index.json: {e}")))?;
    let meta = build_meta(index, language_override, &fname)?;

    let mut bank_paths: Vec<_> = fs::read_dir(dir)
        .map_err(|e| fmt_err(&fname, &e.to_string()))?
        .filter_map(|e| e.ok().map(|de| de.path()))
        .filter(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .map(|n| n.starts_with("term_bank_") && n.ends_with(".json"))
                .unwrap_or(false)
        })
        .collect();
    if bank_paths.is_empty() {
        return Err(fmt_err(
            &fname,
            "no word entries (frequency, pitch and kanji dictionaries are not supported)",
        ));
    }
    bank_paths.sort();

    let mut entries = Vec::new();
    for bp in bank_paths {
        let raw = fs::read_to_string(&bp).map_err(|e| fmt_err(&fname, &e.to_string()))?;
        parse_term_bank(&raw, &fname, &mut entries)?;
    }
    Ok((meta, entries))
}

fn read_index_from_zip(
    archive: &mut ZipArchive<File>,
    fname: &str,
) -> Result<YomitanIndex, MorphError> {
    let mut index_name: Option<String> = None;
    for i in 0..archive.len() {
        let entry = archive
            .by_index(i)
            .map_err(|e| fmt_err(fname, &format!("corrupt zip entry: {e}")))?;
        if entry.name() == "index.json" || entry.name().ends_with("/index.json") {
            index_name = Some(entry.name().to_string());
            break;
        }
    }
    let Some(name) = index_name else {
        return Err(fmt_err(fname, "missing index.json"));
    };
    let mut zf = archive
        .by_name(&name)
        .map_err(|e| fmt_err(fname, &e.to_string()))?;
    let mut raw = String::new();
    zf.read_to_string(&mut raw)
        .map_err(|e| fmt_err(fname, &format!("cannot read index.json: {e}")))?;
    serde_json::from_str(&raw).map_err(|e| fmt_err(fname, &format!("invalid index.json: {e}")))
}

fn check_version(index: &YomitanIndex, fname: &str) -> Result<(), MorphError> {
    let ver = index.format.or(index.version).unwrap_or(3);
    if ver != 3 {
        return Err(fmt_err(
            fname,
            &format!("Yomitan format version {ver} is not supported (requires version 3)"),
        ));
    }
    Ok(())
}

fn build_meta(
    index: YomitanIndex,
    language_override: Option<Language>,
    fname: &str,
) -> Result<DictionaryMeta, MorphError> {
    check_version(&index, fname)?;
    let lang = match (language_override, index.source_language.as_deref()) {
        (Some(l), _) => l,
        (None, Some(code)) if !code.trim().is_empty() => parse_language_code(code, fname)?,
        _ => return Err(fmt_err(fname, "language not stated")),
    };
    Ok(DictionaryMeta {
        title: index.title,
        language: lang,
        edition: index.revision.filter(|s| !s.trim().is_empty()),
        author: index.author.filter(|s| !s.trim().is_empty()),
        license: index.attribution.filter(|s| !s.trim().is_empty()),
        url: index.url.filter(|s| !s.trim().is_empty()),
        format: Format::Yomitan.as_str().to_string(),
    })
}

fn parse_term_bank(raw: &str, fname: &str, out: &mut Vec<NewEntry>) -> Result<(), MorphError> {
    let rows: Vec<Value> = serde_json::from_str(raw)
        .map_err(|e| fmt_err(fname, &format!("invalid term bank JSON: {e}")))?;
    for row in rows {
        let Some(arr) = row.as_array() else { continue };
        if arr.len() < 6 {
            continue;
        }
        let headword = arr[0].as_str().unwrap_or("").trim().to_string();
        if headword.is_empty() {
            continue;
        }
        let reading = arr[1].as_str().unwrap_or("").trim().to_string();
        let def_tags = arr[2].as_str().unwrap_or("").trim().to_string();
        let score = arr[4].as_i64().unwrap_or(0);
        let glossary = arr[5].as_array();
        let seq = arr.get(6).and_then(|v| v.as_i64()).map(|n| n.to_string());

        let mut variants = Vec::new();
        if !reading.is_empty() && reading != headword {
            variants.push(reading);
        }

        let mut blocks = Vec::new();
        if let Some(items) = glossary {
            for item in items {
                extract_glossary_item(item, &mut blocks);
            }
        }
        if blocks.is_empty() {
            continue;
        }

        out.push(NewEntry {
            headword,
            variants,
            root: None,
            word_class: if def_tags.is_empty() {
                None
            } else {
                Some(def_tags)
            },
            source_id: seq,
            score,
            blocks,
        });
    }
    Ok(())
}

fn extract_glossary_item(item: &Value, blocks: &mut Vec<Block>) {
    match item {
        Value::String(s) => {
            let trimmed = s.trim();
            if !trimmed.is_empty() {
                blocks.push(Block {
                    kind: BlockKind::Sense,
                    number: None,
                    runs: vec![Run::plain(trimmed)],
                });
            }
        }
        Value::Array(_) => {
            // `[uninflected, rules]` deinflection tuples are skipped per spec.
        }
        Value::Object(map) => {
            let kind = map.get("type").and_then(|v| v.as_str()).unwrap_or("");
            if kind == "structured-content" {
                if let Some(content) = map.get("content") {
                    let mut current_runs: Vec<Run> = Vec::new();
                    flatten_sc(content, RunStyle::Plain, &mut current_runs, blocks);
                    flush_runs(&mut current_runs, blocks);
                }
            } else if kind == "text" {
                if let Some(t) = map.get("text").and_then(|v| v.as_str()) {
                    let trimmed = t.trim();
                    if !trimmed.is_empty() {
                        blocks.push(Block {
                            kind: BlockKind::Sense,
                            number: None,
                            runs: vec![Run::plain(trimmed)],
                        });
                    }
                }
            }
        }
        _ => {}
    }
}

fn flatten_sc(val: &Value, style: RunStyle, current_runs: &mut Vec<Run>, blocks: &mut Vec<Block>) {
    match val {
        Value::String(s) => {
            if !s.is_empty() {
                push_run(current_runs, s, style);
            }
        }
        Value::Array(arr) => {
            for child in arr {
                flatten_sc(child, style, current_runs, blocks);
            }
        }
        Value::Object(map) => {
            let tag = map.get("tag").and_then(|v| v.as_str()).unwrap_or("");
            if matches!(tag, "img" | "rt" | "rp") {
                return;
            }
            if tag == "br" {
                push_run(current_runs, " ", style);
                return;
            }
            let next_style = resolve_style(tag, map.get("style"), style);
            if tag == "li" {
                flush_runs(current_runs, blocks);
                if let Some(content) = map.get("content") {
                    flatten_sc(content, next_style, current_runs, blocks);
                }
                flush_runs(current_runs, blocks);
                return;
            }
            if let Some(content) = map.get("content") {
                flatten_sc(content, next_style, current_runs, blocks);
            }
        }
        _ => {}
    }
}

fn resolve_style(tag: &str, style_obj: Option<&Value>, inherited: RunStyle) -> RunStyle {
    if matches!(tag, "b" | "strong") {
        return RunStyle::Bold;
    }
    if matches!(tag, "i" | "em") {
        return RunStyle::Italic;
    }
    if let Some(Value::Object(s)) = style_obj {
        if let Some(fw) = s.get("fontWeight").and_then(|v| v.as_str()) {
            if fw == "bold" {
                return RunStyle::Bold;
            }
        }
        if let Some(fs) = s.get("fontStyle").and_then(|v| v.as_str()) {
            if fs == "italic" {
                return RunStyle::Italic;
            }
        }
    }
    inherited
}

fn push_run(runs: &mut Vec<Run>, text: &str, style: RunStyle) {
    if let Some(last) = runs.last_mut() {
        if last.style == style && !last.studied {
            last.text.push_str(text);
            return;
        }
    }
    runs.push(Run::styled(text, style, false));
}

fn flush_runs(runs: &mut Vec<Run>, blocks: &mut Vec<Block>) {
    if runs.is_empty() {
        return;
    }
    let taken = std::mem::take(runs);
    let has_text = taken.iter().any(|r| !r.text.trim().is_empty());
    if has_text {
        blocks.push(Block {
            kind: BlockKind::Sense,
            number: None,
            runs: taken,
        });
    }
}

fn fmt_err(file: &str, reason: &str) -> MorphError {
    MorphError::DictionaryFormat {
        file: file.to_string(),
        reason: reason.to_string(),
    }
}
