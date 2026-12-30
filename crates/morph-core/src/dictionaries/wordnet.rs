use std::collections::HashMap;
use std::fs::File;
use std::io::BufReader;
use std::path::Path;

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::dictionaries::import::{display_name, parse_language_code, Format, Preview};
use crate::dictionaries::model::{Block, BlockKind, DictionaryMeta, NewEntry, Run};
use crate::schema::{Language, MorphError};

#[derive(Default)]
struct WnLexiconMeta {
    label: Option<String>,
    version: Option<String>,
    license: Option<String>,
    url: Option<String>,
    language: Option<Language>,
}

pub(crate) fn inspect_wordnet(path: &Path) -> Result<Preview, MorphError> {
    let fname = display_name(path);
    let meta = read_lexicon_header(path, &fname)?;
    Ok(Preview {
        format: Format::WordNet,
        title: meta.label.unwrap_or(fname),
        language: meta.language,
        license: meta.license,
    })
}

pub(crate) fn read_wordnet(
    path: &Path,
    language: Language,
) -> Result<(DictionaryMeta, Vec<NewEntry>), MorphError> {
    let fname = display_name(path);
    let lex_meta = read_lexicon_header(path, &fname)?;

    // Pass 1: Synset id -> (definition, examples)
    let synsets = collect_synsets(path, &fname)?;
    // Pass 2: LexicalEntry -> senses joined with synset definitions & up to 2 examples
    let entries = collect_entries(path, &fname, &synsets)?;

    let meta = DictionaryMeta {
        title: lex_meta.label.unwrap_or(fname),
        language,
        edition: lex_meta.version,
        author: None,
        license: lex_meta.license,
        url: lex_meta.url,
        format: Format::WordNet.as_str().to_string(),
    };
    Ok((meta, entries))
}

fn read_lexicon_header(path: &Path, fname: &str) -> Result<WnLexiconMeta, MorphError> {
    let file = File::open(path).map_err(|e| fmt_err(fname, &e.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    let mut buf = Vec::new();
    let mut meta = WnLexiconMeta::default();
    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                if local_name(e.name().as_ref()) == "Lexicon" {
                    meta.label = attr_val(&e, "label");
                    meta.version = attr_val(&e, "version");
                    meta.license = attr_val(&e, "license");
                    meta.url = attr_val(&e, "url");
                    if let Some(code) = attr_val(&e, "language") {
                        meta.language = parse_language_code(&code, fname).ok();
                    }
                    break;
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(fmt_err(fname, &format!("WordNet XML error: {e}"))),
            _ => {}
        }
    }
    Ok(meta)
}

fn collect_synsets(
    path: &Path,
    fname: &str,
) -> Result<HashMap<String, (String, Vec<String>)>, MorphError> {
    let file = File::open(path).map_err(|e| fmt_err(fname, &e.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    let mut buf = Vec::new();
    let mut map = HashMap::new();

    let mut cur_id: Option<String> = None;
    let mut cur_def = String::new();
    let mut cur_ex: Vec<String> = Vec::new();
    let mut active_tag: Option<String> = None;
    let mut text_buf = String::new();

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = local_name(e.name().as_ref());
                if tag == "Synset" {
                    cur_id = attr_val(&e, "id");
                    cur_def.clear();
                    cur_ex.clear();
                } else if cur_id.is_some() && matches!(tag.as_str(), "Definition" | "Example") {
                    active_tag = Some(tag);
                    text_buf.clear();
                }
            }
            Ok(Event::Text(e)) => {
                if active_tag.is_some() {
                    if let Ok(s) = e.unescape() {
                        text_buf.push_str(&s);
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = local_name(e.name().as_ref());
                if tag == "Synset" {
                    if let Some(id) = cur_id.take() {
                        if !cur_def.is_empty() {
                            map.insert(id, (cur_def.clone(), cur_ex.clone()));
                        }
                    }
                } else if active_tag.as_deref() == Some(tag.as_str()) {
                    let val = text_buf.trim().to_string();
                    if tag == "Definition" && cur_def.is_empty() {
                        cur_def = val;
                    } else if tag == "Example" && !val.is_empty() && cur_ex.len() < 2 {
                        cur_ex.push(val);
                    }
                    active_tag = None;
                    text_buf.clear();
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(fmt_err(fname, &format!("WordNet XML error: {e}"))),
            _ => {}
        }
    }
    Ok(map)
}

fn collect_entries(
    path: &Path,
    fname: &str,
    synsets: &HashMap<String, (String, Vec<String>)>,
) -> Result<Vec<NewEntry>, MorphError> {
    let file = File::open(path).map_err(|e| fmt_err(fname, &e.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    let mut buf = Vec::new();
    let mut entries = Vec::new();

    let mut in_entry = false;
    let mut entry_id: Option<String> = None;
    let mut headword = String::new();
    let mut pos: Option<String> = None;
    let mut variants: Vec<String> = Vec::new();
    let mut sense_ids: Vec<String> = Vec::new();

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) | Ok(Event::Empty(e)) => {
                let tag = local_name(e.name().as_ref());
                if tag == "LexicalEntry" {
                    in_entry = true;
                    entry_id = attr_val(&e, "id");
                    headword.clear();
                    pos = None;
                    variants.clear();
                    sense_ids.clear();
                } else if in_entry {
                    if tag == "Lemma" {
                        if let Some(wf) = attr_val(&e, "writtenForm") {
                            headword = wf;
                        }
                        pos = attr_val(&e, "partOfSpeech");
                    } else if tag == "Form" {
                        if let Some(wf) = attr_val(&e, "writtenForm") {
                            if !wf.is_empty() && wf != headword {
                                variants.push(wf);
                            }
                        }
                    } else if tag == "Sense" {
                        if let Some(ss) = attr_val(&e, "synset") {
                            sense_ids.push(ss);
                        }
                    }
                }
            }
            Ok(Event::End(e)) => {
                if local_name(e.name().as_ref()) == "LexicalEntry" && in_entry {
                    in_entry = false;
                    if !headword.is_empty() {
                        let mut blocks = Vec::new();
                        for (idx, ss) in sense_ids.iter().enumerate() {
                            if let Some((def, exs)) = synsets.get(ss) {
                                blocks.push(Block {
                                    kind: BlockKind::Sense,
                                    number: Some((idx + 1).to_string()),
                                    runs: vec![Run::plain(def)],
                                });
                                for ex in exs.iter().take(2) {
                                    blocks.push(Block {
                                        kind: BlockKind::Example,
                                        number: None,
                                        runs: vec![Run::plain(ex)],
                                    });
                                }
                            }
                        }
                        if !blocks.is_empty() {
                            entries.push(NewEntry {
                                headword: headword.clone(),
                                variants: std::mem::take(&mut variants),
                                root: None,
                                word_class: pos.take(),
                                source_id: entry_id.take(),
                                score: 0,
                                blocks,
                            });
                        }
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(fmt_err(fname, &format!("WordNet XML error: {e}"))),
            _ => {}
        }
    }
    Ok(entries)
}

fn local_name(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw);
    s.rsplit(':').next().unwrap_or(&s).to_string()
}

fn attr_val(e: &BytesStart<'_>, name: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref());
        if key == name {
            return attr.unescape_value().ok().map(|v| v.into_owned());
        }
    }
    None
}

fn fmt_err(file: &str, reason: &str) -> MorphError {
    MorphError::DictionaryFormat {
        file: file.to_string(),
        reason: reason.to_string(),
    }
}
