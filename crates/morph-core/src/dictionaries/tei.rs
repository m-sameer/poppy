use std::fs::File;
use std::io::BufReader;
use std::path::{Path, PathBuf};

use quick_xml::events::{BytesStart, Event};
use quick_xml::Reader;

use crate::dictionaries::import::{
    collect_xml_files, display_name, parse_language_code, Format, Preview,
};
use crate::dictionaries::model::{Block, BlockKind, DictionaryMeta, NewEntry, Run, RunStyle};
use crate::schema::{Language, MorphError};

#[derive(Default)]
struct TeiHeader {
    title: Option<String>,
    edition: Option<String>,
    author: Option<String>,
    license: Option<String>,
    language: Option<Language>,
}

pub(crate) fn inspect_tei(path: &Path) -> Result<Preview, MorphError> {
    let fname = display_name(path);
    let header = read_header(path, &fname)?;
    let lang = header.language.or_else(|| infer_lang_from_filename(&fname));
    Ok(Preview {
        format: Format::Tei,
        title: header.title.unwrap_or_else(|| fname.clone()),
        language: lang,
        license: header.license,
    })
}

pub(crate) fn read_tei(
    target: &Path,
    language: Language,
) -> Result<(DictionaryMeta, Vec<NewEntry>), MorphError> {
    let files: Vec<PathBuf> = if target.is_dir() {
        collect_xml_files(target)
    } else {
        vec![target.to_path_buf()]
    };
    let fname = display_name(target);
    let Some(first) = files.first() else {
        return Err(fmt_err(&fname, "no TEI XML files found"));
    };
    let header = read_header(first, &fname)?;

    let mut entries = Vec::new();
    for file_path in &files {
        parse_tei_file(file_path, &mut entries)?;
    }

    let meta = DictionaryMeta {
        title: header.title.unwrap_or(fname),
        language,
        edition: header.edition,
        author: header.author,
        license: header.license,
        url: None,
        format: Format::Tei.as_str().to_string(),
    };
    Ok((meta, entries))
}

fn infer_lang_from_filename(fname: &str) -> Option<Language> {
    let lower = fname.to_ascii_lowercase();
    let stem = lower.split('.').next().unwrap_or("");
    let first = stem.split('-').next().unwrap_or("");
    parse_language_code(first, fname).ok()
}

fn read_header(path: &Path, fname: &str) -> Result<TeiHeader, MorphError> {
    let file = File::open(path).map_err(|e| fmt_err(fname, &e.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    let mut buf = Vec::new();
    let mut header = TeiHeader::default();
    let mut stack: Vec<String> = Vec::new();
    let mut avail_text = String::new();
    let mut avail_ref = String::new();
    let mut in_avail_ref = false;

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = local_name(e.name().as_ref());
                if matches!(tag.as_str(), "text" | "body" | "orth") && header.language.is_none() {
                    if let Some(code) =
                        attr_value(&e, "xml:lang").or_else(|| attr_value(&e, "lang"))
                    {
                        if let Ok(l) = parse_language_code(&code, fname) {
                            header.language = Some(l);
                        }
                    }
                }
                if tag == "entry" || tag == "entryFree" {
                    break;
                }
                if tag == "ref" && stack.iter().any(|s| s == "availability") && avail_ref.is_empty()
                {
                    in_avail_ref = true;
                }
                stack.push(tag);
            }
            Ok(Event::Text(e)) => {
                let txt = e.unescape().map(|s| s.into_owned()).unwrap_or_default();
                let trimmed = txt.trim();
                if trimmed.is_empty() {
                    continue;
                }
                if stack.iter().any(|s| s == "titleStmt") {
                    if stack.last().map(|s| s.as_str()) == Some("title") && header.title.is_none() {
                        header.title = Some(trimmed.to_string());
                    } else if stack.last().map(|s| s.as_str()) == Some("author")
                        && header.author.is_none()
                    {
                        header.author = Some(trimmed.to_string());
                    }
                } else if stack.last().map(|s| s.as_str()) == Some("edition")
                    && header.edition.is_none()
                {
                    header.edition = Some(trimmed.to_string());
                } else if stack.iter().any(|s| s == "availability") {
                    if in_avail_ref {
                        avail_ref.push_str(trimmed);
                    }
                    if avail_text.len() < 140 {
                        if !avail_text.is_empty() {
                            avail_text.push(' ');
                        }
                        avail_text.push_str(trimmed);
                    }
                }
            }
            Ok(Event::End(e)) => {
                let tag = local_name(e.name().as_ref());
                if tag == "ref" {
                    in_avail_ref = false;
                }
                stack.pop();
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(fmt_err(fname, &format!("XML parse error: {e}"))),
            _ => {}
        }
    }

    if !avail_ref.trim().is_empty() {
        header.license = Some(avail_ref.trim().to_string());
    } else if !avail_text.trim().is_empty() {
        let trunc: String = avail_text.trim().chars().take(120).collect();
        header.license = Some(trunc);
    }
    Ok(header)
}

fn parse_tei_file(path: &Path, out: &mut Vec<NewEntry>) -> Result<(), MorphError> {
    let fname = display_name(path);
    let file = File::open(path).map_err(|e| fmt_err(&fname, &e.to_string()))?;
    let mut reader = Reader::from_reader(BufReader::new(file));
    let mut buf = Vec::new();

    // Shared root context for TEI P4 Lane (`div2[@type="root"]/head`)
    let mut in_root_div = false;
    let mut in_root_head = false;
    let mut current_root: Option<String> = None;
    let mut root_head_buf = String::new();

    // TEI P5 <entry> state
    let mut in_p5 = false;
    let mut p5_id: Option<String> = None;
    let mut p5_orths: Vec<String> = Vec::new();
    let mut p5_pos = String::new();
    let mut p5_gen = String::new();
    let mut p5_blocks: Vec<Block> = Vec::new();
    let mut p5_stack: Vec<String> = Vec::new();
    let mut p5_sense_trans: Vec<String> = Vec::new();
    let mut p5_cit_type: Option<String> = None;
    let mut p5_ex_quote = String::new();
    let mut p5_ex_trans = String::new();
    let mut p5_in_ex_trans = false;
    let mut p5_text_buf = String::new();
    let mut p5_skip_xr = 0usize;

    // TEI P4 <entryFree> (Lane) state
    let mut in_p4 = false;
    let mut p4_key = String::new();
    let mut p4_id: Option<String> = None;
    let mut p4_blocks: Vec<Block> = Vec::new();
    let mut p4_runs: Vec<Run> = Vec::new();
    let mut p4_ital_depth = 0usize;
    let mut p4_studied_depth = 0usize;
    let mut p4_sense_num: Option<String> = None;

    loop {
        buf.clear();
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(e)) => {
                let tag = local_name(e.name().as_ref());
                if !in_p5 && !in_p4 {
                    if tag == "div2" && attr_value(&e, "type").as_deref() == Some("root") {
                        in_root_div = true;
                        current_root = None;
                    } else if in_root_div && tag == "head" {
                        in_root_head = true;
                        root_head_buf.clear();
                    } else if tag == "entry" {
                        in_p5 = true;
                        p5_id = attr_value(&e, "xml:id").or_else(|| attr_value(&e, "id"));
                        p5_orths.clear();
                        p5_pos.clear();
                        p5_gen.clear();
                        p5_blocks.clear();
                        p5_stack.clear();
                        p5_sense_trans.clear();
                        p5_cit_type = None;
                        p5_skip_xr = 0;
                    } else if tag == "entryFree" {
                        in_p4 = true;
                        p4_key = attr_value(&e, "key").unwrap_or_default();
                        p4_id = attr_value(&e, "id").or_else(|| attr_value(&e, "xml:id"));
                        p4_blocks.clear();
                        p4_runs.clear();
                        p4_ital_depth = 0;
                        p4_studied_depth = 0;
                        p4_sense_num = None;
                    }
                } else if in_p5 {
                    if tag == "xr" {
                        p5_skip_xr += 1;
                    } else if p5_skip_xr == 0 {
                        if tag == "sense" {
                            p5_sense_trans.clear();
                        } else if tag == "cit" {
                            let ct = attr_value(&e, "type");
                            if ct.as_deref() == Some("example") {
                                p5_ex_quote.clear();
                                p5_ex_trans.clear();
                                p5_in_ex_trans = false;
                                p5_cit_type = ct;
                            } else if ct.as_deref() == Some("trans") {
                                if p5_cit_type.as_deref() == Some("example") {
                                    p5_in_ex_trans = true;
                                } else {
                                    p5_cit_type = ct;
                                }
                            }
                        } else if matches!(
                            tag.as_str(),
                            "orth" | "pos" | "gen" | "quote" | "note" | "usg"
                        ) {
                            p5_text_buf.clear();
                        }
                    }
                    p5_stack.push(tag);
                } else if in_p4 {
                    if tag == "hi" && attr_value(&e, "rend").as_deref() == Some("ital") {
                        p4_ital_depth += 1;
                    } else if tag == "foreign" && attr_value(&e, "lang").as_deref() == Some("ar") {
                        p4_studied_depth += 1;
                    } else if tag == "milestone"
                        && attr_value(&e, "unit").as_deref() == Some("sense")
                    {
                        flush_p4_block(&mut p4_runs, p4_sense_num.take(), &mut p4_blocks);
                        p4_sense_num = attr_value(&e, "n");
                    }
                }
            }
            Ok(Event::Empty(e)) => {
                if in_p4 {
                    let tag = local_name(e.name().as_ref());
                    if tag == "milestone" && attr_value(&e, "unit").as_deref() == Some("sense") {
                        flush_p4_block(&mut p4_runs, p4_sense_num.take(), &mut p4_blocks);
                        p4_sense_num = attr_value(&e, "n");
                    }
                }
            }
            Ok(Event::Text(e)) => {
                let txt = e.unescape().map(|s| s.into_owned()).unwrap_or_default();
                if in_root_head {
                    root_head_buf.push_str(&txt);
                } else if in_p5 && p5_skip_xr == 0 {
                    if let Some(top) = p5_stack.last().map(|s| s.as_str()) {
                        if matches!(top, "orth" | "pos" | "gen" | "quote" | "note" | "usg") {
                            p5_text_buf.push_str(&txt);
                        }
                    }
                } else if in_p4 {
                    let style = if p4_ital_depth > 0 {
                        RunStyle::Italic
                    } else {
                        RunStyle::Plain
                    };
                    let studied = p4_studied_depth > 0;
                    push_p4_run(&mut p4_runs, &txt, style, studied);
                }
            }
            Ok(Event::End(e)) => {
                let tag = local_name(e.name().as_ref());
                if in_root_head && tag == "head" {
                    in_root_head = false;
                    let r = root_head_buf.trim().to_string();
                    if !r.is_empty() {
                        current_root = Some(r);
                    }
                } else if in_root_div && !in_p4 && !in_p5 && tag == "div2" {
                    in_root_div = false;
                    current_root = None;
                } else if in_p5 {
                    if tag == "entry" {
                        in_p5 = false;
                        if let Some(headword) = p5_orths.first().cloned() {
                            let variants = p5_orths[1..].to_vec();
                            let wc = match (p5_pos.is_empty(), p5_gen.is_empty()) {
                                (false, false) => Some(format!("{p5_pos} {p5_gen}")),
                                (false, true) => Some(p5_pos.clone()),
                                (true, false) => Some(p5_gen.clone()),
                                (true, true) => None,
                            };
                            if !p5_blocks.is_empty() {
                                out.push(NewEntry {
                                    headword,
                                    variants,
                                    root: None,
                                    word_class: wc,
                                    source_id: p5_id.take(),
                                    score: 0,
                                    blocks: std::mem::take(&mut p5_blocks),
                                });
                            }
                        }
                    } else {
                        p5_stack.pop();
                        if tag == "xr" {
                            p5_skip_xr = p5_skip_xr.saturating_sub(1);
                        } else if p5_skip_xr == 0 {
                            let val = p5_text_buf.trim().to_string();
                            match tag.as_str() {
                                "orth" if !val.is_empty() => p5_orths.push(val),
                                "pos" if !val.is_empty() && p5_pos.is_empty() => p5_pos = val,
                                "gen" if !val.is_empty() && p5_gen.is_empty() => p5_gen = val,
                                "quote" if !val.is_empty() => {
                                    if p5_cit_type.as_deref() == Some("example") {
                                        if p5_in_ex_trans {
                                            p5_ex_trans = val;
                                        } else {
                                            p5_ex_quote = val;
                                        }
                                    } else if p5_cit_type.as_deref() == Some("trans") {
                                        p5_sense_trans.push(val);
                                    }
                                }
                                "note" | "usg" if !val.is_empty() => {
                                    p5_blocks.push(Block {
                                        kind: BlockKind::Note,
                                        number: None,
                                        runs: vec![Run::plain(val)],
                                    });
                                }
                                "cit" => {
                                    if p5_in_ex_trans {
                                        p5_in_ex_trans = false;
                                    } else if p5_cit_type.as_deref() == Some("example") {
                                        if !p5_ex_quote.is_empty() {
                                            let line = if p5_ex_trans.is_empty() {
                                                p5_ex_quote.clone()
                                            } else {
                                                format!("{p5_ex_quote} — {p5_ex_trans}")
                                            };
                                            p5_blocks.push(Block {
                                                kind: BlockKind::Example,
                                                number: None,
                                                runs: vec![Run::plain(line)],
                                            });
                                        }
                                        p5_cit_type = None;
                                    } else {
                                        p5_cit_type = None;
                                    }
                                }
                                "sense" if !p5_sense_trans.is_empty() => {
                                    p5_blocks.push(Block {
                                        kind: BlockKind::Sense,
                                        number: None,
                                        runs: vec![Run::plain(p5_sense_trans.join("; "))],
                                    });
                                    p5_sense_trans.clear();
                                }
                                _ => {}
                            }
                            p5_text_buf.clear();
                        }
                    }
                } else if in_p4 {
                    if tag == "entryFree" {
                        in_p4 = false;
                        flush_p4_block(&mut p4_runs, p4_sense_num.take(), &mut p4_blocks);
                        if !p4_key.trim().is_empty() && !p4_blocks.is_empty() {
                            out.push(NewEntry {
                                headword: p4_key.trim().to_string(),
                                variants: Vec::new(),
                                root: current_root.clone(),
                                word_class: None,
                                source_id: p4_id.take(),
                                score: 0,
                                blocks: std::mem::take(&mut p4_blocks),
                            });
                        }
                    } else if tag == "hi" {
                        p4_ital_depth = p4_ital_depth.saturating_sub(1);
                    } else if tag == "foreign" {
                        p4_studied_depth = p4_studied_depth.saturating_sub(1);
                    }
                }
            }
            Ok(Event::Eof) => break,
            Err(e) => return Err(fmt_err(&fname, &format!("XML parse error: {e}"))),
            _ => {}
        }
    }
    Ok(())
}

fn push_p4_run(runs: &mut Vec<Run>, text: &str, style: RunStyle, studied: bool) {
    let collapsed = collapse_ws(text);
    if collapsed.is_empty() {
        return;
    }
    if let Some(last) = runs.last_mut() {
        if last.style == style && last.studied == studied {
            last.text.push_str(&collapsed);
            return;
        }
    }
    runs.push(Run::styled(collapsed, style, studied));
}

fn flush_p4_block(runs: &mut Vec<Run>, number: Option<String>, blocks: &mut Vec<Block>) {
    if runs.is_empty() {
        return;
    }
    let mut taken = std::mem::take(runs);
    if let Some(first) = taken.first_mut() {
        first.text = first.text.trim_start().to_string();
    }
    if let Some(last) = taken.last_mut() {
        last.text = last.text.trim_end().to_string();
    }
    taken.retain(|r| !r.text.is_empty());
    if !taken.is_empty() {
        blocks.push(Block {
            kind: BlockKind::Sense,
            number,
            runs: taken,
        });
    }
}

fn collapse_ws(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut prev_ws = false;
    for ch in s.chars() {
        if ch.is_whitespace() {
            if !prev_ws {
                out.push(' ');
                prev_ws = true;
            }
        } else {
            out.push(ch);
            prev_ws = false;
        }
    }
    out
}

fn local_name(raw: &[u8]) -> String {
    let s = String::from_utf8_lossy(raw);
    s.rsplit(':').next().unwrap_or(&s).to_string()
}

fn attr_value(e: &BytesStart<'_>, name: &str) -> Option<String> {
    for attr in e.attributes().flatten() {
        let key = String::from_utf8_lossy(attr.key.as_ref());
        if key == name || key.rsplit(':').next() == Some(name) {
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
